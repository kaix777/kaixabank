//! Kaixabank Launcher native GUI built with `eframe`/`egui` (zero WebView2 dependencies).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Margin, RichText, Stroke, StrokeKind, Vec2,
    pos2, vec2,
};

use crate::config::{
    AbTriState, AllocatorMode, LauncherConfig, QualityPreset, WarmManifestMode, pull_f10_changes,
    settings_ini_path, sync_to_settings_ini,
};
use crate::deps::{self, SdkHealth, SdkId, SdkSnapshot, UpdateCheck};
use crate::paths::{
    self, GameExeStatus, Root, check_game_dir, folder_size_bytes, format_bytes, open_in_explorer,
    open_url, pick_folder, read_title_id,
};
use crate::play::{self, PrecompileControl};
use crate::system::{GpuVendor, Hardware, SUPPORTED_RES};
use crate::texts::{UiLang, pick};

mod theme {
    use eframe::egui::Color32;

    pub const BG_CANVAS: Color32 = Color32::from_rgb(11, 14, 20);
    pub const BG_RAIL: Color32 = Color32::from_rgb(16, 21, 30);
    pub const BG_CARD: Color32 = Color32::from_rgb(22, 29, 42);
    pub const BG_FIELD: Color32 = Color32::from_rgb(28, 37, 54);
    pub const BORDER: Color32 = Color32::from_rgb(40, 52, 74);
    pub const ACCENT: Color32 = Color32::from_rgb(0, 180, 216);
    pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(38, 203, 235);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(100, 116, 139);
    pub const GOOD: Color32 = Color32::from_rgb(16, 185, 129);
    pub const WARN: Color32 = Color32::from_rgb(245, 158, 11);
    pub const BAD: Color32 = Color32::from_rgb(239, 68, 68);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Game,
    Display,
    Quality,
    Controls,
    Options,
    Advanced,
    Mods,
    Tools,
}

impl Tab {
    pub const ALL: [Tab; 8] = [
        Tab::Game,
        Tab::Display,
        Tab::Quality,
        Tab::Controls,
        Tab::Options,
        Tab::Advanced,
        Tab::Mods,
        Tab::Tools,
    ];

    fn title(self, lang: UiLang) -> &'static str {
        match self {
            Self::Game => pick(lang, "Game", "Juego"),
            Self::Display => pick(lang, "Display", "Pantalla"),
            Self::Quality => pick(lang, "Quality", "Calidad"),
            Self::Controls => pick(lang, "Controls", "Controles"),
            Self::Options => pick(lang, "Game options", "Opciones"),
            Self::Advanced => pick(lang, "Advanced (A/B)", "Avanzado (A/B)"),
            Self::Mods => pick(lang, "Mods", "Mods"),
            Self::Tools => pick(lang, "Tools & SDKs", "Herramientas"),
        }
    }
}

enum BgEvent {
    Progress(String),
    SdkDone(SdkId, Result<(), String>),
    PrecompileDone(Result<String, String>),
    UpdateDone(UpdateCheck),
}

pub struct KaixabankApp {
    root: Root,
    cfg: LauncherConfig,
    hw: Hardware,
    sdks: SdkSnapshot,
    tab: Tab,
    banner: Option<(String, bool)>,
    busy_label: Option<String>,
    bg_rx: Option<Receiver<BgEvent>>,
    last_cache_scan: Instant,
    cache_sizes: (u64, u64, u64),
    runtime_running: bool,
    running_child: Option<(std::process::Child, std::path::PathBuf)>,
    precompile_ctrl: Option<Arc<PrecompileControl>>,
    last_proc_check: Instant,
    update_info: Option<UpdateCheck>,
    shader_replace_count: usize,
}

impl KaixabankApp {
    pub fn new(root: Root, forced_tab: Option<usize>) -> Self {
        let mut cfg = LauncherConfig::load(&root.ini_path());
        pull_f10_changes(&mut cfg, &root);
        let hw = Hardware::probe();
        let sdks = SdkSnapshot::probe(&root, false);
        let tab = forced_tab
            .and_then(|i| Tab::ALL.get(i).copied())
            .unwrap_or(Tab::Game);
        let shader_replace_count = count_files(root.shader_replace_dir.as_deref());
        let cache_sizes = scan_cache_sizes(&root);

        Self {
            root,
            cfg,
            hw,
            sdks,
            tab,
            banner: None,
            busy_label: None,
            bg_rx: None,
            last_cache_scan: Instant::now(),
            cache_sizes,
            runtime_running: paths::is_runtime_running(),
            running_child: None,
            precompile_ctrl: None,
            last_proc_check: Instant::now(),
            update_info: None,
            shader_replace_count,
        }
    }

    fn lang(&self) -> UiLang {
        UiLang::resolve(&self.cfg.language)
    }

    fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save(&self.root.ini_path()) {
            self.banner = Some((format!("Failed to save launcher.ini: {e}"), true));
        }
    }

    fn refresh_caches(&mut self) {
        self.cache_sizes = scan_cache_sizes(&self.root);
        self.last_cache_scan = Instant::now();
    }

    fn poll_bg(&mut self) {
        let mut done = false;
        let mut refreshed_sdk = false;
        let mut refreshed_cache = false;
        if let Some(rx) = &self.bg_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    BgEvent::Progress(msg) => self.busy_label = Some(msg),
                    BgEvent::SdkDone(id, res) => {
                        done = true;
                        refreshed_sdk = true;
                        self.banner = Some(match res {
                            Ok(()) => (format!("{} installed and SHA-256 verified.", id.title()), false),
                            Err(e) => (format!("{} failed: {e}", id.title()), true),
                        });
                    }
                    BgEvent::PrecompileDone(res) => {
                        done = true;
                        refreshed_cache = true;
                        self.precompile_ctrl = None;
                        self.runtime_running = paths::is_runtime_running();
                        self.banner = Some(match res {
                            Ok(summary) => (format!("Shader precompile finished. {summary}"), false),
                            Err(e) => (format!("Precompile failed: {e}"), true),
                        });
                    }
                    BgEvent::UpdateDone(info) => {
                        done = true;
                        self.banner = Some((info.message.clone(), false));
                        self.update_info = Some(info);
                    }
                }
            }
        }
        if done {
            self.busy_label = None;
            self.bg_rx = None;
        }
        if refreshed_sdk {
            self.sdks = SdkSnapshot::probe(&self.root, true);
        }
        if refreshed_cache {
            self.refresh_caches();
        }
    }

    fn start_sdk_download(&mut self, id: SdkId) {
        if self.bg_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let bin_dir = self.root.bin_dir.clone();
        self.busy_label = Some(format!("Downloading {}...", id.title()));
        self.bg_rx = Some(rx);
        std::thread::spawn(move || {
            let res = deps::install_sdk(&bin_dir, id, |msg| {
                let _ = tx.send(BgEvent::Progress(msg));
            })
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(BgEvent::SdkDone(id, res));
        });
    }

    fn start_precompile(&mut self) {
        if self.bg_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctrl = Arc::new(PrecompileControl::new());
        let ctrl_bg = Arc::clone(&ctrl);
        let root = self.root.clone();
        let cfg = self.cfg.clone();
        self.busy_label = Some("Precompiling shaders & pipelines...".to_owned());
        self.precompile_ctrl = Some(ctrl);
        self.bg_rx = Some(rx);
        std::thread::spawn(move || {
            let res = play::precompile_shaders_streaming(&root, &cfg, &ctrl_bg, |line| {
                let _ = tx.send(BgEvent::Progress(line));
            })
            .map_err(|e| play::strip_ansi(&format!("{e:#}")));
            let _ = tx.send(BgEvent::PrecompileDone(res));
        });
    }

    fn start_update_check(&mut self) {
        if self.bg_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let repo = self.cfg.update_repo.clone();
        let ver = self.root.version.clone();
        self.busy_label = Some("Checking GitHub Releases...".to_owned());
        self.bg_rx = Some(rx);
        std::thread::spawn(move || {
            let info = deps::check_github_release(&repo, &ver);
            let _ = tx.send(BgEvent::UpdateDone(info));
        });
    }

    fn launch_game(&mut self, ctx: &egui::Context) {
        if self.runtime_running {
            self.banner = Some(("kaixabank.exe is already running.".to_owned(), true));
            return;
        }
        match play::build_launch_plan(&self.root, &self.cfg, &self.sdks)
            .and_then(|plan| play::spawn_game(&plan, &self.root.logs_dir()))
        {
            Ok((child, log_path)) => {
                self.runtime_running = true;
                self.running_child = Some((child, log_path));
                self.banner = Some(("Kaixabank runtime started (logs\\last_run.log).".to_owned(), false));
                if self.cfg.close_on_launch {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                self.banner = Some((format!("{e:#}"), true));
            }
        }
    }

    fn poll_running_child(&mut self) {
        let Some((child, log_path)) = self.running_child.as_mut() else {
            return;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                let log = log_path.clone();
                self.running_child = None;
                self.runtime_running = paths::is_runtime_running();
                if !status.success() {
                    let tail = play::read_last_error_lines(&log, 3);
                    let code = status
                        .code()
                        .map_or_else(|| "terminated".to_owned(), |c| format!("exit {c}"));
                    let msg = if tail.is_empty() {
                        format!("kaixabank.exe exited unexpectedly ({code}). Check logs\\last_run.log.")
                    } else {
                        format!("kaixabank.exe failed ({code}): {tail}")
                    };
                    self.banner = Some((msg, true));
                } else {
                    self.banner = Some(("Kaixabank runtime closed cleanly.".to_owned(), false));
                }
            }
            Ok(None) => {
                self.runtime_running = true;
            }
            Err(_) => {
                self.running_child = None;
                self.runtime_running = paths::is_runtime_running();
            }
        }
    }
}

