use super::*;
use crate::units::uc_mock::Mock;

#[derive(Default)]
pub(crate) struct Building {
    passengers: Vec<(u64, Passenger)>,
    queues: std::collections::BTreeMap<(u64, usize), Vec<u64>>,
    kind: Rally,
    exit: Exit,
    clears: Vec<(u64, bool)>,
    returned: Option<(u64, u64)>,
    home: Option<(u64, u64, usize)>,
    scale: Option<(u64, f32)>,
    unloaded: Option<(u64, u32, [f32; 3])>,
    drop: Option<(u64, [i32; 2])>,
    built: Option<u64>,
    quarter: i32,
    disabled: bool,
    turned: bool,
    power: Option<(u64, u64)>,
    converting: bool,
    ended: Option<(u64, u64)>,
    mine: Option<(u64, u64)>,
    runway: ([i32; 2], i32),
    base: Option<((u64, u64), i64, bool)>,
    rings: Vec<(i32, [i32; 4], bool)>,
}
impl UcbRust for Mock {
    fn passenger_at(&self, _: u64, index: usize) -> (u64, Passenger) {
        self.building.passengers[index]
    }
    fn passenger(&self, cargo: u64) -> Passenger {
        self.building.passengers.iter().find(|p| p.0 == cargo).unwrap().1
    }
    fn computer_player(&self, _: u64) -> bool {
        false
    }
    fn shift_mode(&self, _: u64, _: usize) -> bool {
        false
    }
    fn clear_orders(&mut self, cargo: u64, refresh: bool) {
        self.building.clears.push((cargo, refresh))
    }
    fn queue_length(&self, unit: u64, queue: usize) -> usize {
        self.building.queues.get(&(unit, queue)).map_or(0, Vec::len)
    }
    fn queued(&self, unit: u64, queue: usize, index: usize) -> u64 {
        self.building.queues.get(&(unit, queue)).and_then(|v| v.get(index)).copied().unwrap_or(0)
    }
    fn rally(&self, _: u64) -> Rally {
        self.building.kind
    }
    fn alive(&self, _: u64) -> bool {
        true
    }
    fn unload_goal(&mut self, cargo: u64, at: [i32; 2]) -> u64 {
        self.building.drop = Some((cargo, at));
        66
    }
    fn exit(&self, _: u64) -> Exit {
        self.building.exit
    }
    fn find_passenger(&mut self, _: u64, id: u32) -> u64 {
        self.building.passengers.iter().find(|p| p.1.id == id as i32).unwrap().0
    }
    fn project_exit(&self, unit: u64, cargo: u64, _: &mut GeTransformation) -> Option<[f32; 3]> {
        assert_eq!((unit, cargo), (2, 70));
        Some([4.0, 5.0, 2.75])
    }
    fn scale_passenger(&mut self, cargo: u64, height: f32) {
        self.building.scale = Some((cargo, height))
    }
    fn unload(&mut self, unit: u64, id: u32, location: &GeTransformation) -> u64 {
        self.building.unloaded = Some((unit, id, [location.m[0][3], location.m[1][3], location.m[2][3]]));
        self.find_passenger(unit, id)
    }
    fn return_to_base(&mut self, unit: u64, cargo: u64) {
        self.building.returned = Some((unit, cargo))
    }
    fn set_home(&mut self, cargo: u64, base: u64) {
        self.building.home = Some((cargo, base, self.log.len()))
    }

    fn clear_built(&mut self, unit: u64) {
        self.building.built = Some(unit);
    }
    fn airport_quarter(&mut self, _: u64) -> i32 {
        self.building.quarter
    }
    fn navy_yard_facing(&mut self, _: u64) -> i32 {
        unreachable!()
    }
    fn space_dock_yaw(&mut self, _: u64) -> f32 {
        unreachable!()
    }
    fn quarter(&mut self, _: [i32; 2]) -> i32 {
        self.building.quarter
    }
    fn runway(&mut self, _: u64) -> ([i32; 2], i32) {
        self.building.runway
    }
    fn base_surrounding(&mut self, objects: (u64, u64), _: &mut Vec<[i32; 2]>, corners: i64, append: bool) {
        self.building.base = Some((objects, corners, append))
    }
    fn try_mine(&mut self, mine: u64, other: u64) -> bool {
        self.building.mine = Some((mine, other));
        true
    }
    fn disabled(&mut self, _: u64) -> bool {
        self.building.disabled
    }
    fn moving(&mut self, _: u64) -> bool {
        false
    }
    fn turn_turrets(&mut self, _: u64) {
        self.building.turned = true;
    }
    fn is_medic(&mut self, _: u64) -> bool {
        false
    }
    fn heal_search(&mut self, _: u64) {
        unreachable!()
    }
    fn work(&mut self, _: u64, _: u64) {
        unreachable!()
    }
    fn regenerates(&mut self, _: u64) -> bool {
        false
    }
    fn regenerate_power(&mut self, class: u64, unit: u64) {
        self.building.power = Some((class, unit));
    }
    fn converting(&mut self, _: u64) -> bool {
        self.building.converting
    }
    fn end_conversion(&mut self, class: u64, unit: u64) {
        self.building.ended = Some((class, unit))
    }
    fn block_ring(&mut self, corners: i32, ring: [i32; 4], _: &mut Vec<[i32; 2]>, append: bool) {
        self.building.rings.push((corners, ring, append));
    }
}
#[test]
fn a_healed_unit_with_a_goal_is_picked_to_leave() {
    let mut h = Mock::default().with_passengers(2);
    h.building.passengers = vec![
        (70, Passenger { goal: 8, ..Default::default() }),
        (71, Passenger { id: 333, goal: 9, healed: true, ..Default::default() }),
    ];
    assert!(select_to_release(&mut h, 1, 2));
    assert!(h.edited(2, UnitEdit::ExitingUnit(333)));
    // a computer player's unit keeps its goals
    assert!(h.building.clears.is_empty());
}

