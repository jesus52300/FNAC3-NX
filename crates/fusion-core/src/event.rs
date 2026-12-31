//! The event interpreter: picks objects with the conditions of an event and
//! runs its actions on them.
//!
//! Every opcode is a pair `(object type, number)`, see `docs/OPCODES.md`. An
//! opcode this file does not know goes to the missing report instead of being
//! guessed.
//!
//! An event that starts with a trigger (a collision, a timer, a click...)
//! only runs when that happens. All other events are tested in every loop.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use crate::model::{Action, Condition, Expr, Frame, Game, Param};
use crate::movement::{direction_to, unit};
use crate::value::{atan2_degrees, cos_degrees, sin_degrees, Number, Value, CMP_GREATER_OR_EQUAL};
use crate::vm::{Jump, Object, Runtime};

type Op = (i16, i16);

const START_OF_FRAME: Op = (-3, -1);
const TIMER_GREATER: Op = (-4, -1);
const TIMER_EVENT: Op = (-4, -6);
const LOOP: Op = (-1, -16);
const MENU: Op = (-1, -14);
const CLICK: Op = (-6, -5);
const CLICK_OBJECT: Op = (-6, -7);
const ANY_KEY: Op = (-6, -9);
const COLLISION: Op = (2, -14);
const BACKDROP_COLLISION: Op = (2, -13);
const ANIMATION_END: Op = (2, -2);
const OBSTACLE_TEST: Op = (35, -81);
const PLATFORM_TEST: Op = (35, -82);
const TRIGGERS: [Op; 13] = [
    START_OF_FRAME,
    TIMER_GREATER,
    TIMER_EVENT,
    LOOP,
    MENU,
    CLICK,
    CLICK_OBJECT,
    ANY_KEY,
    COLLISION,
    BACKDROP_COLLISION,
    ANIMATION_END,
    OBSTACLE_TEST,
    PLATFORM_TEST,
];

/// An object number with this bit is a qualifier: a group of objects.
const QUALIFIER: u16 = 0x8000;

/// Conditions of one OR block.
type Block<'a> = &'a [Condition];

/// The events of the running frame, sorted by what starts them.
#[derive(Default)]
pub struct Program<'a> {
    events: Vec<Event<'a>>,
    /// Events for every loop, in editor order.
    always: Vec<(usize, Rc<[Block<'a>]>)>,
    /// The blocks that start with a trigger, in editor order.
    triggers: Vec<(Op, usize, Block<'a>)>,
    /// Group ids and if they are active.
    groups: Vec<(u16, bool)>,
    /// The objects of each qualifier.
    qualifiers: Vec<(u16, Vec<u16>)>,
}

struct Event<'a> {
    actions: &'a [Action],
    /// Positions in `Program::groups`.
    groups: Vec<usize>,
    /// "Run this event once", "only one action when event loops" and
    /// "restrict actions for" limit the whole event.
    once: bool,
    not_always: bool,
    restrict_ms: Option<f64>,
    /// Stops or bounces an object, so it runs for every contact.
    stops: bool,
    /// Loop of the last run.
    ran: u32,
    ran_ms: f64,
    /// Last loop that saw the key of this event down.
    key_down: u32,
    /// Time until the next "every" run.
    countdown: Option<f64>,
}

impl<'a> Program<'a> {
    pub fn new(game: &'a Game, frame: &'a Frame) -> Self {
        let mut program = Program::default();
        // Bit 0 of the group flags is "inactive at start".
        program.groups = frame.groups.iter().map(|g| (g.id, g.flags & 1 == 0)).collect();
        for def in &game.objects {
            if !frame.instances.iter().any(|i| i.object_info == def.handle) {
                continue;
            }
            for q in def.qualifiers.iter().map(|q| q & !QUALIFIER) {
                match program.qualifiers.iter_mut().find(|(id, _)| *id == q) {
                    Some((_, members)) => members.push(def.handle),
                    None => program.qualifiers.push((q, alloc::vec![def.handle])),
                }
            }
        }
        for group in &frame.events {
            let index = program.events.len();
            let conditions = &group.conditions;
            let has = |num: i16| conditions.iter().find(|c| (c.object_type, c.num) == (-1, num));
            let position = |id: &u16| program.groups.iter().position(|(g, _)| g == id);
            program.events.push(Event {
                actions: &group.actions,
                groups: group.group_path.iter().filter_map(position).collect(),
                once: has(-6).is_some(),
                not_always: has(-7).is_some(),
                restrict_ms: has(-4).map(|c| f64::from(int_at(&c.params, 0, 0))),
                stops: group.actions.iter().any(|a| a.object_type == 2 && matches!(a.num, 4 | 9)),
                ran: 0,
                ran_ms: 0.0,
                key_down: 0,
                countdown: None,
            });
            let is_or = |c: &Condition| c.object_type == -1 && matches!(c.num, -24 | -25);
            let mut always = Vec::new();
            for block in conditions.split(is_or) {
                match block.first().map(|c| (c.object_type, c.num)) {
                    Some(op) if TRIGGERS.contains(&op) => program.triggers.push((op, index, block)),
                    Some(_) => always.push(block),
                    None => {}
                }
            }
            if !always.is_empty() {
                program.always.push((index, always.into()));
            }
        }
        program
    }
}

/// The objects an event picked so far, one list per object number.
#[derive(Default)]
pub struct Scope {
    lists: Vec<(u16, Vec<u16>)>,
    /// Lists in use. The rest keeps its memory for the next event.
    used: usize,
}

impl Scope {
    fn position(&self, info: u16) -> Option<usize> {
        self.lists[..self.used].iter().position(|(i, _)| *i == info)
    }

    fn get(&self, info: u16) -> Option<&[u16]> {
        self.position(info).map(|i| self.lists[i].1.as_slice())
    }

    /// Start an empty list.
    fn open(&mut self, info: u16) -> usize {
        if self.used == self.lists.len() {
            self.lists.push((0, Vec::new()));
        }
        self.lists[self.used].0 = info;
        self.lists[self.used].1.clear();
        self.used += 1;
        self.used - 1
    }

    fn pick(&mut self, info: u16, slot: u16) {
        let list = self.position(info).unwrap_or_else(|| self.open(info));
        if !self.lists[list].1.contains(&slot) {
            self.lists[list].1.push(slot);
        }
    }

    fn merge(&mut self, other: &Scope) {
        for (info, slots) in &other.lists[..other.used] {
            for slot in slots {
                self.pick(*info, *slot);
            }
        }
    }
}

/// Which instance an expression reads.
#[derive(Clone, Copy)]
struct Reader<'s> {
    scope: &'s Scope,
    /// Number of the action pass: expressions read the matching instance.
    pass: usize,
    /// Slot the condition or action works on now.
    current: Option<u16>,
}

struct Cursor<'e> {
    items: &'e [Expr],
    at: usize,
}

