//! Launcher state (`launcher.ini`), presets (`Native (1:1 Series X)` etc.),
//! bidirectional `F10` (`settings.ini`) synchronization, and `bindings.ini` management.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::paths::{Root, read_title_id};
use crate::system::{Hardware, recommend_for};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityPreset {
    MaxFps,
    Performance,
    Balanced,
    Quality,
    Custom,
}

impl QualityPreset {
    pub const ALL_NAMED: [Self; 4] = [
        Self::MaxFps,
        Self::Performance,
        Self::Balanced,
        Self::Quality,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::MaxFps => "max-fps",
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::Quality => "quality",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MaxFps => "Max FPS",
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::Quality => "Quality",
            Self::Custom => "Custom",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::MaxFps => "Highest FPS for 8 GB GPUs. Softer image.",
            Self::Performance => "Smooth FPS with clean visuals.",
            Self::Balanced => "Best mix of sharpness and FPS.",
            Self::Quality => "Full draw distance, crowds, and sharp upscaling.",
            Self::Custom => "Tailored overrides across individual settings.",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "max-fps" | "fps" | "most-fps" => Self::MaxFps,
            "performance" => Self::Performance,
            "balanced" => Self::Balanced,
            "quality" | "native" | "native-series-x" | "sharp" | "sharp-smooth" | "best" | "best-picture" => {
                Self::Quality
            }
            "custom" => Self::Custom,
            _ => Self::Quality,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbTriState {
    Auto,
    On,
    Off,
}

impl AbTriState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "1" | "true" => Self::On,
            "off" | "0" | "false" => Self::Off,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocatorMode {
    System,
    Mimalloc,
}

impl AllocatorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Mimalloc => "mimalloc",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("mimalloc") {
            Self::Mimalloc
        } else {
            Self::System
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarmManifestMode {
    On,
    Off,
    Verify,
}

impl WarmManifestMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Verify => "verify",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" | "0" | "false" => Self::Off,
            "verify" => Self::Verify,
            _ => Self::On,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LauncherConfig {
    // Game tab
    pub game_dir: String,
    pub console: String,
    pub language: String,
    pub prompt_style: String,
    pub skip_intro: bool,
    pub close_on_launch: bool,
    pub update_repo: String,

    // Display tab
    pub window_mode: String,
    pub monitor: String,
    pub resolution: String,
    pub real_native_output: bool,
    pub scaling_mode: String,
    pub fps_limit_enabled: bool,
    pub frame_rate: u32,
    pub sync_interval: String,
    pub even_frame_pacing: bool,
    pub gamma: u32,

    // Quality tab
    pub preset: QualityPreset,
    pub upscaler: String,
    pub upscaler_mode: String,
    pub upscaler_sharpener: String,
    pub fsr_version: String,
    pub sharpening: String,
    pub draw_scale: String,
    pub crowd_density: String,
    pub traffic_density: String,
    pub frame_generation: String,
    pub frame_generator: String,
    pub fsr_fg_version: String,
    pub ray_tracing: String,
    pub reflex: String,
    pub antilag2: String,
    pub texture_detail: String,
    pub stream_budget_mb: String,
    pub card_budget_mb: String,
    pub texture_upgrades: String,
    pub taa: String,
    pub motion_blur: String,
    pub quality_ultra: bool,

    // Controls tab
    pub mnk_enabled: bool,
    pub mouse_native_aim: bool,
    pub sensitivity: String,
    pub aim_sensitivity: String,
    pub invert_y: bool,
    pub menu_mouse: bool,
    pub sprint_mode: String,
    pub vehicle_camera: String,

    // Game options tab (audio & quick misc)
    pub dsp_gain: String,
    pub dsp_convolve: bool,

    // Advanced tab (A/B performance switches)
    pub defer_lists: AbTriState,
    pub submit_ahead: bool,
    pub allocator: AllocatorMode,
    pub warm_manifest: WarmManifestMode,
    pub subrender_workers: String,
    pub pipeline_wait: AbTriState,
    pub prewarm_all: AbTriState,
    pub cut_pso_preload: bool,
    pub warm_siblings: bool,
    pub async_compute: AbTriState,
    pub shader_replace: bool,
    pub perf_overlay: bool,
    pub custom_env: String,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            game_dir: String::new(),
            console: "series-x".to_owned(),
            language: "auto".to_owned(),
            prompt_style: "auto".to_owned(),
            skip_intro: false,
            close_on_launch: false,
            update_repo: "kaix777/kaixabank".to_owned(),

            window_mode: "borderless".to_owned(),
            monitor: "primary".to_owned(),
            resolution: "auto".to_owned(),
            real_native_output: false,
            scaling_mode: "default".to_owned(),
            fps_limit_enabled: true,
            frame_rate: 120,
            sync_interval: "default".to_owned(),
            even_frame_pacing: true,
            gamma: 15,

            preset: QualityPreset::Quality,
            upscaler: "off".to_owned(),
            upscaler_mode: "quality".to_owned(),
            upscaler_sharpener: "rcas".to_owned(),
            fsr_version: "auto".to_owned(),
            sharpening: "auto".to_owned(),
            draw_scale: "100%".to_owned(),
            crowd_density: "100%".to_owned(),
            traffic_density: "100%".to_owned(),
            frame_generation: "off".to_owned(),
            frame_generator: "fsr".to_owned(),
            fsr_fg_version: "auto".to_owned(),
            ray_tracing: "full".to_owned(),
            reflex: "off".to_owned(),
            antilag2: "off".to_owned(),
            texture_detail: "full".to_owned(),
            stream_budget_mb: "auto".to_owned(),
            card_budget_mb: "auto".to_owned(),
            texture_upgrades: "default".to_owned(),
            taa: "default".to_owned(),
            motion_blur: "default".to_owned(),
            quality_ultra: false,

            mnk_enabled: true,
            mouse_native_aim: true,
            sensitivity: "0.135".to_owned(),
            aim_sensitivity: "0.0015".to_owned(),
            invert_y: false,
            menu_mouse: false,
            sprint_mode: "click".to_owned(),
            vehicle_camera: "auto".to_owned(),

            dsp_gain: "1.0".to_owned(),
            dsp_convolve: true,

            defer_lists: AbTriState::Auto,
            submit_ahead: false,
            allocator: AllocatorMode::System,
            warm_manifest: WarmManifestMode::On,
            subrender_workers: "auto".to_owned(),
            pipeline_wait: AbTriState::Auto,
            prewarm_all: AbTriState::Auto,
            cut_pso_preload: false,
            warm_siblings: false,
            async_compute: AbTriState::Auto,
            shader_replace: true,
            perf_overlay: false,
            custom_env: String::new(),
        }
    }
}

impl LauncherConfig {
    pub fn apply_preset(&mut self, preset: QualityPreset, is_nvidia: bool) {
        self.preset = preset;
        let upscaler = if is_nvidia { "dlss" } else { "fsr" };
        match preset {
            QualityPreset::MaxFps => {
                self.upscaler = upscaler.to_owned();
                self.upscaler_mode = "performance".to_owned();
                self.texture_detail = "1 level down".to_owned();
                self.draw_scale = "50%".to_owned();
                self.crowd_density = "40%".to_owned();
                self.traffic_density = "40%".to_owned();
                self.quality_ultra = false;
            }
            QualityPreset::Performance => {
                self.upscaler = upscaler.to_owned();
                self.upscaler_mode = "balanced".to_owned();
                self.texture_detail = "full".to_owned();
                self.draw_scale = "70%".to_owned();
                self.crowd_density = "50%".to_owned();
                self.traffic_density = "50%".to_owned();
                self.quality_ultra = false;
            }
            QualityPreset::Balanced => {
                self.upscaler = upscaler.to_owned();
                self.upscaler_mode = "quality".to_owned();
                self.texture_detail = "full".to_owned();
                self.draw_scale = "80%".to_owned();
                self.crowd_density = "75%".to_owned();
                self.traffic_density = "75%".to_owned();
                self.quality_ultra = false;
            }
            QualityPreset::Quality => {
                self.upscaler = upscaler.to_owned();
                self.upscaler_mode = "quality".to_owned();
                self.texture_detail = "full".to_owned();
                self.draw_scale = "100%".to_owned();
                self.crowd_density = "100%".to_owned();
                self.traffic_density = "100%".to_owned();
                self.ray_tracing = "full".to_owned();
                self.quality_ultra = false;
            }
            QualityPreset::Custom => {}
        }
    }

