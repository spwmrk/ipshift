//! UI state models for screens, dialogs, and editable settings drafts.

use std::time::Instant;

use changeip::app::{AppSnapshot, Phase};
use changeip::router::RouterStatus;
use changeip::storage::{HistoryRow, keys};
use changeip::trace::Trace;
use eframe::egui::TextureHandle;
use serde_json::{Map, Value};

use super::i18n::{Lang, is_router_session_mode};
use super::theme::{StageTint, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Changed,
    Same,
    Error,
}

#[derive(Debug, Clone, Default)]
pub struct Banner {
    pub text: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Default)]
pub struct IpState {
    pub loaded: bool,
    pub ok: bool,
    pub ip: String,
    pub colo_name: String,
    pub latency_ms: u32,
}

impl IpState {
    pub fn from_trace(trace: &Trace) -> Self {
        Self {
            loaded: true,
            ok: trace.ok(),
            ip: trace.ip.clone(),
            colo_name: trace.colo_name(),
            latency_ms: trace.latency_ms,
        }
    }

    pub fn from_json(value: &Value) -> Self {
        let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false);
        let ip = value.get("ip").and_then(Value::as_str).unwrap_or("").to_owned();
        let colo_name = value
            .get("colo_name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| value.get("colo").and_then(Value::as_str))
            .unwrap_or("")
            .to_owned();
        let latency_ms = value.get("latency_ms").and_then(Value::as_u64).unwrap_or(0) as u32;
        Self { loaded: true, ok, ip, colo_name, latency_ms }
    }
}

#[derive(Debug, Clone)]
pub struct WarpState {
    pub checking: bool,
    pub installed: bool,
    pub connected: bool,
    pub mode: String,
    pub error: String,
}

impl Default for WarpState {
    fn default() -> Self {
        Self { checking: true, installed: false, connected: false, mode: "warp".to_owned(), error: String::new() }
    }
}

