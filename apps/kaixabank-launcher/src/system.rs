//! Hardware detection (DXGI adapter & VRAM, D3D12 ReBAR probe, monitors & refresh rate, RAM,
//! driver age) and hardware-tailored "Recommended settings" advisor.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS16, D3D12_FEATURE_DATA_D3D12_OPTIONS16, ID3D12Device,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIFactory1,
};
use windows::core::{HRESULT, Interface};

use crate::paths::{Root, wide};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuVendor {
    Amd,
    Nvidia,
    Intel,
    Other,
}

#[derive(Clone, Debug)]
pub struct DisplayInfo {
    pub device: String,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub primary: bool,
}

#[derive(Clone, Debug)]
pub struct DriverInfo {
    pub version: String,
    pub date: (u32, u32, u32),
    pub age_days: i64,
    pub download_url: &'static str,
}

#[derive(Clone, Debug)]
pub struct Hardware {
    pub gpu_name: String,
    pub vendor: GpuVendor,
    pub vram_gb: f64,
    pub ram_gb: f64,
    pub cpu_threads: usize,
    pub rebar: Option<bool>,
    pub driver: Option<DriverInfo>,
    pub displays: Vec<DisplayInfo>,
    pub primary_w: u32,
    pub primary_h: u32,
    pub primary_hz: u32,
}

pub const SUPPORTED_RES: &[&str] = &[
    "3840x2160",
    "2560x1440",
    "1920x1080",
    "1664x936",
    "1280x720",
    "3440x1440",
    "2560x1080",
    "3840x1600",
];

impl Hardware {
    pub fn probe() -> Self {
        static CACHE: OnceLock<Hardware> = OnceLock::new();
        CACHE.get_or_init(probe_uncached).clone()
    }
}

fn probe_uncached() -> Hardware {
    let (gpu_name, vendor, vram_bytes, rebar) = probe_dxgi_and_rebar();
    let ram_bytes = query_ram_bytes();
    let cpu_threads = std::thread::available_parallelism().map_or(8, |n| n.get());
    let displays = enumerate_displays();
    let (primary_w, primary_h, primary_hz) = displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| displays.first())
        .map_or((1920, 1080, 60), |d| (d.width, d.height, d.hz));
    let driver = query_driver_info(&gpu_name, vendor);

    Hardware {
        gpu_name,
        vendor,
        vram_gb: vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        ram_gb: ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        cpu_threads,
        rebar,
        driver,
        displays,
        primary_w,
        primary_h,
        primary_hz,
    }
}

fn probe_dxgi_and_rebar() -> (String, GpuVendor, u64, Option<bool>) {
    // SAFETY: Standard DXGI factory creation and COM adapter enumeration.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return fallback_gpu_from_registry();
        };
        let mut best: Option<(IDXGIAdapter1, String, u32, u64)> = None;
        for idx in 0..16 {
            let Ok(adapter) = factory.EnumAdapters1(idx) else { break };
            let Ok(desc) = adapter.GetDesc1() else { continue };
            if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let len = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_owned();
            let vram = desc.DedicatedVideoMemory as u64;
            if best.as_ref().is_none_or(|b| vram > b.3) {
                best = Some((adapter, name, desc.VendorId, vram));
            }
        }
        if let Some((adapter, name, vendor_id, vram)) = best {
            let vendor = match vendor_id {
                0x1002 => GpuVendor::Amd,
                0x10DE => GpuVendor::Nvidia,
                0x8086 => GpuVendor::Intel,
                _ => classify_vendor_by_name(&name),
            };
            let rebar = probe_rebar_d3d12(&adapter);
            return (name, vendor, vram, rebar);
        }
    }
    fallback_gpu_from_registry()
}

