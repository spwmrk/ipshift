//! HTTP session client for Huawei HG8045X6-12 (AIS) firmware V5R022C00S181.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};

use super::WanReport;
use super::parse::{LOGIN_FORM_MARKER, LoginState, WanInfo, find_page_token, is_token, parse_login_state, parse_wan};
use crate::http::{self, HttpError, Request, Response, form_encode};
use crate::log;
use crate::router::clean_host;

const LOGIN_TOKEN_PATH: &str = "/asp/GetRandCount.asp";
const SESSION_TOKEN_PATH: &str = "/html/ssmp/common/GetRandToken.asp";
const HEARTBEAT_PATH: &str = "/html/ssmp/common/refreshTime.asp";
const LOGOUT_ACTION: &str = "/logout.cgi?RequestFile=html/logout.html";
const HOME_PAGE: &str = "/CustomApp/mainpage_new.asp";
const REBOOT_ACTION: &str = "/CustomApp/set.cgi?x=InternetGatewayDevice.X_HW_DEBUG.SMP.DM.ResetBoard\
                             &RequestFile=../CustomApp/mainpage_new.asp";
const WAN_PAGE: &str = "/html/bbsp/waninfo/waninfo.asp";
const WAN_DATA: &str = "/html/bbsp/common/wan_list_cache_wan.asp";
const WAN_ACTION: &str = "/html/bbsp/waninfo/set.cgi?x=InternetGatewayDevice.WANDevice.1.WANConnectionDevice.1\
                          .WANPPPConnection.1&RequestFile=html/bbsp/waninfo/waninfowait.html";

const RETRIES: u32 = 3;
const TIMEOUT: Duration = Duration::from_secs(6);
/// set.cgi on the WAN answers after about 5 s.
const WAN_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub enum HuaweiError {
    /// The router processed the login and refused it, which counts towards its lockout.
    LoginRefused,
    /// An authenticated request proved that the router session is no longer valid.
    SessionExpired,
    Refused(String),
    Http(HttpError),
}
use HuaweiError::{Http, LoginRefused, Refused, SessionExpired};

impl From<HttpError> for HuaweiError {
    fn from(err: HttpError) -> Self {
        Http(err)
    }
}

impl HuaweiError {
    pub(crate) fn message(&self, host: &str) -> String {
        match self {
            LoginRefused => "เราเตอร์ไม่รับการล็อกอิน (รหัสหรือ captcha ไม่ถูกต้อง)".to_owned(),
            SessionExpired => "Session เราเตอร์หมดอายุ กรุณาล็อกอินใหม่".to_owned(),
            Refused(text) => text.clone(),
            Http(err) => format!("เราเตอร์ ({host}) ไม่ตอบ กรุณาลองใหม่ [{err}]"),
        }
    }
}

type Result<T> = std::result::Result<T, HuaweiError>;

/// Timing of the conversation with the router. Tests shorten it.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// Measured on V5R022C00S181: about 1 in 5 back-to-back requests is dropped, none with a gap of 0.15 s or more.
    pub gap: Duration,
    /// Time between "disconnect" and "connect".
    pub wan_off: Duration,
    /// How long to look for the WAN to leave the Connected state.
    pub drop_check: Duration,
    pub keepalive: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            gap: Duration::from_millis(250),
            wan_off: Duration::from_millis(500),
            drop_check: Duration::from_secs(3),
            keepalive: Duration::from_secs(30),
        }
    }
}

/// Ensures `connect_wan()` runs after a disconnect that succeeded or had an ambiguous HTTP failure, even on panic.
struct ConnectGuard<'a> {
    client: &'a mut Client,
    armed: bool,
}

impl<'a> ConnectGuard<'a> {
    fn finish(mut self) -> bool {
        self.armed = false;
        self.client.connect_wan()
    }
}

impl Drop for ConnectGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.client.connect_wan();
        }
    }
}

/// One conversation with the router. Credentials only pass through `login` and are never stored.
pub struct Client {
    pub host: String,
    pace: Pace,
    cookie: String,
    logged_in: Arc<AtomicBool>,
    last_done: Option<Instant>,
}

impl Client {
    pub fn new(host: &str, pace: Pace) -> Self {
        Self { host: clean_host(host), pace, cookie: String::new(), logged_in: Arc::default(), last_done: None }
    }

    pub fn logged_in(&self) -> bool {
        self.logged_in.load(SeqCst)
    }

    pub(crate) fn logged_in_flag(&self) -> Arc<AtomicBool> {
        self.logged_in.clone()
    }

