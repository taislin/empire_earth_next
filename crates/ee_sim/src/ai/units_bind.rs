//! The per-unit Lua interface in the game (EECPNextUnits.cpp before; docs/AI_LUA_UNITS.md): the state's C ABI, the
//! game's hooks, the enemy memory and the danger layers' rebuild, and the `ai.*` bindings that read the world
//! (queries, the danger layers, the route, the held set). The world is read through `ee_sim::world`'s views; what
//! the views do not hold (the unit lookup, a goal's facts, the continents, the names, the trace) is one C++ host,
//! `ee_ai_units_host` (EECPNextUnits.cpp). Absent from a test binary (`units_state.rs` holds the tested logic).
//!
//! Every binding makes the Lua calls the C++ made, in its order (the same tables, the same sizes, the same fields
//! in the same order: the trace golden, tools/ai_binding_golden.py, holds them). A Lua error (a charge over the
//! budget, an allocation refused) longjmps out of a binding: nothing here owns a destructor across a Lua call but
//! the read token, whose drop only counts in debug builds; scratch lives in the state.
#![cfg(not(test))]
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::{c_int, c_void, CStr, CString};

use crate::ai::lua_api::*;
use crate::ai::units_lua::{self, EeAiUnitsFilter, EeAiUnitsSortEntry, MAX_IDS};
use crate::ai::units_state::*;
use crate::ai::CpHandle;
use crate::world::{ClassView, PlayerView, StatsView, TileView, UnitView, WorldRead, WorldView};
use ee_base::math::um;

// ---------------------------------------------------------------------------------------------------------------
// The host

/// `EECPUnitsGet(player)`: the player's state (made when missing).
pub const EE_AI_UNITS_HOST_STATE: i32 = 1;
/// `gPhysics->mGameTime`.
pub const EE_AI_UNITS_HOST_NOW: i32 = 2;
/// `gWorld.GetUnit(a)` (0: none).
pub const EE_AI_UNITS_HOST_UNIT: i32 = 3;
/// `gMapWidth | gMapHeight << 32` (0 without a map).
pub const EE_AI_UNITS_HOST_MAP_SIZE: i32 = 4;
/// `EECPNextClassByName(a)` (a NUL-terminated name).
pub const EE_AI_UNITS_HOST_CLASS_BY_NAME: i32 = 5;
/// `EECPNextClassName(a)` into `out` (1024 bytes, NUL-terminated) -> its length.
pub const EE_AI_UNITS_HOST_CLASS_NAME: i32 = 6;
/// `player->DetachUnitFromAI(a)`.
pub const EE_AI_UNITS_HOST_DETACH: i32 = 7;
/// `a->mIsDetachedFromAI = false` (when set).
pub const EE_AI_UNITS_HOST_ATTACH: i32 = 8;
/// The complex unit `a`'s `mLastAttacker` (0: none).
pub const EE_AI_UNITS_HOST_LAST_ATTACKER: i32 = 9;
/// The player `a`'s `mUnitClassUpgrades[b]` (0: none or past the vector).
pub const EE_AI_UNITS_HOST_UPGRADE: i32 = 10;
/// `gContinentManager.GetContinent((a, b), c ? kAIPathWaterBody : kAIPathLandMass)`.
pub const EE_AI_UNITS_HOST_CONTINENT: i32 = 11;
/// With the trace on: `EECPTraceOut(player, a, "%s", b)` under the "next" scope.
pub const EE_AI_UNITS_HOST_TRACE: i32 = 12;
/// The facts of the unit `a` (an own or allied complex unit's record, `EeAiUnitsFacts`) into `out`.
pub const EE_AI_UNITS_HOST_FACTS: i32 = 13;
/// `EECPNextAssigned(player, a)`.
pub const EE_AI_UNITS_HOST_ASSIGNED: i32 = 14;
/// `EECPNextHasRoom(player, a)`.
pub const EE_AI_UNITS_HOST_HAS_ROOM: i32 = 15;
/// The player `a`'s `IsHuman()`.
pub const EE_AI_UNITS_HOST_IS_HUMAN: i32 = 16;
// (17..20, the teams: ee_sim app teams_ffi.rs, read directly)
/// The complex unit `a`'s gather goal's resource id, when it has one and it is valid (0: none).
pub const EE_AI_UNITS_HOST_GATHER_TARGET: i32 = 21;

/// What a unit's record needs beyond the views (`EE_AI_UNITS_HOST_FACTS`): its goal's place and target, its home
/// base, the terrain it crosses, its stance.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsFacts {
    /// a goal state (then `tx`, `ty`: `GetGoalLocation`, floored)
    pub has_goal: bool,
    pub tx: i32,
    pub ty: i32,
    /// a gather goal: the resource kind it carries (0..4; -1 none or not a gather goal)
    pub gathers: i32,
    /// a gather goal waiting for room (`IsGatherWaiting() && mCurrentPhysicsAction != 0`)
    pub waiting: bool,
    /// a build goal stalled (`kActionWaitForBuildSiteToClear`, the target unbuilt, `IsBuildSiteTaken`)
    pub stalled: bool,
    /// the goal's target unit id (gathered, built or attacked; valid; 0: none)
    pub target: i32,
    /// `mHomeBase`'s id when valid (0: none)
    pub home_base: i32,
    /// not a building and its class moves (`GetMaxVelocity() > 0`): then the two terrain flags
    pub moves: bool,
    pub crosses_forest: bool,
    pub crosses_cliff: bool,
    /// the behaviour's index in `EEUnitBehavior::sTable` (-1: none)
    pub stance: i32,
    /// `mGarrisonCount`
    pub garrisoned: i32,
}

impl EeAiUnitsFacts {
    /// `EE_AI_UNITS_HOST_FACTS`'s record before it is filled: no goal, no gathers (-1), no stance (-1).
    pub fn reset(&mut self) {
        *self = EeAiUnitsFacts { gathers: -1, stance: -1, ..Default::default() };
    }
}

/// The host: the world's and the continent manager's reads in Rust ([`world_ops`]), the rest the C++'s.
fn host_out_abc(op: i32, player: CpHandle, args: [i64; 3], out: *mut c_void) -> i64 {
    use crate::astar::cm::EeAStarCmTable;
    let [a, b, c] = args;
    if let Some(r) = tech_ops::op(op, player, a, b) {
        return r;
    }
    let player_ptr = player.as_ptr();
    if let Some(r) = host_ops::op(op, player, args, out as usize) {
        return r;
    }
    if let Some(r) = world_ops::op(op, player, a, b, c) {
        return r;
    }
    if let Some(r) = case_ops::op(op, player, args, out as usize) {
        return r;
    }
    let t = crate::world::WorldRead::begin();
    let cm = crate::astar::world_view::cm();
    let continents = || cm.map_or(&[][..], |r| &r.tables().tables[EeAStarCmTable::Continents as usize][..]);
    match op {
        EE_AI_UNITS_HOST_NOW => crate::world::WorldView::global(&t).map_or(0, |w| w.game_time()),
        EE_AI_UNITS_HOST_CONTINENT => {
            // `GetContinent(tile, c ? kAIPathWaterBody : kAIPathLandMass)`, its CNTQ record and all
            let Some(r) = cm else { return 0 };
            i64::from(r.region_id(a as i32, b as i32, if c != 0 { 1 } else { 2 }))
        }
        EE_AI_UNITS_HOST_CAN_UNLOAD => {
            let unit = crate::world::game_hooks::world_unit(a as u32);
            if unit == 0 {
                0
            } else {
                i64::from(crate::units::cls_host::can_unload_unit(unit, b as i32, c as i32))
            }
        }
        EE_AI_UNITS_HOST_LAST_ATTACKER => crate::ai::ai_world(|w| {
            let units = w.units();
            crate::ai::unit_id_in(w, a as u64)
                .and_then(|id| units.get(id))
                .map_or(0, |u| units.handle_of_opt(u.complex.mLastAttacker) as i64)
        }),
        EE_AI_UNITS_HOST_IS_TRANSPORT => {
            let category = crate::world::ClassView::of(&t, a as u64).map_or(0, |k| k.category());
            i64::from([0x10, 0x11, 0x12, 0x21, 0x1d].contains(&category))
        }
        more::EE_AI_UNITS_HOST_AREA_AT => {
            let id = cm.map_or(0, |r| r.continent_id_at(a as i32, b as i32));
            if id == 0 {
                0
            } else {
                continents().get(id as usize).copied().unwrap_or(0) as i64
            }
        }
        more::EE_AI_UNITS_HOST_AREA_BY_ID => {
            if a <= 0 || a as usize >= continents().len() {
                0
            } else {
                continents()[a as usize] as i64
            }
        }
        more::EE_AI_UNITS_HOST_FOREST_AT => {
            let Some(r) = cm else { return 0 };
            i64::from(r.area_at(crate::astar::cm_queries::CmArea::Forest, a as i32, b as i32) != 0)
        }
        _ => (crate::host::game().ee_ai_units_host_cpp)(op, player_ptr as usize as u64, [a, b, c], out as usize as u64),
    }
}

pub(super) fn cpp_call(op: i32, me: *mut c_void, a: i64, b: i64, c: i64, out: *mut c_void) -> i64 {
    tech_ops::op(op, CpHandle::from_ptr(me), a, b).unwrap_or_else(|| {
        (crate::host::game().ee_ai_units_host_cpp)(op, me as usize as u64, [a, b, c], out as usize as u64)
    })
}

fn host(op: i32, me: CpHandle, a: i64, b: i64, c: i64) -> i64 {
    host_out_abc(op, me, [a, b, c], std::ptr::null_mut())
}

fn now() -> i32 {
    host(EE_AI_UNITS_HOST_NOW, CpHandle::NULL, 0, 0, 0) as i32
}

fn map_size() -> (i32, i32) {
    let v = host(EE_AI_UNITS_HOST_MAP_SIZE, CpHandle::NULL, 0, 0, 0) as u64;
    ((v & 0xffff_ffff) as i32, (v >> 32) as i32)
}

fn continent(x: i32, y: i32, sea: bool) -> u16 {
    host(EE_AI_UNITS_HOST_CONTINENT, CpHandle::NULL, x as i64, y as i64, sea as i64) as u16
}

fn class_by_name(name: &CStr) -> i32 {
    crate::ai::names_db::class_by_name(name.to_bytes()) as i32
}

fn unit_handle(id: i32) -> u64 {
    host(EE_AI_UNITS_HOST_UNIT, CpHandle::NULL, id as i64, 0, 0) as u64
}

fn trace(me: CpHandle, event: &CStr, text: &str) {
    if !crate::ai::personality::trace_on() {
        return;
    }
    let text = CString::new(text).unwrap_or_default();
    // under the "next" scope (EECPTraceOut's manager)
    let saved = super::trace_line::scope("next");
    super::trace_line::trace_out(me, event.to_bytes(), text.as_bytes());
    super::trace_line::scope_end(saved);
}

/// The player's state id (`EECPUnitsGet`).
fn state_of(me: CpHandle) -> UnitsStateId {
    let raw = host(EE_AI_UNITS_HOST_STATE, me, 0, 0, 0) as u64;
    UnitsStateId::from_raw(raw).expect("live UnitsStateId")
}

/// Borrowed handle to a player's live `UnitsState` inside a Lua binding.
/// Zero-cost, `Copy`, and has no `Drop` impl so it is safe across Lua `longjmp`.
#[derive(Clone, Copy)]
struct StateRef(UnitsStateId);

impl StateRef {
    fn of(me: CpHandle) -> Self {
        Self(state_of(me))
    }

    fn with<R>(&self, f: impl FnOnce(&UnitsState) -> R) -> R {
        crate::world::game_hooks::with_world(|w| {
            let st = w.ai_units_states().get(self.0).expect("live UnitsState");
            f(st)
        })
    }

    fn with_mut<R>(&self, f: impl FnOnce(&mut UnitsState) -> R) -> R {
        crate::world::game_hooks::with_world_mut(|w| {
            let st = w.ai_units_states_mut().get_mut(self.0).expect("live UnitsState");
            f(st)
        })
    }

    /// Runs `f` with temporary ownership of the `UnitsState` outside any `World` borrow.
    /// Must NOT be called across a Lua call that may `longjmp`.
    ///
    /// No nested access can miss the state while it is out: its bodies (the memory query, `danger_build`,
    /// `cell_route`) compute on `f`'s state and read the world through views only, and the state is reached only
    /// through its own computer player's Lua calls and hooks, which those bodies never make.
    fn with_taken<R>(&self, f: impl FnOnce(&mut UnitsState) -> R) -> R {
        let mut st = self.with_mut(std::mem::take);
        let out = f(&mut st);
        self.with_mut(|slot| *slot = st);
        out
    }
}

/// Fixed-size stack copy of a NUL-terminated C string (`Copy`, no `Drop`, safe across Lua `longjmp`).
#[derive(Clone, Copy)]
struct StackCStr {
    buf: [u8; 256],
    len: usize,
}

impl StackCStr {
    fn from_cstr(c: &CStr) -> Self {
        let bytes = c.to_bytes();
        let len = bytes.len().min(255);
        let mut buf = [0u8; 256];
        buf[..len].copy_from_slice(&bytes[..len]);
        Self { buf, len }
    }

    fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_with_nul(&self.buf[..=self.len]).unwrap_or(c"")
    }
}

fn type_name_copy(s: StateRef, unit_type: i32) -> StackCStr {
    s.with_mut(|st| StackCStr::from_cstr(name_of(st, unit_type)))
}

fn set_type_str(l: LuaCtx<'_>, s: StateRef, key: &CStr, unit_type: i32) {
    let name = type_name_copy(s, unit_type);
    set_str(l, key, name.as_cstr());
}

fn read_token() -> WorldRead {
    // SAFETY: simulation thread world read
    crate::units::rec::read_token()
}

// ---------------------------------------------------------------------------------------------------------------
// The game's reads (EECPNextUnits.cpp's unit helpers)

const NO_TILE: i64 = -10000;
const NO_RESEARCH: i64 = 100000;
const CAT_LAND_CITIZEN: u64 = 6;
const CAT_NAVAL_CITIZEN: u64 = 0x16;
const FAMILY_ANIMAL: u64 = 0x11;
const RESOURCE_FOOD: u64 = 2;
const RESOURCE_KINDS: [&CStr; 5] = [c"food", c"wood", c"stone", c"gold", c"iron"];

struct Game<'t> {
    t: &'t WorldRead,
    world: WorldView<'t>,
    me: PlayerView<'t>,
    me_ptr: CpHandle,
}

impl<'t> Game<'t> {
    fn new(t: &'t WorldRead, me_ptr: CpHandle) -> Option<Game<'t>> {
        let world = WorldView::global(t)?;
        let me = crate::ai::player_view(t, me_ptr)?;
        Some(Game { t, world, me, me_ptr })
    }

    fn unit_by_id(&self, id: crate::ids::UnitId) -> Option<UnitView<'t>> {
        UnitView::of_id(self.t, id)
    }

    fn unit(&self, handle: u64) -> Option<UnitView<'t>> {
        let id = crate::ai::unit_id_of(handle)?;
        self.unit_by_id(id)
    }

    fn gaia(&self) -> u64 {
        self.world.player(0).map_or(0, |p| p.handle())
    }

    fn player_slot(&self, p: i32) -> Option<PlayerView<'t>> {
        if p < 0 || p as u64 >= self.world.num_players() {
            return None;
        }
        self.world.player(p as usize)
    }

    /// `EEPlayer::IsAlly`: itself, or no war declared on it
    fn is_ally(&self, other: &PlayerView<'_>) -> bool {
        other.handle() == self.me.handle() || self.me.enemy(other.id() as usize) == 0
    }

    fn on_map(u: &UnitView<'_>) -> bool {
        u.tile_xy().0 != NO_TILE && u.tile().is_some()
    }

    fn tile_seen(&self, tile: &TileView<'_>) -> bool {
        tile.visibility(self.me.id() as usize) > 1 || self.me.sees_all()
    }

    fn tile_explored(&self, tile: &TileView<'_>) -> bool {
        tile.visibility(self.me.id() as usize) > 0 || self.me.sees_all()
    }

    /// `EECPUnitsSeen`: its own and its allies' always; others while their tile is seen
    fn seen(&self, u: &UnitView<'_>) -> bool {
        if let Some(p) = u.player() {
            if p.handle() == self.me.handle() || (p.handle() != self.gaia() && self.is_ally(&p)) {
                return true;
            }
        }
        if !Self::on_map(u) {
            return false;
        }
        u.tile().is_some_and(|t| self.tile_seen(&t))
    }

    /// `EECPUnitsExplored`
    fn explored(&self, u: &UnitView<'_>) -> bool {
        Self::on_map(u) && u.tile().is_some_and(|t| self.tile_explored(&t))
    }

    /// `EECPUnitsIsResource`
    fn is_resource(&self, u: &UnitView<'_>) -> bool {
        let r = u.resource_type() as i64 - RESOURCE_FOOD as i64;
        (0..5).contains(&r) && u.resource_amount() > 0 && u.player().is_none_or(|p| p.handle() == self.gaia())
    }

    /// `EECPUnitsAlive`
    fn alive(&self, id: i32) -> Option<UnitView<'t>> {
        if id <= 0 {
            return None;
        }
        let u = self.unit(unit_handle(id))?;
        (u.valid() && u.hit_points() > 0 && u.class().is_some()).then_some(u)
    }

    /// `EECPUnitsPending`: a foundation in the player's pending list
    fn pending(&self, id: i32) -> Option<UnitView<'t>> {
        for k in 0..self.me.pending_units_len() {
            if let Some(u) = self.unit(self.me.pending_unit_handle(k)) {
                if u.id() as i32 == id {
                    return Some(u);
                }
            }
        }
        None
    }

    /// `EECPUnitsOwn` -> the complex unit
    fn own(&self, s: StateRef, id: i32) -> Option<UnitView<'t>> {
        let id = s.with(|st| st.forward_id(id));
        let u = self.alive(id).or_else(|| self.pending(id))?;
        if u.player().map_or(0, |p| p.handle()) != self.me.handle() || u.class().is_none() {
            return None;
        }
        u.complex_unit()
    }

    /// `EECPUnitsKnown`: a unit the player may know of
    fn known(&self, s: StateRef, id: i32) -> Option<UnitView<'t>> {
        let fwd = s.with(|st| st.forward_id(id));
        let mut u = self.alive(fwd);
        if u.is_none() {
            if let Some(p) = self.pending(fwd) {
                if p.class().is_some() && p.complex_unit_handle() != 0 {
                    return Some(p); // the player's own (its owner field may still be unset)
                }
            }
            // a resource is alive with hit points 0 (a worked mine)
            let r = self.unit(unit_handle(id))?;
            if !r.valid() || !self.is_resource(&r) {
                return None;
            }
            u = Some(r);
        }
        let u = u?;
        u.class()?;
        if self.is_resource(&u) {
            return self.explored(&u).then_some(u);
        }
        if is_projectile(&u) {
            return None;
        }
        if let Some(c) = u.complex_unit() {
            if c.container_handle() != 0 && u.player().map_or(0, |p| p.handle()) != self.me.handle() {
                return None;
            }
        }
        self.seen(&u).then_some(u)
    }
}

