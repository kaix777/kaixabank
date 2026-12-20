//! Window creation, message loop, DPI-aware borderless fullscreen with aspect fit,
//! live display-mode switching (`ask_display_mode`), Alt+Enter toggle, and F2 cursor release.
//!
//! Borderless DPI-awareness, aspect-preserving fit, and backdrop logic adapted
//! from upstream GPL-3.0-or-later presentation work.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::{SHOWN_IN, on_wine};

/// What the input side (`larp-hle` gameinput's mouse and keyboard) does
/// with a window message: `Some(result)` when it handled it (the procedure
/// returns that), `None` to go on.
pub type WindowInput =
    fn(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize>;

static WINDOW_INPUT: std::sync::OnceLock<WindowInput> = std::sync::OnceLock::new();

/// Sets the input side's handler of window messages, once.
pub fn on_window_input(f: WindowInput) {
    let _ = WINDOW_INPUT.set(f);
}

/// For the procedure of a window (the title's, through `larp-hle`, or
/// ours), after [`alt_enter`]: what the input side made of `message`.
pub fn window_input(
    hwnd: *mut std::ffi::c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    WINDOW_INPUT.get().and_then(|f| f(hwnd, message, wparam, lparam))
}

/// Requested display mode state (`DISPLAY_ASKED`).
const ASKED_NONE: u8 = 0;
const ASKED_WINDOWED: u8 = 1;
const ASKED_BORDERLESS: u8 = 2;
/// `WM_APP_BORDERLESS` parameter: fit an already borderless window again.
const REFIT: usize = 3;

static DISPLAY_ASKED: AtomicU8 = AtomicU8::new(ASKED_NONE);
/// Packed swapchain dimensions `(width << 32) | height` for borderless aspect fitting.
static SWAPCHAIN_SIZE: AtomicU64 = AtomicU64::new(0);
/// Full-monitor black backdrop window behind a letterboxed borderless game window.
static BACKDROP: AtomicUsize = AtomicUsize::new(0);

/// Records the active swapchain size and requests a borderless refit if the aspect changed.
pub(super) fn set_swapchain_size(width: u32, height: u32) {
    let next = (u64::from(width) << 32) | u64::from(height);
    let prev = SWAPCHAIN_SIZE.swap(next, Ordering::Release);
    if prev != next {
        let hwnd = SHOWN_IN.load(Ordering::Acquire);
        if hwnd != 0
            && WINDOWED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|w| w.hwnd == hwnd)
        {
            post_refit(HWND(hwnd as *mut std::ffi::c_void));
        }
    }
}

/// Returns whether startup env or a prior `ask_display_mode` call requested borderless.
pub(super) fn apply_initial_display_mode(hwnd: HWND) {
    let env_mode = std::env::var("LARP_DISPLAY_MODE")
        .or_else(|_| std::env::var("KAIXABANK_DISPLAY_MODE"))
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let asked = DISPLAY_ASKED.load(Ordering::Acquire);
    let want_borderless = match asked {
        ASKED_BORDERLESS => true,
        ASKED_WINDOWED => false,
        _ => matches!(
            env_mode.as_str(),
            "borderless" | "borderless-fullscreen" | "borderless_fullscreen" | "fullscreen"
        ),
    };
    if want_borderless {
        DISPLAY_ASKED.store(ASKED_BORDERLESS, Ordering::Release);
        // SAFETY: posts to our presentation window; handled on its own thread.
        let _ = unsafe {
            PostMessageW(
                Some(hwnd),
                WM_APP_BORDERLESS,
                WPARAM(usize::from(ASKED_BORDERLESS)),
                LPARAM(0),
            )
        };
        tracing::info!(mode = %env_mode, "display mode: borderless fullscreen queued on window thread");
    }
}

/// Applies the requested display mode (`true` for borderless fullscreen over
/// the monitor, `false` for a framed window). Before the presentation window
/// exists it is remembered for startup; after, it switches live on the
/// window's own thread.
pub fn ask_display_mode(borderless: bool) {
    let asked = if borderless { ASKED_BORDERLESS } else { ASKED_WINDOWED };
    DISPLAY_ASKED.store(asked, Ordering::Release);
    let hwnd = SHOWN_IN.load(Ordering::Acquire);
    if hwnd != 0 {
        // SAFETY: posts to our presentation window; handled on its own thread (`alt_enter`).
        let _ = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut std::ffi::c_void)),
                WM_APP_BORDERLESS,
                WPARAM(usize::from(asked)),
                LPARAM(0),
            )
        };
    }
}

