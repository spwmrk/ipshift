//! The program without its window: coordinates routers, IP checks, history, settings and the hotkey.

use std::net::{TcpStream, ToSocketAddrs};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::hotkey::Hotkeys;
use crate::huawei::{self, WanInfo, WanReport};
pub use crate::router::RouterStatus;
use crate::router::{Mode, Reply, RouterSession, clean_host};
use crate::storage::{Entry, HistoryRow, Settings, Storage, keys};
use crate::trace::{self, Trace};
use crate::{lock, log, upnp, warp, win, zte};

const MAX_ROUNDS: u32 = 3;
const SHUTDOWN_RECOVERY_TIMEOUT: Duration = Duration::from_secs(480);
// Sessions ending sooner were likely taken over by a browser; avoid fighting it.
const NATURAL_SESSION_AGE: Duration = Duration::from_secs(240);
const PROBE_TIMEOUT: Duration = Duration::from_millis(2500);
const MAX_PROBES_IN_FLIGHT: usize = 4;

const FLAG_RUNNING: u8 = 1 << 0;
const FLAG_CLOSING: u8 = 1 << 1;

const BUSY_ERROR: &str = "กำลังดำเนินการเปลี่ยน IP อยู่ กรุณารอให้เสร็จก่อน";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Requesting,
    Terminating,
    WaitingIp,
    Done,
    Error,
    NeedLogin,
    UpnpMissing,
}

