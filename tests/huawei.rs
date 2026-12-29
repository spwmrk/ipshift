//! The Huawei modes against a mock HG8045X6-12. Nothing here touches the real network.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use common::{Req, Resp, TestApp, page, serve};
use serde_json::{Value, json};

const USER: &str = "admin-user";
const PASS: &str = "p@ss wörd";
const WAN: &str = "InternetGatewayDevice.WANDevice.1.WANConnectionDevice.1.WANPPPConnection.1";
const WAN_PAGE: &str = "/html/bbsp/waninfo/waninfo.asp";
const WAN_SET: &str = "/html/bbsp/waninfo/set.cgi";
const HOME: &str = "/CustomApp/mainpage_new.asp";
const REBOOT: &str = "/CustomApp/set.cgi";

#[derive(Default)]
struct Router {
    failures: u32,
    session: bool,
    online: bool,
    down: bool,
    public_ip: String,
    wan_ip: u32,
    login_posts: u32,
    code: Option<String>,
    served: usize,
    unreadable: bool,
    wan_flags: String,
    reboots: u32,
    refuse_wan: bool,
    refuse_reboot: bool,
    ignore_reboot: bool,
    /// Commands to disconnect are answered but not obeyed.
    ignore_disconnect: bool,
    stuck_connects: u32,
    /// Public IPs handed out by the next dials; when empty, always a new one.
    next_ips: VecDeque<&'static str>,
    /// Paths whose next request is closed without an answer.
    drops: Vec<&'static str>,
    /// Paths whose next request returns HTTP 403 even with a valid session cookie.
    force_403: Vec<&'static str>,
    /// Override login page response `(status, body)`.
    login_page: Option<(u16, String)>,
    /// Custom heartbeat response `(status, body)` when set.
    heartbeat_override: Option<(u16, &'static str)>,
    /// Omit `hwonttoken` on `WAN_PAGE` so driver must call `GetRandToken.asp`.
    omit_wan_page_token: bool,
    session_token_posts: u32,
    /// When true, the next connect leaves `X_HW_ConnectionControl` at `"0"` in `wan_info`.
    drop_control_after_connect: bool,
    wan_control: &'static str,
    /// Drop the router session right before the `n`-th `WAN_SET` connect attempt.
    expire_on_wan_flag_len: Option<usize>,
}

struct Mock {
    router: Arc<Mutex<Router>>,
    t: TestApp,
}

fn token(kind: &str) -> String {
    kind.repeat(12)
}

fn captchas() -> Vec<(String, Vec<u8>)> {
    let all: serde_json::Map<String, Value> =
        serde_json::from_str(include_str!("fixtures/huawei_captcha.json")).unwrap();
    all.into_iter().map(|(code, data)| (code, STANDARD.decode(data.as_str().unwrap()).unwrap())).collect()
}

fn answer(shared: &Arc<Mutex<Router>>, req: &Req) -> Option<Resp> {
    let mut r = shared.lock().unwrap();
    let path = req.path();
    if let Some(at) = r.drops.iter().position(|p| *p == path) {
        r.login_posts += u32::from(path == "/login.cgi");
        r.drops.remove(at);
        return None;
    }
    if r.down {
        return None;
    }
    if let Some(at) = r.force_403.iter().position(|p| *p == path) {
        r.force_403.remove(at);
        return page(403, "<html>Waiting</html>");
    }
    let token_ok = |kind: &str| req.form("x.X_HW_Token") == token(kind);
    match (req.method.as_str(), path) {
        ("GET", "/") => {
            if let Some((status, body)) = &r.login_page {
                return page(*status, body);
            }
            let (failures, lock) = (r.failures, if r.failures >= 3 { 60 } else { 0 });
            return page(
                200,
                &format!("var LoginTimes = '{failures}';var errloginlockNum = '3';var LockLeftTime = '{lock}';"),
            );
        }
        ("GET", "/getCheckCode.cgi") => {
            let all = captchas();
            let (code, mut image) = all[r.served % all.len()].clone();
            r.served += 1;
            if r.unreadable {
                image[62 + 24 * 20 + 1] ^= 0x18;
            }
            r.code = Some(code);
            return Some(Resp(200, vec![], image));
        }
        ("POST", "/asp/GetRandCount.asp") => return page(200, &token("ab12")),
        ("POST", "/login.cgi") => {
            r.login_posts += 1;
            let code = r.code.take(); // single use
            let good = code.is_some_and(|c| c.eq_ignore_ascii_case(&req.form("CheckCode")))
                && req.form("UserName") == USER
                && req.form("PassWord") == STANDARD.encode(PASS)
                && token_ok("ab12");
            r.session = good;
            r.failures = if good { 0 } else { r.failures + 1 };
            let cookie = vec![("Set-Cookie", "Cookie=sid=good:Language:english:id=1;path=/".to_owned())];
            return Some(Resp(200, if good { cookie } else { vec![] }, b"x".to_vec()));
        }
        _ => {}
    }
    let signed_in = r.session && req.header("Cookie").contains("sid=good");
    if path == "/html/ssmp/common/refreshTime.asp" {
        if let Some((status, body)) = r.heartbeat_override {
            return page(status, body);
        }
        return page(200, if signed_in { "1" } else { "<html>Waiting</html>" }); // 200 either way, like the real one
    }
    if !signed_in {
        return page(403, "<html>Waiting</html>");
    }
    match (req.method.as_str(), path) {
        ("GET", "/index.asp") => page(200, "index"),
        ("GET", WAN_PAGE) if r.omit_wan_page_token => page(200, "<html>no inline token</html>"),
        ("GET", HOME | WAN_PAGE) => {
            page(200, &format!("<input type=\"hidden\" id=\"hwonttoken\" value=\"{}\">", token("cd34")))
        }
        ("GET", "/html/bbsp/common/wan_list_cache_wan.asp") => {
            let mut args = vec![WAN.replace('.', "\\x2e"), "0".into(), "0".into(), "AlwaysOn".into()];
            args.extend(vec!["m".into(); 8]);
            args.extend([if r.online { "Connected" } else { "Disconnected" }.into(), "IP_Routed".into()]);
            args.push(format!("10.0.0.{}", r.wan_ip));
            let control = if r.wan_control.is_empty() { "1" } else { r.wan_control };
            args.extend(["x", "x", "x", "x", "ppp-user", "pw\\x22),(1", "AlwaysOn", control, "10"].map(String::from));
            let args = args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(",");
            page(200, &format!("o.List = new Array(new WanPPP({args}),null);"))
        }
        ("POST", "/html/ssmp/common/GetRandToken.asp") => {
            r.session_token_posts += 1;
            page(200, &token("ef56"))
        }
        ("POST", "/logout.cgi") if token_ok("ef56") => {
            r.session = false;
            page(200, "bye")
        }
        ("POST", WAN_SET)
            if token_ok(if r.omit_wan_page_token { "ef56" } else { "cd34" })
                && req.target.contains(WAN)
                && !r.refuse_wan =>
        {
            assert!(req.header("Referer").ends_with(WAN_PAGE));
            let flag = req.form("x.X_HW_ConnectionControl");
            r.wan_flags.push_str(&flag);
            if r.expire_on_wan_flag_len == Some(r.wan_flags.len()) {
                r.expire_on_wan_flag_len = None;
                r.session = false;
            }
            if flag == "0" {
                r.online &= r.ignore_disconnect;
            } else if r.stuck_connects > 0 {
                r.stuck_connects -= 1;
            } else {
                r.wan_control = if r.drop_control_after_connect {
                    r.drop_control_after_connect = false;
                    "0"
                } else {
                    "1"
                };
                if !r.online {
                    r.dial();
                }
            }
            page(200, "ok")
        }
        ("POST", REBOOT) if token_ok("cd34") && req.target.contains("ResetBoard") && !r.refuse_reboot => {
            assert!(req.header("Referer").ends_with(HOME));
            r.reboots += 1;
            if !r.ignore_reboot {
                (r.online, r.session, r.down) = (false, false, true);
                let shared = shared.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(250));
                    let mut r = shared.lock().unwrap();
                    (r.down, r.stuck_connects) = (false, 0);
                    r.dial();
                });
            }
            page(200, "ok")
        }
        _ => page(403, "no"),
    }
}

