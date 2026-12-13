//! `EEGraphicObject` (`EEModel`) and `GEModel` helpers for the unit hosts (sim round 2).
//!
//! `ee_sim`'s unit hosts answer `EEGraphicObject` member reads and `GEModel` queries through these exports
//! instead of calling back into C++.

use crate::preload_media;
use ee_base::math::types::GeTransformation;
use ee_render::gfx::effect_reads;
use ee_sim::geom::model_handle::ModelHandle;

use super::records::at_head_mut;
use super::P;

/// `EEGraphicObject::mModels[anim]`.
pub fn ee_units_gobj_model(gobj: u64, anim: usize) -> Option<ModelHandle> {
    preload_media::with_graphic(gobj as usize, |r| r.mModels.get(anim).copied().flatten())?
}

/// `EEGraphicObject::mModel`.
pub fn ee_units_gobj_main_model(gobj: u64) -> Option<ModelHandle> {
    preload_media::with_graphic(gobj as usize, |r| r.mModel)?
}

/// `EEGraphicObject::mSounds1[anim]` (`!second`) / `mSounds2[anim]` (`second`).
pub fn ee_units_gobj_sound(gobj: u64, second: bool, anim: usize) -> u64 {
    preload_media::graphic_sound(gobj as usize, second, anim) as u64
}

/// The weapon mounts for this animation.
pub fn ee_units_gobj_tag_points(gobj: u64, anim: usize) -> u64 {
    preload_media::with_graphic(gobj as usize, |r| {
        let list = r.mTags.as_ref()?.weapon(anim)?;
        Some(std::ptr::from_ref(list).expose_provenance() as u64)
    })
    .flatten()
    .unwrap_or_default()
}

/// `EEGraphicObject::GetTagPoints(part, kind)`.
pub fn ee_units_gobj_find_tags(gobj: u64, part: u8, tag_type: i32) -> u64 {
    preload_media::with_graphic(gobj as usize, |r| {
        let model = r.mModels.get(part as usize).copied().flatten()?;
        let list = r.mTags.as_ref()?.find(model, tag_type)?;
        Some(std::ptr::from_ref(list).expose_provenance() as u64)
    })
    .flatten()
    .unwrap_or_default()
}

/// Copy the model and tag index before any model cache lookup. The list owns its points.
pub fn tag_at(handle: u64, index: usize) -> Option<(ModelHandle, u32)> {
    if handle == 0 {
        return None;
    }
    let list = at_head_mut::<ee_render::gfx::tags::EeGfxTagList>(handle as P, 0);
    list.points().get(index).map(|point| (point.model, point.index))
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
    preload_media::with_graphic(gobj as usize, |r| {
        let point = if top { r.mTopPoint } else { r.mDefaultPoint };
        [point.x, point.y, point.z]
    })
    .unwrap_or_default()
}

/// Turret part count for zero, orbital count otherwise.
pub fn ee_units_gobj_vec_len(gobj: u64, which: i32) -> usize {
    preload_media::graphic_part_count(gobj as usize, which == 0)
}

/// `EEGraphicObject::mTurretParts[idx]` position and/or transformation.
pub fn ee_units_gobj_turret_part(gobj: u64, idx: usize, pos: Option<&mut [f32; 3]>, xform: Option<&mut [[f32; 4]; 4]>) {
    let Some(part) = preload_media::graphic_turret(gobj as usize, idx) else { return };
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
