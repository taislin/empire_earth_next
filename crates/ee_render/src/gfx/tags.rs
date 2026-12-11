//! The graphic objects' tag points whole in Rust (the Graphics + LLE cluster, round 1): what `EEGraphicObject`
//! kept in `mTagPointMaps` (the lists by point kind, then by root model), `mTagPoints` (the "weapon_mount" lists by
//! model part), `mColorGroups` (the "player color" materials by part) and `mPoints` (the "attack" points), the
//! part scan that fills them (`CollectTagPoints`, 0xd8bb2), the lookups (`GetTagPoints` 0xd84ec, `PickPoint`
//! 0xd8546), the colour setter (`SetGroupColor` 0xd9008), the lists' release (`EETagPointList::Clear` 0xdab52), the
//! points' geometry (`EETagPoint::GetOffset` 0xdab97 / 0xdac22, `GetPoint` 0xdaccd / 0xdad54) and
//! `EETagPointList::Scale` (0xe1814).
//!
//! A list is a vector of points, each the model it was tagged on (its handle, referenced) and the index of its tag
//! point (`EETagPointList`, `EETagPoint`); the lists are made and freed here only.
//!
//! The models are read through [`TagModels`]: the game's are the model cache's nodes ([`CacheModels`]: their
//! records, a point's chain of internal transforms its record's parents' (R4.5b step 6), the tests' are fakes. The
//! point arithmetic is the C++'s (`GETransformation::Apply`'s sums in its order): the simulation reads these points (a
//! unit's weapon point, a carrier's deck).

use std::collections::BTreeMap;
use std::sync::Arc;

use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};
use ee_sim::geom::model_handle::ModelHandle;

use crate::model_cache::{cache, ModelCache};
use crate::openformats::model_info::ModelInfo;

/// A graphic's model parts (`EEGraphicObject`'s 14 states).
const PARTS: usize = 14;

/// One tag point: the model it is tagged on (referenced while the point lives) and the index of the tag point in
/// that model's per-frame arrays (`EETagPoint`).
#[derive(Debug)]
pub struct EeGfxTagPoint {
    pub model: ModelHandle,
    pub index: u32,
}

/// The tag points of one kind (`EETagPointList`).
#[derive(Debug, Default)]
pub struct EeGfxTagList {
    points: Vec<EeGfxTagPoint>,
}

impl EeGfxTagList {
    /// Number of points in the list.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The points (`mPoints`).
    pub fn points(&self) -> &[EeGfxTagPoint] {
        &self.points
    }

    /// Point `i`.
    pub fn point(&self, i: usize) -> &EeGfxTagPoint {
        &self.points[i]
    }

    /// `Add` (0xd9a5d): a new point for tag point `index` of `model`, which it references.
    fn add<M: TagModels>(&mut self, models: &M, model: ModelHandle, index: u32) {
        models.reference(model);
        self.points.push(EeGfxTagPoint { model, index });
    }

    /// `Clear` (0xdab52): each point's model dereferenced and the list emptied, in order.
    fn clear<M: TagModels>(&mut self, models: &M) {
        for point in self.points.drain(..) {
            models.dereference(point.model);
        }
    }
}

/// What the part scan reads of a model (and writes to its materials) and how a point holds it.
pub trait TagModels {
    fn tag_count(&self, model: ModelHandle) -> usize;
    fn tag_name(&self, model: ModelHandle, i: usize) -> Vec<u8>;
    /// `GetTagPoint(i, frame)` (the frame's array).
    fn tag_point(&self, model: ModelHandle, i: usize, frame: usize) -> Ge3DPoint;
    fn internal(&self, model: ModelHandle, frame: usize) -> GeTransformation;
    /// The internal transforms at `frame` of the model, then of each parent up to its root (a point's chain).
    fn chain(&self, model: ModelHandle, frame: usize) -> Vec<GeTransformation>;
    /// The root of the model's hierarchy (itself for a root).
    fn root(&self, model: ModelHandle) -> ModelHandle;
    /// The sub-models (the empty slots left out).
    fn sub_models(&self, model: ModelHandle) -> Vec<ModelHandle>;
    fn frame_count(&self, model: ModelHandle) -> u32;
    /// `GetBoundingBox(0)`.
    fn bounding_box(&self, model: ModelHandle) -> GeBoundingBox;
    fn material_names(&self, model: ModelHandle) -> Vec<Vec<u8>>;
    /// `GetMaterial(i)->SetColor(color)`.
    fn set_material_color(&self, model: ModelHandle, i: usize, color: [f32; 3]);
    fn reference(&self, model: ModelHandle);
    /// `GEModel::Dereference` (the model's own: it may leave its cache).
    fn dereference(&self, model: ModelHandle);
}

/// One part's materials that take the player colour (`EEColorGroup`).
struct ColorGroup {
    model: ModelHandle,
    materials: Vec<i32>,
}

