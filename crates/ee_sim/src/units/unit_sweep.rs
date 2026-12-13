//! TEST ONLY: the units sweep of EE-SIM --unit-sweep (the simulation capture's units profile, tools/sim_capture.py;
//! the physics models' lane, round 2), moved whole from EEPhysicsSweep.cpp (the units' lane, round 5). No game of
//! the other capture profiles steps an airplane, a submarine, a sea animal or a spaceship (and a helicopter only in
//! the calamity game), so every five game minutes this sweep makes every player such units and sends them at the
//! next player: the models' bodies (pm_air.rs, pm_ground.rs) and the carrier planes' deck walk run in a played game,
//! and PMST records them.
//!
//! Each call, for every player with a unit on the map (its anchor: its first living building there, else its first
//! living unit): first its producers, each made once and again after its death, built, at the first tile around the
//! anchor (rings out to 40) where `EECanPlaceOnTile` takes it: an airport, a dock, a navy yard, an aircraft carrier
//! (on water) and a space carrier (in space; a map without water or space has none of those). Then one unit of
//! every second class of the swept models (airplane, helicopter, submarine, sea animal, spaceship; not the
//! buildings, shots, bombs, missiles and torpedoes), the half by the call and player, produced as the game produces
//! it (`EEUnitClass::ProduceUnit`): aircraft into the producer of their air traffic type (airport, carrier, navy
//! yard, space carrier), sea units at the dock, space units at the space carrier, the rest at the anchor. Each new
//! unit then gets one goal at the next player: armed units attack (aircraft and helicopters the anchor, or the
//! carrier every second class; sea units the carrier, else the dock; space units the space carrier), the others move
//! to it. Everything is in the unit and class tables' order and draws no random number of its own.
//!
//! The world is read through the views; the host (sweep_game.rs, game core round 26: was EEPhysicsSweep.cpp's
//! `ee_units_sweep_host`) makes the units, produces them, gives the goals and answers the class's virtual tests.

use crate::world::{ClassView, PlayerView, UnitView, WorldRead, WorldView};

// The sweeps' host operations (`ee_units_sweep_host(op, a, b, c, d, point)`: each one C++ call; the point is the
// four floats a call reads or writes, [`SweepHost::point`]):

