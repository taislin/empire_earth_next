use super::*;
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

#[derive(Default)]
pub(crate) struct Mock {
    pub records: Vec<(Class, GhostObj)>,
    pub ghosts: Vec<u64>,
    pub parts: Vec<i32>,
    pub turns: Vec<(i32, i32)>,
    pub corners: Vec<i32>,
    pub changed: bool,
    pub nested: Option<Box<Mock>>,
    pub locked: Rc<Cell<bool>>,
    pub blocked: Vec<[i32; 2]>,
    pub terrain: BTreeMap<[i64; 2], i32>,
    pub units: Vec<u64>,
    pub overlap_queries: usize,
    pub hidden: bool,
    pub off_map: bool,
    pub located: Vec<[f32; 3]>,
    pub released: Vec<u64>,
    pub immunity: bool,
}

pub(crate) struct Guard(Rc<Cell<bool>>);
impl Drop for Guard {
    fn drop(&mut self) {
        assert!(self.0.replace(false));
    }
}

impl GhostHost for Mock {
    type Guard = Guard;
    fn lock(&self) -> Guard {
        assert!(!self.locked.replace(true));
        Guard(self.locked.clone())
    }
    fn changed(&mut self, on: bool) {
        assert!(self.locked.get());
        self.changed = on;
    }
    fn parts<const N: usize>(&self, i: usize) -> (usize, [u64; N]) {
        let tail = self.ghosts.get(i..).unwrap_or_default();
        (self.ghosts.len(), std::array::from_fn(|n| tail.get(n).copied().unwrap_or(0)))
    }
    fn clear(&mut self) {
        assert!(self.locked.get());
        self.ghosts.clear();
    }
    fn create(&mut self, class: Class, _: u64, no_media: bool) -> u64 {
        if self.records.is_empty() {
            if let Some(inner) = self.nested.as_deref_mut() {
                crate::units::ghost_make::build_wall_ghosts(inner, &[[77, 88]], &[5], 12, 9, 0.);
            }
        }
        let mut o = GhostObj::default();
        o.reset();
        o.fields.mNoMedia = no_media;
        self.records.push((class, o));
        self.records.len() as u64
    }
    fn classes<const N: usize>(&self, indices: [i64; N]) -> [Class; N] {
        indices.map(|index| Class {
            handle: index as u64,
            kind: index,
            size: 1,
            fixed: index == UNIT_TYPE_ROBOTIC_FARM,
            ..Default::default()
        })
    }
    fn gate_class(&self, handle: u64) -> Class {
        self.class(handle as i64)
    }
    fn wall_class(&self, _: u64, tech: i64) -> Class {
        self.class(tech)
    }
    fn farm_type(&self, _: u64) -> i64 {
        UNIT_TYPE_ROBOTIC_FARM
    }
    fn wall_piece(&mut self, index: i32) -> (usize, bool) {
        self.parts.push(index);
        if index == 5 {
            (2, true)
        } else {
            (0, false)
        }
    }
    fn orient_wall(&mut self, _: u64, c: i32) {
        self.corners.push(c);
    }
    fn animate(&mut self, g: u64, index: i32) {
        self.edit(g, |o| o.fields.mAnimation = index);
    }
    fn placement(&self, g: u64) -> Placement {
        let (class, o) = self.records[g as usize - 1];
        Placement {
            class,
            tile: [o.fields.mTileX, o.fields.mTileY],
            transformation: o.transformation,
            placeable: o.fields.mCanPlace,
            ..Default::default()
        }
    }
    fn edit(&mut self, target: impl Into<GhostEdit>, edit: impl FnOnce(&mut GhostObj)) {
        let target = target.into();
        edit(&mut self.records[target.handle() as usize - 1].1);
        if let GhostEdit::Publish(g) = target {
            self.ghosts.push(g);
        }
    }
    fn terrain(&self, x: i64, y: i64) -> Option<i32> {
        (x >= 0 && y >= 0).then(|| *self.terrain.get(&[x, y]).unwrap_or(&0))
    }
    fn terrain_height(&self, _: i32, _: i32) -> f32 {
        2.
    }
    fn mesh_height(&self, _: f32, _: f32) -> f32 {
        3.
    }
    fn can_place(&mut self, _: u64, _: [f32; 3], x: i32, y: i32) -> bool {
        !self.blocked.contains(&[x, y])
    }
    fn unblocked(&mut self, _: u64, x: i32, y: i32) -> bool {
        !self.blocked.contains(&[x, y])
    }
    fn edge(&self, x: i32, y: i32) -> bool {
        x == 0 || y == 0
    }
    fn volcano_blocked(&self, _: u64, _: [i32; 2]) -> bool {
        self.immunity
    }
    fn space_site_open(&self, _: u64) -> bool {
        true
    }
    fn space_yaw(&self, _: u64) -> f32 {
        0.75
    }
    fn facing(&self, _: [i32; 2], _: bool) -> usize {
        0
    }
    fn overlaps(&mut self, _: u64, u: u64) -> bool {
        self.overlap_queries += 1;
        u == 40
    }
    fn units(&self, _: i32, _: i32) -> Vec<u64> {
        self.units.clone()
    }
    fn in_view(&self) -> bool {
        !self.hidden
    }
    fn ground(&mut self) -> (bool, [f32; 3]) {
        (!self.off_map, [10.2, 10.9, -1.])
    }
    fn land_building(&self, _: Class) -> bool {
        true
    }
    fn farm_slot(&mut self, tile: [i32; 2], direction: i32) -> [i32; 2] {
        crate::units::uu_tiles::slot_tile(tile, direction)
    }
    fn locate(&mut self, _: u64, position: [f32; 3]) {
        self.located.push(position);
    }
    fn pick(&self) -> u64 {
        31
    }
    fn wall(&self, u: u64) -> Option<Wall> {
        Some(Wall { tile: [3, 4], marked_direction: (u == 31).then_some(3) })
    }
    fn release(&mut self, u: u64) {
        self.released.push(u);
    }
    fn cursor_tile(&self) -> [i32; 2] {
        [0, 0]
    }
    fn gate_tiles(&self, [x, y]: [i32; 2], _: i32) -> Vec<[i32; 2]> {
        (0..5).map(|i| [x + i, y]).collect()
    }
    fn turn_gate(&mut self, _: u64, d: i32, p: i32) {
        self.turns.push((d, p));
    }
}

