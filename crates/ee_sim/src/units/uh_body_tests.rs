use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Trace {
    ActionChanged,
    AddBuildTarget,
    AddPatrolGroup,
    CActionChanged,
    CStartAction,
    CanCastAt,
    CanGarrison,
    ClearReload,
    ClosestTile,
    Complex,
    CreateAt,
    CreateBuilding,
    CurrentPlayerId,
    DeleteGoal,
    FindFreeFarm,
    FullPower,
    GoalClone,
    GoalKind,
    GoalPatrolGroup,
    GoalState,
    GroundPoint,
    HasTileNode,
    IsEpoch,
    IsTransport,
    LoadGoal,
    LoadUnitTile,
    LoadValid,
    MapHeight,
    MapTile,
    MaxVelocity,
    NearestFootprint,
    NewLoad,
    NodeBundeswehr,
    NodeHero,
    NodeKind,
    NodeMakesUnit,
    ObjectId,
    OrderRepair,
    PlaySound,
    PlayerId,
    SetGoal,
    SetShiftQueued,
    StartAction,
    StatsCreationSound,
    TechClass,
    TechNode,
    TileHeight,
    TownPatrolPoint,
    UnitBlocks,
    UpgradeCreationSound,
    X,
    Y,
}

/// A recording host: each statement asked (op, a, b, c, d); its answer from `answers` keyed by (op, a, b, c) (0
/// else). Float answers are kept separately.
#[derive(Default)]
struct Mock {
    rings: Vec<i32>,
    load_tile: [i32; 2],
    farm_limit: Option<usize>,
    created: Option<[[f32; 4]; 4]>,
    log: Vec<(Trace, u64, u64, i64, i64)>,
    answers: BTreeMap<(Trace, u64, u64, i64), i64>,
    floats: BTreeMap<Trace, f32>,
    rust: Vec<&'static str>,
    keys: BTreeMap<u64, FarmKey>,
    loads: Vec<(u8, u64, Vec<u64>, bool)>,
}