impl WarpState {
    pub fn from_json(value: &Value) -> Self {
        if value.is_null() {
            return Self { checking: false, ..Self::default() };
        }
        Self {
            checking: false,
            installed: value.get("installed").and_then(Value::as_bool).unwrap_or(false),
            connected: value.get("connected").and_then(Value::as_bool).unwrap_or(false),
            mode: value.get("mode").and_then(Value::as_str).unwrap_or("warp").to_owned(),
            error: value.get("error").and_then(Value::as_str).unwrap_or("").to_owned(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsView {
    pub language: Lang,
    pub theme: ThemeMode,
    pub autostart: bool,
    pub hotkey: String,
    pub reconnect_mode: String,
    pub zte_host: String,
    pub zte_user: String,
    pub zte_pass_set: bool,
    pub router_fallback_url: String,
    pub router_fallback_method: String,
    pub router_fallback_user: String,
    pub router_fallback_pass_set: bool,
}

impl Default for SettingsView {
    fn default() -> Self {
        Self {
            language: Lang::Th,
            theme: ThemeMode::Light,
            autostart: false,
            hotkey: "Ctrl+Alt+I".to_owned(),
            reconnect_mode: "huawei_wan".to_owned(),
            zte_host: "192.168.1.1".to_owned(),
            zte_user: String::new(),
            zte_pass_set: false,
            router_fallback_url: String::new(),
            router_fallback_method: "POST".to_owned(),
            router_fallback_user: String::new(),
            router_fallback_pass_set: false,
        }
    }
}

impl SettingsView {
    pub fn from_map(map: &Map<String, Value>, default_gateway: &str) -> Self {
        let s = |key: &str, fallback: &str| map.get(key).and_then(Value::as_str).unwrap_or(fallback).to_owned();
        let b = |key: &str| map.get(key).and_then(Value::as_bool).unwrap_or(false);
        let zte_host = match map.get(keys::ROUTER_HOST).and_then(Value::as_str).unwrap_or("") {
            "" => default_gateway.to_owned(),
            host => host.to_owned(),
        };
        let method = match s(keys::FALLBACK_METHOD, "POST").to_ascii_uppercase().as_str() {
            "GET" => "GET".to_owned(),
            _ => "POST".to_owned(),
        };
        Self {
            language: Lang::from_setting(&s(keys::LANGUAGE, "th")),
            theme: ThemeMode::from_setting(&s(keys::THEME, "light")),
            autostart: b(keys::AUTOSTART),
            hotkey: match s(keys::HOTKEY, "Ctrl+Alt+I") {
                empty if empty.trim().is_empty() => "Ctrl+Alt+I".to_owned(),
                other => other,
            },
            reconnect_mode: s(keys::RECONNECT_MODE, "huawei_wan"),
            zte_host,
            zte_user: s(keys::ROUTER_USER, ""),
            zte_pass_set: b("zte_pass_set"),
            router_fallback_url: s(keys::FALLBACK_URL, ""),
            router_fallback_method: method,
            router_fallback_user: s(keys::FALLBACK_USER, ""),
            router_fallback_pass_set: b("router_fallback_pass_set"),
        }
    }

    pub fn has_router_creds(&self) -> bool {
        !self.zte_user.trim().is_empty() && self.zte_pass_set
    }

    pub fn uses_router_session(&self) -> bool {
        is_router_session_mode(&self.reconnect_mode)
    }
}

#[derive(Debug, Clone)]
pub struct SettingsDraft {
    pub language: Lang,
    pub theme: ThemeMode,
    pub autostart: bool,
    pub hotkey: String,
    pub reconnect_mode: String,
    pub zte_host: String,
    pub zte_user: String,
    pub zte_pass: String,
    pub clear_zte_pass: bool,
    pub router_fallback_url: String,
    pub router_fallback_method: String,
    pub router_fallback_user: String,
    pub router_fallback_pass: String,
    pub clear_fallback_pass: bool,
    pub recording_hotkey: bool,
    pub advanced_open: bool,
    pub saving: bool,
    pub scanning_upnp: bool,
    pub error: String,
}

impl SettingsDraft {
    pub fn from_settings(s: &SettingsView) -> Self {
        Self {
            language: s.language,
            theme: s.theme,
            autostart: s.autostart,
            hotkey: s.hotkey.clone(),
            reconnect_mode: s.reconnect_mode.clone(),
            zte_host: s.zte_host.clone(),
            zte_user: s.zte_user.clone(),
            zte_pass: String::new(),
            clear_zte_pass: false,
            router_fallback_url: s.router_fallback_url.clone(),
            router_fallback_method: s.router_fallback_method.clone(),
            router_fallback_user: s.router_fallback_user.clone(),
            router_fallback_pass: String::new(),
            clear_fallback_pass: false,
            recording_hotkey: false,
            advanced_open: false,
            saving: false,
            scanning_upnp: false,
            error: String::new(),
        }
    }

    /// Build minimal settings payload so unchanged DPAPI secrets and `auto_login` state are preserved.
    pub fn to_updates(&self, current: &SettingsView) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert(keys::LANGUAGE.into(), Value::String(self.language.as_str().to_owned()));
        map.insert(keys::THEME.into(), Value::String(self.theme.as_str().to_owned()));
        map.insert(keys::AUTOSTART.into(), Value::Bool(self.autostart));
        let hotkey = self.hotkey.trim();
        map.insert(
            keys::HOTKEY.into(),
            Value::String(if hotkey.is_empty() { "Ctrl+Alt+I".to_owned() } else { hotkey.to_owned() }),
        );
        map.insert(keys::RECONNECT_MODE.into(), Value::String(self.reconnect_mode.clone()));

        let host = self.zte_host.trim();
        let resolved_host = if host.is_empty() { "192.168.1.1" } else { host };
        if resolved_host != current.zte_host {
            map.insert(keys::ROUTER_HOST.into(), Value::String(resolved_host.to_owned()));
        }
        let user = self.zte_user.trim();
        if user != current.zte_user {
            map.insert(keys::ROUTER_USER.into(), Value::String(user.to_owned()));
        }
        if !self.zte_pass.is_empty() {
            map.insert(keys::ROUTER_PASS.into(), Value::String(self.zte_pass.clone()));
        } else if self.clear_zte_pass {
            map.insert(keys::ROUTER_PASS.into(), Value::String(String::new()));
            map.insert("clear_zte_pass".into(), Value::Bool(true));
        }

        map.insert(keys::FALLBACK_URL.into(), Value::String(self.router_fallback_url.trim().to_owned()));
        map.insert(keys::FALLBACK_METHOD.into(), Value::String(self.router_fallback_method.clone()));
        map.insert(keys::FALLBACK_USER.into(), Value::String(self.router_fallback_user.trim().to_owned()));
        if !self.router_fallback_pass.is_empty() {
            map.insert(keys::FALLBACK_PASS.into(), Value::String(self.router_fallback_pass.clone()));
        } else if self.clear_fallback_pass {
            map.insert(keys::FALLBACK_PASS.into(), Value::String(String::new()));
            map.insert("clear_router_fallback_pass".into(), Value::Bool(true));
        }
        map
    }
}

#[derive(Default)]
pub struct CaptchaState {
    pub loading: bool,
    pub texture: Option<TextureHandle>,
    pub image_size: [f32; 2],
    pub input: String,
    pub error: String,
    pub submitting: bool,
    pub focus_input: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveView {
    #[default]
    Home,
    Captcha,
    Settings,
    History,
}

pub struct UiState {
    pub lang: Lang,
    pub theme: ThemeMode,
    pub settings: SettingsView,
    pub default_gateway: String,
    pub ip: IpState,
    pub warp: WarpState,
    pub warp_busy: bool,
    pub router: RouterStatus,
    pub router_auto_login_busy: bool,
    pub router_logout_busy: bool,
    pub history: Vec<HistoryRow>,
    pub changing: bool,
    pub change_phase: Option<Phase>,
    pub change_started_at: Option<Instant>,
    pub outcome: Option<Outcome>,
    pub banner: Banner,
    pub copy_feedback_until: Option<Instant>,
    pub refresh_spin_start: Option<Instant>,
    pub ip_refresh_busy: bool,
    pub view: ActiveView,
    pub dialog_anim: f32,
    pub confirm_clear_open: bool,
    pub pending_method: Option<String>,
    pub captcha: CaptchaState,
    pub draft: SettingsDraft,
    pub closing: bool,
}

impl UiState {
    pub fn from_snapshot(snap: AppSnapshot) -> Self {
        let settings = SettingsView::from_map(&snap.settings, &snap.default_gateway);
        let banner = if snap.hotkey_error.is_empty() {
            Banner::default()
        } else {
            Banner { text: snap.hotkey_error, is_error: true }
        };
        let draft = SettingsDraft::from_settings(&settings);
        let change_started_at = snap.changing.then(Instant::now);
        Self {
            lang: settings.language,
            theme: settings.theme,
            settings,
            default_gateway: snap.default_gateway,
            ip: IpState::default(),
            warp: WarpState::default(),
            warp_busy: false,
            router: snap.router,
            router_auto_login_busy: false,
            router_logout_busy: false,
            history: snap.history,
            changing: snap.changing,
            change_phase: snap.changing.then_some(Phase::Starting),
            change_started_at,
            outcome: None,
            banner,
            copy_feedback_until: None,
            refresh_spin_start: None,
            ip_refresh_busy: false,
            view: ActiveView::Home,
            dialog_anim: 0.0,
            confirm_clear_open: false,
            pending_method: None,
            captcha: CaptchaState::default(),
            draft,
            closing: false,
        }
    }

    pub fn apply_settings(&mut self, map: &Map<String, Value>) {
        self.settings = SettingsView::from_map(map, &self.default_gateway);
        self.lang = self.settings.language;
        self.theme = self.settings.theme;
        self.draft = SettingsDraft::from_settings(&self.settings);
    }

    pub const fn stage_tint(&self) -> StageTint {
        if self.changing {
            return StageTint::Busy;
        }
        match self.outcome {
            Some(Outcome::Changed) => StageTint::Done,
            Some(Outcome::Error) => StageTint::Error,
            Some(Outcome::Same) | None => StageTint::Idle,
        }
    }

    pub const fn stage_title_key(&self) -> &'static str {
        if self.changing {
            return "state_busy";
        }
        match self.outcome {
            Some(Outcome::Changed) => "state_done",
            Some(Outcome::Same) => "state_same",
            Some(Outcome::Error) => "state_error",
            None => "state_ready",
        }
    }

    pub fn set_banner(&mut self, text: impl Into<String>, is_error: bool) {
        self.banner = Banner { text: text.into(), is_error };
    }

    pub fn open_view(&mut self, view: ActiveView) {
        if self.view != view {
            self.view = view;
            self.dialog_anim = 0.0;
        }
        if view == ActiveView::Settings {
            self.draft = SettingsDraft::from_settings(&self.settings);
        }
    }

    pub const fn close_view(&mut self) {
        self.draft.recording_hotkey = false;
        self.view = ActiveView::Home;
        self.dialog_anim = 0.0;
    }

    pub fn elapsed_change_secs(&self) -> f32 {
        self.change_started_at.map_or(0.0, |t| t.elapsed().as_secs_f32())
    }
}
