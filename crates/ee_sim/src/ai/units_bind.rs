//! The per-unit Lua interface in the game (EECPNextUnits.cpp before; docs/AI_LUA_UNITS.md): the state's C ABI, the
//! game's hooks, the enemy memory and the danger layers' rebuild, and the `ai.*` bindings that read the world
//! (queries, the danger layers, the route, the held set). Absent from a test binary (`units_state.rs` holds the tested logic).
//!
//! Every binding makes the Lua calls the C++ made, in its order (the same tables, the same sizes, the same fields
//! in the same order: the trace golden, tools/ai_binding_golden.py, holds them). A Lua error (a charge over the
//! budget, an allocation refused) longjmps out of a binding: nothing here owns a destructor across a Lua call but
//! the read token, whose drop only counts in debug builds; scratch lives in the state.
#![cfg(not(test))]
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::cp::{Change, Selection};
use std::ffi::{c_int, c_void, CStr, CString};

use crate::ai::lua_api::*;
use crate::ai::names_db::class_at;
use crate::ai::units_command::{message, CommandExecutor, Execution, Message as EeAiUnitsMessage, Value as V};
use crate::ai::units_events::{is_building, Event, Notice, Notification, CAT_LAND_CITIZEN, CAT_NAVAL_CITIZEN, NO_TILE};
use crate::ai::units_lua::{self, EeAiUnitsFilter, EeAiUnitsSortEntry, MAX_IDS};
use crate::ai::units_state::*;
use crate::ai::CpHandle;
use crate::message_ids::EEMessageID;
use crate::world::{ClassView, PlayerView, StatsView, TileView, UnitView, WorldRead, WorldView};
use ee_base::math::um;

// ---------------------------------------------------------------------------------------------------------------
// The host

// (17..20, the teams: ee_sim app teams_ffi.rs, read directly)

/// What a unit's record needs beyond the views: its goal's place and target, its home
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
    /// The outer unit's script ownership and the complex unit's container.
    held: bool,
    inside: Option<i32>,
}

impl EeAiUnitsFacts {
    /// The record before it is filled: no goal, no gathers (-1), no stance (-1).
    pub fn reset(&mut self) {
        *self = EeAiUnitsFacts { gathers: -1, stance: -1, ..Default::default() };
    }
}

fn continent(x: i32, y: i32, sea: bool) -> u16 {
    crate::astar::world_view::cm().map_or(0, |r| r.region_id(x, y, if sea { 1 } else { 2 }) as u16)
}

fn class_by_name(l: LuaCtx<'_>, state: StateRef, name: &CStr) -> i32 {
    let key = crate::ai::names_db::class_key(&crate::ai::lua_host::session(l), name.to_bytes());
    let Ok(index) = usize::try_from(key) else { return -1 };
    state.read(|world, _| if world.unit_classes().at(index).is_some() { key as i32 } else { -1 })
}

fn trace(me: CpHandle, event: &CStr, text: &str) {
    let text = CString::new(text).unwrap_or_default();
    super::trace_line::trace_out(me, Some("next"), event.to_bytes(), text.as_bytes());
}

/// Borrowed handle to a player's live `UnitsState` inside a Lua binding.
/// Zero-cost, `Copy`, and has no `Drop` impl so it is safe across Lua `longjmp`.
#[derive(Clone, Copy)]
struct StateRef {
    key: UnitsStateId,
    owner: &'static dyn crate::world::game_hooks::GameWorld,
}

impl StateRef {
    fn enter(l: LuaCtx<'_>, entry: BindingEntry<'_>) -> (Self, usize) {
        let owner = crate::ai::lua_host::binding_owner(l);
        let mut entry = Some(entry);
        let mut result = None;
        owner.write(std::panic::Location::caller(), &mut |world| {
            result = Some(entry.take().expect("one binding entry").begin_in(world));
        });
        let (key, n) = result.expect("live script owner");
        (Self { key, owner }, n)
    }

    fn of(l: LuaCtx<'_>, me: CpHandle) -> Self {
        Self::enter(l, BindingEntry { player: me, used: false, events: None }).0
    }

    /// A Lua budget error can longjmp, so release World before charging.
    fn charged(l: LuaCtx<'_>, me: CpHandle, amount: i64) -> Self {
        let state = Self::enter(l, BindingEntry { player: me, used: true, events: None }).0;
        l.charge(amount);
        state
    }

    fn with<R>(&self, f: impl FnOnce(&UnitsState) -> R) -> R {
        self.read(|_, st| f(st))
    }

    /// A scan can read its player state and the world in one consistent borrow.
    /// No Lua API or host calls are allowed in this scope.
    fn read<R>(&self, f: impl FnOnce(&crate::World, &UnitsState) -> R) -> R {
        let mut read = Some(f);
        let mut out = None;
        self.owner.read(std::panic::Location::caller(), &mut |world| {
            let state = self.key.select_in(world).expect("live UnitsState");
            out = Some(read.take().expect("one state read")(world, state));
        });
        out.expect("live script owner")
    }

    fn change<C: Change>(&self, change: C) -> C::Output {
        let mut edit = Some(change);
        let mut out = None;
        self.owner.write(std::panic::Location::caller(), &mut |world| {
            out = Some(edit.take().expect("one state change").apply_in(world));
        });
        out.expect("live script owner")
    }

    fn scan<R>(self, f: impl FnOnce(&crate::World, &mut UnitsState) -> R) -> R {
        self.change(ScanState(self.key, f))
    }

    fn with_mut<R>(&self, f: impl FnOnce(&mut UnitsState) -> R) -> R {
        self.change(EditState(self.key, f))
    }

    /// Runs `f` with temporary ownership of the `UnitsState` outside any `World` borrow.
    /// Must NOT be called across a Lua call that may `longjmp`.
    ///
    /// The path solver queries the continent manager while it works. It cannot
    /// run a script or re-enter this player's unit-state hooks.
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

fn type_name_copy(l: LuaCtx<'_>, s: StateRef, unit_type: i32) -> StackCStr {
    if let Some(name) = s.with(|st| st.names.get(&unit_type).map(|v| StackCStr::from_cstr(v.as_c_str()))) {
        return name;
    }
    let bytes = crate::ai::names_db::class_name(&crate::ai::lua_host::session(l), i64::from(unit_type));
    let name = CString::new(&bytes[..bytes.len().min(1023)]).unwrap_or_default();
    s.with_mut(|st| StackCStr::from_cstr(st.names.entry(unit_type).or_insert(name).as_c_str()))
}

fn set_type_str(l: LuaCtx<'_>, s: StateRef, key: &CStr, unit_type: i32) {
    let name = type_name_copy(l, s, unit_type);
    set_str(l, key, name.as_cstr());
}

// ---------------------------------------------------------------------------------------------------------------
// The game's reads (EECPNextUnits.cpp's unit helpers)

const NO_RESEARCH: i64 = 100000;
const FAMILY_ANIMAL: u64 = 0x11;
const RESOURCE_FOOD: u64 = 2;
const RESOURCE_KINDS: [&CStr; 5] = [c"food", c"wood", c"stone", c"gold", c"iron"];

/// All world queries in a Lua call share the simulation thread's read token.
/// Only the token and ephemeral views cross into a callback, never a locked
/// World or a reference into its arenas. Reentrant calls share that immutable token.
#[derive(Clone, Copy)]
pub(super) struct BindingWorld<'t> {
    commands: Option<(&'t dyn CommandExecutor, &'t dyn crate::world::game_hooks::GameWorld)>,
    token: &'t WorldRead,
    world: Option<WorldView<'t>>,
    player: CpHandle,
}

impl<'t> BindingWorld<'t> {
    pub(super) fn new(token: &'t WorldRead, player: CpHandle) -> Self {
        Self { token, world: token.view(), player, commands: None }
    }

    fn map(self) -> Option<crate::world::MapView<'t>> {
        self.world.and_then(|w| w.map())
    }

    pub(super) fn time(self) -> i32 {
        self.world.map_or(0, |w| w.game_time() as i32)
    }

    pub(super) fn player_view(self) -> Option<PlayerView<'t>> {
        crate::ai::player_view(self.token, self.player)
    }

    pub(super) fn game(self) -> Option<Game<'t>> {
        let world = self.world?;
        let me = self.player_view()?;
        Some(Game { commands: self.commands, t: self.token, world, me, me_ptr: self.player })
    }
}

pub(super) struct Game<'t> {
    commands: Option<(&'t dyn CommandExecutor, &'t dyn crate::world::game_hooks::GameWorld)>,
    pub(super) t: &'t WorldRead,
    pub(super) world: WorldView<'t>,
    pub(super) me: PlayerView<'t>,
    pub(super) me_ptr: CpHandle,
}

impl<'t> Game<'t> {
    pub(super) fn world_owner(&self) -> &dyn crate::world::game_hooks::GameWorld {
        self.commands.map_or(&crate::astar::world_view::RegisteredWorld, |(_, owner)| owner)
    }

