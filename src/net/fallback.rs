//! Generic reconnect fallbacks: custom router HTTP request and Windows DHCP renewal.

use std::path::Path;
use std::thread;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::net::http::{self, Request, Url};
use crate::platform::windows as win;

const AGENT: (&str, &str) = ("User-Agent", "IPShift/2.0");

/// Send the user's own HTTP request to the router.
pub fn custom_http(url: &str, method: &str, user: &str, password: &str) -> Result<(), String> {
    if Url::parse(url).is_none() {
        return Err("กรุณาระบุ URL ของเราเตอร์ให้ถูกต้อง (http:// หรือ https://)".into());
    }
    let auth = format!("Basic {}", STANDARD.encode(format!("{user}:{password}")));
    let mut headers = vec![AGENT];
    if !(user.is_empty() && password.is_empty()) {
        headers.push(("Authorization", &auth));
    }
    let method = if method.eq_ignore_ascii_case("GET") { "GET" } else { "POST" };
    http::fetch(&Request { method, url, headers: &headers, body: b"", timeout: Duration::from_secs(8) })
        .map(drop)
        .map_err(|e| format!("ส่งคำสั่ง HTTP ไม่สำเร็จ: {e}"))
}

pub fn dhcp_renew() -> Result<(), String> {
    let ipconfig = Path::new("ipconfig.exe");
    let failed = |e| format!("DHCP renew ผิดพลาด: {e}");
    let released = win::run(ipconfig, &["/release"], Duration::from_secs(10));
    thread::sleep(Duration::from_secs(1));
    // Always renew, even if the release failed or timed out, so the computer is not left without an address.
    let (code, _) = win::run(ipconfig, &["/renew"], Duration::from_secs(30)).map_err(failed)?;
    released.map_err(failed)?;
    if code == 0 { Ok(()) } else { Err("ipconfig /renew ไม่สำเร็จ".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_http_needs_a_web_address() {
        assert!(custom_http("", "POST", "", "").is_err() && custom_http("file:///x", "GET", "", "").is_err());
    }
}