    /// Returns the matching preset if current values match one of the four named presets.
    pub fn matching_preset(&self, is_nvidia: bool) -> QualityPreset {
        let up = if is_nvidia { "dlss" } else { "fsr" };
        if !self.upscaler.eq_ignore_ascii_case(up) {
            return QualityPreset::Custom;
        }
        for p in QualityPreset::ALL_NAMED {
            let mut probe = self.clone();
            probe.apply_preset(p, is_nvidia);
            if self.upscaler_mode == probe.upscaler_mode
                && self.texture_detail == probe.texture_detail
                && self.draw_scale == probe.draw_scale
                && self.crowd_density == probe.crowd_density
                && self.traffic_density == probe.traffic_density
            {
                return p;
            }
        }
        QualityPreset::Custom
    }

    /// Effective sharpening string written to `settings.ini` when `"auto"` is selected.
    /// Leaves FSR/off at `default` (matching upstream defaults) unless the user picks a value.
    pub fn resolved_sharpening(&self) -> String {
        if self.sharpening.eq_ignore_ascii_case("auto") {
            if self.upscaler.eq_ignore_ascii_case("off") {
                "off".to_owned()
            } else if self.upscaler.eq_ignore_ascii_case("dlss") {
                "0.2".to_owned()
            } else {
                "default".to_owned()
            }
        } else {
            self.sharpening.clone()
        }
    }

