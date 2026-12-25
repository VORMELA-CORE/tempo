//! Shared application state and the collector thread.

use crate::capture;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::MenuItem;
use tauri::tray::TrayIcon;
use tauri::{AppHandle, Manager, Wry};
use tempo_core::team::purge_cutoff;
use tempo_core::{Activity, Sample, Second, Settings, Shooter, Store, Tracker, Undo};
use tempo_platform::{Focus, Reading};

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
/// Work without a timer for this long and Tempo says so, at most once an hour.
const REMIND_AFTER: i64 = 10 * 60;
const REMIND_EVERY_MS: i64 = 60 * MINUTE_MS;
const UNDO_FOR: Duration = Duration::from_secs(30);

pub struct Core {
    pub store: Store,
    pub tracker: Tracker,
    /// Set when the last sample could not be saved.
    pub error: Option<String>,
    /// The last change, while it can still be taken back. Never written to disk.
    undo: Option<(Instant, Undo)>,
}

impl Core {
    pub fn offer_undo(&mut self, undo: Undo) {
        self.undo = Some((Instant::now(), undo));
    }

    /// Call whenever data is removed for good, or changes in a way an older copy could clash with.
    pub fn forget_undo(&mut self) {
        self.undo = None;
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.as_ref().filter(|(at, _)| at.elapsed() < UNDO_FOR).map(|(_, u)| u.label)
    }

