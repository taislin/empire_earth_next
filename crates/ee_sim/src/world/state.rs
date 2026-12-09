//! The simulation's owned world state (`ee_sim::World`; Phase 3 object model).
//!
//! `World` is owned by `ee_game` (`ee_game::sim_world`) and passed `&mut World` into the simulation tick and command
//! entry points (and `&World` to read-only observers such as render, HUD and editor).
//!
//! In WP0 (Foundation), `World` is a skeleton that holds no live family storage yet; each Wave 2/3 package populates
//! its dedicated section below:
//! - **WP-A (Unit classes & stats):** `Vec<UnitClass>` indexed by [`ClassId`](crate::ids::ClassId).
//! - **WP-B (Players & computer players):** `[Option<Player>; PlayerId::MAX_SLOTS]` indexed by
//!   [`PlayerId`](crate::ids::PlayerId).
//! - **WP-C (Map, tiles & areas):** map grid indexed by [`TilePos`](crate::ids::TilePos), `Arena<AreaId, Area>`.
//! - **WP-D (Goals & groups):** `Arena<GoalId, Goal>`, `Arena<GroupId, Group>`.
//! - **WP-E (Units & effects):** `Arena<UnitId, Unit>`, `BTreeMap<SavedUnitId, UnitId>`, `Arena<EffectId, Effect>`.

use crate::astar::objects::{Area, AreaTable};
use crate::geom::collision::CollisionStore;
use crate::ids::{AreaId, ClassId, GoalId, GroupId, PlayerId, SavedUnitId, UnitId};
use crate::units::patrol_group::PatrolGroups;
use crate::world::goal::Goals;
use crate::world::group::Groups;
use crate::world::map::Map;
use crate::world::player::{ComputerPlayer, Player};
use crate::world::unit::{UnitLife, Units};
use crate::world::unit_class::{UnitClass, UnitClassTable};
/// The simulation world owned by `ee_game` and passed `&mut World` into simulation entry points.
#[derive(Debug)]
pub struct World {
    // ---- WP-A: Unit classes and stats (ClassId -> UnitClass) ----
    unit_classes: UnitClassTable,

    // ---- WP-B: Players and computer players (PlayerId -> Option<Player>) ----
    players: [Option<Box<Player>>; PlayerId::MAX_SLOTS],
    /// Non-owning addresses of players staged in `EEGameState` during map generation or save loading,
    /// before `set_player` transfers ownership into `players`.
    staging_players: [usize; PlayerId::MAX_SLOTS],
    /// Computer-player experiment timers and resource-claim state (moved from `cp::timers::STATE`).
    pub cp_timers: crate::cp::timers::State,

    // ---- WP-C: Map, tiles and areas (TilePos -> Tile, Arena<AreaId, _>) ----
    /// Every live map, in install order (the game's `EEMap*`s: a world's and a game state's can live at once, e.g.
    /// the scenario editor's and its Test game's); the last is the active one.
    #[allow(clippy::vec_box)] // a map's address is its handle: it must not move when the list grows
    maps: Vec<Box<Map>>,
    areas: AreaTable,

    // ---- WP-D: Goals and groups (Arena<GoalId, _>, Arena<GroupId, _>, Arena<PatrolGroupId, _>) ----
    goals: Goals,
    groups: Groups,
    patrol_groups: PatrolGroups,

    // ---- WP-E: Units and effects (Arena<UnitId, _>, BTreeMap<SavedUnitId, UnitId>, Arena<EffectId, _>) ----
    units: Units,
    /// Sim-owned collision geometry registry indexed by generational [`crate::geom::collision::CollisionModelId`].
    collision: CollisionStore,

    // ---- the tech trees' nodes, epochs and node data (Arena<TechNodeId, _>, Arena<TechDataId, _>) ----
    /// Outlives a game ([`World::clear`] keeps it): the database's tree is loaded once.
    tech: crate::tech::store::TechStore,
    /// Number of simulation ticks processed through this `World` (WP0 placeholder state).
    tick_count: u64,
}

