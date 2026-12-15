//! world_save.rs's tests: the running state saved, loaded and put back over a mock world (a unit is `0x100 + id`).

use super::*;
use crate::units::save_prim::Primitive;
use std::collections::{BTreeMap, VecDeque};

fn unit(id: u64) -> u64 {
    0x100 + id
}

/// A forest: its address, its renewal, its tiles.
type Forest = (u64, u32, Vec<(i32, i32)>);

#[derive(Default)]
struct World {
    file: VecDeque<i64>,
    reads: usize,
    fail_read: Option<usize>,
    /// the save's version has every part up to this predicate
    has_upto: Option<SaveFeature>,
    chain: Vec<u64>,
    tile_x: BTreeMap<u64, i32>,
    steps: [Vec<u64>; 3],
    refs: BTreeMap<u64, i64>,
    active: Vec<u64>,
    forests: Vec<Forest>,
    ai: SavedSchedule,
    ai_restore: Option<(usize, SavedSchedule)>,
    tiles: Vec<Vec<u64>>,
    players: Vec<Vec<u64>>,
    buckets: BTreeMap<(u32, usize), u64>,
    ghosts: Vec<u64>,
    after: Vec<Pending>,
    ghost_cleanup_at: Option<usize>,
    destination: Box<crate::World>,
    parts: Vec<(bool, WorldPart)>,
    debug: Vec<String>,
    links: Vec<(u64, u64)>,
}

impl World {
    fn ghost_find(&self, id: u32) -> Option<EeUnitsWorldGhost> {
        self.destination.world_save_ghosts.records.iter().find(|r| r.id == id).copied()
    }
    fn exists(&self, u: u64) -> bool {
        self.chain.contains(&u) || self.players.iter().any(|p| p.contains(&u))
    }
}

