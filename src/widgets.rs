//! 纯绘制与基础交互组件：字体、渐变、卡片、滑块、文本排版。
//! 与业务状态无关，所有颜色由调用方从当前 `Palette` 传入。

use eframe::egui::epaint::Mesh;
use eframe::egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Id, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::{mix, Palette};

pub const FONT_MEDIUM: &str = "shijian-medium";
pub const FONT_BOLD: &str = "shijian-bold";
pub const FONT_MONO_BOLD: &str = "shijian-mono-bold";

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_MEDIUM.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_BOLD.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_MONO_BOLD.into()))
}

pub fn cr(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)
}

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    let a = ((color.a() as u16 * alpha as u16) / 255) as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Multiply an existing alpha by `factor` (0..=1).
pub fn fade(color: Color32, factor: f32) -> Color32 {
    let a = (color.a() as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

pub fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn smoothstep(t: f32) -> f32 {
    let t = clamp01(t);
    t * t * (3.0 - 2.0 * t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    1.0 - (1.0 - t).powi(3)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// ===========================================================================
// 文本
// ===========================================================================

pub fn text_width(painter: &Painter, text: &str, font: FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// Truncate with an ellipsis so the rendered text fits inside `max_width`.
pub fn ellipsize(painter: &Painter, text: &str, font: FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    if text_width(painter, text, font.clone()) <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    // Largest prefix whose width + ellipsis fits.
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if text_width(painter, &candidate, font.clone()) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "…".to_string()
    } else {
        let mut out: String = chars[..lo].iter().collect();
        out.push('…');
        out
    }
}

/// Draw wrapped text at the top-left and return its height.
pub fn draw_wrapped(
    painter: &Painter,
    pos: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> f32 {
    let galley = painter.layout(text.to_string(), font, color, max_width);
    let height = galley.size().y;
    painter.galley(pos, galley, color);
    height
}

// ===========================================================================
// 渐变与背景
// ===========================================================================

fn interp_stops(stops: &[Color32], t: f32) -> Color32 {
    if stops.is_empty() {
        return Color32::TRANSPARENT;
    }
    if stops.len() == 1 {
        return stops[0];
    }
    let t = clamp01(t);
    let scaled = t * (stops.len() - 1) as f32;
    let idx = (scaled.floor() as usize).min(stops.len() - 2);
    let local = scaled - idx as f32;
    mix(stops[idx], stops[idx + 1], local)
}

/// Horizontal multi-stop gradient over a sharp rectangle.
pub fn paint_h_stops(painter: &Painter, rect: Rect, stops: &[Color32]) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || stops.is_empty() {
        return;
    }
    if stops.len() == 1 {
        painter.rect_filled(rect, 0.0, stops[0]);
        return;
    }
    const COLS: usize = 24;
    let mut mesh = Mesh::default();
    for i in 0..=COLS {
        let t = i as f32 / COLS as f32;
        let x = lerp(rect.left(), rect.right(), t);
        let color = interp_stops(stops, t);
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
    }
    for i in 0..COLS {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, d, c);
    }
    painter.add(Shape::mesh(mesh));
}

/// Horizontal multi-stop gradient clipped to a rounded rectangle (topbar, cards,
/// sliders, pills). The ends are built from two rounded half-planes and the
/// multistop mesh only spans the straight middle, so corners stay perfectly round.
pub fn paint_rounded_h_stops(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    stops: &[Color32],
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || stops.is_empty() {
        return;
    }
    let r = radius.min(rect.height() * 0.5).min(rect.width() * 0.5);
    if r <= 0.5 {
        paint_h_stops(painter, rect, stops);
        return;
    }
    let first = stops[0];
    let last = *stops.last().unwrap_or(&first);
    let mid = rect.center().x;
    // Base: last color, so the right rounded corner matches the right gradient end.
    painter.rect_filled(rect, cr(r), last);
    // Left half: first color with rounded left corners.
    let left_rect = Rect::from_min_max(rect.min, Pos2::new(mid, rect.bottom()));
    painter.rect_filled(
        left_rect,
        CornerRadius {
            nw: r.round() as u8,
            sw: r.round() as u8,
            ne: 0,
            se: 0,
        },
        first,
    );
    let mesh_rect = Rect::from_min_max(
        Pos2::new(rect.left() + r, rect.top()),
        Pos2::new(rect.right() - r, rect.bottom()),
    );
    if mesh_rect.width() > 0.5 {
        paint_h_stops(painter, mesh_rect, stops);
    }
}

/// Soft, slowly drifting gradient for the right-hand content panel.
/// `rect` should already exclude the rounded bottom-right corner.
pub fn paint_content_background(painter: &Painter, rect: Rect, pal: &Palette, time: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let cols = 18usize;
    let rows = 10usize;
    let mut mesh = Mesh::default();
    let drift_a = Pos2::new(
        0.22 + 0.05 * (time * 0.16).sin(),
        0.26 + 0.04 * (time * 0.12 + 0.7).cos(),
    );
    let drift_b = Pos2::new(
        0.82 + 0.04 * (time * 0.11 + 1.3).cos(),
        0.72 + 0.05 * (time * 0.13).sin(),
    );
    let dark = pal.dark;
    for j in 0..=rows {
        let ty = j as f32 / rows as f32;
        for i in 0..=cols {
            let tx = i as f32 / cols as f32;
            let mut c = mix(pal.bg_left, pal.bg_right, smoothstep(tx));
            // Fade all atmospheric effects at the edges so the mesh joins the
            // solid corner/base fill seamlessly.
            let edge_x = smoothstep(tx / 0.12) * smoothstep((1.0 - tx) / 0.12);
            let edge_y = smoothstep(ty / 0.10) * smoothstep((1.0 - ty) / 0.12);
            let ambient = edge_x * edge_y;
            // Gentle vertical light falloff, PCL-like sky feeling.
            if dark {
                c = mix(c, Color32::from_rgb(0, 0, 0), ty * 0.16 * ambient);
            } else {
                c = mix(c, Color32::WHITE, ((1.0 - ty) * 0.055 + 0.012) * ambient);
            }
            let d1 = ((tx - drift_a.x).powi(2) + ((ty - drift_a.y) * 0.8).powi(2)).sqrt();
            let g1 = (-(d1 * d1) / 0.075).exp() * ambient;
            if dark {
                c = mix(c, pal.accent, g1 * 0.16);
            } else {
                c = mix(c, pal.accent, g1 * 0.055);
            }
            let d2 = ((tx - drift_b.x).powi(2) + ((ty - drift_b.y) * 0.75).powi(2)).sqrt();
            let g2 = (-(d2 * d2) / 0.10).exp() * ambient;
            if dark {
                c = mix(c, pal.accent, g2 * 0.09);
            } else {
                c = mix(c, Color32::WHITE, g2 * 0.18);
            }
            // Settle into the base color near the bottom edge.
            let bottom = ty.powi(3) * 0.18 * edge_x;
            c = mix(c, pal.bg_base, bottom);
            let pos = Pos2::new(
                lerp(rect.left(), rect.right(), tx),
                lerp(rect.top(), rect.bottom(), ty),
            );
            mesh.colored_vertex(pos, c);
        }
    }
    let stride = (cols + 1) as u32;
    for j in 0..rows as u32 {
        for i in 0..cols as u32 {
            let a = j * stride + i;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }
    painter.add(Shape::mesh(mesh));
}

// ===========================================================================
// 阴影与卡片
// ===========================================================================

pub fn paint_soft_shadow(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
    offset_y: f32,
    blur: f32,
) {
    if color.a() == 0 {
        return;
    }
    let shadow = eframe::egui::epaint::Shadow {
        offset: [0, offset_y.round().clamp(-127.0, 127.0) as i8],
        blur: blur.round().clamp(0.0, 255.0) as u8,
        spread: 0,
        color,
    };
    painter.add(shadow.as_shape(rect, cr(radius)));
}

#[allow(clippy::too_many_arguments)]
pub fn paint_surface(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    fill: Color32,
    border: Color32,
    shadow: Color32,
    shadow_offset_y: f32,
    shadow_blur: f32,
    border_width: f32,
) {
    if shadow.a() > 0 {
        paint_soft_shadow(painter, rect, radius, shadow, shadow_offset_y, shadow_blur);
    }
    painter.rect_filled(rect, cr(radius), fill);
    if border_width > 0.0 && border.a() > 0 {
        painter.rect_stroke(
            rect,
            cr(radius),
            Stroke::new(border_width, border),
            StrokeKind::Inside,
        );
    }
}

// ===========================================================================
// 胶囊与键帽
// ===========================================================================

#[allow(clippy::too_many_arguments)]
pub fn paint_pill(
    painter: &Painter,
    rect: Rect,
    fill: Color32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    painter.rect_filled(rect, cr(rect.height() * 0.5), fill);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
}

pub fn paint_keycap(painter: &Painter, rect: Rect, label: &str, pal: &Palette) {
    painter.rect_filled(rect, cr(6.0), pal.card_hover);
    painter.rect_stroke(
        rect,
        cr(6.0),
        Stroke::new(1.0_f32, pal.card_border),
        StrokeKind::Inside,
    );
    // tiny bottom lip to read as a key
    let lip = Rect::from_min_max(
        Pos2::new(rect.left() + 3.0, rect.bottom() - 1.5),
        Pos2::new(rect.right() - 3.0, rect.bottom()),
    );
    painter.rect_filled(lip, cr(1.0), with_alpha(pal.text_muted, 65));
    painter.text(
        rect.center() - Vec2::new(0.0, 0.5),
        Align2::CENTER_CENTER,
        label,
        medium(10.5),
        pal.text_secondary,
    );
}

// ===========================================================================
// 滑块
// ===========================================================================

pub enum SliderTrack<'a> {
    Solid(Color32),
    Gradient(&'a [Color32]),
}

/// Custom horizontal slider. Returns `Some(new_value)` while the user is
/// pressing/dragging the track, otherwise `None`.
#[allow(clippy::too_many_arguments)]
pub fn drag_slider(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    value: f32,
    min: f32,
    max: f32,
    track: SliderTrack<'_>,
    fill: Option<Color32>,
    thumb_fill: Color32,
    thumb_stroke: Color32,
    ring_color: Color32,
    enabled: bool,
) -> Option<f32> {
    let hit = rect.expand2(Vec2::new(4.0, 7.0));
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let resp = ui
        .interact(hit, id, sense)
        .on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), resp.hovered() && enabled, 0.12);

    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.center().y - 4.0),
        Pos2::new(rect.right() - 10.0, rect.center().y + 4.0),
    );
    let span = (max - min).max(f32::EPSILON);
    let mut changed = None;
    if enabled && resp.is_pointer_button_down_on() {
        if let Some(pointer) = resp.interact_pointer_pos() {
            let nt = clamp01((pointer.x - inner.left()) / inner.width().max(1.0));
            changed = Some(min + nt * span);
        }
    }
    let shown_value = changed.unwrap_or(value);
    let shown_t = clamp01((shown_value - min) / span);
    let shown_knob = Pos2::new(lerp(inner.left(), inner.right(), shown_t), rect.center().y);

    match track {
        SliderTrack::Solid(base) => {
            painter_track_fill(ui.painter(), inner, base);
            if let Some(fill_color) = fill {
                let w = (shown_knob.x - inner.left()).max(0.0);
                if w > 0.5 {
                    let fill_rect = Rect::from_min_max(
                        inner.min,
                        Pos2::new(inner.left() + w, inner.bottom()),
                    );
                    ui.painter().rect_filled(fill_rect, cr(4.0), fill_color);
                }
            }
        }
        SliderTrack::Gradient(stops) => {
            paint_rounded_h_stops(ui.painter(), inner, 4.0, stops);
        }
    }

    // Thumb shadow + halo
    ui.painter().circle_filled(
        shown_knob + Vec2::new(0.0, 1.5),
        8.5 + hover,
        with_alpha(Color32::from_rgb(10, 25, 50), (38.0 + 22.0 * hover) as u8),
    );
    if hover > 0.01 {
        ui.painter().circle_stroke(
            shown_knob,
            12.5,
            Stroke::new(2.0_f32, fade(ring_color, 0.28 * hover)),
        );
    }
    ui.painter().circle_filled(shown_knob, 8.0, thumb_fill);
    ui.painter()
        .circle_stroke(shown_knob, 8.0, Stroke::new(2.4_f32, thumb_stroke));
    ui.painter().circle_filled(
        shown_knob,
        3.0,
        mix(thumb_stroke, Color32::WHITE, 0.42),
    );
    changed
}

fn painter_track_fill(painter: &Painter, inner: Rect, color: Color32) {
    painter.rect_filled(inner, cr(4.0), color);
}
