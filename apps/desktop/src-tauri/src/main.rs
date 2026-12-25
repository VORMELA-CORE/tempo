#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod commands;
mod state;
mod team;

use state::{Shared, TrayHandle};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

const HIDDEN_FLAG: &str = "--hidden";

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--self-test") {
        std::process::exit(state::self_test(args.next()));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![HIDDEN_FLAG])))
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let shared = Shared::open(dir.join("tempo.db"))?;
            app.manage(shared.clone());
            let tray = build_tray(app.handle())?;
            app.manage(tray);
            state::refresh_tray(app.handle());
            team::run(app.handle().clone(), shared.clone());
            state::collect(app.handle().clone(), shared);
            if !std::env::args().any(|a| a == HIDDEN_FLAG) {
                show(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps Tempo recording in the tray; Quit is in the tray menu.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_state,
            commands::timeline,
            commands::save_settings,
            commands::set_autostart,
            commands::assign,
            commands::assign_part,
            commands::answer_away,
            commands::delete_blocks,
            commands::undo,
            commands::delete_range,
            commands::delete_all,
            commands::save_project,
            commands::add_rule,
            commands::delete_rule,
            commands::add_exclusion,
            commands::delete_exclusion,
            commands::start_timer,
            commands::stop_timer,
            commands::add_entry,
            commands::delete_entry,
            commands::export,
            commands::activity,
            commands::screenshots,
            commands::screenshot_image,
            commands::delete_screenshot,
            commands::preview_team,
            commands::join_team,
            commands::leave_team,
            commands::sync_team,
        ])
        .run(tauri::generate_context!())
        .expect("Tempo could not start");
}

fn show(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        // A window larger than the screen would hide its lower controls behind the taskbar.
        if let (Ok(Some(monitor)), Ok(size)) = (window.current_monitor(), window.outer_size()) {
            let area = monitor.work_area().size;
            if size.width > area.width || size.height > area.height {
                let _ = window.maximize();
            }
        }
        let _ = window.set_focus();
    }
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<TrayHandle> {
    let open = MenuItem::with_id(app, "open", "Open Tempo", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause recording", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Tempo", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &pause, &quit])?;
    let icon = TrayIconBuilder::with_id("tempo")
        .icon(tauri::include_image!("icons/tray-recording.png"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "pause" => state::toggle_pause(app),
            "quit" => {
                state::finish(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(TrayHandle { icon, pause })
}
