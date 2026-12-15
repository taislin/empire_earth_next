use super::*;
use std::collections::VecDeque;
#[derive(Default)]
struct Mock {
    turns: Vec<(u64, i32, i32)>,
    links: Vec<(u64, u64)>,
    actions: Vec<(u64, u32)>,
    health: Option<(u64, f32)>,
    replaced: Vec<(u64, i64, u64)>,
    parts: [u64; 5],
    queried: Vec<i32>,
    dead: Option<u64>,
    checked: Vec<u64>,
    colors: Vec<(u64, Option<u32>)>,
    visits: Vec<u64>,
    events: Vec<&'static str>,
    at: [i32; 2],
    point: [f32; 3],
    occupants: Vec<u64>,
    posts: Vec<(u64, f32)>,
    ratios: VecDeque<f32>,
    units: Vec<u64>,
    level: bool,
    level_checks: usize,
    gate: Option<([i32; 2], i32)>,
    filter: Option<i32>,
    player_lists: std::collections::VecDeque<Vec<u64>>,
    sides: [Option<Vec<u64>>; 4],
    fits: Vec<([i32; 2], i32, u32)>,
    rings: Vec<i32>,
}

fn replace(h: &mut Mock, r: crate::units::uu_body::Replacement) -> u64 {
    h.replaced.push((r.unit, r.player, r.class));
    r.unit + if r.class == 42 { 10 } else { 20 }
}
impl GateHost for Mock {
    fn owner_class(&mut self, _: i32, _: i32) -> GatePlan {
        GatePlan { player: 5, class: 42 }
    }
    fn wall_type(&mut self, _: u64) -> Option<u32> {
        Some(0x30)
    }
    fn condition(&mut self, _: u64) -> f32 {
        self.ratios.pop_front().unwrap()
    }
    fn player_id(&mut self, _: u64) -> u32 {
        u32::MAX
    }
    fn rotate(&mut self, p: u64, d: i32, i: i32) {
        self.turns.push((p, d, i))
    }
    fn link_parts(&mut self, a: u64, b: u64) {
        self.links.push((a, b))
    }
    fn start(&mut self, p: u64, a: u32) {
        self.actions.push((p, a))
    }
    fn post(&mut self, p: u64) -> [f32; 3] {
        [p as f32, 0., 0.]
    }
    fn height(&mut self, x: f32, _: f32) -> f32 {
        x
    }
    fn place_post(&mut self, p: u64, at: [f32; 3]) {
        self.posts.push((p, at[2]))
    }
    fn set_health(&mut self, p: u64, health: f32) {
        self.health = Some((p, health))
    }
    fn replacement(&mut self, _: u64) -> (u64, i32) {
        (6, 3)
    }
    fn complex(&mut self, u: u64) -> u64 {
        u
    }
    fn part(&mut self, _: u64, _: u64, i: i32) -> u64 {
        self.queried.push(i);
        self.parts[i as usize]
    }
    fn owner(&mut self, _: u64) -> u32 {
        1
    }
    fn command(&mut self, _: u64) -> u32 {
        15002
    }
    fn all_built_alive(&mut self, units: &[u64]) -> bool {
        units.iter().all(|&u| {
            self.checked.push(u);
            self.dead != Some(u)
        })
    }
    fn tile(&mut self, _: u64) -> [i32; 2] {
        self.at
    }
    fn face(&mut self, u: u64, facing: WallFacing) {
        let d = match facing {
            WallFacing::Clear => None,
            WallFacing::Highlight(d) => Some(d),
            WallFacing::Turned(_) => unreachable!(),
        };
        self.colors.push((u, d))
    }
    fn occupants(&mut self, _: [i32; 2]) -> Vec<u64> {
        self.occupants.clone()
    }
    fn highlighted_on(&mut self, tile: [i32; 2]) -> Option<u32> {
        self.occupants(tile).into_iter().find_map(|u| (u == 8).then_some(3))
    }
    fn targetable(&mut self, u: u64) -> bool {
        u == 8
    }
    fn previous(&mut self, u: u64) -> u64 {
        if u == 3 {
            2
        } else {
            0
        }
    }
    fn next(&mut self, u: u64) -> u64 {
        if u == 2 {
            3
        } else {
            0
        }
    }
    fn append_part(&mut self, _: u64, u: u64, corners: i32, out: &mut Vec<[i32; 2]>) {
        assert_eq!(corners, 1);
        self.visits.push(u);
        if u == 2 {
            out.extend([[1, 2], [3, 2], [1, 2], [0, 1]])
        }
    }
    fn created(&mut self, _: u64, _: u64) {
        self.events.push("building")
    }
    fn close_head(&mut self, _: u64, _: u64) {
        self.events.push("close")
    }
    fn complete_space(&mut self, _: u64) {
        self.events.push("space")
    }
    fn sinking(&mut self, _: u64) -> bool {
        false
    }
    fn waypoint(&mut self, _: u64) -> [f32; 3] {
        self.point
    }
    fn gate_tiles(&mut self, tile: [i32; 2], direction: i32) -> Vec<[i32; 2]> {
        self.gate = Some((tile, direction));
        vec![tile]
    }
    fn on_tiles(&mut self, tiles: &[[i32; 2]], kind: Option<i32>, units: &mut Vec<u64>) {
        assert_eq!(tiles, [self.gate.unwrap().0]);
        self.filter = kind;
        units.extend_from_slice(&self.units);
    }
    fn level(&mut self, _: &[[i32; 2]]) -> bool {
        self.level_checks += 1;
        self.level
    }
    fn player_walls(&mut self, _: i32, _: i32) -> Vec<u64> {
        self.player_lists.pop_front().unwrap()
    }
    fn fits(&mut self, tile: [i32; 2], direction: i32, kind: u32, units: &mut Vec<u64>) -> bool {
        self.fits.push((tile, direction, kind));
        if let Some(walls) = &self.sides[direction as usize - 1] {
            units.extend_from_slice(walls);
            true
        } else {
            false
        }
    }
    fn ring(&mut self, _: u64, radius: i32) -> Vec<[i32; 2]> {
        self.rings.push(radius);
        if radius == 2 {
            vec![[3, 4]]
        } else {
            Vec::new()
        }
    }
}

