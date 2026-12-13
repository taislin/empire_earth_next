//! Operations on generational goal keys. Zero represents an absent goal.
use crate::units::goal_obj::construct_goal;
use crate::units::location::EeUnitsLocationGoal;
use crate::units::rust_goal::{EeUnitsGoalIo, EE_UNITS_GOAL_NEW_LOCATION};
use ee_base::math::types::Ge3DPoint;

/// An answer block with `i[0..3]` set.
fn io3(values: [i64; 3]) -> EeUnitsGoalIo {
    let mut io = EeUnitsGoalIo::default();
    io.i[..3].copy_from_slice(&values);
    io
}

/// `EEUnitGoal::New(kind, arg, operation, a, b, ioArgs)`: `Make(kind, arg)`, then the operation.
pub fn ee_units_goal_new_io(kind: u8, arg: bool, op: i32, a: u64, b: u64, io: Option<&mut EeUnitsGoalIo>) -> u64 {
    let mut local = EeUnitsGoalIo::default();
    let io = io.unwrap_or(&mut local);
    io.list.clear();
    construct_goal((kind, arg), op, (a, b), io)
}

/// [`ee_units_goal_new_io`] with an answer block of `i[0..3]` (the New functions' `{{x, y, z}}` blocks).
#[allow(clippy::too_many_arguments)]
pub fn ee_units_goal_new_call(kind: u8, arg: bool, op: i32, a: u64, b: u64, i0: i64, i1: i64, i2: i64) -> u64 {
    let mut io = io3([i0, i1, i2]);
    construct_goal((kind, arg), op, (a, b), &mut io)
}

/// A new goal of a kind made by its operation over a point (`f[0..3]`; the attack-ground goal's
/// `EE_COMBAT_GOAL_NEW_GROUND`).
pub fn ee_units_goal_new_point(kind: u8, arg: bool, op: i32, x: f32, y: f32, z: f32) -> u64 {
    let mut io = EeUnitsGoalIo::default();
    io.f[..3].copy_from_slice(&[x, y, z]);
    construct_goal((kind, arg), op, (0, 0), &mut io)
}

/// `NewLoad`'s order of the units: `std::sort` by `mUnitID`, then `std::unique`.
pub fn sort_load_units(handles: &mut Vec<u64>) {
    if handles.len() > 1 {
        crate::units::rec::with_units(|units| sort_load_units_in(units, handles));
    }
}

fn sort_load_units_in(units: &crate::world::unit::Units, handles: &mut Vec<u64>) {
    let id = |u: &u64| units.get_by_handle(*u).map_or(0, |unit| unit.rts.mUnitID);
    crate::units::msvc_sort::sort_by(handles, |a, b| id(a) < id(b));
    handles.dedup();
}

/// A new load goal of the sorted `handles`.
pub fn new_load(kind: u8, arg: bool, container: u64, handles: &[u64]) -> u64 {
    let mut io = EeUnitsGoalIo { list: handles.to_vec(), ..Default::default() };
    construct_goal((kind, arg), crate::units::rust_goal::EE_UNITS_GOAL_NEW_LOAD, (container, 0), &mut io)
}

/// `goal->Call(operation, a, b, {{i0, i1, i2}})`.
pub fn ee_units_goal_call3(op: i32, goal: u64, targets: (u64, u64), vals: [i64; 3]) -> i64 {
    let mut io = io3(vals);
    crate::units::goal_obj::invoke_io(goal, op, targets, &mut io)
}

/// `SetPathAttempts(value)`: the base's `mPathAttempts`, then the kind's operation.
pub fn ee_units_goal_set_path_attempts(goal: u64, value: i32) {
    crate::units::goal_obj::set_path_attempts(goal, value, None, None);
}

