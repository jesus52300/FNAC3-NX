//! The running game: objects, input, timers and the main loop.
//!
//! One [`Runtime::tick`] is one loop of the original runtime, in its order:
//!
//! 1. every object animates and moves; collisions and finished animations
//!    run their events at once;
//! 2. start-of-frame, timer and named timer events;
//! 3. all other events, from top to bottom;
//! 4. mouse clicks and key presses;
//! 5. the view scrolls and destroyed objects disappear.
//!
//! The events themselves are in [`crate::event`], object movement in
//! [`crate::movement`], hit tests in [`crate::collide`] and the sprite list
//! in [`crate::draw`].

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use crate::animation::Animation;
use crate::collide::Obstacles;
use crate::event::{Program, Scope};
use crate::ini::Ini;
use crate::model::{Frame, Game, GlobalValueKind, ObjectDef};
use crate::movement::{Movement, Platformer};
use crate::sound::Sounds;
use crate::value::Number;

/// Fusion object types.
pub const BACKDROP: i16 = 1;
pub const ACTIVE: i16 = 2;
pub const COUNTER: i16 = 7;
pub const TEXT: i16 = 33;
pub const PLATFORM: i16 = 35;

/// `ObjectDef::object_flags`: the object does not follow the scrolling.
const FIXED_TO_WINDOW: u16 = 0x0800;
/// `ObjectDef::oc_flags2`: the object is visible when it is created.
const VISIBLE_AT_START: u16 = 0x0008;

/// Two presses of a mouse button within this time are a double-click.
const DOUBLE_CLICK_MS: f64 = 500.0;
const DOUBLE_CLICK_DISTANCE: f32 = 8.0;

const NO_IMAGE: u16 = u16::MAX;

/// One object of the running frame.
#[derive(Debug, Clone)]
pub struct Object<'a> {
    pub def: &'a ObjectDef,
    /// Hot spot position in frame coordinates.
    pub x: i32,
    pub y: i32,
    pub layer: usize,
    pub visible: bool,
    /// Destroyed in this loop. The running event can still read it.
    pub destroyed: bool,
    pub values: Vec<Number>,
    pub strings: Vec<String>,
    pub flags: u32,
    /// Value of a Counter object.
    pub counter: Number,
    pub text: Text,
    /// Fusion's alpha coefficient: 0 is opaque, 255 is invisible.
    pub alpha: i32,
    /// Shader bank index of the object's effect.
    pub effect: Option<u16>,
    /// Raw 32-bit parameters of that shader.
    pub effect_params: Vec<u32>,
    /// Colour to replace and the new one, as `Sprite` effects use them.
    pub replaced_color: Option<(u32, u32)>,
    /// 0-31, counter-clockwise from the right.
    pub direction: usize,
    pub animation: Animation,
    /// Image bank index of the current picture.
    pub image: Option<u16>,
    pub scale_x: f32,
    pub scale_y: f32,
    /// Counter-clockwise, in degrees.
    pub angle: f32,
    pub movement: Movement,
    /// State of a Platform Movement object.
    pub platform: Option<Box<Platformer>>,
    /// Moved or changed its picture since its last collision test.
    pub changed: bool,
    /// Collision events that ran: `(event block and other object, loop)`.
    pub(crate) contacts: Vec<(u64, u32)>,
    /// Different for every object of the frame.
    pub(crate) id: u32,
}

/// State of a Text Blitter object.
#[derive(Debug, Clone, Default)]
pub struct Text {
    pub text: String,
    pub color: [u8; 3],
    pub wrap: bool,
    /// 0 none, 2 sine wave.
    pub animation: u8,
    pub speed: i32,
    /// Sine wave: 1 = wave length divisor, 2 = height in pixels.
    pub params: Vec<i32>,
}

