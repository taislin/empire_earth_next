//! map_raise.rs' tests over a fake square terrain: the raise's plateau and slopes, the rings it spreads and the
//! rectangle it reports, the tiles' heights and water, and the two tile tests.

use super::*;

/// An n x n tile map (n + 1 points a side), every point and tile valid; the calls the edits make, logged.
struct Grid {
    n: u32,
    z: Vec<f32>,
    water: Vec<bool>,
    heights: Vec<f32>,
    log: Vec<String>,
}

impl Grid {
    fn new(n: u32) -> Grid {
        let points = ((n + 1) * (n + 1)) as usize;
        Grid {
            n,
            z: vec![0.0; points],
            water: vec![false; (n * n) as usize],
            heights: vec![0.0; (n * n) as usize],
            log: vec![],
        }
    }
    fn p(&self, x: u32, y: u32) -> usize {
        (y * (self.n + 1) + x) as usize
    }
}

impl Terrain for Grid {
    fn valid_point(&self, x: u32, y: u32) -> bool {
        x <= self.n && y <= self.n
    }
    fn valid_tile(&self, x: u32, y: u32) -> bool {
        x < self.n && y < self.n
    }
    fn z(&self, x: u32, y: u32) -> f32 {
        self.z[self.p(x, y)]
    }
    fn set_z(&mut self, x: u32, y: u32, z: f32) {
        let i = self.p(x, y);
        self.z[i] = z;
    }
    fn set_water(&mut self, x: u32, y: u32, water: bool) {
        self.water[(y * self.n + x) as usize] = water;
    }
    fn vertex_normal(&mut self, x: u32, y: u32) {
        self.log.push(format!("n {x} {y}"));
    }
    fn shorelines(&mut self, x: u32, y: u32) {
        self.log.push(format!("s {x} {y}"));
    }
    fn has_tile(&self, x: u32, y: u32) -> bool {
        self.valid_tile(x, y)
    }
    fn settle_tile(&mut self, x: u32, y: u32, height: f32) {
        self.heights[(y * self.n + x) as usize] = height;
    }
    fn update_water(&mut self, x: i32, y: i32) {
        self.log.push(format!("w {x} {y}"));
    }
}

fn fields() -> EeUnitsRtsMapFields {
    EeUnitsRtsMapFields { mF1955F4: 1.0, ..Default::default() }
}

#[test]
fn a_raise_makes_a_plateau_with_slopes_and_reports_the_changed_rectangle() {
    let mut g = Grid::new(20);
    let mut f = fields();
    let mut bounds = [8, 10, 10, 8];
    raise(&mut g, &mut f, &mut bounds, 2.0, 0.0, 2.0, 0.5, true);
    // the rectangle's points all copied the first one's height (slope 0)
    for y in 8..=11 {
        for x in 8..=11 {
            assert_eq!(g.z(x, y), 2.0, "({x}, {y})");
        }
    }
    // the rings fall by the slope per point of distance: one ring out at most 2 - 0.5 x 1
    assert!(g.z(7, 9) < 2.0 && g.z(7, 9) > 0.0);
    assert!(g.z(12, 9) < 2.0 && g.z(12, 9) > 0.0);
    assert!(g.z(5, 9) <= g.z(7, 9));
    // the reported rectangle grew by the rings
    let [l, r, t, b] = bounds;
    assert!(l < 8 && r > 10 && t > 10 && b < 8, "{bounds:?}");
    // the tiles under the plateau took their lowest corner; the normals and shorelines around were recomputed
    assert_eq!(g.heights[(9 * 20 + 9) as usize], 2.0);
    assert!(g.log.iter().any(|s| s == "n 8 8") && g.log.iter().any(|s| s == "s 9 9"));
    assert!(!g.log.iter().any(|s| s.starts_with('w')), "nothing crossed the sea level");
}

#[test]
fn a_lowered_vertex_below_the_sea_marks_its_tiles_as_water_and_updates_the_water() {
    let mut g = Grid::new(6);
    assert_eq!(smooth_vertex(&mut g, (3, 3), (3, 4), 0.0), 1);
    let mut f = fields();
    let mut bounds = [2, 2, 2, 2];
    raise(&mut g, &mut f, &mut bounds, -1.0, 0.0, 1.0, 1.0, true);
    assert_eq!(g.z(2, 2), -1.0);
    assert!(g.water[(2 * 6 + 2) as usize]);
    assert!(g.log.iter().any(|s| s == "w 2 3"), "{:?}", g.log);
}

