//! Home screen laid out on a 420×680 grid (`16px` outer gutters, `388px` card column).

use std::f32::consts::TAU;
use std::time::Instant;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, Rect, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use crate::ui::i18n::{self, tr};
use crate::ui::icons;
use crate::ui::state::{Outcome, UiState};
use crate::ui::theme::{
    CARD_RADIUS, Palette, StageTint, ThemeMode, font_bold, font_mono_bold, font_regular, font_semibold,
};
use crate::ui::widgets;

pub enum HomeAction {
    None,
    OpenSettings,
    ToggleTheme,
    ChangeIp,
    CopyIp { ip: String, animate: bool },
    RefreshIp,
    RouterSessionClick,
    DownloadWarp,
    ToggleWarp,
    SetWarpMode(String),
    OpenHistory,
    RequestClearHistory,
}

const WARP_MODES: [(&str, &str); 4] = [("warp", "WARP"), ("doh", "DNS"), ("warp+doh", "WARP+DoH"), ("proxy", "Proxy")];
const GUTTER_X: f32 = 16.0;
const CARD_GAP: f32 = 12.0;
const FOOTER_H: f32 = 34.0;

fn draw_card_box_with_border(painter: &egui::Painter, rect: Rect, p: Palette, border: Color32) {
    let shadow_rect = Rect::from_min_size(rect.min + vec2(0.0, 2.0), rect.size());
    let shadow_alpha = if p.mode == ThemeMode::Light { 13 } else { 70 };
    painter.rect_filled(shadow_rect, CARD_RADIUS, Color32::from_rgba_unmultiplied(15, 23, 42, shadow_alpha));
    painter.rect_filled(rect, CARD_RADIUS, p.bg_card);
    painter.rect_stroke(rect, CARD_RADIUS, Stroke::new(1.0, border), StrokeKind::Inside);
}

fn draw_card_box(painter: &egui::Painter, rect: Rect, p: Palette) {
    draw_card_box_with_border(painter, rect, p, p.border);
}

