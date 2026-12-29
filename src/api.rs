//! JSON command dispatcher used by integration tests and headless callers.

use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::app::App;
use crate::{warp, win};

pub struct Answer {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

pub fn handle(app: &Arc<App>, method: &str, path: &str, body: &[u8]) -> Answer {
    let input: Map<String, Value> = if body.is_empty() {
        Map::new()
    } else {
        match serde_json::from_slice(body) {
            Ok(map) => map,
            Err(_) => {
                let err = json!({ "ok": false, "error": "invalid json" });
                return Answer {
                    status: 400,
                    content_type: "application/json; charset=utf-8",
                    body: err.to_string().into_bytes(),
                };
            }
        }
    };
    let (status, value) = route(app, method, path, &input)
        .map_or_else(|| (404, json!({ "ok": false, "error": "not found" })), |value| (200, value));
    Answer { status, content_type: "application/json; charset=utf-8", body: value.to_string().into_bytes() }
}

fn route(app: &Arc<App>, method: &str, path: &str, input: &Map<String, Value>) -> Option<Value> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or("");
    Some(match (method, path) {
        ("GET", "/api/state") => app.state(),
        ("GET", "/api/history") => json!({ "history": app.storage.history(100) }),
        ("DELETE", "/api/history") => json!({ "ok": true, "deleted": app.storage.clear_history() }),
        ("POST", "/api/ip/check") => app.check_ip(),
        ("POST", "/api/ip/change") => app.change_ip(text("method")),
        ("POST", "/api/settings") => app.update_settings(input),
        ("GET", "/api/zte/status") => app.router_status(),
        ("GET", "/api/zte/captcha") => app.captcha(),
        ("POST", "/api/zte/login") => app.login(text("captcha")),
        ("POST", "/api/zte/auto-login") => app.auto_login(),
        ("POST", "/api/zte/logout") => app.logout(),
        ("POST", "/api/upnp/scan") => app.scan_upnp(),
        ("GET", "/api/warp/status") => warp::status(),
        ("POST", "/api/warp/toggle") => {
            app.publish_warp(warp::set_connected(input.get("enable") == Some(&json!(true))))
        }
        ("POST", "/api/warp/mode") => app.publish_warp(warp::set_mode(text("mode"))),
        ("POST", "/api/warp/install") => {
            let res = warp::install();
            if let Some(w) = res.get("warp").cloned() {
                app.publish_warp(w);
            }
            res
        }
        ("POST", "/api/open-url") => json!({ "ok": win::open_url(text("url")) }),
        _ => return None,
    })
}
