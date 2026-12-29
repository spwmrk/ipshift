//! A tiny HTTP server for mock routers, and an app wired to them instead of the real network.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use changeip::api;
use changeip::app::{App, Env, Timing};
use changeip::huawei::Pace;
use changeip::trace::Trace;
use serde_json::{Value, json};

pub struct Req {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Req {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap()
    }
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or("", |(_, v)| v)
    }
    pub fn form(&self, name: &str) -> String {
        let pairs = self.body.split('&').filter_map(|p| p.split_once('='));
        pairs.filter(|(k, _)| *k == name).map(|(_, v)| unescape(v)).next().unwrap_or_default()
    }
}

fn unescape(text: &str) -> String {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let hex: String = bytes.by_ref().take(2).map(char::from).collect();
                u8::from_str_radix(&hex, 16).unwrap()
            }
            b => b,
        });
    }
    String::from_utf8(out).unwrap()
}

pub struct Resp(pub u16, pub Vec<(&'static str, String)>, pub Vec<u8>);

pub fn page(status: u16, body: &str) -> Option<Resp> {
    Some(Resp(status, vec![], [b"\xef\xbb\xbf", body.as_bytes()].concat())) // the router sends a byte order mark
}

/// Serve until the test ends. `None` closes the connection without an answer.
pub fn serve(handler: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let handler = Arc::new(handler);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let handler = handler.clone();
            thread::spawn(move || {
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let mut first = line.split_whitespace().map(str::to_owned);
                let (method, target) = (first.next().unwrap(), first.next().unwrap());
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let Some((name, value)) = line.trim_end().split_once(": ") else { break };
                    headers.push((name.to_owned(), value.to_owned()));
                }
                let mut req = Req { method, target, headers, body: String::new() };
                let mut body = vec![0; req.header("Content-Length").parse().unwrap_or(0)];
                reader.read_exact(&mut body).unwrap();
                req.body = String::from_utf8(body).unwrap();
                if let Some(Resp(status, headers, body)) = handler(&req) {
                    let extra: String = headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
                    let head = format!("HTTP/1.1 {status} X\r\n{extra}Content-Length: {}\r\n\r\n", body.len());
                    let _ = reader.get_mut().write_all(&[head.as_bytes(), &body].concat());
                }
            });
        }
    });
    host
}

pub struct TestApp {
    pub app: Arc<App>,
    events: Mutex<Receiver<(String, Value)>>,
    _dir: TempDir,
}

pub struct TempDir(pub std::path::PathBuf);
impl TempDir {
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("changeip-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl TestApp {
    pub fn start(
        probe: impl Fn() -> Option<String> + Send + Sync + 'static,
        reachable: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        let dir = TempDir::new();
        let (tx, events) = channel();
        let tx = Mutex::new(tx);
        let ms = Duration::from_millis;
        let mut env = Env::new(dir.0.clone(), move |event, data| {
            let _ = tx.lock().unwrap().send((event.to_owned(), data.clone()));
        });
        env.hotkey = false;
        env.reachable = Box::new(move |_| reachable());
        env.probe = Arc::new(move |_| {
            probe().map_or_else(
                || Trace { error: "offline".into(), ..Trace::default() },
                |ip| Trace { ip, loc: "TH".into(), colo: "BKK".into(), latency_ms: 3, ..Trace::default() },
            )
        });
        env.timing =
            Timing { poll: ms(15), reboot_down: ms(700), reboot_up: ms(5000), wan_up: ms(300), wan_retry: ms(300) };
        env.pace = Pace { gap: ms(4), wan_off: ms(4), drop_check: ms(40), keepalive: Duration::from_secs(3600) };
        Self { app: App::start(env).unwrap(), events: Mutex::new(events), _dir: dir }
    }

    pub fn api(&self, method: &str, path: &str, body: Value) -> Value {
        let answer = api::handle(&self.app, method, path, body.to_string().as_bytes());
        serde_json::from_slice(&answer.body).unwrap()
    }
    pub fn get(&self, path: &str) -> Value {
        self.api("GET", path, json!({}))
    }
    pub fn post(&self, path: &str, body: Value) -> Value {
        self.api("POST", path, body)
    }
    pub fn logged_in(&self) -> bool {
        self.get("/api/zte/status")["logged_in"] == true
    }

    /// Press the main button and wait for the last progress event.
    pub fn change(&self) -> Value {
        let events = self.events.lock().unwrap();
        while events.try_recv().is_ok() {}
        assert_eq!(self.post("/api/ip/change", json!({}))["started"], true);
        loop {
            let (event, data) = events.recv_timeout(Duration::from_secs(10)).expect("the change must finish");
            let phase = data["phase"].as_str().unwrap_or("");
            if event == "progress" && ["done", "error", "zte_auth_required", "upnp_missing"].contains(&phase) {
                assert_eq!(data["changing"], false);
                // Wait for post-result Huawei WAN check before returning to the test.
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while self.app.is_changing() {
                    assert!(std::time::Instant::now() < deadline, "the change must release the run");
                    thread::sleep(Duration::from_millis(5));
                }
                return data;
            }
        }
    }
}