#[test]
fn a_gate_fits_on_five_built_walls_on_level_tiles() {
    let mut h = Mock { units: vec![1, 2, 3, 4, 5], level: true, ..Default::default() };
    let mut out = Vec::new();
    assert!(wall_gate_fit(&mut h, [3, 4], 2, 0x30, &mut out));
    assert_eq!(h.gate, Some(([3, 4], 2)));
    assert_eq!(h.filter, Some(0x30));
    assert_eq!(out, h.units);
    out.clear();
    h.units.pop();
    assert!(!wall_gate_fit(&mut h, [3, 4], 2, 0x30, &mut out));
    assert!(out.is_empty());
    assert_eq!(h.level_checks, 1);
}

#[test]
fn uneven_tiles_preserve_five_candidates_for_the_capture() {
    let mut h = Mock { units: vec![1, 2, 3, 4, 5], ..Default::default() };
    let mut out = Vec::new();
    assert!(!wall_gate_fit(&mut h, [3, 4], 2, 0x30, &mut out));
    assert_eq!(out, h.units);
}

#[test]
fn a_dead_wall_stops_the_check() {
    let mut h = Mock { dead: Some(2), ..Default::default() };
    h.units = vec![1, 2, 3, 4, 5];
    let mut out = Vec::new();
    assert!(!wall_gate_fit(&mut h, [0, 0], 1, 1, &mut out));
    assert!(out.is_empty());
    assert_eq!(h.checked, [1, 2]);
}

