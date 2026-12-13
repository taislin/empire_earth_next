//! The placement's and resource centres' host in the game ([`PlaceHost`] over `ee_cp_place_host` and
//! `ee_cp_center_host`, EEComputerPlayer.cpp) and the entry points the C++ classes forward to. Absent from a
//! test binary.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast)]
#![allow(clippy::too_many_arguments)]

use super::events::{self as ev, PlayerHost};
use super::fields::EeCpFields;
use super::file::SaveFile;
use super::lists;
use super::place_capture as pc;
use super::place_host::{EeCpUnitInfo, PlaceHost, Rect, RectFilter, Tile};
use super::placement::{self as pl, EeCpPlaceResult, EeCpPlacement};

/// What the C++ hands every call: the computer player and its placement.
#[derive(Clone)]
pub struct EeCpPlaceCtx {
    /// None for placement operations that have no player.
    pub(crate) session: Option<std::sync::Arc<crate::ai::Session>>,
    /// the `EEComputerPlayer*` (its `EEPlayer*`: the first base)
    pub player: u64,
    /// `mPlayerID`
    pub player_id: u32,
    /// owned placement object (`None`: no placement)
    pub placement: Option<std::sync::Arc<super::placement::EeCpPlacementObj>>,
    /// `EESimCaptureRecord::Active()`: the tile lists go through the noted entry points (their TEST ONLY notes)
    pub capture: u8,
}

impl EeCpPlaceCtx {
    /// Keep references inside a single world borrow. Resolve again after any
    /// engine callback, since it can replace the player or its lists.
    pub(crate) fn read_fields<R>(&self, read: impl FnOnce(&EeCpFields) -> R) -> R {
        crate::units::player::with_player(self.player, |p| read(&p.computer().expect("computer player").fields))
            .expect("registered player")
    }

    pub(crate) fn edit_fields<R>(&self, edit: impl FnOnce(&mut EeCpFields) -> R) -> R {
        crate::units::player::with_player_mut(self.player, |p| {
            edit(&mut p.computer_mut().expect("computer player").fields)
        })
        .expect("registered player")
    }

    /// The record's centres' handles, in order (taken before the forwarders run).
    pub fn center_handles(&self) -> Vec<u64> {
        self.read_fields(|r| r.lists().handles().collect())
    }
    /// Reads or writes the placement's town centre tile (`None` when the player has no placement).
    pub(crate) fn town_tile(&self) -> Option<Tile> {
        self.town_access(None)
    }
    pub(crate) fn town_access(&self, set: Option<(usize, i32)>) -> Option<Tile> {
        let p = self.placement.as_ref()?;
        if let Some((k, v)) = set {
            p.town[k].store(v, std::sync::atomic::Ordering::Relaxed);
        }
        Some(p.town_tile())
    }
    pub(crate) fn set_town_tile(&self, t: Tile) {
        self.town_access(Some((0, t[0])));
        self.town_access(Some((1, t[1])));
    }
}

/// One host operation's values.
#[derive(Default)]
pub struct EeCpPlaceIo {
    /// up to six integer arguments and results
    pub v: [i64; 6],
    /// float results
    pub f: [f32; 3],
    /// UNIT_INFO's result
    pub unit: EeCpUnitInfo,
    /// the list an operation starts from (pairs of x, y)
    pub input: Vec<[i64; 2]>,
    /// the list an operation pushes onto
    pub list: Vec<[i64; 2]>,
}

