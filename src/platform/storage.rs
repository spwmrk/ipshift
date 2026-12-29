//! Settings (JSON, secrets encrypted with DPAPI) and IP history (SQLite). Files are shared with the Python version.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, Row, params};
use serde_json::{Map, Value, json};

use crate::{lock, log, win};

pub mod keys {
    pub const LANGUAGE: &str = "language";
    pub const THEME: &str = "theme";
    pub const HOTKEY: &str = "hotkey";
    pub const AUTOSTART: &str = "autostart";
    pub const RECONNECT_MODE: &str = "reconnect_mode";
    pub const ROUTER_HOST: &str = "zte_host";
    pub const ROUTER_USER: &str = "zte_user";
    pub const ROUTER_PASS: &str = "zte_pass";
    pub const FALLBACK_URL: &str = "router_fallback_url";
    pub const FALLBACK_METHOD: &str = "router_fallback_method";
    pub const FALLBACK_USER: &str = "router_fallback_user";
    pub const FALLBACK_PASS: &str = "router_fallback_pass";
}

pub const SECRET_KEYS: [&str; 2] = [keys::ROUTER_PASS, keys::FALLBACK_PASS];

fn defaults() -> Map<String, Value> {
    let mut map = Map::new();
    map.insert(keys::LANGUAGE.into(), json!("th"));
    map.insert(keys::THEME.into(), json!("light"));
    map.insert(keys::HOTKEY.into(), json!("Ctrl+Alt+I"));
    map.insert(keys::AUTOSTART.into(), json!(false));
    map.insert(keys::RECONNECT_MODE.into(), json!("huawei_wan"));
    map.insert(keys::ROUTER_HOST.into(), json!("192.168.1.1"));
    map.insert(keys::ROUTER_USER.into(), json!(""));
    map.insert(keys::ROUTER_PASS.into(), json!(""));
    map.insert(keys::FALLBACK_URL.into(), json!(""));
    map.insert(keys::FALLBACK_METHOD.into(), json!("POST"));
    map.insert(keys::FALLBACK_USER.into(), json!(""));
    map.insert(keys::FALLBACK_PASS.into(), json!(""));
    map
}

/// Settings with decrypted secrets, for use inside the program only.
pub struct Settings(Map<String, Value>);

impl Settings {
    pub fn get(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn language(&self) -> &str {
        self.get(keys::LANGUAGE)
    }

    pub fn theme(&self) -> &str {
        self.get(keys::THEME)
    }

    pub fn hotkey(&self) -> &str {
        self.get(keys::HOTKEY)
    }

    pub fn autostart(&self) -> bool {
        self.flag(keys::AUTOSTART)
    }

    pub fn reconnect_mode(&self) -> &str {
        self.get(keys::RECONNECT_MODE)
    }

    pub fn router_host(&self) -> &str {
        self.get(keys::ROUTER_HOST)
    }

    pub fn router_user(&self) -> &str {
        self.get(keys::ROUTER_USER)
    }

    pub fn router_pass(&self) -> &str {
        self.get(keys::ROUTER_PASS)
    }

    pub fn fallback_url(&self) -> &str {
        self.get(keys::FALLBACK_URL)
    }

    pub fn fallback_method(&self) -> &str {
        self.get(keys::FALLBACK_METHOD)
    }

    pub fn fallback_user(&self) -> &str {
        self.get(keys::FALLBACK_USER)
    }

    pub fn fallback_pass(&self) -> &str {
        self.get(keys::FALLBACK_PASS)
    }

    /// What the UI may see: secrets are replaced by "<key>_set".
    pub fn public(&self) -> Map<String, Value> {
        let known = defaults();
        let mut map: Map<_, _> =
            self.0.iter().filter(|(k, _)| known.contains_key(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        for key in SECRET_KEYS {
            map.insert(format!("{key}_set"), json!(!self.get(key).is_empty()));
            map.insert(key.to_owned(), json!(""));
        }
        map
    }
}

pub struct Entry<'a> {
    pub ip: &'a str,
    pub previous_ip: &'a str,
    pub colo: &'a str,
    pub loc: &'a str,
    pub latency_ms: u32,
    pub duration_sec: f64,
    pub method: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    pub id: i64,
    pub ip: String,
    pub previous_ip: String,
    pub colo: String,
    pub loc: String,
    pub latency_ms: i64,
    pub duration_sec: f64,
    pub method: String,
    pub created_at: String,
}

impl HistoryRow {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "ip": self.ip,
            "previous_ip": self.previous_ip,
            "colo": self.colo,
            "loc": self.loc,
            "latency_ms": self.latency_ms,
            "duration_sec": self.duration_sec,
            "method": self.method,
            "created_at": self.created_at,
        })
    }
}

pub struct Storage {
    settings_path: PathBuf,
    file: Mutex<()>,
    db: Mutex<Connection>,
}

impl Storage {
    pub fn open(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let db = Connection::open(dir.join("history.db")).map_err(|e| e.to_string())?;
        db.execute_batch("PRAGMA busy_timeout = 5000;").map_err(|e| e.to_string())?;
        db.execute(
            "CREATE TABLE IF NOT EXISTS ip_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ip TEXT NOT NULL,
                previous_ip TEXT DEFAULT '',
                colo TEXT DEFAULT '',
                loc TEXT DEFAULT '',
                latency_ms INTEGER DEFAULT 0,
                duration_sec REAL DEFAULT 0.0,
                method TEXT DEFAULT 'upnp',
                created_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { settings_path: dir.join("settings.json"), file: Mutex::new(()), db: Mutex::new(db) })
    }

