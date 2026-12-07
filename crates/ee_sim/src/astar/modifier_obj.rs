//! The path goals' modifiers whole (AI Thread cluster, round 4): the C++ classes `EEAIPathGoalModifierBase` and its
//! tile modifiers (the path manager's sea and space modifiers, the bounded goal's `EEAIBPGModifierSea` / `Space`,
//! `EnemyIsAttackableByUnit`, `WallsDoNotBlock`, the computer player's wall pather, the storm's shaper) and
//! `EEAIGraphPathGoalModifierBase` with its route planners (`EEAIGPModifierEnemyAvoidance`, the computer player's
//! wall planner, the storms' rain and snow planners), as one Rust object, `EeAStarModifier`: the goal records it
//! was attached to (the searches' `EeAStarPathGoalRec` / `EeAStarGraphGoalRec`) and its kind with its members. It
//! is counted ([`Modifier`], an `Rc`): the makers (`new_*`) give the caller one reference, dropped with it; a goal
//! record holds its own through the modifier's address, its handle ([`handle`], [`reference`], [`release`]); the
//! searches call it directly.
//!
//! The slots' bodies are `modifiers.rs` (the tile tests and costs, over a quiet world view) and the route planners'
//! below, over the sub sectors' records: their gates (`IsPassable`, `IsGateOpen`, the tiles' units through the world
//! views), their links, and for the enemy avoidance the influence table (`ee_sim::cp::influence`). Two facts stay C++
//! calls: a unit's reference count (the attackable modifier references both units: the groups' host's) and the
//! world's influence table (`ee_astar_mod_host_influence`, read from the world's record); the snow planner's hill is the
//! continent manager's `GetHillAt` (its CNTQ record).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::ffi::CView;
use crate::astar::graph_search::EeAStarGraphGoalRec;
use crate::astar::modifiers::{self, EeAStarStepGoal, EeAStarStorm, Unit};
use crate::astar::path_search::EeAStarPathGoalRec;
use crate::astar::pm::EePathSavedGraph;
use crate::astar::storage::AStarRect;
use crate::astar::world_view::{self, EeAStarWorldView, CATEGORY_GATE};
use crate::world::{UnitView, WorldRead, WorldView};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;
use std::rc::Rc;

/// `EEInfluenceTable`'s members (ee/EEInfluenceTable.h: no vtable): the Rust table and the region size.
#[cfg(not(test))]
#[repr(C)]
struct InfluenceTableObject {
    table: *const c_void,
    region_size: i32,
}

fn with_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    // SAFETY: a search runs on a thread that holds the world
    let t = crate::astar::world_view::token();
    f(&t)
}

/// The world's influence table (`gWorld.mInfluenceTable`: its Rust table) and region size, (NULL, 0) without one.
#[cfg(not(test))]
pub(crate) fn mod_host_influence() -> (*const c_void, i32) {
    with_read(|t| {
        // SAFETY: `w.fields()` points to the live `EeWorldFields` block while `t` lives, and the table has
        // `ee/EEInfluenceTable.h`'s layout
        unsafe {
            let object = WorldView::global(t)
                .map_or(ptr::null(), |w| (*w.fields().ptr()).mInfluenceTable.cast::<InfluenceTableObject>());
            if object.is_null() {
                (ptr::null(), 0)
            } else {
                ((*object).table, (*object).region_size as i32)
            }
        }
    })
}

/// The attackable modifier's references of its walker and target (`Reference()`, `Dereference()` of the complex
/// unit: the groups' host's; was EEAIAStarBoundedPathGoalModifiers.cpp's own).
#[cfg(not(test))]
pub(crate) fn mod_host_unit_reference(unit: u64, add: bool) {
    use crate::units::group_obj::GroupHost;
    if add {
        crate::units::group_host::GameGroups.reference_unit(unit);
    } else {
        crate::units::group_host::GameGroups.dereference_unit(unit);
    }
}
use crate::astar::world_view::view_hill_at;

/// The world's influence table's region size (0 without one).
pub(crate) fn influence_region_size() -> i32 {
    mod_host_influence().1
}