fn category(u: &UnitView<'_>) -> u64 {
    u.class().map_or(u64::MAX, |c| c.category())
}

/// `EECPUnitsIsProjectile`
fn is_projectile(u: &UnitView<'_>) -> bool {
    matches!(category(u), 9 | 0xb | 0xc | 0x14)
}

/// `EEUnitClass::IsBuilding`: the class body table's answer for its category
fn is_building(c: &ClassView<'_>) -> bool {
    use crate::units::cls_dispatch::{EE_UNITS_BODY_IS_BUILDING, EE_UNIT_CLASS_BODIES};
    let k = c.category();
    k < 256 && EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_IS_BUILDING][k as usize] == 1
}

/// `EECPUnitsCategoryClass`
fn category_class(c: &ClassView<'_>, has_resource: bool) -> &'static CStr {
    match c.category() {
        9 | 0xb | 0xc | 0x14 => return c"projectile",
        6 => return c"citizen",
        0x16 => return c"boat",
        1 => return c"resource",
        0 => return if has_resource { c"resource" } else { c"ambient" },
        3 | 7 => return c"air",
        4 | 0xa => return c"ship",
        0x10 | 0x11 | 0x12 | 0x21 => return c"transport",
        0xd | 0xe | 0x1a | 0x1e => return c"priest",
        0x17 => return c"hero",
        0x1b | 0x1c => return c"animal",
        _ => {}
    }
    if is_building(c) {
        return c"building";
    }
    if c.family() == FAMILY_ANIMAL {
        return c"animal";
    }
    c"soldier"
}

fn unit_category(u: &UnitView<'_>) -> &'static CStr {
    match u.class() {
        Some(c) => category_class(&c, u.resource_amount() > 0),
        None => c"soldier",
    }
}

fn attack_of(st: &StatsView<'_>) -> f32 {
    st.upgrade().fields.mAttack
}

/// `EECPUnitsArmed`
fn armed(u: &UnitView<'_>) -> bool {
    u.stats().is_some_and(|s| attack_of(&s) != 0.0)
}

/// `EECPUnitsStrength`: hit points x attack
fn strength(u: &UnitView<'_>) -> i32 {
    match u.stats() {
        Some(st) => (u.hit_points() as i32).wrapping_mul(um::lrintf(attack_of(&st)) as i32),
        None => 0,
    }
}

/// `EECPUnitsAction` of a complex unit
fn action(c: &UnitView<'_>) -> &'static CStr {
    if c.container_handle() != 0 {
        return c"inside";
    }
    if c.class().is_some_and(|k| is_building(&k)) {
        if !c.is_built() {
            return c"unbuilt";
        }
        return if c.current_research() != NO_RESEARCH { c"produce" } else { c"idle" };
    }
    match c.goal() {
        None => c"idle",
        Some((kind, _)) => match kind {
            1 => c"move",
            2 => c"attack",
            3 => c"attack_ground",
            4 => c"build",
            6 => c"gather",
            7 => c"load",
            8 => c"unload",
            9 => c"patrol",
            10 => c"explore",
            11 => c"cast",
            12 => c"garrison",
            15 => c"heal",
            _ => c"other",
        },
    }
}

fn is_idle(c: &UnitView<'_>) -> bool {
    c.container_handle() == 0 && action(c) == c"idle"
}

fn centi(v: f32) -> i32 {
    um::floor(v * 100.0) as i32
}

/// `EECPUnitsName`: a class's data id, kept in the state (the pointer lives while the state does)
fn name_of(s: &mut UnitsState, unit_type: i32) -> &CStr {
    s.names
        .entry(unit_type)
        .or_insert_with(|| {
            let name = crate::ai::names_db::class_name(i64::from(unit_type));
            CString::new(&name[..name.len().min(1023)]).unwrap_or_default()
        })
        .as_c_str()
}

// ---------------------------------------------------------------------------------------------------------------
// The state's work for the game

/// `EECPUnitsRemember`: what the player sees of its enemies (every game second)
fn remember(g: &Game<'_>, s: &mut UnitsState) {
    let now = now();
    let n = g.world.num_players().min(64);
    for p in 1..n {
        let Some(other) = g.world.player(p as usize) else { continue };
        if other.handle() == g.me.handle() || g.is_ally(&other) {
            continue;
        }
        for u in other.units() {
            let Some(c) = u.complex_unit() else { continue };
            if !(u.hit_points() > 0) || c.container_handle() != 0 || is_projectile(&u) || !Game::on_map(&u) {
                continue;
            }
            if !u.tile().is_some_and(|t| g.tile_seen(&t)) {
                continue;
            }
            let id = u.id() as i32;
            if !s.memory.contains_key(&id) && s.memory.len() >= MAX_REMEMBERED {
                continue;
            }
            let class = u.class();
            let (x, y) = u.tile_xy();
            let r = s.memory.entry(id).or_default();
            r.player = p as i32;
            r.unit_type = class.map_or(0, |c| c.unit_type() as i32);
            r.x = x as i32;
            r.y = y as i32;
            r.hp = u.hit_points() as i32;
            r.seen = now;
            r.building = class.is_some_and(|c| is_building(&c)) as i32;
        }
    }
    // forget: the dead whose place is seen; buildings whose tile is seen without them; mobile units after memory_ms
    let map = g.world.map();
    let memory_ms = s.memory_ms;
    let ids: Vec<(i32, Remembered)> = s.memory.iter().map(|(&k, &v)| (k, v)).collect();
    for (id, r) in ids {
        if r.seen == now {
            continue;
        }
        let tile = if r.x >= 0 && r.y >= 0 { map.and_then(|m| m.tile(r.x as i64, r.y as i64)) } else { None };
        let tile_seen = tile.is_some_and(|t| g.tile_seen(&t));
        let forget =
            if r.building != 0 { tile_seen } else { now - r.seen > memory_ms || (tile_seen && g.alive(id).is_none()) };
        if forget {
            s.memory.remove(&id);
        }
    }
}

/// The player `p`'s upgrade of class `t`'s attack (rounded) and floored range, if it has one
fn upgrade_attack_range(g: &Game<'_>, r: &Remembered) -> Option<(i32, i32)> {
    if r.unit_type < 0
        || r.unit_type as usize >= ClassView::count(g.t)
        || ClassView::by_index(g.t, r.unit_type as usize).is_none()
    {
        return None;
    }
    let owner = g.player_slot(r.player).filter(|_| r.player > 0)?;
    let h = host(EE_AI_UNITS_HOST_UPGRADE, CpHandle::NULL, owner.handle() as i64, r.unit_type as i64, 0) as u64;
    let st = crate::ai::stats_view(g.t, h)?;
    Some((um::lrintf(attack_of(&st)) as i32, um::floor(st.range()) as i32))
}

/// `intel.c`'s "looked at": every cell within 8 tiles of a unit of the player or an ally is marked at `now`.
fn looked_update(g: &Game<'_>, s: &mut UnitsState, now: i32) {
    if now <= 0 {
        return;
    }
    for p in 1..g.world.num_players() {
        let Some(other) = g.world.player(p as usize) else { continue };
        if other.handle() != g.me.handle() && !g.is_ally(&other) {
            continue;
        }
        for u in other.units() {
            if is_projectile(&u) || !Game::on_map(&u) {
                continue;
            }
            if u.complex_unit().is_some_and(|c| c.container_handle() != 0) {
                continue; // inside a transport or a building: it sees nothing
            }
            let (x, y) = u.tile_xy();
            if x == NO_TILE {
                continue;
            }
            s.looked_mark(x as i32, y as i32, now);
        }
    }
}

/// `EECPUnitsDangerBuild`: the threat layer from what the player sees and remembers and where its citizens were
/// hurt, the lost layer, the influence layer
fn danger_build(g: &Game<'_>, s: &mut UnitsState) {
    let (w, h) = map_size();
    s.danger_begin(w, h);
    let now = now();
    let memory: Vec<Remembered> = s.memory.values().copied().collect();
    for r in &memory {
        if let Some((attack, range)) = upgrade_attack_range(g, r) {
            s.danger_remembered(r, attack, range, now);
        }
    }
    s.danger_spots_and_lost(now);
    for u in g.me.units() {
        if !(u.hit_points() > 0) || !Game::on_map(&u) || u.stats().is_none() || is_projectile(&u) {
            continue;
        }
        let v = strength(&u);
        if v > 0 {
            let (x, y) = u.tile_xy();
            s.influence_add(x as i32, y as i32, v);
        }
    }
    for r in &memory {
        if let Some((attack, _)) = upgrade_attack_range(g, r) {
            s.influence_remembered(r, attack, now);
        }
    }
}

/// `EECPUnitsTake`: the unit becomes the script's (out of the engine's attack and gatherer bookkeeping)
fn take(g: &Game<'_>, s: StateRef, c: &UnitView<'_>) {
    let id = c.id() as i32;
    let inserted = s.with_mut(|st| st.held.insert(id));
    if !inserted {
        return;
    }
    if !c.class().is_some_and(|k| is_building(&k)) {
        host(EE_AI_UNITS_HOST_DETACH, g.me_ptr, c.handle() as i64, 0, 0);
    }
}

/// `EECPUnitsRelease`
fn release(g: &Game<'_>, s: StateRef, c: &UnitView<'_>) {
    let removed = s.with_mut(|st| st.held.remove(&(c.id() as i32)));
    if !removed || c.class().is_some_and(|k| is_building(&k)) {
        return;
    }
    if c.complex_fields().mIsDetachedFromAI {
        host(EE_AI_UNITS_HOST_ATTACH, g.me_ptr, c.handle() as i64, 0, 0);
    }
}

/// `EECPUnitsAreaNear`: the land mass (or water body) at a tile, else the nearest within 3 tiles
fn area_near(x: i32, y: i32, sea: bool) -> u16 {
    for r in 0..=3 as i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx > -r && dx < r && dy > -r && dy < r {
                    continue;
                }
                if x + dx < 0 || y + dy < 0 {
                    continue;
                }
                let a = continent(x + dx, y + dy, sea);
                if a != 0 {
                    return a;
                }
            }
        }
    }
    0
}

/// `EECPUnitsCellOpen`: one of five tiles of the cell is on the area
fn cell_open(cx: i32, cy: i32, sea: bool, area: u16) -> bool {
    const AT: [[i32; 2]; 5] = [[2, 2], [0, 0], [3, 0], [0, 3], [3, 3]];
    AT.iter().any(|a| continent(cx * DANGER_CELL + a[0], cy * DANGER_CELL + a[1], sea) == area)
}

// ---------------------------------------------------------------------------------------------------------------
// The C ABI of the state (the C++'s hooks and accessors)

/// A new state (`EEComputerPlayer::mUnitsState`), stored in [`World::ai_units_states`](crate::world::World::ai_units_states).
pub fn ee_ai_units_state_new() -> UnitsStateId {
    crate::world::game_hooks::with_world_mut(|w| w.ai_units_states_mut().insert(UnitsState::default()))
}

fn with_units_state<R>(me: CpHandle, f: impl FnOnce(&UnitsState) -> R) -> Option<R> {
    let id = crate::ai::next_game::units_state_of(me)?;
    crate::world::game_hooks::with_world(|w| w.ai_units_states().get(id).map(f))
}

fn with_units_state_mut<R>(me: CpHandle, f: impl FnOnce(&mut UnitsState) -> R) -> Option<R> {
    let id = crate::ai::next_game::units_state_of(me)?;
    crate::world::game_hooks::with_world_mut(|w| w.ai_units_states_mut().get_mut(id).map(f))
}

/// `me`'s state out of the World for `f` (it reads the world, which takes the World): as [`StateRef::with_taken`], no
/// nested access can miss it (its one body, the periodic memory and danger rebuild, makes no call on `me`'s state).
fn with_units_state_taken<R>(me: CpHandle, f: impl FnOnce(&mut UnitsState) -> R) -> Option<R> {
    let id = crate::ai::next_game::units_state_of(me)?;
    let mut st = crate::world::game_hooks::with_world_mut(|w| w.ai_units_states_mut().get_mut(id).map(std::mem::take))?;
    let out = f(&mut st);
    crate::world::game_hooks::with_world_mut(|w| {
        if let Some(slot) = w.ai_units_states_mut().get_mut(id) {
            *slot = st;
        }
    });
    Some(out)
}

/// Frees `me`'s per-unit state if present.
pub(crate) fn free_state(me: CpHandle) {
    if let Some(id) = crate::cp::objects::with_objects(me.0, |o| o.mUnitsState.take()) {
        let removed = crate::world::game_hooks::with_world_mut(|w| w.ai_units_states_mut().remove(id));
        if let Some(mut st) = removed {
            more::routes_clear(&mut st);
        }
    }
}

/// `EECPUnitsHoldsID`.
pub(crate) fn holds_id(me: CpHandle, id: i32) -> bool {
    with_units_state(me, |s| s.held.contains(&id)).unwrap_or(false)
}

/// The held unit ids of `me` (empty when `me` has no per-unit state).
pub(crate) fn held_ids(me: CpHandle) -> Vec<i32> {
    with_units_state(me, |s| s.held.iter().copied().collect()).unwrap_or_default()
}

/// `EECPUnitsReflexOn` of a player: "held" (off by default), "naval_flee", "danger", "militia"; others true.
pub(crate) fn reflex_on(me: CpHandle, name: &CStr) -> bool {
    with_units_state(me, |s| match name.to_bytes() {
        b"held" => s.reflex_held,
        b"naval_flee" => s.reflex_naval_flee,
        b"danger" => s.reflex_danger,
        b"militia" => s.reflex_militia,
        _ => true,
    })
    .unwrap_or_else(|| name != c"held")
}

/// Whether a binding was called (`EECPUnitsUsed`).
pub(crate) fn units_used(me: CpHandle) -> bool {
    with_units_state(me, |s| s.used).unwrap_or(false)
}

/// The micro step's timer: -1 not started, 0x7fffffff no micro.
pub(crate) fn micro_next(me: CpHandle) -> i32 {
    with_units_state(me, |s| s.micro_next).unwrap_or(0x7fff_ffff)
}

/// Sets the micro step's timer.
pub(crate) fn set_micro_next(me: CpHandle, v: i32) {
    with_units_state_mut(me, |s| s.micro_next = v);
}

/// Once a game second (`EECPUnitsMicroTick`): the enemy memory, then the danger layers.
pub(crate) fn second(me: CpHandle, now: i32) {
    let due = with_units_state_mut(me, |s| {
        if now < s.memory_next {
            return false;
        }
        s.memory_next = now + 1000;
        true
    })
    .unwrap_or(false);
    if !due {
        return;
    }
    with_units_state_taken(me, |s| {
        crate::ai::ai_world_read(|t| {
            if let Some(g) = Game::new(t, me) {
                remember(&g, s);
                danger_build(&g, s);
                looked_update(&g, s, now);
            }
        });
    });
}

/// `EECPUnitsOnDamage`: a hit on the unit `unit` by a unit of `attacker_player`.
pub(crate) fn on_damage(me: CpHandle, attacker_player: i32, amount: i32, unit: u64) {
    let info = crate::ai::ai_world_read(|t| {
        let g = Game::new(t, me)?;
        let u = g.unit(unit)?;
        let mut lost = amount; // an animal's or an ally's hit is no trade (the event still comes)
        match g.player_slot(attacker_player).filter(|_| attacker_player > 0) {
            Some(p) if !g.is_ally(&p) => {}
            _ => lost = 0,
        }
        let id = u.id() as i32;
        let mut attacker: i32 = 0;
        let last = match u.complex_unit() {
            Some(c) => host(EE_AI_UNITS_HOST_LAST_ATTACKER, me, c.handle() as i64, 0, 0) as u64,
            None => 0,
        };
        if let Some(a) = g.unit(last) {
            if a.hit_points() > 0 && g.seen(&a) {
                attacker = a.id() as i32;
            }
        }
        let k = category(&u);
        let (x, y) = u.tile_xy();
        Some((
            id,
            lost,
            attacker,
            k == CAT_LAND_CITIZEN || k == CAT_NAVAL_CITIZEN,
            Game::on_map(&u),
            x as i32,
            y as i32,
        ))
    });
    let Some((id, lost, attacker, citizen, on_map, x, y)) = info else { return };
    let t_now = now();
    with_units_state_mut(me, |s| {
        s.on_damage(id, attacker_player, amount, lost, attacker, citizen, on_map, x, y, t_now);
    });
}

/// `EECPUnitsOnDealt`: a hit one of the player's units dealt to `victim`.
/// `EECPUnitsOnDealt(me, amount, victim)`: records damage dealt by `me` to an enemy `victim`.
pub(crate) fn ee_ai_units_on_dealt(me: u64, amount: i32, victim: u64) {
    let cp = CpHandle(me);
    let hit = crate::ai::ai_world_read(|t| {
        let g = Game::new(t, cp)?;
        let v = g.unit(victim)?;
        let p = v.player()?;
        if p.handle() == g.me.handle() || p.handle() == g.gaia() || g.is_ally(&p) {
            return None;
        }
        let (x, y) = v.tile_xy();
        Some((Game::on_map(&v), x as i32, y as i32))
    });
    if let Some((on_map, x, y)) = hit {
        let t_now = now();
        with_units_state_mut(cp, |s| s.trade(on_map, x, y, 0, amount, t_now));
    }
}

