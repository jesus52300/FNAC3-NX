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
use core::alloc::{GlobalAlloc, Layout};
use core::panic::PanicInfo;
use core::ptr;

use fusion_core::vm::{Runtime, Sprite};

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
}

static mut STATE: Option<State> = None;
static mut QUIT: bool = false;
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

/// Decode the packed IR and enter a frame. Returns 0 on success.
///
/// `data` must stay valid for this call only; the game is decoded into owned
/// memory.
#[no_mangle]
pub extern "C" fn fnac_init(data: *const u8, len: usize, start_frame: i32) -> i32 {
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
    if start_frame < 0 || start_frame as usize >= game.frames.len() {
        set_init_error("start frame is outside the game");
        return 3;
    }
    let game: &'static fusion_core::Game = Box::leak(Box::new(game));
    boot_note("runtime start");
    let mut rt = Runtime::new(game);
    boot_note("runtime ok");
    rt.enter_frame(start_frame as usize);
    boot_note("frame entered");
    unsafe {
        *core::ptr::addr_of_mut!(STATE) = Some(State { rt });
        *core::ptr::addr_of_mut!(QUIT) = false;
    }
    0
}

#[no_mangle]
pub extern "C" fn fnac_pack_version() -> u32 {
    fusion_core::PACK_VERSION
}

/// Last decode error, as a NUL-terminated string.
#[no_mangle]
pub extern "C" fn fnac_init_error() -> *const u8 {
    core::ptr::addr_of!(INIT_ERROR) as *const u8
}

#[no_mangle]
pub extern "C" fn fnac_tick() {
    let Some(s) = (unsafe { state() }) else { return };
    if s.rt.quit {
        unsafe { *core::ptr::addr_of_mut!(QUIT) = true };
        return;
    }
    s.rt.tick();
    // Apply frame changes requested by the game's own events.
    let mut guard = 0;
    while let Some(next) = s.rt.frame_jump.take() {
        s.rt.enter_frame(next);
        s.rt.restart = false;
        guard += 1;
        if guard > 4 {
            break;
        }
    }
    if s.rt.quit {
        unsafe { *core::ptr::addr_of_mut!(QUIT) = true };
    }
}

#[no_mangle]
pub extern "C" fn fnac_frame() -> i32 {
    unsafe { state().map(|s| s.rt.frame_index as i32).unwrap_or(-1) }
}