#[cfg(test)]
mod cpp {
    use std::cell::RefCell;
    thread_local! {
        /// the unit references the tests' modifiers took (+1) and dropped (-1)
        pub(crate) static UNIT_REFS: RefCell<Vec<(u64, i32)>> = const { RefCell::new(Vec::new()) };
    }
    pub(crate) fn mod_host_unit_reference(unit: u64, add: bool) {
        UNIT_REFS.with(|r| r.borrow_mut().push((unit, if add { 1 } else { -1 })));
    }
    pub(crate) fn mod_host_influence() -> (*const std::ffi::c_void, i32) {
        (std::ptr::null(), 0)
    }
}
#[cfg(test)]
use cpp::*;

/// `EECPASGWeights` and the player and enemy of an influence-cost route planner
/// (`EEAIGPGModiferUseInfluenceCostsBase`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Influence {
    pub weights: [f32; 15],
    pub player: u32,
    pub enemy: u32,
}

/// `EEAIBPGModifierStormShaper`'s members.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StormShaper {
    pub inner: AStarRect,
    pub outer: AStarRect,
    pub distance_squared: i32,
    pub steps: i32,
    pub max_steps: i32,
    pub snow: bool,
    pub rain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    /// the path manager's sea and space modifiers of an unbounded goal (`EEAIPathGoalModifierSea` / `Space`)
    PlainSea,
    PlainSpace,
    /// `EEAIBPGModifierSea` / `Space`
    BoundedSea,
    BoundedSpace,
    /// `EEAIBPGModifierEnemyIsAttackableByUnit`: the walker and its target (both referenced), the range squared
    Attackable {
        unit: u64,
        target: u64,
        range_squared: f32,
    },
    /// `EEAIBPGModifierWallsDoNotBlock`
    WallsDoNotBlock,
    /// `EEAIGPGModifierComputerPlayerWallPather`
    WallPather,
    /// `EEAIBPGModifierStormShaper`
    Storm(StormShaper),
    /// `EEAIGPModifierEnemyAvoidance`, `EEAIGPGModifierComputerPlayerWallPlanner`
    EnemyAvoidance(Influence),
    WallPlanner(Influence),
    /// `EEAIGPGModifierStormRoutePlannerRain` / `Snow`
    StormRain,
    StormSnow,
}

impl Kind {
    /// An `EEAIBoundedPathGoalModifierBase` (the bounded goal's `dynamic_cast` succeeds).
    fn bounded(&self) -> bool {
        matches!(
            self,
            Kind::BoundedSea
                | Kind::BoundedSpace
                | Kind::Attackable { .. }
                | Kind::WallsDoNotBlock
                | Kind::WallPather
                | Kind::Storm(_)
        )
    }
}

pub type GoalRef = Rc<RefCell<EeAStarPathGoalRec>>;

/// A modifier.
pub struct EeAStarModifier {
    /// `mGoal` (a tile modifier's)
    goal: RefCell<Option<GoalRef>>,
    /// `mBoundedGoal`
    bounded_goal: RefCell<Option<GoalRef>>,
    pub(crate) kind: Kind,
}

/// A counted reference to a modifier (`Reference()` a clone, `Dereference()` a drop).
pub type Modifier = Rc<EeAStarModifier>;

thread_local! {
    static MODIFIERS: RefCell<std::collections::HashMap<u64, std::rc::Weak<EeAStarModifier>>> =
        RefCell::new(std::collections::HashMap::new());
}

impl Drop for EeAStarModifier {
    /// The last reference gone: the attackable modifier drops its units.
    fn drop(&mut self) {
        let key = std::ptr::from_ref(self) as u64;
        let _ = MODIFIERS.try_with(|map| {
            map.borrow_mut().remove(&key);
        });
        if let Kind::Attackable { unit, target, .. } = self.kind {
            mod_host_unit_reference(unit, false);
            mod_host_unit_reference(target, false);
        }
    }
}

