//! `EEGraphicObject` (`EEModel`) and `GEModel` helpers for the unit hosts (sim round 2).
//!
//! `ee_sim`'s unit hosts answer `EEGraphicObject` member reads and `GEModel` queries through these exports
//! instead of calling back into C++.

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};
use ee_render::ge::modobj::{EeGeModPtr, EeGeModVal};
use ee_render::gfx::effect_reads::layout as gfx;

use super::records::at_head_mut;
use super::P;

#[repr(C)]
struct StdVec<T> {
    first: *mut T,
    last: *mut T,
    _end: *mut T,
}

#[repr(C)]
struct EeTurretPart {
    position: [f32; 3],
    transformation: [[f32; 4]; 4],
    _model: *mut c_void,
}

/// `EEGraphicObject::mModels[anim]`.
pub fn ee_units_gobj_model(gobj: u64, anim: usize) -> u64 {
    let base = gobj as usize + gfx().gobj_models as usize + anim * core::mem::size_of::<usize>();
    *at_head_mut::<usize>(base as P, 0) as u64
}

/// `EEGraphicObject::mModel`.
pub fn ee_units_gobj_main_model(gobj: u64) -> u64 {
    *at_head_mut::<usize>(gobj as P, gfx().gobj_model as usize) as u64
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
    let model = core::ptr::with_exposed_provenance_mut(ee_units_gobj_model(gobj, part as usize) as usize);
    // SAFETY: live `EeGfxGraphicTags` and `GEModel`
    super::tags_find(tags, model, tag_type)
}

/// Reads an opaque `EeGfxTagList*` (op 0: len, op 1: point ptr at `index`) or `EeGfxTagPoint*` (op 2: `(mModel, mIndex)`).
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
        2 => {
            let tag = at_head_mut::<ee_render::gfx::tags::EeGfxTagPoint>(handle as P, 0);
            (tag.mModel as usize as u64, tag.mIndex as usize)
        }
        _ => (0, 0),
    }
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
    let v = at_head_mut::<StdVec<*mut EeTurretPart>>(gobj as P, gfx().gobj_turret_parts as usize);
    let elem = *at_head_mut::<P>(v.first as P, idx * core::mem::size_of::<*mut EeTurretPart>());
    let part = at_head_mut::<EeTurretPart>(elem, 0);
    if let Some(pos) = pos {
        *pos = part.position;
    }
    if let Some(xform) = xform {
        *xform = part.transformation;
    }
}

/// `GEModel::GetBoundingBox(frame).GetTopRightBack()`.
pub fn ee_units_gemod_box_top(model: u64, frame: u32) -> [f32; 3] {
    let boxes = super::mod_ptr(model as usize, EeGeModPtr::BoundingBoxes) as P;
    let top =
        at_head_mut::<GeBoundingBox>(boxes, frame as usize * core::mem::size_of::<GeBoundingBox>()).top_right_back;
    [top.x, top.y, top.z]
}

/// `GEModel::GetBoundingBox(frame).Transform(t).GetTopRightBack().GetZ()`.
pub fn ee_units_gemod_box_transform_top_z(model: u64, frame: u32, t: &[[f32; 4]; 4]) -> f32 {
    let boxes = super::mod_ptr(model as usize, EeGeModPtr::BoundingBoxes) as P;
    let b = at_head_mut::<GeBoundingBox>(boxes, frame as usize * core::mem::size_of::<GeBoundingBox>());
    b.transform(&GeTransformation { m: *t }).top_right_back.z
}

/// `GEModel::GetInternalTransform(frame)`.
pub fn ee_units_gemod_internal_transform(model: u64, frame: u32) -> [[f32; 4]; 4] {
    let xs = super::mod_ptr(model as usize, EeGeModPtr::InternalTransforms) as P;
    *at_head_mut::<[[f32; 4]; 4]>(xs, frame as usize * core::mem::size_of::<[[f32; 4]; 4]>())
}

/// `GEModel::GetParentModel()`.
pub fn ee_units_gemod_parent(model: u64) -> u64 {
    super::mod_get(model as usize, EeGeModVal::Parent) as u64
}

/// `GEModel::GetFrameCount()`.
pub fn ee_units_gemod_frame_count(model: u64) -> u32 {
    super::mod_get(model as usize, EeGeModVal::FrameCount) as u32
}

/// `GEModel::GetTagPoint(idx, frame)`.
pub fn ee_units_gemod_tag_point(model: u64, idx_frame: [u32; 2]) -> [f32; 3] {
    let [idx, frame] = idx_frame;
    let frames = super::mod_ptr(model as usize, EeGeModPtr::FrameTagPoints) as P;
    let frame_pts = *at_head_mut::<P>(frames, frame as usize * core::mem::size_of::<P>());
    let pt = *at_head_mut::<Ge3DPoint>(frame_pts, idx as usize * core::mem::size_of::<Ge3DPoint>());
    [pt.x, pt.y, pt.z]
}
