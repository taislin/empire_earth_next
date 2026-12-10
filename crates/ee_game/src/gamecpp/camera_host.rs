//! The camera's C++ remainder (game core lane, round 10, lane D; was EECameraControl.cpp's `GetUnitPoint` and
//! `Update`'s tail, and EEAppCapture.cpp's CAMU record): the point a camera focuses on for a unit, the frame's
//! update (ee_game app camera.rs's over the camera's host) and its view, orthographic size, field of view, clipping
//! distances and mini map applied, and the TEST ONLY record of the camera's whole state at the update's start and
//! end. Each C++ call or member is a one-statement case of EECameraControl.cpp's `EECore10OpD7` ([`super::EeGameCpp`]'s
//! `Dk` ops).
//!
//! The camera runs on the UI thread (the tour exercises it; the app capture profile compares CAMU).
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_sim::app::capture_record::{self, Record};

use crate::app::camera::{self, EeAppCameraFields, EE_APP_CAMERA_UPDATE_DONE, EE_APP_CAMERA_UPDATE_ORTHO};

use super::{ptr, P};

/// The camera's field of view, 30 degrees in radians (was EECameraControl.cpp's `sCameraFieldOfView`, computed in
/// float as the C++ did).
const CAMERA_FIELD_OF_VIEW: f32 = 0.017453292f32 * 30.0f32;

fn fields(_: P) -> *mut EeAppCameraFields {
    super::camera_io::fields()
}

/// `GetUnitPoint`: a unit's model centre at its camera-focus height (scaled, at its location), else its tile's
/// centre just above the terrain.
pub fn ee_gamecpp_camera_unit_point(unit: *mut c_void, out: *mut c_void) {
    let u = unit as P;
    let cx = crate::gamecpp::records::complex_of(u);
    let point = if cx != 0 {
        let scale = super::physical_scale(cx);
        let (model, volumes) =
            super::records::with_unit(cx, |u| (u.physical_model.model as usize, u.physical_model.built_volumes));
        // the centre and frame 0's box: a built model's bounding volumes (the farm's ground), else the GE model's
        let (center, height) = match volumes {
            Some(v) => (v.center, v.bbox.height),
            None => (
                *super::records::at_head_mut::<Ge3DPoint>(
                    super::mod_ptr(model, ee_render::ge::modobj::EeGeModPtr::Center) as P,
                    0,
                ),
                super::records::at_head_mut::<ee_base::math::types::GeBoundingBox>(
                    super::mod_ptr(model, ee_render::ge::modobj::EeGeModPtr::BoundingBoxes) as P,
                    0,
                )
                .height,
            ),
        };
        let mut offset = center;
        offset.x = offset.x * scale;
        offset.y = offset.y * scale;
        offset.z = height
            * crate::gamecpp::records::stats(ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(u).mStats))
                .mCameraFocus
            * scale;
        let mut t = ee_base::math::types::GeTransformation::IDENTITY;
        crate::gamecpp::gameops_direct::cx_location(cx, &[ptr(&mut t)], &[]);
        t.apply_point(offset)
    } else {
        let x = (crate::gamecpp::records::rts(u).mTileX as i64) as i32 as f32 + 0.5;
        let y = 0.5 + (crate::gamecpp::records::rts(u).mTileY as i64) as i32 as f32;
        let z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32 + 0.3;
        Ge3DPoint::new(x, y, z)
    };
    // SAFETY: the caller's GE3DPoint
    *super::records::at_head_mut(out as usize, 0) = point;
}

/// `EEWorld::SetCameraTransformation`: the world's and the viewport's camera, unless a scenario camera move is
/// running: the transformation, its view line, yaw and pitch.
fn set_world_camera(view: &ee_base::math::types::GeTransformation) {
    let w = crate::gamecpp::records::g_rts();
    let manager = crate::gamecpp::records::g_fields().mScenarioManager as P;
    if let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(manager as u64) {
        if ee_sim::scenario::store::with_manager(mid, |mgr| mgr.fields.mIsMovingCamera).unwrap_or(false) {
            return;
        }
    }
    let direction = view.apply_vector(ee_base::math::types::GeVector { x: 0.0, y: 1.0, z: 0.0 });
    w.mTransformation = *view;
    w.mLine.start = Ge3DPoint::new(view.x(), view.y(), view.z());
    w.mLine.direction = direction;
    w.mCameraYaw = ee_base::math::um::um_arctan2(-direction.x, direction.y);
    w.mCameraPitch = ee_base::math::um::um_arccos(-direction.z) - 1.570_796_4_f32;
    ee_render::geval::viewport_ffi::ee_ge_viewport_set_camera(
        super::records::ref_mut(super::rast::game_viewport()),
        view,
    );
}