#[test]
fn a_gate_is_built_from_the_five_walls() {
    let mut h = Mock { units: (10..16).collect(), ratios: [1., 0.75, 0.5, 0.75, 1.].into(), ..Default::default() };
    h.sides[2] = Some(vec![10, 11, 12, 13, 14]);
    let completion = build_gate(&mut h, [7, 8], 1, 99, 3, replace);
    assert_eq!(h.replaced, (10..15).map(|u| (u, i64::from(u32::MAX), 42)).collect::<Vec<_>>());
    assert_eq!(h.turns, [(20, 3, 0), (21, 3, 1), (22, 3, 2), (23, 3, 3), (24, 3, 4)]);
    assert_eq!(h.links, [(24, 20), (20, 23), (23, 21), (21, 22)]);
    assert_eq!(
        h.actions,
        [(24, ACTION_IDLE), (20, ACTION_IDLE), (23, ACTION_CLOSED), (21, ACTION_CLOSED), (22, ACTION_CLOSED)]
    );
    assert_eq!(h.health, Some((22, 0.5)));
    assert_eq!(h.posts, [(24, 20.), (20, 20.)]);
    assert_eq!(completion.map(|(plan, g)| (plan.player, plan.class, g)), Some((5, 42, 22)));
}
#[test]
fn no_wall_no_gate() {
    let mut h = Mock::default();
    let completion = build_gate(&mut h, [7, 8], 1, 99, 3, replace);
    assert!(completion.is_none());
    assert!(h.fits.is_empty());
    assert!(h.replaced.is_empty());
}
#[test]
fn a_replaced_gate_piece_takes_its_four_pieces_along() {
    let mut h = Mock { parts: [10, 11, 0, 13, 14], ..Default::default() };
    gate_replaced(&mut h, 1, 2, 32, replace);
    assert_eq!(h.queried, [0, 1, 3, 4]);
    assert_eq!(h.links, [(34, 30), (30, 33), (33, 31), (31, 32)]);
    assert_eq!(h.actions, [(34, ACTION_IDLE), (30, ACTION_IDLE), (33, 15002), (31, 15002)]);
}
#[test]
fn a_missing_gate_piece_is_skipped() {
    let mut h = Mock { parts: [10, 11, 0, 0, 14], ..Default::default() };
    gate_replaced(&mut h, 1, 2, 32, replace);
    assert_eq!(h.replaced, [(10, 1, 6), (11, 1, 6), (14, 1, 6)]);
    assert_eq!(h.links, [(34, 30), (31, 32)]);
    assert_eq!(h.actions, [(34, ACTION_IDLE), (30, ACTION_IDLE), (31, 15002)]);
}
#[test]
fn a_broken_chain_does_not_take_the_gate_or_a_piece_twice() {
    let mut h = Mock { parts: [10, 7, 0, 13, 10], ..Default::default() };
    gate_replaced(&mut h, 1, 7, 32, replace);
    assert_eq!(h.replaced, [(10, 1, 6), (13, 1, 6)]);
    assert_eq!(h.links, [(30, 33)]);
}
#[test]
fn the_middle_wall_of_the_one_fitting_direction_is_highlighted() {
    let mut h = Mock { player_lists: [vec![50], vec![40]].into(), ..Default::default() };
    h.sides[1] = Some(vec![50, 51, 52, 53]);
    highlight_gate_walls(&mut h, 9, 0x30);
    assert_eq!(h.colors, [(50, None), (51, Some(2))]);
    assert_eq!(h.fits[1], ([0, 0], 2, 0x30));
}
#[test]
fn the_gate_wall_is_the_first_tinted_wall_on_the_tile() {
    let mut h = Mock { occupants: vec![0, 9, 8], ..Default::default() };
    assert_eq!(find_gate_wall(&mut h, [1, 2]), Some(3));
    assert_eq!(find_gate_wall(&mut Mock::default(), [1, 2]), None);
}
#[test]
fn the_nearest_target_building_is_found_ring_by_ring() {
    let mut h = Mock { occupants: vec![9, 8], ..Default::default() };
    assert_eq!(nearest_target_building(&mut h, 1, 2), 8);
    assert_eq!(h.rings, [1, 2]);
}
#[test]
fn a_gate_lists_the_tiles_of_its_pieces_not_left_out() {
    let mut h = Mock::default();
    let mut tiles = vec![[7, 7]];
    gate_surrounding(&mut h, 1, 3, &mut tiles, 1, false);
    assert_eq!(h.visits, [2, 3]);
    assert_eq!(tiles, [[0, 1], [3, 2], [1, 2]]);
    tiles.push([5, 2]);
    gate_surrounding(&mut h, 1, 3, &mut tiles, 1, true);
    assert_eq!(tiles, [[0, 1], [5, 2], [3, 2], [1, 2]]);
}
#[test]
fn gates_and_space_buildings_run_base_creation_first() {
    let mut h = Mock::default();
    gate_unit_created(&mut h, 1, 2);
    space_unit_created(&mut h, 1, 2);
    assert_eq!(h.events, ["building", "close", "building", "space"]);
}
#[test]
fn a_space_building_arrives_on_its_waypoint_tile() {
    let mut h = Mock { at: [3, 4], point: [3.5, 4.5, 0.], ..Default::default() };
    assert!(space_arrived(&mut h, 1, 2, 1.0));
    h.at = [0, 0];
    assert!(space_arrived(&mut h, 1, 2, 0.05));
    assert!(!space_arrived(&mut h, 1, 2, 1.0));
}

#[test]
fn highlighting_follows_the_link_but_turning_updates_the_addressed_piece() {
    use crate::units::step::UnitStep;
    let mut w = crate::World::new();
    let (child, _) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let mut source = Box::new(crate::world::Unit::new(false));
    source.unit.mComplexUnit = Some(child);
    let (parent, handle) = w.units_mut().insert(source, false);
    for edit in [WallFacing::Highlight(3), WallFacing::Highlight(2), WallFacing::Turned(4)] {
        edit.apply(UnitStep::new(&mut w, handle, false)).unwrap();
    }
    assert_eq!(w.units().get(parent).unwrap().complex.mGateDirection, 4);
    assert_eq!(w.units().get(child).unwrap().complex.mGateDirection, 3);
    WallFacing::Clear.apply(UnitStep::new(&mut w, handle, false)).unwrap();
    assert!(!w.units().get(child).unwrap().complex.mIsTinted);
    assert_eq!(w.units().get(child).unwrap().complex.mGateDirection, 0);
    w.units_mut().remove(child).unwrap();
    let (next, _) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    assert_eq!(WallFacing::Highlight(3).apply(UnitStep::new(&mut w, handle, false)), None);
    assert!(!w.units().get(next).unwrap().complex.mIsTinted);
}