impl Default for World {
    fn default() -> Self {
        Self {
            unit_classes: UnitClassTable::default(),
            players: std::array::from_fn(|_| None),
            staging_players: [0; PlayerId::MAX_SLOTS],
            cp_timers: crate::cp::timers::State::new(),
            maps: Vec::new(),
            areas: AreaTable::default(),
            goals: Goals::new(),
            groups: Groups::new(),
            patrol_groups: PatrolGroups::new(),
            units: Units::new(),
            collision: CollisionStore::new(),
            tech: crate::tech::store::TechStore::default(),
            tick_count: 0,
        }
    }
}

const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<World>();
};

impl World {
    /// Creates a fresh empty simulation world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets all world state between games.
    pub fn clear(&mut self) {
        for slot in &mut self.players {
            *slot = None;
        }
        self.staging_players = [0; PlayerId::MAX_SLOTS];
        self.cp_timers = crate::cp::timers::State::new();
        self.goals.clear();
        self.groups.clear();
        self.patrol_groups.clear();
        let _ = self.units.drain_all();
        // Persistent `EeGeModel`s outlive a single game; `CollisionStore` entries are freed individually
        // via `CollisionStore::remove` in `EeGeModel::destroy` rather than cleared here.
        self.tick_count = 0;
    }

    /// The tech trees' nodes, epochs and node data.
    pub fn tech(&self) -> &crate::tech::store::TechStore {
        &self.tech
    }

    /// The tech trees' nodes, epochs and node data, mutably.
    pub fn tech_mut(&mut self) -> &mut crate::tech::store::TechStore {
        &mut self.tech
    }

    /// Shared access to the world-owned [`CollisionStore`].
    pub fn collision(&self) -> &CollisionStore {
        &self.collision
    }

    /// Mutable access to the world-owned [`CollisionStore`].
    pub fn collision_mut(&mut self) -> &mut CollisionStore {
        &mut self.collision
    }

    // ---- WP-B: Players and computer players ----

    /// Returns a shared reference to the player in slot `id`, if present.
    pub fn player(&self, id: PlayerId) -> Option<&Player> {
        self.players[id.index()].as_deref()
    }

    /// Returns a mutable reference to the player in slot `id`, if present.
    pub fn player_mut(&mut self, id: PlayerId) -> Option<&mut Player> {
        self.players[id.index()].as_deref_mut()
    }

    /// Returns a shared reference to the computer-player state for slot `id`, if present.
    pub fn computer_player(&self, id: PlayerId) -> Option<&ComputerPlayer> {
        self.player(id)?.computer()
    }

    /// Returns a mutable reference to the computer-player state for slot `id`, if present.
    pub fn computer_player_mut(&mut self, id: PlayerId) -> Option<&mut ComputerPlayer> {
        self.player_mut(id)?.computer_mut()
    }

    /// Installs an owned [`Player`] into slot `id`, returning any previously stored player in that slot.
    pub fn set_player(&mut self, id: PlayerId, player: Box<Player>) -> Option<Box<Player>> {
        self.staging_players[id.index()] = 0;
        self.players[id.index()].replace(player)
    }

    /// Records the transitional address of a player staged in `EEGameState` before ownership moves to [`World`].
    pub fn stage_player(&mut self, id: PlayerId, addr: usize) {
        if self.players[id.index()].is_none() {
            self.staging_players[id.index()] = addr;
        }
    }

    /// Returns the transitional `u64` handle for player slot `id` (`0` if neither owned nor staged).
    pub fn player_handle(&self, id: PlayerId) -> u64 {
        let idx = id.index();
        self.players[idx].as_deref().map_or(self.staging_players[idx] as u64, Player::as_handle)
    }

