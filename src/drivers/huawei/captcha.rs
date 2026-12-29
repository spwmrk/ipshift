//! Reads the login captcha of the Huawei HG8045X6-12 (AIS) so the owner's saved account can log in unattended.
//!
//! The router draws six letters of one fixed font, without noise, into 32-pixel cells of a 192x40 1-bpp BMP. Every
//! letter therefore always has exactly the same pixels, and a checksum per cell is enough to recognise it. Anything
//! unexpected (another size, font or letter) gives `None`, and the user types the code instead.

pub use crate::crc32;

const WIDTH: i32 = 192;
const HEIGHT: usize = 40;
const STRIDE: usize = 24;
const CELLS: usize = 6;
const FILE_HEADER_LEN: usize = 14;
const MIN_DIB_HEADER_LEN: usize = 40;
const PALETTE_LEN: usize = 8;
const PIXEL_BYTES: usize = STRIDE * HEIGHT;

/// CRC-32 of a cell's 40 rows, and its letter. The router never uses 0 O 1 I l i o.
#[rustfmt::skip]
pub const GLYPHS: [(u32, char); 55] = [
    (0x49B4F6D7, '2'), (0x8CE39A98, '3'), (0xF79EADC3, '4'), (0x1A5EFCEC, '5'), (0x25AFE374, '6'),
    (0x974AD9BE, '7'), (0xF91214B7, '8'), (0xC959488B, '9'), (0x951124AD, 'A'), (0xCBC4D465, 'B'),
    (0xC476FCE1, 'C'), (0x8B912FCD, 'D'), (0x10B74B51, 'E'), (0x4CF4D1CB, 'F'), (0x7DD562EB, 'G'),
    (0xA2ADA285, 'H'), (0x6B18EEED, 'J'), (0x85F186E9, 'K'), (0x211DA26A, 'L'), (0x65EF19AD, 'M'),
    (0xDD538D74, 'N'), (0xE4A81B37, 'P'), (0x79BD373E, 'Q'), (0xA276EEFB, 'R'), (0x2218E793, 'S'),
    (0xFFBE1751, 'T'), (0x4BEA6C14, 'U'), (0xB416D74B, 'V'), (0x5710EABC, 'W'), (0x63AD6EC2, 'X'),
    (0xA5C76823, 'Y'), (0x9DB3895C, 'Z'), (0x89ACE38B, 'a'), (0x39A3064A, 'b'), (0x842F3269, 'c'),
    (0xBAE8AC09, 'd'), (0x128C9661, 'e'), (0xC16F306E, 'f'), (0x4322531C, 'g'), (0x6F6A0602, 'h'),
    (0x4B516B61, 'j'), (0xFAB3DD86, 'k'), (0x324A7F15, 'm'), (0x494FD0DD, 'n'), (0x8D64AEFC, 'p'),
    (0xAED476EC, 'q'), (0xFB7FB463, 'r'), (0xBB74023A, 's'), (0x3505B259, 't'), (0xE66F11F3, 'u'),
    (0xD68E14E4, 'v'), (0x97B24608, 'w'), (0x57C61354, 'x'), (0x99A6F02B, 'y'), (0x165E5D7D, 'z'),
];

const GLYPH_SHIFT: u32 = 23;
const GLYPH_MASK: usize = 0x1FF;
const GLYPH_EMPTY: u8 = u8::MAX;

/// Collision-free index table mapping `(crc >> 23) & 0x1FF` to its position in `GLYPHS`.
/// Lookups still verify the full 32-bit CRC-32 so unknown glyphs can never false-match.
const GLYPH_INDEX: [u8; GLYPH_MASK + 1] = {
    let mut table = [GLYPH_EMPTY; GLYPH_MASK + 1];
    let mut i = 0;
    while i < GLYPHS.len() {
        let slot = ((GLYPHS[i].0 >> GLYPH_SHIFT) as usize) & GLYPH_MASK;
        assert!(table[slot] == GLYPH_EMPTY, "GLYPH_INDEX slot collision");
        assert!(i < GLYPH_EMPTY as usize, "GLYPHS index overflow");
        assert!(GLYPHS[i].1.is_ascii(), "glyph must be ASCII");
        table[slot] = i as u8;
        i += 1;
    }
    table
};

