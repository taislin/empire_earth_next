//! Right-drag projection, target picking and facing arrow rendering.
// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use core::ffi::c_void;
use std::sync::Mutex;

use crate::screens::{command_units_ops, game_cpp::Ffi, obj_direct};
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle, GeTransformation};
use ee_render::gfx::raster::EeGfxModel;
use ee_render::renderer::textures::AnimatedTextureId;
use ee_sim::world::camera_targets::{CameraTargets, FrameViewport};

use crate::gamecpp::rast::{self, COMPARE_LESS, Z_BUFFER_TEST_ONLY};

/// The values the arrow's draw and the point computations keep between calls (the C++ scratch slots).
struct State {
    ambient: [f32; 3],
    /// the 3D scene's view rectangle and depth range, kept over the arrow's draw
    viewport: Option<(GeRectangle, (f32, f32))>,
    transform: GeTransformation,
    model_scale: f32,
    target: Ge3DPoint,
    bounds: GeRectangle,
    center: Ge2DPoint,
}

const ZERO: Ge3DPoint = Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 };

static STATE: Mutex<State> = Mutex::new(State {
    ambient: [0.0; 3],
    viewport: None,
    transform: GeTransformation::IDENTITY,
    model_scale: 1.0,
    target: ZERO,
    bounds: GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 },
    center: Ge2DPoint { x: 0.0, y: 0.0 },
});

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

// ---- the facing arrow's draw

pub(crate) fn cu_screen() -> u32 {
    rast::screen_index() as u32
}
pub(crate) fn cu_save_ambient_color() {
    let c = rast::scene(|s| s.ambient_color());
    state(|s| s.ambient = c)
}
pub(crate) fn cu_save_viewport() {
    let v = rast::scene(|s| (s.view_rectangle, s.depth_range));
    state(|s| s.viewport = Some(v))
}
pub(crate) fn cu_ambient_intensity() -> f32 {
    rast::scene(|s| s.ambient_intensity())
}
pub(crate) fn cu_lighting(_screen: u32) -> u64 {
    rast::scene(|s| s.lighting) as u64
}
pub(crate) fn cu_zbuffer(_screen: u32) -> u64 {
    rast::scene(|s| s.z_buffer) as u64
}
pub(crate) fn cu_zcompare(_screen: u32) -> u64 {
    rast::scene(|s| s.z_compare) as u64
}
pub(crate) fn cu_set_zbuffer_test_only(_screen: u32) {
    rast::scene(|s| s.z_buffer = Z_BUFFER_TEST_ONLY)
}
pub(crate) fn cu_set_zcompare_less(_screen: u32) {
    rast::scene(|s| s.z_compare = COMPARE_LESS)
}
pub(crate) fn cu_set_ambient_white(_screen: u32) {
    rast::scene(|s| s.set_ambient_color([1.0; 3]))
}
pub(crate) fn cu_set_ambient_intensity(v: f32, _screen: u32) {
    rast::scene(|s| s.set_ambient_intensity(v))
}
pub(crate) fn cu_set_lighting(v: u64, _screen: u32) {
    rast::scene(|s| s.lighting = v as u32)
}
pub(crate) fn cu_set_zbuffer(v: u64, _screen: u32) {
    rast::scene(|s| s.z_buffer = v as u32)
}
pub(crate) fn cu_set_zcompare(v: u64, _screen: u32) {
    rast::scene(|s| s.z_compare = v as u32)
}
pub(crate) fn cu_restore_viewport(_screen: u32) {
    if let Some((view_rectangle, depth_range)) = state(|s| s.viewport) {
        rast::scene(|s| {
            s.view_rectangle = view_rectangle;
            s.depth_range = depth_range;
        })
    }
}
pub(crate) fn cu_restore_ambient_color(_screen: u32) {
    let c = state(|s| s.ambient);
    rast::scene(|s| s.set_ambient_color(c))
}
pub(crate) fn cu_transform_reset() {
    state(|s| s.transform = GeTransformation::IDENTITY)
}
pub(crate) fn cu_transform_yaw(yaw: f32) {
    state(|s| s.transform.set_orientation(ee_base::math::transform::RotationOrder::Ypr, yaw, 0.0, 0.0))
}
pub(crate) fn cu_transform_position(x: f32, y: f32, z: f32) {
    state(|s| {
        s.transform.m[0][3] = x;
        s.transform.m[1][3] = y;
        s.transform.m[2][3] = z;
    })
}
fn draw_model(m: EeGfxModel, tex: ee_render::gfx::raster::EeGfxTexture) {
    let (t, scale) = state(|s| (s.transform, s.model_scale));
    let ortho = cu_ortho();
    let draw =
        ee_render::renderer::model_store::ModelDrawState { world_transform: Some(t.m), scale, ..Default::default() };
    crate::gamecpp::ro_models::draw_model_with_state(m, draw, tex, 1.0, ortho);
}

// ---- the ground point under the mouse

