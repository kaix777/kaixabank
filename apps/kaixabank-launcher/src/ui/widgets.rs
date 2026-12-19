//! Custom animated `egui` widgets for Kaixabank Launcher.

use std::fmt::Debug;
use std::hash::Hash;

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Margin, RichText, Sense, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};

use super::icons::{IconKind, paint_icon};
use super::theme::{Palette, lerp_color, with_alpha};
use crate::paths::open_url;

pub fn card(ui: &mut egui::Ui, pal: &Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(14))
        .shadow(pal.card_shadow())
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

pub fn hero_card(ui: &mut egui::Ui, pal: &Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    let resp = Frame::new()
        .fill(pal.card_elevated)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(16))
        .shadow(pal.dock_shadow())
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
    // Subtle top accent hairline inside the hero card
    let r = resp.response.rect;
    let pad = 22.0;
    if r.width() > pad * 2.0 {
        ui.painter().line_segment(
            [pos2(r.left() + pad, r.top() + 0.5), pos2(r.right() - pad, r.top() + 0.5)],
            Stroke::new(1.5, with_alpha(pal.accent, 140)),
        );
    }
}

pub fn card_title(ui: &mut egui::Ui, title: &str, pal: &Palette) {
    ui.label(RichText::new(title).size(13.5).strong().color(pal.text_primary));
    ui.add_space(6.0);
}

pub fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(fg));
        });
}

pub fn pill_toggle(
    ui: &mut egui::Ui,
    id_salt: impl Hash + Debug,
    label: &str,
    value: &mut bool,
    pal: &Palette,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let mut changed = false;
    ui.horizontal(|ui| {
        let track_size = vec2(38.0, 22.0);
        let (track_rect, track_resp) = ui.allocate_exact_size(track_size, Sense::click());
        if track_resp.clicked() {
            *value = !*value;
            changed = true;
        }
        let mut hovered = track_resp.hovered();
        if !label.is_empty() {
            let lbl_resp = ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .size(13.0)
                        .color(if *value { pal.text_primary } else { pal.text_secondary }),
                )
                .sense(Sense::click()),
            );
            if lbl_resp.clicked() {
                *value = !*value;
                changed = true;
            }
            hovered |= lbl_resp.hovered();
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let anim = ui.ctx().animate_bool_with_time(id, *value, 0.16);
        let off_bg = if hovered { pal.control_hover } else { pal.control };
        let track_bg = lerp_color(off_bg, pal.toggle_on, anim);
        let track_border = lerp_color(pal.border, pal.toggle_on, anim);
        let p = ui.painter();
        p.rect(
            track_rect,
            CornerRadius::same(11),
            track_bg,
            Stroke::new(1.0, track_border),
            StrokeKind::Inside,
        );
        let knob_x = track_rect.left() + 11.0 + 16.0 * anim;
        let knob_c = pos2(knob_x, track_rect.center().y);
        let knob_col = lerp_color(pal.toggle_knob_off, pal.toggle_knob_on, anim);
        p.circle_filled(pos2(knob_c.x, knob_c.y + 0.8), 7.6, Color32::from_black_alpha(38));
        p.circle_filled(knob_c, 7.6, knob_col);
        if anim > 0.05 {
            p.circle_filled(knob_c, 2.0, with_alpha(track_bg, (anim * 220.0).round() as u8));
        }
    });
    changed
}

pub fn pill_toggle_row(
    ui: &mut egui::Ui,
    id_salt: impl Hash + Debug,
    label: &str,
    hint: Option<&str>,
    value: &mut bool,
    pal: &Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                RichText::new(label)
                    .size(13.0)
                    .color(if *value { pal.text_primary } else { pal.text_secondary }),
            );
            if let Some(h) = hint {
                ui.label(RichText::new(h).size(11.5).color(pal.text_muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            changed = pill_toggle(ui, id_salt, "", value, pal);
        });
    });
    changed
}

