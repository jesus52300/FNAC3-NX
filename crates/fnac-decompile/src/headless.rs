//! Runs the event engine on the PC, without a window, for checks.
//!
//! The input can come from the simple `--click` / `--type` options or from a
//! script file, and any tick can be saved as a PNG.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use fusion_core::value::Number;
use fusion_core::vm::{Jump, Runtime};
use fusion_core::Game;

use crate::render::Renderer;

#[derive(Default)]
pub struct Options {
    pub ticks: u64,
    pub start_frame: usize,
    pub ini_load: Option<PathBuf>,
    pub ini_save: Option<PathBuf>,
    /// Image pack for the screenshots.
    pub assets: PathBuf,
    /// Ticks after which a screenshot is saved, and where to put them.
    pub shots: Vec<u64>,
    pub shot_dir: PathBuf,
    /// Object info numbers whose instances the report lists.
    pub watch: Vec<u16>,
    pub input: Vec<(u64, Input)>,
}

/// One scripted input. The tick says before which tick it is applied.
pub enum Input {
    Key(usize, bool),
    Move(f32, f32),
    Press,
    Global(usize, i32),
    Jump(usize),
    Shot,
}

/// Script lines are `<tick> <command> [arguments]`, `#` starts a comment:
///
/// ```text
/// 20 key 32 5      hold virtual key 32 for 5 ticks (default 2)
/// 30 move 186 504  put the mouse there
/// 40 click 186 504 move there and press the left button one tick later
/// 60 global 5 1    set global value 5 to 1
/// 70 frame 22      jump to frame 22
/// 80 shot          save a screenshot
/// ```
pub fn parse_script(text: &str) -> Result<Vec<(u64, Input)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let bad = || format!("input script line {}: {}", n + 1, line);
        let mut words = line.split_whitespace();
        let tick: u64 = words.next().and_then(|w| w.parse().ok()).ok_or_else(bad)?;
        let command = words.next().ok_or_else(bad)?;
        let args: Vec<i32> =
            words.map(|w| w.parse()).collect::<Result<_, _>>().map_err(|_| bad())?;
        match (command, args.as_slice()) {
            ("key", [code]) => press(&mut out, tick, *code as usize, 2),
            ("key", [code, hold]) => press(&mut out, tick, *code as usize, *hold as u64),
            ("move", [x, y]) => out.push((tick, Input::Move(*x as f32, *y as f32))),
            ("click", [x, y]) => click(&mut out, tick, *x as f32, *y as f32),
            ("global", [i, v]) => out.push((tick, Input::Global(*i as usize, *v))),
            ("frame", [i]) => out.push((tick, Input::Jump(*i as usize))),
            ("shot", []) => out.push((tick, Input::Shot)),
            _ => return Err(bad()),
        }
    }
    Ok(out)
}

fn press(out: &mut Vec<(u64, Input)>, tick: u64, code: usize, hold: u64) {
    out.push((tick, Input::Key(code & 255, true)));
    out.push((tick + hold.max(1), Input::Key(code & 255, false)));
}

/// Move first and press one tick later, so hover events run before the click.
pub fn click(out: &mut Vec<(u64, Input)>, tick: u64, x: f32, y: f32) {
    out.push((tick, Input::Move(x, y)));
    out.push((tick + 1, Input::Press));
}

/// Press the keys of `text`, one every `gap` ticks.
pub fn type_text(out: &mut Vec<(u64, Input)>, text: &str, at: u64, gap: u64) {
    for (i, ch) in text.chars().enumerate() {
        let code = if ch == '\n' { 13 } else { ch.to_ascii_uppercase() as usize };
        press(out, at + i as u64 * gap, code, 1);
    }
}