/// `EECPUnitsOnPlaced` (`created`), `EECPUnitsOnCompleted` (`built`, a building only) and `EECPUnitsOnGoalDone`
/// (`idle`, a held unit only) by `ev_kind` (EV_CREATED, EV_BUILT, EV_IDLE).
pub(crate) fn on_unit(me: CpHandle, ev_kind: i32, unit: u64) {
    let Some(uid) = crate::ai::unit_id_of(unit) else { return };
    let ev = crate::ai::ai_world_read(|t| {
        let u = UnitView::of_id(t, uid)?;
        let id = u.id() as i32;
        match ev_kind {
            EV_CREATED => u.class().map(|c| (EV_CREATED, id, c.unit_type() as i32, false)),
            EV_BUILT => u.class().filter(is_building).map(|c| (EV_BUILT, id, c.unit_type() as i32, false)),
            EV_IDLE => Some((EV_IDLE, id, u.class().map_or(0, |c| c.unit_type() as i32), true)),
            _ => None,
        }
    });
    let Some((kind, id, ut, need_held)) = ev else { return };
    let t_now = now();
    with_units_state_mut(me, |s| {
        if !need_held || s.held.contains(&id) {
            s.event_add(kind, id, 0, ut, 0, t_now);
        }
    });
}

/// `EECPUnitsOnAttackPlayer` (`attack_player`, `defend_player`) and `EECPUnitsOnFlare` (`flare` at x, y).
pub fn units_on_player(me: CpHandle, ev_kind: i32, player: i32, x: i32, y: i32) {
    let t_now = now();
    with_units_state_mut(me, |s| {
        if ev_kind == EV_FLARE {
            s.event_add(EV_FLARE, 0, player, x, y, t_now);
        } else {
            s.event_add(ev_kind, 0, player, -1, 0, t_now);
        }
    });
}

/// `EECPUnitsOnFlare`: flare at `(x, y)` from `player`.
pub(crate) fn on_flare(me: CpHandle, player: i32, pos: (i32, i32)) {
    let t_now = now();
    with_units_state_mut(me, |s| {
        s.event_add(EV_FLARE, 0, player, pos.0, pos.1, t_now);
    });
}

/// `EECPUnitsOnTaken`: the complex unit `unit` left the player (not a swap): died or converted.
pub(crate) fn on_taken(me: CpHandle, unit: u64) {
    let info = crate::ai::ai_world_read(|t| {
        let g = Game::new(t, me)?;
        let u = g.unit(unit)?;
        let id = u.id() as i32;
        let mut killer: i32 = 0;
        let last = host(EE_AI_UNITS_HOST_LAST_ATTACKER, me, u.handle() as i64, 0, 0) as u64;
        if let Some(a) = g.unit(last) {
            if g.seen(&a) {
                killer = a.id() as i32;
            }
        }
        // converted: alive and another player's now (a kill still has its hit points here: EEComplexUnit::Kill calls
        // UnitTaken before it zeroes them; AI_RESEARCH §8.41)
        let converted = u.hit_points() > 0 && u.player().is_some_and(|p| p.handle() != g.me.handle());
        Some((id, killer, converted, u.class().map_or(-1, |c| c.unit_type() as i32)))
    });
    let Some((id, killer, converted, unit_type)) = info else { return };
    let t_now = now();
    with_units_state_mut(me, |s| {
        s.event_add(if converted { EV_CONVERTED } else { EV_DIED }, id, killer, unit_type, 0, t_now);
        s.held.remove(&id);
    });
}

/// One swap of `EECPUnitsOnSwapped`.
pub(crate) fn on_swap(me: CpHandle, old: i32, new: i32, new_mine: bool, new_type: i32, now: i32) {
    with_units_state_mut(me, |s| s.on_swap(old, new, new_mine, new_type, now));
}

/// The swaps' end: forwarding entries past their life go.
pub(crate) fn forward_expire(me: CpHandle, now: i32) {
    with_units_state_mut(me, |s| s.forward_expire(now));
}

// ---------------------------------------------------------------------------------------------------------------
// The bindings

// the costs in instruction equivalents (AI_LUA_UNITS §2.1)
const COST_CALL: i64 = 200;
const COST_ID: i64 = 20;
const COST_SCAN: i64 = 5;
const COST_RECORD: i64 = 300;
const COST_FIELD: i64 = 15;
const COST_TILE: i64 = 50;

fn me_of(l: LuaCtx<'_>) -> CpHandle {
    CpHandle::from_ptr(l.upvalue_userdata(1))
}

/// `EECPUnitsCharge`: the state's used flag, then the charge (it may raise)
fn charge(l: LuaCtx<'_>, s: StateRef, amount: i64) {
    s.with_mut(|st| st.used = true);
    l.charge(amount);
}

fn set_int(l: LuaCtx<'_>, key: &CStr, v: i32) {
    units_lua::set_int(l, key, v);
}
fn set_str(l: LuaCtx<'_>, key: &CStr, v: &CStr) {
    units_lua::set_str(l, key, v);
}
fn set_bool(l: LuaCtx<'_>, key: &CStr, v: bool) {
    units_lua::set_bool(l, key, v);
}
fn opt_bool(l: LuaCtx<'_>, table: i32, key: &CStr, default: bool) -> bool {
    units_lua::opt_bool(l, table, key, default)
}
fn opt_int(l: LuaCtx<'_>, table: i32, key: &CStr, out: &mut i32) -> bool {
    units_lua::opt_int(l, table, key, out)
}
fn is_int(l: LuaCtx<'_>, i: i32) -> bool {
    l.is_integer(i)
}
fn int_at(l: LuaCtx<'_>, i: i32) -> i32 {
    l.to_integer(i) as i32
}
fn read_ids(l: LuaCtx<'_>, index: i32, out: &mut Vec<i32>) {
    out.resize(MAX_IDS, 0);
    let (n, _) = units_lua::read_ids(l, index, out);
    out.truncate(n);
}
fn push_sorted(l: LuaCtx<'_>, s: StateRef, limit: i32) {
    let n = s.with_mut(|st| {
        if !st.sorted.is_empty() {
            st.sorted.sort();
        }
        let mut n = st.sorted.len() as i32;
        if limit >= 0 && n > limit {
            n = limit;
        }
        n
    });
    l.create_table(n, 0);
    for k in 0..n.max(0) as usize {
        let id = s.with(|st| st.sorted[k].id as i64);
        l.push_integer(id);
        l.raw_seti(-2, k as i64 + 1);
    }
}

fn read_filter<'a>(l: LuaCtx<'a>, table: i32) -> EeAiUnitsFilter<'a> {
    let mut f = EeAiUnitsFilter::default();
    units_lua::read_filter(l, table, &mut f, class_by_name);
    f
}

/// `EECPUnitsTypeMatch`
fn type_match(f: &EeAiUnitsFilter<'_>, t: i32) -> bool {
    if f.kind_type == -1 {
        return true;
    }
    if f.kind_type != -3 {
        return t == f.kind_type;
    }
    f.types[..f.type_count.clamp(0, 16) as usize].contains(&t)
}

/// `EECPUnitsPasses` -> the sort key (the squared distance with near, else 0)
fn passes(u: &UnitView<'_>, f: &EeAiUnitsFilter<'_>) -> Option<i64> {
    let t = u.class().map_or(-1, |c| c.unit_type() as i32);
    if !type_match(f, t) {
        return None;
    }
    if let Some(cat) = f.category {
        if cat != unit_category(u) {
            return None;
        }
    }
    if f.armed >= 0 && i32::from(armed(u)) != f.armed {
        return None;
    }
    if f.has_near {
        if !Game::on_map(u) {
            return None;
        }
        let (x, y) = u.tile_xy();
        let d = d2(x as i32, y as i32, f.x, f.y);
        if d > f.r.wrapping_mul(f.r) {
            return None;
        }
        return Some(d as i64);
    }
    Some(0)
}

macro_rules! game {
    ($l:expr, $t:ident, $g:ident, $s:ident) => {
        let me_ptr = me_of($l);
        let $s = StateRef::of(me_ptr);
        let $t = read_token();
        let Some($g) = Game::new(&$t, me_ptr) else {
            $l.push_nil();
            return 1;
        };
    };
}

/// `ai.me()`
fn lua_me(l: LuaCtx<'_>) -> i32 {
    let t = read_token();
    let Some(g) = Game::new(&t, me_of(l)) else {
        l.push_integer(0);
        return 1;
    };
    l.push_integer(g.me.id() as i64);
    1
}

/// `ai.time()`
fn lua_time(l: LuaCtx<'_>) -> i32 {
    l.push_integer(now() as i64);
    1
}

/// `ai.looked_ago(x, y)`: game ms since a unit of the player or an ally was near the tile (upstream intel.c's
/// `intel_looked_ago`, 6x6-tile cells and 8 tiles), 0xffffffff when never (and off the map).
fn lua_looked_ago(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) {
        l.push_integer(i64::from(u32::MAX));
        return 1;
    }
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let t_now = now();
    let v = s.with(|st| st.looked_ago(x, y, t_now));
    l.push_integer(i64::from(v));
    1
}

/// `ai.players()`
fn lua_players(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    charge(l, s, COST_CALL + 16 * COST_RECORD / 10);
    l.new_table();
    let mut n: i64 = 0;
    let teams = crate::app::teams_ffi::all();
    let np = g.world.num_players();
    for p in 1..np.min(64) {
        let Some(other) = g.world.player(p as usize) else { continue };
        if other.observer() {
            continue;
        }
        let oid = other.id() as i32;
        let mine = other.handle() == g.me.handle();
        l.new_table();
        set_int(l, c"id", oid);
        set_bool(l, c"me", mine);
        set_bool(l, c"ally", !mine && g.is_ally(&other));
        set_bool(l, c"enemy", !g.is_ally(&other));
        set_bool(l, c"hostile", !mine && other.enemy(g.me.id() as usize) != 0); // their stance towards me
                                                                                // the teams the player is in (both sides allied): the other players of those teams
        l.new_table();
        let mut na: i64 = 0;
        for team in &teams {
            if !team.contains(&(oid as u32)) {
                continue;
            }
            for &q in team {
                let q = u64::from(q);
                if q != oid as u64 && q > 0 && q < np && g.world.player(q as usize).is_some() {
                    l.push_integer(q as i64);
                    na += 1;
                    l.raw_seti(-2, na);
                }
            }
        }
        l.set_field(-2, c"allies");
        set_bool(l, c"alive", other.first_unit().is_some());
        set_bool(l, c"human", host(EE_AI_UNITS_HOST_IS_HUMAN, g.me_ptr, other.handle() as i64, 0, 0) != 0);
        // the displayed name (the persona's, the human's, the engine's; "" when none): what a line's {them} fills with
        let name = std::ffi::CString::new(other.player().names.mName.bytes_vec()).unwrap_or_default();
        set_str(l, c"name", &name);
        // the player's colour as the UI draws it (0..255; personas.lua keeps them distinct)
        let color = other.color();
        set_int(l, c"color_r", (color[0] * 255.0 + 0.5) as i32);
        set_int(l, c"color_g", (color[1] * 255.0 + 0.5) as i32);
        set_int(l, c"color_b", (color[2] * 255.0 + 0.5) as i32);
        n += 1;
        l.raw_seti(-2, n);
    }
    1
}

/// `ai.map()`
fn lua_map(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    l.new_table();
    let (w, h) = map_size();
    set_int(l, c"width", w);
    set_int(l, c"height", h);
    1
}

/// `ai.units(filter)`
fn lua_units(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let f = read_filter(l, 1);
    s.with_mut(|st| st.sorted.clear());
    let mut tested: i64 = 0;
    for u in g.me.units() {
        tested += 1;
        let Some(c) = u.complex_unit() else { continue };
        if !(u.hit_points() > 0) || !u.valid() || is_projectile(&u) {
            continue;
        }
        let Some(key) = passes(&u, &f) else { continue };
        if f.idle >= 0 && is_idle(&c) as c_int != f.idle {
            continue;
        }
        if f.built >= 0 && c.is_built() as c_int != f.built {
            continue;
        }
        if let Some(held) = f.held {
            if (held == c"lua") != s.with(|st| st.held.contains(&(u.id() as i32))) {
                continue;
            }
        }
        if let Some(act) = f.action {
            if act != action(&c) {
                continue;
            }
        }
        s.with_mut(|st| st.sorted.push(EeAiUnitsSortEntry { key, id: u.id() as i32 }));
    }
    let sorted_len = s.with(|st| st.sorted.len() as i64);
    charge(l, s, COST_CALL + tested * COST_SCAN + sorted_len * COST_ID);
    push_sorted(l, s, f.limit);
    1
}

/// `ai.seen(filter)`
fn lua_seen(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let f = read_filter(l, 1);
    s.with_mut(|st| st.sorted.clear());
    let mut tested: i64 = 0;
    for p in 1..g.world.num_players().min(64) {
        let Some(other) = g.world.player(p as usize) else { continue };
        if other.handle() == g.me.handle() || (f.player >= 0 && p as i32 != f.player) {
            continue;
        }
        if f.enemy >= 0 && (!g.is_ally(&other)) as c_int != f.enemy {
            continue;
        }
        for u in other.units() {
            tested += 1;
            let Some(c) = u.complex_unit() else { continue };
            if !(u.hit_points() > 0) || c.container_handle() != 0 || is_projectile(&u) || !g.seen(&u) {
                continue;
            }
            let Some(key) = passes(&u, &f) else { continue };
            s.with_mut(|st| st.sorted.push(EeAiUnitsSortEntry { key, id: u.id() as i32 }));
        }
    }
    let sorted_len = s.with(|st| st.sorted.len() as i64);
    charge(l, s, COST_CALL + tested * COST_SCAN + sorted_len * COST_ID);
    push_sorted(l, s, f.limit);
    1
}

/// `ai.resources(filter)`
fn lua_resources(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let f = read_filter(l, 1);
    let room = opt_bool(l, 1, c"has_room", false);
    s.with_mut(|st| st.sorted.clear());
    let mut tested: i64 = 0;
    if let Some(gaia) = g.world.player(0) {
        for u in gaia.units() {
            tested += 1;
            if !g.is_resource(&u) || !g.explored(&u) {
                continue;
            }
            if f.kind >= 0 && u.resource_type() as i32 - RESOURCE_FOOD as i32 != f.kind {
                continue;
            }
            let Some(key) = passes(&u, &f) else { continue };
            if room && host(EE_AI_UNITS_HOST_HAS_ROOM, g.me_ptr, u.handle() as i64, 0, 0) == 0 {
                continue;
            }
            s.with_mut(|st| st.sorted.push(EeAiUnitsSortEntry { key, id: u.id() as i32 }));
        }
    }
    let sorted_len = s.with(|st| st.sorted.len() as i64);
    charge(l, s, COST_CALL + tested * COST_SCAN + sorted_len * COST_ID);
    push_sorted(l, s, f.limit);
    1
}

/// `EECPUnitsPushRecord`: one unit's record (the fields by what the player may know: AI_LUA_UNITS §2.3)
fn push_record(l: LuaCtx<'_>, g: &Game<'_>, s: StateRef, u: &UnitView<'_>) {
    let owner = u.player().map_or(0, |p| p.handle());
    let own = owner == g.me.handle() || (owner == 0 && g.pending(u.id() as i32).is_some());
    let ally = !own && owner != 0 && owner != g.gaia() && u.player().is_some_and(|p| g.is_ally(&p));
    let c = u.complex_unit();
    let class = u.class();
    l.create_table(0, 24);
    set_int(l, c"id", u.id() as i32);
    set_type_str(l, s, c"type", class.map_or(0, |k| k.unit_type() as i32));
    set_str(l, c"category", unit_category(u));
    set_int(l, c"player", u.player().map_or(0, |p| p.id() as i32));
    let (x, y) = u.tile_xy();
    set_int(l, c"x", x as i32);
    set_int(l, c"y", y as i32);
    if let Some(c) = &c {
        let at = c.location();
        set_int(l, c"px", centi(at[0]));
        set_int(l, c"py", centi(at[1]));
    }
    if g.is_resource(u) {
        let r = (u.resource_type() - RESOURCE_FOOD) as usize;
        set_str(l, c"kind", RESOURCE_KINDS[r]);
        set_int(l, c"amount", u.resource_amount() as i32);
        // a resource's hit points stand at 1 until it is first gathered from
        set_bool(l, c"untapped", u.hit_points() > 0);
        set_int(l, c"workers", host(EE_AI_UNITS_HOST_ASSIGNED, g.me_ptr, u.handle() as i64, 0, 0) as i32);
        set_bool(l, c"has_room", host(EE_AI_UNITS_HOST_HAS_ROOM, g.me_ptr, u.handle() as i64, 0, 0) != 0);
        return;
    }
    set_int(l, c"hp", u.hit_points() as i32);
    if let Some(st) = u.stats() {
        set_int(l, c"hp_max", st.max_hit_points() as i32);
        set_int(l, c"attack", um::lrintf(attack_of(&st)) as i32);
        set_int(l, c"range", centi(st.range()));
        set_int(l, c"sight", centi(st.upgrade().fields.mLineOfSight));
        set_int(l, c"speed", centi(st.upgrade().fields.mMaxVelocity));
    }
    set_bool(l, c"armed", armed(u));
    let Some(c) = c else { return };
    set_bool(l, c"built", c.is_built());
    let building = c.class().is_some_and(|k| is_building(&k));
    if !Game::on_map(u) && building && !c.is_built() {
        set_bool(l, c"pending", true); // a foundation the builders have not reached (ai.build's id)
    }
    let mut act = action(&c);
    if !own && !ally {
        // what a human sees of another player's unit: moving, attacking or standing
        if act != c"move" && act != c"attack" && act != c"idle" {
            act = c"busy";
        }
        set_str(l, c"action", act);
        return;
    }
    set_str(l, c"action", act);
    let mut f = EeAiUnitsFacts::default();
    host_ops::facts(g.me_ptr.as_ptr(), c.handle(), &mut f);
    if f.has_goal {
        set_int(l, c"tx", f.tx);
        set_int(l, c"ty", f.ty);
        if f.gathers >= 0 {
            set_str(l, c"gathers", RESOURCE_KINDS[f.gathers as usize]);
        }
        if f.waiting {
            set_bool(l, c"waiting", true);
        }
        if f.stalled {
            set_bool(l, c"stalled", true);
        }
        if f.target != 0 {
            set_int(l, c"target", f.target);
        }
    }
    if c.container_handle() != 0 {
        set_int(l, c"inside", c.container().map_or(0, |k| k.id() as i32));
    }
    if own && f.home_base != 0 {
        set_int(l, c"base", f.home_base);
    }
    if f.moves {
        if f.crosses_forest {
            set_bool(l, c"crosses_forest", true);
        }
        if f.crosses_cliff {
            set_bool(l, c"crosses_cliff", true);
        }
    }
    set_int(l, c"cargo", c.cargo_len() as i32);
    set_int(l, c"garrisoned", f.garrisoned);
    if building {
        let producing = c.current_research() != NO_RESEARCH;
        set_int(l, c"queue", c.build_queue_len() as i32 + producing as i32);
        if producing {
            set_int(l, c"producing", c.current_research() as i32);
        }
        let n = c.build_queue_len();
        if n > 0 {
            l.create_table(n as c_int, 0);
            for k in 0..n {
                l.push_integer(c.build_queue_technology(k).unwrap_or(0) as i64);
                l.raw_seti(-2, k as i64 + 1);
            }
            l.set_field(-2, c"queued");
        }
    }
    set_int(l, c"stance", f.stance);
    if own {
        let held = s.with(|st| st.held.contains(&(u.id() as i32)));
        set_str(l, c"held", if held { c"lua" } else { c"engine" });
        let last = host(EE_AI_UNITS_HOST_LAST_ATTACKER, g.me_ptr, c.handle() as i64, 0, 0) as u64;
        if let Some(a) = g.unit(last) {
            if a.hit_points() > 0 && g.seen(&a) {
                set_int(l, c"attacker", a.id() as i32);
            }
        }
    }
}

