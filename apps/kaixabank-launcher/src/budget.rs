//! Pure-Rust VRAM budget estimator and automatic trim/undo helper.
//!
//! Models baseline Series S / Series X memory, AMD overhead, output and internal
//! render resolution scaling, texture detail drop, streaming/kept-mip overrides,
//! and frame generation. Only features supported by the Kaixabank runtime are
//! modeled (no dead options).

use crate::config::LauncherConfig;
use crate::system::{GpuVendor, Hardware, allows_native, default_upscaler_mode, output_size};

const RESERVE_PERCENT: i64 = 12;
const RESERVE_MIN_MIB: i64 = 960;
const RESERVE_MAX_MIB: i64 = 1600;
const SPLIT_MIB: i64 = 10_240;

const SERIES_S_MIB: [i64; 2] = [5650, 6150];
const SERIES_X_MIB: [i64; 2] = [6100, 7200];
const AMD_MIB: [i64; 2] = [260, 120];
const TEXTURE_ONE_MIB: [i64; 2] = [150, 320];
const TEXTURE_TWO_MIB: [i64; 2] = [250, 560];

const OUTPUT_PIXELS_BASE: f64 = 2_073_600.0; // 1920x1080
const INTERNAL_PIXELS_BASE: f64 = 921_600.0; // 1280x720
const OUTPUT_RATE: f64 = 105.0;
const OUTPUT_MIN: i64 = -120;
const OUTPUT_MAX: i64 = 2000;
const INTERNAL_RATE: f64 = 260.0;
const INTERNAL_MIN: i64 = -180;
const INTERNAL_MAX: i64 = 3000;
const FEATURE_RATE: f64 = 45.0;
const FG_MIB: [i64; 3] = [290, 340, 390]; // 2x, 3x, 4x
const ALTERNATE_GENERATOR_MIB: i64 = 45;

const STREAM_X_MIB: f64 = 6236.0;
const STREAM_S_MIB: f64 = 3977.0;
const STREAM_DIVISOR: f64 = 2.0;
const STREAM_CAP_MIB: f64 = 3600.0;
const STREAM_PERCENT: f64 = 30.0;
const STREAM_MIN: i64 = -500;
const STREAM_MAX: i64 = 1200;

const MARGIN_DIVISOR: i64 = 16;
const MARGIN_MIN_MIB: i64 = 384;
const OVER_MIB: i64 = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitVerdict {
    Fits,
    Tight,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Base,
    Feature,
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub id: &'static str,
    pub label: &'static str,
    pub gb: f64,
    pub kind: SegmentKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrimAction {
    pub key: &'static str,
    pub value: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Debug)]
pub struct TrimUndo {
    pub console: String,
    pub texture_detail: String,
    pub frame_generation: String,
    pub upscaler_mode: String,
}

impl TrimUndo {
    pub fn capture(cfg: &LauncherConfig) -> Self {
        Self {
            console: cfg.console.clone(),
            texture_detail: cfg.texture_detail.clone(),
            frame_generation: cfg.frame_generation.clone(),
            upscaler_mode: cfg.upscaler_mode.clone(),
        }
    }

    pub fn restore(&self, cfg: &mut LauncherConfig) {
        cfg.console = self.console.clone();
        cfg.texture_detail = self.texture_detail.clone();
        cfg.frame_generation = self.frame_generation.clone();
        cfg.upscaler_mode = self.upscaler_mode.clone();
    }
}

#[derive(Clone, Debug)]
pub struct ConfigFit {
    pub verdict: FitVerdict,
    pub estimated_gb: f64,
    pub low_gb: f64,
    pub high_gb: f64,
    pub budget_gb: f64,
    pub total_vram_gb: f64,
    pub segments: Vec<Segment>,
    pub reasons: Vec<&'static str>,
    pub trim_actions: Vec<TrimAction>,
}

fn round_signed(value: f64) -> i64 {
    (value.abs().round() as i64) * if value < 0.0 { -1 } else { 1 }
}

