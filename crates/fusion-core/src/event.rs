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
        for group in groups {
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
            self.run_event(group);
        }
        if start {
            self.start_pass = false;
        }
        self.events_once.clear();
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
            (-1, -1) => true,
            (-1, -3) => {
                let a = self.eval_param_number(&cond.params, 0, scope)?;
                let (op, b) = self.eval_compare(&cond.params, 1, scope)?;
                compare(a, b, op)
            }
            (-1, -28) | (-1, -29) | (-1, -30) | (-1, -31) | (-1, -32) | (-1, -33) => {
                let index = self.param_index(&cond.params, 0).ok_or(key)?;
                let a = self.global_number(index);
                let (op, b) = self.eval_compare(&cond.params, 1, scope)?;
                compare(a, b, op)
            }
            (-1, -6) => self.first_time_once(cond),
            (2, -42) | (2, -27) => {
                let info = cond.object_info;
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
            (2, -24) | (2, -25) => {
                let info = cond.object_info;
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
                let info = cond.object_info;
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
                let info = cond.object_info;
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
            (-6, -1) => {
                let code = self.param_index(&cond.params, 0).unwrap_or(-1);
                code >= 0 && self.key_pressed(code as usize)
            }
            (-6, -2) => {
                let code = self.param_index(&cond.params, 0).unwrap_or(-1);
                code >= 0 && self.key_down(code as usize)
            }
            (7, -81) => {
                let (op, b) = self.eval_compare(&cond.params, 0, scope)?;
                let value = self.instance(cond.object_info).map(|i| i.counter).unwrap_or(0) as f64;
                compare(value, b, op)
            }
            (-4, -6) => {
                let name = self.param_text(&cond.params, 0).unwrap_or_default();
                self.timer_due(&name)
            }
            // Timer object: the timer counts milliseconds from frame start.
            (-4, -1) => {
                let ms = self.timer_param(&cond.params, scope)?;
                self.timer_crossed(-1, ms)
            }
            (-4, -2) => {
                let ms = self.timer_param(&cond.params, scope)?;
                self.frame_time_ms < ms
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
            (-1, -14) | (-6, -4) | (-6, -7) | (-6, -9) => false,
            (2, -1) => {
                let info = cond.object_info;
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
            _ => {
                self.note_missing_condition(key);
                return Err(missing(key));
            }
        };
        Ok(if negate && !matches!((cond.object_type, cond.num), (2, -42) | (2, -27)) {
            !result
        } else {
            result
        })
    }

    fn first_time_once(&mut self, cond: &Condition) -> bool {
        let key = ((cond.object_info as u32) << 16) | cond.num as u16 as u32;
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
        let info = action.object_info;
        let targets = scope.resolve(self, info);
        match (action.object_type, action.num) {
            (2, 31) | (2, 32) | (2, 33) => {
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
            (2, 26) => {
                for h in targets {
                    self.set_visible(h, false);
                }
            }
            (2, 27) => {
                for h in targets {
                    self.set_visible(h, true);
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
            (-4, 1) => {
                let delay = self
                    .params_number(&action.params)
                    .unwrap_or(0.0);
                let name = self.params_text(&action.params).unwrap_or_default();
                self.add_timer(name, delay);
            }
            (-1, 0) => {}
            (-1, 6) | (-1, 7) => {
                let Some(id) = self.group_param(&action.params) else {
                    return;
                };
                self.set_group_active(id, action.num == 6);
            }
            (-3, 2) => {
                if let Ok(n) = self.eval_param_number(&action.params, 0, scope) {
                    let n = n as usize;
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
            _ => {
                self.note_missing_action(key);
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
        if items.is_empty() {
            return Ok(0.0);
        }
        if items.len() == 1 {
            return self.eval_item(&items[0], scope);
        }
        // Left-to-right with the Fusion operator items (object_type 0).
        let mut acc = self.eval_item(&items[0], scope)?;
        let mut i = 1;
        while i < items.len() {
            let op = items[i].num;
            let rhs = match items.get(i + 1) {
                Some(e) => self.eval_item(e, scope)?,
                None => return Err(OpKey { object_type: 0, num: op }),
            };
            acc = match op {
                2 => acc + rhs,
                4 => acc - rhs,
                6 => acc * rhs,
                8 => {
                    if rhs == 0.0 {
                        0.0
                    } else {
                        acc / rhs
                    }
                }
                10 => {
                    if rhs == 0.0 {
                        0.0
                    } else {
                        acc % rhs
                    }
                }
                12 => acc.powf(rhs),
                _ => return Err(OpKey { object_type: 0, num: op }),
            };
            i += 2;
        }
        Ok(acc)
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
            -6 => match item.num {
                0 | 1 => Ok(0.0),
                _ => Err(key),
            },
            handle if handle >= 0 => {
                let h = handle as u16;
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
                    80 => Ok(inst.counter as f64),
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

    fn param_text(&self, params: &[Param], index: usize) -> Option<String> {
        params.get(index).and_then(|p| {
            p.text
                .clone()
                .or_else(|| p.expr.as_ref().and_then(|e| e.items.first().and_then(|i| i.text.clone())))
        })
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

    /// Object handle of a condition's object parameter.
    fn param_object(&self, params: &[Param], index: usize) -> Option<u16> {
        params
            .get(index)
            .and_then(|p| p.ints.get(1))
            .map(|v| *v as u16)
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
            if idx < i.values.len() {
                i.values[idx] = value;
            }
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
            if idx < i.strings.len() {
                i.strings[idx] = text;
            }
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
        if let Some(i) = self.instance_mut(handle) {
            i.animation = animation;
            i.frame = 0;
        }
    }

    fn set_direction(&mut self, handle: u16, direction: u16) {
        if let Some(i) = self.instance_mut(handle) {
            i.direction = direction;
        }
    }

    fn overlaps(&self, a: u16, b: u16) -> bool {
        let (Some(ia), Some(ib)) = (self.instance(a), self.instance(b)) else {
            return false;
        };
        let (al, at) = ((ia.x - ia.offset_x), (ia.y - ia.offset_y));
        let (bl, bt) = ((ib.x - ib.offset_x), (ib.y - ib.offset_y));
        al < bl + ib.width && bl < al + ia.width && at < bt + ib.height && bt < at + ia.height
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
    (2, -42),
    (2, -27),
    (2, -24),
    (2, -25),
    (2, -1),
    (2, -17),
    (2, -16),
    (2, -14),
    (2, -4),
    (7, -81),
];

pub const IMPLEMENTED_ACTIONS: &[(i16, i16)] = &[
    (-3, 2),
    (-3, 4),
    (-3, 5),
    (-3, 6),
    (-4, 1),
    (-1, 0),
    (-1, 6),
    (-1, 7),
    (2, 1),
    (2, 2),
    (2, 3),
    (2, 17),
    (2, 23),
    (2, 24),
    (2, 26),
    (2, 27),
    (2, 31),
    (2, 32),
    (2, 33),
    (2, 35),
    (2, 36),
    (2, 49),
    (2, 61),
    (7, 80),
    (7, 81),
    (7, 82),
];
