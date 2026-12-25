//! The manager's pages. Plain HTML with no script; everything from a member is escaped.

use crate::db::{Day, Db, Member, Result, DAY_MS};
use crate::web::{now_ms, App, Reply, Request};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone};
use tempo_core::export::cell;
use tempo_core::team::{SharedEntry, SharedSlot};

const HOUR: f64 = 3_600_000.0;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Reads `application/x-www-form-urlencoded`, used by both forms and addresses.
fn field(encoded: &str, name: &str) -> Option<String> {
    encoded.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| decode(value))
    })
}

fn decode(value: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = value.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => out.push(b' '),
            b'%' => {
                let digits: Vec<u8> = bytes.by_ref().take(2).collect();
                let code = std::str::from_utf8(&digits).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                out.push(code.unwrap_or(b'?'));
            }
            other => out.push(other),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// Days are the member's own, as their computer reports them. The server's time zone only fills in
// for a member who has never sent any.

fn start_of(day: NaiveDate) -> i64 {
    day.and_hms_opt(0, 0, 0).and_then(|t| Local.from_local_datetime(&t).earliest()).map_or(0, |t| t.timestamp_millis())
}

fn day_of(db: &Db, member: i64, date: NaiveDate) -> Result<Day> {
    let name = date.to_string();
    if let Some(day) = db.day(member, &name)? {
        return Ok(day);
    }
    Ok(match db.offset_near(member, &name)? {
        Some(offset_min) => {
            let from_ms = date.and_hms_opt(0, 0, 0).map_or(0, |t| t.and_utc().timestamp_millis()) - offset_min * 60_000;
            Day { from_ms, to_ms: from_ms + DAY_MS, offset_min }
        }
        None => {
            let from_ms = start_of(date);
            let offset_min = i64::from(local(from_ms + DAY_MS / 2).offset().local_minus_utc() / 60);
            Day { from_ms, to_ms: start_of(date + Days::new(1)), offset_min }
        }
    })
}

/// The member's date at this moment.
fn member_today(db: &Db, member: i64) -> Result<NaiveDate> {
    let offset = db.offset_near(member, &today().to_string())?;
    Ok(offset
        .and_then(|m| DateTime::from_timestamp_millis(now_ms() + m * 60_000))
        .map_or_else(today, |t| t.date_naive()))
}

/// A clock time on the member's clock.
fn at(ms: i64, offset_min: i64, format: &str) -> String {
    DateTime::from_timestamp_millis(ms + offset_min * 60_000).map_or_else(String::new, |t| t.format(format).to_string())
}

fn zone(offset_min: i64) -> String {
    let sign = if offset_min < 0 { '-' } else { '+' };
    format!("UTC{sign}{:02}:{:02}", offset_min.abs() / 60, offset_min.abs() % 60)
}

fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).earliest().unwrap_or_else(Local::now)
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday().into())
}

fn date(query: &str, name: &str, otherwise: NaiveDate) -> NaiveDate {
    field(query, name)
        .and_then(|v| NaiveDate::parse_from_str(&v, "%Y-%m-%d").ok())
        .filter(|d| (2000..2200).contains(&d.year()))
        .unwrap_or(otherwise)
}

