//! Animations of Active objects.

use crate::model::{self, Direction, ObjectDef};
use crate::vm::{Object, Runtime};

/// Animation numbers of the standard animations.
const STOPPED: u16 = 0;
const WALKING: u16 = 1;
const RUNNING: u16 = 2;
/// From this speed an object runs instead of walking.
const RUNNING_SPEED: i32 = 75;

/// Animation state of one object.
#[derive(Debug, Clone, Default)]
pub struct Animation {
    /// Animation number, as the events know it.
    pub number: u16,
    /// Picture inside the current direction.
    pub frame: usize,
    /// Stopped by the events.
    pub stopped: bool,
    /// The last play is over, or there is only one still picture.
    pub finished: bool,
    /// Animation, speed and picture the events forced.
    forced: Option<u16>,
    forced_speed: Option<i32>,
    held: Option<usize>,
    /// Shown entry: position in `ObjectDef::animations`, direction.
    shown: Option<(usize, usize)>,
    /// Last wanted direction that has its own pictures.
    previous: Option<usize>,
    /// Hundredths of a picture.
    counter: i32,
    /// Plays left. Only used when the direction does not repeat forever.
    plays: i16,
}

/// Position of an animation in the object's list. A missing standard
/// animation shows the closest one, and any other missing animation the first.
fn find_animation(def: &ObjectDef, number: u16) -> Option<usize> {
    let order: &[u16] = match number {
        STOPPED => &[STOPPED, WALKING, RUNNING],
        WALKING => &[WALKING, RUNNING, STOPPED],
        RUNNING => &[RUNNING, WALKING, STOPPED],
        _ => &[number],
    };
    order
        .iter()
        .find_map(|n| def.animations.iter().position(|a| a.index == *n))
        .or(if def.animations.is_empty() { None } else { Some(0) })
}

/// Direction with pictures that is closest to the wanted one. Of two equally
/// close directions, the one on the side of the previous direction.
fn find_direction(animation: &model::Animation, wanted: usize, previous: Option<usize>) -> Option<usize> {
    let has = |d: usize| animation.directions.get(d).is_some_and(|d| !d.frames.is_empty());
    let turned_up = previous.is_some_and(|p| (wanted + 32 - p) & 31 < 16);
    (0..=16).find_map(|distance| {
        let up = (wanted + distance) & 31;
        let down = (wanted + 32 - distance) & 31;
        match (has(up), has(down)) {
            (true, true) if turned_up => Some(down),
            (true, _) => Some(up),
            (_, true) => Some(down),
            _ => None,
        }
    })
}

impl<'a> Object<'a> {
    /// Choose the animation and direction to show. Without a forced
    /// animation, the speed of the object decides.
    fn select_animation(&mut self) -> Option<&'a Direction> {
        let a = &mut self.animation;
        let speed = a.forced_speed.unwrap_or(self.movement.speed());
        let number = a.forced.unwrap_or(match speed {
            0 => STOPPED,
            RUNNING_SPEED.. => RUNNING,
            _ => WALKING,
        });
        let index = find_animation(self.def, number)?;
        let animation = &self.def.animations[index];
        a.number = number;
        if a.shown.is_some_and(|(shown, _)| shown != index) {
            a.shown = None;
            a.frame = 0;
        }
        let entry = find_direction(animation, self.direction, a.previous)?;
        let direction = &animation.directions[entry];
        if entry == self.direction {
            a.previous = Some(entry);
        }
        if a.shown != Some((index, entry)) {
            a.shown = Some((index, entry));
            a.plays = direction.repeat;
            a.finished = direction.frames.len() == 1 && direction.min_speed == 0;
            if a.frame >= direction.frames.len() {
                a.frame = 0;
            }
            a.held = a.held.filter(|f| *f < direction.frames.len());
        }
        if let Some(frame) = a.held.filter(|_| !a.finished) {
            a.frame = frame;
        }
        Some(direction)
    }

    /// Advance by one loop. Returns true when the last play ends now.
    fn advance_animation(&mut self, direction: &Direction) -> bool {
        let a = &mut self.animation;
        if a.finished || a.stopped || a.held.is_some() {
            return false;
        }
        let (min, max) = (i32::from(direction.min_speed), i32::from(direction.max_speed));
        a.counter += match a.forced_speed {
            Some(speed) if min == max => speed,
            Some(speed) => (min + (max - min) * speed / 100).min(max),
            None => min + (max - min) / 2,
        };
        // Speed 100 is one picture per loop.
        while a.counter > 100 {
            a.counter -= 100;
            if a.frame + 1 < direction.frames.len() {
                a.frame += 1;
                continue;
            }
            if direction.repeat != 0 {
                a.plays -= 1;
                if a.plays <= 0 {
                    a.finished = true;
                    a.forced = None;
                    a.forced_speed = None;
                    return true;
                }
            }
            a.frame = (direction.back_to.max(0) as usize).min(direction.frames.len() - 1);
        }
        false
    }

    /// True while this animation is the current one and still runs.
    pub(crate) fn plays_animation(&self, number: i32) -> bool {
        i32::from(self.animation.number) == number && !self.animation.finished
    }

    pub(crate) fn finished_animation(&self, number: i32) -> bool {
        i32::from(self.animation.number) == number && self.animation.finished
    }
}

