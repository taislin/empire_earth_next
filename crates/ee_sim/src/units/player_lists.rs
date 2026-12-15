//! The player's own lists as a Rust object (`EEPlayer`'s private containers, EEPlayer.cpp; the game core lane, round
//! 5): the stranded units, the units waiting to repatrol, the stand-in units' loaded ids, the saved construction sites'
//! and wonders' ids (until `RepairPointers`), the unit classes whose media `LoadAllClassMedia` loaded, the player's
//! loaded media, and the units taken off the map with their records (`EEWUnitsOffMapInfo`, now
//! [`EeUnitsOffMapInfo`], with its Load, Save and RepairPointers). The player/tech lane, round 2: the player's other
//! containers too (the towns, the herds, the allies, the sight sharers, the patrol groups, the construction sites, the
//! wonders and the media warnings; were `std::vector`s and `UReferenceContainer<EEComplexUnit*>`s on EEPlayer). Round 6:
//! the pending and the killed units.
//!
//! Unit and patrol handles are retained by the lists that own references.
//! The stranded and repatrol lists add a unit once (a
//! reference each); the id lists push without a test; the media list skips 0; a removal takes the first match; the
//! off-map lookups and removals walk from the last record; a record's load stores the id it read (the original's
//! `reinterpret_cast`) whatever the read returned; a record's save writes -1 for no unit.

#![allow(non_snake_case)]

#[cfg(not(test))]
use crate::units::player_native::PlayerMutation;
use crate::units::player_objects::RtsUnitHandle;
use crate::units::player_save::{EeUnitsPlayerSaveIo, SaveCtx};
use crate::units::save_prim::SaveIo;
use std::ffi::c_void;

/// `EEWUnitsOffMapInfo`: a unit taken off the map (the callers set `mReason`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsOffMapInfo {
    /// the tile it left (`EETileLocation`: x, y; saved)
    pub mLocation: [i32; 2],
    /// the unit (`RTSUnit*`, referenced; its id while loading)
    pub mUnit: RtsUnitHandle,
    /// the game time it left (saved)
    pub mTime: u32,
    /// why (1..7: the transports, the calamities, the scenario's effect; saved)
    pub mReason: i32,
}

impl Default for EeUnitsOffMapInfo {
    fn default() -> Self {
        EeUnitsOffMapInfo { mLocation: [0; 2], mUnit: RtsUnitHandle::NONE, mTime: 0, mReason: 0 }
    }
}

/// Collections owned by a player. The selector never crosses a save boundary.
/// A town list retains empty slots. Pending and killed unit references are
/// managed by the update bodies, independently of this collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayerList {
    Stranded,
    Repatrol,
    LoadedIds,
    SiteIds,
    WonderIds,
    SoundClasses,
    Media,
    Towns,
    Herds,
    Allies,
    SightSharers,
    Patrols,
    Sites,
    Wonders,
    Pending,
    Killed,
}
const LISTS: usize = PlayerList::Killed as usize + 1;

