//! Paths, packaged vs. build-tree discovery, TitleId parsing, Windows folder picker, and process checks.

use std::path::{Path, PathBuf};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const RUNTIME_EXE: &str = "kaixabank.exe";
pub const DEFAULT_TITLE_ID: &str = "7952987A";

#[derive(Clone, Debug)]
pub struct Root {
    pub dir: PathBuf,
    pub bin_dir: PathBuf,
    pub runtime_exe: Option<PathBuf>,
    pub home_dir: PathBuf,
    pub shader_replace_dir: Option<PathBuf>,
    pub bindings_template: Option<PathBuf>,
    #[allow(dead_code)]
    pub packaged: bool,
    pub version: String,
}

impl Root {
    pub fn discover() -> Self {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        Self::at(&dir)
    }

    pub fn at(dir: &Path) -> Self {
        let packaged_bin = dir.join("bin");
        let packaged_exe = packaged_bin.join(RUNTIME_EXE);
        let beside_exe = dir.join(RUNTIME_EXE);

        let (bin_dir, runtime_exe, home_dir, shader_replace_dir, bindings_template, packaged) =
            if packaged_exe.is_file() {
                let sr = packaged_bin.join("shader-replace");
                let bnd = packaged_bin.join("bindings.ini");
                (
                    packaged_bin,
                    Some(packaged_exe),
                    dir.to_path_buf(),
                    sr.is_dir().then_some(sr),
                    bnd.is_file().then_some(bnd),
                    true,
                )
            } else if beside_exe.is_file() {
                // Development build layout: target/release/Kaixabank Launcher.exe beside kaixabank.exe
                let target_dir = dir.parent().unwrap_or(dir);
                let repo_root = target_dir.parent().unwrap_or(target_dir);
                let sr = target_dir.join("shader-replace");
                let bnd = [dir.join("bindings.ini"), repo_root.join("bindings.ini")]
                    .into_iter()
                    .find(|p| p.is_file());
                (
                    dir.to_path_buf(),
                    Some(beside_exe),
                    target_dir.join("play"),
                    sr.is_dir().then_some(sr),
                    bnd,
                    false,
                )
            } else {
                // Fallback when running via `cargo run` from repo root
                let repo_root = find_repo_root(dir).unwrap_or_else(|| dir.to_path_buf());
                let release_exe = repo_root.join("target").join("release").join(RUNTIME_EXE);
                let sr = repo_root.join("target").join("shader-replace");
                let bnd = repo_root.join("bindings.ini");
                (
                    repo_root.join("target").join("release"),
                    release_exe.is_file().then_some(release_exe),
                    repo_root.join("target").join("play"),
                    sr.is_dir().then_some(sr),
                    bnd.is_file().then_some(bnd),
                    false,
                )
            };

        let version = [
            dir.join("VERSION"),
            dir.join("..").join("VERSION"),
            dir.join("..").join("..").join("VERSION"),
            dir.join("..").join("..").join("..").join("VERSION"),
        ]
        .into_iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.lines().next().map(|l| l.trim_start_matches('\u{feff}').trim().to_owned()))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());

        Self {
            dir: dir.to_path_buf(),
            bin_dir,
            runtime_exe,
            home_dir,
            shader_replace_dir,
            bindings_template,
            packaged,
            version,
        }
    }

    pub fn ini_path(&self) -> PathBuf {
        self.dir.join("launcher.ini")
    }

    pub fn cache_dir(&self) -> PathBuf {
        if is_inside_repo(&self.home_dir)
            && let Some(local) = default_local_appdata()
        {
            return local.join("cache");
        }
        self.home_dir.join("cache")
    }

    pub fn data_dir(&self) -> PathBuf {
        if is_inside_repo(&self.home_dir)
            && let Some(local) = default_local_appdata()
        {
            return local.join("data");
        }
        self.home_dir.join("data")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.home_dir.join("logs")
    }

    pub fn mods_dir(&self) -> PathBuf {
        self.home_dir.join("mods")
    }

    pub fn bindings_file(&self) -> PathBuf {
        self.data_dir().join("bindings.ini")
    }

    pub fn runtime_available(&self) -> bool {
        self.runtime_exe.as_ref().is_some_and(|p| p.is_file())
    }
}