fn duration(ms: i64) -> String {
    let minutes = (ms + 30_000) / 60_000;
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

fn percent(slots: &[SharedSlot], pick: fn(&SharedSlot) -> i64) -> String {
    let tracked: i64 = slots.iter().map(|s| s.tracked).sum();
    if tracked == 0 {
        return "—".into();
    }
    format!("{}%", slots.iter().map(pick).sum::<i64>() * 100 / tracked)
}

fn worked(entries: &[SharedEntry], from: i64, to: i64) -> i64 {
    entries.iter().map(|e| (e.end_ms.min(to) - e.start_ms.max(from)).max(0)).sum()
}

/// Time added by hand inside `[from, to)`, never more than the time counted there.
fn by_hand(entries: &[SharedEntry], from: i64, to: i64) -> i64 {
    entries.iter().map(|e| e.manual_ms.min(worked(std::slice::from_ref(e), from, to))).sum()
}

fn page(title: &str, body: &str) -> Reply {
    Reply::html(format!(
        "<!doctype html><html lang=\"en-GB\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title} · Tempo team</title><link rel=\"icon\" href=\"data:image/svg+xml,{ICON}\"><style>{STYLE}</style><body><header><a href=\"/\">{MARK}<b>Tempo</b> team</a></header><main><h1>{title}</h1>{body}</main></body></html>",
        title = escape(title),
    ))
}

/// The VT mark, with the coordinates of scripts/brand/make_logo.py.
const MARK: &str = "<svg width=\"32\" height=\"22\" viewBox=\"0 0 216 150\" aria-hidden=\"true\"><path fill=\"var(--mark-v)\" d=\"M0 0H40L104 91.4V148.6Z\"/><path fill=\"var(--text)\" d=\"M57 0H216L193.6 32H142V105.7L111 150V32H79.4Z\"/><path fill=\"var(--mark-f)\" d=\"M149 40H188L149 95.7Z\"/></svg>";

/// The app icon as a data URL, so the dashboard needs no extra route.
const ICON: &str = "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 256 256'%3E%3Crect width='256' height='256' rx='56' fill='%2307110D'/%3E%3Cg transform='translate(36 64)scale(.852)'%3E%3Cpath fill='%2334C489' d='M0 0H40L104 91.4V148.6Z'/%3E%3Cpath fill='%23EEF3EC' d='M57 0H216L193.6 32H142V105.7L111 150V32H79.4Z'/%3E%3Cpath fill='%23C6F04E' d='M149 40H188L149 95.7Z'/%3E%3C/g%3E%3C/svg%3E";

const STYLE: &str = "
:root{--bg:#07110d;--surface:#0d1a15;--line:#1f2f28;--text:#eef3ec;--muted:#a3b1a9;--accent:#34c489;--on:#04100b;--mark-v:#34c489;--mark-f:#c6f04e;color-scheme:dark}
@media(prefers-color-scheme:light){:root{--bg:#f5f5ef;--surface:#fff;--line:#d9dcd3;--text:#0b1a14;--muted:#4d5a53;--accent:#0f6b45;--on:#f5f5ef;--mark-v:#1e9e6a;--mark-f:#0f6b45;color-scheme:light}}
body{margin:0;background:var(--bg);color:var(--text);font:14px/1.5 system-ui,sans-serif;font-variant-numeric:tabular-nums}
header{padding:12px 24px;border-bottom:1px solid var(--line)}a{color:var(--accent);text-decoration:none}
header a{display:inline-flex;align-items:center;gap:10px;color:var(--text)}header b{letter-spacing:.24em;text-transform:uppercase}
td,time,meter+span{font-variant-numeric:tabular-nums}
main{max-width:1100px;margin:0 auto;padding:24px}section{background:var(--surface);border:1px solid var(--line);border-radius:14px;padding:16px 20px;margin:0 0 16px;overflow-x:auto}
table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:8px;border-top:1px solid var(--line)}th{color:var(--muted);font-size:12px;border-top:0}
form{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:8px 0}input,select{font:inherit;color:inherit;background:var(--bg);border:1px solid var(--line);border-radius:8px;padding:6px 10px}
button{font:inherit;font-weight:600;cursor:pointer;background:var(--accent);color:var(--on);border:0;border-radius:8px;padding:6px 14px}button.quiet{background:none;color:var(--muted);border:1px solid var(--line)}
.muted{color:var(--muted)}.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:12px}.shots img{width:100%;border-radius:8px;border:1px solid var(--line)}
code{user-select:all;font-size:16px;word-break:break-all}meter{width:90px;margin-right:6px}
";

pub fn route(app: &App, request: &Request) -> Result<Reply> {
    let form = String::from_utf8_lossy(&request.body);
    let number = |name: &str| field(&form, name).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let id = |text: &str| text.parse::<i64>().unwrap_or(-1);
    match (request.method.as_str(), request.parts().as_slice()) {
        ("GET", []) => overview(app, &request.query),
        ("GET", ["member", who]) => member_page(app, id(who), &request.query),
        ("GET", ["shot", who, taken, kind @ ("full" | "thumb")]) => {
            let path = app.db().shot_path(id(who), id(taken), *kind == "thumb");
            Ok(match std::fs::read(path) {
                Ok(bytes) => Reply::new(200, "image/jpeg", bytes),
                Err(_) => Reply::text(404, "no such picture"),
            })
        }
        ("GET", ["export.csv"]) => export(app, &request.query),
        ("POST", ["members"]) => {
            let name = field(&form, "name").unwrap_or_default();
            let token = app.db().add_member(&name, number("rate"))?;
            Ok(page(
                "Member added",
                &format!(
                    "<section><p>Give <b>{}</b> this code. It is shown only now.</p><p><code>{token}</code></p><p class=muted>In Tempo, open Settings, then Team, and enter the address of this server and the code.</p><p><a href=\"/\">Back to the team</a></p></section>",
                    escape(name.trim())
                ),
            ))
        }
        ("POST", ["member", who, "rate"]) => {
            app.db().set_rate(id(who), number("rate"))?;
            Ok(Reply::see(format!("/member/{}", id(who))))
        }
        ("POST", ["member", who, "remove"]) => {
            if field(&form, "confirm").is_none() {
                return Ok(Reply::see(format!("/member/{}", id(who))));
            }
            app.db().remove_member(id(who))?;
            Ok(Reply::see("/".into()))
        }
        ("POST", ["member", who, "shot", taken, "delete"]) => {
            let db = app.db();
            db.delete_shot(id(who), id(taken))?;
            let offset = db.offset_near(id(who), &local(id(taken)).date_naive().to_string())?;
            let day = offset.map_or_else(|| local(id(taken)).format("%Y-%m-%d").to_string(), |m| at(id(taken), m, "%Y-%m-%d"));
            Ok(Reply::see(format!("/member/{}?day={day}", id(who))))
        }
        ("POST", ["member", who, "unlink"]) => {
            app.db().unlink(id(who))?;
            Ok(Reply::see(format!("/member/{}", id(who))))
        }
        ("POST", ["policy"]) => {
            app.db().save_policy(&crate::db::Policy {
                team: field(&form, "team").unwrap_or_default(),
                screenshots_per_slot: number("per_slot") as i64,
                blur: field(&form, "blur").is_some(),
            })?;
            Ok(Reply::see("/".into()))
        }
        _ => Ok(Reply::text(404, "not found")),
    }
}

fn overview(app: &App, query: &str) -> Result<Reply> {
    let db = app.db();
    let policy = db.policy()?;
    let week = monday(date(query, "week", today()));
    let mut rows = String::new();
    for m in db.members()? {
        let (from, to) = (day_of(&db, m.id, week)?.from_ms, day_of(&db, m.id, week + Days::new(6))?.to_ms);
        let now_day = day_of(&db, m.id, member_today(&db, m.id)?)?;
        let entries = db.entries(m.id, from, to)?;
        let slots = db.slots(m.id, from, to)?;
        let total = worked(&entries, from, to);
        let day_entries = db.entries(m.id, now_day.from_ms, now_day.to_ms)?;
        let manual = by_hand(&entries, from, to);
        let seen = m.last_sync_ms.map_or("never".into(), |t| local(t).format("%-d %b %H:%M").to_string());
        rows.push_str(&format!(
            "<tr><td><a href=\"/member/{}\">{}</a></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=muted>{seen}</td></tr>",
            m.id,
            escape(&m.name),
            duration(worked(&day_entries, now_day.from_ms, now_day.to_ms)),
            duration(total),
            percent(&slots, |s| s.active),
            duration(manual),
            if m.rate > 0.0 { format!("{:.2}", total as f64 / HOUR * m.rate) } else { "—".into() },
        ));
    }
    let checked = if policy.blur { " checked" } else { "" };
    let options: String = (0..=3)
        .map(|n| format!("<option value={n}{}>{n}</option>", if n == policy.screenshots_per_slot { " selected" } else { "" }))
        .collect();
    let (before, after) = (week - Days::new(7), week + Days::new(7));
    let body = format!(
        "<p><a href=\"/?week={before}\">‹ Previous week</a> · Week of {} · <a href=\"/?week={after}\">Next week ›</a></p>\
         <section><table><tr><th>Member</th><th>Today</th><th>This week</th><th>Activity</th><th>Added by hand</th><th>Amount</th><th>Last sent</th></tr>{rows}</table>\
         <p><a href=\"/export.csv?from={week}&to={}\">Download this week as CSV</a></p></section>\
         <section><h2>Add a member</h2><form method=post action=/members><input name=name required placeholder=Name maxlength=80><input name=rate type=number min=0 step=0.01 placeholder=\"Hourly rate (optional)\"><button>Add member</button></form></section>\
         <section><h2>Team settings</h2><form method=post action=/policy><label>Team name <input name=team value=\"{}\" maxlength=80 required></label><label>Screenshots every ten minutes <select name=per_slot>{options}</select></label><label><input type=checkbox name=blur value=1{checked}> Blur screenshots</label><button>Save</button></form>\
         <p class=muted>Activity is the share of time with keyboard or mouse input. Reading, thinking and calls score low, so do not treat it as a measure of the work.</p></section>",
        week.format("%-d %B %Y"),
        week + Days::new(6),
        escape(&policy.team),
    );
    Ok(page(&policy.team, &body))
}

fn member_page(app: &App, id: i64, query: &str) -> Result<Reply> {
    let db = app.db();
    let Some(Member { name, rate, linked, .. }) = db.member(id)? else { return Ok(Reply::text(404, "no such member")) };
    let day = date(query, "day", member_today(&db, id)?);
    let Day { from_ms: from, to_ms: to, offset_min } = day_of(&db, id, day)?;
    let entries = db.entries(id, from, to)?;
    let slots = db.slots(id, from, to)?;
    let shots = db.shots(id, from, to)?;

    let entry_rows: String = entries
        .iter()
        .map(|e| {
            format!(
                "<tr><td>{}–{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                at(e.start_ms.max(from), offset_min, "%H:%M"),
                at(e.end_ms.min(to), offset_min, "%H:%M"),
                if e.project.is_empty() { "No project".into() } else { escape(&e.project) },
                escape(&e.note),
                match by_hand(std::slice::from_ref(e), from, to) {
                    0 => String::new(),
                    ms => format!("{} added by hand", duration(ms)),
                },
            )
        })
        .collect();
    let app_rows: String = db
        .apps(id, from, to)?
        .into_iter()
        .map(|(app, ms)| format!("<tr><td>{}</td><td>{}</td></tr>", escape(&app), duration(ms)))
        .collect();
    let slot_rows: String = slots
        .iter()
        .map(|s| {
            let share = s.active * 100 / s.tracked.max(1);
            format!(
                "<tr><td>{}</td><td><meter min=0 max=100 value={share}></meter>{share}%</td><td>{}%</td><td>{}%</td></tr>",
                at(s.start_ms, offset_min, "%H:%M"),
                s.keyboard * 100 / s.tracked.max(1),
                s.mouse * 100 / s.tracked.max(1),
            )
        })
        .collect();
    let pictures: String = shots
        .iter()
        .map(|s| {
            format!(
                "<figure><a href=\"/shot/{id}/{t}/full\"><img src=\"/shot/{id}/{t}/thumb\" alt=\"Screen at {time}\" loading=lazy></a><figcaption class=muted>{time} {app}</figcaption><form method=post action=\"/member/{id}/shot/{t}/delete\"><button class=quiet>Delete picture</button></form></figure>",
                t = s.taken_ms,
                time = at(s.taken_ms, offset_min, "%H:%M"),
                app = escape(s.app.as_deref().unwrap_or_default()),
            )
        })
        .collect();
    let (before, after) = (day - Days::new(1), day + Days::new(1));
    let body = format!(
        "<p><a href=\"/member/{id}?day={before}\">‹ Previous day</a> · {} · <a href=\"/member/{id}?day={after}\">Next day ›</a></p>\
         <p class=muted>Days and times are on the member's clock, {}.</p>\
         <section><p><b>{}</b> worked · activity <b>{}</b> · keyboard {} · mouse {}</p>\
         <table><tr><th>Time</th><th>Project</th><th>Note</th><th></th></tr>{entry_rows}</table></section>\
         <section><h2>Screenshots</h2><div class=shots>{pictures}</div>{}</section>\
         <section><h2>Applications used while the timer ran</h2><table>{app_rows}</table></section>\
         <section><h2>Activity every ten minutes</h2><table><tr><th>From</th><th>Activity</th><th>Keyboard</th><th>Mouse</th></tr>{slot_rows}</table></section>\
         <section><h2>Member</h2><form method=post action=\"/member/{id}/rate\"><label>Hourly rate <input name=rate type=number min=0 step=0.01 value=\"{rate:.2}\"></label><button>Save</button></form>\
         {computer}\
         <form method=post action=\"/member/{id}/remove\"><label><input type=checkbox name=confirm value=1 required> Revoke their code and delete everything held about them</label><button class=quiet>Remove member</button></form></section>",
        day.format("%A %-d %B %Y"),
        zone(offset_min),
        duration(worked(&entries, from, to)),
        percent(&slots, |s| s.active),
        percent(&slots, |s| s.keyboard),
        percent(&slots, |s| s.mouse),
        if shots.is_empty() { "<p class=muted>No screenshots.</p>" } else { "" },
        computer = if linked {
            format!("<form method=post action=\"/member/{id}/unlink\"><span class=muted>Their code is in use on one computer.</span><button class=quiet>Allow a different computer</button></form>")
        } else {
            String::new()
        },
    );
    Ok(page(&name, &body))
}

/// A timesheet by member, day and project, with the amount owed at each member's rate.
fn export(app: &App, query: &str) -> Result<Reply> {
    let db = app.db();
    let first = date(query, "from", monday(today()));
    let last = date(query, "to", first + Days::new(6));
    let mut out = String::from("member,date,project,hours,added_by_hand_hours,activity_percent,hourly_rate,amount\r\n");
    for m in db.members()? {
        let mut day = first;
        while day <= last && (day - first).num_days() < 400 {
            let Day { from_ms: from, to_ms: to, .. } = day_of(&db, m.id, day)?;
            let entries = db.entries(m.id, from, to)?;
            let mut projects: Vec<&str> = entries.iter().map(|e| e.project.as_str()).collect();
            projects.sort_unstable();
            projects.dedup();
            let slots = db.slots(m.id, from, to)?;
            for project in projects {
                let mine: Vec<SharedEntry> = entries.iter().filter(|e| e.project == project).cloned().collect();
                let hours = worked(&mine, from, to) as f64 / HOUR;
                let during: Vec<SharedSlot> = slots
                    .iter()
                    .filter(|s| mine.iter().any(|e| s.start_ms < e.end_ms && s.start_ms + 600_000 > e.start_ms))
                    .cloned()
                    .collect();
                let fields = [
                    cell(&m.name),
                    day.to_string(),
                    cell(project),
                    format!("{hours:.2}"),
                    format!("{:.2}", by_hand(&mine, from, to) as f64 / HOUR),
                    percent(&during, |s| s.active).trim_end_matches(['%', '—']).to_string(),
                    format!("{:.2}", m.rate),
                    format!("{:.2}", hours * m.rate),
                ];
                out.push_str(&fields.join(","));
                out.push_str("\r\n");
            }
            day = day + Days::new(1);
        }
    }
    let mut reply = Reply::new(200, "text/csv; charset=utf-8", out);
    reply.headers.push(("Content-Disposition", format!("attachment; filename=\"team-{first}-{last}.csv\"")));
    Ok(reply)
}