impl Router {
    fn dial(&mut self) {
        self.online = true;
        self.wan_ip += 1;
        self.public_ip = self.next_ips.pop_front().map_or_else(|| format!("3.3.3.{}", self.wan_ip), str::to_owned);
    }
}

impl Mock {
    fn new(mode: &str) -> Self {
        let first = Router { online: true, public_ip: "1.1.1.1".into(), wan_ip: 1, ..Router::default() };
        let router = Arc::new(Mutex::new(first));
        let shared = router.clone();
        let host = serve(move |req| answer(&shared, req));
        let (a, b) = (router.clone(), router.clone());
        let t = TestApp::start(
            move || Some(a.lock().unwrap()).filter(|r| r.online).map(|r| r.public_ip.clone()),
            move || !b.lock().unwrap().down,
        );
        t.post(
            "/api/settings",
            json!({ "reconnect_mode": mode, "zte_host": host, "zte_user": USER, "zte_pass": PASS }),
        );
        Self { router, t }
    }

    fn set(&self, change: impl FnOnce(&mut Router)) {
        change(&mut self.router.lock().unwrap());
    }

    fn read<T>(&self, get: impl FnOnce(&Router) -> T) -> T {
        get(&self.router.lock().unwrap())
    }

    /// Log in the way a person does: fetch the image, type the letters.
    fn type_login(&self) -> Value {
        let captcha = self.t.get("/api/zte/captcha");
        if captcha["ok"] != true {
            return captcha;
        }
        assert!(captcha["image_data_url"].as_str().unwrap().starts_with("data:image/bmp;base64,"));
        let code = self.read(|r| r.code.clone().unwrap());
        self.t.post("/api/zte/login", json!({ "captcha": code.to_lowercase() }))
    }
}