    fn unit_by_id(&self, id: crate::ids::UnitId) -> Option<UnitView<'t>> {
        UnitView::of(self.t, id)
    }

    pub(super) fn unit(&self, handle: u64) -> Option<UnitView<'t>> {
        UnitView::of(self.t, handle)
    }

    fn gaia(&self) -> u64 {
        self.world.player(0).map_or(0, |p| p.handle())
    }

    /// `EEPlayer::IsAlly`: itself, or no war declared on it
    pub(super) fn is_ally(&self, other: &PlayerView<'_>) -> bool {
        other.handle() == self.me.handle() || self.me.enemy(other.id() as usize) == 0
    }

    fn on_map(u: &UnitView<'_>) -> bool {
        u.tile_xy().0 != NO_TILE && u.tile().is_some()
    }

    fn tile_seen(&self, tile: &TileView<'_>) -> bool {
        tile_seen(&self.me, tile)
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
    fn is_resource(&self, u: &UnitView<'_>, owner: Option<PlayerView<'_>>) -> bool {
        let r = u.resource_type() as i64 - RESOURCE_FOOD as i64;
        (0..5).contains(&r) && u.resource_amount() > 0 && owner.is_none_or(|p| p.handle() == self.gaia())
    }

    /// `EECPUnitsAlive`
    fn alive(&self, id: i32) -> Option<UnitView<'t>> {
        if id <= 0 {
            return None;
        }
        let u = UnitView::of(self.t, crate::world::unit::UnitKey::PlayerBucket(id as u32))?;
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

    fn lookup_in(&self, world: &crate::World, id: i32) -> Option<UnitView<'t>> {
        if id <= 0 {
            return None;
        }
        UnitView::of_handle_in(self.t, world, crate::units::uu_cases::world_unit_in(world, id as u32))
    }

    fn alive_in(&self, world: &crate::World, id: i32) -> Option<UnitView<'t>> {
        self.lookup_in(world, id).filter(|u| u.valid() && u.hit_points() > 0 && u.class_in(world).is_some())
    }

    fn pending_in(&self, world: &crate::World, id: i32) -> Option<UnitView<'t>> {
        (0..self.me.pending_units_len())
            .filter_map(|i| UnitView::of_handle_in(self.t, world, self.me.pending_unit_handle(i)))
            .find(|u| u.id() as i32 == id)
    }

    /// Resolve ownership against the same state that forwarded a swapped id.
    fn own_in(&self, world: &crate::World, state: &UnitsState, id: i32) -> Option<UnitView<'t>> {
        let id = state.forward_id(id);
        let unit = self.alive_in(world, id).or_else(|| self.pending_in(world, id))?;
        if unit.player_in(world).map_or(0, |p| p.handle()) != self.me.handle() || unit.class_in(world).is_none() {
            return None;
        }
        unit.complex_unit_in(world)
    }

    /// `EECPUnitsOwn` -> the complex unit
    fn own(&self, s: StateRef, id: i32) -> Option<UnitView<'t>> {
        s.read(|world, state| self.own_in(world, state, id))
    }

    /// `EECPUnitsKnown`: a unit the player may know of
    fn known(&self, s: StateRef, id: i32) -> Option<UnitView<'t>> {
        s.read(|world, state| self.known_in(world, state, id))
    }

    fn known_in(&self, world: &crate::World, state: &UnitsState, id: i32) -> Option<UnitView<'t>> {
        let forwarded = state.forward_id(id);
        let live = self.alive_in(world, forwarded);
        let u = if let Some(unit) = live {
            unit
        } else {
            if let Some(p) = self.pending_in(world, forwarded) {
                if p.class_in(world).is_some() && p.complex_unit_handle_in(world) != 0 {
                    return Some(p); // The player's own foundation may still lack an owner.
                }
            }
            // A worked mine can have zero hit points. Use the original id.
            self.lookup_in(world, id).filter(|u| u.valid())?
        };
        let class = u.class_in(world)?;
        let owner = u.player_in(world);
        let tile = || (u.tile_xy().0 != NO_TILE).then(|| u.tile_in(world)).flatten();
        if self.is_resource(&u, owner) {
            return tile().is_some_and(|t| self.tile_explored(&t)).then_some(u);
        }
        if live.is_none() || projectile_class(Some(class)) {
            return None;
        }
        let mine = owner.is_some_and(|p| p.handle() == self.me.handle());
        if !mine && u.complex_unit_in(world).is_some_and(|c| contained(world, &c)) {
            return None;
        }
        let ally = owner.is_some_and(|p| p.handle() != self.gaia() && self.is_ally(&p));
        (mine || ally || tile().is_some_and(|t| self.tile_seen(&t))).then_some(u)
    }
}

fn projectile_class(class: Option<ClassView<'_>>) -> bool {
    class.is_some_and(|c| matches!(c.category(), 9 | 0xb | 0xc | 0x14))
}