    /// Resets a specific settings section back to defaults.
    pub fn reset_section(&mut self, section: &str) {
        let d = Self::default();
        match section {
            "graphics" => {
                self.console = d.console;
                self.preset = d.preset;
                self.upscaler = d.upscaler;
                self.upscaler_mode = d.upscaler_mode;
                self.upscaler_sharpener = d.upscaler_sharpener;
                self.fsr_version = d.fsr_version;
                self.sharpening = d.sharpening;
                self.draw_scale = d.draw_scale;
                self.crowd_density = d.crowd_density;
                self.traffic_density = d.traffic_density;
                self.frame_generation = d.frame_generation;
                self.frame_generator = d.frame_generator;
                self.fsr_fg_version = d.fsr_fg_version;
                self.ray_tracing = d.ray_tracing;
                self.reflex = d.reflex;
                self.antilag2 = d.antilag2;
                self.texture_detail = d.texture_detail;
                self.stream_budget_mb = d.stream_budget_mb;
                self.card_budget_mb = d.card_budget_mb;
                self.texture_upgrades = d.texture_upgrades;
                self.taa = d.taa;
                self.motion_blur = d.motion_blur;
                self.quality_ultra = d.quality_ultra;
            }
            "display" => {
                self.window_mode = d.window_mode;
                self.monitor = d.monitor;
                self.resolution = d.resolution;
                self.real_native_output = d.real_native_output;
                self.scaling_mode = d.scaling_mode;
                self.fps_limit_enabled = d.fps_limit_enabled;
                self.frame_rate = d.frame_rate;
                self.sync_interval = d.sync_interval;
                self.even_frame_pacing = d.even_frame_pacing;
                self.gamma = d.gamma;
            }
            "controls" => {
                self.mnk_enabled = d.mnk_enabled;
                self.mouse_native_aim = d.mouse_native_aim;
                self.sensitivity = d.sensitivity;
                self.aim_sensitivity = d.aim_sensitivity;
                self.invert_y = d.invert_y;
                self.menu_mouse = d.menu_mouse;
                self.sprint_mode = d.sprint_mode;
                self.vehicle_camera = d.vehicle_camera;
            }
            "game" => {
                self.language = d.language;
                self.prompt_style = d.prompt_style;
                self.skip_intro = d.skip_intro;
                self.dsp_gain = d.dsp_gain;
                self.dsp_convolve = d.dsp_convolve;
            }
            "launcher" => {
                self.close_on_launch = d.close_on_launch;
                self.update_repo = d.update_repo;
            }
            "advanced" => {
                self.defer_lists = d.defer_lists;
                self.submit_ahead = d.submit_ahead;
                self.allocator = d.allocator;
                self.warm_manifest = d.warm_manifest;
                self.subrender_workers = d.subrender_workers;
                self.pipeline_wait = d.pipeline_wait;
                self.prewarm_all = d.prewarm_all;
                self.cut_pso_preload = d.cut_pso_preload;
                self.warm_siblings = d.warm_siblings;
                self.async_compute = d.async_compute;
                self.shader_replace = d.shader_replace;
                self.perf_overlay = d.perf_overlay;
                self.custom_env = d.custom_env;
            }
            _ => {}
        }
    }

    /// Counts how many settings differ from `Default::default()`.
    pub fn changed_count(&self) -> usize {
        let d = Self::default();
        let flags = [
            self.console != d.console,
            self.window_mode != d.window_mode,
            self.resolution != d.resolution,
            self.real_native_output != d.real_native_output,
            self.fps_limit_enabled != d.fps_limit_enabled,
            self.frame_rate != d.frame_rate,
            self.sync_interval != d.sync_interval,
            self.even_frame_pacing != d.even_frame_pacing,
            self.gamma != d.gamma,
            self.upscaler != d.upscaler,
            self.upscaler_mode != d.upscaler_mode,
            self.upscaler_sharpener != d.upscaler_sharpener,
            self.sharpening != d.sharpening,
            self.draw_scale != d.draw_scale,
            self.crowd_density != d.crowd_density,
            self.traffic_density != d.traffic_density,
            self.frame_generation != d.frame_generation,
            self.frame_generator != d.frame_generator,
            self.ray_tracing != d.ray_tracing,
            self.reflex != d.reflex,
            self.antilag2 != d.antilag2,
            self.texture_detail != d.texture_detail,
            self.stream_budget_mb != d.stream_budget_mb,
            self.card_budget_mb != d.card_budget_mb,
            self.texture_upgrades != d.texture_upgrades,
            self.taa != d.taa,
            self.motion_blur != d.motion_blur,
            self.quality_ultra != d.quality_ultra,
            self.mnk_enabled != d.mnk_enabled,
            self.mouse_native_aim != d.mouse_native_aim,
            self.sensitivity != d.sensitivity,
            self.aim_sensitivity != d.aim_sensitivity,
            self.invert_y != d.invert_y,
            self.menu_mouse != d.menu_mouse,
            self.sprint_mode != d.sprint_mode,
            self.vehicle_camera != d.vehicle_camera,
            self.dsp_gain != d.dsp_gain,
            self.dsp_convolve != d.dsp_convolve,
            self.defer_lists != d.defer_lists,
            self.submit_ahead != d.submit_ahead,
            self.allocator != d.allocator,
            self.warm_manifest != d.warm_manifest,
            self.subrender_workers != d.subrender_workers,
            self.pipeline_wait != d.pipeline_wait,
            self.prewarm_all != d.prewarm_all,
            self.cut_pso_preload != d.cut_pso_preload,
            self.warm_siblings != d.warm_siblings,
            self.async_compute != d.async_compute,
            self.shader_replace != d.shader_replace,
            self.perf_overlay != d.perf_overlay,
            self.custom_env != d.custom_env,
        ];
        flags.into_iter().filter(|&x| x).count()
    }

