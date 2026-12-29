//! Microbenchmark & allocation audit for Huawei HG8045X6-12 captcha decoding and CRC-32.
//! Run with: `cargo run --release --example bench_captcha`

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use base64::{Engine, engine::general_purpose::STANDARD};
use changeip::CRC32_TABLES;
use changeip::crc32 as live_crc32;
use changeip::huawei::captcha::{GLYPHS, read as live_read};

const WIDTH: i32 = 192;
const HEIGHT: usize = 40;
const STRIDE: usize = 24;
const CELLS: usize = 6;
const FILE_HEADER_LEN: usize = 14;
const MIN_DIB_HEADER_LEN: usize = 40;
const PALETTE_LEN: usize = 8;
const PIXEL_BYTES: usize = STRIDE * HEIGHT;

const ROUNDS: usize = 9;
const BASELINE_PASSES: usize = 10_000;
const FAST_PASSES: usize = 100_000;

struct CountingAlloc;

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        // SAFETY: Delegates directly to the system allocator with the unmodified layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` originate from `System.alloc` above.
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn measure_allocs<R>(f: impl FnOnce() -> R) -> (usize, usize) {
    ALLOC_COUNT.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    COUNTING.store(true, Ordering::Relaxed);
    let out = black_box(f());
    COUNTING.store(false, Ordering::Relaxed);
    let count = ALLOC_COUNT.load(Ordering::Relaxed);
    let bytes = ALLOC_BYTES.load(Ordering::Relaxed);
    drop(black_box(out));
    (count, bytes)
}

// --- Verbatim original baseline (bit-by-bit CRC-32 + linear scan + Option::from_iter) ---

fn baseline_crc32(crc: u32, data: &[u8]) -> u32 {
    !data.iter().fold(!crc, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 })
    })
}

fn baseline_cell_keys(bmp: &[u8]) -> Option<[u32; CELLS]> {
    if !bmp.starts_with(b"BM") {
        return None;
    }
    let u32_at = |at: usize| Some(u32::from_le_bytes(bmp.get(at..at + 4)?.try_into().ok()?));
    let (offset, header, width, height) =
        (u32_at(10)? as usize, u32_at(14)? as usize, u32_at(18)? as i32, u32_at(22)? as i32);
    let bits_per_pixel = u32_at(26)? >> 16;
    let compression = u32_at(30)?;
    if (width, height.unsigned_abs() as usize, bits_per_pixel, compression) != (WIDTH, HEIGHT, 1, 0) {
        return None;
    }
    let palette = bmp.get(header.checked_add(14)?..)?.get(..8)?;
    let brightness = |entry: &[u8]| entry[..3].iter().map(|&b| u32::from(b)).sum::<u32>();
    let invert = if brightness(&palette[4..]) < brightness(&palette[..4]) { 0 } else { u32::MAX };

    let pixels = bmp.get(offset..)?.get(..STRIDE * HEIGHT)?;
    let mut keys = [0u32; CELLS];
    for y in 0..HEIGHT {
        let stored = if height > 0 { HEIGHT - 1 - y } else { y };
        let row = &pixels[STRIDE * stored..][..STRIDE];
        for (key, cell) in keys.iter_mut().zip(row.as_chunks::<4>().0) {
            let value = u32::from_be_bytes(*cell) ^ invert;
            *key = baseline_crc32(*key, &(value & 0x7FFF_FFFF).to_be_bytes());
        }
    }
    Some(keys)
}

fn baseline_read(bmp: &[u8]) -> Option<String> {
    baseline_cell_keys(bmp)?
        .iter()
        .map(|key| GLYPHS.iter().find(|(crc, _)| crc == key).map(|&(_, letter)| letter))
        .collect()
}

// --- Shared hardened zero-copy BMP parser for candidate comparisons ---