/// The saved graph modifier kinds (pm.rs `EE_PATH_MODIFIER_*`; 3..8 were the deleted attack sub groups' planners).
pub(crate) const SAVED_NONE: i64 = 0;
pub(crate) const SAVED_ENEMY_AVOIDANCE: i64 = 1;
pub(crate) const SAVED_WALL_PLANNER: i64 = 2;
pub(crate) const SAVED_STORM_RAIN: i64 = 9;
pub(crate) const SAVED_STORM_SNOW: i64 = 10;

/// The machine types with a modifier of their own (`EEAIMachineType`: water 2, space 0x10).
const MACHINE_WATER: i64 = 2;
const MACHINE_SPACE: i64 = 0x10;

/// `kAITileLand`, `kAITileWall`, `kAITileGate`
const TILE_LAND: i32 = 1;
const TILE_WALL: i32 = 0xd;
const TILE_GATE: i32 = 0xe;

pub(crate) fn new(kind: Kind) -> Modifier {
    let m = Rc::new(EeAStarModifier { goal: RefCell::new(None), bounded_goal: RefCell::new(None), kind });
    let key = Rc::as_ptr(&m) as u64;
    let weak = Rc::downgrade(&m);
    MODIFIERS.with(|map| map.borrow_mut().insert(key, weak));
    m
}

/// The modifier's handle (its address): what a goal record and the path manager's calls hold.
pub fn handle(m: &Modifier) -> u64 {
    Rc::as_ptr(m) as u64
}

/// [`handle`] of an optional modifier, 0 for none.
pub fn handle_of(m: Option<&Modifier>) -> u64 {
    m.map_or(0, handle)
}

/// Clones a counted [`Modifier`] from its handle (null for none).
pub(crate) fn clone_from_handle(m: *const c_void) -> Option<Modifier> {
    if m.is_null() {
        return None;
    }
    let key = m as u64;
    MODIFIERS.with(|map| map.borrow().get(&key).and_then(std::rc::Weak::upgrade))
}

/// Runs `f` on the live modifier at handle `m` (null or stale for `None`).
pub(crate) fn with_handle<R>(m: *const c_void, f: impl FnOnce(&EeAStarModifier) -> R) -> Option<R> {
    let m = clone_from_handle(m)?;
    Some(f(&m))
}

// ---- the tile modifiers (the path searches: path_search.rs)

/// `EE_PATH_TILE_MODIFIER_NEW` before: the machine type's modifier over `goal`, none for a type without one.
pub(crate) fn new_for_machine(machine_type: i64, bounded: bool, goal: &GoalRef) -> Option<Modifier> {
    let kind = match (machine_type, bounded) {
        (MACHINE_WATER, false) => Kind::PlainSea,
        (MACHINE_WATER, true) => Kind::BoundedSea,
        (MACHINE_SPACE, false) => Kind::PlainSpace,
        (MACHINE_SPACE, true) => Kind::BoundedSpace,
        _ => return None,
    };
    let m = new(kind);
    *m.goal.borrow_mut() = Some(goal.clone());
    if bounded {
        *m.bounded_goal.borrow_mut() = Some(goal.clone());
    }
    Some(m)
}

/// A quiet view of the world map (the modifiers' `EEAIAStarView(gWorld.GetMap(), true)`).
fn quiet_view() -> EeAStarWorldView {
    let map = with_read(|t| WorldView::global(t).and_then(|w| w.map()).map_or(0, |m| m.handle()));
    EeAStarWorldView { map: core::ptr::with_exposed_provenance_mut(map as usize), quiet: true }
}

