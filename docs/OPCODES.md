# Opcode coverage

Generated from the real v1.0.3 executable (Fusion build 287).

## Implemented in the runtime

The code is the list: the match arms of `eval_condition` and `do_action` in
`crates/fusion-core/src/event.rs`. `python scripts/audit.py` compares them with
the decompiled game and writes `work/audit.md`. As of build 1216q:

- conditions of the game without code: none
- actions of the game without code: `2/84` (replace colour, one use: frame 17,
  event 265)

The tables below explain the common ones. They are not complete.

Comparison codes used by every `compare` parameter:

| code | meaning |
| --- | --- |
| 0 | `=` |
| 1 | `<>` |
| 2 | `<=` |
| 3 | `<` |
| 4 | `>=` |
| 5 | `>` |

Conditions:

| type/num | meaning |
| --- | --- |
| `-3/-1` | start of frame |
| `-1/-1` | always |
| `-1/-3` | compare two general values |
| `-1/-6` | run this event once |
| `-1/-7` | Not Always: run once while the other conditions stay true; re-arms when they turn false |
| `-1/-4` | Restrict actions for N ms: fires once, then not again until N ms since the last trigger |
| `-1/-24` | OR |
| `-1/-25` | OR (logical) |
| `-1/-28` .. `-1/-33` | compare global value (`=`, `<>`, `<=`, `<`, `>=`, `>`) |
| `-1/-12` | group is activated |
| `-1/-14` | menu option selected (always false: no menu bar on Switch) |
| `-6/-1` | key pressed |
| `-6/-2` | key held |
| `-6/-4`, `-6/-7`, `-6/-9` | mouse over object, mouse click on object, any key |
| `-4/-1` | timer is greater than N ms |
| `-4/-2` | timer is less than N ms |
| `-4/-7` | timer equals N ms |
| `-4/-8` | every N ms |
| `-4/-6` | on timer event |
| `2/-42`, `2/-27` | compare alterable value |
| `2/-24`, `2/-25` | flag off / flag on |
| `2/-17`, `2/-16` | compare X / compare Y |
| `2/-1` | compare current animation frame |
| `2/-14`, `2/-4` | collision / overlapping object. Collision uses the picked instances per instance; a negated condition picks instances that do not collide. Object parameter `0x8000 | q` is a qualifier reference and matches every object that has qualifier `q` in one of its eight header slots. |
| `2/-23` | active overlaps a solid obstacle backdrop (obstacle flag set, not decorative collision) |
| `7/-81` | compare counter value |
| `-2/-1`, `-2/-8` | Sound: sample not playing / channel not playing |

Actions:

| type/num | meaning |
| --- | --- |
| `-3/2` | jump to frame |
| `-3/4`, `-3/5`, `-3/6` | end app, restart app, restart frame |
| `-4/1` | fire timer event after a delay |
| `-1/0` | comment / group marker (does nothing) |
| `-1/6`, `-1/7` | activate group, deactivate group |
| `-3/8`, `-3/9` | center display X / Y: scroll the frame view, clamped to the virtual frame size |
| `2/1`, `2/2`, `2/3` | set position, X, Y (`2/1` adds the position of the first live instance of the parent object info when the first field is > 0) |
| `2/17`, `2/18`, `2/23` | change animation, set direction. `2/17` keeps the frame when the animation number does not change. `2/18`/`2/23` read a constant parameter as a 32-direction bit mask (lowest set bit) and an expression parameter as a direction index 0..31. |
| `2/-3` negation | animation is not N is evaluated per instance so event actions keep their picked object |
| `2/24`, `2/26`, `2/27`, `7/24`, `7/26`, `7/27`, `33/24`, `33/26`, `33/27` | destroy, hide, show (generic actions for Active, Counter and Text Blitter) |
| `2/60`, `7/60` | move in front of the object parameter |
| `2/64`, `7/64` | set effect parameter |
| `2/31`, `2/32`, `2/33` | set / add / subtract alterable value |
| `2/35`, `2/36` | set flag on / off |
| `2/49` | set alterable string (the text parameter is evaluated, so joined strings and `NewLine$` become the full multi-line text) |
| `2/61` | move to layer |
| `7/80`, `7/81`, `7/82` | set / add / subtract counter |
| `-2/1` | Sound: stop every sample |
| `-2/11` | Sound: play a sample on a channel |
| `-2/12` | Sound: play a looping sample on a channel |
| `-2/15` | Sound: stop one channel |
| `-2/17`, `-2/18` | Sound: set channel volume / pan |
| `-2/19`, `-2/21`, `-2/23` | Sound: set sample position / volume / pan |
| `-2/32`, `-2/33` | Sound: set channel / sample frequency |
| `-2/0`, `-2/4`, `-2/6` | Sound: play, play looping, stop a sample |
| `33/80` | Text Blitter: set text |
| `33/129` | Text Blitter: append text |
| `33/66` | Text Blitter: set text colour (value from `RGB(r,g,b)`) |
| `33/111` | Text Blitter: word wrapping set on (ACE 31 + 80) |
| `32/95` | Layer: sort by Y (decreasing) (ACE 15 + 80) |

