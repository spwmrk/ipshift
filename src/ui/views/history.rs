//! Full-page IP History view.

use eframe::egui::{self, Align, Frame, Margin, ScrollArea, Ui, scroll_area::ScrollBarVisibility, vec2};

use crate::ui::i18n::tr;
use crate::ui::icons;
use crate::ui::state::UiState;
use crate::ui::theme::{Palette, font_bold, font_regular};
use crate::ui::widgets;

pub enum HistoryAction {
    None,
    Close,
    CopyIp(String),
    RequestClear,
}

pub fn render(ui: &mut Ui, state: &UiState, p: Palette) -> HistoryAction {
    let mut action = HistoryAction::None;
    let lang = state.lang;
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, p.bg_app);

    let full_w = full.width();
    let header_h = 48.0;
    let footer_h = 56.0;
    let body_h = (full.height() - header_h - footer_h - 2.0).max(120.0);

    ui.with_layout(egui::Layout::top_down(Align::LEFT), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

        // Sticky top header
        ui.painter().rect_filled(egui::Rect::from_min_size(full.min, vec2(full_w, header_h)), 0.0, p.bg_card);
        ui.allocate_ui_with_layout(vec2(full_w, header_h), egui::Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(10.0);
            if widgets::icon_button(ui, 34.0, p, tr(lang, "close"), |painter, c, col| {
                icons::arrow_left(painter, c, 18.0, col);
            })
            .clicked()
            {
                action = HistoryAction::Close;
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new(tr(lang, "history_title")).font(font_bold(15.5)).color(p.text_primary));
        });
        widgets::separator(ui, full_w, p);

        // Scrollable body
        let inner_w = (full_w - 24.0).max(200.0);
        ui.allocate_ui_with_layout(vec2(full_w, body_h), egui::Layout::top_down(Align::LEFT), |ui| {
            ScrollArea::vertical()
                .id_salt("history_page_scroll")
                .max_height(body_h)
                .auto_shrink([false, false])
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    Frame::new().inner_margin(Margin::symmetric(12, 12)).show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                        if state.history.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(tr(lang, "history_empty"))
                                        .font(font_regular(12.5))
                                        .color(p.text_muted),
                                );
                            });
                        } else {
                            for row in &state.history {
                                if widgets::history_row(ui, row, inner_w, p).clicked() {
                                    action = HistoryAction::CopyIp(row.ip.clone());
                                }
                            }
                        }
                    });
                });
        });

        widgets::separator(ui, full_w, p);

        // Sticky footer
        let foot_top = full.bottom() - footer_h;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(full.left(), foot_top), vec2(full_w, footer_h)),
            0.0,
            p.bg_card,
        );
        ui.allocate_ui_with_layout(vec2(full_w, footer_h), egui::Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(12.0);
            if widgets::subtle_button(ui, tr(lang, "clear_history"), p.danger, p).clicked() && !state.history.is_empty()
            {
                action = HistoryAction::RequestClear;
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                if widgets::primary_button(ui, tr(lang, "close"), true, p).clicked() {
                    action = HistoryAction::Close;
                }
            });
        });
    });

    action
}