impl Mock {
    fn record(&mut self, op: Trace, a: u64, b: u64, c: i64, d: i64) -> i64 {
        self.log.push((op, a, b, c, d));
        self.answers.get(&(op, a, b, c)).copied().unwrap_or_default()
    }
    fn answer(mut self, op: Trace, a: u64, b: u64, c: i64, v: i64) -> Self {
        self.answers.insert((op, a, b, c), v);
        self
    }
    fn float(mut self, op: Trace, v: f32) -> Self {
        self.floats.insert(op, v);
        self
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
    fn asked(&self, op: Trace) -> Vec<(Trace, u64, u64, i64, i64)> {
        self.log.iter().filter(|e| e.0 == op).copied().collect()
    }
}

impl UhHost for Mock {
    fn technology_calamity(
        &mut self,
        player: u64,
        technology: i32,
    ) -> Option<crate::tech::calamity_class::ClassSnapshot> {
        let node = self.tech_node(player, i64::from(technology));
        if node == 0 {
            return None;
        }
        self.rust.push("node_calamity");
        (node == 50).then_some(crate::tech::calamity_class::ClassSnapshot {
            handle: 51,
            kind: 6,
            cast_by_all: true,
            ..Default::default()
        })
    }
    fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
        if tile == 60 {
            vec![61, 63]
        } else {
            Vec::new()
        }
    }
    fn mesh_height(&mut self, _point: [f32; 2]) -> f32 {
        self.floats[&Trace::MapHeight]
    }
    fn closest_tile(&mut self, [x, y]: [i32; 2]) -> (u64, i32, i32) {
        let tile = self.record(Trace::ClosestTile, 0, 0, x.into(), y.into());
        (tile as u64, self.answers[&(Trace::X, 0, 0, 0)] as i32, self.answers[&(Trace::Y, 0, 0, 0)] as i32)
    }
    fn nearest_footprint(&mut self, first: u32, other: u64, [x, y]: [i32; 2]) -> [i32; 2] {
        self.record(Trace::NearestFootprint, first.into(), other, x.into(), y.into());
        [self.answers[&(Trace::X, 0, 0, 0)] as i32, self.answers[&(Trace::Y, 0, 0, 0)] as i32]
    }
    fn ground_point(&mut self, [x, y]: [f32; 2]) -> [f32; 3] {
        self.log.push((Trace::GroundPoint, 0, 0, 0, 0));
        [x + 1., y + 2., 7.]
    }
    fn create_at(&mut self, unit_type: i32, player: i32, transform: [[f32; 4]; 4]) -> u64 {
        self.created = Some(transform);
        self.record(Trace::CreateAt, 0, 0, unit_type.into(), player.into()) as u64
    }
    fn pg_new(&mut self, player: u64) -> (u64, u32) {
        self.rust.push("new");
        (70, self.record(Trace::PlayerId, player, 0, 0, 0) as u32)
    }
    fn pg_add_point(&mut self, _group: u64, _x: f32, _y: f32, _player: u32) {
        self.rust.push("add");
    }
    fn pg_dereference(&mut self, _group: u64) {
        self.rust.push("deref");
    }
    fn plan_wall(&mut self, _start: (f32, f32), _end: (f32, f32), class: u64, player: u64) -> Vec<u64> {
        self.rust.push("plan");
        vec![class, player, class]
    }
    fn farm_drop_sites(&mut self, _farm: u64) -> (bool, Vec<u64>) {
        self.rust.push("sites");
        (true, vec![12, 8, 12])
    }
    fn farm_key(&mut self, unit: u64) -> FarmKey {
        self.keys.get(&unit).copied().unwrap_or_default()
    }
    fn new_load(&mut self, kind: u8, container: u64, units: &mut Vec<u64>, arg: bool) -> u64 {
        self.loads.push((kind, container, units.clone(), arg));
        *self.answers.get(&(Trace::NewLoad, container, 0, 0)).unwrap_or(&0) as u64
    }
    fn add_load_units(&mut self, _goal: u64, _units: &[u64]) {
        self.rust.push("add_load");
    }
    fn filter_loadable(&mut self, _transport: u64, units: &mut Vec<u64>, rejected: &mut Vec<u64>) {
        // the mock rejects the odd handles
        rejected.extend(units.iter().copied().filter(|u| u % 2 == 1));
        units.retain(|u| u % 2 == 0);
    }
}

#[test]
fn the_town_patrol_point_is_the_routes_nearest() {
    let mut h = Mock::default().answer(Trace::TownPatrolPoint, 5, 40, 0, 77);
    assert_eq!(town_patrol_point(&mut h, 5, 40), Some(77));
    let mut h = Mock::default();
    assert_eq!(town_patrol_point(&mut h, 5, 0), None);
}

#[test]
fn orders_run_their_statements_in_order() {
    let mut h = Mock::default();
    unit_order_repair(&mut h, 1, 2);
    assert_eq!(h.ops(), vec![Trace::OrderRepair, Trace::StartAction, Trace::ActionChanged]);
    assert_eq!(h.log[1].3, 5000);
    let mut h = Mock::default();
    unit_add_build_target(&mut h, 1, 2);
    assert_eq!(h.ops(), vec![Trace::AddBuildTarget, Trace::SetShiftQueued]);
    let mut h = Mock::default();
    patrol_new_lone(&mut h, 9, 1.0, 2.0);
    assert_eq!(h.rust, vec!["new", "add", "deref"]);
    assert_eq!(h.asked(Trace::AddPatrolGroup), vec![(Trace::AddPatrolGroup, 9, 70, 0, 0)]);
}

#[test]
fn a_point_off_the_map_goes_to_the_closest_tile() {
    // (-0.7, 2.5): tile (0, 2) missing; the closest is (1, 2) at height -1
    let mut h = Mock::default()
        .answer(Trace::ClosestTile, 0, 0, 0, 50)
        .answer(Trace::X, 0, 0, 0, 1)
        .answer(Trace::Y, 0, 0, 0, 2)
        .float(Trace::TileHeight, -1.0);
    assert_eq!(path_to_point(&mut h, 3, -0.7, 2.5), (1.5, 2.5, 0.0));
    let first = h.asked(Trace::MapTile)[0];
    assert_eq!((first.3, first.4), (0, 2));
}

