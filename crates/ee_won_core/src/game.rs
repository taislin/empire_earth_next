//! Whether the WON objects run in the game: the game marks it once at start (`won_glue`'s registration, through
//! ee_won_gui's `compobj::register_game`); the drivers and tests never do, so their objects take the paths of the
//! hosts they were given.

use std::sync::atomic::{AtomicBool, Ordering};

static GAME: AtomicBool = AtomicBool::new(false);

/// Marks the game (its component host registered).
pub fn set_game() {
    GAME.store(true, Ordering::Release);
}

/// Whether the game is marked.
pub fn is_game() -> bool {
    GAME.load(Ordering::Acquire)
}
