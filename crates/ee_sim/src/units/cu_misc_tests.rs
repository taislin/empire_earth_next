use super::*;
use crate::units::cu_cargo::CuCargoHost;
use crate::units::cu_cargo::Placement;
use crate::units::cu_life::{GraphicComponents, LifeUpdate};
use crate::units::cu_records::{ClassField, Link, Query, Trace};
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsOrbital, EeUnitsWheel};
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b), its answer from `answers` keyed by (op, a) or `sequences`.
#[derive(Default)]
struct Mock {
    components: Option<GraphicComponents>,
    record: EeUnitsComplexUnitFields,
    log: Vec<(Trace, u64, i64)>,
    answers: BTreeMap<(Trace, u64), i64>,
    sequences: BTreeMap<(Trace, u64), Vec<i64>>,
}

impl Mock {
    fn answer(mut self, op: Trace, a: u64, value: i64) -> Self {
        self.answers.insert((op, a), value);
        self
    }
    fn sequence(mut self, op: Trace, a: u64, values: &[i64]) -> Self {
        self.sequences.insert((op, a), values.to_vec());
        self
    }
    fn count(&self, op: Trace) -> usize {
        self.log.iter().filter(|e| e.0 == op).count()
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
}

impl CuHost for Mock {
    fn graphic_components(&mut self, graphic: &crate::units::cu_body::AnimationModel) -> GraphicComponents {
        assert_eq!(graphic.handle, 30);
        assert_eq!(self.ops().last(), Some(&Trace::SetGraphicModel));
        self.components.take().expect("one media snapshot")
    }

    fn update_life(&mut self, unit: u64, change: LifeUpdate) {
        assert_eq!(unit, 1);
        change.apply(&mut self.record);
    }

    fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, _c: i64, f: &mut [f32; 4]) -> i64 {
        assert_eq!(unit, op.subject(1));
        self.log.push((op, a, b));
        if op == Trace::RandomPointAhead {
            f[0] = 3.0;
        }
        if op == Trace::FleeGoal {
            assert_eq!(f[0], 3.0, "the point ahead is the goal's");
        }
        if let Some(values) = self.sequences.get_mut(&(op, a)) {
            if !values.is_empty() {
                return values.remove(0);
            }
        }
        *self.answers.get(&(op, a)).unwrap_or(&0)
    }
}

impl CuCargoHost for Mock {
    fn find_placement(&mut self, _p: &Placement, _m: &mut [[f32; 4]; 4]) -> bool {
        unreachable!()
    }
}

#[test]
fn taking_off_the_map_walks_the_parts_and_the_viewers() {
    let mut h = Mock::default()
        .answer(Trace::Peer(Query::NextPart), 1, 2)
        .answer(Trace::Read(Query::NumPlayers), 0, 3)
        .answer(Trace::Read(Query::PlayerAt(0)), 0, 70)
        .answer(Trace::PlayerViews, 2, 1)
        .answer(Trace::Read(Query::IdleOffMap), 0, 1);
    take_off_map(&mut h, 1);
    assert_eq!(h.count(Trace::PartSetAway), 2);
    // players 1 and 2 of three, for each of the two parts
    assert_eq!(h.count(Trace::PlayerViews), 4);
    assert_eq!(h.count(Trace::PlayerUpdateSelection), 2, "the second part is viewed");
    assert!(h.log.contains(&(Trace::StartAction, 0, 5000)));
    assert_eq!(h.ops().last(), Some(&Trace::ReleaseFireEffect));
}

