//! Non-blocking command/event bridge between the egui UI thread and worker threads calling `App`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use changeip::app::{App, AppEvent};
use changeip::router::RouterStatus;
use changeip::storage::keys;
use changeip::{warp, win};
use eframe::egui::{self, ColorImage};
use serde_json::{Map, Value};

use super::state::{IpState, WarpState};
use super::theme::ThemeMode;

/// Commands dispatched from the UI thread to background worker threads.
pub enum UiCommand {
    InitialProbes,
    CheckIp { manual: bool },
    ChangeIp { method: String },
    WarpToggle { enable: bool },
    WarpSetMode { mode: String },
    OpenUrl(String),
    RouterAutoLogin,
    RouterLogout,
    FetchCaptcha { clear_error: bool },
    SubmitLogin { captcha: String, pending_method: Option<String> },
    SaveSettings { updates: Map<String, Value> },
    SaveTheme(ThemeMode),
    ScanUpnp,
    ClearHistory,
}

/// Typed events delivered back to the UI thread (each wakes egui via `request_repaint`).
pub enum UiEvent {
    App(AppEvent),
    IpChecked { ip: IpState, manual: bool },
    ChangeIpRejected(String),
    AutoLoginDone { ok: bool, error: String, router: RouterStatus },
    LogoutDone { ok: bool, error: String, router: RouterStatus },
    CaptchaLoaded { clear_error: bool, result: Result<ColorImage, String> },
    LoginDone { ok: bool, error: String, router: RouterStatus, pending_method: Option<String> },
    SettingsSaved { ok: bool, settings: Map<String, Value>, hotkey_error: String, error: String },
    ThemeSaved { ok: bool, error: String },
    UpnpScanned { first_name: Option<String>, gateway: String },
    HistoryCleared { ok: bool },
}

/// Thread-safe notifier allowing backend callbacks created before `run_native` to wake egui once ready.
#[derive(Clone, Default)]
pub struct RepaintHandle {
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl RepaintHandle {
    pub fn set_context(&self, ctx: egui::Context) {
        *self.ctx.lock().unwrap_or_else(|p| p.into_inner()) = Some(ctx);
    }

    pub fn wake(&self) {
        if let Some(ctx) = self.ctx.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            ctx.request_repaint();
        }
    }
}

pub struct EventSink {
    tx: Sender<UiEvent>,
    repaint: RepaintHandle,
}

impl EventSink {
    pub fn send(&self, event: UiEvent) {
        let _ = self.tx.send(event);
        self.repaint.wake();
    }
}

impl Clone for EventSink {
    fn clone(&self) -> Self {
        Self { tx: self.tx.clone(), repaint: self.repaint.clone() }
    }
}

pub struct UiBridge {
    cmd_tx: Sender<UiCommand>,
    event_rx: Receiver<UiEvent>,
}

impl UiBridge {
    pub fn spawn(
        app: Arc<App>,
        event_tx: Sender<UiEvent>,
        event_rx: Receiver<UiEvent>,
        repaint: RepaintHandle,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<UiCommand>();
        let sink = EventSink { tx: event_tx, repaint };
        thread::Builder::new()
            .name("ui-dispatcher".into())
            .spawn(move || dispatcher_loop(app, cmd_rx, sink))
            .expect("spawn ui dispatcher thread");
        Self { cmd_tx, event_rx }
    }

