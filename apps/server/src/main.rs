//! The team server: members' computers send timer time to it, and managers read it in a browser.

mod api;
mod dashboard;
mod db;
mod web;

use std::sync::Arc;
use std::time::Duration;

const WORKERS: usize = 4;

fn main() {
    if let Err(e) = run() {
        eprintln!("tempo-server: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let env = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
    let data = env("TEMPO_DATA", "tempo-server-data");
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => {}
        ["--version"] => {
            println!("tempo-server {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        ["backup", to] => {
            if !std::path::Path::new(&data).join("team.db").exists() {
                return Err(format!("no team database in {data}; set TEMPO_DATA").into());
            }
            let pictures = db::Db::open(data.as_ref())?.backup(to.as_ref())?;
            println!("backed up the database and {pictures} picture files to {to}");
            return Ok(());
        }
        _ => return Err("usage: tempo-server [backup <empty folder> | --version]".into()),
    }
    let password = env("TEMPO_ADMIN_PASSWORD", "");
    if password.chars().count() < 12 {
        return Err("set TEMPO_ADMIN_PASSWORD to at least 12 characters".into());
    }
    let listen = env("TEMPO_LISTEN", "127.0.0.1:8787");
    let keep_days: i64 = env("TEMPO_KEEP_DAYS", "90").parse()?;
    let app = Arc::new(web::App::open(data.as_ref(), &password)?);

    let server = Arc::new(tiny_http::Server::http(&listen).map_err(|e| e.to_string())?);
    println!("tempo-server listening on http://{listen}, data in {data}");
    for _ in 0..WORKERS {
        let (server, app) = (server.clone(), app.clone());
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                web::serve(&app, request);
            }
        });
    }
    loop {
        if keep_days > 0 {
            if let Err(e) = app.db().purge(web::now_ms() - keep_days * db::DAY_MS) {
                eprintln!("tempo-server: could not delete old data: {e}");
            }
        }
        std::thread::sleep(Duration::from_secs(3600));
    }
}
