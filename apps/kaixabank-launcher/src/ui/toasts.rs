//! Animated bottom-right toast notifications for Kaixabank Launcher.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, Frame, Margin, RichText, Stroke, vec2};

use super::icons::{IconKind, paint_icon};
use super::theme::{Palette, ease_out_cubic, with_alpha};

const MAX_TOASTS: usize = 4;
const DEFAULT_TTL: Duration = Duration::from_secs(4);
const ENTER_SECS: f32 = 0.22;
const EXIT_SECS: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

impl ToastKind {
    fn color(self, pal: &Palette) -> Color32 {
        match self {
            Self::Success => pal.good,
            Self::Info => pal.accent,
            Self::Warning => pal.warn,
            Self::Error => pal.bad,
        }
    }

    fn icon(self) -> IconKind {
        match self {
            Self::Success => IconKind::Check,
            Self::Info => IconKind::Info,
            Self::Warning | Self::Error => IconKind::Alert,
        }
    }
}

struct ToastItem {
    id: u64,
    kind: ToastKind,
    title: String,
    detail: String,
    created: Instant,
    duration: Duration,
}

#[derive(Default)]
pub struct ToastQueue {
    next_id: u64,
    items: Vec<ToastItem>,
}

impl ToastQueue {
    pub fn push(&mut self, kind: ToastKind, title: impl Into<String>, detail: impl Into<String>) {
        self.push_with_duration(kind, title, detail, DEFAULT_TTL);
    }

    pub fn push_with_duration(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        detail: impl Into<String>,
        duration: Duration,
    ) {
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(ToastItem {
            id,
            kind,
            title: title.into(),
            detail: detail.into(),
            created: Instant::now(),
            duration,
        });
        if self.items.len() > MAX_TOASTS {
            let overflow = self.items.len() - MAX_TOASTS;
            self.items.drain(0..overflow);
        }
    }

    pub fn has_active(&self) -> bool {
        !self.items.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn show(&mut self, ctx: &egui::Context, pal: &Palette) {
        let now = Instant::now();
        self.items.retain(|t| now.saturating_duration_since(t.created) < t.duration);
        if self.items.is_empty() {
            return;
        }

        let mut dismissed: Vec<u64> = Vec::new();
        egui::Area::new(egui::Id::unique("kaixabank_toasts"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -90.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    for item in &self.items {
                        let age = now.saturating_duration_since(item.created).as_secs_f32();
                        let ttl = item.duration.as_secs_f32();
                        let enter = ease_out_cubic((age / ENTER_SECS).clamp(0.0, 1.0));
                        let exit = if age > ttl - EXIT_SECS {
                            ((ttl - age) / EXIT_SECS).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        let alpha_f = enter * exit;
                        let alpha = (alpha_f * 255.0).round() as u8;
                        let slide_x = (1.0 - enter) * 26.0;
                        let accent = with_alpha(item.kind.color(pal), alpha);

                        ui.horizontal(|ui| {
                            ui.add_space(slide_x);
                            let resp = Frame::new()
                                .fill(with_alpha(pal.card_elevated, (alpha_f * 246.0).round() as u8))
                                .stroke(Stroke::new(1.0, with_alpha(pal.border, alpha)))
                                .shadow(pal.dock_shadow())
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_min_width(250.0);
                                    ui.set_max_width(340.0);
                                    ui.horizontal(|ui| {
                                        // Thin left colored status bar
                                        let (bar_rect, _) =
                                            ui.allocate_exact_size(vec2(3.0, 30.0), egui::Sense::hover());
                                        ui.painter().rect_filled(bar_rect, CornerRadius::same(2), accent);

                                        let (icon_rect, _) =
                                            ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                                        paint_icon(ui.painter(), icon_rect, item.kind.icon(), accent);

                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&item.title)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(with_alpha(pal.text_primary, alpha)),
                                            );
                                            if !item.detail.is_empty() {
                                                ui.label(
                                                    RichText::new(&item.detail)
                                                        .size(11.5)
                                                        .color(with_alpha(pal.text_secondary, alpha)),
                                                );
                                            }
                                        });
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                dismissed.push(item.id);
                            }
                        });
                    }
                });
            });

        if !dismissed.is_empty() {
            self.items.retain(|t| !dismissed.contains(&t.id));
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_caps_active_toasts_at_max() {
        let mut q = ToastQueue::default();
        for i in 0..7 {
            q.push(ToastKind::Info, format!("t{i}"), "detail");
        }
        assert_eq!(q.len(), MAX_TOASTS);
        assert!(q.has_active());
    }
}