/// 1 while a visible Text Blitter with text is on screen. The frontend uses
/// this to show the Switch "X Continue" prompt during dialogue.
#[no_mangle]
pub extern "C" fn fnac_text_active() -> i32 {
    let Some(s) = (unsafe { state() }) else { return 0 };
    // PixelScaler frames (Dreamscape/Deepscape) show only the top-left
    // 256x192 part of the game window, magnified 4x.
    let (vw, vh) = if s.rt.frame_shader() == Some(7) {
        (256, 192)
    } else {
        (
            s.rt.game.meta.window_width as i32,
            s.rt.game.meta.window_height as i32,
        )
    };
    for inst in &s.rt.instances {
        if !inst.visible || inst.text.trim().is_empty() {
            continue;
        }
        let Some(def) = s.rt.object_def(inst.object_info) else { continue };
        if def.object_type != 33 {
            continue;
        }
        // The Text Blitter draws its glyphs from its top-left corner. Only
        // count text that is on screen, so the legend does not say "Continue"
        // while the dialogue box is still parked off-screen.
        let sx = inst.x - s.rt.scroll_x;
        let sy = inst.y - s.rt.scroll_y;
        if sx + inst.width > 0 && sx < vw && sy + inst.height > 0 && sy < vh {
            return 1;
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn fnac_frame_count() -> i32 {
    unsafe { state().map(|s| s.rt.game.frames.len() as i32).unwrap_or(0) }
}

#[no_mangle]
pub extern "C" fn fnac_frame_name() -> *const u8 {
    unsafe {
        state()
            .and_then(|s| s.rt.frame().map(|f| f.name.as_ptr()))
            .unwrap_or(ptr::null())
    }
}

/// Display window size from the application header, not the frame size. A
/// Fusion frame can be a large scrolling level; the window is what the player
/// sees.
#[no_mangle]
pub extern "C" fn fnac_window_width() -> i32 {
    unsafe {
        state()
            .map(|s| s.rt.game.meta.window_width as i32)
            .unwrap_or(1024)
    }
}

#[no_mangle]
pub extern "C" fn fnac_window_height() -> i32 {
    unsafe {
        state()
            .map(|s| s.rt.game.meta.window_height as i32)
            .unwrap_or(768)
    }
}

#[no_mangle]
pub extern "C" fn fnac_frame_width() -> i32 {
    unsafe { state().and_then(|s| s.rt.frame().map(|f| f.width)).unwrap_or(0) }
}

#[no_mangle]
pub extern "C" fn fnac_frame_height() -> i32 {
    unsafe { state().and_then(|s| s.rt.frame().map(|f| f.height)).unwrap_or(0) }
}

/// Frame background as 0x00BBGGRR (Fusion colour order).
#[no_mangle]
pub extern "C" fn fnac_background() -> u32 {
    unsafe { state().and_then(|s| s.rt.frame().map(|f| f.background)).unwrap_or(0) }
}

#[no_mangle]
pub extern "C" fn fnac_set_key(code: i32, down: i32) {
    let Some(s) = (unsafe { state() }) else { return };
    if (0..256).contains(&code) {
        s.rt.keys_down[code as usize] = down != 0;
    }
}

#[no_mangle]
pub extern "C" fn fnac_mouse_move(x: f32, y: f32) {
    let Some(s) = (unsafe { state() }) else { return };
    s.rt.mouse_x = x;
    s.rt.mouse_y = y;
}

#[no_mangle]
pub extern "C" fn fnac_mouse_button(button: i32, down: i32) {
    let Some(s) = (unsafe { state() }) else { return };
    let pressed = down != 0;
    if button == 0 {
        if pressed && !s.rt.mouse_left {
            s.rt.mouse_left_pressed = true;
        }
        s.rt.mouse_left = pressed;
    } else if button == 1 {
        if pressed {
            s.rt.mouse_right_pressed = true;
        }
    }
}

/// One playing sound, as the audio thread sees it. The audio itself is
/// decoded by the frontend; this is the state the events wrote.
#[repr(C)]
pub struct FnacSound {
    pub handle: u32,
    /// Fusion channel number (0 when the play is not tied to a channel).
    pub slot: i32,
    /// 0-100.
    pub volume: i32,
    /// -100 left, 0 centre, 100 right.
    pub pan: i32,
    /// Playback rate in Hz, 0 = the sample's own rate.
    pub frequency: i32,
    /// How far into the sample the play is, in milliseconds.
    pub position_ms: f32,
    /// Length of one play in milliseconds.
    pub duration_ms: f32,
}

/// Fill up to `cap` playing sounds and return the number written. The frontend
/// copies this list under a lock, then decodes and mixes outside it.
#[no_mangle]
pub extern "C" fn fnac_sounds(out: *mut FnacSound, cap: usize) -> usize {
    if out.is_null() || cap == 0 {
        return 0;
    }
    let Some(s) = (unsafe { state() }) else { return 0 };
    let now = s.rt.time_ms;
    let buf = unsafe { core::slice::from_raw_parts_mut(out, cap) };
    let mut n = 0;
    for c in s.rt.channels.iter().take(cap) {
        let remaining = (c.end_ms - now).max(0.0);
        let played = (c.duration_ms - remaining).max(0.0);
        buf[n] = FnacSound {
            handle: c.handle,
            slot: c.slot,
            volume: c.volume,
            pan: c.pan,
            frequency: c.frequency,
            position_ms: played as f32,
            duration_ms: c.duration_ms as f32,
        };
        n += 1;
    }
    n
}

/// Current frame view scroll (CenterDisplayX/Y).
#[no_mangle]
pub extern "C" fn fnac_scroll_x() -> i32 {
    unsafe { state().map(|s| s.rt.scroll_x).unwrap_or(0) }
}

#[no_mangle]
pub extern "C" fn fnac_scroll_y() -> i32 {
    unsafe { state().map(|s| s.rt.scroll_y).unwrap_or(0) }
}

/// Active frame shader index, or -1 when the frame has no shader.
#[no_mangle]
pub extern "C" fn fnac_frame_shader() -> i32 {
    unsafe {
        state()
            .and_then(|s| s.rt.frame_shader())
            .map(|v| v as i32)
            .unwrap_or(-1)
    }
}

/// Image bank index of the active frame shader's first image parameter, or -1.
#[no_mangle]
pub extern "C" fn fnac_frame_shader_image() -> i32 {
    unsafe {
        state()
            .and_then(|s| s.rt.frame_shader_image())
            .map(|v| v as i32)
            .unwrap_or(-1)
    }
}

/// Fill up to `cap` sprites and return the number written.
#[no_mangle]
pub extern "C" fn fnac_sprites(out: *mut Sprite, cap: usize) -> usize {
    if out.is_null() || cap == 0 {
        return 0;
    }
    let Some(s) = (unsafe { state() }) else { return 0 };
    let buf = unsafe { core::slice::from_raw_parts_mut(out, cap) };
    s.rt.collect_sprites(buf)
}

#[no_mangle]
pub extern "C" fn fnac_quit_requested() -> i32 {
    unsafe { if *core::ptr::addr_of!(QUIT) { 1 } else { 0 } }
}

/// Number of instances alive in the current frame.
#[no_mangle]
pub extern "C" fn fnac_instance_count() -> i32 {
    unsafe { state().map(|s| s.rt.instances.len() as i32).unwrap_or(0) }
}

/// Load the Ini object data (kcini.mfx) from an INI file. The frontend reads
/// the file and calls this after `fnac_init`. Invalid UTF-8 is ignored.
#[no_mangle]
pub extern "C" fn fnac_ini_load(data: *const u8, len: usize) {
    let Some(s) = (unsafe { state() }) else { return };
    if data.is_null() || len == 0 {
        return;
    }
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    if let Ok(text) = core::str::from_utf8(bytes) {
        s.rt.ini_load(text);
        let msg = alloc::format!("ini loaded {} values", s.rt.ini_values.len());
        boot_note(&msg);
    }
}

/// 1 when the game changed an Ini value since the last save.
#[no_mangle]
pub extern "C" fn fnac_ini_dirty() -> i32 {
    unsafe {
        state()
            .map(|s| if s.rt.ini_dirty { 1 } else { 0 })
            .unwrap_or(0)
    }
}

/// Serialize the Ini object state into `out`. Returns the full byte length.
/// When `cap` is too small nothing is written; call again with the size.
#[no_mangle]
pub extern "C" fn fnac_ini_text(out: *mut u8, cap: usize) -> usize {
    let Some(s) = (unsafe { state() }) else { return 0 };
    let text = s.rt.ini_text();
    let bytes = text.as_bytes();
    if !out.is_null() && cap >= bytes.len() {
        unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len()) };
    }
    bytes.len()
}

/// The frontend wrote the file: clear the dirty flag.
#[no_mangle]
pub extern "C" fn fnac_ini_clear_dirty() {
    if let Some(s) = unsafe { state() } {
        s.rt.ini_dirty = false;
    }
}