fn int_at(params: &[Param], param: usize, index: usize) -> i32 {
    params.get(param).and_then(|p| p.ints.get(index)).copied().unwrap_or(0)
}

/// Object number of an object parameter.
fn object_at(params: &[Param], param: usize) -> u16 {
    int_at(params, param, 1) as u16
}

fn items(param: Option<&Param>) -> &[Expr] {
    param.and_then(|p| p.expr.as_ref()).map_or(&[], |e| &e.items)
}

/// True when the expression can give another result for every instance.
fn varies(items: &[Expr], info: u16) -> bool {
    items.iter().any(|i| {
        (i.object_type, i.num) == (-1, 1)
            || i.object_type > 0
                && i.handle.is_some_and(|h| {
                    h as u16 == info || (h as u16 | info) & QUALIFIER != 0
                })
    })
}

// ---------- running events ----------

impl<'a> Runtime<'a> {
    fn new_scope(&mut self) -> Scope {
        let mut scope = self.scopes.pop().unwrap_or_default();
        scope.used = 0;
        scope
    }

    /// Test the blocks of an event and run its actions when one is true. They
    /// run once, on everything the true blocks picked.
    fn fire(&mut self, event: usize, blocks: &[Block<'a>], picks: &[(u16, u16)]) {
        let program = &self.program;
        if !program.events[event].groups.iter().all(|g| program.groups[*g].1) {
            return;
        }
        let mut picked = self.new_scope();
        let mut run = false;
        for block in blocks {
            let mut scope = self.new_scope();
            for (info, slot) in picks {
                scope.pick(*info, *slot);
            }
            if block.iter().all(|c| self.eval_condition(event, c, &mut scope)) {
                if run {
                    picked.merge(&scope);
                } else {
                    core::mem::swap(&mut picked, &mut scope);
                }
                run = true;
            }
            self.scopes.push(scope);
        }
        if run && self.within_limits(event) {
            self.events += 1;
            self.run_actions(self.program.events[event].actions, &mut picked);
        }
        self.scopes.push(picked);
    }

    /// The limits count after all other conditions are true.
    fn within_limits(&mut self, event: usize) -> bool {
        let (now, now_ms) = (self.loop_count, self.timer_ms);
        let e = &mut self.program.events[event];
        let last = core::mem::replace(&mut e.ran, now);
        if last == 0 {
            e.ran_ms = now_ms;
            return true;
        }
        if e.once || e.not_always && last + 1 >= now {
            return false;
        }
        if e.restrict_ms.is_some_and(|ms| now_ms < e.ran_ms + ms) {
            return false;
        }
        e.ran_ms = now_ms;
        true
    }

    /// Run the events of a trigger whose first condition `matches`. The
    /// events of one trigger can belong to several blocks of one event.
    fn trigger(
        &mut self,
        op: Op,
        picks: &[(u16, u16)],
        matches: impl Fn(&Self, &'a Condition) -> bool,
    ) {
        let mut i = 0;
        while let Some(&(kind, event, block)) = self.program.triggers.get(i) {
            i += 1;
            if kind != op {
                continue;
            }
            let mut blocks: Vec<Block<'a>> = Vec::new();
            if matches(self, &block[0]) {
                blocks.push(&block[1..]);
            }
            while let Some(&(kind, _, block)) =
                self.program.triggers.get(i).filter(|(_, e, _)| *e == event)
            {
                i += 1;
                if kind == op && matches(self, &block[0]) {
                    blocks.push(&block[1..]);
                }
            }
            if !blocks.is_empty() {
                self.fire(event, &blocks, picks);
            }
        }
    }

    /// Start of the frame, the Timer object and the named timers.
    pub(crate) fn run_timer_events(&mut self) {
        if self.loop_count == 1 {
            self.trigger(START_OF_FRAME, &[], |_, _| true);
        }
        self.trigger(TIMER_GREATER, &[], |rt, c| rt.timer_ms > f64::from(int_at(&c.params, 0, 0)));
        let now = self.timer_ms;
        let mut due = Vec::new();
        self.timers.retain(|(name, time)| {
            let waits = *time > now;
            if !waits {
                due.push(name.clone());
            }
            waits
        });
        for name in due {
            self.trigger(TIMER_EVENT, &[], |rt, c| rt.names(c, &name));
        }
    }

    /// The first parameter of a condition is this name.
    fn names(&self, condition: &Condition, name: &str) -> bool {
        let scope = Scope::default();
        let reader = Reader { scope: &scope, pass: 0, current: None };
        self.text(reader, condition.params.first()).eq_ignore_ascii_case(name)
    }

    pub(crate) fn run_events(&mut self) {
        for i in 0..self.program.always.len() {
            let (event, blocks) = self.program.always[i].clone();
            self.fire(event, &blocks, &[]);
        }
    }

    /// Clicks and key presses.
    pub(crate) fn run_input_events(&mut self, any_key: bool) {
        let button = |rt: &Self, c: &Condition| {
            int_at(&c.params, 0, 0) == 0 && rt.input.clicked(int_at(&c.params, 0, 1) != 0)
        };
        if self.input.clicked(false) {
            self.trigger(CLICK, &[], button);
            // Which objects are under the mouse is up to the condition.
            let mut i = 0;
            while let Some(&(kind, event, block)) = self.program.triggers.get(i) {
                i += 1;
                if kind == CLICK_OBJECT {
                    self.fire(event, &[block], &[]);
                }
            }
        }
        if any_key {
            self.trigger(ANY_KEY, &[], |_, _| true);
        }
    }

    pub(crate) fn run_animation_events(&mut self, slot: u16) {
        let Some(object) = self.object(slot) else { return };
        let (info, number) = (object.def.handle, i32::from(object.animation.number));
        self.trigger(ANIMATION_END, &[(info, slot)], |rt, c| {
            rt.object(slot).is_some_and(|o| o.is(c.object_info))
                && int_at(&c.params, 0, 0) == number
        });
    }

    /// Questions of a Platform Movement object: is something in the way?
    pub(crate) fn run_platform_events(&mut self, slot: u16) {
        let Some(info) = self.object(slot).map(|o| o.def.handle) else { return };
        for op in [OBSTACLE_TEST, PLATFORM_TEST] {
            self.trigger(op, &[(info, slot)], |_, c| c.object_info == info);
        }
    }

    /// Run the collision events of an object that moved, once per contact.
    pub(crate) fn run_collisions(&mut self, slot: u16) {
        let Some(object) = self.object_mut(slot) else { return };
        object.changed = false;
        let info = object.def.handle;
        let mut i = 0;
        while let Some(&(op, event, block)) = self.program.triggers.get(i) {
            i += 1;
            if op != COLLISION && op != BACKDROP_COLLISION {
                continue;
            }
            let Some(object) = self.object(slot).filter(|o| !o.destroyed) else { return };
            let first = &block[0];
            let mine = object.is(first.object_info);
            if op == BACKDROP_COLLISION {
                if mine && self.touches_backdrop(slot) {
                    let new = self.new_contact(slot, i as u64);
                    if new || self.program.events[event].stops {
                        self.fire(event, &[&block[1..]], &[(info, slot)]);
                    }
                }
                continue;
            }
            let other = object_at(&first.params, 0);
            let partner = match (mine, object.is(other)) {
                (true, _) => other,
                (_, true) => first.object_info,
                _ => continue,
            };
            for hit in self.touching(slot, partner) {
                let Some(id) = self.object(slot).filter(|o| !o.destroyed).map(|o| o.id) else { return };
                let Some(object) = self.object(hit).filter(|o| !o.destroyed) else { continue };
                let (hit_info, hit_id) = (object.def.handle, object.id);
                let key = |id: u32| (i as u64) << 32 | u64::from(id);
                let new = self.new_contact(slot, key(hit_id)) & self.new_contact(hit, key(id));
                if new || self.program.events[event].stops {
                    self.fire(event, &[&block[1..]], &[(info, slot), (hit_info, hit)]);
                }
            }
        }
    }

    /// Remember a contact. False when it also was there in the last loop.
    fn new_contact(&mut self, slot: u16, key: u64) -> bool {
        let now = self.loop_count;
        let Some(object) = self.object_mut(slot) else { return false };
        object.contacts.retain(|(_, seen)| seen + 1 >= now);
        match object.contacts.iter_mut().find(|(k, _)| *k == key) {
            Some(contact) => {
                contact.1 = now;
                false
            }
            None => {
                object.contacts.push((key, now));
                true
            }
        }
    }

    /// Objects a ball bounces from.
    pub(crate) fn bounces_from(&self, slot: u16) -> Vec<u16> {
        let Some(object) = self.object(slot) else { return Vec::new() };
        self.program
            .triggers
            .iter()
            .filter(|(op, event, block)| {
                *op == COLLISION
                    && self.program.events[*event].stops
                    && object.is(block[0].object_info)
            })
            .map(|(_, _, block)| object_at(&block[0].params, 0))
            .collect()
    }

    /// The object, or every object of a qualifier.
    pub(crate) fn members<'s>(&'s self, info: &'s u16) -> &'s [u16] {
        if info & QUALIFIER == 0 {
            return core::slice::from_ref(info);
        }
        let id = info & !QUALIFIER;
        self.program.qualifiers.iter().find(|(q, _)| *q == id).map_or(&[], |(_, m)| m)
    }

    /// Live instances, the newest first.
    pub(crate) fn instances(&self, info: u16) -> impl Iterator<Item = u16> + '_ {
        self.live.get(info as usize).into_iter().flat_map(|l| l.iter().rev().copied())
    }

    /// Instances of an object or qualifier that the event picked, or all.
    fn picked(&self, scope: &Scope, info: u16) -> Vec<u16> {
        let members = self.members(&info);
        let mut slots: Vec<u16> =
            members.iter().filter_map(|m| scope.get(*m)).flatten().copied().collect();
        if slots.is_empty() {
            slots.extend(members.iter().flat_map(|m| self.instances(*m)));
        }
        slots
    }

    fn run_actions(&mut self, actions: &'a [Action], scope: &mut Scope) {
        // Every action runs once for each instance of its object. All actions
        // do their first instance, then all do their second one, and so on.
        // The instances are fixed when the first action uses the object.
        let mut targets: Vec<(u16, Vec<u16>)> = Vec::new();
        let mut pass = 0;
        loop {
            let mut more = false;
            for action in actions {
                let info = match (action.object_type, action.num) {
                    (-5, 0) if int_at(&action.params, 0, 0) != -1 => {
                        int_at(&action.params, 0, 0) as u16
                    }
                    (2 | 7 | 32 | 33 | 35, _) => action.object_info,
                    _ => {
                        if pass == 0 {
                            self.do_action(action, scope, pass, None);
                        }
                        continue;
                    }
                };
                let index = match targets.iter().position(|(i, _)| *i == info) {
                    Some(index) => index,
                    None => {
                        targets.push((info, self.picked(scope, info)));
                        targets.len() - 1
                    }
                };
                if let Some(slot) = targets[index].1.get(pass).copied() {
                    more |= pass + 1 < targets[index].1.len();
                    self.do_action(action, scope, pass, Some(slot));
                }
            }
            if !more {
                break;
            }
            pass += 1;
        }
    }
}

impl Object<'_> {
    /// The object has this number or this qualifier.
    pub(crate) fn is(&self, info: u16) -> bool {
        self.def.handle == info
            || info & QUALIFIER != 0
                && self.def.qualifiers.iter().any(|q| q | QUALIFIER == info)
    }
}

