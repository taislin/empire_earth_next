//! The camera's host (game core lane, round 11, lane B; was EECameraControl.cpp's `EECameraHost`, `EECameraUnit`
//! and `AddKey`): ee_game app camera_ffi.rs's callback answered in Rust, each C++ call or member a one-statement
//! case of EECameraControl.cpp's `EECore10OpD7` ([`super::EeGameCpp`]'s `Ec` and `Dk` ops). The context is the
//! camera; a unit is resolved from its id each call (NULL for none or one that no longer resolves).
//!
//! The camera runs on the UI thread and the physics thread's update (the tour draws it; the app capture profile
//! compares CAMU).
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation};
use ee_render::gfx::camera::EeGfxEdgePlanes;

use crate::app::camera::{
    self, CameraHost, EeAppCameraFields, EeAppCameraKey, EeAppCameraMove, EE_APP_CAMERA_ALIVE, EE_APP_CAMERA_CINEMATIC,
    EE_APP_CAMERA_EXISTS, EE_APP_CAMERA_FAR_REAR, EE_APP_CAMERA_FREE, EE_APP_CAMERA_HAS_MAP, EE_APP_CAMERA_NO_UNIT,
    EE_APP_CAMERA_ON_MAP, EE_APP_CAMERA_ORTHOGRAPHIC, EE_APP_CAMERA_UNIT_A, EE_APP_CAMERA_UNIT_B,
};
use crate::app::camera_ffi::{ee_app_camera_unit, set_unit};

use super::camera_host::ee_gamecpp_camera_unit_point;
use super::{h, hd, ptr, O, P};

/// The tile coordinate of a unit off the map.
const OFF_MAP: i32 = -10000;

/// The world's camera (the one `EECameraControl`, gWorld's): the object (the host's context) and its record.
static CAMERA: AtomicUsize = AtomicUsize::new(0);
static FIELDS: AtomicUsize = AtomicUsize::new(0);
/// `EECameraControl()`: the plain members' defaults, no followed unit; the camera is the world's from here on.
///
/// # Safety
/// `camera` is the EECameraControl being constructed and `rec` its record.
pub unsafe fn ee_gamecpp_camera_new(camera: *mut c_void, rec: *mut EeAppCameraFields) {
    // SAFETY: the caller's record
    unsafe { *rec = EeAppCameraFields::default() };
    CAMERA.store(camera as usize, Ordering::Relaxed);
    FIELDS.store(rec as usize, Ordering::Relaxed);
    set_unit(EE_APP_CAMERA_UNIT_A, EE_APP_CAMERA_NO_UNIT);
    set_unit(EE_APP_CAMERA_UNIT_B, EE_APP_CAMERA_NO_UNIT);
    ee_sim::scenario::world_views::register_camera(scenario_camera);
}

/// Copies the world's camera record in, runs `body` with [`CameraIoHost`], and copies it back.
pub(crate) fn with_camera<R>(body: impl FnOnce(&mut EeAppCameraFields, &mut CameraIoHost) -> R) -> R {
    let mut c = *fields_mut();
    let r = body(&mut c, &mut CameraIoHost);
    *fields_mut() = c;
    r
}

