//! The saved world's running state (`EEPWorldHelper`'s port parts, save versions 0.254 to 0.279; RUST_PLAN R5b.4, the
//! thirtieth round): what the original did not save and a loaded game needs to step on as the saved one would. The
//! sequence of `EEPWorldHelper::Load`/`Save` after the world's settings is here ([`load_live`], [`save_live`]): the
//! order of the world's unit chain and of the stepped units, the forests' renewals, the computer players' schedule,
//! the order of the units on each tile and in each map region, the dead units the living still hold (the ghosts),
//! the order of each player's unit list; the other systems' parts (the path manager, the area effects, the
//! experiment timers, the towns, the continent manager, the resource state, the searches, the active groups) are
//! host operations in their places.
//!
//! A load reads each part into a record and asks the host to put it back at the first tick (`EEAfterLoad`, in the
//! order the parts were read, between the other systems' own); [`restore`] is that step, over host operations on
//! the world's units. Ghosts are reconstructed on first use and retained until the first tick.
//!
//! Kept: every count and order of the C++ (a part read until its first failed read, then no restore of it and no
//! later part); a chain restored only when it holds the same units x-sorted; the stepped lists made the saved ones
//! with the references `UpdateActiveUnits` keeps; a tile or region restored only when it holds the same units; a
//! player's units in the saved order with any unit the save did not list after the last of its id's bucket.

#![allow(clippy::unnecessary_cast)]

use crate::app::active::StepList;
use crate::units::dop_records::RecordUpdate;
use crate::units::save_prim::SaveIo;

const OK: i32 = 0;

/// Feature flags in the order checked by the save and restore passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SaveFeature {
    RunningState,
    RegionOrder,
    ExperimentTimers,
    Towns,
    TownAreas,
    Ghosts,
    GhostResources,
    GoalGhosts,
    ContinentRegions,
    ResourceState,
    PlayerUnitOrder,
    PathSearches,
    ActiveGroups,
    GraphSearches,
    TechAllowed,
    TileTypes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldPart {
    PathRunning,
    AreaEffects,
    ExperimentTimers,
    Towns,
    ContinentRegions,
    ResourceState,
    PathSearches,
    ActiveGroups,
    GraphSearches,
    TechAllowed,
    TileTypes,
}

/// A save stream and the world records it can read or restore. Handles in
/// ordered lists can include null entries. No list borrows a live arena.
pub trait WorldHost: SaveIo {
    fn has(&self, feature: SaveFeature) -> bool;
    fn load_part(&mut self, part: WorldPart, town_areas: bool) -> i32;
    fn save_part(&mut self, part: WorldPart);
    fn after_load(&mut self, pending: Pending);
    fn debug(&mut self, text: &str);
    fn unit_id(&self, unit: u64) -> u32;
    fn chain(&self) -> Vec<u64>;
    fn unit(&self, id: u32) -> u64;
    fn in_chain(&self, unit: u64) -> bool;
    fn tile_x(&self, unit: u64) -> i32;
    fn link(&mut self, unit: u64, previous: u64);
    fn complex(&self, id: u32) -> u64;
    fn step_list(&self, list: StepList) -> Vec<u64>;
    fn set_step_list(&mut self, list: StepList, units: &[u64]);
    fn drop_step(&mut self, list: StepList, unit: u64);
    fn add_step(&mut self, list: StepList, unit: u64);
    fn timers(&self) -> SavedTimers;
    fn forest_at(&self, x: i32, y: i32) -> u64;
    fn set_renewal(&mut self, forest: u64, time: u32);
    fn forest_size(&self, forest: u64) -> usize;
    fn after_load_ai_schedule(&mut self, saved: SavedSchedule);
    fn tile_lists(&self, saved: Option<&[(u32, Vec<u32>)]>) -> TileLists;
    fn set_tile_lists(&mut self, changes: &[(u32, Vec<u64>)]);
    fn region_order(&self) -> Vec<u32>;
    fn restore_region(&mut self, index: u32, ids: &[u32]) -> i32;
    /// Complex ghosts precede simple ghosts. Return their count with the list.
    fn ghosts(&self) -> (Vec<u64>, usize);
    fn ghost_fields(&self, unit: u64, complex: bool) -> EeUnitsWorldGhost;
    /// Publish the complete block immediately, then schedule first-tick cleanup.
    fn install_ghosts(&mut self, records: Vec<EeUnitsWorldGhost>);
    fn player_count(&self) -> u32;
    fn player_unit_ids(&self, player: u32) -> Vec<u32>;
    fn restore_player_units(&mut self, player: u32, ids: &[u32]) -> bool;
}

