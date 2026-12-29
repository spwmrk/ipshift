//! Reusable custom widgets for IPShift.

use changeip::storage::HistoryRow;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Margin, Mesh, Order, Pos2, Rect, Response,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::icons;
use super::theme::{BTN_RADIUS, ITEM_RADIUS, Palette, font_bold, font_regular, font_semibold};

/// Paint vertical stage background gradient (`top_tint` top -> `bg_app` at 55% height -> bottom).
pub fn paint_stage_gradient(painter: &egui::Painter, rect: Rect, p: Palette, top_tint: Color32) {
    let top = top_tint;
    let bottom = p.bg_app;
    if top == bottom {
        painter.rect_filled(rect, 0.0, bottom);
        return;
    }
    let mid_y = rect.top() + rect.height() * 0.55;
    let mut mesh = Mesh::default();
    let v = |pos: Pos2, color: Color32| egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color };
    let tl = mesh.vertices.len() as u32;
    mesh.vertices.push(v(rect.left_top(), top));
    mesh.vertices.push(v(rect.right_top(), top));
    mesh.vertices.push(v(pos2(rect.left(), mid_y), bottom));
    mesh.vertices.push(v(pos2(rect.right(), mid_y), bottom));
    mesh.vertices.push(v(rect.left_bottom(), bottom));
    mesh.vertices.push(v(rect.right_bottom(), bottom));
    mesh.indices.extend_from_slice(&[
        tl,
        tl + 1,
        tl + 2,
        tl + 1,
        tl + 3,
        tl + 2,
        tl + 2,
        tl + 3,
        tl + 4,
        tl + 3,
        tl + 5,
        tl + 4,
    ]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Circular 36×36 icon button (header settings, theme, copy, refresh) with smooth hover fade.
pub fn icon_button(
    ui: &mut Ui,
    size: f32,
    p: Palette,
    tooltip: &str,
    paint_icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered() || resp.has_focus();
    let hover_t = ui.ctx().animate_bool_responsive(resp.id.with("hover_bg"), hovered);
    if hover_t > 0.01 {
        let alpha = (p.bg_subtle.a() as f32 * hover_t).round() as u8;
        ui.painter().circle_filled(rect.center(), size * 0.5, Palette::with_alpha(p.bg_subtle, alpha));
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(rect.center(), size * 0.5 - 1.0, Stroke::new(1.5, p.accent));
    }
    paint_icon(ui.painter(), rect.center(), p.text_primary);
    if tooltip.is_empty() { resp } else { resp.on_hover_text(tooltip) }
}

/// 28×28 modal close `X` button.
pub fn close_button(ui: &mut Ui, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let color = if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, p.bg_subtle);
        p.text_primary
    } else {
        p.text_muted
    };
    icons::close_x(ui.painter(), rect.center(), 16.0, color);
    resp
}

/// Text link button (`ดูทั้งหมด`, `ล้างประวัติ`, `ดาวน์โหลด`).
pub fn link_button(ui: &mut Ui, label: &str, color: Color32, hover_color: Color32, size: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(size), color);
    let desired = galley.size() + vec2(4.0, 4.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let draw_color = if resp.hovered() { hover_color } else { color };
    let text_pos = pos2(rect.left() + 2.0, rect.center().y - galley.size().y * 0.5);
    let text_rect = Rect::from_min_size(text_pos, galley.size());
    ui.painter().galley(text_pos, galley, draw_color);
    if resp.hovered() {
        ui.painter().line_segment(
            [pos2(text_rect.left(), text_rect.bottom() - 1.0), pos2(text_rect.right(), text_rect.bottom() - 1.0)],
            Stroke::new(1.0, draw_color),
        );
    }
    resp
}

/// Inline status pill (`● เราเตอร์พร้อมใช้` / `● ยืนยันรหัสเราเตอร์`) with colored dot.
pub fn status_pill(ui: &mut Ui, label: &str, fg: Color32, bg: Color32, enabled: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(11.0), fg);
    let pad_x = 9.0;
    let dot_space = 10.0;
    let desired = vec2(galley.size().x + pad_x * 2.0 + dot_space, 22.0);
    let (rect, resp) = ui.allocate_exact_size(desired, if enabled { Sense::click() } else { Sense::hover() });
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
    let hover_t =
        if enabled { ui.ctx().animate_bool_responsive(resp.id.with("pill_hov"), resp.hovered()) } else { 0.0 };
    let fill = if hover_t > 0.01 { lerp_color(bg, Palette::with_alpha(fg, 44), hover_t) } else { bg };
    ui.painter().rect_filled(rect, CornerRadius::same(11), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, Palette::with_alpha(fg, if hover_t > 0.01 { 120 } else { 62 })),
        StrokeKind::Inside,
    );
    ui.painter().circle_filled(pos2(rect.left() + pad_x + 3.0, rect.center().y), 3.0, fg);
    ui.painter().galley(pos2(rect.left() + pad_x + dot_space, rect.center().y - galley.size().y * 0.5), galley, fg);
    resp
}

