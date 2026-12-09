use super::*;
use ee_render::ge::modobj::{EeGeModOp, EeGeModel};
use ee_render::renderer::gltf_mesh::{LoadedModel, LoadedNode};
use ee_render::renderer::model_store::ModelStore;
use ee_render::renderer::models::{MeshData, MeshKey, MeshTable};
use ee_render::renderer::RecordTarget;
use std::ffi::c_void;

unsafe fn noop_host(_owner: *mut c_void, _op: EeGeModOp, _obj: *mut c_void, _a: isize, _b: isize, _c: isize) -> isize {
    0
}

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

    // SAFETY: self-contained EeGeModel with no-op host, destroyed before test returns.
    unsafe {
        let model_ptr = EeGeModel::create(noop_host, 0x1000, 0);
        let model = &mut *model_ptr;
        model.set_render_model_id(Some(static_id));

        // Models pass reuses the static ModelStore entry directly.
        let models_plan = plan_model_slot(
            RecordTarget::Models,
            model.render_model_id(),
            store.is_static(static_id),
            true,
            model.dynamic_render_model_id(),
        );
        assert_eq!(models_plan, ModelSlotPlan::UseStatic(static_id));

        // Effects pass MUST NOT reuse static_id (reproduces the ro_models half of 91019c9eb):
        // it plans SyncDynamic and writes only dynamic_render_model_id, leaving render_model_id intact.
        let effects_plan = plan_model_slot(
            RecordTarget::Effects,
            model.render_model_id(),
            store.is_static(static_id),
            true,
            model.dynamic_render_model_id(),
        );
        assert_eq!(effects_plan, ModelSlotPlan::SyncDynamic(None));
        apply_model_slot(model, effects_plan, Some(dyn_id));
        assert_eq!(model.render_model_id(), Some(static_id), "Effects must never overwrite static render_model_id");
        assert_eq!(model.dynamic_render_model_id(), Some(dyn_id), "Effects must populate dynamic_render_model_id");

        // Subsequent Effects pass reuses existing_dyn rather than static_id.
        let effects_plan2 = plan_model_slot(
            RecordTarget::Effects,
            model.render_model_id(),
            store.is_static(static_id),
            true,
            model.dynamic_render_model_id(),
        );
        assert_eq!(effects_plan2, ModelSlotPlan::SyncDynamic(Some(dyn_id)));

        // Unregistered static-loaded model: Models lazily registers static_id, Effects syncs dynamic_id.
        model.set_render_model_id(None);
        model.set_dynamic_render_model_id(None);
        let lazy_effects = plan_model_slot(RecordTarget::Effects, None, false, true, None);
        assert_eq!(lazy_effects, ModelSlotPlan::SyncDynamic(None));
        apply_model_slot(model, lazy_effects, Some(dyn_id));
        assert_eq!(model.render_model_id(), None, "Effects must never lazily register into static render_model_id");
        assert_eq!(model.dynamic_render_model_id(), Some(dyn_id));

        let lazy_models = plan_model_slot(RecordTarget::Models, None, false, true, model.dynamic_render_model_id());
        assert_eq!(lazy_models, ModelSlotPlan::RegisterStatic);
        apply_model_slot(model, lazy_models, Some(static_id));
        assert_eq!(model.render_model_id(), Some(static_id));
        assert_eq!(model.dynamic_render_model_id(), Some(dyn_id));

        EeGeModel::destroy(model_ptr);
    }
}
