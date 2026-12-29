//! Thin wrappers over the Windows API: DPAPI, registry auto-start, clock, routing table, shell and processes.

use std::io::Read;
use std::mem::offset_of;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use std::{slice, thread};

use base64::{Engine, engine::general_purpose::STANDARD};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, GetLastError,
    LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpForwardTable, MIB_IPFORWARDROW, MIB_IPFORWARDTABLE};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MB_ICONERROR, MessageBoxW, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
};
use windows_sys::core::w;

const DPAPI_PREFIX: &str = "dpapi:";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "CleanChangeIP";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_PIPE_BYTES: u64 = 1024 * 1024;
const PIPE_DRAIN_WAIT: Duration = Duration::from_secs(2);
const MAX_ROUTE_TABLE_BYTES: u32 = 16 * 1024 * 1024;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn encrypt_secret(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    let out = dpapi(plain.as_bytes(), true).ok_or_else(|| format!("CryptProtectData: {}", last_error()))?;
    Ok(format!("{DPAPI_PREFIX}{}", STANDARD.encode(out)))
}

// Values without DPAPI_PREFIX are treated as legacy plaintext.
pub fn decrypt_secret(stored: &str) -> String {
    let Some(data) = stored.strip_prefix(DPAPI_PREFIX) else { return stored.to_owned() };
    let Ok(raw) = STANDARD.decode(data) else {
        crate::log!("dpapi: stored secret is not valid base64");
        return String::new();
    };
    let Some(plain) = dpapi(&raw, false) else {
        crate::log!("dpapi: CryptUnprotectData failed ({})", last_error());
        return String::new();
    };
    String::from_utf8_lossy(&plain).into_owned()
}

fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len().try_into().ok()?, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    // SAFETY: `input` points at `data`, which outlives the call and is only read. On success Windows allocates
    // `output`, which is copied and then released exactly once.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                w!("CleanChangeIP"),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        };
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let bytes = slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(bytes)
    }
}

fn launch_command() -> String {
    std::env::current_exe().map(|exe| format!("\"{}\"", exe.display())).unwrap_or_default()
}

pub fn autostart_enabled() -> bool {
    read_run_value().is_some_and(|value| value.eq_ignore_ascii_case(&launch_command()))
}

fn read_run_value() -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: the buffer and its size in bytes match, and the names are NUL-terminated.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(RUN_VALUE).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let text = String::from_utf16_lossy(&buf[..(size as usize / 2).min(buf.len())]);
    (rc == 0).then(|| text.trim_end_matches('\0').to_owned())
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if enabled == autostart_enabled() {
        return Ok(()); // in particular, "off" never removes an entry that belongs to another copy
    }
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    // SAFETY: all strings are NUL-terminated and outlive the calls; the data size is in bytes.
    let rc = unsafe {
        if enabled {
            let data = wide(&launch_command());
            let size = size_of_val(&data[..]) as u32;
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr().cast(), size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr())
        }
    };
    if rc == 0 || (!enabled && rc == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(rc as i32).to_string())
    }
}

pub fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