fn with_view<R>(f: impl FnOnce(&mut CView<'_>) -> R) -> R {
    let cb = world_view::world_view_callbacks(quiet_view());
    f(&mut CView(&cb))
}

fn goal_unit(g: &RefCell<Option<GoalRef>>) -> Unit {
    g.borrow().as_ref().map_or(ptr::null_mut(), |g| g.borrow().unit)
}

/// `GetStepCost(sea, ..)` over `mGoal`.
#[allow(clippy::too_many_arguments)]
fn step_cost(r: &EeAStarModifier, sea: bool, fx: i32, fy: i32, x: i32, y: i32, px: i32, py: i32) -> i32 {
    let g = *r.goal.borrow().as_ref().expect("tile modifier attached to goal").borrow();
    let goal = EeAStarStepGoal {
        walker: g.unit,
        avoid_units: g.avoid_units,
        is_bounded: g.is_bounded,
        goal_bounds: g.goal_bounds,
    };
    with_view(|v| modifiers::step_cost(v, &goal, sea, fx, fy, x, y, px, py))
}

fn storm_state(s: &StormShaper, bounded_goal: &RefCell<Option<GoalRef>>) -> EeAStarStorm {
    let start = bounded_goal.borrow().as_ref().expect("storm modifier attached to goal").borrow().start;
    EeAStarStorm {
        inner: s.inner,
        outer: s.outer,
        distance_squared: s.distance_squared,
        snow: s.snow,
        rain: s.rain,
        start_x: start.x,
        start_y: start.y,
    }
}

/// `U2DPoint<long>::DistanceToSquaredF`: the x term squared as a float plus the y term's.
pub(crate) fn distance_squared_f(ax: i32, ay: i32, bx: i32, by: i32) -> f32 {
    let dx = ax.wrapping_sub(bx);
    let dy = ay.wrapping_sub(by);
    dx.wrapping_mul(dx) as f32 + dy.wrapping_mul(dy) as f32
}

impl EeAStarModifier {
    /// `SetModifier`'s attach: the goal (`mGoal`); as the bounded goal's (`SetGoal`, after its `dynamic_cast`) both
    /// goals, and whether it is a bounded modifier (a modifier that is not stays unattached).
    pub(crate) fn attach(&self, goal: &GoalRef, as_bounded: bool) -> bool {
        if !as_bounded {
            *self.goal.borrow_mut() = Some(goal.clone());
            return true;
        }
        if !self.kind.bounded() {
            return false;
        }
        *self.bounded_goal.borrow_mut() = Some(goal.clone());
        *self.goal.borrow_mut() = Some(goal.clone());
        true
    }

    /// The tile modifier's `GetCost` (slot +0x04).
    ///
    /// # Safety
    /// A tile modifier attached to a live goal.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cost(&self, fx: i32, fy: i32, x: i32, y: i32, px: i32, py: i32) -> i32 {
        match self.kind {
            Kind::PlainSea => step_cost(self, true, fx, fy, x, y, px, py),
            // the bounded ones share the space slot (ICF): GetStepCost(false, ..) at sea too
            Kind::PlainSpace | Kind::BoundedSea | Kind::BoundedSpace => step_cost(self, false, fx, fy, x, y, px, py),
            Kind::Attackable { .. } => 10,
            Kind::WallsDoNotBlock | Kind::WallPather => modifiers::straight_or_diagonal(fx, fy, x, y),
            Kind::Storm(s) => {
                let st = storm_state(&s, &self.bounded_goal);
                with_view(|v| modifiers::storm_cost(v, &st, x, y))
            }
            // (a route planner is no tile modifier: the base's cost)
            _ => 1,
        }
    }

    /// The tile modifier's `CanEnter` (slot +0x08; `tile` the search map's tile, 0 off it).
    ///
    /// # Safety
    /// As [`Self::cost`].
    pub(crate) fn can_enter(&self, tile: u64, x: i32, y: i32, _at_goal: bool) -> bool {
        match self.kind {
            Kind::PlainSea | Kind::PlainSpace => {
                let w = goal_unit(&self.goal);
                with_view(|v| modifiers::is_passable(v, w, x, y))
            }
            Kind::BoundedSea | Kind::BoundedSpace => {
                let w = goal_unit(&self.bounded_goal);
                with_view(|v| modifiers::is_passable(v, w, x, y))
            }
            Kind::Attackable { unit, .. } => with_view(|v| modifiers::attacker_can_enter(v, unit as Unit, x, y)),
            Kind::WallsDoNotBlock => {
                let w = goal_unit(&self.bounded_goal);
                with_view(|v| modifiers::walls_can_enter(v, w, x, y))
            }
            Kind::WallPather => {
                let w = goal_unit(&self.bounded_goal);
                with_view(|v| modifiers::wall_pather_can_enter(v, w, x, y))
            }
            Kind::Storm(s) => {
                let st = storm_state(&s, &self.bounded_goal);
                with_view(|v| modifiers::storm_can_enter(v, &st, x, y))
            }
            _ => tile != 0,
        }
    }

    /// The bounded modifier's `CheckNode` (slot +0x0c; its result unused): the attackable modifier moves the
    /// destination and the goal tile onto a node within range of the destination.
    ///
    /// # Safety
    /// A bounded modifier attached to a live goal.
    pub(crate) fn check_node(&self, node: Option<(i32, i32)>) -> bool {
        match self.kind {
            Kind::Attackable { range_squared, .. } => {
                let Some((x, y)) = node else { return true };
                let goal_rc = self.bounded_goal.borrow();
                let mut g = goal_rc.as_ref().expect("attackable modifier attached to goal").borrow_mut();
                if distance_squared_f(x, y, g.destination.x, g.destination.y) <= range_squared {
                    g.destination.x = x;
                    g.destination.y = y;
                    g.goal = g.destination;
                    return true;
                }
                false
            }
            Kind::Storm(s) => node.is_none() || s.steps >= s.max_steps,
            _ => node.is_none(),
        }
    }
}

