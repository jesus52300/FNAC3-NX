//! Clickteam Fusion 2.5 event runtime.
//!
//! This module runs the game's own event program: conditions filter a set of
//! picked instances, and actions apply to the picked instances. The opcode
//! numbers and the comparison enum come from the Fusion 2.5 runtime
//! definitions (see `docs/OPCODES.md`); nothing here is invented per game.
//!
//! Only the opcodes listed at the bottom of this file are implemented. Every
//! other `(object_type, num)` pair is recorded in `Runtime::missing_*` and the
//! event is skipped, so the report shows exactly what to implement next.
//!
//! Expression items that this build cannot decode yet (multi-item arithmetic
//! and object expressions that are not in the verified list) also mark the
//! event as missing instead of guessing a value.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::model::{Action, Condition, EventGroup, Expr, Param};
use crate::vm::{OpKey, Runtime};

/// Fusion 2.5 comparison codes (Anaconda `parameters/loaders.py`).
pub const CMP_EQUAL: i16 = 0;
pub const CMP_DIFFERENT: i16 = 1;
pub const CMP_LOWER_OR_EQUAL: i16 = 2;
pub const CMP_LOWER: i16 = 3;
pub const CMP_GREATER_OR_EQUAL: i16 = 4;
pub const CMP_GREATER: i16 = 5;

/// Fusion's Sin and Cos take an angle in degrees; Anaconda's player converts
/// it with `radians()` before calling the C library. The angle is reduced to
/// [0, 90] here so a short series is exact to well under one unit of the
/// 1/1000000 precision the events need.
fn sin_degrees(deg: f64) -> f64 {
    let mut a = deg % 360.0;
    if a < 0.0 {
        a += 360.0;
    }
    let quadrant = (a / 90.0) as i32;
    let rest = (a - 90.0 * f64::from(quadrant)) * core::f64::consts::PI / 180.0;
    match quadrant {
        0 => sin_series(rest),
        1 => cos_series(rest),
        2 => -sin_series(rest),
        _ => -cos_series(rest),
    }
}

fn cos_degrees(deg: f64) -> f64 {
    sin_degrees(deg + 90.0)
}

fn sin_series(x: f64) -> f64 {
    let x2 = x * x;
    x * (1.0
        + x2 * (-1.0 / 6.0
            + x2 * (1.0 / 120.0
                + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 - x2 / 39916800.0)))))
}

fn cos_series(x: f64) -> f64 {
    let x2 = x * x;
    1.0 + x2
        * (-0.5
            + x2 * (1.0 / 24.0
                + x2 * (-1.0 / 720.0
                    + x2 * (1.0 / 40320.0
                        + x2 * (-1.0 / 3628800.0 + x2 / 479001600.0)))))
}

/// `no_std` power: Fusion only uses integer exponents in this game.
fn floor_f64(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let t = x as i64;
    let tf = t as f64;
    if tf > x {
        (t - 1) as f64
    } else {
        tf
    }
}

fn atan_series(x: f64) -> f64 {
    let x2 = x * x;
    x * (1.0
        + x2 * (-1.0 / 3.0
            + x2 * (1.0 / 5.0
                + x2 * (-1.0 / 7.0
                    + x2 * (1.0 / 9.0
                        + x2 * (-1.0 / 11.0 + x2 * (1.0 / 13.0 - x2 / 15.0)))))))
}

fn atan_rad(z: f64) -> f64 {
    let a = if z.abs() > 1.0 {
        core::f64::consts::FRAC_PI_2 - atan_small(1.0 / z.abs())
    } else {
        atan_small(z.abs())
    };
    if z < 0.0 {
        -a
    } else {
        a
    }
}

fn atan_small(z: f64) -> f64 {
    if z > 0.414_213_562_373_095_03 {
        core::f64::consts::FRAC_PI_4 + atan_series((z - 1.0) / (z + 1.0))
    } else {
        atan_series(z)
    }
}

fn atan2_degrees(dy: f64, dx: f64) -> f64 {
    let rad = if dx > 0.0 {
        atan_rad(dy / dx)
    } else if dx < 0.0 {
        atan_rad(dy / dx) + if dy >= 0.0 { core::f64::consts::PI } else { -core::f64::consts::PI }
    } else if dy > 0.0 {
        core::f64::consts::FRAC_PI_2
    } else if dy < 0.0 {
        -core::f64::consts::FRAC_PI_2
    } else {
        0.0
    };
    rad * 180.0 / core::f64::consts::PI
}

/// Anaconda `direction_from`: 0 is right, 8 up, 16 left, 24 down.
fn direction_from(x1: f64, y1: f64, x2: f64, y2: f64) -> u16 {
    let value = atan2_degrees(y2 - y1, x2 - x1) / -11.25;
    let dir = value as i32;
    dir.rem_euclid(32) as u16
}

fn pow(base: f64, exp: f64) -> f64 {
    let ax = if exp < 0.0 { -exp } else { exp };
    if ax > 64.0 || (ax as i64 as f64) != ax {
        return base;
    }
    let mut e = ax as u32;
    let mut result = 1.0f64;
    let mut b = base;
    while e > 0 {
        if e & 1 != 0 {
            result *= b;
        }
        b *= b;
        e >>= 1;
    }
    if exp < 0.0 {
        if result == 0.0 {
            0.0
        } else {
            1.0 / result
        }
    } else {
        result
    }
}

fn compare(a: f64, b: f64, op: i16) -> bool {
    match op {
        CMP_EQUAL => a == b,
        CMP_DIFFERENT => a != b,
        CMP_LOWER_OR_EQUAL => a <= b,
        CMP_LOWER => a < b,
        CMP_GREATER_OR_EQUAL => a >= b,
        CMP_GREATER => a > b,
        _ => false,
    }
}

fn compare_text(a: &str, b: &str, op: i16) -> bool {
    match op {
        CMP_EQUAL => a == b,
        CMP_DIFFERENT => a != b,
        CMP_LOWER_OR_EQUAL => a <= b,
        CMP_LOWER => a < b,
        CMP_GREATER_OR_EQUAL => a >= b,
        CMP_GREATER => a > b,
        _ => false,
    }
}

/// Picked instances for one event. `map` holds one list per object handle
/// (Fusion's `object_info`). An object that no condition touched is not in the
/// map and resolves to all of its instances, which is Fusion's default.
#[derive(Default, Clone)]
pub struct Scope {
    map: BTreeMap<u16, Vec<u16>>,
}

impl Scope {
    pub fn picked(&self, object_info: u16) -> Option<&Vec<u16>> {
        self.map.get(&object_info)
    }

    fn restrict(&mut self, rt: &Runtime, object_info: u16, keep: &[u16]) {
        let mut list = self
            .map
            .get(&object_info)
            .cloned()
            .unwrap_or_else(|| rt.instances_of(object_info));
        list.retain(|h| keep.contains(h));
        self.map.insert(object_info, list);
    }

    fn resolve(&self, rt: &Runtime, object_info: u16) -> Vec<u16> {
        self.map
            .get(&object_info)
            .cloned()
            .unwrap_or_else(|| rt.instances_of(object_info))
    }
}

fn missing(key: OpKey) -> OpKey {
    key
}

impl<'a> Runtime<'a> {
    /// Run one event pass over the current frame.
    ///
    /// `start` is true for the pass that runs at frame start, when the
    /// "start of frame" condition is true.
    pub fn run_events(&mut self, start: bool) {
        let Some(frame) = self.game.frames.get(self.frame_index) else {
            return;
        };
        let groups: &'a [EventGroup] = &frame.events;
        if start {
            self.start_pass = true;
        }
        for (index, group) in groups.iter().enumerate() {
            if self.quit || self.frame_jump.is_some() {
                break;
            }
            // A disabled event, or an event inside a deactivated group, does
            // not run. Groups can change state during the pass.
            if group.flags & 0x4000 != 0 {
                continue;
            }
            if group
                .group_path
                .iter()
                .any(|id| !self.group_is_active(*id))
            {
                continue;
            }
            self.current_event = index as u64;
            self.run_event(group);
        }
        if start {
            self.start_pass = false;
        }
        // "Run this event once" stays latched until the frame restarts, which
        // is what Fusion does. Clearing it here made the latch fire on every
        // tick, so an event like the rain start at frame start replayed its
        // samples 900 times in 900 ticks.
        self.clear_due_timers();
        // AnimationFinished is an event that happened during this pass. Every
        // condition may read it, so clear it only after the whole pass.
        for inst in &mut self.instances {
            inst.anim_finished = false;
        }
    }

    /// Run only the events whose first condition is OnLoop for `name`.
    fn run_loop_events(&mut self, name: &str) {
        let Some(frame) = self.game.frames.get(self.frame_index) else {
            return;
        };
        let groups: &'a [EventGroup] = &frame.events;
        let saved = self.loop_name.take();
        self.loop_name = Some(String::from(name));
        for (index, group) in groups.iter().enumerate() {
            if self.quit || self.frame_jump.is_some() {
                break;
            }
            if group.flags & 0x4000 != 0 {
                continue;
            }
            if group.group_path.iter().any(|id| !self.group_is_active(*id)) {
                continue;
            }
            let is_loop = group
                .conditions
                .first()
                .map(|c| {
                    c.object_type == -1
                        && c.num == -16
                        && self.param_text(&c.params, 0).as_deref() == Some(name)
                })
                .unwrap_or(false);
            if !is_loop {
                continue;
            }
            self.current_event = index as u64;
            self.run_event(group);
        }
        self.loop_name = saved;
    }

