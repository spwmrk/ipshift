//! Cloudflare WARP through the official warp-cli.exe, plus guided MSI installation.

use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::win::{self, ElevatedError};

const MODES: [&str; 4] = ["warp", "doh", "warp+doh", "proxy"];
const NOT_FOUND: &str = "ไม่พบ warp-cli.exe ในเครื่อง";
const WARP_MSI_URL: &str = "https://downloads.cloudflareclient.com/v1/download/windows/ga";
const MSI_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const MIN_MSI_BYTES: u64 = 1024 * 1024;
const ERROR_MSI_USER_CANCEL: u32 = 1602;
const ERROR_SUCCESS_REBOOT_REQUIRED: u32 = 3010;

static INSTALLING: AtomicBool = AtomicBool::new(false);

struct InstallGuard;
impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::SeqCst);
    }
}

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn find_cli() -> Option<PathBuf> {
    let on_path = env::var_os("PATH").map(|p| env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let installed = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)", "LOCALAPPDATA"]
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

fn cli(path: &Path, args: &[&str]) -> (i32, String) {
    let mut with_tos = Vec::with_capacity(args.len() + 1);
    with_tos.push("--accept-tos");
    with_tos.extend_from_slice(args);
    let res = win::run(path, &with_tos, Duration::from_secs(10)).unwrap_or_else(|e| (-1, e));
    // Fallback for legacy warp-cli builds that do not accept `--accept-tos`.
    if res.0 != 0 && is_unknown_tos_flag(&res.1) {
        return win::run(path, args, Duration::from_secs(10)).unwrap_or_else(|e| (-1, e));
    }
    res
}

fn is_unknown_tos_flag(out: &str) -> bool {
    let lower = out.to_ascii_lowercase();
    lower.contains("--accept-tos")
        && (lower.contains("unexpected") || lower.contains("unrecognized") || lower.contains("unknown"))
}

fn needs_registration(text: &str) -> bool {
    text.to_ascii_lowercase().contains("registration missing")
}

fn ensure_registered(path: &Path) -> bool {
    let (code, _) = cli(path, &["registration", "new"]);
    if code == 0 {
        return true;
    }
    // Legacy warp-cli subcommand.
    cli(path, &["register"]).0 == 0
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
    let err = if code == 0 || needs_registration(&out) { "" } else { &out };
    state(Some(path), connected, &text, &mode, err)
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
    let (mut code, mut out) = cli(&path, &[command]);
    if enable && code != 0 && needs_registration(&out) && ensure_registered(&path) {
        (code, out) = cli(&path, &[command]);
    }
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

fn verify_msi(path: &Path) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("ไม่พบไฟล์ติดตั้ง: {e}"))?;
    if meta.len() < MIN_MSI_BYTES {
        return Err("ไฟล์ติดตั้งไม่สมบูรณ์".to_owned());
    }
    let mut header = [0u8; 8];
    File::open(path).and_then(|mut f| f.read_exact(&mut header)).map_err(|e| format!("อ่านไฟล์ติดตั้งไม่สำเร็จ: {e}"))?;
    if header != MSI_MAGIC {
        return Err("ไฟล์ที่ดาวน์โหลดไม่ใช่ตัวติดตั้ง MSI".to_owned());
    }
    Ok(())
}

fn download_msi(dest: &Path) -> Result<(), String> {
    let dest_str = dest.to_string_lossy();
    let system_curl = env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("curl.exe"));

    let curl_res = win::run(
        &system_curl,
        &["-fsSL", "--retry", "2", "--connect-timeout", "15", "--max-time", "240", "-o", &dest_str, WARP_MSI_URL],
        Duration::from_secs(260),
    );
    if matches!(curl_res, Ok((0, _))) && verify_msi(dest).is_ok() {
        return Ok(());
    }

    // Fallback to PowerShell when curl.exe is unavailable or blocked.
    let _ = fs::remove_file(dest);
    let escaped = dest_str.replace('\'', "''");
    let script = format!(
        "$ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -UseBasicParsing -Uri '{WARP_MSI_URL}' -OutFile '{escaped}'"
    );
    let ps_res = win::run(Path::new("powershell.exe"), &["-NoProfile", "-Command", &script], Duration::from_secs(260));
    match ps_res {
        Ok((0, _)) => verify_msi(dest),
        Ok((_, out)) => Err(if out.is_empty() {
            "ดาวน์โหลดตัวติดตั้ง WARP ไม่สำเร็จ".to_owned()
        } else {
            out
        }),
        Err(e) => Err(format!("ดาวน์โหลดตัวติดตั้ง WARP ไม่สำเร็จ: {e}")),
    }
}