Expressions: constants, strings, global value, frame width/height/number,
 frame view (`-3/2` view left X = `scroll_x`, `-3/4` view top Y = `scroll_y`,
 `-3/5` view bottom Y = `scroll_y` + window height; the game uses these for
 mouse tests and to keep dialogue boxes on screen), timer value, object count,
 object X/Y/left/right/top/bottom/width/height, animation frame/number,
 direction, alterable value/string, alpha, layer and counter value. Arithmetic is parsed with the Fusion precedence (`+ -`, then
 `* / mod`, then `^`) and the parenthesis items `-1/-1` and `-1/-2`, like
 Anaconda's evaluater. System functions `-1/1` Random (0..n-1), `-1/10`
 Sin and `-1/11` Cos (degrees), `-1/19` Left$, `-1/20` Right$, `-1/21` Mid$,
 `-1/22` StringLength and `-1/42` RGB(r,g,b) are implemented; Fusion stores
 each argument as a nested expression that ends at its closing parenthesis.

`-1/-7` (Not Always) is an event latch, not a plain true condition. Like
Anaconda, an event that has it runs on the tick its other conditions first
become true, does not run again while they stay true, and re-arms when they
become false. The Dreamscape dialogue box uses this for its Yes/No prompt:
event 88 sets the 30-tick input delay (`value 10 = 30`) once, event 89
decrements it, and events 92/95 wait for `value 10 <= 0` before accepting
Space. Treating Not Always as always true reset the delay every tick.

`-1/-4` (Restrict actions for N ms) is the per-event throttle from Anaconda
(`RestrictFor`). It is true the first time, and after that only when more
than N ms have passed since its last trigger. The runtime keeps one last
trigger time per event (`restrict_last`, cleared at frame start). The Night
Intro (frame 5) jumps to Loading (frame 8) through such an event; without it
the jump never ran and the intro stayed on its first part.

Event groups are structural: Fusion stores a group as system condition
`-1/-10` (parameter 38 = flags, id, name) and an end marker `-1/-11`. The
decompiler turns them into `Frame::groups` and tags each event with its group
path. Group header flag bit 0 means "deactivated at start". The runtime keeps
one active flag per group and skips events inside a deactivated group.

Timer object: `-4/0` SetTimer sets the value the Timer conditions compare
(`frame_time_ms - timer_base_ms`, reset to 0 at frame start). `-4/-1` greater,
`-4/-2` less, `-4/-7` equals and `-4/-8` every use that value. A reset also
clears the per-frame `timer_fired`/`timer_every` latches, so a threshold can
fire again after the game restarts the timer (frame 6 needs this for event 12).

Object parameters (parameter code 1) carry a flag in bit 15 for some tests
(collision, draw order). `param_object` masks it off, so
`IsCollision/IsOverlapping 2/-4`/`2/-14` and the draw-order actions resolve
the right object.

Collision `2/-14` / `2/-4` uses fine detection when an object's common
preferences bit 10 (`FineCollisions`) is set. The decompiler packs a bit
opacity mask (`ImageRef.mask`) for images on either side of Active/Active
collision conditions; `overlaps` checks opaque pixels, and a side without a
mask keeps its bounding box.

Object type 7 (counter) draws its digits from the counter block: display type
1 (numbers), digits `0..9`, `-`, `+`, `.`, `e`, and the zero-pad flag. Object
type 33 (Text Blitter) draws its glyphs from the object's own glyph sheet,
using `char_width`, `char_height`, the character map, the sheet offsets and the
spacing fields.