#[test]
fn a_human_bomber_leaves_by_its_rally_queue() {
    let mut h = Mock::default().with_passengers(1).with_first_goal(5);
    h.building.passengers.push((
        70,
        Passenger { healed: true, human: true, family: FAMILY_BOMBER, paratrooper: true, ..Default::default() },
    ));
    assert!(select_to_release(&mut h, 1, 2));
    assert_eq!(h.queue_reads, [(2, 4)]);
}

#[test]
fn nobody_leaves_an_empty_building() {
    let mut h = Mock::default();
    assert!(!select_to_release(&mut h, 1, 2));
    assert!(!naval_select_to_release(&mut h, 1, 2));
}

#[test]
fn a_human_ship_with_a_move_goal_leaves_the_dock() {
    let mut h = Mock::default().with_passengers(1);
    h.building.passengers.push((70, Passenger { id: 7, healed: true, human: true, ..Default::default() }));
    h.building.queues.insert((70, 1), vec![44]);
    h.building.kind = Rally::Location;
    assert!(naval_select_to_release(&mut h, 1, 2));
    assert!(h.edited(2, UnitEdit::ExitingUnit(7)));
}

#[test]
fn no_exiting_unit_releases_nothing() {
    let mut h = Mock::default();
    h.building.exit.id = u32::MAX;
    release_unit(&mut h, 1, 2);
    assert!(h.building.unloaded.is_none());
}

fn airfield(mut h: Mock) -> Mock {
    h.building.exit = Exit { id: 12, traffic: 1, ..Default::default() };
    h.building.passengers.push((70, Passenger { id: 12, ..Default::default() }));
    h
}
#[test]
fn a_release_uses_the_passenger_frame_and_the_projected_height() {
    let mut h = airfield(Mock::default());
    h.weapon_count = Some(1);
    h.building.exit.traffic = 0;
    release_unit(&mut h, 1, 2);
    assert_eq!(h.building.scale, Some((70, 2.75)));
    assert_eq!(h.tag_reads, [2]);
    assert_eq!(h.planet_units, [70]);
    assert_eq!(h.building.unloaded, Some((2, 12, [4.0, 5.0, 2.75])));
}

#[test]
fn a_released_unit_without_goals_goes_back_in() {
    let mut h = airfield(Mock::default());
    release_unit(&mut h, 1, 2);
    assert_eq!(h.building.returned, Some((2, 70)));
    assert_eq!(h.edits.last(), Some(&(h.log.len(), 2, UnitEdit::ExitingUnit(-1))));
    assert!(h.building.home.is_none());
}

#[test]
fn a_released_unit_copies_its_own_queue_and_takes_off() {
    let mut h = airfield(Mock::default());
    h.copied_goal = 88;
    h.building.exit.facing = 1;
    h.building.queues.insert((70, 1), vec![42, 43]);
    release_unit(&mut h, 1, 2);
    assert_eq!(h.orientation(70).yaw, std::f32::consts::PI);
    assert_eq!(h.goals_queued, [(70, 88), (70, 88)]);
    assert_eq!(h.start_actions, [(70, ACTION_TAKEOFF)]);
    assert_eq!(h.building.home, Some((70, 2, h.action_at)));
}

#[test]
fn a_paratrooper_rally_drops_where_the_last_tile_is_free() {
    let mut h = airfield(Mock::default().with_first_goal(5).with_tile(9));
    h.forced_move = 55;
    h.building.passengers[0].1 = Passenger {
        id: 12,
        human: true,
        category: CATEGORY_AIRPLANE,
        family: FAMILY_BOMBER,
        paratrooper: true,
        ..Default::default()
    };
    h.building.queues.insert((2, 4), vec![40, 41]);
    release_unit(&mut h, 1, 2);
    assert_eq!(h.goals_queued, [(70, 55), (70, 66)]);
    assert_eq!(h.building.drop, Some((70, [0, 0])));
}

