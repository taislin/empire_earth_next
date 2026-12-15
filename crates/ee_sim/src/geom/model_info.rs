//! A loaded model's facts as a plain record (R4.5b step 4): what `GEModel` kept beside its meshes (the name, the
//! centre, the counts, each frame's internal transform, bounding radius, box and tag points, the tag point names, the
//! materials' names, texture indices and ranges, the sub-models and the parent), made once from the decoded model at
//! its load ([`ModelInfo::from_cem`], headless `ee-sim` included) and never changed after. The readers (the units'
//! and effects' hosts, the tag points, the cameras, the picking volumes) read it instead of the GE model's arrays.
//!
//! The values are those `GEModel::AllocateInternalData` + `StoreLoaded` left in the GE model's arrays, bit for bit:
//! the arrays' defaults where the file has no value (the identity transform, the unit box, radius 0, zero tag
//! points), a shared frame's tag points its source frame's (the arrays it aliased), the materials' values in the
//! order `StoreLoaded` set them. A sub-model the loader refused has the facts of a model as constructed (no frames, no
//! materials, one level of detail).

use std::sync::{Arc, Weak};

use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};

use crate::geom::model_store::CemModel;

/// One frame's facts.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameInfo {
    /// The frame's internal transform (`GetInternalTransform(frame)`).
    pub internal: GeTransformation,
    /// The bounding radius about the centre (`GetBoundingRadius(frame)`).
    pub radius: f32,
    /// The local bounding box (`GetBoundingBox(frame)`).
    pub bbox: GeBoundingBox,
    /// Which of [`ModelInfo`]'s tag point arrays the frame reads (a shared frame its source's; None without tag
    /// points, or for a shared frame past the frames).
    tag_slot: Option<usize>,
}

/// One material's facts (`GEMaterial`'s, as `StoreLoaded` set them; the texture, colour and opacity are the
/// renderer's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialInfo {
    pub name: Vec<u8>,
    pub texture_filename: Vec<u8>,
    pub texture_index: u32,
    /// Per level of detail `(polygon_start, polygon_length)`.
    pub lod_ranges: Vec<(u32, u32)>,
    pub vertex_start: u32,
    pub vertex_length: u32,
}

/// One model node's facts (a root or a sub-model).
#[derive(Debug, Default)]
pub struct ModelInfo {
    pub name: Vec<u8>,
    pub center: Ge3DPoint,
    pub polygon_count: u32,
    pub vertex_count: u32,
    pub lod_count: u32,
    pub frames: Vec<FrameInfo>,
    /// The tag point arrays, one per frame not shared (each the tag point count long).
    tag_arrays: Vec<Vec<Ge3DPoint>>,
    pub tag_point_names: Vec<Vec<u8>>,
    pub materials: Vec<MaterialInfo>,
    /// `mSubModels`: the sub-model count's slots (None where the file has no sub-model for one).
    pub sub_models: Vec<Option<Arc<ModelInfo>>>,
    parent: Weak<ModelInfo>,
}

/// `GEBoundingBox()`: the unit box at the origin.
fn unit_box() -> GeBoundingBox {
    GeBoundingBox::new(Ge3DPoint::default(), Ge3DPoint::new(1.0, 1.0, 1.0))
}

impl ModelInfo {
    /// The facts of a model as constructed (`GEModel(manager)`: no frames, one level of detail).
    pub fn constructed() -> Arc<ModelInfo> {
        Arc::new(ModelInfo { lod_count: 1, ..ModelInfo::default() })
    }

    /// The facts of the decoded `model` (a root: no parent) with the frames it shares.
    pub fn from_cem(model: &CemModel, shared: &[(u32, i32)]) -> Arc<ModelInfo> {
        Self::node(model, shared, Weak::new())
    }

    fn node(model: &CemModel, shared: &[(u32, i32)], parent: Weak<ModelInfo>) -> Arc<ModelInfo> {
        let Some(c) = model.counts else {
            return Arc::new(ModelInfo { lod_count: 1, parent, ..ModelInfo::default() });
        };
        Arc::new_cyclic(|me| {
            let mut info = ModelInfo {
                name: model.name.clone(),
                center: Ge3DPoint::default(),
                polygon_count: c.polygon,
                vertex_count: c.vertex,
                lod_count: c.lod,
                frames: Vec::new(),
                tag_arrays: Vec::new(),
                tag_point_names: vec![Vec::new(); c.tag_point as usize],
                materials: Vec::new(),
                sub_models: vec![None; c.sub_model as usize],
                parent,
            };
            for (k, v) in model.center.iter().take(3).enumerate() {
                match k {
                    0 => info.center.x = *v,
                    1 => info.center.y = *v,
                    _ => info.center.z = *v,
                }
            }
            info.frames_from(model, shared, c.frame, c.tag_point);
            info.materials_from(model, c.material, c.lod);
            for (name, slot) in model.tag_point_names.iter().zip(info.tag_point_names.iter_mut()) {
                slot.clone_from(name);
            }
            for (i, sub) in model.sub_models.iter().enumerate() {
                if let Some(slot) = info.sub_models.get_mut(i) {
                    *slot = Some(Self::node(sub, shared, me.clone()));
                }
            }
            info
        })
    }