#[inline(always)]
fn parse_bmp(bmp: &[u8]) -> Option<(&[[u8; STRIDE]], bool, u8)> {
    if !bmp.starts_with(b"BM") {
        return None;
    }
    let hdr: &[u8; FILE_HEADER_LEN + MIN_DIB_HEADER_LEN] =
        bmp.get(..FILE_HEADER_LEN + MIN_DIB_HEADER_LEN)?.try_into().ok()?;
    let u32_at = |at: usize| u32::from_le_bytes([hdr[at], hdr[at + 1], hdr[at + 2], hdr[at + 3]]);
    let i32_at = |at: usize| i32::from_le_bytes([hdr[at], hdr[at + 1], hdr[at + 2], hdr[at + 3]]);

    let offset = u32_at(10) as usize;
    let header = u32_at(14) as usize;
    let width = i32_at(18);
    let height = i32_at(22);
    let planes_and_bpp = u32_at(26);
    let compression = u32_at(30);

    let bottom_up = if height == HEIGHT as i32 {
        true
    } else if height == -(HEIGHT as i32) {
        false
    } else {
        return None;
    };
    if header < MIN_DIB_HEADER_LEN || width != WIDTH || planes_and_bpp != 0x0001_0001 || compression != 0 {
        return None;
    }
    let palette_start = FILE_HEADER_LEN.checked_add(header)?;
    let palette_end = palette_start.checked_add(PALETTE_LEN)?;
    if offset < palette_end {
        return None;
    }
    let palette = bmp.get(palette_start..palette_end)?;
    let bg_bright = u16::from(palette[0]) + u16::from(palette[1]) + u16::from(palette[2]);
    let fg_bright = u16::from(palette[4]) + u16::from(palette[5]) + u16::from(palette[6]);
    let inv_byte = if fg_bright < bg_bright { 0u8 } else { 0xFFu8 };

    let pixel_end = offset.checked_add(PIXEL_BYTES)?;
    let pixels = bmp.get(offset..pixel_end)?;
    let (rows, _) = pixels.as_chunks::<STRIDE>();
    Some((rows, bottom_up, inv_byte))
}

#[inline(always)]
fn crc_step4_tbl1k(mut state: u32, chunk: [u8; 4]) -> u32 {
    for b in chunk {
        state = (state >> 8) ^ CRC32_TABLES[0][((state ^ u32::from(b)) & 0xFF) as usize];
    }
    state
}

#[inline(always)]
const fn crc_step4_slice4(state: u32, chunk: [u8; 4]) -> u32 {
    let w = state ^ u32::from_le_bytes(chunk);
    CRC32_TABLES[3][(w & 0xFF) as usize]
        ^ CRC32_TABLES[2][((w >> 8) & 0xFF) as usize]
        ^ CRC32_TABLES[1][((w >> 16) & 0xFF) as usize]
        ^ CRC32_TABLES[0][(w >> 24) as usize]
}

fn cell_keys_tbl1k(bmp: &[u8]) -> Option<[u32; CELLS]> {
    let (rows, bottom_up, inv_byte) = parse_bmp(bmp)?;
    let mut states = [u32::MAX; CELLS];
    let mut step_row = |row: &[u8; STRIDE]| {
        let (cells, _) = row.as_chunks::<4>();
        for (state, &cell) in states.iter_mut().zip(cells) {
            let chunk = [(cell[0] ^ inv_byte) & 0x7F, cell[1] ^ inv_byte, cell[2] ^ inv_byte, cell[3] ^ inv_byte];
            *state = crc_step4_tbl1k(*state, chunk);
        }
    };
    if bottom_up {
        for row in rows.iter().rev() {
            step_row(row);
        }
    } else {
        for row in rows {
            step_row(row);
        }
    }
    for state in &mut states {
        *state = !*state;
    }
    Some(states)
}

