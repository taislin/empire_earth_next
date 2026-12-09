//! `terrain_state.rs`'s rules, each pinned (they were `ge/tmobj_tests.rs`'s, over the GE object and a mock host):
//! the references it counts, in order, the water state and animation, the frame's materials and the colours. The
//! visible plan itself is `terrain_visible.rs`'s, pinned by `ge/golden_visible.rs`.

use std::cell::RefCell;
use std::sync::Mutex;

use super::*;
use ee_base::math::types::{GeRectangle, GeTransformation, GeVector};
use ee_sim::terrain::TerrainField;

/// Held by the tests that move the shared water clock (`WATER_LAST_TIME`).
static WATER_CLOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn take_log() -> Vec<String> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// The references, logged ("ref 100", "deref 100"); the textures are small integers.
const REFS: TextureRefs =
    TextureRefs { reference: |t| log(format!("ref {t}")), dereference: |t| log(format!("deref {t}")) };

/// A w x h set (coverage 1) holding texture `100 + 10 x + y` at column x, row y (its references not logged).
fn texture_set(w: u32, h: u32) -> TerrainTextureSet {
    let mut set = TerrainTextureSet::new(w, h, 1, REFS);
    for x in 0..w {
        for y in 0..h {
            // SAFETY: the tests' textures are integers their references only log
            unsafe { set.set(x, y, (100 + 10 * x + y) as usize) };
        }
    }
    take_log();
    set
}

/// A render state and a flat terrain of w x h tiles.
fn render(w: i32, h: i32) -> (TerrainRender, TerrainField) {
    let mut terrain = TerrainField::default();
    terrain.create_flat_mesh(w, h);
    take_log();
    (TerrainRender::new(REFS), terrain)
}

fn valid_points(t: &TerrainField, side: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for y in 0..side {
        for x in 0..side {
            if t.is_valid_point(x, y) {
                out.push((x, y));
            }
        }
    }
    out
}

#[test]
fn a_texture_set_references_and_releases_its_textures() {
    let mut set = TerrainTextureSet::new(2, 3, 4, REFS);
    assert_eq!((set.size(), set.texture_at(1, 2)), ((2, 3), 0));
    // SAFETY: integer textures, their references only logged
    unsafe {
        set.set(1, 2, 7);
        set.set(1, 2, 8);
        set.set(0, 0, 7);
    }
    assert_eq!(set.texture_at(1, 2), 8);
    // GetTexture is the tile's slot: (x / coverage) % width, (y / coverage) % height
    assert_eq!(set.texture(9, 8), set.texture_at(0, 2));
    assert_eq!(take_log(), ["ref 7", "deref 7", "ref 8", "ref 7"]);
    drop(set);
    assert_eq!(take_log(), ["deref 7", "deref 8"], "column by column");
}

#[test]
fn creation_is_quiet_and_destruction_releases_in_order() {
    let mut r = TerrainRender::new(REFS);
    assert!(take_log().is_empty(), "the clock and the fractal are the terrain's");
    assert_eq!(r.water_animation_period, 80);
    assert_eq!(r.water_color(), [1.0; 3]);
    assert_eq!(r.register_texture_set(Some(texture_set(1, 1))), TextureSetId(0));
    assert_eq!(r.register_texture_set(None), TextureSetId(1));
    assert_eq!(r.texture_set(TextureSetId(0)).map(|s| s.texture_at(0, 0)), Some(100));
    assert!(r.texture_set(TextureSetId(1)).is_none() && r.texture_set(TextureSetId(9)).is_none());
    assert_eq!(r.valid_texture_sets()[..3], [1, 0, 0]);
    assert_eq!((r.visible_bottom_left(), r.visible_tile_size(), r.visible_rows().len()), ((0, 0), (0, 0), 0));
    drop(r);
    assert_eq!(take_log(), ["deref 100"], "the sets deleted with their textures");
}

#[test]
fn the_colour_table_colours_the_terrain_points() {
    let (mut r, mut terrain) = render(2, 2);
    let (x, y) = valid_points(&terrain, 6)[2];
    // the colour table: up to 256 entries, the rest white
    r.set_color_table(&[[0.25f32, 0.5, 0.75]; 3]);
    terrain.set_color_index(x, y, 2);
    assert_eq!(r.vertex_color(&terrain, x, y), [0.25, 0.5, 0.75]);
    terrain.set_color_index(x, y, 3);
    assert_eq!(r.vertex_color(&terrain, x, y), [1.0; 3]);
}

#[test]
fn the_water_state_reads_the_set_and_recolours_underwater_points() {
    let (mut r, mut terrain) = render(3, 3);
    let colors: [u32; 3] = [7, 8, 9];
    terrain.register_color_set(&colors);
    let id = r.register_texture_set(Some(texture_set(2, 3)));
    let (x, y) = valid_points(&terrain, 8)[4];
    terrain.set_z(x, y, -0.5);
    r.set_global_water_state(&mut terrain, id, 0, 40, 2.0);
    assert_eq!(r.global_water_set(), id);
    assert_eq!(r.water_animation, vec![100, 101, 102, 110, 111, 112]);
    let index = terrain_mesh::water_color_index(0.5, -0.5, 3);
    assert_eq!(terrain.point(x, y).color_table_index as u32, colors[index as usize]);
    let grid = terrain_water::water_texture_indices(6);
    assert_eq!(r.water_texture_indices[5 * WATER_GRID + 7], grid[5][7]);
}