#[test]
fn a_blocking_building_moves_the_point_to_its_footprint() {
    let mut h = Mock::default()
        .answer(Trace::MapTile, 0, 0, 4, 60)
        .answer(Trace::UnitBlocks, 3, 61, 0, 1)
        .answer(Trace::X, 0, 0, 0, 6)
        .answer(Trace::Y, 0, 0, 0, 7)
        .answer(Trace::MapTile, 0, 0, 6, 62)
        .float(Trace::TileHeight, 2.0);
    assert_eq!(path_to_point(&mut h, 3, 4.2, 5.9), (6.5, 7.5, 2.0));
    assert_eq!(h.asked(Trace::UnitBlocks).len(), 1);
    let footprint = h.asked(Trace::NearestFootprint)[0];
    assert_eq!((footprint.3, footprint.4), (4, 5));
}

#[test]
fn farms_lists_and_sorting() {
    let mut h = Mock::default().answer(Trace::Complex, 8, 0, 0, 80).answer(Trace::FindFreeFarm, 0, 80, 0, 81).answer(
        Trace::ObjectId,
        0,
        81,
        0,
        9,
    );
    // the mock finds the same farm forever: stop it after two
    let mut out = Vec::new();
    h.farm_limit = Some(2);
    free_farms(&mut h, 8, &mut out);
    assert_eq!(out, vec![9, 9]);
    assert_eq!(h.rings, [1, 2, 3]);
    // an unknown farm leaves the order
    let mut h = Mock::default().answer(Trace::Complex, 1, 0, 0, 10);
    let mut farms = [1, 2];
    sort_farms(&mut h, &mut farms, 0, 0, true);
    assert_eq!(farms, [1, 2]);
    assert!(h.asked(Trace::ObjectId).is_empty());
    // the farther first (greater): farm 2's tile is farther from (3, 4)
    let mut h = Mock::default()
        .answer(Trace::Complex, 1, 0, 0, 10)
        .answer(Trace::Complex, 2, 0, 0, 20)
        .answer(Trace::ObjectId, 0, 10, 0, 1)
        .answer(Trace::ObjectId, 0, 20, 0, 2);
    h.keys.insert(10, FarmKey { tile_x: 3, tile_y: 5, ..Default::default() });
    h.keys.insert(20, FarmKey { tile_x: 9, tile_y: 9, ..Default::default() });
    sort_farms(&mut h, &mut farms, 3, 4, true);
    assert_eq!(farms, [2, 1]);
    sort_farms(&mut h, &mut farms, 3, 4, false);
    assert_eq!(farms, [1, 2]);
}

fn key(built: bool, paid: bool, x: i32, y: i32) -> FarmKey {
    FarmKey { built, paid, tile_x: x, tile_y: y }
}

/// The C++ comparators as they were written (EETileDistanceLess's, EEFarmDistanceGreater's).
fn less_cpp(a: &FarmKey, b: &FarmKey) -> bool {
    let d = |k| distance_squared(0, 0, k);
    if a.built {
        if !b.built {
            return true;
        }
        return d(a) < d(b);
    }
    if b.built {
        return false;
    }
    if a.paid {
        if !b.paid {
            return true;
        }
        return d(a) < d(b);
    }
    if b.paid {
        return false;
    }
    d(a) < d(b)
}
fn greater_cpp(a: &FarmKey, b: &FarmKey) -> bool {
    let d = |k| distance_squared(0, 0, k);
    if a.built {
        if b.built {
            d(a) > d(b)
        } else {
            false
        }
    } else if b.built {
        true
    } else if a.paid {
        if b.paid {
            d(a) > d(b)
        } else {
            false
        }
    } else if b.paid {
        true
    } else {
        d(a) > d(b)
    }
}