fn scale_ratio(mode: &str) -> Option<f64> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "ultra performance" => Some(1.0 / 3.0),
        "performance" => Some(0.5),
        "balanced" => Some(0.58),
        "quality" => Some(2.0 / 3.0),
        "ultra quality" => Some(0.77),
        "native" => Some(1.0),
        _ => None,
    }
}

fn parse_scaling_mode_ratio(s: &str) -> Option<f64> {
    let (a, b) = s.trim().split_once('/')?;
    let a = a.trim().parse::<f64>().ok()?;
    let b = b.trim().parse::<f64>().ok()?;
    (a > 0.0 && b >= a).then_some(a / b)
}

fn auto_stream_mib(total_vram_bytes: u64, budget_mib: i64, is_series_x: bool) -> f64 {
    let physical = if total_vram_bytes > 0 {
        total_vram_bytes as f64 / (1024.0 * 1024.0)
    } else {
        budget_mib as f64
    };
    let available = physical.min(budget_mib as f64);
    if available <= 0.0 || physical >= SPLIT_MIB as f64 {
        return if is_series_x { STREAM_X_MIB } else { STREAM_S_MIB };
    }
    ((available * 16.0 / STREAM_DIVISOR).floor() / 16.0).min(STREAM_CAP_MIB)
}

