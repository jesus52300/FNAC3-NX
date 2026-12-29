//! Hit tests between objects, obstacles and the mouse.

use alloc::vec::Vec;

use crate::model::ImageRef;
use crate::value::{cos_degrees, sin_degrees};
use crate::vm::{Object, Runtime};

/// Left, top, right, bottom in frame pixels.
type Rect = [i32; 4];

/// Side of an obstacle grid cell in pixels.
const CELL: i32 = 64;

/// Backdrops that stop objects. All of them are boxes in this game.
#[derive(Default)]
pub struct Obstacles {
    rects: Vec<Rect>,
    columns: i32,
    rows: i32,
    /// Rectangles of every grid cell.
    cells: Vec<Vec<u32>>,
}

impl Obstacles {
    fn cells_of(&self, r: Rect) -> impl Iterator<Item = usize> {
        let (columns, rows) = (self.columns, self.rows);
        let clamp = |v: i32, count: i32| v.div_euclid(CELL).clamp(0, (count - 1).max(0));
        let (x0, x1) = (clamp(r[0], columns), clamp(r[2] - 1, columns));
        let (y0, y1) = (clamp(r[1], rows), clamp(r[3] - 1, rows));
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (y * columns + x) as usize))
    }
}

/// Picture of an object at its place in the frame.
struct Shape<'r> {
    rect: Rect,
    image: &'r ImageRef,
    x: f64,
    y: f64,
    scale: (f64, f64),
    /// Cosine and sine of the angle.
    turn: (f64, f64),
    /// Only the opaque pixels count.
    fine: bool,
}

impl Shape<'_> {
    /// The shape covers this pixel of the frame.
    fn covers(&self, x: i32, y: i32) -> bool {
        if !self.fine {
            return true;
        }
        let (dx, dy) = (f64::from(x) + 0.5 - self.x, f64::from(y) + 0.5 - self.y);
        let (cos, sin) = self.turn;
        let ix = libm::floor((dx * cos - dy * sin) / self.scale.0) as i32 + i32::from(self.image.hot_x);
        let iy = libm::floor((dx * sin + dy * cos) / self.scale.1) as i32 + i32::from(self.image.hot_y);
        let (w, h) = (i32::from(self.image.width), i32::from(self.image.height));
        if ix < 0 || iy < 0 || ix >= w || iy >= h {
            return false;
        }
        let byte = (iy * ((w + 7) / 8) + ix / 8) as usize;
        self.image.mask.get(byte).is_some_and(|b| b >> (ix & 7) & 1 != 0)
    }
}

/// Some pixel of the common part of two rectangles passes the test.
fn any_pixel(a: Rect, b: Rect, test: impl Fn(i32, i32) -> bool) -> bool {
    let (left, right) = (a[0].max(b[0]), a[2].min(b[2]));
    let (top, bottom) = (a[1].max(b[1]), a[3].min(b[3]));
    (top..bottom).any(|y| (left..right).any(|x| test(x, y)))
}

