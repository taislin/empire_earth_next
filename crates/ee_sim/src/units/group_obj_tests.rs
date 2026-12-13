//! The group objects over a mock world (group_obj.rs): the kinds' adds and removals, the type counts and kind flags,
//! the reference counts, the selection's sort, save, load and repair, the active group's fill, finish and path
//! requests, the clusters, and the active groups' save and restore.

use super::group_obj::*;
use crate::units::player_lists::{
    ListOp, EE_UNITS_LISTS_MEDIA, EE_UNITS_LISTS_PATROLS, EE_UNITS_LISTS_SITES, EE_UNITS_LISTS_TOWNS,
    EE_UNITS_LISTS_WONDERS,
};
use crate::units::player_save::{
    EeUnitsPlayerSaveIo, PlayerSaveHost, EE_UNITS_PLAYER_SAVE_READ_BOOL, EE_UNITS_PLAYER_SAVE_READ_FLOAT,
    EE_UNITS_PLAYER_SAVE_READ_LONG, EE_UNITS_PLAYER_SAVE_READ_ULONG, EE_UNITS_PLAYER_SAVE_WRITE_BOOL,
    EE_UNITS_PLAYER_SAVE_WRITE_FLOAT, EE_UNITS_PLAYER_SAVE_WRITE_LONG, EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
};
use std::collections::{BTreeMap, VecDeque};

const PLAYER: u64 = 0x5000;
const OTHER_PLAYER: u64 = 0x5100;

#[derive(Default, Clone)]
struct Path {
    done: bool,
    id: i64,
    tiles: Vec<(i64, i64)>,
    refs: i32,
}

#[derive(Default)]
struct World {
    units: BTreeMap<u64, GroupUnit>,
    refs: BTreeMap<u64, i32>,
    append_on_release: Option<(G, u64)>,
    flags: BTreeMap<u64, [u8; 17]>,
    formations: BTreeMap<u64, (i64, i32, [f32; 3])>,
    next_formation: u64,
    paths: BTreeMap<u64, Path>,
    next_path: u64,
    group_paths: Vec<(u64, Vec<[f32; 3]>)>,
    log: Vec<String>,
    time: i32,
    current: u64,
    selected: u64,
    hot_keys: Vec<u64>,
    slot_reads: usize,
    lists: BTreeMap<(u64, u32), Vec<u64>>,
    computed: u32,
    keeps: BTreeMap<u32, bool>,
    selections: [u64; 2],
    viewed: u64,
    acks: (i32, i32),
    upgrade_values: (i32, i32, i32, i64),
    // the player's bodies (player_body.rs)
    body_answers: BTreeMap<i32, VecDeque<i64>>,
    selected_viewed: u64,
    complex_order: Vec<u64>,
    body_lists: BTreeMap<u32, Vec<u64>>,
}

impl World {
    fn unit(&mut self, handle: u64, id: u32, unit_type: i64, kind_flags: i64) -> u64 {
        self.units.insert(
            handle,
            GroupUnit {
                id,
                hit_points: 10,
                valid: true,
                has_tile: true,
                tile_x: (id % 7) as i64,
                tile_y: (id % 5) as i64,
                location: [id as f32, id as f32 * 2.0, 0.0],
                player: PLAYER,
                complex: handle,
                class: 0x100 + unit_type as u64,
                unit_type,
                kind_flags,
                category: 1,
                stats: 0x200 + unit_type as u64,
                max_hit_points: 10,
                max_velocity: unit_type as f32,
                ..Default::default()
            },
        );
        handle
    }
    fn u(&mut self, handle: u64) -> &mut GroupUnit {
        self.units.get_mut(&handle).unwrap()
    }
    fn refs(&self, handle: u64) -> i32 {
        self.refs.get(&handle).copied().unwrap_or(0)
    }
}

impl GroupHost for World {
    fn unit(&mut self, unit: u64) -> GroupUnit {
        self.units.get(&unit).copied().unwrap_or_default()
    }
    fn reference_unit(&mut self, unit: u64) {
        *self.refs.entry(unit).or_insert(0) += 1;
    }
    fn dereference_unit(&mut self, unit: u64) {
        if let Some((group, extra)) = self.append_on_release.take() {
            assert_eq!(first_unit(group), unit);
            add(self, group, extra);
        }
        *self.refs.entry(unit).or_insert(0) -= 1;
    }
    fn set_active_group_member(&mut self, unit: u64, group: u64) {
        if let Some(u) = self.units.get_mut(&unit) {
            u.active_group = group;
        }
    }
    fn world_unit(&mut self, id: i64) -> u64 {
        self.units.iter().find(|(_, u)| u.id as i64 == id).map_or(0, |(&h, _)| h)
    }
    fn is_complex(&mut self, unit: u64) -> bool {
        self.units.contains_key(&unit)
    }
    fn formation_new(&mut self, old: u64, kind: i64) -> u64 {
        if !(0..8).contains(&kind) {
            return old;
        }
        if old != 0 {
            self.formation_dereference(old);
        }
        self.next_formation += 1;
        let f = 0x9000 + self.next_formation;
        self.formations.insert(f, (kind, 1, [0.0; 3]));
        f
    }
    fn formation_transfer(&mut self, old: u64, formation: u64) {
        if old != 0 {
            self.formation_dereference(old);
        }
        if formation != 0 {
            self.formations.get_mut(&formation).unwrap().1 += 1;
        }
    }
    fn formation_dereference(&mut self, formation: u64) {
        self.formations.get_mut(&formation).unwrap().1 -= 1;
    }
    fn formation_kind(&mut self, formation: u64) -> i64 {
        self.formations[&formation].0
    }
    fn formation_center(&mut self, formation: u64) -> [f32; 3] {
        self.formations[&formation].2
    }
    fn set_formation_center(&mut self, formation: u64, center: [f32; 3]) {
        self.formations.get_mut(&formation).unwrap().2 = center;
    }
    fn formation_place(&mut self, formation: u64, center: [f32; 3], units: &[u64]) -> Vec<[f32; 3]> {
        self.set_formation_center(formation, center);
        let c = self.formations[&formation].2;
        (0..units.len()).map(|i| [c[0] + i as f32, c[1], 0.0]).collect()
    }
    fn formation_state(&mut self, formation: u64) -> FormationState {
        let c = self.formations[&formation].2;
        FormationState { orientation: [0.5; 16], center: c, heading: 1.5, b5c: false }
    }
    fn set_formation_state(&mut self, formation: u64, state: &FormationState) {
        self.formations.get_mut(&formation).unwrap().2 = state.center;
    }
    fn terrain_flags(&mut self, unit: u64) -> [u8; 17] {
        self.flags.get(&unit).copied().unwrap_or([1; 17])
    }
    fn continent_of(&mut self, unit: u64) -> u16 {
        (self.units[&unit].tile_x % 2) as u16
    }
    fn continent_at(&mut self, x: i64, _y: i64) -> u16 {
        x as u16
    }
    fn subsector_at(&mut self, x: i64, y: i64) -> (i64, i64) {
        (x, y)
    }
    fn path_area_at(&mut self, x: i64, _y: i64) -> u16 {
        (x / 4) as u16
    }
    fn slot_area_at(&mut self, x: i64, y: i64) -> Option<u16> {
        (x >= 0 && y >= 0).then_some((x / 4) as u16)
    }
    fn path_request(&mut self, player_id: i64, from: (i64, i64), to: (i64, i64), _flags: &[u8; 17]) -> u64 {
        self.log.push(format!("request {player_id} {from:?} {to:?}"));
        self.next_path += 1;
        let p = 0x7000 + self.next_path;
        self.paths.insert(
            p,
            Path { done: false, id: 40 + self.next_path as i64, tiles: vec![from, (1, 1), (5, 2), to], refs: 1 },
        );
        p
    }
    fn path_cancel(&mut self, path: u64) {
        self.log.push(format!("cancel {path:#x}"));
    }
    fn path_reference(&mut self, path: u64) {
        self.paths.get_mut(&path).unwrap().refs += 1;
    }
    fn path_dereference(&mut self, path: u64) {
        self.paths.get_mut(&path).unwrap().refs -= 1;
    }
    fn path_done(&mut self, path: u64) -> bool {
        self.paths[&path].done
    }
    fn path_id(&mut self, path: u64) -> i64 {
        self.paths[&path].id
    }
    fn path_tiles(&mut self, path: u64) -> Vec<(i64, i64)> {
        self.paths[&path].tiles.clone()
    }
    fn set_group_path(&mut self, unit: u64, points: &[[f32; 3]]) {
        self.group_paths.push((unit, points.to_vec()));
    }
    fn clear_build_targets(&mut self, unit: u64) {
        self.log.push(format!("clear targets {unit:#x}"));
    }
    fn time(&mut self) -> i32 {
        self.time += 1;
        self.time
    }
    fn post_selection(&mut self) {
        self.log.push("post selection".into());
    }
    fn post_saved_group(&mut self, index: i32) {
        self.log.push(format!("post saved {index}"));
    }
    fn current_selection(&mut self) -> Option<(u64, u64)> {
        (self.current != 0).then_some((self.current, self.selected))
    }
    fn player_group_slots(&mut self, player: u64) -> PlayerGroupSlots {
        self.slot_reads += 1;
        PlayerGroupSlots {
            active: self.selections[0],
            selected: self.selections[1],
            hot_keys: std::array::from_fn(|i| self.player_group(player, i as i64)),
        }
    }
    fn player_group(&mut self, _player: u64, index: i64) -> u64 {
        self.hot_keys.get(index as usize).copied().unwrap_or(0xdead)
    }
    fn player_id(&mut self, player: u64) -> i64 {
        (player >> 8) as i64
    }
    fn player_groups(&mut self, player: u64, list: u32) -> Vec<u64> {
        self.lists.get(&(player, list)).cloned().unwrap_or_default()
    }
    fn player_groups_clear(&mut self, player: u64, list: u32) {
        self.lists.remove(&(player, list));
    }
    fn player_groups_erase(&mut self, player: u64, list: u32, group: u64) {
        let l = self.lists.entry((player, list)).or_default();
        if let Some(i) = l.iter().position(|&g| g == group) {
            l.remove(i);
        }
    }
    fn player_selection(&mut self, _player: u64, which: u32) -> u64 {
        self.selections[which as usize]
    }
    fn player_groups_push(&mut self, player: u64, list: u32, group: u64) {
        self.lists.entry((player, list)).or_default().push(group);
    }
    fn compute_values(&mut self, _group: u64) {
        self.computed += 1;
    }
    fn goal_location(&mut self, _goal: u64) -> [f32; 3] {
        [9.5, 3.25, 0.0]
    }
    fn delete_goal(&mut self, goal: u64) {
        self.log.push(format!("delete goal {goal:#x}"));
    }
    fn goal_moves_together(&mut self, goal: u64) -> bool {
        goal == 0xaa
    }
    fn keeps(&mut self, _test: u32, id: u32) -> bool {
        self.keeps.get(&id).copied().unwrap_or(true)
    }
    fn fill_members(&mut self, _player: u64, ids: &[u32], slot: i64) -> Vec<u32> {
        (0..ids.len() as u32).filter(|&i| slot == 0 || ids[i as usize] % 2 == 1).collect()
    }
    fn clear_area_outlines(&mut self) {
        self.log.push("clear outlines".into());
    }
    fn area_outlines(&mut self, areas: &[[i64; 4]], continents: &[u16]) {
        self.log.push(format!("outlines {areas:?} {continents:?}"));
    }
    fn area_effect_radius(&mut self, _template: i64) -> f32 {
        2.0
    }
    fn player_units(&mut self, _player: u64) -> Vec<u64> {
        self.units.keys().copied().collect()
    }
    fn world_players(&mut self) -> Vec<u64> {
        vec![PLAYER, 0]
    }
}