impl SaveIo for World {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        use Primitive::*;
        match field {
            WriteU32(v) => self.file.push_back(i64::from(v)),
            WriteI32(v) => self.file.push_back(i64::from(v)),
            WriteF32(v) => self.file.push_back(i64::from(v.to_bits())),
            WriteBool(v) => self.file.push_back(i64::from(v)),
            read => {
                self.reads += 1;
                if self.fail_read == Some(self.reads) {
                    return 2;
                }
                let Some(v) = self.file.pop_front() else { return 2 };
                match read {
                    ReadU32(out) => *out = v as u32,
                    ReadI32(out) => *out = v as i32,
                    ReadF32(out) => *out = f32::from_bits(v as u32),
                    ReadBool(out) => *out = v as u8 != 0,
                    _ => panic!("unexpected world field {read:?}"),
                }
            }
        }
        0
    }
}
impl WorldHost for World {
    fn after_load(&mut self, pending: Pending) {
        self.after.push(pending);
    }
    fn debug(&mut self, text: &str) {
        self.debug.push(text.into());
    }
    fn has(&self, feature: SaveFeature) -> bool {
        Some(feature) <= self.has_upto
    }
    fn load_part(&mut self, part: WorldPart, _areas: bool) -> i32 {
        self.parts.push((true, part));
        0
    }
    fn save_part(&mut self, part: WorldPart) {
        self.parts.push((false, part));
    }
    fn unit_id(&self, u: u64) -> u32 {
        (u - 0x100) as u32
    }
    fn chain(&self) -> Vec<u64> {
        self.chain.clone()
    }
    fn unit(&self, id: u32) -> u64 {
        let u = unit(id.into());
        if self.chain.contains(&u) {
            u
        } else {
            0
        }
    }
    fn in_chain(&self, u: u64) -> bool {
        self.chain.contains(&u)
    }
    fn tile_x(&self, u: u64) -> i32 {
        self.tile_x.get(&u).copied().unwrap_or(0)
    }
    fn link(&mut self, u: u64, prev: u64) {
        self.links.push((u, prev));
    }
    fn complex(&self, id: u32) -> u64 {
        let u = unit(id.into());
        if self.exists(u) {
            u
        } else {
            0
        }
    }
    fn step_list(&self, list: StepList) -> Vec<u64> {
        self.steps[list as usize].clone()
    }
    fn set_step_list(&mut self, list: StepList, order: &[u64]) {
        self.steps[list as usize] = order.to_vec();
    }
    fn drop_step(&mut self, list: StepList, u: u64) {
        *self.refs.entry(u).or_default() -= if list == StepList::Update { 2 } else { 1 };
        if list == StepList::Update {
            self.active.retain(|&x| x != u);
        }
    }
    fn add_step(&mut self, list: StepList, u: u64) {
        *self.refs.entry(u).or_default() += if list == StepList::Update { 2 } else { 1 };
        if list == StepList::Update {
            self.active.push(u);
        }
    }
    fn timers(&self) -> SavedTimers {
        SavedTimers {
            forests: self
                .forests
                .iter()
                .filter(|(id, time, _)| *id != 0 && *time != 0)
                .map(|(_, time, points)| (*time, points.clone()))
                .collect(),
            schedule: self.ai,
        }
    }
    fn forest_at(&self, x: i32, y: i32) -> u64 {
        self.forests.iter().find(|f| f.2.contains(&(x, y))).map_or(0, |f| f.0)
    }
    fn set_renewal(&mut self, id: u64, time: u32) {
        self.forests.iter_mut().find(|f| f.0 == id).unwrap().1 = time;
    }
    fn forest_size(&self, id: u64) -> usize {
        self.forests.iter().find(|f| f.0 == id).map_or(0, |f| f.2.len())
    }
    fn after_load_ai_schedule(&mut self, saved: SavedSchedule) {
        assert!(self.ai_restore.replace((self.after.len(), saved)).is_none());
    }
    fn tile_lists(&self, saved: Option<&[(u32, Vec<u32>)]>) -> TileLists {
        TileLists::snapshot(self.tiles.len() as u32, saved, |i| &self.tiles[i as usize])
    }
    fn set_tile_lists(&mut self, changes: &[(u32, Vec<u64>)]) {
        for (i, units) in changes {
            self.tiles[*i as usize].copy_from_slice(units);
        }
    }
    fn region_order(&self) -> Vec<u32> {
        vec![2, 3, 2, 7, u32::MAX, 5, 0]
    }
    fn restore_region(&mut self, _index: u32, _ids: &[u32]) -> i32 {
        1
    }
    fn ghosts(&self) -> (Vec<u64>, usize) {
        (self.ghosts.clone(), 1)
    }
    fn ghost_fields(&self, u: u64, complex: bool) -> EeUnitsWorldGhost {
        EeUnitsWorldGhost {
            id: self.unit_id(u),
            unit_type: 7,
            player: 2,
            hit_points: 50,
            tile_x: 3,
            tile_y: 4,
            is_built: true,
            resource_type: 1,
            resource_amount: 125,
            placement: [[1.5; 4]; 4],
            is_complex: complex,
        }
    }
    fn install_ghosts(&mut self, records: Vec<EeUnitsWorldGhost>) {
        install_ghost_records(&mut self.destination, records);
        assert!(self.ghost_cleanup_at.replace(self.after.len()).is_none());
    }
    fn player_count(&self) -> u32 {
        self.players.len() as u32
    }
    fn player_unit_ids(&self, p: u32) -> Vec<u32> {
        self.players[p as usize].iter().map(|&handle| self.unit_id(handle)).collect()
    }
    fn restore_player_units(&mut self, p: u32, ids: &[u32]) -> bool {
        let current = &self.players[p as usize];
        let Ok(order) = crate::units::player_roster::restored_order(
            current,
            ids,
            |id| {
                let u = unit(id.into());
                if current.contains(&u) {
                    u
                } else {
                    0
                }
            },
            |u| self.unit_id(u),
        ) else {
            return false;
        };
        if let Some(order) = order {
            self.players[p as usize] = order.units;
            for (bucket, first) in order.heads {
                self.buckets.insert((p, bucket), first);
            }
        }
        true
    }
}

const PART_ORDER: [WorldPart; 11] = [
    WorldPart::PathRunning,
    WorldPart::AreaEffects,
    WorldPart::ExperimentTimers,
    WorldPart::Towns,
    WorldPart::ContinentRegions,
    WorldPart::ResourceState,
    WorldPart::PathSearches,
    WorldPart::ActiveGroups,
    WorldPart::GraphSearches,
    WorldPart::TechAllowed,
    WorldPart::TileTypes,
];
fn sample() -> World {
    let mut w = World {
        has_upto: Some(SaveFeature::TileTypes),
        chain: vec![unit(5), unit(2), unit(9)],
        steps: [vec![unit(2), unit(5)], vec![unit(9)], vec![]],
        forests: vec![(0x900, 1200, vec![(1, 2), (1, 3)]), (0x901, 0, vec![(4, 4)]), (0x902, 3400, vec![(8, -1)])],
        ai: SavedSchedule { next_player: 1, next_time: 4500 },
        tiles: vec![vec![], vec![unit(5), unit(2)], vec![unit(9)], vec![unit(2), 0, unit(9)]],
        players: vec![vec![], vec![unit(2), unit(0x82), unit(5)]],
        ghosts: vec![unit(40), unit(41)],
        ..Default::default()
    };
    w.tile_x = [(unit(5), 1), (unit(2), 1), (unit(9), 3)].into_iter().collect();
    w
}