    fn end_session(&mut self) {
        self.logged_in.store(false, SeqCst);
        self.cookie.clear();
    }

    /// One paced request. Only pass `retry` when sending it twice is harmless.
    fn request(
        &mut self,
        method: &str,
        path: &str,
        form: &[(&str, &str)],
        referer: &str,
        retry: bool,
        timeout: Duration,
    ) -> Result<Response> {
        let mut attempt = 1;
        loop {
            if let Some(last) = self.last_done {
                thread::sleep(self.pace.gap.saturating_sub(last.elapsed()));
            }
            let result = self.send(method, path, form, referer, timeout);
            self.last_done = Some(Instant::now());
            match result {
                Err(HttpError::Dropped) if retry && attempt < RETRIES => thread::sleep(self.pace.gap * attempt),
                other => return Ok(other?),
            }
            attempt += 1;
        }
    }

    fn send(
        &mut self,
        method: &str,
        path: &str,
        form: &[(&str, &str)],
        referer: &str,
        timeout: Duration,
    ) -> std::result::Result<Response, HttpError> {
        let url = format!("http://{}{path}", self.host);
        let referer = format!("http://{}{referer}", self.host);
        let body = form_encode(form);
        let mut headers =
            vec![("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) IPShift/2.0"), ("Referer", &*referer)];
        if !self.cookie.is_empty() {
            headers.push(("Cookie", &*self.cookie));
        }
        if method == "POST" {
            headers.push(("Content-Type", "application/x-www-form-urlencoded"));
        }
        let resp = http::send(&Request { method, url: &url, headers: &headers, body: body.as_bytes(), timeout })?;
        let cookie = resp
            .header_all("Set-Cookie")
            .filter_map(|raw| raw.split(';').next())
            .map(str::trim)
            .filter(|pair| pair.len() > 7 && pair.get(..7).is_some_and(|name| name.eq_ignore_ascii_case("cookie=")))
            .last()
            .map(str::to_owned);
        if let Some(cookie) = cookie {
            self.cookie = cookie;
        }
        Ok(resp)
    }

    fn get(&mut self, path: &str) -> Result<Response> {
        self.request("GET", path, &[], "/", true, TIMEOUT)
    }

    /// The failure counter and lock timer in the login page served at "/" (not at /login.asp).
    pub fn login_state(&mut self) -> Result<LoginState> {
        let resp = self.get("/")?;
        if resp.status != 200 {
            return Err(Refused(format!("เปิดหน้าล็อกอินของเราเตอร์ไม่สำเร็จ (HTTP {})", resp.status)));
        }
        parse_login_state(&resp.text())
            .ok_or_else(|| Refused("อ่านจำนวนครั้งที่ล็อกอินผิดไม่ได้ จึงไม่ล็อกอินเพื่อกันเราเตอร์ล็อก".into()))
    }