/// A dead unit the living still hold, as saved (`EESavedGhost`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsWorldGhost {
    pub id: u32,
    pub unit_type: u32,
    pub player: u32,
    pub hit_points: i32,
    pub tile_x: i32,
    pub tile_y: i32,
    pub placement: [[f32; 4]; 4],
    /// 0.272: -1 before (the class's own)
    pub resource_type: u32,
    pub resource_amount: i32,
    pub is_built: bool,
    /// 0.275: false for a simple unit; true before
    pub is_complex: bool,
}

/// Next renewal time and the forest's tiles in sparse-array order.
pub type ForestRenewal = (u32, Vec<(i32, i32)>);

/// A part read from the file, put back at the first tick.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    /// the chain's ids and the three stepped lists' ids
    UnitOrder(Vec<u32>, [Vec<u32>; 3]),
    /// each forest's renewal and tiles
    Forests(Vec<ForestRenewal>),
    /// each tile's index and its units' ids
    TileOrder(Vec<(u32, Vec<u32>)>),
    /// each region's index and its units' ids
    RegionOrder(Vec<(u32, Vec<u32>)>),
    /// each player's unit ids in order
    PlayerUnitOrder(Vec<Vec<u32>>),
}

/// The loaded ghosts' records and the units made from them, until the first tick.
#[derive(Debug, Default)]
pub(crate) struct Ghosts {
    records: Vec<EeUnitsWorldGhost>,
    made: Vec<usize>,
}

/// Store successfully decoded records in the destination world. Do not
/// touch the units retained until the end of the restore pass.
pub fn install_ghost_records(world: &mut crate::World, records: Vec<EeUnitsWorldGhost>) {
    world.world_save_ghosts.records = records;
}

// ---- the load

/// `count` ids after a count: the ids read until the first failure.
fn read_ids<F: SaveIo + ?Sized>(h: &mut F, result: &mut i32, into: &mut Vec<u32>) {
    let mut count: u32 = 0;
    *result = h.read_ulong(&mut count);
    let mut i: u32 = 0;
    while i < count && *result == OK {
        let mut id: u32 = 0;
        *result = h.read_ulong(&mut id);
        into.push(id);
        i += 1;
    }
}

/// `LoadUnitOrder`: the chain's ids, then the three lists'.
fn load_unit_order<H: WorldHost + ?Sized>(h: &mut H) -> i32 {
    let mut chain = Vec::new();
    let mut lists: [Vec<u32>; 3] = Default::default();
    let mut result = OK;
    read_ids(h, &mut result, &mut chain);
    for list in lists.iter_mut() {
        if result != OK {
            break;
        }
        read_ids(h, &mut result, list);
    }
    if result == OK {
        h.after_load(Pending::UnitOrder(chain, lists));
    }
    result
}

/// `LoadForests`: each forest's renewal and its tiles.
fn load_forests<H: WorldHost + ?Sized>(h: &mut H) -> i32 {
    let mut forests = Vec::new();
    let mut count: u32 = 0;
    let mut result = h.read_ulong(&mut count);
    let mut i: u32 = 0;
    while i < count && result == OK {
        let mut renewal: u32 = 0;
        let mut tiles: u32 = 0;
        result = h.read_ulong(&mut renewal);
        if result == OK {
            result = h.read_ulong(&mut tiles);
        }
        let mut list = Vec::new();
        let mut t: u32 = 0;
        while t < tiles && result == OK {
            let (mut x, mut y): (i32, i32) = (0, 0);
            result = h.read_long(&mut x);
            if result == OK {
                result = h.read_long(&mut y);
            }
            list.push((x, y));
            t += 1;
        }
        forests.push((renewal, list));
        i += 1;
    }
    if result == OK {
        h.after_load(Pending::Forests(forests));
    }
    result
}

/// The save records a roster index and deadline. The loaded game supplies
/// its own player count and interval when it rebuilds the roster.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SavedSchedule {
    pub next_player: u32,
    pub next_time: u32,
}

impl SavedSchedule {
    pub(crate) fn restore(&mut self, saved: Self, players: usize) -> Result<(), &'static str> {
        if saved.next_player as usize >= players {
            return Err(
                "EEPWorldHelper: the loaded computer players are not the saved ones: their schedule is the load's\n",
            );
        }
        *self = saved;
        Ok(())
    }
}