    /// Removes and returns the [`Player`] in slot `id`, if present.
    pub fn take_player(&mut self, id: PlayerId) -> Option<Box<Player>> {
        self.staging_players[id.index()] = 0;
        self.players[id.index()].take()
    }

    /// Removes and returns the [`Player`] whose heap address matches `addr`, if stored in this `World`.
    pub fn take_player_by_addr(&mut self, addr: usize) -> Option<Box<Player>> {
        for (i, slot) in self.players.iter_mut().enumerate() {
            if slot.as_deref().is_some_and(|p| (std::ptr::from_ref(p) as usize) == addr) {
                self.staging_players[i] = 0;
                return slot.take();
            }
        }
        None
    }

    /// Returns the [`PlayerId`] of the stored or staged player whose heap address matches `addr`, if any.
    pub fn player_id_of_addr(&self, addr: usize) -> Option<PlayerId> {
        for (i, slot) in self.players.iter().enumerate() {
            if slot.as_deref().is_some_and(|p| (std::ptr::from_ref(p) as usize) == addr) {
                return PlayerId::from_index(i);
            }
        }
        if addr != 0 {
            for (i, &staged) in self.staging_players.iter().enumerate() {
                if staged == addr {
                    return PlayerId::from_index(i);
                }
            }
        }
        None
    }

    /// Iterates over all occupied `(PlayerId, &Player)` slots in slot order (`0..17`).
    pub fn players(&self) -> impl Iterator<Item = (PlayerId, &Player)> {
        self.players.iter().enumerate().filter_map(|(i, slot)| Some((PlayerId::from_index(i)?, slot.as_deref()?)))
    }

    /// Iterates mutably over all occupied `(PlayerId, &mut Player)` slots in slot order (`0..17`).
    pub fn players_mut(&mut self) -> impl Iterator<Item = (PlayerId, &mut Player)> {
        self.players
            .iter_mut()
            .enumerate()
            .filter_map(|(i, slot)| Some((PlayerId::from_index(i)?, slot.as_deref_mut()?)))
    }

    /// Returns the number of simulation ticks processed on this `World`.
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Advances the world's tick counter (called by the simulation tick entry point).
    pub fn note_tick(&mut self) {
        self.tick_count = self.tick_count.wrapping_add(1);
    }

    // ---- WP-A: Unit classes ----

    /// Shared access to the owned unit-class table.
    pub fn unit_classes(&self) -> &UnitClassTable {
        &self.unit_classes
    }

    /// Mutable access to the owned unit-class table.
    pub fn unit_classes_mut(&mut self) -> &mut UnitClassTable {
        &mut self.unit_classes
    }

    /// Looks up a unit class by [`ClassId`].
    pub fn class(&self, id: ClassId) -> Option<&UnitClass> {
        self.unit_classes.get(id)
    }

    /// Mutably looks up a unit class by [`ClassId`].
    pub fn class_mut(&mut self, id: ClassId) -> Option<&mut UnitClass> {
        self.unit_classes.get_mut(id)
    }

    /// Number of slots in the unit-class table (`EEUnitClassCount()`).
    pub fn class_count(&self) -> usize {
        self.unit_classes.len()
    }

    /// Iterates over every occupied `(ClassId, &UnitClass)` slot in index order.
    pub fn classes(&self) -> impl Iterator<Item = (ClassId, &UnitClass)> {
        self.unit_classes.iter()
    }

    /// Releases every unit class and clears the unit-class table (process shutdown).
    pub fn clear_unit_classes(&mut self) {
        self.unit_classes.clear();
    }

    // ---- WP-C: Map and tiles ----

    /// Shared access to the active map (the last installed), if one exists.
    pub fn map(&self) -> Option<&Map> {
        self.maps.last().map(|m| &**m)
    }

    /// Mutable access to the active map, if one exists.
    pub fn map_mut(&mut self) -> Option<&mut Map> {
        self.maps.last_mut().map(|m| &mut **m)
    }

