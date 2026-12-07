//! The next engine in the game (EECPNext.cpp, EECPNextLua.cpp, EECPNextView.cpp, EECPNextArmy.cpp before; lane A,
//! round 3): the tick after the computer player's own bookkeeping, the army's scan and its scouting memory, the
//! view, the gather safety's tests, the strategy step on the script's Lua state, the orders, the save of the state
//! block, the micro step and the citizens' losses trace.
//!
//! The world is read through `ee_sim::world`'s views; what they do not hold (the computer player's own objects: the
//! placement's town tile, the resource centres, the danger zones; a goal's target; the continent manager's areas and
//! forests; the tech nodes' methods with bodies; the trace, the game log, the files) is one C++ host,
//! `ee_ai_next_host` (EECPNext.cpp). Every read and every host call is the C++'s, in its order (the oracle's `ai=`
//! hashes and the bindings' golden hold them).
#![cfg(not(test))]
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![allow(clippy::too_many_arguments)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_void, CStr, CString};
use std::sync::Mutex;

use crate::ai::CpHandle;

use crate::ai::lua_host::{self, Config, LuaHost};
use crate::ai::lua_value::{self, OwnedKey, Value};
use crate::ai::names;
use crate::ai::next_save;
use crate::ai::next_state::*;
use crate::ai::next_value::{self, ClassCost, Enemy, Site, Soldiers, Threat, View, ViewEvent};
use crate::units::cls_dispatch::{EE_UNITS_BODY_IS_BUILDING, EE_UNITS_BODY_IS_LAND_BUILDING, EE_UNIT_CLASS_BODIES};
use crate::world::{ClassView, NodeView, PlayerView, TechTreeView, UnitView, WorldRead, WorldView};
use ee_base::math::um;

// ---------------------------------------------------------------------------------------------------------------
// The host (EECPNext.cpp ee_ai_next_host)

/// `EEGameLogOn()`
pub const EE_AI_NEXT_HOST_GAME_LOG_ON: i32 = 4;
/// `EEGameLogLine(a)`
pub const EE_AI_NEXT_HOST_GAME_LOG: i32 = 5;
/// `gPlatSimMode`
pub const EE_AI_NEXT_HOST_SIM_MODE: i32 = 6;
/// `fprintf(stderr, "%s", a)`, flushed
pub const EE_AI_NEXT_HOST_STDERR: i32 = 7;
/// `EECPEngineLog("%s", a)`
pub const EE_AI_NEXT_HOST_ENGINE_LOG: i32 = 8;
/// `gUserInterface->mRandomSeed`
pub const EE_AI_NEXT_HOST_GAME_SEED: i32 = 9;
/// the file `a` (a game path, PlatFOpen "rb") appended to `out` (a `Vec<u8>`) -> 1, 0: none
pub const EE_AI_NEXT_HOST_READ: i32 = 10;
/// whether the file `a` opens
pub const EE_AI_NEXT_HOST_EXISTS: i32 = 11;
/// `EECPNextClassName(a)` appended to `out`
pub const EE_AI_NEXT_HOST_CLASS_NAME: i32 = 12;
/// the manifest's classic AI's id appended to `out` -> 1, 0: none
pub const EE_AI_NEXT_HOST_CLASSIC_AI: i32 = 13;
/// the script of the manifest's AI `a` (a C string) appended to `out` -> 1, 0: not in the manifest
pub const EE_AI_NEXT_HOST_AI_SCRIPT: i32 = 14;
/// the placement's town centre tile into `out` (two i64) -> 1, 0: no placement
pub const EE_AI_NEXT_HOST_TOWN: i32 = 16;
/// a: 0 `GetTotalPopulation(true, false)`, 1 `GetPopulationLimit(0)`, 2 `GetTotalPopulation(true, true)`,
/// 3 `EEPlayer::GetPopulationLimit(0)`, 4 `mPopulationCap`, 5 `mDropOffDistance`
pub const EE_AI_NEXT_HOST_POPULATION: i32 = 17;
/// `EECPPendingEpoch(player)`
pub const EE_AI_NEXT_HOST_PENDING_EPOCH: i32 = 18;
/// `GetNumResourceCenters()`
pub const EE_AI_NEXT_HOST_RC_COUNT: i32 = 21;
/// the centre `a`'s `mUnit` (handle), `mIsActive`, `mUnits.size()` into `out` (three i64)
pub const EE_AI_NEXT_HOST_RC: i32 = 22;
/// the centre `a`'s `mUnits[b]` (an `EEUnit*`)
pub const EE_AI_NEXT_HOST_RC_UNIT: i32 = 23;
/// the centre `a`'s `GetCenter` tile into `out` (two i64)
pub const EE_AI_NEXT_HOST_RC_CENTER: i32 = 24;
/// `gWorld.GetResourceUsers(a)`
pub const EE_AI_NEXT_HOST_RESOURCE_USERS: i32 = 27;
/// the goal `a`'s target unit (b: 0 `GetGatherResource`, 1 `GetAttackTarget`, 2 `GetBuildTarget`; 0: none)
pub const EE_AI_NEXT_HOST_GOAL_UNIT: i32 = 28;
/// `gContinentManager.GetContinent(a, kAIPathLandMass)` (a unit)
pub const EE_AI_NEXT_HOST_CONTINENT_OF: i32 = 29;
/// the player `a`'s `GetNearestArea((b, c), true)`'s closest hull point to (b, c) into `out` -> 1, 0: no area
pub const EE_AI_NEXT_HOST_AREA_HULL: i32 = 30;
/// `gContinentManager.mForests.size()`
pub const EE_AI_NEXT_HOST_FORESTS: i32 = 31;
/// the forest `a`'s `GetID()` -> -1 when `mForests[a]` is NULL
pub const EE_AI_NEXT_HOST_FOREST: i32 = 32;
/// the forest `a`'s point closest to (b, c) into `out` (out[2]: 0 `GetClosestPoint`, 1 `GetClosestHullPoint`)
pub const EE_AI_NEXT_HOST_FOREST_POINT: i32 = 33;
/// `gWorld.GetUnit(a)` (0: none)
pub const EE_AI_NEXT_HOST_UNIT: i32 = 34;
/// `player->ScaleCost(node a->GetCost(b, c, 1.0f))`
pub const EE_AI_NEXT_HOST_NODE_COST: i32 = 35;
/// the node `a`'s `GetIsAvailable()` (b 0) or `GetIsObsolete()` (b 1)
pub const EE_AI_NEXT_HOST_NODE_TEST: i32 = 36;
/// `EEEpochCount()`
pub const EE_AI_NEXT_HOST_EPOCH_COUNT: i32 = 37;
/// `EECPNextGetState(player)` (made when missing)
pub const EE_AI_NEXT_HOST_STATE: i32 = 43;
/// the player slot `a`'s computer player when it is active with a per-unit and a next state (0: none)
pub const EE_AI_NEXT_HOST_MICRO_PLAYER: i32 = 44;
/// `ESDebugOut("%s", a)`
pub const EE_AI_NEXT_HOST_DEBUG_OUT: i32 = 47;
/// the player's `mPlayerID`
/// `mDangerZones.size()`
pub const EE_AI_NEXT_HOST_DANGER_COUNT: i32 = 25;
/// the zone `a` (x, y, time) into `out` (three i64)
pub const EE_AI_NEXT_HOST_DANGER: i32 = 26;
/// `mDangerZones.push_back(((a, b), c))`
pub const EE_AI_NEXT_HOST_DANGER_ADD: i32 = 50;
/// `mDangerZones.erase(begin() + a)`
pub const EE_AI_NEXT_HOST_DANGER_ERASE: i32 = 51;
/// the complex unit `a`'s order (out: kind 0 attack the complex unit out[1] / 1 go to the tile (out[2], out[3]);
/// out[4]: inside `Reference`/`Dereference`): `ClearGoalQueue(0)`, `SetGoal(EEUGRust::NewAttackUnit(unit, target,
/// false, false) | NewLocation(tile, true, true, false, 0.0f, false, false), 0, 0)`,
/// `StartAction(kActionPrepareToMove)`, `GetUnitClass()->ActionChanged(unit)`
pub const EE_AI_NEXT_HOST_ORDER: i32 = 52;
/// `EEGetPlayerUnitsOfType(a, b, units)`: their handles pushed onto `out` (a `Vec<u64>`)
pub const EE_AI_NEXT_HOST_UNITS_OF_TYPE: i32 = 53;
/// the complex unit `a`'s `mCitizenBuildQueue.size()`
pub const EE_AI_NEXT_HOST_CITIZEN_QUEUE: i32 = 54;
/// the player `a`'s `IsHuman()`
pub const EE_AI_NEXT_HOST_IS_HUMAN: i32 = 55;
/// `snprintf("%.2f", a)` (a: the double's bits) appended to `out` (the C library's rounding)
pub const EE_AI_NEXT_HOST_FORMAT_F2: i32 = 57;
/// the complex unit `a`'s `DistanceSquaredToUnit(b)` (the float's bits)
pub const EE_AI_NEXT_HOST_DISTANCE2: i32 = 58;
/// the dump's AREAS line (the continent manager's areas, its serial counter and its lists' sizes) appended to `out`:
/// the one read of the continent manager's `mAreas` (Lane C re-points it)
pub const EE_AI_NEXT_HOST_AREAS: i32 = 60;
/// the sim hash's parts into `out` (five i64): the tick, the units counted, the sum of their `GetChecksum(3)`, the
/// shared random seed, the inputs processed
pub const EE_AI_NEXT_HOST_SIM_HASH: i32 = 62;

/// Computer player `me`'s per-unit state (`mUnitsState`, null: none), read in place.
pub(crate) fn units_state_of(me: CpHandle) -> *mut c_void {
    crate::cp::objects::with_objects(me.0, |o| o.mUnitsState.as_ptr())
}

/// `EECPNextGetState`: computer player `me`'s next state, made when missing.
pub fn next_state_get(me: *mut c_void) -> *mut c_void {
    crate::cp::objects::with_objects(me as u64, |o| {
        if o.mNextState.is_null() {
            o.mNextState = crate::cp::objects::CpNextStateHandle::from_ptr(ee_ai_next_state_new().cast());
        }
        o.mNextState.cast()
    })
}

/// `EECPEngineAI`: computer player `me`'s AI id (empty: not the next engine, or no state).
pub fn engine_ai(me: *mut c_void) -> Vec<u8> {
    let me = CpHandle::from_ptr(me);
    if me.is_null() {
        return Vec::new();
    }
    let has_next = crate::cp::objects::with_objects(me.0, |o| o.mEngine == ENGINE_NEXT && !o.mNextState.is_null());
    if !has_next {
        return Vec::new();
    }
    with_next_mut(me, |s| s.ai.clone())
}

/// `EECPEngineName`: what computer player `me` plays (its AI's id; "none" for a seat without one).
pub fn engine_name(me: *mut c_void) -> Vec<u8> {
    let ai = engine_ai(me);
    if ai.is_empty() {
        b"none".to_vec()
    } else {
        ai
    }
}

/// `kEECPEngineNext` (EeCpObjects::mEngine)
const ENGINE_NEXT: u8 = 1;

/// Computer player `me`'s next state (`mNextState`, null: none), read in place.
pub(crate) fn next_state_of(me: CpHandle) -> *mut NextState {
    crate::cp::objects::with_objects(me.0, |o| o.mNextState.cast::<NextState>())
}

fn host_raw(op: i32, me: CpHandle, args: [i64; 3], out: *mut c_void) -> i64 {
    // SAFETY: the C++ switch over the live game (the simulation thread, inside a call from it)
    unsafe {
        crate::ai::units_bind::tech_ops::next(op, args[0], args[1])
            .unwrap_or_else(|| (crate::host::game().ee_ai_next_host)(op, me.as_ptr(), args[0], args[1], args[2], out))
    }
}

fn host(op: i32, me: CpHandle, a: i64, b: i64, c: i64) -> i64 {
    host_raw(op, me, [a, b, c], std::ptr::null_mut())
}

fn host_out<T>(op: i32, me: CpHandle, a: i64, b: i64, c: i64, out: &mut T) -> i64 {
    host_raw(op, me, [a, b, c], std::ptr::from_mut(out).cast())
}

// the host's operations whose bodies are Rust (AI Thread cluster round 7; were EECPNext.cpp's)
#[path = "next_host.rs"]
pub mod next_host;