/// class `a`'s `IsBuilding()`
pub const EE_UNITS_SWEEP_OP_IS_BUILDING: i32 = 10;
/// class `a`'s `IsLandBuilding()`
pub const EE_UNITS_SWEEP_OP_IS_LAND_BUILDING: i32 = 11;
/// class `a`'s `IsAircraft()`
pub const EE_UNITS_SWEEP_OP_IS_AIRCRAFT: i32 = 12;
/// class `a`'s `mPhysicsModel->mKind` (its `gPhysicsModels` index; 0xff: no model)
pub const EE_UNITS_SWEEP_OP_MODEL_KIND: i32 = 13;
/// class `a`'s `CreateUnit(c, d, player b's id, false, NULL)` -> the `EEUnit*` (0: none)
pub const EE_UNITS_SWEEP_OP_CREATE_UNIT: i32 = 14;
/// player `a`'s `AddPendingUnits(false, true)`
pub const EE_UNITS_SWEEP_OP_ADD_PENDING: i32 = 15;
/// `gWorld.FlushQueuedPlacements()`
pub const EE_UNITS_SWEEP_OP_FLUSH_PLACEMENTS: i32 = 16;
/// unit `a`'s `GetComplexUnit()->SetBuilt(1, 0, 1)`
pub const EE_UNITS_SWEEP_OP_SET_BUILT: i32 = 17;
/// `gWorld.mMap->PlaceUnitOnGround(a)`
pub const EE_UNITS_SWEEP_OP_PLACE_ON_GROUND: i32 = 18;
/// producer `a`'s class `ProduceUnit(a, class b, false)` -> 1 done
pub const EE_UNITS_SWEEP_OP_PRODUCE_UNIT: i32 = 19;
/// `EEUnitGoal::NewAttackUnit(a, b, true, false)`
pub const EE_UNITS_SWEEP_OP_NEW_ATTACK_ORDER: i32 = 20;
/// unit `a`'s `GetPosition(point)`
pub const EE_UNITS_SWEEP_OP_POSITION: i32 = 21;
/// `EEUnitGoal::NewLocation(&point, false, true, false, 0.0f, false, 0)`
pub const EE_UNITS_SWEEP_OP_NEW_LOCATION_ORDER: i32 = 22;
/// unit `a`'s `SetGoal(goal b, 0, 0)`
pub const EE_UNITS_SWEEP_OP_SET_GOAL: i32 = 23;
/// `EEActiveGroup::New(player a)`
pub const EE_UNITS_SWEEP_OP_GROUP_NEW: i32 = 24;
/// group `a`'s `AddMember(b, true)`
pub const EE_UNITS_SWEEP_OP_ADD_MEMBER: i32 = 25;
// (26 and 28 were the formation's Create and Dereference: Rust since units round 21)
/// group `a`'s `SetFormation(b)`
pub const EE_UNITS_SWEEP_OP_SET_FORMATION: i32 = 27;
/// group `a`'s `SetGoal(goal b, c != 0)`
pub const EE_UNITS_SWEEP_OP_GROUP_SET_GOAL: i32 = 29;
/// group `a` into its player's pending groups
pub const EE_UNITS_SWEEP_OP_ADD_PENDING_GROUP: i32 = 30;
/// group `a`'s `Plan()`
pub const EE_UNITS_SWEEP_OP_PLAN: i32 = 31;
/// town `a`'s `mPatrolGroup`
pub const EE_UNITS_SWEEP_OP_TOWN_PATROL: i32 = 32;
/// `gPhysics->GetRandom(0, 0x3fffffff)`
pub const EE_UNITS_SWEEP_OP_RANDOM: i32 = 33;
/// goal `a`'s `GetGoalLocation(point)`
pub const EE_UNITS_SWEEP_OP_GOAL_LOCATION: i32 = 34;
/// goal `a`'s `SetUseGroupMovement(b != 0)`
pub const EE_UNITS_SWEEP_OP_GROUP_MOVEMENT: i32 = 35;
/// player `a`'s `GetNumPendingGroups()`
pub const EE_UNITS_SWEEP_OP_PENDING_GROUPS: i32 = 36;
/// group `a`'s `TellGroup(unit b, point)`
pub const EE_UNITS_SWEEP_OP_TELL: i32 = 9;
/// the goals (ag_sweep.rs `EE_UNITS_SWEEP_GOAL_*` added): unit `a`, target `b` (a unit or a patrol group), the point
/// (a move's yaw its fourth float)
pub const EE_UNITS_SWEEP_OP_GOAL_MOVE: i32 = 40;
pub const EE_UNITS_SWEEP_OP_GOAL_ATTACK_UNIT: i32 = 41;
pub const EE_UNITS_SWEEP_OP_GOAL_ATTACK_GROUND: i32 = 42;
pub const EE_UNITS_SWEEP_OP_GOAL_GATHER: i32 = 43;
pub const EE_UNITS_SWEEP_OP_GOAL_HEAL: i32 = 44;
pub const EE_UNITS_SWEEP_OP_GOAL_EXPLORE: i32 = 45;
pub const EE_UNITS_SWEEP_OP_GOAL_UNLOAD: i32 = 46;
pub const EE_UNITS_SWEEP_OP_GOAL_PATROL: i32 = 47;

/// The host (sweep_game.rs `sweep`).
pub trait SweepHost {
    /// Arguments and results passed between this sweep and its host. No other sweep observes them.
    fn point(&mut self) -> &mut [f32; 4];
    fn op(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64;
}

/// The game's host.
#[derive(Default)]
pub struct Game {
    point: [f32; 4],
}

#[cfg(not(test))]
use crate::units::sweep_game::sweep as ee_units_sweep_host;

#[cfg(test)]
fn ee_units_sweep_host(_op: i32, _a: u64, _b: u64, _c: i64, _d: i64, _f: &mut [f32; 4]) -> i64 {
    0
}

impl SweepHost for Game {
    fn point(&mut self) -> &mut [f32; 4] {
        &mut self.point
    }

