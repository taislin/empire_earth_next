//! TEST ONLY notes around the unit classes' bodies (UCBD; the units' lane, round 10): each `ee_units_ucn_*` is an
//! `EEUnitClass` member's (or a building helper's) note and its body, the words in the order the C++ wrapper wrote
//! them (ee/EEUnitClassKinds.h `EEUCNote` until this round): the inputs, the body's call, the outputs. The note
//! builder is ucbd_note.rs's [`Note`]; the world it reads is the views ([`W`]).

use crate::units::rec::unit_view;
use crate::units::ucbd_note::{Note, NoteWorld, UcbdGame};
use crate::world::WorldRead;

/// The views a note reads.
struct W;

fn read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::units::uu_host::read(f)
}

impl NoteWorld for W {
    fn unit_id(&mut self, unit: u64) -> u32 {
        read(|t| unit_view(t, unit).map_or(0, |u| u.id()))
    }
    fn class_type(&mut self, class: u64) -> u32 {
        crate::units::uu_host::class_read(class, |c| c.unit_type() as u32)
    }
    fn path(&mut self, unit: u64) -> Vec<[f32; 5]> {
        crate::units::waypoints::with_list(unit, |list| {
            (0..list.len())
                .filter_map(|i| list.get(i))
                .map(|w| [w.location[0], w.location[1], w.location[2], w.distance, w.start_distance])
                .collect()
        })
        .unwrap_or_default()
    }
    fn location(&mut self, unit: u64) -> [f32; 3] {
        read(|t| unit_view(t, unit).map_or([0.0; 3], |u| u.location()))
    }
    fn goal(&mut self, unit: u64) -> Option<(u8, Option<[f32; 3]>)> {
        let goal = read(|t| unit_view(t, unit).map_or(0, |u| u.goal_handle()));
        if goal == 0 {
            return None;
        }
        let kind = read(|t| unit_view(t, unit).and_then(|u| u.goal()).map_or(0, |g| g.0));
        // EEGoalHasLocation: a location goal or a heal goal
        let point = (kind == crate::units::location::GOAL_LOCATION || kind == crate::combat::goal_heal::GOAL_HEAL_UNIT)
            .then(|| {
                let p = crate::units::goal_calls::ee_units_goal_location_point_any(
                    goal as usize as *const crate::units::goal_obj::EeUnitsGoalBase,
                );
                [p.x, p.y, p.z]
            });
        Some((kind, point))
    }
    fn tiles(&mut self, v: u64) -> Vec<[i32; 2]> {
        crate::units::uu_host::tiles_of_handle(v)
    }
    fn units(&mut self, v: u64) -> Vec<u64> {
        crate::units::uu_host::units_of_handle(v)
    }
    fn home_base(&mut self, unit: u64) -> u64 {
        read(|t| unit_view(t, unit).map_or(0, |u| u.home_base_handle()))
    }
    fn resource(&mut self, unit: u64) -> (i32, u32) {
        read(|t| unit_view(t, unit).map_or((0, 0), |u| (u.resource_amount() as i32, u.resource_type() as u32)))
    }
}

fn note(kind: u32) -> Note {
    Note::begin(&mut UcbdGame, kind)
}

fn done(n: Note) {
    n.end(&mut UcbdGame);
}

fn uck(what: i32, class: u64, unit: u64, a: u64, b: i64, c: i64, f: f32) -> i64 {
    crate::units::uck_kinds::game::call(what, [class, unit, a], [b, c], f)
}

use crate::units::uck_kinds as k;

// ---- EEUnitClassKinds.cpp's dispatchers

/// `CanUnloadAt` (note 2).
pub fn ee_units_ucn_can_unload_at(class: u64, transport: u64, x: i32, y: i32) -> bool {
    let mut n = note(2);
    n.c(&mut W, class).u(&mut W, transport).i(i64::from(x)).i(i64::from(y));
    let r = crate::units::cls_host::ee_units_tr_can_unload_at(class, transport, x, y);
    n.i(i64::from(r));
    done(n);
    r
}

/// `FilterLoadable` (note 6) over Rust lists (units round 22: the uh host's lists were C++ vectors).
pub fn filter_loadable_list(class: u64, units: &mut Vec<u64>, transport: u64, rejected: &mut Vec<u64>) {
    let mut n = note(6);
    n.c(&mut W, class).ul(&mut W, units).u(&mut W, transport).ul(&mut W, rejected);
    crate::units::cls_host::tr_filter_loadable_list(class, units, transport, rejected);
    n.ul(&mut W, units).ul(&mut W, rejected);
    done(n);
}

