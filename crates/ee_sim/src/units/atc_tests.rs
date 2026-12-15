//! atc.rs's tests: the bodies over a mock world of units (each a small number as its address).

use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
struct U {
    weight: i64,
    capacity: i64,
    refs: i64,
    clearance: bool,
    hp: i64,
    cargo_room: i64,
    cargo: Vec<Unit>,
    family: i64,
    command: i64,
    exiting: Option<Unit>,
    tile: (i64, i64),
    loc: [f32; 3],
    traffic: i64,
    cruise: f32,
    container: bool,
    home: Unit,
    aircraft: bool,
    killed: bool,
    rerouted: Option<Unit>,
}

#[derive(Default)]
struct World {
    units: BTreeMap<usize, U>,
    /// the control a kill reenters (the plane's weight off the used cargo, as `EEComplexUnit::Kill` does)
    atc: Option<crate::ids::AtcId>,
    requeue_on_reroute: Option<AtcRef>,
    append_on_release: Option<(AtcRef, Unit)>,
    idle_on_release: Option<Unit>,
    released: Vec<usize>,
    clearance_at_release: Vec<bool>,
}

fn u(n: usize) -> Unit {
    n as Unit
}

impl World {
    fn unit(&mut self, unit: Unit) -> &mut U {
        self.units.get_mut(&(unit as usize)).expect("a mock unit")
    }
    fn add(&mut self, n: usize, x: U) {
        self.units.insert(n, x);
    }
}

impl PlaneRecords for World {
    fn capacity(&self, _: &crate::World, unit: Unit) -> i32 {
        self.units[&(unit as usize)].capacity as i32
    }
    fn tile(&self, _: &crate::World, unit: Unit) -> (i64, i64) {
        self.units[&(unit as usize)].tile
    }
    fn home_base(&self, _: &crate::World, unit: Unit) -> Unit {
        self.units[&(unit as usize)].home
    }
    fn in_container(&self, _: &crate::World, unit: Unit) -> bool {
        self.units[&(unit as usize)].container
    }
    fn position(&self, _: &crate::World, unit: Unit) -> [f32; 3] {
        self.units[&(unit as usize)].loc
    }
    fn traffic_type(&self, _: &crate::World, unit: Unit) -> i64 {
        self.units[&(unit as usize)].traffic
    }
    fn cruise_altitude(&self, _: &crate::World, unit: Unit) -> f32 {
        self.units[&(unit as usize)].cruise
    }
    fn hit_points(&self, _: &crate::World, unit: Unit) -> i32 {
        self.units[&(unit as usize)].hp as i32
    }
    fn command_type(&self, _: &crate::World, unit: Unit) -> i64 {
        self.units[&(unit as usize)].command
    }
    fn family(&self, _: &crate::World, unit: Unit) -> i64 {
        self.units[&(unit as usize)].family
    }
    fn is_aircraft(&self, _: &crate::World, unit: Unit) -> bool {
        self.units[&(unit as usize)].aircraft
    }
    fn unit_id(&self, _: &crate::World, unit: Unit) -> u32 {
        unit as usize as u32 + 0x1000
    }
    fn weight(&self, _: &crate::World, unit: Unit) -> i32 {
        self.units[&(unit as usize)].weight as i32
    }
    fn slot_room(&self, _: &crate::World, slot: &Slot) -> i32 {
        let airport = &self.units[&(slot.airport_ptr() as usize)];
        slot.room(
            airport.cargo_room as i32,
            |p| airport.cargo.contains(&p),
            |p| self.units[&(p as usize)].weight as i32,
        )
    }
    fn release_exiting(&mut self, _: &mut crate::World, airport: Unit, plane: Unit) {
        if self.unit(airport).exiting == Some(plane) {
            self.unit(airport).exiting = None;
        }
    }
    fn set_clearance(&mut self, _: &mut crate::world::Units, unit: Unit, requested: bool) -> bool {
        let plane = self.unit(unit);
        if requested && plane.hp as i32 <= 0 {
            return false;
        }
        plane.clearance = requested;
        requested
    }
}