#[test]
fn the_water_state_by_level_or_kind() {
    let state = |h: &Mock| h.log.iter().filter(|e| e.0 == Trace::SetWaterState).map(|e| e.2).collect::<Vec<_>>();
    let base = || {
        Mock::default()
            .answer(Trace::Read(Query::Class(ClassField::Domains)), 0, 4)
            .answer(Trace::UnitTile, 0, 5)
            .answer(Trace::TileTerrain, 5, 10)
    };
    let mut h = base().answer(Trace::TileLevel, 5, 1).answer(Trace::Read(Query::Class(ClassField::WaterKind)), 0, 2);
    update_water_state(&mut h, 1, true);
    assert_eq!(state(&h), [2]);
    let mut h = base().answer(Trace::Read(Query::Class(ClassField::WaterKind)), 0, 2);
    update_water_state(&mut h, 1, true);
    assert_eq!(state(&h), [3]);
    let mut h = base().answer(Trace::TileLevel, 5, -1).answer(Trace::Read(Query::Class(ClassField::WaterKind)), 0, 1);
    update_water_state(&mut h, 1, true);
    assert_eq!(state(&h), [0]);
    let mut h = base().answer(Trace::TileTerrain, 5, 3);
    update_water_state(&mut h, 1, true);
    assert!(state(&h).is_empty(), "land keeps its state");
    let mut h = base().answer(Trace::Read(Query::Class(ClassField::WaterKind)), 0, 1);
    update_water_state(&mut h, 1, false);
    assert_eq!(state(&h), [2]);
    let mut h = Mock::default();
    update_water_state(&mut h, 1, false);
    assert_eq!(state(&h), [0]);
}

#[test]
fn load_media_copies_the_models_orbitals_and_wheels() {
    let mut h = Mock::default().answer(Trace::Model, 0, 30).answer(Trace::IsLandBuilding, 0, 1);
    h.components = Some(GraphicComponents {
        turrets: 2,
        orbitals: vec![EeUnitsOrbital { speed: 1.0, angle: 0.25, ..Default::default() }; 2],
        wheels: vec![EeUnitsWheel { radius: 3.0, angle: 0.75, ..Default::default() }],
    });
    h.record.mTurretAngles = vec![3.0];
    h.record.mNumOrbitals = 1;
    h.record.mOrbitals.push(EeUnitsOrbital { angle: 1.5, ..Default::default() });
    load_media(&mut h, 1, false);
    assert_eq!(h.count(Trace::LoadButtons), 0, "a land building loads no buttons here");
    assert_eq!(h.record.mTurretAngles, [0.0, 0.0]);
    assert_eq!((h.record.mNumOrbitals, h.record.mNumWheels), (2, 1));
    assert_eq!((h.record.mOrbitals[0].angle, h.record.mOrbitals[1].speed), (0.25, 1.0));
    assert_eq!((h.record.mWheels[0].angle, h.record.mWheels[0].radius), (0.0, 3.0));
    h.components = Some(GraphicComponents::default());
    load_media(&mut h, 1, false);
    assert_eq!((h.record.mNumOrbitals, h.record.mNumWheels), (0, 0));
    assert!(h.record.mOrbitals.is_empty() && h.record.mWheels.is_empty() && h.record.mTurretAngles.is_empty());
    let mut h = Mock::default();
    load_media(&mut h, 1, true);
    assert_eq!(h.ops().last(), Some(&Trace::SetFoundationModel));
}

#[test]
fn disabling_an_air_base_and_the_time_warp() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Class(ClassField::AirTrafficType)), 0, 2)
        .answer(Trace::IsAirBase, 0, 1)
        .sequence(Trace::Read(Query::Disabled), 0, &[0, 1]);
    set_disabled(&mut h, 1, true, 0x1a);
    assert!(h.log.contains(&(Trace::AtcRemoveAirport, 0, 2)));
    assert_eq!(h.count(Trace::SetTimeWarp), 1);
    let mut h = Mock::default();
    set_disabled(&mut h, 1, false, 0);
    assert_eq!(h.ops(), [Trace::Read(Query::Disabled)], "no change");
}

