//! The group objects over a mock world (group_obj.rs): the kinds' adds and removals, the type counts and kind flags,
//! the reference counts, the selection's sort, save, load and repair, the active group's fill, finish and path
//! requests, the clusters, and the active groups' save and restore.

use super::group_obj::*;
use crate::units::player_lists::{ListOp, PlayerList};
use crate::units::save_prim::{Primitive, SaveIo};
use crate::world::group::GroupKind;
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
    areas_shown: bool,
    units: BTreeMap<u64, GroupUnit>,
    refs: BTreeMap<u64, i32>,
    append_on_release: Option<(G, u64)>,
    flags: BTreeMap<u64, [u8; 17]>,
    paths: BTreeMap<u64, Path>,
    next_path: u64,
    group_paths: Vec<(u64, Vec<[f32; 3]>)>,
    log: Vec<String>,
    current: u64,
    selected: u64,
    hot_keys: Vec<u64>,
    slot_reads: std::cell::Cell<usize>,
    lists: BTreeMap<(u64, GroupList), Vec<u64>>,
    computed: u32,
    keeps: BTreeMap<u32, bool>,
    selections: [u64; 2],
    viewed: u64,
    acks: (i32, i32),
    upgrade_values: crate::units::selection::UpgradeValues,
    // the player's bodies (player_body.rs)
    body_answers: BTreeMap<&'static str, VecDeque<i64>>,
    selected_viewed: u64,
    complex_order: Vec<u64>,
    body_lists: BTreeMap<PlayerList, Vec<u64>>,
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

struct TestLayout(usize);
impl PathLayout for TestLayout {
    fn positions(&self, center: [f32; 3]) -> Vec<[f32; 3]> {
        (0..self.0).map(|i| [center[0] + i as f32, center[1], 0.0]).collect()
    }
}

impl GroupRecords for World {
    fn fill_members(&self, _player: u64, ids: &[u32], slot: i64) -> crate::units::ffi::SelectedMembers {
        let members = (0..ids.len() as u32).filter(|&i| slot == 0 || ids[i as usize] % 2 == 1).collect();
        crate::units::ffi::SelectedMembers::unrecorded(members)
    }
    type Layout<'a> = TestLayout;
    fn path_layout(&self, _: u64, units: &[u64]) -> TestLayout {
        TestLayout(units.len())
    }

    fn player_group_slots(&self, _player: u64) -> PlayerGroupSlots {
        self.slot_reads.set(self.slot_reads.get() + 1);
        PlayerGroupSlots {
            active: self.selections[0],
            selected: self.selections[1],
            hot_keys: std::array::from_fn(|i| self.hot_keys.get(i).copied().unwrap_or(0xdead)),
        }
    }
    fn world_players(&self) -> Vec<u64> {
        vec![PLAYER, 0]
    }
    fn player_groups(&self, player: u64, list: GroupList) -> &[u64] {
        self.lists.get(&(player, list)).map_or(&[], Vec::as_slice)
    }
    fn current_selection(&self) -> Option<(u64, u64)> {
        (self.current != 0).then_some((self.current, self.selected))
    }
    fn member_by_id(&self, id: u32) -> u64 {
        self.units.iter().find(|(_, u)| u.id == id).map_or(0, |(&h, _)| h)
    }
    fn player_unit(&self, player: u64, id: u32) -> u64 {
        self.units.iter().find(|(_, u)| u.id == id && u.player == player).map_or(0, |(&h, _)| h)
    }
    fn is_complex(&self, unit: u64) -> bool {
        self.units.contains_key(&unit)
    }
    fn keeps(&self, _test: u32, unit: u64) -> bool {
        self.keeps.get(&self.snapshot(unit).id).copied().unwrap_or(true)
    }
    fn snapshot(&self, unit: u64) -> GroupUnit {
        self.units.get(&unit).copied().unwrap_or_default()
    }
}