/// `gOrthographicView`.
fn cu_ortho() -> bool {
    crate::gamecpp::records::settings().mB5D6
}
pub(crate) fn cu_target_x() -> f32 {
    state(|s| s.target.x)
}
pub(crate) fn cu_target_y() -> f32 {
    state(|s| s.target.y)
}
pub(crate) fn cu_target_z() -> f32 {
    state(|s| s.target.z)
}
pub(crate) fn cu_point_set(x: f32, y: f32, z: f32) {
    state(|s| s.target = Ge3DPoint { x, y, z })
}
/// `EEPointUnitOrTile(GE2DPoint(x, y), tile, target, true)`.
pub(crate) fn cu_point_at(x: f32, y: f32) -> bool {
    let screen = Ge2DPoint { x, y };
    let mut tile: *mut c_void = core::ptr::null_mut();
    let mut target = state(|s| s.target);
    let hit = crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
        core::ptr::from_ref(&screen).cast(),
        &mut tile,
        core::ptr::from_mut(&mut target).cast(),
        true,
    );
    state(|s| s.target = target);
    hit
}

// ---- the selected group's centre

pub(crate) fn cu_bounds_reset() {
    state(|s| s.bounds = GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 })
}
/// `ee_units_group_bounds(gWorld.GetCurrentPlayer()->mSelectedGroup, bounds)`.
pub(crate) fn cu_group_bounds() {
    let group = crate::gamecpp::message::selected_group(crate::screens::es_direct::current_player() as _) as usize;
    let mut out = [0f32; 4];
    state(|s| out = [s.bounds.bottom, s.bounds.left, s.bounds.right, s.bounds.top]);
    // SAFETY: the current player's live selected group
    ee_sim::units::group_host::ee_units_group_bounds(group as *mut _, &mut out);
    state(|s| s.bounds = GeRectangle { bottom: out[0], left: out[1], right: out[2], top: out[3] })
}
pub(crate) fn cu_bounds_center() {
    state(|s| {
        let b = s.bounds;
        s.center = Ge2DPoint { x: (b.right - b.left) * 0.5 + b.left, y: (b.bottom - b.top) * 0.5 + b.top };
    })
}
pub(crate) fn cu_center_x() -> f32 {
    state(|s| s.center.x)
}
pub(crate) fn cu_center_y() -> f32 {
    state(|s| s.center.y)
}

// ---- the click and the arrow model

pub(crate) fn execute_fields(
    fields: &mut super::game_actions::EeScreensGaFields,
    point: Option<Ge2DPoint>,
    modifiers: u32,
    angle: Option<f32>,
    dragged: bool,
) {
    let hit = point.is_some();
    let Ge2DPoint { x, y } = point.unwrap_or_default();
    let facing = angle.is_some();
    let angle = angle.unwrap_or_default();
    crate::screens::game_actions_ffi::ee_screens_ga_click_execute(fields, x, y, hit, modifiers, facing, angle, dragged)
}

/// The form owns one reference to the arrow resources. A render snapshot
/// can finish drawing after the UI thread has closed the form.
#[derive(Debug)]
pub(crate) struct Arrow {
    camera: std::sync::Arc<CameraTargets>,
    model: EeGfxModel,
    texture: Option<AnimatedTextureId>,
}

impl PartialEq for Arrow {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model
            && self.texture == other.texture
            && std::sync::Arc::ptr_eq(&self.camera, &other.camera)
    }
}

impl Arrow {
    pub fn new(camera: std::sync::Arc<CameraTargets>) -> Self {
        let model = crate::screens::ui15a_direct::arrow_mesh_model();
        obj_direct::reference_arrow(model);
        let texture = AnimatedTextureId::from_raw(obj_direct::cu_load_texture());
        Self { camera, model, texture }
    }

    pub fn project(&self, at: Ge2DPoint, height: f32) -> Ge3DPoint {
        ground(&self.camera.frame, at, height)
    }

    pub fn draw(&self, angle: f32, at: Ge3DPoint) {
        command_units_ops::draw_arrow(
            &mut Ffi,
            &self.camera,
            rast::scene_viewport,
            &[angle, at.x, at.y, at.z],
            |_, _, scale| {
                state(|s| s.model_scale = scale);
                draw_model(self.model, ee_render::gfx::raster::EeGfxTexture::loaded(self.texture));
            },
        );
    }
}

impl Drop for Arrow {
    fn drop(&mut self) {
        obj_direct::release_arrow(self.model);
        if let Some(texture) = self.texture.take() {
            crate::gamecpp::ro_models::release_loaded(texture);
        }
    }
}

pub(crate) fn point_at(at: Ge2DPoint) -> Option<Ge3DPoint> {
    let mut f = [at.x, at.y, 0., 0., 0.];
    let hit = command_units_ops::point_at(&mut Ffi, &mut f);
    hit.then_some(Ge3DPoint { x: f[2], y: f[3], z: f[4] })
}

pub(crate) fn ground(frame: &FrameViewport, at: Ge2DPoint, height: f32) -> Ge3DPoint {
    let point = command_units_ops::ground(&frame.snapshot(), at, height, cu_ortho());
    // SolveForZ leaves the previous pick intact when the ray runs parallel to the plane.
    state(|s| {
        if let Some(p) = point {
            s.target = p;
        }
        s.target
    })
}
