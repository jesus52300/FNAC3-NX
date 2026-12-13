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
    pub alpha: i32,
    /// Hot spot of the current image.
    pub offset_x: i32,
    pub offset_y: i32,
    pub width: i32,
    pub height: i32,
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
    pub keys_down: [bool; 256],
    pub keys_pressed: [bool; 256],
    pub timers: Vec<(String, f64)>,
    /// Milliseconds since the current frame started (Fusion's timer object).
    pub frame_time_ms: f64,
    /// Timer thresholds that fired in this frame: (condition num, ms, tick).
    pub timer_fired: Vec<(i16, f64, u64)>,
    /// "Every N ms" conditions: interval and next due time.
    pub timer_every: Vec<(f64, f64)>,
    /// Active state of the frame's event groups, by group id.
    pub group_active: BTreeMap<u16, bool>,
    pub start_pass: bool,
    pub events_once: Vec<u32>,
    pub events_run: u64,
    pub conditions_evaluated: u64,
    pub time_ms: f64,
    /// Size of the alterable value/string arrays per object handle. The
    /// decompiler does not read the editor defaults for most objects, so the
    /// size comes from the highest index the frame events use.
    pub value_counts: BTreeMap<u16, usize>,
    pub string_counts: BTreeMap<u16, usize>,
    ticks: u64,
}

impl<'a> Runtime<'a> {
    pub fn new(game: &'a Game) -> Self {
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
            keys_down,
            keys_pressed: [false; 256],
            timers: Vec::new(),
            frame_time_ms: 0.0,
            timer_fired: Vec::new(),
            timer_every: Vec::new(),
            group_active: BTreeMap::new(),
            start_pass: false,
            events_once: Vec::new(),
            events_run: 0,
            conditions_evaluated: 0,
            time_ms: 0.0,
            value_counts,
            string_counts,
            ticks: 0,
        }
    }

    pub fn frame(&self) -> Option<&'a Frame> {
        self.game.frames.get(self.frame_index)
    }

    /// Build the object list for the current frame from the frame's placed
    /// instances and each object definition's defaults.
    pub fn start_frame(&mut self) {
        self.instances.clear();
        self.timers.clear();
        self.events_once.clear();
        self.frame_time_ms = 0.0;
        self.timer_fired.clear();
        self.timer_every.clear();
        self.group_active.clear();
        self.ticks = 0;
        let Some(frame) = self.frame() else { return };
        for g in &frame.groups {
            // Bit 0 of the group header flags means "deactivated at start".
            self.group_active.insert(g.id, g.flags & 1 == 0);
        }
        for inst in &frame.instances {
            let def = self.object_def(inst.object_info);
            let image = def
                .and_then(|d| d.animations.first())
                .and_then(|a| a.directions.first())
                .and_then(|d| d.frames.first())
                .copied()
                .unwrap_or(0);
            let img = self.game.images.get(image as usize);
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
            self.instances.push(ObjectInstance {
                handle: inst.handle,
                object_info: inst.object_info,
                x: inst.x,
                y: inst.y,
                layer: inst.layer,
                visible: true,
                animation: 0,
                direction: 0,
                frame: 0,
                image,
                values,
                strings,
                flags: 0,
                counter: def.and_then(|d| d.counter.as_ref()).map(|c| c.initial).unwrap_or(0),
                alpha: 255,
                offset_x: img.map(|i| i.hot_x as i32).unwrap_or(0),
                offset_y: img.map(|i| i.hot_y as i32).unwrap_or(0),
                width: img.map(|i| i.width as i32).unwrap_or(0),
                height: img.map(|i| i.height as i32).unwrap_or(0),
            });
        }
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
        self.keys_pressed = [false; 256];
        self.time_ms += 1000.0 / self.game.meta.frame_rate.max(1) as f64;
        self.frame_time_ms += 1000.0 / self.game.meta.frame_rate.max(1) as f64;
        self.advance_animations();
        self.run_events(false);
    }

    fn advance_animations(&mut self) {
        let Some(defs) = Some(self.game.objects.as_slice()) else { return };
        for inst in &mut self.instances {
            let Some(def) = defs.iter().find(|o| o.handle == inst.object_info) else {
                continue;
            };
            let Some(anim) = def.animations.get(inst.animation as usize) else { continue };
            let Some(dir) = anim.directions.get(inst.direction as usize) else { continue };
            let count = dir.frames.len() as u16;
            if count == 0 || dir.min_speed <= 0 {
                continue;
            }
            // Fusion speed is in hundredths of a second per frame.
            let period = (dir.min_speed as u32 * self.game.meta.frame_rate.max(1) as u32) / 100;
            if period == 0 {
                continue;
            }
            if self.ticks % period as u64 == 0 {
                inst.frame = (inst.frame + 1) % count;
                inst.image = dir.frames[inst.frame as usize];
            }
        }
    }

    pub fn object_def(&self, object_info: u16) -> Option<&'a ObjectDef> {
        self.game.objects.iter().find(|o| o.handle == object_info)
    }

    pub fn instance(&self, handle: u16) -> Option<&ObjectInstance> {
        self.instances.iter().find(|i| i.handle == handle)
    }

    pub fn instance_mut(&mut self, handle: u16) -> Option<&mut ObjectInstance> {
        self.instances.iter_mut().find(|i| i.handle == handle)
    }

    pub fn instances_of(&self, object_info: u16) -> Vec<u16> {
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

    /// One-shot named timer: created by "fire event after", true once when due.
    pub fn timer_due(&mut self, name: &str) -> bool {
        let now = self.time_ms;
        let Some(pos) = self.timers.iter().position(|(n, due)| n == name && *due <= now) else {
            return false;
        };
        self.timers.remove(pos);
        true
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

    /// True on the single tick when the frame timer reaches `ms`. Every event
    /// that checks the same threshold in that tick sees it.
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
        if self.frame_time_ms >= ms {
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
        let now = self.frame_time_ms;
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
        match item.num {
            16 => bump(values, item.object_type as u16, index as i32),
            19 => bump(strings, item.object_type as u16, index as i32),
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