fn probe_rebar_d3d12(adapter: &IDXGIAdapter1) -> Option<bool> {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type CreateDeviceFn = unsafe extern "system" fn(
        *mut core::ffi::c_void,
        i32,
        *const windows::core::GUID,
        *mut *mut core::ffi::c_void,
    ) -> HRESULT;

    let dll_w = wide("d3d12.dll");
    // SAFETY: Dynamically probe D3D12 options16 so launcher works cleanly even on older Windows.
    unsafe {
        let lib = LoadLibraryW(dll_w.as_ptr());
        if lib.is_null() {
            return None;
        }
        let proc = GetProcAddress(lib, c"D3D12CreateDevice".as_ptr().cast());
        let res = if let Some(addr) = proc {
            let create: CreateDeviceFn = std::mem::transmute(addr);
            let mut raw_dev: *mut core::ffi::c_void = std::ptr::null_mut();
            let iid = ID3D12Device::IID;
            let hr = create(adapter.as_raw(), D3D_FEATURE_LEVEL_11_0.0, &iid, &mut raw_dev);
            if hr.is_ok() && !raw_dev.is_null() {
                let dev = ID3D12Device::from_raw(raw_dev);
                let mut opts16 = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
                let check = dev.CheckFeatureSupport(
                    D3D12_FEATURE_D3D12_OPTIONS16,
                    (&raw mut opts16).cast(),
                    size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS16>() as u32,
                );
                if check.is_ok() {
                    Some(opts16.GPUUploadHeapSupported.as_bool())
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        FreeLibrary(lib);
        res
    }
}

fn classify_vendor_by_name(name: &str) -> GpuVendor {
    let up = name.to_ascii_uppercase();
    if up.contains("AMD") || up.contains("RADEON") {
        GpuVendor::Amd
    } else if up.contains("NVIDIA") || up.contains("GEFORCE") || up.contains("RTX") {
        GpuVendor::Nvidia
    } else if up.contains("INTEL") || up.contains("ARC") {
        GpuVendor::Intel
    } else {
        GpuVendor::Other
    }
}

fn fallback_gpu_from_registry() -> (String, GpuVendor, u64, Option<bool>) {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut best_name = "Unknown GPU".to_owned();
    let mut best_mem = 0u64;
    for i in 0..16 {
        let key = format!(r"{CLASS}\{i:04}");
        let Some(name) = reg_text(&key, "DriverDesc") else { continue };
        let mem = reg_u64(&key, "HardwareInformation.qwMemorySize")
            .or_else(|| reg_u64(&key, "HardwareInformation.MemorySize"))
            .unwrap_or(0);
        if mem >= best_mem {
            best_mem = mem;
            best_name = name;
        }
    }
    let vendor = classify_vendor_by_name(&best_name);
    (best_name, vendor, best_mem, None)
}

fn query_ram_bytes() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: MEMORYSTATUSEX dwLength initialized cleanly.
    if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
        mem.ullTotalPhys
    } else {
        0
    }
}

fn enumerate_displays() -> Vec<DisplayInfo> {
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW,
    };

    let mut out = Vec::new();
    for i in 0..16u32 {
        let mut dev = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: DISPLAY_DEVICEW cb initialized.
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dev, 0) } == 0 {
            break;
        }
        const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x1;
        const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x4;
        if (dev.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) == 0 {
            continue;
        }
        let primary = (dev.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;
        let len = dev.DeviceName.iter().position(|&c| c == 0).unwrap_or(dev.DeviceName.len());
        let dev_name = String::from_utf16_lossy(&dev.DeviceName[..len]);

        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let dev_w = wide(&dev_name);
        // SAFETY: EnumDisplaySettingsW reads current display mode for device name.
        if unsafe { EnumDisplaySettingsW(dev_w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0 {
            let w = mode.dmPelsWidth.max(640);
            let h = mode.dmPelsHeight.max(480);
            let hz = if mode.dmDisplayFrequency > 1 {
                mode.dmDisplayFrequency
            } else {
                60
            };
            let mon_num = out.len() + 1;
            let tag = if primary { "Primary" } else { "Display" };
            out.push(DisplayInfo {
                device: dev_name,
                label: format!("{tag} #{mon_num} ({w}x{h} @ {hz} Hz)"),
                width: w,
                height: h,
                hz,
                primary,
            });
        }
    }
    if out.is_empty() {
        out.push(DisplayInfo {
            device: r"\\.\DISPLAY1".to_owned(),
            label: "Primary #1 (1920x1080 @ 60 Hz)".to_owned(),
            width: 1920,
            height: 1080,
            hz: 60,
            primary: true,
        });
    }
    out
}

fn query_driver_info(gpu_name: &str, vendor: GpuVendor) -> Option<DriverInfo> {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let want = gpu_name.to_ascii_uppercase();
    let keys: Vec<String> = (0..16)
        .map(|i| format!(r"{CLASS}\{i:04}"))
        .filter(|k| reg_text(k, "DriverDesc").is_some())
        .collect();
    let mem = |k: &String| {
        reg_u64(k, "HardwareInformation.qwMemorySize")
            .or_else(|| reg_u64(k, "HardwareInformation.MemorySize"))
            .unwrap_or(0)
    };
    let key = keys
        .iter()
        .find(|k| reg_text(k, "DriverDesc").is_some_and(|n| !want.is_empty() && n.to_ascii_uppercase() == want))
        .or_else(|| keys.iter().max_by_key(|k| mem(k)))?;
    let version = reg_text(key, "DriverVersion").unwrap_or_default();
    let date_raw = reg_text(key, "DriverDate")?;
    let date = parse_reg_date(&date_raw)?;
    let now_days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64 / 86_400);
    let age_days = (now_days - civil_days(date.0, date.1, date.2)).max(0);
    let download_url = match vendor {
        GpuVendor::Amd => "https://www.amd.com/en/support/download/drivers.html",
        GpuVendor::Nvidia => "https://www.nvidia.com/Download/index.aspx",
        GpuVendor::Intel => "https://www.intel.com/content/www/us/en/download/785597/intel-arc-iris-xe-graphics-windows.html",
        GpuVendor::Other => "https://www.microsoft.com/en-us/software-download/windows11",
    };
    Some(DriverInfo {
        version,
        date,
        age_days,
        download_url,
    })
}

