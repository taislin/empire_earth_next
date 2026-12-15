//! The path goals' modifiers whole (AI Thread cluster, round 4): the C++ classes `EEAIPathGoalModifierBase` and its
//! tile modifiers (the path manager's sea and space modifiers, the bounded goal's `EEAIBPGModifierSea` / `Space`,
//! `EnemyIsAttackableByUnit`, `WallsDoNotBlock`, the computer player's wall pather, the storm's shaper) and
//! `EEAIGraphPathGoalModifierBase` with its route planners (`EEAIGPModifierEnemyAvoidance`, the computer player's
//! wall planner, the storms' rain and snow planners), as one Rust object, `EeAStarModifier`: the goal records it
//! was attached to (the searches' `EeAStarPathGoalRec` / `EeAStarGraphGoalRec`) and its kind with its members. It
//! is counted ([`Modifier`], an `Arc`): the makers (`new_*`) give the caller one reference, dropped with it; a goal
//! record holds its own through the modifier's address, its handle ([`handle`], [`reference`], [`release`]); the
//! searches call it directly.
//!
//! The slots' bodies are `modifiers.rs` (the tile tests and costs, over a quiet world view) and the route planners'
//! below, over the sub sectors' records: their gates (`IsPassable`, `IsGateOpen`, the tiles' units through the world
//! views), their links, and for the enemy avoidance the influence table (`ee_sim::cp::influence`).
//! The snow planner's hill is the
//! continent manager's `GetHillAt` (its CNTQ record).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::ffi::CView;
use crate::astar::graph_search::EeAStarGraphGoalRec;
use crate::astar::modifiers::{self, EeAStarStepGoal, EeAStarStorm, Unit};
use crate::astar::path_search::EeAStarPathGoalRec;
use crate::astar::pm::EePathSavedGraph;
use crate::astar::storage::AStarRect;
use crate::astar::sub_sector_pass::GateCheck;
use crate::astar::world_view::{self, EeAStarWorldView};
use crate::world::WorldView;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex, Weak};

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

/// Reference accounting for one modifier. Tests retain the log after
/// the last modifier handle is released, without keeping the modifier alive.
#[derive(Default, Debug)]
struct UnitReferences {
    #[cfg(test)]
    changes: Arc<Mutex<Vec<(u64, i32)>>>,
}

impl UnitReferences {
    fn change(&self, unit: u64, add: bool) {
        #[cfg(not(test))]
        mod_host_unit_reference(unit, add);
        #[cfg(test)]
        self.changes.lock().unwrap().push((unit, if add { 1 } else { -1 }));
    }
}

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

pub type GoalRef = Arc<Mutex<EeAStarPathGoalRec>>;
type GoalLink = Mutex<Option<GoalRef>>;
type Handles = Mutex<HashMap<u64, Weak<EeAStarModifier>>>;

/// Each world indexes its own live modifiers. Keeping weak entries avoids a
/// reference cycle, and the modifier can unregister without borrowing World.
#[derive(Debug, Default)]
pub(crate) struct Registry(Arc<Handles>);

#[derive(Debug)]
pub struct EeAStarModifier {
    goal: GoalLink,
    bounded_goal: GoalLink,
    registry: Weak<Handles>,
    storm_random: Option<Arc<ee_base::random::RandomStream>>,
    refs: UnitReferences,
    pub(crate) kind: Kind,
}

pub type Modifier = Arc<EeAStarModifier>;

