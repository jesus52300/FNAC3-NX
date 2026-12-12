//! Runtime state for one running frame.
//!
//! This is the foundation of the Fusion event runtime. It owns object
//! instances and their alterable values. The event interpreter lands here:
//! each condition/action pair is keyed by `(object_type, num)` and maps to
//! the matching Fusion condition or action, exactly like the original
//! runtime dispatches them.
//!
//! Opcodes are *not* guessed. `count_unimplemented` reports which
//! `(object_type, num)` pairs the current build does not handle yet, so the
//! report from a real playthrough drives the next implementation step.

use alloc::vec::Vec;

use crate::{EventGroup, Frame, Game, ObjectDef};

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
    pub image: u16,
    pub values: Vec<i32>,
    pub strings: Vec<alloc::string::String>,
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
    /// (condition, action) opcodes that ran into a missing implementation.
    pub missing_conditions: Vec<OpKey>,
    pub missing_actions: Vec<OpKey>,
    ticks: u64,
}

impl<'a> Runtime<'a> {
    pub fn new(game: &'a Game) -> Self {
        Self {
            game,
            frame_index: 0,
            instances: Vec::new(),
            missing_conditions: Vec::new(),
            missing_actions: Vec::new(),
            ticks: 0,
        }
    }

    pub fn frame(&self) -> Option<&'a Frame> {
        self.game.frames.get(self.frame_index)
    }

    /// Build the object list for the current frame from the frame's placed
    /// instances and each object definition's default alterable values.
    pub fn start_frame(&mut self) {
        self.instances.clear();
        let Some(frame) = self.frame() else { return };
        for inst in &frame.instances {
            let def = self.object_def(inst.object_info);
            let image = def
                .and_then(|d| d.animations.first())
                .and_then(|a| a.directions.first())
                .and_then(|d| d.frames.first())
                .copied()
                .unwrap_or(0);
            self.instances.push(ObjectInstance {
                handle: inst.handle,
                object_info: inst.object_info,
                x: inst.x,
                y: inst.y,
                layer: inst.layer,
                visible: true,
                animation: 0,
                direction: 0,
                image,
                values: def.map(|d| d.values.clone()).unwrap_or_default(),
                strings: def.map(|d| d.strings.clone()).unwrap_or_default(),
            });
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

    /// Advance one frame tick. Event evaluation is intentionally not wired
    /// yet; every event group is inspected so the report shows the real
    /// opcode mix of the running frame.
    pub fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        let groups: &[EventGroup] = self.frame().map(|f| &f.events[..]).unwrap_or(&[]);
        for group in groups {
            for cond in &group.conditions {
                let key = OpKey { object_type: cond.object_type, num: cond.num };
                if !self.missing_conditions.contains(&key) {
                    self.missing_conditions.push(key);
                }
            }
            for action in &group.actions {
                let key = OpKey { object_type: action.object_type, num: action.num };
                if !self.missing_actions.contains(&key) {
                    self.missing_actions.push(key);
                }
            }
        }
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }
}