/// Appends bytes to a `Vec<u8>` the host was given (`out` of the byte ops).
///
/// # Safety
/// `out` is a live `Vec<u8>`, `data` holds `len` bytes.
pub unsafe fn ee_ai_next_append(out: *mut c_void, data: *const u8, len: usize) {
    if len > 0 {
        (*out.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(data, len));
    }
}

fn host_bytes(op: i32, me: CpHandle, a: i64) -> (i64, Vec<u8>) {
    let mut v: Vec<u8> = Vec::new();
    let r = host_out(op, me, a, 0, 0, &mut v);
    (r, v)
}

/// A C string for the host (cut at an interior NUL, as `c_str()` reads it).
fn cstr(b: &[u8]) -> CString {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    CString::new(&b[..end]).unwrap_or_default()
}

fn now() -> u32 {
    // gPhysics->mGameTime
    crate::ai::ai_world_read(|t| crate::world::WorldView::global(t).map_or(0, |w| w.game_time()) as u32)
}

fn trace_on() -> bool {
    crate::ai::personality::trace_on()
}

/// `EE_CP_TRACE(player, event, "%s", text)` under `manager` (None: the current one); the caller tests the trace.
fn trace_line(me: CpHandle, manager: Option<&'static str>, event: &str, text: &[u8]) {
    let saved = manager.map(super::trace_line::scope);
    super::trace_line::trace_out(me, cstr(event.as_bytes()).as_bytes(), cstr(text).as_bytes());
    if let Some(saved) = saved {
        super::trace_line::scope_end(saved);
    }
}

/// A trace line to the debug output and, when a game log is open, the log (EECPTraceOut's end).
pub(crate) fn debug_and_log(me: CpHandle, line: &CStr) {
    host(EE_AI_NEXT_HOST_DEBUG_OUT, CpHandle::NULL, line.as_ptr() as i64, 0, 0);
    if host(EE_AI_NEXT_HOST_GAME_LOG_ON, me, 0, 0, 0) != 0 {
        host(EE_AI_NEXT_HOST_GAME_LOG, me, line.as_ptr() as i64, 0, 0);
    }
}

/// The binding trace's output (`ESDebugOut("%s", text)`).
pub(crate) fn debug_out(text: &CStr) {
    host(EE_AI_NEXT_HOST_DEBUG_OUT, CpHandle::NULL, text.as_ptr() as i64, 0, 0);
}

fn trace(me: CpHandle, manager: Option<&'static str>, event: &str, text: &str) {
    if trace_on() {
        trace_line(me, manager, event, text.as_bytes());
    }
}

const NEXT: Option<&'static str> = Some("next");

/// `gCPTraceManager = name` -> the previous manager (for `scope_end`)
fn scope(name: &'static str) -> &'static str {
    super::trace_line::scope(name)
}

fn scope_end(saved: &'static str) {
    super::trace_line::scope_end(saved);
}

fn world_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::ai::ai_world_read(f)
}

fn with_next_mut<R>(me: CpHandle, f: impl FnOnce(&mut NextState) -> R) -> R {
    // SAFETY: live computer player state on simulation thread; short borrow not held across Lua calls
    f(unsafe { &mut *state_of(me) })
}

fn with_g<R>(me: CpHandle, f: impl FnOnce(&G<'_>) -> R) -> Option<R> {
    world_read(|t| G::new(t, me).map(|g| f(&g)))
}

fn with_state_g<R>(me: CpHandle, f: impl FnOnce(&G<'_>, &NextState) -> R) -> Option<R> {
    world_read(|t| with_next_mut(me, |s| G::new(t, me).map(|g| f(&g, s))))
}

fn player_id(me: CpHandle) -> u32 {
    world_read(|t| crate::ai::player_view(t, me).map_or(0, |p| p.id()))
}

fn class_name(t: i32) -> Vec<u8> {
    crate::ai::names_db::class_name(i64::from(t))
}

fn experiment(me: CpHandle, name: &CStr) -> bool {
    crate::ai::personality::experiment(player_id(me) as u64, name.to_str().unwrap_or(""))
}

fn in_danger(me: CpHandle, x: i32, y: i32) -> bool {
    reflex::in_danger(me, x, y)
}

/// The placement's town centre tile (None: no placement; x -10000: no town centre)
fn town(me: CpHandle) -> Option<(i32, i32)> {
    next_host::town_tile_raw(me)
}

/// The town centre tile when there is one
fn town_tile(me: CpHandle) -> Option<(i32, i32)> {
    town(me).filter(|t| t.0 != NO_TILE)
}

// ---------------------------------------------------------------------------------------------------------------
// The game's reads

const NO_TILE: i32 = -10000;
const RESOURCE_FOOD: i32 = 2;
const RESOURCE_WOOD: i32 = 3;
const CAT_LAND: u64 = 5;
const CAT_LAND_CITIZEN: u64 = 6;
const CAT_NAVAL_CITIZEN: u64 = 0x16;
const CAT_HERO: u64 = 0x17;
const FAMILY_ANIMAL: u64 = 0x11;
const FAMILY_FISH: u64 = 0x12;
const MOVEMENT_SEA: u8 = 4;
const TYPE_TOWN_CENTER: u64 = 0x23;
const TYPE_DOCK: u64 = 0x24;
const TYPE_CAPITOL: u64 = 0x29;
const TYPE_FARM: u64 = 0x2a;
const TYPE_SETTLEMENT: u64 = 0x2b;
const TYPE_GRANARY: u64 = 0x34;
const TYPE_FORAGE_BUSH: u64 = 0x37;
const TYPE_NAVY_YARD: u64 = 0x41;
const TYPE_MECH_ZEUS: u64 = 0xc2;
const TYPE_FISH: u64 = 0x13b;
const TYPE_ROBOTIC_FARM: u64 = 0x33a;
const TECH_NONE: i64 = 100000;
const GOAL_LOCATION: u8 = 1;
const GOAL_ATTACK_UNIT: u8 = 2;
const GOAL_BUILD_REPAIR: u8 = 4;
const GOAL_GATHER: u8 = 6;

/// `kNextSiteDangerRange`, `kNextTowerRange`, `kNextHuntMax`, `kNextHomeRange`, `kNextDropReach`,
/// `kNextDropSlack`, `kNextWoodSlack`, `kNextPatchPlaces`, `kNextHuntRange`, `kNextRouteStep`, `kNextRouteMargin`,
/// `kNextBuildHome`
const SITE_DANGER_RANGE: i32 = 12;
const TOWER_RANGE: i32 = 8;
const HUNT_MAX: i32 = 30;
const HOME_RANGE: i32 = 20;
const DROP_REACH: i32 = 3;
const DROP_SLACK: i32 = 1;
const WOOD_SLACK: i32 = 2;
const PATCH_PLACES: i32 = 6;
const HUNT_RANGE: i32 = 24;
const ROUTE_STEP: i32 = 2;
const ROUTE_MARGIN: i32 = 1;
const BUILD_HOME: i32 = 20;

fn body(c: &ClassView<'_>, which: usize) -> u8 {
    let k = c.category();
    if k < 256 {
        EE_UNIT_CLASS_BODIES[which][k as usize]
    } else {
        0
    }
}

/// `EEUnitClass::IsBuilding`
fn is_building(c: &ClassView<'_>) -> bool {
    body(c, EE_UNITS_BODY_IS_BUILDING) == 1
}

/// `EEUnitClass::IsLandBuilding`
fn is_land_building(c: &ClassView<'_>) -> bool {
    matches!(body(c, EE_UNITS_BODY_IS_LAND_BUILDING), 1 | 3)
}

/// `EEUnitClass::IsDropSite`
fn is_drop_site(c: &ClassView<'_>) -> bool {
    let t = c.unit_type();
    let r: i32 = c.unit_class().fields.mResourceType;
    t == TYPE_MECH_ZEUS
        || (is_land_building(c) && t != TYPE_FARM && t != TYPE_DOCK && t != TYPE_NAVY_YARD && r > 0 && r < 7)
}

fn is_tower(c: &ClassView<'_>) -> bool {
    c.unit_class().fields.mIsTower
}

fn domains(c: &ClassView<'_>) -> u8 {
    c.domains()
}

fn tile_size(c: &ClassView<'_>) -> i32 {
    c.tile_size() as i32
}

fn class_resource(c: &ClassView<'_>) -> i32 {
    c.unit_class().fields.mResourceType
}

fn attack(u: &UnitView<'_>) -> Option<f32> {
    u.stats().map(|s| s.upgrade().fields.mAttack)
}

fn node_data<'t>(n: &NodeView<'t>) -> Option<&'t crate::tech::nodes::EeTechNodeDataFields> {
    Some(n.data()?.get())
}

fn armed(u: &UnitView<'_>) -> bool {
    attack(u).is_some_and(|a| a != 0.0)
}

fn hp(u: &UnitView<'_>) -> i32 {
    u.hit_points() as i32
}

fn xy(u: &UnitView<'_>) -> (i32, i32) {
    let (x, y) = u.tile_xy();
    (x as i32, y as i32)
}

/// hit points x attack (`EECPNextStrength`, as EECPArmyThreat weighs an army)
fn strength(u: &UnitView<'_>) -> i32 {
    hp(u).wrapping_mul(um::lrintf(attack(u).unwrap_or(0.0)) as i32)
}

/// `EECPNextIsSoldier` / `EECPNextArmySoldier`: a living land soldier
fn is_soldier(u: &UnitView<'_>) -> bool {
    let Some(c) = u.class() else { return false };
    if u.complex_unit_handle() == 0 || hp(u) <= 0 || !armed(u) || is_building(&c) {
        return false;
    }
    matches!(c.category(), CAT_LAND | CAT_HERO)
}

/// `EECPNextResourceLeft`: some left, on the map
fn resource_left(u: &UnitView<'_>) -> bool {
    u.resource_amount() > 0 && u.tile().is_some() && xy(u).0 != NO_TILE
}

/// `EECPNextShootRange`: the range in tiles of a building that shoots (0: it does not)
fn shoot_range(u: Option<&UnitView<'_>>) -> i32 {
    let Some(u) = u else { return 0 };
    let Some(st) = u.stats() else { return 0 };
    let a: f32 = st.upgrade().fields.mAttack;
    if hp(u) <= 0 || a == 0.0 {
        return 0;
    }
    let r = um::lrintf(st.range()) as i32;
    if r > 0 {
        r
    } else {
        1
    }
}

struct G<'t> {
    t: &'t WorldRead,
    world: WorldView<'t>,
    me: PlayerView<'t>,
    me_ptr: CpHandle,
}

impl<'t> G<'t> {
    fn new(t: &'t WorldRead, me_ptr: CpHandle) -> Option<G<'t>> {
        let world = WorldView::global(t)?;
        let me = crate::ai::player_view(t, me_ptr)?;
        Some(G { t, world, me, me_ptr })
    }
    fn unit_by_id(&self, id: crate::ids::UnitId) -> Option<UnitView<'t>> {
        UnitView::of_id(self.t, id)
    }
    fn unit(&self, handle: u64) -> Option<UnitView<'t>> {
        let id = crate::ai::unit_id_of(handle)?;
        self.unit_by_id(id)
    }
    fn by_id(&self, id: i32) -> Option<UnitView<'t>> {
        self.unit(host(EE_AI_NEXT_HOST_UNIT, CpHandle::NULL, id as i64, 0, 0) as u64)
    }
    fn id(&self) -> u32 {
        self.me.id() as u32
    }
    fn is_me(&self, p: &PlayerView<'_>) -> bool {
        p.handle() == self.me.handle()
    }
    /// `EEPlayer::IsAlly`
    fn is_ally(&self, other: &PlayerView<'_>) -> bool {
        self.is_me(other) || self.me.enemy(other.id() as usize) == 0
    }
    /// `EETile::IsSeenBy`
    fn seen(&self, tile: &crate::world::TileView<'_>) -> bool {
        tile.visibility(self.me.id() as usize) > 1 || self.me.sees_all()
    }
    /// `EETile::IsVisibleTo`
    fn visible(&self, tile: &crate::world::TileView<'_>) -> bool {
        tile.visibility(self.me.id() as usize) > 0 || self.me.sees_all()
    }
    fn unit_seen(&self, u: &UnitView<'_>) -> bool {
        u.tile().is_some_and(|t| self.seen(&t))
    }
    fn unit_visible(&self, u: &UnitView<'_>) -> bool {
        u.tile().is_some_and(|t| self.visible(&t))
    }
    fn players(&self) -> u64 {
        self.world.num_players()
    }
    /// `gWorld.mPlayers[p]` for p below `mNumPlayers` (and 64)
    fn player(&self, p: u64) -> Option<PlayerView<'t>> {
        if p >= self.players() {
            return None;
        }
        self.world.player(p as usize)
    }
    /// the other players the scans read: neither the player, an ally nor an observer (ids 1..63)
    fn enemy(&self, p: u64) -> Option<PlayerView<'t>> {
        let o = self.player(p)?;
        (!self.is_ally(&o) && !o.observer()).then_some(o)
    }
    fn tree(&self) -> Option<TechTreeView<'t>> {
        self.me.tech_tree()
    }
    fn mining_limit(&self) -> i32 {
        let m: i32 = self.me.player().fields.mMiningLimit;
        if m > 0 {
            m
        } else {
            1
        }
    }
    /// The active goal's (`GetLoadGoal`) kind and its target (`which`: 0 the gathered resource, 1 the attacked unit,
    /// 2 the built one) when the kind is `kind`
    fn goal_target(&self, c: &UnitView<'_>, kind: u8, target: next_host::GoalTargetKind) -> Option<UnitView<'t>> {
        let (k, _) = c.active_goal()?;
        if k != kind {
            return None;
        }
        self.unit(next_host::goal_unit(c.active_goal_handle(), target))
    }
    fn tile_seen_or_none(&self, x: i32, y: i32) -> bool {
        match self.world.map().and_then(|m| m.tile(x as i64, y as i64)) {
            None => true,
            Some(t) => self.seen(&t),
        }
    }
}