/// `LoadAISchedule`.
fn load_ai_schedule<H: WorldHost + ?Sized>(h: &mut H) -> i32 {
    let (mut next, mut time): (u32, u32) = (0, 0);
    let mut result = h.read_ulong(&mut next);
    if result == OK {
        result = h.read_ulong(&mut time);
    }
    if result == OK {
        h.after_load_ai_schedule(SavedSchedule { next_player: next, next_time: time });
    }
    result
}

/// `LoadTileOrder` / `LoadRegionOrder`: each entry's index and its ids.
fn load_indexed<H: WorldHost + ?Sized>(h: &mut H, region: bool) -> i32 {
    let mut entries = Vec::new();
    let mut count: u32 = 0;
    let mut result = h.read_ulong(&mut count);
    let mut t: u32 = 0;
    while t < count && result == OK {
        let mut index: u32 = 0;
        let mut units: u32 = 0;
        result = h.read_ulong(&mut index);
        if result == OK {
            result = h.read_ulong(&mut units);
        }
        let mut ids = Vec::new();
        let mut k: u32 = 0;
        while k < units && result == OK {
            let mut id: u32 = 0;
            result = h.read_ulong(&mut id);
            ids.push(id);
            k += 1;
        }
        entries.push((index, ids));
        t += 1;
    }
    if result == OK {
        h.after_load(if region { Pending::RegionOrder(entries) } else { Pending::TileOrder(entries) });
    }
    result
}

/// `LoadGhosts`: the records (0.272's resource and 0.275's kind by the save's version).
fn load_ghosts<H: WorldHost + ?Sized>(h: &mut H, has_resources: bool, has_kinds: bool) -> i32 {
    let mut records = Vec::new();
    let mut count: u32 = 0;
    let mut result = h.read_ulong(&mut count);
    let mut i: u32 = 0;
    while i < count && result == OK {
        let mut g = EeUnitsWorldGhost::default();
        result = h.read_ulong(&mut g.id);
        if result == OK {
            result = h.read_ulong(&mut g.unit_type);
        }
        if result == OK {
            result = h.read_ulong(&mut g.player);
        }
        if result == OK {
            result = h.read_long(&mut g.hit_points);
        }
        if result == OK {
            result = h.read_long(&mut g.tile_x);
        }
        if result == OK {
            result = h.read_long(&mut g.tile_y);
        }
        if result == OK {
            result = h.read_bool(&mut g.is_built);
        }
        for r in 0..4 {
            for c in 0..4 {
                if result == OK {
                    result = h.read_float(&mut g.placement[r][c]);
                }
            }
        }
        g.resource_type = u32::MAX;
        if has_resources && result == OK {
            result = h.read_ulong(&mut g.resource_type);
            if result == OK {
                result = h.read_long(&mut g.resource_amount);
            }
        }
        g.is_complex = true;
        if has_kinds && result == OK {
            result = h.read_bool(&mut g.is_complex);
        }
        records.push(g);
        i += 1;
    }
    if result == OK {
        h.install_ghosts(records);
    }
    result
}

/// `LoadPlayerUnitOrder`: each player's unit ids.
fn load_player_unit_order<H: WorldHost + ?Sized>(h: &mut H) -> i32 {
    let mut players: u32 = 0;
    let mut orders: Vec<Vec<u32>> = Vec::new();
    let mut result = h.read_ulong(&mut players);
    let mut p: u32 = 0;
    while p < players && result == OK {
        orders.push(Vec::new());
        read_ids(h, &mut result, orders.last_mut().expect("pushed"));
        p += 1;
    }
    if result == OK {
        h.after_load(Pending::PlayerUnitOrder(orders));
    }
    result
}