/// Current live window mode string for the in-game settings menu.
pub fn display_mode_status() -> String {
    if SHOWN_IN.load(Ordering::Acquire) == 0 {
        return String::new();
    }
    if WINDOWED.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        "Now: borderless fullscreen.".to_owned()
    } else {
        "Now: windowed.".to_owned()
    }
}

/// Temporarily overrides the calling thread's DPI awareness to Per-Monitor v2
/// while querying monitor bounds and placing a borderless window so Windows
/// display scaling (125%/150%/200%) uses exact physical monitor pixels.
struct PerMonitorDpiAwareness(isize);

impl PerMonitorDpiAwareness {
    fn enter() -> Self {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetThreadDpiAwarenessContext(context: isize) -> isize;
        }
        const PER_MONITOR_AWARE_V2: isize = -4;
        // SAFETY: changes only the current thread's DPI awareness; Drop restores it.
        Self(unsafe { SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for PerMonitorDpiAwareness {
    fn drop(&mut self) {
        if self.0 != 0 {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn SetThreadDpiAwarenessContext(context: isize) -> isize;
            }
            // SAFETY: self.0 is the previous context returned by enter().
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// A window of the given client size, owned by its own message thread.
pub(super) fn window(width: u32, height: u32) -> windows::core::Result<HWND> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("kaixabank-window".into())
        .spawn(move || {
            let made = make_window(width, height);
            let ok = made.is_ok();
            let _ = sender.send(made.map(|h| h.0 as usize));
            if ok {
                pump();
            }
        })
        .map_err(|_| windows::core::Error::empty())?;
    let hwnd = receiver
        .recv()
        .map_err(|_| windows::core::Error::empty())??;
    Ok(HWND(hwnd as *mut _))
}

pub(super) const WM_APP_BORDERLESS: u32 = WM_APP + 1;

extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if alt_enter(hwnd.0, message, wparam.0, lparam.0) {
        return LRESULT(0);
    }
    if let Some(handled) = window_input(hwnd.0, message, wparam.0, lparam.0) {
        return LRESULT(handled);
    }
    // SAFETY: the default handling for our window.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// For the procedure of a window (the title's, through `larp-hle`, or
/// ours), before anything else sees `message`: handles display-mode messages,
/// DPI/monitor refits, topmost Z-order maintenance on `WM_ACTIVATE`, F2 cursor
/// release, and Alt+Enter in the window the picture is shown in.
pub fn alt_enter(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> bool {
    let shown = SHOWN_IN.load(Ordering::Acquire);
    if hwnd as usize == shown {
        const VK_F2: usize = 0x71;
        if message == WM_KEYDOWN && wparam == VK_F2 {
            if lparam & (1 << 30) == 0 {
                toggle_free_cursor();
            }
            return true;
        }
        if message == WM_SETCURSOR && FREE_CURSOR.load(Ordering::Acquire) {
            show_arrow();
            return true;
        }
        if message == WM_APP_BORDERLESS {
            if wparam == REFIT {
                refit_borderless(HWND(hwnd));
                return true;
            }
            let is_borderless = WINDOWED.lock().unwrap_or_else(|e| e.into_inner()).is_some();
            match wparam as u8 {
                ASKED_WINDOWED if is_borderless => switch_borderless(HWND(hwnd)),
                ASKED_BORDERLESS if !is_borderless => switch_borderless(HWND(hwnd)),
                ASKED_NONE => switch_borderless(HWND(hwnd)),
                _ => {}
            }
            return true;
        }
    }

    let watched = matches!(
        message,
        WM_ACTIVATE | WM_SIZE | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_WINDOWPOSCHANGED
    );
    let borderless = if watched && shown != 0 && hwnd as usize == shown {
        WINDOWED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|w| w.hwnd == hwnd as usize)
            .map(|w| (w.topmost, w.letterboxed, w.monitor))
    } else {
        None
    };
    if let Some((topmost, letterboxed, monitor)) = borderless {
        let window = HWND(hwnd);
        let z_only = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        // SAFETY: the shown window and backdrop on the shown window's thread.
        unsafe {
            match message {
                WM_ACTIVATE => {
                    let active = (wparam & 0xFFFF) != WA_INACTIVE as usize;
                    let minimized = (wparam >> 16) & 0xFFFF != 0;
                    if active {
                        if topmost {
                            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, z_only);
                        }
                        if letterboxed
                            && !minimized
                            && !IsIconic(window).as_bool()
                            && let Some(bd) = backdrop()
                        {
                            let _ = SetWindowPos(bd, Some(window), 0, 0, 0, 0, z_only | SWP_SHOWWINDOW);
                        }
                    } else {
                        if topmost {
                            if let Some(bd) = backdrop() {
                                let _ = SetWindowPos(bd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, z_only);
                            }
                            let _ = SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, z_only);
                        }
                        if minimized {
                            hide_backdrop();
                        }
                    }
                }
                WM_SIZE if wparam == SIZE_MINIMIZED as usize => hide_backdrop(),
                WM_SIZE if letterboxed => {
                    if let Some(bd) = backdrop() {
                        let _ = SetWindowPos(bd, Some(window), 0, 0, 0, 0, z_only | SWP_SHOWWINDOW);
                    }
                }
                WM_DISPLAYCHANGE | WM_DPICHANGED => post_refit(window),
                WM_WINDOWPOSCHANGED => {
                    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
                    if !IsIconic(window).as_bool()
                        && MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST).0 as isize != monitor
                    {
                        post_refit(window);
                    }
                }
                _ => {}
            }
        }
        return false;
    }

    const ALT: isize = 1 << 29;
    const REPEAT: isize = 1 << 30;
    const VK_RETURN: usize = 0x0D;
    let enter = match message {
        WM_SYSKEYDOWN => wparam == VK_RETURN,
        WM_SYSCHAR => wparam == usize::from(b'\r'),
        _ => false,
    };
    if !enter || lparam & ALT == 0 || hwnd as usize != shown {
        return false;
    }
    if message == WM_SYSKEYDOWN && lparam & REPEAT == 0 {
        switch_borderless(HWND(hwnd));
    }
    true
}

static FREE_CURSOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// F2 has freed the mouse pointer: the title is to get nothing from the mouse.
pub fn cursor_free() -> bool {
    FREE_CURSOR.load(Ordering::Acquire)
}

fn show_arrow() {
    // SAFETY: the system's own arrow, set for the pointer.
    unsafe {
        if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
    }
}

fn toggle_free_cursor() {
    let free = !FREE_CURSOR.fetch_xor(true, Ordering::AcqRel);
    // SAFETY: plain calls on the window's own thread.
    unsafe {
        if free {
            let _ = ClipCursor(None);
            for _ in 0..16 {
                if ShowCursor(true) >= 0 {
                    break;
                }
            }
            show_arrow();
        } else {
            SetCursor(None);
        }
    }
    tracing::info!(free, "mouse pointer: F2");
}

struct Windowed {
    hwnd: usize,
    style: isize,
    ex_style: isize,
    placement: WINDOWPLACEMENT,
    topmost: bool,
    letterboxed: bool,
    monitor: isize,
}

// SAFETY: a window's handle as a number and plain values.
unsafe impl Send for Windowed {}

static WINDOWED: Mutex<Option<Windowed>> = Mutex::new(None);

/// Fits `(sw, sh)` inside `(mw, mh)` preserving aspect ratio; returns `(ox, oy, w, h)`.
/// Bars of at most 1% of the monitor's side are dropped to keep full monitor coverage.
fn fit_aspect(mw: i32, mh: i32, sw: u32, sh: u32) -> (i32, i32, i32, i32) {
    if mw <= 0 || mh <= 0 || sw == 0 || sh == 0 {
        return (0, 0, mw, mh);
    }
    let (mw64, mh64, sw64, sh64) = (i64::from(mw), i64::from(mh), i64::from(sw), i64::from(sh));
    let lhs = mw64 * sh64;
    let rhs = mh64 * sw64;
    if lhs < rhs {
        let fit_h = ((lhs + sw64 / 2) / sw64) as i32;
        if (mh - fit_h) * 100 > mh {
            return (0, (mh - fit_h) / 2, mw, fit_h);
        }
    } else if lhs > rhs {
        let fit_w = ((rhs + sh64 / 2) / sh64) as i32;
        if (mw - fit_w) * 100 > mw {
            return ((mw - fit_w) / 2, 0, fit_w, mh);
        }
    }
    (0, 0, mw, mh)
}

fn backdrop() -> Option<HWND> {
    let bd = BACKDROP.load(Ordering::Acquire);
    (bd != 0).then_some(HWND(bd as *mut std::ffi::c_void))
}

fn hide_backdrop() {
    if let Some(bd) = backdrop() {
        // SAFETY: our own backdrop window on the window thread.
        let _ = unsafe { ShowWindow(bd, SW_HIDE) };
    }
}

fn post_refit(hwnd: HWND) {
    // SAFETY: posts to our presentation window; handled on its own thread.
    let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_BORDERLESS, WPARAM(REFIT), LPARAM(0)) };
}