/// `GetCalamityType(outTileX, outTileY, outTarget)`: the operation's answer (the target its result, the type and
/// tile in the block), each out pointer written when set.
pub fn ee_units_goal_calamity_type(
    op: i32,
    goal: u64,
    out_x: Option<&mut i32>,
    out_y: Option<&mut i32>,
    out_target: Option<&mut u64>,
) -> i32 {
    let mut io = EeUnitsGoalIo::default();
    let target = crate::units::goal_obj::invoke_io(goal, op, (0, 0), &mut io) as u64;
    if let Some(x) = out_x {
        *x = io.i[1] as i32;
    }
    if let Some(y) = out_y {
        *y = io.i[2] as i32;
    }
    if let Some(t) = out_target {
        *t = target;
    }
    io.i[0] as i32
}

/// `GetUnloadTransport(outX, outY)`: the operation's transport (its result), the tile from the block into the out
/// references that are set.
pub fn ee_units_goal_unload_transport(op: i32, goal: u64, out_x: Option<&mut i32>, out_y: Option<&mut i32>) -> u64 {
    let mut io = EeUnitsGoalIo::default();
    let transport = crate::units::goal_obj::invoke_io(goal, op, (0, 0), &mut io) as u64;
    if let Some(x) = out_x {
        *x = io.i[0] as i32;
    }
    if let Some(y) = out_y {
        *y = io.i[1] as i32;
    }
    transport
}

/// The location goal's record by value (`EEUnitGoal::Location()`).
pub fn ee_units_location_goal_of(goal: u64) -> EeUnitsLocationGoal {
    crate::units::location::get(goal)
}

/// `SetUseGroupMovement(value)` (`which` 0) or `SetGroupPathState(value)` (1).
pub fn ee_units_location_goal_set_group(goal: u64, which: i32, value: u8) {
    let mut r = crate::units::location::get(goal);
    if which == 0 {
        r.group_movement = value != 0;
    } else {
        r.group_path_state = value;
    }
    crate::units::location::put(goal, r);
}

/// `SetLocation(point)`: the record's location.
pub fn ee_units_location_goal_set_point(goal: u64, x: f32, y: f32, z: f32) {
    let r = crate::units::location::get(goal);
    crate::units::location::put(goal, EeUnitsLocationGoal { location: [x, y, z], ..r });
}

/// The location goal's point by value (`EEUGRust::GetLocation`).
pub fn ee_units_location_goal_point(goal: u64) -> Ge3DPoint {
    let l = crate::units::location::get(goal).location;
    Ge3DPoint { x: l[0], y: l[1], z: l[2] }
}

/// `NewLocationGoal(point, arg, forced, face, yaw, auto, state)` (EEUGRust.cpp): a location goal made by its
/// `EE_UNITS_GOAL_NEW_LOCATION` (the flags in `i`, the point and yaw in `f`).
#[allow(clippy::too_many_arguments)]
pub fn ee_units_goal_new_location(
    arg: bool,
    x: f32,
    y: f32,
    z: f32,
    forced_move: bool,
    should_face: bool,
    yaw: f32,
    auto_waypoint: bool,
    group_path_state: u8,
) -> u64 {
    let mut io = EeUnitsGoalIo::default();
    io.i[..4].copy_from_slice(&[
        i64::from(forced_move),
        i64::from(should_face),
        i64::from(auto_waypoint),
        i64::from(group_path_state),
    ]);
    io.f[..4].copy_from_slice(&[x, y, z, yaw]);
    construct_goal((crate::units::location::GOAL_LOCATION, arg), EE_UNITS_GOAL_NEW_LOCATION, (0, 0), &mut io)
}

/// A point operation (`GetDestination`, `GetGoalLocation` seed the block with `point`, `GetCalamityTargetLocation`
/// with zeros): the operation, then the point from `f[0..3]`.
pub fn ee_units_goal_point(op: i32, goal: u64, a: u64, point: &mut [f32; 3], seed: bool) {
    let mut io = EeUnitsGoalIo::default();
    if seed {
        io.f[..3].copy_from_slice(point);
    }
    crate::units::goal_obj::invoke_io(goal, op, (a, 0), &mut io);
    point.copy_from_slice(&io.f[..3]);
}

