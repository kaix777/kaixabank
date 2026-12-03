//! Minimal, zero-dependency Edge WebView2 COM bindings for Windows 11.
//!
//! Resolves `EmbeddedBrowserWebView.dll` from the installed Edge WebView2
//! Runtime (or Edge browser fallback) and invokes
//! `CreateWebViewEnvironmentWithOptionsInternal` directly so the launcher ships
//! as a single standalone `.exe` with no `WebView2Loader.dll` beside it.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, S_OK};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows_sys::core::{BOOL, GUID, HRESULT, PCWSTR, PWSTR};

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub unsafe fn from_wide_ptr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WebView2Color {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[repr(C)]
struct IUnknownVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct ComInterface {
    vtbl: *const *const c_void,
}

unsafe fn vtbl_fn<T: Copy>(obj: *mut c_void, index: usize) -> T {
    unsafe {
        let iface = &*(obj as *const ComInterface);
        let ptr = *iface.vtbl.add(index);
        std::mem::transmute_copy(&ptr)
    }
}

pub unsafe fn com_add_ref(obj: *mut c_void) {
    if !obj.is_null() {
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = vtbl_fn(obj, 1);
            f(obj);
        }
    }
}

pub unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = vtbl_fn(obj, 2);
            f(obj);
        }
    }
}

pub struct WebViewController {
    ptr: *mut c_void,
    webview: *mut c_void,
}

impl WebViewController {
    pub unsafe fn from_raw(controller: *mut c_void) -> Option<Self> {
        if controller.is_null() {
            return None;
        }
        unsafe {
            com_add_ref(controller);

            // put_DefaultBackgroundColor via ICoreWebView2Controller2 (IID c979903e-d4ca-4228-92eb-47ee3fa96eab)
            let iid_ctrl2 = GUID {
                data1: 0xc979_903e,
                data2: 0xd4ca,
                data3: 0x4228,
                data4: [0x92, 0xeb, 0x47, 0xee, 0x3f, 0xa9, 0x6e, 0xab],
            };
            let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT =
                vtbl_fn(controller, 0);
            let mut ctrl2: *mut c_void = null_mut();
            if qi(controller, &iid_ctrl2, &mut ctrl2) == S_OK && !ctrl2.is_null() {
                let put_bg: unsafe extern "system" fn(*mut c_void, WebView2Color) -> HRESULT =
                    vtbl_fn(ctrl2, 27);
                let _ = put_bg(
                    ctrl2,
                    WebView2Color {
                        a: 255,
                        r: 11,
                        g: 5,
                        b: 24,
                    },
                );
                com_release(ctrl2);
            }

            let get_wv: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                vtbl_fn(controller, 25);
            let mut wv: *mut c_void = null_mut();
            if get_wv(controller, &mut wv) != S_OK || wv.is_null() {
                com_release(controller);
                return None;
            }

            // Configure minimal clean desktop-app settings.
            let get_settings: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                vtbl_fn(wv, 3);
            let mut settings: *mut c_void = null_mut();
            if get_settings(wv, &mut settings) == S_OK && !settings.is_null() {
                let put_status: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
                    vtbl_fn(settings, 10);
                let put_devtools: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
                    vtbl_fn(settings, 12);
                let put_ctx_menu: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
                    vtbl_fn(settings, 14);
                let put_zoom: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
                    vtbl_fn(settings, 18);
                let _ = put_status(settings, 0);
                let _ = put_devtools(settings, 0);
                let _ = put_ctx_menu(settings, 0);
                let _ = put_zoom(settings, 0);
                com_release(settings);
            }

            Some(Self {
                ptr: controller,
                webview: wv,
            })
        }
    }

    pub fn set_bounds(&self, rect: RECT) {
        unsafe {
            let put_bounds: unsafe extern "system" fn(*mut c_void, RECT) -> HRESULT =
                vtbl_fn(self.ptr, 6);
            let _ = put_bounds(self.ptr, rect);
        }
    }

    pub fn set_visible(&self, visible: bool) {
        unsafe {
            let put_vis: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT =
                vtbl_fn(self.ptr, 4);
            let _ = put_vis(self.ptr, if visible { 1 } else { 0 });
        }
    }