/// `ai.unit(id)`
fn lua_unit(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_RECORD);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else {
        l.push_nil();
        return 1;
    };
    if !is_int(l, 1) {
        l.push_nil();
        return 1;
    }
    match g.known(s, int_at(l, 1)) {
        None => l.push_nil(),
        Some(u) => push_record(l, &g, s, &u),
    }
    1
}

/// `ai.get(ids, fields)` -> {field = {values...}}; a unit not known: nil in each
fn lua_get(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let n = s.with_mut(|st| {
        read_ids(l, 1, &mut st.ids);
        st.ids.len()
    });
    let fields = if l.type_of(2) == LUA_TTABLE { l.raw_len(2) as i32 } else { 0 };
    charge(l, s, COST_CALL + n as i64 * (fields as i64 * COST_FIELD + COST_ID));
    l.new_table(); // the result
    let result = l.get_top();
    for f in 1..=fields {
        l.raw_geti(2, f as i64);
        l.new_table();
        l.set_table(result);
    }
    for k in 0..n {
        let id = s.with(|st| st.ids[k]);
        let Some(u) = g.known(s, id) else { continue };
        push_record(l, &g, s, &u);
        let record = l.get_top();
        for f in 1..=fields {
            l.raw_geti(2, f as i64); // the field's name
            l.push_value(-1);
            l.get_table(result); // its column
            l.insert(-2);
            l.get_table(record); // the value
            l.raw_seti(-2, k as i64 + 1);
            l.pop(1);
        }
        l.pop(1);
    }
    1
}

/// `ai.memory(filter)`: the enemy memory
fn lua_memory(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let f = read_filter(l, 1);
    let mut since: i32 = 0;
    opt_int(l, 1, c"since", &mut since);
    let mut buildings: c_int = -1;
    if l.type_of(1) == LUA_TTABLE {
        l.get_field(1, c"buildings");
        if !l.is_nil(-1) {
            buildings = (l.to_boolean(-1)) as c_int;
        }
        l.pop(1);
    }
    let (n, mem_len) = s.with_taken(|st| {
        st.sorted.clear();
        for (&id, r) in &st.memory {
            if (f.player >= 0 && r.player != f.player)
                || !type_match(&f, r.unit_type)
                || r.seen < since
                || (buildings >= 0 && r.building != buildings as i32)
            {
                continue;
            }
            if let Some(cat) = f.category {
                let class = if r.unit_type < 0 { None } else { ClassView::by_index(g.t, r.unit_type as usize) };
                match class {
                    Some(c) if cat == category_class(&c, false) => {}
                    _ => continue,
                }
            }
            let mut key: i64 = 0;
            if f.has_near {
                let d = d2(r.x, r.y, f.x, f.y);
                if d > f.r.wrapping_mul(f.r) {
                    continue;
                }
                key = d as i64;
            }
            st.sorted.push(EeAiUnitsSortEntry { key, id });
        }
        st.sorted.sort();
        let mut n = st.sorted.len() as i32;
        if f.limit >= 0 && n > f.limit {
            n = f.limit;
        }
        (n, st.memory.len() as i64)
    });
    charge(l, s, COST_CALL + mem_len * COST_SCAN + n as i64 * COST_RECORD / 3);
    l.create_table(n as c_int, 0);
    for k in 0..n as usize {
        let (id, r) = s.with(|st| {
            let id = st.sorted[k].id;
            (id, st.memory.get(&id).copied().unwrap_or_default())
        });
        l.create_table(0, 8);
        set_int(l, c"id", id);
        set_int(l, c"player", r.player);
        set_type_str(l, s, c"type", r.unit_type);
        set_int(l, c"x", r.x);
        set_int(l, c"y", r.y);
        set_int(l, c"hp", r.hp);
        set_int(l, c"seen", r.seen);
        set_bool(l, c"building", r.building != 0);
        l.raw_seti(-2, k as i64 + 1);
    }
    1
}

/// `ai.tile(x, y)`
fn lua_tile(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    charge(l, s, COST_TILE);
    let map = g.world.map();
    if !is_int(l, 1) || !is_int(l, 2) || map.is_none() {
        l.push_nil();
        return 1;
    }
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let tile = if x >= 0 && y >= 0 { map.and_then(|m| m.tile(x as i64, y as i64)) } else { None };
    let Some(tile) = tile else {
        l.push_nil();
        return 1;
    };
    let explored = g.tile_explored(&tile);
    l.create_table(0, 7);
    set_bool(l, c"explored", explored);
    set_bool(l, c"visible", g.tile_seen(&tile));
    // game ms since a unit of the player or an ally was near (0xffffffff: never); `ai.looked_ago`
    let looked = s.with(|st| st.looked_ago(x, y, now()));
    l.push_number(f64::from(looked));
    l.set_field(-2, c"looked");
    if explored {
        set_int(l, c"continent", continent(x, y, false) as i32);
        set_int(l, c"sea", continent(x, y, true) as i32);
        set_int(l, c"terrain", tile.terrain_type() as i32);
    }
    1
}

/// `ai.events()`: the events since the last call
fn lua_events(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let n = s.with(|st| st.events.len());
    charge(l, s, COST_CALL + n as i64 * COST_ID * 3);
    l.create_table(n as c_int, 0);
    for k in 0..n {
        let e = s.with(|st| st.events[k]);
        l.create_table(0, 6);
        set_str(l, c"kind", EVENT_NAMES[e.kind.clamp(0, 10) as usize]);
        set_int(l, c"unit", e.unit);
        set_int(l, c"time", e.time);
        match e.kind {
            EV_ATTACKED => {
                if e.other != 0 {
                    set_int(l, c"attacker", e.other);
                }
                set_int(l, c"player", e.unit_type);
                set_int(l, c"damage", e.amount);
            }
            EV_DIED | EV_CONVERTED => {
                if e.other != 0 {
                    set_int(l, c"killer", e.other);
                }
                if e.unit_type >= 0 {
                    set_type_str(l, s, c"type", e.unit_type);
                }
            }
            EV_ATTACK_PLAYER | EV_DEFEND_PLAYER => set_int(l, c"player", e.other),
            EV_FLARE => {
                set_int(l, c"player", e.other);
                set_int(l, c"x", e.unit_type);
                set_int(l, c"y", e.amount);
            }
            EV_SWAPPED => {
                set_int(l, c"new", e.other);
                set_type_str(l, s, c"type", e.unit_type);
            }
            _ => {
                if e.unit_type >= 0 {
                    set_type_str(l, s, c"type", e.unit_type);
                }
            }
        }
        l.raw_seti(-2, k as i64 + 1);
    }
    let dropped = s.with_mut(|st| {
        st.events.clear();
        st.attacked_at.clear();
        std::mem::replace(&mut st.dropped, 0)
    });
    if dropped > 0 {
        trace(me_ptr, c"next.events", &format!("dropped={dropped} (at most {MAX_EVENTS} between deliveries)"));
    }
    1
}

/// `ai.reach(x1, y1, x2, y2)`: both tiles on one land mass (a tile on none takes its nearest within 3)
fn lua_reach(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_TILE * 2);
    for i in 1..=4 {
        if !is_int(l, i) {
            l.push_boolean(false);
            return 1;
        }
    }
    let ca = area_near(int_at(l, 1), int_at(l, 2), false);
    let ok = ca != 0 && ca == area_near(int_at(l, 3), int_at(l, 4), false);
    l.push_boolean(ok);
    1
}

/// `ai.strength(ids)`: hit points x attack of the units the player may know of
fn lua_strength(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let n = s.with_mut(|st| {
        read_ids(l, 1, &mut st.ids);
        st.ids.len()
    });
    charge(l, s, COST_CALL + n as i64 * COST_FIELD);
    let mut sum: i64 = 0;
    for k in 0..n {
        let id = s.with(|st| st.ids[k]);
        if let Some(u) = g.known(s, id) {
            sum += strength(&u) as i64;
        }
    }
    l.push_integer(sum as i64);
    1
}

fn hold(l: LuaCtx<'_>, take_it: bool) -> i32 {
    game!(l, t, g, s);
    let work = !take_it && opt_bool(l, 2, c"gather", false);
    let _ = work;
    let n_ids = s.with_mut(|st| {
        read_ids(l, 1, &mut st.ids);
        st.ids.len()
    });
    charge(l, s, COST_CALL + n_ids as i64 * COST_ID);
    let mut n: i32 = 0;
    for k in 0..n_ids {
        let id = s.with(|st| st.ids[k]);
        let Some(c) = g.own(s, id) else { continue };
        if take_it {
            take(&g, s, &c);
        } else {
            release(&g, s, &c);
        }
        n += 1;
    }
    l.push_integer(n as i64);
    1
}

/// `ai.take(ids)`
fn lua_take(l: LuaCtx<'_>) -> i32 {
    hold(l, true)
}

/// `ai.release(ids)`
fn lua_release(l: LuaCtx<'_>) -> i32 {
    hold(l, false)
}

/// `ai.reflex{naval_flee, danger, militia, held, memory_ms}`
fn lua_reflex(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    let (nf, dg, ml, hd) = s.with(|st| (st.reflex_naval_flee, st.reflex_danger, st.reflex_militia, st.reflex_held));
    let nf = opt_bool(l, 1, c"naval_flee", nf);
    let dg = opt_bool(l, 1, c"danger", dg);
    let ml = opt_bool(l, 1, c"militia", ml);
    let hd = opt_bool(l, 1, c"held", hd);
    let mut ms: i32 = 0;
    let set_ms = opt_int(l, 1, c"memory_ms", &mut ms) && (0..=3_600_000).contains(&ms);
    s.with_mut(|st| {
        st.reflex_naval_flee = nf;
        st.reflex_danger = dg;
        st.reflex_militia = ml;
        st.reflex_held = hd;
        if set_ms {
            st.memory_ms = ms;
        }
    });
    0
}

/// `ai.config{memory_ms}` -> memory_ms (30 s to 30 minutes)
fn lua_config(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    let mut v: i32 = 0;
    let has = opt_int(l, 1, c"memory_ms", &mut v);
    let cur = s.with_mut(|st| {
        if has {
            st.memory_ms = v.clamp(30000, 1_800_000);
        }
        st.memory_ms as i64
    });
    l.push_integer(cur);
    1
}

/// The layer an optional string argument names (None: unknown)
fn layer_arg(l: LuaCtx<'_>, index: i32) -> Option<Layer> {
    match units_lua::layer_arg(l, index) {
        0 => Some(Layer::Threat),
        1 => Some(Layer::Lost),
        2 => Some(Layer::Influence),
        _ => None,
    }
}

/// `ai.danger(x, y[, layer])`
fn lua_danger(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_TILE);
    let layer = layer_arg(l, 3);
    match layer {
        Some(layer) if is_int(l, 1) && is_int(l, 2) => {
            let (x, y) = (int_at(l, 1), int_at(l, 2));
            l.push_integer(s.with(|st| st.layer_at(layer, x, y) as i64))
        }
        _ => l.push_integer(0),
    }
    1
}

/// `ai.danger_box(x1, y1, x2, y2[, layer])` -> the highest and the summed value of the cells over the box
fn lua_danger_box(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    let layer = layer_arg(l, 5);
    let empty = s.with(|st| st.danger_w <= 0 || layer.is_none_or(|y| st.layer(y).is_empty()));
    for i in 1..=4 {
        if !is_int(l, i) || empty {
            l.push_integer(0);
            l.push_integer(0);
            return 2;
        }
    }
    let Some(layer) = layer else { return 0 };
    let (x1, y1, x2, y2) = (int_at(l, 1), int_at(l, 2), int_at(l, 3), int_at(l, 4));
    let (max, sum, cells) = s.with(|st| st.danger_box(layer, x1, y1, x2, y2));
    charge(l, s, COST_CALL + cells as i64 * COST_SCAN);
    l.push_integer(max as i64);
    l.push_integer(sum as i64);
    2
}

/// `ai.mark(x, y, r, value, ms)`: the script's own danger (at most 64)
fn lua_mark(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    for i in 1..=5 {
        if !is_int(l, i) {
            l.push_boolean(false);
            return 1;
        }
    }
    let (r, ms) = (l.to_integer(3), l.to_integer(5));
    if s.with(|st| st.marks.len() >= 64) || !(0..=40).contains(&r) || ms <= 0 || ms > 3_600_000 {
        l.push_boolean(false);
        return 1;
    }
    let v = int_at(l, 4);
    let m = DangerMark {
        x: int_at(l, 1),
        y: int_at(l, 2),
        r: r as i32,
        value: v.clamp(0, 30000),
        until: now() + ms as i32,
    };
    s.with_mut(|st| st.mark(m));
    l.push_boolean(true);
    1
}

/// `EECPUnitsRouteArgs`: the tiles at 1-4 and the options at `opts` -> (x1, y1, x2, y2, avoid, avoid_lost, sea)
fn route_args(l: LuaCtx<'_>, opts: i32, g: &Game<'_>, s: StateRef) -> Option<[i32; 7]> {
    for i in 1..=4 {
        if !is_int(l, i) {
            return None;
        }
    }
    let (x1, y1, x2, y2) = (int_at(l, 1), int_at(l, 2), int_at(l, 3), int_at(l, 4));
    let mut avoid: i32 = 4;
    let mut avoid_lost: i32 = 0;
    opt_int(l, opts, c"avoid", &mut avoid);
    opt_int(l, opts, c"avoid_lost", &mut avoid_lost);
    let avoid = avoid.clamp(0, 100);
    let avoid_lost = avoid_lost.clamp(0, 100);
    let sea = opt_bool(l, opts, c"sea", false);
    let map = g.world.map()?;
    let ok = |x: i32, y: i32| x >= 0 && y >= 0 && map.tile(x as i64, y as i64).is_some();
    if !ok(x1, y1) || !ok(x2, y2) {
        return None;
    }
    if s.with(|st| st.danger_w <= 0) {
        s.with_taken(|st| danger_build(g, st));
    }
    Some([x1, y1, x2, y2, avoid, avoid_lost, sea as i32])
}

fn route(s: StateRef, a: &[i32; 7], avoid: i32, avoid_lost: i32) -> (bool, i32) {
    let sea = a[6] != 0;
    let area = area_near(a[0], a[1], sea);
    if area == 0 || area_near(a[2], a[3], sea) != area {
        return (false, 0);
    }
    s.with_taken(|st| st.cell_route(a[0], a[1], a[2], a[3], avoid, avoid_lost, |cx, cy| cell_open(cx, cy, sea, area)))
}

/// `ai.route(x1, y1, x2, y2, {avoid, avoid_lost, sea})` -> waypoints and the cost; nil: no way
fn lua_route(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let Some(a) = route_args(l, 5, &g, s) else { return 0 };
    charge(l, s, 5000);
    let (found, expanded) = route(s, &a, a[4], a[5]);
    charge(l, s, expanded as i64 * 10);
    if !found {
        return 0;
    }
    let (w, goal, n) = s.with_mut(|st| {
        let w = st.danger_w;
        let goal = *st.ids.last().unwrap_or(&0);
        st.route_corners();
        (w, goal, st.ids2.len())
    });
    l.create_table(n as c_int + 1, 0);
    for k in 0..=n {
        l.create_table(2, 0);
        let (x, y) = if k < n {
            let cell = s.with(|st| st.ids2[k]);
            ((cell % w) * DANGER_CELL + DANGER_CELL / 2, (cell / w) * DANGER_CELL + DANGER_CELL / 2)
        } else {
            (a[2], a[3])
        };
        l.push_integer(x as i64);
        l.raw_seti(-2, 1);
        l.push_integer(y as i64);
        l.raw_seti(-2, 2);
        l.raw_seti(-2, k as i64 + 1);
    }
    let cost = s.with(|st| st.g[goal as usize] as i64);
    l.push_integer(cost);
    2
}

/// `ai.path_len(x1, y1, x2, y2, {sea})` -> the way's length in tiles over the cells (no danger), nil: none
fn lua_path_len(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let Some(a) = route_args(l, 5, &g, s) else { return 0 };
    charge(l, s, 2000);
    let (found, expanded) = route(s, &a, 0, 0);
    charge(l, s, expanded as i64 * 10);
    if !found {
        return 0;
    }
    let cost = s.with(|st| st.g[*st.ids.last().unwrap_or(&0) as usize]);
    let len = cost * DANGER_CELL / 10;
    let dx = (a[0] - a[2]).abs();
    let dy = (a[1] - a[3]).abs();
    let straight = dx.max(dy);
    l.push_integer((if len < straight { straight } else { len }) as i64);
    1
}

