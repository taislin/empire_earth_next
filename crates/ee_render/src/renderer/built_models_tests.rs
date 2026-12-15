use ee_base::math::types::{Ge3DPoint, GeVector};

use super::*;
use crate::gfx::effects::{EeGfxColor, EeGfxTexCoord};
use crate::renderer::model_store::ModelStore;

fn point(x: f32, y: f32, z: f32) -> EeGfxMeshVertex {
    EeGfxMeshVertex { set: EE_GFX_MESH_POINT, point: Ge3DPoint { x, y, z }, ..EeGfxMeshVertex::default() }
}

fn counts(polygons: u32, vertices: u32, sub_models: u32) -> ModelCounts {
    ModelCounts { polygons, vertices, sub_models }
}

fn triangle(a: u32, b: u32, c: u32) -> EeGfxMeshTriangle {
    EeGfxMeshTriangle { set: 1, v: [a, b, c] }
}

/// A quad of two triangles in the ground plane.
fn quad(b: &mut BuiltModels, colored: bool) -> BuiltModelId {
    let id = b.create(counts(2, 4, 0), "quad", colored);
    let v = [point(-0.5, 0.5, 0.0), point(0.5, 0.5, 0.0), point(-0.5, -0.5, 0.0), point(0.5, -0.5, 0.25)];
    b.store_mesh(id, &v, &[triangle(0, 3, 1), triangle(0, 2, 3)]);
    b.material_ranges(id, 2, 4);
    id
}

#[test]
fn a_mesh_is_stored_as_the_ge_arrays_store_it() {
    let mut b = BuiltModels::default();
    let id = quad(&mut b, true);
    let colors = [EeGfxMeshVertex {
        set: EE_GFX_MESH_COLOR | EE_GFX_MESH_OPACITY | EE_GFX_MESH_COORD | EE_GFX_MESH_NORMAL,
        color: EeGfxColor { red: 1.0, green: 0.5, blue: 0.0 },
        opacity: 0.25,
        coord: EeGfxTexCoord { u: 0.75, v: 0.5 },
        normal: GeVector::new(0.0, 0.0, 1.0),
        ..EeGfxMeshVertex::default()
    }];
    // a value past the vertices is dropped
    let past = [EeGfxMeshVertex::default(); 6];
    b.store_mesh(id, &past, &[]);
    b.store_mesh(id, &colors, &[]);
    let data = b.models.get(id).unwrap().mesh_data();
    // GXRGBA of UMFloatToLong values: 255, 128 (127.5 to even), 0; alpha 64 (63.75)
    assert_eq!(data.vertices[0].color, 0x40ff_8000);
    assert_eq!(data.vertices[0].uv, [0.75, 0.5]);
    assert_eq!(data.vertices[0].normal, [0.0, 0.0, 1.0]);
    assert_eq!(data.vertices[3].position, [0.5, -0.5, 0.25]);
    assert_eq!(data.indices, vec![0, 3, 1, 0, 2, 3]);
    assert_eq!(data.lods, vec![0..6]);
    // without colours the vertices read white and opaque
    let plain = quad(&mut b, false);
    b.store_mesh(plain, &colors, &[]);
    assert_eq!(b.models.get(plain).unwrap().mesh_data().vertices[0].color, 0xffff_ffff);
}

#[test]
fn the_bounding_volumes_are_the_ge_models() {
    let mut b = BuiltModels::default();
    let id = quad(&mut b, true);
    assert_eq!(b.bounding_radius(id), 0.0);
    b.compute_bounds(id);
    let points = b.view(id).unwrap().points;
    let frame = model_geom::frame_box(&points);
    let center = model_geom::center(&[frame]);
    assert_eq!(b.models.get(id).unwrap().center, center);
    assert_eq!(b.bounding_radius(id).to_bits(), model_geom::radius(center, &points).to_bits());
    b.compute_normals(id);
    let indices = [0, 3, 1, 0, 2, 3];
    let normals = model_geom::vertex_normals(&points, &indices);
    assert_eq!(b.view(id).unwrap().normals, normals);
}

