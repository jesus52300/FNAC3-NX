use alloc::string::String;
use alloc::vec::Vec;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Everything the decompiler found in one game executable.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Game {
    pub meta: Meta,
    pub global_values: Vec<GlobalValue>,
    pub global_strings: Vec<String>,
    pub extensions: Vec<Extension>,
    pub objects: Vec<ObjectDef>,
    pub frames: Vec<Frame>,
    pub images: Vec<ImageRef>,
    pub sounds: Vec<SoundRef>,
    /// Pixel shader bank (top-level chunk 8771). An object's `effect_id` is an
    /// index into this list.
    pub shaders: Vec<ShaderDef>,
}

/// One pixel shader from the project's shader bank.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ShaderDef {
    /// File name, for example `SimpleMask.fx`.
    pub name: String,
    pub params: Vec<ShaderParam>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ShaderParam {
    pub name: String,
    /// Fusion parameter type: 0 int, 1 float, 2 colour (4 bytes), 3 image
    /// handle (or texture index). The parameter value is always 4 bytes.
    pub kind: u8,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Meta {
    pub name: String,
    pub author: String,
    pub copyright: String,
    pub editor_filename: String,
    pub target_filename: String,
    /// Fusion product build (287 for FNAC 3 v1.0.3).
    pub build: i32,
    pub runtime_version: u16,
    pub window_width: i32,
    pub window_height: i32,
    pub frame_rate: i32,
    pub graphics_mode: i16,
    /// Application "new flags" word. Bit 0: samples keep playing when the
    /// frame changes.
    pub new_flags: u16,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct GlobalValue {
    pub value: GlobalValueKind,
    /// 0 = integer, 2 = float (Fusion stores this byte next to the value).
    pub kind: u8,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum GlobalValueKind {
    Int(i32),
    Float(f32),
}

impl Default for GlobalValueKind {
    fn default() -> Self {
        GlobalValueKind::Int(0)
    }
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Extension {
    pub handle: i16,
    pub name: String,
    pub sub_type: String,
    pub magic: i32,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ObjectDef {
    /// Runtime object handle (also called object info number).
    pub handle: u16,
    /// Fusion object type: 2 active, 1 backdrop, 7 counter, 32+ extension.
    pub object_type: i16,
    pub flags: i16,
    /// Object common flags word. `0x0800`: the object does not follow the
    /// scrolling, `0x2000`: it is not destroyed when it is far outside.
    pub object_flags: u16,
    /// Object common "new flags" word. Bit 2 (`0x0004`) is "collide as a
    /// box", bit 3 (`0x0008`) is VisibleAtStart.
    pub oc_flags2: u16,
    /// Pixel-accurate collisions ("Use fine detection"): the box bit of the
    /// new-flags word is clear.
    pub fine_collisions: bool,
    /// Object common "DoNotCreateAtStart" flag. Fusion stores this as the
    /// extra word after the object flags: the Russian-language value 6 in
    /// CTFAK/Anaconda is the encoded true state.
    pub do_not_create_at_start: bool,
    /// Ink effect from the object bank header (0 none, 1 semi-transparent,
    /// 2.. = add/subtract/etc).
    pub ink_effect: u8,
    /// Blend coefficient 0-255 used by the semi-transparent ink.
    pub ink_blend: u8,
    /// HWA RGB coefficient. Every sprite's colour is multiplied by it.
    pub ink_rgb: [u8; 3],
    /// Object shader index from chunk 17480 (0-based into the shader bank).
    pub effect_id: u32,
    /// Raw 4-byte shader parameter values from chunk 17480, in parameter
    /// order. Float parameters hold their IEEE bits; colour parameters hold
    /// R,G,B,A bytes; image parameters hold an image handle.
    pub effect_params: Vec<u32>,
    pub name: String,
    pub identifier: [u8; 4],
    pub animations: Vec<Animation>,
    pub values: Vec<i32>,
    pub strings: Vec<String>,
    pub movements: Vec<Movement>,
    pub counter: Option<CounterDef>,
    pub text_blitter: Option<TextBlitterDef>,
    pub platform: Option<PlatformDef>,
    pub backdrop: Option<BackdropDef>,
    /// Fusion qualifier ids from the object common header (0xFFFF entries
    /// are empty slots). Events refer to a qualifier with bit 15 set.
    pub qualifiers: Vec<u16>,
    /// Raw ObjectCommon payload. Kept so later passes can read fields this
    /// version does not model yet, without needing the EXE again.
    pub raw_common: Vec<u8>,
    /// Raw object-effect payload (chunk 17480).
    pub raw_effects: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Animation {
    /// Index in the object's animation list (Fusion: "animation").
    pub index: u16,
    /// 32 directions; most objects only use a few.
    pub directions: Vec<Direction>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Direction {
    pub min_speed: i8,
    pub max_speed: i8,
    pub repeat: i16,
    pub back_to: i16,
    /// Image handles, 1-based in the EXE, stored 0-based after reading.
    pub frames: Vec<u16>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Movement {
    /// Movement type id (1 mouse, 2 race, 3 eight directions, 4 ball, 5 path,
    /// 9 platform, 14 extension).
    pub kind: u16,
    pub player: u16,
    pub moving_at_start: u8,
    pub direction_at_start: i32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct CounterDef {
    pub initial: i32,
    pub minimum: i32,
    pub maximum: i32,
    /// Display width and height in pixels.
    pub width: i32,
    pub height: i32,
    /// 0 hidden, 1 numbers, 2 vertical bar, 3 horizontal bar, 4 animation, 5 text.
    pub display_type: i16,
    /// Low nibble: integer digits. Bit 8: inverse. Bit 11: pad with zeros.
    pub flags: i16,
    pub font: i16,
    /// Image handles for `0..9 - + . e` when display_type is numbers.
    pub images: Vec<i16>,
    /// Fill colour of a bar.
    pub color: [u8; 3],
}

/// Clickteam `txtblt.mfx` object data. The text is drawn from one sprite-sheet
/// image: each glyph is `char_width` by `char_height` pixels.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TextBlitterDef {
    pub width: i32,
    pub height: i32,
    pub text: String,
    pub char_width: i32,
    pub char_height: i32,
    pub x_spacing: i32,
    pub y_spacing: i32,
    pub char_offset: i32,
    /// Image handle of the glyph sheet.
    pub image: u16,
    pub image_width: i32,
    pub image_height: i32,
    pub image_offset_x: i32,
    pub image_offset_y: i32,
    /// Bit 5 word wrap, bit 6 multiline, bit 8 variable width.
    pub flags: i32,
    /// Characters in glyph-sheet order.
    pub charmap: String,
    /// Left, top, right and bottom margins.
    pub margins: [i32; 4],
    /// 0 left, 1 centre, 2 right.
    pub horizontal_align: i32,
    /// 0 top, 1 centre, 2 bottom.
    pub vertical_align: i32,
    /// 0 none, 2 sine wave.
    pub animation: u8,
    pub animation_speed: i32,
    /// Sine wave: 1 = wave length divisor, 2 = height in pixels.
    pub animation_params: Vec<i32>,
}

/// Clickteam Platform Movement object data. Speeds are in hundredths of a
/// pixel per loop.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct PlatformDef {
    pub max_x: i32,
    pub max_y: i32,
    pub x_accel: i32,
    pub x_decel: i32,
    pub gravity: i32,
    pub jump_strength: i32,
    pub jump_hold: i32,
    pub step_up: i32,
    pub slope_correction: i32,
    /// Stop at platforms from below too.
    pub through_collision_top: bool,
    /// Jump through platforms.
    pub jump_through: bool,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct BackdropDef {
    pub width: i32,
    pub height: i32,
    pub image: i16,
    pub obstacle: i16,
    pub collision: i16,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Frame {
    pub handle: u16,
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub background: u32,
    /// Frame header flags.
    pub flags: u32,
    /// Fade-in transition (chunk 13115).
    pub fade_in: Option<Transition>,
    /// Fusion virtual size rectangle (frame chunk 13122). It sets the scroll
    /// area for CenterDisplayX/Y.
    #[cfg_attr(feature = "serde", serde(default))]
    pub virtual_left: i32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub virtual_top: i32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub virtual_right: i32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub virtual_bottom: i32,
    /// Frame effect (chunk 13129). `None` means no frame shader.
    #[cfg_attr(feature = "serde", serde(default))]
    pub frame_effect: Option<FrameEffect>,
    pub layers: Vec<Layer>,
    pub instances: Vec<Instance>,
    pub events: Vec<EventGroup>,
    /// Event groups of this frame, in editor order, with their start state.
    pub groups: Vec<GroupDef>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct FrameEffect {
    /// Index into `Game::shaders`.
    pub shader: u16,
    /// Raw 4-byte parameter values in shader order.
    pub params: Vec<u32>,
}

/// A transition between frames.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Transition {
    /// Transition file, for example `cctrans.mfx`.
    pub module: String,
    /// Four-letter id of the effect inside that file.
    pub effect: String,
    pub duration_ms: i32,
    /// Bit 0: fade to or from `color` instead of the other picture.
    pub flags: u32,
    /// R, G, B, 0.
    pub color: [u8; 4],
    pub params: Vec<u8>,
}

/// One event group of a frame. Fusion stores groups as event markers
/// (`-1/-10` start, `-1/-11` end); the decompiler turns them into this list
/// and tags every event with its group path.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct GroupDef {
    pub id: u16,
    /// Group header flags. Bit 0 = deactivated at start of frame.
    pub flags: u16,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Layer {
    pub name: String,
    pub flags: u32,
    pub x_coeff: f32,
    pub y_coeff: f32,
    /// Number of backdrop objects on this layer (Fusion layer record).
    pub backgrounds: i32,
    /// Index of the first backdrop object on this layer.
    pub background_index: i32,
    /// Ink effect of the whole layer, numbered like `ObjectInfo::ink_effect`.
    pub ink_effect: u32,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Instance {
    pub handle: u16,
    pub object_info: u16,
    pub x: i32,
    pub y: i32,
    pub layer: i16,
    pub parent_type: i16,
    pub parent_handle: i16,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct EventGroup {
    pub flags: u16,
    /// Editor line number, useful for readable reports.
    pub line: i16,
    /// Group ids that contain this event, outermost first. Empty for an event
    /// outside every group.
    pub group_path: Vec<u16>,
    /// Fusion event flags (`0x2000` = inside a group, `0x4000` = inactive).
    pub conditions: Vec<Condition>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Condition {
    pub object_type: i16,
    pub num: i16,
    pub object_info: u16,
    pub object_info_list: i16,
    pub flags: u8,
    pub other_flags: u8,
    pub def_type: u8,
    pub identifier: i16,
    pub params: Vec<Param>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Action {
    pub object_type: i16,
    pub num: i16,
    pub object_info: u16,
    pub object_info_list: i16,
    pub flags: u8,
    pub other_flags: u8,
    pub def_type: u8,
    pub params: Vec<Param>,
}

/// One condition/action parameter. The payload is kept lossless; `ints` and
/// `text` are convenience views filled for the codes we understand.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Param {
    pub code: i16,
    pub raw: Vec<u8>,
    pub ints: Vec<i32>,
    pub text: Option<String>,
    pub expr: Option<ExprParam>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ExprParam {
    pub comparison: i16,
    pub items: Vec<Expr>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Expr {
    /// -1 = system, -7 = player, >= 0 = an object info/type.
    pub object_type: i16,
    /// Object handle the expression applies to (the second word of the item
    /// body). It can differ from `object_type`, which is the object class.
    pub handle: Option<i16>,
    pub num: i16,
    /// Parsed constant for the common system expressions.
    pub int: Option<i32>,
    /// Index for expressions that take one: alterable value/string of an
    /// object, global value/string. Taken from the item payload.
    pub index: Option<i16>,
    pub float: Option<f64>,
    pub text: Option<String>,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ImageRef {
    pub handle: u32,
    pub width: i16,
    pub height: i16,
    pub hot_x: i16,
    pub hot_y: i16,
    pub action_x: i16,
    pub action_y: i16,
    /// File name in the asset folder, e.g. `images/0001.png`.
    pub file: String,
    /// Pixel opacity mask for fine collision: one bit per pixel, row-major,
    /// `(width + 7) / 8` bytes per row, 1 = opaque. Empty when the image is
    /// not used in a pixel-accurate collision.
    #[cfg_attr(feature = "serde", serde(default))]
    pub mask: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct SoundRef {
    pub handle: u32,
    pub name: String,
    pub format: String,
    pub file: String,
    /// Length of the sample in milliseconds, read from the Ogg Vorbis granule
    /// positions. The event engine uses it to know when a sample stops; the
    /// audio bytes live in `sounds.fnac`, not in the packed IR.
    #[cfg_attr(feature = "serde", serde(default))]
    pub duration_ms: f64,
    /// Sample rate in Hz.
    pub rate: u32,
}