#[test]
fn the_camouflage_clock() {
    let base = || {
        Mock::default()
            .answer(Trace::HasCamouflage, 0, 1)
            .answer(Trace::CamouflageSet, 0, 40)
            .answer(Trace::Read(Query::SetHasType(0)), 40, 1)
            .answer(Trace::Read(Query::VitalBuildings), 0, 1)
            .answer(Trace::CamouflageTiming, 0, 77)
    };
    let mut h = base();
    update_camouflage(&mut h, 1, CamouflageCommand::Requested(5000));
    assert!(h.log.contains(&(Trace::SetCamouflageTimer, 0, 77)), "going idle starts the clock");
    let mut h = base().answer(Trace::CommandType, 0, 5000).answer(Trace::ScriptAction, 0x77, 2001).answer(
        Trace::CamouflageTiming2,
        0,
        42,
    );
    update_camouflage(&mut h, 1, CamouflageCommand::Script(0x77));
    assert_eq!(h.count(Trace::ScriptAction), 1);
    assert_eq!(h.count(Trace::CommandType), 1);
    assert!(h.log.contains(&(Trace::SetU32C, 0, 42)));
    let mut h = base();
    update_camouflage(&mut h, 1, CamouflageCommand::Current);
    assert_eq!(h.count(Trace::SetCamouflageTimer), 0);
    let mut h = base().answer(Trace::Read(Query::VitalBuildings), 0, 0);
    update_camouflage(&mut h, 1, CamouflageCommand::Requested(5000));
    assert_eq!(h.count(Trace::SetClearCloaked), 1);
    let mut h = Mock::default();
    update_camouflage(&mut h, 1, CamouflageCommand::Requested(5000));
    assert_eq!(h.ops(), [Trace::HasCamouflage, Trace::SetCamouflageTimer, Trace::SetU32C]);
}

#[test]
fn a_released_resource_calls_its_waiting_gatherer() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Gathered), 0, 9)
        .answer(Trace::Read(Query::GatheredValid), 0, 1)
        .answer(Trace::Read(Query::HasCommand), 0, 1)
        .answer(Trace::WaitingGatherer, 0, 8);
    set_gathered_resource(&mut h, 1, 7);
    assert!(h.log.contains(&(Trace::UnitStartAction, 8, 8008)));
    assert!(h.log.contains(&(Trace::Dereference, 9, 0)));
    assert!(h.ops().ends_with(&[Trace::Link(Link::GatheredResource), Trace::ReferenceOther, Trace::SetGathering]));
}

#[test]
fn play_effect_switches_the_research_media() {
    let mut h =
        Mock::default().answer(Trace::Read(Query::Research), 0, 300).answer(Trace::Read(Query::WorldClearing), 0, 1);
    play_effect(&mut h, 1, 100000);
    assert_eq!(h.count(Trace::UnloadResearchMedia), 1);
    assert_eq!(h.count(Trace::PostLoadTechnology), 0);
    assert!(h.log.contains(&(Trace::SetResearch, 0, 100000)));
}

#[test]
fn halt_flee_link_and_clear() {
    let mut h = Mock::default().answer(Trace::Read(Query::Class(ClassField::Circles)), 0, 1);
    halt(&mut h, 1);
    assert!(h.log.contains(&(Trace::StartAction, 0, 1008)));
    let mut h = Mock::default().answer(Trace::RandomPointAhead, 0, 1);
    flee_after_calamity(&mut h, 1, 0);
    assert!(h.log.contains(&(Trace::StartAction, 0, 8000)));
    let mut h =
        Mock::default().answer(Trace::Read(Query::PreviousPart), 0, 4).answer(Trace::Read(Query::PreviousNext), 0, 1);
    link_part(&mut h, 1, 6);
    assert_eq!(h.count(Trace::Dereference), 2);
    assert!(h.log.contains(&(Trace::Link(Link::PreviousPart), 6, 0)));
    let mut h =
        Mock::default().sequence(Trace::FirstQueueLen, 0, &[2, 2, 2]).answer(Trace::Read(Query::HasClass), 0, 1);
    clear_goal_queue(&mut h, 1, 0);
    assert_eq!(h.count(Trace::AbandonGoal), 2);
    assert_eq!(h.ops().last(), Some(&Trace::RefreshActiveGoal));
}