// ---------- conditions ----------

impl<'a> Runtime<'a> {
    /// Keep the picked instances that pass a test. True when one is left.
    fn filter(
        &self,
        scope: &mut Scope,
        info: u16,
        mut test: impl FnMut(&Self, &Scope, u16) -> bool,
    ) -> bool {
        let mut left = 0;
        for member in self.members(&info) {
            let list = scope.position(*member).unwrap_or_else(|| {
                let list = scope.open(*member);
                scope.lists[list].1.extend(self.instances(*member));
                list
            });
            let mut slots = core::mem::take(&mut scope.lists[list].1);
            slots.retain(|slot| test(self, scope, *slot));
            left += slots.len();
            scope.lists[list].1 = slots;
        }
        left > 0
    }

    /// Keep the instances whose value compares with a parameter.
    fn filter_compare(
        &self,
        scope: &mut Scope,
        condition: &Condition,
        param: usize,
        value: impl Fn(&Object<'a>) -> Value,
    ) -> bool {
        let info = condition.object_info;
        let param = condition.params.get(param);
        let op = param.and_then(|p| p.expr.as_ref()).map_or(0, |e| e.comparison);
        let read = |rt: &Self, scope: &Scope, current| {
            rt.value(Reader { scope, pass: 0, current }, param)
        };
        let same = (!varies(items(param), info)).then(|| read(self, scope, None));
        self.filter(scope, info, |rt, scope, slot| {
            let Some(object) = rt.object(slot) else { return false };
            match &same {
                Some(right) => value(object).compare(right, op),
                None => value(object).compare(&read(rt, scope, Some(slot)), op),
            }
        })
    }

    /// Keep the instances of two objects that touch each other.
    fn filter_overlap(&self, scope: &mut Scope, a: u16, b: u16, negated: bool) -> bool {
        if negated {
            let mut left = false;
            let mut any = false;
            for member in self.members(&a) {
                any |= scope.get(*member).map_or(self.live[*member as usize].len(), |l| l.len()) > 0;
            }
            left |= self.filter(scope, a, |rt, _, slot| rt.touching(slot, b).is_empty());
            return left || !any;
        }
        let mut touched = Vec::new();
        let left = self.filter(scope, a, |rt, _, slot| {
            let hits = rt.touching(slot, b);
            touched.extend_from_slice(&hits);
            !hits.is_empty()
        });
        if left && a != b {
            self.filter(scope, b, |_, _, slot| touched.contains(&slot));
        }
        left
    }

    fn eval_condition(&mut self, event: usize, c: &'a Condition, scope: &mut Scope) -> bool {
        self.conditions += 1;
        let p = &c.params[..];
        let info = c.object_info;
        let negated = c.other_flags & 1 != 0;
        let int = |param: usize| int_at(p, param, 0);
        let reader = Reader { scope, pass: 0, current: None };
        let op = p.last().and_then(|p| p.expr.as_ref()).map_or(0, |e| e.comparison);
        let holds = match (c.object_type, c.num) {
            (-1, -1) => true,
            // Limits of the whole event, see `within_limits`.
            (-1, -4) | (-1, -6) | (-1, -7) => true,
            // Only happen as triggers.
            (-1, -14) | (-1, -16) | (-4, -6) => false,
            (-1, -3) => self.value(reader, p.first()).compare(&self.value(reader, p.get(1)), op),
            (-1, -12) => {
                let id = int_at(p, 0, 1) as u16;
                self.program.groups.iter().any(|(g, active)| *g == id && *active)
            }
            (-1, -33) | (-1, -32) | (-1, -31) | (-1, -30) | (-1, -29) | (-1, -28) => {
                let global = self.globals.get(int(0) as usize).copied().unwrap_or_default();
                global.compare(self.number(reader, p.get(1)), op)
            }

            (-2, -1) => self.sounds.sample(int(0) as u32).is_none(),
            (-2, -8) => self.sounds.channel(self.int(reader, p.first())).is_none(),
            (-3, -1) => self.loop_count == 1,

            (-4, -1) => self.timer_ms > f64::from(int(0)),
            (-4, -7) => {
                let due = self.timer_ms >= f64::from(int(0));
                let done = self.program.events[event].countdown.is_some();
                if due && !done {
                    self.program.events[event].countdown = Some(0.0);
                }
                due && !done
            }
            (-4, -8) => {
                let period = match items(p.first()) {
                    [] => f64::from(int(0)),
                    _ => self.number(reader, p.first()).float(),
                };
                let left = self.program.events[event].countdown.unwrap_or(period) - self.loop_ms;
                let due = left <= 0.0;
                self.program.events[event].countdown =
                    Some(if due { (left + period).max(0.0) } else { left });
                due
            }

            (-5, -15) => {
                let count = self.live.iter().map(|l| l.len()).sum::<usize>();
                Number::Int(count as i32).compare(self.number(reader, p.first()), op)
            }

            (-6, -1) => {
                let down = self.input.keys[int(0) as usize & 255];
                let now = self.loop_count;
                let last = &mut self.program.events[event].key_down;
                down && core::mem::replace(last, now) + 1 < now
            }
            (-6, -2) => self.input.keys[int(0) as usize & 255],
            (-6, -3) => {
                let (x, y) = self.mouse();
                x >= int_at(p, 0, 0) && y >= int_at(p, 0, 1) && x < int_at(p, 0, 2) && y < int_at(p, 0, 3)
            }
            (-6, -4) => {
                let object = object_at(p, 0);
                return self.filter(scope, object, |rt, _, s| rt.under_mouse(s) != negated);
            }
            (-6, -5) => self.input.clicked(int_at(p, 0, 1) != 0),
            (-6, -7) => {
                return self.input.clicked(int_at(p, 0, 1) != 0)
                    && self.filter(scope, object_at(p, 1), |rt, _, s| rt.under_mouse(s));
            }
            (-6, -9) => self.input.any_key_pressed(),

            (2, -42) | (2, -43) | (2, -27) | (33, -42) => {
                let index = int(0);
                return self.filter_compare(scope, c, 1, |o| Value::Number(o.value(index)));
            }
            (2, -36) | (33, -36) => {
                let index = int(0);
                return self.filter_compare(scope, c, 1, |o| Value::Text(o.string(index).into()));
            }
            (2, -34) => {
                let slots = self.picked(scope, info);
                if slots.is_empty() {
                    return false;
                }
                let chosen = slots[self.random(slots.len() as i32) as usize];
                return self.filter(scope, info, |_, _, slot| slot == chosen);
            }
            (2, -32) => {
                let count: usize = self.members(&info).iter().map(|m| self.live[*m as usize].len()).sum();
                Number::Int(count as i32).compare(self.number(reader, p.first()), op)
            }
            (2, -25) | (2, -24) => {
                let wanted = (c.num == -25) != negated;
                if varies(items(p.first()), info) {
                    return self.filter(scope, info, |rt, scope, slot| {
                        let flag = rt.int(Reader { scope, pass: 0, current: Some(slot) }, p.first());
                        rt.object(slot).is_some_and(|o| o.flag(flag) == wanted)
                    });
                }
                let flag = self.int(reader, p.first());
                return self.filter(scope, info, |rt, _, slot| {
                    rt.object(slot).is_some_and(|o| o.flag(flag) == wanted)
                });
            }
            (2, -23) | (2, -13) => {
                return self.filter(scope, info, |rt, _, slot| rt.touches_backdrop(slot) != negated);
            }
            (2, -17) => return self.filter_compare(scope, c, 0, |o| Value::Number(Number::Int(o.x))),
            (2, -16) => return self.filter_compare(scope, c, 0, |o| Value::Number(Number::Int(o.y))),
            (2, -14) | (2, -4) => return self.filter_overlap(scope, info, object_at(p, 0), negated),
            (2, -8) => {
                let mask = int(0) as u32;
                return self.filter(scope, info, |rt, _, slot| {
                    rt.object(slot).is_some_and(|o| (mask >> o.direction & 1 != 0) != negated)
                });
            }
            (2, -3) => {
                return self.filter(scope, info, |rt, _, slot| {
                    rt.object(slot).is_some_and(|o| o.plays_animation(int(0)) != negated)
                });
            }
            (2, -2) => {
                return self.filter(scope, info, |rt, _, slot| {
                    rt.object(slot).is_some_and(|o| o.finished_animation(int(0)) != negated)
                });
            }
            (2, -1) => {
                return self.filter_compare(scope, c, 0, |o| {
                    Value::Number(Number::Int(o.animation.frame as i32))
                });
            }
            (7, -81) => return self.filter_compare(scope, c, 0, |o| Value::Number(o.counter)),

            (35, -81) | (35, -82) => false,
            (35, -83) | (35, -84) | (35, -85) | (35, -86) | (35, -87) => {
                return self.filter(scope, info, |rt, _, slot| {
                    let platform = rt.object(slot).and_then(|o| o.platform.as_ref());
                    let holds = platform.is_some_and(|p| match c.num {
                        -83 => p.on_ground,
                        -84 => p.jumping(),
                        -85 => p.falling(),
                        -86 => p.paused,
                        _ => p.x_speed != 0 || p.y_speed != 0,
                    });
                    holds != negated
                });
            }
            (object_type, num) => {
                self.note_missing("condition", object_type, num);
                return false;
            }
        };
        holds != negated
    }
}

// ---------- actions ----------

/// Where a "create object" or "set position" action puts its object.
struct Place {
    x: i32,
    y: i32,
    layer: usize,
    direction: Option<usize>,
}

impl<'a> Runtime<'a> {
    /// Position parameter. The place can be relative to another object.
    fn place(&self, reader: Reader, param: &Param) -> Option<Place> {
        let int = |i: usize| param.ints.get(i).copied().unwrap_or(0);
        let flags = int(1);
        let (mut x, mut y) = (int(2), int(3));
        let mut layer = int(9).max(0) as usize;
        let mut turned = None;
        if int(0) != -1 {
            let parent = self.instance(reader, int(0) as u16)?;
            layer = parent.layer;
            turned = Some(parent.direction);
            if flags & 1 != 0 {
                let (ux, uy) = unit(((int(5) + parent.direction as i32) & 31) as usize);
                x = libm::round(ux * f64::from(int(4))) as i32;
                y = libm::round(uy * f64::from(int(4))) as i32;
            }
            (x, y) = (x + parent.x, y + parent.y);
            if flags & 2 != 0 {
                if let Some(image) = parent.image.and_then(|i| self.game.images.get(i as usize)) {
                    x += i32::from(image.action_x - image.hot_x);
                    y += i32::from(image.action_y - image.hot_y);
                }
            }
        }
        let direction = match flags & 0xC {
            0 => Some(self.random_direction(int(6) as u32)),
            4 => turned,
            _ => None,
        };
        Some(Place { x, y, layer, direction })
    }