// ---- the host operations (`op`; `a`, `b` objects, `io.v` values). The placement's (EEComputerPlayer.cpp):
pub const EE_CP_PLACE_EPOCH: i32 = 1;
pub const EE_CP_PLACE_PASSABILITY: i32 = 2;
/// `mUnitClassUpgrades[v0]->mRange` into `f0`
pub const EE_CP_PLACE_RANGE: i32 = 3;
/// `GetTechTree()->Get(v0)`: its `mData->mKind` into `v0`, whether there is one returned
pub const EE_CP_PLACE_TECH_KIND: i32 = 4;
pub const EE_CP_PLACE_HAS_PATHFINDING: i32 = 5;
/// the player's units from `mFirstUnit` (pushed)
pub const EE_CP_PLACE_OWN_UNITS: i32 = 8;
/// player 0's units (pushed); 0 returned without a player 0
pub const EE_CP_PLACE_NATURE_UNITS: i32 = 10;
/// `mTowns`: (continent or -1 for a null town, the hull centre packed x << 32 | y) pushed
pub const EE_CP_PLACE_TOWNS: i32 = 11;
pub const EE_CP_PLACE_HAS_PLAYER0: i32 = 13;
/// `gWorld.GetUnit(v0)`
pub const EE_CP_PLACE_WORLD_UNIT: i32 = 14;
/// unit `a` into `io.unit`
pub const EE_CP_PLACE_UNIT_INFO: i32 = 15;
pub const EE_CP_PLACE_CLASS_COUNT: i32 = 17;
pub const EE_CP_PLACE_CLASS_EXISTS: i32 = 18;
pub const EE_CP_PLACE_CLASS_TILE_SIZE: i32 = 19;
pub const EE_CP_PLACE_CLASS_TERRAIN: i32 = 20;
pub const EE_CP_PLACE_CLASS_TECHNOLOGY: i32 = 21;
pub const EE_CP_PLACE_HAS_MAP: i32 = 22;
/// `GetTileAtLocation(v0, v1)`'s terrain (-1: no tile)
pub const EE_CP_PLACE_TILE_TERRAIN: i32 = 24;
/// `GetTile(v0, v1)`'s terrain (-1: no tile)
pub const EE_CP_PLACE_MAP_TILE_TERRAIN: i32 = 25;
/// `GetTileAtLocation(v0, v1)`: -1 no tile, 1 its `mUnits` NULL, 0 not
pub const EE_CP_PLACE_TILE_FREE: i32 = 26;
pub const EE_CP_PLACE_IS_EDGE: i32 = 27;
pub const EE_CP_PLACE_LARGEST_CONTINENT: i32 = 28;
pub const EE_CP_PLACE_CONTINENT_FROM_ID: i32 = 29;
pub const EE_CP_PLACE_CONTINENT_BY_ID: i32 = 30;
pub const EE_CP_PLACE_CONTINENT_AT: i32 = 31;
pub const EE_CP_PLACE_CONTINENT_ID: i32 = 32;
pub const EE_CP_PLACE_CONTINENT_FLAG: i32 = 33;
/// continent `a`'s `GetShoreNextTo(v0, tiles)` on the input tiles (the result pushed)
pub const EE_CP_PLACE_SHORE_NEXT_TO: i32 = 34;
pub const EE_CP_PLACE_SHORE_TILES: i32 = 35;
/// continent (`v0` 0) or choke point (`v0` 1) `a`'s `GetHullCenter()` into `v0`, `v1`
pub const EE_CP_PLACE_HULL_CENTER: i32 = 36;
pub const EE_CP_PLACE_ARE_CONNECTED: i32 = 37;
pub const EE_CP_PLACE_TILE_CONTINENT: i32 = 38;
pub const EE_CP_PLACE_UNIT_CONTINENT: i32 = 39;
pub const EE_CP_PLACE_CONTINENT_ID_AT: i32 = 40;
pub const EE_CP_PLACE_CHOKE_AT: i32 = 41;
pub const EE_CP_PLACE_HILL_AT: i32 = 42;
pub const EE_CP_PLACE_PATH_AREA_AT: i32 = 43;
pub const EE_CP_PLACE_UNIT_PATH_AREA: i32 = 44;
pub const EE_CP_PLACE_CHOKE_POINTS: i32 = 45;
/// area `a`'s `GetHullBounds()` into `v0..v3` (left, top, right, bottom)
pub const EE_CP_PLACE_HULL_BOUNDS: i32 = 46;
/// choke point `a`'s `GetTileSet().BuildPointList(tiles, 1)` on the input tiles
pub const EE_CP_PLACE_CHOKE_TILES: i32 = 47;
pub const EE_CP_PLACE_FACING_QUARTER: i32 = 49;
pub const EE_CP_PLACE_SITE_THREAT: i32 = 50;
/// `EEGetUnitsInRectangle(rect v0..v3, units, filter v4, true)` on the input units
pub const EE_CP_PLACE_UNITS_IN_RECT: i32 = 52;
pub const EE_CP_PLACE_RANDOM: i32 = 53;
pub const EE_CP_PLACE_SPACE_DOCK_OPEN: i32 = 54;
/// `std::sort` of the input keys: the order into `io.order`
pub const EE_CP_PLACE_SORT: i32 = 55;
// the centres' world (EEComputerPlayer.cpp; `a`, `b` units)
/// unit `a`'s `DistanceSquaredToUnit(b)` into `f0`
pub const EE_CP_CENTER_DISTANCE_TO_UNIT: i32 = 107;
pub const EE_CP_CENTER_HAS_AREA_EFFECT: i32 = 108;
/// unit `a`'s morale-from-buildings effect: found returned, its radius in `f0`
pub const EE_CP_CENTER_MORALE_RADIUS: i32 = 109;
/// the same recounted: found returned, level `v0`, maximum `v1`, radius `f0`
pub const EE_CP_CENTER_MORALE_RECOUNT: i32 = 110;
/// class `v0`'s upgrade's four area effect templates into `v0..v3`
pub const EE_CP_CENTER_EFFECT_TEMPLATES: i32 = 111;
pub const EE_CP_CENTER_TEMPLATE_RADIUS: i32 = 112;
/// unit `a`'s `Reference()`, `Dereference()`
pub const EE_CP_CENTER_UNIT_REFERENCE: i32 = 113;
pub const EE_CP_CENTER_UNIT_DEREFERENCE: i32 = 114;
/// `dynamic_cast<EEComplexUnit*>(gWorld.GetUnit(v0))` as its `EEUnit*`
pub const EE_CP_CENTER_WORLD_COMPLEX: i32 = 115;

// the player's (EEComputerPlayer.cpp; `a`, `b` units or centres)
pub const EE_CP_PLAYER_BEHAVIOR_FLOAT: i32 = 300;
pub const EE_CP_PLAYER_BASE_POP_LIMIT: i32 = 301;
pub const EE_CP_PLAYER_TEAM_WONDERS: i32 = 305;
pub const EE_CP_PLAYER_NUM_PLAYERS: i32 = 307;
/// player `v0`: -1 none, else `IsHuman()`
pub const EE_CP_PLAYER_HUMAN: i32 = 308;
pub const EE_CP_PLAYER_POPULATION: i32 = 309;
pub const EE_CP_PLAYER_HANDLE: i32 = 310;
pub const EE_CP_PLAYER_PATH_AREA_ID: i32 = 311;
pub const EE_CP_PLAYER_UNIT_CONTINENT_AT: i32 = 312;
pub const EE_CP_PLAYER_IS_EPOCH: i32 = 325;
pub const EE_CP_PLAYER_UNIT_IS_BUILDING: i32 = 326;
pub const EE_CP_PLAYER_UNIT_OBSOLETE: i32 = 328;
pub const EE_CP_PLAYER_SEEN_BY: i32 = 329;
pub const EE_CP_PLAYER_KILL: i32 = 330;
pub const EE_CP_PLAYER_IS_TRANSPORT: i32 = 331;

// (the context's placement pointer is opaque to the C++, which only hands it back)

/// One host operation by its number's range: the player's from 300, the centres' from 100, the placement's.
pub(crate) fn host_call(ctx: &EeCpPlaceCtx, op: i32, a: u64, b: u64, io: &mut EeCpPlaceIo) -> i64 {
    if let Some(r) = super::place_world::place_op(ctx, op, a, b, io) {
        return r;
    }
    host_cpp(ctx, op, a, b, io)
}

/// One one-statement host operation (no multi-statement Rust answer first): [`host_call`]'s, and the cases
/// `place_world.rs` asks: player_world.rs's in Rust, the rest EEPlayer.cpp's (player/tech round 10: the player's,
/// the placement's and the centres' hosts were EEComputerPlayer.cpp's).
pub(crate) fn host_cpp(ctx: &EeCpPlaceCtx, op: i32, a: u64, b: u64, io: &mut EeCpPlaceIo) -> i64 {
    if let Some(r) = super::player_world::cpp_op(ctx, op, a, b, io) {
        return r;
    }
    // SAFETY: `ctx` and `io` are live for the host call.
    (crate::host::game().ee_cp_player_host)(ctx, op, a, b, io)
}

