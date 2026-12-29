//! Writes the compressed image pack the Switch runtime reads.
//!
//! File layout (little endian):
//!
//! ```text
//! magic   "FNACAT01"
//! version u32 = 1
//! count   u32
//! entry[count]:
//!     offset u64   absolute file offset
//!     size   u32   bytes of block data
//!     width  u16   padded width  (multiple of 4)
//!     height u16   padded height (multiple of 4)
//!     format u8    0 = BC1, 1 = BC3, 2 = RGBA8 (lossless)
//!     pad    [u8;3]
//! data blocks, 16-byte aligned
//! ```
//!
//! The pack never enters the repository; the build script writes it next to
//! the user's own copy of the game.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::bc;

pub const MAGIC: &[u8; 8] = b"FNACAT01";
pub const VERSION: u32 = 1;
const ENTRY_SIZE: u64 = 20;

#[derive(Default, Clone)]
struct Entry {
    offset: u64,
    size: u32,
    width: u16,
    height: u16,
    format: u8,
}

pub struct AssetWriter {
    file: File,
    entries: Vec<Entry>,
    data_start: u64,
    next_offset: u64,
    pub written: usize,
}

impl AssetWriter {
    pub fn create(path: &Path, count: usize) -> std::io::Result<Self> {
        let mut file = File::create(path)?;
        let data_start = 20 + ENTRY_SIZE * count as u64;
        let zeros = vec![0u8; data_start as usize];
        file.write_all(&zeros)?;
        Ok(AssetWriter {
            file,
            entries: Vec::with_capacity(count),
            data_start,
            next_offset: data_start,
            written: 0,
        })
    }

    /// Store one image. `rgba` must be `width * height * 4` bytes.
    pub fn push(&mut self, width: u16, height: u16, rgba: &[u8]) -> std::io::Result<()> {
        let enc = bc::encode(width, height, rgba);
        let mut offset = self.next_offset;
        if offset % 16 != 0 {
            offset += 16 - offset % 16;
        }
        if offset > self.next_offset {
            let pad = (offset - self.next_offset) as usize;
            self.file.write_all(&vec![0u8; pad])?;
        }
        self.file.write_all(&enc.blocks)?;
        self.entries.push(Entry {
            offset,
            size: enc.blocks.len() as u32,
            width: enc.width,
            height: enc.height,
            format: enc.format,
        });
        self.next_offset = offset + enc.blocks.len() as u64;
        self.written += 1;
        Ok(())
    }

    /// Store one image as uncompressed RGBA8 (`width * height * 4` bytes).
    /// Used for images a shader subtracts pixel by pixel, where BC1/BC3
    /// loss would produce noise.
    pub fn push_lossless(&mut self, width: u16, height: u16, rgba: &[u8]) -> std::io::Result<()> {
        let mut offset = self.next_offset;
        if offset % 16 != 0 {
            offset += 16 - offset % 16;
        }
        if offset > self.next_offset {
            let pad = (offset - self.next_offset) as usize;
            self.file.write_all(&vec![0u8; pad])?;
        }
        self.file.write_all(rgba)?;
        self.entries.push(Entry {
            offset,
            size: rgba.len() as u32,
            width,
            height,
            format: bc::FORMAT_RGBA8,
        });
        self.next_offset = offset + rgba.len() as u64;
        self.written += 1;
        Ok(())
    }

    /// Store a fully transparent placeholder (for images that failed to
    /// decode). Keeps entry order equal to the image bank index.
    pub fn push_placeholder(&mut self) -> std::io::Result<()> {
        let mut rgba = [0u8; 4 * 16];
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 0;
        }
        self.push(4, 4, &rgba)
    }

    pub fn finish(mut self) -> std::io::Result<usize> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(MAGIC)?;
        self.file.write_all(&VERSION.to_le_bytes())?;
        self.file.write_all(&(self.entries.len() as u32).to_le_bytes())?;
        for e in &self.entries {
            self.file.write_all(&e.offset.to_le_bytes())?;
            self.file.write_all(&e.size.to_le_bytes())?;
            self.file.write_all(&e.width.to_le_bytes())?;
            self.file.write_all(&e.height.to_le_bytes())?;
            self.file.write_all(&[e.format, 0, 0, 0])?;
        }
        debug_assert_eq!(20 + ENTRY_SIZE * self.entries.len() as u64, self.data_start);
        self.file.flush()?;
        Ok(self.written)
    }
}

/// Reads the pack back, for the headless renderer.
pub struct AssetReader {
    file: File,
    entries: Vec<Entry>,
}

impl AssetReader {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let bad = |msg: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, msg);
        let mut file = File::open(path)?;
        let mut head = [0u8; 16];
        file.read_exact(&mut head)?;
        if &head[..8] != MAGIC || head[8..12] != VERSION.to_le_bytes() {
            return Err(bad("not an image pack of this version"));
        }
        let count = u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
        let mut index = vec![0u8; count * ENTRY_SIZE as usize];
        file.read_exact(&mut index)?;
        let entries = index
            .chunks_exact(ENTRY_SIZE as usize)
            .map(|e| Entry {
                offset: u64::from_le_bytes(e[..8].try_into().unwrap()),
                size: u32::from_le_bytes(e[8..12].try_into().unwrap()),
                width: u16::from_le_bytes([e[12], e[13]]),
                height: u16::from_le_bytes([e[14], e[15]]),
                format: e[16],
            })
            .collect();
        Ok(AssetReader { file, entries })
    }

    /// Decode image `index` to RGBA8. Returns the packed size, which is
    /// padded to a multiple of 4 for BC1/BC3 images, and the pixels.
    pub fn read(&mut self, index: usize) -> std::io::Result<Option<(u32, u32, Vec<u8>)>> {
        let Some(e) = self.entries.get(index).cloned() else { return Ok(None) };
        let mut data = vec![0u8; e.size as usize];
        self.file.seek(SeekFrom::Start(e.offset))?;
        self.file.read_exact(&mut data)?;
        let rgba = bc::decode(e.format, e.width, e.height, &data);
        Ok(Some((e.width as u32, e.height as u32, rgba)))
    }
}