    pub fn apply_recommended(&mut self, hw: &Hardware, root: &Root) -> String {
        let rec = recommend_for(hw, root);
        self.console = rec.console.to_owned();
        self.window_mode = "borderless".to_owned();
        self.gamma = 15;
        self.fps_limit_enabled = true;
        self.frame_rate = if self.console == "series-s" { 60 } else { 120 };
        if hw.vram_gb >= 10.0 {
            self.resolution = "3840x2160".to_owned();
            self.real_native_output = false;
        } else {
            self.resolution = rec.resolution;
            self.real_native_output = self.resolution == "1920x1080";
        }
        self.texture_detail = rec.texture_detail.to_owned();
        self.stream_budget_mb = rec.stream_budget_mb;
        self.card_budget_mb = "auto".to_owned();
        self.reflex = rec.reflex.to_owned();
        self.antilag2 = rec.antilag2.to_owned();
        self.ray_tracing = rec.ray_tracing.to_owned();
        self.upscaler = rec.upscaler.to_owned();
        self.frame_generation = "off".to_owned();
        self.scaling_mode = if self.real_native_output && self.upscaler == "off" {
            "1/1".to_owned()
        } else {
            "default".to_owned()
        };
        self.taa = "default".to_owned();
        self.quality_ultra = false;
        self.preset = if self.console == "series-x" && self.resolution == "3840x2160" {
            QualityPreset::Quality
        } else {
            QualityPreset::Custom
        };
        // Engine stability + latency defaults
        self.defer_lists = AbTriState::Auto;
        self.submit_ahead = false;
        self.warm_manifest = WarmManifestMode::On;
        self.even_frame_pacing = true;
        rec.summary
    }

    pub fn load(path: &Path) -> Self {
        let mut cfg = Self::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return cfg;
        };
        let map = parse_ini_kv(&text);
        let get = |k: &str| map.get(k).cloned();
        let get_bool = |k: &str, d: bool| match map.get(k).map(String::as_str) {
            Some("1" | "true" | "on" | "yes") => true,
            Some("0" | "false" | "off" | "no") => false,
            _ => d,
        };

        if let Some(v) = get("game_dir") { cfg.game_dir = v; }
        if let Some(v) = get("console") { cfg.console = v; }
        if let Some(v) = get("language") { cfg.language = v; }
        if let Some(v) = get("prompt_style") { cfg.prompt_style = v; }
        cfg.skip_intro = get_bool("skip_intro", cfg.skip_intro);
        cfg.close_on_launch = get_bool("close_on_launch", cfg.close_on_launch);
        if let Some(v) = get("update_repo") { cfg.update_repo = v; }

        if let Some(v) = get("window_mode") { cfg.window_mode = v; }
        if let Some(v) = get("monitor") { cfg.monitor = v; }
        if let Some(v) = get("resolution") { cfg.resolution = v; }
        cfg.real_native_output = get_bool("real_native_output", cfg.real_native_output);
        if let Some(v) = get("scaling_mode") { cfg.scaling_mode = v; }
        cfg.fps_limit_enabled = get_bool("fps_limit_enabled", cfg.fps_limit_enabled);
        if let Some(v) = get("frame_rate").and_then(|s| s.parse::<u32>().ok()) {
            cfg.frame_rate = v.clamp(15, 240);
        }
        if let Some(v) = get("sync_interval") { cfg.sync_interval = v; }
        cfg.even_frame_pacing = get_bool("even_frame_pacing", cfg.even_frame_pacing);
        if let Some(v) = get("gamma").and_then(|s| s.parse::<u32>().ok()) {
            cfg.gamma = v.min(30);
        }

        if let Some(v) = get("preset") { cfg.preset = QualityPreset::from_str(&v); }
        if let Some(v) = get("upscaler") { cfg.upscaler = v; }
        if let Some(v) = get("upscaler_mode") { cfg.upscaler_mode = v; }
        if let Some(v) = get("upscaler_sharpener") { cfg.upscaler_sharpener = v; }
        if let Some(v) = get("fsr_version") { cfg.fsr_version = v; }
        if let Some(v) = get("sharpening") { cfg.sharpening = v; }
        if let Some(v) = get("draw_scale") { cfg.draw_scale = v; }
        if let Some(v) = get("crowd_density") { cfg.crowd_density = v; }
        if let Some(v) = get("traffic_density") { cfg.traffic_density = v; }
        if let Some(v) = get("frame_generation") { cfg.frame_generation = v; }
        if let Some(v) = get("frame_generator") { cfg.frame_generator = v; }
        if let Some(v) = get("fsr_fg_version") { cfg.fsr_fg_version = v; }
        if let Some(v) = get("ray_tracing") { cfg.ray_tracing = v; }
        if let Some(v) = get("reflex") { cfg.reflex = v; }
        if let Some(v) = get("antilag2") { cfg.antilag2 = v; }
        if let Some(v) = get("texture_detail") { cfg.texture_detail = v; }
        if let Some(v) = get("stream_budget_mb") { cfg.stream_budget_mb = v; }
        if let Some(v) = get("card_budget_mb") { cfg.card_budget_mb = v; }
        if let Some(v) = get("texture_upgrades") { cfg.texture_upgrades = v; }
        if let Some(v) = get("taa") { cfg.taa = v; }
        if let Some(v) = get("motion_blur") { cfg.motion_blur = v; }
        cfg.quality_ultra = get_bool("quality_ultra", cfg.quality_ultra);

        cfg.mnk_enabled = get_bool("mnk_enabled", cfg.mnk_enabled);
        cfg.mouse_native_aim = get_bool("mouse_native_aim", cfg.mouse_native_aim);
        if let Some(v) = get("sensitivity") { cfg.sensitivity = v; }
        if let Some(v) = get("aim_sensitivity") { cfg.aim_sensitivity = v; }
        cfg.invert_y = get_bool("invert_y", cfg.invert_y);
        cfg.menu_mouse = get_bool("menu_mouse", cfg.menu_mouse);
        if let Some(v) = get("sprint_mode") { cfg.sprint_mode = v; }
        if let Some(v) = get("vehicle_camera") { cfg.vehicle_camera = v; }

