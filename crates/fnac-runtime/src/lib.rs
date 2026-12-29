//! C ABI used by the Nintendo Switch frontend (`nro/source/main.cpp`).
//!
//! The whole game runtime is Rust: the packed IR is decoded here, the event
//! VM ticks here, and the frontend only uploads textures and draws the sprite
//! list this crate returns. That keeps the hot path (thousands of conditions
//! per frame) in optimized Rust.
//!
//! This crate is `no_std`. On the Switch it is linked into the libnx NRO; the
//! allocator is libnx/newlib `malloc`, and a panic aborts the process.

#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::panic::PanicInfo;

use fusion_core::draw::Sprite;
use fusion_core::vm::Runtime;

extern "C" {
    fn malloc(size: usize) -> *mut u8;
    fn free(ptr: *mut u8);
    fn abort() -> !;
    /// Frontend hook: writes one line to boot.log. Never returns a value.
    fn fnac_boot_note(msg: *const u8, len: usize);
}

/// Write one line to the frontend's boot log (no-op if it is closed).
fn boot_note(msg: &str) {
    unsafe { fnac_boot_note(msg.as_ptr(), msg.len()) }
}

struct LibnxAlloc;

unsafe impl GlobalAlloc for LibnxAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= 16 {
            malloc(layout.size())
        } else {
            // Over-align by hand: store the original pointer just before the
            // aligned block.
            let extra = layout.align() + core::mem::size_of::<usize>();
            let raw = malloc(layout.size() + extra);
            if raw.is_null() {
                return raw;
            }
            let base = raw as usize + core::mem::size_of::<usize>();
            let aligned = (base + layout.align() - 1) & !(layout.align() - 1);
            let slot = (aligned - core::mem::size_of::<usize>()) as *mut usize;
            *slot = raw as usize;
            aligned as *mut u8
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        if layout.align() <= 16 {
            free(p);
        } else {
            let slot = (p as usize - core::mem::size_of::<usize>()) as *const usize;
            free(*slot as *mut u8);
        }
    }
}

#[global_allocator]
static ALLOC: LibnxAlloc = LibnxAlloc;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // Leave a line in boot.log before the process dies. A Switch build shows
    // no text for an abort, so this is the only clue on hardware.
    let mut text = "panic";
    if let Some(s) = info.message().as_str() {
        text = s;
    }
    boot_note(text);
    if let Some(loc) = info.location() {
        boot_note(loc.file());
    }
    unsafe { abort() }
}

struct State {
    rt: Runtime<'static>,
    sprites: Vec<Sprite>,
}

static mut STATE: Option<State> = None;
static mut INIT_ERROR: [u8; 192] = [0; 192];

fn set_init_error(msg: &str) {
    unsafe {
        let buf = &mut *core::ptr::addr_of_mut!(INIT_ERROR);
        let n = msg.len().min(buf.len() - 1);
        buf[..n].copy_from_slice(&msg.as_bytes()[..n]);
        buf[n] = 0;
    }
}

#[inline]
unsafe fn state() -> Option<&'static mut State> {
    (*core::ptr::addr_of_mut!(STATE)).as_mut()
}