    /// The frames: the arrays `AllocateInternalData` made (a tag point array per frame not shared, a shared frame
    /// reading its source's), then each decoded frame's radius, tag points (into its target frame's array), transform
    /// and box.
    fn frames_from(&mut self, model: &CemModel, shared: &[(u32, i32)], frame_count: u32, tag_count: u32) {
        let mut sorted = shared.to_vec();
        sorted.sort_by_key(|e| e.0);
        sorted.dedup_by_key(|e| e.0);
        let is_shared = |i: u32| crate::order::search_by_key(&sorted, &i, |e| e.0).is_ok();
        let mut slots: Vec<Option<usize>> = vec![None; frame_count as usize];
        if tag_count > 0 {
            for (i, slot) in slots.iter_mut().enumerate() {
                if !is_shared(i as u32) {
                    *slot = Some(self.tag_arrays.len());
                    self.tag_arrays.push(vec![Ge3DPoint::default(); tag_count as usize]);
                }
            }
        }
        for &(i, offset) in &sorted {
            if i >= frame_count {
                continue;
            }
            let source = (offset as u32).wrapping_add(i);
            slots[i as usize] = slots.get(source as usize).copied().flatten();
        }
        self.frames = slots
            .iter()
            .map(|&tag_slot| FrameInfo {
                internal: GeTransformation::IDENTITY,
                radius: 0.0,
                bbox: unit_box(),
                tag_slot,
            })
            .collect();
        for (i, frame) in model.frames.iter().enumerate().take(frame_count as usize) {
            let target = &mut self.frames[i];
            if let Some(radius) = frame.radius {
                target.radius = radius;
            }
            if let Some(Some(slot)) = slots.get(frame.target as usize) {
                for (dst, point) in self.tag_arrays[*slot].iter_mut().zip(&frame.tag_points) {
                    *dst = *point;
                }
            }
            let target = &mut self.frames[i];
            for (k, value) in frame.transform.iter().take(16).enumerate() {
                target.internal.m[k / 4][k % 4] = *value;
            }
            let b = &mut target.bbox;
            for (k, value) in frame.bbox.iter().take(6).enumerate() {
                match k {
                    0 => b.bottom_left_front.x = *value,
                    1 => b.bottom_left_front.y = *value,
                    2 => b.bottom_left_front.z = *value,
                    3 => b.top_right_back.x = *value,
                    4 => b.top_right_back.y = *value,
                    _ => b.top_right_back.z = *value,
                }
            }
            // GEBoundingBox::Load: the corners as read, the dimensions once both were (no reordering)
            if frame.bbox.len() == 6 {
                b.width = b.top_right_back.x - b.bottom_left_front.x;
                b.height = b.top_right_back.z - b.bottom_left_front.z;
                b.depth = b.top_right_back.y - b.bottom_left_front.y;
            }
        }
    }

    /// The materials: `GEMaterial(screens, lods)`'s defaults, then each decoded material's name, its values (the
    /// texture index, each level's polygon start and length, the vertex start, then the vertex length) and its
    /// texture's file name.
    fn materials_from(&mut self, model: &CemModel, material_count: u32, lod_count: u32) {
        let lods = lod_count as usize;
        self.materials = (0..material_count)
            .map(|_| MaterialInfo { lod_ranges: vec![(0, 0); lods], ..MaterialInfo::default() })
            .collect();
        for (material, target) in model.materials.iter().zip(self.materials.iter_mut()) {
            target.name.clone_from(&material.name);
            for (k, &value) in material.values.iter().enumerate() {
                if k == 0 {
                    target.texture_index = value;
                } else if k <= 2 * lods {
                    let range = &mut target.lod_ranges[(k - 1) / 2];
                    if (k - 1) % 2 == 0 {
                        range.0 = value;
                    } else {
                        range.1 = value;
                    }
                } else if k == 2 * lods + 1 {
                    target.vertex_start = value;
                } else {
                    target.vertex_length = value;
                }
            }
            target.texture_filename.clone_from(&material.texture_filename);
        }
    }

    /// `GetFrameCount()`.
    pub fn frame_count(&self) -> u32 {
        self.frames.len() as u32
    }

    /// The tag point count (`GetTagPointCount()`).
    pub fn tag_count(&self) -> usize {
        self.tag_point_names.len()
    }

    /// `GetTagPoint(index, frame)` (None past the frames or the tag points).
    pub fn tag_point(&self, index: usize, frame: usize) -> Option<Ge3DPoint> {
        let slot = self.frames.get(frame)?.tag_slot?;
        self.tag_arrays.get(slot)?.get(index).copied()
    }

    /// `GetInternalTransform(frame)` (None past the frames).
    pub fn internal(&self, frame: usize) -> Option<GeTransformation> {
        self.frames.get(frame).map(|f| f.internal)
    }

    /// `GetBoundingBox(frame)` (None past the frames).
    pub fn bounding_box(&self, frame: usize) -> Option<GeBoundingBox> {
        self.frames.get(frame).map(|f| f.bbox)
    }

    /// `GetBoundingRadius(frame)` (None past the frames).
    pub fn radius(&self, frame: usize) -> Option<f32> {
        self.frames.get(frame).map(|f| f.radius)
    }

    /// `GetParentModel()`: the node whose sub-model this is (None for a root).
    pub fn parent(&self) -> Option<Arc<ModelInfo>> {
        self.parent.upgrade()
    }

    /// `GetSubModel(index)` (None for an empty slot or past them).
    pub fn sub_model(&self, index: usize) -> Option<&Arc<ModelInfo>> {
        self.sub_models.get(index).and_then(Option::as_ref)
    }

    /// The internal transforms at `frame` of this node, then of each parent up to the root (the tag points' chain;
    /// the identity for a frame a node does not have).
    pub fn chain_at(self: &Arc<Self>, frame: usize) -> Vec<GeTransformation> {
        let mut chain = Vec::new();
        let mut node = Some(Arc::clone(self));
        while let Some(n) = node {
            chain.push(n.internal(frame).unwrap_or(GeTransformation::IDENTITY));
            node = n.parent();
        }
        chain
    }
}

#[cfg(test)]
#[path = "model_info_tests.rs"]
pub(crate) mod tests;