#[test]
fn one_press_from_logged_out_to_a_new_ip() {
    let m = Mock::new("huawei_wan");
    assert!(!m.t.logged_in());
    for press in 1..=2 {
        let done = m.t.change();
        assert_eq!(
            (&done["phase"], &done["changed"], &done["rounds"]),
            (&json!("done"), &json!(true), &json!(1)),
            "{done}"
        );
        assert_eq!(m.read(|r| (r.wan_flags.clone(), r.login_posts, r.reboots)), ("01".repeat(press), 1, 0));
    }
    let history = m.t.get("/api/history")["history"].clone();
    assert_eq!((&history[1]["previous_ip"], &history[1]["ip"]), (&json!("1.1.1.1"), &json!("3.3.3.2")));
    assert_eq!((&history[0]["method"], history.as_array().unwrap().len()), (&json!("huawei_wan"), 2));
    assert!(m.t.logged_in());
    assert_eq!(m.t.post("/api/zte/logout", json!({}))["zte"]["logged_in"], false);
    assert!(!m.read(|r| r.session));
}

#[test]
fn tries_again_when_the_isp_gives_the_same_ip() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.next_ips = ["1.1.1.1", "1.1.1.1", "9.9.9.9"].into());
    let done = m.t.change();
    assert_eq!(
        (&done["changed"], &done["rounds"], &done["ip"]),
        (&json!(true), &json!(3), &json!("9.9.9.9")),
        "{done}"
    );
    assert_eq!(m.read(|r| r.wan_flags.clone()), "010101");
    assert_eq!(m.t.get("/api/history")["history"].as_array().unwrap().len(), 1, "one entry per press");
}

#[test]
fn same_ip_after_every_round_is_not_called_a_success() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.next_ips = ["1.1.1.1"; 9].into());
    let done = m.t.change();
    assert_eq!(
        (&done["phase"], &done["changed"], &done["rounds"]),
        (&json!("done"), &json!(false), &json!(3)),
        "{done}"
    );
    assert!(done["message"].as_str().unwrap().contains("ISP ยังให้ IP เดิม"), "{done}");
    assert_eq!(m.read(|r| (r.wan_flags.clone(), r.reboots, r.online)), ("010101".into(), 0, true));
}

#[test]
fn a_disconnect_that_the_router_ignores_is_reported_as_such() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.ignore_disconnect = true);
    let done = m.t.change();
    assert_eq!(done["changed"], false);
    assert!(done["message"].as_str().unwrap().contains("ยืนยันไม่ได้"), "{done}");
}

#[test]
fn survives_dropped_requests_and_an_ignored_connect() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.drops = vec![WAN_SET, WAN_PAGE, "/", "/getCheckCode.cgi", "/getCheckCode.cgi", "/index.asp"]);
    assert_eq!(m.t.change()["changed"], true);
    assert_eq!(m.read(|r| (r.wan_flags.clone(), r.drops.len(), r.reboots)), ("01".into(), 0, 0));

    m.set(|r| r.stuck_connects = 1);
    assert_eq!(m.t.change()["changed"], true);
    assert_eq!(m.read(|r| (r.wan_flags.clone(), r.reboots)), ("01011".into(), 0));
}

