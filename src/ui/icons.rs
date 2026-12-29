//! Crisp vector icons painted directly with `egui::Painter` with rounded caps and exact Lucide geometry.

use std::f32::consts::{PI, TAU};

use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, epaint::PathShape, pos2, vec2};

fn round_line(painter: &Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let r = stroke.width * 0.5;
    painter.line_segment([a, b], stroke);
    painter.circle_filled(a, r, stroke.color);
    painter.circle_filled(b, r, stroke.color);
}

fn round_polyline(painter: &Painter, pts: Vec<Pos2>, stroke: Stroke, cap_ends: bool) {
    let r = stroke.width * 0.5;
    if cap_ends && let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
        painter.circle_filled(first, r, stroke.color);
        painter.circle_filled(last, r, stroke.color);
    }
    for &p in pts.iter().skip(1).take(pts.len().saturating_sub(2)) {
        painter.circle_filled(p, r, stroke.color);
    }
    painter.add(PathShape::line(pts, stroke));
}

/// 3-bar menu icon (`20x20` box equivalent).
pub fn hamburger(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(2.0 * s, color);
    for dy in [-5.5, 0.0, 5.5] {
        let y = center.y + dy * s;
        round_line(painter, pos2(center.x - 8.0 * s, y), pos2(center.x + 8.0 * s, y), stroke);
    }
}

/// Smooth Lucide-style crescent moon icon computed from exact circle-circle intersection.
pub fn moon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.85 * s, color);

    // Outer circle centered at `center`, cutout circle shifted up-right so arcs meet cleanly.
    let r = 8.4 * s;
    let c2 = center + vec2(4.6 * s, -4.6 * s);
    let r2 = 6.9 * s;
    let d_vec = c2 - center;
    let d = d_vec.length();
    let cos_a = ((r * r + d * d - r2 * r2) / (2.0 * r * d)).clamp(-1.0, 1.0);
    let alpha = cos_a.acos();
    let base_angle = d_vec.y.atan2(d_vec.x);

    // Outer arc sweeps the long way around (away from cutout).
    let o_start = base_angle + alpha;
    let o_end = base_angle + TAU - alpha;
    let outer_steps = 40;
    let mut pts = Vec::with_capacity(outer_steps + 28);
    for i in 0..=outer_steps {
        let a = o_start + (o_end - o_start) * (i as f32 / outer_steps as f32);
        pts.push(center + vec2(a.cos() * r, a.sin() * r));
    }

    // Inner arc goes from outer end back to outer start along the cutout circle.
    let p_end = pts[pts.len() - 1];
    let p_start = pts[0];
    let i_start = (p_end.y - c2.y).atan2(p_end.x - c2.x);
    let i_end = i_start + ((p_start.y - c2.y).atan2(p_start.x - c2.x) - i_start + PI).rem_euclid(TAU) - PI;
    let inner_steps = 24;
    for i in 1..inner_steps {
        let a = i_start + (i_end - i_start) * (i as f32 / inner_steps as f32);
        pts.push(c2 + vec2(a.cos() * r2, a.sin() * r2));
    }

    painter.add(PathShape::closed_line(pts, stroke));
}

/// Sun icon for Dark mode button.
pub fn sun(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.85 * s, color);
    painter.circle_stroke(center, 4.1 * s, stroke);
    for i in 0..8 {
        let a = i as f32 * (TAU / 8.0);
        let dir = vec2(a.cos(), a.sin());
        round_line(painter, center + dir * (7.3 * s), center + dir * (9.5 * s), stroke);
    }
}

/// Overlapping squares copy icon with crisp corners.
pub fn copy(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.9 * s, color);
    let front =
        Rect::from_min_max(pos2(center.x - 4.0 * s, center.y - 4.0 * s), pos2(center.x + 8.5 * s, center.y + 8.5 * s));
    painter.rect_stroke(front, 2.5 * s, stroke, StrokeKind::Middle);

    let back = vec![
        pos2(center.x - 4.0 * s, center.y + 4.5 * s),
        pos2(center.x - 7.0 * s, center.y + 4.5 * s),
        pos2(center.x - 8.5 * s, center.y + 3.0 * s),
        pos2(center.x - 8.5 * s, center.y - 7.0 * s),
        pos2(center.x - 7.0 * s, center.y - 8.5 * s),
        pos2(center.x + 3.0 * s, center.y - 8.5 * s),
        pos2(center.x + 4.5 * s, center.y - 7.0 * s),
        pos2(center.x + 4.5 * s, center.y - 4.0 * s),
    ];
    round_polyline(painter, back, stroke, true);
}