/// `FindBoardingLocation` (note 32).
pub fn ee_units_ucn_boarding_location(
    class: u64,
    unit: u64,
    transport: u64,
    at: &[f32; 3],
    out: &mut [f32; 3],
) -> bool {
    let mut n = note(32);
    n.c(&mut W, class).u(&mut W, unit).u(&mut W, transport).p(*at);
    let r = uck(
        k::EE_UNITS_UCK_DO_BOARDING_LOCATION,
        class,
        unit,
        transport,
        at.as_ptr() as usize as i64,
        out.as_mut_ptr() as usize as i64,
        0.0,
    ) != 0;
    n.i(i64::from(r));
    n.p(*out);
    done(n);
    r
}

/// `FindRendezvousTiles` (note 4).
pub fn ee_units_ucn_rendezvous_tiles(
    class: u64,
    units: &[u64],
    transport: u64,
    out_transport: &mut [i32; 2],
    out_unit: &mut [i32; 2],
) {
    let mut n = note(4);
    n.c(&mut W, class).ul(&mut W, units).u(&mut W, transport);
    crate::units::cls_host::ee_units_tr_rendezvous_tiles(class, units, transport, out_transport, out_unit);
    n.t(*out_transport).t(*out_unit);
    done(n);
}

/// `FindUnloadTiles` (note 5).
pub fn ee_units_ucn_unload_tiles(
    class: u64,
    transport: u64,
    destination: [i32; 2],
    out_unload: &mut [i32; 2],
    out_first: &mut [i32; 2],
    out_tile: &mut [i32; 2],
) {
    let mut n = note(5);
    n.c(&mut W, class).u(&mut W, transport).t(destination);
    crate::units::cls_host::ee_units_tr_unload_tiles(class, transport, destination, out_unload, out_first, out_tile);
    n.t(*out_unload).t(*out_first).t(*out_tile);
    done(n);
}

/// `GetHeightAt` (note 11).
pub fn ee_units_ucn_height_at(class: u64, unit: u64, x: f32, y: f32, z: f32) -> f32 {
    let mut n = note(11);
    n.c(&mut W, class).u(&mut W, unit).p([x, y, z]);
    let r = crate::units::cls_host::ee_units_cls_height_at(class, unit, x, y, z);
    n.f(r);
    done(n);
    r
}

/// `GetSurroundingTiles` (note 31): `tiles` a live `std::vector<EETileCoordinate>`.
pub fn ee_units_ucn_surrounding_tiles(class: u64, unit: u64, tiles: u64, corners: i32, append: bool) {
    let mut n = note(31);
    n.c(&mut W, class).u(&mut W, unit).i(i64::from(corners)).i(i64::from(append)).ts(&mut W, tiles);
    uck(k::EE_UNITS_UCK_DO_SURROUNDING_TILES, class, unit, tiles, i64::from(corners), i64::from(append), 0.0);
    n.ts(&mut W, tiles);
    done(n);
}

/// `HasArrived` (note 7).
pub fn ee_units_ucn_has_arrived(class: u64, unit: u64, value: f32) -> bool {
    let mut n = note(7);
    n.c(&mut W, class).u(&mut W, unit).f(value);
    let r = uck(k::EE_UNITS_UCK_DO_HAS_ARRIVED, class, unit, 0, 0, 0, value) != 0;
    n.i(i64::from(r));
    done(n);
    r
}

/// `HasRoom` (note 10).
pub fn ee_units_ucn_has_room(class: u64, unit: u64, cargo: u64) -> bool {
    let mut n = note(10);
    n.c(&mut W, class).u(&mut W, unit).u(&mut W, cargo);
    let r = uck(k::EE_UNITS_UCK_DO_HAS_ROOM, class, unit, cargo, 0, 0, 0.0) != 0;
    n.i(i64::from(r));
    done(n);
    r
}

/// `SelectUnitToRelease` (note 30).
pub fn ee_units_ucn_select_to_release(class: u64, unit: u64) -> bool {
    let mut n = note(30);
    n.c(&mut W, class).u(&mut W, unit);
    let r = uck(k::EE_UNITS_UCK_DO_SELECT_TO_RELEASE, class, unit, 0, 0, 0, 0.0) != 0;
    n.i(i64::from(r));
    done(n);
    r
}

// ---- EEUnitClassAir.cpp: the landable's flight

