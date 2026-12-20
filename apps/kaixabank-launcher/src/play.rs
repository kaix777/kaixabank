//! Launching `kaixabank.exe`, environment mapping (A/B switches, upscalers, budgets),
//! cache clearing, shader precompilation, and 1-click diagnostics export.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use anyhow::{Context, Result, bail};

use crate::config::{AbTriState, AllocatorMode, LauncherConfig, WarmManifestMode, settings_ini_path, sync_to_settings_ini};
use crate::deps::SdkSnapshot;
use crate::net;
use crate::paths::{GAME_EXE, GameExeStatus, Root, check_game_dir, read_title_id};

#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub exe: PathBuf,
    pub cwd: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub fn build_launch_plan(
    root: &Root,
    cfg: &LauncherConfig,
    sdks: &SdkSnapshot,
) -> Result<LaunchPlan> {
    let exe = root
        .runtime_exe
        .clone()
        .context("kaixabank.exe not found in bin\\")?;
    if check_game_dir(&cfg.game_dir) != GameExeStatus::Ready {
        bail!("Select a valid game folder containing {GAME_EXE}.");
    }

    sync_to_settings_ini(cfg, root)?;
    cfg.save(&root.ini_path())?;

    let game_exe = PathBuf::from(cfg.game_dir.trim()).join(GAME_EXE);
    let cache_dir = root.cache_dir();
    let data_dir = root.data_dir();
    let logs_dir = root.logs_dir();
    std::fs::create_dir_all(&cache_dir)?;
    std::fs::create_dir_all(&data_dir)?;
    std::fs::create_dir_all(&logs_dir)?;

    let mut env = vec![
        ("LARP_GAME_DIR".to_owned(), cfg.game_dir.trim().to_owned()),
        ("LARP_CACHE_DIR".to_owned(), cache_dir.display().to_string()),
        ("LARP_DATA_DIR".to_owned(), data_dir.display().to_string()),
        (
            "LARP_LOG_FILE".to_owned(),
            logs_dir.join("kaixabank.log").display().to_string(),
        ),
    ];

    if sdks.has_sdl3() {
        env.push(("LARP_SDL_PATH".to_owned(), root.bin_dir.display().to_string()));
    }
    if cfg.shader_replace
        && let Some(sr) = &root.shader_replace_dir
        && sr.is_dir()
    {
        env.push(("LARP_SHADER_REPLACE".to_owned(), sr.display().to_string()));
    }
    if sdks.has_fsr() {
        env.push(("LARP_FSR_PATH".to_owned(), root.bin_dir.display().to_string()));
    }
    if sdks.has_dlss() {
        env.push(("LARP_DLSS_PATH".to_owned(), root.bin_dir.display().to_string()));
    }
    if sdks.has_streamline() {
        env.push((
            "LARP_STREAMLINE_DIR".to_owned(),
            root.bin_dir.join("streamline").display().to_string(),
        ));
    }

    if !cfg.resolution.eq_ignore_ascii_case("default")
        && !cfg.resolution.eq_ignore_ascii_case("auto")
        && !cfg.resolution.trim().is_empty()
    {
        env.push(("LARP_RESOLUTION".to_owned(), cfg.resolution.trim().to_owned()));
        if cfg.real_native_output {
            env.push(("LARP_DISPLAY_SIZE".to_owned(), cfg.resolution.trim().to_owned()));
        }
    } else if cfg.resolution.eq_ignore_ascii_case("auto") {
        let hw = crate::system::Hardware::probe();
        if hw.primary_w >= 640 && hw.primary_h >= 480 {
            let native = format!("{}x{}", hw.primary_w, hw.primary_h);
            env.push(("LARP_RESOLUTION".to_owned(), native.clone()));
            if cfg.real_native_output {
                env.push(("LARP_DISPLAY_SIZE".to_owned(), native));
            }
        }
    }
    env.push((
        "LARP_DISPLAY_MODE".to_owned(),
        if cfg.window_mode == "borderless" {
            "borderless"
        } else {
            "windowed"
        }
        .to_owned(),
    ));
    if cfg.fps_limit_enabled && !matches!(cfg.frame_rate, 30 | 40 | 60 | 120) {
        env.push(("LARP_FRAME_RATE".to_owned(), cfg.frame_rate.to_string()));
    }
    if !cfg.fsr_version.eq_ignore_ascii_case("auto") {
        env.push(("LARP_FSR_VERSION".to_owned(), cfg.fsr_version.clone()));
    }
    if !cfg.fsr_fg_version.eq_ignore_ascii_case("auto") {
        env.push(("LARP_FSR_FG_VERSION".to_owned(), cfg.fsr_fg_version.clone()));
    }
    if !cfg.upscaler_sharpener.eq_ignore_ascii_case("rcas") {
        env.push(("LARP_SHARPENER".to_owned(), cfg.upscaler_sharpener.clone()));
    }
    if cfg.draw_scale != "100%" && !cfg.draw_scale.trim().is_empty() {
        env.push(("LARP_DRAW_SCALE".to_owned(), cfg.draw_scale.trim().to_owned()));
    }
    if cfg.crowd_density != "100%" && !cfg.crowd_density.trim().is_empty() {
        env.push(("LARP_CROWD_DENSITY".to_owned(), cfg.crowd_density.trim().to_owned()));
    }
    if cfg.traffic_density != "100%" && !cfg.traffic_density.trim().is_empty() {
        env.push(("LARP_TRAFFIC_DENSITY".to_owned(), cfg.traffic_density.trim().to_owned()));
    }
    env.push((
        "LARP_FG_PACE_MADE".to_owned(),
        if cfg.even_frame_pacing { "1" } else { "0" }.to_owned(),
    ));
    if cfg.perf_overlay {
        env.push(("LARP_PERF_OVERLAY".to_owned(), "1".to_owned()));
    }

    // Input & audio
    if cfg.mnk_enabled {
        env.push(("LARP_KEYBOARD".to_owned(), "1".to_owned()));
        let bnd = root.bindings_file();
        if bnd.is_file() {
            env.push(("LARP_MNK_BINDINGS".to_owned(), bnd.display().to_string()));
        }
    } else {
        env.push(("LARP_KEYBOARD".to_owned(), "0".to_owned()));
    }
    if !cfg.dsp_gain.trim().is_empty() && cfg.dsp_gain.trim() != "1.0" {
        env.push(("LARP_DSP_GAIN".to_owned(), cfg.dsp_gain.trim().to_owned()));
    }
    env.push((
        "LARP_DSP_CONVOLVE".to_owned(),
        if cfg.dsp_convolve { "1" } else { "0" }.to_owned(),
    ));

    // Required Advanced A/B switches
    match cfg.defer_lists {
        AbTriState::Auto => {}
        AbTriState::On => env.push(("LARP_DEFER_LISTS".to_owned(), "1".to_owned())),
        AbTriState::Off => env.push(("LARP_DEFER_LISTS".to_owned(), "0".to_owned())),
    }
    env.push((
        "LARP_SUBMIT_AHEAD".to_owned(),
        if cfg.submit_ahead { "1" } else { "0" }.to_owned(),
    ));
    env.push((
        "LARP_ALLOCATOR".to_owned(),
        match cfg.allocator {
            AllocatorMode::System => "system",
            AllocatorMode::Mimalloc => "mimalloc",
        }
        .to_owned(),
    ));
    env.push((
        "LARP_WARM_MANIFEST".to_owned(),
        match cfg.warm_manifest {
            WarmManifestMode::On => "1",
            WarmManifestMode::Off => "0",
            WarmManifestMode::Verify => "verify",
        }
        .to_owned(),
    ));

    if !cfg.subrender_workers.eq_ignore_ascii_case("auto")
        && cfg.subrender_workers.trim().parse::<u32>().is_ok()
    {
        env.push((
            "LARP_SUBRENDER_WORKERS".to_owned(),
            cfg.subrender_workers.trim().to_owned(),
        ));
    }
    match cfg.pipeline_wait {
        AbTriState::Auto => {}
        AbTriState::On => env.push(("LARP_PIPELINE_WAIT".to_owned(), "1".to_owned())),
        AbTriState::Off => env.push(("LARP_PIPELINE_WAIT".to_owned(), "0".to_owned())),
    }
    match cfg.prewarm_all {
        AbTriState::Auto => {}
        AbTriState::On => env.push(("LARP_PREWARM_ALL".to_owned(), "1".to_owned())),
        AbTriState::Off => env.push(("LARP_PREWARM_ALL".to_owned(), "0".to_owned())),
    }
    if cfg.cut_pso_preload {
        env.push(("LARP_CUT_PSO_PRELOAD".to_owned(), "1".to_owned()));
    }
    if cfg.warm_siblings {
        env.push(("LARP_WARM_SIBLINGS".to_owned(), "1".to_owned()));
    }
    match cfg.async_compute {
        AbTriState::Auto => {}
        AbTriState::On => env.push(("LARP_ASYNC_COMPUTE".to_owned(), "1".to_owned())),
        AbTriState::Off => env.push(("LARP_ASYNC_COMPUTE".to_owned(), "0".to_owned())),
    }

    for line in cfg.custom_env.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with([';', '#']) {
            continue;
        }
        if let Some((k, v)) = t.split_once('=')
            && !k.trim().is_empty()
        {
            env.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }

    let mut args = vec![
        "run".to_owned(),
        "--console".to_owned(),
        cfg.console.clone(),
    ];
    if !cfg.stream_budget_mb.eq_ignore_ascii_case("auto")
        && let Ok(mb) = cfg.stream_budget_mb.trim().parse::<u64>()
        && mb > 0
    {
        args.push("--stream-budget".to_owned());
        args.push(mb.to_string());
    }
    if !cfg.card_budget_mb.eq_ignore_ascii_case("auto")
        && let Ok(mb) = cfg.card_budget_mb.trim().parse::<u64>()
        && mb > 0
    {
        args.push("--card-budget".to_owned());
        args.push(mb.to_string());
    }
    args.push("--execute".to_owned());
    args.push(game_exe.display().to_string());

    let cwd = if root.bin_dir.is_dir() {
        root.bin_dir.clone()
    } else if let Some(parent) = exe.parent() {
        parent.to_path_buf()
    } else {
        root.home_dir.clone()
    };

    Ok(LaunchPlan {
        exe,
        cwd,
        args,
        env,
    })
}

