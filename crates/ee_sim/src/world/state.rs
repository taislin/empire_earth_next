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

use crate::ai::units_state::{UnitsState, UnitsStateId};
use crate::arena::Arena;
use crate::astar::objects::{Area, AreaTable, TownTable};
use crate::geom::collision::CollisionStore;
use crate::ids::{AreaId, AtcId, ClassId, DoppelgangerId, GhostId, GoalId, GroupId, PlayerId, SavedUnitId, UnitId};
use crate::scenario::store::ScenarioStore;
use crate::units::atc::EeUnitsAtc;
use crate::units::obj_fields::{DoppelgangerObj, GhostObj};
use crate::units::patrol_group::PatrolGroups;
use crate::world::goal::Goals;
use crate::world::group::Groups;
use crate::world::map::Map;
use crate::world::player::{ComputerPlayer, Player};
use crate::world::unit::{UnitLife, Units};
use crate::world::unit_class::{UnitClass, UnitClassTable};
use crate::world::unit_class_upgrade::UnitClassUpgrade;
use std::collections::HashMap;
/// The simulation world owned by `ee_game` and passed `&mut World` into simulation entry points.
#[derive(Debug)]
pub struct World {
    /// Stable RTS record bound at game registration. Standalone worlds have no game record.
    pub(super) published_rts: Option<super::view::PublishedWorld>,
    // ---- WP-A: Unit classes and stats (ClassId -> UnitClass) ----
    unit_classes: UnitClassTable,
    /// Shared across all upgrades and game resets, like the database they protect.
    pub(crate) upgrade_locks: std::sync::Arc<crate::units::upgrade_media::UpgradeLocks>,
    /// Whether the current selection message may update the local UI and play sounds.
    pub executing_local_selection: bool,
    pub(crate) sound_turns: crate::units::upgrade_media::SoundTurns,
    /// Owned per-player unit-class upgrades (`mStats`), keyed by their stable `Box` address.
    /// Freed individually via [`World::remove_upgrade`] when their owning player/class tears down.
    upgrades: HashMap<u64, Box<UnitClassUpgrade>>,

    // ---- WP-B: Players and computer players (PlayerId -> Option<Player>) ----
    players: [Option<Box<Player>>; PlayerId::MAX_SLOTS],
    /// Live players allocated by `player_alloc::new` before `set_player` moves them into `players[id]`.
    #[allow(clippy::vec_box)] // each player's heap address is its stable transitional handle
    unplaced_players: Vec<Box<Player>>,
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

    // ---- the tech trees' nodes, epochs and node data (Arena<TechNodeId, _>, Arena<TechDataId, _>) ----
    /// Outlives a game ([`World::clear`] keeps it): the database's tree is loaded once.
    tech: crate::tech::store::TechStore,

    // ---- Wave 4 Lane 1: owned stores folded from legacy module globals ----
    /// Owned `EEDoppelganger` / `EEComplexDoppelganger` objects, addressed by [`DoppelgangerId`].
    /// Freed individually via [`World::remove_doppelganger`] on destroy.
    doppelgangers: Arena<DoppelgangerId, DoppelgangerObj>,
    /// Owned `EEGhostUnit` objects, addressed by [`GhostId`].
    /// Freed individually via [`World::remove_ghost`] on destroy.
    ghosts: Arena<GhostId, GhostObj>,
    /// Owned air traffic controllers (`EEAirTrafficControl`), addressed by generational [`AtcId`].
    atcs: Arena<AtcId, EeUnitsAtc>,
    /// Owned per-player AI Lua unit states (`EEComputerPlayer::mUnitsState`), addressed by [`UnitsStateId`].
    ai_units_states: Arena<UnitsStateId, UnitsState>,
    /// Templates outlive individual matches. Effects are released by the ordered teardown.
    pub shared: std::sync::Arc<super::game_hooks::SharedWorld>,
    /// The AI database follows the world. Chat and pending responses reset per game.
    pub(crate) ai_session: std::sync::Arc<crate::ai::Session>,
    /// Owned CP towns (`EeCpTownObj`), folded from `astar::objects::TOWN_STORE`.
    towns: TownTable,
    /// Running town and herd sequences. Reset at game start, not during staged loads.
    pub area_ids: crate::units::player_areas::AreaIds,
    /// Owned scenario managers, elements, trigger wrappers, and dialog messages.
    scenario: ScenarioStore,

    /// Number of simulation ticks processed through this `World` (WP0 placeholder state).
    tick_count: u64,

