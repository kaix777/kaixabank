//! Tab views for Kaixabank Launcher:
//! - Settings (Graphics, Display, Controls, Game, Launcher, Advanced)
//! - Saves
//! - Mods
//! - System (Hardware, ReBAR, Driver, SDKs, Caches, Precompile, Logs, Diagnostics, Updates)

use eframe::egui::{self, Align, CornerRadius, Frame, Margin, RichText, Sense, Stroke, vec2};

use super::KaixabankApp;
use super::icons::IconKind;
use super::theme::{Palette, with_alpha};
use super::toasts::ToastKind;
use super::widgets::{
    ButtonStyle, badge, card, card_title, clean_slider_u32, pill_toggle, pill_toggle_row,
    segmented_pills, segmented_pills_str, status_row, styled_button,
};
use crate::config::{
    AbTriState, AllocatorMode, LauncherConfig, QualityPreset, WarmManifestMode, pull_f10_changes,
    settings_ini_path, sync_to_settings_ini,
};
use crate::deps::{SdkHealth, SdkId};
use crate::paths::{
    GameExeStatus, check_game_dir, format_bytes, open_in_explorer, open_url, pick_folder,
    read_title_id,
};
use crate::play;
use crate::system::{
    GpuVendor, SUPPORTED_RES, compact_gpu_name, output_size, recommended_preset_id,
    render_dimensions,
};
use crate::texts::{UiLang, pick};

fn matches_filter(query: &str, show_changed: bool, label: &str, is_modified: bool) -> bool {
    if show_changed && !is_modified {
        return false;
    }
    let q = query.trim().to_ascii_lowercase();
    q.is_empty() || label.to_ascii_lowercase().contains(&q)
}

fn modified_dot(ui: &mut egui::Ui, is_modified: bool, pal: &Palette) {
    if is_modified {
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.0, pal.warn);
    }
}

pub(super) fn draw_settings_tab(
    app: &mut KaixabankApp,
    ui: &mut egui::Ui,
    _ctx: &egui::Context,
    lang: UiLang,
    pal: &Palette,
) {
    // Subtab pills
    let subtabs = [
        (0u8, pick(lang, "Graphics", "Gráficos")),
        (1u8, pick(lang, "Display", "Pantalla")),
        (2u8, pick(lang, "Controls", "Controles")),
        (3u8, pick(lang, "Game", "Juego")),
        (4u8, pick(lang, "Launcher", "Lanzador")),
        (5u8, pick(lang, "Advanced", "Avanzado")),
    ];
    let prev_sub = app.settings_subtab;
    segmented_pills(ui, "settings_subtab", &mut app.settings_subtab, &subtabs, pal);
    if app.settings_subtab != prev_sub {
        app.confirm_reset_section = false;
    }

    ui.add_space(10.0);

    // Search + Show changed + Reset section toolbar
    let changed_n = app.cfg.changed_count();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.add(
            egui::TextEdit::singleline(&mut app.search_query)
                .hint_text(pick(lang, "Find a setting...", "Buscar un ajuste..."))
                .desired_width(190.0),
        );
        if !app.search_query.is_empty()
            && styled_button(ui, "×", None, ButtonStyle::Normal, true, vec2(26.0, 26.0), pal)
        {
            app.search_query.clear();
        }
        let ch_lbl = format!("{} ({changed_n})", pick(lang, "Show changed", "Modificados"));
        if styled_button(
            ui,
            &ch_lbl,
            None,
            if app.show_changed_only {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Normal
            },
            true,
            vec2(0.0, 26.0),
            pal,
        ) {
            app.show_changed_only = !app.show_changed_only;
        }
        if app.confirm_reset_section {
            if styled_button(
                ui,
                pick(lang, "Confirm reset", "Confirmar"),
                None,
                ButtonStyle::Danger,
                true,
                vec2(0.0, 26.0),
                pal,
            ) {
                let sec = app.active_section_key();
                app.cfg.reset_section(sec);
                app.confirm_reset_section = false;
                app.save_cfg();
                app.notify(ToastKind::Info, "Section reset", sec);
            }
            if styled_button(
                ui,
                pick(lang, "Cancel", "Cancelar"),
                None,
                ButtonStyle::Normal,
                true,
                vec2(0.0, 26.0),
                pal,
            ) {
                app.confirm_reset_section = false;
            }
        } else if styled_button(
            ui,
            pick(lang, "Reset section", "Restablecer sección"),
            None,
            ButtonStyle::Normal,
            true,
            vec2(0.0, 26.0),
            pal,
        ) {
            app.confirm_reset_section = true;
        }
    });

    ui.add_space(12.0);

    match app.settings_subtab {
        0 => draw_graphics_subtab(app, ui, lang, pal),
        1 => draw_display_subtab(app, ui, lang, pal),
        2 => draw_controls_subtab(app, ui, lang, pal),
        3 => draw_game_subtab(app, ui, lang, pal),
        4 => draw_launcher_subtab(app, ui, lang, pal),
        _ => draw_advanced_subtab(app, ui, lang, pal),
    }
}

