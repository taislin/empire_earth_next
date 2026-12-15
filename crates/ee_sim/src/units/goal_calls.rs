//! Operations on generational goal keys. Zero represents an absent goal.
use crate::units::goal_obj::{construct_goal_for_owner, initialize_for_owner, GoalMutation, GoalSeed};
use crate::units::location::EeUnitsLocationGoal;
use crate::units::rust_goal::EeUnitsGoalIo;
use crate::units::rust_goal::GoalAction;
use ee_base::math::types::Ge3DPoint;

/// An answer block with `i[0..3]` set.
fn io3(values: [i64; 3]) -> EeUnitsGoalIo {
    let mut io = EeUnitsGoalIo::default();
    io.i[..3].copy_from_slice(&values);
    io
}

/// Each constructor fixes the goal kind alongside its initial state. The
/// load-only variants that allocate an empty record stay in `empty_goal`.
pub fn attack(arg: bool, attacker: u64, target: u64, convert: bool) -> u64 {
    attack_for_owner(None, arg, (attacker, target), convert)
}
pub fn attack_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    arg: bool,
    attacker: u64,
    target: u64,
    convert: bool,
) -> u64 {
    attack_for_owner(Some(owner), arg, (attacker, target), convert)
}
fn attack_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    arg: bool,
    targets: (u64, u64),
    convert: bool,
) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::combat::goal_dispatch::GOAL_ATTACK_UNIT, arg),
        GoalAction::NewAttack { convert },
        targets,
        &mut EeUnitsGoalIo::default(),
    )
}
pub fn attack_ground(arg: bool, point: [f32; 3]) -> u64 {
    GoalSeed::Ground(point).allocate(arg).expect("a ground point needs no targets")
}
pub fn attack_ground_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool, point: [f32; 3]) -> u64 {
    GoalSeed::Ground(point).allocate_for(Some(owner), arg).expect("a ground point needs no targets")
}
pub fn calamity(arg: bool, caster: u64, target: u64, tile: [i32; 2], technology: i32) -> u64 {
    calamity_for_owner(None, arg, (caster, target), tile, technology)
}
pub fn calamity_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    arg: bool,
    targets: (u64, u64),
    tile: [i32; 2],
    technology: i32,
) -> u64 {
    calamity_for_owner(Some(owner), arg, targets, tile, technology)
}
fn calamity_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    arg: bool,
    targets: (u64, u64),
    tile: [i32; 2],
    technology: i32,
) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::units::rust_goal::GOAL_CAST_CALAMITY, arg),
        GoalAction::NewCalamity,
        targets,
        &mut io3([tile[0].into(), tile[1].into(), technology.into()]),
    )
}
pub fn unload(arg: bool, transport: u64, tile: [i32; 2]) -> u64 {
    unload_for_owner(None, arg, transport, tile)
}
pub fn unload_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool, transport: u64, tile: [i32; 2]) -> u64 {
    unload_for_owner(Some(owner), arg, transport, tile)
}
fn unload_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    arg: bool,
    transport: u64,
    tile: [i32; 2],
) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::units::rust_goal::GOAL_UNLOAD_TRANSPORT, arg),
        GoalAction::NewUnload,
        (transport, 0),
        &mut io3([tile[0].into(), tile[1].into(), 0]),
    )
}
pub fn gather(arg: bool, resource: u64, storage: u64) -> u64 {
    gather_for_owner(None, arg, (resource, storage))
}
pub fn gather_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool, resource: u64, storage: u64) -> u64 {
    gather_for_owner(Some(owner), arg, (resource, storage))
}
pub(super) fn gather_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    arg: bool,
    targets: (u64, u64),
) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::units::gather::GOAL_GATHER, arg),
        GoalAction::NewGather,
        targets,
        &mut EeUnitsGoalIo::default(),
    )
}
pub fn build(arg: bool, player: u64, building: u64) -> u64 {
    build_for_owner(None, arg, (player, building))
}
pub fn build_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool, player: u64, building: u64) -> u64 {
    build_for_owner(Some(owner), arg, (player, building))
}
fn build_for_owner(owner: Option<&dyn crate::world::game_hooks::GameWorld>, arg: bool, targets: (u64, u64)) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::units::build::GOAL_BUILD_REPAIR, arg),
        GoalAction::NewBuild,
        targets,
        &mut EeUnitsGoalIo::default(),
    )
}
pub fn heal(arg: bool, healee: u64) -> u64 {
    heal_for_owner(None, arg, healee)
}
pub fn heal_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool, healee: u64) -> u64 {
    heal_for_owner(Some(owner), arg, healee)
}
fn heal_for_owner(owner: Option<&dyn crate::world::game_hooks::GameWorld>, arg: bool, healee: u64) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::units::rust_goal::GOAL_HEAL_UNIT, arg),
        GoalAction::NewHeal,
        (healee, 0),
        &mut EeUnitsGoalIo::default(),
    )
}
pub fn patrol(arg: bool, group: u64, target: u64) -> u64 {
    patrol_for_owner(None, arg, (group, target))
}
pub fn patrol_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool, group: u64, target: u64) -> u64 {
    patrol_for_owner(Some(owner), arg, (group, target))
}
fn patrol_for_owner(owner: Option<&dyn crate::world::game_hooks::GameWorld>, arg: bool, targets: (u64, u64)) -> u64 {
    construct_goal_for_owner(
        owner,
        (crate::units::rust_goal::GOAL_PATROL, arg),
        GoalAction::NewPatrol,
        targets,
        &mut EeUnitsGoalIo::default(),
    )
}
pub fn empty_patrol(arg: bool) -> u64 {
    GoalSeed::Patrol.allocate(arg).expect("an empty patrol needs no targets")
}
pub fn empty_patrol_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool) -> u64 {
    GoalSeed::Patrol.allocate_for(Some(owner), arg).expect("an empty patrol needs no targets")
}
pub fn explore(arg: bool) -> u64 {
    GoalSeed::Explore.allocate(arg).expect("exploration needs no targets")
}
pub fn explore_in(owner: &dyn crate::world::game_hooks::GameWorld, arg: bool) -> u64 {
    GoalSeed::Explore.allocate_for(Some(owner), arg).expect("exploration needs no targets")
}
/// `NewLoad`'s order of the units: `std::sort` by `mUnitID`, then `std::unique`.
fn sort_load_units_in(units: &crate::world::unit::Units, handles: &mut Vec<u64>) {
    let id = |u: &u64| units.get_by_handle(*u).map_or(0, |unit| unit.rts.mUnitID);
    crate::units::msvc_sort::sort_by(handles, |a, b| id(a) < id(b));
    handles.dedup();
}

