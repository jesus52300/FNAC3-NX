# Journey

Progress log for the Five Nights at Candy's 3 Switch port. Newest
entry first. Every number below comes from a run on the real v1.0.3 EXE
(SHA-256 `549a95d0…160731`). Open items and open hardware checks are tracked
in [TODO.MD](TODO.MD).

## 2026-12-30 — Louder sound (version 0.3.0)

- **Volume.** The mix is 4 times louder (+12 dB), because the PC levels are too
  quiet on the Switch. A limiter keeps loud parts from clipping, so the scares
  stay at the level they had.
- **Prompt.** The `+` prompt says `PANIC`, not `PANICK`.
- **Not tested on hardware or in Eden.**

## 2026-12-30 — Tape rewind, minigame colours, Settings bars (build 1230a)

**The NRO needs a new `assets.fnac`** for the colours. `game.fnac` and
`sounds.fnac` stay the same.

- **Tape player.** The sample was gone before the events could read its last
  position, so they read 0: the tape stayed on "play" at 0 ms and a rewind had
  nothing to do. The position of a sample that ended in this loop is now its
  full length. Headless, frame 9: stops at 49,550 ms, rewinds in about 14
  seconds, plays again.
- **Minigame colours.** BC1 mixes the colours inside each 4x4 block, which
  turned the carpet pale and the shirts gray. All images of the PixelScaler
  frames and their grid are RGBA8 now (1,260 images, 28.5 MB more).
- **Even scanlines.** The walking minigames (frames 22 to 40) draw 1:1, not at
  0.9375. This hides 24 of the 768 rows at the top and at the bottom. The
  arcade minigames keep the full view, because their score is there.
- **Settings.** Volume and cursor sensitivity bars replace the Fullscreen and
  Vsync rows. B goes back to the menu. The values are in `fnac3_prompts.cfg`.
- **Prompt.** The `+` prompt says `PANICK`.
- **Not tested on hardware or in Eden:** everything in the NRO itself.

## 2026-12-29 — New event engine, headless renderer, nights (build 1216q)

The event engine, the renderer and the sound are rewritten from the game data.
The pack format changed (`PACK_VERSION` 16), so **the NRO needs a new
`game.fnac`**. `assets.fnac` and `sounds.fnac` stay the same.

- **Engine.** `fusion-core` is split into events, values, movement, collision,
  animation, sound, Ini and draw modules. Every condition and every
  action that the game uses has code. Movement,
  Platform, Box2D rope, fine collision, qualifiers, loops, layers, fades and
  mouse conditions run now.
- **Headless runs.** `fnac-decompile game.fnac --run N` can start any frame,
  read an input script, save PNG shots of the software render and load and
  save the Ini file. This finds most bugs without a console.
- **Loud loop after Deepscape.** Sounds stop on a frame change, as the
  application option of the game says. After frame 23 to 22 only "Dream Theme"
  plays.
- **Deepscape dialogue.** The box and the text are on screen (HUD layer that
  does not scroll).
- **Rock at half width, broken "12 AM" text.** deko3d picks a taller tile for
  the small BC textures than our upload used. The image now sets
  `DkImageFlags_CustomTileSize`.
- **Soft pixels in the zoomed frames.** The second sampler was written at a
  64-byte step; the hardware reads 32.
- **White fog in the nights.** Layer 2 of frame 9 has a subtract effect on
  the whole layer. It was ignored. The flashlight now cuts through it.
- **Shaders.** `DirBlur` on a whole frame (Game Over shakes sideways again,
  and frames 46 to 49), `GrainPS2` noise and the replaced colour of the boss in
  frame 17. The Switch draws a blurred frame to an off-screen picture first.
- **Sound.** Each playing sound has its own Ogg decoder and streams, so no
  sample is fully decoded in memory first.
- **Checks.** Unit tests: 10 in `fusion-core`, 2 in `fusion-format`. All 68
  frames run 600 ticks headless with no crash and no missing opcode.
  Scripted headless: Menu, New Game, intro, Dreamscape 1, bed, night, save;
  nights 1 and 2 idle reach 6 AM, nights 3 to 6 idle end in Game Over. Eden:
  frames 4, 9, 10, 17, 22, 23, 24, 46 and 49 viewed at 60 fps; A starts a new game, stick
  and D-pad walk in Dreamscape.
- **Tested on hardware:** night gameplay runs and the Menu runs. The
  Settings section has a bug.
- **Not checked:** how the sound is to the ear, and a side by side comparison
  with the PC game.
- NRO title `FNAC3 1216q` (892,984 bytes, MD5
  `7e8bbe5c2a5a268cef95d845ae65a053`); `game.fnac` 1,976,944 bytes, MD5
  `f43d1e2b7f1f55627d037460d871d5a3`; `assets.fnac` MD5
  `e358d9eb9c7fe0e420788e81c3ff0807`, not changed.

## 2026-12-24 — Night 1 loads: RestrictFor condition (build 1216p)

Fix after the 1216o hardware report (the first night did not load after the
Night Intro; it stayed on the Loading screen and a loud looping sound kept
playing):

- **Night 1 stuck on Loading (root cause).** Condition `-1/-4` (Restrict
  actions for N ms, Anaconda `RestrictFor`) was not implemented. It fires
  once, then not again until more than N ms have passed since the last
  trigger. Frame 5 (Night Intro) uses it to move on to frame 8 (Loading).
  The runtime now keeps a last trigger time per event (`restrict_last`,
  cleared at frame start) and reports `-1/-4` as implemented.
- **Headless check.** Frame 5 for 600 ticks with the 1216p build: tick 420
  jumps to frame 8 (Loading), tick 480 jumps to frame 9 (Frame 2), 0
  unimplemented conditions, expressions and actions.
- **Still open.** The loud looping sound: sound channels stay alive across a
  frame jump, so the Deepscape "Shadows" loop (frame 23, channel 3) keeps
  playing in Loading, and Loading's `StartLoop "RV"` increases channel 3
  volume and frequency. The planned fix is to stop channels on frame change;
  not in this build. Deepscape dialogue: the box and Text Blitter are placed
  at world x=128/40 while the camera scroll X is 2016, so they land at
  screen x=-1888 and are not drawn. Not changed in this build. Deepscape rock:
  still not changed.
- Checks: `cargo build --release -p fnac-decompile`; headless frame 5 run
  above; `python scripts/audit.py`; `bash scripts/build-nro.sh`. The NRO title
  is `FNAC3 1216p` (872,504 bytes, MD5 `f671379438ec408890ca0c078f85cef7`);
  `game.fnac` is unchanged (3,322,699 bytes, MD5
  `99cc1e60abfb37016dcd8a17307f2528`); `assets.fnac` is unchanged
  (653,537,472 bytes, MD5 `e358d9eb9c7fe0e420788e81c3ff0807`). All are copied
  to `dist/sd/switch/fnac3/`. Not checked on Switch hardware: the Night 1
  load, the sound and the Deepscape dialogue.

## 2026-12-24 — Yes/No choices fixed, A prompt for dialogue (build 1216o)

Fixes after the 1216n hardware report (the tape-player Yes/No question stayed
stuck and could not be answered; dialogue prompts showed X):

- **Why Yes/No stayed stuck.** Condition `-1/-7` (Not Always) was handled as
  `true`. Anaconda treats Not Always as an event latch: the event runs once
  (the tick its other conditions are true), does not run again while they stay
  true, and re-arms when they become false. In frame 22 (and the other
  Dreamscape/Theater frames) event 88 sets the Yes/No input delay
  (`value 10 = 30`), event 89 subtracts 1 while it is above 0, and events
  92/95 only accept Space when `value 10 <= 0`. With Not Always always true,
  event 88 reset value 10 to 30 every tick, so the countdown never finished
  and the prompt never accepted a key. `Runtime` now keeps a per-event
  `not_always_done` latch (cleared at frame start and re-armed when the
  conditions turn false).
- **Dialogue / interact with A.** Button A already sent Space (32) along with
  Enter and the click, and the left stick / D-pad still send A/D (65/68) to
  change the Yes/No highlight. The on-screen CONTINUE and INTERACT prompts now
  show the A icon instead of X. X still sends Space.
- **Headless check.** Frame 22 with timer event D3 fired: the tape question
  types out, value 10 counts 30..0 (about 0.5 s at 60 fps), then Space picks
  the highlighted option. Default (value 9 = 0) picks No: timer PN, event 48
  `The tape can help you with sleeping well...` and global value 10 = 3.
  Left (65) then Space picks Yes: timer PY, event 47 `Super-duper! Good luck
  with the nightmares!` and global value 10 = 2. Intro timer D0 also types
  and advances through the lines. 0 unimplemented conditions, expressions
  and actions.
- **Rock in Deepscape.** Not changed in this build; still needs a hardware
  check.
- Checks: `cargo build --release -p fnac-decompile`; headless frame 22 runs
  above; `python scripts/audit.py`; `bash scripts/build-nro.sh`. The NRO title
  is `FNAC3 1216o` (868,408 bytes, MD5 `87fcff5bb2843ac77f8852d9b47bd8a6`);
  `game.fnac` is unchanged from 1216n (3,322,699 bytes, MD5
  `99cc1e60abfb37016dcd8a17307f2528`, the IR format did not change);
  `assets.fnac` is unchanged (653,537,472 bytes, MD5
  `e358d9eb9c7fe0e420788e81c3ff0807`). All are copied to
  `dist/sd/switch/fnac3/`. Not checked on Switch hardware: the Yes/No choice,
  the A prompts and the Dreamscape dialogue.

## 2026-12-22 — Dialogue lines, Yes/No input, B button, Deepscape speed (build 1216n)

Fixes after the 1216m hardware report (dialogue boxes showed only the first
line, Yes/No on the tape question could not be chosen, B went back to the
homebrew menu, Deepscape movement was slow):

- **Dialogue text cut to one line.** Action `2/49` (set alterable string) read
  the first literal of its text parameter with `param_text`. The game builds
  dialogue lines as `text + (0,2 '+') + (-1,47 NewLine$) + ...`, so only the
  first piece was stored. The action now uses `param_text_eval`, the same
  evaluator as the other text actions, so `NewLine$` and joined pieces give
  the full multi-line text (for example `Do you remember how to\r\nuse the\ntape player?`).
- **Yes/No choices.** Frame 22 (and the other Dreamscape frames) confirms
  dialogue and choices with `VK_SPACE` (32) and changes the choice with
  `VK_A`/`VK_D` (65/68); it has no Enter or mouse condition there. Button A
  sent only Enter and the mouse click, so the question box stayed stuck. A now
  also sends `VK_SPACE`. The left stick / D-pad still send A/D for the
  choice and WASD for walking; X keeps sending Space.
- **B button.** B was mapped to `VK_ESCAPE`. The frames run `IF key 27 pressed
  THEN End application`, which ended the NRO back to the homebrew menu. B no
  longer sends any key; `+` still exits the NRO.