/// `LandableReturnToAirport` (note 19).
pub fn ee_units_ucn_return_to_airport(class: u64, unit: u64) -> bool {
    let mut n = note(19);
    n.c(&mut W, class).s(&mut W, unit);
    let r = crate::units::cls_carrier_host::ee_units_cr_return_to_airport(class, unit) != 0;
    n.i(i64::from(r));
    n.s(&mut W, unit);
    done(n);
    r
}

/// `RouteDockWaypoint` (note 20).
pub fn ee_units_ucn_route_dock_waypoint(class: u64, unit: u64) {
    let mut n = note(20);
    n.c(&mut W, class).s(&mut W, unit).home(&mut W, unit);
    crate::units::cls_carrier_host::ee_units_cr_route_dock_waypoint(unit);
    n.s(&mut W, unit);
    done(n);
}

/// `IsBombOnTarget` (note 17).
pub fn ee_units_ucn_bomb_on_target(class: u64, unit: u64) -> bool {
    let mut n = note(17);
    n.c(&mut W, class).s(&mut W, unit);
    let r =
        crate::units::uca_air::game::call(crate::units::uca_air::EE_UNITS_UCA_DO_BOMB_ON_TARGET, [class, unit], 0) != 0;
    n.i(i64::from(r));
    done(n);
    r
}

/// `ApproachCarrier` (note 13).
pub fn ee_units_ucn_approach_carrier(class: u64, unit: u64, steep: bool) {
    let mut n = note(13);
    n.c(&mut W, class).s(&mut W, unit).home(&mut W, unit).i(i64::from(steep));
    crate::units::cls_carrier_host::ee_units_cr_approach_carrier(class, unit, u8::from(steep));
    n.s(&mut W, unit);
    done(n);
}

/// `TakeOffFromCarrier` (note 14): the unit's state and its model's scale after.
pub fn ee_units_ucn_take_off_from_carrier(class: u64, unit: u64) {
    let mut n = note(14);
    n.c(&mut W, class).s(&mut W, unit).home(&mut W, unit);
    crate::units::cls_carrier_host::ee_units_cr_take_off_from_carrier(class, unit);
    // SAFETY: the live complex unit
    let scale = read(|t| unit_view(t, unit).map_or(0.0, |u| u.model_scale()));
    n.s(&mut W, unit).f(scale);
    done(n);
}

/// `GetNextFlightState` (note 12).
pub fn ee_units_ucn_next_flight_state(class: u64, unit: u64) -> u32 {
    let mut n = note(12);
    n.c(&mut W, class).s(&mut W, unit);
    let r = crate::units::cls_host::ee_units_cls_next_flight_state(unit);
    n.i(i64::from(r));
    done(n);
    r
}

/// `ApproachRunway` (note 15).
pub fn ee_units_ucn_approach_runway(class: u64, unit: u64, dx: i32, dy: i32) {
    let mut n = note(15);
    n.c(&mut W, class).s(&mut W, unit).home(&mut W, unit).i(i64::from(dx)).i(i64::from(dy));
    crate::units::cls_host::ee_units_cls_approach_runway(class, unit, dx, dy);
    n.s(&mut W, unit);
    done(n);
}

/// `TakeOffFromRunway` (note 16).
pub fn ee_units_ucn_take_off_from_runway(class: u64, unit: u64, dx: i32, dy: i32) {
    let mut n = note(16);
    n.c(&mut W, class).s(&mut W, unit).i(i64::from(dx)).i(i64::from(dy));
    crate::units::cls_host::ee_units_cls_take_off_from_runway(class, unit, dx, dy);
    n.s(&mut W, unit);
    done(n);
}

/// `IsAwayFromGoal` (note 18).
pub fn ee_units_ucn_away_from_goal(class: u64, unit: u64) -> bool {
    let mut n = note(18);
    n.c(&mut W, class).s(&mut W, unit).home(&mut W, unit);
    let r = crate::units::cls_carrier_host::ee_units_cr_is_away_from_goal(unit) != 0;
    n.i(i64::from(r));
    done(n);
    r
}

// ---- EEUnitClassPeople.cpp: the citizens' searches