fn draw_graphics_subtab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let d = LauncherConfig::default();
    let is_nv = app.is_nvidia();
    let rec_id = recommended_preset_id(&app.hw);
    let rec_label = QualityPreset::from_str(rec_id).label();
    let gpu_short = compact_gpu_name(&app.hw.gpu_name);
    let (out_w, out_h) = output_size(&app.cfg, &app.hw);

    // Hardware headline & 5 Preset Cards
    card(ui, pal, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{rec_label} fits your {gpu_short}"))
                    .size(16.0)
                    .strong()
                    .color(pal.text_primary),
            );
            badge(
                ui,
                &format!("{:.1} GB VRAM", app.hw.vram_gb),
                pal.control,
                pal.text_secondary,
            );
            if app.cfg.preset == QualityPreset::Custom {
                badge(ui, "Custom", pal.warn_bg, pal.warn);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if styled_button(
                    ui,
                    pick(lang, "Recommended", "Recomendados"),
                    Some(IconKind::Sparkles),
                    ButtonStyle::Normal,
                    true,
                    vec2(0.0, 26.0),
                    pal,
                ) {
                    let summary = app.cfg.apply_recommended(&app.hw, &app.root);
                    app.save_cfg();
                    app.notify(
                        ToastKind::Success,
                        pick(lang, "Recommended applied", "Recomendados aplicados"),
                        summary,
                    );
                }
            });
        });
        ui.add_space(8.0);
        ui.columns(5, |cols| {
            let all = [
                QualityPreset::MaxFps,
                QualityPreset::Performance,
                QualityPreset::Balanced,
                QualityPreset::Quality,
                QualityPreset::Custom,
            ];
            for (idx, preset) in all.into_iter().enumerate() {
                let ui_c = &mut cols[idx];
                let active = app.cfg.preset == preset;
                let is_rec = preset.as_str() == rec_id;
                let bg = if active { pal.accent_soft } else { pal.control };
                let border = if active {
                    pal.accent_bright
                } else {
                    pal.border_subtle
                };
                let resp = Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(if active { 1.5 } else { 1.0 }, border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 10))
                    .show(ui_c, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(preset.label())
                                    .size(12.5)
                                    .strong()
                                    .color(if active {
                                        pal.accent_bright
                                    } else {
                                        pal.text_primary
                                    }),
                            );
                            if is_rec {
                                ui.add_space(2.0);
                                badge(ui, pick(lang, "Fits", "Ideal"), pal.good_bg, pal.good);
                            } else {
                                ui.add_space(18.0);
                            }
                        });
                    })
                    .response;
                let click_resp = ui_c.interact(resp.rect, ui_c.scope_id().with(("preset_card", idx)), Sense::click());
                if click_resp.hovered() {
                    app.set_help(preset.label(), preset.hint(), rec_label, false, None);
                }
                if click_resp.clicked() && preset != QualityPreset::Custom {
                    app.cfg.apply_preset(preset, is_nv);
                    app.save_cfg();
                    app.notify(ToastKind::Success, "Preset applied", preset.label());
                }
            }
        });
    });

    ui.add_space(12.0);

    let mut changed = false;
    let q = app.search_query.clone();
    let only_ch = app.show_changed_only;

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Console, Upscaling & Sharpness", "Consola, Reescalado y Nitidez"), pal);
        egui::Grid::new("gfx_main_grid")
            .num_columns(2)
            .spacing([22.0, 12.0])
            .show(ui, |ui| {
                // Console quality (Series S / Series X only)
                let console_mod = app.cfg.console != d.console;
                if matches_filter(&q, only_ch, "Console quality Series S Series X", console_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, console_mod, pal);
                        ui.label(RichText::new(pick(lang, "Console quality", "Calidad de consola")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Console quality",
                            "Selects native Xbox Series S or Xbox Series X target budgets and rendering profile.",
                            "Series X",
                            console_mod,
                            Some("console"),
                        );
                    }
                    if segmented_pills_str(
                        ui,
                        "gfx_console",
                        &mut app.cfg.console,
                        &[("series-s", "Series S"), ("series-x", "Series X")],
                        pal,
                    ) {
                        if app.cfg.console == "series-s" && app.cfg.upscaler_mode == "native" {
                            app.cfg.upscaler_mode = "quality".to_owned();
                        }
                        changed = true;
                    }
                    ui.end_row();
                }

                // Upscaling
                let up_mod = app.cfg.upscaler != d.upscaler;
                if matches_filter(&q, only_ch, "Upscaling FSR DLSS", up_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, up_mod, pal);
                        ui.label(RichText::new(pick(lang, "Upscaling", "Reescalado")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Upscaling",
                            "Replaces the title's built-in TAA2 upscaler with AMD FSR or NVIDIA DLSS.",
                            "Off",
                            up_mod,
                            Some("upscaler"),
                        );
                    }
                    if segmented_pills_str(
                        ui,
                        "gfx_upscaler",
                        &mut app.cfg.upscaler,
                        &[("off", "Off"), ("fsr", "AMD FSR"), ("dlss", "NVIDIA DLSS")],
                        pal,
                    ) {
                        changed = true;
                    }
                    ui.end_row();
                }

                // Upscaling mode (showing exact internal render resolution)
                if app.cfg.upscaler != "off" {
                    let mode_mod = app.cfg.upscaler_mode != d.upscaler_mode;
                    if matches_filter(&q, only_ch, "Upscaling mode resolution", mode_mod) {
                        let r = ui.horizontal(|ui| {
                            modified_dot(ui, mode_mod, pal);
                            ui.label(RichText::new(pick(lang, "Upscaling mode", "Modo de reescalado")).color(pal.text_secondary));
                        }).response;
                        let (cur_rw, cur_rh) = render_dimensions(out_w, out_h, &app.cfg.upscaler_mode);
                        if r.hovered() {
                            app.set_help(
                                "Upscaling mode",
                                &format!("Controls internal render resolution before upscaling to {out_w}×{out_h}. Currently {cur_rw}×{cur_rh}."),
                                "Quality",
                                mode_mod,
                                Some("upscaler_mode"),
                            );
                        }
                        let cur_lbl = format!("{} ({cur_rw}×{cur_rh})", app.cfg.upscaler_mode);
                        egui::ComboBox::from_id_salt("gfx_up_mode")
                            .width(220.0)
                            .selected_text(cur_lbl)
                            .show_ui(ui, |ui| {
                                let modes: &[(&str, &str)] = if app.cfg.console == "series-s" {
                                    &[
                                        ("quality", "Quality"),
                                        ("balanced", "Balanced"),
                                        ("performance", "Performance"),
                                        ("ultra performance", "Ultra Performance"),
                                    ]
                                } else {
                                    &[
                                        ("native", "Native AA"),
                                        ("quality", "Quality"),
                                        ("balanced", "Balanced"),
                                        ("performance", "Performance"),
                                        ("ultra performance", "Ultra Performance"),
                                    ]
                                };
                                for &(val, name) in modes {
                                    let (rw, rh) = render_dimensions(out_w, out_h, val);
                                    let lbl = format!("{name} ({rw}×{rh})");
                                    if ui
                                        .selectable_value(&mut app.cfg.upscaler_mode, val.to_owned(), lbl)
                                        .clicked()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        ui.end_row();
                    }

                    // Sharpening filter
                    let sf_mod = app.cfg.upscaler_sharpener != d.upscaler_sharpener;
                    if matches_filter(&q, only_ch, "Sharpening filter RCAS CAS NIS", sf_mod) {
                        let r = ui.horizontal(|ui| {
                            modified_dot(ui, sf_mod, pal);
                            ui.label(RichText::new(pick(lang, "Sharpening filter", "Filtro de nitidez")).color(pal.text_secondary));
                        }).response;
                        if r.hovered() {
                            app.set_help(
                                "Sharpening filter",
                                "Selects RCAS (robust contrast-adaptive), CAS (AMD contrast-adaptive), or NIS (NVIDIA Image Scaling) sharpening.",
                                "RCAS",
                                sf_mod,
                                Some("upscaler_sharpener"),
                            );
                        }
                        if segmented_pills_str(
                            ui,
                            "gfx_sharpener",
                            &mut app.cfg.upscaler_sharpener,
                            &[("rcas", "RCAS"), ("cas", "CAS"), ("nis", "NIS")],
                            pal,
                        ) {
                            changed = true;
                        }
                        ui.end_row();
                    }

                    // Sharpness strength
                    let sh_mod = app.cfg.sharpening != d.sharpening;
                    if matches_filter(&q, only_ch, "Sharpness", sh_mod) {
                        let r = ui.horizontal(|ui| {
                            modified_dot(ui, sh_mod, pal);
                            ui.label(RichText::new(pick(lang, "Sharpness", "Nitidez")).color(pal.text_secondary));
                        }).response;
                        if r.hovered() {
                            app.set_help(
                                "Sharpness",
                                "Sharpening intensity applied after upscaling. Auto adapts to the active upscaler.",
                                "Auto",
                                sh_mod,
                                Some("sharpening"),
                            );
                        }
                        egui::ComboBox::from_id_salt("gfx_sharpness")
                            .width(120.0)
                            .selected_text(&app.cfg.sharpening)
                            .show_ui(ui, |ui| {
                                for val in ["auto", "off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.8", "1"] {
                                    if ui
                                        .selectable_value(&mut app.cfg.sharpening, val.to_owned(), val)
                                        .clicked()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        ui.end_row();
                    }

                    if app.cfg.upscaler == "fsr" && matches_filter(&q, only_ch, "FSR version", app.cfg.fsr_version != d.fsr_version) {
                        ui.label(RichText::new("FSR version").color(pal.text_secondary));
                        if segmented_pills_str(
                            ui,
                            "gfx_fsr_ver",
                            &mut app.cfg.fsr_version,
                            &[("auto", "auto"), ("3.1", "3.1"), ("4.0", "4.0")],
                            pal,
                        ) {
                            changed = true;
                        }
                        ui.end_row();
                    }
                }

                // Frame generation
                let fg_mod = app.cfg.frame_generation != d.frame_generation;
                if matches_filter(&q, only_ch, "Frame generation FG", fg_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, fg_mod, pal);
                        ui.label(RichText::new(pick(lang, "Frame generation", "Generación de fotogramas")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Frame generation",
                            "Generates intermediate frames using AMD FSR FG or NVIDIA DLSS FG. Requires upscaling.",
                            "Off",
                            fg_mod,
                            Some("frame_generation"),
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        if segmented_pills_str(
                            ui,
                            "gfx_fg",
                            &mut app.cfg.frame_generation,
                            &[("off", "Off"), ("2x", "2x"), ("3x", "3x"), ("4x", "4x")],
                            pal,
                        ) {
                            changed = true;
                        }
                        if app.cfg.frame_generation != "off"
                            && segmented_pills_str(
                                ui,
                                "gfx_fg_type",
                                &mut app.cfg.frame_generator,
                                &[("fsr", "FSR"), ("dlss", "DLSS")],
                                pal,
                            )
                        {
                            changed = true;
                        }
                    });
                    ui.end_row();
                }

                // Ray tracing
                let rt_mod = app.cfg.ray_tracing != d.ray_tracing;
                if matches_filter(&q, only_ch, "Ray tracing RT", rt_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, rt_mod, pal);
                        ui.label(RichText::new("Ray tracing").color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Ray tracing",
                            "Full keeps console RTGI and shadows; Reduced disables RT sun shadows; Off disables RT passes.",
                            "Full",
                            rt_mod,
                            Some("ray_tracing"),
                        );
                    }
                    if segmented_pills_str(
                        ui,
                        "gfx_rt",
                        &mut app.cfg.ray_tracing,
                        &[("full", "Full"), ("reduced", "Reduced"), ("off", "Off")],
                        pal,
                    ) {
                        changed = true;
                    }
                    ui.end_row();
                }

                // Low latency
                let lat_mod = app.cfg.reflex != d.reflex || app.cfg.antilag2 != d.antilag2;
                if matches_filter(&q, only_ch, "NVIDIA Reflex AMD Anti-Lag 2 latency", lat_mod) {
                    ui.label(RichText::new("Reflex / Anti-Lag 2").color(pal.text_secondary));
                    ui.horizontal_wrapped(|ui| {
                        if segmented_pills_str(
                            ui,
                            "gfx_reflex",
                            &mut app.cfg.reflex,
                            &[("off", "Reflex Off"), ("on", "On"), ("boost", "Boost")],
                            pal,
                        ) {
                            changed = true;
                        }
                        if segmented_pills_str(
                            ui,
                            "gfx_antilag",
                            &mut app.cfg.antilag2,
                            &[("off", "Anti-Lag Off"), ("on", "On")],
                            pal,
                        ) {
                            changed = true;
                        }
                    });
                    ui.end_row();
                }
            });
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "World, Density & Textures", "Mundo, Densidad y Texturas"), pal);
        egui::Grid::new("gfx_world_grid")
            .num_columns(2)
            .spacing([22.0, 12.0])
            .show(ui, |ui| {
                // Texture quality
                let tex_mod = app.cfg.texture_detail != d.texture_detail;
                if matches_filter(&q, only_ch, "Texture quality detail", tex_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, tex_mod, pal);
                        ui.label(RichText::new(pick(lang, "Texture quality", "Calidad de texturas")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Texture quality",
                            "Drops streamed texture mip levels to free VRAM on 8 GB GPUs. Full matches console.",
                            "Full",
                            tex_mod,
                            Some("texture_detail"),
                        );
                    }
                    if segmented_pills_str(
                        ui,
                        "gfx_tex",
                        &mut app.cfg.texture_detail,
                        &[("full", "Full"), ("1 level down", "1 down"), ("2 levels down", "2 down")],
                        pal,
                    ) {
                        changed = true;
                    }
                    ui.end_row();
                }

                // Draw distance
                let ds_mod = app.cfg.draw_scale != d.draw_scale;
                if matches_filter(&q, only_ch, "Draw distance scale LOD", ds_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, ds_mod, pal);
                        ui.label(RichText::new(pick(lang, "Draw distance", "Distancia de dibujado")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Draw distance",
                            "Scales object LOD, grass distance, and small-object culling together. 100% keeps console values intact.",
                            "100%",
                            ds_mod,
                            Some("draw_scale"),
                        );
                    }
                    egui::ComboBox::from_id_salt("gfx_draw_scale")
                        .width(120.0)
                        .selected_text(&app.cfg.draw_scale)
                        .show_ui(ui, |ui| {
                            for v in ["20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "125%", "150%"] {
                                if ui.selectable_value(&mut app.cfg.draw_scale, v.to_owned(), v).clicked() {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                }

                // Pedestrian density
                let cd_mod = app.cfg.crowd_density != d.crowd_density;
                if matches_filter(&q, only_ch, "Pedestrian crowd density", cd_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, cd_mod, pal);
                        ui.label(RichText::new(pick(lang, "Pedestrian density", "Densidad de peatones")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Pedestrian density",
                            "Live multiplier on ambient and scenario pedestrians. 100% leaves console density untouched.",
                            "100%",
                            cd_mod,
                            Some("crowd_density"),
                        );
                    }
                    egui::ComboBox::from_id_salt("gfx_crowd")
                        .width(120.0)
                        .selected_text(&app.cfg.crowd_density)
                        .show_ui(ui, |ui| {
                            for v in ["0%", "25%", "40%", "50%", "75%", "100%", "125%", "150%"] {
                                if ui.selectable_value(&mut app.cfg.crowd_density, v.to_owned(), v).clicked() {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                }

                // Traffic density
                let td_mod = app.cfg.traffic_density != d.traffic_density;
                if matches_filter(&q, only_ch, "Traffic vehicle density", td_mod) {
                    let r = ui.horizontal(|ui| {
                        modified_dot(ui, td_mod, pal);
                        ui.label(RichText::new(pick(lang, "Traffic density", "Densidad de tráfico")).color(pal.text_secondary));
                    }).response;
                    if r.hovered() {
                        app.set_help(
                            "Traffic density",
                            "Live multiplier on active road and parked vehicles. 100% leaves console density untouched.",
                            "100%",
                            td_mod,
                            Some("traffic_density"),
                        );
                    }
                    egui::ComboBox::from_id_salt("gfx_traffic")
                        .width(120.0)
                        .selected_text(&app.cfg.traffic_density)
                        .show_ui(ui, |ui| {
                            for v in ["0%", "25%", "40%", "50%", "75%", "100%", "125%", "150%"] {
                                if ui.selectable_value(&mut app.cfg.traffic_density, v.to_owned(), v).clicked() {
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();
                }

                if matches_filter(&q, only_ch, "Streaming Card Budget", app.cfg.stream_budget_mb != d.stream_budget_mb || app.cfg.card_budget_mb != d.card_budget_mb) {
                    ui.label(RichText::new("Stream / Card budget (MB)").color(pal.text_secondary));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Stream").color(pal.text_muted));
                        if ui.add(egui::TextEdit::singleline(&mut app.cfg.stream_budget_mb).desired_width(64.0)).changed() {
                            changed = true;
                        }
                        ui.label(RichText::new("Card").color(pal.text_muted));
                        if ui.add(egui::TextEdit::singleline(&mut app.cfg.card_budget_mb).desired_width(64.0)).changed() {
                            changed = true;
                        }
                    });
                    ui.end_row();
                }
            });

        if matches_filter(&q, only_ch, "Ultra quality experimental", app.cfg.quality_ultra != d.quality_ultra) {
            ui.add_space(10.0);
            if pill_toggle_row(
                ui,
                "gfx_ultra",
                pick(lang, "Ultra quality (Experimental)", "Calidad Ultra (Experimental)"),
                None,
                &mut app.cfg.quality_ultra,
                pal,
            ) {
                changed = true;
            }
        }
    });

    if changed {
        app.cfg.preset = app.cfg.matching_preset(is_nv);
        app.save_cfg();
    }
}

fn draw_display_subtab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Output & Window Mode", "Salida y Modo de Ventana"), pal);
        egui::Grid::new("disp_grid")
            .num_columns(2)
            .spacing([22.0, 12.0])
            .show(ui, |ui| {
                ui.label(RichText::new(pick(lang, "Monitor", "Monitor")).color(pal.text_secondary));
                let displays = app.hw.displays.clone();
                let mon_lbl = displays
                    .iter()
                    .find(|d| d.device.eq_ignore_ascii_case(&app.cfg.monitor))
                    .map_or_else(|| "Primary Monitor".to_owned(), |d| d.label.clone());
                egui::ComboBox::from_id_salt("disp_mon")
                    .width(240.0)
                    .selected_text(mon_lbl)
                    .show_ui(ui, |ui| {
                        if ui.selectable_value(&mut app.cfg.monitor, "primary".to_owned(), "Primary Monitor").clicked() {
                            app.save_cfg();
                        }
                        for d in &displays {
                            if ui.selectable_value(&mut app.cfg.monitor, d.device.clone(), &d.label).clicked() {
                                app.save_cfg();
                            }
                        }
                    });
                ui.end_row();

                ui.label(RichText::new(pick(lang, "Display mode", "Modo de pantalla")).color(pal.text_secondary));
                if segmented_pills_str(
                    ui,
                    "disp_mode",
                    &mut app.cfg.window_mode,
                    &[
                        ("borderless", pick(lang, "Borderless fullscreen", "Sin bordes")),
                        ("windowed", pick(lang, "Windowed", "Ventana")),
                    ],
                    pal,
                ) {
                    app.save_cfg();
                }
                ui.end_row();

                ui.label(RichText::new(pick(lang, "Resolution", "Resolución")).color(pal.text_secondary));
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("disp_res")
                        .width(150.0)
                        .selected_text(if app.cfg.resolution.eq_ignore_ascii_case("auto") {
                            format!("Auto ({}x{})", app.hw.primary_w, app.hw.primary_h)
                        } else {
                            app.cfg.resolution.clone()
                        })
                        .show_ui(ui, |ui| {
                            let auto_lbl = format!("Auto ({}x{})", app.hw.primary_w, app.hw.primary_h);
                            if ui
                                .selectable_value(&mut app.cfg.resolution, "auto".to_owned(), auto_lbl)
                                .clicked()
                            {
                                app.save_cfg();
                            }
                            let native = format!("{}x{}", app.hw.primary_w, app.hw.primary_h);
                            if !SUPPORTED_RES.contains(&native.as_str())
                                && ui
                                    .selectable_value(&mut app.cfg.resolution, native.clone(), format!("{native} (Monitor)"))
                                    .clicked()
                            {
                                app.save_cfg();
                            }
                            for r in SUPPORTED_RES {
                                if ui.selectable_value(&mut app.cfg.resolution, (*r).to_owned(), *r).clicked() {
                                    app.save_cfg();
                                }
                            }
                        });
                    if styled_button(
                        ui,
                        pick(lang, "1080p 1:1 Crisp", "1080p 1:1 Nítido"),
                        Some(IconKind::Sparkles),
                        ButtonStyle::Normal,
                        true,
                        vec2(0.0, 26.0),
                        pal,
                    ) {
                        app.cfg.resolution = "1920x1080".to_owned();
                        app.cfg.real_native_output = true;
                        app.cfg.window_mode = "borderless".to_owned();
                        app.cfg.upscaler = "off".to_owned();
                        app.cfg.scaling_mode = "1/1".to_owned();
                        app.cfg.preset = QualityPreset::Custom;
                        app.save_cfg();
                        app.notify(
                            ToastKind::Success,
                            "1080p 1:1 Native applied",
                            "Native 1920×1080 output + borderless (HUD plane disabled to avoid giant UI).",
                        );
                    }
                });
                ui.end_row();

                ui.label(RichText::new(pick(lang, "Title internal scale", "Escala interna")).color(pal.text_secondary));
                egui::ComboBox::from_id_salt("disp_scale")
                    .width(120.0)
                    .selected_text(&app.cfg.scaling_mode)
                    .show_ui(ui, |ui| {
                        for m in ["default", "1/1", "7/8", "3/4", "2/3", "1/2"] {
                            if ui.selectable_value(&mut app.cfg.scaling_mode, m.to_owned(), m).clicked() {
                                app.save_cfg();
                            }
                        }
                    });
                ui.end_row();
            });
        ui.add_space(10.0);
        if pill_toggle_row(
            ui,
            "disp_real_native",
            pick(lang, "Real 1:1 Native Output (prevents giant HUD at 1080p)", "Salida Nativa 1:1 Real (evita HUD gigante en 1080p)"),
            None,
            &mut app.cfg.real_native_output,
            pal,
        ) {
            if app.cfg.real_native_output && app.cfg.upscaler == "off" && app.cfg.scaling_mode == "default" {
                app.cfg.scaling_mode = "1/1".to_owned();
            }
            app.save_cfg();
        }
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Frame Rate Limit, VSync & Gamma", "Límite FPS, VSync y Brillo"), pal);
        if pill_toggle_row(
            ui,
            "disp_fps_limit",
            pick(lang, "Enable frame rate limit", "Activar límite de FPS"),
            None,
            &mut app.cfg.fps_limit_enabled,
            pal,
        ) {
            app.save_cfg();
        }
        if app.cfg.fps_limit_enabled {
            ui.add_space(8.0);
            let mut fps = app.cfg.frame_rate;
            let fps_txt = format!("{fps} fps");
            if clean_slider_u32(
                ui,
                "disp_fps_slider",
                pick(lang, "Frame rate limit", "Límite de FPS"),
                &mut fps,
                15,
                240,
                &fps_txt,
                pal,
            ) {
                app.cfg.frame_rate = fps;
                app.save_cfg();
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for q in [30u32, 40, 60, 120] {
                    if styled_button(
                        ui,
                        &format!("{q} fps"),
                        None,
                        if app.cfg.frame_rate == q {
                            ButtonStyle::Primary
                        } else {
                            ButtonStyle::Normal
                        },
                        true,
                        vec2(0.0, 26.0),
                        pal,
                    ) {
                        app.cfg.frame_rate = q;
                        app.save_cfg();
                    }
                }
            });
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("VSync").color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "disp_vsync",
                &mut app.cfg.sync_interval,
                &[("default", "default"), ("1", "1"), ("2", "2"), ("3", "3")],
                pal,
            ) {
                app.save_cfg();
            }
        });
        ui.add_space(10.0);
        if pill_toggle_row(
            ui,
            "disp_even_pacing",
            pick(lang, "Even frame pacing (FG)", "Frame pacing uniforme (FG)"),
            None,
            &mut app.cfg.even_frame_pacing,
            pal,
        ) {
            app.save_cfg();
        }
        ui.add_space(10.0);
        let mut g = app.cfg.gamma;
        let g_txt = format!("{g} / 30");
        if clean_slider_u32(
            ui,
            "disp_gamma",
            pick(lang, "Gamma (15 = 2.4 console default)", "Gamma (15 = 2.4 por defecto)"),
            &mut g,
            0,
            30,
            &g_txt,
            pal,
        ) {
            app.cfg.gamma = g;
            app.save_cfg();
        }
    });
}

