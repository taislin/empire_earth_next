//! Player unit bookkeeping and wonders in simulation order over [`PlayerHost`].
//!
//! - `AddUnit`, `UnitPlaced`, `UnitTaken`, `UnitCompleted`: the population, the end-of-game count (the vital
//!   units), the vital buildings (the camouflage power on the first, off at the last), the capitols (the capitol
//!   technologies' allowed flags on the first and the last), the heroes, the teleporters, the wonders, and the
//!   world's parts (towns, herds, walls, the exploration power's sight pulse, the statistics) as host calls;
//! - `RecountPopulation`, `RecountHeroesAndTeleporters`, `GetTotalPopulation`, `GetNumHeroes`;
//! - the wonders: `AddWonder`, `RemoveWonder` (the count per wonder type, [`EeUnitsPlayerWonders`]), the wonder
//!   powers (`AddWonderPower`, `RemoveWonderPower`: the powers a player holds, the Rust list that was the C++
//!   `mWonderPowers`), and `EEWorld::ApplyShareBonus` / `RemoveShareBonus` over every player's powers and
//!   stances ([`share_balance`]).
//!
//! Each unit read is the host's [`EeUnitsPlayerUnit`] of the unit at the statement that reads it (taken again after
//! every host call that may change a unit), so the reads are the original's at their places. The virtuals the
//! computer player overrides (`UnitPlaced`, `SuggestRecomputeAllAreaEffects`, `WonderStarted`) are host calls.
//!
//! Defined where the original was not (no game reached them): a wonder removed without a complex unit, a wall
//! without one, a missing unit set (none of its classes), a missing tech node (no flag set), a wonder power
//! removed that the list does not hold (nothing erased; `std::vector::erase(end())` before).
//!
//! Determinism: the original's integer arithmetic (wrapping `long`s) and its float products in order
//! (`(factor + 1.0f) * amount`, `bonus * (float)limit` truncated as `cvttss2si`); the type counts in a `BTreeMap`
//! (`std::map`'s order; nothing walks it); no random draw.

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)]

use crate::units::player::PlayerMutation;
pub use crate::world::player_fields::EeUnitsPlayerWonders;

use crate::units::player::{trunc_long, EeUnitsPlayerFields, Player, PlayerHost};
use crate::units::player_save::EeUnitsPlayerSaved;
use crate::units::player_tick::EE_UNITS_PLAYER_HEAL_INTERVAL;

/// One unit as the bookkeeping reads it: its class's members, its own, and its
/// complex unit's (zeros without one).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPlayerUnit {
    /// `GetComplexUnit()` (0: none)
    pub complex: u64,
    /// the class (`mUnitClass`): `mUnitType`, `mTechnology`, `GetPopulationCost()`, `mCategory`, `mAIKind`,
    /// `mWonderBonus`, `mWonderUnitSet`
    pub unit_type: u32,
    pub technology: i32,
    pub population: i32,
    pub category: u32,
    pub ai_kind: u32,
    pub wonder_bonus: i32,
    pub wonder_unit_set: i32,
    /// the class's `IsLandBuilding()`, `mIsVital`, `mIsInactive`, `mBlocksTile`, `mIsWall`, `mIsTree`
    pub land_building: bool,
    pub vital: bool,
    pub inactive: bool,
    pub blocks_tile: bool,
    pub wall: bool,
    pub tree: bool,
    /// the unit's `mTileNode != NULL`
    pub on_tile: bool,
    /// the complex unit's `mIsBuilt` and `mPreviousPart == NULL`
    pub built: bool,
    pub first_part: bool,
    /// the unit's `mHitPoints`, `mTileX`, `mResourceAmount`
    pub hit_points: i32,
    pub tile_x: i32,
    pub resource_amount: i32,
    /// the complex unit's container (`mContainer`, not followed: a unit being loaded holds its saved id there),
    /// `mCurrentResearch`, `GetBuildQueueSize()`
    pub container: u64,
    pub current_research: i32,
    pub build_queue: i32,
}

#[derive(Clone, Copy, Debug)]
pub enum Capacity {
    Flight(i32),
    Power(i32),
}

impl Capacity {
    pub(super) fn scale(self, value: i32, old: i32) -> i32 {
        let (Self::Flight(new) | Self::Power(new)) = self;
        trunc_long(value as f32 / old as f32 * new as f32)
    }
}
impl EeUnitsPlayerUnit {
    pub(super) fn starts_active(&self) -> bool {
        (!self.inactive || self.hit_points <= 0) && self.first_part && self.tile_x != OFF_MAP
    }
}

/// Side effects performed at the original points in the unit bookkeeping walks.
pub trait UnitChanges {
    #[cfg(test)]
    fn register(&mut self, unit: u64, keep: bool);
    #[cfg(test)]
    fn activate(&mut self, unit: u64);
    fn placed(&mut self, unit: u64);
    fn reset_deaths(&mut self, unit: u64);
    fn join_town(&mut self, unit: u64);
    fn join_herd(&mut self, unit: u64);
    fn leave_town(&mut self, unit: u64);
    fn leave_herd(&mut self, unit: u64);
    fn remove_site(&mut self, unit: u64);
    fn lost(&mut self, unit: u64);
    fn pulse(&mut self, unit: u64);
    fn wall(&mut self, unit: u64, remove: bool);
    fn recompute(&mut self);
    fn remove_tree(&mut self, unit: u64);
    fn camouflage(&mut self, on: bool);
    fn register_wonder(&mut self, unit: u64);
    fn clear_footprint(&mut self, unit: u64);
    fn wonder(&mut self, unit: u64, add: bool);
    fn heal_set(&mut self, index: Option<u32>);
    fn rescale(&mut self, unit: u64, old: i32, target: Capacity);
    fn hit_points(&mut self, unit: u64, value: i32);
}

#[cfg(not(test))]
struct ExplorationPulse(u64);

#[cfg(not(test))]
impl super::player::PlayerQuery for ExplorationPulse {
    type Output = (f32, i32);
    fn read(self, world: &crate::World, _: u64) -> Self::Output {
        let amount = world.tech().civ.power(POWER_EXPLORATION).map_or(0.0, |q| q.mAmount);
        let id = super::rec::unit_in(world, self.0).map_or(0, |u| u.rts.mUnitID as i32);
        (amount, id)
    }
}