/// `FindResourceOfKind` (note 41): `units` a live `std::vector<EEUnit*>` (the units already taken).
#[allow(clippy::too_many_arguments)]
pub fn ee_units_ucn_resource_of_kind(
    class: u64,
    category: u32,
    unit: u64,
    center: u64,
    wanted: u64,
    range: i32,
    kind: u32,
    units: u64,
    farms: bool,
) -> u64 {
    let mut n = note(41);
    n.c(&mut W, class).u(&mut W, unit).u(&mut W, center).u(&mut W, wanted).i(i64::from(range)).i(i64::from(kind));
    n.us(&mut W, units).i(i64::from(farms));
    let taken = W.units(units);
    let r = crate::units::citizen_host::ee_units_cz_find_resource_of_kind(
        category,
        unit,
        center,
        wanted,
        range,
        kind,
        &taken,
        u8::from(farms),
    );
    n.u(&mut W, r);
    done(n);
    r
}

/// `FindStorage` (note 43).
pub fn ee_units_ucn_find_storage(class: u64, unit: u64, any_storage: bool) -> u64 {
    let mut n = note(43);
    n.c(&mut W, class).u(&mut W, unit).i(i64::from(any_storage)).resource(&mut W, unit);
    let r = crate::units::citizen_host::ee_units_cz_find_storage(unit, u8::from(any_storage));
    n.u(&mut W, r).resource(&mut W, unit);
    done(n);
    r
}

/// `HasGatherPoint` (note 45).
pub fn ee_units_ucn_has_gather_point(class: u64, unit: u64, resource: u64) -> bool {
    let mut n = note(45);
    n.c(&mut W, class).u(&mut W, unit).u(&mut W, resource);
    let r = crate::units::citizen_host::ee_units_cz_has_gather_point(unit, resource) != 0;
    n.i(i64::from(r));
    done(n);
    r
}

// ---- EEUnitClassTransports.cpp

/// `CanLoad` (note 8).
pub fn ee_units_ucn_can_load(class: u64, transport: u64, unit: u64) -> bool {
    let mut n = note(8);
    n.c(&mut W, class).u(&mut W, transport).u(&mut W, unit);
    let r = crate::units::cls_host::ee_units_tr_can_load(class, transport, unit);
    n.i(i64::from(r));
    done(n);
    r
}

/// `CanUnloadNear` (note 9).
pub fn ee_units_ucn_can_unload_near(
    class: u64,
    transport: u64,
    cargo: u64,
    unload: [i32; 2],
    first: [i32; 2],
    destination: [i32; 2],
) -> bool {
    let mut n = note(9);
    n.c(&mut W, class).u(&mut W, transport).u(&mut W, cargo).t(unload).t(first).t(destination);
    let r = crate::units::cls_host::ee_units_tr_can_unload_near(class, transport, cargo, unload, first, destination);
    n.i(i64::from(r));
    n.s(&mut W, cargo);
    done(n);
    r
}

// ---- EEUnitClassBuildings.cpp: the docks', gates' and walls' helpers

/// `EEGetDockFacing` (note 23), `GetNavyYardFacing` (22), `EEGetFacingQuarter` (21): `which` 0, 1, 2.
pub fn ee_units_ucn_facing(which: i32, x: i32, y: i32) -> i32 {
    let mut n = note([23, 22, 21][which.clamp(0, 2) as usize]);
    n.i(i64::from(x)).i(i64::from(y));
    let r = match which {
        0 => crate::units::cls_host::ee_units_cls_dock_facing(x as u32, y as u32),
        1 => crate::units::cls_host::ee_units_cls_navy_yard_facing(x as u32, y as u32),
        _ => crate::units::cls_host::ee_units_cls_facing_quarter(x, y),
    };
    n.i(i64::from(r));
    done(n);
    r
}

fn gate(what: i32, class: u64, a: u64, b: i64, c: i64) -> i64 {
    crate::units::ucb_gate::game::call(what, [class, 0, a], [b, c], 0.0)
}

/// `FindNearestTargetBuilding` (note 35).
pub fn ee_units_ucn_nearest_target_building(class: u64, unit: u64) -> u64 {
    let mut n = note(35);
    n.c(&mut W, class).u(&mut W, unit);
    let r = gate(crate::units::ucb_gate::EE_UNITS_UCB_DO_NEAREST_TARGET_BUILDING, class, unit, 0, 0) as u64;
    n.u(&mut W, r);
    done(n);
    r
}

/// `EEDoesWallGateFit` (note 25): `units` a gate body's unit list (uc_scratch_view.rs: the units in the way, out).
pub fn ee_units_ucn_wall_gate_fit(x: i32, y: i32, direction: i32, unit_type: u32, units: u64) -> bool {
    let mut n = note(25);
    n.t([x, y]).i(i64::from(direction)).i(i64::from(unit_type));
    let r = gate(
        crate::units::ucb_gate::EE_UNITS_UCB_DO_WALL_GATE_FIT,
        0,
        units,
        i64::from(x as u32) | (i64::from(y as u32) << 32),
        i64::from(direction as u32) | (i64::from(unit_type) << 32),
    ) != 0;
    n.i(i64::from(r));
    let list = crate::units::uc_scratch_view::with_unit_list(units, |list| list.clone());
    n.i(list.len() as i64);
    for u in list {
        n.u(&mut W, u);
    }
    done(n);
    r
}

