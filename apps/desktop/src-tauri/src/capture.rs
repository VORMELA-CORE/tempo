//! Screenshots and the notices that go with them.

use crate::state::{now_ms, Shared};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
use tempo_core::{monitor::file_names, Settings};
use tempo_platform::Focus;

const MAX_WIDTH: u32 = 1920;
const THUMB_WIDTH: u32 = 400;
/// A blurred picture keeps this many pixels across, too few to read text.
const BLUR_WIDTH: u32 = 160;

pub fn notify(app: &AppHandle, body: &str) {
    let _ = app.notification().builder().title("Tempo").body(body).show();
}

/// A different number on every call, from the operating system's hash seeds.
pub fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// The focused application, when a picture of this moment may be kept.
fn allowed(shared: &Shared, settings: &Settings) -> Option<String> {
    let reading = tempo_platform::read();
    let Focus::Window { app, title } = reading.focus else { return None };
    if reading.idle_ms >= settings.idle_minutes * 60_000 {
        return None;
    }
    let core = shared.lock();
    (!core.store.is_excluded(&app, &title).unwrap_or(true)).then_some(app)
}

/// Takes one picture standing for `[from, to)`, unless the rules say not to. Runs on its own thread.
pub fn take(app: AppHandle, shared: Shared, settings: Settings, from: i64, to: i64) {
    std::thread::spawn(move || {
        let Some(focused) = allowed(&shared, &settings) else { return };
        let taken_ms = now_ms();
        let Some(image) = tempo_platform::screenshot() else { return };
        // The window may have changed while the screen was being read. Check again before writing.
        if allowed(&shared, &settings).is_none() {
            return;
        }
        let Some(picture) = RgbImage::from_raw(image.width, image.height, image.rgb) else { return };
        let picture = prepare(DynamicImage::ImageRgb8(picture), settings.blur_screenshots);
        let saved = {
            let core = shared.lock();
            // The user may have paused, deleted or stopped the timer in the meantime.
            let still = core.store.settings().is_ok_and(|s| !s.paused)
                && (settings.screenshots_always || core.store.running_entry().is_ok_and(|e| e.is_some()));
            still && save(&core.store, taken_ms, from, to, &focused, &picture).is_ok()
        };
        if saved && settings.notify_screenshots {
            notify(&app, "Screenshot taken");
        }
    });
}

fn prepare(picture: DynamicImage, blur: bool) -> DynamicImage {
    let picture = if picture.width() > MAX_WIDTH { picture.resize(MAX_WIDTH, u32::MAX, FilterType::Triangle) } else { picture };
    if !blur {
        return picture;
    }
    let (width, height) = (picture.width(), picture.height());
    picture.resize(BLUR_WIDTH, u32::MAX, FilterType::Triangle).resize_exact(width, height, FilterType::Triangle)
}

fn save(
    store: &tempo_core::Store,
    taken_ms: i64,
    from: i64,
    to: i64,
    app: &str,
    picture: &DynamicImage,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = store.screens_dir().ok_or("no folder for screenshots")?;
    std::fs::create_dir_all(&dir)?;
    let [full, thumb] = file_names(taken_ms);
    // Record first: a row without a file is harmless, a file without a row could never be deleted.
    store.add_screenshot(taken_ms, from, to, Some(app))?;
    std::fs::write(dir.join(full), jpeg(picture, 70)?)?;
    std::fs::write(dir.join(thumb), jpeg(&picture.thumbnail(THUMB_WIDTH, u32::MAX), 70)?)?;
    Ok(())
}

fn jpeg(picture: &DynamicImage, quality: u8) -> image::ImageResult<Vec<u8>> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(&picture.to_rgb8())?;
    Ok(bytes)
}