#[test]
fn the_save_writes_every_part_in_order() {
    let mut w = sample();
    save_live(&mut w);
    let words: Vec<i64> = w.file.iter().copied().collect();
    const NONE: i64 = u32::MAX as i64;
    let f15 = 1.5f32.to_bits() as i64;
    let mut expect = vec![
        3, 5, 2, 9, // the chain
        2, 2, 5, 1, 9, 0, // the stepped lists
        2, 1200, 2, 1, 2, 1, 3, 3400, 1, 8, -1, // the forests with a renewal
        1, 4500, // the schedule
        2, 1, 2, 5, 2, 3, 3, 2, NONE, 9, // the tiles of two units or more
        2, 3, 2, 7, NONE, 5, 0, // the regions' words
        2, // two ghosts, the first complex
        40, 7, 2, 50, 3, 4, 1,
    ];
    expect.extend(std::iter::repeat_n(f15, 16));
    expect.extend([1, 125, 1]);
    expect.extend([41, 7, 2, 50, 3, 4, 0]);
    expect.extend(std::iter::repeat_n(0, 16));
    expect.extend([1, 125, 0]);
    expect.extend([2, 0, 3, 2, 0x82, 5]); // the players' lists
    assert_eq!(words, expect);
    let parts: Vec<_> = w.parts.iter().map(|p| p.1).collect();
    assert_eq!(parts, PART_ORDER[..11]);
}

#[test]
fn a_load_reads_the_parts_and_queues_their_restores_in_order() {
    let mut w = sample();
    save_live(&mut w);
    let mut l = World { file: w.file.clone(), has_upto: Some(SaveFeature::TileTypes), ..Default::default() };
    load_live(&mut l);
    assert!(l.file.is_empty());
    assert_eq!(l.parts.iter().map(|p| p.1).collect::<Vec<_>>(), PART_ORDER[..11]);
    let pending = &l.after;
    assert_eq!(pending.len(), 5);
    assert_eq!(pending[0], Pending::UnitOrder(vec![5, 2, 9], [vec![2, 5], vec![9], vec![]]));
    assert_eq!(pending[1], Pending::Forests(vec![(1200, vec![(1, 2), (1, 3)]), (3400, vec![(8, -1)])]));
    assert_eq!(l.ai_restore, Some((2, SavedSchedule { next_player: 1, next_time: 4500 })));
    assert_eq!(pending[2], Pending::TileOrder(vec![(1, vec![5, 2]), (3, vec![2, u32::MAX, 9])]));
    assert_eq!(pending[3], Pending::RegionOrder(vec![(3, vec![7, u32::MAX]), (5, vec![])]));
    assert_eq!(l.ghost_cleanup_at, Some(4));
    assert_eq!(pending[4], Pending::PlayerUnitOrder(vec![vec![], vec![2, 0x82, 5]]));
    let found = l.ghost_find(41).expect("ghost 41");
    assert!(!found.is_complex && !found.is_built);
    assert_eq!((found.unit_type, found.hit_points, found.resource_amount), (7, 50, 125));
    let found = l.ghost_find(40).expect("ghost 40");
    assert!(found.is_complex && found.is_built && found.placement[3][3] == 1.5);
    assert!(l.ghost_find(42).is_none());
    clear_ghost_records(&mut l.destination);
    assert!(l.ghost_find(40).is_none());
}

#[test]
fn truncated_ghosts_leave_the_destination_and_cleanup_queue_unchanged() {
    let mut old = World::default();
    let mut other = World::default();
    let ghost = EeUnitsWorldGhost { id: 34, ..Default::default() };
    install_ghost_records(&mut old.destination, vec![ghost]);
    old.file = VecDeque::from([1, 79]);
    assert_eq!(load_ghosts(&mut old, true, true), 2);
    assert_eq!(old.ghost_find(34), Some(ghost));
    assert!(old.ghost_cleanup_at.is_none());
    other.file.push_back(0);
    assert_eq!(load_ghosts(&mut other, true, true), OK);
    assert_eq!(other.ghost_cleanup_at, Some(0));
    assert_eq!(old.ghost_find(34), Some(ghost));
    assert!(other.ghost_find(34).is_none());
}