/// The six letters, or `None` when any of them is not recognised with certainty.
pub fn read(bmp: &[u8]) -> Option<String> {
    let keys = cell_keys(bmp)?;
    let mut bytes = [0u8; CELLS];
    for (slot, &key) in bytes.iter_mut().zip(&keys) {
        *slot = lookup_glyph_byte(key)?;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

#[inline]
fn lookup_glyph_byte(key: u32) -> Option<u8> {
    let idx = usize::from(GLYPH_INDEX[((key >> GLYPH_SHIFT) as usize) & GLYPH_MASK]);
    let &(crc, ch) = GLYPHS.get(idx)?;
    (crc == key).then_some(ch as u8)
}

#[inline(always)]
fn hash_row(states: &mut [u32; CELLS], row: &[u8; STRIDE], inv_byte: u8) {
    let (cells, _) = row.as_chunks::<4>();
    for (state, &cell) in states.iter_mut().zip(cells) {
        // Skip the first pixel column: a W in the previous cell spills into it.
        let chunk = [(cell[0] ^ inv_byte) & 0x7F, cell[1] ^ inv_byte, cell[2] ^ inv_byte, cell[3] ^ inv_byte];
        *state = crate::crc32_step4(*state, chunk);
    }
}

fn cell_keys(bmp: &[u8]) -> Option<[u32; CELLS]> {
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
    // Require BITMAPINFOHEADER+, planes == 1 (low u16), bits_per_pixel == 1 (high u16), BI_RGB compression == 0.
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

    let mut states = [u32::MAX; CELLS];
    if bottom_up {
        for row in rows.iter().rev() {
            hash_row(&mut states, row, inv_byte);
        }
    } else {
        for row in rows {
            hash_row(&mut states, row, inv_byte);
        }
    }
    for state in &mut states {
        *state = !*state;
    }
    Some(states)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::collections::BTreeSet;

    fn fixture_images() -> Vec<(String, Vec<u8>)> {
        let fixture: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(include_str!("../../../tests/fixtures/huawei_captcha.json")).unwrap();
        fixture.into_iter().map(|(label, data)| (label, STANDARD.decode(data.as_str().unwrap()).unwrap())).collect()
    }

    fn ref_crc32(crc: u32, data: &[u8]) -> u32 {
        !data.iter().fold(!crc, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 })
        })
    }

    fn ref_read(bmp: &[u8]) -> Option<String> {
        if !bmp.starts_with(b"BM") {
            return None;
        }
        let u32_at = |at: usize| Some(u32::from_le_bytes(bmp.get(at..at + 4)?.try_into().ok()?));
        let (offset, header, width, height) =
            (u32_at(10)? as usize, u32_at(14)? as usize, u32_at(18)? as i32, u32_at(22)? as i32);
        let planes_and_bpp = u32_at(26)?;
        let compression = u32_at(30)?;
        if header < 40
            || (width, height.unsigned_abs() as usize, planes_and_bpp, compression) != (WIDTH, HEIGHT, 0x0001_0001, 0)
        {
            return None;
        }
        let palette_end = header.checked_add(14)?.checked_add(8)?;
        if offset < palette_end {
            return None;
        }
        let palette = bmp.get(header + 14..palette_end)?;
        let brightness = |entry: &[u8]| entry[..3].iter().map(|&b| u32::from(b)).sum::<u32>();
        let invert = if brightness(&palette[4..]) < brightness(&palette[..4]) { 0 } else { u32::MAX };
        let pixels = bmp.get(offset..offset.checked_add(STRIDE * HEIGHT)?)?;
        let mut keys = [0u32; CELLS];
        for y in 0..HEIGHT {
            let stored = if height > 0 { HEIGHT - 1 - y } else { y };
            let row = &pixels[STRIDE * stored..][..STRIDE];
            for (key, cell) in keys.iter_mut().zip(row.as_chunks::<4>().0) {
                let value = u32::from_be_bytes(*cell) ^ invert;
                *key = ref_crc32(*key, &(value & 0x7FFF_FFFF).to_be_bytes());
            }
        }
        keys.iter().map(|key| GLYPHS.iter().find(|(crc, _)| crc == key).map(|&(_, letter)| letter)).collect()
    }

    fn make_top_down(bmp: &[u8]) -> Vec<u8> {
        let mut out = bmp.to_vec();
        out[22..26].copy_from_slice(&(-(HEIGHT as i32)).to_le_bytes());
        for y in 0..HEIGHT {
            out[62 + STRIDE * y..62 + STRIDE * (y + 1)]
                .copy_from_slice(&bmp[62 + STRIDE * (HEIGHT - 1 - y)..62 + STRIDE * (HEIGHT - y)]);
        }
        out
    }

    fn make_inverted_palette(bmp: &[u8]) -> Vec<u8> {
        let mut out = bmp.to_vec();
        out[54..58].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x00]);
        out[58..62].copy_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        for byte in &mut out[62..62 + PIXEL_BYTES] {
            *byte ^= 0xFF;
        }
        out
    }

    fn make_extended_header(bmp: &[u8], header_size: u32, extra_gap: usize) -> Vec<u8> {
        let offset = FILE_HEADER_LEN + header_size as usize + PALETTE_LEN + extra_gap;
        let mut out = vec![0u8; offset + PIXEL_BYTES];
        out[..FILE_HEADER_LEN + MIN_DIB_HEADER_LEN].copy_from_slice(&bmp[..FILE_HEADER_LEN + MIN_DIB_HEADER_LEN]);
        let total_len = out.len() as u32;
        out[2..6].copy_from_slice(&total_len.to_le_bytes());
        out[10..14].copy_from_slice(&(offset as u32).to_le_bytes());
        out[14..18].copy_from_slice(&header_size.to_le_bytes());
        let pal_start = FILE_HEADER_LEN + header_size as usize;
        out[pal_start..pal_start + PALETTE_LEN].copy_from_slice(&bmp[54..62]);
        out[offset..offset + PIXEL_BYTES].copy_from_slice(&bmp[62..62 + PIXEL_BYTES]);
        out
    }

    fn xorshift64(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    #[test]
    fn checksum_matches_zlib() {
        assert_eq!(crc32(0, b""), 0);
        assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
        for split in 0..=9 {
            let (a, b) = b"123456789".split_at(split);
            assert_eq!(crc32(crc32(0, a), b), 0xCBF4_3926);
        }
        let buf: Vec<u8> = (0..1024usize).map(|i| (i.wrapping_mul(37).wrapping_add(13)) as u8).collect();
        for seed in [0u32, 1, 0x1234_5678, u32::MAX] {
            for len in (0..=64).chain([127, 128, 1024]) {
                assert_eq!(crc32(seed, &buf[..len]), ref_crc32(seed, &buf[..len]));
            }
        }
    }

    #[test]
    fn glyph_lookup_matches_full_table() {
        for &(crc, ch) in &GLYPHS {
            assert_eq!(lookup_glyph_byte(crc), Some(ch as u8));
            assert_eq!(lookup_glyph_byte(crc ^ 1), None);
            assert_eq!(lookup_glyph_byte(crc ^ (1 << GLYPH_SHIFT)), None);
        }
        assert_eq!(lookup_glyph_byte(0), None);
        assert_eq!(lookup_glyph_byte(u32::MAX), None);
    }

    #[test]
    fn reads_real_images_and_refuses_anything_else() {
        let images = fixture_images();
        assert_eq!(images.len(), 13);
        let mut seen = BTreeSet::new();
        for (label, image) in &images {
            assert_eq!(read(image).as_deref(), Some(label.as_str()));
            seen.extend(label.chars());

            let mut damaged = image.clone();
            damaged[62 + STRIDE * 20 + 1] ^= 0x18;
            for bad in [&damaged[..], &image[..500], &image[..20], b"BM", b"", &b"GIF89a".repeat(200)] {
                assert_eq!(read(bad), None);
            }
        }
        assert_eq!(seen, GLYPHS.iter().map(|&(_, c)| c).collect(), "the images cover every known letter");
    }

    #[test]
    fn column_zero_flip_is_ignored_and_other_columns_rejected() {
        let images = fixture_images();
        let (label, image) = images.iter().find(|(l, _)| l == "WfFmTJ").unwrap();
        assert_eq!(read(image).as_deref(), Some(label.as_str()));

        // Flipping MSB (column 0) in any cell/row must leave recognition unchanged.
        let mut col0 = image.clone();
        for y in 0..HEIGHT {
            for cell in 0..CELLS {
                col0[62 + STRIDE * y + cell * 4] ^= 0x80;
            }
        }
        assert_eq!(read(&col0).as_deref(), Some(label.as_str()));

        // Flipping any bit in columns 1..31 must fail recognition.
        for (byte_off, mask) in [(0, 0x40u8), (0, 0x01), (1, 0x80), (2, 0x10), (3, 0x01)] {
            let mut bad = image.clone();
            bad[62 + STRIDE * 20 + byte_off] ^= mask;
            assert_eq!(read(&bad), None);
        }
    }

    #[test]
    fn reads_top_down_inverted_palette_extended_headers_and_trailing_bytes() {
        let (label, image) = &fixture_images()[0];
        let top_down = make_top_down(image);
        assert_eq!(read(&top_down).as_deref(), Some(label.as_str()));

        let inverted = make_inverted_palette(image);
        assert_eq!(read(&inverted).as_deref(), Some(label.as_str()));

        let both = make_inverted_palette(&top_down);
        assert_eq!(read(&both).as_deref(), Some(label.as_str()));

        for (hdr_size, gap) in [(108, 0), (124, 0), (40, 66)] {
            let ext = make_extended_header(image, hdr_size, gap);
            assert_eq!(read(&ext).as_deref(), Some(label.as_str()));
        }

        let mut padded = image.clone();
        padded.extend_from_slice(&[0xAA; 64]);
        assert_eq!(read(&padded).as_deref(), Some(label.as_str()));

        // Equal palette brightness selects inv_byte = 0xFF (same as bg < fg).
        let mut equal_pal = image.clone();
        equal_pal[54..62].copy_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(read(&equal_pal), ref_read(&equal_pal));
    }

    #[test]
    fn rejects_malformed_headers_and_overflow_values() {
        let (_, base) = &fixture_images()[0];

        let mut bad_magic = base.clone();
        bad_magic[0..2].copy_from_slice(b"BA");
        assert_eq!(read(&bad_magic), None);

        assert_eq!(read(&base[..base.len() - 1]), None);

        for hdr_size in [0u32, 12, 39, u32::MAX] {
            let mut b = base.clone();
            b[14..18].copy_from_slice(&hdr_size.to_le_bytes());
            assert_eq!(read(&b), None, "header={hdr_size}");
        }
        for offset in [0u32, 14, 54, 61, u32::MAX] {
            let mut b = base.clone();
            b[10..14].copy_from_slice(&offset.to_le_bytes());
            assert_eq!(read(&b), None, "offset={offset}");
        }
        for planes in [0u16, 2] {
            let mut b = base.clone();
            b[26..28].copy_from_slice(&planes.to_le_bytes());
            assert_eq!(read(&b), None, "planes={planes}");
        }
        for bpp in [0u16, 4, 8, 24] {
            let mut b = base.clone();
            b[28..30].copy_from_slice(&bpp.to_le_bytes());
            assert_eq!(read(&b), None, "bpp={bpp}");
        }
        for comp in [1u32, 3] {
            let mut b = base.clone();
            b[30..34].copy_from_slice(&comp.to_le_bytes());
            assert_eq!(read(&b), None, "compression={comp}");
        }
        for width in [0i32, 191, 193, -192] {
            let mut b = base.clone();
            b[18..22].copy_from_slice(&width.to_le_bytes());
            assert_eq!(read(&b), None, "width={width}");
        }
        for height in [0i32, 39, 41, -39, -41, i32::MIN] {
            let mut b = base.clone();
            b[22..26].copy_from_slice(&height.to_le_bytes());
            assert_eq!(read(&b), None, "height={height}");
        }
    }

    #[test]
    fn matches_reference_on_mutated_bmps() {
        let images = fixture_images();
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        for i in 0..10_000usize {
            let (_, src) = &images[i % images.len()];
            let mut buf = src.clone();
            match xorshift64(&mut rng) % 4 {
                0 => {
                    let pos = (xorshift64(&mut rng) as usize) % buf.len();
                    buf[pos] ^= (xorshift64(&mut rng) as u8).max(1);
                }
                1 => {
                    let new_len = (xorshift64(&mut rng) as usize) % (buf.len() + 32);
                    buf.resize(new_len, 0x55);
                }
                2 => {
                    buf = make_top_down(&buf);
                    let pos = (xorshift64(&mut rng) as usize) % buf.len();
                    buf[pos] ^= (xorshift64(&mut rng) as u8).max(1);
                }
                _ => {
                    let pos = 10 + ((xorshift64(&mut rng) as usize) % 52);
                    buf[pos] = xorshift64(&mut rng) as u8;
                }
            }
            assert_eq!(read(&buf), ref_read(&buf), "mismatch on mutation {i}");
        }
    }
}