pub fn spawn_game(plan: &LaunchPlan, logs_dir: &Path) -> Result<(Child, PathBuf)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    std::fs::create_dir_all(logs_dir).with_context(|| format!("creating {}", logs_dir.display()))?;
    let log_path = logs_dir.join("last_run.log");
    let stdout_file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)
        .with_context(|| format!("opening {}", log_path.display()))?;
    let stderr_file = stdout_file
        .try_clone()
        .with_context(|| format!("duplicating handle for {}", log_path.display()))?;

    let mut cmd = Command::new(&plan.exe);
    cmd.current_dir(&plan.cwd)
        .args(&plan.args)
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file))
        .creation_flags(CREATE_NO_WINDOW);
    for (k, v) in &plan.env {
        cmd.env(k, v);
    }
    let child = cmd
        .spawn()
        .with_context(|| format!("starting {}", plan.exe.display()))?;
    Ok((child, log_path))
}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                for ch in chars.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' || (!c.is_control() || c == '\n' || c == '\t') {
            if c != '\r' {
                out.push(c);
            }
        }
    }
    out
}

pub fn read_last_error_lines(log_path: &Path, max_lines: usize) -> String {
    let Ok(text) = std::fs::read_to_string(log_path) else {
        return String::new();
    };
    let clean = strip_ansi(&text);
    let lines: Vec<&str> = clean
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join(" | ")
}