/// Outlined pill button with trailing external-link arrow (`ดาวน์โหลด ↗`).
pub fn external_pill_button(ui: &mut Ui, label: &str, p: Palette) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_semibold(11.5), p.accent);
    let pad_x = 11.0;
    let arrow_space = 14.0;
    let desired = vec2(galley.size().x + pad_x * 2.0 + arrow_space, 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hover_t = ui.ctx().animate_bool_responsive(resp.id.with("ext_hov"), resp.hovered());
    let hover_fill = lerp_color(p.bg_card, p.accent, 0.10);
    let fill = lerp_color(p.bg_card, hover_fill, hover_t);
    let border = lerp_color(p.border, p.accent, hover_t);
    ui.painter().rect_filled(rect, CornerRadius::same(13), fill);
    ui.painter().rect_stroke(rect, CornerRadius::same(13), Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().galley(pos2(rect.left() + pad_x, rect.center().y - galley.size().y * 0.5), galley, p.accent);
    icons::external_arrow(ui.painter(), pos2(rect.right() - pad_x - 4.0, rect.center().y), 10.0, p.accent);
    resp
}

/// Animated emerald pill toggle switch (`38×22`, `16px` knob).
pub fn toggle_switch(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, on: bool, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool_responsive(Id::unique(id), on);
    let bg = lerp_color(p.switch_off, p.accent_bright, t);
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(13),
            Stroke::new(1.5, p.accent),
            StrokeKind::Outside,
        );
    }
    let knob_x = rect.left() + 3.0 + 16.0 * t + 8.0;
    let knob_center = pos2(knob_x, rect.center().y);
    ui.painter().circle_filled(knob_center + vec2(0.0, 1.0), 8.0, Color32::from_rgba_unmultiplied(0, 0, 0, 36));
    ui.painter().circle_filled(knob_center, 8.0, Color32::WHITE);
    resp
}

/// Pill mode selector button (`WARP`, `DNS`, `WARP+DoH`, `Proxy`).
pub fn mode_pill(ui: &mut Ui, label: &str, active: bool, width: f32, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let (fill, border, text_color) = if active {
        (p.accent, p.accent, p.bg_card)
    } else if resp.hovered() {
        (p.bg_subtle, p.accent, p.text_primary)
    } else {
        (p.bg_subtle, p.border, p.text_muted)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    ui.painter().rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font_bold(10.5), text_color);
    resp
}

/// Rounded primary emerald button (`#059669`, white text).
pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool, p: Palette) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(12.0), Color32::WHITE);
    let size = vec2((galley.size().x + 36.0).max(76.0), 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let resp =
        if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp.on_hover_cursor(CursorIcon::Wait) };
    let alpha = if enabled { 255 } else { 153 };
    let fill = if enabled && resp.hovered() { p.primary_btn_hover } else { p.primary_btn };
    ui.painter().rect_filled(rect, BTN_RADIUS, Palette::with_alpha(fill, alpha));
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), BTN_RADIUS, Stroke::new(1.5, p.accent), StrokeKind::Outside);
    }
    ui.painter().galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        Palette::with_alpha(Color32::WHITE, alpha),
    );
    resp
}

/// Subtle secondary button (`สแกน UPnP`, `บัญชีเราเตอร์`, `ล้างประวัติ`).
pub fn subtle_button(ui: &mut Ui, label: &str, text_color: Color32, p: Palette) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(12.0), text_color);
    let size = vec2((galley.size().x + 28.0).max(70.0), 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let fill = if resp.hovered() { Palette::with_alpha(p.bg_subtle, 215) } else { p.bg_subtle };
    ui.painter().rect_filled(rect, BTN_RADIUS, fill);
    ui.painter().rect_stroke(rect, BTN_RADIUS, Stroke::new(1.0, p.border), StrokeKind::Inside);
    ui.painter().galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    resp
}