#[cfg(not(test))]
struct LostUnit(u64);
#[cfg(not(test))]
impl super::player::PlayerQuery for LostUnit {
    type Output = ();
    fn read(self, w: &crate::World, player: u64) {
        w.shared.log.unit_lost(w, player, self.0);
    }
}
#[cfg(not(test))]
impl UnitChanges for crate::units::player::EeUnitsPlayerRefs {
    fn placed(&mut self, unit: u64) {
        super::player_kind::unit_placed(self.player as u64, unit);
    }
    fn reset_deaths(&mut self, unit: u64) {
        let series = super::player_rest::game::ee_units_dead_unit_statistic(unit);
        if series != 0 {
            super::player_stats::series(self.player as u64, series).raise(1);
        }
    }
    fn join_town(&mut self, unit: u64) {
        super::player::with_ref(self, |p| p.add_unit_to_town(unit));
    }
    fn join_herd(&mut self, unit: u64) {
        super::player::with_ref(self, |p| p.add_unit_to_herd(unit));
    }
    fn leave_town(&mut self, unit: u64) {
        super::player::with_ref(self, |p| p.remove_unit_from_town(unit));
    }
    fn leave_herd(&mut self, unit: u64) {
        super::player::with_ref(self, |p| p.remove_unit_from_herd(unit));
    }
    fn remove_site(&mut self, unit: u64) {
        super::player_lists::player_op(
            self.player as u64,
            super::player_lists::PlayerList::Sites,
            super::player_lists::ListOp::Remove(unit),
        );
    }
    fn lost(&mut self, unit: u64) {
        self.read(LostUnit(unit));
    }
    fn pulse(&mut self, unit: u64) {
        let (amount, id) = self.read(ExplorationPulse(unit));
        super::player_body::pulse_sight(&mut super::group_host::GameGroups, self.player as u64, true, amount, id);
    }
    fn wall(&mut self, unit: u64, remove: bool) {
        crate::astar::cm_unit::update_wall_unit(unit, remove);
    }
    fn recompute(&mut self) {
        super::uu_body::recompute_area_effects(self.player as u64);
    }
    fn remove_tree(&mut self, unit: u64) {
        super::player_native::PlayerEdit::DepleteTree { unit }.apply();
        crate::astar::cm_passes::remove_player_forest_tile(unit);
    }
    fn camouflage(&mut self, on: bool) {
        super::player_body::camouflage(&mut super::group_host::GameGroups, self.player as u64, on);
    }
    fn register_wonder(&mut self, unit: u64) {
        let player = UnitQuery::Unit(unit)
            .read(|world, handle| world.units().get_by_handle(handle)?.rts.mPlayer.map(|id| world.player_handle(id)))
            .flatten()
            .unwrap_or(0);
        if let Some(owner) = super::player::refs_of(player) {
            super::player::with_ref(&owner, |p| p.add_wonder(unit, false));
        }
    }
    fn clear_footprint(&mut self, unit: u64) {
        super::player_rest::clear_footprint(&mut super::player_rest::game::Game, unit);
    }
    fn wonder(&mut self, unit: u64, add: bool) {
        use super::player_lists::{player_op, ListOp, PlayerList};
        let player = self.player as u64;
        player_op(player, PlayerList::Wonders, if add { ListOp::Add(unit) } else { ListOp::Remove(unit) });
        super::player_native::PlayerEdit::WonderTimer { unit, add }.apply();
        let wonders = super::player_stats::series(player, 0x10);
        if add {
            wonders.raise(1)
        } else {
            wonders.lower(1)
        }
    }
    fn heal_set(&mut self, index: Option<u32>) {
        super::player_native::PlayerEdit::Healed { player: self.player as u64, index: index.map(|i| i as usize) }
            .apply();
    }
    fn rescale(&mut self, unit: u64, old: i32, target: Capacity) {
        super::player_native::PlayerEdit::Capacity { unit, old, target }.apply();
    }
    fn hit_points(&mut self, unit: u64, value: i32) {
        super::eu_body::game::set_hit_points(unit, i64::from(value));
    }
}
/// `kAIKindHero`
const AI_KIND_HERO: u32 = 0x1b;
/// `kUnitTypeTeleporter`, `kUnitTypeTownCenter`, `kUnitTypeCapitol`, `kUnitTypeHouse`
const TYPE_TELEPORTER: u32 = 0x313;
const TYPE_TOWN_CENTER: u32 = 0x23;
const TYPE_CAPITOL: u32 = 0x29;
const TYPE_HOUSE: u32 = 0x25;
/// `kUnitCategoryGate`, `kUnitCategoryFortress`
const CATEGORY_GATE: u32 = 0x19;
pub(super) const CATEGORY_FORTRESS: i32 = 0x1d;
/// `kTechSettlement`, `kTechTownCenter`, `kTechCapitol`, `kTechNone`
const TECH_SETTLEMENT: i64 = 1028;
const TECH_TOWN_CENTER: i64 = 1025;
const TECH_CAPITOL: i64 = 1053;
const TECH_NONE: i32 = 100_000;
/// `kCivPowerExploration`, `kCivPowerSlavery`
const POWER_EXPLORATION: i32 = 0x2c;
const POWER_SLAVERY: i32 = 0x27;
/// `kUnitTypeCitizen`, `kUnitTypeFemaleCitizen`
const TYPE_CITIZEN: i64 = 0x20;
const TYPE_FEMALE_CITIZEN: i64 = 0x1e0;
/// a tech node's kind: a wonder
const NODE_KIND_WONDER: i32 = 4;
/// a tile x off the map
const OFF_MAP: i32 = -10000;

/// Resolve just one link of the player's unit list in the caller's arena.
/// Do not retain a cursor across host calls that can remove the next unit.
pub(crate) fn next_unit_in(world: &crate::World, player: u64, previous: u64) -> Option<u64> {
    let units = world.units();
    let next = if previous == 0 {
        let head = world.player_by_handle(player)?.objects.mFirstUnit.raw() as u64;
        units.id_of_handle(head)
    } else {
        units.get_by_handle(previous)?.rts.mNext
    };
    Some(units.handle_of_opt(next))
}

use crate::units::player_objects::EeRtsUnitBucket;

/// Resolve the head once, then follow generational links with no additional
/// world accesses. The following bucket can be linked directly to this one.
pub fn find_bucket_unit(units: &crate::world::unit::Units, bucket: EeRtsUnitBucket, wanted: u32) -> usize {
    let mut current = units.get_by_handle(bucket.first as u64);
    for _ in 0..bucket.count {
        let Some(unit) = current else { break };
        if unit.rts.mUnitID == wanted {
            return unit.as_handle() as usize;
        }
        current = unit.rts.mNext.and_then(|id| units.get(id));
    }
    0
}

/// Resolve the requested link and any bookkeeping fields in one borrowed arena.
/// No reference to a player or unit survives the next virtual call.
pub(crate) enum UnitQuery {
    Unit(u64),
    /// A saved ID may have no live bucket entry. Let the caller check
    /// alternate owners (such as the ghost list) in the same World.
    WorldId(u32),
    /// Require the bucket entry itself to be complex. Unlike ComplexById,
    /// this cast never follows the part's mComplexUnit link.
    WorldComplex(u32),
    #[cfg(not(test))]
    ComplexById(u32),
    Next {
        player: u64,
        previous: u64,
    },
    Pending {
        player: u64,
        index: usize,
    },
    Previous(u64),
    ById {
        player: u64,
        id: u32,
    },
}

impl UnitQuery {
    pub(crate) fn resolve(&self, world: &crate::World) -> Option<u64> {
        let units = world.units();
        match *self {
            Self::Unit(handle) => Some(handle),
            Self::WorldId(id) => Some(super::uu_cases::world_unit_in(world, id)),
            Self::WorldComplex(id) => {
                let handle = super::uu_cases::world_unit_in(world, id);
                let kind = units.get_by_handle(handle)?.rts.mObjectKind.mValue;
                (super::kinds::object_kinds_of(kind) & super::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0).then_some(handle)
            }
            #[cfg(not(test))]
            Self::ComplexById(id) => {
                let unit = units.get_by_handle(super::uu_cases::world_unit_in(world, id))?;
                Some(units.get(unit.unit.mComplexUnit?)?.as_handle())
            }
            Self::Next { player, previous } => next_unit_in(world, player, previous),
            Self::Pending { player, index } => pending_at(world.player_by_handle(player)?, index),
            Self::Previous(handle) => Some(units.handle_of_opt(units.get_by_handle(handle)?.rts.mPrevious)),
            Self::ById { player, id } => {
                let slot = world.player_by_handle(player)?.buckets[id as usize & 0x7f];
                Some(find_bucket_unit(units, slot, id) as u64)
            }
        }
    }

    #[allow(dead_code)]
    pub(crate) fn read_in<R>(self, world: &crate::World, project: impl FnOnce(&crate::World, u64) -> R) -> Option<R> {
        self.resolve(world).map(|handle| project(world, handle))
    }

    pub(crate) fn read<R>(self, project: impl FnOnce(&crate::World, u64) -> R) -> Option<R> {
        crate::world::game_hooks::try_with_world(|world| self.read_in(world, project))?
    }

    /// Resolve the owner, current viewer and live group under the same read.
    /// Queue panel notifications only after the group borrow is gone.
    #[cfg(not(test))]
    pub(crate) fn selected_panel_owner(self) -> Option<std::sync::Arc<crate::world::game_hooks::SharedWorld>> {
        self.selected_panel_for(0)
    }