/// `Update`: the camera's frame (ee_game app camera.rs over the host, camera_io.rs); when it moved, the view to the
/// world and the viewport (the orthographic size, the field of view, the clipping distances) and the mini map's
/// view; CAMU before and after (TEST ONLY).
///
/// # Safety
/// `camera` is a live EECameraControl.
pub fn ee_gamecpp_camera_update(camera: *mut c_void, elapsed: f32) {
    let c = camera as P;
    ee_gamecpp_capture_camera(camera, 0, elapsed);
    let mut size = 0.0f32;
    let action = super::camera_io::with_camera(|f, h| camera::update(f, h, elapsed, &mut size));
    if action != EE_APP_CAMERA_UPDATE_DONE {
        let vp = super::records::ref_mut(super::rast::game_viewport());
        if action == EE_APP_CAMERA_UPDATE_ORTHO {
            // GERectangle(-size, -size, size, size): left, top, right, bottom
            let r = ee_base::math::types::GeRectangle { bottom: size, left: -size, right: size, top: -size };
            ee_render::geval::viewport_ffi::ee_ge_viewport_set_orthographic_rectangle(vp, &r);
        }
        set_world_camera(&super::records::ref_of(fields(c)).mView);
        ee_render::geval::viewport_ffi::ee_ge_viewport_set_field_of_view(vp, CAMERA_FIELD_OF_VIEW);
        super::camera_io::with_camera(|f, h| camera::set_clipping_distances(f, h));
        if crate::gamecpp::globals::have!(gMiniMap) {
            super::minimap::refresh_view(crate::gamecpp::globals::get!(gMiniMap) as *mut c_void);
        }
        super::globals::set!(gB529066, false);
        super::globals::set!(gCameraFollowing, false);
        super::globals::set!(gB529068, false);
    }
    ee_gamecpp_capture_camera(camera, 1, elapsed);
}

/// A plain value's floats, in order.
fn floats<T>(r: &mut Record, v: &T) {
    // SAFETY: T is a repr(C) value of f32s only
    let all = super::slice_from_raw(v as *const T as *const f32, std::mem::size_of::<T>() / 4);
    for &f in all {
        r.f32(f);
    }
}

/// The record's flags: changed, following unit B, locked.
pub fn camera_flags(c: &EeAppCameraFields) -> u32 {
    (c.mChanged as u32) | (c.mIsFollowingUnitB as u32) << 1 | (c.mLocked as u32) << 2
}

/// CAMU (TEST ONLY): the camera's whole state (the poses, the view, the target, the followed units' ids, the move's
/// numbers, the mode and flags, every key of the path) and the viewport's clipping distances, at each update's start
/// (phase 0, with its elapsed time) and end (1).
pub fn ee_gamecpp_capture_camera(camera: *mut c_void, phase: u32, elapsed: f32) {
    if !capture_record::active() {
        return;
    }
    let cam = camera as P;
    // SAFETY: the camera's record, copied
    let c = *super::records::at_head_mut::<EeAppCameraFields>(fields(cam) as usize, 0);
    let mut r = Record::new(u32::from_le_bytes(*b"CAMU"));
    r.u32(phase);
    r.f32(elapsed);
    floats(&mut r, &c.mQ014);
    floats(&mut r, &c.mQ024);
    floats(&mut r, &c.mStartOffset);
    floats(&mut r, &c.mStartFocus);
    floats(&mut r, &c.mQ04C);
    floats(&mut r, &c.mQ05C);
    floats(&mut r, &c.mEndOffset);
    floats(&mut r, &c.mEndFocus);
    floats(&mut r, &c.mView);
    floats(&mut r, &c.mTargetPoint);
    r.u32(crate::app::camera_ffi::ee_app_camera_unit(0));
    r.u32(crate::app::camera_ffi::ee_app_camera_unit(1));
    for f in [c.mFraction, c.mRate, c.mZoom, c.mWait, c.mWaited, c.mTurnYaw, c.mTurnPitch] {
        r.f32(f);
    }
    r.i32(c.mMode as i32);
    r.i32(c.mPathIndex as i32);
    r.u32(camera_flags(&c));
    let keys = super::camera_io::keys().clone();
    r.u32(keys.len() as u32);
    for k in keys {
        floats(&mut r, &k.mT00);
        floats(&mut r, &k.mT40);
        floats(&mut r, &k.mOffset);
        floats(&mut r, &k.mFocus);
        r.f32(k.mWait);
        r.f32(k.mRate);
        r.u32(k.mChanged as u32);
    }
    let vp = super::rast::game_viewport_ref();
    r.f32(vp.front_clipping_distance);
    r.f32(vp.rear_clipping_distance);
    r.commit();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::math::types::GeTransformation;

    #[test]
    fn the_floats_are_the_values_in_order() {
        let mut r = Record::new(0);
        floats(&mut r, &Ge3DPoint::new(1.0, 2.0, 3.0));
        assert_eq!(r.data.len(), 12);
        assert_eq!(&r.data[4..8], &2.0f32.to_le_bytes());
        let mut r = Record::new(0);
        floats(&mut r, &GeTransformation::IDENTITY);
        assert_eq!(r.data.len(), 64);
    }
}
