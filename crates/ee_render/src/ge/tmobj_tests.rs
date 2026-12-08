//! `tmobj.rs` through a mock host: the calls the mesh makes on other objects, in order, and its state through the
//! forwarders the C++ calls. The golden (scratch `build/ge11/golden`, PORT_LEARNINGS "R4.3, eleventh part") compares
//! the whole class with the original's unit; these pin each method's own rules.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;

use super::*;
use ee_base::math::types::{GeRectangle, GeTransformation, GeVector};
use ee_sim::terrain::TerrainField;

/// Held by the tests that move the shared water clock (`WATER_LAST_TIME`).
pub(super) static WATER_CLOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static CLOCK: RefCell<u32> = const { RefCell::new(5000) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn take_log() -> Vec<String> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// Texture sets in the mock are `0x1000 + 0x100 * w + 0x10 * h + coverage`; textures are small integers.
unsafe fn host(_owner: *mut c_void, op: EeGeTmOp, obj: *mut c_void, a: isize, b: isize) -> isize {
    let o = obj as usize;
    match op {
        EeGeTmOp::Time => CLOCK.with(|c| *c.borrow()) as isize,
        EeGeTmOp::SetDelete => {
            log(format!("set delete {o:x}"));
            0
        }
        EeGeTmOp::SetWidth => ((o >> 8) & 0xf) as isize,
        EeGeTmOp::SetHeight => ((o >> 4) & 0xf) as isize,
        EeGeTmOp::SetCoverage => (o & 0xf) as isize,
        EeGeTmOp::SetTexture => 100 + a * 10 + b,
        EeGeTmOp::SetTextureAt => 200 + a * 10 + b,
        EeGeTmOp::TexReference => {
            log(format!("ref {o}"));
            0
        }
        EeGeTmOp::TexDereference => {
            log(format!("deref {o}"));
            0
        }
    }
}

fn obj<'a>(p: *mut EeGeTerrainMesh) -> &'a mut EeGeTerrainMesh {
    // SAFETY: the tests' meshes are live while they read them
    unsafe { &mut *p }
}

/// A drawing mesh and a flat terrain of w x h tiles.
fn mesh(w: i32, h: i32) -> (*mut EeGeTerrainMesh, TerrainField) {
    // SAFETY: the mock serves every operation
    let p = unsafe { ee_ge_tm_new(host, std::ptr::null_mut()) };
    let mut terrain = TerrainField::default();
    terrain.create_flat_mesh(w, h);
    take_log();
    (p, terrain)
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
fn creation_is_quiet_and_destruction_releases_in_order() {
    // SAFETY: the mock serves every operation
    unsafe {
        let p = ee_ge_tm_new(host, std::ptr::null_mut());
        assert!(take_log().is_empty(), "the clock and the fractal are the terrain's");
        assert_eq!(obj(p).water_animation_period, 80);
        assert_eq!(obj(p).water_color(), [1.0; 3]);
        assert_eq!(ee_ge_tm_register_texture_set(&mut *p, 0x1221 as *mut c_void), 0);
        assert_eq!(ee_ge_tm_register_texture_set(&mut *p, std::ptr::null_mut()), 1);
        assert_eq!(ee_ge_tm_texture_set(p, 0) as usize, 0x1221);
        assert!(ee_ge_tm_texture_set(p, 9).is_null());
        assert_eq!(obj(p).valid_texture_sets()[..3], [1, 0, 0]);
        crate::ge::tmobj::EeGeTerrainMesh::destroy(p);
        assert_eq!(take_log(), vec!["set delete 1221", "set delete 0"]);
    }
}

#[test]
fn the_colour_table_colours_the_terrain_points() {
    let (p, mut terrain) = mesh(2, 2);
    let (x, y) = valid_points(&terrain, 6)[2];
    // the colour table: up to 256 entries, the rest white
    obj(p).set_color_table(&[[0.25f32, 0.5, 0.75]; 3]);
    terrain.set_color_index(x, y, 2);
    assert_eq!(obj(p).vertex_color(&terrain, x, y), [0.25, 0.5, 0.75]);
    terrain.set_color_index(x, y, 3);
    assert_eq!(obj(p).vertex_color(&terrain, x, y), [1.0; 3]);
    // SAFETY: `p` is live
    unsafe { crate::ge::tmobj::EeGeTerrainMesh::destroy(p) };
}

#[test]
fn the_water_state_reads_the_set_and_recolours_underwater_points() {
    let (p, mut terrain) = mesh(3, 3);
    // SAFETY: `p` is live
    unsafe {
        let colors: [u32; 3] = [7, 8, 9];
        terrain.register_color_set(&colors);
        ee_ge_tm_register_texture_set(&mut *p, 0x1231 as *mut c_void);
        let (x, y) = valid_points(&terrain, 8)[4];
        terrain.set_z(x, y, -0.5);
        crate::ge::tmobj::EeGeTerrainMesh::set_global_water_state(p, &mut terrain, 0, 0, 40, 2.0);
        assert_eq!(obj(p).water_animation, vec![100, 101, 102, 110, 111, 112]);
        let index = terrain_mesh::water_color_index(0.5, -0.5, 3);
        assert_eq!(terrain.point(x, y).color_table_index as u32, colors[index as usize]);
        let grid = terrain_water::water_texture_indices(6);
        assert_eq!(obj(p).a.water_texture_indices[5][7], grid[5][7]);
        crate::ge::tmobj::EeGeTerrainMesh::destroy(p);
    }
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
    let (p, mut terrain) = mesh(6, 6);
    let v = viewport();
    // SAFETY: `p` is live
    unsafe {
        ee_ge_tm_register_texture_set(&mut *p, 0x1221 as *mut c_void);
        for &(x, y) in valid_points(&terrain, 14).iter().step_by(3) {
            if terrain.is_valid_tile(x, y) {
                terrain.reference_tile(x, y);
            }
        }
        crate::ge::tmobj::EeGeTerrainMesh::update_visible_terrain(p, &terrain, &v, false);
        let refs: Vec<String> = take_log().into_iter().filter(|l| l.starts_with("ref")).collect();
        let materials = ee_ge_tm_get(p, EeGeTmVal::TerrainMaterialCount);
        assert!(materials > 0 && ee_ge_tm_get(p, EeGeTmVal::NumVisibleTiles) > 0);
        assert_eq!(refs.len() as u32, obj(p).terrain_materials.iter().filter(|&&t| t != 0).count() as u32);
        // the map: one entry per texture, in address order, at its first index
        let entries = obj(p).material_map_in_order();
        assert!(!entries.is_empty() && entries.windows(2).all(|w| w[0].0 < w[1].0));
        // the fog of war writes the visible vertices' visibility
        obj(p).update_fog_of_war(&terrain, true);
        assert!(obj(p).a.terrain_visibility.iter().flatten().any(|&v| v == 1.0));
        // the next frame releases each texture of the map once (not the untextured material's NULL)
        let n = entries.iter().filter(|&&(t, _)| t != 0).count();
        crate::ge::tmobj::EeGeTerrainMesh::update_visible_terrain(p, &terrain, &v, false);
        let derefs = take_log().into_iter().filter(|l| l.starts_with("deref")).count();
        assert_eq!(derefs, n);
        crate::ge::tmobj::EeGeTerrainMesh::destroy(p);
        let last = take_log();
        assert_eq!(last.iter().filter(|l| l.starts_with("deref")).count(), n);
    }
}

#[test]
fn the_water_animation_steps_by_whole_periods() {
    let _lock = WATER_CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (p, mut terrain) = mesh(2, 2);
    // SAFETY: `p` is live
    unsafe {
        ee_ge_tm_register_texture_set(&mut *p, 0x1211 as *mut c_void);
        terrain.register_color_set(&[1]);
        crate::ge::tmobj::EeGeTerrainMesh::set_global_water_state(p, &mut terrain, 0, 0, 100, 1.0);
        obj(p).water_materials = vec![0, 0];
        WATER_LAST_TIME.store(1000, Ordering::Relaxed);
        CLOCK.with(|c| *c.borrow_mut() = 1099);
        crate::ge::tmobj::EeGeTerrainMesh::update_water_animation(p);
        assert_eq!(obj(p).water_animation_frame, 0, "not a whole period yet");
        CLOCK.with(|c| *c.borrow_mut() = 1350);
        crate::ge::tmobj::EeGeTerrainMesh::update_water_animation(p);
        assert_eq!(obj(p).water_animation_frame, 1, "three periods over two frames");
        assert_eq!(WATER_LAST_TIME.load(Ordering::Relaxed), 1300);
        // each material shows frame (frame + i) % 2 of the set's second column
        assert_eq!(obj(p).water_materials[0], 111);
        assert_eq!(obj(p).water_animation[1], 101);
        CLOCK.with(|c| *c.borrow_mut() = 5000);
        crate::ge::tmobj::EeGeTerrainMesh::destroy(p);
    }
}

#[test]
fn a_restarted_water_animation_runs_from_time_and_frame_zero() {
    let _lock = WATER_CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (p, mut terrain) = mesh(2, 2);
    // SAFETY: `p` is live
    unsafe {
        ee_ge_tm_register_texture_set(&mut *p, 0x1211 as *mut c_void);
        terrain.register_color_set(&[1]);
        crate::ge::tmobj::EeGeTerrainMesh::set_global_water_state(p, &mut terrain, 0, 0, 100, 1.0);
        obj(p).water_materials = vec![0, 0];
        // a history: the shared clock at 1050 and this mesh's frame at 1
        WATER_LAST_TIME.store(1050, Ordering::Relaxed);
        obj(p).water_animation_frame = 1;
        crate::ge::tmobj::EeGeTerrainMesh::restart_water_animation();
        CLOCK.with(|c| *c.borrow_mut() = 1350);
        crate::ge::tmobj::EeGeTerrainMesh::update_water_animation(p);
        // 13 periods from 0 over two frames, whatever came before
        assert_eq!(obj(p).water_animation_frame, 1);
        assert_eq!(WATER_LAST_TIME.load(Ordering::Relaxed), 1300);
        CLOCK.with(|c| *c.borrow_mut() = 5000);
        crate::ge::tmobj::EeGeTerrainMesh::destroy(p);
    }
}

#[test]
fn the_out_forms_write_what_the_plain_ones_return() {
    // SAFETY: a live mesh and valid outs
    unsafe {
        let p = ee_ge_tm_new(host, std::ptr::null_mut());
        let mut id: u32 = 99;
        assert_eq!(ee_ge_tm_register_texture_set_out(p, 0x1221 as *mut c_void, &mut id), 0);
        assert_eq!(id, 0);
        let (mut x, mut y): (u32, u32) = (7, 7);
        ee_ge_tm_get_pair(p, EeGeTmVal::BottomLeftX, EeGeTmVal::BottomLeftY, &mut x, &mut y);
        assert_eq!((x, y), (ee_ge_tm_get(p, EeGeTmVal::BottomLeftX), ee_ge_tm_get(p, EeGeTmVal::BottomLeftY)));
        let mesh = &mut *p;
        mesh.visible_rows.push([3, -4, 5]);
        let (mut r0, mut r1, mut r2): (i32, i32, i32) = (0, 0, 0);
        ee_ge_tm_visible_row_parts(p, 0, &mut r0, &mut r1, &mut r2);
        assert_eq!((r0, r1, r2), (3, -4, 5));
        crate::ge::tmobj::EeGeTerrainMesh::destroy(p);
    }
}
