//! The world channel's view answers over the world views' fake objects (world/view_tests.rs' fixture).

use crate::scenario::host::ScenarioRead;

use super::*;
use crate::world::view_tests::{fixture, Fixture};

const SOLDIER: i64 = 0x0100_0002;
const TREE: i64 = 0x0100_0001;

/// Registers a live container unit matching `f.tree` in the global `World::units()` arena so `UnitView::container()`
/// resolves `f.soldier.complex.mContainer` through the real `UnitId` path; removes it on drop.
struct ArenaContainerGuard;

impl ArenaContainerGuard {
    fn install(f: &mut Fixture) -> Self {
        crate::scenario::world_views::write_world(|w| {
            w.units_mut().get_mut(f.soldier_id).unwrap().complex.mContainer = Some(f.tree_id);
        });
        Self
    }
}

#[test]
fn favorite_units_require_movement_and_air_and_sea_require_attack() {
    use crate::scenario::effect_types::Favorite::*;
    let mut fields = crate::world::unit_class_fields::EeUnitsUnitClassFields {
        mMaxVelocity: 1.,
        mCategory: 6,
        ..Default::default()
    };
    assert!(favorite_eligible(Land, &fields));
    fields.mDomains = kMovementAir as u8;
    assert!(!favorite_eligible(Air, &fields));
    fields.mAttack = 1;
    assert!(favorite_eligible(Air, &fields));
    fields.mDomains = kMovementSea as u8;
    fields.mIsLandBuildingClass = true;
    assert!(favorite_eligible(Sea, &fields));
    fields.mIsProjectile = true;
    assert!(!favorite_eligible(Sea, &fields));
    fields.mIsProjectile = false;
    fields.mMaxVelocity = f32::NAN;
    assert!(!favorite_eligible(Sea, &fields));
}

fn effect_target(f: &Fixture, handle: usize) -> EffectUnit {
    read_world(|world| effect_unit_in(world, &WorldView::fixture(&f.world), handle as u64)).unwrap()
}

#[test]
fn a_transport_is_identified_by_its_class() {
    let f = crate::world::view_tests::fixture_with_category(
        crate::unit_ids::EEUnitCategory::kUnitCategoryLandTransport as u32,
    );
    assert!(effect_target(&f, f.soldier_addr).transport);
}

#[test]
fn turn_eligibility_belongs_to_the_same_target_snapshot() {
    let f = fixture();
    let id = write_world(|w| {
        let id = w.units().get(f.soldier_id).unwrap().unit.mComplexUnit.unwrap();
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mMaxAngularVelocity = 1.;
        let stats = crate::ids::StatsHandle::from_u64(w.register_upgrade(stats));
        let unit = w.units_mut().get_mut(id).unwrap();
        unit.unit.mStats = stats;
        unit.complex.mActiveGroup = None;
        id
    });
    let target = effect_target(&f, f.soldier_addr);
    write_world(|w| w.units_mut().get_mut(id).unwrap().unit.mStats = None);
    assert!(target.turns());
    assert!(!effect_target(&f, f.soldier_addr).turns());
}

#[test]
fn a_unit_s_values_by_id() {
    let mut f = fixture();
    write_world(|world| world.units_mut().get_mut(f.soldier_id).unwrap().complex.mContainer = None);
    // A complex unit without a container reports -1. A plain unit has no
    // complex record and follows the missing-field fallback instead.
    assert_eq!(effect_target(&f, f.soldier_addr).container, None);
    assert_eq!(read_world(|w| flare_tile(w, f.soldier_addr as u64)), Some((1, 1)));
    assert_eq!(read_world(|w| flare_tile(w, 0)), None);
    let _container = ArenaContainerGuard::install(&mut f);
    assert_eq!(read_world(|w| flare_tile(w, f.soldier_addr as u64)), Some((0, 0)));
    let u = effect_target(&f, f.soldier_addr);
    assert!(read_world(|world| effect_unit_in(world, &WorldView::fixture(&f.world), 0)).is_none());
    assert!(u.alive_complex() && u.damaged && u.on_tile);
    assert_eq!(u.hit_points, 90);
    assert_eq!(u.tile, (1, 1));
    assert_eq!((u.player, u.player_index), (1, 1));
    assert_eq!((u.unit_type, u.category), (0x2e7, 6));
    assert_eq!(u.command, 5000);
    assert!(u.wall && u.has_goal);
    assert_eq!(u.id, SOLDIER as u32);
    assert_eq!(u.container, Some(TREE as u32));
    assert_eq!(u.cargo, 2);
    assert!(!u.transport);
    let tree = effect_target(&f, f.tree_addr);
    assert_eq!(tree.container, Some(0));
    assert!(!tree.complex());
    assert_eq!((tree.unit_type, tree.hit_points), (0, 40));
}