    // ---- Wave 4 Lane 2: migrated sim registries ----
    /// Active unit lists (`mActivateQueue`, `mDeactivateQueue`, `mActiveUnits`; moved from `app::active::LISTS`).
    pub(crate) active_lists: crate::app::active::ActiveLists,
    /// Placement ghost units (`EEWorld::mGhostUnits`; moved from `app::ghosts::GHOSTS`).
    pub(crate) app_ghosts: Vec<GhostId>,
    /// Paused during load and when entering the scenario editor.
    pub(crate) sight_updates_enabled: bool,
    /// World teams (`EEWorld::mTeams`; moved from `app::teams_ffi::TEAMS`).
    pub(crate) teams: std::sync::Arc<crate::app::teams::Teams>,
    /// Group formations registry (`EEFormation`; moved from `formations::units::FORMATIONS`).
    pub(crate) formations: crate::formations::units::FormationStore,
    pub(crate) rmap_space_terrain: i32,
    /// Stepped unit update order (`EEWorld::mUpdateUnits`; moved from `units::order::ORDER`).
    pub(crate) update_order: crate::units::order::UpdateOrder,
    /// Collision interval sampled from the update order before players run.
    pub(crate) collision_period: u32,
    /// Pathfinding auto-path requests (`EEAutoPathRequest`; moved from `astar::request::REQUESTS`).
    pub(crate) path_requests: Arena<crate::ids::PathRequestId, crate::astar::request::PathRequest>,
    pub(crate) path_waits: crate::astar::request::Waits,
    /// Graph machines keyed by path manager request handles.
    pub(crate) graph_searches: crate::astar::graph_search::Searches,
    /// Tile searches, their shared bounded machine, and active modifier handles.
    pub(crate) tile_searches: crate::astar::path_search::Searches,
    pub(crate) path_modifiers: crate::astar::modifier_obj::Registry,
    pub(crate) reported_missing_path_unit: bool,
    pub(crate) path_manager: Option<crate::astar::pm::Installed>,
    /// Non-owning registration. The engine owns the record for its entire lifetime.
    pub(crate) continent_record: std::sync::atomic::AtomicPtr<crate::astar::cm::EeAStarCmRecord>,
    /// Loaded continent-region save block pending restore (moved from `astar::cm_file::LOADED`).
    pub(crate) cm_loaded_regions: Vec<u8>,
    /// Player diplomacy tables (moved from `units::players::PLAYERS`).
    pub(crate) unit_players: crate::units::players::Players,
    /// Mock combat records belong to the specific fixture passed to a query.
    #[cfg(test)]
    pub(crate) combat_records: crate::combat::store::tests::Records,
    /// Unit plain-state store (moved from `units::store::STORE`).
    pub(crate) unit_store: crate::units::store::Store,
    pub(crate) unit_diagnostics: crate::units::notes::Diagnostics,
    /// Live and deferred unit IDs, including overlapping generations during reload.
    pub(crate) unit_ids: crate::units::ffi::UnitIds,
    /// Pending saved towns awaiting player `RepairPointers` (moved from `units::town_save::PENDING`).
    pub(crate) pending_towns: Option<std::sync::Arc<crate::units::town_save::PendingTowns>>,
    /// Loaded unit contact lists awaiting first-tick restore (moved from `units::dop_contacts::LOADED`).
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) dop_contacts_loaded: Vec<(u64, u32, Vec<u32>)>,
    /// Loaded ghost unit records and made handles (moved from `units::world_save::GHOSTS`).
    pub(crate) world_save_ghosts: crate::units::world_save::Ghosts,
    /// Fanaticism pulsing color cache (moved from `units::cu_life::FANATICISM`).
    pub(crate) fanaticism_colors: crate::units::cu_life::FanaticismColors,
    /// Cached world-table reload time random range (outlives a game; moved from `units::cu_world::RELOAD_RANGE`).
    pub(crate) reload_range: Option<(f32, f32)>,

    // ---- Wave 5 Lane 1: remaining sim/AI/netmsg/scenario state ----
    /// Computer-player update schedule (`EEArtificialIntelligence`; moved from `ai::next_schedule::SCHEDULE`).
    #[cfg(not(test))]
    pub(crate) ai_schedule: crate::ai::next_game::schedule::Schedule,
    /// Scenario event name text buffer (`sEvText`; moved from `scenario::event_native::EV_TEXT`).
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) scenario_ev_text: Vec<u8>,

    // ---- Wave 5 Lane 2: loaded DB/script lookup tables (outlive a game; preserved across `World::clear`) ----
    /// Loaded unit AI scripts and action lookup cache (`EEUnitAction`; moved from `units::script::SCRIPTS`).
    pub(crate) scripts: crate::units::script::Scripts,
    /// Per-unit-type tech media info built by `EETechTree::BuildUnitClassInfo` (moved from `world::unit_class::TECH_CLASS_INFO`).
    pub(crate) tech_class_info: std::collections::BTreeMap<i32, crate::tech::nodes::UnitClassInfo>,
}