    fn op(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
        ee_units_sweep_host(op, a, b, c, d, &mut self.point)
    }
}

/// A unit's `GetPosition` (the point's first three floats).
pub fn unit_position(h: &mut dyn SweepHost, unit: u64) -> [f32; 3] {
    h.op(EE_UNITS_SWEEP_OP_POSITION, unit, 0, 0, 0);
    let p = h.point();
    [p[0], p[1], p[2]]
}

// ee/EEUnitClassIDs.h
const TYPE_AIRPORT: i64 = 0x42;
const TYPE_DOCK: i64 = 0x24;
const TYPE_NAVY_YARD: i64 = 0x41;
const TYPE_CARRIER: i64 = 0x7e;
const TYPE_SPACE_CARRIER: i64 = 0x2f3;
const CATEGORY_PROJECTILE: u64 = 9;
const CATEGORY_BOMB: u64 = 0xb;
const CATEGORY_MISSILE: u64 = 0xc;
const CATEGORY_TORPEDO: u64 = 0x14;
const CATEGORY_NAVAL_BUILDING: u64 = 0x15;
const CATEGORY_SPACE_BUILDING: u64 = 0x20;
const MOVEMENT_SEA: u8 = 4;
const MOVEMENT_SPACE: u8 = 8;

/// The producers, by their index in a player's row; an aircraft's air traffic type t is produced by `TRAFFIC[t]`.
const AIRPORT: usize = 0;
const DOCK: usize = 1;
const CARRIER: usize = 3;
const SPACE_CARRIER: usize = 4;
const PRODUCER_TYPES: [i64; 5] = [TYPE_AIRPORT, TYPE_DOCK, TYPE_NAVY_YARD, TYPE_CARRIER, TYPE_SPACE_CARRIER];
const TRAFFIC: [Option<usize>; 5] = [None, Some(AIRPORT), Some(CARRIER), Some(2), Some(SPACE_CARRIER)];

/// The tiles of the rings around (cx, cy) in the sweep's order: each ring's row y - r, then its sides, then row y + r.
pub fn ring_tiles(cx: i64, cy: i64, rings: i64) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for r in 1..=rings {
        for y in cy - r..=cy + r {
            let step = if y == cy - r || y == cy + r { 1 } else { 2 * r };
            let mut x = cx - r;
            while x <= cx + r {
                out.push((x, y));
                x += step;
            }
        }
    }
    out
}

/// Whether a class (its host info, category) is one of the swept models'.
pub fn swept(info: u32, category: u64) -> bool {
    if info & 3 != 0 {
        return false;
    }
    if !matches!((info >> 8) & 0xff, 1 | 2 | 5 | 9 | 11) {
        return false;
    }
    !matches!(
        category,
        CATEGORY_PROJECTILE
            | CATEGORY_BOMB
            | CATEGORY_MISSILE
            | CATEGORY_TORPEDO
            | CATEGORY_NAVAL_BUILDING
            | CATEGORY_SPACE_BUILDING
    )
}

/// The producer row a class comes from (None: the anchor; Some(None): none).
pub fn producer_for(aircraft: bool, traffic: i64, domains: u8) -> Option<Option<usize>> {
    if aircraft {
        return Some(if (1..=4).contains(&traffic) { TRAFFIC[traffic as usize] } else { None });
    }
    if domains & MOVEMENT_SPACE != 0 {
        return Some(Some(SPACE_CARRIER));
    }
    if domains & MOVEMENT_SEA != 0 {
        return Some(Some(DOCK));
    }
    None
}

/// The target of a new unit: (space carrier, carrier, dock, town) as the next player's.
pub fn target_of(domains: u8, class_index: usize, space: u64, carrier: u64, dock: u64, town: u64) -> u64 {
    let t = if domains & MOVEMENT_SPACE != 0 {
        space
    } else if domains & MOVEMENT_SEA != 0 {
        if carrier != 0 {
            carrier
        } else {
            dock
        }
    } else if class_index & 2 != 0 && carrier != 0 {
        carrier
    } else {
        town
    };
    if t == 0 {
        town
    } else {
        t
    }
}

fn on_map(u: &UnitView<'_>) -> bool {
    u.complex_unit_handle() != 0 && u.hit_points() > 0 && u.has_tile_node() && u.tile_xy().0 != -10000
}

/// class `class`: bit 0 `IsBuilding()`, bit 1 `IsLandBuilding()`, bit 2 `IsAircraft()`, bits 8.. the index of its
/// `mPhysicsModel` in `gPhysicsModels` (0xff: no model)
fn class_info(h: &mut dyn SweepHost, class: u64) -> u32 {
    let mut on = |op: i32| u32::from(h.op(op, class, 0, 0, 0) != 0);
    let flags = on(EE_UNITS_SWEEP_OP_IS_BUILDING)
        | on(EE_UNITS_SWEEP_OP_IS_LAND_BUILDING) << 1
        | on(EE_UNITS_SWEEP_OP_IS_AIRCRAFT) << 2;
    flags | (h.op(EE_UNITS_SWEEP_OP_MODEL_KIND, class, 0, 0, 0) as u32) << 8
}

