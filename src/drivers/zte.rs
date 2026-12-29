//! ZTE F6107A (AIS) web admin driver: login with a typed captcha, session keep-alive, WAN reconnect and reboot.
//!
//! Ported from the Python version and checked against a mock router only, not against a real F6107A.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use num_bigint::BigUint;
use regex_lite::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::{self, HttpError, Request, Response, form_encode};
use crate::router::{Mode, Reply, RouterSession, clean_host};
use crate::{lock, log};

const TIMEOUT: Duration = Duration::from_secs(10);
const KEEPALIVE: Duration = Duration::from_secs(45);
const ENTRY: &str = "/?_type=loginData&_tag=login_entry";
const HOME_AIS: &str = "/?_type=menuData&_tag=home_ais_lua.lua";

enum ZteError {
    SessionEnded,
    Refused(String),
    Http(HttpError),
}
use ZteError::{Http, Refused, SessionEnded};

impl From<HttpError> for ZteError {
    fn from(err: HttpError) -> Self {
        Http(err)
    }
}

impl ZteError {
    fn message(&self, host: &str) -> String {
        match self {
            SessionEnded => "Session เราเตอร์หมดอายุ กรุณากรอก Validate Code ใหม่".to_owned(),
            Refused(text) => text.clone(),
            Http(err) => format!("เชื่อมต่อเราเตอร์ ZTE ({host}) ไม่สำเร็จ: {err}"),
        }
    }
}

type Result<T> = std::result::Result<T, ZteError>;

struct Client {
    host: String,
    cookies: Vec<(String, String)>,
    token: String,
    public_key: Option<PublicKey>,
    signs_requests: bool,
    logged_in: Arc<AtomicBool>,
}

impl Client {
    fn new(host: String) -> Self {
        Self {
            host,
            cookies: Vec::new(),
            token: String::new(),
            public_key: None,
            signs_requests: true,
            logged_in: Arc::default(),
        }
    }

    fn logged_in(&self) -> bool {
        self.logged_in.load(SeqCst)
    }

    fn send(&mut self, method: &str, path: &str, body: &str, check: Option<&str>) -> Result<Response> {
        let base = format!("http://{}", self.host);
        let (url, referer) = (format!("{base}{path}"), format!("{base}/"));
        let cookie = self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        let mut headers = vec![
            ("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) IPShift/2.0"),
            ("X-Requested-With", "XMLHttpRequest"),
            ("Referer", &referer),
        ];
        if !cookie.is_empty() {
            headers.push(("Cookie", &cookie));
        }
        if method == "POST" {
            headers.push(("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"));
        }
        if let Some(check) = check {
            headers.push(("Check", check));
        }
        let request = Request { method, url: &url, headers: &headers, body: body.as_bytes(), timeout: TIMEOUT };
        let resp = http::fetch(&request)?;
        for raw in resp.header_all("Set-Cookie") {
            if let Some((name, value)) = raw.split(';').next().and_then(|pair| pair.split_once('=')) {
                self.cookies.retain(|(known, _)| known != name.trim());
                self.cookies.push((name.trim().to_owned(), value.trim().to_owned()));
            }
        }
        Ok(resp)
    }

    fn get(&mut self, path: &str) -> Result<Response> {
        self.send("GET", path, "", None)
    }

    fn post(&mut self, path: &str, form: &[(&str, &str)]) -> Result<String> {
        Ok(self.send("POST", path, &form_encode(form), None)?.text())
    }

    /// The same as dataPost() in the router's JavaScript: append the token and sign the body in a Check header.
    fn signed_post(&mut self, path: &str, data: &str) -> Result<String> {
        let body = format!("{data}&_sessionTOKEN={}", self.token);
        let check = match &self.public_key {
            Some(key) if self.signs_requests => {
                Some(key.encrypt(&sha256_hex(&body)).ok_or_else(|| Refused("เข้ารหัสคำสั่งด้วยกุญแจของเราเตอร์ไม่ได้".into()))?)
            }
            _ => None,
        };
        Ok(self.send("POST", path, &body, check.as_deref())?.text())
    }