    pub fn fetch_captcha(&mut self) -> Result<Vec<u8>> {
        let nonce = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_micros() % 1_000_000_000_000);
        let resp = self.get(&format!("/getCheckCode.cgi?&rand={nonce}"))?;
        if resp.status != 200 || resp.body.is_empty() || !resp.body.starts_with(b"BM") {
            return Err(Refused(format!("ดึงรูป captcha ไม่สำเร็จ (HTTP {})", resp.status)));
        }
        Ok(resp.body)
    }

    fn token(&mut self, path: &str) -> Result<String> {
        let resp = self.request("POST", path, &[], "/", true, TIMEOUT)?;
        let text = resp.text();
        if path == SESSION_TOKEN_PATH && (resp.status == 403 || text.contains(LOGIN_FORM_MARKER)) {
            self.end_session();
            return Err(SessionExpired);
        }
        let token = text.trim().to_owned();
        if resp.status != 200 || !is_token(&token) {
            return Err(Refused(format!("ขอ token จากเราเตอร์ไม่สำเร็จ (HTTP {})", resp.status)));
        }
        Ok(token)
    }

    pub fn login(&mut self, username: &str, password: &str, code: &str) -> Result<()> {
        if username.is_empty() || password.is_empty() || code.is_empty() {
            return Err(Refused("กรุณากรอก Username, Password และ captcha ให้ครบ".into()));
        }
        let token = self.token(LOGIN_TOKEN_PATH)?;
        self.end_session();
        self.cookie = "Cookie=body:Language:english:id=-1".into();
        let password = STANDARD.encode(password);
        let form = [
            ("UserName", username),
            ("PassWord", &*password),
            ("Language", "english"),
            ("CheckCode", code),
            ("x.X_HW_Token", &*token),
        ];
        // Never retried: the token and captcha are single-use, and a repeat could count as a failed login.
        match self.request("POST", "/login.cgi?&CheckCodeErrFile=login.asp", &form, "/", false, TIMEOUT) {
            Ok(_) => {}
            Err(Http(HttpError::Dropped)) => {
                self.end_session();
                return Err(Refused("เราเตอร์ตัดการเชื่อมต่อระหว่างล็อกอิน กรุณาลองใหม่".into()));
            }
            Err(err) => {
                self.end_session();
                return Err(err);
            }
        }
        // Do not trust the answer of login.cgi or publish `logged_in` before /index.asp confirms.
        match self.verify_session() {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.end_session();
                Err(LoginRefused)
            }
            Err(err) => {
                self.end_session();
                Err(err)
            }
        }
    }

    fn verify_session(&mut self) -> Result<bool> {
        let resp = self.get("/index.asp")?;
        let alive = resp.status == 200 && !resp.text().contains(LOGIN_FORM_MARKER);
        if alive {
            self.logged_in.store(true, SeqCst);
        } else {
            self.end_session();
        }
        Ok(alive)
    }

    /// The authoritative check: /index.asp answers 403 without a valid session.
    pub fn check_session(&mut self) -> Result<bool> {
        if !self.logged_in() {
            return Ok(false);
        }
        self.verify_session()
    }

    /// The poll that the router's own UI sends. An expired session also gets HTTP 200, so the body decides.
    pub(crate) fn heartbeat(&mut self) -> Result<bool> {
        if !self.logged_in() {
            return Ok(false);
        }
        let resp = self.get(HEARTBEAT_PATH)?;
        match resp.status {
            200 if resp.text().trim() == "1" => Ok(true),
            200 | 403 => {
                self.end_session();
                Ok(false)
            }
            status => Err(Refused(format!("ตรวจสอบสถานะ session ไม่สำเร็จ (HTTP {status})"))),
        }
    }

    /// The `onttoken` hidden field that the page's own forms submit.
    fn page_token(&mut self, path: &str) -> Result<String> {
        let started = Instant::now();
        let resp = self.get(path)?;
        let text = resp.text();
        if resp.status == 403 || text.contains(LOGIN_FORM_MARKER) {
            self.end_session();
            return Err(SessionExpired);
        }
        if resp.status != 200 {
            return Err(Refused(format!("เปิดหน้า {path} ของเราเตอร์ไม่สำเร็จ (HTTP {})", resp.status)));
        }
        let token = match find_page_token(&text) {
            Some(token) => token,
            None => self.token(SESSION_TOKEN_PATH)?,
        };
        let elapsed = started.elapsed();
        if elapsed >= Duration::from_secs(1) {
            log!("huawei: page_token({path}) took {:.1}s", elapsed.as_secs_f32());
        }
        Ok(token)
    }

    pub fn wan_info(&mut self) -> Result<WanInfo> {
        self.wan_info_with(true, TIMEOUT)
    }

    fn wan_info_with(&mut self, retry: bool, timeout: Duration) -> Result<WanInfo> {
        let resp = self.request("GET", WAN_DATA, &[], "/", retry, timeout)?;
        let text = resp.text();
        if resp.status == 403 || text.contains(LOGIN_FORM_MARKER) {
            self.end_session();
            return Err(SessionExpired);
        }
        if resp.status != 200 {
            return Err(Refused("ไม่พบ WAN แบบ PPPoE ที่รองรับ จึงไม่ส่งคำสั่ง กรุณาใช้โหมด Reboot".into()));
        }
        parse_wan(&text).ok_or_else(|| Refused("ไม่พบ WAN แบบ PPPoE ที่รองรับ จึงไม่ส่งคำสั่ง กรุณาใช้โหมด Reboot".into()))
    }

    fn send_wan(&mut self, connect: bool, token: &str) -> Result<u16> {
        let form = [("x.X_HW_ConnectionControl", if connect { "1" } else { "0" }), ("x.X_HW_Token", token)];
        let started = Instant::now();
        let result = self.request("POST", WAN_ACTION, &form, WAN_PAGE, true, WAN_TIMEOUT).map(|r| r.status);
        let command = if connect { "connect" } else { "disconnect" };
        log!("huawei: {command} -> {result:?} in {:.1}s", started.elapsed().as_secs_f32());
        result
    }

    /// Send connect or disconnect; returns the HTTP status. Repeating either one is harmless.
    fn set_wan(&mut self, connect: bool) -> Result<u16> {
        let token = self.page_token(WAN_PAGE)?;
        self.send_wan(connect, &token)
    }

    /// Ask for the connection until the router accepts the command.
    pub(crate) fn connect_wan(&mut self) -> bool {
        for attempt in 0..5 {
            if attempt > 0 {
                thread::sleep(self.pace.gap * 4);
            }
            match self.set_wan(true) {
                Ok(200 | 302) => return true,
                Err(SessionExpired) => return false,
                _ => {}
            }
        }
        false
    }

    /// Drop the PPPoE session and dial again. Returns `(report, connected)`.
    pub(crate) fn reconnect_wan(&mut self) -> Result<(WanReport, bool)> {
        let before = self.wan_info()?; // refuses to go on with an unexpected WAN layout
        let token = self.page_token(WAN_PAGE)?;
        let mut guard = ConnectGuard { client: self, armed: true };
        match guard.client.send_wan(false, &token) {
            Ok(200 | 302) => {}
            Ok(status) => {
                guard.armed = false;
                return Err(Refused(format!("เราเตอร์ไม่อนุญาตให้บัญชีนี้ตัดต่อ WAN (HTTP {status}) กรุณาใช้โหมด Reboot")));
            }
            Err(Http(_)) => {} // it may have been obeyed, so go on and connect
            Err(err) => {
                guard.armed = false;
                return Err(err);
            }
        }
        let dropped = guard.client.saw_wan_drop();
        thread::sleep(guard.client.pace.wan_off);
        let connected = guard.finish(); // the caller checks that the internet really came back
        log!("huawei: WAN was {} {}, seen dropping: {dropped}, connected: {connected}", before.status, before.ip);
        Ok((WanReport { ip_before: before.ip, dropped }, connected))
    }

    /// Whether the router itself reports that the WAN left the Connected state.
    /// Each poll is single-attempt and bounded by `drop_check` so a sluggish router cannot stall reconnect.
    fn saw_wan_drop(&mut self) -> bool {
        let started = Instant::now();
        let deadline = started + self.pace.drop_check;
        let mut dropped = false;
        let mut tried = false;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()).filter(|r| !r.is_zero()) {
            // Avoid sleeping past the deadline on subsequent polls when less than `pace.gap` remains.
            if tried && remaining <= self.pace.gap {
                break;
            }
            tried = true;
            let poll_budget = remaining
                .saturating_sub(self.last_done.map_or(Duration::ZERO, |t| self.pace.gap.saturating_sub(t.elapsed())));
            if poll_budget.is_zero() {
                break;
            }
            match self.wan_info_with(false, poll_budget) {
                Ok(now) if now.status != "Connected" => {
                    dropped = true;
                    break;
                }
                Err(SessionExpired | Refused(_)) => break,
                _ => {}
            }
        }
        let elapsed = started.elapsed();
        if elapsed >= Duration::from_secs(1) {
            log!("huawei: saw_wan_drop -> {dropped} in {:.1}s", elapsed.as_secs_f32());
        }
        dropped
    }

    /// Press the home page's Reboot button.
    ///
    /// A dropped connection is ambiguous: the board may be going down or may have ignored the request. It is sent
    /// again only while the router still answers with a live session. The caller verifies that it went offline.
    pub(crate) fn reboot(&mut self) -> Result<()> {
        let mut token = self.page_token(HOME_PAGE)?;
        for attempt in 1..=RETRIES {
            match self.send_reboot(&token) {
                Err(Http(_)) => {
                    thread::sleep(self.pace.gap * 4);
                    if attempt == RETRIES || !matches!(self.check_session(), Ok(true)) {
                        break;
                    }
                    match self.page_token(HOME_PAGE) {
                        Ok(fresh) => token = fresh,
                        Err(_) => break, // reboot was already sent once; let the caller verify if it went down
                    }
                }
                other => {
                    other?;
                    break;
                }
            }
        }
        self.end_session();
        Ok(())
    }

    fn send_reboot(&mut self, token: &str) -> Result<()> {
        let status = self.request("POST", REBOOT_ACTION, &[("x.X_HW_Token", token)], HOME_PAGE, false, TIMEOUT)?.status;
        log!("huawei: reboot -> HTTP {status}");
        match status {
            200 | 302 => Ok(()),
            _ => Err(Refused(format!("เราเตอร์ปฏิเสธคำสั่ง Reboot (HTTP {status})"))),
        }
    }

    pub fn logout(&mut self) -> bool {
        if !self.logged_in() {
            return true;
        }
        let sent = self
            .token(SESSION_TOKEN_PATH)
            .and_then(|token| self.request("POST", LOGOUT_ACTION, &[("x.X_HW_Token", &token)], "/", false, TIMEOUT));
        self.end_session();
        matches!(sent, Ok(resp) if matches!(resp.status, 200 | 302))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::thread;

    use super::*;

    fn fast_pace() -> Pace {
        Pace {
            gap: Duration::from_millis(1),
            wan_off: Duration::from_millis(1),
            drop_check: Duration::from_millis(20),
            keepalive: Duration::from_secs(60),
        }
    }

    fn serve_seq(handler: impl Fn(usize, &str) -> (u16, &'static str, Vec<u8>) + Send + Sync + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handler = Arc::new(handler);
        thread::spawn(move || {
            for (idx, stream) in listener.incoming().flatten().enumerate() {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let (status, extra, body) = handler(idx, &req);
                let head = format!("HTTP/1.1 {status} X\r\n{extra}Content-Length: {}\r\n\r\n", body.len());
                let _ = stream.write_all(&[head.as_bytes(), &body].concat());
            }
        });
        addr
    }

    #[test]
    fn pacing_stays_above_the_measured_limit() {
        assert!(Pace::default().gap >= Duration::from_millis(150));
    }

    #[test]
    fn login_does_not_flip_flag_before_index_check_and_clears_cookie_on_expiry() {
        let seen_during_index = Arc::new(AtomicBool::new(false));
        let seen_flag = seen_during_index.clone();
        let client_flag_slot = Arc::new(std::sync::Mutex::new(None::<Arc<AtomicBool>>));
        let slot = client_flag_slot.clone();
        let tok = "ab12".repeat(12);
        let tok_body = tok.into_bytes();

        let host = serve_seq(move |idx, _| match idx {
            0 => (200, "", tok_body.clone()),
            1 => (200, "Set-Cookie: Cookie=sid=good:id=1;path=/\r\n", b"ok".to_vec()),
            2 => {
                if let Some(flag) = slot.lock().unwrap().as_ref() {
                    seen_flag.store(flag.load(SeqCst), SeqCst);
                }
                (200, "", b"index".to_vec())
            }
            3 => (500, "", b"err".to_vec()),
            4 => (200, "", b"<html>Waiting</html>".to_vec()),
            5 => (200, "", b"var LoginTimes = '0';".to_vec()),
            _ => (404, "", b"".to_vec()),
        });

        let mut client = Client::new(&host, fast_pace());
        *client_flag_slot.lock().unwrap() = Some(client.logged_in_flag());
        client.login("u", "p", "abcd").unwrap();
        assert!(!seen_during_index.load(SeqCst), "logged_in must stay false while /index.asp is checked");
        assert!(client.logged_in());
        assert!(!client.cookie.is_empty());

        // 500 on heartbeat must keep the session intact.
        assert!(matches!(client.heartbeat(), Err(Refused(_))));
        assert!(client.logged_in());
        assert!(!client.cookie.is_empty());

        // Expired 200 body must clear both logged_in and cookie.
        assert!(!client.heartbeat().unwrap());
        assert!(!client.logged_in());
        assert!(client.cookie.is_empty());
        assert_eq!(client.login_state().unwrap().failures, 0);
    }

    #[test]
    fn login_state_and_captcha_validate_responses() {
        let host = serve_seq(|idx, _| match idx {
            0 => (403, "", b"denied".to_vec()),
            1 => (200, "", b"<html>not a bmp</html>".to_vec()),
            _ => (404, "", b"".to_vec()),
        });
        let mut client = Client::new(&host, fast_pace());
        assert!(matches!(client.login_state(), Err(Refused(m)) if m.contains("HTTP 403")));
        assert!(matches!(client.fetch_captcha(), Err(Refused(_))));
    }

    #[test]
    fn reboot_fails_when_page_token_fetch_fails() {
        let host = serve_seq(|_, _| (500, "", b"err".to_vec()));
        let mut client = Client::new(&host, fast_pace());
        client.logged_in.store(true, SeqCst);
        client.cookie = "Cookie=sid=good".into();
        assert!(matches!(client.reboot(), Err(Refused(_))));
        assert!(client.logged_in());
    }
}