/// A graphic object's tag points, colour groups and attack points (made at its first load, freed at its last
/// unload).
#[derive(Default)]
pub struct EeGfxGraphicTags {
    /// `mTagPointMaps`: by kind, then by root model (both in key order, as the `std::map`s).
    kinds: BTreeMap<i32, BTreeMap<ModelHandle, Box<EeGfxTagList>>>,
    /// `mTagPoints`: the "weapon_mount" points by part.
    weapons: [Option<Box<EeGfxTagList>>; PARTS],
    /// `mColorGroups`
    colors: [Vec<ColorGroup>; PARTS],
    /// `mPoints`: every "attack" point
    points: Vec<Ge3DPoint>,
}

/// The graphic object's points the scan writes (`mDefaultPoint`, `mTopPoint`, `mBar`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScanPoints {
    pub default_point: Ge3DPoint,
    pub top: Ge3DPoint,
    pub bar: Ge3DPoint,
}

fn starts(name: &[u8], prefix: &[u8]) -> bool {
    name.starts_with(prefix)
}

impl EeGfxGraphicTags {
    /// `CollectTagPoints(part, model, parent)` (0xd8bb2): `model`'s tag points (and its sub-models', under the
    /// combined transformation) into the kinds' lists for its root model (not for part 0's model's own when `part`
    /// is not 0), "weapon_mount" into the part's list, "attack" the default point (and the top point at frame
    /// `last5`, `mLastFrames[5]`), "status bar" the bar (else the box's top raises it); "player color" materials
    /// into the part's colour group. `part0` is `mModels[0]`.
    #[allow(clippy::too_many_arguments)]
    pub fn collect<M: TagModels>(
        &mut self,
        models: &M,
        part: usize,
        model: ModelHandle,
        parent: &GeTransformation,
        part0: Option<ModelHandle>,
        last5: u32,
        out: &mut ScanPoints,
    ) {
        let transformation = parent.compose(&models.internal(model, 0));
        let root = models.root(model);
        let mut found = false;
        for i in 0..models.tag_count(model) {
            let name = models.tag_name(model, i);
            if Some(root) != part0 || part == 0 {
                for kind in ee_data::tables::tag_point_kinds(&name) {
                    let lists = self.kinds.entry(kind).or_default();
                    lists.entry(root).or_default().add(models, model, i as u32);
                }
            }
            if starts(&name, b"weapon_mount") {
                self.weapons[part].get_or_insert_default().add(models, model, i as u32);
            }
            if starts(&name, b"attack") {
                out.default_point = transformation.apply_point(models.tag_point(model, i, 0));
                self.points.push(out.default_point);
                if last5 < models.frame_count(model) {
                    out.top = transformation.apply_point(models.tag_point(model, i, last5 as usize));
                }
            }
            if starts(&name, b"status bar") {
                out.bar = transformation.apply_point(models.tag_point(model, i, 0));
                found = true;
            }
        }
        if !found {
            let top = Ge3DPoint { x: 0.0, y: 0.0, z: models.bounding_box(model).top_right_back.z };
            let bar = transformation.apply_point(top);
            out.bar.z = if bar.z < out.bar.z { out.bar.z } else { bar.z };
        }
        let mut has_group = false;
        for (m, material) in models.material_names(model).iter().enumerate() {
            if material.as_slice() == b"player color" {
                if !has_group {
                    has_group = true;
                    self.colors[part].push(ColorGroup { model, materials: Vec::new() });
                }
                self.colors[part].last_mut().expect("the group").materials.push(m as i32);
            }
        }
        for sub in models.sub_models(model) {
            self.collect(models, part, sub, &transformation, part0, last5, out);
        }
    }

    /// `GetTagPoints(part, kind)`'s lookup: the list of `kind` for the part's model `model` (None without one).
    pub fn find(&self, model: ModelHandle, kind: i32) -> Option<&EeGfxTagList> {
        self.kinds.get(&kind).and_then(|lists| lists.get(&model)).map(|b| &**b)
    }

    fn find_ptr(&self, model: ModelHandle, kind: i32) -> *mut EeGfxTagList {
        match self.kinds.get(&kind).and_then(|lists| lists.get(&model)) {
            Some(b) => std::ptr::from_ref(&**b).cast_mut(),
            None => std::ptr::null_mut(),
        }
    }

    /// The part's "weapon_mount" list (`mTagPoints[part]`).
    pub fn weapon(&self, part: usize) -> Option<&EeGfxTagList> {
        self.weapons.get(part).and_then(|w| w.as_deref())
    }

    pub(crate) fn weapon_ptr(&self, part: usize) -> *mut EeGfxTagList {
        match self.weapon(part) {
            Some(l) => std::ptr::from_ref(l).cast_mut(),
            None => std::ptr::null_mut(),
        }
    }

    /// `PickPoint` (0xd8546): attack point `time % count`, None without one (the default point then).
    pub fn pick(&self, time: i32) -> Option<&Ge3DPoint> {
        if self.points.is_empty() {
            return None;
        }
        // the original's long converted to the vector's size_t
        let i = (time as i64 as u64) % (self.points.len() as u64);
        self.points.get(i as usize)
    }

