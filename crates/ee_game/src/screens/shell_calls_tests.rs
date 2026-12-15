//! shell_calls.rs over the recording fake: each moved case's C++ calls, in the C++ case's order.

use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn rotates_turning_ghosts_or_selected_units() {
    use ee_base::math::types::GeTransformation;
    use ee_sim::app::ghosts;
    let owner = crate::sim_world::cell();
    let ids = owner.update(std::panic::Location::caller(), |world| {
        assert_eq!(ghosts::count_in(world), 0);
        [0, 1].map(|index| {
            let key = ee_sim::ids::ClassId::new(index);
            let mut class = ee_sim::world::UnitClass::new();
            class.fields.mUnitType = u32::from(index);
            class.fields.mAngularAcceleration = f32::from(index);
            world.unit_classes_mut().insert(key, class);
            let id = world.register_ghost(Default::default());
            let ghost = world.ghost_mut(id).unwrap();
            ghost.fields.mUnitClass = Some(key);
            ghost.transformation = GeTransformation::IDENTITY;
            ghost.transformation.m[0][3] = 12.;
            ghosts::push_in(world, id);
            id
        })
    });
    let mut f = Fake::default();
    let session = ee_sim::world::game_hooks::SharedWorld::default();
    rotate(&mut f, 0.5, owner, &session);
    assert!(std::sync::LazyLock::get(&session.ghost_units).is_some());
    assert!(f.calls().is_empty());
    owner.update(std::panic::Location::caller(), |world| {
        for (index, id) in ids.into_iter().enumerate() {
            let mut expected = GeTransformation::IDENTITY;
            expected.m[0][3] = 12.;
            if index != 0 {
                expected.set_orientation(ee_base::math::transform::RotationOrder::Ypr, 0.5, 0., 0.);
            }
            assert_eq!(world.remove_ghost(id).unwrap().transformation.m, expected.m);
        }
        assert_eq!(ghosts::pop_in(world), Some(ids[1]));
        assert_eq!(ghosts::pop_in(world), Some(ids[0]));
        world.unit_classes_mut().clear();
    });
    let mut f = Fake::default();
    f.answer("sh_editor_selected_count", &[1]).answer("sh_editor_selected", &[0x70]);
    f.answer("sh_unit_has_complex", &[1]).answer("sh_unit_turns", &[1]);
    let session = ee_sim::world::game_hooks::SharedWorld::default();
    rotate(&mut f, 0.25, owner, &session);
    assert!(std::sync::LazyLock::get(&session.ghost_units).is_none());
    assert!(f.calls().ends_with("sh_tr_from_unit(112)\nsh_tr_orient(0.25)\nsh_tr_to_unit(112)"));
}