// ---- the route planners (the graph searches: graph_search.rs)

/// The center of sub sector `h`'s path sector.
fn sector_center(h: u64) -> (i32, i32) {
    let sec = crate::astar::objects::with_sub(h, |s, _| s.sector).unwrap_or(0);
    crate::astar::objects::with_sector(sec, |s| (s.center.x, s.center.y)).unwrap_or((0, 0))
}

/// The default step between sub sectors: 1 inside one sector, else 10 straight or 14 diagonal between the
/// sectors' centers (the wall planner's GetCost and the graph goal's, ICF-folded).
pub(crate) fn sector_step(from: u64, to: u64) -> i32 {
    let fs = crate::astar::objects::with_sub(from, |s, _| s.sector).unwrap_or(0);
    let ts = crate::astar::objects::with_sub(to, |s, _| s.sector).unwrap_or(0);
    if fs != ts {
        let (a, b) = (sector_center(from), sector_center(to));
        if a.0 == b.0 || a.1 == b.1 {
            10
        } else {
            14
        }
    } else {
        1
    }
}

/// `EEAIGraphHasPassableLink`: no link of `sector` to `from`, or one with an end of a kind the goal's flags pass.
pub(crate) fn has_passable_link(goal: &EeAStarGraphGoalRec, sector: u64, from: u64) -> bool {
    let flags = goal.path_flags;
    let id = crate::astar::objects::with_sub(from, |s, _| s.id).unwrap_or(0);
    let links: Vec<_> =
        crate::astar::objects::with_sub(sector, |s, _| s.lists.links_of(id).to_vec()).unwrap_or_default();
    let mut result = links.is_empty();
    for l in links.iter().rev() {
        if result {
            break;
        }
        let pass = |h: u64| {
            let kind = crate::astar::objects::with_sub(h, |s, _| s.kind).unwrap_or(-1);
            flags.get(kind as usize).copied().unwrap_or(false)
        };
        if pass(l.first) || pass(l.second) {
            result = true;
        }
    }
    result
}

/// The first gate unit's complex unit on one of the tiles of sub sector `h`, from its last tile (`theGate` of the
/// gate tests), and what the tests read of it; a tile with no gate keeps the gate before it (the C++'s variable).
struct Gate {
    alive: bool,
    side_part: bool,
    locked: bool,
    player: u64,
}

