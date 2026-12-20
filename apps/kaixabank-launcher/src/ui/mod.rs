//! Kaixabank Launcher native GUI built with `eframe`/`egui` (pure Rust, zero external assets).

mod icons;
mod inspector;
mod tabs;
mod theme;
mod toasts;
mod widgets;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Margin, RichText, Sense, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};

pub use icons::window_icon;
use icons::{IconKind, paint_icon, paint_logo, paint_moon_cutout};
use inspector::ContextHelp;
use theme::{Palette, ThemeMode, apply_palette, ease_out_cubic, lerp_color, with_alpha};
use toasts::{ToastKind, ToastQueue};
use widgets::{ButtonStyle, badge, pill_toggle, styled_button};

use crate::budget::TrimUndo;
use crate::config::{AllocatorMode, LauncherConfig, pull_f10_changes};
use crate::deps::{self, SdkId, SdkSnapshot, UpdateCheck};
use crate::paths::{self, GameExeStatus, Root, check_game_dir, folder_size_bytes, format_bytes};
use crate::play::{self, PrecompileControl};
use crate::profiles::ProfileStore;
use crate::system::{GpuVendor, Hardware, output_size, render_dimensions};
use crate::texts::{UiLang, pick};

pub fn apply_theme(ctx: &egui::Context) {
    apply_palette(ctx, ThemeMode::Dark);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Settings,
    Saves,
    Mods,
    System,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Settings, Tab::Saves, Tab::Mods, Tab::System];

    fn icon(self) -> IconKind {
        match self {
            Self::Settings => IconKind::Quality,
            Self::Saves => IconKind::Folder,
            Self::Mods => IconKind::Mods,
            Self::System => IconKind::Tools,
        }
    }

    fn nav_label(self, lang: UiLang) -> &'static str {
        match self {
            Self::Settings => pick(lang, "Settings", "Ajustes"),
            Self::Saves => pick(lang, "Saves", "Partidas"),
            Self::Mods => pick(lang, "Mods", "Mods"),
            Self::System => pick(lang, "System", "Sistema"),
        }
    }

    fn heading(self, lang: UiLang) -> &'static str {
        match self {
            Self::Settings => pick(lang, "Settings", "Ajustes"),
            Self::Saves => pick(lang, "Saves & Storage", "Partidas Guardadas"),
            Self::Mods => pick(lang, "Shader Overrides & Mods", "Overrides de Shaders y Mods"),
            Self::System => pick(lang, "System, SDKs & Maintenance", "Sistema, SDKs y Mantenimiento"),
        }
    }

    fn subtitle(self, lang: UiLang) -> &'static str {
        match self {
            Self::Settings => pick(
                lang,
                "Presets, graphics, display, controls, launcher and advanced A/B options",
                "Preajustes, gráficos, pantalla, controles, lanzador y switches A/B",
            ),
            Self::Saves => pick(
                lang,
                "Locate, inspect and back up your game saves and settings",
                "Localiza y gestiona tus partidas guardadas y ajustes",
            ),
            Self::Mods => pick(
                lang,
                "Manage shader-replace overrides and user content",
                "Gestiona parches shader-replace y contenido de usuario",
            ),
            Self::System => pick(
                lang,
                "Hardware, SDK verification, shader precompilation, caches, logs and updates",
                "Hardware, verificación de SDKs, precompilación, cachés, logs y actualizaciones",
            ),
        }
    }
}

pub(super) enum BgEvent {
    Progress(String),
    SdkDone(SdkId, Result<(), String>),
    PrecompileDone(Result<String, String>),
    UpdateDone(UpdateCheck),
}