/// The scenario's camera statements (ee_sim scenario world_views.rs `EE_SCENARIO_CAMERA_*`), on the world's camera.
fn scenario_camera(op: u32, a: i64) -> i64 {
    use ee_sim::scenario::world_views::*;
    match op {
        EE_SCENARIO_CAMERA_RESET_PATH => reset_path(),
        EE_SCENARIO_CAMERA_CLEAR_A => clear_unit_a(),
        EE_SCENARIO_CAMERA_CLEAR_B => clear_unit_b(),
        EE_SCENARIO_CAMERA_TURN_RESET => fields_mut().mTurnYaw = 0.0,
        EE_SCENARIO_CAMERA_SET_MODE => set_mode(a as i32),
        EE_SCENARIO_CAMERA_SET_CHANGED => set_changed(),
        // SAFETY (the eight): `a` the caller's live point or transformation; the world's camera's record
        EE_SCENARIO_CAMERA_SET_OFFSET => {
            let pt = unsafe { *(core::ptr::with_exposed_provenance::<Ge3DPoint>(a as usize)) };
            with_camera(|c, h| camera::set_offset(c, h, pt, true));
        }
        EE_SCENARIO_CAMERA_SET_LOCATION => {
            set_location(core::ptr::with_exposed_provenance::<Ge3DPoint>(a as usize), true, false)
        }
        EE_SCENARIO_CAMERA_SET_VIEW_TURN => {
            let t = unsafe { *(core::ptr::with_exposed_provenance::<GeTransformation>(a as usize)) };
            set_view_turn(&t, true);
        }
        EE_SCENARIO_CAMERA_SET_OFFSET_TURN => {
            let t = unsafe { *(core::ptr::with_exposed_provenance::<GeTransformation>(a as usize)) };
            set_offset_turn(&t, true);
        }
        EE_SCENARIO_CAMERA_GET_OFFSET => {
            let f = fields_mut();
            // SAFETY: caller's output point
            unsafe {
                *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a as usize)) = camera::offset(f, f.mFraction);
            }
        }
        EE_SCENARIO_CAMERA_GET_LOCATION => {
            let f = fields_mut();
            // SAFETY: caller's output point
            unsafe {
                *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a as usize)) = camera::location(f, f.mFraction);
            }
        }
        EE_SCENARIO_CAMERA_GET_VIEW_TURN => {
            let f = fields_mut();
            // SAFETY: caller's output transformation
            unsafe {
                *(core::ptr::with_exposed_provenance_mut::<GeTransformation>(a as usize)) =
                    camera::view_turn(f, f.mFraction);
            }
        }
        EE_SCENARIO_CAMERA_GET_OFFSET_TURN => {
            let f = fields_mut();
            // SAFETY: caller's output transformation
            unsafe {
                *(core::ptr::with_exposed_provenance_mut::<GeTransformation>(a as usize)) =
                    camera::offset_turn(f, f.mFraction);
            }
        }
        EE_SCENARIO_CAMERA_UPDATE => update(0.0),
        EE_SCENARIO_CAMERA_MODE => return fields_mut().mMode as i64,
        EE_SCENARIO_CAMERA_ZOOM => return zoom().to_bits() as i64,
        EE_SCENARIO_CAMERA_SET_ZOOM => set_zoom(f32::from_bits(a as u32)),
        EE_SCENARIO_CAMERA_KEYS => return keys().len() as i64,
        EE_SCENARIO_CAMERA_PATH_INDEX => return fields_mut().mPathIndex as i64,
        _ => {}
    }
    0
}

/// The world's camera's record.
pub(crate) fn fields() -> *mut EeAppCameraFields {
    FIELDS.load(Ordering::Relaxed) as *mut EeAppCameraFields
}

fn fields_mut<'a>() -> &'a mut EeAppCameraFields {
    // SAFETY: the world's live camera record
    unsafe { &mut *fields() }
}

fn cam() -> *mut c_void {
    CAMERA.load(Ordering::Relaxed) as *mut c_void
}

/// The followed unit in `slot` (`mUnitA.Get()`): NULL for none or one that no longer resolves.
pub fn unit(slot: u32) -> P {
    crate::rts::units::ee_rts_unit_resolve(ee_app_camera_unit(slot)) as P
}

/// The camera's followed unit's handle in `slot`: its saved id, or none.
fn slot_unit(slot: u32) -> u32 {
    if unit(slot) != 0 {
        ee_app_camera_unit(slot)
    } else {
        EE_APP_CAMERA_NO_UNIT
    }
}

// ---- the world's camera by path (were the hosts' `gWorld.mCameraControl.X()` cases)

/// `ClearUnitA`.
pub fn clear_unit_a() {
    camera::clear_unit_a(&mut CameraIoHost);
}

/// `ClearUnitB`.
pub fn clear_unit_b() {
    with_camera(camera::clear_unit_b);
}