#[test]
fn the_effect_run_s_reads_of_units_tiles_and_the_effect() {
    let mut f = fixture();
    let _container = ArenaContainerGuard::install(&mut f);
    read_world(|world| {
        let unit = UnitView::from_world_handle(world, f.soldier_addr as u64).unwrap();
        let complex = unit.complex_unit_in(world).unwrap();
        assert!(complex.container_id().is_some());
        assert_eq!(unit.class_in(world).unwrap().category(), 6);
        assert_eq!(complex.goal_in(world).unwrap().0, 11);
    });
    let transform = read_world(|w| unit_transform(w, f.soldier_addr as u64)).unwrap();
    assert_eq!(transform.m[1][3], 20.0);
    assert_eq!(transform.m[2][3], 30.0);
    assert!(read_world(|w| unit_transform(w, 0)).is_none());
    // the map: tile (1, 0) missing, (0, 0) deep water (terrain 1)
    let map = WorldView::fixture(&f.world).map().unwrap();
    assert!(map.tile(0, 0).is_some());
    assert!(map.tile(1, 0).is_none());
    let water = map.tile(0, 0).unwrap();
    assert_eq!(placement_point(0, 0, 2.5, water.terrain_type() as i32).z, 0.);
    assert_eq!(placement_point(3, 4, 2.5, 0), ee_base::math::types::Ge3DPoint { x: 3.5, y: 4.5, z: 2.5 });
    assert_eq!(map.tile(1, 1).unwrap().height(), 1.0);
    assert_eq!(WorldView::fixture(&f.world).current_player_index(), 1);
    use crate::scenario::effect_types::Favorite;
    for slot in [Favorite::Air, Favorite::Land, Favorite::Sea] {
        assert!(!read_world(|w| can_favor(w, slot, -1)));
        assert!(!read_world(|w| can_favor(w, slot, 1)));
    }
}

#[test]
fn the_class_attribute_reads_on_handles_and_the_world_s() {
    let f = fixture();
    let world = WorldView::fixture(&f.world);
    let owner = world.player(1).unwrap();
    assert_eq!(owner.handle(), f.player_addr as u64);
    assert_eq!(owner.id(), 1);
    read_world(|w| {
        let tree = owner.first_unit_in(w).unwrap();
        assert_eq!(tree.handle(), f.tree_addr as u64);
        assert_eq!(tree.complex_unit_handle_in(w), 0);
        let soldier = tree.next_in(w).unwrap();
        assert_eq!(soldier.handle(), f.soldier_addr as u64);
        assert_eq!(soldier.class_in(w).unwrap().handle(), f.class_addr as u64);
        assert_eq!(soldier.id() as i64, SOLDIER);
    });
    assert_eq!(world.map().unwrap().size(), 2);
}

#[test]
fn the_unit_change_reads_the_context_s_unit() {
    let f = fixture();
    let soldier = f.soldier_addr;
    let u = read_world(|w| change_state(w, soldier as u64)).unwrap();
    assert!(read_world(|w| change_state(w, 0)).is_none());
    assert_eq!((u.hp, u.max_hp), (90, 150));
    assert_eq!(u.power.1, -2);
    assert!(!u.resource);
}