#[test]
fn an_airport_faces_its_quarter() {
    let mut h = Mock::default().unit_type(UNIT_TYPE_AIRPORT);
    h.building.quarter = 2;
    unit_created(&mut h, 1, 2);
    assert_eq!(h.building.built, Some(2));
    assert!(h.edited(2, UnitEdit::ResourceFrom(1)));
    assert!(h.edited(2, UnitEdit::Facing(2)));
    assert!(h.edits.iter().any(|(_, unit, edit)| *unit == 2 && matches!(edit, UnitEdit::Transform(_))));
    // BaseUnitCreated's statements ran before the resource stock
    assert!(h.edit_at(UnitEdit::HealDelayFrom(1)) <= h.edit_at(UnitEdit::ResourceFrom(1)));
}

#[test]
fn a_disabled_armed_building_skips_its_tick() {
    let mut h = Mock::default().with_life(&[true]);
    h.building.disabled = true;
    update_armed(&mut h, 1, 2);
    assert!(h.ticks.is_empty());
}

#[test]
fn an_armed_building_ticks_and_rots() {
    let mut h = Mock::default().physics().with_command(ACTION_UNIT_ROTTING);
    update_armed(&mut h, 1, 2);
    assert!(h.building.turned);
    assert_eq!(
        h.ticks,
        [
            TickCall::Physics(1, 2),
            TickCall::Orbitals(2),
            TickCall::Camouflage(1, 2),
            TickCall::CombatTimers(2),
            TickCall::Rot(2)
        ]
    );
    assert!(h.timers_at <= h.command_reads[0].1);
}

#[test]
fn a_converting_temple_keeps_its_conversion_effects() {
    let mut h = Mock::default().with_command(ACTION_CONVERT_ENEMY_UNIT);
    assert!(priest_update(&mut h, 1, 2));
    assert_eq!(h.building.power, Some((1, 2)));
    assert!(h.building.ended.is_none());
    let mut h = Mock::default();
    h.building.converting = true;
    assert!(!priest_update(&mut h, 1, 2));
    assert!(h.edited(2, UnitEdit::ClearConversionStart));
    assert_eq!(h.building.ended, Some((1, 2)));
}

#[test]
fn buildings_sit_just_above_the_ground_and_docks_on_the_water() {
    let mut m = GeTransformation::IDENTITY.m;
    m[2][3] = 2.0;
    let mut h = Mock::default().complex(1);
    create_unit_at(&mut h, 1, m, 3, false, 0);
    // the transformation BaseCreateUnitAt levels: its z read into the levelling
    assert_eq!(h.levels[0], 2.0 + BUILDING_LIFT);
    let mut h = Mock::default().unit_type(UNIT_TYPE_DOCK).complex(1);
    create_unit_at(&mut h, 1, m, 3, false, 0);
    assert_eq!(h.levels[0], 0.0);
}

#[test]
fn an_off_map_building_gets_the_sentinel() {
    let mut h = Mock::default().complex(1);
    create_unit(&mut h, 1, 3, 4, 1, false, 0);
    assert!(h.projections.is_empty());
}

#[test]
fn a_mine_ties_to_the_first_resource_it_can_gather() {
    let mut h = Mock::default().tile_size(2).allocating(50).with_tile(9).units_at(9, &[77, 78]);
    let mine = mining_create_unit_at(&mut h, 1, GeTransformation::IDENTITY.m, 2, false, 0);
    assert_eq!(mine, 50);
    assert_eq!(h.building.mine, Some((50, 77)));
}

#[test]
fn an_airport_ring_runs_along_its_runway() {
    let mut h = Mock::default().unit_type(UNIT_TYPE_AIRPORT);
    h.building.runway = ([10, 20], 3);
    let mut tiles = vec![[1, 1]];
    surrounding_tiles(&mut h, 1, 2, &mut tiles, 1, false);
    assert!(tiles.is_empty());
    assert_eq!(h.building.rings, [(1, [10, 20, 3, 12], false)]);
    let mut h = Mock::default();
    surrounding_tiles(&mut h, 1, 2, &mut tiles, 1, true);
    assert_eq!(h.building.base, Some(((1, 2), 1, true)));
}

#[test]
fn wall_pieces_name_their_parts() {
    let parts: Vec<(i64, bool)> = (0..9).map(wall_piece_part).collect();
    assert_eq!(
        parts,
        [(3, true), (0, false), (0, true), (3, false), (1, false), (2, false), (1, true), (1, false), (2, true)]
    );
}
