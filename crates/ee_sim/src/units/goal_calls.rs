//! The goal objects' C++ accessors' bodies (ee/EEUnitGoal.h, EEUGRust.cpp): a new goal of a
//! kind made by its body's operation with integer arguments, one operation with integer arguments, one field of a
//! body's answer block, the location, attack and heal records by value and their one-field setters, the cast
//! calamity's and the unload goal's out-parameter reads, the path attempts' store. Each C++ accessor is one call.

// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::goal_obj::{ee_units_goal_new, EeUnitsGoalBase};
use crate::units::location::EeUnitsLocationGoal;
use crate::units::rust_goal::{EeUnitsGoalIo, EE_UNITS_GOAL_NEW_LOCATION};
use ee_base::math::types::Ge3DPoint;

/// The pointers of a `std::vector<T*>` (its first two words are its begin and end: the world layout's check).
///
/// # Safety
/// `vector` points to a live `std::vector` of pointers.
pub unsafe fn vector_pointers(vector: *const core::ffi::c_void) -> Vec<u64> {
    let w = vector as *const usize;
    // SAFETY: the caller's contract
    unsafe {
        let (begin, end) = (*w, *w.add(1));
        let n = (end - begin) / std::mem::size_of::<usize>();
        (0..n).map(|i| *(begin as *const usize).add(i) as u64).collect()
    }
}

/// An answer block with `i[0..3]` set.
fn io3(i0: i64, i1: i64, i2: i64) -> EeUnitsGoalIo {
    let mut io = EeUnitsGoalIo::default();
    io.i[0] = i0;
    io.i[1] = i1;
    io.i[2] = i2;
    io
}

/// `EEUnitGoal::New(kind, arg, operation, a, b, ioArgs)`: `Make(kind, arg)`, then the operation.
pub fn ee_units_goal_new_io(
    kind: u8,
    arg: bool,
    op: i32,
    a: u64,
    b: u64,
    io: Option<&mut EeUnitsGoalIo>,
) -> *mut EeUnitsGoalBase {
    let goal = ee_units_goal_new(kind, arg);
    let mut local = EeUnitsGoalIo::default();
    crate::units::goal_obj::invoke_io(goal as usize as u64, op, (a, b), io.unwrap_or(&mut local));
    goal
}

/// [`ee_units_goal_new_io`] with an answer block of `i[0..3]` (the New functions' `{{x, y, z}}` blocks).
///
/// # Safety
/// As [`ee_units_goal_new_io`].
#[allow(clippy::too_many_arguments)]
pub fn ee_units_goal_new_call(
    kind: u8,
    arg: bool,
    op: i32,
    a: u64,
    b: u64,
    i0: i64,
    i1: i64,
    i2: i64,
) -> *mut EeUnitsGoalBase {
    let mut io = io3(i0, i1, i2);
    let goal = ee_units_goal_new(kind, arg);
    crate::units::goal_obj::invoke_io(goal as usize as u64, op, (a, b), &mut io);
    goal
}

/// A new goal of a kind made by its operation over a point (`f[0..3]`; the attack-ground goal's
/// `EE_COMBAT_GOAL_NEW_GROUND`).
pub fn ee_units_goal_new_point(kind: u8, arg: bool, op: i32, x: f32, y: f32, z: f32) -> *mut EeUnitsGoalBase {
    let mut io = EeUnitsGoalIo::default();
    io.f[..3].copy_from_slice(&[x, y, z]);
    let goal = ee_units_goal_new(kind, arg);
    crate::units::goal_obj::invoke_io(goal as usize as u64, op, (0, 0), &mut io);
    goal
}

/// `EEUGRust::NewLoad(kind, container, units, arg)` (units round 22: was EEUnitAI.cpp's): the units sorted by id
/// as MSVC's `std::sort` did (ties in its order) and the duplicates dropped, in the caller's vector; the goal made,
/// its `EE_UNITS_GOAL_NEW_LOAD` with the container and the units' handles.
///
/// # Safety
/// `units` a live `std::vector<EEComplexUnit*>`; the handles live.
#[cfg(not(test))]
pub unsafe fn ee_units_goal_new_load(
    kind: u8,
    arg: bool,
    container: u64,
    units: *mut core::ffi::c_void,
) -> *mut EeUnitsGoalBase {
    // SAFETY: the caller's contract: `units` is a live `std::vector<EEComplexUnit*>` of live handles
    unsafe {
        let mut handles = vector_pointers(units);
        sort_load_units(&mut handles);
        crate::units::uu_host::set_units_handle(units as usize as u64, &handles);
        new_load(kind, arg, container, &handles)
    }
}

