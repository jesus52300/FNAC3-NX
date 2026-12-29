# Near-future plan

Updated 2026-12-29. This is the working order for the next changes. It is based
on the measured opcode counts in `work/audit.md`, not on guesses.

## Rule

The game's own data decides what to build. Every feature must come from an
opcode, an object type or a frame that the real EXE uses. Do not add art or
logic from a video or a screenshot.

## Order

Text, sound, the save file, movement, Platform and Box2D are done. Every
condition and action of the game has code. What is left is mostly checks:

1. **Playtests.** Build 1216q is tested on a console: night gameplay runs and
   the Menu runs, with a bug in the Settings section. Still open: 60 fps,
   memory, sound, controls and clean exit. The list is in `TODO.MD`.
2. **Parity pass**, after the playtests. Compare each night with the PC game at
   fixed times: cameras, doors, power and scares. Then the other scenes.
3. **Visual gaps.** The frame 38 cross-fade and the exact difference blend.

## Latest fixes (2026-12-29, build 1216q)

- New event engine, headless renderer, layer effects, streamed sound and the
  texture fixes. See `JOURNEY.MD` for the list and the checks.
- `game.fnac` has pack version 16. The NRO refuses an older file.

Older builds are in `JOURNEY.MD`.

## Not now

- Joystick objects and the Windows menu bar.
- Mods, achievements or extra screens that the original does not have.
- Any visual asset that is not in the user's EXE.