fn draw_controls_subtab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let mut changed = false;
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Mouse, Keyboard & Gamepad", "Ratón, Teclado y Mando"), pal);
        if pill_toggle_row(ui, "ctrl_mnk", pick(lang, "Enable Mouse & Keyboard (bindings.ini)", "Activar Ratón y Teclado (bindings.ini)"), None, &mut app.cfg.mnk_enabled, pal) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(ui, "ctrl_native_aim", "NativeAim (1:1 Raw Camera)", None, &mut app.cfg.mouse_native_aim, pal) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(ui, "ctrl_invert_y", pick(lang, "Invert Y axis", "Invertir eje Y"), None, &mut app.cfg.invert_y, pal) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(ui, "ctrl_menu_mouse", pick(lang, "Mouse in Pause / Map Menu", "Ratón en menús / mapa"), None, &mut app.cfg.menu_mouse, pal) {
            changed = true;
        }
        ui.add_space(12.0);
        egui::Grid::new("ctrl_grid").num_columns(2).spacing([22.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Look Sensitivity", "Sensibilidad cámara")).color(pal.text_secondary));
            if ui.add(egui::TextEdit::singleline(&mut app.cfg.sensitivity).desired_width(110.0)).changed() {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new(pick(lang, "Aim Sensitivity", "Sensibilidad apuntado")).color(pal.text_secondary));
            if ui.add(egui::TextEdit::singleline(&mut app.cfg.aim_sensitivity).desired_width(110.0)).changed() {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Sprint mode").color(pal.text_secondary));
            if segmented_pills_str(ui, "ctrl_sprint", &mut app.cfg.sprint_mode, &[("click", "click"), ("hold", "hold"), ("tap", "tap"), ("holda", "holda")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new(pick(lang, "Driving Camera", "Cámara vehículo")).color(pal.text_secondary));
            if segmented_pills_str(ui, "ctrl_veh", &mut app.cfg.vehicle_camera, &[("auto", "auto"), ("on", "on"), ("off", "off")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new(pick(lang, "Button Prompts", "Iconos de botones")).color(pal.text_secondary));
            if segmented_pills_str(ui, "ctrl_prompts", &mut app.cfg.prompt_style, &[("auto", "auto"), ("xbox", "xbox"), ("playstation", "playstation"), ("mnk", "mnk")], pal) {
                changed = true;
            }
            ui.end_row();
        });
        ui.add_space(10.0);
        if styled_button(ui, pick(lang, "Open bindings.ini folder", "Abrir carpeta bindings.ini"), Some(IconKind::Folder), ButtonStyle::Normal, true, vec2(0.0, 28.0), pal) {
            open_in_explorer(&app.root.data_dir());
        }
    });
    if changed {
        app.save_cfg();
    }
}

