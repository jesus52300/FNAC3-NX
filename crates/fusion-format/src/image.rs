//! Fusion image bank decoding: LZ4 blocks and the 15/16/24/32-bit pixel
//! layouts, converted to RGBA8.

use crate::{Error, Result};

/// LZ4 block decompression (no frame header).
pub fn lz4_block(src: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut i = 0;
    while i < src.len() {
        let token = src[i];
        i += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            loop {
                let b = *src.get(i).ok_or(Error::from("lz4: truncated literal length"))?;
                i += 1;
                lit += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        if i + lit > src.len() {
            return Err(Error::from("lz4: literal run past end"));
        }
        out.extend_from_slice(&src[i..i + lit]);
        i += lit;
        if i >= src.len() {
            break;
        }
        let offset = u16::from_le_bytes([
            *src.get(i).ok_or(Error::from("lz4: truncated offset"))?,
            *src.get(i + 1).ok_or(Error::from("lz4: truncated offset"))?,
        ]) as usize;
        i += 2;
        if offset == 0 || offset > out.len() {
            return Err(Error::from("lz4: bad match offset"));
        }
        let mut len = (token & 0x0F) as usize + 4;
        if token & 0x0F == 15 {
            loop {
                let b = *src.get(i).ok_or(Error::from("lz4: truncated match length"))?;
                i += 1;
                len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        let start = out.len() - offset;
        for k in 0..len {
            let b = out[start + k];
            out.push(b);
        }
    }
    if out.len() < expected {
        out.resize(expected, 0);
    }
    out.truncate(expected);
    Ok(out)
}

pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Row padding in pixels, as Fusion stores it (pad to 2 bytes, then to the
/// pixel size).
fn pad_pixels(width: usize, bytes_per_px: usize) -> usize {
    let line = width * bytes_per_px;
    let pad = 2 - (line % 2);
    if pad == 2 {
        0
    } else {
        (pad + bytes_per_px - 1) / bytes_per_px
    }
}

/// `graphic_mode` 4 = 24-bit BGR, 6 = 15-bit, 7 = 16-bit, 8 = 32-bit BGRA.
/// `flags` bit 4 = alpha plane, bit 7 = RGBA.
pub fn decode(
    width: u16,
    height: u16,
    graphic_mode: u8,
    flags: u8,
    transparent: u32,
    body: &[u8],
) -> Result<RawImage> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 {
        return Ok(RawImage { width: width as u32, height: height as u32, rgba: Vec::new() });
    }
    let has_alpha = flags & 0x10 != 0;
    let key_r = (transparent & 0xFF) as u8;
    let key_g = ((transparent >> 8) & 0xFF) as u8;
    let key_b = ((transparent >> 16) & 0xFF) as u8;

    let mut rgba = vec![0u8; w * h * 4];

    match graphic_mode {
        4 | 0 | 3 => {
            let stride = (w + pad_pixels(w, 3)) * 3;
            if body.len() < stride * h {
                return Err(Error(format!(
                    "image: mode {} needs {} bytes, got {}",
                    graphic_mode,
                    stride * h,
                    body.len()
                )));
            }
            for y in 0..h {
                let row = &body[y * stride..];
                for x in 0..w {
                    let b = row[x * 3];
                    let g = row[x * 3 + 1];
                    let r = row[x * 3 + 2];
                    let o = (y * w + x) * 4;
                    rgba[o] = r;
                    rgba[o + 1] = g;
                    rgba[o + 2] = b;
                    // The stored transparent colour is RGB (0x00BBGGRR); the
                    // image rows store B, G, R bytes.
                    let keyed = r == key_r && g == key_g && b == key_b;
                    rgba[o + 3] = if keyed { 0 } else { 255 };
                }
            }
            if has_alpha {
                let a_stride = w + ((4 - w % 4) % 4);
                let a_off = stride * h;
                for y in 0..h {
                    if a_off + y * a_stride + w > body.len() {
                        break;
                    }
                    for x in 0..w {
                        rgba[(y * w + x) * 4 + 3] = body[a_off + y * a_stride + x];
                    }
                }
            }
        }
        8 => {
            let stride = (w + pad_pixels(w, 4)) * 4;
            if body.len() < stride * h {
                return Err(Error("image: 32-bit body too short".into()));
            }
            for y in 0..h {
                let row = &body[y * stride..];
                for x in 0..w {
                    let o = (y * w + x) * 4;
                    let b = row[x * 4];
                    let g = row[x * 4 + 1];
                    let r = row[x * 4 + 2];
                    let a = row[x * 4 + 3];
                    rgba[o] = r;
                    rgba[o + 1] = g;
                    rgba[o + 2] = b;
                    if has_alpha || flags & 0x80 != 0 {
                        rgba[o + 3] = a;
                    } else {
                        let keyed = r == key_r && g == key_g && b == key_b;
                        rgba[o + 3] = if keyed { 0 } else { 255 };
                    }
                }
            }
        }
        6 | 7 => {
            let stride = (w + pad_pixels(w, 2)) * 2;
            if body.len() < stride * h {
                return Err(Error("image: 16-bit body too short".into()));
            }
            for y in 0..h {
                let row = &body[y * stride..];
                for x in 0..w {
                    let v = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                    let (r, g, b) = if graphic_mode == 6 {
                        (
                            ((v & 0x7C00) >> 10) as u8 * 8,
                            ((v & 0x03E0) >> 5) as u8 * 8,
                            (v & 0x001F) as u8 * 8,
                        )
                    } else {
                        (
                            ((v & 0xF800) >> 11) as u8 * 8,
                            ((v & 0x07E0) >> 5) as u8 * 4,
                            (v & 0x001F) as u8 * 8,
                        )
                    };
                    let o = (y * w + x) * 4;
                    rgba[o] = r;
                    rgba[o + 1] = g;
                    rgba[o + 2] = b;
                    rgba[o + 3] = 255;
                }
            }
        }
        other => {
            return Err(Error(format!("image: unsupported graphic mode {}", other)));
        }
    }

    Ok(RawImage { width: width as u32, height: height as u32, rgba })
}
