//! HTTP plumbing and the rules every request passes.

use crate::db::{Db, Result};
use crate::{api, dashboard};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Large enough for a fortnight's update or a full screenshot.
const MAX_BODY: u64 = 8 * 1024 * 1024;

pub struct App {
    db: Mutex<Db>,
    password: Vec<u8>,
}

#[derive(Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub authorization: String,
    pub origin: String,
    pub host: String,
    /// Which of a member's computers is calling.
    pub device: String,
    pub body: Vec<u8>,
}

impl Request {
    pub fn parts(&self) -> Vec<&str> {
        self.path.split('/').filter(|p| !p.is_empty()).collect()
    }
}

pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Reply {
        Reply { status, content_type, headers: Vec::new(), body: body.into() }
    }

    pub fn text(status: u16, body: &str) -> Reply {
        Reply::new(status, "text/plain; charset=utf-8", body)
    }

    pub fn html(body: String) -> Reply {
        Reply::new(200, "text/html; charset=utf-8", body)
    }

    pub fn json(value: &serde_json::Value) -> Reply {
        Reply::new(200, "application/json", value.to_string())
    }

    pub fn see(location: String) -> Reply {
        let mut reply = Reply::text(303, "see other");
        reply.headers.push(("Location", location));
        reply
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl App {
    pub fn open(data: &Path, password: &str) -> Result<App> {
        Ok(App { db: Mutex::new(Db::open(data)?), password: Sha256::digest(password).to_vec() })
    }

    pub fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The dashboard's user name is ignored; the password is what counts.
    fn is_manager(&self, authorization: &str) -> bool {
        authorization
            .strip_prefix("Basic ")
            .and_then(|v| base64::engine::general_purpose::STANDARD.decode(v).ok())
            .and_then(|v| String::from_utf8(v).ok())
            .and_then(|v| v.split_once(':').map(|(_, p)| Sha256::digest(p).to_vec()))
            .is_some_and(|given| given == self.password)
    }

    pub fn handle(&self, request: &Request) -> Reply {
        let outcome = if request.parts().first() == Some(&"api") {
            api::route(self, request)
        } else if !self.is_manager(&request.authorization) {
            if !request.authorization.is_empty() {
                std::thread::sleep(Duration::from_millis(500));
            }
            let mut reply = Reply::text(401, "sign in with the manager password");
            reply.headers.push(("WWW-Authenticate", "Basic realm=\"Tempo team\", charset=\"UTF-8\"".into()));
            Ok(reply)
        } else if request.method != "GET" && !same_origin(request) {
            // The browser sends the password by itself, so another site must not be able to submit forms.
            Ok(Reply::text(403, "this form did not come from the dashboard"))
        } else {
            dashboard::route(self, request)
        };
        outcome.unwrap_or_else(|e| {
            eprintln!("tempo-server: {} {}: {e}", request.method, request.path);
            Reply::text(500, "the server could not do that")
        })
    }
}

fn same_origin(request: &Request) -> bool {
    let origin = request.origin.split_once("://").map(|(_, host)| host);
    !request.host.is_empty() && origin == Some(request.host.as_str())
}

pub fn serve(app: &App, mut raw: tiny_http::Request) {
    let header = |name: &str| {
        raw.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.to_string())
    };
    let (path, query) = raw.url().split_once('?').unwrap_or((raw.url(), ""));
    let mut request = Request {
        method: raw.method().to_string(),
        path: path.into(),
        query: query.into(),
        authorization: header("Authorization").unwrap_or_default(),
        origin: header("Origin").unwrap_or_default(),
        host: header("Host").unwrap_or_default(),
        device: header("X-Tempo-Device").unwrap_or_default(),
        body: Vec::new(),
    };
    let reply = match raw.as_reader().take(MAX_BODY + 1).read_to_end(&mut request.body) {
        Ok(n) if n as u64 <= MAX_BODY => app.handle(&request),
        _ => Reply::text(413, "too large"),
    };
    let mut response = tiny_http::Response::from_data(reply.body).with_status_code(reply.status);
    let fixed = [
        ("Content-Type", reply.content_type.to_string()),
        ("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:; form-action 'self'; frame-ancestors 'none'; base-uri 'none'".into()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Referrer-Policy", "same-origin".into()),
        ("Cache-Control", "no-store".into()),
    ];
    for (name, value) in fixed.into_iter().chain(reply.headers) {
        if let Ok(h) = tiny_http::Header::from_bytes(name, value) {
            response.add_header(h);
        }
    }
    let _ = raw.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempo_core::team::{Share, SharedApp, SharedEntry, SharedShot, SharedSlot};

    fn app(name: &str) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("tempo-server-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (App::open(&dir, "correct horse battery").unwrap(), dir)
    }

    fn request(method: &str, path: &str, authorization: &str, body: &[u8]) -> Request {
        Request { method: method.into(), path: path.into(), authorization: authorization.into(), body: body.into(), ..Default::default() }
    }

    fn manager() -> String {
        format!("Basic {}", base64::engine::general_purpose::STANDARD.encode("boss:correct horse battery"))
    }

    fn update(now: i64, shots: Vec<SharedShot>) -> Vec<u8> {
        let (from, start) = (now - 3_600_000, now - 1_800_000);
        serde_json::to_vec(&Share {
            from_ms: from,
            to_ms: now,
            entries: vec![SharedEntry { start_ms: start, end_ms: now, project: "<script>x</script>".into(), note: "=1+1".into(), manual_ms: 0 }],
            slots: vec![SharedSlot { start_ms: start, tracked: 600, active: 300, keyboard: 100, mouse: 250 }],
            apps: vec![SharedApp { day_ms: from, app: "editor".into(), ms: 60_000 }],
            shots,
            days: Vec::new(),
        })
        .unwrap()
    }

    #[test]
    fn members_only_reach_their_own_data_and_managers_need_the_password() {
        let (app, dir) = app("access");
        let ann = format!("Bearer {}", app.db().add_member("Ann", 20.0).unwrap());
        let ben = format!("Bearer {}", app.db().add_member("Ben", 0.0).unwrap());
        let now = now_ms();
        let shot = now - 1000;
        let shots = vec![SharedShot { taken_ms: shot, app: Some("editor".into()) }];
        assert_eq!(app.handle(&request("POST", "/api/sync", "Bearer nonsense", &update(now, vec![]))).status, 401);
        let answer = app.handle(&request("POST", "/api/sync", &ann, &update(now, shots.clone())));
        assert!(String::from_utf8(answer.body).unwrap().contains(&format!("\"need\":[{shot}]")));

        let path = format!("/api/shot/{shot}/full");
        assert_eq!(app.handle(&request("PUT", &path, &ben, &[0xff, 0xd8, 0xff, 0])).status, 404, "not Ben's picture");
        assert_eq!(app.handle(&request("PUT", &path, &ann, b"<html>")).status, 400);
        assert_eq!(app.handle(&request("PUT", &path, &ann, &[0xff, 0xd8, 0xff, 0])).status, 200);

        for bad in ["", ann.as_str(), "Basic Ym9zczp3cm9uZw=="] {
            assert_eq!(app.handle(&request("GET", "/", bad, b"")).status, 401);
            assert_eq!(app.handle(&request("GET", &format!("/shot/1/{shot}/full"), bad, b"")).status, 401);
        }
        let page = app.handle(&request("GET", "/member/1", &manager(), b""));
        let page = String::from_utf8(page.body).unwrap();
        assert!(page.contains("&lt;script&gt;") && !page.contains("<script>"), "member text is escaped");
        let csv = String::from_utf8(app.handle(&request("GET", "/export.csv", &manager(), b"")).body).unwrap();
        assert!(csv.contains("Ann") && csv.contains("0.50") && csv.contains("10.00"), "{csv}");
        let _ = std::fs::remove_dir_all(dir);
    }

    const HOUR: i64 = 3_600_000;

    fn send(app: &App, code: &str, device: &str, share: &Share) -> u16 {
        let mut r = request("POST", "/api/sync", code, &serde_json::to_vec(share).unwrap());
        r.device = device.into();
        app.handle(&r).status
    }

    fn window(from_ms: i64, to_ms: i64, entries: &[(i64, i64)]) -> Share {
        let entries = entries
            .iter()
            .map(|&(start_ms, end_ms)| SharedEntry { start_ms, end_ms, project: String::new(), note: String::new(), manual_ms: 0 })
            .collect();
        Share { from_ms, to_ms, entries, slots: vec![], apps: vec![], shots: vec![], days: vec![] }
    }

    #[test]
    fn a_send_only_replaces_its_own_window() {
        let (app, dir) = app("window");
        let ann = format!("Bearer {}", app.db().add_member("Ann", 0.0).unwrap());
        let now = now_ms();
        let day = now - now % (24 * HOUR) - 48 * HOUR;
        let slot = |start_ms| SharedSlot { start_ms, tracked: 600, active: 1, keyboard: 0, mouse: 0 };
        let mut first = window(day - HOUR, day + HOUR, &[(day - HOUR, day - HOUR / 2), (day, day + HOUR)]);
        first.slots = vec![slot(day - 600_000), slot(day)];
        assert_eq!(send(&app, &ann, "", &first), 200);

        // An older stretch sent late must not erase what follows it, and a window that starts at
        // midnight must not erase the ten minutes before.
        assert_eq!(send(&app, &ann, "", &window(day - 3 * HOUR, day - 2 * HOUR, &[])), 200);
        assert_eq!(app.db().entries(1, 0, now).unwrap().len(), 2);
        let mut next = window(day, day + HOUR, &[(day, day + HOUR)]);
        next.slots = vec![slot(day)];
        assert_eq!(send(&app, &ann, "", &next), 200);
        assert_eq!(app.db().slots(1, 0, now).unwrap().len(), 2);

        assert_eq!(send(&app, &ann, "", &window(day, day, &[])), 400);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_code_belongs_to_one_computer_until_a_manager_unlinks_it() {
        let (app, dir) = app("device");
        let ann = format!("Bearer {}", app.db().add_member("Ann", 0.0).unwrap());
        let now = now_ms();
        let share = window(now - HOUR, now, &[]);
        assert_eq!(send(&app, &ann, "laptop", &share), 200);
        assert_eq!(send(&app, &ann, "desktop", &share), 409);
        let mut unlink = request("POST", "/member/1/unlink", &manager(), b"");
        (unlink.host, unlink.origin) = ("team.local".into(), "https://team.local".into());
        assert_eq!(app.handle(&unlink).status, 303);
        assert_eq!(send(&app, &ann, "desktop", &share), 200);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Exactly what 0.4.1 sends: no days, and no header naming the computer.
    #[test]
    fn an_app_from_before_days_and_devices_still_syncs() {
        let (app, dir) = app("old-client");
        let ann = format!("Bearer {}", app.db().add_member("Ann", 0.0).unwrap());
        let now = now_ms();
        let (from, start) = (now - 2 * HOUR, now - HOUR);
        let body = format!(
            r#"{{"from_ms":{from},"to_ms":{now},"entries":[{{"start_ms":{start},"end_ms":{now},"project":"","note":"","manual_ms":0}}],"slots":[],"apps":[],"shots":[]}}"#
        );
        for _ in 0..2 {
            assert_eq!(app.handle(&request("POST", "/api/sync", &ann, body.as_bytes())).status, 200);
        }
        assert_eq!(app.db().entries(1, 0, now + HOUR).unwrap().len(), 1);
        assert!(!app.db().members().unwrap()[0].linked);
        assert_eq!(app.handle(&request("GET", "/member/1", &manager(), b"")).status, 200);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn totals_follow_the_members_own_days() {
        let (app, dir) = app("zones");
        let ann = format!("Bearer {}", app.db().add_member("Ann", 0.0).unwrap());
        let now = now_ms();
        // A member fourteen hours ahead of UTC: their day starts at 10:00 the previous UTC day.
        let utc_midnight = now - now % (24 * HOUR) - 72 * HOUR;
        let start = utc_midnight - 14 * HOUR;
        let mut share = window(start, now, &[(start + HOUR, start + 3 * HOUR)]);
        share.days = vec![tempo_core::team::SharedDay { start_ms: start, end_ms: start + 24 * HOUR, utc_offset_min: 14 * 60 }];
        assert_eq!(send(&app, &ann, "", &share), 200);
        let date = chrono::DateTime::from_timestamp_millis(utc_midnight).unwrap().date_naive();
        let page = |path: String| String::from_utf8(app.handle(&request("GET", &path, &manager(), b"")).body).unwrap();
        let mut member = request("GET", "/member/1", &manager(), b"");
        member.query = format!("day={date}");
        let member = String::from_utf8(app.handle(&member).body).unwrap();
        assert!(member.contains("01:00–03:00") && member.contains("<b>2h 00m</b>") && member.contains("UTC+14:00"), "{member}");
        let mut export = request("GET", "/export.csv", &manager(), b"");
        export.query = format!("from={date}&to={date}");
        let csv = String::from_utf8(app.handle(&export).body).unwrap();
        assert!(csv.contains(&format!("{date},")) && csv.contains(",2.00,"), "{csv}");
        assert!(page("/".into()).contains("Ann"));
        // An older app sends an entry over midnight whole. Neither day may show more by hand than worked.
        let midnight = start + 24 * HOUR;
        let mut night = window(start, now, &[(midnight - 2 * HOUR, midnight + 2 * HOUR)]);
        night.entries[0].manual_ms = 4 * HOUR;
        assert_eq!(send(&app, &ann, "", &night), 200);
        let mut export = request("GET", "/export.csv", &manager(), b"");
        export.query = format!("from={date}&to={date}");
        let csv = String::from_utf8(app.handle(&export).body).unwrap();
        assert!(csv.contains(",2.00,2.00,"), "{csv}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_restores_with_its_pictures_and_old_data_is_upgraded() {
        let (app, dir) = app("backup");
        let token = app.db().add_member("Ann", 12.5).unwrap();
        let ann = format!("Bearer {token}");
        let now = now_ms();
        let taken = now - 1000;
        app.handle(&request("POST", "/api/sync", &ann, &update(now, vec![SharedShot { taken_ms: taken, app: None }])));
        for kind in ["full", "thumb"] {
            app.handle(&request("PUT", &format!("/api/shot/{taken}/{kind}"), &ann, &[0xff, 0xd8, 0xff]));
        }
        let copy = dir.with_extension("copy");
        let _ = std::fs::remove_dir_all(&copy);
        assert_eq!(app.db().backup(&copy).unwrap(), 2);
        assert!(app.db().backup(&copy).is_err(), "never written over an earlier backup");

        let restored = App::open(&copy, "correct horse battery").unwrap();
        assert_eq!(restored.db().member_for(&token).unwrap(), Some(1));
        assert_eq!(restored.db().entries(1, 0, now + HOUR).unwrap().len(), 1);
        assert!(restored.db().shot_path(1, taken, false).exists());

        // A database from before versions were counted gains the new column.
        drop(restored);
        rusqlite::Connection::open(copy.join("team.db"))
            .unwrap()
            .execute_batch("ALTER TABLE member DROP COLUMN device; DROP TABLE member_day; PRAGMA user_version=0;")
            .unwrap();
        assert!(!App::open(&copy, "correct horse battery").unwrap().db().members().unwrap()[0].linked);
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(copy);
    }

    #[test]
    fn deletions_follow_and_removed_pictures_stay_removed() {
        let (app, dir) = app("delete");
        let ann = format!("Bearer {}", app.db().add_member("Ann", 0.0).unwrap());
        let now = now_ms();
        let shots = vec![SharedShot { taken_ms: now - 2000, app: None }, SharedShot { taken_ms: now - 1000, app: None }];
        app.handle(&request("POST", "/api/sync", &ann, &update(now, shots.clone())));
        for s in &shots {
            for kind in ["full", "thumb"] {
                app.handle(&request("PUT", &format!("/api/shot/{}/{kind}", s.taken_ms), &ann, &[0xff, 0xd8, 0xff]));
            }
        }
        // The member deletes the first picture.
        app.handle(&request("POST", "/api/sync", &ann, &update(now, shots[1..].to_vec())));
        assert!(!app.db().shot_path(1, now - 2000, false).exists());
        assert!(app.db().shot_path(1, now - 1000, false).exists());

        let mut form = request("POST", &format!("/member/1/shot/{}/delete", now - 1000), &manager(), b"");
        (form.host, form.origin) = ("team.local".into(), "https://evil.example".into());
        assert_eq!(app.handle(&form).status, 403, "another site cannot submit the form");
        form.origin = "https://team.local".into();
        assert_eq!(app.handle(&form).status, 303);
        let answer = app.handle(&request("POST", "/api/sync", &ann, &update(now, shots[1..].to_vec())));
        assert!(String::from_utf8(answer.body).unwrap().contains("\"need\":[]"));

        app.db().remove_member(1).unwrap();
        assert_eq!(app.handle(&request("GET", "/api/me", &ann, b"")).status, 401);
        assert!(!dir.join("shots/1").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
