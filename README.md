# Five Nights at Candy's 3 — Nintendo Switch port

This repository runs **Five Nights at Candy's 3** (Clickteam Fusion 2.5, build
287) on the Nintendo Switch, from the user's own copy of the game.

Despite the repository name, this is **not a static recompilation**: no machine
code of the EXE is translated. It is an engine reimplementation, like ScummVM.
The tools read the game's own frames, objects, events, images and sounds from
the EXE, and a new Rust runtime runs those events in place of the Fusion
runtime.

It does not contain a single byte of the game. You must own
`Five Nights at Candy's 3.exe` (v1.0.3). The tools read that file on your
machine and produce the data the NRO loads.

* Game: Five Nights at Candy's 3 by Emil "Ace" Macko.
* Engine: Clickteam Fusion 2.5, build 287, Unicode (`PAMU`).
* Target: Nintendo Switch homebrew (`.nro`), **deko3d** rendering.
* Game logic: **Rust** (`crates/fnac-runtime`, `crates/fusion-core`).
* Frontend: small C++ file for libnx, deko3d and input.

## Status

The data side is complete: the port reads the real EXE, keeps the game's own
frames, objects and events, and builds the Switch data files from your copy.
The runtime runs the game's events from the Menu to the nights.

**It is not proven to match the PC game.** How each event type behaves comes
from the game data and from open-source Fusion projects used as reference (no
code is copied). No one has compared it side by side with the original yet, so
timing, movement or AI can still be wrong. Known approximations are listed in
[TODO.MD](TODO.MD).

| Part | State |
| --- | --- |
| EXE reader (PE, pack, chunks, cipher) | **Works.** Full file parses with zero errors. |
| Objects, frames, instances, events | **Works.** 859 objects, 88 frames, 33,190 instances, 17,320 conditions and 20,953 actions. |
| Images and sounds | **Works.** 3,270 images and 138 sounds are extracted. Colour-key transparency (magenta/green sprite backgrounds) is applied on decode. |
| Image pack for the Switch | **Works.** BC1/BC3 `assets.fnac` (683 MB for this game); images used by the `PixelScrambleRev` shader and the pixel art of the minigames are lossless RGBA8. |
| Event VM | **Runs.** Every condition and every action the game uses has code; that does not prove that each one is exact. A few do nothing on purpose (vertical sync, window title, menu bar). Movement, Platform, Box2D rope, fine collision, Text Blitter, layers and the Ini save file included. |
| deko3d renderer | **Works in Eden at 60 fps:** textures, layers, ink and layer effects, the shaders of the zoomed frames, night darkness and flashlight, fades. |
| Menu, Dreamscape, Deepscape, Theater, minigames | **Run** headless and react to input. Several of them are viewed in Eden. |
| Nights | **Run.** Idle headless runs of nights 1 and 2 reach 6 AM; nights 3 to 6 end in a jumpscare. Not compared side by side with the PC game. |
| Audio | **Written, not listened to.** `sounds.fnac` holds the 138 samples (20 MB). Each sound streams from its own Ogg decoder into a 48 kHz mixer with channels, volume, pan and frequency. Hardware check is open. |
| Switch hardware | **Tested on hardware.** Night gameplay runs and the Menu runs. The Settings section has a bug. |

## Completion report

**10 of 14 milestones complete (71%).** This counts milestones, not how close
the game is to the original. What is left is comparison with the PC game,
listening to the sound and the bug in the Settings section.

```text
██████████████████████████████░░░░░░░░░░░░  71%   (10 of 14 milestones)
```

| # | Milestone | State |
|---|-----------|:-----:|
| 1 | Repository, EXE reader, first NRO | ✅ done |
| 2 | Full object, frame, instance and event IR | ✅ done |
| 3 | Image bank and sound bank extraction | ✅ done |
| 4 | BC1/BC3 asset pack and SD layout | ✅ done |
| 5 | Event VM core: values, flags, groups, timers, picking, creation, mouse | ✅ done |
| 6 | deko3d NRO in Eden, data error screen | ✅ done |
| 7 | Full data audit and truthful gap report | ✅ done |
| 8 | Counter digits and Text Blitter | ✅ done |
| 9 | Audio: Ogg decode, mixer and sound actions | 🟨 written; not listened to |
| 10 | Movement, Layer, Platform and Box2D objects | ✅ done |
| 11 | `kcini` save file persistence | ✅ done |
| 12 | Menu 1:1: text, pages, stars and effects | 🟨 runs; not compared with the PC game |
| 13 | Night gameplay 1:1: cameras, doors, power, scares | 🟨 runs; not compared with the PC game |
| 14 | Current runtime on real Switch hardware | 🟨 tested; night gameplay and Menu run, Settings section has a bug |

The next work is in [PLAN.md](PLAN.md). The full history and every
measured result are in [JOURNEY.MD](JOURNEY.MD).

## Requirements

* Your own `Five Nights at Candy's 3.exe` (v1.0.3).
* Rust **nightly** with `rust-src` (the NRO links a `no_std` Rust runtime):

  ```sh
  rustup toolchain install nightly
  rustup component add rust-src --toolchain nightly
  ```

* devkitPro with `devkitA64`, `libnx`, `deko3d` and the `uam` shader compiler.
* `make`.

