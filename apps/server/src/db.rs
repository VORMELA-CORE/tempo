//! Server storage. All instants are UTC milliseconds.

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tempo_core::monitor::file_names;
use tempo_core::team::{Share, SharedEntry, SharedShot, SharedSlot};

pub const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
/// Raised whenever an existing database needs changing.
const SCHEMA_VERSION: i64 = 1;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS member (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  token_hash BLOB NOT NULL UNIQUE,
  rate REAL NOT NULL DEFAULT 0,
  last_sync_ms INTEGER
);
CREATE TABLE IF NOT EXISTS entry (
  member_id INTEGER NOT NULL REFERENCES member(id) ON DELETE CASCADE,
  start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL,
  project TEXT NOT NULL, note TEXT NOT NULL, manual_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS entry_member ON entry(member_id, start_ms);
CREATE TABLE IF NOT EXISTS slot (
  member_id INTEGER NOT NULL REFERENCES member(id) ON DELETE CASCADE,
  start_ms INTEGER NOT NULL,
  tracked INTEGER NOT NULL, active INTEGER NOT NULL, keyboard INTEGER NOT NULL, mouse INTEGER NOT NULL,
  PRIMARY KEY (member_id, start_ms)
);
CREATE TABLE IF NOT EXISTS app_usage (
  member_id INTEGER NOT NULL REFERENCES member(id) ON DELETE CASCADE,
  day_ms INTEGER NOT NULL, app TEXT NOT NULL, ms INTEGER NOT NULL,
  PRIMARY KEY (member_id, day_ms, app)
);
CREATE TABLE IF NOT EXISTS shot (
  member_id INTEGER NOT NULL REFERENCES member(id) ON DELETE CASCADE,
  taken_ms INTEGER NOT NULL, app TEXT NOT NULL,
  PRIMARY KEY (member_id, taken_ms)
);
-- Pictures a manager removed, so the member's computer does not send them again.
CREATE TABLE IF NOT EXISTS removed_shot (
  member_id INTEGER NOT NULL REFERENCES member(id) ON DELETE CASCADE,
  taken_ms INTEGER NOT NULL,
  PRIMARY KEY (member_id, taken_ms)
);
-- Each member's own calendar days, so totals match what their app shows.
CREATE TABLE IF NOT EXISTS member_day (
  member_id INTEGER NOT NULL REFERENCES member(id) ON DELETE CASCADE,
  date TEXT NOT NULL, start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL, offset_min INTEGER NOT NULL,
  PRIMARY KEY (member_id, date)
);
";

#[derive(Debug, Clone)]
pub struct Member {
    pub id: i64,
    pub name: String,
    /// Pay for an hour, in the team's currency.
    pub rate: f64,
    pub last_sync_ms: Option<i64>,
    /// Whether one computer is using the code. Another is refused until a manager unlinks it.
    pub linked: bool,
}

/// One day as a member's computer counts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub from_ms: i64,
    pub to_ms: i64,
    pub offset_min: i64,
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub team: String,
    pub screenshots_per_slot: i64,
    pub blur: bool,
}

pub struct Db {
    db: Connection,
    dir: PathBuf,
}

fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn new_token() -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn short(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

impl Db {
    pub fn open(dir: &Path) -> Result<Db> {
        std::fs::create_dir_all(dir)?;
        let db = Connection::open(dir.join("team.db"))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;")?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err("this data was written by a newer version of tempo-server".into());
        }
        db.execute_batch(SCHEMA)?;
        if version < 1 {
            db.execute_batch(&format!(
                "BEGIN; ALTER TABLE member ADD COLUMN device TEXT NOT NULL DEFAULT ''; PRAGMA user_version={SCHEMA_VERSION}; COMMIT;"
            ))?;
        }
        Ok(Db { db, dir: dir.to_path_buf() })
    }

    /// Copies the database, consistent while the server runs, and the pictures it lists.
    pub fn backup(&self, to: &Path) -> Result<usize> {
        if to.read_dir().is_ok_and(|mut entries| entries.next().is_some()) {
            return Err("the backup folder must be empty".into());
        }
        std::fs::create_dir_all(to)?;
        let file = to.join("team.db");
        self.db.execute("VACUUM INTO ?1", [file.to_str().ok_or("the backup path is not text")?])?;
        // Read the list from the copy, so a picture deleted a moment ago is not carried along.
        let copy = Db { db: Connection::open(&file)?, dir: to.to_path_buf() };
        let mut pictures = 0;
        let mut q = copy.db.prepare("SELECT member_id, taken_ms FROM shot")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (member, taken_ms) = row?;
            for thumb in [false, true] {
                let target = copy.shot_path(member, taken_ms, thumb);
                std::fs::create_dir_all(copy.shot_dir(member))?;
                match std::fs::copy(self.shot_path(member, taken_ms, thumb), target) {
                    Ok(_) => pictures += 1,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Ok(pictures)
    }

    /// Ties a code to the first computer that sends with it. False when another one holds it.
    pub fn claim(&self, member: i64, device: &str, bind: bool) -> Result<bool> {
        let held: String = self.db.query_row("SELECT device FROM member WHERE id=?1", [member], |r| r.get(0))?;
        if held.is_empty() && bind && !device.is_empty() {
            self.db.execute("UPDATE member SET device=?2 WHERE id=?1", params![member, short(device, 64)])?;
        }
        Ok(held.is_empty() || held == short(device, 64))
    }

    pub fn unlink(&self, member: i64) -> Result<()> {
        self.db.execute("UPDATE member SET device='' WHERE id=?1", [member])?;
        Ok(())
    }

    fn day_where(&self, member: i64, order: &str, date: &str) -> Result<Option<(String, Day)>> {
        let sql = format!("SELECT date, start_ms, end_ms, offset_min FROM member_day WHERE member_id=?1 AND {order}");
        Ok(self
            .db
            .query_row(&sql, params![member, date], |r| {
                Ok((r.get(0)?, Day { from_ms: r.get(1)?, to_ms: r.get(2)?, offset_min: r.get(3)? }))
            })
            .optional()?)
    }

    /// The member's own day, if their computer has reported it.
    pub fn day(&self, member: i64, date: &str) -> Result<Option<Day>> {
        Ok(self.day_where(member, "date=?2", date)?.map(|(_, d)| d))
    }

    /// How far the member's clock was from UTC around `date`.
    pub fn offset_near(&self, member: i64, date: &str) -> Result<Option<i64>> {
        let order = "?2 IS NOT NULL ORDER BY ABS(julianday(date) - julianday(?2)) LIMIT 1";
        Ok(self.day_where(member, order, date)?.map(|(_, d)| d.offset_min))
    }

    fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM setting WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn policy(&self) -> Result<Policy> {
        Ok(Policy {
            team: self.setting("team")?.unwrap_or_else(|| "My team".into()),
            screenshots_per_slot: self.setting("per_slot")?.and_then(|v| v.parse().ok()).unwrap_or(1),
            blur: self.setting("blur")?.is_some_and(|v| v == "1"),
        })
    }

    pub fn save_policy(&self, p: &Policy) -> Result<()> {
        let values = [
            ("team", short(p.team.trim(), 80)),
            ("per_slot", p.screenshots_per_slot.clamp(0, 3).to_string()),
            ("blur", u8::from(p.blur).to_string()),
        ];
        for (key, value) in values {
            self.db.execute(
                "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=?2",
                params![key, value],
            )?;
        }
        Ok(())
    }

    /// Returns the member's code, which is stored only as a hash and cannot be shown again.
    pub fn add_member(&self, name: &str, rate: f64) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a member needs a name".into());
        }
        let token = new_token()?;
        self.db.execute(
            "INSERT INTO member (name, token_hash, rate) VALUES (?1, ?2, ?3)",
            params![short(name, 80), hash(&token), valid_rate(rate)],
        )?;
        Ok(token)
    }

    pub fn members(&self) -> Result<Vec<Member>> {
        let mut q = self.db.prepare("SELECT id, name, rate, last_sync_ms, device <> '' FROM member ORDER BY name")?;
        let rows = q.query_map([], |r| {
            Ok(Member { id: r.get(0)?, name: r.get(1)?, rate: r.get(2)?, last_sync_ms: r.get(3)?, linked: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn member(&self, id: i64) -> Result<Option<Member>> {
        Ok(self.members()?.into_iter().find(|m| m.id == id))
    }

    pub fn member_for(&self, token: &str) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT id FROM member WHERE token_hash=?1", [hash(token)], |r| r.get(0)).optional()?)
    }

    pub fn set_rate(&self, id: i64, rate: f64) -> Result<()> {
        self.db.execute("UPDATE member SET rate=?2 WHERE id=?1", params![id, valid_rate(rate)])?;
        Ok(())
    }

    /// Revokes the code and deletes everything held about the member.
    pub fn remove_member(&self, id: i64) -> Result<()> {
        match std::fs::remove_dir_all(self.shot_dir(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.db.execute("DELETE FROM member WHERE id=?1", [id])?;
        Ok(())
    }

    fn shot_dir(&self, member: i64) -> PathBuf {
        self.dir.join("shots").join(member.to_string())
    }

    pub fn shot_path(&self, member: i64, taken_ms: i64, thumb: bool) -> PathBuf {
        let [full, small] = file_names(taken_ms);
        self.shot_dir(member).join(if thumb { small } else { full })
    }

    fn remove_shot_files(&self, member: i64, taken_ms: i64) -> Result<()> {
        for thumb in [false, true] {
            match std::fs::remove_file(self.shot_path(member, taken_ms, thumb)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        self.db.execute("DELETE FROM shot WHERE member_id=?1 AND taken_ms=?2", [member, taken_ms])?;
        Ok(())
    }

    /// A manager removes one picture for good.
    pub fn delete_shot(&self, member: i64, taken_ms: i64) -> Result<()> {
        self.remove_shot_files(member, taken_ms)?;
        self.db.execute("INSERT OR IGNORE INTO removed_shot (member_id, taken_ms) VALUES (?1, ?2)", [member, taken_ms])?;
        Ok(())
    }

    pub fn has_shot(&self, member: i64, taken_ms: i64) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT 1 FROM shot WHERE member_id=?1 AND taken_ms=?2", [member, taken_ms], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Replaces what is held for the window, and returns the pictures still to be uploaded.
    pub fn replace(&mut self, member: i64, share: &Share, now: i64) -> Result<Vec<i64>> {
        let (from, to) = (share.from_ms, share.to_ms);
        let inside = |t: i64| t >= from && t < to;
        let tx = self.db.transaction()?;
        // An entry reaching back past the window keeps its earlier part.
        tx.execute("DELETE FROM entry WHERE member_id=?1 AND start_ms>=?2 AND start_ms<?3", [member, from, to])?;
        tx.execute("UPDATE entry SET end_ms=?2 WHERE member_id=?1 AND start_ms<?2 AND end_ms>?2", [member, from])?;
        for e in share.entries.iter().filter(|e| inside(e.start_ms) && e.end_ms > e.start_ms && e.end_ms <= to) {
            tx.execute(
                "INSERT INTO entry VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![member, e.start_ms, e.end_ms, short(&e.project, 80), short(&e.note, 500), e.manual_ms.clamp(0, e.end_ms - e.start_ms)],
            )?;
        }
        tx.execute("DELETE FROM slot WHERE member_id=?1 AND start_ms>?2 - 600000 AND start_ms<?3", [member, from, to])?;
        for s in share.slots.iter().filter(|s| s.start_ms > from - 600_000 && s.start_ms < to) {
            let tracked = s.tracked.clamp(0, 600);
            tx.execute(
                "INSERT OR REPLACE INTO slot VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![member, s.start_ms, tracked, s.active.clamp(0, tracked), s.keyboard.clamp(0, tracked), s.mouse.clamp(0, tracked)],
            )?;
        }
        // Days are 23 to 25 hours long; 22 reaches this window's first day but never the one before.
        tx.execute("DELETE FROM app_usage WHERE member_id=?1 AND day_ms>?2 AND day_ms<?3", [member, from - 22 * HOUR_MS, to])?;
        for a in share.apps.iter().filter(|a| a.day_ms > from - DAY_MS && a.day_ms < to) {
            tx.execute(
                "INSERT OR REPLACE INTO app_usage VALUES (?1, ?2, ?3, ?4)",
                params![member, a.day_ms, short(&a.app, 200), a.ms.clamp(0, DAY_MS)],
            )?;
        }
        let plausible = share.days.iter().take(40).filter(|d| {
            let length = d.end_ms - d.start_ms;
            (20 * HOUR_MS..=28 * HOUR_MS).contains(&length)
                && d.utc_offset_min.abs() <= 18 * 60
                && d.start_ms > from - 2 * DAY_MS
                && d.start_ms < to
        });
        for d in plausible {
            // Noon of the member's day, shifted to their clock, names the date.
            let noon = d.start_ms + 12 * HOUR_MS + d.utc_offset_min * 60_000;
            let Some(date) = chrono::DateTime::from_timestamp_millis(noon).map(|t| t.date_naive().to_string()) else { continue };
            tx.execute(
                "INSERT OR REPLACE INTO member_day VALUES (?1, ?2, ?3, ?4, ?5)",
                params![member, date, d.start_ms, d.end_ms, d.utc_offset_min],
            )?;
        }
        tx.execute("UPDATE member SET last_sync_ms=?2 WHERE id=?1", [member, now])?;
        tx.commit()?;

        let listed: Vec<&SharedShot> = share.shots.iter().filter(|s| inside(s.taken_ms)).collect();
        for held in self.shots(member, from, to)? {
            if !listed.iter().any(|s| s.taken_ms == held.taken_ms) {
                self.remove_shot_files(member, held.taken_ms)?;
            }
        }
        let mut need = Vec::new();
        for s in listed {
            let removed = self
                .db
                .query_row("SELECT 1 FROM removed_shot WHERE member_id=?1 AND taken_ms=?2", [member, s.taken_ms], |_| Ok(()))
                .optional()?
                .is_some();
            if removed {
                continue;
            }
            self.db.execute(
                "INSERT OR IGNORE INTO shot VALUES (?1, ?2, ?3)",
                params![member, s.taken_ms, short(s.app.as_deref().unwrap_or_default(), 200)],
            )?;
            if !self.shot_path(member, s.taken_ms, false).exists() || !self.shot_path(member, s.taken_ms, true).exists() {
                need.push(s.taken_ms);
            }
        }
        Ok(need)
    }

    pub fn save_picture(&self, member: i64, taken_ms: i64, thumb: bool, bytes: &[u8]) -> Result<()> {
        std::fs::create_dir_all(self.shot_dir(member))?;
        // Written aside first, so a full disk never leaves half a picture that looks complete.
        let path = self.shot_path(member, taken_ms, thumb);
        let part = path.with_extension("part");
        std::fs::write(&part, bytes)?;
        std::fs::rename(part, path)?;
        Ok(())
    }

    pub fn entries(&self, member: i64, from: i64, to: i64) -> Result<Vec<SharedEntry>> {
        let mut q = self.db.prepare(
            "SELECT start_ms, end_ms, project, note, manual_ms FROM entry
             WHERE member_id=?1 AND end_ms>?2 AND start_ms<?3 ORDER BY start_ms",
        )?;
        let rows = q.query_map([member, from, to], |r| {
            Ok(SharedEntry { start_ms: r.get(0)?, end_ms: r.get(1)?, project: r.get(2)?, note: r.get(3)?, manual_ms: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn slots(&self, member: i64, from: i64, to: i64) -> Result<Vec<SharedSlot>> {
        let mut q = self.db.prepare(
            "SELECT start_ms, tracked, active, keyboard, mouse FROM slot
             WHERE member_id=?1 AND start_ms>=?2 AND start_ms<?3 ORDER BY start_ms",
        )?;
        let rows = q.query_map([member, from, to], |r| {
            Ok(SharedSlot { start_ms: r.get(0)?, tracked: r.get(1)?, active: r.get(2)?, keyboard: r.get(3)?, mouse: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn shots(&self, member: i64, from: i64, to: i64) -> Result<Vec<SharedShot>> {
        let mut q = self.db.prepare(
            "SELECT taken_ms, app FROM shot WHERE member_id=?1 AND taken_ms>=?2 AND taken_ms<?3 ORDER BY taken_ms",
        )?;
        let rows = q.query_map([member, from, to], |r| Ok(SharedShot { taken_ms: r.get(0)?, app: r.get(1)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn apps(&self, member: i64, from: i64, to: i64) -> Result<Vec<(String, i64)>> {
        let mut q = self.db.prepare(
            "SELECT app, SUM(ms) FROM app_usage WHERE member_id=?1 AND day_ms>=?2 AND day_ms<?3
             GROUP BY app ORDER BY 2 DESC",
        )?;
        let rows = q.query_map([member, from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn purge(&self, cutoff_ms: i64) -> Result<()> {
        let old: Vec<(i64, i64)> = {
            let mut q = self.db.prepare("SELECT member_id, taken_ms FROM shot WHERE taken_ms<?1")?;
            let rows = q.query_map([cutoff_ms], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        for (member, taken_ms) in old {
            self.remove_shot_files(member, taken_ms)?;
        }
        for sql in [
            "DELETE FROM entry WHERE end_ms<?1",
            "DELETE FROM slot WHERE start_ms<?1",
            "DELETE FROM app_usage WHERE day_ms<?1",
            "DELETE FROM removed_shot WHERE taken_ms<?1",
            "DELETE FROM member_day WHERE end_ms<?1",
        ] {
            self.db.execute(sql, [cutoff_ms])?;
        }
        Ok(())
    }
}

fn valid_rate(rate: f64) -> f64 {
    if rate.is_finite() && rate >= 0.0 { rate } else { 0.0 }
}
