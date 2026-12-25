//! Corrections and deletions that can be taken back.
//!
//! An [`Undo`] holds copies of what was there before. Keep it in memory only: writing it to disk would
//! keep data the user asked to delete.

use crate::monitor::{Slot, MINUTE_MS};
use crate::{Entry, Error, Result, Store};
use rusqlite::{params, OptionalExtension};

pub struct Undo {
    pub label: &'static str,
    observations: Vec<Row>,
    marks: Vec<(i64, Option<Mark>)>,
    entries: Vec<Entry>,
    minutes: Vec<Slot>,
    added_observations: Vec<i64>,
    added_entries: Vec<i64>,
}

struct Row {
    id: i64,
    kind: String,
    start_ms: i64,
    end_ms: i64,
    app: Option<String>,
    title: Option<String>,
}

type Mark = (Option<i64>, bool);

impl Undo {
    pub(crate) fn new(label: &'static str) -> Undo {
        Undo {
            label,
            observations: Vec::new(),
            marks: Vec::new(),
            entries: Vec::new(),
            minutes: Vec::new(),
            added_observations: Vec::new(),
            added_entries: Vec::new(),
        }
    }

    pub(crate) fn added_entry(&mut self, id: i64) {
        self.added_entries.push(id);
    }

    pub(crate) fn kept_entry(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    /// True when undoing rewrites recorded spans, so the tracker must not keep extending the open one.
    pub fn rewrites_activity(&self) -> bool {
        !self.observations.is_empty() || !self.added_observations.is_empty()
    }
}

impl Store {
    pub fn assign(&mut self, ids: &[i64], project_id: Option<i64>, private: bool) -> Result<Undo> {
        let mut undo = Undo::new("Correction saved");
        for id in ids {
            undo.marks.push((*id, self.mark_of(*id)?));
        }
        self.mark(ids, project_id, private)?;
        Ok(undo)
    }

    /// Assigns only the time inside `[from, to)` of the given spans, cutting them at those instants.
    pub fn assign_part(&mut self, ids: &[i64], from: i64, to: i64, project_id: i64) -> Result<Undo> {
        if to <= from {
            return Err(Error::Invalid("the end of a range must be after its start"));
        }
        let mut undo = Undo::new("Part assigned");
        let mut inside = Vec::new();
        for &id in ids {
            self.keep_observation(&mut undo, id)?;
            let Some((start, end)) = self.span(id)? else { continue };
            if end <= from || start >= to {
                continue;
            }
            let mut part = id;
            if start < from {
                part = self.split_observation(part, from)?;
                undo.added_observations.push(part);
            }
            if end > to {
                undo.added_observations.push(self.split_observation(part, to)?);
            }
            inside.push(part);
        }
        if inside.is_empty() {
            return Err(Error::Invalid("there is no recorded activity in that part"));
        }
        self.mark(&inside, Some(project_id), false)?;
        Ok(undo)
    }

    /// Deletes several ranges as one step.
    pub fn delete_ranges(&mut self, ranges: &[(i64, i64)]) -> Result<Undo> {
        let mut undo = Undo::new("Deleted");
        for &(from, to) in ranges {
            for o in self.observations(from, to)? {
                self.keep_observation(&mut undo, o.id)?;
            }
            // Screenshots are not copied: deleting one is for good.
            undo.minutes.extend(self.minutes(from - MINUTE_MS + 1, to)?);
            for e in self.entries(from, to)? {
                if !undo.entries.iter().any(|kept| kept.id == e.id) {
                    undo.entries.push(e);
                }
            }
        }
        let (last_observation, last_entry) = (self.last_id("observation")?, self.last_id("entry")?);
        for &(from, to) in ranges {
            self.delete_range(from, to)?;
        }
        undo.added_observations = self.ids_after("observation", last_observation)?;
        undo.added_entries = self.ids_after("entry", last_entry)?;
        Ok(undo)
    }

    pub fn remove_entry(&mut self, id: i64) -> Result<Undo> {
        let mut undo = Undo::new("Time entry removed");
        undo.entries.extend(self.entry(id)?);
        self.delete_entry(id)?;
        Ok(undo)
    }