/// `EEPWorldHelper::Load`'s running state (from 0.254, `EESaveHasLiveState`): each part while the ones before it
/// read and the save has it.
pub fn load_live<H: WorldHost + ?Sized>(h: &mut H) {
    if load_unit_order(h) != OK || load_forests(h) != OK {
        return;
    }
    if !h.has(SaveFeature::RunningState) || load_ai_schedule(h) != OK {
        return;
    }
    if h.load_part(WorldPart::PathRunning, false) != OK
        || h.load_part(WorldPart::AreaEffects, false) != OK
        || load_indexed(h, false) != OK
    {
        return;
    }
    if !h.has(SaveFeature::RegionOrder) || load_indexed(h, true) != OK {
        return;
    }
    if !h.has(SaveFeature::ExperimentTimers) || h.load_part(WorldPart::ExperimentTimers, false) != OK {
        return;
    }
    if !h.has(SaveFeature::Towns) {
        return;
    }
    let areas = h.has(SaveFeature::TownAreas);
    if h.load_part(WorldPart::Towns, areas) != OK {
        return;
    }
    if !h.has(SaveFeature::Ghosts) {
        return;
    }
    let resources = h.has(SaveFeature::GhostResources);
    let kinds = h.has(SaveFeature::GoalGhosts);
    if load_ghosts(h, resources, kinds) != OK {
        return;
    }
    if !h.has(SaveFeature::ContinentRegions) || h.load_part(WorldPart::ContinentRegions, false) != OK {
        return;
    }
    if !h.has(SaveFeature::ResourceState) || h.load_part(WorldPart::ResourceState, false) != OK {
        return;
    }
    if !h.has(SaveFeature::PlayerUnitOrder) || load_player_unit_order(h) != OK {
        return;
    }
    if !h.has(SaveFeature::PathSearches) || h.load_part(WorldPart::PathSearches, false) != OK {
        return;
    }
    if h.has(SaveFeature::ActiveGroups) && h.load_part(WorldPart::ActiveGroups, false) != OK {
        return;
    }
    if h.has(SaveFeature::GraphSearches) && h.load_part(WorldPart::GraphSearches, false) != OK {
        return;
    }
    if h.has(SaveFeature::TechAllowed) && h.load_part(WorldPart::TechAllowed, false) != OK {
        return;
    }
    if h.has(SaveFeature::TileTypes) {
        h.load_part(WorldPart::TileTypes, false);
    }
}

// ---- the save

/// `count` ids after their count, until the first failed write.
fn write_ids<F: SaveIo + ?Sized>(h: &mut F, ids: &[u32]) -> i32 {
    let mut result = h.write_ulong(ids.len() as u32);
    for &id in ids {
        if result != OK {
            break;
        }
        result = h.write_ulong(id);
    }
    result
}

fn ids_of<H: WorldHost + ?Sized>(h: &mut H, units: &[u64]) -> Vec<u32> {
    units.iter().map(|&u| h.unit_id(u)).collect()
}

/// `SaveUnitOrder`.
fn save_unit_order<H: WorldHost + ?Sized>(h: &mut H) {
    let chain = h.chain();
    let chain = ids_of(h, &chain);
    let mut result = write_ids(h, &chain);
    for l in StepList::SAVE_ORDER {
        if result != OK {
            break;
        }
        let units = h.step_list(l);
        let ids = ids_of(h, &units);
        result = write_ids(h, &ids);
    }
}

/// Forest renewals and the immediately following AI cursor belong to the
/// same simulation instant. No World references cross file writes.
pub struct SavedTimers {
    pub forests: Vec<ForestRenewal>,
    pub schedule: SavedSchedule,
}

/// `SaveForests`.
fn save_forests<H: WorldHost + ?Sized>(h: &mut H, forests: Vec<ForestRenewal>) {
    let mut result = h.write_ulong(forests.len() as u32);
    for (renewal, tiles) in forests {
        if result != OK {
            break;
        }
        result = h.write_ulong(renewal);
        if result == OK {
            result = h.write_ulong(tiles.len() as u32);
        }
        for (x, y) in tiles {
            if result != OK {
                break;
            }
            result = h.write_long(x);
            if result == OK {
                result = h.write_long(y);
            }
        }
    }
}

/// `SaveAISchedule` (its writes' results ignored).
fn save_ai_schedule<H: WorldHost + ?Sized>(h: &mut H, saved: SavedSchedule) {
    h.write_ulong(saved.next_player);
    h.write_ulong(saved.next_time);
}

/// A sparse snapshot in grid order. Saves need only crowded tiles. Loads
/// inspect every requested index, even a single unit or a missing tile.
#[derive(Default)]
pub struct TileLists(std::collections::BTreeMap<u32, Vec<u64>>);