impl Object<'_> {
    pub fn value(&self, index: i32) -> Number {
        self.values.get(index as usize).copied().unwrap_or_default()
    }

    pub fn set_value(&mut self, index: i32, value: Number) {
        // Fusion objects have 26 alterable values, more in later builds.
        let index = index as usize;
        if index < 256 {
            if index >= self.values.len() {
                self.values.resize(index + 1, Number::default());
            }
            self.values[index] = value;
        }
    }

    pub fn string(&self, index: i32) -> &str {
        self.strings.get(index as usize).map_or("", |s| s.as_str())
    }

    pub fn set_string(&mut self, index: i32, value: String) {
        let index = index as usize;
        if index < 256 {
            if index >= self.strings.len() {
                self.strings.resize(index + 1, String::new());
            }
            self.strings[index] = value;
        }
    }

    pub fn flag(&self, index: i32) -> bool {
        self.flags >> (index & 31) & 1 != 0
    }

    pub fn set_flag(&mut self, index: i32, on: bool) {
        let bit = 1 << (index & 31);
        self.flags = if on { self.flags | bit } else { self.flags & !bit };
    }

    pub fn set_counter(&mut self, value: Number) {
        self.counter = match &self.def.counter {
            Some(c) if value.float() < f64::from(c.minimum) => Number::Int(c.minimum),
            Some(c) if value.float() > f64::from(c.maximum) => Number::Int(c.maximum),
            _ => value,
        };
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        self.changed |= (x, y) != (self.x, self.y);
        (self.x, self.y) = (x, y);
    }
}

/// A backdrop object. Events cannot change it.
#[derive(Debug, Clone)]
pub struct Backdrop<'a> {
    pub def: &'a ObjectDef,
    pub image: Option<u16>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// One layer with its drawing order, back to front.
#[derive(Debug, Clone, Default)]
pub struct Layer<'a> {
    pub visible: bool,
    /// Share of the view's scrolling that the layer follows.
    pub x_coeff: f32,
    pub y_coeff: f32,
    /// Blend mode of the layer as a whole, see `draw`.
    pub ink: u32,
    pub backdrops: Vec<Backdrop<'a>>,
    pub objects: Vec<u16>,
}

/// Keyboard and mouse. The frontend writes `keys`, `mouse_x` and `mouse_y`
/// before every tick and calls [`Input::press`] for a mouse button.
pub struct Input {
    /// Held keys by Windows virtual key code.
    pub keys: [bool; 256],
    old_keys: [bool; 256],
    /// In window pixels.
    pub mouse_x: f32,
    pub mouse_y: f32,
    /// Left button presses since the last tick: true for a double-click.
    presses: Vec<bool>,
    /// Time and place of the last press.
    last_press: Option<(f64, f32, f32)>,
    time_ms: f64,
}

impl Input {
    /// The left mouse button went down.
    pub fn press(&mut self) {
        let (x, y) = (self.mouse_x, self.mouse_y);
        let double = self.last_press.is_some_and(|(time, x0, y0)| {
            self.time_ms - time <= DOUBLE_CLICK_MS
                && (x - x0).abs() <= DOUBLE_CLICK_DISTANCE
                && (y - y0).abs() <= DOUBLE_CLICK_DISTANCE
        });
        // A third press starts a new double-click.
        self.last_press = if double { None } else { Some((self.time_ms, x, y)) };
        self.presses.push(double);
    }

    /// True when the button was pressed since the last tick. Windows sends
    /// the second press of a double-click as a click of its own kind; here it
    /// counts as both, because a stick or a finger is less exact.
    pub fn clicked(&self, double: bool) -> bool {
        self.presses.iter().any(|d| *d || !double)
    }

    pub(crate) fn any_key_pressed(&self) -> bool {
        self.keys.iter().zip(&self.old_keys).any(|(now, old)| *now && !*old)
    }
}

/// Where the game goes after the current loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    Frame(usize),
    /// Restart the application: frame 0 with fresh global values.
    Restart,
}

