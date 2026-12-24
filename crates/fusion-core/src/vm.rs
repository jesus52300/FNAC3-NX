//! Runtime state for one running frame.
//!
//! This owns the object instances, their alterable values, flags and strings,
//! the global values, the key state and the named timers. The event
//! interpreter lives in [`crate::event`]: each condition/action pair is keyed
//! by `(object_type, num)` and dispatches exactly like the original runtime.
//!
//! Opcodes are *not* guessed. `missing_conditions` and `missing_actions`
//! report which pairs the runtime does not handle yet, so a run over the real
//! game data drives the next implementation step.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::model::{Frame, Game, GlobalValueKind, ObjectDef, Param};

/// Fusion stores "Visible at start" in the object common new-flags word.
/// Quick backdrops (type 0) and backdrops (type 1) are always visible;
/// everything else follows bit 3.
fn starts_visible(def: Option<&ObjectDef>) -> bool {
    match def {
        Some(d) if d.object_type <= 1 => true,
        Some(d) => d.oc_flags2 & 0x0008 != 0,
        None => true,
    }
}

#[derive(Debug, Clone)]
pub struct ObjectInstance {
    pub handle: u16,
    pub object_info: u16,
    pub x: i32,
    pub y: i32,
    pub layer: i16,
    pub visible: bool,
    pub animation: u16,
    pub direction: u16,
    /// Current image number inside the animation direction.
    pub frame: u16,
    /// Current image handle, used for the sprite and its size.
    pub image: u16,
    pub values: Vec<i32>,
    pub strings: Vec<String>,
    pub flags: u32,
    pub counter: i32,
    /// Text Blitter string. Defaults to the object data and changes with 33/80.
    pub text: String,
    /// Text Blitter colour (RGB bytes). Defaults to the object's ink RGB and
    /// changes with action 33/66 (Set text colour).
    pub text_color: [u8; 3],
    /// Word wrapping from action 33/111 (None = the object's start flag).
    pub word_wrap: Option<bool>,
    pub alpha: i32,
    /// Animation stopped by action 2/15 (2/16 starts it again).
    pub anim_stopped: bool,
    /// Frame forced by action 2/40 (2/41 restores the normal sequence).
    pub force_frame: bool,
    /// The animation reached its last frame on this tick.
    pub anim_finished: bool,
    /// Animation index that just finished (conditions name the animation).
    pub finished_anim: u16,
    /// Finite animation has ended and holds its last frame. This is not an
    /// explicit stop (2/15): 2/16 does not make it advance again.
    pub anim_done: bool,
    /// Loops left for a finite direction (`repeat` > 0). Unused when the
    /// direction repeats forever (`repeat` == 0).
    pub loops_left: i16,
    /// Animation speed accumulator, 0..=100. Every tick the direction's
    /// `max_speed` is added and one animation frame is taken for each full 100.
    /// This is Anaconda's `Active::counter` (`Chowdren/base/objects/active.cpp`).
    pub anim_counter: i32,
    /// Draw order inside a layer (BringToFront / BringToBack).
    pub z: i32,
    /// Scale from actions 2/85-2/87 (1.0 = original size).
    pub scale_x: f32,
    pub scale_y: f32,
    /// Hot spot of the current image.
    pub offset_x: i32,
    pub offset_y: i32,
    pub width: i32,
    pub height: i32,
    /// Current shader effect (index into `Game::shaders`), changed by 2/63.
    pub effect_id: u32,
    /// Current shader effect parameter values, changed by 2/64.
    pub effect_params: Vec<u32>,
}

/// One sprite for the renderer. `image` is an image bank index.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Sprite {
    pub image: u16,
    pub alpha: u8,
    pub _pad: u8,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// 0 normal, 1 additive ink, 2 subtractive ink.
    pub mode: u32,
    /// Source rectangle in the texture, normalized 0..1. Text glyphs use a
    /// sub-rectangle of the font sheet; normal sprites use the whole texture.
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    /// HWA RGB coefficient (255 = unchanged).
    pub tr: u8,
    pub tg: u8,
    pub tb: u8,
    pub blend: u8,
    /// HWA shader effect kind: 0 none, 1 SimpleMask, 2 PixelScrambleRev,
    /// 3 FlipX. Other shaders draw as plain sprites.
    pub effect: u32,
    /// Effect parameters, prepared for the renderer.
    pub p0: f32,
    pub p1: f32,
    pub p2: f32,
    pub p3: f32,
    /// Second texture for PixelScrambleRev (key image), image bank index.
    pub key_image: u16,
    pub _pad2: u16,
}

/// One playing sample on the Fusion Sound object. The audio itself is decoded
/// by the Switch frontend from `sounds.fnac`; this keeps the state the events
/// read: which sample plays, when it ends and how many loops are left.
#[derive(Debug, Clone)]
pub struct SoundChannel {
    /// Sound handle from the game data (0 when only the name is known).
    pub handle: u32,
    pub name: String,
    /// Fusion channel number used by the channel actions (1..n). 0 means the
    /// play was not tied to a numbered channel.
    pub slot: i32,
    /// Length of one play in milliseconds.
    pub duration_ms: f64,
    /// Time in milliseconds when the current play ends.
    pub end_ms: f64,
    /// Milliseconds of the sample already played (SetSamplePosition).
    pub position_ms: f64,
    /// Repeats left: -1 = loop forever, 0 = stop after this play.
    pub loops_left: i32,
    /// 0-100, from the volume actions. The frontend applies it.
    pub volume: i32,
    /// -100 left, 0 centre, 100 right (SetChannelPan).
    pub pan: i32,
    /// Playback rate in Hz; 0 keeps the sample's own rate.
    pub frequency: i32,
}