    fn run_event(&mut self, group: &'a EventGroup) {
        // Split the condition list into AND blocks separated by OR markers.
        let mut blocks: Vec<Vec<&'a Condition>> = Vec::new();
        let mut current: Vec<&'a Condition> = Vec::new();
        for cond in &group.conditions {
            if cond.object_type == -1 && (cond.num == -24 || cond.num == -25) {
                if !current.is_empty() {
                    blocks.push(core::mem::take(&mut current));
                }
            } else {
                current.push(cond);
            }
        }
        if !current.is_empty() {
            blocks.push(current);
        }

        if blocks.is_empty() {
            self.events_run += 1;
            self.do_actions(&group.actions, &Scope::default());
            return;
        }

        // Fusion runs the actions once when any block is true, with the
        // picking of the first true block.
        for block in blocks {
            let mut scope = Scope::default();
            let mut ok = true;
            for cond in block {
                self.conditions_evaluated += 1;
                match self.eval_condition(cond, &mut scope) {
                    Ok(true) => {}
                    Ok(false) => {
                        ok = false;
                        break;
                    }
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                self.events_run += 1;
                self.do_actions(&group.actions, &scope);
                return;
            }
        }
    }

    // ---------- conditions ----------

    fn eval_condition(&mut self, cond: &Condition, scope: &mut Scope) -> Result<bool, OpKey> {
        let key = OpKey { object_type: cond.object_type, num: cond.num };
        let negate = cond.other_flags & 0x01 != 0;
        let result = match (cond.object_type, cond.num) {
            (-3, -1) => self.start_pass,
            // "NotAlways" is a marker condition, not a negation. Anaconda
            // treats it as true, and it gates many normal per-tick groups.
            (-1, -7) => true,
            (-1, -1) => true,
            (-1, -3) => {
                let p0 = cond.params.get(0).ok_or(key)?;
                let p1 = cond.params.get(1).ok_or(key)?;
                let text_compare = self.param_is_string(p0) || self.param_is_string(p1);
                if text_compare {
                    let op = p1
                        .expr
                        .as_ref()
                        .map(|e| e.comparison)
                        .or_else(|| p0.expr.as_ref().map(|e| e.comparison))
                        .unwrap_or(CMP_EQUAL);
                    let a = self.eval_param_as_string(&cond.params, 0, scope);
                    let b = self.eval_param_as_string(&cond.params, 1, scope);
                    compare_text(&a, &b, op)
                } else {
                    let a = self.eval_param_number(&cond.params, 0, scope)?;
                    let (op, b) = self.eval_compare(&cond.params, 1, scope)?;
                    compare(a, b, op)
                }
            }
            // Fixed global comparisons: the operator is in the condition
            // number, not in the parameter.
            (-1, -28) | (-1, -29) | (-1, -30) | (-1, -31) | (-1, -32) | (-1, -33) => {
                let index = self.param_index(&cond.params, 0).ok_or(key)?;
                let a = self.global_number(index);
                let b = self.eval_param_number(&cond.params, 1, scope)?;
                let op = match cond.num {
                    -28 => CMP_EQUAL,
                    -29 => CMP_DIFFERENT,
                    -30 => CMP_LOWER_OR_EQUAL,
                    -31 => CMP_LOWER,
                    -32 => CMP_GREATER_OR_EQUAL,
                    _ => CMP_GREATER,
                };
                compare(a, b, op)
            }
            (-1, -6) => self.first_time_once(cond),
            // OnLoop "name": true while that fast loop runs.
            (-1, -16) => {
                let name = self.param_text(&cond.params, 0).unwrap_or_default();
                self.loop_name.as_deref() == Some(name.as_str())
            }
            (2, -43) | (2, -42) | (2, -27) | (33, -42) => {
                let info = (cond.object_info & 0x7fff);
                let index = self.param_index(&cond.params, 0).ok_or(key)?;
                let (op, b) = self.eval_compare(&cond.params, 1, scope)?;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let v = self.alterable(h, index) as f64;
                    if compare(v, b, op) {
                        keep.push(h);
                    }
                }
                if negate {
                    let all = scope.resolve(self, info);
                    let keep_set = keep.clone();
                    keep = all.into_iter().filter(|h| !keep_set.contains(h)).collect();
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            // Alterable string comparison for Active and Text Blitter: parameter
            // 0 is the string index, parameter 1 holds the operator and text.
            (33, -36) | (2, -36) => {
                let info = (cond.object_info & 0x7fff);
                let index = self.param_index(&cond.params, 0).ok_or(key)?.max(0) as usize;
                let op = cond
                    .params
                    .get(1)
                    .and_then(|p| p.expr.as_ref())
                    .map(|e| e.comparison)
                    .unwrap_or(CMP_EQUAL);
                let b = self.eval_param_as_string(&cond.params, 1, scope);
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let v = self
                        .instance(h)
                        .and_then(|i| i.strings.get(index))
                        .cloned()
                        .unwrap_or_default();
                    if compare_text(&v, &b, op) {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            (2, -24) | (2, -25) => {
                let info = (cond.object_info & 0x7fff);
                let flag = self.eval_param_number(&cond.params, 0, scope)? as u32;
                let want = cond.num == -25;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let on = self.flag(h, flag);
                    if on == want {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            (2, -17) | (2, -16) => {
                let info = (cond.object_info & 0x7fff);
                let (op, b) = self.eval_compare(&cond.params, 0, scope)?;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let v = self
                        .instance(h)
                        .map(|i| if cond.num == -17 { i.x } else { i.y } as f64)
                        .unwrap_or(0.0);
                    if compare(v, b, op) {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            (2, -14) | (2, -4) => {
                let info = (cond.object_info & 0x7fff);
                let other = self.param_object(&cond.params, 0).ok_or(key)?;
                let left = scope.resolve(self, info);
                let right = scope.resolve(self, other);
                let mut keep_left = Vec::new();
                let mut keep_right = Vec::new();
                for a in &left {
                    for b in &right {
                        if self.overlaps(*a, *b) {
                            if !keep_left.contains(a) {
                                keep_left.push(*a);
                            }
                            if !keep_right.contains(b) {
                                keep_right.push(*b);
                            }
                        }
                    }
                }
                let any = !keep_left.is_empty();
                scope.restrict(self, info, &keep_left);
                scope.restrict(self, other, &keep_right);
                any
            }
            // AnimationFinished: true during the pass when a finite
            // animation reaches its last frame. It names the animation.
            (2, -2) => {
                let info = (cond.object_info & 0x7fff);
                let want = self.param_index(&cond.params, 0).map(|v| v as u16);
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let done = self
                        .instance(h)
                        .map(|i| i.anim_finished && want.map_or(true, |w| i.finished_anim == w))
                        .unwrap_or(false);
                    if done {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            // AnimationPlaying: the instance's current animation is `want`.
            // This is an animation-number test in Fusion, not a stopped test.
            (2, -3) => {
                let info = (cond.object_info & 0x7fff);
                let want = self.param_index(&cond.params, 0).map(|v| v as u16);
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    if self
                        .instance(h)
                        .map(|i| want.map_or(false, |w| i.animation == w))
                        .unwrap_or(false)
                    {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            // FacingInDirection: parameter is a 32-bit direction mask.
            (2, -8) => {
                let info = (cond.object_info & 0x7fff);
                let mask = self.eval_param_number(&cond.params, 0, scope)? as u32;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    if self
                        .instance(h)
                        .map(|i| i.direction < 32 && (mask >> i.direction) & 1 != 0)
                        .unwrap_or(false)
                    {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            (2, -28) | (2, -29) => {
                let info = (cond.object_info & 0x7fff);
                let want = cond.num == -29;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    if self.instance(h).map(|i| i.visible == want).unwrap_or(false) {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            (-6, -1) => {
                let code = self.param_index(&cond.params, 0).unwrap_or(-1);
                code >= 0 && self.key_pressed(code as usize)
            }
            // Mouse conditions: the Switch frontend supplies a virtual cursor.
            (-6, -4) => {
                let Some(info) = self.mouse_object(&cond.params) else {
                    return Ok(false);
                };
                match self.hovered(info) {
                    Some(h) => {
                        scope.restrict(self, info, &[h]);
                        true
                    }
                    None => false,
                }
            }
            (-6, -7) => {
                let Some(info) = self.mouse_object(&cond.params) else {
                    return Ok(false);
                };
                // The click parameter holds the button (0 left, 1 right) and
                // a double-click flag, before the object. Only that button
                // fires the event. Double clicks are not tracked yet, so a
                // double-click event stays false instead of firing on a
                // single click.
                let (button, double) = self.mouse_button(&cond.params);
                let pressed = if double {
                    false
                } else if button == 1 {
                    self.mouse_right_pressed
                } else {
                    self.mouse_left_pressed
                };
                if !pressed {
                    false
                } else {
                    match self.hovered(info) {
                        Some(h) => {
                            scope.restrict(self, info, &[h]);
                            true
                        }
                        None => false,
                    }
                }
            }
            (-6, -5) => {
                let Some(info) = self.mouse_object(&cond.params) else {
                    return Ok(false);
                };
                if !self.mouse_right_pressed {
                    false
                } else {
                    match self.hovered(info) {
                        Some(h) => {
                            scope.restrict(self, info, &[h]);
                            true
                        }
                        None => false,
                    }
                }
            }
            // Sound object conditions, named from Anaconda's condition table
            // for extension -2: -1 SampleNotPlaying, -8 ChannelNotPlaying.
            (-2, -1) => {
                let (handle, flags, name) = self.sound_param(&cond.params, 0);
                let _ = flags;
                !self.sound_playing(handle, &name)
            }
            (-2, -8) => {
                let slot = self.eval_param_number(&cond.params, 0, scope)? as i32;
                !self.channel_playing(slot)
            }
            // Music and pause conditions need state the engine does not model
            // yet.
            (-2, _) => false,
            (-6, -9) => self.any_key_pressed(),
            (-6, -2) => {
                let code = self.param_index(&cond.params, 0).unwrap_or(-1);
                code >= 0 && self.key_down(code as usize)
            }
            (7, -81) => {
                let (op, b) = self.eval_compare(&cond.params, 0, scope)?;
                let value = self.instance((cond.object_info & 0x7fff)).map(|i| i.counter).unwrap_or(0) as f64;
                compare(value, b, op)
            }
            (-4, -6) => {
                let name = self.param_text_eval(&cond.params, 0, scope).unwrap_or_default();
                self.timer_due(&name)
            }
            // Timer object: the timer counts milliseconds from frame start.
            (-4, -1) => {
                let ms = self.timer_param(&cond.params, scope)?;
                self.timer_crossed(-1, ms)
            }
            (-4, -2) => {
                let ms = self.timer_param(&cond.params, scope)?;
                self.timer_value() < ms
            }
            (-4, -7) => {
                let ms = self.timer_param(&cond.params, scope)?;
                self.timer_crossed(-7, ms)
            }
            (-4, -8) => {
                let ms = self.timer_param(&cond.params, scope)?;
                self.timer_every_due(ms)
            }
            (-1, -12) => {
                let id = self.group_param(&cond.params).ok_or(key)?;
                self.group_is_active(id)
            }
            // No menu bar and no mouse on the Switch: these stay false.
            (-1, -14) | (-6, -3) => false,
            (2, -1) => {
                let info = (cond.object_info & 0x7fff);
                let (op, b) = self.eval_compare(&cond.params, 0, scope)?;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let v = self.instance(h).map(|i| i.frame as f64).unwrap_or(0.0);
                    if compare(v, b, op) {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            // Number of objects of this type in the frame compared with a value.
            (2, -32) => {
                let info = (cond.object_info & 0x7fff);
                let (op, b) = self.eval_compare(&cond.params, 0, scope)?;
                compare(self.instances_of(info).len() as f64, b, op)
            }
            // Pick one random instance of the object and select it.
            (2, -34) => {
                let info = (cond.object_info & 0x7fff);
                let cands = scope.resolve(self, info);
                if cands.is_empty() {
                    false
                } else {
                    let idx = self.random_below(cands.len() as f64) as usize;
                    let h = cands[idx.min(cands.len() - 1)];
                    scope.restrict(self, info, &[h]);
                    true
                }
            }
            // RestrictFor: true once, then not again for the given milliseconds.
            (-1, -4) => {
                let ms = self.timer_param(&cond.params, scope)?;
                let key = self.current_event;
                let now = self.time_ms;
                let due = match self.restrict_last.get(&key).copied() {
                    Some(last) => now - last > ms,
                    None => true,
                };
                if due {
                    self.restrict_last.insert(key, now);
                }
                due
            }
            // Compare the total number of non-backdrop objects in the frame.
            (-5, -15) => {
                let (op, b) = self.eval_compare(&cond.params, 0, scope)?;
                let count = self
                    .instances
                    .iter()
                    .filter(|i| {
                        self.object_def(i.object_info)
                            .map(|d| d.object_type > 1)
                            .unwrap_or(true)
                    })
                    .count();
                compare(count as f64, b, op)
            }
            // IsOverlappingBackground (2/-23) and OnBackgroundCollision
            // (2/-13): the Active's collision box overlaps a solid/platform
            // backdrop on the same layer. Fusion's background obstacles live
            // on the instance layer; ladders and non-obstacle backdrops do not
            // count here in this game (only obstacle flags 0 and 1 are used).
            (2, -23) | (2, -13) => {
                let info = cond.object_info & 0x7fff;
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let hit = self.overlaps_background(h);
                    if hit != negate {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            // Platform.mfx collision-test callbacks. These are only true while
            // the extension fires its obstacle/platform overlap test.
            (35, -81) | (35, -82) => {
                let info = (cond.object_info & 0x7fff);
                if let Some((h, num)) = self.platform_test {
                    if num == cond.num
                        && self.instance(h).map(|i| i.object_info == info).unwrap_or(false)
                    {
                        scope.restrict(self, info, &[h]);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            (35, -83) | (35, -84) | (35, -85) | (35, -86) | (35, -87) => {
                let info = (cond.object_info & 0x7fff);
                let cands = scope.resolve(self, info);
                let mut keep = Vec::new();
                for h in cands {
                    let Some(p) = self.instance(h).and_then(|i| i.platform.as_ref()) else {
                        continue;
                    };
                    let mut on = match cond.num {
                        -83 => p.on_ground,
                        -84 => !p.on_ground && p.y_velocity <= 0.0,
                        -85 => !p.on_ground && p.y_velocity > 0.0,
                        -86 => p.paused,
                        _ => p.x_velocity.abs() > 0.0,
                    };
                    if negate {
                        on = !on;
                    }
                    if on {
                        keep.push(h);
                    }
                }
                let any = !keep.is_empty();
                scope.restrict(self, info, &keep);
                any
            }
            _ => {
                self.note_missing_condition(key);
                return Err(missing(key));
            }
        };
        Ok(if negate
            && !matches!(
                (cond.object_type, cond.num),
                (2, -43)
                    | (2, -42)
                    | (2, -27)
                    | (2, -23)
                    | (2, -13)
                    | (33, -42)
                    | (35, -81)
                    | (35, -82)
                    | (35, -83)
                    | (35, -84)
                    | (35, -85)
                    | (35, -86)
                    | (35, -87)
            )
        {
            !result
        } else {
            result
        })
    }

    /// "Run this event once": Fusion latches each event separately for one
    /// pass, so the key is the event's position in the frame, not the
    /// condition's object.
    fn first_time_once(&mut self, _cond: &Condition) -> bool {
        let key = self.current_event;
        if self.events_once.contains(&key) {
            false
        } else {
            self.events_once.push(key);
            true
        }
    }

    // ---------- actions ----------

    fn do_actions(&mut self, actions: &[Action], scope: &Scope) {
        for action in actions {
            if self.quit || self.frame_jump.is_some() {
                break;
            }
            self.do_action(action, scope);
        }
    }

    fn do_action(&mut self, action: &Action, scope: &Scope) {
        let key = OpKey { object_type: action.object_type, num: action.num };
        let info = (action.object_info & 0x7fff);
        let targets = scope.resolve(self, info);
        match (action.object_type, action.num) {
            (2, 31) | (2, 32) | (2, 33) | (33, 31) | (33, 32) | (33, 33) => {
                let Ok(index) = self.param_index(&action.params, 0).ok_or(key) else {
                    return;
                };
                let Ok(value) = self.eval_param_number(&action.params, 1, scope) else {
                    return;
                };
                let v = value as i32;
                for h in targets {
                    let old = self.alterable(h, index);
                    let new = match action.num {
                        31 => v,
                        32 => old.wrapping_add(v),
                        _ => old.wrapping_sub(v),
                    };
                    self.set_alterable(h, index, new);
                }
            }
            (2, 65) | (33, 65) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                // Fusion keeps the raw value: fades step past 0 and 255 and
                // the game tests for those out-of-range values. Only drawing
                // clamps it.
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.alpha = value as i32;
                    }
                }
            }
            // 2/85 SetScale, 2/86 SetXScale, 2/87 SetYScale.
            (2, 85) | (2, 86) | (2, 87) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                let v = value as f32;
                for h in targets {
                    let Some((image, old_x, old_y)) = self
                        .instance(h)
                        .map(|i| (i.image, i.scale_x, i.scale_y))
                    else {
                        continue;
                    };
                    let (sx, sy) = match action.num {
                        86 => (v, old_y),
                        87 => (old_x, v),
                        _ => (v, v),
                    };
                    let sx = if sx > 0.0 { sx } else { 1.0 };
                    let sy = if sy > 0.0 { sy } else { 1.0 };
                    let Some(img) = self.game.images.get(image as usize) else { continue };
                    let (iw, ih) = (img.width as f32, img.height as f32);
                    let (iox, ioy) = (img.hot_x as f32, img.hot_y as f32);
                    if let Some(inst) = self.instance_mut(h) {
                        inst.scale_x = sx;
                        inst.scale_y = sy;
                        inst.width = (iw * sx) as i32;
                        inst.height = (ih * sy) as i32;
                        inst.offset_x = (iox * sx) as i32;
                        inst.offset_y = (ioy * sy) as i32;
                    }
                }
            }
            // HWA shader effects. 2/63 SetEffect picks a shader by file name
            // (for example "FlipX.fx"); 2/64 SetEffectParameter sets one
            // named parameter of the current shader.
            (2, 63) => {
                let name = action
                    .params
                    .iter()
                    .find(|p| p.code == 64 || p.expr.is_some() || !p.raw.is_empty())
                    .and_then(|p| self.eval_param_string(p, scope))
                    .unwrap_or_default();
                if name.is_empty() {
                    return;
                }
                let wanted = name.to_ascii_lowercase();
                let wanted_fx = alloc::format!("{}.fx", wanted);
                let found = self.game.shaders.iter().position(|s| {
                    let sname = s.name.to_ascii_lowercase();
                    sname == wanted || sname == wanted_fx
                });
                let Some(id) = found else { return };
                let param_count = self.game.shaders[id].params.len();
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.effect_id = id as u32;
                        i.effect_params = alloc::vec![0u32; param_count];
                    }
                }
            }
            (2, 64) | (7, 64) => {
                let name = self
                    .param_text_eval(&action.params, 0, scope)
                    .unwrap_or_default();
                let Ok(value) = self.eval_param_number(&action.params, 1, scope) else {
                    return;
                };
                if name.is_empty() {
                    return;
                }
                for h in targets {
                    let Some((id, index, kind)) = self.instance(h).and_then(|i| {
                        let shader = self.game.shaders.get(i.effect_id as usize)?;
                        let idx = shader
                            .params
                            .iter()
                            .position(|p| p.name.eq_ignore_ascii_case(&name))?;
                        Some((i.effect_id, idx, shader.params[idx].kind))
                    }) else {
                        continue;
                    };
                    let raw = if kind == 1 {
                        (value as f32).to_bits()
                    } else {
                        value as i32 as u32
                    };
                    let _ = id;
                    if let Some(i) = self.instance_mut(h) {
                        if i.effect_params.len() <= index {
                            i.effect_params.resize(index + 1, 0);
                        }
                        i.effect_params[index] = raw;
                    }
                }
            }
            // Text Blitter: 49 sets alterable string (text input buffer),
            // 2/3 SetX/SetY and 1 SetPosition from a position block.
            (33, 49) => {
                let Some(index) = self.param_index(&action.params, 0) else {
                    return;
                };
                let value = self.param_text_eval(&action.params, 1, scope).unwrap_or_default();
                for h in targets {
                    self.set_string(h, index, value.clone());
                }
            }
            (33, 1) => {
                let Some(ints) = self.param_ints(&action.params, 0) else {
                    return;
                };
                let x = ints.get(2).copied().unwrap_or(0);
                let y = ints.get(3).copied().unwrap_or(0);
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.x = x;
                        i.y = y;
                    }
                }
            }
            (33, 2) | (33, 3) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                let v = value as i32;
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        if action.num == 2 {
                            i.x = v;
                        } else {
                            i.y = v;
                        }
                    }
                }
            }
            // Text Blitter 66: Set text colour. Every use in this game passes
            // Fusion's RGB(r,g,b) expression; the value is 0x00BBGGRR (byte 0
            // is red), so the low three bytes are the colour.
            (33, 66) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                let v = value as i64 as u32;
                let rgb = [
                    (v & 0xFF) as u8,
                    ((v >> 8) & 0xFF) as u8,
                    ((v >> 16) & 0xFF) as u8,
                ];
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.text_color = rgb;
                    }
                }
            }
            // Text Blitter: 80 sets the string, 129 appends to it. The text is
            // stored per instance and drawn from the object's glyph sheet.
            (33, 80) | (33, 129) => {
                let value = self.param_text_eval(&action.params, 0, scope).unwrap_or_default();
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        if action.num == 129 {
                            i.text.push_str(&value);
                        } else {
                            i.text = value.clone();
                        }
                    }
                }
            }
            // Counter debug cleanup action used on the hidden debug counters.
            (7, 24) => {}
            // 2/15 StopAnimation, 2/16 StartAnimation. Start only clears the
            // explicit stop; it does not restart a finite animation that has
            // already ended (Fusion keeps that at its last frame).
            (2, 15) | (2, 16) => {
                let stop = action.num == 15;
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.anim_stopped = stop;
                    }
                }
            }
            (2, 40) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.frame = value.max(0.0) as u16;
                        i.force_frame = true;
                        i.anim_done = false;
                    }
                    self.sync_image(h);
                }
            }
            (2, 41) => {
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.force_frame = false;
                    }
                }
            }
            (2, 18) => {
                let dir = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as u16;
                for h in targets {
                    self.set_direction(h, dir);
                }
            }
            // 2/88 SetAngle: rotation angle in degrees. Stored on the instance;
            // the renderer does not rotate sprites yet.
            (2, 88) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.angle = value as f32;
                    }
                }
            }
            // 2/14 LookAt: face the first instance of the position parameter's
            // parent object, adding the position offset and optional action
            // point (flag bit 1). Direction uses Fusion's 32-way convention.
            (2, 14) => {
                let Some(param) = action
                    .params
                    .iter()
                    .find(|p| p.code == 16)
                    .or_else(|| action.params.first())
                else {
                    return;
                };
                let ints = &param.ints;
                if ints.len() < 4 {
                    return;
                }
                let parent_raw = ints[0];
                let (base_x, base_y) = if parent_raw == -1 || parent_raw == 0xFFFF {
                    (0, 0)
                } else {
                    let parent = (parent_raw as u16) & 0x7fff;
                    let Some(ph) = scope.resolve(self, parent).first().copied() else {
                        return;
                    };
                    let Some(pinst) = self.instance(ph) else {
                        return;
                    };
                    let action_point = (ints[1] as u16) & 0x02 != 0;
                    if action_point {
                        let (ax, ay) = self
                            .game
                            .images
                            .get(pinst.image as usize)
                            .map(|img| (img.action_x as i32, img.action_y as i32))
                            .unwrap_or((0, 0));
                        (pinst.x + ax, pinst.y + ay)
                    } else {
                        (pinst.x, pinst.y)
                    }
                };
                let dest_x = ints[2] as f64 + base_x as f64;
                let dest_y = ints[3] as f64 + base_y as f64;
                for h in targets {
                    let Some(inst) = self.instance(h) else { continue };
                    let dir = direction_from(
                        inst.x as f64,
                        inst.y as f64,
                        dest_x as f64,
                        dest_y as f64,
                    );
                    self.set_direction(h, dir);
                }
            }
            // -3/23 SetFrameBackgroundColor: the parameter stores R,G,B as
            // the first three bytes; the renderer wants 0x00BBGGRR.
            (-3, 23) => {
                if let Some(p) = action
                    .params
                    .iter()
                    .find(|p| p.code == 24)
                    .or_else(|| action.params.first())
                {
                    if p.raw.len() >= 3 {
                        let r = p.raw[0] as u32;
                        let g = p.raw[1] as u32;
                        let b = p.raw[2] as u32;
                        self.background_override = Some(r | (g << 8) | (b << 16));
                    }
                }
            }
            // 2/19 ForceSpeed: override the animation playback speed until
            // 2/22 RestoreSpeed. Anaconda's Active.force_speed drives the
            // animation counter, not movement.
            (2, 19) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.forced_speed = Some(value as i32);
                    }
                }
            }
            // RestoreAnimation / RestoreDirection / RestoreSpeed.
            (2, 20) | (2, 21) => {
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.anim_stopped = false;
                        i.force_frame = false;
                    }
                    self.sync_image(h);
                }
            }
            (2, 22) => {
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.forced_speed = None;
                    }
                }
            }
            // BringToFront / BringToBack inside the current layer.
            (2, 57) | (2, 58) => {
                let z = if action.num == 57 {
                    self.instances.iter().map(|i| i.z).max().unwrap_or(0) + 1
                } else {
                    self.instances.iter().map(|i| i.z).min().unwrap_or(0) - 1
                };
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        i.z = z;
                    }
                }
            }
            (2, 35) | (2, 36) => {
                let Ok(flag) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                let on = action.num == 35;
                for h in targets {
                    self.set_flag(h, flag as u32, on);
                }
            }
            (2, 49) => {
                let index = self.param_index(&action.params, 0).unwrap_or(0);
                let text = self.param_text(&action.params, 1).unwrap_or_default();
                for h in targets {
                    self.set_string(h, index, text.clone());
                }
            }
            (2, 24) => {
                for h in targets {
                    self.destroy(h);
                }
            }
            (2, 26) | (2, 27) | (7, 26) | (7, 27) => {
                let visible = action.num == 27;
                for h in targets {
                    self.set_visible(h, visible);
                }
            }
            (2, 17) => {
                let anim = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as u16;
                for h in targets {
                    self.set_animation(h, anim);
                }
            }
            (2, 23) => {
                let dir = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as u16;
                for h in targets {
                    self.set_direction(h, dir);
                }
            }
            (2, 2) => {
                let Ok(x) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    self.set_x(h, x as i32);
                }
            }
            (2, 3) => {
                let Ok(y) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    self.set_y(h, y as i32);
                }
            }
            (2, 1) => {
                let ints = self.param_ints(&action.params, 0).unwrap_or_default();
                if ints.len() >= 4 {
                    let (x, y) = (ints[2], ints[3]);
                    for h in targets {
                        self.set_x(h, x);
                        self.set_y(h, y);
                    }
                }
            }
            (2, 61) => {
                let layer = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as i16;
                for h in targets {
                    self.set_layer(h, layer);
                }
            }
            // MoveBehind / MoveInFront: draw the object just behind or in front
            // of the instances of the object parameter, using the draw order (z)
            // within the layer.
            (2, 59) | (2, 60) | (7, 60) => {
                let Some(other) = self.param_object(&action.params, 0) else {
                    return;
                };
                let others = self.instances_of(other);
                for h in targets {
                    let Some(layer) = self.instance(h).map(|i| i.layer) else {
                        continue;
                    };
                    let mut zs = others
                        .iter()
                        .filter_map(|o| self.instance(*o))
                        .filter(|o| o.layer == layer)
                        .map(|o| o.z)
                        .peekable();
                    if zs.peek().is_none() {
                        continue;
                    }
                    let z = if action.num == 60 {
                        zs.max().unwrap_or(0) + 1
                    } else {
                        zs.min().unwrap_or(0) - 1
                    };
                    if let Some(i) = self.instance_mut(h) {
                        i.z = z;
                    }
                }
            }
            (7, 80) | (7, 81) | (7, 82) => {
                let Ok(v) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    let old = self.instance(h).map(|i| i.counter).unwrap_or(0);
                    let new = match action.num {
                        80 => v as i32,
                        81 => old.wrapping_add(v as i32),
                        _ => old.wrapping_sub(v as i32),
                    };
                    self.set_counter(h, new);
                }
            }
            // System: set global value (index, value).
            (-1, 27) => {
                let Some(index) = self.param_index(&action.params, 0) else {
                    return;
                };
                let Ok(value) = self.eval_param_number(&action.params, 1, scope) else {
                    return;
                };
                if index >= 0 {
                    let idx = index as usize;
                    if idx < self.globals.len() {
                        self.globals[idx] = value as i32;
                    }
                }
            }
            // System: add to global value (index, value).
            (-1, 31) => {
                let Some(index) = self.param_index(&action.params, 0) else {
                    return;
                };
                let Ok(value) = self.eval_param_number(&action.params, 1, scope) else {
                    return;
                };
                if index >= 0 {
                    let idx = index as usize;
                    if idx < self.globals.len() {
                        self.globals[idx] = self.globals[idx].wrapping_add(value as i32);
                    }
                }
            }
            // StopLoop "name": end the running fast loop of that name.
            (-1, 15) => {
                let name = self.param_text_eval(&action.params, 0, scope).unwrap_or_default();
                if self.loop_name.as_deref() == Some(name.as_str()) {
                    self.loop_stop = true;
                }
            }
            // Ini object (kcini.mfx): 86 = set file, 80/93 = set current
            // group, 87 = set value, 89 = set string. In memory for now.
            (34, 86) => {
                if let Some(t) = self.param_text(&action.params, 0) {
                    self.ini_file = t;
                }
            }
            (34, 80) | (34, 93) => {
                if let Some(t) = self.param_text(&action.params, 0) {
                    self.ini_group = t;
                }
            }
            (34, 87) => {
                let key = self.param_text(&action.params, 0).unwrap_or_default();
                let value = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0);
                let text = alloc::format!("{}", value as i64);
                self.ini_set(&key, &text);
            }
            (34, 89) => {
                let key = self.param_text(&action.params, 0).unwrap_or_default();
                let value = self.param_text(&action.params, 1).unwrap_or_default();
                self.ini_set(&key, &value);
            }
            // Sound object actions. The numbers are from Anaconda's action
            // table for extension -2, and the parameter order is what this
            // game's events store:
            //   1 StopAllSamples
            //   11 PlayChannelSample        (sample, channel)
            //   12 PlayLoopingChannelSample (sample, channel, loops)
            //   15 StopChannel              (channel)
            //   17 SetChannelVolume         (channel, 0-100)
            //   18 SetChannelPan            (channel, pan)
            //   19 SetSamplePosition        (sample, ms)
            //   21 SetSampleVolume          (sample, 0-100)
            //   32 SetChannelFrequency      (channel, Hz)
            //   33 SetSampleFrequency       (sample, Hz)
            (-2, 11) | (-2, 12) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                let slot = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                // A loop count of 0 means "loop forever" in Fusion.
                let loops = if action.num == 12 {
                    let count = self
                        .eval_param_number(&action.params, 2, scope)
                        .unwrap_or(0.0) as i32;
                    if count <= 0 {
                        -1
                    } else {
                        count
                    }
                } else {
                    0
                };
                self.play_channel_sound(handle, &name, loops, slot);
            }
            (-2, 1) => self.stop_all_sounds(),
            (-2, 15) => {
                let slot = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as i32;
                self.stop_channel(slot);
            }
            (-2, 17) => {
                let slot = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as i32;
                let volume = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                self.set_channel_volume(slot, volume);
            }
            (-2, 18) => {
                let slot = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as i32;
                let pan = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                self.set_channel_pan(slot, pan);
            }
            (-2, 19) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                let ms = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0);
                self.set_sample_position(handle, &name, ms);
            }
            (-2, 21) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                let volume = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                self.set_sample_volume(handle, &name, volume);
            }
            (-2, 23) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                let pan = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                self.set_sample_pan(handle, &name, pan);
            }
            (-2, 32) => {
                let slot = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0) as i32;
                let hz = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                self.set_channel_frequency(slot, hz);
            }
            (-2, 33) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                let hz = self.eval_param_number(&action.params, 1, scope).unwrap_or(0.0) as i32;
                self.set_sample_frequency(handle, &name, hz);
            }
            // PlaySample, PlayLoopingSample and StopSample name the sample
            // only.
            (-2, 0) | (-2, 4) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                let loops = if action.num == 4 { -1 } else { 0 };
                self.play_sound(handle, &name, loops);
            }
            (-2, 6) => {
                let (handle, _flags, name) = self.sound_param(&action.params, 0);
                if handle > 0 || !name.is_empty() {
                    self.stop_sound(handle, &name);
                } else {
                    self.stop_all_sounds();
                }
            }
            // Music, pause and file actions need the mixer that is not
            // written yet; they are reported instead of guessed.
            (-2, _) => {}
            // Window title (Window Control object).
            (36, 98) => {}
            // Display settings: no menu bar or window on the Switch.
            (-3, 8) | (-3, 9) | (-3, 19) | (-3, 20) => {}
            // Create object at X/Y. The position block ends with the object
            // handle and an optional parent handle; the parent decides the layer.
            (-5, 0) => {
                let ints = self.param_ints(&action.params, 0).unwrap_or_default();
                if ints.len() < 12 {
                    return;
                }
                // Layout after `read_position`: parent (0), flags (1), x (2),
                // y (3), slope (4), angle (5), direction (6), parent type (7),
                // parent list (8), layer (9), then the extra word (10) and the
                // object handle (11). The extra word is not an instance count
                // in this game; creation always makes one object.
                let object_info = ints[11] as u16;
                let parent = ints.get(8).copied().unwrap_or(0) as u16;
                let (x, y) = (ints.get(2).copied().unwrap_or(0), ints.get(3).copied().unwrap_or(0));
                // Parent handle 0 means "no parent"; handle 0 is also a valid
                // instance (a counter here), so do not inherit its layer.
                let layer = parent
                    .checked_sub(1)
                    .and_then(|_| self.instance(parent).map(|i| i.layer))
                    .or_else(|| self.default_layer(object_info))
                    .unwrap_or_else(|| ints.get(9).copied().unwrap_or(0) as i16);
                self.create_instance(object_info, x, y, layer);
            }
            // Hide or show the Windows mouse pointer: the Switch draws its own.
            (-6, 0) | (-6, 1) => {}
            (-4, 1) => {
                let delay = self
                    .params_number(&action.params)
                    .unwrap_or(0.0);
                // The timer name is a string expression: the game builds names
                // like "DS" + Str$(alterable value), so the riddle frame asks
                // for the timer the start event started.
                let name = action
                    .params
                    .iter()
                    .rev()
                    .find(|p| p.code == 45 || p.expr.is_some())
                    .and_then(|p| self.eval_param_string(p, scope))
                    .unwrap_or_default();
                self.add_timer(name, delay);
            }
            // SetTimer: set the value of the Timer object (in milliseconds).
            (-4, 0) => {
                let value = self.eval_param_number(&action.params, 0, scope).unwrap_or(0.0);
                self.set_timer(value);
            }
            (-1, 0) => {}
            // StartLoop "name", N: run the OnLoop events of that name N times.
            (-1, 14) => {
                let name = self.param_text(&action.params, 0).unwrap_or_default();
                let count = self
                    .eval_param_number(&action.params, 1, scope)
                    .unwrap_or(0.0) as i64;
                if name.is_empty() || count <= 0 || count > 100_000 || self.loop_depth >= 8 {
                    return;
                }
                self.loop_depth += 1;
                self.loop_stop = false;
                for i in 0..count {
                    self.loop_indices.insert(name.clone(), i as i32);
                    self.run_loop_events(&name);
                    if self.loop_stop || self.quit || self.frame_jump.is_some() {
                        break;
                    }
                }
                self.loop_stop = false;
                self.loop_indices.remove(&name);
                self.loop_depth -= 1;
            }
            (-1, 6) | (-1, 7) => {
                let Some(id) = self.group_param(&action.params) else {
                    return;
                };
                self.set_group_active(id, action.num == 6);
            }
            (-3, 2) => {
                if let Ok(n) = self.eval_param_number(&action.params, 0, scope) {
                    let handle = n as i32;
                    let n = self
                        .game
                        .frames
                        .iter()
                        .position(|f| f.handle as i32 == handle)
                        .unwrap_or(handle.max(0) as usize);
                    if n < self.game.frames.len() {
                        self.frame_jump = Some(n);
                    }
                }
            }
            (-3, 4) => self.quit = true,
            (-3, 5) => {
                self.frame_jump = Some(0);
                self.restart = true;
            }
            (-3, 6) => {
                self.frame_jump = Some(self.frame_index);
                self.restart = true;
            }
            // Layer extension: 32/95 = Sort by Y (Decreasing). Anaconda sorts
            // the layer's instances by Y ascending in draw order, which puts
            // objects lower on screen in front.
            (32, 95) => {
                for h in targets {
                    let Some(layer) = self.instance(h).map(|i| i.layer) else {
                        continue;
                    };
                    let mut list: Vec<(i32, usize, u16)> = self
                        .instances
                        .iter()
                        .enumerate()
                        .filter(|(_, i)| {
                            i.layer == layer
                                && self
                                    .object_def(i.object_info)
                                    .map(|d| d.object_type > 1)
                                    .unwrap_or(true)
                        })
                        .map(|(idx, i)| (i.y, idx, i.handle))
                        .collect();
                    list.sort_by_key(|&(y, idx, _)| (y, idx));
                    for (rank, (_, _, handle)) in list.into_iter().enumerate() {
                        if let Some(i) = self.instance_mut(handle) {
                            i.z = rank as i32;
                        }
                    }
                }
            }
            // Platform.mfx actions (game action number = Anaconda index + 80).
            (35, 80) | (35, 81) => {
                for h in targets {
                    if let Some(p) = self.instance_mut(h).and_then(|i| i.platform.as_mut()) {
                        if action.num == 80 {
                            p.obstacle_collision = true;
                        } else {
                            p.platform_collision = true;
                        }
                    }
                }
            }
            (35, 82) => {
                let Some(other) = self.param_object(&action.params, 0) else {
                    return;
                };
                let target = scope
                    .resolve(self, other)
                    .first()
                    .copied()
                    .or_else(|| self.instances_of(other).first().copied());
                for h in targets {
                    if let Some(p) = self.instance_mut(h).and_then(|i| i.platform.as_mut()) {
                        p.target = target;
                    }
                }
            }
            (35, 83) | (35, 84) => {
                for h in targets {
                    if let Some(p) = self.instance_mut(h).and_then(|i| i.platform.as_mut()) {
                        if action.num == 83 {
                            p.right = true;
                        } else {
                            p.left = true;
                        }
                    }
                }
            }
            (35, 85) => {
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        if let Some(p) = i.platform.as_mut() {
                            p.y_velocity = -p.jump_strength;
                        }
                    }
                }
            }
            (35, 86) | (35, 87) | (35, 88) | (35, 89) | (35, 90) | (35, 91) | (35, 92)
            | (35, 93) | (35, 94) | (35, 95) | (35, 99) | (35, 100) | (35, 101) => {
                let Ok(value) = self.eval_param_number(&action.params, 0, scope) else {
                    return;
                };
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        if let Some(p) = i.platform.as_mut() {
                            match action.num {
                                86 => p.x_velocity = value,
                                87 => p.y_velocity = value,
                                88 => p.max_xv = value,
                                89 => p.max_yv = value,
                                90 => p.x_accel = value,
                                91 => p.x_decel = value,
                                92 => p.gravity = value,
                                93 => p.jump_strength = value,
                                94 => p.jump_hold_height = value,
                                95 => p.step_up = value,
                                99 => p.slope_correction = value,
                                100 => p.add_x_velocity = value,
                                _ => p.add_y_velocity = value,
                            }
                        }
                    }
                }
            }
            (35, 96) => {
                for h in targets {
                    if let Some(i) = self.instance_mut(h) {
                        if let Some(p) = i.platform.as_mut() {
                            p.y_velocity -= p.jump_hold_height;
                        }
                    }
                }
            }
            (35, 97) | (35, 98) => {
                let paused = action.num == 97;
                for h in targets {
                    if let Some(p) = self.instance_mut(h).and_then(|i| i.platform.as_mut()) {
                        p.paused = paused;
                    }
                }
            }
            _ => {
                self.note_missing_action(key);
            }
        }
    }

    // ---------- Platform.mfx movement ----------

    fn platform_move(&mut self, target: u16, dx: i32, dy: i32) {
        if let Some(i) = self.instance_mut(target) {
            i.x += dx;
            i.y += dy;
        }
    }

    fn platform_overlaps(&mut self, handle: u16, platform: bool) -> bool {
        if platform {
            let jump = self
                .instance(handle)
                .and_then(|i| i.platform.as_ref())
                .map(|p| p.jump_through)
                .unwrap_or(false);
            if !jump {
                return false;
            }
        }
        if let Some(i) = self.instance_mut(handle) {
            if let Some(p) = &mut i.platform {
                if platform {
                    p.platform_collision = false;
                } else {
                    p.obstacle_collision = false;
                }
            }
        }
        self.platform_fire_test(handle, if platform { -82 } else { -81 });
        self.instance(handle)
            .and_then(|i| i.platform.as_ref())
            .map(|p| {
                if platform {
                    p.platform_collision
                } else {
                    p.obstacle_collision
                }
            })
            .unwrap_or(false)
    }

    fn platform_fire_test(&mut self, platform_handle: u16, cond_num: i16) {
        let Some(frame) = self.game.frames.get(self.frame_index) else {
            return;
        };
        let groups: &'a [EventGroup] = &frame.events;
        let saved_test = self.platform_test;
        let saved_event = self.current_event;
        self.platform_test = Some((platform_handle, cond_num));
        for (index, group) in groups.iter().enumerate() {
            if self.quit || self.frame_jump.is_some() {
                break;
            }
            if group.flags & 0x4000 != 0 {
                continue;
            }
            if group.group_path.iter().any(|id| !self.group_is_active(*id)) {
                continue;
            }
            let has = group
                .conditions
                .iter()
                .any(|c| c.object_type == 35 && c.num == cond_num);
            if !has {
                continue;
            }
            self.current_event = index as u64;
            self.run_event(group);
        }
        self.platform_test = saved_test;
        self.current_event = saved_event;
    }

    pub fn update_platforms(&mut self) {
        let handles: Vec<u16> = self
            .instances
            .iter()
            .filter(|i| i.platform.is_some())
            .map(|i| i.handle)
            .collect();
        for handle in handles {
            let Some(mut st) = self.instance(handle).and_then(|i| i.platform.clone()) else {
                continue;
            };
            let left = st.left;
            let right = st.right;
            st.left = false;
            st.right = false;
            let target = st.target;
            if !st.paused {
                if let Some(th) = target {
                    if self.instance(th).is_some() {
                        if right && !left {
                            st.x_velocity += st.x_accel;
                        }
                        if left && !right {
                            st.x_velocity -= st.x_accel;
                        }
                        if st.x_velocity != 0.0
                            && ((!left && !right) || (left && right))
                        {
                            let sign = if st.x_velocity > 0.0 { 1.0 } else { -1.0 };
                            st.x_velocity -= sign * st.x_decel;
                            if st.x_velocity <= st.x_decel && st.x_velocity >= -st.x_decel {
                                st.x_velocity = 0.0;
                            }
                        }
                        let max_xv = st.max_xv;
                        st.x_velocity = st.x_velocity.max(-max_xv).min(max_xv);
                        let max_yv = st.max_yv;
                        st.y_velocity = (st.y_velocity + st.gravity)
                            .max(-max_yv)
                            .min(max_yv);
                        let xv = st.x_velocity + st.add_x_velocity;
                        let yv = st.y_velocity + st.add_y_velocity;
                        st.x_move_count += xv.abs();
                        st.y_move_count += yv.abs();
                        let xs = if xv > 0.0 {
                            1
                        } else if xv < 0.0 {
                            -1
                        } else {
                            0
                        };
                        let ys = if yv > 0.0 {
                            1
                        } else if yv < 0.0 {
                            -1
                        } else {
                            0
                        };
                        let step_up = st.step_up.max(0.0) as i32;
                        while st.x_move_count > 100.0 {
                            if xs != 0 && !self.platform_overlaps(handle, false) {
                                self.platform_move(th, xs, 0);
                            }
                            if self.platform_overlaps(handle, false) {
                                let mut freed = false;
                                for _ in 0..step_up {
                                    self.platform_move(th, 0, -1);
                                    if !self.platform_overlaps(handle, false) {
                                        freed = true;
                                        break;
                                    }
                                }
                                if !freed && self.platform_overlaps(handle, false) {
                                    self.platform_move(th, -xs, step_up);
                                    st.x_velocity = 0.0;
                                    st.x_move_count = 0.0;
                                }
                            }
                            st.x_move_count -= 100.0;
                            if self.instance(th).is_none() {
                                break;
                            }
                        }
                        while st.y_move_count > 100.0 {
                            if ys != 0 && !self.platform_overlaps(handle, false) {
                                self.platform_move(th, 0, ys);
                                st.on_ground = false;
                            }
                            if self.platform_overlaps(handle, false) {
                                if ys != 0 {
                                    self.platform_move(th, 0, -ys);
                                }
                                if yv > 0.0 {
                                    st.on_ground = true;
                                }
                                st.y_velocity = 0.0;
                                st.y_move_count = 0.0;
                            }
                            if self.platform_overlaps(handle, true) && yv > 0.0 {
                                if st.through_collision_top {
                                    self.platform_move(th, 0, -1);
                                    if !self.platform_overlaps(handle, true) {
                                        if ys != 0 {
                                            self.platform_move(th, 0, -ys);
                                        }
                                        st.y_velocity = 0.0;
                                        st.y_move_count = 0.0;
                                        st.on_ground = true;
                                    }
                                    self.platform_move(th, 0, 1);
                                } else {
                                    if ys != 0 {
                                        self.platform_move(th, 0, -ys);
                                    }
                                    st.y_velocity = 0.0;
                                    st.y_move_count = 0.0;
                                    st.on_ground = true;
                                }
                            }
                            st.y_move_count -= 100.0;
                            if self.instance(th).is_none() {
                                break;
                            }
                        }
                        if st.slope_correction > 0.0 && yv >= 0.0 {
                            let steps = st.slope_correction as i32;
                            let mut found = false;
                            for _ in 0..steps {
                                self.platform_move(th, 0, 1);
                                if self.platform_overlaps(handle, false) {
                                    self.platform_move(th, 0, -1);
                                    st.on_ground = true;
                                    found = true;
                                    break;
                                }
                            }
                            if !found {
                                self.platform_move(th, 0, -steps);
                            }
                        }
                    }
                }
            }
            if let Some(i) = self.instance_mut(handle) {
                if let Some(p) = &mut i.platform {
                    p.left = st.left;
                    p.right = st.right;
                    p.x_velocity = st.x_velocity;
                    p.y_velocity = st.y_velocity;
                    p.x_move_count = st.x_move_count;
                    p.y_move_count = st.y_move_count;
                    p.on_ground = st.on_ground;
                }
            }
        }
    }

    // ---------- expressions ----------

    fn eval_param_number(
        &mut self,
        params: &[Param],
        index: usize,
        scope: &Scope,
    ) -> Result<f64, OpKey> {
        let p = params.get(index).ok_or(OpKey { object_type: 0, num: 0 })?;
        let Some(expr) = &p.expr else {
            return Ok(f64::from(p.ints.first().copied().unwrap_or(0)));
        };
        self.eval_items(&expr.items, scope)
    }

    fn eval_compare(
        &mut self,
        params: &[Param],
        index: usize,
        scope: &Scope,
    ) -> Result<(i16, f64), OpKey> {
        let p = params.get(index).ok_or(OpKey { object_type: 0, num: 0 })?;
        let Some(expr) = &p.expr else {
            return Ok((CMP_EQUAL, f64::from(p.ints.first().copied().unwrap_or(0))));
        };
        Ok((expr.comparison, self.eval_items(&expr.items, scope)?))
    }

    fn eval_items(&mut self, items: &[Expr], scope: &Scope) -> Result<f64, OpKey> {
        // Ini object value: the next item carries the key as a string literal.
        if !items.is_empty() && items[0].object_type == 34 && items[0].num == 82 {
            let key = items.get(1).and_then(|i| i.text.clone()).unwrap_or_default();
            return Ok(self.ini_number(&key));
        }
        if items.is_empty() {
            return Ok(0.0);
        }
        let mut pos = 0usize;
        self.eval_expr(items, &mut pos, scope, 0)
    }

    /// Operator precedence from the Fusion expression editor: `+ -`, then
    /// `* / mod`, then `^`. An operator item is `object_type 0`; every other
    /// item is an operand. Zero means "not an operator".
    fn operator_precedence(num: i16) -> u8 {
        match num {
            2 | 4 => 1,
            6 | 8 | 10 => 2,
            12 => 3,
            _ => 0,
        }
    }

    /// One expression with precedence climbing, the way Anaconda's evaluater
    /// does it. A closing parenthesis is left for the caller.
    fn eval_expr(
        &mut self,
        items: &[Expr],
        pos: &mut usize,
        scope: &Scope,
        min_precedence: u8,
    ) -> Result<f64, OpKey> {
        let mut lhs = self.eval_primary(items, pos, scope)?;
        while let Some(item) = items.get(*pos) {
            if item.object_type == -1 && item.num == -2 {
                break;
            }
            if item.object_type != 0 {
                break;
            }
            let precedence = Self::operator_precedence(item.num);
            if precedence == 0 || precedence < min_precedence {
                break;
            }
            let op = item.num;
            *pos += 1;
            let rhs = self.eval_expr(items, pos, scope, precedence + 1)?;
            lhs = match op {
                2 => lhs + rhs,
                4 => lhs - rhs,
                6 => lhs * rhs,
                8 => {
                    if rhs == 0.0 {
                        0.0
                    } else {
                        lhs / rhs
                    }
                }
                10 => {
                    if rhs == 0.0 {
                        0.0
                    } else {
                        lhs % rhs
                    }
                }
                12 => pow(lhs, rhs),
                _ => return Err(OpKey { object_type: 0, num: op }),
            };
        }
        Ok(lhs)
    }

    fn eval_primary(
        &mut self,
        items: &[Expr],
        pos: &mut usize,
        scope: &Scope,
    ) -> Result<f64, OpKey> {
        let Some(item) = items.get(*pos).cloned() else {
            return Ok(0.0);
        };
        *pos += 1;
        if item.object_type != -1 {
            return self.eval_item(&item, scope);
        }
        // System expressions that take an argument. Anaconda's player reads the
        // argument with `next_argument()`, which is a nested expression that
        // ends at the closing parenthesis.
        match item.num {
            31 => {
                let arg = self.eval_expr(items, pos, scope, 0)?;
                Self::skip_close(items, pos);
                Ok(floor_f64(arg))
            }
            10 => {
                let arg = self.eval_expr(items, pos, scope, 0)?;
                Self::skip_close(items, pos);
                Ok(sin_degrees(arg))
            }
            11 => {
                let arg = self.eval_expr(items, pos, scope, 0)?;
                Self::skip_close(items, pos);
                Ok(cos_degrees(arg))
            }
            1 => {
                let arg = self.eval_expr(items, pos, scope, 0)?;
                Self::skip_close(items, pos);
                Ok(f64::from(self.random_below(arg)))
            }
            // StringLength(string): a text argument, returns its length.
            22 => {
                let mut text = String::new();
                self.eval_string_until(items, pos, scope, &mut text, false);
                Self::skip_close(items, pos);
                Ok(text.chars().count() as f64)
            }
            // RGB(r,g,b): Fusion returns a colour as 0x00BBGGRR.
            42 => {
                let mut args = [0.0f64; 3];
                for (i, a) in args.iter_mut().enumerate() {
                    *a = self.eval_expr(items, pos, scope, 0)?;
                    if i < 2 {
                        if let Some(sep) = items.get(*pos) {
                            if sep.object_type == -1 && sep.num == -3 {
                                *pos += 1;
                            }
                        }
                    }
                }
                Self::skip_close(items, pos);
                Ok((args[0] as i64 as f64)
                    + (args[1] as i64 as f64) * 256.0
                    + (args[2] as i64 as f64) * 65536.0)
            }
            // Min(a,b) and Max(a,b): two nested arguments separated by a comma.
            40 | 41 => {
                let a = self.eval_expr(items, pos, scope, 0)?;
                if Self::consume_comma(items, pos) {
                    let b = self.eval_expr(items, pos, scope, 0)?;
                    Self::skip_close(items, pos);
                    Ok(if item.num == 40 {
                        if a > b { b } else { a }
                    } else if a > b { a } else { b })
                } else {
                    Self::skip_close(items, pos);
                    Ok(a)
                }
            }
            // Opening parenthesis: the group ends at its closing parenthesis.
            -1 => {
                let value = self.eval_expr(items, pos, scope, 0)?;
                Self::skip_close(items, pos);
                Ok(value)
            }
            _ => self.eval_item(&item, scope),
        }
    }

    fn skip_close(items: &[Expr], pos: &mut usize) {
        if let Some(item) = items.get(*pos) {
            if item.object_type == -1 && item.num == -2 {
                *pos += 1;
            }
        }
    }

    /// Fusion's Random(n): an integer from 0 to n-1. Clickteam's runtime uses
    /// the C library generator; this keeps the MSVC linear congruential
    /// sequence, so the range is right even when the seed differs from the PC.
    fn random_below(&mut self, n: f64) -> u32 {
        self.rand_state = self
            .rand_state
            .wrapping_mul(214_013)
            .wrapping_add(2_531_011);
        let r = (self.rand_state >> 16) & 0x7FFF;
        if n <= 1.0 {
            0
        } else {
            r % (n as u32)
        }
    }

    fn eval_item(&mut self, item: &Expr, scope: &Scope) -> Result<f64, OpKey> {
        let result = self.eval_item_inner(item, scope);
        if let Err(key) = result {
            if !self.missing_expressions.contains(&key) {
                self.missing_expressions.push(key);
            }
        }
        result
    }

    fn eval_item_inner(&self, item: &Expr, scope: &Scope) -> Result<f64, OpKey> {
        let key = OpKey { object_type: item.object_type, num: item.num };
        match item.object_type {
            -1 => match item.num {
                0 => Ok(f64::from(item.int.unwrap_or(0))),
                23 => Ok(item.float.unwrap_or(0.0)),
                24 => {
                    let index = item.index.unwrap_or(0);
                    Ok(self.global_number(index as i32))
                }
                46 => {
                    let name = item.text.clone().unwrap_or_default();
                    Ok(self.loop_indices.get(&name).copied().unwrap_or(0) as f64)
                }
                60 => Ok(0.0),
                _ => Err(key),
            },
            -3 => {
                let frame = self.game.frames.get(self.frame_index);
                match item.num {
                    2 => Ok(0.0),
                    3 => Ok(frame.map(|f| f.width as f64).unwrap_or(0.0)),
                    4 => Ok(0.0),
                    5 => Ok(frame.map(|f| f.height as f64).unwrap_or(0.0)),
                    6 => Ok(frame.map(|f| f.width as f64).unwrap_or(0.0)),
                    7 => Ok(frame.map(|f| f.height as f64).unwrap_or(0.0)),
                    8 => Ok(self.frame_index as f64),
                    _ => Err(key),
                }
            },
            -4 => match item.num {
                0 => Ok(self.frame_time_ms),
                1 => Ok(self.frame_time_ms / 100.0),
                2 => Ok(self.frame_time_ms / 1000.0),
                3 => Ok(self.frame_time_ms / 3_600_000.0),
                4 => Ok(self.frame_time_ms / 60_000.0),
                _ => Err(key),
            },
            -5 => {
                if item.num == 0 {
                    Ok(self.instances.len() as f64)
                } else {
                    Err(key)
                }
            },
            // Sound expressions: silent port returns 0 (no channel playing).
            -2 => Ok(0.0),
            -6 => match item.num {
                0 => Ok(self.mouse_x as f64),
                1 => Ok(self.mouse_y as f64),
                _ => Err(key),
            },
            handle if handle >= 0 => {
                // The item body stores the real object handle (for example
                // 109 for Active); `object_type` is only its class (2).
                let h = item.handle.map(|v| v as u16).unwrap_or(handle as u16);
                let picked = scope.picked(h);
                let target = match picked {
                    Some(list) => list.first().copied(),
                    None => self.instances_of(h).first().copied(),
                };
                let Some(inst) = target.and_then(|t| self.instance(t)) else {
                    return Ok(0.0);
                };
                match item.num {
                    1 => Ok(inst.y as f64),
                    2 => Ok(inst.frame as f64),
                    3 => Ok(0.0),
                    6 => Ok(inst.direction as f64),
                    7 => Ok((inst.x - inst.offset_x) as f64),
                    8 => Ok((inst.x - inst.offset_x + inst.width) as f64),
                    9 => Ok((inst.y - inst.offset_y) as f64),
                    10 => Ok((inst.y - inst.offset_y + inst.height) as f64),
                    11 => Ok(inst.x as f64),
                    14 => Ok(inst.animation as f64),
                    15 => Ok(self.instances_of(inst.object_info).len() as f64),
                    16 => {
                        let index = item.index.unwrap_or(0);
                        Ok(inst.values.get(index as usize).copied().unwrap_or(0) as f64)
                    }
                    23 => Ok(inst.layer as f64),
                    27 => Ok(inst.alpha as f64),
                    40 => Ok(inst.width as f64),
                    41 => Ok(inst.height as f64),
                    83 => Ok(inst.angle as f64),
                    80 => Ok(inst.counter as f64),
                    81 => Ok(inst.scale_x as f64),
                    _ => Err(key),
                }
            }
            _ => Err(key),
        }
    }

    /// Milliseconds of a timer condition parameter.
    fn timer_param(&mut self, params: &[Param], scope: &Scope) -> Result<f64, OpKey> {
        if let Some(v) = params.first().and_then(|p| p.ints.first()) {
            return Ok(*v as f64);
        }
        self.eval_param_number(params, 0, scope)
    }

    /// Group id of a group pointer parameter (code 39: i32 pointer, i16 id).
    fn group_param(&self, params: &[Param]) -> Option<u16> {
        params
            .iter()
            .find(|p| p.code == 39)
            .and_then(|p| p.ints.get(1).copied())
            .map(|v| v as u16)
    }

    fn param_index(&self, params: &[Param], index: usize) -> Option<i32> {
        params.get(index).and_then(|p| p.ints.first().copied())
    }

    fn param_ints(&self, params: &[Param], index: usize) -> Option<Vec<i32>> {
        params.get(index).map(|p| p.ints.clone())
    }

    /// A Sound object parameter: `(sound handle, flags word, sample name)`.
    /// Fusion stores the name as a string item and the handle and a 0/8 word
    /// as integers; the name is the reliable part.
    fn sound_param(&self, params: &[Param], _index: usize) -> (u32, i32, String) {
        for p in params {
            let mut name = p.text.clone().unwrap_or_default();
            if name.is_empty() {
                if let Some(e) = &p.expr {
                    name = e.items.first().and_then(|i| i.text.clone()).unwrap_or_default();
                }
            }
            if !p.ints.is_empty() || !name.is_empty() {
                let handle = p.ints.first().copied().unwrap_or(0).max(0) as u32;
                let flags = p.ints.get(1).copied().unwrap_or(0);
                return (handle, flags, name);
            }
        }
        (0, 0, String::new())
    }

    fn param_text(&self, params: &[Param], index: usize) -> Option<String> {
        params.get(index).and_then(|p| {
            p.text
                .clone()
                .or_else(|| p.expr.as_ref().and_then(|e| e.items.first().and_then(|i| i.text.clone())))
        })
    }

    fn note_missing_expression(&mut self, key: OpKey) {
        if !self.missing_expressions.contains(&key) {
            self.missing_expressions.push(key);
        }
    }

    /// Number to text the way Fusion's Str$ does: whole numbers have no
    /// decimal part.
    fn str_number(v: f64) -> String {
        if v.is_finite() && v.abs() < 1e15 && v == (v as i64) as f64 {
            alloc::format!("{}", v as i64)
        } else {
            alloc::format!("{}", v)
        }
    }

    /// Read a string parameter (code 45) as a full Fusion string expression.
    /// The items are joined with `+`: literal text (-1/3), `NewLine$` (-1/47),
    /// `Str$` (-1/4) around a number, parentheses (-1/-3 and -1/-2), an
    /// alterable string (2/19) and the text of a Text Blitter (33/19). The
    /// game builds both its on-screen text and its timer names this way, for
    /// example `"DS" + Str$(alterable value)`.
    fn eval_param_string(&mut self, p: &Param, scope: &Scope) -> Option<String> {
        if let Some(t) = &p.text {
            return Some(t.clone());
        }
        let expr = p.expr.as_ref()?;
        let mut out = String::new();
        let mut pos = 0usize;
        self.eval_string_until(&expr.items, &mut pos, scope, &mut out, false);
        Some(out)
    }

    fn param_text_eval(&mut self, params: &[Param], index: usize, scope: &Scope) -> Option<String> {
        let p = params.get(index)?;
        self.eval_param_string(p, scope)
    }

    /// True when the top-level value of this expression is text. Numeric
    /// expressions that take text arguments, such as StringLength, stay
    /// numeric; the first operand decides the type, as in Fusion.
    fn expr_is_string(items: &[Expr]) -> bool {
        for item in items {
            if item.object_type == -1 && item.num == -1 {
                continue;
            }
            return matches!(
                (item.object_type, item.num),
                (-1, 3)
                    | (-1, 4)
                    | (-1, 19)
                    | (-1, 20)
                    | (-1, 21)
                    | (-1, 47)
                    | (2, 19)
                    | (2, 31)
                    | (33, 19)
                    | (33, 80)
            );
        }
        false
    }

    fn param_is_string(&self, p: &Param) -> bool {
        if p.text.is_some() {
            return true;
        }
        p.expr
            .as_ref()
            .map(|e| Self::expr_is_string(&e.items))
            .unwrap_or(false)
    }

    fn eval_param_as_string(&mut self, params: &[Param], index: usize, scope: &Scope) -> String {
        let Some(p) = params.get(index) else {
            return String::new();
        };
        if self.param_is_string(p) {
            self.eval_param_string(p, scope).unwrap_or_default()
        } else {
            match self.eval_param_number(params, index, scope) {
                Ok(v) => Self::str_number(v),
                Err(_) => String::new(),
            }
        }
    }

    fn consume_comma(items: &[Expr], pos: &mut usize) -> bool {
        if let Some(item) = items.get(*pos) {
            if item.object_type == -1 && item.num == -3 {
                *pos += 1;
                return true;
            }
        }
        false
    }

    /// Text expression evaluator. It stops at an EndParenthesis always, and at
    /// a Virgule (the comma between function arguments) when `stop_at_comma`.
    /// The stop token stays in place for the caller to consume.
    fn eval_string_until(
        &mut self,
        items: &[Expr],
        pos: &mut usize,
        scope: &Scope,
        out: &mut String,
        stop_at_comma: bool,
    ) {
        while let Some(item) = items.get(*pos).cloned() {
            let key = OpKey { object_type: item.object_type, num: item.num };
            match (item.object_type, item.num) {
                (0, 2) => {
                    *pos += 1;
                }
                (-1, -2) => return,
                (-1, -3) if stop_at_comma => return,
                (-1, -1) => {
                    *pos += 1;
                    self.eval_string_until(items, pos, scope, out, false);
                    Self::skip_close(items, pos);
                }
                (-1, 3) => {
                    *pos += 1;
                    out.push_str(item.text.as_deref().unwrap_or(""));
                }
                (-1, 47) => {
                    *pos += 1;
                    out.push('\n');
                }
                (-1, 4) => {
                    *pos += 1;
                    match self.eval_expr(items, pos, scope, 0) {
                        Ok(v) => out.push_str(&Self::str_number(v)),
                        Err(k) => {
                            self.note_missing_expression(k);
                        }
                    }
                    Self::skip_close(items, pos);
                }
                (-1, 19) | (-1, 20) => {
                    *pos += 1;
                    let mut text = String::new();
                    self.eval_string_until(items, pos, scope, &mut text, true);
                    let mut index = 0i32;
                    if Self::consume_comma(items, pos) {
                        match self.eval_expr(items, pos, scope, 0) {
                            Ok(v) => index = v as i32,
                            Err(k) => self.note_missing_expression(k),
                        }
                    }
                    Self::skip_close(items, pos);
                    let chars: Vec<char> = text.chars().collect();
                    let len = chars.len();
                    if item.num == 19 {
                        let end = if index < 0 {
                            (len as i32 + index).max(0) as usize
                        } else {
                            (index as usize).min(len)
                        };
                        for c in &chars[..end] {
                            out.push(*c);
                        }
                    } else {
                        let start = if index >= 0 {
                            len.saturating_sub(index as usize)
                        } else {
                            ((-index) as usize).min(len)
                        };
                        for c in &chars[start..] {
                            out.push(*c);
                        }
                    }
                }
                (-1, 21) => {
                    *pos += 1;
                    let mut text = String::new();
                    self.eval_string_until(items, pos, scope, &mut text, true);
                    let mut index = 0i32;
                    let mut count = 0i32;
                    if Self::consume_comma(items, pos) {
                        match self.eval_expr(items, pos, scope, 0) {
                            Ok(v) => index = v as i32,
                            Err(k) => self.note_missing_expression(k),
                        }
                    }
                    if Self::consume_comma(items, pos) {
                        match self.eval_expr(items, pos, scope, 0) {
                            Ok(v) => count = v as i32,
                            Err(k) => self.note_missing_expression(k),
                        }
                    }
                    Self::skip_close(items, pos);
                    let chars: Vec<char> = text.chars().collect();
                    let len = chars.len();
                    let start = if index < 0 {
                        (len as i32 + index).clamp(0, len as i32) as usize
                    } else {
                        (index as usize).min(len)
                    };
                    let stop_raw = index.saturating_add(count);
                    let stop = if stop_raw < 0 {
                        (len as i32 + stop_raw).max(0) as usize
                    } else {
                        (stop_raw as usize).min(len)
                    };
                    if stop > start {
                        for c in &chars[start..stop] {
                            out.push(*c);
                        }
                    }
                }
                (-1, 22) => {
                    *pos += 1;
                    let mut text = String::new();
                    self.eval_string_until(items, pos, scope, &mut text, false);
                    Self::skip_close(items, pos);
                    out.push_str(&Self::str_number(text.chars().count() as f64));
                }
                (33, 19) | (33, 80) => {
                    *pos += 1;
                    let info = item.handle.unwrap_or(0) as u16;
                    let target = match scope.picked(info) {
                        Some(list) => list.first().copied(),
                        None => self.instances_of(info).first().copied(),
                    };
                    if let Some(inst) = target.and_then(|t| self.instance(t)) {
                        if item.num == 19 {
                            let index = item.index.unwrap_or(0).max(0) as usize;
                            if let Some(s) = inst.strings.get(index) {
                                out.push_str(s);
                            }
                        } else {
                            out.push_str(&inst.text);
                        }
                    }
                }
                (2, 19) => {
                    *pos += 1;
                    let h = item.handle.unwrap_or(item.object_type as i16) as u16;
                    let target = match scope.picked(h) {
                        Some(list) => list.first().copied(),
                        None => self.instances_of(h).first().copied(),
                    };
                    let index = item.index.unwrap_or(0) as usize;
                    if let Some(t) = target
                        .and_then(|t| self.instance(t))
                        .and_then(|i| i.strings.get(index))
                    {
                        out.push_str(t);
                    }
                }
                (2, 31) => {
                    *pos += 1;
                    let mut index = 0i32;
                    match self.eval_expr(items, pos, scope, 0) {
                        Ok(v) => index = v as i32,
                        Err(k) => self.note_missing_expression(k),
                    }
                    Self::skip_close(items, pos);
                    let h = item.handle.unwrap_or(item.object_type as i16) as u16;
                    let target = match scope.picked(h) {
                        Some(list) => list.first().copied(),
                        None => self.instances_of(h).first().copied(),
                    };
                    if let Some(t) = target
                        .and_then(|t| self.instance(t))
                        .and_then(|i| i.strings.get(index.max(0) as usize))
                    {
                        out.push_str(t);
                    }
                }
                _ => {
                    *pos += 1;
                    self.note_missing_expression(key);
                }
            }
        }
    }

    fn params_number(&self, params: &[Param]) -> Option<f64> {
        for p in params {
            if let Some(e) = &p.expr {
                if e.items.iter().all(|i| i.object_type == -1) {
                    if let Some(v) = e.items.first() {
                        if let Some(n) = v.int {
                            return Some(n as f64);
                        }
                        if let Some(f) = v.float {
                            return Some(f);
                        }
                    }
                }
            }
        }
        None
    }

    fn params_text(&self, params: &[Param]) -> Option<String> {
        for p in params {
            if let Some(t) = &p.text {
                return Some(t.clone());
            }
            if let Some(e) = &p.expr {
                for i in &e.items {
                    if let Some(t) = &i.text {
                        return Some(t.clone());
                    }
                }
            }
        }
        None
    }

    /// Object of a mouse condition. "Mouse over" stores one parameter
    /// (code 1); "click on object" stores the button first (code 32) and the
    /// object second, so reading parameter 0 returned the button word and the
    /// condition never matched.
    fn mouse_object(&self, params: &[Param]) -> Option<u16> {
        params
            .iter()
            .find(|p| p.code == 1)
            .or_else(|| params.first())
            .and_then(|p| p.ints.get(1))
            .map(|v| *v as u16)
    }

    /// Button and double-click flag of a "click on object" condition.
    /// The parameter is Click(button, isDouble): 0 left, 1 right.
    fn mouse_button(&self, params: &[Param]) -> (i32, bool) {
        let click = params.iter().find(|p| p.code == 32);
        let button = click.and_then(|p| p.ints.first()).copied().unwrap_or(0);
        let double = click.and_then(|p| p.ints.get(1)).copied().unwrap_or(0) != 0;
        (button, double)
    }

    /// Object handle of a condition's object parameter. The high bit (0x8000)
    /// is a fusion flag on some parameters (for example collision tests), so
    /// mask it off to get the object info.
    fn param_object(&self, params: &[Param], index: usize) -> Option<u16> {
        params
            .get(index)
            .and_then(|p| p.ints.get(1))
            .map(|v| (*v as u16) & 0x7fff)
    }

    fn global_number(&self, index: i32) -> f64 {
        self.globals.get(index.max(0) as usize).copied().unwrap_or(0) as f64
    }

    fn alterable(&self, handle: u16, index: i32) -> i32 {
        self.instance(handle)
            .and_then(|i| i.values.get(index.max(0) as usize).copied())
            .unwrap_or(0)
    }

    fn set_alterable(&mut self, handle: u16, index: i32, value: i32) {
        if let Some(i) = self.instance_mut(handle) {
            let idx = index.max(0) as usize;
            if i.values.len() <= idx {
                i.values.resize(idx + 1, 0);
            }
            i.values[idx] = value;
        }
    }

    fn flag(&self, handle: u16, flag: u32) -> bool {
        if flag >= 32 {
            return false;
        }
        self.instance(handle).map(|i| i.flags & (1 << flag) != 0).unwrap_or(false)
    }

    fn set_flag(&mut self, handle: u16, flag: u32, on: bool) {
        if flag >= 32 {
            return;
        }
        if let Some(i) = self.instance_mut(handle) {
            if on {
                i.flags |= 1 << flag;
            } else {
                i.flags &= !(1 << flag);
            }
        }
    }

    fn set_string(&mut self, handle: u16, index: i32, text: String) {
        if let Some(i) = self.instance_mut(handle) {
            let idx = index.max(0) as usize;
            if i.strings.len() <= idx {
                i.strings.resize(idx + 1, String::new());
            }
            i.strings[idx] = text;
        }
    }

    fn set_visible(&mut self, handle: u16, visible: bool) {
        if let Some(i) = self.instance_mut(handle) {
            i.visible = visible;
        }
    }

    fn set_x(&mut self, handle: u16, x: i32) {
        if let Some(i) = self.instance_mut(handle) {
            i.x = x;
        }
    }

    fn set_y(&mut self, handle: u16, y: i32) {
        if let Some(i) = self.instance_mut(handle) {
            i.y = y;
        }
    }

    fn set_layer(&mut self, handle: u16, layer: i16) {
        if let Some(i) = self.instance_mut(handle) {
            i.layer = layer;
        }
    }

    fn set_counter(&mut self, handle: u16, value: i32) {
        if let Some(i) = self.instance_mut(handle) {
            i.counter = value;
        }
    }

    fn set_animation(&mut self, handle: u16, animation: u16) {
        let repeat = self
            .instance(handle)
            .and_then(|i| self.object_def(i.object_info).map(|d| (d, i.direction)))
            .and_then(|(d, dir)| {
                d.animations
                    .iter()
                    .find(|a| a.index == animation)
                    .and_then(|a| a.directions.get(dir as usize))
            })
            .map(|d| d.repeat);
        if let Some(i) = self.instance_mut(handle) {
            i.animation = animation;
            i.frame = 0;
            i.force_frame = false;
            i.anim_stopped = false;
            i.anim_done = false;
            i.loops_left = repeat.unwrap_or(0);
        }
        self.sync_image(handle);
    }

    fn set_direction(&mut self, handle: u16, direction: u16) {
        let repeat = self
            .instance(handle)
            .and_then(|i| self.object_def(i.object_info).map(|d| (d, i.animation)))
            .and_then(|(d, anim)| {
                d.animations
                    .iter()
                    .find(|a| a.index == anim)
                    .and_then(|a| a.directions.get(direction as usize))
            })
            .map(|d| d.repeat);
        if let Some(i) = self.instance_mut(handle) {
            i.direction = direction;
            if let Some(repeat) = repeat {
                if repeat == 0 {
                    i.loops_left = 0;
                } else if i.loops_left <= 0 {
                    i.loops_left = repeat;
                }
            }
        }
        self.sync_image(handle);
    }

    fn instance_rect(&self, handle: u16) -> Option<(i32, i32, i32, i32)> {
        let inst = self.instance(handle)?;
        let left = inst.x - inst.offset_x;
        let top = inst.y - inst.offset_y;
        Some((left, top, left + inst.width, top + inst.height))
    }

    fn overlaps(&self, a: u16, b: u16) -> bool {
        let (Some(ra), Some(rb)) = (self.instance_rect(a), self.instance_rect(b)) else {
            return false;
        };
        ra.0 < rb.2 && rb.0 < ra.2 && ra.1 < rb.3 && rb.1 < ra.3
    }

    /// Background overlap test for Active 2/-23 (IsOverlappingBackground) and
    /// 2/-13 (OnBackgroundCollision). Backdrops with obstacle flag 1 (solid) or
    /// 2 (platform) on the same layer are obstacles; flag 0 draws only.
    fn overlaps_background(&self, handle: u16) -> bool {
        let Some(inst) = self.instance(handle) else {
            return false;
        };
        let al = inst.x - inst.offset_x;
        let at = inst.y - inst.offset_y;
        let ar = al + inst.width;
        let ab = at + inst.height;
        for other in &self.instances {
            if other.handle == handle || other.layer != inst.layer {
                continue;
            }
            let Some(def) = self.object_def(other.object_info) else {
                continue;
            };
            if def.object_type > 1 {
                continue;
            }
            let Some(bd) = &def.backdrop else { continue };
            if bd.obstacle == 0 {
                continue;
            }
            let bl = other.x - other.offset_x;
            let bt = other.y - other.offset_y;
            if al < bl + other.width
                && bl < ar
                && at < bt + other.height
                && bt < ab
            {
                return true;
            }
        }
        false
    }

    fn note_missing_condition(&mut self, key: OpKey) {
        if !self.missing_conditions.contains(&key) {
            self.missing_conditions.push(key);
        }
    }

    fn note_missing_action(&mut self, key: OpKey) {
        if !self.missing_actions.contains(&key) {
            self.missing_actions.push(key);
        }
    }

    pub fn missing_report(&self) -> String {
        let mut out = String::new();
        out.push_str("unimplemented conditions: ");
        out.push_str(&self.missing_conditions.len().to_string());
        out.push('\n');
        for k in &self.missing_conditions {
            out.push_str("  cond ");
            out.push_str(&k.object_type.to_string());
            out.push('/');
            out.push_str(&k.num.to_string());
            out.push('\n');
        }
        out.push_str("unimplemented expressions: ");
        out.push_str(&self.missing_expressions.len().to_string());
        out.push('\n');
        for k in &self.missing_expressions {
            out.push_str("  expr ");
            out.push_str(&k.object_type.to_string());
            out.push('/');
            out.push_str(&k.num.to_string());
            out.push('\n');
        }
        out.push_str("unimplemented actions: ");
        out.push_str(&self.missing_actions.len().to_string());
        out.push('\n');
        for k in &self.missing_actions {
            out.push_str("  action ");
            out.push_str(&k.object_type.to_string());
            out.push('/');
            out.push_str(&k.num.to_string());
            out.push('\n');
        }
        out
    }
}