#[test]
fn a_player_s_index_is_the_last_slot_holding_it() {
    let mut f = fixture();
    let p = f.player_addr as u64;
    f.world.rts.mPlayers[0] = p as *mut _;
    let w = WorldView::fixture(&f.world);
    assert_eq!(player_index(&w, p), 1);
    assert_eq!(player_index(&w, 0x10), -1);
}

#[test]
fn the_events_rounds_and_host_reads_from_the_views() {
    let f = fixture();
    let world = Some(WorldView::fixture(&f.world));
    let (player, tree, soldier) = (f.player_addr as u64, f.tree_addr as u64, f.soldier_addr as u64);
    let owner = WorldView::fixture(&f.world).player(1).unwrap();
    assert_eq!(owner.handle(), player);
    assert_eq!(owner.id(), 1);
    read_world(|w| {
        assert_eq!(owner.first_unit_in(w).unwrap().handle(), tree);
        let first = crate::scenario::event::EventUnit::read(w, tree);
        assert_eq!(first.next, soldier);
        assert_eq!(first.complex, 0);
        let second = crate::scenario::event::EventUnit::read(w, soldier);
        assert_eq!(second.view.unit_type, 0x2e7);
        assert_eq!(second.complex, soldier);
    });
    let w = WorldView::fixture(&f.world);
    let state = ScenarioContext::from(w);
    assert!(state.manager().is_none());
    assert_eq!(state.time_of_day(), w.fields().get().mTimeOfDay);
    assert_eq!(state.players(), 2);
    assert_eq!(state.player(0), None);
    assert_eq!(state.player(1), Some(f.player_addr as u64));
    assert_eq!(state.player(usize::MAX), None);
    assert!(w.player(1).is_some() && w.player(0).is_none());
    let round = crate::scenario::round::EeScenarioRoundHost::<()>::new(
        crate::ids::ScenarioManagerId::from_raw(1 << 32).unwrap(),
        Some(2),
        w.into(),
    );
    assert_eq!(round.world().game_speed(), 1.5);
    assert_eq!(round.world().num_players(), 2);
    assert_eq!(round.world().in_cinematic(), state.cinematic());
    assert_eq!(read_world(|world| object_unit(world, 0)), None);
    assert!(!read_world(|world| object_unit(world, tree as u64)).unwrap().complex);
    assert!(read_world(|world| object_unit(world, soldier as u64)).unwrap().complex);
    write_world(|w| {
        let first = w.units().handle_of(f.soldier_id).unwrap() as usize;
        let player = w.player_by_handle_mut(f.player_addr as u64).unwrap();
        player.buckets[SOLDIER as usize & 0x7f] = crate::units::player_objects::EeRtsUnitBucket { first, count: 1 };
    });
    // Scenario objects are resolved outside the world borrow and can reenter it.
    let none = |_: i32| read_world(|_| None);
    assert_eq!(read_from(ScenarioContext::default(), ScenarioRead::World, &none), Some(0));
    assert_eq!(read_from(ScenarioContext::default(), ScenarioRead::PlayerHuman(1), &none), Some(0));
    assert_eq!(read_from(ScenarioContext::default(), ScenarioRead::NumPlayers, &none), None);
    let rd = |op| read_from(fixture_scene(world), op, &none);
    assert_eq!(rd(ScenarioRead::ObjectExists(0)), Some(0));
    assert_eq!(rd(ScenarioRead::UnitClassType(-1)), Some(0));
    assert_eq!(rd(ScenarioRead::UnitClassType(SOLDIER as i32 + 128)), Some(0));
    crate::app::unit_sets::replace_records(&[
        Default::default(),
        Default::default(),
        crate::app::unit_sets::DbUnitSet { mID: 2, mUnitTypes: [9, 0, 0, 0, 0, 0, 0, 0], ..Default::default() },
    ]);
    let class =
        |op| crate::scenario::unit_views::read(fixture_scene(world), &mut |_| panic!("unexpected host query"), op);
    assert_eq!(class(ScenarioRead::UnitSetCount), Some(3));
    assert_eq!(class(ScenarioRead::CategoryInSet(9, 2)), Some(1));
    assert_eq!(class(ScenarioRead::CategoryInSet(8, 2)), Some(0));
    write_world(|w| w.player_by_handle_mut(f.player_addr as u64).unwrap().stats_store.raise(5, 19, 1, 0));
    assert_eq!(rd(ScenarioRead::Statistic(1, 5)), Some(19));
    assert_eq!(rd(ScenarioRead::Statistic(0, 5)), Some(0));
    assert_eq!(class(ScenarioRead::UnitSetHas(1, 9)), Some(-1));
    assert_eq!(class(ScenarioRead::UnitSetHas(2, 9)), Some(1));
    assert_eq!(class(ScenarioRead::UnitSetHas(2, 8)), Some(0));
    assert_eq!(rd(ScenarioRead::NumPlayers), Some(2));
    assert_eq!(rd(ScenarioRead::PlayerExists(-1)), Some(0));
    assert_eq!(rd(ScenarioRead::PlayerHuman(-1)), Some(0));
    assert_eq!(rd(ScenarioRead::PlayerId(1)), Some(1));
    assert_eq!(rd(ScenarioRead::Resource(1, 3)), Some(500));
    assert_eq!(rd(ScenarioRead::Resource(1, -1)), None);
    assert_eq!(rd(ScenarioRead::Resource(1, 7)), None);
    assert_eq!(map_size(w.map().unwrap()), (7, 8));
    read_world(|arena| {
        let filter = crate::scenario::object::EeScenarioObjectFilter { class: 0x2e7, ..Default::default() };
        assert_eq!(matching_player_units(arena, world, &[0, 1, -1, 1], &filter), [SOLDIER as u32, SOLDIER as u32]);
        assert!(matching_player_units(arena, None, &[1], &filter).is_empty());
    });
    assert_eq!(read_world(|world| line_of_sight(world, 0)), 0.0);
    assert_eq!(read_world(|world| unit_tile(world, soldier as u64)), (1, 1));
    assert_eq!(rd(ScenarioRead::UnitClassType(SOLDIER as i32)), Some(0x2e7));
    read_world(|arena| {
        use crate::scenario::placement::PlacementSource;
        assert_eq!(placement_source(arena, w, SOLDIER as u32, 1), PlacementSource::Radius(1, 1, 5.5));
        assert_eq!(placement_source(arena, w, u32::MAX, 1), PlacementSource::Reuse);
        assert_eq!(placement_source(arena, w, SOLDIER as u32, 9), PlacementSource::Clear);
    });
    assert_eq!(rd(ScenarioRead::ObjectExists(4)), Some(0));
    assert_eq!((rd(ScenarioRead::MapTileExists(0, 0)), rd(ScenarioRead::MapTileExists(-1, 0))), (Some(1), Some(0)));
    assert_eq!(rd(ScenarioRead::Random(0, 9)), None);
}