fn cell_keys_slice4(bmp: &[u8]) -> Option<[u32; CELLS]> {
    let (rows, bottom_up, inv_byte) = parse_bmp(bmp)?;
    let mut states = [u32::MAX; CELLS];
    let mut step_row = |row: &[u8; STRIDE]| {
        let (cells, _) = row.as_chunks::<4>();
        for (state, &cell) in states.iter_mut().zip(cells) {
            let chunk = [(cell[0] ^ inv_byte) & 0x7F, cell[1] ^ inv_byte, cell[2] ^ inv_byte, cell[3] ^ inv_byte];
            *state = crc_step4_slice4(*state, chunk);
        }
    };
    if bottom_up {
        for row in rows.iter().rev() {
            step_row(row);
        }
    } else {
        for row in rows {
            step_row(row);
        }
    }
    for state in &mut states {
        *state = !*state;
    }
    Some(states)
}

// --- Candidate glyph lookup strategies ---

const GLYPHS_SORTED: [(u32, u8); 55] = {
    let mut arr = [(0u32, 0u8); 55];
    let mut i = 0;
    while i < GLYPHS.len() {
        arr[i] = (GLYPHS[i].0, GLYPHS[i].1 as u8);
        i += 1;
    }
    let mut i = 1;
    while i < arr.len() {
        let key = arr[i];
        let mut j = i;
        while j > 0 && arr[j - 1].0 > key.0 {
            arr[j] = arr[j - 1];
            j -= 1;
        }
        arr[j] = key;
        i += 1;
    }
    arr
};

#[inline]
fn lookup_bsearch(key: u32) -> Option<u8> {
    let idx = GLYPHS_SORTED.binary_search_by_key(&key, |&(crc, _)| crc).ok()?;
    Some(GLYPHS_SORTED[idx].1)
}

const GLYPH_SHIFT: u32 = 23;
const GLYPH_MASK: usize = 0x1FF;
const GLYPH_INDEX: [u8; GLYPH_MASK + 1] = {
    let mut table = [u8::MAX; GLYPH_MASK + 1];
    let mut i = 0;
    while i < GLYPHS.len() {
        let slot = ((GLYPHS[i].0 >> GLYPH_SHIFT) as usize) & GLYPH_MASK;
        assert!(table[slot] == u8::MAX);
        table[slot] = i as u8;
        i += 1;
    }
    table
};

#[inline]
fn lookup_index512(key: u32) -> Option<u8> {
    let idx = usize::from(GLYPH_INDEX[((key >> GLYPH_SHIFT) as usize) & GLYPH_MASK]);
    let &(crc, ch) = GLYPHS.get(idx)?;
    (crc == key).then_some(ch as u8)
}

#[rustfmt::skip]
#[inline]
const fn lookup_match(key: u32) -> Option<u8> {
    match key {
        0x49B4F6D7 => Some(b'2'), 0x8CE39A98 => Some(b'3'), 0xF79EADC3 => Some(b'4'), 0x1A5EFCEC => Some(b'5'),
        0x25AFE374 => Some(b'6'), 0x974AD9BE => Some(b'7'), 0xF91214B7 => Some(b'8'), 0xC959488B => Some(b'9'),
        0x951124AD => Some(b'A'), 0xCBC4D465 => Some(b'B'), 0xC476FCE1 => Some(b'C'), 0x8B912FCD => Some(b'D'),
        0x10B74B51 => Some(b'E'), 0x4CF4D1CB => Some(b'F'), 0x7DD562EB => Some(b'G'), 0xA2ADA285 => Some(b'H'),
        0x6B18EEED => Some(b'J'), 0x85F186E9 => Some(b'K'), 0x211DA26A => Some(b'L'), 0x65EF19AD => Some(b'M'),
        0xDD538D74 => Some(b'N'), 0xE4A81B37 => Some(b'P'), 0x79BD373E => Some(b'Q'), 0xA276EEFB => Some(b'R'),
        0x2218E793 => Some(b'S'), 0xFFBE1751 => Some(b'T'), 0x4BEA6C14 => Some(b'U'), 0xB416D74B => Some(b'V'),
        0x5710EABC => Some(b'W'), 0x63AD6EC2 => Some(b'X'), 0xA5C76823 => Some(b'Y'), 0x9DB3895C => Some(b'Z'),
        0x89ACE38B => Some(b'a'), 0x39A3064A => Some(b'b'), 0x842F3269 => Some(b'c'), 0xBAE8AC09 => Some(b'd'),
        0x128C9661 => Some(b'e'), 0xC16F306E => Some(b'f'), 0x4322531C => Some(b'g'), 0x6F6A0602 => Some(b'h'),
        0x4B516B61 => Some(b'j'), 0xFAB3DD86 => Some(b'k'), 0x324A7F15 => Some(b'm'), 0x494FD0DD => Some(b'n'),
        0x8D64AEFC => Some(b'p'), 0xAED476EC => Some(b'q'), 0xFB7FB463 => Some(b'r'), 0xBB74023A => Some(b's'),
        0x3505B259 => Some(b't'), 0xE66F11F3 => Some(b'u'), 0xD68E14E4 => Some(b'v'), 0x97B24608 => Some(b'w'),
        0x57C61354 => Some(b'x'), 0x99A6F02B => Some(b'y'), 0x165E5D7D => Some(b'z'),
        _ => None,
    }
}