#[test]
fn a_smoothed_height_near_zero_is_zero() {
    let mut g = Grid::new(4);
    let i = g.p(1, 1);
    g.z[i] = 1.0;
    // below the neighbour by more than the slope: raised to 1 - 0.995 = 0.005, within the epsilon of 0: 0
    assert_eq!(smooth_vertex(&mut g, (0, 1), (1, 1), 0.995), -1);
    assert_eq!(g.z(0, 1), 0.0);
    let i = g.p(2, 1);
    g.z[i] = 3.0;
    assert_eq!(smooth_vertex(&mut g, (2, 1), (1, 1), 1.995), 1);
    assert_eq!(g.z(2, 1), 2.995);
    let i = g.p(3, 1);
    g.z[i] = 1.0;
    let j = g.p(3, 2);
    g.z[j] = 0.005;
    assert_eq!(smooth_vertex(&mut g, (3, 1), (3, 2), 1.0), 0, "within the slope");
    assert_eq!(smooth_vertex(&mut g, (3, 1), (3, 2), 0.99), 1);
    // a raise from -2 to 0.5 - 0.495 is near zero: 0, and the vertex left the sea
    let k = g.p(0, 3);
    g.z[k] = -2.0;
    let m = g.p(1, 3);
    g.z[m] = 0.5;
    assert_eq!(smooth_vertex(&mut g, (0, 3), (1, 3), 0.495), -1);
    assert_eq!(g.z(0, 3), 0.0);
    assert!(g.log.iter().any(|l| l == "w 0 3"));
}

#[test]
fn off_the_map_nothing_changes() {
    let mut g = Grid::new(4);
    assert_eq!(smooth_vertex(&mut g, (9, 9), (1, 1), 0.0), 0);
    assert_eq!(smooth_vertex(&mut g, (1, 1), ((-1i64) as u32, 1), 0.0), 0);
    assert_eq!(raised_corners(&g, 9, 0), 0);
    assert!(!tile_flat(&g, 1.0, 0, 9));
}

#[test]
fn the_tile_tests_read_the_corners() {
    let mut g = Grid::new(4);
    let i = g.p(2, 1);
    g.z[i] = 0.4;
    let j = g.p(2, 2);
    g.z[j] = 0.39;
    assert_eq!(raised_corners(&g, 1, 1), 1);
    assert!(tile_flat(&g, 1.0, 1, 1));
    assert!(!tile_flat(&g, 0.5, 1, 1), "0.4 above 0.7 x 0.5");
    assert_eq!(raised_corners(&g, 2, 1), 1, "the 0.4 corner over the 0 one; 0.39 is below the 0.4");
}