/// Retains and releases are replayed in order when an operation finishes
/// mutating a player's lists. Both variants carry the live object handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListReference {
    Unit(u64),
    Patrol(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefChange {
    Retain(ListReference),
    Release(ListReference),
}

pub trait ListReferences {
    fn change(&mut self, change: RefChange);
}

/// Saved IDs may only be resolved outside the World borrow used for edits.
pub trait UnitLookup: ListReferences {
    fn unit_id(&mut self, unit: u64) -> u32;
    fn unit_by_id(&mut self, id: u32) -> u64;
}

impl ListReferences for Vec<RefChange> {
    fn change(&mut self, change: RefChange) {
        self.push(change)
    }
}

/// The player's lists.
#[derive(Debug, Default)]
pub struct EeUnitsPlayerLists {
    lists: [Vec<u64>; LISTS],
    pub off_map: Vec<EeUnitsOffMapInfo>,
    /// `mMediaWarnings` (`DumpMedia`'s lines)
    pub warnings: Vec<std::ffi::CString>,
}

impl std::ops::Index<PlayerList> for EeUnitsPlayerLists {
    type Output = Vec<u64>;
    fn index(&self, kind: PlayerList) -> &Self::Output {
        &self.lists[kind as usize]
    }
}
impl std::ops::IndexMut<PlayerList> for EeUnitsPlayerLists {
    fn index_mut(&mut self, kind: PlayerList) -> &mut Self::Output {
        &mut self.lists[kind as usize]
    }
}

fn reference_for(list: PlayerList, value: u64) -> Option<ListReference> {
    match list {
        PlayerList::Stranded | PlayerList::Repatrol | PlayerList::Sites | PlayerList::Wonders => {
            Some(ListReference::Unit(value))
        }
        PlayerList::Patrols => Some(ListReference::Patrol(value)),
        _ => None,
    }
}

/// The containers' operations the player's bodies name ([`EeUnitsPlayerLists::apply`]; the answer a u64).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOp {
    /// `size()`
    Len,
    /// entry `i` (0 past the end)
    At(usize),
    /// [`EeUnitsPlayerLists::add`] (the referenced lists' `Add`: referenced, pushed)
    Add(u64),
    /// whether it holds the value (`std::find`, `Contains`)
    Has(u64),
    /// the first match out, its reference released (`Remove`; the plain lists' `erase(find)`): whether it was there
    Remove(u64),
    /// `erase(begin() + i)` (no reference released)
    EraseAt(usize),
    /// `UReferenceContainer::Replace(old, new)`: the first `old`'s slot gets `new`, its reference moved
    Replace(u64, u64),
    /// emptied; `release`: each entry's reference released ([`EeUnitsPlayerLists::clear`])
    Clear(bool),
}

fn retain(h: &mut dyn ListReferences, list: PlayerList, value: u64) {
    if let Some(r) = reference_for(list, value) {
        h.change(RefChange::Retain(r));
    }
}
fn release_entry(h: &mut dyn ListReferences, list: PlayerList, value: u64) {
    if let Some(r) = reference_for(list, value) {
        h.change(RefChange::Release(r));
    }
}

impl EeUnitsPlayerLists {
    /// `AddStrandedUnit`, `AddUnitToRepatrol` (once, referenced), `AddLoadedMedia` (not 0), the ids' push_back.
    /// The construction sites', wonders' and patrol groups' `Add` (referenced, pushed), the other lists' push_back.
    pub fn add(&mut self, h: &mut dyn ListReferences, list: PlayerList, value: u64) -> bool {
        let l = &mut self[list];
        if (list == PlayerList::Stranded || list == PlayerList::Repatrol) && l.contains(&value) {
            return false;
        }
        if list == PlayerList::Media && value == 0 {
            return false;
        }
        retain(h, list, value);
        l.push(value);
        true
    }
    /// One [`ListOp`] on list `list`.
    pub fn apply(&mut self, h: &mut dyn ListReferences, list: PlayerList, op: ListOp) -> u64 {
        if let ListOp::Add(v) = op {
            return u64::from(self.add(h, list, v));
        }
        if let ListOp::Clear(release) = op {
            self.clear(h, list, release);
            return 0;
        }
        let l = &mut self[list];
        match op {
            ListOp::Len => l.len() as u64,
            ListOp::At(i) => l.get(i).copied().unwrap_or(0),
            ListOp::Has(v) => u64::from(l.contains(&v)),
            ListOp::Remove(v) => match l.iter().position(|&x| x == v) {
                Some(i) => {
                    l.remove(i);
                    release_entry(h, list, v);
                    1
                }
                None => 0,
            },
            ListOp::EraseAt(i) => {
                if i < l.len() {
                    l.remove(i);
                }
                0
            }
            ListOp::Replace(old, new) => match l.iter().position(|&x| x == old) {
                Some(i) => {
                    l[i] = new;
                    release_entry(h, list, old);
                    retain(h, list, new);
                    1
                }
                None => 0,
            },
            ListOp::Add(_) | ListOp::Clear(_) => 0,
        }
    }
    /// The first `value` out (`RemoveLoadedMedia`'s erase): whether it was there.
    pub fn remove(&mut self, list: PlayerList, value: u64) -> bool {
        let l = &mut self[list];
        match l.iter().position(|&v| v == value) {
            Some(i) => {
                l.remove(i);
                true
            }
            None => false,
        }
    }
    /// `HasLoadedUnitID`: std::find.
    pub fn has(&self, list: PlayerList, value: u64) -> bool {
        self[list].contains(&value)
    }
    /// Emptied; `release`: `ClearUnitsToRepatrol` dereferences its units from the last, the construction sites',
    /// wonders' (`UReferenceContainer::Clear`) and patrol groups' (`EEPDereferencer`) from the first.
    pub fn clear(&mut self, h: &mut dyn ListReferences, list: PlayerList, release: bool) {
        let l = &mut self[list];
        let mut taken = std::mem::take(l);
        if release {
            if list == PlayerList::Repatrol {
                taken.reverse();
            }
            for &u in &taken {
                if u != 0 {
                    release_entry(h, list, u);
                }
            }
        }
    }

