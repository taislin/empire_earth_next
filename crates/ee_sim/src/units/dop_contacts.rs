//! A loaded game's contact lists and live state (units round 18, fork B; were EEComplexDoppelganger.cpp's
//! `sLoadedContacts`, `sDopContacts` and its `EEAfterLoad` lambdas).
//!
//! Save version 0.256: each loaded unit's contact (collision) list as saved, by unit id, head first. The load makes
//! its own contacts while it places the units, and EEPhysicsModel reads the list before it rebuilds it (a unit
//! without contacts skips its collision step), so the loaded units collided differently in their first tick. Put back
//! at the first tick in two passes over every unit (clear, then add: dop_file.rs `restore_loaded_contacts`):
//! ClearContacts also removes the unit from its contacts' lists, so a unit-by-unit rebuild would undo its
//! neighbours'.

#[cfg(not(test))]
use super::dop_file::restore_loaded_contacts;
use super::step::UnitStep;
#[cfg(not(test))]
use crate::world::game_hooks;

impl UnitStep<'_> {
    /// The first list schedules the two-pass restore even when it is empty.
    /// Older saves without a contact section still need the original unit ID.
    fn stage_contacts(self, contacts: Option<Vec<u32>>) -> (u32, bool) {
        let Some(contacts) = contacts else { return (self.id, false) };
        let saved = &mut self.world.dop_contacts_loaded;
        let first = saved.is_empty();
        saved.push((self.handle, self.id, contacts));
        (self.id, first)
    }
}

#[cfg(not(test))]
/// Queue the two-pass restore before the first saved unit's own state.
pub(crate) fn register_live_state(
    owner: &dyn game_hooks::GameWorld,
    unit: u64,
    mut state: crate::units::dop_load::EeUnitsLiveState,
) {
    // Capture the loading world's queue with the unit. Schedule both phases after releasing the world.
    let (fixups, (id, first)) = owner.update(|world| {
        let fixups = world.shared.fixups.clone();
        let staged = UnitStep::for_tick(world, unit).stage_contacts(state.contacts.take());
        (fixups, staged)
    });
    if first {
        fixups.queue(game_hooks::WorldFixup::Then(Box::new(|world| {
            // Detach before clearing peers: releases may re-enter the world.
            let saved = std::mem::take(&mut world.dop_contacts_loaded);
            Some(Box::new(move || {
                use crate::units::cu_body::game::Game;
                restore_loaded_contacts(
                    saved,
                    |id| crate::units::player_units::UnitQuery::WorldId(id).read(|_, h| h).unwrap_or_default(),
                    |id| crate::units::player_units::UnitQuery::WorldComplex(id).read(|_, h| h).unwrap_or_default(),
                    crate::units::cu_world::clear_loaded_contacts,
                    |unit, peer| crate::units::cu_cargo::add_contact(&mut Game::default(), unit, peer),
                );
                None
            }))
        })));
    }
    fixups.queue(super::dop_load::restore_state(unit, id, state));
}

#[test]
fn contact_restore_begins_with_the_first_present_list_and_preserves_loaded_ids() {
    let mut world = crate::World::new();
    let (key, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(key).unwrap().rts.mUnitID = 74;
    assert_eq!(UnitStep::new(&mut world, unit, false).stage_contacts(None), (74, false));
    assert!(world.dop_contacts_loaded.is_empty());
    assert_eq!(UnitStep::new(&mut world, unit, false).stage_contacts(Some(vec![])), (74, true));
    world.units_mut().get_mut(key).unwrap().rts.mUnitID = 75;
    assert_eq!(UnitStep::new(&mut world, unit, false).stage_contacts(Some(vec![4, 3])), (75, false));
    assert_eq!(world.dop_contacts_loaded, [(unit, 74, vec![]), (unit, 75, vec![4, 3])]);
}
