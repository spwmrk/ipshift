//! Desktop UI built with `eframe` and `egui`.

pub mod bridge;
pub mod i18n;
pub mod icons;
pub mod state;
pub mod theme;
pub mod views;
pub mod widgets;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use changeip::app::{App, AppEvent, Phase};
use eframe::egui::{self, CentralPanel, TextureOptions, ViewportCommand};

use self::bridge::{UiBridge, UiCommand, UiEvent};
use self::i18n::tr;
use self::state::{ActiveView, IpState, Outcome, UiState};
use self::theme::{Palette, ThemeMode};
use self::views::captcha::{self, CaptchaAction};
use self::views::history::{self, HistoryAction};
use self::views::home::{self, HomeAction};
use self::views::settings::{self, SettingsAction};

pub struct IpShiftApp {
    app: Arc<App>,
    bridge: UiBridge,
    state: UiState,
    applied_theme: Option<ThemeMode>,
    display_tint: egui::Color32,
}

impl IpShiftApp {
    pub fn new(ctx: &egui::Context, app: Arc<App>, bridge: UiBridge) -> Self {
        let state = UiState::from_snapshot(app.quick_snapshot());
        let theme = state.theme;
        let p = Palette::for_mode(theme);
        let display_tint = p.tint_color(state.stage_tint());
        theme::apply_theme(ctx, p);
        bridge.send(UiCommand::InitialProbes);
        Self { app, bridge, state, applied_theme: Some(theme), display_tint }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.bridge.try_recv() {
            match event {
                UiEvent::App(app_ev) => self.handle_app_event(app_ev),
                UiEvent::IpChecked { ip, manual } => {
                    self.state.ip_refresh_busy = false;
                    self.state.ip = ip;
                    if manual {
                        self.state.set_banner(tr(self.state.lang, "refreshed_msg"), false);
                    }
                }
                UiEvent::ChangeIpRejected(msg) => {
                    self.state.changing = false;
                    self.state.change_started_at = None;
                    self.state.outcome = Some(Outcome::Error);
                    self.state.set_banner(msg, true);
                }
                UiEvent::AutoLoginDone { ok, error, router } => {
                    self.state.router_auto_login_busy = false;
                    self.state.router = router;
                    if ok {
                        self.state.set_banner(tr(self.state.lang, "zte_login_ok"), false);
                    } else {
                        self.open_captcha_dialog(None, error);
                    }
                }
                UiEvent::LogoutDone { ok, error, router } => {
                    self.state.router_logout_busy = false;
                    self.state.router = router;
                    if ok {
                        self.state.draft.error.clear();
                        self.state.set_banner(tr(self.state.lang, "logged_out_router"), false);
                    } else if !error.is_empty() {
                        self.state.draft.error = error.clone();
                        self.state.set_banner(error, true);
                    }
                }
                UiEvent::CaptchaLoaded { clear_error, result } => {
                    self.state.captcha.loading = false;
                    if clear_error {
                        self.state.captcha.error.clear();
                    }
                    match result {
                        Ok(img) => {
                            self.state.captcha.image_size = [img.width() as f32, img.height() as f32];
                            let tex = ctx.load_texture("captcha_img", img, TextureOptions::LINEAR);
                            self.state.captcha.texture = Some(tex);
                        }
                        Err(err) => {
                            self.state.captcha.texture = None;
                            if clear_error
                                || self.state.captcha.error.is_empty()
                                || self.state.settings.has_router_creds()
                            {
                                self.state.captcha.error = err;
                            }
                        }
                    }
                }
                UiEvent::LoginDone { ok, error, router, pending_method } => {
                    self.state.captcha.submitting = false;
                    self.state.router = router;
                    if ok {
                        self.state.close_view();
                        self.state.set_banner(tr(self.state.lang, "zte_login_ok"), false);
                        if let Some(method) = pending_method.or_else(|| self.state.pending_method.take()) {
                            self.start_change_ip(method);
                        }
                    } else {
                        // Keep the real backend error visible in red inside the modal.
                        self.state.captcha.error = if error.is_empty() {
                            "ล็อกอินไม่สำเร็จ กรุณาตรวจสอบ Validate Code หรือบัญชีเราเตอร์".to_owned()
                        } else {
                            error
                        };
                        self.state.captcha.input.clear();
                        self.state.captcha.focus_input = true;
                        self.state.captcha.loading = true;
                        self.bridge.send(UiCommand::FetchCaptcha { clear_error: false });
                    }
                }
                UiEvent::SettingsSaved { ok, settings, hotkey_error, error } => {
                    self.state.draft.saving = false;
                    self.state.apply_settings(&settings);
                    if !error.is_empty() {
                        self.state.draft.error = error.clone();
                        self.state.set_banner(error, true);
                    } else if !hotkey_error.is_empty() {
                        self.state.draft.error = hotkey_error.clone();
                        self.state.set_banner(hotkey_error, true);
                    } else if ok {
                        self.state.draft.error.clear();
                        self.state.set_banner(tr(self.state.lang, "saved"), false);
                        if self.state.view == ActiveView::Settings {
                            self.state.close_view();
                        }
                    }
                }
                UiEvent::ThemeSaved { ok, error } => {
                    if !ok && !error.is_empty() {
                        self.state.set_banner(error, true);
                    }
                }
                UiEvent::UpnpScanned { first_name, gateway } => {
                    self.state.draft.scanning_upnp = false;
                    match first_name {
                        Some(name) => self.state.set_banner(i18n::upnp_found_msg(self.state.lang, &name), false),
                        None => self.state.set_banner(i18n::upnp_not_found_msg(self.state.lang, &gateway), true),
                    }
                    if self.state.view == ActiveView::Settings {
                        self.state.close_view();
                    }
                }
                UiEvent::HistoryCleared { ok } => {
                    if ok {
                        self.state.history.clear();
                        if self.state.view == ActiveView::History {
                            self.state.close_view();
                        }
                        self.state.set_banner(tr(self.state.lang, "cleared"), false);
                    }
                }
            }
        }
    }