#[test]
fn a_root_goes_at_its_last_dereference_with_its_sub_models() {
    let mut b = BuiltModels::default();
    let ground = b.create(counts(2, 4, 1), "farm ground model", false);
    let dummy = b.create_sub(1, 3, ground).unwrap();
    assert_eq!(b.sub_model(ground, 0), Some(dummy));
    assert_eq!(b.view(dummy).unwrap().name, "farm ground model");
    // a sub-model's references are its parent's
    b.reference(dummy);
    assert!(b.dereference(dummy).is_empty() && b.contains(dummy));
    // the crops replace the placeholder
    let crops = b.create_sub(4, 8, ground).unwrap();
    assert!(!b.contains(dummy));
    assert_eq!(b.sub_model(ground, 0), Some(crops));
    b.reference(ground);
    b.reference(ground);
    b.dereference(ground);
    assert!(b.contains(ground));
    b.dereference(ground);
    assert!(!b.contains(ground) && !b.contains(crops));
    // a model never referenced goes at its first dereference
    let drop = quad(&mut b, true);
    b.dereference(drop);
    assert!(b.is_empty());
    // no sub-model without a slot for it
    let plane = quad(&mut b, true);
    assert_eq!(b.create_sub(1, 3, plane), None);
}

#[test]
fn a_sub_models_setters_write_its_roots_draw_state_at_its_path() {
    let mut b = BuiltModels::default();
    let ground = b.create(counts(2, 4, 1), "farm ground model", false);
    let crops = b.create_sub(4, 8, ground).unwrap();
    b.with_draw(crops, |d, path| d.set_opacity(path, 0.5));
    b.with_draw(ground, |d, path| d.set_scale(path, 2.0));
    let draw = b.models.get(ground).unwrap().draw.clone();
    assert_eq!(draw.scale, 2.0);
    assert_eq!(draw.node(&[0]).and_then(|o| o.opacity), Some(0.5));
    assert_eq!(b.material_paths(ground), vec![(vec![], 1), (vec![0], 1)]);
    assert_eq!(b.material_paths(crops), vec![(vec![0], 1)]);
}

#[test]
fn a_draw_builds_its_store_entry_again_only_after_a_change() {
    let mut b = BuiltModels::default();
    let (mut meshes, mut store) = (MeshTable::default(), ModelStore::default());
    let ground = b.create(counts(2, 4, 1), "farm ground model", true);
    b.store_mesh(ground, &[point(0.0, 0.0, 0.0), point(1.0, 0.0, 0.0), point(0.0, 1.0, 0.0)], &[triangle(0, 1, 2)]);
    b.material_ranges(ground, 1, 3);
    let crops = b.create_sub(1, 3, ground).unwrap();
    b.store_mesh(crops, &[point(0.0, 0.0, 1.0)], &[triangle(0, 1, 2)]);
    // as `Renderer::record_built_for`: the entry when current and live, else built again
    let mut builds = 0;
    let mut draw = |b: &mut BuiltModels, store: &mut ModelStore| {
        if let Some(model) = b.current_entry(ground).filter(|&m| store.is_dynamic(m)) {
            return (model, None);
        }
        builds += 1;
        let loaded = b.loaded(ground, &mut meshes).unwrap();
        let model = store.update_dynamic(b.entry(ground), loaded.clone());
        b.set_entry(ground, model);
        (model, Some(loaded))
    };
    let (model, loaded) = draw(&mut b, &mut store);
    let loaded = loaded.unwrap();
    assert_eq!(loaded.mesh_count(), 2);
    assert_eq!(loaded.root.materials[0].lod_ranges, vec![(0, 1)]);
    assert_eq!(loaded.root.sub_models[0].key.path, vec![0]);
    // nothing changed: the same entry, not built again
    assert_eq!(draw(&mut b, &mut store), (model, None));
    // a sub-model's vertex moved: built again into the same entry
    b.set_vertex_point(crops, 1, &Ge3DPoint { x: 2.0, y: 0.0, z: 1.0 });
    let (again, rebuilt) = draw(&mut b, &mut store);
    assert_eq!(again, model);
    assert!(rebuilt.is_some());
    // the store dropped its dynamic entries (a map's end): a new one
    store.clear_dynamic();
    let (fresh, rebuilt) = draw(&mut b, &mut store);
    assert_ne!(fresh, model);
    assert!(rebuilt.is_some());
    drop(draw);
    assert_eq!(builds, 3);
}

