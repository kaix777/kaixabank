//! Pure vector icons and brand mark painted via `egui::Painter`.

use std::f32::consts::TAU;

use eframe::egui::{self, Color32, CornerRadius, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

use super::theme::{Palette, with_alpha};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Game,
    Display,
    Quality,
    Controls,
    Options,
    Advanced,
    Mods,
    Tools,
    Play,
    Stop,
    ChevronLeft,
    ChevronRight,
    Sun,
    Folder,
    Sparkles,
    Check,
    Alert,
    Info,
    Download,
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new((s * 0.21).clamp(1.25, 2.1), color);

    match kind {
        IconKind::Game => {
            // Clean console/controller silhouette
            let body = Rect::from_center_size(c, vec2(s * 1.65, s * 1.08));
            painter.rect_stroke(body, CornerRadius::same((s * 0.42) as u8), stroke, StrokeKind::Middle);
            // D-pad on the left
            let l = pos2(c.x - s * 0.40, c.y);
            painter.line_segment([pos2(l.x - s * 0.20, l.y), pos2(l.x + s * 0.20, l.y)], stroke);
            painter.line_segment([pos2(l.x, l.y - s * 0.20), pos2(l.x, l.y + s * 0.20)], stroke);
            // Action dots on the right
            painter.circle_filled(pos2(c.x + s * 0.46, c.y - s * 0.12), s * 0.12, color);
            painter.circle_filled(pos2(c.x + s * 0.28, c.y + s * 0.14), s * 0.12, color);
        }
        IconKind::Display => {
            let screen = Rect::from_center_size(pos2(c.x, c.y - s * 0.12), vec2(s * 1.56, s * 1.06));
            painter.rect_stroke(screen, CornerRadius::same(2), stroke, StrokeKind::Middle);
            painter.line_segment([pos2(c.x, screen.bottom()), pos2(c.x, c.y + s * 0.72)], stroke);
            painter.line_segment([pos2(c.x - s * 0.44, c.y + s * 0.72), pos2(c.x + s * 0.44, c.y + s * 0.72)], stroke);
        }
        IconKind::Quality => {
            // Four-point sparkle diamond
            let pts = vec![
                pos2(c.x, c.y - s * 0.80),
                pos2(c.x + s * 0.24, c.y - s * 0.24),
                pos2(c.x + s * 0.80, c.y),
                pos2(c.x + s * 0.24, c.y + s * 0.24),
                pos2(c.x, c.y + s * 0.80),
                pos2(c.x - s * 0.24, c.y + s * 0.24),
                pos2(c.x - s * 0.80, c.y),
                pos2(c.x - s * 0.24, c.y - s * 0.24),
            ];
            painter.add(Shape::closed_line(pts, stroke));
            painter.circle_filled(c, s * 0.16, color);
        }
        IconKind::Controls => {
            // Keyboard / keybind layout lines
            let board = Rect::from_center_size(c, vec2(s * 1.62, s * 1.10));
            painter.rect_stroke(board, CornerRadius::same(2), stroke, StrokeKind::Middle);
            for dx in [-0.42f32, 0.0, 0.42] {
                painter.circle_filled(pos2(c.x + s * dx, c.y - s * 0.18), s * 0.10, color);
            }
            painter.line_segment([pos2(c.x - s * 0.46, c.y + s * 0.22), pos2(c.x + s * 0.46, c.y + s * 0.22)], stroke);
        }
        IconKind::Options => {
            // Two crisp horizontal slider bars
            for (dy, knob_x) in [(-0.34f32, -0.18f32), (0.34f32, 0.24f32)] {
                let y = c.y + s * dy;
                painter.line_segment([pos2(c.x - s * 0.72, y), pos2(c.x + s * 0.72, y)], stroke);
                painter.circle_filled(pos2(c.x + s * knob_x, y), s * 0.22, color);
            }
        }
        IconKind::Advanced => {
            // Bolt / performance icon
            let pts = vec![
                pos2(c.x + s * 0.14, c.y - s * 0.80),
                pos2(c.x - s * 0.56, c.y + s * 0.08),
                pos2(c.x + s * 0.02, c.y + s * 0.08),
                pos2(c.x - s * 0.14, c.y + s * 0.80),
                pos2(c.x + s * 0.56, c.y - s * 0.08),
                pos2(c.x - s * 0.02, c.y - s * 0.08),
            ];
            painter.add(Shape::closed_line(pts, stroke));
        }
        IconKind::Mods => {
            // Stacked layers
            let top = vec![
                pos2(c.x, c.y - s * 0.68),
                pos2(c.x + s * 0.74, c.y - s * 0.24),
                pos2(c.x, c.y + s * 0.20),
                pos2(c.x - s * 0.74, c.y - s * 0.24),
            ];
            painter.add(Shape::closed_line(top, stroke));
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.70, c.y + s * 0.16),
                    pos2(c.x, c.y + s * 0.56),
                    pos2(c.x + s * 0.70, c.y + s * 0.16),
                ],
                stroke,
            ));
        }
        IconKind::Tools => {
            // Gear ring + spokes
            painter.circle_stroke(c, s * 0.44, stroke);
            painter.circle_filled(c, s * 0.14, color);
            for i in 0..6 {
                let ang = (i as f32) * (TAU / 6.0);
                let inner = pos2(c.x + ang.cos() * s * 0.52, c.y + ang.sin() * s * 0.52);
                let outer = pos2(c.x + ang.cos() * s * 0.78, c.y + ang.sin() * s * 0.78);
                painter.line_segment([inner, outer], stroke);
            }
        }
        IconKind::Play => {
            let pts = vec![
                pos2(c.x - s * 0.40, c.y - s * 0.62),
                pos2(c.x + s * 0.62, c.y),
                pos2(c.x - s * 0.40, c.y + s * 0.62),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Stop => {
            let sq = Rect::from_center_size(c, vec2(s * 1.05, s * 1.05));
            painter.rect_filled(sq, CornerRadius::same(2), color);
        }
        IconKind::ChevronLeft => {
            painter.add(Shape::line(
                vec![
                    pos2(c.x + s * 0.25, c.y - s * 0.50),
                    pos2(c.x - s * 0.28, c.y),
                    pos2(c.x + s * 0.25, c.y + s * 0.50),
                ],
                stroke,
            ));
        }
        IconKind::ChevronRight => {
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.25, c.y - s * 0.50),
                    pos2(c.x + s * 0.28, c.y),
                    pos2(c.x - s * 0.25, c.y + s * 0.50),
                ],
                stroke,
            ));
        }
        IconKind::Sun => {
            painter.circle_stroke(c, s * 0.34, stroke);
            for i in 0..8 {
                let ang = (i as f32) * (TAU / 8.0);
                let p1 = pos2(c.x + ang.cos() * s * 0.56, c.y + ang.sin() * s * 0.56);
                let p2 = pos2(c.x + ang.cos() * s * 0.80, c.y + ang.sin() * s * 0.80);
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::Folder => {
            let body = Rect::from_min_max(pos2(c.x - s * 0.72, c.y - s * 0.30), pos2(c.x + s * 0.72, c.y + s * 0.58));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Middle);
            painter.line_segment(
                [pos2(c.x - s * 0.72, c.y - s * 0.30), pos2(c.x - s * 0.72, c.y - s * 0.54)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.72, c.y - s * 0.54), pos2(c.x - s * 0.14, c.y - s * 0.54)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.14, c.y - s * 0.54), pos2(c.x + s * 0.06, c.y - s * 0.30)],
                stroke,
            );
        }
        IconKind::Sparkles => {
            let main = vec![
                pos2(c.x - s * 0.12, c.y - s * 0.76),
                pos2(c.x + s * 0.10, c.y - s * 0.18),
                pos2(c.x + s * 0.62, c.y + s * 0.04),
                pos2(c.x + s * 0.10, c.y + s * 0.26),
                pos2(c.x - s * 0.12, c.y + s * 0.78),
                pos2(c.x - s * 0.34, c.y + s * 0.26),
                pos2(c.x - s * 0.80, c.y + s * 0.04),
                pos2(c.x - s * 0.34, c.y - s * 0.18),
            ];
            painter.add(Shape::closed_line(main, stroke));
            painter.circle_filled(pos2(c.x + s * 0.56, c.y - s * 0.56), s * 0.14, color);
        }
        IconKind::Check => {
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.56, c.y + s * 0.02),
                    pos2(c.x - s * 0.16, c.y + s * 0.44),
                    pos2(c.x + s * 0.58, c.y - s * 0.40),
                ],
                stroke,
            ));
        }
        IconKind::Alert => {
            let tri = vec![
                pos2(c.x, c.y - s * 0.72),
                pos2(c.x + s * 0.76, c.y + s * 0.62),
                pos2(c.x - s * 0.76, c.y + s * 0.62),
            ];
            painter.add(Shape::closed_line(tri, stroke));
            painter.line_segment([pos2(c.x, c.y - s * 0.24), pos2(c.x, c.y + s * 0.18)], stroke);
            painter.circle_filled(pos2(c.x, c.y + s * 0.42), s * 0.10, color);
        }
        IconKind::Info => {
            painter.circle_stroke(c, s * 0.72, stroke);
            painter.circle_filled(pos2(c.x, c.y - s * 0.30), s * 0.11, color);
            painter.line_segment([pos2(c.x, c.y - s * 0.02), pos2(c.x, c.y + s * 0.40)], stroke);
        }
        IconKind::Download => {
            painter.line_segment([pos2(c.x, c.y - s * 0.68), pos2(c.x, c.y + s * 0.24)], stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.36, c.y - s * 0.10),
                    pos2(c.x, c.y + s * 0.28),
                    pos2(c.x + s * 0.36, c.y - s * 0.10),
                ],
                stroke,
            ));
            painter.line_segment([pos2(c.x - s * 0.62, c.y + s * 0.62), pos2(c.x + s * 0.62, c.y + s * 0.62)], stroke);
        }
    }
}