    /// Set a shader parameter by its name.
    fn set_effect_param(&self, shader: Option<u16>, params: &mut Vec<u32>, name: &str, value: Number) {
        let Some(shader) = shader.and_then(|s| self.game.shaders.get(s as usize)) else { return };
        let Some(i) = shader.params.iter().position(|p| p.name.eq_ignore_ascii_case(name)) else {
            return;
        };
        if i >= params.len() {
            params.resize(i + 1, 0);
        }
        params[i] = match shader.params[i].kind {
            1 => (value.float() as f32).to_bits(),
            _ => value.int() as u32,
        };
    }

    fn do_action(&mut self, a: &'a Action, scope: &mut Scope, pass: usize, slot: Option<u16>) {
        let p = &a.params[..];
        let target = slot.filter(|_| a.object_type > 0);
        let reader = Reader { scope, pass, current: target };
        let int = |param: usize| int_at(p, param, 0);
        // Constant index of a value, string or channel, then the new value.
        let first = |rt: &Self| rt.number(reader, p.first());
        let second = |rt: &Self| rt.number(reader, p.get(1));

        // Actions on an object. A destroyed object ignores them.
        if let Some(slot) = target {
            if self.object(slot).is_none_or(|o| o.destroyed) {
                return;
            }
            let object = |rt: &'_ mut Self, change: &mut dyn FnMut(&mut Object<'a>)| {
                if let Some(o) = rt.object_mut(slot) {
                    change(o);
                }
            };
            match (a.object_type, a.num) {
                (2, 1) | (33, 1) => {
                    let Some(place) = p.first().and_then(|p| self.place(reader, p)) else { return };
                    object(self, &mut |o| {
                        o.move_to(place.x, place.y);
                        o.direction = place.direction.unwrap_or(o.direction);
                    });
                }
                (2, 2) => {
                    let x = first(self).int();
                    object(self, &mut |o| o.move_to(x, o.y));
                }
                (2, 3) | (33, 3) => {
                    let y = first(self).int();
                    object(self, &mut |o| o.move_to(o.x, y));
                }
                (2, 4) => {
                    self.stopped = true;
                    object(self, &mut |o| o.movement.stop());
                }
                (2, 5) => {
                    self.stopped = true;
                    object(self, &mut |o| o.movement.start());
                }
                (2, 6) => {
                    self.stopped = true;
                    let speed = first(self).float();
                    object(self, &mut |o| o.movement.set_speed(speed, o.direction));
                }
                (2, 9) => self.bounce(slot),
                (2, 14) => {
                    let Some(place) = p.first().and_then(|p| self.place(reader, p)) else { return };
                    object(self, &mut |o| {
                        let (dx, dy) = (place.x - o.x, place.y - o.y);
                        if (dx, dy) != (0, 0) {
                            o.direction = direction_to(f64::from(dx), f64::from(dy));
                            o.movement.aim(o.direction);
                        }
                    });
                    self.refresh_image(slot);
                }
                (2, 15) => object(self, &mut |o| o.animation.stopped = true),
                (2, 16) => object(self, &mut |o| o.animation.stopped = false),
                (2, 17) => {
                    let number = match items(p.first()) {
                        [] => int(0),
                        _ => first(self).int(),
                    };
                    object(self, &mut |o| o.animation.force(number));
                    self.refresh_image(slot);
                }
                (2, 19) => {
                    let speed = first(self).int();
                    object(self, &mut |o| o.animation.force_speed(speed));
                    self.refresh_image(slot);
                }
                (2, 23) => {
                    let direction = match items(p.first()) {
                        [] => self.random_direction(int(0) as u32),
                        _ => (first(self).int() & 31) as usize,
                    };
                    object(self, &mut |o| {
                        o.direction = direction;
                        o.movement.aim(direction);
                    });
                    self.refresh_image(slot);
                }
                (2, 24) | (7, 24) | (33, 24) => self.destroy(slot),
                (2, 26) | (7, 26) | (33, 26) => object(self, &mut |o| o.visible = false),
                (2, 27) | (7, 27) | (33, 27) => object(self, &mut |o| o.visible = true),
                (2, 31) | (33, 31) => {
                    let value = second(self);
                    object(self, &mut |o| o.set_value(int(0), value));
                }
                (2, 32) => {
                    let value = second(self);
                    object(self, &mut |o| o.set_value(int(0), o.value(int(0)).add(value)));
                }
                (2, 33) | (33, 33) => {
                    let value = second(self);
                    object(self, &mut |o| o.set_value(int(0), o.value(int(0)).sub(value)));
                }
                (2, 35) | (2, 36) => {
                    let flag = first(self).int();
                    object(self, &mut |o| o.set_flag(flag, a.num == 35));
                }
                (2, 40) => {
                    let frame = first(self).int();
                    self.force_frame(slot, frame);
                }
                (2, 41) => self.restore_frame(slot),
                (2, 49) | (33, 49) => {
                    let text = self.text(reader, p.get(1));
                    object(self, &mut |o| o.set_string(int(0), text.clone()));
                }
                (2, 57) | (2, 58) => {
                    let layer = self.object(slot).map_or(0, |o| o.layer);
                    let front = a.num == 57;
                    self.reorder(slot, layer, |l| if front { l.len() } else { 0 });
                }
                (2, 59) | (2, 60) | (7, 60) => {
                    // Only moves when it is on the wrong side now.
                    let Some(other) = self.instance_slot(reader, object_at(p, 0)) else { return };
                    let layer_of = |s: u16| self.object(s).map(|o| o.layer);
                    let Some(layer) = layer_of(slot).filter(|l| layer_of(other) == Some(*l)) else {
                        return;
                    };
                    let at = |l: &[u16], s: u16| l.iter().position(|x| *x == s).unwrap_or(0);
                    let order = &self.layers[layer].objects;
                    let (mine, theirs) = (at(order, slot), at(order, other));
                    let front = a.num == 60;
                    if front && mine < theirs || !front && mine > theirs {
                        self.reorder(slot, layer, |l| at(l, other) + usize::from(front));
                    }
                }
                (2, 61) => {
                    // Layers are numbered from 1.
                    let layer = first(self).int() - 1;
                    if (0..self.layers.len() as i32).contains(&layer) {
                        self.reorder(slot, layer as usize, |l| l.len());
                    }
                }
                (2, 63) => {
                    let name = p.first().and_then(|p| p.text.as_deref()).unwrap_or("");
                    let shaders = &self.game.shaders;
                    let effect = shaders.iter().position(|s| s.name.eq_ignore_ascii_case(name));
                    object(self, &mut |o| {
                        if o.effect != effect.map(|e| e as u16) {
                            o.effect = effect.map(|e| e as u16);
                            o.effect_params = effect
                                .map(|e| alloc::vec![0; shaders[e].params.len()])
                                .unwrap_or_default();
                        }
                    });
                }
                (2, 64) | (7, 64) => {
                    let (name, value) = (self.text(reader, p.first()), second(self));
                    let Some(o) = self.object_mut(slot) else { return };
                    let (shader, mut params) = (o.effect, core::mem::take(&mut o.effect_params));
                    self.set_effect_param(shader, &mut params, &name, value);
                    object(self, &mut |o| o.effect_params = core::mem::take(&mut params));
                }
                (2, 84) => {
                    let colors = (int(0) as u32, int_at(p, 1, 0) as u32);
                    object(self, &mut |o| o.replaced_color = Some(colors));
                }
                (2, 65) | (33, 65) => {
                    let alpha = first(self).int().clamp(0, 255);
                    object(self, &mut |o| o.alpha = alpha);
                }
                (2, 85) | (2, 86) => {
                    let scale = first(self).float().max(0.0) as f32;
                    object(self, &mut |o| {
                        o.scale_x = scale;
                        if a.num == 85 {
                            o.scale_y = scale;
                        }
                        o.changed = true;
                    });
                }
                (2, 88) => {
                    let angle = first(self).float() as f32;
                    object(self, &mut |o| {
                        o.angle = angle;
                        o.changed = true;
                    });
                }

                (7, 80) => {
                    let value = first(self);
                    object(self, &mut |o| o.set_counter(value));
                }
                (7, 81) => {
                    let value = first(self);
                    object(self, &mut |o| o.set_counter(o.counter.add(value)));
                }
                (7, 82) => {
                    let value = first(self);
                    object(self, &mut |o| o.set_counter(o.counter.sub(value)));
                }

                // Layer object: sort the objects of its layer by Y, the
                // lowest one in front.
                (32, 95) => {
                    let layer = self.object(slot).map_or(0, |o| o.layer);
                    let mut order = core::mem::take(&mut self.layers[layer].objects);
                    order.sort_by_key(|s| self.object(*s).map(|o| o.y));
                    self.layers[layer].objects = order;
                }

                (33, 66) => {
                    let color = first(self).int().to_le_bytes();
                    object(self, &mut |o| o.text.color = [color[0], color[1], color[2]]);
                }
                (33, 80) => {
                    let text = self.text(reader, p.first());
                    object(self, &mut |o| o.text.text = text.clone());
                }
                (33, 111) => object(self, &mut |o| o.text.wrap = true),
                (33, 130) => {
                    let speed = first(self).int();
                    object(self, &mut |o| o.text.speed = speed);
                }
                (33, 131) => {
                    let kind = first(self).int() as u8;
                    object(self, &mut |o| o.text.animation = kind);
                }
                (33, 132) => {
                    let (index, value) = (first(self).int().clamp(0, 15) as usize, second(self).int());
                    object(self, &mut |o| {
                        if index >= o.text.params.len() {
                            o.text.params.resize(index + 1, 0);
                        }
                        o.text.params[index] = value;
                    });
                }

                (35, 82) => {
                    let other = self.instance_slot(reader, object_at(p, 0));
                    let other = other.and_then(|s| Some((s, self.object(s)?.id)));
                    if let Some(p) = self.platformer(slot) {
                        p.target = other;
                    }
                }
                (35, _) => {
                    let value = match p {
                        [] => 0,
                        _ => first(self).int(),
                    };
                    let Some(p) = self.platformer(slot) else { return };
                    match (a.object_type, a.num) {
                        (35, 80) => p.hit_obstacle = true,
                        (35, 81) => p.hit_platform = true,
                        (35, 83) => p.right = true,
                        (35, 84) => p.left = true,
                        (35, 85) => p.jump(),
                        (35, 86) => p.x_speed = value,
                        (35, 93) => p.settings.jump_strength = value,
                        (35, 94) => p.settings.jump_hold = value,
                        (35, 96) => p.y_speed -= p.settings.jump_hold,
                        (35, 97) => p.paused = true,
                        (35, 98) => p.paused = false,
                        (35, 100) => p.extra_x_speed = value,
                        _ => self.note_missing("action", a.object_type, a.num),
                    }
                }
                _ => self.note_missing("action", a.object_type, a.num),
            }
            return;
        }

