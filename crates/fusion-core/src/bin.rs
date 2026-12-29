//! Packed binary form of [`crate::Game`], used by the Switch runtime.
//!
//! The container is: 8-byte magic, `u32` version, then a postcard stream.
//! postcard is `no_std + alloc` friendly and keeps the NRO's loader small.

#[cfg(feature = "pack")]
use alloc::vec::Vec;

/// Pack a game for the runtime. The undecoded copies of the original data
/// (`raw` fields) stay in `game.json` only: the runtime never reads them and
/// they are a third of the file.
#[cfg(feature = "pack")]
pub fn encode(game: &crate::Game) -> Vec<u8> {
    let mut game = game.clone();
    for object in &mut game.objects {
        object.raw_common = Vec::new();
        object.raw_effects = Vec::new();
    }
    for event in game.frames.iter_mut().flat_map(|f| &mut f.events) {
        let conditions = event.conditions.iter_mut().flat_map(|c| &mut c.params);
        let actions = event.actions.iter_mut().flat_map(|a| &mut a.params);
        for param in conditions.chain(actions) {
            param.raw = Vec::new();
            for item in param.expr.iter_mut().flat_map(|e| &mut e.items) {
                item.raw = Vec::new();
            }
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(crate::PACK_MAGIC);
    out.extend_from_slice(&crate::PACK_VERSION.to_le_bytes());
    let body = postcard::to_allocvec(&game).expect("postcard encode");
    out.extend_from_slice(&body);
    out
}

#[cfg(feature = "pack")]
pub fn decode(data: &[u8]) -> Result<crate::Game, alloc::string::String> {
    if data.len() < 12 {
        return Err(alloc::string::String::from("packed data is shorter than its header"));
    }
    if &data[0..8] != crate::PACK_MAGIC {
        return Err(alloc::string::String::from("packed data has the wrong magic"));
    }
    let version = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    if version != crate::PACK_VERSION {
        return Err(alloc::string::String::from("packed data has an unsupported version"));
    }
    postcard::from_bytes(&data[12..])
        .map_err(|e| alloc::format!("packed IR: {}", e))
}