    /// Loading cargo also affects a selected passenger in the same active group.
    #[cfg(not(test))]
    pub(super) fn selected_panel_for(
        self,
        passenger: u64,
    ) -> Option<std::sync::Arc<crate::world::game_hooks::SharedWorld>> {
        self.read(|world, unit| {
            let local = crate::world::WorldView::from_world(world)?.current_player()?.handle();
            let owner = world.units().get_by_handle(unit)?.rts.mPlayer?;
            if world.player_handle(owner) != local {
                return None;
            }
            let group = world.player_by_handle(local)?.objects.mActiveGroup.raw();
            let members = &world.groups().get_raw(group as u64)?.units;
            (members.contains(&unit) || (passenger != 0 && members.contains(&passenger))).then(|| world.shared.clone())
        })
        .flatten()
    }

    pub(super) fn bookkeeping(self) -> Option<(u64, EeUnitsPlayerUnit)> {
        self.read(unit_record).flatten()
    }
}

pub(super) fn counts_death(world: &crate::World, unit: u64) -> bool {
    crate::world::UnitView::from_world_handle(world, unit)
        .and_then(|u| u.complex_unit_in(world))
        .is_some_and(|complex| crate::app::active::swap_kind(world, complex.handle()) != 3)
}

fn unit_record(world: &crate::World, unit: u64) -> Option<(u64, EeUnitsPlayerUnit)> {
    (unit != 0).then(|| (unit, crate::units::player_views::unit_info(world, unit)))
}

/// Look up the player's unit in an existing simulation snapshot.
pub fn player_unit_in(world: &crate::World, player: u64, id: u32) -> Option<&crate::world::unit::Unit> {
    let handle = UnitQuery::ById { player, id }.resolve(world)?;
    world.units().get_by_handle(handle)
}

/// Resolve the exact player-local bucket, not a global ID mapping that could refer to another reload.
pub fn player_unit(player: u64, id: u32) -> u64 {
    UnitQuery::ById { player, id }.read(|_, h| h).unwrap_or(0)
}

pub fn next(player: u64, previous: u64) -> u64 {
    UnitQuery::Next { player, previous }.read(|_, h| h).unwrap_or(0)
}

fn pending_at(player: &crate::world::Player, index: usize) -> Option<u64> {
    player.lists.as_deref()?[crate::units::player_lists::PlayerList::Pending].get(index).copied()
}

pub fn pending_unit(world: &crate::World, player: u64, index: usize) -> Option<u64> {
    UnitQuery::Pending { player, index }.resolve(world)
}

/// Loading a unit's media may have replaced or removed it. Queue the
/// entry currently at that index, without holding a borrow over the load.
pub struct EditorPending {
    pub player: u64,
    pub index: usize,
}

impl EditorPending {
    pub fn queue_in(self, w: &mut crate::World) {
        if let Some(unit) = pending_unit(w, self.player, self.index) {
            super::placement::Change::Queue(0).apply_in(w, unit);
        }
    }
}

/// Each placement can append to the player's list. Keep only its owner
/// and position between callbacks, never the list or a world borrow.
pub struct PendingPlacements {
    player: u64,
    index: usize,
}

#[derive(Debug, PartialEq)]
struct PendingPlacement {
    unit: u64,
    linked: bool,
}

impl PendingPlacements {
    pub fn new(player: u64) -> Self {
        Self { player, index: 0 }
    }

    /// Update tiles on the supplied map and retain each queued unit. Stop
    /// before queuing any linked unit that needs area effects. The caller
    /// runs those effects and queues that unit before resuming the walk.
    pub fn queue_in(&mut self, w: &mut crate::World, map: u64, effects: bool) -> Option<u64> {
        while let Some(next) = self.next_in(w, map) {
            if effects && next.linked {
                return Some(next.unit);
            }
            super::placement::Change::Queue(0).apply_in(w, next.unit);
        }
        None
    }