    /// `AddOffMapUnit`: a record of `unit` (referenced) at its tile and the game time.
    pub fn off_map_add(&mut self, h: &mut dyn ListReferences, unit: u64, x: i32, y: i32, time: u32) {
        if unit == 0 {
            return;
        }
        h.change(RefChange::Retain(ListReference::Unit(unit)));
        self.off_map.push(EeUnitsOffMapInfo {
            mLocation: [x, y],
            mUnit: RtsUnitHandle::from_raw(unit as usize),
            mTime: time,
            mReason: 0,
        });
    }
    /// `GetOffMapInfo`: the last record of `unit` (none for 0).
    pub fn off_map_find(&mut self, unit: u64) -> Option<&mut EeUnitsOffMapInfo> {
        if unit == 0 {
            return None;
        }
        self.off_map.iter_mut().rev().find(|r| r.mUnit.raw() as u64 == unit)
    }
    /// `RemoveOffMapUnit`: the last record of `unit` deleted (its reference released).
    pub fn off_map_remove(&mut self, h: &mut dyn ListReferences, unit: u64) {
        if unit == 0 {
            return;
        }
        if let Some(i) = self.off_map.iter().rposition(|r| r.mUnit.raw() as u64 == unit) {
            let r = self.off_map.remove(i);
            release(h, &r);
        }
    }
    /// The records deleted (the destructor's and `Clear`'s `EEDeletePointers`: in order, each releasing its unit).
    pub fn off_map_clear(&mut self, h: &mut dyn ListReferences) {
        for r in std::mem::take(&mut self.off_map) {
            release(h, &r);
        }
    }
    /// `RepairPointers`' walk from the last record: each saved id back to its unit (referenced), the records whose
    /// unit is gone deleted.
    pub fn off_map_repair(&mut self, h: &mut dyn UnitLookup) {
        for i in (0..self.off_map.len()).rev() {
            let id = self.off_map[i].mUnit.raw() as u32;
            let unit = h.unit_by_id(id);
            if unit != 0 {
                h.change(RefChange::Retain(ListReference::Unit(unit)));
            }
            self.off_map[i].mUnit = RtsUnitHandle::from_raw(unit as usize);
            if unit == 0 {
                self.off_map.remove(i);
            }
        }
    }
}

/// `EEWUnitsOffMapInfo::ReleaseUnit`
fn release(h: &mut dyn ListReferences, r: &EeUnitsOffMapInfo) {
    if !r.mUnit.is_null() {
        h.change(RefChange::Release(ListReference::Unit(r.mUnit.raw() as u64)));
    }
}