#[test]
fn the_tech_flags_follow_the_graph_searches_from_0_282_only() {
    // a 0.281 save (the predicates up to the graph searches): no tech flags part either way
    let mut w = sample();
    w.has_upto = Some(SaveFeature::GraphSearches);
    save_live(&mut w);
    assert_eq!(w.parts.iter().map(|p| p.1).collect::<Vec<_>>(), PART_ORDER[..9]);
    let mut l = World { file: w.file.clone(), has_upto: Some(SaveFeature::GraphSearches), ..Default::default() };
    load_live(&mut l);
    assert_eq!(l.parts.iter().map(|p| p.1).collect::<Vec<_>>(), PART_ORDER[..9]);
    // 0.282: the tech flags last, after the graph searches
    let mut n = World { file: w.file.clone(), has_upto: Some(SaveFeature::TechAllowed), ..Default::default() };
    load_live(&mut n);
    assert_eq!(n.parts.len(), 10);
    assert_eq!(n.parts.last(), Some(&(true, WorldPart::TechAllowed)));
}

#[test]
fn the_tile_types_follow_the_tech_flags_from_0_283_only() {
    // a 0.282 save (the predicates up to the tech flags): no tile types part either way
    let mut w = sample();
    w.has_upto = Some(SaveFeature::TechAllowed);
    save_live(&mut w);
    assert_eq!(w.parts.iter().map(|p| p.1).collect::<Vec<_>>(), PART_ORDER[..10]);
    let mut l = World { file: w.file.clone(), has_upto: Some(SaveFeature::TechAllowed), ..Default::default() };
    load_live(&mut l);
    assert_eq!(l.parts.iter().map(|p| p.1).collect::<Vec<_>>(), PART_ORDER[..10]);
    // 0.283: the tile types last, after the tech flags
    let mut s = sample();
    s.has_upto = Some(SaveFeature::TileTypes);
    save_live(&mut s);
    assert_eq!(s.parts.last(), Some(&(false, WorldPart::TileTypes)));
    let mut n = World { file: s.file.clone(), has_upto: Some(SaveFeature::TileTypes), ..Default::default() };
    load_live(&mut n);
    assert_eq!(n.parts.len(), 11);
    assert_eq!(n.parts.last(), Some(&(true, WorldPart::TileTypes)));
}

#[test]
fn schedule_restore_validates_the_loaded_roster_before_changing_the_deadline() {
    let mut schedule = SavedSchedule::default();
    let valid = SavedSchedule { next_player: 2, next_time: 99 };
    schedule.restore(valid, 3).unwrap();
    for count in [0, 3] {
        let err = schedule.restore(SavedSchedule { next_player: count, next_time: 5 }, count as usize).unwrap_err();
        assert!(err.contains("loaded computer players"));
        assert_eq!(schedule, valid);
    }
}

#[test]
fn partial_schedule_is_not_queued() {
    let mut w = World { file: VecDeque::from([1, 4500]), fail_read: Some(2), ..Default::default() };
    assert_ne!(load_ai_schedule(&mut w), OK);
    assert!(w.ai_restore.is_none());
}

#[test]
fn a_failed_read_stops_the_parts_after_it() {
    let mut w = sample();
    save_live(&mut w);
    // the first forest's last tile read (the 17th) fails: no forests' restore, no later part
    let mut l = World {
        file: w.file.clone(),
        has_upto: Some(SaveFeature::TileTypes),
        fail_read: Some(17),
        ..Default::default()
    };
    load_live(&mut l);
    assert_eq!(l.after.len(), 1);
    assert!(l.parts.is_empty());
    // a save without the running state: the order and the forests only
    let mut v = sample();
    v.has_upto = None;
    save_live(&mut v);
    assert_eq!(v.file.len(), 21);
    let mut l = World { file: v.file.clone(), has_upto: None, ..Default::default() };
    load_live(&mut l);
    assert_eq!(l.after.len(), 2);
}