/// True when a channel plays the sample the events named, by handle or by
/// name, as Fusion's sample parameters allow.
fn channel_matches(c: &SoundChannel, handle: u32, name: &str) -> bool {
    if handle > 0 {
        c.handle == handle
    } else if !name.is_empty() {
        c.name.eq_ignore_ascii_case(name)
    } else {
        false
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpKey {
    pub object_type: i16,
    pub num: i16,
}

pub struct Runtime<'a> {
    pub game: &'a Game,
    pub frame_index: usize,
    pub instances: Vec<ObjectInstance>,
    pub globals: Vec<i32>,
    pub global_strings: Vec<String>,
    /// Set by actions (-3, 2), (-3, 5) and (-3, 6); the host applies it.
    pub frame_jump: Option<usize>,
    pub quit: bool,
    pub restart: bool,
    pub missing_conditions: Vec<OpKey>,
    pub missing_actions: Vec<OpKey>,
    pub missing_expressions: Vec<OpKey>,
    /// Ini object state (kcini.mfx). The frontend loads and saves the file;
    /// group names and keys are case-insensitive like the Windows profile API.
    pub ini_file: String,
    pub ini_group: String,
    pub ini_values: Vec<(String, String, String)>,
    /// True after the game changes an Ini value, so the frontend knows to
    /// write the file again.
    pub ini_dirty: bool,
    pub keys_down: [bool; 256],
    pub keys_pressed: [bool; 256],
    prev_keys_down: [bool; 256],
    /// Virtual mouse, in frame pixels. The Switch frontend drives it from the
    /// left stick, the touch screen and the A button.
    pub mouse_x: f32,
    pub mouse_y: f32,
    /// View scroll in frame coordinates (CenterDisplayX/Y). Sprites, text and
    /// hit tests subtract this offset.
    pub scroll_x: i32,
    pub scroll_y: i32,
    pub mouse_left: bool,
    pub mouse_left_pressed: bool,
    pub mouse_right_pressed: bool,
    pub timers: Vec<(String, f64)>,
    /// Milliseconds since the current frame started (Fusion's timer object).
    pub frame_time_ms: f64,
    /// Offset of the timer object: the timer value is `frame_time_ms - timer_base_ms`.
    /// "Set timer" sets it so the timer reads the given value from now on.
    pub timer_base_ms: f64,
    /// Timer thresholds that fired in this frame: (condition num, ms, tick).
    pub timer_fired: Vec<(i16, f64, u64)>,
    /// "Every N ms" conditions: interval and next due time.
    pub timer_every: Vec<(f64, f64)>,
    /// Named timers an event checked in this pass.
    pub timer_hit: Vec<String>,
    /// Active state of the frame's event groups, by group id.
    pub group_active: BTreeMap<u16, bool>,
    /// Events with a "Not Always" condition that already ran for the current
    /// true period. Cleared when their conditions turn false again.
    pub not_always_done: Vec<u64>,
    /// Last trigger time per event for the RestrictFor condition (-1/-4).
    pub restrict_last: BTreeMap<u64, f64>,
    /// Playing samples. Channels live across frames, like the original
    /// runtime, so music started in one frame keeps playing in the next.
    pub channels: Vec<SoundChannel>,
    /// Every sample the events asked to play: `(handle, name)`. Used by the
    /// debug report to show which names matched a bank entry.
    pub sound_plays: Vec<(u32, String)>,

    pub start_pass: bool,
    pub events_once: Vec<u64>,
    /// Position of the event that is running now, for "run this event once".
    pub current_event: u64,
    /// Fast loop state: current loop name, its index, and a nesting guard.
    pub loop_name: Option<String>,
    pub loop_indices: BTreeMap<String, i32>,
    pub loop_depth: u8,
    /// Set by StopLoop to end the running fast loop.
    pub loop_stop: bool,
    pub events_run: u64,
    pub conditions_evaluated: u64,
    pub time_ms: f64,
    /// Size of the alterable value/string arrays per object handle. The
    /// decompiler does not read the editor defaults for most objects, so the
    /// size comes from the highest index the frame events use.
    pub value_counts: BTreeMap<u16, usize>,
    pub string_counts: BTreeMap<u16, usize>,
    /// Layers the frame editor put each object on. A runtime-created object
    /// with no parent inherits its object's editor layer, not layer 0.
    default_layers: Vec<(u16, i16)>,
    /// Image handle (what animations store) to image bank index (what the
    /// renderer and asset pack use). They are not the same number.
    image_by_handle: BTreeMap<u16, usize>,
    /// Object handle to definition, indexed directly for O(1) lookup. A
    /// linear scan over all object definitions was a bottleneck on the
    /// Deepscape frames, which have over a thousand instances.
    def_by_handle: Vec<Option<&'a ObjectDef>>,
    ticks: u64,
    /// State of the generator behind the system expression Random (`-1/1`).
    pub rand_state: u32,
}

impl<'a> Runtime<'a> {
    pub fn new(game: &'a Game) -> Self {
        let mut image_by_handle = BTreeMap::new();
        for (index, image) in game.images.iter().enumerate() {
            if image.handle <= u16::MAX as u32 {
                image_by_handle.insert(image.handle as u16, index);
            }
        }
        let max_handle = game.objects.iter().map(|o| o.handle as usize).max().unwrap_or(0);
        let mut def_by_handle: Vec<Option<&'a ObjectDef>> = alloc::vec![None; max_handle + 1];
        for o in &game.objects {
            def_by_handle[o.handle as usize] = Some(o);
        }
        let mut globals = Vec::new();
        for g in &game.global_values {
            globals.push(match g.value {
                GlobalValueKind::Int(v) => v,
                GlobalValueKind::Float(v) => v as i32,
            });
        }
        let mut keys_down = [false; 256];
        keys_down[0] = false;
        let (value_counts, string_counts) = scan_alterable_counts(game);
        Self {
            game,
            frame_index: 0,
            instances: Vec::new(),
            globals,
            global_strings: game.global_strings.clone(),
            frame_jump: None,
            quit: false,
            restart: false,
            missing_conditions: Vec::new(),
            missing_actions: Vec::new(),
            missing_expressions: Vec::new(),
            ini_file: String::new(),
            ini_group: String::new(),
            ini_values: Vec::new(),
            ini_dirty: false,
            keys_down,
            keys_pressed: [false; 256],
            prev_keys_down: [false; 256],
            mouse_x: 512.0,
            mouse_y: 384.0,
            scroll_x: 0,
            scroll_y: 0,
            mouse_left: false,
            mouse_left_pressed: false,
            mouse_right_pressed: false,
            timers: Vec::new(),
            frame_time_ms: 0.0,
            timer_base_ms: 0.0,
            timer_fired: Vec::new(),
            timer_every: Vec::new(),
            timer_hit: Vec::new(),
            group_active: BTreeMap::new(),
            not_always_done: Vec::new(),
            restrict_last: BTreeMap::new(),
            channels: Vec::new(),
            sound_plays: Vec::new(),

            start_pass: false,
            events_once: Vec::new(),
            current_event: 0,
            loop_name: None,
            loop_indices: BTreeMap::new(),
            loop_depth: 0,
            loop_stop: false,
            events_run: 0,
            conditions_evaluated: 0,
            time_ms: 0.0,
            value_counts,
            string_counts,
            default_layers: Vec::new(),
            image_by_handle,
            def_by_handle,
            ticks: 0,
            rand_state: 1,
        }
    }

    pub fn frame(&self) -> Option<&'a Frame> {
        self.game.frames.get(self.frame_index)
    }

    /// Virtual frame size from chunk 13122, falling back to the window size.
    pub fn virtual_rect(&self) -> (i32, i32, i32, i32) {
        let ww = self.game.meta.window_width;
        let wh = self.game.meta.window_height;
        if let Some(f) = self.frame() {
            if f.virtual_right > f.virtual_left && f.virtual_bottom > f.virtual_top {
                return (f.virtual_left, f.virtual_top, f.virtual_right, f.virtual_bottom);
            }
        }
        (0, 0, ww, wh)
    }

    pub fn center_display_x(&mut self, value: i32) {
        let ww = self.game.meta.window_width;
        let (left, _, right, _) = self.virtual_rect();
        let max = (right - left - ww).max(0);
        self.scroll_x = (value - ww / 2 - left).clamp(0, max);
    }

    pub fn center_display_y(&mut self, value: i32) {
        let wh = self.game.meta.window_height;
        let (_, top, _, bottom) = self.virtual_rect();
        let max = (bottom - top - wh).max(0);
        self.scroll_y = (value - wh / 2 - top).clamp(0, max);
    }

    /// Active frame shader index, if the frame enables one.
    pub fn frame_shader(&self) -> Option<u16> {
        self.frame().and_then(|f| f.frame_effect.as_ref()).map(|e| e.shader)
    }

    /// First image parameter of the active frame shader, as an image bank
    /// index. Used by the Switch frontend for the PixelScaler grid overlay.
    pub fn frame_shader_image(&self) -> Option<u16> {
        let effect = self.frame()?.frame_effect.as_ref()?;
        let shader = self.game.shaders.get(effect.shader as usize)?;
        for (i, p) in shader.params.iter().enumerate() {
            if p.kind == 3 {
                let handle = *effect.params.get(i)? as u16;
                return self.image_index(handle).map(|v| v as u16);
            }
        }
        None
    }

    /// Build the object list for the current frame from the frame's placed
    /// instances and each object definition's defaults.
    pub fn start_frame(&mut self) {
        self.instances.clear();
        self.timers.clear();
        self.events_once.clear();
        self.not_always_done.clear();
        self.restrict_last.clear();
        self.frame_time_ms = 0.0;
        self.timer_base_ms = 0.0;
        self.loop_stop = false;
        self.timer_fired.clear();
        self.timer_every.clear();
        self.scroll_x = 0;
        self.scroll_y = 0;
        self.group_active.clear();
        self.default_layers.clear();
        self.ticks = 0;
        let Some(frame) = self.frame() else { return };
        for inst in &frame.instances {
            self.default_layers.push((inst.object_info, inst.layer));
        }
        for g in &frame.groups {
            // Bit 0 of the group header flags means "deactivated at start".
            self.group_active.insert(g.id, g.flags & 1 == 0);
        }
        for inst in &frame.instances {
            let def = self.object_def(inst.object_info);
            // Fusion can place an object in the frame editor without creating
            // it at startup. Events can still create it later.
            if def
                .map(|d| d.do_not_create_at_start)
                .unwrap_or(false)
            {
                continue;
            }
            let (image, off_x, off_y, width, height) = def
                .map(|d| self.initial_image(d))
                .unwrap_or((0, 0, 0, 0, 0));
            let value_count = self
                .value_counts
                .get(&inst.object_info)
                .copied()
                .unwrap_or(0)
                .max(def.map(|d| d.values.len()).unwrap_or(0));
            let string_count = self
                .string_counts
                .get(&inst.object_info)
                .copied()
                .unwrap_or(0)
                .max(def.map(|d| d.strings.len()).unwrap_or(0));
            let mut values = def.map(|d| d.values.clone()).unwrap_or_default();
            values.resize(value_count, 0);
            let mut strings = def.map(|d| d.strings.clone()).unwrap_or_default();
            strings.resize(string_count, String::new());
            let start_anim = def
                .and_then(|d| d.animations.first())
                .map(|a| a.index)
                .unwrap_or(0);
            self.instances.push(ObjectInstance {
                handle: inst.handle,
                object_info: inst.object_info,
                x: inst.x,
                y: inst.y,
                layer: inst.layer,
                visible: starts_visible(def),
                animation: start_anim,
                direction: 0,
                frame: 0,
                image,
                values,
                strings,
                flags: 0,
                counter: def.and_then(|d| d.counter.as_ref()).map(|c| c.initial).unwrap_or(0),
                text: def
                    .and_then(|d| d.text_blitter.as_ref())
                    .map(|t| t.text.clone())
                    .unwrap_or_default(),
                text_color: def.map(|d| d.ink_rgb).unwrap_or([255, 255, 255]),
                word_wrap: None,
                // Fusion's alpha coefficient: 0 is opaque, 255 fully
                // transparent. The game fades objects by walking this value.
                alpha: 0,
                anim_stopped: false,
                force_frame: false,
                anim_finished: false,
                finished_anim: 0,
                anim_done: false,
                loops_left: def
                    .and_then(|d| d.animations.first())
                    .and_then(|a| a.directions.first())
                    .map(|d| d.repeat)
                    .unwrap_or(0),
                // Same seed as a runtime-created object: the start speed, so an
                // animation at speed 100 moves on the first tick.
                anim_counter: def
                    .and_then(|d| d.animations.first())
                    .and_then(|a| a.directions.first())
                    .map(|d| d.max_speed.max(0) as i32)
                    .unwrap_or(0),
                z: 0,
                scale_x: 1.0,
                scale_y: 1.0,
                offset_x: off_x,
                offset_y: off_y,
                width,
                height,
                effect_id: def.map(|d| d.effect_id).unwrap_or(0),
                effect_params: def.map(|d| d.effect_params.clone()).unwrap_or_default(),
            });
        }
    }

    /// Map an image handle from the game data to the image bank index used by
    /// the asset pack. Animation frames and backdrop images store handles.
    pub fn image_index(&self, handle: u16) -> Option<usize> {
        self.image_by_handle.get(&handle).copied()
    }

    /// First picture of an object: its backdrop image, or animation 0 / frame 0.
    fn initial_image(&self, def: &crate::model::ObjectDef) -> (u16, i32, i32, i32, i32) {
        if let Some(bd) = &def.backdrop {
            if bd.image < 0 {
                return (0, 0, 0, bd.width, bd.height);
            }
            let index = self.image_index(bd.image as u16).unwrap_or(0) as u16;
            return (index, 0, 0, bd.width, bd.height);
        }
        if let Some(counter) = &def.counter {
            return (0, 0, 0, counter.width, counter.height);
        }
        if let Some(text) = &def.text_blitter {
            return (0, 0, 0, text.width, text.height);
        }
        let handle = def
            .animations
            .first()
            .and_then(|a| a.directions.first())
            .and_then(|d| d.frames.first())
            .copied()
            .unwrap_or(0);
        let image = self.image_index(handle).unwrap_or(0) as u16;
        let img = self.game.images.get(image as usize);
        (
            image,
            img.map(|i| i.hot_x as i32).unwrap_or(0),
            img.map(|i| i.hot_y as i32).unwrap_or(0),
            img.map(|i| i.width as i32).unwrap_or(0),
            img.map(|i| i.height as i32).unwrap_or(0),
        )
    }

    /// Layer the frame editor put an object on, even when it is not created
    /// at start. Runtime creations stay on that layer unless a parent says
    /// otherwise. Higher layer numbers draw in front.
    pub fn default_layer(&self, object_info: u16) -> Option<i16> {
        self.default_layers
            .iter()
            .filter(|(info, _)| *info == object_info)
            .map(|(_, layer)| *layer)
            .max()
    }

    /// Start or restart the current frame and run its start-of-frame events.
    pub fn enter_frame(&mut self, index: usize) {
        if index < self.game.frames.len() {
            self.frame_index = index;
        }
        self.restart = false;
        self.start_frame();
        self.run_events(true);
    }

    /// Advance one tick: raise key edges, advance animations, run the events.
    pub fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        for i in 0..256 {
            self.keys_pressed[i] = self.keys_down[i] && !self.prev_keys_down[i];
        }
        self.prev_keys_down = self.keys_down;
        self.time_ms += 1000.0 / self.game.meta.frame_rate.max(1) as f64;
        self.frame_time_ms += 1000.0 / self.game.meta.frame_rate.max(1) as f64;
        self.update_sounds();
        self.advance_animations();
        self.run_events(false);
        self.mouse_left_pressed = false;
        self.mouse_right_pressed = false;
    }

    pub fn any_key_pressed(&self) -> bool {
        self.keys_pressed.iter().any(|k| *k)
    }

    pub fn any_key_down(&self) -> bool {
        self.keys_down.iter().any(|k| *k)
    }

    /// Image index, hot spot and size for an animation position.
    fn image_for(
        &self,
        object_info: u16,
        animation: u16,
        direction: u16,
        frame: u16,
    ) -> Option<(u16, i32, i32, i32, i32)> {
        let def = self.object_def(object_info)?;
        let anim = def.animations.iter().find(|a| a.index == animation)?;
        let dir = anim.directions.get(direction as usize)?;
        let handle = *dir.frames.get(frame as usize).or_else(|| dir.frames.first())?;
        let image = self.image_index(handle)? as u16;
        let img = self.game.images.get(image as usize)?;
        Some((image, img.hot_x as i32, img.hot_y as i32, img.width as i32, img.height as i32))
    }

    /// Refresh an instance's current image after its animation changed.
    pub fn sync_image(&mut self, handle: u16) {
        let Some(inst) = self.instance(handle) else { return };
        let (object_info, animation, direction, frame) =
            (inst.object_info, inst.animation, inst.direction, inst.frame);
        let Some((image, ox, oy, w, h)) = self.image_for(object_info, animation, direction, frame)
        else {
            return;
        };
        if let Some(inst) = self.instance_mut(handle) {
            inst.image = image;
            inst.offset_x = (ox as f32 * inst.scale_x) as i32;
            inst.offset_y = (oy as f32 * inst.scale_y) as i32;
            inst.width = (w as f32 * inst.scale_x) as i32;
            inst.height = (h as f32 * inst.scale_y) as i32;
        }
    }

    /// Create an instance at frame position, the way Fusion's "create object"
    /// action does. `parent` only chooses the layer, as in the original.
    pub fn create_instance(
        &mut self,
        object_info: u16,
        x: i32,
        y: i32,
        layer: i16,
    ) -> Option<u16> {
        self.object_def(object_info)?;
        let next = self.instances.iter().map(|i| i.handle as u32).max().unwrap_or(0) + 1;
        if next > u16::MAX as u32 {
            return None;
        }
        let handle = next as u16;
        let def = self.object_def(object_info)?;
        let (image, off_x, off_y, width, height) = self.initial_image(def);
        let value_count = self
            .value_counts
            .get(&object_info)
            .copied()
            .unwrap_or(0)
            .max(def.values.len());
        let string_count = self
            .string_counts
            .get(&object_info)
            .copied()
            .unwrap_or(0)
            .max(def.strings.len());
        let mut values = def.values.clone();
        values.resize(value_count, 0);
        let mut strings = def.strings.clone();
        strings.resize(string_count, String::new());
        let start_anim = def.animations.first().map(|a| a.index).unwrap_or(0);
        self.instances.push(ObjectInstance {
            handle,
            object_info,
            x,
            y,
            layer,
            visible: true,
            animation: start_anim,
            direction: 0,
            frame: 0,
            image,
            values,
            strings,
            flags: 0,
            counter: def.counter.as_ref().map(|c| c.initial).unwrap_or(0),
            text: def
                .text_blitter
                .as_ref()
                .map(|t| t.text.clone())
                .unwrap_or_default(),
            text_color: def.ink_rgb,
            word_wrap: None,
            // Fusion alpha: 0 opaque, 255 transparent.
            alpha: 0,
            anim_stopped: false,
            force_frame: false,
            anim_finished: false,
            finished_anim: 0,
            anim_done: false,
            loops_left: def
                .animations
                .first()
                .and_then(|a| a.directions.first())
                .map(|d| d.repeat)
                .unwrap_or(0),
            // Anaconda seeds the counter with the start speed on creation, so
            // speed 100 advances on the very first tick.
            anim_counter: def
                .animations
                .first()
                .and_then(|a| a.directions.first())
                .map(|d| d.max_speed.max(0) as i32)
                .unwrap_or(0),
            z: 0,
            scale_x: 1.0,
            scale_y: 1.0,
            offset_x: off_x,
            offset_y: off_y,
            width,
            height,
            effect_id: def.effect_id,
            effect_params: def.effect_params.clone(),
        });
        Some(handle)
    }

    /// Visible sprites in draw order. Fusion draws layer 1 first and the
    /// highest layer last (the Layers toolbar says the foremost layer is
    /// above the others). Inside a layer the first created instance sits at
    /// the back, background objects draw before the actives, and BringToFront
    /// raises `z` so the sprite is drawn later. This is the order Anaconda's
    /// player uses (Layer.draw draws `backInstances` then `instances` in list
    /// order). The frame editor's `layer 0` is Fusion's "Layer 1".
    pub fn collect_sprites(&self, out: &mut [Sprite]) -> usize {
        // Precompute the sort key per visible instance once. Recomputing it
        // inside the comparator did a definition lookup per comparison.
        let mut order: Vec<(i16, u8, i32, usize)> = Vec::with_capacity(self.instances.len());
        for (i, inst) in self.instances.iter().enumerate() {
            if !inst.visible || inst.width <= 0 || inst.height <= 0 {
                continue;
            }
            let backdrop = self
                .object_def(inst.object_info)
                .map(|d| d.object_type <= 1)
                .unwrap_or(false);
            // Layer 0 is Fusion's "Layer 1" (back); higher numbers are in
            // front, so they draw later.
            order.push((inst.layer, !backdrop as u8, inst.z, i));
        }
        order.sort_unstable();
        let mut n = 0;
        for (_, _, _, i) in order {
            if n >= out.len() {
                break;
            }
            let inst = &self.instances[i];
            // Only quick backdrops, backdrops, actives and strings draw a
            // sprite. Counters and Text Blitter objects draw glyphs.
            let Some(def) = self.object_def(inst.object_info) else { continue };
            // Ink effect from the object header. Fusion's numbers (Anaconda
            // INK_EFFECTS): 1 semi-transparent, 9 add, 11 subtract.
            // The semi-transparent parameter runs 0 (opaque) to 128 (invisible).
            // Draw opacity is the inverse of Fusion's alpha coefficient.
            let mut alpha = 255 - inst.alpha.clamp(0, 255);
            let mut mode = 0u32;
            if def.ink_effect == 1 {
                let v = def.ink_blend.min(128) as i32;
                alpha = alpha * (128 - v) / 128;
            } else if def.ink_effect == 9 {
                mode = 1;
            } else if def.ink_effect == 11 {
                mode = 2;
            }
            if def.object_type == 7 {
                self.push_counter(inst, def, alpha, mode, out, &mut n);
                continue;
            }
            if def.object_type == 33 {
                self.push_text(inst, def, alpha, mode, out, &mut n);
                continue;
            }
            if !matches!(def.object_type, 0 | 1 | 2 | 3) {
                continue;
            }
            let fx = self.sprite_effect(def, inst);
            if n < out.len() {
                out[n] = Sprite {
                    image: inst.image,
                    alpha: alpha as u8,
                    _pad: 0,
                    x: inst.x - inst.offset_x - self.scroll_x,
                    y: inst.y - inst.offset_y - self.scroll_y,
                    width: inst.width,
                    height: inst.height,
                    mode,
                    u0: 0.0,
                    v0: 0.0,
                    u1: 1.0,
                    v1: 1.0,
                    tr: def.ink_rgb[0],
                    tg: def.ink_rgb[1],
                    tb: def.ink_rgb[2],
                    blend: def.ink_blend,
                    effect: fx.0,
                    p0: fx.1,
                    p1: fx.2,
                    p2: fx.3,
                    p3: fx.4,
                    key_image: fx.5,
                    _pad2: 0,
                };
                n += 1;
            }
        }
        n
    }

    /// Raw value of a shader parameter on this instance, by parameter name.
    pub fn effect_param(&self, inst: &ObjectInstance, name: &str) -> Option<u32> {
        let shader = self.game.shaders.get(inst.effect_id as usize)?;
        let index = shader
            .params
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))?;
        Some(inst.effect_params.get(index).copied().unwrap_or(0))
    }

    /// Prepare the renderer's effect fields for one instance.
    /// Returns `(kind, p0, p1, p2, p3, key_image)`.
    fn sprite_effect(&self, def: &ObjectDef, inst: &ObjectInstance) -> (u32, f32, f32, f32, f32, u16) {
        let name = self
            .game
            .shaders
            .get(inst.effect_id as usize)
            .map(|s| s.name.as_str())
            .unwrap_or("");
        if name.starts_with("SimpleMask") {
            // rgb = rgb + (fC - rgb) * fFade, with fC stored as R,G,B,A bytes.
            let color = self.effect_param(inst, "fC").unwrap_or(0xFFFF_FFFF);
            let fade = self.effect_param(inst, "fFade").map(f32::from_bits).unwrap_or(0.0);
            let r = (color & 0xFF) as f32 / 255.0;
            let g = ((color >> 8) & 0xFF) as f32 / 255.0;
            let b = ((color >> 16) & 0xFF) as f32 / 255.0;
            return (1, r, g, b, fade, 0);
        }
        if name.starts_with("PixelScrambleRev") {
            // key is an image handle; the renderer binds it as a second texture.
            let handle = self.effect_param(inst, "key").unwrap_or(0) as u16;
            let key_image = self.image_index(handle).unwrap_or(0) as u16;
            return (2, 0.0, 0.0, 0.0, 0.0, key_image);
        }
        if name.starts_with("FlipX") {
            return (3, 0.0, 0.0, 0.0, 0.0, 0);
        }
        let _ = def;
        (0, 0.0, 0.0, 0.0, 0.0, 0)
    }

    fn push_counter(
        &self,
        inst: &ObjectInstance,
        def: &ObjectDef,
        alpha: i32,
        mode: u32,
        out: &mut [Sprite],
        n: &mut usize,
    ) {
        let Some(counter) = &def.counter else { return };
        if counter.display_type != 1 || counter.images.len() < 10 {
            return;
        }
        let value = inst.counter.clamp(counter.minimum, counter.maximum);
        let mut text = alloc::format!("{}", value);
        let pad = (counter.flags & 0x0F) as usize;
        if counter.flags & 0x0800 != 0 && pad > 0 {
            let digits = text.trim_start_matches('-');
            if digits.len() < pad {
                let mut padded = String::new();
                if text.starts_with('-') {
                    padded.push('-');
                }
                for _ in digits.len()..pad {
                    padded.push('0');
                }
                padded.push_str(digits);
                text = padded;
            }
        }
        let glyphs: Vec<Sprite> = text
            .chars()
            .filter_map(|ch| {
                let index = match ch {
                    '0'..='9' => ch as usize - '0' as usize,
                    '-' => 10,
                    '+' => 11,
                    '.' => 12,
                    'e' | 'E' => 13,
                    _ => return None,
                };
                let handle = *counter.images.get(index)? as u16;
                let image = self.image_index(handle)? as u16;
                let img = self.game.images.get(image as usize)?;
                Some(Sprite {
                    image,
                    alpha: alpha as u8,
                    _pad: 0,
                    x: 0,
                    y: 0,
                    width: img.width as i32,
                    height: img.height as i32,
                    mode,
                    u0: 0.0,
                    v0: 0.0,
                    u1: 1.0,
                    v1: 1.0,
                    tr: def.ink_rgb[0],
                    tg: def.ink_rgb[1],
                    tb: def.ink_rgb[2],
                    blend: def.ink_blend,
                    effect: 0,
                    p0: 0.0,
                    p1: 0.0,
                    p2: 0.0,
                    p3: 0.0,
                    key_image: 0,
                    _pad2: 0,
                })
            })
            .collect();
        let total: i32 = glyphs.iter().map(|s| s.width).sum();
        let mut x = if counter.width > 0 {
            inst.x + (counter.width - total).max(0) - self.scroll_x
        } else {
            inst.x - self.scroll_x
        };
        for mut glyph in glyphs {
            if *n >= out.len() {
                break;
            }
            glyph.x = x - self.scroll_x;
            glyph.y = inst.y - self.scroll_y;
            out[*n] = glyph;
            *n += 1;
            x += out[*n - 1].width;
        }
    }

    fn push_text(
        &self,
        inst: &ObjectInstance,
        def: &ObjectDef,
        alpha: i32,
        mode: u32,
        out: &mut [Sprite],
        n: &mut usize,
    ) {
        let Some(text) = &def.text_blitter else { return };
        if inst.text.is_empty() {
            return;
        }
        let Some(atlas) = self.image_index(text.image) else { return };
        let Some(atlas_img) = self.game.images.get(atlas) else { return };
        let cw = text.char_width.max(1);
        let ch = text.char_height.max(1);
        let sheet_w = text.image_width.max(cw);
        let aw = atlas_img.width.max(1) as f32;
        let ah = atlas_img.height.max(1) as f32;
        let wrap = inst.word_wrap.unwrap_or(text.flags & 32 != 0);
        let mut x = 0;
        let mut y = 0;
        for raw in inst.text.chars() {
            if raw == '\r' {
                continue;
            }
            if raw == '\n' {
                x = 0;
                y += ch + text.y_spacing;
                continue;
            }
            if wrap && text.width > 0 && x + cw > text.width {
                x = 0;
                y += ch + text.y_spacing;
            }
            let code = (raw as u32 as u8).wrapping_sub(text.char_offset as u8);
            let Some(ci) = text.charmap.as_bytes().iter().position(|c| *c == code) else {
                x += cw + text.x_spacing;
                continue;
            };
            let ci = ci as i32;
            let sx = (ci * cw) % sheet_w + text.image_offset_x;
            let sy = ((ci * cw) / sheet_w) * ch + text.image_offset_y;
            if *n < out.len() && sx >= 0 && sy >= 0 {
                out[*n] = Sprite {
                    image: atlas as u16,
                    alpha: alpha as u8,
                    _pad: 0,
                    x: inst.x + x - self.scroll_x,
                    y: inst.y + y - self.scroll_y,
                    width: cw,
                    height: ch,
                    mode,
                    u0: sx as f32 / aw,
                    v0: sy as f32 / ah,
                    u1: (sx + cw) as f32 / aw,
                    v1: (sy + ch) as f32 / ah,
                    tr: inst.text_color[0],
                    tg: inst.text_color[1],
                    tb: inst.text_color[2],
                    blend: def.ink_blend,
                    effect: 0,
                    p0: 0.0,
                    p1: 0.0,
                    p2: 0.0,
                    p3: 0.0,
                    key_image: 0,
                    _pad2: 0,
                };
                *n += 1;
            }
            x += cw + text.x_spacing;
        }
    }

    fn advance_animations(&mut self) {
        let defs = &self.def_by_handle;
        let mut changed: Vec<u16> = Vec::new();
        for inst in &mut self.instances {
            let Some(def) = defs.get(inst.object_info as usize).copied().flatten() else {
                continue;
            };
            let Some(anim) = def.animations.iter().find(|a| a.index == inst.animation) else {
                continue;
            };
            let Some(dir) = anim.directions.get(inst.direction as usize) else { continue };
            if inst.anim_stopped || inst.force_frame || inst.anim_done {
                continue;
            }
            let count = dir.frames.len() as u16;
            // Fusion's animation speed is a share of the game loop: 100 takes
            // one animation frame every loop, 50 every second loop. Anaconda's
            // Active::update adds the speed to a counter and takes a frame for
            // each full 100 (`while (counter > 100)`).
            let speed = dir.max_speed.max(0) as i32;
            if count == 0 || speed <= 0 {
                continue;
            }
            let back_to = (dir.back_to.max(0) as u16).min(count - 1);
            inst.anim_counter += speed;
            let mut moved = false;
            while inst.anim_counter > 100 {
                inst.anim_counter -= 100;
                moved = true;
                if inst.frame + 1 < count {
                    inst.frame += 1;
                } else if dir.repeat <= 0 {
                    // repeat 0 loops forever and wraps to the back-to frame.
                    inst.frame = back_to;
                } else {
                    if inst.loops_left > 0 {
                        inst.loops_left -= 1;
                    }
                    if inst.loops_left > 0 {
                        inst.frame = back_to;
                    } else {
                        // Finite animation ended: report once and hold the last
                        // frame. It is not a stopped animation (2/15 vs 2/16).
                        inst.anim_done = true;
                        inst.anim_finished = true;
                        inst.finished_anim = inst.animation;
                        break;
                    }
                }
            }
            if moved {
                changed.push(inst.handle);
            }
        }
        // Refresh hot spots and sizes only where the animation moved.
        for h in changed {
            self.sync_image(h);
        }
    }

    /// Ini object: read a key from the current group. Missing keys return
    /// None, so the caller can apply the game's default (usually 0).
    pub fn ini_get(&self, key: &str) -> Option<&str> {
        self.ini_values
            .iter()
            .rev()
            .find(|(g, k, _)| {
                g.eq_ignore_ascii_case(&self.ini_group) && k.eq_ignore_ascii_case(key)
            })
            .map(|(_, _, v)| v.as_str())
    }

    pub fn ini_number(&self, key: &str) -> f64 {
        self.ini_get(key)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    }

    pub fn ini_set(&mut self, key: &str, value: &str) {
        let group = self.ini_group.clone();
        self.ini_set_in(&group, key, value);
    }

    pub fn ini_set_in(&mut self, group: &str, key: &str, value: &str) {
        self.ini_dirty = true;
        if let Some(e) = self.ini_values.iter_mut().find(|(g, k, _)| {
            g.eq_ignore_ascii_case(group) && k.eq_ignore_ascii_case(key)
        }) {
            e.2.clear();
            e.2.push_str(value);
            return;
        }
        self.ini_values
            .push((group.into(), key.into(), value.into()));
    }

    /// Serialize the Ini object state as a Windows-style INI file. Groups keep
    /// the order they first appeared in; keys keep their insertion order.
    pub fn ini_text(&self) -> String {
        let mut out = String::new();
        let mut groups: Vec<&str> = Vec::new();
        for (g, _, _) in &self.ini_values {
            if !groups.iter().any(|x| x.eq_ignore_ascii_case(g)) {
                groups.push(g.as_str());
            }
        }
        for group in groups {
            out.push('[');
            out.push_str(group);
            out.push_str("]\r\n");
            for (g, k, v) in &self.ini_values {
                if g.eq_ignore_ascii_case(group) {
                    out.push_str(k);
                    out.push('=');
                    out.push_str(v);
                    out.push_str("\r\n");
                }
            }
        }
        out
    }

    /// Load an INI-style file into the Ini object state. Blank lines and lines
    /// that start with `;` or `#` are ignored. Does not mark the state dirty.
    pub fn ini_load(&mut self, text: &str) {
        let mut group = String::new();
        for raw in text.split('\n') {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.len() >= 2 && trimmed.starts_with('[') && trimmed.ends_with(']') {
                group = String::from(trimmed[1..trimmed.len() - 1].trim());
                continue;
            }
            if let Some(eq) = trimmed.find('=') {
                let key = trimmed[..eq].trim();
                let value = &trimmed[eq + 1..];
                let value = value.strip_prefix(' ').unwrap_or(value);
                if !key.is_empty() {
                    self.ini_set_in(&group, key, value);
                }
            }
        }
        self.ini_dirty = false;
    }

    pub fn object_def(&self, object_info: u16) -> Option<&'a ObjectDef> {
        self.def_by_handle
            .get(object_info as usize)
            .copied()
            .flatten()
    }

    pub fn instance(&self, handle: u16) -> Option<&ObjectInstance> {
        self.instances.iter().find(|i| i.handle == handle)
    }

    pub fn instance_mut(&mut self, handle: u16) -> Option<&mut ObjectInstance> {
        self.instances.iter_mut().find(|i| i.handle == handle)
    }

    /// Topmost visible instance of `object_info` under the virtual cursor.
    pub fn hovered(&self, object_info: u16) -> Option<u16> {
        let mut best: Option<(i16, u16)> = None;
        for inst in &self.instances {
            if inst.object_info != object_info || !inst.visible {
                continue;
            }
            let left = (inst.x - inst.offset_x - self.scroll_x) as f32;
            let top = (inst.y - inst.offset_y - self.scroll_y) as f32;
            let mx = self.mouse_x + self.scroll_x as f32;
            let my = self.mouse_y + self.scroll_y as f32;
            if mx < left
                || mx >= left + inst.width as f32
                || my < top
                || my >= top + inst.height as f32
            {
                continue;
            }
            let key = (inst.layer, inst.handle);
            if best.map(|b| key > b).unwrap_or(true) {
                best = Some(key);
            }
        }
        best.map(|b| b.1)
    }

    pub fn instances_of(&self, object_info: u16) -> Vec<u16> {
        if object_info & 0x8000 != 0 {
            // Bit 15 marks a qualifier reference: match every object that
            // has that qualifier id in one of its eight qualifier slots.
            let qualifier = object_info & 0x7fff;
            return self
                .instances
                .iter()
                .filter(|i| {
                    self.object_def(i.object_info)
                        .map(|d| d.qualifiers.contains(&qualifier))
                        .unwrap_or(false)
                })
                .map(|i| i.handle)
                .collect();
        }
        self.instances
            .iter()
            .filter(|i| i.object_info == object_info)
            .map(|i| i.handle)
            .collect()
    }

    pub fn destroy(&mut self, handle: u16) {
        self.instances.retain(|i| i.handle != handle);
    }

    pub fn key_pressed(&self, code: usize) -> bool {
        self.keys_pressed.get(code).copied().unwrap_or(false)
    }

    pub fn key_down(&self, code: usize) -> bool {
        self.keys_down.get(code).copied().unwrap_or(false)
    }

    /// One-shot named timer: created by "fire event after", true when due.
    ///
    /// The timer is not cleared here. Fusion queues the timer event for the
    /// whole pass, so every event that checks the same name sees it in the
    /// same tick; `clear_due_timers` removes it when the pass ends.
    pub fn timer_due(&mut self, name: &str) -> bool {
        let now = self.time_ms;
        if !self.timers.iter().any(|(n, due)| n == name && *due <= now) {
            return false;
        }
        if !self.timer_hit.iter().any(|n| n == name) {
            self.timer_hit.push(String::from(name));
        }
        true
    }

    /// Remove the timers that fired during the pass that just ended. Only the
    /// timers an event actually checked are removed, so a timer added late in
    /// a pass still fires for the events after it and on the next pass.
    pub fn clear_due_timers(&mut self) {
        if self.timer_hit.is_empty() {
            return;
        }
        let hits = core::mem::take(&mut self.timer_hit);
        self.timers.retain(|(n, _)| !hits.iter().any(|h| h == n));
    }

    pub fn add_timer(&mut self, name: String, delay_ms: f64) {
        if name.is_empty() {
            return;
        }
        let due = self.time_ms + delay_ms.max(0.0);
        if let Some(t) = self.timers.iter_mut().find(|(n, _)| *n == name) {
            t.1 = due;
        } else {
            self.timers.push((name, due));
        }
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Sound handle and length for a sample the events name by string.
    pub fn sound_info(&self, handle: u32, name: &str) -> Option<(u32, f64)> {
        if handle > 0 {
            if let Some(s) = self.game.sounds.iter().find(|s| s.handle == handle) {
                return Some((s.handle, s.duration_ms));
            }
        }
        let lower = name.to_lowercase();
        self.game
            .sounds
            .iter()
            .find(|s| s.name.to_lowercase() == lower)
            .map(|s| (s.handle, s.duration_ms))
    }

    /// Start a sample. `loops` is the repeat count from the game data: 0 plays
    /// it once, a positive number repeats it, a negative number loops forever.
    /// A new play of the same sample replaces the old one.
    pub fn play_sound(&mut self, handle: u32, name: &str, loops: i32) -> bool {
        self.play_channel_sound(handle, name, loops, 0)
    }

    /// Start a sample on a numbered channel (`-2/11` PlayChannelSample and
    /// `-2/12` PlayLoopingChannelSample). A channel number replaces what that
    /// channel played before, as Fusion's channel samples do.
    pub fn play_channel_sound(
        &mut self,
        handle: u32,
        name: &str,
        loops: i32,
        slot: i32,
    ) -> bool {
        self.sound_plays.push((handle, String::from(name)));
        let Some((handle, duration_ms)) = self.sound_info(handle, name) else {
            return false;
        };
        if duration_ms <= 0.0 {
            return false;
        }
        if slot > 0 {
            self.channels.retain(|c| c.slot != slot);
        } else {
            self.stop_sound(handle, name);
        }
        let channel = SoundChannel {
            handle,
            name: self
                .game
                .sounds
                .iter()
                .find(|s| s.handle == handle)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| String::from(name)),
            slot,
            duration_ms,
            end_ms: self.time_ms + duration_ms,
            position_ms: 0.0,
            loops_left: loops,
            volume: 100,
            pan: 0,
            frequency: 0,
        };
        self.channels.push(channel);
        true
    }

    pub fn stop_sound(&mut self, handle: u32, name: &str) {
        let lower = name.to_lowercase();
        self.channels.retain(|c| {
            if handle > 0 {
                c.handle != handle
            } else if !lower.is_empty() {
                c.name.to_lowercase() != lower
            } else {
                false
            }
        });
    }

    pub fn stop_all_sounds(&mut self) {
        self.channels.clear();
    }

    /// Stop one numbered channel (`-2/15` StopChannel).
    pub fn stop_channel(&mut self, slot: i32) {
        if slot <= 0 {
            return;
        }
        self.channels.retain(|c| c.slot != slot);
    }

    /// `-2/-8` ChannelNotPlaying: true when nothing plays on that channel.
    pub fn channel_playing(&self, slot: i32) -> bool {
        slot > 0 && self.channels.iter().any(|c| c.slot == slot)
    }

    /// `-2/17` SetChannelVolume: 0-100.
    pub fn set_channel_volume(&mut self, slot: i32, volume: i32) {
        if slot <= 0 {
            return;
        }
        for c in self.channels.iter_mut().filter(|c| c.slot == slot) {
            c.volume = volume.clamp(0, 100);
        }
    }

    /// `-2/18` SetChannelPan: -100 left, 0 centre, 100 right.
    pub fn set_channel_pan(&mut self, slot: i32, pan: i32) {
        if slot <= 0 {
            return;
        }
        for c in self.channels.iter_mut().filter(|c| c.slot == slot) {
            c.pan = pan.clamp(-100, 100);
        }
    }

    /// `-2/32` SetChannelFrequency: playback rate in Hz, 0 = the sample rate.
    pub fn set_channel_frequency(&mut self, slot: i32, hz: i32) {
        if slot <= 0 {
            return;
        }
        for c in self.channels.iter_mut().filter(|c| c.slot == slot) {
            c.frequency = hz.max(0);
        }
    }

    /// `-2/21` SetSampleVolume: every play of that sample, 0-100.
    pub fn set_sample_volume(&mut self, handle: u32, name: &str, volume: i32) {
        for c in self.channels.iter_mut() {
            if channel_matches(c, handle, name) {
                c.volume = volume.clamp(0, 100);
            }
        }
    }

    /// `-2/23` SetSamplePan: every play of that sample.
    pub fn set_sample_pan(&mut self, handle: u32, name: &str, pan: i32) {
        for c in self.channels.iter_mut() {
            if channel_matches(c, handle, name) {
                c.pan = pan.clamp(-100, 100);
            }
        }
    }

    /// `-2/33` SetSampleFrequency: playback rate in Hz.
    pub fn set_sample_frequency(&mut self, handle: u32, name: &str, hz: i32) {
        for c in self.channels.iter_mut() {
            if channel_matches(c, handle, name) {
                c.frequency = hz.max(0);
            }
        }
    }

    /// `-2/19` SetSamplePosition: move the play head inside the sample.
    pub fn set_sample_position(&mut self, handle: u32, name: &str, ms: f64) {
        let now = self.time_ms;
        for c in self.channels.iter_mut() {
            if channel_matches(c, handle, name) {
                let position = ms.clamp(0.0, c.duration_ms);
                c.position_ms = position;
                c.end_ms = now + (c.duration_ms - position);
            }
        }
    }

    /// "A sample is playing": matches the named sample, or any sample when
    /// the events give no sample.
    pub fn sound_playing(&self, handle: u32, name: &str) -> bool {
        if handle == 0 && name.is_empty() {
            return !self.channels.is_empty();
        }
        let lower = name.to_lowercase();
        self.channels.iter().any(|c| {
            if handle > 0 {
                c.handle == handle
            } else {
                c.name.to_lowercase() == lower
            }
        })
    }

    /// Advance the sample clock: end samples, start their next loop, drop the
    /// finished ones. Runs before the events, so a sample that ends this tick
    /// is already stopped when they test it.
    pub fn update_sounds(&mut self) {
        let now = self.time_ms;
        let mut i = 0;
        while i < self.channels.len() {
            if now < self.channels[i].end_ms {
                i += 1;
                continue;
            }
            let channel = &mut self.channels[i];
            if channel.loops_left == 0 {
                self.channels.remove(i);
                continue;
            }
            if channel.loops_left > 0 {
                channel.loops_left -= 1;
            }
            channel.position_ms = 0.0;
            channel.end_ms = now + channel.duration_ms;
            i += 1;
        }
    }

    /// True on the single tick when the frame timer reaches `ms`. Every event
    /// that checks the same threshold in that tick sees it.
    /// Current value of Fusion's timer object.
    pub fn timer_value(&self) -> f64 {
        self.frame_time_ms - self.timer_base_ms
    }

    /// "Set timer": the timer object reads `value` from now on. A reset makes
    /// the same timer threshold able to cross again (the fan game resets the
    /// timer between dialogue stages and checks "timer > 3000" each time).
    pub fn set_timer(&mut self, value: f64) {
        self.timer_base_ms = self.frame_time_ms - value;
        self.timer_fired.clear();
        self.timer_every.clear();
    }

    pub fn timer_crossed(&mut self, num: i16, ms: f64) -> bool {
        let tick = self.ticks;
        if self
            .timer_fired
            .iter()
            .any(|(n, t, tick0)| *n == num && *t == ms && *tick0 == tick)
        {
            return true;
        }
        if self.timer_fired.iter().any(|(n, t, _)| *n == num && *t == ms) {
            return false;
        }
        if self.timer_value() >= ms {
            self.timer_fired.push((num, ms, tick));
            true
        } else {
            false
        }
    }

    /// True every `ms` milliseconds of frame time.
    pub fn timer_every_due(&mut self, ms: f64) -> bool {
        if ms <= 0.0 {
            return false;
        }
        let now = self.timer_value();
        let due = match self.timer_every.iter().find(|(n, _)| *n == ms) {
            Some(e) => e.1,
            None => {
                self.timer_every.push((ms, ms));
                ms
            }
        };
        if now < due {
            return false;
        }
        let mut next = due;
        while next <= now {
            next += ms;
        }
        if let Some(e) = self.timer_every.iter_mut().find(|(n, _)| *n == ms) {
            e.1 = next;
        }
        true
    }

    pub fn group_is_active(&self, id: u16) -> bool {
        self.group_active.get(&id).copied().unwrap_or(true)
    }

    pub fn set_group_active(&mut self, id: u16, on: bool) {
        self.group_active.insert(id, on);
    }
}

