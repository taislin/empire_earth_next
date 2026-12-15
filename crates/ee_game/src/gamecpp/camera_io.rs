//! The camera's host (game core lane, round 11, lane B; was EECameraControl.cpp's `EECameraHost`, `EECameraUnit`
//! and `AddKey`): ee_game app camera_ffi.rs's callback answered in Rust, each C++ call or member a one-statement
//! case of EECameraControl.cpp's `EECore10OpD7` ([`super::EeGameCpp`]'s `Ec` and `Dk` ops). The context is the
//! camera; a unit is resolved from its id each call (NULL for none or one that no longer resolves).
//!
//! The camera runs on the UI thread and the physics thread's update (the tour draws it; the app capture profile
//! compares CAMU).
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use ee_sim::world::camera_targets::CameraTargets;
use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};

use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation};
use ee_render::gfx::camera::EeGfxEdgePlanes;

use crate::app::camera::{
    self, CameraHost, EeAppCameraFields, EeAppCameraKey, EeAppCameraMove, EE_APP_CAMERA_ALIVE, EE_APP_CAMERA_CINEMATIC,
    EE_APP_CAMERA_EXISTS, EE_APP_CAMERA_FAR_REAR, EE_APP_CAMERA_FREE, EE_APP_CAMERA_HAS_MAP, EE_APP_CAMERA_NO_UNIT,
    EE_APP_CAMERA_ON_MAP, EE_APP_CAMERA_ORTHOGRAPHIC, EE_APP_CAMERA_UNIT_A, EE_APP_CAMERA_UNIT_B,
};

use super::records::UnitKey;
use super::P;

/// The tile coordinate of a unit off the map.
const OFF_MAP: i32 = -10000;

/// Coordinates and settings from one committed camera update for the fixture polling thread.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CameraSnapshot {
    pub focus: Ge3DPoint,
    pub end_focus: Ge3DPoint,
    pub zoom: f32,
    pub mode: i32,
}

/// HUD and sound callbacks read these scalars independently. They must not
/// borrow the writable camera record across a physics or UI update.
struct CameraReadings {
    mode: AtomicI32,
    snapshot: std::sync::Mutex<Option<CameraSnapshot>>,
}
impl CameraReadings {
    const fn empty() -> Self {
        Self { mode: AtomicI32::new(0), snapshot: std::sync::Mutex::new(None) }
    }

    fn publish(&self, fields: &EeAppCameraFields, targets: &ee_sim::world::camera_targets::CameraTargets) {
        targets.set_zoom(fields.mZoom);
        self.mode.store(fields.mMode, Ordering::Relaxed);
        let snapshot = CameraSnapshot {
            focus: camera::location(fields, fields.mFraction),
            end_focus: fields.mEndFocus,
            zoom: fields.mZoom,
            mode: fields.mMode,
        };
        *self.snapshot.lock().unwrap_or_else(|e| e.into_inner()) = Some(snapshot);
    }

    fn snapshot(&self) -> Option<CameraSnapshot> {
        *self.snapshot.lock().unwrap_or_else(|e| e.into_inner())
    }
}
static READINGS: CameraReadings = CameraReadings::empty();

/// Copy the last complete reading before making any host calls from the fixture.
pub(crate) fn snapshot() -> Option<CameraSnapshot> {
    READINGS.snapshot()
}

/// The embedded camera record, installed once during startup.
static FIELDS: AtomicPtr<EeAppCameraFields> = AtomicPtr::new(std::ptr::null_mut());

/// Initialize the world record and its session's followed-unit slots.
#[cfg(not(test))]
pub(super) fn initialize(rec: &mut EeAppCameraFields, targets: &CameraTargets) {
    *rec = EeAppCameraFields::default();
    READINGS.publish(rec, targets);
    FIELDS.store(std::ptr::from_mut(rec), Ordering::Relaxed);
    targets.take_target_reset();
    targets.set_unit(EE_APP_CAMERA_UNIT_A, EE_APP_CAMERA_NO_UNIT);
    targets.set_unit(EE_APP_CAMERA_UNIT_B, EE_APP_CAMERA_NO_UNIT);
}

