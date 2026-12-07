//! Native Windows 11 backend for `kaixabank-launcher.exe`.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE};
use windows_sys::core::BOOL;
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, EVENT_MODIFY_STATE, OpenEventW, SetEvent,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP};

use crate::webview2::{from_wide_ptr, to_wide};

pub const WM_APP_REFRESH: u32 = WM_APP + 1;

pub mod meta {
    include!(concat!(env!("OUT_DIR"), "/meta.rs"));
}

#[derive(Clone)]
pub struct AppState {
    pub root: PathBuf,
    pub inner: Arc<Mutex<SharedState>>,
}

pub struct SharedState {
    pub profile: String,
    pub running: bool,
    pub running_profile: String,
    pub started_at: Option<Instant>,
    pub last_exit_code: Option<i32>,
    pub last_error: Option<String>,
    pub update_status: String,
    pub latest_tag: String,
    pub latest_url: String,
    pub update_message: String,
}

impl AppState {
    pub fn new(root: PathBuf) -> Self {
        let profile = read_selected_profile(&root);
        Self {
            root,
            inner: Arc::new(Mutex::new(SharedState {
                profile,
                running: false,
                running_profile: String::new(),
                started_at: None,
                last_exit_code: None,
                last_error: None,
                update_status: "idle".to_owned(),
                latest_tag: meta::VERSION.to_owned(),
                latest_url: "https://github.com/kaix777/kaixabank/releases".to_owned(),
                update_message: String::new(),
            })),
        }
    }

    pub fn snapshot_json(&self) -> String {
        let st = self.inner.lock().unwrap();
        let (game_dir, game_exe) = read_config_bat(&self.root);
        let game_exe_valid = !game_exe.is_empty() && Path::new(&game_exe).is_file();

        let exe_path = self.root.join("kaixabank.exe");
        let exe_exists = exe_path.is_file();
        let exe_size_mb = std::fs::metadata(&exe_path)
            .map(|m| m.len() as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);

        let cache_dir = self.root.join("cache");
        let known_pipelines = cache_dir.join("pipelines").join("known-pipelines.bin");
        let (cache_files, cache_mb) = dir_stats(&cache_dir);
        let cache_ready = known_pipelines.is_file() || cache_files > 0;

        let preset_sx = self
            .root
            .join("presets")
            .join("1_Xbox_Series_X.bat")
            .is_file();
        let preset_ss = self
            .root
            .join("presets")
            .join("2_Xbox_Series_S.bat")
            .is_file();

        let last_log = self.root.join("logs").join("last_run.log");
        let log_exists = last_log.is_file();
        let log_kb = std::fs::metadata(&last_log)
            .map(|m| m.len() / 1024)
            .unwrap_or(0);

        let (cpu, gpu, ram_gb) = detect_hardware();
        let elapsed_sec = st
            .started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);