    pub fn undo(&mut self) -> tempo_core::Result<()> {
        let Some((_, undo)) = self.undo.take().filter(|(at, _)| at.elapsed() < UNDO_FOR) else {
            return Err(tempo_core::Error::Invalid("there is nothing to undo"));
        };
        let rewrites = undo.rewrites_activity();
        self.store.restore(undo)?;
        if rewrites {
            self.tracker.reset();
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Shared {
    core: Arc<Mutex<Core>>,
    pub path: PathBuf,
}

impl Shared {
    pub fn open(path: PathBuf) -> tempo_core::Result<Shared> {
        let store = Store::open(&path)?;
        // Before the first send, which may come before the first purge.
        store.assume_purged(now_ms())?;
        let core = Core { store, tracker: Tracker::new(), error: None, undo: None };
        Ok(Shared { core: Arc::new(Mutex::new(core)), path })
    }

    pub fn lock(&self) -> MutexGuard<'_, Core> {
        // A panic elsewhere must not stop the user pausing or deleting.
        self.core.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub struct TrayHandle {
    pub icon: TrayIcon<Wry>,
    pub pause: MenuItem<Wry>,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn sample(reading: Reading) -> Sample {
    let activity = match reading.focus {
        Focus::Window { app, title } => Activity::Window { app, title },
        Focus::Locked => Activity::Locked,
        Focus::Unknown => Activity::Unknown,
    };
    Sample { idle_ms: reading.idle_ms, activity }
}

/// Samples once a second. Nothing is read before the user has finished onboarding, or while paused.
pub fn collect(app: AppHandle, shared: Shared) {
    std::thread::spawn(move || {
        let mut last_purge = 0;
        let mut watch = Watch::default();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            {
                let mut core = shared.lock();
                if core.undo_label().is_none() {
                    core.forget_undo();
                }
            }
            let Ok(settings) = shared.lock().store.settings() else { continue };
            if !settings.onboarded || settings.paused {
                shared.lock().tracker.reset();
                tempo_platform::stop_input();
                continue;
            }
            // Read the desktop before taking the lock, so the window stays responsive.
            let reading = tempo_platform::read();
            let now = now_ms();
            let input = if settings.activity_levels {
                tempo_platform::take_input()
            } else {
                tempo_platform::stop_input();
                None
            };
            let (keyboard, mouse) = input.unwrap_or_default();
            let second = Second { idle_ms: reading.idle_ms, locked: reading.focus == Focus::Locked, keyboard, mouse };
            watch.tick(&app, &shared, &settings, now, &reading);
            // In a team, nothing is purged before the server has had it.
            let team = crate::team::link(&shared);
            let mut core = shared.lock();
            let Core { store, tracker, error, undo } = &mut *core;
            let mut result = store.count_second(now, second);
            result = result.and(tracker.tick(store, now, sample(reading)));
            if now - last_purge > DAY_MS && settings.retention_days > 0 {
                let mut cutoff = now - settings.retention_days * DAY_MS;
                if let Some(team) = &team {
                    cutoff = purge_cutoff(cutoff, team.since_ms, team.last_sync_ms, team.refused, crate::team::start_of_day);
                }
                result = result.and(store.purge_older_than(cutoff));
                last_purge = now;
                *undo = None;
            }
            let failed = result.err().map(|e| e.to_string());
            let changed = failed.is_some() != error.is_some();
            *error = failed;
            drop(core);
            if changed {
                refresh_tray(&app);
            }
        }
    });
}

/// Screenshots, the reminder to start a timer and the weekly limit.
#[derive(Default)]
struct Watch {
    shooter: Shooter,
    working_without_timer: i64,
    reminded_ms: i64,
    limit_checked_ms: i64,
    limit_told_ms: i64,
}

impl Watch {
    fn tick(&mut self, app: &AppHandle, shared: &Shared, settings: &Settings, now: i64, reading: &Reading) {
        let Ok(running) = shared.lock().store.running_entry().map(|e| e.is_some()) else { return };
        let capturing = running || settings.screenshots_always;
        let per_slot = if capturing { settings.screenshots_per_slot } else { 0 };
        if let Some((from, to)) = self.shooter.due(now, per_slot, capture::random()).or_else(|| hurried(now, per_slot)) {
            capture::take(app.clone(), shared.clone(), settings.clone(), from, to);
        }

        let busy = reading.idle_ms < MINUTE_MS && matches!(reading.focus, Focus::Window { .. });
        self.working_without_timer = if running || !busy { 0 } else { self.working_without_timer + 1 };
        if settings.remind_timer && self.working_without_timer >= REMIND_AFTER && now - self.reminded_ms >= REMIND_EVERY_MS {
            self.reminded_ms = now;
            capture::notify(app, "You are working with no timer running");
        }

        if running && settings.weekly_limit_hours > 0 && now - self.limit_checked_ms >= MINUTE_MS {
            self.limit_checked_ms = now;
            let week = crate::commands::week_timer_ms(&shared.lock().store, now);
            if week >= settings.weekly_limit_hours * 60 * MINUTE_MS && now - self.limit_told_ms >= DAY_MS {
                self.limit_told_ms = now;
                capture::notify(app, "You have reached your weekly limit");
            }
        }
    }
}

/// Lets the end-to-end test see captures without waiting ten minutes. Not in release builds.
fn hurried(now: i64, per_slot: i64) -> Option<(i64, i64)> {
    if !cfg!(debug_assertions) || per_slot == 0 || std::env::var_os("TEMPO_E2E_CAPTURE").is_none() {
        return None;
    }
    (now / 1000 % 3 == 0).then_some((now - 3000, now))
}

pub fn toggle_pause(app: &AppHandle) {
    let shared = app.state::<Shared>();
    {
        let mut core = shared.lock();
        let Ok(mut settings) = core.store.settings() else { return };
        settings.paused = !settings.paused;
        if core.store.save_settings(&settings).is_err() {
            return;
        }
        core.tracker.reset();
    }
    crate::team::stop_timer_on_pause(&shared);
    refresh_tray(app);
}

/// The tray always says whether Tempo is recording.
pub fn refresh_tray(app: &AppHandle) {
    let Some(tray) = app.try_state::<TrayHandle>() else { return };
    let (settings, failed) = {
        let shared = app.state::<Shared>();
        let core = shared.lock();
        (core.store.settings().unwrap_or_default(), core.error.is_some())
    };
    let recording = settings.onboarded && !settings.paused && !failed;
    let label = match (settings.onboarded, settings.paused, failed) {
        (false, _, _) => "Tempo: not set up, nothing is recorded",
        (_, true, _) => "Tempo: paused",
        (_, _, true) => "Tempo: cannot save activity",
        _ => "Tempo: recording on this device",
    };
    let icon = if recording {
        tauri::include_image!("icons/tray-recording.png")
    } else {
        tauri::include_image!("icons/tray-paused.png")
    };
    let _ = tray.icon.set_icon(Some(icon));
    let _ = tray.icon.set_tooltip(Some(label));
    let _ = tray.pause.set_text(if settings.paused { "Resume recording" } else { "Pause recording" });
}

/// Stops a running timer before quitting so it does not run on while Tempo is closed.
pub fn finish(app: &AppHandle) {
    let _ = app.state::<Shared>().lock().store.stop_timer(now_ms());
}

/// Used by CI on the installed app: read the desktop, write one sample and read it back.
pub fn self_test(report: Option<String>) -> i32 {
    let outcome = run_self_test();
    let (code, text) = match outcome {
        Ok(text) => (0, text),
        Err(e) => (1, format!("self-test failed: {e}")),
    };
    println!("{text}");
    if let Some(path) = report {
        if std::fs::write(path, &text).is_err() {
            return 1;
        }
    }
    code
}

fn run_self_test() -> tempo_core::Result<String> {
    let path = std::env::temp_dir().join(format!("tempo-self-test-{}.db", std::process::id()));
    let reading = tempo_platform::read();
    let focus = match &reading.focus {
        Focus::Window { app, .. } => format!("window of {app}"),
        other => format!("{other:?}"),
    };
    let idle = reading.idle_ms;
    let rows = {
        let mut store = Store::open(&path)?;
        let mut tracker = Tracker::new();
        tracker.tick(&mut store, now_ms(), sample(reading))?;
        store.observations(0, i64::MAX)?.len()
    };
    for suffix in ["", "-wal", "-shm"] {
        let mut file = path.clone().into_os_string();
        file.push(suffix);
        let _ = std::fs::remove_file(file);
    }
    if rows != 1 {
        return Err(tempo_core::Error::Invalid("the sample was not stored"));
    }
    let screen = match tempo_platform::screenshot() {
        Some(image) => format!("screen {}x{}", image.width, image.height),
        None if cfg!(windows) => return Err(tempo_core::Error::Invalid("the screen could not be captured")),
        None => "no screenshot".into(),
    };
    // Starts the input hooks and reads them once, to show that they install.
    let input = match tempo_platform::take_input() {
        Some(_) => "input hooks on",
        None if cfg!(windows) => return Err(tempo_core::Error::Invalid("the keyboard and mouse hooks were refused")),
        None => "no input split",
    };
    tempo_platform::stop_input();
    Ok(format!("ok: read {focus}, idle {idle} ms, stored {rows} observation, {screen}, {input}"))
}
