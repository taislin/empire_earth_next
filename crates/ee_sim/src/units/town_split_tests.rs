use super::*;
use std::collections::HashMap;

/// A player (0x100) whose towns are objects with fields; the calls made.
#[derive(Default)]
struct World {
    context_player: u64,
    towns: Vec<u64>,
    fields: HashMap<u64, EeTownFields>,
    registered: Vec<u64>,
    deleted: Vec<u64>,
    next: u64,
    readable: bool,
}

struct NoFile;

impl SaveIo for NoFile {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        match field {
            Primitive::ReadI32(_) => 7,
            _ => panic!("unexpected town field"),
        }
    }
}
impl FilePrims for NoFile {
    fn read_bytes(&mut self, data: &mut [u8], read: &mut u32) -> i32 {
        *read = data.len() as u32;
        0
    }
    fn write_bytes(&mut self, _: &[u8], _: &mut u32) -> i32 {
        0
    }
}

impl TownSplitHost for &mut World {
    fn player(&self, index: u32) -> u64 {
        if self.context_player != 0 {
            self.context_player
        } else if index < 2 {
            0x100
        } else {
            0
        }
    }
    fn players(&self) -> u32 {
        2
    }
    fn counter(&self) -> i32 {
        0
    }
    fn area(&self, _: u64) -> Vec<u8> {
        Vec::new()
    }
    fn debug(&mut self, _: &str) {}
    fn snapshot(&self, owner: u64, index: usize) -> SavedTown {
        assert_eq!(owner, 0x100);
        saved_town(&self.fields[&self.towns[index]], vec![(5, 6)])
    }
    fn edit_fields(&mut self, town: u64, edit: impl FnOnce(&mut EeTownFields)) {
        edit(self.fields.get_mut(&town).unwrap());
    }
    fn create(&mut self, player: u64, id: i32) -> u64 {
        assert_eq!(player, 0x100);
        self.next += 1;
        let town = self.next;
        self.fields.insert(town, EeTownFields { mTownID: id, ..Default::default() });
        town
    }
    fn restore_area(&mut self, _: u64, _: &[u8]) -> bool {
        self.readable
    }
    fn delete(&mut self, town: u64) {
        self.deleted.push(town);
        self.fields.remove(&town);
    }
    fn register_area(&mut self, town: u64) {
        self.registered.push(town);
    }
    fn file(&mut self) -> impl FilePrims + SaveIo {
        NoFile
    }
    fn read_towns<R>(&self, p: u64, read: impl FnOnce(&[u64]) -> R) -> R {
        assert_eq!(p, 0x100);
        read(&self.towns)
    }
    fn edit_towns(&mut self, p: u64, edit: impl FnOnce(&mut Vec<u64>)) {
        assert_eq!(p, 0x100);
        edit(&mut self.towns)
    }
}

#[test]
fn a_town_is_read_by_slot_of_the_world_player() {
    let mut w = World { towns: vec![0x10, 0], ..Default::default() };
    w.fields.insert(0x10, EeTownFields { mTownID: 42, mNumWonders: 9, mNearWater: true, ..Default::default() });
    let mut s = TownSplit::new(&mut w);
    assert_eq!(s.occupied(1), [0]);
    let row = s.snapshot(1, 0);
    assert_eq!((row.id, row.counters[3], row.near_water), (42, 9, true));
    assert_eq!(row.hull, [(5, 6)]);
    assert_eq!(s.handle(1, 1), 0);
    assert_eq!(s.handle(1, 2), 0);
    assert!(s.occupied(2).is_empty());
}

#[test]
fn repairing_a_saved_slot_replaces_counters_but_keeps_its_continent() {
    let mut w = World { context_player: 0x100, towns: vec![1], ..Default::default() };
    w.fields.insert(1, EeTownFields { mContinent: 7, ..Default::default() });
    let mut s = TownSplit::new(&mut w);
    let counters = [-1, 12, 13, 14, 15, 16, 17, 18];
    let saved =
        SavedTown { id: 22, counters, near_map_edge: true, near_water: true, continent: 9, ..Default::default() };
    s.restore(0, 0, &saved);
    let actual = s.snapshot(0, 0);
    assert_eq!(actual.counters, counters);
    assert_eq!((actual.id, actual.continent, actual.near_map_edge, actual.near_water), (22, 7, true, true));
}

#[test]
fn made_towns_are_committed_in_order_or_discarded() {
    let mut w = World { context_player: 0x100, readable: true, ..Default::default() };
    let mut s = TownSplit::new(&mut w);
    let mut io = SavedTown { id: 7, continent: 0x1_0003, ..Default::default() };
    io.counters[0] = 11;
    assert!(s.stage(0, &io));
    assert!(s.stage(0, &io));
    s.commit(0);
    assert!(s.made.is_empty());
    assert_eq!(s.h.towns, vec![1, 2]);
    assert_eq!(s.h.registered, [1, 2]);
    assert_eq!(s.h.fields[&1].mContinent, 3);
    assert_eq!(s.h.fields[&2].mValue, 11);
    s.h.readable = false;
    assert!(!s.stage(0, &io));
    assert_eq!(s.h.deleted, [3]);
}

#[test]
fn the_order_is_the_slots_and_the_primitives_are_the_file() {
    let mut w = World { context_player: 0x100, towns: vec![0x10, 0x20, 0x30], ..Default::default() };
    let mut s = TownSplit::new(&mut w);
    s.reorder(0, &[2, 0]);
    assert_eq!(s.h.towns, vec![0x30, 0x10]);
    assert_eq!(s.read_long(&mut 0), 7);
    let mut read = 0;
    assert_eq!(s.read_bytes(&mut [0; 4], &mut read), 0);
    assert_eq!(read, 4);
}

#[test]
fn saved_slot_reads_the_matching_fields_and_hull() {
    use crate::units::{player::PlayerQuery, player_lists::PlayerList};
    let mut world = crate::World::new();
    let mut owner = Box::new(crate::world::Player::new());
    let town = world.towns_mut().alloc_town(owner.as_handle()).1;
    let record = world.towns_mut().get_mut(town).unwrap();
    record.town.mTownID = 31;
    record.area.area.hull.push(crate::astar::hull::EeHullPoint::new(5, -11));
    owner.lists = Some(Box::default());
    owner.lists.as_mut().unwrap()[PlayerList::Towns].extend([0, town]);
    let handle = world.register_unplaced_player(owner);
    let row = SavedSlot(1).read(&world, handle);
    assert_eq!(row.id, 31);
    assert_eq!(row.hull, [(5, -11)]);
}
