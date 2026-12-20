//! The warm manifest: for each title pipeline made in an earlier run of the
//! same build, the name of its blob on disk (`super::blobs::name`), so that a
//! start after the first skips translating and describing pipelines already
//! cached on disk.
//!
//! The file `warm-manifest-v1.bin` beside the blobs stores a 32-byte identity
//! header followed by `(title_key_16, blob_name_16)` records. Any change to the
//! binary, shader cache settings, shader replacements, runtime DLLs, adapter
//! IDs, or description-affecting env vars invalidates the identity cleanly.
//!
//! `LARP_WARM_MANIFEST`: unset/`1`/`on`/`true`/`yes` enables skipping;
//! `0`/`off`/`false`/`no` disables; `verify` describes anyway and warns on
//! mismatched blob names.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "warm-manifest-v1.bin";
const MAGIC: &[u8; 8] = b"KXMAN01\0";
const VERSION: &[u8] = b"warm-manifest-v1";
const IDENTITY: usize = 32;
const HEADER: usize = MAGIC.len() + IDENTITY;
const RECORD: usize = 32;
const STALE: &str = "another build's, replaced at the next save";

const RUNTIME_ONLY: &[&str] = &[
    "LARP_DATA_DIR",
    "LARP_CACHE_DIR",
    "LARP_GAME_DIR",
    "LARP_LOG",
    "LARP_CARD_TIMES",
    "LARP_TRACY_FINE",
    "LARP_TRACY_WAIT",
    "LARP_WARM_MANIFEST",
    "LARP_SUBRENDER_WORKERS",
    "LARP_THIN_PRIORITY",
    "LARP_THIN_CORES",
    "LARP_THIN_THREADS",
    "LARP_DEFER_LISTS",
    "LARP_SUBMIT_AHEAD",
    "LARP_RECORD_PRIORITY",
    "LARP_PSO_PREBIND",
    "LARP_PRELOAD",
    "LARP_KEEP_GRAPHICS_PIPELINES",
    "LARP_KEEP_DRAWN_PIPELINES",
    "LARP_KEEP_WORLD_LOAD",
    "LARP_KEPT_MIPS_MB",
    "LARP_QUAD_PREWARM",
    "LARP_QUAD_VARIANT_WAIT",
    "LARP_PIPELINE_WAIT",
    "LARP_PIPELINE_WAIT_MS",
    "LARP_PIPELINE_WORKERS",
    "LARP_PIPELINE_HOLD_PRIORITY",
    "LARP_PIPELINE_BLOBS_MEMORY_MB",
    "LARP_DRIVER_CACHE_TRIM",
    "LARP_SWEEP_SETTLE",
    "LARP_PHASE_ORDER",
    "LARP_TABLE_LOCKS",
    "LARP_TITLE_CODE",
    "LARP_HAIR_TILE_SHADOWS",
    "LARP_OPT_FENCE_WAIT",
    "LARP_PATCH_CLZERO",
    "LARP_PATCH_INSERTQ",
    "LARP_PATCH_WAITS",
    "LARP_ECOQOS",
    "LARP_CORES",
    "LARP_BG_CORES",
    "LARP_DENORMALS",
    "LARP_WORKER_STACK_MB",
    "LARP_VSYNC",
    "LARP_NO_TEARING",
    "LARP_PERF_OVERLAY",
    "LARP_PANEL_SCALE",
    "LARP_OVERLAY_THEME",
    "LARP_CONTROLS",
    "LARP_PROMPTS",
    "LARP_MOUSE_CAMERA",
    "LARP_KEYBOARD_DRIVING",
    "LARP_VEHICLE_AUTO_CENTER",
    "LARP_BARRIER_MERGE",
    "LARP_DESCRIPTOR_STRIPES",
    "LARP_FED_MAPPED",
    "LARP_BUFOBJ_MAPPED",
    "LARP_ALLOCATOR",
    "LARP_RAY_TRACING",
    "KAIXABANK_RAY_TRACING",
    "LARP_RT_RECORD_SCRATCH",
    "LARP_RT_TRANSIENT_POOL",
    "LARP_OPT_RT_PREBUILD_MEMO",
    "LARP_OPT_RT_KEPT_PLACE",
    "LARP_OPT_RT_LIVE_LEAN",
    "LARP_OPT_RT_NO_POSITIONS",
    "LARP_OPT_RT_ONE_READ",
    "LARP_OPT_RT_SAID_LOCAL",
    "LARP_RT_PARALLEL_BLAS",
    "LARP_BARRIERS_SORTED_RT",
    "LARP_FEED_SPIN",
    "LARP_SEND_SPLIT",
    "LARP_COALESCE_SENDS",
    "LARP_SKIP_EMPTY_LISTS",
    "LARP_COPY_SLABS",
    "LARP_COPY_SLABS_MB",
    "LARP_ONE_MAKER",
    "LARP_FED_DIRECT",
    "LARP_XMA_SIMD",
    "LARP_BCPACK_OLD_BC7",
    "LARP_DSTORAGE_SIDE_BY_SIDE",
    "LARP_GEOMETRY_WHOLE",
    "LARP_GPU_PASS_TIMING",
    "LARP_KEEP_SRV_LAYOUT",
    "LARP_ZERO_GS_RECTS",
    "LARP_DISPLAY_MODE",
    "LARP_SHARPENER",
    "LARP_DRAW_SCALE",
    "LARP_CROWD_DENSITY",
    "LARP_TRAFFIC_DENSITY",
    "LARP_CUT_PSO_PRELOAD",
    "LARP_WARM_SIBLINGS",
    "LARP_MIP_BIAS",
];