#[test]
fn releasing_a_resource_counts_down_before_search_and_rejects_recycled_links() {
    use crate::units::{
        script::{Action, Script},
        step::UnitStep,
    };
    use crate::world::Unit;
    let mut world = crate::World::new();
    let mut script = Box::<Script>::default();
    for kind in [ACTION_WAIT_FOR_OPEN_POSITION, ACTION_IDLE as u32] {
        script.actions.insert(kind as i32, Box::new(Action::new(kind)));
    }
    let script = world.scripts.get_or_publish(b"worker", Some(script)).unwrap();
    let [wait, idle] = [ACTION_WAIT_FOR_OPEN_POSITION as i32, ACTION_IDLE as i32]
        .map(|kind| crate::ids::ActionHandle::from_raw(std::ptr::from_ref(script.actions[&kind].as_ref()) as usize));
    let mut resource = Box::new(Unit::new(false));
    resource.rts.mUnitID = 24;
    resource.rts.mIsValid = true;
    let (id, target) = world.units_mut().insert(resource, false);
    let mut unit = Box::new(Unit::new(true));
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    unit.complex.mGatheredResource = Some(id);
    let (worker, handle) = world.units_mut().insert(unit, true);
    for (command, search) in [(None, 0), (wait, 0), (idle, target)] {
        world.units_mut().get_mut(worker).unwrap().complex.mCommand = command;
        world.units_mut().set_gathering(handle, true);
        assert_eq!(world.units_mut().resource_users(target), 1);
        assert_eq!(UnitStep::new(&mut world, handle, false).release_resource(), Some(search));
        assert_eq!(world.units_mut().resource_users(target), 0);
    }
    world.units_mut().get_mut(id).unwrap().rts.mIsValid = false;
    assert_eq!(UnitStep::new(&mut world, handle, false).release_resource(), Some(0));
    world.units_mut().remove(id);
    world.units_mut().insert(Box::new(Unit::new(false)), false);
    assert_eq!(UnitStep::new(&mut world, handle, false).release_resource(), None);
}

#[test]
fn gathering_acquires_one_holder_and_one_user_for_the_linked_resource() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let (id, resource) = world.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
    let (worker, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    UnitStep::new(&mut world, handle, false).acquire_resource(resource);
    assert_eq!(world.units().get(worker).unwrap().complex.mGatheredResource, Some(id));
    assert_eq!(world.units().holders(id), Some(2));
    assert_eq!(world.units_mut().resource_users(resource), 1);
    UnitStep::new(&mut world, handle, false).acquire_resource(u64::MAX);
    assert!(world.units().get(worker).unwrap().complex.mGatheredResource.is_none());
    assert_eq!(world.units().holders(id), Some(2));
    assert_eq!(world.units_mut().resource_users(resource), 1);
}

#[test]
fn linked_parts_retain_both_generations_before_the_first_deactivation() {
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(3);
    world.unit_classes_mut().insert(class, crate::world::UnitClass::new());
    let (previous_id, previous) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let mut piece = crate::world::Unit::new(true);
    piece.unit.mUnitClass = Some(class);
    piece.rts.mUnitID = 77;
    let (id, unit) = world.units_mut().insert(Box::new(piece), false);
    let mut step = crate::units::step::UnitStep::new(&mut world, unit, false);
    attach_part(&mut step, previous);
    crate::app::active_ffi::queue_unit_in(step.world, unit, false);
    assert_eq!(world.units().get(id).unwrap().complex.mPreviousPart, Some(previous_id));
    assert_eq!(world.units().get(previous_id).unwrap().complex.mNextPart, Some(id));
    assert_eq!(world.units().holders(previous_id), Some(2));
    assert_eq!(world.units().holders(id), Some(3));
    assert_eq!(crate::app::active_ffi::active_list_in(&world, crate::app::active::StepList::Deactivate), [77]);
}