impl<'a> Runtime<'a> {
    fn shape(&self, object: &Object<'a>, x: i32, y: i32) -> Option<Shape<'a>> {
        let image = self.game.images.get(object.image? as usize)?;
        let (x, y) = (f64::from(x), f64::from(y));
        let scale = (f64::from(object.scale_x), f64::from(object.scale_y));
        if scale.0 <= 0.0 || scale.1 <= 0.0 {
            return None;
        }
        let angle = f64::from(object.angle);
        let turn = if angle == 0.0 { (1.0, 0.0) } else { (cos_degrees(angle), sin_degrees(angle)) };
        let left = -f64::from(image.hot_x) * scale.0;
        let top = -f64::from(image.hot_y) * scale.1;
        let right = left + f64::from(image.width) * scale.0;
        let bottom = top + f64::from(image.height) * scale.1;
        let mut rect = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (cx, cy) in [(left, top), (right, top), (left, bottom), (right, bottom)] {
            let (px, py) = (x + cx * turn.0 + cy * turn.1, y - cx * turn.1 + cy * turn.0);
            rect = [rect[0].min(px), rect[1].min(py), rect[2].max(px), rect[3].max(py)];
        }
        Some(Shape {
            rect: rect.map(|v| libm::round(v) as i32),
            image,
            x,
            y,
            scale,
            turn,
            fine: object.def.fine_collisions && !image.mask.is_empty(),
        })
    }

    pub(crate) fn prepare_obstacles(&mut self) {
        let frame = self.frame();
        let mut o = Obstacles {
            columns: frame.width.max(1) / CELL + 1,
            rows: frame.height.max(1) / CELL + 1,
            ..Default::default()
        };
        o.cells = alloc::vec![Vec::new(); (o.columns * o.rows) as usize];
        for b in self.layers.iter().flat_map(|l| &l.backdrops) {
            if b.def.backdrop.as_ref().is_some_and(|d| d.obstacle == 1) {
                let rect = [b.x, b.y, b.x + b.width, b.y + b.height];
                let index = o.rects.len() as u32;
                o.rects.push(rect);
                for cell in o.cells_of(rect) {
                    o.cells[cell].push(index);
                }
            }
        }
        self.obstacles = o;
    }

    fn hits_obstacle(&self, shape: &Shape) -> bool {
        let o = &self.obstacles;
        o.cells_of(shape.rect).any(|cell| {
            o.cells[cell].iter().any(|i| {
                any_pixel(shape.rect, o.rects[*i as usize], |x, y| shape.covers(x, y))
            })
        })
    }

    pub(crate) fn touches_backdrop(&self, slot: u16) -> bool {
        let Some(object) = self.object(slot) else { return false };
        self.shape(object, object.x, object.y).is_some_and(|s| self.hits_obstacle(&s))
    }

    /// Something a ball bounces from is in the way at this place.
    pub(crate) fn blocked_at(&self, slot: u16, x: i32, y: i32) -> bool {
        let Some(shape) = self.object(slot).and_then(|o| self.shape(o, x, y)) else { return false };
        self.hits_obstacle(&shape)
            || self.bounces_from(slot).iter().any(|info| !self.hits(slot, &shape, *info).is_empty())
    }

    /// Instances of an object or qualifier that touch this object.
    pub(crate) fn touching(&self, slot: u16, info: u16) -> Vec<u16> {
        let shape = self.object(slot).and_then(|o| self.shape(o, o.x, o.y));
        shape.map_or(Vec::new(), |s| self.hits(slot, &s, info))
    }

    fn hits(&self, slot: u16, shape: &Shape, info: u16) -> Vec<u16> {
        let mut hits = Vec::new();
        for other in self.members(&info).iter().flat_map(|m| self.instances(*m)) {
            let Some(object) = self.object(other).filter(|_| other != slot) else { continue };
            let Some(s) = self.shape(object, object.x, object.y) else { continue };
            if any_pixel(shape.rect, s.rect, |x, y| shape.covers(x, y) && s.covers(x, y)) {
                hits.push(other);
            }
        }
        hits
    }

    /// The mouse is over the object. Hidden objects count too: the game uses
    /// them as buttons.
    pub(crate) fn under_mouse(&self, slot: u16) -> bool {
        let Some(object) = self.object(slot) else { return false };
        let (x, y) = self.mouse();
        self.shape(object, object.x, object.y)
            .is_some_and(|s| any_pixel(s.rect, [x, y, x + 1, y + 1], |x, y| s.covers(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_and_rotation() {
        // 16x2 picture, only the left half is opaque.
        let image = ImageRef { width: 16, height: 2, mask: alloc::vec![0xFF, 0, 0xFF, 0], ..Default::default() };
        let shape = |turn| Shape {
            rect: [0, 0, 16, 2],
            image: &image,
            x: 0.0,
            y: 0.0,
            scale: (1.0, 1.0),
            turn,
            fine: true,
        };
        let flat = shape((1.0, 0.0));
        assert!(flat.covers(7, 1) && !flat.covers(8, 1) && !flat.covers(0, 2));
        // A quarter turn counter-clockwise points it upwards.
        let up = shape((0.0, 1.0));
        assert!(up.covers(0, -1) && up.covers(1, -8) && !up.covers(0, -9) && !up.covers(0, 1));
    }
}
