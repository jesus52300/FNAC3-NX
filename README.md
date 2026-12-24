# Five Nights at Candy's 3 — Nintendo Switch recompilation

This repository rebuilds the **game logic of Five Nights at Candy's 3**
(Clickteam Fusion 2.5, build 287) from the user's own copy of the game, for the
Nintendo Switch.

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
The runtime side is a working recompilation core, not a finished game.

| Part | State |
| --- | --- |
| EXE reader (PE, pack, chunks, cipher) | **Works.** Full file parses with zero errors. |
| Objects, frames, instances, events | **Works.** 859 objects, 88 frames, 33,190 instances, 17,320 conditions and 20,953 actions. |
| Images and sounds | **Works.** 3,270 images and 138 sounds are extracted. Colour-key transparency (magenta/green sprite backgrounds) is applied on decode. |
| Image pack for the Switch | **Works.** BC1/BC3 `assets.fnac` (649 MB for this game); images used by the `PixelScrambleRev` shader are lossless RGBA8 so the shader subtraction is exact. |
| Event VM | **Core works:** values, flags, groups, timers, Not Always run-once events, RestrictFor throttles, object picking, collisions, animation, mouse, object creation, counter digits and Text Blitter text. Missing opcodes are reported, never guessed. |
| deko3d renderer | **Works in Eden:** textures, sprite culling and batching, layers, ink add/subtract, virtual mouse. The current runtime is not yet tested on hardware. |
| Menu | **Partial.** Frame 4 loads, page creation, alpha and Text Blitter text run. Most other Text Blitter actions and the final layer effects are still missing. |
| Audio | **Works in the NRO.** `sounds.fnac` holds the 138 samples (20 MB); the frontend decodes Ogg Vorbis and mixes to 48 kHz `audout` with channels, volume, pan and frequency. The mixer keeps its cursor across heavy frames and loops samples itself. Hardware check of the latest mixer is open. |
| Full game | **No.** The main blockers are Text Blitter, movement/physics and the remaining extension opcodes. |

## Completion report

**7 of 14 milestones complete (50%), and milestone 8 is in progress.** The
first half is the data pipeline and the event engine. The second half is the
game systems built on top of it.

```text
█████████████████████░░░░░░░░░░░░░░░░░░░░░  50%   (7 of 14 milestones)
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
| 8 | Counter digits and Text Blitter | 🟨 partial: counter digits and text draw; text actions `33/80`, `33/129`, `33/66`, `33/111` and generic `33/24`..`33/27` run; animation actions `33/130`..`33/132` open |
| 9 | Audio: OGG decode, mixer and sound actions | 🟨 partial: `sounds.fnac` and sample state done, no Ogg decoder or `audout` yet |
| 10 | Movement, Layer, Platform and Box2D objects | 🟨 partial: generic Counter/Text Blitter actions and Layer `32/95` sort by Y done; movement, Platform and Box2D open |
| 11 | `kcini` save file persistence | ✅ done |
| 12 | Menu 1:1: text, pages, stars and effects | 🟨 partial |
| 13 | Night gameplay 1:1: cameras, doors, power, scares | 🟨 partial |
| 14 | Current runtime on real Switch hardware | 🔲 not started |

The next work is weighted in [PLAN.md](PLAN.md). The full history and every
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

## Controls

| Switch | Game |
| --- | --- |
| Left stick, D-pad, touch screen | virtual mouse (stick/d-pad also send WASD for Dreamscape walking) |
| A | left click / Enter / Space (confirm dialogue and Yes/No choices) |
| B | unused (does not quit the NRO) |
| X | Space / continue dialogue / interact |
| Y | Z |
| L (hold) | Shift / run in Deepscape |
| R (hold) | Backspace |
| - | on-screen keyboard |
| + | exit the NRO |

Small controller prompt icons are drawn in game: an `A` icon right of each
visible menu button, and a small bottom-right legend that follows the current
context (dialogue shows `X Continue`, Dreamscape shows `stick Move` and
`X Interact`, Deepscape shows `stick Move`, `X Interact`, `L Run` and
`+ Exit`). The legend shows `Continue` only while a Text Blitter is on screen.
The icons are from the Switch prompt pack and live in
`nro/source/prompts_data.h` (generated by `scripts/gen-prompts.py`). The
yellow virtual cursor is drawn on the Menu only.

The Settings panel has a `PROMPTS:` label in the left settings column and an
`ON`/`OFF` button in the button column below the settings buttons. Press A or
touch it to hide or show the prompts. Prompts are on by default;
the choice is saved in `fnac3_prompts.cfg` next to `game.fnac`.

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
- [docs/OPCODES.md](docs/OPCODES.md) — implemented event opcodes.

## Legal

The decompiler and runtime are original code (MIT, see [LICENSE](LICENSE)).
Five Nights at Candy's 3, its images, sounds, text and characters belong to
Emil "Ace" Macko. Do not redistribute the game or extracted assets. This
project is for people who own the game.
