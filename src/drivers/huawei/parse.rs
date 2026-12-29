//! Parsers for Huawei HG8045X6-12 (AIS) HTML and JavaScript responses.

use std::sync::OnceLock;

use regex_lite::Regex;

pub(super) const LOGIN_FORM_MARKER: &str = "id=\"txt_Password\"";
pub(super) const PPP_WAN: &str = "InternetGatewayDevice.WANDevice.1.WANConnectionDevice.1.WANPPPConnection.1";

/// Non-secret fields of the PPPoE WAN. The same record holds the PPPoE account, which is never kept or allocated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WanInfo {
    pub trigger: String,
    pub status: String,
    pub ip: String,
    pub control: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginState {
    pub failures: u32,
    pub lock_after: u32,
    pub lock_seconds: u32,
}

pub(super) fn is_token(text: &str) -> bool {
    (16..=128).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub(super) fn find_page_token(page: &str) -> Option<String> {
    static INPUT_RE: OnceLock<Regex> = OnceLock::new();
    static VALUE_RE: OnceLock<Regex> = OnceLock::new();
    let input = INPUT_RE.get_or_init(|| Regex::new(r"(?i)<input\b[^>]*>").unwrap());
    let value = VALUE_RE.get_or_init(|| Regex::new(r#"(?i)value\s*=\s*["']([0-9a-zA-Z]{16,128})["']"#).unwrap());
    input
        .find_iter(page)
        .filter(|tag| tag.as_str().to_ascii_lowercase().contains("onttoken"))
        .filter_map(|tag| Some(value.captures(tag.as_str())?[1].to_owned()))
        .last()
}

pub(super) fn parse_login_state(page: &str) -> Option<LoginState> {
    fn number(slot: &OnceLock<Regex>, pattern: &str, page: &str) -> Option<u32> {
        slot.get_or_init(|| Regex::new(pattern).unwrap()).captures(page)?[1].parse().ok()
    }
    static LOGIN_TIMES: OnceLock<Regex> = OnceLock::new();
    static LOCK_NUM: OnceLock<Regex> = OnceLock::new();
    static LOCK_LEFT: OnceLock<Regex> = OnceLock::new();

    let failures = number(&LOGIN_TIMES, r"var\s+LoginTimes\s*=\s*'(\d+)'", page)?;
    Some(LoginState {
        failures,
        lock_after: number(&LOCK_NUM, r"var\s+errloginlockNum\s*=\s*'(\d+)'", page).unwrap_or(3),
        lock_seconds: number(&LOCK_LEFT, r"var\s+LockLeftTime\s*=\s*'(\d+)'", page).unwrap_or(0),
    })
}

/// Find the PPPoE record in the router's JavaScript: `new WanPPP("InternetGateway...","...",...)`.
pub(super) fn parse_wan(text: &str) -> Option<WanInfo> {
    text.match_indices("new WanPPP(").find_map(|(at, name)| parse_wan_args(&text[at + name.len()..]))
}

/// Parse strict double-quoted, comma-separated arguments up to `)`.
/// Only indices 0, 3, 12, 14 and 22 are allocated; PPPoE username and password are skipped without allocation.
fn parse_wan_args(text: &str) -> Option<WanInfo> {
    let mut chars = text.chars();
    let mut count = 0usize;
    let mut expect_arg = true;
    let mut domain = None;
    let mut trigger = None;
    let mut status = None;
    let mut ip = None;
    let mut control = None;

    loop {
        let ch = chars.next()?;
        if ch.is_whitespace() {
            continue;
        }
        match ch {
            '"' => {
                if !expect_arg {
                    return None;
                }
                let keep = matches!(count, 0 | 3 | 12 | 14 | 22);
                let value = parse_quoted_arg(&mut chars, keep)?;
                match count {
                    0 => {
                        let s = decode_bytes(value?);
                        if s != PPP_WAN {
                            return None;
                        }
                        domain = Some(s);
                    }
                    3 => trigger = Some(decode_bytes(value?)),
                    12 => status = Some(decode_bytes(value?)),
                    14 => ip = Some(decode_bytes(value?)),
                    22 => control = Some(decode_bytes(value?)),
                    _ => {}
                }
                count += 1;
                expect_arg = false;
            }
            ',' => {
                if expect_arg {
                    return None;
                }
                expect_arg = true;
            }
            ')' => {
                if count < 23 || expect_arg {
                    return None;
                }
                let _ = domain?;
                return Some(WanInfo { trigger: trigger?, status: status?, ip: ip?, control: control? });
            }
            _ => return None,
        }
    }
}

fn parse_quoted_arg(chars: &mut std::str::Chars<'_>, keep: bool) -> Option<Option<Vec<u8>>> {
    let mut out = keep.then(Vec::new);
    let mut utf8 = [0u8; 4];
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'x' => {
                    let hi = hex_nibble(chars.next()?)?;
                    let lo = hex_nibble(chars.next()?)?;
                    if let Some(buf) = out.as_mut() {
                        buf.push((hi << 4) | lo);
                    }
                }
                other => {
                    if let Some(buf) = out.as_mut() {
                        buf.extend_from_slice(other.encode_utf8(&mut utf8).as_bytes());
                    }
                }
            },
            c => {
                if let Some(buf) = out.as_mut() {
                    buf.extend_from_slice(c.encode_utf8(&mut utf8).as_bytes());
                }
            }
        }
    }
}