/// `ResetPath`.
pub fn reset_path() {
    with_camera(camera::reset_path);
}

/// `StartPath`.
pub fn start_path() {
    with_camera(camera::start_path);
}

/// `MoveTo`.
pub fn move_to(m: &EeAppCameraMove) {
    with_camera(|c, h| camera::move_to(c, h, m));
}

/// `SetViewTurn`.
pub fn set_view_turn(t: &GeTransformation, immediate: bool) {
    with_camera(|c, h| camera::set_view_turn(c, h, t, immediate));
}

/// `SetOffsetTurn`.
pub fn set_offset_turn(t: &GeTransformation, immediate: bool) {
    with_camera(|c, h| camera::set_offset_turn(c, h, t, immediate));
}

/// `GetUnitTurn(unit, out)`: the offset turn that looks at the unit of handle id `id` (EE_APP_CAMERA_NO_UNIT: none).
pub fn unit_turn(id: u32, out: *mut GeTransformation) {
    let t = with_camera(|c, h| camera::unit_turn(c, h, id));
    // SAFETY: caller's output transformation
    unsafe { *out = t };
}

/// `SetChanged`.
pub fn set_changed() {
    camera::set_changed(fields_mut());
}

/// `GetZoom`.
pub fn zoom() -> f32 {
    fields_mut().mZoom
}

/// `SetZoom` (`ResetZoom` is `set_zoom(1.0)`).
pub fn set_zoom(zoom: f32) {
    with_camera(|c, h| camera::set_zoom(c, h, zoom));
}

/// `SetMode`.
pub fn set_mode(mode: i32) {
    with_camera(|c, h| camera::set_mode(c, h, mode));
}

/// `Revolve(GE3DPoint(yaw, pitch, 0))`.
pub fn revolve(yaw: f32, pitch: f32) {
    with_camera(|c, h| camera::revolve(c, h, yaw, pitch));
}

/// `Rotate(GE3DPoint(yaw, pitch, 0))`.
pub fn rotate(yaw: f32, pitch: f32) {
    with_camera(|c, h| camera::rotate(c, h, yaw, pitch));
}

/// `Scroll`.
pub fn scroll(dx: f32, dy: f32) {
    with_camera(|c, h| camera::scroll(c, h, dx, dy));
}

/// `Update`.
pub fn update(elapsed: f32) {
    unsafe { super::camera_host::ee_gamecpp_camera_update(cam(), elapsed) }
}

/// `GetLocation(mFraction, out)`.
pub fn location() -> Ge3DPoint {
    let f = fields_mut();
    camera::location(f, f.mFraction)
}

/// `SetLocation`.
pub fn set_location(location: *const Ge3DPoint, immediate: bool, follow_terrain: bool) {
    // SAFETY: caller's point
    let pt = unsafe { *location };
    with_camera(|c, h| camera::set_location(c, h, pt, immediate, follow_terrain));
}

/// `EECameraID`: a unit's handle id, or none.
fn unit_id(unit: P) -> u32 {
    if unit != 0 {
        crate::gamecpp::records::with_unit(unit, |u| u.rts.mUnitID as u32)
    } else {
        EE_APP_CAMERA_NO_UNIT
    }
}

/// `Follow(unit, flag, duration, turn yaw, turn pitch)` (an EEUnit, or none).
pub fn follow(unit: P, flag: bool, duration: f32, yaw: f32, pitch: f32) {
    let id = unit_id(unit);
    with_camera(|c, h| camera::follow(c, h, id, flag, duration, yaw, pitch));
}

/// `Follow(unit, mIsFollowingUnitB, 1, mTurnYaw, mTurnPitch)`: the swapped unit's successor (an EEUnit, or none).
pub fn follow_swapped(unit: P) {
    let c = *fields_mut();
    follow(unit, c.mIsFollowingUnitB, 1.0, c.mTurnYaw, c.mTurnPitch);
}

// ---- the screens' camera calls (were EEScreens.cpp's, EEUIFMainGame.cpp's and EEUserInterface.cpp's shims)