pub struct Runtime<'a> {
    pub game: &'a Game,
    pub frame_index: usize,
    pub quit: bool,
    pub jump: Option<Jump>,
    pub globals: Vec<Number>,
    pub ini: Ini,
    pub sounds: Sounds,
    pub input: Input,
    /// The game shows the mouse pointer.
    pub cursor: bool,
    /// Top-left corner of the window in frame coordinates.
    pub scroll_x: i32,
    pub scroll_y: i32,
    /// R, G, B, 0.
    pub background: [u8; 4],
    /// Raw 32-bit parameters of the frame's shader.
    pub frame_effect_params: Vec<u32>,
    /// All objects by slot number. Fusion updates them in this order.
    pub objects: Vec<Option<Object<'a>>>,
    /// Slots of each object's instances by object number, oldest first.
    pub live: Vec<Vec<u16>>,
    pub layers: Vec<Layer<'a>>,
    /// Loops since the frame started, 1 in the first one.
    pub loop_count: u32,
    /// Conditions tested and events run, for the speed report.
    pub conditions: u64,
    pub events: u64,

    pub(crate) program: Program<'a>,
    pub(crate) scopes: Vec<Scope>,
    pub(crate) obstacles: Obstacles,
    /// The Timer object of the frame, in milliseconds.
    pub(crate) timer_ms: f64,
    /// Length of one loop in milliseconds.
    pub(crate) loop_ms: f64,
    /// Named timers and when they are due.
    pub(crate) timers: Vec<(String, f64)>,
    /// New view centre for the end of the loop.
    pub(crate) center: (Option<i32>, Option<i32>),
    /// Set by StopLoop.
    pub(crate) stop_loop: bool,
    /// An event stopped or bounced the object that moves now.
    pub(crate) stopped: bool,
    /// Milliseconds left of the frame's fade-in.
    fade_ms: f64,
    /// Game loops of the whole run, to animate text.
    pub(crate) time: u32,
    next_id: u32,
    random: Cell<u32>,
    pub(crate) missing: RefCell<Vec<(&'static str, i16, i16)>>,
    defs: Vec<Option<&'a ObjectDef>>,
    image_by_handle: Vec<u16>,
}

impl<'a> Runtime<'a> {
    /// `seed` starts the random numbers. The same seed and the same input
    /// give the same game.
    pub fn new(game: &'a Game, seed: u32) -> Self {
        let mut image_by_handle = Vec::new();
        for (index, image) in game.images.iter().enumerate() {
            let handle = image.handle as usize;
            if handle >= image_by_handle.len() {
                image_by_handle.resize(handle + 1, NO_IMAGE);
            }
            image_by_handle[handle] = index as u16;
        }
        let mut defs = Vec::new();
        for def in &game.objects {
            let handle = def.handle as usize;
            if handle >= defs.len() {
                defs.resize(handle + 1, None);
            }
            defs[handle] = Some(def);
        }
        let mut runtime = Runtime {
            game,
            frame_index: 0,
            quit: false,
            jump: None,
            globals: Vec::new(),
            ini: Ini::default(),
            sounds: Sounds::default(),
            input: Input {
                keys: [false; 256],
                old_keys: [false; 256],
                mouse_x: game.meta.window_width as f32 / 2.0,
                mouse_y: game.meta.window_height as f32 / 2.0,
                presses: Vec::new(),
                last_press: None,
                time_ms: 0.0,
            },
            cursor: true,
            scroll_x: 0,
            scroll_y: 0,
            background: [0; 4],
            frame_effect_params: Vec::new(),
            objects: Vec::new(),
            live: alloc::vec![Vec::new(); defs.len()],
            layers: Vec::new(),
            loop_count: 0,
            conditions: 0,
            events: 0,
            program: Program::default(),
            scopes: Vec::new(),
            obstacles: Obstacles::default(),
            timer_ms: 0.0,
            loop_ms: 1000.0 / f64::from(game.meta.frame_rate.max(1)),
            timers: Vec::new(),
            center: (None, None),
            stop_loop: false,
            stopped: false,
            fade_ms: 0.0,
            time: 0,
            next_id: 0,
            random: Cell::new(seed),
            missing: RefCell::new(Vec::new()),
            defs,
            image_by_handle,
        };
        runtime.reset_globals();
        runtime
    }

