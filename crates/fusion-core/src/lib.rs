//! Shared data model for a decompiled Clickteam Fusion 2.5 game.
//!
//! The decompiler produces [`Game`]. The runtime consumes the same type from
//! a compact binary stream (see [`bin`]). Nothing here depends on the host
//! OS, so it builds for the Switch as well as the desktop.

#![no_std]

extern crate alloc;

pub mod animation;
pub mod bin;
pub mod collide;
pub mod draw;
pub mod event;
pub mod ini;
pub mod model;
pub mod movement;
pub mod sound;
pub mod value;
pub mod vm;

pub use model::*;

/// Magic for the packed runtime stream. Bump when the layout changes.
pub const PACK_MAGIC: &[u8; 8] = b"FNACIR01";

/// Version of the IR layout written by the decompiler.
pub const PACK_VERSION: u32 = 16;
