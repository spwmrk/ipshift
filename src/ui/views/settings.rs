//! Full-page Settings view.

use eframe::egui::{
    self, Align, ComboBox, CursorIcon, Frame, Key, Margin, ScrollArea, Ui, scroll_area::ScrollBarVisibility, vec2,
};

use crate::ui::i18n::{Lang, ROUTER_MODES, is_router_session_mode, mode_label, tr};
use crate::ui::icons;
use crate::ui::state::UiState;
use crate::ui::theme::{Palette, ThemeMode, card_frame, font_bold, font_regular, font_semibold};
use crate::ui::widgets::{self, separator};

pub enum SettingsAction {
    None,
    Close,
    PreviewTheme(ThemeMode),
    ScanUpnp,
    LogoutRouter,
    Save,
}

pub fn render(ui: &mut Ui, state: &mut UiState, p: Palette) -> SettingsAction {
    let mut action = SettingsAction::None;
    let lang = state.lang;
    let ctx = ui.ctx().clone();

    // Capture global hotkey combination when recorder is active.
    if state.draft.recording_hotkey {
        let mut recorded = None;
        let mut cancel = false;
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } = ev {
                    if *key == Key::Escape {
                        cancel = true;
                        break;
                    }
                    if let Some(name) = map_hotkey_name(*key) {
                        let mut parts = Vec::new();
                        if modifiers.ctrl {
                            parts.push("Ctrl");
                        }
                        if modifiers.alt {
                            parts.push("Alt");
                        }
                        if modifiers.shift {
                            parts.push("Shift");
                        }
                        parts.push(name);
                        recorded = Some(parts.join("+"));
                        break;
                    }
                }
            }
        });
        if cancel {
            state.draft.recording_hotkey = false;
        } else if let Some(combo) = recorded {
            state.draft.hotkey = combo;
            state.draft.recording_hotkey = false;
        }
    }

    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, p.bg_app);

    let full_w = full.width();
    let header_h = 48.0;
    let footer_h = 56.0;
    let body_h = (full.height() - header_h - footer_h - 2.0).max(160.0);
    let card_w = (full_w - 24.0).max(240.0);
    let inner_w = card_w - 28.0;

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
                action = SettingsAction::Close;
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new(tr(lang, "settings_title")).font(font_bold(15.5)).color(p.text_primary));
        });
        separator(ui, full_w, p);

        // Scrollable grouped cards
        ui.allocate_ui_with_layout(vec2(full_w, body_h), egui::Layout::top_down(Align::LEFT), |ui| {
            ScrollArea::vertical()
                .id_salt("settings_page_scroll")
                .max_height(body_h)
                .auto_shrink([false, false])
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    Frame::new().inner_margin(Margin::symmetric(12, 12)).show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);

                        // Group 1: General (Language, Theme, Autostart)
                        card_frame(p, Margin::symmetric(14, 10)).show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);

                            // Language
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(tr(lang, "lang_label"))
                                        .font(font_semibold(12.5))
                                        .color(p.text_primary),
                                );
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    let selected = match state.draft.language {
                                        Lang::Th => "ไทย (Thai)",
                                        Lang::En => "English",
                                    };
                                    ComboBox::from_id_salt("settings_lang_combo")
                                        .width(126.0)
                                        .height(220.0)
                                        .selected_text(egui::RichText::new(selected).font(font_regular(12.0)))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut state.draft.language, Lang::Th, "ไทย (Thai)");
                                            ui.selectable_value(&mut state.draft.language, Lang::En, "English");
                                        });
                                });
                            });

                            separator(ui, inner_w, p);

                            // Theme
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(tr(lang, "theme_label"))
                                        .font(font_semibold(12.5))
                                        .color(p.text_primary),
                                );
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    let selected = match state.draft.theme {
                                        ThemeMode::Light => tr(lang, "theme_light"),
                                        ThemeMode::Dark => tr(lang, "theme_dark"),
                                    };
                                    let mut next_theme = state.draft.theme;
                                    ComboBox::from_id_salt("settings_theme_combo")
                                        .width(126.0)
                                        .height(220.0)
                                        .selected_text(egui::RichText::new(selected).font(font_regular(12.0)))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut next_theme,
                                                ThemeMode::Light,
                                                tr(lang, "theme_light"),
                                            );
                                            ui.selectable_value(
                                                &mut next_theme,
                                                ThemeMode::Dark,
                                                tr(lang, "theme_dark"),
                                            );
                                        });
                                    if next_theme != state.draft.theme {
                                        state.draft.theme = next_theme;
                                        action = SettingsAction::PreviewTheme(next_theme);
                                    }
                                });
                            });

                            separator(ui, inner_w, p);

                            // Autostart
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(tr(lang, "autostart_label"))
                                        .font(font_semibold(12.5))
                                        .color(p.text_primary),
                                );
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::toggle_switch(ui, "settings_autostart", state.draft.autostart, p)
                                        .clicked()
                                    {
                                        state.draft.autostart = !state.draft.autostart;
                                    }
                                });
                            });
                        });

                        // Group 2: Global Hotkey & Router Mode
                        card_frame(p, Margin::symmetric(14, 12)).show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

                            ui.label(
                                egui::RichText::new(tr(lang, "hotkey_label"))
                                    .font(font_semibold(12.0))
                                    .color(p.text_secondary),
                            );
                            ui.horizontal(|ui| {
                                let btn_label = if state.draft.recording_hotkey {
                                    tr(lang, "recording_key")
                                } else {
                                    tr(lang, "record_key")
                                };
                                let btn_w = 100.0;
                                let input_w = (inner_w - btn_w - 6.0).max(120.0);
                                widgets::styled_text_input(
                                    ui,
                                    "settings_hotkey_input",
                                    &mut state.draft.hotkey,
                                    widgets::TextInputOpts {
                                        hint: "Ctrl+Alt+I",
                                        password: false,
                                        width: input_w,
                                        subtle: true,
                                        mono: true,
                                        read_only: true,
                                    },
                                    p,
                                );
                                if widgets::outline_button(ui, btn_label, state.draft.recording_hotkey, p).clicked() {
                                    state.draft.recording_hotkey = !state.draft.recording_hotkey;
                                }
                            });

                            ui.add_space(2.0);
                            separator(ui, inner_w, p);
                            ui.add_space(2.0);

                            ui.label(
                                egui::RichText::new(tr(lang, "reconnect_mode_label"))
                                    .font(font_semibold(12.0))
                                    .color(p.text_secondary),
                            );
                            ComboBox::from_id_salt("settings_mode_combo")
                                .width(inner_w)
                                .height(260.0)
                                .selected_text(
                                    egui::RichText::new(mode_label(lang, &state.draft.reconnect_mode))
                                        .font(font_regular(12.0)),
                                )
                                .show_ui(ui, |ui| {
                                    for (id, key) in ROUTER_MODES {
                                        ui.selectable_value(
                                            &mut state.draft.reconnect_mode,
                                            id.to_owned(),
                                            tr(lang, key),
                                        );
                                    }
                                });
                        });

                        // Group 3: DPAPI Router Account
                        card_frame(p, Margin::symmetric(14, 12)).show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

                            ui.label(
                                egui::RichText::new(tr(lang, "zte_cred_label"))
                                    .font(font_semibold(12.0))
                                    .color(p.text_secondary),
                            );
                            widgets::styled_text_input(
                                ui,
                                "settings_zte_host",
                                &mut state.draft.zte_host,
                                widgets::TextInputOpts {
                                    hint: &state.default_gateway,
                                    password: false,
                                    width: inner_w,
                                    subtle: false,
                                    mono: true,
                                    read_only: false,
                                },
                                p,
                            );
                            let half_w = ((inner_w - 8.0) * 0.5).max(80.0);
                            ui.horizontal(|ui| {
                                widgets::styled_text_input(
                                    ui,
                                    "settings_zte_user",
                                    &mut state.draft.zte_user,
                                    widgets::TextInputOpts {
                                        hint: "Username",
                                        password: false,
                                        width: half_w,
                                        subtle: false,
                                        mono: false,
                                        read_only: false,
                                    },
                                    p,
                                );
                                let resp = widgets::styled_text_input(
                                    ui,
                                    "settings_zte_pass",
                                    &mut state.draft.zte_pass,
                                    widgets::TextInputOpts {
                                        hint: "Password",
                                        password: true,
                                        width: half_w,
                                        subtle: false,
                                        mono: false,
                                        read_only: false,
                                    },
                                    p,
                                );
                                if resp.changed() && !state.draft.zte_pass.is_empty() {
                                    state.draft.clear_zte_pass = false;
                                }
                            });

                            let hint = if state.draft.clear_zte_pass {
                                tr(lang, "will_clear_pass")
                            } else if state.settings.zte_pass_set {
                                tr(lang, "zte_pass_saved")
                            } else {
                                tr(lang, "zte_hint")
                            };
                            let hint_color = if state.draft.clear_zte_pass { p.amber_text } else { p.text_muted };
                            ui.add(
                                egui::Label::new(egui::RichText::new(hint).font(font_regular(11.0)).color(hint_color))
                                    .wrap(),
                            );

                            let show_clear = state.settings.zte_pass_set && state.draft.zte_pass.is_empty();
                            let show_logout =
                                is_router_session_mode(&state.settings.reconnect_mode) && state.router.logged_in;
                            if show_clear || show_logout {
                                ui.horizontal(|ui| {
                                    if show_clear {
                                        let label = if state.draft.clear_zte_pass {
                                            tr(lang, "cancel")
                                        } else {
                                            tr(lang, "clear_saved_pass")
                                        };
                                        let color = if state.draft.clear_zte_pass { p.accent } else { p.danger };
                                        if widgets::link_button(ui, label, color, p.danger, 11.5).clicked() {
                                            state.draft.clear_zte_pass = !state.draft.clear_zte_pass;
                                        }
                                    }
                                    if show_logout {
                                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                            let lbl = tr(lang, "logout_router");
                                            if widgets::link_button(ui, lbl, p.text_muted, p.danger, 11.5).clicked()
                                                && !state.router_logout_busy
                                            {
                                                action = SettingsAction::LogoutRouter;
                                            }
                                        });
                                    }
                                });
                            }
                        });

                        // Group 4: Collapsible Custom HTTP Fallback
                        card_frame(p, Margin::symmetric(14, 10)).show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);

                            let (sum_rect, sum_resp) =
                                ui.allocate_exact_size(vec2(inner_w, 22.0), egui::Sense::click());
                            let sum_resp = sum_resp.on_hover_cursor(CursorIcon::PointingHand);
                            icons::chevron(
                                ui.painter(),
                                egui::pos2(sum_rect.left() + 6.0, sum_rect.center().y),
                                11.0,
                                p.text_muted,
                                state.draft.advanced_open,
                            );
                            ui.painter().text(
                                egui::pos2(sum_rect.left() + 20.0, sum_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                tr(lang, "router_fallback_label"),
                                font_semibold(11.5),
                                if sum_resp.hovered() { p.text_primary } else { p.text_secondary },
                            );
                            if sum_resp.clicked() {
                                state.draft.advanced_open = !state.draft.advanced_open;
                            }

                            if state.draft.advanced_open {
                                separator(ui, inner_w, p);
                                widgets::styled_text_input(
                                    ui,
                                    "settings_fallback_url",
                                    &mut state.draft.router_fallback_url,
                                    widgets::TextInputOpts {
                                        hint: "http://192.168.1.1/api/reconnect",
                                        password: false,
                                        width: inner_w,
                                        subtle: false,
                                        mono: true,
                                        read_only: false,
                                    },
                                    p,
                                );
                                let half_w = ((inner_w - 8.0) * 0.5).max(80.0);
                                ui.horizontal(|ui| {
                                    ComboBox::from_id_salt("settings_fallback_method")
                                        .width(half_w)
                                        .selected_text(
                                            egui::RichText::new(&state.draft.router_fallback_method)
                                                .font(font_regular(12.0)),
                                        )
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut state.draft.router_fallback_method,
                                                "POST".to_owned(),
                                                "POST",
                                            );
                                            ui.selectable_value(
                                                &mut state.draft.router_fallback_method,
                                                "GET".to_owned(),
                                                "GET",
                                            );
                                        });
                                    widgets::styled_text_input(
                                        ui,
                                        "settings_fallback_user",
                                        &mut state.draft.router_fallback_user,
                                        widgets::TextInputOpts {
                                            hint: "Username",
                                            password: false,
                                            width: half_w,
                                            subtle: false,
                                            mono: false,
                                            read_only: false,
                                        },
                                        p,
                                    );
                                });
                                let pass_resp = widgets::styled_text_input(
                                    ui,
                                    "settings_fallback_pass",
                                    &mut state.draft.router_fallback_pass,
                                    widgets::TextInputOpts {
                                        hint: "Password",
                                        password: true,
                                        width: inner_w,
                                        subtle: false,
                                        mono: false,
                                        read_only: false,
                                    },
                                    p,
                                );
                                if pass_resp.changed() && !state.draft.router_fallback_pass.is_empty() {
                                    state.draft.clear_fallback_pass = false;
                                }
                                if state.settings.router_fallback_pass_set
                                    && state.draft.router_fallback_pass.is_empty()
                                {
                                    let label = if state.draft.clear_fallback_pass {
                                        tr(lang, "cancel")
                                    } else {
                                        tr(lang, "clear_saved_pass")
                                    };
                                    let color = if state.draft.clear_fallback_pass { p.accent } else { p.danger };
                                    if widgets::link_button(ui, label, color, p.danger, 11.5).clicked() {
                                        state.draft.clear_fallback_pass = !state.draft.clear_fallback_pass;
                                    }
                                }
                            }
                        });

                        if !state.draft.error.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&state.draft.error).font(font_bold(11.5)).color(p.danger),
                                )
                                .wrap(),
                            );
                        }
                    });
                });
        });

        separator(ui, full_w, p);

        // Sticky footer
        let foot_top = full.bottom() - footer_h;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(full.left(), foot_top), vec2(full_w, footer_h)),
            0.0,
            p.bg_card,
        );
        ui.allocate_ui_with_layout(vec2(full_w, footer_h), egui::Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(12.0);
            if widgets::subtle_button(ui, tr(lang, "scan_upnp"), p.text_secondary, p).clicked()
                && !state.draft.scanning_upnp
            {
                action = SettingsAction::ScanUpnp;
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                let save_label = if state.draft.saving { tr(lang, "saving") } else { tr(lang, "save") };
                if widgets::primary_button(ui, save_label, !state.draft.saving, p).clicked() && !state.draft.saving {
                    action = SettingsAction::Save;
                }
            });
        });
    });

    action
}

/// Map `egui::Key` to the exact key names accepted by `changeip::hotkey::parse`.
const fn map_hotkey_name(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Space => "SPACE",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::End => "End",
        Key::Home => "Home",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        _ => return None,
    })
}