fn bump(map: &mut BTreeMap<u16, usize>, object_info: u16, index: i32) {
    if index < 0 {
        return;
    }
    let entry = map.entry(object_info).or_insert(0);
    let needed = index as usize + 1;
    if needed > *entry {
        *entry = needed;
    }
}

fn scan_param(param: &Param, values: &mut BTreeMap<u16, usize>, strings: &mut BTreeMap<u16, usize>) {
    let Some(expr) = &param.expr else { return };
    for item in &expr.items {
        if item.object_type < 0 {
            continue;
        }
        let Some(index) = item.index else { continue };
        let handle = item
            .handle
            .map(|h| h as u16)
            .unwrap_or(item.object_type as u16);
        match item.num {
            16 => bump(values, handle, index as i32),
            19 => bump(strings, handle, index as i32),
            _ => {}
        }
    }
}

/// Find how many alterable values and strings each object handle uses.
fn scan_alterable_counts(game: &Game) -> (BTreeMap<u16, usize>, BTreeMap<u16, usize>) {
    let mut values = BTreeMap::new();
    let mut strings = BTreeMap::new();
    for frame in &game.frames {
        for group in &frame.events {
            for cond in &group.conditions {
                if cond.object_type == 2 && (cond.num == -42 || cond.num == -27) {
                    if let Some(index) = cond.params.first().and_then(|p| p.ints.first()).copied() {
                        bump(&mut values, cond.object_info, index);
                    }
                }
                for p in &cond.params {
                    scan_param(p, &mut values, &mut strings);
                }
            }
            for action in &group.actions {
                if action.object_type == 2 {
                    let slot = match action.num {
                        31 | 32 | 33 => Some(&mut values),
                        49 => Some(&mut strings),
                        _ => None,
                    };
                    if let Some(map) = slot {
                        if let Some(index) = action.params.first().and_then(|p| p.ints.first()).copied() {
                            bump(map, action.object_info, index);
                        }
                    }
                }
                for p in &action.params {
                    scan_param(p, &mut values, &mut strings);
                }
            }
        }
    }
    (values, strings)
}