fn finish_read(keys: [u32; CELLS], lookup: impl Fn(u32) -> Option<u8>) -> Option<String> {
    let mut bytes = [0u8; CELLS];
    for (slot, &key) in bytes.iter_mut().zip(&keys) {
        *slot = lookup(key)?;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

fn tbl1k_bsearch(bmp: &[u8]) -> Option<String> {
    finish_read(cell_keys_tbl1k(bmp)?, lookup_bsearch)
}

fn slice4_bsearch(bmp: &[u8]) -> Option<String> {
    finish_read(cell_keys_slice4(bmp)?, lookup_bsearch)
}

fn slice4_match(bmp: &[u8]) -> Option<String> {
    finish_read(cell_keys_slice4(bmp)?, lookup_match)
}

fn slice4_index512(bmp: &[u8]) -> Option<String> {
    finish_read(cell_keys_slice4(bmp)?, lookup_index512)
}

fn bench_images<R>(
    name: &str,
    images: &[Vec<u8>],
    passes: usize,
    baseline_ns: Option<f64>,
    f: impl Fn(&[u8]) -> R,
) -> f64 {
    let warmup = passes / 5;
    for _ in 0..warmup {
        for img in images {
            black_box(f(black_box(img.as_slice())));
        }
    }
    let total_calls = (passes * images.len()) as f64;
    let mut samples = [0.0f64; ROUNDS];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..passes {
            for img in images {
                black_box(f(black_box(img.as_slice())));
            }
        }
        *sample = start.elapsed().as_nanos() as f64 / total_calls;
    }
    samples.sort_by(f64::total_cmp);
    let min = samples[0];
    let med = samples[ROUNDS / 2];
    let max = samples[ROUNDS - 1];
    let img_per_sec = 1e9 / med;
    match baseline_ns {
        Some(base) => println!(
            "{name:<22} med={med:7.1} ns  min={min:7.1}  max={max:7.1}  {img_per_sec:>10.0} img/s  {:5.2}x",
            base / med
        ),
        None => {
            println!("{name:<22} med={med:7.1} ns  min={min:7.1}  max={max:7.1}  {img_per_sec:>10.0} img/s   1.00x")
        }
    }
    med
}

fn bench_crc(name: &str, data: &[u8], iters: usize, f: impl Fn(u32, &[u8]) -> u32) -> f64 {
    for _ in 0..iters / 5 {
        black_box(f(0, black_box(data)));
    }
    let mut samples = [0.0f64; ROUNDS];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..iters {
            black_box(f(0, black_box(data)));
        }
        *sample = start.elapsed().as_nanos() as f64 / iters as f64;
    }
    samples.sort_by(f64::total_cmp);
    let med = samples[ROUNDS / 2];
    let mib_s = (data.len() as f64 / (1024.0 * 1024.0)) / (med / 1e9);
    println!("{name:<22} med={med:7.1} ns  {mib_s:8.1} MiB/s");
    med
}