    /// `SetGroupColor(color, part)` (0xd9008).
    pub fn set_color<M: TagModels>(&self, models: &M, part: usize, color: [f32; 3]) {
        for group in &self.colors[part] {
            for &m in &group.materials {
                models.set_material_color(group.model, m as usize, color);
            }
        }
    }

    /// The unload's release of part `part`'s list (`mTagPoints[i]->Clear()`, deleted).
    pub fn clear_weapon<M: TagModels>(&mut self, models: &M, part: usize) {
        if let Some(mut list) = self.weapons[part].take() {
            list.clear(models);
        }
    }

    /// The unload's release of the kinds' lists (each cleared, by kind, then by model) and of the rest.
    pub fn clear<M: TagModels>(&mut self, models: &M) {
        for (_, lists) in std::mem::take(&mut self.kinds) {
            for (_, mut list) in lists {
                list.clear(models);
            }
        }
        for part in 0..PARTS {
            self.clear_weapon(models, part);
        }
        for groups in &mut self.colors {
            groups.clear();
        }
        self.points.clear();
    }
}

/// `GetOffset(frame[, part])`: the tag point at `frame` (through `part` first when given), carried through its
/// model's and every parent model's internal transformation at that frame.
pub fn offset<M: TagModels>(
    models: &M,
    point: &EeGfxTagPoint,
    frame: usize,
    part: Option<&GeTransformation>,
) -> Ge3DPoint {
    let local = models.tag_point(point.model, point.index as usize, frame);
    let p = match part {
        Some(t) => t.apply_point(local),
        None => local,
    };
    models.chain(point.model, frame).iter().fold(p, |p, t| t.apply_point(p))
}

/// `GetPoint(frame, transformation[, part])`: the offset through `transformation`.
pub fn point_at<M: TagModels>(
    models: &M,
    point: &EeGfxTagPoint,
    frame: usize,
    transformation: &GeTransformation,
    part: Option<&GeTransformation>,
) -> Ge3DPoint {
    transformation.apply_point(offset(models, point, frame, part))
}

/// `EETagPointList::Scale` (0xe1814): the rotation rows scaled, the translation kept.
pub fn scale(t: &mut GeTransformation, s: f32) {
    for r in 0..3 {
        for c in 0..3 {
            t.m[r][c] = t.m[r][c] * s;
        }
    }
}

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

/// A new, empty store (the first load).
pub fn ee_gfx_tags_new() -> *mut EeGfxGraphicTags {
    Box::into_raw(Box::default())
}

/// The store freed after its lists' release (the last unload; NULL: nothing).
///
/// # Safety
/// `p` is NULL or a store of [`ee_gfx_tags_new`], not used again; its models are live.
pub unsafe fn ee_gfx_tags_free(p: *mut EeGfxGraphicTags) {
    if p.is_null() {
        return;
    }
    // SAFETY: the caller's contract
    let mut tags = unsafe { Box::from_raw(p) };
    tags.clear(&CacheModels(cache()));
}

/// `GetTagPoints`' lookup: the list of `kind` for `model` (NULL without one, without a model or without a store).
///
/// # Safety
/// `p` is NULL or a live store.
pub unsafe fn ee_gfx_tags_find(p: *const EeGfxGraphicTags, model: Option<ModelHandle>, kind: i32) -> *mut EeGfxTagList {
    let Some(model) = model.filter(|_| !p.is_null()) else {
        return std::ptr::null_mut();
    };
    // SAFETY: the caller's contract
    unsafe { (*p).find_ptr(model, kind) }
}

/// `EETagPoint::GetOffset(frame[, part])` (`part` NULL: none).
///
/// # Safety
/// `point` is a live point of a list; `part` NULL or valid; `out` valid.
pub unsafe fn ee_gfx_tag_offset(
    point: *const EeGfxTagPoint,
    frame: u32,
    part: *const GeTransformation,
    out: *mut Ge3DPoint,
) {
    // SAFETY: the caller's contract
    unsafe { *out = offset(&CacheModels(cache()), &*point, frame as usize, part.as_ref()) }
}

/// `EETagPoint::GetPoint(frame, transformation[, part])` (`part` NULL: none).
///
/// # Safety
/// As [`ee_gfx_tag_offset`]; `transformation` valid.
pub unsafe fn ee_gfx_tag_point(
    point: *const EeGfxTagPoint,
    frame: u32,
    transformation: *const GeTransformation,
    part: *const GeTransformation,
    out: *mut Ge3DPoint,
) {
    // SAFETY: the caller's contract
    unsafe { *out = point_at(&CacheModels(cache()), &*point, frame as usize, &*transformation, part.as_ref()) }
}

/// `EETagPointList::Scale(transformation, scale)`.
pub fn ee_gfx_tags_scale(t: &mut GeTransformation, s: f32) {
    scale(t, s)
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tests;