impl eframe::App for KaixabankApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_bg();
        self.poll_running_child();
        if self.last_proc_check.elapsed() >= Duration::from_secs(2) {
            if self.running_child.is_none() {
                self.runtime_running = paths::is_runtime_running();
            }
            self.last_proc_check = Instant::now();
        }
        if self.last_cache_scan.elapsed() >= Duration::from_secs(6) {
            self.refresh_caches();
        }
        if self.bg_rx.is_some() || self.running_child.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        let lang = self.lang();

        // Top command bar
        egui::Panel::top("kaixabank_header")
            .frame(
                Frame::new()
                    .fill(theme::BG_RAIL)
                    .inner_margin(Margin::symmetric(16, 10))
                    .stroke(Stroke::new(1.0, theme::BORDER)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    paint_logo(ui);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("KAIXABANK")
                                    .size(18.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            badge(
                                ui,
                                &format!("v{}", self.root.version),
                                Color32::from_rgb(15, 58, 74),
                                theme::ACCENT_BRIGHT,
                            );
                            if self.cfg.preset == QualityPreset::NativeSeriesX {
                                badge(
                                    ui,
                                    "1:1 SERIES X FIDELITY",
                                    Color32::from_rgb(12, 56, 42),
                                    theme::GOOD,
                                );
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} ({:.1} GB)  •  {}  •  {}",
                                self.hw.gpu_name,
                                self.hw.vram_gb,
                                match self.hw.rebar {
                                    Some(true) => "ReBAR: ON",
                                    Some(false) => "ReBAR: OFF",
                                    None => "ReBAR: N/A",
                                },
                                format!("{}x{} @ {}Hz", self.hw.primary_w, self.hw.primary_h, self.hw.primary_hz)
                            ))
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(pick(lang, "Recommended", "Recomendados"))
                            .clicked()
                        {
                            let summary = self.cfg.apply_recommended(&self.hw, &self.root);
                            self.save_cfg();
                            self.banner = Some((format!("Applied: {summary}"), false));
                        }
                        ui.add_space(6.0);
                        let cur_lang = self.cfg.language.clone();
                        egui::ComboBox::from_id_salt("hdr_lang")
                            .width(84.0)
                            .selected_text(match cur_lang.as_str() {
                                "es" => "Español",
                                "en" => "English",
                                _ => "Auto",
                            })
                            .show_ui(ui, |ui| {
                                for (val, lbl) in [("auto", "Auto"), ("en", "English"), ("es", "Español")] {
                                    if ui.selectable_value(&mut self.cfg.language, val.to_owned(), lbl).clicked() {
                                        self.save_cfg();
                                    }
                                }
                            });
                    });
                });
            });

        // Bottom sticky launch bar
        egui::Panel::bottom("kaixabank_footer")
            .frame(
                Frame::new()
                    .fill(theme::BG_RAIL)
                    .inner_margin(Margin::symmetric(16, 10))
                    .stroke(Stroke::new(1.0, theme::BORDER)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let game_ok = check_game_dir(&self.cfg.game_dir) == GameExeStatus::Ready;
                    let engine_ok = self.root.runtime_available();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let console_lbl = if self.cfg.console == "series-s" {
                                "Xbox Series S"
                            } else {
                                "Xbox Series X"
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{console_lbl}  •  {}  •  Upscaler: {}  •  FG: {}  •  RT: {}",
                                    self.cfg.resolution,
                                    self.cfg.upscaler,
                                    self.cfg.frame_generation,
                                    self.cfg.ray_tracing
                                ))
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                            );
                        });
                        if let Some(busy) = &self.busy_label {
                            ui.label(RichText::new(busy).size(11.5).color(theme::ACCENT_BRIGHT));
                        } else if let Some((msg, is_err)) = &self.banner {
                            ui.label(
                                RichText::new(msg)
                                    .size(11.5)
                                    .color(if *is_err { theme::BAD } else { theme::GOOD }),
                            );
                        } else if !game_ok {
                            ui.label(
                                RichText::new(pick(
                                    lang,
                                    "Select the folder containing game_scarlett_master.exe to play.",
                                    "Selecciona la carpeta con game_scarlett_master.exe para jugar.",
                                ))
                                .size(11.5)
                                .color(theme::WARN),
                            );
                        } else if !self.sdks.has_agility() {
                            ui.label(
                                RichText::new(pick(
                                    lang,
                                    "D3D12 Agility SDK missing in bin\\D3D12\\ — click Download on Game tab.",
                                    "Falta D3D12 Agility SDK en bin\\D3D12\\ — descárgalo en Juego.",
                                ))
                                .size(11.5)
                                .color(theme::WARN),
                            );
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let precompile_active = self
                            .precompile_ctrl
                            .as_ref()
                            .is_some_and(|c| !c.is_canceled());
                        if self.runtime_running || precompile_active {
                            let stop_btn = egui::Button::new(
                                RichText::new(pick(lang, "  STOP  ", "  DETENER  "))
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(theme::BAD)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(168.0, 36.0));
                            if ui.add(stop_btn).clicked() {
                                if let Some(ctrl) = self.precompile_ctrl.take() {
                                    match ctrl.cancel() {
                                        Ok(_) => {
                                            self.bg_rx = None;
                                            self.busy_label = None;
                                            self.runtime_running = paths::is_runtime_running();
                                            self.refresh_caches();
                                            self.banner = Some((
                                                pick(
                                                    lang,
                                                    "Shader precompilation stopped.",
                                                    "Precompilación de shaders detenida.",
                                                )
                                                .to_owned(),
                                                false,
                                            ));
                                        }
                                        Err(e) => {
                                            self.precompile_ctrl = Some(ctrl);
                                            self.banner = Some((format!("{e:#}"), true));
                                        }
                                    }
                                } else {
                                    let pid = self.running_child.as_ref().map(|(c, _)| c.id());
                                    match play::stop_running_instance(pid) {
                                        Ok(()) => {
                                            self.banner = Some((
                                                pick(
                                                    lang,
                                                    "Stop signal sent cleanly (flushing pipeline caches)...",
                                                    "Señal de parada enviada (guardando cachés de pipelines)...",
                                                )
                                                .to_owned(),
                                                false,
                                            ));
                                        }
                                        Err(e) => {
                                            self.banner = Some((format!("{e:#}"), true));
                                        }
                                    }
                                }
                            }
                        } else {
                            let can_play = game_ok && engine_ok && self.bg_rx.is_none();
                            let play_btn = egui::Button::new(
                                RichText::new(pick(lang, "  PLAY KAIXABANK  ", "  JUGAR KAIXABANK  "))
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::from_rgb(8, 12, 18)),
                            )
                            .fill(if can_play { theme::ACCENT } else { theme::TEXT_DIM })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(168.0, 36.0));
                            if ui.add_enabled(can_play, play_btn).clicked() {
                                self.launch_game(&ctx);
                            }
                        }
                        ui.add_space(10.0);
                        if ui
                            .checkbox(
                                &mut self.cfg.close_on_launch,
                                pick(lang, "Close on play", "Cerrar al jugar"),
                            )
                            .changed()
                        {
                            self.save_cfg();
                        }
                    });
                });
            });

        // Left navigation rail
        egui::Panel::left("kaixabank_sidebar")
            .exact_size(196.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme::BG_RAIL)
                    .inner_margin(Margin::symmetric(10, 12))
                    .stroke(Stroke::new(1.0, theme::BORDER)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for t in Tab::ALL {
                    let active = self.tab == t;
                    let fill = if active {
                        Color32::from_rgb(20, 44, 62)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if active {
                        Stroke::new(1.0, theme::ACCENT)
                    } else {
                        Stroke::NONE
                    };
                    let text_col = if active {
                        theme::ACCENT_BRIGHT
                    } else {
                        theme::TEXT_MUTED
                    };
                    let resp = Frame::new()
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(t.title(lang)).size(13.5).strong().color(text_col));
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        self.tab = t;
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(Align::LEFT), |ui| {
                    let total_cache = self.cache_sizes.0 + self.cache_sizes.1 + self.cache_sizes.2;
                    card(ui, |ui| {
                        ui.label(
                            RichText::new(pick(lang, "QUICK TELEMETRY", "ESTADO RÁPIDO"))
                                .size(10.5)
                                .strong()
                                .color(theme::TEXT_DIM),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("Cache: {}", format_bytes(total_cache)))
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Allocator: {}",
                                match self.cfg.allocator {
                                    AllocatorMode::System => "System",
                                    AllocatorMode::Mimalloc => "mimalloc",
                                }
                            ))
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(format!("Threads: {}", self.hw.cpu_threads))
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });
            });

        // Main central workspace
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(Margin::symmetric(18, 14)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.tab {
                        Tab::Game => self.draw_game_tab(ui, lang),
                        Tab::Display => self.draw_display_tab(ui, lang),
                        Tab::Quality => self.draw_quality_tab(ui, lang),
                        Tab::Controls => self.draw_controls_tab(ui, lang),
                        Tab::Options => self.draw_options_tab(ui, lang),
                        Tab::Advanced => self.draw_advanced_tab(ui, lang),
                        Tab::Mods => self.draw_mods_tab(ui, lang),
                        Tab::Tools => self.draw_tools_tab(ui, lang),
                    }
                });
            });
    }
}

impl KaixabankApp {
    fn draw_game_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Game & Runtime Setup", "Configuración de Juego y Motor"));

