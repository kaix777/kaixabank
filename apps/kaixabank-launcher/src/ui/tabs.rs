//! Tab views for Kaixabank Launcher (100% functional parity with all settings & tools).

use eframe::egui::{self, Align, RichText, vec2};

use super::KaixabankApp;
use super::icons::IconKind;
use super::theme::Palette;
use super::toasts::ToastKind;
use super::widgets::{
    ButtonStyle, badge, card, card_title, clean_slider_u32, hero_card, pill_toggle,
    pill_toggle_row, segmented_pills, segmented_pills_str, status_row, styled_button,
};
use crate::config::{
    AbTriState, AllocatorMode, QualityPreset, WarmManifestMode, pull_f10_changes,
    settings_ini_path, sync_to_settings_ini,
};
use crate::deps::{SdkHealth, SdkId};
use crate::paths::{
    GameExeStatus, check_game_dir, format_bytes, open_in_explorer, open_url, pick_folder,
    read_title_id,
};
use crate::play;
use crate::system::{GpuVendor, SUPPORTED_RES};
use crate::texts::{UiLang, pick};

pub(super) fn draw_game_tab(
    app: &mut KaixabankApp,
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: UiLang,
    pal: &Palette,
) {
    // Sub-tab filter pills
    let filters = [
        (0u8, pick(lang, "All", "Todo")),
        (1u8, pick(lang, "Setup", "Ajustes")),
        (2u8, pick(lang, "System & SDKs", "Sistema y SDKs")),
    ];
    segmented_pills(ui, "game_subtab", &mut app.game_subtab, &filters, pal);
    ui.add_space(12.0);

    let game_ok = check_game_dir(&app.cfg.game_dir) == GameExeStatus::Ready;
    let engine_ok = app.root.runtime_available();

    // Hero card (shown in All)
    if app.game_subtab == 0 {
        hero_card(ui, pal, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Kaixabank Native Runtime")
                                .size(16.5)
                                .strong()
                                .color(pal.text_primary),
                        );
                        if app.cfg.preset == QualityPreset::NativeSeriesX {
                            badge(ui, "1:1 SERIES X FIDELITY", pal.good_bg, pal.good);
                        }
                        if engine_ok && game_ok {
                            badge(ui, pick(lang, "READY", "LISTO"), pal.accent_soft, pal.accent_bright);
                        } else {
                            badge(ui, pick(lang, "SETUP NEEDED", "CONFIGURAR"), pal.warn_bg, pal.warn);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                        badge(
                            ui,
                            &format!("{} ({:.1} GB)", app.hw.gpu_name, app.hw.vram_gb),
                            pal.control,
                            pal.text_secondary,
                        );
                        badge(
                            ui,
                            match app.hw.rebar {
                                Some(true) => "ReBAR: ON",
                                Some(false) => "ReBAR: OFF",
                                None => "ReBAR: N/A",
                            },
                            if app.hw.rebar == Some(true) { pal.good_bg } else { pal.control },
                            if app.hw.rebar == Some(true) { pal.good } else { pal.text_secondary },
                        );
                        badge(
                            ui,
                            &format!("{}x{} @ {}Hz", app.hw.primary_w, app.hw.primary_h, app.hw.primary_hz),
                            pal.control,
                            pal.text_secondary,
                        );
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let can_play = game_ok && engine_ok && app.bg_rx.is_none() && !app.runtime_running;
                    if styled_button(
                        ui,
                        pick(lang, "Play", "Jugar"),
                        Some(IconKind::Play),
                        ButtonStyle::Primary,
                        can_play,
                        vec2(104.0, 34.0),
                        pal,
                    ) {
                        app.launch_game(ctx);
                    }
                    if styled_button(
                        ui,
                        pick(lang, "Precompile", "Precompilar"),
                        Some(IconKind::Download),
                        ButtonStyle::Normal,
                        app.bg_rx.is_none() && game_ok,
                        vec2(114.0, 34.0),
                        pal,
                    ) {
                        app.start_precompile();
                    }
                });
            });
        });
        ui.add_space(12.0);
    }

    if app.game_subtab == 0 || app.game_subtab == 1 {
        card(ui, pal, |ui| {
            card_title(ui, pick(lang, "Game Folder (game_scarlett_master.exe)", "Carpeta del juego (game_scarlett_master.exe)"), pal);
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut app.cfg.game_dir)
                    .desired_width((ui.available_width() - 210.0).max(180.0));
                if ui.add(edit).changed() {
                    app.save_cfg();
                }
                if styled_button(
                    ui,
                    pick(lang, "Browse...", "Explorar..."),
                    Some(IconKind::Folder),
                    ButtonStyle::Normal,
                    true,
                    vec2(96.0, 28.0),
                    pal,
                ) && let Some(dir) = pick_folder(pick(lang, "Select folder with game_scarlett_master.exe", "Selecciona la carpeta del juego"))
                {
                    app.cfg.game_dir = dir.display().to_string();
                    pull_f10_changes(&mut app.cfg, &app.root);
                    app.save_cfg();
                    app.notify(ToastKind::Success, pick(lang, "Game folder updated", "Carpeta actualizada"), dir.display().to_string());
                }
                if styled_button(
                    ui,
                    pick(lang, "Open", "Abrir"),
                    None,
                    ButtonStyle::Normal,
                    !app.cfg.game_dir.trim().is_empty(),
                    vec2(64.0, 28.0),
                    pal,
                ) {
                    open_in_explorer(std::path::Path::new(app.cfg.game_dir.trim()));
                }
            });
            ui.add_space(6.0);
            let (status_txt, bg, fg) = match check_game_dir(&app.cfg.game_dir) {
                GameExeStatus::Ready => (
                    format!("Ready (TitleId: {})", read_title_id(&app.cfg.game_dir)),
                    pal.good_bg,
                    pal.good,
                ),
                GameExeStatus::Empty => (
                    pick(lang, "Folder not selected yet.", "Carpeta no seleccionada.").to_owned(),
                    pal.warn_bg,
                    pal.warn,
                ),
                GameExeStatus::MissingFolder => (
                    pick(lang, "Directory does not exist.", "La carpeta no existe.").to_owned(),
                    pal.bad_bg,
                    pal.bad,
                ),
                GameExeStatus::MissingExe => (
                    pick(lang, "game_scarlett_master.exe not found inside folder.", "Falta game_scarlett_master.exe en esta carpeta.").to_owned(),
                    pal.bad_bg,
                    pal.bad,
                ),
            };
            ui.horizontal(|ui| {
                badge(ui, &status_txt, bg, fg);
            });
        });

        ui.add_space(12.0);

        card(ui, pal, |ui| {
            card_title(ui, pick(lang, "Console Profile & Input Prompts", "Perfil de Consola e Iconos"), pal);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(pick(lang, "Console Profile", "Perfil de Consola")).color(pal.text_secondary));
                ui.add_space(10.0);
                if segmented_pills_str(
                    ui,
                    "console_profile",
                    &mut app.cfg.console,
                    &[("series-x", "Xbox Series X"), ("series-s", "Xbox Series S (TAA2 Safe)")],
                    pal,
                ) {
                    if app.cfg.console == "series-s" && app.cfg.preset == QualityPreset::NativeSeriesX {
                        app.cfg.preset = QualityPreset::Custom;
                    }
                    app.save_cfg();
                }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(pick(lang, "Button Prompts", "Iconos de botones")).color(pal.text_secondary));
                ui.add_space(10.0);
                if segmented_pills_str(
                    ui,
                    "prompt_style",
                    &mut app.cfg.prompt_style,
                    &[("auto", "auto"), ("xbox", "xbox"), ("playstation", "playstation"), ("mnk", "mnk")],
                    pal,
                ) {
                    app.save_cfg();
                }
            });
            ui.add_space(10.0);
            if pill_toggle_row(
                ui,
                "game_skip_intro",
                pick(lang, "Skip intro (where supported)", "Saltar intro (donde sea compatible)"),
                None,
                &mut app.cfg.skip_intro,
                pal,
            ) {
                app.save_cfg();
            }
        });

        ui.add_space(12.0);
    }

    if app.game_subtab == 0 || app.game_subtab == 2 {
        card(ui, pal, |ui| {
            card_title(ui, pick(lang, "Live System & SDK Status", "Estado del Sistema y SDKs"), pal);
            let bin_dir_display = app.root.bin_dir.display().to_string();
            let engine_detail = if engine_ok {
                format!("OK ({bin_dir_display})")
            } else {
                "Missing kaixabank.exe".to_owned()
            };
            status_row(
                ui,
                "Engine (kaixabank.exe)",
                engine_ok,
                &engine_detail,
                None,
                pal,
            );
            ui.add_space(4.0);
            status_row(
                ui,
                "Graphics Hardware",
                true,
                &format!("{} • {:.1} GB VRAM • {:.0} GB RAM", app.hw.gpu_name, app.hw.vram_gb, app.hw.ram_gb),
                None,
                pal,
            );
            ui.add_space(4.0);
            status_row(
                ui,
                "Resizable BAR",
                app.hw.rebar == Some(true),
                match app.hw.rebar {
                    Some(true) => "Active (D3D12 GPU_UPLOAD_HEAP supported)",
                    Some(false) => "Inactive (Enable Above 4G + ReBAR in BIOS for lower copy latency)",
                    None => "Unknown on this OS/driver",
                },
                None,
                pal,
            );
            if let Some(drv) = &app.hw.driver {
                ui.add_space(4.0);
                let stale = drv.age_days > 180;
                status_row(
                    ui,
                    "GPU Driver",
                    !stale,
                    &format!("{} ({:02}/{}) — {} days old", drv.version, drv.date.1, drv.date.0, drv.age_days),
                    Some(("Driver Page", drv.download_url)),
                    pal,
                );
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            let sdk_rows = [
                (SdkId::Agility, "Direct3D 12 Agility SDK", false),
                (SdkId::Sdl3, "SDL3 Controller Runtime", false),
                (SdkId::Fsr, "AMD FidelityFX (FSR 3.1 / 4 / FG)", false),
                (SdkId::Dlss, "NVIDIA DLSS Super Resolution", app.hw.vendor != GpuVendor::Nvidia),
                (SdkId::Streamline, "NVIDIA Streamline (DLSS FG + Reflex)", app.hw.vendor != GpuVendor::Nvidia),
                (SdkId::Xess, "Intel XeSS FG SDK (Optional)", app.hw.vendor != GpuVendor::Intel),
            ];
            for (id, label, optional_for_gpu) in sdk_rows {
                let health = app.sdks.health(id).clone();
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
                    let (drect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(drect.center(), 4.0, if ok { pal.good } else { pal.warn });
                    ui.label(RichText::new(label).size(13.0).strong().color(pal.text_primary));
                    ui.label(RichText::new(desc).size(12.0).color(pal.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let missing_or_partial = matches!(health, SdkHealth::Missing | SdkHealth::Partial { .. });
                        let btn_lbl = if missing_or_partial {
                            pick(lang, "Download (SHA-256)", "Descargar (SHA-256)")
                        } else {
                            pick(lang, "Verify / Reinstall", "Verificar")
                        };
                        if styled_button(
                            ui,
                            btn_lbl,
                            if missing_or_partial { Some(IconKind::Download) } else { None },
                            ButtonStyle::Normal,
                            app.bg_rx.is_none(),
                            vec2(0.0, 26.0),
                            pal,
                        ) {
                            app.start_sdk_download(id);
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
    }
}

pub(super) fn draw_display_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Output & Scaling", "Salida y Escalado"), pal);
        egui::Grid::new("display_grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Monitor", "Monitor")).color(pal.text_secondary));
            let displays = app.hw.displays.clone();
            let mon_lbl = displays
                .iter()
                .find(|d| d.device.eq_ignore_ascii_case(&app.cfg.monitor))
                .map_or_else(|| "Primary Monitor".to_owned(), |d| d.label.clone());
            egui::ComboBox::from_id_salt("disp_monitor")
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

            ui.label(RichText::new(pick(lang, "Window mode", "Modo de ventana")).color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "disp_window_mode",
                &mut app.cfg.window_mode,
                &[
                    ("borderless", pick(lang, "Borderless Fullscreen", "Sin bordes")),
                    ("windowed", pick(lang, "Windowed (Alt+Enter toggle)", "Ventana (Alt+Enter)")),
                ],
                pal,
            ) {
                app.save_cfg();
            }
            ui.end_row();

            ui.label(RichText::new(pick(lang, "Output Resolution", "Resolución de salida")).color(pal.text_secondary));
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("disp_res")
                    .width(150.0)
                    .selected_text(&app.cfg.resolution)
                    .show_ui(ui, |ui| {
                        let native = format!("{}x{}", app.hw.primary_w, app.hw.primary_h);
                        if !SUPPORTED_RES.contains(&native.as_str())
                            && ui.selectable_value(&mut app.cfg.resolution, native.clone(), format!("{native} (Monitor)")).clicked()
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
                    vec2(0.0, 28.0),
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
                        "1920x1080 swapchain + 1/1 render + borderless.",
                    );
                }
            });
            ui.end_row();

            ui.label(RichText::new(pick(lang, "Title internal scale", "Escala interna del título")).color(pal.text_secondary));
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

        ui.add_space(12.0);
        if pill_toggle_row(
            ui,
            "disp_real_native",
            pick(lang, "Real 1:1 Native Output (no 4K UI stretch)", "Salida Nativa 1:1 Real (sin reescalado 4K)"),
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
        card_title(ui, pick(lang, "Frame Pacing & Brightness", "Frame Pacing y Brillo"), pal);
        if pill_toggle_row(
            ui,
            "disp_fps_limit",
            pick(lang, "Enable FPS limit", "Limitar FPS"),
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
            if clean_slider_u32(ui, "disp_fps_slider", pick(lang, "Target FPS cap", "Límite objetivo"), &mut fps, 15, 240, &fps_txt, pal) {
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
                        if app.cfg.frame_rate == q { ButtonStyle::Primary } else { ButtonStyle::Normal },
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

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("V-Sync interval").color(pal.text_secondary));
            ui.add_space(8.0);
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

        ui.add_space(12.0);
        let mut g = app.cfg.gamma;
        let g_txt = format!("{g} / 30");
        if clean_slider_u32(
            ui,
            "disp_gamma_slider",
            pick(lang, "Brightness / Gamma (default 15 = 2.4)", "Brillo / Gamma (15 = 2.4)"),
            &mut g,
            0,
            30,
            &g_txt,
            pal,
        ) {
            app.cfg.gamma = g;
            app.save_cfg();
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new(pick(
                lang,
                "HDR10 note: Kaixabank currently presents through an SDR DXGI swapchain cleanly for full color accuracy.",
                "Nota HDR10: Kaixabank presenta actualmente en cadena SDR para compatibilidad total de color.",
            ))
            .size(11.5)
            .color(pal.text_muted),
        );
    });
}

pub(super) fn draw_quality_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Profile Presets", "Preajustes de Calidad"), pal);
        let is_nv = app.hw.vendor == GpuVendor::Nvidia;
        let presets = [
            (QualityPreset::NativeSeriesX, pick(lang, "Native (1:1 Series X)", "Nativo (1:1 Series X)")),
            (QualityPreset::SharpAndSmooth, "Sharp & Smooth"),
            (QualityPreset::BestPicture, pick(lang, "Best picture", "Mejor imagen")),
            (QualityPreset::Balanced, pick(lang, "Balanced", "Equilibrado")),
            (QualityPreset::MostFps, pick(lang, "Most FPS", "Máximos FPS")),
        ];
        let mut current = app.cfg.preset;
        if segmented_pills(ui, "quality_presets", &mut current, &presets, pal) {
            app.cfg.apply_preset(current, is_nv);
            app.save_cfg();
            app.notify(ToastKind::Success, pick(lang, "Preset applied", "Preajuste aplicado"), "");
        }
        if app.cfg.preset == QualityPreset::NativeSeriesX {
            ui.add_space(8.0);
            badge(
                ui,
                "3840x2160  •  Upscaler = Off  •  FG = Off  •  Ray Tracing = Full (1:1 Xbox Series X fidelity)",
                pal.good_bg,
                pal.good,
            );
        } else if app.cfg.preset == QualityPreset::SharpAndSmooth {
            ui.add_space(8.0);
            badge(
                ui,
                "3840x2160 integer 2:1 (1080p internal Performance 0.5)  •  Sharpening = 0.3  •  RT = Reduced",
                pal.accent_soft,
                pal.accent_bright,
            );
        }
    });

    ui.add_space(12.0);

    let mut changed = false;
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Upscaling, Frame Generation & Ray Tracing", "Reescalado, Frame Generation y Ray Tracing"), pal);
        egui::Grid::new("quality_grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Upscaler", "Reescalador")).color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "q_upscaler",
                &mut app.cfg.upscaler,
                &[("off", "Off (Native TAA2)"), ("fsr", "AMD FSR"), ("dlss", "NVIDIA DLSS")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();

            if app.cfg.upscaler != "off" {
                ui.label(RichText::new(pick(lang, "Upscaler mode", "Modo de reescalado")).color(pal.text_secondary));
                if segmented_pills_str(
                    ui,
                    "q_upscaler_mode",
                    &mut app.cfg.upscaler_mode,
                    &[
                        ("native", "Native AA (1.0)"),
                        ("quality", "Quality"),
                        ("balanced", "Balanced"),
                        ("performance", "Performance"),
                        ("ultra performance", "Ultra Perf"),
                    ],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();

                if app.cfg.upscaler == "fsr" {
                    ui.label(RichText::new("FSR version").color(pal.text_secondary));
                    if segmented_pills_str(
                        ui,
                        "q_fsr_ver",
                        &mut app.cfg.fsr_version,
                        &[("auto", "auto"), ("3.1", "3.1"), ("4.0", "4.0")],
                        pal,
                    ) {
                        changed = true;
                    }
                    ui.end_row();
                }

                ui.label(RichText::new(pick(lang, "Sharpening", "Nitidez")).color(pal.text_secondary));
                if segmented_pills_str(
                    ui,
                    "q_sharp",
                    &mut app.cfg.sharpening,
                    &[
                        ("off", "off"),
                        ("0.2", "0.2"),
                        ("0.3", "0.3"),
                        ("0.4", "0.4"),
                        ("0.6", "0.6"),
                        ("0.8", "0.8"),
                        ("1", "1"),
                    ],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();
            }

            ui.label(RichText::new("Frame Generation").color(pal.text_secondary));
            ui.horizontal_wrapped(|ui| {
                if segmented_pills_str(
                    ui,
                    "q_fg",
                    &mut app.cfg.frame_generation,
                    &[("off", "off"), ("2x", "2x"), ("3x", "3x"), ("4x", "4x")],
                    pal,
                ) {
                    changed = true;
                }
                if app.cfg.frame_generation != "off"
                    && segmented_pills_str(
                        ui,
                        "q_fg_gen",
                        &mut app.cfg.frame_generator,
                        &[("fsr", "FSR FG"), ("dlss", "DLSS FG")],
                        pal,
                    )
                {
                    changed = true;
                }
            });
            ui.end_row();

            ui.label(RichText::new("Ray Tracing").color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "q_rt",
                &mut app.cfg.ray_tracing,
                &[("full", "full"), ("reduced", "reduced"), ("off", "off")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("NVIDIA Reflex / AMD Anti-Lag 2").color(pal.text_secondary));
            ui.horizontal_wrapped(|ui| {
                if segmented_pills_str(
                    ui,
                    "q_reflex",
                    &mut app.cfg.reflex,
                    &[("off", "Reflex Off"), ("on", "Reflex On"), ("boost", "Boost")],
                    pal,
                ) {
                    changed = true;
                }
                if segmented_pills_str(
                    ui,
                    "q_antilag",
                    &mut app.cfg.antilag2,
                    &[("off", "Anti-Lag 2 Off"), ("on", "Anti-Lag 2 On")],
                    pal,
                ) {
                    changed = true;
                }
            });
            ui.end_row();
        });
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Textures & VRAM Budget", "Texturas y Presupuesto VRAM"), pal);
        egui::Grid::new("quality_vram_grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Texture Detail", "Detalle de texturas")).color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "q_tex_detail",
                &mut app.cfg.texture_detail,
                &[("full", "full"), ("1 level down", "1 level down"), ("2 levels down", "2 levels down")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("Streaming / Card Budget (MB)").color(pal.text_secondary));
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Stream").color(pal.text_muted));
                if ui.add(egui::TextEdit::singleline(&mut app.cfg.stream_budget_mb).desired_width(72.0)).changed() {
                    changed = true;
                }
                ui.label(RichText::new("Card").color(pal.text_muted));
                if ui.add(egui::TextEdit::singleline(&mut app.cfg.card_budget_mb).desired_width(72.0)).changed() {
                    changed = true;
                }
                ui.label(RichText::new("Upgrades/frame").color(pal.text_muted));
                if segmented_pills_str(
                    ui,
                    "q_tex_upg",
                    &mut app.cfg.texture_upgrades,
                    &[("default", "default"), ("5", "5"), ("10", "10"), ("20", "20")],
                    pal,
                ) {
                    changed = true;
                }
            });
            ui.end_row();
        });
        ui.add_space(10.0);
        if pill_toggle_row(
            ui,
            "q_ultra",
            pick(lang, "Ultra quality (Experimental)", "Calidad Ultra (Experimental)"),
            None,
            &mut app.cfg.quality_ultra,
            pal,
        ) {
            changed = true;
        }
    });

    if changed {
        app.cfg.preset = QualityPreset::Custom;
        app.save_cfg();
    }
}