    fn reset_globals(&mut self) {
        self.globals = self
            .game
            .global_values
            .iter()
            .map(|g| match g.value {
                GlobalValueKind::Int(v) => Number::Int(v),
                GlobalValueKind::Float(v) => Number::Float(f64::from(v)),
            })
            .collect();
    }

    pub fn frame(&self) -> &'a Frame {
        &self.game.frames[self.frame_index]
    }

    pub fn object_def(&self, handle: u16) -> Option<&'a ObjectDef> {
        self.defs.get(handle as usize).copied().flatten()
    }

    pub fn object(&self, slot: u16) -> Option<&Object<'a>> {
        self.objects.get(slot as usize)?.as_ref()
    }

    pub fn object_mut(&mut self, slot: u16) -> Option<&mut Object<'a>> {
        self.objects.get_mut(slot as usize)?.as_mut()
    }

    /// Image bank index of an image handle from the game data.
    pub fn image_index(&self, handle: u16) -> Option<u16> {
        self.image_by_handle.get(handle as usize).copied().filter(|i| *i != NO_IMAGE)
    }

    /// `Random(limit)`: 0 to `limit - 1`.
    pub fn random(&self, limit: i32) -> i32 {
        let state = self.random.get().wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.random.set(state);
        ((u64::from(state) * limit.max(0) as u64) >> 32) as i32
    }

    /// Note an opcode this build does not know, for the report.
    pub(crate) fn note_missing(&self, kind: &'static str, object_type: i16, num: i16) {
        let entry = (kind, object_type, num);
        let mut missing = self.missing.borrow_mut();
        if !missing.contains(&entry) {
            missing.push(entry);
        }
    }

    pub fn missing_report(&self) -> String {
        let mut out = String::new();
        for (kind, object_type, num) in self.missing.borrow().iter() {
            out += &alloc::format!("missing {}: {}/{}\n", kind, object_type, num);
        }
        if out.is_empty() {
            out += "missing opcodes: none reached\n";
        }
        out
    }

    /// Start a frame and run its first loop.
    pub fn enter_frame(&mut self, index: usize) {
        self.frame_index = index.min(self.game.frames.len().saturating_sub(1));
        let frame = self.frame();
        // Application option "samples keep playing when the frame changes".
        if self.game.meta.new_flags & 1 == 0 {
            self.sounds.stop_all();
        }
        self.jump = None;
        self.objects.clear();
        self.live.iter_mut().for_each(|l| l.clear());
        self.timers.clear();
        self.timer_ms = 0.0;
        self.loop_count = 0;
        self.center = (None, None);
        (self.scroll_x, self.scroll_y) = (0, 0);
        self.background = frame.background.to_le_bytes();
        self.frame_effect_params =
            frame.frame_effect.as_ref().map(|e| e.params.clone()).unwrap_or_default();
        self.layers = frame
            .layers
            .iter()
            .map(|l| Layer {
                visible: l.flags & 0x10 != 0,
                x_coeff: if l.flags & 1 != 0 { l.x_coeff } else { 1.0 },
                y_coeff: if l.flags & 2 != 0 { l.y_coeff } else { 1.0 },
                ink: crate::draw::blend(l.ink_effect),
                ..Default::default()
            })
            .collect();
        if self.layers.is_empty() {
            self.layers.push(Layer { visible: true, x_coeff: 1.0, y_coeff: 1.0, ..Default::default() });
        }
        self.program = Program::new(self.game, frame);
        for instance in &frame.instances {
            let Some(def) = self.object_def(instance.object_info) else { continue };
            let layer = (instance.layer.max(0) as usize).min(self.layers.len() - 1);
            if let Some(backdrop) = &def.backdrop {
                let image = self.image_index(backdrop.image as u16);
                self.layers[layer].backdrops.push(Backdrop {
                    def,
                    image,
                    x: instance.x,
                    y: instance.y,
                    width: backdrop.width,
                    height: backdrop.height,
                });
            } else if !def.do_not_create_at_start && instance.parent_type == 0 {
                // An instance with a parent only stores the settings of a
                // "create object" action.
                self.create(instance.object_info, instance.x, instance.y, layer, None);
            }
        }
        self.prepare_obstacles();
        self.run_loop(0.0);
        self.fade_ms = frame.fade_in.as_ref().map_or(0.0, |f| f64::from(f.duration_ms));
    }

    /// Run one loop of the game, or continue the fade-in of a new frame.
    pub fn tick(&mut self) {
        self.time = self.time.wrapping_add(1);
        self.sounds.update(self.loop_ms);
        match self.jump.take() {
            Some(Jump::Frame(index)) => return self.enter_frame(index),
            Some(Jump::Restart) => {
                self.sounds.stop_all();
                self.reset_globals();
                return self.enter_frame(0);
            }
            None => {}
        }
        if self.fade_ms > 0.0 {
            self.fade_ms -= self.loop_ms;
            return;
        }
        self.timer_ms += self.loop_ms;
        self.run_loop(self.loop_ms);
    }

    /// How much of the fade-in is left, 1 to 0.
    pub fn fade(&self) -> f32 {
        match &self.frame().fade_in {
            Some(f) if f.duration_ms > 0 => {
                (self.fade_ms.max(0.0) / f64::from(f.duration_ms)) as f32
            }
            _ => 0.0,
        }
    }

    fn run_loop(&mut self, elapsed: f64) {
        self.loop_count += 1;
        self.input.time_ms += elapsed;
        for slot in 0..self.objects.len() as u16 {
            self.update_object(slot);
        }
        self.run_timer_events();
        self.run_events();
        self.run_input_events(self.input.any_key_pressed());
        self.input.old_keys = self.input.keys;
        self.input.presses.clear();
        self.apply_scroll();
        for slot in &mut self.objects {
            if slot.as_ref().is_some_and(|o| o.destroyed) {
                *slot = None;
            }
        }
    }

    /// Create an object, on top of its layer. Returns its slot.
    pub fn create(
        &mut self,
        info: u16,
        x: i32,
        y: i32,
        layer: usize,
        direction: Option<usize>,
    ) -> Option<u16> {
        let def = self.object_def(info).filter(|d| d.object_type != BACKDROP)?;
        let layer = layer.min(self.layers.len() - 1);
        let slot = match self.objects.iter().position(|o| o.is_none()) {
            Some(free) => free,
            None => {
                self.objects.push(None);
                self.objects.len() - 1
            }
        };
        let slot = u16::try_from(slot).ok()?;
        let movement = def.movements.first();
        let start = movement.map_or(1, |m| m.direction_at_start as u32);
        let direction = direction.unwrap_or_else(|| self.random_direction(start));
        let text = def.text_blitter.as_ref().map(|t| Text {
            text: t.text.clone(),
            color: def.ink_rgb,
            wrap: t.flags & 0x20 != 0,
            animation: t.animation,
            speed: t.animation_speed,
            params: t.animation_params.clone(),
        });
        // Ink effect 13 is a shader from the bank. The other inks are plain
        // blend modes.
        let shader = def.ink_effect == 13;
        self.next_id += 1;
        self.objects[slot as usize] = Some(Object {
            def,
            x,
            y,
            layer,
            visible: def.oc_flags2 & VISIBLE_AT_START != 0,
            destroyed: false,
            values: def.values.iter().map(|v| Number::Int(*v)).collect(),
            strings: def.strings.clone(),
            flags: 0,
            counter: Number::Int(def.counter.as_ref().map_or(0, |c| c.initial)),
            text: text.unwrap_or_default(),
            alpha: 0,
            effect: shader.then_some(def.effect_id as u16),
            effect_params: def.effect_params.clone(),
            replaced_color: None,
            direction,
            animation: Animation::default(),
            image: None,
            scale_x: 1.0,
            scale_y: 1.0,
            angle: 0.0,
            movement: Movement::new(def),
            platform: def.platform.as_ref().map(|p| Box::new(Platformer::new(p))),
            changed: true,
            contacts: Vec::new(),
            id: self.next_id,
        });
        self.live[info as usize].push(slot);
        self.layers[layer].objects.push(slot);
        self.refresh_image(slot);
        Some(slot)
    }

    /// Pick a direction from a 32-bit mask. No bit means any direction.
    pub(crate) fn random_direction(&self, mask: u32) -> usize {
        if mask == 0 {
            return self.random(32) as usize;
        }
        let nth = self.random(mask.count_ones() as i32);
        (0..32).filter(|d| mask >> d & 1 != 0).nth(nth as usize).unwrap_or(0)
    }

    /// Take an object out of the frame. Its slot stays readable until the
    /// loop ends.
    pub(crate) fn destroy(&mut self, slot: u16) {
        let Some(object) = self.object_mut(slot) else { return };
        object.destroyed = true;
        let (info, layer) = (object.def.handle as usize, object.layer);
        self.live[info].retain(|s| *s != slot);
        self.layers[layer].objects.retain(|s| *s != slot);
    }

    /// Move an object to another place in the drawing order.
    pub(crate) fn reorder(&mut self, slot: u16, layer: usize, place: impl Fn(&[u16]) -> usize) {
        let Some(object) = self.object_mut(slot).filter(|o| !o.destroyed) else { return };
        let old = core::mem::replace(&mut object.layer, layer);
        self.layers[old].objects.retain(|s| *s != slot);
        let objects = &mut self.layers[layer].objects;
        let at = place(objects.as_slice()).min(objects.len());
        objects.insert(at, slot);
    }

    fn apply_scroll(&mut self) {
        let frame = self.frame();
        let meta = &self.game.meta;
        let place = |center: i32, window: i32, first: i32, last: i32| {
            (center - window / 2).clamp(first, (last - window).max(first))
        };
        let (mut left, mut top) = (frame.virtual_left, frame.virtual_top);
        let (mut right, mut bottom) = (frame.virtual_right, frame.virtual_bottom);
        if right <= left || bottom <= top {
            (left, top, right, bottom) = (0, 0, frame.width, frame.height);
        }
        let (x, y) = core::mem::take(&mut self.center);
        let mut moved = (0, 0);
        if let Some(x) = x {
            let new = place(x, meta.window_width, left, right);
            moved.0 = new - self.scroll_x;
            self.scroll_x = new;
        }
        if let Some(y) = y {
            let new = place(y, meta.window_height, top, bottom);
            moved.1 = new - self.scroll_y;
            self.scroll_y = new;
        }
        if moved == (0, 0) {
            return;
        }
        // Objects that do not follow the frame keep their place in the window.
        for object in self.objects.iter_mut().flatten() {
            if object.def.object_flags & FIXED_TO_WINDOW != 0 {
                object.move_to(object.x + moved.0, object.y + moved.1);
            }
        }
    }

    /// Shader of the current frame.
    pub fn frame_shader(&self) -> Option<u16> {
        self.frame().frame_effect.as_ref().map(|e| e.shader)
    }

    /// Image bank index of the frame shader's image parameter.
    pub fn frame_shader_image(&self) -> Option<u16> {
        let shader = self.game.shaders.get(self.frame_shader()? as usize)?;
        let index = shader.params.iter().position(|p| p.kind == 3)?;
        self.image_index(*self.frame_effect_params.get(index)? as u16)
    }

    /// Mouse position in frame coordinates.
    pub(crate) fn mouse(&self) -> (i32, i32) {
        (self.input.mouse_x as i32 + self.scroll_x, self.input.mouse_y as i32 + self.scroll_y)
    }
}