- **Deepscape speed.** `Runtime::object_def` scanned all 859 object
  definitions on every call. It is called for every instance in
  `advance_animations` and `collect_sprites` (also inside the old
  `sort_by_key` comparator), so each tick did millions of comparisons.
  Now: a handle-indexed `def_by_handle` table (O(1) lookup), `sync_image` only
  for instances whose animation frame actually changed, and sprite sort keys
  built once per visible sprite before `sort_unstable`. Headless frame 23,
  600 ticks: 24.2 s before the change, 6.7 s after, on the PC build (both
  include the same startup and IR write).
- **Rock in Deepscape (still open).** The rock (object 318, image bank 2217,
  32x32 BC3) has correct position (112,64), size 32x32, alpha 255 and mode 0
  in the headless sprite dump, and a software render with the grid subtract
  matches the game's data. The console photo shows the rock squeezed to about
  half width. The cause was not found from the data; it needs a hardware
  check of how the console samples this 32x32 BC3 texture.
- Checks: `cargo build --release -p fnac-decompile`; headless frame 23 600
  ticks with 0 unimplemented conditions/actions/expressions; headless frame
  22 1500 ticks with 0 unimplemented; timing comparison; `python
  scripts/audit.py`; `bash scripts/build-nro.sh`. The NRO title is
  `FNAC3 1216n` (868,408 bytes, MD5 `4abd4ecc1792365f156fe007697e2efa`);
  `game.fnac` is 3,322,699 bytes, MD5 `99cc1e60abfb37016dcd8a17307f2528`;
  `assets.fnac` is unchanged (653,537,472 bytes, MD5
  `e358d9eb9c7fe0e420788e81c3ff0807`). All are copied to
  `dist/sd/switch/fnac3/`. Not checked on Switch hardware: dialogue text,
  Yes/No input, B button, Deepscape speed and the rock.

## 2026-12-21 — Transparency key, dialog scroll, prompts, cursor, sprite batching (build 1216m)

Fixes after the 1216l hardware report (dialogs still not shown, cursor in
game, Deepscape textures and frame rate, missing L Run prompt):

- **Chroma-key transparency.** `image::decode` compared the stored RGB key
  with swapped red and blue bytes, so sprites with a colour key (magenta or
  green background, for example Dreamscape Mary 1366, Deepscape cat 2263 and
  tiles 2483/2302/2277) drew as solid pink/green boxes. The 24-bit and 32-bit
  paths now compare `r/g/b` to `key_r/key_g/key_b`. Verified: 2263 now has
  3,324 transparent pixels, 1366 has 251.
- **Dialogue boxes off-screen.** Frame view expressions `-3/2` (view left X),
  `-3/4` (view top Y) and `-3/5` (view bottom Y = scroll_y + window height)
  now return the view scroll. The game sets the dialogue box and Text Blitter
  Y to `F4 + 16` / `F4 + 24`, so the box was above the screen once the camera
  scrolled. Headless frame 22: bed dialog `Whoa, hey!` and cat dialog
  `Hello! It's me!` now draw the box at screen y 16 and glyphs at y 24.
- **Deepscape frame rate.** Frames 23/26/29/32/35 have 1,451 visible sprites
  (tile grid). The NRO now culls sprites outside the game window and draws
  runs of sprites with the same texture, blend mode and key texture in one
  draw call.
- **Cursor.** The yellow virtual cursor is drawn on the Menu (frame 4) only;
  it is hidden in gameplay and the Dreamscape.
- **L Run prompt.** The prompt atlas now has the L button icon and a `RUN`
  label (`scripts/gen-prompts.py` also reads 4-bit indexed PNGs). Deepscape
  frames 23/26/29/32/35 show `stick Move`, `X Interact`, `L Run`, `+ Exit`.
  `fnac_text_active` checks the view scroll and the 256x192 PixelScaler view,
  so the `Continue` legend appears only while text is on screen.
- `work/assets.fnac` is rebuilt with the corrected transparency; pack version
  stays 15. `work/game.json` and `work/game.fnac` are regenerated with 0
  warnings.
- Checks: `cargo build --release -p fnac-decompile`; decompile with 0 warnings;
  transparency alpha counts for images 2263/1366/2483/2302/2277; headless
  frame 22 bed and cat dialog positions and text; `python scripts/audit.py`;
  `bash scripts/build-nro.sh`. The NRO title is `FNAC3 1216m` (897,080 bytes,
  MD5 `e90fae130d9db77fbf1fb0706afa3b6b`); `game.fnac` is 3,322,699 bytes, MD5
  `99cc1e60abfb37016dcd8a17307f2528`; `assets.fnac` is 653,537,472 bytes, MD5
  `e358d9eb9c7fe0e420788e81c3ff0807`. All are copied to
  `dist/sd/switch/fnac3/`. Not checked on Switch hardware: cursor, L Run
  prompt, Deepscape look/perf and dialogs.

## 2026-12-21 — Fine collision, bed dialog, settings label (build 1216l)

Fixes after the 1216k report (bed dialog did not show, prompt row label not
visible):

- **Fine collision.** Object common preferences bit 10 is `FineCollisions`; all
  551 Active objects have it set. The decompiler now builds a bit-packed
  opacity mask for images used on either side of Active/Active collision
  conditions (`2/-14`, `2/-4`): 338 images, 30,817 bytes in `ImageRef.mask`.
  `overlaps` tests opaque pixels only when a side has a mask, so transparent
  rows in the bed top sprite no longer block the player.
- **Bed dialog.** Headless frame 22 D x72 then S x60 stops Mary at (136, 337)
  and space opens the bed dialog (`Whoa, h` while typing). The cat dialog
  still opens (`Hello! It's me!`). Facing images stay 819/818/813/820 for
  left/right/up/down.
- **Settings prompt row.** The `PROMPTS:` label was drawn at `168 - scroll_x`,
  which is off-screen once the panel has scrolled to 1023. It is now at world
  x 1184 (screen x 161) like the game's own labels. The ON/OFF button is 191
  px wide, the same as Settings Button 1/2.
- Pack version is 15. `work/game.json` and `work/game.fnac` are regenerated
  from the EXE with 0 warnings.
- Checks: `cargo build --release -p fnac-decompile`; decompile with 0 warnings;
  headless frame 22 facing, cat and bed sequences; `python scripts/audit.py`;
  `bash scripts/build-nro.sh`. The NRO title is `FNAC3 1216l` (897,080 bytes,
  MD5 `1ed3d3cb2adcfb90532ef6016c713f24`); `game.fnac` is 3,322,699 bytes, MD5
  `589a90ef8ca7f44e86f43ed058d3129b`. Both are copied to
  `dist/sd/switch/fnac3/`. Not checked on Switch hardware: prompt row, fine
  collision and dialogs.

## 2026-12-21 — Facing sprites, qualifier collisions, prompt row (build 1216k)

Fixes after the 1216j hardware report:

- **Direction masks.** `2/18`/`2/23` constants are 32-direction bit masks
  (1 right, 256 up, 65536 left, 16777216 down). They are converted with the
  lowest set bit; expression parameters stay direction indices.
- **Walk cycle.** `2/17` keeps the frame when the animation number is the same,
  so the per-tick animation 1 call no longer freezes the walk on frame 0.
- **Qualifiers.** The eight object header qualifier slots are parsed. Object
  parameter `0x8000 | q` resolves through them. Negated object conditions now
  pick non-matching instances instead of emptying the scope. Frame 22 D x72
  then S x60 stops Mary at (136, 332) instead of walking through the bed.
- **Cat dialog.** Frame 22 W x10, D x70 and space opens the cat dialog
  (`Hello!`).
- **Prompt row.** The settings row is now a `PROMPTS:` label and an ON/OFF
  button. The white texture uses RGBA8 pitch-linear, like the prompt atlas.
- Checks: `cargo build --release -p fnac-decompile`; decompile with 0 warnings;
  headless frame 22 direction/movement/collision/cat dialog; `python
  scripts/audit.py`; `bash scripts/build-nro.sh`. The NRO title is `FNAC3
  1216k` (897,080 bytes, MD5 `43e80e1c4f730bec9aa663ca50308921`); `game.fnac`
  is 3,287,717 bytes, MD5 `32e72480c836ce53f73eabb29242a62e`. Both are copied
  to `dist/sd/switch/fnac3/`. Not checked on Switch hardware: settings prompt
  row, facing sprites, collision and dialogs.
- Open: the bed dialog. The bed top sprite has transparent rows; the original
  uses fine (pixel) collision for it. Not implemented yet.

## 2026-12-21 — Menu A, Dreamscape look and movement, prompt toggle

Fixes after the 1216i hardware report (A did not start New Game, Dreamscape
looked tiny and bright, the stick only moved up/left, prompts needed a toggle):

- **Menu A.** The virtual cursor starts on the New Game button center
  (186, 504) when frame 4 loads, so A clicks it like a touch. Headless click
  at that point jumps to frame 6 `New Game` at tick 24.
- **Settings panel / scroll.** Parsed frame chunks 13122 (virtual rect) and
  13129 (frame shader; shader id and parameters). Added view scroll state and
  `-3/8` / `-3/9` CenterDisplayX/Y with the Chowdren clamp (`value - window/2`,
  clamped to virtual size - window). Sprites, counters, text and mouse hit
  tests subtract/use the scroll. Headless: clicking Settings (955, 699) sets
  Button 5 flag 1 and the view scroll reaches 1023 near the panel end.
- **Dreamscape look.** Frames 22/25/28/31/34 enable `PixelScaler.fx` with the
  PixelGrid image (image index 505, 1024x768). The NRO now draws those frames
  with all sprite rects scaled 4x, nearest sampling, and a fullscreen grid quad
  using a reverse-subtract blend (`dst - grid`), so the 256x192 scene fills the
  screen with dark scanlines like the original.
- **Dreamscape movement.** `2/1` Set position now treats the first field as an
  object info id (first live instance) instead of an instance handle, and
  `2/-23` IsOverlappingBackdrop now requires `obstacle != 0` instead of
  `collision != 0 || obstacle != 0`. Headless frame 22: W (64,319), A (63,320),
  S (64,321), D (65,320) from Mary at (64,320). Fixed the analog stick mouse Y
  sign (libnx positive Y is up).
- **Negated animation condition scope.** A negated `2/-3` now keeps instances
  whose animation is not the value, instead of emptying the scope and dropping
  the event's picked objects. This fixed Settings button clicks (Button 5 flag
  and values now change).
- **Prompt toggle.** Added a `PROMPTS: ON/OFF` row to the settings panel below
  Settings Button 2 (frame 1728, 528; 220x40) drawn with a small 5x7 font.
  A or touch toggles it; prompts are on by default and the choice is saved in
  `fnac3_prompts.cfg` next to `game.fnac`.