fn gate_of(t: &WorldRead, u: &UnitView<'_>) -> Gate {
    // `IsSidePart`: the last of several parts, or the middle one of three
    let next = u.next_part_handle();
    let prev = u.previous_part_handle();
    let next_next = crate::astar::world_view::unit_view(t, next).map_or(0, |n| n.next_part_handle());
    let middle = next != 0 && next_next == 0 && prev != 0;
    Gate {
        alive: u.hit_points() > 0,
        side_part: (next == 0 && prev != 0) || middle,
        locked: u.complex_fields().mIsLocked,
        player: u.player().map_or(0, |p| p.handle()),
    }
}

/// The sub sector's tiles from the last, each tile's first gate (its complex unit; None a tile without one, which
/// keeps the gate before it), until `step` says stop.
fn walk_gates(h: u64, mut step: impl FnMut(Option<&Gate>) -> Option<bool>) -> Option<bool> {
    let points: Vec<_> = crate::astar::objects::with_sub(h, |_, tiles| {
        let n = tiles.set.size();
        (0..n).rev().map(|i| tiles.set.get(i)).collect()
    })
    .unwrap_or_default();
    with_read(|t| {
        let map = WorldView::global(t).and_then(|w| w.map());
        let mut gate: Option<Gate> = None;
        for p in points {
            let Some(tile) = map.and_then(|m| m.tile(i64::from(p.x), i64::from(p.y))) else { continue };
            for u in tile.units().flatten() {
                if u.class().map_or(0, |c| c.category()) != CATEGORY_GATE {
                    continue;
                }
                // (a NULL complex unit: no gate)
                gate = u.complex_unit().map(|g| gate_of(t, &g));
                break;
            }
            if let Some(r) = step(gate.as_ref()) {
                return Some(r);
            }
        }
        None
    })
}

fn player_at(index: u32) -> u64 {
    with_read(|t| WorldView::global(t).and_then(|w| w.player(index as usize)).map_or(0, |p| p.handle()))
}

/// Whether `player` (a handle) is `owner` or not its enemy (`owner->mEnemies[player->mPlayerID] == 0`).
fn friendly(player: u64, owner: u64) -> bool {
    if player == owner {
        return true;
    }
    if player == 0 || owner == 0 {
        return false;
    }
    crate::astar::world_view::read_world(|w| {
        let pid = w.player_id_of_addr(player as usize).and_then(|id| w.player(id))?.rts.mPlayerID as usize;
        let o = w.player_id_of_addr(owner as usize).and_then(|id| w.player(id))?;
        Some(o.saved.mEnemies.get(pid).copied().unwrap_or(0) == 0)
    })
    .unwrap_or(false)
}

/// `EEAIPathSubSector::IsPassable(player)`: whether the sub sector's gate lets the player (an index) through
/// (sub_sector_pass.rs's walk over the sub sector's tiles).
pub(crate) fn gate_passable(h: u64, player: u32) -> bool {
    crate::astar::sub_sector_pass::sub_sector_is_passable(h, player as i32)
}

/// `EEAIGPGModifierComputerPlayerWallPlanner::IsGateOpen(sector, player)`: true when its gate is missing or
/// destroyed, or is the player's or an ally's unlocked main part.
pub(crate) fn gate_open(h: u64, player: u32) -> bool {
    let me = player_at(player);
    let mut blocked = false;
    walk_gates(h, |g| {
        let Some(g) = g.filter(|g| g.alive) else {
            blocked = true;
            return Some(true);
        };
        blocked = friendly(me, g.player) && !g.side_part && !g.locked;
        blocked.then_some(true)
    });
    blocked
}

/// The planners' `CanEnter`: a kind the goal's flags pass, or a gate open to the player (`open`), then a passable
/// link from `from`.
fn planner_can_enter(goal: &EeAStarGraphGoalRec, sector: u64, from: u64, open: impl FnOnce() -> bool) -> bool {
    let flags = goal.path_flags;
    let (kind, links) =
        crate::astar::objects::with_sub(sector, |s, _| (s.kind, s.lists.links.len())).unwrap_or((-1, 0));
    let mut result = flags.get(kind as usize).copied().unwrap_or(false);
    if !result {
        if kind != TILE_GATE {
            return result;
        }
        result = open();
    }
    if result && from != 0 && links > 0 {
        result = has_passable_link(goal, sector, from);
    }
    result
}