struct LoadOrder<'a> {
    kind: u8,
    arg: bool,
    handles: &'a mut Vec<u64>,
}
impl GoalMutation for LoadOrder<'_> {
    type Pending = u64;
    fn prepare_in(self, world: &mut crate::World, registered: bool) -> u64 {
        if self.handles.len() > 1 {
            sort_load_units_in(world.units(), self.handles);
        }
        GoalSeed::Bare(self.kind).insert_in(world, self.arg, registered).expect("load goals allow an empty unit list")
    }
}

/// Sort and de-duplicate the caller's list before allocating. Keep all host
/// callbacks outside the borrow, including references taken by NewLoad.
pub fn new_load(kind: u8, arg: bool, container: u64, handles: &mut Vec<u64>) -> u64 {
    new_load_for_owner(None, kind, arg, container, handles)
}

pub fn new_load_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    kind: u8,
    arg: bool,
    container: u64,
    handles: &mut Vec<u64>,
) -> u64 {
    new_load_for_owner(Some(owner), kind, arg, container, handles)
}

fn new_load_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    kind: u8,
    arg: bool,
    container: u64,
    handles: &mut Vec<u64>,
) -> u64 {
    let (service, goal) = LoadOrder { kind, arg, handles }.commit_for(owner);
    let mut io = EeUnitsGoalIo { list: handles.clone(), ..Default::default() };
    initialize_for_owner(owner, service, goal, kind, GoalAction::NewLoad, (container, 0), &mut io);
    goal
}

