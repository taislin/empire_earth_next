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
//! Placement and completion can each change the arena, so the sweep
//! passes stable unit IDs across those boundaries and resolves them again.

use crate::world::{game_hooks::GameWorld, PlayerView, UnitView, WorldView};
use std::panic::Location;

pub trait PlacementHost {
    fn create_unit(&mut self, class: u64, player_id: i32, tile: (i64, i64)) -> u64;
    fn add_pending(&mut self, player: u64);
    fn flush_placements(&mut self);
    fn place_on_ground(&mut self, unit: u64);
}

#[derive(Clone, Copy, Default)]
pub struct ClassInfo {
    pub building: bool,
    pub land_building: bool,
    pub aircraft: bool,
    pub model: Option<u8>,
}

/// The producing unit and its class, resolved together before issuing the order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Producer {
    pub unit: u64,
    pub class: u64,
}

pub enum Order {
    Attack(u64),
    Move([f32; 3]),
}

enum Command {
    Produce(Production),
    Issue(u64, Order),
}

pub trait UnitOrders: PlacementHost {
    fn produce(&mut self, producer: Producer, class: u64) -> bool;
    fn order(&mut self, unit: u64, order: Order);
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
pub fn swept(info: ClassInfo, category: u64) -> bool {
    if info.building || info.land_building {
        return false;
    }
    if !matches!(info.model, Some(1 | 2 | 5 | 9 | 11)) {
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

/// Class `class`'s new unit at (x, y) for `player`: its id first (the player's insert gives it: finishing it
/// activates it, and the active list holds ids), the queued placements flushed, built when it has a tile node, put
/// on the ground -> its id (0: none).
fn create(
    h: &mut dyn PlacementHost,
    owner: &dyn GameWorld,
    class: u64,
    player: u64,
    (x, y): (i64, i64),
    finish: &mut impl FnMut(u64),
) -> i64 {
    let mut player_id = 0;
    owner.read(Location::caller(), &mut |world| {
        player_id = world
            .player_id_of_addr(player as usize)
            .and_then(|slot| world.player(slot))
            .map_or(0, |pl| pl.rts.mPlayerID as i32);
    });
    let unit = h.create_unit(class, player_id, (x, y));
    if unit == 0 {
        return 0;
    }
    h.add_pending(player);
    h.flush_placements();
    // Placement and completion can both change the arena. Resolve the unit
    // after the flush, release the borrow, then finish it before grounding it.
    let mut placed = None;
    owner.read(Location::caller(), &mut |world| {
        placed = UnitView::from_world_handle(world, unit)
            .filter(UnitView::has_tile_node)
            .map(|u| u.complex_unit_handle_in(world));
    });
    if let Some(producer) = placed {
        finish(producer);
    }
    h.place_on_ground(unit);
    let mut id = 0;
    owner.read(Location::caller(), &mut |world| {
        id = world.units().get_by_handle(unit).map_or(0, |u| i64::from(u.rts.mUnitID));
    });
    id
}

/// Production can transfer or remove the producer before the pending list is flushed.
fn produce(h: &mut dyn UnitOrders, owner: &dyn GameWorld, request: &Production) -> bool {
    let done = h.produce(request.producer, request.class);
    let mut player = 0;
    owner.read(Location::caller(), &mut |world| {
        let id = world.units().get_by_handle(request.producer.unit).and_then(|u| u.rts.mPlayer);
        player = crate::units::rec::player_handle_in(world, id);
    });
    h.add_pending(player);
    h.flush_placements();
    done
}

fn position(world: &crate::World, target: u64) -> [f32; 3] {
    let Some(u) = UnitView::from_world_handle(world, target) else { return [0.0; 3] };
    if u.is_complex() {
        return u.location_in(world);
    }
    let (x, y) = u.tile_xy();
    [x as f32 + 0.5, y as f32 + 0.5, u.tile_in(world).map_or(0.0, |tile| tile.height())]
}

fn anchor(world: &crate::World, player: PlayerView<'_>) -> u64 {
    let mut first = 0;
    for u in player.units_in(world) {
        let Some(complex) = u.complex_unit_in(world) else { continue };
        if u.hit_points() <= 0 || !u.has_tile_node() || u.tile_xy().0 == -10000 {
            continue;
        }
        if complex
            .class_in(world)
            .is_some_and(|class| crate::units::cls_dispatch::is_building(class.category() as usize))
        {
            return complex.handle();
        }
        if first == 0 {
            first = complex.handle();
        }
    }
    first
}

/// The previous producer, its replacement class and the placement origin must
/// belong to the same arena. Never retain these borrows across placement.
fn producer_plan(
    world: &crate::World,
    anchor: &crate::world::Unit,
    id: u32,
    index: usize,
) -> Option<(u64, (i64, i64))> {
    if producer_in(world, id) != 0 {
        return None;
    }
    let class = world.unit_classes().handle_at(index)?;
    Some((class, (i64::from(anchor.rts.mTileX), i64::from(anchor.rts.mTileY))))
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

fn find_spot(world: WorldView<'_>, player: u64, ty: i64, (cx, cy): (i64, i64)) -> Option<(i64, i64)> {
    // Re-read the published map after every placement callback.
    let map = world.map()?;
    ring_tiles(cx, cy, 40)
        .into_iter()
        .find(|&(x, y)| x >= 0 && y >= 0 && map.tile(x, y).is_some() && can_place(player, ty, x, y))
}

fn make_producers(
    h: &mut dyn UnitOrders,
    owner: &dyn GameWorld,
    world: WorldView<'_>,
    producers: &mut [u32; 5],
    player: PlayerView<'_>,
    finish: &mut impl FnMut(u64),
) -> u64 {
    // The anchor is chosen once. A placement may change its position or
    // remove it, so revalidate it before planning another producer.
    let mut selected = None;
    let mut pending = PRODUCER_TYPES.into_iter().enumerate();
    loop {
        let mut plan = None;
        owner.read(Location::caller(), &mut |w| {
            let handle = *selected.get_or_insert_with(|| anchor(w, player));
            let Some(unit) = w.units().get_by_handle(handle) else { return };
            plan = pending.find_map(|(i, ty)| {
                let (class, origin) = producer_plan(w, unit, producers[i], ty as usize)?;
                Some((i, ty, class, origin))
            });
        });
        let Some((i, ty, class, origin)) = plan else { break };
        let Some((x, y)) = find_spot(world, player.handle(), ty, origin) else { continue };
        let id = create(h, owner, class, player.handle(), (x, y), finish);
        if id != 0 {
            producers[i] = id as u32;
        }
    }
    selected.unwrap_or_default()
}

/// Do not retain class or unit references across ProduceUnit or the
/// following placement and order callbacks.
#[derive(Debug, PartialEq)]
struct Production {
    class: u64,
    index: usize,
    domains: u8,
    producer: Producer,
    before: u32,
}

fn producer_in(world: &crate::World, id: u32) -> u64 {
    if id == 0 {
        return 0;
    }
    UnitView::from_world_saved_id(world, id)
        .or_else(|| UnitView::from_world_handle(world, world.unit_store.object_of(id)?))
        .filter(|u| u.hit_points() > 0 && u.has_tile_node() && u.tile_xy().0 != -10000)
        .and_then(|u| u.complex_unit_in(world))
        .map_or(0, |u| u.handle())
}

#[derive(Debug, PartialEq)]
enum ProductionStep {
    Produce(Production),
    Order { request: Production, unit: u64, attack: bool },
}

/// Scan in table order until the first request that needs a host call. The
/// next scan starts after this request and observes any changes it made.
fn next_production(
    world: &crate::World,
    player: PlayerView<'_>,
    anchor: u64,
    producers: &[u32; 5],
    classes: &mut impl Iterator<Item = usize>,
    pending: Option<Production>,
    failed: &mut i64,
) -> Option<ProductionStep> {
    use crate::units::cls_dispatch;
    // The host reported success. Only a matching new unit needs an order.
    // Otherwise the same post-callback state can supply the next request.
    if let Some(request) = pending {
        if let Some((unit, attack)) = produced_unit(world, player, request.class, request.before) {
            return Some(ProductionStep::Order { request, unit, attack });
        }
        *failed += 1;
    }
    for index in classes {
        let Some(class) = world.unit_classes().at(index) else { continue };
        let f = &class.fields;
        let info = ClassInfo {
            building: cls_dispatch::is_building(f.mCategory as usize),
            land_building: cls_dispatch::is_land_building(f.mCategory as usize),
            aircraft: cls_dispatch::is_aircraft(class),
            model: crate::units::pm::model_kind_of_raw(class.links.mPhysicsModel.raw()).map(|k| k as u8),
        };
        if !swept(info, u64::from(f.mCategory)) {
            continue;
        }
        let from = match producer_for(info.aircraft, i64::from(f.mAirTrafficType), f.mDomains) {
            None => anchor,
            Some(Some(i)) => producer_in(world, producers[i]),
            Some(None) => 0,
        };
        if from == 0 {
            *failed += 1;
            continue;
        }
        let before = player.units_in(world).map(|u| u.id()).max().unwrap_or(0);
        return Some(ProductionStep::Produce(Production {
            class: class.as_handle(),
            index,
            domains: f.mDomains,
            producer: Producer {
                unit: from,
                class: world
                    .units()
                    .get_by_handle(from)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .map_or(0, |c| c.as_handle()),
            },
            before,
        }));
    }
    None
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
    #[cfg(not(test))]
    calls: i32,
    producers: Vec<[u32; 5]>,
}

impl UnitSweep {
    /// Finish each placed producer synchronously on the invoking driver's input stream.
    #[cfg(not(test))]
    pub fn run(&mut self, owner: &dyn GameWorld, world: Option<WorldView<'_>>, finish: impl FnMut(u64)) {
        let call = i64::from(self.calls);
        self.calls += 1;
        let (made, failed) =
            self.sweep(&mut crate::units::sweep_game::UnitSweepHost(owner), call, owner, world, finish);
        eprintln!("EE-UNIT-SWEEP {call} made {made} failed {failed}");
    }

    /// One call of the sweep -> (made, failed).
    pub fn sweep(
        &mut self,
        h: &mut dyn UnitOrders,
        call: i64,
        owner: &dyn GameWorld,
        world: Option<WorldView<'_>>,
        mut finish: impl FnMut(u64),
    ) -> (i64, i64) {
        let Some(world) = world else { return (0, 0) };
        let n = world.num_players() as usize;
        let producers = &mut self.producers;
        if producers.len() < n {
            producers.resize(n, [0; 5]);
        }
        let mut anchors = vec![0u64; n];
        for (p, a) in anchors.iter_mut().enumerate().skip(1) {
            let Some(player) = world.player(p) else { continue };
            *a = make_producers(h, owner, world, &mut producers[p], player, &mut finish);
        }
        let (mut made, mut failed) = (0, 0);
        let mut class_count = None;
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
            // Freeze the class range for the sweep and targets for this player.
            // No callback precedes the first candidate scan. Subsequent scans
            // still resolve each class and producer afresh after every order.
            let mut scan = None;
            let mut pending = None;
            loop {
                let mut step = None;
                owner.read(Location::caller(), &mut |w| {
                    let (candidates, targets) = scan.get_or_insert_with(|| {
                        let end = *class_count.get_or_insert_with(|| w.class_count());
                        let candidates = (((p + call as usize) & 1)..end).step_by(2);
                        let targets = [CARRIER, DOCK, SPACE_CARRIER].map(|i| producer_in(w, producers[q][i]));
                        (candidates, targets)
                    });
                    step =
                        next_production(w, player, anchors[p], &producers[p], candidates, pending.take(), &mut failed)
                            .map(|production| match production {
                                ProductionStep::Produce(request) => Command::Produce(request),
                                ProductionStep::Order { request, unit, attack } => {
                                    let [carrier, dock, space] = *targets;
                                    let target = target_of(request.domains, request.index, space, carrier, dock, town);
                                    Command::Issue(
                                        unit,
                                        if attack { Order::Attack(target) } else { Order::Move(position(w, target)) },
                                    )
                                }
                            });
                });
                match step {
                    None => break,
                    Some(Command::Produce(request)) => {
                        if produce(h, owner, &request) {
                            pending = Some(request);
                        } else {
                            failed += 1;
                        }
                    }
                    Some(Command::Issue(unit, order)) => {
                        made += 1;
                        h.order(unit, order);
                    }
                }
            }
        }
        (made, failed)
    }
}

#[cfg(test)]
#[path = "unit_sweep_tests.rs"]
mod tests;