    fn next_in(&mut self, w: &mut crate::World, map: u64) -> Option<PendingPlacement> {
        use crate::units::player_lists::PlayerList;
        let lists = w.player_by_handle(self.player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
        let unit = *lists[PlayerList::Pending].get(self.index)?;
        let placement = update_tile_in(w, unit, map);
        self.index += 1;
        Some(placement)
    }
}

/// Terrain projection, tile coordinates, and the tile link belong to the
/// same map. The camera object never needs the editor's scratch registers.
struct CameraPlacement {
    unit: u64,
    map: u64,
    point: ee_base::math::types::Ge3DPoint,
}

impl CameraPlacement {
    fn place(self, w: &mut crate::World) {
        let (x, y) = w.map_by_handle(self.map).expect("editor map").terrain.closest_tile_to_point(self.point);
        let fields = &mut w.units_mut().get_by_handle_mut(self.unit).expect("editor camera").rts;
        fields.mTileX = x;
        fields.mTileY = y;
        update_tile_in(w, self.unit, self.map);
    }
}

#[cfg(not(test))]
pub fn place_editor_camera(world: &mut crate::World, unit: u64, map: u64, point: ee_base::math::types::Ge3DPoint) {
    CameraPlacement { unit, map, point }.place(world);
}

fn update_tile_in(w: &mut crate::World, unit: u64, map: u64) -> PendingPlacement {
    const OFF_MAP: i32 = -10000;
    let u = w.units().get_by_handle(unit).expect("live unit");
    let (x, y) = (u.rts.mTileX, u.rts.mTileY);
    let off_map = x == OFF_MAP || y == OFF_MAP;
    let found =
        !off_map && w.map_by_handle(map).and_then(|m| m.tile(i64::from(x as u32), i64::from(y as u32))).is_some();
    let fields = &mut w.units_mut().get_by_handle_mut(unit).expect("live unit").rts;
    fields.mTile = found.then(|| crate::ids::TilePos::new(x as u16, y as u16));
    if !off_map && !found {
        fields.mTileX = OFF_MAP;
        fields.mTileY = OFF_MAP;
    }
    PendingPlacement { unit, linked: crate::ids::TileNodeHandle::opt_raw(fields.mTileNode) as usize != 0 }
}

/// A repair can replace the next link. Fetch it only when that unit's repair is complete.
#[cfg(not(test))]
pub(crate) fn repair_pointers(player: u64, version: (u32, u32)) {
    let mut unit = next(player, 0);
    while unit != 0 {
        crate::units::unit_calls::shims::repair_pointers(unit as usize, version.0, version.1);
        unit = next(player, unit);
    }
}

/// KillUnit records every forced kill and queues an ordinary kill once. Resolve
/// both records in one world so deletion cannot leave an orphan queue entry.
#[cfg(not(test))]
pub fn kill_unit(player: impl Into<Roster>, unit: u64, force: bool) {
    crate::units::player_native::PlayerEdit::Kill { player: player.into(), unit, force }.apply();
}

pub(crate) fn queue_kill_in(world: &mut crate::World, player: impl Into<Roster>, unit: u64, force: bool) -> Option<()> {
    use crate::units::player_lists::PlayerList;
    let player = player.into().resolve(world);
    let pl = world.player_by_handle(player)?;
    pl.lists.as_deref()?;
    let fields = &mut world.units_mut().get_by_handle_mut(unit)?.rts;
    if !fields.mIsQueuedForDelete || force {
        fields.mIsQueuedForDelete = true;
        world.player_by_handle_mut(player)?.lists.as_deref_mut()?[PlayerList::Killed].push(unit);
    }
    Some(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PendingPass {
    Add { release: bool },
    Release,
}

/// Re-read the next pending entry after every callback. Unit creation and
/// dereferencing may both append to the list. Empty queues, common on
/// physics ticks, need only one player lookup for both groups and units.
fn visit_pending(player: u64, mut pass: PendingPass, mut visit: impl FnMut(PendingPass, u64)) {
    let mut index = 0;
    while let Some(unit) = super::player::with_player_mut(player, |pl| loop {
        if index == 0 {
            if let Some(groups) = pl.group_lists.as_mut() {
                match pass {
                    PendingPass::Add { .. } => groups.start_pending(),
                    PendingPass::Release => groups.pending.clear(),
                }
            }
        }
        if let Some(unit) = pending_at(pl, index) {
            return Some(unit);
        }
        match pass {
            PendingPass::Add { release: true } => {
                pass = PendingPass::Release;
                index = 0;
            }
            PendingPass::Add { release: false } => return None,
            PendingPass::Release => {
                if let Some(lists) = pl.lists.as_deref_mut() {
                    lists[super::player_lists::PlayerList::Pending].clear();
                }
                return None;
            }
        }
    })
    .flatten()
    {
        visit(pass, unit);
        index += 1;
    }
}

#[cfg(not(test))]
pub fn add_pending_units(player: u64, keep_id: bool, release: bool) {
    visit_pending(player, PendingPass::Add { release }, |pass, unit| match pass {
        PendingPass::Add { .. } => {
            if let Some(refs) = crate::units::player::refs_of(player) {
                super::player::with_ref(&refs, |p| p.add_unit(unit, keep_id));
            }
        }
        PendingPass::Release => crate::units::unit_calls::shims::dereference(unit as usize),
    });
}

#[cfg(not(test))]
pub fn release_pending_units(player: u64) {
    visit_pending(player, PendingPass::Release, |_, unit| crate::units::unit_calls::shims::dereference(unit as usize));
}

/// RTSPlayer::GetChecksum writes the name before the two fixed tags.
pub(super) fn checksum(pl: &crate::world::Player, out: &mut ee_base::error::checksum::EeErrorChecksum) {
    let fields = &pl.rts;
    let value = fields.mPlayerID.wrapping_mul(10).wrapping_add(fields.mUnitCount).wrapping_add(fields.mNextUniqueID);
    let name = &pl.names.mName;
    out.add_wide((!name.is_null()).then(|| name.bytes()), name.checksum());
    out.add(b"RTSPlayer-HashChecksum", 0);
    out.add(b"RTSPlayer", value);
}

/// Resolve the header slot or staged player, then follow generational links
/// in the same world. No borrowed unit escapes into the next callback.
#[derive(Clone, Copy)]
pub enum Roster {
    Current,
    /// Follow the unit's player slot at the point of the query or edit.
    OwnerOf(u64),
    Player(u64),
    Slot(usize),
}

struct UnitList {
    source: Roster,
    complex: bool,
}

impl super::player::PlayerQuery for UnitList {
    type Output = Vec<u64>;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        let player = match self.source {
            Roster::Current => crate::world::WorldView::from_world(w).and_then(|w| w.current_player()),
            Roster::Player(_) | Roster::OwnerOf(_) => {
                w.player_by_handle(self.source.resolve(w)).map(crate::world::PlayerView::from_player)
            }
            Roster::Slot(slot) => crate::world::WorldView::from_world(w).and_then(|header| header.player(slot)),
        };
        let Some(player) = player else { return Vec::new() };
        player
            .units_in(w)
            .map(|u| if self.complex { u.complex_unit_handle_in(w) } else { u.handle() })
            .filter(|&x| x != 0)
            .collect()
    }
}

impl From<u64> for Roster {
    fn from(player: u64) -> Self {
        Self::Player(player)
    }
}

impl Roster {
    /// Resolve the published header first. A staged player can occupy the
    /// header slot while the installed arena still refers to another player.
    pub(crate) fn resolve(self, world: &crate::World) -> u64 {
        match self {
            Self::Current => {
                crate::world::WorldView::from_world(world).and_then(|w| w.current_player()).map_or(0, |p| p.handle())
            }
            Self::Player(handle) => handle,
            Self::OwnerOf(unit) => {
                world.units().get_by_handle(unit).and_then(|u| u.rts.mPlayer).map_or(0, |id| world.player_handle(id))
            }
            Self::Slot(index) => crate::world::WorldView::from_world(world)
                .and_then(|header| header.player(index))
                .map_or(0, |p| p.handle()),
        }
    }

    pub fn handles_in(self, world: &crate::World, complex: bool) -> Vec<u64> {
        use super::player::PlayerQuery;
        UnitList { source: self, complex }.query_in(world, 0)
    }

    pub fn handles(self, complex: bool) -> Vec<u64> {
        use super::player::PlayerQuery;
        UnitList { source: self, complex }.query(0)
    }
}

/// Use the exact handles from the requested world. A staged player can
/// already be in the game roster before it is installed in its final slot.
struct ActivePopulation<'a>(&'a [u64]);
impl super::player::PlayerQuery for ActivePopulation<'_> {
    type Output = u32;
    fn read(self, w: &crate::World, _: u64) -> u32 {
        self.0.iter().filter_map(|&handle| w.player_by_handle(handle)).filter(|p| p.is_active()).count() as u32
    }
}

pub fn active_player_count(players: &[u64]) -> u32 {
    use super::player::PlayerQuery;
    ActivePopulation(players).query(0)
}

#[derive(Default)]
struct Population {
    units: i32,
    end_of_game: i32,
    vital_buildings: i32,
}
impl Population {
    fn count(&mut self, u: &EeUnitsPlayerUnit, fortress: bool) {
        if u.hit_points <= 0 {
            return;
        }
        if !fortress {
            self.units = self.units.wrapping_add(u.population);
        }
        if u.vital && u.first_part && (!u.land_building || u.built) {
            self.end_of_game = self.end_of_game.wrapping_add(1);
        }
        if u.land_building && u.vital {
            self.vital_buildings = self.vital_buildings.wrapping_add(1);
        }
    }
    fn save(self, s: &mut EeUnitsPlayerSaved) {
        s.mPopulationCount = self.units;
        s.mEndOfGameCount = self.end_of_game;
        s.mNumVitalBuildings = self.vital_buildings;
    }
}

/// Unfinished complex buildings still cost population, but have no
/// wonder or vital-building removal work. A simple unit has complex ID 0.
struct TakePopulation {
    player: u64,
    unit: u64,
}

impl TakePopulation {
    fn debit(saved: &mut EeUnitsPlayerSaved, u: &EeUnitsPlayerUnit) -> Option<u64> {
        saved.mPopulationCount = saved.mPopulationCount.wrapping_sub(u.population);
        if u.land_building && u.complex != 0 && !u.built {
            return None;
        }
        if u.vital && (u.complex == 0 || u.first_part) {
            saved.mEndOfGameCount = saved.mEndOfGameCount.wrapping_sub(1);
        }
        Some(u.complex)
    }
}

impl PlayerMutation for TakePopulation {
    type Output = Option<u64>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let info = super::player_views::unit_info(world, self.unit);
        let owner = world.player_by_handle_mut(self.player).expect("unit owner");
        Self::debit(&mut owner.saved, &info)
    }
}

#[derive(Debug, Default, PartialEq)]
struct HeroCounts {
    living: i32,
    in_production: i32,
    teleporters: i32,
}

impl HeroCounts {
    fn add(&mut self, unit_type: u32, ai_kind: u32, orders: impl Iterator<Item = bool>) {
        self.living = self.living.wrapping_add(i32::from(ai_kind == AI_KIND_HERO));
        self.teleporters = self.teleporters.wrapping_add(i32::from(unit_type == TYPE_TELEPORTER));
        for hero in orders {
            self.in_production = self.in_production.wrapping_add(i32::from(hero));
        }
    }
}

struct RecountHeroes(u64);
impl PlayerMutation for RecountHeroes {
    type Output = ();
    fn apply_in(self, w: &mut crate::World) {
        let counts = HeroCounts::scan(w, self.0);
        counts.save(&mut w.player_by_handle_mut(self.0).expect("roster player").fields);
    }
}

impl HeroCounts {
    fn save(self, f: &mut EeUnitsPlayerFields) {
        f.mNumHeroes = self.living;
        f.mNumHeroesInProduction = self.in_production;
        f.mNumTeleporters = self.teleporters;
    }

