//! Cloudflare WARP through the official warp-cli.exe.

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use crate::win;

const MODES: [&str; 4] = ["warp", "doh", "warp+doh", "proxy"];
const NOT_FOUND: &str = "ไม่พบ warp-cli.exe ในเครื่อง";

fn find_cli() -> Option<PathBuf> {
    let on_path = env::var_os("PATH").map(|p| env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let installed = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(env::var_os)
        .map(|base| PathBuf::from(base).join("Cloudflare").join("Cloudflare WARP"));
    on_path
        .into_iter()
        .filter(|d| d.is_absolute())
        .chain(installed)
        .map(|d| d.join("warp-cli.exe"))
        .find(|p| p.is_file())
}

fn cli(path: &std::path::Path, args: &[&str]) -> (i32, String) {
    win::run(path, args, Duration::from_secs(8)).unwrap_or_else(|e| (-1, e))
}

fn state(path: Option<PathBuf>, connected: bool, text: &str, mode: &str, error: &str) -> Value {
    let cli_path = path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    json!({
        "installed": path.is_some(), "cli_path": cli_path, "connected": connected,
        "status_text": text, "mode": mode, "error": error,
    })
}

pub fn status() -> Value {
    let Some(path) = find_cli() else { return state(None, false, "Not Installed", "warp", "") };
    let (code, out) = cli(&path, &["status"]);
    let text = parse_status(&out);
    let connected = text.to_lowercase().starts_with("connected");
    let (_, settings) = cli(&path, &["settings"]);
    let mode = parse_mode(&settings);
    state(Some(path), connected, &text, &mode, if code == 0 { "" } else { &out })
}

fn parse_status(out: &str) -> String {
    out.lines()
        .find(|l| l.to_lowercase().contains("status update:"))
        .and_then(|l| l.split_once(':'))
        .map_or_else(|| "Disconnected".to_owned(), |(_, text)| text.trim().to_owned())
}

fn parse_mode(settings: &str) -> String {
    let raw = settings
        .lines()
        .find_map(|l| {
            let at = l.to_ascii_lowercase().find("mode:")?;
            Some(l[at + 5..].split_whitespace().next()?.to_ascii_lowercase())
        })
        .unwrap_or_default();
    match raw.as_str() {
        "" => "warp",
        "warpwithdoh" => "warp+doh",
        "warpwithproxy" => "proxy",
        other => other,
    }
    .to_owned()
}

fn with_error(mut status: Value, error: String) -> Value {
    if status["error"] == "" {
        status["error"] = json!(error);
    }
    status
}

pub fn set_connected(enable: bool) -> Value {
    let Some(path) = find_cli() else { return state(None, false, "Not Installed", "warp", NOT_FOUND) };
    let command = if enable { "connect" } else { "disconnect" };
    let (code, out) = cli(&path, &[command]);
    if code == 0 {
        status()
    } else {
        with_error(status(), if out.is_empty() { format!("warp-cli {command} failed") } else { out })
    }
}

pub fn set_mode(mode: &str) -> Value {
    let Some(path) = find_cli() else { return state(None, false, "Not Installed", "warp", NOT_FOUND) };
    if !MODES.contains(&mode) {
        return with_error(status(), format!("ไม่รองรับโหมด: {mode}"));
    }
    // Current versions use "mode"; older ones "set-mode".
    let (code, out) = cli(&path, &["mode", mode]);
    if code != 0 && cli(&path, &["set-mode", mode]).0 != 0 {
        return with_error(
            status(),
            if out.is_empty() {
                format!("เปลี่ยนโหมด WARP เป็น {mode} ไม่สำเร็จ")
            } else {
                out
            },
        );
    }
    let mut now = status();
    now["mode"] = json!(mode);
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        assert_eq!(parse_status("Success\nStatus update: Connected\n"), "Connected");
        assert_eq!(parse_status("Status update: Disconnected. Reason: Manual"), "Disconnected. Reason: Manual");
        assert_eq!(parse_status(""), "Disconnected");
        assert_eq!(parse_mode("Always On: false\n(user set) Mode: WarpWithDoh\n"), "warp+doh");
        assert_eq!((parse_mode("Mode: doh").as_str(), parse_mode("").as_str()), ("doh", "warp"));
    }
}