/// `goal->Call(operation, a, b, {{i0, i1, i2}})`.
pub fn ee_units_goal_call3(op: GoalAction, goal: u64, targets: (u64, u64), vals: [i64; 3]) -> i64 {
    let mut io = io3(vals);
    crate::units::goal_obj::invoke_io_for_owner(None, goal, op, targets, &mut io)
}

pub fn goal_call3_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    action: GoalAction,
    goal: u64,
    targets: (u64, u64),
    vals: [i64; 3],
) -> i64 {
    let mut io = io3(vals);
    crate::units::goal_obj::invoke_io_in(owner, goal, action, targets, &mut io)
}

/// `SetPathAttempts(value)`: the base's `mPathAttempts`, then the kind's operation.
pub fn ee_units_goal_set_path_attempts(goal: u64, value: i32) {
    crate::units::rust_goal::GoalUpdate::Attempts { value, explicit_host: false }.apply(goal);
}

pub fn set_path_attempts_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64, value: i32) {
    crate::units::rust_goal::GoalUpdate::Attempts { value, explicit_host: false }.apply_for(Some(owner), goal);
}

pub fn set_path_attempts_in(world: &mut crate::World, goal: u64, value: i32) {
    crate::units::rust_goal::GoalUpdate::Attempts { value, explicit_host: false }.apply_in(world.goals_mut(), goal);
}

#[cfg(not(test))]
pub(crate) fn calamity_type(goal: u64) -> i32 {
    calamity_type_in(&crate::astar::world_view::RegisteredWorld, goal)
}

pub fn calamity_type_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> i32 {
    let mut io = EeUnitsGoalIo::default();
    crate::units::goal_obj::invoke_io_in(owner, goal, GoalAction::CalamityFields, (0, 0), &mut io);
    io.i[0] as i32
}

pub fn unload_transport(goal: u64) -> u64 {
    crate::units::goal_obj::invoke_for_owner(None, goal, GoalAction::UnloadFields, (0, 0)) as u64
}

pub fn unload_transport_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> u64 {
    crate::units::goal_obj::invoke_in(owner, goal, GoalAction::UnloadFields, (0, 0)) as u64
}

pub fn ee_units_location_goal_of(goal: u64) -> EeUnitsLocationGoal {
    crate::units::location::get(goal)
}

pub fn location_goal_of_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> EeUnitsLocationGoal {
    owner.inspect(|w| location_goal_of_in(w, goal))
}

pub fn location_goal_of_in(world: &crate::World, goal: u64) -> EeUnitsLocationGoal {
    crate::units::location::get_in(world, goal)
}

pub fn set_group_movement(goal: u64, group_movement: bool) {
    set_group_movement_for_owner(None, goal, group_movement);
}

pub fn set_group_movement_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64, group_movement: bool) {
    set_group_movement_for_owner(Some(owner), goal, group_movement);
}

pub(super) fn set_group_movement_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
    group_movement: bool,
) {
    crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::Movement(group_movement))
        .apply_for(owner, goal);
}

pub fn set_group_movement_in(world: &mut crate::World, goal: u64, group_movement: bool) {
    crate::units::location::PathEdit::Movement(group_movement).apply_in(world.goals_mut(), goal);
}

/// `SetLocation(point)`: the record's location.
pub fn ee_units_location_goal_set_point(goal: u64, x: f32, y: f32, z: f32) {
    crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::Point([x, y, z])).apply(goal);
}

pub fn location_goal_set_point_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64, point: [f32; 3]) {
    crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::Point(point))
        .apply_for(Some(owner), goal);
}

pub fn location_goal_set_point_in(world: &mut crate::World, goal: u64, point: [f32; 3]) {
    crate::units::location::PathEdit::Point(point).apply_in(world.goals_mut(), goal);
}