fn rc_count(me: CpHandle) -> usize {
    next_host::rc_count(me)
}

/// The centre `k`: its unit (handle), whether it is active, its resource units (handles)
fn rc(me: CpHandle, k: usize) -> (u64, bool, Vec<u64>) {
    let v = next_host::rc_info(me, k);
    let units = (0..v[2].max(0) as usize).map(|u| next_host::rc_unit(me, k, u)).collect();
    (v[0] as u64, v[1] != 0, units)
}

// ---------------------------------------------------------------------------------------------------------------
// The state of a player

/// The player's next state (`EECPNextGetState`: made when missing).
fn state_of(me: CpHandle) -> *mut NextState {
    next_state_get(me.as_ptr()).cast()
}

/// A new state (`new EECPNextState`).
pub fn ee_ai_next_state_new() -> *mut c_void {
    Box::into_raw(Box::new(NextState::default())).cast()
}

/// Frees `me`'s next state if present (its Lua states with it).
pub(crate) fn free_next_state(me: CpHandle) {
    let s = crate::cp::objects::with_objects(me.0, |o| {
        std::mem::replace(&mut o.mNextState, crate::cp::objects::CpNextStateHandle::NONE)
    });
    if !s.is_null() {
        // SAFETY: `s` was allocated by `ee_ai_next_state_new` and nulled above before drop.
        unsafe { drop(Box::from_raw(s.cast::<NextState>())) };
    }
}

/// Sets the computer player's AI id (making its next state when missing).
pub fn next_state_set_ai(me: CpHandle, ai: &[u8]) {
    with_next_mut(me, |s| s.ai = ai.to_vec());
}

/// `EECPNextIncome`: a resource index 0..4 got `amount`.
pub(crate) fn next_income(me: CpHandle, index: i32, amount: i32) {
    if !next_state_of(me).is_null() {
        with_next_mut(me, |s| s.income(index, amount));
    }
}

/// `EECPNextEventAdd`.
pub(crate) fn next_event_add(me: CpHandle, ev_kind: i32, unit_type: i32, count: i32) {
    if !next_state_of(me).is_null() {
        with_next_mut(me, |s| s.event_add(ev_kind, unit_type, count));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The gather safety (EECPNextView.cpp's)

fn tower_look<'a>(g: &'a G<'_>) -> impl FnMut(i32) -> (i32, Option<i32>) + 'a {
    move |id| {
        let u = g.by_id(id);
        let range = shoot_range(u.as_ref());
        let half = u.as_ref().map(|u| u.class().map_or(0, |c| tile_size(&c) / 2));
        (range, half)
    }
}

/// `EECPNextSiteThreat`
fn site_threat(g: &G<'_>, s: &NextState, x: i32, y: i32, now_only: bool) -> (i32, i32) {
    let mut unit = s.threat_near(x, y, now_only);
    let mut kind = if unit != 0 { BLOCKED_ENEMY_NEAR } else { BLOCKED_NONE };
    if unit == 0 && !now_only {
        unit = s.tower_at(x, y, TOWER_MARGIN, &mut tower_look(g));
        if unit != 0 {
            kind = BLOCKED_TOWER;
        }
    }
    (unit, kind)
}

/// `EECPNextRouteTower`
fn route_tower(g: &G<'_>, s: &NextState, x: i32, y: i32) -> i32 {
    if s.towers.is_empty() && s.seen.is_empty() {
        return 0;
    }
    let Some((tx, ty)) = town_tile(g.me_ptr) else { return 0 };
    let length = isqrt(d2(x, y, tx, ty));
    let mut d = ROUTE_STEP;
    while d < length {
        let px = tx.wrapping_add(x.wrapping_sub(tx).wrapping_mul(d) / length);
        let py = ty.wrapping_add(y.wrapping_sub(ty).wrapping_mul(d) / length);
        let tower = s.tower_at(px, py, ROUTE_MARGIN, &mut tower_look(g));
        if tower != 0 {
            return tower;
        }
        d += ROUTE_STEP;
    }
    0
}

/// `EECPNextBuildUnsafe`
fn build_unsafe(g: &G<'_>, s: &NextState, x: i32, y: i32) -> i32 {
    if s.tower_at(x, y, TOWER_MARGIN, &mut tower_look(g)) != 0 || route_tower(g, s, x, y) != 0 {
        return BLOCKED_TOWER;
    }
    if let Some((tx, ty)) = town_tile(g.me_ptr) {
        if d2(x, y, tx, ty) <= (BUILD_HOME * BUILD_HOME) as i64 {
            return BLOCKED_NONE;
        }
    }
    let (unit, kind) = site_threat(g, s, x, y, false);
    if unit != 0 {
        return kind;
    }
    if in_danger(g.me_ptr, x, y) {
        return BLOCKED_DANGER;
    }
    BLOCKED_NONE
}

/// `EECPNextSiteBlocked` -> (the reason, the unit id that causes it)
fn site_blocked(g: &G<'_>, s: &NextState, u: &UnitView<'_>) -> (i32, i32) {
    if !g.unit_visible(u) {
        return (BLOCKED_UNEXPLORED, 0);
    }
    let (x, y) = xy(u);
    let home = s.is_home(u.id() as i32);
    let (cause, kind) = site_threat(g, s, x, y, home);
    if cause != 0 {
        return (kind, cause);
    }
    if home {
        return (BLOCKED_NONE, 0);
    }
    let cause = route_tower(g, s, x, y);
    if cause != 0 {
        return (BLOCKED_TOWER, cause);
    }
    if in_danger(g.me_ptr, x, y) {
        return (BLOCKED_DANGER, 0);
    }
    for j in 0..g.players() {
        let Some(o) = g.player(j) else { continue };
        if g.is_me(&o) || o.enemy(g.me.id() as usize) != 0 {
            continue;
        }
        let Some((px, py)) = next_host::area_hull(o.handle(), [x, y]) else {
            continue;
        };
        let dx = px.wrapping_sub(x) as i64;
        let dy = py.wrapping_sub(y) as i64;
        if dx * dx + dy * dy <= 100 {
            return (BLOCKED_AREA, 0);
        }
    }
    (BLOCKED_NONE, 0)
}

/// `EECPNextAssigned`: the player's living land citizens whose gather goal is the resource
fn assigned(g: &G<'_>, resource: u64) -> i32 {
    let mut n = 0;
    for u in g.me.units() {
        let Some(c) = u.complex_unit() else { continue };
        if u.class().map(|k| k.category()) != Some(CAT_LAND_CITIZEN) || hp(&u) <= 0 {
            continue;
        }
        if g.goal_target(&c, GOAL_GATHER, next_host::GoalTargetKind::Gather).is_some_and(|r| r.handle() == resource) {
            n += 1;
        }
    }
    n
}

/// `EECPNextHasRoom`
fn has_room(g: &G<'_>, resource: &UnitView<'_>) -> bool {
    let limit = g.mining_limit();
    let users = host(EE_AI_NEXT_HOST_RESOURCE_USERS, CpHandle::NULL, resource.handle() as i64, 0, 0) as i32;
    if users >= limit || assigned(g, resource.handle()) >= limit {
        return false;
    }
    if resource.class().map(|c| c.unit_type()) != Some(TYPE_FORAGE_BUSH) {
        return true;
    }
    // the resource centre holding it
    let me = g.me_ptr;
    let mut centre = None;
    for k in 0..rc_count(me) {
        let (_, _, units) = rc(me, k);
        if units.contains(&resource.handle()) {
            centre = Some(units);
            break;
        }
    }
    let Some(units) = centre else { return true };
    let mut patch = 0;
    for h in units {
        if g.unit(h).and_then(|u| u.class()).map(|c| c.unit_type()) == Some(TYPE_FORAGE_BUSH) {
            patch += assigned(g, h);
        }
    }
    patch < PATCH_PLACES
}

/// `EECPNextReadyDrops`: the player's finished drop sites (food: granaries too), x, y (the centre tile) and half
/// the size
fn ready_drops(g: &G<'_>, food: bool) -> Vec<i32> {
    let mut out = Vec::new();
    for u in g.me.units() {
        let Some(c) = u.class() else { continue };
        let t = c.unit_type();
        if t != TYPE_TOWN_CENTER && t != TYPE_CAPITOL && t != TYPE_SETTLEMENT && !(food && t == TYPE_GRANARY) {
            continue;
        }
        if !u.complex_unit().is_some_and(|k| k.is_built()) || hp(&u) <= 0 || u.tile().is_none() {
            continue;
        }
        let half = tile_size(&c) / 2;
        let (x, y) = xy(&u);
        out.extend_from_slice(&[x.wrapping_add(half), y.wrapping_add(half), half]);
    }
    out
}

/// `EECPNextDropIn`
fn drop_in(drops: &[i32], x: i32, y: i32, slack: i32) -> bool {
    drops.as_chunks::<3>().0.iter().any(|d| {
        let reach = DROP_REACH + slack + d[2];
        d2(x, y, d[0], d[1]) <= (reach as i64) * (reach as i64)
    })
}

/// `EECPNextUnitDropReady`
fn unit_drop_ready(g: &G<'_>, u: &UnitView<'_>) -> bool {
    if u.tile().is_none() {
        return false;
    }
    let (x, y) = xy(u);
    drop_in(&ready_drops(g, u.resource_type() as i32 == RESOURCE_FOOD), x, y, DROP_SLACK)
}

/// `EECPNextUpdateHome`
fn update_home(g: &G<'_>, s: &mut NextState) {
    let Some((tx, ty)) = town_tile(g.me_ptr) else {
        s.home.clear();
        return;
    };
    const WANTED: [bool; 5] = [true, false, true, true, true];
    let mut found: [Vec<(i64, i32)>; 5] = Default::default();
    for k in 0..rc_count(g.me_ptr) {
        for h in rc(g.me_ptr, k).2 {
            let Some(u) = g.unit(h) else { continue };
            let r = u.resource_type() as i32 - RESOURCE_FOOD;
            if !(0..5).contains(&r) || !WANTED[r as usize] || !resource_left(&u) {
                continue;
            }
            if r == 0 && u.class().map(|c| c.unit_type()) != Some(TYPE_FORAGE_BUSH) {
                continue;
            }
            let (x, y) = xy(&u);
            let d = d2(x, y, tx, ty);
            if d <= (HOME_RANGE * HOME_RANGE) as i64 {
                found[r as usize].push((d, u.id() as i32));
            }
        }
    }
    s.set_home(found);
}

// ---------------------------------------------------------------------------------------------------------------
// The forests by the town

fn forest_point(i: u16, x: i32, y: i32, hull: bool) -> (i32, i32) {
    next_host::forest_point(i as usize, [x, y], hull)
}

/// `EECPNextSortForests`
fn sort_forests(g: &G<'_>, s: &mut NextState) {
    let Some(town) = town(g.me_ptr) else { return };
    let now = now();
    if !s.forests.is_empty()
        && s.forests_x == town.0
        && s.forests_y == town.1
        && now >= s.forests_time
        && now - s.forests_time < 60000
    {
        return;
    }
    s.forests.clear();
    s.forests_x = town.0;
    s.forests_y = town.1;
    s.forests_time = now;
    let n = next_host::forests_len();
    let mut order: Vec<(i64, u16)> = Vec::new();
    for i in 0..n {
        let id = next_host::forest_id(i);
        if id < 0 {
            continue;
        }
        let mut key = 0i64;
        if town.0 != NO_TILE {
            let (px, py) = forest_point(i as u16, town.0, town.1, true);
            key = d2(px, py, town.0, town.1);
        }
        order.push((key, id as u16));
    }
    order.sort_by_key(|o| o.0); // stable
    s.forests.extend(order.iter().map(|o| o.1));
}

/// `EECPNextTreeAt`
fn tree_at<'t>(g: &G<'t>, x: i32, y: i32, with_wood: bool) -> Option<UnitView<'t>> {
    let tile = g.world.map()?.tile(x as i64, y as i64)?;
    tile.units().flatten().find(|u| {
        u.class().is_some_and(|c| class_resource(&c) == RESOURCE_WOOD) && (!with_wood || u.resource_amount() > 0)
    })
}

fn has_map(g: &G<'_>) -> bool {
    g.world.map().is_some()
}

/// `EECPNextForestTarget`
fn forest_target<'t>(g: &G<'t>, s: &mut NextState) -> Option<UnitView<'t>> {
    let center = town_tile(g.me_ptr)?;
    if !has_map(g) {
        return None;
    }
    sort_forests(g, s);
    for &id in &s.forests {
        if next_host::forest_id(id as usize) < 0 {
            continue;
        }
        let (px, py) = forest_point(id, center.0, center.1, false);
        if let Some(t) = tree_at(g, px, py, false) {
            return Some(t);
        }
    }
    None
}

