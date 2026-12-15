//! Pure reference restoration. Adding a holder only increments the arena's
//! count. Releasing a holder, creating a ghost or updating a goal may reenter
//! and cannot run here.

use super::{carries, UnitEdit, UnitId};
use crate::units::player_lists::PlayerList;
use crate::units::world_save::{self, EeUnitsWorldGhost, GhostInit, GhostRequest};
use crate::units::{dop_records::RecordUpdate, kinds, uu_cases};
use crate::World;
use std::ops::ControlFlow;

fn saved_unit(world: &World, saved: u32) -> Option<UnitId> {
    world.units().id_of_handle(uu_cases::world_unit_in(world, saved))
}

fn complex(world: &World, saved: u32) -> Option<UnitId> {
    let id = saved_unit(world, saved)?;
    let kind = world.units().get(id)?.rts.mObjectKind.mValue;
    (kinds::object_kinds_of(kind) & kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0).then_some(id)
}

pub(super) struct CitizensAndCargo;

impl RecordUpdate for CitizensAndCargo {
    type Output = ();
    fn apply(self, world: &mut World, target: u64) {
        let Some(id) = world.units().id_of_handle(target) else { return };
        let count = world.units().get(id).unwrap().complex.mCitizenBuildQueue.len();
        for i in 0..count {
            let saved = world
                .units()
                .get(id)
                .unwrap()
                .pending_load_refs()
                .and_then(|p| p.citizen_build_queue.get(i))
                .copied()
                .unwrap_or(0);
            let peer = saved_unit(world, saved);
            world.units_mut().get_mut(id).unwrap().complex.mCitizenBuildQueue[i] = peer;
            if let Some(peer) = peer {
                world.units_mut().add_holder(peer);
            }
        }
        let unit = world.units().get(id).unwrap();
        let saved = unit.pending_load_refs().map_or(&[][..], |p| p.cargo.as_slice());
        let mut cargo = Vec::with_capacity(saved.len());
        if !saved.is_empty() {
            // A player can still be staged during load. Use the transitional
            // handle just as the player-list accessor does.
            let player = crate::units::rec::player_handle_in(world, unit.rts.mPlayer);
            let lists =
                world.player_by_handle(player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
            for &saved_id in saved {
                if !lists.has(PlayerList::LoadedIds, saved_id.into()) {
                    cargo.push(complex(world, saved_id));
                }
            }
        }
        let units = world.units_mut();
        for peer in cargo.iter().flatten() {
            units.add_holder(*peer);
        }
        UnitEdit::RestoreCargo(cargo).apply(units.get_mut(id).unwrap());
    }
}

pub(super) struct Parts;

impl RecordUpdate for Parts {
    type Output = bool;
    fn apply(self, world: &mut World, target: u64) -> bool {
        let Some(id) = world.units().id_of_handle(target) else { return false };
        let pending = world.units().get(id).unwrap().pending_load_refs();
        let [previous, next, home, carrier] = pending
            .map(|p| [p.previous_part, p.next_part, p.home_base, p.container])
            .unwrap_or_default()
            .map(|saved| complex(world, saved));
        let units = world.units_mut();
        let c = &mut units.get_mut(id).unwrap().complex;
        (c.mPreviousPart, c.mNextPart, c.mHomeBase) = (previous, next, home);
        for peer in [previous, next, home].into_iter().flatten() {
            units.add_holder(peer);
        }
        restore_container(world, id, carrier)
    }
}

/// A missing carrier is not a broken link. An existing carrier with no
/// matching passenger leaves the passenger stranded.
fn restore_container(world: &mut World, passenger: UnitId, carrier: Option<UnitId>) -> bool {
    let valid = carrier.filter(|id| {
        let Some(unit) = world.units().get(*id) else { return false };
        let class = unit.unit.mUnitClass.and_then(|id| world.class(id));
        class.is_some_and(|c| c.fields.mTransportCapacity >= 1)
            && carries(unit, passenger, world.units().get(passenger).unwrap().rts.mUnitID)
    });
    let units = world.units_mut();
    units.get_mut(passenger).unwrap().complex.mContainer = valid;
    if let Some(id) = valid {
        units.add_holder(id);
    }
    carrier.is_some() && valid.is_none()
}

pub(super) struct Held;

impl RecordUpdate for Held {
    type Output = ();
    fn apply(self, world: &mut World, target: u64) {
        let Some(id) = world.units().id_of_handle(target) else { return };
        let unit = world.units_mut().get_mut(id).unwrap();
        UnitEdit::Herd(None).apply(unit);
        for i in (0..unit.complex.mHeldUnits.len()).rev() {
            let saved = world
                .units()
                .get(id)
                .unwrap()
                .pending_load_refs()
                .and_then(|p| p.held_units.get(i))
                .copied()
                .unwrap_or(0);
            let peer = complex(world, saved);
            let u = world.units_mut().get_mut(id).unwrap();
            if let Some(peer) = peer {
                u.complex.mHeldUnits[i] = Some(peer);
                world.units_mut().add_holder(peer);
            } else {
                UnitEdit::EraseHeld(i).apply(u);
            }
        }
        let holder = world.units().get(id).unwrap().pending_load_refs().map_or(0, |p| p.holder);
        let peer = (holder != u32::MAX).then(|| complex(world, holder)).flatten();
        world.units_mut().get_mut(id).unwrap().complex.mHolder = peer;
        if let Some(peer) = peer {
            world.units_mut().add_holder(peer);
        }
    }
}

fn owner_and_mine(world: &mut World, target: u64) -> bool {
    let Some(unit) = world.units().get_by_handle(target) else { return false };
    let (owner, mine) = unit.pending_load_refs().map(|p| (p.owner, p.mine)).unwrap_or_default();
    let expected = owner != 0 && owner != u32::MAX;
    let owner = if expected { complex(world, owner) } else { None };
    let mine = if mine == u32::MAX || unit.unit.mUnitClass.is_none() { None } else { ee_unit(world, mine) };
    let units = world.units_mut();
    let c = &mut units.get_by_handle_mut(target).unwrap().complex;
    (c.mOwner, c.mMine) = (owner, mine);
    for id in [owner, mine].into_iter().flatten() {
        units.add_holder(id);
    }
    expected && owner.is_none()
}
fn ee_unit(world: &World, saved: u32) -> Option<UnitId> {
    let id = saved_unit(world, saved)?;
    let kind = world.units().get(id)?.rts.mObjectKind.mValue;
    (kinds::object_kinds_of(kind) & kinds::EE_OBJECT_KIND_UNIT != 0).then_some(id)
}

pub(super) enum Resource {
    Gathered,
    Last,
}

impl RecordUpdate for Resource {
    type Output = Option<u64>;
    fn apply(self, world: &mut World, target: u64) -> Self::Output {
        let unit = world.units_mut().get_by_handle_mut(target)?;
        // Both resource setters can re-enter. They must see a cleared link.
        let saved = match self {
            Self::Gathered => {
                unit.complex.mGatheredResource = None;
                unit.pending_load_refs().map_or(0, |p| p.gathered_resource)
            }
            Self::Last => {
                unit.complex.mLastResource = None;
                unit.pending_load_refs().map_or(0, |p| p.last_resource)
            }
        };
        let resource = world.units().get(ee_unit(world, saved)?)?;
        (resource.rts.mUnitID != 0 || resource.unit.mResourceType != 0).then_some(resource.as_handle())
    }
}

fn bind_attacker(world: &mut World, target: u64, peer: Option<UnitId>) {
    let units = world.units_mut();
    let Some(unit) = units.get_by_handle_mut(target) else { return };
    unit.complex.mLastAttacker = peer;
    if let Some(peer) = peer {
        units.add_holder(peer);
    }
}

/// Resolve all three links in order. Yield only if a constructor must reenter.
/// In that case the constructor must see the unresolved attacker cleared.
pub(super) struct References {
    pub allow_ghosts: bool,
}

impl RecordUpdate for References {
    type Output = ControlFlow<GhostInit, bool>;
    fn apply(self, world: &mut World, target: u64) -> Self::Output {
        let Some(unit) = world.units().get_by_handle(target) else { return ControlFlow::Continue(false) };
        let saved = unit.pending_load_refs().map_or(0, |p| p.last_attacker);
        let peer = complex(world, saved);
        bind_attacker(world, target, peer);
        if peer.is_none() && self.allow_ghosts {
            match world_save::request_ghost(world, saved) {
                GhostRequest::Ready(ghost) => {
                    let peer = world.units().id_of_handle(ghost.complex);
                    bind_attacker(world, target, peer);
                }
                GhostRequest::Create(init) => return ControlFlow::Break(init),
            }
        }
        ControlFlow::Continue(owner_and_mine(world, target))
    }
}

pub(super) struct CreatedAttacker {
    pub unit: u64,
    pub record: EeUnitsWorldGhost,
}

impl RecordUpdate for CreatedAttacker {
    type Output = bool;
    fn apply(self, world: &mut World, target: u64) -> bool {
        let ghost = self.record.apply(world, self.unit);
        let peer = world.units().id_of_handle(ghost.complex);
        bind_attacker(world, target, peer);
        owner_and_mine(world, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{unit_class::UnitClass, Unit};

    #[test]
    fn loaded_ids_are_omitted_from_cargo_and_pending_ids_are_consumed() {
        let mut world = World::new();
        let player = crate::ids::PlayerId::new(1).unwrap();
        let mut owner = Box::new(crate::world::player::Player::new());
        let mut lists = Box::<crate::units::player_lists::EeUnitsPlayerLists>::default();
        lists[PlayerList::LoadedIds].push(57);
        owner.lists = Some(lists);
        world.set_player(player, owner);
        let mut source = Box::new(Unit::new(true));
        source.rts.mPlayer = Some(player);
        source.pending_load_refs_mut().cargo.extend([57, 57]);
        source.complex.mCargo.push(None);
        let (id, handle) = world.units_mut().insert(source, false);
        CitizensAndCargo.apply(&mut world, handle);
        let restored = world.units().get(id).unwrap();
        assert!(restored.complex.mCargo.is_empty());
        assert!(restored.pending_load_refs().unwrap().cargo.is_empty());
    }

    #[test]
    fn a_carrier_needs_capacity_and_a_live_or_pending_passenger() {
        let mut world = World::new();
        let (passenger, _) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        world.units_mut().get_mut(passenger).unwrap().rts.mUnitID = 17;
        let mut transport = Box::new(Unit::new(true));
        let class = crate::ids::ClassId::new(2);
        transport.unit.mUnitClass = Some(class);
        transport.pending_load_refs_mut().cargo.push(17);
        let (carrier, _) = world.units_mut().insert(transport, false);
        let count = world.units().holders(carrier).unwrap();
        assert!(!restore_container(&mut world, passenger, None));
        assert!(restore_container(&mut world, passenger, Some(carrier)));
        assert_eq!(world.units().holders(carrier), Some(count));
        let mut c = UnitClass::new();
        c.fields.mTransportCapacity = 1;
        world.unit_classes_mut().insert(class, c);
        assert!(!restore_container(&mut world, passenger, Some(carrier)));
        assert_eq!(world.units().get(passenger).unwrap().complex.mContainer, Some(carrier));
        assert_eq!(world.units().holders(carrier), Some(count + 1));
        let unit = world.units_mut().get_mut(carrier).unwrap();
        unit.pending_load_refs_mut().cargo.clear();
        assert!(restore_container(&mut world, passenger, Some(carrier)));
        assert!(world.units().get(passenger).unwrap().complex.mContainer.is_none());
        world.units_mut().get_mut(carrier).unwrap().complex.mCargo.push(Some(passenger));
        assert!(!restore_container(&mut world, passenger, Some(carrier)));
        assert_eq!(world.units().holders(carrier), Some(count + 2));
    }

    #[test]
    fn missing_attacker_clears_old_link_before_reporting_missing_owner() {
        let mut world = World::new();
        let (id, target) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let unit = world.units_mut().get_mut(id).unwrap();
        unit.complex.mLastAttacker = Some(id);
        unit.pending_load_refs_mut().last_attacker = 81;
        unit.pending_load_refs_mut().owner = 82;
        assert!(matches!(References { allow_ghosts: true }.apply(&mut world, target), ControlFlow::Continue(true)));
        assert_eq!(world.units().get(id).unwrap().complex.mLastAttacker, None);
    }

    #[test]
    fn ghost_attacker_acquires_one_reference_and_late_repairs_ignore_stale_targets() {
        let mut world = World::new();
        let (attacker, handle) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let (id, target) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let count = world.units().holders(attacker).unwrap();
        world.units_mut().get_mut(attacker).unwrap().rts.mObjectKind.mValue = kinds::EE_OBJECT_COMPLEX_UNIT;
        let record = EeUnitsWorldGhost { id: 42, ..Default::default() };
        assert!(!CreatedAttacker { unit: handle, record }.apply(&mut world, target));
        assert_eq!(world.units().get(id).unwrap().complex.mLastAttacker, Some(attacker));
        assert!(matches!(References { allow_ghosts: true }.apply(&mut world, 0), ControlFlow::Continue(false)));
        assert_eq!(world.units().holders(attacker), Some(count + 1));
        CitizensAndCargo.apply(&mut world, 0);
        Held.apply(&mut world, 0);
        assert!(!Parts.apply(&mut world, 0));
        assert!(!owner_and_mine(&mut world, 0));
        assert_eq!(Resource::Gathered.apply(&mut world, 0), None);
        assert_eq!(Resource::Last.apply(&mut world, 0), None);
    }
}
