//! Right-side inspector panel: live VRAM estimator bar (with Trim/Undo) and
//! contextual description card for the hovered/selected setting.

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, vec2,
};

use super::KaixabankApp;
use super::icons::IconKind;
use super::theme::{Palette, with_alpha};
use super::toasts::ToastKind;
use super::widgets::{ButtonStyle, badge, card, styled_button};
use crate::budget::{self, FitVerdict, SegmentKind, TrimUndo};
use crate::texts::{UiLang, pick};

#[derive(Clone, Debug)]
pub(in crate::ui) struct ContextHelp {
    pub title: String,
    pub body: String,
    pub default_label: String,
    pub is_modified: bool,
    pub reset_key: Option<&'static str>,
}

impl Default for ContextHelp {
    fn default() -> Self {
        Self {
            title: "Kaixabank Launcher".to_owned(),
            body: "Hover or adjust any setting to inspect what it controls, its default value, and its VRAM impact."
                .to_owned(),
            default_label: "Auto".to_owned(),
            is_modified: false,
            reset_key: None,
        }
    }
}

pub(super) fn draw_inspector(
    app: &mut KaixabankApp,
    ui: &mut egui::Ui,
    lang: UiLang,
    pal: &Palette,
) {
    let fit = budget::evaluate_config_fit(&app.hw, &app.cfg);

    egui::Panel::right("kaixabank_inspector")
        .exact_size(268.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(pal.sidebar)
                .inner_margin(Margin::symmetric(14, 16))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // 1. Live VRAM Estimator Card
                    card(ui, pal, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(pick(lang, "VRAM ESTIMATE", "ESTIMACIÓN VRAM"))
                                    .size(10.5)
                                    .strong()
                                    .color(pal.text_muted),
                            );
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                let (txt, bg, fg) = match fit.verdict {
                                    FitVerdict::Fits => {
                                        (pick(lang, "FITS", "ENTRA"), pal.good_bg, pal.good)
                                    }
                                    FitVerdict::Tight => {
                                        (pick(lang, "TIGHT", "JUSTO"), pal.warn_bg, pal.warn)
                                    }
                                    FitVerdict::Over => {
                                        (pick(lang, "OVER", "EXCEDE"), pal.bad_bg, pal.bad)
                                    }
                                };
                                badge(ui, txt, bg, fg);
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "{:.1}–{:.1} of {:.1} GB",
                                fit.low_gb, fit.high_gb, fit.budget_gb
                            ))
                            .size(16.5)
                            .strong()
                            .color(pal.text_primary),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{:.1} GB dedicated ({:.0}% budget)",
                                fit.total_vram_gb,
                                if fit.budget_gb > 0.0 {
                                    (fit.estimated_gb / fit.budget_gb * 100.0).min(199.0)
                                } else {
                                    0.0
                                }
                            ))
                            .size(11.0)
                            .color(pal.text_muted),
                        );
                        ui.add_space(10.0);

                        // Segmented usage bar
                        let bar_w = ui.available_width().max(80.0);
                        let (bar_rect, _) =
                            ui.allocate_exact_size(vec2(bar_w, 10.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(bar_rect, CornerRadius::same(5), pal.control_hover);
                        let denom = fit.budget_gb.max(fit.high_gb).max(1.0);
                        let mut x = bar_rect.left();
                        for seg in &fit.segments {
                            let seg_w = ((seg.gb / denom) as f32 * bar_w).max(2.0);
                            let right = (x + seg_w).min(bar_rect.right());
                            if right > x {
                                let col = match seg.kind {
                                    SegmentKind::Base => pal.accent,
                                    SegmentKind::Feature => pal.warn,
                                };
                                p.rect_filled(
                                    egui::Rect::from_min_max(
                                        egui::pos2(x, bar_rect.top()),
                                        egui::pos2(right, bar_rect.bottom()),
                                    ),
                                    CornerRadius::same(3),
                                    col,
                                );
                                x = right + 1.0;
                            }
                        }
                        if fit.budget_gb > 0.0 && fit.budget_gb < denom {
                            let bx = bar_rect.left()
                                + ((fit.budget_gb / denom) as f32 * bar_w).clamp(1.0, bar_w - 1.0);
                            p.line_segment(
                                [
                                    egui::pos2(bx, bar_rect.top() - 2.0),
                                    egui::pos2(bx, bar_rect.bottom() + 2.0),
                                ],
                                Stroke::new(1.5, with_alpha(pal.bad, 210)),
                            );
                        }

                        ui.add_space(10.0);
                        for seg in &fit.segments {
                            let col = match seg.kind {
                                SegmentKind::Base => pal.accent,
                                SegmentKind::Feature => pal.warn,
                            };
                            ui.horizontal(|ui| {
                                let (dot, _) =
                                    ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.2, col);
                                ui.label(
                                    RichText::new(seg.label)
                                        .size(11.5)
                                        .color(pal.text_secondary),
                                );
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{:.2} GB", seg.gb))
                                            .size(11.5)
                                            .strong()
                                            .color(pal.text_primary),
                                    );
                                });
                            });
                        }

                        for reason in &fit.reasons {
                            ui.add_space(6.0);
                            let col = if fit.verdict == FitVerdict::Over {
                                pal.bad
                            } else {
                                pal.warn
                            };
                            ui.label(RichText::new(*reason).size(11.0).color(col));
                        }

                        if !fit.trim_actions.is_empty() {
                            ui.add_space(8.0);
                            if styled_button(
                                ui,
                                pick(lang, "Trim to fit", "Ajustar para caber"),
                                Some(IconKind::Sparkles),
                                ButtonStyle::Primary,
                                true,
                                vec2(ui.available_width(), 28.0),
                                pal,
                            ) {
                                let undo = budget::apply_trim_actions(&mut app.cfg, &fit.trim_actions);
                                app.trim_undo = Some(undo);
                                app.save_cfg();
                                app.notify(
                                    ToastKind::Success,
                                    pick(lang, "Settings trimmed", "Ajustes reducidos"),
                                    pick(lang, "Lowered VRAM footprint to fit your GPU.", "VRAM ajustada para tu GPU."),
                                );
                            }
                        } else if let Some(undo) = app.trim_undo.clone() {
                            ui.add_space(8.0);
                            if styled_button(
                                ui,
                                pick(lang, "Undo trim", "Deshacer ajuste"),
                                None,
                                ButtonStyle::Normal,
                                true,
                                vec2(ui.available_width(), 26.0),
                                pal,
                            ) {
                                undo.restore(&mut app.cfg);
                                app.trim_undo = None;
                                app.save_cfg();
                                app.notify(
                                    ToastKind::Info,
                                    pick(lang, "Trim undone", "Ajuste revertido"),
                                    "",
                                );
                            }
                        }
                    });

                    ui.add_space(12.0);

                    // 2. Contextual Help Card
                    let help = app.context_help.clone();
                    card(ui, pal, |ui| {
                        ui.label(
                            RichText::new(pick(lang, "SETTING DETAILS", "DETALLE DEL AJUSTE"))
                                .size(10.5)
                                .strong()
                                .color(pal.text_muted),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(&help.title)
                                .size(13.5)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(&help.body)
                                .size(12.0)
                                .color(pal.text_secondary),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(pick(lang, "Default:", "Por defecto:"))
                                    .size(11.0)
                                    .color(pal.text_muted),
                            );
                            badge(ui, &help.default_label, pal.control, pal.text_primary);
                        });
                        if help.is_modified
                            && let Some(key) = help.reset_key
                        {
                            ui.add_space(8.0);
                            if styled_button(
                                ui,
                                pick(lang, "Reset to Auto", "Restablecer a Auto"),
                                None,
                                ButtonStyle::Normal,
                                true,
                                vec2(ui.available_width(), 26.0),
                                pal,
                            ) {
                                app.reset_single_setting(key);
                            }
                        }
                    });

                    // Silence unused warning if TrimUndo is inspected indirectly
                    let _: Option<&TrimUndo> = app.trim_undo.as_ref();
                    let _ = Color32::TRANSPARENT;
                });
        });
}