#[allow(dead_code)]
pub fn clean_checkbox(
    ui: &mut egui::Ui,
    id_salt: impl Hash + Debug,
    label: &str,
    value: &mut bool,
    pal: &Palette,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let mut changed = false;
    ui.horizontal(|ui| {
        let (box_rect, box_resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
        if box_resp.clicked() {
            *value = !*value;
            changed = true;
        }
        let mut hovered = box_resp.hovered();
        if !label.is_empty() {
            let lbl_resp = ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .size(13.0)
                        .color(if *value { pal.text_primary } else { pal.text_secondary }),
                )
                .sense(Sense::click()),
            );
            if lbl_resp.clicked() {
                *value = !*value;
                changed = true;
            }
            hovered |= lbl_resp.hovered();
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let t = ui.ctx().animate_bool_with_time(id, *value, 0.14);
        let fill = lerp_color(if hovered { pal.control_hover } else { pal.control }, pal.toggle_on, t);
        let stroke = lerp_color(pal.border, pal.toggle_on, t);
        let p = ui.painter();
        p.rect(box_rect, CornerRadius::same(5), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        if t > 0.08 {
            let c = box_rect.center();
            let check_col = with_alpha(pal.toggle_knob_on, (t * 255.0).round() as u8);
            p.add(Shape::line(
                vec![
                    pos2(c.x - 4.3, c.y + 0.1),
                    pos2(c.x - 1.2, c.y + 3.2),
                    pos2(c.x + 4.5, c.y - 3.3),
                ],
                Stroke::new(1.9, check_col),
            ));
        }
    });
    changed
}

#[allow(clippy::too_many_arguments)]
pub fn clean_slider_u32(
    ui: &mut egui::Ui,
    id_salt: impl Hash + Debug,
    label: &str,
    value: &mut u32,
    min: u32,
    max: u32,
    value_text: &str,
    pal: &Palette,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let mut changed = false;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(13.0).color(pal.text_secondary));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(value_text).size(12.5).strong().color(pal.text_primary));
            });
        });

        let width = ui.available_width().max(120.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
        let pad = 7.0;
        let left = rect.left() + pad;
        let right = (rect.right() - pad).max(left + 1.0);
        let span = (max.saturating_sub(min)).max(1) as f32;

        if (resp.clicked() || resp.dragged())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let frac = ((pos.x - left) / (right - left)).clamp(0.0, 1.0);
            let next = min + (frac * span).round() as u32;
            if next != *value {
                *value = next.clamp(min, max);
                changed = true;
            }
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let target_frac = ((*value).clamp(min, max) - min) as f32 / span;
        let frac = ui.ctx().animate_value_with_time(id, target_frac, 0.08);
        let cy = rect.center().y;
        let p = ui.painter();

        let track = egui::Rect::from_min_max(pos2(left, cy - 3.0), pos2(right, cy + 3.0));
        p.rect_filled(track, CornerRadius::same(3), pal.control_hover);

        let handle_x = left + (right - left) * frac;
        let fill_rect = egui::Rect::from_min_max(pos2(left, cy - 3.0), pos2(handle_x, cy + 3.0));
        p.rect_filled(fill_rect, CornerRadius::same(3), pal.accent);

        let hover_t = ui.ctx().animate_bool_with_time(id.with("h"), resp.hovered() || resp.dragged(), 0.12);
        let knob_r = 7.0 + hover_t * 1.1;
        p.circle_filled(pos2(handle_x, cy + 1.0), knob_r + 0.6, Color32::from_black_alpha(70));
        p.circle_filled(pos2(handle_x, cy), knob_r, pal.toggle_on);
        p.circle_filled(pos2(handle_x, cy), 2.3, pal.toggle_knob_on);
    });

    changed
}

pub fn segmented_pills<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + Debug,
    current: &mut T,
    items: &[(T, &str)],
    pal: &Palette,
) -> bool {
    let base_id = ui.make_persistent_id(id_salt);
    let mut changed = false;
    Frame::new()
        .fill(pal.control)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                for (idx, &(val, label)) in items.iter().enumerate() {
                    let active = *current == val;
                    let item_id = base_id.with(idx);
                    let font = egui::FontId::proportional(12.5);
                    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
                    let size = vec2(galley.size().x + 20.0, 26.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    if resp.clicked() && !active {
                        *current = val;
                        changed = true;
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let act_t = ui.ctx().animate_bool_with_time(item_id.with("a"), active, 0.14);
                    let hov_t = ui.ctx().animate_bool_with_time(item_id.with("h"), resp.hovered() && !active, 0.12);
                    let bg = lerp_color(
                        lerp_color(Color32::TRANSPARENT, pal.control_hover, hov_t),
                        pal.toggle_on,
                        act_t,
                    );
                    let fg = lerp_color(
                        lerp_color(pal.text_secondary, pal.text_primary, hov_t),
                        pal.toggle_knob_on,
                        act_t,
                    );
                    let p = ui.painter();
                    if bg.a() > 0 {
                        p.rect_filled(rect, CornerRadius::same(7), bg);
                    }
                    let text_pos = pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5);
                    p.text(text_pos, egui::Align2::LEFT_TOP, label, font, fg);
                }
            });
        });
    changed
}