impl PathWaits for World {
    fn await_path(&mut self, request_id: i64, group: G, key: i64) {
        self.log.push(format!("await {request_id} {group:p} {key}"));
    }
}

#[test]
fn a_hot_key_group_counts_types_and_kind_flags_and_tells_the_interface() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0b01);
    let b = w.unit(0x20, 2, 7, 0b10);
    let c = w.unit(0x30, 3, 9, 0b100);
    let g = new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, 4);
    {
        assert_eq!(formation_of(g as usize as u64), 0x9001);
        add(&mut w, g, a);
        add(&mut w, g, b);
        add(&mut w, g, c);
        // only the first add posts (the group's first unit)
        assert_eq!(w.log, vec!["post saved 4"]);
        assert_eq!(kind_flags_of(g as usize as u64), 0b111);
        assert_eq!(type_counts(g), vec![(7, 2), (9, 1)]);
        assert_eq!((w.refs(a), w.refs(b), w.refs(c)), (1, 1, 1));
        // a dead unit is not taken
        let d = w.unit(0x40, 4, 9, 0);
        w.u(d).hit_points = 0;
        add(&mut w, g, d);
        assert_eq!(len(g), 3);
        // removing the last of a type recomputes the flags; the first unit's removal posts first
        remove_unit(&mut w, g, c);
        assert_eq!(kind_flags_of(g as usize as u64), 0b011);
        assert_eq!(type_counts(g), vec![(7, 2)]);
        remove_unit(&mut w, g, a);
        assert_eq!(w.log.last().unwrap(), "post saved 4");
        assert_eq!(kind_flags_of(g as usize as u64), 0b011, "a type still counted keeps the flags");
        assert_eq!(units(g), vec![b]);
        // validate drops a unit given away and posts again when the first went
        w.u(b).player = OTHER_PLAYER;
        w.log.clear();
        validate(&mut w, g);
        assert_eq!(len(g), 0);
        assert_eq!(w.log, vec!["post saved 4", "post saved 4"]);
        assert_eq!(w.refs(b), 0);
        dereference(&mut w, g);
    }
    assert_eq!(w.formations[&0x9001].1, 0, "the formation released with the group");
}

#[test]
fn a_selection_adds_once_sorts_and_stamps_its_changes() {
    let mut w = World::default();
    let a = w.unit(0x10, 5, 7, 0);
    let b = w.unit(0x20, 2, 7, 0);
    let c = w.unit(0x30, 3, 9, 0);
    w.u(c).range = 4.0;
    w.u(b).hit_points = 1; // wounded: after the healthy one of its class
    let g = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    w.current = PLAYER;
    w.selected = g as u64;
    {
        add(&mut w, g, a);
        add(&mut w, g, a);
        add(&mut w, g, b);
        add(&mut w, g, c);
        assert_eq!(len(g), 3);
        assert!(needs_sort_of(g as usize as u64));
        assert_eq!(w.log.iter().filter(|l| *l == "post selection").count(), 3);
        assert_eq!(change_time_of(g as usize as u64), 3);
        sort_units(&mut w, g);
        // range 0 before range 4; in class 7 the healthy unit 5 before the wounded unit 2
        assert_eq!(units(g), vec![a, b, c]);
        assert!(!needs_sort_of(g as usize as u64));
        // a copy moves the references and keeps the counts
        let copy = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
        copy_selection(&mut w, copy, g);
        assert_eq!(units(copy), units(g));
        assert_eq!(w.refs(a), 2);
        assert_eq!(unit_type_count(copy, 7), 2);
        clear(&mut w, copy);
        assert_eq!(w.refs(a), 1);
        dereference(&mut w, copy);
        dereference(&mut w, g);
    }
    assert_eq!((w.refs(a), w.refs(b), w.refs(c)), (0, 0, 0));
}

