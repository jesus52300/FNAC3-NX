//! Movements of Active objects, and the Platform Movement object.

use crate::model::{ObjectDef, PlatformDef};
use crate::value::{atan2_degrees, cos_degrees, sin_degrees};
use crate::vm::{Object, Runtime, ACTIVE, PLATFORM};

/// Speed units of one pixel per loop.
const PIXEL: f64 = 8.0;
/// Collisions are tested at least once every 8 pixels.
const STEP: f64 = 8.0;
const MAX_SPEED: f64 = 250.0;
/// Speed a ball loses per loop for each unit of its deceleration setting.
const DECELERATION: f64 = 2.0 / 256.0;
/// A moving object this far outside the frame is destroyed.
const LOST_X: i32 = 480;
const LOST_Y: i32 = 300;
/// `ObjectDef::object_flags`: keep the object when it is far outside.
const NEVER_LOST: u16 = 0x2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// Only the events move the object.
    #[default]
    Static,
    /// Bouncing ball: straight ahead in one of 32 directions.
    Ball,
    /// Platform: the object falls.
    Falling,
}

#[derive(Debug, Clone, Default)]
pub struct Movement {
    pub kind: Kind,
    /// 0-250, one pixel per loop is 8.
    speed: f64,
    max_speed: f64,
    deceleration: f64,
    /// Added to the falling speed every loop.
    gravity: f64,
    /// Speed to the right and downwards of a falling object.
    velocity: (f64, f64),
    /// Speed before the events stopped the object.
    stopped: Option<f64>,
    /// Part of a pixel that is not moved yet.
    rest: (f64, f64),
}

/// Step to the right and downwards for one of the 32 directions.
pub(crate) fn unit(direction: usize) -> (f64, f64) {
    let angle = direction as f64 * 11.25;
    (cos_degrees(angle), -sin_degrees(angle))
}

/// Closest of the 32 directions for a step to the right and downwards.
pub(crate) fn direction_to(dx: f64, dy: f64) -> usize {
    (libm::round(atan2_degrees(-dy, dx) / 11.25) as i32 & 31) as usize
}

impl Movement {
    pub fn new(def: &ObjectDef) -> Self {
        let Some(m) = def.movements.first() else { return Self::default() };
        let setting = |i: usize| match m.data.get(2 * i..2 * i + 2) {
            Some(b) => f64::from(i16::from_le_bytes([b[0], b[1]])),
            None => 0.0,
        };
        let mut movement = match m.kind {
            4 => Movement {
                kind: Kind::Ball,
                speed: setting(0),
                max_speed: MAX_SPEED,
                deceleration: setting(4) * DECELERATION,
                ..Default::default()
            },
            9 => Movement {
                kind: Kind::Falling,
                max_speed: setting(0),
                gravity: setting(4) / PIXEL,
                ..Default::default()
            },
            _ => Movement::default(),
        };
        if m.moving_at_start == 0 {
            movement.stop();
        }
        movement
    }

    pub fn speed(&self) -> i32 {
        self.speed as i32
    }

    pub(crate) fn stop(&mut self) {
        if self.stopped.is_none() {
            self.stopped = Some(self.speed);
            self.speed = 0.0;
        }
    }

    pub(crate) fn start(&mut self) {
        if let Some(speed) = self.stopped.take() {
            self.speed = speed;
        }
    }

    pub(crate) fn set_speed(&mut self, speed: f64, direction: usize) {
        if self.kind != Kind::Static {
            self.speed = speed.clamp(0.0, self.max_speed);
            self.stopped = None;
            self.aim(direction);
        }
    }

    /// The object turned.
    pub(crate) fn aim(&mut self, direction: usize) {
        let (x, y) = unit(direction);
        self.velocity = (self.speed * x, self.speed * y);
    }

    /// Pixels to move in this loop.
    fn advance(&mut self, direction: usize) -> (f64, f64) {
        if self.kind == Kind::Falling {
            self.velocity.1 = (self.velocity.1 + self.gravity).min(MAX_SPEED);
            return (self.velocity.0 / PIXEL, self.velocity.1 / PIXEL);
        }
        self.speed = (self.speed - self.deceleration).max(0.0);
        let pixels = libm::floor(self.speed) / PIXEL;
        let (x, y) = unit(direction);
        (x * pixels, y * pixels)
    }
}