pub fn local_time() -> String {
    // SAFETY: an all-zero SYSTEMTIME is valid and the call only fills it in.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

pub fn default_gateway() -> String {
    routed_gateway().unwrap_or_else(|| "192.168.1.1".to_owned())
}

fn routed_gateway() -> Option<String> {
    let mut size = 0u32;
    // SAFETY: the first call only asks for the required buffer size in bytes.
    let first_rc = unsafe { GetIpForwardTable(null_mut(), &mut size, 0) };
    if first_rc != 0 && first_rc != ERROR_INSUFFICIENT_BUFFER {
        return None;
    }
    let mut alloc_size = size.checked_add(1024)?.min(MAX_ROUTE_TABLE_BYTES);
    let min_bytes = size_of::<MIB_IPFORWARDTABLE>() as u32;
    for _ in 0..3 {
        if alloc_size < min_bytes {
            alloc_size = min_bytes;
        }
        let words = (alloc_size as usize).div_ceil(size_of::<u32>());
        let mut buf = vec![0u32; words];
        let buf_bytes = buf.len().checked_mul(size_of::<u32>())?;
        let mut actual = buf_bytes.min(u32::MAX as usize) as u32;
        let table = buf.as_mut_ptr().cast::<MIB_IPFORWARDTABLE>();
        // SAFETY: `buf` is aligned for `u32` (matching `MIB_IPFORWARDTABLE`) and holds at least `actual` bytes.
        let rc = unsafe { GetIpForwardTable(table, &mut actual, 0) };
        if rc == ERROR_INSUFFICIENT_BUFFER {
            let grown = actual.max(alloc_size).saturating_add(1024).min(MAX_ROUTE_TABLE_BYTES);
            if grown <= alloc_size {
                return None;
            }
            alloc_size = grown;
            continue;
        }
        if rc != 0 {
            return None;
        }
        // SAFETY: `GetIpForwardTable` succeeded and `buf` is at least `size_of::<MIB_IPFORWARDTABLE>()` bytes.
        let count = unsafe { (*table).dwNumEntries as usize };
        let header_bytes = offset_of!(MIB_IPFORWARDTABLE, table);
        let rows_bytes = count.checked_mul(size_of::<MIB_IPFORWARDROW>())?;
        if header_bytes.checked_add(rows_bytes)? > buf_bytes {
            return None;
        }
        // SAFETY: `count` rows fit entirely within `buf`, and `table` is aligned for `MIB_IPFORWARDROW`.
        let rows: &[MIB_IPFORWARDROW] =
            unsafe { slice::from_raw_parts(std::ptr::addr_of!((*table).table).cast(), count) };
        return rows
            .iter()
            .filter(|r| r.dwForwardDest == 0 && r.dwForwardMask == 0 && r.dwForwardNextHop != 0)
            .min_by_key(|r| r.dwForwardMetric1)
            .map(|r| std::net::Ipv4Addr::from(r.dwForwardNextHop.to_ne_bytes()).to_string());
    }
    None
}

fn is_safe_http_url(url: &str) -> bool {
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, _)) = url.split_once("://") else { return false };
    if !(scheme.is_ascii() && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))) {
        return false;
    }
    let Some(parsed) = crate::http::Url::parse(url) else { return false };
    parsed.port != 0 && !parsed.host.is_empty()
}

pub fn open_url(url: &str) -> bool {
    if !is_safe_http_url(url) {
        return false;
    }
    // SAFETY: the strings are NUL-terminated and outlive the call.
    unsafe { ShellExecuteW(null_mut(), w!("open"), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32 }
}

pub fn claim_single_instance(name: &str) -> bool {
    // SAFETY: the name is NUL-terminated. When this process wins the claim, the handle is kept open on purpose.
    unsafe {
        let handle = CreateMutexW(null(), 0, wide(name).as_ptr());
        if handle.is_null() {
            crate::log!("single_instance: CreateMutexW failed ({})", last_error());
            return false;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return false;
        }
        true
    }
}

pub fn focus_window(title: &str) {
    // SAFETY: plain calls with a NUL-terminated title and a window handle that was just looked up.
    unsafe {
        let hwnd = FindWindowW(null(), wide(title).as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

pub fn error_box(title: &str, text: &str) {
    // SAFETY: the strings are NUL-terminated and outlive the call.
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), MB_ICONERROR) };
}

pub enum ElevatedError {
    Cancelled,
    TimedOut,
    Failed(String),
}

pub fn run_elevated(program: &Path, args: &str, timeout: Duration) -> Result<u32, ElevatedError> {
    let file_w = wide(&program.to_string_lossy());
    let params_w = wide(args);
    // SAFETY: an all-zero `SHELLEXECUTEINFOW` is valid before setting `cbSize` and fields below.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = w!("runas");
    info.lpFile = file_w.as_ptr();
    info.lpParameters = params_w.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    // SAFETY: `file_w`, `params_w`, and `info` outlive the call; `cbSize` matches `SHELLEXECUTEINFOW`.
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        // SAFETY: reads thread-local Win32 error set by `ShellExecuteExW`.
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return Err(ElevatedError::Cancelled);
        }
        return Err(ElevatedError::Failed(std::io::Error::from_raw_os_error(err as i32).to_string()));
    }
    if info.hProcess.is_null() {
        return Ok(0);
    }
    let wait_ms = timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
    // SAFETY: `info.hProcess` is a valid handle returned by `ShellExecuteExW` and is closed exactly once below.
    unsafe {
        let waited = WaitForSingleObject(info.hProcess, wait_ms);
        let out = if waited == WAIT_OBJECT_0 {
            let mut code = 0u32;
            if GetExitCodeProcess(info.hProcess, &mut code) != 0 {
                Ok(code)
            } else {
                Err(ElevatedError::Failed(last_error().to_string()))
            }
        } else if waited == WAIT_TIMEOUT {
            Err(ElevatedError::TimedOut)
        } else {
            Err(ElevatedError::Failed(last_error().to_string()))
        };
        CloseHandle(info.hProcess);
        out
    }
}