#[test]
fn a_gate_part_s_lock_and_a_graphic_effect_s_kind_on_the_handles_the_run_answered() {
    let f = fixture();
    let soldier = f.soldier_addr as i64;
    let locked =
        || read_world(|world| UnitView::from_world_handle(world, soldier as u64).unwrap().complex_fields().mIsLocked);
    assert!(!locked());
    crate::scenario::world_views::write_world(|w| {
        w.units_mut().get_mut(f.soldier_id).unwrap().complex.mIsLocked = true;
    });
    assert!(locked());
    // Detached effects remain usable by their owners but cease to be scenario rows.
    let shared = crate::world::game_hooks::test_shared();
    let records = &shared.graphic_effects;
    records.replace(vec![Some(crate::world::graphic_effects::EffectRow {
        fields: ee_data::tables::EeDataGraphicEffectFields { mKind: 0x3d, ..Default::default() },
        object: 0,
        linked: [u32::MAX; 3],
    })]);
    let row = records.get(0);
    records.retain(row);
    assert_eq!(graphic_kind(records, row), GraphicKind::Weather);
    records.replace(Vec::new());
    assert_eq!(graphic_kind(records, row), GraphicKind::Single);
    assert_eq!(records.read(row, |r| r.fields.mKind), Some(0x3d));
    records.release(row);
    assert_eq!(graphic_kind(records, 0), GraphicKind::Single);
}