fn viewport() -> GeViewport {
    let mut t = GeTransformation::IDENTITY;
    t.set_orientation(ee_base::math::transform::RotationOrder::Ypr, 0.6, -0.9, 0.0);
    let dir = t.apply_vector(GeVector { x: 0.0, y: 1.0, z: 0.0 });
    t.m[0][3] = 4.0 - dir.x * 12.0;
    t.m[1][3] = 4.0 - dir.y * 12.0;
    t.m[2][3] = -dir.z * 12.0;
    let view = GeRectangle { bottom: 768.0, left: 0.0, right: 1024.0, top: 0.0 };
    let ortho = GeRectangle { bottom: 100.0, left: -100.0, right: 100.0, top: -100.0 };
    GeViewport::new(view, ortho, t, 0.5, 60.0, 0.9)
}

#[test]
fn a_frame_references_its_textures_and_the_next_releases_them() {
    let (mut r, mut terrain) = render(6, 6);
    let v = viewport();
    r.register_texture_set(Some(texture_set(2, 2)));
    for &(x, y) in valid_points(&terrain, 14).iter().step_by(3) {
        if terrain.is_valid_tile(x, y) {
            terrain.reference_tile(x, y);
        }
    }
    r.update_visible_terrain(&terrain, &v, false);
    let refs: Vec<String> = take_log().into_iter().filter(|l| l.starts_with("ref")).collect();
    assert!(!r.terrain_materials.is_empty() && r.plan().num_visible_tiles > 0);
    assert_eq!(refs.len(), r.terrain_materials.iter().filter(|&&t| t != 0).count());
    assert_eq!(r.visible_rows().len(), r.plan().rows.len() / 3);
    assert!(!r.visible_rows().is_empty());
    assert_eq!(r.visible_bottom_left(), (r.plan().bottom_left_x, r.plan().bottom_left_y));
    // the map: one entry per texture, in address order, at its first index
    let entries = r.material_map_in_order();
    assert!(!entries.is_empty() && entries.windows(2).all(|w| w[0].0 < w[1].0));
    // the fog of war writes the visible points' visibility
    r.update_fog_of_war(&terrain, true);
    assert!(r.terrain_visibility.contains(&1.0));
    let [y, first, _] = r.visible_rows()[0];
    let (x0, y0) = r.visible_bottom_left();
    assert_eq!(r.point_visibility(first as u32 - x0, y as u32 - y0), Some(1.0));
    // the next frame releases each texture of the map once (not the untextured material's NULL)
    let n = entries.iter().filter(|&&(t, _)| t != 0).count();
    r.update_visible_terrain(&terrain, &v, false);
    let derefs = take_log().into_iter().filter(|l| l.starts_with("deref")).count();
    assert_eq!(derefs, n);
    drop(r);
    // the set's four textures, then the materials' each once
    let last = take_log();
    assert_eq!(last.iter().filter(|l| l.starts_with("deref")).count(), 4 + n);
}

#[test]
fn the_water_animation_steps_by_whole_periods() {
    let _lock = WATER_CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut r, mut terrain) = render(2, 2);
    let id = r.register_texture_set(Some(texture_set(2, 1)));
    terrain.register_color_set(&[1]);
    r.set_global_water_state(&mut terrain, id, 0, 100, 1.0);
    r.water_materials = vec![0, 0];
    WATER_LAST_TIME.store(1000, Ordering::Relaxed);
    r.update_water_animation(1099);
    assert_eq!(r.water_animation_frame, 0, "not a whole period yet");
    r.update_water_animation(1350);
    assert_eq!(r.water_animation_frame, 1, "three periods over two frames");
    assert_eq!(WATER_LAST_TIME.load(Ordering::Relaxed), 1300);
    // each material shows frame (frame + i) % 2 of the set's row 1 (its slot: row 1 % height 1)
    assert_eq!(r.water_textures(), [110, 100]);
    assert_eq!(r.water_animation, [110, 100]);
}

#[test]
fn a_restarted_water_animation_runs_from_time_and_frame_zero() {
    let _lock = WATER_CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut r, mut terrain) = render(2, 2);
    let id = r.register_texture_set(Some(texture_set(2, 1)));
    terrain.register_color_set(&[1]);
    r.set_global_water_state(&mut terrain, id, 0, 100, 1.0);
    r.water_materials = vec![0, 0];
    // a history: the shared clock at 1050 and this map's frame at 1
    WATER_LAST_TIME.store(1050, Ordering::Relaxed);
    r.water_animation_frame = 1;
    TerrainRender::restart_water_animation();
    r.update_water_animation(1350);
    // 13 periods from 0 over two frames, whatever came before
    assert_eq!(r.water_animation_frame, 1);
    assert_eq!(WATER_LAST_TIME.load(Ordering::Relaxed), 1300);
}

#[test]
fn space_cliff_textures_are_kept_until_replaced() {
    let mut r = TerrainRender::new(REFS);
    // SAFETY: integer textures, their references only logged
    unsafe { r.set_space_cliff_textures(&[5, 6]) };
    assert_eq!(r.space_cliff_texture_count(), 2);
    assert!(take_log().is_empty(), "a frame references the ones it draws");
}
