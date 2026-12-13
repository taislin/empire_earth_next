//! The AI's surrender (`dll/ai/diplo.c`'s `g_resign_queue`): a computer player's script queues its resign
//! (`ai.resign`), and the game carries it out at the next safe point between simulation steps, as upstream does
//! (`player_resign` pulls the player's units from under its caller, so it cannot run inside the AI's own step).
//!
//! Every AI runs in the same process, as the offers' queue does (offer.rs): one queue, cleared at a new game.

use std::sync::Mutex;

/// The queued players' computer player handles (the `CpHandle` pointer), in the order they resigned.
static QUEUED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// `EECPNewGame`: a new game starts with no queued resigns.
pub fn new_game() {
    QUEUED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// `surrender_now`: queue `me` to resign at the next safe point (once).
pub fn push(me: u64) {
    if me == 0 {
        return;
    }
    let mut all = QUEUED.lock().unwrap_or_else(|e| e.into_inner());
    if !all.contains(&me) {
        all.push(me);
    }
}

/// `diplo_safe_point`: the queued players, taken.
pub fn take() -> Vec<u64> {
    std::mem::take(&mut *QUEUED.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_is_queued_once_and_taken() {
        new_game();
        push(0x1000);
        push(0x2000);
        push(0x1000);
        assert_eq!(take(), vec![0x1000, 0x2000]);
        assert!(take().is_empty());
    }
}
