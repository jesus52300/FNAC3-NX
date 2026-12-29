//! Sound bank for the Switch runtime.
//!
//! The audio bytes of every sample are not part of the packed IR: they are
//! written to their own `sounds.fnac` file, next to `game.fnac` and
//! `assets.fnac`. The IR only keeps the sample name and its length in
//! milliseconds, so the event engine can follow the game's own "sample is
//! playing" logic without decoding audio on the PC.
//!
//! File layout (little endian):
//!
//! ```text
//! magic  "FNACSND1"          8 bytes
//! count  u32
//! count x {
//!   handle  u32
//!   name    u32 length + UTF-8 bytes
//!   data    u32 length + the Ogg Vorbis file
//! }
//! ```

use std::fs;
use std::io;
use std::path::Path;

pub const MAGIC: &[u8; 8] = b"FNACSND1";

#[derive(Debug, Clone)]
pub struct SoundEntry {
    pub handle: u32,
    pub name: String,
    /// The compressed Ogg Vorbis file, exactly as the EXE stores it.
    pub data: Vec<u8>,
}

/// Sample rate and length in milliseconds of an Ogg Vorbis file, from the
/// Vorbis identification header and the granule position of the last page.
/// Returns `None` for data that is not Ogg Vorbis.
pub fn ogg_info(data: &[u8]) -> Option<(u32, f64)> {
    let rate = vorbis_sample_rate(data)?;
    let granule = last_granule(data)?;
    if rate == 0 || granule <= 0 {
        return None;
    }
    Some((rate, granule as f64 * 1000.0 / rate as f64))
}

/// Sample rate from the first `\x01vorbis` packet.
fn vorbis_sample_rate(data: &[u8]) -> Option<u32> {
    let start = data.windows(7).position(|w| w == b"\x01vorbis")?;
    // 0x01 "vorbis", version u32, channels u8, sample rate u32.
    let p = start + 12;
    if p + 4 > data.len() {
        return None;
    }
    Some(u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]))
}

/// Granule position of the last Ogg page. Pages start with `OggS`; the granule
/// is the little-endian signed 64-bit at offset 6.
fn last_granule(data: &[u8]) -> Option<i64> {
    let mut last = None;
    let mut i = 0;
    while i + 14 <= data.len() {
        if &data[i..i + 4] != b"OggS" {
            i += 1;
            continue;
        }
        let g = i64::from_le_bytes([
            data[i + 6],
            data[i + 7],
            data[i + 8],
            data[i + 9],
            data[i + 10],
            data[i + 11],
            data[i + 12],
            data[i + 13],
        ]);
        if g >= 0 {
            last = Some(g);
        }
        // Skip the whole page: header plus segment table plus payload.
        let segments = data[i + 26] as usize;
        if i + 27 + segments > data.len() {
            break;
        }
        let mut size = 0usize;
        for s in 0..segments {
            size += data[i + 27 + s] as usize;
        }
        i += 27 + segments + size;
    }
    last
}

/// Write `sounds.fnac`. Returns the number of bytes written.
pub fn write(path: &Path, entries: &[SoundEntry]) -> io::Result<u64> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for e in entries {
        out.extend_from_slice(&e.handle.to_le_bytes());
        out.extend_from_slice(&(e.name.len() as u32).to_le_bytes());
        out.extend_from_slice(e.name.as_bytes());
        out.extend_from_slice(&(e.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&e.data);
    }
    fs::write(path, &out)?;
    Ok(out.len() as u64)
}
