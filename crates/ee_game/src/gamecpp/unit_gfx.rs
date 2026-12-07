//! `EEGraphicObject` (`EEModel`) and `GEModel` helpers for the unit hosts (sim round 2).
//!
//! `ee_sim`'s unit hosts answer `EEGraphicObject` member reads and `GEModel` queries through these exports
//! instead of calling back into C++.

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};
use ee_render::ge::cppobj;
use ee_render::ge::modobj::{ee_ge_mod_get, ee_ge_mod_ptr, EeGeModPtr, EeGeModVal, EeGeModel};
use ee_render::gfx::effect_reads::layout as gfx;
use ee_render::gfx::tags::ee_gfx_tags_find;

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
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`, `anim < 14`.
pub unsafe fn ee_units_gobj_model(gobj: *const c_void, anim: usize) -> *mut c_void {
    // SAFETY: gobj_models offset from EeGfxLayout
    unsafe { *((gobj as usize + gfx().gobj_models as usize) as *const *mut c_void).add(anim) }
}

/// `EEGraphicObject::mModel`.
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`.
pub unsafe fn ee_units_gobj_main_model(gobj: *const c_void) -> *mut c_void {
    // SAFETY: gobj_model offset from EeGfxLayout
    unsafe { *((gobj as usize + gfx().gobj_model as usize) as *const *mut c_void) }
}

/// `EEGraphicObject::mSounds1[anim]` (`which == 0`) / `mSounds2[anim]` (`which != 0`).
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`, `anim < 14`.
pub unsafe fn ee_units_gobj_sound(gobj: *const c_void, which: i32, anim: usize) -> *mut c_void {
    let off = if which == 0 { gfx().gobj_sounds1 } else { gfx().gobj_sounds2 };
    // SAFETY: gobj_sounds1/2 offset from EeGfxLayout
    unsafe { *((gobj as usize + off as usize) as *const *mut c_void).add(anim) }
}

/// `EEGraphicObject::mTagPoints[anim]`.
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`, `anim < 14`.
pub unsafe fn ee_units_gobj_tag_points(gobj: *const c_void, anim: usize) -> *mut c_void {
    // SAFETY: gobj_tag_points offset from EeGfxLayout
    unsafe { *((gobj as usize + gfx().gobj_tag_points as usize) as *const *mut c_void).add(anim) }
}

/// `EEGraphicObject::GetTagPoints(part, kind)`: `ee_gfx_tags_find(mTags, mModels[part], kind)`.
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`, `part < 14`.
pub unsafe fn ee_units_gobj_find_tags(gobj: *const c_void, part: usize, kind: i32) -> *mut c_void {
    // SAFETY: gobj_tags and gobj_models offsets from EeGfxLayout
    unsafe {
        let tags =
            *((gobj as usize + gfx().gobj_tags as usize) as *const *const ee_render::gfx::tags::EeGfxGraphicTags);
        let model = ee_units_gobj_model(gobj, part);
        ee_gfx_tags_find(tags, model, kind).cast()
    }
}

/// Reads an opaque `EeGfxTagList*` (op 0: len, op 1: point ptr at `index`) or `EeGfxTagPoint*` (op 2: `(mModel, mIndex)`).
///
/// # Safety
/// `ptr` is null or points to a live `EeGfxTagList` (op 0/1) or `EeGfxTagPoint` (op 2).
pub unsafe fn ee_units_tag_op(op: i32, ptr: *const c_void, index: usize) -> (*mut c_void, usize) {
    if ptr.is_null() {
        return (std::ptr::null_mut(), 0);
    }
    // SAFETY: caller guarantees `ptr` is a live `EeGfxTagList` or `EeGfxTagPoint`
    unsafe {
        match op {
            0 => (std::ptr::null_mut(), (*(ptr.cast::<ee_render::gfx::tags::EeGfxTagList>())).len()),
            1 => {
                let p = (*(ptr.cast::<ee_render::gfx::tags::EeGfxTagList>()))
                    .points()
                    .get(index)
                    .map_or(std::ptr::null(), std::ptr::from_ref)
                    .cast_mut()
                    .cast();
                (p, 0)
            }
            2 => {
                let tag = &*(ptr.cast::<ee_render::gfx::tags::EeGfxTagPoint>());
                (tag.mModel, tag.mIndex as usize)
            }
            _ => (std::ptr::null_mut(), 0),
        }
    }
}

/// `EEGraphicObject::mTopPoint` (`top`) / `mDefaultPoint` (`!top`).
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`, `out` is writable.
pub unsafe fn ee_units_gobj_point(gobj: *const c_void, top: bool, out: *mut [f32; 3]) {
    let off = if top { gfx().gobj_top_point } else { gfx().gobj_default_point };
    // SAFETY: gobj_top_point/gobj_default_point offset from EeGfxLayout
    unsafe { *out = *((gobj as usize + off as usize) as *const [f32; 3]) }
}

