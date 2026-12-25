//! The optional link to a team server.

use crate::state::{now_ms, Shared};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tempo_core::monitor::file_names;
use tauri::AppHandle;
use tempo_core::team::{address_allowed, days, share, windows, Share};

const KEY: &str = "team";
/// The member's own choices from before joining, put back when they leave.
const BEFORE: &str = "before_team";
const DEVICE: &str = "device";
const REFUSED: &str = "the team server does not accept this code";
const EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub url: String,
    token: String,
    pub team: String,
    pub member: String,
    /// Nothing recorded before joining is ever sent.
    pub since_ms: i64,
    pub last_sync_ms: Option<i64>,
    pub error: Option<String>,
    /// The server no longer accepts the code, so nothing is held back for it.
    #[serde(default)]
    pub refused: bool,
}

/// What the window may see: everything except the token.
#[derive(Serialize)]
pub struct Status {
    url: String,
    team: String,
    member: String,
    since_ms: i64,
    last_sync_ms: Option<i64>,
    error: Option<String>,
    refused: bool,
}

impl From<Link> for Status {
    fn from(l: Link) -> Status {
        Status {
            url: l.url,
            team: l.team,
            member: l.member,
            since_ms: l.since_ms,
            last_sync_ms: l.last_sync_ms,
            error: l.error,
            refused: l.refused,
        }
    }
}

/// What a team asks for, shown to the person before they join.
#[derive(Deserialize, Serialize)]
pub struct Policy {
    team: String,
    member: String,
    screenshots_per_slot: i64,
    blur: bool,
}

#[derive(Deserialize)]
struct Answer {
    need: Vec<i64>,
    policy: Policy,
}

pub fn link(shared: &Shared) -> Option<Link> {
    serde_json::from_str(&shared.lock().store.value(KEY).ok()??).ok()
}

/// In a team, time cannot run while nothing is being recorded: pausing stops the timer, and starting
/// one resumes. Call with the lock free.
pub fn stop_timer_on_pause(shared: &Shared) {
    if link(shared).is_some() {
        let core = shared.lock();
        if core.store.settings().is_ok_and(|s| s.paused) {
            let _ = core.store.stop_timer(now_ms());
        }
    }
}

pub fn resume_for_timer(shared: &Shared) {
    if link(shared).is_some() {
        let core = shared.lock();
        if let Ok(mut settings) = core.store.settings() {
            if settings.paused {
                settings.paused = false;
                let _ = core.store.save_settings(&settings);
            }
        }
    }
}

fn keep(shared: &Shared, link: &Link) -> Result<(), String> {
    let json = serde_json::to_string(link).map_err(|e| e.to_string())?;
    shared.lock().store.set_value(KEY, Some(&json)).map_err(|e| e.to_string())
}

fn agent() -> ureq::Agent {
    // No redirects: they could carry the token to another host.
    ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).redirects(0).build()
}

/// Tells the server which of a member's computers this is, so two cannot overwrite each other.
fn device(shared: &Shared) -> Result<String, String> {
    let core = shared.lock();
    if let Some(id) = core.store.value(DEVICE).map_err(|e| e.to_string())? {
        return Ok(id);
    }
    let id = format!("{:016x}{:016x}", crate::capture::random(), crate::capture::random());
    core.store.set_value(DEVICE, Some(&id)).map_err(|e| e.to_string())?;
    Ok(id)
}

fn explain(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(409, _) => "this code is in use on another computer; ask your manager to allow this one".into(),
        ureq::Error::Status(401, _) => REFUSED.into(),
        ureq::Error::Status(code, _) => format!("the team server answered with error {code}"),
        ureq::Error::Transport(t) => format!("the team server cannot be reached: {}", t.kind()),
    }
}

/// The team decides how screenshots are taken; the member can see the choice. Returns what to tell
/// them when it changes.
fn apply(shared: &Shared, policy: &Policy) -> Result<Option<String>, String> {
    let core = shared.lock();
    let mut settings = core.store.settings().map_err(|e| e.to_string())?;
    let wanted = (policy.screenshots_per_slot.clamp(0, 3), policy.blur);
    let changed = (settings.screenshots_per_slot, settings.blur_screenshots) != wanted || !settings.activity_levels;
    if changed {
        (settings.screenshots_per_slot, settings.blur_screenshots) = wanted;
        settings.activity_levels = true;
        core.store.save_settings(&settings).map_err(|e| e.to_string())?;
    }
    let (count, blur) = wanted;
    let pictures = match count {
        0 => "no screenshots".to_string(),
        n => format!("{n} screenshot(s) every ten minutes, {}", if blur { "blurred" } else { "not blurred" }),
    };
    Ok(changed.then(|| format!("Your team changed what is collected: activity levels and {pictures}.")))
}

/// Asks a server what joining would mean, without joining or sending anything.
pub fn preview(shared: &Shared, url: &str, token: &str) -> Result<Policy, String> {
    let (url, token) = (url.trim().trim_end_matches('/'), token.trim());
    if !address_allowed(url) {
        return Err("use an https address (plain http works only on a private network)".into());
    }
    agent()
        .get(&format!("{url}/api/me"))
        .set("Authorization", &format!("Bearer {token}"))
        .set("X-Tempo-Device", &device(shared)?)
        .call()
        .map_err(explain)?
        .into_json()
        .map_err(|_| "that address is not a Tempo team server".to_string())
}