/// The location goal's point by value (`EEUGRust::GetLocation`).
pub fn ee_units_location_goal_point(goal: u64) -> Ge3DPoint {
    let l = crate::units::location::get(goal).location;
    Ge3DPoint { x: l[0], y: l[1], z: l[2] }
}

pub fn location_goal_point_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> Ge3DPoint {
    owner.inspect(|w| location_goal_point_in(w, goal))
}

pub fn location_goal_point_in(world: &crate::World, goal: u64) -> Ge3DPoint {
    let l = crate::units::location::get_in(world, goal).location;
    Ge3DPoint { x: l[0], y: l[1], z: l[2] }
}

/// `NewLocationGoal(point, arg, forced, face, yaw, auto, state)` (EEUGRust.cpp): a location goal made by its
/// `GoalAction::NewLocation` (the flags in `i`, the point and yaw in `f`).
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
    let record = EeUnitsLocationGoal {
        location: [x, y, z],
        yaw,
        forced_move,
        should_face,
        auto_waypoint,
        group_path_state,
        group_movement: false,
    };
    GoalSeed::Location(record).allocate(arg).expect("a location needs no targets")
}

pub fn goal_new_location_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    arg: bool,
    record: EeUnitsLocationGoal,
) -> u64 {
    GoalSeed::Location(EeUnitsLocationGoal { group_movement: false, ..record })
        .allocate_for(Some(owner), arg)
        .expect("a location needs no targets")
}

/// A point operation (`GetDestination`, `GetGoalLocation` seed the block with `point`, `GetCalamityTargetLocation`
/// with zeros): the operation, then the point from `f[0..3]`.
pub fn ee_units_goal_point(op: GoalAction, goal: u64, a: u64, point: &mut [f32; 3], seed: bool) {
    goal_point_for_owner(None, op, goal, a, point, seed);
}

pub fn goal_point_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    action: GoalAction,
    goal: u64,
    unit: u64,
    point: &mut [f32; 3],
    seed: bool,
) {
    goal_point_for_owner(Some(owner), action, goal, unit, point, seed);
}

fn goal_point_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    action: GoalAction,
    goal: u64,
    unit: u64,
    point: &mut [f32; 3],
    seed: bool,
) {
    let mut io = EeUnitsGoalIo::default();
    if seed {
        io.f[..3].copy_from_slice(point);
    }
    crate::units::goal_obj::invoke_io_for_owner(owner, goal, action, (unit, 0), &mut io);
    point.copy_from_slice(&io.f[..3]);
}

/// `GetExploreTileCenter(outLocation)`: the explored tile's centre into x and y (z kept).
pub fn ee_units_goal_explore_center(op: GoalAction, goal: u64, point: &mut [f32; 3]) {
    goal_explore_center_for_owner(None, op, goal, point);
}

pub fn goal_explore_center_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    action: GoalAction,
    goal: u64,
    point: &mut [f32; 3],
) {
    goal_explore_center_for_owner(Some(owner), action, goal, point);
}

fn goal_explore_center_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    action: GoalAction,
    goal: u64,
    point: &mut [f32; 3],
) {
    let mut io = EeUnitsGoalIo::default();
    crate::units::goal_obj::invoke_io_for_owner(owner, goal, action, (0, 0), &mut io);
    point[0] = io.i[0] as i32 as f32 + 0.5;
    point[1] = io.i[1] as i32 as f32 + 0.5;
}

/// `EELocationGoalPoint(goal)`: a location goal's point, a heal goal's location, else 0, 0, 0.
pub fn ee_units_goal_location_point_any(goal: u64) -> Ge3DPoint {
    let [x, y, z] = crate::units::location::movement(goal).location;
    Ge3DPoint { x, y, z }
}

pub fn goal_location_point_any_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> Ge3DPoint {
    owner.inspect(|w| goal_location_point_any_in(w, goal))
}

pub fn goal_location_point_any_in(world: &crate::World, goal: u64) -> Ge3DPoint {
    let [x, y, z] = crate::units::location::movement_in(world, goal).location;
    Ge3DPoint { x, y, z }
}