fn measure(hw: &Hardware, cfg: &LauncherConfig) -> ConfigFit {
    let total_vram_bytes = (hw.vram_gb * 1024.0 * 1024.0 * 1024.0).round() as u64;
    let total_mib = (hw.vram_gb * 1024.0).round() as i64;
    let reserve = (total_mib * RESERVE_PERCENT / 100).clamp(RESERVE_MIN_MIB, RESERVE_MAX_MIB);
    let mut budget_mib = (total_mib - reserve).max(0);
    if let Ok(card_cap) = cfg.card_budget_mb.trim().parse::<i64>()
        && card_cap > 0
    {
        budget_mib = budget_mib.min(card_cap);
    }

    let tier = usize::from(budget_mib >= SPLIT_MIB);
    let is_series_x = cfg.console == "series-x";
    let is_nvidia = hw.vendor == GpuVendor::Nvidia;
    let is_amd = hw.vendor == GpuVendor::Amd;
    let upscaler_enabled = !cfg.upscaler.eq_ignore_ascii_case("off");

    let (w, h) = output_size(cfg, hw);
    let res_text = format!("{w}x{h}");
    let effective_mode = if cfg.upscaler_mode.eq_ignore_ascii_case("native")
        && !allows_native(&cfg.console, &res_text, &cfg.upscaler, is_nvidia)
    {
        "quality"
    } else {
        cfg.upscaler_mode.as_str()
    };
    let default_ratio = scale_ratio(default_upscaler_mode(&cfg.console)).unwrap_or(2.0 / 3.0);
    let scale = if upscaler_enabled {
        scale_ratio(effective_mode).unwrap_or(default_ratio)
    } else {
        parse_scaling_mode_ratio(&cfg.scaling_mode).unwrap_or(default_ratio)
    };

    let pixels = if w > 0 && h > 0 && w <= 65535 && h <= 65535 {
        f64::from(w) * f64::from(h)
    } else {
        OUTPUT_PIXELS_BASE
    };
    let out_mp = pixels / 1e6;
    let delta_mp = out_mp - OUTPUT_PIXELS_BASE / 1e6;
    let output_mib = round_signed(delta_mp * OUTPUT_RATE).clamp(OUTPUT_MIN, OUTPUT_MAX);
    let internal_mib = round_signed((out_mp * scale * scale - INTERNAL_PIXELS_BASE / 1e6) * INTERNAL_RATE)
        .clamp(INTERNAL_MIN, INTERNAL_MAX);

    let mut base_mib = (if is_series_x { SERIES_X_MIB } else { SERIES_S_MIB })[tier]
        + output_mib.min(0)
        + internal_mib.min(0);
    if is_amd {
        base_mib += AMD_MIB[tier];
    }
    match cfg.texture_detail.as_str() {
        "1 level down" => base_mib -= TEXTURE_ONE_MIB[tier],
        "2 levels down" => base_mib -= TEXTURE_TWO_MIB[tier],
        _ => {}
    }
    if let Ok(stream_mb) = cfg.stream_budget_mb.trim().parse::<f64>()
        && stream_mb > 0.0
    {
        let auto = auto_stream_mib(total_vram_bytes, budget_mib, is_series_x);
        base_mib += round_signed((stream_mb - auto) * STREAM_PERCENT / 100.0).clamp(STREAM_MIN, STREAM_MAX);
    }

    let mut segments = Vec::new();
    let mut estimate_mib = 0i64;
    let mut push_seg = |id: &'static str, label: &'static str, cost: i64, kind: SegmentKind| {
        if cost > 0 {
            estimate_mib += cost;
            segments.push(Segment {
                id,
                label,
                gb: cost as f64 / 1024.0,
                kind,
            });
        }
    };

    push_seg(
        "console",
        if is_series_x { "Series X" } else { "Series S" },
        base_mib,
        SegmentKind::Base,
    );
    push_seg("resolution", "Resolution", output_mib, SegmentKind::Base);
    push_seg("upscaler_mode", "Upscaler mode", internal_mib, SegmentKind::Feature);

    let extra_mib = round_signed(delta_mp * FEATURE_RATE).max(0);
    let fallback_fsr = !is_nvidia && cfg.frame_generator.eq_ignore_ascii_case("dlss");
    let fg_idx = match cfg.frame_generation.as_str() {
        "2x" => Some(0),
        "3x" if !fallback_fsr => Some(1),
        "4x" if !fallback_fsr => Some(2),
        "3x" | "4x" => Some(0),
        _ => None,
    };
    if upscaler_enabled && let Some(idx) = fg_idx {
        let alternate = fallback_fsr || cfg.frame_generator.eq_ignore_ascii_case("fsr");
        let fg_mib = FG_MIB[idx] + if alternate { ALTERNATE_GENERATOR_MIB } else { 0 } + extra_mib;
        push_seg("frame_generation", "Frame generation", fg_mib, SegmentKind::Feature);
    }

    let margin = (budget_mib / MARGIN_DIVISOR).max(MARGIN_MIN_MIB);
    let over = budget_mib > 0 && estimate_mib >= budget_mib + OVER_MIB;
    let tight = budget_mib > 0 && estimate_mib + margin >= budget_mib;
    let verdict = if over {
        FitVerdict::Over
    } else if tight {
        FitVerdict::Tight
    } else {
        FitVerdict::Fits
    };

    let mut reasons = Vec::new();
    if over {
        reasons.push("Likely too much for this GPU. Expect stutter or softer textures.");
    } else if tight {
        reasons.push("Fits, but distant textures may soften in busy areas.");
    }

    let estimated_gb = estimate_mib as f64 / 1024.0;
    let spread = (estimated_gb * 0.045).clamp(0.25, 0.55);
    ConfigFit {
        verdict,
        estimated_gb,
        low_gb: (estimated_gb - spread).max(0.5),
        high_gb: estimated_gb + spread,
        budget_gb: budget_mib as f64 / 1024.0,
        total_vram_gb: total_mib as f64 / 1024.0,
        segments,
        reasons,
        trim_actions: Vec::new(),
    }
}

pub fn evaluate_config_fit(hw: &Hardware, cfg: &LauncherConfig) -> ConfigFit {
    let mut fit = measure(hw, cfg);
    if fit.verdict != FitVerdict::Over {
        return fit;
    }

    let mut trial = cfg.clone();
    let mut current = fit.clone();
    let steps: &[(&str, &str, &str)] = &[
        ("texture_detail", "1 level down", "Texture detail -> 1 level down"),
        ("texture_detail", "2 levels down", "Texture detail -> 2 levels down"),
        ("frame_generation", "off", "Frame generation -> Off"),
        ("upscaler_mode", "performance", "Upscaler mode -> Performance"),
        ("console", "series-s", "Console profile -> Series S"),
    ];
    for &(key, value, label) in steps {
        if current.verdict == FitVerdict::Fits {
            break;
        }
        let saved = apply_single(&mut trial, key, value);
        if !saved {
            continue;
        }
        let next = measure(hw, &trial);
        if next.estimated_gb < current.estimated_gb {
            fit.trim_actions.push(TrimAction { key, value, label });
            current = next;
        }
    }
    fit
}