        let mut j = String::with_capacity(4096);
        j.push('{');
        push_kv_str(&mut j, "version", meta::VERSION);
        j.push(',');
        push_kv_str(&mut j, "commit", meta::COMMIT);
        j.push(',');
        push_kv_str(&mut j, "changelog", meta::CHANGELOG_MD);
        j.push(',');
        push_kv_str(&mut j, "rootDir", &self.root.to_string_lossy());
        j.push(',');
        push_kv_str(&mut j, "profile", &st.profile);
        j.push(',');
        push_kv_str(&mut j, "gameDir", &game_dir);
        j.push(',');
        push_kv_str(&mut j, "gameExe", &game_exe);
        j.push(',');
        push_kv_bool(&mut j, "gameExeValid", game_exe_valid);
        j.push(',');
        push_kv_bool(&mut j, "exeExists", exe_exists);
        j.push(',');
        push_kv_raw(&mut j, "exeSizeMb", &format!("{exe_size_mb:.2}"));
        j.push(',');
        push_kv_bool(&mut j, "cacheReady", cache_ready);
        j.push(',');
        push_kv_raw(&mut j, "cacheFiles", &cache_files.to_string());
        j.push(',');
        push_kv_raw(&mut j, "cacheMb", &format!("{cache_mb:.1}"));
        j.push(',');
        push_kv_bool(&mut j, "presetSx", preset_sx);
        j.push(',');
        push_kv_bool(&mut j, "presetSs", preset_ss);
        j.push(',');
        push_kv_bool(&mut j, "logExists", log_exists);
        j.push(',');
        push_kv_raw(&mut j, "logKb", &log_kb.to_string());
        j.push(',');
        push_kv_str(&mut j, "cpu", &cpu);
        j.push(',');
        push_kv_str(&mut j, "gpu", &gpu);
        j.push(',');
        push_kv_raw(&mut j, "ramGb", &format!("{ram_gb:.1}"));
        j.push(',');
        push_kv_bool(&mut j, "running", st.running);
        j.push(',');
        push_kv_str(&mut j, "runningProfile", &st.running_profile);
        j.push(',');
        push_kv_raw(&mut j, "elapsedSec", &elapsed_sec.to_string());
        j.push(',');
        match st.last_exit_code {
            Some(c) => push_kv_raw(&mut j, "lastExitCode", &c.to_string()),
            None => push_kv_raw(&mut j, "lastExitCode", "null"),
        }
        j.push(',');
        match &st.last_error {
            Some(err) => push_kv_str(&mut j, "lastError", err),
            None => push_kv_raw(&mut j, "lastError", "null"),
        }
        j.push(',');
        push_kv_str(&mut j, "updateStatus", &st.update_status);
        j.push(',');
        push_kv_str(&mut j, "latestTag", &st.latest_tag);
        j.push(',');
        push_kv_str(&mut j, "latestUrl", &st.latest_url);
        j.push(',');
        push_kv_str(&mut j, "updateMessage", &st.update_message);
        j.push('}');
        j
    }

    pub fn set_profile(&self, profile: &str) {
        let normalized = if profile == "series_s" {
            "series_s"
        } else {
            "series_x"
        };
        {
            let mut st = self.inner.lock().unwrap();
            st.profile = normalized.to_owned();
            st.last_error = None;
        }
        write_launcher_prefs(&self.root, normalized);
    }

    pub fn browse_game_exe(&self, hwnd: HWND) -> bool {
        let (_, cur_exe) = read_config_bat(&self.root);
        let mut buf = [0u16; 1024];
        if !cur_exe.is_empty() {
            let w: Vec<u16> = cur_exe.encode_utf16().take(buf.len() - 1).collect();
            buf[..w.len()].copy_from_slice(&w);
        }
        let filter = to_wide("Executables (*.exe)\0*.exe\0All Files (*.*)\0*.*\0");
        let title = to_wide("kaixabank — Select game executable (.exe)");

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            return false;
        }
        let chosen = unsafe { from_wide_ptr(buf.as_mut_ptr()) };
        if chosen.is_empty() {
            return false;
        }
        let p = Path::new(&chosen);
        if p.is_file() {
            write_config_bat(&self.root, p);
            let mut st = self.inner.lock().unwrap();
            st.last_error = None;
            return true;
        }
        false
    }

    pub fn launch(&self, hwnd: HWND, requested_profile: &str) {
        self.set_profile(requested_profile);

        {
            let mut st = self.inner.lock().unwrap();
            if st.running {
                return;
            }
            st.last_error = None;
            st.last_exit_code = None;
        }

        let exe_path = self.root.join("kaixabank.exe");
        if !exe_path.is_file() {
            let mut st = self.inner.lock().unwrap();
            st.last_error = Some("kaixabank.exe not found next to the launcher.".to_owned());
            return;
        }

        let (_, game_exe) = read_config_bat(&self.root);
        if game_exe.is_empty() || !Path::new(&game_exe).is_file() {
            let mut st = self.inner.lock().unwrap();
            st.last_error =
                Some("Select a valid game executable (.exe) before launching.".to_owned());
            return;
        }

        let profile = if requested_profile == "series_s" {
            "series_s".to_owned()
        } else {
            "series_x".to_owned()
        };

        let preset_rel = if profile == "series_s" {
            "presets\\2_Xbox_Series_S.bat"
        } else {
            "presets\\1_Xbox_Series_X.bat"
        };
        let preset_path = self.root.join(preset_rel);
        if !preset_path.is_file() {
            let mut st = self.inner.lock().unwrap();
            st.last_error = Some(format!("Missing preset file: {preset_rel}"));
            return;
        }

        // Launch the selected official .bat preset in its own console window so Ctrl+C
        // and session auto-warm/log-export remain 100% compatible with the CLI backend.
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/c", &preset_path.to_string_lossy()])
            .current_dir(&self.root)
            .creation_flags(CREATE_NEW_CONSOLE);

        match cmd.spawn() {
            Ok(child) => {
                {
                    let mut st = self.inner.lock().unwrap();
                    st.running = true;
                    st.running_profile = profile;
                    st.started_at = Some(Instant::now());
                }
                let state = self.clone();
                let hwnd_val = hwnd as usize;
                std::thread::spawn(move || {
                    monitor_child(state, hwnd_val, child);
                });
            }
            Err(e) => {
                let mut st = self.inner.lock().unwrap();
                st.last_error = Some(format!("Failed to start preset: {e}"));
            }
        }
    }

    pub fn stop_running(&self) {
        // Signal clean shutdown event (`Local\KAIXABANK_STOP_<pid>`) for active kaixabank.exe.
        for pid in find_pids_by_name("kaixabank.exe") {
            let name = to_wide(&format!("Local\\KAIXABANK_STOP_{pid}"));
            unsafe {
                let ev = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
                if !ev.is_null() {
                    let _ = SetEvent(ev);
                    CloseHandle(ev);
                }
            }
        }
    }

    pub fn open_logs(&self) {
        let logs_dir = self.root.join("logs");
        let _ = std::fs::create_dir_all(&logs_dir);
        let last_log = logs_dir.join("last_run.log");
        if last_log.is_file() {
            let arg = format!("/select,\"{}\"", last_log.to_string_lossy());
            let _ = Command::new("explorer.exe").arg(arg).spawn();
        } else {
            shell_open(&logs_dir.to_string_lossy());
        }
    }

    pub fn check_updates_async(&self, hwnd: HWND) {
        {
            let mut st = self.inner.lock().unwrap();
            if st.update_status == "checking" {
                return;
            }
            st.update_status = "checking".to_owned();
            st.update_message = "Checking GitHub Releases...".to_owned();
        }
        let state = self.clone();
        let hwnd_val = hwnd as usize;
        std::thread::spawn(move || {
            let res = fetch_latest_release();
            {
                let mut st = state.inner.lock().unwrap();
                match res {
                    Ok((tag, url)) => {
                        st.latest_tag = tag.clone();
                        st.latest_url = url;
                        if is_newer_tag(&tag, meta::VERSION) {
                            st.update_status = "available".to_owned();
                            st.update_message = format!("Update available: {tag}");
                        } else {
                            st.update_status = "up_to_date".to_owned();
                            st.update_message = format!("Up to date ({})", meta::VERSION);
                        }
                    }
                    Err(err) => {
                        st.update_status = "error".to_owned();
                        st.update_message = err;
                    }
                }
            }
            unsafe {
                PostMessageW(hwnd_val as HWND, WM_APP_REFRESH, 0, 0);
            }
        });
    }
}