#[test]
fn the_selection_sorter_follows_its_rules() {
    let base = GroupUnit { class: 1, hit_points: 10, max_hit_points: 10, ..Default::default() };
    let healthy = GroupUnit { id: 9, ..base };
    let wounded = GroupUnit { id: 1, hit_points: 1, ..base };
    assert!(selection_less(&healthy, &wounded) && !selection_less(&wounded, &healthy));
    let a = GroupUnit { id: 1, ..base };
    let b = GroupUnit { id: 2, ..base };
    assert!(selection_less(&a, &b));
    let short = GroupUnit { class: 2, range: 1.0, ..base };
    let long = GroupUnit { class: 3, range: 2.0, ..base };
    assert!(selection_less(&short, &long));
    let small = GroupUnit { class: 2, scale: 1.0, unit_type: 9, ..base };
    let big = GroupUnit { class: 3, scale: 2.0, unit_type: 1, ..base };
    assert!(selection_less(&small, &big));
    let strong = GroupUnit { class: 2, melee: true, attack: 5.0, ..base };
    let weak = GroupUnit { class: 3, attack: 1.0, ..base };
    assert!(selection_less(&strong, &weak));
    let slow = GroupUnit { stats: 1, max_velocity: 1.0, ..base };
    let fast = GroupUnit { stats: 2, max_velocity: 2.0, ..base };
    assert!(velocity_less(&slow, &fast) && !velocity_less(&fast, &slow));
    let few = GroupUnit { stats: 1, hit_points: 2, ..base };
    assert!(velocity_less(&few, &slow));
}

/// A saved game's file of plain values.
#[derive(Default)]
struct File {
    values: VecDeque<(i32, i64, f32)>,
    paths: Vec<u64>,
    loaded: VecDeque<u64>,
}

impl PlayerSaveHost for File {
    fn call(&mut self, op: i32, _index: u32, io: &mut EeUnitsPlayerSaveIo) -> i32 {
        let kind = match op {
            EE_UNITS_PLAYER_SAVE_WRITE_ULONG | EE_UNITS_PLAYER_SAVE_READ_ULONG => 0,
            EE_UNITS_PLAYER_SAVE_WRITE_LONG | EE_UNITS_PLAYER_SAVE_READ_LONG => 1,
            EE_UNITS_PLAYER_SAVE_WRITE_FLOAT | EE_UNITS_PLAYER_SAVE_READ_FLOAT => 2,
            _ => 3,
        };
        match op {
            EE_UNITS_PLAYER_SAVE_WRITE_ULONG | EE_UNITS_PLAYER_SAVE_WRITE_LONG => {
                self.values.push_back((kind, io.i, 0.0))
            }
            EE_UNITS_PLAYER_SAVE_WRITE_FLOAT => self.values.push_back((kind, 0, io.f)),
            EE_UNITS_PLAYER_SAVE_WRITE_BOOL => self.values.push_back((kind, io.b as i64, 0.0)),
            EE_UNITS_PLAYER_SAVE_READ_ULONG
            | EE_UNITS_PLAYER_SAVE_READ_LONG
            | EE_UNITS_PLAYER_SAVE_READ_FLOAT
            | EE_UNITS_PLAYER_SAVE_READ_BOOL => {
                let Some((k, i, f)) = self.values.pop_front() else { return 2 };
                assert_eq!(k, kind, "the read's type is the write's");
                io.i = i;
                io.f = f;
                io.b = i as u8;
            }
            _ => panic!("op {op}"),
        }
        0
    }
}

impl SavedPaths for File {
    fn save_path(&mut self, path: u64) {
        self.paths.push(path);
    }
    fn load_path(&mut self) -> (i32, u64) {
        (0, self.loaded.pop_front().unwrap_or(0))
    }
}

#[test]
fn a_selection_saves_and_repairs_as_the_original() {
    let mut w = World::default();
    let a = w.unit(0x10, 11, 7, 0);
    let b = w.unit(0x20, 12, 7, 0);
    let hot = new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, 1);
    let hot2 = new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, 2);
    w.hot_keys = vec![hot as u64, hot2 as u64];
    let g = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    let mut f = File::default();
    {
        add(&mut w, g, a);
        add(&mut w, g, b);
        set_saved_group(g as usize as u64, hot2 as usize as u64);
        assert_eq!(save(&mut w, g, &mut f), 0);
        let v: Vec<i64> = f.values.iter().map(|x| x.1).collect();
        // the formation kind 0, two ids, the saved group's slot
        assert_eq!(v, vec![0, 2, 11, 12, 1]);
        let l = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
        assert_eq!(load(&mut w, l, &mut f), 0);
        assert_eq!(units(l), vec![11, 12], "ids until RepairPointers");
        assert_eq!(saved_group_of(l as usize as u64) as usize, 1);
        repair_pointers(&mut w, l);
        assert_eq!(units(l), vec![a, b]);
        // the adds forgot the saved group (AddIfAbsent): the repair reads index 0, as the original did
        assert_eq!(saved_group_of(l as usize as u64), hot as usize as u64);
        // none saved: -1; an empty selection keeps it
        let e = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
        let mut f2 = File::default();
        save(&mut w, e, &mut f2);
        assert_eq!(f2.values.back().unwrap().1, u32::MAX as i64);
        let e2 = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
        load(&mut w, e2, &mut f2);
        repair_pointers(&mut w, e2);
        assert_eq!(saved_group_of(e2 as usize as u64), 0);
        for x in [g, l, e, e2, hot, hot2] {
            dereference(&mut w, x);
        }
    }
    assert_eq!((w.refs(a), w.refs(b)), (0, 0));
}

#[test]
fn an_active_group_fills_moves_members_and_finishes() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0);
    let b = w.unit(0x20, 2, 8, 0);
    let c = w.unit(0x30, 3, 9, 0);
    let sel = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    let g = new(&mut w, EE_UNITS_GROUP_KIND_ACTIVE, PLAYER, 0);
    {
        assert_eq!(active_group_fields(g as usize as u64).mAction, 5000);
        for u in [c, b, a] {
            add(&mut w, sel, u);
        }
        // slot 1 takes the odd ids, in the selection's order; sort 1 sorts them slowest first
        fill(&mut w, g, sel, 1, 1);
        assert_eq!(units(g), vec![a, c]);
        assert_eq!(w.u(a).active_group, g as u64);
        assert_eq!(references(g), 3, "its own and its two units'");
        // a second group taking the unit takes it out of the first
        let g2 = new(&mut w, EE_UNITS_GROUP_KIND_ACTIVE, PLAYER, 0);
        w.lists.insert((PLAYER, 0), vec![g as u64]);
        add_member(&mut w, g2, a, true);
        assert_eq!(units(g), vec![c]);
        assert_eq!(w.u(a).active_group, g2 as u64);
        assert_eq!(references(g), 2);
        assert_eq!(active_group_of(&mut w, PLAYER, c), g as u64);
        // the goal, the destinations, the finish
        set_goal(&mut w, g, 0xaa, true);
        assert!(
            active_group_fields(g as usize as u64).mIsQueued && active_group_fields(g as usize as u64).mMovesTogether
        );
        tell_group(&mut w, g, c, [1.0, 2.0, 3.0]);
        assert_eq!(destinations(g), vec![(3, [1.0, 2.0, 3.0])]);
        w.u(c).hit_points = 0;
        validate(&mut w, g);
        assert_eq!(len(g), 0);
        assert!(destinations(g).is_empty());
        assert!(active_group_fields(g as usize as u64).mIsFinished);
        assert!(w.log.contains(&"delete goal 0xaa".to_string()));
        assert_eq!(w.lists[&(PLAYER, 2)], vec![g as u64]);
        assert_eq!(references(g), 2, "its own and the finished list's");
        dereference(&mut w, g);
        dereference(&mut w, g);
        clear(&mut w, g2);
        assert_eq!(w.u(a).active_group, 0);
        dereference(&mut w, g2);
        dereference(&mut w, sel);
    }
    assert_eq!((w.refs(a), w.refs(b), w.refs(c)), (0, 0, 0));
}