impl AtcHost for World {
    fn reference(&mut self, unit: Unit) {
        self.unit(unit).refs += 1;
    }
    fn dereference(&mut self, unit: Unit) {
        self.released.push(unit as usize);
        self.clearance_at_release.push(self.units[&(unit as usize)].clearance);
        self.unit(unit).refs -= 1;
        if let Some(plane) = self.idle_on_release.take() {
            self.unit(plane).command = ACTION_IDLE;
        }
        if let Some((control, airport)) = self.append_on_release.take() {
            add_airport(control, self, airport);
        }
    }
    fn kill(&mut self, unit: Unit) {
        self.unit(unit).killed = true;
        self.unit(unit).hp = 0;
        if let Some(atc) = self.atc {
            remove_cargo_weight(AtcRef::new(atc), self, unit);
        }
    }
    fn reroute(&mut self, plane: Unit, target: Unit) {
        self.unit(plane).home = target;
        self.unit(plane).rerouted = Some(target);
        if let Some(control) = self.requeue_on_reroute {
            assert_eq!(queue_request(control, self, target, plane, 1), 0);
        }
    }
    fn resolve(&mut self, id: u32) -> Unit {
        let n = id as usize - 0x1000;
        if self.units.contains_key(&n) {
            u(n)
        } else {
            std::ptr::null_mut()
        }
    }
}

fn airport(capacity: i64, room: i64, tile: (i64, i64)) -> U {
    U { capacity, cargo_room: room, hp: 100, tile, ..Default::default() }
}

fn plane(weight: i64) -> U {
    U { weight, hp: 10, aircraft: true, cruise: 20.0, traffic: 1, ..Default::default() }
}

/// Airports 1 (room 4, at 0,0), 2 (room 10, at 3,4) and 3 (room 10, at 1,1) in that order; planes 10..14 of weight 2.
fn world() -> (World, AtcRef) {
    let mut w = World::default();
    w.add(1, airport(4, 4, (0, 0)));
    w.add(2, airport(10, 10, (3, 4)));
    w.add(3, airport(10, 10, (1, 1)));
    for n in 10..15 {
        w.add(n, plane(2));
    }
    let p = AtcRef::new(alloc_atc(EeUnitsAtc::default()));
    for n in 1..4 {
        add_airport(p, &mut w, u(n));
    }
    (w, p)
}

#[test]
fn restore_replaces_the_saved_control_without_touching_another_players_airports() {
    let (_, p) = world();
    let (_, other) = world();
    let mut loaded = EeUnitsAtc { used_cargo: -2, max_cargo: 12, slots: vec![Slot::new(u(7))] };
    loaded.slots[0].takeoff.push_back(Item::new(u(31), 2));
    RestoreControl(p.id(), loaded.clone()).apply();
    assert_eq!(with_atc(p.id(), Clone::clone), Some(loaded));
    assert_eq!(other.slot_count(), 3);
    assert_eq!(other.airport(0), u(1));
}

#[test]
fn airports_add_their_capacity_and_a_reference() {
    let (w, p) = world();
    assert_eq!(p.with(|a| a.max_cargo), 24);
    assert_eq!(p.with(|a| a.slots.len()), 3);
    assert_eq!(w.units[&1].refs, 1);
}

#[test]
fn queue_request_refuses_unknown_airports_full_landings_and_overused_cargo() {
    let (mut w, p) = world();
    assert_eq!(queue_request(p, &mut w, u(9), u(10), 1), 3);
    assert_eq!(queue_request(p, &mut w, u(1), u(10), 1), 0);
    assert_eq!(queue_request(p, &mut w, u(1), u(11), 1), 0);
    // airport 1 has room 4: a third plane of weight 2 does not fit
    assert_eq!(queue_request(p, &mut w, u(1), u(12), 1), 7);
    assert_eq!(w.units[&10].refs, 1);
    assert_eq!(w.units[&12].refs, 0);
    // a requeue moves the plane: still one entry
    w.unit(u(10)).clearance = true;
    assert_eq!(queue_request(p, &mut w, u(1), u(10), 0), 0);
    assert!(!w.units[&10].clearance);
    assert_eq!(p.with(|a| a.slots[0].landing.len()), 1);
    assert_eq!(p.with(|a| a.slots[0].takeoff.len()), 1);
    assert_eq!(w.units[&10].refs, 1);
    // used over max: only kind 0 still queues
    p.with(|a| a.used_cargo = 100);
    assert_eq!(queue_request(p, &mut w, u(2), u(13), 1), 3);
    assert_eq!(queue_request(p, &mut w, u(2), u(13), 0), 0);
}