impl TileLists {
    fn snapshot<'a>(count: u32, saved: Option<&[(u32, Vec<u32>)]>, units: impl Fn(u32) -> &'a [u64]) -> Self {
        let mut tiles = Self::default();
        if let Some(saved) = saved {
            for (index, _) in saved {
                if *index >= count {
                    break;
                }
                tiles.0.insert(*index, units(*index).to_vec());
            }
        } else {
            for index in 0..count {
                let list = units(index);
                if list.len() >= 2 {
                    tiles.0.insert(index, list.to_vec());
                }
            }
        }
        tiles
    }

    pub fn capture(map: u64, saved: Option<&[(u32, Vec<u32>)]>) -> Self {
        super::rec::MapSource::Installed(map)
            .read(|_, map| {
                Self::snapshot((map.size() * map.size()) as u32, saved, |index| {
                    map.tile_by_grid_index(index as usize).map_or(&[], |tile| tile.units())
                })
            })
            .unwrap_or_default()
    }

    pub fn apply(map: u64, changes: &[(u32, Vec<u64>)]) {
        super::rec::MapSource::Installed(map).edit(|map| {
            for (index, units) in changes {
                if let Some(tile) = map.tile_by_grid_index_mut(*index as usize) {
                    for (slot, &unit) in units.iter().enumerate() {
                        tile.set_unit_at(slot, unit);
                    }
                }
            }
        });
    }
}

/// Version 0.283 saves the entire grid, including holes, in row-major runs.
/// The published map can be different from the most recently installed one.
pub fn terrain_runs(map: u64) -> (i32, Vec<(u32, i32)>) {
    super::rec::MapSource::Installed(map)
        .read(|_, map| {
            let size = map.size() as i32;
            let mut runs = Vec::new();
            for i in 0..size * size {
                let kind = map.tile_by_grid_index(i as usize).map_or(-1, |tile| tile.terrain_type());
                match runs.last_mut() {
                    Some((count, prev)) if *prev == kind => *count += 1,
                    _ => runs.push((1, kind)),
                }
            }
            (size, runs)
        })
        .unwrap_or_default()
}

pub fn restore_terrain(map: u64, types: &[i32]) {
    super::rec::MapSource::Installed(map).edit(|map| {
        let size = map.size() as i32;
        if types.len() as i32 != size.wrapping_mul(size) {
            return;
        }
        for (i, &kind) in types.iter().enumerate() {
            if kind >= 0 {
                if let Some(tile) = map.tile_by_grid_index_mut(i) {
                    tile.set_terrain_type(kind);
                }
            }
        }
    });
}

/// `SaveTileOrder`: every tile with two units or more (a node without a unit as id -1); the writes' results ignored.
fn save_tile_order<H: WorldHost + ?Sized>(h: &mut H) {
    let TileLists(nodes) = h.tile_lists(None);
    let tiles: Vec<_> = nodes
        .into_iter()
        .map(|(index, units)| {
            let ids: Vec<_> =
                units.into_iter().map(|unit| if unit == 0 { u32::MAX } else { h.unit_id(unit) }).collect();
            (index, ids)
        })
        .collect();
    h.write_ulong(tiles.len() as u32);
    for (index, ids) in tiles {
        h.write_ulong(index);
        h.write_ulong(ids.len() as u32);
        for id in ids {
            h.write_ulong(id);
        }
    }
}

/// `SaveRegionOrder`: the combat lane's words as the unsigned longs they were (0xffffffff as -1).
fn save_region_order<H: WorldHost + ?Sized>(h: &mut H) {
    let words = h.region_order();
    for w in words {
        h.write_ulong(w);
    }
}

/// `SaveGhosts`: each unit's record (a simple unit: no placement, not built); the writes' results ignored.
fn save_ghosts<H: WorldHost + ?Sized>(h: &mut H) {
    let (units, complex) = h.ghosts();
    h.write_ulong(units.len() as u32);
    for (i, &unit) in units.iter().enumerate() {
        let is_complex = i < complex;
        let g = h.ghost_fields(unit, is_complex);
        h.write_ulong(g.id);
        h.write_ulong(g.unit_type);
        h.write_ulong(g.player);
        h.write_long(g.hit_points);
        h.write_long(g.tile_x);
        h.write_long(g.tile_y);
        h.write_bool(is_complex && g.is_built);
        for v in g.placement.into_iter().flatten() {
            h.write_float(if is_complex { v } else { 0.0 });
        }
        h.write_ulong(g.resource_type);
        h.write_long(g.resource_amount);
        h.write_bool(is_complex);
    }
}

/// `SavePlayerUnitOrder`.
fn save_player_unit_order<H: WorldHost + ?Sized>(h: &mut H) {
    let players = h.player_count();
    let mut result = h.write_ulong(players);
    let mut p: u32 = 0;
    while p < players && result == OK {
        let ids = h.player_unit_ids(p);
        result = write_ids(h, &ids);
        p += 1;
    }
}