const fn hex_nibble(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        'a'..='f' => Some(c as u8 - b'a' + 10),
        'A'..='F' => Some(c as u8 - b'A' + 10),
        _ => None,
    }
}

fn decode_bytes(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_wan_record(wan: &str, pw: &str) -> String {
        let mut args = vec![wan, "0", "0", "AlwaysOn", "m", "m", "m", "m", "m", "m", "m", "m"];
        args.extend(["Connected", "IP_Routed", "10.0.0.1", "x", "x", "x", "x", "user", pw, "AlwaysOn", "1", "10"]);
        format!("new WanPPP({})", args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(" , "))
    }

    #[test]
    fn wan_record() {
        let wan = PPP_WAN.replace('.', "\\x2e");
        let page = format!(
            "function f(d){{ return new WanPPP(d); }} var a = new Array(new WanPPP(\"other\"),{},null);",
            sample_wan_record(&wan, "pw\\x22),(1\\\"\\xC3\\xB6")
        );
        let info = parse_wan(&page).unwrap();
        assert_eq!(
            (&*info.trigger, &*info.status, &*info.ip, &*info.control),
            ("AlwaysOn", "Connected", "10.0.0.1", "1")
        );

        let mut utf8_args =
            vec![wan.as_str(), "0", "0", "Always\\xC3\\xB6\\x80", "m", "m", "m", "m", "m", "m", "m", "m"];
        utf8_args.extend(["Connected", "IP_Routed", "10.0.0.1", "x", "x", "x", "x", "u", "p", "AlwaysOn", "1", "10"]);
        let utf8_record =
            format!("new WanPPP({})", utf8_args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(","));
        assert_eq!(parse_wan(&utf8_record).unwrap().trigger, "Alwaysö\u{FFFD}");

        for bad in [
            "",
            "new WanPPP(",
            "new WanPPP(\"a",
            "new WanPPP(\"a\\",
            "new WanPPP(\"a\\xZZ\")",
            "new WanPPP(\"a\")",
            &sample_wan_record(&wan, "pw\\x+1"),
            &sample_wan_record(&wan, "a").replacen("\" , \"", "\" \"", 1),
            &sample_wan_record(&wan, "a").replacen(" , ", " , , ", 1),
            &sample_wan_record(&wan, "a").replacen("new WanPPP(\"", "new WanPPP(,\"", 1),
            &sample_wan_record(&wan, "a").replacen("\")", "\",)", 1),
        ] {
            assert_eq!(parse_wan(bad), None, "{bad}");
        }
    }

    #[test]
    fn page_tokens() {
        let first = "ab12".repeat(12);
        let second = "cd34".repeat(12);
        let page = format!(
            "<input name=q value='zzzzzzzzzzzzzzzzzzzz'>\
             <input id='onttoken' value='{first}'>\
             <INPUT type=hidden id=\"HWONTToken\" value=\"{second}\">"
        );
        assert_eq!(find_page_token(&page).as_deref(), Some(&*second));
        assert_eq!(find_page_token("<input id=onttoken value=\"short\">"), None);
        assert!(is_token(&second) && !is_token("<html>") && !is_token(""));
    }

    #[test]
    fn login_states() {
        assert_eq!(
            parse_login_state("var LoginTimes = '2';var errloginlockNum = '5';var LockLeftTime = '30';"),
            Some(LoginState { failures: 2, lock_after: 5, lock_seconds: 30 })
        );
        assert_eq!(
            parse_login_state("var LoginTimes = '1';"),
            Some(LoginState { failures: 1, lock_after: 3, lock_seconds: 0 })
        );
        assert_eq!(parse_login_state("<html>no login vars</html>"), None);
    }
}