impl GroupHost for World {
    type Records = Self;
    fn inspect<R>(&self, read: impl FnOnce(&crate::World, &Self::Records) -> R) -> R {
        crate::world::game_hooks::with_world(|world| read(world, self))
    }
    fn append_member(&mut self, group: u64, unit: u64, sort: bool, update_speeds: bool) -> AddedMember {
        let member = self.snapshot(unit);
        self.reference_unit(unit);
        let result = crate::world::game_hooks::with_world_mut(|world| {
            super::step::UnitStep::new(world, unit, false).append_member(group, &member, sort)
        });
        if update_speeds {
            self.compute_values(group);
        }
        result
    }
    fn reference_unit(&mut self, unit: u64) {
        *self.refs.entry(unit).or_insert(0) += 1;
    }
    fn dereference_unit(&mut self, unit: u64) {
        if let Some((group, extra)) = self.append_on_release.take() {
            assert_eq!(self.inspect(|world, _| first_unit(world, group)), unit);
            add(self, group, extra);
        }
        *self.refs.entry(unit).or_insert(0) -= 1;
    }
    fn change_membership(&mut self, unit: u64, change: Membership) -> Option<u64> {
        let id = self.units.get_mut(&unit).map_or(0, |u| {
            u.active_group = change.link();
            u.id
        });
        crate::world::game_hooks::with_world_mut(|w| {
            change.update_group(w.groups_mut(), id);
            let Membership::Remove(group) = change else { return None };
            self.compute_values(group);
            remove_path_member(w, group as G, id)
        })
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
    fn path_request(&mut self, player_id: u32, from: (i64, i64), to: (i64, i64), _flags: &[u8; 17]) -> u64 {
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
    fn post_selection(&mut self, _: &crate::world::game_hooks::SharedWorld) {
        self.log.push("post selection".into());
    }
    fn post_saved_group(&mut self, _: &crate::world::game_hooks::SharedWorld, index: i32) {
        self.log.push(format!("post saved {index}"));
    }
    fn player_group(&mut self, _player: u64, index: i64) -> u64 {
        self.hot_keys.get(index as usize).copied().unwrap_or(0xdead)
    }
    fn player_id(&mut self, player: u64) -> u32 {
        (player >> 8) as u32
    }
    fn player_groups_clear(&mut self, player: u64, list: GroupList) {
        self.lists.remove(&(player, list));
    }
    fn player_groups_erase(&mut self, player: u64, list: GroupList, group: u64) {
        let l = self.lists.entry((player, list)).or_default();
        if let Some(i) = l.iter().position(|&g| g == group) {
            l.remove(i);
        }
    }
    fn player_selection(&mut self, _player: u64) -> SelectionPair {
        SelectionPair { active: self.selections[0], selected: self.selections[1] }
    }
    fn player_groups_push(&mut self, player: u64, list: GroupList, group: u64) {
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
    fn clear_area_outlines_if_shown(&mut self) {
        if std::mem::take(&mut self.areas_shown) {
            self.log.push("clear outlines".into());
        }
    }
    fn area_outlines(&mut self, areas: &[[i64; 4]], continents: &[u16]) {
        self.log.push(format!("outlines {areas:?} {continents:?}"));
        self.areas_shown = true;
    }
    fn area_effect_radius(&mut self, _records: &crate::tech::area_records::AreaRecords, _template: i64) -> f32 {
        2.0
    }
    fn player_units(&mut self, _player: u64) -> Vec<u64> {
        self.units.keys().copied().collect()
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
    let g = new(&mut w, GroupKind::Saved, PLAYER, 4);
    {
        assert_eq!(w.inspect(|world, _| marker_assets(world, g as u64)).0, 0);
        add(&mut w, g, a);
        add(&mut w, g, b);
        add(&mut w, g, c);
        // only the first add posts (the group's first unit)
        assert_eq!(w.log, vec!["post saved 4"]);
        assert_eq!(w.inspect(|world, _| kind_flags_of(world, g as usize as u64)), 0b111);
        assert_eq!(w.inspect(|world, _| type_counts(world, g)), vec![(7, 2), (9, 1)]);
        assert_eq!((w.refs(a), w.refs(b), w.refs(c)), (1, 1, 1));
        // a dead unit is not taken
        let d = w.unit(0x40, 4, 9, 0);
        w.u(d).hit_points = 0;
        add(&mut w, g, d);
        assert_eq!(w.inspect(|world, _| len(world, g)), 3);
        // removing the last of a type recomputes the flags; the first unit's removal posts first
        remove_unit(&mut w, g, c);
        assert_eq!(w.inspect(|world, _| kind_flags_of(world, g as usize as u64)), 0b011);
        assert_eq!(w.inspect(|world, _| type_counts(world, g)), vec![(7, 2)]);
        remove_unit(&mut w, g, a);
        assert_eq!(w.log.last().unwrap(), "post saved 4");
        assert_eq!(
            w.inspect(|world, _| kind_flags_of(world, g as usize as u64)),
            0b011,
            "a type still counted keeps the flags"
        );
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![b]);
        // validate drops a unit given away and posts again when the first went
        w.u(b).player = OTHER_PLAYER;
        w.log.clear();
        validate(&mut w, g);
        assert_eq!(w.inspect(|world, _| len(world, g)), 0);
        assert_eq!(w.log, vec!["post saved 4", "post saved 4"]);
        assert_eq!(w.refs(b), 0);
        dereference(&mut w, g);
    }
    assert!(w.inspect(|world, _| world.formations.is_empty()), "the formation released with the group");
}

#[test]
fn a_selection_adds_once_sorts_and_stamps_its_changes() {
    let mut w = World::default();
    let a = w.unit(0x10, 5, 7, 0);
    let b = w.unit(0x20, 2, 7, 0);
    let c = w.unit(0x30, 3, 9, 0);
    w.u(c).range = 4.0;
    w.u(b).hit_points = 1; // wounded: after the healthy one of its class
    let g = new(&mut w, GroupKind::Selected, PLAYER, 0);
    w.current = PLAYER;
    w.selected = g as u64;
    {
        let clock = w.inspect(|world, _| world.shared.clock.clone());
        clock.set_presentation_ms(1);
        add(&mut w, g, a);
        clock.set_presentation_ms(2);
        add(&mut w, g, a);
        assert_eq!(w.inspect(|world, _| change_time_of(world, g as u64)), 1);
        add(&mut w, g, b);
        clock.set_presentation_ms(3);
        add(&mut w, g, c);
        assert_eq!(w.inspect(|world, _| len(world, g)), 3);
        assert!(w.inspect(|world, _| needs_sort_of(world, g as usize as u64)));
        assert_eq!(w.log.iter().filter(|l| *l == "post selection").count(), 3);
        assert_eq!(w.inspect(|world, _| change_time_of(world, g as usize as u64)), 3);
        sort_units(&mut w, g);
        // range 0 before range 4; in class 7 the healthy unit 5 before the wounded unit 2
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![a, b, c]);
        assert!(!w.inspect(|world, _| needs_sort_of(world, g as usize as u64)));
        // a copy moves the references and keeps the counts
        let copy = new(&mut w, GroupKind::Selected, PLAYER, 0);
        copy_selection(&mut w, copy, g);
        assert_eq!(w.inspect(|world, _| units(world, copy)), w.inspect(|world, _| units(world, g)));
        assert_eq!(w.refs(a), 2);
        assert_eq!(w.inspect(|world, _| unit_type_count(world, copy, 7)), 2);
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

impl SaveIo for File {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        use Primitive::*;
        match field {
            WriteU32(v) => self.values.push_back((0, i64::from(v), 0.0)),
            WriteI32(v) => self.values.push_back((1, i64::from(v), 0.0)),
            WriteF32(v) => self.values.push_back((2, 0, v)),
            WriteBool(v) => self.values.push_back((3, i64::from(v), 0.0)),
            read => {
                let Some((kind, i, f)) = self.values.pop_front() else { return 2 };
                match (kind, read) {
                    (0, ReadU32(out)) => *out = i as u32,
                    (1, ReadI32(out)) => *out = i as i32,
                    (2, ReadF32(out)) => *out = f,
                    (3, ReadBool(out)) => *out = i as u8 != 0,
                    (k, r) => panic!("unexpected group field {r:?} for stored type {k}"),
                }
            }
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
    let hot = new(&mut w, GroupKind::Saved, PLAYER, 1);
    let hot2 = new(&mut w, GroupKind::Saved, PLAYER, 2);
    w.hot_keys = vec![hot as u64, hot2 as u64];
    let g = new(&mut w, GroupKind::Selected, PLAYER, 0);
    let mut f = File::default();
    {
        add(&mut w, g, a);
        add(&mut w, g, b);
        set_saved_group(g as usize as u64, hot2 as usize as u64);
        assert_eq!(save(&mut w, g, &mut f), 0);
        let v: Vec<i64> = f.values.iter().map(|x| x.1).collect();
        // the formation kind 0, two ids, the saved group's slot
        assert_eq!(v, vec![0, 2, 11, 12, 1]);
        let l = new(&mut w, GroupKind::Selected, PLAYER, 0);
        assert_eq!(load(&w, l, &mut f), 0);
        assert_eq!(w.inspect(|world, _| units(world, l)), vec![11, 12], "ids until RepairPointers");
        assert_eq!(w.inspect(|world, _| saved_group_of(world, l as usize as u64)) as usize, 1);
        repair_pointers(&mut w, l);
        assert_eq!(w.inspect(|world, _| units(world, l)), vec![a, b]);
        // the adds forgot the saved group (AddIfAbsent): the repair reads index 0, as the original did
        assert_eq!(w.inspect(|world, _| saved_group_of(world, l as usize as u64)), hot as usize as u64);
        // none saved: -1; an empty selection keeps it
        let e = new(&mut w, GroupKind::Selected, PLAYER, 0);
        let mut f2 = File::default();
        save(&mut w, e, &mut f2);
        assert_eq!(f2.values.back().unwrap().1, u32::MAX as i64);
        let e2 = new(&mut w, GroupKind::Selected, PLAYER, 0);
        load(&w, e2, &mut f2);
        repair_pointers(&mut w, e2);
        assert_eq!(w.inspect(|world, _| saved_group_of(world, e2 as usize as u64)), 0);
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
    let sel = new(&mut w, GroupKind::Selected, PLAYER, 0);
    let g = new(&mut w, GroupKind::Active, PLAYER, 0);
    {
        assert_eq!(w.inspect(|world, _| active_group_fields(world, g as usize as u64)).mAction, 5000);
        for u in [c, b, a] {
            add(&mut w, sel, u);
        }
        // slot 1 takes the odd ids, in the selection's order; sort 1 sorts them slowest first
        fill(&mut w, g, sel, 1, 1);
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![a, c]);
        assert_eq!(w.u(a).active_group, g as u64);
        assert_eq!(w.inspect(|world, _| references(world, g)), 3, "its own and its two units'");
        // a second group taking the unit takes it out of the first
        let g2 = new(&mut w, GroupKind::Active, PLAYER, 0);
        w.lists.insert((PLAYER, GroupList::Running), vec![g as u64]);
        add_member(&mut w, g2, a, true);
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![c]);
        assert_eq!(w.u(a).active_group, g2 as u64);
        assert_eq!(w.inspect(|world, _| references(world, g)), 2);
        assert_eq!(active_group_of(&mut w, PLAYER, c), g as u64);
        w.lists.insert((PLAYER, GroupList::Pending), vec![g2 as u64, 0]);
        assert_eq!(active_group_of(&mut w, PLAYER, a), g2 as u64);
        w.lists.remove(&(PLAYER, GroupList::Pending));
        // the goal, the destinations, the finish
        set_goal(&mut w, g, 0xaa, true);
        assert!(
            w.inspect(|world, _| active_group_fields(world, g as usize as u64)).mIsQueued
                && w.inspect(|world, _| active_group_fields(world, g as usize as u64)).mMovesTogether
        );
        tell_group(&mut w, g, c, [1.0, 2.0, 3.0]);
        assert_eq!(w.inspect(|world, _| destinations(world, g)), vec![(3, [1.0, 2.0, 3.0])]);
        w.u(c).hit_points = 0;
        validate(&mut w, g);
        assert_eq!(w.inspect(|world, _| len(world, g)), 0);
        assert!(w.inspect(|world, _| destinations(world, g)).is_empty());
        assert!(w.inspect(|world, _| active_group_fields(world, g as usize as u64)).mIsFinished);
        assert!(w.log.contains(&"delete goal 0xaa".to_string()));
        assert_eq!(w.lists[&(PLAYER, GroupList::Finished)], vec![g as u64]);
        assert_eq!(w.inspect(|world, _| references(world, g)), 2, "its own and the finished list's");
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
    let g = new(&mut w, GroupKind::Active, PLAYER, 0);
    {
        add(&mut w, g, a);
        add(&mut w, g, b);
        crate::world::game_hooks::with_world_mut(|world| {
            let id = formation_of_in(world, g as u64);
            let f = crate::formations::units::formation_fields_mut_in(world, id);
            f.mHeading = 1.5;
            f.mB5C = false;
            f.mOrientation = [[0.5; 4]; 4];
        });
        set_goal_raw(g as usize as u64, 0x77);
        let members = w.inspect(|world, _| units(world, g));
        assert!(request_paths(&mut w, g, &members));
        assert_eq!(w.log[0], "request 80 (2, 2) (9, 3)");
        let r = w.inspect(|world, _| requests(world, g));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, 41);
        assert_eq!(r[0].1.unit_ids, vec![1, 2], "the cluster's units (from the last) reversed");
        let path = r[0].1.path;
        assert_eq!(w.paths[&path].refs, 1, "the request's reference");
        assert_eq!(w.inspect(|world, _| path_of_unit(world, g, 1)), path);
        // not found yet: kept; found: followed and dropped
        move_along_found_paths(&mut w, g);
        assert_eq!(w.inspect(|world, _| requests(world, g)).len(), 1);
        w.paths.get_mut(&path).unwrap().done = true;
        move_along_found_paths(&mut w, g);
        assert!(w.inspect(|world, _| requests(world, g)).is_empty());
        assert_eq!(w.paths[&path].refs, 0);
        // the units by id from the last: b then a; the inner steps' centres (1.5, 1.5) and (5.5, 2.5)
        assert_eq!(w.group_paths.len(), 2);
        assert_eq!(w.group_paths[0].0, a);
        assert_eq!(w.group_paths[0].1.len(), 2);
        // removing every unit of a request cancels it
        request_all_paths(&mut w, g);
        let path = w.inspect(|world, _| requests(world, g))[0].1.path;
        remove_unit(&mut w, g, a);
        remove_unit(&mut w, g, b);
        assert!(w.inspect(|world, _| requests(world, g)).is_empty());
        assert!(w.log.contains(&format!("cancel {path:#x}")));
        assert_eq!(w.paths[&path].refs, 0);
        dereference(&mut w, g);
    }
}

#[test]
fn copied_and_filled_groups_keep_the_source_formation_alive() {
    let mut w = World::default();
    let source = new(&mut w, GroupKind::Saved, PLAYER, 0);
    let copied = new(&mut w, GroupKind::Saved, PLAYER, 1);
    let active = new(&mut w, GroupKind::Active, PLAYER, 0);
    set_formation(source as u64, crate::formations::units::FormationSource::New(6));
    copy_units(&mut w, copied, source);
    fill(&mut w, active, copied, 1, 1);
    dereference(&mut w, source);
    assert_eq!(w.inspect(|world, _| marker_assets(world, copied as u64)).0, 6);
    dereference(&mut w, copied);
    assert_eq!(w.inspect(|world, _| marker_assets(world, active as u64)).0, 6);
    dereference(&mut w, active);
}

#[test]
fn a_saved_group_without_a_formation_releases_the_default() {
    let mut w = World::default();
    let restored = restore_active(&mut w, PLAYER, &mut SavedGroup::default());
    crate::world::game_hooks::with_world(|world| {
        assert_eq!(formation_of_in(world, restored as u64), 0);
    });
    dereference(&mut w, restored);
}

#[test]
fn active_groups_save_load_and_restore() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0b1);
    let b = w.unit(0x20, 2, 9, 0b10);
    let g = new(&mut w, GroupKind::Active, PLAYER, 0);
    {
        add_member(&mut w, g, a, false);
        base_add(&mut w, g, b);
        use super::player::PlayerMutation;
        GroupOrder { group: g as u64, action: Some(77), queued: Some(true), ..Default::default() }.apply();
        tell_group(&mut w, g, b, [4.0, 5.0, 6.0]);
        crate::world::game_hooks::with_world_mut(|world| {
            world.groups_mut().get_raw_mut(g as u64).unwrap().fields.mSpeed = 2.5;
            let id = formation_of_in(world, g as u64);
            let f = crate::formations::units::formation_fields_mut_in(world, id);
            f.mHeading = 1.5;
            f.mB5C = false;
            f.mOrientation = [[0.5; 4]; 4];
        });
        set_goal_raw(g as usize as u64, 0x77);
        request_all_paths(&mut w, g);
        // Stale entries and non-active groups must not enter the stream.
        let stale = detached(&[]);
        free_detached(stale);
        let saved = detached(&[]);
        w.lists.insert((PLAYER, GroupList::Running), vec![stale as u64, g as u64]);
        w.lists.insert((PLAYER, GroupList::Pending), vec![saved as u64]);
        let mut f = File::default();
        save_all(&mut w, &mut f);
        free_detached(saved);
        let path = w.inspect(|world, _| requests(world, g))[0].1.path;
        assert_eq!(f.paths, vec![path]);
        // the loaded request is a new one with one reference
        w.paths.insert(0x7777, Path { id: 99, refs: 1, ..Default::default() });
        f.loaded.push_back(0x7777);
        let mut lists = load_all(&mut w, &mut f).expect("loaded");
        assert!(f.values.is_empty(), "every value read back");
        assert_eq!(lists.len(), 4, "two players' running and pending lists");
        assert_eq!(lists[0].len(), 1);
        assert!(lists[1..].iter().all(Vec::is_empty));
        let s = &lists[0][0];
        assert_eq!(s.units, vec![(1, true), (2, false)]);
        assert_eq!(s.type_counts, vec![(7, 1), (9, 1)]);
        assert_eq!((s.kind_flags, s.action), (0b11, 77));
        assert_eq!(s.destinations, vec![(2, [4.0, 5.0, 6.0])]);
        assert_eq!(s.values[0], 2.5);
        assert_eq!(s.flags, [false, true, false, false]);
        assert_eq!(s.requests[0].unit_ids, vec![1, 2]);
        assert_eq!(s.formation.heading, 1.5);
        let saved = s.formation;
        w.lists.clear();
        restore_all(&mut w, &mut lists);
        let r = w.lists[&(PLAYER, GroupList::Running)][0] as G;
        assert_eq!(w.inspect(|world, _| units(world, r)), vec![a, b]);
        assert_eq!(w.u(a).active_group, r as u64);
        assert_eq!(w.inspect(|world, _| type_counts(world, r)), vec![(7, 1), (9, 1)]);
        crate::world::game_hooks::with_world(|world| {
            let id = formation_of_in(world, r as u64);
            assert_ne!(id, formation_of_in(world, g as u64));
            let f = crate::formations::units::formation_fields_in(world, id);
            assert_eq!(f.mOrientation.as_flattened(), &saved.orientation);
            assert_eq!(f.mHeading, saved.heading);
            assert_eq!(f.mCenter, saved.center);
            assert_eq!(f.mB5C, saved.b5c);
        });
        assert_eq!(w.inspect(|world, _| active_group_fields(world, r as usize as u64)).mAction, 77);
        assert!(w.inspect(|world, _| active_group_fields(world, r as usize as u64)).mIsQueued);
        assert_eq!(w.inspect(|world, _| destinations(world, r)), vec![(2, [4.0, 5.0, 6.0])]);
        assert_eq!(w.inspect(|world, _| requests(world, r))[0].1.path, 0x7777);
        assert_eq!(w.paths[&0x7777].refs, 1, "the group request's reference");
        assert!(w.log.iter().any(|l| l.starts_with("await 99")));
        // the search resolved: the rebuilt request replaces the loaded one; the wait's group reference released
        w.paths.insert(0x7778, Path { id: 99, refs: 1, ..Default::default() });
        let before = w.inspect(|world, _| references(world, r));
        path_resolved(&mut w, r, 41, 0x7778);
        assert_eq!(w.inspect(|world, _| requests(world, r))[0].1.path, 0x7778);
        assert_eq!(w.paths[&0x7777].refs, 0);
        assert_eq!(w.inspect(|world, _| references(world, r)), before - 1);
    }
}

#[test]
fn the_players_groups_finish_release_and_validate() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 0);
    let empty = new(&mut w, GroupKind::Active, PLAYER, 0);
    let busy = new(&mut w, GroupKind::Active, PLAYER, 0);
    {
        add_member(&mut w, busy, a, false);
        w.lists.insert((PLAYER, GroupList::Running), vec![empty as u64, busy as u64]);
        // the empty running group finishes (referenced by the finished list), then is released twice and dropped
        removals_done(&mut w, PLAYER);
        assert_eq!(w.lists[&(PLAYER, GroupList::Running)], vec![busy as u64]);
        assert!(!w.lists.contains_key(&(PLAYER, GroupList::Finished)));
        assert_eq!(w.inspect(|world, _| references(world, busy)), 2);
        // validation: a dead unit leaves the running group, which finishes
        w.selections =
            [new(&mut w, GroupKind::Selected, PLAYER, 0) as u64, new(&mut w, GroupKind::Selected, PLAYER, 0) as u64];
        w.hot_keys = (0..20).map(|i| new(&mut w, GroupKind::Saved, PLAYER, i + 1) as u64).collect();
        w.u(a).hit_points = 0;
        validate_player(&mut w, PLAYER);
        assert_eq!(w.slot_reads.get(), 1);
        assert_eq!(w.inspect(|world, _| len(world, busy)), 0);
        assert_eq!(w.lists[&(PLAYER, GroupList::Finished)], vec![busy as u64]);
        clear_selections(&mut w, PLAYER);
        release_running(&mut w, PLAYER);
        assert!(!w.lists.contains_key(&(PLAYER, GroupList::Running)));
        release_others(&mut w, PLAYER);
        assert_eq!(w.slot_reads.get(), 2);
    }
    assert_eq!(w.refs(a), 0);
    assert!(w.inspect(|world, _| world.formations.is_empty()), "every group released its formation");
}