#[test]
fn capture_reads_owned_queues_tile_links_and_player_points() {
    let f = fixture();
    let soldier = f.soldier_addr as u64;
    let player = f.player_addr as u64;
    write_world(|world| {
        let civ = &mut world.player_by_handle_mut(player).unwrap().civilization;
        civ.mAvailablePoints = 13;
        civ.mMaxPoints = 27;
        world.units_mut().chain_first = Some(f.soldier_id);
        let unit = world.units_mut().get_mut(f.soldier_id).unwrap();
        unit.tile_node = Some(crate::world::unit::RtsUnitLink { next: f.tree_addr, prev: 0 });
        unit.physical_model.location.m[2][3] = 14.25;
        unit.push_owned_goal_queue(Box::default());
        unit.push_owned_goal_queue(Box::new(crate::units::goals::EeUnitsGoalQueue {
            goals: vec![0, 99],
            ..Default::default()
        }));
    });

    let state = read_world(|world| capture_player(world, player, 0));
    assert_eq!((state.available, state.maximum), (13, 27));
    assert_eq!(read_world(|world| capture_player(world, 0, 0)).maximum, 0);
    use std::ops::ControlFlow::{Break, Continue};
    assert_eq!(read_world(|world| capture_placed_after(world, None)), Continue(soldier));
    assert_eq!(read_world(|world| capture_placed_after(world, Some(soldier))), Continue(f.tree_addr as u64));
    assert_eq!(read_world(|world| capture_placed_after(world, Some(f.tree_addr as u64))), Break(0));
    let complex = read_world(|world| capture_unit(world, soldier)).complex.unwrap();
    assert_eq!(complex.location[2][3], 14.25);
    let queues = complex.queues;
    assert_eq!(queues, [vec![], vec![-1, 0]]);
    assert_eq!(queues[1].get(2), None);
    assert_eq!(queues.get(2), None);
}

#[test]
fn the_capture_reads_a_goal_s_kind_from_its_head() {
    let _f = fixture();
    let goal = crate::units::goal_obj::goal_new(0x2a, false);
    let kind = read_world(|world| capture_goal_kind(world, goal));
    crate::units::goal_obj::dealloc(goal);
    assert_eq!(kind, 0x2a);
    assert_eq!(read_world(|world| capture_goal_kind(world, 0)), -1);
    assert_eq!(read_world(|world| capture_goal_kind(world, goal)), 0);
}

#[test]
fn capture_rejects_an_object_id_when_querying_an_area() {
    let _f = fixture();
    let oid = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Objects);
    assert!(crate::scenario::sm_capture::capture_area(fixture_scene(None).owner(), oid.to_raw()).is_none());
    crate::scenario::store::remove_element(oid);
}