pub fn stop_running_instance(tracked_pid: Option<u32>) -> Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};

    let pid = tracked_pid
        .or_else(crate::paths::find_runtime_pid)
        .context("No active kaixabank.exe process found.")?;
    let event_name = format!("Local\\KAIXABANK_STOP_{pid}");
    let wide = crate::paths::wide(&event_name);
    // SAFETY: NUL-terminated UTF-16 event name; handle closed cleanly after SetEvent.
    let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr()) };
    if handle.is_null() {
        bail!(
            "Could not open stop event {event_name} ({}).",
            std::io::Error::last_os_error()
        );
    }
    // SAFETY: valid event handle with EVENT_MODIFY_STATE access.
    let ok = unsafe { SetEvent(handle) } != 0;
    // SAFETY: close opened event handle once.
    unsafe { CloseHandle(handle) };
    if !ok {
        bail!(
            "SetEvent failed for {event_name} ({}).",
            std::io::Error::last_os_error()
        );
    }
    Ok(())
}

pub fn terminate_process_by_pid(pid: u32) -> Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    // SAFETY: PID comes from a spawned child process tracked by this launcher; handle closed before return.
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        let err = std::io::Error::last_os_error();
        // `ERROR_INVALID_PARAMETER` (87) means the PID is already gone.
        if err.raw_os_error() == Some(87) {
            return Ok(());
        }
        bail!("OpenProcess({pid}) failed: {err}");
    }
    // SAFETY: valid process handle with PROCESS_TERMINATE | PROCESS_SYNCHRONIZE.
    let already_exited = unsafe { WaitForSingleObject(handle, 0) } == WAIT_OBJECT_0;
    let ok = if already_exited {
        true
    } else if unsafe { TerminateProcess(handle, 1) } != 0 {
        unsafe { WaitForSingleObject(handle, 1500) };
        true
    } else {
        unsafe { WaitForSingleObject(handle, 200) == WAIT_OBJECT_0 }
    };
    let err = std::io::Error::last_os_error();
    // SAFETY: close opened process handle once.
    unsafe { CloseHandle(handle) };
    if !ok {
        bail!("TerminateProcess({pid}) failed: {err}");
    }
    Ok(())
}

