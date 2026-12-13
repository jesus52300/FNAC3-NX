//! Packed binary form of [`crate::Game`], used by the Switch runtime.
//!
//! The container is: 8-byte magic, `u32` version, then a postcard stream.
//! postcard is `no_std + alloc` friendly and keeps the NRO's loader small.

#[cfg(feature = "pack")]
use alloc::vec::Vec;

#[cfg(feature = "pack")]
pub fn encode(game: &crate::Game) -> Vec<u8> {
    use alloc::vec::Vec;
    let mut out = Vec::new();
    out.extend_from_slice(crate::PACK_MAGIC);
    out.extend_from_slice(&crate::PACK_VERSION.to_le_bytes());
    let body = postcard::to_allocvec(game).expect("postcard encode");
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
