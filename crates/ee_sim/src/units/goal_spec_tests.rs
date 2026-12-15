use super::*;
use crate::units::rust_goal::GoalAction;

// units by id: 7 -> 0x700, 8 -> 0x800; a complex unit 0x1700 and a player 0x2700 for each
fn unit(id: u32) -> u64 {
    match id {
        7 | 8 => u64::from(id) << 8,
        _ => 0,
    }
}
fn complex_of(u: u64) -> u64 {
    u + 0x1000
}
fn player_of(u: u64) -> u64 {
    u + 0x2000
}
fn plan_of(spec: &EeGoalSpec) -> Option<GoalPlan> {
    plan(spec, &unit, &complex_of, &player_of)
}

#[test]
fn explore_patrol_and_ground() {
    let s = EeGoalSpec::Explore { b1c: true };
    assert_eq!(plan_of(&s), Some(GoalPlan::new(GOAL_EXPLORE, true, GoalAction::NewExplore, 0, 0)));
    let s = EeGoalSpec::Patrol { b1c: false };
    assert_eq!(plan_of(&s), Some(GoalPlan::new(GOAL_PATROL, false, GoalAction::PatrolNewEmpty, 0, 0)));
    let s =
        EeGoalSpec::PatrolRoute { route: crate::units::host::HostRef(0x5000 as *mut c_void), target: 8, b1c: false };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.kind, p.op, p.a, p.b), (GOAL_PATROL, GoalAction::NewPatrol, 0x5000, 0x800));
    let s = EeGoalSpec::AttackGround { point: [1.5, 2.5, 3.5], b1c: false };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.kind, p.op, p.f), (GOAL_ATTACK_GROUND, GoalAction::NewGround, [1.5, 2.5, 3.5, 0.0]));
}

#[test]
fn units_resolved_or_none() {
    let s = EeGoalSpec::AttackUnit { attacker: 7, target: 8, convert: true, b1c: true };
    let p = plan_of(&s).unwrap();
    assert_eq!(
        (p.kind, p.arg, p.op, p.a, p.b, p.i[0]),
        (GOAL_ATTACK_UNIT, true, GoalAction::NewAttack { convert: true }, 0x700, 0x800, 0)
    );
    let s = EeGoalSpec::AttackUnit { attacker: 7, target: 9, b1c: true, convert: true }; // gone
    assert_eq!(plan_of(&s), None);
    let s = EeGoalSpec::Gather { resource: EE_UNIT_ID_NONE, dropoff: 7, b1c: false }; // no resource: the C++ made the goal anyway
    let p = plan_of(&s).unwrap();
    assert_eq!((p.op, p.a, p.b), (GoalAction::NewGather, 0, 0x700));
    let s = EeGoalSpec::Heal { target: EE_UNIT_ID_NONE, b1c: false };
    assert_eq!(plan_of(&s), None);
    let s = EeGoalSpec::Heal { target: 7, b1c: false };
    assert_eq!(plan_of(&s).map(|p| (p.kind, p.a)), Some((GOAL_HEAL_UNIT, 0x700)));
    let s = EeGoalSpec::Build { target: 8, b1c: false };
    assert_eq!(plan_of(&s).map(|p| (p.kind, p.a, p.b)), Some((GOAL_BUILD_REPAIR, 0x2800, 0x800)));
}

#[test]
fn locations() {
    let s = EeGoalSpec::Location {
        point: [4.0, 5.0, 6.0],
        forced: true,
        rotating: false,
        facing: 0.75,
        group_movement: true,
    };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.kind, p.arg, p.op), (GOAL_LOCATION, true, GoalAction::NewLocation));
    assert_eq!((p.i, p.f, p.group_movement), ([1, 0, 0, 0], [4.0, 5.0, 6.0, 0.75], Some(true)));
    let s = EeGoalSpec::Move { point: [4.0, 5.0], b1c: false };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.arg, p.i, p.f, p.group_movement), (false, [1, 0, 0, 0], [4.0, 5.0, 0.0, 0.0], None));
    let s = EeGoalSpec::Move { point: [4., 5.], b1c: true };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.arg, p.i, p.f), (true, [1, 0, 0, 0], [4.0, 5.0, 0.0, 0.0]));
}

#[test]
fn unload_and_cast_take_longs() {
    let s = EeGoalSpec::Unload { first: 7, tile: [12.9, -3.7], b1c: false };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.kind, p.a, p.i[0], p.i[1]), (GOAL_UNLOAD_TRANSPORT, 0x1700, 12, -3));
    let s = EeGoalSpec::Cast { caster: 7, target: EE_UNIT_ID_NONE, tile: [5, 6], technology: -1, b1c: false };
    let p = plan_of(&s).unwrap();
    assert_eq!((p.kind, p.a, p.b, &p.i[..3]), (GOAL_CAST_CALAMITY, 0x700, 0, &[5, 6, -1][..]));
}

