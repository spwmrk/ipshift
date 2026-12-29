//! System-wide hotkey through RegisterHotKey, on a thread with its own message loop.

use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY, WM_QUIT,
};

const HOTKEY_ID: i32 = 1;
const WM_UPDATE: u32 = WM_APP + 1;
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);

/// Parse text like "Ctrl+Alt+I" or "Ctrl+Shift+F9" into (modifiers, virtual key).
pub fn parse(text: &str) -> Result<(u32, u32), String> {
    let (mut mods, mut key) = (MOD_NOREPEAT, None);
    for part in text.split('+').map(|p| p.trim().to_ascii_uppercase()).filter(|p| !p.is_empty()) {
        match part.as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "META" | "SUPER" => mods |= MOD_WIN,
            name => key = Some(virtual_key(name).ok_or_else(|| format!("ไม่รองรับปุ่ม: {name}"))?),
        }
    }
    let key = key.ok_or("ปุ่มลัดต้องมีปุ่มหลัก เช่น A-Z, 0-9 หรือ F1-F12")?;
    Ok((mods, key))
}

fn virtual_key(name: &str) -> Option<u32> {
    Some(match name {
        "SPACE" => 0x20,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "INSERT" => 0x2D,
        "DELETE" => 0x2E,
        _ => match (name.as_bytes(), name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())) {
            (&[c], _) if c.is_ascii_alphanumeric() => u32::from(c),
            (_, Some(n @ 1..=12)) => 0x6F + n,
            _ => return None,
        },
    })
}

type Outcome = Result<(), String>;

pub struct Hotkeys {
    thread_id: u32,
    next_seq: AtomicU64,
    requests: Sender<(u64, String)>,
    outcome: Mutex<Receiver<(u64, Outcome)>>,
    thread: Option<JoinHandle<()>>,
}

impl Hotkeys {
    pub fn start(hotkey: &str, on_press: impl Fn() + Send + 'static) -> (Self, Outcome) {
        let initial = hotkey.to_owned();
        let (id_tx, id_rx) = channel();
        let (req_tx, req_rx) = channel();
        let (res_tx, res_rx) = channel();
        let spawned = thread::Builder::new()
            .name("hotkeys".into())
            .spawn(move || message_loop(&initial, &req_rx, &id_tx, &res_tx, on_press));
        let (thread, thread_id, first) = match spawned {
            Ok(handle) => {
                let id = id_rx.recv().unwrap_or(0);
                let first = if id == 0 {
                    Err("ลงทะเบียนปุ่มลัดไม่สำเร็จ".into())
                } else {
                    wait_for(&res_rx, 0)
                };
                (Some(handle), id, first)
            }
            Err(err) => (None, 0, Err(format!("เริ่มเธรดปุ่มลัดไม่สำเร็จ: {err}"))),
        };
        (Self { thread_id, next_seq: AtomicU64::new(1), requests: req_tx, outcome: Mutex::new(res_rx), thread }, first)
    }

    /// Switch to another hotkey. An invalid text changes nothing.
    pub fn update(&self, hotkey: &str) -> Outcome {
        parse(hotkey)?;
        if self.thread_id == 0 {
            return Err("ลงทะเบียนปุ่มลัดไม่สำเร็จ".into());
        }
        let outcome = crate::lock(&self.outcome);
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        if self.requests.send((seq, hotkey.to_owned())).is_err() || !self.post(WM_UPDATE) {
            return Err("ลงทะเบียนปุ่มลัดไม่สำเร็จ".into());
        }
        wait_for(&outcome, seq)
    }