/// `EEWUnitsOffMapInfo::Load`: the unit's id (stored whatever the read returned), the tile, the time, the reason;
/// the first error.
pub fn off_map_load(r: &mut EeUnitsOffMapInfo, f: &mut dyn SaveIo) -> i32 {
    let mut id: u32 = u32::MAX;
    let mut result = f.read_ulong(&mut id);
    r.mUnit = RtsUnitHandle::from_raw(id as usize);
    if result != 0 {
        return result;
    }
    result = f.read_long(&mut r.mLocation[0]);
    if result == 0 {
        result = f.read_long(&mut r.mLocation[1]);
    }
    if result != 0 {
        return result;
    }
    result = f.read_ulong(&mut r.mTime);
    if result == 0 {
        result = f.read_long(&mut r.mReason);
    }
    result
}

/// `EEWUnitsOffMapInfo::Save`: the unit's id (-1 none), the tile, the time, the reason; the first error.
pub fn off_map_save(r: &EeUnitsOffMapInfo, h: &mut dyn UnitLookup, f: &mut dyn SaveIo) -> i32 {
    let id = if r.mUnit.is_null() { u32::MAX } else { h.unit_id(r.mUnit.raw() as u64) };
    let mut result = f.write_ulong(id);
    if result != 0 {
        return result;
    }
    result = f.write_long(r.mLocation[0]);
    if result == 0 {
        result = f.write_long(r.mLocation[1]);
    }
    if result != 0 {
        return result;
    }
    result = f.write_ulong(r.mTime);
    if result == 0 {
        result = f.write_long(r.mReason);
    }
    result
}

struct OwnedGame<'a>(&'a dyn crate::world::game_hooks::GameWorld);

impl ListReferences for OwnedGame<'_> {
    fn change(&mut self, change: RefChange) {
        #[cfg(not(test))]
        match change {
            RefChange::Retain(ListReference::Unit(unit)) => super::cu_fwd_view::add_unit_ref_in(self.0, unit),
            RefChange::Release(ListReference::Unit(unit)) => super::cu_fwd_view::release_unit_ref_in(self.0, unit),
            RefChange::Retain(ListReference::Patrol(group)) => super::patrol_group::reference(group),
            RefChange::Release(ListReference::Patrol(group)) => super::patrol_group::game_dereference(group),
        }
        #[cfg(test)]
        {
            let _ = (self.0, change);
        }
    }
}

impl UnitLookup for OwnedGame<'_> {
    fn unit_id(&mut self, unit: u64) -> u32 {
        #[cfg(not(test))]
        {
            self.0.inspect(|w| super::rec::unit_in(w, unit).map_or(0, |u| u.rts.mUnitID))
        }
        #[cfg(test)]
        {
            let _ = unit;
            0
        }
    }
    fn unit_by_id(&mut self, id: u32) -> u64 {
        #[cfg(not(test))]
        {
            self.0.inspect(|w| crate::units::player_units::UnitQuery::WorldId(id).resolve(w)).unwrap_or_default()
        }
        #[cfg(test)]
        {
            let _ = id;
            0
        }
    }
}

struct Game;
impl ListReferences for Game {
    fn change(&mut self, change: RefChange) {
        OwnedGame(&crate::astar::world_view::RegisteredWorld).change(change);
    }
}

impl UnitLookup for Game {
    fn unit_id(&mut self, unit: u64) -> u32 {
        OwnedGame(&crate::astar::world_view::RegisteredWorld).unit_id(unit)
    }
    fn unit_by_id(&mut self, id: u32) -> u64 {
        OwnedGame(&crate::astar::world_view::RegisteredWorld).unit_by_id(id)
    }
}

#[cfg(not(test))]
fn flush_in(owner: &dyn crate::world::game_hooks::GameWorld, changes: Vec<RefChange>) {
    let mut host = OwnedGame(owner);
    for change in changes {
        host.change(change);
    }
}

/// Runs `f` on player `p`'s owned lists in `world` (`None` if `p` has no live lists).
pub fn with_player_lists_in<R>(
    world: &crate::World,
    p: impl Into<super::player::PlayerLookup>,
    f: impl FnOnce(&EeUnitsPlayerLists) -> R,
) -> Option<R> {
    super::player::with_player_in(world, p, |pl| pl.lists.as_deref().map(f)).flatten()
}

