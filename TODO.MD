# TODO

Open items for the Five Nights at Candy's 3 Switch port. Newest and
most urgent first. Check an item off only when the fix is built and checked.
See `PLAN.md` for the full plan and `JOURNEY.MD` for what each build changed.

## Open bugs after build 1216q

All of these are visual only, except the Settings section bug. None blocks
the game.

- [ ] **Settings section.** It had a bug on real hardware. The section is
      reworked in build 1230a; check it again on a console.

- [ ] **Frame 38 cross-fade.** It starts from black, not from the picture of
      the frame before.
- [ ] **Night darkness.** The shade and the flashlight of frame 9 are merged
      by code made for that one layer. Other layers with an ink effect would
      not draw right; the game has none.
- [ ] **Difference ink.** Drawn with the exclusion blend, which is close but
      not equal for mid tones.

## Fixed in build 1216q (checked headless and in Eden, not on a console)

- [x] Loud looping sound across a frame jump: sounds stop on a frame change,
      as the application option of the game says.
- [x] Deepscape dialogue boxes: the box and its text are on screen.
- [x] Rock texture in Deepscape at half width: it was a texture tile size
      error, and it also broke the "12 AM" text of the nights.
- [x] Bed dialogue in Dreamscape: "Go to sleep?" opens and starts the night.
- [x] Replace colour (`2/84`, the angry boss of Candy's Adventure), `GrainPS2`
      noise (frames 48 and 49) and the `DirBlur` shader of whole frames
      (Game Over and frames 46 to 49).
- [x] Gray base and red creature behind Deepscape 1: not seen in the new
      renders of frame 23.

## Fixed in build 1230a (checked headless, not on a console)

- [x] Tape player: it stops at the end, rewinds in real time and plays again.
- [x] Minigame colours: the pixel art is lossless. Needs a new `assets.fnac`.

## Open hardware checks

The port is tested on hardware: night gameplay runs and the Menu runs. The
Settings section has a bug. These checks are still open:

- [ ] Night 1 loads after the Night Intro and reaches Frame 2.
- [ ] Dialogue boxes and text show in Deepscape.
- [ ] Yes/No choice on the tape question accepts A.
- [ ] Dialogue prompts show the A button.
- [ ] Sound: every sound streams from its own decoder now. Listen for gaps in
      the nights, where the most sounds play together.
- [ ] Settings rows draw correctly: volume, sensitivity, prompts.
- [ ] The bars follow a held A and a finger, the volume changes, and both
      values are still there after a restart.
- [ ] B goes back from Settings to the menu.
- [ ] The boosted sound (version 0.3.0) is loud enough and does not crackle.
- [ ] The walking minigames have even scanlines, and no text is cut.
- [ ] 60 fps and memory in frame 17 (6,406 instances) and in the nights.

## Later work

- [ ] Compare the nights with the PC game side by side: camera, scares and
      timing. The events run, but no one compared them with the original.
- [ ] Play every minigame and every night to its end by hand. The headless
      runs reach 6 AM only in nights 1 and 2.