Ini object (`kcini.mfx`): actions `34/86` (set file), `34/80`/`34/93` (set
group), `34/87` (set value), `34/89` (set string) and expression `34/82` (get
value). Every `34/86` and `34/80` use in the game passes `fivecandys3`. On the
Switch the frontend loads `fivecandys3.ini` from next to `game.fnac` before the
first tick and saves it through a temporary file and rename when a value
changes or on exit.

Generic object actions below 80 apply to every object type. The game uses
`24` destroy, `26` hide, `27` show and `60` move in front on Counter and Text
Blitter objects too. In frame 9 the start event `7/24` destroys the developer
debug counters (`C Frame X`, `C View`, `C Rat A`..) when global value 3 is 0.

`-3/2` Jump to frame with a constant parameter uses that parameter as an
index into the frame handle table (chunk 8747); the table value is the
destination frame index. An expression parameter is a 1-based frame number.

`type/num` is the pair Fusion stores for each condition and action. The
counts order the work; the table above lists what the runtime already runs.

- 60 distinct conditions, 17684 uses
- 111 distinct actions, 21317 uses

## Object types

| type | meaning |
| --- | --- |
| -7 | player |
| -6 | keyboard |
| -5 | create |
| -4 | timer |
| -3 | game |
| -2 | speaker |
| -1 | system |
| 0 | quick backdrop |
| 1 | backdrop |
| 2 | active |
| 7 | counter |
| 32.. | extensions |

## Conditions

| type/num | uses |
| --- | --- |
| `2/-42` | 5948 |
| `2/-24` | 1795 |
| `2/-25` | 1595 |
| `-1/-3` | 943 |
| `-6/-2` | 919 |
| `-4/-6` | 848 |
| `-6/-1` | 669 |
| `2/-27` | 663 |
| `2/-8` | 552 |
| `2/-17` | 359 |
| `2/-4` | 336 |
| `-1/-24` | 277 |
| `-3/-1` | 271 |
| `-1/-28` | 256 |
| `2/-16` | 255 |
| `2/-14` | 254 |
| `-1/-7` | 239 |
| `2/-23` | 215 |
| `-1/-10` | 182 |
| `-1/-11` | 182 |
| `2/-2` | 114 |
| `-1/-6` | 113 |
| `-4/-8` | 112 |
| `-6/-7` | 80 |
| `-1/-14` | 74 |
| `-6/-4` | 71 |
| `-4/-1` | 52 |
| `7/-81` | 50 |
| `2/-3` | 37 |
| `-1/-33` | 19 |
| `-1/-16` | 15 |
| `2/-36` | 14 |
| `35/-86` | 14 |
| `-1/-32` | 13 |
| `-2/-1` | 13 |
| `-2/-8` | 11 |
| `2/-13` | 11 |
| `2/-43` | 11 |
| `35/-83` | 11 |
| `-6/-9` | 10 |
| `2/-32` | 8 |
| `-1/-31` | 7 |
| `33/-42` | 7 |
| `-1/-25` | 6 |
| `-6/-5` | 6 |
| `-1/-12` | 5 |
| `-6/-3` | 5 |
| `2/-1` | 5 |
| `35/-81` | 5 |
| `35/-84` | 5 |
| `-1/-30` | 4 |
| `-1/-29` | 3 |
| `33/-36` | 3 |
| `-1/-1` | 2 |
| `-4/-7` | 2 |
| `2/-34` | 2 |
| `35/-85` | 2 |
| `-5/-15` | 1 |
| `35/-82` | 1 |

## Actions

