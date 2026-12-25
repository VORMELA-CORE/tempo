//! Derives what the user sees from observations, marks, rules and entries.

use crate::{Entry, Observation, Result, Rule, Store};
use serde::Serialize;

const FOCUS_MS: i64 = 25 * 60_000;
const INTERRUPTION_MS: i64 = 2 * 60_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Segment {
    /// `None` for time that only exists as a manual entry.
    pub observation_id: Option<i64>,
    pub entry_id: Option<i64>,
    pub start_ms: i64,
    pub end_ms: i64,
    /// `active`, `idle`, `locked`, `unknown`, `excluded` or `manual`
    pub kind: String,
    pub app: Option<String>,
    pub title: Option<String>,
    pub project_id: Option<i64>,
    /// `confirmed`, `entry`, `rule`, `private` or `none`
    pub certainty: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Total<K> {
    pub key: K,
    pub ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Session {
    pub project_id: i64,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Summary {
    pub active_ms: i64,
    pub assigned_ms: i64,
    pub by_project: Vec<Total<i64>>,
    pub by_app: Vec<Total<String>>,
    pub sessions: Vec<Session>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Timeline {
    pub segments: Vec<Segment>,
    pub summary: Summary,
}

pub fn timeline(store: &Store, from: i64, to: i64, now: i64) -> Result<Timeline> {
    let segments = derive(&store.observations(from, to)?, &store.rules()?, &store.entries(from, to)?, from, to, now);
    let summary = summarise(&segments);
    Ok(Timeline { segments, summary })
}

fn derive(observations: &[Observation], rules: &[Rule], entries: &[Entry], from: i64, to: i64, now: i64) -> Vec<Segment> {
    let entries: Vec<(&Entry, i64, i64)> = entries
        .iter()
        .map(|e| (e, e.start_ms.max(from), e.end_ms.unwrap_or(now).min(to)))
        .filter(|(_, s, e)| e > s)
        .collect();

    // Observed time, clipped to the range and never overlapping.
    let mut observed: Vec<Segment> = Vec::new();
    let mut covered_to = from;
    for o in observations {
        let (start, end) = (o.start_ms.max(covered_to), o.end_ms.min(to));
        if end <= start {
            continue;
        }
        covered_to = end;
        observed.push(segment_of(o, rules, start, end));
    }

    // Cut observed time where entries begin and end; an entry decides the project.
    let cuts: Vec<i64> = entries.iter().flat_map(|(_, s, e)| [*s, *e]).collect();
    let mut out = Vec::new();
    for seg in observed {
        for (start, end) in split(seg.start_ms, seg.end_ms, &cuts) {
            let mut part = Segment { start_ms: start, end_ms: end, ..seg.clone() };
            if let Some((entry, _, _)) = entries.iter().rev().find(|(_, s, e)| *s <= start && *e >= end) {
                part.entry_id = Some(entry.id);
                if part.certainty != "private" {
                    part.project_id = entry.project_id;
                    part.certainty = "entry";
                }
            }
            out.push(part);
        }
    }

    // Time covered by an entry but not observed. Where entries overlap, the earlier one has it, so no
    // instant is ever counted twice.
    for (entry, start, end) in &entries {
        out.sort_by_key(|s| s.start_ms);
        let mut cursor = *start;
        let mut holes = Vec::new();
        for s in &out {
            if s.end_ms <= cursor || s.start_ms >= *end {
                continue;
            }
            if s.start_ms > cursor {
                holes.push((cursor, s.start_ms));
            }
            cursor = s.end_ms;
        }
        if cursor < *end {
            holes.push((cursor, *end));
        }
        for (s, e) in holes {
            out.push(Segment {
                observation_id: None,
                entry_id: Some(entry.id),
                start_ms: s,
                end_ms: e,
                kind: "manual".into(),
                app: None,
                title: (!entry.note.is_empty()).then(|| entry.note.clone()),
                project_id: entry.project_id,
                certainty: "entry",
            });
        }
    }
    out.sort_by_key(|s| (s.start_ms, s.end_ms));
    out
}

fn segment_of(o: &Observation, rules: &[Rule], start: i64, end: i64) -> Segment {
    let (project_id, certainty) = if o.private {
        (None, "private")
    } else if o.project_id.is_some() {
        (o.project_id, "confirmed")
    } else {
        match rules.iter().find(|r| matches(r, o)) {
            Some(r) => (Some(r.project_id), "rule"),
            None => (None, "none"),
        }
    };
    Segment {
        observation_id: Some(o.id),
        entry_id: None,
        start_ms: start,
        end_ms: end,
        kind: o.kind.clone(),
        app: o.app.clone(),
        title: o.title.clone(),
        project_id,
        certainty,
    }
}

fn matches(rule: &Rule, o: &Observation) -> bool {
    let value = if rule.field == "app" { &o.app } else { &o.title };
    value.as_ref().is_some_and(|v| v.to_lowercase().contains(&rule.pattern.to_lowercase()))
}

fn split(start: i64, end: i64, cuts: &[i64]) -> Vec<(i64, i64)> {
    let mut points: Vec<i64> = cuts.iter().copied().filter(|c| *c > start && *c < end).collect();
    points.extend([start, end]);
    points.sort_unstable();
    points.dedup();
    points.windows(2).map(|w| (w[0], w[1])).collect()
}

fn counts(s: &Segment) -> bool {
    // Time the user logged counts as work even if the machine was idle, for example a meeting.
    s.kind == "active" || s.kind == "unknown" || s.kind == "excluded" || s.entry_id.is_some()
}

fn add<K: PartialEq + Clone>(totals: &mut Vec<Total<K>>, key: &K, ms: i64) {
    match totals.iter_mut().find(|t| t.key == *key) {
        Some(t) => t.ms += ms,
        None => totals.push(Total { key: key.clone(), ms }),
    }
}

fn summarise(segments: &[Segment]) -> Summary {
    let mut sum = Summary::default();
    let mut session: Option<Session> = None;
    let close = |s: Option<Session>, out: &mut Vec<Session>| {
        if let Some(s) = s.filter(|s| s.end_ms - s.start_ms >= FOCUS_MS) {
            out.push(s);
        }
    };
    for seg in segments.iter().filter(|s| counts(s)) {
        let ms = seg.end_ms - seg.start_ms;
        sum.active_ms += ms;
        if let Some(app) = &seg.app {
            add(&mut sum.by_app, app, ms);
        }
        let Some(project) = seg.project_id else { continue };
        sum.assigned_ms += ms;
        add(&mut sum.by_project, &project, ms);
        match &mut session {
            Some(s) if s.project_id == project && seg.start_ms - s.end_ms <= INTERRUPTION_MS => s.end_ms = seg.end_ms,
            _ => {
                let next = Session { project_id: project, start_ms: seg.start_ms, end_ms: seg.end_ms };
                close(session.replace(next), &mut sum.sessions);
            }
        }
    }
    close(session, &mut sum.sessions);
    sum.by_project.sort_by_key(|t| -t.ms);
    sum.by_app.sort_by_key(|t| -t.ms);
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;

    const MIN: i64 = 60_000;

    fn project(s: &Store, name: &str) -> i64 {
        s.save_project(&Project { id: 0, name: name.into(), client: String::new(), colour: 1, billable: false, archived: false }).unwrap()
    }

    fn obs(s: &Store, kind: &str, from: i64, to: i64, app: &str) -> i64 {
        s.insert_observation(kind, from * MIN, to * MIN, (kind == "active").then_some(app), None).unwrap()
    }

    fn view(s: &Store) -> Timeline {
        timeline(s, 0, 1000 * MIN, 1000 * MIN).unwrap()
    }

    #[test]
    fn a_confirmation_beats_a_rule_and_survives_rule_changes() {
        let mut s = Store::in_memory().unwrap();
        let (a, b) = (project(&s, "A"), project(&s, "B"));
        s.add_rule("app", "CODE", a).unwrap();
        let first = obs(&s, "active", 0, 10, "Code.exe");
        obs(&s, "active", 10, 20, "Code.exe");
        s.mark(&[first], Some(b), false).unwrap();
        let t = view(&s);
        assert_eq!((t.segments[0].project_id, t.segments[0].certainty), (Some(b), "confirmed"));
        assert_eq!((t.segments[1].project_id, t.segments[1].certainty), (Some(a), "rule"));
        s.delete_rule(s.rules().unwrap()[0].id).unwrap();
        assert_eq!(view(&s).segments[0].project_id, Some(b));
    }

    #[test]
    fn entries_claim_observed_time_and_fill_gaps_without_double_counting() {
        let s = Store::in_memory().unwrap();
        let a = project(&s, "A");
        obs(&s, "active", 0, 30, "x");
        obs(&s, "idle", 30, 40, "");
        s.add_entry(Some(a), 20 * MIN, 60 * MIN, "Meeting").unwrap();
        let t = view(&s);
        assert_eq!(t.summary.active_ms, 60 * MIN);
        assert_eq!(t.summary.assigned_ms, 40 * MIN);
        assert!(t.segments.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
    }

    #[test]
    fn overlapping_entries_count_each_minute_once() {
        let s = Store::in_memory().unwrap();
        // Older versions allowed overlapping entries, so they can already be on disk.
        s.db.execute_batch(&format!(
            "INSERT INTO entry (start_ms, end_ms, note) VALUES (0, {}, 'a'), ({}, {}, 'b')",
            60 * MIN, 30 * MIN, 90 * MIN
        ))
        .unwrap();
        assert_eq!(view(&s).summary.active_ms, 90 * MIN);
    }

    #[test]
    fn private_time_is_never_given_a_project() {
        let mut s = Store::in_memory().unwrap();
        let a = project(&s, "A");
        s.add_rule("app", "x", a).unwrap();
        let id = obs(&s, "active", 0, 10, "x");
        s.mark(&[id], None, true).unwrap();
        s.add_entry(Some(a), 0, 10 * MIN, "").unwrap();
        assert_eq!(view(&s).summary.assigned_ms, 0);
    }

    #[test]
    fn focus_sessions_tolerate_short_interruptions_only() {
        let s = Store::in_memory().unwrap();
        let a = project(&s, "A");
        s.add_rule("app", "code", a).unwrap();
        obs(&s, "active", 0, 20, "code");
        obs(&s, "active", 20, 22, "chat");
        obs(&s, "active", 22, 40, "code");
        obs(&s, "active", 40, 50, "chat");
        obs(&s, "active", 50, 60, "code");
        let sessions = view(&s).summary.sessions;
        assert_eq!(sessions, vec![Session { project_id: a, start_ms: 0, end_ms: 40 * MIN }]);
    }

    #[test]
    fn overlapping_observations_never_produce_overlapping_segments() {
        let s = Store::in_memory().unwrap();
        obs(&s, "active", 0, 30, "a");
        obs(&s, "active", 10, 20, "b");
        obs(&s, "active", 25, 40, "c");
        let t = view(&s);
        assert_eq!(t.summary.active_ms, 40 * MIN);
        assert!(t.segments.iter().all(|x| x.end_ms > x.start_ms));
    }
}
