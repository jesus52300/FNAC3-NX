//! Decompiles a Fusion 2.5 standalone EXE into [`fusion_core::Game`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use fusion_core::*;
use serde::Serialize;

use crate::assets::AssetWriter;
use crate::crypto::{make_key, ksa, KeyStream};
use crate::image;
use crate::png;
use crate::reader::Reader;
use crate::{Error, Result};

// Chunk ids we consume.
const CHUNK_APP_HEADER: i16 = 8739;
const CHUNK_APP_NAME: i16 = 8740;
const CHUNK_APP_AUTHOR: i16 = 8741;
const CHUNK_FRAME_ITEMS_OLD1: i16 = 8745;
const CHUNK_FRAME_ITEMS_OLD2: i16 = 8767;
const CHUNK_FRAME_HANDLES: i16 = 8747;
const CHUNK_EDITOR_FILENAME: i16 = 8750;
const CHUNK_TARGET_FILENAME: i16 = 8751;
const CHUNK_GLOBAL_VALUES: i16 = 8754;
const CHUNK_GLOBAL_STRINGS: i16 = 8755;
const CHUNK_EXTENSIONS: i16 = 8756;
const CHUNK_COPYRIGHT: i16 = 8763;
const CHUNK_FRAME_ITEMS_25: i16 = 8787;
const CHUNK_FRAME: i16 = 13107;

const FRAME_HEADER: i16 = 13108;
const FRAME_NAME: i16 = 13109;
const FRAME_INSTANCES: i16 = 13112;
const FRAME_FADE_IN: i16 = 13115;
const FRAME_EVENTS: i16 = 13117;
const FRAME_LAYERS: i16 = 13121;
const FRAME_HANDLE: i16 = 13124;
const FRAME_VIRTUAL: i16 = 13122;
const FRAME_LAYER_EFFECTS: i16 = 13125;
const FRAME_EFFECTS: i16 = 13129;

const OBJINFO_HEADER: i16 = 17476;
const OBJINFO_NAME: i16 = 17477;
const OBJINFO_PROPS: i16 = 17478;

const CHUNK_IMAGE_BANK: i16 = 26214;
const CHUNK_SOUND_BANK: i16 = 26216;
const CHUNK_LAST: i16 = 32639;

#[derive(Debug, Clone)]
pub struct DecompileOptions {
    /// Write images and sounds here. Without it, only the IR is produced.
    pub assets_dir: Option<PathBuf>,
    pub want_images: bool,
    pub want_sounds: bool,
    /// Write the BC1/BC3 image pack the Switch runtime reads (`assets.fnac`).
    pub want_assets: bool,
    pub max_images: Option<usize>,
    /// Compose this frame into `preview.bin` / `preview.png`.
    pub preview_frame: Option<usize>,
}