/// `EEGetWallGateTiles` (note 33) appended to a Rust-owned list (the ghost preview's: units round 16, was
/// EEGhostUnit.cpp's `sGhostPoints`).
pub(crate) fn wall_gate_tiles_into(x: i32, y: i32, direction: i32, tiles: &mut Vec<[i32; 2]>) {
    fn list(n: &mut Note, tiles: &[[i32; 2]]) {
        n.i(tiles.len() as i64);
        for t in tiles {
            n.t(*t);
        }
    }
    let mut n = note(33);
    n.t([x, y]).i(i64::from(direction));
    list(&mut n, tiles);
    tiles.extend(crate::units::cls_building::wall_gate_tiles([x, y], direction));
    list(&mut n, tiles);
    done(n);
}

/// `AreEnemiesNear` (note 27) and `IsPasserNear` (note 28).
pub fn ee_units_ucn_gate_near(class: u64, unit: u64, passers: bool) -> bool {
    let mut n = note(if passers { 28 } else { 27 });
    n.c(&mut W, class).u(&mut W, unit);
    let r = crate::units::cls_host::ee_units_cls_gate_near(unit, passers);
    n.i(i64::from(r));
    done(n);
    r
}

/// `EEAreTilesLevel` (note 26) over a tile list.
pub(crate) fn tiles_level(tiles: &[[i32; 2]]) -> bool {
    let mut n = note(26);
    n.i(tiles.len() as i64);
    for t in tiles {
        n.t(*t);
    }
    let r = crate::units::cls_host::tiles_level(tiles);
    n.i(i64::from(r));
    done(n);
    r
}

// ---- EEUnitClass.cpp: the facing test's host-read record

/// `FacesTarget` within its host-read scope (slot 0); its CBQR record (`EECombatCaptureHostRead`) when outermost.
pub fn ee_units_ucn_faces_target(class: u64, unit: u64, target: u64, tolerance: bool) -> bool {
    let outer = crate::combat::cg_query::ee_combat_host_read_enter(0);
    let faces = crate::units::uc_rest::game::call(
        crate::units::uc_rest::EE_UNITS_UC_DO_R_FACES_TARGET,
        (class, unit),
        (target, i64::from(tolerance), 0),
    ) != 0;
    if outer {
        crate::combat::cg_query::ee_combat_capture_read_of(
            0,
            crate::combat::cg_query::EE_COMBAT_HR_FACES_TARGET,
            unit,
            target,
            i32::from(faces),
            0,
            0,
            u32::from(tolerance),
        );
    }
    crate::combat::cg_query::ee_combat_host_read_leave(0);
    faces
}

/// `FacesPoint` within its host-read scope (slot 0); its CBQR record (the point's x and y bits, the tolerance) when
/// outermost (units round 11; was EEUnitClass.cpp's).
pub fn ee_units_ucn_faces_point(class: u64, unit: u64, x: f32, y: f32, tolerance: bool) -> bool {
    use crate::combat::cg_query as q;
    let outer = q::ee_combat_host_read_enter(0);
    // SAFETY: the member's live class and unit
    let faces = { q::ee_units_cgq_faces_point(class, unit, x, y, tolerance) };
    if outer {
        let (e0, e1) = (x.to_bits(), y.to_bits());
        q::ee_combat_capture_read_of(
            0,
            q::EE_COMBAT_HR_FACES_POINT,
            unit,
            0,
            i32::from(faces),
            e0,
            e1,
            u32::from(tolerance),
        );
    }
    q::ee_combat_host_read_leave(0);
    faces
}