#[test]
fn gather_resolves_both_ids_in_the_borrowed_world() {
    let spec = EeGoalSpec::Gather { resource: 7, dropoff: 8, b1c: false };
    crate::units::ffi::ee_units_register(7, 0x700usize as *mut c_void);
    crate::units::ffi::ee_units_register(8, 0x800usize as *mut c_void);
    crate::world::game_hooks::with_world(|w| {
        assert_eq!(plan_in(w, &spec), plan_of(&spec));
        assert_eq!(plan_in(&crate::World::new(), &spec).unwrap().a, 0);
    });
}

#[test]
fn dry_goal_tags_follow_wire_order_and_match_the_live_goal_kinds() {
    use EeGoalSpec::*;
    let specs = [
        Explore { b1c: false },
        AttackGround { point: [0.; 3], b1c: true },
        AttackUnit { attacker: 7, target: 8, convert: true, b1c: true },
        Gather { resource: 7, dropoff: 8, b1c: true },
        Heal { target: 7, b1c: true },
        Patrol { b1c: true },
        PatrolRoute { route: crate::units::host::HostRef(std::ptr::null_mut()), target: 7, b1c: true },
        Location { point: [1., 2., 3.], forced: false, rotating: true, facing: 0.75, group_movement: true },
        Unload { first: 7, tile: [3., 2.], b1c: false },
        Move { point: [3., 2.], b1c: false },
        Move { point: [3., 2.], b1c: true },
        Cast { caster: 7, target: 8, tile: [-4, 5], technology: 7, b1c: true },
        Build { target: 8, b1c: true },
    ];
    let kinds = [10, 3, 2, 6, 15, 9, 9, 1, 8, 1, 1, 11, 4];
    for (n, spec) in specs.iter().enumerate() {
        let trace = crate::units::dry::goal_trace(*spec);
        let plan = plan_of(spec).unwrap();
        assert_eq!((trace.tag, trace.kind, plan.kind), (n as u32 + 1, kinds[n], kinds[n]));
    }
}

#[test]
fn missing_required_target_does_not_allocate_a_goal() {
    use crate::units::goal_obj;
    let before = goal_obj::ee_units_goal_counter();
    assert!(new_goal(&EeGoalSpec::Heal { target: EE_UNIT_ID_NONE, b1c: true }).is_null());
    assert_eq!(goal_obj::ee_units_goal_counter(), before);
    let goal = new_goal(&EeGoalSpec::Explore { b1c: true }) as usize as u64;
    let fields = goal_obj::goal_base(goal).unwrap();
    assert_eq!(fields.kind, GOAL_EXPLORE);
    assert!(fields.b1c);
    assert_eq!(goal_obj::ee_units_goal_counter(), before.wrapping_add(1));
    goal_obj::dealloc(goal);
}

#[test]
fn location_is_seeded_with_movement_flags_and_no_deferred_callback() {
    let mut world = crate::World::new();
    let mut p = location(true, true, true, [2.5, 3.25, -0.0], 1.5);
    p.group_movement = Some(true);
    p.i[2] = 1;
    p.i[3] = 0x1ff;
    let (_, _, deferred) = prepare(p.clone(), false);
    assert_eq!(deferred.as_ref(), Some(&p));
    let (seed, arg, deferred) = prepare(p, true);
    assert!(deferred.is_none());
    let id = seed.insert_in(&mut world, arg, true).unwrap();
    let goal = world.goals().get_raw(id).unwrap();
    assert!(goal.b1c);
    let crate::world::GoalKind::Location(l) = &goal.state else { panic!() };
    assert_eq!(l.location.map(f32::to_bits), [2.5, 3.25, -0.0].map(f32::to_bits));
    assert_eq!(l.yaw, 1.5);
    assert!(l.forced_move && l.should_face && l.auto_waypoint && l.group_movement);
    assert_eq!(l.group_path_state, 255);
}

#[test]
fn a_transport_uses_saved_cargo_but_assigns_the_live_complex_unit() {
    use crate::ids::{ClassId, SavedUnitId};
    use crate::world::{Unit, UnitClass};
    let mut world = crate::World::new();
    let class_id = ClassId::new(8);
    let mut class = UnitClass::new();
    class.fields.mCategory = 0x10;
    world.unit_classes_mut().insert(class_id, class);
    let (live, actor) = world.units_mut().insert(Box::new(Unit::new(true)), true);
    let (loaded, _) = world.units_mut().insert(Box::new(Unit::new(true)), true);
    world.units_mut().get_mut(live).unwrap().unit.mComplexUnit = Some(live);
    world.unit_ids.register(42, actor as usize);
    world.units_mut().register_saved_id(SavedUnitId::new(42), loaded);
    let unit = world.units_mut().get_mut(loaded).unwrap();
    unit.unit.mComplexUnit = Some(loaded);
    unit.unit.mUnitClass = Some(class_id);
    assert!(!can_unload_in(&world, 42));
    world.units_mut().get_mut(loaded).unwrap().complex.mCargo.push(Some(live));
    assert!(can_unload_in(&world, 42));
    assert!(!can_unload_in(&world, u32::MAX));
    assert_eq!(transport_assignment(&world, 0, 42).1, actor);
    world.units_mut().remove(live);
    assert_eq!(transport_assignment(&world, 0, 42).1, 0);
}