fn wait_for_service_ready() -> Option<PathBuf> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut found = None;
    while Instant::now() < deadline {
        if let Some(path) = find_cli() {
            found = Some(path.clone());
            let (code, out) = cli(&path, &["status"]);
            if code == 0 || needs_registration(&out) {
                if needs_registration(&out) {
                    let _ = ensure_registered(&path);
                }
                return Some(path);
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
    found
}

fn install_result(ok: bool, cancelled: bool, reboot_required: bool, error: &str, warp: Value) -> Value {
    json!({
        "ok": ok,
        "cancelled": cancelled,
        "reboot_required": reboot_required,
        "error": error,
        "warp": warp,
    })
}

pub fn install() -> Value {
    install_with_progress(|_| {})
}

pub fn install_with_progress<F: Fn(&str)>(on_phase: F) -> Value {
    if find_cli().is_some() {
        return install_result(true, false, false, "", status());
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return install_result(false, false, false, "กำลังติดตั้ง Cloudflare WARP อยู่แล้ว", status());
    }
    let _guard = InstallGuard;

    on_phase("downloading");
    let msi_path = env::temp_dir().join(format!("IPShift-WARP-{}.msi", std::process::id()));
    let _tmp = TempFile(msi_path.clone());
    if let Err(err) = download_msi(&msi_path) {
        crate::log!("warp install download failed: {err}");
        return install_result(false, false, false, &err, status());
    }

    on_phase("installing");
    let msi_args = format!("/i \"{}\" /passive /norestart", msi_path.display());
    let exit_code = match win::run_elevated(Path::new("msiexec.exe"), &msi_args, Duration::from_secs(300)) {
        Ok(code) => code,
        Err(ElevatedError::Cancelled) => {
            return install_result(false, true, false, "", status());
        }
        Err(ElevatedError::TimedOut) => {
            return install_result(false, false, false, "หมดเวลารอการติดตั้ง Cloudflare WARP", status());
        }
        Err(ElevatedError::Failed(err)) => {
            crate::log!("warp install launch failed: {err}");
            return install_result(false, false, false, &format!("เปิดโปรแกรมติดตั้งไม่สำเร็จ: {err}"), status());
        }
    };

    if exit_code == ERROR_MSI_USER_CANCEL {
        return install_result(false, true, false, "", status());
    }
    if exit_code != 0 && exit_code != ERROR_SUCCESS_REBOOT_REQUIRED && find_cli().is_none() {
        crate::log!("warp msiexec failed with exit code {exit_code}");
        return install_result(
            false,
            false,
            false,
            &format!("ติดตั้ง Cloudflare WARP ไม่สำเร็จ (รหัส {exit_code})"),
            status(),
        );
    }

    on_phase("initializing");
    let _ = wait_for_service_ready();
    let current = status();
    let installed = current.get("installed").and_then(Value::as_bool).unwrap_or(false);
    let reboot = exit_code == ERROR_SUCCESS_REBOOT_REQUIRED;
    if installed {
        install_result(true, false, reboot, "", current)
    } else {
        install_result(false, false, reboot, "ติดตั้งเสร็จแล้วแต่ยังไม่พบ warp-cli.exe", current)
    }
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
        assert!(needs_registration("Status update: Disconnected. Reason: Registration Missing"));
        assert!(!needs_registration("Status update: Connected"));
        assert!(is_unknown_tos_flag("error: unexpected argument '--accept-tos' found"));
        assert!(!is_unknown_tos_flag("Status update: Disconnected"));
    }

    #[test]
    fn msi_validation_rejects_bad_files() {
        let dir = env::temp_dir().join(format!("ipshift-msi-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let small = dir.join("small.msi");
        fs::write(&small, b"<html>error</html>").unwrap();
        assert!(verify_msi(&small).is_err());

        let fake_big = dir.join("fake.msi");
        fs::write(&fake_big, vec![0x41u8; MIN_MSI_BYTES as usize]).unwrap();
        assert!(verify_msi(&fake_big).is_err());

        let good = dir.join("good.msi");
        let mut bytes = vec![0u8; MIN_MSI_BYTES as usize];
        bytes[..8].copy_from_slice(&MSI_MAGIC);
        fs::write(&good, &bytes).unwrap();
        assert!(verify_msi(&good).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }
}