#[test]
fn the_farm_orders_are_the_comparators() {
    let mut keys = Vec::new();
    for built in [false, true] {
        for paid in [false, true] {
            for (x, y) in [(0, 0), (1, 2), (3, 0), (2, 1)] {
                keys.push(key(built, paid, x, y));
            }
        }
    }
    for a in &keys {
        for b in &keys {
            assert_eq!(farm_order(0, 0, a, b, false), less_cpp(a, b), "{a:?} {b:?}");
            assert_eq!(farm_order(0, 0, a, b, true), greater_cpp(a, b), "{a:?} {b:?}");
        }
    }
    assert_eq!(distance_squared(5, 7, &key(false, false, 2, 3)), 25);
}

#[test]
fn drop_sites_use_a_list_of_their_own() {
    let mut h = Mock::default().answer(Trace::ObjectId, 0, 12, 0, 33).answer(Trace::ObjectId, 0, 8, 0, 99).answer(
        Trace::TechClass,
        72,
        0,
        9,
        51,
    );
    let pieces = wall_plan(&mut h, 72, 9, (0., 0.), (1., 1.));
    let mut out = vec![5];
    assert!(farm_drop_sites(&mut h, 4, &mut out));
    assert_eq!(out, [33, 99, 33]);
    assert_eq!(pieces, [51, 72, 51]);
    assert_eq!(h.rust, ["plan", "sites"]);
}

#[test]
fn the_garrison_rally_load() {
    let mut h = Mock::default().answer(Trace::Complex, 6, 0, 0, 66).answer(Trace::NewLoad, 66, 0, 0, 60);
    assert_eq!(garrison_rally_load(&mut h, 6), 0);
    assert_eq!(*h.ops().last().unwrap(), Trace::DeleteGoal);
    assert_eq!(h.loads, vec![(GOAL_LOAD_GARRISON, 66, vec![], true)]);
    let mut h = Mock::default()
        .answer(Trace::Complex, 6, 0, 0, 66)
        .answer(Trace::NewLoad, 66, 0, 0, 60)
        .answer(Trace::LoadValid, 0, 60, 0, 1)
        .answer(Trace::GoalClone, 0, 60, 0, 61);
    assert_eq!(garrison_rally_load(&mut h, 6), 61);
    assert_eq!(h.asked(Trace::CStartAction)[0].3, ACTION_PICKED_UP_LOADABLE_UNITS);
}

#[test]
fn load_goals_traits_and_research() {
    let mut h = Mock::default().answer(Trace::GoalState, 3, 0, 0, 30).answer(Trace::GoalKind, 0, 30, 0, 4);
    assert_eq!(unit_load_goal(&mut h, 3, GOAL_LOAD_GARRISON), 0);
    let mut h = Mock::default().answer(Trace::IsTransport, 3, 0, 0, 1).float(Trace::MaxVelocity, 1.0);
    assert_eq!(unit_load_traits(&mut h, 3), EE_UNITS_LOAD_TRANSPORT | EE_UNITS_LOAD_MOVES);
    let mut h = Mock::default().answer(Trace::TechNode, 9, 0, 2, 50).answer(Trace::NodeKind, 0, 50, 0, 3).answer(
        Trace::IsEpoch,
        0,
        0,
        2,
        1,
    );
    assert_eq!(research_node(&mut h, 9, 2), (EE_UNITS_RESEARCH_FOUND | EE_UNITS_RESEARCH_EPOCH, 3));
    let mut h = Mock::default()
        .answer(Trace::Complex, 4, 0, 0, 40)
        .answer(Trace::Complex, 5, 0, 0, 51)
        .answer(Trace::ObjectId, 0, 40, 0, 4)
        .answer(Trace::ObjectId, 0, 51, 0, 5);
    assert_eq!(transport_filter(&mut h, 1, &[4, 5]), (vec![4], vec![5]));
    assert_eq!(load_goal_new(&mut h, 3, 4, &[5, 4], false), 0);
    assert_eq!(h.loads, vec![(3, 40, vec![51, 40], false)]);
}