#[test]
fn clusters_split_by_continent_air_and_distance() {
    let mut w = World::default();
    let near1 = w.unit(0x10, 1, 7, 0);
    let near2 = w.unit(0x20, 2, 7, 0);
    let far = w.unit(0x30, 3, 7, 0);
    let flyer = w.unit(0x40, 4, 7, 0);
    let building = w.unit(0x50, 5, 7, 0);
    w.u(near1).tile_x = 10;
    w.u(near1).tile_y = 10;
    w.u(near2).tile_x = 12;
    w.u(near2).tile_y = 13;
    w.u(far).tile_x = 40;
    w.u(far).tile_y = 40;
    w.u(flyer).domains = 1;
    w.u(building).land_building = true;
    let clusters = make_clusters(&mut w, &[near1, near2, far, flyer, building], 10, true);
    assert_eq!(clusters.len(), 4);
    // from the last unit: the far one first, then near2 with near1 joining it
    assert_eq!((clusters[0].kind, clusters[0].units.clone()), (1, vec![far]));
    assert_eq!((clusters[1].kind, clusters[1].units.clone()), (1, vec![near2, near1]));
    assert_eq!((clusters[1].left, clusters[1].right, clusters[1].top, clusters[1].bottom), (10, 12, 10, 13));
    assert_eq!((clusters[2].kind, clusters[2].units.clone()), (3, vec![building]));
    assert_eq!((clusters[3].kind, clusters[3].units.clone()), (2, vec![flyer]));
    // other terrain flags make another cluster
    w.flags.insert(near1, [0; 17]);
    let clusters = make_clusters(&mut w, &[near1, near2], 10, true);
    assert_eq!(clusters.len(), 2);
}

#[test]
fn path_requests_wait_follow_and_cancel() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0);
    let b = w.unit(0x20, 2, 7, 0);
    let g = new(&mut w, EE_UNITS_GROUP_KIND_ACTIVE, PLAYER, 0);
    {
        add(&mut w, g, a);
        add(&mut w, g, b);
        set_goal_raw(g as usize as u64, 0x77);
        assert!(request_paths(&mut w, g, &units(g)));
        assert_eq!(w.log[0], "request 80 (2, 2) (9, 3)");
        let r = requests(g);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, 41);
        assert_eq!(r[0].1.unit_ids, vec![1, 2], "the cluster's units (from the last) reversed");
        let path = r[0].1.path;
        assert_eq!(w.paths[&path].refs, 1, "the request's reference");
        assert_eq!(path_of_unit(g, 1), path);
        // not found yet: kept; found: followed and dropped
        move_along_found_paths(&mut w, g);
        assert_eq!(requests(g).len(), 1);
        w.paths.get_mut(&path).unwrap().done = true;
        move_along_found_paths(&mut w, g);
        assert!(requests(g).is_empty());
        assert_eq!(w.paths[&path].refs, 0);
        // the units by id from the last: b then a; the inner steps' centres (1.5, 1.5) and (5.5, 2.5)
        assert_eq!(w.group_paths.len(), 2);
        assert_eq!(w.group_paths[0].0, a);
        assert_eq!(w.group_paths[0].1.len(), 2);
        // removing every unit of a request cancels it
        request_all_paths(&mut w, g);
        let path = requests(g)[0].1.path;
        remove_unit(&mut w, g, a);
        remove_unit(&mut w, g, b);
        assert!(requests(g).is_empty());
        assert!(w.log.contains(&format!("cancel {path:#x}")));
        assert_eq!(w.paths[&path].refs, 0);
        dereference(&mut w, g);
    }
}

#[test]
fn active_groups_save_load_and_restore() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0b1);
    let b = w.unit(0x20, 2, 9, 0b10);
    let g = new(&mut w, EE_UNITS_GROUP_KIND_ACTIVE, PLAYER, 0);
    {
        add_member(&mut w, g, a, false);
        base_add(&mut w, g, b);
        with_fields_mut(g as usize as u64, |f| {
            f.mAction = 77;
            f.mSpeed = 2.5;
            f.mIsQueued = true;
        });
        tell_group(&mut w, g, b, [4.0, 5.0, 6.0]);
        set_goal_raw(g as usize as u64, 0x77);
        request_all_paths(&mut w, g);
        w.lists.insert((PLAYER, 0), vec![g as u64]);
        let mut f = File::default();
        save_all(&mut w, &mut f);
        let path = requests(g)[0].1.path;
        assert_eq!(f.paths, vec![path]);
        // the loaded request is a new one with one reference
        w.paths.insert(0x7777, Path { id: 99, refs: 1, ..Default::default() });
        f.loaded.push_back(0x7777);
        let mut lists = load_all(&mut w, &mut f).expect("loaded");
        assert!(f.values.is_empty(), "every value read back");
        assert_eq!(lists.len(), 4, "two players' running and pending lists");
        assert_eq!(lists[0].len(), 1);
        let s = &lists[0][0];
        assert_eq!(s.units, vec![(1, true), (2, false)]);
        assert_eq!(s.type_counts, vec![(7, 1), (9, 1)]);
        assert_eq!((s.kind_flags, s.action), (0b11, 77));
        assert_eq!(s.destinations, vec![(2, [4.0, 5.0, 6.0])]);
        assert_eq!(s.values[0], 2.5);
        assert_eq!(s.flags, [false, true, false, false]);
        assert_eq!(s.requests[0].unit_ids, vec![1, 2]);
        assert_eq!(s.formation.heading, 1.5);
        w.lists.clear();
        restore_all(&mut w, &mut lists);
        let r = w.lists[&(PLAYER, 0)][0] as G;
        assert_eq!(units(r), vec![a, b]);
        assert_eq!(w.u(a).active_group, r as u64);
        assert_eq!(type_counts(r), vec![(7, 1), (9, 1)]);
        assert_eq!(active_group_fields(r as usize as u64).mAction, 77);
        assert!(active_group_fields(r as usize as u64).mIsQueued);
        assert_eq!(destinations(r), vec![(2, [4.0, 5.0, 6.0])]);
        assert_eq!(requests(r)[0].1.path, 0x7777);
        assert_eq!(w.paths[&0x7777].refs, 1, "the group request's reference");
        assert!(w.log.iter().any(|l| l.starts_with("await 99")));
        // the search resolved: the rebuilt request replaces the loaded one; the wait's group reference released
        w.paths.insert(0x7778, Path { id: 99, refs: 1, ..Default::default() });
        let before = references(r);
        path_resolved(&mut w, r, 41, 0x7778);
        assert_eq!(requests(r)[0].1.path, 0x7778);
        assert_eq!(w.paths[&0x7777].refs, 0);
        assert_eq!(references(r), before - 1);
    }
}

#[test]
fn the_players_groups_finish_release_and_validate() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0);
    let empty = new(&mut w, EE_UNITS_GROUP_KIND_ACTIVE, PLAYER, 0);
    let busy = new(&mut w, EE_UNITS_GROUP_KIND_ACTIVE, PLAYER, 0);
    {
        add_member(&mut w, busy, a, false);
        w.lists.insert((PLAYER, 0), vec![empty as u64, busy as u64]);
        // the empty running group finishes (referenced by the finished list), then is released twice and dropped
        removals_done(&mut w, PLAYER);
        assert_eq!(w.lists[&(PLAYER, 0)], vec![busy as u64]);
        assert!(!w.lists.contains_key(&(PLAYER, 2)));
        assert_eq!(references(busy), 2);
        // validation: a dead unit leaves the running group, which finishes
        w.selections = [
            new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0) as u64,
            new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0) as u64,
        ];
        w.hot_keys = (0..20).map(|i| new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, i + 1) as u64).collect();
        w.u(a).hit_points = 0;
        validate_player(&mut w, PLAYER);
        assert_eq!(w.slot_reads, 1);
        assert_eq!(len(busy), 0);
        assert_eq!(w.lists[&(PLAYER, 2)], vec![busy as u64]);
        clear_selections(&mut w, PLAYER);
        release_running(&mut w, PLAYER);
        assert!(!w.lists.contains_key(&(PLAYER, 0)));
        release_others(&mut w, PLAYER);
        assert_eq!(w.slot_reads, 2);
    }
    assert_eq!(w.refs(a), 0);
    assert!(w.formations.values().all(|f| f.1 == 0), "every group released its formation");
}

