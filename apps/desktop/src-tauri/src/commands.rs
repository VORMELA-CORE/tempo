//! The window's only way to reach data.

use crate::state::{now_ms, refresh_tray, Shared};
use crate::team;
use base64::Engine;
use chrono::{Datelike, Local, TimeZone};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tempo_core::monitor::file_names;
use tempo_core::{export as exporter, Answer, Away, Entry, Exclusion, Project, Rule, Screenshot, Settings, Slot, Store, Timeline};

type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct AppState {
    settings: Settings,
    projects: Vec<Project>,
    rules: Vec<Rule>,
    exclusions: Vec<Exclusion>,
    running: Option<Entry>,
    autostart: bool,
    error: Option<String>,
    undo: Option<&'static str>,
    away: Option<Away>,
    limitation: Option<&'static str>,
    screenshot_limitation: Option<&'static str>,
    /// Keyboard and mouse can be told apart on this system.
    splits_input: bool,
    team: Option<team::Status>,
    data_path: String,
    version: &'static str,
}

#[tauri::command(rename_all = "snake_case")]
pub fn app_state(app: AppHandle, shared: State<Shared>) -> Reply<AppState> {
    let limitation = tempo_platform::limitation();
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let screenshot_limitation = tempo_platform::screenshot_limitation();
    let team = team::link(&shared).map(team::Status::from);
    let core = shared.lock();
    let s = &core.store;
    Ok(AppState {
        settings: s.settings().map_err(text)?,
        projects: s.projects().map_err(text)?,
        rules: s.rules().map_err(text)?,
        exclusions: s.exclusions().map_err(text)?,
        running: s.running_entry().map_err(text)?,
        autostart,
        error: core.error.clone(),
        undo: core.undo_label(),
        away: s.away(now_ms()).map_err(text)?,
        limitation,
        screenshot_limitation,
        splits_input: tempo_platform::splits_input(),
        team,
        data_path: shared.path.display().to_string(),
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn timeline(shared: State<Shared>, from: i64, to: i64) -> Reply<Timeline> {
    tempo_core::timeline(&shared.lock().store, from, to, now_ms()).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_settings(app: AppHandle, shared: State<Shared>, settings: Settings) -> Reply<()> {
    {
        let mut core = shared.lock();
        core.store.save_settings(&settings).map_err(text)?;
        // Apply title and pause changes from the next sample, without rewriting the current span.
        core.tracker.reset();
    }
    team::stop_timer_on_pause(&shared);
    refresh_tray(&app);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Reply<()> {
    let launcher = app.autolaunch();
    if enabled { launcher.enable() } else { launcher.disable() }.map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn assign(shared: State<Shared>, ids: Vec<i64>, project_id: Option<i64>, private: bool) -> Reply<()> {
    let mut core = shared.lock();
    let undo = core.store.assign(&ids, project_id, private).map_err(text)?;
    core.offer_undo(undo);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn assign_part(shared: State<Shared>, ids: Vec<i64>, from: i64, to: i64, project_id: i64) -> Reply<()> {
    let mut core = shared.lock();
    let undo = core.store.assign_part(&ids, from, to, project_id).map_err(text)?;
    // The open span may have been cut, so it must not keep growing.
    core.tracker.reset();
    core.offer_undo(undo);
    Ok(())
}

/// Deletes blocks chosen in the timeline, as one step that can be undone.
#[tauri::command(rename_all = "snake_case")]
pub fn delete_blocks(shared: State<Shared>, ranges: Vec<(i64, i64)>) -> Reply<()> {
    let mut core = shared.lock();
    let undo = core.store.delete_ranges(&ranges).map_err(text)?;
    // Otherwise the open span would grow back over what was just deleted.
    core.tracker.reset();
    core.offer_undo(undo);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn undo(shared: State<Shared>) -> Reply<()> {
    shared.lock().undo().map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_range(shared: State<Shared>, from: i64, to: i64) -> Reply<()> {
    let mut core = shared.lock();
    core.store.delete_range(from, to).map_err(text)?;
    core.store.clamp_running_timer(now_ms()).map_err(text)?;
    // Otherwise the open span would grow back over what was just deleted.
    core.tracker.reset();
    core.forget_undo();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_all(shared: State<Shared>) -> Reply<()> {
    let mut core = shared.lock();
    core.store.delete_all().map_err(text)?;
    core.tracker.reset();
    core.forget_undo();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_project(shared: State<Shared>, project: Project) -> Reply<i64> {
    shared.lock().store.save_project(&project).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_rule(shared: State<Shared>, field: String, pattern: String, project_id: i64) -> Reply<()> {
    shared.lock().store.add_rule(&field, &pattern, project_id).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_rule(shared: State<Shared>, id: i64) -> Reply<()> {
    shared.lock().store.delete_rule(id).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_exclusion(shared: State<Shared>, pattern: String) -> Reply<()> {
    shared.lock().store.add_exclusion(&pattern).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_exclusion(shared: State<Shared>, id: i64) -> Reply<()> {
    shared.lock().store.delete_exclusion(id).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn start_timer(app: AppHandle, shared: State<Shared>, project_id: Option<i64>, note: String) -> Reply<()> {
    team::resume_for_timer(&shared);
    let started = {
        let mut core = shared.lock();
        core.forget_undo();
        core.store.start_timer(project_id, &note, now_ms()).map_err(text)
    };
    refresh_tray(&app);
    started
}

#[tauri::command(rename_all = "snake_case")]
pub fn stop_timer(shared: State<Shared>) -> Reply<()> {
    let mut core = shared.lock();
    core.forget_undo();
    core.store.stop_timer(now_ms()).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn add_entry(shared: State<Shared>, project_id: Option<i64>, start: i64, end: i64, note: String) -> Reply<()> {
    shared.lock().store.add_entry(project_id, start, end, &note).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_entry(shared: State<Shared>, id: i64) -> Reply<()> {
    let mut core = shared.lock();
    let undo = core.store.remove_entry(id).map_err(text)?;
    core.offer_undo(undo);
    Ok(())
}

/// `end_ms` names the absence the user was shown, so a newer one is never answered by mistake.
#[tauri::command(rename_all = "snake_case")]
pub fn answer_away(shared: State<Shared>, end_ms: i64, answer: String, project_id: Option<i64>) -> Reply<()> {
    let answer = match answer.as_str() {
        "keep" => Answer::Keep,
        "add" => Answer::Add(project_id),
        "remove" => Answer::Remove,
        "stop" => Answer::Stop,
        _ => return Err("unknown answer".into()),
    };
    let mut core = shared.lock();
    let Some(away) = core.store.away(now_ms()).map_err(text)?.filter(|a| a.end_ms == end_ms) else { return Ok(()) };
    if let Some(undo) = core.store.answer_away(&away, answer).map_err(text)? {
        core.offer_undo(undo);
    }
    Ok(())
}

/// Writes to the Downloads folder and returns the file's path.
#[tauri::command(rename_all = "snake_case")]
pub fn export(app: AppHandle, shared: State<Shared>, format: String) -> Reply<String> {
    let now = now_ms();
    let body = {
        let core = shared.lock();
        match format.as_str() {
            "json" => exporter::json(&core.store, now),
            "csv" => exporter::csv(&core.store, now),
            _ => return Err("unknown export format".into()),
        }
        .map_err(text)?
    };
    let folder = app.path().download_dir().or_else(|_| app.path().home_dir()).map_err(text)?;
    let path = folder.join(format!("tempo-export-{}.{format}", now / 1000));
    std::fs::write(&path, body).map_err(text)?;
    Ok(path.display().to_string())
}

/// Timer time since Monday, for the weekly limit.
pub fn week_timer_ms(store: &Store, now: i64) -> i64 {
    let Some(today) = Local.timestamp_millis_opt(now).earliest().map(|t| t.date_naive()) else { return 0 };
    let monday = today - chrono::Days::new(today.weekday().num_days_from_monday().into());
    let start = monday
        .and_hms_opt(0, 0, 0)
        .and_then(|t| Local.from_local_datetime(&t).earliest())
        .map_or(now, |t| t.timestamp_millis());
    store.entered_ms(start, now, now).unwrap_or(0)
}

/// Activity in ten-minute slots.
#[tauri::command(rename_all = "snake_case")]
pub fn activity(shared: State<Shared>, from: i64, to: i64) -> Reply<Vec<Slot>> {
    shared.lock().store.slots(from, to).map_err(text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn screenshots(shared: State<Shared>, from: i64, to: i64) -> Reply<Vec<Screenshot>> {
    shared.lock().store.screenshots(from, to).map_err(text)
}

/// The picture as a `data:` address, which is all the window is allowed to load.
#[tauri::command(rename_all = "snake_case")]
pub fn screenshot_image(shared: State<Shared>, id: i64, full: bool) -> Reply<String> {
    let path = {
        let core = shared.lock();
        let shot = core.store.screenshot(id).map_err(text)?;
        let [whole, thumb] = file_names(shot.taken_ms);
        core.store.screens_dir().ok_or("no folder for screenshots")?.join(if full { whole } else { thumb })
    };
    let bytes = std::fs::read(path).map_err(text)?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_screenshot(shared: State<Shared>, id: i64) -> Reply<()> {
    let mut core = shared.lock();
    core.store.delete_screenshot(id).map_err(text)?;
    core.store.clamp_running_timer(now_ms()).map_err(text)?;
    core.tracker.reset();
    core.forget_undo();
    Ok(())
}

// The network calls run off the main thread so the window stays responsive.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_team(shared: State<'_, Shared>, url: String, token: String) -> Reply<team::Policy> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || team::preview(&shared, &url, &token)).await.map_err(text)?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn join_team(shared: State<'_, Shared>, url: String, token: String, per_slot: i64, blur: bool) -> Reply<()> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || team::join(&shared, &url, &token, (per_slot, blur))).await.map_err(text)?
}

#[tauri::command(rename_all = "snake_case")]
pub fn leave_team(shared: State<Shared>) -> Reply<()> {
    team::leave(&shared)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_team(app: AppHandle, shared: State<'_, Shared>) -> Reply<()> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || team::sync(&app, &shared)).await.map_err(text)
}