    /// Installs an owned [`Map`] in this world, returning its stable transitional handle. The maps installed before
    /// it stay alive (their owners still hold their handles) until each is removed.
    pub fn install_map(&mut self, map: Box<Map>) -> u64 {
        let handle = map.as_handle();
        self.maps.push(map);
        handle
    }

    /// Removes and returns the map whose handle is `handle`, if it is one of this world's.
    pub fn remove_map(&mut self, handle: u64) -> Option<Box<Map>> {
        let index = self.maps.iter().position(|m| m.as_handle() == handle)?;
        Some(self.maps.remove(index))
    }

    /// Removes and returns the active [`Map`], if any.
    pub fn take_map(&mut self) -> Option<Box<Map>> {
        self.maps.pop()
    }

    /// Shared access to the owned continent-manager area table.
    pub fn areas(&self) -> &AreaTable {
        &self.areas
    }

    /// Mutable access to the owned continent-manager area table.
    pub fn areas_mut(&mut self) -> &mut AreaTable {
        &mut self.areas
    }

    /// Looks up an area by [`AreaId`].
    pub fn area(&self, id: AreaId) -> Option<&Area> {
        self.areas.get(id)
    }

    // ---- WP-D: Goals and groups ----

    /// Shared access to the owned [`Goals`] arena.
    pub fn goals(&self) -> &Goals {
        &self.goals
    }

    /// Mutable access to the owned [`Goals`] arena.
    pub fn goals_mut(&mut self) -> &mut Goals {
        &mut self.goals
    }

    /// Returns the kind tag of a live goal, if present.
    pub fn goal_kind(&self, id: GoalId) -> Option<u8> {
        self.goals.get(id).map(|goal| goal.kind)
    }

    /// Returns the monotonic `sGoalCounter` value.
    pub fn goal_counter(&self) -> u32 {
        self.goals.counter()
    }

    /// Shared access to the owned [`Groups`] arena.
    pub fn groups(&self) -> &Groups {
        &self.groups
    }

    /// Mutable access to the owned [`Groups`] arena.
    pub fn groups_mut(&mut self) -> &mut Groups {
        &mut self.groups
    }

    /// Returns the number of units in a live group, if present.
    pub fn group_len(&self, id: GroupId) -> Option<usize> {
        self.groups.get(id).map(|gr| gr.units.len())
    }

    /// Shared access to the owned [`PatrolGroups`] arena.
    pub fn patrol_groups(&self) -> &PatrolGroups {
        &self.patrol_groups
    }

    /// Mutable access to the owned [`PatrolGroups`] arena.
    pub fn patrol_groups_mut(&mut self) -> &mut PatrolGroups {
        &mut self.patrol_groups
    }

    // ---- WP-E: Units ----

    /// Shared access to the owned [`Units`] arena.
    pub fn units(&self) -> &Units {
        &self.units
    }

    /// Mutable access to the owned [`Units`] arena.
    pub fn units_mut(&mut self) -> &mut Units {
        &mut self.units
    }

    /// Number of unit entries currently in the units arena (both `Live` and `Dying`).
    pub fn unit_count(&self) -> usize {
        self.units.len()
    }

    /// Looks up the in-memory [`UnitId`] for a serialized/network [`SavedUnitId`].
    pub fn unit_id_by_saved(&self, saved: SavedUnitId) -> Option<UnitId> {
        self.units.id_by_saved(saved)
    }

    /// Looks up the [`UnitId`] for a transitional `u64` unit handle.
    pub fn unit_id_of_handle(&self, handle: u64) -> Option<UnitId> {
        self.units.id_of_handle(handle)
    }

    /// Returns the transitional `u64` handle for a live or dying [`UnitId`].
    pub fn unit_handle(&self, id: UnitId) -> Option<u64> {
        self.units.handle_of(id)
    }

    /// Returns the H6 lifecycle state (`Live` or `Dying`) of a unit, if present.
    pub fn unit_life(&self, id: UnitId) -> Option<UnitLife> {
        self.units.life(id)
    }