    pub fn navigate_to_string(&self, html: &str) {
        let w = to_wide(html);
        unsafe {
            let nav: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT =
                vtbl_fn(self.webview, 6);
            let _ = nav(self.webview, w.as_ptr());
        }
    }

    pub fn post_json(&self, json: &str) {
        let w = to_wide(json);
        unsafe {
            let post: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT =
                vtbl_fn(self.webview, 32);
            let _ = post(self.webview, w.as_ptr());
        }
    }

    pub fn add_web_message_handler<F>(&self, on_message: F)
    where
        F: FnMut(String) + 'static,
    {
        let handler = Box::into_raw(Box::new(WebMessageHandler {
            vtbl: &WEB_MESSAGE_VTBL,
            refs: AtomicU32::new(1),
            cb: Box::new(on_message),
        }));
        let mut token: i64 = 0;
        unsafe {
            let add: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT =
                vtbl_fn(self.webview, 34);
            let _ = add(self.webview, handler as *mut c_void, &mut token);
            com_release(handler as *mut c_void);
        }
    }

    pub fn close(&self) {
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> HRESULT = vtbl_fn(self.ptr, 24);
            let _ = f(self.ptr);
        }
    }
}

impl Drop for WebViewController {
    fn drop(&mut self) {
        unsafe {
            com_release(self.webview);
            com_release(self.ptr);
        }
    }
}

// --- COM Callback Objects ---

#[repr(C)]
struct HandlerVtbl {
    base: IUnknownVtbl,
    invoke: unsafe extern "system" fn(*mut c_void, HRESULT, *mut c_void) -> HRESULT,
}