#[test]
fn the_spreads_keep_the_corner_rings() {
    let mut g = Grid::new(30);
    for y in 10..=16 {
        for x in 10..=16 {
            let i = g.p(x, y);
            g.z[i] = 3.0;
        }
    }
    let mut f = fields();
    let bottom = spread_down(&mut g, &mut f, (10, 15), 10, 3.0, 0.5);
    assert!(bottom < 10);
    assert!(f.mL195600 > 0 && f.mL195604 > 0, "the corners moved");
    let left = spread_left(&mut g, &f, (10, 15), 10, 3.0, 0.5);
    assert!(left <= 10 - f.mL195600);
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> EeGeAreaRect {
    EeGeAreaRect { bottom, left, right, top }
}

#[test]
fn the_outlines_skip_the_edges_another_area_of_the_continent_covers() {
    let mut runs = vec![];
    // two touching areas of continent 1 side by side, one of continent 2 over them
    let areas = [rect(0, 0, 2, 1), rect(2, 0, 4, 1), rect(0, 0, 4, 1)];
    area_outlines(&areas, &[1, 1, 2], false, &mut |_, _| 0, &mut |r| runs.push(r));
    // area 0's right edge (x 2) lies in area 1, whose left differs: covered; area 1's left edge likewise; area 2 is
    // alone on its continent: its 4 + 4 + 1 + 1 edges
    assert!(!runs.contains(&[2, 0, 2, 1]));
    assert_eq!(runs.iter().filter(|r| r[0] == 0 && r[2] == 0).count(), 2, "the two left edges at x 0");
    assert_eq!(runs.len(), (2 + 2 + 1) * 2 + 4 + 4 + 1 + 1);
}

#[test]
fn on_a_space_map_an_edge_splits_into_the_runs_on_its_continent() {
    let mut runs = vec![];
    // a unit edge has two tiles: the second off the continent
    outline_edge((3, 5), (4, 5), 7, true, &mut |x, _| if x == 3 { 7 } else { 0 }, &mut |r| runs.push(r));
    assert_eq!(runs, vec![[3, 5, 4, 5]]);
    runs.clear();
    outline_edge((3, 5), (3, 6), 7, true, &mut |_, _| 7, &mut |r| runs.push(r));
    assert_eq!(runs, vec![[3, 5, 3, 6]]);
    runs.clear();
    outline_edge((3, 5), (3, 6), 7, true, &mut |_, _| 1, &mut |r| runs.push(r));
    assert!(runs.is_empty());
}

// ---- the line picks

struct Picks {
    /// the tiles on the map: x and y in 0..4
    terrain: Option<f32>,
}

impl LinePicks for Picks {
    fn tile(&self, x: i32, y: i32) -> usize {
        if (0..4).contains(&x) && (0..4).contains(&y) {
            0x1000 + (y * 4 + x) as usize
        } else {
            0
        }
    }
    fn terrain_hit(&self, _: &Ge3DLine) -> Option<f32> {
        self.terrain
    }
}

fn line(start: [f32; 3], direction: [f32; 3]) -> Ge3DLine {
    Ge3DLine {
        start: Ge3DPoint { x: start[0], y: start[1], z: start[2] },
        direction: ee_base::math::types::GeVector { x: direction[0], y: direction[1], z: direction[2] },
    }
}

#[test]
fn a_line_picks_the_water_before_a_farther_terrain_hit() {
    // from (0.5, 0.5, 2) down to (2.5, 2.5, -2): the water at t 0.5, (1.5, 1.5)
    let down = line([0.5, 0.5, 2.0], [2.0, 2.0, -4.0]);
    let far = Picks { terrain: Some(0.75) };
    assert_eq!(tile_on_line(&far, &down, true), (0x1000 + 5, Some((1, 1))));
    let (tile, at) = location_on_line(&far, &down, true);
    assert_eq!((tile, at), (0x1000 + 5, Some(Ge3DPoint { x: 1.5, y: 1.5, z: 0.0 })));
    // a nearer terrain hit wins: (1.0, 1.0) at 0.25
    let near = Picks { terrain: Some(0.25) };
    assert_eq!(tile_on_line(&near, &down, true), (0x1000 + 5, Some((1, 1))));
    assert_eq!(location_on_line(&near, &down, true).1, Some(Ge3DPoint { x: 1.0, y: 1.0, z: 1.0 }));
    // without the water the terrain's hit
    assert_eq!(tile_on_line(&far, &down, false), (0x1000 + 10, Some((2, 2))));
    // no terrain hit: the water's
    let none = Picks { terrain: None };
    assert_eq!(tile_on_line(&none, &down, true), (0x1000 + 5, Some((1, 1))));
    assert_eq!(tile_on_line(&none, &down, false), (0, None));
}

#[test]
fn a_pick_off_the_map_writes_the_terrain_hit_but_finds_no_tile() {
    // the water off the map (x -1.5): not found; the terrain hit off the map too
    let off = line([-3.5, 0.5, 2.0], [4.0, 0.0, -4.0]);
    let picks = Picks { terrain: Some(0.1) };
    assert_eq!(tile_on_line(&picks, &off, true), (0, Some((-4, 0))));
    let (tile, at) = location_on_line(&picks, &off, true);
    assert_eq!(tile, 0);
    assert!(at.is_some());
    // a line parallel to the water never meets it
    let flat = line([0.5, 0.5, 1.0], [1.0, 0.0, 0.0]);
    assert_eq!(tile_on_line(&Picks { terrain: None }, &flat, true), (0, None));
}

#[test]
fn an_area_is_on_the_map_when_its_diagonal_reaches_a_tile_on_every_side() {
    let g = Grid::new(10);
    // radius 2: the diagonal sqrt(8) = 2.83 + 0.5 floors to 3
    assert!(area_on_map(&g, (3, 3), 2));
    assert!(!area_on_map(&g, (2, 5), 2));
    assert!(!area_on_map(&g, (5, 7), 2));
    assert!(area_on_map(&g, (6, 6), 2));
    // radius 0: the tile itself
    assert!(area_on_map(&g, (0, 0), 0));
    assert!(!area_on_map(&g, (10, 0), 0));
}