impl Default for DecompileOptions {
    fn default() -> Self {
        DecompileOptions {
            assets_dir: None,
            want_images: true,
            want_sounds: true,
            want_assets: true,
            max_images: None,
            preview_frame: None,
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct DecompileReport {
    pub file: String,
    pub file_size: u64,
    pub game_data_offset: u64,
    pub magic: String,
    pub build: i32,
    pub runtime_version: u16,
    pub chunks: usize,
    pub objects: usize,
    pub frames: usize,
    pub instances: usize,
    pub event_groups: usize,
    pub conditions: usize,
    pub actions: usize,
    pub images: usize,
    pub images_written: usize,
    pub assets_written: usize,
    pub sounds: usize,
    pub sounds_written: usize,
    /// Size of `sounds.fnac`, the audio bank the Switch frontend decodes.
    pub sound_bank_bytes: u64,
    pub image_pixels: u64,
    pub warnings: Vec<String>,
    /// Every condition opcode used by the game, with its occurrence count.
    pub condition_opcodes: BTreeMap<String, u64>,
    /// Every action opcode used by the game, with its occurrence count.
    pub action_opcodes: BTreeMap<String, u64>,
    /// Groups whose byte size did not match the sum of their parts.
    pub group_size_errors: usize,
    /// Conditions/actions whose byte size did not match their parameters.
    pub item_size_errors: usize,
    pub unknown_param_codes: BTreeMap<i16, u64>,
    /// Animation frame indices that fall outside the image bank.
    pub bad_animation_frames: usize,
    pub preview_frame: Option<usize>,
    pub preview_instances: usize,
}

pub struct GameBuilder {
    pub report: DecompileReport,
    unicode: bool,
    build: i32,
    stream: Option<KeyStream>,
    game: Game,
    opts: DecompileOptions,
    handles: Vec<u16>,
    /// Decoded RGBA for the images used by `preview_frame`.
    preview_images: Vec<(usize, image::RawImage)>,
    /// BC1/BC3 pack writer, created when assets are requested.
    asset_writer: Option<AssetWriter>,
    /// Audio bytes for `sounds.fnac`.
    sound_bank: Vec<crate::soundbank::SoundEntry>,
}

/// Open a Fusion EXE and return the game model plus a parse report.
pub fn decompile(path: &Path, opts: &DecompileOptions) -> Result<(Game, DecompileReport)> {
    let data = fs::read(path)?;
    let mut report = DecompileReport {
        file: path.display().to_string(),
        file_size: data.len() as u64,
        ..Default::default()
    };

    let start = find_game_data(&data)?;
    report.game_data_offset = start as u64;
    let magic = &data[start..start + 4];
    report.magic = String::from_utf8_lossy(magic).to_string();

    let mut r = Reader::new(&data[start + 4..]);
    let runtime_version = r.u16()?;
    let _runtime_sub = r.u16()?;
    let _product_version = r.i32()?;
    let build = r.i32()?;
    report.runtime_version = runtime_version;
    report.build = build;
    if !(200..=999).contains(&build) {
        return Err(Error(format!("implausible Fusion build number {}", build)));
    }

    let chunks = read_chunk_list(&mut r)?;
    report.chunks = chunks.len();

    let mut builder = GameBuilder {
        report,
        unicode: magic == b"PAMU",
        build,
        stream: None,
        game: Game::default(),
        opts: opts.clone(),
        handles: Vec::new(),
        preview_images: Vec::new(),
        asset_writer: None,
        sound_bank: Vec::new(),
    };
    builder.game.meta.build = build;
    builder.game.meta.runtime_version = runtime_version;

    // Key materials are plain zlib chunks (never encrypted), so read them
    // before building the cipher.
    let name = builder.plain_string(&chunks, CHUNK_APP_NAME)?;
    let author = builder.plain_string(&chunks, CHUNK_APP_AUTHOR)?;
    let copyright = builder.plain_string(&chunks, CHUNK_COPYRIGHT)?;
    let editor = builder.plain_string(&chunks, CHUNK_EDITOR_FILENAME)?;
    let target = builder.plain_string(&chunks, CHUNK_TARGET_FILENAME)?;
    let parts = if build > 284 {
        [name.as_str(), copyright.as_str(), editor.as_str()]
    } else {
        [editor.as_str(), name.as_str(), copyright.as_str()]
    };
    let key = make_key(parts);
    builder.stream = Some(KeyStream::new(ksa(&key)));
    builder.game.meta.name = name;
    builder.game.meta.author = author;
    builder.game.meta.copyright = copyright;
    builder.game.meta.editor_filename = editor;
    builder.game.meta.target_filename = target;

    // The chunk stream is ordered so objects and frame handles appear before
    // the frames, and the image/sound banks come last. Reading in file order
    // means objects exist before frames reference them, and the frames exist
    // before the banks are read, which is what the preview compositor needs.
    for chunk in &chunks {
        let payload = match builder.decode(chunk.id, chunk.flags, &chunk.raw) {
            Ok(p) => p,
            Err(e) => {
                builder.warn(format!("chunk {} at {:#x}: {}", chunk.id, chunk.offset, e));
                continue;
            }
        };
        if chunk.id == CHUNK_FRAME {
            if let Err(e) = builder.read_frame(&payload, builder.game.frames.len()) {
                builder.warn(format!("frame {}: {}", builder.game.frames.len(), e));
            }
            continue;
        }
        if let Err(e) = builder.handle_top_level(chunk.id, &payload) {
            builder.warn(format!("chunk {}: {}", chunk.id, e));
        }
    }

    builder.validate_animation_frames();
    if let Some(index) = opts.preview_frame {
        builder.write_preview(index)?;
    }
    builder.write_sound_bank()?;
    Ok((builder.game, builder.report))
}

struct Chunk {
    id: i16,
    flags: i16,
    offset: usize,
    raw: Vec<u8>,
}

fn read_chunk_list(r: &mut Reader) -> Result<Vec<Chunk>> {
    let mut out = Vec::new();
    loop {
        let offset = r.pos();
        let id = r.i16()?;
        let flags = r.i16()?;
        let size = r.i32()?;
        if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() && id != CHUNK_LAST {
            eprintln!("top chunk {} {} bytes flags {}", id, size, flags);
        }
        if id == CHUNK_LAST {
            break;
        }
        if size < 0 || size as usize > r.remaining() {
            return Err(Error(format!(
                "chunk {} at {:#x} has an impossible size {}",
                id, offset, size
            )));
        }
        out.push(Chunk { id, flags, offset, raw: r.take(size as usize)?.to_vec() });
    }
    Ok(out)
}

/// Find the PAME/PAMU game data offset.
pub fn find_game_data(data: &[u8]) -> Result<usize> {
    if data.len() < 0x40 || &data[0..2] != b"MZ" {
        return Err(Error::from("not a Windows executable"));
    }
    let pe = u32::from_le_bytes([data[60], data[61], data[62], data[63]]) as usize;
    if pe + 24 > data.len() || &data[pe..pe + 2] != b"PE" {
        return Err(Error::from("missing PE header"));
    }
    let sections = u16::from_le_bytes([data[pe + 6], data[pe + 7]]) as usize;
    let opt_size = u16::from_le_bytes([data[pe + 20], data[pe + 21]]) as usize;
    let mut sec = pe + 24 + opt_size;
    let mut fallback = None;
    for _ in 0..sections {
        if sec + 40 > data.len() {
            break;
        }
        let name_end = data[sec..sec + 8].iter().position(|&b| b == 0).unwrap_or(8);
        let name = &data[sec..sec + name_end];
        let raw_size =
            u32::from_le_bytes([data[sec + 16], data[sec + 17], data[sec + 18], data[sec + 19]])
                as usize;
        let raw_ptr =
            u32::from_le_bytes([data[sec + 20], data[sec + 21], data[sec + 22], data[sec + 23]])
                as usize;
        if name == b".extra" {
            fallback = Some(raw_ptr);
        } else if fallback.is_none() {
            fallback = Some(raw_ptr + raw_size);
        }
        if fallback.is_some() && name != b".extra" {
            fallback = Some(raw_ptr + raw_size);
        }
        sec += 40;
    }
    let start = fallback.ok_or(Error::from("no PE sections"))?;
    // The pack header sits at the section end; the game data follows it.
    let scan_end = (start + 16 * 1024 * 1024).min(data.len());
    let mut pos = start;
    while pos + 4 <= scan_end {
        let m = &data[pos..pos + 4];
        if m == b"PAMU" || m == b"PAME" {
            if pos + 16 <= data.len() {
                return Ok(pos);
            }
        }
        pos += 1;
    }
    Err(Error::from("no PAME/PAMU game data found after the PE sections"))
}

impl GameBuilder {
    fn warn(&mut self, msg: String) {
        if self.report.warnings.len() < 400 {
            self.report.warnings.push(msg);
        }
    }

    fn string_from(&self, r: &mut Reader) -> String {
        if self.unicode {
            r.wstring().unwrap_or_default()
        } else {
            r.cstring().unwrap_or_default()
        }
    }

    /// Decode a chunk payload (zlib and/or the Fusion cipher).
    fn decode(&mut self, id: i16, flags: i16, raw: &[u8]) -> Result<Vec<u8>> {
        match flags {
            0 => Ok(raw.to_vec()),
            1 => {
                if raw.len() < 8 {
                    return Err(Error::from("compressed chunk too short"));
                }
                let comp = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
                if comp > raw.len() - 8 {
                    return Err(Error::from("compressed chunk size past end"));
                }
                inflate(&raw[8..8 + comp])
            }
            2 => {
                let mut out = raw.to_vec();
                self.stream_mut()?.xor(&mut out);
                Ok(out)
            }
            3 => {
                if raw.len() < 4 {
                    return Err(Error::from("encrypted chunk too short"));
                }
                let mut body = raw[4..].to_vec();
                if id & 1 != 0 && self.build > 284 {
                    body[0] ^= (id as u8) ^ ((id >> 8) as u8);
                }
                self.stream_mut()?.xor(&mut body);
                if body.len() < 4 {
                    return Err(Error::from("encrypted chunk too short"));
                }
                let comp = u32::from_le_bytes([body[0], body[1], body[2], body[3]]) as usize;
                if comp > body.len() - 4 {
                    return Err(Error::from("encrypted compressed size past end"));
                }
                inflate(&body[4..4 + comp])
            }
            other => Err(Error(format!("unknown chunk flags {}", other))),
        }
    }

    fn stream_mut(&mut self) -> Result<&mut KeyStream> {
        self.stream.as_mut().ok_or(Error::from("cipher is not initialised"))
    }

    fn plain_string(&mut self, chunks: &[Chunk], id: i16) -> Result<String> {
        for c in chunks {
            if c.id == id {
                let data = self.decode(c.id, c.flags, &c.raw)?;
                let mut r = Reader::new(&data);
                return Ok(self.string_from(&mut r));
            }
        }
        Ok(String::new())
    }

    /// Read a nested chunk list inside an already-decoded payload.
    fn nested_chunks(&mut self, payload: &[u8]) -> Vec<(i16, Vec<u8>)> {
        let mut out = Vec::new();
        let mut r = Reader::new(payload);
        while r.remaining() >= 8 {
            let id = match r.i16() {
                Ok(v) => v,
                Err(_) => break,
            };
            let flags = match r.i16() {
                Ok(v) => v,
                Err(_) => break,
            };
            let size = match r.i32() {
                Ok(v) => v,
                Err(_) => break,
            };
            if id == CHUNK_LAST || size < 0 || size as usize > r.remaining() {
                break;
            }
            let raw = r.take(size as usize).unwrap_or(&[]).to_vec();
            match self.decode(id, flags, &raw) {
                Ok(d) => out.push((id, d)),
                Err(e) => self.warn(format!("sub-chunk {}: {}", id, e)),
            }
        }
        out
    }

    fn handle_top_level(&mut self, id: i16, data: &[u8]) -> Result<()> {
        match id {
            CHUNK_APP_HEADER => self.read_app_header(data)?,
            CHUNK_GLOBAL_VALUES => self.read_global_values(data)?,
            CHUNK_GLOBAL_STRINGS => self.read_global_strings(data)?,
            CHUNK_EXTENSIONS => self.read_extensions(data)?,
            CHUNK_FRAME_ITEMS_OLD1 | CHUNK_FRAME_ITEMS_OLD2 => self.read_objects(data)?,
            8771 | 8794 => {
                self.read_shaders(data)?;
                if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() {
                    self.dump_shaders(data);
                }
            }
            CHUNK_FRAME_HANDLES => self.read_frame_handles(data)?,
            CHUNK_IMAGE_BANK => self.read_images(data)?,
            CHUNK_SOUND_BANK => self.read_sounds(data)?,
            CHUNK_FRAME_ITEMS_25 => {
                self.warn(
                    "2.5+ flat object layout (chunk 8787) is present but not read yet".into(),
                );
            }
            _ => {}
        }
        Ok(())
    }

    fn read_app_header(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        r.i32()?; // size
        r.i16()?; // flags
        self.game.meta.new_flags = r.u16()?;
        self.game.meta.graphics_mode = r.i16()?;
        r.i16()?;
        self.game.meta.window_width = r.i16()? as i32;
        self.game.meta.window_height = r.i16()? as i32;
        r.u32()?; // initial score
        r.u32()?; // initial lives
        r.skip(4 * 18)?;
        r.u32()?; // border colour
        let _frames = r.i32()?;
        self.game.meta.frame_rate = r.i32()?;
        Ok(())
    }

    fn read_global_values(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        let count = r.i16()?.max(0) as usize;
        let mut raw = Vec::with_capacity(count);
        for _ in 0..count {
            raw.push(r.i32()?);
        }
        for i in 0..count {
            let kind = if r.remaining() >= 1 { r.u8()? } else { 0 };
            self.game.global_values.push(GlobalValue {
                value: if kind == 2 {
                    GlobalValueKind::Float(f32::from_bits(raw[i] as u32))
                } else {
                    GlobalValueKind::Int(raw[i])
                },
                kind,
            });
        }
        Ok(())
    }

    fn read_global_strings(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        let count = r.i32()?.max(0) as usize;
        for _ in 0..count {
            self.game.global_strings.push(r.wstring()?);
        }
        Ok(())
    }

    fn read_extensions(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        let count = r.u16()? as usize;
        let _preload = r.u16()?;
        for _ in 0..count {
            let start = r.pos();
            let size = (r.i16()? as i32).unsigned_abs() as usize;
            let handle = r.i16()?;
            let magic = r.i32()?;
            let _version_ls = r.i32()?;
            let _version_ms = r.i32()?;
            let name = self.string_from(&mut r);
            let sub_type = if r.pos() < start + size {
                self.string_from(&mut r)
            } else {
                String::new()
            };
            self.game.extensions.push(Extension { handle, name, sub_type, magic });
            if size == 0 || start + size > data.len() {
                break;
            }
            r.set_pos(start + size);
        }
        Ok(())
    }

    /// Read the project's shader bank. Each entry gives the effect file name
    /// and the named parameters (with their Fusion types) that objects using
    /// that effect store in chunk 17480.
    fn read_shaders(&mut self, data: &[u8]) -> Result<()> {
        if !self.game.shaders.is_empty() {
            return Ok(());
        }
        let u32_at = |p: usize| -> Option<u32> {
            data.get(p..p + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let asciz = |p: usize| -> String {
            let mut out = String::new();
            for &b in data.iter().skip(p) {
                if b == 0 {
                    break;
                }
                out.push(b as char);
            }
            out
        };
        let count = u32_at(0).unwrap_or(0) as usize;
        for i in 0..count.min(64) {
            let Some(off) = u32_at(4 + i * 4).map(|v| v as usize) else { break };
            let (Some(name_off), Some(param_off)) = (u32_at(off), u32_at(off + 8)) else { break };
            let name = asciz(off + name_off as usize);
            let pbase = off + param_off as usize;
            let params = u32_at(pbase).unwrap_or(0) as usize;
            let mut list = Vec::new();
            if let (Some(type_off), Some(names_off)) =
                (u32_at(pbase + 4), u32_at(pbase + 8))
            {
                let names_at = pbase + names_off as usize;
                let mut p = names_at;
                for k in 0..params.min(32) {
                    let n = asciz(p);
                    p += n.len() + 1;
                    let kind = data
                        .get(pbase + type_off as usize + k)
                        .copied()
                        .unwrap_or(0);
                    list.push(ShaderParam { name: n, kind });
                }
            }
            self.game.shaders.push(ShaderDef { name, params: list });
        }
        Ok(())
    }

    fn dump_shaders(&self, data: &[u8]) {
        let u32_at = |p: usize| -> Option<u32> {
            data.get(p..p + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let asciz = |p: usize| -> String {
            let mut out = String::new();
            for &b in data.iter().skip(p) {
                if b == 0 {
                    break;
                }
                out.push(b as char);
            }
            out
        };
        let count = u32_at(0).unwrap_or(0) as usize;
        for i in 0..count.min(64) {
            let Some(off) = u32_at(4 + i * 4).map(|v| v as usize) else { break };
            let (Some(name_off), Some(data_off), Some(param_off)) =
                (u32_at(off), u32_at(off + 4), u32_at(off + 8)) else { break };
            let name = asciz(off + name_off as usize);
            let pbase = off + param_off as usize;
            let params = u32_at(pbase).unwrap_or(0) as usize;
            let _ = data_off;
            let mut pnames = Vec::new();
            if let (Some(type_off), Some(names_off)) = (u32_at(pbase + 4), u32_at(pbase + 8)) {
                let names_at = pbase + names_off as usize;
                let mut p = names_at;
                for _ in 0..params.min(32) {
                    let n = asciz(p);
                    p += n.len() + 1;
                    pnames.push(n);
                }
                let _ = type_off;
            }
            let mut ptypes = Vec::new();
            if let Some(type_off) = u32_at(pbase + 4) {
                for k in 0..params.min(32) {
                    if let Some(&b) = data.get(pbase + type_off as usize + k) {
                        ptypes.push(b);
                    }
                }
            }
            let bg = u32_at(off + 12).unwrap_or(0);
            eprintln!("shader {} {} params {} {:?} types {:?} bg {}", i, name, params, pnames, ptypes, bg);
            // Only dump the source of PixelScrambleRev and PixelScaler.
            if i == 3 || i == 7 {
                let src = asciz(off + data_off as usize);
                eprintln!("SHADERSRC {}", src.replace('\n', " "));
            }
        }
    }

    fn read_frame_handles(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        while r.remaining() >= 2 {
            let h = r.i16()?;
            self.handles.push(h as u16);
        }
        Ok(())
    }

    fn read_objects(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        let count = r.i32()?.max(0) as usize;
        for _ in 0..count {
            let mut chunks = Vec::new();
            while r.remaining() >= 8 {
                let id = r.i16()?;
                let flags = r.i16()?;
                let size = r.i32()?;
                if id == CHUNK_LAST || size < 0 || size as usize > r.remaining() {
                    break;
                }
                let raw = r.take(size as usize)?.to_vec();
                match self.decode(id, flags, &raw) {
                    Ok(d) => chunks.push((id, d)),
                    Err(e) => self.warn(format!("object sub-chunk {}: {}", id, e)),
                }
            }
            if let Err(e) = self.read_object(&chunks) {
                self.warn(format!("object {}: {}", self.game.objects.len(), e));
            }
        }
        self.report.objects = self.game.objects.len();
        Ok(())
    }

    fn read_object(&mut self, chunks: &[(i16, Vec<u8>)]) -> Result<()> {
        let mut def = ObjectDef::default();
        let mut props: Option<&Vec<u8>> = None;
        for (id, data) in chunks {
            if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() {
                eprintln!("object {} chunk {} {} bytes", self.game.objects.len(), id, data.len());
            }
            match *id {
                OBJINFO_HEADER => {
                    if data.len() >= 7 {
                        let mut r = Reader::new(data);
                        def.handle = r.i16()? as u16;
                        def.object_type = r.i16()?;
                        def.flags = r.i16()?;
                        if std::env::var_os("FNAC_DEBUG_EXTRA").is_some()
                            && matches!(def.handle, 47 | 108 | 13)
                        {
                            eprintln!(
                                "OBJHDR {} type {} flags {} bytes {:02x?}",
                                def.handle,
                                def.object_type,
                                def.flags,
                                &data[..data.len().min(24)]
                            );
                        }
                        // Header tail: u16 padding, u8 ink, then either
                        // RGB565/swapped coeffs + blend, or the
                        // semi-transparency value.
                        if data.len() >= 9 {
                            def.ink_effect = data[8];
                            def.ink_blend = 255;
                            def.ink_rgb = [255, 255, 255];
                            if def.ink_effect == 1 && data.len() >= 13 {
                                def.ink_blend = data[12];
                            } else if data.len() >= 16 {
                                def.ink_rgb = [data[14], data[13], data[12]];
                                def.ink_blend = data[15];
                            }
                        }
                    }
                }
                OBJINFO_NAME => {
                    let mut r = Reader::new(data);
                    def.name = self.string_from(&mut r);
                }
                OBJINFO_PROPS => props = Some(data),
                17480 => {
                    def.raw_effects = data.clone();
                    if data.len() >= 8 {
                        def.effect_id = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                        let count = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
                        def.effect_params.clear();
                        for i in 0..count.min(32) {
                            let p = 8 + i * 4;
                            if p + 4 > data.len() {
                                break;
                            }
                            def.effect_params.push(u32::from_le_bytes([
                                data[p],
                                data[p + 1],
                                data[p + 2],
                                data[p + 3],
                            ]));
                        }
                    }
                    if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() {
                        eprintln!(
                            "object {} effects {} bytes {:02x?}",
                            self.game.objects.len(),
                            data.len(),
                            &data[..data.len().min(160)]
                        );
                    }
                }
                _ => {}
            }
        }
        if let Some(data) = props {
            def.raw_common = data.clone();
            if let Err(e) = self.read_object_props(&mut def, data) {
                self.warn(format!("object '{}' properties: {}", def.name, e));
            }
        }
        self.game.objects.push(def);
        Ok(())
    }

    fn read_object_props(&mut self, def: &mut ObjectDef, data: &[u8]) -> Result<()> {
        if def.object_type == 0 || def.object_type == 1 {
            let mut r = Reader::new(data);
            let _size = r.i32()?;
            let obstacle = r.i16()?;
            let collision = r.i16()?;
            let width = r.i32()?;
            let height = r.i32()?;
            let mut image = -1;
            if def.object_type == 1 {
                image = r.i16()?;
            }
            def.backdrop = Some(BackdropDef { width, height, image, obstacle, collision });
            return Ok(());
        }
        if data.len() < 62 {
            return Err(Error::from("object common block is too short"));
        }
        let mut r = Reader::new(data);
        let _size = r.i32()?;
        let anim_off = r.u16()? as usize;
        let mov_off = r.u16()? as usize;
        let _version = r.i32()?;
        let ext_off = r.i16()?;
        let counter_off = r.u16()? as usize;
        def.object_flags = r.u16()?;
        // CTFAK and Anaconda both read this extra word and treat value 6 as
        // the encoded "DoNotCreateAtStart" flag.
        let create_flags = r.i16()?;
        def.do_not_create_at_start = create_flags == 6;
        // Eight qualifier slots; 0xFFFF is an empty slot.
        for _ in 0..8 {
            let q = r.u16()?;
            if q != 0xFFFF {
                def.qualifiers.push(q);
            }
        }
        let _system_off = r.i16()?;
        let values_off = r.u16()? as usize;
        let strings_off = r.u16()? as usize;
        let new_flags = r.u16()?;
        def.oc_flags2 = new_flags;
        // Bit 2 is "collide as a box". The preferences word also has a fine
        // detection bit, but the editor sets that one on every object.
        def.fine_collisions = new_flags & 0x0004 == 0;
        let _preferences = r.u16()?;
        let id = r.ascii(4)?;
        def.identifier.copy_from_slice(id);
        let _bg = r.color()?;
        let _fade_in = r.u32()?;
        let _fade_out = r.u32()?;

        if anim_off > 0 {
            if let Err(e) = self.read_animations(def, data, anim_off) {
                self.warn(format!("object '{}' animations: {}", def.name, e));
            }
        }
        if mov_off > 0 {
            if let Err(e) = self.read_movements(def, data, mov_off) {
                self.warn(format!("object '{}' movements: {}", def.name, e));
            }
        }
        if values_off > 0 && values_off + 2 <= data.len() {
            let mut r = Reader::new(&data[values_off..]);
            let count = r.i16()?.max(0) as usize;
            for _ in 0..count {
                match r.i32() {
                    Ok(v) => def.values.push(v),
                    Err(_) => break,
                }
            }
        }
        if strings_off > 0 && strings_off + 2 <= data.len() {
            let mut r = Reader::new(&data[strings_off..]);
            let count = r.i16()?.max(0) as usize;
            for _ in 0..count {
                match r.wstring() {
                    Ok(s) => def.strings.push(s),
                    Err(_) => break,
                }
            }
        }
        if counter_off > 0 && counter_off + 14 <= data.len() {
            let mut r = Reader::new(&data[counter_off..]);
            r.i16()?;
            let initial = r.i32()?;
            let minimum = r.i32()?;
            let maximum = r.i32()?;
            let mut counter = CounterDef { initial, minimum, maximum, ..CounterDef::default() };
            // The display block follows the initial/min/max block. It holds
            // the size, display type, flags, font and the digit image handles.
            let display = counter_off + 14;
            if display + 22 <= data.len() {
                let mut dr = Reader::new(&data[display..]);
                let _size = dr.i32()?;
                counter.width = dr.i32()?;
                counter.height = dr.i32()?;
                let _player = dr.i16()?;
                counter.display_type = dr.i16()?;
                counter.flags = dr.i16()?;
                counter.font = dr.i16()?;
                if matches!(counter.display_type, 1 | 4) {
                    let count = dr.i16().unwrap_or(0).max(0) as usize;
                    for _ in 0..count {
                        match dr.i16() {
                            Ok(image) => counter.images.push(image),
                            Err(_) => break,
                        }
                    }
                }
                if matches!(counter.display_type, 2 | 3) {
                    // Border (size and colour), shape, fill type. Every bar
                    // of the game is a rectangle with one colour.
                    let _border = dr.take(8)?;
                    let _fill = dr.i16()?;
                    counter.color.copy_from_slice(&dr.take(4)?[..3]);
                }
            }
            def.counter = Some(counter);
        }

        // Extension objects keep their own data at `ext_off`, after 20 bytes
        // of extension headers.
        let ext_off = ext_off.max(0) as usize;
        if def.object_type == 35 && ext_off > 0 {
            def.platform = read_platform(data.get(ext_off + 20..).unwrap_or(&[]));
            if def.platform.is_none() {
                self.warn(format!("object '{}': unreadable platform movement data", def.name));
            }
        }

        // Text Blitter (txtblt.mfx) keeps a sprite-sheet font and its text in
        // the extension data. The layout below matches the object data used by
        // Clickteam's Text Blitter.
        if def.object_type == 33 && ext_off > 0 {
            match read_text_blitter(data.get(ext_off + 20..).unwrap_or(&[])) {
                Ok(text) => def.text_blitter = Some(text),
                Err(e) => self.warn(format!("object '{}' text blitter: {}", def.name, e)),
            }
        }
        Ok(())
    }

    fn read_animations(&mut self, def: &mut ObjectDef, data: &[u8], off: usize) -> Result<()> {
        let mut r = Reader::new(&data[off..]);
        let _size = r.i16()?;
        let count = r.u16()? as usize;
        let mut offsets = Vec::with_capacity(count);
        for _ in 0..count {
            offsets.push(r.u16()? as usize);
        }
        for (index, aoff) in offsets.into_iter().enumerate() {
            if aoff == 0 || off + aoff >= data.len() {
                continue;
            }
            let mut ar = Reader::new(&data[off + aoff..]);
            let mut dirs = Vec::new();
            let mut dir_offsets = Vec::with_capacity(32);
            for _ in 0..32 {
                match ar.i16() {
                    Ok(v) => dir_offsets.push(v as usize),
                    Err(_) => break,
                }
            }
            for doff in dir_offsets {
                if doff == 0 || aoff + doff >= data.len() - off {
                    dirs.push(Direction::default());
                    continue;
                }
                let mut dr = Reader::new(&data[off + aoff + doff..]);
                let min_speed = dr.i8().unwrap_or(0);
                let max_speed = dr.i8().unwrap_or(0);
                let repeat = dr.i16().unwrap_or(0);
                let back_to = dr.i16().unwrap_or(0);
                let frames_n = dr.u16().unwrap_or(0) as usize;
                let mut frames = Vec::with_capacity(frames_n);
                for _ in 0..frames_n {
                    match dr.u16() {
                        // These are image bank indexes, not handles: the menu
                        // effects start on full-size frames that would move to
                        // the previous particle if one were subtracted.
                        Ok(v) => frames.push(v),
                        Err(_) => break,
                    }
                }
                dirs.push(Direction { min_speed, max_speed, repeat, back_to, frames });
            }
            def.animations.push(Animation { index: index as u16, directions: dirs });
        }
        Ok(())
    }

    fn read_movements(&mut self, def: &mut ObjectDef, data: &[u8], off: usize) -> Result<()> {
        let mut r = Reader::new(&data[off..]);
        let count = r.u32()?.min(256) as usize;
        for i in 0..count {
            r.set_pos(4 + 16 * i);
            if r.remaining() < 16 {
                break;
            }
            let _name_off = r.i32()?;
            let _movement_id = r.i32()?;
            let data_off = r.i32()? as usize;
            let data_size = r.i32()? as usize;
            if data_off + 10 > data.len() - off {
                continue;
            }
            let mut mr = Reader::new(&data[off + data_off..]);
            let player = mr.u16()?;
            let kind = mr.u16()?;
            let moving_at_start = mr.u8()?;
            mr.skip(3)?;
            let direction_at_start = mr.i32()?;
            let payload_start = data_off + 12;
            let end = (data_off + data_size.max(12)).min(data.len() - off);
            let mut payload = Vec::new();
            if payload_start < end {
                payload.extend_from_slice(&data[off + payload_start..off + end]);
            }
            def.movements.push(Movement {
                kind,
                player,
                moving_at_start,
                direction_at_start,
                data: payload,
            });
        }
        Ok(())
    }

    fn read_frame(&mut self, data: &[u8], index: usize) -> Result<()> {
        let handle = *self.handles.get(index).unwrap_or(&(index as u16));
        let mut frame = Frame { handle, ..Default::default() };
        let mut events: Option<Vec<u8>> = None;

        let mut r = Reader::new(data);
        while r.remaining() >= 8 {
            let id = r.i16()?;
            let flags = r.i16()?;
            let size = r.i32()?;
            if id == CHUNK_LAST || size < 0 || size as usize > r.remaining() {
                break;
            }
            let raw = r.take(size as usize)?.to_vec();
            if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() && id != FRAME_EVENTS {
                eprintln!(
                    "frame {} chunk {} {} bytes {:02x?}",
                    index, id, raw.len(),
                    &raw[..raw.len().min(120)]
                );
            }
            let payload = match self.decode(id, flags, &raw) {
                Ok(p) => p,
                Err(e) => {
                    self.warn(format!("frame sub-chunk {}: {}", id, e));
                    continue;
                }
            };
            match id {
                FRAME_HEADER => {
                    let mut hr = Reader::new(&payload);
                    if hr.remaining() >= 16 {
                        frame.width = hr.i32()?;
                        frame.height = hr.i32()?;
                        frame.background = hr.color()?;
                        frame.flags = hr.u32()?;
                    }
                }
                FRAME_NAME => {
                    let mut nr = Reader::new(&payload);
                    frame.name = self.string_from(&mut nr);
                }
                FRAME_FADE_IN => match read_transition(&payload) {
                    Ok(t) => frame.fade_in = Some(t),
                    Err(e) => self.warn(format!("{}: fade in: {}", frame.name, e)),
                },
                FRAME_VIRTUAL => {
                    let mut vr = Reader::new(&payload);
                    if vr.remaining() >= 16 {
                        frame.virtual_left = vr.i32()?;
                        frame.virtual_top = vr.i32()?;
                        frame.virtual_right = vr.i32()?;
                        frame.virtual_bottom = vr.i32()?;
                    }
                    if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() {
                        eprintln!(
                            "frame {} virtual {} {} {} {} size {}x{}",
                            index, frame.virtual_left, frame.virtual_top,
                            frame.virtual_right, frame.virtual_bottom,
                            frame.width, frame.height
                        );
                    }
                }
                FRAME_EFFECTS => {
                    let mut er = Reader::new(&payload);
                    if er.remaining() >= 16 {
                        let flags = er.u32()?;
                        let _ = er.u32()?;
                        let shader = er.i32()?;
                        let _ = er.u32()?;
                        let mut params = Vec::new();
                        while er.remaining() >= 4 {
                            params.push(er.u32()?);
                        }
                        if flags != 0 && shader >= 0 {
                            frame.frame_effect = Some(FrameEffect {
                                shader: shader as u16,
                                params,
                            });
                        }
                    }
                }
                // One record of 20 bytes per layer: ink effect, colour,
                // shader, number of parameters and their offset. No layer of
                // the game has a shader.
                FRAME_LAYER_EFFECTS => {
                    for (layer, record) in frame.layers.iter_mut().zip(payload.chunks_exact(20)) {
                        layer.ink_effect = Reader::new(record).u32()?;
                    }
                }
                13119 | 13120 => {
                    if std::env::var_os("FNAC_DEBUG_EXTRA").is_some() {
                        eprintln!(
                            "frame {} chunk {}: {} bytes {:02x?}",
                            index,
                            id,
                            payload.len(),
                            &payload[..payload.len().min(64)]
                        );
                    }
                }
                FRAME_INSTANCES => {
                    let mut ir = Reader::new(&payload);
                    let count = ir.i32().unwrap_or(0).max(0) as usize;
                    for _ in 0..count {
                        if ir.remaining() < 20 {
                            break;
                        }
                        let inst_handle = ir.u16()?;
                        let object_info = ir.u16()?;
                        let x = ir.i32()?;
                        let y = ir.i32()?;
                        let parent_type = ir.i16()?;
                        let parent_handle = ir.i16()?;
                        let layer = ir.i16()?;
                        let _instance = ir.i16()?;
                        frame.instances.push(Instance {
                            handle: inst_handle,
                            object_info,
                            x,
                            y,
                            layer,
                            parent_type,
                            parent_handle,
                        });
                    }
                    self.report.instances += frame.instances.len();
                }
                FRAME_LAYERS => {
                    if std::env::var_os("FNAC_DEBUG_LAYERS").is_some() {
                        eprintln!("frame {} layers chunk {} bytes: {:02x?}", frame.name, payload.len(), &payload[..payload.len().min(400)]);
                    }
                    let mut lr = Reader::new(&payload);
                    let count = lr.u32().unwrap_or(0).min(4096) as usize;
                    for _ in 0..count {
                        let flags = lr.u32()?;
                        let x_coeff = lr.f32()?;
                        let y_coeff = lr.f32()?;
                        let backgrounds = lr.i32()?;
                        let background_index = lr.i32()?;
                        let name = self.string_from(&mut lr);
                        frame.layers.push(Layer {
                            name,
                            flags,
                            x_coeff,
                            y_coeff,
                            backgrounds,
                            background_index,
                            ink_effect: 0,
                        });
                    }
                }
                FRAME_EVENTS => events = Some(payload),
                FRAME_HANDLE => {
                    if payload.len() >= 2 {
                        frame.handle = u16::from_le_bytes([payload[0], payload[1]]);
                    }
                }
                other => {
                    if std::env::var_os("FNAC_DEBUG_FRAME").is_some() {
                        eprintln!(
                            "frame {} {} chunk {} {} bytes",
                            index,
                            frame.name,
                            other,
                            payload.len()
                        );
                    }
                }
            }
        }

        if let Some(ev) = events {
            match self.read_events(&ev, &frame.name) {
                Ok((groups, defs)) => {
                    frame.events = groups;
                    frame.groups = defs;
                }
                Err(e) => self.warn(format!("{}: events: {}", frame.name, e)),
            }
        }
        self.report.frames = self.game.frames.len() + 1;
        self.game.frames.push(frame);
        Ok(())
    }

    fn read_events(&mut self, data: &[u8], frame_name: &str) -> Result<(Vec<EventGroup>, Vec<GroupDef>)> {
        let mut groups = Vec::new();
        let mut defs: Vec<GroupDef> = Vec::new();
        let mut open: Vec<u16> = Vec::new();
        let mut r = Reader::new(data);
        while r.remaining() >= 4 {
            let tag_pos = r.pos();
            let tag = match r.ascii(4) {
                Ok(t) => t,
                Err(_) => break,
            };
            match tag {
                b"ER>>" => {
                    let _max_objects = r.i16()?;
                    let _max_infos = r.i16()?;
                    let _players = r.i16()?;
                    r.skip(34)?;
                    let quals = r.i16().unwrap_or(0).max(0) as usize;
                    r.skip(quals * 4)?;
                }
                b"ERop" => {
                    r.skip(4)?;
                }
                b"ERes" => {
                    r.skip(4)?;
                }
                b"ERev" => {
                    let size = match r.i32() {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                    let end = r.pos().saturating_add(size.max(0) as usize).min(data.len());
                    while r.pos() + 6 <= end {
                        let group_start = r.pos();
                        let gsize = r.i16()?;
                        let ncond = r.u8()? as usize;
                        let nact = r.u8()? as usize;
                        let gflags = r.u16()?;
                        if gsize >= 0 {
                            self.report.group_size_errors += 1;
                            r.set_pos(end);
                            break;
                        }
                        let gend = (group_start as i64 - gsize as i64) as usize;
                        let line = r.i16().unwrap_or(0);
                        let _restricted = r.i32()?;
                        let _restrict_cpt = r.i32()?;
                        let mut group = EventGroup {
                            flags: gflags,
                            line,
                            group_path: open.clone(),
                            conditions: Vec::new(),
                            actions: Vec::new(),
                        };
                        for _ in 0..ncond {
                            match self.read_condition(&mut r, end) {
                                Ok(c) => group.conditions.push(c),
                                Err(e) => {
                                    self.warn(format!("{}: condition: {}", frame_name, e));
                                    break;
                                }
                            }
                        }
                        for _ in 0..nact {
                            match self.read_action(&mut r, end) {
                                Ok(a) => group.actions.push(a),
                                Err(e) => {
                                    self.warn(format!("{}: action: {}", frame_name, e));
                                    break;
                                }
                            }
                        }
                        if r.pos() != gend {
                            self.report.group_size_errors += 1;
                            r.set_pos(gend);
                        } else {
                            // Exact parse.
                        }
                        // Fusion stores a group as a start marker (system
                        // condition -1/-10, parameter 38 = flags, id, name)
                        // and an end marker (-1/-11). Turn them into group
                        // definitions and skip the marker events.
                        let marker = group
                            .conditions
                            .iter()
                            .find(|c| c.object_type == -1 && (c.num == -10 || c.num == -11))
                            .map(|c| c.num);
                        match marker {
                            Some(-10) => {
                                let mut def = GroupDef::default();
                                if let Some(p) = group
                                    .conditions
                                    .iter()
                                    .find(|c| c.object_type == -1 && c.num == -10)
                                    .and_then(|c| c.params.iter().find(|p| p.code == 38).or(c.params.first()))
                                {
                                    def.flags = p.ints.first().copied().unwrap_or(0) as u16;
                                    def.id = p.ints.get(1).copied().unwrap_or(0) as u16;
                                    def.name = p.text.clone().unwrap_or_default();
                                }
                                open.push(def.id);
                                defs.push(def);
                            }
                            Some(_) => {
                                open.pop();
                            }
                            None => groups.push(group),
                        }
                    }
                    r.set_pos(end);
                }
                b"<<ER" => break,
                _ => {
                    self.warn(format!(
                        "{}: unknown event section at {:#x}",
                        frame_name, tag_pos
                    ));
                    break;
                }
            }
        }
        Ok((groups, defs))
    }

    fn read_condition(&mut self, r: &mut Reader, end: usize) -> Result<Condition> {
        let start = r.pos();
        let size = r.u16()? as usize;
        let item_end = start + size;
        let mut c = Condition {
            object_type: r.i16()?,
            num: r.i16()?,
            object_info: r.u16()?,
            object_info_list: r.i16()?,
            flags: r.u8()?,
            other_flags: r.u8()?,
            ..Default::default()
        };
        let num_params = r.u8()? as usize;
        c.def_type = r.u8()?;
        c.identifier = r.i16()?;
        self.read_params(r, item_end, num_params, &mut c.params)?;
        self.finish_item(r, item_end, size, c.object_type, c.num, true)?;
        self.report.conditions += 1;
        let key = format!("{}/{}", c.object_type, c.num);
        *self.report.condition_opcodes.entry(key).or_insert(0) += 1;
        if end < item_end {
            return Err(Error::from("condition past the event group"));
        }
        Ok(c)
    }

    fn read_action(&mut self, r: &mut Reader, end: usize) -> Result<Action> {
        let start = r.pos();
        let size = r.u16()? as usize;
        let item_end = start + size;
        let mut a = Action {
            object_type: r.i16()?,
            num: r.i16()?,
            object_info: r.u16()?,
            object_info_list: r.i16()?,
            flags: r.u8()?,
            other_flags: r.u8()?,
            ..Default::default()
        };
        let num_params = r.u8()? as usize;
        a.def_type = r.u8()?;
        self.read_params(r, item_end, num_params, &mut a.params)?;
        self.finish_item(r, item_end, size, a.object_type, a.num, false)?;
        self.report.actions += 1;
        let key = format!("{}/{}", a.object_type, a.num);
        *self.report.action_opcodes.entry(key).or_insert(0) += 1;
        if end < item_end {
            return Err(Error::from("action past the event group"));
        }
        Ok(a)
    }

    fn finish_item(
        &mut self,
        r: &mut Reader,
        item_end: usize,
        size: usize,
        otype: i16,
        num: i16,
        condition: bool,
    ) -> Result<()> {
        if r.pos() != item_end {
            self.report.item_size_errors += 1;
            if self.report.item_size_errors <= 20 {
                self.warn(format!(
                    "{} {}/{}: parsed {} of {} bytes",
                    if condition { "condition" } else { "action" },
                    otype,
                    num,
                    r.pos().saturating_sub(item_end.saturating_sub(size)),
                    size
                ));
            }
            r.set_pos(item_end);
        }
        Ok(())
    }

    fn read_params(
        &mut self,
        r: &mut Reader,
        item_end: usize,
        count: usize,
        out: &mut Vec<Param>,
    ) -> Result<()> {
        for _ in 0..count {
            let start = r.pos();
            if start + 4 > item_end {
                break;
            }
            let size = r.i16()?;
            let code = r.i16()?;
            if size < 4 {
                return Err(Error(format!("parameter {} has size {}", code, size)));
            }
            let end = start + size as usize;
            let mut param = Param { code, ..Default::default() };
            if end > item_end {
                return Err(Error(format!("parameter {} runs past its item", code)));
            }
            let payload_end = end.min(r.at().len());
            self.read_param_body(r, code, payload_end, &mut param)?;
            if r.pos() > end {
                // Keep the stream valid even if a loader was optimistic.
                r.set_pos(end);
            }
            let pay_start = (start + 4).min(payload_end);
            if pay_start < payload_end {
                param.raw = r.at()[pay_start..payload_end].to_vec();
            }
            r.set_pos(end);
            out.push(param);
        }
        Ok(())
    }

    fn read_param_body(
        &mut self,
        r: &mut Reader,
        code: i16,
        end: usize,
        param: &mut Param,
    ) -> Result<()> {
        let short = |r: &mut Reader, p: &mut Param| -> Result<()> {
            p.ints.push(r.i16()? as i32);
            Ok(())
        };
        let int = |r: &mut Reader, p: &mut Param| -> Result<()> {
            p.ints.push(r.i32()?);
            Ok(())
        };
        match code {
            1 => {
                let list = r.i16()?;
                let info = r.u16()?;
                let otype = r.i16()?;
                param.ints.extend([list as i32, info as i32, otype as i32]);
            }
            2 | 42 => {
                param.ints.push(r.i32()?);
                param.ints.push(r.i32()?);
                param.ints.push(r.i16()? as i32);
            }
            3 | 4 | 10 | 11 | 12 | 17 | 26 | 31 | 43 | 57 | 58 | 60 | 61 => short(r, param)?,
            5 | 25 | 29 | 34 | 48 | 56 | 67 | 70 => int(r, param)?,
            6 | 7 | 35 | 36 => {
                param.ints.push(r.i16()? as i32);
                param.ints.push(r.u16()? as i32);
                param.text = Some(r.wstring()?);
            }
            9 | 18 => {
                self.read_position(r, param)?;
                if code == 9 {
                    param.ints.push(r.u16()? as i32);
                    param.ints.push(r.u16()? as i32);
                } else {
                    param.ints.push(r.u16()? as i32);
                    param.ints.push(r.u16()? as i32);
                    r.skip(4)?;
                    param.ints.push(r.i16()? as i32);
                }
            }
            13 => {
                param.ints.push(r.i32()?);
                param.ints.push(r.i32()?);
            }
            14 | 44 => short(r, param)?,
            15 | 22 | 23 | 27 | 28 | 45 | 46 | 52 | 53 | 54 | 59 | 62 => {
                let comparison = r.i16()?;
                let items = self.read_expressions(r, end)?;
                param.expr = Some(ExprParam { comparison, items });
            }
            16 => self.read_position(r, param)?,
            19 => {
                for _ in 0..4 {
                    param.ints.push(r.i16()? as i32);
                }
            }
            // A colour: R, G, B, 0.
            24 => int(r, param)?,
            32 => {
                param.ints.push(r.u8()? as i32);
                param.ints.push(r.u8()? as i32);
            }
            33 => {
                param.ints.push(r.i16()? as i32);
                let name = r.ascii(260)?;
                let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
                param.text = Some(String::from_utf8_lossy(&name[..len]).into_owned());
            }
            38 => {
                param.ints.push(r.u16()? as i32);
                param.ints.push(r.u16()? as i32);
                param.text = Some(r.wstring()?);
            }
            39 => {
                param.ints.push(r.i32()?);
                param.ints.push(r.i16()? as i32);
            }
            40 | 41 => param.text = Some(r.cstring()?),
            64 => param.text = Some(r.wstring()?),
            47 | 51 => {
                param.ints.push(r.i16()? as i32);
                param.ints.push(r.i16()? as i32);
            }
            49 | 50 => short(r, param)?,
            55 => {
                let size = r.i16()?;
                param.ints.push(size as i32);
                param.ints.push(r.i16()? as i32);
                param.ints.push(r.i16()? as i32);
                if size > 0 && size as usize <= r.remaining() {
                    param.raw = r.take(size as usize)?.to_vec();
                }
            }
            68 => {
                param.ints.push(r.i32()?);
                param.ints.push(r.i32()?);
                param.ints.push(r.i32()?);
                for _ in 0..4 {
                    if r.remaining() < 16 || r.pos() + 16 > end {
                        break;
                    }
                    param.ints.push(r.i32()?);
                    param.ints.push(r.i32()?);
                    param.ints.push(r.i32()?);
                    r.skip(4)?;
                }
            }
            69 => {
                let count = r.i32()?.clamp(0, 256) as usize;
                for _ in 0..count {
                    param.ints.push(r.i16()? as i32);
                    param.ints.push(r.i16()? as i32);
                }
                r.skip(4)?;
            }
            other => {
                *self.report.unknown_param_codes.entry(other).or_insert(0) += 1;
            }
        }
        Ok(())
    }

    fn read_position(&mut self, r: &mut Reader, param: &mut Param) -> Result<()> {
        // 22 bytes: parent object, flags, x, y, slope, angle (six shorts),
        // direction (i32), parent type, parent list, layer (three shorts).
        for _ in 0..6 {
            param.ints.push(r.i16()? as i32);
        }
        param.ints.push(r.i32()?);
        for _ in 0..3 {
            param.ints.push(r.i16()? as i32);
        }
        Ok(())
    }

    fn read_expressions(&mut self, r: &mut Reader, end: usize) -> Result<Vec<Expr>> {
        let mut items = Vec::new();
        for _ in 0..64 {
            if r.pos() + 4 > end {
                break;
            }
            let start = r.pos();
            let object_type = r.i16()?;
            let num = r.i16()?;
            if object_type == 0 && num == 0 {
                break;
            }
            // String literal in an expression: the item carries its first
            // character in `num`, then a null-terminated UTF-16 tail. This is
            // how Ini keys like "1st" and "level" are stored. There is no
            // size field for this item type.
            if object_type == 14 {
                let mut text = String::new();
                if let Some(c) = char::from_u32(num as u16 as u32) {
                    text.push(c);
                }
                text.push_str(&r.wstring().unwrap_or_default());
                items.push(Expr { object_type, num, text: Some(text), ..Default::default() });
                continue;
            }
            if r.pos() + 2 > end {
                break;
            }
            let size = r.i16()? as usize;
            if size < 6 {
                break;
            }
            // The size covers the whole item, including its six header bytes.
            let item_end = start.saturating_add(size).min(end);
            let mut expr = Expr { object_type, num, ..Default::default() };
            let body_end = item_end.min(r.at().len());
            if object_type == -1 {
                match num {
                    0 => {
                        if r.pos() + 4 <= body_end {
                            expr.int = Some(r.i32()?);
                        }
                    }
                    3 => expr.text = Some(r.wstring().unwrap_or_default()),
                    23 => {
                        if r.pos() + 12 <= body_end {
                            expr.float = Some(r.f64()?);
                            let _ = r.f32();
                        }
                    }
                    // Global value or string: the index follows one i32.
                    24 | 50 => {
                        if r.pos() + 6 <= body_end {
                            r.i32()?;
                            expr.index = Some(r.i16()?);
                        }
                    }
                    _ => {}
                }
            } else if r.pos() + 2 <= body_end {
                let info = r.u16()?;
                expr.handle = Some(info as i16);
                if r.pos() + 2 <= body_end {
                    let _list = r.i16()?;
                    if (num == 16 || num == 19) && r.pos() + 2 <= body_end {
                        expr.index = Some(r.i16()?);
                    }
                }
            }
            let pay_start = r.at().len().saturating_sub(r.remaining());
            let _ = pay_start;
            let consumed = r.pos().min(body_end);
            if consumed < body_end {
                expr.raw = r.at()[consumed..body_end].to_vec();
            }
            // Alterable value/string expressions carry their index in the
            // payload. Keep it so the runtime can read it.
            if expr.index.is_none()
                && object_type != -1
                && (num == 16 || num == 19)
                && expr.raw.len() >= 2
            {
                let n = expr.raw.len();
                expr.index = Some(i16::from_le_bytes([expr.raw[n - 2], expr.raw[n - 1]]));
            }
            items.push(expr);
            r.set_pos(body_end);
        }
        Ok(items)
    }

    fn read_images(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        let count = r.i32()?.max(0) as usize;
        let needed = self.preview_needed();
        let mask_handles = self.collision_mask_handles();
        let limit = self.opts.max_images.unwrap_or(count).min(count);
        let assets = self.opts.assets_dir.clone();
        // PixelScrambleRev subtracts two images pixel by pixel. Lossy BC1/BC3
        // blocks destroy that difference (random noise instead of the
        // picture), so the frames and key image of objects with that shader
        // are packed lossless as RGBA8.
        let mut lossless: Vec<u32> = Vec::new();
        for def in &self.game.objects {
            let scramble = self
                .game
                .shaders
                .get(def.effect_id as usize)
                .map(|s| s.name.starts_with("PixelScrambleRev"))
                .unwrap_or(false);
            if !scramble {
                continue;
            }
            for p in &def.effect_params {
                lossless.push(*p);
            }
            for a in &def.animations {
                for d in &a.directions {
                    for f in &d.frames {
                        lossless.push(*f as u32);
                    }
                }
            }
            if let Some(bd) = &def.backdrop {
                if bd.image >= 0 {
                    lossless.push(bd.image as u32);
                }
            }
        }
        if let Some(dir) = &assets {
            fs::create_dir_all(dir.join("images"))?;
            fs::create_dir_all(dir.join("sounds"))?;
            if self.opts.want_assets {
                match AssetWriter::create(&dir.join("assets.fnac"), count) {
                    Ok(w) => self.asset_writer = Some(w),
                    Err(e) => self.warn(format!("assets.fnac: cannot create: {}", e)),
                }
            }
        }
        for i in 0..count {
            let handle = r.i32()?;
            let _decomp = r.i32()?;
            let comp = r.i32()?;
            if comp < 0 || comp as usize > r.remaining() {
                self.warn(format!("image {} has a bad compressed size", i));
                break;
            }
            let inner = match inflate(r.take(comp as usize)?) {
                Ok(v) => v,
                Err(e) => {
                    self.warn(format!("image {}: {}", i, e));
                    continue;
                }
            };
            if inner.len() < 32 {
                self.warn(format!("image {} header is short", i));
                continue;
            }
            let mut ir = Reader::new(&inner);
            let _checksum = ir.i32()?;
            let _refs = ir.i32()?;
            let size = ir.i32().unwrap_or(0).max(0) as usize;
            let width = ir.i16()?;
            let height = ir.i16()?;
            let gmode = ir.u8()?;
            let iflags = ir.u8()?;
            ir.skip(2)?;
            let hot_x = ir.i16()?;
            let hot_y = ir.i16()?;
            let action_x = ir.i16()?;
            let action_y = ir.i16()?;
            let transparent = ir.color()?;

            let preview_wanted = needed.contains(&i);
            let stored_handle = if self.build >= 284 && handle > 0 {
                handle as u32 - 1
            } else {
                handle as u32
            };
            let want_mask = mask_handles.contains(&stored_handle);
            let mut body = if iflags & 0x08 != 0 {
                let decomp = ir.i32().unwrap_or(size as i32);
                let rest = ir.at()[ir.pos()..].to_vec();
                match inflate(&rest) {
                    Ok(v) => v,
                    Err(_) => image::lz4_block(&rest, decomp.max(0) as usize)
                        .unwrap_or_else(|_| rest.clone()),
                }
            } else {
                let start = 32usize;
                let end = (start + size).min(inner.len());
                inner[start..end].to_vec()
            };
            if iflags & 0x08 != 0 && body.len() > size {
                body.truncate(size);
            }

            let file = format!("images/{:04}.png", i);
            let mut wrote = false;
            let need_pixels = (self.opts.want_images && i < limit)
                || self.opts.want_assets
                || needed.contains(&i)
                || want_mask;
            let decoded = if need_pixels {
                match image::decode(width as u16, height as u16, gmode, iflags, transparent, &body) {
                    Ok(raw) => Some(raw),
                    Err(e) => {
                        self.warn(format!("image {} ({}x{}): {}", i, width, height, e));
                        None
                    }
                }
            } else {
                None
            };
            if let Some(raw) = &decoded {
                self.report.image_pixels += (raw.width as u64) * (raw.height as u64);
                if self.opts.want_images && i < limit {
                    if let Some(dir) = &assets {
                        let bytes = png::encode_rgba(raw.width, raw.height, &raw.rgba);
                        if let Err(e) = fs::write(dir.join(&file), bytes) {
                            self.warn(format!("image {}: cannot write: {}", i, e));
                        } else {
                            wrote = true;
                            self.report.images_written += 1;
                        }
                    }
                }
                if let Some(writer) = &mut self.asset_writer {
                    let result = if lossless.contains(&stored_handle) {
                        writer.push_lossless(raw.width as u16, raw.height as u16, &raw.rgba)
                    } else {
                        writer.push(raw.width as u16, raw.height as u16, &raw.rgba)
                    };
                    match result {
                        Ok(()) => self.report.assets_written += 1,
                        Err(e) => self.warn(format!("assets.fnac image {}: {}", i, e)),
                    }
                }
            } else if let Some(writer) = &mut self.asset_writer {
                if let Err(e) = writer.push_placeholder() {
                    self.warn(format!("assets.fnac image {}: {}", i, e));
                }
            }
            if preview_wanted {
                if let Ok(raw) = image::decode(
                    width as u16,
                    height as u16,
                    gmode,
                    iflags,
                    transparent,
                    &body,
                ) {
                    self.preview_images.push((i, raw));
                }
            }
            let mask = if want_mask {
                match &decoded {
                    Some(raw) => collision_mask(raw.width, raw.height, &raw.rgba),
                    None => Vec::new(),
                }
            } else {
                Vec::new()
            };
            self.game.images.push(ImageRef {
                handle: stored_handle,
                width,
                height,
                hot_x,
                hot_y,
                action_x,
                action_y,
                file: if wrote { file } else { String::new() },
                mask,
            });
        }
        self.report.images = self.game.images.len();
        if let Some(writer) = self.asset_writer.take() {
            if let Err(e) = writer.finish() {
                self.warn(format!("assets.fnac: cannot finish: {}", e));
            }
        }
        Ok(())
    }

    fn read_sounds(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data);
        let count = r.i32()?.max(0) as usize;
        let assets = self.opts.assets_dir.clone();
        for i in 0..count {
            let handle = r.u32()?.wrapping_sub(1);
            let _checksum = r.i32()?;
            let _refs = r.u32()?;
            let decomp = r.i32()?;
            let flags = r.u8()?;
            r.skip(3)?;
            let _reserved = r.i32()?;
            let name_len = r.i32()?;
            if name_len < 0 || name_len > 1 << 20 {
                self.warn(format!("sound {} has a bad name length", i));
                break;
            }
            let body = if flags != 33 {
                let comp = r.i32()?;
                if comp < 0 || comp as usize > r.remaining() {
                    self.warn(format!("sound {} has a bad compressed size", i));
                    break;
                }
                match inflate(r.take(comp as usize)?) {
                    Ok(v) => v,
                    Err(e) => {
                        self.warn(format!("sound {}: {}", i, e));
                        continue;
                    }
                }
            } else {
                r.take(decomp.max(0) as usize)?.to_vec()
            };
            let name_bytes = (name_len as usize * 2).min(body.len());
            let name: String = body[..name_bytes]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&c| c != 0)
                .filter_map(|c| char::from_u32(c as u32))
                .collect();
            let audio = &body[name_bytes..];
            let format = sniff_sound(audio);
            let safe: String = name
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect();
            let file = format!("sounds/{:04}_{}.{}", handle, safe, format);
            let mut wrote = false;
            if self.opts.want_sounds {
                if let Some(dir) = &assets {
                    if let Err(e) = fs::write(dir.join(&file), audio) {
                        self.warn(format!("sound {}: cannot write: {}", i, e));
                    } else {
                        wrote = true;
                        self.report.sounds_written += 1;
                    }
                }
            }
            let (rate, duration_ms) = crate::soundbank::ogg_info(audio).unwrap_or((0, 0.0));
            if self.opts.want_sounds {
                self.sound_bank.push(crate::soundbank::SoundEntry {
                    handle,
                    name: name.clone(),
                    data: audio.to_vec(),
                });
            }
            self.game.sounds.push(SoundRef {
                handle,
                name,
                format: format.to_string(),
                file: if wrote { file } else { String::new() },
                duration_ms,
                rate,
            });
        }
        self.report.sounds = self.game.sounds.len();
        Ok(())
    }


    /// Write `sounds.fnac` with every sample's audio bytes. The IR keeps only
    /// names and lengths, so the runtime can be built without audio code.
    fn write_sound_bank(&mut self) -> Result<()> {
        let Some(dir) = self.opts.assets_dir.clone() else { return Ok(()) };
        if self.sound_bank.is_empty() {
            return Ok(());
        }
        let path = dir.join("sounds.fnac");
        match crate::soundbank::write(&path, &self.sound_bank) {
            Ok(bytes) => self.report.sound_bank_bytes = bytes,
            Err(e) => self.warn(format!("sounds.fnac: {}", e)),
        }
        Ok(())
    }

    /// Image handles whose pixels are needed for fine detection: the images
    /// of Active objects that do not collide as a box and take part in a
    /// collision or mouse condition, or are moved by a platform object.
    fn collision_mask_handles(&self) -> BTreeSet<u32> {
        let mut infos: BTreeSet<u16> = BTreeSet::new();
        for frame in &self.game.frames {
            for ev in &frame.events {
                for c in &ev.conditions {
                    match (c.object_type, c.num) {
                        (2, -4 | -13 | -14 | -23) => {
                            infos.insert(c.object_info);
                        }
                        (-6, -4 | -7) => {}
                        _ => continue,
                    }
                    let objects = c.params.iter().filter(|p| p.code == 1);
                    infos.extend(objects.filter_map(|p| p.ints.get(1)).map(|v| *v as u16));
                }
                for a in ev.actions.iter().filter(|a| (a.object_type, a.num) == (35, 82)) {
                    let objects = a.params.iter().filter(|p| p.code == 1);
                    infos.extend(objects.filter_map(|p| p.ints.get(1)).map(|v| *v as u16));
                }
            }
        }
        // Bit 15 marks a qualifier: every object that has it.
        let wanted = |o: &ObjectDef| {
            infos.contains(&o.handle) || o.qualifiers.iter().any(|q| infos.contains(&(q | 0x8000)))
        };
        self.game
            .objects
            .iter()
            .filter(|o| o.object_type == 2 && o.fine_collisions && wanted(o))
            .flat_map(|o| &o.animations)
            .flat_map(|a| &a.directions)
            .flat_map(|d| &d.frames)
            .map(|f| *f as u32)
            .collect()
    }

    /// Image bank indices that the preview frame needs.
    fn preview_needed(&self) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        let Some(index) = self.opts.preview_frame else { return out };
        let Some(frame) = self.game.frames.get(index) else { return out };
        for inst in &frame.instances {
            if let Some(image) = self.instance_image_index(inst) {
                out.insert(image as usize);
            }
        }
        out
    }

    /// Image bank index for the animation an instance starts on.
    fn instance_image_index(&self, inst: &Instance) -> Option<u16> {
        let def = self.game.objects.iter().find(|o| o.handle == inst.object_info)?;
        if let Some(backdrop) = &def.backdrop {
            if backdrop.image >= 0 {
                return Some(backdrop.image as u16);
            }
        }
        for anim in &def.animations {
            for dir in &anim.directions {
                if let Some(&f) = dir.frames.first() {
                    return Some(f);
                }
            }
        }
        None
    }

    /// Resolve the image a placed instance starts with. Returns the image bank
    /// index plus its hot spot.
    fn instance_image(&self, inst: &Instance) -> Option<(usize, i16, i16)> {
        let index = self.instance_image_index(inst)? as usize;
        let image = self.game.images.get(index)?;
        Some((index, image.hot_x, image.hot_y))
    }

    fn write_preview(&mut self, index: usize) -> Result<()> {
        let Some(frame) = self.game.frames.get(index) else {
            return Err(Error(format!("preview frame {} does not exist", index)));
        };
        let width = frame.width.max(1) as usize;
        let height = frame.height.max(1) as usize;
        let bg = frame.background;
        let mut canvas = vec![0u8; width * height * 4];
        for px in canvas.chunks_exact_mut(4) {
            px[0] = (bg & 0xFF) as u8;
            px[1] = ((bg >> 8) & 0xFF) as u8;
            px[2] = ((bg >> 16) & 0xFF) as u8;
            px[3] = 255;
        }

        let mut order: Vec<usize> = (0..frame.instances.len()).collect();
        // Same order as the runtime: layer, background objects first, then the
        // creation order in the data (first placed = back). Earlier instances
        // are drawn first, later ones cover them.
        order.sort_by_key(|&i| {
            let inst = &frame.instances[i];
            let backdrop = self
                .game
                .objects
                .iter()
                .find(|o| o.handle == inst.object_info)
                .map(|o| o.object_type <= 1)
                .unwrap_or(false);
            (inst.layer, !backdrop, i)
        });
        let mut drawn = 0usize;
        for i in order {
            let inst = &frame.instances[i];
            let Some((image_index, hot_x, hot_y)) = self.instance_image(inst) else {
                continue;
            };
            let Some((_, raw)) = self.preview_images.iter().find(|(k, _)| *k == image_index) else {
                continue;
            };
            let def = self
                .game
                .objects
                .iter()
                .find(|o| o.handle == inst.object_info);
            // Objects marked "DoNotCreateAtStart" exist in the frame data but
            // are not made until an event creates them. Others must also have
            // the VisibleAtStart bit (ObjectCommon flags2 bit 3); backdrops
            // always start visible.
            let visible = def
                .map(|d| {
                    !d.do_not_create_at_start
                        && (d.object_type <= 1 || d.oc_flags2 & 0x8 != 0)
                })
                .unwrap_or(true);
            if !visible {
                continue;
            }
            let ink = def.map(|d| d.ink_effect).unwrap_or(0);
            let (mode, alpha) = match ink {
                1 => {
                    let v = def.map(|d| d.ink_blend.min(128)).unwrap_or(128) as u32;
                    (0, (255 * (128 - v) / 128) as u8)
                }
                9 => (1, 255),
                11 => (2, 255),
                _ => (0, 255),
            };
            blit(
                &mut canvas,
                width,
                height,
                raw,
                inst.x - hot_x as i32,
                inst.y - hot_y as i32,
                mode,
                alpha,
            );
            drawn += 1;
        }

        let Some(dir) = &self.opts.assets_dir else {
            return Ok(());
        };
        fs::create_dir_all(dir)?;
        let mut bin = Vec::with_capacity(16 + canvas.len());
        bin.extend_from_slice(b"FNAP");
        bin.extend_from_slice(&1u16.to_le_bytes());
        bin.extend_from_slice(&0u16.to_le_bytes());
        bin.extend_from_slice(&(width as u32).to_le_bytes());
        bin.extend_from_slice(&(height as u32).to_le_bytes());
        bin.extend_from_slice(&canvas);
        fs::write(dir.join("preview.bin"), bin)?;
        fs::write(
            dir.join("preview.png"),
            png::encode_rgba(width as u32, height as u32, &canvas),
        )?;
        self.report.preview_frame = Some(index);
        self.report.preview_instances = drawn;
        eprintln!(
            "preview: frame {} ({}), {} instances composed, {}x{}",
            index, frame.name, drawn, width, height
        );
        Ok(())
    }

    fn validate_animation_frames(&mut self) {
        let count = self.game.images.len() as u16;
        for obj in &self.game.objects {
            for anim in &obj.animations {
                for dir in &anim.directions {
                    for &f in &dir.frames {
                        if f >= count {
                            self.report.bad_animation_frames += 1;
                        }
                    }
                }
            }
        }
    }
}

/// Transition header (32 bytes): file id, effect id, duration, flags, colour,
/// then the offsets of the file name and the parameters.
fn read_transition(data: &[u8]) -> Result<Transition> {
    let mut r = Reader::new(data);
    r.skip(4)?;
    let effect = String::from_utf8_lossy(r.take(4)?).trim_end_matches('\0').to_string();
    let duration_ms = r.i32()?;
    let flags = r.u32()?;
    let color = r.u32()?.to_le_bytes();
    let name_off = r.u32()? as usize;
    let param_off = r.u32()? as usize;
    let param_size = r.u32()? as usize;
    r.set_pos(name_off);
    let module = r.wstring()?;
    r.set_pos(param_off);
    let params = r.take(param_size)?.to_vec();
    Ok(Transition { module, effect, duration_ms, flags, color, params })
}

/// Text Blitter object data. The strings are fixed-size, NUL-terminated ANSI
/// fields; the unread parts hold callbacks and editor data.
fn read_text_blitter(data: &[u8]) -> Result<TextBlitterDef> {
    let mut r = Reader::new(data);
    let text_field = |r: &mut Reader, size: usize| -> Result<String> {
        let raw = r.take(size)?;
        let raw = raw.split(|b| *b == 0).next().unwrap_or(&[]);
        Ok(raw.iter().map(|b| *b as char).collect())
    };
    r.skip(4)?;
    let mut t = TextBlitterDef { width: r.u16()? as i32, height: r.u16()? as i32, ..Default::default() };
    r.set_pos(140);
    t.text = text_field(&mut r, 1024)?;
    r.set_pos(1424);
    t.char_width = r.i32()?;
    t.char_height = r.i32()?;
    t.x_spacing = r.i32()?;
    t.y_spacing = r.i32()?;
    t.char_offset = r.i32()?;
    t.image_width = r.i32()?;
    t.image_height = r.i32()?;
    t.image_offset_x = r.i32()?;
    t.image_offset_y = r.i32()?;
    t.flags = r.i32()?;
    let _tab_width = r.i32()?;
    t.image = r.u16()?;
    t.charmap = text_field(&mut r, 256)?;
    r.set_pos(7104);
    for margin in &mut t.margins {
        *margin = r.i32()?;
    }
    t.horizontal_align = r.i32()?;
    t.vertical_align = r.i32()?;
    r.skip(4)?;
    t.animation = r.u8()?;
    r.skip(3)?;
    t.animation_speed = r.i32()?;
    let _counter = r.i32()?;
    for _ in 0..16 {
        t.animation_params.push(r.i32()?);
    }
    Ok(t)
}

/// Platform Movement object data: 8 unused bytes, nine numbers as 16-byte
/// text fields, then two option bytes.
fn read_platform(data: &[u8]) -> Option<PlatformDef> {
    let number = |index: usize| -> Option<i32> {
        let field = data.get(8 + index * 16..24 + index * 16)?;
        let text = field.split(|b| *b == 0).next()?;
        core::str::from_utf8(text).ok()?.trim().parse().ok()
    };
    Some(PlatformDef {
        max_x: number(0)?,
        max_y: number(1)?,
        x_accel: number(2)?,
        x_decel: number(3)?,
        gravity: number(4)?,
        jump_strength: number(5)?,
        jump_hold: number(6)?,
        step_up: number(7)?,
        slope_correction: number(8)?,
        through_collision_top: *data.get(152)? != 0,
        jump_through: *data.get(153)? != 0,
    })
}

/// Bit-packed opacity mask for fine collision, one bit per pixel.
fn collision_mask(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Vec::new();
    }
    let stride = (w + 7) / 8;
    let mut mask = vec![0u8; stride * h];
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] != 0 {
                mask[y * stride + x / 8] |= 1u8 << (x % 8);
            }
        }
    }
    mask
}

fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut dec = flate2::read::ZlibDecoder::new(data);
    dec.read_to_end(&mut out)
        .map_err(|e| Error(format!("zlib: {}", e)))?;
    Ok(out)
}