    /// Returns the current holder count of a unit, if present.
    pub fn unit_holders(&self, id: UnitId) -> Option<u32> {
        self.units.holders(id)
    }

    /// Marks `id` as [`UnitLife::Dying`] (H6: stays readable while `holders > 0`).
    pub fn unit_mark_dying(&mut self, id: UnitId) -> bool {
        self.units.mark_dying(id)
    }

    /// Registers `saved -> id` in the deterministic `BTreeMap<SavedUnitId, UnitId>` index.
    pub fn register_unit_saved_id(&mut self, saved: SavedUnitId, id: UnitId) {
        self.units.register_saved_id(saved, id);
    }

    /// Unregisters `saved` from `BTreeMap<SavedUnitId, UnitId>` if it still maps to `id`.
    pub fn unregister_unit_saved_id(&mut self, saved: SavedUnitId, id: UnitId) {
        self.units.unregister_saved_id(saved, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_map_keeps_the_ones_installed_before_until_each_is_removed() {
        let mut w = World::new();
        let a = w.install_map(Box::new(Map::new(1.0)));
        let b = w.install_map(Box::new(Map::new(2.0)));
        assert_eq!(w.map().map(Map::as_handle), Some(b), "the last installed is the active one");
        // the older map is still alive: removing it by its handle leaves the active one
        assert_eq!(w.remove_map(a).map(|m| m.as_handle()), Some(a));
        assert_eq!(w.map().map(Map::as_handle), Some(b));
        assert!(w.remove_map(a).is_none(), "not twice");
        assert_eq!(w.remove_map(b).map(|m| m.as_handle()), Some(b));
        assert!(w.map().is_none());
    }

    #[test]
    fn world_starts_empty_and_resets() {
        let mut w = World::new();
        assert_eq!(w.tick_count(), 0);
        w.note_tick();
        w.note_tick();
        assert_eq!(w.tick_count(), 2);
        w.clear();
        assert_eq!(w.tick_count(), 0);
    }

    #[test]
    fn world_stores_players_by_player_id() {
        let mut w = World::new();
        let p0 = PlayerId::new(0).unwrap();
        let p2 = PlayerId::new(2).unwrap();
        assert!(w.player(p0).is_none());

        let mut human = Box::new(Player::new());
        human.rts.mPlayerID = 0;
        assert!(w.set_player(p0, human).is_none());

        let mut ai = Box::new(Player::new_computer());
        ai.rts.mPlayerID = 2;
        assert!(w.set_player(p2, ai).is_none());

        assert_eq!(w.player(p0).unwrap().raw_id(), 0);
        assert!(w.computer_player(p0).is_none());
        assert!(w.computer_player(p2).is_some());
        assert_eq!(w.players().count(), 2);

        assert!(w.take_player(p2).is_some());
        assert!(w.player(p2).is_none());
        w.clear();
        assert!(w.player(p0).is_none());
    }

    #[test]
    fn world_owns_goals_groups_and_patrol_groups() {
        let mut w = World::new();
        let gid = w.goals_mut().alloc(4, true, 123);
        assert_eq!(w.goal_kind(gid), Some(4));
        assert_eq!(w.goal_counter(), 1);

        let group_id = w.groups_mut().alloc(crate::world::Group { units: vec![1, 2, 3], ..Default::default() });
        assert_eq!(w.group_len(group_id), Some(3));

        let pg_id = w.patrol_groups_mut().alloc(crate::units::patrol_group::EeUnitsPatrolGroup::default());
        assert_eq!(w.patrol_groups().len(), 1);
        assert!(w.patrol_groups().get(pg_id).is_some());

        w.clear();
        assert!(w.goals().is_empty());
        assert_eq!(w.goal_counter(), 0);
        assert!(w.groups().is_empty());
        assert!(w.patrol_groups().is_empty());
    }
}