pub(super) fn draw_controls_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let mut changed = false;
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Mouse & Keyboard", "Ratón y Teclado"), pal);
        if pill_toggle_row(
            ui,
            "ctrl_mnk",
            pick(lang, "Enable Mouse & Keyboard bindings (bindings.ini)", "Activar controles de Ratón y Teclado (bindings.ini)"),
            None,
            &mut app.cfg.mnk_enabled,
            pal,
        ) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(
            ui,
            "ctrl_native_aim",
            "NativeAim (1:1 Raw Camera)",
            None,
            &mut app.cfg.mouse_native_aim,
            pal,
        ) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(
            ui,
            "ctrl_invert_y",
            pick(lang, "Invert Y axis", "Invertir eje Y"),
            None,
            &mut app.cfg.invert_y,
            pal,
        ) {
            changed = true;
        }
        ui.add_space(8.0);
        if pill_toggle_row(
            ui,
            "ctrl_menu_mouse",
            pick(lang, "Mouse in Pause / Map Menu", "Ratón en menús / mapa"),
            None,
            &mut app.cfg.menu_mouse,
            pal,
        ) {
            changed = true;
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(10.0);

        egui::Grid::new("controls_grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Look Sensitivity", "Sensibilidad cámara")).color(pal.text_secondary));
            if ui.add(egui::TextEdit::singleline(&mut app.cfg.sensitivity).desired_width(110.0)).changed() {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new(pick(lang, "Aim Sensitivity (rad)", "Sensibilidad apuntado")).color(pal.text_secondary));
            if ui.add(egui::TextEdit::singleline(&mut app.cfg.aim_sensitivity).desired_width(110.0)).changed() {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("Sprint Mode").color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "ctrl_sprint",
                &mut app.cfg.sprint_mode,
                &[("click", "click"), ("hold", "hold"), ("tap", "tap"), ("holda", "holda")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new(pick(lang, "Driving Camera Auto-Center", "Centrado cámara vehículo")).color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "ctrl_vehicle_cam",
                &mut app.cfg.vehicle_camera,
                &[("auto", "auto"), ("on", "on"), ("off", "off")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();
        });

        ui.add_space(12.0);
        if styled_button(
            ui,
            pick(lang, "Open bindings.ini folder", "Abrir carpeta de bindings.ini"),
            Some(IconKind::Folder),
            ButtonStyle::Normal,
            true,
            vec2(0.0, 30.0),
            pal,
        ) {
            open_in_explorer(&app.root.data_dir());
        }
    });

    if changed {
        app.save_cfg();
    }
}