        if let Some(v) = get("dsp_gain") { cfg.dsp_gain = v; }
        cfg.dsp_convolve = get_bool("dsp_convolve", cfg.dsp_convolve);

        if let Some(v) = get("defer_lists") { cfg.defer_lists = AbTriState::from_str(&v); }
        cfg.submit_ahead = get_bool("submit_ahead", cfg.submit_ahead);
        if let Some(v) = get("allocator") { cfg.allocator = AllocatorMode::from_str(&v); }
        if let Some(v) = get("warm_manifest") { cfg.warm_manifest = WarmManifestMode::from_str(&v); }
        if let Some(v) = get("subrender_workers") { cfg.subrender_workers = v; }
        if let Some(v) = get("pipeline_wait") { cfg.pipeline_wait = AbTriState::from_str(&v); }
        if let Some(v) = get("prewarm_all") { cfg.prewarm_all = AbTriState::from_str(&v); }
        cfg.cut_pso_preload = get_bool("cut_pso_preload", cfg.cut_pso_preload);
        cfg.warm_siblings = get_bool("warm_siblings", cfg.warm_siblings);
        if let Some(v) = get("async_compute") { cfg.async_compute = AbTriState::from_str(&v); }
        cfg.shader_replace = get_bool("shader_replace", cfg.shader_replace);
        cfg.perf_overlay = get_bool("perf_overlay", cfg.perf_overlay);
        if let Some(v) = get("custom_env") { cfg.custom_env = v.replace("\\n", "\n"); }
        cfg
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let b = |v: bool| if v { "1" } else { "0" };
        let custom = self.custom_env.replace(['\r', '\n'], "\\n");
        let lines = [
            "; Kaixabank Launcher configuration".to_owned(),
            "[kaixabank]".to_owned(),
            format!("game_dir = {}", self.game_dir),
            format!("console = {}", self.console),
            format!("language = {}", self.language),
            format!("prompt_style = {}", self.prompt_style),
            format!("skip_intro = {}", b(self.skip_intro)),
            format!("close_on_launch = {}", b(self.close_on_launch)),
            format!("update_repo = {}", self.update_repo),
            format!("window_mode = {}", self.window_mode),
            format!("monitor = {}", self.monitor),
            format!("resolution = {}", self.resolution),
            format!("real_native_output = {}", b(self.real_native_output)),
            format!("scaling_mode = {}", self.scaling_mode),
            format!("fps_limit_enabled = {}", b(self.fps_limit_enabled)),
            format!("frame_rate = {}", self.frame_rate),
            format!("sync_interval = {}", self.sync_interval),
            format!("even_frame_pacing = {}", b(self.even_frame_pacing)),
            format!("gamma = {}", self.gamma),
            format!("preset = {}", self.preset.as_str()),
            format!("upscaler = {}", self.upscaler),
            format!("upscaler_mode = {}", self.upscaler_mode),
            format!("upscaler_sharpener = {}", self.upscaler_sharpener),
            format!("fsr_version = {}", self.fsr_version),
            format!("sharpening = {}", self.sharpening),
            format!("draw_scale = {}", self.draw_scale),
            format!("crowd_density = {}", self.crowd_density),
            format!("traffic_density = {}", self.traffic_density),
            format!("frame_generation = {}", self.frame_generation),
            format!("frame_generator = {}", self.frame_generator),
            format!("fsr_fg_version = {}", self.fsr_fg_version),
            format!("ray_tracing = {}", self.ray_tracing),
            format!("reflex = {}", self.reflex),
            format!("antilag2 = {}", self.antilag2),
            format!("texture_detail = {}", self.texture_detail),
            format!("stream_budget_mb = {}", self.stream_budget_mb),
            format!("card_budget_mb = {}", self.card_budget_mb),
            format!("texture_upgrades = {}", self.texture_upgrades),
            format!("taa = {}", self.taa),
            format!("motion_blur = {}", self.motion_blur),
            format!("quality_ultra = {}", b(self.quality_ultra)),
            format!("mnk_enabled = {}", b(self.mnk_enabled)),
            format!("mouse_native_aim = {}", b(self.mouse_native_aim)),
            format!("sensitivity = {}", self.sensitivity),
            format!("aim_sensitivity = {}", self.aim_sensitivity),
            format!("invert_y = {}", b(self.invert_y)),
            format!("menu_mouse = {}", b(self.menu_mouse)),
            format!("sprint_mode = {}", self.sprint_mode),
            format!("vehicle_camera = {}", self.vehicle_camera),
            format!("dsp_gain = {}", self.dsp_gain),
            format!("dsp_convolve = {}", b(self.dsp_convolve)),
            format!("defer_lists = {}", self.defer_lists.as_str()),
            format!("submit_ahead = {}", b(self.submit_ahead)),
            format!("allocator = {}", self.allocator.as_str()),
            format!("warm_manifest = {}", self.warm_manifest.as_str()),
            format!("subrender_workers = {}", self.subrender_workers),
            format!("pipeline_wait = {}", self.pipeline_wait.as_str()),
            format!("prewarm_all = {}", self.prewarm_all.as_str()),
            format!("cut_pso_preload = {}", b(self.cut_pso_preload)),
            format!("warm_siblings = {}", b(self.warm_siblings)),
            format!("async_compute = {}", self.async_compute.as_str()),
            format!("shader_replace = {}", b(self.shader_replace)),
            format!("perf_overlay = {}", b(self.perf_overlay)),
            format!("custom_env = {custom}"),
        ];
        std::fs::write(path, format!("{}\r\n", lines.join("\r\n")))?;
        Ok(())
    }
}