fn monitor_child(state: AppState, hwnd_val: usize, mut child: Child) {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut st = state.inner.lock().unwrap();
                st.running = false;
                st.started_at = None;
                st.last_exit_code = status.code();
                break;
            }
            Ok(None) => {
                unsafe {
                    PostMessageW(hwnd_val as HWND, WM_APP_REFRESH, 0, 0);
                }
                std::thread::sleep(Duration::from_millis(800));
            }
            Err(e) => {
                let mut st = state.inner.lock().unwrap();
                st.running = false;
                st.started_at = None;
                st.last_error = Some(format!("Process wait error: {e}"));
                break;
            }
        }
    }
    unsafe {
        PostMessageW(hwnd_val as HWND, WM_APP_REFRESH, 0, 0);
    }
}

pub fn resolve_root_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    if exe_dir.join("presets").is_dir() || exe_dir.join("kaixabank.exe").is_file() {
        return exe_dir;
    }
    // Walk up (helpful when running directly from `launcher/app/target/release`).
    let mut cur = exe_dir.as_path();
    for _ in 0..5 {
        if cur.join("presets").is_dir() {
            return cur.to_path_buf();
        }
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
    }
    exe_dir
}

pub fn shell_open(target: &str) {
    let op = to_wide("open");
    let file = to_wide(target);
    unsafe {
        ShellExecuteW(
            null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

fn dir_stats(dir: &Path) -> (u64, f64) {
    if !dir.is_dir() {
        return (0, 0.0);
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(d) {
            for entry in rd.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_dir() {
                        stack.push(entry.path());
                    } else if meta.is_file() {
                        files += 1;
                        bytes += meta.len();
                    }
                }
            }
        }
    }
    (files, bytes as f64 / (1024.0 * 1024.0))
}

fn read_config_bat(root: &Path) -> (String, String) {
    let cfg = root.join("config.bat");
    let Ok(text) = std::fs::read_to_string(cfg) else {
        return (String::new(), String::new());
    };
    let mut game_dir = String::new();
    let mut game_exe = String::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("set \"GAME_DIR=") {
            if let Some(val) = rest.strip_suffix('"') {
                game_dir = val.to_owned();
            }
        } else if let Some(rest) = t.strip_prefix("set \"GAME_EXE=")
            && let Some(val) = rest.strip_suffix('"')
        {
            game_exe = val.to_owned();
        }
    }
    if !game_dir.is_empty() && game_exe.contains("%GAME_DIR%") {
        game_exe = game_exe.replace("%GAME_DIR%", &game_dir);
    }
    (game_dir, game_exe)
}