/// The camera is unavailable until its game record has been constructed.
#[cfg(not(test))]
pub(super) fn scenario_controls() -> Option<ee_sim::scenario::world_views::ScenarioCamera> {
    if fields().is_null() {
        return None;
    }
    Some(ee_sim::scenario::world_views::ScenarioCamera {
        session: crate::sim_world::shared(),
        command: scenario_camera,
        mode: |targets| edit_target_fields(targets, |f| f.mMode),
        path_progress: |targets| {
            let count = keys().len() as u32;
            (count, edit_target_fields(targets, |f| f.mPathIndex as u32))
        },
    })
}

/// Individual UI commands enter here. Physics and multi-stage updates
/// reuse their session's targets through the entire operation.
fn with_camera<R>(body: impl FnOnce(&mut EeAppCameraFields, &mut CameraIoHost<'_>) -> R) -> R {
    let shared = crate::sim_world::shared();
    CameraIoHost::new(crate::sim_world::cell(), &shared.camera).apply(body)
}

/// Apply one scenario command to the live camera.
#[cfg(not(test))]
fn scenario_camera(
    session: &ee_sim::world::game_hooks::SharedWorld,
    command: ee_sim::scenario::world_views::ScenarioCameraCommand<'_>,
) {
    use ee_sim::scenario::world_views::ScenarioCameraCommand as Cmd;
    let owner = crate::sim_world::cell();
    let mut host = CameraIoHost::new(owner, &session.camera);
    match command {
        Cmd::SetOffset(pt) => host.apply(|c, h| camera::set_offset(c, h, *pt, true)),
        Cmd::SetLocation(pt) => host.apply(|c, h| camera::set_location(c, h, *pt, true, false)),
        Cmd::SetViewTurn(t) => host.apply(|c, h| camera::set_view_turn(c, h, t, true)),
        Cmd::SetOffsetTurn(t) => host.apply(|c, h| camera::set_offset_turn(c, h, t, true)),
        Cmd::GetOffset(pt) => *pt = host.edit(|c| camera::offset(c, c.mFraction)),
        Cmd::GetLocation(pt) => *pt = host.edit(|c| camera::location(c, c.mFraction)),
        Cmd::GetViewTurn(t) => *t = host.edit(|c| camera::view_turn(c, c.mFraction)),
        Cmd::GetOffsetTurn(t) => *t = host.edit(|c| camera::offset_turn(c, c.mFraction)),
        Cmd::ResetPath => host.apply(camera::reset_path),
        Cmd::ClearA => camera::clear_unit_a(&mut host),
        Cmd::ClearB => host.apply(camera::clear_unit_b),
        Cmd::TurnReset => host.edit(|f| f.mTurnYaw = 0.),
        Cmd::SetMode(mode) => host.set_mode(mode),
        Cmd::SetChanged => host.edit(camera::set_changed),
        Cmd::Update => super::camera_host::update(owner, session, 0.),
        Cmd::SetZoom(level) => host.apply(|c, h| camera::set_zoom(c, h, level)),
    }
}

/// The world's camera's record.
pub(crate) fn fields() -> *mut EeAppCameraFields {
    FIELDS.load(Ordering::Relaxed)
}

fn sync_target_fields(targets: &CameraTargets, f: &mut EeAppCameraFields) {
    if targets.take_target_reset() {
        camera::reset_target(f);
    }
}

fn edit_target_fields<R>(targets: &CameraTargets, body: impl FnOnce(&mut EeAppCameraFields) -> R) -> R {
    let f = super::records::ref_mut(fields());
    sync_target_fields(targets, f);
    body(f)
}

/// Field-only operations consume pending resets but do not republish the
/// camera. Keep the record borrow scoped and free of host callbacks.
fn edit_fields<R>(body: impl FnOnce(&mut EeAppCameraFields) -> R) -> R {
    edit_target_fields(&crate::sim_world::shared().camera, body)
}

/// Resolve a followed unit using the same live-unit policy as the camera.
pub(crate) fn unit(owner: &crate::sim_world::WorldCell, targets: &CameraTargets, slot: u32) -> P {
    let id = targets.unit(slot);
    if id == EE_APP_CAMERA_NO_UNIT {
        return 0;
    }
    owner.inspect(std::panic::Location::caller(), |w| ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, id))
}