/// An operation's empty values.
pub(crate) fn place_io() -> EeCpPlaceIo {
    EeCpPlaceIo::default()
}

struct Game<'a> {
    ctx: &'a EeCpPlaceCtx,
    scopes: Vec<Option<pc::EeCpPlaceScope>>,
    #[allow(clippy::vec_box)]
    pending_centers: Vec<Box<lists::CpCenter>>,
}

impl<'a> Game<'a> {
    fn ctx(&self) -> &EeCpPlaceCtx {
        self.ctx
    }
    fn town_slot(&self, set: Option<Tile>) -> Tile {
        if let Some(t) = set {
            self.ctx().set_town_tile(t);
            t
        } else {
            self.ctx().town_tile().expect("ee_sim::cp: placement town tile")
        }
    }
    fn io() -> EeCpPlaceIo {
        EeCpPlaceIo::default()
    }
    fn call(&mut self, op: i32, a: u64, b: u64, io: &mut EeCpPlaceIo) -> i64 {
        host_call(self.ctx, op, a, b, io)
    }
    fn q(&mut self, op: i32, a: u64, v: &[i64]) -> i64 {
        let mut io = Self::io();
        io.v[..v.len()].copy_from_slice(v);
        self.call(op, a, 0, &mut io)
    }
    fn qf(&mut self, op: i32, a: u64, b: u64, v: &[i64]) -> (i64, EeCpPlaceIo) {
        let mut io = Self::io();
        io.v[..v.len()].copy_from_slice(v);
        let r = self.call(op, a, b, &mut io);
        (r, io)
    }
    /// An operation that pushes a list, from an input list of pairs.
    fn list(&mut self, op: i32, a: u64, v: &[i64], input: &[[i64; 2]]) -> (i64, Vec<[i64; 2]>) {
        let mut io = Self::io();
        io.v[..v.len()].copy_from_slice(v);
        io.input = input.to_vec();
        let r = self.call(op, a, 0, &mut io);
        (r, io.list)
    }
    fn tiles(&mut self, op: i32, a: u64, v: &[i64], input: &[Tile]) -> Vec<Tile> {
        let pairs: Vec<[i64; 2]> = input.iter().map(|t| [t[0] as i64, t[1] as i64]).collect();
        self.list(op, a, v, &pairs).1.into_iter().map(|p| [p[0] as i32, p[1] as i32]).collect()
    }
    fn handles(&mut self, op: i32, a: u64, v: &[i64], input: &[u64]) -> (i64, Vec<u64>) {
        let pairs: Vec<[i64; 2]> = input.iter().map(|&u| [u as i64, 0]).collect();
        let (r, out) = self.list(op, a, v, &pairs);
        (r, out.into_iter().map(|p| p[0] as u64).collect())
    }
    fn capture(&self) -> bool {
        self.ctx().capture != 0
    }
}

fn xy(t: Tile) -> [i64; 2] {
    [t[0] as i64, t[1] as i64]
}