impl Drop for EeAStarModifier {
    /// The last reference gone: the attackable modifier drops its units.
    fn drop(&mut self) {
        let key = std::ptr::from_ref(self) as u64;
        if let Some(registry) = self.registry.upgrade() {
            registry.lock().unwrap().remove(&key);
        }
        if let Kind::Attackable { unit, target, .. } = self.kind {
            self.refs.change(unit, false);
            self.refs.change(target, false);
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
    new_with_references(kind, UnitReferences::default())
}

fn new_with_references(kind: Kind, refs: UnitReferences) -> Modifier {
    let (registry, storm_random) = world_view::read_world(|world| {
        (world.path_modifiers.0.clone(), matches!(kind, Kind::Storm(_)).then(|| world.shared.random.clone()))
    });
    let m = Arc::new(EeAStarModifier {
        storm_random,
        goal: Mutex::new(None),
        bounded_goal: Mutex::new(None),
        registry: Arc::downgrade(&registry),
        refs,
        kind,
    });
    registry.lock().unwrap().insert(handle(&m), Arc::downgrade(&m));
    m
}

/// The modifier's handle (its address): what a goal record and the path manager's calls hold.
pub fn handle(m: &Modifier) -> u64 {
    Arc::as_ptr(m) as u64
}

/// [`handle`] of an optional modifier, 0 for none.
pub fn handle_of(m: Option<&Modifier>) -> u64 {
    m.map_or(0, handle)
}

/// Clone a counted modifier by its handle. Null and stale handles have no owner.
pub(crate) fn lookup(handle: u64) -> Option<Modifier> {
    if handle == 0 {
        return None;
    }
    world_view::read_world(|world| lookup_in(world, handle))
}

fn lookup_in(world: &crate::World, handle: u64) -> Option<Modifier> {
    world.path_modifiers.0.lock().unwrap().get(&handle).and_then(Weak::upgrade)
}

/// Route planners depend only on their immutable kind and influence weights.
/// The search owns these values independently of the tile modifier's goal links.
pub(crate) fn graph_planner(handle: u64) -> Option<Kind> {
    lookup(handle).map(|m| m.kind)
}

// ---- the tile modifiers (the path searches: path_search.rs)

/// The machine type's modifier over `goal`, none for a type without one.
pub(crate) fn new_for_machine(machine_type: i64, bounded: bool, goal: &GoalRef) -> Option<Modifier> {
    let kind = match (machine_type, bounded) {
        (MACHINE_WATER, false) => Kind::PlainSea,
        (MACHINE_WATER, true) => Kind::BoundedSea,
        (MACHINE_SPACE, false) => Kind::PlainSpace,
        (MACHINE_SPACE, true) => Kind::BoundedSpace,
        _ => return None,
    };
    let m = new(kind);
    *m.goal.lock().unwrap() = Some(goal.clone());
    if bounded {
        *m.bounded_goal.lock().unwrap() = Some(goal.clone());
    }
    Some(m)
}

/// One tile query owns its modifier and snapshots the current map handle alongside the
/// tile. Neither the registry nor the World remains borrowed across modifier callbacks.
pub(super) struct TileModifier {
    modifier: Modifier,
    map: u64,
}

impl TileModifier {
    pub(super) fn resolve(world: &crate::World, handle: *const c_void) -> Option<Self> {
        let modifier = lookup_in(world, handle as u64)?;
        let map = world.map().map_or(0, |map| map.as_handle());
        Some(Self { modifier, map })
    }

    fn with_view<R>(&self, f: impl FnOnce(&mut CView<'_>) -> R) -> R {
        let cb = world_view::world_view_callbacks(EeAStarWorldView {
            map: self.map,
            storm_random: self.modifier.storm_random.clone(),
            ..Default::default()
        });
        f(&mut CView(&cb))
    }
}

fn goal_unit(g: &GoalLink) -> Unit {
    g.lock().unwrap().as_ref().map_or(ptr::null_mut(), |g| g.lock().unwrap().unit as Unit)
}

/// `GetStepCost(sea, ..)` over `mGoal`.
#[allow(clippy::too_many_arguments)]
fn step_cost(r: &TileModifier, sea: bool, fx: i32, fy: i32, x: i32, y: i32, px: i32, py: i32) -> i32 {
    let g = *r.modifier.goal.lock().unwrap().as_ref().expect("tile modifier attached to goal").lock().unwrap();
    let goal = EeAStarStepGoal {
        walker: g.unit as Unit,
        avoid_units: g.avoid_units,
        is_bounded: g.is_bounded,
        goal_bounds: g.goal_bounds,
    };
    r.with_view(|v| modifiers::step_cost(v, &goal, sea, fx, fy, x, y, px, py))
}

fn storm_state(s: &StormShaper, bounded_goal: &GoalLink) -> EeAStarStorm {
    let start = bounded_goal.lock().unwrap().as_ref().expect("storm modifier attached to goal").lock().unwrap().start;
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
            *self.goal.lock().unwrap() = Some(goal.clone());
            return true;
        }
        if !self.kind.bounded() {
            return false;
        }
        *self.bounded_goal.lock().unwrap() = Some(goal.clone());
        *self.goal.lock().unwrap() = Some(goal.clone());
        true
    }
}

impl TileModifier {
    /// The tile modifier's `GetCost` (slot +0x04).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cost(&self, fx: i32, fy: i32, x: i32, y: i32, px: i32, py: i32) -> i32 {
        match self.modifier.kind {
            Kind::PlainSea => step_cost(self, true, fx, fy, x, y, px, py),
            // the bounded ones share the space slot (ICF): GetStepCost(false, ..) at sea too
            Kind::PlainSpace | Kind::BoundedSea | Kind::BoundedSpace => step_cost(self, false, fx, fy, x, y, px, py),
            Kind::Attackable { .. } => 10,
            Kind::WallsDoNotBlock | Kind::WallPather => modifiers::straight_or_diagonal(fx, fy, x, y),
            Kind::Storm(s) => {
                let st = storm_state(&s, &self.modifier.bounded_goal);
                self.with_view(|v| modifiers::storm_cost(v, &st, x, y))
            }
            // (a route planner is no tile modifier: the base's cost)
            _ => 1,
        }
    }

