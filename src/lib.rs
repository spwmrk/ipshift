//! IPShift: request a fresh public IP from the ISP without rebooting the router.

pub mod api;
pub mod app;
pub mod drivers;
pub mod net;
pub mod platform;
pub mod router;

pub use drivers::{huawei, zte};
pub use net::{http, ip_check as trace, upnp, warp};
pub use platform::{hotkey, logger as log, storage, windows as win};

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Lock a mutex even if another thread panicked while it held the lock.
pub(crate) fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where settings, history and log live: the same folder as the Python version.
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("CleanChangeIP")
}

/// IEEE CRC-32 (zlib polynomial `0xEDB8_8320`) using compile-time slicing-by-4 tables.
/// `crc` continues an earlier checksum.
pub const CRC32_TABLES: [[u32; 256]; 4] = {
    let mut tables = [[0u32; 256]; 4];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            bit += 1;
        }
        tables[0][i] = c;
        i += 1;
    }
    let mut t = 1;
    while t < 4 {
        let mut i = 0;
        while i < 256 {
            let prev = tables[t - 1][i];
            tables[t][i] = (prev >> 8) ^ tables[0][(prev & 0xFF) as usize];
            i += 1;
        }
        t += 1;
    }
    tables
};

/// Feed 4 bytes in little-endian order into a raw (inverted) CRC-32 state.
#[inline(always)]
pub(crate) const fn crc32_step4(crc: u32, chunk: [u8; 4]) -> u32 {
    let w = crc ^ u32::from_le_bytes(chunk);
    CRC32_TABLES[3][(w & 0xFF) as usize]
        ^ CRC32_TABLES[2][((w >> 8) & 0xFF) as usize]
        ^ CRC32_TABLES[1][((w >> 16) & 0xFF) as usize]
        ^ CRC32_TABLES[0][(w >> 24) as usize]
}

/// CRC-32 as in zlib; `crc` continues an earlier checksum.
pub fn crc32(crc: u32, data: &[u8]) -> u32 {
    let mut state = !crc;
    let (chunks, tail) = data.as_chunks::<4>();
    for &chunk in chunks {
        state = crc32_step4(state, chunk);
    }
    for &byte in tail {
        state = (state >> 8) ^ CRC32_TABLES[0][((state ^ u32::from(byte)) & 0xFF) as usize];
    }
    !state
}