fn draw_game_subtab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Game Folder (game_scarlett_master.exe)", "Carpeta del juego (game_scarlett_master.exe)"), pal);
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut app.cfg.game_dir)
                .desired_width((ui.available_width() - 190.0).max(160.0));
            if ui.add(edit).changed() {
                app.save_cfg();
            }
            if styled_button(ui, pick(lang, "Browse...", "Explorar..."), Some(IconKind::Folder), ButtonStyle::Normal, true, vec2(96.0, 28.0), pal)
                && let Some(dir) = pick_folder(pick(lang, "Select folder with game_scarlett_master.exe", "Selecciona la carpeta del juego"))
            {
                app.cfg.game_dir = dir.display().to_string();
                pull_f10_changes(&mut app.cfg, &app.root);
                app.save_cfg();
                app.notify(ToastKind::Success, "Game folder updated", dir.display().to_string());
            }
            if styled_button(ui, pick(lang, "Open", "Abrir"), None, ButtonStyle::Normal, !app.cfg.game_dir.trim().is_empty(), vec2(60.0, 28.0), pal) {
                open_in_explorer(std::path::Path::new(app.cfg.game_dir.trim()));
            }
        });
        ui.add_space(6.0);
        let (status_txt, bg, fg) = match check_game_dir(&app.cfg.game_dir) {
            GameExeStatus::Ready => (format!("Ready (TitleId: {})", read_title_id(&app.cfg.game_dir)), pal.good_bg, pal.good),
            GameExeStatus::Empty => (pick(lang, "Folder not selected yet.", "Carpeta no seleccionada.").to_owned(), pal.warn_bg, pal.warn),
            GameExeStatus::MissingFolder => (pick(lang, "Directory does not exist.", "La carpeta no existe.").to_owned(), pal.bad_bg, pal.bad),
            GameExeStatus::MissingExe => (pick(lang, "game_scarlett_master.exe not found.", "Falta game_scarlett_master.exe.").to_owned(), pal.bad_bg, pal.bad),
        };
        badge(ui, &status_txt, bg, fg);
    });

    ui.add_space(12.0);
    let mut changed = false;
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Audio, Post-Processing & F10 Sync", "Audio, Postprocesado y Sync F10"), pal);
        egui::Grid::new("game_opts_grid").num_columns(2).spacing([22.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new("Master Audio Gain (LARP_DSP_GAIN)").color(pal.text_secondary));
            if ui.add(egui::TextEdit::singleline(&mut app.cfg.dsp_gain).desired_width(100.0)).changed() {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("TAA").color(pal.text_secondary));
            if segmented_pills_str(ui, "g_taa", &mut app.cfg.taa, &[("default", "default"), ("0", "0"), ("1", "1"), ("2", "2")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Motion blur").color(pal.text_secondary));
            if segmented_pills_str(ui, "g_mblur", &mut app.cfg.motion_blur, &[("default", "default"), ("off", "off"), ("on", "on")], pal) {
                changed = true;
            }
            ui.end_row();
        });
        ui.add_space(8.0);
        if pill_toggle_row(ui, "g_dsp_conv", pick(lang, "DSP Convolution Reverb", "Reverberación DSP"), None, &mut app.cfg.dsp_convolve, pal) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(ui, "g_skip_intro", pick(lang, "Skip intro (where supported)", "Saltar intro"), None, &mut app.cfg.skip_intro, pal) {
            changed = true;
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if styled_button(ui, pick(lang, "Pull F10 changes", "Importar desde F10"), None, ButtonStyle::Normal, true, vec2(0.0, 28.0), pal) {
                if pull_f10_changes(&mut app.cfg, &app.root) {
                    app.save_cfg();
                    app.notify(ToastKind::Success, "F10 sync", "Pulled latest changes from settings.ini.");
                } else {
                    app.notify(ToastKind::Info, "F10 sync", "No newer overlay changes detected.");
                }
            }
            if styled_button(ui, pick(lang, "Save settings.ini", "Guardar settings.ini"), None, ButtonStyle::Normal, true, vec2(0.0, 28.0), pal) {
                match sync_to_settings_ini(&app.cfg, &app.root) {
                    Ok(()) => app.notify(ToastKind::Success, "settings.ini saved", "Synchronized cleanly."),
                    Err(e) => app.notify(ToastKind::Error, "Sync error", e.to_string()),
                }
            }
            if styled_button(ui, pick(lang, "Open settings folder", "Abrir carpeta settings.ini"), Some(IconKind::Folder), ButtonStyle::Normal, true, vec2(0.0, 28.0), pal)
                && let Some(dir) = settings_ini_path(&app.root, &app.cfg.game_dir).parent()
            {
                open_in_explorer(dir);
            }
        });
    });
    if changed {
        app.save_cfg();
    }
}

