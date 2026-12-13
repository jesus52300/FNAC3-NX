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
| 2 | Audio: OGG decode, mixer, channels | 4 | 5 | The Theater Intro has no exit without sound. The nights also lose their timing and scares. |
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

## First change: counters and Text Blitter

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

## Second change: audio

1. Decode the 138 Ogg Vorbis sounds at load or on first use.
2. Add a mixer with the channels, volume, pan, loop and fade actions that the
   event data uses.
3. Map `-2/*` conditions and expressions to real channel state.
4. Make the Theater Intro advance on its own sound-finished events.

**Done when:** the Start route reaches the Menu without a test frame override,
and the night sounds follow the event data.

## Third change: save file

1. Match `kcini` group, key and value behaviour, including default values.
2. Write to the SD card in a Switch-safe way: temporary file, then rename.
3. Keep the PC `.ini` format out of the repository and out of the NRO.

**Done when:** progress, unlocks and settings survive a restart, and a missing
file gives the same defaults as the original.

## Later work

- Layer scroll and parallax.
- Platform Movement and Box2D objects, only where a frame uses them.
- Full night event coverage: cameras, doors, vents, power, scares and 6 AM.
- Real-hardware performance and memory pass.

## Not now

- Joystick objects and the Windows menu bar.
- Mods, achievements or extra screens that the original does not have.
- Any visual asset that is not in the user's EXE.
