# TODO

Open items for the Five Nights at Candy's 3 Switch recompilation. Newest and
most urgent first. Check an item off only when the fix is built and checked.
See `PLAN.md` for the full plan and `JOURNEY.MD` for what each build changed.

## Open bugs after build 1216p

- [ ] **Loud looping sound across a frame jump.** The Deepscape "Shadows" loop
      (frame 23, event 3, channel 3, handle 87) is never stopped. Sound
      channels stay alive across frames, so the loop keeps playing in
      Loading (frame 8). Loading events 4/5 run `StartLoop "RV"` on channels
      2..33 with volume 100, frequency 48000 Hz and pan 0, which makes
      channel 3 louder and faster. No stop action (`-2/15` or `-2/1`) exists
      in frames 22/23. Next step: stop the channels when the frame changes
      (clear `channels` in `Runtime::enter_frame` in `crates/fusion-core/src/vm.rs`).
      Check headless with `FNAC_DEBUG_SOUNDS=1` on frame 5 (600 ticks) and on
      frame 23 then a jump to frame 22.
- [ ] **Deepscape dialogue boxes do not show.** The dialogue box (object 319)
      and Text Blitter (object 320) are at editor x 128 and 40, and the
      events only set Y (`F4 + 16`, `F4 + 24`). The camera scroll X is 2016
      (camera on Mary), so the sprites land at screen x -1888 and the Switch
      frontend culls them. Frames 23/26/29/32/35 have the same setup. Text
      and group activation work (frame 23 event 11 sets the text). Next step:
      find the real X rule for the HUD layer (layer 3) and the layer flags
      (layer 0 is probably hidden at start). Check headless that the box
      sprite 2279 is on screen 0..255 x 0..191 with the text visible.
- [ ] **Rock texture in Deepscape is squeezed.** Object 318 (image bank 2217,
      32x32) has the right position, size and texture in the VM dump and in
      a software render, but the console photo shows it at half width. Needs
      a hardware check.
- [ ] **Gray base and red creature behind Deepscape 1.** Our composite shows a
      gray solid layer (object 1341, 31,31,31) and the red creature (object
      322, image 2263) at the top left. The original reference screenshot has
      neither. Check the layer flags (layer 0) and the object 322 position
      events.
- [ ] **Bed dialog stop position.** The player stops 4 px above the bed
      trigger because pixel-accurate collision (fine collision) is not
      implemented.

## Open hardware checks

- [ ] Night 1 loads after the Night Intro and reaches Frame 2 (fix in 1216p).
- [ ] Dialogue boxes and text show in Deepscape (not fixed yet).
- [ ] Yes/No choice on the tape question accepts Space (fix in 1216o).
- [ ] Dialogue prompts show the A button (1216o).
- [ ] Latest audio mixer keeps time across heavy frames (open since the
      mixer change).
- [ ] Settings prompt row draws correctly (1216j).

## Later work (from PLAN.md)

- [ ] Layer scroll and parallax (sort by Y `32/95` is done).
- [ ] Platform Movement and Box2D objects, only where a frame uses them.
- [ ] Full night event coverage: cameras, doors, vents, power, scares and 6 AM.
- [ ] Real-hardware performance and memory pass.
- [ ] Remaining Text Blitter actions, layer effects and animation actions
      `33/130`..`33/132`.