/// `EEPWorldHelper::Save`'s running state (from 0.254): the parts the version has.
pub fn save_live<H: WorldHost + ?Sized>(h: &mut H) {
    save_unit_order(h);
    let SavedTimers { forests, schedule } = h.timers();
    save_forests(h, forests);
    if !h.has(SaveFeature::RunningState) {
        return;
    }
    save_ai_schedule(h, schedule);
    h.save_part(WorldPart::PathRunning);
    h.save_part(WorldPart::AreaEffects);
    save_tile_order(h);
    if h.has(SaveFeature::RegionOrder) {
        save_region_order(h);
    }
    if h.has(SaveFeature::ExperimentTimers) {
        h.save_part(WorldPart::ExperimentTimers);
    }
    if h.has(SaveFeature::Towns) {
        h.save_part(WorldPart::Towns);
    }
    if h.has(SaveFeature::Ghosts) {
        save_ghosts(h);
    }
    if h.has(SaveFeature::ContinentRegions) {
        h.save_part(WorldPart::ContinentRegions);
    }
    if h.has(SaveFeature::ResourceState) {
        h.save_part(WorldPart::ResourceState);
    }
    if h.has(SaveFeature::PlayerUnitOrder) {
        save_player_unit_order(h);
    }
    if h.has(SaveFeature::PathSearches) {
        h.save_part(WorldPart::PathSearches);
    }
    if h.has(SaveFeature::ActiveGroups) {
        h.save_part(WorldPart::ActiveGroups);
    }
    if h.has(SaveFeature::GraphSearches) {
        h.save_part(WorldPart::GraphSearches);
    }
    if h.has(SaveFeature::TechAllowed) {
        h.save_part(WorldPart::TechAllowed);
    }
    if h.has(SaveFeature::TileTypes) {
        h.save_part(WorldPart::TileTypes);
    }
}

// ---- the restores at the first tick

/// `RestoreUnitOrder`: the chain relinked in the saved order when it holds the same units x-sorted; the stepped
/// lists made the saved ones (a saved unit the load lacks left out), with their references.
fn restore_unit_order<H: WorldHost + ?Sized>(h: &mut H, chain: &[u32], lists: &[Vec<u32>; 3]) {
    let count = h.chain().len();
    let mut same = count == chain.len();
    let mut units: Vec<u64> = Vec::new();
    let mut last_x: Option<i32> = None;
    for &id in chain {
        if !same {
            break;
        }
        let unit = h.unit(id);
        same = unit != 0 && h.in_chain(unit);
        if same {
            let x = h.tile_x(unit);
            same = last_x.is_none_or(|l| l <= x);
            last_x = Some(x);
        }
        units.push(unit);
    }
    if same {
        let mut prev = 0u64;
        for &unit in &units {
            h.link(unit, prev);
            prev = unit;
        }
    } else {
        h.debug("EEPWorldHelper: the loaded units are not the saved ones: their order is the load's\n");
    }
    for (l, saved) in StepList::SAVE_ORDER.into_iter().zip(lists) {
        let mut order: Vec<u64> = Vec::new();
        for &id in saved {
            let unit = h.complex(id);
            if unit != 0 && !order.contains(&unit) {
                order.push(unit);
            } else if unit == 0 {
                h.debug(&format!("EEPWorldHelper: saved stepped unit {id} is not in the loaded game\n"));
            }
        }
        let current = h.step_list(l);
        for &unit in &current {
            if !order.contains(&unit) {
                h.drop_step(l, unit);
            }
        }
        for &unit in &order {
            if !current.contains(&unit) {
                h.add_step(l, unit);
            }
        }
        h.set_step_list(l, &order);
    }
}

/// The forests' renewals to the rebuilt forest on each saved forest's tiles.
fn restore_forests<H: WorldHost + ?Sized>(h: &mut H, forests: &[ForestRenewal]) {
    let mut same = true;
    for (renewal, tiles) in forests {
        let mut done: Vec<u64> = Vec::new();
        for &(x, y) in tiles {
            let forest = h.forest_at(x, y);
            if forest == 0 || done.contains(&forest) {
                continue;
            }
            done.push(forest);
            h.set_renewal(forest, *renewal);
            same = same && h.forest_size(forest) == tiles.len();
        }
    }
    if !same {
        h.debug("EEPWorldHelper: a rebuilt forest is not the saved one: its renewal is the saved forest's\n");
    }
}