pub fn run(program: &Path, args: &[&str], timeout: Duration) -> Result<(i32, String), String> {
    let mut child = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let drain = |mut pipe: Box<dyn Read + Send>| {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut data = Vec::new();
            let _ = pipe.by_ref().take(MAX_PIPE_BYTES + 1).read_to_end(&mut data);
            if data.len() > MAX_PIPE_BYTES as usize {
                data.truncate(MAX_PIPE_BYTES as usize);
            }
            let _ = tx.send(String::from_utf8_lossy(&data).trim().to_owned());
        });
        rx
    };
    let out = child.stdout.take().map(|p| drain(Box::new(p)));
    let err = child.stderr.take().map(|p| drain(Box::new(p)));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(30)),
            Ok(None) => {
                // Do not block joining the drain threads here: a grandchild may still hold the pipe handle open.
                let _ = child.kill();
                let _ = child.wait();
                return Err("หมดเวลารอโปรแกรม".to_owned());
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("ตรวจสอบสถานะโปรแกรมไม่สำเร็จ: {err}"));
            }
        }
    };
    // Bounded wait so a grandchild inheriting stdout/stderr cannot hang this call indefinitely.
    let text = [out, err]
        .into_iter()
        .flatten()
        .filter_map(|rx| rx.recv_timeout(PIPE_DRAIN_WAIT).ok())
        .collect::<Vec<_>>()
        .join("\n");
    Ok((status.code().unwrap_or(-1), text.trim().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_round_trip() {
        let stored = encrypt_secret("p@ss wörd ไทย").unwrap();
        assert!(stored.starts_with("dpapi:") && !stored.contains("p@ss"));
        assert_eq!(decrypt_secret(&stored), "p@ss wörd ไทย");
        assert_eq!(encrypt_secret("").unwrap(), "");
        assert_eq!(decrypt_secret("old plaintext"), "old plaintext");
        assert_eq!(decrypt_secret("dpapi:AAAA"), "");
        assert_eq!(decrypt_secret("dpapi:not base64!"), "");
    }

    #[test]
    fn system_queries() {
        assert!(default_gateway().parse::<std::net::Ipv4Addr>().is_ok());
        assert_eq!(local_time().len(), 19);
        assert!(!open_url("file:///C:/Windows/System32/calc.exe") && !open_url("calc.exe"));
        let (code, text) = run(Path::new("cmd.exe"), &["/c", "echo hello"], Duration::from_secs(10)).unwrap();
        assert_eq!((code, text.as_str()), (0, "hello"));
        assert!(run(Path::new("no-such-program.exe"), &[], Duration::from_secs(1)).is_err());
    }

    #[test]
    fn url_validation_rejects_malformed_inputs() {
        for ok in ["https://one.one.one.one/", "HTTP://192.168.1.1:8080/x?a=1", "HTTPS://[::1]/"] {
            assert!(is_safe_http_url(ok), "{ok}");
        }
        for bad in [
            "",
            "http://",
            "https:///path",
            "http://:80/",
            "http://example.com:0/",
            "https://example.com/a b",
            " https://example.com/",
            "https://\u{00a0}example.com/",
            "https://example.com/\r\nX: 1",
            "https://example.com/\t",
            "https://example.com/\0ignored",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "htτp://example.com/",
        ] {
            assert!(!is_safe_http_url(bad), "{bad}");
        }
    }

    #[test]
    fn run_enforces_timeout_and_output_cap() {
        let timed_out = run(
            Path::new("powershell.exe"),
            &["-NoProfile", "-Command", "Start-Sleep -Seconds 5"],
            Duration::from_millis(400),
        );
        assert_eq!(timed_out.unwrap_err(), "หมดเวลารอโปรแกรม");

        let (code, text) = run(
            Path::new("powershell.exe"),
            &["-NoProfile", "-Command", "[Console]::Out.Write('A' * 1200000)"],
            Duration::from_secs(15),
        )
        .unwrap();
        assert_eq!(code, 0);
        assert_eq!(text.len(), MAX_PIPE_BYTES as usize);
    }
}
