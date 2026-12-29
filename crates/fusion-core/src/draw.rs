//! The sprite list of the running frame for the renderers.

use alloc::string::String;
use alloc::vec::Vec;

use crate::model::{CounterDef, TextBlitterDef};
use crate::value::{cos_degrees, sin_degrees, Number};
use crate::vm::{Object, Runtime, ACTIVE, COUNTER, TEXT};

/// Blend modes.
pub const BLEND_NORMAL: u32 = 0;
pub const BLEND_ADD: u32 = 1;
pub const BLEND_SUBTRACT: u32 = 2;
/// `|picture - background|`.
pub const BLEND_DIFFERENCE: u32 = 3;

/// Shader effects.
pub const EFFECT_NONE: u32 = 0;
/// Mix with a colour: `p0..p2` colour, `p3` amount.
pub const EFFECT_MASK: u32 = 1;
/// Subtract the key image, wrapping below zero.
pub const EFFECT_SCRAMBLE: u32 = 2;
/// Blur along a line: `p0`, `p1` half its length in texture units, `p2` the
/// weight of the two samples next to the middle.
pub const EFFECT_BLUR: u32 = 3;
/// Multiply with one minus the alpha of the key image. The key image pixel is
/// `(u * p0 + p2, v * p1 + p3)`, all in image pixels.
pub const EFFECT_LIGHT: u32 = 4;
/// Dark noise: `p0` seed, `p1` strength.
pub const EFFECT_GRAIN: u32 = 5;
/// Draw the colour `p0` as `p1`, then mix with the colour `p2` by the amount
/// `p3`. The colours are `red + green * 256 + blue * 65536`.
pub const EFFECT_REPLACE: u32 = 6;

/// `Sprite::image` of a rectangle in one colour.
pub const WHITE_IMAGE: u16 = u16::MAX;
/// `Sprite::image` of everything drawn before this sprite.
pub const SCREEN_IMAGE: u16 = u16::MAX - 1;

/// One picture to draw. `FnacSprite` in `nro/source/main.cpp` has the same
/// layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Sprite {
    /// Image bank indexes.
    pub image: u16,
    pub key_image: u16,
    /// Place in the window, before the rotation.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Part of the image in image pixels. `u0 > u1` mirrors it.
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
    pub blend: u32,
    pub effect: u32,
    pub p0: f32,
    pub p1: f32,
    pub p2: f32,
    pub p3: f32,
    /// Counter-clockwise, in degrees, around the pivot.
    pub angle: f32,
    /// Relative to `x` and `y`.
    pub pivot_x: f32,
    pub pivot_y: f32,
}

impl Sprite {
    /// The DirBlur shaders. "x2" has five samples and "x3" seven.
    fn blur(&mut self, name: &str, length: u32, angle: u32) {
        let length = f64::from(f32::from_bits(length));
        let angle = f64::from(f32::from_bits(angle));
        self.effect = EFFECT_BLUR;
        self.p0 = (cos_degrees(angle) * length) as f32;
        self.p1 = (sin_degrees(angle) * length) as f32;
        self.p2 = if name.contains("x2") { 0.0 } else { 1.0 };
    }
}

/// Characters of a counter in the order of its images.
const COUNTER_CHARACTERS: &str = "0123456789-+.e";

impl<'a> Runtime<'a> {
    /// Fill `out` with the visible sprites, back to front.
    pub fn collect_sprites(&self, out: &mut Vec<Sprite>) {
        out.clear();
        for layer in self.layers.iter().filter(|l| l.visible) {
            let left = (self.scroll_x as f32 * layer.x_coeff) as i32;
            let top = (self.scroll_y as f32 * layer.y_coeff) as i32;
            for b in &layer.backdrops {
                let Some(image) = b.image else { continue };
                let [red, green, blue] = b.def.ink_rgb;
                self.push(out, Sprite {
                    x: b.x - left,
                    y: b.y - top,
                    width: b.width,
                    height: b.height,
                    red,
                    green,
                    blue,
                    alpha: 255,
                    blend: blend(u32::from(b.def.ink_effect)),
                    ..self.whole_image(image)
                });
            }
            let first = out.len();
            for object in layer.objects.iter().filter_map(|s| self.object(*s)) {
                if !object.visible || object.alpha >= 255 {
                    continue;
                }
                let base = self.style(object);
                let (x, y) = (object.x - left, object.y - top);
                match object.def.object_type {
                    ACTIVE => self.push_active(out, object, base, x, y),
                    COUNTER => self.push_counter(out, object, base, x, y),
                    TEXT => self.push_text(out, object, base, x, y),
                    _ => {}
                }
            }
            if layer.ink == BLEND_SUBTRACT {
                combine_shade(out, first);
            }
        }
        // The blur of a whole frame. The renderers do the PixelScaler shader.
        let shader = self.frame_shader().and_then(|s| self.game.shaders.get(s as usize));
        if let (Some(name), [length, angle, ..]) =
            (shader.map(|s| s.name.as_str()), self.frame_effect_params.as_slice())
        {
            if name.starts_with("DirBlur") {
                let (width, height) = (self.game.meta.window_width, self.game.meta.window_height);
                let mut screen = Sprite {
                    image: SCREEN_IMAGE,
                    width,
                    height,
                    u1: width as f32,
                    v1: height as f32,
                    red: 255,
                    green: 255,
                    blue: 255,
                    alpha: 255,
                    ..Default::default()
                };
                screen.blur(name, *length, *angle);
                out.push(screen);
            }
        }
    }