/// Shared cancellation handle and live PID for background `translate --pipelines` runs.
#[derive(Default)]
pub struct PrecompileControl {
    pid: AtomicU32,
    canceled: AtomicBool,
}

impl PrecompileControl {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code)]
    pub fn pid(&self) -> u32 {
        self.pid.load(Ordering::Acquire)
    }

    pub fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::Acquire)
    }

    pub fn cancel(&self) -> Result<bool> {
        self.canceled.store(true, Ordering::Release);
        let pid = self.pid.swap(0, Ordering::AcqRel);
        if pid == 0 {
            return Ok(false);
        }
        terminate_process_by_pid(pid)?;
        Ok(true)
    }
}

struct PidGuard<'a>(&'a AtomicU32);

impl Drop for PidGuard<'_> {
    fn drop(&mut self) {
        self.0.store(0, Ordering::Release);
    }
}

pub fn precompile_shaders_streaming(
    root: &Root,
    cfg: &LauncherConfig,
    control: &PrecompileControl,
    mut on_line: impl FnMut(String),
) -> Result<String> {
    use std::io::{BufRead, BufReader};
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if control.is_canceled() {
        return Ok("Shader precompilation stopped.".to_owned());
    }
    let exe = root
        .runtime_exe
        .as_ref()
        .context("kaixabank.exe not found")?;
    if check_game_dir(&cfg.game_dir) != GameExeStatus::Ready {
        bail!("Select a valid game folder first.");
    }
    let cache_dir = root.cache_dir();
    let data_dir = root.data_dir();
    std::fs::create_dir_all(&cache_dir)?;
    std::fs::create_dir_all(&data_dir)?;

    let mut cmd = Command::new(exe);
    cmd.current_dir(if root.bin_dir.is_dir() { &root.bin_dir } else { &root.home_dir })
        .arg("translate")
        .arg("--pipelines")
        .arg(cfg.game_dir.trim())
        .env("LARP_GAME_DIR", cfg.game_dir.trim())
        .env("LARP_CACHE_DIR", &cache_dir)
        .env("LARP_DATA_DIR", &data_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    if cfg.shader_replace
        && let Some(sr) = &root.shader_replace_dir
        && sr.is_dir()
    {
        cmd.env("LARP_SHADER_REPLACE", sr);
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("running {}", exe.display()))?;
    control.pid.store(child.id(), Ordering::Release);
    let _pid_guard = PidGuard(&control.pid);
    if control.is_canceled() {
        let _ = child.kill();
        let _ = child.wait();
        return Ok("Shader precompilation stopped.".to_owned());
    }

    let stderr_handle = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            let mut collected = Vec::new();
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                let clean = strip_ansi(&line);
                if !clean.trim().is_empty() {
                    collected.push(clean);
                }
            }
            collected
        })
    });

    let mut summary_lines = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if control.is_canceled() {
                break;
            }
            let clean = strip_ansi(&line);
            let trimmed = clean.trim();
            if trimmed.is_empty() {
                continue;
            }
            on_line(trimmed.to_owned());
        if trimmed.starts_with("containers")
            || trimmed.starts_with("programs")
            || trimmed.starts_with("DXIL")
            || trimmed.starts_with("replaced")
            || trimmed.contains("pipelines")
        {
            summary_lines.push(trimmed.to_owned());
        }
        }
    }

    let status = child.wait()?;
    control.pid.store(0, Ordering::Release);
    let stderr_lines = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if control.is_canceled() {
        return Ok("Shader precompilation stopped.".to_owned());
    }
    if !status.success() {
        let tail = stderr_lines
            .iter()
            .rev()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        let code = status
            .code()
            .map_or_else(|| "terminated".to_owned(), |c| format!("{c:#x}"));
        bail!("translate failed ({code}): {tail}");
    }
    if summary_lines.is_empty() {
        Ok("Shader & pipeline precompilation completed.".to_owned())
    } else {
        Ok(summary_lines.join("  •  "))
    }
}