- Checks: `cargo build --release -p fnac-decompile`; decompile with 0 warnings;
  headless frame 4 New Game jump at tick 24; Settings scroll to 1023; frame 22
  W/A/S/D movement; `python scripts/audit.py`; `bash scripts/build-nro.sh`.
  The NRO title is `FNAC3 1216j` (888,888 bytes, MD5
  `a5bbb140bcacc13c8aa660bc2a0ba6ff`); `game.fnac` is 3,286,639 bytes, MD5
  `1a0ccf53486537d7390fd135a2bd0034`. Both are copied to
  `dist/sd/switch/fnac3/`. Not checked on Switch hardware: Dreamscape
  rendering, menu A, settings toggle and scroll need a hardware run.

## 2026-12-20 — New Game black screen, Dreamscape sensors, controller prompts

Fixes after the 1216h hardware report (black screen after the last dialogue
line, "Show them that you're not afraid."):

- **Timer reset never retriggered event 12.** In frame 6 `New Game`, event 6
  starts the dialogue, event 11 sets `obj44` to 3 and runs `-4/0` SetTimer
  (reset 0 ms), and event 12 waits for `timer > 3000` plus `obj44 == 3` and
  `AV6 == 4` before the fade and the jump. `Runtime::timer_crossed()` latched
  `(timer number, ms)` in `timer_fired` for the whole frame, so the reset
  could not fire the same threshold again; event 12 never ran and the screen
  stayed black with music. `set_timer()` now clears `timer_fired` and
  `timer_every`. Headless: `tick 3361: jump to frame 22 (Dreamscape 1)`, with 0
  missing conditions, expressions and actions.
- **Dreamscape 1 (frame 22) wall collision.** `2/-23` "Active is overlapping a
  backdrop" is implemented: the active bounding box is tested against backdrop
  instances whose collision or obstacle flag is set. Frame 22 now reports 0
  missing conditions. `2/1` Set position now treats the first field as a
  parent object when it is greater than 0, so the PlayerCollision detectors
  stay at offsets around Mary instead of jumping to (0, 0).
- **Switch prompts.** The Switch frontend maps the left stick and D-pad to
  WASD (key codes 87/65/83/68) in addition to the virtual mouse, so Dreamscape
  walking works. A generated atlas (`scripts/gen-prompts.py` from the user's
  Nintendo Switch prompt pack, committed as `nro/source/prompts_data.h`) is
  uploaded as an RGBA8 texture and drawn on top of the game: a small `A` icon
  right of each visible menu button, and a small bottom-right legend for the
  current context (Menu: `A Select`, `stick Move`, `- Type`, `+ Exit`;
  dialogue: `X Continue`, `+ Exit`; Dreamscape: `stick Move`, `X Interact`,
  `+ Exit`; other frames: `A Click`, `stick Move`, `- Type`, `+ Exit`).
- **Local cleanup.** Deleted only obsolete test/probe artifacts and the broken
  1216d build: `dist/hello.nro`, `dist/hellobig.nro`, `dist/hellobss.nro`,
  `dist/ctorprobe.nro`, `dist/probe.elf`, `dist/probe.nro`,
  `dist/README-TEST.txt`, `dist/sd/switch/fnac3/probe.nro`,
  `dist/sd/switch/fnac3/fnac3recomp_1216d.nro`, root `fnac3recomp.nro` (Dec 12)
  and root `preview.bin`. Kept `dist/fnac3recomp_1216c.nro` and
  `dist/sd/switch/fnac3/fnac3recomp_1216c.nro` as the last stable rollback.
- Checks: `cargo build --release` passes; headless frame 6 jumps to frame 22 at
  tick 3361 with 0 missing items; frame 22 runs 300 ticks with 0 missing
  conditions, expressions and actions; `python scripts/audit.py` passes; the
  prompt atlas was rendered and looked at; `bash scripts/build-nro.sh` built
  the NRO with 0 errors. Rebuilt `dist/fnac3recomp.nro` and
  `dist/sd/switch/fnac3/fnac3recomp.nro` (880,696 bytes, MD5
  `819a4be19064b4cce50bd7b75fa76103`), title `FNAC3 1216i`; the new
  `game.fnac` (3,285,855 bytes, MD5 `91720913991123d99ae13a371cb739ff`) was
  copied to the SD folder.
- Not checked on Switch hardware yet. The Dreamscape movement and the on-screen
  prompt layout need a hardware run to confirm.

## 2026-12-20 — Fixes after the 1216g hardware report

Three faults from the 1216g test are fixed:

- **New Game went to the lollipop riddle.** A constant parameter of `-3/2`
  Jump to frame is an index into the frame handle table (chunk 8747), and the
  value in that table is the destination frame index (Anaconda
  `JumpToFrame`). The old code treated the parameter as a handle and searched
  the frames for that handle. In Menu, New Game sets `Black` to 1 and event
  `E015` runs `-3/2` with parameter 43: the table entry is 6, frame `New Game`,
  but handle 43 is frame 59 `riddle`. The handler now reads
  `frames[parameter].handle` as the destination index; an expression parameter
  stays a 1-based frame number. All 199 constant `-3/2` parameters in the game
  give a valid frame index. Headless: Menu click at 100,470 now prints
  `tick 24: jump to frame 6 (New Game)`.
- **The lollipop showed as a noise square.** The riddle frame 59 `lllpp`
  object uses shader `PixelScrambleRev.fx`, which subtracts a second image (the
  `key` parameter, image handle 3234) from the frame image per channel. Both
  images are 256x256 noise; the difference is the character. The BC1/BC3 pack
  compressed both images with loss, so their difference stayed noise. The
  packer now stores the animation frames, backdrop and effect parameters of
  every object with `PixelScrambleRev` as lossless RGBA8 (format 2 in
  `assets.fnac`, 25 images in this game). The Switch frontend uploads format 2
  as `DkImageFormat_RGBA8_Unorm` with `DkImageFlags_PitchLinear`.
- **Audio was grainy after New Game.** The mixer kept its own read point, but
  `audio_update()` still took the runtime position whenever the drift passed
  150 ms. The event clock ticks at 1/60 s while the speakers consume real
  48 kHz blocks, so heavy frames (the New Game cutscene and the night room)
  made the event clock fall behind and the music jumped backwards again and
  again. The cursor now stays with the mixer; it only moves on a real seek
  (runtime position jumps more than 50 ms forward or backwards), and a loop
  wrap keeps the continuous cursor while the mixer wraps the sample itself.
- Checks: `cargo build --release` passes; the full decompile runs with 0
  warnings and writes `assets.fnac` (649,062,784 bytes, MD5
  `544d7490c68456fc378d19d2416a4425`, 25 lossless entries) and `game.fnac`
  (3,338,857 bytes, MD5 `84140e1afd44b01ad828de18abfd615d`, `PACK_VERSION`
  stays 12); headless Menu New Game reaches frame 6; frame 6 keeps 0 missing
  actions; frame 22 reports 1 missing condition; `scripts/audit.py` runs.
- Rebuilt `dist/sd/switch/fnac3/fnac3recomp.nro` (712,760 bytes, MD5
  `3c00562a3383dbc448c2c14742900bf4`), title `FNAC3 1216h`, and copied the new
  `assets.fnac`, `game.fnac` and `sounds.fnac` to the SD folder.
- Not checked on Switch hardware yet. The lollipop image and the New Game
  music need a hardware run to confirm.

## 2026-12-19 — Counter and Text Blitter generic actions, Layer sort

This batch implements the documented generic object actions on Counter and Text
Blitter objects and the one used Layer action:

- Generic actions below 80 work for every object type. `24` Destroy, `26`
  Make invisible and `27` Reappear now run on Active, Counter and Text Blitter
  targets (`2/24`, `7/24`, `33/24`, `2/26`, `7/26`, `33/26`, `2/27`, `7/27`,
  `33/27`). `7/60` Move in front shares the `2/60` code and `7/64` Set effect
  parameter shares the `2/64` code.
- **`7/24` was wrong before.** It was a no-op called "counter debug cleanup".
  The event at frame 9 start uses `7/24` on the developer counters (`C Frame
  X`, `C View`, `C Time`, `C Tape Position`, `C Rat A`..) right next to a
  `2/24` Destroy on `Debug Variables`. Those counters are visible at start on
  layer 3, so the no-op left debug numbers on the night frame. `7/24` is the
  generic Destroy action (Nebula action table: 24 Destroy, 26 Make invisible,
  27 Reappear) and now removes them.
- Text Blitter `33/111` Word Wrapping -> Set On (ACE 31 + 80, Anaconda txtblt
  table). The instance keeps the override (`word_wrap: Option<bool>`) and the
  text drawing uses it before the object's start flag.
- Layer extension `32/95` Sort by Y (Decreasing) (ACE 15 + 80, Anaconda Layer
  table): non-backdrop instances of the layer get draw order `z` by ascending
  y, so the lower object draws in front.
- Headless check over 3 ticks: frame 9 reports 0 missing opcodes and the 26
  debug counters plus `Debug Variables` are gone after start; frame 18
  (`CAfound`) reports 0 missing; frame 45 (`Begin Game`) reports only
  `33/130`, `33/131`, `33/132`; frame 55 (`Extra`) only `2/19`. `cargo build
  --release` passes and `scripts/audit.py` removed `7/26`, `7/27`, `7/60`,
  `7/64`, `32/95`, `33/24`, `33/26`, `33/27`, `33/111` and `7/24` from the
  missing list.
- `docs/OPCODES.md`, `PLAN.md` and `README.md` updated. `PACK_VERSION` stays
  12, so `game.fnac` is unchanged (MD5 `91720913991123d99ae13a371cb739ff`).
- Rebuilt `dist/sd/switch/fnac3/fnac3recomp.nro` (712,760 bytes, MD5
  `154094f841bfbc26e3ecb800f6da4c18`), title `FNAC3 1216g`.
- Not checked on Switch hardware yet.

## 2026-12-19 — Ini save file persistence (`kcini`)

`kcini.mfx` was memory only, so progress and unlocks were lost on exit. The
Ini object state now serializes to a Windows-style INI file and loads back.

- `Runtime` (`crates/fusion-core/src/vm.rs`) gained `ini_text`, `ini_load` and
  an `ini_dirty` flag set whenever the game writes a value. Groups and keys
  stay case-insensitive. Blank lines and `;`/`#` comments are ignored on load.
- `fnac-runtime` exposes `fnac_ini_load`, `fnac_ini_text`, `fnac_ini_dirty`
  and `fnac_ini_clear_dirty` to the C frontend.
- `nro/source/main.cpp` saves to `fivecandys3.ini` next to `game.fnac`. The
  game uses only file `fivecandys3` and group `fivecandys3` (every `34/86` and
  `34/80` use in the EXE). The file loads before the first tick, saves when a
  value changes (throttled to every 30 ticks) and on exit. A write goes to a
  `.tmp` file first, then `rename`, so a crash cannot leave a half-written
  save.