/// `agreed` is the screenshot setting the person was shown: they join with that or not at all.
pub fn join(shared: &Shared, url: &str, token: &str, agreed: (i64, bool)) -> Result<(), String> {
    let policy = preview(shared, url, token)?;
    if (policy.screenshots_per_slot, policy.blur) != agreed {
        return Err("the team's settings have just changed; check them again".into());
    }
    let (url, token) = (url.trim().trim_end_matches('/'), token.trim());
    {
        let core = shared.lock();
        let s = core.store.settings().map_err(|e| e.to_string())?;
        let mine = serde_json::json!([s.screenshots_per_slot, s.blur_screenshots, s.activity_levels]);
        core.store.set_value(BEFORE, Some(&mine.to_string())).map_err(|e| e.to_string())?;
    }
    apply(shared, &policy)?;
    keep(
        shared,
        &Link {
            url: url.into(),
            token: token.into(),
            team: policy.team,
            member: policy.member,
            since_ms: now_ms(),
            last_sync_ms: None,
            error: None,
            refused: false,
        },
    )
}

/// Removes the link and puts back what the person had chosen for themselves.
pub fn leave(shared: &Shared) -> Result<(), String> {
    let core = shared.lock();
    let before = core.store.value(BEFORE).map_err(|e| e.to_string())?;
    if let Some((per_slot, blur, activity)) = before.and_then(|v| serde_json::from_str::<(i64, bool, bool)>(&v).ok()) {
        let mut settings = core.store.settings().map_err(|e| e.to_string())?;
        (settings.screenshots_per_slot, settings.blur_screenshots, settings.activity_levels) = (per_slot, blur, activity);
        core.store.save_settings(&settings).map_err(|e| e.to_string())?;
        core.store.set_value(BEFORE, None).map_err(|e| e.to_string())?;
    }
    core.store.set_value(KEY, None).map_err(|e| e.to_string())
}

pub fn start_of_day(ms: i64) -> i64 {
    let day = Local.timestamp_millis_opt(ms).earliest().map(|t| t.date_naive());
    day.and_then(|d| Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest()).map_or(ms, |t| t.timestamp_millis())
}

fn offset_min(ms: i64) -> i64 {
    Local.timestamp_millis_opt(ms).earliest().map_or(0, |t| i64::from(t.offset().local_minus_utc() / 60))
}

/// Sends everything owed up to `now`.
fn send(app: &AppHandle, shared: &Shared, link: &Link, now: i64) -> Result<(), String> {
    let purged = shared.lock().store.purged_before().map_err(|e| e.to_string())?;
    let device = device(shared)?;
    for (from, to) in windows(link.since_ms, link.last_sync_ms, purged, now, start_of_day) {
        let mut body = share(&shared.lock().store, from, to, now, start_of_day).map_err(|e| e.to_string())?;
        body.days = days(from, to, start_of_day, offset_min);
        send_window(app, shared, link, &device, &body)?;
    }
    Ok(())
}

fn send_window(app: &AppHandle, shared: &Shared, link: &Link, device: &str, body: &Share) -> Result<(), String> {
    let agent = agent();
    let authorisation = format!("Bearer {}", link.token);
    let answer: Answer = agent
        .post(&format!("{}/api/sync", link.url))
        .set("Authorization", &authorisation)
        .set("X-Tempo-Device", device)
        .send_json(body)
        .map_err(explain)?
        .into_json()
        .map_err(|_| "the team server sent an answer Tempo does not understand".to_string())?;
    // Told at once: the new settings are already saved, even if an upload below fails.
    if let Some(notice) = apply(shared, &answer.policy)? {
        crate::capture::notify(app, &notice);
    }
    let dir = shared.lock().store.screens_dir().ok_or("no folder for screenshots")?;
    // Only pictures this computer just listed, so the server cannot ask for anything else.
    for shot in body.shots.iter().filter(|s| answer.need.contains(&s.taken_ms)) {
        for (kind, name) in ["full", "thumb"].into_iter().zip(file_names(shot.taken_ms)) {
            // Deleted since the list was made: the next sync tells the server.
            let Ok(bytes) = std::fs::read(dir.join(name)) else { break };
            agent
                .put(&format!("{}/api/shot/{}/{kind}", link.url, shot.taken_ms))
                .set("Authorization", &authorisation)
                .set("X-Tempo-Device", device)
                .set("Content-Type", "image/jpeg")
                .send_bytes(&bytes)
                .map_err(explain)?;
        }
    }
    Ok(())
}

pub fn sync(app: &AppHandle, shared: &Shared) {
    let Some(mut sent) = link(shared) else { return };
    let now = now_ms();
    let outcome = send(app, shared, &sent, now);
    // The member may have left while we were sending.
    if link(shared).is_none_or(|current| current.token != sent.token) {
        return;
    }
    match outcome {
        Ok(()) => {
            sent.last_sync_ms = Some(now);
            (sent.error, sent.refused) = (None, false);
        }
        Err(e) => {
            sent.refused = e == REFUSED;
            sent.error = Some(e);
        }
    }
    let _ = keep(shared, &sent);
}

pub fn run(app: AppHandle, shared: Shared) {
    std::thread::spawn(move || loop {
        sync(&app, &shared);
        std::thread::sleep(EVERY);
    });
}