impl Animation {
    pub(crate) fn force(&mut self, number: i32) {
        self.forced = Some(number as u16);
    }

    pub(crate) fn force_speed(&mut self, speed: i32) {
        self.forced_speed = Some(speed.clamp(0, 100));
    }
}

impl<'a> Runtime<'a> {
    /// Hold one picture of the current direction.
    pub(crate) fn force_frame(&mut self, slot: u16, frame: i32) {
        if let Some(object) = self.object_mut(slot) {
            if let Some(direction) = object.select_animation() {
                let last = direction.frames.len() as i32 - 1;
                object.animation.held = Some(frame.clamp(0, last) as usize);
            }
        }
        self.refresh_image(slot);
    }

    /// Let the animation continue from the held picture.
    pub(crate) fn restore_frame(&mut self, slot: u16) {
        if let Some(object) = self.object_mut(slot) {
            object.animation.held = None;
        }
    }

    /// Show the picture that belongs to the object's state.
    pub(crate) fn refresh_image(&mut self, slot: u16) {
        self.step_animation(slot, false);
    }

    /// Run the animation of one loop, and its events when it ends.
    pub(crate) fn animate(&mut self, slot: u16) {
        if self.step_animation(slot, true) {
            self.run_animation_events(slot);
        }
    }

    fn step_animation(&mut self, slot: u16, advance: bool) -> bool {
        let Some(object) = self.object_mut(slot) else { return false };
        let Some(direction) = object.select_animation() else { return false };
        let ended = advance && object.advance_animation(direction);
        let a = &object.animation;
        if a.stopped && a.held.is_none() && object.image.is_some() {
            return ended;
        }
        let frame = a.frame;
        let image = self.image_index(direction.frames[frame]);
        if let Some(object) = self.object_mut(slot) {
            object.changed |= object.image != image;
            object.image = image;
        }
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    fn directions(with: &[usize]) -> model::Animation {
        let mut directions = vec![Direction::default(); 32];
        for d in with {
            directions[*d].frames = vec![1];
        }
        model::Animation { index: 0, directions }
    }

    #[test]
    fn nearest_direction() {
        let sides = directions(&[0, 16]);
        assert_eq!(find_direction(&sides, 3, None), Some(0));
        assert_eq!(find_direction(&sides, 13, None), Some(16));
        // Straight up is between left and right: keep the last one.
        assert_eq!(find_direction(&sides, 8, Some(0)), Some(0));
        assert_eq!(find_direction(&sides, 8, Some(16)), Some(16));
        assert_eq!(find_direction(&sides, 24, Some(0)), Some(0));
        assert_eq!(find_direction(&directions(&[]), 0, None), None);
    }

    #[test]
    fn missing_animations_have_a_stand_in() {
        let with = |numbers: &[u16]| ObjectDef {
            animations: numbers
                .iter()
                .map(|n| model::Animation { index: *n, ..directions(&[0]) })
                .collect::<Vec<_>>(),
            ..Default::default()
        };
        assert_eq!(find_animation(&with(&[0, 1, 12]), RUNNING), Some(1));
        assert_eq!(find_animation(&with(&[0, 2]), WALKING), Some(1));
        assert_eq!(find_animation(&with(&[12, 13]), STOPPED), Some(0));
        assert_eq!(find_animation(&with(&[0]), 14), Some(0));
        assert_eq!(find_animation(&with(&[]), 0), None);
    }
}