impl Default for World {
    fn default() -> Self {
        Self::with_models(Default::default())
    }
}

impl World {
    /// Connect the renderer's existing model table before sharing the session with AI players.
    pub fn with_models(models: crate::geom::model_library::ModelReader) -> Self {
        Self::with_renderer(models, Default::default(), std::thread::yield_now)
    }

    /// The host chooses how to wait between checks of a pending media load.
    /// Only the upgrade's loading flags determine when the wait ends.
    pub fn with_renderer(
        models: crate::geom::model_library::ModelReader,
        effects: super::effects::Provider,
        media_retry: fn(),
    ) -> Self {
        let shared = std::sync::Arc::new(super::game_hooks::SharedWorld { models, effects, ..Default::default() });
        let ai_session = std::sync::Arc::new(crate::ai::Session::with_shared(shared.clone()));
        Self {
            unit_classes: UnitClassTable::with_effects(shared.graphic_effects.clone()),
            upgrade_locks: std::sync::Arc::new(crate::units::upgrade_media::UpgradeLocks::new(media_retry)),
            executing_local_selection: false,
            sound_turns: Default::default(),
            upgrades: HashMap::new(),
            players: std::array::from_fn(|_| None),
            unplaced_players: Vec::new(),
            staging_players: [0; PlayerId::MAX_SLOTS],
            cp_timers: crate::cp::timers::State::new(),
            maps: Vec::new(),
            areas: AreaTable::default(),
            goals: Goals::new(),
            groups: Groups::new(),
            patrol_groups: PatrolGroups::new(),
            units: Units::new(),
            tech: crate::tech::store::TechStore::default(),
            doppelgangers: Arena::new(),
            ghosts: Arena::new(),
            atcs: Arena::new(),
            ai_units_states: Arena::new(),
            shared,
            published_rts: None,
            ai_session,
            towns: TownTable::default(),
            area_ids: Default::default(),
            scenario: ScenarioStore::new(),
            tick_count: 0,
            active_lists: crate::app::active::ActiveLists::new(),
            app_ghosts: Vec::new(),
            sight_updates_enabled: true,
            teams: Default::default(),
            formations: crate::formations::units::FormationStore::new(),
            rmap_space_terrain: 0,
            update_order: crate::units::order::UpdateOrder::new(),
            collision_period: 1,
            path_requests: Arena::new(),
            path_waits: Default::default(),
            graph_searches: Default::default(),
            tile_searches: Default::default(),
            path_modifiers: Default::default(),
            reported_missing_path_unit: false,
            path_manager: None,
            continent_record: Default::default(),
            cm_loaded_regions: Vec::new(),
            unit_players: crate::units::players::Players::new(),
            #[cfg(test)]
            combat_records: Default::default(),
            unit_store: crate::units::store::Store::new(),
            unit_diagnostics: Default::default(),
            unit_ids: Default::default(),
            pending_towns: None,
            dop_contacts_loaded: Vec::new(),
            world_save_ghosts: crate::units::world_save::Ghosts::default(),
            fanaticism_colors: crate::units::cu_life::FanaticismColors::START,
            reload_range: None,
            #[cfg(not(test))]
            ai_schedule: crate::ai::next_game::schedule::Schedule::new(),
            scenario_ev_text: Vec::new(),
            scripts: crate::units::script::Scripts::default(),
            tech_class_info: std::collections::BTreeMap::new(),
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
        self.ai_session.clear();
        self.goals.clear();
        #[cfg(test)]
        self.combat_records.clear();
        self.groups.clear();
        self.patrol_groups.clear();
        self.pending_towns = None;
        let _ = self.units.drain_all();
        self.unit_ids = Default::default();
        // Persistent `EeGeModel`s outlive a single game; `CollisionStore` entries are freed individually
        // via `CollisionStore::remove` in `EeGeModel::destroy` rather than cleared here.
        self.unit_diagnostics = Default::default();
        self.shared.recording.utilities.reset();
        *self.shared.recording.unit_notes() = Default::default();
        self.shared.log.last_selection.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.tick_count = 0;
        self.collision_period = 1;
    }

    /// The tech trees' nodes, epochs, node data and event tables.
    pub fn tech(&self) -> &crate::tech::store::TechStore {
        &self.tech
    }

    /// The tech trees' nodes, epochs, node data and event tables, mutably.
    pub fn tech_mut(&mut self) -> &mut crate::tech::store::TechStore {
        &mut self.tech
    }

    /// Shared access to the world-owned [`CollisionStore`].
    pub fn collision(&self) -> &CollisionStore {
        &self.shared.collision
    }

    /// Returns whether this world currently has at least one team (`!mTeams.is_empty()`).
    pub fn has_teams(&self) -> bool {
        !self.teams.is_empty()
    }

    /// Registers an owned [`UnitClassUpgrade`] in this world and returns its stable handle address.
    pub fn register_upgrade(&mut self, obj: Box<UnitClassUpgrade>) -> u64 {
        let handle = std::ptr::from_ref(&*obj) as usize as u64;
        self.upgrades.insert(handle, obj);
        handle
    }

    /// Returns `true` if `handle` names a live [`UnitClassUpgrade`] owned by this world.
    pub fn is_live_upgrade(&self, handle: u64) -> bool {
        handle != 0 && self.upgrades.contains_key(&handle)
    }

    /// Shared checked access to a live [`UnitClassUpgrade`] by handle.
    pub fn upgrade(&self, handle: u64) -> Option<&UnitClassUpgrade> {
        if handle == 0 {
            return None;
        }
        self.upgrades.get(&handle).map(Box::as_ref)
    }

    /// Mutable checked access to a live [`UnitClassUpgrade`] by handle.
    pub fn upgrade_mut(&mut self, handle: u64) -> Option<&mut UnitClassUpgrade> {
        if handle == 0 {
            return None;
        }
        self.upgrades.get_mut(&handle).map(Box::as_mut)
    }

    /// Borrow the disjoint parts used during an upgrade without resolving class pointers.
    pub fn upgrade_and_class_table_mut(&mut self, handle: u64) -> Option<(&mut UnitClassUpgrade, &UnitClassTable)> {
        self.upgrades.get_mut(&handle).map(|u| (u.as_mut(), &self.unit_classes))
    }

    /// Removes a live [`UnitClassUpgrade`] from this world and returns ownership to the caller.
    pub fn remove_upgrade(&mut self, handle: u64) -> Option<Box<UnitClassUpgrade>> {
        if handle == 0 {
            return None;
        }
        self.upgrades.remove(&handle)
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
    pub fn set_player(&mut self, id: PlayerId, mut player: Box<Player>) -> Option<Box<Player>> {
        player.ai_session = Some(self.ai_session.clone());
        player.published_rts = self.published_rts.clone();
        self.staging_players[id.index()] = 0;
        self.players[id.index()].replace(player)
    }

    /// The same session serves staged and installed players across map setup.
    /// Clone its handle before invoking game callbacks outside this borrow.
    pub fn ai_session(&self) -> &std::sync::Arc<crate::ai::Session> {
        &self.ai_session
    }

    /// Registers a newly constructed [`Player`] in `World` before it is assigned to a player slot, returning its
    /// stable transitional handle address.
    pub fn register_unplaced_player(&mut self, mut player: Box<Player>) -> u64 {
        player.ai_session = Some(self.ai_session.clone());
        player.published_rts = self.published_rts.clone();
        let handle = player.as_handle();
        self.unplaced_players.push(player);
        handle
    }

    // A staged address is valid only while its unplaced allocation belongs to this world.
    // Installation can select a different slot from the one reserved during setup.
    fn remove_unplaced(&mut self, index: usize) -> Box<Player> {
        let player = self.unplaced_players.swap_remove(index);
        let addr = player.as_handle() as usize;
        for staged in &mut self.staging_players {
            if *staged == addr {
                *staged = 0;
            }
        }
        player
    }

    /// Moves a registered unplaced [`Player`] (matching `handle`) into slot `id`, returning any previously stored
    /// player in that slot. If `handle` is already in slot `id`, returns `None`.
    pub fn install_player_from_handle(&mut self, id: PlayerId, handle: u64) -> Option<Box<Player>> {
        if self.players[id.index()].as_deref().is_some_and(|p| p.as_handle() == handle) {
            self.staging_players[id.index()] = 0;
            return None;
        }
        if let Some(pos) = self.unplaced_players.iter().position(|p| p.as_handle() == handle) {
            let player = self.remove_unplaced(pos);
            return self.set_player(id, player);
        }
        None
    }

    /// Shared access to a live [`Player`] by transitional handle (placed in `players` or `unplaced_players`).
    pub fn player_by_handle(&self, handle: u64) -> Option<&Player> {
        if handle == 0 {
            return None;
        }
        self.players
            .iter()
            .filter_map(|slot| slot.as_deref())
            .find(|p| p.as_handle() == handle)
            .or_else(|| self.unplaced_players.iter().map(|p| &**p).find(|p| p.as_handle() == handle))
    }

    /// Mutable access to a live [`Player`] by transitional handle (placed in `players` or `unplaced_players`).
    pub fn player_by_handle_mut(&mut self, handle: u64) -> Option<&mut Player> {
        if handle == 0 {
            return None;
        }
        if let Some(pl) =
            self.players.iter_mut().filter_map(|slot| slot.as_deref_mut()).find(|p| p.as_handle() == handle)
        {
            return Some(pl);
        }
        self.unplaced_players.iter_mut().map(|p| &mut **p).find(|p| p.as_handle() == handle)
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
        if let Some(pos) = self.unplaced_players.iter().position(|p| (std::ptr::from_ref(&**p) as usize) == addr) {
            return Some(self.remove_unplaced(pos));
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

    /// Shared access to the installed [`Map`] whose handle is `handle`, if present.
    pub fn map_by_handle(&self, handle: u64) -> Option<&Map> {
        self.maps.iter().find(|m| m.as_handle() == handle).map(|m| &**m)
    }

    /// Locate an editor or live tile without dereferencing the incoming handle.
    pub(crate) fn map_for_tile(&self, tile: u64) -> Option<&Map> {
        self.maps.iter().find(|m| m.array_index_of_handle(tile).is_some()).map(Box::as_ref)
    }

    /// Mutable access to the installed [`Map`] whose handle is `handle`, if present.
    pub fn map_by_handle_mut(&mut self, handle: u64) -> Option<&mut Map> {
        self.maps.iter_mut().find(|m| m.as_handle() == handle).map(|m| &mut **m)
    }

    /// Installs an owned [`Map`] in this world, returning its stable transitional handle. The maps installed before
    /// it stay alive (their owners still hold their handles) until each is removed.
    pub fn install_map(&mut self, mut map: Box<Map>) -> u64 {
        map.sight_display = Some(crate::app::minimap::SightDisplay::new(self));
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

    /// Queue edits can inspect the registry and arena without re-entering
    /// the World or allowing a callback to remove a unit mid-snapshot.
    pub(crate) fn with_active_lists<R>(
        &mut self,
        f: impl FnOnce(
            &mut crate::app::active::ActiveLists,
            &mut crate::units::order::UpdateOrder,
            Option<crate::app::active::Roster<'_>>,
        ) -> R,
    ) -> R {
        let roster =
            crate::app::active::Roster { ids: &self.unit_ids, units: &mut self.units, classes: &self.unit_classes };
        f(&mut self.active_lists, &mut self.update_order, Some(roster))
    }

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

    // ---- Wave 4 Lane 1: owned stores folded from legacy module globals ----

    /// Registers an owned [`DoppelgangerObj`] in this world and returns its id.
    pub fn register_doppelganger(&mut self, obj: DoppelgangerObj) -> DoppelgangerId {
        self.doppelgangers.insert(obj)
    }

    /// Shared checked access to a live [`DoppelgangerObj`].
    pub fn doppelganger(&self, id: DoppelgangerId) -> Option<&DoppelgangerObj> {
        self.doppelgangers.get(id)
    }

    /// Mutable checked access to a live [`DoppelgangerObj`].
    pub fn doppelganger_mut(&mut self, id: DoppelgangerId) -> Option<&mut DoppelgangerObj> {
        self.doppelgangers.get_mut(id)
    }

    /// Removes a live [`DoppelgangerObj`] from this world and returns it.
    pub fn remove_doppelganger(&mut self, id: DoppelgangerId) -> Option<DoppelgangerObj> {
        self.doppelgangers.remove(id)
    }

    /// Registers an owned [`GhostObj`] in this world and returns its id.
    pub fn register_ghost(&mut self, obj: GhostObj) -> GhostId {
        self.ghosts.insert(obj)
    }

    /// Shared checked access to a live [`GhostObj`].
    pub fn ghost(&self, id: GhostId) -> Option<&GhostObj> {
        self.ghosts.get(id)
    }

    /// Mutable checked access to a live [`GhostObj`].
    pub fn ghost_mut(&mut self, id: GhostId) -> Option<&mut GhostObj> {
        self.ghosts.get_mut(id)
    }

    /// Removes a live [`GhostObj`] from this world and returns it.
    pub fn remove_ghost(&mut self, id: GhostId) -> Option<GhostObj> {
        self.ghosts.remove(id)
    }

    /// Shared access to the owned air-traffic-control arena.
    pub fn atcs(&self) -> &Arena<AtcId, EeUnitsAtc> {
        &self.atcs
    }

    /// Mutable access to the owned air-traffic-control arena.
    pub fn atcs_mut(&mut self) -> &mut Arena<AtcId, EeUnitsAtc> {
        &mut self.atcs
    }

    /// Shared access to the owned AI per-unit state arena.
    pub fn ai_units_states(&self) -> &Arena<UnitsStateId, UnitsState> {
        &self.ai_units_states
    }

    /// Mutable access to the owned AI per-unit state arena.
    pub fn ai_units_states_mut(&mut self) -> &mut Arena<UnitsStateId, UnitsState> {
        &mut self.ai_units_states
    }

    /// Shared access to the owned CP town table.
    pub fn towns(&self) -> &TownTable {
        &self.towns
    }

    /// Mutable access to the owned CP town table.
    pub fn towns_mut(&mut self) -> &mut TownTable {
        &mut self.towns
    }

    /// Shared access to the owned scenario store.
    pub fn scenario(&self) -> &ScenarioStore {
        &self.scenario
    }

    /// Mutable access to the owned scenario store.
    pub fn scenario_mut(&mut self) -> &mut ScenarioStore {
        &mut self.scenario
    }

    /// Runs `f` on `unit_store` with disjoint borrows of `goals` and `units` so store
    /// refreshes and saved-id syncs never re-enter `with_world`.
    pub(crate) fn with_unit_store_ctx<R>(
        &mut self,
        f: impl FnOnce(&mut crate::units::store::StoreCtx<'_>, &crate::app::capture::Recording) -> R,
    ) -> R {
        let (mut ctx, recording) = self.unit_store_parts();
        f(&mut ctx, recording)
    }

    pub(crate) fn unit_store_parts(&mut self) -> (crate::units::store::StoreCtx<'_>, &crate::app::capture::Recording) {
        let ctx = crate::units::store::StoreCtx::new(
            &mut self.unit_store,
            &self.goals,
            &mut self.units,
            &self.unit_classes,
            &self.scripts,
        );
        (ctx, &self.shared.recording)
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
    fn detached_players_do_not_leave_staged_aliases_on_address_reuse() {
        let mut w = World::new();
        let slot = PlayerId::new(1).unwrap();
        let other = PlayerId::new(2).unwrap();
        let first = w.register_unplaced_player(Box::new(Player::new_computer()));
        let second = w.register_unplaced_player(Box::new(Player::new_computer()));
        w.stage_player(slot, first as usize);
        w.stage_player(other, second as usize);
        let detached = w.take_player_by_addr(first as usize).unwrap();
        assert_eq!(w.player_handle(slot), 0);
        assert_eq!(w.player_id_of_addr(first as usize), None);
        assert_eq!(w.register_unplaced_player(detached), first);
        assert_eq!(w.player_id_of_addr(first as usize), None);
        assert_eq!(w.player_handle(other), second);

        w.install_player_from_handle(slot, second);
        assert_eq!(w.player_handle(other), 0);
        assert_eq!(w.player_handle(slot), second);
        assert_eq!(w.player_id_of_addr(second as usize), Some(slot));
    }

    #[test]
    fn registered_players_follow_their_world_session() {
        let mut first = World::new();
        let mut second = World::new();
        let slot = PlayerId::new(1).unwrap();
        let setup = first.ai_session().clone();
        first.clear();
        let handle = first.register_unplaced_player(Box::new(Player::new_computer()));
        assert!(std::sync::Arc::ptr_eq(first.player_by_handle(handle).unwrap().ai_session(), &setup));
        first.install_player_from_handle(slot, handle);
        let player = first.take_player(slot).unwrap();
        second.set_player(slot, player);
        let session = second.player(slot).unwrap().ai_session();
        assert!(std::sync::Arc::ptr_eq(session, &second.ai_session));
        assert!(!std::sync::Arc::ptr_eq(session, &first.ai_session));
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