/// Class `class`'s new unit at (x, y) for `player`: its id first (the player's insert gives it: finishing it
/// activates it, and the active list holds ids), the queued placements flushed, built when it has a tile node, put
/// on the ground -> its id (0: none).
fn create(h: &mut dyn SweepHost, t: &WorldRead, class: u64, player: u64, x: i64, y: i64) -> i64 {
    let unit = h.op(EE_UNITS_SWEEP_OP_CREATE_UNIT, class, player, x, y) as u64;
    if unit == 0 {
        return 0;
    }
    h.op(EE_UNITS_SWEEP_OP_ADD_PENDING, player, 0, 0, 0);
    h.op(EE_UNITS_SWEEP_OP_FLUSH_PLACEMENTS, 0, 0, 0, 0);
    if crate::units::rec::unit_view(t, unit).is_some_and(|u| u.has_tile_node()) {
        h.op(EE_UNITS_SWEEP_OP_SET_BUILT, unit, 0, 0, 0);
    }
    h.op(EE_UNITS_SWEEP_OP_PLACE_ON_GROUND, unit, 0, 0, 0);
    crate::units::rec::unit_view(t, unit).map_or(0, |u| i64::from(u.id()))
}

/// Producer `from` produces class `class`, its player's pending units added, the queued placements flushed -> done.
fn produce(h: &mut dyn SweepHost, from: u64, class: u64) -> bool {
    let done = h.op(EE_UNITS_SWEEP_OP_PRODUCE_UNIT, from, class, 0, 0) != 0;
    let player = crate::units::rec::unit_player_handle(from);
    h.op(EE_UNITS_SWEEP_OP_ADD_PENDING, player, 0, 0, 0);
    h.op(EE_UNITS_SWEEP_OP_FLUSH_PLACEMENTS, 0, 0, 0, 0);
    done
}

/// Unit `unit`'s goal at `target`: an attack, else a move to its position.
fn order(h: &mut dyn SweepHost, unit: u64, target: u64, attack: bool) {
    let goal = if attack {
        h.op(EE_UNITS_SWEEP_OP_NEW_ATTACK_ORDER, unit, target, 0, 0)
    } else {
        let at = unit_position(h, target);
        *h.point() = [at[0], at[1], at[2], 0.0];
        h.op(EE_UNITS_SWEEP_OP_NEW_LOCATION_ORDER, 0, 0, 0, 0)
    };
    h.op(EE_UNITS_SWEEP_OP_SET_GOAL, unit, goal as u64, 0, 0);
}

fn anchor(h: &mut dyn SweepHost, p: &PlayerView<'_>) -> u64 {
    let mut first = 0;
    for u in p.units() {
        if !on_map(&u) {
            continue;
        }
        let complex = u.complex_unit_handle();
        let class = u.complex_unit().and_then(|c| c.class()).map_or(0, |c| c.handle());
        if class_info(h, class) & 1 != 0 {
            return complex;
        }
        if first == 0 {
            first = complex;
        }
    }
    first
}

fn producer(t: &WorldRead, producers: &[[u32; 5]], p: usize, i: usize) -> u64 {
    let id = producers[p][i];
    if id == 0 {
        return 0;
    }
    UnitView::by_id(t, id).filter(on_map).map_or(0, |u| u.complex_unit_handle())
}

/// `EECanPlaceOnTile(player, NULL, type, x, y, false, 1, NULL)` (uu_ffi.rs; never in a unit test).
fn can_place(player: u64, ty: i64, x: i64, y: i64) -> bool {
    #[cfg(not(test))]
    return crate::units::uu_ffi::can_place_unit_on_tile(crate::units::uu_ffi::PlaceTileCheck {
        player,
        unit: 0,
        unit_type: ty as i32,
        tile: [x as i32, y as i32],
        skip_player_checks: false,
        ignore_owner: true,
    })
    .0;
    #[cfg(test)]
    {
        let _ = (player, ty, x, y);
        unreachable!("the game's placement test")
    }
}

fn find_spot(t: &WorldRead, player: u64, ty: i64, anchor: u64) -> Option<(i64, i64)> {
    let (cx, cy) = crate::units::rec::unit_view(t, anchor)?.tile_xy();
    let map = WorldView::global(t)?.map()?;
    ring_tiles(cx, cy, 40)
        .into_iter()
        .find(|&(x, y)| x >= 0 && y >= 0 && map.tile(x, y).is_some() && can_place(player, ty, x, y))
}

