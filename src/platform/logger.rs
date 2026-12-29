//! Diagnostics in `changeip.log` next to the settings. Callers never pass credentials, tokens or router pages.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const MAX_SIZE: u64 = 512 * 1024;
static FILE: OnceLock<Mutex<File>> = OnceLock::new();

pub fn init(dir: &Path) {
    let path = dir.join("changeip.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(&path, dir.join("changeip.old.log"));
    }
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = FILE.set(Mutex::new(file));
    }
}

pub fn write(line: &str) {
    if let Some(file) = FILE.get() {
        let _ = writeln!(crate::lock(file), "{} {line}", crate::win::local_time());
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::write(&format!($($arg)*)) };
}