/// Outlined button (`รีเฟรชรูป`, `กดปุ่มใหม่`).
pub fn outline_button(ui: &mut Ui, label: &str, active: bool, p: Palette) -> Response {
    let text_color = if active { p.accent } else { p.text_primary };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(12.0), text_color);
    let size = vec2((galley.size().x + 24.0).max(72.0), 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let fill = if resp.hovered() || active { p.bg_subtle } else { p.bg_card };
    let stroke = if active { Stroke::new(1.5, p.accent_bright) } else { Stroke::new(1.0, p.border) };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter().rect_stroke(rect, CornerRadius::same(10), stroke, StrokeKind::Inside);
    ui.painter().galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    resp
}

/// Full-width primary action button inside the Unified Signal Panel (`height: 46px`).
/// Switches smoothly from solid emerald action to an amber progress strip with sliding indicator while busy.
pub fn unified_action_button(
    ui: &mut Ui,
    width: f32,
    busy: bool,
    label: &str,
    elapsed_sec: f32,
    p: Palette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 46.0), if busy { Sense::hover() } else { Sense::click() });
    let resp =
        if busy { resp.on_hover_cursor(CursorIcon::Wait) } else { resp.on_hover_cursor(CursorIcon::PointingHand) };
    let radius = CornerRadius::same(11);
    let painter = ui.painter();

    if busy {
        let time = ui.ctx().input(|i| i.time) as f32;
        let bg = lerp_color(p.bg_card, p.amber, if p.mode == super::theme::ThemeMode::Light { 0.11 } else { 0.16 });
        let border = Palette::with_alpha(p.amber, 110);
        painter.rect_filled(rect, radius, bg);
        painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);

        let text = format!("{label} · {elapsed_sec:.1}s");
        painter.text(rect.center() + vec2(0.0, -3.0), Align2::CENTER_CENTER, text, font_bold(13.0), p.amber_text);

        let track_h = 3.0;
        let track_rect = Rect::from_min_max(
            pos2(rect.left() + 14.0, rect.bottom() - 9.0),
            pos2(rect.right() - 14.0, rect.bottom() - 9.0 + track_h),
        );
        painter.rect_filled(track_rect, CornerRadius::same(2), Palette::with_alpha(p.amber, 42));
        let seg_w = track_rect.width() * 0.30;
        let travel = track_rect.width() - seg_w;
        let t = (time * 1.45).sin() * 0.5 + 0.5;
        let x0 = track_rect.left() + travel * t;
        let bar_rect = Rect::from_min_max(pos2(x0, track_rect.top()), pos2(x0 + seg_w, track_rect.bottom()));
        painter.rect_filled(bar_rect, CornerRadius::same(2), p.amber);
        return resp;
    }

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_t = ui.ctx().animate_bool_responsive(Id::unique("unified_btn_hov"), hovered);
    let press_t = ui.ctx().animate_bool_responsive(Id::unique("unified_btn_press"), pressed);
    let draw_rect = rect.translate(vec2(0.0, press_t));
    let fill = lerp_color(p.primary_btn, p.primary_btn_hover, hover_t);
    painter.rect_filled(draw_rect, radius, fill);
    if resp.has_focus() {
        painter.rect_stroke(
            draw_rect.expand(2.0),
            CornerRadius::same(13),
            Stroke::new(1.5, p.accent),
            StrokeKind::Outside,
        );
    }

    let galley = painter.layout_no_wrap(label.to_owned(), font_bold(14.0), Color32::WHITE);
    let icon_size = 16.0;
    let gap = 8.0;
    let total_w = icon_size + gap + galley.size().x;
    let start_x = draw_rect.center().x - total_w * 0.5;
    let icon_center = pos2(start_x + icon_size * 0.5, draw_rect.center().y);
    icons::refresh(painter, icon_center, icon_size, Color32::WHITE, 0.0);
    painter.galley(
        pos2(start_x + icon_size + gap, draw_rect.center().y - galley.size().y * 0.5),
        galley,
        Color32::WHITE,
    );
    resp
}