impl PlaceHost for Game<'_> {
    fn player_id(&mut self) -> u32 {
        self.ctx().player_id
    }
    fn player_handle(&mut self) -> u64 {
        self.ctx().player
    }
    fn epoch(&mut self) -> i32 {
        self.q(EE_CP_PLACE_EPOCH, 0, &[]) as i32
    }
    fn drop_off_distance(&mut self) -> i32 {
        self.ctx().read_fields(|r| r.mDropOffDistance) as i32
    }
    fn tower_spacing(&mut self) -> f32 {
        self.ctx().read_fields(|r| r.mTowerSpacing)
    }
    fn town(&mut self) -> Tile {
        self.town_slot(None)
    }
    fn set_town(&mut self, t: Tile) {
        self.town_slot(Some(t));
    }
    fn passability(&mut self) -> i32 {
        self.q(EE_CP_PLACE_PASSABILITY, 0, &[]) as i32
    }
    fn range(&mut self, class: i32) -> f32 {
        self.qf(EE_CP_PLACE_RANGE, 0, 0, &[class as i64]).1.f[0]
    }
    fn tech_kind(&mut self, id: i32) -> Option<i32> {
        let (r, io) = self.qf(EE_CP_PLACE_TECH_KIND, 0, 0, &[id as i64]);
        (r != 0).then_some(io.v[0] as i32)
    }
    fn has_pathfinding(&mut self) -> bool {
        self.q(EE_CP_PLACE_HAS_PATHFINDING, 0, &[]) != 0
    }
    fn claim_range_on(&mut self) -> bool {
        crate::ai::personality::claim_range_on(self.ctx().player_id as u64)
    }
    fn claim_range(&mut self) -> i32 {
        crate::ai::personality::CLAIM_RANGE as i32
    }
    fn own_units(&mut self) -> Vec<u64> {
        self.handles(EE_CP_PLACE_OWN_UNITS, 0, &[], &[]).1
    }
    fn units_of_type(&mut self, unit_type: i32, player_id: u32, units: &mut Vec<u64>) {
        crate::units::uu_ffi::player_units_of_type(unit_type, player_id as i32, units);
    }
    fn nature_units(&mut self) -> Option<Vec<u64>> {
        let (r, units) = self.handles(EE_CP_PLACE_NATURE_UNITS, 0, &[], &[]);
        (r != 0).then_some(units)
    }
    fn towns(&mut self) -> Vec<Option<(u16, Tile)>> {
        let (_, list) = self.list(EE_CP_PLACE_TOWNS, 0, &[], &[]);
        list.into_iter()
            .map(|p| (p[0] >= 0).then(|| (p[0] as u16, [(p[1] >> 32) as i32, p[1] as u32 as i32])))
            .collect()
    }
    fn centers(&mut self) -> Vec<u64> {
        self.ctx().center_handles()
    }
    fn center_units(&mut self, center: u64) -> Vec<u32> {
        if center == 0 {
            return Vec::new();
        }
        self.with_center(center, |c| c.units.clone())
    }
    fn center_unit(&mut self, center: u64) -> u32 {
        if center == 0 {
            return u32::MAX;
        }
        self.with_center(center, |c| c.main)
    }
    fn center_active(&mut self, center: u64) -> bool {
        self.with_center(center, |c| c.active)
    }
    fn center_set_order(&mut self, center: u64, ids: &[u32]) {
        self.with_center(center, |c| {
            for (slot, &id) in c.units.iter_mut().zip(ids) {
                *slot = id;
            }
        });
    }
    fn center_clear_units(&mut self, center: u64) {
        self.with_center(center, |c| c.units.clear());
    }
    fn center_add_unit(&mut self, center: u64, unit: u64) {
        lists::add_unit(self, center, unit);
    }
    fn center_restore_main(&mut self, center: u64, id: u32) -> i32 {
        if id as i32 != -1 {
            let u = self.world_complex_unit(id);
            let handle = if u != 0 { self.unit_handle(u) } else { lists::EE_CP_LISTS_NONE };
            self.with_center(center, |c| c.main = handle);
            let main = self.resolve(handle);
            if main != 0 {
                self.unit_reference(main);
            } else {
                return 3;
            }
        } else {
            self.with_center(center, |c| c.main = lists::EE_CP_LISTS_NONE);
        }
        0
    }
    fn with_center_mut(&mut self, center: u64, f: &mut dyn FnMut(&mut lists::CpCenter)) {
        if let Some(c) = self.pending_centers.iter_mut().find(|cc| lists::center_addr(cc) == center) {
            f(c);
            return;
        }
        self.ctx().edit_fields(|r| {
            if let Some(c) = r.lists_mut().center_mut(center) {
                f(c);
            }
        });
    }
    fn unit_reference(&mut self, unit: u64) {
        self.q(EE_CP_CENTER_UNIT_REFERENCE, unit, &[]);
    }
    fn unit_dereference(&mut self, unit: u64) {
        self.q(EE_CP_CENTER_UNIT_DEREFERENCE, unit, &[]);
    }
    fn unit_handle(&mut self, unit: u64) -> u32 {
        self.unit(unit).id
    }
    fn world_complex_unit(&mut self, id: u32) -> u64 {
        self.q(EE_CP_CENTER_WORLD_COMPLEX, 0, &[id as i64]) as u64
    }
    fn scope_open(&mut self, method: u32) -> u64 {
        let Some(s) = pc::scope_begin(self.ctx().player, method, false) else { return 0 };
        self.scopes.push(Some(s));
        self.scopes.len() as u64
    }
    fn scope_on(&mut self, scope: u64) -> bool {
        scope != 0
    }
    fn scope_word(&mut self, scope: u64, word: u32) {
        if let Some(Some(s)) = scope.checked_sub(1).and_then(|i| self.scopes.get_mut(i as usize)) {
            s.word(word);
        }
    }
    fn scope_unit(&mut self, scope: u64, unit: u64) {
        if let Some(Some(s)) = scope.checked_sub(1).and_then(|i| self.scopes.get_mut(i as usize)) {
            s.record_unit(unit);
        }
    }
    fn scope_close(&mut self, scope: u64) {
        let s = scope.checked_sub(1).and_then(|i| self.scopes.get_mut(i as usize)).and_then(Option::take);
        pc::scope_end(s, false);
    }
    fn has_player0(&mut self) -> bool {
        self.q(EE_CP_PLACE_HAS_PLAYER0, 0, &[]) != 0
    }
    fn resolve(&mut self, id: u32) -> u64 {
        crate::units::ffi::ee_units_resolve(id) as u64
    }
    fn world_unit(&mut self, id: u32) -> u64 {
        self.q(EE_CP_PLACE_WORLD_UNIT, 0, &[id as i64]) as u64
    }
    fn unit(&mut self, unit: u64) -> EeCpUnitInfo {
        if unit == 0 {
            return EeCpUnitInfo::default();
        }
        self.qf(EE_CP_PLACE_UNIT_INFO, unit, 0, &[]).1.unit
    }
    fn distance_to_unit(&mut self, a: u64, b: u64) -> f32 {
        self.qf(EE_CP_CENTER_DISTANCE_TO_UNIT, a, b, &[]).1.f[0]
    }
    fn class_count(&mut self) -> u32 {
        self.q(EE_CP_PLACE_CLASS_COUNT, 0, &[]) as u32
    }
    fn class_exists(&mut self, class: i32) -> bool {
        self.q(EE_CP_PLACE_CLASS_EXISTS, 0, &[class as i64]) != 0
    }
    fn class_tile_size(&mut self, class: i32) -> i32 {
        self.q(EE_CP_PLACE_CLASS_TILE_SIZE, 0, &[class as i64]) as i32
    }
    fn class_terrain(&mut self, class: i32, terrain: i32) -> bool {
        self.q(EE_CP_PLACE_CLASS_TERRAIN, 0, &[class as i64, terrain as i64]) != 0
    }
    fn class_technology(&mut self, class: i32) -> i32 {
        self.q(EE_CP_PLACE_CLASS_TECHNOLOGY, 0, &[class as i64]) as i32
    }
    fn has_map(&mut self) -> bool {
        self.q(EE_CP_PLACE_HAS_MAP, 0, &[]) != 0
    }
    fn map_flags(&mut self) -> u32 {
        map_characteristics().unwrap_or(0)
    }
    fn tile_terrain(&mut self, t: Tile) -> Option<i32> {
        let r = self.q(EE_CP_PLACE_TILE_TERRAIN, 0, &xy(t));
        (r >= 0).then_some(r as i32)
    }
    fn map_tile_terrain(&mut self, t: Tile) -> Option<i32> {
        let r = self.q(EE_CP_PLACE_MAP_TILE_TERRAIN, 0, &xy(t));
        (r >= 0).then_some(r as i32)
    }
    fn tile_free(&mut self, t: Tile) -> Option<bool> {
        let r = self.q(EE_CP_PLACE_TILE_FREE, 0, &xy(t));
        (r >= 0).then_some(r != 0)
    }
    fn is_edge(&mut self, t: Tile) -> bool {
        self.q(EE_CP_PLACE_IS_EDGE, 0, &xy(t)) != 0
    }
    fn largest_continent(&mut self, kind: i32) -> i32 {
        self.q(EE_CP_PLACE_LARGEST_CONTINENT, 0, &[kind as i64]) as i32
    }
    fn continent_from_id(&mut self, id: u16) -> u64 {
        self.q(EE_CP_PLACE_CONTINENT_FROM_ID, 0, &[id as i64]) as u64
    }
    fn continent_by_id(&mut self, id: u16) -> u64 {
        self.q(EE_CP_PLACE_CONTINENT_BY_ID, 0, &[id as i64]) as u64
    }
    fn continent_at(&mut self, t: Tile) -> u64 {
        self.q(EE_CP_PLACE_CONTINENT_AT, 0, &xy(t)) as u64
    }
    fn continent_id(&mut self, continent: u64) -> u16 {
        self.q(EE_CP_PLACE_CONTINENT_ID, continent, &[]) as u16
    }
    fn continent_flag(&mut self, a: u16, b: u16) -> bool {
        self.q(EE_CP_PLACE_CONTINENT_FLAG, 0, &[a as i64, b as i64]) != 0
    }
    fn shore_next_to(&mut self, continent: u64, id: u16, tiles: &mut Vec<Tile>) {
        *tiles = self.tiles(EE_CP_PLACE_SHORE_NEXT_TO, continent, &[id as i64], tiles);
    }
    fn shore_tiles(&mut self, continent: u64) -> Vec<Tile> {
        self.tiles(EE_CP_PLACE_SHORE_TILES, continent, &[], &[])
    }
    fn hull_center(&mut self, area: u64, choke: bool) -> Tile {
        let io = self.qf(EE_CP_PLACE_HULL_CENTER, area, 0, &[choke as i64]).1;
        [io.v[0] as i32, io.v[1] as i32]
    }
    fn are_connected(&mut self, a: u64, b: u64, flags: i32) -> bool {
        self.qf(EE_CP_PLACE_ARE_CONNECTED, a, b, &[flags as i64]).0 != 0
    }
    fn tile_continent(&mut self, t: Tile) -> u16 {
        self.q(EE_CP_PLACE_TILE_CONTINENT, 0, &xy(t)) as u16
    }
    fn unit_continent(&mut self, unit: u64) -> u16 {
        self.q(EE_CP_PLACE_UNIT_CONTINENT, unit, &[]) as u16
    }
    fn continent_id_at(&mut self, t: Tile) -> u16 {
        self.q(EE_CP_PLACE_CONTINENT_ID_AT, 0, &xy(t)) as u16
    }
    fn choke_at(&mut self, t: Tile) -> bool {
        self.q(EE_CP_PLACE_CHOKE_AT, 0, &xy(t)) != 0
    }
    fn hill_at(&mut self, t: Tile) -> bool {
        self.q(EE_CP_PLACE_HILL_AT, 0, &xy(t)) != 0
    }
    fn path_area_at(&mut self, t: Tile) -> u64 {
        self.q(EE_CP_PLACE_PATH_AREA_AT, 0, &xy(t)) as u64
    }
    fn unit_path_area(&mut self, unit: u64) -> u64 {
        self.q(EE_CP_PLACE_UNIT_PATH_AREA, unit, &[]) as u64
    }
    fn choke_points(&mut self, id: u16) -> Vec<u64> {
        self.handles(EE_CP_PLACE_CHOKE_POINTS, 0, &[id as i64], &[]).1
    }
    fn hull_bounds(&mut self, area: u64) -> Rect {
        let io = self.qf(EE_CP_PLACE_HULL_BOUNDS, area, 0, &[]).1;
        Rect { left: io.v[0] as i32, top: io.v[1] as i32, right: io.v[2] as i32, bottom: io.v[3] as i32 }
    }
    fn choke_point_tiles(&mut self, choke: u64, tiles: &mut Vec<Tile>) {
        *tiles = self.tiles(EE_CP_PLACE_CHOKE_TILES, choke, &[], tiles);
    }
    fn block_takes(&mut self, unit_type: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
        crate::units::uu_ffi::ee_units_uu_block_takes(self.ctx().player, unit_type, x, y, w, h, 0) != 0
    }
    fn facing_quarter(&mut self, t: Tile) -> i32 {
        self.q(EE_CP_PLACE_FACING_QUARTER, 0, &xy(t)) as i32
    }
    fn site_threat(&mut self, t: Tile) -> bool {
        self.q(EE_CP_PLACE_SITE_THREAT, 0, &xy(t)) != 0
    }
    fn tile_unit_of_type(&mut self, t: Tile, unit_type: i32) -> bool {
        crate::units::uu_ffi::ee_units_uu_tile_unit_of_type(t[0], t[1], unit_type as u32) != 0
    }
    fn units_in_rect(&mut self, rect: Rect, filter: RectFilter, units: &mut Vec<u64>) {
        if filter == RectFilter::Any {
            crate::units::uu_ffi::collect_units((rect.left, rect.top, rect.right, rect.bottom), |_| true, units);
            return;
        }
        let v = [rect.left as i64, rect.top as i64, rect.right as i64, rect.bottom as i64, filter as i64];
        *units = self.handles(EE_CP_PLACE_UNITS_IN_RECT, 0, &v, units).1;
    }
    fn random(&mut self, max: i32) -> i32 {
        self.q(EE_CP_PLACE_RANDOM, 0, &[max as i64]) as i32
    }
    fn space_dock_open(&mut self, t: Tile) -> bool {
        self.q(EE_CP_PLACE_SPACE_DOCK_OPEN, 0, &xy(t)) != 0
    }
    fn sort_order(&mut self, keys: &[i64]) -> Vec<usize> {
        super::place_world::sort_order(keys).into_iter().map(|i| i as usize).collect()
    }
    fn has_area_effect(&mut self, kind: i32, x: i32, y: i32, player: u32) -> bool {
        self.q(EE_CP_CENTER_HAS_AREA_EFFECT, 0, &[kind as i64, x as i64, y as i64, player as i64]) != 0
    }
    fn morale_radius(&mut self, unit: u64) -> Option<f32> {
        let (r, io) = self.qf(EE_CP_CENTER_MORALE_RADIUS, unit, 0, &[]);
        (r != 0).then_some(io.f[0])
    }
    fn morale_recount(&mut self, unit: u64) -> Option<(i32, i32, f32)> {
        let (r, io) = self.qf(EE_CP_CENTER_MORALE_RECOUNT, unit, 0, &[]);
        (r != 0).then_some((io.v[0] as i32, io.v[1] as i32, io.f[0]))
    }
    fn effect_templates(&mut self, class: i32) -> [u32; 4] {
        let io = self.qf(EE_CP_CENTER_EFFECT_TEMPLATES, 0, 0, &[class as i64]).1;
        [io.v[0] as u32, io.v[1] as u32, io.v[2] as u32, io.v[3] as u32]
    }
    fn template_radius(&mut self, template: u32) -> f32 {
        self.qf(EE_CP_CENTER_TEMPLATE_RADIUS, 0, 0, &[template as i64]).1.f[0]
    }
    // the tile lists: the pure math, or the noted entry points (the same Rust) while the capture records
    fn square_ring_tiles(&mut self, t: Tile, radius: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::square_ring_tiles(t[0], t[1], radius);
        }
        crate::units::uu_tiles::square_ring_tiles(t[0], t[1], radius)
    }
    fn square_block_ring(&mut self, t: Tile, size: i32, tiles: &mut Vec<Tile>) {
        if self.capture() {
            crate::units::uu_ffi::block_ring(1, t[0], t[1], size, size, tiles, false, true);
            return;
        }
        *tiles = super::place_host::square_block_ring_all(t[0], t[1], size);
    }
    fn square_ring(&mut self, t: Tile, w: i32, h: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::square_ring(t[0], t[1], w, h, false);
        }
        crate::units::uu_tiles::square_ring(t[0], t[1], w, h)
    }
    fn side_tiles(&mut self, t: Tile, size: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::square_ring(t[0], t[1], size, size, true);
        }
        crate::units::uu_tiles::square_ring(t[0], t[1], size, size)
    }
    fn corner_tiles(&mut self, t: Tile, size: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::ring_corners(1, t[0], t[1], size, size, true);
        }
        super::place_host::corner_tiles_all(t[0], t[1], size)
    }
    fn tiles_in_radius(&mut self, t: Tile, radius: u32, inclusive: bool, tiles: &mut Vec<Tile>) {
        if self.capture() {
            crate::units::uu_ffi::tiles_in_radius(t[0], t[1], radius, inclusive, tiles);
            return;
        }
        crate::units::uu_tiles::tiles_in_radius(t[0], t[1], radius, inclusive, tiles)
    }
}