impl EeAStarModifier {
    /// The route planner's `CanEnter(sector, from)` (slot +0x08).
    pub(crate) fn graph_can_enter(&self, goal: &EeAStarGraphGoalRec, sector: u64, from: u64) -> bool {
        match self.kind {
            Kind::EnemyAvoidance(i) => planner_can_enter(goal, sector, from, || gate_passable(sector, i.player)),
            Kind::WallPlanner(i) => planner_can_enter(goal, sector, from, || gate_open(sector, i.player)),
            Kind::StormRain | Kind::StormSnow => true,
            _ => sector != 0,
        }
    }

    /// The route planner's `GetCost(parent, to)` (slot +0x04; `from` the parent node's sub sector).
    pub(crate) fn graph_cost(&self, from: u64, to: u64) -> i32 {
        match self.kind {
            Kind::EnemyAvoidance(i) => {
                let loc = crate::astar::objects::with_sub(to, |s, _| s.location).unwrap_or_default();
                let mut cost = sector_step(from, to);
                if enemy_near(i.player, loc.x, loc.y) > 0 {
                    cost += 350;
                }
                cost.max(1)
            }
            Kind::WallPlanner(_) => sector_step(from, to),
            Kind::StormRain | Kind::StormSnow => {
                let snow = self.kind == Kind::StormSnow;
                let from_sec = crate::astar::objects::with_sub(from, |s, _| s.sector).unwrap_or(0);
                let (to_sec, kind, loc) =
                    crate::astar::objects::with_sub(to, |s, _| (s.sector, s.kind, s.location)).unwrap_or_default();
                let other = from_sec != to_sec;
                let (a, b) = (sector_center(from), sector_center(to));
                let straight = a.0 == b.0 || a.1 == b.1;
                let hill = snow
                    && (kind == TILE_LAND || kind == TILE_WALL || kind == TILE_GATE)
                    && view_hill_at(loc.x as i32, loc.y as i32) != 0;
                let cost = if snow {
                    crate::app::storm::snow_cost(other, straight, kind, &mut || hill)
                } else {
                    crate::app::storm::rain_cost(other, straight, kind)
                };
                cost as i32
            }
            _ => 1,
        }
    }

    /// The route planner's kind in a saved game, with an influence planner's members into `out`; none for a kind
    /// a saved game cannot hold.
    pub(crate) fn save(&self, out: &mut EePathSavedGraph) -> Option<i64> {
        let (kind, i) = match self.kind {
            Kind::EnemyAvoidance(i) => (SAVED_ENEMY_AVOIDANCE, i),
            Kind::WallPlanner(i) => (SAVED_WALL_PLANNER, i),
            Kind::StormRain => return Some(SAVED_STORM_RAIN),
            Kind::StormSnow => return Some(SAVED_STORM_SNOW),
            _ => return None,
        };
        out.weights = i.weights;
        out.modifier_player = i.player;
        out.modifier_enemy = i.enemy;
        Some(kind)
    }
}

/// The enemy influence of the 3x3 regions around tile (x, y) for `player` (`SumEnemyValue`).
fn enemy_near(player: u32, x: i32, y: i32) -> i32 {
    let (t, size) = mod_host_influence();
    let t = t.cast::<crate::cp::influence::EeCpInfluence>();
    if t.is_null() || size == 0 {
        return 0;
    }
    let (rx, ry) = ((x / size as i32) as i32, (y / size as i32) as i32);
    let rect = crate::cp::influence::EeCpRect {
        left: rx.wrapping_sub(1),
        top: ry.wrapping_sub(1),
        right: rx.wrapping_add(1),
        bottom: ry.wrapping_add(1),
    };
    let world = with_read(|tk| WorldView::global(tk).map_or(0, |w| w.handle()));
    // SAFETY: the live table and world
    unsafe { crate::cp::ffi::influence_enemies(&*t, world, player, rect, true, true) }
}

