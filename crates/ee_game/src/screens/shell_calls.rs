//! Rotate placement ghosts or selected editor units.
use crate::screens::game_cpp::Cpp;

/// `EEShellRotate`: the ghosts or the editor's selected units that can turn, turned to `angle`.
pub(crate) fn rotate<C: Cpp + ?Sized>(
    c: &mut C,
    angle: f32,
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    use ee_sim::app::ghosts;
    use std::panic::Location;

    if owner.inspect(Location::caller(), ghosts::count_in) > 0 {
        // The count check precedes the recursive section. Re-read membership
        // after locking, then rotate in place without any callback.
        let _ghosts = session.ghost_units.section.lock();
        owner.update(Location::caller(), |world| {
            for i in 0..ghosts::count_in(world) {
                let Some(id) = ghosts::at_in(world, i) else { continue };
                let Some(ghost) = world.ghost(id) else { continue };
                let Some(class) = ghost.fields.mUnitClass.and_then(|k| world.class(k)) else { continue };
                let turns = ee_sim::units::rec::ClassRef::at(class.fields.mUnitType as usize)
                    .and_then(|slot| slot.resolve(world))
                    .is_some_and(|c| c.fields.mAngularAcceleration > 0.);
                if turns {
                    world.ghost_mut(id).unwrap().transformation.set_orientation(
                        ee_base::math::transform::RotationOrder::Ypr,
                        angle,
                        0.,
                        0.,
                    );
                }
            }
        });
        return;
    }
    for i in 0..c.sh_editor_selected_count() {
        let unit = c.sh_editor_selected(i);
        if !c.sh_unit_has_complex(unit) || !c.sh_unit_turns(unit) {
            continue;
        }
        c.sh_tr_from_unit(unit);
        c.sh_tr_orient(angle);
        c.sh_tr_to_unit(unit);
    }
}

#[cfg(test)]
#[path = "shell_calls_tests.rs"]
mod tests;