// ---- the world's camera by path (were the hosts' `gWorld.mCameraControl.X()` cases)

/// `StartPath`.
pub fn start_path() {
    with_camera(|c, h| camera::start_path(c, h));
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

/// The offset turn that looks at this unit, or the no-unit target.
#[cfg(not(test))]
pub(super) fn unit_turn(unit: usize) -> GeTransformation {
    let id =
        if unit == 0 { EE_APP_CAMERA_NO_UNIT } else { crate::rts::units::unit_handle_id(super::records::rts(unit)) };
    with_camera(|c, h| camera::unit_turn(c, h, id))
}

/// `SetChanged`.
pub fn set_changed() {
    edit_fields(camera::set_changed);
}

/// Last committed camera mode.
pub(crate) fn mode() -> i32 {
    READINGS.mode.load(Ordering::Relaxed)
}

/// `SetZoom` (`ResetZoom` is `set_zoom(1.0)`).
pub fn set_zoom(zoom: f32) {
    with_camera(|c, h| camera::set_zoom(c, h, zoom));
}

/// `SetMode`.
pub fn set_mode(mode: i32) {
    with_camera(|c, h| camera::set_mode(c, h, mode));
}

/// `GetLocation(mFraction, out)`.
pub fn location() -> Ge3DPoint {
    edit_fields(|f| camera::location(f, f.mFraction))
}

/// `SetLocation`.
pub fn set_location(location: &Ge3DPoint, immediate: bool, follow_terrain: bool) {
    with_camera(|c, h| camera::set_location(c, h, *location, immediate, follow_terrain));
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

/// Replace paired targets as one follow operation. Clearing A can
/// release a unit, so resolve B again afterwards before clearing it.
pub(crate) fn swap_unit(owner: &crate::sim_world::WorldCell, targets: &CameraTargets, old: P, new: P) {
    let mut host = CameraIoHost::new(owner, targets);
    let (a, b) = owner.inspect(std::panic::Location::caller(), |w| {
        let resolve = |slot| ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, targets.unit(slot));
        (resolve(EE_APP_CAMERA_UNIT_A), resolve(EE_APP_CAMERA_UNIT_B))
    });
    if b == old && a == old {
        let id = if new == 0 {
            EE_APP_CAMERA_NO_UNIT
        } else {
            owner.inspect(std::panic::Location::caller(), |w| {
                w.units().get_by_handle(new as u64).expect("replacement unit").rts.mUnitID
            })
        };
        host.apply(|c, h| {
            let (face, yaw, pitch) = (c.mIsFollowingUnitB, c.mTurnYaw, c.mTurnPitch);
            camera::follow(c, h, id, face, 1., yaw, pitch)
        });
    } else {
        if a == old {
            camera::clear_unit_a(&mut host);
        }
        if unit(owner, targets, EE_APP_CAMERA_UNIT_B) == old {
            host.apply(camera::clear_unit_b);
        }
    }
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

/// Direct Rust [`CameraHost`] implementation for the world's `EECameraControl`.
pub(crate) struct CameraIoHost<'a> {
    owner: &'a dyn ee_sim::world::game_hooks::GameWorld,
    targets: &'a CameraTargets,
    #[cfg(test)]
    refs: Option<&'a dyn Fn(bool, u32, usize)>,
}

impl<'a> CameraIoHost<'a> {
    pub(crate) fn new(owner: &'a dyn ee_sim::world::game_hooks::GameWorld, targets: &'a CameraTargets) -> Self {
        Self {
            owner,
            targets,
            #[cfg(test)]
            refs: None,
        }
    }

    fn resolve_live(&self, id: u32) -> usize {
        if id == EE_APP_CAMERA_NO_UNIT {
            return 0;
        }
        self.owner.inspect(|w| ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, id))
    }

    fn read_active<R>(
        &self,
        id: u32,
        read: impl FnOnce(&ee_sim::World, &ee_sim::world::unit::Unit) -> Option<R>,
    ) -> Option<R> {
        if id == EE_APP_CAMERA_NO_UNIT {
            return None;
        }
        self.owner.inspect(|world| {
            let unit = ee_sim::units::ffi::resolve_unit_in(world, id)?;
            read(world, unit)
        })
    }
}