    fn fetch_captcha(&mut self) -> Result<String> {
        *self = Self { logged_in: self.logged_in.clone(), ..Self::new(self.host.clone()) };
        self.logged_in.store(false, SeqCst);
        let entry: Value = serde_json::from_str(&self.get(ENTRY)?.text())
            .map_err(|_| Refused(format!("อ่านหน้าล็อกอินของ ZTE จาก {} ไม่ได้", self.host)))?;
        let locked = match &entry["lockingTime"] {
            Value::String(text) => text.parse().unwrap_or(0.0),
            other => other.as_f64().unwrap_or(0.0),
        };
        if locked > 0.0 {
            return Err(Refused(format!("เราเตอร์ล็อกการล็อกอินชั่วคราว ({locked} วินาที)")));
        }
        self.token = entry["sess_token"].as_str().unwrap_or("").to_owned();
        self.get("/?_type=hiddenData&_tag=captcha_data")?;
        let nonce = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_nanos());
        let image = self.get(&format!("/webimg/captcha.jpg?{nonce}"))?;
        if image.body.is_empty() {
            return Err(Refused("ไม่สามารถดึงรูป Validate Code จากเราเตอร์ได้".into()));
        }
        let kind = image.header("Content-Type").and_then(|v| v.split(';').next()).map(str::trim);
        let kind = kind.filter(|k| k.starts_with("image/")).unwrap_or("image/jpeg");
        Ok(format!("data:{kind};base64,{}", STANDARD.encode(&image.body)))
    }

    fn login(&mut self, user: &str, pass: &str, code: &str) -> Result<()> {
        if user.is_empty() || pass.is_empty() {
            return Err(Refused("กรุณากรอก Username และ Password ของเราเตอร์ ZTE ก่อนใช้งาน".into()));
        }
        let xml = self.get("/?_type=loginData&_tag=login_token")?.text();
        let salt = between(&xml, "<ajax_response_xml_root>", "</ajax_response_xml_root>")
            .map(str::trim)
            .filter(|t| !t.is_empty() && !t.contains(['<', ' ']))
            .ok_or_else(|| Refused("ไม่พบ login_token จากเราเตอร์".into()))?;
        let hash = sha256_hex(&format!("{pass}{salt}"));
        let token = self.token.clone();
        let mut form = vec![("action", "login"), ("Username", user), ("Password", &hash), ("_sessionTOKEN", &token)];
        if !code.trim().is_empty() {
            form.push(("captcha", code.trim()));
        }
        let answer: Value = serde_json::from_str(&self.post(ENTRY, &form)?)
            .map_err(|_| Refused("ผลลัพธ์ล็อกอินจากเราเตอร์ไม่ถูกต้อง".into()))?;
        if let Some(token) = answer["sess_token"].as_str().filter(|t| !t.is_empty()) {
            self.token = token.to_owned();
        }
        if !truthy(&answer["login_need_refresh"]) {
            let reason = answer["loginErrMsg"].as_str().unwrap_or("").trim();
            return Err(Refused(if reason.is_empty() {
                "ล็อกอินเราเตอร์ ZTE ไม่สำเร็จ".into()
            } else {
                reason.into()
            }));
        }
        self.logged_in.store(true, SeqCst);
        let home = self.get("/")?.text();
        self.read_security(&home);
        Ok(())
    }

    /// Take over the token, key and signing flag that the page carries for its own requests.
    fn read_security(&mut self, html: &str) {
        // The outer page sets _sessionTmpToken and the embedded one overwrites it, so the last one counts.
        let last = |pattern: &str| {
            let found = Regex::new(pattern).ok()?.captures_iter(html).last()?;
            Some(unescape_hex(&found[1]))
        };
        let token = last(r#"_sessionTmpToken\s*=\s*"([^"]+)""#)
            .or_else(|| last(r#"id="_sessionTOKEN"[^>]*value="([^"]+)""#))
            .or_else(|| last(r#"sess_token["']?\s*:\s*["']([^"']+)["']"#));
        if let Some(token) = token {
            self.token = token;
        }
        if let Some(key) = between(html, "-----BEGIN PUBLIC KEY-----", "-----END PUBLIC KEY-----") {
            self.public_key = PublicKey::parse(&key.replace("\\n", ""));
        }
        if let Some(flag) = last(r#""IntegCheck"\s*:\s*(true|false)"#) {
            self.signs_requests = flag == "true";
        }
    }

    fn session_alive(&mut self) -> bool {
        if !self.logged_in() {
            return false;
        }
        let Ok(home) = self.get("/").map(|r| r.text()) else { return false };
        if home.contains("Frm_Username") && home.contains("login_entry") {
            self.logged_in.store(false, SeqCst);
            return false;
        }
        self.read_security(&home);
        true
    }

    fn command(&mut self, mode: Mode) -> Result<()> {
        let answer = match mode {
            Mode::Wan => self.signed_post(
                &format!("{HOME_AIS}&IF_ACTION=InterReconnect"),
                "&IF_ACTION=InterReconnect&InterReFlag=1",
            )?,
            Mode::Reboot => match self.signed_post(HOME_AIS, "IF_ACTION=Restart") {
                Err(Http(_)) => String::new(), // it went down before it could answer
                other => other?,
            },
        };
        if answer.contains("SessionTimeout") || answer.contains("Frm_Username") {
            self.logged_in.store(false, SeqCst);
            return Err(SessionEnded);
        }
        let result = between(&answer, "<IF_ERRORSTR>", "</IF_ERRORSTR>").unwrap_or("").trim().to_uppercase();
        if !matches!(result.as_str(), "" | "SUCC" | "OK" | "0") {
            return Err(Refused("เราเตอร์ ZTE ปฏิเสธคำสั่ง".into()));
        }
        if mode == Mode::Reboot {
            self.logged_in.store(false, SeqCst);
        }
        Ok(())
    }

    fn logout(&mut self) {
        if self.logged_in.swap(false, SeqCst) {
            let token = self.token.clone();
            let _ = self.post("/?_type=loginData&_tag=logout_entry", &[("IF_LogOff", "1"), ("_sessionTOKEN", &token)]);
        }
    }
}

fn truthy(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false)) && *value != json!(0) && *value != json!("")
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &text[text.find(start)? + start.len()..];
    Some(&rest[..rest.find(end)?])
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Decode the \xNN escapes that the router uses for its token.
fn unescape_hex(text: &str) -> String {
    let mut parts = text.split("\\x");
    let mut out = parts.next().unwrap_or("").to_owned();
    for part in parts {
        match part.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => {
                out.push(char::from(byte));
                out.push_str(&part[2..]);
            }
            None => out.push_str(part),
        }
    }
    out
}

/// RSA public key. PKCS#1 v1.5 is what the router's JSEncrypt uses; it carries only a digest here.
struct PublicKey {
    n: BigUint,
    e: BigUint,
}

impl PublicKey {
    /// Parse the base64 body of a PEM SubjectPublicKeyInfo.
    fn parse(base64: &str) -> Option<Self> {
        let base64: String = base64.chars().filter(|c| !c.is_whitespace()).collect();
        let der = STANDARD.decode(base64).ok()?;
        let (spki, _) = der_value(&der, 0x30)?;
        let (_algorithm, rest) = der_value(spki, 0x30)?;
        let (bits, _) = der_value(rest, 0x03)?;
        let (key, _) = der_value(bits.get(1..)?, 0x30)?; // skip the count of unused bits
        let (n, rest) = der_value(key, 0x02)?;
        let (e, _) = der_value(rest, 0x02)?;
        let key = Self { n: BigUint::from_bytes_be(n), e: BigUint::from_bytes_be(e) };
        (key.n.bits() >= 512).then_some(key)
    }

    fn encrypt(&self, text: &str) -> Option<String> {
        let size = self.n.bits().div_ceil(8) as usize;
        let padding = size.checked_sub(text.len() + 3).filter(|&n| n >= 8)?;
        let mut block = vec![0, 2];
        while block.len() < padding + 2 {
            let mut random = [0u8; 64];
            getrandom::fill(&mut random).ok()?;
            let missing = padding + 2 - block.len();
            block.extend(random.iter().filter(|&&b| b != 0).take(missing));
        }
        block.push(0);
        block.extend(text.as_bytes());
        let cipher = BigUint::from_bytes_be(&block).modpow(&self.e, &self.n).to_bytes_be();
        let mut out = vec![0; size - cipher.len()];
        out.extend(cipher);
        Some(STANDARD.encode(out))
    }
}

/// Split one DER element with the expected tag into (its content, what follows it).
fn der_value(data: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (&found, rest) = data.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    let mut length = usize::from(first);
    if first >= 0x80 {
        let count = usize::from(first & 0x7F);
        if count > 4 {
            return None;
        }
        length = rest.get(..count)?.iter().fold(0, |n, &b| n << 8 | usize::from(b));
        rest = &rest[count..];
    }
    (found == tag && length <= rest.len()).then(|| rest.split_at(length))
}

pub struct Session {
    client: Mutex<Option<Client>>,
    /// Readable while a long operation holds `client`.
    current: Mutex<Option<(String, Arc<AtomicBool>)>>,
    _stop: Sender<()>,
}

impl Session {
    pub fn start(on_expired: impl Fn() + Send + 'static) -> Arc<Self> {
        let (stop, stopped) = channel::<()>();
        let session = Arc::new(Self { client: Mutex::default(), current: Mutex::default(), _stop: stop });
        let weak = Arc::downgrade(&session);
        thread::spawn(move || {
            while stopped.recv_timeout(KEEPALIVE) == Err(RecvTimeoutError::Timeout) {
                let Some(session) = weak.upgrade() else { return };
                let mut client = lock(&session.client);
                let Some(client) = client.as_mut().filter(|c| c.logged_in()) else { continue };
                if !client.session_alive() && !client.logged_in() {
                    log!("zte: session expired");
                    on_expired();
                }
            }
        });
        session
    }

    fn client<'a>(&self, slot: &'a mut MutexGuard<Option<Client>>, host: &str) -> &'a mut Client {
        let host = clean_host(host);
        if slot.as_ref().is_some_and(|c| c.host != host)
            && let Some(mut old) = slot.take()
        {
            old.logout();
        }
        slot.get_or_insert_with(|| {
            let client = Client::new(host.clone());
            *lock(&self.current) = Some((host, client.logged_in.clone()));
            client
        })
    }
}