impl crate::units::selection::SelectionHost for World {
    fn selectable(&mut self, _unit: u64) -> bool {
        true
    }
    fn has_doppelganger(&mut self, _player: u64, _unit: u64) -> bool {
        false
    }
    fn play_sound(&mut self, _player: u64, unit: u64, cue: crate::units::selection::Sound) {
        self.log.push(format!("sound {cue:?} {unit:#x}"));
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
    w.selections =
        [new(&mut w, GroupKind::Selected, PLAYER, 0) as u64, new(&mut w, GroupKind::Selected, PLAYER, 0) as u64];
    let g = w.selections[0] as G;
    {
        // the pick keeps the odd ids; the last plays its sound
        sel::select_units(&mut w, PLAYER, &[1, 2, 3]);
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![a, c]);
        assert_eq!(w.log.last().unwrap(), &format!("sound Selection {c:#x}"));
        // Neither a missing ID nor a foreign bucket entry can join this selection.
        w.u(foreign).built = true;
        sel::add_units(&mut w, PLAYER, &[4, 999], false);
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![a, c]);
        // toggling removes the selected ones and adds the others
        sel::add_units(&mut w, PLAYER, &[1, 2], true);
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![c, b]);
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
        assert_eq!(w.inspect(|world, _| units(world, g)), vec![a]);
        // a new selection for another player's unit
        sel::add_unit_to_selected(&mut w, PLAYER, 4, true);
        assert!(w.inspect(|world, _| units(world, g)).is_empty());
        assert_eq!(w.viewed, foreign);
        sel::deselect_unit(&mut w, PLAYER, foreign);
        assert_eq!(w.viewed, 0);
        // the acknowledgement: once per delay for the same selection
        w.log.clear();
        let change = w.inspect(|world, _| change_time_of(world, g as usize as u64));
        w.inspect(|world, _| world.shared.clock.set_presentation_ms(42));
        w.acks = (change, 42);
        sel::play_acknowledgement(&mut w, PLAYER, a);
        assert!(w.log.is_empty(), "within the delay");
        w.acks = (change - 1, 0);
        sel::play_acknowledgement(&mut w, PLAYER, a);
        assert_eq!(w.log, vec![format!("sound Acknowledgement {a:#x}")]);
        assert_eq!(w.acks, (change, 42));
        for s in w.selections {
            dereference(&mut w, s as G);
        }
    }
}