| type/num | uses |
| --- | --- |
| `2/31` | 5699 |
| `2/17` | 1772 |
| `2/35` | 1294 |
| `2/49` | 1149 |
| `2/36` | 838 |
| `2/3` | 783 |
| `33/80` | 615 |
| `-1/6` | 580 |
| `2/23` | 570 |
| `-2/11` | 512 |
| `33/3` | 500 |
| `2/1` | 491 |
| `2/33` | 442 |
| `-1/7` | 421 |
| `-4/1` | 400 |
| `33/66` | 391 |
| `-1/0` | 364 |
| `2/65` | 326 |
| `2/2` | 320 |
| `2/24` | 303 |
| `2/27` | 281 |
| `2/32` | 274 |
| `-2/15` | 201 |
| `-3/2` | 199 |
| `-2/33` | 195 |
| `-2/17` | 178 |
| `2/26` | 162 |
| `-5/0` | 160 |
| `-1/27` | 157 |
| `7/80` | 145 |
| `2/64` | 140 |
| `-3/4` | 130 |
| `-2/12` | 84 |
| `2/85` | 81 |
| `34/87` | 72 |
| `-2/18` | 63 |
| `-6/0` | 45 |
| `33/1` | 42 |
| `34/80` | 41 |
| `2/19` | 40 |
| `2/40` | 40 |
| `34/86` | 40 |
| `2/58` | 39 |
| `-2/32` | 36 |
| `-3/8` | 35 |
| `2/61` | 35 |
| `-3/9` | 33 |
| `2/15` | 29 |
| `2/6` | 28 |
| `33/27` | 27 |
| `33/49` | 27 |
| `7/24` | 26 |
| `33/132` | 24 |
| `2/57` | 23 |
| `7/81` | 23 |
| `7/26` | 21 |
| `2/59` | 20 |
| `-4/0` | 19 |
| `33/26` | 19 |
| `2/60` | 18 |
| `32/95` | 17 |
| `2/88` | 16 |
| `7/27` | 16 |
| `36/98` | 15 |
| `2/14` | 14 |
| `2/86` | 12 |
| `33/130` | 12 |
| `33/131` | 12 |
| `-3/6` | 11 |
| `2/4` | 11 |
| `2/5` | 11 |
| `2/41` | 10 |
| `-1/14` | 9 |
| `-6/1` | 9 |
| `2/63` | 9 |
| `35/85` | 8 |
| `35/100` | 7 |
| `35/93` | 7 |
| `35/97` | 7 |
| `7/60` | 7 |
| `7/64` | 6 |
| `7/82` | 6 |
| `-1/31` | 5 |
| `2/16` | 5 |
| `35/80` | 5 |
| `-3/19` | 4 |
| `33/31` | 4 |
| `35/86` | 4 |
| `-2/1` | 3 |
| `-3/20` | 3 |
| `-3/23` | 3 |
| `-1/15` | 2 |
| `-2/19` | 2 |
| `-3/5` | 2 |
| `33/24` | 2 |
| `35/82` | 2 |
| `35/96` | 2 |
| `35/98` | 2 |
| `-2/21` | 1 |
| `-3/33` | 1 |
| `2/84` | 1 |
| `2/9` | 1 |
| `33/111` | 1 |
| `33/33` | 1 |
| `33/65` | 1 |
| `34/89` | 1 |
| `34/93` | 1 |
| `35/81` | 1 |
| `35/83` | 1 |
| `35/84` | 1 |
| `35/94` | 1 |

## Extensions in the game

| handle | file |
| --- | --- |
| 0 | `Layer.mfx` |
| 1 | `txtblt.mfx` |
| 2 | `kcini.mfx` |
| 3 | `Platform.mfx` |
| 4 | `kcwctrl.mfx` |
| 5 | `Box2DJoint.mfx` |
| 6 | `Box2DBase.mfx` |
| 7 | `Box2DRopeAndChain.mfx` |

## Frames

