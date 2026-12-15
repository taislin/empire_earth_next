use super::*;
use ee_render::model_cache::RenderEntries;
use ee_render::renderer::gltf_mesh::{LoadedModel, LoadedNode};
use ee_render::renderer::model_store::ModelStore;
use ee_render::renderer::models::{MeshData, MeshKey, MeshTable};
use ee_render::renderer::RecordTarget;

fn dummy_loaded(meshes: &mut MeshTable, name: &[u8]) -> LoadedModel {
    let key = MeshKey { name: name.to_vec(), ..MeshKey::default() };
    let mesh = meshes.id(key.clone(), MeshData::default);
    LoadedModel {
        root: LoadedNode {
            mesh,
            name: name.to_vec(),
            key,
            center: [0.0; 3],
            frame_radii: Vec::new(),
            frame_boxes: Vec::new(),
            internal_transforms: Vec::new(),
            lods: Vec::new(),
            materials: Vec::new(),
            frame_count: 1,
            vertex_count: 0,
            sub_models: Vec::new(),
        },
    }
}

#[test]
fn effects_target_routes_static_model_through_dynamic_slot_without_touching_static_id() {
    let mut meshes = MeshTable::default();
    let mut store = ModelStore::default();
    let static_id = store.insert(dummy_loaded(&mut meshes, b"volcano_crater"));
    let dyn_id = store.insert_dynamic(dummy_loaded(&mut meshes, b"volcano_crater_uv1"));

    let mut model = RenderEntries { static_id: Some(static_id), dynamic_id: None };

    // Models pass reuses the static ModelStore entry directly.
    let models_plan =
        plan_model_slot(RecordTarget::Models, model.static_id, store.is_static(static_id), true, model.dynamic_id);
    assert_eq!(models_plan, ModelSlotPlan::UseStatic(static_id));

    // Effects pass MUST NOT reuse static_id (reproduces the ro_models half of 91019c9eb):
    // it plans SyncDynamic and writes only the dynamic entry, leaving the static one intact.
    let effects_plan =
        plan_model_slot(RecordTarget::Effects, model.static_id, store.is_static(static_id), true, model.dynamic_id);
    assert_eq!(effects_plan, ModelSlotPlan::SyncDynamic(None));
    model = apply_model_slot(model, effects_plan, Some(dyn_id));
    assert_eq!(model.static_id, Some(static_id), "Effects must never overwrite the static entry");
    assert_eq!(model.dynamic_id, Some(dyn_id), "Effects must populate the dynamic entry");

    // Subsequent Effects pass reuses existing_dyn rather than static_id.
    let effects_plan2 =
        plan_model_slot(RecordTarget::Effects, model.static_id, store.is_static(static_id), true, model.dynamic_id);
    assert_eq!(effects_plan2, ModelSlotPlan::SyncDynamic(Some(dyn_id)));

    // Unregistered static-loaded model: Models lazily registers static_id, Effects syncs dynamic_id.
    model = RenderEntries::default();
    let lazy_effects = plan_model_slot(RecordTarget::Effects, None, false, true, None);
    assert_eq!(lazy_effects, ModelSlotPlan::SyncDynamic(None));
    model = apply_model_slot(model, lazy_effects, Some(dyn_id));
    assert_eq!(model.static_id, None, "Effects must never lazily register into the static entry");
    assert_eq!(model.dynamic_id, Some(dyn_id));

    let lazy_models = plan_model_slot(RecordTarget::Models, None, false, true, model.dynamic_id);
    assert_eq!(lazy_models, ModelSlotPlan::RegisterStatic);
    model = apply_model_slot(model, lazy_models, Some(static_id));
    assert_eq!(model.static_id, Some(static_id));
    assert_eq!(model.dynamic_id, Some(dyn_id));
}

#[test]
fn selection_box_uses_eight_complete_segments_in_host_order() {
    let points: [f32; 35] = core::array::from_fn(|i| i as f32);
    assert!(selection_box_segments(&points[..31]).is_none());
    let segments = selection_box_segments(&points[..32]).unwrap();
    assert_eq!(segments[0], [0.0, 1.0, 2.0, 3.0]);
    assert_eq!(segments[4], [16.0, 17.0, 18.0, 19.0]);
    assert_eq!(segments[7], [28.0, 29.0, 30.0, 31.0]);
    assert_eq!(selection_box_segments(&points), Some(segments));
}