    fn handle_app_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::IpUpdate(trace) => self.state.ip = IpState::from_trace(&trace),
            AppEvent::WarpUpdate(value) => {
                self.state.warp_busy = false;
                let warp = bridge::warp_state_from_event(&value);
                if !warp.error.is_empty() {
                    self.state.set_banner(warp.error.clone(), true);
                }
                self.state.warp = warp;
            }
            AppEvent::RouterUpdate(status) => self.state.router = status,
            AppEvent::HistoryAdded(row) => {
                self.state.history.insert(0, row);
                if self.state.history.len() > 100 {
                    self.state.history.truncate(100);
                }
            }
            AppEvent::Progress(ev) => {
                let was_changing = self.state.changing;
                self.state.changing = ev.changing;
                if ev.changing && !was_changing {
                    self.state.outcome = None;
                    self.state.change_started_at = Some(Instant::now());
                } else if !ev.changing {
                    self.state.change_started_at = None;
                }
                self.state.change_phase = ev.changing.then_some(ev.phase);

                match ev.phase {
                    Phase::Done => {
                        self.state.outcome =
                            if ev.changed == Some(false) { Some(Outcome::Same) } else { Some(Outcome::Changed) };
                        self.state.set_banner(ev.message, false);
                    }
                    Phase::NeedLogin => {
                        self.state.outcome = None;
                        self.state.set_banner(ev.message.clone(), false);
                        let pending = ev.pending_method.or_else(|| Some(self.state.settings.reconnect_mode.clone()));
                        self.open_captcha_dialog(pending, ev.message);
                    }
                    Phase::UpnpMissing | Phase::Error => {
                        self.state.outcome = Some(Outcome::Error);
                        self.state.set_banner(ev.message, true);
                    }
                    _ => {
                        self.state.set_banner(ev.message, false);
                    }
                }
            }
        }
    }

    fn start_change_ip(&mut self, method: String) {
        if self.state.changing {
            return;
        }
        self.state.changing = true;
        self.state.change_phase = Some(Phase::Starting);
        self.state.outcome = None;
        self.state.change_started_at = Some(Instant::now());
        self.bridge.send(UiCommand::ChangeIp { method });
    }

    fn open_captcha_dialog(&mut self, pending_method: Option<String>, message: String) {
        self.state.pending_method = pending_method;
        self.state.captcha.input.clear();
        self.state.captcha.texture = None;
        self.state.captcha.submitting = false;
        self.state.captcha.focus_input = true;
        let has_creds = self.state.settings.has_router_creds();
        self.state.captcha.error =
            if has_creds { message } else { tr(self.state.lang, "zte_cred_missing_err").to_owned() };
        let clear_err = has_creds && self.state.captcha.error.is_empty();
        self.state.captcha.loading = true;
        self.state.open_view(ActiveView::Captcha);
        self.bridge.send(UiCommand::FetchCaptcha { clear_error: clear_err });
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if !self.state.closing && ctx.input(|i| i.viewport().close_requested()) {
            // Hide immediately; finishing active WAN reconnect and logging out takes a moment.
            self.state.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            let app = self.app.clone();
            thread::Builder::new()
                .name("app-shutdown".into())
                .spawn(move || {
                    app.shutdown();
                    std::process::exit(0);
                })
                .expect("spawn shutdown thread");
        }
    }

    fn schedule_animations(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let mut animate = false;
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);

        let target_tint = Palette::for_mode(self.state.theme).tint_color(self.state.stage_tint());
        if self.display_tint != target_tint {
            let k = 1.0 - (-dt * 11.0).exp();
            let next = widgets::lerp_color(self.display_tint, target_tint, k);
            let close = |a: u8, b: u8| a.abs_diff(b) <= 1;
            if close(next.r(), target_tint.r())
                && close(next.g(), target_tint.g())
                && close(next.b(), target_tint.b())
                && close(next.a(), target_tint.a())
            {
                self.display_tint = target_tint;
            } else {
                self.display_tint = next;
                animate = true;
            }
        }

        if self.state.changing {
            animate = true;
        }
        if self.state.view != ActiveView::Home && self.state.dialog_anim < 1.0 {
            self.state.dialog_anim = (self.state.dialog_anim + dt / 0.22).min(1.0);
            animate = true;
        }
        if let Some(until) = self.state.copy_feedback_until {
            if now < until {
                ctx.request_repaint_after(until.saturating_duration_since(now).min(Duration::from_millis(50)));
            } else {
                self.state.copy_feedback_until = None;
            }
        }
        if let Some(start) = self.state.refresh_spin_start {
            if start.elapsed() < Duration::from_millis(560) {
                animate = true;
            } else {
                self.state.refresh_spin_start = None;
            }
        }
        if animate {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn copy_ip(&mut self, ctx: &egui::Context, ip: String, animate_icon: bool) {
        if ip.is_empty() || ip == "Offline" || ip.starts_with("---") {
            return;
        }
        ctx.copy_text(ip.clone());
        self.state.set_banner(i18n::copied_msg(self.state.lang, &ip), false);
        if animate_icon {
            self.state.copy_feedback_until = Some(Instant::now() + Duration::from_millis(1500));
            ctx.request_repaint_after(Duration::from_millis(1500));
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        if self.applied_theme != Some(self.state.theme) {
            let p = Palette::for_mode(self.state.theme);
            theme::apply_theme(ctx, p);
            self.display_tint = p.tint_color(self.state.stage_tint());
            self.applied_theme = Some(self.state.theme);
        }
    }
}

impl eframe::App for IpShiftApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Palette::for_mode(self.state.theme).bg_app.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_close_request(&ctx);
        if self.state.closing {
            return;
        }

        self.drain_events(&ctx);
        self.sync_theme(&ctx);
        let p = Palette::for_mode(self.state.theme);

        match self.state.view {
            ActiveView::Settings => {
                let settings_action =
                    CentralPanel::no_frame().show(ui, |ui| settings::render(ui, &mut self.state, p)).inner;
                match settings_action {
                    SettingsAction::None => {}
                    SettingsAction::Close => {
                        self.state.theme = self.state.settings.theme;
                        self.sync_theme(&ctx);
                        self.state.close_view();
                    }
                    SettingsAction::PreviewTheme(mode) => {
                        self.state.theme = mode;
                        self.sync_theme(&ctx);
                    }
                    SettingsAction::ScanUpnp => {
                        self.state.draft.scanning_upnp = true;
                        self.state.set_banner(tr(self.state.lang, "scanning_upnp"), false);
                        self.bridge.send(UiCommand::ScanUpnp);
                    }
                    SettingsAction::LogoutRouter => {
                        self.state.router_logout_busy = true;
                        self.bridge.send(UiCommand::RouterLogout);
                    }
                    SettingsAction::Save => {
                        self.state.draft.saving = true;
                        let updates = self.state.draft.to_updates(&self.state.settings);
                        self.bridge.send(UiCommand::SaveSettings { updates });
                    }
                }
            }
            ActiveView::History => {
                let history_action = CentralPanel::no_frame().show(ui, |ui| history::render(ui, &self.state, p)).inner;
                match history_action {
                    HistoryAction::None => {}
                    HistoryAction::Close => self.state.close_view(),
                    HistoryAction::CopyIp(ip) => self.copy_ip(&ctx, ip, false),
                    HistoryAction::RequestClear => self.state.confirm_clear_open = true,
                }
            }
            ActiveView::Home | ActiveView::Captcha => {
                let home_action =
                    CentralPanel::no_frame().show(ui, |ui| home::render(ui, &self.state, self.display_tint, p)).inner;
                match home_action {
                    HomeAction::None => {}
                    HomeAction::OpenSettings => self.state.open_view(ActiveView::Settings),
                    HomeAction::ToggleTheme => {
                        let next = self.state.theme.toggle();
                        self.state.theme = next;
                        self.state.settings.theme = next;
                        self.state.draft.theme = next;
                        self.sync_theme(&ctx);
                        self.bridge.send(UiCommand::SaveTheme(next));
                    }
                    HomeAction::ChangeIp => self.start_change_ip(self.state.settings.reconnect_mode.clone()),
                    HomeAction::CopyIp { ip, animate } => self.copy_ip(&ctx, ip, animate),
                    HomeAction::RefreshIp => {
                        self.state.ip_refresh_busy = true;
                        self.state.refresh_spin_start = Some(Instant::now());
                        self.bridge.send(UiCommand::CheckIp { manual: true });
                    }
                    HomeAction::RouterSessionClick => {
                        if self.state.settings.reconnect_mode.starts_with("huawei") && !self.state.router.logged_in {
                            self.state.router_auto_login_busy = true;
                            self.bridge.send(UiCommand::RouterAutoLogin);
                        } else {
                            self.open_captcha_dialog(None, String::new());
                        }
                    }
                    HomeAction::DownloadWarp => {
                        self.bridge.send(UiCommand::OpenUrl("https://one.one.one.one/".to_owned()));
                    }
                    HomeAction::ToggleWarp => {
                        self.state.warp_busy = true;
                        self.bridge.send(UiCommand::WarpToggle { enable: !self.state.warp.connected });
                    }
                    HomeAction::SetWarpMode(mode) => {
                        self.state.warp_busy = true;
                        self.bridge.send(UiCommand::WarpSetMode { mode });
                    }
                    HomeAction::OpenHistory => self.state.open_view(ActiveView::History),
                    HomeAction::RequestClearHistory => self.state.confirm_clear_open = true,
                }

                if self.state.view == ActiveView::Captcha {
                    match captcha::render(&ctx, &mut self.state, p) {
                        CaptchaAction::None => {}
                        CaptchaAction::Close => {
                            self.state.pending_method = None;
                            self.state.close_view();
                        }
                        CaptchaAction::Refresh => {
                            self.state.captcha.loading = true;
                            self.state.captcha.error.clear();
                            self.bridge.send(UiCommand::FetchCaptcha { clear_error: true });
                        }
                        CaptchaAction::OpenSettings => {
                            self.state.close_view();
                            self.state.open_view(ActiveView::Settings);
                        }
                        CaptchaAction::Submit => {
                            let code = self.state.captcha.input.trim().to_owned();
                            if !self.state.settings.has_router_creds() {
                                self.state.captcha.error = tr(self.state.lang, "zte_cred_missing_err").to_owned();
                            } else if code.is_empty() {
                                self.state.captcha.error = tr(self.state.lang, "captcha_empty_err").to_owned();
                                self.state.captcha.focus_input = true;
                            } else {
                                self.state.captcha.submitting = true;
                                self.state.captcha.error.clear();
                                let pending = self.state.pending_method.clone();
                                self.bridge.send(UiCommand::SubmitLogin { captcha: code, pending_method: pending });
                            }
                        }
                    }
                }
            }
        }

        // Non-blocking clear history confirmation dialog
        if self.state.confirm_clear_open
            && let Some(confirmed) = widgets::confirm_dialog(
                &ctx,
                tr(self.state.lang, "confirm_clear_title"),
                tr(self.state.lang, "confirm_clear"),
                tr(self.state.lang, "cancel"),
                tr(self.state.lang, "clear_history"),
                p,
            )
        {
            self.state.confirm_clear_open = false;
            if confirmed {
                self.bridge.send(UiCommand::ClearHistory);
            }
        }

        self.schedule_animations(&ctx);
    }
}