fn draw_launcher_subtab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Launcher Behavior", "Comportamiento del Lanzador"), pal);
        if pill_toggle_row(ui, "lnch_close", pick(lang, "Close launcher on play", "Cerrar al jugar"), None, &mut app.cfg.close_on_launch, pal) {
            app.save_cfg();
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(pick(lang, "Language", "Idioma")).color(pal.text_secondary));
            if segmented_pills_str(ui, "lnch_lang", &mut app.cfg.language, &[("auto", "Auto"), ("en", "English"), ("es", "Español")], pal) {
                app.save_cfg();
            }
        });
        ui.add_space(10.0);
        if pill_toggle_row(ui, "lnch_perf", pick(lang, "Start with F9 Performance Overlay", "Mostrar Overlay F9 al iniciar"), None, &mut app.cfg.perf_overlay, pal) {
            app.save_cfg();
        }
    });
}

fn draw_advanced_subtab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let mut changed = false;
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Engine A/B Performance Switches", "Switches A/B del Motor"), pal);
        egui::Grid::new("adv_ab_grid").num_columns(2).spacing([22.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new("Deferred lists (LARP_DEFER_LISTS)").color(pal.text_secondary));
            if segmented_pills(ui, "adv_defer", &mut app.cfg.defer_lists, &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Submit ahead (LARP_SUBMIT_AHEAD)").color(pal.text_secondary));
            if pill_toggle(ui, "adv_submit", "", &mut app.cfg.submit_ahead, pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Allocator (LARP_ALLOCATOR)").color(pal.text_secondary));
            if segmented_pills(ui, "adv_alloc", &mut app.cfg.allocator, &[(AllocatorMode::System, "System"), (AllocatorMode::Mimalloc, "mimalloc")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Warm manifest (LARP_WARM_MANIFEST)").color(pal.text_secondary));
            if segmented_pills(ui, "adv_warm", &mut app.cfg.warm_manifest, &[(WarmManifestMode::On, "On"), (WarmManifestMode::Off, "Off"), (WarmManifestMode::Verify, "Verify")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Subrender workers").color(pal.text_secondary));
            if segmented_pills_str(ui, "adv_sub", &mut app.cfg.subrender_workers, &[("auto", "auto"), ("2", "2"), ("4", "4"), ("6", "6"), ("8", "8")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Prewarm all PSOs").color(pal.text_secondary));
            if segmented_pills(ui, "adv_prewarm", &mut app.cfg.prewarm_all, &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On (~83k)"), (AbTriState::Off, "Off")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Pipeline wait").color(pal.text_secondary));
            if segmented_pills(ui, "adv_pwait", &mut app.cfg.pipeline_wait, &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")], pal) {
                changed = true;
            }
            ui.end_row();
            ui.label(RichText::new("Async compute").color(pal.text_secondary));
            if segmented_pills(ui, "adv_async", &mut app.cfg.async_compute, &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")], pal) {
                changed = true;
            }
            ui.end_row();
        });

        ui.add_space(12.0);
        let r1 = pill_toggle_row(
            ui,
            "adv_cut_pso",
            "Cutscene PSO preload (LARP_CUT_PSO_PRELOAD)",
            Some(pick(lang, "A/B switch (OFF by default): preloads 18 known cutscene shader pairs to reduce 1% low hitches.", "Switch A/B (OFF por defecto): precarga 18 pares conocidos para probar mejora en 1% low.")),
            &mut app.cfg.cut_pso_preload,
            pal,
        );
        if r1 {
            changed = true;
        }
        ui.add_space(8.0);
        let r2 = pill_toggle_row(
            ui,
            "adv_warm_sib",
            "Warm sibling PSOs (LARP_WARM_SIBLINGS)",
            Some(pick(lang, "A/B switch (OFF by default): warms up to 128 unseen target-set siblings when RAM/VRAM allow.", "Switch A/B (OFF por defecto): calienta hasta 128 PSOs hermanos si hay RAM/VRAM libre.")),
            &mut app.cfg.warm_siblings,
            pal,
        );
        if r2 {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(ui, "adv_sr", pick(lang, "Enable shader-replace overrides", "Activar parches shader-replace"), None, &mut app.cfg.shader_replace, pal) {
            changed = true;
        }
        ui.add_space(10.0);
        ui.label(RichText::new(pick(lang, "Custom environment overrides (KEY=VALUE per line):", "Variables de entorno extra (KEY=VALUE por línea):")).size(12.0).color(pal.text_secondary));
        if ui.add(egui::TextEdit::multiline(&mut app.cfg.custom_env).desired_rows(3).desired_width(f32::INFINITY)).changed() {
            changed = true;
        }
    });
    if changed {
        app.save_cfg();
    }
}

pub(super) fn draw_saves_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let tid = read_title_id(&app.cfg.game_dir);
    let storage_dir = app.root.data_dir().join(&tid).join("storage");
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Save Storage & Settings", "Almacenamiento de Partidas y Ajustes"), pal);
        ui.label(RichText::new(format!("Title ID: {tid}")).size(12.5).color(pal.text_secondary));
        ui.label(RichText::new(storage_dir.display().to_string()).size(12.0).color(pal.text_muted));
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if styled_button(ui, pick(lang, "Open Save Data Folder", "Abrir Carpeta de Partidas"), Some(IconKind::Folder), ButtonStyle::Primary, true, vec2(0.0, 30.0), pal) {
                let _ = std::fs::create_dir_all(&storage_dir);
                open_in_explorer(&storage_dir);
            }
            if styled_button(ui, pick(lang, "Open Data Root", "Abrir Carpeta data\\"), Some(IconKind::Folder), ButtonStyle::Normal, true, vec2(0.0, 30.0), pal) {
                open_in_explorer(&app.root.data_dir());
            }
        });
    });
}