    /// The tile modifier's `CanEnter` (slot +0x08; `tile` the search map's tile, 0 off it).
    pub(crate) fn can_enter(&self, tile: u64, x: i32, y: i32, _at_goal: bool) -> bool {
        match self.modifier.kind {
            Kind::PlainSea | Kind::PlainSpace => {
                let w = goal_unit(&self.modifier.goal);
                self.with_view(|v| modifiers::is_passable(v, w, x, y))
            }
            Kind::BoundedSea | Kind::BoundedSpace => {
                let w = goal_unit(&self.modifier.bounded_goal);
                self.with_view(|v| modifiers::is_passable(v, w, x, y))
            }
            Kind::Attackable { unit, .. } => self.with_view(|v| modifiers::attacker_can_enter(v, unit as Unit, x, y)),
            Kind::WallsDoNotBlock => {
                let w = goal_unit(&self.modifier.bounded_goal);
                self.with_view(|v| modifiers::walls_can_enter(v, w, x, y))
            }
            Kind::WallPather => {
                let w = goal_unit(&self.modifier.bounded_goal);
                self.with_view(|v| modifiers::wall_pather_can_enter(v, w, x, y))
            }
            Kind::Storm(s) => {
                let st = storm_state(&s, &self.modifier.bounded_goal);
                self.with_view(|v| modifiers::storm_can_enter(v, &st, x, y))
            }
            _ => tile != 0,
        }
    }
}