impl crate::units::selection::SelectionHost for World {
    fn player_unit(&mut self, _player: u64, id: i64) -> u64 {
        self.world_unit(id)
    }
    fn selectable(&mut self, _unit: u64) -> bool {
        true
    }
    fn has_doppelganger(&mut self, _player: u64, _unit: u64) -> bool {
        false
    }
    fn executing_local_selection(&mut self) -> bool {
        true
    }
    fn play_sound(&mut self, _player: u64, unit: u64, which: u32) {
        self.log.push(format!("sound {which} {unit:#x}"));
    }
    fn acknowledgement_delay(&mut self) -> u32 {
        5
    }
    fn viewed_unit(&mut self, _player: u64) -> u64 {
        self.viewed
    }
    fn set_viewed_unit(&mut self, _player: u64, unit: u64) {
        self.viewed = unit;
    }
    fn sees_all(&mut self, _player: u64) -> bool {
        false
    }
    fn acknowledged(&mut self, _player: u64) -> (i32, i32) {
        self.acks
    }
    fn set_acknowledged(&mut self, _player: u64, group: i32, time: i32) {
        self.acks = (group, time);
    }
    fn select_pick(&mut self, _player: u64, ids: &[u32]) -> Vec<u32> {
        ids.iter().copied().filter(|i| i % 2 == 1).collect()
    }
}

#[test]
fn the_selection_members_select_view_toggle_and_acknowledge() {
    use crate::units::selection as sel;
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0);
    let b = w.unit(0x20, 2, 7, 0);
    let c = w.unit(0x30, 3, 7, 0);
    for u in [a, b, c] {
        w.u(u).has_tile_node = true;
        w.u(u).built = true;
    }
    let foreign = w.unit(0x40, 4, 7, 0);
    w.u(foreign).player = OTHER_PLAYER;
    w.selections = [
        new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0) as u64,
        new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0) as u64,
    ];
    let g = w.selections[0] as G;
    {
        // the pick keeps the odd ids; the last plays its sound
        sel::select_units(&mut w, PLAYER, &[1, 2, 3]);
        assert_eq!(units(g), vec![a, c]);
        assert_eq!(w.log.last().unwrap(), &format!("sound 0 {c:#x}"));
        // toggling removes the selected ones and adds the others
        sel::add_units(&mut w, PLAYER, &[1, 2], true);
        assert_eq!(units(g), vec![c, b]);
        // a foreign unit is refused while own units are selected, and only viewed when none are
        assert!(!sel::try_select_unit(&mut w, PLAYER, foreign, true));
        clear(&mut w, g);
        assert!(sel::try_select_unit(&mut w, PLAYER, foreign, true));
        assert_eq!(w.viewed, foreign);
        assert_eq!(w.refs(foreign), 1);
        // selecting own units again drops the viewed one
        sel::select_unit(&mut w, PLAYER, 1, true, true);
        assert_eq!(w.viewed, 0);
        assert_eq!(w.refs(foreign), 0);
        assert_eq!(units(g), vec![a]);
        // a new selection for another player's unit
        sel::add_unit_to_selected(&mut w, PLAYER, 4, true);
        assert!(units(g).is_empty());
        assert_eq!(w.viewed, foreign);
        sel::deselect_unit(&mut w, PLAYER, foreign);
        assert_eq!(w.viewed, 0);
        // the acknowledgement: once per delay for the same selection
        w.log.clear();
        let change = change_time_of(g as usize as u64);
        w.acks = (change, w.time + 1);
        sel::play_acknowledgement(&mut w, PLAYER, a);
        assert!(w.log.is_empty(), "within the delay");
        w.acks = (change - 1, 0);
        sel::play_acknowledgement(&mut w, PLAYER, a);
        assert_eq!(w.log, vec![format!("sound 1 {a:#x}")]);
        assert_eq!(w.acks.0, change);
        for s in w.selections {
            dereference(&mut w, s as G);
        }
    }
}

impl crate::units::selection::UpgradesHost for World {
    fn class_count(&mut self) -> u64 {
        1
    }
    fn upgrade(&mut self, _player: u64, _class: u64) -> u64 {
        0x900
    }
    fn upgrade_values(&mut self, _upgrade: u64) -> (i32, i32, i32, i64) {
        self.upgrade_values
    }
    fn init_upgrade(&mut self, _upgrade: u64) {
        self.upgrade_values = (20, 30, 0, 7);
    }
    fn flight_time(&mut self, _complex: u64) -> i32 {
        5
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        self.log.push(format!("hp {unit:#x} {value}"));
    }
    fn set_flight_time(&mut self, complex: u64, value: i32) {
        self.log.push(format!("flight {complex:#x} {value}"));
    }
    fn make_area_effects(&mut self, complex: u64) {
        self.log.push(format!("effects {complex:#x}"));
    }
    fn add_civilization_upgrades(&mut self, _player: u64) {
        self.log.push("civ".into());
    }
}

#[test]
fn refreshed_upgrades_rescale_the_classes_units() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0);
    w.u(a).built = true;
    w.u(a).hit_points = 7;
    let other = w.unit(0x20, 2, 9, 0);
    let _ = other;
    // hit points 10 -> 30, flight time 10 -> 20: 7 / 10 * 30 = 21, 5 / 10 * 20 = 10
    w.upgrade_values = (10, 10, 0, 7);
    crate::units::selection::refresh_upgrades(&mut w, PLAYER);
    assert_eq!(w.log, vec!["hp 0x10 21", "flight 0x10 10", "civ"]);
    // unchanged: only the civilization's upgrades
    w.log.clear();
    crate::units::selection::refresh_upgrades(&mut w, PLAYER);
    assert_eq!(w.log, vec!["civ"]);
}

#[test]
fn the_player_group_lists_keep_the_vectors_order() {
    use crate::units::group_obj::EeUnitsPlayerGroups;
    let mut l = EeUnitsPlayerGroups::default();
    l.push(1, 0x10);
    l.push(1, 0x20);
    l.push(0, 0x30);
    l.start_pending();
    assert_eq!(l.get(0), &[0x30, 0x10, 0x20]);
    // the pending groups stay until ReleasePendingUnits
    assert_eq!(l.get(1), &[0x10, 0x20]);
    l.push(0, 0x10);
    l.erase_first(0, 0x10);
    assert_eq!(l.get(0), &[0x30, 0x20, 0x10]);
    l.erase_first(0, 0x99);
    assert_eq!(l.get(0).len(), 3);
    l.clear(1);
    assert!(l.get(1).is_empty());
    // an unknown list is empty and takes nothing
    l.push(7, 1);
    assert!(l.get(7).is_empty());
    // the C ABI over a box
    let p = crate::units::group_obj::ee_units_player_groups_new();
    unsafe {
        crate::units::group_obj::ee_units_player_groups_push(&mut *p, 2, 0x40 as *mut _);
        assert_eq!(crate::units::group_obj::ee_units_player_groups_len(&*p, 2), 1);
        assert_eq!(crate::units::group_obj::ee_units_player_groups_at(&*p, 2, 0) as usize, 0x40);
        assert!(crate::units::group_obj::ee_units_player_groups_at(&*p, 2, 1).is_null());
        crate::units::group_obj::ee_units_player_groups_push(&mut *p, 1, 0x50 as *mut _);
        crate::units::group_obj::ee_units_player_groups_do(&mut *p, 0);
        assert_eq!(crate::units::group_obj::ee_units_player_groups_len(&*p, 0), 1);
        crate::units::group_obj::ee_units_player_groups_do(&mut *p, 1);
        assert_eq!(crate::units::group_obj::ee_units_player_groups_len(&*p, 1), 0);
        drop(Box::from_raw(p));
    }
}

// ---- the player's bodies (player_body.rs) over the same world

