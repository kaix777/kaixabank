//! `kaixabank`: the command-line runtime front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

mod agility;
mod census;
mod copyback;
mod heap_events;
mod hooks;
mod inspect;
mod jobpool;
mod mips;
mod pieces;
mod poolfix;
mod poolfull;
mod run;
mod shader;
mod subrender;
mod table_locks;
mod title_code;
mod translate;
mod vehfree;
mod vehlock;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

/// The global allocator: the system heap by default, or mimalloc when
/// `LARP_ALLOCATOR=mimalloc` (or `KAIXABANK_ALLOCATOR=mimalloc`) is set.
#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static HEAP: Heap = Heap;

#[cfg(not(feature = "diagnostics"))]
struct Heap;

/// 0 not read yet, 1 mimalloc, 2 the system heap.
static HEAP_CHOICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[inline]
pub(crate) fn system_heap() -> bool {
    use std::sync::atomic::Ordering;
    match HEAP_CHOICE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let system = allocator_asked_is_system();
            HEAP_CHOICE.store(if system { 2 } else { 1 }, Ordering::Relaxed);
            system
        }
    }
}

/// Reads a UTF-16 env var into a stack buffer without heap allocation.
#[cold]
fn read_env_word(name: &[u16], buf: &mut [u16]) -> usize {
    // SAFETY: `name` is NUL-terminated and `buf` holds `buf.len()` wide chars.
    let n = unsafe {
        windows_sys::Win32::System::Environment::GetEnvironmentVariableW(
            name.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    n as usize
}

#[cold]
fn allocator_asked_is_system() -> bool {
    const fn wide_name<const N: usize>(bytes: &[u8]) -> [u16; N] {
        let mut out = [0u16; N];
        let mut i = 0;
        while i < bytes.len() {
            out[i] = bytes[i] as u16;
            i += 1;
        }
        out
    }
    const LARP_ALLOC: [u16; 15] = wide_name(b"LARP_ALLOCATOR\0");
    const KX_ALLOC: [u16; 20] = wide_name(b"KAIXABANK_ALLOCATOR\0");
    let mut value = [0u16; 16];
    let len = read_env_word(&LARP_ALLOC, &mut value);
    if len > 0 && len <= value.len() {
        return !is_mimalloc_word(&value[..len]);
    }
    let len = read_env_word(&KX_ALLOC, &mut value);
    if len > 0 && len <= value.len() {
        return !is_mimalloc_word(&value[..len]);
    }
    true
}

fn is_mimalloc_word(value: &[u16]) -> bool {
    let space = |c: &u16| *c == u16::from(b' ') || *c == u16::from(b'\t');
    let start = value.iter().position(|c| !space(c)).unwrap_or(value.len());
    let end = value.iter().rposition(|c| !space(c)).map_or(start, |e| e + 1);
    let word = &value[start..end.max(start)];
    word.len() == 8 && word.iter().zip(b"mimalloc").all(|(&c, &w)| c < 128 && (c as u8).to_ascii_lowercase() == w)
}

// SAFETY: every call goes wholly to one allocator for the lifetime of the process.
#[cfg(not(feature = "diagnostics"))]
unsafe impl std::alloc::GlobalAlloc for Heap {
    #[inline]
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        unsafe { if system_heap() { std::alloc::System.alloc(layout) } else { mimalloc::MiMalloc.alloc(layout) } }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        unsafe {
            if system_heap() {
                std::alloc::System.alloc_zeroed(layout)
            } else {
                mimalloc::MiMalloc.alloc_zeroed(layout)
            }
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe {
            if system_heap() {
                std::alloc::System.dealloc(ptr, layout);
            } else {
                mimalloc::MiMalloc.dealloc(ptr, layout);
            }
        }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        unsafe {
            if system_heap() {
                std::alloc::System.realloc(ptr, layout, new_size)
            } else {
                mimalloc::MiMalloc.realloc(ptr, layout, new_size)
            }
        }
    }
}

fn tune_mimalloc() -> Option<i64> {
    if system_heap() || std::env::var_os("MIMALLOC_PURGE_DELAY").is_some() {
        return None;
    }
    let val = std::env::var("LARP_MIMALLOC_PURGE_DELAY")
        .or_else(|_| std::env::var("KAIXABANK_MIMALLOC_PURGE_DELAY"))
        .ok();
    let ms = purge_delay_asked(val.as_deref())?;
    const MI_OPTION_PURGE_DELAY: i32 = 15;
    unsafe extern "C" {
        fn mi_option_set(option: i32, value: core::ffi::c_long);
    }
    unsafe { mi_option_set(MI_OPTION_PURGE_DELAY, ms as core::ffi::c_long) };
    Some(ms)
}

fn purge_delay_asked(value: Option<&str>) -> Option<i64> {
    match value.map(str::trim) {
        None | Some("") => Some(0),
        Some(v) if v.eq_ignore_ascii_case("default") => None,
        Some(v) => Some(v.parse::<i64>().ok().filter(|ms| (-1..=10_000).contains(ms)).unwrap_or(0)),
    }
}

static PURGE_DELAY_SET: std::sync::OnceLock<Option<i64>> = std::sync::OnceLock::new();

#[cfg(test)]
mod heap_tests {
    use super::{is_mimalloc_word, purge_delay_asked};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn purge_delay_reads_default_numbers_and_falls_back_to_zero() {
        assert_eq!(purge_delay_asked(None), Some(0));
        assert_eq!(purge_delay_asked(Some(" ")), Some(0));
        assert_eq!(purge_delay_asked(Some("Default")), None);
        assert_eq!(purge_delay_asked(Some("250")), Some(250));
        assert_eq!(purge_delay_asked(Some("-1")), Some(-1));
        assert_eq!(purge_delay_asked(Some("-2")), Some(0));
        assert_eq!(purge_delay_asked(Some("99999")), Some(0));
        assert_eq!(purge_delay_asked(Some("soon")), Some(0));
    }

    #[test]
    fn only_the_word_mimalloc_picks_mimalloc() {
        for v in ["mimalloc", "MiMalloc", " MIMALLOC ", "\tmimalloc"] {
            assert!(is_mimalloc_word(&wide(v)), "{v:?}");
        }
        for v in ["", "system", "mimallocs", "mi", "1", "  "] {
            assert!(!is_mimalloc_word(&wide(v)), "{v:?}");
        }
    }
}

#[derive(Parser)]
#[command(
    name = "kaixabank",
    version,
    about = "Kaixabank native Xbox Series runtime for Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the game directory
    /// (`LARP_GAME_DIR`).
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`LARP_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory).
        #[arg(long, value_enum, default_value_t = Console::SeriesX)]
        console: Console,
        /// The title's budget for streamed memory (texture levels and
        /// geometry) in MB, in place of the one it sets for the console it
        /// sees: for a card with less memory than that console. Lower
        /// only; the title drops levels to fit.
        #[arg(long, value_name = "MB")]
        stream_budget: Option<u64>,
        /// The budget of the card's memory the layer goes by, in MB, in
        /// place of the system's where it is lower: for a card other
        /// programs share, or to run as a smaller card.
        #[arg(long, value_name = "MB")]
        card_budget: Option<u64>,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the paths the environment gives (`LARP_GAME_DIR`,
    /// `LARP_CACHE_DIR`, `LARP_DATA_DIR`) and check them.
    Config,
    /// Put NVIDIA's shader heap setting into this program's driver profile
    /// (`larp-gpu` `nvprofile.rs`). Exit code 0 set, 1 failed, 2 needs
    /// administrator rights, 3 nothing to do here.
    Nvprofile,
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

fn main() -> Result<()> {
    let _ = PURGE_DELAY_SET.set(tune_mimalloc());
    larp_core::logging::init();
    larp_tracy::thread_name("kaixabank-main");
    larp_tracy::wait_for_profiler();
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            // `LARP_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
            // there, with the end of the title's slots that follows from it.
            if let Some(n) = std::env::var("LARP_VIEW_LIMIT").ok().and_then(|v| v.parse().ok()) {
                larp_hle::translate_as_host(n);
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            stream_budget,
            card_budget,
            title_args,
        } => run::run(&exe, unimplemented, strict, execute, console, stream_budget, card_budget, &title_args),
        Command::Config => show_config(),
        Command::Nvprofile => std::process::exit(larp_hle::nvprofile::command()),
    }
}

fn show_config() -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!("game_dir    : {game}");
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = larp_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the game directory (`LARP_GAME_DIR`).
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let game = larp_core::Config::load()?.game_dir;
    anyhow::ensure!(game.is_some(), "no paths given and LARP_GAME_DIR / KAIXABANK_GAME_DIR is not set");
    Ok(game.into_iter().collect())
}