fn building(kind: i64, size: i64) -> Mock {
    let mut h = Mock::default();
    let g = h.create(Class { size, ..h.class(kind) }, 9, false);
    h.edit(g, |o| o.tile(10, 10));
    h.add(g);
    h
}

#[test]
fn the_footprint_offset_follows_the_size() {
    for (size, d) in [(1, 1.), (3, 2.), (4, 2.5)] {
        assert_eq!(footprint_offset(&mut building(0, size), 1), d);
    }
}

#[test]
fn a_plain_building_fills_its_square_and_heights() {
    let mut h = building(0, 2);
    h.terrain.insert([10, 10], TERRAIN_SHALLOW_WATER);
    fill_square(&mut h, 1);
    let f = h.records[0].1.fields;
    assert!(f.mCanPlace);
    assert_eq!(f.mFootprint.iter().flatten().filter(|&&v| v).count(), 9);
    assert_eq!(f.mHeights[ROW as usize + 1], 0.);
    assert_eq!(f.mHeights[0], 2.);
    h.blocked.push([11, 11]);
    fill_square(&mut h, 1);
    assert!(h.placement(1).placeable);
    h.blocked.push([9, 9]);
    fill_square(&mut h, 1);
    assert!(!h.placement(1).placeable);
}

#[test]
fn a_dock_needs_three_land_rim_tiles() {
    let mut h = building(UNIT_TYPE_DOCK, 1);
    for i in 9..=11 {
        for j in 9..=11 {
            h.terrain.insert([i, j], TERRAIN_DEEP_WATER);
        }
    }
    for j in 9..=11 {
        h.terrain.insert([9, j], 0);
        fill_square(&mut h, 1);
        assert_eq!(h.placement(1).placeable, j == 11);
        assert_eq!(h.records[0].1.fields.mFootprint[0][0], j == 11);
    }
}