impl crate::units::player_body::PlayerBodyHost for World {
    fn body(&mut self, op: i32, _player: u64, a: u64, b: i64, c: i64) -> i64 {
        use crate::units::player_body::*;
        self.log.push(format!("body {op} {a:#x} {b} {c}"));
        match op {
            EE_UNITS_PLAYER_BODY_UNIT_REFERENCE => *self.refs.entry(a).or_insert(0) += 1,
            EE_UNITS_PLAYER_BODY_UNIT_DEREFERENCE => *self.refs.entry(a).or_insert(0) -= 1,
            EE_UNITS_PLAYER_BODY_SET_ACTIVE => self.selections[0] = a,
            EE_UNITS_PLAYER_BODY_SET_SELECTED => self.selections[1] = a,
            EE_UNITS_PLAYER_BODY_SET_HOT_KEY => {
                if self.hot_keys.len() <= b as usize {
                    self.hot_keys.resize(b as usize + 1, 0);
                }
                self.hot_keys[b as usize] = a;
            }
            EE_UNITS_PLAYER_BODY_SET_VIEWED => self.viewed = a,
            EE_UNITS_PLAYER_BODY_SELECTED_VIEWED => return self.selected_viewed as i64,
            EE_UNITS_PLAYER_BODY_SET_SELECTED_VIEWED => self.selected_viewed = a,
            EE_UNITS_PLAYER_BODY_NEXT_COMPLEX => {
                let i = if a == 0 {
                    0
                } else {
                    self.complex_order.iter().position(|&u| u == a).map_or(usize::MAX, |i| i + 1)
                };
                return self.complex_order.get(i).map_or(0, |&u| u as i64);
            }
            _ => {}
        }
        self.body_answers.get_mut(&op).and_then(|q| q.pop_front()).unwrap_or(0)
    }
    fn body_swaps(&mut self, op: i32, _player: u64, a: u64, b: i64, swaps: u64) {
        self.log.push(format!("swaps {op} {a:#x} {b} {swaps:#x}"));
    }
    fn reset_record(&mut self, _player: u64, part: u32) {
        self.log.push(format!("record {part}"));
    }
    fn reset_fields(&mut self, _player: u64, starting_citizens: i32, mining_limit: i32) {
        self.log.push(format!("fields {starting_citizens} {mining_limit}"));
    }
    fn list_op(&mut self, _player: u64, list: u32, op: ListOp) -> u64 {
        match op {
            ListOp::Len | ListOp::At(_) | ListOp::Has(_) => {}
            ListOp::Clear(release) => self.log.push(format!("list clear {list} {release}")),
            _ => self.log.push(format!("list {list} {op:?}")),
        }
        let l = self.body_lists.entry(list).or_default();
        crate::units::player_lists::apply_vec(l, list, op)
    }
    fn patrol_id(&mut self, group: u64) -> u64 {
        group >> 4
    }
    fn off_map(&mut self, _player: u64, what: u32) {
        self.log.push(format!("off map {what}"));
    }
    fn patrol_repair(&mut self, group: u64) {
        self.log.push(format!("patrol repair {group:#x}"));
    }
    fn adopt_town_patrol(&mut self, _player: u64, town: u64) -> bool {
        self.log.push(format!("adopt {town:#x}"));
        false
    }
}

fn bodies(log: &[String]) -> Vec<String> {
    const KEPT: [&str; 6] = ["body ", "swaps ", "record", "fields", "list ", "post"];
    log.iter().filter(|l| KEPT.iter().any(|k| l.starts_with(k))).cloned().collect()
}

#[test]
fn a_selection_message_runs_on_the_network_selection() {
    use crate::units::player_body::*;
    let mut w = World::default();
    let active = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    let selected = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    let viewed = w.unit(0x10, 1, 7, 0);
    w.viewed = viewed;
    w.log.clear();
    execute_selection_message(&mut w, PLAYER, 0x777);
    assert_eq!(w.selections, [active as u64, selected as u64]);
    let (a, s) = (active as u64, selected as u64);
    assert_eq!(
        bodies(&w.log),
        vec![
            format!("body {EE_UNITS_PLAYER_BODY_UNIT_REFERENCE} 0x10 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_ACTIVE} {s:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_EXECUTING_LOCAL} 0x0 1 0"),
            format!("body {EE_UNITS_PLAYER_BODY_EXECUTE} 0x777 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_EXECUTING_LOCAL} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_SELECTED} {s:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_ACTIVE} {a:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SELECTED_VIEWED} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_SELECTED_VIEWED} 0x10 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UNIT_REFERENCE} 0x10 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UNIT_DEREFERENCE} 0x10 0 0"),
        ]
    );
    // the viewed unit kept; the selection's viewed unit holds the one reference left
    assert_eq!(w.viewed, 0x10);
    assert_eq!(w.selected_viewed, 0x10);
    assert_eq!(w.refs[&0x10], 1);
    set_selected_viewed_unit(&mut w, PLAYER, 0);
    assert_eq!(w.refs[&0x10], 0);
    assert_eq!(w.selected_viewed, 0);
}

#[test]
fn swapped_units_move_through_the_selection_and_hot_keys() {
    use crate::units::player_body::*;
    let mut w = World::default();
    let old = w.unit(0x10, 1, 7, 0);
    let new_unit = w.unit(0x20, 2, 7, 0);
    let foreign = w.unit(0x30, 3, 7, 0);
    w.u(old).player = PLAYER;
    w.u(new_unit).player = PLAYER;
    w.u(foreign).player = OTHER_PLAYER;
    let active = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    let selected = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    w.hot_keys = (0..20).map(|i| new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, i + 1) as u64).collect();
    let (h3, h4, h5) = (w.hot_keys[3] as G, w.hot_keys[4] as G, w.hot_keys[5] as G);
    {
        add(&mut w, active, old);
        add(&mut w, h3, old);
        add(&mut w, h5, old);
    }
    w.complex_order = vec![old, new_unit];
    w.current = PLAYER;
    w.log.clear();
    units_swapped(&mut w, PLAYER, &[(0, new_unit), (old, new_unit)], 0x999);
    {
        assert!(!contains(active, old) && contains(active, new_unit));
        assert!(contains(selected, new_unit));
        assert!(contains(h3, new_unit) && contains(h5, new_unit));
        assert!(!contains(h4, new_unit));
    }
    let b = bodies(&w.log);
    assert_eq!(
        b[..6],
        [
            format!("body {EE_UNITS_PLAYER_BODY_NEXT_COMPLEX} 0x0 0 0"),
            format!("swaps {EE_UNITS_PLAYER_BODY_REPLACE_UNITS} 0x10 0 0x999"),
            format!("body {EE_UNITS_PLAYER_BODY_NEXT_COMPLEX} 0x10 0 0"),
            format!("swaps {EE_UNITS_PLAYER_BODY_REPLACE_UNITS} 0x20 0 0x999"),
            format!("body {EE_UNITS_PLAYER_BODY_NEXT_COMPLEX} 0x20 0 0"),
            format!("swaps {EE_UNITS_PLAYER_BODY_ATC_REPLACE} 0x0 0 0x999"),
        ]
    );
    // the pair without an old unit skipped (the groups' own posts: the selection's removal and add, the two hot-key
    // groups'); the local player's post; the wall test answered 0: no site
    let tail: Vec<String> = b.iter().filter(|l| !l.starts_with("swaps") && !l.contains(" 11 ")).cloned().collect();
    assert_eq!(
        tail,
        vec![
            "post selection".to_string(),
            "post selection".to_string(),
            "post saved 4".to_string(),
            "post saved 4".to_string(),
            "post saved 6".to_string(),
            "post saved 6".to_string(),
            "post selection".to_string(),
            format!("body {EE_UNITS_PLAYER_BODY_UNBUILT_WALL} 0x20 0 0"),
            format!("list {EE_UNITS_LISTS_WONDERS} {:?}", ListOp::Replace(0x10, 0x20)),
        ]
    );
    // a foreign new unit leaves the groups without joining them; an unbuilt wall becomes a site
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_UNBUILT_WALL, [1].into());
    w.log.clear();
    units_swapped(&mut w, PLAYER, &[(new_unit, foreign)], 0x999);
    {
        assert!(!contains(active, new_unit) && !contains(active, foreign));
        assert!(!contains(h3, foreign));
    }
    assert!(w.log.contains(&format!("list {EE_UNITS_LISTS_SITES} {:?}", ListOp::Add(0x30))));
}