    fn scan(w: &crate::World, player: u64) -> Self {
        use super::player::PlayerQuery;
        let mut counts = HeroCounts::default();
        let Some(owner) = w.player_by_handle(player) else {
            return counts;
        };
        let tree = owner.objects.mTechnologies;
        let store = w.tech();
        let makes_hero = |tech: i32| {
            let Some(node) = tree.and_then(|id| store.tree_get(id, tech)).and_then(|id| store.node_data(id)) else {
                return false;
            };
            let class = node.fields.mUnitClass as i64;
            class > 0 && super::player_upgrades::ClassAt(class as usize).read(w, player).is_some_and(|c| c.hero)
        };
        for source in crate::world::PlayerView::from_player(owner).units_in(w) {
            let Some(unit) = source.complex_unit_in(w) else {
                continue;
            };
            if unit.hit_points() <= 0 {
                continue;
            }
            let fields = unit.complex_fields();
            let current = fields.mCurrentResearch as i32;
            let orders = std::iter::once(current)
                .filter(|&id| id != TECH_NONE)
                .chain(fields.mBuildQueue.iter().rev().map(|entry| entry.mTechnology));
            counts.add(
                source.class_in(w).map_or(0, |c| c.unit_type() as u32),
                unit.class_in(w).map_or(0, |c| c.ai_kind() as u32),
                orders.map(makes_hero),
            );
        }
        counts
    }
}

/// The limit has already been published. Population reads no host data
/// and calls no player methods, so the whole roster can be recounted in
/// slot order without releasing the world between a scan and its writes.
struct RecountRoster<'a>(&'a [u64]);

impl PlayerMutation for RecountRoster<'_> {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        for &handle in self.0 {
            if handle != 0 {
                let count = Population::scan(world, handle);
                let player = world.player_by_handle_mut(handle).expect("roster player");
                count.save(&mut player.saved);
            }
        }
    }
}

#[cfg(not(test))]
pub fn recount_roster(players: &[u64]) {
    if players.iter().any(|&p| p != 0) {
        RecountRoster(players).apply();
    }
}

impl Population {
    fn scan(w: &crate::World, player: u64) -> Self {
        let mut result = Population::default();
        let Some(p) = w.player_by_handle(player) else {
            return result;
        };
        if p.objects.mLastUnit.raw() == 0 {
            return result;
        }
        let units = w.units();
        let mut link = units.id_of_handle(p.objects.mFirstUnit.raw() as u64);
        // As in NextComplexUnit, skip non-complex units and continue from
        // the resolved complex unit, which can differ from the source.
        while let Some(unit) = link.and_then(|id| units.get(id)) {
            let Some(complex) = unit.unit.mComplexUnit.and_then(|id| units.get(id)) else {
                link = unit.rts.mNext;
                continue;
            };
            link = complex.rts.mNext;
            let info = crate::units::player_views::unit_info(w, complex.as_handle());
            let fortress = info.container != 0
                && units
                    .get_by_handle(info.container)
                    .and_then(|u| w.class(u.unit.mUnitClass?))
                    .is_some_and(|class| class.fields.mCategory as i32 == CATEGORY_FORTRESS);
            result.count(&info, fortress);
        }
        result
    }
}

pub(super) struct ImprovedUnits(pub u32);
impl super::player::PlayerQuery for ImprovedUnits {
    type Output = Vec<(u64, EeUnitsPlayerUnit)>;
    fn read(self, w: &crate::World, player: u64) -> Self::Output {
        let Some(p) = w.player_by_handle(player) else { return Vec::new() };
        crate::world::PlayerView::from_player(p)
            .units_in(w)
            .map(|u| (u.handle(), crate::units::player_views::unit_info(w, u.handle())))
            .filter(|(_, info)| info.unit_type == self.0)
            .collect()
    }
}

impl<'a, H: PlayerHost + ?Sized> Player<'a, H> {
    /// unit `unit`'s record now
    fn unit(&mut self, unit: u64) -> EeUnitsPlayerUnit {
        self.h.unit_info(unit)
    }
    pub(crate) fn saved_ref<R>(&mut self, f: impl FnOnce(&EeUnitsPlayerSaved) -> R) -> R {
        match &self.backing {
            crate::units::player::PlayerBacking::World(handle) => {
                crate::units::player::with_player(*handle, |pl| f(&pl.saved))
                    .expect("player_units: player handle not in World")
            }
            #[cfg(test)]
            crate::units::player::PlayerBacking::Test { saved, .. } => f(&saved.borrow()),
            #[cfg(not(test))]
            crate::units::player::PlayerBacking::_Marker(_) => unreachable!(),
        }
    }
    pub(crate) fn saved_mut<R>(&mut self, f: impl FnOnce(&mut EeUnitsPlayerSaved) -> R) -> R {
        match &self.backing {
            crate::units::player::PlayerBacking::World(handle) => {
                crate::units::player::with_player_mut(*handle, |pl| f(&mut pl.saved))
                    .expect("player_units: player handle not in World")
            }
            #[cfg(test)]
            crate::units::player::PlayerBacking::Test { saved, .. } => f(&mut saved.borrow_mut()),
            #[cfg(not(test))]
            crate::units::player::PlayerBacking::_Marker(_) => unreachable!(),
        }
    }
    pub(crate) fn fields_mut<R>(&mut self, f: impl FnOnce(&mut EeUnitsPlayerFields) -> R) -> R {
        match &self.backing {
            crate::units::player::PlayerBacking::World(handle) => {
                crate::units::player::with_player_mut(*handle, |pl| f(&mut pl.fields))
                    .expect("player_units: player handle not in World")
            }
            #[cfg(test)]
            crate::units::player::PlayerBacking::Test { fields, .. } => f(&mut fields.borrow_mut()),
            #[cfg(not(test))]
            crate::units::player::PlayerBacking::_Marker(_) => unreachable!(),
        }
    }
    pub(crate) fn wonders<R>(&mut self, f: impl FnOnce(&mut EeUnitsPlayerWonders) -> R) -> R {
        self.fields_mut(|fl| f(&mut fl.mWonderState))
    }
    /// the exploration power's pulse at a new town center or capitol
    fn exploration_pulse(&mut self, unit: u64, unit_type: u32) {
        if self.h.civ_power(POWER_EXPLORATION) && (unit_type == TYPE_TOWN_CENTER || unit_type == TYPE_CAPITOL) {
            self.h.changes().pulse(unit);
        }
    }
    fn is_wonder_node(&mut self, node: u64) -> bool {
        node != 0 && self.h.node_info(node).kind == NODE_KIND_WONDER
    }

    /// `EEPlayer::AddUnit`: the population, `RTSPlayer::AddUnit`, the activation, the unit's technology made
    /// available for a moment (researched when the unit is built), `UnitPlaced`, the vital units, the capitols (the
    /// first one allows the settlement or town center and no further capitol) and the dead units' statistic.
    pub fn add_unit(&mut self, x: u64, keep_id: bool) {
        #[cfg(not(test))]
        {
            let super::player::PlayerBacking::World(player) = &self.backing else { unreachable!() };
            super::player_roster::add_unit(*player, x, keep_id);
        }
        #[cfg(test)]
        let complex = {
            let u = self.unit(x);
            self.saved_mut(|s| s.mPopulationCount = s.mPopulationCount.wrapping_add(u.population));
            self.h.changes().register(x, keep_id);
            u.complex
        };
        #[cfg(test)]
        if complex != 0 && self.unit(complex).starts_active() {
            self.h.changes().activate(complex);
        }
        let tech = self.unit(x).technology;
        let node = self.h.node(tech);
        let was_unavailable = node != 0 && !self.h.availability_flag(node);
        self.h.set_available(tech, true);
        let u = self.unit(x);
        if u.complex != 0 && u.built && self.h.player_count() > 0 {
            self.h.research(tech);
        }
        if was_unavailable {
            self.h.set_available(tech, false);
        }
        self.h.changes().placed(x);
        let u = self.unit(x);
        if !u.land_building && u.vital && (u.complex == 0 || u.first_part) {
            self.saved_mut(|s| s.mEndOfGameCount = s.mEndOfGameCount.wrapping_add(1));
        }
        if self.h.citizen_contains(u.unit_type) {
            let capitols = self.saved_mut(|s| {
                s.mNumCapitols = s.mNumCapitols.wrapping_add(1);
                s.mNumCapitols
            });
            if capitols == 1 && !self.h.play_state().shutdown {
                self.h.refresh_group();
                if self.h.obsolete(TECH_SETTLEMENT) {
                    self.h.allow(TECH_TOWN_CENTER, true);
                } else {
                    self.h.allow(TECH_SETTLEMENT, true);
                    self.h.allow(TECH_TOWN_CENTER, false);
                }
                self.h.allow(TECH_CAPITOL, false);
            }
        }
        if self.h.counts_death(x) {
            self.h.changes().reset_deaths(x);
        }
    }