/// Runs `f` on player `p`'s owned lists (`None` if `p` has no live lists).
pub fn with_player_lists<R>(
    p: impl Into<super::player::PlayerLookup>,
    f: impl FnOnce(&EeUnitsPlayerLists) -> R,
) -> Option<R> {
    super::player::with_player(p, |pl| pl.lists.as_deref().map(f)).flatten()
}

/// GetHerdsOfType appends matches starting at the end of the player's list.
pub(crate) fn matching_herds(world: &crate::World, player: &crate::world::Player, animal: u32) -> Vec<usize> {
    let Some(lists) = player.lists.as_deref() else { return Vec::new() };
    let areas = world.areas();
    lists[PlayerList::Herds]
        .iter()
        .rev()
        .copied()
        .filter(|&herd| areas.herd_fields(herd).is_some_and(|h| h.mAnimalID == animal))
        .map(|herd| herd as usize)
        .collect()
}

/// The player's town slots, including holes, and their owning tables.
struct TownSlots<'a> {
    handles: &'a [u64],
    world: &'a crate::World,
}

impl<'a> TownSlots<'a> {
    fn get(&self, index: usize) -> Option<&'a crate::cp::town::EeCpTownObj> {
        self.world.towns().get(*self.handles.get(index)?)
    }

    fn live(&self) -> impl DoubleEndedIterator<Item = &crate::cp::town::EeCpTownObj> {
        self.handles.iter().filter_map(|&handle| self.world.towns().get(handle))
    }

    fn first_patrol(&self) -> Option<crate::ids::PatrolGroupId> {
        self.live().find_map(|town| {
            let id = town.town.mPatrolGroup?;
            let points = self.world.patrol_groups().get(id)?.points();
            (*points.last()? != 0).then_some(id)
        })
    }
}

use super::player::PlayerQuery;

fn town_slots(world: &crate::World, owner: u64) -> Option<TownSlots<'_>> {
    let pl = world.player_by_handle(owner)?;
    Some(TownSlots { handles: &pl.lists.as_deref()?[PlayerList::Towns], world })
}

/// Air-raid detection visits the last town first and stops at the first
/// containing hull. Keep those geometry records in the owning session.
pub fn town_contains_in(world: &crate::World, player: u64, point: crate::astar::hull::EeHullPoint) -> bool {
    town_slots(world, player).is_some_and(|slots| {
        slots
            .live()
            .rev()
            .any(|town| crate::astar::area_ops::hull_contains(&world.shared.recording, &town.area.area, point))
    })
}

/// Read a town only while the exact player's list entry and town are live.
pub(crate) fn town_area_in(
    world: &crate::World,
    player: u64,
    index: usize,
) -> Option<&crate::astar::area::EeAStarAreaRecord> {
    Some(&town_slots(world, player)?.get(index)?.area.area)
}

pub struct TownSnapshot {
    pub id: i32,
    pub units: i32,
    pub patrol: Option<u32>,
    pub hull: Vec<crate::astar::hull::EeHullPoint>,
}

#[derive(Default)]
pub struct PatrolSnapshot {
    pub id: u32,
    pub town: bool,
    pub is_loop: bool,
    pub points: Vec<(u32, i32, i32)>,
}

#[derive(Default)]
pub struct AreaSnapshot {
    pub towns: Vec<TownSnapshot>,
    pub patrols: Vec<PatrolSnapshot>,
}