fn parse_reg_date(s: &str) -> Option<(u32, u32, u32)> {
    let mut parts = s.trim().split('-').map(|p| p.parse::<u32>().ok());
    let (m, d, y) = (parts.next()??, parts.next()??, parts.next()??);
    ((1..=12).contains(&m) && (1..=31).contains(&d) && y >= 2000).then_some((y, m, d))
}

fn civil_days(y: u32, m: u32, d: u32) -> i64 {
    let (y, m, d) = (i64::from(y) - i64::from(m <= 2), i64::from(m), i64::from(d));
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn reg_text(key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let (k, n) = (wide(key), wide(name));
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: valid HKLM registry read with NUL-terminated UTF-16 names.
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            k.as_ptr(),
            n.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    } == 0;
    ok.then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

fn reg_u64(key: &str, name: &str) -> Option<u64> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_ANY, RegGetValueW};
    let (k, n) = (wide(key), wide(name));
    let mut buf = [0u8; 8];
    let mut size = 8u32;
    // SAFETY: reads 4 or 8 byte integer from registry.
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            k.as_ptr(),
            n.as_ptr(),
            RRF_RT_ANY,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    } == 0;
    ok.then(|| match size {
        4 => u64::from(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])),
        8 => u64::from_le_bytes(buf),
        _ => 0,
    })
}

#[derive(Clone, Debug)]
pub struct RecommendedProfile {
    pub console: &'static str,
    pub resolution: String,
    pub texture_detail: &'static str,
    pub stream_budget_mb: String,
    pub reflex: &'static str,
    pub antilag2: &'static str,
    pub ray_tracing: &'static str,
    pub upscaler: &'static str,
    pub summary: String,
}

pub fn recommend_for(hw: &Hardware, root: &Root) -> RecommendedProfile {
    let _ = root;
    let console = if hw.vram_gb < 7.0 { "series-s" } else { "series-x" };
    let texture_detail = if hw.vram_gb < 7.0 {
        "1 level down"
    } else {
        "full"
    };
    let stream_budget_mb = if hw.vram_gb >= 10.0 {
        "auto".to_owned()
    } else if hw.vram_gb >= 7.5 {
        "6144".to_owned()
    } else {
        "4096".to_owned()
    };

    let resolution = if hw.vram_gb < 8.5 {
        "1920x1080".to_owned()
    } else {
        let candidate = format!("{}x{}", hw.primary_w, hw.primary_h);
        if SUPPORTED_RES.contains(&candidate.as_str()) {
            candidate
        } else if hw.primary_h >= 2160 && hw.vram_gb >= 14.0 {
            "3840x2160".to_owned()
        } else if hw.primary_h >= 1440 {
            "2560x1440".to_owned()
        } else {
            "1920x1080".to_owned()
        }
    };

    let (reflex, antilag2) = match hw.vendor {
        GpuVendor::Nvidia => ("on", "off"),
        GpuVendor::Amd => ("off", "on"),
        _ => ("off", "off"),
    };

    let summary = format!(
        "{} ({:.1} GB VRAM) -> {} | {} | Stream: {} | Native 1:1 Fidelity",
        hw.gpu_name, hw.vram_gb, console, resolution, stream_budget_mb
    );

    RecommendedProfile {
        console,
        resolution,
        texture_detail,
        stream_budget_mb,
        reflex,
        antilag2,
        ray_tracing: "full",
        upscaler: "off",
        summary,
    }
}

/// Strips verbose vendor prefixes and trademark symbols for compact headlines.
pub fn compact_gpu_name(name: &str) -> String {
    let mut s = name
        .replace("(TM)", "")
        .replace("(R)", "")
        .replace("™", "")
        .replace("®", "");
    for prefix in ["AMD ", "NVIDIA ", "Intel(R) ", "Intel "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_owned();
        }
    }
    let s = s.trim();
    if s.is_empty() {
        "your GPU".to_owned()
    } else {
        s.to_owned()
    }
}