pub struct KaixabankApp {
    pub(super) root: Root,
    pub(super) cfg: LauncherConfig,
    pub(super) profiles: ProfileStore,
    pub(super) hw: Hardware,
    pub(super) sdks: SdkSnapshot,
    pub(super) tab: Tab,
    pub(super) settings_subtab: u8, // 0=Graphics, 1=Display, 2=Controls, 3=Game, 4=Launcher, 5=Advanced
    pub(super) search_query: String,
    pub(super) show_changed_only: bool,
    pub(super) confirm_reset_section: bool,
    pub(super) new_profile_name: String,
    pub(super) show_profile_editor: bool,
    pub(in crate::ui) context_help: ContextHelp,
    pub(super) trim_undo: Option<TrimUndo>,
    pub(super) theme_mode: ThemeMode,
    pub(super) sidebar_collapsed: bool,
    pub(super) tab_changed_at: Instant,
    pub(super) banner: Option<(String, bool)>,
    pub(super) busy_label: Option<String>,
    pub(super) bg_rx: Option<Receiver<BgEvent>>,
    last_cache_scan: Instant,
    pub(super) cache_sizes: (u64, u64, u64),
    pub(super) runtime_running: bool,
    running_child: Option<(std::process::Child, std::path::PathBuf)>,
    pub(super) precompile_ctrl: Option<Arc<PrecompileControl>>,
    last_proc_check: Instant,
    pub(super) update_info: Option<UpdateCheck>,
    pub(super) shader_replace_count: usize,
    pub(super) toasts: ToastQueue,
}

impl KaixabankApp {
    pub fn new(root: Root, forced_tab: Option<usize>) -> Self {
        let profiles = ProfileStore::load(&root);
        let mut cfg = LauncherConfig::load(&root.ini_path());
        pull_f10_changes(&mut cfg, &root);
        let hw = Hardware::probe();
        let sdks = SdkSnapshot::probe(&root, false);
        let (tab, settings_subtab) = match forced_tab {
            Some(0) => (Tab::Settings, 3),
            Some(1) => (Tab::Settings, 1),
            Some(2) => (Tab::Settings, 0),
            Some(3) => (Tab::Settings, 2),
            Some(4) => (Tab::Settings, 4),
            Some(5) => (Tab::Settings, 5),
            Some(6) => (Tab::Mods, 0),
            Some(7) => (Tab::System, 0),
            _ => (Tab::Settings, 0),
        };
        let shader_replace_count = count_files(root.shader_replace_dir.as_deref());
        let cache_sizes = scan_cache_sizes(&root);

        Self {
            root,
            cfg,
            profiles,
            hw,
            sdks,
            tab,
            settings_subtab,
            search_query: String::new(),
            show_changed_only: false,
            confirm_reset_section: false,
            new_profile_name: String::new(),
            show_profile_editor: false,
            context_help: ContextHelp::default(),
            trim_undo: None,
            theme_mode: ThemeMode::Dark,
            sidebar_collapsed: false,
            tab_changed_at: Instant::now(),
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
            toasts: ToastQueue::default(),
        }
    }

    pub(super) fn lang(&self) -> UiLang {
        UiLang::resolve(&self.cfg.language)
    }

    pub(super) fn is_nvidia(&self) -> bool {
        self.hw.vendor == GpuVendor::Nvidia
    }