#[test]
fn refused_reconnect_tries_nothing_else() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.refuse_wan = true);
    let done = m.t.change();
    assert!(done["phase"] == "error" && done["message"].as_str().unwrap().contains("Reboot"), "{done}");
    assert_eq!(m.read(|r| (r.wan_flags.clone(), r.reboots, r.online)), (String::new(), 0, true));
}

#[test]
fn internet_that_stays_down_is_recovered_with_one_reboot() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.stuck_connects = 99);
    let done = m.t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &json!(true)), "{done}");
    assert_eq!(m.read(|r| (r.reboots, r.online)), (1, true));
    assert!(!m.t.logged_in());
}

#[test]
fn closing_the_program_midway_leaves_the_wan_connected() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.next_ips = ["1.1.1.1"; 9].into());
    assert_eq!(m.t.post("/api/ip/change", json!({}))["started"], true);
    assert_eq!(m.t.post("/api/ip/change", json!({}))["started"], false, "only one change at a time");
    while !m.read(|r| r.wan_flags.starts_with('0')) {
        thread::sleep(Duration::from_millis(1));
    }
    m.t.app.shutdown();
    assert_eq!(m.read(|r| (r.wan_flags.clone(), r.online, r.session)), ("01".into(), true, false));
    assert_eq!(m.t.post("/api/ip/change", json!({}))["started"], false);
}

#[test]
fn reboot() {
    let m = Mock::new("huawei_reboot");
    let done = m.t.change();
    assert_eq!(
        (&done["phase"], &done["changed"], &done["ip"]),
        (&json!("done"), &json!(true), &json!("3.3.3.2")),
        "{done}"
    );
    assert_eq!(m.read(|r| r.reboots), 1);
    assert!(!m.t.logged_in());

    m.set(|r| r.next_ips = ["3.3.3.2"].into());
    assert_eq!(m.t.change()["changed"], false);

    m.set(|r| r.drops = vec![HOME, REBOOT]);
    assert_eq!(m.t.change()["phase"], "done");
    assert_eq!(m.read(|r| (r.reboots, r.drops.len())), (3, 0), "a dropped command is sent again");

    m.set(|r| r.ignore_reboot = true);
    assert_eq!(m.t.change()["phase"], "error", "accepted but never rebooted");
    m.set(|r| r.refuse_reboot = true);
    assert_eq!(m.t.change()["phase"], "error");
    assert_eq!(m.read(|r| r.reboots), 4);
}

#[test]
fn unreadable_captcha_asks_the_user() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.unreadable = true);
    let done = m.t.change();
    assert_eq!(
        (&done["phase"], &done["pending_method"]),
        (&json!("zte_auth_required"), &json!("huawei_wan")),
        "{done}"
    );
    assert_eq!(m.read(|r| (r.login_posts, r.wan_flags.clone())), (0, String::new()));
    assert_eq!(m.type_login()["ok"], true);
    assert_eq!(m.t.change()["changed"], true);
}

#[test]
fn a_refused_automatic_login_is_never_repeated() {
    let m = Mock::new("huawei_wan");
    m.t.post("/api/settings", json!({ "zte_pass": "wrong" }));
    for _ in 0..3 {
        assert_eq!(m.t.change()["phase"], "zte_auth_required");
        assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], false);
    }
    assert_eq!(m.read(|r| (r.login_posts, r.failures)), (1, 1));
    m.t.post("/api/settings", json!({ "theme": "dark" }));
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], false, "only a new account unblocks it");
    m.t.post("/api/settings", json!({ "zte_pass": PASS }));
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], true);
}

#[test]
fn never_uses_the_last_attempt_before_a_lockout() {
    let m = Mock::new("huawei_wan");
    m.t.post("/api/settings", json!({ "zte_pass": "wrong" }));
    for _ in 0..5 {
        assert_eq!(m.type_login()["ok"], false);
        m.t.post("/api/settings", json!({ "zte_pass": "wrong" })); // even when the block is lifted every time
        assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], false);
    }
    assert_eq!(m.read(|r| r.failures), 2);
}

#[test]
fn login_is_never_sent_twice_for_one_captcha() {
    let m = Mock::new("huawei_wan");
    assert_eq!(m.t.post("/api/zte/login", json!({ "captcha": "abcdef" }))["ok"], false, "no image fetched yet");
    m.set(|r| r.drops = vec!["/login.cgi"]);
    let failed = m.type_login();
    assert!(failed["ok"] == false && !failed["error"].as_str().unwrap().contains("closed"), "{failed}");
    assert_eq!(m.read(|r| (r.login_posts, r.failures)), (1, 0));

    m.set(|r| (r.drops, r.login_posts) = (vec!["/login.cgi"], 0));
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["zte"]["logged_in"], true, "tries again with a new image");
    assert_eq!(m.read(|r| r.login_posts), 2);
    m.set(|r| r.drops = vec!["/"; 3]);
    assert_eq!(m.type_login()["ok"], false);
}

