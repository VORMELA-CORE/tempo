//! What a team member's computer sends to the team server: only time inside a timer or time entry.
//! Window titles, time outside the timer and blocks marked private are never included.

use crate::monitor::{into_slots, Screenshot, Slot, MINUTE_MS};
use crate::{timeline, Result, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedEntry {
    pub start_ms: i64,
    pub end_ms: i64,
    pub project: String,
    pub note: String,
    /// Milliseconds of this entry with no recorded activity behind it.
    pub manual_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedApp {
    pub day_ms: i64,
    pub app: String,
    pub ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedShot {
    pub taken_ms: i64,
    pub app: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedSlot {
    pub start_ms: i64,
    pub tracked: i64,
    pub active: i64,
    pub keyboard: i64,
    pub mouse: i64,
}

/// One of the member's own calendar days, so the dashboard adds up the same days the app shows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedDay {
    pub start_ms: i64,
    pub end_ms: i64,
    pub utc_offset_min: i64,
}

/// Everything shared for `[from, to)`. The server replaces what it held for that window, so
/// deletions reach it too.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Share {
    pub from_ms: i64,
    pub to_ms: i64,
    pub entries: Vec<SharedEntry>,
    pub slots: Vec<SharedSlot>,
    pub apps: Vec<SharedApp>,
    pub shots: Vec<SharedShot>,
    /// Absent from versions before 0.5.0.
    #[serde(default)]
    pub days: Vec<SharedDay>,
}

const DAY_MS: i64 = 86_400_000;
/// Changes and deletions this recent are carried to the server on every send.
const REWRITE_MS: i64 = 14 * DAY_MS;
/// The server refuses a window longer than 40 days.
const CHUNK_MS: i64 = 35 * DAY_MS;

/// The start of the day after the one holding `ms`. A day is never longer than 36 hours.
fn next_day(ms: i64, day_of: impl Fn(i64) -> i64) -> i64 {
    let next = day_of(day_of(ms) + DAY_MS * 3 / 2);
    if next > ms { next } else { ms + DAY_MS }
}

/// What may be purged without losing anything the team has not received. A server that has refused
/// this person's code will never receive it, so their own retention setting applies again.
pub fn purge_cutoff(wanted: i64, since: i64, last_sync: Option<i64>, refused: bool, day_of: impl Fn(i64) -> i64) -> i64 {
    if refused {
        return wanted;
    }
    wanted.min(day_of(last_sync.unwrap_or(since)))
}

/// The windows to send now, oldest first. They reach back to the last successful send however long
/// ago that was, and never over time this computer has already purged.
pub fn windows(
    since: i64,
    last_sync: Option<i64>,
    purged_before: i64,
    now: i64,
    day_of: impl Fn(i64) -> i64,
) -> Vec<(i64, i64)> {
    let oldest = last_sync.unwrap_or(since).min(now - REWRITE_MS);
    let mut from = since.max(day_of(oldest));
    if from < purged_before {
        from = if day_of(purged_before) == purged_before { purged_before } else { next_day(purged_before, &day_of) };
    }
    let mut out = Vec::new();
    while from < now {
        let to = if now - from > CHUNK_MS { day_of(from + CHUNK_MS) } else { now };
        out.push((from, to));
        from = to;
    }
    out
}

/// The member's days touched by `[from, to)`.
pub fn days(from: i64, to: i64, day_of: impl Fn(i64) -> i64, offset_min: impl Fn(i64) -> i64) -> Vec<SharedDay> {
    let mut out = Vec::new();
    let mut start_ms = day_of(from);
    while start_ms < to {
        let end_ms = next_day(start_ms, &day_of);
        out.push(SharedDay { start_ms, end_ms, utc_offset_min: offset_min(start_ms + DAY_MS / 2) });
        start_ms = end_ms;
    }
    out
}

/// `[start, end)` cut at each midnight.
fn by_day(mut start: i64, end: i64, day_of: impl Fn(i64) -> i64) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    while start < end {
        let cut = next_day(start, &day_of).min(end);
        out.push((start, cut));
        start = cut;
    }
    out
}

/// Plain HTTP carries the token and screenshots unprotected, so it is only allowed on this computer
/// or a private network.
pub fn address_allowed(url: &str) -> bool {
    if let Some(rest) = url.strip_prefix("https://") {
        return !rest.is_empty();
    }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or_default();
    host == "localhost"
        || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback())
}

