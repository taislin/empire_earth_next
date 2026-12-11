//! `EEGraphicObject` (`EEModel`) and `GEModel` helpers for the unit hosts (sim round 2).
//!
//! `ee_sim`'s unit hosts answer `EEGraphicObject` member reads and `GEModel` queries through these exports
//! instead of calling back into C++.

use std::ffi::c_void;

use ee_base::math::types::GeTransformation;
use ee_render::gfx::effect_reads::{self, layout as gfx, Gobj};
use ee_sim::geom::model_handle::ModelHandle;

use super::records::at_head_mut;
use super::P;

#[repr(C)]
struct StdVec<T> {
    first: *mut T,
    last: *mut T,
    _end: *mut T,
}

/// `EEGraphicObject::mModels[anim]`.
pub fn ee_units_gobj_model(gobj: u64, anim: usize) -> Option<ModelHandle> {
    Gobj(gobj as usize).model(anim)
}

/// `EEGraphicObject::mModel`.
pub fn ee_units_gobj_main_model(gobj: u64) -> Option<ModelHandle> {
    Gobj(gobj as usize).shared_model()
}

/// `EEGraphicObject::mSounds1[anim]` (`!second`) / `mSounds2[anim]` (`second`).
pub fn ee_units_gobj_sound(gobj: u64, second: bool, anim: usize) -> u64 {
    let off = if !second { gfx().gobj_sounds1 } else { gfx().gobj_sounds2 };
    let base = gobj as usize + off as usize + anim * core::mem::size_of::<usize>();
    *at_head_mut::<usize>(base as P, 0) as u64
}

/// `EEGraphicObject::mTagPoints[anim]`.
pub fn ee_units_gobj_tag_points(gobj: u64, anim: usize) -> u64 {
    let base = gobj as usize + gfx().gobj_tag_points as usize + anim * core::mem::size_of::<usize>();
    *at_head_mut::<usize>(base as P, 0) as u64
}

/// `EEGraphicObject::GetTagPoints(part, kind)`: `ee_gfx_tags_find(mTags, mModels[part], kind)`.
pub fn ee_units_gobj_find_tags(gobj: u64, part: u8, tag_type: i32) -> u64 {
    let tags = *at_head_mut::<*const ee_render::gfx::tags::EeGfxGraphicTags>(gobj as P, gfx().gobj_tags as usize);
    super::tags_find(tags, ee_units_gobj_model(gobj, part as usize), tag_type)
}

/// Reads an opaque `EeGfxTagList*` (op 0: len, op 1: point ptr at `index`).
pub fn ee_units_tag_op(op: u8, handle: u64, index: usize) -> (u64, usize) {
    if handle == 0 {
        return (0, 0);
    }
    match op {
        0 => (0, at_head_mut::<ee_render::gfx::tags::EeGfxTagList>(handle as P, 0).len()),
        1 => {
            let p = at_head_mut::<ee_render::gfx::tags::EeGfxTagList>(handle as P, 0)
                .points()
                .get(index)
                .map_or(0, |r| std::ptr::from_ref(r) as usize as u64);
            (p, 0)
        }
        _ => (0, 0),
    }
}

/// An opaque `EeGfxTagPoint*`'s model and index (`mModel`, `mIndex`; none for none).
pub fn tag_point_model(point: u64) -> Option<(ModelHandle, u32)> {
    if point == 0 {
        return None;
    }
    let tag = at_head_mut::<ee_render::gfx::tags::EeGfxTagPoint>(point as P, 0);
    Some((tag.model, tag.index))
}

/// An opaque `EeGfxTagPoint*`'s chain at `frame`: its model's internal transform, then each parent's up to the root
/// (the model's record: R4.5b step 6, not the model links).
pub fn tag_chain(point: u64, frame: u32) -> Vec<[[f32; 4]; 4]> {
    let Some((model, _)) = tag_point_model(point) else { return Vec::new() };
    effect_reads::model_info(Some(model)).chain_at(frame as usize).into_iter().map(|t| t.m).collect()
}

/// `EEGraphicObject::mTopPoint` (`top`) / `mDefaultPoint` (`!top`).
pub fn ee_units_gobj_point(gobj: u64, top: bool) -> [f32; 3] {
    let off = if top { gfx().gobj_top_point } else { gfx().gobj_default_point };
    *at_head_mut::<[f32; 3]>(gobj as P, off as usize)
}

/// `EEGraphicObject::mTurretParts.size()` (`which == 0`) / `mOrbitals.size()` (`which == 1`).
pub fn ee_units_gobj_vec_len(gobj: u64, which: i32) -> usize {
    let off = if which == 0 { gfx().gobj_turret_parts } else { gfx().gobj_orbitals };
    let v = at_head_mut::<StdVec<*mut c_void>>(gobj as P, off as usize);
    if v.first.is_null() {
        0
    } else {
        (v.last as usize - v.first as usize) / core::mem::size_of::<*mut c_void>()
    }
}

/// `EEGraphicObject::mTurretParts[idx]` position and/or transformation.
pub fn ee_units_gobj_turret_part(gobj: u64, idx: usize, pos: Option<&mut [f32; 3]>, xform: Option<&mut [[f32; 4]; 4]>) {
    use crate::preload_media::EeTurretPart;
    let v = at_head_mut::<StdVec<*mut EeTurretPart>>(gobj as P, gfx().gobj_turret_parts as usize);
    let elem = *at_head_mut::<P>(v.first as P, idx * core::mem::size_of::<*mut EeTurretPart>());
    let part = at_head_mut::<EeTurretPart>(elem, 0);
    if let Some(pos) = pos {
        *pos = [part.mPosition.x, part.mPosition.y, part.mPosition.z];
    }
    if let Some(xform) = xform {
        *xform = part.mTransformation.m;
    }
}

/// `GEModel::GetBoundingBox(frame).GetTopRightBack()`.
pub fn ee_units_gemod_box_top(model: Option<ModelHandle>, frame: u32) -> [f32; 3] {
    let top = effect_reads::model_box(model, frame as usize).top_right_back;
    [top.x, top.y, top.z]
}

/// `GEModel::GetBoundingBox(frame).Transform(t).GetTopRightBack().GetZ()`.
pub fn ee_units_gemod_box_transform_top_z(model: Option<ModelHandle>, frame: u32, t: &[[f32; 4]; 4]) -> f32 {
    let b = effect_reads::model_box(model, frame as usize);
    b.transform(&GeTransformation { m: *t }).top_right_back.z
}

/// `GEModel::GetInternalTransform(frame)`.
pub fn ee_units_gemod_internal_transform(model: Option<ModelHandle>, frame: u32) -> [[f32; 4]; 4] {
    effect_reads::model_info(model).internal(frame as usize).unwrap_or(GeTransformation::IDENTITY).m
}

/// `GEModel::GetFrameCount()`.
pub fn ee_units_gemod_frame_count(model: Option<ModelHandle>) -> u32 {
    effect_reads::model_info(model).frame_count()
}

/// `GEModel::GetTagPoint(idx, frame)`.
pub fn ee_units_gemod_tag_point(model: Option<ModelHandle>, idx_frame: [u32; 2]) -> [f32; 3] {
    let [idx, frame] = idx_frame;
    let pt = effect_reads::model_tag_point(model, idx as usize, frame as usize);
    [pt.x, pt.y, pt.z]
}