/// Returns the best preset ID for the detected hardware (`max-fps`, `performance`, `balanced`, `quality`).
pub fn recommended_preset_id(hw: &Hardware) -> &'static str {
    if hw.vram_gb >= 12.0 {
        "quality"
    } else if hw.vram_gb >= 9.5 {
        "balanced"
    } else if hw.vram_gb >= 7.0 {
        "performance"
    } else {
        "max-fps"
    }
}

/// Default upscaler mode for the active console profile.
pub fn default_upscaler_mode(console: &str) -> &'static str {
    if console == "series-s" {
        "performance"
    } else {
        "quality"
    }
}

/// Whether `native` (1.0x) upscaler scale is supported cleanly without clamping.
pub fn allows_native(console: &str, _resolution: &str, upscaler: &str, _is_nvidia: bool) -> bool {
    console != "series-s" && !upscaler.eq_ignore_ascii_case("off")
}

/// Resolves the output `(width, height)` for the launcher configuration and display.
pub fn output_size(cfg: &crate::config::LauncherConfig, hw: &Hardware) -> (u32, u32) {
    if let Some((w, h)) = parse_res(&cfg.resolution) {
        return (w, h);
    }
    if hw.primary_w >= 640 && hw.primary_h >= 480 {
        (hw.primary_w, hw.primary_h)
    } else {
        (1920, 1080)
    }
}

fn parse_res(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    let w = w.trim().parse::<u32>().ok()?;
    let h = h.trim().parse::<u32>().ok()?;
    (w > 0 && h > 0).then_some((w, h))
}

/// Internal render dimensions (rounded to nearest multiple of 16, matching `larp-hle`).
pub fn render_dimensions(out_w: u32, out_h: u32, upscaler_mode: &str) -> (u32, u32) {
    let ratio = match upscaler_mode.trim().to_ascii_lowercase().as_str() {
        "native" => 1.0,
        "ultra quality" => 0.77,
        "quality" => 2.0 / 3.0,
        "balanced" => 0.58,
        "performance" => 0.5,
        "ultra performance" => 1.0 / 3.0,
        _ => 2.0 / 3.0,
    };
    let snap16 = |v: f64| (((v / 16.0).round() as u32).max(1)) * 16;
    (
        snap16(f64::from(out_w) * ratio),
        snap16(f64::from(out_h) * ratio),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_vram_amd_gets_native_series_x_recommendation() {
        let hw = Hardware {
            gpu_name: "AMD Radeon RX 7800 XT".into(),
            vendor: GpuVendor::Amd,
            vram_gb: 16.0,
            ram_gb: 32.0,
            cpu_threads: 16,
            rebar: Some(true),
            driver: None,
            displays: vec![],
            primary_w: 2560,
            primary_h: 1440,
            primary_hz: 165,
        };
        let rec = recommend_for(&hw, &Root::at(std::path::Path::new(".")));
        assert_eq!(rec.console, "series-x");
        assert_eq!(rec.resolution, "2560x1440");
        assert_eq!(rec.upscaler, "off");
        assert_eq!(rec.ray_tracing, "full");
        assert_eq!(rec.antilag2, "on");
        assert_eq!(rec.stream_budget_mb, "auto");
    }

    #[test]
    fn low_vram_gets_series_s_and_safe_budget() {
        let hw = Hardware {
            gpu_name: "NVIDIA GeForce RTX 3060 6GB".into(),
            vendor: GpuVendor::Nvidia,
            vram_gb: 6.0,
            ram_gb: 16.0,
            cpu_threads: 12,
            rebar: Some(false),
            driver: None,
            displays: vec![],
            primary_w: 1920,
            primary_h: 1080,
            primary_hz: 144,
        };
        let rec = recommend_for(&hw, &Root::at(std::path::Path::new(".")));
        assert_eq!(rec.console, "series-s");
        assert_eq!(rec.texture_detail, "1 level down");
        assert_eq!(rec.stream_budget_mb, "4096");
        assert_eq!(rec.reflex, "on");
    }

    #[test]
    fn render_dimensions_and_gpu_name_match_expected() {
        assert_eq!(compact_gpu_name("AMD Radeon RX 7800 XT"), "Radeon RX 7800 XT");
        assert_eq!(compact_gpu_name("NVIDIA GeForce RTX 4080"), "GeForce RTX 4080");
        assert_eq!(render_dimensions(1920, 1080, "quality"), (1280, 720));
        assert_eq!(render_dimensions(3840, 2160, "performance"), (1920, 1088));
        assert!(allows_native("series-x", "1920x1080", "fsr", false));
        assert!(!allows_native("series-s", "1920x1080", "fsr", false));
        assert!(!allows_native("series-x", "1920x1080", "off", false));
    }
}