impl Phase {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Requesting => "requesting",
            Self::Terminating => "terminating",
            Self::WaitingIp => "waiting_ip",
            Self::Done => "done",
            Self::Error => "error",
            Self::NeedLogin => "zte_auth_required",
            Self::UpnpMissing => "upnp_missing",
        }
    }

    fn from_legacy(phase: &str) -> Self {
        match phase {
            "starting" => Self::Starting,
            "terminating" => Self::Terminating,
            "waiting_ip" => Self::WaitingIp,
            "done" => Self::Done,
            "error" => Self::Error,
            "zte_auth_required" => Self::NeedLogin,
            "upnp_missing" => Self::UpnpMissing,
            _ => Self::Requesting,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressEvent {
    pub phase: Phase,
    pub message: String,
    pub changing: bool,
    pub ip: Option<String>,
    pub changed: Option<bool>,
    pub elapsed: Option<f64>,
    pub rounds: Option<u32>,
    pub pending_method: Option<String>,
}

impl ProgressEvent {
    pub fn to_json(&self) -> Value {
        let mut obj = json!({
            "phase": self.phase.as_str(),
            "message": self.message,
            "changing": self.changing,
        });
        if self.phase == Phase::Done || self.changed.is_some() {
            obj["changed"] = json!(self.changed);
        }
        if let Some(ip) = &self.ip {
            obj["ip"] = json!(ip);
        }
        if let Some(elapsed) = self.elapsed {
            obj["elapsed"] = json!(elapsed);
        }
        if let Some(rounds) = self.rounds {
            obj["rounds"] = json!(rounds);
        }
        if let Some(method) = &self.pending_method {
            obj["pending_method"] = json!(method);
        }
        obj
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    Progress(ProgressEvent),
    IpUpdate(Trace),
    HistoryAdded(HistoryRow),
    RouterUpdate(RouterStatus),
    WarpUpdate(Value),
}

impl AppEvent {
    pub fn to_legacy(&self) -> (&'static str, Value) {
        match self {
            Self::Progress(ev) => ("progress", ev.to_json()),
            Self::IpUpdate(trace) => ("ip_update", trace.to_json()),
            Self::HistoryAdded(row) => ("history_added", row.to_json()),
            Self::RouterUpdate(status) => ("zte_update", status.to_json()),
            Self::WarpUpdate(status) => ("warp_update", status.clone()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppSnapshot {
    pub router: RouterStatus,
    pub default_gateway: String,
    pub settings: Map<String, Value>,
    pub hotkey_error: String,
    pub history: Vec<HistoryRow>,
    pub changing: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub poll: Duration,
    pub reboot_down: Duration,
    pub reboot_up: Duration,
    pub wan_up: Duration,
    pub wan_retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            poll: Duration::from_millis(250),
            reboot_down: Duration::from_secs(60),
            reboot_up: Duration::from_secs(300),
            wan_up: Duration::from_secs(40),
            wan_retry: Duration::from_secs(20),
        }
    }
}

type Emit = Arc<dyn Fn(AppEvent) + Send + Sync>;

pub struct Env {
    pub data_dir: PathBuf,
    pub emit: Emit,
    pub probe: Arc<dyn Fn(Duration) -> Trace + Send + Sync>,
    pub reachable: Box<dyn Fn(&str) -> bool + Send + Sync>,
    pub timing: Timing,
    pub pace: huawei::Pace,
    pub hotkey: bool,
}

impl Env {
    pub fn new(data_dir: PathBuf, emit: impl Fn(&str, &Value) + Send + Sync + 'static) -> Self {
        Self::with_events(data_dir, move |event| {
            let (name, payload) = event.to_legacy();
            emit(name, &payload);
        })
    }

    pub fn with_events(data_dir: PathBuf, emit: impl Fn(AppEvent) + Send + Sync + 'static) -> Self {
        Self {
            data_dir,
            emit: Arc::new(emit),
            probe: Arc::new(trace::check),
            reachable: Box::new(router_reachable),
            timing: Timing::default(),
            pace: huawei::Pace::default(),
            hotkey: true,
        }
    }
}

fn router_reachable(host: &str) -> bool {
    let host = clean_host(host);
    let address = if host.contains(':') { host } else { format!("{host}:80") };
    let Some(address) = address.to_socket_addrs().ok().and_then(|mut found| found.next()) else { return false };
    TcpStream::connect_timeout(&address, Duration::from_millis(800)).is_ok()
}

enum Stop {
    NeedLogin(String),
    NoUpnp(String),
    Error(String),
}

struct Done {
    trace: Trace,
    rounds: u32,
    redialled: Option<bool>,
    pending_wan_check: bool,
}

struct RunGuard<'a>(&'a App);

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.post_reboot.store(false, SeqCst);
        self.0.run_state.fetch_and(!FLAG_RUNNING, SeqCst);
    }
}

pub struct App {
    env: Env,
    pub storage: Storage,
    pub huawei: Arc<huawei::Session>,
    zte: Arc<zte::Session>,
    hotkeys: OnceLock<Hotkeys>,
    hotkey_error: Mutex<String>,
    /// Bitflags (`FLAG_RUNNING`, `FLAG_CLOSING`) closing the TOCTOU window between `change_ip` and `shutdown`.
    run_state: AtomicU8,
    /// True only after a reboot command succeeded and the router has confirmed going offline.
    post_reboot: AtomicBool,
    last_ip: Mutex<String>,
    upnp_devices: Mutex<Vec<Value>>,
}

impl App {
    pub fn start(env: Env) -> Result<Arc<Self>, String> {
        let storage = Storage::open(&env.data_dir)?;
        let app = Arc::new_cyclic(|weak: &Weak<Self>| {
            let expired = |weak: Weak<Self>| {
                move || {
                    if let Some(app) = weak.upgrade() {
                        app.publish_router();
                        if app.huawei.session_age().is_some_and(|age| age >= NATURAL_SESSION_AGE) {
                            app.prelogin("session expired");
                        }
                    }
                }
            };
            Self {
                storage,
                huawei: huawei::Session::start(env.pace, expired(weak.clone())),
                zte: zte::Session::start(expired(weak.clone())),
                hotkeys: OnceLock::new(),
                hotkey_error: Mutex::default(),
                run_state: AtomicU8::new(0),
                post_reboot: AtomicBool::new(false),
                last_ip: Mutex::default(),
                upnp_devices: Mutex::default(),
                env,
            }
        });
        if app.env.hotkey {
            let weak = Arc::downgrade(&app);
            let (hotkeys, registered) = Hotkeys::start(app.storage.settings().hotkey(), move || {
                if let Some(app) = weak.upgrade() {
                    app.change_ip("");
                }
            });
            *lock(&app.hotkey_error) = registered.err().unwrap_or_default();
            let _ = app.hotkeys.set(hotkeys);
        }
        log!("started, version {}", env!("CARGO_PKG_VERSION"));
        app.prelogin("startup");
        Ok(app)
    }

    fn prelogin(self: &Arc<Self>, why: &'static str) {
        let settings = self.storage.settings();
        if !settings.reconnect_mode().starts_with("huawei")
            || settings.router_user().is_empty()
            || settings.router_pass().is_empty()
            || self.huawei.auto_blocked()
        {
            return;
        }
        let app = self.clone();
        thread::spawn(move || {
            let host = Self::host(&settings);
            if app.is_changing() || app.is_closing() || app.huawei.status_typed(&host).logged_in {
                return;
            }
            let started = Instant::now();
            match app.huawei.auto_login(&host, settings.router_user(), settings.router_pass()) {
                Ok(()) => log!("prelogin ({why}): ready in {:.1}s", started.elapsed().as_secs_f32()),
                Err(err) => log!("prelogin ({why}): failed in {:.1}s: {err}", started.elapsed().as_secs_f32()),
            }
            app.publish_router();
        });
    }

    pub fn is_changing(&self) -> bool {
        self.run_state.load(SeqCst) & FLAG_RUNNING != 0
    }

    fn is_closing(&self) -> bool {
        self.run_state.load(SeqCst) & FLAG_CLOSING != 0
    }

    fn try_start_run(&self) -> Result<(), &'static str> {
        match self.run_state.compare_exchange(0, FLAG_RUNNING, SeqCst, SeqCst) {
            Ok(_) => Ok(()),
            Err(state) if state & FLAG_CLOSING != 0 => Err("กำลังปิดโปรแกรม"),
            Err(_) => Err("กำลังดำเนินการเปลี่ยน IP อยู่แล้ว"),
        }
    }

    /// Finish active recovery so the WAN is never left disconnected, then log out and stop keep-alive.
    pub fn shutdown(&self) {
        self.run_state.fetch_or(FLAG_CLOSING, SeqCst);
        let deadline = Instant::now() + SHUTDOWN_RECOVERY_TIMEOUT;
        while self.is_changing() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        if self.is_changing() {
            log!("shutdown: timed out waiting for active recovery; skipping logout");
        } else {
            self.huawei.logout();
            self.zte.logout();
        }
        self.huawei.stop();
        log!("closed");
    }

    fn session(&self, method: &str) -> &dyn RouterSession {
        if method.starts_with("huawei") { &*self.huawei } else { &*self.zte }
    }

    fn host(settings: &Settings) -> String {
        match settings.router_host() {
            "" => win::default_gateway(),
            host => host.to_owned(),
        }
    }

    pub fn router_status_typed(&self) -> RouterStatus {
        let settings = self.storage.settings();
        let host = Self::host(&settings);
        if settings.reconnect_mode().starts_with("huawei") {
            self.huawei.status_typed(&host)
        } else {
            let status = self.zte.status(&host);
            RouterStatus {
                host: status.get("host").and_then(Value::as_str).unwrap_or(&host).to_owned(),
                logged_in: status.get("logged_in").and_then(Value::as_bool).unwrap_or(false),
                auto_blocked: None,
            }
        }
    }

    pub fn router_status(&self) -> Value {
        self.router_status_typed().to_json()
    }

    fn publish_router(&self) -> Value {
        let status = self.router_status_typed();
        let value = status.to_json();
        (self.env.emit)(AppEvent::RouterUpdate(status));
        value
    }

    pub fn captcha(&self) -> Value {
        let settings = self.storage.settings();
        let host = Self::host(&settings);
        match self.session(settings.reconnect_mode()).captcha(&host) {
            Ok(url) => json!({ "ok": true, "image_data_url": url, "host": host }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }

    pub fn login(&self, code: &str) -> Value {
        if self.is_changing() {
            return json!({ "ok": false, "error": BUSY_ERROR, "zte": self.router_status() });
        }
        let settings = self.storage.settings();
        let session = self.session(settings.reconnect_mode());
        let result = session.login(&Self::host(&settings), settings.router_user(), settings.router_pass(), code.trim());
        let status = self.publish_router();
        match result {
            Ok(()) => json!({ "ok": true, "zte": status }),
            Err(error) => json!({ "ok": false, "error": error, "zte": status }),
        }
    }

    pub fn auto_login(&self) -> Value {
        if self.is_changing() {
            return json!({ "ok": false, "error": BUSY_ERROR, "zte": self.router_status() });
        }
        let settings = self.storage.settings();
        let result = if settings.reconnect_mode().starts_with("huawei") {
            self.huawei.auto_login(&Self::host(&settings), settings.router_user(), settings.router_pass())
        } else {
            Err("โหมดนี้ไม่รองรับล็อกอินอัตโนมัติ".to_owned())
        };
        let status = self.publish_router();
        json!({ "ok": result.is_ok(), "error": result.err().unwrap_or_default(), "zte": status })
    }

    pub fn logout(&self) -> Value {
        if self.is_changing() {
            return json!({ "ok": false, "error": BUSY_ERROR, "zte": self.router_status() });
        }
        self.session(self.storage.settings().reconnect_mode()).logout();
        json!({ "ok": true, "zte": self.publish_router() })
    }

    pub fn check_ip(&self) -> Value {
        let trace = (self.env.probe)(Duration::from_secs(5));
        if trace.ok() {
            trace.ip.clone_into(&mut lock(&self.last_ip));
        }
        trace.to_json()
    }

    pub fn quick_snapshot(&self) -> AppSnapshot {
        AppSnapshot {
            router: self.router_status_typed(),
            default_gateway: win::default_gateway(),
            settings: self.public_settings(),
            hotkey_error: lock(&self.hotkey_error).clone(),
            history: self.storage.history_rows(100),
            changing: self.is_changing(),
        }
    }

    pub fn state(&self) -> Value {
        let (ip, warp) = thread::scope(|s| {
            let warp = s.spawn(warp::status);
            (self.check_ip(), warp.join().unwrap_or(Value::Null))
        });
        let snap = self.quick_snapshot();
        json!({
            "ip": ip,
            "warp": warp,
            "zte": snap.router.to_json(),
            "upnp_devices": *lock(&self.upnp_devices),
            "default_gateway": snap.default_gateway,
            "settings": snap.settings,
            "hotkey_error": snap.hotkey_error,
            "history": snap.history.into_iter().map(|r| r.to_json()).collect::<Vec<_>>(),
            "changing": snap.changing,
        })
    }

    fn public_settings(&self) -> Map<String, Value> {
        let mut settings = self.storage.settings().public();
        settings.insert(keys::AUTOSTART.into(), json!(win::autostart_enabled()));
        settings
    }

    pub fn update_settings(&self, updates: &Map<String, Value>) -> Value {
        let mut errors = Vec::new();
        let before = self.storage.settings();
        let old_host = Self::host(&before);
        let old_user = before.router_user().to_owned();
        let old_pass_set = !before.router_pass().is_empty();

        // Refuse changing the router host while a reconnect/recovery flow owns the active router session.
        let mut filtered: Option<Map<String, Value>> = None;
        if self.is_changing()
            && let Some(requested_host) = updates.get(keys::ROUTER_HOST).and_then(Value::as_str)
        {
            let requested_resolved = match requested_host {
                "" => win::default_gateway(),
                host => host.to_owned(),
            };
            if clean_host(&requested_resolved) != clean_host(&old_host) {
                errors.push(BUSY_ERROR.to_owned());
                let mut copy = updates.clone();
                copy.remove(keys::ROUTER_HOST);
                filtered = Some(copy);
            }
        }
        let effective_updates = filtered.as_ref().unwrap_or(updates);

        if let Some(on) = effective_updates.get(keys::AUTOSTART).and_then(Value::as_bool)
            && let Err(err) = win::set_autostart(on)
        {
            errors.push(format!("Auto-start: {err}"));
        }
        if let (Some(hotkey), Some(hotkeys)) =
            (effective_updates.get(keys::HOTKEY).and_then(Value::as_str), self.hotkeys.get())
        {
            let result = hotkeys.update(hotkey.trim());
            errors.extend(result.clone().err());
            *lock(&self.hotkey_error) = result.err().unwrap_or_default();
        }
        let save_result = self.storage.save(effective_updates);
        let saved_ok = save_result.is_ok();
        errors.extend(save_result.err());
        if saved_ok {
            let after = self.storage.settings();
            let host_changed = clean_host(&Self::host(&after)) != clean_host(&old_host);
            let user_changed = after.router_user() != old_user;
            let pass_submitted =
                effective_updates.get(keys::ROUTER_PASS).and_then(Value::as_str).is_some_and(|v| !v.is_empty());
            let pass_cleared = old_pass_set && after.router_pass().is_empty();
            if host_changed || user_changed || pass_submitted || pass_cleared {
                self.huawei.reset_auto_login();
            }
        }
        json!({
            "ok": errors.is_empty(),
            "settings": self.public_settings(),
            "hotkey_error": *lock(&self.hotkey_error),
            "error": errors.join("; "),
        })
    }

    pub fn scan_upnp(&self) -> Value {
        let devices: Vec<Value> =
            upnp::discover(Duration::from_millis(2500)).iter().map(upnp::Service::to_json).collect();
        lock(&self.upnp_devices).clone_from(&devices);
        json!({ "devices": devices, "default_gateway": win::default_gateway() })
    }

    pub fn publish_warp(&self, status: Value) -> Value {
        (self.env.emit)(AppEvent::WarpUpdate(status.clone()));
        status
    }

    pub fn change_ip(self: &Arc<Self>, method: &str) -> Value {
        let settings = self.storage.settings();
        let method = if method.is_empty() { settings.reconnect_mode() } else { method }.to_owned();
        if let Err(error) = self.try_start_run() {
            return json!({ "started": false, "error": error });
        }
        let app = self.clone();
        let started = json!({ "started": true, "method": method });
        thread::spawn(move || app.run(&method, &settings));
        started
    }

    fn emit_progress(&self, event: ProgressEvent) {
        log!("{}: {}", event.phase.as_str(), event.message);
        (self.env.emit)(AppEvent::Progress(event));
    }

    fn progress(&self, phase: Phase, message: &str) {
        self.emit_progress(ProgressEvent {
            phase,
            message: message.to_owned(),
            changing: self.is_changing(),
            ip: None,
            changed: None,
            elapsed: None,
            rounds: None,
            pending_method: None,
        });
    }

    fn run(&self, method: &str, settings: &Settings) {
        let _guard = RunGuard(self);
        self.post_reboot.store(false, SeqCst);
        let started = Instant::now();
        log!("change IP with {method}");
        self.progress(Phase::Starting, "กำลังเริ่มเปลี่ยน IP...");
        let before = (self.env.probe)(PROBE_TIMEOUT);
        let old_ip = if before.ok() { before.ip } else { lock(&self.last_ip).clone() };

        let result = catch_unwind(AssertUnwindSafe(|| self.reconnect(method, settings, &old_ip)))
            .unwrap_or_else(|_| Err(Stop::Error("เกิดข้อผิดพลาดภายในโปรแกรม".into())));

        let elapsed = started.elapsed().as_secs_f64();
        match result {
            Ok(done) => {
                self.finish(method, &old_ip, &done, elapsed);
                if done.pending_wan_check {
                    // Run inside RunGuard so shutdown waits and concurrent runs stay blocked.
                    self.ensure_wan_control_up();
                }
            }
            Err(Stop::NeedLogin(why)) => self.emit_progress(ProgressEvent {
                phase: Phase::NeedLogin,
                message: why,
                changing: false,
                ip: None,
                changed: None,
                elapsed: None,
                rounds: None,
                pending_method: Some(method.to_owned()),
            }),
            Err(Stop::NoUpnp(why)) => self.emit_progress(ProgressEvent {
                phase: Phase::UpnpMissing,
                message: why,
                changing: false,
                ip: None,
                changed: None,
                elapsed: None,
                rounds: None,
                pending_method: None,
            }),
            Err(Stop::Error(why)) if self.is_closing() && self.post_reboot.load(SeqCst) => {
                log!("shutdown: router is rebooting; stopped waiting for internet ({why})");
            }
            Err(Stop::Error(why)) => self.emit_progress(ProgressEvent {
                phase: Phase::Error,
                message: why,
                changing: false,
                ip: None,
                changed: None,
                elapsed: Some(elapsed),
                rounds: None,
                pending_method: None,
            }),
        }
    }

    fn finish(&self, method: &str, old_ip: &str, done: &Done, elapsed: f64) {
        let trace = &done.trace;
        trace.ip.clone_into(&mut lock(&self.last_ip));
        (self.env.emit)(AppEvent::IpUpdate(trace.clone()));
        let entry = Entry {
            ip: &trace.ip,
            previous_ip: old_ip,
            colo: &trace.colo,
            loc: &trace.loc,
            latency_ms: trace.latency_ms,
            duration_sec: elapsed,
            method,
        };
        match self.storage.add_history_row(&entry) {
            Ok(row) => (self.env.emit)(AppEvent::HistoryAdded(row)),
            Err(err) => log!("history: {err}"),
        }

        let changed = (!old_ip.is_empty()).then(|| trace.ip != old_ip);
        let rounds = if done.rounds > 1 { format!(" (ลอง {} รอบ)", done.rounds) } else { String::new() };
        let message = match (changed, done.redialled) {
            (Some(true), _) => format!("ได้ IP ใหม่ {} ใน {elapsed:.1} วินาที{rounds}", trace.ip),
            (None, _) => format!("เชื่อมต่อใหม่สำเร็จใน {elapsed:.1} วินาที IP ปัจจุบัน {}{rounds}", trace.ip),
            (Some(false), Some(true)) => format!("เชื่อมต่อใหม่แล้ว แต่ ISP ยังให้ IP เดิม{rounds}"),
            (Some(false), Some(false)) => format!("ยืนยันไม่ได้ว่าเราเตอร์ตัดการเชื่อมต่อจริง{rounds}"),
            (Some(false), None) => format!("เน็ตกลับมาแล้ว แต่ IP ไม่เปลี่ยน{rounds}"),
        };
        self.emit_progress(ProgressEvent {
            phase: Phase::Done,
            message,
            changing: false,
            ip: Some(trace.ip.clone()),
            changed,
            elapsed: Some(elapsed),
            rounds: Some(done.rounds),
            pending_method: None,
        });
    }

    fn reconnect(&self, method: &str, settings: &Settings, old_ip: &str) -> Result<Done, Stop> {
        let host = Self::host(settings);
        let on_status = |phase: &str, message: &str| self.progress(Phase::from_legacy(phase), message);
        let wait = match method {
            "huawei_wan" => return self.huawei_wan(settings, &host, old_ip),
            "huawei_reboot" => {
                self.ask_huawei(settings, &host, Mode::Reboot)?;
                self.progress(Phase::WaitingIp, "รอเราเตอร์รีบูต...");
                let trace = self.wait_after_reboot(&host, old_ip)?.ok_or_else(no_internet)?;
                return Ok(Done { trace, rounds: 1, redialled: Some(true), pending_wan_check: false });
            }
            "zte_wan" | "zte_reboot" => {
                let mode = if method == "zte_wan" { Mode::Wan } else { Mode::Reboot };
                let reply = self.zte.reconnect(&host, mode, &on_status);
                self.publish_router();
                accepted(reply)?;
                if mode == Mode::Wan { (4, 35) } else { (8, 120) }
            }
            "upnp" => {
                let service = upnp::reconnect(&on_status).map_err(|failure| match failure {
                    upnp::Failure::NoRouter(why) => Stop::NoUpnp(why),
                    upnp::Failure::Refused(why) => Stop::Error(why),
                })?;
                *lock(&self.upnp_devices) = vec![service.to_json()];
                (4, 35)
            }
            "http" => {
                self.progress(Phase::Requesting, "กำลังส่งคำสั่ง HTTP ไปยังเราเตอร์...");
                let get = |key: &str| settings.get(&format!("router_fallback_{key}"));
                upnp::custom_http(get("url"), get("method"), get("user"), get("pass")).map_err(Stop::Error)?;
                (4, 35)
            }
            "dhcp" => {
                self.progress(Phase::Requesting, "กำลังรีนิว DHCP (ipconfig /release & /renew)...");
                upnp::dhcp_renew().map_err(Stop::Error)?;
                (4, 35)
            }
            other => return Err(Stop::Error(format!("ไม่รองรับวิธีเปลี่ยน IP: {other}"))),
        };
        self.progress(Phase::WaitingIp, "รอเราเตอร์ตัดและเชื่อมต่อรับ Public IP ใหม่...");
        thread::sleep(Duration::from_secs(wait.0));
        let trace = self.wait_online(old_ip, Duration::from_secs(wait.1), 8, false).ok_or_else(no_internet)?;
        Ok(Done { trace, rounds: 1, redialled: None, pending_wan_check: false })
    }

    fn ask_huawei(&self, settings: &Settings, host: &str, mode: Mode) -> Result<Option<WanReport>, Stop> {
        let on_status = |phase: &str, message: &str| self.progress(Phase::from_legacy(phase), message);
        let mut reply = self.huawei.reconnect(host, mode, &on_status);
        if matches!(reply, Reply::NeedLogin(_)) {
            self.progress(Phase::Requesting, "กำลังอ่าน Validate Code และล็อกอินให้อัตโนมัติ...");
            reply = match self.huawei.auto_login(host, settings.router_user(), settings.router_pass()) {
                Ok(()) => {
                    self.publish_router();
                    self.huawei.reconnect(host, mode, &on_status)
                }
                Err(why) => Reply::NeedLogin(why),
            };
        }
        self.publish_router();
        accepted(reply)
    }

    fn huawei_wan(&self, settings: &Settings, host: &str, old_ip: &str) -> Result<Done, Stop> {
        let mut best: Option<Done> = None;
        for round in 1..=MAX_ROUNDS {
            let report = match (self.ask_huawei(settings, host, Mode::Wan), best.take()) {
                (Ok(report), earlier) => {
                    best = earlier;
                    report
                }
                (Err(Stop::Error(why)), Some(earlier)) => {
                    log!("round {round} failed: {why}");
                    return Ok(earlier);
                }
                (Err(Stop::NeedLogin(why)), Some(earlier)) => {
                    log!("round {round} needs login: {why}");
                    return Ok(earlier);
                }
                (Err(stop), _) => return Err(stop),
            };
            self.progress(Phase::WaitingIp, "รอเราเตอร์เชื่อมต่อและรับ Public IP ใหม่...");
            let (trace, rebooted) = self.wait_after_wan(settings, host, old_ip)?;
            let same = !old_ip.is_empty() && trace.ip == old_ip;
            let after_info = if same && !rebooted { self.ensure_wan_control_up() } else { None };

            let mut redialled = rebooted || (!old_ip.is_empty() && !same) || report.as_ref().is_some_and(|r| r.dropped);
            if same && !redialled {
                let before = report.map(|r| r.ip_before);
                let after = after_info.map(|wan| wan.ip).or_else(|| self.huawei.wan_ip());
                log!("round {round}: same public IP; WAN {before:?} -> {after:?}, redialled: {redialled}");
                redialled |= after.is_some() && before != after;
            }
            let redialled = redialled || best.as_ref().is_some_and(|b| b.redialled == Some(true));
            let done = Done { trace, rounds: round, redialled: Some(redialled), pending_wan_check: !same && !rebooted };
            if !same || rebooted || round == MAX_ROUNDS || self.is_closing() {
                return Ok(done);
            }
            self.progress(Phase::Terminating, &format!("ยังได้ IP เดิม กำลังลองใหม่ (รอบ {}/{MAX_ROUNDS})...", round + 1));
            best = Some(done);
        }
        unreachable!("the last round returns")
    }

    fn ensure_wan_control_up(&self) -> Option<WanInfo> {
        let started = Instant::now();
        let info = self.huawei.wan_info()?;
        let result = if info.control == "0" {
            log!("huawei: WAN control is still 0 after coming online; sending connect again");
            if !self.huawei.connect_wan() {
                log!("huawei: follow-up connect_wan did not confirm acceptance");
            }
            self.huawei.wan_info().or(Some(info))
        } else {
            Some(info)
        };
        let elapsed = started.elapsed();
        if elapsed >= Duration::from_secs(1) {
            log!("huawei: ensure_wan_control_up took {:.1}s", elapsed.as_secs_f32());
        }
        result
    }

    fn wait_after_wan(&self, settings: &Settings, host: &str, old_ip: &str) -> Result<(Trace, bool), Stop> {
        let timing = self.env.timing;
        if let Some(trace) = self.wait_online(old_ip, timing.wan_up, 3, false) {
            return Ok((trace, false));
        }
        self.progress(Phase::WaitingIp, "เน็ตยังไม่กลับ กำลังสั่งต่อ WAN อีกครั้ง...");
        if !self.huawei.connect_wan() {
            log!("huawei: retry connect_wan did not confirm acceptance");
        }
        if let Some(trace) = self.wait_online(old_ip, timing.wan_retry, 3, false) {
            return Ok((trace, false));
        }
        self.progress(Phase::WaitingIp, "เน็ตยังไม่กลับ กำลัง Reboot เราเตอร์เพื่อกู้การเชื่อมต่อ...");
        self.ask_huawei(settings, host, Mode::Reboot)?;
        let trace = self.wait_after_reboot(host, old_ip)?.ok_or_else(no_internet)?;
        Ok((trace, true))
    }

    fn wait_after_reboot(&self, host: &str, old_ip: &str) -> Result<Option<Trace>, Stop> {
        let deadline = Instant::now() + self.env.timing.reboot_down;
        let mut misses = 0;
        while misses < 2 {
            if Instant::now() > deadline {
                return Err(Stop::Error("เราเตอร์รับคำสั่งแล้วแต่ไม่ได้รีบูต กรุณาลองใหม่".into()));
            }
            thread::sleep(self.env.timing.poll);
            misses = if (self.env.reachable)(host) { 0 } else { misses + 1 };
        }
        // Once the router has gone offline for reboot, shutdown may exit early without leaving WAN disconnected.
        self.post_reboot.store(true, SeqCst);
        self.progress(Phase::WaitingIp, "เราเตอร์กำลังบูต รอเน็ตกลับมา...");
        Ok(self.wait_online(old_ip, self.env.timing.reboot_up, 3, true))
    }

    // Overlap probes up to MAX_PROBES_IN_FLIGHT so a probe hung on a dead WAN does not stall detection.
    fn wait_online(&self, old_ip: &str, limit: Duration, patience: u32, stop_on_close: bool) -> Option<Trace> {
        let poll = self.env.timing.poll;
        let deadline = Instant::now() + limit;
        let (tx, rx) = mpsc::channel::<Trace>();
        let mut next_probe = Instant::now() + poll;
        let mut in_flight = 0usize;
        let mut same = 0;
        loop {
            if stop_on_close && self.is_closing() {
                return None;
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            if now >= next_probe {
                if in_flight < MAX_PROBES_IN_FLIGHT {
                    let (probe, tx) = (self.env.probe.clone(), tx.clone());
                    thread::spawn(move || {
                        let _ = tx.send(probe(PROBE_TIMEOUT));
                    });
                    in_flight += 1;
                }
                next_probe = now + poll;
            }
            if let Ok(trace) = rx.recv_timeout(next_probe.min(deadline).saturating_duration_since(Instant::now())) {
                in_flight -= 1;
                if trace.ok() {
                    same += 1;
                    if trace.ip != old_ip || same >= patience {
                        return Some(trace);
                    }
                }
            }
        }
    }
}

fn accepted(reply: Reply) -> Result<Option<WanReport>, Stop> {
    match reply {
        Reply::Sent(report) => Ok(report),
        Reply::NeedLogin(why) => Err(Stop::NeedLogin(why)),
        Reply::Failed(why) => Err(Stop::Error(why)),
    }
}

fn no_internet() -> Stop {
    Stop::Error("หมดเวลารออินเทอร์เน็ตกลับมา กรุณาตรวจสอบสถานะเราเตอร์".into())
}
