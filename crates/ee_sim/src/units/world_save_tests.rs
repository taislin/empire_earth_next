//! world_save.rs's tests: the running state saved, loaded and put back over a mock world (a unit is `0x100 + id`).

use super::*;
use crate::units::player_save::{
    EE_UNITS_PLAYER_SAVE_WRITE_BOOL, EE_UNITS_PLAYER_SAVE_WRITE_FLOAT, EE_UNITS_PLAYER_SAVE_WRITE_LONG,
    EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
};
use std::collections::{BTreeMap, VecDeque};

fn unit(id: u64) -> u64 {
    0x100 + id
}

/// A forest: its address, its renewal, its tiles.
type Forest = (u64, u64, Vec<(i64, i64)>);

#[derive(Default)]
struct World {
    file: VecDeque<i64>,
    reads: usize,
    fail_read: Option<usize>,
    /// the save's version has every part up to this predicate
    has_upto: i64,
    chain: Vec<u64>,
    tile_x: BTreeMap<u64, i64>,
    steps: [Vec<u64>; 3],
    refs: BTreeMap<u64, i64>,
    active: Vec<u64>,
    forests: Vec<Forest>,
    ai: (i64, i64, i64),
    tiles: Vec<Vec<u64>>,
    players: Vec<Vec<u64>>,
    buckets: BTreeMap<(i64, i64), u64>,
    ghosts: Vec<u64>,
    after: Vec<Pending>,
    parts: Vec<(i32, i64)>,
    debug: Vec<String>,
    links: Vec<(u64, u64)>,
}

impl World {
    fn exists(&self, u: u64) -> bool {
        self.chain.contains(&u) || self.players.iter().any(|p| p.contains(&u))
    }
}

impl World {
    /// The lists the host fills (the trait's default `list` asks them through `call`).
    fn list_of(&self, op: i32, a: i64) -> Option<Vec<u64>> {
        Some(match op {
            EE_UNITS_WORLD_CHAIN => self.chain.clone(),
            EE_UNITS_WORLD_STEP_LIST => self.steps[a as usize].clone(),
            EE_UNITS_WORLD_FORESTS => {
                let mut all: Vec<u64> = self.forests.iter().map(|f| f.0).collect();
                all.insert(1, 0);
                all
            }
            EE_UNITS_WORLD_FOREST_TILES => {
                let f = self.forests.iter().find(|f| f.0 == a as u64).unwrap();
                f.2.iter().map(|&(x, y)| (x as u32 as u64) | ((y as u32 as u64) << 32)).collect()
            }
            EE_UNITS_WORLD_TILE_UNITS => self.tiles[a as usize].clone(),
            EE_UNITS_WORLD_REGION_ORDER => vec![2, 3, 2, 7, 0xffff_ffff, 5, 0],
            EE_UNITS_WORLD_PLAYER_UNITS => self.players[a as usize].clone(),
            EE_UNITS_WORLD_GHOSTS => self.ghosts.clone(),
            _ => return None,
        })
    }

    /// The lists the host reads (the trait's default `give`).
    fn give_to(&mut self, op: i32, a: i64, b: i64, items: &[u64]) -> Option<i64> {
        match op {
            EE_UNITS_WORLD_STEP_SET => self.steps[a as usize] = items.to_vec(),
            EE_UNITS_WORLD_TILE_SET => self.tiles[a as usize][b as usize] = items[0],
            EE_UNITS_WORLD_REGION_RESTORE => {
                self.parts.push((op, a));
                return Some(1);
            }
            EE_UNITS_WORLD_PLAYER_SET_LIST => self.players[a as usize] = items.to_vec(),
            EE_UNITS_WORLD_PLAYER_SET_BUCKET => {
                self.buckets.insert((a, b), items[0]);
            }
            _ => return None,
        }
        Some(0)
    }
}

impl WorldHost for World {
    fn after_load(&mut self, pending: Pending) {
        self.after.push(pending);
    }

