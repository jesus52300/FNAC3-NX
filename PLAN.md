# Near-future plan

Updated 2026-12-13. This is the working order for the next changes. It is based
on the measured opcode counts in `work/audit.md`, not on guesses.

## Rule

The game's own data decides what to build. Every feature must come from an
opcode, an object type or a frame that the real EXE uses. Do not add art or
logic from a video or a screenshot.

## Weighted order

Impact is how much the feature changes the playable result. Effort is the work
and risk. A high impact with a low effort goes first.

| Rank | Work | Impact | Effort | Main reason |
|---:|---|---:|---:|---|
| 1 | Counter digits, then Text Blitter | 5 | 4 | The menu and all dialogue are text. `33/80` has 615 uses, `33/3` 500 and `33/66` 391. Counters add 69 more objects. |
| 2 | Audio: OGG decode, mixer, channels (decode, mixer and channels are written; the hardware check is open) | 4 | 5 | The Theater Intro has no exit without sound. The nights also lose their timing and scares. |
| 3 | `kcini` save file persistence | 3 | 2 | Menu routes and unlocks already read values in memory. They are lost on exit. |
| 4 | Movement, Layer, Platform and Box2D | 3 | 4 | Needed by the night frames and minigames. Smaller reach than text or audio. |
| 5 | Night parity pass | 5 | 5 | Do this after text, audio and movement. Compare every night frame at fixed ticks. |
| 6 | Real-hardware pass | 4 | 2 | Do this after the Menu is readable. Check 60 fps, memory, controls and clean exit. |

### Why this order

- **Text first.** The menu already loads the right pages, faces and layers. It
  is unreadable because the text layer is missing. Counter digits are the
  smallest part and remove the visible debug glitch. Text Blitter then covers
  the menu, dialogue and HUD.
- **Audio second.** It does not block the Menu, but it blocks the normal game
  route after the Theater Intro. It is the largest single engine task.
- **Save third.** It is small, and the in-memory `kcini` values already drive
  the menu conditions. Persistence makes progress and unlocks real.
- **Movement fourth.** Most of the night is point-and-click, so this is less
  urgent than text or sound. It is still required for 1:1 frames.
- **Night parity fifth.** It depends on the systems above. A pass now would
  measure the same gaps again.
- **Hardware sixth.** A readable Menu is the first useful hardware test. The
  old preview NRO already proved the toolchain and image path.

## Latest fixes (2026-12-24, build 1216p)

- **Night 1 stuck on Loading (root cause).** Condition `-1/-4` (Restrict
  actions for N ms, Anaconda `RestrictFor`) was missing. It fires once, then
  not again until N ms since the last trigger. Frame 5 (Night Intro) uses it
  to jump to frame 8 (Loading). The runtime keeps `restrict_last` per event,
  cleared at frame start. Headless frame 5: tick 420 jumps to frame 8, tick
  480 to frame 9 (Frame 2), 0 unimplemented.
- **Open: looping sound across frame jump.** Channels stay alive across
  frames, so the Deepscape "Shadows" loop (channel 3) keeps playing in
  Loading and Loading's `StartLoop "RV"` makes it louder and faster. Plan:
  stop channels when the frame changes. Not in this build.
- **Open: Deepscape dialogue off-screen.** Box (object 319) and Text Blitter
  (320) are at world x=128/40; scroll X is 2016 (camera on Mary), so screen x
  is -1888 and the Switch frontend culls them. The events only set Y. Not in
  this build; needs the real HUD/layer X rule.
- **Open: rock in Deepscape.** Not changed.

## Fixes in build 1216o

- **Yes/No choices stuck (root cause).** Condition `-1/-7` (Not Always) was
  treated as always true. In Fusion it is the run-once latch: the event runs
  once on the tick its other conditions become true and re-arms when they are
  false. Frame 22 event 88 set the dialogue input delay (`value 10 = 30`) on
  every tick, so events 92/95 (which wait for `value 10 <= 0` before accepting
  Space) never fired. The runtime now latches Not Always events.
- **Button prompts.** The CONTINUE and INTERACT prompts now show the A icon.
  Button A already sends Space (32) together with Enter and the mouse click;
  the left stick / D-pad still change the Yes/No highlight (A/D keys).
- **Rock in Deepscape.** Not changed in this build.

