//! Texture LOD bias adjustment for upscalers (`LARP_MIP_BIAS`).
//!
//! When an upscaler (`FSR` or `DLSS`) renders below output resolution, applying
//! `log2(render_width / display_width)` (`auto-soft`, default while upscaling is
//! active) keeps streamed textures as crisp as native output. When no upscaler
//! is active, the offset is strictly `0.0` so console samplers stay untouched.
//!
//! Supported values for `LARP_MIP_BIAS`:
//! - `off` / `0`: leave all samplers untouched.
//! - `auto-soft` (default): `log2(render / display)` while upscaling, else `0.0`.
//! - `auto`: `log2(render / display) - 1.0` while upscaling, else `0.0`.
//! - `<number>`: explicit bias offset clamped to D3D12 bounds.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

const MAX_OFFSET: f32 = 16.0;
static RENDER_RATIO: AtomicU32 = AtomicU32::new(0);
static LOGGED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Off,
    Auto,
    AutoSoft,
    Offset(f32),
}

pub(crate) fn parse(value: &str) -> Mode {
    let v = value.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("auto-soft") {
        return Mode::AutoSoft;
    }
    if v.eq_ignore_ascii_case("auto") {
        return Mode::Auto;
    }
    if v.eq_ignore_ascii_case("off") || v == "0" {
        return Mode::Off;
    }
    match v.parse::<f32>() {
        Ok(n) if n.is_finite() => Mode::Offset(n.clamp(-MAX_OFFSET, MAX_OFFSET)),
        _ => Mode::AutoSoft,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let m = std::env::var("LARP_MIP_BIAS")
            .or_else(|_| std::env::var("KAIXABANK_MIP_BIAS"))
            .map_or(Mode::AutoSoft, |v| parse(&v));
        if !LOGGED.swap(true, Relaxed) {
            tracing::info!(?m, "mip bias: configured (0.0 when upscaler is off)");
        }
        m
    })
}

/// Updates the active render-to-display width ratio (`None` when upscaling is off).
pub(crate) fn set_scale(ratio: Option<f32>) {
    let bits = ratio
        .filter(|r| r.is_finite() && *r > 0.0 && *r < 0.999)
        .map_or(0, f32::to_bits);
    RENDER_RATIO.store(bits, Relaxed);
}

fn render_ratio() -> Option<f32> {
    let bits = RENDER_RATIO.load(Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

pub(crate) fn offset(mode: Mode, ratio: Option<f32>) -> f32 {
    let log = |r: Option<f32>| r.filter(|v| v.is_finite() && *v > 0.0).map(f32::log2);
    let v = match mode {
        Mode::Off => 0.0,
        Mode::Auto => log(ratio).map_or(0.0, |l| l - 1.0),
        Mode::AutoSoft => log(ratio).unwrap_or(0.0),
        Mode::Offset(x) => x,
    };
    if v.is_finite() {
        v.clamp(-MAX_OFFSET, MAX_OFFSET)
    } else {
        0.0
    }
}

/// Applies the active upscaler mip LOD bias to `desc` while preserving
/// comparison, min/max reduction, flat-LOD, and point samplers unchanged.
pub(crate) fn adjust(mut desc: D3D12_SAMPLER_DESC) -> D3D12_SAMPLER_DESC {
    let off = offset(mode(), render_ratio());
    if off == 0.0 {
        return desc;
    }
    let filter = desc.Filter.0;
    let reduction = (filter >> 7) & 3;
    if reduction != 0 || desc.MinLOD >= desc.MaxLOD || (filter & 0x40 == 0 && filter & 0x14 == 0) {
        return desc;
    }
    let bias = if desc.MipLODBias.is_nan() {
        0.0
    } else {
        desc.MipLODBias
    };
    desc.MipLODBias = (bias + off).clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX);
    desc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_is_zero_when_upscaler_off_and_scales_when_on() {
        assert_eq!(offset(Mode::AutoSoft, None), 0.0);
        assert_eq!(offset(Mode::Auto, None), 0.0);
        assert_eq!(offset(Mode::Off, Some(0.5)), 0.0);
        assert!((offset(Mode::AutoSoft, Some(0.5)) - (-1.0)).abs() < 1e-4);
        assert!((offset(Mode::Auto, Some(0.5)) - (-2.0)).abs() < 1e-4);
        assert!((offset(Mode::AutoSoft, Some(2.0 / 3.0)) - (-0.585)).abs() < 0.01);
    }

    #[test]
    fn adjust_skips_point_and_comparison_samplers() {
        set_scale(Some(0.5));
        let point = D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_POINT,
            MinLOD: 0.0,
            MaxLOD: 10.0,
            ..Default::default()
        };
        assert_eq!(adjust(point).MipLODBias, 0.0);

        let cmp = D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER_COMPARISON_MIN_MAG_MIP_LINEAR,
            MinLOD: 0.0,
            MaxLOD: 10.0,
            ..Default::default()
        };
        assert_eq!(adjust(cmp).MipLODBias, 0.0);

        let aniso = D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER_ANISOTROPIC,
            MinLOD: 0.0,
            MaxLOD: 10.0,
            ..Default::default()
        };
        assert!(adjust(aniso).MipLODBias < 0.0);
        set_scale(None);
    }
}
