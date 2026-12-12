# Five Nights at Candy's 3 — Nintendo Switch recompilation

This repository rebuilds the **game logic of Five Nights at Candy's 3**
(Clickteam Fusion 2.5, build 287) from the user's own copy of the game, for the
Nintendo Switch.

It does not contain a single byte of the game. You must own
`Five Nights at Candy's 3.exe` (v1.0.3). The decompiler reads that file on your
machine and produces data for the runtime.

* Game: Five Nights at Candy's 3 by Emil "Ace" Macko.
* Engine: Clickteam Fusion 2.5, build 287, Unicode (`PAMU`).
* Target: Nintendo Switch homebrew (`.nro`), deko3d rendering.
* Language: Rust for data and game logic; a small C frontend for libnx.

## Status

| Part | State |
| --- | --- |
| EXE reader (PE, pack, chunks, cipher) | **Works.** Full file parses with zero errors. |
| Objects, frames, instances, events | **Works.** 859 objects, 88 frames, 33,190 instances, 6,367 event groups, 39,001 conditions/actions, all byte-exact. |
| Images and sounds | **Works.** 3,270 images -> PNG, 138 sounds -> OGG. |
| Frame compositor | **Works.** `--preview N` draws a frame from the game's own data. |
| Fusion event VM (1:1 logic) | **Started.** Data model and opcode report exist; the dispatcher is next. |
| deko3d renderer | **Not yet.** The first NRO shows a composed frame through libnx. |
| Playable on Switch | **No.** This is milestone 1, not a playable port. |

See [JOURNEY.MD](JOURNEY.MD) for the full log and the exact next steps.

## Requirements

* Your own `Five Nights at Candy's 3.exe` (v1.0.3).
* Rust nightly with `rust-src` (for the host tools).
* devkitPro with `devkitA64`, `libnx` and `switch-tools` (for the NRO).
* `make`. On Windows use the shell inside devkitPro, or Git Bash.

No PowerShell is used anywhere.

## Quick start

```sh
# 1. Put your EXE here (the folder is ignored by git):
#    original game/Five Nights at Candy's 3.exe

# 2. Decompile. This writes work/game.json, work/game.fnac,
#    work/images, work/sounds and work/preview.bin
./scripts/decompile.sh "original game/Five Nights at Candy's 3.exe" --preview 2

# 3. Build the NRO. Output: dist/fnac3recomp.nro
./scripts/build-nro.sh
```

Copy to the SD card (or to Eden's `sdmc` folder):

```
sdmc:/switch/fnac3recomp.nro
sdmc:/switch/fnac3/preview.bin
```

Start the NRO from the homebrew menu. Press `+` or `B` to exit.

## How it works

1. `crates/fusion-format` opens the EXE, finds the `PAMU` game data, decodes
   every chunk (zlib and the modified-RC4 chunk cipher), and reads the
   application header, objects, frames, instances, event programs, image bank
   and sound bank.
2. `fnac-decompile` writes the IR (`game.json` and the packed `game.fnac`),
   exports assets, and can compose a frame from the game's own images.
3. `nro/` is the Switch frontend. It reads data from the SD card and draws it.

The decompiler validates as it goes: every condition, action and event group
must end exactly on its declared byte size. A mismatch is reported instead of
being guessed.

## Legal

The decompiler and runtime are original code (MIT, see [LICENSE](LICENSE)).
Five Nights at Candy's 3, its images, sounds, text and characters belong to
Emil "Ace" Macko. Do not redistribute the game or extracted assets. This
project is for people who own the game.