    /// `EEPlayer::UnitPlaced` (outside a load, on the game screen): the heroes and teleporters, the town and the
    /// herd, the exploration pulse, the walls.
    pub fn unit_placed(&mut self, x: u64) {
        let state = self.h.play_state();
        if state.loading || !state.game_screen {
            return;
        }
        let u = self.unit(x);
        if u.complex != 0 {
            if u.ai_kind == AI_KIND_HERO {
                self.fields_mut(|f| f.mNumHeroes = f.mNumHeroes.wrapping_add(1));
            }
            if u.unit_type == TYPE_TELEPORTER {
                self.fields_mut(|f| f.mNumTeleporters = f.mNumTeleporters.wrapping_add(1));
            }
            if !self.h.foundation(x) {
                self.h.changes().join_town(u.complex);
            }
            self.h.changes().join_herd(u.complex);
            let unit_type = self.unit(x).unit_type;
            self.exploration_pulse(x, unit_type);
        }
        if !self.h.foundation(x) {
            let u = self.unit(x);
            if u.blocks_tile || u.category == CATEGORY_GATE {
                self.h.changes().wall(x, false);
            }
        }
    }

    /// `EEPlayer::UnitTaken`: the game log (unless swapped), the population, the vital units, the wonder, the vital
    /// buildings, the town, the herd, the heroes and teleporters, the construction site, the capitols (the last one
    /// allows a capitol again), the houses' area effects, the walls and the forest.
    pub fn unit_taken(&mut self, x: u64, swapped: bool) {
        if !swapped {
            self.h.changes().lost(x);
        }
        use super::player::PlayerBacking;
        let removed = match &self.backing {
            PlayerBacking::World(player) => TakePopulation { player: *player, unit: x }.apply(),
            #[cfg(test)]
            PlayerBacking::Test { .. } => {
                let u = self.unit(x);
                self.saved_mut(|s| TakePopulation::debit(s, &u))
            }
            #[cfg(not(test))]
            PlayerBacking::_Marker(_) => unreachable!(),
        };
        if let Some(complex) = removed {
            let node = self.h.unit_node(x);
            if self.is_wonder_node(node) && complex != 0 {
                self.remove_wonder(complex);
            }
            let u = self.unit(x);
            if u.land_building && u.vital {
                let left = self.saved_mut(|s| {
                    s.mNumVitalBuildings = s.mNumVitalBuildings.wrapping_sub(1);
                    s.mNumVitalBuildings
                });
                if left == 0 {
                    self.h.changes().camouflage(false);
                }
            }
        }
        let u = self.unit(x);
        if u.complex != 0 && !self.h.play_state().clearing {
            self.h.changes().leave_town(u.complex);
        }
        let u = self.unit(x);
        if u.complex != 0 {
            self.h.changes().leave_herd(u.complex);
        }
        let u = self.unit(x);
        if u.complex != 0 && self.unit(u.complex).ai_kind == AI_KIND_HERO {
            self.fields_mut(|f| {
                if f.mNumHeroes > 0 {
                    f.mNumHeroes -= 1;
                }
            });
        }
        if u.unit_type == TYPE_TELEPORTER {
            self.fields_mut(|f| f.mNumTeleporters = f.mNumTeleporters.wrapping_sub(1));
        }
        if u.wall && u.on_tile && u.complex != 0 && !u.built {
            self.h.changes().remove_site(u.complex);
        }
        let u = self.unit(x);
        if self.h.citizen_contains(u.unit_type) {
            let capitols = self.saved_mut(|s| {
                s.mNumCapitols = s.mNumCapitols.wrapping_sub(1);
                s.mNumCapitols
            });
            if capitols == 0 {
                if self.h.play_state().interface {
                    self.h.refresh_group();
                }
                self.h.allow(TECH_CAPITOL, true);
                if self.h.obsolete(TECH_SETTLEMENT) {
                    self.h.allow(TECH_TOWN_CENTER, false);
                } else {
                    self.h.allow(TECH_SETTLEMENT, false);
                }
            }
        }
        let u = self.unit(x);
        if u.unit_type == TYPE_HOUSE {
            self.h.changes().recompute();
        }
        let u = self.unit(x);
        if !(!self.h.play_state().clearing && (u.blocks_tile || u.category == CATEGORY_GATE)) {
            return;
        }
        self.h.changes().wall(x, true);
        if !self.unit(x).tree || !self.h.play_state().game_screen {
            return;
        }
        self.h.changes().remove_tree(x);
    }

    /// `EEPlayer::UnitCompleted`: the owner's wonder, the vital
    /// units and buildings, the exploration pulse, the footprint, the houses' area effects, a wall's construction
    /// site, then (outside a load, on the game screen) the town and the walls.
    pub fn unit_completed(&mut self, c: u64) {
        let tech = self.unit(c).technology;
        let node = self.h.node(tech);
        if self.is_wonder_node(node) {
            self.h.changes().register_wonder(c);
        }
        let u = self.unit(c);
        let mut unit_type = u.unit_type;
        if u.land_building && u.vital {
            let count = self.saved_mut(|s| {
                if u.first_part {
                    s.mEndOfGameCount = s.mEndOfGameCount.wrapping_add(1);
                }
                s.mNumVitalBuildings = s.mNumVitalBuildings.wrapping_add(1);
                s.mNumVitalBuildings
            });
            if count == 1 {
                self.h.changes().camouflage(true);
                unit_type = self.unit(c).unit_type;
            }
        }
        self.exploration_pulse(c, unit_type);
        self.h.changes().clear_footprint(c);
        if self.unit(c).unit_type == TYPE_HOUSE {
            self.h.changes().recompute();
        }
        if self.unit(c).wall {
            self.h.changes().remove_site(c);
        }
        let state = self.h.play_state();
        if state.loading || !state.game_screen {
            return;
        }
        self.h.changes().join_town(c);
        let u = self.unit(c);
        if u.blocks_tile || u.category == CATEGORY_GATE {
            self.h.changes().wall(c, u.category == CATEGORY_GATE);
        }
    }

    /// `EEPlayer::RecountPopulation`: over the living complex units, the population (but the units in a fortress),
    /// the end-of-game count (the first parts of the vital units, the buildings built) and the vital buildings.
    pub fn recount_population(&mut self) {
        use super::player::PlayerBacking;
        match &self.backing {
            PlayerBacking::World(handle) => RecountRoster(std::slice::from_ref(handle)).apply(),
            #[cfg(test)]
            PlayerBacking::Test { .. } => {
                let mut result = Population::default();
                let mut unit = self.h.next_complex(0);
                while unit != 0 {
                    let info = self.unit(unit);
                    let fortress = info.hit_points > 0
                        && info.container != 0
                        && self.h.container_category(info.container) == CATEGORY_FORTRESS;
                    result.count(&info, fortress);
                    unit = self.h.next_complex(unit);
                }
                self.saved_mut(|s| result.save(s));
            }
            #[cfg(not(test))]
            PlayerBacking::_Marker(_) => unreachable!(),
        }
    }

