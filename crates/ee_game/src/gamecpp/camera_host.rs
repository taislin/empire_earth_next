//! The camera's C++ remainder (game core lane, round 10, lane D; was EECameraControl.cpp's `GetUnitPoint` and
//! `Update`'s tail, and EEAppCapture.cpp's CAMU record): the point a camera focuses on for a unit, the frame's
//! update (ee_game app camera.rs's over the camera's host) and its view, orthographic size, field of view, clipping
//! distances and mini map applied, and the TEST ONLY record of the camera's whole state at the update's start and
//! end. Each C++ call or member is a one-statement case of EECameraControl.cpp's `EECore10OpD7` ([`super::EeGameCpp`]'s
//! `Dk` ops).
//!
//! The camera runs on the UI thread (the tour exercises it; the app capture profile compares CAMU).
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use super::camera_io::CameraIoHost;
use ee_sim::world::game_hooks::SharedWorld;

use ee_base::math::types::Ge3DPoint;
use ee_sim::app::capture_record::Record;

use crate::app::camera::{self, EeAppCameraFields, EE_APP_CAMERA_UPDATE_DONE, EE_APP_CAMERA_UPDATE_ORTHO};

use super::P;

/// The camera's field of view, 30 degrees in radians (was EECameraControl.cpp's `sCameraFieldOfView`, computed in
/// float as the C++ did).
const CAMERA_FIELD_OF_VIEW: f32 = 0.017453292f32 * 30.0f32;

// Neither the render model lookup nor the terrain query may retain the world borrow.
enum Focus {
    Tile(i32, i32),
    Model {
        model: Option<ee_sim::geom::model_handle::ModelHandle>,
        volumes: Option<ee_sim::world::unit::ModelVolumes>,
        scale: f32,
        focus: f32,
        location: ee_base::math::types::GeTransformation,
    },
}

fn read_focus(world: &ee_sim::World, unit: &ee_sim::world::unit::Unit) -> Option<Focus> {
    let Some(complex) = unit.unit.mComplexUnit.and_then(|id| world.units().get(id)) else {
        return Some(Focus::Tile(unit.rts.mTileX, unit.rts.mTileY));
    };
    let pm = &complex.physical_model;
    let stats = world.upgrade(ee_sim::ids::StatsHandle::opt_u64(unit.unit.mStats))?;
    Some(Focus::Model {
        model: pm.model,
        volumes: pm.built_volumes,
        scale: pm.scale,
        focus: stats.fields.mCameraFocus,
        location: pm.location,
    })
}

fn resolve_focus_point(focus: Option<Focus>) -> Ge3DPoint {
    match focus {
        None => Ge3DPoint::default(),
        Some(Focus::Tile(tx, ty)) => {
            let x = tx as f32 + 0.5;
            let y = 0.5 + ty as f32;
            let z = super::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32 + 0.3;
            Ge3DPoint::new(x, y, z)
        }
        Some(Focus::Model { model, volumes, scale, focus, location }) => {
            let (mut offset, height) = match volumes {
                Some(v) => (v.center, v.bbox.height),
                None => {
                    let info = ee_render::gfx::effect_reads::model_info(model);
                    (info.center, info.bounding_box(0).unwrap_or_default().height)
                }
            };
            offset.x *= scale;
            offset.y *= scale;
            offset.z = height * focus * scale;
            location.apply_point(offset)
        }
    }
}

/// `GetUnitPoint`: a unit's model centre at its camera-focus height (scaled, at its location), else its tile's
/// centre just above the terrain.
#[cfg(not(test))]
pub(super) fn unit_point(key: super::records::UnitKey) -> Ge3DPoint {
    resolve_focus_point(super::records::read_unit(key, read_focus))
}

pub(super) fn unit_point_in(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    key: super::records::UnitKey,
) -> Ge3DPoint {
    let focus = owner.inspect(|world| read_focus(world, key.resolve(world)?));
    resolve_focus_point(focus)
}

/// `EEWorld::SetCameraTransformation`: the world's and the viewport's camera, unless a scenario camera move is
/// running: the transformation, its view line, yaw and pitch.
fn set_world_camera(view: &ee_base::math::types::GeTransformation, vp: &mut ee_sim::geom::viewport::GeViewport) {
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
    ee_render::geval::viewport_ffi::ee_ge_viewport_set_camera(vp, view);
}

/// `Update`: the camera's frame (ee_game app camera.rs over the host, camera_io.rs); when it moved, the view to the
/// world and the viewport (the orthographic size, the field of view, the clipping distances) and the mini map's
/// view; CAMU before and after (TEST ONLY).
pub(crate) fn update(owner: &dyn ee_sim::world::game_hooks::GameWorld, session: &SharedWorld, elapsed: f32) {
    let targets = &session.camera;
    let mut host = CameraIoHost::new(owner, targets);
    capture(session, &host, 0, elapsed);
    let mut size = 0f32;
    let (action, view) = host.apply(|f, h| {
        let action = camera::update(f, h, elapsed, &mut size);
        (action, f.mView)
    });
    if action != EE_APP_CAMERA_UPDATE_DONE {
        let vp = super::records::ref_mut(super::rast::game_viewport());
        if action == EE_APP_CAMERA_UPDATE_ORTHO {
            // GERectangle(-size, -size, size, size): left, top, right, bottom
            let r = ee_base::math::types::GeRectangle { bottom: size, left: -size, right: size, top: -size };
            ee_render::geval::viewport_ffi::ee_ge_viewport_set_orthographic_rectangle(vp, &r);
        }
        set_world_camera(&view, vp);
        ee_render::geval::viewport_ffi::ee_ge_viewport_set_field_of_view(vp, CAMERA_FIELD_OF_VIEW);
        targets.set_projection(*vp, super::orthographic());
        host.apply(|f, h| camera::set_clipping_distances(f, h));
        if crate::rts::minimap::installed() {
            super::minimap::refresh_view();
        }
        super::globals::set!(gB529066, false);
        targets.set_following(false);
        super::globals::set!(gB529068, false);
    }
    capture(session, &host, 1, elapsed);
}

