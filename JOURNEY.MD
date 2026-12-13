# Journey

Progress log for the Five Nights at Candy's 3 Switch recompilation. Newest
entry first. Every number below comes from a run on the real v1.0.3 EXE
(SHA-256 `549a95d0…160731`).

## 2026-12-13 — Milestone 2 step 2: frame timer and event groups

- Timer object conditions now run: `-4/-1` (timer greater than N ms),
  `-4/-2` (less than), `-4/-7` (reaches N) and `-4/-8` (every N ms). The
  frame timer resets at frame start, counts milliseconds, and a threshold
  fires once per frame on the tick it is reached. Timer expressions `-4/0..4`
  now read the frame timer, not the time since the app started.
- Fusion stores each event group as a start marker (system `-1/-10`, with
  parameter 38 = flags, id and name) and an end marker (`-1/-11`). The
  decompiler now reads these markers into `Frame::groups` and tags every
  event with its group path, and drops the marker events. IR pack version 3.
- Header flag bit 0 = "group deactivated at start". The runtime keeps one
  active flag per group, skips events in a deactivated group, and implements
  "group is activated" (`-1/-12`) plus activate/deactivate group (`-1/6`,
  `-1/7`), which the game uses 580 and 421 times.
- Menu condition `-1/-14` and mouse conditions `-6/-4`, `-6/-7`, `-6/-9`
  return false, because the Switch port has no menu bar and no mouse. They are
  no longer reported as missing.
- Results on the real EXE: frame 2 (Intro) runs 300 ticks with **0 missing
  conditions** (123 events) and frame 4 (Menu) has only the animation
  conditions `2/-2` and `2/-3` left (8 missing actions are sounds, extensions
  and the animation-frame action).

## 2026-12-13 — Milestone 2 step 1: event engine runs the game's events

- New `crates/fusion-core/src/event.rs` runs the real event program:
  conditions filter picked instances, actions apply to the picked instances,
  OR blocks are split, and deactivated/unknown opcodes are reported, never
  guessed.
- The opcode meanings and the comparison enum come from the Fusion 2.5
  runtime definitions (Anaconda `mmfparser`, cross-checked with NebulaFD and
  CTFAK). Comparison order is 0 `=`, 1 `<>`, 2 `<=`, 3 `<`, 4 `>=`, 5 `>`.
- Implemented conditions: start of frame, always, compare two values,
  compare global value (`-28`..`-33`), run once, OR markers, compare
  alterable value, flag on/off, compare X/Y, collision/overlap, key pressed /
  key held, timer event, counter value.
- Implemented actions: alterable value set/add/subtract, flags, alterable
  string, destroy, hide/show, change animation, direction, X, Y, position,
  layer, counter set/add/subtract, fire timer event, jump frame, end app,
  restart frame/app.
- Expression evaluation covers constants, strings, frame size/number, timer
  values, object count, object X/Y/edges/width/height, animation, direction,
  alterable value/string, alpha, layer and counter value.
- `fnac-decompile --run <ticks> --start-frame <n>` runs the engine headless
  and prints coverage plus the live instance state.
- Results on the real EXE: Start, Intro and Menu frames run without a panic.
  Menu for 600 ticks: 4875 events, 99,306 conditions evaluated, and objects
  receive alterable values and flags from the events (for example object 24
  becomes `[1, 5, 0, 30, 0, 0, 14]`, flags `0x2`).
- The IR now keeps the index of alterable value/string expressions, and the
  runtime sizes each object's arrays from the highest index its events use
  (the decompiler still does not read the editor defaults for most objects).

## 2026-12-13 — Milestone 1 verified on real hardware

- The NRO ran on a real Switch (Atmosphere, hbmenu). It loaded
  `preview.bin` from the SD card and drew frame 2 (`Intro`): black
  background, dark animatronic face, two white eyes. This matches
  `work/preview.png`, so the image bank, hot spots, coordinates and blend
  are correct on hardware.
- `+` exits cleanly.
- The NRO searches the folder of the `.nro` first, then four fixed paths,
  and prints a diagnostic screen (SD mount result, folder listings) when no
  file is found. `preview.bin` must sit next to the `.nro` or in
  `sdmc:/switch/fnac3/`.
- The output is one still frame. Nothing moves, because the event VM is not
  written yet.
- `scripts/build-nro.sh` was fixed: it put Windows-style paths into `PATH`,
  so a clean build could not find `aarch64-none-elf-gcc`. A clean build now
  works from Git Bash, Linux and macOS.

## 2026-12-12 — Milestone 1: data, assets, first NRO

### What the game is

- `Five Nights at Candy's 3.exe`, 509,837,626 bytes, PE32, 5 sections.
- Game data starts at `0x108200` with the 32-byte pack header (`0x7777…`,
  `dataSize = 1,949,715`), then `PAMU` (Unicode).