fn apply_single(cfg: &mut LauncherConfig, key: &str, value: &str) -> bool {
    match key {
        "texture_detail" if cfg.texture_detail != value => {
            cfg.texture_detail = value.to_owned();
            true
        }
        "frame_generation" if cfg.frame_generation != value => {
            cfg.frame_generation = value.to_owned();
            true
        }
        "upscaler_mode" if cfg.upscaler_mode != value => {
            cfg.upscaler_mode = value.to_owned();
            true
        }
        "console" if cfg.console != value => {
            cfg.console = value.to_owned();
            true
        }
        _ => false,
    }
}

pub fn apply_trim_actions(cfg: &mut LauncherConfig, actions: &[TrimAction]) -> TrimUndo {
    let undo = TrimUndo::capture(cfg);
    for a in actions {
        apply_single(cfg, a.key, a.value);
    }
    undo
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw_with(vendor: GpuVendor, name: &str, vram_gb: f64, w: u32, h: u32) -> Hardware {
        Hardware {
            gpu_name: name.to_owned(),
            vendor,
            vram_gb,
            ram_gb: 32.0,
            cpu_threads: 16,
            rebar: Some(true),
            driver: None,
            displays: vec![],
            primary_w: w,
            primary_h: h,
            primary_hz: 144,
        }
    }

    #[test]
    fn rx_7800_xt_fits_series_x_at_1080p_and_1440p() {
        let hw = hw_with(GpuVendor::Amd, "AMD Radeon RX 7800 XT", 16.0, 2560, 1440);
        let mut cfg = LauncherConfig::default();
        cfg.console = "series-x".to_owned();
        cfg.resolution = "2560x1440".to_owned();
        cfg.upscaler = "fsr".to_owned();
        cfg.upscaler_mode = "quality".to_owned();
        let fit = evaluate_config_fit(&hw, &cfg);
        assert_eq!(fit.verdict, FitVerdict::Fits);
        assert!(fit.budget_gb > 13.0);
        assert!(fit.estimated_gb < fit.budget_gb);
        assert!(fit.low_gb < fit.estimated_gb && fit.high_gb > fit.estimated_gb);
    }

    #[test]
    fn low_vram_gpu_suggests_trims_and_undo_restores() {
        let hw = hw_with(GpuVendor::Nvidia, "NVIDIA GeForce RTX 3060 6GB", 6.0, 3840, 2160);
        let mut cfg = LauncherConfig::default();
        cfg.console = "series-x".to_owned();
        cfg.resolution = "3840x2160".to_owned();
        cfg.upscaler = "dlss".to_owned();
        cfg.upscaler_mode = "quality".to_owned();
        cfg.frame_generation = "2x".to_owned();
        let fit = evaluate_config_fit(&hw, &cfg);
        assert_eq!(fit.verdict, FitVerdict::Over);
        assert!(!fit.trim_actions.is_empty());

        let orig = cfg.clone();
        let undo = apply_trim_actions(&mut cfg, &fit.trim_actions);
        let after = evaluate_config_fit(&hw, &cfg);
        assert!(after.estimated_gb < fit.estimated_gb);

        undo.restore(&mut cfg);
        assert_eq!(cfg.console, orig.console);
        assert_eq!(cfg.texture_detail, orig.texture_detail);
        assert_eq!(cfg.frame_generation, orig.frame_generation);
        assert_eq!(cfg.upscaler_mode, orig.upscaler_mode);
    }
}
