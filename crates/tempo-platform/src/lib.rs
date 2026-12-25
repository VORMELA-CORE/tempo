//! Reads the focused window, idle time, whether the keyboard or mouse was used, and the screen.
//! Input is reduced to two yes-or-no flags: which key, what text or where the pointer went is never
//! kept, so there is nothing here that could log typing.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, PartialEq)]
pub enum Focus {
    Window { app: String, title: String },
    Locked,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Reading {
    pub idle_ms: i64,
    pub focus: Focus,
}

pub fn read() -> Reading {
    #[cfg(windows)]
    return windows::read();
    #[cfg(target_os = "linux")]
    return linux::read();
    #[cfg(not(any(windows, target_os = "linux")))]
    Reading { idle_ms: 0, focus: Focus::Unknown }
}

/// Red, green and blue bytes, top row first.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Whether `(keyboard, mouse)` were used since the last call. The first call starts watching.
/// `None` where the system cannot tell them apart.
pub fn take_input() -> Option<(bool, bool)> {
    #[cfg(windows)]
    return windows::input::take();
    #[cfg(not(windows))]
    None
}

/// Stops watching the keyboard and mouse.
pub fn stop_input() {
    #[cfg(windows)]
    windows::input::stop();
}

/// Whether keyboard and mouse use can be reported separately here.
pub fn splits_input() -> bool {
    #[cfg(windows)]
    return windows::input::available();
    #[cfg(not(windows))]
    false
}

/// A picture of every screen, or `None` where the system does not allow one.
pub fn screenshot() -> Option<Image> {
    #[cfg(windows)]
    return windows::screen::capture();
    #[cfg(target_os = "linux")]
    return linux::screenshot();
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}

/// A plain sentence when screenshots cannot work on this desktop.
pub fn screenshot_limitation() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    return linux::screenshot_limitation();
    #[cfg(not(target_os = "linux"))]
    None
}

/// A plain sentence when window tracking cannot work on this desktop.
pub fn limitation() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    return linux::limitation();
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn reading_never_panics_and_idle_is_not_negative() {
        assert!(super::read().idle_ms >= 0);
    }
}