    /// The player's tree and all production queues are read-only during
    /// this scan. Publish all three counts together in the same world edit.
    pub fn recount_heroes_and_teleporters(&mut self) {
        use super::player::PlayerBacking;
        match &self.backing {
            PlayerBacking::World(handle) => RecountHeroes(*handle).apply(),
            #[cfg(test)]
            PlayerBacking::Test { .. } => {
                let mut counts = HeroCounts::default();
                let mut previous = 0;
                while let Some((x, u)) = self.h.next_unit_info(previous) {
                    previous = x;
                    if u.complex == 0 {
                        continue;
                    }
                    let c = self.unit(u.complex);
                    if c.hit_points <= 0 {
                        continue;
                    }
                    let orders = (c.current_research != TECH_NONE)
                        .then_some(None)
                        .into_iter()
                        .chain((0..c.build_queue).rev().map(|i| Some(i as usize)));
                    counts.add(
                        u.unit_type,
                        c.ai_kind,
                        orders.map(|index| {
                            let tech =
                                index.map_or_else(|| c.current_research, |index| self.h.queue_tech(u.complex, index));
                            let node = self.h.node(tech);
                            if node == 0 {
                                return false;
                            }
                            let class = self.h.node_info(node).unit_class;
                            class > 0 && self.h.class(class).is_some_and(|c| c.hero)
                        }),
                    );
                }
                self.fields_mut(|f| counts.save(f));
            }
            #[cfg(not(test))]
            PlayerBacking::_Marker(_) => unreachable!(),
        }
    }

    /// `EEPlayer::GetTotalPopulation`: the population, with `pending` the pending units', with `garrisoned` the
    /// units in a fortress.
    pub fn total_population(&mut self, pending: bool, garrisoned: bool) -> i32 {
        use super::player::{PlayerBacking, PlayerQuery};
        match &self.backing {
            PlayerBacking::World(handle) => super::player_views::TotalPopulation { pending, garrisoned }.query(*handle),
            #[cfg(test)]
            PlayerBacking::Test { saved, .. } => {
                let mut result = saved.borrow().mPopulationCount;
                if pending {
                    result = result.wrapping_add(self.h.pending_population());
                }
                if garrisoned {
                    let mut previous = 0;
                    while let Some((x, u)) = self.h.next_unit_info(previous) {
                        previous = x;
                        if u.complex != 0
                            && u.container != 0
                            && self.h.container_category(u.container) == CATEGORY_FORTRESS
                        {
                            result = result.wrapping_add(u.population);
                        }
                    }
                }
                result
            }
            #[cfg(not(test))]
            PlayerBacking::_Marker(_) => unreachable!(),
        }
    }

    /// `EEPlayer::GetNumHeroes`: the living heroes and/or those in production.
    pub fn num_heroes(&mut self, living: bool, in_production: bool) -> i32 {
        let (num_heroes, num_in_production) = self.fields_ref(|f| (f.mNumHeroes, f.mNumHeroesInProduction));
        let mut result = 0;
        if living {
            result = num_heroes;
        }
        if in_production {
            result = result.wrapping_add(num_in_production);
        }
        result
    }

    /// `EEPlayer::AddWonder`: the wonder listed (its timer started) unless loading; the first of its type grants its
    /// power.
    pub fn add_wonder(&mut self, x: u64, loading: bool) {
        if !loading {
            self.h.changes().wonder(x, true);
        }
        let unit_type = self.unit(x).unit_type as i32;
        let first = self.wonders(|w| match w.counts.get_mut(&unit_type) {
            None => {
                w.counts.insert(unit_type, 1);
                true
            }
            Some(n) => {
                *n = n.wrapping_add(1);
                false
            }
        });
        if first {
            self.add_wonder_power(x);
        }
    }

    /// `EEPlayer::RemoveWonder`: the wonder off the list; the last of its type takes its power away. (A type never
    /// counted goes to -1 and stays, as `operator[]`'s did.)
    pub fn remove_wonder(&mut self, x: u64) {
        self.h.changes().wonder(x, false);
        let unit_type = self.unit(x).unit_type as i32;
        let last = self.wonders(|w| {
            let n = w.counts.entry(unit_type).or_insert(0);
            *n = n.wrapping_sub(1);
            *n == 0
        });
        if last {
            self.remove_wonder_power(x);
            self.wonders(|w| w.counts.remove(&unit_type));
        }
    }

    fn take_power(&mut self, power: i32) {
        self.wonders(|w| {
            if let Some(i) = w.powers.iter().position(|&p| p == power) {
                w.powers.remove(i);
            }
        });
    }

    /// the hit point bonus of a wonder over its unit set's upgrades: `(factor + 1) * amount`, negated to take it away
    fn wonder_hit_points(&mut self, set: i32, take: bool) {
        let mut i = 0;
        while let Some(kind) = self.h.upgrade_type(i) {
            if let Some(ty) = kind.filter(|t| self.h.set_contains(set, *t)) {
                let (factor, bonus) = self.h.wonder_factors(ty.into());
                let value = (factor + 1.) * bonus;
                self.h.upgrade_hit_points(i, if take { -value } else { value });
            }
            i += 1;
        }
    }

    /// each other player this player is at war with (stance 1), in id order from 1, shares its sight (`add`) or stops
    fn sight_sharers(&mut self, add: bool) {
        let me = self.h.player_id();
        let mut p = 1;
        while p < self.h.player_count() {
            let enemy = usize::try_from(p).ok().and_then(|q| self.saved_ref(|s| s.mEnemies.get(q).copied()));
            if p != me {
                let player = self.h.player_at(p);
                if player != 0 && enemy == Some(1) {
                    self.h.request_sharing(player, add);
                }
            }
            p += 1;
        }
    }

    /// `EEPlayer::AddWonderPower`: by the class's wonder bonus, area conversion (1), the unit set's hit points (2),
    /// power 3, the population share (4, the world's share bonus taken off and given again around it), the
    /// enemies' sight (5: each enemy shares its buildings' sight with this player), the unit set's healing (6).
    pub fn add_wonder_power(&mut self, x: u64) {
        let u = self.unit(x);
        let push = |p: &mut Self, power: i32| p.wonders(|w| w.powers.push(power));
        match u.wonder_bonus {
            1 => {
                push(self, 1);
                self.fields_mut(|f| f.mAreaConversion = true);
            }
            2 => {
                push(self, 2);
                self.wonder_hit_points(u.wonder_unit_set, false);
            }
            3 => push(self, 3),
            4 => {
                self.h.share_bonus(true);
                push(self, 4);
                self.h.share_bonus(false);
            }
            5 => {
                push(self, 5);
                self.sight_sharers(true);
            }
            6 => {
                self.fields_mut(|f| f.mHealsUnits = true);
                self.saved_mut(|s| s.mHealTimer = EE_UNITS_PLAYER_HEAL_INTERVAL);
                self.h.changes().heal_set(Some(u.wonder_unit_set as u32));
                push(self, 6);
            }
            _ => {}
        }
    }

    /// `EEPlayer::RemoveWonderPower`: [`Self::add_wonder_power`] undone.
    pub fn remove_wonder_power(&mut self, x: u64) {
        let u = self.unit(x);
        match u.wonder_bonus {
            1 => {
                self.take_power(1);
                self.fields_mut(|f| f.mAreaConversion = false);
            }
            2 => {
                self.take_power(2);
                self.wonder_hit_points(u.wonder_unit_set, true);
            }
            3 => self.take_power(3),
            4 => {
                self.h.share_bonus(true);
                self.take_power(4);
                self.h.share_bonus(false);
            }
            5 => {
                self.take_power(5);
                self.sight_sharers(false);
            }
            6 => {
                self.fields_mut(|f| f.mHealsUnits = false);
                self.h.changes().heal_set(None);
                self.take_power(6);
            }
            _ => {}
        }
    }
}

