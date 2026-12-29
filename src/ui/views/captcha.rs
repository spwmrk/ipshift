//! Validate Code dialog for router login.

use eframe::egui::{self, Align, Align2, CornerRadius, Frame, Margin, Stroke, StrokeKind, vec2};

use crate::ui::i18n::tr;
use crate::ui::state::UiState;
use crate::ui::theme::{Palette, font_bold, font_regular};
use crate::ui::widgets;

pub enum CaptchaAction {
    None,
    Close,
    Refresh,
    OpenSettings,
    Submit,
}

pub fn render(ctx: &egui::Context, state: &mut UiState, p: Palette) -> CaptchaAction {
    let mut action = CaptchaAction::None;
    let lang = state.lang;

    let backdrop_clicked = widgets::centered_dialog(ctx, "captcha", state.dialog_anim, p, |ui, inner_w| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

        // Header
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr(lang, "zte_login_title")).font(font_bold(15.0)).color(p.text_primary));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if widgets::close_button(ui, p).clicked() {
                    action = CaptchaAction::Close;
                }
            });
        });

        // Description
        ui.add(
            egui::Label::new(
                egui::RichText::new(tr(lang, "zte_login_desc")).font(font_regular(12.0)).color(p.text_muted),
            )
            .wrap(),
        );

        // Subtle warning if Huawei auto-login paused itself after a rejected attempt
        if state.router.auto_blocked == Some(true) {
            Frame::new()
                .fill(Palette::with_alpha(p.amber, 26))
                .stroke(Stroke::new(1.0, Palette::with_alpha(p.amber, 110)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(inner_w - 20.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tr(lang, "auto_blocked_hint"))
                                .font(font_regular(11.5))
                                .color(p.amber_text),
                        )
                        .wrap(),
                    );
                });
        }

        ui.add_space(4.0);

        // Captcha image box + Refresh button
        Frame::new()
            .fill(p.bg_subtle)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(inner_w - 20.0);
                ui.horizontal(|ui| {
                    let refresh_w = 88.0;
                    let img_wrap_w = (inner_w - 20.0 - refresh_w - 8.0).max(120.0);
                    let (box_rect, _) = ui.allocate_exact_size(vec2(img_wrap_w, 44.0), egui::Sense::hover());
                    ui.painter().rect_filled(box_rect, CornerRadius::same(8), egui::Color32::WHITE);
                    ui.painter().rect_stroke(
                        box_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, egui::Color32::from_rgb(0xCB, 0xD5, 0xE1)),
                        StrokeKind::Inside,
                    );
                    if state.captcha.loading {
                        ui.painter().text(
                            box_rect.center(),
                            Align2::CENTER_CENTER,
                            tr(lang, "captcha_loading"),
                            font_regular(11.5),
                            egui::Color32::from_rgb(0x64, 0x74, 0x8B),
                        );
                    } else if let Some(tex) = &state.captcha.texture {
                        let [iw, ih] = state.captcha.image_size;
                        let max_w = box_rect.width() - 8.0;
                        let max_h = 40.0;
                        let scale = (max_w / iw.max(1.0)).min(max_h / ih.max(1.0)).min(2.0);
                        let draw_size = vec2(iw * scale, ih * scale);
                        let draw_rect = egui::Rect::from_center_size(box_rect.center(), draw_size);
                        ui.painter().image(
                            tex.id(),
                            draw_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }

                    if widgets::outline_button(ui, tr(lang, "refresh_captcha"), false, p).clicked()
                        && !state.captcha.loading
                    {
                        action = CaptchaAction::Refresh;
                    }
                });
            });

        ui.add_space(4.0);
        ui.label(egui::RichText::new(tr(lang, "captcha_label")).font(font_bold(12.0)).color(p.text_primary));
        let resp = widgets::styled_text_input(
            ui,
            "captcha_input",
            &mut state.captcha.input,
            widgets::TextInputOpts {
                hint: tr(lang, "captcha_placeholder"),
                password: false,
                width: inner_w,
                subtle: false,
                mono: true,
                read_only: state.captcha.submitting,
            },
            p,
        );
        if state.captcha.focus_input {
            resp.request_focus();
            state.captcha.focus_input = false;
        }
        if !state.captcha.submitting && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            action = CaptchaAction::Submit;
        }

        // Inline red error
        ui.add_space(2.0);
        if !state.captcha.error.is_empty() {
            ui.add(
                egui::Label::new(egui::RichText::new(&state.captcha.error).font(font_bold(11.5)).color(p.danger))
                    .wrap(),
            );
        } else {
            ui.add_space(12.0);
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if widgets::subtle_button(ui, tr(lang, "edit_router_cred"), p.text_secondary, p).clicked() {
                action = CaptchaAction::OpenSettings;
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, tr(lang, "confirm_login"), !state.captcha.submitting, p).clicked()
                    && !state.captcha.submitting
                {
                    action = CaptchaAction::Submit;
                }
            });
        });
    });

    if backdrop_clicked { CaptchaAction::Close } else { action }
}