/// `RestoreTileOrder`: each tile holding the saved units, its nodes given them in the saved order.
fn restore_tile_order<H: WorldHost + ?Sized>(h: &mut H, tiles: &[(u32, Vec<u32>)]) {
    let TileLists(mut lists) = h.tile_lists(Some(tiles));
    let mut changes = Vec::new();
    let mut other: u32 = 0;
    for (index, ids) in tiles {
        let Some(nodes) = lists.get_mut(index) else {
            break;
        };
        let mut units: Vec<u64> = Vec::new();
        if nodes.len() == ids.len() {
            for &id in ids {
                let mut found = 0u64;
                for &unit in nodes.iter() {
                    if found != 0 {
                        break;
                    }
                    if unit != 0 && h.unit_id(unit) == id && !units.contains(&unit) {
                        found = unit;
                    }
                }
                if found == 0 {
                    break;
                }
                units.push(found);
            }
        }
        if units.len() != nodes.len() || units.len() != ids.len() {
            other += 1;
            continue;
        }
        nodes.copy_from_slice(&units);
        changes.push((*index, units));
    }
    h.set_tile_lists(&changes);
    if other != 0 {
        h.debug(&format!(
            "EEPWorldHelper: {other} tiles hold other units than the saved ones: their order is the load's\n"
        ));
    }
}

/// `RestoreRegionOrder`: the combat lane's restore of each saved region.
fn restore_region_order<H: WorldHost + ?Sized>(h: &mut H, regions: &[(u32, Vec<u32>)]) {
    let mut other: u32 = 0;
    for (index, ids) in regions {
        let restored = h.restore_region(*index, ids);
        if restored < 0 {
            break;
        }
        other += (restored == 0) as u32;
    }
    if other != 0 {
        h.debug(&format!(
            "EEPWorldHelper: {other} map regions hold other units than the saved ones: their order is the load's\n"
        ));
    }
}

/// `RestorePlayerUnitOrder`: the player's units in the saved order, then any the save did not list after the last
/// unit of its bucket; each bucket's first unit follows.
fn restore_player_unit_order<H: WorldHost + ?Sized>(h: &mut H, player: u32, ids: &[u32]) {
    if player < h.player_count() && !h.restore_player_units(player, ids) {
        h.debug(&format!(
            "EEPWorldHelper: player {player}'s saved units are not its list's: their order is the load's\n"
        ));
    }
}

/// Transfer temporary references to the first-tick owner. Releasing each unit
/// can re-enter the simulation, so the records must stay available until then.
pub fn take_ghost_references(world: &mut crate::World) -> Vec<usize> {
    std::mem::take(&mut world.world_save_ghosts.made)
}

/// Only discard the records after all previous references have been released.
pub fn clear_ghost_records(world: &mut crate::World) {
    world.world_save_ghosts.records.clear();
}

/// One part put back at the first tick.
pub fn restore<H: WorldHost + ?Sized>(h: &mut H, pending: &Pending) {
    match pending {
        Pending::UnitOrder(chain, lists) => restore_unit_order(h, chain, lists),
        Pending::Forests(forests) => restore_forests(h, forests),
        Pending::TileOrder(tiles) => restore_tile_order(h, tiles),
        Pending::RegionOrder(regions) => restore_region_order(h, regions),
        Pending::PlayerUnitOrder(orders) => {
            for (p, ids) in orders.iter().enumerate() {
                restore_player_unit_order(h, p as u32, ids);
            }
        }
    }
}

/// Classify the initialized object, not the saved format's complex flag.
/// Old saves may encode a simple resource as a complex ghost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GhostHandle {
    pub unit: u64,
    pub complex: u64,
}
impl GhostHandle {
    fn new(unit: u64, u: &crate::world::Unit) -> Self {
        use super::kinds::{object_kinds_of, EE_OBJECT_KIND_COMPLEX_UNIT};
        let complex = object_kinds_of(u.rts.mObjectKind.mValue) & EE_OBJECT_KIND_COMPLEX_UNIT != 0;
        Self { unit, complex: if complex { unit } else { 0 } }
    }
}