/// `ai.gatherers()` -> {[resource id] = n}: the own living citizens and boats whose gather goal is that resource
fn lua_gatherers(l: LuaCtx<'_>) -> i32 {
    game!(l, t, g, s);
    let mut counts: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    let mut tested: i64 = 0;
    for u in g.me.units() {
        tested += 1;
        let Some(c) = u.complex_unit() else { continue };
        let k = category(&c);
        if !(u.hit_points() > 0) || !(k == CAT_LAND_CITIZEN || k == CAT_NAVAL_CITIZEN) {
            continue;
        }
        let id = host(EE_AI_UNITS_HOST_GATHER_TARGET, g.me_ptr, c.handle() as i64, 0, 0) as i32;
        if id != 0 {
            *counts.entry(id).or_insert(0) += 1;
        }
    }
    // (the map is a local: a charge over the budget leaks its nodes once, as no Lua error is expected here)
    let len = counts.len();
    let pairs: Vec<(i32, i32)> = counts.into_iter().collect();
    s.with_mut(|st| {
        st.sorted.clear();
        st.sorted.extend(pairs.iter().map(|&(id, n)| EeAiUnitsSortEntry { key: n as i64, id }));
    });
    drop(pairs);
    charge(l, s, COST_CALL + tested * COST_SCAN + len as i64 * COST_ID);
    l.create_table(0, len as c_int);
    for k in 0..len {
        let e = s.with(|st| st.sorted[k]);
        l.push_integer(e.key as i64);
        l.raw_seti(-2, e.id as i64);
    }
    1
}

// ---------------------------------------------------------------------------------------------------------------
// The commands: a human's messages run on the computer player's selection (AI_LUA_UNITS §3)

/// The selection (`mActiveGroup`) cleared (0: the player has none).
pub const EE_AI_UNITS_HOST_SELECT_BEGIN: i32 = 30;
/// The complex unit `a` added to the selection.
pub const EE_AI_UNITS_HOST_SELECT_ADD: i32 = 31;
/// The message `out` (an `EeAiUnitsMessage`) run (its mode says how).
pub const EE_AI_UNITS_HOST_EXEC: i32 = 32;
/// `EECPNextTechByName(a)` (a NUL-terminated name).
pub const EE_AI_UNITS_HOST_TECH_BY_NAME: i32 = 33;
/// `player->EEPlayer::CanProduce(a, 0x20, 1, true, 3, NULL)`.
pub const EE_AI_UNITS_HOST_CAN_PRODUCE: i32 = 34;
/// `EECanPlaceOnTile(player, a, b, c, false, 1)`.
pub const EE_AI_UNITS_HOST_CAN_PLACE: i32 = 35;
/// The class `a`'s `IsTransport()`.
pub const EE_AI_UNITS_HOST_IS_TRANSPORT: i32 = 36;
/// `a` indexes a behaviour of `EEUnitBehavior::sTable` (in range, not NULL).
pub const EE_AI_UNITS_HOST_BEHAVIOR_OK: i32 = 37;
/// `player->mTechnologies->Get(a) != NULL`.
pub const EE_AI_UNITS_HOST_HAS_NODE: i32 = 38;
/// The class `a`'s `IsLandBuilding()`.
pub const EE_AI_UNITS_HOST_LAND_BUILDING: i32 = 39;

/// `EEMRecord`'s members as a command sends them: an integer (`kind` 0), a float (1) or a point (2: `x`, `y`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsMsgValue {
    pub kind: i32,
    pub i: i64,
    pub x: f32,
    pub y: f32,
}

/// A command's message (`EE_AI_UNITS_HOST_EXEC`): `message` one of `EE_AI_UNITS_MSG_*`, `mode` 0 run on the
/// selection under the borrowed slot (`EECPUnitsRun`), 1 run as it is (`Execute`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsMessage {
    pub message: i32,
    pub mode: i32,
    pub count: i32,
    pub values: [EeAiUnitsMsgValue; 8],
}

pub const EE_AI_UNITS_MSG_PATH_TO: i32 = 1;
pub const EE_AI_UNITS_MSG_ATTACK_UNIT: i32 = 2;
pub const EE_AI_UNITS_MSG_ATTACK_GROUND: i32 = 3;
pub const EE_AI_UNITS_MSG_GATHER: i32 = 4;
pub const EE_AI_UNITS_MSG_BUILD: i32 = 5;
pub const EE_AI_UNITS_MSG_REPAIR: i32 = 6;
pub const EE_AI_UNITS_MSG_LOAD_GARRISON: i32 = 7;
pub const EE_AI_UNITS_MSG_LOAD_TRANSPORT: i32 = 8;
pub const EE_AI_UNITS_MSG_UNLOAD: i32 = 9;
pub const EE_AI_UNITS_MSG_RESEARCH: i32 = 10;
pub const EE_AI_UNITS_MSG_BEHAVIOR: i32 = 11;
pub const EE_AI_UNITS_MSG_STOP: i32 = 12;
pub const EE_AI_UNITS_MSG_EXPLORE: i32 = 13;
pub const EE_AI_UNITS_MSG_KILL: i32 = 14;
pub const EE_AI_UNITS_MSG_HEAL: i32 = 15;
pub const EE_AI_UNITS_MSG_RALLY: i32 = 16;
pub const EE_AI_UNITS_MSG_REMOVE_TECH: i32 = 17;
pub const EE_AI_UNITS_MSG_FORMATION: i32 = 18;
pub const EE_AI_UNITS_MSG_PACK: i32 = 19;
pub const EE_AI_UNITS_MSG_DROPOFF: i32 = 20;
pub const EE_AI_UNITS_MSG_REPLANT: i32 = 21;
pub const EE_AI_UNITS_MSG_SMART_FARMERS: i32 = 22;
pub const EE_AI_UNITS_MSG_CAST: i32 = 23;
pub const EE_AI_UNITS_MSG_PATROL_POINT: i32 = 24;
pub const EE_AI_UNITS_MSG_LOCK: i32 = 25;
/// The airport messages (EEMSetAirportCommand, EEMReturnToBase, EEMScrambleAircraft, EEMClearAirportCommands) and
/// the resign.
pub const EE_AI_UNITS_MSG_SET_AIRPORT_COMMAND: i32 = 31;
pub const EE_AI_UNITS_MSG_RETURN_TO_BASE: i32 = 32;
pub const EE_AI_UNITS_MSG_SCRAMBLE: i32 = 33;
pub const EE_AI_UNITS_MSG_RESIGN: i32 = 34;
pub const EE_AI_UNITS_MSG_CLEAR_AIRPORT_COMMANDS: i32 = 35;

enum V {
    I(i64),
    F(f32),
    P(f32, f32),
}

fn message(id: i32, mode: i32, values: &[V]) -> EeAiUnitsMessage {
    let mut m = EeAiUnitsMessage { message: id, mode, count: values.len() as i32, ..Default::default() };
    for (k, v) in values.iter().enumerate() {
        m.values[k] = match *v {
            V::I(i) => EeAiUnitsMsgValue { kind: 0, i, ..Default::default() },
            V::F(f) => EeAiUnitsMsgValue { kind: 1, x: f, ..Default::default() },
            V::P(x, y) => EeAiUnitsMsgValue { kind: 2, x, y, ..Default::default() },
        };
    }
    m
}

// the refusal reasons (`CmdReason`; units_lua.rs REASON_NAMES)
const OK: i32 = 0;
const BAD_ARGUMENT: i32 = 1;
const NOT_OWN: i32 = 2;
const NOT_SEEN: i32 = 3;
const UNEXPLORED: i32 = 4;
const CANNOT_PLACE: i32 = 5;
const CANNOT_AFFORD: i32 = 6;
const CANNOT_DO: i32 = 7;
const LIMIT: i32 = 8;
const REASON_TEXT: [&str; 11] = [
    "none",
    "bad_argument",
    "not_own",
    "not_seen",
    "unexplored",
    "cannot_place",
    "cannot_afford",
    "cannot_do",
    "limit",
    "full",
    "not_in_epoch",
];
const COST_COMMAND: i64 = 300;
const COST_ORDERED: i64 = 100;
const FAMILY_ICBM: u64 = 0x37;
const TYPE_GRANARY: u64 = 0x34;
const TYPE_GRANARY_IMPROVED: u64 = 0x2ba;

fn result(l: LuaCtx<'_>, reason: i32, count: i32, id: i32) -> i32 {
    units_lua::push_result(l, reason, (count, id))
}

fn stats_velocity(c: &UnitView<'_>) -> Option<f32> {
    c.stats().map(|s| s.upgrade().fields.mMaxVelocity)
}

/// `EECPUnitsMobile`
fn mobile(c: &UnitView<'_>) -> bool {
    !c.class().is_some_and(|k| is_building(&k)) && stats_velocity(c).is_some_and(|v| v > 0.0)
}

/// `EECPUnitsCanAttack`: mobile or armed, or a missile base holding its ICBM
fn can_attack(g: &Game<'_>, c: &UnitView<'_>) -> bool {
    if mobile(c) || armed(c) {
        return true;
    }
    (0..c.cargo_len())
        .any(|i| g.unit(c.cargo_handle(i)).and_then(|k| k.class()).is_some_and(|k| k.family() == FAMILY_ICBM))
}

fn citizen(c: &UnitView<'_>) -> bool {
    let k = category(c);
    k == CAT_LAND_CITIZEN || k == CAT_NAVAL_CITIZEN
}

fn built_building(c: &UnitView<'_>) -> bool {
    c.class().is_some_and(|k| is_building(&k)) && c.is_built()
}

fn gate_piece(c: &UnitView<'_>) -> bool {
    use crate::units::kinds::{EE_CLASS_KIND_GATE, EE_UNIT_CLASS_KINDS};
    c.class()
        .is_some_and(|k| k.category() < 256 && EE_UNIT_CLASS_KINDS[k.category() as usize] & EE_CLASS_KIND_GATE != 0)
}

#[derive(Clone, Copy)]
enum Test {
    Any,
    Mobile,
    CanAttack,
    Citizen,
    Building,
    Gate,
}

fn passes_test(g: &Game<'_>, c: &UnitView<'_>, t: Test) -> bool {
    match t {
        Test::Any => true,
        Test::Mobile => mobile(c),
        Test::CanAttack => can_attack(g, c),
        Test::Citizen => citizen(c),
        Test::Building => built_building(c),
        Test::Gate => gate_piece(c),
    }
}

/// `EECPUnitsOwnUnits`: `ids` -> `ids2`, the player's own living units on the map (or inside, with `inside`)
/// that pass the test -> the first reason one failed
fn own_units(g: &Game<'_>, s: StateRef, inside: bool, test: Test) -> i32 {
    let n = s.with_mut(|st| {
        st.ids2.clear();
        st.ids.len()
    });
    let mut reason = OK;
    for k in 0..n {
        let id = s.with(|st| st.ids[k]);
        let Some(c) = g.own(s, id).filter(|c| !is_projectile(c)) else {
            if reason == OK {
                reason = NOT_OWN;
            }
            continue;
        };
        let disabled: bool = c.complex_fields().mIsDisabled;
        if disabled || (!inside && (c.container_handle() != 0 || c.tile_xy().0 == NO_TILE)) || !passes_test(g, &c, test)
        {
            if reason == OK {
                reason = CANNOT_DO;
            }
            continue;
        }
        let cid = c.id() as i32;
        s.with_mut(|st| {
            if !st.ids2.contains(&cid) {
                st.ids2.push(cid);
            }
        });
    }
    reason
}

/// `EECPUnitsTraceCmd`: the `next.cmd` line (the FNV-1a of the units' ids)
fn trace_cmd(g: &Game<'_>, s: StateRef, verb: &str, reason: i32, count: i32, a: i32, b: i32) {
    if !crate::ai::personality::trace_on() {
        return;
    }
    let (hash, first) = s.with(|st| {
        let mut hash: u32 = 2166136261;
        for &id in &st.ids2 {
            hash = (hash ^ id as u32).wrapping_mul(16777619);
        }
        (hash, st.ids2.first().copied().unwrap_or(0))
    });
    let text = format!(
        "{verb} n={count} a={a} b={b} ids={:08x} first={} result={} reason={}",
        hash as u64 & 0xffff_ffff,
        first,
        if reason == OK { "ok" } else { "refused" },
        REASON_TEXT[reason as usize]
    );
    trace(g.me_ptr, c"next.cmd", &text);
}

/// `EECPUnitsRun`: the message run for the player on the units of `ids2` (the selection), which it takes
fn run(g: &Game<'_>, s: StateRef, m: &EeAiUnitsMessage, take_them: bool) {
    if host(EE_AI_UNITS_HOST_SELECT_BEGIN, g.me_ptr, 0, 0, 0) == 0 {
        return;
    }
    let n = s.with(|st| st.ids2.len());
    for k in 0..n {
        let id = s.with(|st| st.ids2[k]);
        let c = g.own(s, id);
        if let Some(c) = c {
            host(EE_AI_UNITS_HOST_SELECT_ADD, g.me_ptr, c.handle() as i64, 0, 0);
            if take_them {
                take(g, s, &c);
            }
        }
    }
    let m = *m;
    case_ops::exec(g.me_ptr.as_ptr(), &m);
}

fn exec_plain(g: &Game<'_>, m: &EeAiUnitsMessage) {
    let mut m = *m;
    m.mode = 1;
    case_ops::exec(g.me_ptr.as_ptr(), &m);
}

/// `EECPUnitsBegin`: the ids at 1, the charge, the own units -> Some(the result's count) when refused
fn begin(l: LuaCtx<'_>, g: &Game<'_>, s: StateRef, inside: bool, test: Test, verb: &str) -> Option<i32> {
    begin_at(l, g, s, 1, inside, test, verb)
}

/// `EECPUnitsBegin` with the ids at argument `at` (the airport verbs take their verb first)
fn begin_at(l: LuaCtx<'_>, g: &Game<'_>, s: StateRef, at: i32, inside: bool, test: Test, verb: &str) -> Option<i32> {
    let ids_count = s.with_mut(|st| {
        read_ids(l, at, &mut st.ids);
        st.ids.len() as i64
    });
    charge(l, s, COST_COMMAND + ids_count * COST_ORDERED);
    let reason = own_units(g, s, inside, test);
    let ids2_len = s.with(|st| st.ids2.len() as i32);
    if ids2_len == 0 {
        let r = if reason == OK { BAD_ARGUMENT } else { reason };
        trace_cmd(g, s, verb, r, 0, 0, 0);
        return Some(result(l, r, 0, 0));
    }
    let t_now = now();
    if !s.with_mut(|st| st.within_limits(ids2_len, t_now)) {
        trace_cmd(g, s, verb, LIMIT, 0, 0, 0);
        return Some(result(l, LIMIT, 0, 0));
    }
    None
}

fn tile_ok(g: &Game<'_>, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && g.world.map().is_some_and(|m| m.tile(x as i64, y as i64).is_some())
}

fn xy_arg(l: LuaCtx<'_>, g: &Game<'_>, i: i32) -> Option<(i32, i32)> {
    if !is_int(l, i) || !is_int(l, i + 1) || !tile_ok(g, int_at(l, i), int_at(l, i + 1)) {
        return None;
    }
    Some((int_at(l, i), int_at(l, i + 1)))
}

fn ids_len(s: StateRef) -> i32 {
    s.with(|st| st.ids2.len() as i32)
}

fn first_id(s: StateRef) -> i64 {
    s.with(|st| st.ids2[0] as i64)
}

/// The forwarded id at `i` (0: not an integer)
fn forwarded_arg(l: LuaCtx<'_>, s: StateRef, i: i32) -> i32 {
    if is_int(l, i) {
        let raw = int_at(l, i);
        s.with(|st| st.forward_id(raw))
    } else {
        0
    }
}

macro_rules! command {
    ($l:ident, $g:ident, $s:ident, $inside:expr, $test:expr, $verb:expr) => {
        let me_ptr = me_of($l);
        let $s = StateRef::of(me_ptr);
        let t = read_token();
        let Some($g) = Game::new(&t, me_ptr) else {
            return result($l, BAD_ARGUMENT, 0, 0);
        };
        if let Some(r) = begin($l, &$g, $s, $inside, $test, $verb) {
            return r;
        }
    };
}

/// The usual end: the trace line, then ok with the units' count
fn done(l: LuaCtx<'_>, g: &Game<'_>, s: StateRef, verb: &str, a: i32, b: i32) -> i32 {
    let n = ids_len(s);
    trace_cmd(g, s, verb, OK, n, a, b);
    result(l, OK, n, 0)
}

/// `ai.move(ids, x, y, {queue, forced, formation})`
fn lua_move(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Mobile, "move");
    let Some((x, y)) = xy_arg(l, &g, 2) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let queue = opt_bool(l, 4, c"queue", false);
    let forced = opt_bool(l, 4, c"forced", false);
    let formation = opt_bool(l, 4, c"formation", false);
    let m = message(
        EE_AI_UNITS_MSG_PATH_TO,
        0,
        &[
            V::F(0.0),
            V::F(x as f32 + 0.5),
            V::F(y as f32 + 0.5),
            V::I(forced as i64),
            V::I(0),
            V::I(queue as i64),
            V::I(formation as i64),
        ],
    );
    run(&g, s, &m, true);
    done(l, &g, s, "move", x, y)
}

/// `ai.attack(ids, target, {queue})`: the target seen now, or a building the player remembers
fn lua_attack(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::CanAttack, "attack");
    let id = forwarded_arg(l, s, 2);
    let Some(target) = g.alive(id) else { return result(l, BAD_ARGUMENT, 0, 0) };
    if let Some(p) = target.player() {
        if p.handle() == g.me.handle() || (p.handle() != g.gaia() && g.is_ally(&p)) {
            return result(l, BAD_ARGUMENT, 0, 0);
        }
    }
    let known = g.seen(&target) || s.with(|st| st.memory.get(&id).is_some_and(|r| r.building != 0));
    if !known {
        trace_cmd(&g, s, "attack", NOT_SEEN, 0, id, 0);
        return result(l, NOT_SEEN, 0, 0);
    }
    let queue = opt_bool(l, 3, c"queue", false);
    run(&g, s, &message(EE_AI_UNITS_MSG_ATTACK_UNIT, 0, &[V::I(id as i64), V::I(queue as i64), V::I(0)]), true);
    done(l, &g, s, "attack", id, 0)
}