        match (a.object_type, a.num) {
            (-6, 0) => self.cursor = false,
            (-6, 1) => self.cursor = true,
            (-5, 0) => {
                let Some(param) = p.first() else { return };
                let Some(place) = self.place(reader, param) else { return };
                let info = int_at(p, 0, 11) as u16;
                if let Some(new) = self.create(info, place.x, place.y, place.layer, place.direction) {
                    scope.pick(info, new);
                }
            }
            (-4, 0) => {
                self.timer_ms = f64::from(int(0));
                // "Timer equals" can happen again.
                for event in &mut self.program.events {
                    event.countdown = event.countdown.filter(|c| *c > 0.0);
                }
            }
            (-4, 1) => {
                let delay = match items(p.first()) {
                    [] => f64::from(int(0)),
                    _ => first(self).float(),
                };
                let name = self.text(reader, p.get(1));
                self.timers.push((name, self.timer_ms + delay));
            }
            (-3, 2) => {
                // The parameter is a position in the frame handle table.
                if let Some(frame) = self.game.frames.get(int(0) as usize) {
                    self.jump = Some(Jump::Frame(frame.handle as usize));
                }
            }
            (-3, 4) => self.quit = true,
            (-3, 5) => self.jump = Some(Jump::Restart),
            (-3, 6) => self.jump = Some(Jump::Frame(self.frame_index)),
            (-3, 8) => self.center.0 = Some(first(self).int()),
            (-3, 9) => self.center.1 = Some(first(self).int()),
            // Vertical sync and the window title mean nothing here.
            (-3, 19) | (-3, 20) | (36, 98) => {}
            (-3, 23) => self.background = int(0).to_le_bytes(),
            (-3, 33) => {
                let (name, value) = (self.text(reader, p.first()), second(self));
                let mut params = core::mem::take(&mut self.frame_effect_params);
                self.set_effect_param(self.frame_shader(), &mut params, &name, value);
                self.frame_effect_params = params;
            }

            (-2, 1) => self.sounds.stop_all(),
            (-2, 11) => {
                let channel = second(self).int();
                self.sounds.play(self.game, int(0) as u32, channel, 1);
            }
            (-2, 12) => {
                let (channel, plays) = (second(self).int(), self.int(reader, p.get(2)));
                self.sounds.play(self.game, int(0) as u32, channel, plays);
            }
            (-2, 15) => self.sounds.stop(first(self).int()),
            (-2, 17) => self.sounds.set_volume(first(self).int(), second(self).int()),
            (-2, 18) => self.sounds.set_pan(first(self).int(), second(self).int()),
            (-2, 32) => {
                let rate = second(self).int();
                if let Some(c) = self.sounds.channel_mut(first(self).int()) {
                    c.frequency = rate.max(0);
                }
            }
            (-2, 19) | (-2, 21) | (-2, 33) => {
                let value = second(self).int();
                for c in self.sounds.samples_mut(int(0) as u32) {
                    match a.num {
                        19 => c.seek(f64::from(value)),
                        21 => c.volume = value.clamp(0, 100),
                        _ => c.frequency = value.max(0),
                    }
                }
            }

            (-1, 6) | (-1, 7) => {
                let id = int_at(p, 0, 1) as u16;
                for group in self.program.groups.iter_mut().filter(|(g, _)| *g == id) {
                    group.1 = a.num == 6;
                }
            }
            (-1, 14) => {
                let (name, count) = (self.text(reader, p.first()), second(self).int());
                for _ in 0..count {
                    self.stop_loop = false;
                    self.trigger(LOOP, &[], |rt, c| rt.names(c, &name));
                    if core::mem::take(&mut self.stop_loop) {
                        break;
                    }
                }
            }
            // shortcut: stops the innermost loop, the game never nests loops.
            (-1, 15) => self.stop_loop = true,
            (-1, 27) | (-1, 31) => {
                let value = second(self);
                if let Some(global) = self.globals.get_mut(int(0) as usize) {
                    *global = if a.num == 27 { value } else { global.add(value) };
                }
            }

            // The save file has a fixed name on the Switch.
            (34, 86) => {}
            (34, 80) => self.ini.group = self.text(reader, p.first()),
            (34, 87) | (34, 89) => {
                let (key, value) = (self.text(reader, p.first()), self.text(reader, p.get(1)));
                self.ini.set(&key, &value);
            }
            (34, 93) => {
                let group = self.text(reader, p.first());
                self.ini.delete_group(&group);
            }
            (object_type, num) => self.note_missing("action", object_type, num),
        }
    }
}