## Fixes in build 1216n

- **Dialogue text cut to one line.** Action `2/49` (set alterable string) used
  the first literal of the text parameter only. It now evaluates the whole
  expression, so `text + NewLine$ + text` strings show all lines. This is the
  cause of the dialogue boxes that showed one line and a `▼`.
- **Yes/No choices could not be picked.** The game waits for `Space` (32) to
  confirm and `A`/`D` (left/right) to change the choice, never Enter or the
  mouse. Button A now sends `Space` as well as Enter and the click; the left
  stick / D-pad still send A/D. The tape question can be answered.
- **B quit to the homebrew menu.** B sent `Escape`, and the frames use `Escape`
  for "End application". B no longer sends any key. Use `+` to exit.
- **Deepscape speed.** `object_def` did a linear scan over 859 definitions for
  every instance every tick and inside the sprite sort comparator. It is now
  an O(1) table lookup. Only instances whose animation frame changed refresh
  their image, and sprite sort keys are computed once before an unstable sort.
  Headless frame 23, 600 ticks: 24.2 s before, 6.7 s after on the PC build
  (both include the same startup work).
- **Rock texture in Deepscape.** Still open. The rock (object 318, image bank
  2217, 32x32) has the right position, size and texture in the VM dump and in
  a software render, but the console photo shows it squeezed to half width.
  Needs a hardware check.

## Fixes in build 1216m

- **Chroma-key transparency.** `image::decode` compared the stored RGB key
  with swapped red and blue bytes, so sprites with a colour key (magenta or
  green background, for example Dreamscape Mary 1366, Deepscape cat 2263 and
  tiles 2483/2302/2277) drew as solid pink/green boxes. The 24-bit and 32-bit
  paths now compare `r/g/b` to `key_r/key_g/key_b`; `assets.fnac` is rebuilt.
- **Dialogue boxes off-screen.** Frame view expressions `-3/2` (view left X),
  `-3/4` (view top Y) and `-3/5` (view bottom Y = scroll_y + window height)
  now return the view scroll. The game sets the dialogue box and Text Blitter
  Y to `F4 + 16` / `F4 + 24`, so the box was above the screen once the camera
  scrolled. Headless frame 22: bed dialog `Whoa, hey!` and cat dialog
  `Hello! It's me!` draw with the box at screen y 16 and glyphs at y 24.
- **Deepscape frame rate.** Frames 23/26/29/32/35 have 1,451 visible sprites
  (tile grid). The NRO culls sprites outside the game window and draws runs
  of sprites with the same texture, blend mode and key texture in one draw
  call.
- **Cursor.** The yellow virtual cursor is drawn on the Menu (frame 4) only.
- **L Run prompt.** The prompt atlas has the L button icon and a `RUN` label.
  Deepscape frames 23/26/29/32/35 show `stick Move`, `X Interact`, `L Run`,
  `+ Exit`. The `Continue` legend appears only when a Text Blitter is visible
  on screen (`fnac_text_active` checks the view scroll and the 256x192 view).

## Fixes in build 1216l

- **Fine collision.** Preference bit 10 (`FineCollisions`) is read from the
  object common block. The decompiler builds bit-packed opacity masks for the
  338 images used in Active/Active collision conditions (30,817 bytes, pack
  version 15). `2/-14`/`2/-4` now collide on opaque pixels; a side without a
  mask keeps its box. Headless frame 22 D x72 + S x60 stops Mary at (136, 337).
- **Bed dialog.** With the bed top sprite's transparent rows ignored, the
  Bottom detector overlaps Bed Trigger and space shows the bed dialog
  (`Whoa, h` typing). Cat dialog (`Hello! It's me!`) still works.
- **Prompt row label.** Label moved from off-screen `168 - scroll_x` to world
  x 1184 (screen 161 at scroll 1023). ON/OFF button width matches the other
  settings buttons (191 px).

## Fixes in build 1216k

- **Qualifier collision and picking.** Object headers now keep their eight
  qualifier ids. `0x8000 | q` object parameters resolve to all objects with
  qualifier `q`. Collisions against qualifier 80 (bed, cat trigger, bed top)
  now stop the player. Headless frame 22: D x72 then S x60 stops Mary at
  (136, 332) before the bed.