- Headless check on the real EXE, frame 0 (`Start`) for 3 ticks: the run
  writes `warning=...` and `Vsync=1`; a second run with `--ini-load` reads both
  values back. Added headless options `--ini-load` and `--ini-save` to
  `fnac-decompile`.
- `docs/OPCODES.md`, `PLAN.md` and `README.md` updated. `PACK_VERSION` stays
  12, so `game.fnac` is unchanged.
- Rebuilt `dist/sd/switch/fnac3/fnac3recomp.nro`, title `FNAC3 1216f`.
- Not checked yet on Switch hardware.

## 2026-12-16 — Timer, draw order, global add and string compare

A batch of missing opcodes from the audit is implemented:

- `-4/0` SetTimer: the Timer object value is now `frame_time_ms - timer_base_ms`
  (reset to 0 at frame start). SetTimer sets the base so the timer reads the
  given value. `-4/-1`, `-4/-2`, `-4/-7` and `-4/-8` compare that value
  (19 uses, including Warning, New Game and the Deepscape frames).
- `2/59` MoveBehind and `2/60` MoveInFront: set the instance draw order `z`
  just below or above the object parameter's instances on the same layer
  (20 + 18 uses; frame 13 puts the fish behind Bridge and in front of
  Player Head).
- `-1/31` AddGlobalValueInt: adds to a global value (5 uses).
- `-1/15` StopLoop: sets a stop flag that ends the running `-1/14` StartLoop
  iteration (2 uses, the DogCollision/SkeledogCollision loops in frame 17).
- `2/-36` CompareAlterableString: same string-index/operator handling as the
  Text Blitter condition `33/-36` (14 uses).
- Object parameters (code 1) use bit 15 as a flag on collision tests and
  draw-order actions (`ints[1]` is e.g. `0x8044` for object 68).
  `param_object` now masks `0x7fff`, so `2/-4` and `2/-14` resolve the real
  object (336 + 254 uses).
- Headless check: frame 6 (`New Game`) now reports 0 missing conditions,
  actions and expressions. Frames 13 and 17 no longer report `2/59`, `2/60`,
  `-4/0`, `-1/15` or `-1/31`; frame 17 still reports `2/-23`, `2/-13`,
  `35/*` and counter actions. `cargo build --release` passes.
- `docs/OPCODES.md` and `PLAN.md` updated. `PACK_VERSION` stays 12, so
  `game.fnac` is unchanged.
- Rebuilt `dist/sd/switch/fnac3/fnac3recomp.nro` (696,376 bytes, MD5
  `6074db9ceee855d063224a7bcc9053d4`), title `FNAC3 1216c`.
- Not checked yet on Switch hardware.

## 2026-12-16 — Text Blitter colour action and RGB expression

`33/66` (Set text colour) now sets the Text Blitter glyph colour. Every one
of its 391 uses in the game passes Fusion's `RGB(r,g,b)` expression, so the
expression evaluator now handles `-1/42` too and returns the colour in the
same `0x00BBGGRR` order the action unpacks.