fn write_config_bat(root: &Path, exe_path: &Path) {
    let dir = exe_path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = exe_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let content = format!(
        "@echo off\r\n\
         REM kaixabank - game path\r\n\
         set \"GAME_DIR={dir}\"\r\n\
         set \"GAME_EXE=%GAME_DIR%\\{name}\"\r\n"
    );
    let _ = std::fs::write(root.join("config.bat"), content.as_bytes());
}

fn read_selected_profile(root: &Path) -> String {
    let prefs = root.join("launcher_prefs.bat");
    if let Ok(text) = std::fs::read_to_string(prefs) {
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("set \"KAIXABANK_PROFILE=")
                && let Some(val) = rest.strip_suffix('"')
                && val.trim() == "series_s"
            {
                return "series_s".to_owned();
            }
        }
    }
    "series_x".to_owned()
}

fn write_launcher_prefs(root: &Path, profile: &str) {
    let prefs_path = root.join("launcher_prefs.bat");
    let mut lines: Vec<String> = if let Ok(text) = std::fs::read_to_string(&prefs_path) {
        text.lines()
            .filter(|l| !l.trim().starts_with("set \"KAIXABANK_PROFILE="))
            .map(|l| l.to_owned())
            .collect()
    } else {
        vec![
            "set \"KAIXABANK_FSR_ML=1\"".to_owned(),
            "set \"KAIXABANK_SHARPNESS=0.50\"".to_owned(),
            "set \"KAIXABANK_FG=1\"".to_owned(),
            "set \"KAIXABANK_VSYNC=0\"".to_owned(),
        ]
    };
    lines.insert(0, format!("set \"KAIXABANK_PROFILE={profile}\""));
    let body = lines.join("\r\n") + "\r\n";
    let _ = std::fs::write(prefs_path, body.as_bytes());
}

fn detect_hardware() -> (String, String, f64) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    let cpu_raw = query_reg_sz(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .unwrap_or_else(|| "x86-64 CPU".to_owned());
    let cpu = if threads > 0 {
        format!("{} ({threads}T)", cpu_raw.trim())
    } else {
        cpu_raw.trim().to_owned()
    };

    let mut gpu = "AMD Radeon GPU".to_owned();
    for i in 0..8 {
        let sub = format!(
            r"SYSTEM\ControlSet001\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{i:04}"
        );
        if let Some(desc) = query_reg_sz(HKEY_LOCAL_MACHINE, &sub, "DriverDesc") {
            let d = desc.trim();
            if d.contains("AMD") || d.contains("Radeon") {
                gpu = d.to_owned();
                break;
            }
            if gpu == "AMD Radeon GPU" && !d.is_empty() {
                gpu = d.to_owned();
            }
        }
    }

    let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ram_gb = if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
        mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0)
    } else {
        0.0
    };

    (cpu, gpu, ram_gb)
}

fn query_reg_sz(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let sub_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut kind: u32 = 0;
        let mut bytes: u32 = 0;
        if RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            null_mut(),
            &mut kind,
            null_mut(),
            &mut bytes,
        ) != 0
            || kind != REG_SZ
            || bytes < 2
        {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        );
        RegCloseKey(hkey);
        if rc != 0 {
            return None;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        Some(String::from_utf16_lossy(&buf))
    }
}

fn find_pids_by_name(target: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return pids;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let end = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..end]);
                if name.eq_ignore_ascii_case(target) {
                    pids.push(pe.th32ProcessID);
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    pids
}

