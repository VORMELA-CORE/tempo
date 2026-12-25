//! Complete, offline export of the user's data.

use crate::{timeline, Result, Store};
use chrono::{DateTime, SecondsFormat};
use serde_json::json;

pub fn json(store: &Store, now: i64) -> Result<String> {
    let value = json!({
        "format": "tempo-export",
        "version": 1,
        "exported_at_ms": now,
        "projects": store.projects()?,
        "rules": store.rules()?,
        "exclusions": store.exclusions()?,
        "settings": store.settings()?,
        "observations": store.observations(0, i64::MAX)?,
        "entries": store.entries(0, i64::MAX)?,
        "activity_minutes": store.minutes(0, i64::MAX)?,
        "screenshots": store.screenshots(0, i64::MAX)?,
    });
    Ok(format!("{value:#}"))
}

pub fn csv(store: &Store, now: i64) -> Result<String> {
    let projects = store.projects()?;
    let mut out = String::from("start_utc,end_utc,seconds,kind,application,title,project,certainty,activity_percent\r\n");
    let minutes = store.minutes(0, i64::MAX)?;
    for s in timeline(store, 0, i64::MAX, now)?.segments {
        let project = projects.iter().find(|p| Some(p.id) == s.project_id).map(|p| p.name.as_str());
        let fields = [
            iso(s.start_ms),
            iso(s.end_ms),
            ((s.end_ms - s.start_ms) / 1000).to_string(),
            s.kind,
            s.app.unwrap_or_default(),
            s.title.unwrap_or_default(),
            project.unwrap_or_default().to_string(),
            s.certainty.to_string(),
            activity_percent(&minutes, s.start_ms, s.end_ms),
        ];
        out.push_str(&fields.map(|f| cell(&f)).join(","));
        out.push_str("\r\n");
    }
    Ok(out)
}

/// Over the minutes that start inside the block, so short blocks may have no figure.
fn activity_percent(minutes: &[crate::Slot], from: i64, to: i64) -> String {
    let first = minutes.partition_point(|m| m.start_ms < from);
    let (tracked, active) = minutes[first..]
        .iter()
        .take_while(|m| m.start_ms < to)
        .fold((0, 0), |(t, a), m| (t + m.tracked, a + m.active));
    if tracked == 0 { String::new() } else { (active * 100 / tracked).to_string() }
}

fn iso(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_default()
}

/// Window titles are untrusted: stop spreadsheets reading them as formulas.
pub fn cell(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_neutralises_formulas_and_quotes() {
        let s = Store::in_memory().unwrap();
        s.insert_observation("active", 1000, 61_000, Some("x"), Some("=HYPERLINK(\"bad\")")).unwrap();
        let out = csv(&s, 100_000).unwrap();
        assert!(out.contains("\"'=HYPERLINK(\"\"bad\"\")\""));
        assert!(out.contains("1970-01-01T00:00:01Z"));
    }

    #[test]
    fn json_contains_every_section() {
        let s = Store::in_memory().unwrap();
        let v: serde_json::Value = serde_json::from_str(&json(&s, 1).unwrap()).unwrap();
        for key in ["projects", "rules", "exclusions", "settings", "observations", "entries", "activity_minutes", "screenshots"] {
            assert!(v.get(key).is_some(), "{key}");
        }
    }
}