/// `day_of` maps an instant to the start of its local day.
pub fn share(store: &Store, from: i64, to: i64, now: i64, day_of: impl Fn(i64) -> i64) -> Result<Share> {
    let projects = store.projects()?;
    let segments = timeline(store, from, to, now)?.segments;
    // Sent without overlaps, so the server can simply add them up.
    let mut sent_to = from;
    let mut entries: Vec<SharedEntry> = Vec::new();
    for e in store.entries(from, to)? {
        let (start, end) = (e.start_ms.max(sent_to), e.end_ms.unwrap_or(now).min(to));
        sent_to = sent_to.max(end);
        let project = projects.iter().find(|p| Some(p.id) == e.project_id).map(|p| p.name.clone()).unwrap_or_default();
        // One piece for each day, so time added by hand is counted on the day it belongs to.
        for (start_ms, end_ms) in by_day(start, end, &day_of) {
            entries.push(SharedEntry {
                start_ms,
                end_ms,
                project: project.clone(),
                note: e.note.clone(),
                manual_ms: segments
                    .iter()
                    .filter(|s| s.entry_id == Some(e.id) && s.observation_id.is_none())
                    .map(|s| (s.end_ms.min(end_ms) - s.start_ms.max(start_ms)).max(0))
                    .sum(),
            });
        }
    }

    let private: Vec<(i64, i64)> =
        segments.iter().filter(|s| s.certainty == "private").map(|s| (s.start_ms, s.end_ms)).collect();
    let shared = |start: i64, end: i64| {
        entries.iter().any(|e| start < e.end_ms && end > e.start_ms)
            && !private.iter().any(|&(s, e)| start < e && end > s)
    };

    let mut apps: BTreeMap<(i64, String), i64> = BTreeMap::new();
    for s in segments.iter().filter(|s| s.entry_id.is_some() && s.kind == "active" && s.certainty != "private") {
        if let Some(app) = &s.app {
            for (start, end) in by_day(s.start_ms, s.end_ms, &day_of) {
                *apps.entry((day_of(start), app.clone())).or_default() += end - start;
            }
        }
    }

    let minutes: Vec<Slot> =
        store.minutes(from, to)?.into_iter().filter(|m| shared(m.start_ms, m.start_ms + MINUTE_MS)).collect();
    Ok(Share {
        from_ms: from,
        to_ms: to,
        slots: into_slots(&minutes)
            .into_iter()
            .map(|s| SharedSlot { start_ms: s.start_ms, tracked: s.tracked, active: s.active, keyboard: s.keyboard, mouse: s.mouse })
            .collect(),
        apps: apps.into_iter().map(|((day_ms, app), ms)| SharedApp { day_ms, app, ms }).collect(),
        shots: store
            .screenshots(from, to)?
            .into_iter()
            .filter(|s: &Screenshot| shared(s.taken_ms, s.taken_ms + 1))
            .map(|s| SharedShot { taken_ms: s.taken_ms, app: s.app })
            .collect(),
        entries,
        days: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Second;

    #[test]
    fn plain_http_is_only_allowed_close_to_home() {
        for ok in ["https://time.example.com", "http://localhost:8787", "http://192.168.1.4:8787/", "http://10.0.0.2"] {
            assert!(address_allowed(ok), "{ok}");
        }
        for bad in ["http://time.example.com", "http://8.8.8.8", "http://localhost@evil.com", "ftp://x", "https://", "http://192.168.1.4.evil.com"] {
            assert!(!address_allowed(bad), "{bad}");
        }
    }

    const HOUR: i64 = 3_600_000;

    /// Days of a zone five hours ahead of UTC.
    fn day_of(ms: i64) -> i64 {
        ms - (ms + 5 * HOUR).rem_euclid(DAY_MS)
    }

    #[test]
    fn a_long_offline_spell_is_sent_in_full_and_in_whole_days() {
        let now = 100 * DAY_MS + HOUR;
        let since = 10 * DAY_MS;
        let out = windows(since, Some(20 * DAY_MS), 0, now, day_of);
        assert_eq!((out[0].0, out.last().unwrap().1), (day_of(20 * DAY_MS), now));
        assert!(out.windows(2).all(|w| w[0].1 == w[1].0 && day_of(w[1].0) == w[1].0));
        assert!(out.iter().all(|(from, to)| to - from <= 40 * DAY_MS));
        // Sent a minute ago: only the fortnight that may still be corrected.
        assert_eq!(windows(since, Some(now - 60_000), 0, now, day_of), vec![(day_of(now - 14 * DAY_MS), now)]);
    }

    #[test]
    fn purged_time_is_never_sent_as_empty() {
        let now = 100 * DAY_MS;
        let purged = now - 7 * DAY_MS;
        let out = windows(0, Some(now - 60_000), purged, now, day_of);
        assert!(out[0].0 >= purged && day_of(out[0].0) == out[0].0, "{out:?}");
        // A computer that has not sent for a month keeps what it still owes.
        let owed = now - 30 * DAY_MS;
        assert_eq!(purge_cutoff(now - 7 * DAY_MS, 0, Some(owed), false, day_of), day_of(owed));
        assert_eq!(purge_cutoff(now - 7 * DAY_MS, 0, Some(owed), true, day_of), now - 7 * DAY_MS, "removed from the team");
    }

    #[test]
    fn time_over_midnight_counts_on_both_days() {
        let s = Store::in_memory().unwrap();
        let midnight = day_of(50 * DAY_MS);
        s.insert_observation("active", midnight - HOUR, midnight - HOUR / 2, Some("editor"), None).unwrap();
        s.add_entry(None, midnight - HOUR, midnight + 2 * HOUR, "night").unwrap();
        let out = share(&s, midnight - DAY_MS, midnight + DAY_MS, midnight + DAY_MS, day_of).unwrap();
        let pieces: Vec<_> = out.entries.iter().map(|e| (e.end_ms - e.start_ms, e.manual_ms)).collect();
        assert_eq!(pieces, vec![(HOUR, HOUR / 2), (2 * HOUR, 2 * HOUR)]);
        assert_eq!(by_day(midnight - HOUR, midnight + HOUR, day_of).len(), 2);
    }

    #[test]
    fn days_of_23_and_25_hours_are_kept_whole() {
        for change in [-HOUR, HOUR] {
            // The clocks move during day 50, so it is that much longer or shorter.
            let moved = 51 * DAY_MS + change;
            let day_of = move |ms: i64| {
                if ms >= moved {
                    moved + (ms - moved).div_euclid(DAY_MS) * DAY_MS
                } else {
                    ms.div_euclid(DAY_MS).min(50) * DAY_MS
                }
            };
            let out = days(49 * DAY_MS, 53 * DAY_MS, day_of, |_| 0);
            let lengths: Vec<i64> = out.iter().map(|d| (d.end_ms - d.start_ms) / HOUR).collect();
            assert_eq!(&lengths[..3], &[24, 24 + change / HOUR, 24], "{change}");
            let pieces = by_day(50 * DAY_MS - HOUR, moved + HOUR, day_of);
            assert_eq!(pieces.iter().map(|(a, b)| (b - a) / HOUR).collect::<Vec<_>>(), vec![1, 24 + change / HOUR, 1]);
        }
    }

    #[test]
    fn days_cover_the_window_in_the_members_zone() {
        let out = days(day_of(50 * DAY_MS) + HOUR, day_of(52 * DAY_MS) + HOUR, day_of, |_| 300);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|d| d.end_ms - d.start_ms == DAY_MS && d.utc_offset_min == 300));
    }

    #[test]
    fn only_timer_time_leaves_the_computer() {
        let mut s = Store::in_memory().unwrap();
        let mut settings = s.settings().unwrap();
        settings.activity_levels = true;
        s.save_settings(&settings).unwrap();
        let hour = 60 * MINUTE_MS;
        s.insert_observation("active", 0, hour, Some("evening-game"), Some("secret title")).unwrap();
        s.insert_observation("active", hour, 2 * hour, Some("editor"), Some("plan.md")).unwrap();
        let hidden = s.insert_observation("active", 2 * hour, 3 * hour, Some("diary"), None).unwrap();
        s.mark(&[hidden], None, true).unwrap();
        s.add_entry(None, hour, 3 * hour, "work").unwrap();
        for at in [1000, hour + 1000, 2 * hour + 1000] {
            s.count_second(at, Second::default()).unwrap();
            s.add_screenshot(at, at, at + 1, None).unwrap();
        }
        let out = share(&s, 0, 10 * hour, 10 * hour, |_| 0).unwrap();
        let text = serde_json::to_string(&out).unwrap();
        assert!(!text.contains("evening-game") && !text.contains("diary") && !text.contains("title") && !text.contains("plan.md"));
        assert_eq!(out.apps, vec![SharedApp { day_ms: 0, app: "editor".into(), ms: hour }]);
        assert_eq!(out.shots.iter().map(|x| x.taken_ms).collect::<Vec<_>>(), vec![hour + 1000]);
        assert_eq!(out.slots.len(), 1);
    }
}
