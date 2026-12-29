//! Software renderer for headless screenshots.
//!
//! It draws the same sprite list and the same `assets.fnac` pixels as the
//! Switch frontend, at the size of the game window, so a frame can be checked
//! on the PC without a console or an emulator.

use std::collections::HashMap;
use std::path::Path;

use fusion_core::draw::*;
use fusion_core::vm::Runtime;
use fusion_format::assets::AssetReader;

struct Texture {
    width: i32,
    height: i32,
    rgba: Vec<u8>,
}

impl Texture {
    fn pixel(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (u.floor() as i32).clamp(0, self.width - 1);
        let y = (v.floor() as i32).clamp(0, self.height - 1);
        let at = ((y * self.width + x) * 4) as usize;
        [0, 1, 2, 3].map(|i| f32::from(self.rgba[at + i]))
    }
}

/// Random number 0..1 of GrainPS2.fx for a place in the texture.
fn grain(x: f32, y: f32) -> f32 {
    let a = [97.409_09, 148.413_16, 56.205_41, 44.687_805_f32];
    let mut r = [x, y, x, y];
    for i in 0..12 {
        let dot: f32 = r.iter().zip(a).map(|(r, a)| r * a).sum();
        r[i % 4] = dot - dot.floor();
    }
    r[0]
}

pub struct Renderer {
    assets: AssetReader,
    textures: HashMap<u16, Option<Texture>>,
    sprites: Vec<Sprite>,
}

/// Fusion's PixelScaler shader shows this part of the window, four times larger.
const ZOOM: i32 = 4;