#[test]
fn cinematic_commands_read_and_write_the_matching_key_fields() {
    use ScenarioCameraCommand as Cmd;
    let mut key = crate::scenario::store::ScenarioCameraKey::default();

    let mut order = Vec::new();
    save_key(&mut key, |cmd| {
        order.push(match cmd {
            Cmd::GetOffset(_) => 0,
            Cmd::GetLocation(pt) => {
                pt.x = 37.;
                1
            }
            Cmd::GetViewTurn(_) => 2,
            Cmd::GetOffsetTurn(turn) => {
                turn.m[0][1] = 0.75;
                3
            }
            _ => panic!(),
        })
    });
    restore_key(&key, |cmd| {
        order.push(match cmd {
            Cmd::SetOffset(pt) => {
                assert_eq!(pt.x, 0.);
                4
            }
            Cmd::SetLocation(pt) => {
                assert_eq!(pt.x, 37.);
                5
            }
            Cmd::SetViewTurn(turn) => {
                assert_eq!(turn.m[0][1], 0.);
                6
            }
            Cmd::SetOffsetTurn(turn) => {
                assert_eq!(turn.m[0][1], 0.75);
                7
            }
            _ => panic!(),
        })
    });
    assert_eq!(order, [0, 1, 2, 3, 4, 5, 6, 7]);
}
#[test]
fn change_unit_keeps_resource_writes_on_the_part_and_complex_writes_on_its_owner() {
    let mut world = crate::World::new();
    let mut owner = Box::new(crate::world::Unit::new(true));
    owner.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    owner.complex.mUnitVariables = vec![8, 7];
    let (cid, _) = world.units_mut().insert(owner, false);
    let mut part = Box::new(crate::world::Unit::new(false));
    part.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
    part.unit.mComplexUnit = Some(cid);
    let (uid, handle) = world.units_mut().insert(part, false);
    for edit in [
        UnitEdit::ResourceAmount(-5),
        UnitEdit::FlightTime(4000),
        UnitEdit::Variable(1, -12),
        UnitEdit::Variable(2, 17),
        UnitEdit::Ammunition(u32::MAX),
        UnitEdit::Power(8),
        UnitEdit::Rotting(91),
        UnitEdit::ReloadTimer(7),
        UnitEdit::ResourceType(5),
    ] {
        assert_eq!(edit.apply(&mut world, handle), Some(0));
    }
    let state = change_state(&world, handle).unwrap();
    assert_eq!((state.amount, state.flight, state.variables, state.ammo), (-5, 4000, [8, -12, 0], u32::MAX));
    assert_eq!((state.power.1, state.rotting.1, state.reload.1), (8, 91, 7));
    assert_eq!(world.units().get(uid).unwrap().unit.mResourceType, 5);
    assert_eq!(world.units().get(cid).unwrap().complex.mUnitVariables, [8, -12]);
    assert_eq!(UnitEdit::Power(0).apply(&mut world, 0), None);
    assert_eq!(UnitEdit::FlightTime(0).apply(&mut world, 0), Some(0));
}

#[test]
fn scenario_capture_requires_the_callers_recording() {
    let empty = ScenarioContext::default();
    assert!(!empty.capturing());
    let bytes = crate::app::capture::tests::recorded_as("scenario-context", |owner| {
        let active = ScenarioContext { recording: Some(owner), ..empty };
        assert!(active.capturing());
        assert!(!empty.capturing());
    });
    assert!(bytes.is_empty());
}

#[test]
fn parent_pick_uses_its_scenario_list_and_player_bucket_together() {
    use crate::scenario::lists::ScenarioElementKind::Objects;
    let mut fixture = fixture();
    let (manager, id) = write_world(|world| {
        let first = world.units().handle_of(fixture.soldier_id).unwrap() as usize;
        world.player_by_handle_mut(fixture.player_addr as u64).unwrap().buckets[SOLDIER as usize & 0x7f] =
            crate::units::player_objects::EeRtsUnitBucket { first, count: 1 };
        let store = world.scenario_mut();
        let manager = store.new_manager();
        let id = store.new_element(Objects);
        store.manager_mut(manager).unwrap().lists.list_mut(Objects).push(id);
        (manager, id)
    });
    fixture.world.fields.mScenarioManager = core::ptr::without_provenance_mut(manager.to_raw() as usize);
    let view = WorldView::fixture(&fixture.world);
    let pick = |index| {
        read_from(fixture_scene(Some(view)), ScenarioRead::ObjectFirstUnitType(index), &|_| {
            panic!("unexpected object callback")
        })
    };
    assert_eq!(pick(0), Some(-1));
    assert_eq!(pick(1), Some(-1));
    write_world(|world| {
        world.scenario_mut().element_mut(id).unwrap().as_object_mut().unwrap().mUnits.items.push(SOLDIER as u32)
    });
    assert_eq!(pick(0), Some(0x2e7));
    write_world(|world| world.scenario_mut().remove_manager(manager));
    assert_eq!(pick(0), Some(-1));
}
