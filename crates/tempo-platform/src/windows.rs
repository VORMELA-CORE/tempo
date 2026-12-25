use crate::{Focus, Reading};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

/// UWP apps are hosted by this process; the real app owns a child window.
const FRAME_HOST: &str = "applicationframehost.exe";
const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;

pub fn read() -> Reading {
    Reading { idle_ms: idle_ms(), focus: focus() }
}

fn idle_ms() -> i64 {
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is a correctly sized, writable structure.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return 0;
    }
    // Both counters are 32-bit and wrap after about 49.7 days.
    // SAFETY: no arguments.
    i64::from(unsafe { GetTickCount() }.wrapping_sub(info.dwTime))
}

fn focus() -> Focus {
    // SAFETY: no arguments; a null result is handled.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return if input_desktop_available() { Focus::Unknown } else { Focus::Locked };
    }
    let pid = process_of(window);
    // Elevated processes refuse even a limited query from a normal one.
    let mut app = image_name(pid).unwrap_or_else(|| "Elevated or protected app".into());
    if app.eq_ignore_ascii_case("LockApp.exe") || app.eq_ignore_ascii_case("LogonUI.exe") {
        return Focus::Locked;
    }
    if app.eq_ignore_ascii_case(FRAME_HOST) {
        if let Some(real) = hosted_app(window, pid) {
            app = real;
        }
    }
    Focus::Window { app, title: title_of(window) }
}

/// The secure desktop (lock screen, UAC) cannot be opened by an ordinary process.
fn input_desktop_available() -> bool {
    // SAFETY: the returned handle is closed immediately when not null.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            return false;
        }
        CloseDesktop(desktop);
        true
    }
}

fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` is writable for the duration of the call.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn image_name(pid: u32) -> Option<String> {
    // SAFETY: the handle is checked for null and closed; the buffer length is passed with the buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        path.rsplit('\\').next().map(str::to_owned)
    }
}

fn title_of(window: HWND) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer length is passed with the buffer.
    let length = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

struct Search {
    host: u32,
    found: Option<String>,
}

fn hosted_app(window: HWND, host: u32) -> Option<String> {
    let mut search = Search { host, found: None };
    // SAFETY: `search` outlives the synchronous enumeration that receives its address.
    unsafe { EnumChildWindows(window, Some(visit), std::ptr::addr_of_mut!(search) as LPARAM) };
    search.found
}

unsafe extern "system" fn visit(child: HWND, data: LPARAM) -> i32 {
    // SAFETY: `data` is the `Search` passed by `hosted_app`.
    let search = unsafe { &mut *(data as *mut Search) };
    let pid = process_of(child);
    if pid != search.host {
        search.found = image_name(pid);
    }
    i32::from(search.found.is_none())
}

/// Low-level hooks that only note that a key or the mouse was used.
pub mod input {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, PM_NOREMOVE, SetWindowsHookExW, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL,
        WH_MOUSE_LL, WM_QUIT,
    };

    static KEYBOARD: AtomicBool = AtomicBool::new(false);
    static MOUSE: AtomicBool = AtomicBool::new(false);
    static RUNNING: AtomicBool = AtomicBool::new(false);
    static THREAD: AtomicU32 = AtomicU32::new(0);
    /// Both hooks are in place.
    static HOOKED: AtomicBool = AtomicBool::new(false);
    /// Windows refused them once; do not keep trying every second.
    static REFUSED: AtomicBool = AtomicBool::new(false);

    // Neither hook reads its event: the fact that it ran is all that is wanted.
    unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 {
            KEYBOARD.store(true, SeqCst);
        }
        // SAFETY: the arguments are passed on unchanged.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
    }

    unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 {
            MOUSE.store(true, SeqCst);
        }
        // SAFETY: the arguments are passed on unchanged.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
    }

    /// Starts the hook thread and waits to learn whether Windows accepted the hooks.
    fn start() {
        if REFUSED.load(SeqCst) || RUNNING.swap(true, SeqCst) {
            return;
        }
        let (report, installed) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: the hooks are removed before the thread ends, and the message loop they need
            // runs on the thread that installed them.
            unsafe {
                THREAD.store(GetCurrentThreadId(), SeqCst);
                let module = GetModuleHandleW(std::ptr::null());
                let hooks = [
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), module, 0),
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0),
                ];
                let ok = hooks.iter().all(|h| !h.is_null());
                HOOKED.store(ok, SeqCst);
                REFUSED.store(!ok, SeqCst);
                // The message queue must exist before anyone can post to it.
                let mut message: MSG = std::mem::zeroed();
                PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let _ = report.send(());
                if ok {
                    while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
                }
                for hook in hooks {
                    if !hook.is_null() {
                        UnhookWindowsHookEx(hook);
                    }
                }
            }
            HOOKED.store(false, SeqCst);
            THREAD.store(0, SeqCst);
            RUNNING.store(false, SeqCst);
        });
        let _ = installed.recv_timeout(std::time::Duration::from_secs(2));
    }

    /// False only once Windows has turned the hooks down.
    pub fn available() -> bool {
        !REFUSED.load(SeqCst)
    }

    pub fn take() -> Option<(bool, bool)> {
        start();
        HOOKED.load(SeqCst).then(|| (KEYBOARD.swap(false, SeqCst), MOUSE.swap(false, SeqCst)))
    }

    pub fn stop() {
        let thread = THREAD.load(SeqCst);
        if thread != 0 {
            // SAFETY: posting to a thread that has ended fails harmlessly.
            unsafe { PostThreadMessageW(thread, WM_QUIT, 0, 0) };
        }
    }
}

/// Copies the whole desktop, across all monitors, with GDI.
pub mod screen {
    use crate::Image;
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    pub fn capture() -> Option<Image> {
        // SAFETY: every handle is checked and released; the buffer is sized for the bitmap asked for.
        unsafe {
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let (width, height) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            if width <= 0 || height <= 0 {
                return None;
            }
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return None;
            }
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let mut ok = false;
            if !memory.is_null() && !bitmap.is_null() {
                let previous = SelectObject(memory, bitmap);
                let copied = BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY | CAPTUREBLT);
                SelectObject(memory, previous);
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // Negative: top row first.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                };
                ok = copied != 0
                    && GetDIBits(memory, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) == height;
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !memory.is_null() {
                DeleteDC(memory);
            }
            ReleaseDC(std::ptr::null_mut(), screen);
            ok.then(|| Image {
                width: width as u32,
                height: height as u32,
                rgb: pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect(),
            })
        }
    }
}