- `ObjectInstance` gained `text_color`, seeded from the object's `ink_rgb`
  (the Text Blitter's default colour in the game data) and changed by
  `33/66`. Glyph sprites use it as their RGB tint.
- Headless check: frame 18 (`CAfound`) start event runs `33/66` with
  `RGB(204,0,70)`; the glyph sprites draw with `rgb 204 0 70` (before: the
  default `234 0 70`). No missing expressions or conditions in frames 18, 22,
  45, 55, 59.
- `docs/OPCODES.md` and `PLAN.md` updated. `PACK_VERSION` stays 12, so
  `game.fnac` is unchanged.
- Rebuilt `dist/sd/switch/fnac3/fnac3recomp.nro` (696,376 bytes, MD5
  `4cc4aacacd6dd5f9e8190f6a122526b4`), title `FNAC3 1216b`.
- Not checked yet on Switch hardware.

## 2026-12-16 — Riddle input and on-screen keyboard

A headless run of frame 59 now types keys and plays through the whole riddle.
The test presses Space to move through the four intro dialogue lines, types
`lollipop`, then presses Enter. The frame accepts the answer, hides the cursor,
clears the input, sets dialogue stage `D3` (`you finally remember, huh?`), and
moves text blitter 734 to y=480 with `33/1`. No unimplemented opcode is
reported.

- Added `2/81` (current scale) to the expression evaluator. Frame 59 uses it
  to pulse the menu buttons with `2/85`/`2/86`.
- Added headless typing options to `fnac-decompile`: `--type`, `--type-at` and
  `--key-gap`. A newline in `--type` sends Enter.
- Switch frontend now has an on-screen keyboard on the `-` button. Typed text
  is sent to the game one key per tick, then Enter. Hold `R` for Backspace.
- Rebuilt `dist/sd/switch/fnac3/fnac3recomp.nro` (679,992 bytes, MD5
  `3045a70b8d5cf3d79358649099ef43a2`). `game.fnac` is unchanged.
- Not checked yet: on-screen keyboard on Switch hardware.

## 2026-12-15 — Hardware run of 1215d: the SD card still had the old game.fnac

Hardware log on `FNAC3 1215d`: the Menu draws, `New Game` still gives a black
screen, and the rat bursts too fast in the Menu. The log showed `frame 59`
with `sprites 10` at ticks 1800 and 2400, the same as the old build. The NRO
was new, but `game.fnac` on the SD card was from 13 December.

The index fix and the new text expressions live in `game.fnac`, not in the
NRO. With the old pack, every alterable value read index 0. The Menu rat
timer reads value 6, so it read value 0 instead and reset the rat burst every
21 ticks. That explains both the fast rat with jumping eyes and the missing
riddle text.

- Copied the new `work/game.fnac` (3,287,238 bytes, MD5
  `6b2c21994e4b932fac22a70af45dc0d9`) to
  `dist/sd/switch/fnac3/game.fnac`.
- `scripts/build-nro.sh` now copies `work/game.fnac` into
  `dist/sd/switch/fnac3/` on every build, so the NRO and the pack stay together.
- Headless check with the new pack: frame 59 sets blitter 734 to `you made it`
  and draws 21 sprites; the Menu rat holds its idle pose between bursts.
- Text Blitter riddle ops added: `33/-42` compare value, `33/-36` compare
  string, `33/31`/`33/32`/`33/33` set/add/subtract value, `33/49` set string,
  `33/65` alpha, `33/1` position, `33/2` X and `33/3` Y. `33/19` now reads
  the alterable string buffer and `33/80` reads the visible text.
- Headless frame 59 with the new pack: 0 unimplemented conditions, expressions
  and actions.
- New build `dist/sd/switch/fnac3/fnac3recomp.nro` (671,800 bytes, MD5
  `609c1614a5b13b6d430c73274510bbe0`) and `game.fnac` copied to `dist/sd`.
- Not checked yet: hardware run with the new `game.fnac` on the card.

## 2026-12-15 — Riddle text: string expressions and the index fix

`New Game` reached frame 59 (`riddle`), but the screen stayed black and the
frame log reported 10 sprites. The text blitters set no text, so no glyphs
drew. Three faults:

- The expression parser read the index of alterable value/string expressions
  (`2/16`, `2/19`) and then threw it away. Every such expression read index 0,
  so the dialogue condition and the typewriter read the wrong values. The
  index is now stored on the item.
- System string functions `-1/19` Left$, `-1/20` Right$, `-1/21` Mid$ and
  `-1/22` StringLength are implemented, with Fusion's comma and closing
  parenthesis tokens. `StringLength` works in number expressions and the
  others work in text expressions. `2/31` AlterableStringIndex now reads its
  numeric index argument.
- `-1/-3` (compare two general values) now compares as text when the first
  operand is text. The Text Blitter text getter is wired for both `33/19` and
  `33/80` (the extension uses the same number for its get-text expression as
  its set-text action).

Headless run of frame 59 for 1200 ticks now sets blitter 734 to `you made it`
and draws 11 glyph sprites. The remaining reported gaps in frame 59 are
condition `33/-42` and action `33/1`; other Text Blitter actions (`33/49`,
`33/3`, `33/66`) are still not implemented.

- `dist/sd/switch/fnac3/fnac3recomp.nro`, title `FNAC3 1215d`.
- Not checked: no hardware run of this build yet.

## 2026-12-15 — Sound: three mixer faults fixed; frame changes now log

Hardware report on `FNAC3 1215b`: the Menu shows, but the music crackles, and
`New Game` gives a black screen with heavy sound breakup. Three faults in
`nro/source/audio.cpp` explain the sound:

- The mixer took the play position from the event timer for every 1024-frame
  block. The timer moves 16.7 ms per tick, the speakers 21.3 ms per block, so
  every block jumped the read point backwards. The mixer now keeps its own
  read point per sound (`g_cursor`, in sample frames) and only takes the
  runtime value on a new play, a seek or a loop (a jump over 150 ms).
- `audoutWaitPlayFinish` can return several finished buffers at once, and the
  mixer put only the first one back. Each lost buffer never came back, so the
  queue ran dry. All returned buffers now go back.
- Decoding ran on the mixer thread. A large Ogg took longer than one buffer
  and the output gap was heard. `prepare_sample` now decodes on the main thread
  in `audio_update`; the mixer only copies from the cache and never decodes.
  The cache slot is marked unused while it decodes, so no half entry is read.

Also: 6 output buffers instead of 4, and the mixer runs at priority `0x24`
(above the main thread), so a texture upload cannot starve it.

For the black screen after `New Game`, the frontend now logs the frame number,
instance count, sprite count and frame size on every frame change, plus the
upload failure count every 600 ticks. An image that failed to upload is no
longer retried every frame; the retry stalled the loop on the same read and
block create.

- `dist/sd/switch/fnac3/fnac3recomp.nro`, title `FNAC3 1215c`.
- Not checked: no hardware run of this build yet.

## 2026-12-15 — The game runs on retail hardware: Menu, picture and sound

- Hardware run of `FNAC3 1215b`: the Menu of the game shows on the Switch
  screen, sharp, with the game title, `New Game`, `Ver. 1.0.3` and the gear
  button, and the menu music plays clean. So the whole path works: the NRO
  loads, the packed IR decodes, the event VM runs the Menu events, deko3d draws
  the sprite list with BC1/BC3 textures and `audout` plays the game's own Ogg
  samples.
- This confirms the read-only relocation fix for good: the same image now runs
  instead of faulting in `__nx_dynamic`.
- What is left is coverage, not start-up: `2/64` SetEffectParameter, shader
  effects, Text Blitter (partly), and music/pause actions still report as not
  implemented.

## 2026-12-15 — Start-up is fixed on hardware; diag no longer stops the boot

- Hardware run of `FNAC3 1215a` with `diag.txt` on the card: every start-up
  step printed and stayed on the screen. `fs` ok, `sdmc:` mounted, `boot.log`
  opened, applet type 0 (Application), `game.fnac` 3,285,626 bytes read at
  `0x15c88ef000`, assets 3270, `snds.fnac` 138 samples, pack 11, frame 4,
  `fnac_init` 0. The read-only relocation fault is gone.
- The diag stop is removed: when the text steps are done, the program calls
  `consoleExit` and gives the display to deko3d, so the game draws the Menu.
  Later diag lines go to `boot.log` only (a closed console must not be used).
- `+` on the diag screen still ended with the system error dialog. The old
  diag path returned without `fsExit`, `audio_shutdown` or the deko3d cleanup.
  That path is gone; `+` now leaves through the normal loop end.
- `dist/sd/switch/fnac3/fnac3recomp.nro`, title `FNAC3 1215b`.
- Not checked: no hardware run of this build yet.

## 2026-12-15 — First hardware run exits to the HOME menu; the NRO now logs why

- The first hardware start of the test build went back to the Switch HOME menu.
  That is a crash or a fast exit, and the old build said nothing about it.
- The build now writes more to `boot.log`: applet type, total and used memory,
  every Rust init step (`decode start`, `decode ok`, `runtime start`,
  `frame entered`), the panic message, and a `used MB` line at tick 60 and every
  600 ticks. A failed texture block logs its image index and the memory left.
- Three draw-list arrays of 8192 ints are now static. They sat on the main
  thread stack and could overflow it while drawing.
- A graphics failure now shows a console message instead of running on with a
  null device or swapchain.
- Not checked: no hardware run yet with this build, and no audio.
- Second hardware report: no `boot.log` at all and no error dialog, started from
  the Album with R. The NRO begins with the standard homebrew header
  (`HOMEBREW` at 0x8, `NRO0` at 0x10), so hbmenu accepts it. No log means the
  program died before its first write, or the write path itself failed. A
  probe NRO (`nro/probe/probe.c`, `scripts/build-probe.sh`, 213 KB) now prints
  applet type, memory, `fsInitialize` and `fsdevMountSdmc` results, file reads
  and `appletMainLoop`, on screen and to `probe.log`.
- Probe 1 on hardware (Album + R): it ran and showed text. applet type 0
  (Application), `fsInitialize` 0, sdmc already mounted (`fsdevMountSdmc`
  returns 0x559 because libnx mounts it at startup), `game.fnac` found
  (3,285,626 bytes, head `FNACIR0`), `appletMainLoop` 1. Memory: 3189 MB
  total, 3185 MB used, so about 4 MB free. That is the first real suspect:
  deko3d needs frame buffers and blocks, and the game also reads 3.3 MB of
  data. Probe 2 now tests malloc from 1 to 256 MB, `dkDeviceCreate`, an 8 MB
  block, a 1024x768 render target block and `dkQueueCreate`.
- Probe 2 on hardware: ALL PASS. malloc 1..256 MB ok, `dkDeviceCreate` 1,
  8 MB block 1, 3072 KB frame image 1, 3x frame block 1, `dkQueueCreate` 1.
  So memory is not the limit (the 3185 MB "used" is the system pool, not the
  process) and deko3d starts in applet mode. Yet `boot.log` still does not
  appear. Next step: diag mode. With `sdmc:/switch/fnac3/diag.txt` on the
  card, main prints every start-up step on the screen (applet, log path, data
  files, pack, `fnac_init`, sounds) and stops before the graphics start. A
  black screen means the program dies before main; text means main runs and
  the log path is wrong or invisible.
- Cause found with the Atmosphère crash reports from the SD card
  (`sd:/atmosphere/crash_reports/`). Both runs died in libnx's `__nx_dynamic`
  at module + 0x5c6c0, instruction `str x0, [x4, x2]` with `x4` = module base
  and `x2` = 0x7c2c8, so it wrote to module + 0x7c2c8. That address is inside
  `.rodata`, which the loader maps with no write access, so the write faults.
  `scripts/reloc-report.py` showed the pattern: `hello.elf` had all 17
  relocations in the writable segment, but the game ELF had 23 relocations in
  the read-only segment. They come from `core::unicode`, `core::num::flt2dec`
  and other Rust `static` tables of pointers: Rust puts them in `.rodata`,
  while GCC puts such tables in `.data.rel.ro` (writable). libnx's
  `switch.ld` puts `.rodata` in the read-only segment.
  Fix: `nro/switch.ld` (a copy of libnx's script) puts `.rodata` and the
  sections after it in the writable segment, and `nro/switch.specs` (a copy of
  libnx's specs) points the linker at it. Two `-T` options do not work: ld
  joins both scripts and then reports overlapping sections.
  After the fix all 40 relocations are in the writable segment, and the NRO is
  text 0x79000, ro 0x1000, data 0x23000, bss 0xc5000.
- Hardware result of the bisect: `hello.nro` (tiny main, same objects,
  deko3d, audio, stb_vorbis, Rust runtime) prints its text and runs. So the
  build and the link are good, and the Rust library is good.
  `fnac3recomp.nro` built with `-DFNAC_FORCE_DIAG` (first statements:
  `g_diag = 1; consoleInit(NULL); diagf(...)`, confirmed in the disassembly at
  `main+0x28`) shows nothing and drops back to the HOME menu. Offline checks
  found no fault: `scripts/check-relocs.py` shows all 526 RELR words hold
  in-image pointers (same as `hello.nro`), both `.init_array` entries are
  real functions, the extra C++ constructor only writes one byte. The two
  remaining differences are size (655 KB / 492 KB text / 805 KB BSS against
  209 KB / 209 KB / 21 KB) and the amount of code. Next test:
  `hellobig.nro` (1.2 MB, 1 MB extra data) and `hellobss.nro` (8 MB extra
  empty memory) separate size from code.
- Diag mode on hardware: black screen, back to the HOME menu, still no
  `boot.log`. So `main` is probably never reached, even though probe 2 (a
  smaller NRO built with the same devkitA64, libnx and deko3d) runs fine.
  Checked in the ELF: one `_start` at 0, `main` in `.text`, `.init_array` has
  two valid entries (`__frame_dummy_init_array_entry`,
  `_GLOBAL__sub_I_kSpriteVsh_len`), `.relr.dyn` usable (the probe also uses
  RELR), `main` frame only 0xA80 bytes, BSS 805,216 bytes. Nothing obviously
  wrong, so the next step is a bisect: `hello.nro` (tiny main, same objects,
  deko3d, audio, stb_vorbis and Rust library) against `fnac3recomp.nro` built
  with `-DFNAC_FORCE_DIAG` (prints the first line of main before anything
  else). The NACP title is now `FNAC3 1214c` so the hbmenu entry shows which
  build the console loads. Also ask for `sd:/atmosphere/crash_reports/` and
  `sd:/atmosphere/fatal_errors/`, which hold a fault address when the loader
  kills the applet.

## 2026-12-15 — Expressions parse like Fusion; the Menu has no missing logic

- **The expression reader was not Fusion's.** It read the item list left to
  right, so `32 + Cos(v*64)` could not work, and every function argument was a
  guess. Anaconda's `player/event/evaluater.pyx` shows a precedence-climbing
  evaluater, and `player/event/expressions/common.pyx` shows that a function
  argument is a nested expression that ends at a closing parenthesis. Both are
  now in `event.rs`: `eval_expr` (precedence) calls `eval_primary` (operand or
  function), and the parenthesis items `-1/-1` / `-1/-2` open and close a
  group.
- Operator precedence is `+ -` first, then `* / mod`, then `^`; an operator
  item is `object_type 0`.
- **Sin and Cos work.** Fusion's `Sin(x)` and `Cos(x)` take an angle in
  degrees (Anaconda: `sin(radians(argument))`). The runtime converts degrees,
  reduces the angle to [0, 90] and uses a short series, because `no_std` has no
  `f64::sin`. `Random(n)` stays 0..n-1.
- Result on the real EXE: the Menu now reports **0 missing conditions, 0
  missing expressions** and one missing action (`2/64`, the shader effect
  parameter). The menu objects that move on a sine/cosine path now hold sane
  positions (object 23 at 9,-59 instead of no value), and `Menu Theme` gets the
  volume the events set (40).
- The click test still leaves the Menu for `riddle` at tick 24, the night room
  (frame 9) is still clean, and the Theater Intro still plays and jumps at
  tick 254.
- NRO rebuilt with these changes (655,416 bytes) and copied to
  `dist/sd/switch/fnac3/`. `PACK_VERSION` stays 11; the packed data did not
  change.
- Open: `2/64` SetEffectParameter and the shader effects, the music and pause
  sound actions, the rest of the Text Blitter actions, and the hardware check.

## 2026-12-15 — The NRO plays sound: Ogg decode and audout

- New `nro/source/audio.cpp` and `audio.h`. The frontend loads `sounds.fnac`
  (the game's own Ogg Vorbis bytes), decodes a sample with `stb_vorbis` when a
  channel first needs it, and mixes to the 48 kHz stereo output of libnx
  `audout` on its own thread.
- `stb_vorbis.c` v1.25 (public domain, from nothings/stb) sits in
  `nro/source/`, because the Makefile compiles `source/*.c`. It is the only
  new third-party file; the game data stays out of the repository.
- Mixing follows the runtime state: playback starts at the channel's
  `position_ms`, rate is the channel frequency (or the sample's own rate),
  volume is 0-100, and pan is -100..100. Linear interpolation resamples to
  48 kHz. Four 1024-frame buffers (85 ms) are queued; decoded samples live in
  a six-entry cache so a long track is not decoded twice.
- `crates/fnac-runtime` gained `FnacSound` and `fnac_sounds()`, which copy the
  playing channels for the mixer thread. `main.cpp` copies that list once per
  frame after `fnac_tick()`, under a libnx mutex, so the event thread never
  races the audio thread. The boot log now has `sounds ready <count>` or the
  reason it is silent.
- New tool `tools/check_soundbank.py` checks `sounds.fnac` with the same
  rules as `audio.cpp`: 138 entries, 138 Ogg files, handles 0..139, unique
  138, and the index ends exactly at the end of the file.
- Checks: `cargo build --release` passes, `scripts/build-nro.sh` builds
  `fnac3recomp.nro` (651,320 bytes) with the Rust runtime, `audio.cpp` and
  `stb_vorbis.c`, and it is copied to `dist/sd/switch/fnac3/`.
- Not checked: no audio has been heard. I cannot run the NRO here, so the
  first play, the mix level, the pan and the decode time on the Switch are
  still unknown. A long music track may under-run the first time it decodes;
  the boot log and the ears are the test.

## 2026-12-15 — Sound actions use their real names; the intro now plays and leaves

- **The sound action numbers were guessed wrong.** Anaconda's action table for
  extension `-2` gives the real names: `0` PlaySample, `1` StopAllSamples,
  `4` PlayLoopingSample, `6` StopSample, `11` PlayChannelSample,
  `12` PlayLoopingChannelSample, `15` StopChannel, `17` SetChannelVolume,
  `18` SetChannelPan, `19` SetSamplePosition, `21` SetSampleVolume,
  `32` SetChannelFrequency, `33` SetSampleFrequency, and the rest are music and
  pause actions this game never uses. The old code ran `12` as "stop sample"
  and `15` as "stop every sample", which killed sounds the game wanted.
- The parameter order comes from the game's own data, not from a guess:
  `11` is (sample, channel), `12` is (sample, channel, loops), `15` is
  (channel), `17`/`18`/`32` are (channel, value), `19`/`21`/`33` are
  (sample, value). A loop count of 0 means "loop forever".
- Channels now keep their number, volume, pan, frequency and play position.
  `SoundChannel` gained `slot`, `pan`, `frequency` and `position_ms`, and the
  runtime gained `play_channel_sound`, `stop_channel`, `channel_playing`,
  `set_channel_*` and `set_sample_*`. New tool `tools/sound_events.py` prints
  one frame's sound events.
- **Conditions were inverted.** The condition table says `-2/-1` is
  SampleNotPlaying and `-2/-8` is ChannelNotPlaying. The old code treated
  `-2/-1` as "is playing", so every test was backwards.
- **"Run this event once" was cleared every tick.** `run_events` cleared the
  once latch at the end of each pass, so an event with it ran on every tick.
  The latch now lives until the frame restarts, as in Fusion. This was why the
  rain and generic ambience restarted 900 times in 900 ticks in the old
  builds; the night room now requests 2 plays in 600 ticks.
- **System expression `-1/1` Random is implemented.** Fusion's Random(n)
  returns 0..n-1; the runtime uses the MSVC generator. Every use in this game
  gives a constant argument, and the argument item is consumed. The
  parenthesis markers `-1/-1` and `-1/-2` are dropped from the item list, so
  they no longer break arithmetic.
- Results on the real EXE (`--run 600`):
  - Frame 9 `Frame 2`: 0 missing conditions, expressions and actions; one rain
    channel on slot 2.
  - Frame 4 `Menu`: 0 missing conditions; still missing `-1/10` Sin, `-1/11`
    Cos and action `2/64` (shader parameter). It now starts `Menu Theme` on
    channel 1, which the old mapping never played.
  - Frame 20 `Theater Intro`: `static` then `Cindy's Garden` on channel 1 at
    volume 50, then the frame jumps to frame 15 `Cindy's Garden` at tick 254.
    Before this work the intro had no exits at all.
  - Frame 0 `Start`: frame 11 `6AM` at tick 1, then frame 20 `Theater Intro` at
    tick 496, with `static` at volume 41.
- `docs/OPCODES.md` now lists the real sound meanings. `PACK_VERSION` stays
  11, because the packed data did not change.
- Open: Ogg decode and the `audout` mixer in the NRO, the music and pause
  actions, `Sin`/`Cos`, and a check on hardware.

## 2026-12-14 — Expressions keep their operators; the Menu click now leaves the frame

- **Bug:** the expression reader in `parse.rs` ended every expression item 4
  bytes too far (`pos - 2 + size` instead of `start + size`; Anaconda seeks to
  `currentPosition + size`). So a token like `AlphaCoef("Black") + 5` lost its
  `+ 5`, and the item after it was mis-read. The game uses these sums to fade
  objects, so fades never ran.
- The same fix restores the object handle on every object expression: a
  10-byte item is object + number + size + handle + list, and the old end
  offset had hidden the handle.
- `AlphaCoef` is expression 27 (Anaconda `extensionDict`), and the operator
  token is `object_type 0` with the number 2/4/6/8/10/12 for
  `+ - * / mod ^`. Comparison codes are from Anaconda too: 2 = `<=`,
  3 = `<`, 4 = `>=`, 5 = `>` (the old tools dumped 2 as `<`).
- The `Menu` events read now as they should: `New Game` (E061) sets the Black
  object's value 0 to 1, then the fade `alpha - 2` runs until `alpha <= 0`
  (E015), and the frame jumps. The headless click test jumps at tick 24 with a
  click on tick 5, and the target is frame 59 `riddle` — the game's own data
  sends `New Game` there, and `riddle` is the riddle screen that unlocks
  `Candy's Adventure`. Nothing in this repo guesses that; it is the events.
- Fusion's alpha coefficient runs 0 (opaque) to 255 (fully transparent), the
  opposite of a draw opacity. `Instance.alpha` now starts at 0 and the sprite
  builder emits `255 - alpha`, so fades are visible and signed values past 0
  or 255 only clamp at draw time. The `2/65` action no longer clamps, because
  the events test for `alpha <= 0` after it steps past zero.
- `PACK_VERSION` is now 11: regenerate `game.fnac` with this build.
- New tool `tools/dump_events.py` prints one frame's conditions and actions
  with every parameter, expression and comparison decoded.
- NRO rebuilt (553,016 bytes) and copied to `dist/sd/switch/fnac3/` together
  with the new pack-11 `game.fnac`. Not yet seen on hardware: the fade, the
  alpha order and the riddle screen still need a real check.

## 2026-12-13 — Mouse clicks on menu buttons now reach the events

- A "click on object" condition (`-6/-7`, and the right-click `-6/-5`) sends
  two parameters: the mouse button (code 32) and then the object list (code
  1). The engine read the object from parameter 0, got 0, and every click
  matched nothing. This is why the Menu reacted to hovering but not to
  clicking. `mouse_object` now finds the code 1 parameter, and the button
  word picks left or right, so a left click cannot fire a right-click event.
- New headless test option: `--click <x>,<y>` moves the virtual mouse there
  before the run and presses the left button on tick 5 (after the hover
  events have run). Example:
  `fnac-decompile "...exe" --run 900 --start-frame 4 --click 150,470`.
- The click parameter is Click(button, isDouble). `mouse_button` now reads
  the button from the first word and treats a double-click event as false
  until double clicks are tracked, so a single left click cannot fire a
  double-click event (E120, on a Settings button).
- Result: the click on `New Game` now runs E061 and sets global value 4 to 1.
  The frame still does not change within 900 ticks.
- Open: after E061 the Menu program only sets global 4 and the Black object's
  value 0 to 1. The only events that react to that value (E015-E019) wait for
  the Black object's alpha to reach 0 and then jump to test frames (riddle,
  OLD m1, night, 6AM). Nothing else in the 128 Menu events jumps, so the real
  New Game exit is still missing. Check the alpha expression (2/27), action
  2/65, and the two missing system expressions `-1/1` and `-1/10` next.
- NRO rebuilt with this fix, copied to `dist/sd/switch/fnac3/`.

## 2026-12-13 — Fixed inverted layer order (Menu shows its buttons)

- The sprite sorter drew the *front* layers first, so the bottom layer ended
  up on top. Fusion's Layers toolbar says the foremost layer is above the
  others, and the tutorial that puts a debug layer on "Layer 2" over the
  play area on "Layer 1" confirms it: higher layer numbers draw later.
- Frame 4 (`Menu`) has the puppet background and the title on layer 0
  ("Layer 1") and the `New Game` button on layer 1 ("Layer 2"). With the old
  order the background was drawn last and the button stayed behind the puppet
  art, so the menu looked like a staring puppet with no button.
- `collect_sprites` now sorts by `(layer, !backdrop, z, index)`; the headless
  run at 240 ticks lists the background, puppet and title first, then
  `New Game` (image 536 at 32,448), then the layer 2 overlays and the layer 3
  counters.
- The static `--preview` compositor already used this order. Only the NRO
  changed, so `game.fnac` and the other packs stay valid. New NRO: 553,016
  bytes. Not yet viewed on hardware.

## 2026-12-13 — Milestone 9 step 1: sound bank and real sample state

- New `sounds.fnac` (19,971,922 bytes) holds the game's own Ogg Vorbis bytes,
  138 samples. The packed IR keeps only the name, handle and **length in ms**,
  read from the Vorbis sample rate and the last granule position. Lengths run
  from 43 ms to 144.9 s (average 10.5 s).
- The event engine now has real sample state: "play sample" (`-2/11`) starts a
  channel, "stop sample" (`-2/12`) and "stop all" (`-2/15`) end it, and the
  channel ends by itself after its measured length. "A sample is playing"
  (`-2/-1`) reads that state. Channels survive frame changes, like the runtime.
- Two engine bugs came out of this work, both now fixed:
  1. **"Run this event once" (`-1/-6`) shared one latch per object and opcode.**
     Two different events in the same pass blocked each other. Fusion latches
     each event, so the key is now the event's position in the frame.
  2. **A timer event (`-4/-6`) was consumed by the first condition that read
     it.** The game starts several events from one timer name in the same
     pass. The timer now stays for the whole pass and is removed at its end;
     a timer added late in a pass still fires for the events after it.
- Result on the real EXE: the Start route (frame 0 → 6AM → Theater Intro,
  3,000 ticks) requests one sample, `Alarm Clock` (handle 8), and it matches a
  bank entry. The Theater Intro still starts no music, because its start uses
  sound actions that are not decoded yet (`-2/17`, `-2/18`, `-2/32`, `-2/33`).
- Still open for sound: the Ogg decoder and the `audout` mixer in the NRO, the
  meaning of the second word of the sample parameter (0 or 8), the channel,
  music, volume and frequency actions, and the matching conditions.
- Checks: `cargo build --release` passes; Menu (frame 4) 300 ticks: 0 missing
  conditions, missing expression `-1/1`, `-1/10`, action `2/64`; `PACK_VERSION`
  is 10, so `game.fnac` must be regenerated with the same build as the NRO.

## 2026-12-13 — Milestone 8 status and a fixed PC build

- Counter digits and Text Blitter came in with commit `d23f0aa`. They are
  real: the counter block is parsed and drawn from its own digit images, and
  the Text Blitter glyph sheet is parsed and drawn as sub-textured quads. The
  runtime runs `33/80` (set text, 615 uses) and `33/129` (append).
- The milestone is **partial**, not done. The other used Text Blitter actions
  do nothing yet: `33/3` (500 uses), `33/66` (391), `33/1` (42), `33/27` (27),
  `33/49` (27), `33/132` (24), `33/26` (19), `33/130` and `33/131` (12 each),
  `33/31`, `33/24`, `33/111`, `33/33`, `33/65`. Counter actions `7/26`,
  `7/27`, `7/60` and `7/64` are also open. Their meanings are not in the
  Anaconda ACE tables this project trusts, so they stay unimplemented instead
  of guessed. The Menu uses no text action other than `33/80`, so it runs with
  0 missing conditions and only `2/64` missing.
- **PC build was broken.** `cargo build --release` failed with `E0152
  duplicate lang item panic_impl`: `fnac-runtime` is `no_std` with its own
  panic handler, but it was a member of the PC workspace, so the host build
  linked it against `std`. It is now excluded from the workspace and built on
  its own manifest; `scripts/build-nro.sh` builds it that way with
  `CARGO_TARGET_DIR` pointed at the repo `target` folder. The Switch build of
  the crate still links.
- README, PLAN.md and docs/OPCODES.md now show milestone 8 as partial and list
  the open text and counter actions. The completion count stays 7 of 14.
- Checks: `cargo build --release` passes; Menu (frame 4) 300 ticks: 0 missing
  conditions, missing expression `-1/1`, `-1/10`, action `2/64`.

## 2026-12-13 — Pack 9 data check, completion report and plan

- Eden first showed `game.fnac rejected (code 2)` for the pack 9 build. Code 2
  is a failed decode, and the most common cause is an old `game.fnac` left on
  the SD card next to the new NRO.
- `fnac_init` now keeps the exact decode error. The NRO also checks the
  `FNACIR01` magic and the pack number in C before it calls Rust. A stale file
  now shows `game.fnac is pack 8, this NRO needs 9` instead of a bare code.
- Built `fnac3recomp_p9b.nro` (SHA-256 `aa4b2e9f…4931c`) and copied it with
  the pack 9 `game.fnac` and `assets.fnac` into `dist/sd/switch/fnac3/`.
  The NRO contains both error strings. It was not run on hardware.
- README now has a completion report: **7 of 14 milestones (50%)**, with the
  data pipeline marked done and the game systems marked open. It also has the
  real pack/error behaviour and the current default frame (4, the Menu).
- Added [PLAN.md](PLAN.md): a weighted order for the next work. Text and
  counters are first, audio second, save persistence third.
- Why text is first: `33/80` has 615 uses, `33/3` has 500, `33/66` has 391 and
  the game has 69 counter objects. The Menu already has the right pages and
  faces; the missing text layer is what makes it unreadable.
- Why audio is second: it does not block the Menu, but the Theater Intro has
  no exit without it, so it blocks the normal game route.
- Next: implement counter digits, then Text Blitter. Rebuild the data pack and
  compare the Menu at a fixed tick before the next hardware test.

## 2026-12-13 — Full data audit before implementing

- The new rule is: read the game's own data first, then implement. No menu
  feature is guessed from a screenshot.
- `scripts/audit.py` now reads the real dispatch arms in `event.rs`, not just
  the hand-written opcode lists, so the missing-opcode report is truthful.
  It also writes `work/audit_objects.tsv` and `work/audit_images.tsv`.
- Totals: 88 frames, 859 objects, 3,270 images, 138 sounds, 17,320
  conditions (58 kinds) and 20,953 actions (110 kinds).
- Biggest missing logic: `-1/-7` NotAlways (239 uses), `2/-23`
  IsOverlappingBackground (215), `2/-36` CompareAlterableString (14),
  `2/64` SetEffectParameter (140),
  `2/19` ForceSpeed (40) and `2/6` SetSpeed (28). The Text Blitter extension
  is the biggest gap: `33/80` (615), `33/66` (391), `33/3` (500) and `33/1`
  (42). It draws the game's text, including the menu. Sound, movement and
  shader effects are still documented gaps. NotAlways is now true, as in
  Anaconda.
- **Menu source check:** frame 4 Menu has 42 editor instances, four layers,
  and 128 events. It contains Button 1..5 pages (images 203, 214, 226, 239,
  265), face pages (44, 50, 282), the `The Fifth Night` art (779), static and
  star counters. It does **not** contain the logo text (image 497), big 3
  (498) or `New Game` strip (536). Those belong only to objects 108 and 47 in
  frames 10 and 8/21. The PC menu with the red logo is therefore not frame 4;
  do not copy those images into frame 4. The frame 4 hub is assembled by its
  own create actions (events 26-30), which the runtime already executes.
- Next: implement the high-use missing conditions/actions in the order the
  audit shows, then compare frame 4 at the same tick against the real game.

## 2026-12-13 — Menu showed editor-only objects

- The menu montage came from objects that Fusion marks
  `DoNotCreateAtStart`. CTFAK and Anaconda both store this as the extra word
  after the object flags, value 6. The parser read the word and threw it away,
  so every editor instance was created: unused Button pages, Star Pieces and
  other overlay art covered the real menu.
- `ObjectDef` now keeps the flag, `start_frame` skips those instances, and
  events can still create them later with the normal creation action. The
  host preview uses the same rule. The menu drops from 42 placed instances to
  17 created instances.
- Animation frame numbers are bank indexes, not image handles. An earlier
  one-off test changed them; it was reverted because the menu effect starts on
  its full-screen frame (505) and the next image is a particle.
- The pack layout changed, so `PACK_VERSION` is now 8. Regenerate `game.fnac`
  with the same decompiler build as the NRO.

## 2026-12-13 — Fresh review: animation state, ink and draw order

- **Animation timing was wrong.** Fusion's direction `repeat` is not a loop
  flag: `0` means loop forever, `n > 0` means play `n` loops then stop. The
  runtime had this reversed and reset loops to frame 0. It now tracks
  `loops_left`, wraps to the direction's `back_to` frame, fires
  AnimationFinished only when a finite animation ends, and holds the last
  frame. Ending is not StopAnimation: `2/16` does not make a finished
  animation advance again, and AnimationPlaying still sees its animation.
- **Animation lookup by table position was wrong.** The animation table is
  sparse (many objects start at animation 12), so `animations[number]` missed.
  Lookup now matches `Animation::index`; a new instance starts on the first
  stored animation index.
- **AnimationFinished was consumed by the first condition.** Fusion queues the
  finish for the event pass, so several conditions can see the same finish.
  The flag is now cleared after the whole pass, not inside the condition.
- **AnimationPlaying (`2/-3`) compared the wrong thing.** Anaconda implements
  it as "current animation index == parameter". The runtime tested
  "not anim_stopped", so every animation number matched. Fixed.
- **Removed speculative tinting.** The renderer applied the raw ink colour
  parameter to every sprite and approximated SimpleMask.fx as a tint. Fusion
  uses the colour parameter only for HWA/shader effects, and the game has 140
  SetEffectParameter actions that this tint cannot follow. Sprites now draw
  untinted; shader effects `2/63` and `2/64` remain unimplemented (the Menu
  reports `2/64`).
- **Blend states simplified.** Removed the redundant alpha-factor writes
  (`dkBlendStateDefaults` already uses One/Zero). Kept exactly three states:
  normal, ink 9 add (`SrcAlpha/One`) and ink 11 subtract (`DstColor/One`,
  reverse subtract).
- **Draw order unchanged and correct.** Layer, then quick backdrops/backdrops,
  then creation order; first placed is at the back. `2/57`/`2/58` keep working
  through `z`. `2/59` MoveBehind and `2/60` MoveInFront are still not handled.
- **Checks:** `cargo check` for fusion-core/format/decompile; Menu (frame 4)
  300 ticks: 0 missing conditions, missing expression `-1/1`, `-1/10`, action
  `2/64`; Night (frame 9) 300 ticks: 0 missing. NRO builds.

## 2026-12-13 — Draw order and ink effects verified

- **Ink numbers.** Anaconda's `mmfparser/data/chunkloaders/objectinfo.pyx`
  defines `ADD_EFFECT = 9`, `SUBTRACT_EFFECT = 11` (0 none, 1 semi-transparent,
  2 inverted, 3 XOR, 4 AND, 5 OR, 6 replace-transparent, 7 DWord, 8 ANDNOT,
  10 monochrome, 12 no-replace, 13 shader). Anaconda's `InkEffect.begin()`
  applies add as `glBlendFunc(SRC_ALPHA, ONE)` and subtract as
  `REVERSE_SUBTRACT` with `glBlendFunc(DST_COLOR, ONE)`. The runtime's 9/11
  mapping was right; the subtract blend was wrong (`SRC_ALPHA` factor) and is
  now `DstColor`, so it computes `dst - src*dst` like the real runtime.
- **Semi-transparent.** The parameter is 0 (opaque) to 128 (invisible), not a
  0-255 alpha. Fixed to `alpha * (128 - v) / 128`. This game has no ink-1
  objects, so it changes no frame today.
- **Draw order.** Anaconda `player/frame.pyx`: `Frame.draw` draws `self.layers`
  in file order, and `Layer.draw` draws `backInstances` (background objects)
  first, then `instances` in list order. Instances are appended in frame-data
  order, so the first placed object is at the back. Our runtime already used
  that order; `collect_sprites` now also puts background objects before the
  actives of their layer. The host preview still had the old reversed guess
  (earlier objects cover later ones); it now uses the same order, respects
  `VisibleAtStart`, and applies the three ink modes.
- **Original image check.** A real menu capture (YouTube storyboard of "FNaC 3
  OST - Menu Theme", 320x180 per tile) shows the title over the dark
  background and the red star at the bottom right. That agrees with first
  placed = back. The menu also shows no bright additive montage at rest, so
  the ink-9 star pieces are not covering the screen there. The host preview
  still draws every VisibleAtStart instance because it does not run start-of-
  frame events; the NRO must be used for the final visual check.

## 2026-12-13 — Milestone 4: the NRO runs in Eden

- First real run: frame 9 (`Frame 2`, a 3072x1024 room panorama) draws in
  Eden with the game's own images, about 60 fps in the Eden status bar. The
  output matches the host preview sprite for sprite, so positions, sizes and
  layer order are correct.
- Real bugs found on the emulator, in the order they blocked the boot:
  1. `dkSwapchainCreate` raised a deko3d error while the libnx console owned
     the display. The game path no longer calls `consoleInit`; the console is
     only used for fatal data errors before deko3d starts.
  2. Eden starts an NRO with **no `argv[0]`**, so `romfsInit` fails and the
     `.dksh` files cannot be opened. `scripts/gen-shaders.sh` now compiles the
     two GLSL shaders with `uam` and embeds them in the NRO as C arrays. The
     NRO no longer uses romfs.
  3. The pre-recorded framebuffer bind lists lived in the same command memory
     that per-frame recording clears. `dkCmdBufClear` recycled those bytes, so
     the GPU ran garbage and Eden asserted in `video_core/memory_manager`.
     The render target is bound at the start of every frame list now.
  4. `DkVtxBufferState.divisor` was 1, which made every vertex fetch the same
     element and produced degenerate triangles. It is 0 (per vertex).
  5. The white 1x1-purpose texture sat at descriptor 4096 of a 4097-entry set.
     It is now the last of 4096 entries (index 4095), so it samples instead of
     returning black.
- A minimal deko3d-only NRO confirmed that Eden does run deko3d (solid red
  clear, 300 presented frames). The failures above were port bugs, not an
  emulator limitation. The probe was removed after the test.
- Texture path: BC1/BC3 bytes go straight to `dkImage` with
  `dkCmdBufCopyBufferToImage`; alpha images blend with the deko3d default
  `SrcAlpha`/`InvSrcAlpha` factors.
- Not verified yet: cursor visibility and the input mapping (stick, A, +),
  audio, and the Start/Menu chain. Start/Menu still wait on the `kcini` save
  extension, so the port boots into frame 9.

## 2026-12-13 — Decompilation audit (before more render work)

- Full static audit of the game's event data: 58 condition types (17,320
  uses) and 110 action types (20,953 uses). 25 conditions and 75 actions have
  no handler yet. Most unused handlers are minigame, Box2D and platform
  movement code; the night frames need far fewer.
- **Frame handle bug.** A "jump to frame" action stores the frame *handle*
  from the compiled game, not its position in the frame list. The handles are
  not sequential (frame 0 Start = 70, frame 9 Frame 2 = 10, frame 11 6AM = 1).
  The runtime now maps the handle to the frame index. Headless run of frame 0
  now follows the game's own route: tick 1 reads the Ini object and jumps to
  frame 11 (`6AM`).
- **Ini object.** `kcini.mfx` is Clickteam's standard Ini object. Its key is
  stored as an inline string item (`14/49` = "1st", `14/86` = "Vsync",
  `14/108` = "level"); the expression parser used to drop the string tail.
  The parser now decodes it. Implemented actions `34/86` (set file), `34/80`
  and `34/93` (set current group), `34/87` (set value), `34/89` (set string),
  and expression `34/82` (get value). Storage is in memory for now; the
  Windows file is `fivecandys3.ini`, group `fivecandys3`.
- **Window vs frame size.** Frame 9 is 3072x1024 (three rooms in one
  panorama). The game window is 1024x768 from the application header. The NRO
  used the frame size as the display size, so it scaled all three rooms into
  the screen and the room looked like a pile of giant images. It now renders a
  1024x768 viewport and clips sprites to that rectangle.
- Frame audit on the real EXE after the fixes:
  - Menu (frame 4): 43 instances, 1,450 events; missing 2 conditions
    (`2/-2`, `2/-3`, animation checks) and 3 actions (`2/64`, `-2/12`,
    `-2/17`, mostly sound and shader parameters).
  - Night room (frame 9): 56 instances; missing `2/-2`, `-2/-8` (sound
    channel), `2/85`, `7/24` and sound actions.
- Next logic work, in order: animation playing/finished conditions, Set
  Effect Parameter (`2/64`), sound actions as documented no-ops, counter
  `7/24`, then Text Blitter (`33/*`, menu text) and layer scrolling.

## 2026-12-13 — Code review against a real ACE table

Found the authoritative Fusion ACE name tables in Anaconda
(`mmfparser/data/chunkloaders/{actions,conditions}/names.py`). They showed
several runtime handlers were guesses:

- `2/15` is **StopAnimation**, not "set frame". `2/16` starts it.
- `2/40` is **ForceFrame**, `2/41` restores it. The port used `2/15` for frames.
- `2/-2` is **AnimationFinished**, not "frame equals N". Frame comparison is
  `2/-1`. `2/-3` is AnimationPlaying and `2/-8` FacingInDirection (a 32-bit
direction mask).
- `2/26` Hide and `2/27` Show were correct; `2/35`/`36` are Enable/DisableFlag;
  `2/57`/`58` are BringToFront/Back. All are now implemented.
- **VisibleAtStart** is object common `ocFlags2` bit 3 (`0x0008`). The parser
  read that word and threw it away, so every object started visible. It is now
  stored and applied (backdrops always start visible).
- Fusion stores instances back-to-front inside a layer (first placed = back).
  The old note here said front-to-back; the later Anaconda player check and the
  original menu image showed that was wrong. See the draw-order entry above.
- Counters and extension objects were drawn as sprites using their placeholder
  image (16x16 white squares). Only backdrops, actives and text now draw.
- **BC3 block order bug.** The packer wrote the 8-byte colour block before the
  alpha block. BC3 expects alpha first, so every texture with transparency was
  garbage on the GPU (the menu became a white striped screen). Fixed and the
  asset pack was rebuilt.

Still not parsed: per-instance **creation data** (initial animation/frame, ink
effect, scale, angle). That is why some overlays still look opaque. The next
decompilation step is chunk `13120` / creation data, then ink effects and
counter digit rendering.

## 2026-12-13 — Object effects and creation data (findings)

- Parsed chunk **17480 (Object Effects)** for the 35 objects that carry it.
  Stored effect id, `SimpleMask.fx` colour and fade. `PACK_VERSION` is 7.
  The later fresh review removed the CPU tint: it cannot follow the animated
  effect parameters, and the shader path is still missing.
- Dumped the shader bank (top-level chunk 8771). This EXE contains **eight**
  shaders: Difference, DirBlur x3, **SimpleMask**, PixelScrambleRev, GrainPS2,
  FlipX, DirBlur x2, PixelScaler. **There is no star-mask shader.**
  `SimpleMask.fx` is a colour fade: `rgb = rgb + (fC - rgb) * fFade`; the menu
  Buttons use it, and their `fFade` is 0.
- Checked every frame for chunks **13119 / 13120** (Additional Frame Item and
  Additional Frame Item Instance). They do **not exist** anywhere in this EXE,
  so this build stores no per-instance creation data (initial animation,
  frame, scale or angle). Instance data in 13112 is the fixed 20-byte record.
- The Star Piece objects therefore keep their object animation, and their
  visual is driven by ink **9** (additive), which the renderer now applies.
  The dark collage seen before was the raw opaque draw, not a missing mask.

## 2026-12-13 — Ink effects and animation conditions

- **Ink effect parsed** from the object bank header (`inkEffect`, blend and
  RGB coefficient). `1` applies the blend coefficient as alpha, `9` and `11`
  set additive/subtractive sprite modes, and the C++ renderer switches its
  blend state per sprite. This removes the full-screen black covers that made
  the Menu go dark.
- **Animation-finished now checks the animation number.** The condition names
  the animation (`Background 2/-2 [17]`). Before, any one-frame background
  animation satisfied it, so frame 9 showed all monster scares at start.
- **Draw order inside a layer is creation order** (first created = back), and
  `BringToFront` raises the sprite later. The previous reversal put black
  overlays in front of the Menu.
- **Menu art still needs Fusion mask/shader effects.** The star pieces are
  700x900 character images that the game masks into a five-point star with an
  object shader (chunk 17480), not a simple ink mode. Drawing them raw gives
  the large dark Candy face. Until that shader is implemented, the test NRO
  starts in the first night room (frame 9) instead of the Menu.
- Headless check: frame 9 for 300 ticks runs 3,315 events, **0 unimplemented
  conditions, expressions and actions**.

## 2026-12-13 — Event parity for the Menu and the night room

- **Expression handles.** An object expression item stores its object handle
  in the item body (`<2/27>` on Active carries handle `109`). The parser read
  the word and dropped it, so every object expression read another object (or
  none). Stored as `Expr.handle`; the VM uses it for lookup and scoping. This
  fixed the 6AM fade sequence and many action parameters.
- **Fast loops.** `-1/14` StartLoop (name + count) and `-1/-16` OnLoop now run
  the matching OnLoop events once per iteration, with `LoopIndex` (`-1/46`).
  The theater intro uses a 32-iteration "RV" loop.
- **Global comparison conditions.** `-1/-28`..`-1/-33` take their operator
  from the condition number, not from the parameter. Fixed equal/not-equal/
  less/less-equal/greater/greater-equal.
- Sound is a documented no-op (`-2/*` conditions false, expressions 0, actions
  ignored). Window title (`36/98`) ignored. `2/85`-`2/87` set scale.
- Verified headless: Menu (frame 4) and night room (frame 9) run with **0
  unimplemented conditions, expressions and actions**. The 6AM frame advances
  after its 4-second timer to the Theater Intro (frame 20, handle 61), which is
  the game's own route when global value 4 is below 7.
- The Theater Intro has no exit without the audio engine: its later events
  test the Active alpha value and night globals only. For this test build the
  NRO starts on the Menu (frame 4); `start.txt` can select any frame. Frame 0
  still boots correctly through 6AM to the intro.

## 2026-12-13 — Milestone 3: Rust runtime inside a deko3d NRO

- New `crates/fnac-runtime`: a `no_std` static library with a C ABI for the
  Switch frontend. It decodes the packed IR, owns the event VM, feeds input and
  returns a sprite list. It builds for `aarch64-unknown-none` with
  `-Z build-std=core,alloc` and links into the NRO with devkitA64.
- New BC1/BC3 image pack (`fusion-format/src/bc.rs`, `assets.rs`): 3,270
  textures, 646 MB on this game, written as `assets.fnac` next to the IR.
  Opaque images use BC1, images with alpha use BC3. This keeps the texture
  working set inside Switch memory; raw RGBA8 would need 2.9 GB.
- New `nro/source/main.cpp` replaces the old preview blitter. It creates a
  deko3d swapchain, loads shaders through romfs/`uam`, uploads textures on
  demand, draws sprites in layer order, paints the frame background and shows
  the virtual mouse. The Rust runtime ticks once per presented frame.
- Input mapping: left stick/D-pad/touch move the virtual mouse, A clicks and
  sends Enter, B sends Escape, X sends Space, Y sends Z, L sends Shift.
- Event VM additions this pass: mouse-over and click conditions (used 151
  times by the menu), object creation (`-5/0`), set alpha (`2/65`), set global
  value (`-1/27`), destroy counter, mouse cursor actions, display settings.
  Changing an animation now refreshes the image, hot spot and size.
- The NRO loads `game.fnac` and `assets.fnac` from its own folder,
  `sdmc:/switch/fnac3/`, `sdmc:/switch/` or `sdmc:/`. `start.txt` selects a
  frame (default 9, the night room).
- Why not the menu yet: frame 0 (`Start`) and the menu UI depend on the
  `kcini` INI object (`34/82` and friends). Its save-file key encoding is not
  decoded yet, so those conditions fail and creation events never run. The
  night frame 9 has real instances and runs without that dependency.
- Build fixes: single-pass Makefile (paths with spaces work), quoted include
  and library paths, Rust relocation model `static`, `-z notext`, libnx
  `malloc` as the global allocator, and libnx `abort` in the panic handler.
- Not verified yet: the NRO has not been run. Builds clean; texture upload and
  deko3d output need a test on Eden/hardware.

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
- The object-picking rules, timers and movements are written from the event
  data and from reference projects. They are not compared with the PC game.

## Rules I followed

- Never put game files in the repository.
- Build tools are cross-platform shell + Rust; no PowerShell.
- Do not guess game logic. Read the game's own event data and reproduce it.
