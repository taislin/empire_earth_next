//! Player colours shared with the active game.

use std::sync::atomic::{AtomicU32, Ordering};

/// The original `gEELobbyColors` (0x00rrggbb), replaced by the game's player colours at the lobby's set-up.
static PALETTE: [AtomicU32; 16] = {
    const fn c(v: u32) -> AtomicU32 {
        AtomicU32::new(v)
    }
    [
        c(0x0000ff),
        c(0xff0000),
        c(0xffff00),
        c(0xff00ff),
        c(0xff8800),
        c(0x008800),
        c(0x00ffff),
        c(0x880000),
        c(0x888888),
        c(0x000088),
        c(0xbbbbbb),
        c(0xdddddd),
        c(0xffff88),
        c(0x88ff88),
        c(0x8800ff),
        c(0xff8888),
    ]
};

/// Colour `i` of the palette (0..15).
pub fn palette(i: usize) -> u32 {
    PALETTE[i & 15].load(Ordering::Relaxed)
}

/// Sets the palette's first `n` colours (the lobby's set-up, `EELobbyGetPlayerColors(gEELobbyColors, 16)`).
pub(crate) fn set_palette(colors: &[u32]) {
    for (slot, &c) in PALETTE.iter().zip(colors) {
        slot.store(c, Ordering::Relaxed);
    }
}