struct Areas;
impl PlayerQuery for Areas {
    type Output = AreaSnapshot;
    fn read(self, world: &crate::World, owner: u64) -> AreaSnapshot {
        let Some(lists) = world.player_by_handle(owner).and_then(|pl| pl.lists.as_deref()) else {
            return AreaSnapshot::default();
        };
        let slots = TownSlots { world, handles: &lists[PlayerList::Towns] };
        let groups = world.patrol_groups();
        let towns = slots
            .live()
            .map(|town| TownSnapshot {
                id: town.town.mTownID,
                units: town.town.mNumUnits,
                patrol: town.town.mPatrolGroup.map(|id| groups.get(id).map_or(0, |group| group.id())),
                hull: town.area.area.hull_points().to_vec(),
            })
            .collect();
        let patrols = lists[PlayerList::Patrols]
            .iter()
            .copied()
            .filter(|&handle| handle != 0)
            .map(|handle| {
                let Some(group) = groups.get_raw(handle) else { return PatrolSnapshot::default() };
                let points = group
                    .points()
                    .iter()
                    .copied()
                    .filter(|&p| p != 0)
                    .map(|point| {
                        let rts = &world.units().get_by_handle(point).expect("live patrol point").rts;
                        (rts.mUnitID, rts.mTileX, rts.mTileY)
                    })
                    .collect();
                PatrolSnapshot { id: group.id(), town: group.is_town_patrol(), is_loop: group.is_loop(), points }
            })
            .collect();
        AreaSnapshot { towns, patrols }
    }
}

/// Capture towns, patrols and point units in list order from one generation.
pub fn player_area_snapshot(player: u64) -> AreaSnapshot {
    Areas.query(player)
}

struct FirstPatrol;
impl PlayerQuery for FirstPatrol {
    type Output = Option<crate::ids::PatrolGroupId>;
    fn read(self, world: &crate::World, owner: u64) -> Self::Output {
        town_slots(world, owner)?.first_patrol()
    }
}

pub(super) fn first_town_patrol(player: u64) -> Option<crate::ids::PatrolGroupId> {
    FirstPatrol.query(player)
}

/// Take a copy of the group handle before any operation that can re-enter the world.
pub fn active_group(p: u64) -> super::player_objects::SelectedGroupHandle {
    super::player::with_player(p, |pl| pl.objects.mActiveGroup)
        .unwrap_or(super::player_objects::SelectedGroupHandle::NONE)
}

/// The owner can be staged during reload. Resolve the unit and the most
/// recent matching record using the same generation of the player table.
pub(super) fn set_reason_in(world: &mut crate::World, unit: u64, reason: i32) -> Option<()> {
    let id = super::rec::unit_in(world, unit)?.rts.mPlayer?;
    let player = world.player_handle(id);
    let lists = world.player_by_handle_mut(player)?.lists.as_deref_mut()?;
    lists.off_map_find(unit)?.mReason = reason;
    Some(())
}

#[cfg(not(test))]
pub fn set_off_map_reason(unit: u64, reason: i32) {
    super::player_native::PlayerEdit::OffMapReason { unit, reason }.apply();
}

/// One exclusive borrow covers the saved ID walk, arena retains and list
/// repair. Retaining a unit only increments its holder count. Releases, which
/// can run game callbacks, belong to the separate remove/clear paths.
pub(super) fn repair_off_map(world: &mut crate::World, player: u64) -> Option<()> {
    let records = &world.player_by_handle(player)?.lists.as_deref()?.off_map;
    let mut repaired = Vec::with_capacity(records.len());
    for record in records.iter().rev() {
        let unit = super::uu_cases::world_unit_in(world, record.mUnit.raw() as u32);
        if let Some(id) = world.units().id_of_handle(unit) {
            let mut record = *record;
            record.mUnit = RtsUnitHandle::from_raw(unit as usize);
            repaired.push((id, record));
        }
    }
    for &(id, _) in &repaired {
        world.units_mut().add_holder(id);
    }
    let records = &mut world.player_by_handle_mut(player)?.lists.as_deref_mut()?.off_map;
    records.clear();
    records.extend(repaired.into_iter().rev().map(|(_, record)| record));
    Some(())
}

#[cfg(not(test))]
pub(crate) fn with_lists_mut_in<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    p: impl Into<super::player::PlayerLookup>,
    f: impl FnOnce(&mut EeUnitsPlayerLists) -> R,
) -> R {
    let key = p.into();
    owner
        .update(|w| super::player::with_player_mut_in(w, key, |pl| pl.lists.as_deref_mut().map(f)).flatten())
        .expect("live player for mLists")
}

