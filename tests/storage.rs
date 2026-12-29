//! Settings and history files, including ones written by the Python version or damaged.

mod common;

use changeip::storage::{Entry, Storage};
use common::TempDir;
use serde_json::{Map, Value, json};

fn map(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn settings_keep_secrets_encrypted_and_private() {
    let dir = TempDir::new();
    let store = Storage::open(&dir.0).unwrap();
    assert_eq!((store.settings().get("theme"), store.settings().get("reconnect_mode")), ("light", "huawei_wan"));
    store
        .save(&map(json!({ "zte_user": "u", "zte_pass": "s3cret-é", "theme": "dark", "junk": 1, "language": 5 })))
        .unwrap();
    store.save(&map(json!({ "zte_pass": "", "hotkey": "Ctrl+Alt+K" }))).unwrap();

    let file = std::fs::read_to_string(dir.0.join("settings.json")).unwrap();
    assert!(file.contains("dpapi:") && !file.contains("s3cret") && !file.contains("junk"));
    let settings = Storage::open(&dir.0).unwrap().settings();
    assert_eq!((settings.get("zte_pass"), settings.get("theme"), settings.get("language")), ("s3cret-é", "dark", "th"));
    let public = Value::from(settings.public());
    assert_eq!((&public["zte_pass"], &public["zte_pass_set"]), (&json!(""), &json!(true)));
    assert!(!public.to_string().contains("s3cret") && !public.to_string().contains("dpapi"));

    store.save(&map(json!({ "zte_pass": "", "clear_zte_pass": true }))).unwrap();
    assert_eq!(store.settings().get("zte_pass"), "");
}

#[test]
fn damaged_settings_are_kept_aside() {
    let dir = TempDir::new();
    std::fs::write(dir.0.join("settings.json"), "{ \"theme\": ").unwrap();
    let store = Storage::open(&dir.0).unwrap();
    assert_eq!(store.settings().get("theme"), "light");
    store.save(&map(json!({ "theme": "dark" }))).unwrap();
    assert_eq!(store.settings().get("theme"), "dark");
    assert_eq!(std::fs::read_to_string(dir.0.join("settings.json.bad")).unwrap(), "{ \"theme\": ");
}

#[test]
fn history() {
    let dir = TempDir::new();
    let store = Storage::open(&dir.0).unwrap();
    for n in 1..=3 {
        let ip = format!("1.1.1.{n}");
        let entry = Entry {
            ip: &ip,
            previous_ip: "",
            colo: "BKK",
            loc: "TH",
            latency_ms: 9,
            duration_sec: 21.126,
            method: "huawei_wan",
        };
        assert_eq!(store.add_history(&entry).unwrap()["duration_sec"], 21.13);
    }
    let rows = store.history(2);
    assert_eq!((rows.len(), &rows[0]["ip"], &rows[1]["ip"]), (2, &json!("1.1.1.3"), &json!("1.1.1.2")));
    assert_eq!((store.clear_history(), store.history(9).len()), (3, 0));
}