#[test]
fn reset_makes_the_groups_and_runs_the_record_in_order() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_CLASS_COUNT, [2, 2].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_ATC_NEW, [0xa1, 0xa2, 0xa3, 0xa4].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_WORLD_LONG, [5, 3].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_EFFECT, [0xe1, 0, 0xe3].into());
    w.viewed = w.unit(0x10, 1, 7, 0);
    w.refs.insert(0x10, 1);
    reset(&mut w, PLAYER);
    assert_eq!(w.hot_keys.len(), 20);
    assert_ne!(w.selections[0], w.selections[1]);
    assert_eq!(w.viewed, 0);
    assert_eq!(w.refs[&0x10], 0);
    let hot = format!("body {EE_UNITS_PLAYER_BODY_SET_HOT_KEY} ");
    let ops: Vec<String> = bodies(&w.log).into_iter().filter(|l| !l.starts_with(&hot)).collect();
    let (a, s) = (w.selections[0], w.selections[1]);
    assert_eq!(
        ops,
        vec![
            format!("body {EE_UNITS_PLAYER_BODY_SET_ACTIVE} {a:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_SELECTED} {s:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UNIT_DEREFERENCE} 0x10 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_VIEWED} 0x0 0 0"),
            "record 0".to_string(),
            format!("body {EE_UNITS_PLAYER_BODY_STATS_CLEAR} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_STATS_NAME} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_STORE_TABLE} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_CLASS_COUNT} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UPGRADES_RESIZE} 0x0 2 0"),
            format!("body {EE_UNITS_PLAYER_BODY_CLASS_COUNT} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UPGRADE_NEW} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UPGRADE_NEW} 0x0 1 0"),
            format!("body {EE_UNITS_PLAYER_BODY_TECH_NEW} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_TECH_COPY} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_NEW} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_SET} 0xa1 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_NEW} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_SET} 0xa2 1 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_NEW} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_SET} 0xa3 2 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_NEW} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_ATC_SET} 0xa4 3 0"),
            format!("body {EE_UNITS_PLAYER_BODY_WORLD_LONG} 0x0 48 0"),
            format!("body {EE_UNITS_PLAYER_BODY_WORLD_LONG} 0x0 22 0"),
            "fields 5 3".to_string(),
            format!("body {EE_UNITS_PLAYER_BODY_HEALED_CLEAR} 0x0 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_EVENTS_CLEAR} 0x0 1 0"),
            "record 1".to_string(),
            format!("body {EE_UNITS_PLAYER_BODY_EFFECT} 0x0 271 0"),
            format!("body {EE_UNITS_PLAYER_BODY_MEDIA_LOAD} 0xe1 0 0"),
            format!("list {EE_UNITS_LISTS_MEDIA} {:?}", ListOp::Add(0xe1)),
            format!("body {EE_UNITS_PLAYER_BODY_EFFECT} 0x0 274 0"),
            format!("body {EE_UNITS_PLAYER_BODY_EFFECT} 0x0 275 0"),
            format!("body {EE_UNITS_PLAYER_BODY_MEDIA_LOAD} 0xe3 0 0"),
            format!("list {EE_UNITS_LISTS_MEDIA} {:?}", ListOp::Add(0xe3)),
        ]
    );
}

#[test]
fn repair_pointers_answers_the_air_traffic_then_the_events() {
    use crate::units::player_body::*;
    let mut w = World::default();
    let active = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    let selected = new(&mut w, EE_UNITS_GROUP_KIND_SELECTED, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    w.hot_keys = (0..20).map(|i| new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, i + 1) as u64).collect();
    let site = w.unit(0x40, 9, 7, 0);
    w.u(site).has_tile_node = true;
    w.u(site).complex = 0x40;
    w.body_lists.insert(crate::units::player_lists::EE_UNITS_LISTS_SITE_IDS, vec![9, 77]);
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_ATC_REPAIR, [0, 0, 0, 3].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_EVENTS_REPAIR, [7].into());
    w.body_lists.insert(EE_UNITS_LISTS_TOWNS, vec![0x50, 0x60]);
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TOWN_PATROL, [0, 1].into());
    // the player's id (PLAYER >> 8) is past 0: its towns come back as saved
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_MAKE_SAVED_TOWNS, [1].into());
    assert_eq!(repair_pointers(&mut w, PLAYER, 0, 0x100), 7);
    let b = bodies(&w.log);
    assert!(b.contains(&format!("list {EE_UNITS_LISTS_SITES} {:?}", ListOp::Add(0x40))));
    // the second town (0x60) is asked first and refreshed; the first answered patrolled
    assert!(b.contains(&format!("body {EE_UNITS_PLAYER_BODY_TOWN_REFRESH} 0x60 0 0")));
    assert!(!b.contains(&format!("body {EE_UNITS_PLAYER_BODY_TOWN_REFRESH} 0x50 0 0")));
    // a newer save repairs the off-map records instead of rescanning the units
    assert!(w.log.contains(&"off map 3".to_string()));
    // no capitol: the capitol allowed; the settlement not obsolete: settlement and town center off
    assert!(b.contains(&format!("body {EE_UNITS_PLAYER_BODY_TECH_ALLOW} 0x0 1053 1")));
    assert!(b.contains(&format!("body {EE_UNITS_PLAYER_BODY_TECH_ALLOW} 0x0 1028 0")));
    assert!(b.contains(&format!("body {EE_UNITS_PLAYER_BODY_TECH_ALLOW} 0x0 1025 0")));
    assert_eq!(b.last().unwrap(), &format!("body {EE_UNITS_PLAYER_BODY_RECOUNT_HEROES} 0x0 0 0"));
    // the air traffic's 3 kept the active selection's repair out: the hot-key groups' only
    let blink = format!("body {EE_UNITS_PLAYER_BODY_CIV_BLINK} ");
    assert!(!b.iter().any(|l| l.starts_with(&blink)));
}

#[test]
fn the_stranded_units_die_and_the_media_unload_last_first() {
    use crate::units::player_body::*;
    use crate::units::player_lists::{EE_UNITS_LISTS_MEDIA, EE_UNITS_LISTS_STRANDED};
    let mut w = World::default();
    w.body_lists.insert(EE_UNITS_LISTS_STRANDED, vec![0x10, 0, 0x20]);
    kill_stranded_units(&mut w, PLAYER);
    assert_eq!(
        bodies(&w.log),
        vec![
            format!("body {EE_UNITS_PLAYER_BODY_KILL} 0x20 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_KILL_UNIT} 0x20 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UNIT_DEREFERENCE} 0x20 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_KILL} 0x10 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_KILL_UNIT} 0x10 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_UNIT_DEREFERENCE} 0x10 0 0"),
            format!("list clear {EE_UNITS_LISTS_STRANDED} false"),
        ]
    );
    w.log.clear();
    w.body_lists.insert(EE_UNITS_LISTS_MEDIA, vec![0xa, 0xb]);
    unload_all_media(&mut w, PLAYER);
    assert_eq!(
        bodies(&w.log),
        vec![
            format!("body {EE_UNITS_PLAYER_BODY_MEDIA_UNLOAD} 0xb 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_MEDIA_UNLOAD} 0xa 0 0"),
            format!("list clear {EE_UNITS_LISTS_MEDIA} false"),
        ]
    );
}

#[test]
fn the_sight_pulse_raises_then_drops_each_units_sight() {
    use crate::units::player_body::*;
    let mut w = World::default();
    let u = w.unit(0x10, 7, 9, 0);
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_LINE_OF_SIGHT, [2.5f32.to_bits() as i64].into());
    pulse_sight(&mut w, PLAYER, true, 10.0, 7);
    let s = 7.5f32.to_bits();
    assert_eq!(
        bodies(&w.log),
        vec![
            format!("body {EE_UNITS_PLAYER_BODY_LINE_OF_SIGHT} {u:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_COMPLEX_SIGHT_OFF} {u:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_SIGHT} {u:#x} {s} 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SIGHT_ON} {u:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_COMPLEX_SIGHT_OFF} {u:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SIGHT_ZERO} {u:#x} 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SIGHT_ON} {u:#x} 0 0"),
        ]
    );
    // no unit of the id: nothing
    w.log.clear();
    pulse_sight(&mut w, PLAYER, true, 10.0, 8);
    assert!(bodies(&w.log).is_empty());
}

