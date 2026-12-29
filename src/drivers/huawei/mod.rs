//! Huawei HG8045X6-12 (AIS) session manager: login, keep-alive, WAN reconnect and reboot.
//!
//! The login mirrors `LoginSubmit()` in the router's own login.asp:
//!   1. `GET  /getCheckCode.cgi`       -> 1-bpp BMP captcha
//!   2. `POST /asp/GetRandCount.asp`   -> one-time token
//!   3. `POST /login.cgi?&CheckCodeErrFile=login.asp`
//!
//! The WAN reconnect mirrors `OnConnectionControlButton()` on the WAN Information page. The page hides that button
//! while the WAN is AlwaysOn, but firmware V5R022C00S181 obeys it: tested live on 2026-12-29, about 20 s. The reboot
//! mirrors `ResetONT()` behind the Reboot button on /CustomApp/mainpage_new.asp.

pub mod captcha;
mod client;
mod parse;

pub use crate::router::WanReport;
pub use client::{Client, HuaweiError, Pace};
pub use parse::{LoginState, WanInfo};

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

use crate::router::{Mode, Reply, RouterSession, RouterStatus, clean_host};
use crate::{lock, log};

struct Inner {
    client: Option<Client>,
    captcha_ready: bool,
}

/// Keeps one logged-in session alive, and logs in again by itself when it ends.
///
/// Note on lock ordering: `inner` is held across router HTTP operations, including the `on_status` callback passed
/// to [`RouterSession::reconnect`]. Callbacks MUST NOT synchronously call back into `Session` methods that lock
/// `inner` (`captcha`, `login`, `auto_login`, `logout`, `wan_info`, `wan_ip`, `connect_wan`, `expired`).
/// [`Session::status_typed`] and [`Session::auto_blocked`] never lock `inner`.
pub struct Session {
    pace: Pace,
    inner: Mutex<Inner>,
    /// Readable while a long operation holds `inner`.
    current: Mutex<Option<(String, Arc<AtomicBool>)>>,
    /// Guards writes to `auto_blocked` and `auto_gen` (never held across I/O).
    auto_state: Mutex<()>,
    /// Set after one refused automatic login, so that it can never cause a lockout.
    auto_blocked: AtomicBool,
    /// Incremented whenever automatic login is reset, preventing a stale refusal from re-blocking new credentials.
    auto_gen: AtomicU64,
    _stop: Mutex<Option<Sender<()>>>,
}

impl Session {
    pub fn start(pace: Pace, on_expired: impl Fn() + Send + 'static) -> Arc<Self> {
        let (stop, stopped) = channel::<()>();
        let session = Arc::new(Self {
            pace,
            inner: Mutex::new(Inner { client: None, captcha_ready: false }),
            current: Mutex::default(),
            auto_state: Mutex::default(),
            auto_blocked: AtomicBool::new(false),
            auto_gen: AtomicU64::new(0),
            _stop: Mutex::new(Some(stop)),
        });
        let weak = Arc::downgrade(&session);
        thread::spawn(move || {
            while stopped.recv_timeout(pace.keepalive) == Err(RecvTimeoutError::Timeout) {
                let Some(session) = weak.upgrade() else { return };
                if session.expired() {
                    log!("huawei: session expired");
                    on_expired();
                }
            }
        });
        session
    }

    /// Signal the keep-alive thread to exit immediately. Safe to call more than once.
    pub fn stop(&self) {
        let _ = lock(&self._stop).take();
    }

    /// Send the heartbeat; true when it shows that the session has ended.
    pub fn expired(&self) -> bool {
        let mut inner = lock(&self.inner);
        inner.client.as_mut().filter(|c| c.logged_in()).is_some_and(|client| matches!(client.heartbeat(), Ok(false))) // on a network hiccup keep the session
    }