/// Read a value of the runtime, or the default before [`fnac_init`].
fn read<T: Default>(f: impl FnOnce(&Runtime<'static>) -> T) -> T {
    unsafe { state() }.map(|s| f(&s.rt)).unwrap_or_default()
}

/// Decode the packed IR. Returns 0 on success. `seed` starts the random
/// numbers. Call [`fnac_ini_load`] next and then [`fnac_start`].
///
/// `data` must stay valid for this call only; the game is decoded into owned
/// memory.
#[no_mangle]
pub extern "C" fn fnac_init(data: *const u8, len: usize, seed: u32) -> i32 {
    set_init_error("");
    if data.is_null() || len == 0 {
        set_init_error("game.fnac is empty");
        return 1;
    }
    boot_note("decode start");
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    let game = match fusion_core::bin::decode(bytes) {
        Ok(g) => g,
        Err(e) => {
            set_init_error(&e);
            return 2;
        }
    };
    boot_note("decode ok");
    let game: &'static fusion_core::Game = Box::leak(Box::new(game));
    let rt = Runtime::new(game, seed);
    boot_note("runtime ok");
    unsafe { *core::ptr::addr_of_mut!(STATE) = Some(State { rt, sprites: Vec::new() }) };
    0
}

/// Enter the first frame. The events of its first loop run here, so the save
/// file must be loaded before. Returns 0 on success.
#[no_mangle]
pub extern "C" fn fnac_start(frame: i32) -> i32 {
    let Some(s) = (unsafe { state() }) else { return 1 };
    if frame < 0 || frame as usize >= s.rt.game.frames.len() {
        set_init_error("start frame is outside the game");
        return 3;
    }
    s.rt.enter_frame(frame as usize);
    boot_note("frame entered");
    0
}

#[no_mangle]
pub extern "C" fn fnac_pack_version() -> u32 {
    fusion_core::PACK_VERSION
}

/// Last error of [`fnac_init`] or [`fnac_start`], as a NUL-terminated string.
#[no_mangle]
pub extern "C" fn fnac_init_error() -> *const u8 {
    core::ptr::addr_of!(INIT_ERROR) as *const u8
}

#[no_mangle]
pub extern "C" fn fnac_tick() {
    if let Some(s) = unsafe { state() } {
        s.rt.tick();
    }
}

#[no_mangle]
pub extern "C" fn fnac_frame() -> i32 {
    read(|rt| rt.frame_index as i32)
}

/// 1 while a visible Text Blitter with text is on screen. The frontend uses
/// this to show the "Continue" prompt during dialogue.
#[no_mangle]
pub extern "C" fn fnac_text_active() -> i32 {
    read(|rt| {
        // PixelScaler frames show the top-left 256x192 part of the window,
        // four times larger.
        let zoom = if rt.frame_shader() == Some(7) { 4 } else { 1 };
        let meta = &rt.game.meta;
        rt.text_on_screen(meta.window_width / zoom, meta.window_height / zoom).into()
    })
}

/// Display window size from the application header, not the frame size. A
/// Fusion frame can be a large scrolling level; the window is what the player
/// sees.
#[no_mangle]
pub extern "C" fn fnac_window_width() -> i32 {
    read(|rt| rt.game.meta.window_width)
}

#[no_mangle]
pub extern "C" fn fnac_window_height() -> i32 {
    read(|rt| rt.game.meta.window_height)
}

#[no_mangle]
pub extern "C" fn fnac_frame_width() -> i32 {
    read(|rt| rt.frame().width)
}

#[no_mangle]
pub extern "C" fn fnac_frame_height() -> i32 {
    read(|rt| rt.frame().height)
}

/// Frame background as 0x00BBGGRR (Fusion colour order).
#[no_mangle]
pub extern "C" fn fnac_background() -> u32 {
    read(|rt| u32::from_le_bytes(rt.background))
}

/// How much of the fade from black is left, 1 to 0.
#[no_mangle]
pub extern "C" fn fnac_fade() -> f32 {
    read(|rt| rt.fade())
}

/// 1 while the game shows the mouse pointer.
#[no_mangle]
pub extern "C" fn fnac_cursor() -> i32 {
    read(|rt| rt.cursor.into())
}

#[no_mangle]
pub extern "C" fn fnac_set_key(code: i32, down: i32) {
    let Some(s) = (unsafe { state() }) else { return };
    if let Some(key) = s.rt.input.keys.get_mut(code as usize) {
        *key = down != 0;
    }
}

/// Mouse place in window pixels.
#[no_mangle]
pub extern "C" fn fnac_mouse_move(x: f32, y: f32) {
    let Some(s) = (unsafe { state() }) else { return };
    s.rt.input.mouse_x = x;
    s.rt.input.mouse_y = y;
}

/// The left mouse button goes down. No event of the game tests its release or
/// another button.
#[no_mangle]
pub extern "C" fn fnac_mouse_press() {
    if let Some(s) = unsafe { state() } {
        s.rt.input.press();
    }
}

/// One playing sound. The audio itself is decoded by the frontend; this is the
/// state the events wrote.
#[repr(C)]
pub struct FnacSound {
    /// Different for every play.
    pub id: u32,
    pub handle: u32,
    /// 0-100.
    pub volume: i32,
    /// -100 left, 0 centre, 100 right.
    pub pan: i32,
    /// Playback rate in Hz.
    pub frequency: i32,
    /// 1 when the sample starts again at its end.
    pub looping: i32,
    /// Changes when the events move the play head to `position_ms`.
    pub seeks: u32,
    pub position_ms: f32,
}

/// Fill up to `cap` playing sounds and return the number written.
#[no_mangle]
pub extern "C" fn fnac_sounds(out: *mut FnacSound, cap: usize) -> usize {
    if out.is_null() || cap == 0 {
        return 0;
    }
    let Some(s) = (unsafe { state() }) else { return 0 };
    let buf = unsafe { core::slice::from_raw_parts_mut(out, cap) };
    let playing = &s.rt.sounds.playing;
    for (out, c) in buf.iter_mut().zip(playing) {
        *out = FnacSound {
            id: c.id,
            handle: c.handle,
            volume: c.volume,
            pan: c.pan,
            frequency: c.frequency,
            looping: (c.loops_left != 0).into(),
            seeks: c.seeks,
            position_ms: c.position_ms as f32,
        };
    }
    playing.len().min(cap)
}

/// Current frame view scroll (CenterDisplayX/Y).
#[no_mangle]
pub extern "C" fn fnac_scroll_x() -> i32 {
    read(|rt| rt.scroll_x)
}

/// Active frame shader index, or -1 when the frame has no shader.
#[no_mangle]
pub extern "C" fn fnac_frame_shader() -> i32 {
    read(|rt| Some(rt.frame_shader().map_or(-1, i32::from))).unwrap_or(-1)
}

/// Image bank index of the active frame shader's first image parameter, or -1.
#[no_mangle]
pub extern "C" fn fnac_frame_shader_image() -> i32 {
    read(|rt| Some(rt.frame_shader_image().map_or(-1, i32::from))).unwrap_or(-1)
}

/// The sprites of the current frame, back to front. The list is valid until
/// the next call.
#[no_mangle]
pub extern "C" fn fnac_sprites(count: *mut usize) -> *const Sprite {
    let Some(s) = (unsafe { state() }) else {
        unsafe { *count = 0 };
        return core::ptr::null();
    };
    s.rt.collect_sprites(&mut s.sprites);
    unsafe { *count = s.sprites.len() };
    s.sprites.as_ptr()
}

#[no_mangle]
pub extern "C" fn fnac_quit_requested() -> i32 {
    read(|rt| rt.quit.into())
}

/// Number of objects alive in the current frame.
#[no_mangle]
pub extern "C" fn fnac_instance_count() -> i32 {
    read(|rt| rt.objects.iter().flatten().count() as i32)
}

/// Load the Ini object data (kcini.mfx) from an INI file. The frontend reads
/// the file and calls this between `fnac_init` and `fnac_start`. Invalid UTF-8
/// is ignored.
#[no_mangle]
pub extern "C" fn fnac_ini_load(data: *const u8, len: usize) {
    let Some(s) = (unsafe { state() }) else { return };
    if data.is_null() || len == 0 {
        return;
    }
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    if let Ok(text) = core::str::from_utf8(bytes) {
        s.rt.ini.load(text);
        boot_note(&alloc::format!("ini loaded {} values", s.rt.ini.values.len()));
    }
}

/// 1 when the game changed an Ini value since the last save.
#[no_mangle]
pub extern "C" fn fnac_ini_dirty() -> i32 {
    read(|rt| rt.ini.dirty.into())
}

/// Serialize the Ini object state into `out`. Returns the full byte length.
/// When `cap` is too small nothing is written; call again with the size.
#[no_mangle]
pub extern "C" fn fnac_ini_text(out: *mut u8, cap: usize) -> usize {
    let text = read(|rt| rt.ini.text());
    if !out.is_null() && cap >= text.len() {
        unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len()) };
    }
    text.len()
}

/// The frontend wrote the file: clear the dirty flag.
#[no_mangle]
pub extern "C" fn fnac_ini_clear_dirty() {
    if let Some(s) = unsafe { state() } {
        s.rt.ini.dirty = false;
    }
}