#[test]
fn the_cheats_units() {
    let mut h = Mock::default()
        .answer(Trace::CreateAt, 0, 0, 7, 40)
        .answer(Trace::HasTileNode, 0, 40, 0, 1)
        .answer(Trace::UpgradeCreationSound, 0, 0, 7, 41)
        .answer(Trace::CurrentPlayerId, 0, 0, 0, 2);
    hack_create_unit(&mut h, 7, 1.0, 2.0, 2);
    let mut expected = ee_base::math::types::GeTransformation::default();
    expected.set_orientation(ee_base::math::transform::RotationOrder::Ypr, std::f32::consts::PI, 0., 0.);
    expected.m[0][3] = 2.;
    expected.m[1][3] = 4.;
    expected.m[2][3] = 7.;
    assert_eq!(h.created, Some(expected.m));
    assert_eq!(
        h.ops(),
        vec![
            Trace::GroundPoint,
            Trace::CreateAt,
            Trace::HasTileNode,
            Trace::ClearReload,
            Trace::FullPower,
            Trace::UpgradeCreationSound,
            Trace::CurrentPlayerId,
            Trace::PlaySound,
        ]
    );
    let mut h = Mock::default().answer(Trace::CurrentPlayerId, 0, 0, 0, 1);
    hack_create_building(&mut h, 7, 3, 4, 2, |_| panic!("unplaced building completed"));
    assert_eq!(h.asked(Trace::CreateBuilding), vec![(Trace::CreateBuilding, 7, 2, 3, 4)]);
    assert!(h.asked(Trace::StatsCreationSound).is_empty());
}

#[test]
fn cheat_completes_the_placed_building() {
    let mut h = Mock::default().answer(Trace::CreateBuilding, 7, 2, 3, 42).answer(Trace::HasTileNode, 0, 42, 0, 1);
    let mut completed = None;
    hack_create_building(&mut h, 7, 3, 4, 2, |unit| completed = Some(unit));
    assert_eq!(completed, Some(42));
}

#[test]
fn calamities_and_ghosts() {
    let mut h = Mock::default().answer(Trace::TechNode, 9, 0, 3, 50);
    assert_eq!(calamity_of(&mut h, 9, 4), (0, 0, false));
    assert!(h.rust.is_empty());
    assert_eq!(calamity_of(&mut h, 9, 3), (51, 6, true));
    assert_eq!(h.rust, ["node_calamity"]);
    let mut h = Mock::default();
    calamity_can_cast_at(&mut h, 51, 1, -1, 2, NONE);
    let cast = h.asked(Trace::CanCastAt)[0];
    assert_eq!((cast.3 as u32 as i32, (cast.3 >> 32) as i32, cast.4), (-1, 2, i64::from(NONE)));
    assert_eq!(map_height(&mut Mock::default().float(Trace::MapHeight, 3.5), 1.0, 2.0), 3.5);
}

