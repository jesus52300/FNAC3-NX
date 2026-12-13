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
  --no-images       Skip image decoding
  --no-sounds       Skip sound extraction
  --max-images <n>  Decode only the first n images (debugging)
  --preview <n>     Compose frame n into preview.bin and preview.png
  --run <ticks>     Run the event engine for n ticks and print a report
  --start-frame <n> Frame to start the run on (default: 0)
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

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => usage(),
            "--out" => out = PathBuf::from(args.next().unwrap_or_else(|| usage())),
            "--no-images" => opts.want_images = false,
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
    if opts.want_images || opts.want_sounds || opts.preview_frame.is_some() {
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

    if !report.warnings.is_empty() {
        println!("\nfirst warnings:");
        for w in report.warnings.iter().take(10) {
            println!("  - {}", w);
        }
    }
    if let Some(ticks) = run_ticks {
        let mut rt = fusion_core::vm::Runtime::new(&game);
        if start_frame >= game.frames.len() {
            eprintln!("error: frame {} does not exist", start_frame);
            return ExitCode::FAILURE;
        }
        rt.enter_frame(start_frame);
        let name = game.frames[start_frame].name.clone();
        let mut done = 0u64;
        while done < ticks && !rt.quit {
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
        println!();
        println!("{}", rt.missing_report());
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
