//! Renderer model source and legacy tag lookup for the shared graphic records.
use crate::model_cache::ModelCache;
use crate::openformats::model_info::ModelInfo;
use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};
use ee_sim::geom::model_handle::ModelHandle;
pub use ee_sim::geom::tags::*;
use std::sync::Arc;

/// The game's models: the model cache's nodes (a stale handle reads as a model as constructed).
pub struct CacheModels<'a>(pub &'a ModelCache);

impl CacheModels<'_> {
    /// The model's record (its facts as loaded: R4.5b step 4).
    fn info(&self, model: ModelHandle) -> Arc<ModelInfo> {
        self.0.info(model).unwrap_or_else(ModelInfo::constructed)
    }
}

impl TagModels for CacheModels<'_> {
    fn tag_count(&self, model: ModelHandle) -> usize {
        self.info(model).tag_count()
    }
    fn tag_name(&self, model: ModelHandle, i: usize) -> Vec<u8> {
        self.info(model).tag_point_names.get(i).cloned().unwrap_or_default()
    }
    fn tag_point(&self, model: ModelHandle, i: usize, frame: usize) -> Ge3DPoint {
        self.info(model).tag_point(i, frame).unwrap_or_default()
    }
    fn internal(&self, model: ModelHandle, frame: usize) -> GeTransformation {
        self.info(model).internal(frame).unwrap_or(GeTransformation::IDENTITY)
    }
    /// The record's chain (R4.5b step 6: the record's parents, not the model links).
    fn chain(&self, model: ModelHandle, frame: usize) -> Vec<GeTransformation> {
        self.info(model).chain_at(frame)
    }
    fn root(&self, model: ModelHandle) -> ModelHandle {
        let mut root = model;
        while let Some(parent) = self.0.parent(root) {
            root = parent;
        }
        root
    }
    fn sub_models(&self, model: ModelHandle) -> Vec<ModelHandle> {
        self.0.sub_models(model).into_iter().flatten().collect()
    }
    fn frame_count(&self, model: ModelHandle) -> u32 {
        self.info(model).frame_count()
    }
    fn bounding_box(&self, model: ModelHandle) -> GeBoundingBox {
        self.info(model).bounding_box(0).unwrap_or_default()
    }
    fn material_names(&self, model: ModelHandle) -> Vec<Vec<u8>> {
        self.info(model).materials.iter().map(|m| m.name.clone()).collect()
    }
    /// The player colour in the model's root's draw state (R4.5b step 2: not on the GE material).
    fn set_material_color(&self, model: ModelHandle, i: usize, color: [f32; 3]) {
        self.0.with_root_draw(model, |d, path| d.set_material_color(path, i, color));
    }
    fn reference(&self, model: ModelHandle) {
        self.0.reference(model)
    }
    fn dereference(&self, model: ModelHandle) {
        self.0.dereference(model)
    }
}

// ---- the C interface (EEGraphicObject.cpp; the readers through ee/EEGraphicObject.h)

/// `GetTagPoints`' lookup: the list of `kind` for `model` (NULL without one, without a model or without a store).
///
/// # Safety
/// `p` is NULL or a live store.
pub unsafe fn ee_gfx_tags_find(p: *const EeGfxGraphicTags, model: Option<ModelHandle>, kind: i32) -> *mut EeGfxTagList {
    let Some(model) = model.filter(|_| !p.is_null()) else {
        return std::ptr::null_mut();
    };
    // SAFETY: the caller's contract
    unsafe { (*p).find(model, kind) }.map_or(std::ptr::null_mut(), |list| std::ptr::from_ref(list).cast_mut())
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;