#[test]
fn copies_scrolls_and_stale_ids() {
    let mut b = BuiltModels::default();
    let (from, to) = (quad(&mut b, false), b.create(counts(2, 4, 0), "copy", true));
    b.compute_normals(from);
    b.copy_vertices(from, to, false);
    assert_eq!(b.view(to).unwrap().points, b.view(from).unwrap().points);
    assert_eq!(b.view(to).unwrap().normals, vec![GeVector::default(); 4]);
    b.copy_vertices(from, to, true);
    assert_eq!(b.view(to).unwrap().normals, b.view(from).unwrap().normals);
    b.scroll(to, TexAxis::V, 0.5, true);
    assert_eq!(b.models.get(to).unwrap().kept[1], vec![0.0; 4]);
    assert_eq!(b.models.get(to).unwrap().vertices[2].uv, [0.0, 0.5]);
    b.restore(to, TexAxis::V);
    assert_eq!(b.models.get(to).unwrap().vertices[2].uv, [0.0, 0.0]);
    b.dereference(to);
    // a stale id finds nothing and changes nothing
    assert_eq!(b.vertex_count(to), 0);
    assert_eq!(b.with_draw(to, |_, _| ()), None);
    b.store_mesh(to, &[point(1.0, 1.0, 1.0)], &[]);
    assert_eq!(b.sub_model(to, 0), None);
}

#[test]
fn an_id_kept_as_an_integer_decodes_checked() {
    let mut b = BuiltModels::default();
    let first = quad(&mut b, true);
    b.dereference(first);
    let second = quad(&mut b, true);
    assert_eq!(BuiltModelId::from_raw(0), None);
    assert_eq!(BuiltModelId::from_raw(second.to_raw()), Some(second));
    // the first's slot was made again: its id is stale, not the second's
    let stale = BuiltModelId::from_raw(first.to_raw()).unwrap();
    assert_ne!(stale, second);
    assert!(!b.contains(stale) && b.contains(second));
}

#[test]
fn farm_collision_tracks_crop_motion_replacement_and_release() {
    let store = CollisionStore::new();
    let mut b = BuiltModels::default();
    let root = b.create(counts(1, 3, 1), "ground", false);
    let child = b.create_sub(1, 3, root).unwrap();
    for id in [root, child] {
        b.store_mesh(id, &[point(-1., -1., 0.), point(1., -1., 0.), point(0., 1., 0.)], &[triangle(0, 1, 2)]);
        b.material_ranges(id, 1, 3);
        b.compute_bounds(id);
    }
    let ground = b.farm_volumes(root, &store).unwrap().collision_model;
    let crop = store.with_model(ground, |m| m.sub_models[0]).unwrap();
    assert_eq!(store.len(), 2);
    let tip = Ge3DPoint::new(0.2, 1., 0.5);
    b.set_vertex_point(child, 2, &tip);
    b.compute_bounds(child);
    assert_eq!(b.farm_volumes(root, &store).unwrap().collision_model, ground);
    assert_eq!(store.with_model(crop, |m| m.vertex_arrays[0][2]), Some(tip));
    b.create_sub(1, 3, root).unwrap();
    assert!(!store.contains(crop));
    b.farm_volumes(root, &store).unwrap();
    assert_eq!(store.len(), 2);
    b.dereference(root);
    assert!(store.is_empty());
}