/// Deterministic staggered rolling IPv4 placeholder matching the current IP's octet widths (zero horizontal jitter).
pub fn rolling_ip_placeholder(ip_hint: &str, time: f32) -> String {
    let mut widths = [3_usize, 2, 2, 3];
    let parts: Vec<&str> = ip_hint.split('.').collect();
    if parts.len() == 4 && parts.iter().all(|s| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())) {
        for (slot, part) in widths.iter_mut().zip(parts) {
            *slot = part.len();
        }
    }
    let rates = [0.16_f32, 0.11, 0.075, 0.055];
    let mut out = String::with_capacity(15);
    for (idx, (&w, &step)) in widths.iter().zip(&rates).enumerate() {
        if idx > 0 {
            out.push('.');
        }
        let tick = (time / step) as u64;
        let mut h =
            tick.wrapping_add((idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 30;
        let val = match w {
            3 => 100 + (h % 155),
            2 => 10 + (h % 90),
            _ => 1 + (h % 9),
        };
        use std::fmt::Write;
        let _ = write!(out, "{val}");
    }
    out
}

/// Centered confirmation dialog (replaces blocking JS `confirm()`).
pub fn confirm_dialog(
    ctx: &egui::Context,
    title: &str,
    body: &str,
    cancel_label: &str,
    confirm_label: &str,
    p: Palette,
) -> Option<bool> {
    let screen = ctx.content_rect();
    let mut choice = None;

    egui::Area::new(Id::unique("confirm_backdrop")).order(Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
        let resp = ui.allocate_response(screen.size(), Sense::click());
        ui.painter().rect_filled(screen, 0.0, p.backdrop);
        if resp.clicked() {
            choice = Some(false);
        }
    });

    let dialog_w = (screen.width() - 48.0).min(320.0);
    egui::Area::new(Id::unique("confirm_dialog")).order(Order::Tooltip).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(
        ctx,
        |ui| {
            ui.set_width(dialog_w);
            Frame::new()
                .fill(p.bg_card)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(18))
                .shadow(p.shadow_sheet)
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(dialog_w - 36.0);
                    ui.label(egui::RichText::new(title).font(font_bold(15.0)).color(p.text_primary));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(body).font(font_regular(12.5)).color(p.text_secondary));
                    ui.add_space(16.0);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let danger_btn = subtle_button(ui, confirm_label, p.danger, p);
                        if danger_btn.clicked() {
                            choice = Some(true);
                        }
                        ui.add_space(6.0);
                        if outline_button(ui, cancel_label, false, p).clicked() {
                            choice = Some(false);
                        }
                    });
                });
        },
    );
    choice
}

/// Configuration options for [`styled_text_input`].
pub struct TextInputOpts<'a> {
    pub hint: &'a str,
    pub password: bool,
    pub width: f32,
    pub subtle: bool,
    pub mono: bool,
    pub read_only: bool,
}

/// Centered modal dialog card with dimmed backdrop and subtle fade/scale animation.
/// Returns `true` if the user clicked the dimmed backdrop outside the dialog.
pub fn centered_dialog(
    ctx: &egui::Context,
    id: &str,
    anim_t: f32,
    p: Palette,
    content: impl FnOnce(&mut Ui, f32),
) -> bool {
    let screen = ctx.content_rect();
    let eased = 1.0 - (1.0 - anim_t.clamp(0.0, 1.0)).powi(3);
    let mut backdrop_clicked = false;

    let backdrop_alpha = (p.backdrop.a() as f32 * eased).round() as u8;
    let backdrop_color = Palette::with_alpha(p.backdrop, backdrop_alpha);
    egui::Area::new(Id::unique(("dialog_backdrop", id))).order(Order::Foreground).fixed_pos(screen.min).show(
        ctx,
        |ui| {
            let resp = ui.allocate_response(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, backdrop_color);
            if resp.clicked() {
                backdrop_clicked = true;
            }
        },
    );

    let dialog_w = (screen.width() - 32.0).clamp(280.0, 348.0);
    let offset_y = (1.0 - eased) * 14.0;
    let inner = egui::Area::new(Id::unique(("dialog_card", id)))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
        .show(ctx, |ui| {
            ui.set_width(dialog_w);
            Frame::new()
                .fill(p.bg_card)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(16))
                .shadow(p.shadow_sheet)
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    let inner_w = (dialog_w - 32.0).max(200.0);
                    ui.set_width(inner_w);
                    content(ui, inner_w);
                });
        });

    let pointer_outside = ctx.input(|i| i.pointer.latest_pos()).is_none_or(|pos| !inner.response.rect.contains(pos));
    backdrop_clicked && pointer_outside
}

