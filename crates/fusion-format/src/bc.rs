//! BC1/BC3 texture encoding for the Switch build.
//!
//! The PC game stores 1,949 MB of pixels across 3,270 images. Uploading that as
//! RGBA8 would need about 2.9 GB of memory, so the packer compresses images the
//! way desktop GPUs (and the Tegra X1) sample them: BC1 for opaque images,
//! BC3 when the image uses alpha.
//!
//! The encoder is deliberately simple: per 4x4 block it takes the darkest and
//! brightest endpoint, quantizes them to RGB565, and picks the nearest palette
//! entry for every pixel. That is the standard BC1 encoder shape, not a guess
//! about the game.

/// One entry of the image pack: BC1, BC3 or uncompressed RGBA8?
pub const FORMAT_BC1: u8 = 0;
pub const FORMAT_BC3: u8 = 1;
/// Lossless rows of RGBA8, used where a shader subtracts two images and
/// lossy block compression would turn the result into noise.
pub const FORMAT_RGBA8: u8 = 2;

pub struct Encoded {
    pub format: u8,
    /// Encoded blocks, top-left first, row by row.
    pub blocks: Vec<u8>,
    /// Padded dimensions (multiples of 4) the blocks cover.
    pub width: u16,
    pub height: u16,
}

pub fn encode(width: u16, height: u16, rgba: &[u8]) -> Encoded {
    let w = width as usize;
    let h = height as usize;
    let pw = (w + 3) & !3;
    let ph = (h + 3) & !3;
    let opaque = rgba.chunks_exact(4).all(|p| p[3] == 255);
    let format = if opaque { FORMAT_BC1 } else { FORMAT_BC3 };
    let block_bytes = if opaque { 8 } else { 16 };
    let mut blocks = vec![0u8; (pw / 4) * (ph / 4) * block_bytes];
    let mut src = [[0u8; 4]; 16];
    let mut out = 0usize;
    for by in 0..ph / 4 {
        for bx in 0..pw / 4 {
            for y in 0..4 {
                for x in 0..4 {
                    let px = bx * 4 + x;
                    let py = by * 4 + y;
                    src[y * 4 + x] = if px < w && py < h {
                        let o = (py * w + px) * 4;
                        [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
                    } else {
                        [0, 0, 0, 0]
                    };
                }
            }
            // BC3 block order is alpha (8 bytes) first, then color (8
            // bytes). BC1 is color only.
            if !opaque {
                let alpha = bc4_alpha_block(&src);
                blocks[out..out + 8].copy_from_slice(&alpha);
                out += 8;
            }
            let color = bc1_color_block(&src, !opaque);
            blocks[out..out + 4].copy_from_slice(&color.0);
            blocks[out + 4..out + 8].copy_from_slice(&color.1);
            out += 8;
        }
    }
    Encoded { format, blocks, width: pw as u16, height: ph as u16 }
}

fn rgb565(c: [u8; 3]) -> u16 {
    let r = (c[0] as u16 * 31 + 127) / 255;
    let g = (c[1] as u16 * 63 + 127) / 255;
    let b = (c[2] as u16 * 31 + 127) / 255;
    (r << 11) | (g << 5) | b
}

fn from565(v: u16) -> [u8; 3] {
    let r = ((v >> 11) & 31) as u32 * 255 / 31;
    let g = ((v >> 5) & 63) as u32 * 255 / 63;
    let b = (v & 31) as u32 * 255 / 31;
    [r as u8, g as u8, b as u8]
}

fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    let dr = a[0] as i32 - b[0] as i32;
    let dg = a[1] as i32 - b[1] as i32;
    let db = a[2] as i32 - b[2] as i32;
    dr * dr + dg * dg + db * db
}

/// BC1 color block. In 4-color mode `c0 > c1`; in 3-color mode `c0 <= c1`
/// (the fourth entry is transparent black). Opaque images use 4-color mode;
/// the reusable transparent index is not needed because alpha uses BC4.
fn bc1_color_block(px: &[[u8; 4]; 16], _allow_transparent: bool) -> ([u8; 4], [u8; 4]) {
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for p in px {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let mut c0 = rgb565(hi);
    let mut c1 = rgb565(lo);
    if c0 < c1 {
        core::mem::swap(&mut c0, &mut c1);
    }
    if c0 == c1 {
        c1 = if c0 > 0 { c0 - 1 } else { 0 };
        if c0 == c1 {
            c0 = c1;
        }
    }
    let a = from565(c0);
    let b = from565(c1);
    let palette = [
        a,
        b,
        [
            ((a[0] as u16 * 2 + b[0] as u16) / 3) as u8,
            ((a[1] as u16 * 2 + b[1] as u16) / 3) as u8,
            ((a[2] as u16 * 2 + b[2] as u16) / 3) as u8,
        ],
        [
            ((a[0] as u16 + b[0] as u16 * 2) / 3) as u8,
            ((a[1] as u16 + b[1] as u16 * 2) / 3) as u8,
            ((a[2] as u16 + b[2] as u16 * 2) / 3) as u8,
        ],
    ];
    let mut bits = 0u32;
    for (i, p) in px.iter().enumerate() {
        let mut best = 0usize;
        let mut best_d = i32::MAX;
        for (k, c) in palette.iter().enumerate() {
            let d = dist([p[0], p[1], p[2]], *c);
            if d < best_d {
                best_d = d;
                best = k;
            }
        }
        bits |= (best as u32) << (i * 2);
    }
    let mut out0 = [0u8; 4];
    let mut out1 = [0u8; 4];
    out0[0..2].copy_from_slice(&c0.to_le_bytes());
    out0[2..4].copy_from_slice(&c1.to_le_bytes());
    out1.copy_from_slice(&bits.to_le_bytes());
    (out0, out1)
}

/// BC4 alpha block, 8-value mode (`a0 > a1`).
fn bc4_alpha_block(px: &[[u8; 4]; 16]) -> [u8; 8] {
    let mut a0 = 0u8;
    let mut a1 = 255u8;
    for p in px {
        a0 = a0.max(p[3]);
        a1 = a1.min(p[3]);
    }
    if a0 == a1 {
        a1 = if a0 > 0 { a0 - 1 } else { 0 };
    }
    if a0 < a1 {
        core::mem::swap(&mut a0, &mut a1);
    }
    let mut palette = [0u8; 8];
    palette[0] = a0;
    palette[1] = a1;
    for i in 0..6 {
        palette[2 + i] = (((6 - i) as u16 * a0 as u16 + (i + 1) as u16 * a1 as u16) / 7) as u8;
    }
    let mut bits = 0u64;
    for (i, p) in px.iter().enumerate() {
        let mut best = 0usize;
        let mut best_d = i32::MAX;
        for (k, v) in palette.iter().enumerate() {
            let d = (*v as i32 - p[3] as i32).abs();
            if d < best_d {
                best_d = d;
                best = k;
            }
        }
        bits |= (best as u64) << (i * 3);
    }
    let mut out = [0u8; 8];
    out[0] = a0;
    out[1] = a1;
    out[2..8].copy_from_slice(&bits.to_le_bytes()[0..6]);
    out
}