    pub fn send(&self, cmd: UiCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn try_recv(&self) -> Option<UiEvent> {
        self.event_rx.try_recv().ok()
    }
}

fn dispatcher_loop(app: Arc<App>, cmd_rx: Receiver<UiCommand>, sink: EventSink) {
    while let Ok(cmd) = cmd_rx.recv() {
        let app = app.clone();
        let sink = sink.clone();
        match cmd {
            UiCommand::InitialProbes => {
                let app_ip = app.clone();
                thread::spawn(move || {
                    let ip = IpState::from_json(&app_ip.check_ip());
                    sink.send(UiEvent::IpChecked { ip, manual: false });
                });
                thread::spawn(move || {
                    app.publish_warp(warp::status());
                });
            }
            UiCommand::CheckIp { manual } => {
                thread::spawn(move || {
                    let ip = IpState::from_json(&app.check_ip());
                    sink.send(UiEvent::IpChecked { ip, manual });
                });
            }
            UiCommand::ChangeIp { method } => {
                // `app.change_ip` already spawns its own worker thread and guards re-entry atomically.
                let res = app.change_ip(&method);
                if res.get("started") != Some(&Value::Bool(true)) {
                    let msg = res.get("error").and_then(Value::as_str).unwrap_or("เริ่มเปลี่ยน IP ไม่สำเร็จ").to_owned();
                    sink.send(UiEvent::ChangeIpRejected(msg));
                }
            }
            UiCommand::WarpToggle { enable } => {
                thread::spawn(move || {
                    app.publish_warp(warp::set_connected(enable));
                    // Wait briefly for WARP routing to settle before refreshing public IP.
                    thread::sleep(Duration::from_millis(1500));
                    let ip = IpState::from_json(&app.check_ip());
                    sink.send(UiEvent::IpChecked { ip, manual: false });
                });
            }
            UiCommand::WarpSetMode { mode } => {
                thread::spawn(move || {
                    app.publish_warp(warp::set_mode(&mode));
                });
            }
            UiCommand::OpenUrl(url) => {
                thread::spawn(move || {
                    let _ = win::open_url(&url);
                });
            }
            UiCommand::RouterAutoLogin => {
                thread::spawn(move || {
                    let res = app.auto_login();
                    let ok = res.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let error = res.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                    let router = parse_router(&res, &app);
                    sink.send(UiEvent::AutoLoginDone { ok, error, router });
                });
            }
            UiCommand::RouterLogout => {
                thread::spawn(move || {
                    let res = app.logout();
                    let ok = res.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let error = res.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                    let router = parse_router(&res, &app);
                    sink.send(UiEvent::LogoutDone { ok, error, router });
                });
            }
            UiCommand::FetchCaptcha { clear_error } => {
                thread::spawn(move || {
                    let res = app.captcha();
                    let result = if res.get("ok") == Some(&Value::Bool(true)) {
                        res.get("image_data_url")
                            .and_then(Value::as_str)
                            .map_or_else(|| Err("ไม่พบข้อมูลรูป Validate Code".to_owned()), decode_captcha_data_url)
                    } else {
                        Err(res
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("ไม่สามารถดึงรูป Validate Code จากเราเตอร์ได้")
                            .to_owned())
                    };
                    sink.send(UiEvent::CaptchaLoaded { clear_error, result });
                });
            }
            UiCommand::SubmitLogin { captcha, pending_method } => {
                thread::spawn(move || {
                    let res = app.login(&captcha);
                    let ok = res.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let error = res.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                    let router = parse_router(&res, &app);
                    sink.send(UiEvent::LoginDone { ok, error, router, pending_method });
                });
            }
            UiCommand::SaveSettings { updates } => {
                thread::spawn(move || {
                    let res = app.update_settings(&updates);
                    let ok = res.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let settings = res.get("settings").and_then(Value::as_object).cloned().unwrap_or_default();
                    let hotkey_error = res.get("hotkey_error").and_then(Value::as_str).unwrap_or("").to_owned();
                    let error = res.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                    // Refresh router status for the potentially updated mode/host.
                    let router = app.router_status_typed();
                    sink.send(UiEvent::App(AppEvent::RouterUpdate(router)));
                    sink.send(UiEvent::SettingsSaved { ok, settings, hotkey_error, error });
                });
            }
            UiCommand::SaveTheme(mode) => {
                thread::spawn(move || {
                    let mut updates = Map::new();
                    updates.insert(keys::THEME.into(), Value::String(mode.as_str().to_owned()));
                    let res = app.update_settings(&updates);
                    let ok = res.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let error = res.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                    sink.send(UiEvent::ThemeSaved { ok, error });
                });
            }
            UiCommand::ScanUpnp => {
                thread::spawn(move || {
                    let res = app.scan_upnp();
                    let first_name = res
                        .get("devices")
                        .and_then(Value::as_array)
                        .and_then(|arr| arr.first())
                        .and_then(|d| d.get("friendly_name"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let gateway =
                        res.get("default_gateway").and_then(Value::as_str).unwrap_or("192.168.1.1").to_owned();
                    sink.send(UiEvent::UpnpScanned { first_name, gateway });
                });
            }
            UiCommand::ClearHistory => {
                thread::spawn(move || {
                    let _ = app.storage.clear_history();
                    sink.send(UiEvent::HistoryCleared { ok: true });
                });
            }
        }
    }
}

fn parse_router(res: &Value, app: &App) -> RouterStatus {
    let fallback = app.router_status_typed();
    let Some(obj) = res.get("zte").and_then(Value::as_object) else {
        return fallback;
    };
    RouterStatus {
        host: obj.get("host").and_then(Value::as_str).unwrap_or(&fallback.host).to_owned(),
        logged_in: obj.get("logged_in").and_then(Value::as_bool).unwrap_or(fallback.logged_in),
        auto_blocked: obj.get("auto_blocked").and_then(Value::as_bool),
    }
}

/// Decode `data:image/...;base64,...` supporting 1-bpp BMP (Huawei), JPEG (ZTE), and PNG off the UI thread.
pub fn decode_captcha_data_url(data_url: &str) -> Result<ColorImage, String> {
    let Some((_, b64)) = data_url.split_once(";base64,") else {
        return Err("รูปแบบรูป Validate Code ไม่ถูกต้อง".to_owned());
    };
    let bytes = STANDARD.decode(b64.trim()).map_err(|e| format!("ถอดรหัสรูป Validate Code ไม่สำเร็จ: {e}"))?;
    let dyn_img = image::load_from_memory(&bytes).map_err(|e| format!("อ่านไฟล์รูป Validate Code ไม่สำเร็จ: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

pub fn warp_state_from_event(value: &Value) -> WarpState {
    WarpState::from_json(value)
}