#[test]
fn a_waterless_map_forbids_the_water_techs_and_a_space_map_adds_the_hot_key() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_IS_LOCAL, [1, 1].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_WATERLESS, [1].into());
    apply_map_restrictions(&mut w, PLAYER);
    let b = bodies(&w.log);
    assert_eq!(b[1], format!("body {EE_UNITS_PLAYER_BODY_HOT_KEY_REMOVE} 0x0 0 0"));
    for t in [2023, 10007, 3047, 1022] {
        assert!(b.contains(&format!("body {EE_UNITS_PLAYER_BODY_TECH_ALLOW} 0x0 {t} 0")));
    }
    // a space map (NOT_SPACE answered 0): the local player's Ctrl+D selects the space docks
    assert_eq!(b.last().unwrap(), &format!("body {EE_UNITS_PLAYER_BODY_HOT_KEY_ADD} 0x0 728 0"));
}

#[test]
fn the_camouflage_power_times_the_idle_units_of_its_set() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_HAS_CAMOUFLAGE, [1, 1].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_CAMOUFLAGE_SET, [0x77, 0x77, 0x77, 0x77].into());
    // two units: 0x10 (complex 0x11, in the set, idle), 0x20 (no complex unit)
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_NEXT_UNIT, [0x10, 0x20, 0, 0x10, 0x20, 0].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_COMPLEX_OF, [0x11, 0, 0x11, 0].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_SET_HAS, [1, 1].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_COMMAND_TYPE, [5000].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_WORLD_LONG, [12].into());
    camouflage(&mut w, PLAYER, true);
    assert!(w.log.contains(&format!("body {EE_UNITS_PLAYER_BODY_SET_CAMOUFLAGE_TIMER} 0x11 12 0")));
    w.log.clear();
    camouflage(&mut w, PLAYER, false);
    let b = bodies(&w.log);
    let n = b.iter().position(|l| l.starts_with(&format!("body {EE_UNITS_PLAYER_BODY_CLOAKABLE_OFF} "))).unwrap();
    assert_eq!(
        b[n..n + 4],
        [
            format!("body {EE_UNITS_PLAYER_BODY_CLOAKABLE_OFF} 0x11 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_CLOAKED_OFF} 0x11 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_SET_CAMOUFLAGE_TIMER} 0x11 0 0"),
            format!("body {EE_UNITS_PLAYER_BODY_CLEAR_U32C} 0x11 0 0"),
        ]
    );
    // without the power nothing is asked past it
    w.log.clear();
    camouflage(&mut w, PLAYER, true);
    assert_eq!(bodies(&w.log).len(), 1);
}

#[test]
fn the_nearest_site_the_passability_and_the_team() {
    use crate::units::player_body::*;
    let mut w = World::default();
    // the unit at (10, 10); sites at (19, 10) (81), (13, 14) (25), (15, 13) (34)
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TILE_X, [10, 19, 13, 15].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TILE_Y, [10, 10, 14, 13].into());
    w.body_lists.insert(EE_UNITS_LISTS_SITES, vec![0xa, 0xb, 0xc]);
    assert_eq!(nearest_construction_site(&mut w, PLAYER, 0x10), 0xb);
    // a site 10 tiles off (100) is not near
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TILE_X, [0, 10].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TILE_Y, [0, 0].into());
    w.body_lists.insert(EE_UNITS_LISTS_SITES, vec![0xa]);
    assert_eq!(nearest_construction_site(&mut w, PLAYER, 0x10), 0);
    // land and deep water and space: 4 | 2 | 8
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_CLASS_STATS, [0x99].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TERRAIN_MASK, [1 | 2 | 0x1000].into());
    assert_eq!(citizen_passability(&mut w, PLAYER), 14);
    assert_eq!(citizen_passability(&mut w, PLAYER), 0);
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TEAM_COUNT, [3].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_TEAM_HAS, [0, 1].into());
    assert_eq!(team_index(&mut w, PLAYER), 1);
    // the patrol of id 3 (the mock's id: the address >> 4)
    w.body_lists.insert(EE_UNITS_LISTS_PATROLS, vec![0x20, 0x30]);
    assert_eq!(patrol_group(&mut w, PLAYER, 3), 0x30);
}

#[test]
fn the_complex_unit_walk_skips_the_plain_units() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_LAST_UNIT, [1].into());
    // the first unit 0x10 is plain; its next 0x20 has the complex unit 0x20
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_NEXT_UNIT, [0x10, 0x20].into());
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_COMPLEX_OF, [0, 0x20].into());
    assert_eq!(next_complex_unit(&mut w, PLAYER, 0), 0x20);
    // no last unit: none
    assert_eq!(next_complex_unit(&mut w, PLAYER, 0), 0);
    // the damage of an enemy: combat
    w.log.clear();
    w.body_answers.insert(EE_UNITS_PLAYER_BODY_ENEMY_OF, [1].into());
    damage_taken(&mut w, PLAYER, 2, 30);
    assert_eq!(bodies(&w.log).last().unwrap(), &format!("body {EE_UNITS_PLAYER_BODY_SET_COMBAT} 0x0 2 0"));
    // gaia's damage counts only
    w.log.clear();
    damage_taken(&mut w, PLAYER, 0, 30);
    assert_eq!(bodies(&w.log), vec![format!("body {EE_UNITS_PLAYER_BODY_DAMAGE_ADD} 0x0 0 30")]);
}

#[test]
fn clearing_a_group_observes_members_appended_by_a_release_callback() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 1);
    let b = w.unit(0x20, 2, 9, 2);
    let g = new(&mut w, EE_UNITS_GROUP_KIND_SAVED, PLAYER, 0);
    add(&mut w, g, a);
    w.append_on_release = Some((g, b));
    clear(&mut w, g);
    assert!(w.append_on_release.is_none());
    assert_eq!((w.refs(a), w.refs(b)), (0, 0));
    assert!(units(g).is_empty());
    assert!(type_counts(g).is_empty());
    assert_eq!(kind_flags_of(g as u64), 0);
    dereference(&mut w, g);
}

#[test]
fn live_validation_resumes_at_removed_member() {
    use crate::world::{
        group::{Group, GroupKind},
        unit::Unit,
    };
    let mut world = crate::World::new();
    let mut live = Box::new(Unit::new(true));
    live.rts.mIsValid = true;
    live.unit.mHitPoints = 40;
    let (_, a) = world.units_mut().insert(live, true);
    let (_, b) = world.units_mut().insert(Box::new(Unit::new(true)), true);
    let id = world.groups_mut().alloc(Group { kind: GroupKind::Active, units: vec![a, b, a], ..Default::default() });
    let idle = world.groups_mut().alloc(Group::default());
    let empty = world.groups_mut().alloc(Group { kind: GroupKind::Active, ..Default::default() });
    let batch = [idle.to_raw(), id.to_raw(), empty.to_raw()];
    assert_eq!(
        next_validation_in(&world, &batch, 0),
        Some((1, Validation::Remove { index: 1, unit: b, refresh: None }))
    );
    world.groups_mut().get_mut(id).unwrap().units.remove(1);
    assert_eq!(next_validation_in(&world, &[id.to_raw()], 1), None);
    assert_eq!(next_validation_in(&world, &batch, 0), Some((2, Validation::Finish)));
    let group = world.groups_mut().get_mut(id).unwrap();
    group.kind = GroupKind::Selected;
    assert_eq!(next_validation_in(&world, &batch, 0), Some((1, Validation::ShowSelection)));
    world.groups_mut().get_mut(id).unwrap().requests.insert(1, PathRequest::default());
    assert_eq!(next_validation_in(&world, &batch, 0), Some((1, Validation::Move { selection: true })));
}
