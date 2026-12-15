//! The transports' unit bodies over their C++ statements (the units' lane, round 7; were EEUnitClassTransports.cpp):
//! `TransportFindBoardingLocation` (the searches the unit utilities' Rust, as the C++ called them),
//! `TransportUnitCreated`, `TransportUnloadAt`, `LandTransportBadlyHurt`, `HelicopterTransportUnitCreated`,
//! `EEHelicopterTransportPathToGoal`, `SpaceTransportUnitCreated`, `SpaceTransportAddToTile`/`RemoveFromTile`,
//! `SpaceshipVirtual78`, `FortressHasRoom`, `FortressUnitCreated`, `FortressUnloadAt`.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_body::*;
use crate::units::uc_create::*;
use crate::units::uc_produce::*;
use crate::units::ucg_ground::UcgRust;
use ee_base::math::types::GeTransformation;
use ee_base::math::um::{floor_unsigned, lrintf};

/// `gFortressUnloadCost` (0x4c8fa4, a word never written: units round 22, was EEUnitClass.cpp's): the faith a
/// teleporter spends per full unload
pub const FORTRESS_UNLOAD_COST: u16 = 100;
const MOVEMENT_LAND: u8 = 2;
const UNIT_TYPE_SIEGE04_TOWER: i64 = 0x67;
const UNIT_TYPE_SIEGE06_HEAVY_TOWER: i64 = 0x134;
const UNIT_TYPE_TELEPORTER: i64 = 0x313;
const GOAL_EXPLORE: u8 = crate::unit_ids::EEUnitGoalKind::kGoalExplore as u8;

#[derive(Default, Clone, Copy)]
pub struct Boarding {
    domains: u8,
    velocity: f32,
    size: i32,
}

#[derive(Default, Clone, Copy)]
pub struct Fortress {
    unit_type: i64,
    power: i32,
    capacity: i32,
}

pub trait UcxRust: UcRust + UcgRust {
    fn boarding(&self, cargo: u64) -> Boarding;
    fn pick_adjacent(&mut self, transport: u64, cargo: u64, out: &mut [f32; 3]) -> bool;
    fn unload_now(&mut self, unit: u64, cargo: u64);
    fn unload(&mut self, unit: u64, tile: [i32; 2], tower: bool);
    fn height_at(&mut self, class: u64, unit: u64, at: [f32; 3]) -> f32;
    fn destination(&mut self, unit: u64, goal: u64) -> [f32; 3];
    fn landing_point(&mut self, unit: u64, target: &mut [f32; 3]);
    fn total_population(&self, unit: u64) -> i32;
    fn clear_built(&mut self, unit: u64);
    fn fortress(&self, unit: u64) -> Fortress;
    fn unload_event(&mut self, unit: u64, tile: [i32; 2]);
}

/// `TransportFindBoardingLocation(transport, cargo, location, out)`: where cargo leaves the transport (a tile around
/// it for a unit that cannot move, else a free placement near the location; water for non-land units); whether one
/// was found. `out` is the caller's point (written as the original wrote it).
pub fn boarding_location<H: UcxRust + ?Sized>(
    h: &mut H,
    _class: u64,
    transport: u64,
    cargo: u64,
    location: [f32; 3],
    out: &mut [f32; 3],
) -> bool {
    let boarding = h.boarding(cargo);
    if boarding.velocity <= 0.0 {
        return h.pick_adjacent(transport, cargo, out);
    }
    let allow_water = boarding.domains & MOVEMENT_LAND == 0;
    let position = h.world_position(transport);
    let y = floor_unsigned(location[1]);
    let x = floor_unsigned(location[0]);
    let mut t = GeTransformation::IDENTITY;
    let p = FindPlacement {
        point: position,
        unit: transport,
        class: 0,
        x,
        y,
        size: boarding.size,
        rings: 1,
        flags: [false, allow_water, false, true],
        target: 0,
    };
    let found = h.find_placement(&p, &mut t.m);
    *out = if found { [t.m[0][3], t.m[1][3], t.m[2][3]] } else { location };
    found
}

/// `TransportUnitCreated(unit)`: a new transport set up as any unit, with its class's resource type and amount.
pub fn transport_created<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    base_unit_created(&mut *h, class, unit);
    h.edit_unit(unit, UnitEdit::ResourceFrom(class));
}

/// `TransportUnloadAt(transport, x, y)`: the cargo unloaded at a tile (siege towers with the tower flag set).
pub fn unload_at<H: UcxRust + ?Sized>(h: &mut H, class: u64, transport: u64, x: i64, y: i64) {
    let tower = matches!(h.class_profile(class).signed_type(), UNIT_TYPE_SIEGE04_TOWER | UNIT_TYPE_SIEGE06_HEAVY_TOWER);
    h.unload(transport, [x as i32, y as i32], tower);
}