/// `SetChanged`.
pub fn ee_screenscpp_camera_set_changed() {
    set_changed();
}

/// `SetLocation((x, y, z), flag1, flag2)`.
pub fn ee_screenscpp_camera_set_location(x: f32, y: f32, z: f32, immediate: bool, follow_terrain: bool) {
    set_location(&Ge3DPoint::new(x, y, z), immediate, follow_terrain);
}

/// `Follow(unit, follow, 1, 0, 0)`.
pub fn ee_screenscpp_camera_follow(unit: usize, flag: bool) {
    follow(unit, flag, 1.0, 0.0, 0.0);
}

/// `ClearUnitA`.
pub fn ee_screenscpp_camera_clear_unit_a() {
    clear_unit_a();
}

/// `ClearUnitB`.
pub fn ee_screenscpp_camera_clear_unit_b() {
    clear_unit_b();
}

/// `Update(seconds)`.
pub fn ee_screenscpp_camera_update(seconds: f32) {
    update(seconds);
}

/// A unit's state bits (`EE_APP_CAMERA_EXISTS`, `_ALIVE`, `_ON_MAP`): 0 for none.
pub fn unit_state(exists: bool, hit_points: i32, tile_x: i32, tile_y: i32) -> u32 {
    if !exists {
        return 0;
    }
    EE_APP_CAMERA_EXISTS
        | if hit_points > 0 { EE_APP_CAMERA_ALIVE } else { 0 }
        | if tile_x != OFF_MAP && tile_y != OFF_MAP { EE_APP_CAMERA_ON_MAP } else { 0 }
}

/// The world's switches as the camera's flag bits.
pub fn switches(free: bool, far_rear: bool, cinematic: bool, orthographic: bool, has_map: bool) -> u32 {
    [
        (free, EE_APP_CAMERA_FREE),
        (far_rear, EE_APP_CAMERA_FAR_REAR),
        (cinematic, EE_APP_CAMERA_CINEMATIC),
        (orthographic, EE_APP_CAMERA_ORTHOGRAPHIC),
        (has_map, EE_APP_CAMERA_HAS_MAP),
    ]
    .iter()
    .fold(0, |bits, &(on, bit)| if on { bits | bit } else { bits })
}

fn on(op: O) -> bool {
    h(op, 0, &[]) != 0
}

/// Direct Rust [`CameraHost`] implementation for the world's `EECameraControl`.
pub(crate) struct CameraIoHost;

