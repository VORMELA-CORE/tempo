//! Notices time away from the computer, so the user can say what should happen to it.
//!
//! Worked out from stored spans, so it also covers sleep and shutdown, which leave a gap.

use crate::{Result, Store, Undo};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

const AWAY_MS: i64 = 10 * 60_000;
/// Longer absences with no timer are a night or a weekend, not forgotten work.
const UNTIMED_LIMIT_MS: i64 = 4 * 3_600_000;
const LOOK_BACK_MS: i64 = 12 * 3_600_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Away {
    pub start_ms: i64,
    pub end_ms: i64,
    /// True when a timer was running through it.
    pub timer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    /// Leave everything as it is.
    Keep,
    /// Count the time, on a project or without one.
    Add(Option<i64>),
    /// Take the time out of the running timer, which carries on.
    Remove,
    /// End the running timer at the moment the user left.
    Stop,
}

impl Store {
    /// The most recent absence the user has not answered yet.
    pub fn away(&self, now: i64) -> Result<Option<Away>> {
        let timer = self.running_entry()?;
        let since = timer.as_ref().map_or(now - LOOK_BACK_MS, |t| t.start_ms);
        let answered = self.answered_until()?;
        // Where the user was last known to be at the computer. A timer start counts.
        let mut present_until = timer.as_ref().map(|t| t.start_ms);
        let mut saw_idle = false;
        let mut found = None;
        for o in self.observations(since, now)? {
            if o.kind == "idle" || o.kind == "locked" {
                saw_idle = true;
                continue;
            }
            if let Some(left) = present_until {
                let gone = o.start_ms - left;
                // Without a timer, a silent gap may be a pause the user chose, so it needs an idle or locked span.
                let worth_asking = gone >= AWAY_MS && (timer.is_some() || (saw_idle && gone <= UNTIMED_LIMIT_MS));
                if worth_asking && o.start_ms > answered {
                    found = Some(Away { start_ms: left, end_ms: o.start_ms, timer: timer.is_some() });
                }
            }
            present_until = Some(present_until.map_or(o.end_ms, |p| p.max(o.end_ms)));
            saw_idle = false;
        }
        match found {
            Some(a) if !a.timer && self.covered_by_entry(&a)? => Ok(None),
            other => Ok(other),
        }
    }

    /// Returns an undo step when the answer changed any time.
    pub fn answer_away(&mut self, away: &Away, answer: Answer) -> Result<Option<Undo>> {
        let undo = match answer {
            Answer::Keep => None,
            Answer::Add(project_id) => Some(self.add_away_entry(away, project_id)?),
            Answer::Remove => self.cut_timer(away, true)?,
            Answer::Stop => self.cut_timer(away, false)?,
        };
        self.db.execute(
            "INSERT INTO setting (key, value) VALUES ('away_answered', ?1) ON CONFLICT(key) DO UPDATE SET value=?1",
            params![away.end_ms.to_string()],
        )?;
        Ok(undo)
    }

    fn add_away_entry(&self, away: &Away, project_id: Option<i64>) -> Result<Undo> {
        self.add_entry(project_id, away.start_ms, away.end_ms, "Added after time away")?;
        let mut undo = Undo::new("Time added");
        undo.added_entry(self.db.last_insert_rowid());
        Ok(undo)
    }

    /// Ends the running timer when the user left and, if `resume`, starts it again on their return.
    fn cut_timer(&self, away: &Away, resume: bool) -> Result<Option<Undo>> {
        let Some(timer) = self.running_entry()? else { return Ok(None) };
        let mut undo = Undo::new(if resume { "Time removed from timer" } else { "Timer stopped" });
        undo.kept_entry(timer.clone());
        self.stop_timer(away.start_ms)?;
        // A timer started the moment the user left has nothing before the absence to keep.
        self.db.execute("DELETE FROM entry WHERE id = ?1 AND end_ms = start_ms", [timer.id])?;
        if resume {
            self.start_timer(timer.project_id, &timer.note, away.end_ms)?;
            undo.added_entry(self.db.last_insert_rowid());
        }
        Ok(Some(undo))
    }

    fn answered_until(&self) -> Result<i64> {
        let value: Option<String> = self
            .db
            .query_row("SELECT value FROM setting WHERE key='away_answered'", [], |r| r.get(0))
            .optional()?;
        Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    fn covered_by_entry(&self, away: &Away) -> Result<bool> {
        Ok(!self.entries(away.start_ms, away.end_ms)?.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    /// Work, ten to seventy minutes of nothing, work again.
    fn day(away_kind: Option<&str>) -> Store {
        let s = Store::in_memory().unwrap();
        s.insert_observation("active", 0, 10 * MIN, Some("a"), None).unwrap();
        if let Some(kind) = away_kind {
            s.insert_observation(kind, 10 * MIN, 70 * MIN, None, None).unwrap();
        }
        s.insert_observation("active", 70 * MIN, 80 * MIN, Some("a"), None).unwrap();
        s
    }

    fn timer_spans(s: &Store) -> Vec<(i64, Option<i64>)> {
        s.entries(0, i64::MAX).unwrap().iter().map(|e| (e.start_ms / MIN, e.end_ms.map(|m| m / MIN))).collect()
    }

    #[test]
    fn asks_about_idle_time_once() {
        let mut s = day(Some("idle"));
        let away = s.away(80 * MIN).unwrap().unwrap();
        assert_eq!((away.start_ms / MIN, away.end_ms / MIN, away.timer), (10, 70, false));
        s.answer_away(&away, Answer::Keep).unwrap();
        assert_eq!(s.away(80 * MIN).unwrap(), None);
    }

    #[test]
    fn a_silent_gap_only_matters_while_a_timer_runs() {
        let s = day(None);
        assert_eq!(s.away(80 * MIN).unwrap(), None, "a chosen pause is not an absence");
        s.start_timer(None, "", 5 * MIN).unwrap();
        assert!(s.away(80 * MIN).unwrap().unwrap().timer, "sleep or shutdown leaves a gap");
    }

    #[test]
    fn says_nothing_while_the_user_is_still_away_or_was_gone_briefly() {
        let s = Store::in_memory().unwrap();
        s.insert_observation("active", 0, 10 * MIN, Some("a"), None).unwrap();
        s.insert_observation("idle", 10 * MIN, 60 * MIN, None, None).unwrap();
        assert_eq!(s.away(60 * MIN).unwrap(), None);
        s.insert_observation("active", 15 * MIN, 61 * MIN, Some("a"), None).unwrap();
        assert_eq!(s.away(61 * MIN).unwrap(), None);
    }

    #[test]
    fn removing_and_stopping_cut_the_timer_and_can_be_undone() {
        for (answer, expected) in [
            (Answer::Remove, vec![(5, Some(10)), (70, None)]),
            (Answer::Stop, vec![(5, Some(10))]),
        ] {
            let mut s = day(Some("locked"));
            s.start_timer(None, "", 5 * MIN).unwrap();
            let away = s.away(80 * MIN).unwrap().unwrap();
            let undo = s.answer_away(&away, answer).unwrap().unwrap();
            assert_eq!(timer_spans(&s), expected);
            s.restore(undo).unwrap();
            assert_eq!(timer_spans(&s), vec![(5, None)]);
        }
    }

    #[test]
    fn added_time_is_not_asked_about_again() {
        let mut s = day(Some("idle"));
        let away = s.away(80 * MIN).unwrap().unwrap();
        s.answer_away(&away, Answer::Add(None)).unwrap();
        assert_eq!(timer_spans(&s), vec![(10, Some(70))]);
        assert_eq!(s.away(80 * MIN).unwrap(), None);
    }
}