/// `GetExploreTileCenter(outLocation)`: the explored tile's centre into x and y (z kept).
pub fn ee_units_goal_explore_center(op: i32, goal: u64, point: &mut [f32; 3]) {
    let mut io = EeUnitsGoalIo::default();
    crate::units::goal_obj::invoke_io(goal, op, (0, 0), &mut io);
    point[0] = io.i[0] as i32 as f32 + 0.5;
    point[1] = io.i[1] as i32 as f32 + 0.5;
}

/// The kind of a goal (0 for none).
fn kind_of(goal: u64) -> u8 {
    if goal == 0 {
        0
    } else {
        crate::units::goal_obj::goal_kind_at(goal as usize)
    }
}

/// `EELocationGoalPoint(goal)`: a location goal's point, a heal goal's location, else 0, 0, 0.
pub fn ee_units_goal_location_point_any(goal: u64) -> Ge3DPoint {
    match kind_of(goal) {
        crate::units::location::GOAL_LOCATION => ee_units_location_goal_point(goal),
        crate::combat::goal_heal::GOAL_HEAL_UNIT => crate::combat::goal_heal::ee_combat_heal_location(goal),
        _ => Ge3DPoint::default(),
    }
}

/// `EESetLocationGoalPoint(goal, point)`: a location goal's point, a heal goal's location (another goal untouched).
pub fn ee_units_goal_set_location_point_any(goal: u64, x: f32, y: f32, z: f32) {
    match kind_of(goal) {
        crate::units::location::GOAL_LOCATION => ee_units_location_goal_set_point(goal, x, y, z),
        crate::combat::goal_heal::GOAL_HEAL_UNIT => {
            crate::combat::goal_heal::ee_combat_heal_set_location(goal, x.to_bits(), y.to_bits(), z.to_bits())
        }
        _ => {}
    }
}

/// `EELocationGoalYaw(goal)`: a location goal's yaw, else 0 (the heal goal's was made 0 and never changed).
pub fn ee_units_goal_location_yaw_any(goal: u64) -> f32 {
    if kind_of(goal) == crate::units::location::GOAL_LOCATION {
        return crate::units::location::get(goal).yaw;
    }
    0.0
}

/// How `EEUnitGoal::CreateGoal` makes the load's empty goal of a kind (the New function each case called).
#[derive(Clone, Copy, Debug, PartialEq)]
enum EmptyGoal {
    /// `New(kind, false, op)`
    Io(i32),
    /// `NewCall(kind, false, op, 0, 0, i0)`
    Call(i32, i64),
    /// `NewAttackGround(GE3DPoint(), false)`
    Point(i32),
    /// `NewLocation(false, false, false, false)`
    Location,
}

/// The load's empty goal of `kind` (none for an unknown kind), in CreateGoal's switch order.
fn empty_goal(kind: u8) -> Option<EmptyGoal> {
    use crate::combat::goal_dispatch::{EE_COMBAT_GOAL_NEW_ATTACK, EE_COMBAT_GOAL_NEW_GROUND, EE_COMBAT_GOAL_NEW_HEAL};
    use crate::units::rust_goal::{
        EE_UNITS_GOAL_BUILD_NEW_EMPTY, EE_UNITS_GOAL_CALAMITY_NEW_EMPTY, EE_UNITS_GOAL_GATHER_NEW_EMPTY,
        EE_UNITS_GOAL_LOAD_NEW_EMPTY, EE_UNITS_GOAL_NEW_EXPLORE, EE_UNITS_GOAL_PATROL_NEW_EMPTY,
        EE_UNITS_GOAL_UNLOAD_NEW_EMPTY,
    };
    Some(match kind {
        3 => EmptyGoal::Point(EE_COMBAT_GOAL_NEW_GROUND),
        2 => EmptyGoal::Call(EE_COMBAT_GOAL_NEW_ATTACK, 2),
        4 => EmptyGoal::Io(EE_UNITS_GOAL_BUILD_NEW_EMPTY),
        11 => EmptyGoal::Io(EE_UNITS_GOAL_CALAMITY_NEW_EMPTY),
        10 => EmptyGoal::Io(EE_UNITS_GOAL_NEW_EXPLORE),
        6 => EmptyGoal::Io(EE_UNITS_GOAL_GATHER_NEW_EMPTY),
        7 | 12 => EmptyGoal::Io(EE_UNITS_GOAL_LOAD_NEW_EMPTY),
        1 => EmptyGoal::Location,
        9 => EmptyGoal::Io(EE_UNITS_GOAL_PATROL_NEW_EMPTY),
        8 => EmptyGoal::Io(EE_UNITS_GOAL_UNLOAD_NEW_EMPTY),
        15 => EmptyGoal::Call(EE_COMBAT_GOAL_NEW_HEAL, 2),
        _ => return None,
    })
}