    // the lists, the ghosts and the debug lines through the trait's own protocol (`list`, `give`, `ghosts`,
    // `debug` over `call`), as the game's host answers them
    fn call(&mut self, op: i32, io: &mut EeUnitsWorldIo) -> i64 {
        if op == EE_UNITS_WORLD_GHOSTS {
            io.a = 1;
        }
        if let Some(list) = self.list_of(op, io.a) {
            io.list = list;
            return io.list.len() as i64;
        }
        let items = std::mem::take(&mut io.list);
        if let Some(r) = self.give_to(op, io.a, io.b, &items) {
            return r;
        }
        match op {
            EE_UNITS_WORLD_DEBUG => self.debug.push(String::from_utf8_lossy(&io.text).into_owned()),
            EE_UNITS_PLAYER_SAVE_WRITE_ULONG | EE_UNITS_PLAYER_SAVE_WRITE_LONG => self.file.push_back(io.a),
            EE_UNITS_PLAYER_SAVE_WRITE_FLOAT => self.file.push_back(io.f.to_bits() as i64),
            EE_UNITS_PLAYER_SAVE_WRITE_BOOL => self.file.push_back(io.b),
            EE_UNITS_PLAYER_SAVE_READ_ULONG
            | EE_UNITS_PLAYER_SAVE_READ_LONG
            | EE_UNITS_PLAYER_SAVE_READ_FLOAT
            | EE_UNITS_PLAYER_SAVE_READ_BOOL => {
                self.reads += 1;
                if self.fail_read == Some(self.reads) {
                    return 2;
                }
                let Some(v) = self.file.pop_front() else {
                    return 2;
                };
                match op {
                    EE_UNITS_PLAYER_SAVE_READ_FLOAT => io.f = f32::from_bits(v as u32),
                    EE_UNITS_PLAYER_SAVE_READ_BOOL => io.b = v,
                    _ => io.a = v,
                }
            }
            EE_UNITS_WORLD_HAS => return (io.a <= self.has_upto) as i64,
            EE_UNITS_WORLD_PART_LOAD | EE_UNITS_WORLD_PART_SAVE => self.parts.push((op, io.a)),
            EE_UNITS_WORLD_UNIT_ID => return io.a - 0x100,
            EE_UNITS_WORLD_UNIT => {
                let u = unit(io.a as u64);
                return if self.chain.contains(&u) { u as i64 } else { 0 };
            }
            EE_UNITS_WORLD_IN_CHAIN => return self.chain.contains(&(io.a as u64)) as i64,
            EE_UNITS_WORLD_TILE_X => return self.tile_x.get(&(io.a as u64)).copied().unwrap_or(0),
            EE_UNITS_WORLD_LINK => self.links.push((io.a as u64, io.b as u64)),
            EE_UNITS_WORLD_COMPLEX => {
                let u = unit(io.a as u64);
                return if self.exists(u) { u as i64 } else { 0 };
            }
            EE_UNITS_WORLD_STEP_DROP | EE_UNITS_WORLD_STEP_ADD => {
                let d = if op == EE_UNITS_WORLD_STEP_ADD { 1 } else { -1 };
                let n = if io.a == 0 { 2 } else { 1 };
                *self.refs.entry(io.b as u64).or_default() += d * n;
                if io.a == 0 {
                    if d > 0 {
                        self.active.push(io.b as u64);
                    } else {
                        self.active.retain(|&x| x != io.b as u64);
                    }
                }
            }
            EE_UNITS_WORLD_FOREST_RENEWAL => {
                return self.forests.iter().find(|f| f.0 == io.a as u64).map_or(0, |f| f.1 as i64)
            }
            EE_UNITS_WORLD_FOREST_AT => {
                return self.forests.iter().find(|f| f.2.contains(&(io.a, io.b))).map_or(0, |f| f.0 as i64)
            }
            EE_UNITS_WORLD_FOREST_SET_RENEWAL => {
                self.forests.iter_mut().find(|f| f.0 == io.a as u64).unwrap().1 = io.b as u64
            }
            EE_UNITS_WORLD_FOREST_SIZE => {
                return self.forests.iter().find(|f| f.0 == io.a as u64).map_or(0, |f| f.2.len() as i64)
            }
            EE_UNITS_WORLD_AI_SCHEDULE => {
                io.a = self.ai.0;
                io.b = self.ai.1;
                return self.ai.2;
            }
            EE_UNITS_WORLD_AI_SET_SCHEDULE => {
                self.ai.0 = io.a;
                self.ai.1 = io.b;
            }
            EE_UNITS_WORLD_TILE_COUNT => return self.tiles.len() as i64,
            EE_UNITS_WORLD_GHOST_FIELDS => {
                let id = io.a - 0x100;
                io.v = [id, 7, 2, 50, 3, 4, 1, 1];
                io.a = 125;
                io.m = [1.5; 16];
            }
            EE_UNITS_WORLD_DEREFERENCE => *self.refs.entry(io.a as u64).or_default() -= 1,
            EE_UNITS_WORLD_PLAYER_COUNT => return self.players.len() as i64,
            EE_UNITS_WORLD_PLAYER_UNIT => {
                let u = unit(io.b as u64);
                return if self.players[io.a as usize].contains(&u) { u as i64 } else { 0 };
            }
            _ => panic!("op {op}"),
        }
        0
    }
}