impl CameraIoHost<'_> {
    #[cfg(not(test))]
    pub(crate) fn revolve(&mut self, yaw: f32, pitch: f32) {
        self.apply(|c, h| camera::revolve(c, h, yaw, pitch));
    }

    #[cfg(not(test))]
    pub(crate) fn rotate(&mut self, yaw: f32, pitch: f32) {
        self.apply(|c, h| camera::rotate(c, h, yaw, pitch));
    }

    #[cfg(not(test))]
    pub(crate) fn scroll(&mut self, dx: f32, dy: f32) {
        self.apply(|c, h| camera::scroll(c, h, dx, dy));
    }

    /// The camera-object action targets the same unit in both slots, with
    /// no follow transition and no explicit location.
    #[cfg(not(test))]
    pub(crate) fn focus_unit(&mut self, unit: P) {
        let id = if unit == 0 {
            EE_APP_CAMERA_NO_UNIT
        } else {
            crate::rts::units::unit_handle_id(super::records::rts(unit))
        };
        let off = Ge3DPoint::new(-10000., 0., 0.);
        let target = EeAppCameraMove {
            unit_a: id,
            location_a: off,
            flag_a: false,
            duration: 0.,
            unit_b: id,
            location_b: off,
            flag_b: false,
            zoom: 0.,
            turn_yaw: 0.,
            turn_pitch: 0.,
        };
        self.apply(|c, h| camera::move_to(c, h, &target));
    }

    #[cfg(not(test))]
    pub(crate) fn set_mode(&mut self, mode: i32) {
        self.apply(|c, h| camera::set_mode(c, h, mode));
    }

    pub(crate) fn set_zoom(&mut self, zoom: f32) {
        self.apply(|c, h| camera::set_zoom(c, h, zoom));
    }

    pub(crate) fn set_changed(&self) {
        self.edit(camera::set_changed);
    }

    pub(super) fn location(&self) -> Ge3DPoint {
        self.edit(|f| camera::location(f, f.mFraction))
    }

    pub(crate) fn set_location(&mut self, location: Ge3DPoint, immediate: bool, follow_terrain: bool) {
        self.apply(|c, h| camera::set_location(c, h, location, immediate, follow_terrain));
    }

    /// Hack mode releases both targets before the map point is inspected.
    pub(crate) fn clear_targets(&mut self) {
        camera::clear_unit_a(self);
        self.apply(camera::clear_unit_b);
    }

    /// Camera mode starts the original one-second transition to no unit.
    pub(crate) fn stop_following(&mut self) {
        self.apply(|c, h| camera::follow(c, h, EE_APP_CAMERA_NO_UNIT, false, 1., 0., 0.));
    }

    pub(super) fn reset_for_start(&mut self) {
        self.apply(camera::clear_unit_b);
        camera::clear_unit_a(self);
        self.apply(camera::reset_path);
        self.set_zoom(1.);
    }

    #[cfg(test)]
    fn sync_target(&self, f: &mut EeAppCameraFields) {
        sync_target_fields(self.targets, f);
    }
    fn edit<R>(&self, body: impl FnOnce(&mut EeAppCameraFields) -> R) -> R {
        edit_target_fields(self.targets, body)
    }
    pub(super) fn snapshot(&self) -> EeAppCameraFields {
        self.edit(|c| *c)
    }
    /// Copy in and out so callbacks can re-enter with no live record borrow.
    pub(super) fn apply<R>(&mut self, body: impl FnOnce(&mut EeAppCameraFields, &mut Self) -> R) -> R {
        let mut c = self.snapshot();
        let result = body(&mut c, self);
        *super::records::ref_mut(fields()) = c;
        READINGS.publish(&c, self.targets);
        result
    }
}