#[cfg(not(test))]
pub(crate) fn with_lists_mut<R>(
    p: impl Into<super::player::PlayerLookup>,
    f: impl FnOnce(&mut EeUnitsPlayerLists) -> R,
) -> R {
    with_lists_mut_in(&crate::astar::world_view::RegisteredWorld, p, f)
}

/// Runs an off-map operation on player `p`'s lists in `owner`, deferring reference/dereference calls outside the `World` borrow.
#[cfg(not(test))]
pub fn player_off_map_in(owner: &dyn crate::world::game_hooks::GameWorld, p: u64, op: OffMapOp) {
    if matches!(op, OffMapOp::Repair) {
        let _ = owner.update(|w| super::player_native::PlayerEdit::RepairOffMap { player: p }.apply_in(w));
        return;
    }
    let mut host = Vec::new();
    owner.update(|w| {
        super::player::with_player_mut_in(w, p, |pl| {
            let Some(l) = pl.lists.as_deref_mut() else { return };
            match op {
                OffMapOp::Add { unit, x, y, time } => l.off_map_add(&mut host, unit, x, y, time),
                OffMapOp::Remove { unit } => l.off_map_remove(&mut host, unit),
                OffMapOp::Clear => l.off_map_clear(&mut host),
                OffMapOp::Repair => unreachable!(),
            }
        });
    });
    flush_in(owner, host);
}

/// Runs an off-map operation on player `p`'s lists, deferring reference/dereference calls outside the `World` borrow.
#[cfg(not(test))]
pub fn player_off_map(p: u64, op: OffMapOp) {
    player_off_map_in(&crate::astar::world_view::RegisteredWorld, p, op);
}

/// Register a construction site only once, even if multiple builders start on it.
/// Apply the holder change after releasing the player's list.
#[cfg(not(test))]
pub(super) fn register_site(unit: u64) {
    let owner = &crate::astar::world_view::RegisteredWorld;
    let mut changes = Vec::new();
    with_lists_mut_in(owner, super::player_units::Roster::OwnerOf(unit), |lists| {
        if !lists.has(PlayerList::Sites, unit) {
            lists.add(&mut changes, PlayerList::Sites, unit);
        }
    });
    flush_in(owner, changes);
}

/// One [`ListOp`] on player `p`'s list `list` in `owner`.
#[cfg(not(test))]
pub fn player_op_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    p: impl Into<super::player::PlayerLookup>,
    list: PlayerList,
    op: ListOp,
) -> u64 {
    let key = p.into();
    match op {
        ListOp::Len | ListOp::At(_) | ListOp::Has(_) => owner
            .inspect(|w| {
                with_player_lists_in(w, key, |l| match op {
                    ListOp::Len => l[list].len() as u64,
                    ListOp::At(i) => l[list].get(i).copied().unwrap_or(0),
                    ListOp::Has(v) => u64::from(l.has(list, v)),
                    _ => unreachable!(),
                })
            })
            .expect("live player for mLists"),
        _ => {
            let mut host = Vec::new();
            let result = with_lists_mut_in(owner, key, |l| l.apply(&mut host, list, op));
            flush_in(owner, host);
            result
        }
    }
}

/// One [`ListOp`] on player `p`'s list `list` (the game's hosts').
#[cfg(not(test))]
pub fn player_op(p: impl Into<super::player::PlayerLookup>, list: PlayerList, op: ListOp) -> u64 {
    player_op_in(&crate::astar::world_view::RegisteredWorld, p, list, op)
}

/// The unit ID written by the player archive in `world`.
pub fn unit_id_in(world: &crate::World, unit: u64) -> u64 {
    u64::from(super::rec::unit_in(world, unit).map_or(0, |u| u.rts.mUnitID))
}

/// The unit ID written by the player archive.
#[cfg(not(test))]
pub fn unit_id(unit: u64) -> u64 {
    u64::from(Game.unit_id(unit))
}