#[test]
fn expired_session_is_noticed_and_renewed() {
    let m = Mock::new("huawei_wan");
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], true);
    assert!(!m.t.app.huawei.expired());
    m.set(|r| r.session = false);
    assert!(m.t.app.huawei.expired() && !m.t.logged_in());
    assert_eq!(m.t.change()["changed"], true);
}

#[test]
fn mid_command_403_on_wan_info_triggers_auto_login() {
    let m = Mock::new("huawei_wan");
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], true);
    m.set(|r| r.force_403 = vec!["/html/bbsp/common/wan_list_cache_wan.asp"]);
    let done = m.t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &json!(true)), "{done}");
    assert_eq!(m.read(|r| (r.login_posts, r.wan_flags.clone(), r.force_403.len())), (2, "01".into(), 0));
}

#[test]
fn mid_command_403_on_wan_page_token_triggers_auto_login() {
    let m = Mock::new("huawei_wan");
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], true);
    m.set(|r| r.force_403 = vec![WAN_PAGE]);
    let done = m.t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &json!(true)), "{done}");
    assert_eq!(m.read(|r| (r.login_posts, r.wan_flags.clone(), r.force_403.len())), (2, "01".into(), 0));
}

#[test]
fn unchanged_settings_save_keeps_auto_blocked_until_account_changes_or_clears() {
    let m = Mock::new("huawei_wan");
    let host = m.t.get("/api/zte/status")["host"].as_str().unwrap().to_owned();
    m.t.post("/api/settings", json!({ "zte_pass": "wrong" }));
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], false);
    assert_eq!(m.read(|r| r.login_posts), 1);

    // Full Settings modal payload with unchanged host/user and blank password must NOT unblock auto_login.
    m.t.post("/api/settings", json!({ "theme": "dark", "zte_host": host, "zte_user": USER, "zte_pass": "" }));
    let blocked = m.t.post("/api/zte/auto-login", json!({}));
    assert_eq!(blocked["ok"], false);
    assert!(blocked["error"].as_str().unwrap().contains("หยุดล็อกอินอัตโนมัติ"), "{blocked}");
    assert_eq!(m.read(|r| r.login_posts), 1);

    // Switching to another host resets auto_blocked without hitting the real default gateway.
    let other_router = Arc::new(Mutex::new(Router { online: true, public_ip: "2.2.2.2".into(), ..Router::default() }));
    let other_shared = other_router.clone();
    let other_host = serve(move |req| answer(&other_shared, req));
    m.t.post("/api/settings", json!({ "zte_host": other_host, "zte_user": USER, "zte_pass": "" }));
    let retried = m.t.post("/api/zte/auto-login", json!({}));
    assert_eq!(retried["ok"], false);
    assert_eq!(other_router.lock().unwrap().login_posts, 1, "changing host must unblock auto_login");

    // Clearing password via clear_zte_pass also resets auto_blocked (next call reports missing credentials).
    m.t.post("/api/settings", json!({ "zte_pass": "", "clear_zte_pass": true }));
    let cleared = m.t.post("/api/zte/auto-login", json!({}));
    assert_eq!(cleared["ok"], false);
    assert!(!cleared["error"].as_str().unwrap().contains("หยุดล็อกอินอัตโนมัติ"), "{cleared}");
}

#[test]
fn wan_control_zero_after_online_triggers_extra_connect() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.drop_control_after_connect = true);
    let done = m.t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &json!(true)), "{done}");
    assert_eq!(m.read(|r| (r.wan_flags.clone(), r.wan_control)), ("011".into(), "1"));
}

#[test]
fn heartbeat_503_does_not_clear_logged_in() {
    let m = Mock::new("huawei_wan");
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], true);
    m.set(|r| r.heartbeat_override = Some((503, "error")));
    assert!(!m.t.app.huawei.expired());
    assert!(m.t.logged_in());
}

