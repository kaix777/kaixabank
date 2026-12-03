//! Standalone Windows 11 Edge WebView2 GUI launcher (`kaixabank-launcher.exe`).

#![windows_subsystem = "windows"]

mod backend;
mod ui;
mod webview2;

use std::cell::RefCell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, GetStockObject, NULL_BRUSH};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, HTCAPTION, IDC_ARROW, LoadCursorW, MESSAGEBOX_STYLE, MB_ICONERROR, MB_OK,
    MSG, MessageBoxW, PostQuitMessage, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_MINIMIZE,
    SW_SHOW, SendMessageW, ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_NCLBUTTONDOWN,
    WM_SIZE, WNDCLASSEXW, WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_POPUP, WS_VISIBLE,
};

use backend::{AppState, WM_APP_REFRESH, resolve_root_dir, shell_open};
use ui::LAUNCHER_HTML;
use webview2::{WebViewController, create_webview, to_wide};

const WIN_W: i32 = 980;
const WIN_H: i32 = 620;

thread_local! {
    static CTRL: RefCell<Option<WebViewController>> = const { RefCell::new(None) };
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn push_snapshot() {
    STATE.with(|s| {
        if let Some(app) = s.borrow().as_ref() {
            let json = app.snapshot_json();
            CTRL.with(|c| {
                if let Some(ctrl) = c.borrow().as_ref() {
                    ctrl.post_json(&json);
                }
            });
        }
    });
}

fn handle_message(hwnd: HWND, msg: &str) {
    if msg == "ready" {
        push_snapshot();
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                app.check_updates_async(hwnd);
            }
        });
        return;
    }
    if msg == "drag" {
        unsafe {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
        }
        return;
    }
    if msg == "minimize" {
        unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        return;
    }
    if msg == "close" {
        unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        return;
    }
    if msg == "browse" {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref()
                && app.browse_game_exe(hwnd)
            {
                push_snapshot();
            }
        });
        return;
    }
    if let Some(prof) = msg.strip_prefix("select:") {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                app.set_profile(prof);
            }
        });
        push_snapshot();
        return;
    }
    if let Some(prof) = msg.strip_prefix("play:") {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                app.launch(hwnd, prof);
            }
        });
        push_snapshot();
        return;
    }
    if msg == "stop" {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                app.stop_running();
            }
        });
        return;
    }
    if msg == "logs" {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                app.open_logs();
            }
        });
        return;
    }
    if msg == "github" {
        shell_open("https://github.com/kaix777/kaixabank");
        return;
    }
    if msg == "releases" {
        shell_open("https://github.com/kaix777/kaixabank/releases");
        return;
    }
    if msg == "open_latest" {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                let url = app.inner.lock().unwrap().latest_url.clone();
                shell_open(&url);
            }
        });
        return;
    }
    if msg == "check_update" {
        STATE.with(|s| {
            if let Some(app) = s.borrow().as_ref() {
                app.check_updates_async(hwnd);
            }
        });
        push_snapshot();
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let mut rc: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetClientRect(hwnd, &mut rc) };
            CTRL.with(|c| {
                if let Some(ctrl) = c.borrow().as_ref() {
                    ctrl.set_bounds(rc);
                }
            });
            0
        }
        WM_APP_REFRESH => {
            push_snapshot();
            0
        }
        WM_CLOSE => {
            CTRL.with(|c| {
                if let Some(ctrl) = c.borrow_mut().take() {
                    ctrl.close();
                }
            });
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn show_error(msg: &str) {
    let title = to_wide("kaixabank Launcher");
    let body = to_wide(msg);
    let style: MESSAGEBOX_STYLE = MB_OK | MB_ICONERROR;
    unsafe {
        MessageBoxW(null_mut(), body.as_ptr(), title.as_ptr(), style);
    }
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    }

    let root = resolve_root_dir();
    STATE.with(|s| {
        *s.borrow_mut() = Some(AppState::new(root.clone()));
    });

    let hinstance = unsafe { GetModuleHandleW(null()) };
    let class_name = to_wide("KaixabankLauncherWindow");
    let title = to_wide("kaixabank");

    let bg_brush = unsafe { CreateSolidBrush(0x0018_050B) }; // #0b0518 RGB in BGR
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: null_mut(),
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hbrBackground: if bg_brush.is_null() {
            unsafe { GetStockObject(NULL_BRUSH as i32) }
        } else {
            bg_brush
        },
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: null_mut(),
    };

    if unsafe { RegisterClassExW(&wc) } == 0 {
        show_error("Failed to register launcher window class.");
        unsafe { CoUninitialize() };
        return;
    }

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let pos_x = ((screen_w - WIN_W) / 2).max(0);
    let pos_y = ((screen_h - WIN_H) / 2).max(0);

    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN | WS_MINIMIZEBOX,
            pos_x,
            pos_y,
            WIN_W,
            WIN_H,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        show_error("Failed to create launcher window.");
        unsafe { CoUninitialize() };
        return;
    }

    // Apply Windows 11 rounded corners (DWMWCP_ROUND = 2).
    let corner_pref: u32 = 2;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_pref as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        ShowWindow(hwnd, SW_SHOW);
    }

    let user_data_dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.clone())
        .join("kaixabank")
        .join("WebView2");

    if let Err(err) = create_webview(hwnd, &user_data_dir, move |ctrl| {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(hwnd, &mut rc) };
        ctrl.set_bounds(rc);
        ctrl.set_visible(true);
        ctrl.add_web_message_handler(move |msg| {
            handle_message(hwnd, &msg);
        });
        ctrl.navigate_to_string(LAUNCHER_HTML);
        CTRL.with(|c| {
            *c.borrow_mut() = Some(ctrl);
        });
    }) {
        show_error(&err);
        unsafe { CoUninitialize() };
        return;
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        CoUninitialize();
    }
}
