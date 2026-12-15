//! The next engine in the game (EECPNext.cpp, EECPNextLua.cpp, EECPNextView.cpp, EECPNextArmy.cpp before; lane A,
//! round 3): the tick after the computer player's own bookkeeping, the army's scan and its scouting memory, the
//! view, the gather safety's tests, the strategy step on the script's Lua state, the orders, the save of the state
//! block, the micro step and the citizens' losses trace.
//!
#![cfg(not(test))]
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![allow(clippy::too_many_arguments)]

use super::next_scan::Scan;
use super::units_bind::{BindingWorld, Game};
use crate::cp::Selection;
use std::collections::BTreeMap;
use std::ffi::{c_void, CStr, CString};

use crate::ai::personality::trace_on;
use crate::ai::CpHandle;
use crate::ai::Session;
use std::sync::Arc;

use crate::ai::lua_host::{self, Config, LuaHost};
use crate::ai::lua_value::{self, OwnedKey, Value};
use crate::ai::names;
use crate::ai::next_save;
use crate::ai::next_state::*;
use crate::ai::next_value::{self, ClassCost, Enemy, Site, Soldiers, Threat, View, ViewEvent};
use crate::world::{ClassView, PlayerView, TechTreeView, UnitView, WorldRead, WorldView};
use ee_base::math::um;

/// Script inputs supplied by the game at the start of a physics tick.
/// Saved games persist the AI id and script, and resolve capabilities again on open.
#[derive(Clone, Copy)]
pub struct ScriptInputs<'a> {
    pub(crate) owner: &'static dyn crate::world::game_hooks::GameWorld,
    pub game_seed: Option<u32>,
    pub catalog: &'a [crate::ai::manifest::Entry],
    open: lua_host::OpenFn,
    world: &'a WorldRead,
}

impl<'a> ScriptInputs<'a> {
    /// Gameplay interpreters retain the cell and a publication identity.
    /// Neither a temporary read token nor a borrowed record may escape.
    pub fn new<E: crate::ai::units_command::CommandExecutor + Copy + Default>(
        owner: &'static dyn crate::world::game_hooks::GameWorld,
        token: &'a WorldRead,
        game_seed: Option<u32>,
        catalog: &'a [crate::ai::manifest::Entry],
    ) -> Self {
        Self { owner, game_seed, catalog, open: crate::ai::units_bind::ee_ai_units_open::<E>, world: token }
    }
}

/// `EECPNextGetState`: computer player `me`'s next state, made when missing.
pub fn next_state_get(me: *mut c_void) -> *mut c_void {
    LiveNext::ensure(CpHandle::from_ptr(me)).0.cast()
}

/// A state already resolved for the immediate next operation. No call into
/// Lua or game code may intervene between resolution and use.
struct LiveNext(crate::cp::objects::CpNextStateHandle);

impl LiveNext {
    fn ensure(me: CpHandle) -> Self {
        crate::cp::objects::with_objects(me.0, Self::ensure_in)
    }

    fn ensure_in(objects: &mut crate::cp::objects::EeCpObjects) -> Self {
        if objects.mNextState.is_null() {
            objects.mNextState = crate::cp::objects::CpNextStateHandle::from_ptr(ee_ai_next_state_new().cast());
        }
        Self(objects.mNextState)
    }

    fn existing(objects: &crate::cp::objects::EeCpObjects) -> Option<Self> {
        (!objects.mNextState.is_null()).then_some(Self(objects.mNextState))
    }

    fn active_in(player: &crate::world::Player) -> Option<Self> {
        let objects = &player.computer().expect("computer player").objects;
        (objects.mEngine == ENGINE_NEXT).then(|| Self::existing(objects)).flatten()
    }

    fn active_for(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle) -> Option<Self> {
        if me.is_null() {
            return None;
        }
        owner
            .inspect(|world| crate::cp::Owner::Player(me.0).select_in(world).map(Self::active_in))
            .expect("registered computer player")
    }

    fn apply<R>(self, f: impl FnOnce(&mut NextState) -> R) -> R {
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        f(unsafe { crate::world::unit_arrays::mut_at(self.0.cast::<NextState>() as usize) })
    }
}

pub fn engine_ai_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle) -> Vec<u8> {
    LiveNext::active_for(owner, me).map(|state| state.apply(|s| s.ai.clone())).unwrap_or_default()
}

/// `EECPEngineAI`: computer player `me`'s AI id (empty: not the next engine, or no state).
pub fn engine_ai(me: *mut c_void) -> Vec<u8> {
    engine_ai_in(&crate::astar::world_view::RegisteredWorld, CpHandle::from_ptr(me))
}

/// The persisted id selects capabilities even when a script override is active.
pub(super) fn capabilities_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle) -> Option<Capabilities> {
    LiveNext::active_for(owner, me)?.apply(|s| s.capabilities)
}

pub(super) fn capabilities(me: CpHandle) -> Option<Capabilities> {
    capabilities_in(&crate::astar::world_view::RegisteredWorld, me)
}

pub fn engine_name_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle) -> Vec<u8> {
    let ai = engine_ai_in(owner, me);
    if ai.is_empty() {
        b"none".to_vec()
    } else {
        ai
    }
}

/// `EECPEngineName`: what computer player `me` plays (its AI's id; "none" for a seat without one).
pub fn engine_name(me: *mut c_void) -> Vec<u8> {
    engine_name_in(&crate::astar::world_view::RegisteredWorld, CpHandle::from_ptr(me))
}

use crate::ai::units_state::{Retirement, ENGINE_NEXT};