fn default_local_appdata() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("kaixabank"))
}

pub fn is_inside_repo(dir: &Path) -> bool {
    let resolved = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    resolved.ancestors().any(|a| a.join(".larp-root").is_file())
}

fn find_repo_root(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(".larp-root").is_file() || dir.join("Cargo.toml").is_file() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameExeStatus {
    Ready,
    Empty,
    MissingFolder,
    MissingExe,
}

pub fn check_game_dir(dir: &str) -> GameExeStatus {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return GameExeStatus::Empty;
    }
    let path = Path::new(trimmed);
    if !path.is_dir() {
        return GameExeStatus::MissingFolder;
    }
    if path.join(GAME_EXE).is_file() {
        GameExeStatus::Ready
    } else {
        GameExeStatus::MissingExe
    }
}

pub fn read_title_id(game_dir: &str) -> String {
    let trimmed = game_dir.trim();
    if trimmed.is_empty() {
        return DEFAULT_TITLE_ID.to_owned();
    }
    let manifest = Path::new(trimmed).join("MicrosoftGame.config");
    let Ok(xml) = std::fs::read_to_string(manifest) else {
        return DEFAULT_TITLE_ID.to_owned();
    };
    parse_title_id_xml(&xml).unwrap_or_else(|| DEFAULT_TITLE_ID.to_owned())
}

pub fn parse_title_id_xml(xml: &str) -> Option<String> {
    let start_tag = "<TitleId>";
    let end_tag = "</TitleId>";
    let start = xml.find(start_tag)? + start_tag.len();
    let end = xml[start..].find(end_tag)?;
    let raw = xml[start..start + end].trim();
    let clean = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")).unwrap_or(raw);
    let val = u32::from_str_radix(clean, 16).ok()?;
    Some(format!("{val:08X}"))
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_path(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn folder_size_bytes(dir: &Path) -> u64 {
    fn walk(path: &Path, total: &mut u64) {
        let Ok(rd) = std::fs::read_dir(path) else { return };
        for entry in rd.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_file() {
                *total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                walk(&entry.path(), total);
            }
        }
    }
    if !dir.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    walk(dir, &mut total);
    total
}

pub fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes as f64 >= GIB {
        format!("{:.2} GB", bytes as f64 / GIB)
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn find_runtime_pid() -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };

    // SAFETY: snapshot handle closed below; PROCESSENTRY32W size initialized.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found_pid = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case(RUNTIME_EXE) || name.eq_ignore_ascii_case(GAME_EXE) {
                    if name.eq_ignore_ascii_case(RUNTIME_EXE) {
                        found_pid = Some(entry.th32ProcessID);
                        break;
                    }
                    found_pid.get_or_insert(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found_pid
    }
}

pub fn is_runtime_running() -> bool {
    find_runtime_pid().is_some()
}

pub fn open_in_explorer(path: &Path) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let _ = std::fs::create_dir_all(path);
    let op = wide("open");
    let target = wide_path(path);
    // SAFETY: NUL-terminated wide strings for ShellExecuteW.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let op = wide("open");
    let target = wide(url);
    // SAFETY: NUL-terminated wide strings for ShellExecuteW.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn pick_folder(title: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW};

    let title_w = wide(title);
    let mut bi = BROWSEINFOW {
        lpszTitle: title_w.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    // SAFETY: SHBrowseForFolderW returns a PIDL freed via CoTaskMemFree.
    unsafe {
        let pidl = SHBrowseForFolderW(&mut bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0;
        CoTaskMemFree(pidl.cast());
        if !ok {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_title_id_from_manifest() {
        let xml = r#"<Game configVersion="1"><Identity Name="Test"/><TitleId>7952987a</TitleId></Game>"#;
        assert_eq!(parse_title_id_xml(xml).as_deref(), Some("7952987A"));
    }

    #[test]
    fn formats_human_sizes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(10 * 1024 * 1024), "10.0 MB");
    }
}