/// `EEGraphicObject::mTurretParts.size()` (`which == 0`) / `mOrbitals.size()` (`which == 1`).
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`.
pub unsafe fn ee_units_gobj_vec_len(gobj: *const c_void, which: i32) -> usize {
    let off = if which == 0 { gfx().gobj_turret_parts } else { gfx().gobj_orbitals };
    // SAFETY: MSVC std::vector<T*> layout {first, last, end}
    unsafe {
        let v = &*((gobj as usize + off as usize) as *const StdVec<*mut c_void>);
        if v.first.is_null() {
            0
        } else {
            v.last.offset_from(v.first) as usize
        }
    }
}

/// `EEGraphicObject::mTurretParts[idx]` position and/or transformation.
///
/// # Safety
/// `gobj` is a live `EEGraphicObject*`, `idx < mTurretParts.size()`.
pub unsafe fn ee_units_gobj_turret_part(
    gobj: *const c_void,
    idx: usize,
    pos: *mut [f32; 3],
    xform: *mut [[f32; 4]; 4],
) {
    // SAFETY: live turret part vector and element
    unsafe {
        let v = &*((gobj as usize + gfx().gobj_turret_parts as usize) as *const StdVec<*mut EeTurretPart>);
        let part = &**v.first.add(idx);
        if !pos.is_null() {
            *pos = part.position;
        }
        if !xform.is_null() {
            *xform = part.transformation;
        }
    }
}

/// `GEModel::GetBoundingBox(frame).GetTopRightBack()`.
///
/// # Safety
/// `model` is a live `GEModel*`, `out` is writable.
pub unsafe fn ee_units_gemod_box_top(model: *const c_void, frame: u32, out: *mut [f32; 3]) {
    // SAFETY: live GEModel and its bounding boxes
    unsafe {
        let r = cppobj::counted::<EeGeModel>(model as usize);
        let boxes = ee_ge_mod_ptr(r, EeGeModPtr::BoundingBoxes) as *const GeBoundingBox;
        let top = (*boxes.add(frame as usize)).top_right_back;
        *out = [top.x, top.y, top.z];
    }
}

/// `GEModel::GetBoundingBox(frame).Transform(t).GetTopRightBack().GetZ()`.
///
/// # Safety
/// `model` is a live `GEModel*`, `t` is a valid 4x4 transformation.
pub unsafe fn ee_units_gemod_box_transform_top_z(model: *const c_void, frame: u32, t: *const [[f32; 4]; 4]) -> f32 {
    // SAFETY: live GEModel and its bounding boxes
    unsafe {
        let r = cppobj::counted::<EeGeModel>(model as usize);
        let boxes = ee_ge_mod_ptr(r, EeGeModPtr::BoundingBoxes) as *const GeBoundingBox;
        let b = &*boxes.add(frame as usize);
        b.transform(&GeTransformation { m: *t }).top_right_back.z
    }
}

/// `GEModel::GetInternalTransform(frame)`.
///
/// # Safety
/// `model` is a live `GEModel*`, `out` is writable.
pub unsafe fn ee_units_gemod_internal_transform(model: *const c_void, frame: u32, out: *mut [[f32; 4]; 4]) {
    // SAFETY: live GEModel and its internal transforms
    unsafe {
        let r = cppobj::counted::<EeGeModel>(model as usize);
        let xs = ee_ge_mod_ptr(r, EeGeModPtr::InternalTransforms) as *const [[f32; 4]; 4];
        *out = *xs.add(frame as usize);
    }
}

/// `GEModel::GetParentModel()`.
///
/// # Safety
/// `model` is a live `GEModel*`.
pub unsafe fn ee_units_gemod_parent(model: *const c_void) -> *mut c_void {
    // SAFETY: live GEModel
    unsafe {
        let r = cppobj::counted::<EeGeModel>(model as usize);
        ee_ge_mod_get(r, EeGeModVal::Parent) as usize as *mut c_void
    }
}

/// `GEModel::GetFrameCount()`.
///
/// # Safety
/// `model` is a live `GEModel*`.
pub unsafe fn ee_units_gemod_frame_count(model: *const c_void) -> u32 {
    // SAFETY: live GEModel
    unsafe {
        let r = cppobj::counted::<EeGeModel>(model as usize);
        ee_ge_mod_get(r, EeGeModVal::FrameCount) as u32
    }
}

/// `GEModel::GetTagPoint(idx, frame)`.
///
/// # Safety
/// `model` is a live `GEModel*`, `out` is writable.
pub unsafe fn ee_units_gemod_tag_point(model: *const c_void, idx: u32, frame: u32, out: *mut [f32; 3]) {
    // SAFETY: live GEModel and its frame tag points
    unsafe {
        let r = cppobj::counted::<EeGeModel>(model as usize);
        let frames = ee_ge_mod_ptr(r, EeGeModPtr::FrameTagPoints) as *const *const Ge3DPoint;
        let pt = *(*frames.add(frame as usize)).add(idx as usize);
        *out = [pt.x, pt.y, pt.z];
    }
}