/// `ai.attack_ground(ids, x, y)`
fn lua_attack_ground(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::CanAttack, "attack_ground");
    let Some((x, y)) = xy_arg(l, &g, 2) else { return result(l, BAD_ARGUMENT, 0, 0) };
    run(&g, s, &message(EE_AI_UNITS_MSG_ATTACK_GROUND, 0, &[V::F(x as f32 + 0.5), V::F(y as f32 + 0.5)]), true);
    done(l, &g, s, "attack_ground", x, y)
}

/// `ai.gather(ids, resource, {queue})`: a resource on an explored tile with some left
fn lua_gather(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Citizen, "gather");
    let id = if is_int(l, 2) { int_at(l, 2) } else { 0 };
    let target = if id > 0 { g.unit(unit_handle(id)) } else { None };
    let Some(target) = target.filter(|t| t.valid() && t.resource_amount() > 0) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    if !g.explored(&target) {
        trace_cmd(&g, s, "gather", UNEXPLORED, 0, id, 0);
        return result(l, UNEXPLORED, 0, 0);
    }
    let queue = opt_bool(l, 3, c"queue", false);
    run(&g, s, &message(EE_AI_UNITS_MSG_GATHER, 0, &[V::I(id as i64), V::I(queue as i64)]), true);
    done(l, &g, s, "gather", id, 0)
}

/// `EECPUnitsNewBuilding`: the newest own building of a class whose tile is (x, y), else the first such pending
/// foundation (0: none)
fn new_building(g: &Game<'_>, unit_type: i32, x: i32, y: i32, above: i32) -> i32 {
    let mut best: i32 = 0;
    for u in g.me.units() {
        let (ux, uy) = u.tile_xy();
        let id = u.id() as i32;
        if u.class().map_or(-1, |c| c.unit_type() as i32) == unit_type
            && ux == x as i64
            && uy == y as i64
            && id > above
            && id > best
        {
            best = id;
        }
    }
    let mut k = 0;
    while best == 0 && k < g.me.pending_units_len() {
        // GetPendingUnit: NULL past the end, which ends the scan
        let Some(u) = g.unit(g.me.pending_unit_handle(k)) else { break };
        let (ux, uy) = u.tile_xy();
        if u.class().is_some_and(|c| c.unit_type() as i32 == unit_type) && ux == x as i64 && uy == y as i64 {
            best = u.id() as i32;
        }
        k += 1;
    }
    best
}

fn class_arg(l: LuaCtx<'_>, i: i32) -> i32 {
    units_lua::class_arg(l, i, class_by_name)
}

fn class_at<'t>(g: &Game<'t>, t: i32) -> Option<ClassView<'t>> {
    if t < 0 || t as usize >= ClassView::count(g.t) {
        return None;
    }
    ClassView::by_index(g.t, t as usize)
}

/// `ai.build(ids, type, x, y, {queue})` -> ..., the foundation's id: the citizens build it (it is the script's)
fn lua_build(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Citizen, "build");
    let unit_type = class_arg(l, 2);
    let class = class_at(&g, unit_type)
        .filter(|c| is_building(c) || host(EE_AI_UNITS_HOST_LAND_BUILDING, g.me_ptr, c.handle() as i64, 0, 0) != 0);
    let Some(class) = class.filter(|_| is_int(l, 3) && is_int(l, 4)) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let (x, y) = (int_at(l, 3), int_at(l, 4));
    let tech = class.technology();
    if host(EE_AI_UNITS_HOST_CAN_PRODUCE, g.me_ptr, tech, 0, 0) == 0 {
        trace_cmd(&g, s, "build", CANNOT_AFFORD, 0, unit_type, x);
        return result(l, CANNOT_AFFORD, 0, 0);
    }
    if host(EE_AI_UNITS_HOST_CAN_PLACE, g.me_ptr, unit_type as i64, x as i64, y as i64) == 0 {
        trace_cmd(&g, s, "build", CANNOT_PLACE, 0, unit_type, x);
        return result(l, CANNOT_PLACE, 0, 0);
    }
    let before = g.me.units().map(|u| u.id() as i32).fold(0, |m, id| if id > m { id } else { m });
    let queue = opt_bool(l, 5, c"queue", false);
    run(&g, s, &message(EE_AI_UNITS_MSG_BUILD, 0, &[V::P(x as f32, y as f32), V::I(tech), V::I(queue as i64)]), true);
    let new = new_building(&g, unit_type, x, y, before);
    if new != 0 {
        if let Some(c) = g.own(s, new) {
            take(&g, s, &c);
        }
    }
    let n = ids_len(s);
    let reason = if new != 0 { OK } else { CANNOT_PLACE };
    trace_cmd(&g, s, "build", reason, n, unit_type, new);
    result(l, reason, if new != 0 { n } else { 0 }, new)
}

/// `ai.can_unload(container, x, y)`: whether the transport may unload at that tile now (a space transport only at a
/// land linked to its space region; a naval one at its own water's shore).
fn lua_can_unload(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) || !is_int(l, 3) {
        l.push_boolean(false);
        return 1;
    }
    let id = int_at(l, 1);
    let x = int_at(l, 2);
    let y = int_at(l, 3);
    l.push_boolean(host(EE_AI_UNITS_HOST_CAN_UNLOAD, me_ptr, id as i64, x as i64, y as i64) != 0);
    1
}

/// `ai.repair(ids, target)` and `ai.heal(ids, target)`: an own or allied unit
fn repair_heal(l: LuaCtx<'_>, heal: bool) -> i32 {
    let verb = if heal { "heal" } else { "repair" };
    command!(l, g, s, false, if heal { Test::Any } else { Test::Citizen }, verb);
    let id = forwarded_arg(l, s, 2);
    if !g.alive(id).and_then(|t| t.player()).is_some_and(|p| g.is_ally(&p)) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let m = if heal {
        message(EE_AI_UNITS_MSG_HEAL, 0, &[V::I(id as i64)])
    } else {
        let queue = opt_bool(l, 3, c"queue", false);
        message(EE_AI_UNITS_MSG_REPAIR, 0, &[V::I(id as i64), V::I(queue as i64)])
    };
    run(&g, s, &m, true);
    done(l, &g, s, verb, id, 0)
}

/// `ai.repair(ids, target)`
fn lua_repair(l: LuaCtx<'_>) -> i32 {
    repair_heal(l, false)
}

/// `ai.heal(ids, target)`
fn lua_heal(l: LuaCtx<'_>) -> i32 {
    repair_heal(l, true)
}

/// `ai.garrison(ids, building)` / `ai.load(ids, transport)`
fn load_into(l: LuaCtx<'_>, garrison: bool) -> i32 {
    let verb = if garrison { "garrison" } else { "load" };
    command!(l, g, s, false, Test::Any, verb);
    let id = forwarded_arg(l, s, 2);
    let into = g.own(s, id).filter(|c| match c.class() {
        Some(k) if garrison => k.unit_class().fields.mGarrisonCapacity > 0,
        Some(k) => host(EE_AI_UNITS_HOST_IS_TRANSPORT, g.me_ptr, k.handle() as i64, 0, 0) != 0,
        None => false,
    });
    let Some(into) = into else { return result(l, BAD_ARGUMENT, 0, 0) };
    s.with_mut(|st| st.ids2.retain(|&k| k != id));
    let before = into.cargo_len() as i32;
    let kind = if garrison { EE_AI_UNITS_MSG_LOAD_GARRISON } else { EE_AI_UNITS_MSG_LOAD_TRANSPORT };
    run(&g, s, &message(kind, 0, &[V::I(id as i64), V::I(-1), V::I(0)]), true);
    take(&g, s, &into);
    done(l, &g, s, verb, id, before)
}

/// `ai.garrison(ids, building)`
fn lua_garrison(l: LuaCtx<'_>) -> i32 {
    load_into(l, true)
}

/// `ai.load(ids, transport)`
fn lua_load(l: LuaCtx<'_>) -> i32 {
    load_into(l, false)
}

/// `ai.unload(containers, x, y)`
fn lua_unload(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Any, "unload");
    let Some((x, y)) = xy_arg(l, &g, 2) else { return result(l, BAD_ARGUMENT, 0, 0) };
    run(&g, s, &message(EE_AI_UNITS_MSG_UNLOAD, 0, &[V::I(first_id(s)), V::I(x as i64), V::I(y as i64)]), true);
    done(l, &g, s, "unload", x, y)
}

fn queued_at(g: &Game<'_>, s: StateRef) -> i32 {
    let mut n: i32 = 0;
    let len = s.with(|st| st.ids2.len());
    for k in 0..len {
        let id = s.with(|st| st.ids2[k]);
        if let Some(c) = g.own(s, id) {
            n += c.build_queue_len() as i32 + (c.current_research() != NO_RESEARCH) as i32;
        }
    }
    n
}

fn tech_by_name(l: LuaCtx<'_>, i: i32) -> i32 {
    l.to_cstr(i).map_or(-1, |s| crate::ai::names_db::tech_by_name(s.to_bytes()) as i32)
}

/// `ai.train(buildings, type, n)` / `ai.research(buildings, tech)`: the queue of the least busy of the buildings
fn queue(l: LuaCtx<'_>, train: bool) -> i32 {
    let verb = if train { "train" } else { "research" };
    command!(l, g, s, false, Test::Building, verb);
    let mut tech: i32 = -1;
    if train {
        if let Some(c) = class_at(&g, class_arg(l, 2)) {
            tech = c.technology() as i32;
        }
    } else if l.type_of(2) == LUA_TSTRING {
        tech = tech_by_name(l, 2);
    } else if is_int(l, 2) {
        tech = int_at(l, 2);
    }
    let n = if is_int(l, 3) { int_at(l, 3) } else { 1 };
    if tech < 0 || !(1..=5).contains(&n) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    // one building of the same type at a time: the message queues at the selected buildings of the clicked one's type
    let first_raw = s.with(|st| st.ids2[0]);
    let first = g.own(s, first_raw).map_or(0, |c| c.id() as i64);
    let before = queued_at(&g, s);
    for _ in 0..n {
        run(&g, s, &message(EE_AI_UNITS_MSG_RESEARCH, 0, &[V::I(first), V::I(tech as i64), V::I(0)]), false);
    }
    let queued = queued_at(&g, s) - before;
    let reason = if queued > 0 { OK } else { CANNOT_AFFORD };
    trace_cmd(&g, s, verb, reason, queued, tech, n);
    result(l, reason, queued.max(0), 0)
}

/// `ai.train(buildings, type, n)`
fn lua_train(l: LuaCtx<'_>) -> i32 {
    queue(l, true)
}

/// `ai.research(buildings, tech)`
fn lua_research(l: LuaCtx<'_>) -> i32 {
    queue(l, false)
}

/// `ai.stance(ids, n)`: the behaviour table's index
fn lua_stance(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Any, "stance");
    if !is_int(l, 2) || l.to_integer(2) < 0 || host(EE_AI_UNITS_HOST_BEHAVIOR_OK, g.me_ptr, l.to_integer(2), 0, 0) == 0
    {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let n = int_at(l, 2);
    run(&g, s, &message(EE_AI_UNITS_MSG_BEHAVIOR, 0, &[V::I(n as i64)]), true);
    done(l, &g, s, "stance", n, 0)
}

/// `ai.stop(ids)`, `ai.explore(ids)`, `ai.delete(ids)`
fn plain(l: LuaCtx<'_>, verb: &'static str) -> i32 {
    let (inside, test, msg, take_them) = match verb {
        "stop" => (false, Test::Any, EE_AI_UNITS_MSG_STOP, true),
        "explore" => (false, Test::Mobile, EE_AI_UNITS_MSG_EXPLORE, true),
        _ => (true, Test::Any, EE_AI_UNITS_MSG_KILL, false),
    };
    command!(l, g, s, inside, test, verb);
    let m = if msg == EE_AI_UNITS_MSG_KILL { message(msg, 0, &[V::I(1)]) } else { message(msg, 0, &[]) };
    run(&g, s, &m, take_them);
    done(l, &g, s, verb, 0, 0)
}

/// `ai.stop(ids)`
fn lua_stop(l: LuaCtx<'_>) -> i32 {
    plain(l, "stop")
}

/// `ai.explore(ids)`
fn lua_explore(l: LuaCtx<'_>) -> i32 {
    plain(l, "explore")
}

/// `ai.delete(ids)`
fn lua_delete(l: LuaCtx<'_>) -> i32 {
    plain(l, "delete")
}

/// A target argument at `i`: (x, y) at i, i + 1, or a unit the player may know of -> (target, x, y); Err: the
/// refusal (bad_argument, not_seen)
fn place_or_unit(l: LuaCtx<'_>, g: &Game<'_>, s: StateRef, i: i32, check_tile: bool) -> Result<(i32, i32, i32), i32> {
    if is_int(l, i) && is_int(l, i + 1) {
        let (x, y) = (int_at(l, i), int_at(l, i + 1));
        if check_tile && !tile_ok(g, x, y) {
            return Err(BAD_ARGUMENT);
        }
        return Ok((-1, x, y));
    }
    if is_int(l, i) {
        let raw = int_at(l, i);
        let Some(u) = g.known(s, raw) else { return Err(NOT_SEEN) };
        let (x, y) = u.tile_xy();
        return Ok((u.id() as i32, x as i32, y as i32));
    }
    Err(BAD_ARGUMENT)
}

/// `ai.rally(buildings, x, y)` or `ai.rally(buildings, target)`
fn lua_rally(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Building, "rally");
    let (target, x, y) = match place_or_unit(l, &g, s, 2, true) {
        Ok(v) => v,
        Err(r) => return result(l, r, 0, 0),
    };
    // the message sets the rally of the selected buildings of the named one's type
    let n = ids_len(s);
    let m = message(
        EE_AI_UNITS_MSG_RALLY,
        0,
        &[V::P(x as f32 + 0.5, y as f32 + 0.5), V::I(target as i64), V::I(first_id(s)), V::I(0)],
    );
    run(&g, s, &m, false);
    trace_cmd(&g, s, "rally", OK, n, x, y);
    result(l, OK, n, 0)
}

/// `ai.cancel(buildings, type or tech)`: one of it out of their queues
fn lua_cancel(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Building, "cancel");
    let mut tech: i32 = -1;
    if l.type_of(2) == LUA_TSTRING {
        tech = match class_at(&g, class_arg(l, 2)) {
            Some(c) => c.technology() as i32,
            None => tech_by_name(l, 2),
        };
    } else if is_int(l, 2) {
        tech = int_at(l, 2);
    }
    if tech < 0 {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let m = message(EE_AI_UNITS_MSG_REMOVE_TECH, 0, &[V::I(first_id(s)), V::I(tech as i64), V::I(0), V::I(0)]);
    run(&g, s, &m, false);
    done(l, &g, s, "cancel", tech, 0)
}

/// `ai.formation(ids, kind)`
fn lua_formation(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Mobile, "formation");
    if !is_int(l, 2) || !(0..=16).contains(&l.to_integer(2)) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let k = int_at(l, 2);
    run(&g, s, &message(EE_AI_UNITS_MSG_FORMATION, 0, &[V::I(k as i64), V::I(1)]), true);
    done(l, &g, s, "formation", k, 0)
}

/// `ai.pack(ids, on)` and `ai.lock(ids, on)`
fn switch(l: LuaCtx<'_>, lock: bool) -> i32 {
    let verb = if lock { "lock" } else { "pack" };
    command!(l, g, s, false, if lock { Test::Gate } else { Test::Any }, verb);
    let on = l.to_boolean(2);
    let msg = if lock { EE_AI_UNITS_MSG_LOCK } else { EE_AI_UNITS_MSG_PACK };
    run(&g, s, &message(msg, 0, &[V::I(on as i64)]), !lock);
    done(l, &g, s, verb, l.to_boolean(2) as i32, 0)
}

/// `ai.pack(ids, on)`
fn lua_pack(l: LuaCtx<'_>) -> i32 {
    switch(l, false)
}

/// `ai.lock(ids, on)`
fn lua_lock(l: LuaCtx<'_>) -> i32 {
    switch(l, true)
}