#[test]
fn room_counts_landings_outside_and_departures_inside() {
    let (mut w, p) = world();
    queue_request(p, &mut w, u(2), u(10), 1);
    queue_request(p, &mut w, u(2), u(11), 1);
    w.unit(u(2)).cargo = vec![u(11), u(12)];
    queue_request(p, &mut w, u(2), u(12), 0);
    // 10 - 2 (plane 10 not inside) + 2 (plane 12 inside, leaving)
    assert_eq!(with_atc(p.id(), |a| a.slots[1].room(10, |x| x == u(11) || x == u(12), |_| 2)), Some(10));
    assert_eq!(free_cargo_weight(p, &mut w, u(2)), 10);
    assert_eq!(free_cargo_weight(p, &mut w, u(7)), -1);
}

#[test]
fn candidates_are_the_other_airports_with_room_nearest_first() {
    let (mut w, p) = world();
    let c = candidates(p, &mut w, u(1));
    assert_eq!(c.iter().map(|c| c.airport as usize).collect::<Vec<_>>(), vec![3, 2]);
    assert_eq!(c[0].distance, 2.0);
    assert_eq!(c[1].distance, 25.0);
    // equal distances keep the slots' order
    w.unit(u(3)).tile = (3, 4);
    let c = candidates(p, &mut w, u(1));
    assert_eq!(c.iter().map(|c| c.airport as usize).collect::<Vec<_>>(), vec![2, 3]);
    // no room: no candidate
    w.unit(u(2)).cargo_room = 0;
    assert_eq!(candidates(p, &mut w, u(1)).len(), 1);
    // plane 10 stands on airport 1's tile
    assert_eq!(find_nearest_airport(p, &mut w, u(10)), u(1));
    p.with(|a| a.used_cargo = a.max_cargo + 1);
    assert!(find_nearest_airport(p, &mut w, u(10)).is_null());
}

#[test]
fn clearing_departures_observes_command_changes_made_by_release() {
    let (mut w, p) = world();
    for n in [10, 11, 12] {
        assert_eq!(queue_request(p, &mut w, u(1), u(n), 0), 0);
        w.unit(u(n)).clearance = true;
    }
    w.unit(u(11)).command = ACTION_IDLE;
    w.idle_on_release = Some(u(12));
    assert!(!clear_airport_queue(p, &mut w, u(1), -1));
    assert!(clear_airport_queue(p, &mut w, u(1), 0));
    assert_eq!(w.released, [11, 12]);
    assert_eq!(w.clearance_at_release, [false, false]);
    assert_eq!(p.item(0, true, 0).unwrap().unit_ptr(), u(10));
    assert!(p.item(0, true, 1).is_none());
}

#[test]
fn clear_airport_queue_drops_idle_planes_of_the_kind() {
    let (mut w, p) = world();
    w.unit(u(10)).family = FAMILY_BOMBER;
    w.unit(u(10)).command = ACTION_IDLE;
    w.unit(u(11)).family = FAMILY_BOMBER;
    w.unit(u(11)).command = 5001;
    w.unit(u(12)).family = FAMILY_AIRCRAFT;
    w.unit(u(12)).command = ACTION_IDLE;
    w.unit(u(1)).exiting = Some(u(10));
    for n in 10..13 {
        queue_request(p, &mut w, u(1), u(n), 0);
    }
    assert!(clear_airport_queue(p, &mut w, u(1), 2));
    assert_eq!(p.with(|a| a.slots[0].takeoff.iter().map(|i| i.unit.raw()).collect::<Vec<_>>()), vec![11, 12]);
    assert_eq!(w.units[&1].exiting, None);
    assert_eq!(w.units[&10].refs, 0);
    assert!(!clear_airport_queue(p, &mut w, u(1), 3));
    assert!(clear_airport_queue(p, &mut w, u(1), 0));
    assert_eq!(p.with(|a| a.slots[0].takeoff.len()), 1);
}