pub fn segmented_pills_str(
    ui: &mut egui::Ui,
    id_salt: impl Hash + Debug,
    current: &mut String,
    items: &[(&str, &str)],
    pal: &Palette,
) -> bool {
    let base_id = ui.make_persistent_id(id_salt);
    let mut changed = false;
    Frame::new()
        .fill(pal.control)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                for (idx, &(val, label)) in items.iter().enumerate() {
                    let active = current.as_str() == val;
                    let item_id = base_id.with(idx);
                    let font = egui::FontId::proportional(12.5);
                    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
                    let size = vec2(galley.size().x + 18.0, 26.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    if resp.clicked() && !active {
                        *current = val.to_owned();
                        changed = true;
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let act_t = ui.ctx().animate_bool_with_time(item_id.with("a"), active, 0.14);
                    let hov_t = ui.ctx().animate_bool_with_time(item_id.with("h"), resp.hovered() && !active, 0.12);
                    let bg = lerp_color(
                        lerp_color(Color32::TRANSPARENT, pal.control_hover, hov_t),
                        pal.toggle_on,
                        act_t,
                    );
                    let fg = lerp_color(
                        lerp_color(pal.text_secondary, pal.text_primary, hov_t),
                        pal.toggle_knob_on,
                        act_t,
                    );
                    let p = ui.painter();
                    if bg.a() > 0 {
                        p.rect_filled(rect, CornerRadius::same(7), bg);
                    }
                    let text_pos = pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5);
                    p.text(text_pos, egui::Align2::LEFT_TOP, label, font, fg);
                }
            });
        });
    changed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Normal,
    Primary,
    Danger,
}

pub fn styled_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<IconKind>,
    style: ButtonStyle,
    enabled: bool,
    min_size: Vec2,
    pal: &Palette,
) -> bool {
    let id = ui.make_persistent_id(("sbtn", label, style as u8));
    let font = egui::FontId::proportional(if min_size.y >= 34.0 { 13.5 } else { 12.5 });
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let desired = vec2((galley.size().x + icon_w + 26.0).max(min_size.x), min_size.y.max(30.0));
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hov_t = ui.ctx().animate_bool_with_time(id, hovered, 0.13);

    let (base_bg, hover_bg, border, fg) = if !enabled {
        (pal.control, pal.control, pal.border_subtle, pal.text_muted)
    } else {
        match style {
            ButtonStyle::Normal => (pal.control, pal.control_hover, pal.border, pal.text_primary),
            ButtonStyle::Primary => (pal.accent, pal.accent_bright, pal.accent_bright, pal.play_text),
            ButtonStyle::Danger => (
                pal.bad,
                lerp_color(pal.bad, Color32::WHITE, 0.16),
                pal.bad,
                Color32::from_rgb(16, 12, 14),
            ),
        }
    };
    let bg = lerp_color(base_bg, hover_bg, hov_t);
    let p = ui.painter();
    let rad = CornerRadius::same(if min_size.y >= 34.0 { 10 } else { 8 });
    p.rect(rect, rad, bg, Stroke::new(1.0, border), StrokeKind::Inside);

    let content_w = galley.size().x + icon_w;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(kind) = icon {
        let icon_rect = egui::Rect::from_center_size(pos2(start_x + 6.5, rect.center().y), Vec2::splat(13.0));
        paint_icon(p, icon_rect, kind, fg);
    }
    let text_pos = pos2(start_x + icon_w, rect.center().y - galley.size().y * 0.5);
    p.text(text_pos, egui::Align2::LEFT_TOP, label, font, fg);

    enabled && resp.clicked()
}

pub fn status_row(
    ui: &mut egui::Ui,
    label: &str,
    ok: bool,
    detail: &str,
    link: Option<(&str, &str)>,
    pal: &Palette,
) {
    ui.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        let dot_col = if ok { pal.good } else { pal.warn };
        ui.painter().circle_filled(dot_rect.center(), 4.0, dot_col);
        ui.label(RichText::new(label).size(13.0).strong().color(pal.text_primary));
        ui.label(RichText::new(detail).size(12.0).color(pal.text_secondary));
        if let Some((btn, url)) = link {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if styled_button(ui, btn, None, ButtonStyle::Normal, true, vec2(0.0, 26.0), pal) {
                    open_url(url);
                }
            });
        }
    });
}
