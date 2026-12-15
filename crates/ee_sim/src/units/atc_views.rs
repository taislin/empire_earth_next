//! The live units used by a player's air traffic controls.
//! Copy values out before changing a queue or invoking a unit action.
use super::{atc::*, rec};

const CATEGORY_AIRPLANE: u64 = 3;
const CATEGORY_PLANET_SPACESHIP: u64 = 0x22;

pub(super) struct Live;

fn projected_room(world: &crate::World, airport: u64, slot: &Slot) -> i32 {
    let airport = world
        .units()
        .get_by_handle(airport)
        .filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT);
    slot.room(
        airport.map_or(0, |a| a.complex.mCargoRoom),
        |plane| {
            airport.is_some_and(|a| a.complex.mCargo.iter().any(|&id| world.units().handle_of_opt(id) == plane as u64))
        },
        |plane| Live.weight(world, plane),
    )
}

fn update_clearance(plane: &mut crate::world::Unit, requested: bool) -> bool {
    if requested {
        if plane.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT || plane.unit.mHitPoints <= 0 {
            return false;
        }
        if plane.complex.mIsClearanceGranted {
            return true;
        }
    }
    plane.complex.mIsClearanceGranted = requested;
    requested
}

fn complex(world: &crate::World, unit: Unit) -> Option<crate::world::UnitView<'_>> {
    crate::world::UnitView::from_world_handle(world, unit as u64).filter(|u| u.is_complex())
}
impl PlaneRecords for Live {
    fn capacity(&self, world: &crate::World, unit: Unit) -> i32 {
        complex(world, unit)
            .and_then(|u| u.class().map(|c| c.unit_class().fields.mTransportCapacity))
            .unwrap_or_default()
    }
    fn tile(&self, world: &crate::World, unit: Unit) -> (i64, i64) {
        complex(world, unit).map(|view| view.tile_xy()).unwrap_or_default()
    }
    fn home_base(&self, world: &crate::World, unit: Unit) -> Unit {
        complex(world, unit).map(|view| view.home_base_handle() as usize as Unit).unwrap_or_default()
    }
    fn in_container(&self, world: &crate::World, unit: Unit) -> bool {
        crate::world::UnitView::from_world_handle(world, unit as u64)
            .is_some_and(|u| u.is_complex() && u.container_handle() != 0)
    }
    fn position(&self, world: &crate::World, unit: Unit) -> [f32; 3] {
        complex(world, unit).map(|u| u.location()).unwrap_or_default()
    }
    fn traffic_type(&self, world: &crate::World, unit: Unit) -> i64 {
        complex(world, unit)
            .and_then(|u| u.class().map(|c| c.unit_class().fields.mAirTrafficType as i64))
            .unwrap_or_default()
    }
    fn cruise_altitude(&self, world: &crate::World, unit: Unit) -> f32 {
        complex(world, unit).and_then(|u| u.class().map(|c| c.unit_class().fields.mCruiseAltitude)).unwrap_or_default()
    }
    fn hit_points(&self, world: &crate::World, unit: Unit) -> i32 {
        complex(world, unit).map(|u| u.hit_points() as i32).unwrap_or_default()
    }
    fn command_type(&self, world: &crate::World, unit: Unit) -> i64 {
        complex(world, unit).map(|u| i64::from(u.command_type())).unwrap_or_default()
    }
    fn family(&self, world: &crate::World, unit: Unit) -> i64 {
        complex(world, unit).and_then(|u| u.class().map(|c| c.family() as i64)).unwrap_or_default()
    }
    fn is_aircraft(&self, world: &crate::World, unit: Unit) -> bool {
        complex(world, unit).is_some_and(|u| {
            u.class().is_some_and(|c| matches!(c.category(), CATEGORY_AIRPLANE | CATEGORY_PLANET_SPACESHIP))
        })
    }
    fn unit_id(&self, world: &crate::World, unit: Unit) -> u32 {
        complex(world, unit).map(|u| u.id()).unwrap_or_default()
    }
    fn weight(&self, world: &crate::World, unit: Unit) -> i32 {
        world
            .units()
            .get_by_handle(unit as u64)
            .filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
            .and_then(|u| world.class(u.unit.mUnitClass?))
            .map_or(0, |c| c.fields.mWeight)
    }
    fn slot_room(&self, world: &crate::World, slot: &Slot) -> i32 {
        projected_room(world, slot.airport_ptr() as u64, slot)
    }
    fn release_exiting(&mut self, world: &mut crate::World, airport: Unit, plane: Unit) {
        super::cu_records::Change::ReleaseExiting(plane as u64).apply(world, airport as u64);
    }
    fn set_clearance(&mut self, units: &mut crate::world::Units, unit: Unit, requested: bool) -> bool {
        units.get_by_handle_mut(unit as u64).is_some_and(|u| update_clearance(u, requested))
    }
}