impl EeAStarModifier {
    /// The bounded modifier's `CheckNode` (slot +0x0c; its result unused): the attackable modifier moves the
    /// destination and the goal tile onto a node within range of the destination.
    pub(crate) fn check_node(&self, node: Option<(i32, i32)>) -> bool {
        match self.kind {
            Kind::Attackable { range_squared, .. } => {
                let Some((x, y)) = node else { return true };
                let goal_rc = self.bounded_goal.lock().unwrap();
                let mut g = goal_rc.as_ref().expect("attackable modifier attached to goal").lock().unwrap();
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

/// Read both sub-sectors and their parents together. Storm hill queries
/// still run after the area records have been released.
struct SectorStep {
    other: bool,
    straight: bool,
    kind: i32,
    location: crate::astar::hull::EeHullPoint,
}

impl SectorStep {
    fn read(areas: &super::objects::AreaTable, from: u64, to: u64) -> Self {
        let dest = areas.sub(to);
        let a = areas.sub(from).map_or(0, |s| s.sector);
        let b = dest.map_or(0, |s| s.sector);
        let center = |h| areas.sector(h).map(|s| s.center).unwrap_or_default();
        let straight = if a == b {
            true
        } else {
            let (a, b) = (center(a), center(b));
            a.x == b.x || a.y == b.y
        };
        Self {
            other: a != b,
            straight,
            kind: dest.map_or(0, |s| s.kind),
            location: dest.map(|s| s.location).unwrap_or_default(),
        }
    }

    /// Enemy influence applies a fixed penalty to a step, regardless
    /// of the number of hostile units in the surrounding nine regions.
    fn avoidance_cost(
        &self,
        view: &WorldView<'_>,
        table: &crate::cp::influence::EeCpInfluence,
        size: i32,
        player: u32,
    ) -> i32 {
        let cost = self.cost();
        if size == 0 {
            return cost;
        }
        let (rx, ry) = (self.location.x / size, self.location.y / size);
        let rect = crate::cp::influence::EeCpRect {
            left: rx.wrapping_sub(1),
            top: ry.wrapping_sub(1),
            right: rx.wrapping_add(1),
            bottom: ry.wrapping_add(1),
        };
        if crate::cp::ffi::influence_enemies(table, view, player, rect, true, true) > 0 {
            cost + 350
        } else {
            cost
        }
    }

    fn cost(&self) -> i32 {
        if !self.other {
            1
        } else if self.straight {
            10
        } else {
            14
        }
    }
}

/// `EEAIGraphHasPassableLink`: no link of the destination to `from`, or one with a passable end.
pub(super) fn has_passable_link(
    areas: &super::objects::AreaTable,
    flags: &[bool; 17],
    sector: &super::sector_rec::EeAStarSubSectorRecord,
    from: u64,
) -> bool {
    let id = areas.sub(from).map_or(0, |s| s.id);
    let links = sector.lists.links_of(id);
    let pass = |h| areas.sub(h).is_some_and(|s| flags.get(s.kind as usize).copied().unwrap_or(false));
    links.is_empty() || links.iter().rev().any(|link| pass(link.first) || pass(link.second))
}

/// Resolve the destination, gate and link endpoints in one read. No path-manager callbacks run here.
fn planner_can_enter(
    goal: &EeAStarGraphGoalRec,
    sector: u64,
    from: u64,
    check: GateCheck,
    player: Option<crate::ids::PlayerId>,
) -> bool {
    world_view::read_world(|world| {
        let areas = world.areas();
        let Some(dest) = areas.sub_object(sector) else { return false };
        let kind = dest.rec.kind;
        let pass = goal.path_flags.get(kind as usize).copied().unwrap_or(false)
            || (kind == TILE_GATE && check.allows(world, dest, player));
        pass && (from == 0
            || dest.rec.lists.links.is_empty()
            || has_passable_link(areas, &goal.path_flags, &dest.rec, from))
    })
}

impl Kind {
    /// The route planner's `CanEnter(sector, from)` (slot +0x08).
    pub(crate) fn graph_can_enter(&self, goal: &EeAStarGraphGoalRec, sector: u64, from: u64) -> bool {
        match *self {
            Kind::EnemyAvoidance(i) => planner_can_enter(
                goal,
                sector,
                from,
                GateCheck::Path,
                crate::ids::PlayerId::from_index(i.player as usize),
            ),
            Kind::WallPlanner(i) => planner_can_enter(
                goal,
                sector,
                from,
                GateCheck::Wall,
                crate::ids::PlayerId::from_index(i.player as usize),
            ),
            Kind::StormRain | Kind::StormSnow => true,
            _ => sector != 0,
        }
    }

    /// The route planner's `GetCost(parent, to)` (slot +0x04; `from` the parent node's sub sector).
    pub(crate) fn graph_cost(&self, from: u64, to: u64) -> i32 {
        let step = || world_view::read_world(|world| SectorStep::read(world.areas(), from, to));
        match *self {
            Kind::EnemyAvoidance(i) => world_view::read_world(|world| {
                // The influence table and diplomacy records are plain layout
                // reads. Evaluate them against the step's own sector snapshot.
                let route = SectorStep::read(world.areas(), from, to);
                let Some(view) = WorldView::from_world(world) else { return route.cost() };
                let Some((table, size)) = view.influence_table() else { return route.cost() };
                route.avoidance_cost(&view, table, size, i.player)
            }),
            Kind::WallPlanner(_) => step().cost(),
            Kind::StormRain | Kind::StormSnow => {
                let snow = *self == Kind::StormSnow;
                let SectorStep { other, straight, kind, location: loc } = step();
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
        let (kind, i) = match *self {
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
    world_view::read_world(|world| {
        let areas = world.areas();
        if other == 0 || other == this || areas.sub(this).is_none_or(|s| !s.lists.neighbors.contains(&other)) {
            return true;
        }
        areas.sub(other).is_none_or(|dest| has_passable_link(areas, flags, dest, this))
    })
}

// ---- the makers (one reference, the caller's)

/// `new EEAIBPGModifierEnemyIsAttackableByUnit(unit, target)`: both units referenced, the range the walker's
/// stats' squared.
pub fn new_attackable(unit: u64, target: u64) -> Modifier {
    let refs = UnitReferences::default();
    refs.change(unit, true);
    refs.change(target, true);
    let range = world_view::read_world(|world| {
        let u = world.units().get_by_handle(unit)?;
        Some(world.upgrade(u.unit.mStats?.raw_u64())?.fields.mRange)
    })
    .unwrap_or(0.0);
    new_with_references(Kind::Attackable { unit, target, range_squared: range * range }, refs)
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