#[test]
fn queue_position_and_length_read_the_home_airport() {
    let (mut w, p) = world();
    queue_request(p, &mut w, u(2), u(10), 0);
    queue_request(p, &mut w, u(2), u(11), 0);
    queue_request(p, &mut w, u(2), u(12), 1);
    w.unit(u(11)).home = u(2);
    w.unit(u(12)).home = u(2);
    assert_eq!(queue_position(p, &mut w, u(11), AirportQueue::Takeoff), 1);
    assert_eq!(queue_position(p, &mut w, u(11), AirportQueue::Landing), -1);
    assert_eq!(queue_position(p, &mut w, u(12), AirportQueue::Landing), 0);
    assert_eq!(p.with(|a| a.queue_length(2)), 2);
    assert_eq!(p.with(|a| a.queue_length(1)), 0);
    assert!(remove_from_takeoff_queues(p, &mut w, u(10)));
    assert!(!remove_from_takeoff_queues(p, &mut w, u(10)));
    remove_plane(p, &mut w, u(2), u(12));
    assert!(p.with(|a| a.slots[1].landing.is_empty()));
}

#[test]
fn takeoffs_clear_until_the_first_still_leaving() {
    let (mut w, p) = world();
    for n in 10..13 {
        queue_request(p, &mut w, u(2), u(n), 0);
    }
    w.unit(u(10)).loc = [0.0, 0.0, 1.0]; // 1 >= 20 * 0.05 + 0: done
    w.unit(u(11)).hp = 0; // dead: dropped
    w.unit(u(12)).loc = [0.0, 0.0, 0.5]; // still climbing
    assert!(!update_takeoffs(p, &mut w, 1));
    assert_eq!(p.with(|a| a.slots[1].takeoff.iter().map(|i| i.unit.raw()).collect::<Vec<_>>()), vec![12]);
    assert!(w.units[&12].clearance);
    assert!(!w.units[&10].clearance);
    // type 2: by distance (sqrt 6) from the airport
    w.unit(u(12)).traffic = 2;
    w.unit(u(12)).loc = [2.0, 1.0, 1.0];
    assert!(!update_takeoffs(p, &mut w, 1));
    w.unit(u(12)).loc = [2.0, 1.0, 1.01];
    assert!(update_takeoffs(p, &mut w, 1));
}

#[test]
fn landings_stop_at_the_first_landed_and_reroute_an_overfull_airport() {
    let (mut w, p) = world();
    p.with(|a| {
        a.slots[0].landing.push_back(Item::new(u(10), 1));
        a.slots[0].landing.push_back(Item::new(u(11), 1));
        a.slots[0].landing.push_back(Item::new(u(12), 1));
    });
    w.unit(u(1)).cargo_room = -4; // overfull: -4 - 6 < -2
    w.unit(u(11)).container = true;
    assert!(update_landings(p, &mut w, 0));
    // plane 10 went to the nearest airport with room (3), plane 11 landed and left the queue, 12 is untouched
    assert_eq!(w.units[&10].rerouted, Some(u(3)));
    assert_eq!(p.with(|a| a.slots[2].landing.iter().map(|i| i.unit.raw()).collect::<Vec<_>>()), vec![10]);
    assert_eq!(p.with(|a| a.slots[0].landing.iter().map(|i| i.unit.raw()).collect::<Vec<_>>()), vec![10, 12]);
    // the requeue at airport 3 revoked plane 10's clearance; plane 11 had it when it landed
    assert!(!w.units[&10].clearance);
    assert!(w.units[&11].clearance);
    assert!(!w.units[&12].clearance);
}