No PowerShell is used. On Windows, if the default MSVC Rust toolchain has no
linker, use the GNU one:

```sh
export FNAC_CARGO="cargo +nightly-x86_64-pc-windows-gnu"
```

## Build

```sh
# 1. Put your EXE anywhere (the folder is ignored by git).

# 2. Decompile: writes work/game.fnac, work/assets.fnac, work/sounds.fnac,
#    work/images/*.png and work/sounds/*.ogg
./scripts/decompile.sh "path/to/Five Nights at Candy's 3.exe"

# 3. Build the NRO: dist/fnac3recomp.nro
./scripts/build-nro.sh
```

Or in one command, which also prepares the SD layout:

```sh
./scripts/package.sh "path/to/Five Nights at Candy's 3.exe"
# output: dist/sd/switch/fnac3/
```

## SD card / Eden layout

```text
sdmc:/switch/fnac3/fnac3recomp.nro
sdmc:/switch/fnac3/game.fnac
sdmc:/switch/fnac3/assets.fnac
sdmc:/switch/fnac3/sounds.fnac
```

The NRO also looks for the `.fnac` files next to itself and in
`sdmc:/switch/` and `sdmc:/`.

Optional `sdmc:/switch/fnac3/start.txt` with a frame number starts another
frame (default `4`, the Menu).

The NRO checks the pack version before it loads the game. If `game.fnac` is
old or missing, it shows the pack number and asks for the matching file. Use
the same build for `fnac3recomp.nro`, `game.fnac` and `assets.fnac`.

## Headless runs

The PC tool can run the same engine without a Switch or an emulator:

```sh
cargo run --release -p fnac-decompile -- work/game.fnac --run 600 \
  --start-frame 4 --shot 300,600 --assets work/assets.fnac \
  --shot-dir work/shots --input script.txt
```

It writes PNG shots and reports the sounds that play and every opcode without
code. A line of the input script is `<tick> key <vk> [hold]`, `<tick> move x y`,
`<tick> click x y`, `<tick> global i v` or `<tick> frame n`.

## Controls

| Switch | Game |
| --- | --- |
| Left stick, D-pad, touch screen | virtual mouse (stick/d-pad also send WASD for Dreamscape walking) |
| A | left click / Enter / Space (confirm dialogue and Yes/No choices) |
| B | leave the Settings screen (does not quit the NRO) |
| X | Space / continue dialogue / interact |
| Y | unused |
| L (hold) | Shift / run in Deepscape |
| R (hold) | Backspace |
| - | on-screen keyboard |
| + | exit the NRO (the prompt says `PANICK`) |

Small controller prompt icons are drawn in game: an `A` icon right of each
visible menu button, and a small bottom-right legend that follows the current
context (dialogue shows `A Continue`, Dreamscape shows `stick Move` and
`A Interact`, Deepscape shows `stick Move`, `A Interact`, `L Run` and
`+ PANICK`). The legend shows `Continue` only while a Text Blitter is on screen.
The icons are from the Switch prompt pack and live in
`nro/source/prompts_data.h` (generated by `scripts/gen-prompts.py`). The
virtual cursor shows only where the game shows the mouse pointer.

The Settings panel has a `VOLUME:` bar (0 to 100, default 100) and a
`SENSITIVITY:` bar for the cursor (1 to 100, default 50). Hold A or a finger on
a bar and move. They replace the Fullscreen and Vsync rows of the PC game.
It also has a `PROMPTS:` label in the left settings column and an
`ON`/`OFF` button in the button column below the settings buttons. Press A or
touch it to hide or show the prompts. Prompts are on by default;
all three are saved in `fnac3_prompts.cfg` next to `game.fnac`.

Dreamscape frames draw the 256x192 scene at 4x with nearest sampling and
subtract the game's scanline grid, as the original `PixelScaler` shader does.

## How it works

1. `crates/fusion-format` opens the EXE, finds the `PAMU` game data, decodes
   every chunk, and reads the application header, objects, frames, instances,
   event programs, image bank and sound bank.
2. `fnac-decompile` writes the IR (`game.json`, packed `game.fnac`), the BC1/
   BC3 image pack (`assets.fnac`) and PNG/OGG exports.
3. `crates/fnac-runtime` is compiled for `aarch64-unknown-none` and linked
   into the NRO. It decodes `game.fnac`, runs the event VM at 60 Hz and returns
   a sprite list.
4. `nro/source/main.cpp` uploads the textures deko3d needs, feeds input and
   draws the sprites with a small deko3d pipeline.

The decompiler validates as it goes: every condition, action and event group
must end exactly on its declared byte size. A mismatch is reported instead of
being guessed.

## Docs

- [PLAN.md](PLAN.md) — weighted near-future work.
- [JOURNEY.MD](JOURNEY.MD) — full development log.
- [TODO.MD](TODO.MD) — open bugs, approximations and checks.
- [docs/OPCODES.md](docs/OPCODES.md) — event opcodes and how they work.
- [CREDITS.md](CREDITS.md) — thanks to the people who helped.

## Legal

The decompiler and runtime are original code (MIT, see [LICENSE](LICENSE)).
Five Nights at Candy's 3, its images, sounds, text and characters belong to
Emil "Ace" Macko. Do not redistribute the game or extracted assets. This
project is for people who own the game.