/// A saved route planner back, none for a kind that cannot be made.
pub(crate) fn from_saved(s: &EePathSavedGraph) -> Option<Modifier> {
    let i = Influence { weights: s.weights, player: s.modifier_player, enemy: s.modifier_enemy };
    match i64::from(s.modifier) {
        SAVED_ENEMY_AVOIDANCE => Some(new(Kind::EnemyAvoidance(i))),
        SAVED_WALL_PLANNER => Some(new(Kind::WallPlanner(i))),
        SAVED_STORM_RAIN => Some(new(Kind::StormRain)),
        SAVED_STORM_SNOW => Some(new(Kind::StormSnow)),
        _ => None,
    }
}

/// `EEAIPathSubSector::AreLinksBlocked(other, flags)` (0x2c219's flags form): true unless `other` is a neighbour
/// (not `this`) with links to `this` and none of them has an end of a kind `flags` passes.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn sub_sector_links_blocked(this: u64, other: u64, flags: &[bool; 17]) -> bool {
    let Some((neighbor, id)) = crate::astar::objects::with_sub(this, |s, _| (s.lists.neighbors.contains(&other), s.id))
    else {
        return true;
    };
    if other == 0 || !neighbor || other == this {
        return true;
    }
    let links: Vec<_> =
        crate::astar::objects::with_sub(other, |s, _| s.lists.links_of(id).to_vec()).unwrap_or_default();
    let mut result = links.is_empty();
    for l in links.iter().rev() {
        if result {
            break;
        }
        let pass = |h: u64| {
            let kind = crate::astar::objects::with_sub(h, |s, _| s.kind).unwrap_or(-1);
            flags.get(kind as usize).copied().unwrap_or(false)
        };
        if pass(l.first) || pass(l.second) {
            result = true;
        }
    }
    result
}

// ---- the makers (one reference, the caller's)

/// `new EEAIBPGModifierEnemyIsAttackableByUnit(unit, target)`: both units referenced, the range the walker's
/// stats' squared.
pub fn new_attackable(unit: u64, target: u64) -> Modifier {
    mod_host_unit_reference(unit, true);
    mod_host_unit_reference(target, true);
    let range =
        with_read(|t| crate::astar::world_view::unit_view(t, unit).and_then(|u| u.stats()).map_or(0.0, |s| s.range()));
    new(Kind::Attackable { unit, target, range_squared: range * range })
}

/// `new EEAIBPGModifierWallsDoNotBlock`.
pub fn new_walls() -> Modifier {
    new(Kind::WallsDoNotBlock)
}

/// `new EEAIGPGModifierComputerPlayerWallPather`.
pub fn new_wall_pather() -> Modifier {
    new(Kind::WallPather)
}

/// `new EEAIBPGModifierStormShaper` with its rectangles, step limit and kind (no steps, a near radius of 8).
pub fn new_storm_shaper(inner: AStarRect, outer: AStarRect, max_steps: i32, rain: bool, snow: bool) -> Modifier {
    new(Kind::Storm(StormShaper { inner, outer, distance_squared: 0x40, steps: 0, max_steps, snow, rain }))
}

/// `new EEAIGPModifierEnemyAvoidance(player)` (no weights, no enemy).
pub fn new_enemy_avoidance(player: u32) -> Modifier {
    new(Kind::EnemyAvoidance(Influence { player, ..Default::default() }))
}

/// `new EEAIGPGModifierComputerPlayerWallPlanner(player, enemy)` (no weights).
pub fn new_wall_planner(player: u32, enemy: u32) -> Modifier {
    new(Kind::WallPlanner(Influence { player, enemy, ..Default::default() }))
}

/// `new EEAIGPGModifierStormRoutePlannerRain` (`rain`) or `Snow`.
pub fn new_storm_planner(rain: bool) -> Modifier {
    new(if rain { Kind::StormRain } else { Kind::StormSnow })
}

#[cfg(test)]
#[path = "modifier_obj_tests.rs"]
mod tests;