    /// The file as stored (secrets still encrypted) on top of the defaults.
    fn read_raw(&self) -> Result<Map<String, Value>, String> {
        let mut map = defaults();
        match fs::read(&self.settings_path) {
            Ok(data) => {
                let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
                let stored: Map<String, Value> = serde_json::from_slice(data).map_err(|e| e.to_string())?;
                map.extend(stored);
                Ok(map)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(map),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn settings(&self) -> Settings {
        let _guard = lock(&self.file);
        let mut map = match self.read_raw() {
            Ok(map) => map,
            Err(err) => {
                log!("settings: failed to read settings.json ({err}); using defaults");
                defaults()
            }
        };
        for key in SECRET_KEYS {
            let stored = map.get(key).and_then(Value::as_str).unwrap_or("");
            let plain = win::decrypt_secret(stored);
            map.insert(key.to_owned(), json!(plain));
        }
        Settings(map)
    }

    /// Store known keys only. An empty secret means "unchanged"; "clear_<key>": true removes it.
    pub fn save(&self, updates: &Map<String, Value>) -> Result<(), String> {
        let _guard = lock(&self.file);
        let mut map = match self.read_raw() {
            Ok(map) => map,
            Err(err) => {
                log!("settings: unreadable file kept as settings.json.bad ({err})");
                if let Err(copy_err) = fs::copy(&self.settings_path, self.settings_path.with_extension("json.bad")) {
                    log!("settings: failed to back up unreadable file ({copy_err})");
                }
                defaults()
            }
        };
        for (key, default) in defaults() {
            let Some(value) = updates.get(&key) else { continue };
            if SECRET_KEYS.contains(&key.as_str()) {
                match value.as_str().unwrap_or("") {
                    "" if updates.get(&format!("clear_{key}")) == Some(&json!(true)) => map.insert(key, json!("")),
                    "" => continue,
                    secret => map.insert(key, json!(win::encrypt_secret(secret)?)),
                };
            } else if value.is_boolean() == default.is_boolean() && value.is_string() == default.is_string() {
                map.insert(key, value.clone());
            }
        }
        // Flush and replace the file in one step, so a crash cannot leave half of it.
        let text = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?;
        let temp = self.settings_path.with_extension("json.tmp");
        let written = (|| -> std::io::Result<()> {
            let mut file = File::create(&temp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })();
        if let Err(err) = written {
            let _ = fs::remove_file(&temp);
            return Err(err.to_string());
        }
        if let Err(err) = fs::rename(&temp, &self.settings_path) {
            let _ = fs::remove_file(&temp);
            return Err(err.to_string());
        }
        Ok(())
    }

    pub fn add_history_row(&self, e: &Entry) -> Result<HistoryRow, String> {
        let db = lock(&self.db);
        let duration = (e.duration_sec * 100.0).round() / 100.0;
        db.execute(
            "INSERT INTO ip_history (ip, previous_ip, colo, loc, latency_ms, duration_sec, method, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![e.ip, e.previous_ip, e.colo, e.loc, e.latency_ms, duration, e.method, win::local_time()],
        )
        .and_then(|_| db.query_row("SELECT * FROM ip_history WHERE id = ?", [db.last_insert_rowid()], to_row))
        .map_err(|e| e.to_string())
    }

    pub fn add_history(&self, e: &Entry) -> Result<Value, String> {
        self.add_history_row(e).map(|row| row.to_json())
    }

    pub fn history_rows(&self, limit: u32) -> Vec<HistoryRow> {
        let db = lock(&self.db);
        let read = || -> rusqlite::Result<Vec<HistoryRow>> {
            db.prepare("SELECT * FROM ip_history ORDER BY id DESC LIMIT ?")?.query_map([limit], to_row)?.collect()
        };
        match read() {
            Ok(rows) => rows,
            Err(err) => {
                log!("history: failed to query ip_history ({err})");
                Vec::new()
            }
        }
    }

    pub fn history(&self, limit: u32) -> Vec<Value> {
        self.history_rows(limit).into_iter().map(|row| row.to_json()).collect()
    }

    pub fn clear_history(&self) -> usize {
        match lock(&self.db).execute("DELETE FROM ip_history", []) {
            Ok(deleted) => deleted,
            Err(err) => {
                log!("history: failed to clear ip_history ({err})");
                0
            }
        }
    }
}

fn to_row(row: &Row) -> rusqlite::Result<HistoryRow> {
    let text = |name: &str| row.get::<_, Option<String>>(name).map(Option::unwrap_or_default);
    Ok(HistoryRow {
        id: row.get::<_, i64>("id")?,
        ip: text("ip")?,
        previous_ip: text("previous_ip")?,
        colo: text("colo")?,
        loc: text("loc")?,
        latency_ms: row.get::<_, Option<i64>>("latency_ms")?.unwrap_or(0),
        duration_sec: row.get::<_, Option<f64>>("duration_sec")?.unwrap_or(0.0),
        method: text("method")?,
        created_at: text("created_at")?,
    })
}