/// State of a Platform Movement object. It moves another object pixel by
/// pixel and asks the events before every step if something is in the way.
#[derive(Debug, Clone)]
pub struct Platformer {
    pub settings: PlatformDef,
    /// Slot and id of the object it moves.
    pub(crate) target: Option<(u16, u32)>,
    /// Speeds in hundredths of a pixel per loop.
    pub x_speed: i32,
    pub y_speed: i32,
    pub extra_x_speed: i32,
    /// Hundredths of a pixel that are not moved yet.
    x_steps: i32,
    y_steps: i32,
    /// Walk in the next loop.
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub paused: bool,
    pub on_ground: bool,
    /// Answers of the events to the current question.
    pub(crate) hit_obstacle: bool,
    pub(crate) hit_platform: bool,
}

impl Platformer {
    pub fn new(settings: &PlatformDef) -> Self {
        Platformer {
            settings: settings.clone(),
            target: None,
            x_speed: 0,
            y_speed: 0,
            extra_x_speed: 0,
            x_steps: 0,
            y_steps: 0,
            left: false,
            right: false,
            paused: false,
            on_ground: false,
            hit_obstacle: false,
            hit_platform: false,
        }
    }

    pub fn jumping(&self) -> bool {
        !self.on_ground && self.y_speed <= 0
    }

    pub fn falling(&self) -> bool {
        self.y_speed > 0
    }

    pub(crate) fn jump(&mut self) {
        self.y_speed = -self.settings.jump_strength;
        self.on_ground = false;
    }

    /// Change the speeds for this loop.
    fn accelerate(&mut self) {
        let s = &self.settings;
        match (self.left, self.right) {
            (true, false) => self.x_speed -= s.x_accel,
            (false, true) => self.x_speed += s.x_accel,
            _ if self.x_speed.abs() <= s.x_decel => self.x_speed = 0,
            _ => self.x_speed -= s.x_decel * self.x_speed.signum(),
        }
        self.x_speed = self.x_speed.clamp(-s.max_x, s.max_x);
        self.y_speed = (self.y_speed + s.gravity).clamp(-s.max_y, s.max_y);
        (self.left, self.right) = (false, false);
    }
}

impl<'a> Runtime<'a> {
    /// One loop of an object: animation, movement, collisions.
    pub(crate) fn update_object(&mut self, slot: u16) {
        let alive = |rt: &Self| rt.object(slot).is_some_and(|o| !o.destroyed);
        if !alive(self) {
            return;
        }
        match self.object(slot).map(|o| o.def.object_type) {
            Some(ACTIVE) => {}
            Some(PLATFORM) => return self.update_platform(slot),
            _ => return,
        }
        self.animate(slot);
        if !alive(self) {
            return;
        }
        let Some(object) = self.object(slot) else { return };
        if object.movement.kind != Kind::Static {
            self.advance(slot);
        } else if object.changed {
            self.run_collisions(slot);
        }
    }

    fn advance(&mut self, slot: u16) {
        let Some(object) = self.object_mut(slot) else { return };
        let (dx, dy) = object.movement.advance(object.direction);
        let steps = libm::ceil(libm::hypot(dx, dy) / STEP).max(1.0);
        self.stopped = false;
        for _ in 0..steps as i32 {
            let Some(object) = self.object_mut(slot).filter(|o| !o.destroyed) else { return };
            let rest = &mut object.movement.rest;
            let (x, y) = (rest.0 + dx / steps, rest.1 + dy / steps);
            let (whole_x, whole_y) = (libm::floor(x), libm::floor(y));
            *rest = (x - whole_x, y - whole_y);
            object.move_to(object.x + whole_x as i32, object.y + whole_y as i32);
            self.run_collisions(slot);
            if self.stopped {
                break;
            }
        }
        let frame = self.frame();
        let Some(object) = self.object(slot) else { return };
        let lost = object.x < frame.virtual_left - LOST_X
            || object.x > frame.virtual_right + LOST_X
            || object.y < frame.virtual_top - LOST_Y
            || object.y > frame.virtual_bottom + LOST_Y;
        if lost && object.def.object_flags & NEVER_LOST == 0 {
            self.destroy(slot);
        }
    }