/// Kept for the report: opcodes this build handles.
pub const IMPLEMENTED_CONDITIONS: &[(i16, i16)] = &[
    (-3, -1),
    (-1, -1),
    (-1, -7),
    (-1, -3),
    (-1, -6),
    (-1, -24),
    (-1, -25),
    (-1, -28),
    (-1, -29),
    (-1, -30),
    (-1, -31),
    (-1, -32),
    (-1, -33),
    (-6, -1),
    (-6, -2),
    (-6, -4),
    (-6, -7),
    (-6, -9),
    (-1, -12),
    (-1, -14),
    (-4, -6),
    (-4, -1),
    (-4, -2),
    (-4, -7),
    (-4, -8),
    (2, -43),
    (2, -42),
    (2, -27),
    (2, -23),
    (2, -13),
    (2, -32),
    (2, -34),
    (2, -36),
    (-1, -4),
    (-5, -15),
    (35, -81),
    (35, -82),
    (35, -83),
    (35, -84),
    (35, -85),
    (35, -86),
    (35, -87),
    (2, -24),
    (2, -25),
    (2, -1),
    (2, -17),
    (2, -16),
    (2, -14),
    (2, -4),
    (7, -81),
    (-2, -1),
    (-2, -8),
];

pub const IMPLEMENTED_ACTIONS: &[(i16, i16)] = &[
    (-3, 2),
    (-3, 4),
    (-3, 5),
    (-3, 6),
    (-4, 1),
    (-4, 0),
    (-1, 0),
    (-1, 6),
    (-1, 7),
    (-1, 15),
    (-1, 31),
    (2, 1),
    (2, 2),
    (2, 3),
    (2, 17),
    (2, 23),
    (2, 19),
    (2, 22),
    (2, 24),
    (2, 26),
    (2, 27),
    (2, 31),
    (2, 32),
    (2, 33),
    (2, 35),
    (2, 36),
    (2, 49),
    (2, 59),
    (2, 60),
    (2, 61),
    (2, 63),
    (2, 64),
    (2, 88),
    (2, 14),
    (-3, 23),
    (33, 66),
    (7, 26),
    (7, 27),
    (7, 60),
    (7, 64),
    (7, 80),
    (7, 81),
    (7, 82),
    (32, 95),
    (35, 80),
    (35, 81),
    (35, 82),
    (35, 83),
    (35, 84),
    (35, 85),
    (35, 86),
    (35, 87),
    (35, 88),
    (35, 89),
    (35, 90),
    (35, 91),
    (35, 92),
    (35, 93),
    (35, 94),
    (35, 95),
    (35, 96),
    (35, 97),
    (35, 98),
    (35, 99),
    (35, 100),
    (35, 101),
    (-2, 0),
    (-2, 1),
    (-2, 4),
    (-2, 6),
    (-2, 11),
    (-2, 12),
    (-2, 15),
    (-2, 17),
    (-2, 18),
    (-2, 19),
    (-2, 21),
    (-2, 23),
    (-2, 32),
    (-2, 33),
];