extern "system" fn backdrop_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        let shown = SHOWN_IN.load(Ordering::Acquire);
        if shown != 0 {
            // SAFETY: activates our own presentation window without activating the backdrop.
            let _ = unsafe { SetForegroundWindow(HWND(shown as *mut std::ffi::c_void)) };
        }
        return LRESULT(MA_NOACTIVATE as isize);
    }
    // SAFETY: default handling for the backdrop window.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn ensure_backdrop() -> Option<HWND> {
    let existing = BACKDROP.load(Ordering::Acquire);
    if existing != 0 {
        return Some(HWND(existing as *mut std::ffi::c_void));
    }
    use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
    const CLASS: PCWSTR = w!("kaixabank-backdrop");
    // SAFETY: creates a plain black non-activating popup window on the window thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(backdrop_proc),
            hInstance: instance.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        BACKDROP.store(hwnd.0 as usize, Ordering::Release);
        Some(hwnd)
    }
}

struct BorderlessMode {
    exact: bool,
    composed: bool,
    wine: bool,
}

impl BorderlessMode {
    fn stays_short(self) -> bool {
        !self.exact && !self.wine && self.composed
    }
}

struct Fit {
    topmost: bool,
    letterboxed: bool,
    monitor: isize,
}

/// Returns whether a swap chain of `(width, height)` is larger than the
/// physical monitor holding `hwnd` (disables tearing on oversized 4K->1080p chains).
pub(super) fn is_oversized(hwnd: HWND, width: u32, height: u32) -> bool {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    let _dpi = PerMonitorDpiAwareness::enter();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain monitor query for a live window handle.
    if unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor) }
        .as_bool()
    {
        let m = monitor.rcMonitor;
        let mw = u32::try_from(m.right - m.left).unwrap_or(0);
        let mh = u32::try_from(m.bottom - m.top).unwrap_or(0);
        mw > 0 && mh > 0 && (width > mw || height > mh)
    } else {
        false
    }
}