fn sample() -> World {
    let mut w = World {
        has_upto: 99,
        chain: vec![unit(5), unit(2), unit(9)],
        steps: [vec![unit(2), unit(5)], vec![unit(9)], vec![]],
        forests: vec![(0x900, 1200, vec![(1, 2), (1, 3)]), (0x901, 0, vec![(4, 4)]), (0x902, 3400, vec![(8, -1)])],
        ai: (1, 4500, 3),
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
    let parts: Vec<i64> = w.parts.iter().map(|p| p.1).collect();
    assert_eq!(parts, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
}

#[test]
fn a_load_reads_the_parts_and_queues_their_restores_in_order() {
    let mut w = sample();
    save_live(&mut w);
    let mut l = World { file: w.file.clone(), has_upto: 99, ..Default::default() };
    load_live(&mut l);
    assert!(l.file.is_empty());
    assert_eq!(l.parts.iter().map(|p| p.1).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    let pending = &l.after;
    assert_eq!(pending.len(), 7);
    assert_eq!(pending[0], Pending::UnitOrder(vec![5, 2, 9], [vec![2, 5], vec![9], vec![]]));
    assert_eq!(pending[1], Pending::Forests(vec![(1200, vec![(1, 2), (1, 3)]), (3400, vec![(8, -1)])]));
    assert_eq!(pending[2], Pending::AiSchedule(1, 4500));
    assert_eq!(pending[3], Pending::TileOrder(vec![(1, vec![5, 2]), (3, vec![2, u32::MAX, 9])]));
    assert_eq!(pending[4], Pending::RegionOrder(vec![(3, vec![7, u32::MAX]), (5, vec![])]));
    assert_eq!(pending[5], Pending::Ghosts);
    assert_eq!(pending[6], Pending::PlayerUnitOrder(vec![vec![], vec![2, 0x82, 5]]));
    let found = ghost_find(41).expect("ghost 41");
    assert!(!found.is_complex && !found.is_built);
    assert_eq!((found.unit_type, found.hit_points, found.resource_amount), (7, 50, 125));
    let found = ghost_find(40).expect("ghost 40");
    assert!(found.is_complex && found.is_built && found.placement[3][3] == 1.5);
    assert!(ghost_find(42).is_none());
    restore(&mut l, &Pending::Ghosts);
    assert!(ghost_find(40).is_none());
}

#[test]
fn the_tech_flags_follow_the_graph_searches_from_0_282_only() {
    // a 0.281 save (the predicates up to the graph searches): no tech flags part either way
    let mut w = sample();
    w.has_upto = EE_UNITS_WORLD_HAS_GRAPH_SEARCHES;
    save_live(&mut w);
    assert_eq!(w.parts.iter().map(|p| p.1).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
    let mut l = World { file: w.file.clone(), has_upto: EE_UNITS_WORLD_HAS_GRAPH_SEARCHES, ..Default::default() };
    load_live(&mut l);
    assert_eq!(l.parts.iter().map(|p| p.1).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
    // 0.282: the tech flags last, after the graph searches
    let mut n = World { file: w.file.clone(), has_upto: EE_UNITS_WORLD_HAS_TECH_ALLOWED, ..Default::default() };
    load_live(&mut n);
    assert_eq!(n.parts.len(), 10);
    assert_eq!(n.parts.last(), Some(&(EE_UNITS_WORLD_PART_LOAD, EE_UNITS_WORLD_PART_TECH_ALLOWED)));
}

#[test]
fn the_tile_types_follow_the_tech_flags_from_0_283_only() {
    // a 0.282 save (the predicates up to the tech flags): no tile types part either way
    let mut w = sample();
    w.has_upto = EE_UNITS_WORLD_HAS_TECH_ALLOWED;
    save_live(&mut w);
    assert_eq!(w.parts.iter().map(|p| p.1).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    let mut l = World { file: w.file.clone(), has_upto: EE_UNITS_WORLD_HAS_TECH_ALLOWED, ..Default::default() };
    load_live(&mut l);
    assert_eq!(l.parts.iter().map(|p| p.1).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    // 0.283: the tile types last, after the tech flags
    let mut s = sample();
    s.has_upto = EE_UNITS_WORLD_HAS_TILE_TYPES;
    save_live(&mut s);
    assert_eq!(s.parts.last(), Some(&(EE_UNITS_WORLD_PART_SAVE, EE_UNITS_WORLD_PART_TILE_TYPES)));
    let mut n = World { file: s.file.clone(), has_upto: EE_UNITS_WORLD_HAS_TILE_TYPES, ..Default::default() };
    load_live(&mut n);
    assert_eq!(n.parts.len(), 11);
    assert_eq!(n.parts.last(), Some(&(EE_UNITS_WORLD_PART_LOAD, EE_UNITS_WORLD_PART_TILE_TYPES)));
}

#[test]
fn a_failed_read_stops_the_parts_after_it() {
    let mut w = sample();
    save_live(&mut w);
    // the first forest's last tile read (the 17th) fails: no forests' restore, no later part
    let mut l = World { file: w.file.clone(), has_upto: 99, fail_read: Some(17), ..Default::default() };
    load_live(&mut l);
    assert_eq!(l.after.len(), 1);
    assert!(l.parts.is_empty());
    // a save without the running state: the order and the forests only
    let mut v = sample();
    v.has_upto = 0;
    save_live(&mut v);
    assert_eq!(v.file.len(), 21);
    let mut l = World { file: v.file.clone(), has_upto: 0, ..Default::default() };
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
    restore(&mut w, &Pending::AiSchedule(2, 99));
    assert_eq!(w.ai, (2, 99, 3));
    restore(&mut w, &Pending::AiSchedule(3, 5));
    assert_eq!(w.ai, (2, 99, 3));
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
    assert_eq!(w.list(EE_UNITS_WORLD_CHAIN, 0, 0), w.chain.clone());
    let order: Vec<u64> = (0..70).map(unit).collect();
    w.give(EE_UNITS_WORLD_PLAYER_SET_LIST, 0, 0, &order);
    assert_eq!(w.players[0], order);
    w.ghosts = (0..65).map(unit).collect();
    assert_eq!(w.ghosts(), (w.ghosts.clone(), 1));
    w.debug("EE-WORLD a line");
    assert_eq!(w.debug, ["EE-WORLD a line"]);
}