pub const ULTRA_KEYS: &[&str] = &[
    "directional_shadow_quality",
    "global_illumination_quality",
    "lighting_quality",
    "local_shadow_quality",
    "mirror_quality",
    "particle_quality",
    "reflection_quality",
    "subsurface_scatter_quality",
    "tessellation",
    "volumetrics_quality",
    "water_quality",
    "alpha_transmission",
    "bvh_quality",
    "decal_quality",
    "deepsurface_quality",
    "fur_display_quality",
    "hair_gpu_memory_budget",
    "hair_simulation_quality",
    "texture_streaming_quality",
    "ped_max_texture_quality",
    "ped_prop_max_texture_quality",
    "pom_quality",
    "rt_directional_shadows",
    "rt_local_shadows",
    "shadow_alpha_shadow_quality",
    "shadow_grass_shadows",
    "shadow_soft_shadows",
    "tree_quality",
    "imposter_quality",
    "vehicle_max_texture_quality",
    "volumetrics_lighting_quality",
    "water_lighting_quality",
    "water_simulation_quality",
    "water_surface_wave_sim_quality",
    "water_tessellation_quality",
    "weapon_max_texture_quality",
    "timecycle_quality",
];

pub fn parse_ini_kv(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with([';', '#', '[']) {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else { continue };
        let v = v.split([';', '#']).next().unwrap_or("").trim();
        map.insert(k.trim().to_owned(), v.to_owned());
    }
    map
}

pub fn set_ini_key(text: &str, key: &str, value: &str, section: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let replacement = format!("{key} = {value}");
    if let Some(pos) = lines.iter().rposition(|l| {
        let t = l.trim();
        !t.starts_with([';', '#', '['])
            && t.split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
    }) {
        lines[pos] = replacement;
        return format!("{}\r\n", lines.join("\r\n"));
    }

    let header = format!("[{section}]");
    if let Some(start) = lines.iter().position(|l| l.trim().eq_ignore_ascii_case(&header)) {
        let end = lines[start + 1..]
            .iter()
            .position(|l| l.trim().starts_with('['))
            .map_or(lines.len(), |n| start + 1 + n);
        let insert_at = (start + 1..end)
            .rev()
            .find(|&i| {
                let t = lines[i].trim();
                !t.is_empty() && !t.starts_with([';', '#'])
            })
            .map_or(start + 1, |i| i + 1);
        lines.insert(insert_at, replacement);
    } else {
        if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        lines.push(header);
        lines.push(replacement);
    }
    format!("{}\r\n", lines.join("\r\n"))
}

pub fn title_settings_dir(root: &Root, game_dir: &str) -> PathBuf {
    root.data_dir().join(read_title_id(game_dir))
}

use std::path::PathBuf;

pub fn settings_ini_path(root: &Root, game_dir: &str) -> PathBuf {
    title_settings_dir(root, game_dir).join("settings.ini")
}

pub fn written_record_path(root: &Root, game_dir: &str) -> PathBuf {
    title_settings_dir(root, game_dir).join("launcher_written.ini")
}

/// Computes `(key, value, section)` pairs that the launcher manages in `settings.ini`.
pub fn desired_settings_entries(cfg: &LauncherConfig, current_settings: &str) -> Vec<(String, String, &'static str)> {
    let mut out = Vec::new();

    // Note: `resolution` is When::Start (passed via LARP_RESOLUTION), so settings.ini keeps `default`
    // to prevent benign runtime warnings.
    out.push(("resolution".into(), "default".into(), "picture"));

    // Always write explicit frame_rate in settings.ini (120 Series X / 60 Series S default)
    // so the title never falls back to a 30 FPS console cap.
    let console_default_fps = if cfg.console == "series-s" { "60" } else { "120" };
    let ini_fps = if cfg.fps_limit_enabled && matches!(cfg.frame_rate, 30 | 40 | 60 | 120) {
        cfg.frame_rate.to_string()
    } else {
        console_default_fps.to_owned()
    };
    out.push(("frame_rate".into(), ini_fps, "picture"));
    out.push(("upscaler".into(), cfg.upscaler.clone(), "picture"));
    out.push(("upscaler_mode".into(), cfg.upscaler_mode.clone(), "picture"));
    out.push(("upscaler_sharpening".into(), cfg.resolved_sharpening(), "picture"));
    out.push((
        "upscaler_sharpener".into(),
        if cfg.upscaler_sharpener.eq_ignore_ascii_case("rcas") {
            "default".to_owned()
        } else {
            cfg.upscaler_sharpener.clone()
        },
        "picture",
    ));
    out.push((
        "draw_scale".into(),
        if cfg.draw_scale == "100%" { "default".to_owned() } else { cfg.draw_scale.clone() },
        "picture",
    ));
    out.push((
        "crowd_density".into(),
        if cfg.crowd_density == "100%" { "default".to_owned() } else { cfg.crowd_density.clone() },
        "picture",
    ));
    out.push((
        "traffic_density".into(),
        if cfg.traffic_density == "100%" { "default".to_owned() } else { cfg.traffic_density.clone() },
        "picture",
    ));
    out.push(("frame_generation".into(), cfg.frame_generation.clone(), "picture"));
    out.push(("frame_generator".into(), cfg.frame_generator.clone(), "picture"));
    out.push(("vehicle_camera".into(), cfg.vehicle_camera.clone(), "picture"));
    out.push(("ray_tracing".into(), cfg.ray_tracing.clone(), "picture"));
    out.push(("reflex".into(), cfg.reflex.clone(), "picture"));
    out.push(("antilag2".into(), cfg.antilag2.clone(), "picture"));
    out.push(("texture_detail".into(), cfg.texture_detail.clone(), "picture"));
    out.push(("scaling_mode".into(), cfg.scaling_mode.clone(), "picture"));
    out.push(("taa".into(), cfg.taa.clone(), "picture"));
    out.push(("motion_blur".into(), cfg.motion_blur.clone(), "picture"));
    out.push(("gamma".into(), if cfg.gamma == 15 { "default".into() } else { cfg.gamma.to_string() }, "picture"));
    out.push(("sync_interval".into(), cfg.sync_interval.clone(), "picture"));
    out.push(("max_tex_upgrades_per_frame".into(), cfg.texture_upgrades.clone(), "untested"));

    let cur_map = parse_ini_kv(current_settings);
    for &k in ULTRA_KEYS {
        if cfg.quality_ultra {
            out.push((k.to_owned(), "ultra".to_owned(), "untested"));
        } else if cur_map.get(k).is_some_and(|v| v.eq_ignore_ascii_case("ultra")) {
            out.push((k.to_owned(), "default".to_owned(), "untested"));
        }
    }

    out
}