        card(ui, |ui| {
            ui.label(
                RichText::new(pick(lang, "Game Folder (game_scarlett_master.exe)", "Carpeta del juego (game_scarlett_master.exe)"))
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.cfg.game_dir)
                    .desired_width(ui.available_width() - 180.0);
                if ui.add(edit).changed() {
                    self.save_cfg();
                }
                if ui.button(pick(lang, "Browse...", "Explorar...")).clicked()
                    && let Some(dir) = pick_folder(pick(lang, "Select folder with game_scarlett_master.exe", "Selecciona la carpeta del juego"))
                {
                    self.cfg.game_dir = dir.display().to_string();
                    pull_f10_changes(&mut self.cfg, &self.root);
                    self.save_cfg();
                }
                if ui.button(pick(lang, "Open", "Abrir")).clicked()
                    && !self.cfg.game_dir.trim().is_empty()
                {
                    open_in_explorer(std::path::Path::new(self.cfg.game_dir.trim()));
                }
            });
            ui.add_space(4.0);
            let (status_txt, status_col) = match check_game_dir(&self.cfg.game_dir) {
                GameExeStatus::Ready => (
                    format!("Ready (TitleId: {})", read_title_id(&self.cfg.game_dir)),
                    theme::GOOD,
                ),
                GameExeStatus::Empty => (pick(lang, "Folder not selected yet.", "Carpeta no seleccionada.").to_owned(), theme::WARN),
                GameExeStatus::MissingFolder => (pick(lang, "Directory does not exist.", "La carpeta no existe.").to_owned(), theme::BAD),
                GameExeStatus::MissingExe => (pick(lang, "game_scarlett_master.exe not found inside folder.", "Falta game_scarlett_master.exe en esta carpeta.").to_owned(), theme::BAD),
            };
            ui.label(RichText::new(status_txt).size(12.0).color(status_col));
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(pick(lang, "Console Profile", "Perfil de Consola")).strong());
                ui.add_space(16.0);
                for (val, lbl) in [("series-x", "Xbox Series X"), ("series-s", "Xbox Series S (TAA2 Safe)")] {
                    if ui.selectable_value(&mut self.cfg.console, val.to_owned(), lbl).clicked() {
                        if val == "series-s" && self.cfg.preset == QualityPreset::NativeSeriesX {
                            self.cfg.preset = QualityPreset::Custom;
                        }
                        self.save_cfg();
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(pick(lang, "Button Prompts:", "Iconos de botones:"));
                for val in ["auto", "xbox", "playstation", "mnk"] {
                    if ui.selectable_value(&mut self.cfg.prompt_style, val.to_owned(), val).clicked() {
                        self.save_cfg();
                    }
                }
                ui.add_space(12.0);
                if ui.checkbox(&mut self.cfg.skip_intro, pick(lang, "Skip intro (where supported)", "Saltar intro")).changed() {
                    self.save_cfg();
                }
            });
        });

        ui.add_space(10.0);
        section_title(ui, pick(lang, "Live System & SDK Status", "Panel de Estado en Vivo"));

        card(ui, |ui| {
            let bin_dir_display = self.root.bin_dir.display().to_string();
            status_row(
                ui,
                "Engine (kaixabank.exe)",
                self.root.runtime_available(),
                if self.root.runtime_available() {
                    format!("OK ({bin_dir_display})")
                } else {
                    "Missing kaixabank.exe".to_owned()
                },
                None,
            );
            status_row(
                ui,
                "Graphics Hardware",
                true,
                format!("{} • {:.1} GB VRAM • {:.0} GB RAM", self.hw.gpu_name, self.hw.vram_gb, self.hw.ram_gb),
                None,
            );
            status_row(
                ui,
                "Resizable BAR",
                self.hw.rebar == Some(true),
                match self.hw.rebar {
                    Some(true) => "Active (D3D12 GPU_UPLOAD_HEAP supported)".to_owned(),
                    Some(false) => "Inactive (Enable Above 4G + ReBAR in BIOS for lower copy latency)".to_owned(),
                    None => "Unknown on this OS/driver".to_owned(),
                },
                None,
            );
            if let Some(drv) = &self.hw.driver {
                let stale = drv.age_days > 180;
                status_row(
                    ui,
                    "GPU Driver",
                    !stale,
                    format!(
                        "{} ({:02}/{}) — {} days old",
                        drv.version, drv.date.1, drv.date.0, drv.age_days
                    ),
                    Some(("Driver Page", drv.download_url)),
                );
            }

            ui.separator();

            let sdk_rows = [
                (SdkId::Agility, "Direct3D 12 Agility SDK", false),
                (SdkId::Sdl3, "SDL3 Controller Runtime", false),
                (SdkId::Fsr, "AMD FidelityFX (FSR 3.1 / 4 / FG)", false),
                (SdkId::Dlss, "NVIDIA DLSS Super Resolution", self.hw.vendor != GpuVendor::Nvidia),
                (SdkId::Streamline, "NVIDIA Streamline (DLSS FG + Reflex)", self.hw.vendor != GpuVendor::Nvidia),
                (SdkId::Xess, "Intel XeSS FG SDK (Optional)", self.hw.vendor != GpuVendor::Intel),
            ];
            for (id, label, optional_for_gpu) in sdk_rows {
                let health = self.sdks.health(id).clone();
                let (ok, desc) = match health {
                    SdkHealth::Verified => (true, "Installed (SHA-256 verified)".to_owned()),
                    SdkHealth::PresentUnverified => (true, "Installed".to_owned()),
                    SdkHealth::Partial { present, total } => (false, format!("Incomplete ({present}/{total} files)")),
                    SdkHealth::Missing => (
                        optional_for_gpu,
                        if optional_for_gpu {
                            "Not installed (optional for your GPU)".to_owned()
                        } else {
                            "Not installed".to_owned()
                        },
                    ),
                };
                ui.horizontal(|ui| {
                    let dot_col = if ok { theme::GOOD } else { theme::WARN };
                    ui.colored_label(dot_col, "●");
                    ui.label(RichText::new(label).strong().color(theme::TEXT_PRIMARY));
                    ui.label(RichText::new(desc).color(theme::TEXT_MUTED));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let missing_or_partial = matches!(health, SdkHealth::Missing | SdkHealth::Partial { .. });
                        let btn_lbl = if missing_or_partial {
                            pick(lang, "Download (SHA-256)", "Descargar (SHA-256)")
                        } else {
                            pick(lang, "Verify / Reinstall", "Verificar")
                        };
                        if ui.add_enabled(self.bg_rx.is_none(), egui::Button::new(btn_lbl)).clicked() {
                            self.start_sdk_download(id);
                        }
                    });
                });
            }
        });
    }

    fn draw_display_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Display, Resolution & Frame Pacing", "Pantalla, Resolución y Pacing"));

        card(ui, |ui| {
            egui::Grid::new("display_grid").num_columns(2).spacing([24.0, 10.0]).show(ui, |ui| {
                ui.label(pick(lang, "Monitor:", "Monitor:"));
                let displays = self.hw.displays.clone();
                let mon_lbl = displays
                    .iter()
                    .find(|d| d.device.eq_ignore_ascii_case(&self.cfg.monitor))
                    .map_or_else(|| "Primary Monitor".to_owned(), |d| d.label.clone());
                egui::ComboBox::from_id_salt("disp_monitor")
                    .selected_text(mon_lbl)
                    .show_ui(ui, |ui| {
                        if ui.selectable_value(&mut self.cfg.monitor, "primary".to_owned(), "Primary Monitor").clicked() {
                            self.save_cfg();
                        }
                        for d in &displays {
                            if ui.selectable_value(&mut self.cfg.monitor, d.device.clone(), &d.label).clicked() {
                                self.save_cfg();
                            }
                        }
                    });
                ui.end_row();

                ui.label(pick(lang, "Window mode:", "Modo de ventana:"));
                ui.horizontal(|ui| {
                    for (val, lbl) in [
                        ("borderless", pick(lang, "Borderless Fullscreen", "Pantalla completa sin bordes")),
                        ("windowed", pick(lang, "Windowed (Alt+Enter toggle)", "Ventana (Alt+Enter sin bordes)")),
                    ] {
                        if ui.selectable_value(&mut self.cfg.window_mode, val.to_owned(), lbl).clicked() {
                            self.save_cfg();
                        }
                    }
                });
                ui.end_row();

                ui.label(pick(lang, "Output Resolution:", "Resolución de salida:"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("disp_res")
                        .selected_text(&self.cfg.resolution)
                        .show_ui(ui, |ui| {
                            let native = format!("{}x{}", self.hw.primary_w, self.hw.primary_h);
                            if !SUPPORTED_RES.contains(&native.as_str())
                                && ui.selectable_value(&mut self.cfg.resolution, native.clone(), format!("{native} (Monitor)")).clicked()
                            {
                                self.save_cfg();
                            }
                            for r in SUPPORTED_RES {
                                if ui.selectable_value(&mut self.cfg.resolution, (*r).to_owned(), *r).clicked() {
                                    self.save_cfg();
                                }
                            }
                        });
                    if ui
                        .checkbox(
                            &mut self.cfg.real_native_output,
                            pick(
                                lang,
                                "Real 1:1 Native Output (no 4K UI stretch)",
                                "Salida Nativa 1:1 Real (sin reescalado 4K)",
                            ),
                        )
                        .changed()
                    {
                        if self.cfg.real_native_output && self.cfg.upscaler == "off" && self.cfg.scaling_mode == "default" {
                            self.cfg.scaling_mode = "1/1".to_owned();
                        }
                        self.save_cfg();
                    }
                    if ui
                        .button(pick(lang, "1080p 1:1 Crisp", "1080p 1:1 Nítido"))
                        .clicked()
                    {
                        self.cfg.resolution = "1920x1080".to_owned();
                        self.cfg.real_native_output = true;
                        self.cfg.window_mode = "borderless".to_owned();
                        self.cfg.upscaler = "off".to_owned();
                        self.cfg.scaling_mode = "1/1".to_owned();
                        self.cfg.preset = QualityPreset::Custom;
                        self.save_cfg();
                        self.banner = Some((
                            "Applied True 1080p 1:1 Native (1920x1080 swapchain + 1/1 render + borderless).".to_owned(),
                            false,
                        ));
                    }
                });
                ui.end_row();

                ui.label(pick(lang, "Title internal scale:", "Escala interna del título:"));
                egui::ComboBox::from_id_salt("disp_scale")
                    .selected_text(&self.cfg.scaling_mode)
                    .show_ui(ui, |ui| {
                        for m in ["default", "1/1", "7/8", "3/4", "2/3", "1/2"] {
                            if ui.selectable_value(&mut self.cfg.scaling_mode, m.to_owned(), m).clicked() {
                                self.save_cfg();
                            }
                        }
                    });
                ui.end_row();
            });
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.cfg.fps_limit_enabled, pick(lang, "Enable FPS limit", "Limitar FPS")).changed() {
                    self.save_cfg();
                }
                if self.cfg.fps_limit_enabled {
                    let mut fps = self.cfg.frame_rate as i32;
                    if ui.add(egui::Slider::new(&mut fps, 15..=240).suffix(" fps")).changed() {
                        self.cfg.frame_rate = fps as u32;
                        self.save_cfg();
                    }
                    for q in [30u32, 40, 60, 120] {
                        if ui.selectable_value(&mut self.cfg.frame_rate, q, format!("{q}")).clicked() {
                            self.save_cfg();
                        }
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("V-Sync interval:");
                for v in ["default", "1", "2", "3"] {
                    if ui.selectable_value(&mut self.cfg.sync_interval, v.to_owned(), v).clicked() {
                        self.save_cfg();
                    }
                }
                ui.add_space(14.0);
                if ui.checkbox(&mut self.cfg.even_frame_pacing, pick(lang, "Even frame pacing (FG)", "Frame pacing uniforme")).changed() {
                    self.save_cfg();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(pick(lang, "Brightness / Gamma (0–30, default 15 = 2.4):", "Brillo / Gamma (0–30, 15 = 2.4):"));
                let mut g = self.cfg.gamma as i32;
                if ui.add(egui::Slider::new(&mut g, 0..=30)).changed() {
                    self.cfg.gamma = g as u32;
                    self.save_cfg();
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(pick(
                    lang,
                    "HDR10 note: Kaixabank currently presents through an SDR DXGI swapchain cleanly for full color accuracy.",
                    "Nota HDR10: Kaixabank presenta actualmente en cadena SDR para compatibilidad total de color.",
                ))
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
        });
    }

    fn draw_quality_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Visual Fidelity & Upscaling", "Fidelidad Visual y Reescalado"));

        card(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Profile Presets", "Preajustes de Calidad")).strong());
            ui.add_space(6.0);
            let is_nv = self.hw.vendor == GpuVendor::Nvidia;
            ui.horizontal(|ui| {
                for (p, lbl) in [
                    (QualityPreset::NativeSeriesX, pick(lang, "Native (1:1 Series X)", "Nativo (1:1 Series X)")),
                    (QualityPreset::SharpAndSmooth, "Sharp & Smooth"),
                    (QualityPreset::BestPicture, pick(lang, "Best picture", "Mejor imagen")),
                    (QualityPreset::Balanced, pick(lang, "Balanced", "Equilibrado")),
                    (QualityPreset::MostFps, pick(lang, "Most FPS", "Máximos FPS")),
                ] {
                    if ui.selectable_label(self.cfg.preset == p, lbl).clicked() {
                        self.cfg.apply_preset(p, is_nv);
                        self.save_cfg();
                    }
                }
            });
            if self.cfg.preset == QualityPreset::NativeSeriesX {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("3840x2160  •  Upscaler = Off  •  Frame Generation = Off  •  Ray Tracing = Full (1:1 Xbox Series X fidelity)")
                        .size(11.5)
                        .color(theme::GOOD),
                );
            } else if self.cfg.preset == QualityPreset::SharpAndSmooth {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("3840x2160 integer 2:1 (1080p internal Performance 0.5)  •  Sharpening = 0.3  •  Ray Tracing = Reduced")
                        .size(11.5)
                        .color(theme::ACCENT_BRIGHT),
                );
            }
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            let mut changed = false;
            egui::Grid::new("quality_grid").num_columns(2).spacing([24.0, 10.0]).show(ui, |ui| {
                ui.label(pick(lang, "Upscaler:", "Reescalador:"));
                ui.horizontal(|ui| {
                    for (v, lbl) in [("off", "Off (Native TAA2)"), ("fsr", "AMD FSR"), ("dlss", "NVIDIA DLSS")] {
                        if ui.selectable_value(&mut self.cfg.upscaler, v.to_owned(), lbl).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                if self.cfg.upscaler != "off" {
                    ui.label(pick(lang, "Upscaler mode:", "Modo de reescalado:"));
                    ui.horizontal(|ui| {
                        for (m, lbl) in [
                            ("native", "Native AA (1.0)"),
                            ("quality", "Quality"),
                            ("balanced", "Balanced"),
                            ("performance", "Performance"),
                            ("ultra performance", "Ultra Perf"),
                        ] {
                            if ui.selectable_value(&mut self.cfg.upscaler_mode, m.to_owned(), lbl).clicked() {
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();

                    if self.cfg.upscaler == "fsr" {
                        ui.label("FSR version:");
                        ui.horizontal(|ui| {
                            for v in ["auto", "3.1", "4.0"] {
                                if ui.selectable_value(&mut self.cfg.fsr_version, v.to_owned(), v).clicked() {
                                    changed = true;
                                }
                            }
                        });
                        ui.end_row();
                    }

                    ui.label(pick(lang, "Sharpening:", "Nitidez:"));
                    ui.horizontal(|ui| {
                        for s in ["off", "0.2", "0.3", "0.4", "0.6", "0.8", "1"] {
                            if ui.selectable_value(&mut self.cfg.sharpening, s.to_owned(), s).clicked() {
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                }

                ui.label("Frame Generation:");
                ui.horizontal(|ui| {
                    for m in ["off", "2x", "3x", "4x"] {
                        if ui.selectable_value(&mut self.cfg.frame_generation, m.to_owned(), m).clicked() {
                            changed = true;
                        }
                    }
                    if self.cfg.frame_generation != "off" {
                        ui.separator();
                        for (g, lbl) in [("fsr", "FSR FG"), ("dlss", "DLSS FG")] {
                            if ui.selectable_value(&mut self.cfg.frame_generator, g.to_owned(), lbl).clicked() {
                                changed = true;
                            }
                        }
                    }
                });
                ui.end_row();

                ui.label("Ray Tracing:");
                ui.horizontal(|ui| {
                    for r in ["full", "reduced", "off"] {
                        if ui.selectable_value(&mut self.cfg.ray_tracing, r.to_owned(), r).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label("NVIDIA Reflex / AMD Anti-Lag 2:");
                ui.horizontal(|ui| {
                    for r in [("off", "Reflex Off"), ("on", "Reflex On"), ("boost", "Boost")] {
                        if ui.selectable_value(&mut self.cfg.reflex, r.0.to_owned(), r.1).clicked() {
                            changed = true;
                        }
                    }
                    ui.separator();
                    for a in [("off", "Anti-Lag 2 Off"), ("on", "Anti-Lag 2 On")] {
                        if ui.selectable_value(&mut self.cfg.antilag2, a.0.to_owned(), a.1).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label("Texture Detail & VRAM Budget:");
                ui.horizontal(|ui| {
                    for t in ["full", "1 level down", "2 levels down"] {
                        if ui.selectable_value(&mut self.cfg.texture_detail, t.to_owned(), t).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label("Streaming / Card Budget (MB):");
                ui.horizontal(|ui| {
                    ui.label("Stream:");
                    if ui.add(egui::TextEdit::singleline(&mut self.cfg.stream_budget_mb).desired_width(64.0)).changed() {
                        changed = true;
                    }
                    ui.label("Card:");
                    if ui.add(egui::TextEdit::singleline(&mut self.cfg.card_budget_mb).desired_width(64.0)).changed() {
                        changed = true;
                    }
                    ui.label("Upgrades/frame:");
                    for u in ["default", "5", "10", "20"] {
                        if ui.selectable_value(&mut self.cfg.texture_upgrades, u.to_owned(), u).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.cfg.quality_ultra, pick(lang, "Ultra quality (Experimental)", "Calidad Ultra (Experimental)")).changed() {
                    changed = true;
                }
            });
            if changed {
                self.cfg.preset = QualityPreset::Custom;
                self.save_cfg();
            }
        });
    }

    fn draw_controls_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Mouse, Keyboard & Gamepad", "Ratón, Teclado y Mando"));

        card(ui, |ui| {
            let mut changed = false;
            if ui.checkbox(&mut self.cfg.mnk_enabled, pick(lang, "Enable Mouse & Keyboard bindings (bindings.ini)", "Activar controles de Ratón y Teclado (bindings.ini)")).changed() {
                changed = true;
            }
            ui.add_space(6.0);
            egui::Grid::new("controls_grid").num_columns(2).spacing([24.0, 10.0]).show(ui, |ui| {
                ui.label("NativeAim (1:1 Raw Camera):");
                if ui.checkbox(&mut self.cfg.mouse_native_aim, pick(lang, "Enabled", "Activado")).changed() {
                    changed = true;
                }
                ui.end_row();

                ui.label(pick(lang, "Look Sensitivity:", "Sensibilidad cámara:"));
                if ui.add(egui::TextEdit::singleline(&mut self.cfg.sensitivity).desired_width(100.0)).changed() {
                    changed = true;
                }
                ui.end_row();

                ui.label(pick(lang, "Aim Sensitivity (rad):", "Sensibilidad apuntado:"));
                if ui.add(egui::TextEdit::singleline(&mut self.cfg.aim_sensitivity).desired_width(100.0)).changed() {
                    changed = true;
                }
                ui.end_row();

                ui.label(pick(lang, "Invert Y:", "Invertir eje Y:"));
                if ui.checkbox(&mut self.cfg.invert_y, "").changed() {
                    changed = true;
                }
                ui.end_row();

                ui.label(pick(lang, "Mouse in Pause/Map Menu:", "Ratón en menús/mapa:"));
                if ui.checkbox(&mut self.cfg.menu_mouse, "").changed() {
                    changed = true;
                }
                ui.end_row();

                ui.label("Sprint Mode:");
                ui.horizontal(|ui| {
                    for m in ["click", "hold", "tap", "holda"] {
                        if ui.selectable_value(&mut self.cfg.sprint_mode, m.to_owned(), m).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(pick(lang, "Driving Camera Auto-Center:", "Centrado cámara vehículo:"));
                ui.horizontal(|ui| {
                    for v in ["auto", "on", "off"] {
                        if ui.selectable_value(&mut self.cfg.vehicle_camera, v.to_owned(), v).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            });
            ui.add_space(8.0);
            if ui.button(pick(lang, "Open bindings.ini folder", "Abrir carpeta de bindings.ini")).clicked() {
                open_in_explorer(&self.root.data_dir());
            }
            if changed {
                self.save_cfg();
            }
        });
    }

    fn draw_options_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Audio & Live F10 Sync", "Audio y Sincronización F10"));

        card(ui, |ui| {
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label(pick(lang, "Master Audio Gain (LARP_DSP_GAIN):", "Ganancia Audio (LARP_DSP_GAIN):"));
                if ui.add(egui::TextEdit::singleline(&mut self.cfg.dsp_gain).desired_width(80.0)).changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.cfg.dsp_convolve, pick(lang, "DSP Convolution Reverb", "Reverberación DSP")).changed() {
                    changed = true;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("TAA:");
                for t in ["default", "0", "1", "2"] {
                    if ui.selectable_value(&mut self.cfg.taa, t.to_owned(), t).clicked() {
                        changed = true;
                    }
                }
                ui.add_space(12.0);
                ui.label("Motion blur:");
                for m in ["default", "off", "on"] {
                    if ui.selectable_value(&mut self.cfg.motion_blur, m.to_owned(), m).clicked() {
                        changed = true;
                    }
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(pick(lang, "Pull changes from F10 (settings.ini)", "Importar cambios desde F10 (settings.ini)")).clicked() {
                    if pull_f10_changes(&mut self.cfg, &self.root) {
                        self.save_cfg();
                        self.banner = Some(("Pulled latest changes made in F10 overlay.".to_owned(), false));
                    } else {
                        self.banner = Some(("No newer F10 overlay changes detected.".to_owned(), false));
                    }
                }
                if ui.button(pick(lang, "Write settings.ini now", "Guardar settings.ini ahora")).clicked() {
                    match sync_to_settings_ini(&self.cfg, &self.root) {
                        Ok(()) => self.banner = Some(("Synchronized settings.ini cleanly.".to_owned(), false)),
                        Err(e) => self.banner = Some((format!("Sync error: {e}"), true)),
                    }
                }
                if ui.button(pick(lang, "Open settings.ini folder", "Abrir carpeta de settings.ini")).clicked() {
                    let sp = settings_ini_path(&self.root, &self.cfg.game_dir);
                    if let Some(dir) = sp.parent() {
                        open_in_explorer(dir);
                    }
                }
            });
            if changed {
                self.save_cfg();
            }
        });
    }

    fn draw_advanced_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Advanced A/B Performance Lab", "Laboratorio Avanzado A/B"));

        card(ui, |ui| {
            let mut changed = false;
            egui::Grid::new("ab_grid").num_columns(2).spacing([28.0, 12.0]).show(ui, |ui| {
                ui.label(RichText::new("Deferred Command Lists (LARP_DEFER_LISTS):").strong());
                ui.horizontal(|ui| {
                    for (v, lbl) in [(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")] {
                        if ui.selectable_value(&mut self.cfg.defer_lists, v, lbl).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Submit Ahead (LARP_SUBMIT_AHEAD):").strong());
                ui.horizontal(|ui| {
                    for (v, lbl) in [(true, "On"), (false, "Off")] {
                        if ui.selectable_value(&mut self.cfg.submit_ahead, v, lbl).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Host Heap Allocator (LARP_ALLOCATOR):").strong());
                ui.horizontal(|ui| {
                    for (v, lbl) in [(AllocatorMode::System, "System"), (AllocatorMode::Mimalloc, "mimalloc")] {
                        if ui.selectable_value(&mut self.cfg.allocator, v, lbl).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Warm Pipeline Manifest (LARP_WARM_MANIFEST):").strong());
                ui.horizontal(|ui| {
                    for (v, lbl) in [
                        (WarmManifestMode::On, "On"),
                        (WarmManifestMode::Off, "Off"),
                        (WarmManifestMode::Verify, "Verify"),
                    ] {
                        if ui.selectable_value(&mut self.cfg.warm_manifest, v, lbl).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            });

            ui.separator();

            egui::Grid::new("adv_extra_grid").num_columns(2).spacing([28.0, 10.0]).show(ui, |ui| {
                ui.label("Subrender Workers (LARP_SUBRENDER_WORKERS):");
                ui.horizontal(|ui| {
                    for w in ["auto", "2", "4", "6", "8"] {
                        if ui.selectable_value(&mut self.cfg.subrender_workers, w.to_owned(), w).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Prewarm All Pipelines (~83k PSOs):").strong());
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        for (v, l) in [
                            (AbTriState::Auto, "Auto (~4k Smart)"),
                            (AbTriState::On, "On (Full ~83k, Zero Stutter)"),
                            (AbTriState::Off, "Off"),
                        ] {
                            if ui.selectable_value(&mut self.cfg.prewarm_all, v, l).clicked() {
                                changed = true;
                            }
                        }
                    });
                    if self.cfg.prewarm_all == AbTriState::On {
                        ui.label(
                            RichText::new(pick(
                                lang,
                                "Note: Full prewarm compiles ~83k pipelines on first run (takes several minutes) to eliminate 1-2s driving hitches.",
                                "Aviso: El prewarm completo compila ~83k pipelines la primera vez (tarda varios minutos) para eliminar tirones de 1-2 s al conducir.",
                            ))
                            .size(11.0)
                            .color(theme::WARN),
                        );
                    }
                });
                ui.end_row();

                ui.label("Pipeline Wait / Async Compute:");
                ui.horizontal(|ui| {
                    ui.label("Wait:");
                    for (v, l) in [(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")] {
                        if ui.selectable_value(&mut self.cfg.pipeline_wait, v, l).clicked() {
                            changed = true;
                        }
                    }
                    ui.separator();
                    ui.label("Async Compute:");
                    for (v, l) in [(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")] {
                        if ui.selectable_value(&mut self.cfg.async_compute, v, l).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.cfg.shader_replace, pick(lang, "Enable shader-replace overrides", "Activar parches shader-replace")).changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.cfg.perf_overlay, pick(lang, "Start with F9 Performance Overlay", "Mostrar Overlay F9 al iniciar")).changed() {
                    changed = true;
                }
            });

            ui.add_space(8.0);
            ui.label(pick(lang, "Custom environment overrides (one KEY=VALUE per line):", "Variables de entorno extra (KEY=VALUE por línea):"));
            if ui.add(egui::TextEdit::multiline(&mut self.cfg.custom_env).desired_rows(3).desired_width(f32::INFINITY)).changed() {
                changed = true;
            }
            if changed {
                self.save_cfg();
            }
        });
    }

    fn draw_mods_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Shader Overrides & Custom Content", "Overrides de Shaders y Mods"));

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("bin\\shader-replace ({} files detected)", self.shader_replace_count))
                        .strong(),
                );
                if ui.checkbox(&mut self.cfg.shader_replace, pick(lang, "Active", "Activo")).changed() {
                    self.save_cfg();
                }
                if ui.button(pick(lang, "Open folder", "Abrir carpeta")).clicked()
                    && let Some(sr) = &self.root.shader_replace_dir
                {
                    open_in_explorer(sr);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(pick(lang, "User mods folder:", "Carpeta de mods de usuario:"));
                if ui.button(pick(lang, "Open mods\\", "Abrir mods\\")).clicked() {
                    open_in_explorer(&self.root.mods_dir());
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(pick(
                    lang,
                    "Note: Native 1:1 Series X benchmark runs disable optional overrides when strict verification requires unmodified assets.",
                    "Nota: Para validación estricta 1:1 Series X se recomienda mantener la carpeta limpia sin overrides ajenos.",
                ))
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
        });
    }

    fn draw_tools_tab(&mut self, ui: &mut egui::Ui, lang: UiLang) {
        section_title(ui, pick(lang, "Maintenance, Caches & Diagnostics", "Mantenimiento, Cachés y Diagnóstico"));

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Shaders: {}", format_bytes(self.cache_sizes.0)));
                if ui.button(pick(lang, "Clear shaders", "Limpiar shaders")).clicked() {
                    let _ = std::fs::remove_dir_all(self.root.cache_dir().join("shaders"));
                    self.refresh_caches();
                }
                ui.separator();
                ui.label(format!("Images: {}", format_bytes(self.cache_sizes.1)));
                if ui.button(pick(lang, "Clear images", "Limpiar imágenes")).clicked() {
                    let _ = std::fs::remove_dir_all(self.root.cache_dir().join("images"));
                    self.refresh_caches();
                }
                ui.separator();
                ui.label(format!("DirectStorage: {}", format_bytes(self.cache_sizes.2)));
                if ui.button(pick(lang, "Clear all cache", "Limpiar toda la caché")).clicked() {
                    let _ = std::fs::remove_dir_all(self.root.cache_dir());
                    self.refresh_caches();
                    self.banner = Some(("Cache directories cleared.".to_owned(), false));
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let mut full_prewarm = self.cfg.prewarm_all == AbTriState::On;
                if ui
                    .checkbox(
                        &mut full_prewarm,
                        pick(
                            lang,
                            "Full pipeline prewarm on launch (~83k PSOs, LARP_PREWARM_ALL=1 — slower first boot, zero driving hitches)",
                            "Prewarm completo al iniciar (~83k PSOs, LARP_PREWARM_ALL=1 — primer arranque largo, cero parones conduciendo)",
                        ),
                    )
                    .changed()
                {
                    self.cfg.prewarm_all = if full_prewarm { AbTriState::On } else { AbTriState::Auto };
                    self.save_cfg();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.bg_rx.is_none() && check_game_dir(&self.cfg.game_dir) == GameExeStatus::Ready,
                        egui::Button::new(pick(lang, "Precompile Shaders & Pipelines", "Precompilar Shaders y Pipelines")),
                    )
                    .clicked()
                {
                    self.start_precompile();
                }
                if ui.button(pick(lang, "Open Save Data / Import Saves", "Abrir Partidas Guardadas")).clicked() {
                    let dir = self.root.data_dir().join(read_title_id(&self.cfg.game_dir)).join("storage");
                    open_in_explorer(&dir);
                }
                if ui.button(pick(lang, "Open Logs Folder", "Abrir Carpeta de Logs")).clicked() {
                    open_in_explorer(&self.root.logs_dir());
                }
                if ui.button(pick(lang, "Export Diagnostics (.zip)", "Exportar Diagnóstico (.zip)")).clicked() {
                    let summary = format!(
                        "Kaixabank v{}\r\nGPU: {} ({:.1} GB VRAM)\r\nReBAR: {:?}\r\nRAM: {:.1} GB\r\nConsole: {}\r\nResolution: {}\r\n",
                        self.root.version,
                        self.hw.gpu_name,
                        self.hw.vram_gb,
                        self.hw.rebar,
                        self.hw.ram_gb,
                        self.cfg.console,
                        self.cfg.resolution,
                    );
                    match play::export_diagnostics(&self.root, &self.cfg, &summary) {
                        Ok(zip) => {
                            self.banner = Some((format!("Exported: {}", zip.display()), false));
                            if let Some(p) = zip.parent() {
                                open_in_explorer(p);
                            }
                        }
                        Err(e) => self.banner = Some((format!("Export failed: {e}"), true)),
                    }
                }
            });
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("GitHub Updates:").strong());
                ui.add(egui::TextEdit::singleline(&mut self.cfg.update_repo).desired_width(190.0));
                if ui.add_enabled(self.bg_rx.is_none(), egui::Button::new(pick(lang, "Check for Updates", "Buscar Actualizaciones"))).clicked() {
                    self.save_cfg();
                    self.start_update_check();
                }
                if let Some(upd) = &self.update_info {
                    let badge_txt = match &upd.latest {
                        Some(l) => format!("v{} -> v{l}", upd.current),
                        None => format!("v{}", upd.current),
                    };
                    ui.label(RichText::new(badge_txt).size(11.5).color(theme::TEXT_MUTED));
                    if let Some(url) = &upd.download_url
                        && ui.button(pick(lang, "Open Release Page", "Abrir Release")).clicked()
                    {
                        open_url(url);
                    }
                }
            });
        });
    }
}

fn scan_cache_sizes(root: &Root) -> (u64, u64, u64) {
    let c = root.cache_dir();
    (
        folder_size_bytes(&c.join("shaders")),
        folder_size_bytes(&c.join("images")),
        folder_size_bytes(&c.join("dstorage")),
    )
}

fn count_files(dir: Option<&std::path::Path>) -> usize {
    let Some(d) = dir else { return 0 };
    std::fs::read_dir(d).map_or(0, |rd| rd.flatten().filter(|e| e.metadata().is_ok_and(|m| m.is_file())).count())
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(15.5).strong().color(theme::TEXT_PRIMARY));
    ui.add_space(6.0);
}

fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(fg));
        });
}

fn status_row(
    ui: &mut egui::Ui,
    label: &str,
    ok: bool,
    detail: String,
    link: Option<(&str, &str)>,
) {
    ui.horizontal(|ui| {
        let dot = if ok { theme::GOOD } else { theme::WARN };
        ui.colored_label(dot, "●");
        ui.label(RichText::new(label).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new(detail).color(theme::TEXT_MUTED));
        if let Some((btn, url)) = link {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(btn).clicked() {
                    open_url(url);
                }
            });
        }
    });
}

fn paint_logo(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect(
        rect,
        CornerRadius::same(7),
        Color32::from_rgb(12, 34, 48),
        Stroke::new(1.5, theme::ACCENT),
        StrokeKind::Inside,
    );
    let c = rect.center();
    // Stylized Kaixabank geometric 'K' strokes
    let s = Stroke::new(2.8, theme::ACCENT_BRIGHT);
    p.line_segment([pos2(c.x - 6.0, c.y - 8.5), pos2(c.x - 6.0, c.y + 8.5)], s);
    p.line_segment([pos2(c.x + 6.5, c.y - 8.5), pos2(c.x - 3.5, c.y)], s);
    p.line_segment([pos2(c.x - 3.5, c.y), pos2(c.x + 6.5, c.y + 8.5)], s);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = theme::BG_CANVAS;
    visuals.panel_fill = theme::BG_CANVAS;
    visuals.extreme_bg_color = theme::BG_FIELD;
    visuals.widgets.noninteractive.bg_fill = theme::BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme::TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = theme::BG_FIELD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, theme::BORDER);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 52, 74);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme::ACCENT);
    visuals.widgets.active.bg_fill = theme::ACCENT;
    visuals.selection.bg_fill = Color32::from_rgb(16, 86, 110);
    visuals.selection.stroke = Stroke::new(1.0, theme::ACCENT_BRIGHT);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.0));
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn window_icon() -> egui::IconData {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            let border = x < 2 || y < 2 || x >= SIZE - 2 || y >= SIZE - 2;
            let stem = (7..=10).contains(&x) && (7..=24).contains(&y);
            let upper_arm = (x >= 10 && x <= 23) && ((y as isize - (16 - (x as isize - 10))).abs() <= 1);
            let lower_arm = (x >= 10 && x <= 23) && ((y as isize - (16 + (x as isize - 10))).abs() <= 1);
            let (r, g, b, a) = if stem || upper_arm || lower_arm {
                (38, 203, 235, 255)
            } else if border {
                (0, 180, 216, 255)
            } else {
                (12, 24, 38, 255)
            };
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = a;
        }
    }
    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}