/// `ai.air(verb, ...)`: the airport messages (`EEMSetAirportCommand`, `EEMReturnToBase`, `EEMScrambleAircraft`,
/// `EEMClearAirportCommands`) as a player sends them:
///
/// - `ai.air("rebase", ids, base [, keep])`: each of the aircraft in the air gets `base` as its home and turns for it
///   (its sortie kept when `keep`);
/// - `ai.air("scramble", id, x, y)`: the parked aircraft sent to the point;
/// - `ai.air("command", airports, x, y, command, target [, queued])`: the airports' aircraft queue the game's airport
///   order (10/12 queue 3, 9/13 queue 2, 8/14 queue 1, 15 all four, 20 a move in queue 4; 12-14 restart the timer);
/// - `ai.air("clear", airports)`: their airport commands cleared.
///
/// The result is the usual command one (the count of the airports or the one aircraft).
fn lua_air(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    if l.type_of(1) != LUA_TSTRING {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    if l.str_eq(1, c"scramble") {
        let id = if is_int(l, 2) { int_at(l, 2) } else { 0 };
        let Some(u) = g.own(s, id) else {
            return result(l, NOT_OWN, 0, 0);
        };
        let Some((x, y)) = xy_arg(l, &g, 3) else {
            return result(l, BAD_ARGUMENT, 0, 0);
        };
        // the aircraft alone (not the active group): the message names it
        let m = message(EE_AI_UNITS_MSG_SCRAMBLE, 1, &[V::I(x as i64), V::I(y as i64), V::I(u.id() as i64)]);
        exec_plain(&g, &m);
        trace_cmd(&g, s, "scramble", OK, 1, x, y);
        return result(l, OK, 1, u.id() as i32);
    }
    if l.str_eq(1, c"clear") || l.str_eq(1, c"clear_commands") {
        if let Some(r) = begin_at(l, &g, s, 2, false, Test::Building, "clear_airport") {
            return r;
        }
        run(&g, s, &message(EE_AI_UNITS_MSG_CLEAR_AIRPORT_COMMANDS, 0, &[]), false);
        return done(l, &g, s, "clear_airport", 0, 0);
    }
    if l.str_eq(1, c"command") || l.str_eq(1, c"airport") {
        if let Some(r) = begin_at(l, &g, s, 2, false, Test::Building, "airport") {
            return r;
        }
        let Some((x, y)) = xy_arg(l, &g, 3) else {
            return result(l, BAD_ARGUMENT, 0, 0);
        };
        let command = if is_int(l, 5) { int_at(l, 5) } else { 0 };
        let target = if is_int(l, 6) { int_at(l, 6) } else { -1 };
        let queued = l.to_boolean(7);
        let m = message(
            EE_AI_UNITS_MSG_SET_AIRPORT_COMMAND,
            0,
            &[V::P(x as f32 + 0.5, y as f32 + 0.5), V::I(command as i64), V::I(target as i64), V::I(queued as i64)],
        );
        run(&g, s, &m, false);
        return done(l, &g, s, "airport", command, target);
    }
    // "rebase" / "return" (and anything else, as the common case): the aircraft in the air, their base at 3
    if let Some(r) = begin_at(l, &g, s, 2, false, Test::Any, "rebase") {
        return r;
    }
    let base = if is_int(l, 3) { int_at(l, 3) } else { 0 };
    if g.own(s, base).is_none() {
        return result(l, NOT_OWN, 0, 0);
    }
    let keep = l.to_boolean(4);
    run(&g, s, &message(EE_AI_UNITS_MSG_RETURN_TO_BASE, 0, &[V::I(base as i64), V::I(keep as i64)]), false);
    done(l, &g, s, "rebase", base, keep as i32)
}

/// `ai.resign()`: the player out of the game as the game's own resign (`EEMResign`: the player removed, the others
/// told); true when queued (an observer, or a second call, is refused). The resign runs at the next safe point
/// between simulation steps (next_schedule.rs), as upstream's `g_resign_queue` does: `player_resign` pulls the
/// player's units from under its caller, so it cannot run inside the AI's own step.
fn lua_resign(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else {
        l.push_boolean(false);
        return 1;
    };
    if g.me.observer() {
        l.push_boolean(false);
        return 1;
    }
    crate::ai::resign::push(g.me_ptr.as_ptr() as usize as u64);
    l.push_boolean(true);
    1
}

/// `player_resign` (diplo.c's safe point): the player out of the game as its own resign, run under the borrowed slot
/// (the message's sender is this computer player).
pub fn resign_now(me: CpHandle) {
    case_ops::exec(me.as_ptr(), &message(EE_AI_UNITS_MSG_RESIGN, 2, &[]));
}

/// `ai.dropoff(ids, building)` and `ai.farm(ids, granary or farm, {queue})`
fn to_building(l: LuaCtx<'_>, farm: bool) -> i32 {
    let verb = if farm { "farm" } else { "dropoff" };
    command!(l, g, s, false, Test::Citizen, verb);
    let id = forwarded_arg(l, s, 2);
    let to = g.own(s, id);
    let m = if farm {
        if to.is_none() {
            return result(l, BAD_ARGUMENT, 0, 0);
        }
        let queue = opt_bool(l, 3, c"queue", false);
        message(EE_AI_UNITS_MSG_SMART_FARMERS, 0, &[V::I(id as i64), V::I(queue as i64)])
    } else {
        if !to.is_some_and(|c| c.is_built()) {
            return result(l, BAD_ARGUMENT, 0, 0);
        }
        message(EE_AI_UNITS_MSG_DROPOFF, 0, &[V::I(id as i64)])
    };
    run(&g, s, &m, true);
    done(l, &g, s, verb, id, 0)
}

/// `ai.dropoff(ids, building)`
fn lua_dropoff(l: LuaCtx<'_>) -> i32 {
    to_building(l, false)
}

/// `ai.farm(ids, granary or farm, {queue})`
fn lua_farm(l: LuaCtx<'_>) -> i32 {
    to_building(l, true)
}

/// `ai.replant(granary)` -> ok: the granary's missing field foundations laid again
fn lua_replant(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let id = if is_int(l, 1) {
        let raw = int_at(l, 1);
        s.with(|st| st.forward_id(raw))
    } else {
        0
    };
    let granary = g.own(s, id).filter(|c| {
        let k = c.class().map_or(0, |k| k.unit_type());
        c.is_built() && c.has_tile_node() && (k == TYPE_GRANARY || k == TYPE_GRANARY_IMPROVED)
    });
    if granary.is_none() {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let t_now = now();
    let allowed = s.with_mut(|st| {
        st.ids2.clear();
        st.ids2.push(id);
        st.within_limits(1, t_now)
    });
    if !allowed {
        return result(l, LIMIT, 0, 0);
    }
    exec_plain(&g, &message(EE_AI_UNITS_MSG_REPLANT, 1, &[V::I(id as i64)]));
    trace_cmd(&g, s, "replant", OK, 1, id, 0);
    result(l, OK, 1, 0)
}

/// `ai.cast(ids, tech, target)` / `ai.cast(ids, tech, x, y)`: a power or calamity by the first caster that can
fn lua_cast(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Any, "cast");
    let tech = if l.type_of(2) == LUA_TSTRING {
        tech_by_name(l, 2)
    } else if is_int(l, 2) {
        int_at(l, 2)
    } else {
        -1
    };
    if tech < 0 || host(EE_AI_UNITS_HOST_HAS_NODE, g.me_ptr, tech as i64, 0, 0) == 0 {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let (target, x, y) = match place_or_unit(l, &g, s, 3, false) {
        Ok(v) => v,
        Err(r) => return result(l, r, 0, 0),
    };
    let m = message(
        EE_AI_UNITS_MSG_CAST,
        0,
        &[V::I(first_id(s)), V::I(target as i64), V::I(x as i64), V::I(y as i64), V::I(tech as i64)],
    );
    run(&g, s, &m, true);
    done(l, &g, s, "cast", tech, target)
}

/// `ai.patrol(ids, {{x, y}, ...})`: the mobile units patrol through 2..8 points
fn lua_patrol(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Mobile, "patrol");
    if l.type_of(2) != LUA_TTABLE {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let n = l.raw_len(2) as i32;
    if !(2..=8).contains(&n) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let mut points = [(0.0f32, 0.0f32); 8];
    for k in 1..=n {
        l.raw_geti(2, k as i64);
        if l.type_of(-1) != LUA_TTABLE {
            l.pop(1);
            return result(l, BAD_ARGUMENT, 0, 0);
        }
        l.raw_geti(-1, 1);
        l.raw_geti(-2, 2);
        let ok = is_int(l, -2) && is_int(l, -1);
        let (x, y) = if ok { (int_at(l, -2), int_at(l, -1)) } else { (-1, -1) };
        l.pop(3);
        if !ok || !g.world.map().is_some_and(|m| m.tile(x as i64, y as i64).is_some()) {
            return result(l, BAD_ARGUMENT, 0, 0);
        }
        points[(k - 1) as usize] = (x as f32, y as f32);
    }
    for p in &points[..n as usize] {
        run(&g, s, &message(EE_AI_UNITS_MSG_PATROL_POINT, 0, &[V::P(p.0, p.1)]), true);
    }
    let first = (points[0].0 as i32) * 10000 + points[0].1 as i32;
    done(l, &g, s, "patrol", n, first)
}

/// The player has a tech tree (`mTechnologies != NULL`).
pub const EE_AI_UNITS_HOST_HAS_TREE: i32 = 40;
/// `EECPWallClass(player)`: the epoch's wall as the classic wall manager takes it.
pub const EE_AI_UNITS_HOST_WALL_CLASS: i32 = 41;
/// The tech `a`'s node: -1 none, else `CanAfford(node, 0x20, 1)` (0 or 1).
pub const EE_AI_UNITS_HOST_NODE_AFFORD: i32 = 42;
pub const EE_AI_UNITS_MSG_BUILD_WALL: i32 = 26;
const NOT_IN_EPOCH: i32 = 10;

/// `ai.wall(ids, type, x1, y1, x2, y2)`: the citizens lay a straight wall of the class between the two tiles, as a
/// human's drag does (EEPlanWall); n = the citizens sent
fn lua_wall(l: LuaCtx<'_>) -> i32 {
    command!(l, g, s, false, Test::Citizen, "wall");
    // the class: "wall" (or nil) is the epoch's wall as the classic wall manager takes it (GetWallClass)
    let named = l.type_of(2) == LUA_TNIL || (l.type_of(2) == LUA_TSTRING && l.str_eq(2, c"wall"));
    let unit_type = if named && host(EE_AI_UNITS_HOST_HAS_TREE, g.me_ptr, 0, 0, 0) != 0 {
        host(EE_AI_UNITS_HOST_WALL_CLASS, g.me_ptr, 0, 0, 0) as i32
    } else {
        class_arg(l, 2)
    };
    let class = class_at(&g, unit_type).filter(|c| c.wall());
    let Some(class) = class.filter(|_| (3..=6).all(|i| is_int(l, i))) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let (x1, y1, x2, y2) = (int_at(l, 3), int_at(l, 4), int_at(l, 5), int_at(l, 6));
    let on_map = |x: i32, y: i32| g.world.map().is_some_and(|m| m.tile(x as i64, y as i64).is_some());
    if !on_map(x1, y1) || !on_map(x2, y2) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    // (no CanProduce: EEPlanWall and EEBuildWall check the placement and pay the pieces; a wall tech is never
    // "available" the production way for a computer player)
    let tech = class.technology();
    match host(EE_AI_UNITS_HOST_NODE_AFFORD, g.me_ptr, tech, 0, 0) {
        -1 => {
            trace_cmd(&g, s, "wall", NOT_IN_EPOCH, 0, unit_type, 0);
            return result(l, NOT_IN_EPOCH, 0, 0);
        }
        0 => {
            trace_cmd(&g, s, "wall", CANNOT_AFFORD, 0, unit_type, x1);
            return result(l, CANNOT_AFFORD, 0, 0);
        }
        _ => {}
    }
    let me_id = g.me.id() as i64;
    let m = message(
        EE_AI_UNITS_MSG_BUILD_WALL,
        0,
        &[V::P(x1 as f32, y1 as f32), V::P(x2 as f32, y2 as f32), V::I(tech), V::I(me_id)],
    );
    run(&g, s, &m, true);
    done(l, &g, s, "wall", unit_type, x1 * 10000 + y1)
}

// ---------------------------------------------------------------------------------------------------------------
// The searches over the player's units, the map and the classic's information cheat

/// `EECPEngineSeesAll(player)`: the manifest's "sees_all".
pub const EE_AI_UNITS_HOST_SEES_ALL: i32 = 43;
/// `EEPlayerBlockTakes(player, a, b - 1, c - 1, size + 2, size + 2, 0)` with `out` the size (a `c_long`).
pub const EE_AI_UNITS_HOST_BLOCK_TAKES: i32 = 44;
/// `EEUnitClass::CanUnloadAt(unit a, (b, c))`: the transport may unload at the tile.
pub const EE_AI_UNITS_HOST_CAN_UNLOAD: i32 = 45;

const TYPE_TOWN_CENTER: u64 = 0x23;
const TYPE_CAPITOL: u64 = 0x29;
const TYPE_SETTLEMENT: u64 = 0x2b;
const CAT_LAND: u64 = 5;
const CAT_HERO: u64 = 0x17;
const FAMILY_BUILDING: u64 = 3;

fn tile_size(c: &ClassView<'_>) -> i32 {
    c.tile_size() as i32
}

/// `ai.drop_site(x, y[, kind])` -> the id of the player's nearest finished drop site for the resource kind ("food":
/// a granary too), its tile distance and its centre x, y; nil when it has none
fn lua_drop_site(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, 500);
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let food = l.type_of(3) == LUA_TSTRING && l.str_eq(3, c"food");
    let mut best: Option<(UnitView<'_>, i32, i32)> = None;
    for u in g.me.units() {
        let Some(class) = u.class() else { continue };
        let k = class.unit_type();
        if k != TYPE_TOWN_CENTER && k != TYPE_CAPITOL && k != TYPE_SETTLEMENT && !(food && k == TYPE_GRANARY) {
            continue;
        }
        if !u.complex_unit().is_some_and(|c| c.is_built()) || !(u.hit_points() > 0) || !Game::on_map(&u) {
            continue;
        }
        let half = tile_size(&class) / 2;
        let (ux, uy) = u.tile_xy();
        let d = d2(ux as i32 + half, uy as i32 + half, x, y);
        let better = match &best {
            None => true,
            Some((b, bd, _)) => d < *bd || (d == *bd && u.id() < b.id()),
        };
        if better {
            best = Some((u, d, half));
        }
    }
    let Some((b, d, half)) = best else { return 0 };
    let (bx, by) = b.tile_xy();
    l.push_integer(b.id() as i64);
    l.push_integer(isqrt_up(d) as i64);
    l.push_integer((bx as i32 + half) as i64);
    l.push_integer((by as i32 + half) as i64);
    4
}

/// `ai.enemy_force(player, x, y, r)` -> n, hp, attack: the player's land soldiers within r tiles, seen or not;
/// only for an AI that "sees_all"
fn lua_enemy_force(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    if host(EE_AI_UNITS_HOST_SEES_ALL, me_ptr, 0, 0, 0) == 0 || !(1..=4).all(|i| is_int(l, i)) {
        return 0;
    }
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let p = l.to_integer(1);
    if p < 0 || p as u64 >= g.world.num_players() {
        return 0;
    }
    let Some(other) = g.world.player(p as usize) else { return 0 };
    let (x, y, r) = (int_at(l, 2), int_at(l, 3), int_at(l, 4));
    let (mut n, mut hp, mut attack, mut scanned): (i32, i32, i32, i64) = (0, 0, 0, 0);
    for u in other.units() {
        scanned += 1;
        let Some(st) = u.stats() else { continue };
        let Some(class) = u.class() else { continue };
        if u.complex_unit_handle() == 0 || !(u.hit_points() > 0) || attack_of(&st) == 0.0 {
            continue;
        }
        if crate::units::player_views::land_building(&class) {
            continue;
        }
        let k = class.category();
        if k != CAT_LAND && k != CAT_HERO {
            continue;
        }
        let (ux, uy) = u.tile_xy();
        let (dx, dy) = (ux as i32 - x, uy as i32 - y);
        if dx * dx + dy * dy > r * r {
            continue;
        }
        n += 1;
        hp += u.hit_points() as i32;
        attack += um::lrintf(attack_of(&st)) as i32;
    }
    charge(l, s, scanned * COST_SCAN);
    l.push_integer(n as i64);
    l.push_integer(hp as i64);
    l.push_integer(attack as i64);
    3
}

/// `ai.player_file(player)` -> {gatherers, types, military, strength}: the classic's intelligence file of a player
/// (every unit alive, seen or not); only for an AI that "sees_all"
fn lua_player_file(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    if host(EE_AI_UNITS_HOST_SEES_ALL, me_ptr, 0, 0, 0) == 0 || !is_int(l, 1) {
        return 0;
    }
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let p = l.to_integer(1);
    if p < 0 || p as u64 >= g.world.num_players() {
        return 0;
    }
    let Some(other) = g.world.player(p as usize) else { return 0 };
    let (mut gatherers, mut scanned): (i32, i64) = (0, 0);
    let mut count = [0 as i32; 4];
    let mut strength = [0 as i32; 4]; // land, sea, air, space
    let mut types: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    for u in other.units() {
        scanned += 1;
        let Some(c) = u.class() else { continue };
        if !(u.hit_points() > 0) {
            continue;
        }
        let k = c.category();
        if k == CAT_LAND_CITIZEN || k == CAT_NAVAL_CITIZEN {
            gatherers += 1;
            continue;
        }
        if c.family() == FAMILY_BUILDING || c.family() == FAMILY_ANIMAL {
            continue;
        }
        *types.entry(c.unit_type() as i32).or_insert(0) += 1;
        let f = &c.unit_class().fields;
        if !(f.mAttack > 0) && !f.mHasCalamityPowers && !f.mIsMedic && f.mConversionRate == 0.0 {
            continue;
        }
        let domains: u8 = f.mDomains;
        let d = if domains & 1 != 0 {
            2
        } else if domains & 4 != 0 {
            1
        } else if domains & 8 != 0 {
            3
        } else {
            0
        };
        count[d] += 1;
        strength[d] += f.mInfluence;
    }
    // (the map moves into the state's scratch before a charge can raise)
    let n_types = s.with_mut(|st| {
        st.sorted.clear();
        st.sorted.extend(types.into_iter().map(|(k, n)| EeAiUnitsSortEntry { key: n as i64, id: k }));
        st.sorted.len()
    });
    charge(l, s, scanned * COST_SCAN + n_types as i64 * COST_FIELD);
    const DOMAINS: [&CStr; 4] = [c"land", c"sea", c"air", c"space"];
    l.create_table(0, 4);
    set_int(l, c"gatherers", gatherers);
    l.create_table(0, n_types as c_int);
    for k in 0..n_types {
        let e = s.with(|st| st.sorted[k]);
        let name = type_name_copy(s, e.id);
        l.push_integer(e.key as i64);
        l.set_field(-2, name.as_cstr());
    }
    l.set_field(-2, c"types");
    l.create_table(0, 4);
    for d in 0..4 {
        set_int(l, DOMAINS[d], count[d]);
    }
    l.set_field(-2, c"military");
    l.create_table(0, 4);
    for d in 0..4 {
        set_int(l, DOMAINS[d], strength[d]);
    }
    l.set_field(-2, c"strength");
    1
}

fn test_spawn_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("EE_AI_TEST_SPAWN").is_ok_and(|v| v.starts_with('1')))
}

/// TEST ONLY (EE_AI_TEST_SPAWN=1): `ai.test_town(player)` -> x, y of the player's first town centre or capitol
/// (fog ignored); off: nil
fn lua_test_town(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    if !test_spawn_on() || !is_int(l, 1) || l.to_integer(1) < 0 || l.to_integer(1) as u64 >= g.world.num_players() {
        return 0;
    }
    let Some(p) = g.world.player(l.to_integer(1) as usize) else { return 0 };
    for u in p.units() {
        let Some(c) = u.class() else { continue };
        if (c.unit_type() == TYPE_TOWN_CENTER || c.unit_type() == TYPE_CAPITOL) && u.hit_points() > 0 {
            let half = tile_size(&c) / 2;
            let (x, y) = u.tile_xy();
            l.push_integer((x as i32 + half) as i64);
            l.push_integer((y as i32 + half) as i64);
            return 2;
        }
    }
    0
}