fn make_producers(
    h: &mut dyn SweepHost,
    t: &WorldRead,
    producers: &mut [[u32; 5]],
    p: usize,
    player: u64,
    anchor: u64,
) {
    for (i, &ty) in PRODUCER_TYPES.iter().enumerate() {
        if producer(t, producers, p, i) != 0 {
            continue;
        }
        let Some(class) = ClassView::by_index(t, ty as usize) else { continue };
        let Some((x, y)) = find_spot(t, player, ty, anchor) else { continue };
        let id = create(h, t, class.handle(), player, x, y);
        if id != 0 {
            producers[p][i] = id as u32;
        }
    }
}

/// Production may have inserted several units or changed the list head. The sweep
/// picks the last matching new complex unit in list order, not the highest ID.
fn produced_unit(world: &crate::World, player: PlayerView<'_>, class: u64, before: u32) -> Option<(u64, bool)> {
    let mut product = None;
    for unit in player.units_in(world) {
        if unit.id() > before && unit.class_in(world).is_some_and(|c| c.handle() == class) {
            if let Some(complex) = unit.complex_unit_in(world) {
                product = Some(complex);
            }
        }
    }
    let product = product?;
    let stats = crate::ids::StatsHandle::opt_u64(product.unit_fields().mStats);
    let attack = world.upgrade(stats).is_some_and(|s| s.fields.mAttack > 0.0);
    Some((product.handle(), attack))
}

/// Producer IDs persist between invocations on the simulation driver's five-minute schedule.
/// Host calls may access the world while this state is borrowed.
#[derive(Default)]
pub struct UnitSweep {
    calls: i32,
    producers: Vec<[u32; 5]>,
}

impl UnitSweep {
    pub fn run(&mut self) {
        let call = i64::from(self.calls);
        self.calls += 1;
        let (made, failed) = self.sweep(&mut Game::default(), call);
        eprintln!("EE-UNIT-SWEEP {call} made {made} failed {failed}");
    }

    /// One call of the sweep -> (made, failed).
    pub fn sweep(&mut self, h: &mut dyn SweepHost, call: i64) -> (i64, i64) {
        let t = crate::units::rec::read_token();
        let Some(world) = WorldView::global(&t) else { return (0, 0) };
        let n = world.num_players() as usize;
        let producers = &mut self.producers;
        if producers.len() < n {
            producers.resize(n, [0; 5]);
        }
        let mut anchors = vec![0u64; n];
        for (p, a) in anchors.iter_mut().enumerate().skip(1) {
            let Some(player) = world.player(p) else { continue };
            *a = anchor(h, &player);
            if *a != 0 {
                make_producers(h, &t, producers, p, player.handle(), *a);
            }
        }
        let (mut made, mut failed) = (0, 0);
        let classes = ClassView::count(&t);
        for p in 1..n {
            if anchors[p] == 0 {
                continue;
            }
            let Some(player) = world.player(p) else { continue };
            let mut q = p;
            loop {
                q = if q + 1 < n { q + 1 } else { 1 };
                if q == p || anchors[q] != 0 {
                    break;
                }
            }
            if q == p {
                continue;
            }
            let town = anchors[q];
            let carrier = producer(&t, producers, q, CARRIER);
            let dock = producer(&t, producers, q, DOCK);
            let space = producer(&t, producers, q, SPACE_CARRIER);
            for c in 0..classes {
                let Some(class) = ClassView::by_index(&t, c) else { continue };
                let f = &class.unit_class().fields;
                let info = class_info(h, class.handle());
                if !swept(info, class.category()) || (c + p + call as usize) & 1 != 0 {
                    continue;
                }
                let traffic: i32 = f.mAirTrafficType;
                let domains: u8 = f.mDomains;
                let from = match producer_for(info & 4 != 0, i64::from(traffic), domains) {
                    None => anchors[p],
                    Some(Some(i)) => producer(&t, producers, p, i),
                    Some(None) => 0,
                };
                if from == 0 {
                    failed += 1;
                    continue;
                }
                // Read each list in a single borrow. Production and placement may mutate both
                // the list and the arena, so only a copied ID crosses the host calls.
                let before =
                    crate::world::game_hooks::with_world(|w| player.units_in(w).map(|u| u.id()).max().unwrap_or(0));
                let handle = class.handle();
                if !produce(h, from, handle) {
                    failed += 1;
                    continue;
                }
                let Some((new, attack)) =
                    crate::world::game_hooks::with_world(|w| produced_unit(w, player, handle, before))
                else {
                    failed += 1;
                    continue;
                };
                made += 1;
                let target = target_of(domains, c, space, carrier, dock, town);
                order(h, new, target, attack);
            }
        }
        (made, failed)
    }
}

#[cfg(test)]
#[path = "unit_sweep_tests.rs"]
mod tests;