    /// Add a sprite when a part of it is inside the window.
    fn push(&self, out: &mut Vec<Sprite>, s: Sprite) {
        // A rotated sprite stays within its diagonal around the pivot.
        let extra = if s.angle != 0.0 { s.width + s.height } else { 0 };
        let meta = &self.game.meta;
        if s.width > 0
            && s.height > 0
            && s.x < meta.window_width + extra
            && s.y < meta.window_height + extra
            && s.x + s.width + extra > 0
            && s.y + s.height + extra > 0
        {
            out.push(s);
        }
    }

    fn whole_image(&self, image: u16) -> Sprite {
        let size = self.game.images.get(image as usize).map_or((0, 0), |i| (i.width, i.height));
        Sprite {
            image,
            width: i32::from(size.0),
            height: i32::from(size.1),
            u1: f32::from(size.0),
            v1: f32::from(size.1),
            ..Default::default()
        }
    }

    /// Colour, blending and shader of an object.
    fn style(&self, object: &Object) -> Sprite {
        let def = object.def;
        let [red, green, blue] = def.ink_rgb;
        let mut s = Sprite {
            red,
            green,
            blue,
            alpha: (255 - object.alpha.clamp(0, 255)) as u8,
            blend: blend(u32::from(def.ink_effect)),
            ..Default::default()
        };
        let shader = object.effect.and_then(|e| self.game.shaders.get(e as usize));
        let param = |name: &str| self.effect_param(object, name).map_or(0, |(_, raw)| raw);
        match shader.map_or("", |s| s.name.split('.').next().unwrap_or("")) {
            "Difference" => s.blend = BLEND_DIFFERENCE,
            "SimpleMask" => {
                let color = param("fC").to_le_bytes().map(|c| f32::from(c) / 255.0);
                s.effect = EFFECT_MASK;
                [s.p0, s.p1, s.p2] = [color[0], color[1], color[2]];
                s.p3 = f32::from_bits(param("fFade"));
            }
            "PixelScrambleRev" => {
                s.effect = EFFECT_SCRAMBLE;
                s.key_image = self.image_index(param("key") as u16).unwrap_or(0);
            }
            // The renderer swaps `u0` and `u1`.
            "FlipX" => s.u0 = 1.0,
            // shortcut: the switches iR, iG, iB and iInvert are on and iA is
            // off in every use, read them when a use differs.
            "GrainPS2" => {
                s.effect = EFFECT_GRAIN;
                s.p0 = f32::from_bits(param("fSeed"));
                s.p1 = f32::from_bits(param("fStrength"));
            }
            name if name.starts_with("DirBlur") => s.blur(name, param("fCoeff"), param("fAngle")),
            _ => {}
        }
        // Only the boss of frame 17 does this. Its other shader is SimpleMask.
        if let Some((from, to)) = object.replaced_color {
            s.effect = EFFECT_REPLACE;
            [s.p0, s.p1, s.p2] = [from, to, param("fC")].map(|c| (c & 0xFF_FFFF) as f32);
        }
        s
    }

    fn push_active(&self, out: &mut Vec<Sprite>, object: &Object, style: Sprite, x: i32, y: i32) {
        let Some(index) = object.image else { return };
        let Some(image) = self.game.images.get(index as usize) else { return };
        let scaled = |v: i16, scale: f32| libm::roundf(f32::from(v) * scale) as i32;
        let (hot_x, hot_y) = (scaled(image.hot_x, object.scale_x), scaled(image.hot_y, object.scale_y));
        let whole = self.whole_image(index);
        let (u0, u1) = if style.u0 > 0.0 { (whole.u1, 0.0) } else { (0.0, whole.u1) };
        self.push(out, Sprite {
            image: index,
            x: x - hot_x,
            y: y - hot_y,
            width: scaled(image.width, object.scale_x),
            height: scaled(image.height, object.scale_y),
            u0,
            u1,
            v1: whole.v1,
            angle: object.angle,
            pivot_x: hot_x as f32,
            pivot_y: hot_y as f32,
            ..style
        });
    }