/// Computer player `me`'s next state (`mNextState`, null: none), read in place.
fn next_state_of_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle) -> Option<LiveNext> {
    owner
        .inspect(|world| {
            crate::cp::Owner::Player(me.0)
                .select_in(world)
                .map(|player| LiveNext::existing(&player.computer().expect("computer player").objects))
        })
        .expect("registered computer player")
}

#[path = "next_host.rs"]
pub mod next_host;

/// A C string for the host (cut at an interior NUL, as `c_str()` reads it).
fn cstr(b: &[u8]) -> CString {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    CString::new(&b[..end]).unwrap_or_default()
}

/// Emit under the supplied manager or the current manager of this player.
fn trace_line(me: CpHandle, manager: Option<&'static str>, event: &str, text: &[u8]) -> bool {
    super::trace_line::trace_out(me, manager, cstr(event.as_bytes()).as_bytes(), cstr(text).as_bytes())
}

/// The binding trace's output (`ESDebugOut("%s", text)`).
pub(crate) fn debug_out(text: &CStr) {
    ee_base::error::debug_out(text.to_bytes());
}

fn trace(me: CpHandle, manager: Option<&'static str>, event: &str, text: &str) {
    trace_line(me, manager, event, text.as_bytes());
}

const NEXT: Option<&'static str> = Some("next");

use super::trace_line::scope;

fn with_next_mut<R>(me: CpHandle, f: impl FnOnce(&mut NextState) -> R) -> R {
    LiveNext::ensure(me).apply(f)
}

fn with_state_g<R>(me: CpHandle, f: impl FnOnce(&G<'_>, &NextState) -> R) -> Option<R> {
    me.read_world(|t| with_next_mut(me, |s| G::new(t, me).map(|g| f(&g, s))))
}

fn player_id(me: CpHandle) -> u32 {
    crate::world::RecordRead::scope(|t| crate::units::rec::player_view(t, me.0).map_or(0, |p| p.id()))
}

fn class_name(session: &crate::ai::Session, t: i32) -> Vec<u8> {
    crate::ai::names_db::class_name(session, i64::from(t))
}

fn experiment(session: &Session, me: CpHandle, name: &CStr) -> bool {
    session.switches().experiment(player_id(me) as u64, name.to_str().unwrap_or(""))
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

/// `EEUnitClass::IsBuilding`
fn is_building(c: &ClassView<'_>) -> bool {
    crate::units::cls_dispatch::is_building(c.category() as usize)
}

/// `EEUnitClass::IsLandBuilding`
fn is_land_building(c: &ClassView<'_>) -> bool {
    crate::units::cls_dispatch::is_land_building(c.category() as usize)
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
    u.complex_unit_handle() != 0 && hp(u) > 0 && soldier_class(u, &c)
}

/// Called after resolving the complex unit and checking its hit points.
fn soldier_class(u: &UnitView<'_>, c: &ClassView<'_>) -> bool {
    armed(u) && !is_building(c) && matches!(c.category(), CAT_LAND | CAT_HERO)
}

/// Visit living complex units in list order. The visitor must only read the
/// supplied world and local data. Walks that invoke the host run separately.
fn visit_living(
    token: &WorldRead,
    player: &PlayerView<'_>,
    mut visit: impl FnMut(&crate::World, UnitView<'_>, UnitView<'_>),
) {
    Scan::new(token, player).next_matching(|world, u| {
        if hp(&u) > 0 {
            if let Some(c) = u.complex_unit_in(world) {
                visit(world, u, c);
            }
        }
        None::<()>
    });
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

// Strategy updates also own a session reference. Lua calls use the same
// validated player and world views without carrying an Arc across Lua.
struct G<'t> {
    session: Arc<Session>,
    game: Game<'t>,
}

impl<'t> std::ops::Deref for G<'t> {
    type Target = Game<'t>;

    fn deref(&self) -> &Self::Target {
        &self.game
    }
}

impl<'t> Game<'t> {
    /// The caller already holds this player's read context. Sample caps and
    /// the current trace manager again for every line, as callbacks can run.
    pub(super) fn trace_line(&self, manager: Option<&str>, event: &str, text: &[u8]) {
        super::trace_line::TraceSample::from_player(self.world.game_time() as u32, Some(self.me)).write(
            manager,
            cstr(event.as_bytes()).as_bytes(),
            cstr(text).as_bytes(),
        );
    }

    fn by_id(&self, id: i32) -> Option<UnitView<'t>> {
        UnitView::of(self.t, crate::world::unit::UnitKey::PlayerBucket(id as u32))
    }
    fn mining_limit(&self) -> i32 {
        let m: i32 = self.me.player().fields.mMiningLimit;
        if m > 0 {
            m
        } else {
            1
        }
    }
}

impl<'t> G<'t> {
    fn new(t: &'t WorldRead, me_ptr: CpHandle) -> Option<Self> {
        let game = BindingWorld::new(t, me_ptr).game()?;
        Some(Self { session: game.me.player().ai_session().clone(), game })
    }

    fn id(&self) -> u32 {
        self.me.id() as u32
    }
    fn is_me(&self, p: &PlayerView<'_>) -> bool {
        p.handle() == self.me.handle()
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

/// A new state (`new EECPNextState`).
pub fn ee_ai_next_state_new() -> *mut c_void {
    Box::into_raw(Box::new(NextState::default())).cast()
}

/// Closing Lua can call the game, so detach the interpreter before dropping it.
pub(crate) fn retire_scripts_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, reason: Retirement) {
    use crate::units::player_native::PlayerMutation;
    let retire = crate::ai::units_state::RetirePlayer { player: me, reason };
    let (s, released) = owner.update(|world| crate::ai::units_state::DetachInterpreter(&retire).apply_in(world));
    if !s.is_null() {
        // SAFETY: the VM was allocated by ee_ai_next_state_new and its handle detached above.
        unsafe { drop(Box::from_raw(s.cast::<NextState>())) };
        drop(owner.update(|world| retire.apply_in(world)));
    }
    drop(released);
}

pub(crate) fn retire_scripts(me: CpHandle, reason: Retirement) {
    retire_scripts_in(&crate::astar::world_view::RegisteredWorld, me, reason);
}

/// Sets the computer player's AI id (making its next state when missing).
pub fn next_state_set_ai(me: CpHandle, ai: &[u8]) {
    with_next_mut(me, |s| {
        if s.ai != ai {
            s.capabilities = None;
            s.ai = ai.to_vec();
        }
    });
}

/// `EECPNextIncome`: a resource index 0..4 got `amount`.
pub(crate) fn next_income_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, index: i32, amount: i32) {
    if let Some(state) = next_state_of_in(owner, me) {
        state.apply(|s| s.income(index, amount));
    }
}

/// `EECPNextEventAdd`.
pub(crate) fn next_event_add_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, event: ViewEvent) {
    if let Some(state) = next_state_of_in(owner, me) {
        state.apply(|s| s.event_add(event.kind, event.unit_type, event.count));
    }
}