/// Pulls changes made via in-game F10 overlay since the launcher's last write.
pub fn pull_f10_changes(cfg: &mut LauncherConfig, root: &Root) -> bool {
    let settings_path = settings_ini_path(root, &cfg.game_dir);
    let record_path = written_record_path(root, &cfg.game_dir);
    let (Ok(settings_text), Ok(record_text)) = (
        std::fs::read_to_string(settings_path),
        std::fs::read_to_string(record_path),
    ) else {
        return false;
    };
    let cur = parse_ini_kv(&settings_text);
    let prev = parse_ini_kv(&record_text);
    let mut changed = false;

    let changed_key = |k: &str| -> Option<String> {
        let was = prev.get(k)?;
        let now = cur.get(k)?;
        (!was.eq_ignore_ascii_case(now)).then(|| now.clone())
    };

    if let Some(v) = changed_key("upscaler") {
        cfg.upscaler = v;
        changed = true;
    }
    if let Some(v) = changed_key("upscaler_mode") {
        cfg.upscaler_mode = v;
        changed = true;
    }
    if let Some(v) = changed_key("upscaler_sharpening") {
        cfg.sharpening = v;
        changed = true;
    }
    if let Some(v) = changed_key("upscaler_sharpener") {
        cfg.upscaler_sharpener = if v.eq_ignore_ascii_case("default") { "rcas".to_owned() } else { v };
        changed = true;
    }
    if let Some(v) = changed_key("draw_scale") {
        cfg.draw_scale = if v.eq_ignore_ascii_case("default") { "100%".to_owned() } else { v };
        changed = true;
    }
    if let Some(v) = changed_key("crowd_density") {
        cfg.crowd_density = if v.eq_ignore_ascii_case("default") { "100%".to_owned() } else { v };
        changed = true;
    }
    if let Some(v) = changed_key("traffic_density") {
        cfg.traffic_density = if v.eq_ignore_ascii_case("default") { "100%".to_owned() } else { v };
        changed = true;
    }
    if let Some(v) = changed_key("frame_generation") {
        cfg.frame_generation = v;
        changed = true;
    }
    if let Some(v) = changed_key("frame_generator") {
        cfg.frame_generator = v;
        changed = true;
    }
    if let Some(v) = changed_key("ray_tracing") {
        cfg.ray_tracing = v;
        changed = true;
    }
    if let Some(v) = changed_key("reflex") {
        cfg.reflex = v;
        changed = true;
    }
    if let Some(v) = changed_key("antilag2") {
        cfg.antilag2 = v;
        changed = true;
    }
    if let Some(v) = changed_key("texture_detail") {
        cfg.texture_detail = v;
        changed = true;
    }
    if let Some(v) = changed_key("vehicle_camera") {
        cfg.vehicle_camera = v;
        changed = true;
    }
    if let Some(v) = changed_key("sync_interval") {
        cfg.sync_interval = v;
        changed = true;
    }
    if let Some(v) = changed_key("gamma") {
        if v.eq_ignore_ascii_case("default") {
            cfg.gamma = 15;
            changed = true;
        } else if let Ok(g) = v.parse::<u32>() {
            cfg.gamma = g.min(30);
            changed = true;
        }
    }
    if let Some(v) = changed_key("frame_rate") {
        if let Ok(fps) = v.parse::<u32>() {
            cfg.fps_limit_enabled = true;
            cfg.frame_rate = fps.clamp(15, 240);
            changed = true;
        } else if v.eq_ignore_ascii_case("default") {
            cfg.fps_limit_enabled = false;
            changed = true;
        }
    }
    if changed {
        cfg.preset = QualityPreset::Custom;
    }
    changed
}