pub fn export_diagnostics(root: &Root, cfg: &LauncherConfig, summary: &str) -> Result<PathBuf> {
    let logs_dir = root.logs_dir();
    std::fs::create_dir_all(&logs_dir)?;
    let stage = std::env::temp_dir().join(format!("kaixabank-diag-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage)?;

    std::fs::write(stage.join("system_summary.txt"), summary)?;
    if root.ini_path().is_file() {
        let _ = std::fs::copy(root.ini_path(), stage.join("launcher.ini"));
    }
    let sp = settings_ini_path(root, &cfg.game_dir);
    if sp.is_file() {
        let _ = std::fs::copy(sp, stage.join("settings.ini"));
    }
    let bnd = root.bindings_file();
    if bnd.is_file() {
        let _ = std::fs::copy(bnd, stage.join("bindings.ini"));
    }
    if let Ok(rd) = std::fs::read_dir(&logs_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log") || e.eq_ignore_ascii_case("txt"))
                && let Some(name) = p.file_name()
            {
                let _ = std::fs::copy(&p, stage.join(name));
            }
        }
    }
    let title_dir = root.data_dir().join(read_title_id(&cfg.game_dir));
    let crash = title_dir.join("crashes.log");
    if crash.is_file() {
        let _ = std::fs::copy(crash, stage.join("crashes.log"));
    }

    let zip_path = logs_dir.join("kaixabank-diagnostics.zip");
    let _ = std::fs::remove_file(&zip_path);
    net::zip_directory_contents(&stage, &zip_path)?;
    let _ = std::fs::remove_dir_all(&stage);
    Ok(zip_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::SdkHealth;

    #[test]
    fn ab_switches_and_native_preset_map_cleanly_to_env() {
        let tmp = std::env::temp_dir().join(format!("kaixabank-play-test-{}", std::process::id()));
        let game = tmp.join("game");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("bin")).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(tmp.join("bin").join("kaixabank.exe"), b"").unwrap();
        std::fs::write(game.join(GAME_EXE), b"").unwrap();

        let root = Root::at(&tmp);
        let mut cfg = LauncherConfig::default();
        cfg.game_dir = game.display().to_string();
        cfg.defer_lists = AbTriState::Off;
        cfg.submit_ahead = false;
        cfg.allocator = AllocatorMode::Mimalloc;
        cfg.warm_manifest = WarmManifestMode::Verify;

        let sdks = SdkSnapshot {
            agility: SdkHealth::Verified,
            sdl3: SdkHealth::Missing,
            fsr: SdkHealth::Missing,
            dlss: SdkHealth::Missing,
            streamline: SdkHealth::Missing,
            xess: SdkHealth::Missing,
        };

        let plan = build_launch_plan(&root, &cfg, &sdks).unwrap();
        let has = |k: &str, v: &str| plan.env.iter().any(|(ek, ev)| ek == k && ev == v);
        assert!(has("LARP_DEFER_LISTS", "0"));
        assert!(has("LARP_SUBMIT_AHEAD", "0"));
        assert!(has("LARP_ALLOCATOR", "mimalloc"));
        assert!(has("LARP_WARM_MANIFEST", "verify"));
        assert_eq!(plan.args[0], "run");
        assert!(plan.args.contains(&"--console".to_owned()));
        assert!(plan.args.contains(&"series-x".to_owned()));
        assert!(plan.args.contains(&"--execute".to_owned()));
        assert_eq!(
            plan.args.last().map(String::as_str),
            Some(game.join(GAME_EXE).display().to_string().as_str())
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cli_args_match_kaixabank_run_parser_for_series_x_and_series_s() {
        let tmp = std::env::temp_dir().join(format!("kaixabank-cli-test-{}", std::process::id()));
        let game = tmp.join("game");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("bin")).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(tmp.join("bin").join("kaixabank.exe"), b"").unwrap();
        std::fs::write(game.join(GAME_EXE), b"").unwrap();

        let root = Root::at(&tmp);
        let sdks = SdkSnapshot {
            agility: SdkHealth::Missing,
            sdl3: SdkHealth::Missing,
            fsr: SdkHealth::Missing,
            dlss: SdkHealth::Missing,
            streamline: SdkHealth::Missing,
            xess: SdkHealth::Missing,
        };

        let mut cfg_x = LauncherConfig::default();
        cfg_x.game_dir = game.display().to_string();
        cfg_x.console = "series-x".to_owned();
        let plan_x = build_launch_plan(&root, &cfg_x, &sdks).unwrap();
        assert_eq!(
            plan_x.args,
            vec![
                "run",
                "--console",
                "series-x",
                "--execute",
                &game.join(GAME_EXE).display().to_string(),
            ]
        );

        let mut cfg_s = LauncherConfig::default();
        cfg_s.game_dir = game.display().to_string();
        cfg_s.console = "series-s".to_owned();
        cfg_s.stream_budget_mb = "4096".to_owned();
        cfg_s.card_budget_mb = "6144".to_owned();
        let plan_s = build_launch_plan(&root, &cfg_s, &sdks).unwrap();
        assert_eq!(
            plan_s.args,
            vec![
                "run",
                "--console",
                "series-s",
                "--stream-budget",
                "4096",
                "--card-budget",
                "6144",
                "--execute",
                &game.join(GAME_EXE).display().to_string(),
            ]
        );

        // Verify against the real `kaixabank.exe run` CLI parser when present in target/.
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir.join("..").join("..");
        let candidates = [
            repo_root.join("target").join("release").join("kaixabank.exe"),
            repo_root.join("target").join("debug").join("kaixabank.exe"),
        ];
        if let Some(real_exe) = candidates.into_iter().find(|p| p.is_file()) {
            let help = Command::new(&real_exe).args(["run", "--help"]).output().unwrap();
            assert!(help.status.success());
            let help_txt = String::from_utf8_lossy(&help.stdout);
            for expected in ["--console", "--execute", "--stream-budget", "--card-budget", "series-x", "series-s"] {
                assert!(help_txt.contains(expected), "missing {expected} in run --help");
            }

            // Pass generated flags with a non-existent exe so clap validates every argument cleanly
            // before run() rejects opening the missing dummy executable.
            let missing_exe = tmp.join("does_not_exist.exe");
            for mut args in [plan_x.args.clone(), plan_s.args.clone()] {
                if let Some(last) = args.last_mut() {
                    *last = missing_exe.display().to_string();
                }
                let out = Command::new(&real_exe).args(&args).output().unwrap();
                let err = String::from_utf8_lossy(&out.stderr);
                assert!(
                    !err.contains("unexpected argument")
                        && !err.contains("unrecognized")
                        && !err.contains("invalid value"),
                    "CLI parser rejected generated args {args:?}: {err}"
                );
            }
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ansi_codes_are_stripped_and_real_native_output_sets_display_vars() {
        assert_eq!(strip_ansi("\x1b[32mhello\x1b[0m world\r\n"), "hello world\n");

        let tmp = std::env::temp_dir().join(format!("kaixabank-native-test-{}", std::process::id()));
        let game = tmp.join("game");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("bin")).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(tmp.join("bin").join("kaixabank.exe"), b"").unwrap();
        std::fs::write(game.join(GAME_EXE), b"").unwrap();

        let root = Root::at(&tmp);
        let mut cfg = LauncherConfig::default();
        cfg.game_dir = game.display().to_string();
        cfg.resolution = "1920x1080".to_owned();
        cfg.real_native_output = true;
        cfg.window_mode = "borderless".to_owned();

        let sdks = SdkSnapshot {
            agility: SdkHealth::Missing,
            sdl3: SdkHealth::Missing,
            fsr: SdkHealth::Missing,
            dlss: SdkHealth::Missing,
            streamline: SdkHealth::Missing,
            xess: SdkHealth::Missing,
        };
        let plan = build_launch_plan(&root, &cfg, &sdks).unwrap();
        assert!(plan.env.iter().any(|(k, v)| k == "LARP_DISPLAY_SIZE" && v == "1920x1080"));
        assert!(plan.env.iter().any(|(k, v)| k == "LARP_DISPLAY_MODE" && v == "borderless"));
        assert!(plan.env.iter().any(|(k, v)| k == "LARP_RESOLUTION" && v == "1920x1080"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn precompile_control_terminates_tracked_child_pid() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let mut child = Command::new("cmd")
            .args(["/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let pid = child.id();

        let ctrl = PrecompileControl::new();
        ctrl.pid.store(pid, Ordering::Release);
        assert_eq!(ctrl.pid(), pid);
        assert!(ctrl.cancel().unwrap());
        assert_eq!(ctrl.pid(), 0);
        assert!(ctrl.is_canceled());

        let status = child.wait().unwrap();
        assert!(!status.success());
    }
}