pub fn run(game: &Game, opts: &Options) -> Result<(), String> {
    if opts.start_frame >= game.frames.len() {
        return Err(format!("frame {} does not exist", opts.start_frame));
    }
    let mut rt = Runtime::new(game, 1);
    if let Some(path) = &opts.ini_load {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        rt.ini.load(&text);
        println!("ini load:  {} values from {}", rt.ini.values.len(), path.display());
    }
    let mut input: BTreeMap<u64, Vec<&Input>> = BTreeMap::new();
    for (tick, i) in &opts.input {
        input.entry(*tick).or_default().push(i);
    }
    let mut renderer = None;
    rt.enter_frame(opts.start_frame);
    let name = game.frames[opts.start_frame].name.clone();
    let mut done = 0u64;
    let started = std::time::Instant::now();
    let mut drawing = std::time::Duration::ZERO;
    while done < opts.ticks && !rt.quit {
        let mut shot = opts.shots.contains(&(done + 1));
        for i in input.get(&done).into_iter().flatten() {
            match i {
                Input::Key(code, down) => rt.input.keys[*code] = *down,
                Input::Move(x, y) => (rt.input.mouse_x, rt.input.mouse_y) = (*x, *y),
                Input::Press => rt.input.press(),
                Input::Global(index, v) => rt.globals[*index] = Number::Int(*v),
                Input::Jump(frame) => rt.jump = Some(Jump::Frame(*frame)),
                Input::Shot => shot = true,
            }
        }
        let jump = rt.jump.is_some();
        rt.tick();
        done += 1;
        if jump {
            println!("tick {}: jump to frame {} ({})", done, rt.frame_index, rt.frame().name);
        }
        if shot {
            let begin = std::time::Instant::now();
            if renderer.is_none() {
                renderer = Some(Renderer::open(&opts.assets).map_err(|e| {
                    format!("cannot read {}: {}", opts.assets.display(), e)
                })?);
            }
            let (w, h, rgba) = renderer.as_mut().unwrap().draw(&rt);
            let path = opts.shot_dir.join(format!("f{:02}_t{:05}.png", rt.frame_index, done));
            fs::create_dir_all(&opts.shot_dir).ok();
            fs::write(&path, fusion_format::png::encode_rgba(w, h, &rgba))
                .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
            println!("tick {}: {}", done, path.display());
            drawing += begin.elapsed();
        }
    }
    let spent = started.elapsed() - drawing;
    println!();
    println!("run:       frame {} \"{}\" for {} ticks", opts.start_frame, name, done);
    println!(
        "speed:     {:.3} ms per tick",
        spent.as_secs_f64() * 1000.0 / done.max(1) as f64
    );
    report(game, &rt, opts);
    if let Some(path) = &opts.ini_save {
        fs::write(path, rt.ini.text())
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        println!("ini save:  {} values to {}", rt.ini.values.len(), path.display());
    }
    Ok(())
}

fn report(game: &Game, rt: &Runtime, opts: &Options) {
    let mut sprites = Vec::new();
    rt.collect_sprites(&mut sprites);
    println!("end frame: {}", rt.frame_index);
    println!("objects:   {}", rt.objects.iter().flatten().count());
    println!("events:    {} ran, {} conditions tested", rt.events, rt.conditions);
    println!("globals:   {:?}", rt.globals.iter().map(|g| g.text()).collect::<Vec<_>>());
    println!("scroll:    ({}, {})", rt.scroll_x, rt.scroll_y);
    println!("sprites:   {}", sprites.len());
    println!("ini:       {} values (dirty {})", rt.ini.values.len(), rt.ini.dirty);
    println!("sounds:    {} playing, {} started", rt.sounds.playing.len(), rt.sounds.history.len());
    for c in &rt.sounds.playing {
        let name = game.sounds.iter().find(|s| s.handle == c.handle).map_or("?", |s| &s.name);
        println!(
            "  ch{:2} {:32} {:8.0} of {:.0} ms, vol {} pan {} hz {}",
            c.slot, name, c.position_ms, c.duration_ms, c.volume, c.pan, c.frequency
        );
    }
    for o in rt.objects.iter().flatten().filter(|o| opts.watch.contains(&o.def.handle)) {
        println!(
            "watch {} {:?}: at ({}, {}) layer {} visible {} alpha {} direction {} image {:?}",
            o.def.handle, o.def.name, o.x, o.y, o.layer, o.visible, o.alpha, o.direction, o.image
        );
        println!(
            "  values {:?} flags {:#x} counter {} strings {:?} text {:?}",
            o.values.iter().map(|v| v.text()).collect::<Vec<_>>(),
            o.flags,
            o.counter.text(),
            o.strings,
            o.text.text
        );
        println!("  {:?} {:?}", o.animation, o.movement);
    }
    if std::env::var_os("FNAC_DEBUG_SPRITES").is_some() {
        for s in &sprites {
            println!("SPR {:?}", s);
        }
    }
    println!();
    println!("{}", rt.missing_report());
}
