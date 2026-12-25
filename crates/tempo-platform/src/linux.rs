//! Ubuntu support is secondary. Idle and lock use GNOME's D-Bus services. GNOME on Wayland only
//! reveals the focused window through a Shell extension; X11 uses `xprop`.

use crate::{Focus, Image, Reading};
use std::process::Command;

pub fn read() -> Reading {
    Reading { idle_ms: idle_ms(), focus: focus() }
}

pub fn limitation() -> Option<&'static str> {
    let window = x11() || gnome_window().is_some();
    match (window, idle_reply().is_some()) {
        (true, true) => None,
        (false, true) => Some("This desktop does not share the focused window. On GNOME, enable the \"Focused Window D-Bus\" extension."),
        (true, false) => Some("This desktop does not report idle time or screen lock, so time away is counted as active. Both need GNOME."),
        (false, false) => Some("This desktop does not share the focused window, idle time or screen lock, so Tempo cannot follow your work here. It needs GNOME or an X11 session."),
    }
}

fn x11() -> bool {
    std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "x11")
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn gdbus(dest: &str, path: &str, method: &str) -> Option<String> {
    output("gdbus", &["call", "--session", "--dest", dest, "--object-path", path, "--method", method])
}

fn idle_reply() -> Option<String> {
    gdbus("org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core", "org.gnome.Mutter.IdleMonitor.GetIdletime")
}

fn idle_ms() -> i64 {
    // The reply looks like `(uint64 1234,)`.
    idle_reply()
        .and_then(|r| r.split_whitespace().nth(1)?.trim_end_matches([',', ')']).parse().ok())
        .unwrap_or(0)
}

fn focus() -> Focus {
    let locked = gdbus("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver.GetActive");
    if locked.is_some_and(|r| r.contains("true")) {
        return Focus::Locked;
    }
    let window = if x11() { x11_window() } else { gnome_window() };
    match window {
        Some((app, title)) => Focus::Window { app, title },
        None => Focus::Unknown,
    }
}

fn gnome_window() -> Option<(String, String)> {
    let reply = gdbus(
        "org.gnome.Shell",
        "/org/gnome/shell/extensions/FocusedWindow",
        "org.gnome.shell.extensions.FocusedWindow.Get",
    )?;
    // The reply is a GVariant tuple around a JSON object.
    let json = &reply[reply.find('{')?..=reply.rfind('}')?];
    let value: serde_json::Value = serde_json::from_str(&json.replace("\\'", "'").replace("\\\\", "\\")).ok()?;
    let app = value["wm_class"].as_str()?.to_string();
    Some((app, value["title"].as_str().unwrap_or_default().to_string()))
}

fn x11_window() -> Option<(String, String)> {
    let root = output("xprop", &["-root", "_NET_ACTIVE_WINDOW"])?;
    let id = root.split_whitespace().last()?;
    let props = output("xprop", &["-id", id, "WM_CLASS", "_NET_WM_NAME"])?;
    let quoted = |key: &str| {
        let line = props.lines().find(|l| l.starts_with(key))?;
        let (_, value) = line.split_once('=')?;
        value.rsplit('"').nth(1).map(str::to_owned)
    };
    Some((quoted("WM_CLASS")?, quoted("_NET_WM_NAME").unwrap_or_default()))
}

/// Wayland only lets an application see the screen after asking each time, so only X11 works.
pub fn screenshot_limitation() -> Option<&'static str> {
    if !x11() {
        Some("Screenshots need an X11 session on Linux. Under Wayland none are taken.")
    } else if Command::new("xwd").arg("-help").output().is_err() {
        Some("Screenshots need the xwd program (package x11-apps).")
    } else {
        None
    }
}

pub fn screenshot() -> Option<Image> {
    if !x11() {
        return None;
    }
    let out = Command::new("xwd").args(["-root", "-silent"]).output().ok()?;
    parse_xwd(&out.stdout)
}

/// Reads the 24 and 32 bit pictures `xwd` writes on current X servers.
fn parse_xwd(data: &[u8]) -> Option<Image> {
    let word = |i: usize| Some(u32::from_be_bytes(data.get(i * 4..i * 4 + 4)?.try_into().ok()?));
    let (header, version, width, height) = (word(0)? as usize, word(1)?, word(4)?, word(5)?);
    let (byte_order, bits, stride, colours) = (word(7)?, word(11)?, word(12)? as usize, word(19)? as usize);
    let bytes = (bits / 8) as usize;
    if version != 7 || !matches!(bytes, 3 | 4) || width == 0 || height == 0 || width > 32_768 || height > 32_768 {
        return None;
    }
    // Twelve bytes per colour-map entry sit between the header and the pixels.
    let pixels = data.get(header.checked_add(colours.checked_mul(12)?)?..)?;
    if stride < width as usize * bytes || pixels.len() < stride.checked_mul(height as usize)? {
        return None;
    }
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for row in pixels.chunks_exact(stride).take(height as usize) {
        for p in row.chunks_exact(bytes).take(width as usize) {
            if byte_order == 0 {
                rgb.extend_from_slice(&[p[2], p[1], p[0]]);
            } else {
                rgb.extend_from_slice(&p[bytes - 3..]);
            }
        }
    }
    Some(Image { width, height, rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xwd_pixels_become_rgb_and_bad_files_are_refused() {
        let mut header = [0u32; 25];
        (header[0], header[1], header[4], header[5], header[11], header[12]) = (100, 7, 2, 1, 32, 8);
        let mut file: Vec<u8> = header.iter().flat_map(|w| w.to_be_bytes()).collect();
        file.extend_from_slice(&[3, 2, 1, 0, 6, 5, 4, 0]);
        assert_eq!(parse_xwd(&file).unwrap().rgb, vec![1, 2, 3, 4, 5, 6]);
        assert!(parse_xwd(&file[..104]).is_none());
        assert!(parse_xwd(b"not a picture").is_none());
    }
}