#[test]
fn ghost_requires_a_live_image_of_this_unit_on_its_current_tile() {
    let mut w = crate::World::new();
    let mut map = Box::new(crate::world::map::Map::new(1.0));
    map.rts.mSize = 1;
    map.rts.mU19561C = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    let (index, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(0, 0, Some(index));
    let id = w.register_doppelganger(Default::default());
    map.tile_mut(0, 0).unwrap().add_doppelganger(id);
    w.install_map(map);
    let (key, handle) = w.units_mut().insert(Box::new(crate::world::unit::Unit::new(false)), false);
    let handle = handle as usize;
    assert!(!unit_ghost_seen(&w, handle));
    w.units_mut().get_mut(key).unwrap().rts.mTile = Some(crate::ids::TilePos::new(0, 0));
    assert!(!unit_ghost_seen(&w, handle));
    w.doppelganger_mut(id).unwrap().base.mUnit = crate::units::player_objects::UnitPtrHandle::from_raw(handle);
    assert!(unit_ghost_seen(&w, handle));
    w.remove_doppelganger(id);
    assert!(!unit_ghost_seen(&w, handle));
}

impl UnitProperties for Mock {
    fn map_tile(&mut self, x: i64, y: i64) -> u64 {
        self.record(Trace::MapTile, 0, 0, x, y) as u64
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        self.record(Trace::TileHeight, 0, tile, 0, 0);
        self.floats.get(&Trace::TileHeight).copied().unwrap_or_default()
    }
    fn object_id(&mut self, unit: u64) -> u32 {
        self.record(Trace::ObjectId, 0, unit, 0, 0) as u32
    }
    fn set_shift_queued(&mut self, unit: u32) {
        self.record(Trace::SetShiftQueued, unit as u64, 0, 0, 0);
    }
    fn player_id(&mut self, player: u64) -> u32 {
        self.record(Trace::PlayerId, player, 0, 0, 0) as u32
    }
    fn resolve_unit(&mut self, unit: u32) -> u64 {
        self.record(Trace::Complex, unit as u64, 0, 0, 0) as u64
    }
    fn max_velocity(&mut self, unit: u32) -> f32 {
        self.record(Trace::MaxVelocity, unit as u64, 0, 0, 0);
        self.floats.get(&Trace::MaxVelocity).copied().unwrap_or_default()
    }
    fn goal_state(&mut self, unit: u32) -> u64 {
        self.record(Trace::GoalState, unit as u64, 0, 0, 0) as u64
    }
    fn goal_kind(&mut self, goal: u64) -> u8 {
        self.record(Trace::GoalKind, 0, goal, 0, 0) as u8
    }
    fn has_tile_node(&mut self, unit: u64) -> bool {
        self.record(Trace::HasTileNode, 0, unit, 0, 0) != 0
    }
    fn can_garrison(&mut self, unit: u32) -> bool {
        self.record(Trace::CanGarrison, unit as u64, 0, 0, 0) != 0
    }
}

impl ResearchQueries for Mock {
    fn tech_class(&mut self, player: u64, technology: i64) -> u64 {
        self.record(Trace::TechClass, player, 0, technology, 0) as u64
    }
    fn tech_node(&mut self, player: u64, technology: i64) -> u64 {
        self.record(Trace::TechNode, player, 0, technology, 0) as u64
    }
    fn research_properties(&mut self, player: u64, technology: i32) -> Option<ResearchProperties> {
        let node = self.tech_node(player, i64::from(technology));
        (node != 0).then(|| ResearchProperties {
            kind: self.record(Trace::NodeKind, 0, node, 0, 0) as i32,
            hero: self.record(Trace::NodeHero, 0, node, 0, 0) != 0,
            bundeswehr: self.record(Trace::NodeBundeswehr, 0, node, 0, 0) != 0,
            makes_unit: self.record(Trace::NodeMakesUnit, 0, node, 0, 0) != 0,
        })
    }
}

impl UnitOrders for Mock {
    fn start_linked_action(&mut self, id: u32, action: i64) {
        self.record(Trace::StartAction, id as u64, 0, action, 0);
    }
    fn linked_action_changed(&mut self, id: u32) {
        self.record(Trace::ActionChanged, id as u64, 0, 0, 0);
    }
    fn start_unit_action(&mut self, id: u32, action: i64) {
        self.record(Trace::CStartAction, id as u64, 0, action, 0);
    }
    fn unit_action_changed(&mut self, id: u32) {
        self.record(Trace::CActionChanged, id as u64, 0, 0, 0);
    }
    fn create_building(&mut self, kind: i32, player: i32, tile: [i32; 2]) -> u64 {
        self.record(Trace::CreateBuilding, kind as u64, player as u64, i64::from(tile[0]), i64::from(tile[1])) as u64
    }
    fn is_transport(&mut self, id: u32) -> bool {
        self.record(Trace::IsTransport, id as u64, 0, 0, 0) != 0
    }
    fn add_build_target(&mut self, id: u32, target: u32) {
        self.record(Trace::AddBuildTarget, id as u64, target as u64, 0, 0);
    }
    fn order_repair(&mut self, id: u32, target: u32) {
        self.record(Trace::OrderRepair, id as u64, target as u64, 0, 0);
    }
    fn set_goal(&mut self, id: u32, goal: u64) {
        self.record(Trace::SetGoal, id as u64, goal, 0, 0);
    }
    fn is_epoch(&mut self, tech: i64) -> bool {
        self.record(Trace::IsEpoch, 0, 0, tech, 0) != 0
    }
    fn load_valid(&mut self, goal: u64) -> bool {
        self.record(Trace::LoadValid, 0, goal, 0, 0) != 0
    }
    fn nearest_town_point(&mut self, unit: u32, town: u64) -> Option<u32> {
        let point = self.record(Trace::TownPatrolPoint, unit.into(), town, 0, 0);
        (point != 0).then_some(point as u32)
    }
    fn add_patrol_group(&mut self, player: u64, group: u64) {
        self.record(Trace::AddPatrolGroup, player, group, 0, 0);
    }
    fn load_goal(&mut self, id: u32) -> u64 {
        self.record(Trace::LoadGoal, id as u64, 0, 0, 0) as u64
    }
    fn delete_goal(&mut self, goal: u64) {
        self.record(Trace::DeleteGoal, 0, goal, 0, 0);
    }
    fn goal_clone(&mut self, goal: u64) -> u64 {
        self.record(Trace::GoalClone, 0, goal, 0, 0) as u64
    }
    fn load_tile(&mut self, goal: u64) -> [i32; 2] {
        self.record(Trace::LoadUnitTile, 0, goal, 0, 0);
        self.load_tile
    }
    fn find_free_farm(&mut self, unit: u64, ring: &mut i32) -> u64 {
        self.rings.push(*ring);
        if let Some(left) = &mut self.farm_limit {
            if *left == 0 {
                return 0;
            }
            *left -= 1;
        }
        *ring += 1;
        self.record(Trace::FindFreeFarm, 0, unit, 0, 0) as u64
    }
    fn goal_patrol_group(&mut self, goal: u64) -> u64 {
        self.record(Trace::GoalPatrolGroup, 0, goal, 0, 0) as u64
    }
    fn unit_blocks(&mut self, first: u32, other: u64) -> bool {
        self.record(Trace::UnitBlocks, first as u64, other, 0, 0) != 0
    }
}

impl PlacementServices for Mock {
    fn finish_placement(&mut self, source: Creation, player: i64) {
        let upgrade = match source {
            Creation::Unit { kind, handle } => {
                if self.has_tile_node(handle) {
                    self.record(Trace::ClearReload, 0, handle, 0, 0);
                    self.record(Trace::FullPower, 0, handle, 0, 0);
                }
                self.record(Trace::UpgradeCreationSound, 0, 0, i64::from(kind), player) as u64
            }
            Creation::Building(_) => 0,
        };
        if player != i64::from(self.record(Trace::CurrentPlayerId, 0, 0, 0, 0) as u32) {
            return;
        }
        let sound = match source {
            Creation::Unit { .. } => upgrade,
            Creation::Building(unit) => self.record(Trace::StatsCreationSound, 0, unit, 0, 0) as u64,
        };
        if sound != 0 {
            self.record(Trace::PlaySound, 0, sound, 0, 0);
        }
    }
    fn can_cast_at(&mut self, unit: u32, class: u64, point: [i32; 2], target: u32) -> i32 {
        self.record(
            Trace::CanCastAt,
            unit.into(),
            class,
            i64::from(point[0] as u32) | (i64::from(point[1] as u32) << 32),
            target.into(),
        ) as i32
    }
}

#[test]
fn load_goal_reads_the_tile_before_checking_validity() {
    let mut h = Mock { load_tile: [-7, 14], ..Mock::default() }.answer(Trace::LoadValid, 0, 12, 0, 1);
    assert_eq!(load_goal_fields(&mut h, 12), (true, -7, 14));
    assert_eq!(h.ops(), [Trace::LoadUnitTile, Trace::LoadValid]);
}

#[test]
fn research_uses_the_registered_nodes_own_class() {
    let mut world = crate::World::new();
    use crate::units::player::PlayerQuery;
    assert!(ResearchOptions(1).read(&world, 0).is_none());
    let node = world.tech_mut().new_node(false);
    assert!(!ResearchProperties::from_node(&world, node).hero);
    let data = world.tech_mut().new_data();
    world.tech_mut().fields_mut(node).mData = Some(data);
    let fields = &mut world.tech_mut().data_mut(data).unwrap().fields;
    fields.mUnitClass = 7;
    fields.mMakesUnit = true;
    fields.mKind = 4;
    let mut class = crate::world::UnitClass::new();
    class.fields.mAIKind = crate::unit_ids::EEUnitAIKind::kAIKindHero as u32;
    world.unit_classes_mut().insert(crate::ids::ClassId::new(7), class);
    let props = ResearchProperties::from_node(&world, node);
    assert!(props.hero && props.makes_unit);
    assert_eq!(props.kind, 4);
    world.tech_mut().data_mut(data).unwrap().fields.mUnitClass = 0;
    assert!(!ResearchProperties::from_node(&world, node).hero);
}

#[test]
fn farm_lookup_uses_the_complex_owners_id_and_rejects_reused_slots() {
    use crate::world::{Unit, UnitClass};
    let mut world = crate::World::new();
    let mut farm = Box::new(Unit::new(true));
    farm.rts.mUnitID = 27;
    let (id, _) = world.units_mut().insert(farm, false);
    let mut part = Box::new(Unit::new(false));
    part.rts.mUnitID = 7;
    part.unit.mComplexUnit = Some(id);
    let class = crate::ids::ClassId::new(12);
    part.unit.mUnitClass = Some(class);
    let (_, handle) = world.units_mut().insert(part, false);
    assert_eq!(farm_id(&world, handle), NONE);
    world.unit_classes_mut().insert(class, UnitClass::new());
    assert_eq!(farm_id(&world, handle), NONE);
    let mut fields = UnitClass::new();
    fields.fields.mUnitType = UNIT_TYPE_FARM;
    world.unit_classes_mut().insert(class, fields);
    assert_eq!(farm_id(&world, handle), 27);
    world.units_mut().remove(id);
    world.units_mut().insert(Box::new(Unit::new(true)), false);
    assert_eq!(farm_id(&world, handle), NONE);
}

#[test]
fn resource_delivery_checks_the_load_only_for_non_farm_orders() {
    let mut w = crate::World::new();
    let (carrier_id, carrier) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (site_id, site) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    w.units_mut().get_mut(carrier_id).unwrap().unit.mResourceType = 7;
    w.units_mut().get_mut(site_id).unwrap().unit.mResourceType = 7;
    assert!(accepts_delivery(&w, carrier, site, None));
    assert!(!accepts_delivery(&w, carrier, site, Some(9)));
    let load = |w: &mut crate::World, resource_amount| {
        w.with_unit_store_ctx(|store, _| {
            store.insert(crate::units::store::EeUnitRecord {
                id: 9,
                object: carrier,
                resource_amount,
                ..Default::default()
            });
        })
    };
    load(&mut w, 0);
    assert!(!accepts_delivery(&w, carrier, site, Some(9)));
    load(&mut w, 1);
    assert!(accepts_delivery(&w, carrier, site, Some(9)));
    w.units_mut().get_mut(site_id).unwrap().unit.mResourceType = 6;
    assert!(!accepts_delivery(&w, carrier, site, Some(9)));
    w.units_mut().get_mut(site_id).unwrap().unit.mResourceType = 1;
    assert!(accepts_delivery(&w, carrier, site, Some(9)));
    assert!(!accepts_delivery(&w, 0, site, None));
    assert!(!accepts_delivery(&w, carrier, 0, None));
}

#[test]
fn a_visible_rally_target_uses_the_saved_class_even_while_ids_are_shadowed() {
    use crate::ids::{ClassId, SavedUnitId};
    let mut w = crate::World::new();
    let class = ClassId::new(4);
    w.unit_classes_mut().insert(class, crate::world::UnitClass::new());
    let (_, old) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let mut fresh = Box::new(crate::world::Unit::new(true));
    fresh.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    fresh.unit.mUnitClass = Some(class);
    let (key, _) = w.units_mut().insert(fresh, true);
    w.units_mut().register_saved_id(SavedUnitId::new(42), key);
    assert!(rally_targetable(&w, 42, old, true));
    assert!(!rally_targetable(&w, 42, old, false));
    assert!(!rally_targetable(&w, u32::MAX, old, true));
    w.units_mut().remove(key);
    assert!(!rally_targetable(&w, 42, old, true));
}