#[test]
fn the_unit_order_relinks_the_chain_and_sets_the_stepped_lists() {
    let mut w = sample();
    restore(&mut w, &Pending::UnitOrder(vec![2, 5, 9], [vec![5, 9, 5, 77], vec![], vec![2]]));
    assert_eq!(w.links, vec![(unit(2), 0), (unit(5), unit(2)), (unit(9), unit(5))]);
    assert_eq!(w.steps, [vec![unit(5), unit(9)], vec![], vec![unit(2)]]);
    // unit 2 left the stepped units (two references), 9 joined them (two) and left the activation queue (one)
    assert_eq!(w.refs[&unit(2)], -2 + 1);
    assert_eq!(w.refs[&unit(9)], 2 - 1);
    assert_eq!(w.active, vec![unit(9)]);
    assert_eq!(w.debug, vec!["EEPWorldHelper: saved stepped unit 77 is not in the loaded game\n"]);
    // not x-sorted: the chain is the load's
    let mut w = sample();
    restore(&mut w, &Pending::UnitOrder(vec![9, 5, 2], Default::default()));
    assert!(w.links.is_empty());
    assert_eq!(w.debug.len(), 1);
}

#[test]
fn tiles_forests_schedule_and_players_are_put_back() {
    let mut w = sample();
    restore(&mut w, &Pending::TileOrder(vec![(1, vec![2, 5]), (3, vec![9, 2, 7]), (9, vec![1])]));
    assert_eq!(w.tiles[1], vec![unit(2), unit(5)]);
    assert_eq!(w.tiles[3], vec![unit(2), 0, unit(9)]);
    assert_eq!(
        w.debug,
        vec!["EEPWorldHelper: 1 tiles hold other units than the saved ones: their order is the load's\n"]
    );
    restore(&mut w, &Pending::Forests(vec![(77, vec![(1, 2), (1, 3)]), (88, vec![(4, 4), (9, 9)])]));
    assert_eq!(w.forests.iter().map(|f| f.1).collect::<Vec<_>>(), vec![77, 88, 3400]);
    assert_eq!(w.debug.len(), 2);
    // player 1: 5 then 2 saved; 0x82 (bucket 2, as 2) goes after 2
    restore(&mut w, &Pending::PlayerUnitOrder(vec![vec![], vec![5, 2]]));
    assert_eq!(w.players[1], vec![unit(5), unit(2), unit(0x82)]);
    assert_eq!(w.buckets.get(&(1, 2)), Some(&unit(2)));
    assert_eq!(w.buckets.get(&(1, 5)), Some(&unit(5)));
}

/// The protocol's lists hold any length (a list past 64 units comes back whole) and the given lists reach the host
/// whole; a debug line's text arrives as its bytes.
#[test]
fn the_host_protocol_carries_long_lists_whole() {
    let mut w = World { chain: (0..100).map(unit).collect(), players: vec![Vec::new()], ..Default::default() };
    assert_eq!(w.chain(), w.chain.clone());
    let order: Vec<u64> = (0..70).map(unit).collect();
    w.players[0] = order.iter().copied().rev().collect();
    assert!(w.restore_player_units(0, &(0..70).collect::<Vec<_>>()));
    assert_eq!(w.player_unit_ids(0), (0..70).collect::<Vec<_>>());
    assert_eq!(w.players[0], order);
    w.ghosts = (0..65).map(unit).collect();
    assert_eq!(w.ghosts(), (w.ghosts.clone(), 1));
    w.debug("EE-WORLD a line");
    assert_eq!(w.debug, ["EE-WORLD a line"]);
}

#[test]
fn ghost_creation_requires_a_live_class_and_player() {
    let record = EeUnitsWorldGhost { id: 42, ..Default::default() };
    assert!(GhostInit::new(record, 0, 7).is_none());
    assert!(GhostInit::new(record, 12, 0).is_none());
    let init = GhostInit::new(record, 12, 7).unwrap();
    assert_eq!((init.record, init.class, init.player), (record, 12, 7));
}