    fn post(&self, message: u32) -> bool {
        if self.thread_id == 0 {
            return false;
        }
        // SAFETY: `self.thread_id` came from `GetCurrentThreadId` on our worker thread;
        // posting to a thread id is safe even if that thread has ended.
        unsafe { PostThreadMessageW(self.thread_id, message, 0, 0) != 0 }
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        let _ = self.post(WM_QUIT);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn wait_for(outcome: &Receiver<(u64, Outcome)>, seq: u64) -> Outcome {
    let deadline = Instant::now() + REPLY_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match outcome.recv_timeout(remaining) {
            Ok((got, result)) if got == seq => return result,
            Ok(_) => continue,
            Err(_) => return Err("ลงทะเบียนปุ่มลัดไม่สำเร็จ".into()),
        }
    }
}

fn register(hotkey: &str) -> Outcome {
    let (mods, key) = parse(hotkey)?;
    // SAFETY: no window is passed, so the hotkey belongs to the calling thread, which runs a message loop.
    unsafe {
        UnregisterHotKey(null_mut(), HOTKEY_ID);
        if RegisterHotKey(null_mut(), HOTKEY_ID, mods, key) != 0 {
            return Ok(());
        }
    }
    let code = crate::win::last_error().raw_os_error().unwrap_or(0);
    Err(format!("ไม่สามารถลงทะเบียน Hotkey '{hotkey}' (อาจถูกใช้งานโดยแอปอื่น, code={code})"))
}

fn message_loop(
    initial: &str,
    requests: &Receiver<(u64, String)>,
    id: &Sender<u32>,
    outcome: &Sender<(u64, Outcome)>,
    on_press: impl Fn(),
) {
    // SAFETY: `msg` is a valid MSG for every call, and all calls stay on this thread.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE); // creates the queue before the id is handed out
        let _ = id.send(GetCurrentThreadId());
        let _ = outcome.send((0, register(initial)));
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_HOTKEY => on_press(),
                WM_UPDATE => {
                    while let Ok((seq, hotkey)) = requests.try_recv() {
                        let _ = outcome.send((seq, register(&hotkey)));
                    }
                }
                _ => {}
            }
        }
        UnregisterHotKey(null_mut(), HOTKEY_ID);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        assert_eq!(parse("Ctrl+Alt+I"), Ok((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, u32::from(b'I'))));
        assert_eq!(parse(" shift + win + f9 "), Ok((MOD_NOREPEAT | MOD_SHIFT | MOD_WIN, 0x78)));
        assert_eq!(parse("Ctrl+PageUp"), Ok((MOD_NOREPEAT | MOD_CONTROL, 0x21)));
        for bad in ["", "Ctrl+Alt", "Ctrl+F13", "Ctrl+F0", "Ctrl+ก", "Ctrl+Enter"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn registers_updates_and_reports_conflicts() {
        let (first, ok) = Hotkeys::start("Ctrl+Alt+Shift+F11", || {});
        assert_eq!(ok, Ok(()));
        let (second, taken) = Hotkeys::start("Ctrl+Alt+Shift+F11", || {});
        assert!(taken.unwrap_err().contains("Hotkey"));
        assert_eq!(second.update("Ctrl+Alt+Shift+F10"), Ok(()));
        assert!(first.update("Ctrl+").is_err());
        assert!(first.update("Ctrl+Alt+Shift+F10").is_err());
        assert_eq!(first.update("Ctrl+Alt+Shift+F11"), Ok(()));
    }

    #[test]
    fn dead_thread_id_never_posts_and_stale_replies_are_skipped() {
        let (req_tx, _req_rx) = channel();
        let (_res_tx, res_rx) = channel();
        let dead = Hotkeys {
            thread_id: 0,
            next_seq: AtomicU64::new(1),
            requests: req_tx,
            outcome: Mutex::new(res_rx),
            thread: None,
        };
        assert!(!dead.post(WM_QUIT));
        assert!(dead.update("Ctrl+Alt+I").is_err());

        let (tx, rx) = channel();
        tx.send((1, Err("stale".into()))).unwrap();
        tx.send((2, Ok(()))).unwrap();
        assert_eq!(wait_for(&rx, 2), Ok(()));
    }
}
