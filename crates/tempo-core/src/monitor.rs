//! Activity levels and screenshots. Activity is a count of seconds in which the keyboard or mouse
//! was used; which keys or where the pointer went is never known here.

use crate::{Error, Result, Store};
use rusqlite::params;
use serde::Serialize;
use std::path::PathBuf;

pub const MINUTE_MS: i64 = 60_000;
/// Activity is reported, and screenshots are scheduled, in ten-minute slots.
pub const SLOT_MS: i64 = 10 * MINUTE_MS;
/// A capture this late means the machine slept, so it is skipped.
const LATE_MS: i64 = 15_000;

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Slot {
    pub start_ms: i64,
    /// Seconds counted.
    pub tracked: i64,
    /// Seconds with any input. `keyboard` and `mouse` are zero where the system cannot tell them apart.
    pub active: i64,
    pub keyboard: i64,
    pub mouse: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Screenshot {
    pub id: i64,
    pub taken_ms: i64,
    /// The stretch of time this picture stands for. Deleting it deletes that time.
    pub from_ms: i64,
    pub to_ms: i64,
    pub app: Option<String>,
}

/// What one second of the day looked like to the input devices.
#[derive(Debug, Clone, Copy, Default)]
pub struct Second {
    pub idle_ms: i64,
    pub locked: bool,
    pub keyboard: bool,
    pub mouse: bool,
}

pub fn file_names(taken_ms: i64) -> [String; 2] {
    [format!("{taken_ms}.jpg"), format!("{taken_ms}.thumb.jpg")]
}

impl Store {
    /// Where pictures live: beside the database. `None` for an in-memory store.
    pub fn screens_dir(&self) -> Option<PathBuf> {
        let db = self.db.path().filter(|p| !p.is_empty())?;
        Some(std::path::Path::new(db).parent()?.join("screens"))
    }

    /// Counts one second. Time away only counts while a timer says the user is working.
    pub fn count_second(&self, now: i64, second: Second) -> Result<()> {
        let settings = self.settings()?;
        if settings.paused || !settings.activity_levels || second.locked {
            return Ok(());
        }
        if second.idle_ms >= settings.idle_minutes * MINUTE_MS && self.running_entry()?.is_none() {
            return Ok(());
        }
        let active = second.keyboard || second.mouse || second.idle_ms < 1000;
        self.db.execute(
            "INSERT INTO activity (minute_ms, tracked, active, keyboard, mouse) VALUES (?1, 1, ?2, ?3, ?4)
             ON CONFLICT(minute_ms) DO UPDATE SET tracked = MIN(tracked + 1, 60),
               active = MIN(active + ?2, 60), keyboard = MIN(keyboard + ?3, 60), mouse = MIN(mouse + ?4, 60)",
            params![now - now.rem_euclid(MINUTE_MS), active, second.keyboard, second.mouse],
        )?;
        Ok(())
    }

    /// One row per minute, oldest first.
    pub fn minutes(&self, from: i64, to: i64) -> Result<Vec<Slot>> {
        let mut q = self.db.prepare(
            "SELECT minute_ms, tracked, active, keyboard, mouse FROM activity
             WHERE minute_ms >= ?1 AND minute_ms < ?2 ORDER BY minute_ms",
        )?;
        let rows = q.query_map(params![from, to], |r| {
            Ok(Slot { start_ms: r.get(0)?, tracked: r.get(1)?, active: r.get(2)?, keyboard: r.get(3)?, mouse: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn slots(&self, from: i64, to: i64) -> Result<Vec<Slot>> {
        Ok(into_slots(&self.minutes(from, to)?))
    }

    pub fn add_screenshot(&self, taken_ms: i64, from_ms: i64, to_ms: i64, app: Option<&str>) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO screenshot (taken_ms, from_ms, to_ms, app) VALUES (?1, ?2, ?3, ?4)",
            params![taken_ms, from_ms, to_ms, app],
        )?;
        Ok(())
    }

    pub fn screenshots(&self, from: i64, to: i64) -> Result<Vec<Screenshot>> {
        let mut q = self.db.prepare(
            "SELECT id, taken_ms, from_ms, to_ms, app FROM screenshot
             WHERE taken_ms >= ?1 AND taken_ms < ?2 ORDER BY taken_ms",
        )?;
        let rows = q.query_map(params![from, to], |r| {
            Ok(Screenshot { id: r.get(0)?, taken_ms: r.get(1)?, from_ms: r.get(2)?, to_ms: r.get(3)?, app: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn screenshot(&self, id: i64) -> Result<Screenshot> {
        self.screenshots(0, i64::MAX)?.into_iter().find(|s| s.id == id).ok_or(Error::Invalid("that screenshot is gone"))
    }

    /// As in other time trackers, removing a picture also removes the time it stands for.
    pub fn delete_screenshot(&mut self, id: i64) -> Result<()> {
        let shot = self.screenshot(id)?;
        self.delete_range(shot.from_ms, shot.to_ms)?;
        // A slow capture can be stamped just past its stretch; the chosen picture must go regardless.
        self.remove_screenshots(shot.taken_ms, shot.taken_ms + 1)
    }

    /// Removes the pictures taken in `[from, to)`, files first so none is left without a record.
    pub(crate) fn remove_screenshots(&self, from: i64, to: i64) -> Result<()> {
        if let Some(dir) = self.screens_dir() {
            for shot in self.screenshots(from, to)? {
                for name in file_names(shot.taken_ms) {
                    match std::fs::remove_file(dir.join(name)) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                        _ => {}
                    }
                }
            }
        }
        self.db.execute("DELETE FROM screenshot WHERE taken_ms >= ?1 AND taken_ms < ?2", params![from, to])?;
        Ok(())
    }
}

/// Groups minute rows into ten-minute slots.
pub fn into_slots(minutes: &[Slot]) -> Vec<Slot> {
    let mut slots: Vec<Slot> = Vec::new();
    for m in minutes {
        let start_ms = m.start_ms - m.start_ms.rem_euclid(SLOT_MS);
        match slots.last_mut() {
            Some(s) if s.start_ms == start_ms => {
                s.tracked += m.tracked;
                s.active += m.active;
                s.keyboard += m.keyboard;
                s.mouse += m.mouse;
            }
            _ => slots.push(Slot { start_ms, ..*m }),
        }
    }
    slots
}

/// Picks a moment at random inside each part of a ten-minute slot.
#[derive(Default)]
pub struct Shooter {
    slot: Option<(i64, i64)>,
    /// `(at, from, to)`, earliest first.
    planned: Vec<(i64, i64, i64)>,
}

impl Shooter {
    /// Returns the stretch a picture taken now stands for, if one is due. `seed` only matters when a
    /// new slot begins.
    pub fn due(&mut self, now: i64, per_slot: i64, seed: u64) -> Option<(i64, i64)> {
        if per_slot <= 0 {
            self.slot = None;
            return None;
        }
        let start = now - now.rem_euclid(SLOT_MS);
        if self.slot != Some((start, per_slot)) {
            self.slot = Some((start, per_slot));
            let part = SLOT_MS / per_slot;
            self.planned = (0..per_slot)
                .map(|k| {
                    let from = start + k * part;
                    let offset = (mix(seed.wrapping_add(k as u64)) % part as u64) as i64;
                    (from + offset, from, from + part)
                })
                .filter(|(at, _, _)| *at >= now)
                .collect();
        }
        let &(at, from, to) = self.planned.first()?;
        if now < at {
            return None;
        }
        self.planned.remove(0);
        (now - at < LATE_MS).then_some((from, to))
    }
}

/// SplitMix64: spreads a seed evenly. Not for secrets.
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counting() -> Store {
        let s = Store::in_memory().unwrap();
        let mut settings = s.settings().unwrap();
        settings.activity_levels = true;
        s.save_settings(&settings).unwrap();
        s
    }

    fn second(idle_ms: i64, keyboard: bool, mouse: bool) -> Second {
        Second { idle_ms, keyboard, mouse, locked: false }
    }

    #[test]
    fn seconds_add_up_into_ten_minute_slots() {
        let s = counting();
        for sec in 0..900 {
            let sample = if sec % 3 == 0 { second(0, true, false) } else { second(5_000, false, false) };
            s.count_second(sec * 1000, sample).unwrap();
        }
        let slots = s.slots(0, i64::MAX).unwrap();
        assert_eq!(slots.iter().map(|x| (x.start_ms, x.tracked, x.active, x.keyboard, x.mouse)).collect::<Vec<_>>(),
            vec![(0, 600, 200, 200, 0), (SLOT_MS, 300, 100, 100, 0)]);
    }

    #[test]
    fn time_away_counts_only_while_a_timer_runs() {
        let s = counting();
        let away = second(10 * MINUTE_MS, false, false);
        s.count_second(1000, away).unwrap();
        assert!(s.minutes(0, i64::MAX).unwrap().is_empty());
        s.start_timer(None, "", 0).unwrap();
        s.count_second(2000, away).unwrap();
        assert_eq!(s.minutes(0, i64::MAX).unwrap()[0].tracked, 1);
    }

    #[test]
    fn nothing_is_counted_while_locked_paused_or_switched_off() {
        let s = counting();
        s.count_second(1000, Second { locked: true, ..Default::default() }).unwrap();
        let mut settings = s.settings().unwrap();
        settings.paused = true;
        s.save_settings(&settings).unwrap();
        s.count_second(2000, second(0, true, true)).unwrap();
        settings.paused = false;
        settings.activity_levels = false;
        s.save_settings(&settings).unwrap();
        s.count_second(3000, second(0, true, true)).unwrap();
        assert!(s.minutes(0, i64::MAX).unwrap().is_empty());
    }

    #[test]
    fn each_part_of_a_slot_gets_one_capture() {
        for per_slot in 1..=3 {
            let mut shooter = Shooter::default();
            let taken: Vec<(i64, (i64, i64))> = (0..2 * SLOT_MS / 1000)
                .filter_map(|sec| shooter.due(sec * 1000, per_slot, 7 + sec as u64).map(|span| (sec * 1000, span)))
                .collect();
            assert_eq!(taken.len() as i64, 2 * per_slot);
            assert!(taken.iter().all(|(at, (from, to))| at >= from && *at <= *to));
        }
        assert_eq!(Shooter::default().due(0, 0, 1), None);
    }

    #[test]
    fn a_capture_missed_during_sleep_is_skipped() {
        let mut shooter = Shooter::default();
        assert_eq!(shooter.due(0, 1, 3), None, "planned for later in the slot");
        let at = shooter.planned[0].0;
        assert_eq!(shooter.due(at + LATE_MS, 1, 3), None);
        assert!(shooter.planned.is_empty());
    }

    #[test]
    fn deleting_a_screenshot_removes_its_files_and_its_time() {
        let dir = std::env::temp_dir().join(format!("tempo-shots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("screens")).unwrap();
        let mut s = Store::open(&dir.join("tempo.db")).unwrap();
        let mut settings = s.settings().unwrap();
        settings.activity_levels = true;
        s.save_settings(&settings).unwrap();
        s.insert_observation("active", 0, 2 * SLOT_MS, Some("x"), None).unwrap();
        s.count_second(1000, second(0, true, false)).unwrap();
        s.count_second(SLOT_MS + 1000, second(0, true, false)).unwrap();
        for at in [5000, SLOT_MS + 5000] {
            for name in file_names(at) {
                std::fs::write(dir.join("screens").join(name), b"jpg").unwrap();
            }
        }
        s.add_screenshot(5000, 0, SLOT_MS, None).unwrap();
        s.add_screenshot(SLOT_MS + 5000, SLOT_MS, 2 * SLOT_MS, None).unwrap();
        let first = s.screenshots(0, i64::MAX).unwrap()[0].id;
        s.delete_screenshot(first).unwrap();
        assert!(!dir.join("screens/5000.jpg").exists() && !dir.join("screens/5000.thumb.jpg").exists());
        assert!(dir.join(format!("screens/{}.jpg", SLOT_MS + 5000)).exists());
        assert_eq!(s.observations(0, i64::MAX).unwrap()[0].start_ms, SLOT_MS);
        assert_eq!(s.minutes(0, i64::MAX).unwrap().len(), 1);
        s.add_screenshot(2 * SLOT_MS + 1, SLOT_MS, 2 * SLOT_MS, None).unwrap();
        let late = s.screenshots(0, i64::MAX).unwrap().pop().unwrap().id;
        s.delete_screenshot(late).unwrap();
        assert!(s.screenshot(late).is_err(), "a picture stamped after its stretch is still deleted");
        s.delete_all().unwrap();
        assert_eq!(std::fs::read_dir(dir.join("screens")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
