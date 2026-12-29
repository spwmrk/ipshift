//! The ZTE mode against a mock F6107A. Nothing here touches the real network.

mod common;

use std::sync::{Arc, Mutex};

use base64::{Engine, engine::general_purpose::STANDARD};
use common::{Req, Resp, TestApp, serve};
use num_bigint::BigUint;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

// A key made up for this test only.
const PUBLIC: &str = "MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDJt0M1wW40NUGShtFGh65M/V4zIRbn42LB9pB1Tw24v9MhAs0jaqblwtZQANh2Z2V68yJ1zHLQpG3Xcjwibb0699vuR3H2ZYtFJV1ZOf23OxDk/dk4jizIDLGaYQupvCElsVT9BYvIwO3OGIUi/OijZw8RFp9ldGL+FWliDWdUfQIDAQAB";
const MODULUS: &str = "C9B74335C16E3435419286D14687AE4CFD5E332116E7E362C1F690754F0DB8BFD32102CD236AA6E5C2D65000D87667657AF32275CC72D0A46DD7723C226DBD3AF7DBEE4771F6658B45255D5939FDB73B10E4FDD9388E2CC80CB19A610BA9BC2125B154FD058BC8C0EDCE188522FCE8A3670F11169F657462FE1569620D67547D";
const PRIVATE: &str = "1a2fcc6de21aa874717ad03dc2e6425e845602553d60054900dd3d8bbd238ee4784844d0d4d437ae8448c64215d7e93c6765c10781ef35dee2d3a164e52351f966b93544f0b12ca64f5b5e73ae57bcee74dbf63911ea0e906154a6732992b45799b34458b8c0d9366f3b5fcc94bbd80a5d2d5212cbd10a721084bb9eab954d11";

#[derive(Default)]
struct Router {
    session: bool,
    token: u32,
    ip: u32,
    commands: Vec<String>,
}

fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Decrypt the Check header with the private key and strip the PKCS#1 v1.5 padding.
fn open_check(header: &str) -> String {
    let number = |hex: &str| BigUint::parse_bytes(hex.as_bytes(), 16).unwrap();
    let cipher = STANDARD.decode(header).unwrap();
    assert_eq!(cipher.len(), 128);
    let block = BigUint::from_bytes_be(&cipher).modpow(&number(PRIVATE), &number(MODULUS)).to_bytes_be();
    assert_eq!(block[0], 2);
    let end = block.iter().position(|&b| b == 0).unwrap();
    assert!(end > 8);
    String::from_utf8(block[end + 1..].to_vec()).unwrap()
}

fn ok(body: String) -> Option<Resp> {
    Some(Resp(200, vec![], body.into_bytes()))
}

fn answer(r: &mut Router, req: &Req) -> Option<Resp> {
    let signed_in = r.session && req.header("Cookie").contains("SID=s1");
    match (req.method.as_str(), req.target.as_str()) {
        ("GET", "/?_type=loginData&_tag=login_entry") => {
            let cookie = vec![("Set-Cookie", "SID=s1; PATH=/; HttpOnly".to_owned())];
            Some(Resp(200, cookie, json!({ "lockingTime": 0, "sess_token": "first" }).to_string().into()))
        }
        ("GET", "/?_type=hiddenData&_tag=captcha_data") => ok(String::new()),
        ("GET", path) if path.starts_with("/webimg/captcha.jpg") => {
            Some(Resp(200, vec![("Content-Type", "image/png".to_owned())], b"img".to_vec()))
        }
        ("GET", "/?_type=loginData&_tag=login_token") => {
            ok("<ajax_response_xml_root>4711</ajax_response_xml_root>".into())
        }
        ("POST", "/?_type=loginData&_tag=login_entry") => {
            r.session = req.form("Username") == "user"
                && req.form("Password") == hash("pa ss4711")
                && req.form("captcha") == "xyz"
                && req.form("_sessionTOKEN") == "first";
            let error = if r.session { "" } else { "wrong code" };
            ok(json!({ "login_need_refresh": r.session, "loginErrMsg": error, "sess_token": "second" }).to_string())
        }
        ("GET", "/") if signed_in => {
            r.token += 1;
            ok(format!(
                "var _sessionTmpToken = \"old\"; var pubKey = \"-----BEGIN PUBLIC KEY-----\\n{PUBLIC}\\n-----END PUBLIC KEY-----\"; \
                 {{\"IntegCheck\":true}} _sessionTmpToken = \"\\x74{}\";",
                r.token
            ))
        }
        ("GET", "/") => ok("<input id=Frm_Username> login_entry".into()),
        ("POST", path) if path.starts_with("/?_type=menuData&_tag=home_ais_lua.lua") => {
            if !signed_in || !req.body.ends_with(&format!("&_sessionTOKEN=t{}", r.token)) {
                return ok("SessionTimeout".into());
            }
            assert_eq!(open_check(req.header("Check")), hash(&req.body));
            r.commands.push(req.form("IF_ACTION"));
            r.ip += 1;
            ok("<IF_ERRORSTR>SUCC</IF_ERRORSTR>".into())
        }
        ("POST", "/?_type=loginData&_tag=logout_entry") => {
            r.session = false;
            ok(String::new())
        }
        other => panic!("unexpected request {other:?}"),
    }
}

#[test]
fn typed_login_then_reconnect() {
    let router = Arc::new(Mutex::new(Router::default()));
    let (shared, probe) = (router.clone(), router.clone());
    let host = serve(move |req| answer(&mut shared.lock().unwrap(), req));
    let t = TestApp::start(move || Some(format!("5.5.5.{}", probe.lock().unwrap().ip)), || true);
    let account = json!({ "reconnect_mode": "zte_wan", "zte_host": host, "zte_user": "user", "zte_pass": "pa ss" });
    t.post("/api/settings", account);

    assert_eq!(t.change()["phase"], "zte_auth_required");
    let captcha: Value = t.get("/api/zte/captcha");
    assert_eq!(captcha["image_data_url"], "data:image/png;base64,aW1n");
    let refused = t.post("/api/zte/login", json!({ "captcha": "abc" }));
    assert_eq!((&refused["ok"], &refused["error"]), (&json!(false), &json!("wrong code")));
    assert_eq!(t.get("/api/zte/captcha")["ok"], true);
    assert_eq!(t.post("/api/zte/login", json!({ "captcha": " xyz " }))["ok"], true);

    let done = t.change();
    assert_eq!(
        (&done["phase"], &done["changed"], &done["ip"]),
        (&json!("done"), &json!(true), &json!("5.5.5.1")),
        "{done}"
    );
    assert_eq!(router.lock().unwrap().commands, ["InterReconnect"]);
    assert!(t.logged_in());

    router.lock().unwrap().session = false;
    assert_eq!(t.change()["phase"], "zte_auth_required");
    assert!(!t.logged_in());
}