#[test]
fn a_lost_airport_kills_low_departures_and_sends_landings_away() {
    let (mut w, p) = world();
    w.unit(u(12)).weight = 20; // no airport has room for it
    add_cargo_weight(p, &mut w, u(10));
    add_cargo_weight(p, &mut w, u(11));
    add_cargo_weight(p, &mut w, u(12));
    queue_request(p, &mut w, u(1), u(10), 0);
    queue_request(p, &mut w, u(1), u(11), 1);
    p.with(|a| a.slots[0].landing.push_back(Item::new(u(12), 1)));
    w.unit(u(12)).refs += 1;
    w.unit(u(1)).hp = 0;
    w.atc = Some(p.id());
    update(p, &mut w);
    assert!(w.units[&10].killed);
    assert_eq!(w.units[&11].rerouted, Some(u(3)));
    assert!(w.units[&12].killed);
    assert_eq!(p.with(|a| a.slots.len()), 2);
    assert_eq!(p.with(|a| a.max_cargo), 20);
    // the kills took their weight off (reentering the control)
    assert_eq!(p.with(|a| a.used_cargo), 2);
    for n in [1, 10, 11, 12] {
        assert_eq!(w.units[&n].refs, 0, "unit {n}");
    }
}

#[test]
fn rerouting_can_reenter_the_control_before_the_lost_airport_is_removed() {
    let (mut w, p) = world();
    assert_eq!(queue_request(p, &mut w, u(1), u(10), 1), 0);
    w.requeue_on_reroute = Some(p);
    remove_airport(p, &mut w, u(1));
    assert_eq!(w.units[&10].home, u(3));
    assert_eq!(queue_position(p, &mut w, u(10), AirportQueue::Landing), 0);
    assert_eq!(w.units[&10].refs, 1);
    assert_eq!(w.units[&1].refs, 0);
    destroy(p, &mut w);
    assert_eq!(w.units[&10].refs, 0);
}

#[test]
fn replaced_planes_hand_over_their_entries_and_weight() {
    let (mut w, p) = world();
    add_cargo_weight(p, &mut w, u(10));
    queue_request(p, &mut w, u(1), u(10), 1);
    queue_request(p, &mut w, u(2), u(10), 0);
    w.unit(u(11)).weight = 3;
    replace_units(p, &mut w, &[(10, 11)]);
    assert_eq!(p.with(|a| a.used_cargo), 3);
    assert_eq!(p.with(|a| a.slots[1].takeoff[0].unit_ptr()), u(11));
    assert_eq!((w.units[&10].refs, w.units[&11].refs), (0, 2));
    // no aircraft any more: out of every queue
    w.unit(u(12)).aircraft = false;
    replace_units(p, &mut w, &[(11, 12)]);
    assert!(p.with(|a| a.slots.iter().all(|s| s.landing.is_empty() && s.takeoff.is_empty())));
    assert_eq!(p.with(|a| a.used_cargo), 0);
}

#[test]
fn repair_turns_ids_into_units_and_drops_the_missing() {
    let mut w = World::default();
    w.add(1, airport(4, 4, (0, 0)));
    w.add(10, plane(2));
    let mut a = EeUnitsAtc::default();
    let mut s = Slot::new(u(0x1001));
    s.landing.push_back(Item::new(u(0x1000 + 10), 1));
    s.landing.push_back(Item::new(u(0x1099), 1));
    a.slots.push(s);
    a.slots.push(Slot::new(u(0x1077)));
    let p = AtcRef::new(alloc_atc(a));
    assert_eq!(repair_pointers(p, &mut w), 0);
    assert_eq!(p.with(|a| a.slots.len()), 1);
    assert_eq!(p.with(|a| a.slots[0].airport_ptr()), u(1));
    assert_eq!(p.with(|a| a.slots[0].landing.iter().map(|i| i.unit.raw()).collect::<Vec<_>>()), vec![10]);
    assert_eq!((w.units[&1].refs, w.units[&10].refs), (1, 1));
}