impl PlayerHost for Game<'_> {
    fn with_fields<R>(&mut self, f: impl FnOnce(&mut EeCpFields) -> R) -> R {
        self.ctx().edit_fields(f)
    }
    fn behavior_float(&mut self, i: i32) -> f32 {
        self.qf(EE_CP_PLAYER_BEHAVIOR_FLOAT, 0, 0, &[i as i64]).1.f[0]
    }
    fn base_population_limit(&mut self) -> i32 {
        self.q(EE_CP_PLAYER_BASE_POP_LIMIT, 0, &[]) as i32
    }
    fn is_deathmatch(&mut self) -> bool {
        super::player_game::is_deathmatch()
    }
    fn cheat_on(&mut self, cheat: i32) -> bool {
        crate::ai::personality::cheat_on(self.ctx().player_id as u64, cheat as i32)
    }
    fn num_teams(&mut self) -> u32 {
        crate::app::teams_ffi::count() as u32
    }
    fn team_has_wonders(&mut self, team: u32) -> bool {
        self.q(EE_CP_PLAYER_TEAM_WONDERS, 0, &[team as i64]) != 0
    }
    fn team_contains(&mut self, team: u32, player: u32) -> bool {
        crate::app::teams_ffi::ee_app_teams_contains(team as usize, player)
    }
    fn num_players(&mut self) -> u32 {
        self.q(EE_CP_PLAYER_NUM_PLAYERS, 0, &[]) as u32
    }
    fn num_world_players(&mut self) -> u32 {
        self.q(EE_CP_PLAYER_NUM_PLAYERS, 0, &[]) as u32
    }
    fn player_human(&mut self, i: u32) -> Option<bool> {
        let r = self.q(EE_CP_PLAYER_HUMAN, 0, &[i as i64]);
        (r >= 0).then_some(r != 0)
    }
    fn player_population(&mut self, i: u32) -> i32 {
        self.q(EE_CP_PLAYER_POPULATION, 0, &[i as i64]) as i32
    }
    fn player_handle_at(&mut self, i: u32) -> u64 {
        self.q(EE_CP_PLAYER_HANDLE, 0, &[i as i64]) as u64
    }
    fn path_area_id(&mut self, t: Tile) -> u16 {
        self.q(EE_CP_PLAYER_PATH_AREA_ID, 0, &xy(t)) as u16
    }
    fn unit_continent_at(&mut self, unit: u64) -> u64 {
        self.q(EE_CP_PLAYER_UNIT_CONTINENT_AT, unit, &[]) as u64
    }
    fn center_create(&mut self, unit: u64) -> u64 {
        let c = lists::create(self, unit);
        let addr = lists::center_addr(&c);
        self.pending_centers.push(c);
        addr
    }
    fn center_list(&mut self, center: u64, front: bool) {
        let idx = self
            .pending_centers
            .iter()
            .position(|c| lists::center_addr(c) == center)
            .expect("ee_sim::cp: centre made by center_create");
        let c = self.pending_centers.remove(idx);
        self.ctx().edit_fields(|r| r.lists_mut().list_center(c, front));
    }
    fn center_is_within(&mut self, center: u64, unit: u64) -> bool {
        lists::is_within_radius(self, center, unit)
    }
    fn center_add(&mut self, center: u64, unit: u64) {
        lists::add_unit(self, center, unit);
    }
    fn center_contains(&mut self, center: u64, unit: u64) -> bool {
        lists::contains(self, center, unit)
    }
    fn center_adopt(&mut self, center: u64, unit: u64) {
        lists::adopt_drop_site(self, center, unit);
    }
    fn center_set_main(&mut self, center: u64, unit: u64) {
        lists::set_unit(self, center, unit);
    }
    fn center_get_center(&mut self, center: u64, tile: &mut Tile) {
        lists::get_center(self, center, tile);
    }
    fn center_set_active(&mut self, center: u64, active: bool) {
        lists::set_active(self, center, active, 0);
    }
    fn centers_sort(&mut self, from: Tile) {
        let centers = self.centers();
        // the original's std::sort by the centres' GetCenter (each with its PLCE record): MSVC's, the same order of ties
        let mut order = centers.clone();
        let ctx = self.ctx;
        let key = |c: u64| {
            let mut t = [0i32; 2];
            lists::get_center(&mut game(ctx), c, &mut t);
            let (dx, dy) = ((from[0] as i32).wrapping_sub(t[0] as i32), (from[1] as i32).wrapping_sub(t[1] as i32));
            dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
        };
        crate::units::msvc_sort::sort_by(&mut order, |&a, &b| key(a) < key(b));
        // the sort only read the centres
        self.ctx().edit_fields(|r| {
            let l = r.lists_mut();
            let mut boxes: Vec<Option<Box<lists::CpCenter>>> =
                std::mem::take(&mut l.centers).into_iter().map(Some).collect();
            for c in order {
                let i = centers.iter().position(|&h| h == c).expect("a sorted centre");
                l.centers.push(boxes[i].take().expect("each centre once"));
            }
        });
    }
    fn favorite_candidate(&mut self, class: u32, kind: i32, epoch: i32) -> Option<(i32, i32)> {
        let (handle, enabled, ai_kind, unit_type) = world_read(|t| {
            let c = crate::world::ClassView::by_index(t, class as usize)?;
            Some((c.handle(), c.unit_class().fields.mIsEnabled, c.ai_kind(), c.unit_type()))
        })?;
        (enabled && super::player_game::favorite_screen(self.ctx(), handle, kind, epoch as i64))
            .then_some((ai_kind as i32, unit_type as i32))
    }
    fn history_push(&mut self, unit_type: u32, epoch: i32) {
        self.ctx().edit_fields(|r| r.lists_mut().history.push((unit_type as u32, epoch as i32)));
    }
    fn is_epoch(&mut self, id: i32) -> bool {
        self.q(EE_CP_PLAYER_IS_EPOCH, 0, &[id as i64]) != 0
    }
    fn unit_is_building(&mut self, unit: u64) -> bool {
        self.q(EE_CP_PLAYER_UNIT_IS_BUILDING, unit, &[]) != 0
    }
    fn unit_research(&mut self, unit: u64) -> Vec<i32> {
        crate::cp::read_unit(unit, |_, u| {
            let mut out = vec![u.current_research() as i32];
            out.extend((0..u.build_queue_len()).map(|q| u.build_queue_technology(q).unwrap_or(0) as i32));
            out
        })
        .unwrap_or_default()
    }
    fn unit_obsolete(&mut self, unit: u64) -> bool {
        self.q(EE_CP_PLAYER_UNIT_OBSOLETE, unit, &[]) != 0
    }
    fn seen_by(&mut self, unit: u64, player: u64) -> bool {
        self.qf(EE_CP_PLAYER_SEEN_BY, unit, player, &[]).0 != 0
    }
    fn kill(&mut self, unit: u64) {
        self.q(EE_CP_PLAYER_KILL, unit, &[]);
    }
    fn is_transport(&mut self, unit: u64) -> bool {
        self.q(EE_CP_PLAYER_IS_TRANSPORT, unit, &[]) != 0
    }
    fn cargo(&mut self, unit: u64) -> Vec<u64> {
        crate::cp::read_unit(unit, |w, u| {
            u.complex_fields().mCargo.iter().map(|&id| w.units().handle_of_opt(id)).collect()
        })
        .unwrap_or_default()
    }
}