fn fit_borderless(hwnd: HWND) -> Option<Fit> {
    let _dpi = PerMonitorDpiAwareness::enter();
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    // SAFETY: our caller's window and our backdrop, on the window thread.
    unsafe {
        let handle = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(handle, &mut monitor).as_bool() {
            return None;
        }
        let env_on = |name: &str| {
            std::env::var(name)
                .ok()
                .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
        };
        let wine = on_wine();
        let short = BorderlessMode {
            exact: env_on("LARP_BORDERLESS_EXACT"),
            composed: env_on("LARP_BORDERLESS_COMPOSED"),
            wine,
        }
        .stays_short();
        let m = monitor.rcMonitor;
        let mw = m.right - m.left;
        let mh = m.bottom - m.top;
        let packed = SWAPCHAIN_SIZE.load(Ordering::Acquire);
        let (sw, sh) = ((packed >> 32) as u32, packed as u32);
        let (ox, oy, fit_w, fit_h) = if wine || env_on("LARP_BORDERLESS_STRETCH") {
            (0, 0, mw, mh)
        } else {
            fit_aspect(mw, mh, sw, sh)
        };
        let letterboxed = fit_w < mw || fit_h < mh;
        let borderless_h = if !letterboxed && short {
            fit_h.saturating_sub(1)
        } else {
            fit_h
        };
        let topmost = short || letterboxed;
        let foreground = GetForegroundWindow() == hwnd;
        let (z_after, z_flags) = match (foreground, topmost) {
            (false, _) => (None, SWP_NOZORDER),
            (true, true) => (Some(HWND_TOPMOST), SET_WINDOW_POS_FLAGS(0)),
            (true, false) => (Some(HWND_NOTOPMOST), SET_WINDOW_POS_FLAGS(0)),
        };
        let _ = SetWindowPos(
            hwnd,
            z_after,
            m.left + ox,
            m.top + oy,
            fit_w,
            borderless_h,
            SWP_NOOWNERZORDER | SWP_FRAMECHANGED | z_flags,
        );
        if letterboxed {
            if let Some(bd) = ensure_backdrop() {
                let _ = SetWindowPos(
                    bd,
                    Some(hwnd),
                    m.left,
                    m.top,
                    mw,
                    mh,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
            }
        } else {
            hide_backdrop();
        }
        tracing::info!(
            left = m.left + ox,
            top = m.top + oy,
            width = fit_w,
            height = borderless_h,
            letterboxed,
            topmost,
            foreground,
            "display mode: borderless fullscreen active"
        );
        Some(Fit {
            topmost,
            letterboxed,
            monitor: handle.0 as isize,
        })
    }
}

fn refit_borderless(hwnd: HWND) {
    let ours = WINDOWED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|w| w.hwnd == hwnd.0 as usize);
    // SAFETY: plain query on our caller's window.
    if !ours || unsafe { IsIconic(hwnd) }.as_bool() {
        return;
    }
    if let Some(fit) = fit_borderless(hwnd) {
        let mut windowed = WINDOWED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = windowed.as_mut().filter(|w| w.hwnd == hwnd.0 as usize) {
            w.topmost = fit.topmost;
            w.letterboxed = fit.letterboxed;
            w.monitor = fit.monitor;
        }
    }
}

