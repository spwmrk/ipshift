//! What the program needs from a router driver, whatever the brand.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WanReport {
    pub ip_before: String,
    pub dropped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouterStatus {
    pub host: String,
    pub logged_in: bool,
    pub auto_blocked: Option<bool>,
}

impl RouterStatus {
    pub fn to_json(&self) -> Value {
        let mut obj = serde_json::json!({ "host": self.host, "logged_in": self.logged_in });
        if let Some(blocked) = self.auto_blocked {
            obj["auto_blocked"] = Value::Bool(blocked);
        }
        obj
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Wan,
    Reboot,
}

pub enum Reply {
    Sent(Option<WanReport>),
    NeedLogin(String),
    Failed(String),
}

pub trait RouterSession {
    fn status(&self, host: &str) -> Value;
    fn captcha(&self, host: &str) -> Result<String, String>;
    fn login(&self, host: &str, user: &str, pass: &str, code: &str) -> Result<(), String>;
    fn reconnect(&self, host: &str, mode: Mode, on_status: &dyn Fn(&str, &str)) -> Reply;
    fn logout(&self);
}

pub fn clean_host(host: &str) -> String {
    let host = host.trim();
    let host = host.split_once("://").map_or(host, |(_, rest)| rest);
    match host.split('/').next().unwrap_or("") {
        "" => "192.168.1.1".to_owned(),
        host => host.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::clean_host;

    #[test]
    fn hosts() {
        for (given, wanted) in [
            (" 192.168.1.1 ", "192.168.1.1"),
            ("http://192.168.1.1/", "192.168.1.1"),
            ("https://10.0.0.1:8080/login", "10.0.0.1:8080"),
            ("", "192.168.1.1"),
        ] {
            assert_eq!(clean_host(given), wanted);
        }
    }
}