    /// Turn a ball away from what it touches: move it out, look which of the
    /// four corners around it are blocked and mirror the direction there.
    pub(crate) fn bounce(&mut self, slot: u16) {
        self.stopped = true;
        let Some(object) = self.object(slot) else { return };
        let (x, y) = unit(object.direction);
        let (mut px, mut py) = (f64::from(object.x), f64::from(object.y));
        for _ in 0..STEP as i32 {
            if !self.blocked_at(slot, px as i32, py as i32) {
                break;
            }
            (px, py) = (px - x, py - y);
        }
        let (px, py) = (px as i32, py as i32);
        // Points away from the blocked corners.
        let (mut nx, mut ny) = (0.0, 0.0);
        for (cx, cy) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
            if self.blocked_at(slot, px + cx * STEP as i32, py + cy * STEP as i32) {
                nx -= f64::from(cx);
                ny -= f64::from(cy);
            }
        }
        let length = libm::hypot(nx, ny);
        let (mut bx, mut by) = (-x, -y);
        if length > 0.0 {
            let towards = (x * nx + y * ny) / length;
            let mirror = 2.0 * towards.min(0.0) / length;
            (bx, by) = (x - mirror * nx, y - mirror * ny);
        }
        let Some(object) = self.object_mut(slot) else { return };
        object.move_to(px, py);
        object.direction = direction_to(bx, by);
        self.refresh_image(slot);
    }

    fn update_platform(&mut self, slot: u16) {
        let Some(platform) = self.platformer(slot) else { return };
        let Some((target, id)) = platform.target else { return };
        if platform.paused {
            return;
        }
        platform.accelerate();
        let x_speed = platform.x_speed + platform.extra_x_speed;
        let y_speed = platform.y_speed;
        platform.x_steps += x_speed.abs();
        platform.y_steps += y_speed.abs();
        let (step_up, slope) = (platform.settings.step_up, platform.settings.slope_correction);
        let there = |rt: &Self| rt.object(target).is_some_and(|o| o.id == id && !o.destroyed);

        while there(self) && self.take_step(slot, true) {
            let dx = x_speed.signum();
            // A low step is not an obstacle.
            if let Some(up) = (0..=step_up).find(|up| !self.obstacle(slot, target, dx, -up)) {
                self.shift(target, dx, -up);
            } else if let Some(p) = self.platformer(slot) {
                p.x_speed = 0;
                p.x_steps = 0;
            }
        }
        while there(self) && self.take_step(slot, false) {
            let dy = y_speed.signum();
            let blocked = self.obstacle(slot, target, 0, dy)
                || dy > 0 && self.standing_on_platform(slot, target);
            if !blocked {
                self.shift(target, 0, dy);
            }
            let Some(p) = self.platformer(slot) else { return };
            p.on_ground = blocked && dy > 0;
            if blocked {
                p.y_speed = 0;
                p.y_steps = 0;
            }
        }
        // Follow a slope downwards.
        if there(self) && slope > 0 && y_speed >= 0 {
            let ground = (1..=slope + 1)
                .find(|dy| self.obstacle(slot, target, 0, *dy))
                .filter(|dy| *dy <= slope + 1);
            if let Some(dy) = ground {
                self.shift(target, 0, dy - 1);
                if let Some(p) = self.platformer(slot) {
                    p.on_ground = true;
                }
            }
        }
    }

    pub(crate) fn platformer(&mut self, slot: u16) -> Option<&mut Platformer> {
        self.object_mut(slot)?.platform.as_deref_mut()
    }

    /// Take one whole pixel from the collected steps.
    fn take_step(&mut self, slot: u16, horizontal: bool) -> bool {
        let Some(p) = self.platformer(slot) else { return false };
        let steps = if horizontal { &mut p.x_steps } else { &mut p.y_steps };
        let whole = *steps > 100;
        if whole {
            *steps -= 100;
        }
        whole
    }

    fn shift(&mut self, slot: u16, dx: i32, dy: i32) {
        if let Some(object) = self.object_mut(slot) {
            object.move_to(object.x + dx, object.y + dy);
        }
    }

    /// Ask the events if the object would touch an obstacle at an offset.
    fn obstacle(&mut self, slot: u16, target: u16, dx: i32, dy: i32) -> bool {
        self.ask(slot, target, dx, dy);
        self.platformer(slot).is_some_and(|p| p.hit_obstacle)
    }

    /// A platform only stops an object that reaches it from above.
    fn standing_on_platform(&mut self, slot: u16, target: u16) -> bool {
        self.ask(slot, target, 0, 0);
        let inside = self.platformer(slot).is_some_and(|p| p.hit_platform);
        self.ask(slot, target, 0, 1);
        !inside && self.platformer(slot).is_some_and(|p| p.hit_platform)
    }

    fn ask(&mut self, slot: u16, target: u16, dx: i32, dy: i32) {
        let place = |o: &Object| (o.x, o.y, o.changed);
        let Some(old) = self.object(target).map(place) else { return };
        if let Some(p) = self.platformer(slot) {
            (p.hit_obstacle, p.hit_platform) = (false, false);
        }
        self.shift(target, dx, dy);
        self.run_platform_events(slot);
        if let Some(object) = self.object_mut(target) {
            (object.x, object.y, object.changed) = old;
        }
    }
}