pub(super) fn draw_mods_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, "shader-replace", pal);
        ui.horizontal(|ui| {
            badge(ui, &format!("{} files detected", app.shader_replace_count), pal.accent_soft, pal.accent_bright);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if styled_button(ui, pick(lang, "Open folder", "Abrir carpeta"), Some(IconKind::Folder), ButtonStyle::Normal, app.root.shader_replace_dir.is_some(), vec2(0.0, 28.0), pal)
                    && let Some(sr) = &app.root.shader_replace_dir
                {
                    open_in_explorer(sr);
                }
            });
        });
        ui.add_space(10.0);
        if pill_toggle_row(ui, "mods_sr_active", pick(lang, "Enable shader-replace overrides", "Activar parches shader-replace"), Some("bin\\shader-replace"), &mut app.cfg.shader_replace, pal) {
            app.save_cfg();
        }
    });
    ui.add_space(12.0);
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "User Content", "Contenido de Usuario"), pal);
        if styled_button(ui, pick(lang, "Open mods\\", "Abrir mods\\"), Some(IconKind::Folder), ButtonStyle::Normal, true, vec2(0.0, 28.0), pal) {
            open_in_explorer(&app.root.mods_dir());
        }
    });
}

pub(super) fn draw_system_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let engine_ok = app.root.runtime_available();
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Hardware & Runtime SDKs", "Hardware y SDKs de Ejecución"), pal);
        status_row(ui, "Engine (kaixabank.exe)", engine_ok, if engine_ok { "Ready" } else { "Missing in bin\\" }, None, pal);
        ui.add_space(4.0);
        status_row(ui, "GPU", true, &format!("{} • {:.1} GB VRAM • {:.0} GB RAM", app.hw.gpu_name, app.hw.vram_gb, app.hw.ram_gb), None, pal);
        ui.add_space(4.0);
        status_row(
            ui,
            "Resizable BAR",
            app.hw.rebar == Some(true),
            match app.hw.rebar {
                Some(true) => "Active (GPU_UPLOAD_HEAP supported)",
                Some(false) => "Inactive (Enable Above 4G + ReBAR in BIOS)",
                None => "Unknown",
            },
            None,
            pal,
        );
        if let Some(drv) = &app.hw.driver {
            ui.add_space(4.0);
            status_row(
                ui,
                "Driver",
                drv.age_days <= 180,
                &format!("{} ({:02}/{}) — {} days old", drv.version, drv.date.1, drv.date.0, drv.age_days),
                Some(("Driver Page", drv.download_url)),
                pal,
            );
        }
        ui.add_space(10.0);
        let sdk_rows = [
            (SdkId::Agility, "Direct3D 12 Agility SDK", false),
            (SdkId::Sdl3, "SDL3 Controller Runtime", false),
            (SdkId::Fsr, "AMD FidelityFX (FSR 3.1 / 4 / FG)", false),
            (SdkId::Dlss, "NVIDIA DLSS Super Resolution", app.hw.vendor != GpuVendor::Nvidia),
            (SdkId::Streamline, "NVIDIA Streamline (DLSS FG + Reflex)", app.hw.vendor != GpuVendor::Nvidia),
            (SdkId::Xess, "Intel XeSS FG SDK", app.hw.vendor != GpuVendor::Intel),
        ];
        for (id, label, optional) in sdk_rows {
            let health = app.sdks.health(id).clone();
            let (ok, desc) = match health {
                SdkHealth::Verified => (true, "Installed (SHA-256 verified)".to_owned()),
                SdkHealth::PresentUnverified => (true, "Installed".to_owned()),
                SdkHealth::Partial { present, total } => (false, format!("Incomplete ({present}/{total})")),
                SdkHealth::Missing => (optional, if optional { "Optional for your GPU".to_owned() } else { "Not installed".to_owned() }),
            };
            ui.horizontal(|ui| {
                let (drect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(drect.center(), 4.0, if ok { pal.good } else { pal.warn });
                ui.label(RichText::new(label).size(12.5).strong().color(pal.text_primary));
                ui.label(RichText::new(desc).size(11.5).color(pal.text_muted));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let missing = matches!(health, SdkHealth::Missing | SdkHealth::Partial { .. });
                    if styled_button(ui, if missing { "Download" } else { "Verify" }, if missing { Some(IconKind::Download) } else { None }, ButtonStyle::Normal, app.bg_rx.is_none(), vec2(0.0, 24.0), pal) {
                        app.start_sdk_download(id);
                    }
                });
            });
            ui.add_space(3.0);
        }
    });

    ui.add_space(12.0);
    ui.columns(3, |cols| {
        cache_metric_card(&mut cols[0], "Shaders", &format_bytes(app.cache_sizes.0), pick(lang, "Clear shaders", "Limpiar shaders"), pal, || {
            let _ = std::fs::remove_dir_all(app.root.cache_dir().join("shaders"));
            app.refresh_caches();
            app.notify(ToastKind::Success, "Shaders cache cleared", "");
        });
        cache_metric_card(&mut cols[1], "Images", &format_bytes(app.cache_sizes.1), pick(lang, "Clear images", "Limpiar imágenes"), pal, || {
            let _ = std::fs::remove_dir_all(app.root.cache_dir().join("images"));
            app.refresh_caches();
            app.notify(ToastKind::Success, "Images cache cleared", "");
        });
        cache_metric_card(&mut cols[2], "DirectStorage", &format_bytes(app.cache_sizes.2), pick(lang, "Clear all", "Limpiar todo"), pal, || {
            let _ = std::fs::remove_dir_all(app.root.cache_dir());
            app.refresh_caches();
            app.notify(ToastKind::Success, "All caches cleared", "");
        });
    });

    ui.add_space(12.0);
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Precompile, Diagnostics & Updates", "Precompilación, Diagnóstico y Updates"), pal);
        ui.horizontal_wrapped(|ui| {
            if styled_button(ui, pick(lang, "Precompile Shaders & Pipelines", "Precompilar Shaders y Pipelines"), Some(IconKind::Download), ButtonStyle::Primary, app.bg_rx.is_none() && check_game_dir(&app.cfg.game_dir) == GameExeStatus::Ready, vec2(0.0, 30.0), pal) {
                app.start_precompile();
            }
            if styled_button(ui, pick(lang, "Open Logs", "Abrir Logs"), Some(IconKind::Folder), ButtonStyle::Normal, true, vec2(0.0, 30.0), pal) {
                open_in_explorer(&app.root.logs_dir());
            }
            if styled_button(ui, pick(lang, "Export Diagnostics (.zip)", "Exportar Diagnóstico (.zip)"), None, ButtonStyle::Normal, true, vec2(0.0, 30.0), pal) {
                let summary = format!("Kaixabank v{}\r\nGPU: {} ({:.1} GB VRAM)\r\nReBAR: {:?}\r\nRAM: {:.1} GB\r\nConsole: {}\r\nResolution: {}\r\n", app.root.version, app.hw.gpu_name, app.hw.vram_gb, app.hw.rebar, app.hw.ram_gb, app.cfg.console, app.cfg.resolution);
                match play::export_diagnostics(&app.root, &app.cfg, &summary) {
                    Ok(zip) => {
                        app.notify(ToastKind::Success, "Diagnostics exported", zip.display().to_string());
                        if let Some(p) = zip.parent() {
                            open_in_explorer(p);
                        }
                    }
                    Err(e) => app.notify(ToastKind::Error, "Export failed", e.to_string()),
                }
            }
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut app.cfg.update_repo).desired_width(200.0));
            if styled_button(ui, pick(lang, "Check Updates", "Buscar Updates"), Some(IconKind::Sparkles), ButtonStyle::Normal, app.bg_rx.is_none(), vec2(0.0, 28.0), pal) {
                app.save_cfg();
                app.start_update_check();
            }
            if let Some(upd) = &app.update_info {
                let txt = match &upd.latest {
                    Some(l) => format!("v{} -> v{l}", upd.current),
                    None => format!("v{}", upd.current),
                };
                badge(ui, &txt, pal.accent_soft, pal.accent_bright);
                if let Some(url) = &upd.download_url
                    && styled_button(ui, "Open Release", None, ButtonStyle::Normal, true, vec2(0.0, 26.0), pal)
                {
                    open_url(url);
                }
            }
        });
    });

    let _ = with_alpha(pal.accent, 0);
}

fn cache_metric_card(
    ui: &mut egui::Ui,
    title: &str,
    size_text: &str,
    btn_label: &str,
    pal: &Palette,
    on_clear: impl FnOnce(),
) {
    card(ui, pal, |ui| {
        ui.label(RichText::new(title).size(11.5).color(pal.text_muted));
        ui.add_space(2.0);
        ui.label(RichText::new(size_text).size(18.0).strong().color(pal.text_primary));
        ui.add_space(8.0);
        if styled_button(ui, btn_label, None, ButtonStyle::Normal, true, vec2(ui.available_width(), 26.0), pal) {
            on_clear();
        }
    });
}
