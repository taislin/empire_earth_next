//! Right-drag map commands in the game view and editor.
pub(crate) mod gesture;

/// The drag that sets a facing, as a fraction of the window's width.
const DRAG_FRACTION: f32 = 0.02;

/// The unit categories that take a facing (naval, land, citizens, helicopters, submarines, priests, heroes,
/// transports, spaceships, naval buildings).
pub(super) const FACING_CATEGORIES: [i64; 18] =
    [4, 5, 6, 7, 0xa, 0xd, 0xe, 0x16, 8, 0xf, 0x17, 0x10, 0x11, 0x12, 0x21, 0x1f, 0x1a, 0x15];

#[cfg(test)]
pub use replay::*;

#[cfg(test)]
mod replay;