// ---------- expressions ----------

impl<'a> Runtime<'a> {
    fn value(&self, reader: Reader, param: Option<&Param>) -> Value {
        match items(param) {
            [Expr { object_type: -1, num: 0, int: Some(v), .. }] => Value::Number(Number::Int(*v)),
            items => self.binary(reader, &mut Cursor { items, at: 0 }, 0),
        }
    }

    fn number(&self, reader: Reader, param: Option<&Param>) -> Number {
        self.value(reader, param).number()
    }

    fn int(&self, reader: Reader, param: Option<&Param>) -> i32 {
        self.number(reader, param).int()
    }

    fn text(&self, reader: Reader, param: Option<&Param>) -> String {
        self.value(reader, param).into_text()
    }

    /// The instance an expression reads: the one the condition or action
    /// works on, else a picked one, else the newest.
    fn instance_slot(&self, reader: Reader, info: u16) -> Option<u16> {
        if let Some(slot) = reader.current {
            if self.object(slot).is_some_and(|o| o.is(info)) {
                return Some(slot);
            }
        }
        if info & QUALIFIER == 0 && reader.pass == 0 {
            let picked = reader.scope.get(info).and_then(|l| l.first().copied());
            return picked.or_else(|| self.instances(info).next());
        }
        let slots = self.picked(reader.scope, info);
        slots.get(reader.pass % slots.len().max(1)).copied()
    }