/// One [`ListOp`] on a lone list `v` (kind `list`; the references' calls dropped): the test hosts'.
#[cfg(test)]
pub fn apply_vec(v: &mut Vec<u64>, list: PlayerList, op: ListOp) -> u64 {
    let mut l = EeUnitsPlayerLists::default();
    l[list] = std::mem::take(v);
    let r = l.apply(&mut Vec::new(), list, op);
    *v = std::mem::take(&mut l[list]);
    r
}

/// Player `p`'s list `list`, copied (the game's readers outside the player).
pub fn player_list(p: u64, list: PlayerList) -> Vec<u64> {
    with_player_lists(p, |l| l[list].clone()).unwrap_or_default()
}

/// The test hosts' lists and ordered reference changes for all players.
#[cfg(test)]
#[derive(Default)]
pub struct FakeLists {
    pub players: std::collections::BTreeMap<u64, EeUnitsPlayerLists>,
    pub refs: Vec<RefChange>,
}

#[cfg(test)]
impl FakeLists {
    pub fn op(&mut self, p: u64, list: PlayerList, op: ListOp) -> u64 {
        self.players.entry(p).or_default().apply(&mut self.refs, list, op)
    }
    /// player `p`'s list `list`
    pub fn list(&mut self, p: u64, list: PlayerList) -> &mut Vec<u64> {
        &mut self.players.entry(p).or_default()[list]
    }
}

/// An off-map records' operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffMapOp {
    /// `AddOffMapUnit(unit)` at (`x`, `y`) and `time`
    Add { unit: u64, x: i32, y: i32, time: u32 },
    /// `RemoveOffMapUnit(unit)`
    Remove { unit: u64 },
    /// the records deleted
    Clear,
    /// `RepairPointers`' walk
    Repair,
}

/// The player's save and load of the off-map records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffMapFile {
    /// the count (into `io.i`)
    Count,
    /// record `index`'s Save
    Save(u32),
    /// the load's records made (`io.i` of them, empty)
    Resize,
    /// record `index`'s Load
    Load(u32),
}

impl EeUnitsPlayerLists {
    /// One off-map operation with the game's host (`unit` a live unit for add and remove; the world loaded for
    /// the repair). The host's calls never reach the lists.
    pub fn off_map(&mut self, op: OffMapOp) {
        let mut host = Game;
        match op {
            OffMapOp::Add { unit, x, y, time } => self.off_map_add(&mut host, unit, x, y, time),
            OffMapOp::Remove { unit } => self.off_map_remove(&mut host, unit),
            OffMapOp::Clear => self.off_map_clear(&mut host),
            OffMapOp::Repair => self.off_map_repair(&mut host),
        }
    }

    /// Read or write the selected off-map record using the active save file.
    pub fn off_map_file(&mut self, op: OffMapFile, ctx: *mut c_void, io: &mut EeUnitsPlayerSaveIo) -> i32 {
        let mut file = SaveCtx::from_ptr(ctx);
        match op {
            OffMapFile::Count => {
                io.i = self.off_map.len() as i64;
                0
            }
            OffMapFile::Save(index) => {
                self.off_map.get(index as usize).map_or(0, |r| off_map_save(r, &mut Game, &mut file))
            }
            OffMapFile::Resize => {
                self.off_map.clear();
                self.off_map.resize_with(io.i.max(0) as usize, Default::default);
                0
            }
            OffMapFile::Load(index) => self.off_map.get_mut(index as usize).map_or(0, |r| off_map_load(r, &mut file)),
        }
    }
}

/// Saves a single copied [`EeUnitsOffMapInfo`] record outside any `World` borrow.
pub fn off_map_save_one(r: &EeUnitsOffMapInfo, ctx: *mut c_void) -> i32 {
    let mut file = SaveCtx::from_ptr(ctx);
    off_map_save(r, &mut Game, &mut file)
}

#[cfg(test)]
#[path = "player_lists_tests.rs"]
mod tests;