/// Emerald checkmark icon after copying.
pub fn check(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(2.5 * s, color);
    let pts = vec![
        pos2(center.x - 7.5 * s, center.y + 0.5 * s),
        pos2(center.x - 2.0 * s, center.y + 6.0 * s),
        pos2(center.x + 8.0 * s, center.y - 5.5 * s),
    ];
    round_polyline(painter, pts, stroke, true);
}

/// Circular refresh arrow (Lucide `rotate-cw` style) with tangent arrowhead and optional rotation.
pub fn refresh(painter: &Painter, center: Pos2, size: f32, color: Color32, angle: f32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.95 * s, color);
    let (sin_a, cos_a) = angle.sin_cos();
    let rot = |v: Vec2| -> Pos2 { pos2(center.x + v.x * cos_a - v.y * sin_a, center.y + v.x * sin_a + v.y * cos_a) };

    let r = 8.4 * s;
    let start = 0.08 * PI;
    let end = 1.72 * PI;
    let steps = 40;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + (end - start) * (i as f32 / steps as f32);
            rot(vec2(a.cos() * r, a.sin() * r))
        })
        .collect();
    let cap = stroke.width * 0.5;
    if let Some(&first) = pts.first() {
        painter.circle_filled(first, cap, color);
    }
    if let Some(&last) = pts.last() {
        painter.circle_filled(last, cap, color);
    }
    painter.add(PathShape::line(pts, stroke));

    // Crisp V-shaped arrowhead anchored at the arc end, pointing along the clockwise tangent.
    let tip = vec2(end.cos() * r, end.sin() * r);
    let tangent = vec2(-end.sin(), end.cos());
    let radial = vec2(end.cos(), end.sin());
    let head_len = 5.4 * s;
    let back_left = tip - tangent * (head_len * 0.85) + radial * (head_len * 0.58);
    let back_right = tip - tangent * (head_len * 0.85) - radial * (head_len * 0.58);
    round_line(painter, rot(tip), rot(back_left), stroke);
    round_line(painter, rot(tip), rot(back_right), stroke);
}

/// Left arrow (`←`) back icon for desktop sub-pages (Settings, History).
pub fn arrow_left(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(2.0 * s, color);
    round_line(painter, pos2(center.x + 7.5 * s, center.y), pos2(center.x - 6.5 * s, center.y), stroke);
    let head = vec![
        pos2(center.x - 0.5 * s, center.y - 6.5 * s),
        pos2(center.x - 7.0 * s, center.y),
        pos2(center.x - 0.5 * s, center.y + 6.5 * s),
    ];
    round_polyline(painter, head, stroke, true);
}

/// Small clock icon for empty history state.
pub fn clock(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.85 * s, color);
    painter.circle_stroke(center, 9.0 * s, stroke);
    round_line(painter, center, pos2(center.x, center.y - 4.8 * s), stroke);
    round_line(painter, center, pos2(center.x + 3.8 * s, center.y + 2.2 * s), stroke);
}

/// Small up-right external link arrow (`↗`).
pub fn external_arrow(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 14.0;
    let stroke = Stroke::new(1.5 * s, color);
    let a = pos2(center.x - 3.2 * s, center.y + 3.2 * s);
    let b = pos2(center.x + 3.2 * s, center.y - 3.2 * s);
    round_line(painter, a, b, stroke);
    round_line(painter, b, pos2(b.x - 4.2 * s, b.y), stroke);
    round_line(painter, b, pos2(b.x, b.y + 4.2 * s), stroke);
}

/// Close `X` icon.
pub fn close_x(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let d = 6.0 * s;
    let stroke = Stroke::new(2.0 * s, color);
    round_line(painter, pos2(center.x - d, center.y - d), pos2(center.x + d, center.y + d), stroke);
    round_line(painter, pos2(center.x + d, center.y - d), pos2(center.x - d, center.y + d), stroke);
}

/// Small chevron pointing right (closed) or down (open) for collapsible advanced section.
pub fn chevron(painter: &Painter, center: Pos2, size: f32, color: Color32, open: bool) {
    let s = size / 12.0;
    let stroke = Stroke::new(1.65 * s, color);
    let pts = if open {
        vec![
            pos2(center.x - 3.5 * s, center.y - 1.8 * s),
            pos2(center.x, center.y + 2.0 * s),
            pos2(center.x + 3.5 * s, center.y - 1.8 * s),
        ]
    } else {
        vec![
            pos2(center.x - 1.8 * s, center.y - 3.5 * s),
            pos2(center.x + 2.0 * s, center.y),
            pos2(center.x - 1.8 * s, center.y + 3.5 * s),
        ]
    };
    round_polyline(painter, pts, stroke, true);
}