#[repr(C)]
struct WebMessageVtbl {
    base: IUnknownVtbl,
    invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
struct EnvHandler {
    vtbl: &'static HandlerVtbl,
    refs: AtomicU32,
    hwnd: HWND,
    on_ready: Option<Box<dyn FnOnce(WebViewController)>>,
}

#[repr(C)]
struct CtrlHandler {
    vtbl: &'static HandlerVtbl,
    refs: AtomicU32,
    on_ready: Option<Box<dyn FnOnce(WebViewController)>>,
}

#[repr(C)]
struct WebMessageHandler {
    vtbl: &'static WebMessageVtbl,
    refs: AtomicU32,
    cb: Box<dyn FnMut(String)>,
}

const IID_IUNKNOWN: GUID = GUID {
    data1: 0x0000_0000,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn handler_qi(
    this: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() || riid.is_null() {
        return -2147467261i32; // E_POINTER
    }
    unsafe {
        if guid_eq(&*riid, &IID_IUNKNOWN) {
            *ppv = this;
            com_add_ref(this);
            return S_OK;
        }
        // Accept any requested WebView2 handler IID as single-interface IUnknown.
        *ppv = this;
        com_add_ref(this);
        S_OK
    }
}

unsafe extern "system" fn env_add_ref(this: *mut c_void) -> u32 {
    unsafe { (&*(this as *mut EnvHandler)).refs.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn env_release(this: *mut c_void) -> u32 {
    unsafe {
        let prev = (&*(this as *mut EnvHandler)).refs.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(this as *mut EnvHandler));
        }
        prev - 1
    }
}

unsafe extern "system" fn env_invoke(
    this: *mut c_void,
    result: HRESULT,
    env: *mut c_void,
) -> HRESULT {
    unsafe {
        let h = &mut *(this as *mut EnvHandler);
        if result == S_OK
            && !env.is_null()
            && let Some(on_ready) = h.on_ready.take()
        {
            let ctrl_handler = Box::into_raw(Box::new(CtrlHandler {
                vtbl: &CTRL_VTBL,
                refs: AtomicU32::new(1),
                on_ready: Some(on_ready),
            }));
            let create_ctrl: unsafe extern "system" fn(
                *mut c_void,
                HWND,
                *mut c_void,
            ) -> HRESULT = vtbl_fn(env, 3);
            let _ = create_ctrl(env, h.hwnd, ctrl_handler as *mut c_void);
            com_release(ctrl_handler as *mut c_void);
        }
    }
    S_OK
}

unsafe extern "system" fn ctrl_add_ref(this: *mut c_void) -> u32 {
    unsafe { (&*(this as *mut CtrlHandler)).refs.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn ctrl_release(this: *mut c_void) -> u32 {
    unsafe {
        let prev = (&*(this as *mut CtrlHandler)).refs.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(this as *mut CtrlHandler));
        }
        prev - 1
    }
}

unsafe extern "system" fn ctrl_invoke(
    this: *mut c_void,
    result: HRESULT,
    controller: *mut c_void,
) -> HRESULT {
    unsafe {
        let h = &mut *(this as *mut CtrlHandler);
        if result == S_OK
            && let Some(on_ready) = h.on_ready.take()
            && let Some(wrapped) = WebViewController::from_raw(controller)
        {
            on_ready(wrapped);
        }
    }
    S_OK
}

unsafe extern "system" fn msg_add_ref(this: *mut c_void) -> u32 {
    unsafe {
        (&*(this as *mut WebMessageHandler))
            .refs
            .fetch_add(1, Ordering::Relaxed)
            + 1
    }
}

unsafe extern "system" fn msg_release(this: *mut c_void) -> u32 {
    unsafe {
        let prev = (&*(this as *mut WebMessageHandler))
            .refs
            .fetch_sub(1, Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(this as *mut WebMessageHandler));
        }
        prev - 1
    }
}

unsafe extern "system" fn msg_invoke(
    this: *mut c_void,
    _sender: *mut c_void,
    args: *mut c_void,
) -> HRESULT {
    unsafe {
        if !args.is_null() {
            let try_get_str: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT =
                vtbl_fn(args, 5);
            let mut ptr: PWSTR = null_mut();
            let msg = if try_get_str(args, &mut ptr) == S_OK && !ptr.is_null() {
                let s = from_wide_ptr(ptr);
                CoTaskMemFree(ptr as *const c_void);
                s
            } else {
                let get_json: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT =
                    vtbl_fn(args, 4);
                let mut jptr: PWSTR = null_mut();
                if get_json(args, &mut jptr) == S_OK && !jptr.is_null() {
                    let s = from_wide_ptr(jptr);
                    CoTaskMemFree(jptr as *const c_void);
                    s
                } else {
                    String::new()
                }
            };
            if !msg.is_empty() {
                let h = &mut *(this as *mut WebMessageHandler);
                (h.cb)(msg);
            }
        }
    }
    S_OK
}

static ENV_VTBL: HandlerVtbl = HandlerVtbl {
    base: IUnknownVtbl {
        query_interface: handler_qi,
        add_ref: env_add_ref,
        release: env_release,
    },
    invoke: env_invoke,
};

static CTRL_VTBL: HandlerVtbl = HandlerVtbl {
    base: IUnknownVtbl {
        query_interface: handler_qi,
        add_ref: ctrl_add_ref,
        release: ctrl_release,
    },
    invoke: ctrl_invoke,
};

static WEB_MESSAGE_VTBL: WebMessageVtbl = WebMessageVtbl {
    base: IUnknownVtbl {
        query_interface: handler_qi,
        add_ref: msg_add_ref,
        release: msg_release,
    },
    invoke: msg_invoke,
};

// --- Runtime Discovery & Initialization ---

fn query_reg_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut kind: u32 = 0;
        let mut bytes: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            null_mut(),
            &mut kind,
            null_mut(),
            &mut bytes,
        );
        if rc != 0 || kind != REG_SZ || bytes < 2 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let rc2 = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        );
        RegCloseKey(hkey);
        if rc2 != 0 {
            return None;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        Some(String::from_utf16_lossy(&buf))
    }
}