/// Writes only changed/missing settings into `data\<TitleId>\settings.ini`,
/// preserving existing F10 tweaks and comments, and records `launcher_written.ini`.
pub fn sync_to_settings_ini(cfg: &LauncherConfig, root: &Root) -> Result<()> {
    let dir = title_settings_dir(root, &cfg.game_dir);
    std::fs::create_dir_all(&dir)?;

    let settings_path = settings_ini_path(root, &cfg.game_dir);
    let record_path = written_record_path(root, &cfg.game_dir);

    let mut text = std::fs::read_to_string(&settings_path).unwrap_or_else(|_| {
        "; Kaixabank game settings (live-editable in-game with F10)\r\n[picture]\r\n\r\n[untested]\r\n".to_owned()
    });
    let prev_record = std::fs::read_to_string(&record_path).unwrap_or_default();
    let prev_map = parse_ini_kv(&prev_record);
    let cur_map = parse_ini_kv(&text);

    let entries = desired_settings_entries(cfg, &text);
    for (k, v, sec) in &entries {
        let should_write = prev_map.get(k).map(String::as_str) != Some(v.as_str())
            || !cur_map.contains_key(k);
        if should_write {
            text = set_ini_key(&text, k, v, sec);
        }
    }
    std::fs::write(&settings_path, text)?;

    let mut rec = String::from("; Last values written by Kaixabank Launcher (used to preserve F10 live changes)\r\n");
    for (k, v, _) in &entries {
        rec.push_str(&format!("{k} = {v}\r\n"));
    }
    std::fs::write(&record_path, rec)?;

    // Ensure and sync bindings.ini if enabled
    sync_bindings_ini(cfg, root)?;
    Ok(())
}

pub fn sync_bindings_ini(cfg: &LauncherConfig, root: &Root) -> Result<()> {
    let target = root.bindings_file();
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if !target.is_file() {
        if let Some(src) = &root.bindings_template
            && src.is_file()
        {
            std::fs::copy(src, &target)?;
        } else {
            return Ok(());
        }
    }
    let mut text = std::fs::read_to_string(&target)?;
    text = set_ini_key(&text, "Sensitivity", &cfg.sensitivity, "");
    text = set_ini_key(&text, "NativeAim", if cfg.mouse_native_aim { "1" } else { "0" }, "");
    text = set_ini_key(&text, "AimSensitivity", &cfg.aim_sensitivity, "");
    text = set_ini_key(&text, "InvertY", if cfg.invert_y { "1" } else { "0" }, "");
    text = set_ini_key(&text, "MenuMouse", if cfg.menu_mouse { "1" } else { "0" }, "");
    text = set_ini_key(&text, "SprintMode", &cfg.sprint_mode, "");
    std::fs::write(&target, text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_preset_keeps_benchmark_fidelity_invariants() {
        let mut cfg = LauncherConfig::default();
        assert_eq!(cfg.gamma, 15);
        assert!(!cfg.submit_ahead);
        assert_eq!(cfg.window_mode, "borderless");
        assert_eq!(cfg.frame_rate, 120);
        assert_eq!(cfg.resolution, "auto");

        cfg.upscaler = "fsr".into();
        cfg.frame_generation = "2x".into();
        cfg.ray_tracing = "off".into();
        cfg.apply_preset(QualityPreset::Quality, false);
        assert_eq!(cfg.console, "series-x");
        assert_eq!(cfg.upscaler, "fsr");
        assert_eq!(cfg.upscaler_mode, "quality");
        assert_eq!(cfg.draw_scale, "100%");
        assert_eq!(cfg.crowd_density, "100%");
        assert_eq!(cfg.traffic_density, "100%");
        assert_eq!(cfg.ray_tracing, "full");
        assert_eq!(cfg.texture_detail, "full");
        assert!(!cfg.cut_pso_preload);
        assert!(!cfg.warm_siblings);

        cfg.apply_preset(QualityPreset::Performance, false);
        assert_eq!(cfg.upscaler_mode, "balanced");
        assert_eq!(cfg.draw_scale, "70%");
        assert_eq!(cfg.crowd_density, "50%");
        assert_eq!(cfg.matching_preset(false), QualityPreset::Performance);

        cfg.draw_scale = "90%".into();
        assert_eq!(cfg.matching_preset(false), QualityPreset::Custom);
    }

    #[test]
    fn explicit_frame_rate_is_always_written_for_series_x_and_series_s() {
        let mut cfg_x = LauncherConfig::default();
        let entries_x = desired_settings_entries(&cfg_x, "");
        assert!(entries_x.iter().any(|(k, v, _)| k == "frame_rate" && v == "120"));

        cfg_x.console = "series-s".to_owned();
        cfg_x.fps_limit_enabled = false;
        let entries_s = desired_settings_entries(&cfg_x, "");
        assert!(entries_s.iter().any(|(k, v, _)| k == "frame_rate" && v == "60"));
    }

    #[test]
    fn f10_changes_are_pulled_back_into_launcher_config() {
        let tmp = std::env::temp_dir().join(format!("kaixabank-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("bin")).unwrap();
        std::fs::write(tmp.join("bin").join("kaixabank.exe"), b"").unwrap();
        let root = Root::at(&tmp);

        let mut cfg = LauncherConfig::default();
        sync_to_settings_ini(&cfg, &root).unwrap();

        let sp = settings_ini_path(&root, "");
        let txt = std::fs::read_to_string(&sp).unwrap();
        let updated = set_ini_key(&txt, "ray_tracing", "reduced", "picture");
        std::fs::write(&sp, updated).unwrap();

        assert!(pull_f10_changes(&mut cfg, &root));
        assert_eq!(cfg.ray_tracing, "reduced");
        assert_eq!(cfg.preset, QualityPreset::Custom);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