impl AtcHost for Live {
    #[cfg(not(test))]
    fn reference(&mut self, unit: Unit) {
        super::cu_fwd_view::add_unit_ref(unit as u64);
    }
    #[cfg(not(test))]
    fn dereference(&mut self, unit: Unit) {
        super::cu_fwd_view::release_unit_ref(unit as u64);
    }
    // The live destruction path is not linked into unit tests. Retain and
    // release the arena's holder, leaving teardown to the fixture owner.
    #[cfg(test)]
    fn reference(&mut self, unit: Unit) {
        rec::with_units_mut(|units| {
            let id = units.id_of_handle(unit as u64).expect("registered unit");
            units.add_holder(id).expect("live unit");
        });
    }
    #[cfg(test)]
    fn dereference(&mut self, unit: Unit) {
        rec::with_units_mut(|units| {
            let id = units.id_of_handle(unit as u64).expect("registered unit");
            units.release_holder(id).expect("live unit");
        });
    }
    #[cfg(not(test))]
    fn kill(&mut self, unit: Unit) {
        super::unit_calls::game::kill(unit as u64, true, false, false);
    }
    #[cfg(not(test))]
    fn reroute(&mut self, plane: Unit, target: Unit) {
        const ACTION_REQUEST_LANDING: i64 = 1021;
        let u = plane as u64;
        super::cu_world::set_home_base(&mut super::cu_body::game::Game::default(), u, target as u64);
        super::cu_body::start_action(&mut super::cu_body::game::Game::default(), u, ACTION_REQUEST_LANDING);
        // The action change can enqueue the plane at its new airport.
        let class = rec::unit_class_handle(u);
        crate::units::uck_kinds::game::action_changed(class, u);
    }
    #[cfg(test)]
    fn kill(&mut self, _: Unit) {
        unreachable!("use the ATC fixture for destruction")
    }
    #[cfg(test)]
    fn reroute(&mut self, _: Unit, _: Unit) {
        unreachable!("use the ATC fixture for rerouting")
    }
    fn resolve(&mut self, id: u32) -> Unit {
        crate::units::player_units::UnitQuery::WorldComplex(id).read(|_, h| h).unwrap_or_default() as usize as Unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_unit_has_no_weight_or_clearance() {
        let mut world = crate::World::new();
        assert_eq!(Live.weight(&world, std::ptr::null_mut()), 0);
        assert!(!Live.set_clearance(world.units_mut(), std::ptr::null_mut(), true));
    }

    #[test]
    fn class_and_flight_state_are_read_from_the_supplied_world() {
        let mut world = crate::World::new();
        let class = crate::ids::ClassId::new(1);
        let mut fields = crate::world::UnitClass::new();
        fields.fields.mAirTrafficType = 2;
        fields.fields.mTransportCapacity = 9;
        fields.fields.mCruiseAltitude = 25.;
        world.unit_classes_mut().insert(class, fields);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.unit.mUnitClass = Some(class);
        let (id, handle) = world.units_mut().insert(unit, true);
        let plane = handle as Unit;
        assert_eq!(Live.traffic_type(&world, plane), 2);
        assert_eq!(Live.capacity(&world, plane), 9);
        assert_eq!(Live.cruise_altitude(&world, plane), 25.);
        world.units_mut().remove(id);
        assert_eq!(Live.capacity(&world, plane), 0);
        assert_eq!(Live.cruise_altitude(&world, plane), 0.);
    }
    #[test]
    fn room_and_clearance_follow_live_links_and_health() {
        let mut world = crate::World::new();
        let class = crate::ids::ClassId::new(3);
        let mut plane_class = crate::world::UnitClass::new();
        plane_class.fields.mWeight = 7;
        world.unit_classes_mut().insert(class, plane_class);
        let mut insert = || {
            let mut unit = Box::new(crate::world::Unit::new(true));
            unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            unit.unit.mUnitClass = Some(class);
            world.units_mut().insert(unit, true)
        };
        let (a, airport) = insert();
        let (p, plane) = insert();
        let mut slot = Slot::new(airport as Unit);
        let unit = world.units_mut().get_mut(a).unwrap();
        unit.complex.mCargoRoom = 9;
        slot.landing.push_back(Item::new(plane as Unit, 1));
        assert_eq!(Live.weight(&world, plane as Unit), 7);
        assert_eq!(Live.slot_room(&world, &slot), 2);
        world.units_mut().get_mut(a).unwrap().complex.mCargo.push(Some(p));
        assert_eq!(projected_room(&world, airport, &slot), 9);
        slot.takeoff.push_back(Item::new(plane as Unit, 0));
        assert_eq!(projected_room(&world, airport, &slot), 16);
        let unit = world.units_mut().get_mut(p).unwrap();
        unit.unit.mHitPoints = 1;
        assert!(Live.set_clearance(world.units_mut(), plane as Unit, true));
        let unit = world.units_mut().get_mut(p).unwrap();
        unit.unit.mHitPoints = 0;
        assert!(!update_clearance(unit, true));
        assert!(unit.complex.mIsClearanceGranted);
        assert!(!update_clearance(unit, false));
        assert!(!unit.complex.mIsClearanceGranted);
        world.units_mut().remove(p);
        assert_eq!(projected_room(&world, airport, &slot), 9);
    }

    #[test]
    fn every_traffic_type_gets_its_own_live_controller() {
        let mut world = crate::World::new();
        let player = world.register_unplaced_player(Box::new(crate::world::Player::new()));
        initialize_player(&mut world, player);
        let controls = world.player_by_handle(player).unwrap().objects.mAirTraffic;
        for (index, id) in controls.iter().enumerate() {
            assert!(!controls[..index].contains(id));
            assert_eq!(world.atcs().get(id.unwrap()).unwrap().slot_count(), 0);
        }
    }

    #[test]
    fn entry_points_retain_and_release_the_airport() {
        let (id, handle) =
            rec::with_units_mut(|units| units.insert(Box::new(crate::world::unit::Unit::new(true)), false));
        let airport = handle as usize as Unit;
        let holders = || rec::with_world_unit(rec::UnitKey::Id(id), |world, id, _| world.units().holders(id)).flatten();
        let p = alloc_atc(EeUnitsAtc::default());
        host_add_airport(p, airport);
        assert_eq!(holders(), Some(2));
        assert_eq!(with_atc(p, |a| a.slot_count()), Some(1));
        assert_eq!(with_atc(p, |a| a.slot_airport(0)), Some(airport));
        assert_eq!(with_atc(p, |a| a.queue_length(airport as u64)), Some(0));
        assert_eq!(with_atc(p, |a| a.used_cargo), Some(0));
        ee_units_atc_remove_airport(p, airport);
        assert_eq!(with_atc(p, |a| a.slot_count()), Some(0));
        let player = crate::world::game_hooks::with_world_mut(|world| {
            let mut owner = Box::new(crate::world::Player::new());
            owner.objects.mAirTraffic[0] = Some(p);
            world.register_unplaced_player(owner)
        });
        host_add_airport(p, airport);
        assert_eq!(holders(), Some(2));
        delete(player, 0);
        crate::world::game_hooks::with_world_mut(|world| {
            let owner = world.take_player_by_addr(player as usize).unwrap();
            assert_eq!(owner.objects.mAirTraffic[0], None);
        });
        assert_eq!(with_atc(p, |a| a.slot_count()), None);
        // the airport's reference was taken and given back
        assert_eq!(holders(), Some(1));
        assert!(rec::with_units_mut(|units| units.remove(id)).is_some());
    }
}