const RUNTIME_ONLY_PREFIXES: &[&str] = &["LARP_PRELOAD_", "LARP_LOG_", "KAIXABANK_LOG_"];

const PLACES: &[&str] = &[
    "LARP_CAPTURE",
    "LARP_INPUT_SCRIPT",
    "LARP_CONTROLS_INI",
    "LARP_DLSS_PATH",
    "LARP_FSR_PATH",
    "LARP_DITTOSR_PATH",
    "LARP_STREAMLINE_DIR",
    "LARP_SDL_PATH",
    "LARP_MFG_UNLOCKER_DLL",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    On,
    Verify,
}

fn parse_mode(value: Option<&OsStr>) -> Mode {
    let raw = value
        .and_then(|v| v.to_str())
        .map(|s| s.trim().to_ascii_lowercase());
    match raw.as_deref() {
        Some("0" | "off" | "false" | "no") => Mode::Off,
        Some("verify") => Mode::Verify,
        None | Some("" | "1" | "on" | "true" | "yes") => Mode::On,
        Some(other) => {
            tracing::warn!(value = other, "LARP_WARM_MANIFEST: unknown value, leaving enabled");
            Mode::On
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Warm {
    Normal,
    Skip,
    Verify,
}

pub(crate) fn warm_decision(mode: Mode, warming: bool, listed: bool, on_disk: bool) -> Warm {
    if !warming || !listed || !on_disk {
        return Warm::Normal;
    }
    match mode {
        Mode::Off => Warm::Normal,
        Mode::On => Warm::Skip,
        Mode::Verify => Warm::Verify,
    }
}

pub(crate) static SKIPPED: AtomicU64 = AtomicU64::new(0);
pub(crate) static MISMATCHED: AtomicU64 = AtomicU64::new(0);

type Entries = HashMap<[u8; 16], [u8; 16]>;

struct Loaded {
    mode: Mode,
    path: PathBuf,
    identity: [u8; IDENTITY],
    state: Mutex<State>,
}

struct State {
    entries: Entries,
    dirty: bool,
}

static MANIFEST: OnceLock<Loaded> = OnceLock::new();
static FLUSHING: Mutex<()> = Mutex::new(());

fn state(loaded: &Loaded) -> std::sync::MutexGuard<'_, State> {
    loaded.state.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn load() {
    if MANIFEST.get().is_some() {
        return;
    }
    let env_val = std::env::var_os("LARP_WARM_MANIFEST")
        .or_else(|| std::env::var_os("KAIXABANK_WARM_MANIFEST"));
    let mode = parse_mode(env_val.as_deref());
    if mode == Mode::Off {
        tracing::info!("pipeline warm manifest: off (LARP_WARM_MANIFEST)");
        return;
    }
    let Some(dir) = super::blobs::entries_dir() else {
        tracing::debug!("pipeline warm manifest: off, pipeline blobs are not kept on disk");
        return;
    };
    let began = std::time::Instant::now();
    let Some(identity) = identity_now(&dir) else { return };
    let path = dir.join(FILE);
    let (entries, found) = match std::fs::read(&path) {
        Ok(bytes) => match decode(&bytes, &identity) {
            Some(entries) => (entries, "this build's"),
            None => (Entries::new(), STALE),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => (Entries::new(), "none"),
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "pipeline warm manifest: not read, written anew");
            (Entries::new(), "unreadable")
        }
    };
    let count = entries.len();
    let loaded = Loaded {
        mode,
        path,
        identity,
        state: Mutex::new(State { entries, dirty: false }),
    };
    if MANIFEST.set(loaded).is_err() {
        return;
    }
    let ms = began.elapsed().as_millis() as u64;
    if count > 0 {
        tracing::info!(
            entries = count,
            ?mode,
            ms,
            "pipeline warm manifest: loaded, cached pipelines are skipped undescribed"
        );
    } else if found == STALE {
        tracing::info!(
            ?mode,
            ms,
            "pipeline warm manifest: stale identity (new build, driver, or setting); rebuilding"
        );
    } else {
        tracing::debug!(file = found, ?mode, ms, "pipeline warm manifest: no entries");
    }
}

pub(crate) fn mode() -> Mode {
    MANIFEST.get().map_or(Mode::Off, |loaded| loaded.mode)
}

pub(crate) fn expected(key: &str) -> Option<String> {
    let loaded = MANIFEST.get()?;
    let key = hex16(key)?;
    let name = *state(loaded).entries.get(&key)?;
    Some(to_hex(&name))
}

pub(crate) fn note(key: &str, name: Option<String>) {
    let Some(loaded) = MANIFEST.get() else { return };
    let Some(name) = name else { return };
    let (Some(k), Some(n)) = (hex16(key), hex16(&name)) else { return };
    let mut state = state(loaded);
    if state.entries.insert(k, n) != Some(n) {
        state.dirty = true;
    }
}

pub(crate) fn forget(key: &str) {
    let (Some(loaded), Some(key)) = (MANIFEST.get(), hex16(key)) else { return };
    let mut state = state(loaded);
    if state.entries.remove(&key).is_some() {
        state.dirty = true;
    }
}

pub(crate) fn verified(key: &str, expected: &str, actual: Option<&str>) -> bool {
    if actual == Some(expected) {
        return true;
    }
    let n = MISMATCHED.fetch_add(1, Ordering::Relaxed);
    if n < 16 {
        tracing::warn!(
            pipeline = key,
            expected,
            actual = actual.unwrap_or("none"),
            "pipeline warm manifest: entry mismatch (LARP_WARM_MANIFEST=verify), replacing"
        );
    }
    false
}

pub(crate) fn flush() -> Option<io::Result<usize>> {
    let loaded = MANIFEST.get()?;
    let _one = FLUSHING.lock().unwrap_or_else(|e| e.into_inner());
    let entries: Vec<([u8; 16], [u8; 16])> = {
        let mut state = state(loaded);
        if !state.dirty {
            return None;
        }
        state.dirty = false;
        state.entries.iter().map(|(k, v)| (*k, *v)).collect()
    };
    let count = entries.len();
    let bytes = encode(&loaded.identity, entries);
    match write_whole(&loaded.path, &bytes) {
        Ok(()) => {
            tracing::debug!(
                entries = count,
                skipped = SKIPPED.load(Ordering::Relaxed),
                mismatched = MISMATCHED.load(Ordering::Relaxed),
                "pipeline warm manifest: written"
            );
            Some(Ok(count))
        }
        Err(e) => {
            state(loaded).dirty = true;
            Some(Err(e))
        }
    }
}

fn decode(bytes: &[u8], identity: &[u8; IDENTITY]) -> Option<Entries> {
    if bytes.len() < HEADER || &bytes[..MAGIC.len()] != MAGIC || bytes[MAGIC.len()..HEADER] != identity[..] {
        return None;
    }
    let mut entries = Entries::new();
    for record in bytes[HEADER..].chunks_exact(RECORD) {
        let (key, name) = record.split_at(16);
        if let (Ok(key), Ok(name)) = (key.try_into(), name.try_into()) {
            entries.insert(key, name);
        }
    }
    Some(entries)
}

fn encode(identity: &[u8; IDENTITY], mut entries: Vec<([u8; 16], [u8; 16])>) -> Vec<u8> {
    entries.sort_unstable();
    let mut bytes = Vec::with_capacity(HEADER + entries.len() * RECORD);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(identity);
    for (key, name) in entries {
        bytes.extend_from_slice(&key);
        bytes.extend_from_slice(&name);
    }
    bytes
}

fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_file_name(format!("warm-manifest-v1.{}.tmp", std::process::id()));
    let written = File::create(&tmp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_data()
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn hex16(text: &str) -> Option<[u8; 16]> {
    let digits = text.as_bytes();
    if digits.len() != 32 {
        return None;
    }
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut bytes = [0u8; 16];
    for (byte, pair) in bytes.iter_mut().zip(digits.chunks_exact(2)) {
        *byte = (nibble(pair[0])? << 4) | nibble(pair[1])?;
    }
    Some(bytes)
}

fn to_hex(bytes: &[u8; 16]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(32), |mut text, b| {
        let _ = write!(text, "{b:02x}");
        text
    })
}

#[derive(Clone)]
struct Parts {
    dir: Vec<u8>,
    exe: [u8; 32],
    shader_cache: [u8; 32],
    diagnostics: bool,
    replacements: [u8; 32],
    adapter: Option<(u32, u32)>,
    modules: [Vec<u8>; 2],
    env: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Parts {
    fn identity(&self) -> [u8; IDENTITY] {
        let mut hash = blake3::Hasher::new();
        let mut part = |bytes: &[u8]| {
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        part(VERSION);
        part(&self.dir);
        part(&self.exe);
        part(&self.shader_cache);
        part(&[u8::from(self.diagnostics)]);
        part(&self.replacements);
        let (v, d) = self.adapter.unwrap_or((0, 0));
        part(&[u8::from(self.adapter.is_some())]);
        part(&v.to_le_bytes());
        part(&d.to_le_bytes());
        for m in &self.modules {
            part(m);
        }
        part(&(self.env.len() as u64).to_le_bytes());
        for (key, value) in &self.env {
            part(key);
            part(value);
        }
        *hash.finalize().as_bytes()
    }
}

fn identity_now(dir: &Path) -> Option<[u8; IDENTITY]> {
    let exe = match exe_hash() {
        Ok(exe) => exe,
        Err(e) => {
            tracing::warn!(error = %e, "pipeline warm manifest: off, the executable cannot be read");
            return None;
        }
    };
    let host = crate::host::host()?;
    let parts = Parts {
        dir: dir.as_os_str().as_encoded_bytes().to_vec(),
        exe,
        shader_cache: *crate::shader_cache::identity(),
        diagnostics: cfg!(feature = "diagnostics"),
        replacements: crate::shader_replace::identity(),
        adapter: host.adapter_ids(),
        modules: [module("d3d12.dll"), module("D3D12Core.dll")],
        env: blob_env(std::env::vars_os()),
    };
    Some(parts.identity())
}

fn exe_hash() -> io::Result<[u8; 32]> {
    let file = File::open(std::env::current_exe()?)?;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(file)?;
    Ok(*hash.finalize().as_bytes())
}

fn module(name: &str) -> Vec<u8> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    const ROOM: usize = 32_768;
    let mut out = name.as_bytes().to_vec();
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: NUL-terminated ASCII name.
    let handle = unsafe { GetModuleHandleW(wide.as_ptr()) };
    if handle.is_null() {
        out.extend_from_slice(b": not loaded");
        return out;
    }
    let mut path = vec![0u16; ROOM];
    // SAFETY: valid handle and bounded buffer.
    let length = unsafe { GetModuleFileNameW(handle, path.as_mut_ptr(), ROOM as u32) } as usize;
    let Some(path) = path.get(..length).filter(|p| !p.is_empty() && p.len() < ROOM) else {
        out.extend_from_slice(b": no path");
        return out;
    };
    let path = PathBuf::from(OsString::from_wide(path));
    out.extend_from_slice(b": ");
    out.extend_from_slice(path.as_os_str().as_encoded_bytes());
    match std::fs::metadata(&path) {
        Ok(meta) => {
            out.extend_from_slice(&meta.len().to_le_bytes());
            let time = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            out.extend_from_slice(&time.map_or(0, |t| t.as_nanos()).to_le_bytes());
        }
        Err(e) => out.extend_from_slice(format!(" unreadable {:?}", e.kind()).as_bytes()),
    }
    out
}

fn affects_blobs(key: &OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    (key.starts_with("LARP_") || key.starts_with("KAIXABANK_") || key.starts_with("VKD3D_"))
        && !RUNTIME_ONLY.contains(&key.as_str())
        && !PLACES.contains(&key.as_str())
        && !RUNTIME_ONLY_PREFIXES.iter().any(|p| key.starts_with(p))
}

fn blob_env(vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut env: Vec<_> = vars
        .filter(|(key, _)| affects_blobs(key))
        .map(|(key, value)| (key.as_encoded_bytes().to_vec(), value.as_encoded_bytes().to_vec()))
        .collect();
    env.sort();
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_parts() -> Parts {
        Parts {
            dir: b"C:/cache/pipelines/blobs".to_vec(),
            exe: [1; 32],
            shader_cache: [2; 32],
            diagnostics: false,
            replacements: [3; 32],
            adapter: Some((0x1002, 0x747e)),
            modules: [b"d3d12.dll: C:/w/d3d12.dll".to_vec(), b"D3D12Core.dll: not loaded".to_vec()],
            env: vec![(b"LARP_TEST_SWITCH".to_vec(), b"1".to_vec())],
        }
    }

    #[test]
    fn runtime_knobs_and_paths_keep_manifest_identity() {
        let baseline = sample_parts().identity();
        for key in [
            "LARP_LOG_FILE",
            "LARP_WARM_MANIFEST",
            "LARP_CONTROLS",
            "LARP_PROMPTS",
            "LARP_CACHE_DIR",
            "LARP_RAY_TRACING",
            "KAIXABANK_RAY_TRACING",
        ] {
            let mut vars = vec![(OsString::from("LARP_TEST_SWITCH"), OsString::from("1"))];
            vars.push((OsString::from(key), OsString::from("custom")));
            let mut changed = sample_parts();
            changed.env = blob_env(vars.into_iter());
            assert_eq!(changed.identity(), baseline, "{key} invalidated manifest");
        }
    }

    #[test]
    fn encode_decode_roundtrip_ignores_torn_tail_and_last_write_wins() {
        let id = sample_parts().identity();
        let k1 = hex16("0123456789abcdef0123456789abcdef").unwrap();
        let v1 = hex16("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
        let v2 = hex16("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").unwrap();
        let mut bytes = encode(&id, vec![(k1, v1)]);
        bytes.extend_from_slice(&k1);
        bytes.extend_from_slice(&v2);
        bytes.extend_from_slice(&[0u8; 7]);
        let decoded = decode(&bytes, &id).unwrap();
        assert_eq!(decoded.get(&k1), Some(&v2));
        assert!(decode(&bytes, &[0xFF; 32]).is_none());
    }
}