fn contained(world: &crate::World, unit: &UnitView<'_>) -> bool {
    unit.complex_fields().mContainer.is_some_and(|id| world.units().get(id).is_some())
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
fn action(
    c: &UnitView<'_>,
    inside: bool,
    class: Option<ClassView<'_>>,
    goal: impl FnOnce() -> Option<(u8, u32)>,
) -> &'static CStr {
    if inside {
        return c"inside";
    }
    if class.is_some_and(|k| is_building(&k)) {
        if !c.is_built() {
            return c"unbuilt";
        }
        return if c.current_research() != NO_RESEARCH { c"produce" } else { c"idle" };
    }
    match goal() {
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

fn centi(v: f32) -> i32 {
    um::floor(v * 100.0) as i32
}

// ---------------------------------------------------------------------------------------------------------------
// The state's work for the game

fn tile_seen(me: &PlayerView<'_>, tile: &TileView<'_>) -> bool {
    tile.visibility(me.id() as usize) > 1 || me.sees_all()
}

/// `EECPUnitsRemember`: what the player sees of its enemies (every game second)
fn remember(world: &crate::World, view: &WorldView<'_>, me: &PlayerView<'_>, s: &mut UnitsState, now: i32, n: u64) {
    for p in 1..n {
        let Some(other) = view.player_in(world, p as usize) else { continue };
        if other.handle() == me.handle() || me.enemy(other.id() as usize) == 0 {
            continue;
        }
        for u in other.units_in(world) {
            let Some(c) = u.complex_unit_in(world) else { continue };
            let class = u.class_in(world);
            if !(u.hit_points() > 0) || contained(world, &c) || projectile_class(class) || u.tile_xy().0 == NO_TILE {
                continue;
            }
            if !u.tile_in(world).is_some_and(|t| tile_seen(me, &t)) {
                continue;
            }
            let id = u.id() as i32;
            if !s.memory.contains_key(&id) && s.memory.len() >= MAX_REMEMBERED {
                continue;
            }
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
}

/// Check the runtime ID bucket in the same World used for the visibility pass.
fn forget(world: &crate::World, view: &WorldView<'_>, me: &PlayerView<'_>, s: &mut UnitsState, now: i32) {
    let map = view.map();
    s.forget(world, now, |x, y| {
        x >= 0 && y >= 0 && map.and_then(|m| m.tile(x as i64, y as i64)).is_some_and(|t| tile_seen(me, &t))
    });
}

/// The player `p`'s upgrade of class `t`'s attack (rounded) and floored range, if it has one
fn upgrade_attack_range(
    world: &crate::World,
    view: &WorldView<'_>,
    r: &Remembered,
    players: u64,
) -> Option<(i32, i32)> {
    world.unit_classes().handle_at(usize::try_from(r.unit_type).ok()?)?;
    if r.player <= 0 || r.player as u64 >= players {
        return None;
    }
    let owner = view.player_in(world, r.player as usize)?;
    let h = *owner.player().objects.upgrades.get(r.unit_type as usize)?;
    let st = StatsView::from_world_handle(world, h)?;
    Some((um::lrintf(attack_of(&st)) as i32, um::floor(st.range()) as i32))
}

/// `intel.c`'s "looked at": every cell within 8 tiles of a unit of the player or an ally is marked at `now`.
fn looked_update(
    world: &crate::World,
    view: &WorldView<'_>,
    me: &PlayerView<'_>,
    s: &mut UnitsState,
    now: i32,
    n: u64,
) {
    if now <= 0 {
        return;
    }
    for p in 1..n {
        let Some(other) = view.player_in(world, p as usize) else { continue };
        if other.handle() != me.handle() && me.enemy(other.id() as usize) != 0 {
            continue;
        }
        for u in other.units_in(world) {
            if projectile_class(u.class_in(world)) || !Game::on_map(&u) {
                continue;
            }
            if contained(world, &u) {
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
fn danger_build(
    world: &crate::World,
    view: &WorldView<'_>,
    me: &PlayerView<'_>,
    s: &mut UnitsState,
    size: (i32, i32),
    now: i32,
) {
    let (w, h) = size;
    s.danger_begin(w, h);
    let players = view.num_players();
    let memory: Vec<_> = s
        .memory
        .values()
        .filter_map(|r| {
            let (attack, range) = upgrade_attack_range(world, view, r, players)?;
            Some((*r, attack, range))
        })
        .collect();
    for &(ref r, attack, range) in &memory {
        s.danger_remembered(r, attack, range, now);
    }
    s.danger_spots_and_lost(now);
    for u in me.units_in(world) {
        if !(u.hit_points() > 0)
            || u.tile_xy().0 == NO_TILE
            || u.tile_in(world).is_none()
            || u.stats().is_none()
            || projectile_class(u.class_in(world))
        {
            continue;
        }
        let v = strength(&u);
        if v > 0 {
            let (x, y) = u.tile_xy();
            s.influence_add(x as i32, y as i32, v);
        }
    }
    for (r, attack, _) in memory {
        s.influence_remembered(&r, attack, now);
    }
}

impl StateRef {
    /// No callbacks occur while updating script ownership. A duplicate unit
    /// still counts toward the Lua result, but only transitions detach it.
    fn update_held(
        self,
        count: usize,
        take: bool,
        select: impl Fn(&crate::World, &UnitsState, usize) -> Option<crate::ids::UnitId>,
    ) -> i32 {
        self.change(UpdateHeld { key: self.key, count, take, select })
    }
}

fn take(s: StateRef, c: &UnitView<'_>) {
    s.update_held(1, true, |_, _, _| c.unit_id());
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

/// Scan only up to the next call into Lua. Inactive and not-yet-due
/// players need no separate World access. Keep no player or state reference
/// across calls, since a script can affect subsequent seats.
pub(super) struct MicroScan {
    slots: Option<std::ops::Range<u8>>,
    size: (i32, i32),
}

impl MicroScan {
    pub(super) fn new() -> Self {
        // The continent grid dimensions do not change within a physics tick.
        Self { slots: None, size: host_ops::map_size(true) }
    }

    pub(super) fn next(&mut self, world: &mut crate::World, now: i32) -> Option<MicroDeadline> {
        let slots = self.slots.get_or_insert_with(|| {
            let count = WorldView::from_world(world).map_or(0, |view| view.num_players());
            1..count.min(64) as u8
        });
        loop {
            let (me, key) = next_seat(world, slots)?;
            let state = world.ai_units_states_mut().get_mut(key)?;
            let micro = state.micro_next;
            if now >= state.memory_next {
                state.memory_next = now + 1000;
                key.scan(world, |world, state| {
                    if let (Some(view), Some(player)) =
                        (WorldView::from_world(world), PlayerView::from_world_handle(world, me.0))
                    {
                        let players = view.num_players().min(64);
                        let time = view.game_time() as i32;
                        remember(world, &view, &player, state, time, players);
                        forget(world, &view, &player, state, time);
                        let size = if view.map().is_some() { self.size } else { (0, 0) };
                        danger_build(world, &view, &player, state, size, time);
                        looked_update(world, &view, &player, state, time, players);
                    }
                });
            }
            if let Some((deadline, due)) = micro_step(micro, now) {
                return Some(MicroDeadline { player: me, time: deadline, due });
            }
        }
    }
}

use crate::units::player_native::PlayerMutation;

/// Player-level script notification payload.
pub struct PlayerEvent {
    pub ev_kind: i32,
    pub player: i32,
    pub x: i32,
    pub y: i32,
}

/// Unit damage notification payload.
pub(crate) struct DamageNotice {
    pub attacker_player: i32,
    pub amount: i32,
    pub unit: u64,
}

/// Transfer held IDs before the player updates its resource centres.
pub(crate) fn on_swaps_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, swaps: &[(u64, u64)]) {
    owner.update(|world| Notification::To(me, Event::Swaps(swaps)).apply_in(world));
}

/// `EECPUnitsOnDamage`: a hit on the unit `unit` by a unit of `attacker_player`.
pub(crate) fn on_damage_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, hit: DamageNotice) {
    owner.update(|world| {
        Notification::To(
            me,
            Event::Unit(hit.unit, Notice::Damage { attacker_player: hit.attacker_player, amount: hit.amount, lost: 0 }),
        )
        .apply_in(world);
    });
}

/// `EECPUnitsOnDealt`: credit the attacking player for damage to an enemy unit.
pub(crate) fn on_dealt_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    attacker: crate::ids::PlayerId,
    amount: i32,
    victim: u64,
) {
    owner.update(|world| Notification::Dealt { attacker, amount, victim }.apply_in(world));
}

pub(crate) fn on_dealt(attacker: crate::ids::PlayerId, amount: i32, victim: u64) {
    on_dealt_in(&crate::astar::world_view::RegisteredWorld, attacker, amount, victim);
}

/// Placed, completed (buildings only) and idle (held only).
pub(crate) fn unit_notice(me: CpHandle, ev_kind: i32, unit: u64) -> impl PlayerMutation<Output = ()> {
    Notification::To(me, Event::Unit(unit, Notice::Status(ev_kind)))
}

/// `EECPUnitsOnAttackPlayer` (`attack_player`, `defend_player`) and `EECPUnitsOnFlare` (`flare` at x, y).
pub fn on_player_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, event: PlayerEvent) {
    owner.update(|world| {
        Notification::To(me, Event::Player { kind: event.ev_kind, player: event.player, x: event.x, y: event.y })
            .apply_in(world);
    });
}

pub fn units_on_player(me: CpHandle, ev_kind: i32, player: i32, x: i32, y: i32) {
    on_player_in(&crate::astar::world_view::RegisteredWorld, me, PlayerEvent { ev_kind, player, x, y });
}

/// `EECPUnitsOnFlare`: flare at `(x, y)` from `player`.
pub(crate) fn on_flare_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, player: i32, pos: (i32, i32)) {
    on_player_in(owner, me, PlayerEvent { ev_kind: EV_FLARE, player, x: pos.0, y: pos.1 });
}

/// `EECPUnitsOnTaken`: the complex unit `unit` left the player (not a swap): died or converted.
pub(crate) fn on_taken_in(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, unit: u64) {
    owner.update(|world| Notification::To(me, Event::Unit(unit, Notice::Taken)).apply_in(world));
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
fn read_ids(l: LuaCtx<'_>, index: i32, s: StateRef) -> usize {
    // A Lua error can leave the callback nonlocally. Only borrow the World
    // after the last Lua read, with plain stack storage across the reads.
    let mut ids = [0; MAX_IDS];
    let (n, _) = units_lua::read_ids(l, index, &mut ids);
    s.with_mut(|st| {
        st.ids.clear();
        st.ids.extend_from_slice(&ids[..n]);
    });
    n
}
fn scan_cost(tested: i64, found: usize) -> i64 {
    COST_CALL + tested * COST_SCAN + found as i64 * COST_ID
}

/// Keep the vector out of Lua calls (which can longjmp) and borrow the
/// state once per batch of plain ids, never while writing to Lua.
fn push_sorted(l: LuaCtx<'_>, s: StateRef, cost: i64, limit: i32) {
    l.charge(cost);
    let n = s.with_mut(|st| st.sort_results(limit));
    l.create_table(n as i32, 0);
    let mut ids = [0; 64];
    for start in (0..n).step_by(ids.len()) {
        let count = ids.len().min(n - start);
        s.with(|st| st.copy_result_ids(start, &mut ids[..count]));
        for (k, &id) in ids[..count].iter().enumerate() {
            l.push_integer(id as i64);
            l.raw_seti(-2, (start + k + 1) as i64);
        }
    }
}

fn read_filter<'a>(l: LuaCtx<'a>, s: StateRef, table: i32) -> EeAiUnitsFilter<'a> {
    let mut f = EeAiUnitsFilter::default();
    units_lua::read_filter(l, table, &mut f, |name| class_by_name(l, s, name));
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
fn passes(
    u: &UnitView<'_>,
    f: &EeAiUnitsFilter<'_>,
    class: Option<ClassView<'_>>,
    on_map: impl FnOnce() -> bool,
) -> Option<i64> {
    let t = class.map_or(-1, |c| c.unit_type() as i32);
    if !type_match(f, t) {
        return None;
    }
    if let Some(cat) = f.category {
        if cat != class.map_or(c"soldier", |c| category_class(&c, u.resource_amount() > 0)) {
            return None;
        }
    }
    if f.armed >= 0 && i32::from(armed(u)) != f.armed {
        return None;
    }
    if f.has_near {
        if !on_map() {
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
    ($l:expr, $input:ident, $g:ident, $s:ident) => {
        let $s = StateRef::of($l, $input.player);
        let Some($g) = $input.game() else {
            $l.push_nil();
            return 1;
        };
    };
}

/// `ai.me()`
fn lua_me(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let Some(g) = input.game() else {
        l.push_integer(0);
        return 1;
    };
    l.push_integer(g.me.id() as i64);
    1
}

/// `ai.time()`
fn lua_time(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    l.push_integer(input.time() as i64);
    1
}

/// `ai.players()`
fn lua_players(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    charge(l, s, COST_CALL + 16 * COST_RECORD / 10);
    l.new_table();
    let mut n: i64 = 0;
    use crate::app::teams_ffi::Allies;
    const N: usize = crate::world::view::EE_WORLD_PLAYER_SLOTS;
    let (players, present, allies, alive) = s.read(|world, _| {
        let count = g.world.num_players().min(N as u64) as usize;
        let players: [_; N] =
            std::array::from_fn(|slot| if (1..count).contains(&slot) { g.world.player(slot) } else { None });
        let present = players.map(|p| p.is_some());
        let allies = players.map(|p| p.filter(|p| !p.observer()).map(|p| Allies::read(world, p.id(), &present, 0)));
        let alive = players.map(|p| p.is_some_and(|p| p.first_unit_in(world).is_some()));
        (players, present, allies, alive)
    });
    for ((player, list), alive) in players.into_iter().zip(allies).zip(alive) {
        let (Some(other), Some(mut page)) = (player, list) else { continue };
        let oid = other.id() as i32;
        let mine = other.handle() == g.me.handle();
        l.new_table();
        set_int(l, c"id", oid);
        set_bool(l, c"me", mine);
        set_bool(l, c"ally", !mine && g.is_ally(&other));
        set_bool(l, c"enemy", !g.is_ally(&other));
        set_bool(l, c"hostile", !mine && other.enemy(g.me.id() as usize) != 0);
        l.new_table();
        let mut na = 0;
        loop {
            for slot in page.slots.into_iter().take_while(|&id| id != 0) {
                l.push_integer(i64::from(slot));
                na += 1;
                l.raw_seti(-2, na);
            }
            if !page.more {
                break;
            }
            page = s.read(|world, _| Allies::read(world, oid as u32, &present, na as usize));
        }
        l.set_field(-2, c"allies");
        set_bool(l, c"alive", alive);
        set_bool(l, c"human", !other.player().objects.mHumanPlayer.is_null());
        // the displayed name (the persona's, the human's, the engine's; "" when none): what a line's {them} fills with
        let name = other.player().names.mName.bytes();
        l.push_bytes(if name.contains(&0) { b"" } else { name });
        l.set_field(-2, c"name");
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
fn lua_map(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    StateRef::charged(l, input.player, COST_CALL);
    l.new_table();
    let (w, h) = host_ops::map_size(input.map().is_some());
    set_int(l, c"width", w);
    set_int(l, c"height", h);
    1
}

/// `ai.units(filter)`
fn lua_units(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    let f = read_filter(l, s, 1);
    let mut tested: i64 = 0;
    let len = s.scan(|world, st| {
        st.sorted.clear();
        for u in g.me.units_in(world) {
            tested += 1;
            let Some(c) = u.complex_unit_in(world) else { continue };
            let class = u.class_in(world);
            if !(u.hit_points() > 0) || !u.valid() || projectile_class(class) {
                continue;
            }
            let Some(key) = passes(&u, &f, class, || u.tile_xy().0 != NO_TILE && u.tile_in(world).is_some()) else {
                continue;
            };
            let activity = (f.idle >= 0 || f.action.is_some())
                .then(|| action(&c, contained(world, &c), c.class_in(world), || c.goal_in(world)));
            if f.idle >= 0 && (activity == Some(c"idle")) as c_int != f.idle {
                continue;
            }
            if f.built >= 0 && c.is_built() as c_int != f.built {
                continue;
            }
            if let Some(held) = f.held {
                if (held == c"lua") != st.held.contains(&(u.id() as i32)) {
                    continue;
                }
            }
            if let Some(act) = f.action {
                if Some(act) != activity {
                    continue;
                }
            }
            st.sorted.push(EeAiUnitsSortEntry { key, id: u.id() as i32 });
        }
        st.used = true;
        st.sorted.len()
    });
    push_sorted(l, s, scan_cost(tested, len), f.limit);
    1
}

/// `ai.seen(filter)`
fn lua_seen(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    let f = read_filter(l, s, 1);
    let mut tested: i64 = 0;
    let players = g.world.num_players().min(64);
    let gaia = g.gaia();
    let len = s.scan(|world, st| {
        st.sorted.clear();
        for p in 1..players {
            let Some(other) = g.world.player_in(world, p as usize) else { continue };
            if other.handle() == g.me.handle() || (f.player >= 0 && p as i32 != f.player) {
                continue;
            }
            if f.enemy >= 0 && (!g.is_ally(&other)) as c_int != f.enemy {
                continue;
            }
            for u in other.units_in(world) {
                tested += 1;
                let Some(c) = u.complex_unit_in(world) else { continue };
                let class = u.class_in(world);
                if !(u.hit_points() > 0) || contained(world, &c) || projectile_class(class) {
                    continue;
                }
                let shared = u.player_in(world).is_some_and(|owner| {
                    owner.handle() == g.me.handle() || (owner.handle() != gaia && g.is_ally(&owner))
                });
                let tile = (u.tile_xy().0 != NO_TILE).then(|| u.tile_in(world)).flatten();
                if !shared && !tile.is_some_and(|t| g.tile_seen(&t)) {
                    continue;
                }
                let Some(key) = passes(&u, &f, class, || tile.is_some()) else { continue };
                st.sorted.push(EeAiUnitsSortEntry { key, id: u.id() as i32 });
            }
        }
        st.used = true;
        st.sorted.len()
    });
    push_sorted(l, s, scan_cost(tested, len), f.limit);
    1
}

/// `ai.resources(filter)`
fn lua_resources(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    let f = read_filter(l, s, 1);
    let room = opt_bool(l, 1, c"has_room", false);
    let mut sorted = s.with_mut(|st| std::mem::take(&mut st.sorted));
    sorted.clear();
    let mut tested: i64 = 0;
    if let Some(gaia) = g.world.player(0) {
        let mut scan = crate::ai::next_scan::Scan::new(g.t, &gaia);
        while let Some((u, key)) = scan.next_matching(|world, u| {
            tested += 1;
            if !g.is_resource(&u, u.player_in(world))
                || u.tile_xy().0 == NO_TILE
                || !g.tile_explored(&u.tile_in(world)?)
            {
                return None;
            }
            if f.kind >= 0 && u.resource_type() as i32 - RESOURCE_FOOD as i32 != f.kind {
                return None;
            }
            let key = passes(&u, &f, u.class_in(world), || true)?;
            Some((u, key))
        }) {
            if room && !crate::ai::next_game::has_room(&g, &u) {
                continue;
            }
            sorted.push(EeAiUnitsSortEntry { key, id: u.id() as i32 });
        }
    }
    let len = sorted.len();
    s.with_mut(|st| {
        st.sorted = sorted;
        st.used = true;
    });
    push_sorted(l, s, scan_cost(tested, len), f.limit);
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
    if g.is_resource(u, u.player()) {
        let r = (u.resource_type() - RESOURCE_FOOD) as usize;
        set_str(l, c"kind", RESOURCE_KINDS[r]);
        set_int(l, c"amount", u.resource_amount() as i32);
        // a resource's hit points stand at 1 until it is first gathered from
        set_bool(l, c"untapped", u.hit_points() > 0);
        set_int(l, c"workers", crate::ai::next_game::assigned(g, u.handle()));
        set_bool(l, c"has_room", crate::ai::next_game::has_room(g, u));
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
    let mut act = action(&c, c.container_handle() != 0, c.class(), || c.goal());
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
    host_ops::facts(s, own.then(|| u.id() as i32), &c, &mut f);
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
    if let Some(container) = f.inside {
        set_int(l, c"inside", container);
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
        set_str(l, c"held", if f.held { c"lua" } else { c"engine" });
        if let Some(a) = c.last_attacker_id().and_then(|id| g.unit_by_id(id)) {
            if a.hit_points() > 0 && g.seen(&a) {
                set_int(l, c"attacker", a.id() as i32);
            }
        }
    }
}

/// `ai.unit(id)`
fn lua_unit(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_RECORD);
    let Some(g) = input.game() else {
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
fn lua_get(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    let n = read_ids(l, 1, s);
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
        let Some(u) = s.read(|world, st| g.known_in(world, st, st.ids[k])) else { continue };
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
fn lua_memory(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, _g, s);
    let f = read_filter(l, s, 1);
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
    let (n, mem_len) = s.scan(|world, st| {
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
                let class = class_at(world, r.unit_type);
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
        st.used = true;
        (n, st.memory.len() as i64)
    });
    l.charge(COST_CALL + mem_len * COST_SCAN + n as i64 * COST_RECORD / 3);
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
fn lua_tile(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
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
    let looked = s.with(|st| st.looked_ago(x, y, input.time() as i32));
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
    let mut events = [UnitsEvent::default(); MAX_EVENTS];
    let (s, n) = StateRef::enter(l, BindingEntry { player: me_ptr, used: true, events: Some(&mut events) });
    l.charge(COST_CALL + n as i64 * COST_ID * 3);
    l.create_table(n as c_int, 0);
    for (k, e) in events[..n].iter().enumerate() {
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
    StateRef::charged(l, me_of(l), COST_TILE * 2);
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
fn lua_strength(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    let n = read_ids(l, 1, s);
    charge(l, s, COST_CALL + n as i64 * COST_FIELD);
    let sum: i64 = s.read(|world, st| {
        st.ids[..n].iter().filter_map(|&id| g.known_in(world, st, id)).map(|u| i64::from(strength(&u))).sum()
    });
    l.push_integer(sum as i64);
    1
}

fn hold(l: LuaCtx<'_>, input: BindingWorld<'_>, take_it: bool) -> i32 {
    game!(l, input, g, s);
    let work = !take_it && opt_bool(l, 2, c"gather", false);
    let _ = work;
    let n_ids = read_ids(l, 1, s);
    charge(l, s, COST_CALL + n_ids as i64 * COST_ID);
    let n = s.update_held(n_ids, take_it, |world, state, k| g.own_in(world, state, state.ids[k])?.unit_id());
    l.push_integer(n as i64);
    1
}

/// `ai.take(ids)`
fn lua_take(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    hold(l, input, true)
}

/// `ai.release(ids)`
fn lua_release(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    hold(l, input, false)
}

/// `ai.reflex{naval_flee, danger, militia, held, memory_ms}`
fn lua_reflex(l: LuaCtx<'_>) -> i32 {
    let s = StateRef::charged(l, me_of(l), COST_CALL);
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
    let s = StateRef::charged(l, me_of(l), COST_CALL);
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
    let s = StateRef::charged(l, me_of(l), COST_TILE);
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
    let s = StateRef::of(l, me_of(l));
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
fn lua_mark(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let s = StateRef::charged(l, input.player, COST_CALL);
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
        until: input.time() + ms as i32,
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
        let size = host_ops::map_size(g.world.map().is_some());
        let now = g.world.game_time() as i32;
        s.scan(|world, st| danger_build(world, &g.world, &g.me, st, size, now));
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
fn lua_route(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    let Some(g) = input.game() else { return 0 };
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
fn lua_path_len(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    let Some(g) = input.game() else { return 0 };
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
fn lua_gatherers(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    game!(l, input, g, s);
    let mut counts: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    let mut tested: i64 = 0;
    s.read(|world, _| {
        for u in g.me.units_in(world) {
            tested += 1;
            let Some(c) = u.complex_unit_in(world) else { continue };
            let k = c.class_in(world).map_or(u64::MAX, |class| class.category());
            if u.hit_points() <= 0 || !(k == CAT_LAND_CITIZEN || k == CAT_NAVAL_CITIZEN) {
                continue;
            }
            if c.goal_in(world).is_none_or(|(kind, _)| kind != host_ops::GOAL_GATHER) {
                continue;
            }
            let target = crate::units::gather::resource_of_in(world, c.goal_handle());
            let id = UnitView::from_world_handle(world, target)
                .filter(|unit| unit.valid())
                .map_or(0, |unit| unit.id() as i32);
            if id != 0 {
                *counts.entry(id).or_insert(0) += 1;
            }
        }
    });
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

fn is_transport(class: &ClassView<'_>) -> bool {
    matches!(class.category(), 0x10 | 0x11 | 0x12 | 0x21 | 0x1d)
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

#[derive(Clone, Copy)]
enum Test {
    Any,
    Mobile,
    CanAttack,
    Citizen,
    Building,
    Gate,
}

fn passes_test(world: &crate::World, c: &UnitView<'_>, class: Option<ClassView<'_>>, t: Test) -> bool {
    let mobile = || !class.is_some_and(|k| is_building(&k)) && stats_velocity(c).is_some_and(|v| v > 0.0);
    match t {
        Test::Any => true,
        Test::Mobile => mobile(),
        Test::CanAttack => {
            // A missile base can also attack while holding its ICBM.
            mobile()
                || armed(c)
                || (0..c.cargo_len()).any(|i| {
                    c.cargo_id(i)
                        .and_then(|id| UnitView::from_world_id(world, id))
                        .and_then(|cargo| cargo.class_in(world))
                        .is_some_and(|k| k.family() == FAMILY_ICBM)
                })
        }
        Test::Citizen => class.is_some_and(|k| matches!(k.category(), CAT_LAND_CITIZEN | CAT_NAVAL_CITIZEN)),
        Test::Building => class.is_some_and(|k| is_building(&k)) && c.is_built(),
        Test::Gate => {
            use crate::units::kinds::{EE_CLASS_KIND_GATE, EE_UNIT_CLASS_KINDS};
            class.is_some_and(|k| {
                k.category() < 256 && EE_UNIT_CLASS_KINDS[k.category() as usize] & EE_CLASS_KIND_GATE != 0
            })
        }
    }
}

/// No command fires until the whole selection has been filtered. Record
/// the first refusal but keep later eligible ids in their original order.
fn own_units(g: &Game<'_>, s: StateRef, inside: bool, test: Test) -> (i32, i32) {
    let mut selected = s.with_mut(|st| std::mem::take(&mut st.ids2));
    selected.clear();
    let mut reason = OK;
    s.read(|world, st| {
        for &id in &st.ids {
            let unit = g.own_in(world, st, id).map(|c| (c, c.class_in(world)));
            let Some((c, class)) = unit.filter(|(_, class)| !projectile_class(*class)) else {
                if reason == OK {
                    reason = NOT_OWN;
                }
                continue;
            };
            if c.complex_fields().mIsDisabled
                || (!inside && (contained(world, &c) || c.tile_xy().0 == NO_TILE))
                || !passes_test(world, &c, class, test)
            {
                if reason == OK {
                    reason = CANNOT_DO;
                }
                continue;
            }
            let cid = c.id() as i32;
            if !selected.contains(&cid) {
                selected.push(cid);
            }
        }
    });
    let n = selected.len() as i32;
    s.with_mut(|st| st.ids2 = selected);
    (reason, n)
}

/// `EECPUnitsTraceCmd`: the `next.cmd` line (the FNV-1a of the units' ids)
fn trace_cmd(g: &Game<'_>, s: StateRef, verb: &str, reason: i32, count: i32, a: i32, b: i32) {
    if !crate::ai::personality::trace_on(g.me.player().ai_session()) {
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
    g.trace_line(Some("next"), "next.cmd", text.as_bytes());
}

/// `EECPUnitsRun`: the message run for the player on the units of `ids2` (the selection), which it takes
fn run(g: &Game<'_>, s: StateRef, m: &EeAiUnitsMessage, take_them: bool) {
    if !case_ops::clear_selection(&g.me) {
        return;
    }
    let n = s.with(|st| st.ids2.len());
    for k in 0..n {
        let c = s.read(|world, st| g.own_in(world, st, st.ids2[k]));
        if let Some(c) = c {
            // Re-read the group each time. Group updates can call back into the game.
            let group = g.me.player().objects.mActiveGroup.cast();
            crate::units::group_obj::add(&mut crate::units::group_host::GameGroups, group, c.handle());
            if take_them {
                take(s, &c);
            }
        }
    }
    let m = *m;
    case_ops::exec(g, &m);
}

/// `EECPUnitsBegin`: the ids at 1, the charge, the own units -> Some(the result's count) when refused
fn begin(l: LuaCtx<'_>, g: &Game<'_>, s: StateRef, inside: bool, test: Test, verb: &str) -> Option<i32> {
    let ids_count = read_ids(l, 1, s) as i64;
    charge(l, s, COST_COMMAND + ids_count * COST_ORDERED);
    let (reason, ids2_len) = own_units(g, s, inside, test);
    if ids2_len == 0 {
        let r = if reason == OK { BAD_ARGUMENT } else { reason };
        trace_cmd(g, s, verb, r, 0, 0, 0);
        return Some(result(l, r, 0, 0));
    }
    let t_now = g.world.game_time() as i32;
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
    ($l:ident, $input:ident, $g:ident, $s:ident, $inside:expr, $test:expr, $verb:expr) => {
        let $s = StateRef::of($l, $input.player);
        let Some($g) = $input.game() else {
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
fn lua_move(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Mobile, "move");
    let Some((x, y)) = xy_arg(l, &g, 2) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let queue = opt_bool(l, 4, c"queue", false);
    let forced = opt_bool(l, 4, c"forced", false);
    let formation = opt_bool(l, 4, c"formation", false);
    let m = message(
        EEMessageID::kMessagePathTo,
        Execution::Selection,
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
fn lua_attack(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::CanAttack, "attack");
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
    run(
        &g,
        s,
        &message(
            EEMessageID::kMessageAttackUnit,
            Execution::Selection,
            &[V::I(id as i64), V::I(queue as i64), V::I(0)],
        ),
        true,
    );
    done(l, &g, s, "attack", id, 0)
}

/// `ai.attack_ground(ids, x, y)`
fn lua_attack_ground(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::CanAttack, "attack_ground");
    let Some((x, y)) = xy_arg(l, &g, 2) else { return result(l, BAD_ARGUMENT, 0, 0) };
    run(
        &g,
        s,
        &message(
            EEMessageID::kMessageAttackGround,
            Execution::Selection,
            &[V::F(x as f32 + 0.5), V::F(y as f32 + 0.5)],
        ),
        true,
    );
    done(l, &g, s, "attack_ground", x, y)
}

/// `ai.gather(ids, resource, {queue})`: a resource on an explored tile with some left
fn lua_gather(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Citizen, "gather");
    let id = if is_int(l, 2) { int_at(l, 2) } else { 0 };
    let target = if id > 0 { UnitView::of(g.t, crate::world::unit::UnitKey::PlayerBucket(id as u32)) } else { None };
    let Some(target) = target.filter(|t| t.valid() && t.resource_amount() > 0) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    if !g.explored(&target) {
        trace_cmd(&g, s, "gather", UNEXPLORED, 0, id, 0);
        return result(l, UNEXPLORED, 0, 0);
    }
    let queue = opt_bool(l, 3, c"queue", false);
    run(
        &g,
        s,
        &message(EEMessageID::kMessageGatherResource, Execution::Selection, &[V::I(id as i64), V::I(queue as i64)]),
        true,
    );
    done(l, &g, s, "gather", id, 0)
}

/// `EECPUnitsNewBuilding`: the newest own building of a class whose tile is (x, y), else the first such pending
/// foundation (0: none)
fn new_building(g: &Game<'_>, state: StateRef, unit_type: i32, x: i32, y: i32, above: i32) -> i32 {
    let mut best = state.read(|world, _| {
        let mut best = 0;
        for u in g.me.units_in(world) {
            let (ux, uy) = u.tile_xy();
            let id = u.id() as i32;
            if u.class_in(world).map_or(-1, |c| c.unit_type() as i32) == unit_type
                && ux == x as i64
                && uy == y as i64
                && id > above
                && id > best
            {
                best = id;
            }
        }
        best
    });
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

fn class_arg(l: LuaCtx<'_>, s: StateRef, i: i32) -> i32 {
    units_lua::class_arg(l, i, |name| class_by_name(l, s, name))
}

/// `ai.build(ids, type, x, y, {queue})` -> ..., the foundation's id: the citizens build it (it is the script's)
fn lua_build(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Citizen, "build");
    let unit_type = class_arg(l, s, 2);
    let tech = s.read(|world, _| {
        class_at(world, unit_type).filter(|c| is_building(c) || host_ops::land_building(c)).map(|c| c.technology())
    });
    let Some(tech) = tech.filter(|_| is_int(l, 3) && is_int(l, 4)) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let (x, y) = (int_at(l, 3), int_at(l, 4));
    if !crate::units::player_kind::own_can_produce(g.me_ptr.0, tech as i32, 0x20, 1, true, 3, None) {
        trace_cmd(&g, s, "build", CANNOT_AFFORD, 0, unit_type, x);
        return result(l, CANNOT_AFFORD, 0, 0);
    }
    if !host_ops::can_place(g.me_ptr, unit_type, x, y) {
        trace_cmd(&g, s, "build", CANNOT_PLACE, 0, unit_type, x);
        return result(l, CANNOT_PLACE, 0, 0);
    }
    let before = s.read(|world, _| g.me.units_in(world).map(|u| u.id() as i32).fold(0, i32::max));
    let queue = opt_bool(l, 5, c"queue", false);
    run(
        &g,
        s,
        &message(
            EEMessageID::kMessageBuildUnit,
            Execution::Selection,
            &[V::P(x as f32, y as f32), V::I(tech), V::I(queue as i64)],
        ),
        true,
    );
    let new = new_building(&g, s, unit_type, x, y, before);
    if new != 0 {
        if let Some(c) = g.own(s, new) {
            take(s, &c);
        }
    }
    let n = ids_len(s);
    let reason = if new != 0 { OK } else { CANNOT_PLACE };
    trace_cmd(&g, s, "build", reason, n, unit_type, new);
    result(l, reason, if new != 0 { n } else { 0 }, new)
}

/// `ai.repair(ids, target)` and `ai.heal(ids, target)`: an own or allied unit
fn repair_heal(l: LuaCtx<'_>, input: BindingWorld<'_>, heal: bool) -> i32 {
    let verb = if heal { "heal" } else { "repair" };
    command!(l, input, g, s, false, if heal { Test::Any } else { Test::Citizen }, verb);
    let id = forwarded_arg(l, s, 2);
    if !g.alive(id).and_then(|t| t.player()).is_some_and(|p| g.is_ally(&p)) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let m = if heal {
        message(EEMessageID::kMessageHealUnit, Execution::Selection, &[V::I(id as i64)])
    } else {
        let queue = opt_bool(l, 3, c"queue", false);
        message(EEMessageID::kMessageRepairUnit, Execution::Selection, &[V::I(id as i64), V::I(queue as i64)])
    };
    run(&g, s, &m, true);
    done(l, &g, s, verb, id, 0)
}

/// `ai.repair(ids, target)`
fn lua_repair(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    repair_heal(l, input, false)
}

/// `ai.heal(ids, target)`
fn lua_heal(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    repair_heal(l, input, true)
}

/// `ai.garrison(ids, building)` / `ai.load(ids, transport)`
fn load_into(l: LuaCtx<'_>, input: BindingWorld<'_>, garrison: bool) -> i32 {
    let verb = if garrison { "garrison" } else { "load" };
    command!(l, input, g, s, false, Test::Any, verb);
    let id = forwarded_arg(l, s, 2);
    let into = g.own(s, id).filter(|c| match c.class() {
        Some(k) if garrison => k.unit_class().fields.mGarrisonCapacity > 0,
        Some(k) => is_transport(&k),
        None => false,
    });
    let Some(into) = into else { return result(l, BAD_ARGUMENT, 0, 0) };
    s.with_mut(|st| st.ids2.retain(|&k| k != id));
    let before = into.cargo_len() as i32;
    let kind = if garrison { EEMessageID::kMessageLoadGarrison } else { EEMessageID::kMessageLoadTransport };
    run(&g, s, &message(kind, Execution::Selection, &[V::I(id as i64), V::I(-1), V::I(0)]), true);
    take(s, &into);
    done(l, &g, s, verb, id, before)
}

/// `ai.garrison(ids, building)`
fn lua_garrison(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    load_into(l, input, true)
}

/// `ai.load(ids, transport)`
fn lua_load(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    load_into(l, input, false)
}

/// `ai.unload(containers, x, y)`
fn lua_unload(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Any, "unload");
    let Some((x, y)) = xy_arg(l, &g, 2) else { return result(l, BAD_ARGUMENT, 0, 0) };
    run(
        &g,
        s,
        &message(
            EEMessageID::kMessageUnloadTransport,
            Execution::Selection,
            &[V::I(first_id(s)), V::I(x as i64), V::I(y as i64)],
        ),
        true,
    );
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
    l.to_cstr(i)
        .map_or(-1, |s| crate::ai::names_db::tech_by_name(&crate::ai::lua_host::session(l), s.to_bytes()) as i32)
}

/// `ai.train(buildings, type, n)` / `ai.research(buildings, tech)`: the queue of the least busy of the buildings
fn queue(l: LuaCtx<'_>, input: BindingWorld<'_>, train: bool) -> i32 {
    let verb = if train { "train" } else { "research" };
    command!(l, input, g, s, false, Test::Building, verb);
    let mut tech: i32 = -1;
    if train {
        let ty = class_arg(l, s, 2);
        tech = s.read(|w, _| class_at(w, ty).map_or(-1, |c| c.technology() as i32));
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
        run(
            &g,
            s,
            &message(
                EEMessageID::kMessageResearchTechnology,
                Execution::Selection,
                &[V::I(first), V::I(tech as i64), V::I(0)],
            ),
            false,
        );
    }
    let queued = queued_at(&g, s) - before;
    let reason = if queued > 0 { OK } else { CANNOT_AFFORD };
    trace_cmd(&g, s, verb, reason, queued, tech, n);
    result(l, reason, queued.max(0), 0)
}

/// `ai.train(buildings, type, n)`
fn lua_train(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    queue(l, input, true)
}

/// `ai.research(buildings, tech)`
fn lua_research(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    queue(l, input, false)
}

/// `ai.stance(ids, n)`: the behaviour table's index
fn lua_stance(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Any, "stance");
    if !is_int(l, 2) || l.to_integer(2) < 0 || !host_ops::behavior_valid(l.to_integer(2) as u32 as usize) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let n = int_at(l, 2);
    run(&g, s, &message(EEMessageID::kMessageSetUnitBehavior, Execution::Selection, &[V::I(n as i64)]), true);
    done(l, &g, s, "stance", n, 0)
}

/// `ai.stop(ids)`, `ai.explore(ids)`, `ai.delete(ids)`
fn plain(l: LuaCtx<'_>, input: BindingWorld<'_>, verb: &'static str) -> i32 {
    let (inside, test, msg, take_them) = match verb {
        "stop" => (false, Test::Any, EEMessageID::kMessageStopActiveGroup, true),
        "explore" => (false, Test::Mobile, EEMessageID::kMessageExplore, true),
        _ => (true, Test::Any, EEMessageID::kMessageKillUnit, false),
    };
    command!(l, input, g, s, inside, test, verb);
    let m = if msg == EEMessageID::kMessageKillUnit {
        message(msg, Execution::Selection, &[V::I(1)])
    } else {
        message(msg, Execution::Selection, &[])
    };
    run(&g, s, &m, take_them);
    done(l, &g, s, verb, 0, 0)
}

/// `ai.stop(ids)`
fn lua_stop(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    plain(l, input, "stop")
}

/// `ai.explore(ids)`
fn lua_explore(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    plain(l, input, "explore")
}

/// `ai.delete(ids)`
fn lua_delete(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    plain(l, input, "delete")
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
fn lua_rally(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Building, "rally");
    let (target, x, y) = match place_or_unit(l, &g, s, 2, true) {
        Ok(v) => v,
        Err(r) => return result(l, r, 0, 0),
    };
    // the message sets the rally of the selected buildings of the named one's type
    let n = ids_len(s);
    let m = message(
        EEMessageID::kMessageSetRallyGoal,
        Execution::Selection,
        &[V::P(x as f32 + 0.5, y as f32 + 0.5), V::I(target as i64), V::I(first_id(s)), V::I(0)],
    );
    run(&g, s, &m, false);
    trace_cmd(&g, s, "rally", OK, n, x, y);
    result(l, OK, n, 0)
}

/// `ai.cancel(buildings, type or tech)`: one of it out of their queues
fn lua_cancel(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Building, "cancel");
    let mut tech: i32 = -1;
    if l.type_of(2) == LUA_TSTRING {
        let ty = class_arg(l, s, 2);
        tech = s.read(|w, _| class_at(w, ty).map(|c| c.technology() as i32)).unwrap_or_else(|| tech_by_name(l, 2));
    } else if is_int(l, 2) {
        tech = int_at(l, 2);
    }
    if tech < 0 {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let m = message(
        EEMessageID::kMessageRemoveTechnology,
        Execution::Selection,
        &[V::I(first_id(s)), V::I(tech as i64), V::I(0), V::I(0)],
    );
    run(&g, s, &m, false);
    done(l, &g, s, "cancel", tech, 0)
}

/// `ai.formation(ids, kind)`
fn lua_formation(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Mobile, "formation");
    if !is_int(l, 2) || !(0..=16).contains(&l.to_integer(2)) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let k = int_at(l, 2);
    run(&g, s, &message(EEMessageID::kMessageChangeFormation, Execution::Selection, &[V::I(k as i64), V::I(1)]), true);
    done(l, &g, s, "formation", k, 0)
}

/// `ai.pack(ids, on)` and `ai.lock(ids, on)`
fn switch(l: LuaCtx<'_>, input: BindingWorld<'_>, lock: bool) -> i32 {
    let verb = if lock { "lock" } else { "pack" };
    command!(l, input, g, s, false, if lock { Test::Gate } else { Test::Any }, verb);
    let on = l.to_boolean(2);
    let msg = if lock { EEMessageID::kMessageLockUnlock } else { EEMessageID::kMessagePackUnpack };
    run(&g, s, &message(msg, Execution::Selection, &[V::I(on as i64)]), !lock);
    done(l, &g, s, verb, l.to_boolean(2) as i32, 0)
}

/// `ai.pack(ids, on)`
fn lua_pack(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    switch(l, input, false)
}

/// `ai.lock(ids, on)`
fn lua_lock(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    switch(l, input, true)
}

/// `ai.dropoff(ids, building)` and `ai.farm(ids, granary or farm, {queue})`
fn to_building(l: LuaCtx<'_>, input: BindingWorld<'_>, farm: bool) -> i32 {
    let verb = if farm { "farm" } else { "dropoff" };
    command!(l, input, g, s, false, Test::Citizen, verb);
    let id = forwarded_arg(l, s, 2);
    let to = g.own(s, id);
    let m = if farm {
        if to.is_none() {
            return result(l, BAD_ARGUMENT, 0, 0);
        }
        let queue = opt_bool(l, 3, c"queue", false);
        message(EEMessageID::kMessageSmartFarmers, Execution::Selection, &[V::I(id as i64), V::I(queue as i64)])
    } else {
        if !to.is_some_and(|c| c.is_built()) {
            return result(l, BAD_ARGUMENT, 0, 0);
        }
        message(EEMessageID::kMessageDropoffResource, Execution::Selection, &[V::I(id as i64)])
    };
    run(&g, s, &m, true);
    done(l, &g, s, verb, id, 0)
}

/// `ai.dropoff(ids, building)`
fn lua_dropoff(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    to_building(l, input, false)
}

/// `ai.farm(ids, granary or farm, {queue})`
fn lua_farm(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    to_building(l, input, true)
}

/// `ai.replant(granary)` -> ok: the granary's missing field foundations laid again
fn lua_replant(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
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
    let t_now = g.world.game_time() as i32;
    let allowed = s.with_mut(|st| {
        st.ids2.clear();
        st.ids2.push(id);
        st.within_limits(1, t_now)
    });
    if !allowed {
        return result(l, LIMIT, 0, 0);
    }
    case_ops::exec(&g, &message(EEMessageID::kMessageReplantFarms, Execution::AsIs, &[V::I(id as i64)]));
    trace_cmd(&g, s, "replant", OK, 1, id, 0);
    result(l, OK, 1, 0)
}

/// `ai.cast(ids, tech, target)` / `ai.cast(ids, tech, x, y)`: a power or calamity by the first caster that can
fn lua_cast(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Any, "cast");
    let tech = if l.type_of(2) == LUA_TSTRING {
        tech_by_name(l, 2)
    } else if is_int(l, 2) {
        int_at(l, 2)
    } else {
        -1
    };
    if tech < 0 || s.read(|world, _| tech_ops::player_node_in(world, &g.me, tech)).is_none() {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let (target, x, y) = match place_or_unit(l, &g, s, 3, false) {
        Ok(v) => v,
        Err(r) => return result(l, r, 0, 0),
    };
    let m = message(
        EEMessageID::kMessageCastCalamity,
        Execution::Selection,
        &[V::I(first_id(s)), V::I(target as i64), V::I(x as i64), V::I(y as i64), V::I(tech as i64)],
    );
    run(&g, s, &m, true);
    done(l, &g, s, "cast", tech, target)
}

/// `ai.patrol(ids, {{x, y}, ...})`: the mobile units patrol through 2..8 points
fn lua_patrol(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Mobile, "patrol");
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
        run(&g, s, &message(EEMessageID::kMessageAddPatrolPoint, Execution::Selection, &[V::P(p.0, p.1)]), true);
    }
    let first = (points[0].0 as i32) * 10000 + points[0].1 as i32;
    done(l, &g, s, "patrol", n, first)
}

const NOT_IN_EPOCH: i32 = 10;

/// `ai.wall(ids, type, x1, y1, x2, y2)`: the citizens lay a straight wall of the class between the two tiles, as a
/// human's drag does (EEPlanWall); n = the citizens sent
fn lua_wall(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    command!(l, input, g, s, false, Test::Citizen, "wall");
    // the class: "wall" (or nil) is the epoch's wall as the classic wall manager takes it (GetWallClass)
    let named = l.type_of(2) == LUA_TNIL || (l.type_of(2) == LUA_TSTRING && l.str_eq(2, c"wall"));
    let unit_type = if named && g.me.tech_tree().is_some() { world_ops::wall_class(&g) } else { class_arg(l, s, 2) };
    let tech = s.read(|world, _| class_at(world, unit_type).filter(|c| c.wall()).map(|c| c.technology()));
    let Some(tech) = tech.filter(|_| (3..=6).all(|i| is_int(l, i))) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let (x1, y1, x2, y2) = (int_at(l, 3), int_at(l, 4), int_at(l, 5), int_at(l, 6));
    let on_map = |x: i32, y: i32| g.world.map().is_some_and(|m| m.tile(x as i64, y as i64).is_some());
    if !on_map(x1, y1) || !on_map(x2, y2) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    // (no CanProduce: EEPlanWall and EEBuildWall check the placement and pay the pieces; a wall tech is never
    // "available" the production way for a computer player)
    let Some(node) = s.read(|world, _| tech_ops::player_node_in(world, &g.me, tech as i32)) else {
        trace_cmd(&g, s, "wall", NOT_IN_EPOCH, 0, unit_type, 0);
        return result(l, NOT_IN_EPOCH, 0, 0);
    };
    if !crate::cp::player_game::can_afford_in(
        s.owner,
        g.me_ptr.0,
        crate::cp::player_game::AffordQuery { node: node.to_raw(), unit_type: 0x20, count: 1 },
    ) {
        trace_cmd(&g, s, "wall", CANNOT_AFFORD, 0, unit_type, x1);
        return result(l, CANNOT_AFFORD, 0, 0);
    }
    let me_id = g.me.id() as i64;
    let m = message(
        EEMessageID::kMessageBuildWall,
        Execution::Selection,
        &[V::P(x1 as f32, y1 as f32), V::P(x2 as f32, y2 as f32), V::I(tech), V::I(me_id)],
    );
    run(&g, s, &m, true);
    done(l, &g, s, "wall", unit_type, x1 * 10000 + y1)
}

// ---------------------------------------------------------------------------------------------------------------
// The searches over the player's units, the map and the classic's information cheat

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
fn lua_drop_site(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, 500);
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let Some(g) = input.game() else { return 0 };
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let food = l.type_of(3) == LUA_TSTRING && l.str_eq(3, c"food");
    let mut best = None;
    s.read(|world, _| {
        for u in g.me.units_in(world) {
            let Some(class) = u.class_in(world) else { continue };
            let k = class.unit_type();
            if k != TYPE_TOWN_CENTER && k != TYPE_CAPITOL && k != TYPE_SETTLEMENT && !(food && k == TYPE_GRANARY) {
                continue;
            }
            if !u.complex_unit_in(world).is_some_and(|c| c.is_built())
                || !(u.hit_points() > 0)
                || u.tile_xy().0 == NO_TILE
                || u.tile_in(world).is_none()
            {
                continue;
            }
            let half = tile_size(&class) / 2;
            let (ux, uy) = u.tile_xy();
            let d = d2(ux as i32 + half, uy as i32 + half, x, y);
            let better = match &best {
                None => true,
                Some((id, bd, _, _, _)) => d < *bd || (d == *bd && u.id() < *id),
            };
            if better {
                best = Some((u.id(), d, half, ux, uy));
            }
        }
    });
    let Some((id, d, half, bx, by)) = best else { return 0 };
    l.push_integer(id as i64);
    l.push_integer(isqrt_up(d) as i64);
    l.push_integer((bx as i32 + half) as i64);
    l.push_integer((by as i32 + half) as i64);
    4
}

/// `ai.enemy_force(player, x, y, r)` -> n, hp, attack: the player's land soldiers within r tiles, seen or not;
/// only for an AI that "sees_all"
fn lua_enemy_force(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    if !crate::ai::next_game::capabilities_in(s.owner, me_ptr).is_some_and(|e| e.sees_all)
        || !(1..=4).all(|i| is_int(l, i))
    {
        return 0;
    }
    let Some(g) = input.game() else { return 0 };
    let p = l.to_integer(1);
    if p < 0 || p as u64 >= g.world.num_players() {
        return 0;
    }
    let Some(other) = g.world.player(p as usize) else { return 0 };
    let (x, y, r) = (int_at(l, 2), int_at(l, 3), int_at(l, 4));
    let (mut n, mut hp, mut attack, mut scanned): (i32, i32, i32, i64) = (0, 0, 0, 0);
    s.read(|world, _| {
        for u in other.units_in(world) {
            scanned += 1;
            let Some(st) = u.stats() else { continue };
            let Some(class) = u.class_in(world) else { continue };
            if u.complex_unit_handle_in(world) == 0 || !(u.hit_points() > 0) || attack_of(&st) == 0.0 {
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
    });
    charge(l, s, scanned * COST_SCAN);
    l.push_integer(n as i64);
    l.push_integer(hp as i64);
    l.push_integer(attack as i64);
    3
}

/// `ai.player_file(player)` -> {gatherers, types, military, strength}: the classic's intelligence file of a player
/// (every unit alive, seen or not); only for an AI that "sees_all"
fn lua_player_file(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    if !crate::ai::next_game::capabilities_in(s.owner, me_ptr).is_some_and(|e| e.sees_all) || !is_int(l, 1) {
        return 0;
    }
    let Some(g) = input.game() else { return 0 };
    let p = l.to_integer(1);
    if p < 0 || p as u64 >= g.world.num_players() {
        return 0;
    }
    let Some(other) = g.world.player(p as usize) else { return 0 };
    let (mut gatherers, mut scanned): (i32, i64) = (0, 0);
    let mut count = [0 as i32; 4];
    let mut strength = [0 as i32; 4]; // land, sea, air, space
    let mut types: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    let n_types = s.scan(|world, st| {
        for u in other.units_in(world) {
            scanned += 1;
            let Some(c) = u.class_in(world) else { continue };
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
        let name = type_name_copy(l, s, e.id);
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

/// TEST ONLY (EE_AI_TEST_SPAWN=1): `ai.test_town(player)` -> x, y of the player's first town centre or capitol
/// (fog ignored); off: nil
fn lua_test_town(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    let Some(g) = input.game() else { return 0 };
    if !g.me.player().ai_session().inputs().test_spawn
        || !is_int(l, 1)
        || l.to_integer(1) < 0
        || l.to_integer(1) as u64 >= g.world.num_players()
    {
        return 0;
    }
    let Some(p) = g.world.player(l.to_integer(1) as usize) else { return 0 };
    let point = s.read(|world, _| {
        p.units_in(world).find_map(|u| {
            let c = u.class_in(world)?;
            if (c.unit_type() == TYPE_TOWN_CENTER || c.unit_type() == TYPE_CAPITOL) && u.hit_points() > 0 {
                let half = tile_size(&c) / 2;
                let (x, y) = u.tile_xy();
                return Some((x as i32 + half, y as i32 + half));
            }
            None
        })
    });
    if let Some((x, y)) = point {
        l.push_integer(i64::from(x));
        l.push_integer(i64::from(y));
        return 2;
    }
    0
}

/// `ai.find_site(type, x, y, {min, max, safe, margin, far})` -> x, y: the nearest explored tile where the class
/// can be placed, ring by ring; nil: none
fn lua_find_site(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    let Some(g) = input.game() else { return 0 };
    let unit_type = class_arg(l, s, 1);
    let Some(size) = s.read(|world, _| class_at(world, unit_type).map(|c| tile_size(&c))) else { return 0 };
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
                if host_ops::can_place(me_ptr, unit_type, tx, ty)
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
fn lua_shore(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    let Some(g) = input.game() else { return 0 };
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
    let (w, h) = host_ops::map_size(true);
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
                if !map.tile(tx as i64, ty as i64).is_some_and(|t| g.tile_explored(&t)) {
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

/// `ai.looked_ago(x, y)`: game ms since a unit of the player or an ally was near the tile (upstream intel.c's
/// `intel_looked_ago`, 6x6-tile cells and 8 tiles), 0xffffffff when never (and off the map).
fn lua_looked_ago(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let s = StateRef::of(l, input.player);
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) {
        l.push_integer(i64::from(u32::MAX));
        return 1;
    }
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let t_now = input.time() as i32;
    let v = s.with(|st| st.looked_ago(x, y, t_now));
    l.push_integer(i64::from(v));
    1
}

/// `ai.can_unload(id, x, y)`: whether the transport/garrison can unload at the tile
fn lua_can_unload(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let s = StateRef::of(l, input.player);
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) || !is_int(l, 3) {
        l.push_boolean(false);
        return 1;
    }
    let (id, x, y) = (int_at(l, 1), int_at(l, 2), int_at(l, 3));
    l.push_boolean(crate::units::cls_host::can_unload_unit(
        id as usize as u64,
        x,
        y,
    ));
    1
}

/// `EECPUnitsBegin` with the ids at argument `at` (the airport verbs take their verb first)
fn begin_at(
    l: LuaCtx<'_>,
    g: &Game<'_>,
    s: StateRef,
    at: i32,
    inside: bool,
    test: Test,
    verb: &str,
) -> Option<i32> {
    let ids_count = read_ids(l, at, s) as i64;
    charge(l, s, COST_COMMAND + ids_count * COST_ORDERED);
    let (reason, ids2_len) = own_units(g, s, inside, test);
    if ids2_len == 0 {
        let r = if reason == OK { BAD_ARGUMENT } else { reason };
        trace_cmd(g, s, verb, r, 0, 0, 0);
        return Some(result(l, r, 0, 0));
    }
    let t_now = g.world.game_time() as i32;
    if !s.with_mut(|st| st.within_limits(ids2_len, t_now)) {
        trace_cmd(g, s, verb, LIMIT, 0, 0, 0);
        return Some(result(l, LIMIT, 0, 0));
    }
    None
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
fn lua_air(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    let Some(g) = input.game() else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    if l.type_of(1) != LUA_TSTRING {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    if l.str_eq(1, c"scramble") {
        charge(l, s, COST_COMMAND);
        let id = if is_int(l, 2) { int_at(l, 2) } else { 0 };
        let Some(u) = g.own(s, id) else {
            return result(l, NOT_OWN, 0, 0);
        };
        let Some((x, y)) = xy_arg(l, &g, 3) else {
            return result(l, BAD_ARGUMENT, 0, 0);
        };
        // the aircraft alone (not the active group): the message names it
        let m = message(
            EEMessageID::kMessageScrambleAircraft,
            Execution::AsIs,
            &[V::I(x as i64), V::I(y as i64), V::I(u.id() as i64)],
        );
        case_ops::exec(&g, &m);
        trace_cmd(&g, s, "scramble", OK, 1, x, y);
        return result(l, OK, 1, u.id() as i32);
    }
    if l.str_eq(1, c"clear") || l.str_eq(1, c"clear_commands") {
        if let Some(r) = begin_at(l, &g, s, 2, false, Test::Building, "clear_airport") {
            return r;
        }
        let m = message(EEMessageID::kMessageClearAirportCommands, Execution::Selection, &[]);
        run(&g, s, &m, false);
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
            EEMessageID::kMessageSetAirportCommand,
            Execution::Selection,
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
    let m = message(
        EEMessageID::kMessageReturnToBase,
        Execution::Selection,
        &[V::I(base as i64), V::I(keep as i64)],
    );
    run(&g, s, &m, false);
    done(l, &g, s, "rebase", base, keep as i32)
}

/// `ai.resign()`: the player out of the game as the game's own resign (`EEMResign`: the player removed, the others
/// told); true when queued (an observer, or a second call, is refused). The resign runs at the next safe point
/// between simulation steps, as upstream's `g_resign_queue` does.
fn lua_resign(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let s = StateRef::of(l, input.player);
    charge(l, s, COST_COMMAND);
    let Some(g) = input.game() else {
        l.push_boolean(false);
        return 1;
    };
    if g.me.observer() {
        l.push_boolean(false);
        return 1;
    }
    crate::ai::resign::push(g.me_ptr.0);
    l.push_boolean(true);
    1
}

/// `ai.offer(to, kind[, vs][, tribute])`: queue a diplomacy offer for another player's AI - `"ally"` against the
/// common enemy `vs`, or `"capitulate"` with the tribute `tribute` - and say whether it was queued.
fn lua_offer(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let s = StateRef::of(l, input.player);
    charge(l, s, COST_CALL);
    let Some(g) = input.game() else {
        l.push_boolean(false);
        return 1;
    };
    let me = g.me.id();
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
        (0, l.to_integer(3))
    };
    let ok = to > 0 && to < 64 && to as u64 != u64::from(me);
    if ok {
        crate::ai::offer::push(crate::ai::offer::Offer {
            from: me as u8,
            to: to as u8,
            kind,
            vs,
            tribute,
            at: input.time() as i32,
        });
    }
    l.push_boolean(ok);
    1
}

/// `ai.offers()`: the diplomacy offers made to this player since its last call, taken off the queue: each
/// `{from, kind = "ally"|"capitulate", vs, tribute}`.
fn lua_offers(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let s = StateRef::of(l, input.player);
    charge(l, s, COST_CALL);
    let Some(g) = input.game() else {
        l.create_table(0, 0);
        return 1;
    };
    let offers = crate::ai::offer::take(g.me.id() as u8, input.time() as i32);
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

#[cfg(not(test))]
fn let_out_now(building: u64, cargo: u64) -> bool {
    let mut h = crate::units::cu_body::game::Game::default();
    crate::units::cu_cargo::unload_cargo_now(&mut h, building, cargo)
}

#[cfg(test)]
fn let_out_now(_building: u64, _cargo: u64) -> bool {
    false
}

/// `ai.let_out(container, n[, "citizen"])`: up to n units out of a building/transport, the last in first, one at a
/// time beside it (upstream's `unit_let_out`, the click on a held unit's icon); `"citizen"` lets only citizens out.
fn lua_let_out(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) {
        l.push_integer(0);
        return 1;
    }
    let id = int_at(l, 1) as u32;
    let want = int_at(l, 2).max(0) as usize;
    let citizens = l.str_eq(3, c"citizen");
    let Some(g) = input.game() else {
        l.push_integer(0);
        return 1;
    };
    let Some(u) = g.unit(id as u64) else {
        l.push_integer(0);
        return 1;
    };
    let mut list = Vec::new();
    for i in (0..u.cargo_len()).rev() {
        let ch = u.cargo_handle(i);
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

/// `EECPUnitsResign`: the queued player's own `EEMResign` run at the safe point between simulation steps.
pub fn resign_run(
    owner: &dyn crate::world::game_hooks::GameWorld,
    commands: &dyn CommandExecutor,
    shared: &crate::world::game_hooks::SharedWorld,
) {
    let m = message(EEMessageID::kMessageResign, Execution::Borrowed, &[]);
    commands.execute(owner, &m, 0xfd, shared);
}

// ---------------------------------------------------------------------------------------------------------------
// The registration (EECPUnitsOpen before; lane A, round 3): the `ai` table's functions in the C++ table's order (the
// table's layout in Lua is unchanged), each a closure over the computer player (a light userdata upvalue)

#[derive(Clone, Copy)]
enum Binding {
    Local(fn(LuaCtx<'_>) -> i32),
    World(fn(LuaCtx<'_>, BindingWorld<'_>) -> i32),
}

impl Binding {
    fn call(self, l: LuaCtx<'_>, commands: &dyn CommandExecutor) -> i32 {
        match self {
            Self::Local(f) => f(l),
            Self::World(f) => crate::ai::lua_host::with_binding_read(l, |world| {
                let token = world.expect("world binding installed on a game script");
                f(
                    l,
                    BindingWorld {
                        commands: Some((commands, crate::ai::lua_host::binding_owner(l))),
                        ..BindingWorld::new(token, me_of(l))
                    },
                )
            }),
        }
    }
}

const UNITS_FUNCTION_COUNT: usize = 106;

static UNITS_FUNCTIONS: [(&CStr, Binding); UNITS_FUNCTION_COUNT] = [
    (c"me", Binding::World(lua_me)),
    (c"time", Binding::World(lua_time)),
    (c"players", Binding::World(lua_players)),
    (c"map", Binding::World(lua_map)),
    (c"units", Binding::World(lua_units)),
    (c"unit", Binding::World(lua_unit)),
    (c"get", Binding::World(lua_get)),
    (c"seen", Binding::World(lua_seen)),
    (c"memory", Binding::World(lua_memory)),
    (c"resources", Binding::World(lua_resources)),
    (c"tile", Binding::World(lua_tile)),
    (c"looked_ago", Binding::World(lua_looked_ago)),
    (c"class", Binding::World(more::lua_class)),
    (c"can_hurt", Binding::World(more::lua_can_hurt)),
    (c"can_unload", Binding::World(lua_can_unload)),
    (c"damage", Binding::World(more::lua_damage)),
    (c"toggle", Binding::World(more::lua_toggle)),
    (c"scen_targets", Binding::World(more::lua_scen_targets)),
    (c"wonders", Binding::World(more::lua_wonders)),
    (c"events", Binding::Local(lua_events)),
    (c"can_place", Binding::Local(more::lua_can_place)),
    (c"reach", Binding::Local(lua_reach)),
    (c"strength", Binding::World(lua_strength)),
    (c"move", Binding::World(lua_move)),
    (c"attack", Binding::World(lua_attack)),
    (c"attack_ground", Binding::World(lua_attack_ground)),
    (c"gather", Binding::World(lua_gather)),
    (c"build", Binding::World(lua_build)),
    (c"repair", Binding::World(lua_repair)),
    (c"garrison", Binding::World(lua_garrison)),
    (c"load", Binding::World(lua_load)),
    (c"unload", Binding::World(lua_unload)),
    (c"train", Binding::World(lua_train)),
    (c"research", Binding::World(lua_research)),
    (c"stance", Binding::World(lua_stance)),
    (c"stop", Binding::World(lua_stop)),
    (c"explore", Binding::World(lua_explore)),
    (c"delete", Binding::World(lua_delete)),
    (c"take", Binding::World(lua_take)),
    (c"release", Binding::World(lua_release)),
    (c"reflex", Binding::Local(lua_reflex)),
    (c"test_spawn", Binding::World(more::lua_test_spawn)),
    (c"test_town", Binding::World(lua_test_town)),
    (c"danger", Binding::Local(lua_danger)),
    (c"danger_box", Binding::Local(lua_danger_box)),
    (c"mark", Binding::World(lua_mark)),
    (c"route", Binding::World(lua_route)),
    (c"find_site", Binding::World(lua_find_site)),
    (c"heal", Binding::World(lua_heal)),
    (c"rally", Binding::World(lua_rally)),
    (c"cancel", Binding::World(lua_cancel)),
    (c"improve", Binding::World(more::lua_improve)),
    (c"improve_cost", Binding::World(more::lua_improve_cost)),
    (c"formation", Binding::World(lua_formation)),
    (c"pack", Binding::World(lua_pack)),
    (c"dropoff", Binding::World(lua_dropoff)),
    (c"farm", Binding::World(lua_farm)),
    (c"cast", Binding::World(lua_cast)),
    (c"replant", Binding::World(lua_replant)),
    (c"path_len", Binding::World(lua_path_len)),
    (c"drop_site", Binding::World(lua_drop_site)),
    (c"shore", Binding::World(lua_shore)),
    (c"water_sites", Binding::World(more::lua_water_sites)),
    (c"area", Binding::World(more::lua_area)),
    (c"garrison_fill", Binding::World(more::lua_garrison_fill)),
    (c"enemy_force", Binding::World(lua_enemy_force)),
    (c"player_file", Binding::World(lua_player_file)),
    (c"area_point", Binding::Local(more::lua_area_point)),
    (c"forest_point", Binding::World(more::lua_forest_point)),
    (c"hill_point", Binding::World(more::lua_hill_point)),
    (c"choke_point", Binding::World(more::lua_choke_point)),
    (c"wall_path", Binding::World(more::lua_wall_path)),
    (c"wall_route", Binding::World(more::lua_wall_route)),
    (c"wall_route_result", Binding::Local(more::lua_wall_route_result)),
    (c"wall_line", Binding::Local(more::lua_wall_line)),
    (c"wall_stretches", Binding::World(more::lua_wall_stretches)),
    (c"enemy_near", Binding::World(more::lua_enemy_near)),
    (c"unexplored", Binding::World(more::lua_unexplored)),
    (c"config", Binding::Local(lua_config)),
    (c"used", Binding::Local(more::lua_used)),
    (c"wall", Binding::World(lua_wall)),
    (c"gate", Binding::World(more::lua_gate)),
    (c"lock", Binding::World(lua_lock)),
    (c"tribute", Binding::World(more::lua_tribute)),
    (c"trade", Binding::World(more::lua_trade)),
    (c"diplomacy", Binding::World(more::lua_diplomacy)),
    (c"patrol", Binding::World(lua_patrol)),
    (c"tuning", Binding::World(more::lua_tuning)),
    (c"techs", Binding::World(more::lua_techs)),
    (c"epoch", Binding::World(more::lua_epoch)),
    (c"gatherers", Binding::World(lua_gatherers)),
    (c"place", Binding::Local(more::lua_place)),
    (c"site_blocked", Binding::Local(more::lua_site_blocked)),
    (c"build_unsafe", Binding::Local(more::lua_build_unsafe)),
    (c"offer", Binding::World(lua_offer)),
    (c"offers", Binding::World(lua_offers)),
    (c"resign", Binding::World(lua_resign)),
    (c"air", Binding::World(lua_air)),
    (c"let_out", Binding::World(lua_let_out)),
    (c"request_help", Binding::World(more::lua_request_help)),
    (c"llm", Binding::World(more::lua_llm)),
    (c"say", Binding::Local(more::unsupported_identity)),
    (c"chat", Binding::Local(more::lua_chat)),
    (c"name", Binding::Local(more::unsupported_identity)),
    (c"color", Binding::Local(more::unsupported_identity)),
    (c"civ", Binding::Local(more::unsupported_identity)),
];

unsafe extern "C-unwind" fn untraced<E: CommandExecutor + Copy + Default, const K: usize>(l: *mut lua_State) -> c_int {
    let (_, f) = UNITS_FUNCTIONS[K];
    f.call(LuaCtx::from_raw(l), &E::default()) as c_int
}

/// TEST ONLY (EE_AI_BINDING_TRACE, binding_trace.rs): each binding's arguments and results, the port's golden
unsafe extern "C-unwind" fn traced<E: CommandExecutor + Copy + Default, const K: usize>(l: *mut lua_State) -> c_int {
    let ctx = LuaCtx::from_raw(l);
    let (name, f) = UNITS_FUNCTIONS[K];
    let session = crate::ai::lua_host::session(ctx);
    crate::ai::binding_trace::trace_enter(&session, ctx, name);
    drop(session);
    let n = f.call(ctx, &E::default()) as c_int;
    crate::ai::binding_trace::trace_leave(&crate::ai::lua_host::session(ctx), ctx, name, n);
    n
}

/// The ai.* functions (`EECPLuaConfig::mOpen`: the `ai` table on top of the stack; the context is the
/// EEComputerPlayer). Makes the player's per-unit state.
pub(crate) fn ee_ai_units_open<E: CommandExecutor + Copy + Default>(l: LuaCtx<'_>, player: *mut c_void) {
    StateRef::of(l, CpHandle::from_ptr(player));
    let session = crate::ai::lua_host::session(l);
    let trace = crate::ai::binding_trace::ee_ai_binding_trace_on(&session);
    if trace {
        crate::ai::binding_trace::ee_ai_binding_trace_set_out(&session, crate::ai::next_game::debug_out);
    }
    drop(session);
    // Each C entry is specialized to the caller. Copy excludes destructors
    // across a Lua budget error, which exits the binding via longjmp.
    macro_rules! dispatch_table {
        ($($k:literal),* $(,)?) => {
            if trace {
                &const { [$(traced::<E, $k> as lua_CFunction,)*] }
            } else {
                &const { [$(untraced::<E, $k> as lua_CFunction,)*] }
            }
        };
    }
    let functions: &[lua_CFunction; UNITS_FUNCTION_COUNT] = dispatch_table!(
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29,
        30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105
    );
    for (k, &(name, _)) in UNITS_FUNCTIONS.iter().enumerate() {
        l.push_lightuserdata(player);
        l.push_cclosure(functions[k], 1);
        l.set_field(-2, name);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The save (EECPUnitsSave, EECPUnitsLoad before; lane A, round 3): "EENU" (units_save.rs), saved with the computer
// player from version 0.254

/// `EECPUnitsSave`: the player's per-unit state's bytes appended to `out` (nothing without a
/// state); TEST ONLY with EE_AI_SAVE_CHECK=1, a `next.savecheck units=` line (the bytes decode into a fresh state
/// that encodes to the same bytes).
pub fn units_save(owner: &dyn crate::world::game_hooks::GameWorld, me: CpHandle, out: &mut Vec<u8>) {
    let mut snapshot = None;
    owner.read(std::panic::Location::caller(), &mut |world| {
        snapshot = world.player_by_handle(me.0).and_then(|player| {
            let s = player.computer()?.objects.units_state(world)?;
            Some((
                s.save(),
                s.held.len(),
                s.events.len(),
                s.memory.len(),
                s.trades.len(),
                player.ai_session().inputs().save_check,
            ))
        });
    });
    let Some((bytes, held, events, memory, trades, check)) = snapshot else {
        return;
    };
    out.extend_from_slice(&bytes);
    if !check {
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
pub fn units_load(world: &mut crate::World, me: CpHandle, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    LoadUnits(me, bytes).apply_in(world)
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

// the host's tech tree operations (player/tech lane round 3; were EECPNextUnits.cpp's)
#[path = "units_tech.rs"]
pub(crate) mod tech_ops;