impl CameraHost for CameraIoHost {
    fn unit(&mut self, slot: u32) -> u32 {
        slot_unit(slot)
    }
    fn set_unit(&mut self, slot: u32, id: u32) {
        set_unit(slot, id);
    }
    fn reference(&mut self, id: u32) {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        crate::gamecpp::unit_reference(unit);
    }
    fn dereference(&mut self, id: u32) {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        crate::gamecpp::unit_dereference(unit);
    }
    fn unit_state(&mut self, id: u32) -> u32 {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        if unit == 0 {
            0
        } else {
            let (hp, tx, ty) = crate::gamecpp::records::with_unit(unit, |u| {
                (u.unit.mHitPoints as i32, u.rts.mTileX as i32, u.rts.mTileY as i32)
            });
            unit_state(true, hp, tx, ty)
        }
    }
    fn container(&mut self, id: u32) -> u32 {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        if unit == 0 {
            return id;
        }
        crate::gamecpp::records::with_units(|units| {
            let cx_id = units.get_by_handle(unit as u64)?.unit.mComplexUnit?;
            let cont_id = units.get(cx_id)?.complex.mContainer?;
            Some(units.get(cont_id)?.rts.mUnitID)
        })
        .unwrap_or(id)
    }
    fn unit_point(&mut self, id: u32) -> Ge3DPoint {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        let mut point = Ge3DPoint::default();
        ee_gamecpp_camera_unit_point(unit as *mut c_void, ptr(&mut point) as usize as *mut c_void);
        point
    }
    fn unit_location(&mut self, id: u32) -> Option<GeTransformation> {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        let (complex, cls) = if unit != 0 {
            crate::gamecpp::records::with_units(|units| {
                units.get_by_handle(unit as u64).map_or((0, 0), |u| {
                    (
                        units.handle_of_opt(u.unit.mComplexUnit) as P,
                        crate::gamecpp::records::class_handle(u.unit.mUnitClass),
                    )
                })
            })
        } else {
            (0, 0)
        };
        let ok = complex != 0 && (crate::gamecpp::records::uc(cls).mFacesCamera as i64) == 0;
        if ok {
            let mut t = GeTransformation::IDENTITY;
            crate::gamecpp::gameops_direct::cx_location(complex, &[ptr(&mut t)], &[]);
            Some(t)
        } else {
            None
        }
    }
    fn follow_rate(&mut self, id: u32) -> Option<f32> {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        let complex = crate::gamecpp::records::complex_of(unit);
        if complex != 0 && !super::records::g_fields().mInCinematic {
            let vel = crate::gamecpp::records::with_unit(complex, |u| u.complex.mVelocity);
            Some(vel * super::records::g_rts().mGameSpeed)
        } else {
            None
        }
    }
    fn hidden(&mut self, id: u32) -> bool {
        let unit = crate::rts::units::ee_rts_unit_resolve(id) as P;
        unit != 0
            && crate::gamecpp::gameops_direct::un_player(unit, &[], &[]) as usize
                != crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize
            // SAFETY: EECombatIsSeenBy(unit, the current player, true) over the live unit
            && !{
                ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(
                    unit as u64,
                    crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as u64,
                    true,
                )
            }
    }
    fn key_count(&mut self) -> usize {
        keys().len()
    }
    fn key(&mut self, index: usize) -> EeAppCameraKey {
        keys().get(index).copied().unwrap_or_default()
    }
    fn clear_keys(&mut self) {
        keys().clear();
    }
    fn flags(&mut self) -> u32 {
        switches(
            crate::gamecpp::globals::get!(gFreeCamera),
            super::records::settings().mB5C6, // gFarRearClipping
            super::records::g_fields().mInCinematic,
            on(O::RoOrthographic),
            !super::records::g_rts().mMap.is_null(),
        )
    }
    fn world_transformation(&mut self) -> GeTransformation {
        super::records::g_rts().mTransformation
    }
    fn world_camera_yaw(&mut self) -> f32 {
        super::records::g_rts().mCameraYaw
    }
    fn valid_tile(&mut self, x: f32, y: f32) -> bool {
        mesh_valid(x, y, true)
    }
    fn valid_point(&mut self, x: f32, y: f32) -> bool {
        mesh_valid(x, y, false)
    }
    fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
        crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32
    }
    fn edge_planes(&mut self) -> EeGfxEdgePlanes {
        let mesh = super::rast::world_mesh();
        // SAFETY: the world's live terrain mesh; its four edge planes (GetFrontPlane .. GetRightPlane)
        unsafe {
            EeGfxEdgePlanes {
                front: *ee_render::ge::tmobj::ee_ge_tm_plane(mesh, 0),
                back: *ee_render::ge::tmobj::ee_ge_tm_plane(mesh, 1),
                left: *ee_render::ge::tmobj::ee_ge_tm_plane(mesh, 2),
                right: *ee_render::ge::tmobj::ee_ge_tm_plane(mesh, 3),
            }
        }
    }
    fn screen_line(&mut self, x: f32, y: f32) -> Ge3DLine {
        let mut line = Ge3DLine::default();
        super::map::ee_gamecpp_map_screen_line(&ee_base::math::types::Ge2DPoint { x, y }, &mut line);
        line
    }
    fn location_on_line(&mut self, line: &Ge3DLine) -> Option<Ge3DPoint> {
        let mut point = Ge3DPoint::default();
        let hit = !super::map_more::ee_gamecpp_map_location_on_line(
            super::records::g_rts().mMap.cast(),
            line,
            &mut point,
            true,
        )
        .is_null();
        hit.then_some(point)
    }
    fn viewport(&mut self) -> (f32, f32, f32) {
        let x = hd(O::MpViewXCenter, 0, &[], &[]);
        let y = hd(O::MpViewYCenter, 0, &[], &[]);
        // SAFETY: the game's viewport (Rust's storage, for the program's life)
        let z = unsafe { (*super::rast::game_viewport()).half_height };
        (x, y, z)
    }
    fn viewport_camera(&mut self) -> Ge3DPoint {
        // SAFETY: as above (the camera's translation: GETransformation's GetX, GetY, GetZ)
        let camera = unsafe { (*super::rast::game_viewport()).camera.m };
        Ge3DPoint::new(camera[0][3], camera[1][3], camera[2][3])
    }
    fn front_clipping(&mut self) -> f32 {
        hd(O::MpViewFrontClip, 0, &[], &[])
    }
    fn set_clipping(&mut self, front: f32, rear: f32) {
        let viewport = super::rast::game_viewport();
        // SAFETY: the game's viewport (Rust's storage, for the program's life)
        unsafe {
            ee_render::geval::viewport_ffi::ee_ge_viewport_set_front(&mut *viewport, front);
            ee_render::geval::viewport_ffi::ee_ge_viewport_set_rear(&mut *viewport, rear);
        }
    }
}