/// Draw one RGBA image onto the canvas at `(dx, dy)`. `mode` matches the
/// runtime: 0 normal alpha, 1 add (src*a + dst), 2 subtract (dst - src*dst).
fn blit(
    canvas: &mut [u8],
    cw: usize,
    ch: usize,
    img: &image::RawImage,
    dx: i32,
    dy: i32,
    mode: u8,
    alpha: u8,
) {
    for y in 0..img.height as i32 {
        let cy = dy + y;
        if cy < 0 || cy >= ch as i32 {
            continue;
        }
        for x in 0..img.width as i32 {
            let cx = dx + x;
            if cx < 0 || cx >= cw as i32 {
                continue;
            }
            let s = ((y as usize) * img.width as usize + x as usize) * 4;
            let d = ((cy as usize) * cw + cx as usize) * 4;
            let a = img.rgba[s + 3] as u32 * alpha as u32 / 255;
            if a == 0 {
                continue;
            }
            let src = |k: usize| img.rgba[s + k] as u32;
            match mode {
                1 => {
                    for k in 0..3 {
                        canvas[d + k] = (canvas[d + k] as u32 + src(k) * a / 255).min(255) as u8;
                    }
                }
                2 => {
                    for k in 0..3 {
                        let dst = canvas[d + k] as u32;
                        canvas[d + k] = dst.saturating_sub(src(k) * dst / 255) as u8;
                    }
                }
                _ => {
                    let inv = 255 - a;
                    for k in 0..3 {
                        canvas[d + k] = ((src(k) * a + canvas[d + k] as u32 * inv) / 255) as u8;
                    }
                }
            }
            canvas[d + 3] = 255;
        }
    }
}

fn sniff_sound(data: &[u8]) -> &'static str {
    if data.len() < 4 {
        "bin"
    } else if &data[0..4] == b"OggS" {
        "ogg"
    } else if &data[0..4] == b"RIFF" {
        "wav"
    } else if &data[0..3] == b"ID3" {
        "mp3"
    } else if &data[0..4] == b"FORM" {
        "aiff"
    } else {
        "bin"
    }
}
