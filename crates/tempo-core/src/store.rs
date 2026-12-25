//! SQLite storage. All instants are UTC milliseconds.

use crate::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
CREATE TABLE observation (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  start_ms INTEGER NOT NULL,
  end_ms INTEGER NOT NULL,
  app TEXT,
  title TEXT
);
CREATE INDEX observation_start ON observation(start_ms);
CREATE TABLE mark (
  observation_id INTEGER PRIMARY KEY REFERENCES observation(id) ON DELETE CASCADE,
  project_id INTEGER REFERENCES project(id),
  private INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE project (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  client TEXT NOT NULL DEFAULT '',
  colour INTEGER NOT NULL DEFAULT 1,
  billable INTEGER NOT NULL DEFAULT 0,
  archived INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE rule (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  field TEXT NOT NULL,
  pattern TEXT NOT NULL,
  project_id INTEGER NOT NULL REFERENCES project(id) ON DELETE CASCADE
);
CREATE TABLE entry (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id INTEGER REFERENCES project(id),
  start_ms INTEGER NOT NULL,
  end_ms INTEGER,
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE exclusion (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  pattern TEXT NOT NULL UNIQUE
);
CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO exclusion (pattern) VALUES ('keepass'), ('1password'), ('bitwarden'), ('inprivate'), ('incognito'), ('private browsing');
";

/// Added in version 2: activity levels and screenshots.
const SCHEMA_V2: &str = "
CREATE TABLE activity (
  minute_ms INTEGER PRIMARY KEY,
  tracked INTEGER NOT NULL,
  active INTEGER NOT NULL,
  keyboard INTEGER NOT NULL,
  mouse INTEGER NOT NULL
);
CREATE TABLE screenshot (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  taken_ms INTEGER NOT NULL UNIQUE,
  from_ms INTEGER NOT NULL,
  to_ms INTEGER NOT NULL,
  app TEXT
);
";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Observation {
    pub id: i64,
    pub kind: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub app: Option<String>,
    pub title: Option<String>,
    pub project_id: Option<i64>,
    pub private: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub client: String,
    pub colour: i64,
    #[serde(default)]
    pub billable: bool,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rule {
    pub id: i64,
    /// `app` or `title`
    pub field: String,
    pub pattern: String,
    pub project_id: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub project_id: Option<i64>,
    pub start_ms: i64,
    /// `None` while the timer is running.
    pub end_ms: Option<i64>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Exclusion {
    pub id: i64,
    pub pattern: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub record_titles: bool,
    pub idle_minutes: i64,
    /// 0 keeps activity until the user deletes it.
    pub retention_days: i64,
    pub paused: bool,
    pub onboarded: bool,
    /// `system`, `dark` or `light`
    pub theme: String,
    /// Count the seconds in which the keyboard or mouse was used.
    pub activity_levels: bool,
    /// Screenshots in each ten minutes; 0 takes none.
    pub screenshots_per_slot: i64,
    /// Also take them when no timer is running.
    pub screenshots_always: bool,
    pub blur_screenshots: bool,
    pub notify_screenshots: bool,
    /// Remind me to start a timer when I am working without one.
    pub remind_timer: bool,
    /// 0 sets no goal or limit.
    pub daily_goal_hours: i64,
    pub weekly_limit_hours: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            record_titles: false,
            idle_minutes: 5,
            retention_days: 90,
            paused: false,
            onboarded: false,
            theme: "system".into(),
            activity_levels: false,
            screenshots_per_slot: 0,
            screenshots_always: false,
            blur_screenshots: false,
            notify_screenshots: true,
            remind_timer: false,
            daily_goal_hours: 0,
            weekly_limit_hours: 0,
        }
    }
}

pub struct Store {
    pub(crate) db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Store> {
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;",
        )?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(Error::Invalid("this database was created by a newer version of Tempo"));
        }
        if version < SCHEMA_VERSION {
            let first = if version == 0 { SCHEMA } else { "" };
            db.execute_batch(&format!("BEGIN; {first} {SCHEMA_V2} PRAGMA user_version={SCHEMA_VERSION}; COMMIT;"))?;
        }
        Ok(Store { db })
    }

    // Settings

    pub fn settings(&self) -> Result<Settings> {
        let json: Option<String> = self
            .db
            .query_row("SELECT value FROM setting WHERE key='settings'", [], |r| r.get(0))
            .optional()?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        if !(1..=120).contains(&s.idle_minutes) {
            return Err(Error::Invalid("idle time must be between 1 and 120 minutes"));
        }
        if !(0..=3).contains(&s.screenshots_per_slot) {
            return Err(Error::Invalid("take between 0 and 3 screenshots every ten minutes"));
        }
        if !(0..=24).contains(&s.daily_goal_hours) || !(0..=168).contains(&s.weekly_limit_hours) {
            return Err(Error::Invalid("that many hours do not fit in the period"));
        }
        if s.retention_days < 0 {
            return Err(Error::Invalid("retention cannot be negative"));
        }
        let json = serde_json::to_string(s).map_err(|_| Error::Invalid("settings could not be saved"))?;
        self.db.execute(
            "INSERT INTO setting (key, value) VALUES ('settings', ?1) ON CONFLICT(key) DO UPDATE SET value=?1",
            [json],
        )?;
        Ok(())
    }

    /// Small named values that are not user settings, such as the team link.
    pub fn value(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM setting WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_value(&self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => self.db.execute(
                "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=?2",
                [key, v],
            )?,
            None => self.db.execute("DELETE FROM setting WHERE key=?1", [key])?,
        };
        Ok(())
    }

    /// Whether an application or window title matches the never-record list.
    pub fn is_excluded(&self, app: &str, title: &str) -> Result<bool> {
        let (app, title) = (app.to_lowercase(), title.to_lowercase());
        Ok(self.exclusions()?.iter().any(|e| app.contains(&e.pattern) || title.contains(&e.pattern)))
    }

    // Observations

    pub fn insert_observation(&self, kind: &str, start: i64, end: i64, app: Option<&str>, title: Option<&str>) -> Result<i64> {
        self.db.execute(
            "INSERT INTO observation (kind, start_ms, end_ms, app, title) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![kind, start, end.max(start), app, title],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Returns false when the row no longer exists, for example after the user deleted it.
    pub fn extend_observation(&self, id: i64, end: i64) -> Result<bool> {
        let n = self
            .db
            .execute("UPDATE observation SET end_ms = MAX(start_ms, ?2) WHERE id = ?1", params![id, end])?;
        Ok(n == 1)
    }

    /// Drops observed time from `from` onwards. Entries the user created are left alone.
    pub fn trim_observations(&self, from: i64) -> Result<()> {
        self.db.execute("DELETE FROM observation WHERE start_ms >= ?1", [from])?;
        self.db.execute("UPDATE observation SET end_ms = ?1 WHERE end_ms > ?1", [from])?;
        Ok(())
    }

    pub fn observations(&self, from: i64, to: i64) -> Result<Vec<Observation>> {
        let mut q = self.db.prepare(
            "SELECT o.id, o.kind, o.start_ms, o.end_ms, o.app, o.title, m.project_id, COALESCE(m.private, 0)
             FROM observation o LEFT JOIN mark m ON m.observation_id = o.id
             WHERE o.end_ms > ?1 AND o.start_ms < ?2 ORDER BY o.start_ms, o.id",
        )?;
        let rows = q.query_map(params![from, to], |r| {
            Ok(Observation {
                id: r.get(0)?,
                kind: r.get(1)?,
                start_ms: r.get(2)?,
                end_ms: r.get(3)?,
                app: r.get(4)?,
                title: r.get(5)?,
                project_id: r.get(6)?,
                private: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn mark(&mut self, ids: &[i64], project_id: Option<i64>, private: bool) -> Result<()> {
        let tx = self.db.transaction()?;
        for id in ids {
            if project_id.is_none() && !private {
                tx.execute("DELETE FROM mark WHERE observation_id = ?1", [id])?;
            } else {
                tx.execute(
                    "INSERT OR REPLACE INTO mark (observation_id, project_id, private) VALUES (?1, ?2, ?3)",
                    params![id, project_id, private],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes recorded activity and entries inside `[from, to)`, trimming anything that straddles an edge.
    pub fn delete_range(&mut self, from: i64, to: i64) -> Result<()> {
        if to <= from {
            return Err(Error::Invalid("the end of a range must be after its start"));
        }
        let tx = self.db.transaction()?;
        for table in ["observation", "entry"] {
            // A running timer has no end; treat it as open-ended.
            let end = if table == "entry" { "COALESCE(end_ms, 9223372036854775807)" } else { "end_ms" };
            let (extra_cols, private_copy) = if table == "entry" {
                ("project_id, note", "")
            } else {
                ("kind, app, title", "observation")
            };
            // A span containing the whole range keeps its tail as a new row.
            let tail: Vec<i64> = {
                let mut q = tx.prepare(&format!("SELECT id FROM {table} WHERE start_ms < ?1 AND {end} > ?2"))?;
                let ids = q.query_map(params![from, to], |r| r.get(0))?;
                ids.collect::<std::result::Result<_, _>>()?
            };
            for id in tail {
                tx.execute(
                    &format!("INSERT INTO {table} ({extra_cols}, start_ms, end_ms) SELECT {extra_cols}, ?2, end_ms FROM {table} WHERE id = ?1"),
                    params![id, to],
                )?;
                if private_copy == "observation" {
                    let new_id = tx.last_insert_rowid();
                    tx.execute(
                        "INSERT INTO mark (observation_id, project_id, private) SELECT ?2, project_id, private FROM mark WHERE observation_id = ?1",
                        params![id, new_id],
                    )?;
                }
            }
            tx.execute(&format!("DELETE FROM {table} WHERE start_ms >= ?1 AND {end} <= ?2"), params![from, to])?;
            tx.execute(&format!("UPDATE {table} SET end_ms = ?1 WHERE start_ms < ?1 AND {end} > ?1"), params![from])?;
            tx.execute(&format!("UPDATE {table} SET start_ms = ?2 WHERE start_ms >= ?1 AND start_ms < ?2"), params![from, to])?;
        }
        tx.execute("DELETE FROM activity WHERE minute_ms > ?1 - 60000 AND minute_ms < ?2", params![from, to])?;
        tx.commit()?;
        self.remove_screenshots(from, to)?;
        self.checkpoint()
    }

    /// Deleting a range that reaches into the future must not leave the running timer starting after `now`.
    pub fn clamp_running_timer(&self, now: i64) -> Result<()> {
        self.db.execute("UPDATE entry SET start_ms = ?1 WHERE end_ms IS NULL AND start_ms > ?1", [now])?;
        Ok(())
    }

    pub fn delete_all(&mut self) -> Result<()> {
        self.remove_screenshots(i64::MIN, i64::MAX)?;
        self.db.execute_batch(
            "BEGIN; DELETE FROM activity; DELETE FROM mark; DELETE FROM observation; DELETE FROM entry; DELETE FROM rule; DELETE FROM project; COMMIT; VACUUM;",
        )?;
        self.checkpoint()
    }

    /// Everything recorded from this instant on is still here. 0 when nothing was ever purged.
    pub fn purged_before(&self) -> Result<i64> {
        Ok(self.value("purged_before")?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    /// Call once at start, before anything is sent. Versions before 0.5.0 purged without noting how
    /// far, so an upgraded database is assumed to have lost whatever its retention setting allows.
    pub fn assume_purged(&self, now: i64) -> Result<()> {
        let settings = self.settings()?;
        if settings.onboarded && settings.retention_days > 0 && self.value("purged_before")?.is_none() {
            let cutoff = now - settings.retention_days * 86_400_000;
            self.set_value("purged_before", Some(&cutoff.to_string()))?;
        }
        Ok(())
    }

    pub fn purge_older_than(&mut self, cutoff_ms: i64) -> Result<()> {
        let watermark = self.purged_before()?.max(cutoff_ms);
        self.set_value("purged_before", Some(&watermark.to_string()))?;
        self.db.execute("DELETE FROM observation WHERE end_ms < ?1", [cutoff_ms])?;
        self.db.execute("DELETE FROM activity WHERE minute_ms < ?1", [cutoff_ms])?;
        self.remove_screenshots(i64::MIN, cutoff_ms)?;
        self.checkpoint()
    }

    fn checkpoint(&self) -> Result<()> {
        self.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    // Projects and rules

    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut q = self
            .db
            .prepare("SELECT id, name, client, colour, billable, archived FROM project ORDER BY archived, name")?;
        let rows = q.query_map([], |r| {
            Ok(Project {
                id: r.get(0)?,
                name: r.get(1)?,
                client: r.get(2)?,
                colour: r.get(3)?,
                billable: r.get(4)?,
                archived: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Creates the project when `id` is 0.
    pub fn save_project(&self, p: &Project) -> Result<i64> {
        let name = p.name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(Error::Invalid("a project needs a name of up to 80 characters"));
        }
        if p.id == 0 {
            self.db.execute(
                "INSERT INTO project (name, client, colour, billable, archived) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, p.client.trim(), p.colour, p.billable, p.archived],
            )?;
            return Ok(self.db.last_insert_rowid());
        }
        self.db.execute(
            "UPDATE project SET name=?2, client=?3, colour=?4, billable=?5, archived=?6 WHERE id=?1",
            params![p.id, name, p.client.trim(), p.colour, p.billable, p.archived],
        )?;
        Ok(p.id)
    }

    pub fn rules(&self) -> Result<Vec<Rule>> {
        let mut q = self.db.prepare("SELECT id, field, pattern, project_id FROM rule ORDER BY id")?;
        let rows = q.query_map([], |r| {
            Ok(Rule { id: r.get(0)?, field: r.get(1)?, pattern: r.get(2)?, project_id: r.get(3)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn add_rule(&self, field: &str, pattern: &str, project_id: i64) -> Result<()> {
        let pattern = pattern.trim();
        if !matches!(field, "app" | "title") || pattern.is_empty() {
            return Err(Error::Invalid("a rule needs a field and some text to match"));
        }
        // The first matching rule wins, so an older rule for the same text would hide this one.
        self.db.execute("DELETE FROM rule WHERE field = ?1 AND lower(pattern) = lower(?2)", params![field, pattern])?;
        self.db.execute(
            "INSERT INTO rule (field, pattern, project_id) VALUES (?1, ?2, ?3)",
            params![field, pattern, project_id],
        )?;
        Ok(())
    }

    pub fn delete_rule(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM rule WHERE id = ?1", [id])?;
        Ok(())
    }

    // Exclusions

    pub fn exclusions(&self) -> Result<Vec<Exclusion>> {
        let mut q = self.db.prepare("SELECT id, pattern FROM exclusion ORDER BY pattern")?;
        let rows = q.query_map([], |r| Ok(Exclusion { id: r.get(0)?, pattern: r.get(1)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn add_exclusion(&self, pattern: &str) -> Result<()> {
        let pattern = pattern.trim().to_lowercase();
        if pattern.len() < 2 {
            return Err(Error::Invalid("an exclusion needs at least two characters"));
        }
        self.db.execute("INSERT OR IGNORE INTO exclusion (pattern) VALUES (?1)", [pattern])?;
        Ok(())
    }

    pub fn delete_exclusion(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM exclusion WHERE id = ?1", [id])?;
        Ok(())
    }

    // Entries and the timer

    pub fn entries(&self, from: i64, to: i64) -> Result<Vec<Entry>> {
        let mut q = self.db.prepare(
            "SELECT id, project_id, start_ms, end_ms, note FROM entry
             WHERE (end_ms IS NULL OR end_ms > ?1) AND start_ms < ?2 ORDER BY start_ms, id",
        )?;
        let rows = q.query_map(params![from, to], |r| {
            Ok(Entry { id: r.get(0)?, project_id: r.get(1)?, start_ms: r.get(2)?, end_ms: r.get(3)?, note: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn running_entry(&self) -> Result<Option<Entry>> {
        Ok(self
            .db
            .query_row(
                "SELECT id, project_id, start_ms, note FROM entry WHERE end_ms IS NULL",
                [],
                |r| Ok(Entry { id: r.get(0)?, project_id: r.get(1)?, start_ms: r.get(2)?, end_ms: None, note: r.get(3)? }),
            )
            .optional()?)
    }

    /// Starts a timer, stopping any that is already running.
    pub fn start_timer(&self, project_id: Option<i64>, note: &str, now: i64) -> Result<()> {
        self.stop_timer(now)?;
        self.db.execute(
            "INSERT INTO entry (project_id, start_ms, note) VALUES (?1, ?2, ?3)",
            params![project_id, now, note.trim()],
        )?;
        Ok(())
    }

    pub fn stop_timer(&self, now: i64) -> Result<()> {
        self.db
            .execute("UPDATE entry SET end_ms = MAX(start_ms, ?1) WHERE end_ms IS NULL", [now])?;
        Ok(())
    }

    pub fn add_entry(&self, project_id: Option<i64>, start: i64, end: i64, note: &str) -> Result<()> {
        if end <= start {
            return Err(Error::Invalid("an entry must end after it starts"));
        }
        if !self.entries(start, end)?.is_empty() {
            return Err(Error::Invalid("that overlaps time already entered or a running timer"));
        }
        self.db.execute(
            "INSERT INTO entry (project_id, start_ms, end_ms, note) VALUES (?1, ?2, ?3, ?4)",
            params![project_id, start, end, note.trim()],
        )?;
        Ok(())
    }

    /// Timer and entry time inside `[from, to)`, counting overlapping entries once.
    pub fn entered_ms(&self, from: i64, to: i64, now: i64) -> Result<i64> {
        let (mut total, mut counted_to) = (0, from);
        for e in self.entries(from, to)? {
            let (start, end) = (e.start_ms.max(counted_to), e.end_ms.unwrap_or(now).min(to));
            if end > start {
                total += end - start;
                counted_to = end;
            }
        }
        Ok(total)
    }

    pub fn delete_entry(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM entry WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(s: &Store) -> Vec<(i64, i64)> {
        s.observations(0, i64::MAX).unwrap().iter().map(|o| (o.start_ms, o.end_ms)).collect()
    }

    #[test]
    fn delete_range_trims_splits_and_removes() {
        let mut s = Store::in_memory().unwrap();
        let a = s.insert_observation("active", 0, 100, Some("a"), Some("t")).unwrap();
        s.insert_observation("active", 100, 130, Some("b"), None).unwrap();
        s.insert_observation("active", 130, 200, Some("c"), None).unwrap();
        s.mark(&[a], None, true).unwrap();
        s.delete_range(20, 40).unwrap();
        assert_eq!(spans(&s), vec![(0, 20), (40, 100), (100, 130), (130, 200)]);
        assert!(s.observations(40, 100).unwrap()[0].private, "the split tail keeps its mark");
        s.delete_range(90, 150).unwrap();
        assert_eq!(spans(&s), vec![(0, 20), (40, 90), (150, 200)]);
    }

    #[test]
    fn delete_range_covers_a_running_timer() {
        let mut s = Store::in_memory().unwrap();
        s.start_timer(None, "", 100).unwrap();
        s.delete_range(0, 500).unwrap();
        s.clamp_running_timer(300).unwrap();
        assert_eq!(s.running_entry().unwrap().unwrap().start_ms, 300);
    }

    #[test]
    fn a_new_rule_for_the_same_text_replaces_the_old_one() {
        let s = Store::in_memory().unwrap();
        let project = |name: &str| s.save_project(&Project { id: 0, name: name.into(), client: String::new(), colour: 1, billable: false, archived: false }).unwrap();
        let (a, b) = (project("a"), project("b"));
        s.add_rule("app", "Code", a).unwrap();
        s.add_rule("app", "code", b).unwrap();
        assert_eq!(s.rules().unwrap().iter().map(|r| r.project_id).collect::<Vec<_>>(), vec![b]);
    }

    #[test]
    fn delete_all_leaves_settings_and_exclusions() {
        let mut s = Store::in_memory().unwrap();
        let p = s.save_project(&Project { id: 0, name: "Atlas".into(), client: String::new(), colour: 1, billable: true, archived: false }).unwrap();
        s.add_rule("app", "code", p).unwrap();
        s.add_entry(Some(p), 0, 10, "").unwrap();
        let o = s.insert_observation("active", 0, 10, Some("code"), None).unwrap();
        s.mark(&[o], Some(p), false).unwrap();
        s.delete_all().unwrap();
        assert!(s.projects().unwrap().is_empty() && s.rules().unwrap().is_empty());
        assert!(spans(&s).is_empty() && s.entries(0, 100).unwrap().is_empty());
        assert!(!s.exclusions().unwrap().is_empty());
    }

    #[test]
    fn an_entry_may_not_overlap_another_or_the_running_timer() {
        let s = Store::in_memory().unwrap();
        s.add_entry(None, 100, 200, "").unwrap();
        assert!(s.add_entry(None, 150, 250, "").is_err());
        s.add_entry(None, 200, 300, "touching is fine").unwrap();
        s.start_timer(None, "", 500).unwrap();
        assert!(s.add_entry(None, 400, 600, "").is_err());
        s.add_entry(None, 300, 500, "").unwrap();
        assert_eq!(s.entered_ms(0, 1000, 700).unwrap(), 600);
    }

    #[test]
    fn an_upgraded_database_assumes_its_retention_was_applied() {
        let day = 86_400_000;
        let mut s = Store::in_memory().unwrap();
        s.assume_purged(100 * day).unwrap();
        assert_eq!(s.purged_before().unwrap(), 0, "a new install has lost nothing");
        let mut settings = s.settings().unwrap();
        (settings.onboarded, settings.retention_days, settings.paused) = (true, 7, true);
        s.save_settings(&settings).unwrap();
        s.assume_purged(100 * day).unwrap();
        assert_eq!(s.purged_before().unwrap(), 93 * day);
        s.assume_purged(200 * day).unwrap();
        assert_eq!(s.purged_before().unwrap(), 93 * day, "once only");
        s.purge_older_than(95 * day).unwrap();
        assert_eq!(s.purged_before().unwrap(), 95 * day);
    }

    #[test]
    fn only_one_timer_runs() {
        let s = Store::in_memory().unwrap();
        s.start_timer(None, "one", 10).unwrap();
        s.start_timer(None, "two", 20).unwrap();
        assert_eq!(s.running_entry().unwrap().unwrap().note, "two");
        assert_eq!(s.entries(0, 100).unwrap()[0].end_ms, Some(20));
    }

    #[test]
    fn a_version_1_database_upgrades_and_keeps_its_data() {
        let path = std::env::temp_dir().join(format!("tempo-upgrade-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(&format!("{SCHEMA} PRAGMA user_version=1;")).unwrap();
            db.execute_batch(r#"INSERT INTO setting VALUES ('settings', '{"record_titles":true,"idle_minutes":10,"retention_days":30,"paused":false,"onboarded":true,"theme":"dark"}')"#).unwrap();
        }
        let s = Store::open(&path).unwrap();
        let settings = s.settings().unwrap();
        assert!(settings.onboarded && settings.idle_minutes == 10);
        assert!(settings.screenshots_per_slot == 0 && !settings.activity_levels, "an upgrade never starts new collection");
        assert!(s.screenshots(0, i64::MAX).unwrap().is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn settings_survive_reopening_and_are_validated() {
        let path = std::env::temp_dir().join(format!("tempo-settings-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let s = Store::open(&path).unwrap();
            let mut settings = s.settings().unwrap();
            assert!(!settings.record_titles, "titles are off until the user chooses");
            settings.paused = true;
            s.save_settings(&settings).unwrap();
            settings.idle_minutes = 0;
            assert!(s.save_settings(&settings).is_err());
        }
        assert!(Store::open(&path).unwrap().settings().unwrap().paused);
        let _ = std::fs::remove_file(&path);
    }
}