/// Styled single-line text input at a crisp 32px height with exact outer width alignment.
pub fn styled_text_input(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &mut String,
    opts: TextInputOpts<'_>,
    p: Palette,
) -> Response {
    let widget_id = Id::unique(id);
    let was_focused = ui.memory(|m| m.has_focus(widget_id));
    let frame = super::theme::input_frame(p, was_focused, opts.subtle);
    let inner_w = (opts.width - 22.0).max(40.0);
    let mut output_resp = None;
    ui.scope_builder(UiBuilder::new(), |ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        frame.show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_min_height(18.0);
            let font = if opts.mono { font_semibold(12.5) } else { font_regular(12.5) };
            let edit = egui::TextEdit::singleline(text)
                .id(widget_id)
                .font(font)
                .text_color(p.text_primary)
                .hint_text(egui::RichText::new(opts.hint).color(p.text_muted))
                .password(opts.password)
                .interactive(!opts.read_only)
                .frame(Frame::NONE)
                .desired_width(inner_w)
                .min_size(vec2(inner_w, 18.0));
            output_resp = Some(ui.add(edit));
        });
    });
    output_resp.expect("text edit always renders")
}

/// Horizontal 1px hairline separator spanning `width`.
pub fn separator(ui: &mut Ui, width: f32, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().line_segment([rect.left_center(), rect.right_center()], Stroke::new(1.0, p.border));
}

/// Clickable history row shared by the home card and history view.
pub fn history_row(ui: &mut Ui, row: &HistoryRow, width: f32, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hover_t = ui.ctx().animate_bool_responsive(resp.id.with("row_hover"), resp.hovered());
    ui.painter().rect_filled(rect, ITEM_RADIUS, p.bg_subtle);
    if hover_t > 0.01 {
        let a = (255.0 * hover_t).round() as u8;
        ui.painter().rect_stroke(
            rect,
            ITEM_RADIUS,
            Stroke::new(1.0, Palette::with_alpha(p.accent, a)),
            StrokeKind::Inside,
        );
    }

    let ip_g = ui.painter().layout_no_wrap(row.ip.clone(), font_bold(13.0), p.text_primary);
    let ip_w = ip_g.size().x;
    ui.painter().galley(pos2(rect.left() + 11.0, rect.center().y - ip_g.size().y * 0.5), ip_g, p.text_primary);

    if !row.previous_ip.is_empty() && row.previous_ip == row.ip {
        let same_g = ui.painter().layout_no_wrap("=".to_owned(), font_bold(10.0), p.amber_text);
        let b_rect =
            Rect::from_min_size(pos2(rect.left() + 11.0 + ip_w + 6.0, rect.center().y - 8.0), vec2(16.0, 16.0));
        ui.painter().rect_filled(b_rect, CornerRadius::same(8), Palette::with_alpha(p.amber, 30));
        ui.painter().galley(
            pos2(b_rect.center().x - same_g.size().x * 0.5, b_rect.center().y - same_g.size().y * 0.5),
            same_g,
            p.amber_text,
        );
    }

    let time_short = row.created_at.get(5..16).unwrap_or(&row.created_at);
    let tail_g = ui.painter().layout_no_wrap(time_short.to_owned(), font_semibold(11.0), p.text_muted);
    let dur_g = ui.painter().layout_no_wrap(format!("{:.1}s", row.duration_sec), font_bold(11.0), p.accent);
    let right_x = rect.right() - 10.0;
    let tail_x = right_x - tail_g.size().x;
    ui.painter().galley(pos2(tail_x, rect.center().y - tail_g.size().y * 0.5), tail_g, p.text_muted);

    let pill_w = dur_g.size().x + 12.0;
    let pill_rect = Rect::from_min_size(pos2(tail_x - 8.0 - pill_w, rect.center().y - 9.5), vec2(pill_w, 19.0));
    ui.painter().rect_filled(pill_rect, CornerRadius::same(9), Palette::with_alpha(p.accent, 22));
    ui.painter().galley(
        pos2(pill_rect.center().x - dur_g.size().x * 0.5, pill_rect.center().y - dur_g.size().y * 0.5),
        dur_g,
        p.accent,
    );

    if !row.previous_ip.is_empty() && row.previous_ip != row.ip {
        resp.on_hover_text(format!("{} → {}", row.previous_ip, row.ip))
    } else {
        resp
    }
}

/// Linear interpolation in sRGB/unmultiplied RGBA.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}