#[test]
fn made_ghost_stays_resolvable_and_preserves_legacy_resources() {
    let mut world = crate::World::new();
    let mut u = Box::new(crate::world::unit::Unit::new(true));
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.unit.mResourceAmount = 128;
    let (_, h) = world.units_mut().insert(u, false);
    let mut g =
        EeUnitsWorldGhost { id: 42, is_complex: true, is_built: true, resource_type: u32::MAX, ..Default::default() };
    g.placement[1][3] = 42.0;
    let restored = g.apply(&mut world, h);
    assert_eq!(restored, GhostHandle { unit: h, complex: h });
    assert!(matches!(request_ghost(&world, 42), GhostRequest::Ready(ghost) if ghost == restored));
    assert!(matches!(request_ghost(&world, 41), GhostRequest::Ready(ghost) if ghost == GhostHandle::default()));
    let u = crate::units::ffi::resolve_unit_in(&world, 42).unwrap();
    assert_eq!(u.as_handle(), h);
    assert!(!u.rts.mIsValid);
    assert!(u.complex.mIsBuilt);
    assert_eq!(u.physical_model.location.m[1][3], 42.0);
    assert_eq!(u.unit.mResourceAmount, 128);
    world.units_mut().get_by_handle_mut(h).unwrap().rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
    assert!(matches!(request_ghost(&world, 42), GhostRequest::Ready(ghost) if ghost.unit == h && ghost.complex == 0));
}

#[test]
fn goal_target_prefers_live_units_and_only_falls_back_for_a_missing_kind() {
    use crate::units::kinds::{EE_OBJECT_COMPLEX_UNIT, EE_OBJECT_UNIT};
    let mut world = crate::World::new();
    let mut add = |kind| {
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mUnitID = 42;
        unit.rts.mObjectKind.mValue = kind;
        world.units_mut().insert(unit, false).1
    };
    let ghost = add(EE_OBJECT_COMPLEX_UNIT);
    let simple = add(EE_OBJECT_UNIT);
    let complex = add(EE_OBJECT_COMPLEX_UNIT);
    world.world_save_ghosts.made.push(ghost as usize);
    for (live, need_complex, expected) in
        [(0, false, ghost), (simple, false, simple), (simple, true, ghost), (complex, true, complex)]
    {
        assert!(matches!(saved_goal_target(&world,42,live,need_complex),GhostRequest::Ready(h) if h.unit==expected));
    }
}

#[test]
fn first_tick_releases_temporary_references_before_discarding_ghost_records() {
    let mut world = crate::World::new();
    let ghost = EeUnitsWorldGhost { id: 42, ..Default::default() };
    world.world_save_ghosts.records.push(ghost);
    world.world_save_ghosts.made.extend([12, 34]);
    assert_eq!(take_ghost_references(&mut world), [12, 34]);
    assert_eq!(world.world_save_ghosts.records, [ghost]);
    // Any new references made by the destructors belong to a subsequent batch.
    world.world_save_ghosts.made.push(56);
    clear_ghost_records(&mut world);
    assert!(world.world_save_ghosts.records.is_empty());
    assert_eq!(take_ghost_references(&mut world), [56]);
}

#[test]
fn tile_order_and_terrain_use_the_saved_grid_even_with_a_newer_map_installed() {
    use crate::world::{game_hooks::with_world_mut, Map};
    let mut map = Map::new(1.0);
    map.rts.mSize = 2;
    map.reserve_tiles(4);
    map.reset_grid(4);
    for (x, y) in [(1, 1), (0, 0), (1, 0)] {
        let (index, _) = map.take_next_tile(2.5).unwrap();
        map.set_grid_slot(x, y, Some(index));
    }
    let tile = map.tile_by_grid_index_mut(1).unwrap();
    tile.add_unit_raw(12);
    tile.add_unit_raw(11);
    let (saved, other) = with_world_mut(|w| (w.install_map(Box::new(map)), w.install_map(Box::new(Map::new(1.0)))));
    restore_terrain(saved, &[3, 3, 7, 4]);
    assert_eq!(terrain_runs(saved), (2, vec![(2, 3), (1, -1), (1, 4)]));
    restore_terrain(saved, &[-1, 9, 2, -1]);
    restore_terrain(saved, &[1, 1]);
    assert_eq!(terrain_runs(saved), (2, vec![(1, 3), (1, 9), (1, -1), (1, 4)]));
    assert_eq!(TileLists::capture(saved, None).0, BTreeMap::from([(1, vec![11, 12])]));
    TileLists::apply(saved, &[(1, vec![12, 11])]);
    let request = vec![(1, vec![]), (2, vec![]), (4, vec![]), (0, vec![])];
    assert_eq!(TileLists::capture(saved, Some(&request)).0, BTreeMap::from([(1, vec![12, 11]), (2, vec![])]));
    with_world_mut(|w| {
        w.remove_map(other);
        w.remove_map(saved);
    });
    assert_eq!(terrain_runs(saved), (0, Vec::new()));
}