impl CameraHost for CameraIoHost<'_> {
    fn unit(&mut self, slot: u32) -> u32 {
        let id = self.targets.unit(slot);
        if self.resolve_live(id) != 0 {
            id
        } else {
            EE_APP_CAMERA_NO_UNIT
        }
    }
    fn set_unit(&mut self, slot: u32, id: u32) {
        self.targets.set_unit(slot, id);
    }
    fn reference(&mut self, id: u32) {
        let unit = self.resolve_live(id);
        #[cfg(test)]
        if let Some(refs) = self.refs {
            refs(true, id, unit);
            return;
        }
        crate::gamecpp::unit_reference(unit);
    }
    fn dereference(&mut self, id: u32) {
        let unit = self.resolve_live(id);
        #[cfg(test)]
        if let Some(refs) = self.refs {
            refs(false, id, unit);
            return;
        }
        crate::gamecpp::unit_dereference(unit);
    }
    fn unit_state(&mut self, id: u32) -> u32 {
        self.read_active(id, |_, u| Some(unit_state(true, u.unit.mHitPoints, u.rts.mTileX, u.rts.mTileY))).unwrap_or(0)
    }
    fn container(&mut self, id: u32) -> u32 {
        self.read_active(id, |world, unit| {
            let complex = world.units().get(unit.unit.mComplexUnit?)?;
            Some(world.units().get(complex.complex.mContainer?)?.rts.mUnitID)
        })
        .unwrap_or(id)
    }
    fn unit_point(&mut self, id: u32) -> Ge3DPoint {
        super::camera_host::unit_point_in(self.owner, UnitKey::Active(id))
    }
    fn unit_location(&mut self, id: u32) -> Option<GeTransformation> {
        self.read_active(id, |world, unit| {
            let complex = world.units().get(unit.unit.mComplexUnit?)?;
            let class = world.class(unit.unit.mUnitClass?)?;
            (!class.fields.mFacesCamera).then_some(complex.physical_model.location)
        })
    }
    fn follow_rate(&mut self, id: u32) -> Option<f32> {
        let velocity =
            self.read_active(id, |world, unit| Some(world.units().get(unit.unit.mComplexUnit?)?.complex.mVelocity))?;
        (!super::records::g_fields().mInCinematic).then(|| velocity * super::records::g_rts().mGameSpeed)
    }
    fn hidden(&mut self, id: u32) -> bool {
        let Some((unit, owner)) = self.read_active(id, |world, unit| {
            Some((unit.as_handle(), unit.rts.mPlayer.map_or(0, |pid| world.player_handle(pid))))
        }) else {
            return false;
        };
        let current = super::map::local_player() as u64;
        current != 0 && owner != current && !ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(unit, current, true)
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
            self.targets.free(),
            super::records::settings().mB5C6, // gFarRearClipping
            super::records::g_fields().mInCinematic,
            super::orthographic(),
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
        // the world's terrain's four edge planes (GetFrontPlane .. GetRightPlane)
        let t = super::rast::world_terrain();
        let [front, back, left, right] = *t.planes();
        EeGfxEdgePlanes { front, back, left, right }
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
        let x = super::rast::game_viewport_ref().x_center;
        let y = super::rast::game_viewport_ref().y_center;
        let z = super::rast::game_viewport_ref().half_height;
        (x, y, z)
    }
    fn viewport_camera(&mut self) -> Ge3DPoint {
        let camera = super::rast::game_viewport_ref().camera.m;
        Ge3DPoint::new(camera[0][3], camera[1][3], camera[2][3])
    }
    fn front_clipping(&mut self) -> f32 {
        super::rast::game_viewport_ref().front_clipping_distance
    }
    fn set_clipping(&mut self, front: f32, rear: f32) {
        let viewport = super::records::at_head_mut(super::rast::game_viewport() as P, 0);
        ee_render::geval::viewport_ffi::ee_ge_viewport_set_front(viewport, front);
        ee_render::geval::viewport_ffi::ee_ge_viewport_set_rear(viewport, rear);
        self.targets.set_projection(*viewport, super::orthographic());
    }
}