/// `FindImpactUnit` within its host-read scope (slot 0); its CBQR record (the attack goal's target, the unit found's
/// id, the owner's firing-high flag or all ones without an owner) when outermost (units round 11).
pub fn ee_units_ucn_impact_unit(unit: u64) -> u64 {
    use crate::combat::cg_query as q;
    let outer = q::ee_combat_host_read_enter(0);
    let found = q::cgq_impact_unit(unit);
    if outer {
        let (goal, firing) = read(|t| {
            unit_view(t, unit).map_or((0, u32::MAX), |u| {
                let attack = u.goal().is_some_and(|g| g.0 == crate::combat::goal_dispatch::GOAL_ATTACK_UNIT);
                let firing =
                    unit_view(t, u.owner_handle()).map_or(u32::MAX, |o| u32::from(o.complex_fields().mIsFiringHigh));
                (if attack { u.goal_handle() } else { 0 }, firing)
            })
        });
        let target = if goal != 0 { crate::combat::goal_attack::ee_combat_attack_of(goal).target } else { 0 };
        let id = if found != 0 { W.unit_id(found) } else { 0 };
        q::ee_combat_capture_read_of(
            0,
            q::EE_COMBAT_HR_IMPACT_UNIT,
            unit,
            target,
            i32::from(found != 0),
            id,
            firing,
            0,
        );
    }
    q::ee_combat_host_read_leave(0);
    found
}

// ---- EEUnitClassBuildings.cpp: the gate pieces (units round 11; the C++ EEUCNote's last two users)

fn rest(what: i32, class: u64, a: u64) -> u64 {
    crate::units::uc_rest::game::call(what, (class, 0), (a, 0, 0)) as u64
}

/// `EETurnGatePart(transformation, direction, index)` (note 24): the piece's animation; a turning piece faces its
/// yaw (`SetOrientationYPR(yaw, 0, 0)`).
pub fn turn_gate_part(t: &mut ee_base::math::types::GeTransformation, direction: i32, index: i32) -> i32 {
    let mut n = note(24);
    n.i(i64::from(direction)).i(i64::from(index));
    let (action, turn) = crate::units::cls_building::gate_part_turn(direction, index);
    if let Some(yaw) = turn {
        t.set_orientation(ee_base::math::transform::RotationOrder::Ypr, yaw, 0.0, 0.0);
    }
    n.i(i64::from(action)).f(t.yaw());
    done(n);
    action
}

/// `EEUnitClass::GetPart(gate, index)` (note 29): piece 0..4 of a gate along its linked chain (2 the gate itself, 4
/// the last linked, 0 the one before it, 3 and 1 the fourth and second parts; 0 for another index).
pub fn ee_units_ucn_gate_part(class: u64, gate: u64, index: i32) -> u64 {
    use crate::units::uc_rest as r;
    let mut n = note(29);
    n.c(&mut W, class).u(&mut W, gate).i(i64::from(index));
    let part = match index {
        4 => rest(r::EE_UNITS_UC_DO_R_LAST_LINKED, class, gate),
        3 => rest(r::EE_UNITS_UC_DO_R_FOURTH_PART, class, gate),
        2 => gate,
        1 => rest(r::EE_UNITS_UC_DO_R_SECOND_PART, class, gate),
        // GetLastLinkedCarrier: the last linked part's previous part
        0 => {
            let last = rest(r::EE_UNITS_UC_DO_R_LAST_LINKED, class, gate);
            read(|t| unit_view(t, last).map_or(0, |u| u.previous_part_handle()))
        }
        _ => 0,
    };
    n.u(&mut W, part);
    done(n);
    part
}

// ---- EEUnitClass.cpp: the shot and the attacked reaction with their CBXA records (units round 11)

/// `FireShot(unit)`: the world plan's shot (ee_combat world.rs fire_shot over the world host), then its CBXA record
/// with the shot's target.
pub fn ee_units_ucn_fire_shot(class: u64, unit: u64) {
    use crate::combat::cg_query as q;
    q::cgq_world(crate::combat::world::EE_COMBAT_WORLD_FIRE_SHOT, unit, 0, class, None, None);
    let target = q::cgq_shot_target(unit);
    crate::combat::capture_units::ee_combat_capture_x_action(q::EE_COMBAT_XA_FIRE_SHOT, unit, target, 0);
}

/// `Attacked(unit)`: the world plan's reaction (world.rs attacked), then its CBXA record with the last attacker's id
/// from before it (0: none).
pub fn ee_units_ucn_attacked(class: u64, unit: u64) {
    use crate::combat::cg_query as q;
    let attacker = read(|t| unit_view(t, unit).map_or(0, |u| u.last_attacker_handle()));
    let before = if attacker != 0 { W.unit_id(attacker) } else { 0 };
    q::cgq_world(crate::combat::world::EE_COMBAT_WORLD_ATTACKED, unit, 0, class, None, None);
    crate::combat::capture_units::ee_combat_capture_x_action(q::EE_COMBAT_XA_ATTACKED, unit, 0, before);
}