    fn client<'a>(&self, inner: &'a mut MutexGuard<Inner>, host: &str) -> &'a mut Client {
        let host = clean_host(host);
        if inner.client.as_ref().is_some_and(|c| c.host != host) {
            if let Some(mut old) = inner.client.take() {
                old.logout();
            }
            inner.captcha_ready = false;
            self.reset_auto_login();
        }
        inner.client.get_or_insert_with(|| {
            let client = Client::new(&host, self.pace);
            *lock(&self.current) = Some((host, client.logged_in_flag()));
            client
        })
    }

    /// A fresh captcha image, unless one more failed login would lock the router.
    fn fetch_captcha(&self, inner: &mut MutexGuard<Inner>, host: &str) -> Result<Vec<u8>, HuaweiError> {
        inner.captcha_ready = false;
        let client = self.client(inner, host);
        let state = client.login_state()?;
        if state.lock_seconds > 0 {
            return Err(HuaweiError::Refused(format!("เราเตอร์ล็อกการล็อกอินอยู่ อีก {} วินาที", state.lock_seconds)));
        }
        if state.lock_after.saturating_sub(state.failures) <= 1 {
            return Err(HuaweiError::Refused("เหลือโอกาสครั้งสุดท้ายก่อนเราเตอร์ล็อก จึงหยุดไว้ก่อน กรุณาตรวจสอบรหัสผ่าน".into()));
        }
        let image = client.fetch_captcha()?;
        inner.captcha_ready = true;
        Ok(image)
    }

    fn login_with(
        &self,
        inner: &mut MutexGuard<Inner>,
        host: &str,
        user: &str,
        pass: &str,
        code: &str,
    ) -> Result<(), HuaweiError> {
        let client = self.client(inner, host);
        client.login(user, pass, code)?;
        self.reset_auto_login();
        log!("huawei: logged in");
        Ok(())
    }

    /// Whether automatic login is currently paused after a refusal from the router.
    pub fn auto_blocked(&self) -> bool {
        self.auto_blocked.load(SeqCst)
    }

    /// Allow the automatic login again, after the user changed the saved account.
    pub fn reset_auto_login(&self) {
        let _guard = lock(&self.auto_state);
        self.auto_gen.fetch_add(1, SeqCst);
        self.auto_blocked.store(false, SeqCst);
    }

    fn block_auto_if_gen(&self, expected_gen: u64) -> bool {
        let _guard = lock(&self.auto_state);
        if self.auto_gen.load(SeqCst) == expected_gen {
            self.auto_blocked.store(true, SeqCst);
            true
        } else {
            false
        }
    }

    /// Log in with the saved account, reading the captcha. The error says why the user has to do it.
    pub fn auto_login(&self, host: &str, user: &str, pass: &str) -> Result<(), String> {
        if user.is_empty() || pass.is_empty() {
            return Err("ยังไม่ได้บันทึกบัญชีเราเตอร์ในตั้งค่า".into());
        }
        let mut inner = lock(&self.inner);
        // Resolve the client first so switching to a genuinely different host clears any prior host's block.
        self.client(&mut inner, host);
        if self.auto_blocked.load(SeqCst) {
            return Err("หยุดล็อกอินอัตโนมัติไว้ เพราะเราเตอร์ไม่รับรหัสครั้งก่อน \
                        กรุณาตรวจสอบบัญชีเราเตอร์หรือกรอก Validate Code เอง"
                .into());
        }
        let auto_gen = self.auto_gen.load(SeqCst);
        let mut reason = "อ่าน Validate Code อัตโนมัติไม่ได้ กรุณากรอกเอง".to_owned();
        for _ in 0..3 {
            let image = self.fetch_captcha(&mut inner, host).map_err(|e| e.message(host))?;
            inner.captcha_ready = false;
            let Some(code) = captcha::read(&image) else { continue };
            match self.login_with(&mut inner, host, user, pass, &code) {
                Ok(()) => return Ok(()),
                Err(HuaweiError::LoginRefused) => {
                    if self.block_auto_if_gen(auto_gen) {
                        log!("huawei: automatic login refused; stopped trying");
                    } else {
                        log!("huawei: automatic login refused for superseded account; block skipped");
                    }
                    return Err(HuaweiError::LoginRefused.message(host));
                }
                Err(err) => reason = err.message(host), // the connection failed around the login
            }
        }
        log!("huawei: automatic login failed: {reason}");
        Err(reason)
    }

    /// Recovery: ask for the WAN connection again.
    pub fn connect_wan(&self) -> bool {
        lock(&self.inner).client.as_mut().is_some_and(Client::connect_wan)
    }

    pub fn wan_info(&self) -> Option<WanInfo> {
        lock(&self.inner).client.as_mut()?.wan_info().ok()
    }

    pub fn wan_ip(&self) -> Option<String> {
        self.wan_info().map(|wan| wan.ip)
    }

    /// Typed session status without blocking on `inner`.
    pub fn status_typed(&self, host: &str) -> RouterStatus {
        let current = lock(&self.current);
        let cleaned = clean_host(host);
        let same = current.as_ref().filter(|(known, _)| *known == cleaned);
        RouterStatus {
            host: cleaned,
            logged_in: same.is_some_and(|(_, on)| on.load(SeqCst)),
            auto_blocked: Some(self.auto_blocked.load(SeqCst)),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

impl RouterSession for Session {
    fn status(&self, host: &str) -> Value {
        self.status_typed(host).to_json()
    }

    fn captcha(&self, host: &str) -> Result<String, String> {
        let image = self.fetch_captcha(&mut lock(&self.inner), host).map_err(|e| e.message(host))?;
        Ok(format!("data:image/bmp;base64,{}", STANDARD.encode(image)))
    }

    fn login(&self, host: &str, user: &str, pass: &str, code: &str) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        if !std::mem::take(&mut inner.captcha_ready) {
            return Err("กรุณารีเฟรชรูป Validate Code ก่อน".into());
        }
        self.login_with(&mut inner, host, user, pass, code).map_err(|e| e.message(host))
    }

    fn reconnect(&self, host: &str, mode: Mode, on_status: &dyn Fn(&str, &str)) -> Reply {
        let mut inner = lock(&self.inner);
        let client = self.client(&mut inner, host);
        let result = if mode == Mode::Wan {
            // `reconnect_wan()` begins with `wan_info()`, which already detects 403 / login-form expiry.
            if !client.logged_in() {
                return Reply::NeedLogin("กรุณากรอก Validate Code เพื่อล็อกอินเข้าเราเตอร์ Huawei".into());
            }
            on_status("terminating", "กำลังตัดและต่อ WAN ใหม่บน Huawei HG8045X6...");
            client.reconnect_wan().map(|(report, connected)| {
                if !connected {
                    log!("huawei: connect_wan did not confirm acceptance after disconnect");
                }
                Some(report)
            })
        } else {
            match client.check_session() {
                Ok(false) => return Reply::NeedLogin("กรุณากรอก Validate Code เพื่อล็อกอินเข้าเราเตอร์ Huawei".into()),
                Err(err) => Err(err),
                Ok(true) => {
                    on_status("terminating", "กำลังส่งคำสั่ง Reboot ไปยัง Huawei HG8045X6...");
                    client.reboot().map(|()| None)
                }
            }
        };
        match result {
            Ok(report) => Reply::Sent(report),
            Err(err @ HuaweiError::SessionExpired) => Reply::NeedLogin(err.message(host)),
            Err(err) => Reply::Failed(err.message(host)),
        }
    }

    fn logout(&self) {
        if let Some(client) = lock(&self.inner).client.as_mut() {
            client.logout();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_block_generation_prevents_stale_refusal() {
        let session = Session::start(Pace::default(), || {});
        assert!(!session.auto_blocked());
        let old_gen = session.auto_gen.load(SeqCst);
        session.reset_auto_login();
        assert!(!session.block_auto_if_gen(old_gen));
        assert!(!session.auto_blocked());

        let cur_gen = session.auto_gen.load(SeqCst);
        assert!(session.block_auto_if_gen(cur_gen));
        assert!(session.auto_blocked());
        assert_eq!(session.status_typed("http://192.168.1.1/").host, "192.168.1.1");
        assert_eq!(session.status_typed("192.168.1.1").auto_blocked, Some(true));

        session.reset_auto_login();
        assert!(!session.auto_blocked());
        session.stop();
    }
}