fn find_embedded_webview_dll() -> Option<PathBuf> {
    const CLIENT_KEY_WOW64: &str =
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    const CLIENT_KEY: &str =
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

    for (root, key) in [
        (HKEY_LOCAL_MACHINE, CLIENT_KEY_WOW64),
        (HKEY_CURRENT_USER, CLIENT_KEY),
        (HKEY_LOCAL_MACHINE, CLIENT_KEY),
    ] {
        if let Some(eb) = query_reg_string(root, key, "EBWebView") {
            let p = Path::new(&eb).join("EBWebView\\x64\\EmbeddedBrowserWebView.dll");
            if p.is_file() {
                return Some(p);
            }
            let p2 = Path::new(&eb).join("x64\\EmbeddedBrowserWebView.dll");
            if p2.is_file() {
                return Some(p2);
            }
        }
        if let Some(pv) = query_reg_string(root, key, "pv") {
            for base in [
                std::env::var_os("ProgramFiles(x86)"),
                std::env::var_os("ProgramFiles"),
                std::env::var_os("LOCALAPPDATA"),
            ]
            .into_iter()
            .flatten()
            {
                let p = PathBuf::from(base)
                    .join("Microsoft\\EdgeWebView\\Application")
                    .join(&pv)
                    .join("EBWebView\\x64\\EmbeddedBrowserWebView.dll");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    // Filesystem fallback across EdgeWebView / Edge Application folders.
    for base in [
        std::env::var_os("ProgramFiles(x86)"),
        std::env::var_os("ProgramFiles"),
        std::env::var_os("LOCALAPPDATA"),
    ]
    .into_iter()
    .flatten()
    {
        for sub in [
            "Microsoft\\EdgeWebView\\Application",
            "Microsoft\\Edge\\Application",
        ] {
            let app_dir = PathBuf::from(&base).join(sub);
            if let Ok(entries) = std::fs::read_dir(&app_dir) {
                let mut candidates: Vec<PathBuf> = entries
                    .filter_map(Result::ok)
                    .map(|e| e.path().join("EBWebView\\x64\\EmbeddedBrowserWebView.dll"))
                    .filter(|p| p.is_file())
                    .collect();
                candidates.sort();
                if let Some(last) = candidates.pop() {
                    return Some(last);
                }
            }
        }
    }

    None
}

type CreateEnvInternalFn = unsafe extern "system" fn(
    check_running: BOOL,
    runtime_type: i32,
    user_data_folder: PCWSTR,
    env_options: *mut c_void,
    created_handler: *mut c_void,
) -> HRESULT;

pub fn create_webview<F>(hwnd: HWND, user_data_dir: &Path, on_ready: F) -> Result<(), String>
where
    F: FnOnce(WebViewController) + 'static,
{
    let dll_path = find_embedded_webview_dll().ok_or_else(|| {
        "Microsoft Edge WebView2 Runtime was not found on this system.".to_owned()
    })?;
    let dll_w = to_wide(&dll_path.to_string_lossy());
    let module = unsafe { LoadLibraryW(dll_w.as_ptr()) };
    if module.is_null() {
        return Err(format!(
            "Failed to load WebView2 runtime DLL: {}",
            dll_path.display()
        ));
    }

    let proc = unsafe {
        GetProcAddress(
            module,
            b"CreateWebViewEnvironmentWithOptionsInternal\0".as_ptr(),
        )
    };
    let Some(proc_fn) = proc else {
        return Err("Missing CreateWebViewEnvironmentWithOptionsInternal export.".to_owned());
    };
    let create_fn: CreateEnvInternalFn = unsafe { std::mem::transmute(proc_fn) };

    let _ = std::fs::create_dir_all(user_data_dir);
    let udf_w = to_wide(&user_data_dir.to_string_lossy());

    let handler = Box::into_raw(Box::new(EnvHandler {
        vtbl: &ENV_VTBL,
        refs: AtomicU32::new(1),
        hwnd,
        on_ready: Some(Box::new(on_ready)),
    }));

    // runtimeType = 0 (WebView2), checkRunning = TRUE (1)
    let hr = unsafe { create_fn(1, 0, udf_w.as_ptr(), null_mut(), handler as *mut c_void) };
    unsafe { com_release(handler as *mut c_void) };
    if hr != S_OK {
        return Err(format!(
            "CreateWebViewEnvironmentWithOptionsInternal failed (HRESULT 0x{hr:08X})"
        ));
    }
    Ok(())
}

/// Helper to keep unused LPARAM warning quiet if needed.
pub fn _lparam_zero() -> LPARAM {
    0
}