fn world_read<R>(f: impl FnOnce(&crate::world::WorldRead) -> R) -> R {
    crate::cp::cp_world_read(f)
}

impl Game<'_> {
    fn with_center<R>(&mut self, center: u64, f: impl FnOnce(&mut lists::CpCenter) -> R) -> R {
        if let Some(c) = self.pending_centers.iter_mut().find(|cc| lists::center_addr(cc) == center) {
            return f(c);
        }
        self.ctx().edit_fields(|r| f(r.lists_mut().center_mut(center).expect("live resource centre")))
    }
}

/// The host over a call's context, and the placement's own data (None: no placement).
fn game(ctx: &EeCpPlaceCtx) -> Game<'_> {
    Game { ctx, scopes: Vec::new(), pending_centers: Vec::new() }
}

/// Runs `f` with the host over `ctx` and its placement state (None when absent).
fn with_state<R>(ctx: &EeCpPlaceCtx, f: impl FnOnce(&mut Game<'_>, Option<&mut EeCpPlacement>) -> R) -> R {
    let mut h = game(ctx);
    let mut guard = ctx.placement.as_ref().map(|p| p.rust.lock().unwrap_or_else(|e| e.into_inner()));
    f(&mut h, guard.as_deref_mut())
}

// ---- EECPPlacement's members

/// `UnitAdded`
pub fn unit_added(ctx: &EeCpPlaceCtx, unit: u64) {
    with_state(ctx, |h, s| {
        if let Some(s) = s {
            pl::unit_added(h, s, unit);
        }
    });
}

/// `Reset`
pub fn placement_reset(ctx: &EeCpPlaceCtx) {
    with_state(ctx, |h, s| {
        if let Some(s) = s {
            pl::reset(h, s);
        }
    });
}

/// `Restore`
pub fn placement_restore(ctx: &EeCpPlaceCtx) -> i32 {
    with_state(ctx, |h, s| match s {
        Some(s) => pl::restore(h, s),
        None => 0,
    })
}

/// `EECPCountOwn`
pub fn count_own(ctx: &EeCpPlaceCtx, unit_type: i32) -> i32 {
    pl::count_own(&mut game(ctx), unit_type)
}

/// `EECPNextPlaceSearch`
#[allow(clippy::too_many_arguments)]
pub fn next_place_search(
    ctx: &EeCpPlaceCtx,
    class: i32,
    mode: i32,
    x: i32,
    y: i32,
    first: i32,
    last: i32,
    ids: &[i64],
    site: i32,
) -> EeCpPlaceResult {
    with_state(ctx, |h, s| pl::next_place_search(h, s.as_deref(), class, mode, [x, y], first, last, ids, site))
}

/// `EECPGateClass`
pub fn ee_cp_gate_class(epoch: i32) -> i32 {
    pl::gate_class(epoch)
}
/// `EECPWallClass`
pub fn ee_cp_wall_class(epoch: i32) -> i32 {
    pl::wall_class(epoch)
}

// ---- the computer player's lists (cp::lists): made, dropped, the C++'s loops over the centres

/// The destructor's: the units to kill dereferenced (from the last), the centres deleted, the lists dropped.
pub fn lists_free(ctx: &EeCpPlaceCtx) {
    let mut h = game(ctx);
    let kill = ctx.edit_fields(|r| std::mem::take(&mut r.lists_mut().kill));
    for &id in kill.iter().rev() {
        let u = h.resolve(id);
        if u != 0 {
            h.unit_dereference(u);
        }
    }
    let centers = ctx.edit_fields(|r| std::mem::take(&mut r.lists_mut().centers));
    lists::delete_centers(&mut h, centers);
    ctx.edit_fields(|r| r.mLists = None);
}

/// `DeleteVectorContents(mResourceCenters)` (`Clear`).
pub fn centers_delete(ctx: &EeCpPlaceCtx) {
    let centers = ctx.edit_fields(|r| std::mem::take(&mut r.lists_mut().centers));
    lists::delete_centers(&mut game(ctx), centers);
}

/// Every centre's `AdoptDropSite(unit)` (`UnitCompleted`, `UnitsSwapped`; `unit` an `EEUnit*`).
pub fn centers_adopt(ctx: &EeCpPlaceCtx, unit: u64) {
    lists::adopt_by_all(&mut game(ctx), &ctx.center_handles(), unit);
}

/// Every centre's `ReleaseUnit(unit)` (`UnitTaken`).
pub fn centers_release(ctx: &EeCpPlaceCtx, unit: u64) {
    lists::release_by_all(&mut game(ctx), &ctx.center_handles(), unit);
}

/// Every centre's `Restore` until one fails (`RestoreManagers`): the result.
pub fn centers_restore(ctx: &EeCpPlaceCtx, major: u32, minor: u32) -> i32 {
    lists::restore_all(&mut game(ctx), &ctx.center_handles(), major, minor)
}

/// A new centre loaded from the file and listed (`cp::save`'s CENTER_LOAD): the read's result.
pub fn center_load(ctx: &EeCpPlaceCtx, f: &mut SaveFile<'_>, major: u32, minor: u32) -> i32 {
    let mut h = game(ctx);
    let (r, c) = lists::load(&mut h, major, minor, f);
    ctx.edit_fields(|r| r.lists_mut().centers.push(c));
    r
}

/// Centre `i`'s `Save` (`cp::save`'s CENTER_SAVE).
pub fn center_save_at(ctx: &EeCpPlaceCtx, i: usize, f: &mut SaveFile<'_>, major: u32, minor: u32) -> i32 {
    let mut h = game(ctx);
    let c = ctx.read_fields(|r| r.lists().handle_at(i));
    lists::save(&mut h, c, major, minor, f)
}

/// Centre `i`'s main unit (`EEUnit*`, 0 none), active flag and unit count (the next engine's view).
pub fn center_info(ctx: &EeCpPlaceCtx, i: usize) -> [i64; 3] {
    let mut h = game(ctx);
    let (main, active, n) = ctx.read_fields(|r| {
        let c = &r.lists().centers[i];
        (c.main, c.active, c.units.len())
    });
    let main = h.resolve(main);
    [main as i64, i64::from(active), n as i64]
}

/// Centre `i`'s unit `j` (`EEUnit*`, 0 freed).
pub fn center_unit(ctx: &EeCpPlaceCtx, i: usize, j: usize) -> u64 {
    let mut h = game(ctx);
    let id = ctx.read_fields(|r| r.lists().centers[i].units[j]);
    h.resolve(id)
}

/// Centre `i`'s `GetCenter` on a default tile (the next engine's view).
pub fn center_get_center_at(ctx: &EeCpPlaceCtx, i: usize, tile: &mut Tile) {
    let mut h = game(ctx);
    let c = ctx.read_fields(|r| r.lists().handle_at(i));
    lists::get_center(&mut h, c, tile);
}

// ---- EEComputerPlayer's own bodies (ee_sim::cp::events)

/// `WorkOutPopulation`
pub fn work_out_population(ctx: &EeCpPlaceCtx) {
    ev::work_out_population(&mut game(ctx))
}

/// `Regroup`
pub fn regroup(ctx: &EeCpPlaceCtx) {
    ev::regroup(&mut game(ctx))
}

/// `UpdateGroups`
pub fn update_groups(ctx: &EeCpPlaceCtx) {
    ev::update_groups(&mut game(ctx))
}

/// `ChooseFavorite*Type` (`kind`: `EE_CP_FAVORITE_*`)
pub fn choose_favorite(ctx: &EeCpPlaceCtx, kind: i32) {
    ev::choose_favorite(&mut game(ctx), kind)
}

/// RestoreManagers' missing favourites
pub fn restore_favorites(ctx: &EeCpPlaceCtx) {
    ev::restore_favorites(&mut game(ctx))
}

/// Selected file name without the table's trailing NUL.
pub fn choose_civilization(ctx: &EeCpPlaceCtx, epoch: i32, waterless: bool, space: bool) -> Option<&'static [u8]> {
    let index = ev::choose_civilization(&mut game(ctx), epoch, waterless, space)?;
    let bytes = ev::CP_CIVILIZATIONS[index].as_bytes();
    Some(bytes.strip_suffix(&[0]).unwrap_or(bytes))
}

/// `EECPRetireObsoleteUnits`
pub fn retire_obsolete_units(ctx: &EeCpPlaceCtx) {
    ev::retire_obsolete_units(&mut game(ctx))
}

/// `EECPPendingEpoch`
pub fn pending_epoch(ctx: &EeCpPlaceCtx) -> i32 {
    ev::pending_epoch(&mut game(ctx))
}

/// `AvoidsEnemies`
pub fn avoids_enemies(ctx: &EeCpPlaceCtx, unit: u64) -> bool {
    ev::avoids_enemies(&mut game(ctx), unit)
}

/// Read the map and its characteristics together. A zero flag word can still describe a live map.
pub(crate) fn map_characteristics() -> Option<u32> {
    crate::cp::cp_world(|w| w.map().map(|m| m.fields.mMapCharacteristics))
}