/// `AddKey`: a key appended to the camera's path -> 0, or 5 while a path plays (the camera locked).
pub fn ee_gamecpp_camera_add_key(camera: *mut c_void, key: *const c_void) -> i32 {
    let _ = camera;
    // SAFETY: the camera's record
    let locked = unsafe { (*fields()).mLocked };
    if locked {
        return 5;
    }
    // SAFETY: the caller's live key (an EECameraKey: this record's layout)
    keys().push(unsafe { *(key as *const crate::app::camera::EeAppCameraKey) });
    0
}

/// The camera's path keys (the C++'s `EECameraControl::mKeys`, a `std::vector<EECameraKey>` at +0x04 of the
/// world's camera, whose standard-library size moved every later member of gWorld). One camera (gWorld's).
static KEYS: std::sync::Mutex<Vec<crate::app::camera::EeAppCameraKey>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn keys() -> std::sync::MutexGuard<'static, Vec<crate::app::camera::EeAppCameraKey>> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `gWorld.GetMap()->mTerrainMesh->GetIsValidTile` (`tile`) or `GetIsValidPoint` at the floored coordinates.
pub(crate) fn mesh_valid(x: f32, y: f32, tile: bool) -> bool {
    // SAFETY: the world's live terrain mesh
    unsafe {
        ee_render::ge::tmobj::ee_ge_tm_is_valid(
            super::rast::world_mesh(),
            ee_base::math::um::floor_unsigned(x) as u32,
            ee_base::math::um::floor_unsigned(y) as u32,
            tile,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_units_state_bits() {
        assert_eq!(unit_state(false, 10, 0, 0), 0);
        assert_eq!(unit_state(true, 10, 3, 4), EE_APP_CAMERA_EXISTS | EE_APP_CAMERA_ALIVE | EE_APP_CAMERA_ON_MAP);
        assert_eq!(unit_state(true, 0, OFF_MAP, 4), EE_APP_CAMERA_EXISTS);
        assert_eq!(unit_state(true, 1, 4, OFF_MAP), EE_APP_CAMERA_EXISTS | EE_APP_CAMERA_ALIVE);
    }

    #[test]
    fn the_switches_bits() {
        assert_eq!(switches(false, false, false, false, false), 0);
        assert_eq!(
            switches(true, false, true, false, true),
            EE_APP_CAMERA_FREE | EE_APP_CAMERA_CINEMATIC | EE_APP_CAMERA_HAS_MAP
        );
        assert_eq!(switches(false, true, false, true, false), EE_APP_CAMERA_FAR_REAR | EE_APP_CAMERA_ORTHOGRAPHIC);
    }
}