    /// A counter: its place is the lower right corner of the number or the
    /// upper left corner of the bar.
    fn push_counter(&self, out: &mut Vec<Sprite>, object: &Object, style: Sprite, x: i32, y: i32) {
        let Some(counter) = &object.def.counter else { return };
        if counter.display_type == 3 {
            let range = f64::from(counter.maximum - counter.minimum);
            let part = (object.counter.float() - f64::from(counter.minimum)) / range;
            let [red, green, blue] = counter.color;
            let width = (f64::from(counter.width) * part) as i32;
            let bar = Sprite { x, y, width, height: counter.height, red, green, blue, ..style };
            self.push(out, Sprite { image: WHITE_IMAGE, u1: 1.0, v1: 1.0, ..bar });
        }
        if counter.display_type != 1 {
            return;
        }
        let glyphs: Vec<Sprite> = counter_text(counter, object.counter)
            .chars()
            .filter_map(|c| COUNTER_CHARACTERS.find(c))
            .filter_map(|i| self.image_index(*counter.images.get(i)? as u16))
            .map(|image| self.whole_image(image))
            .collect();
        let mut right = x - glyphs.iter().map(|g| g.width).sum::<i32>();
        for g in glyphs {
            let (at, w) = (right, g.width);
            right += w;
            let place = Sprite { x: at, y: y - g.height, width: w, height: g.height, ..style };
            self.push(out, Sprite { image: g.image, u0: 0.0, v0: 0.0, u1: g.u1, v1: g.v1, ..place });
        }
    }

    fn push_text(&self, out: &mut Vec<Sprite>, object: &Object, style: Sprite, x: i32, y: i32) {
        let Some(def) = &object.def.text_blitter else { return };
        let Some(image) = self.image_index(def.image) else { return };
        let state = &object.text;
        let (cw, ch) = (def.char_width.max(1), def.char_height.max(1));
        let (step_x, step_y) = (cw + def.x_spacing, ch + def.y_spacing);
        let columns = (def.image_width / cw).max(1);
        let lines = wrap(&state.text, if state.wrap { (def.width / step_x.max(1)).max(1) } else { i32::MAX });
        let align = |mode: i32, room: i32| match mode {
            1 => room / 2,
            2 => room,
            _ => 0,
        };
        let top = align(def.vertical_align, def.height - lines.len() as i32 * step_y);
        let [red, green, blue] = state.color;
        for (row, line) in lines.iter().enumerate() {
            let left = align(def.horizontal_align, def.width - line.chars().count() as i32 * step_x);
            for (column, c) in line.chars().enumerate() {
                let code = c as i32 - def.char_offset;
                let Some(glyph) = def.charmap.chars().position(|m| m as i32 == code) else { continue };
                let glyph = glyph as i32;
                let u0 = (glyph % columns * cw + def.image_offset_x) as f32;
                let v0 = (glyph / columns * ch + def.image_offset_y) as f32;
                let char_x = left + column as i32 * step_x;
                self.push(out, Sprite {
                    image,
                    x: x + char_x,
                    y: y + top + row as i32 * step_y + self.wave(object, char_x),
                    width: cw,
                    height: ch,
                    u0,
                    v0,
                    u1: u0 + cw as f32,
                    v1: v0 + ch as f32,
                    red,
                    green,
                    blue,
                    ..style
                });
            }
        }
    }

    /// Vertical offset of a character in the sine wave animation.
    fn wave(&self, object: &Object, x: i32) -> i32 {
        let state = &object.text;
        if state.animation != 2 {
            return 0;
        }
        let param = |i: usize| f64::from(state.params.get(i).copied().unwrap_or(0));
        let phase = f64::from(self.time) / f64::from(state.speed.max(1)) + f64::from(x);
        libm::round(libm::sin(phase / param(1).max(1.0)) * param(2)) as i32
    }

    /// Place and size of a visible text in the window, for the frontend.
    pub fn text_on_screen(&self, width: i32, height: i32) -> bool {
        self.objects.iter().flatten().any(|o| {
            let size = |d: &TextBlitterDef| (d.width, d.height);
            let (x, y) = (o.x - self.scroll_x, o.y - self.scroll_y);
            o.visible
                && !o.destroyed
                && !o.text.text.trim().is_empty()
                && o.def.text_blitter.as_ref().map(size).is_some_and(|(w, h)| {
                    x + w > 0 && x < width && y + h > 0 && y < height
                })
        })
    }
}