- **Negated object conditions.** A negated condition now picks the instances
  where the condition is false instead of leaving an empty scope. This was
  why "not colliding with qualifier 80" never blocked movement.
- **Facing and walk animation.** `2/18`/`2/23` convert a constant direction
  mask (1 right, 256 up, 65536 left, 16777216 down) to a direction index.
  `2/17` no longer resets the frame when the animation number is the same.
  Headless frame 22: A/D/W/S move and change the Mary sprite (left 819,
  right 818, up 813, down 820). Cat trigger + space shows the `Hello!` dialog.
- **Prompt row in settings.** Changed the row to a left label `PROMPTS:` and
  an ON/OFF button, and the white solid-colour texture now uses the same
  RGBA8 pitch-linear layout as the working prompt atlas. Not yet seen on
  hardware.
- Known open item: the bed dialog. The stop position is 4 px above the bed
  trigger because the bed's top sprite has transparent rows and the original
  uses pixel-accurate collision for it. Fine collision is not implemented yet.

## Fixes in build 1216j

- **Menu A starts New Game.** The virtual cursor now starts on the New Game
  button center (186, 504) when frame 4 opens, so A clicks it without touch.
  Headless: click at that point jumps to frame 6 `New Game` at tick 24.
- **Settings panel and scroll.** Frame chunk 13122 (virtual frame rect) and
  13129 (frame shader) are parsed. `-3/8` / `-3/9` CenterDisplayX/Y now scroll
  the view with the original clamp; sprites, text and mouse hit tests use the
  scroll. Clicking Settings now slides the panel in to scroll 1023.
- **Dreamscape look.** Frame 22/25/28/31/34 enable shader 7 `PixelScaler.fx`
  with the `PixelGrid` image (image index 505). The Switch frontend draws those
  frames at 4x with the nearest sampler, then subtracts the 1024x768 grid over
  the game window, matching the original 256x192 virtual screen.
- **Dreamscape movement.** `2/1` now resolves the parent field as object info
  (first live instance) instead of an instance handle, and `2/-23` only blocks
  on obstacle backdrops (`obstacle != 0`), not decorative collision tiles.
  Headless: W, A, S and D each move Mary one pixel in frame 22. The left stick
  analog Y for the virtual mouse is also corrected (positive is up).
- **Negated animation condition scope.** `2/-3` with negation is now per
  instance, so events such as the Settings button click keep their picked
  button and their flag/value actions run.
- **Prompt toggle.** The settings panel now has a `PROMPTS: ON/OFF` row
  (frame coords 1728, 528) with the A icon. A or touch toggles it; prompts stay
  on by default and the choice is saved in `fnac3_prompts.cfg` next to
  `game.fnac`.

## Fixes in build 1216i

- **New Game cutscene no longer freezes after the last dialogue line.**
  `-4/0` SetTimer now clears the timer condition latches. Frame 6 event 11
  resets the timer, and event 12 (which starts the fade and the jump to frame
  22) checks `timer > 3000` again. Without the clear, `timer_crossed()` stayed
  true for the old threshold and event 12 never ran. Headless: frame 6 now
  jumps to frame 22 `Dreamscape 1` at tick 3361.
- `2/-23` Active overlaps a backdrop is implemented (bounding box against
  backdrop instances with collision/obstacle enabled). Frame 22 now reports 0
  missing conditions.
- `2/1` Set position treats the first parameter field as a parent object; the
  PlayerCollision detectors now stay around Mary instead of moving to (0, 0).
- The Switch frontend maps the left stick and D-pad to WASD as well as the
  mouse, and draws small controller prompt icons: `A` next to visible menu
  buttons, and a compact bottom-right legend (A Select, stick Move, - Type,
  + Exit; X Continue in dialogue; stick Move, X Interact in Dreamscape). The
  icons come from the user's Nintendo Switch prompt pack through
  `scripts/gen-prompts.py` -> `nro/source/prompts_data.h`.

## Fixes in build 1216h

- `-3/2` Jump to frame now uses the frame handle table as a table of frame
  indexes (parameter -> destination frame), so Menu New Game reaches frame 6
  `New Game` instead of the riddle frame.
- Images used with the `PixelScrambleRev` shader are packed lossless (RGBA8,
  format 2) so the shader subtraction shows the picture instead of noise.