/// `EECPNextWoodTarget`
fn wood_target<'t>(g: &G<'t>, s: &mut NextState) -> Option<UnitView<'t>> {
    if let Some(t) = forest_target(g, s) {
        let (x, y) = xy(&t);
        if drop_in(&ready_drops(g, false), x, y, WOOD_SLACK) {
            return Some(t);
        }
    }
    let town = town_tile(g.me_ptr)?;
    if !has_map(g) {
        return None;
    }
    let drops = ready_drops(g, false);
    let mut order: Vec<(i64, usize)> =
        (0..drops.len() / 3).map(|k| (d2(drops[3 * k], drops[3 * k + 1], town.0, town.1), 3 * k)).collect();
    order.sort();
    for &(_, d) in &order {
        let (dx, dy) = (drops[d], drops[d + 1]);
        let reach = DROP_REACH + WOOD_SLACK + drops[d + 2];
        let mut best: Option<UnitView<'t>> = None;
        let mut best_d = 0i64;
        for &id in &s.forests {
            if next_host::forest_id(id as usize) < 0 {
                continue;
            }
            let (px, py) = forest_point(id, dx, dy, false);
            let dist = d2(px, py, dx, dy);
            if dist > (reach as i64) * (reach as i64) || (best.is_some() && dist >= best_d) {
                continue;
            }
            if let Some(u) = tree_at(g, px, py, true) {
                best = Some(u);
                best_d = dist;
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------------------------
// The army's scan (EECPNextArmy.cpp's)

/// `EECPNextScan`: what the player sees now and remembers
fn scan(g: &G<'_>, s: &mut NextState, now: i32) {
    s.scan_begin();
    let mut army = [(0i64, 0i64, 0 as i32); 64];
    for p in 1..g.players().min(64) {
        let Some(o) = g.enemy(p) else { continue };
        for u in o.units() {
            let Some(c) = u.complex_unit() else { continue };
            if hp(&u) <= 0 || u.tile().is_none() || u.stats().is_none() || c.container_handle() != 0 || !g.unit_seen(&u)
            {
                continue;
            }
            let Some(k) = u.class() else { continue };
            let kind = if is_building(&k) {
                if is_tower(&k) {
                    SEEN_TOWER
                } else if !k.wall() {
                    SEEN_BUILDING
                } else {
                    -1
                }
            } else if k.category() == CAT_LAND_CITIZEN {
                SEEN_CITIZEN
            } else if k.category() == CAT_NAVAL_CITIZEN {
                SEEN_BOAT
            } else if is_soldier(&u) {
                SEEN_SOLDIER
            } else if domains(&k) & MOVEMENT_SEA != 0 && armed(&u) {
                SEEN_SHIP
            } else {
                -1
            };
            if kind < 0 {
                continue;
            }
            let (x, y) = xy(&u);
            let seen = Seen {
                unit: u.id() as i32,
                player: p as i32,
                x,
                y,
                kind,
                hit_points: hp(&u),
                strength: if matches!(kind, SEEN_SOLDIER | SEEN_TOWER | SEEN_SHIP) { strength(&u) } else { 0 },
                continent: if matches!(kind, SEEN_SOLDIER | SEEN_CITIZEN) {
                    host(EE_AI_NEXT_HOST_CONTINENT_OF, CpHandle::NULL, u.handle() as i64, 0, 0) as u16
                } else {
                    0
                },
            };
            s.seen.push(seen);
            match kind {
                SEEN_SOLDIER => {
                    let a = &mut army[p as usize];
                    a.0 += x as i64;
                    a.1 += y as i64;
                    a.2 += 1;
                }
                SEEN_CITIZEN | SEEN_BOAT => s.note_gatherer(p as i32, x, y, now),
                SEEN_TOWER => s.note_tower(p as i32, x, y, now, seen.unit),
                _ => {}
            }
        }
    }
    s.scan_end(now, &army, &mut |x, y| g.tile_seen_or_none(x, y));
}

/// `EECPNextArmyView`: the free soldiers and the enemies' army fields
fn army_view(g: &G<'_>, s: &NextState, v: &mut View) {
    let held: BTreeSet<i32> = held_ids(g.me_ptr).into_iter().collect();
    v.free_soldiers = 0;
    v.free_strength = 0;
    for u in g.me.units() {
        if is_soldier(&u) && !held.contains(&(u.id() as i32)) {
            v.free_soldiers += 1;
            v.free_strength = v.free_strength.wrapping_add(strength(&u));
        }
    }
    for e in v.enemies.iter_mut() {
        let p = e.player;
        e.towers = s.towers_of(p);
        let in_range = p > 0 && p < 64;
        e.citizens_seen = if in_range { s.seen_citizens[p as usize] } else { 0 };
        e.citizen_x = -1;
        e.citizen_y = -1;
        if let Some((x, y)) = s.best_spot(p, None) {
            e.citizen_x = x;
            e.citizen_y = y;
        }
        e.army_x = if in_range { s.army_x[p as usize] } else { -1 };
        e.army_y = if in_range { s.army_y[p as usize] } else { -1 };
    }
}

/// The ids the script holds (`EECPUnitsHeld`)
fn held_ids(me: CpHandle) -> Vec<i32> {
    crate::ai::units_bind::held_ids(me)
}

// ---------------------------------------------------------------------------------------------------------------
// The view (EECPNextBuildView)

struct Place {
    x: i32,
    y: i32,
    reach: i32,
    strength: i32,
}

fn node_cost(me: CpHandle, node: &NodeView<'_>, resource: i32, class: i32) -> i32 {
    host(EE_AI_NEXT_HOST_NODE_COST, me, node.handle() as i64, resource as i64, class as i64) as i32
}

fn node_test(node: &NodeView<'_>, obsolete: bool) -> bool {
    host(EE_AI_NEXT_HOST_NODE_TEST, CpHandle::NULL, node.handle() as i64, obsolete as i64, 0) != 0
}

fn build_view(g: &G<'_>, s: &mut NextState) -> View {
    let me = g.me_ptr;
    let tree = g.tree();
    let now = now();
    s.update_threats(now as i32);
    update_home(g, s);
    let mut v = View::default();
    let current = tree.as_ref().map_or(0, |t| t.current_epoch() as i32);
    let epochs = host(EE_AI_NEXT_HOST_EPOCH_COUNT, me, 0, 0, 0) as i32;
    let epoch_end = crate::world::view::world_options(false).mEpochEnd;
    v.player = g.id() as i32;
    v.time = now as i32;
    v.epoch = current;
    v.epoch_start = s.epoch_start as i32;
    v.last_epoch = if epoch_end < epochs - 1 { epoch_end } else { epochs - 1 };
    v.advancing = (host(EE_AI_NEXT_HOST_PENDING_EPOCH, me, 0, 0, 0) != TECH_NONE) as i32;
    let caps: [i32; 7] = g.me.player().saved.mResourceCaps;
    for i in 0..5 {
        v.stock[i] = caps[RESOURCE_FOOD as usize + i];
        v.income[i] = s.income_last(i);
        v.income_total[i] = s.income_total[i];
    }
    v.population = next_host::population(me, next_host::PopQuery::TotalNoPending) as i32;
    v.population_cap = next_host::population(me, next_host::PopQuery::Limit) as i32;
    let town = town_tile(me);
    let (town_x, town_y) = town.unwrap_or((-1, -1));
    v.town_x = town_x;
    v.town_y = town_y;
    v.claim_range = next_value::CLAIM_RANGE;

    // the player's own units: citizens, boats, buildings, soldiers, drop sites and towers
    let mut buildings: BTreeMap<i32, next_value::Buildings> = BTreeMap::new();
    let mut soldiers: BTreeMap<i32, Soldiers> = BTreeMap::new();
    let mut in_production: BTreeMap<i32, i32> = BTreeMap::new();
    let mut built: BTreeMap<i32, i32> = BTreeMap::new();
    let (mut drops, mut food_drops, mut towers) = (Vec::new(), Vec::new(), Vec::new());
    for u in g.me.units() {
        let Some(c) = u.complex_unit() else { continue };
        if hp(&u) <= 0 {
            continue;
        }
        let Some(k) = u.class() else { continue };
        let t = k.unit_type() as i32;
        let category = k.category();
        if category == CAT_LAND_CITIZEN {
            v.citizens += 1;
            let goal = c.active_goal();
            let resource = g.goal_target(&c, GOAL_GATHER, next_host::GoalTargetKind::Gather);
            let prey = g.goal_target(&c, GOAL_ATTACK_UNIT, next_host::GoalTargetKind::Attack);
            let hunting = resource.as_ref().and_then(|r| r.class()).is_some_and(|rc| rc.family() == FAMILY_ANIMAL)
                || prey.as_ref().and_then(|p| p.class()).is_some_and(|pc| pc.family() == FAMILY_ANIMAL);
            let r = match &resource {
                Some(r) => r.resource_type() as i32 - RESOURCE_FOOD,
                None if hunting => 0,
                None => -1,
            };
            if (0..5).contains(&r) {
                v.gatherers[r as usize] += 1;
            } else if goal.is_none() {
                v.idle += 1;
            }
            if hunting {
                v.hunters += 1;
            }
        } else if category == CAT_NAVAL_CITIZEN {
            v.boats += 1;
        }
        if is_building(&k) {
            let e = buildings.entry(t).or_default();
            e.unit_type = t;
            if c.is_built() {
                e.finished += 1;
                *built.entry(t).or_default() += 1;
                let queue = c.build_queue_len() as i32;
                if queue > 0 {
                    e.busy += 1;
                }
                e.queue += queue;
                for q in 0..queue as usize {
                    let id = c.build_queue_technology(q).unwrap_or(0);
                    let made =
                        if id >= 0 && id < epochs as i64 { None } else { tree.as_ref().and_then(|tr| tr.node(id)) };
                    if let Some(d) = made.as_ref().and_then(node_data) {
                        if d.mMakesUnit {
                            *in_production.entry(d.mUnitClass).or_default() += 1;
                        }
                    }
                }
            } else {
                e.unfinished += 1;
            }
            let half = tile_size(&k) / 2;
            let (x, y) = xy(&u);
            let place = || Place { x: x.wrapping_add(half), y: y.wrapping_add(half), reach: half, strength: 0 };
            let ut = t as u64;
            if ut == TYPE_TOWN_CENTER || ut == TYPE_CAPITOL || ut == TYPE_SETTLEMENT {
                drops.push(place());
                food_drops.push(place());
            } else if ut == TYPE_GRANARY {
                food_drops.push(place());
            }
            if is_tower(&k) {
                towers.push(place());
            }
        } else if is_soldier(&u) {
            let e = soldiers.entry(t).or_default();
            e.unit_type = t;
            e.count += 1;
            e.strength = e.strength.wrapping_add(strength(&u));
            v.army_count += 1;
            v.army_strength = v.army_strength.wrapping_add(strength(&u));
        }
    }
    v.buildings = buildings.into_values().collect();
    v.soldiers = soldiers.into_values().collect();

    // other players' units the player sees now: the threats near the town, the scouting
    let mut threats: BTreeMap<i32, Threat> = BTreeMap::new();
    let mut enemy_soldiers = Vec::new();
    let range = v.claim_range;
    for p in 1..g.players().min(64) {
        let Some(o) = g.enemy(p) else { continue };
        let (mut seen, mut seen_strength) = (0 as i32, 0 as i32);
        let mut any = false;
        for u in o.units() {
            if u.complex_unit_handle() == 0 || hp(&u) <= 0 || u.tile().is_none() || !g.unit_seen(&u) {
                continue;
            }
            any = true;
            let t = u.class().map_or(u64::MAX, |c| c.unit_type());
            let (x, y) = xy(&u);
            if t == TYPE_TOWN_CENTER || t == TYPE_CAPITOL {
                s.seen_town_x[p as usize] = x;
                s.seen_town_y[p as usize] = y;
            }
            if !is_soldier(&u) {
                continue;
            }
            let st = strength(&u);
            seen += 1;
            seen_strength = seen_strength.wrapping_add(st);
            enemy_soldiers.push(Place { x, y, reach: 0, strength: st });
            if town.is_none() {
                continue;
            }
            let dd = d2(x, y, town_x, town_y);
            if dd > (range as i64) * (range as i64) {
                continue;
            }
            let th = threats.entry(p as i32).or_default();
            let distance = isqrt(dd);
            if th.count == 0 || distance < th.distance {
                th.x = x;
                th.y = y;
                th.distance = distance;
            }
            th.player = p as i32;
            th.count += 1;
            th.strength = th.strength.wrapping_add(st);
        }
        if any {
            s.last_seen[p as usize] = now;
        }
        if seen > 0 {
            s.seen_army[p as usize] = seen;
            s.seen_strength[p as usize] = seen_strength;
        }
        v.enemies.push(Enemy {
            player: p as i32,
            epoch: o.tech_tree().map_or(0, |t| t.current_epoch() as i32),
            seen_army: s.seen_army[p as usize],
            seen_strength: s.seen_strength[p as usize],
            last_seen: s.last_seen[p as usize] as i32,
            town_x: s.seen_town_x[p as usize],
            town_y: s.seen_town_y[p as usize],
            ..Default::default()
        });
    }
    for th in threats.into_values() {
        v.threat_strength = v.threat_strength.wrapping_add(th.strength);
        v.threats.push(th);
    }

    // the resource centres
    let limit = g.mining_limit();
    let ready = ready_drops(g, false);
    let ready_food = ready_drops(g, true);
    for k in 0..rc_count(me) {
        let (unit, active, units) = rc(me, k);
        let units: Vec<UnitView<'_>> = units.iter().filter_map(|&h| g.unit(h)).collect();
        let mut site = Site { index: k as i32, resource: -1, x: -1, y: -1, ..Default::default() };
        site.id = if let Some(u) = units.first() {
            u.id() as i32
        } else if let Some(u) = g.unit(unit) {
            -(u.id() as i32)
        } else {
            -(k as i32) - 1
        };
        let mut counts = [0 as i32; 5];
        for u in &units {
            let r = u.resource_type() as i32 - RESOURCE_FOOD;
            if resource_left(u) && (0..5).contains(&r) {
                counts[r as usize] += 1;
                if s.is_home(u.id() as i32) {
                    site.home = 1;
                }
            }
        }
        site.holds = counts;
        v.site_units.push(units.iter().filter(|u| resource_left(u)).map(|u| u.id() as i32).collect());
        for r in 0..5 {
            if counts[r] > 0 && (site.resource < 0 || counts[r] > counts[site.resource as usize]) {
                site.resource = r as i32;
            }
        }
        site.claimed = active as i32;
        if site.resource >= 0 {
            for u in &units {
                if !resource_left(u) || u.resource_type() as i32 != RESOURCE_FOOD + site.resource {
                    continue;
                }
                if site.units == 0 {
                    (site.x, site.y) = xy(u);
                    site.patch = (u.class().map(|c| c.unit_type()) == Some(TYPE_FORAGE_BUSH)) as i32;
                    (site.blocked, site.cause) = site_blocked(g, s, u);
                }
                site.units += 1;
                site.amount = site.amount.wrapping_add(u.resource_amount() as i32);
                site.workers += assigned(g, u.handle());
            }
            site.capacity = site.units.wrapping_mul(limit);
            if site.patch != 0 && site.capacity > PATCH_PLACES {
                site.capacity = PATCH_PLACES;
            }
            site.room = (site.capacity - site.workers).max(0);
        } else {
            let t = next_host::rc_center(me, k);
            site.x = t[0];
            site.y = t[1];
        }
        if site.x >= 0 && site.y >= 0 {
            if let Some(map) = g.world.map() {
                site.explored = map.tile(site.x as i64, site.y as i64).is_some_and(|t| g.visible(&t)) as i32;
            }
        }
        for u in &units {
            let r = u.resource_type() as i32 - RESOURCE_FOOD;
            if !resource_left(u) || !(0..5).contains(&r) {
                continue;
            }
            let r = r as usize;
            let (ux, uy) = xy(u);
            if site.ready[r] == 0 && drop_in(if r == 0 { &ready_food } else { &ready }, ux, uy, DROP_SLACK) {
                site.ready[r] = 1;
            }
            let list = if r == 0 { &food_drops } else { &drops };
            for d in list {
                if site.drop[r] != 0 {
                    break;
                }
                let reach = DROP_REACH + DROP_SLACK + d.reach;
                if d2(ux, uy, d.x, d.y) <= (reach as i64) * (reach as i64) {
                    site.drop[r] = 1;
                }
            }
        }
        site.distance = if town.is_some() { isqrt(d2(site.x, site.y, town_x, town_y)) } else { 0 };
        let list = if site.resource == 0 { &food_drops } else { &drops };
        for d in list {
            if site.has_drop != 0 {
                break;
            }
            let reach = DROP_REACH + d.reach;
            site.has_drop = (d2(site.x, site.y, d.x, d.y) <= (reach as i64) * (reach as i64)) as i32;
        }
        for t in &towers {
            if site.has_tower != 0 {
                break;
            }
            site.has_tower = (d2(site.x, site.y, t.x, t.y) <= (TOWER_RANGE * TOWER_RANGE) as i64) as i32;
        }
        for e in &enemy_soldiers {
            if d2(site.x, site.y, e.x, e.y) <= (SITE_DANGER_RANGE * SITE_DANGER_RANGE) as i64 {
                site.danger = site.danger.wrapping_add(e.strength);
            }
        }
        if in_danger(me, site.x, site.y) {
            site.danger += 1;
        }
        v.sites.push(site);
    }

    // the next epoch
    if let Some(tr) = &tree {
        let next = current + 1;
        if next < epochs && (next as i64) < tr.epochs() && current < epoch_end {
            let epoch = tr.epoch(next as i64);
            if let Some(e) = &epoch {
                if let Some(node) = tr.node(e.id()) {
                    for i in 0..5 {
                        v.next_epoch_cost[i] = node_cost(me, &node, RESOURCE_FOOD + i as i32, TYPE_TOWN_CENTER as i32);
                    }
                }
                let missing = (e.required_sol() - e.current_sol()) as i32;
                v.sol_missing = missing.max(0);
            }
            if next + 1 < epochs && ((next + 1) as i64) < tr.epochs() && next < epoch_end {
                if let Some(node2) = tr.epoch(next as i64 + 1).and_then(|e2| tr.node(e2.id())) {
                    for i in 0..5 {
                        v.epoch2_cost[i] = node_cost(me, &node2, RESOURCE_FOOD + i as i32, TYPE_TOWN_CENTER as i32);
                    }
                }
            }
        }

        // what the player can make now
        for c in 0..ClassView::count(g.t) {
            let Some(class) = ClassView::by_index(g.t, c) else { continue };
            let Some(node) = tr.node(class.technology()) else { continue };
            let Some(data) = node_data(&node) else { continue };
            if !data.mMakesUnit || data.mUnitClass != c as i32 || !node_test(&node, false) || node_test(&node, true) {
                continue;
            }
            let mut cost = ClassCost { unit_type: c as i32, ..Default::default() };
            for i in 0..5 {
                cost.cost[i] = node_cost(me, &node, RESOURCE_FOOD + i as i32, c as i32);
            }
            cost.building = is_building(&class) as i32;
            let cf = &class.unit_class().fields;
            cost.military = crate::ai::military::military_class(
                class.category(),
                class.unit_type(),
                cf.mMaxVelocity,
                cf.mIsProjectile,
            ) as i32;
            let n = node.unit_classes_len();
            cost.producer = if n > 0 { node.unit_class(0) as i32 } else { -1 };
            for i in 0..n {
                if let Some(m) = built.get(&(node.unit_class(i) as i32)) {
                    cost.producers += m;
                }
            }
            cost.in_production = in_production.get(&(c as i32)).copied().unwrap_or(0);
            cost.counts_toward_epoch = data.mCountsTowardEpoch as i32;
            v.costs.push(cost);
        }
    }

    // §8.35: the game near the town, the hunters, and the forest edge the wood gatherers go to
    v.wood_x = -1;
    v.wood_y = -1;
    if town.is_some() {
        let reach = next_value::CLAIM_RANGE.max(HUNT_RANGE);
        if let Some(gaia) = g.world.player(0) {
            for a in gaia.units() {
                if v.hunt >= HUNT_MAX {
                    break;
                }
                let Some(k) = a.class() else { continue };
                if k.family() != FAMILY_ANIMAL
                    || a.resource_type() as i32 != RESOURCE_FOOD
                    || a.resource_amount() <= 0
                    || hp(&a) <= 0
                    || a.tile().is_none()
                    || attack(&a).unwrap_or(0.0) != 0.0
                {
                    continue;
                }
                let (x, y) = xy(&a);
                if d2(x, y, town_x, town_y) > (reach as i64) * (reach as i64) {
                    continue;
                }
                if !g.unit_visible(&a) || site_blocked(g, s, &a).0 > BLOCKED_UNEXPLORED {
                    continue;
                }
                v.hunt += 1;
            }
        }
        v.wood_ready = wood_target(g, s).is_some() as i32;
        if let Some(t) = forest_target(g, s) {
            if t.tile().is_some() {
                (v.wood_x, v.wood_y) = xy(&t);
                v.wood_distance = isqrt(d2(v.wood_x, v.wood_y, town_x, town_y));
                for d in &drops {
                    if v.wood_drop != 0 {
                        break;
                    }
                    let reach = DROP_REACH + d.reach;
                    v.wood_drop = (d2(v.wood_x, v.wood_y, d.x, d.y) <= (reach as i64) * (reach as i64)) as i32;
                }
            }
        }
    }

    v.events = s.events.iter().map(|e| ViewEvent { kind: e.kind, unit_type: e.unit_type, count: e.count }).collect();
    army_view(g, s, &mut v);
    if trace_on() && now % 60000 < 1000 && experiment(me, c"sitetrace") {
        trace_sites(g, &v);
    }
    v
}

/// TEST ONLY (EE_AI_EXP sitetrace): one line a minute for each site the gatherers would pass over but for being out
/// of sight
fn trace_sites(g: &G<'_>, v: &View) {
    const REASONS: [&str; 6] = ["ok", "unexplored", "enemy_near", "danger", "area", "tower"];
    const NAMES: [&str; 5] = ["food", "wood", "stone", "gold", "iron"];
    for site in &v.sites {
        if site.resource < 0 || site.blocked < BLOCKED_ENEMY_NEAR || site.blocked > BLOCKED_TOWER {
            continue;
        }
        let head = format!(
            "site={} res={} d={} claimed={} home={} blocked={}",
            site.index + 1,
            NAMES[site.resource as usize],
            site.distance,
            site.claimed,
            site.home,
            REASONS[site.blocked as usize]
        );
        let cause = if site.cause != 0 { g.by_id(site.cause) } else { None };
        let Some((c, k, owner)) = cause.and_then(|c| Some((c, c.class()?, c.player()?))) else {
            trace(g.me_ptr, None, "next.sitecheck", &format!("{head} cause=-"));
            continue;
        };
        let (cx, cy) = xy(&c);
        trace(
            g.me_ptr,
            None,
            "next.sitecheck",
            &format!(
                "{head} cause={} owner=p{} cat={} cd={} seen={}",
                String::from_utf8_lossy(&class_name(k.unit_type() as i32)),
                owner.id(),
                k.category() as i32,
                isqrt(d2(site.x, site.y, cx, cy)),
                g.unit_seen(&c) as i32
            ),
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The citizens' losses (the AI trace only: nothing here is read by the game)

#[derive(Clone, Copy, Default)]
struct LossHit {
    first: i32,
    last: i32,
    what: i32,
    incident: i32,
}

#[derive(Clone, Copy, Default)]
struct Incident {
    id: i32,
    x: i32,
    y: i32,
    distance: i32,
    start: i32,
    last: i32,
    hits: i32,
    lost: i32,
    foes: i32,
    foe_strength: i32,
    attacker: i32,
    guard0: i32,
    own0: i32,
    tower0: i32,
    guard_at: i32,
}

#[derive(Default)]
struct Losses {
    hits: BTreeMap<i32, LossHit>,
    incidents: Vec<Incident>,
    next_id: i32,
    time: i32,
}

static LOSSES: Mutex<Vec<Losses>> = Mutex::new(Vec::new());

fn with_losses<R>(id: usize, now: i32, f: impl FnOnce(&mut Losses) -> R) -> R {
    let mut all = LOSSES.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() < 64 {
        all.resize_with(64, Losses::default);
    }
    let l = &mut all[id];
    if now < l.time {
        // a new game in the same process
        l.hits.clear();
        l.incidents.clear();
        l.next_id = 0;
    }
    l.time = now;
    f(l)
}

/// `EECPNextArmyNewGame` (EECPNewGame, at each new world): every player's loss hits and incidents, next incident id and
/// last loss time cleared, as at the process's start (`with_losses` makes the 64 defaults again)
fn new_game_losses() {
    LOSSES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

const DOING: [&str; 14] = [
    "idle", "forage", "hunt", "fish", "farm", "food", "wood", "stone", "gold", "iron", "build", "fight", "move",
    "other",
];

/// `EECPNextDoing`: what a complex unit is doing
fn doing(g: &G<'_>, c: &UnitView<'_>) -> i32 {
    let Some((kind, _)) = c.active_goal() else { return 0 };
    match kind {
        GOAL_GATHER => {
            let Some(r) = g.goal_target(c, GOAL_GATHER, next_host::GoalTargetKind::Gather) else { return 13 };
            match r.resource_type() as i32 {
                2 => {
                    let k = r.class();
                    let t = k.as_ref().map_or(u64::MAX, |k| k.unit_type());
                    let f = k.as_ref().map_or(u64::MAX, |k| k.family());
                    if t == TYPE_FORAGE_BUSH {
                        1
                    } else if f == FAMILY_ANIMAL {
                        2
                    } else if f == FAMILY_FISH || t == TYPE_FISH {
                        3
                    } else if t == TYPE_FARM || t == TYPE_ROBOTIC_FARM {
                        4
                    } else {
                        5
                    }
                }
                3 => 6,
                4 => 7,
                5 => 8,
                6 => 9,
                _ => 13,
            }
        }
        GOAL_ATTACK_UNIT => {
            let animal = g
                .goal_target(c, GOAL_ATTACK_UNIT, next_host::GoalTargetKind::Attack)
                .and_then(|t| t.class())
                .is_some_and(|k| k.family() == FAMILY_ANIMAL);
            if animal {
                2
            } else {
                11
            }
        }
        GOAL_BUILD_REPAIR => 10,
        GOAL_LOCATION => 12,
        _ => 13,
    }
}

/// `EECPNextAround`: the foes round a tile, the own soldiers, the nearest own built tower and drop site
fn around(g: &G<'_>, x: i32, y: i32, range: i32) -> (i32, i32, i32, i32, i32, i32) {
    let (mut foes, mut st, mut animals, mut own) = (0 as i32, 0 as i32, 0 as i32, 0 as i32);
    let (mut tower, mut drop) = (-1 as i32, -1 as i32);
    let r2 = (range as i64) * (range as i64);
    for p in 0..g.players().min(64) {
        let Some(o) = g.player(p) else { continue };
        let is_own = g.is_me(&o);
        if !is_own && p > 0 && g.is_ally(&o) {
            continue;
        }
        for u in o.units() {
            let Some(c) = u.complex_unit() else { continue };
            if hp(&u) <= 0 || u.stats().is_none() || c.container_handle() != 0 || xy(&u).0 == NO_TILE {
                continue;
            }
            let (ux, uy) = xy(&u);
            let dd = d2(ux, uy, x, y);
            let Some(k) = u.class() else { continue };
            if is_own {
                if is_building(&k) && c.is_built() {
                    let distance = isqrt(dd);
                    if is_tower(&k) && armed(&u) && (tower < 0 || distance < tower) {
                        tower = distance;
                    }
                    if is_drop_site(&k) && (drop < 0 || distance < drop) {
                        drop = distance;
                    }
                } else if is_soldier(&u) && dd <= r2 {
                    own += 1;
                }
                continue;
            }
            if p == 0 {
                if armed(&u) && k.family() == FAMILY_ANIMAL && dd <= 16 {
                    animals += 1;
                }
                continue;
            }
            if dd > r2 {
                continue;
            }
            if is_soldier(&u)
                || (is_building(&k) && is_tower(&k) && armed(&u))
                || (domains(&k) & MOVEMENT_SEA != 0
                    && armed(&u)
                    && !is_building(&k)
                    && k.category() != CAT_NAVAL_CITIZEN)
            {
                foes += 1;
                st = st.wrapping_add(strength(&u));
            }
        }
    }
    (foes, st, animals, own, tower, drop)
}

fn town_distance(me: CpHandle, x: i32, y: i32) -> i32 {
    match town_tile(me) {
        Some((tx, ty)) => isqrt(d2(x, y, tx, ty)),
        None => -1,
    }
}

fn has_state(me: CpHandle) -> bool {
    !next_state_of(me).is_null()
}

/// `EECPNextTraceHit`: a hit on a land citizen (`attacker` the attacker's player id).
pub(crate) fn ee_ai_next_trace_hit(me: CpHandle, attacker: i32, unit: u64) {
    world_read(|t| {
        let Some(g) = G::new(t, me) else { return };
        let id = g.id();
        if !trace_on() || !has_state(me) || id >= 64 {
            return;
        }
        let Some(u) = g.unit(unit) else { return };
        let Some(c) = u.complex_unit() else { return };
        if u.class().map(|k| k.category()) != Some(CAT_LAND_CITIZEN) || xy(&u).0 == NO_TILE {
            return;
        }
        let now = now() as i32;
        let (x, y) = xy(&u);
        let unit_id = u.id() as i32;
        // (the reset first, then the scan of the world, as the C++)
        with_losses(id as usize, now, |_| ());
        let (foes, st, _, own, tower, _) = around(&g, x, y, 10);
        let what = doing(&g, &c);
        let distance = town_distance(me, x, y);
        with_losses(id as usize, now, |l| {
            let k = match l.incidents.iter().position(|i| now - i.last <= 30000 && near(i.x, i.y, x, y, 20)) {
                Some(k) => k,
                None => {
                    l.next_id += 1;
                    l.incidents.push(Incident {
                        id: l.next_id,
                        x,
                        y,
                        distance,
                        start: now,
                        attacker,
                        guard0: -1,
                        own0: own,
                        tower0: tower,
                        guard_at: -1,
                        ..Default::default()
                    });
                    l.incidents.len() - 1
                }
            };
            let inc = &mut l.incidents[k];
            inc.last = now;
            inc.hits += 1;
            inc.foes = inc.foes.max(foes);
            inc.foe_strength = inc.foe_strength.max(st);
            let inc_id = inc.id;
            let hit = l.hits.entry(unit_id).or_default();
            if hit.last == 0 || now - hit.last > 30000 {
                hit.first = now;
                hit.what = what;
            }
            hit.last = now;
            hit.incident = inc_id;
        });
    });
}

/// `EECPNextTraceDeath`: a citizen or fishing boat lost.
pub(crate) fn ee_ai_next_trace_death(me: CpHandle, unit: u64) {
    world_read(|t| {
        let Some(g) = G::new(t, me) else { return };
        let id = g.id();
        if !trace_on() || !has_state(me) || id >= 64 {
            return;
        }
        let Some(u) = g.unit(unit) else { return };
        let Some(c) = u.complex_unit() else { return };
        let category = u.class().map_or(u64::MAX, |k| k.category());
        if category != CAT_LAND_CITIZEN && category != CAT_NAVAL_CITIZEN {
            return;
        }
        let boat = category == CAT_NAVAL_CITIZEN;
        let now = now() as i32;
        with_losses(id as usize, now, |_| ());
        let (x, y) = xy(&u);
        let killer = g.unit(c.last_attacker_handle());
        let (mut kp, mut kc, mut kd, mut kind) = (-1 as i32, -1 as i32, -1 as i32, '-');
        if let Some((k, kclass)) = killer.as_ref().and_then(|k| Some((k, k.class()?))) {
            kp = k.player().map_or(-1, |p| p.id() as i32);
            kc = kclass.unit_type() as i32;
            let (kx, ky) = xy(k);
            if kx != NO_TILE {
                kd = isqrt(d2(kx, ky, x, y));
            }
            kind = if kp == 0 {
                'a'
            } else if is_building(&kclass) {
                if is_tower(&kclass) {
                    't'
                } else {
                    'b'
                }
            } else if kclass.category() == CAT_LAND_CITIZEN {
                'c'
            } else if is_soldier(k) {
                's'
            } else if domains(&kclass) & MOVEMENT_SEA != 0 {
                'n'
            } else {
                'o'
            };
        }
        let (foes, st, animals, own, tower, drop) = around(&g, x, y, 10);
        let now_doing = doing(&g, &c);
        let distance = town_distance(me, x, y);
        let epoch = g.tree().map_or(-1, |t| t.current_epoch() as i32);
        let unit_id = u.id() as i32;
        let (what, hit_ms, inc_id, inc_ms) = with_losses(id as usize, now, |l| {
            let (mut what, mut hit_ms, mut inc_id, mut inc_ms) = (now_doing, -1 as i32, 0 as i32, -1 as i32);
            if let Some(h) = l.hits.remove(&unit_id) {
                what = h.what;
                hit_ms = now - h.first;
                inc_id = h.incident;
            }
            for i in l.incidents.iter_mut() {
                if i.id == inc_id {
                    i.lost += 1;
                    inc_ms = now - i.start;
                }
            }
            (what, hit_ms, inc_id, inc_ms)
        });
        let kname = if kc >= 0 { String::from_utf8_lossy(&class_name(kc)).into_owned() } else { "-".to_string() };
        trace(
            me,
            NEXT,
            "next.death",
            &format!(
                "unit={} x={x} y={y} d={distance} epoch={epoch} killer={kp}:{kname}:{kind} kd={kd} doing={} now={} \
             hit={hit_ms} inc={inc_id} inc_ms={inc_ms} foes={foes}/{st} animals={animals} own={own} guard=-1:-:0 \
             tower={tower} drop={drop}",
                if boat { "boat" } else { "citizen" },
                DOING.get(what as usize).unwrap_or(&"?"),
                DOING.get(now_doing as usize).unwrap_or(&"?"),
            ),
        );
    });
}

/// `EECPNextTraceIncidents`: each step (trace on), an incident with no hit for 30 s is closed
fn trace_incidents(me: CpHandle, id: u32, now: i32) {
    if !trace_on() || id >= 64 {
        return;
    }
    let lines = with_losses(id as usize, now, |l| {
        let mut lines = Vec::new();
        let mut k = l.incidents.len();
        while k > 0 {
            k -= 1;
            let i = l.incidents[k];
            if now - i.last <= 30000 {
                continue;
            }
            lines.push(format!(
                "id={} x={} y={} d={} start={} ms={} hits={} lost={} foes={}/{} attacker={} guard0={} own0={} \
                 tower0={} guard_ms={}",
                i.id,
                i.x,
                i.y,
                i.distance,
                i.start,
                i.last - i.start,
                i.hits,
                i.lost,
                i.foes,
                i.foe_strength,
                i.attacker,
                i.guard0,
                i.own0,
                i.tower0,
                if i.guard_at >= 0 { i.guard_at - i.start } else { -1 }
            ));
            l.incidents.remove(k);
        }
        l.hits.retain(|_, h| now - h.last <= 120000);
        lines
    });
    for line in lines {
        trace(me, None, "next.raid", &line);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The strategy (EECPNextLua.cpp's)

const STATUS_NO_FILE: u32 = 3;
const STATUS_BAD_VALUE: u32 = 8;

/// TEST ONLY: EE_AI_SCRIPTS=<dir> is read before Data\ai (dir stands for Data\ai)
fn scripts_override() -> &'static Option<String> {
    static DIR: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| match std::env::var("EE_AI_SCRIPTS") {
        Ok(mut d) if !d.is_empty() => {
            if !d.ends_with('\\') && !d.ends_with('/') {
                d.push('\\');
            }
            Some(d)
        }
        _ => None,
    })
}

fn read_file(path: &str) -> Option<Vec<u8>> {
    let p = cstr(path.as_bytes());
    next_host::read_file(&p)
}

/// `EECPNextReadScript`: `path` is "ai\<module path>.lua"
fn read_script(path: &str) -> Option<Vec<u8>> {
    if let (Some(dir), Some(rest)) = (scripts_override(), path.strip_prefix("ai\\")) {
        let mut p = format!("{dir}{rest}");
        if cfg!(not(windows)) {
            p = p.replace('\\', "/");
        }
        let c = cstr(p.as_bytes());
        if next_host::file_exists(&c) {
            return read_file(&p);
        }
    }
    read_file(&format!("Data\\{path}"))
}

/// print(...) from a script: a next.print trace line
fn print(context: *mut c_void, text: &CStr) {
    if !trace_on() {
        return;
    }
    trace_line(CpHandle::from_ptr(context), None, "next.print", &next_value::one_line(text.to_bytes()));
}

fn status_text(status: u32) -> String {
    lua_host::status_name(status).to_string_lossy().replace(' ', "_")
}

/// `EECPNextError`: a failed call: a next.error line in the AI trace and the game log; EE-SIM also writes it to
/// stderr. The seat issues no orders this step; the reflexes go on.
fn error(me: CpHandle, s: Option<&mut NextState>, what: &str, status: u32, message: &[u8]) {
    let status = status_text(status);
    let message = next_value::one_line(message);
    let message =
        String::from_utf8_lossy(&message[..message.iter().position(|&c| c == 0).unwrap_or(message.len())]).into_owned();
    if let Some(s) = s {
        s.errors += 1;
    }
    let id = player_id(me);
    let t = now();
    if trace_on() {
        trace_line(me, NEXT, "next.error", format!("in={what} status={status} msg={message}").as_bytes());
    } else if host(EE_AI_NEXT_HOST_GAME_LOG_ON, me, 0, 0, 0) != 0 {
        let mut line = format!("EE-AI {t} p{id} next next.error in={what} status={status} msg={message}\n");
        truncate(&mut line, 699);
        let c = cstr(line.as_bytes());
        host(EE_AI_NEXT_HOST_GAME_LOG, me, c.as_ptr() as i64, 0, 0);
    }
    if host(EE_AI_NEXT_HOST_SIM_MODE, me, 0, 0, 0) != 0 {
        next_host::stderr_write(&format!("SIM next.error p{id} t={t} in={what} status={status} msg={message}\n"));
    }
}

/// A `String` cut to at most `n` bytes (as snprintf's buffer cuts it; on a byte boundary, the text is bytes)
fn truncate(s: &mut String, n: usize) {
    if s.len() > n {
        let mut b = std::mem::take(s).into_bytes();
        b.truncate(n);
        *s = String::from_utf8_lossy(&b).into_owned();
    }
}

fn engine_log(text: &str) {
    let c = cstr(text.as_bytes());
    host(EE_AI_NEXT_HOST_ENGINE_LOG, CpHandle::NULL, c.as_ptr() as i64, 0, 0);
}

/// TEST ONLY: EE_AI_NEXT_SCRIPT, the script per player (a comma or / list by player id from player 1)
fn script_override(id: u32) -> Vec<u8> {
    static LIST: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let list = LIST.get_or_init(|| {
        let v = std::env::var("EE_AI_NEXT_SCRIPT").unwrap_or_default();
        if v.is_empty() {
            Vec::new()
        } else {
            v.split([',', '/']).map(str::to_string).collect()
        }
    });
    if list.is_empty() {
        return Vec::new();
    }
    let k = (if id > 0 { id - 1 } else { 0 }) as usize % list.len();
    list[k].as_bytes().to_vec()
}

/// `EECPNextChooseScript`
fn choose_script(id: u32, s: &mut NextState) -> Vec<u8> {
    let mut script = script_override(id);
    if script.is_empty() {
        if s.ai.is_empty() {
            let (found, classic) = host_bytes(EE_AI_NEXT_HOST_CLASSIC_AI, CpHandle::NULL, 0);
            s.ai = if found != 0 { classic } else { b"none".to_vec() };
        }
        let c = cstr(&s.ai);
        let (found, v) = host_bytes(EE_AI_NEXT_HOST_AI_SCRIPT, CpHandle::NULL, c.as_ptr() as i64);
        if found != 0 {
            script = v;
        }
    }
    script
}

fn new_host(seed: u64, me: CpHandle, play: bool) -> LuaHost {
    let config = Config {
        seed,
        memory_limit: 32 << 20,
        budget: 2_000_000,
        read: Some(Box::new(|path: &str| read_script(path))),
        write: if play { Some(print) } else { None },
        write_context: if play { me.as_ptr() } else { std::ptr::null_mut() },
        check_memory: true,
        open: if play { Some(crate::ai::units_bind::ee_ai_units_open) } else { None },
        open_context: if play { me.as_ptr() } else { std::ptr::null_mut() },
    };
    LuaHost::new(config)
}

fn last_error(h: &LuaHost) -> (u32, Vec<u8>) {
    (h.status() as u32, h.error().to_vec())
}

/// `EECPNextOpen`: the Lua state, made and loaded at the first step (a loaded game gets its memory back here)
///
/// No `&mut NextState` reference lives across a Lua call: the script's top level and its steps call the bindings,
/// which reach the state again (the gather safety's tests).
fn open(me: CpHandle, id: u32) -> bool {
    let seed = host(EE_AI_NEXT_HOST_GAME_SEED, me, 0, 0, 0) as u32;
    let mut lua = new_host(lua_value::seed(seed, id as u32), me, true);
    let (module, name) = with_next_mut(me, |s| (cstr(&s.script), String::from_utf8_lossy(&s.script).into_owned()));
    if !lua.load(Some(&module), false) {
        let (st, e) = last_error(&lua);
        with_next_mut(me, |s| {
            s.lua = Some(lua);
            error(me, Some(s), "load", st, &e);
        });
        return false;
    }
    let restore = with_next_mut(me, |s| {
        if s.restore {
            s.restore = false;
            Some(std::mem::take(&mut s.restore_bytes))
        } else {
            None
        }
    });
    if let Some(bytes) = restore {
        if !lua.restore_memory(&bytes) {
            let (st, e) = last_error(&lua);
            with_next_mut(me, |s| {
                s.lua = Some(lua);
                error(me, Some(s), "restore", st, &e);
            });
            return false;
        }
        with_next_mut(me, |s| {
            s.lua = Some(lua);
            s.started = true;
        });
        trace(me, NEXT, "next.script", &format!("name={name} restored=1"));
    } else {
        with_next_mut(me, |s| s.lua = Some(lua));
        trace(me, NEXT, "next.script", &format!("name={name}"));
    }
    true
}

/// `EECPNextPrepare`: the next engine's start: resolves the script and loads it -> false when it cannot (logged).
pub(crate) fn ee_ai_next_prepare(me: CpHandle) -> bool {
    let saved = scope("next");
    let ok = prepare(me);
    scope_end(saved);
    ok
}

fn prepare(me: CpHandle) -> bool {
    let id = player_id(me);
    let (need_open, ok_early) = with_next_mut(me, |s| {
        if s.script.is_empty() {
            s.script = choose_script(id, s);
            if s.script.is_empty() {
                engine_log(&format!(
                    "p{id}: the AI '{}' is not in Data/ai/ais.json: the seat stands idle",
                    String::from_utf8_lossy(&s.ai)
                ));
                s.failed = true;
                return (false, false);
            }
        }
        if s.lua.is_some() || s.failed {
            return (false, true);
        }
        (true, true)
    });
    if !need_open {
        return ok_early;
    }
    if !open(me, id) {
        with_next_mut(me, |s| {
            engine_log(&format!(
                "p{id}: the AI '{}' (script {}) did not load: the seat stands idle",
                String::from_utf8_lossy(&s.ai),
                String::from_utf8_lossy(&s.script)
            ));
            s.failed = true;
        });
        return false;
    }
    true
}

fn value_text(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    lua_value::to_text(v, &mut out);
    out
}

/// TEST ONLY (EE_AI_BINDING_TRACE): the step's view and orders
fn trace_step(id: u32, what: &str, view: &Value, orders: &Value) {
    if !crate::ai::binding_trace::ee_ai_binding_trace_on() {
        return;
    }
    let (v, o) = (value_text(view), value_text(orders));
    crate::ai::binding_trace::trace_step(id as i64, what, &v, &o);
}

fn run_orders(me: CpHandle, s: &mut NextState, orders: &Value, what: &str) {
    match next_value::run_orders(orders) {
        Err(m) => error(me, Some(s), what, STATUS_BAD_VALUE, m.as_bytes()),
        Ok((lines, results)) => {
            for (event, text) in lines {
                trace(me, None, event, &text);
            }
            s.results.extend(results);
        }
    }
}

/// `EECPNextStrategyStep`
fn strategy_step(me: CpHandle, id: u32, view: &View) {
    let (failed, need_open) = with_next_mut(me, |s| {
        if s.script.is_empty() {
            s.script = choose_script(id, s);
            if s.script.is_empty() {
                s.failed = true;
                let m = format!("the AI '{}' is not in Data/ai/ais.json", String::from_utf8_lossy(&s.ai));
                error(me, Some(s), "load", STATUS_NO_FILE, m.as_bytes());
                return (true, false);
            }
        }
        (s.failed, s.lua.is_none())
    });
    if failed {
        return;
    }
    if need_open && !open(me, id) {
        with_next_mut(me, |s| s.failed = true);
        return;
    }
    let (value, lua, started) = with_next_mut(me, |s| {
        let value = next_value::to_value(view, &s.results, &mut class_name);
        s.results.clear();
        let started = s.started;
        if !started {
            s.started = true;
        }
        (value, s.lua.take(), started)
    });
    let Some(mut lua) = lua else { return };
    let mut orders = Value::Nil;
    let mut found = false;
    if !started {
        if !lua.entry(c"init", true, &value, 0, &mut orders, &mut found) {
            let (st, e) = last_error(&lua);
            with_next_mut(me, |s| error(me, Some(s), "init", st, &e));
        } else {
            trace_step(id, "init", &value, &orders);
            with_next_mut(me, |s| run_orders(me, s, &orders, "init"));
        }
    }
    let ok = lua.entry(c"step", false, &value, 0, &mut orders, &mut found);
    if !ok {
        let (st, e) = last_error(&lua);
        with_next_mut(me, |s| {
            s.lua = Some(lua);
            error(me, Some(s), "step", st, &e);
        });
        return;
    }
    let has_shadow = with_next_mut(me, |s| {
        s.lua = Some(lua);
        s.shadow.is_some()
    });
    trace_step(id, "step", &value, &orders);
    if has_shadow {
        shadow_step(me, &value, &orders);
    }
    with_next_mut(me, |s| run_orders(me, s, &orders, "step"));
}

/// The per-unit interface was used (`EECPUnitsUsed`)
fn units_used(me: CpHandle) -> bool {
    crate::ai::units_bind::units_used(me)
}

/// TEST ONLY: the shadow's step on the live step's view: the orders and the memory after it must equal the live ones
fn shadow_step(me: CpHandle, view: &Value, orders: &Value) {
    let Some(mut shadow) = with_next_mut(me, |s| s.shadow.take()) else { return };
    if units_used(me) {
        trace(me, None, "next.savecheck", "step skipped=units_api");
        return;
    }
    let mut theirs = Value::Nil;
    let mut found = false;
    let (mut live, mut restored) = (Vec::new(), Vec::new());
    let ok = shadow.entry(c"step", false, view, 0, &mut theirs, &mut found)
        && shadow.save_memory(&mut restored)
        && with_next_mut(me, |s| s.lua.as_mut().is_some_and(|l| l.save_memory(&mut live)));
    let same = |b: bool| if b { "same" } else { "DIFFERENT" };
    trace(
        me,
        None,
        "next.savecheck",
        &format!(
            "step orders={} memory={} hash={:08x}/{:08x}",
            same(ok && lua_value::equal(&theirs, orders)),
            same(ok && live == restored),
            fnv32(&live),
            fnv32(&restored)
        ),
    );
}

// ---------------------------------------------------------------------------------------------------------------
// The tick (EECPNextUpdate after the computer player's bookkeeping)

/// `EECPNextUpdate`'s body after the classic tick's bookkeeping (EEComputerPlayer's, in EECPNext.cpp): the epoch,
/// the reflexes' danger zones, the army's scan, one strategy step on a fresh view, the stats line.
pub(crate) fn ee_ai_next_update(me: CpHandle, time: u32) {
    let Some((saved, id, view)) = world_read(|t| {
        let g = G::new(t, me)?;
        let id = g.id();
        with_next_mut(me, |s| s.note_epoch(g.tree().map_or(0, |t| t.current_epoch() as i32), time));
        let can_gather = crate::ai::ai_world(|w| {
            w.player_id_of_addr(me.0 as usize)
                .and_then(|pid| w.computer_player(pid))
                .is_some_and(|cp| cp.fields.mCanGather)
        });
        if can_gather {
            reflex::flee_raids(me);
        }
        let saved = scope("next");
        let view = with_next_mut(me, |s| {
            // the army's step: the scouting memory, the losses' incidents (under "next")
            let now = now() as i32;
            scan(&g, s, now);
            trace_incidents(me, id, now);
            // one strategy step on a fresh view
            build_view(&g, s)
        });
        Some((saved, id, view))
    }) else {
        return;
    };
    if trace_on() {
        for e in &view.events {
            trace_line(
                me,
                None,
                "next.event",
                format!(
                    "kind={} cls={} n={}",
                    names::event_name(e.kind as i64, c"?").to_string_lossy(),
                    e.unit_type,
                    e.count
                )
                .as_bytes(),
            );
        }
    }
    with_next_mut(me, |s| {
        s.events.clear();
        s.ring_step();
    });
    if time % 30000 < 1000 && trace_on() {
        let v = &view;
        let r = |a: &[i32; 5]| format!("{}/{}/{}/{}/{}", a[0], a[1], a[2], a[3], a[4]);
        trace_line(
            me,
            None,
            "next.view",
            format!(
                "epoch={} sol={} adv={} cit={} idle={} boats={} army={}/{} threat={} sites={} claim={} gat={} want={} \
                 inc={} res={}",
                v.epoch,
                v.sol_missing,
                v.advancing,
                v.citizens,
                v.idle,
                v.boats,
                v.army_count,
                v.army_strength,
                v.threat_strength,
                v.sites.len(),
                v.claim_range,
                r(&v.gatherers),
                r(&v.wanted),
                r(&v.income),
                r(&v.reserve)
            )
            .as_bytes(),
        );
    }
    if trace_on() && time % 60000 < 1000 {
        // the claimed sites: index:resource:units:room:workers:distance:drop:tower:danger
        let mut sites = String::new();
        let mut count = 0;
        for site in &view.sites {
            if sites.len() >= 160 {
                break;
            }
            if site.claimed == 0 || site.units == 0 {
                continue;
            }
            sites.push_str(&format!(
                " {}:{}:{}:{}:{}:{}:{}:{}:{}",
                site.index,
                site.resource,
                site.units,
                site.room,
                site.workers,
                site.distance,
                site.has_drop,
                site.has_tower,
                site.danger
            ));
            count += 1;
        }
        truncate(&mut sites, 199);
        trace_line(me, None, "next.sites", format!("claimed={count}{sites}").as_bytes());
    }
    strategy_step(me, id, &view);
    trace::stats(me, time);
    scope_end(saved);
}

// ---------------------------------------------------------------------------------------------------------------
// The save (EEPPlayerHelper, from version 0.252; the block's format is next_save.rs's)

fn save_check_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("EE_AI_SAVE_CHECK").is_ok_and(|v| v.starts_with('1')))
}

/// TEST ONLY (EE_AI_SAVE_CHECK=1): what a load of these bytes would resume with; the shadow the next step runs
fn save_check(me: CpHandle, s: &mut NextState, bytes: &[u8]) {
    if !save_check_on() {
        return;
    }
    let decoded = next_save::decode(bytes, next_value::MAX_ORDERS);
    let mut copy = NextState::default();
    let mut again = Vec::new();
    let ok = decoded.is_some();
    if let Some(d) = decoded {
        copy.from_save(d);
        again = next_save::encode(&copy.to_save(&copy.restore_bytes));
    }
    let mut restored = false;
    s.shadow = None;
    if ok && copy.restore {
        let mut shadow = new_host(0, me, false);
        let module = cstr(&copy.script);
        restored = shadow.load(Some(&module), false) && shadow.restore_memory(&copy.restore_bytes);
        if restored {
            s.shadow = Some(shadow);
        } else {
            let (st, e) = last_error(&shadow);
            error(me, Some(s), "savecheck", st, &e);
        }
    }
    trace(
        me,
        None,
        "next.savecheck",
        &format!("state={} restored={}", if ok && again == bytes { "same" } else { "DIFFERENT" }, restored as i32),
    );
}

/// `EECPNextSaveState`: the state's bytes appended to `out` (nothing without a state) -> false when the script's
/// memory could not be saved (logged; the rest of the block is written).
pub fn next_save(me: CpHandle, out: &mut Vec<u8>) -> bool {
    if next_state_of(me).is_null() {
        return true;
    }
    with_next_mut(me, |s| {
        let mut ok = true;
        let memory = if s.restore {
            s.restore_bytes.clone()
        } else {
            let mut m = Vec::new();
            if s.started && !s.failed {
                if let Some(lua) = s.lua.as_mut() {
                    if !lua.save_memory(&mut m) {
                        let (st, e) = last_error(lua);
                        error(me, Some(s), "save", st, &e);
                        m.clear();
                        ok = false;
                    }
                }
            }
            m
        };
        let bytes = next_save::encode(&s.to_save(&memory));
        out.extend_from_slice(&bytes);
        trace(
            me,
            NEXT,
            "next.save",
            &format!("bytes={} memory={} hash={:08x}", bytes.len(), memory.len(), fnv32(&memory)),
        );
        save_check(me, s, &bytes);
        ok
    })
}

/// `EECPNextLoadState`: the state from its bytes (made when missing) -> false when they are not a block.
pub fn next_load(me: CpHandle, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let Some(d) = next_save::decode(bytes, next_value::MAX_ORDERS) else { return false };
    with_next_mut(me, |s| {
        s.lua = None;
        s.from_save(d);
        trace(
            me,
            NEXT,
            "next.load",
            &format!(
                "bytes={} memory={} hash={:08x} script={}",
                bytes.len(),
                s.restore_bytes.len(),
                fnv32(&s.restore_bytes),
                String::from_utf8_lossy(&s.script)
            ),
        );
    });
    true
}

// ---------------------------------------------------------------------------------------------------------------
// The micro step (EECPUnitsMicroTick)

const MICRO_MS: i32 = 250;
const MICRO_BUDGET: i64 = 300000;
const MICRO_NONE: i32 = 0x7fffffff;

/// Every physics tick (EEArtificialIntelligence::Update): the enemy memory once a game second and the scripts'
/// `micro` every 250 game ms.
pub fn ee_ai_next_micro_tick(time: u32) {
    let players = world_read(|t| WorldView::global(t).map_or(0, |w| w.num_players()));
    for p in 1..players.min(64) {
        let cp = next_host::micro_player(p as u8);
        if cp.is_null() {
            continue;
        }
        crate::ai::units_bind::second(cp, time as i32);
        let mut micro = crate::ai::units_bind::micro_next(cp);
        let ready = with_next_mut(cp, |s| s.lua.is_some() && s.started && !s.failed);
        if !ready || micro == MICRO_NONE {
            continue;
        }
        if micro < 0 {
            micro = (time as i32).wrapping_add(MICRO_MS);
        }
        if (time as i32) < micro {
            crate::ai::units_bind::set_micro_next(cp, micro);
            continue;
        }
        while micro <= time as i32 {
            micro += MICRO_MS;
        }
        crate::ai::units_bind::set_micro_next(cp, micro);
        let arg = Value::Map(vec![(OwnedKey::Str(b"time".to_vec()), Value::Int(time as i64))]);
        let mut result = Value::Nil;
        let mut found = false;
        let Some(mut lua) = with_next_mut(cp, |s| s.lua.take()) else { continue };
        let ok = lua.entry(c"micro", true, &arg, MICRO_BUDGET, &mut result, &mut found);
        let err = if ok { None } else { Some(last_error(&lua)) };
        with_next_mut(cp, |s| s.lua = Some(lua));
        if let Some((st, e)) = err {
            let status = status_text(st);
            let msg =
                String::from_utf8_lossy(&e[..e.iter().position(|&c| c == 0).unwrap_or(e.len())]).replace('\n', "|");
            if trace_on() {
                trace_line(cp, NEXT, "next.error", format!("in=micro status={status} msg={msg}").as_bytes());
            }
            if host(EE_AI_NEXT_HOST_SIM_MODE, cp, 0, 0, 0) != 0 {
                let id = player_id(cp);
                next_host::stderr_write(&format!(
                    "SIM next.error p{id} t={} in=micro status={status} msg={msg}\n",
                    now()
                ));
            }
        } else if !found {
            crate::ai::units_bind::set_micro_next(cp, MICRO_NONE);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The gather safety's C ABI (the placement and the bindings' host call these)

/// `EECPNextSiteThreat`: the unit id of the threat at a tile (0: none) and its kind.
pub fn next_site_threat(me: *mut c_void, x: i32, y: i32, now_only: bool) -> (i32, i32) {
    with_state_g(CpHandle::from_ptr(me), |g, s| site_threat(g, s, x, y, now_only)).unwrap_or((0, 0))
}

/// `EECPNextSiteBlocked`: why the gatherer finders pass a resource unit over.
pub fn next_site_blocked(me: *mut c_void, unit: u64) -> (i32, i32) {
    with_state_g(CpHandle::from_ptr(me), |g, s| g.unit(unit).map_or((0, 0), |u| site_blocked(g, s, &u)))
        .unwrap_or((0, 0))
}

/// `EECPNextBuildUnsafe`.
pub fn next_build_unsafe(me: *mut c_void, x: i32, y: i32) -> i32 {
    with_state_g(CpHandle::from_ptr(me), |g, s| build_unsafe(g, s, x, y)).unwrap_or(0)
}

/// `EECPNextAssigned`.
pub fn next_assigned(me: *mut c_void, unit: u64) -> i32 {
    with_g(CpHandle::from_ptr(me), |g| assigned(g, unit)).unwrap_or(0)
}

/// `EECPNextHasRoom`.
pub fn next_has_room(me: *mut c_void, unit: u64) -> bool {
    with_g(CpHandle::from_ptr(me), |g| g.unit(unit).is_some_and(|u| has_room(g, &u))).unwrap_or(false)
}

// the reflexes (EECPReflexes.cpp before)
#[path = "next_reflex.rs"]
pub mod reflex;

// the stats lines, the losses' counters, the profile, the sim hash, the out-of-synch checksum and its dump
// (EECPTrace.cpp before)
#[path = "next_trace.rs"]
pub mod trace;

// the computer players' schedule: collected after a game is set up, one Update per interval (EEArtificialIntelligence.cpp
// before)
#[path = "next_schedule.rs"]
pub mod schedule;
