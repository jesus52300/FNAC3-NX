//! `fnac-decompile` — read the user's own Five Nights at Candy's 3 EXE and
//! produce the runtime IR, images and sounds.
//!
//! The repository never contains game data. Run this on your machine with a
//! copy of the game you own:
//!
//! ```text
//! fnac-decompile "Five Nights at Candy's 3.exe" --out work
//! ```

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use fusion_format::{decompile, DecompileOptions};

fn usage() -> ! {
    eprintln!(
        "fnac-decompile <game.exe> [options]

Options:
  --out <dir>       Write game.json, assets and report.json here (default: work)
  --no-images       Skip PNG image extraction
  --no-assets       Skip the BC1/BC3 image pack (assets.fnac)
  --no-sounds       Skip sound extraction
  --max-images <n>  Decode only the first n images (debugging)
  --preview <n>     Compose frame n into preview.bin and preview.png
  --run <ticks>     Run the event engine for n ticks and print a report
  --start-frame <n> Frame to start the run on (default: 0)
  --click <x>,<y>   Headless test: put the mouse there and click at tick 5
  --type <text>     Headless test: press these keys from tick 20, one per tick
  --type-at <n>     Tick to start typing (default: 20)
  --key-gap <n>     Ticks between keys while typing (default: 2)
  --ini-load <file> Headless test: load this INI file into the Ini object first
  --ini-save <file> Headless test: write the Ini object state to this file after the run
  --ir-only         Do not write images or sounds
  -h, --help        Show this help"
    );
    std::process::exit(2);
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut exe: Option<PathBuf> = None;
    let mut out = PathBuf::from("work");
    let mut opts = DecompileOptions::default();
    let mut out_dir: Option<PathBuf> = None;
    let mut run_ticks: Option<u64> = None;
    let mut start_frame: usize = 0;
    // Headless input: place the virtual mouse at (x, y) and click once.
    let mut click: Option<(f32, f32)> = None;
    let mut typed = String::new();
    let mut type_at: u64 = 20;
    let mut key_gap: u64 = 2;
    let mut ini_load: Option<PathBuf> = None;
    let mut ini_save: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => usage(),
            "--out" => out = PathBuf::from(args.next().unwrap_or_else(|| usage())),
            "--no-images" => opts.want_images = false,
            "--no-assets" => opts.want_assets = false,
            "--no-sounds" => opts.want_sounds = false,
            "--preview" => {
                let n = args
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or_else(|| usage());
                opts.preview_frame = Some(n);
            }
            "--max-images" => {
                let n = args
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or_else(|| usage());
                opts.max_images = Some(n);
            }
            "--run" => {
                run_ticks = Some(
                    args.next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or_else(|| usage()),
                );
            }
            "--start-frame" => {
                start_frame = args
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or_else(|| usage());
            }
            "--click" => {
                let v = args.next().unwrap_or_else(|| usage());
                let mut parts = v.split(',');
                let x = parts.next().and_then(|s| s.trim().parse::<f32>().ok());
                let y = parts.next().and_then(|s| s.trim().parse::<f32>().ok());
                match (x, y) {
                    (Some(x), Some(y)) => click = Some((x, y)),
                    _ => usage(),
                }
            }
            "--type" => {
                typed = args.next().unwrap_or_else(|| usage());
            }
            "--type-at" => {
                type_at = args
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or_else(|| usage());
            }
            "--key-gap" => {
                key_gap = args
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|v| *v > 1)
                    .unwrap_or_else(|| usage());
            }
            "--ini-load" => {
                ini_load = Some(PathBuf::from(args.next().unwrap_or_else(|| usage())));
            }
            "--ini-save" => {
                ini_save = Some(PathBuf::from(args.next().unwrap_or_else(|| usage())));
            }
            "--ir-only" => {
                opts.want_images = false;
                opts.want_sounds = false;
            }
            other if exe.is_none() => exe = Some(PathBuf::from(other)),
            other => {
                eprintln!("unexpected argument: {}", other);
                usage();
            }
        }
    }

    let Some(exe) = exe else { usage() };
    fs::create_dir_all(&out).ok();
    if opts.want_images || opts.want_sounds || opts.want_assets || opts.preview_frame.is_some() {
        out_dir = Some(out.clone());
    }
    opts.assets_dir = out_dir;

    eprintln!("reading {}", exe.display());
    let (game, report) = match decompile(&exe, &opts) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::FAILURE;
        }
    };

    let json = serde_json::to_vec_pretty(&game).expect("serialize game");
    if let Err(e) = fs::write(out.join("game.json"), &json) {
        eprintln!("error: cannot write game.json: {}", e);
        return ExitCode::FAILURE;
    }
    let pack = fusion_core::bin::encode(&game);
    match fusion_core::bin::decode(&pack) {
        Ok(check)
            if check.frames.len() == game.frames.len()
                && check.objects.len() == game.objects.len()
                && check.images.len() == game.images.len() =>
        {
            // Run the decoded copy, exactly like the Switch runtime will.
            let mut rt = fusion_core::vm::Runtime::new(&check);
            rt.enter_frame(9.min(check.frames.len().saturating_sub(1)));
            for _ in 0..60 {
                rt.tick();
            }
        }
        Ok(_) => {
            eprintln!("error: packed IR does not round-trip");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("error: packed IR does not decode: {}", e);
            return ExitCode::FAILURE;
        }
    }
    if let Err(e) = fs::write(out.join("game.fnac"), &pack) {
        eprintln!("error: cannot write game.fnac: {}", e);
        return ExitCode::FAILURE;
    }
    if let Err(e) = fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report).unwrap())
    {
        eprintln!("error: cannot write report.json: {}", e);
        return ExitCode::FAILURE;
    }

    println!("game:      {}", game.meta.name);
    println!("build:     {}", game.meta.build);
    println!("objects:   {}", game.objects.len());
    println!("frames:    {}", game.frames.len());
    println!("events:    {} conditions, {} actions", report.conditions, report.actions);
    println!("images:    {} ({} written)", report.images, report.images_written);
    println!("sounds:    {} ({} written)", report.sounds, report.sounds_written);
    println!("warnings:  {}", report.warnings.len());
    println!("IR:        {}", out.join("game.json").display());
    println!("packed IR: {}", out.join("game.fnac").display());

    if report.assets_written > 0 || opts.want_assets {
        println!("pack:      {} ({} textures)", out.join("assets.fnac").display(), report.assets_written);
    }

    if !report.warnings.is_empty() {
        println!("\nfirst warnings:");
        for w in report.warnings.iter().take(10) {
            println!("  - {}", w);
        }
    }
    if let Some(ticks) = run_ticks {
        let mut rt = fusion_core::vm::Runtime::new(&game);
        if let Some(path) = &ini_load {
            match fs::read_to_string(path) {
                Ok(text) => {
                    rt.ini_load(&text);
                    println!("ini load:  {} values from {}", rt.ini_values.len(), path.display());
                }
                Err(e) => eprintln!("warning: cannot read {}: {}", path.display(), e),
            }
        }
        if start_frame >= game.frames.len() {
            eprintln!("error: frame {} does not exist", start_frame);
            return ExitCode::FAILURE;
        }
        rt.enter_frame(start_frame);
        if let Some((x, y)) = click {
            rt.mouse_x = x;
            rt.mouse_y = y;
        }
        let name = game.frames[start_frame].name.clone();
        let mut done = 0u64;
        while done < ticks && !rt.quit {
            // Press on tick 5, release on tick 6, so hover events run first.
            if click.is_some() && done == 5 {
                rt.mouse_left_pressed = true;
                rt.mouse_left = true;
            }
            if click.is_some() && done == 6 {
                rt.mouse_left = false;
            }
            // Type one key per tick: press at an even tick, release at the next.
            for (i, ch) in typed.chars().enumerate() {
                let code = if ch == '\n' {
                    13
                } else {
                    ch.to_ascii_uppercase() as usize
                };
                if code < 256 {
                    if done == type_at + (i as u64) * key_gap {
                        rt.keys_down[code] = true;
                    } else if done == type_at + 1 + (i as u64) * key_gap {
                        rt.keys_down[code] = false;
                    }
                }
            }
            rt.tick();
            done += 1;
            if let Some(next) = rt.frame_jump.take() {
                println!("tick {}: jump to frame {} ({})", done, next, game.frames[next].name);
                rt.enter_frame(next);
            }
        }
        println!();
        println!("run:       frame {} \"{}\" for {} ticks", start_frame, name, done);
        println!("instances: {}", rt.instances.len());
        println!("events:    {} ran, {} conditions evaluated", rt.events_run, rt.conditions_evaluated);
        println!("globals:   {:?}", rt.globals);
        let mut sprites = vec![fusion_core::vm::Sprite::default(); 8192];
        let n = rt.collect_sprites(&mut sprites);
        println!("sprites:   {}", n);
        println!("sounds:    {} playing ({} plays requested)", rt.channels.len(), rt.sound_plays.len());
        println!("ini:       {} values (dirty {})", rt.ini_values.len(), rt.ini_dirty);
        if let Some(path) = &ini_save {
            match fs::write(path, rt.ini_text()) {
                Ok(()) => println!("ini save:  {} values to {}", rt.ini_values.len(), path.display()),
                Err(e) => eprintln!("warning: cannot write {}: {}", path.display(), e),
            }
        }
        if std::env::var_os("FNAC_DEBUG_TIMERS").is_some() {
            println!("timers:    {:?}", rt.timers);
            println!("groups:    {:?}", rt.group_active);
            for inst in &rt.instances {
                if matches!(inst.object_info, 616 | 730 | 731 | 732 | 734) {
                    println!("  inst {} info {} text {:?} values {:?} strings {:?}",
                             inst.handle, inst.object_info, inst.text, inst.values, inst.strings);
                }
            }
        }
        if std::env::var_os("FNAC_DEBUG_SCROLL").is_some() {
            println!("scroll:    ({}, {}) window {}x{}", rt.scroll_x, rt.scroll_y,
                     game.meta.window_width, game.meta.window_height);
            for inst in &rt.instances {
                if matches!(inst.object_info, 312 | 350 | 121 | 319 | 320 | 347) {
                    println!("  inst {} info {} at ({},{}) vis {} vals {:?} flags {:08x} strings {:?}",
                             inst.handle, inst.object_info, inst.x, inst.y, inst.visible,
                             inst.values, inst.flags, inst.strings);
                }
            }
        }
        if std::env::var_os("FNAC_DEBUG_SOUNDS").is_some() {
            for (h, name) in rt.sound_plays.iter().take(16) {
                let known = game.sounds.iter().any(|s| s.handle == *h || s.name == *name);
                println!("  play {:4} {:?} known={}", h, name, known);
            }
        }
        for c in rt.channels.iter().take(6) {
            println!(
                "  {:4} ch{:2} {:32} {:8.0} ms left vol {} pan {} hz {}",
                c.handle,
                c.slot,
                c.name,
                (c.end_ms - rt.time_ms).max(0.0),
                c.volume,
                c.pan,
                c.frequency
            );
        }
        for s in sprites.iter().take(n.min(8)) {
            println!(
                "  image {:4} at ({:5},{:5}) {}x{} alpha {}",
                s.image, s.x, s.y, s.width, s.height, s.alpha
            );
        }
        println!();
        println!("{}", rt.missing_report());
        if std::env::var_os("FNAC_DEBUG_SPRITES").is_some() {
            for s in sprites.iter().take(n) {
                println!(
                    "SPR {} {} {} {} {} {} {} {} {} {} {} fx {} {:.3} {:.3} {:.3} {:.3} key {} rgb {} {} {}",
                    s.image, s.x, s.y, s.width, s.height, s.alpha, s.mode,
                    s.u0, s.v0, s.u1, s.v1, s.effect, s.p0, s.p1, s.p2, s.p3,
                    s.key_image, s.tr, s.tg, s.tb
                );
            }
            println!("visible instances:");
            for inst in &rt.instances {
                if !inst.visible || inst.width <= 0 {
                    continue;
                }
                let name = game
                    .objects
                    .iter()
                    .find(|o| o.handle == inst.object_info)
                    .map(|o| o.name.as_str())
                    .unwrap_or("?");
                println!(
                    "VIS {} {} img {} layer {} at ({},{}) {}x{} text {:?}",
                    inst.handle, name, inst.image, inst.layer, inst.x, inst.y, inst.width,
                    inst.height, inst.text
                );
            }
        }
        println!("instances (handle object x y values flags):");
        for inst in rt.instances.iter().take(16) {
            println!(
                "  {:5} {:6} {:6} {:6} {:?} {:08x}",
                inst.handle, inst.object_info, inst.x, inst.y, inst.values, inst.flags
            );
        }
    }

    if report.item_size_errors > 0 {
        println!("\n{} event items did not parse exactly.", report.item_size_errors);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