impl RouterSession for Session {
    fn status(&self, host: &str) -> Value {
        let current = lock(&self.current);
        let same = current.as_ref().filter(|(known, _)| *known == clean_host(host));
        json!({ "host": host, "logged_in": same.is_some_and(|(_, on)| on.load(SeqCst)) })
    }

    fn captcha(&self, host: &str) -> std::result::Result<String, String> {
        self.client(&mut lock(&self.client), host).fetch_captcha().map_err(|e| e.message(host))
    }

    fn login(&self, host: &str, user: &str, pass: &str, code: &str) -> std::result::Result<(), String> {
        self.client(&mut lock(&self.client), host).login(user, pass, code).map_err(|e| e.message(host))
    }

    fn reconnect(&self, host: &str, mode: Mode, on_status: &dyn Fn(&str, &str)) -> Reply {
        let mut slot = lock(&self.client);
        let client = self.client(&mut slot, host);
        if !client.session_alive() {
            return Reply::NeedLogin("กรุณากรอก Validate Code เพื่อล็อกอินเข้าเราเตอร์ ZTE".into());
        }
        on_status(
            "terminating",
            match mode {
                Mode::Wan => "กำลังส่งคำสั่ง WAN Reconnect (InterReconnect) ไปยัง ZTE F6107A...",
                Mode::Reboot => "กำลังส่งคำสั่ง Reboot (Restart) ไปยัง ZTE F6107A...",
            },
        );
        match client.command(mode) {
            Ok(()) => Reply::Sent(None),
            Err(SessionEnded) => Reply::NeedLogin(SessionEnded.message(host)),
            Err(err) => Reply::Failed(err.message(host)),
        }
    }

    fn logout(&self) {
        if let Some(client) = lock(&self.client).as_mut() {
            client.logout();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_security() {
        let mut client = Client::new("h".into());
        client.read_security(r#"var _sessionTmpToken = "old"; _sessionTmpToken = "\x53\x4bz"; {"IntegCheck": false}"#);
        assert_eq!((client.token.as_str(), client.signs_requests), ("SKz", false));
        client.read_security("nothing here");
        assert_eq!((client.token.as_str(), client.public_key.is_none()), ("SKz", true));
    }

    #[test]
    fn helpers() {
        assert_eq!(sha256_hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(unescape_hex(r"a\x41b\xZZ"), "aAbZZ");
        assert!(truthy(&json!(true)) && truthy(&json!(1)) && truthy(&json!("1")));
        assert!(!truthy(&Value::Null) && !truthy(&json!(0)) && !truthy(&json!("")) && !truthy(&json!(false)));
    }

    #[test]
    fn broken_keys_are_refused() {
        for bad in ["", "AAAA", "MIIB", "MAMCAQE=", "!!"] {
            assert!(PublicKey::parse(bad).is_none(), "{bad}");
        }
    }
}
