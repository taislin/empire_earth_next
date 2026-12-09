//! `field.rs`'s rules, each pinned (the renderer's former `tmobj_golden.rs` replayed the whole of the original
//! class over the field and the renderer's mesh together).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use super::*;
use ee_base::fs::field_io::{BufferIo, END_OF_FILE};

/// A fractal that answers 0.5 everywhere and logs what it is asked.
struct Half(&'static Mutex<Vec<String>>);

impl ColourFractal for Half {
    fn value(&self, x: u32, y: u32) -> f32 {
        self.0.lock().unwrap().push(format!("value {x} {y}"));
        0.5
    }
    fn compute(&mut self, seed: u32) {
        self.0.lock().unwrap().push(format!("compute {seed}"));
    }
}

fn field(w: i32, h: i32) -> (TerrainField, &'static Mutex<Vec<String>>) {
    let log: &'static Mutex<Vec<String>> = Box::leak(Box::new(Mutex::new(Vec::new())));
    let mut f = TerrainField::with_fractal(5000, Box::new(Half(log)));
    f.create_flat_mesh(w, h);
    (f, log)
}

fn valid_points(f: &TerrainField, side: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for y in 0..side {
        for x in 0..side {
            if f.is_valid_point(x, y) {
                out.push((x, y));
            }
        }
    }
    out
}

#[test]
fn a_new_field_is_empty_with_the_default_planes_and_range() {
    let f = TerrainField::default();
    assert_eq!(f.space_tile_count(), 0);
    assert_eq!(f.minimum_z(), f32::MAX);
    assert_eq!(f.maximum_z(), -f32::MAX);
    assert_eq!(f.planes()[2].normal.z, 1.0);
    assert_eq!(f.tile_row_count(), 0);
    assert!(!f.is_valid_point(0, 0));
}

#[test]
fn the_flat_mesh_is_a_diamond_of_up_normals_at_height_zero() {
    let (mut f, _) = field(3, 2);
    assert_eq!(f.tile_row_count(), 5);
    let points = valid_points(&f, 8);
    let expected: u32 = mesh::flat_mesh(3, 2).point_rows.iter().map(|&(s, e)| e - s + 1).sum();
    assert_eq!(points.len() as u32, expected);
    for &(x, y) in &points {
        let pt = f.point(x, y);
        assert_eq!(pt.z, 0.0);
        assert_eq!(pt.normal.unwrap().z, 1.0);
    }
    assert_eq!(f.minimum_z(), 0.0);
    // a point's height widens the range; the edges are the diamond's
    let (x, y) = points[3];
    f.set_z(x, y, -2.5);
    f.set_z(x, y, 4.0);
    assert_eq!(f.minimum_z(), -2.5);
    assert_eq!(f.maximum_z(), 4.0);
    assert_eq!(f.z(x, y), 4.0);
    assert!(f.is_edge_tile(1, 0, MapEdge::Left)); // x + y == height - 1
    assert!(!f.is_edge_tile(1, 1, MapEdge::Any));
}

#[test]
fn tile_edits_follow_the_header() {
    let (mut f, _) = field(4, 4);
    assert!(f.is_valid_tile(4, 3));
    f.reference_tile(4, 3);
    assert_eq!(f.tile(4, 3).reference_count, 2, "a first reference counts two");
    f.reference_tile(4, 3);
    assert_eq!(f.tile(4, 3).reference_count, 3);
    f.dereference_tile(4, 3);
    assert_eq!(f.tile(4, 3).reference_count, 2);
    f.set_tile_reference_count(4, 3, 0x10007u32 as u16);
    assert_eq!(f.tile(4, 3).reference_count, 7, "the count is truncated to 16 bits");
    f.set_texture_set(4, 3, 0x105u32 as u8);
    assert_eq!(f.tile(4, 3).texture_set_id, 5);
    f.set_is_water(4, 3, true);
    assert_eq!(f.tile(4, 3).water_info, 1);
    f.set_is_space(4, 3, true);
    assert_eq!(f.space_tile_count(), 1);
    assert!(f.is_space_tile(4, 3));
    assert!(!f.is_space_tile(400, 3), "off the map");
    // a space map ignores SetIsWater; SetWaterInfo keeps the space bit
    f.set_is_water(4, 3, false);
    assert_eq!(f.tile(4, 3).water_info & 0x80, 0x80);
    f.set_water_info(4, 3, 0x1e);
    assert_eq!(f.tile(4, 3).water_info, 0x9e);
    f.set_is_space(4, 3, false);
    assert_eq!(f.space_tile_count(), 0);
    assert_eq!(f.tile(4, 3).water_info & 0x80, 0);
}

#[test]
fn set_is_space_on_row_zero_recomputes_no_shoreline() {
    let (mut f, _) = field(3, 3);
    let x = f.tile_rows()[0].start;
    // a neighbour's water info that a shoreline pass would rewrite
    f.set_water_info(x, 1, 0x1e);
    f.set_is_space(x, 0, true);
    assert_eq!(f.tile(x, 1).water_info, 0x1e, "the unsigned loop from y - 1 runs no row");
}

#[test]
fn colour_sets_pick_by_the_fractal_and_the_water_by_depth() {
    let (mut f, log) = field(2, 2);
    let colors: [u32; 5] = [10, 11, 12, 13, 14];
    assert_eq!(f.register_color_set(&colors), ColorSetId(0));
    let (x, y) = valid_points(&f, 6)[2];
    f.set_color_set(x, y, ColorSetId(0));
    assert_eq!(*log.lock().unwrap(), vec![format!("value {} {}", x & 63, y & 63)]);
    // 0.5 * (5 - 1) = 2
    assert_eq!(f.point(x, y).color_table_index, 12);
    f.set_color_index(x, y, 200);
    assert_eq!(f.point(x, y).color_table_index, 200);
    // the water colour at the default scale, -1/1.4
    f.set_z(x, y, -1.4);
    f.set_water_color_set(x, y);
    let index = mesh::water_color_index(-0.71428573, -1.4, 5);
    assert_eq!(f.point(x, y).color_table_index as u32, colors[index as usize]);
}

#[test]
fn the_water_colours_recolour_underwater_points() {
    let (mut f, _) = field(3, 3);
    let colors: [u32; 3] = [7, 8, 9];
    f.register_color_set(&colors);
    let (x, y) = valid_points(&f, 8)[4];
    f.set_z(x, y, -0.5);
    let (dx, dy) = valid_points(&f, 8)[5];
    f.set_color_index(dx, dy, 77);
    f.set_water_colors(ColorSetId(0), 2.0);
    let index = mesh::water_color_index(0.5, -0.5, 3);
    assert_eq!(f.point(x, y).color_table_index as u32, colors[index as usize]);
    assert_eq!(f.point(dx, dy).color_table_index, 77, "a dry point keeps its colour");
}

#[test]
fn a_saved_field_loads_back_with_its_heights_tiles_and_normals() {
    let (mut p, _) = field(4, 3);
    let points = valid_points(&p, 10);
    for (k, &(x, y)) in points.iter().enumerate() {
        p.set_z(x, y, k as f32 * 0.25 - 1.0);
        p.set_color_index(x, y, k as u8);
    }
    let (tx, ty) = *points.iter().find(|&&(x, y)| p.is_valid_tile(x, y)).unwrap();
    p.set_water_info(tx, ty, 0x1e);
    let mut out = BufferIo::writer();
    assert_eq!(p.save(&mut out), 0);
    let (mut q, log) = field(1, 1);
    let mut valid = [0u8; 256];
    valid[0] = 1;
    let mut input = BufferIo::reader(out.bytes.clone());
    assert_eq!(q.load(&mut input, &valid), 0);
    assert_eq!(*log.lock().unwrap(), vec![format!("compute {}", p.fractal_seed())]);
    assert_eq!(valid_points(&q, 10), points);
    for &(x, y) in &points {
        assert_eq!(q.z(x, y), p.z(x, y));
        assert_eq!(q.point(x, y).color_table_index, p.point(x, y).color_table_index);
        assert!(q.point(x, y).normal.is_some(), "every normal recomputed");
    }
    assert_eq!(q.tile(tx, ty).water_info, 0x1e);
    assert_eq!(q.minimum_z(), -1.0);
    // a truncated file fails and keeps what it read
    let mut short = BufferIo::reader(out.bytes[..20].to_vec());
    assert_eq!(q.load(&mut short, &valid), END_OF_FILE);
}

#[test]
fn a_loaded_tile_naming_an_unregistered_set_reads_zero() {
    let (mut p, _) = field(3, 3);
    let tiles: Vec<(u32, u32)> = valid_points(&p, 8).into_iter().filter(|&(x, y)| p.is_valid_tile(x, y)).collect();
    p.set_texture_set(tiles[0].0, tiles[0].1, 1);
    p.set_texture_set(tiles[1].0, tiles[1].1, 2);
    let mut out = BufferIo::writer();
    assert_eq!(p.save(&mut out), 0);
    let (mut q, _) = field(1, 1);
    // sets 0 and 2 registered, 1 a NULL slot
    let mut valid = [0u8; 256];
    valid[0] = 1;
    valid[2] = 1;
    let mut input = BufferIo::reader(out.bytes);
    assert_eq!(q.load(&mut input, &valid), 0);
    assert_eq!(q.tile(tiles[0].0, tiles[0].1).texture_set_id, 0, "the NULL slot is not registered");
    assert_eq!(q.tile(tiles[1].0, tiles[1].1).texture_set_id, 2);
}

#[test]
fn a_seeded_field_computes_its_fractal_once() {
    static COMPUTES: AtomicU32 = AtomicU32::new(0);
    struct Count;
    impl ColourFractal for Count {
        fn value(&self, _: u32, _: u32) -> f32 {
            0.0
        }
        fn compute(&mut self, _: u32) {
            COMPUTES.fetch_add(1, Ordering::Relaxed);
        }
    }
    let f = TerrainField::with_fractal(42, Box::new(Count));
    assert_eq!(f.fractal_seed(), 42);
    assert_eq!(COMPUTES.load(Ordering::Relaxed), 0, "with_fractal takes it computed");
}