/// `NewLoad`'s order of the units: `std::sort` by `mUnitID`, then `std::unique`.
pub fn sort_load_units(handles: &mut Vec<u64>) {
    let id = |u: &u64| crate::units::rec::with_unit(*u, |unit| unit.rts.mUnitID).unwrap_or(0);
    crate::units::msvc_sort::sort_by(handles, |a, b| id(a) < id(b));
    handles.dedup();
}

/// A new load goal of the sorted `handles`.
///
/// # Safety
/// The handles are live.
pub fn new_load(kind: u8, arg: bool, container: u64, handles: &[u64]) -> *mut EeUnitsGoalBase {
    let goal = ee_units_goal_new(kind, arg);
    crate::units::goal_obj::invoke_list(
        goal as usize as u64,
        crate::units::rust_goal::EE_UNITS_GOAL_NEW_LOAD,
        (container, 0),
        handles,
    );
    goal
}

/// `goal->Call(operation, a, b, {{i0, i1, i2}})`.
pub fn ee_units_goal_call3(op: i32, goal: u64, targets: (u64, u64), vals: [i64; 3]) -> i64 {
    let mut io = io3(vals[0], vals[1], vals[2]);
    crate::units::goal_obj::invoke_io(goal, op, targets, &mut io)
}

/// `EEUnitGoal::Field(operation, index)`: the operation over an empty block, then its `i[index]`.
///
/// # Safety
/// `goal` a live goal.
pub fn ee_units_goal_field(op: i32, goal: *const EeUnitsGoalBase, index: i32) -> i64 {
    let mut io = EeUnitsGoalIo::default();
    crate::units::goal_obj::invoke_io(goal as usize as u64, op, (0, 0), &mut io);
    io.i[index as usize]
}