    pub fn restore(&mut self, undo: Undo) -> Result<()> {
        let tx = self.db.transaction()?;
        for id in &undo.added_observations {
            tx.execute("DELETE FROM observation WHERE id = ?1", [id])?;
        }
        for id in &undo.added_entries {
            tx.execute("DELETE FROM entry WHERE id = ?1", [id])?;
        }
        for r in &undo.observations {
            tx.execute(
                "INSERT OR REPLACE INTO observation (id, kind, start_ms, end_ms, app, title) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![r.id, r.kind, r.start_ms, r.end_ms, r.app, r.title],
            )?;
        }
        for (id, mark) in &undo.marks {
            tx.execute("DELETE FROM mark WHERE observation_id = ?1", [id])?;
            if let Some((project_id, private)) = mark {
                // The row may have been purged since; a mark without it would break the foreign key.
                tx.execute(
                    "INSERT INTO mark (observation_id, project_id, private) SELECT id, ?2, ?3 FROM observation WHERE id = ?1",
                    params![id, project_id, private],
                )?;
            }
        }
        for e in &undo.entries {
            tx.execute(
                "INSERT OR REPLACE INTO entry (id, project_id, start_ms, end_ms, note) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![e.id, e.project_id, e.start_ms, e.end_ms, e.note],
            )?;
        }
        for m in &undo.minutes {
            tx.execute(
                "INSERT OR REPLACE INTO activity (minute_ms, tracked, active, keyboard, mouse) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![m.start_ms, m.tracked, m.active, m.keyboard, m.mouse],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Copies a span and its mark before something changes them.
    pub(crate) fn keep_observation(&self, undo: &mut Undo, id: i64) -> Result<()> {
        if undo.observations.iter().any(|r| r.id == id) {
            return Ok(());
        }
        let row = self
            .db
            .query_row("SELECT id, kind, start_ms, end_ms, app, title FROM observation WHERE id = ?1", [id], |r| {
                Ok(Row { id: r.get(0)?, kind: r.get(1)?, start_ms: r.get(2)?, end_ms: r.get(3)?, app: r.get(4)?, title: r.get(5)? })
            })
            .optional()?;
        if let Some(row) = row {
            undo.marks.push((id, self.mark_of(id)?));
            undo.observations.push(row);
        }
        Ok(())
    }

    /// Cuts a span in two at `at` and returns the id of the later half, which keeps the same mark.
    fn split_observation(&self, id: i64, at: i64) -> Result<i64> {
        self.db.execute(
            "INSERT INTO observation (kind, start_ms, end_ms, app, title) SELECT kind, ?2, end_ms, app, title FROM observation WHERE id = ?1",
            params![id, at],
        )?;
        let later = self.db.last_insert_rowid();
        self.db.execute(
            "INSERT INTO mark (observation_id, project_id, private) SELECT ?2, project_id, private FROM mark WHERE observation_id = ?1",
            params![id, later],
        )?;
        self.db.execute("UPDATE observation SET end_ms = ?2 WHERE id = ?1", params![id, at])?;
        Ok(later)
    }

    fn span(&self, id: i64) -> Result<Option<(i64, i64)>> {
        Ok(self
            .db
            .query_row("SELECT start_ms, end_ms FROM observation WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    fn mark_of(&self, id: i64) -> Result<Option<Mark>> {
        Ok(self
            .db
            .query_row("SELECT project_id, private FROM mark WHERE observation_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    fn entry(&self, id: i64) -> Result<Option<Entry>> {
        Ok(self
            .db
            .query_row("SELECT id, project_id, start_ms, end_ms, note FROM entry WHERE id = ?1", [id], |r| {
                Ok(Entry { id: r.get(0)?, project_id: r.get(1)?, start_ms: r.get(2)?, end_ms: r.get(3)?, note: r.get(4)? })
            })
            .optional()?)
    }

    fn last_id(&self, table: &str) -> Result<i64> {
        Ok(self.db.query_row(&format!("SELECT COALESCE(MAX(id), 0) FROM {table}"), [], |r| r.get(0))?)
    }

    fn ids_after(&self, table: &str, id: i64) -> Result<Vec<i64>> {
        let mut q = self.db.prepare(&format!("SELECT id FROM {table} WHERE id > ?1"))?;
        let ids = q.query_map(params![id], |r| r.get(0))?;
        Ok(ids.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump(s: &Store) -> (Vec<crate::Observation>, Vec<Entry>) {
        (s.observations(0, i64::MAX).unwrap(), s.entries(0, i64::MAX).unwrap())
    }

    #[test]
    fn undoing_a_delete_restores_spans_marks_and_the_running_timer() {
        let mut s = Store::in_memory().unwrap();
        let a = s.insert_observation("active", 0, 100, Some("a"), Some("title")).unwrap();
        s.insert_observation("active", 100, 200, Some("b"), None).unwrap();
        s.mark(&[a], None, true).unwrap();
        s.add_entry(None, 10, 90, "call").unwrap();
        s.start_timer(None, "running", 150).unwrap();
        let before = dump(&s);
        // Splits `a`, removes part of `b` and moves the timer.
        let undo = s.delete_ranges(&[(20, 40), (160, 180)]).unwrap();
        assert_ne!(dump(&s), before);
        s.restore(undo).unwrap();
        assert_eq!(dump(&s), before);
    }

    #[test]
    fn undoing_a_correction_returns_the_previous_one() {
        let mut s = Store::in_memory().unwrap();
        let a = s.insert_observation("active", 0, 100, Some("a"), None).unwrap();
        let b = s.insert_observation("active", 100, 200, Some("b"), None).unwrap();
        s.mark(&[a], None, true).unwrap();
        let before = dump(&s);
        let undo = s.assign(&[a, b], None, false).unwrap();
        // Recording carries on while the undo is offered.
        s.extend_observation(b, 250).unwrap();
        s.restore(undo).unwrap();
        let after = dump(&s);
        assert_eq!(after.0[0], before.0[0]);
        assert_eq!(after.0[1].end_ms, 250, "undoing a correction must not shorten recorded time");
    }

    #[test]
    fn assigning_part_of_a_span_cuts_it_and_can_be_undone() {
        let mut s = Store::in_memory().unwrap();
        let p = s.save_project(&crate::Project { id: 0, name: "Atlas".into(), client: String::new(), colour: 1, billable: true, archived: false }).unwrap();
        let a = s.insert_observation("active", 0, 100, Some("a"), Some("title")).unwrap();
        let before = dump(&s);
        let undo = s.assign_part(&[a], 30, 60, p).unwrap();
        let spans: Vec<_> = dump(&s).0.iter().map(|o| (o.start_ms, o.end_ms, o.project_id)).collect();
        assert_eq!(spans, vec![(0, 30, None), (30, 60, Some(p)), (60, 100, None)]);
        s.restore(undo).unwrap();
        assert_eq!(dump(&s), before);
        assert!(s.assign_part(&[a], 200, 300, p).is_err());
    }

    #[test]
    fn undoing_a_removed_entry_brings_it_back() {
        let mut s = Store::in_memory().unwrap();
        s.add_entry(None, 0, 10, "call").unwrap();
        let before = dump(&s);
        let id = before.1[0].id;
        let undo = s.remove_entry(id).unwrap();
        s.restore(undo).unwrap();
        assert_eq!(dump(&s), before);
    }
}