pub(super) fn draw_options_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let mut changed = false;
    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Audio & Post-Processing", "Audio y Postprocesado"), pal);
        egui::Grid::new("opts_grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
            ui.label(RichText::new(pick(lang, "Master Audio Gain (LARP_DSP_GAIN)", "Ganancia Audio (LARP_DSP_GAIN)")).color(pal.text_secondary));
            if ui.add(egui::TextEdit::singleline(&mut app.cfg.dsp_gain).desired_width(100.0)).changed() {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("TAA").color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "opt_taa",
                &mut app.cfg.taa,
                &[("default", "default"), ("0", "0"), ("1", "1"), ("2", "2")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("Motion blur").color(pal.text_secondary));
            if segmented_pills_str(
                ui,
                "opt_mblur",
                &mut app.cfg.motion_blur,
                &[("default", "default"), ("off", "off"), ("on", "on")],
                pal,
            ) {
                changed = true;
            }
            ui.end_row();
        });
        ui.add_space(10.0);
        if pill_toggle_row(
            ui,
            "opt_dsp_conv",
            pick(lang, "DSP Convolution Reverb", "Reverberación DSP"),
            None,
            &mut app.cfg.dsp_convolve,
            pal,
        ) {
            changed = true;
        }
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Live F10 Overlay Sync", "Sincronización con Overlay F10"), pal);
        ui.horizontal_wrapped(|ui| {
            if styled_button(
                ui,
                pick(lang, "Pull changes from F10 (settings.ini)", "Importar cambios desde F10 (settings.ini)"),
                None,
                ButtonStyle::Normal,
                true,
                vec2(0.0, 30.0),
                pal,
            ) {
                if pull_f10_changes(&mut app.cfg, &app.root) {
                    app.save_cfg();
                    app.notify(ToastKind::Success, "F10 sync", "Pulled latest changes from settings.ini.");
                } else {
                    app.notify(ToastKind::Info, "F10 sync", "No newer overlay changes detected.");
                }
            }
            if styled_button(
                ui,
                pick(lang, "Write settings.ini now", "Guardar settings.ini ahora"),
                None,
                ButtonStyle::Normal,
                true,
                vec2(0.0, 30.0),
                pal,
            ) {
                match sync_to_settings_ini(&app.cfg, &app.root) {
                    Ok(()) => app.notify(ToastKind::Success, "settings.ini saved", "Synchronized cleanly."),
                    Err(e) => app.notify(ToastKind::Error, "Sync error", e.to_string()),
                }
            }
            if styled_button(
                ui,
                pick(lang, "Open settings.ini folder", "Abrir carpeta de settings.ini"),
                Some(IconKind::Folder),
                ButtonStyle::Normal,
                true,
                vec2(0.0, 30.0),
                pal,
            ) {
                let sp = settings_ini_path(&app.root, &app.cfg.game_dir);
                if let Some(dir) = sp.parent() {
                    open_in_explorer(dir);
                }
            }
        });
    });

    if changed {
        app.save_cfg();
    }
}

