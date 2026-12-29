//! Public IP, Cloudflare location and latency, read from Cloudflare's trace page.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::http::{self, Request};

const ENDPOINTS: [&str; 2] = ["https://1.1.1.1/cdn-cgi/trace", "https://1.0.0.1/cdn-cgi/trace"];

#[rustfmt::skip]
const COLO_NAMES: [(&str, &str); 24] = [
    ("BKK", "Bangkok, TH"), ("CNX", "Chiang Mai, TH"), ("SIN", "Singapore, SG"), ("KUL", "Kuala Lumpur, MY"),
    ("HKG", "Hong Kong, HK"), ("TPE", "Taipei, TW"), ("NRT", "Tokyo, JP"), ("KIX", "Osaka, JP"),
    ("ICN", "Seoul, KR"), ("SGN", "Ho Chi Minh City, VN"), ("HAN", "Hanoi, VN"), ("CGK", "Jakarta, ID"),
    ("MNL", "Manila, PH"), ("BOM", "Mumbai, IN"), ("DEL", "New Delhi, IN"), ("SYD", "Sydney, AU"),
    ("LHR", "London, UK"), ("FRA", "Frankfurt, DE"), ("AMS", "Amsterdam, NL"), ("LAX", "Los Angeles, US"),
    ("SJC", "San Jose, US"), ("SFO", "San Francisco, US"), ("IAD", "Ashburn, US"), ("EWR", "Newark, US"),
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace {
    /// Empty when the check failed; then `error` says why.
    pub ip: String,
    pub loc: String,
    pub colo: String,
    pub warp: String,
    pub latency_ms: u32,
    pub endpoint: String,
    pub error: String,
}

impl Trace {
    pub const fn ok(&self) -> bool {
        !self.ip.is_empty()
    }

    pub fn colo_name(&self) -> String {
        let known = COLO_NAMES.iter().find(|(code, _)| *code == self.colo).map(|(_, name)| (*name).to_owned());
        known.unwrap_or_else(|| match self.colo.as_str() {
            "" => self.loc.clone(),
            colo => format!("{colo} ({})", self.loc),
        })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "ok": self.ok(), "ip": self.ip, "loc": self.loc, "colo": self.colo, "colo_name": self.colo_name(),
            "warp": self.warp, "latency_ms": self.latency_ms, "endpoint": self.endpoint, "error": self.error,
        })
    }

    fn parse(body: &str) -> Option<Self> {
        let field = |name: &str| {
            let value = body.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == name)?.1.trim();
            // These end up in the UI, so take nothing but plain codes.
            value.chars().all(|c| c.is_ascii_alphanumeric()).then(|| value.to_owned())
        };
        let ip = body.lines().find_map(|l| l.trim_start().strip_prefix("ip="))?.trim().parse::<IpAddr>().ok()?;
        Some(Self {
            ip: ip.to_string(),
            loc: field("loc").unwrap_or_default(),
            colo: field("colo").unwrap_or_default(),
            warp: field("warp").unwrap_or_else(|| "off".into()),
            ..Self::default()
        })
    }
}

/// Split a total probe timeout across ordered fallback endpoints (60% primary, remainder fallback)
/// so an unresponsive primary never doubles the worst-case polling delay.
fn endpoint_budget(remaining: Duration, total: Duration, is_last: bool) -> Duration {
    if is_last {
        remaining
    } else {
        let share = Duration::from_secs_f64((total.as_secs_f64() * 0.6).max(0.001));
        remaining.min(share)
    }
}

pub fn check(timeout: Duration) -> Trace {
    let deadline = Instant::now() + timeout;
    let mut error = String::new();
    for (idx, &url) in ENDPOINTS.iter().enumerate() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let budget = endpoint_budget(remaining, timeout, idx + 1 == ENDPOINTS.len());
        let started = Instant::now();
        let headers = [("User-Agent", "IPShift/2.0"), ("Cache-Control", "no-cache")];
        match http::fetch(&Request { method: "GET", url, headers: &headers, body: b"", timeout: budget }) {
            Ok(resp) => {
                let latency_ms = (started.elapsed().as_secs_f64() * 1000.0).round().max(1.0) as u32;
                match Trace::parse(&resp.text()) {
                    Some(trace) => return Trace { latency_ms, endpoint: url.to_owned(), ..trace },
                    None => error = format!("{url}: ไม่พบ IP ในคำตอบ"),
                }
            }
            Err(e) => error = format!("{url}: {e}"),
        }
    }
    Trace { error, ..Trace::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_budget_bounds_total_timeout() {
        let total = Duration::from_millis(2500);
        let primary = endpoint_budget(total, total, false);
        assert_eq!(primary, Duration::from_millis(1500));
        let fallback = endpoint_budget(total - primary, total, true);
        assert_eq!(fallback, Duration::from_millis(1000));
        assert_eq!(primary + fallback, total);
        assert_eq!(endpoint_budget(Duration::from_millis(400), total, false), Duration::from_millis(400));
    }

    #[test]
    fn parsing() {
        let t = Trace::parse("fl=1\nh=1.1.1.1\n ip=203.0.113.2\ncolo=BKK\nloc=TH\nwarp=off\n").unwrap();
        assert_eq!(
            (t.ip.as_str(), t.loc.as_str(), t.colo.as_str(), t.warp.as_str()),
            ("203.0.113.2", "TH", "BKK", "off")
        );
        assert_eq!(t.colo_name(), "Bangkok, TH");
        assert_eq!(t.to_json()["colo_name"], "Bangkok, TH");
        assert_eq!(Trace::parse("ip=2001:db8::1\ncolo=XYZ\nloc=TH").unwrap().to_json()["colo_name"], "XYZ (TH)");
        assert_eq!(Trace::parse("ip=1.2.3.4\nloc=<b>").unwrap().loc, "");
        assert!(Trace::parse("ip=<img src=x>").is_none() && Trace::parse("").is_none());
    }
}
