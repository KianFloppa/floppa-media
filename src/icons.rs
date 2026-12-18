//! Icons drawn with lines and shapes, so they look the same on every system (no icon font, no emoji).

use eframe::egui::{self, pos2, vec2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Open,
    Prev,
    Next,
    Play,
    Pause,
    ZoomIn,
    ZoomOut,
    Fit,
    RotateLeft,
    RotateRight,
    Flip,
    Info,
    Delete,
    More,
    Settings,
    Fullscreen,
    ExitFullscreen,
    Volume(u8), // 0 = muted, 1..3 = loudness
    Back10,
    Fwd10,
    Loop,
    Subtitles,
    Slideshow,
    Close,
    Music,
    Grid,
    Picture,
}

pub fn draw(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let s = Stroke::new(1.7, c);
    let m = r.center();
    let u = r.width().min(r.height()) / 20.0; // unit: icons are designed on a 20x20 grid
    let pt = |x: f32, y: f32| pos2(m.x + x * u, m.y + y * u);
    let line = |a: Pos2, b: Pos2| p.line_segment([a, b], s);
    match icon {
        Icon::Open => {
            p.add(Shape::line(vec![pt(-7.0, -4.0), pt(-7.0, 6.0), pt(7.0, 6.0), pt(7.0, -2.0), pt(0.0, -2.0), pt(-2.0, -4.0), pt(-7.0, -4.0)], s));
        }
        Icon::Prev => {
            p.add(Shape::line(vec![pt(3.0, -6.0), pt(-3.0, 0.0), pt(3.0, 6.0)], Stroke::new(2.0, c)));
        }
        Icon::Next => {
            p.add(Shape::line(vec![pt(-3.0, -6.0), pt(3.0, 0.0), pt(-3.0, 6.0)], Stroke::new(2.0, c)));
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![pt(-4.5, -7.0), pt(7.0, 0.0), pt(-4.5, 7.0)], c, Stroke::NONE));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(pt(-6.0, -7.0), pt(-1.5, 7.0)), 1.0, c);
            p.rect_filled(Rect::from_min_max(pt(1.5, -7.0), pt(6.0, 7.0)), 1.0, c);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            p.circle_stroke(pt(-1.5, -1.5), 5.5 * u, s);
            line(pt(2.5, 2.5), pt(7.0, 7.0));
            line(pt(-4.0, -1.5), pt(1.0, -1.5));
            if icon == Icon::ZoomIn {
                line(pt(-1.5, -4.0), pt(-1.5, 1.0));
            }
        }
        Icon::Fit => {
            // a picture frame with a smaller picture inside
            p.rect_stroke(Rect::from_min_max(pt(-8.0, -6.5), pt(8.0, 6.5)), 2.0, s, egui::StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(pt(-4.0, -3.0), pt(4.0, 3.0)), 1.0, c);
        }
        Icon::RotateLeft | Icon::RotateRight => {
            let dir = if icon == Icon::RotateRight { 1.0 } else { -1.0 };
            let mut pts = Vec::new();
            for i in 0..=16 {
                let a = std::f32::consts::PI * (0.15 + 1.45 * i as f32 / 16.0);
                pts.push(pt(dir * 6.0 * a.cos(), 6.0 * a.sin() * -1.0 + 1.0));
            }
            let end = pts[0];
            p.add(Shape::line(pts, s));
            p.add(Shape::convex_polygon(vec![end + vec2(dir * 3.0 * u, -2.5 * u), end + vec2(dir * 1.0 * u, 3.0 * u), end + vec2(-dir * 3.0 * u, -0.5 * u)], c, Stroke::NONE));
        }
        Icon::Flip => {
            line(pt(0.0, -8.0), pt(0.0, 8.0));
            p.add(Shape::convex_polygon(vec![pt(-2.0, -5.0), pt(-2.0, 5.0), pt(-8.0, 5.0)], Color32::TRANSPARENT, s));
            p.add(Shape::convex_polygon(vec![pt(2.0, -5.0), pt(8.0, 5.0), pt(2.0, 5.0)], c, Stroke::NONE));
        }
        Icon::Info => {
            p.circle_stroke(m, 8.0 * u, s);
            line(pt(0.0, -1.0), pt(0.0, 5.0));
            p.circle_filled(pt(0.0, -4.5), 1.2 * u, c);
        }
        Icon::Delete => {
            line(pt(-7.0, -5.0), pt(7.0, -5.0));
            p.add(Shape::line(vec![pt(-3.0, -5.0), pt(-3.0, -7.5), pt(3.0, -7.5), pt(3.0, -5.0)], s));
            p.add(Shape::line(vec![pt(-5.5, -5.0), pt(-4.5, 7.5), pt(4.5, 7.5), pt(5.5, -5.0)], s));
            line(pt(-1.5, -1.5), pt(-1.5, 4.5));
            line(pt(1.5, -1.5), pt(1.5, 4.5));
        }
        Icon::More => {
            for x in [-6.0, 0.0, 6.0] {
                p.circle_filled(pt(x, 0.0), 1.6 * u, c);
            }
        }
        Icon::Settings => {
            let sw = Stroke::new(2.2, c);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                p.line_segment([pt(a.cos() * 4.5, a.sin() * 4.5), pt(a.cos() * 8.0, a.sin() * 8.0)], sw);
            }
            p.circle_stroke(m, 4.8 * u, Stroke::new(2.4, c));
        }
        Icon::Fullscreen | Icon::ExitFullscreen => {
            let inward = icon == Icon::ExitFullscreen;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = if inward { pt(2.5 * sx, 2.5 * sy) } else { pt(7.0 * sx, 7.0 * sy) };
                let h = if inward { pt(7.0 * sx, 2.5 * sy) } else { pt(2.5 * sx, 7.0 * sy) };
                let v = if inward { pt(2.5 * sx, 7.0 * sy) } else { pt(7.0 * sx, 2.5 * sy) };
                p.add(Shape::line(vec![h, corner, v], s));
            }
        }
        Icon::Volume(level) => {
            p.add(Shape::convex_polygon(vec![pt(-8.0, -3.0), pt(-4.0, -3.0), pt(1.0, -7.5), pt(1.0, 7.5), pt(-4.0, 3.0), pt(-8.0, 3.0)], c, Stroke::NONE));
            if level == 0 {
                line(pt(4.0, -3.5), pt(9.0, 3.5));
                line(pt(4.0, 3.5), pt(9.0, -3.5));
            } else {
                for i in 0..level.min(3) {
                    let rad = (4.0 + i as f32 * 3.0) * u;
                    let mut pts = Vec::new();
                    for k in 0..=10 {
                        let a = -0.9 + 1.8 * k as f32 / 10.0;
                        pts.push(pos2(m.x + 1.0 * u + rad * a.cos(), m.y + rad * a.sin()));
                    }
                    p.add(Shape::line(pts, s));
                }
            }
        }
        Icon::Back10 | Icon::Fwd10 => {
            let dir = if icon == Icon::Fwd10 { 1.0 } else { -1.0 };
            for off in [-3.0, 4.0] {
                p.add(Shape::convex_polygon(
                    if dir > 0.0 { vec![pt(off - 4.0, -5.5), pt(off + 3.0, 0.0), pt(off - 4.0, 5.5)] } else { vec![pt(-off + 4.0, -5.5), pt(-off - 3.0, 0.0), pt(-off + 4.0, 5.5)] },
                    c,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Loop => {
            p.add(Shape::line(vec![pt(-7.0, 2.0), pt(-7.0, -4.0), pt(6.0, -4.0)], s));
            p.add(Shape::convex_polygon(vec![pt(4.0, -7.0), pt(8.5, -4.0), pt(4.0, -1.0)], c, Stroke::NONE));
            p.add(Shape::line(vec![pt(7.0, -2.0), pt(7.0, 4.0), pt(-6.0, 4.0)], s));
            p.add(Shape::convex_polygon(vec![pt(-4.0, 1.0), pt(-8.5, 4.0), pt(-4.0, 7.0)], c, Stroke::NONE));
        }
        Icon::Subtitles => {
            p.rect_stroke(Rect::from_min_max(pt(-8.0, -6.0), pt(8.0, 6.0)), 2.0, s, egui::StrokeKind::Middle);
            line(pt(-5.0, 1.0), pt(-1.0, 1.0));
            line(pt(1.0, 1.0), pt(5.0, 1.0));
            line(pt(-5.0, 3.5), pt(3.0, 3.5));
        }
        Icon::Slideshow => {
            p.rect_stroke(Rect::from_min_max(pt(-8.0, -6.0), pt(8.0, 6.0)), 2.0, s, egui::StrokeKind::Middle);
            p.add(Shape::convex_polygon(vec![pt(-2.5, -3.0), pt(3.5, 0.0), pt(-2.5, 3.0)], c, Stroke::NONE));
        }
        Icon::Close => {
            line(pt(-6.0, -6.0), pt(6.0, 6.0));
            line(pt(-6.0, 6.0), pt(6.0, -6.0));
        }
        Icon::Grid => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                p.rect_stroke(Rect::from_center_size(pt(x * 4.0, y * 4.0), vec2(6.0 * u, 6.0 * u)), 1.5, s, egui::StrokeKind::Middle);
            }
        }
        Icon::Picture => {
            p.rect_stroke(Rect::from_min_max(pt(-8.0, -6.5), pt(8.0, 6.5)), 2.0, s, egui::StrokeKind::Middle);
            p.add(Shape::convex_polygon(vec![pt(-6.5, 5.0), pt(-2.0, -0.5), pt(2.0, 5.0)], c, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![pt(0.5, 5.0), pt(3.5, 1.5), pt(6.5, 5.0)], c, Stroke::NONE));
            p.circle_filled(pt(4.0, -3.0), 1.6 * u, c);
        }
        Icon::Music => {
            let sw = Stroke::new(2.0, c);
            p.line_segment([pt(-3.0, 5.0), pt(-3.0, -7.0)], sw);
            p.line_segment([pt(6.0, 3.0), pt(6.0, -9.0)], sw);
            p.add(Shape::convex_polygon(vec![pt(-3.0, -7.0), pt(6.0, -9.0), pt(6.0, -6.0), pt(-3.0, -4.0)], c, Stroke::NONE));
            p.circle_filled(pt(-5.5, 5.0), 2.8 * u, c);
            p.circle_filled(pt(3.5, 3.0), 2.8 * u, c);
        }
    }
}

/// A flat icon button. `size` is the square button size in points.
pub fn button(ui: &mut Ui, icon: Icon, size: f32, tip: &str, enabled: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { Sense::click() } else { Sense::hover() });
    let v = ui.visuals();
    let col = if !enabled {
        v.weak_text_color().gamma_multiply(0.6)
    } else if resp.hovered() {
        v.strong_text_color()
    } else {
        v.text_color()
    };
    if resp.hovered() && enabled {
        ui.painter().rect_filled(r, 6.0, v.widgets.hovered.weak_bg_fill);
    }
    draw(ui.painter(), r.shrink(size * 0.18), icon, col);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

/// Icon button with a fixed color (for the video overlay, which is always dark).
pub fn overlay_button(ui: &mut Ui, icon: Icon, size: f32, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 6.0, Color32::from_white_alpha(28));
    }
    draw(ui.painter(), r.shrink(size * 0.18), icon, Color32::from_gray(if resp.hovered() { 255 } else { 225 }));
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}