fn fetch_latest_release() -> Result<(String, String), String> {
    let ua = to_wide("kaixabank-launcher/0.30");
    let host = to_wide("api.github.com");
    let verb = to_wide("GET");
    let path = to_wide("/repos/kaix777/kaixabank/releases/latest");
    let headers = to_wide("Accept: application/vnd.github+json\r\n");

    unsafe {
        let session = WinHttpOpen(ua.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0);
        if session.is_null() {
            return Err("WinHttpOpen failed".to_owned());
        }
        let conn = WinHttpConnect(session, host.as_ptr(), 443, 0);
        if conn.is_null() {
            WinHttpCloseHandle(session);
            return Err("Unable to connect to GitHub".to_owned());
        }
        let req = WinHttpOpenRequest(
            conn,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null_mut(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".to_owned());
        }
        let sent: BOOL = WinHttpSendRequest(
            req,
            headers.as_ptr(),
            u32::MAX,
            null_mut(),
            0,
            0,
            0,
        );
        if sent == 0 || WinHttpReceiveResponse(req, null_mut()) == 0 {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("Offline or GitHub unreachable".to_owned());
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status_code as *mut u32 as *mut c_void,
            &mut status_len,
            null_mut(),
        );

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(
                req,
                chunk.as_mut_ptr() as *mut c_void,
                avail,
                &mut read,
            ) == 0
                || read == 0
            {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > 256 * 1024 {
                break;
            }
        }
        WinHttpCloseHandle(req);
        WinHttpCloseHandle(conn);
        WinHttpCloseHandle(session);

        if status_code != 200 {
            return Err(format!("GitHub HTTP {status_code}"));
        }
        let text = String::from_utf8_lossy(&body);
        let tag = extract_json_str(&text, "tag_name")
            .ok_or_else(|| "Missing tag_name in GitHub response".to_owned())?;
        let url = extract_json_str(&text, "html_url")
            .unwrap_or_else(|| "https://github.com/kaix777/kaixabank/releases".to_owned());
        Ok((tag, url))
    }
}

fn extract_json_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let idx = json.find(&needle)?;
    let rest = json[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for ch in rest.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn is_newer_tag(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim_start_matches(['v', 'V'])
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect()
    };
    let a = parse(latest);
    let b = parse(current);
    !a.is_empty() && !b.is_empty() && a > b
}

fn push_kv_str(out: &mut String, key: &str, val: &str) {
    out.push('"');
    out.push_str(key);
    out.push_str("\":\"");
    for ch in val.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_kv_bool(out: &mut String, key: &str, val: bool) {
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    out.push_str(if val { "true" } else { "false" });
}

fn push_kv_raw(out: &mut String, key: &str, val: &str) {
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    out.push_str(val);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_string_extracts_github_fields() {
        let sample = r#"{"tag_name": "v0.31", "html_url": "https://github.com/kaix777/kaixabank/releases/tag/v0.31"}"#;
        assert_eq!(extract_json_str(sample, "tag_name").as_deref(), Some("v0.31"));
        assert_eq!(
            extract_json_str(sample, "html_url").as_deref(),
            Some("https://github.com/kaix777/kaixabank/releases/tag/v0.31")
        );
    }

    #[test]
    fn semver_tag_comparison_detects_newer_releases() {
        assert!(is_newer_tag("v1.1", "v1.0"));
        assert!(is_newer_tag("v1.0.1", "v1.0"));
        assert!(!is_newer_tag("v1.0", "v1.0"));
        assert!(!is_newer_tag("v0.30", "v1.0"));
    }

    #[test]
    fn config_and_prefs_round_trip_without_bom() {
        let dir = std::env::temp_dir().join(format!("kaixabank_launcher_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let fake_exe = dir.join("title.exe");
        std::fs::write(&fake_exe, b"").unwrap();
        write_config_bat(&dir, &fake_exe);
        let (gd, ge) = read_config_bat(&dir);
        assert_eq!(gd, dir.to_string_lossy());
        assert_eq!(ge, fake_exe.to_string_lossy());

        write_launcher_prefs(&dir, "series_s");
        assert_eq!(read_selected_profile(&dir), "series_s");
        write_launcher_prefs(&dir, "series_x");
        assert_eq!(read_selected_profile(&dir), "series_x");

        let raw = std::fs::read(dir.join("config.bat")).unwrap();
        assert!(!raw.starts_with(&[0xEF, 0xBB, 0xBF]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