    fn instance(&self, reader: Reader, info: u16) -> Option<&Object<'a>> {
        self.object(self.instance_slot(reader, info)?)
    }

    /// Fusion's operators are ordered by their number: `+ - * / mod ^`, each
    /// one binds closer than those before it.
    fn binary(&self, reader: Reader, cursor: &mut Cursor, above: i16) -> Value {
        let mut left = self.operand(reader, cursor);
        while let Some(op) = cursor.items.get(cursor.at) {
            if op.object_type != 0 || op.num <= above {
                break;
            }
            cursor.at += 1;
            let right = self.binary(reader, cursor, op.num);
            left = match (op.num, left) {
                (2, Value::Text(text)) => Value::Text(text + &right.into_text()),
                (num, left) => {
                    let (a, b) = (left.number(), right.number());
                    Value::Number(match num {
                        2 => a.add(b),
                        4 => a.sub(b),
                        6 => a.mul(b),
                        8 => a.div(b),
                        10 => a.rem(b),
                        12 => a.pow(b),
                        _ => {
                            self.note_missing("expression", 0, num);
                            a
                        }
                    })
                }
            };
        }
        left
    }

    /// Argument of a function, with the comma or bracket after it.
    fn argument(&self, reader: Reader, cursor: &mut Cursor) -> Value {
        let value = self.binary(reader, cursor, 0);
        cursor.at += 1;
        value
    }

    fn operand(&self, reader: Reader, cursor: &mut Cursor) -> Value {
        let Some(item) = cursor.items.get(cursor.at) else { return Value::Number(Number::Int(0)) };
        cursor.at += 1;
        let mut argument = || self.argument(reader, cursor);
        let object = || self.instance(reader, item.handle.unwrap_or(0) as u16);
        let int = |v: i32| Value::Number(Number::Int(v));
        let float = |v: f64| Value::Number(Number::Float(v));
        match (item.object_type, item.num) {
            (0, 4) => {
                let value = self.operand(reader, cursor).number();
                Value::Number(Number::Int(0).sub(value))
            }

            (-1, -1) => argument(),
            (-1, 0) => int(item.int.unwrap_or(0)),
            (-1, 1) => int(self.random(argument().number().int())),
            (-1, 3) => Value::Text(item.text.clone().unwrap_or_default()),
            (-1, 4) => Value::Text(argument().into_text()),
            (-1, 10) => float(sin_degrees(argument().number().float())),
            (-1, 11) => float(cos_degrees(argument().number().float())),
            (-1, 13) => float(libm::sqrt(argument().number().float().max(0.0))),
            (-1, 19) => {
                let (text, count) = (argument().into_text(), argument().number().int());
                Value::Text(text.chars().take(count.max(0) as usize).collect())
            }
            (-1, 20) => {
                let (text, count) = (argument().into_text(), argument().number().int());
                let skip = text.chars().count().saturating_sub(count.max(0) as usize);
                Value::Text(text.chars().skip(skip).collect())
            }
            (-1, 21) => {
                let (text, first) = (argument().into_text(), argument().number().int());
                let count = argument().number().int().max(0) as usize;
                Value::Text(text.chars().skip(first.max(0) as usize).take(count).collect())
            }
            (-1, 22) => int(argument().into_text().chars().count() as i32),
            (-1, 23) => float(item.float.unwrap_or(0.0)),
            (-1, 24) => {
                let index = item.index.unwrap_or(0) as usize;
                Value::Number(self.globals.get(index).copied().unwrap_or_default())
            }
            (-1, 29) => Value::Number(argument().number().abs()),
            (-1, 31) => Value::Number(argument().number().floor()),
            (-1, 40) => {
                let (a, b) = (argument().number(), argument().number());
                Value::Number(if a.compare(b, CMP_GREATER_OR_EQUAL) { b } else { a })
            }
            (-1, 42) => {
                let mut channel = || argument().number().int() & 255;
                let (r, g, b) = (channel(), channel(), channel());
                int(r | g << 8 | b << 16)
            }
            (-1, 47) => Value::Text("\r\n".into()),
            (-1, 59) => {
                let (y, x) = (argument().number().float(), argument().number().float());
                float(atan2_degrees(y, x))
            }

            (-2, 2) => {
                let channel = argument().number().int();
                int(self.sounds.channel(channel).map_or(0, |c| c.volume))
            }
            (-2, 11) => {
                let channel = argument().number().int();
                int(self.sounds.channel(channel).map_or(0, |c| c.frequency))
            }
            (-2, 6) | (-2, 8) | (-2, 10) => {
                let name = argument().into_text();
                let sound = self.game.sounds.iter().find(|s| s.name.eq_ignore_ascii_case(&name));
                let playing = sound.and_then(|s| self.sounds.sample(s.handle));
                int(match (item.num, sound, playing) {
                    (6, _, Some(c)) => c.position_ms as i32,
                    // The tape player copies this every loop and stops at the
                    // full length. A 0 here would lose the place to rewind from.
                    (6, Some(s), None) if self.sounds.ended.contains(&s.handle) => s.duration_ms as i32,
                    (8, Some(s), _) => s.duration_ms as i32,
                    (10, _, Some(c)) => c.frequency,
                    (10, Some(s), _) => s.rate as i32,
                    _ => 0,
                })
            }

            (-3, 2) => int(self.scroll_x),
            (-3, 4) => int(self.scroll_y),
            (-3, 5) => int(self.scroll_y + self.game.meta.window_height),

            (-6, 0) => int(self.mouse().0),
            (-6, 1) => int(self.mouse().1),

            (2, 1) | (33, 1) => int(object().map_or(0, |o| o.y)),
            (2, 6) => int(object().map_or(0, |o| o.direction as i32)),
            (2, 11) => int(object().map_or(0, |o| o.x)),
            (2, 13) => {
                let flag = argument().number().int();
                int(object().map_or(0, |o| i32::from(o.flag(flag))))
            }
            (2, 14) => int(object().map_or(0, |o| i32::from(o.animation.number))),
            (2, 15) => {
                let info = item.handle.unwrap_or(0) as u16;
                int(self.members(&info).iter().map(|m| self.live[*m as usize].len() as i32).sum())
            }
            (2, 16) => {
                let index = i32::from(item.index.unwrap_or(0));
                Value::Number(object().map_or(Number::Int(0), |o| o.value(index)))
            }
            (2, 19) | (33, 19) => {
                let index = i32::from(item.index.unwrap_or(0));
                Value::Text(object().map_or(String::new(), |o| o.string(index).into()))
            }
            (2, 27) | (33, 27) => int(object().map_or(0, |o| o.alpha)),
            (2, 29) => {
                let name = argument().into_text();
                let Some(object) = object() else { return int(0) };
                match self.effect_param(object, &name) {
                    Some((1, raw)) => float(f64::from(f32::from_bits(raw))),
                    Some((_, raw)) => int(raw as i32),
                    None => int(0),
                }
            }
            (2, 31) => {
                let index = argument().number().int();
                Value::Text(object().map_or(String::new(), |o| o.string(index).into()))
            }
            (2, 81) => float(object().map_or(1.0, |o| f64::from(o.scale_x))),
            (2, 83) => float(object().map_or(0.0, |o| f64::from(o.angle))),

            (7, 80) => Value::Number(object().map_or(Number::Int(0), |o| o.counter)),
            (33, 80) => Value::Text(object().map_or(String::new(), |o| o.text.text.clone())),
            (34, 82) => {
                let key = argument().into_text();
                int(self.ini.number(&key))
            }
            (35, num @ (80 | 88 | 91)) => {
                let platform = object().and_then(|o| o.platform.as_ref());
                int(platform.map_or(0, |p| match num {
                    80 => p.x_speed,
                    88 => p.settings.jump_hold,
                    _ => p.extra_x_speed,
                }))
            }
            (object_type, num) => {
                self.note_missing("expression", object_type, num);
                int(0)
            }
        }
    }

    /// Type and raw value of a shader parameter.
    pub(crate) fn effect_param(&self, object: &Object, name: &str) -> Option<(u8, u32)> {
        let shader = self.game.shaders.get(object.effect? as usize)?;
        let index = shader.params.iter().position(|p| p.name.eq_ignore_ascii_case(name))?;
        Some((shader.params[index].kind, *object.effect_params.get(index)?))
    }
}

