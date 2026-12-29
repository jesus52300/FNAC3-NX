//! `fnac-decompile` — read the user's own Five Nights at Candy's 3 EXE and
//! produce the runtime IR, images and sounds.
//!
//! The repository never contains game data. Run this on your machine with a
//! copy of the game you own:
//!
//! ```text
//! fnac-decompile "Five Nights at Candy's 3.exe" --out work
//! ```

mod headless;
mod render;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fusion_format::{decompile, DecompileOptions};

fn usage() -> ! {
    eprintln!(
        "fnac-decompile <game.exe | game.fnac> [options]

With a packed game.fnac the tool only runs the event engine (--run).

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
  --input <file>    Headless test: input script, see headless.rs
  --shot <n>[,<n>]  Headless test: save a PNG after these ticks
  --shot-dir <dir>  Folder for the PNG files (default: <out>/shots)
  --assets <file>   Image pack for the PNG files (default: <out>/assets.fnac)
  --watch <n>[,<n>] Print the instances of these objects after the run
  --ini-load <file> Headless test: load this INI file into the Ini object first
  --ini-save <file> Headless test: write the Ini object state to this file after the run
  --ir-only         Do not write images or sounds
  -h, --help        Show this help"
    );
    std::process::exit(2);
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut source: Option<PathBuf> = None;
    let mut out = PathBuf::from("work");
    let mut opts = DecompileOptions::default();
    let mut run = false;
    let mut test = headless::Options::default();
    let mut assets: Option<PathBuf> = None;
    let mut shot_dir: Option<PathBuf> = None;
    let mut typed = String::new();
    let mut type_at: u64 = 20;
    let mut key_gap: u64 = 2;

    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "-h" | "--help" => usage(),
            "--out" => out = PathBuf::from(value()),
            "--no-images" => opts.want_images = false,
            "--no-assets" => opts.want_assets = false,
            "--no-sounds" => opts.want_sounds = false,
            "--preview" => opts.preview_frame = Some(number(&value()) as usize),
            "--max-images" => opts.max_images = Some(number(&value()) as usize),
            "--run" => {
                run = true;
                test.ticks = number(&value());
            }
            "--start-frame" => test.start_frame = number(&value()) as usize,
            "--click" => {
                let v = numbers(&value());
                let [x, y] = v[..] else { usage() };
                headless::click(&mut test.input, 4, x as f32, y as f32);
            }
            "--type" => typed = value(),
            "--type-at" => type_at = number(&value()),
            "--key-gap" => key_gap = number(&value()).max(2),
            "--input" => {
                let path = value();
                let script = fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {}", path, e))
                    .and_then(|text| headless::parse_script(&text));
                match script {
                    Ok(input) => test.input.extend(input),
                    Err(e) => {
                        eprintln!("error: {}", e);
                        return ExitCode::FAILURE;
                    }
                }
            }
            "--shot" => test.shots = numbers(&value()),
            "--shot-dir" => shot_dir = Some(PathBuf::from(value())),
            "--assets" => assets = Some(PathBuf::from(value())),
            "--watch" => test.watch = numbers(&value()).iter().map(|v| *v as u16).collect(),
            "--ini-load" => test.ini_load = Some(PathBuf::from(value())),
            "--ini-save" => test.ini_save = Some(PathBuf::from(value())),
            "--ir-only" => {
                opts.want_images = false;
                opts.want_sounds = false;
            }
            other if source.is_none() => source = Some(PathBuf::from(other)),
            other => {
                eprintln!("unexpected argument: {}", other);
                usage();
            }
        }
    }

    let Some(source) = source else { usage() };
    headless::type_text(&mut test.input, &typed, type_at, key_gap);
    test.assets = assets.unwrap_or_else(|| out.join("assets.fnac"));
    test.shot_dir = shot_dir.unwrap_or_else(|| out.join("shots"));

    // A packed game.fnac needs no decompile, so a test run starts at once.
    let packed = source.extension().is_some_and(|e| e.eq_ignore_ascii_case("fnac"));
    let (game, size_errors) = if packed {
        let pack = match fs::read(&source) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: cannot read {}: {}", source.display(), e);
                return ExitCode::FAILURE;
            }
        };
        match fusion_core::bin::decode(&pack) {
            Ok(game) => (game, 0),
            Err(e) => {
                eprintln!("error: {}: {}", source.display(), e);
                return ExitCode::FAILURE;
            }
        }
    } else {
        match write_game(&source, &out, opts) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: {}", e);
                return ExitCode::FAILURE;
            }
        }
    };

    if run {
        if let Err(e) = headless::run(&game, &test) {
            eprintln!("error: {}", e);
            return ExitCode::FAILURE;
        }
    }
    if size_errors > 0 {
        println!("\n{} event items did not parse exactly.", size_errors);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn number(text: &str) -> u64 {
    text.trim().parse().unwrap_or_else(|_| usage())
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(',').map(number).collect()
}

/// Decompile the EXE and write the IR, the packed IR and the report.
/// Returns the game and the number of event items that did not parse exactly.
fn write_game(
    exe: &Path,
    out: &Path,
    mut opts: DecompileOptions,
) -> Result<(fusion_core::Game, usize), String> {
    fs::create_dir_all(out).ok();
    if opts.want_images || opts.want_sounds || opts.want_assets || opts.preview_frame.is_some() {
        opts.assets_dir = Some(out.to_path_buf());
    }
    eprintln!("reading {}", exe.display());
    let (game, report) = decompile(exe, &opts).map_err(|e| e.to_string())?;
    let save = |name: &str, data: &[u8]| {
        fs::write(out.join(name), data).map_err(|e| format!("cannot write {}: {}", name, e))
    };

    save("game.json", &serde_json::to_vec_pretty(&game).expect("serialize game"))?;
    let pack = fusion_core::bin::encode(&game);
    let check = fusion_core::bin::decode(&pack)
        .map_err(|e| format!("packed IR does not decode: {}", e))?;
    if check.frames.len() != game.frames.len()
        || check.objects.len() != game.objects.len()
        || check.images.len() != game.images.len()
    {
        return Err("packed IR does not round-trip".into());
    }
    save("game.fnac", &pack)?;
    save("report.json", &serde_json::to_vec_pretty(&report).expect("serialize report"))?;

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
        println!(
            "pack:      {} ({} textures)",
            out.join("assets.fnac").display(),
            report.assets_written
        );
    }
    if !report.warnings.is_empty() {
        println!("\nfirst warnings:");
        for w in report.warnings.iter().take(10) {
            println!("  - {}", w);
        }
    }
    // Later runs use the decoded copy, exactly like the Switch runtime.
    Ok((check, report.item_size_errors))
}