pub fn paint_moon_cutout(painter: &egui::Painter, rect: Rect, color: Color32, cutout_bg: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    painter.circle_filled(c, s * 0.64, color);
    painter.circle_filled(pos2(c.x + s * 0.30, c.y - s * 0.24), s * 0.54, cutout_bg);
}

pub fn paint_logo(ui: &mut egui::Ui, size: f32, pal: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let r = (size * 0.26).round() as u8;
    p.rect(
        rect,
        CornerRadius::same(r),
        pal.accent_soft,
        Stroke::new(1.5, with_alpha(pal.accent, 210)),
        StrokeKind::Inside,
    );
    let c = rect.center();
    let k = size / 34.0;
    let s = Stroke::new(2.7 * k, pal.accent_bright);
    p.line_segment([pos2(c.x - 6.0 * k, c.y - 8.5 * k), pos2(c.x - 6.0 * k, c.y + 8.5 * k)], s);
    p.line_segment([pos2(c.x + 6.5 * k, c.y - 8.5 * k), pos2(c.x - 3.5 * k, c.y)], s);
    p.line_segment([pos2(c.x - 3.5 * k, c.y), pos2(c.x + 6.5 * k, c.y + 8.5 * k)], s);
}

pub fn window_icon() -> egui::IconData {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            let border = x < 2 || y < 2 || x >= SIZE - 2 || y >= SIZE - 2;
            let stem = (7..=10).contains(&x) && (7..=24).contains(&y);
            let upper_arm = (10..=23).contains(&x) && ((y as isize - (16 - (x as isize - 10))).abs() <= 1);
            let lower_arm = (10..=23).contains(&x) && ((y as isize - (16 + (x as isize - 10))).abs() <= 1);
            let (r, g, b, a) = if stem || upper_arm || lower_arm {
                (103, 214, 255, 255)
            } else if border {
                (56, 189, 248, 255)
            } else {
                (16, 18, 23, 255)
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