impl crate::units::selection::UpgradesHost for World {
    fn refresh_next(
        &mut self,
        _player: u64,
        cursor: &mut crate::units::selection::UpgradeCursor,
    ) -> Option<(crate::units::selection::UpgradeValues, crate::units::selection::UpgradeValues)> {
        cursor.advance(2, &[0, 0x900])?;
        let old = self.upgrade_values;
        self.upgrade_values =
            crate::units::selection::UpgradeValues { flight: 20, hit_points: 30, kind: 0, unit_type: 7 };
        Some((old, self.upgrade_values))
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        self.log.push(format!("hp {unit:#x} {value}"));
    }
    fn rescale_flight_time(&mut self, complex: u64, old: i32, new: i32) {
        if let Some(value) = crate::units::selection::scaled_flight(5, old, new) {
            self.log.push(format!("flight {complex:#x} {value}"));
        }
    }
    fn make_area_effects(&mut self, complex: u64) {
        self.log.push(format!("effects {complex:#x}"));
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
    w.upgrade_values = crate::units::selection::UpgradeValues { flight: 10, hit_points: 10, kind: 0, unit_type: 7 };
    crate::units::selection::refresh_upgrades(&mut w, PLAYER);
    assert_eq!(w.log, vec!["hp 0x10 21", "flight 0x10 10"]);
    // Unchanged class values need no rescaling.
    w.log.clear();
    crate::units::selection::refresh_upgrades(&mut w, PLAYER);
    assert!(w.log.is_empty());
}

#[test]
fn the_player_group_lists_keep_the_vectors_order() {
    use crate::units::group_obj::EeUnitsPlayerGroups;
    let mut l = EeUnitsPlayerGroups::default();
    l.pending.extend([0x10, 0x20]);
    l.running.push(0x30);
    l.start_pending();
    assert_eq!(l.running, [0x30, 0x10, 0x20]);
    assert_eq!(l.pending, [0x10, 0x20]);
    l.running.push(0x10);
    l.erase_first(GroupList::Running, 0x10);
    assert_eq!(l.running, [0x30, 0x20, 0x10]);
    l.erase_first(GroupList::Running, 0x99);
    assert_eq!(l.running.len(), 3);
    l.get_mut(GroupList::Finished).push(0x40);
    assert_eq!(l.finished.first(), Some(&0x40));
    assert_eq!(l.finished.get(1), None);
    l.pending.clear();
    assert!(l.pending.is_empty());
    assert_eq!(l.running, [0x30, 0x20, 0x10]);
}

// ---- the player's bodies (player_body.rs) over the same world

impl World {
    fn answer(&mut self, name: &str) -> i64 {
        self.body_answers.get_mut(name).and_then(|q| q.pop_front()).unwrap_or_default()
    }
}
impl World {
    fn set_active(&mut self, _player: u64, group: u64) {
        self.log.push(format!("body set_active {:#x} 0 0", group));
        self.selections[0] = group;
    }
    fn set_selected(&mut self, _player: u64, group: u64) {
        self.log.push(format!("body set_selected {:#x} 0 0", group));
        self.selections[1] = group;
    }
    fn set_hot_key(&mut self, _player: u64, group: u64, slot: usize) {
        self.log.push(format!("body set_hot_key {:#x} {} 0", group, slot));
        if self.hot_keys.len() <= slot {
            self.hot_keys.resize(slot + 1, 0);
        }
        self.hot_keys[slot] = group;
    }
}
impl crate::units::player_body::PlayerBodyHost for World {
    type MediaOwner = ();
    fn delete_town(&mut self, town: u64) {
        self.log.push(format!("delete town {town:#x}"));
    }
    fn delete_herd(&mut self, herd: u64) {
        self.log.push(format!("delete herd {herd:#x}"));
    }
    fn retain_view(&mut self, unit: u64) {
        self.log.push(format!("body unit_reference {:#x} 0 0", unit));
        self.reference_unit(unit);
    }
    fn release_held_unit(&mut self, unit: u64) {
        self.log.push(format!("body unit_dereference {:#x} 0 0", unit));
        self.dereference_unit(unit);
    }
    fn set_viewed(&mut self, _player: u64, unit: u64) {
        self.log.push(format!("body set_viewed {:#x} 0 0", unit));
        self.viewed = unit;
    }
    fn reset_groups(&mut self, player: u64) {
        use crate::units::player::PlayerMutation;
        let groups = ResetGroups(player).apply();
        self.set_active(player, groups.active);
        self.set_selected(player, groups.selected);
        for (slot, group) in groups.hot_keys.into_iter().enumerate() {
            self.set_hot_key(player, group, slot);
        }
    }
    fn begin_selection_message(&mut self, player: u64) -> (u64, u64) {
        let (unit, group) = (self.viewed, self.selections[0]);
        if unit != 0 {
            self.retain_view(unit);
        }
        self.set_active(player, self.selections[1]);
        self.log.push("body executing_local 0x0 1 0".to_owned());
        (unit, group)
    }
    fn end_selection_message(&mut self, player: u64, group: u64) -> u64 {
        self.log.push("body executing_local 0x0 0 0".to_owned());
        self.set_selected(player, self.selections[0]);
        self.set_active(player, group);
        self.viewed
    }
    fn selected_viewed(&mut self, _player: u64) -> u64 {
        self.log.push("body selected_viewed 0x0 0 0".to_owned());
        self.selected_viewed
    }
    fn set_selected_viewed(&mut self, _player: u64, unit: u64) {
        self.log.push(format!("body set_selected_viewed {:#x} 0 0", unit));
        self.selected_viewed = unit;
    }
    fn next_complex(&mut self, _player: u64, previous: u64) -> u64 {
        self.log.push(format!("body next_complex {:#x} 0 0", previous));
        let i = if previous == 0 {
            0
        } else {
            self.complex_order.iter().position(|&u| u == previous).map_or(usize::MAX, |i| i + 1)
        };
        self.complex_order.get(i).copied().unwrap_or_default()
    }
    fn unbuilt_wall(&mut self, unit: u64) -> bool {
        self.log.push(format!("body unbuilt_wall {:#x} 0 0", unit));
        self.answer("unbuilt_wall") != 0
    }
    fn unregister_doppelgangers(&mut self, _player: u64) {
        self.log.push("body doppelgangers 0x0 0 0".to_owned());
    }
    fn clear_events(&mut self, _player: u64, owned: bool) {
        self.log.push(format!("body events_clear 0x0 {} 0", i64::from(owned)));
    }
    fn unit_class_count(&mut self) -> usize {
        self.log.push("body class_count 0x0 0 0".to_owned());
        self.answer("class_count") as usize
    }
    fn create_upgrade(&mut self, _player: u64, index: usize) {
        self.log.push(format!("body upgrade_new 0x0 {} 0", index));
    }
    fn destroy_upgrade(&mut self, _player: u64, index: usize) {
        self.log.push(format!("body upgrade_delete 0x0 {} 0", index));
    }
    fn upgrades_clear(&mut self, _player: u64) {
        self.log.push("body upgrades_clear 0x0 0 0".to_owned());
    }
    type TreeGame = ();
    fn create_tech_tree(&mut self, _player: u64, (): Self::TreeGame) {
        self.log.push("body tech_new 0x0 0 0".to_owned());
    }
    fn tech_copy(&mut self, _player: u64) {
        self.log.push("body tech_copy 0x0 0 0".to_owned());
    }
    fn tech_delete(&mut self, _player: u64) {
        self.log.push("body tech_delete 0x0 0 0".to_owned());
    }
    fn tech_null(&mut self, _player: u64) {
        self.log.push("body tech_null 0x0 0 0".to_owned());
    }
    fn reset_controls(&mut self, _player: u64) {
        for index in 0..crate::units::player_objects::EE_UNITS_PLAYER_AIR_TRAFFIC {
            self.log.push("body atc_new 0x0 0 0".to_owned());
            let control = self.answer("atc_new") as u64;
            self.log.push(format!("body atc_set {:#x} {} 0", control, index));
        }
        let starting_citizens = self.world_long(crate::units::player_body::WORLD_STARTING_CITIZENS);
        let mining_limit = self.world_long(crate::units::player_body::WORLD_GATHERERS_MAX);
        self.log.push(format!("fields {starting_citizens} {mining_limit}"));
        self.log.push("body healed_clear 0x0 0 0".to_owned());
    }
    fn atc_delete(&mut self, _player: u64, index: usize) {
        self.log.push(format!("body atc_delete 0x0 {} 0", index));
        self.log.push(format!("body atc_set 0x0 {} 0", index));
    }
    fn atc_repair(&mut self, _player: u64, index: usize) -> i32 {
        self.log.push(format!("body atc_repair 0x0 {} 0", index));
        self.answer("atc_repair") as i32
    }
    fn world_long(&mut self, row: u32) -> i32 {
        self.log.push(format!("body world_long 0x0 {} 0", row));
        self.answer("world_long") as i32
    }
    fn graphic_effect(&mut self, _: &Self::MediaOwner, id: i64) -> u64 {
        self.log.push(format!("body effect 0x0 {} 0", id));
        self.answer("effect") as u64
    }
    fn media_load(&mut self, _: &Self::MediaOwner, media: u64) {
        self.log.push(format!("body media_load {:#x} 0 0", media));
    }
    fn media_unload(&mut self, _: &Self::MediaOwner, media: u64) {
        self.log.push(format!("body media_unload {:#x} 0 0", media));
    }
    fn rts_repair(&mut self, _player: u64, version: (u32, u32)) {
        self.log.push(format!("body rts_repair 0x0 {} {}", version.0 as i32, version.1 as i32));
    }
    fn make_saved_towns(&mut self, _player: u64) -> bool {
        self.log.push("body make_saved_towns 0x0 0 0".to_owned());
        self.answer("make_saved_towns") != 0
    }
    fn apply_saved_towns(&mut self, _player: u64) {
        self.log.push("body apply_saved_towns 0x0 0 0".to_owned());
    }
    fn next_player_unit(&mut self, _player: u64, previous: u64) -> u64 {
        self.log.push(format!("body next_unit {:#x} 0 0", previous));
        self.answer("next_unit") as u64
    }
    fn has_live_state(&mut self, version: (u32, u32)) -> bool {
        self.log.push(format!("body live_state 0x0 {} {}", version.0 as i32, version.1 as i32));
        self.answer("live_state") != 0
    }
    fn add_to_town(&mut self, _player: u64, unit: u64) {
        self.log.push(format!("body add_to_town {:#x} 0 0", unit));
    }
    fn has_civ_points(&mut self, _player: u64) -> bool {
        self.log.push("body civ_points 0x0 0 0".to_owned());
        self.answer("civ_points") != 0
    }
    fn recount_population(&mut self, _player: u64) {
        self.log.push("body recount_population 0x0 0 0".to_owned());
    }
    fn recount_heroes(&mut self, _player: u64) {
        self.log.push("body recount_heroes 0x0 0 0".to_owned());
    }
    fn herd_repair(&mut self, herd: u64, version: (u32, u32)) {
        self.log.push(format!("body herd_repair {:#x} {} {}", herd, version.0 as i32, version.1 as i32));
    }
    fn register_herds(&mut self, _player: u64) {
        self.log.push("body register_herds 0x0 0 0".to_owned());
    }
    fn events_repair(&mut self, _player: u64, version: (u32, u32)) -> i32 {
        self.log.push(format!("body events_repair 0x0 {} {}", version.0 as i32, version.1 as i32));
        self.answer("events_repair") as i32
    }
    fn requeue(&mut self, _player: u64) {
        self.log.push("body requeue 0x0 0 0".to_owned());
    }
    fn capitols(&mut self, _player: u64) -> i32 {
        self.log.push("body capitols 0x0 0 0".to_owned());
        self.answer("capitols") as i32
    }
    fn tech_obsolete(&mut self, _player: u64, tech: i64) -> bool {
        self.log.push(format!("body tech_obsolete 0x0 {} 0", tech));
        self.answer("tech_obsolete") != 0
    }
    fn allow_tech(&mut self, _player: u64, tech: i64, allowed: bool) {
        self.log.push(format!("body tech_allow 0x0 {} {}", tech, i64::from(allowed)));
    }
    fn town_refresh(&mut self, town: u64) {
        self.log.push(format!("body town_refresh {:#x} 0 0", town));
    }
    fn media_batch(&mut self, player: u64) -> (Self::MediaOwner, usize) {
        ((), self.list_len(player, PlayerList::Media))
    }
    fn repatrol_unit(&mut self, player: u64, index: usize) -> Option<u64> {
        let unit = self.list_at(player, PlayerList::Repatrol, index);
        self.log.push(format!("body disabled {:#x} 0 0", unit));
        (self.answer("disabled") == 0).then_some(unit)
    }
    fn nearest_town(&mut self, unit: u64) -> u64 {
        self.log.push(format!("body nearest_town {:#x} 0 0", unit));
        self.answer("nearest_town") as u64
    }
    fn repatrol_point(&mut self, town: u64, unit: u64) -> Option<(u64, u64)> {
        self.log.push(format!("body town_patrol {:#x} 0 0", town));
        let patrol = self.answer("town_patrol");
        if patrol == 0 {
            return None;
        }
        let tile = GroupHost::unit(self, unit);
        self.log.push(format!("body patrol_nearest {:#x} {} {}", patrol, tile.tile_x, tile.tile_y));
        let point = self.answer("patrol_nearest") as u64;
        if point == 0 {
            return None;
        }
        self.log.push(format!("body patrol_of {:#x} 0 0", point));
        let group = self.answer("patrol_of") as u64;
        (group != 0).then_some((point, group))
    }
    fn new_patrol_goal(&mut self, point: u64, patrol: u64) -> u64 {
        self.log.push(format!("body new_patrol_goal {:#x} {} 0", point, patrol));
        self.answer("new_patrol_goal") as u64
    }
    fn keep_mobile(&mut self, group: u64) {
        self.log.push(format!("body keep_mobile {:#x} 0 0", group));
    }
    fn plan_patrol(&mut self, group: u64) {
        self.log.push(format!("body plan {:#x} 0 0", group));
    }
    fn kill_stranded(&mut self, unit: u64) {
        self.log.push(format!("body kill {:#x} 0 0", unit));
    }
    fn kill_unit(&mut self, _player: u64, unit: u64) {
        self.log.push(format!("body kill_unit {:#x} 0 0", unit));
    }
    fn unpatrolled_town(&mut self, player: u64, index: usize) -> Option<u64> {
        let town = self.list_at(player, PlayerList::Towns, index);
        if town == 0 {
            return None;
        }
        self.log.push(format!("body town_patrol {:#x} 0 0", town));
        (self.answer("town_patrol") == 0).then_some(town)
    }
    fn restore_off_map(&mut self, _player: u64, unit: u64) {
        if self.unit_tile(unit).0 != -10000 {
            return;
        }
        self.log.push(format!("body add_off_map {:#x} 0 0", unit));
    }
    fn line_of_sight(&mut self, unit: u64) -> f32 {
        self.log.push(format!("body line_of_sight {:#x} 0 0", unit));
        f32::from_bits(self.answer("line_of_sight") as u32)
    }
    fn complex_sight_off(&mut self, unit: u64) {
        self.log.push(format!("body complex_sight_off {:#x} 0 0", unit));
    }
    fn set_sight(&mut self, unit: u64, value: f32) {
        self.log.push(format!("body set_sight {:#x} {} 0", unit, value.to_bits()));
    }
    fn sight_zero(&mut self, unit: u64) {
        self.log.push(format!("body sight_zero {:#x} 0 0", unit));
    }
    fn sight_on(&mut self, unit: u64) {
        self.log.push(format!("body sight_on {:#x} 0 0", unit));
    }
    fn is_local(&mut self, _player: u64) -> bool {
        self.log.push("body is_local 0x0 0 0".to_owned());
        self.answer("is_local") != 0
    }
    fn waterless(&mut self, _player: u64) -> bool {
        self.log.push("body waterless 0x0 0 0".to_owned());
        self.answer("waterless") != 0
    }
    fn excludes_space_docks(&mut self, _player: u64) -> bool {
        self.log.push("body not_space 0x0 0 0".to_owned());
        self.answer("not_space") != 0
    }
    fn has_camouflage(&mut self, _player: u64) -> bool {
        self.log.push("body has_camouflage 0x0 0 0".to_owned());
        self.answer("has_camouflage") != 0
    }
    fn apply_camouflage(&mut self, player: u64, on: bool) {
        self.log.push("body camouflage_set 0x0 0 0".to_owned());
        if self.answer("camouflage_set") == 0 {
            return;
        }
        let mut previous = 0;
        loop {
            previous = self.next_player_unit(player, previous);
            if previous == 0 {
                break;
            }
            let unit = self.complex_of(previous);
            if unit == 0 || self.answer("set_has") == 0 || (on && self.answer("command_type") != 5000) {
                continue;
            }
            let timer = if on {
                self.world_long(crate::units::player_body::WORLD_CAMOUFLAGE_TIMING) as u32
            } else {
                self.log.push(format!("body cloakable_off {:#x} 0 0", unit));
                self.log.push(format!("body cloaked_off {:#x} 0 0", unit));
                0
            };
            self.log.push(format!("body set_camouflage_timer {:#x} {} 0", unit, timer));
            if !on {
                self.log.push(format!("body clear_u32c {:#x} 0 0", unit));
            }
        }
    }
    fn unit_tile(&mut self, unit: u64) -> (i32, i32) {
        self.log.push(format!("body tile_x {:#x} 0 0", unit));
        (self.answer("tile_x") as i32, self.answer("tile_y") as i32)
    }
    fn class_stats(&mut self, _player: u64, class: i64) -> u64 {
        self.log.push(format!("body class_stats 0x0 {} 0", class));
        self.answer("class_stats") as u64
    }
    fn terrain_mask(&mut self, stats: u64) -> u32 {
        self.log.push(format!("body terrain_mask {:#x} 0 0", stats));
        self.answer("terrain_mask") as u32
    }
    fn team_of(&mut self, _player: u64, id: u32) -> usize {
        self.log.push(format!("body team_count 0x0 {} 0", id));
        for i in 0..self.answer("team_count") {
            if self.answer("team_has") != 0 {
                return i as usize;
            }
        }
        0
    }
    fn button_loads(&mut self, stats: u64) -> i32 {
        self.log.push(format!("body button_loads {:#x} 0 0", stats));
        self.answer("button_loads") as i32
    }
    fn is_human(&mut self, _player: u64) -> bool {
        self.log.push("body is_human 0x0 0 0".to_owned());
        self.answer("is_human") != 0
    }
    fn button_release(&mut self, button: u64) {
        self.log.push(format!("body button_release {:#x} 0 0", button));
    }
    fn button_acquire(&mut self, button: u64) {
        self.log.push(format!("body button_acquire {:#x} 0 0", button));
    }
    fn refresh_visibility(&mut self, _player: u64) {
        self.log.push("body map_size 0x0 0 0".to_owned());
    }
    fn record_damage(&mut self, _player: u64, (attacker, amount): (usize, i32)) {
        self.log.push(format!("body damage_add 0x0 {} {}", attacker, amount));
    }
    fn is_enemy_attacker(&mut self, _player: u64, from: usize) -> bool {
        self.log.push(format!("body is_self 0x0 {} 0", from));
        self.answer("is_self") == 0 && self.answer("enemy_of") != 0
    }
    fn set_combat(&mut self, _player: u64, state: i64) {
        self.log.push(format!("body set_combat 0x0 {} 0", state));
    }
    fn bind_tree_and_reset_economy(&mut self, _player: u64) {
        self.log.push("body tech_set_player 0x0 0 0".to_owned());
        self.log.push("body bb44_clear 0x0 0 0".to_owned());
    }
    fn last_unit(&mut self, _player: u64) -> u64 {
        self.log.push("body last_unit 0x0 0 0".to_owned());
        self.answer("last_unit") as u64
    }
    fn complex_of(&mut self, unit: u64) -> u64 {
        self.log.push(format!("body complex_of {:#x} 0 0", unit));
        self.answer("complex_of") as u64
    }
    fn replace_complex(&mut self, unit: u64, swaps: &[(u64, u64)]) {
        self.log.push(format!("swaps complex {unit:#x} {swaps:x?}"));
    }
    fn replace_air_traffic(&mut self, player: u64, swaps: &[(u64, u64)]) {
        self.log.push(format!("swaps traffic {player:#x} {swaps:x?}"));
    }
    fn reset_record(&mut self, _: u64) {
        self.log.push("record".to_string());
        self.log.push("body stats_clear 0x0 0 0".to_owned());
        self.log.push("body stats_name 0x0 0 0".to_owned());
        self.log.push("body store_table 0x0 0 0".to_owned());
        let size = self.unit_class_count();
        self.log.push(format!("body upgrades_resize 0x0 {} 0", size));
    }
    fn reset_trade_and_buildings(&mut self, _: u64) {
        self.log.push("record trade and buildings".to_string());
    }
    fn list_op(&mut self, _player: u64, list: PlayerList, op: ListOp) -> u64 {
        match op {
            ListOp::Len | ListOp::At(_) | ListOp::Has(_) => {}
            ListOp::Clear(release) => self.log.push(format!("list clear {list:?} {release}")),
            _ => self.log.push(format!("list {list:?} {op:?}")),
        }
        let l = self.body_lists.entry(list).or_default();
        crate::units::player_lists::apply_vec(l, list, op)
    }
    fn clear_off_map(&mut self, _: u64) {
        self.log.push("clear off map".to_string());
    }
    fn repair_off_map(&mut self, _: u64) {
        self.log.push("repair off map".to_string());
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
    let active = new(&mut w, GroupKind::Selected, PLAYER, 0);
    let selected = new(&mut w, GroupKind::Selected, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    let viewed = w.unit(0x10, 1, 7, 0);
    w.viewed = viewed;
    w.log.clear();
    execute_selection_message(&mut w, PLAYER, |w| {
        assert_eq!(w.selections, [selected as u64; 2]);
        w.log.push("body execute".into());
    });
    assert_eq!(w.selections, [active as u64, selected as u64]);
    let (a, s) = (active as u64, selected as u64);
    assert_eq!(
        bodies(&w.log),
        vec![
            "body unit_reference 0x10 0 0".to_owned(),
            format!("body set_active {s:#x} 0 0"),
            "body executing_local 0x0 1 0".to_owned(),
            "body execute".into(),
            "body executing_local 0x0 0 0".to_owned(),
            format!("body set_selected {s:#x} 0 0"),
            format!("body set_active {a:#x} 0 0"),
            "body selected_viewed 0x0 0 0".to_owned(),
            "body set_selected_viewed 0x10 0 0".to_owned(),
            "body unit_reference 0x10 0 0".to_owned(),
            "body unit_dereference 0x10 0 0".to_owned(),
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
    let active = new(&mut w, GroupKind::Selected, PLAYER, 0);
    let selected = new(&mut w, GroupKind::Selected, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    w.hot_keys = (0..20).map(|i| new(&mut w, GroupKind::Saved, PLAYER, i + 1) as u64).collect();
    let (h3, h4, h5) = (w.hot_keys[3] as G, w.hot_keys[4] as G, w.hot_keys[5] as G);
    {
        add(&mut w, active, old);
        add(&mut w, h3, old);
        add(&mut w, h5, old);
    }
    w.complex_order = vec![old, new_unit];
    w.current = PLAYER;
    w.log.clear();
    units_swapped(&mut w, PLAYER, &[(0, new_unit), (old, new_unit)]);
    {
        assert!(
            !w.inspect(|world, _| contains(world, active, old))
                && w.inspect(|world, _| contains(world, active, new_unit))
        );
        assert!(w.inspect(|world, _| contains(world, selected, new_unit)));
        assert!(
            w.inspect(|world, _| contains(world, h3, new_unit)) && w.inspect(|world, _| contains(world, h5, new_unit))
        );
        assert!(!w.inspect(|world, _| contains(world, h4, new_unit)));
    }
    let b = bodies(&w.log);
    assert_eq!(
        b[..6],
        [
            "body next_complex 0x0 0 0".to_owned(),
            "swaps complex 0x10 [(0, 20), (10, 20)]".to_string(),
            "body next_complex 0x10 0 0".to_owned(),
            "swaps complex 0x20 [(0, 20), (10, 20)]".to_string(),
            "body next_complex 0x20 0 0".to_owned(),
            format!("swaps traffic {PLAYER:#x} [(0, 20), (10, 20)]"),
        ]
    );
    // the pair without an old unit skipped (the groups' own posts: the selection's removal and add, the two hot-key
    // groups'); the local player's post; the wall test answered 0: no site
    let tail = b[6..].to_vec();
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
            "body unbuilt_wall 0x20 0 0".to_owned(),
            format!("list {:?} {:?}", PlayerList::Wonders, ListOp::Replace(0x10, 0x20)),
        ]
    );
    // a foreign new unit leaves the groups without joining them; an unbuilt wall becomes a site
    w.body_answers.insert("unbuilt_wall", [1].into());
    w.log.clear();
    units_swapped(&mut w, PLAYER, &[(new_unit, foreign)]);
    {
        assert!(
            !w.inspect(|world, _| contains(world, active, new_unit))
                && !w.inspect(|world, _| contains(world, active, foreign))
        );
        assert!(!w.inspect(|world, _| contains(world, h3, foreign)));
    }
    assert!(w.log.contains(&format!("list {:?} {:?}", PlayerList::Sites, ListOp::Add(0x30))));
}

#[test]
fn reset_makes_the_groups_and_runs_the_record_in_order() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert("class_count", [2, 2].into());
    w.body_answers.insert("atc_new", [0xa1, 0xa2, 0xa3, 0xa4].into());
    w.body_answers.insert("world_long", [5, 3].into());
    w.body_answers.insert("effect", [0xe1, 0, 0xe3].into());
    w.viewed = w.unit(0x10, 1, 7, 0);
    w.refs.insert(0x10, 1);
    reset(&mut w, PLAYER, ());
    assert_eq!(w.hot_keys.len(), 20);
    assert_ne!(w.selections[0], w.selections[1]);
    assert_eq!(w.viewed, 0);
    assert_eq!(w.refs[&0x10], 0);
    let hot = "body set_hot_key ".to_owned();
    let ops: Vec<String> = bodies(&w.log).into_iter().filter(|l| !l.starts_with(&hot)).collect();
    let (a, s) = (w.selections[0], w.selections[1]);
    assert_eq!(
        ops,
        vec![
            format!("body set_active {a:#x} 0 0"),
            format!("body set_selected {s:#x} 0 0"),
            "body unit_dereference 0x10 0 0".to_owned(),
            "body set_viewed 0x0 0 0".to_owned(),
            "record".to_string(),
            "body stats_clear 0x0 0 0".to_owned(),
            "body stats_name 0x0 0 0".to_owned(),
            "body store_table 0x0 0 0".to_owned(),
            "body class_count 0x0 0 0".to_owned(),
            "body upgrades_resize 0x0 2 0".to_owned(),
            "body class_count 0x0 0 0".to_owned(),
            "body upgrade_new 0x0 0 0".to_owned(),
            "body upgrade_new 0x0 1 0".to_owned(),
            "body tech_new 0x0 0 0".to_owned(),
            "body tech_copy 0x0 0 0".to_owned(),
            "body atc_new 0x0 0 0".to_owned(),
            "body atc_set 0xa1 0 0".to_owned(),
            "body atc_new 0x0 0 0".to_owned(),
            "body atc_set 0xa2 1 0".to_owned(),
            "body atc_new 0x0 0 0".to_owned(),
            "body atc_set 0xa3 2 0".to_owned(),
            "body atc_new 0x0 0 0".to_owned(),
            "body atc_set 0xa4 3 0".to_owned(),
            "body world_long 0x0 48 0".to_owned(),
            "body world_long 0x0 22 0".to_owned(),
            "fields 5 3".to_string(),
            "body healed_clear 0x0 0 0".to_owned(),
            "body events_clear 0x0 1 0".to_owned(),
            "record trade and buildings".to_string(),
            "body effect 0x0 271 0".to_owned(),
            "body media_load 0xe1 0 0".to_owned(),
            format!("list {:?} {:?}", PlayerList::Media, ListOp::Add(0xe1)),
            "body effect 0x0 274 0".to_owned(),
            "body effect 0x0 275 0".to_owned(),
            "body media_load 0xe3 0 0".to_owned(),
            format!("list {:?} {:?}", PlayerList::Media, ListOp::Add(0xe3)),
        ]
    );
}

#[test]
fn repair_pointers_answers_the_air_traffic_then_the_events() {
    use crate::units::player_body::*;
    let mut w = World::default();
    let active = new(&mut w, GroupKind::Selected, PLAYER, 0);
    let selected = new(&mut w, GroupKind::Selected, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    w.hot_keys = (0..20).map(|i| new(&mut w, GroupKind::Saved, PLAYER, i + 1) as u64).collect();
    let site = w.unit(0x40, 9, 7, 0);
    w.u(site).has_tile_node = true;
    w.u(site).complex = 0x40;
    w.body_lists.insert(crate::units::player_lists::PlayerList::SiteIds, vec![9, 77]);
    w.body_answers.insert("atc_repair", [0, 0, 0, 3].into());
    w.body_answers.insert("events_repair", [7].into());
    w.body_lists.insert(PlayerList::Towns, vec![0x50, 0x60]);
    w.body_answers.insert("town_patrol", [0, 1].into());
    // the player's id (PLAYER >> 8) is past 0: its towns come back as saved
    w.body_answers.insert("make_saved_towns", [1].into());
    let repair = begin_repair(&mut w, PLAYER, (0, 0x100));
    assert!(!repair.needs_blink());
    set_saved_group(active as u64, 2);
    assert_eq!(repair.finish(&mut w, None), 7);
    assert_eq!(
        w.inspect(|world, _| saved_group_of(world, active as u64)),
        2,
        "last air traffic failure skips active selection repair"
    );
    let b = bodies(&w.log);
    assert!(b.contains(&format!("list {:?} {:?}", PlayerList::Sites, ListOp::Add(0x40))));
    // the second town (0x60) is asked first and refreshed; the first answered patrolled
    assert!(b.contains(&"body town_refresh 0x60 0 0".to_owned()));
    assert!(!b.contains(&"body town_refresh 0x50 0 0".to_owned()));
    // a newer save repairs the off-map records instead of rescanning the units
    assert!(w.log.contains(&"repair off map".to_string()));
    // no capitol: the capitol allowed; the settlement not obsolete: settlement and town center off
    assert!(b.contains(&"body tech_allow 0x0 1053 1".to_owned()));
    assert!(b.contains(&"body tech_allow 0x0 1028 0".to_owned()));
    assert!(b.contains(&"body tech_allow 0x0 1025 0".to_owned()));
    assert_eq!(b.last().unwrap(), &"body recount_heroes 0x0 0 0".to_owned());
}

#[test]
fn civ_blink_is_requested_before_site_repair_when_points_are_available() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert("atc_repair", [0, 0, 0, 3].into());
    w.body_answers.insert("civ_points", [1].into());
    w.body_answers.insert("make_saved_towns", [1].into());
    let repair = begin_repair(&mut w, PLAYER, (0, 0x100));
    assert!(repair.needs_blink());
    let b = bodies(&w.log);
    assert_eq!(b.last().unwrap(), &"body civ_points 0x0 0 0".to_owned());
    assert!(!b.contains(&"body recount_population 0x0 0 0".to_owned()));
    let active = new(&mut w, GroupKind::Selected, PLAYER, 0);
    let selected = new(&mut w, GroupKind::Selected, PLAYER, 0);
    w.selections = [active as u64, selected as u64];
    w.hot_keys = (0..20).map(|i| new(&mut w, GroupKind::Saved, PLAYER, i + 1) as u64).collect();
    w.body_answers.insert("events_repair", [9].into());
    set_saved_group(active as u64, 2);
    assert_eq!(repair.finish(&mut w, Some(0)), 9);
    assert_eq!(
        w.inspect(|world, _| saved_group_of(world, active as u64)),
        w.hot_keys[2],
        "blink success overrides air traffic failure"
    );
}

#[test]
fn the_stranded_units_die_and_the_media_unload_last_first() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_lists.insert(PlayerList::Stranded, vec![0x10, 0, 0x20]);
    kill_stranded_units(&mut w, PLAYER);
    assert_eq!(
        bodies(&w.log),
        vec![
            "body kill 0x20 0 0".to_owned(),
            "body kill_unit 0x20 0 0".to_owned(),
            "body unit_dereference 0x20 0 0".to_owned(),
            "body kill 0x10 0 0".to_owned(),
            "body kill_unit 0x10 0 0".to_owned(),
            "body unit_dereference 0x10 0 0".to_owned(),
            format!("list clear {:?} false", PlayerList::Stranded),
        ]
    );
    w.log.clear();
    w.body_lists.insert(PlayerList::Media, vec![0xa, 0xb]);
    unload_all_media(&mut w, PLAYER);
    assert_eq!(
        bodies(&w.log),
        vec![
            "body media_unload 0xb 0 0".to_owned(),
            "body media_unload 0xa 0 0".to_owned(),
            format!("list clear {:?} false", PlayerList::Media),
        ]
    );
}

#[test]
fn the_sight_pulse_raises_then_drops_each_units_sight() {
    use crate::units::player_body::*;
    let mut w = World::default();
    let u = w.unit(0x10, 7, 9, 0);
    w.body_answers.insert("line_of_sight", [2.5f32.to_bits() as i64].into());
    pulse_sight(&mut w, PLAYER, true, 10.0, 7);
    let s = 7.5f32.to_bits();
    assert_eq!(
        bodies(&w.log),
        vec![
            format!("body line_of_sight {u:#x} 0 0"),
            format!("body complex_sight_off {u:#x} 0 0"),
            format!("body set_sight {u:#x} {s} 0"),
            format!("body sight_on {u:#x} 0 0"),
            format!("body complex_sight_off {u:#x} 0 0"),
            format!("body sight_zero {u:#x} 0 0"),
            format!("body sight_on {u:#x} 0 0"),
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
    w.body_answers.insert("is_local", [1, 1].into());
    w.body_answers.insert("waterless", [1].into());
    assert_eq!(apply_map_restrictions(&mut w, PLAYER).collect::<Vec<_>>(), [None, Some(728)]);
    let b = bodies(&w.log);
    assert_eq!(b[1], "body waterless 0x0 0 0".to_owned());
    for t in [2023, 10007, 3047, 1022] {
        assert!(b.contains(&format!("body tech_allow 0x0 {t} 0")));
    }
    // a space map (NOT_SPACE answered 0): the local player's Ctrl+D selects the space docks
    assert_eq!(b.last().unwrap(), &"body is_local 0x0 0 0".to_owned());
}

#[test]
fn both_docks_bind_in_order_and_remote_players_only_apply_tech_restrictions() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert("is_local", [1, 1, 1].into());
    assert_eq!(apply_map_restrictions(&mut w, PLAYER).collect::<Vec<_>>(), [None, Some(36), Some(728)]);
    w.log.clear();
    w.body_answers.insert("not_space", [1].into());
    assert_eq!(apply_map_restrictions(&mut w, PLAYER).count(), 0);
    let b = bodies(&w.log);
    for t in [15000, 15009, 1089, 15029] {
        assert!(b.contains(&format!("body tech_allow 0x0 {t} 0")));
    }
}

#[test]
fn the_camouflage_power_times_the_idle_units_of_its_set() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert("has_camouflage", [1, 1].into());
    w.body_answers.insert("camouflage_set", [0x77, 0x77].into());
    // two units: 0x10 (complex 0x11, in the set, idle), 0x20 (no complex unit)
    w.body_answers.insert("next_unit", [0x10, 0x20, 0, 0x10, 0x20, 0].into());
    w.body_answers.insert("complex_of", [0x11, 0, 0x11, 0].into());
    w.body_answers.insert("set_has", [1, 1].into());
    w.body_answers.insert("command_type", [5000].into());
    w.body_answers.insert("world_long", [12].into());
    camouflage(&mut w, PLAYER, true);
    assert!(w.log.contains(&"body set_camouflage_timer 0x11 12 0".to_owned()));
    w.log.clear();
    camouflage(&mut w, PLAYER, false);
    let b = bodies(&w.log);
    let n = b.iter().position(|l| l.starts_with("body cloakable_off ")).unwrap();
    assert_eq!(
        b[n..n + 4],
        [
            "body cloakable_off 0x11 0 0".to_owned(),
            "body cloaked_off 0x11 0 0".to_owned(),
            "body set_camouflage_timer 0x11 0 0".to_owned(),
            "body clear_u32c 0x11 0 0".to_owned(),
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
    w.body_answers.insert("tile_x", [10, 19, 13, 15].into());
    w.body_answers.insert("tile_y", [10, 10, 14, 13].into());
    w.body_lists.insert(PlayerList::Sites, vec![0xa, 0xb, 0xc]);
    assert_eq!(nearest_construction_site(&mut w, PLAYER, 0x10), 0xb);
    // a site 10 tiles off (100) is not near
    w.body_answers.insert("tile_x", [0, 10].into());
    w.body_answers.insert("tile_y", [0, 0].into());
    w.body_lists.insert(PlayerList::Sites, vec![0xa]);
    assert_eq!(nearest_construction_site(&mut w, PLAYER, 0x10), 0);
    // land and deep water and space: 4 | 2 | 8
    w.body_answers.insert("class_stats", [0x99].into());
    w.body_answers.insert("terrain_mask", [1 | 2 | 0x1000].into());
    assert_eq!(citizen_passability(&mut w, PLAYER), 14);
    assert_eq!(citizen_passability(&mut w, PLAYER), 0);
    w.body_answers.insert("team_count", [3].into());
    w.body_answers.insert("team_has", [0, 1].into());
    assert_eq!(team_index(&mut w, PLAYER), 1);
}

#[test]
fn the_complex_unit_walk_skips_the_plain_units() {
    use crate::units::player_body::*;
    let mut w = World::default();
    w.body_answers.insert("last_unit", [1].into());
    // the first unit 0x10 is plain; its next 0x20 has the complex unit 0x20
    w.body_answers.insert("next_unit", [0x10, 0x20].into());
    w.body_answers.insert("complex_of", [0, 0x20].into());
    assert_eq!(next_complex_unit(&mut w, PLAYER, 0), 0x20);
    // no last unit: none
    assert_eq!(next_complex_unit(&mut w, PLAYER, 0), 0);
    // the damage of an enemy: combat
    w.log.clear();
    w.body_answers.insert("enemy_of", [1].into());
    damage_taken(&mut w, PLAYER, 2, 30);
    assert_eq!(bodies(&w.log).last().unwrap(), &"body set_combat 0x0 2 0".to_owned());
    // gaia's damage counts only
    w.log.clear();
    damage_taken(&mut w, PLAYER, 0, 30);
    assert_eq!(bodies(&w.log), vec!["body damage_add 0x0 0 30".to_owned()]);
}

#[test]
fn member_addition_retains_the_unit_in_the_groups_world() {
    use crate::world::{group::Group, unit::Unit};
    let mut world = crate::World::new();
    let (id, handle) = world.units_mut().insert(Box::new(Unit::new(true)), true);
    let count = world.units().holders(id).unwrap();
    let group = world.groups_mut().alloc(Group { kind: GroupKind::Selected, ..Default::default() });
    let member = GroupUnit { unit_type: 17, kind_flags: 4, ..Default::default() };
    super::step::UnitStep::new(&mut world, handle, false).append_member(group.to_raw(), &member, true);
    let selection = world.groups().get(group).unwrap();
    assert_eq!(selection.units, [handle]);
    assert_eq!(selection.kind_flags, 4);
    assert_eq!(selection.type_counts.get(&17), Some(&1));
    assert!(selection.needs_sort);
    assert_eq!(world.units().holders(id), Some(count + 1));
}

#[test]
fn clearing_a_group_observes_members_appended_by_a_release_callback() {
    let mut w = World::default();
    let a = w.unit(0x10, 1, 7, 1);
    let b = w.unit(0x20, 2, 9, 2);
    let g = new(&mut w, GroupKind::Saved, PLAYER, 0);
    add(&mut w, g, a);
    w.append_on_release = Some((g, b));
    clear(&mut w, g);
    assert!(w.append_on_release.is_none());
    assert_eq!((w.refs(a), w.refs(b)), (0, 0));
    assert!(w.inspect(|world, _| units(world, g)).is_empty());
    assert!(w.inspect(|world, _| type_counts(world, g)).is_empty());
    assert_eq!(w.inspect(|world, _| kind_flags_of(world, g as u64)), 0);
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

#[test]
fn selection_outlines_clear_once_when_the_building_loses_its_template() {
    let mut w = World::default();
    let building = w.unit(0x10, 1, 7, 0);
    let u = w.u(building);
    u.category = 2;
    u.built = true;
    u.ae_templates[0] = 1;
    u.ae_scale = 1.0;
    let g = new(&mut w, GroupKind::Selected, PLAYER, 0);
    add(&mut w, g, building);
    w.current = PLAYER;
    w.selected = g as u64;
    w.log.clear();
    show_selection_areas(&mut w, g);
    assert!(w.log[0].starts_with("outlines "));
    w.u(building).ae_templates[0] = 0;
    show_selection_areas(&mut w, g);
    show_selection_areas(&mut w, g);
    assert_eq!(&w.log[1..], ["clear outlines"]);
    dereference(&mut w, g);
}

#[test]
fn path_members_preserve_request_order_and_skip_missing_dead_disabled_and_departed_units() {
    let mut w = World::default();
    let g = new(&mut w, GroupKind::Active, PLAYER, 0);
    for index in 1..=6 {
        let u = w.unit(index, if index == 1 { 0x8000_0001 } else { index as u32 }, 7, 0);
        if index != 5 {
            add(&mut w, g, u);
        }
    }
    w.u(2).hit_points = 0;
    w.u(3).disabled = true;
    w.u(4).has_tile = false;
    let request =
        PathRequest { path: 13, unit_ids: vec![6, 2, 3, 4, 99, 5, 6, 0x8000_0001_u32 as i32], ..Default::default() };
    w.paths.insert(13, Path { done: true, refs: 1, ..Default::default() });
    crate::world::game_hooks::with_world_mut(|world| {
        world.groups_mut().get_raw_mut(g as usize as u64).unwrap().requests.insert(1, request);
    });
    move_along_found_paths(&mut w, g);
    assert_eq!(w.paths[&13].refs, 0);
    assert_eq!(w.group_paths, vec![(6, vec![]), (6, vec![]), (1, vec![])]);
    dereference(&mut w, g);
}

#[test]
fn keeping_members_resumes_at_the_removed_slot_and_releases_references() {
    let mut world = World::default();
    let group = new(&mut world, GroupKind::Saved, PLAYER, 4);
    let units_to_add = [1, 2, 3, 4, 5].map(|id| world.unit(0x100 + id as u64, id, 7, 1));
    for unit in units_to_add {
        add(&mut world, group, unit);
    }
    for id in [1, 3, 4] {
        world.keeps.insert(id, false);
    }
    keep(&mut world, group, 1);
    assert_eq!(world.inspect(|world, _| units(world, group)), [units_to_add[1], units_to_add[4]]);
    assert_eq!(units_to_add.map(|u| world.refs(u)), [0, 1, 0, 0, 1]);
    dereference(&mut world, group);
}