- Fusion runtime version 770, product 2, **build 287**.
- 115 top-level chunks, 88 frames, 859 objects, 3,270 images, 138 sounds,
  8 extensions, 16 global values.
- The chunk cipher key comes from the app name, empty copyright and
  `C:\Users\Emil\Desktop\Five Nights at Candy's 3\Five Nights At Candy's 3.mfa`.

### Decompiler (done and verified)

Implemented in Rust (`crates/fusion-format`, `crates/fusion-core`,
`crates/fnac-decompile`):

- PE section scan and `PAMU`/`PAME` location.
- Chunk stream: zlib, encrypted, compressed+encrypted (odd-chunk XOR included).
- Key derivation, modified-RC4 KSA and a reusable keystream.
- App header, extensions, globals, frame handles.
- 859 object definitions: chunked 2.5 layout (not the flat 8787 layout this
  build does not use), animations (32 directions), alterable values/strings,
  movement table, counter block, backdrop blocks.
- 88 frames: header, layers, instances, events.
- Event program: `ER>>`, `ERop`, `ERes`, `ERev`, `<<ER`; event groups; all 26
  parameter codes used by the game; expression items.
- Image bank (3270 items, 24-bit BGR with optional alpha plane) to PNG.
- Sound bank (138 Ogg Vorbis) to `.ogg`.

Validation on the full game:

```
objects   859
frames    88
instances 33190
groups    6367
events    39001 (17684 conditions + 21317 actions)
images    3270 written
sounds    138 written
warnings  0
item_size_errors 0
group_size_errors 0
```

The same numbers came from an independent Python reference walker before the
Rust port, so the event stream is byte-exact, not "close enough".

Opcode spread: 60 distinct conditions, 111 distinct actions
(see `docs/OPCODES.md`). Most-used: compare alterable value `2/-42` (5,948),
set alterable value `2/31` (5,699), collision `2/-24` (1,795),
`2/-25` (1,595), start-of-frame `-1/-3` (943).

Extensions used by the game (each needs a 1:1 implementation):

```
Layer.mfx  txtblt.mfx  kcini.mfx  Platform.mfx
kcwctrl.mfx  Box2DJoint.mfx  Box2DBase.mfx  Box2DRopeAndChain.mfx
```

### Frame compositor (done)

`fnac-decompile --preview N` resolves every placed instance's first image,
applies the hot spot, sorts by layer, alpha-blends onto the frame background,
and writes `preview.bin` + `preview.png`. Frame 2 (`Intro`) shows the real
dark animatronic face and two eyes, so the image bank, animation tables,
instance coordinates and colour key all agree.

### NRO (first build done)

`nro/` builds `fnac3recomp.nro` with devkitA64 + libnx. It loads
`preview.bin` from the SD card (next to the `.nro`, or in the fixed fallback
paths) and shows it letterboxed at 720p. This proves the data path and the
toolchain; it is **not** the game running.

### What is missing (next milestones)

1. **Event VM.** Dispatch `(object_type, num)` to real Fusion condition and
   action handlers. The IR already holds every parameter and expression.
   Start with the 20 most-used opcodes, keep the "unimplemented" report, and
   grow coverage against recorded playthroughs.
2. **Object runtime.** Per-instance alterable values, animations, collisions,
   layer ordering, object creation/destruction, object selection semantics
   (Fusion's "picked objects" rules are part of 1:1 behaviour).
3. **Extensions.** `txtblt` (all game text), `kcini` (save file), `Layer`
   (parallax), `Platform`, `kcwctrl`, and the Box2D family. `kcini` is the
   save-file path, so the port must not write a PC save format.
4. **deko3d renderer.** Sprite batching with one texture atlas, frame pacing
   at 60 Hz, then audio through libnx `audout` (Ogg decoding needed).
5. **Input.** Map keyboard/mouse conditions to the controller; the mouse-driven
   parts need a cursor abstraction.

## Open questions / risks

- Build 287 event layout differs from build 296; this parser is written for
  287 and validates byte-exactly. Other builds will need their own layout
  checks.
- Two animation frame indices point past the image bank (the report counts
  them). The original runtime tolerates this; we need to confirm what it draws.
- Box2D is used by at least one extension object. If gameplay depends on it,
  a deterministic physics implementation is required for 1:1 logic.
- The Fusion runtime's object-picking rules and timer semantics must match the
  original. They are documented by the event programs, but must be implemented
  carefully and tested.

## Rules I followed

- Never put game files in the repository.
- Build tools are cross-platform shell + Rust; no PowerShell.
- Do not guess game logic. Read the game's own event data and reproduce it.