    pub(super) fn active_section_key(&self) -> &'static str {
        match self.settings_subtab {
            0 => "graphics",
            1 => "display",
            2 => "controls",
            3 => "game",
            4 => "launcher",
            _ => "advanced",
        }
    }

    pub(super) fn set_help(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        default_label: impl Into<String>,
        is_modified: bool,
        reset_key: Option<&'static str>,
    ) {
        self.context_help = ContextHelp {
            title: title.into(),
            body: body.into(),
            default_label: default_label.into(),
            is_modified,
            reset_key,
        };
    }

    pub(super) fn reset_single_setting(&mut self, key: &str) {
        let d = LauncherConfig::default();
        match key {
            "console" => self.cfg.console = d.console,
            "upscaler" => self.cfg.upscaler = d.upscaler,
            "upscaler_mode" => self.cfg.upscaler_mode = d.upscaler_mode,
            "upscaler_sharpener" => self.cfg.upscaler_sharpener = d.upscaler_sharpener,
            "sharpening" => self.cfg.sharpening = d.sharpening,
            "draw_scale" => self.cfg.draw_scale = d.draw_scale,
            "crowd_density" => self.cfg.crowd_density = d.crowd_density,
            "traffic_density" => self.cfg.traffic_density = d.traffic_density,
            "frame_generation" => self.cfg.frame_generation = d.frame_generation,
            "frame_generator" => self.cfg.frame_generator = d.frame_generator,
            "ray_tracing" => self.cfg.ray_tracing = d.ray_tracing,
            "texture_detail" => self.cfg.texture_detail = d.texture_detail,
            "resolution" => self.cfg.resolution = d.resolution,
            "window_mode" => self.cfg.window_mode = d.window_mode,
            "frame_rate" => self.cfg.frame_rate = d.frame_rate,
            "gamma" => self.cfg.gamma = d.gamma,
            "cut_pso_preload" => self.cfg.cut_pso_preload = d.cut_pso_preload,
            "warm_siblings" => self.cfg.warm_siblings = d.warm_siblings,
            _ => return,
        }
        self.cfg.preset = self.cfg.matching_preset(self.is_nvidia());
        self.save_cfg();
        self.context_help.is_modified = false;
        self.notify(ToastKind::Info, "Reset to default", key);
    }

    pub(super) fn notify(&mut self, kind: ToastKind, title: impl Into<String>, detail: impl Into<String>) {
        let title_s = title.into();
        let detail_s = detail.into();
        let banner_msg = if detail_s.is_empty() {
            title_s.clone()
        } else {
            format!("{title_s}: {detail_s}")
        };
        self.banner = Some((banner_msg, kind == ToastKind::Error));
        self.toasts.push(kind, title_s, detail_s);
    }

    pub(super) fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save(&self.root.ini_path()) {
            self.notify(ToastKind::Error, "Save failed", format!("launcher.ini: {e}"));
        } else {
            let _ = self.profiles.save_profile(&self.root, &self.cfg);
        }
    }

    pub(super) fn refresh_caches(&mut self) {
        self.cache_sizes = scan_cache_sizes(&self.root);
        self.last_cache_scan = Instant::now();
    }

    fn switch_tab(&mut self, next: Tab) {
        if self.tab != next {
            self.tab = next;
            self.tab_changed_at = Instant::now();
            self.confirm_reset_section = false;
        }
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.theme_mode = self.theme_mode.toggled();
        apply_palette(ctx, self.theme_mode);
        let lang = self.lang();
        let name = match self.theme_mode {
            ThemeMode::Dark => pick(lang, "Dark theme", "Tema oscuro"),
            ThemeMode::Light => pick(lang, "Light theme", "Tema claro"),
        };
        self.toasts.push(ToastKind::Info, name, "");
    }

    fn poll_bg(&mut self) {
        let mut done = false;
        let mut refreshed_sdk = false;
        let mut refreshed_cache = false;
        let mut pending_toasts: Vec<(ToastKind, String, String)> = Vec::new();
        if let Some(rx) = &self.bg_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    BgEvent::Progress(msg) => self.busy_label = Some(msg),
                    BgEvent::SdkDone(id, res) => {
                        done = true;
                        refreshed_sdk = true;
                        match res {
                            Ok(()) => pending_toasts.push((
                                ToastKind::Success,
                                id.title().to_owned(),
                                "Installed and SHA-256 verified.".to_owned(),
                            )),
                            Err(e) => pending_toasts.push((
                                ToastKind::Error,
                                format!("{} failed", id.title()),
                                e,
                            )),
                        }
                    }
                    BgEvent::PrecompileDone(res) => {
                        done = true;
                        refreshed_cache = true;
                        self.precompile_ctrl = None;
                        self.runtime_running = paths::is_runtime_running();
                        match res {
                            Ok(summary) => pending_toasts.push((
                                ToastKind::Success,
                                "Precompile finished".to_owned(),
                                summary,
                            )),
                            Err(e) => pending_toasts.push((
                                ToastKind::Error,
                                "Precompile failed".to_owned(),
                                e,
                            )),
                        }
                    }
                    BgEvent::UpdateDone(info) => {
                        done = true;
                        pending_toasts.push((
                            ToastKind::Info,
                            "Update check".to_owned(),
                            info.message.clone(),
                        ));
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
        for (kind, title, detail) in pending_toasts {
            self.notify(kind, title, detail);
        }
    }

    pub(super) fn start_sdk_download(&mut self, id: SdkId) {
        if self.bg_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let bin_dir = self.root.bin_dir.clone();
        self.busy_label = Some(format!("Downloading {}...", id.title()));
        self.bg_rx = Some(rx);
        self.toasts.push(ToastKind::Info, id.title(), "Downloading...");
        std::thread::spawn(move || {
            let res = deps::install_sdk(&bin_dir, id, |msg| {
                let _ = tx.send(BgEvent::Progress(msg));
            })
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(BgEvent::SdkDone(id, res));
        });
    }

    pub(super) fn start_precompile(&mut self) {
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
        self.toasts
            .push(ToastKind::Info, "Precompile started", "Warming shaders & pipelines...");
        std::thread::spawn(move || {
            let res = play::precompile_shaders_streaming(&root, &cfg, &ctrl_bg, |line| {
                let _ = tx.send(BgEvent::Progress(line));
            })
            .map_err(|e| play::strip_ansi(&format!("{e:#}")));
            let _ = tx.send(BgEvent::PrecompileDone(res));
        });
    }

    pub(super) fn start_update_check(&mut self) {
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

    pub(super) fn launch_game(&mut self, ctx: &egui::Context) {
        if self.runtime_running {
            self.notify(ToastKind::Warning, "Already running", "kaixabank.exe is already active.");
            return;
        }
        match play::build_launch_plan(&self.root, &self.cfg, &self.sdks)
            .and_then(|plan| play::spawn_game(&plan, &self.root.logs_dir()))
        {
            Ok((child, log_path)) => {
                self.runtime_running = true;
                self.running_child = Some((child, log_path));
                self.notify(ToastKind::Success, "Runtime started", "Logging to logs\\last_run.log");
                if self.cfg.close_on_launch {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                self.notify(ToastKind::Error, "Launch failed", format!("{e:#}"));
            }
        }
    }

    fn stop_active(&mut self, lang: UiLang) {
        if let Some(ctrl) = self.precompile_ctrl.take() {
            match ctrl.cancel() {
                Ok(_) => {
                    self.bg_rx = None;
                    self.busy_label = None;
                    self.runtime_running = paths::is_runtime_running();
                    self.refresh_caches();
                    self.notify(
                        ToastKind::Info,
                        pick(lang, "Precompile stopped", "Precompilación detenida"),
                        "",
                    );
                }
                Err(e) => {
                    self.precompile_ctrl = Some(ctrl);
                    self.notify(ToastKind::Error, "Stop failed", format!("{e:#}"));
                }
            }
        } else {
            let pid = self.running_child.as_ref().map(|(c, _)| c.id());
            match play::stop_running_instance(pid) {
                Ok(()) => {
                    self.notify(
                        ToastKind::Info,
                        pick(lang, "Stop signal sent", "Señal de parada enviada"),
                        pick(
                            lang,
                            "Flushing pipeline caches cleanly...",
                            "Guardando cachés de pipelines...",
                        ),
                    );
                }
                Err(e) => {
                    self.notify(ToastKind::Error, "Stop failed", format!("{e:#}"));
                }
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
                        format!("Exited unexpectedly ({code}). Check logs\\last_run.log.")
                    } else {
                        format!("{code}: {tail}")
                    };
                    self.notify(ToastKind::Error, "kaixabank.exe failed", msg);
                } else {
                    self.notify(ToastKind::Info, "Runtime closed", "Exited cleanly.");
                }
            }
            Ok(None) => self.runtime_running = true,
            Err(_) => {
                self.running_child = None;
                self.runtime_running = paths::is_runtime_running();
            }
        }
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, lang: UiLang, pal: &Palette) {
        let target_w = if self.sidebar_collapsed { 64.0 } else { 196.0 };
        let sidebar_w =
            ctx.animate_value_with_time(egui::Id::unique("kaixabank_sidebar_w"), target_w, 0.20);
        let expand_t = ((sidebar_w - 64.0) / (196.0 - 64.0)).clamp(0.0, 1.0);
        let show_labels = expand_t > 0.30;

        egui::Panel::left("kaixabank_sidebar")
            .exact_size(sidebar_w)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(pal.sidebar)
                    .inner_margin(Margin::symmetric(10, 14))
                    .stroke(Stroke::new(1.0, pal.border_subtle)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if !self.sidebar_collapsed {
                        paint_logo(ui, 30.0, pal);
                        if show_labels {
                            let alpha = (((expand_t - 0.30) / 0.70).clamp(0.0, 1.0) * 255.0).round() as u8;
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new("KAIXABANK")
                                        .size(13.5)
                                        .strong()
                                        .color(with_alpha(pal.text_primary, alpha)),
                                );
                                badge(
                                    ui,
                                    &format!("v{}", self.root.version),
                                    with_alpha(pal.accent_soft, alpha),
                                    with_alpha(pal.accent_bright, alpha),
                                );
                            });
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if sidebar_icon_btn(ui, "sb_collapse", IconKind::ChevronLeft, pal) {
                                self.sidebar_collapsed = true;
                            }
                        });
                    } else {
                        ui.vertical_centered(|ui| {
                            paint_logo(ui, 30.0, pal);
                            ui.add_space(6.0);
                            if sidebar_icon_btn(ui, "sb_expand", IconKind::ChevronRight, pal) {
                                self.sidebar_collapsed = false;
                            }
                        });
                    }
                });

                ui.add_space(16.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                for t in Tab::ALL {
                    let active = self.tab == t;
                    let item_id = ui.make_persistent_id(("nav_tab", t as u8));
                    let row_w = ui.available_width().max(40.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(row_w, 36.0), Sense::click());
                    if resp.clicked() {
                        self.switch_tab(t);
                    }
                    if resp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let act_t = ctx.animate_bool_with_time(item_id.with("a"), active, 0.15);
                    let hov_t =
                        ctx.animate_bool_with_time(item_id.with("h"), resp.hovered() && !active, 0.12);
                    let bg = lerp_color(
                        lerp_color(Color32::TRANSPARENT, pal.control, hov_t),
                        pal.accent_soft,
                        act_t,
                    );
                    let border =
                        lerp_color(Color32::TRANSPARENT, with_alpha(pal.accent, 110), act_t);
                    let fg = lerp_color(
                        lerp_color(pal.text_secondary, pal.text_primary, hov_t),
                        pal.accent_bright,
                        act_t,
                    );
                    let p = ui.painter();
                    if bg.a() > 0 {
                        p.rect(
                            rect,
                            CornerRadius::same(10),
                            bg,
                            Stroke::new(1.0, border),
                            StrokeKind::Inside,
                        );
                    }
                    if act_t > 0.05 {
                        let bar_h = 16.0 * act_t;
                        let bar_rect = egui::Rect::from_center_size(
                            pos2(rect.left() + 2.5, rect.center().y),
                            vec2(3.0, bar_h),
                        );
                        p.rect_filled(
                            bar_rect,
                            CornerRadius::same(2),
                            with_alpha(pal.accent_bright, (act_t * 255.0).round() as u8),
                        );
                    }
                    let icon_cx = if show_labels { rect.left() + 19.0 } else { rect.center().x };
                    let icon_rect = egui::Rect::from_center_size(
                        pos2(icon_cx, rect.center().y),
                        Vec2::splat(16.0),
                    );
                    paint_icon(p, icon_rect, t.icon(), fg);
                    if show_labels {
                        let text_alpha = (((expand_t - 0.30) / 0.70).clamp(0.0, 1.0) * 255.0).round() as u8;
                        p.text(
                            pos2(rect.left() + 36.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            t.nav_label(lang),
                            egui::FontId::proportional(13.0),
                            with_alpha(fg, text_alpha),
                        );
                    } else if resp.hovered() {
                        resp.on_hover_text(t.nav_label(lang));
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let mode_lbl = match self.theme_mode {
                        ThemeMode::Dark => pick(lang, "Light mode", "Modo claro"),
                        ThemeMode::Light => pick(lang, "Dark mode", "Modo oscuro"),
                    };
                    let btn_w = ui.available_width().max(40.0);
                    let (trect, tresp) = ui.allocate_exact_size(vec2(btn_w, 34.0), Sense::click());
                    if tresp.clicked() {
                        self.toggle_theme(ctx);
                    }
                    if tresp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let thov = ctx.animate_bool_with_time(
                        egui::Id::unique("theme_btn_h"),
                        tresp.hovered(),
                        0.12,
                    );
                    let tbg = lerp_color(pal.control, pal.control_hover, thov);
                    let tp = ui.painter();
                    tp.rect(
                        trect,
                        CornerRadius::same(10),
                        tbg,
                        Stroke::new(1.0, pal.border_subtle),
                        StrokeKind::Inside,
                    );
                    let icx = if show_labels { trect.left() + 18.0 } else { trect.center().x };
                    let irect =
                        egui::Rect::from_center_size(pos2(icx, trect.center().y), Vec2::splat(14.0));
                    match self.theme_mode {
                        ThemeMode::Dark => paint_icon(tp, irect, IconKind::Sun, pal.text_secondary),
                        ThemeMode::Light => paint_moon_cutout(tp, irect, pal.text_secondary, tbg),
                    }
                    if show_labels {
                        let text_alpha = (((expand_t - 0.30) / 0.70).clamp(0.0, 1.0) * 255.0).round() as u8;
                        tp.text(
                            pos2(trect.left() + 35.0, trect.center().y),
                            egui::Align2::LEFT_CENTER,
                            mode_lbl,
                            egui::FontId::proportional(12.5),
                            with_alpha(pal.text_secondary, text_alpha),
                        );
                    } else if tresp.hovered() {
                        tresp.on_hover_text(mode_lbl);
                    }

                    if expand_t > 0.75 {
                        let total_cache =
                            self.cache_sizes.0 + self.cache_sizes.1 + self.cache_sizes.2;
                        Frame::new()
                            .fill(pal.card)
                            .stroke(Stroke::new(1.0, pal.border_subtle))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 3.0;
                                telemetry_line(
                                    ui,
                                    pick(lang, "Cache", "Caché"),
                                    &format_bytes(total_cache),
                                    pal,
                                );
                                telemetry_line(
                                    ui,
                                    "Alloc",
                                    match self.cfg.allocator {
                                        AllocatorMode::System => "System",
                                        AllocatorMode::Mimalloc => "mimalloc",
                                    },
                                    pal,
                                );
                                telemetry_line(
                                    ui,
                                    pick(lang, "Threads", "Hilos"),
                                    &self.hw.cpu_threads.to_string(),
                                    pal,
                                );
                            });
                    }
                });
            });
    }

    fn draw_dock(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, lang: UiLang, pal: &Palette) {
        let (out_w, out_h) = output_size(&self.cfg, &self.hw);
        let up_summary = if self.cfg.upscaler.eq_ignore_ascii_case("off") {
            "Native".to_owned()
        } else {
            let (rw, rh) = render_dimensions(out_w, out_h, &self.cfg.upscaler_mode);
            format!(
                "{} {} ({rw}×{rh})",
                self.cfg.upscaler.to_ascii_uppercase(),
                self.cfg.upscaler_mode
            )
        };
        let console_lbl = if self.cfg.console == "series-s" {
            "Series S"
        } else {
            "Series X"
        };
        let summary_line = format!(
            "{} · {}, {}, {out_w}×{out_h}",
            self.cfg.preset.label(),
            console_lbl,
            up_summary
        );

        egui::Panel::bottom("kaixabank_dock")
            .frame(
                Frame::new()
                    .fill(pal.canvas)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                Frame::new()
                    .fill(pal.card_elevated)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(14))
                    .shadow(pal.dock_shadow())
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let game_ok = check_game_dir(&self.cfg.game_dir) == GameExeStatus::Ready;
                            let engine_ok = self.root.runtime_available();
                            let precompile_active = self
                                .precompile_ctrl
                                .as_ref()
                                .is_some_and(|c| !c.is_canceled());

                            let dot_col = if self.runtime_running {
                                pal.good
                            } else if !engine_ok {
                                pal.bad
                            } else if !game_ok || !self.sdks.has_agility() {
                                pal.warn
                            } else {
                                pal.accent_bright
                            };
                            let (drect, _) =
                                ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            ui.painter().circle_filled(drect.center(), 4.5, dot_col);
                            if self.runtime_running {
                                ui.painter().circle_stroke(
                                    drect.center(),
                                    7.0,
                                    Stroke::new(1.0, with_alpha(dot_col, 95)),
                                );
                            }

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    badge(
                                        ui,
                                        &format!("v{}", self.root.version),
                                        pal.accent_soft,
                                        pal.accent_bright,
                                    );
                                    ui.label(
                                        RichText::new(if self.runtime_running {
                                            format!("Running · {summary_line}")
                                        } else {
                                            format!("Ready to play · {summary_line}")
                                        })
                                        .size(12.5)
                                        .strong()
                                        .color(pal.text_primary),
                                    );
                                });
                                if let Some(busy) = &self.busy_label {
                                    ui.label(
                                        RichText::new(busy)
                                            .size(11.5)
                                            .color(pal.accent_bright),
                                    );
                                } else if !game_ok {
                                    ui.label(
                                        RichText::new(pick(
                                            lang,
                                            "Select the folder containing game_scarlett_master.exe in Settings -> Game.",
                                            "Selecciona la carpeta con game_scarlett_master.exe en Ajustes -> Juego.",
                                        ))
                                        .size(11.5)
                                        .color(pal.warn),
                                    );
                                } else if !self.sdks.has_agility() {
                                    ui.label(
                                        RichText::new(pick(
                                            lang,
                                            "D3D12 Agility SDK missing in bin\\D3D12\\ — download it in System.",
                                            "Falta D3D12 Agility SDK en bin\\D3D12\\ — descárgalo en Sistema.",
                                        ))
                                        .size(11.5)
                                        .color(pal.warn),
                                    );
                                } else if let Some((msg, is_err)) = &self.banner {
                                    ui.label(
                                        RichText::new(msg).size(11.5).color(if *is_err {
                                            pal.bad
                                        } else {
                                            pal.text_muted
                                        }),
                                    );
                                }
                            });

                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if self.runtime_running || precompile_active {
                                    if styled_button(
                                        ui,
                                        pick(lang, "STOP", "DETENER"),
                                        Some(IconKind::Stop),
                                        ButtonStyle::Danger,
                                        true,
                                        vec2(140.0, 38.0),
                                        pal,
                                    ) {
                                        self.stop_active(lang);
                                    }
                                } else {
                                    let can_play = game_ok && engine_ok && self.bg_rx.is_none();
                                    if styled_button(
                                        ui,
                                        pick(lang, "PLAY", "JUGAR"),
                                        Some(IconKind::Play),
                                        ButtonStyle::Primary,
                                        can_play,
                                        vec2(150.0, 38.0),
                                        pal,
                                    ) {
                                        self.launch_game(ctx);
                                    }
                                }
                                ui.add_space(10.0);
                                if pill_toggle(
                                    ui,
                                    "dock_close_on_play",
                                    pick(lang, "Close on play", "Cerrar al jugar"),
                                    &mut self.cfg.close_on_launch,
                                    pal,
                                ) {
                                    self.save_cfg();
                                }
                            });
                        });
                    });
            });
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

        let tab_elapsed = self.tab_changed_at.elapsed().as_secs_f32();
        if self.bg_rx.is_some()
            || self.running_child.is_some()
            || self.toasts.has_active()
            || tab_elapsed < 0.25
        {
            ctx.request_repaint_after(Duration::from_millis(
                if tab_elapsed < 0.25 || self.toasts.has_active() {
                    16
                } else {
                    80
                },
            ));
        }

        let lang = self.lang();
        let pal = Palette::for_mode(self.theme_mode);

        // 1. Floating bottom launch dock
        self.draw_dock(ui, &ctx, lang, &pal);
        // 2. Collapsible left sidebar
        self.draw_sidebar(ui, &ctx, lang, &pal);
        // 3. Right live VRAM estimator + contextual setting inspector
        inspector::draw_inspector(self, ui, lang, &pal);

        // 4. Main central workspace
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(pal.canvas)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ui, |ui| {
                // Header row
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(self.tab.heading(lang))
                                .size(20.0)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.label(
                            RichText::new(self.tab.subtitle(lang))
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        // Profile selector
                        let active_prof = self.profiles.active.clone();
                        let names = self.profiles.names.clone();
                        egui::ComboBox::from_id_salt("hdr_profile")
                            .width(120.0)
                            .selected_text(&active_prof)
                            .show_ui(ui, |ui| {
                                for n in &names {
                                    if ui.selectable_label(*n == active_prof, n).clicked()
                                        && *n != active_prof
                                    {
                                        match self.profiles.switch_to(&self.root, n) {
                                            Ok(loaded) => {
                                                self.cfg = loaded;
                                                let _ = self.cfg.save(&self.root.ini_path());
                                                self.notify(ToastKind::Info, "Profile loaded", n);
                                            }
                                            Err(e) => {
                                                self.notify(ToastKind::Error, "Profile error", e.to_string());
                                            }
                                        }
                                    }
                                }
                                ui.separator();
                                if ui.button(pick(lang, "Duplicate current", "Duplicar actual")).clicked() {
                                    match self.profiles.duplicate(&self.root, &active_prof, &self.cfg) {
                                        Ok(n) => self.notify(ToastKind::Success, "Profile duplicated", n),
                                        Err(e) => self.notify(ToastKind::Error, "Duplicate failed", e.to_string()),
                                    }
                                }
                                if ui.button(pick(lang, "New profile...", "Nuevo perfil...")).clicked() {
                                    self.show_profile_editor = true;
                                }
                                if names.len() > 1 && ui.button(pick(lang, "Delete current", "Eliminar actual")).clicked() {
                                    match self.profiles.delete(&self.root, &active_prof) {
                                        Ok(Some(loaded)) => {
                                            self.cfg = loaded;
                                            let _ = self.cfg.save(&self.root.ini_path());
                                            self.notify(ToastKind::Info, "Profile deleted", active_prof);
                                        }
                                        Ok(None) => self.notify(ToastKind::Info, "Profile deleted", active_prof),
                                        Err(e) => self.notify(ToastKind::Error, "Delete failed", e.to_string()),
                                    }
                                }
                            });

                        ui.add_space(4.0);
                        let cur_lang = self.cfg.language.clone();
                        egui::ComboBox::from_id_salt("hdr_lang")
                            .width(80.0)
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

                if self.show_profile_editor {
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(pick(lang, "New profile name:", "Nombre del perfil:")).size(12.0));
                                ui.add(egui::TextEdit::singleline(&mut self.new_profile_name).desired_width(180.0));
                                if styled_button(ui, pick(lang, "Create", "Crear"), None, ButtonStyle::Primary, true, vec2(0.0, 26.0), &pal) {
                                    let name = self.new_profile_name.clone();
                                    match self.profiles.create(&self.root, &name, &self.cfg) {
                                        Ok(created) => {
                                            self.new_profile_name.clear();
                                            self.show_profile_editor = false;
                                            self.notify(ToastKind::Success, "Profile created", created);
                                        }
                                        Err(e) => self.notify(ToastKind::Error, "Profile error", e.to_string()),
                                    }
                                }
                                if styled_button(ui, pick(lang, "Cancel", "Cancelar"), None, ButtonStyle::Normal, true, vec2(0.0, 26.0), &pal) {
                                    self.show_profile_editor = false;
                                }
                            });
                        });
                }

                ui.add_space(10.0);

                let enter_t = ease_out_cubic((tab_elapsed / 0.16).clamp(0.0, 1.0));
                let slide_y = (1.0 - enter_t) * 8.0;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if slide_y > 0.2 {
                            ui.add_space(slide_y);
                        }
                        match self.tab {
                            Tab::Settings => tabs::draw_settings_tab(self, ui, &ctx, lang, &pal),
                            Tab::Saves => tabs::draw_saves_tab(self, ui, lang, &pal),
                            Tab::Mods => tabs::draw_mods_tab(self, ui, lang, &pal),
                            Tab::System => tabs::draw_system_tab(self, ui, lang, &pal),
                        }
                        ui.add_space(16.0);
                    });
            });

        // 5. Floating toast overlay
        self.toasts.show(&ctx, &pal);
    }
}

fn sidebar_icon_btn(ui: &mut egui::Ui, id: &str, kind: IconKind, pal: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hov = ui
        .ctx()
        .animate_bool_with_time(ui.make_persistent_id(id), resp.hovered(), 0.12);
    let bg = lerp_color(Color32::TRANSPARENT, pal.control_hover, hov);
    let fg = lerp_color(pal.text_muted, pal.text_primary, hov);
    if bg.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    }
    let irect = egui::Rect::from_center_size(rect.center(), Vec2::splat(13.0));
    paint_icon(ui.painter(), irect, kind, fg);
    resp.clicked()
}

fn telemetry_line(ui: &mut egui::Ui, label: &str, value: &str, pal: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.0).color(pal.text_muted));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(11.0).strong().color(pal.text_secondary));
        });
    });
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
    std::fs::read_dir(d).map_or(0, |rd| {
        rd.flatten()
            .filter(|e| e.metadata().is_ok_and(|m| m.is_file()))
            .count()
    })
}