- The audio mixer keeps its own cursor for a playing sound and only seeks on a
  real seek; loops wrap inside the mixer. This stops the backward jumps on
  heavy frames.

## First change: counters and Text Blitter

**State: in progress.** Counter digits (object type 7) and Text Blitter
(object type 33) now draw. The runtime runs the text actions `33/80` (set
text, 615 uses), `33/129` (append), `33/66` (set text colour, 391 uses,
through `RGB(r,g,b)`), `33/1`/`33/2`/`33/3` (position), `33/49` (alterable
string), `33/65` (alpha) and the riddle's `33/-42`/`33/-36`/`33/31`..`33`
checks; Active string compare `2/-36`, MoveBehind `2/59`, MoveInFront
`2/60`, SetTimer `-4/0`, AddGlobalValueInt `-1/31` and StopLoop `-1/15` are
also handled. Counter and Text Blitter generic actions `7/26` (hide), `7/27`
(show), `7/24` (destroy), `7/60` (move in front), `7/64` (effect parameter),
`33/24`..`33/27` and `33/111` (word wrapping on) are handled, and Layer
`32/95` sorts a layer by Y. The remaining used `33/*` actions are the animation
ones (`33/130`..`33/132`); their animation types are not documented, so they
stay unimplemented until a source documents them.

1. Render counter digits for object type 7. Read the counter block from the
   object definition: font, size, colour, alignment and zero padding.
2. Read the Text Blitter object data: font, character set, spacing, alignment,
   colour and blitter flags.
3. Implement the used actions in this order:
   `33/80` set text, `33/3` set colour or format, `33/66` set font or size,
   `33/1` and the remaining `33/*` actions from the audit.
4. Draw text in the same layer and creation order as every other sprite.
5. Rebuild the data pack and the NRO. Compare the Menu at a fixed tick with the
   real game. Then compare the `New Game` and dialogue frames.

**Done when:** the Menu shows its real labels, version and credits; the night
HUD shows real counter values; no text is drawn from a guessed font.

**Checked so far:** host build passes; the Menu (frame 4) runs 300 ticks with
0 missing conditions and only `2/64` missing. The text itself is not yet
compared against the real game on hardware.

## Second change: audio

**State: in progress.** `sounds.fnac` holds the 138 Ogg samples and the packed
IR holds each sample's length. The engine runs `-2/11` play, `-2/12` stop,
`-2/15` stop all and `-2/-1` is-playing with real timing. The NRO still has no
decoder and no `audout` output, and the channel, music, volume, pan and
frequency actions are not decoded.

1. Decode the 138 Ogg Vorbis sounds at load or on first use.
2. Add a mixer with the channels, volume, pan, loop and fade actions that the
   event data uses.
3. Map `-2/*` conditions and expressions to real channel state.
4. Make the Theater Intro advance on its own sound-finished events.

**Done when:** the Start route reaches the Menu without a test frame override,
and the night sounds follow the event data.

## Third change: save file

**State: implemented, hardware check open.** `Runtime` now serializes and
parses the Ini object state (`ini_text`, `ini_load`). The Switch frontend loads
`fivecandys3.ini` from next to `game.fnac` before the first tick and saves it
when the game changes a value (throttled to every 30 ticks) and on exit. A
write goes to a `.tmp` file first, then rename. The game uses only file
`fivecandys3` and group `fivecandys3`; a missing file leaves the in-memory
defaults unchanged.

1. Match `kcini` group, key and value behaviour, including default values.
2. Write to the SD card in a Switch-safe way: temporary file, then rename.
3. Keep the PC `.ini` format out of the repository and out of the NRO.

**Done when:** progress, unlocks and settings survive a restart, and a missing
file gives the same defaults as the original.

**Checked so far:** host round-trip on frame 0 (`Start`): the run writes
`warning` and `Vsync=1`, and a second run loads both values back. Not yet
checked on Switch hardware.

## Later work

- Layer scroll and parallax (sort by Y `32/95` is implemented).
- Platform Movement and Box2D objects, only where a frame uses them.
- Full night event coverage: cameras, doors, vents, power, scares and 6 AM.
- Real-hardware performance and memory pass.

## Not now

- Joystick objects and the Windows menu bar.
- Mods, achievements or extra screens that the original does not have.
- Any visual asset that is not in the user's EXE.