| # | handle | name | instances | groups |
| --- | --- | --- | --- | --- |
| 0 | 70 | Start | 2 | 33 |
| 1 | 2 | Error | 3 | 3 |
| 2 | 58 | Intro | 6 | 66 |
| 3 | 9 | Warning | 3 | 12 |
| 4 | 50 | Menu | 42 | 138 |
| 5 | 46 | Night Intro | 1 | 21 |
| 6 | 11 | New Game | 6 | 46 |
| 7 | 57 | Continue | 1 | 7 |
| 8 | 54 | Loading | 3 | 6 |
| 9 | 10 | Frame 2 | 57 | 944 |
| 10 | 5 | Game Over | 5 | 21 |
| 11 | 1 | 6AM | 2 | 25 |
| 12 | 0 | FC start | 5 | 5 |
| 13 | 3 | Fishing with Candy | 20 | 68 |
| 14 | 55 | CG start | 8 | 5 |
| 15 | 17 | Cindy's Garden | 34 | 179 |
| 16 | 4 | CA start | 68 | 5 |
| 17 | 24 | Candy's Adventure | 6406 | 393 |
| 18 | 8 | CAfound | 5 | 36 |
| 19 | 71 | BackToExtra | 0 | 3 |
| 20 | 61 | Theater Intro | 1 | 13 |
| 21 | 72 | Theater to Menu | 2 | 5 |
| 22 | 59 | Dreamscape 1 | 415 | 98 |
| 23 | 15 | Deepscape 1 | 1469 | 252 |
| 24 | 60 | Theater 1 | 2358 | 185 |
| 25 | 18 | Dreamscape 2 | 411 | 91 |
| 26 | 22 | Deepscape 2 | 1155 | 246 |
| 27 | 56 | Theater 2 | 2359 | 187 |
| 28 | 23 | Dreamscape 3 | 408 | 96 |
| 29 | 75 | Deepscape 3 | 990 | 259 |
| 30 | 73 | Theater 3 | 2358 | 187 |
| 31 | 74 | Dreamscape 4 | 409 | 96 |
| 32 | 76 | Deepscape 4 | 954 | 259 |
| 33 | 16 | Theater 4 | 2362 | 187 |
| 34 | 81 | Dreamscape 5 | 412 | 98 |
| 35 | 19 | Deepscape 5 | 1682 | 265 |
| 36 | 82 | Theater 5 | 2377 | 384 |
| 37 | 13 | Theater 5 bcusclickteam | 1 | 3 |
| 38 | 77 | Theater 5 Ending | 4 | 46 |
| 39 | 83 | Theater 6 | 2335 | 151 |
| 40 | 84 | Theater 6 Outside | 255 | 91 |
| 41 | 26 | Ending 1 | 3 | 10 |
| 42 | 85 | Ending 2 | 6 | 59 |
| 43 | 6 | Ending 3 | 3 | 12 |
| 44 | 44 | Ending Back | 2 | 5 |
| 45 | 12 | Begin Game | 5 | 68 |
| 46 | 14 | Future 1 | 579 | 29 |
| 47 | 78 | Future 2 | 348 | 39 |
| 48 | 80 | Future 3 | 790 | 92 |
| 49 | 7 | Future End | 4 | 10 |
| 50 | 79 | Secret | 1 | 10 |
| 51 | 25 | Secret Rat | 1 | 4 |
| 52 | 41 | Secret Cat | 1 | 4 |
| 53 | 42 | Secret Puppet | 1 | 4 |
| 54 | 86 | Wait | 0 | 4 |
| 55 | 34 | Extra | 59 | 260 |
| 56 | 51 | Extra back | 0 | 3 |
| 57 | 52 | Shadow Rat | 1 | 9 |
| 58 | 53 | B2 Extra Shadow | 1 | 5 |
| 59 | 43 | riddle | 16 | 167 |
| 60 | 45 | wrong | 2 | 7 |
| 61 | 20 | Project | 4 | 12 |
| 62 | 48 | m1 | 1228 | 88 |
| 63 | 21 | m2 | 27 | 45 |
| 64 | 38 | m3 | 639 | 118 |
| 65 | 30 | m4 | 48 | 43 |
| 66 | 62 | m5 | 25 | 38 |
| 67 | 64 | m back | 2 | 7 |
| 68 | 63 | Deepscape 6 | 0 | 0 |
| 69 | 65 | Boss | 0 | 0 |
| 70 | 66 | TESTING | 0 | 0 |
| 71 | 27 | Jumpscare Test | 0 | 0 |
| 72 | 29 | Jumpscare Test 2 | 0 | 0 |
| 73 | 36 | Memory Test | 0 | 0 |
| 74 | 67 | Temporary | 0 | 0 |
| 75 | 49 | OLD m1 | 0 | 0 |
| 76 | 68 | OLD m2 | 0 | 0 |
| 77 | 33 | OLD m3 | 0 | 0 |
| 78 | 28 | OLD m4 | 0 | 0 |
| 79 | 31 | OLD m5 | 0 | 0 |
| 80 | 32 | OLD m4 2 | 0 | 0 |
| 81 | 35 | Frame 35 | 0 | 0 |
| 82 | 69 | Frame Alignment | 0 | 0 |
| 83 | 37 | Trailer 2 Text | 0 | 0 |
| 84 | 39 | Trailer 2 Title | 0 | 0 |
| 85 | 40 | Voice Testing | 0 | 0 |
| 86 | 87 | Staring Contest | 0 | 0 |
| 87 | 47 | Key Encryption | 0 | 0 |