pub(super) fn draw_advanced_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    let filters = [
        (0u8, pick(lang, "All", "Todo")),
        (1u8, pick(lang, "A/B Switches", "Switches A/B")),
        (2u8, pick(lang, "Threading & Env", "Hilos y Entorno")),
    ];
    segmented_pills(ui, "adv_subtab", &mut app.advanced_subtab, &filters, pal);
    ui.add_space(12.0);

    let mut changed = false;

    if app.advanced_subtab == 0 || app.advanced_subtab == 1 {
        card(ui, pal, |ui| {
            card_title(ui, pick(lang, "Engine A/B Switches", "Switches A/B del Motor"), pal);
            egui::Grid::new("ab_grid").num_columns(2).spacing([28.0, 12.0]).show(ui, |ui| {
                ui.label(RichText::new("Deferred Command Lists (LARP_DEFER_LISTS)").color(pal.text_secondary));
                if segmented_pills(
                    ui,
                    "ab_defer",
                    &mut app.cfg.defer_lists,
                    &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();

                ui.label(RichText::new("Submit Ahead (LARP_SUBMIT_AHEAD)").color(pal.text_secondary));
                if pill_toggle(ui, "ab_submit_ahead", "", &mut app.cfg.submit_ahead, pal) {
                    changed = true;
                }
                ui.end_row();

                ui.label(RichText::new("Host Heap Allocator (LARP_ALLOCATOR)").color(pal.text_secondary));
                if segmented_pills(
                    ui,
                    "ab_alloc",
                    &mut app.cfg.allocator,
                    &[(AllocatorMode::System, "System"), (AllocatorMode::Mimalloc, "mimalloc")],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();

                ui.label(RichText::new("Warm Pipeline Manifest (LARP_WARM_MANIFEST)").color(pal.text_secondary));
                if segmented_pills(
                    ui,
                    "ab_warm",
                    &mut app.cfg.warm_manifest,
                    &[
                        (WarmManifestMode::On, "On"),
                        (WarmManifestMode::Off, "Off"),
                        (WarmManifestMode::Verify, "Verify"),
                    ],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();
            });
        });
        ui.add_space(12.0);
    }

    if app.advanced_subtab == 0 || app.advanced_subtab == 2 {
        card(ui, pal, |ui| {
            card_title(ui, pick(lang, "Threading, Prewarm & Environment", "Hilos, Prewarm y Entorno"), pal);
            egui::Grid::new("adv_extra_grid").num_columns(2).spacing([28.0, 12.0]).show(ui, |ui| {
                ui.label(RichText::new("Subrender Workers (LARP_SUBRENDER_WORKERS)").color(pal.text_secondary));
                if segmented_pills_str(
                    ui,
                    "adv_subrender",
                    &mut app.cfg.subrender_workers,
                    &[("auto", "auto"), ("2", "2"), ("4", "4"), ("6", "6"), ("8", "8")],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();

                ui.label(RichText::new("Prewarm All Pipelines (~83k PSOs)").color(pal.text_secondary));
                ui.vertical(|ui| {
                    if segmented_pills(
                        ui,
                        "adv_prewarm_all",
                        &mut app.cfg.prewarm_all,
                        &[
                            (AbTriState::Auto, "Auto (~4k Smart)"),
                            (AbTriState::On, "On (Full ~83k, Zero Stutter)"),
                            (AbTriState::Off, "Off"),
                        ],
                        pal,
                    ) {
                        changed = true;
                    }
                    if app.cfg.prewarm_all == AbTriState::On {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(pick(
                                lang,
                                "Note: Full prewarm compiles ~83k pipelines on first run (takes several minutes) to eliminate 1-2s driving hitches.",
                                "Aviso: El prewarm completo compila ~83k pipelines la primera vez (tarda varios minutos) para eliminar tirones de 1-2 s al conducir.",
                            ))
                            .size(11.5)
                            .color(pal.warn),
                        );
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Pipeline Wait").color(pal.text_secondary));
                if segmented_pills(
                    ui,
                    "adv_pso_wait",
                    &mut app.cfg.pipeline_wait,
                    &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();

                ui.label(RichText::new("Async Compute").color(pal.text_secondary));
                if segmented_pills(
                    ui,
                    "adv_async_compute",
                    &mut app.cfg.async_compute,
                    &[(AbTriState::Auto, "Auto"), (AbTriState::On, "On"), (AbTriState::Off, "Off")],
                    pal,
                ) {
                    changed = true;
                }
                ui.end_row();
            });

            ui.add_space(12.0);
            if pill_toggle_row(
                ui,
                "adv_shader_replace",
                pick(lang, "Enable shader-replace overrides", "Activar parches shader-replace"),
                None,
                &mut app.cfg.shader_replace,
                pal,
            ) {
                changed = true;
            }
            ui.add_space(8.0);
            if pill_toggle_row(
                ui,
                "adv_perf_overlay",
                pick(lang, "Start with F9 Performance Overlay", "Mostrar Overlay F9 al iniciar"),
                None,
                &mut app.cfg.perf_overlay,
                pal,
            ) {
                changed = true;
            }

            ui.add_space(12.0);
            ui.label(
                RichText::new(pick(
                    lang,
                    "Custom environment overrides (one KEY=VALUE per line):",
                    "Variables de entorno extra (KEY=VALUE por línea):",
                ))
                .size(12.5)
                .color(pal.text_secondary),
            );
            if ui
                .add(
                    egui::TextEdit::multiline(&mut app.cfg.custom_env)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                changed = true;
            }
        });
    }

    if changed {
        app.save_cfg();
    }
}

pub(super) fn draw_mods_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    card(ui, pal, |ui| {
        card_title(ui, "shader-replace", pal);
        ui.horizontal(|ui| {
            badge(
                ui,
                &format!("{} files detected", app.shader_replace_count),
                pal.accent_soft,
                pal.accent_bright,
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if styled_button(
                    ui,
                    pick(lang, "Open folder", "Abrir carpeta"),
                    Some(IconKind::Folder),
                    ButtonStyle::Normal,
                    app.root.shader_replace_dir.is_some(),
                    vec2(0.0, 28.0),
                    pal,
                ) && let Some(sr) = &app.root.shader_replace_dir
                {
                    open_in_explorer(sr);
                }
            });
        });
        ui.add_space(10.0);
        if pill_toggle_row(
            ui,
            "mods_sr_active",
            pick(lang, "Enable shader-replace overrides", "Activar parches shader-replace"),
            Some("bin\\shader-replace"),
            &mut app.cfg.shader_replace,
            pal,
        ) {
            app.save_cfg();
        }
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "User Content", "Contenido de Usuario"), pal);
        ui.horizontal(|ui| {
            ui.label(RichText::new(pick(lang, "User mods folder:", "Carpeta de mods de usuario:")).color(pal.text_secondary));
            if styled_button(
                ui,
                pick(lang, "Open mods\\", "Abrir mods\\"),
                Some(IconKind::Folder),
                ButtonStyle::Normal,
                true,
                vec2(0.0, 28.0),
                pal,
            ) {
                open_in_explorer(&app.root.mods_dir());
            }
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new(pick(
                lang,
                "Note: Native 1:1 Series X benchmark runs disable optional overrides when strict verification requires unmodified assets.",
                "Nota: Para validación estricta 1:1 Series X se recomienda mantener la carpeta limpia sin overrides ajenos.",
            ))
            .size(11.5)
            .color(pal.text_muted),
        );
    });
}

pub(super) fn draw_tools_tab(app: &mut KaixabankApp, ui: &mut egui::Ui, lang: UiLang, pal: &Palette) {
    // 3-column cache metric cards
    ui.columns(3, |cols| {
        cache_metric_card(
            &mut cols[0],
            "Shaders",
            &format_bytes(app.cache_sizes.0),
            pick(lang, "Clear shaders", "Limpiar shaders"),
            pal,
            || {
                let _ = std::fs::remove_dir_all(app.root.cache_dir().join("shaders"));
                app.refresh_caches();
                app.notify(ToastKind::Success, "Shaders cache cleared", "");
            },
        );
        cache_metric_card(
            &mut cols[1],
            "Images",
            &format_bytes(app.cache_sizes.1),
            pick(lang, "Clear images", "Limpiar imágenes"),
            pal,
            || {
                let _ = std::fs::remove_dir_all(app.root.cache_dir().join("images"));
                app.refresh_caches();
                app.notify(ToastKind::Success, "Images cache cleared", "");
            },
        );
        cache_metric_card(
            &mut cols[2],
            "DirectStorage",
            &format_bytes(app.cache_sizes.2),
            pick(lang, "Clear all cache", "Limpiar toda la caché"),
            pal,
            || {
                let _ = std::fs::remove_dir_all(app.root.cache_dir());
                app.refresh_caches();
                app.notify(ToastKind::Success, pick(lang, "All caches cleared", "Caché eliminada"), "");
            },
        );
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, pick(lang, "Precompilation & Diagnostics", "Precompilación y Diagnóstico"), pal);
        let mut full_prewarm = app.cfg.prewarm_all == AbTriState::On;
        if pill_toggle_row(
            ui,
            "tools_full_prewarm",
            pick(lang, "Full pipeline prewarm on launch (~83k PSOs)", "Prewarm completo al iniciar (~83k PSOs)"),
            Some(pick(
                lang,
                "LARP_PREWARM_ALL=1 — slower first boot, zero driving hitches",
                "LARP_PREWARM_ALL=1 — primer arranque largo, cero parones conduciendo",
            )),
            &mut full_prewarm,
            pal,
        ) {
            app.cfg.prewarm_all = if full_prewarm { AbTriState::On } else { AbTriState::Auto };
            app.save_cfg();
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if styled_button(
                ui,
                pick(lang, "Precompile Shaders & Pipelines", "Precompilar Shaders y Pipelines"),
                Some(IconKind::Download),
                ButtonStyle::Primary,
                app.bg_rx.is_none() && check_game_dir(&app.cfg.game_dir) == GameExeStatus::Ready,
                vec2(0.0, 32.0),
                pal,
            ) {
                app.start_precompile();
            }
            if styled_button(
                ui,
                pick(lang, "Open Save Data / Import Saves", "Abrir Partidas Guardadas"),
                Some(IconKind::Folder),
                ButtonStyle::Normal,
                true,
                vec2(0.0, 32.0),
                pal,
            ) {
                let dir = app.root.data_dir().join(read_title_id(&app.cfg.game_dir)).join("storage");
                open_in_explorer(&dir);
            }
            if styled_button(
                ui,
                pick(lang, "Open Logs Folder", "Abrir Carpeta de Logs"),
                Some(IconKind::Folder),
                ButtonStyle::Normal,
                true,
                vec2(0.0, 32.0),
                pal,
            ) {
                open_in_explorer(&app.root.logs_dir());
            }
            if styled_button(
                ui,
                pick(lang, "Export Diagnostics (.zip)", "Exportar Diagnóstico (.zip)"),
                None,
                ButtonStyle::Normal,
                true,
                vec2(0.0, 32.0),
                pal,
            ) {
                let summary = format!(
                    "Kaixabank v{}\r\nGPU: {} ({:.1} GB VRAM)\r\nReBAR: {:?}\r\nRAM: {:.1} GB\r\nConsole: {}\r\nResolution: {}\r\n",
                    app.root.version,
                    app.hw.gpu_name,
                    app.hw.vram_gb,
                    app.hw.rebar,
                    app.hw.ram_gb,
                    app.cfg.console,
                    app.cfg.resolution,
                );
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
    });

    ui.add_space(12.0);

    card(ui, pal, |ui| {
        card_title(ui, "GitHub Updates", pal);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut app.cfg.update_repo).desired_width(210.0));
            if styled_button(
                ui,
                pick(lang, "Check for Updates", "Buscar Actualizaciones"),
                Some(IconKind::Sparkles),
                ButtonStyle::Normal,
                app.bg_rx.is_none(),
                vec2(0.0, 30.0),
                pal,
            ) {
                app.save_cfg();
                app.start_update_check();
            }
            if let Some(upd) = &app.update_info {
                let badge_txt = match &upd.latest {
                    Some(l) => format!("v{} -> v{l}", upd.current),
                    None => format!("v{}", upd.current),
                };
                badge(ui, &badge_txt, pal.accent_soft, pal.accent_bright);
                if let Some(url) = &upd.download_url
                    && styled_button(
                        ui,
                        pick(lang, "Open Release Page", "Abrir Release"),
                        None,
                        ButtonStyle::Normal,
                        true,
                        vec2(0.0, 28.0),
                        pal,
                    )
                {
                    open_url(url);
                }
            }
        });
    });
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
        ui.label(RichText::new(size_text).size(19.0).strong().color(pal.text_primary));
        ui.add_space(8.0);
        if styled_button(ui, btn_label, None, ButtonStyle::Normal, true, vec2(ui.available_width(), 28.0), pal) {
            on_clear();
        }
    });
}