impl<'a, H: PlayerHost + ?Sized> Player<'a, H> {
    /// the player's units of unit type `unit_type`, in list order (taken before the walk's calls: none of them adds
    /// or removes a unit)
    fn units_of(&mut self, unit_type: u32) -> Vec<(u64, EeUnitsPlayerUnit)> {
        self.h.improved_units(unit_type)
    }
    fn complex_sight(&mut self, unit_type: u32, on: bool) {
        for (x, u) in self.units_of(unit_type) {
            if u.complex != 0 {
                self.h.complex_sight(x, on);
            }
        }
    }
    /// `EEPlayer::ApplyImprovement`: unit type `unit_type`'s upgrade one level up (`lower`: down) in `improvement`,
    /// its units rescaled to the new values: 8 the flight time (a class that flies) or the power, 9 the built units'
    /// hit points (rounded up), 11 the sight (off before the change, on after).
    pub fn apply_improvement(&mut self, unit_type: i32, improvement: i32, lower: bool) {
        let Some([class_flight, flight, power, hit_points]) = self.h.upgrade_values(unit_type) else { return };
        let ty = unit_type as u32;
        let mut old: i32 = 0;
        let update = match improvement {
            8 => {
                old = if class_flight > 0 { flight } else { power };
                true
            }
            9 => {
                old = hit_points;
                true
            }
            11 => {
                self.complex_sight(ty, false);
                true
            }
            _ => false,
        };
        self.h.change_level(unit_type, improvement, if lower { -1 } else { 1 });
        if !update {
            return;
        }
        let [class_flight, flight, power, hit_points] = self.h.upgrade_values(unit_type).unwrap_or_default();
        match improvement {
            8 if old != 0 => {
                let target = if class_flight > 0 { Capacity::Flight(flight) } else { Capacity::Power(power) };
                for (_, u) in self.units_of(ty) {
                    if u.complex == 0 {
                        continue;
                    }
                    self.h.changes().rescale(u.complex, old, target);
                }
            }
            9 if old != 0 => {
                for (x, _) in self.units_of(ty) {
                    let u = self.unit(x);
                    if u.hit_points <= 0 || (u.complex != 0 && !u.built) {
                        continue;
                    }
                    let scaled = u.hit_points as f32 / old as f32 * hit_points as f32;
                    let value = trunc_long(crate::units::load::um_ceil(scaled) as f32);
                    self.h.changes().hit_points(x, value);
                }
            }
            11 => self.complex_sight(ty, true),
            _ => {}
        }
    }

    /// `EEPlayer::UpdateFreeUnitPower`: with the slavery power, every `mFreeUnitInterval` calls a free citizen (male
    /// or female by a draw per producer tried) at the first capitol that makes one, else the first town center; the
    /// local player hears it and the interval grows by one.
    pub fn update_free_unit_power(&mut self) {
        if !self.h.civ_power(POWER_SLAVERY) {
            return;
        }
        let due = self.saved_mut(|s| {
            s.mFreeUnitCounter = s.mFreeUnitCounter.wrapping_add(1);
            s.mFreeUnitCounter >= s.mFreeUnitInterval
        });
        if !due {
            return;
        }
        let mut created = false;
        for producer in [TYPE_CAPITOL, TYPE_TOWN_CENTER] {
            let mut x = self.h.next_unit(0);
            while x != 0 && !created {
                if let Some(draw) = self.h.producer_draw(x, producer) {
                    let class = if draw >= 0.5 { TYPE_CITIZEN } else { TYPE_FEMALE_CITIZEN };
                    created = self.h.produce(x, class as usize);
                }
                x = self.h.next_unit(x);
            }
        }
        if !created {
            return;
        }
        self.saved_mut(|s| s.mFreeUnitCounter = 0);
        if self.h.local() {
            self.h.play_slavery_sound();
        }
        self.saved_mut(|s| s.mFreeUnitInterval = s.mFreeUnitInterval.wrapping_add(1));
    }
}

/// One player as the share bonus sees it: whether it holds power 4 and its stances.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShareView {
    pub holds: bool,
    pub enemies: [u32; 17],
}

/// Apply or withdraw the current wonder bonus in one player roster edit.
#[cfg(not(test))]
pub fn share_bonus(remove: bool) {
    crate::units::player_native::PlayerEdit::ShareBonus { remove }.apply();
}

/// `EEWorld::ApplyShareBonus`'s balance for player `i` of `players` (indexed by player id; `None`: no player): 1
/// when it holds power 4 and no enemy (stance 1) holds it, or it holds none and only allies (stance 0) hold it; -1
/// when it holds none and only enemies hold it; else 0.
pub fn share_balance(players: &[Option<ShareView>], i: usize) -> i32 {
    let Some(me) = players[i] else { return 0 };
    let stance = |j: usize| me.enemies.get(j).copied().unwrap_or(0);
    if me.holds {
        let found = (1..players.len()).any(|j| j != i && players[j].is_some_and(|o| stance(j) == 1 && o.holds));
        return if found { 0 } else { 1 };
    }
    let mut balance = 0;
    for (j, other) in players.iter().enumerate().skip(1) {
        let Some(other) = other else { continue };
        if j == i || !other.holds {
            continue;
        }
        match stance(j) {
            0 => {
                if balance < 0 {
                    return 0;
                }
                balance = 1;
            }
            1 => {
                if balance > 0 {
                    return 0;
                }
                balance = -1;
            }
            _ => {}
        }
    }
    balance
}

/// The share bonus's change for a balance: `bonus * limit` given (balance 1) or `bonus2 * limit` taken (-1), each
/// truncated; reversed to remove it.
pub fn share_change(balance: i32, remove: bool, bonus: f32, bonus2: f32, limit: i32) -> i32 {
    let amount = match balance {
        1 => trunc_long(bonus * limit as f32),
        -1 => trunc_long(bonus2 * limit as f32).wrapping_neg(),
        _ => 0,
    };
    if remove {
        amount.wrapping_neg()
    } else {
        amount
    }
}

/// `EEWorld::ApplyShareBonus` (`remove` false) and `RemoveShareBonus` over `World`'s owned players `0..num_players`.
pub fn apply_share_bonus(
    world: &mut crate::world::World,
    num_players: usize,
    remove: bool,
    bonus: f32,
    bonus2: f32,
    limit: i32,
) {
    let views: Vec<Option<ShareView>> = (0..num_players)
        .map(|i| {
            let id = crate::ids::PlayerId::from_index(i)?;
            let pl = world.player(id)?;
            Some(ShareView { holds: pl.fields.mWonderState.powers.contains(&4), enemies: pl.saved.mEnemies })
        })
        .collect();
    for i in 1..num_players {
        if views[i].is_none() {
            continue;
        }
        let change = share_change(share_balance(&views, i), remove, bonus, bonus2, limit);
        if let Some(pl) = crate::ids::PlayerId::from_index(i).and_then(|id| world.player_mut(id)) {
            pl.fields.mShareBonus = pl.fields.mShareBonus.wrapping_add(change);
        }
    }
}

/// Applies or removes the share bonus across a slice of player record pairs (used by unit tests).
pub fn share_bonus_records(
    players: &mut [Option<(&EeUnitsPlayerSaved, &mut EeUnitsPlayerFields)>],
    remove: bool,
    bonus: f32,
    bonus2: f32,
    limit: i32,
) {
    let views: Vec<Option<ShareView>> = players
        .iter()
        .map(|p| {
            p.as_ref().map(|(saved, fields)| ShareView {
                holds: fields.mWonderState.powers.contains(&4),
                enemies: saved.mEnemies,
            })
        })
        .collect();
    for (i, slot) in players.iter_mut().enumerate().skip(1) {
        let Some((_, fields)) = slot else { continue };
        let change = share_change(share_balance(&views, i), remove, bonus, bonus2, limit);
        fields.mShareBonus = fields.mShareBonus.wrapping_add(change);
    }
}

/// Whether the player holds wonder power `power` (`std::find` over `mWonderPowers`; SetDiplomaticStance's test).
pub fn ee_units_wonders_count(wonders: &EeUnitsPlayerWonders, power: i32) -> u32 {
    wonders.powers.iter().filter(|&&p| p == power).count() as u32
}

#[cfg(test)]
#[path = "player_units_tests.rs"]
mod tests;