/// Turn the sprites of a layer that is subtracted as a whole into one sprite.
///
/// shortcut: the only such layer is the darkness of the night (frame 9): a
/// shade picture with the black light of the flashlight on top. A layer with
/// other contents needs a render target of its own.
fn combine_shade(out: &mut Vec<Sprite>, first: usize) {
    let light = (out.len() > first + 1).then(|| out[first + 1]);
    out.truncate(first + 1);
    let Some(shade) = out.get_mut(first) else { return };
    shade.blend = BLEND_SUBTRACT;
    if let Some(light) = light {
        let map = |shade: [f32; 4], light: [f32; 4]| {
            // Shade pixel -> window -> light pixel.
            let [at, size, from, to] = shade;
            let [light_at, light_size, light_from, light_to] = light;
            let step = size / (to - from) * (light_to - light_from) / light_size;
            let start = (at - light_at) / light_size * (light_to - light_from) + light_from;
            (step, start - from * step)
        };
        let axis_x = |s: &Sprite| [s.x as f32, s.width as f32, s.u0, s.u1];
        let axis_y = |s: &Sprite| [s.y as f32, s.height as f32, s.v0, s.v1];
        shade.effect = EFFECT_LIGHT;
        shade.key_image = light.image;
        (shade.p0, shade.p2) = map(axis_x(shade), axis_x(&light));
        (shade.p1, shade.p3) = map(axis_y(shade), axis_y(&light));
    }
}

pub(crate) fn blend(ink: u32) -> u32 {
    match ink {
        9 => BLEND_ADD,
        11 => BLEND_SUBTRACT,
        _ => BLEND_NORMAL,
    }
}

fn counter_text(counter: &CounterDef, value: Number) -> String {
    // Low nibble: number of digits, bit 11: fill up with zeros.
    let digits = (counter.flags & 0x0F) as usize;
    let text = value.text();
    if counter.flags & 0x0800 == 0 || digits == 0 {
        return text;
    }
    let (sign, number) = match text.strip_prefix('-') {
        Some(number) => ("-", number),
        None => ("", text.as_str()),
    };
    alloc::format!("{}{:0>2$}", sign, number, digits)
}

/// Split a text into lines of at most `width` characters, between words when
/// a line has a space.
fn wrap(text: &str, width: i32) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let mut rest: Vec<char> = line.chars().filter(|c| *c != '\r').collect();
        while rest.len() as i64 > i64::from(width) {
            let width = width as usize;
            let end = rest[..=width].iter().rposition(|c| *c == ' ').filter(|e| *e > 0).unwrap_or(width);
            let next = rest.split_off(end);
            lines.push(rest.into_iter().collect());
            rest = next;
            if rest.first() == Some(&' ') {
                rest.remove(0);
            }
        }
        lines.push(rest.into_iter().collect());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_wraps_between_words() {
        assert_eq!(wrap("one two three\r\nx", 7), ["one two", "three", "x"]);
        assert_eq!(wrap("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(wrap("a b", i32::MAX), ["a b"]);
    }

    #[test]
    fn light_in_the_shade() {
        let shade = Sprite { x: -10, width: 100, height: 50, u1: 100.0, v1: 50.0, ..Default::default() };
        let light = Sprite { image: 7, x: 20, y: 5, width: 30, height: 10, u1: 60.0, v1: 10.0, ..Default::default() };
        let mut out = alloc::vec![Sprite::default(), shade, light];
        combine_shade(&mut out, 1);
        assert_eq!((out.len(), out[1].blend, out[1].key_image), (2, BLEND_SUBTRACT, 7));
        // Window (35, 10) is the shade pixel (45, 10) and the light's centre.
        let s = out[1];
        assert_eq!((45.0 * s.p0 + s.p2, 10.0 * s.p1 + s.p3), (30.0, 5.0));
        // Without the light only the shade is left.
        out.truncate(2);
        out[1] = shade;
        combine_shade(&mut out, 1);
        assert_eq!((out[1].blend, out[1].effect), (BLEND_SUBTRACT, EFFECT_NONE));
    }

    #[test]
    fn counter_digits() {
        let counter = CounterDef { flags: 0x0803, ..Default::default() };
        assert_eq!(counter_text(&counter, Number::Int(7)), "007");
        assert_eq!(counter_text(&counter, Number::Int(-7)), "-007");
        assert_eq!(counter_text(&CounterDef::default(), Number::Int(7)), "7");
    }

    #[test]
    fn blur_of_the_two_shaders() {
        let (mut two, mut three) = (Sprite::default(), Sprite::default());
        two.blur("DirBlur x2.fx", 0.005f32.to_bits(), 0f32.to_bits());
        three.blur("DirBlur x3.fx", 0.005f32.to_bits(), 90f32.to_bits());
        assert_eq!((two.p0, two.p1, two.p2), (0.005, 0.0, 0.0));
        assert!(three.p0.abs() < 1e-6 && (three.p1 - 0.005).abs() < 1e-6 && three.p2 == 1.0);
    }
}