/// `EESetLocationGoalPoint(goal, point)`: a location goal's point, a heal goal's location (another goal untouched).
pub fn ee_units_goal_set_location_point_any(goal: u64, x: f32, y: f32, z: f32) {
    if goal != 0 {
        crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::MovementPoint([x, y, z]))
            .apply(goal);
    }
}

pub fn goal_set_location_point_any_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64, point: [f32; 3]) {
    if goal != 0 {
        crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::MovementPoint(point))
            .apply_for(Some(owner), goal);
    }
}

pub fn goal_set_location_point_any_in(world: &mut crate::World, goal: u64, point: [f32; 3]) {
    if goal != 0 {
        crate::units::location::PathEdit::MovementPoint(point).apply_in(world.goals_mut(), goal);
    }
}

/// `EELocationGoalYaw(goal)` in `owner`: a location goal's yaw, else 0.
pub fn goal_location_yaw_any_for(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> f32 {
    owner.inspect(|w| goal_location_yaw_any_in(w, goal))
}

/// `EELocationGoalYaw(goal)` in `world`: a location goal's yaw, else 0 (the heal goal's was made 0 and never changed).
pub fn goal_location_yaw_any_in(world: &crate::World, goal: u64) -> f32 {
    crate::units::location::movement_in(world, goal).yaw
}

/// The saved kind is a wire value. All of its default fields belong to the
/// same world as the base. Only a patrol needs a second arena entry.
pub(super) fn empty_goal(world: &mut crate::World, kind: u8, registered: bool) -> Option<crate::world::GoalKind> {
    use crate::units::{build, calamity, gather, load, patrol, patrol_group, unload};
    use crate::world::GoalKind;
    Some(match kind {
        3 => GoalKind::AttackGround(crate::combat::goal_objects::GroundGoal { target: [0; 3] }),
        2 => GoalKind::AttackUnit(Default::default()),
        4 => GoalKind::Build(build::Build::empty()),
        11 => GoalKind::Calamity(calamity::EMPTY),
        10 => GoalKind::Explore(Default::default()),
        6 => GoalKind::Gather(gather::Gather::empty()),
        7 | 12 => GoalKind::Load(load::Load::empty(kind).into()),
        1 => GoalKind::Location(Default::default()),
        9 if registered => {
            GoalKind::Patrol(patrol::Patrol::empty(patrol_group::new_group_in(world.patrol_groups_mut())))
        }
        9 => GoalKind::Empty,
        8 => GoalKind::Unload(unload::EMPTY),
        15 => GoalKind::Heal(Default::default()),
        _ => return None,
    })
}

/// A load record gives its provisional number back. The saved ID is read later.
pub fn ee_units_goal_create(kind: u8) -> u64 {
    goal_create_for_owner(None, kind)
}

pub fn goal_create_in(owner: &dyn crate::world::game_hooks::GameWorld, kind: u8) -> u64 {
    goal_create_for_owner(Some(owner), kind)
}

pub(super) fn goal_create_for_owner(owner: Option<&dyn crate::world::game_hooks::GameWorld>, kind: u8) -> u64 {
    GoalSeed::Saved(kind).allocate_for(owner, false).unwrap_or(0)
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
    fn saved_goal_initializes_each_kind_without_consuming_an_id() {
        use crate::world::GoalKind;
        let mut world = crate::World::new();
        world.goals_mut().set_counter(29);
        for kind in [1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 15] {
            let handle = GoalSeed::Saved(kind).insert_in(&mut world, false, true).unwrap();
            let record = world.goals().get_raw(handle).unwrap();
            assert_eq!(record.kind, kind);
            assert_eq!(record.id, 29);
            assert_eq!(world.goals().counter(), 29);
            assert!(matches!(
                (kind, &record.state),
                (1, GoalKind::Location(_))
                    | (2, GoalKind::AttackUnit(_))
                    | (3, GoalKind::AttackGround(_))
                    | (4, GoalKind::Build(_))
                    | (6, GoalKind::Gather(_))
                    | (7 | 12, GoalKind::Load(_))
                    | (8, GoalKind::Unload(_))
                    | (9, GoalKind::Patrol(_))
                    | (10, GoalKind::Explore(_))
                    | (11, GoalKind::Calamity(_))
                    | (15, GoalKind::Heal(_))
            ));
        }
        for unknown in [0u8, 5, 13, 14, 16, 255] {
            assert_eq!(GoalSeed::Saved(unknown).insert_in(&mut world, false, true), None);
        }
        assert_eq!(world.goals().len(), 12);
        assert_eq!(world.goals().counter(), 29);
        assert_eq!(ee_units_goal_create(5), 0);
    }

    #[test]
    fn the_location_setters_change_one_field() {
        let g = 0x9a10;
        crate::units::location::put(
            g,
            EeUnitsLocationGoal { location: [1.0, 2.0, 3.0], yaw: 0.5, forced_move: true, ..Default::default() },
        );
        set_group_movement(g, true);
        crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::GroupState(7)).apply(g);
        ee_units_location_goal_set_point(g, 4.0, 5.0, 6.0);
        let r = ee_units_location_goal_of(g);
        assert_eq!(r.location, [4.0, 5.0, 6.0]);
        assert_eq!((r.yaw, r.forced_move, r.group_movement, r.group_path_state), (0.5, true, true, 7));
        set_group_movement(g, false);
        assert!(!ee_units_location_goal_of(g).group_movement);
    }

    #[test]
    fn movement_point_preserves_heal_target_and_float_bits() {
        use crate::combat::goal_heal::{heal_of, EeCombatHealGoal, GOAL_HEAL_UNIT};
        let id = crate::units::goal_obj::goal_new(GOAL_HEAL_UNIT, true);
        crate::units::goal_obj::with_goals_mut(|goals| {
            goals.set_kind_state(
                id,
                crate::world::GoalKind::Heal(EeCombatHealGoal { target: 17, elapsed: 8, ..Default::default() }),
            )
        });
        let nan = f32::from_bits(0x7fc00123);
        ee_units_goal_set_location_point_any(id, -0.0, nan, 2.25);
        let p = ee_units_goal_location_point_any(id);
        assert_eq!([p.x, p.y, p.z].map(f32::to_bits), [-0.0, nan, 2.25].map(f32::to_bits));
        assert_eq!(crate::world::game_hooks::with_world(|w| goal_location_yaw_any_in(w, id)), 0.0);
        let state = heal_of(id);
        assert_eq!((state.target, state.elapsed), (17, 8));
        crate::units::goal_obj::dealloc(id);
    }

    #[test]
    fn the_location_point_of_any_goal_reads_its_kind() {
        let mut world = crate::World::new();
        let g = crate::units::goal_obj::goal_new_in(&mut world, crate::units::location::GOAL_LOCATION, false, 0);
        crate::units::location::PathEdit::Location(EeUnitsLocationGoal { yaw: 0.25, ..Default::default() })
            .apply_in(world.goals_mut(), g);
        goal_set_location_point_any_in(&mut world, g, [1.0, 2.0, 3.0]);
        assert_eq!(goal_location_point_any_in(&world, g), Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
        assert_eq!(goal_location_yaw_any_in(&world, g), 0.25);
        assert_eq!(goal_location_point_any_in(&world, 0), Ge3DPoint::default());
        assert_eq!(goal_location_yaw_any_in(&world, 0), 0.0);
        let other = crate::units::goal_obj::goal_new_in(&mut world, 9, false, 0);
        goal_set_location_point_any_in(&mut world, other, [7.0, 7.0, 7.0]);
        assert_eq!(goal_location_point_any_in(&world, other), Ge3DPoint::default());
    }

    #[test]
    fn the_blocks_carry_three_integers() {
        let io = io3([4, -5, 6]);
        assert_eq!(&io.i[..4], &[4, -5, 6, 0]);
        assert_eq!(io.f, [0.0; 8]);
    }
}