fn main() {
    let fixture: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("../tests/fixtures/huawei_captcha.json")).unwrap();
    let mut labels = Vec::with_capacity(fixture.len());
    let mut images = Vec::with_capacity(fixture.len());
    for (label, data) in fixture {
        labels.push(label);
        images.push(STANDARD.decode(data.as_str().unwrap()).unwrap());
    }

    // Verify all lookup tables and decoders agree across all 55 glyphs and 13 fixtures.
    for &(crc, ch) in &GLYPHS {
        assert_eq!(lookup_bsearch(crc), Some(ch as u8));
        assert_eq!(lookup_index512(crc), Some(ch as u8));
        assert_eq!(lookup_match(crc), Some(ch as u8));
    }
    for (label, img) in labels.iter().zip(&images) {
        let expected = Some(label.as_str());
        assert_eq!(baseline_read(img).as_deref(), expected);
        assert_eq!(tbl1k_bsearch(img).as_deref(), expected);
        assert_eq!(slice4_bsearch(img).as_deref(), expected);
        assert_eq!(slice4_match(img).as_deref(), expected);
        assert_eq!(slice4_index512(img).as_deref(), expected);
        assert_eq!(live_read(img).as_deref(), expected);
    }

    // Allocation audit.
    let valid = &images[0];
    let mut reject_cell5 = valid.clone();
    reject_cell5[62 + STRIDE * 20 + 5 * 4 + 1] ^= 0x18;
    let truncated = &valid[..500];

    println!("=== Allocation Audit ===");
    for (name, (count, bytes)) in [
        ("baseline valid", measure_allocs(|| baseline_read(valid))),
        ("live_read valid", measure_allocs(|| live_read(valid))),
        ("cell_keys_slice4 valid", measure_allocs(|| cell_keys_slice4(valid))),
        ("baseline reject cell5", measure_allocs(|| baseline_read(&reject_cell5))),
        ("live_read reject cell5", measure_allocs(|| live_read(&reject_cell5))),
        ("live_read truncated", measure_allocs(|| live_read(truncated))),
    ] {
        println!("{name:<24} allocs={count}  bytes={bytes}");
    }

    println!("\n=== Decoder Benchmark ({} fixtures, {ROUNDS} rounds) ===", images.len());
    let base_ns = bench_images("baseline", &images, BASELINE_PASSES, None, baseline_read);
    bench_images("tbl1k_bsearch", &images, FAST_PASSES, Some(base_ns), tbl1k_bsearch);
    bench_images("slice4_bsearch", &images, FAST_PASSES, Some(base_ns), slice4_bsearch);
    bench_images("slice4_match", &images, FAST_PASSES, Some(base_ns), slice4_match);
    bench_images("slice4_index512", &images, FAST_PASSES, Some(base_ns), slice4_index512);
    bench_images("live_read", &images, FAST_PASSES, Some(base_ns), live_read);
    bench_images("cell_keys_slice4", &images, FAST_PASSES, Some(base_ns), cell_keys_slice4);

    println!("\n=== CRC-32 Throughput ===");
    let path_40 = b"c:\\users\\alice\\appdata\\local\\ipshift-dir";
    let buf_1k: Vec<u8> = (0..1024usize).map(|i| (i.wrapping_mul(37).wrapping_add(13)) as u8).collect();
    assert_eq!(baseline_crc32(0, path_40), live_crc32(0, path_40));
    assert_eq!(baseline_crc32(0, &buf_1k), live_crc32(0, &buf_1k));

    let b40 = bench_crc("baseline crc32 40B", path_40, 200_000, baseline_crc32);
    let l40 = bench_crc("live crc32 40B", path_40, 1_000_000, live_crc32);
    println!("  40B speedup: {:.2}x", b40 / l40);

    let b1k = bench_crc("baseline crc32 1KiB", &buf_1k, 20_000, baseline_crc32);
    let l1k = bench_crc("live crc32 1KiB", &buf_1k, 200_000, live_crc32);
    println!("  1KiB speedup: {:.2}x", b1k / l1k);
}