#[test]
fn a_space_dock_turns_to_its_yaw() {
    let mut h = building(UNIT_TYPE_SPACE_DOCK, 3);
    fill_square(&mut h, 1);
    let o = h.records[0].1;
    let mut expected = GhostObj::default();
    expected.yaw(0.75);
    assert_eq!(o.transformation, expected.transformation);
    assert!(o.fields.mCanPlace);
    assert_eq!(o.fields.mFootprint.iter().flatten().filter(|&&v| v).count(), 9);
}

#[test]
fn a_mining_building_needs_its_overlap_unit() {
    let mut h = building(0, 3);
    h.records[0].0.category = CATEGORY_MINING_BUILDING;
    h.units = vec![40, 41];
    fill_square(&mut h, 1);
    assert!(h.placement(1).placeable);
    assert_eq!(h.overlap_queries, 1);
    assert_eq!(h.records[0].1.fields.mFootprint.iter().flatten().filter(|&&v| v).count(), 9);
}

#[test]
fn the_preview_moves_each_ghost_and_refills_it() {
    let mut h = building(0, 1);
    preview_placement(&mut h);
    assert!(!h.locked.get());
    assert!(h.changed);
    assert_eq!(h.located, [[10.5, 10.5, 3.]]);
    assert!(h.placement(1).placeable);
    h.off_map = true;
    preview_placement(&mut h);
    assert_eq!(h.placement(1).position(), [10.2, 10.9, -1.]);
    assert!(!h.placement(1).placeable);
    h.hidden = true;
    preview_placement(&mut h);
    assert!(!h.changed);
    assert_eq!(h.located.len(), 2);
    assert!(!h.locked.get());
}

#[test]
fn the_gate_preview_takes_a_marked_walls_direction() {
    let mut h = Mock::default();
    crate::units::ghost_make::create_gate(&mut h, 0., 50, 9);
    h.turns.clear();
    h.units = vec![31];
    h.terrain.insert([3, 4], TERRAIN_SHALLOW_WATER);
    let mut d = 1;
    preview_gate(&mut h, &mut d);
    assert_eq!(d, 3);
    assert_eq!(h.released, [31]);
    assert_eq!(h.turns, [(3, 2), (3, 0), (3, 4)]);
    assert!(h.records.iter().all(|(_, g)| g.fields.mCanPlace && g.fields.mFootprint[0][0]));
    assert_eq!(h.placement(2).position(), [5.5, 4.5, 0.]);
    h.units = vec![30, 31];
    preview_gate(&mut h, &mut d);
    assert!(h.records.iter().all(|(_, g)| !g.fields.mCanPlace));
}

#[test]
fn volcano_needs_unblocked_interior_without_immunity() {
    let mut h = building(UNIT_TYPE_VOLCANO, 1);
    fill_square(&mut h, 1);
    assert!(h.placement(1).placeable);
    h.immunity = true;
    fill_square(&mut h, 1);
    assert!(!h.placement(1).placeable);
    h.immunity = false;
    h.edit(1, |o| o.tile(0, 1));
    fill_square(&mut h, 1);
    assert!(!h.placement(1).placeable);
}

#[test]
fn invalid_runway_disqualifies_the_whole_airport() {
    let mut h = Mock::default();
    crate::units::ghost_make::create(&mut h, UNIT_TYPE_AIRPORT, 9, 0., false);
    h.blocked.push([10, 12]);
    preview_placement(&mut h);
    assert_eq!(h.placement(4).tile, [10, 13]);
    assert!(h.records.iter().all(|(_, o)| !o.fields.mCanPlace));
}

#[test]
fn both_farm_types_take_their_slot_from_the_initial_cursor_tile() {
    let mut h = building(0, 1);
    for kind in [UNIT_TYPE_FARM, UNIT_TYPE_ROBOTIC_FARM] {
        let g = h.create(h.class(kind), 9, false);
        h.add(g);
    }
    preview_placement(&mut h);
    assert_eq!(h.placement(1).tile, [10, 10]);
    assert_eq!(h.placement(2).tile, [8, 12]);
    assert_eq!(h.placement(3).tile, [10, 12]);
}
