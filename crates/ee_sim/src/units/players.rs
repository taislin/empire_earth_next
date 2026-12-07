//! The players' diplomacy table (RUST_PLAN R5b.4 leaf 5; the combat lane's store fields (5)): each player object's id
//! and stances toward the 17 player ids (`EEPlayer::mEnemies`: non-zero, at war), readable by the player object (the
//! combat reads' player handle) without a call into C++.
//!
//! The C++ reports a player's whole table where it writes `mEnemies` (`EEPlayer::Reset`, the loads,
//! `SetDiplomaticStance`) and drops it with the player object (`~RTSPlayer`); the capture's USCK check compares the
//! world's players with it.
//!
//! Determinism: a `BTreeMap` by the object's address, read by key only; plain stores of the C++ values.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// The player ids (`gWorld.mPlayers`, `mEnemies`: 17 entries).
pub const EE_UNITS_PLAYER_COUNT: usize = 17;

/// One player object's table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerRecord {
    /// `mPlayerID`
    pub id: u32,
    /// `mEnemies` (the `unsigned long`s' low 32 bits: the stances are 0 and 1, the scenario's diplomacy values)
    pub enemies: [u32; EE_UNITS_PLAYER_COUNT],
}

/// The tables by player object.
#[derive(Default)]
pub struct Players {
    players: BTreeMap<u64, PlayerRecord>,
}

impl Players {
    pub const fn new() -> Self {
        Players { players: BTreeMap::new() }
    }

    /// A player's table as the C++ has it now (replacing any).
    pub fn set(&mut self, object: u64, record: PlayerRecord) {
        self.players.insert(object, record);
    }

    /// The player object goes. True when it had a table.
    pub fn drop_player(&mut self, object: u64) -> bool {
        self.players.remove(&object).is_some()
    }

    pub fn get(&self, object: u64) -> Option<&PlayerRecord> {
        self.players.get(&object)
    }

    /// `mEnemies[other]` of the player object (None: no table, or an id out of range).
    pub fn enemy(&self, object: u64, other: u32) -> Option<u32> {
        self.players.get(&object).and_then(|p| p.enemies.get(other as usize).copied())
    }

    /// TEST ONLY: the world's players (object, as the C++ has it) against the tables: the count that differ or
    /// have none.
    pub fn check(&self, objects: &[(u64, PlayerRecord)]) -> u32 {
        objects.iter().filter(|(o, r)| self.players.get(o) != Some(r)).count() as u32
    }

    pub fn len(&self) -> usize {
        self.players.len()
    }

    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }
}

/// The process's tables (written under the world's write lock, as the unit store).
pub static PLAYERS: Mutex<Players> = Mutex::new(Players::new());

/// Runs `f` over the process's tables (a poisoned lock is taken over: plain values only).
pub fn with_players<R>(f: impl FnOnce(&mut Players) -> R) -> R {
    let mut guard = PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// Stores a player's diplomacy table: its id and 17 enemy stances.
pub fn set_player_diplomacy(object: u64, id: u32, enemies: &[u32; EE_UNITS_PLAYER_COUNT]) {
    with_players(|p| p.set(object, PlayerRecord { id, enemies: *enemies }));
}

/// Removes a player's diplomacy table when the player is destroyed.
pub fn drop_player(object: u64) -> bool {
    with_players(|p| p.drop_player(object))
}

/// TEST ONLY: compares the world's players' tables (`objects`, `ids`, `enemies` of `17 * objects.len()` words)
/// against the stored tables and returns the count that differ.
pub fn check_players(objects: &[u64], ids: &[u32], enemies: &[u32]) -> u32 {
    if objects.is_empty() {
        return 0;
    }
    let list: Vec<(u64, PlayerRecord)> = (0..objects.len())
        .map(|i| {
            let mut r = PlayerRecord { id: ids[i], ..Default::default() };
            r.enemies.copy_from_slice(&enemies[i * EE_UNITS_PLAYER_COUNT..(i + 1) * EE_UNITS_PLAYER_COUNT]);
            (objects[i], r)
        })
        .collect();
    with_players(|p| p.check(&list))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: u32) -> PlayerRecord {
        let mut r = PlayerRecord { id, ..Default::default() };
        for (i, e) in r.enemies.iter_mut().enumerate() {
            *e = u32::from(i as u32 != id);
        }
        r
    }

    #[test]
    fn a_table_is_read_by_its_object() {
        let mut p = Players::new();
        p.set(0x100, rec(1));
        p.set(0x200, rec(2));
        assert_eq!(p.enemy(0x100, 1), Some(0));
        assert_eq!(p.enemy(0x100, 2), Some(1));
        assert_eq!(p.enemy(0x100, 17), None);
        assert_eq!(p.enemy(0x300, 1), None);
        // an alliance written over
        let mut allied = rec(1);
        allied.enemies[2] = 0;
        p.set(0x100, allied);
        assert_eq!(p.enemy(0x100, 2), Some(0));
        assert_eq!(p.check(&[(0x100, allied), (0x200, rec(2))]), 0);
        assert_eq!(p.check(&[(0x100, rec(1)), (0x400, rec(4))]), 2);
        assert!(p.drop_player(0x100));
        assert!(!p.drop_player(0x100));
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn diplomacy_helpers_round_trip() {
        let words: [u32; EE_UNITS_PLAYER_COUNT] = std::array::from_fn(|i| i as u32);
        set_player_diplomacy(0xfe00_0000, 5, &words);
        assert_eq!(with_players(|p| p.enemy(0xfe00_0000, 16)), Some(16));
        assert_eq!(check_players(&[0xfe00_0000], &[5], &words), 0);
        assert!(drop_player(0xfe00_0000));
    }
}