/// Append to the path unless the running camera has locked it.
#[cfg(not(test))]
pub(super) fn add_key(key: EeAppCameraKey) {
    if !edit_fields(|f| f.mLocked) {
        keys().push(key);
    }
}

/// The camera's path keys (the C++'s `EECameraControl::mKeys`, a `std::vector<EECameraKey>` at +0x04 of the
/// world's camera, whose standard-library size moved every later member of gWorld). One camera (gWorld's).
static KEYS: std::sync::Mutex<Vec<crate::app::camera::EeAppCameraKey>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn keys() -> std::sync::MutexGuard<'static, Vec<crate::app::camera::EeAppCameraKey>> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `gWorld.GetMap()->mTerrainMesh->GetIsValidTile` (`tile`) or `GetIsValidPoint` at the floored coordinates.
pub(crate) fn mesh_valid(x: f32, y: f32, tile: bool) -> bool {
    let (tx, ty) = (ee_base::math::um::floor_unsigned(x) as u32, ee_base::math::um::floor_unsigned(y) as u32);
    let terrain = super::rast::world_terrain();
    if tile {
        terrain.is_valid_tile(tx, ty)
    } else {
        terrain.is_valid_point(tx, ty)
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

#[cfg(test)]
mod reading_tests {
    use super::*;

    struct TestOwner(parking_lot::ReentrantMutex<ee_sim::world::game_hooks::WorldAccess>);

    impl TestOwner {
        fn new(world: ee_sim::World) -> Self {
            Self(parking_lot::ReentrantMutex::new(ee_sim::world::game_hooks::WorldAccess::new(world)))
        }
        fn shared(&self) -> std::sync::Arc<ee_sim::world::game_hooks::SharedWorld> {
            self.0.lock().shared()
        }
    }

    impl ee_sim::world::game_hooks::GameWorld for TestOwner {
        fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&ee_sim::World)) {
            self.0.lock().inspect(f);
        }
        fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut ee_sim::World)) {
            self.0.lock().update(f);
        }
    }

    #[test]
    fn release_resets_only_the_owning_camera_once() {
        let world_a = TestOwner::new(ee_sim::World::new());
        let world_b = TestOwner::new(ee_sim::World::new());
        let targets = CameraTargets::default();
        let other = CameraTargets::default();
        let mut first = CameraIoHost::new(&world_a, &targets);
        let second = CameraIoHost::new(&world_b, &other);
        first.set_unit(EE_APP_CAMERA_UNIT_B, 73);
        targets.release(EE_APP_CAMERA_UNIT_B, |id| assert_eq!(id, 73));
        let mut fields = EeAppCameraFields {
            mIsFollowingUnitB: true,
            mTargetPoint: Ge3DPoint::new(9., 8., 7.),
            ..Default::default()
        };
        second.sync_target(&mut fields);
        assert!(fields.mIsFollowingUnitB);
        assert_eq!(fields.mTargetPoint.x, 9.);
        first.sync_target(&mut fields);
        assert!(!fields.mIsFollowingUnitB);
        assert_eq!(fields.mTargetPoint, Ge3DPoint::new(-10000., 8., 7.));
        fields.mIsFollowingUnitB = true;
        first.sync_target(&mut fields);
        assert!(fields.mIsFollowingUnitB);
    }

    #[test]
    fn independent_owners_resolve_matching_unit_ids_and_release_references_once_on_reentry() {
        use std::cell::RefCell;
        use std::collections::BTreeMap;

        fn build_world(specs: &[(u32, i32, (i32, i32), f32)]) -> (TestOwner, Vec<usize>) {
            let specs = specs.to_vec();
            std::thread::spawn(move || {
                let (player, handles) = ee_sim::world::game_hooks::with_world_mut(|w| {
                    let tree = {
                        let tech = w.tech_mut();
                        let tree = tech.new_tree();
                        let epoch = tech.prepare_epoch(tree, 0);
                        let citizen = tech.prepare_node(epoch);
                        tech.node_data_mut(citizen).unwrap().fields.mID =
                            ee_sim::tech_tree_ids::EETechTreeTechID::kTechCitizen as i32;
                        tech.index_database_node(epoch, 0, citizen);
                        tree
                    };
                    let mut pl = Box::new(ee_sim::world::Player::new());
                    pl.rts.mPlayerID = 1;
                    pl.objects.mTechnologies = Some(tree);
                    pl.lists = Some(Box::default());
                    let player = w.register_unplaced_player(pl);
                    let class_id = ee_sim::ids::ClassId::new(1);
                    let mut cls = ee_sim::world::UnitClass::new();
                    cls.fields.mFacesCamera = false;
                    w.unit_classes_mut().insert(class_id, cls);
                    let mut stats = ee_sim::world::UnitClassUpgrade::new(None);
                    stats.fields.mCameraFocus = 0.5;
                    let stats_handle = w.register_upgrade(stats);
                    let mut out = Vec::new();
                    for &(id, hp, (tx, ty), pos_x) in &specs {
                        let mut unit = Box::new(ee_sim::world::Unit::new(true));
                        unit.rts.mUnitID = id;
                        unit.rts.mTileX = tx;
                        unit.rts.mTileY = ty;
                        unit.rts.mObjectKind.mValue = ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                        unit.unit.mHitPoints = hp;
                        unit.unit.mUnitClass = Some(class_id);
                        unit.unit.mStats = ee_sim::ids::StatsHandle::from_u64(stats_handle);
                        unit.physical_model.scale = 1.0;
                        unit.physical_model.location.m[0][3] = pos_x;
                        unit.physical_model.built_volumes = Some(ee_sim::world::unit::ModelVolumes {
                            collision_model: ee_sim::geom::collision::CollisionModelId::NULL,
                            center: Ge3DPoint::new(0.0, 0.0, 0.0),
                            radius: 1.0,
                            bbox: ee_base::math::types::GeBoundingBox { height: 4.0, ..Default::default() },
                        });
                        let (uid, handle) = w.units_mut().insert(unit, false);
                        w.units_mut().get_mut(uid).unwrap().unit.mComplexUnit = Some(uid);
                        w.player_by_handle_mut(player).unwrap().lists.as_mut().unwrap()
                            [ee_sim::units::player_lists::PlayerList::Pending]
                            .push(handle);
                        out.push(handle as usize);
                    }
                    (player, out)
                });
                ee_sim::units::player_units::add_pending_units(player, true, false);
                let world = ee_sim::world::game_hooks::with_world_mut(|w| std::mem::replace(w, ee_sim::World::new()));
                (TestOwner::new(world), handles)
            })
            .join()
            .unwrap()
        }

        let shared_id = 0x0100_0007;
        let next_id = 0x0100_0008;
        let (first_world, first_handles) = build_world(&[(shared_id, 50, (3, 4), 12.0), (next_id, 25, (6, 7), 34.0)]);
        let (second_world, second_handles) = build_world(&[(shared_id, 0, (OFF_MAP, 4), 99.0)]);
        let first_shared = first_world.shared();
        let second_shared = second_world.shared();

        let mut first_host = CameraIoHost::new(&first_world, &first_shared.camera);
        let mut second_host = CameraIoHost::new(&second_world, &second_shared.camera);

        // Identical unit IDs resolve independently in each owner.
        assert_eq!(first_host.unit_state(shared_id), EE_APP_CAMERA_EXISTS | EE_APP_CAMERA_ALIVE | EE_APP_CAMERA_ON_MAP);
        assert_eq!(second_host.unit_state(shared_id), EE_APP_CAMERA_EXISTS);
        assert_eq!(first_host.unit_point(shared_id), Ge3DPoint::new(12.0, 0.0, 2.0));
        assert_eq!(second_host.unit_point(shared_id), Ge3DPoint::new(99.0, 0.0, 2.0));
        assert_eq!(second_host.unit_state(next_id), 0);

        let counts: RefCell<BTreeMap<(u32, usize), i32>> = RefCell::new(BTreeMap::new());
        let switched = std::cell::Cell::new(false);
        let first_owner: &dyn ee_sim::world::game_hooks::GameWorld = &first_world;
        let callback = |is_ref: bool, id: u32, handle: usize| {
            // Verify self.owner's borrow was released before reference/dereference ran.
            assert_ne!(handle, 0);
            let verified = first_owner.inspect(|w| ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, id));
            assert_eq!(verified, handle);
            *counts.borrow_mut().entry((id, handle)).or_default() += if is_ref { 1 } else { -1 };
            if !is_ref && id == shared_id && !switched.replace(true) {
                let mut nested_host = CameraIoHost { owner: first_owner, targets: &first_shared.camera, refs: None };
                // Re-entering clear_unit_a during dereference must not release shared_id twice.
                assert_eq!(nested_host.unit(EE_APP_CAMERA_UNIT_A), EE_APP_CAMERA_NO_UNIT);
                camera::clear_unit_a(&mut nested_host);
            }
        };
        let mut first_host = CameraIoHost { owner: first_owner, targets: &first_shared.camera, refs: Some(&callback) };

        second_host.set_unit(EE_APP_CAMERA_UNIT_A, shared_id);
        assert_eq!(second_host.unit(EE_APP_CAMERA_UNIT_A), shared_id);

        let mut fields = EeAppCameraFields::default();
        camera::follow(&mut fields, &mut first_host, shared_id, true, 1.0, 0.0, 0.0);
        assert_eq!(counts.borrow().get(&(shared_id, first_handles[0])).copied(), Some(2));
        assert!(!counts.borrow().contains_key(&(shared_id, second_handles[0])));

        // Switch target in first_world; reentrant clear inside dereference releases shared_id once per slot
        // and leaves second_world's camera slot untouched.
        camera::follow(&mut fields, &mut first_host, next_id, false, 1.0, 0.0, 0.0);
        assert!(switched.get());
        assert_eq!(first_host.unit(EE_APP_CAMERA_UNIT_A), next_id);
        assert_eq!(first_host.unit(EE_APP_CAMERA_UNIT_B), EE_APP_CAMERA_NO_UNIT);
        assert_eq!(second_host.unit(EE_APP_CAMERA_UNIT_A), shared_id);
        assert_eq!(counts.borrow().get(&(shared_id, first_handles[0])).copied(), Some(0));
        assert_eq!(counts.borrow().get(&(next_id, first_handles[1])).copied(), Some(1));

        camera::clear_unit_a(&mut first_host);
        assert_eq!(counts.borrow().get(&(next_id, first_handles[1])).copied(), Some(0));
    }

    #[test]
    fn camera_readings_change_only_after_publication() {
        let readings = CameraReadings::empty();
        let targets = ee_sim::world::camera_targets::CameraTargets::default();
        assert_eq!(targets.zoom(), 0.0);
        assert!(readings.snapshot().is_none());
        let mut camera = EeAppCameraFields::default();
        readings.publish(&camera, &targets);
        let before = (camera.mZoom, camera.mMode);
        camera.mZoom = 0.8125;
        camera.mMode = 3;
        camera.mStartFocus = Ge3DPoint { x: 2., y: 4., z: 6. };
        camera.mEndFocus = Ge3DPoint { x: 6., y: 8., z: 10. };
        camera.mFraction = 0.25;
        let old = readings.snapshot().unwrap();
        assert_eq!((old.zoom, old.mode), before);
        assert_eq!((targets.zoom(), readings.mode.load(Ordering::Relaxed)), before);
        readings.publish(&camera, &targets);
        assert_eq!(targets.zoom(), 0.8125);
        assert_eq!(readings.mode.load(Ordering::Relaxed), 3);
        let updated = readings.snapshot().unwrap();
        assert_eq!((updated.zoom, updated.mode), (0.8125, 3));
        assert_eq!((updated.focus.x, updated.focus.y, updated.focus.z), (3., 5., 7.));
        assert_eq!((updated.end_focus.x, updated.end_focus.y), (6., 8.));
    }
}