/// Restore the saved fields after initialization has run. A used-up resource
/// keeps its tile for terrain queries without joining the tile's chain.
impl RecordUpdate for EeUnitsWorldGhost {
    type Output = GhostHandle;
    fn apply(self, world: &mut crate::World, unit: u64) -> GhostHandle {
        let g = self;
        let tile = world.map().map(|map| {
            map.tile(i64::from(g.tile_x), i64::from(g.tile_y))
                .map(|_| crate::ids::TilePos::new(g.tile_x as u16, g.tile_y as u16))
        });
        let u = world.units_mut().get_by_handle_mut(unit).expect("new ghost unit");
        if g.is_complex {
            u.complex.mIsBuilt = g.is_built;
            u.physical_model.location.m = g.placement;
        } else if let Some(tile) = tile {
            u.rts.mTile = tile;
        }
        u.rts.mUnitID = g.id;
        u.unit.mHitPoints = g.hit_points;
        u.rts.mTileX = g.tile_x;
        u.rts.mTileY = g.tile_y;
        if g.resource_type != u32::MAX {
            u.unit.mResourceType = g.resource_type;
            u.unit.mResourceAmount = g.resource_amount;
        }
        u.rts.mIsValid = false;
        let restored = GhostHandle::new(unit, u);
        if g.id != u32::MAX {
            world.unit_ids.register(g.id, unit as usize);
        }
        world.world_save_ghosts.made.push(unit as usize);
        restored
    }
}

pub(super) struct GhostInit {
    pub record: EeUnitsWorldGhost,
    class: u64,
    player: u64,
}

impl GhostInit {
    /// Resolve against the loading roster, including players pending installation.
    fn lookup(w: &crate::World, id: u32) -> Option<Self> {
        let ghost = w.world_save_ghosts.records.iter().find(|r| r.id == id)?;
        let class = w.unit_classes().handle_at(ghost.unit_type as usize)?;
        let view = crate::world::WorldView::from_world(w)?;
        if u64::from(ghost.player) >= view.num_players() {
            return None;
        }
        let player = *view.rts().get().mPlayers.get(ghost.player as usize)? as u64;
        Self::new(*ghost, class, player)
    }

    fn new(record: EeUnitsWorldGhost, class: u64, player: u64) -> Option<Self> {
        (class != 0 && player != 0).then_some(Self { record, class, player })
    }

    /// Constructors reenter the world. Only the saved values survive the borrow.
    #[cfg(not(test))]
    pub(super) fn create(&self) -> u64 {
        use super::{eu_more, u12a_small};
        if self.record.is_complex {
            let unit = u12a_small::game::create_unit();
            eu_more::init_complex(&mut eu_more::game::Game, unit, self.class, self.player);
            unit
        } else {
            eu_more::game::create_unit(self.class, [-10000; 2], self.player)
        }
    }
}

pub(super) enum GhostRequest {
    Ready(GhostHandle),
    Create(GhostInit),
}

pub(super) fn request_ghost(world: &crate::World, id: u32) -> GhostRequest {
    for &handle in &world.world_save_ghosts.made {
        if let Some(u) = world.units().get_by_handle(handle as u64) {
            if u.rts.mUnitID == id {
                return GhostRequest::Ready(GhostHandle::new(handle as u64, u));
            }
        }
    }
    match GhostInit::lookup(world, id) {
        Some(init) => GhostRequest::Create(init),
        None => GhostRequest::Ready(GhostHandle::default()),
    }
}

/// A live bucket entry wins if it satisfies the requested object kind.
/// In particular a simple resource cannot stand in for complex storage.
fn saved_goal_target(world: &crate::World, id: u32, live: u64, complex: bool) -> GhostRequest {
    if let Some(unit) = world.units().get_by_handle(live) {
        let handle = GhostHandle::new(live, unit);
        if !complex || handle.complex != 0 {
            return GhostRequest::Ready(handle);
        }
    }
    request_ghost(world, id)
}

#[cfg(not(test))]
pub(super) fn restore_goal_target(id: u32, complex: bool) -> u64 {
    let Some(request) =
        super::player_units::UnitQuery::WorldId(id).read(|world, live| saved_goal_target(world, id, live, complex))
    else {
        return 0;
    };
    // A constructor may reenter. Only the owned request leaves the read.
    let handle = match request {
        GhostRequest::Ready(ghost) => ghost,
        GhostRequest::Create(init) => {
            let unit = init.create();
            init.record.commit(unit)
        }
    };
    if complex {
        handle.complex
    } else {
        handle.unit
    }
}

#[cfg(test)]
#[path = "world_save_tests.rs"]
mod tests;
