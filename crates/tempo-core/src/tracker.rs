//! Turns periodic samples of the desktop into stored spans.

use crate::{Result, Settings, Store};

/// A silence longer than this means the machine slept or the app was not running.
const GAP_MS: i64 = 15_000;

/// What the operating system reports at one instant.
#[derive(Debug, Clone, PartialEq)]
pub enum Activity {
    Window { app: String, title: String },
    Locked,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Sample {
    pub idle_ms: i64,
    pub activity: Activity,
}

#[derive(Debug, Clone, PartialEq)]
struct State {
    kind: &'static str,
    app: Option<String>,
    title: Option<String>,
}

struct Open {
    id: i64,
    start: i64,
    state: State,
}

#[derive(Default)]
pub struct Tracker {
    open: Option<Open>,
    last_tick: Option<i64>,
    /// When the current unbroken stretch of recording began.
    since: i64,
}

impl Tracker {
    pub fn new() -> Tracker {
        Tracker::default()
    }

    /// Closes the current span so that the next sample starts a new one.
    pub fn reset(&mut self) {
        self.open = None;
        self.last_tick = None;
    }

    pub fn tick(&mut self, store: &mut Store, now: i64, sample: Sample) -> Result<()> {
        let settings = store.settings()?;
        if settings.paused {
            self.reset();
            return Ok(());
        }
        // Sleep, suspension or a moved clock: never stretch a span across it.
        if let Some(last) = self.last_tick {
            if now - last > GAP_MS || now < last {
                self.reset();
            }
        }
        let previous_tick = self.last_tick.replace(now);
        if previous_tick.is_none() {
            self.since = now;
        }
        let excluded: Vec<String> = store.exclusions()?.into_iter().map(|e| e.pattern).collect();
        let state = classify(&sample, &settings, &excluded);

        let mut boundary = now;
        if state.kind == "idle" && self.open.as_ref().is_some_and(|o| o.state.kind != "idle") {
            // Idle began at the last input, not at the moment we noticed it.
            if let Some(last) = previous_tick {
                // Never into a pause, a sleep or a deletion that came before this stretch.
                boundary = (now - sample.idle_ms).max(self.since).min(last);
                store.trim_observations(boundary)?;
                self.open = None;
            }
        }

        if let Some(open) = &self.open {
            let same = open.state == state;
            let end = if same { now } else { boundary.max(open.start) };
            if store.extend_observation(open.id, end)? && same {
                return Ok(());
            }
        }
        let id = store.insert_observation(state.kind, boundary, now, state.app.as_deref(), state.title.as_deref())?;
        self.open = Some(Open { id, start: boundary, state });
        Ok(())
    }
}

fn classify(sample: &Sample, settings: &Settings, excluded: &[String]) -> State {
    let bare = |kind| State { kind, app: None, title: None };
    match &sample.activity {
        Activity::Locked => bare("locked"),
        _ if sample.idle_ms >= settings.idle_minutes * 60_000 => bare("idle"),
        Activity::Unknown => bare("unknown"),
        Activity::Window { app, title } => {
            let (a, t) = (app.to_lowercase(), title.to_lowercase());
            if excluded.iter().any(|p| a.contains(p) || t.contains(p)) {
                return bare("excluded");
            }
            State {
                kind: "active",
                app: Some(app.clone()),
                title: (settings.record_titles && !title.is_empty()).then(|| title.clone()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(app: &str, title: &str) -> Sample {
        Sample { idle_ms: 0, activity: Activity::Window { app: app.into(), title: title.into() } }
    }

    fn rows(s: &Store) -> Vec<(String, i64, i64)> {
        s.observations(0, i64::MAX)
            .unwrap()
            .into_iter()
            .map(|o| (o.app.unwrap_or(o.kind), o.start_ms / 1000, o.end_ms / 1000))
            .collect()
    }

    fn run(store: &mut Store, t: &mut Tracker, seconds: std::ops::RangeInclusive<i64>, sample: Sample) {
        for s in seconds {
            t.tick(store, s * 1000, sample.clone()).unwrap();
        }
    }

    fn setup() -> (Store, Tracker) {
        (Store::in_memory().unwrap(), Tracker::new())
    }

    #[test]
    fn same_window_extends_and_a_change_starts_a_span() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 100..=110, win("code", "a"));
        run(&mut s, &mut t, 111..=120, win("chrome", "b"));
        assert_eq!(rows(&s), vec![("code".into(), 100, 111), ("chrome".into(), 111, 120)]);
    }

    #[test]
    fn sleep_and_clock_changes_leave_gaps() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 100..=110, win("code", ""));
        run(&mut s, &mut t, 4000..=4005, win("code", ""));
        run(&mut s, &mut t, 500..=505, win("code", ""));
        let mut r = rows(&s);
        r.sort_by_key(|x| x.1);
        assert_eq!(r, vec![("code".into(), 100, 110), ("code".into(), 500, 505), ("code".into(), 4000, 4005)]);
    }

    #[test]
    fn idle_is_backdated_to_the_last_input() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 1000..=1100, win("code", ""));
        // A window changes by itself during the idle period.
        for sec in 1101..=1400 {
            let app = if sec < 1200 { "code" } else { "popup" };
            let mut sample = win(app, "");
            sample.idle_ms = (sec - 1100) * 1000;
            t.tick(&mut s, sec * 1000, sample).unwrap();
        }
        assert_eq!(rows(&s), vec![("code".into(), 1000, 1100), ("idle".into(), 1100, 1400)]);
    }

    #[test]
    fn idle_never_reaches_back_into_a_pause() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 100..=200, win("code", ""));
        // Paused from 201 to 399 while nobody touched the computer.
        t.reset();
        for sec in 400..=500 {
            let mut sample = win("code", "");
            // Idle is noticed at 450, by which time the last input is older than the resume.
            sample.idle_ms = if sec < 450 { 0 } else { (sec - 100) * 1000 };
            t.tick(&mut s, sec * 1000, sample).unwrap();
        }
        assert!(rows(&s).iter().all(|(_, start, end)| *end <= 200 || *start >= 400), "{:?}", rows(&s));
        assert_eq!(rows(&s)[0], ("code".into(), 100, 200));
    }

    #[test]
    fn going_idle_does_not_touch_a_running_timer() {
        let (mut s, mut t) = setup();
        s.start_timer(None, "Meeting", 1_000_000).unwrap();
        run(&mut s, &mut t, 1000..=1100, win("call", ""));
        let mut sample = win("call", "");
        sample.idle_ms = 301_000;
        run(&mut s, &mut t, 1101..=1101, sample);
        let timer = s.running_entry().unwrap().unwrap();
        assert_eq!(timer.start_ms, 1_000_000);
    }

    #[test]
    fn excluded_windows_are_never_written() {
        let (mut s, mut t) = setup();
        let mut settings = s.settings().unwrap();
        settings.record_titles = true;
        s.save_settings(&settings).unwrap();
        run(&mut s, &mut t, 1..=3, win("KeePassXC.exe", "secret vault"));
        run(&mut s, &mut t, 4..=6, win("msedge.exe", "bank - [InPrivate]"));
        let stored = format!("{:?}", s.observations(0, i64::MAX).unwrap()).to_lowercase();
        assert!(!stored.contains("keepass") && !stored.contains("bank") && !stored.contains("secret"));
        assert!(stored.contains("excluded"));
    }

    #[test]
    fn titles_are_dropped_unless_chosen() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 1..=3, win("code", "payroll.xlsx"));
        assert_eq!(s.observations(0, i64::MAX).unwrap()[0].title, None);
    }

    #[test]
    fn pause_records_nothing() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 1..=5, win("code", ""));
        let mut settings = s.settings().unwrap();
        settings.paused = true;
        s.save_settings(&settings).unwrap();
        run(&mut s, &mut t, 6..=20, win("chrome", ""));
        settings.paused = false;
        s.save_settings(&settings).unwrap();
        run(&mut s, &mut t, 21..=23, win("code", ""));
        assert_eq!(rows(&s), vec![("code".into(), 1, 5), ("code".into(), 21, 23)]);
    }

    #[test]
    fn deleting_the_current_span_does_not_stop_recording() {
        let (mut s, mut t) = setup();
        run(&mut s, &mut t, 1..=5, win("code", ""));
        s.delete_range(0, 6000).unwrap();
        run(&mut s, &mut t, 7..=9, win("code", ""));
        assert_eq!(rows(&s), vec![("code".into(), 7, 9)]);
    }
}