fn switch_borderless(hwnd: HWND) {
    let _dpi = PerMonitorDpiAwareness::enter();
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let was = WINDOWED.lock().unwrap_or_else(|e| e.into_inner()).take();
    // SAFETY: our caller's window, on its own thread; plain calls on it.
    unsafe {
        if let Some(was) = was.filter(|w| w.hwnd == hwnd.0 as usize) {
            hide_backdrop();
            SetWindowLongPtrW(hwnd, GWL_STYLE, was.style);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, was.ex_style);
            let _ = SetWindowPlacement(hwnd, &was.placement);
            let (z_after, flags) = if was.topmost {
                (Some(HWND_NOTOPMOST), SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED)
            } else {
                (None, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED)
            };
            let _ = SetWindowPos(hwnd, z_after, 0, 0, 0, 0, flags);
            tracing::info!("display mode: window restored to windowed");
            return;
        }
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetWindowPlacement(hwnd, &mut placement).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool()
        {
            tracing::warn!("display mode: the window's place or its monitor is not known; staying windowed");
            return;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let frame = WS_OVERLAPPEDWINDOW.0 as isize;
        let edges = (WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE).0 as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !frame);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style & !edges);
        let Some(fit) = fit_borderless(hwnd) else {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style);
            tracing::warn!("display mode: the window's monitor is not known; staying windowed");
            return;
        };
        *WINDOWED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Windowed {
            hwnd: hwnd.0 as usize,
            style,
            ex_style,
            placement,
            topmost: fit.topmost,
            letterboxed: fit.letterboxed,
            monitor: fit.monitor,
        });
    }
}

fn make_window(width: u32, height: u32) -> windows::core::Result<HWND> {
    const CLASS: PCWSTR = w!("Kaixabank");
    // SAFETY: registers our class once and creates a window of it.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, false)?;
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Kaixabank"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn pump() {
    let mut message = MSG::default();
    // SAFETY: the standard message loop of this thread's window.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fit_aspect;

    #[test]
    fn fit_aspect_letterboxes_and_pillarboxes_cleanly() {
        assert_eq!(fit_aspect(1920, 1080, 1920, 1080), (0, 0, 1920, 1080));
        assert_eq!(fit_aspect(3440, 1440, 1920, 1080), (440, 0, 2560, 1440));
        assert_eq!(fit_aspect(1920, 1200, 1920, 1080), (0, 60, 1920, 1080));
    }

    #[test]
    fn fit_aspect_drops_slivers_of_one_percent_or_less() {
        assert_eq!(fit_aspect(1360, 768, 1920, 1080), (0, 0, 1360, 768));
    }
}