/// `SetPathAttempts(value)`: the base's `mPathAttempts`, then the kind's operation.
pub fn ee_units_goal_set_path_attempts(op: i32, goal: *mut EeUnitsGoalBase, value: i32) {
    crate::units::goal_obj::goal_set_path_attempts(goal as usize as u64, value);
    crate::units::goal_obj::invoke(goal as usize as u64, op, (value as i64 as u64, 0));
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
pub fn ee_units_goal_unload_transport(
    op: i32,
    goal: *const EeUnitsGoalBase,
    out_x: Option<&mut i32>,
    out_y: Option<&mut i32>,
) -> u64 {
    let mut io = EeUnitsGoalIo::default();
    let transport = crate::units::goal_obj::invoke_io(goal as usize as u64, op, (0, 0), &mut io) as u64;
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
) -> *mut EeUnitsGoalBase {
    let mut io = EeUnitsGoalIo::default();
    io.i[..4].copy_from_slice(&[
        i64::from(forced_move),
        i64::from(should_face),
        i64::from(auto_waypoint),
        i64::from(group_path_state),
    ]);
    io.f[..4].copy_from_slice(&[x, y, z, yaw]);
    let goal = ee_units_goal_new(crate::units::location::GOAL_LOCATION, arg);
    crate::units::goal_obj::invoke_io(goal as usize as u64, EE_UNITS_GOAL_NEW_LOCATION, (0, 0), &mut io);
    goal
}

/// A point operation (`GetDestination`, `GetGoalLocation` seed the block with `point`, `GetCalamityTargetLocation`
/// with zeros): the operation, then the point from `f[0..3]`.
pub fn ee_units_goal_point(op: i32, goal: *const EeUnitsGoalBase, a: u64, point: &mut [f32; 3], seed: bool) {
    let mut io = EeUnitsGoalIo::default();
    if seed {
        io.f[..3].copy_from_slice(point);
    }
    crate::units::goal_obj::invoke_io(goal as usize as u64, op, (a, 0), &mut io);
    point.copy_from_slice(&io.f[..3]);
}

/// `GetExploreTileCenter(outLocation)`: the explored tile's centre into x and y (z kept).
pub fn ee_units_goal_explore_center(op: i32, goal: *const EeUnitsGoalBase, point: &mut [f32; 3]) {
    let mut io = EeUnitsGoalIo::default();
    crate::units::goal_obj::invoke_io(goal as usize as u64, op, (0, 0), &mut io);
    point[0] = io.i[0] as i32 as f32 + 0.5;
    point[1] = io.i[1] as i32 as f32 + 0.5;
}

/// The kind of a goal (0 for none).
fn kind_of(goal: *const EeUnitsGoalBase) -> u8 {
    if goal.is_null() {
        0
    } else {
        crate::units::goal_obj::goal_kind_at(goal as usize)
    }
}

/// `EELocationGoalPoint(goal)`: a location goal's point, a heal goal's location, else 0, 0, 0.
pub fn ee_units_goal_location_point_any(goal: *const EeUnitsGoalBase) -> Ge3DPoint {
    let h = goal as usize as u64;
    match kind_of(goal) {
        crate::units::location::GOAL_LOCATION => ee_units_location_goal_point(h),
        crate::combat::goal_heal::GOAL_HEAL_UNIT => crate::combat::goal_heal::ee_combat_heal_location(h),
        _ => Ge3DPoint::default(),
    }
}

/// `EESetLocationGoalPoint(goal, point)`: a location goal's point, a heal goal's location (another goal untouched).
pub fn ee_units_goal_set_location_point_any(goal: *const EeUnitsGoalBase, x: f32, y: f32, z: f32) {
    let h = goal as usize as u64;
    match kind_of(goal) {
        crate::units::location::GOAL_LOCATION => ee_units_location_goal_set_point(h, x, y, z),
        crate::combat::goal_heal::GOAL_HEAL_UNIT => {
            crate::combat::goal_heal::ee_combat_heal_set_location(h, x.to_bits(), y.to_bits(), z.to_bits())
        }
        _ => {}
    }
}

/// `EELocationGoalYaw(goal)`: a location goal's yaw, else 0 (the heal goal's was made 0 and never changed).
pub fn ee_units_goal_location_yaw_any(goal: *const EeUnitsGoalBase) -> f32 {
    if kind_of(goal) == crate::units::location::GOAL_LOCATION {
        return crate::units::location::get(goal as usize as u64).yaw;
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
pub fn ee_units_goal_create(kind: u8) -> *mut EeUnitsGoalBase {
    let goal = match empty_goal(kind) {
        None => return std::ptr::null_mut(),
        Some(EmptyGoal::Io(op)) => {
            let goal = ee_units_goal_new(kind, false);
            crate::units::goal_obj::invoke(goal as usize as u64, op, (0, 0));
            goal
        }
        Some(EmptyGoal::Call(op, i0)) => {
            let goal = ee_units_goal_new(kind, false);
            let mut io = io3(i0, 0, 0);
            crate::units::goal_obj::invoke_io(goal as usize as u64, op, (0, 0), &mut io);
            goal
        }
        Some(EmptyGoal::Point(op)) => ee_units_goal_new_point(kind, false, op, 0.0, 0.0, 0.0),
        Some(EmptyGoal::Location) => ee_units_goal_new_location(false, 0.0, 0.0, 0.0, false, false, 0.0, false, 0),
    };
    let prev = crate::units::goal_obj::ee_units_goal_counter_back();
    crate::units::goal_obj::goal_set_id(goal as usize as u64, prev as u32);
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

/// `EEUnitGoal::IsActive(out)`.
pub fn ee_units_goal_is_active(goal: *const EeUnitsGoalBase, out: &mut u32) -> bool {
    let Some(base) = crate::units::goal_obj::goal_base(goal as usize as u64) else {
        return false;
    };
    is_active(&base, out)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(ee_units_goal_create(5).is_null());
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
        let h = crate::units::goal_obj::goal_new(crate::units::location::GOAL_LOCATION, false);
        let g = h as usize as *const EeUnitsGoalBase;
        crate::units::location::put(h, EeUnitsLocationGoal { yaw: 0.25, ..Default::default() });
        ee_units_goal_set_location_point_any(g, 1.0, 2.0, 3.0);
        assert_eq!(ee_units_goal_location_point_any(g), Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
        assert_eq!(ee_units_goal_location_yaw_any(g), 0.25);
        assert_eq!(ee_units_goal_location_point_any(core::ptr::null()), Ge3DPoint::default());
        assert_eq!(ee_units_goal_location_yaw_any(core::ptr::null()), 0.0);
        let other_h = crate::units::goal_obj::goal_new(9, false);
        let other = other_h as usize as *const EeUnitsGoalBase;
        ee_units_goal_set_location_point_any(other, 7.0, 7.0, 7.0);
        assert_eq!(ee_units_goal_location_point_any(other), Ge3DPoint::default());
        crate::units::goal_obj::dealloc(h);
        crate::units::goal_obj::dealloc(other_h);
    }

    #[test]
    fn the_blocks_carry_three_integers() {
        let io = io3(4, -5, 6);
        assert_eq!(&io.i[..4], &[4, -5, 6, 0]);
        assert_eq!(io.f, [0.0; 8]);
    }
}