// CAMU stores points XYZ, quaternions XYZW and matrices row by row.
fn point(r: &mut Record, p: &Ge3DPoint) {
    r.f32(p.x);
    r.f32(p.y);
    r.f32(p.z);
}

fn quaternion(r: &mut Record, q: &ee_base::math::types::GeQuaternion) {
    for component in [q.x, q.y, q.z, q.w] {
        r.f32(component);
    }
}

fn matrix(r: &mut Record, value: &ee_base::math::types::GeTransformation) {
    for &component in value.m.iter().flatten() {
        r.f32(component);
    }
}

/// The record's flags: changed, following unit B, locked.
pub fn camera_flags(c: &EeAppCameraFields) -> u32 {
    (c.mChanged as u32) | (c.mIsFollowingUnitB as u32) << 1 | (c.mLocked as u32) << 2
}

/// The fixed CAMU header and pose precede the variable-length path.
fn camera_pose(session: &SharedWorld, c: &EeAppCameraFields, phase: u32, elapsed: f32) -> Record {
    let mut r = Record::for_recording(u32::from_le_bytes(*b"CAMU"), session.recording.clone());
    r.u32(phase);
    r.f32(elapsed);
    quaternion(&mut r, &c.mQ014);
    quaternion(&mut r, &c.mQ024);
    point(&mut r, &c.mStartOffset);
    point(&mut r, &c.mStartFocus);
    quaternion(&mut r, &c.mQ04C);
    quaternion(&mut r, &c.mQ05C);
    point(&mut r, &c.mEndOffset);
    point(&mut r, &c.mEndFocus);
    matrix(&mut r, &c.mView);
    point(&mut r, &c.mTargetPoint);
    r.u32(session.camera.unit(0));
    r.u32(session.camera.unit(1));
    for f in [c.mFraction, c.mRate, c.mZoom, c.mWait, c.mWaited, c.mTurnYaw, c.mTurnPitch] {
        r.f32(f);
    }
    r.i32(c.mMode as i32);
    r.i32(c.mPathIndex as i32);
    r.u32(camera_flags(c));
    r
}

/// CAMU (TEST ONLY): the camera's whole state (the poses, the view, the target, the followed units' ids, the move's
/// numbers, the mode and flags, every key of the path) and the viewport's clipping distances, at each update's start
/// (phase 0, with its elapsed time) and end (1).
fn capture(session: &SharedWorld, host: &CameraIoHost<'_>, phase: u32, elapsed: f32) {
    if !session.recording.active() {
        return;
    }
    let mut r = camera_pose(session, &host.snapshot(), phase, elapsed);
    let keys = super::camera_io::keys().clone();
    r.u32(keys.len() as u32);
    for k in keys {
        matrix(&mut r, &k.mT00);
        matrix(&mut r, &k.mT40);
        point(&mut r, &k.mOffset);
        point(&mut r, &k.mFocus);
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
    fn camu_uses_the_recording_sessions_targets_at_the_original_offsets() {
        let session = SharedWorld::default();
        let other = SharedWorld::default();
        let fields = EeAppCameraFields { mZoom: 0.75, mLocked: true, ..Default::default() };
        session.camera.set_unit(0, 11);
        session.camera.set_unit(1, 42);
        other.camera.set_unit(1, 57);
        let r = camera_pose(&session, &fields, 1, 0.5);
        assert_eq!(&r.tag.to_le_bytes(), b"CAMU");
        assert_eq!(r.data.len(), 244);
        assert_eq!(&r.data[..4], &1u32.to_le_bytes());
        assert_eq!(&r.data[4..8], &0.5f32.to_le_bytes());
        assert_eq!(&r.data[196..200], &11u32.to_le_bytes());
        assert_eq!(&r.data[200..204], &42u32.to_le_bytes());
        assert_eq!(&r.data[212..216], &0.75f32.to_le_bytes());
        assert_eq!(r.data[240] & 4, 4);
        let r = camera_pose(&other, &fields, 0, 0.5);
        assert_eq!(&r.data[200..204], &57u32.to_le_bytes());
    }

    #[test]
    fn the_floats_are_the_values_in_order() {
        let mut r = Record::default();
        point(&mut r, &Ge3DPoint::new(1.0, 2.0, 3.0));
        assert_eq!(r.data.len(), 12);
        assert_eq!(&r.data[4..8], &2.0f32.to_le_bytes());
        let mut r = Record::default();
        matrix(&mut r, &GeTransformation::IDENTITY);
        assert_eq!(r.data.len(), 64);
        let mut r = Record::default();
        quaternion(&mut r, &ee_base::math::types::GeQuaternion { x: -1., y: 2., z: 3., w: 4. });
        assert_eq!(r.data, [-1.0f32, 2., 3., 4.].map(f32::to_le_bytes).concat());
    }
}
