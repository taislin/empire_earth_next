//! AI-to-AI diplomacy offers (`dll/ai/diplo.c`'s one-process "the other AI decides at once" paths, split into the
//! per-AI scripts the port runs): one AI queues an offer for another (`ai.offer`), the recipient takes them on its
//! next diplomacy step (`ai.offers`) and answers by the rules. Acceptance is its stance turning allied, which the
//! offerer sees through `ai.players()['hostile']`, so only the offers themselves need a shared channel.
//!
//! The queue is per game: [`new_game`] clears it at `EECPNewGame`, and a take drops entries older than ten minutes
//! (a left-over cannot answer for a later game). Every AI runs in the same process, so a `Mutex` is the channel.

use std::sync::Mutex;

/// `g_offer_kind`: an alliance against a common enemy.
pub const OFFER_ALLY: u8 = 0;
/// `g_offer_kind`: a capitulation (peace and a tribute).
pub const OFFER_CAPITULATE: u8 = 1;

/// One queued offer ([`OFFER_ALLY`] or [`OFFER_CAPITULATE`]) from `from` to `to`; `vs` is the common enemy of an
/// alliance, `tribute` the capitulation's total (resources).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub from: u8,
    pub to: u8,
    pub kind: u8,
    pub vs: u8,
    pub tribute: i64,
    /// the game time it was queued at (dropped when a take is ten minutes or more later)
    pub at: i32,
}

/// A left-over offer from a game that was in the queue too long is no answer for this one.
pub const STALE_MS: i64 = 600_000;

static OFFERS: Mutex<Vec<Offer>> = Mutex::new(Vec::new());

/// `EECPNewGame`: a new game starts with no offers (the same process may play another).
pub fn new_game() {
    OFFERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Queue `offer` for its target (the oldest are dropped past 256: no game makes that many).
pub fn push(offer: Offer) {
    let mut all = OFFERS.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() >= 256 {
        all.remove(0);
    }
    all.push(offer);
}

/// The offers addressed to `to`, in the order they were made; a stale one (or one from the future, another game's)
/// is dropped, as are the other players'.
pub fn take(to: u8, now: i32) -> Vec<Offer> {
    let mut all = OFFERS.lock().unwrap_or_else(|e| e.into_inner());
    let mut mine = Vec::new();
    all.retain(|o| {
        let fresh = o.at <= now && i64::from(now) - i64::from(o.at) < STALE_MS;
        if fresh && o.to == to && o.from != 0 && o.from != to {
            mine.push(*o);
            false
        } else {
            fresh // (an offer for anyone else stays while fresh; a stale or future one is dropped)
        }
    });
    mine
}

#[cfg(test)]
mod tests {
    use super::*;

    // The queue is a process-wide static: the tests take a lock and clear it first.
    static TEST: Mutex<()> = Mutex::new(());

    fn one(from: u8, to: u8, kind: u8, at: i32) -> Offer {
        Offer { from, to, kind, vs: 3, tribute: 40, at }
    }

    #[test]
    fn take_returns_only_its_target_in_order() {
        let _g = TEST.lock().unwrap_or_else(|e| e.into_inner());
        new_game();
        push(one(2, 3, OFFER_ALLY, 1000));
        push(one(2, 4, OFFER_ALLY, 1000));
        push(one(4, 3, OFFER_CAPITULATE, 2000));
        assert_eq!(take(3, 3000), vec![one(2, 3, OFFER_ALLY, 1000), one(4, 3, OFFER_CAPITULATE, 2000)]);
        assert!(take(3, 3000).is_empty(), "a taken offer is not answered twice");
        assert_eq!(take(4, 3000), vec![one(2, 4, OFFER_ALLY, 1000)]);
    }

    #[test]
    fn stale_and_future_offers_are_dropped() {
        let _g = TEST.lock().unwrap_or_else(|e| e.into_inner());
        new_game();
        push(one(2, 3, OFFER_ALLY, 1000));
        assert!(take(3, 1000 + STALE_MS as i32 + 1).is_empty(), "past ten minutes: no answer");
        push(one(2, 3, OFFER_ALLY, 5000));
        assert!(take(3, 1000).is_empty(), "queued in a later game: no answer");
    }

    #[test]
    fn new_game_clears() {
        let _g = TEST.lock().unwrap_or_else(|e| e.into_inner());
        push(one(2, 3, OFFER_ALLY, 1000));
        new_game();
        assert!(take(3, 1000).is_empty());
    }
}