/// The hit check and passenger list come from the same unit generation.
/// Unloading can change the list or even remove a passenger.
pub(super) struct UnloadPassengers {
    transport: u64,
    passengers: Vec<u64>,
}

impl UnloadPassengers {
    pub(super) fn read(
        world: &crate::World,
        unit: &crate::world::Unit,
        class: Option<&crate::world::UnitClass>,
    ) -> Option<Self> {
        use super::kinds::{class_kinds_of, EE_CLASS_KIND_LAND_TRANSPORT};
        if class_kinds_of(class?.fields.mCategory) & EE_CLASS_KIND_LAND_TRANSPORT == 0 {
            return None;
        }
        let transport = world.units().get(unit.unit.mComplexUnit?)?;
        let passengers = transport.complex.mCargo.iter().map(|&id| world.units().handle_of_opt(id)).collect();
        Some(Self { transport: transport.as_handle(), passengers })
    }

    /// `LandTransportBadlyHurt`: unload the original list in order, skipping holes.
    pub(super) fn run(self, h: &mut (impl UcxRust + ?Sized)) {
        for one in self.passengers {
            if one != 0 {
                h.unload_now(self.transport, one);
            }
        }
    }
}

/// The new unit lifted to its flying height (the helicopter's and the spaceship's creation tail), from the location
/// it had before its set up
fn lift<H: UcxRust + ?Sized>(h: &mut H, class: u64, unit: u64, t: &mut GeTransformation) {
    let z = h.height_at(class, unit, [t.m[0][3], t.m[1][3], t.m[2][3]]);
    t.m[2][3] = z;
    h.apply_transform(unit, &t.m);
    h.edit_unit(unit, UnitEdit::Height(z));
}

/// `HelicopterTransportUnitCreated(unit)`: a new transport helicopter set up as a transport, lifted to its flying
/// height.
pub fn helicopter_created<H: UcxRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut t = GeTransformation::IDENTITY;
    h.read_transform(unit, &mut t.m);
    transport_created(&mut *h, class, unit);
    lift(h, class, unit, &mut t);
}

/// `SpaceshipVirtual78(unit)`: a new spaceship set up as any unit, lifted to its flying height.
pub fn spaceship_created<H: UcxRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut t = GeTransformation::IDENTITY;
    h.read_transform(unit, &mut t.m);
    base_unit_created(&mut *h, class, unit);
    lift(h, class, unit, &mut t);
}

/// `SpaceTransportUnitCreated(unit)`: a new space transport at its flying height, with the class's resource.
pub fn space_created<H: UcxRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    spaceship_created(&mut *h, class, unit);
    h.edit_unit(unit, UnitEdit::ResourceFrom(class));
}

/// `SpaceTransportAddToTile(unit)` (`add`) / `SpaceTransportRemoveFromTile(unit)`: the transport on (off) its own
/// tile only.
pub fn space_tile<H: UcxRust + ?Sized>(h: &mut H, _class: u64, unit: u64, add: bool) {
    let complex = h.complex_handle(unit);
    let ([x, y], _) = h.tile_status(unit);
    let tile = h.tile_at([x, y]);
    if tile != 0 {
        h.tile_membership(tile, complex, add);
    }
}

/// `EEHelicopterTransportPathToGoal(class, unit)`: the path to the goal's destination (an explore goal's at the
/// cruise altitude), at its landing point.
pub fn helicopter_path<H: UcHost + UcxRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let position = h.physical_position(unit);
    let goal = h.current_goal(unit);
    let mut target = h.destination(unit, goal);
    if h.goal_type(goal) == GOAL_EXPLORE {
        target[2] = h.class_profile(class).cruise;
    }
    h.landing_point(unit, &mut target);
    h.path_toward(unit, position, target, false);
}

/// `FortressHasRoom(unit, cargo)`: whether the player's population has room for the cargo's cost.
pub fn fortress_has_room<H: UcxRust + ?Sized>(h: &mut H, _class: u64, unit: u64, cargo: u64) -> bool {
    let cargo_class = h.class_of_unit(cargo);
    let total = h.total_population(unit);
    let cost = h.class_profile(cargo_class).weight;
    total.wrapping_add(cost) <= h.population_limit(unit)
}

/// `FortressUnitCreated(unit)`: a new fortress set up as built, with a 1 s regeneration timer.
pub fn fortress_created<H: UcxRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    h.clear_built(unit);
    base_unit_created(&mut *h, class, unit);
    h.edit_unit(unit, UnitEdit::RegenerationTimer(1000));
}