#[test]
fn the_checksum_and_the_dump_read_every_entry() {
    let (mut w, p) = world();
    queue_request(p, &mut w, u(2), u(10), 1);
    queue_request(p, &mut w, u(2), u(11), 0);
    p.with(|a| a.used_cargo = 3);
    let ids = 0x1001 + 0x1002 + 0x1003 + 0x100a + 1 + 0x100b;
    let queues = p.with(|atc| atc.clone());
    assert_eq!(queues.checksum_with(|unit| unit.raw() as u32 + 0x1000), 24 + 3 + ids);
    let mut lines = Vec::new();
    dump(p, &mut w, |line| lines.push(line));
    assert_eq!(lines.len(), 7);
    assert_eq!(lines[0], "EEAirTrafficControl::DumpOOSInformation - The max cargo weight is 24\n");
    assert_eq!(lines[3], "EEAirTrafficControl::DumpOOSInformation - The Airport 1 ID is #00001002\n");
    assert_eq!(
        lines[4],
        "EEAirTrafficControl::DumpOOSInformation - The Landing Request 0 has a unit ID of #0000100a with a request of 1\n"
    );
    assert_eq!(
        lines[5],
        "EEAirTrafficControl::DumpOOSInformation - The Takeoff Request 0 has a unit ID of #0000100b with a request of 0\n"
    );
}

#[test]
fn the_destructor_releases_every_plane_and_airport() {
    let (mut w, p) = world();
    queue_request(p, &mut w, u(2), u(10), 1);
    queue_request(p, &mut w, u(2), u(11), 0);
    destroy(p, &mut w);
    assert!(p.with(|a| a.slots.is_empty()));
    assert!(w.units.values().all(|x| x.refs == 0));
}

#[test]
fn destroy_rechecks_slots_after_reentrant_dereference() {
    let (mut w, p) = world();
    w.add(4, airport(2, 2, (5, 5)));
    w.append_on_release = Some((p, u(4)));
    queue_request(p, &mut w, u(2), u(10), 1);
    queue_request(p, &mut w, u(2), u(11), 0);
    w.released.clear();
    destroy(p, &mut w);
    assert_eq!(w.released, [1, 11, 10, 2, 3, 4]);
    assert!(w.units.values().all(|unit| unit.refs == 0));
}

#[test]
fn removing_a_plane_reenters_before_revocation_and_keeps_the_next_item() {
    let (mut w, p) = world();
    w.add(4, airport(4, 4, (8, 8)));
    for n in [10, 11] {
        assert_eq!(queue_request(p, &mut w, u(1), u(n), 0), 0);
        w.unit(u(n)).clearance = true;
    }
    w.append_on_release = Some((p, u(4)));
    remove_from_entry(p, &mut w, 0, u(10));
    assert_eq!(p.slot_count(), 4);
    assert_eq!(p.airport(3), u(4));
    assert_eq!(p.item(0, true, 0).unwrap().unit_ptr(), u(11));
    assert_eq!(w.released, [10]);
    assert_eq!(w.clearance_at_release, [true]);
    assert!(!w.units[&10].clearance);
    assert!(w.units[&11].clearance);
    destroy(p, &mut w);
    assert!(w.units.values().all(|unit| unit.refs == 0));
}

#[test]
fn retirement_keeps_the_controller_visible_and_rechecks_generation_after_callbacks() {
    use super::super::player::PlayerMutation;
    let mut world = crate::World::new();
    let player = world.register_unplaced_player(Box::new(crate::world::Player::new()));
    initialize_player(&mut world, player);
    let original = world.player_by_handle(player).unwrap().objects.mAirTraffic[0].unwrap();
    let mut state = RetireControl { player, index: 0, controller: None, slot: 0 };
    world.atcs_mut().get_mut(original).unwrap().slots.push(Slot::new(std::ptr::null_mut()));
    assert_eq!(state.apply_in(&mut world), Some(original));
    assert_eq!(world.player_by_handle(player).unwrap().objects.mAirTraffic[0], Some(original));
    // An airport callback removed this controller and reused its slot.
    world.atcs_mut().remove(original);
    let replacement = world.atcs_mut().insert(EeUnitsAtc::default());
    assert_ne!(replacement, original);
    state.slot += 1;
    assert_eq!(state.apply_in(&mut world), None);
    assert_eq!(world.player_by_handle(player).unwrap().objects.mAirTraffic[0], None);
    assert!(world.atcs().get(replacement).is_some());
}