pub fn render(ui: &mut Ui, state: &UiState, top_tint: Color32, p: Palette) -> HomeAction {
    let mut action = HomeAction::None;
    let lang = state.lang;
    let full = ui.max_rect();

    widgets::paint_stage_gradient(ui.painter(), full, p, top_tint);

    let now = Instant::now();
    let show_check = state.copy_feedback_until.is_some_and(|until| now < until);
    let refresh_angle = state
        .refresh_spin_start
        .map(|start| {
            let t = (start.elapsed().as_secs_f32() / 0.55).clamp(0.0, 1.0);
            (1.0 - (1.0 - t).powi(3)) * TAU
        })
        .unwrap_or(0.0);

    let col_left = full.left() + GUTTER_X;
    let col_right = full.right() - GUTTER_X;
    let col_w = (col_right - col_left).max(260.0);
    let center_x = full.center().x;

    // 1. Top Header (`y: 8..44`, visible icon ink aligned cleanly with the `16px` card grid edges)
    let hdr_rect = Rect::from_min_size(pos2(col_left, full.top() + 8.0), vec2(col_w, 36.0));
    let left_btn = Rect::from_min_size(pos2(hdr_rect.left() - 6.0, hdr_rect.top()), vec2(36.0, 36.0));
    let right_btn = Rect::from_min_size(pos2(hdr_rect.right() - 30.0, hdr_rect.top()), vec2(36.0, 36.0));
    ui.scope_builder(UiBuilder::new().max_rect(left_btn), |ui| {
        if widgets::icon_button(ui, 36.0, p, tr(lang, "tip_settings"), |painter, c, col| {
            icons::hamburger(painter, c, 20.0, col);
        })
        .clicked()
        {
            action = HomeAction::OpenSettings;
        }
    });
    ui.painter().text(hdr_rect.center(), Align2::CENTER_CENTER, "IPShift", font_bold(15.5), p.text_primary);
    ui.scope_builder(UiBuilder::new().max_rect(right_btn), |ui| {
        if widgets::icon_button(ui, 36.0, p, tr(lang, "tip_theme"), |painter, c, col| match state.theme {
            ThemeMode::Light => icons::moon(painter, c, 17.0, col),
            ThemeMode::Dark => icons::sun(painter, c, 17.0, col),
        })
        .clicked()
        {
            action = HomeAction::ToggleTheme;
        }
    });

    // 2. Status Header (Mode chip + Heading + FIXED-height Banner slot — zero shift across login/logout/states)
    let (chip_fg, chip_bg) = match state.stage_tint() {
        StageTint::Busy => (p.amber_text, Palette::with_alpha(p.amber, 26)),
        StageTint::Error => (p.danger, Palette::with_alpha(p.danger, 24)),
        StageTint::Done | StageTint::Idle => (p.accent, Palette::with_alpha(p.accent, 22)),
    };
    let chip_rect = Rect::from_min_size(pos2(col_left, full.top() + 54.0), vec2(col_w, 22.0));
    ui.scope_builder(UiBuilder::new().max_rect(chip_rect), |ui| {
        ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
            widgets::status_pill(ui, i18n::mode_short_label(&state.settings.reconnect_mode), chip_fg, chip_bg, false);
        });
    });

    ui.painter().text(
        pos2(center_x, full.top() + 95.0),
        Align2::CENTER_CENTER,
        tr(lang, state.stage_title_key()),
        font_bold(22.0),
        p.text_primary,
    );

    let banner_rect = Rect::from_min_size(pos2(col_left + 8.0, full.top() + 112.0), vec2(col_w - 16.0, 22.0));
    if !state.banner.text.is_empty() {
        let banner_color = if state.banner.is_error { p.danger } else { p.text_secondary };
        let banner_font = if state.banner.is_error { font_bold(11.5) } else { font_semibold(11.5) };
        ui.scope_builder(UiBuilder::new().max_rect(banner_rect), |ui| {
            ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(&state.banner.text).font(banner_font).color(banner_color))
                        .wrap()
                        .truncate(),
                );
            });
        });
    }

    // 3. Card 1 — Unified Signal Panel (single source of truth for IP + rolling odometer + primary action)
    let footer_top = full.bottom() - FOOTER_H;
    let cards_bottom = footer_top - 12.0;
    let warp_expanded = !state.warp.checking && state.warp.installed;
    let warp_h = if warp_expanded { 84.0 } else { 52.0 };
    let panel_top = full.top() + 144.0;
    let panel_h = 202.0;
    let panel_rect = Rect::from_min_size(pos2(col_left, panel_top), vec2(col_w, panel_h));
    let done = state.outcome == Some(Outcome::Changed) && !state.changing;
    let panel_border = if state.changing {
        widgets::lerp_color(p.border, p.amber, 0.55)
    } else if done {
        widgets::lerp_color(p.border, p.accent, 0.45)
    } else {
        p.border
    };
    draw_card_box_with_border(ui.painter(), panel_rect, p, panel_border);

    let p_inner = panel_rect.shrink2(vec2(18.0, 16.0));
    let row1_rect = Rect::from_min_size(p_inner.min, vec2(p_inner.width(), 22.0));
    let row2_rect = Rect::from_min_size(pos2(p_inner.left(), row1_rect.bottom() + 12.0), vec2(p_inner.width(), 40.0));
    let row3_rect = Rect::from_min_size(pos2(p_inner.left(), row2_rect.bottom() + 4.0), vec2(p_inner.width(), 20.0));
    let divider_y = row3_rect.bottom() + 12.0;
    let btn_rect = Rect::from_min_size(pos2(p_inner.left(), divider_y + 12.0), vec2(p_inner.width(), 46.0));

    // Row 1: label left + router session status pill right
    ui.painter().text(
        pos2(row1_rect.left(), row1_rect.center().y),
        Align2::LEFT_CENTER,
        tr(lang, "current_ip_label"),
        font_semibold(11.5),
        p.text_muted,
    );
    if state.settings.uses_router_session() {
        ui.scope_builder(UiBuilder::new().max_rect(row1_rect), |ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let (sess_label, fg, enabled) = if state.router_auto_login_busy {
                    (tr(lang, "auto_login_busy"), p.amber_text, false)
                } else if state.router.logged_in {
                    (tr(lang, "zte_sess_on"), p.accent, true)
                } else {
                    (tr(lang, "zte_sess_off"), p.amber_text, true)
                };
                if widgets::status_pill(ui, sess_label, fg, Palette::with_alpha(fg, 22), enabled).clicked() {
                    action = HomeAction::RouterSessionClick;
                }
            });
        });
    }

    // Row 2: single IP readout — real selectable IP when idle, rolling odometer in the exact same slot when busy
    let phase_label = match state.change_phase {
        Some(changeip::app::Phase::Terminating) => tr(lang, "hero_reconnecting"),
        Some(changeip::app::Phase::WaitingIp) => tr(lang, "hero_waiting_ip"),
        _ => tr(lang, "hero_connecting"),
    };
    if state.changing {
        let time = ui.ctx().input(|i| i.time) as f32;
        let ip_hint = if state.ip.ok { state.ip.ip.as_str() } else { "" };
        let rolling = widgets::rolling_ip_placeholder(ip_hint, time);
        ui.painter().text(
            pos2(row2_rect.left(), row2_rect.center().y),
            Align2::LEFT_CENTER,
            rolling,
            font_mono_bold(28.0),
            p.amber_text,
        );
        // Live elapsed pill right-aligned in the same vertical center as the IP.
        let elapsed_g = ui.painter().layout_no_wrap(
            format!("{:.1}s", state.elapsed_change_secs()),
            font_mono_bold(12.5),
            p.amber_text,
        );
        let pill_w = elapsed_g.size().x + 18.0;
        let pill_rect =
            Rect::from_min_size(pos2(row2_rect.right() - pill_w, row2_rect.center().y - 12.0), vec2(pill_w, 24.0));
        ui.painter().rect_filled(pill_rect, CornerRadius::same(12), Palette::with_alpha(p.amber, 24));
        ui.painter().galley(
            pos2(pill_rect.center().x - elapsed_g.size().x * 0.5, pill_rect.center().y - elapsed_g.size().y * 0.5),
            elapsed_g,
            p.amber_text,
        );
    } else {
        let ip_text = if !state.ip.loaded {
            "---.---.---.---".to_owned()
        } else if state.ip.ok {
            state.ip.ip.clone()
        } else {
            tr(lang, "offline").to_owned()
        };
        let ip_left_r2 = Rect::from_min_max(row2_rect.min, pos2(row2_rect.right() - 78.0, row2_rect.bottom()));
        let ip_right_r2 = Rect::from_min_max(pos2(row2_rect.right() - 74.0, row2_rect.top()), row2_rect.max);
        ui.scope_builder(UiBuilder::new().max_rect(ip_left_r2), |ui| {
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(ip_text).font(font_bold(30.0)).color(p.text_primary))
                        .selectable(true),
                );
            });
        });
        ui.scope_builder(UiBuilder::new().max_rect(ip_right_r2), |ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                if widgets::icon_button(ui, 32.0, p, tr(lang, "tip_refresh_ip"), |painter, c, col| {
                    icons::refresh(painter, c, 16.5, col, refresh_angle);
                })
                .clicked()
                    && !state.ip_refresh_busy
                {
                    action = HomeAction::RefreshIp;
                }
                if widgets::icon_button(ui, 32.0, p, tr(lang, "tip_copy_ip"), |painter, c, col| {
                    if show_check {
                        icons::check(painter, c, 16.5, p.accent_bright);
                    } else {
                        icons::copy(painter, c, 16.5, col);
                    }
                })
                .clicked()
                    && state.ip.ok
                {
                    action = HomeAction::CopyIp { ip: state.ip.ip.clone(), animate: true };
                }
            });
        });
    }

    // Row 3: Location + latency pill when idle, or phase subtitle when busy
    if state.changing {
        let dot_c = pos2(row3_rect.left() + 3.0, row3_rect.center().y);
        let time = ui.ctx().input(|i| i.time) as f32;
        let pulse = ((time * 5.0).sin() * 0.5 + 0.5) * 115.0;
        ui.painter().circle_filled(dot_c, 3.0, Palette::with_alpha(p.amber, (140.0 + pulse).round() as u8));
        ui.painter().text(
            pos2(row3_rect.left() + 12.0, row3_rect.center().y),
            Align2::LEFT_CENTER,
            phase_label,
            font_semibold(11.5),
            p.amber_text,
        );
    } else {
        let colo = if state.ip.ok && !state.ip.colo_name.is_empty() { state.ip.colo_name.as_str() } else { "--" };
        let colo_g = ui.painter().layout_no_wrap(colo.to_owned(), font_semibold(11.5), p.text_muted);
        let colo_w = colo_g.size().x;
        ui.painter().galley(pos2(row3_rect.left(), row3_rect.center().y - colo_g.size().y * 0.5), colo_g, p.text_muted);
        if state.ip.ok {
            let ms = state.ip.latency_ms;
            let ping_fg = if ms < 60 {
                p.accent
            } else if ms <= 150 {
                p.amber_text
            } else {
                p.danger
            };
            let ping_bg = Palette::with_alpha(ping_fg, 22);
            let badge_g = ui.painter().layout_no_wrap(format!("{ms} ms"), font_bold(10.5), ping_fg);
            let badge_w = badge_g.size().x + 14.0;
            let badge_rect =
                Rect::from_min_size(pos2(row3_rect.left() + colo_w + 8.0, row3_rect.top()), vec2(badge_w, 20.0));
            ui.painter().rect_filled(badge_rect, CornerRadius::same(10), ping_bg);
            ui.painter().galley(
                pos2(badge_rect.center().x - badge_g.size().x * 0.5, badge_rect.center().y - badge_g.size().y * 0.5),
                badge_g,
                ping_fg,
            );
        }
    }

    // Inset hairline divider above primary action button
    ui.painter().line_segment(
        [pos2(p_inner.left(), divider_y), pos2(p_inner.right(), divider_y)],
        Stroke::new(1.0, Palette::with_alpha(p.border, 165)),
    );

    // Row 4: full-width primary action button
    let action_label = if state.changing {
        phase_label
    } else if matches!(state.outcome, Some(Outcome::Changed | Outcome::Same)) {
        tr(lang, "action_change_again")
    } else {
        tr(lang, "action_change_ip")
    };
    ui.scope_builder(UiBuilder::new().max_rect(btn_rect), |ui| {
        if widgets::unified_action_button(
            ui,
            btn_rect.width(),
            state.changing,
            action_label,
            state.elapsed_change_secs(),
            p,
        )
        .clicked()
            && !state.changing
        {
            action = HomeAction::ChangeIp;
        }
    });

    // 4. Card 2 — WARP (`exact col_left..col_right`)
    let warp_top = panel_rect.bottom() + CARD_GAP;
    let warp_rect = Rect::from_min_size(pos2(col_left, warp_top), vec2(col_w, warp_h));
    draw_card_box(ui.painter(), warp_rect, p);
    let warp_inner = warp_rect.shrink2(vec2(14.0, 12.0));
    let w_row = Rect::from_min_size(warp_inner.min, vec2(warp_inner.width(), 28.0));
    let w_right_w = 114.0;
    let w_left = Rect::from_min_max(w_row.min, pos2(w_row.right() - w_right_w, w_row.bottom()));
    let w_right = Rect::from_min_max(pos2(w_row.right() - w_right_w, w_row.top()), w_row.max);

    ui.scope_builder(UiBuilder::new().max_rect(w_left), |ui| {
        ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            ui.label(egui::RichText::new("WARP").font(font_bold(13.0)).color(p.text_primary));
            let sub = if state.warp.checking {
                tr(lang, "warp_checking").to_owned()
            } else if !state.warp.installed {
                tr(lang, "warp_not_found").to_owned()
            } else if state.warp.connected {
                format!("{} ({})", tr(lang, "warp_connected"), state.warp.mode.to_ascii_uppercase())
            } else {
                tr(lang, "warp_disconnected").to_owned()
            };
            ui.label(egui::RichText::new(sub).font(font_semibold(11.5)).color(p.text_muted));
        });
    });

    ui.scope_builder(UiBuilder::new().max_rect(w_right), |ui| {
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            if state.warp.checking {
                return;
            }
            if !state.warp.installed {
                if widgets::external_pill_button(ui, tr(lang, "download_warp"), p).clicked() {
                    action = HomeAction::DownloadWarp;
                }
            } else if widgets::toggle_switch(ui, "warp_toggle", state.warp.connected, p).clicked() && !state.warp_busy {
                action = HomeAction::ToggleWarp;
            }
        });
    });

    if warp_expanded {
        let pills_rect =
            Rect::from_min_size(pos2(warp_inner.left(), w_row.bottom() + 8.0), vec2(warp_inner.width(), 24.0));
        ui.scope_builder(UiBuilder::new().max_rect(pills_rect), |ui| {
            ui.horizontal(|ui| {
                let gap = 6.0;
                let pill_w = (warp_inner.width() - gap * 3.0) / 4.0;
                for (i, (id, label)) in WARP_MODES.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(gap);
                    }
                    if widgets::mode_pill(ui, label, state.warp.mode == *id, pill_w, p).clicked() && !state.warp_busy {
                        action = HomeAction::SetWarpMode((*id).to_owned());
                    }
                }
            });
        });
    }

    // 5. Card 3 — History (`exact col_left..col_right`, dynamically shows 4 rows collapsed / 3 expanded)
    let hist_top = warp_rect.bottom() + CARD_GAP;
    let hist_h = (cards_bottom - hist_top).max(120.0);
    let hist_rect = Rect::from_min_size(pos2(col_left, hist_top), vec2(col_w, hist_h));
    draw_card_box(ui.painter(), hist_rect, p);
    let hist_inner = hist_rect.shrink2(vec2(14.0, 12.0));
    let h_hdr = Rect::from_min_size(hist_inner.min, vec2(hist_inner.width(), 20.0));
    let h_body = Rect::from_min_max(pos2(hist_inner.left(), h_hdr.bottom() + 6.0), hist_inner.max);
    let max_rows = ((h_body.height() + 5.0) / 39.0).floor().max(1.0) as usize;

    ui.scope_builder(UiBuilder::new().max_rect(h_hdr), |ui| {
        ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
            ui.label(egui::RichText::new(tr(lang, "history_title")).font(font_bold(13.0)).color(p.text_primary));
        });
    });
    if !state.history.is_empty() {
        ui.scope_builder(UiBuilder::new().max_rect(h_hdr), |ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if widgets::link_button(ui, tr(lang, "clear_history"), p.text_muted, p.danger, 11.5).clicked() {
                    action = HomeAction::RequestClearHistory;
                }
                if state.history.len() > max_rows {
                    ui.add_space(10.0);
                    let lbl = i18n::view_all_label(lang, state.history.len());
                    if widgets::link_button(ui, &lbl, p.accent, p.accent, 11.5).clicked() {
                        action = HomeAction::OpenHistory;
                    }
                }
            });
        });
    }

    if state.history.is_empty() {
        let cy = h_body.center().y - 3.0;
        let painter = ui.painter();
        let icon_center = pos2(h_body.center().x, cy - 20.0);
        painter.circle_filled(icon_center, 15.0, p.bg_subtle);
        icons::clock(painter, icon_center, 18.0, p.text_muted);
        painter.text(
            pos2(h_body.center().x, cy + 7.0),
            Align2::CENTER_CENTER,
            tr(lang, "history_empty"),
            font_semibold(12.0),
            p.text_secondary,
        );
        painter.text(
            pos2(h_body.center().x, cy + 23.0),
            Align2::CENTER_CENTER,
            tr(lang, "history_empty_hint"),
            font_regular(11.0),
            p.text_muted,
        );
    } else {
        ui.scope_builder(UiBuilder::new().max_rect(h_body), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 5.0);
            for row in state.history.iter().take(max_rows) {
                if widgets::history_row(ui, row, h_body.width(), p).clicked() {
                    action = HomeAction::CopyIp { ip: row.ip.clone(), animate: false };
                }
            }
        });
    }

    // 7. Seamless bottom status footer (matches `16px` card grid, inset hairline divider, zero boxy band)
    let foot_rect = Rect::from_min_max(pos2(col_left, footer_top), pos2(col_right, full.bottom() - 2.0));
    let painter = ui.painter();
    painter.line_segment(
        [pos2(col_left, footer_top), pos2(col_right, footer_top)],
        Stroke::new(1.0, Palette::with_alpha(p.border, 180)),
    );
    let gw = if state.settings.zte_host.is_empty() {
        state.default_gateway.as_str()
    } else {
        state.settings.zte_host.as_str()
    };
    let dot_color = if state.ip.ok { p.accent } else { p.text_muted };
    painter.circle_filled(pos2(foot_rect.left() + 3.0, foot_rect.center().y + 0.5), 3.0, dot_color);
    painter.text(
        pos2(foot_rect.left() + 11.0, foot_rect.center().y),
        Align2::LEFT_CENTER,
        format!("Gateway {gw}"),
        font_semibold(11.0),
        p.text_muted,
    );
    painter.text(
        pos2(foot_rect.right(), foot_rect.center().y),
        Align2::RIGHT_CENTER,
        concat!("IPShift · v", env!("CARGO_PKG_VERSION")),
        font_semibold(11.0),
        p.text_muted,
    );

    action
}