/// `EEUnitGoal::CreateGoal(kind)` (0x23c3e6): the load's empty goal of `kind` given the id it drew back (the loaded
/// record sets its own), or null for an unknown kind.
pub fn ee_units_goal_create(kind: u8) -> u64 {
    let goal = match empty_goal(kind) {
        None => return 0,
        Some(EmptyGoal::Io(op)) => construct_goal((kind, false), op, (0, 0), &mut EeUnitsGoalIo::default()),
        Some(EmptyGoal::Call(op, i0)) => construct_goal((kind, false), op, (0, 0), &mut io3([i0, 0, 0])),
        Some(EmptyGoal::Point(op)) => ee_units_goal_new_point(kind, false, op, 0.0, 0.0, 0.0),
        Some(EmptyGoal::Location) => ee_units_goal_new_location(false, 0.0, 0.0, 0.0, false, false, 0.0, false, 0),
    };
    crate::units::goal_obj::with_goals_mut(|goals| goals.return_load_id(goal));
    goal
}

/// `EEUnitGoal::IsActive(out)` (+0x0c; units round 12, was ee/EEUnitGoal.h's body): the gather goal reports
/// `kActionIdle` (5000) into `out` while not active; the answer is `mIsActive`.
pub fn is_active(goal: &crate::units::goal_obj::GoalBaseSnapshot, out: &mut u32) -> bool {
    if goal.kind == crate::units::gather::GOAL_GATHER && !goal.is_active {
        *out = 5000;
    }
    goal.is_active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_a_goal_preserves_the_next_id_across_wraparound() {
        let mut goals = crate::world::goal::Goals::new();
        goals.set_counter(u32::MAX);
        let loaded = goals.alloc(9, false, 0).to_raw();
        assert_eq!(goals.kind_id(loaded), (9, 0));
        goals.return_load_id(loaded);
        assert_eq!(goals.kind_id(loaded), (9, u32::MAX));
        let next = goals.alloc(1, true, 0).to_raw();
        assert_eq!(goals.kind_id(next), (1, 0));
        goals.remove_raw(loaded);
        assert_eq!(goals.kind_id(loaded), (0, 0));
    }

    #[test]
    fn load_order_uses_only_the_supplied_arena() {
        let mut units = crate::world::unit::Units::new();
        let mut insert = |id| {
            let mut unit = Box::new(crate::world::Unit::new(true));
            unit.rts.mUnitID = id;
            units.insert(unit, false).1
        };
        let late = insert(99);
        let early = insert(3);
        let mut handles = vec![late, early, late, 0, early];
        sort_load_units_in(&units, &mut handles);
        assert_eq!(handles, [0, early, late]);
    }

    #[test]
    fn only_an_inactive_gather_goal_reports_idle() {
        let mut out = 7;
        let mut g =
            crate::units::goal_obj::GoalBaseSnapshot { kind: crate::units::gather::GOAL_GATHER, ..Default::default() };
        assert!(!is_active(&g, &mut out));
        assert_eq!(out, 5000);
        out = 7;
        g.is_active = true;
        assert!(is_active(&g, &mut out));
        g.is_active = false;
        g.kind = 1;
        assert!(!is_active(&g, &mut out));
        assert_eq!(out, 7);
    }

    #[test]
    fn create_goal_makes_each_kind_s_empty_goal_by_its_new_function() {
        use crate::combat::goal_dispatch::{
            EE_COMBAT_GOAL_NEW_ATTACK, EE_COMBAT_GOAL_NEW_GROUND, EE_COMBAT_GOAL_NEW_HEAL,
        };
        use crate::units::rust_goal::{EE_UNITS_GOAL_LOAD_NEW_EMPTY, EE_UNITS_GOAL_NEW_EXPLORE};
        assert_eq!(empty_goal(3), Some(EmptyGoal::Point(EE_COMBAT_GOAL_NEW_GROUND)));
        assert_eq!(empty_goal(2), Some(EmptyGoal::Call(EE_COMBAT_GOAL_NEW_ATTACK, 2)));
        assert_eq!(empty_goal(15), Some(EmptyGoal::Call(EE_COMBAT_GOAL_NEW_HEAL, 2)));
        assert_eq!(empty_goal(10), Some(EmptyGoal::Io(EE_UNITS_GOAL_NEW_EXPLORE)));
        assert_eq!(empty_goal(7), empty_goal(12));
        assert_eq!(empty_goal(12), Some(EmptyGoal::Io(EE_UNITS_GOAL_LOAD_NEW_EMPTY)));
        assert_eq!(empty_goal(1), Some(EmptyGoal::Location));
        for unknown in [0u8, 5, 13, 14, 16, 255] {
            assert_eq!(empty_goal(unknown), None);
        }
        assert_eq!(ee_units_goal_create(5), 0);
    }

    #[test]
    fn the_location_setters_change_one_field() {
        let g = 0x9a10;
        crate::units::location::put(
            g,
            EeUnitsLocationGoal { location: [1.0, 2.0, 3.0], yaw: 0.5, forced_move: true, ..Default::default() },
        );
        ee_units_location_goal_set_group(g, 0, 1);
        ee_units_location_goal_set_group(g, 1, 7);
        ee_units_location_goal_set_point(g, 4.0, 5.0, 6.0);
        let r = ee_units_location_goal_of(g);
        assert_eq!(r.location, [4.0, 5.0, 6.0]);
        assert_eq!((r.yaw, r.forced_move, r.group_movement, r.group_path_state), (0.5, true, true, 7));
        ee_units_location_goal_set_group(g, 0, 0);
        assert!(!ee_units_location_goal_of(g).group_movement);
    }

    #[test]
    fn the_location_point_of_any_goal_reads_its_kind() {
        let g = crate::units::goal_obj::goal_new(crate::units::location::GOAL_LOCATION, false);

        crate::units::location::put(g, EeUnitsLocationGoal { yaw: 0.25, ..Default::default() });
        ee_units_goal_set_location_point_any(g, 1.0, 2.0, 3.0);
        assert_eq!(ee_units_goal_location_point_any(g), Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
        assert_eq!(ee_units_goal_location_yaw_any(g), 0.25);
        assert_eq!(ee_units_goal_location_point_any(0), Ge3DPoint::default());
        assert_eq!(ee_units_goal_location_yaw_any(0), 0.0);
        let other = crate::units::goal_obj::goal_new(9, false);

        ee_units_goal_set_location_point_any(other, 7.0, 7.0, 7.0);
        assert_eq!(ee_units_goal_location_point_any(other), Ge3DPoint::default());
        crate::units::goal_obj::dealloc(g);
        crate::units::goal_obj::dealloc(other);
    }

    #[test]
    fn the_blocks_carry_three_integers() {
        let io = io3([4, -5, 6]);
        assert_eq!(&io.i[..4], &[4, -5, 6, 0]);
        assert_eq!(io.f, [0.0; 8]);
    }
}