#[test]
fn reboot_home_page_drop_keeps_session_and_returns_error() {
    let m = Mock::new("huawei_reboot");
    assert_eq!(m.t.post("/api/zte/auto-login", json!({}))["ok"], true);
    m.set(|r| r.drops = vec![HOME; 12]);
    let done = m.t.change();
    assert_eq!(done["phase"], "error", "{done}");
    assert_eq!(m.read(|r| (r.reboots, r.session)), (0, true));
    assert!(m.t.logged_in());
}

#[test]
fn logout_during_active_change_is_refused() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.stuck_connects = 5);
    assert_eq!(m.t.post("/api/ip/change", json!({}))["started"], true);
    while !m.read(|r| r.wan_flags.starts_with('0')) {
        thread::sleep(Duration::from_millis(1));
    }
    let res = m.t.post("/api/zte/logout", json!({}));
    assert_eq!(res["ok"], false, "{res}");
    assert!(m.read(|r| r.session));
    m.set(|r| r.stuck_connects = 0);
    m.t.app.shutdown();
    assert!(m.read(|r| r.online));
}

#[test]
fn unknown_initial_ip_reports_changed_null() {
    let router =
        Arc::new(Mutex::new(Router { online: true, public_ip: "1.1.1.1".into(), wan_ip: 1, ..Router::default() }));
    let shared = router.clone();
    let host = serve(move |req| answer(&shared, req));
    let hide_first = std::sync::atomic::AtomicBool::new(true);
    let (a, b) = (router.clone(), router);
    let t = TestApp::start(
        move || {
            if hide_first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return None;
            }
            Some(a.lock().unwrap()).filter(|r| r.online).map(|r| r.public_ip.clone())
        },
        move || !b.lock().unwrap().down,
    );
    t.post(
        "/api/settings",
        json!({ "reconnect_mode": "huawei_wan", "zte_host": host, "zte_user": USER, "zte_pass": PASS }),
    );
    let done = t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &Value::Null), "{done}");
}

#[test]
fn login_state_rejects_missing_counter_active_lock_and_non_200() {
    let m = Mock::new("huawei_wan");
    for (status, body, expected_substr) in [
        (200, "<html>unexpected</html>", ""),
        (200, "var LoginTimes = '0';var errloginlockNum = '3';var LockLeftTime = '45';", "45"),
        (500, "var LoginTimes = '0';var errloginlockNum = '3';var LockLeftTime = '0';", ""),
    ] {
        m.set(|r| r.login_page = Some((status, body.to_owned())));
        let res = m.t.get("/api/zte/captcha");
        assert_eq!(res["ok"], false, "status={status} body={body} res={res}");
        if !expected_substr.is_empty() {
            assert!(res["error"].as_str().unwrap().contains(expected_substr), "{res}");
        }
        assert_eq!(m.read(|r| r.login_posts), 0);
    }
}

#[test]
fn wan_page_without_onttoken_falls_back_to_session_token_endpoint() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.omit_wan_page_token = true);
    let done = m.t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &json!(true)), "{done}");
    assert!(m.read(|r| r.session_token_posts >= 2), "must fetch token from GetRandToken.asp for disconnect/connect");
    assert_eq!(m.read(|r| r.wan_flags.clone()), "01");
}

#[test]
fn shutdown_during_wan_up_waits_for_recovery_connect_before_logout() {
    let m = Mock::new("huawei_wan");
    m.set(|r| r.stuck_connects = 1);
    assert_eq!(m.t.post("/api/ip/change", json!({}))["started"], true);
    while m.read(|r| r.wan_flags.len() < 2) {
        thread::sleep(Duration::from_millis(2));
    }
    let app = m.t.app.clone();
    let stopper = thread::spawn(move || app.shutdown());
    thread::sleep(Duration::from_millis(50));
    m.set(|r| r.stuck_connects = 0);
    stopper.join().unwrap();
    let (flags, online, session, reboots) = m.read(|r| (r.wan_flags.clone(), r.online, r.session, r.reboots));
    assert!(flags.len() >= 3, "expected recovery connect after wan_up, got {flags}");
    assert_eq!((online, session, reboots), (true, false, 0));
}

#[test]
fn wait_after_wan_fallback_reboot_auto_logs_in_if_session_expired() {
    let m = Mock::new("huawei_wan");
    m.set(|r| {
        r.stuck_connects = 99;
        r.expire_on_wan_flag_len = Some(2);
    });
    let done = m.t.change();
    assert_eq!((&done["phase"], &done["changed"]), (&json!("done"), &json!(true)), "{done}");
    assert_eq!(m.read(|r| (r.login_posts, r.reboots, r.online)), (2, 1, true));
}