/// `ai.find_site(type, x, y, {min, max, safe, margin, far})` -> x, y: the nearest explored tile where the class
/// can be placed, ring by ring; nil: none
fn lua_find_site(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let unit_type = class_arg(l, 1);
    let Some(class) = class_at(&g, unit_type) else { return 0 };
    let Some(map) = g.world.map() else { return 0 };
    if !is_int(l, 2) || !is_int(l, 3) {
        return 0;
    }
    let (x, y) = (int_at(l, 2), int_at(l, 3));
    let (mut min, mut max): (i32, i32) = (0, 12);
    opt_int(l, 4, c"min", &mut min);
    opt_int(l, 4, c"max", &mut max);
    let min = min.max(0);
    let max = max.min(30);
    let safe = opt_bool(l, 4, c"safe", false);
    // margin: the footprint grown by a tile on every side is free as well; far: the rings from max inward
    let margin = opt_bool(l, 4, c"margin", false);
    let far = opt_bool(l, 4, c"far", false);
    let size = tile_size(&class);
    charge(l, s, COST_CALL + ((2 * max + 1) * (2 * max + 1)) as i64 * if margin { 6 } else { 4 });
    let mut found: Option<(i32, i32)> = None;
    let mut k = min;
    while k <= max && found.is_none() {
        let r = if far { max - (k - min) } else { k };
        let mut dy = -r;
        while dy <= r && found.is_none() {
            for dx in -r..=r {
                if dx > -r && dx < r && dy > -r && dy < r {
                    continue; // the ring only
                }
                let (tx, ty) = (x + dx, y + dy);
                let tile = if tx >= 0 && ty >= 0 { map.tile(tx as i64, ty as i64) } else { None };
                if !tile.is_some_and(|t| g.tile_explored(&t)) {
                    continue;
                }
                if safe && s.with(|st| st.layer_at(Layer::Threat, tx, ty)) > 0 {
                    continue;
                }
                if host(EE_AI_UNITS_HOST_CAN_PLACE, me_ptr, unit_type as i64, tx as i64, ty as i64) != 0
                    && (!margin || case_ops::block_takes(me_ptr.as_ptr(), unit_type, tx, ty, size))
                {
                    found = Some((tx, ty));
                    break;
                }
            }
            dy += 1;
        }
        k += 1;
    }
    let Some((fx, fy)) = found else { return 0 };
    l.push_integer(fx as i64);
    l.push_integer(fy as i64);
    2
}

/// `ai.shore(x, y, {sea, land, max})` -> x, y, sea, land: the nearest explored land tile, ring by ring, that
/// touches water (of the water body `sea` when given) and lies on the land mass `land` when given
fn lua_shore(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let Some(map) = g.world.map() else { return 0 };
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let (mut sea, mut land, mut max): (i32, i32, i32) = (0, 0, 20);
    opt_int(l, 3, c"sea", &mut sea);
    opt_int(l, 3, c"land", &mut land);
    opt_int(l, 3, c"max", &mut max);
    let max = max.clamp(0, 40);
    charge(l, s, COST_CALL + ((2 * max + 1) * (2 * max + 1)) as i64 * 6);
    let (w, h) = map_size();
    const SIDE: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    for r in 0..=max {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx > -r && dx < r && dy > -r && dy < r {
                    continue;
                }
                let (tx, ty) = (x + dx, y + dy);
                if tx < 0 || ty < 0 || tx >= w || ty >= h {
                    continue;
                }
                let Some(tile) = map.tile(tx as i64, ty as i64) else { continue };
                // (a cliff or an edge tile is no landing: CanUnloadAt refuses it)
                if !g.tile_explored(&tile) || tile.terrain_type() == 9 {
                    continue;
                }
                let mass = continent(tx, ty, false) as i32;
                if mass == 0 || (land != 0 && mass != land) {
                    continue;
                }
                let mut water: i32 = 0;
                for side in &SIDE {
                    if water != 0 {
                        break;
                    }
                    let (nx, ny) = (tx + side[0], ty + side[1]);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let b = continent(nx, ny, true) as i32;
                    if b != 0 && (sea == 0 || b == sea) {
                        water = b;
                    }
                }
                if water == 0 {
                    continue;
                }
                l.push_integer(tx as i64);
                l.push_integer(ty as i64);
                l.push_integer(water as i64);
                l.push_integer(mass as i64);
                return 4;
            }
        }
    }
    0
}

/// `ai.offer(to, kind[, vs][, tribute])`: queue a diplomacy offer for another player's AI - `"ally"` against the
/// common enemy `vs`, or `"capitulate"` with the tribute `tribute` - and say whether it was queued. The recipient
/// answers on its next step (`ai.offers`); an acceptance is its stance turning allied, which `ai.players`' `hostile`
/// shows the offerer (the engine's one-way stances are the channel).
fn lua_offer(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    let me = {
        let t = read_token();
        let Some(g) = Game::new(&t, me_of(l)) else {
            l.push_boolean(false);
            return 1;
        };
        g.me.id()
    };
    let to = int_at(l, 1);
    let kind = if l.str_eq(2, c"ally") {
        crate::ai::offer::OFFER_ALLY
    } else if l.str_eq(2, c"capitulate") {
        crate::ai::offer::OFFER_CAPITULATE
    } else {
        l.push_boolean(false);
        return 1;
    };
    let (vs, tribute) = if kind == crate::ai::offer::OFFER_ALLY {
        (int_at(l, 3).clamp(0, 255) as u8, 0)
    } else {
        (0, l.to_integer(3) as i64)
    };
    let ok = to > 0 && to < 64 && to as u64 != u64::from(me);
    if ok {
        crate::ai::offer::push(crate::ai::offer::Offer { from: me as u8, to: to as u8, kind, vs, tribute, at: now() });
    }
    l.push_boolean(ok);
    1
}

/// `ai.offers()`: the diplomacy offers made to this player since its last call, taken off the queue: each
/// `{from, kind = "ally"|"capitulate", vs, tribute}`.
fn lua_offers(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    let me = {
        let t = read_token();
        let Some(g) = Game::new(&t, me_of(l)) else {
            l.create_table(0, 0);
            return 1;
        };
        g.me.id()
    };
    let offers = crate::ai::offer::take(me as u8, now());
    l.create_table(offers.len() as c_int, 0);
    for (k, o) in offers.iter().enumerate() {
        l.create_table(0, 4);
        set_int(l, c"from", i32::from(o.from));
        set_str(l, c"kind", if o.kind == crate::ai::offer::OFFER_CAPITULATE { c"capitulate" } else { c"ally" });
        set_int(l, c"vs", i32::from(o.vs));
        if o.kind == crate::ai::offer::OFFER_CAPITULATE {
            set_int(l, c"tribute", o.tribute as i32);
        }
        l.raw_seti(-2, k as i64 + 1);
    }
    1
}

/// `unit_let_out` over the live world: one cargo unit out beside its holder (`UnloadCargoNow`). The test build has no
/// game host, so the binding compiles with a stub there.
#[cfg(not(test))]
fn let_out_now(building: u64, cargo: u64) -> bool {
    let mut h = crate::units::cu_body::game::Game;
    crate::units::cu_cargo::unload_cargo_now(&mut h, building, cargo)
}

#[cfg(test)]
fn let_out_now(_building: u64, _cargo: u64) -> bool {
    false
}

/// `ai.let_out(container, n[, "citizen"])`: up to n units out of a building/transport, the last in first, one at a
/// time beside it (upstream's `unit_let_out`, the click on a held unit's icon - no unload order, so no side the game
/// cannot put them on); `"citizen"` lets only citizens out. Returns how many.
fn lua_let_out(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::of(me_of(l));
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) {
        l.push_integer(0);
        return 1;
    }
    let id = int_at(l, 1) as u32;
    let want = int_at(l, 2).max(0) as usize;
    let citizens = l.str_eq(3, c"citizen");
    let list = {
        let t = read_token();
        let Some(g) = Game::new(&t, me_of(l)) else {
            l.push_integer(0);
            return 1;
        };
        let Some(u) = g.unit(id as u64) else {
            l.push_integer(0);
            return 1;
        };
        let mut list = Vec::new();
        for i in (0..u.cargo_len()).rev() {
            let ch = u.cargo_handle(i as usize);
            if !citizens
                || g.unit(ch).and_then(|c| c.class()).is_some_and(|c| {
                    let k = c.category();
                    k == u64::from(crate::units::uu::k::UU_CATEGORY_LAND_CITIZEN)
                        || k == u64::from(crate::units::uu::k::UU_CATEGORY_NAVAL_CITIZEN)
                })
            {
                list.push(ch);
            }
        }
        list
    };
    let mut out = 0usize;
    for ch in list {
        if out >= want {
            break;
        }
        if let_out_now(id as u64, ch) {
            out += 1;
        } else {
            break;
        }
    }
    l.push_integer(out as i64);
    1
}

// ---------------------------------------------------------------------------------------------------------------
// The registration (EECPUnitsOpen before; lane A, round 3): the `ai` table's functions in the C++ table's order (the
// table's layout in Lua is unchanged), each a closure over the computer player (a light userdata upvalue)

type Binding = fn(LuaCtx<'_>) -> i32;

const UNITS_FUNCTION_COUNT: usize = 106;

static UNITS_FUNCTIONS: [(&CStr, Binding); UNITS_FUNCTION_COUNT] = [
    (c"me", lua_me),
    (c"time", lua_time),
    (c"players", lua_players),
    (c"map", lua_map),
    (c"units", lua_units),
    (c"unit", lua_unit),
    (c"get", lua_get),
    (c"seen", lua_seen),
    (c"memory", lua_memory),
    (c"resources", lua_resources),
    (c"tile", lua_tile),
    (c"looked_ago", lua_looked_ago),
    (c"class", more::lua_class),
    (c"can_hurt", more::lua_can_hurt),
    (c"can_unload", lua_can_unload),
    (c"damage", more::lua_damage),
    (c"wonders", more::lua_wonders),
    (c"events", lua_events),
    (c"can_place", more::lua_can_place),
    (c"reach", lua_reach),
    (c"strength", lua_strength),
    (c"move", lua_move),
    (c"attack", lua_attack),
    (c"attack_ground", lua_attack_ground),
    (c"gather", lua_gather),
    (c"build", lua_build),
    (c"repair", lua_repair),
    (c"garrison", lua_garrison),
    (c"load", lua_load),
    (c"unload", lua_unload),
    (c"train", lua_train),
    (c"research", lua_research),
    (c"stance", lua_stance),
    (c"stop", lua_stop),
    (c"explore", lua_explore),
    (c"delete", lua_delete),
    (c"take", lua_take),
    (c"release", lua_release),
    (c"reflex", lua_reflex),
    (c"test_spawn", more::lua_test_spawn),
    (c"test_town", lua_test_town),
    (c"danger", lua_danger),
    (c"danger_box", lua_danger_box),
    (c"mark", lua_mark),
    (c"route", lua_route),
    (c"find_site", lua_find_site),
    (c"heal", lua_heal),
    (c"rally", lua_rally),
    (c"cancel", lua_cancel),
    (c"improve", more::lua_improve),
    (c"improve_cost", more::lua_improve_cost),
    (c"formation", lua_formation),
    (c"pack", lua_pack),
    (c"dropoff", lua_dropoff),
    (c"farm", lua_farm),
    (c"cast", lua_cast),
    (c"replant", lua_replant),
    (c"path_len", lua_path_len),
    (c"drop_site", lua_drop_site),
    (c"shore", lua_shore),
    (c"water_sites", more::lua_water_sites),
    (c"area", more::lua_area),
    (c"garrison_fill", more::lua_garrison_fill),
    (c"enemy_force", lua_enemy_force),
    (c"player_file", lua_player_file),
    (c"area_point", more::lua_area_point),
    (c"forest_point", more::lua_forest_point),
    (c"hill_point", more::lua_hill_point),
    (c"choke_point", more::lua_choke_point),
    (c"wall_path", more::lua_wall_path),
    (c"wall_route", more::lua_wall_route),
    (c"wall_route_result", more::lua_wall_route_result),
    (c"wall_line", more::lua_wall_line),
    (c"wall_stretches", more::lua_wall_stretches),
    (c"enemy_near", more::lua_enemy_near),
    (c"unexplored", more::lua_unexplored),
    (c"config", lua_config),
    (c"used", more::lua_used),
    (c"wall", lua_wall),
    (c"gate", more::lua_gate),
    (c"lock", lua_lock),
    (c"tribute", more::lua_tribute),
    (c"trade", more::lua_trade),
    (c"diplomacy", more::lua_diplomacy),
    (c"patrol", lua_patrol),
    // the airport messages and the resign (the engine's own: EEMSetAirportCommand, EEMReturnToBase,
    // EEMScrambleAircraft, EEMClearAirportCommands, EEMResign)
    (c"air", lua_air),
    (c"resign", lua_resign),
    (c"tuning", more::lua_tuning),
    (c"techs", more::lua_techs),
    (c"epoch", more::lua_epoch),
    (c"gatherers", lua_gatherers),
    (c"place", more::lua_place),
    (c"site_blocked", more::lua_site_blocked),
    (c"build_unsafe", more::lua_build_unsafe),
    (c"request_help", more::lua_request_help),
    (c"llm", more::lua_llm),
    (c"say", more::lua_say),
    (c"chat", more::lua_chat),
    (c"name", more::lua_name),
    (c"color", more::lua_color),
    (c"civ", more::lua_civ),
    (c"toggle", more::lua_toggle),
    (c"scen_targets", more::lua_scen_targets),
    // (the port's AI-to-AI diplomacy offers: diplo.lua's answer of another AI's offer, upstream's one-process paths)
    (c"offer", lua_offer),
    (c"offers", lua_offers),
    // (bunker.c UNIT LET OUT: the shelf gives a few citizens back one at a time)
    (c"let_out", lua_let_out),
];

unsafe extern "C-unwind" fn untraced<const K: usize>(l: *mut lua_State) -> c_int {
    let (_, f) = UNITS_FUNCTIONS[K];
    f(LuaCtx::from_raw(l)) as c_int
}

/// TEST ONLY (EE_AI_BINDING_TRACE, binding_trace.rs): each binding's arguments and results, the port's golden
unsafe extern "C-unwind" fn traced<const K: usize>(l: *mut lua_State) -> c_int {
    let ctx = LuaCtx::from_raw(l);
    let (name, f) = UNITS_FUNCTIONS[K];
    crate::ai::binding_trace::trace_enter(ctx, name);
    let n = f(ctx) as c_int;
    crate::ai::binding_trace::trace_leave(ctx, name, n);
    n
}

macro_rules! dispatch_table {
    ($fn:ident; $($k:literal),* $(,)?) => {
        [$($fn::<$k>,)*]
    };
}

static UNITS_UNTRACED: [lua_CFunction; UNITS_FUNCTION_COUNT] = dispatch_table!(
    untraced;
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105
);

static UNITS_TRACED: [lua_CFunction; UNITS_FUNCTION_COUNT] = dispatch_table!(
    traced;
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105
);

/// The ai.* functions (`EECPLuaConfig::mOpen`: the `ai` table on top of the stack; the context is the
/// EEComputerPlayer). Makes the player's per-unit state.
pub(crate) fn ee_ai_units_open(l: LuaCtx<'_>, player: *mut c_void) {
    state_of(CpHandle::from_ptr(player));
    let trace = crate::ai::binding_trace::ee_ai_binding_trace_on();
    if trace {
        crate::ai::binding_trace::ee_ai_binding_trace_set_out(crate::ai::next_game::debug_out);
    }
    for (k, &(name, _)) in UNITS_FUNCTIONS.iter().enumerate() {
        l.push_lightuserdata(player);
        let f = if trace { UNITS_TRACED[k] } else { UNITS_UNTRACED[k] };
        l.push_cclosure(f, 1);
        l.set_field(-2, name);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The save (EECPUnitsSave, EECPUnitsLoad before; lane A, round 3): "EENU" (units_save.rs), saved with the computer
// player from version 0.254

/// `EECPUnitsSave`: the player's per-unit state's bytes appended to `out` (nothing without a
/// state); TEST ONLY with EE_AI_SAVE_CHECK=1, a `next.savecheck units=` line (the bytes decode into a fresh state
/// that encodes to the same bytes).
pub fn units_save(me: CpHandle, out: &mut Vec<u8>) {
    let Some((bytes, held, events, memory, trades)) =
        with_units_state(me, |s| (s.save(), s.held.len(), s.events.len(), s.memory.len(), s.trades.len()))
    else {
        return;
    };
    out.extend_from_slice(&bytes);
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var("EE_AI_SAVE_CHECK").is_ok_and(|v| v.starts_with('1'))) {
        return;
    }
    let mut copy = UnitsState::default();
    let same = copy.load(&bytes) && copy.save() == bytes;
    trace(
        me,
        c"next.savecheck",
        &format!(
            "units={} bytes={} held={} events={} memory={} trades={}",
            if same { "same" } else { "DIFFERENT" },
            bytes.len(),
            held,
            events,
            memory,
            trades
        ),
    );
}

/// `EECPUnitsLoad`: the per-unit state from its bytes (made when missing; empty: none) -> false when they are not
/// a block.
pub fn units_load(me: CpHandle, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    StateRef::of(me).with_mut(|st| st.load(bytes))
}

// the rest of the bindings (lane A round 2)
#[path = "units_more.rs"]
pub mod more;

// the host's operations whose bodies are Rust (AI Thread cluster round 7; were EECPNextUnits.cpp's)
#[path = "units_host.rs"]
pub mod host_ops;

// the host's operations whose bodies are Rust (AI Thread cluster round 8; were EECPNextUnits.cpp's)
#[path = "units_world.rs"]
pub mod world_ops;

// the host's operations whose bodies are Rust (AI Thread cluster round 9; were EECPNextUnits.cpp's)
#[path = "units_cases.rs"]
pub mod case_ops;

// the host operations over the game's records (were EECPNextUnits.cpp's; ee_game ai_host.rs asks them first)
#[cfg(not(test))]
#[path = "units_native.rs"]
pub mod native;

// the host's tech tree operations (player/tech lane round 3; were EECPNextUnits.cpp's)
#[path = "units_tech.rs"]
pub(crate) mod tech_ops;