pub(crate) fn next_event_add(me: CpHandle, ev_kind: i32, unit_type: i32, count: i32) {
    next_event_add_in(&crate::astar::world_view::RegisteredWorld, me, ViewEvent { kind: ev_kind, unit_type, count });
}

// ---------------------------------------------------------------------------------------------------------------
// The gather safety (EECPNextView.cpp's)

fn tower_look<'a>(g: &'a Game<'_>) -> impl FnMut(i32) -> (i32, Option<i32>) + 'a {
    move |id| {
        let u = g.by_id(id);
        let range = shoot_range(u.as_ref());
        let half = u.as_ref().map(|u| u.class().map_or(0, |c| tile_size(&c) / 2));
        (range, half)
    }
}

/// `EECPNextSiteThreat`
fn site_threat(g: &Game<'_>, s: &NextState, x: i32, y: i32, now_only: bool) -> (i32, i32) {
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
pub(super) fn assigned(g: &Game<'_>, resource: u64) -> i32 {
    let mut n = 0;
    visit_living(g.t, &g.me, |world, u, c| {
        if u.class_in(world).map(|k| k.category()) != Some(CAT_LAND_CITIZEN) {
            return;
        }
        if c.active_goal_in(world).is_some_and(|(kind, _)| kind == GOAL_GATHER)
            && crate::units::gather::resource_of_in(world, c.active_goal_handle()) == resource
            && world.units().get_by_handle(resource).is_some()
        {
            n += 1;
        }
    });
    n
}

/// `EECPNextHasRoom`
pub(super) fn has_room(g: &Game<'_>, resource: &UnitView<'_>) -> bool {
    let limit = g.mining_limit();
    let (users, kind) = crate::units::gather_world::workers_and_type(resource.handle());
    if users >= limit || assigned(g, resource.handle()) >= limit {
        return false;
    }
    if kind != Some(TYPE_FORAGE_BUSH) {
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
    visit_living(g.t, &g.me, |world, u, complex| {
        let Some(c) = u.class_in(world) else { return };
        let t = c.unit_type();
        if t != TYPE_TOWN_CENTER && t != TYPE_CAPITOL && t != TYPE_SETTLEMENT && !(food && t == TYPE_GRANARY) {
            return;
        }
        if !complex.is_built() || u.tile_in(world).is_none() {
            return;
        }
        let half = tile_size(&c) / 2;
        let (x, y) = xy(&u);
        out.extend_from_slice(&[x.wrapping_add(half), y.wrapping_add(half), half]);
    });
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
    let now = g.world.game_time() as u32;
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
    Scan::on_tile(g.t, tile).next_matching(|world, u| {
        (class_resource(&u.class_in(world)?) == RESOURCE_WOOD && (!with_wood || u.resource_amount() > 0)).then_some(u)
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
        let mut cursor = Scan::new(g.t, &o);
        while let Some((u, k)) = cursor.next_matching(|world, u| {
            let c = u.complex_unit_in(world)?;
            if hp(&u) <= 0
                || !g.seen(&u.tile_in(world)?)
                || u.stats().is_none()
                || world.units().handle_of_opt(c.complex_fields().mContainer) != 0
            {
                return None;
            }
            Some((u, u.class_in(world)?))
        }) {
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
            } else if soldier_class(&u, &k) {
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
                    crate::astar::world_view::cm().map_or(0, |cm| cm.unit_region_id(u.handle(), 2))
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
    let key = g.me.player().computer().and_then(|cp| cp.objects.mUnitsState);
    v.free_soldiers = 0;
    v.free_strength = 0;
    visit_living(g.t, &g.me, |world, u, _| {
        if !u.class_in(world).is_some_and(|k| soldier_class(&u, &k)) {
            return;
        }
        let held =
            key.and_then(|key| world.ai_units_states().get(key)).is_some_and(|s| s.held.contains(&(u.id() as i32)));
        if !held {
            v.free_soldiers += 1;
            v.free_strength = v.free_strength.wrapping_add(strength(&u));
        }
    });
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

// ---------------------------------------------------------------------------------------------------------------
// The view (EECPNextBuildView)

struct Place {
    x: i32,
    y: i32,
    reach: i32,
    strength: i32,
}

fn build_view(owner: &dyn crate::world::game_hooks::GameWorld, g: &G<'_>, s: &mut NextState) -> View {
    let me = g.me_ptr;
    let tree = g.tree();
    let now = g.world.game_time() as u32;
    s.update_threats(now as i32);
    update_home(g, s);
    let mut v = View::default();
    let (current, epochs) = owner
        .inspect(|world| {
            crate::cp::Owner::Player(me.0).select_in(world).map(|player| {
                let store = world.tech();
                let current =
                    player.objects.mTechnologies.and_then(|id| store.tree(id)).map_or(0, |t| t.mCurrentEpoch as i32);
                (current, store.epoch_count())
            })
        })
        .expect("registered computer player");
    let epoch_end = g.world.game_options().get().mEpochEnd;
    v.player = g.id() as i32;
    v.time = now as i32;
    v.epoch = current;
    v.epoch_start = s.epoch_start as i32;
    v.last_epoch = if epoch_end < epochs - 1 { epoch_end } else { epochs - 1 };
    v.advancing = (i64::from(crate::cp::player_game::pending_epoch_in(owner, me.0)) != TECH_NONE) as i32;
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
    let mut cursor = Scan::new(g.t, &g.me);
    while let Some((u, c, k)) = cursor.next_matching(|world, u| {
        if hp(&u) <= 0 {
            return None;
        }
        let c = u.complex_unit_in(world)?;
        let k = u.class_in(world)?;
        // Resolve the queue against the same store as the building. Epoch
        // advances occupy a queue slot but never count toward unit totals.
        if let Some(tree) = tree.filter(|_| is_building(&k) && c.is_built()) {
            let store = world.tech();
            for entry in &c.complex_fields().mBuildQueue {
                let id = entry.mTechnology;
                if crate::tech::tree::is_epoch_id(id, epochs) {
                    continue;
                }
                let data = store.tree_get(tree.tree_id(), id).and_then(|node| store.node_data(node));
                if let Some(data) = data.filter(|data| data.fields.mMakesUnit) {
                    *in_production.entry(data.fields.mUnitClass).or_default() += 1;
                }
            }
        }
        Some((u, c, k))
    }) {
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
        } else if soldier_class(&u, &k) {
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
        visit_living(g.t, &o, |world, u, _| {
            if !u.tile_in(world).is_some_and(|tile| g.seen(&tile)) {
                return;
            }
            any = true;
            let class = u.class_in(world);
            let t = class.map_or(u64::MAX, |c| c.unit_type());
            let (x, y) = xy(&u);
            if t == TYPE_TOWN_CENTER || t == TYPE_CAPITOL {
                s.seen_town_x[p as usize] = x;
                s.seen_town_y[p as usize] = y;
            }
            if !class.is_some_and(|k| soldier_class(&u, &k)) {
                return;
            }
            let st = strength(&u);
            seen += 1;
            seen_strength = seen_strength.wrapping_add(st);
            enemy_soldiers.push(Place { x, y, reach: 0, strength: st });
            if town.is_none() {
                return;
            }
            let dd = d2(x, y, town_x, town_y);
            if dd > (range as i64) * (range as i64) {
                return;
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
        });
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
        use crate::ai::units_bind::tech_ops::Price;
        // Prepare the next two epochs and discover candidate producers
        // together. Keep the availability walks and captures outside this read.
        let (first, second, missing, candidates) = owner
            .inspect(|world| {
                crate::cp::Owner::Player(me.0).select_in(world).map(|player| {
                    let store = world.tech();
                    let tree = store.tree_fields(tr.tree_id());
                    let next = current + 1;
                    let count = tree.epochs().len() as i64;
                    let (first, second) = if next < epochs && i64::from(next) < count && current < epoch_end {
                        let second = if next + 1 < epochs && i64::from(next + 1) < count && next < epoch_end {
                            tree.epoch(i64::from(next) + 1)
                        } else {
                            None
                        };
                        (tree.epoch(i64::from(next)), second)
                    } else {
                        (None, None)
                    };
                    let price = |id| {
                        let tech = store.node_data(id).map_or(-1, |d| d.fields.mID as i32);
                        let node = store.tree_get(tr.tree_id(), tech)?;
                        Some(Price::prepare(world, player, node, TYPE_TOWN_CENTER as i32))
                    };
                    let missing = first.map(|id| {
                        let f = store.fields(id);
                        ((i64::from(f.mRequiredSOL) - i64::from(f.mCurrentSOL)) as i32).max(0)
                    });
                    let first = first.and_then(price);
                    let second = second.and_then(price);
                    let mut candidates = Vec::new();
                    for (id, class) in world.classes() {
                        let c = id.index() as i32;
                        let class = ClassView::from_class(class);
                        let Some(node) = store.tree_get(tr.tree_id(), class.technology() as i32) else { continue };
                        let Some(data) = store.node_data(node) else {
                            continue;
                        };
                        if !data.fields.mMakesUnit || data.fields.mUnitClass != c {
                            continue;
                        }
                        let cf = &class.unit_class().fields;
                        let producers = data.unit_classes();
                        let cost = ClassCost {
                            unit_type: c,
                            building: is_building(&class) as i32,
                            military: crate::ai::military::military_class(
                                class.category(),
                                class.unit_type(),
                                cf.mMaxVelocity,
                                cf.mIsProjectile,
                            ) as i32,
                            producer: producers.first().map_or(-1, |&p| p as i32),
                            producers: producers.iter().filter_map(|&p| built.get(&(p as i32))).sum(),
                            in_production: in_production.get(&c).copied().unwrap_or(0),
                            counts_toward_epoch: data.fields.mCountsTowardEpoch as i32,
                            ..Default::default()
                        };
                        candidates.push((node, cost));
                    }
                    (first, second, missing, candidates)
                })
            })
            .expect("registered computer player");
        if let Some(p) = first {
            v.next_epoch_cost = p.paid();
        }
        if let Some(n) = missing {
            v.sol_missing = n;
        }
        if let Some(p) = second {
            v.epoch2_cost = p.paid();
        }
        for (id, mut cost) in candidates {
            // Check each producer after the previous price callbacks. Capture
            // the next price from the same owner, then release it before paying.
            let price = owner
                .inspect(|world| {
                    crate::cp::Owner::Player(me.0).select_in(world).map(|player| {
                        let store = world.tech();
                        (store.is_available(id) && !store.is_obsolete(id))
                            .then(|| Price::prepare(world, player, id, cost.unit_type))
                    })
                })
                .expect("registered computer player");
            let Some(price) = price else { continue };
            cost.cost = price.paid();
            v.costs.push(cost);
        }
    }

    // §8.35: the game near the town, the hunters, and the forest edge the wood gatherers go to
    v.wood_x = -1;
    v.wood_y = -1;
    if town.is_some() {
        let reach = next_value::CLAIM_RANGE.max(HUNT_RANGE);
        if let Some(gaia) = g.world.player(0) {
            let mut cursor = Scan::new(g.t, &gaia);
            while v.hunt < HUNT_MAX {
                let Some(a) = cursor.next_matching(|world, a| {
                    if a.class_in(world)?.family() != FAMILY_ANIMAL
                        || a.resource_type() as i32 != RESOURCE_FOOD
                        || a.resource_amount() <= 0
                        || hp(&a) <= 0
                        || attack(&a).unwrap_or(0.0) != 0.0
                        || !g.visible(&a.tile_in(world)?)
                    {
                        return None;
                    }
                    let (x, y) = xy(&a);
                    (d2(x, y, town_x, town_y) <= (reach as i64) * (reach as i64)).then_some(a)
                }) else {
                    break;
                };
                if site_blocked(g, s, &a).0 <= BLOCKED_UNEXPLORED {
                    v.hunt += 1;
                }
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
    if trace_on(&g.session) && now % 60000 < 1000 && experiment(&g.session, me, c"sitetrace") {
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
                String::from_utf8_lossy(&class_name(&g.session, k.unit_type() as i32)),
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

#[derive(Clone, Copy, Debug, Default)]
struct LossHit {
    first: i32,
    last: i32,
    what: i32,
    incident: i32,
}

#[derive(Clone, Copy, Debug, Default)]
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

#[derive(Debug, Default)]
struct Losses {
    hits: BTreeMap<i32, LossHit>,
    incidents: Vec<Incident>,
    next_id: i32,
    time: i32,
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
        visit_living(g.t, &o, |world, u, c| {
            if u.stats().is_none()
                || world.units().handle_of_opt(c.complex_fields().mContainer) != 0
                || xy(&u).0 == NO_TILE
            {
                return;
            }
            let (ux, uy) = xy(&u);
            let dd = d2(ux, uy, x, y);
            let Some(k) = u.class_in(world) else { return };
            if is_own {
                if is_building(&k) && c.is_built() {
                    let distance = isqrt(dd);
                    if is_tower(&k) && armed(&u) && (tower < 0 || distance < tower) {
                        tower = distance;
                    }
                    if is_drop_site(&k) && (drop < 0 || distance < drop) {
                        drop = distance;
                    }
                } else if soldier_class(&u, &k) && dd <= r2 {
                    own += 1;
                }
                return;
            }
            if p == 0 {
                if armed(&u) && k.family() == FAMILY_ANIMAL && dd <= 16 {
                    animals += 1;
                }
                return;
            }
            if dd > r2 {
                return;
            }
            if soldier_class(&u, &k)
                || (is_building(&k) && is_tower(&k) && armed(&u))
                || (domains(&k) & MOVEMENT_SEA != 0
                    && armed(&u)
                    && !is_building(&k)
                    && k.category() != CAT_NAVAL_CITIZEN)
            {
                foes += 1;
                st = st.wrapping_add(strength(&u));
            }
        });
    }
    (foes, st, animals, own, tower, drop)
}

fn town_distance(me: CpHandle, x: i32, y: i32) -> i32 {
    match town_tile(me) {
        Some((tx, ty)) => isqrt(d2(x, y, tx, ty)),
        None => -1,
    }
}

fn has_state_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle) -> bool {
    next_state_of_in(owner, me).is_some()
}

fn has_state(me: CpHandle) -> bool {
    has_state_in(&crate::astar::world_view::RegisteredWorld, me)
}

/// `EECPNextTraceHit`: a hit on a land citizen (`attacker` the attacker's player id).
pub(crate) fn trace_hit_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, attacker: i32, unit: u64) {
    if !has_state_in(owner, me) {
        return;
    }
    me.read_world(|t| {
        let Some(g) = G::new(t, me) else { return };
        let id = g.id();
        if !trace_on(&g.session) || id >= 64 {
            return;
        }
        let Some(u) = g.unit(unit) else { return };
        let Some(c) = u.complex_unit() else { return };
        if u.class().map(|k| k.category()) != Some(CAT_LAND_CITIZEN) || xy(&u).0 == NO_TILE {
            return;
        }
        let now = g.world.game_time() as i32;
        let (x, y) = xy(&u);
        let unit_id = u.id() as i32;
        // (the reset first, then the scan of the world, as the C++)
        trace::with_losses(&g.session, id as usize, now, |_| ());
        let (foes, st, _, own, tower, _) = around(&g, x, y, 10);
        let what = doing(&g, &c);
        let distance = town_distance(me, x, y);
        trace::with_losses(&g.session, id as usize, now, |l| {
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
pub(crate) fn trace_death_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, unit: u64) {
    if !has_state_in(owner, me) {
        return;
    }
    me.read_world(|t| {
        let Some(g) = G::new(t, me) else { return };
        let id = g.id();
        if !trace_on(&g.session) || id >= 64 {
            return;
        }
        let Some(u) = g.unit(unit) else { return };
        let Some(c) = u.complex_unit() else { return };
        let category = u.class().map_or(u64::MAX, |k| k.category());
        if category != CAT_LAND_CITIZEN && category != CAT_NAVAL_CITIZEN {
            return;
        }
        let boat = category == CAT_NAVAL_CITIZEN;
        let now = g.world.game_time() as i32;
        trace::with_losses(&g.session, id as usize, now, |_| ());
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
        let (what, hit_ms, inc_id, inc_ms) = trace::with_losses(&g.session, id as usize, now, |l| {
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
        let kname =
            if kc >= 0 { String::from_utf8_lossy(&class_name(&g.session, kc)).into_owned() } else { "-".to_string() };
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
fn trace_incidents(session: &Session, me: CpHandle, id: u32, now: i32) {
    if !trace_on(session) || id >= 64 {
        return;
    }
    let lines = trace::with_losses(session, id as usize, now, |l| {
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

/// print(...) from a script: a next.print trace line
fn print(me: CpHandle, text: &CStr) {
    trace_line(me, None, "next.print", &next_value::one_line(text.to_bytes()));
}

fn status_text(status: u32) -> String {
    lua_host::status_name(status).to_string_lossy().replace(' ', "_")
}

/// `EECPNextError`: a failed call: a next.error line in the AI trace and the game log; EE-SIM also writes it to
/// stderr. The seat issues no orders this step; the reflexes go on.
fn error(session: &Session, me: CpHandle, s: Option<&mut NextState>, what: &str, status: u32, message: &[u8]) {
    let status = status_text(status);
    let message = next_value::one_line(message);
    let message =
        String::from_utf8_lossy(&message[..message.iter().position(|&c| c == 0).unwrap_or(message.len())]).into_owned();
    if let Some(s) = s {
        s.errors += 1;
    }
    let sample = super::trace_line::TraceSample::capture(me);
    let (t, id) = (sample.time, sample.id);
    if !sample.write(NEXT, b"next.error", format!("in={what} status={status} msg={message}").as_bytes()) {
        let mut line = format!("EE-AI {t} p{id} next next.error in={what} status={status} msg={message}\n");
        truncate(&mut line, 699);
        let c = cstr(line.as_bytes());
        session.shared.log.line(c.to_bytes());
    }
    if let Some(stream) = session.shared.log.diagnostics() {
        stream.write(&[format!("SIM next.error p{id} t={t} in={what} status={status} msg={message}\n").as_bytes()]);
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

fn engine_log(session: &Session, text: &str) {
    crate::ai::manifest::write_engine_log(&session.shared.log, text.as_bytes(), ee_base::error::debug_out);
}

/// `EECPNextChooseScript`
fn choose_script(session: &Session, id: u32, s: &mut NextState, entries: &[crate::ai::manifest::Entry]) -> Vec<u8> {
    let mut script = session.inputs().script_override(id);
    if script.is_empty() {
        if s.ai.is_empty() {
            s.ai = entries.iter().find(|e| e.classic).map_or_else(|| b"none".to_vec(), |e| e.id.clone());
        }
        let end = s.ai.iter().position(|&c| c == 0).unwrap_or(s.ai.len());
        if let Some(index) = crate::ai::manifest::find_id(entries, &s.ai[..end]) {
            script.clone_from(&entries[index].script);
        }
    }
    script
}

fn new_host(session: &Arc<Session>, seed: u64, me: CpHandle, scripts: Option<ScriptInputs<'_>>) -> LuaHost {
    let play = scripts.is_some();
    let source = session.clone();
    let config = Config {
        session: session.clone(),
        seed,
        memory_limit: 32 << 20,
        budget: 2_000_000,
        read: Some(Box::new(move |path: &str| source.module(path))),
        write: if play { Some(std::rc::Rc::new(move |text| print(me, text))) } else { None },
        check_memory: true,
        world: scripts.map(|s| (s.world.publication(), s.owner)),
        open: scripts.map(|s| s.open),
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
fn open(session: &Arc<Session>, me: CpHandle, id: u32, scripts: ScriptInputs<'_>) -> bool {
    let seed = scripts.game_seed.expect("game seed when opening a computer player script");
    with_next_mut(me, |s| s.bind_manifest(scripts.catalog));
    let mut lua = new_host(session, lua_value::seed(seed, id as u32), me, Some(scripts));
    let (module, name) = with_next_mut(me, |s| (cstr(&s.script), String::from_utf8_lossy(&s.script).into_owned()));
    if !lua.load(Some(&module), false) {
        let (st, e) = last_error(&lua);
        with_next_mut(me, |s| {
            s.lua = Some(lua);
            error(session, me, Some(s), "load", st, &e);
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
                error(session, me, Some(s), "restore", st, &e);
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
pub(crate) fn ee_ai_next_prepare(session: &Arc<Session>, me: CpHandle, scripts: ScriptInputs<'_>) -> bool {
    let saved = scope(session, "next");
    let ok = prepare(session, me, scripts);
    scope(session, saved);
    ok
}

fn prepare(session: &Arc<Session>, me: CpHandle, scripts: ScriptInputs<'_>) -> bool {
    let id = player_id(me);
    let (need_open, ok_early) = with_next_mut(me, |s| {
        if s.script.is_empty() {
            s.script = choose_script(session, id, s, scripts.catalog);
            if s.script.is_empty() {
                engine_log(
                    session,
                    &format!(
                        "p{id}: the AI '{}' is not in Data/ai/ais.json: the seat stands idle",
                        String::from_utf8_lossy(&s.ai)
                    ),
                );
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
    if !open(session, me, id, scripts) {
        with_next_mut(me, |s| {
            engine_log(
                session,
                &format!(
                    "p{id}: the AI '{}' (script {}) did not load: the seat stands idle",
                    String::from_utf8_lossy(&s.ai),
                    String::from_utf8_lossy(&s.script)
                ),
            );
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
fn trace_step(session: &Session, id: u32, what: &str, view: &Value, orders: &Value) {
    if !crate::ai::binding_trace::ee_ai_binding_trace_on(session) {
        return;
    }
    let (v, o) = (value_text(view), value_text(orders));
    crate::ai::binding_trace::trace_step(session, id as i64, what, &v, &o);
}

fn run_orders(session: &Session, me: CpHandle, s: &mut NextState, orders: &Value, what: &str) {
    match next_value::run_orders(orders) {
        Err(m) => error(session, me, Some(s), what, STATUS_BAD_VALUE, m.as_bytes()),
        Ok((lines, results)) => {
            for (event, text) in lines {
                trace(me, None, event, &text);
            }
            s.results.extend(results);
        }
    }
}

/// `EECPNextStrategyStep`
fn strategy_step(session: &Arc<Session>, me: CpHandle, id: u32, view: &View, scripts: ScriptInputs<'_>) {
    let (failed, need_open) = with_next_mut(me, |s| {
        if s.script.is_empty() {
            s.script = choose_script(session, id, s, scripts.catalog);
            if s.script.is_empty() {
                s.failed = true;
                let m = format!("the AI '{}' is not in Data/ai/ais.json", String::from_utf8_lossy(&s.ai));
                error(session, me, Some(s), "load", STATUS_NO_FILE, m.as_bytes());
                return (true, false);
            }
        }
        (s.failed, s.lua.is_none())
    });
    if failed {
        return;
    }
    if need_open && !open(session, me, id, scripts) {
        with_next_mut(me, |s| s.failed = true);
        return;
    }
    let Some((value, mut lua, started)) = with_next_mut(me, |s| {
        let session = s.lua.as_ref()?.session();
        let value = next_value::to_value(view, &s.results, &mut |t| class_name(&session, t));
        s.results.clear();
        let started = s.started;
        if !started {
            s.started = true;
        }
        Some((value, s.lua.take()?, started))
    }) else {
        return;
    };
    let mut orders = Value::Nil;
    let mut found = false;
    if !started {
        if !lua.entry(c"init", true, &value, 0, &mut orders, &mut found) {
            let (st, e) = last_error(&lua);
            with_next_mut(me, |s| error(session, me, Some(s), "init", st, &e));
        } else {
            trace_step(session, id, "init", &value, &orders);
            with_next_mut(me, |s| run_orders(session, me, s, &orders, "init"));
        }
    }
    let ok = lua.entry(c"step", false, &value, 0, &mut orders, &mut found);
    if !ok {
        let (st, e) = last_error(&lua);
        with_next_mut(me, |s| {
            s.lua = Some(lua);
            error(session, me, Some(s), "step", st, &e);
        });
        return;
    }
    let has_shadow = with_next_mut(me, |s| {
        s.lua = Some(lua);
        s.shadow.is_some()
    });
    trace_step(session, id, "step", &value, &orders);
    if has_shadow {
        shadow_step(scripts.owner, me, &value, &orders);
    }
    with_next_mut(me, |s| run_orders(session, me, s, &orders, "step"));
}

/// TEST ONLY: the shadow's step on the live step's view: the orders and the memory after it must equal the live ones
fn shadow_step(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, view: &Value, orders: &Value) {
    // Inspect both states under the same player borrow. Only take the shadow
    // once that borrow ends, since even dropping an interpreter can run Lua.
    let Some((state, used)) = owner.inspect(|world| {
        let player = crate::cp::Owner::Player(me.0).select_in(world)?;
        let objects = &player.computer()?.objects;
        Some((LiveNext::existing(objects)?, objects.units_state(world).is_some_and(|s| s.used)))
    }) else {
        return;
    };
    let Some(mut shadow) = state.apply(|s| s.shadow.take()) else { return };
    if used {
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
pub(crate) fn ee_ai_next_update(session: &Arc<Session>, me: CpHandle, time: u32, scripts: ScriptInputs<'_>) {
    let (saved, id, view) = {
        let Some(g) = G::new(scripts.world, me) else { return };
        let id = g.id();
        with_next_mut(me, |s| s.note_epoch(g.tree().map_or(0, |t| t.current_epoch() as i32), time));
        let can_gather = g.me.player().computer().is_some_and(|cp| cp.fields.mCanGather);
        if can_gather {
            reflex::flee_raids(&g);
        }
        let saved = scope(session, "next");
        let view = with_next_mut(me, |s| {
            // the army's step: the scouting memory, the losses' incidents (under "next")
            let now = g.world.game_time() as i32;
            scan(&g, s, now);
            trace_incidents(session, me, id, now);
            // one strategy step on a fresh view
            build_view(scripts.owner, &g, s)
        });
        (saved, id, view)
    };
    if trace_on(session) {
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
    if time % 30000 < 1000 && trace_on(session) {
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
    if trace_on(session) && time % 60000 < 1000 {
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
    strategy_step(session, me, id, &view, scripts);
    trace::stats(session, me, time);
    scope(session, saved);
}

// ---------------------------------------------------------------------------------------------------------------
// The save (EEPPlayerHelper, from version 0.252; the block's format is next_save.rs's)

/// TEST ONLY (EE_AI_SAVE_CHECK=1): what a load of these bytes would resume with; the shadow the next step runs
fn save_check(session: &Arc<Session>, me: CpHandle, s: &mut NextState, bytes: &[u8]) {
    if !session.inputs().save_check {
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
        let mut shadow = new_host(session, 0, me, None);
        let module = cstr(&copy.script);
        restored = shadow.load(Some(&module), false) && shadow.restore_memory(&copy.restore_bytes);
        if restored {
            s.shadow = Some(shadow);
        } else {
            let (st, e) = last_error(&shadow);
            error(session, me, Some(s), "savecheck", st, &e);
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
pub fn next_save(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, out: &mut Vec<u8>) -> bool {
    let mut snapshot = None;
    owner.read(std::panic::Location::caller(), &mut |world| {
        snapshot = world
            .player_by_handle(me.0)
            .and_then(|p| Some((LiveNext::existing(&p.computer()?.objects)?, p.ai_session().clone())));
    });
    let Some((state, session)) = snapshot else {
        return true;
    };
    state.apply(|s| {
        let mut ok = true;
        let memory = if s.restore {
            s.restore_bytes.clone()
        } else {
            let mut m = Vec::new();
            if s.started && !s.failed {
                if let Some(lua) = s.lua.as_mut() {
                    if !lua.save_memory(&mut m) {
                        let (st, e) = last_error(lua);
                        error(&session, me, Some(s), "save", st, &e);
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
        save_check(&session, me, s, &bytes);
        ok
    })
}

/// `EECPNextLoadState`: the state from its bytes (made when missing) -> false when they are not a block.
pub fn next_load(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let Some(d) = next_save::decode(bytes, next_value::MAX_ORDERS) else { return false };
    let mut state = None;
    owner.write(std::panic::Location::caller(), &mut |world| {
        let player = world.player_by_handle_mut(me.0).expect("registered player");
        state = Some(LiveNext::ensure_in(&mut player.computer_mut().expect("computer player").objects));
    });
    state.expect("loaded Next AI").apply(|s| {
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

use crate::ai::units_state::{MicroDeadline, MICRO_BUDGET, MICRO_NONE};

/// Run only after the scheduler commits the next deadline and releases the World.
fn micro_script(session: &Arc<Session>, time: u32, cp: CpHandle, mut lua: LuaHost) -> Option<MicroDeadline> {
    let arg = Value::Map(vec![(OwnedKey::Str(b"time".to_vec()), Value::Int(time as i64))]);
    let mut result = Value::Nil;
    let mut found = false;
    let ok = lua.entry(c"micro", true, &arg, MICRO_BUDGET, &mut result, &mut found);
    let err = if ok { None } else { Some(last_error(&lua)) };
    with_next_mut(cp, |s| s.lua = Some(lua));
    if let Some((st, e)) = err {
        let status = status_text(st);
        let msg = String::from_utf8_lossy(&e[..e.iter().position(|&c| c == 0).unwrap_or(e.len())]).replace('\n', "|");
        let sim = session.shared.log.diagnostics();
        let trace = trace_on(session);
        if trace || sim.is_some() {
            let sample = super::trace_line::TraceSample::capture(cp);
            let (time, id) = (sample.time, sample.id);
            if trace {
                sample.write(NEXT, b"next.error", format!("in=micro status={status} msg={msg}").as_bytes());
            }
            if let Some(stream) = sim {
                stream
                    .write(&[format!("SIM next.error p{id} t={time} in=micro status={status} msg={msg}\n").as_bytes()]);
            }
        }
    }
    (ok && !found).then_some(MicroDeadline { player: cp, time: MICRO_NONE, due: false })
}

// ---------------------------------------------------------------------------------------------------------------
// The gather safety's C ABI (the placement and the bindings' host call these)

/// `EECPNextSiteThreat`: the unit id of the threat at a tile (0: none) and its kind.
pub fn next_site_threat(me: *mut c_void, x: i32, y: i32, now_only: bool) -> (i32, i32) {
    with_state_g(CpHandle::from_ptr(me), |g, s| site_threat(g, s, x, y, now_only)).unwrap_or((0, 0))
}

/// `EECPNextSiteBlocked`: why the gatherer finders pass a resource unit over.
pub(super) fn next_site_blocked(me: CpHandle, id: i32) -> (i32, i32) {
    if id <= 0 {
        return (BLOCKED_UNEXPLORED, 0);
    }
    me.read_world(|token| {
        let Some(unit) = UnitView::of(token, crate::world::unit::UnitKey::PlayerBucket(id as u32))
            .filter(|u| u.valid() && u.tile_pos().is_some())
        else {
            return (BLOCKED_UNEXPLORED, 0);
        };
        with_next_mut(me, |s| G::new(token, me).map_or((0, 0), |g| site_blocked(&g, s, &unit)))
    })
}

/// `EECPNextBuildUnsafe`.
pub(super) fn next_build_unsafe(me: CpHandle, x: i32, y: i32) -> i32 {
    with_state_g(me, |g, s| build_unsafe(g, s, x, y)).unwrap_or(0)
}

pub(super) fn enemy_near(g: &Game<'_>, map: &crate::world::MapView<'_>, x: i32, y: i32) -> bool {
    // The all-visible branch only reads region values, unit fields and
    // diplomacy. The ordinary threat lookup can enter the game again.
    let visible = g.world_owner().inspect(|world| {
        let player = crate::cp::Owner::Player(g.me_ptr.0).select_in(world)?;
        let sees_all = LiveNext::active_in(player)?.apply(|s| s.capabilities.is_some_and(|c| c.sees_all));
        sees_all.then(|| crate::ai::units_bind::world_ops::enemy_near_all(world, g, map, x, y) > 0)
    });
    visible.unwrap_or_else(|| with_next_mut(g.me_ptr, |s| site_threat(g, s, x, y, false).0 != 0))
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
