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
#[derive(Debug, Default)]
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

    pub(super) fn hostile_to(&self, owner: u64, player: u64) -> bool {
        hostile_to(&self.players, owner, player)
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

/// Publish while the same player and its saved record are still owned by
/// the same World. No call into the selection or sight systems occurs here.
pub(super) fn set_stance(world: &mut crate::World, player: u64, target: usize, stance: u32) {
    let p = world.player_by_handle_mut(player).expect("player handle not in World");
    if let Some(slot) = p.saved.mEnemies.get_mut(target) {
        *slot = stance;
    }
    super::us_fill::publish_player(world, player);
}

pub(super) fn load_stances(world: &mut crate::World, player: u64, enemies: [u32; 17], send_chat: [bool; 17]) {
    if let Some(p) = world.player_by_handle_mut(player) {
        p.saved.mEnemies = enemies;
        p.saved.mSendChatMessage = send_chat;
    }
    super::us_fill::publish_player(world, player);
}

pub(super) fn reset_record(world: &mut crate::World, player: u64) {
    if let Some(p) = world.player_by_handle_mut(player) {
        let id = p.raw_id();
        super::player_tick::reset(&mut p.saved, id);
        super::player_objects::clear_statistics(p);
        p.statistics.mName.assign(&p.names.mName);
    }
    super::us_fill::publish_player(world, player);
    let classes = world.unit_classes().len();
    if let Some(p) = world.player_by_handle_mut(player) {
        p.objects.upgrades.resize(classes, 0);
    }
}

pub(super) fn hostile_to(records: &BTreeMap<u64, PlayerRecord>, owner: u64, player: u64) -> bool {
    let Some(me) = records.get(&player) else { return false };
    records.get(&owner).and_then(|p| p.enemies.get(me.id as usize)).is_some_and(|&value| value != 0)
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
    fn staged_players_publish_stances_without_touching_the_installed_player() {
        let mut w = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let mut p = Box::new(crate::world::Player::new());
        p.rts.mPlayerID = 1;
        w.set_player(slot, p);
        let live = w.player_handle(slot);
        let mut staged = Box::new(crate::world::Player::new());
        staged.rts.mPlayerID = 1;
        let staged = w.register_unplaced_player(staged);
        reset_record(&mut w, staged);
        assert_eq!(w.unit_players.enemy(staged, 1), Some(0));
        assert_eq!(w.unit_players.enemy(staged, 2), Some(1));
        load_stances(&mut w, staged, [9; 17], [false; 17]);
        set_stance(&mut w, staged, 2, 7);
        set_stance(&mut w, staged, 17, 99);
        assert_eq!(w.unit_players.enemy(staged, 2), Some(7));
        assert_eq!(w.unit_players.enemy(staged, 3), Some(9));
        assert_eq!(w.unit_players.get(staged).unwrap().enemies, w.player_by_handle(staged).unwrap().saved.mEnemies);
        assert!(!w.player_by_handle(staged).unwrap().saved.mSendChatMessage[2]);
        assert!(w.unit_players.get(live).is_none());
    }

    #[test]
    fn a_table_is_read_by_its_object() {
        let mut p = Players::new();
        p.set(0x100, rec(1));
        p.set(0x200, rec(2));
        assert!(p.hostile_to(0x100, 0x200));
        assert!(!p.hostile_to(0x100, 0x300));
        assert_eq!(p.enemy(0x100, 1), Some(0));
        assert_eq!(p.enemy(0x100, 2), Some(1));
        assert_eq!(p.enemy(0x100, 17), None);
        assert_eq!(p.enemy(0x300, 1), None);
        // an alliance written over
        let mut allied = rec(1);
        allied.enemies[2] = 0;
        p.set(0x100, allied);
        assert!(!p.hostile_to(0x100, 0x200));
        assert!(p.hostile_to(0x200, 0x100));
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
        let mut w = crate::World::new();
        let record = PlayerRecord { id: 5, enemies: words };
        w.unit_players.set(0xfe00_0000, record);
        assert_eq!(w.unit_players.enemy(0xfe00_0000, 16), Some(16));
        assert_eq!(w.unit_players.check(&[(0xfe00_0000, record)]), 0);
        assert_eq!(crate::units::us_fill::clear_player(&mut w, 0xfe00_0000), 0);
        assert!(w.unit_players.is_empty());
    }
}