/// `FortressUnloadAt(transport, x, y)`: a teleporter needs its unload cost in faith and spends it in proportion to
/// the cargo unloaded (else warns its owner); other fortresses unload as transports.
pub fn fortress_unload_at<H: UcxRust + ?Sized>(h: &mut H, class: u64, transport: u64, x: i64, y: i64) {
    let fortress = h.fortress(transport);
    if fortress.unit_type != UNIT_TYPE_TELEPORTER {
        unload_at(h, class, transport, x, y);
        return;
    }
    let cost = FORTRESS_UNLOAD_COST;
    if fortress.power < i32::from(cost) {
        h.unload_event(transport, [x as i32, y as i32]);
        return;
    }
    let before = (fortress.capacity as u32).wrapping_sub(h.cargo_room(transport) as u32);
    unload_at(&mut *h, class, transport, x, y);
    let fortress = h.fortress(transport);
    let capacity = fortress.capacity;
    let after = (capacity as u32).wrapping_sub(h.cargo_room(transport) as u32);
    if before != after {
        let fraction = before.wrapping_sub(after) as f32 / capacity as f32;
        let power = fortress.power;
        h.edit_unit(transport, UnitEdit::Power(power.wrapping_sub(lrintf(fraction * f32::from(cost)) as i32)));
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::units::{cu_body, cu_cargo, host_fwd, rec, uc_body::game::Game, uca_air::UcaRust};
    impl UcxRust for Game {
        fn boarding(&self, cargo: u64) -> Boarding {
            rec::with_unit_and_class(cargo, |w, u, class| {
                let stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
                Boarding {
                    domains: class.map_or(0, |c| c.fields.mDomains),
                    size: class.map_or(0, |c| c.fields.mTileSize),
                    velocity: w.upgrade(stats).map_or(0.0, |s| s.fields.mMaxVelocity),
                }
            })
            .unwrap_or_default()
        }
        fn pick_adjacent(&mut self, transport: u64, cargo: u64, out: &mut [f32; 3]) -> bool {
            let tiles = crate::units::uu_ffi::tiles_around(transport, cargo, 1, 0, false);
            crate::units::uu_ffi::pick_tile_near(&tiles, transport, cargo, false, out)
        }
        fn unload_now(&mut self, unit: u64, cargo: u64) {
            cu_cargo::unload_cargo_now(&mut cu_body::game::Game::default(), unit, cargo);
        }
        fn unload(&mut self, unit: u64, [x, y]: [i32; 2], tower: bool) {
            cu_cargo::unload_cargo_at_tile(
                &mut cu_body::game::Game::default(),
                unit,
                i64::from(x),
                i64::from(y),
                tower,
            );
        }
        fn height_at(&mut self, class: u64, unit: u64, [x, y, z]: [f32; 3]) -> f32 {
            crate::units::ucn_noted::ee_units_ucn_height_at(class, unit, x, y, z)
        }
        fn destination(&mut self, unit: u64, goal: u64) -> [f32; 3] {
            let mut target = [0.0; 3];
            UcaRust::destination(self, unit, goal, &mut target);
            target
        }
        fn landing_point(&mut self, unit: u64, target: &mut [f32; 3]) {
            UcaRust::landing_point(self, unit, target)
        }
        fn total_population(&self, unit: u64) -> i32 {
            let player = crate::units::unit_queries::UnitQueries { unit, class: 0 }
                .inspect_target(|t| rec::player_handle_in(t.world, t.unit().and_then(|u| u.rts.mPlayer)));
            crate::cp::player_world::total_population(player, false, false) as i32
        }
        fn clear_built(&mut self, unit: u64) {
            cu_body::game::clear_built(unit)
        }
        fn fortress(&self, unit: u64) -> Fortress {
            rec::with_unit_and_class(unit, |_, u, class| Fortress {
                unit_type: class.map_or(0, |c| i64::from(c.fields.mUnitType)),
                capacity: class.map_or(0, |c| c.fields.mTransportCapacity),
                power: u.complex.mPower as i32,
            })
            .unwrap_or_default()
        }
        fn unload_event(&mut self, unit: u64, [x, y]: [i32; 2]) {
            let player = crate::units::unit_queries::UnitQueries { unit, class: 0 }
                .inspect_target(|t| rec::player_handle_in(t.world, t.unit().and_then(|u| u.rts.mPlayer)));
            host_fwd::add_event(player, x, y, host_fwd::NO_SOURCE, 2, 0x274e);
        }
    }
}

#[cfg(test)]
#[path = "ucx_transports_tests.rs"]
pub(crate) mod tests;