impl Renderer {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        Ok(Renderer {
            assets: AssetReader::open(path)?,
            textures: HashMap::new(),
            sprites: Vec::new(),
        })
    }

    fn load(&mut self, index: u16) {
        if self.textures.contains_key(&index) {
            return;
        }
        if index == WHITE_IMAGE {
            let white = Texture { width: 1, height: 1, rgba: vec![255; 4] };
            self.textures.insert(index, Some(white));
            return;
        }
        let texture = match self.assets.read(index as usize) {
            Ok(Some((w, h, rgba))) => Some(Texture { width: w as i32, height: h as i32, rgba }),
            Ok(None) => None,
            Err(e) => {
                eprintln!("warning: image {}: {}", index, e);
                None
            }
        };
        self.textures.insert(index, texture);
    }

    /// Draw the current state. Returns the window size and RGBA8 pixels.
    pub fn draw(&mut self, rt: &Runtime) -> (u32, u32, Vec<u8>) {
        let width = rt.game.meta.window_width.max(1);
        let height = rt.game.meta.window_height.max(1);
        let [r, g, b, _] = rt.background;
        let mut canvas = [r, g, b, 255].repeat((width * height) as usize);

        let mut sprites = std::mem::take(&mut self.sprites);
        rt.collect_sprites(&mut sprites);
        for s in &sprites {
            if s.image == SCREEN_IMAGE {
                let screen = Texture { width, height, rgba: canvas.clone() };
                self.textures.insert(s.image, Some(screen));
            }
            self.load(s.image);
            if matches!(s.effect, EFFECT_SCRAMBLE | EFFECT_LIGHT) {
                self.load(s.key_image);
            }
            self.sprite(s, &mut canvas, width, height);
        }
        self.sprites = sprites;

        if rt.frame_shader() == Some(7) {
            if let Some(grid) = rt.frame_shader_image() {
                self.load(grid);
                canvas = self.pixel_scaler(&canvas, grid, width, height);
            }
        }
        // The fade-in starts from black.
        let light = 1.0 - rt.fade();
        if light < 1.0 {
            for c in canvas.chunks_exact_mut(4).flat_map(|p| &mut p[..3]) {
                *c = (f32::from(*c) * light) as u8;
            }
        }
        (width as u32, height as u32, canvas)
    }

    fn sprite(&self, s: &Sprite, canvas: &mut [u8], cw: i32, ch: i32) {
        let Some(Some(tex)) = self.textures.get(&s.image) else { return };
        let key = match self.textures.get(&s.key_image) {
            Some(Some(k)) => Some(k),
            _ => None,
        };
        let (sin, cos) = s.angle.to_radians().sin_cos();
        let reach = if s.angle != 0.0 { s.width + s.height } else { 0 };
        let (x0, x1) = ((s.x - reach).max(0), (s.x + s.width + reach).min(cw));
        let (y0, y1) = ((s.y - reach).max(0), (s.y + s.height + reach).min(ch));
        let (center_x, center_y) = (s.x as f32 + s.pivot_x, s.y as f32 + s.pivot_y);
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - center_x, y as f32 + 0.5 - center_y);
                let u = (dx * cos - dy * sin + s.pivot_x) / s.width as f32;
                let v = (dx * sin + dy * cos + s.pivot_y) / s.height as f32;
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let (u, v) = (s.u0 + (s.u1 - s.u0) * u, s.v0 + (s.v1 - s.v0) * v);
                let mut texel = tex.pixel(u, v);
                match (s.effect, key) {
                    (EFFECT_MASK, _) => {
                        for (c, m) in texel.iter_mut().zip([s.p0, s.p1, s.p2]) {
                            *c += (m * 255.0 - *c) * s.p3;
                        }
                    }
                    (EFFECT_SCRAMBLE, Some(k)) => {
                        let k = k.pixel(u, v);
                        for i in 0..3 {
                            texel[i] -= k[i];
                            if texel[i] < 0.0 {
                                texel[i] += 256.0;
                            }
                        }
                    }
                    (EFFECT_LIGHT, Some(k)) => {
                        let light = k.pixel(u * s.p0 + s.p2, v * s.p1 + s.p3)[3] / 255.0;
                        texel = texel.map(|c| c * (1.0 - light));
                        texel[3] = 255.0;
                    }
                    (EFFECT_BLUR, _) => {
                        for t in [-1.0, -0.66, -0.33, 0.33, 0.66, 1.0f32] {
                            let (w, h) = (tex.width as f32, tex.height as f32);
                            let more = tex.pixel(u + s.p0 * t * w, v + s.p1 * t * h);
                            let weight = if t.abs() < 0.5 { s.p2 } else { 1.0 };
                            for (c, m) in texel.iter_mut().zip(more) {
                                *c += m * weight;
                            }
                        }
                        texel = texel.map(|c| c / (5.0 + 2.0 * s.p2));
                    }
                    (EFFECT_GRAIN, _) => {
                        let at = (u / tex.width as f32 + s.p0, v / tex.height as f32 + s.p0);
                        let light = (1.0 - grain(at.0, at.1) * s.p1).max(0.0);
                        for c in &mut texel[..3] {
                            *c *= light;
                        }
                    }
                    (EFFECT_REPLACE, _) => {
                        let color = |packed: f32| {
                            let c = (packed as u32).to_le_bytes();
                            [c[0], c[1], c[2]].map(f32::from)
                        };
                        // BC1 moves the colours of the picture a little.
                        if texel.iter().zip(color(s.p0)).all(|(c, f)| (c - f).abs() < 16.0) {
                            texel[..3].copy_from_slice(&color(s.p1));
                        }
                        for (c, m) in texel.iter_mut().zip(color(s.p2)) {
                            *c += (m - *c) * s.p3;
                        }
                    }
                    _ => {}
                }
                let alpha = texel[3] / 255.0 * f32::from(s.alpha) / 255.0;
                let d = ((y * cw + x) * 4) as usize;
                for (i, tint) in [s.red, s.green, s.blue].into_iter().enumerate() {
                    let src = texel[i] * f32::from(tint) / 255.0;
                    let dst = f32::from(canvas[d + i]);
                    let out = match s.blend {
                        BLEND_ADD => src * alpha + dst,
                        BLEND_SUBTRACT => dst - src * alpha * dst / 255.0,
                        // The GPU has no absolute value. This is the same for
                        // black and white and close in between.
                        BLEND_DIFFERENCE => src * alpha + dst - 2.0 * src * alpha * dst / 255.0,
                        _ => src * alpha + dst * (1.0 - alpha),
                    };
                    canvas[d + i] = (out + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    /// PixelScaler.fx: enlarge the top-left part and subtract the grid image.
    fn pixel_scaler(&self, canvas: &[u8], grid: u16, cw: i32, ch: i32) -> Vec<u8> {
        let mut out = canvas.to_vec();
        let grid = self.textures.get(&grid).and_then(|t| t.as_ref());
        for y in 0..ch {
            for x in 0..cw {
                let s = (((y / ZOOM) * cw + x / ZOOM) * 4) as usize;
                let d = ((y * cw + x) * 4) as usize;
                for i in 0..3 {
                    let sub = match grid {
                        Some(g) if x < g.width && y < g.height => {
                            g.rgba[((y * g.width + x) * 4) as usize + i]
                        }
                        _ => 0,
                    };
                    out[d + i] = canvas[s + i].saturating_sub(sub);
                }
            }
        }
        out
    }
}
