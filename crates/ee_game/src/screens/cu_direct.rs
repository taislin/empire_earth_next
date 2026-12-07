//! The command units control's host calls answered in Rust (LLE/UI round 12): `EEUICCommandUnits`' one-statement
//! shims of `EEUserInterface.cpp` (the facing arrow's draw over the rasterizer's states, the ground point under the
//! mouse, the unit or tile under a point, the selected group's centre, the click's `Execute`, the arrow model's
//! build). The C++ kept the computation's values between the calls in scratch slots; they are [`State`] here, the
//! UI thread's alone. The logic over [`Cpp`](crate::screens::game_cpp::Cpp) and its tests are unchanged.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use core::ffi::c_void;
use std::sync::Mutex;

use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint, GeRectangle, GeTransformation, GeVector};
use ee_render::ge::cppobj;
use ee_render::ge::modobj::{
    ee_ge_mod_compute_bounding_volumes, ee_ge_mod_prepare_transforms, ee_ge_mod_set_current_frame,
    ee_ge_mod_set_graphics_scale, ee_ge_mod_set_transform, EeGeModXf, EeGeModel,
};
use ee_render::geval::viewport::GeViewport;

use crate::gamecpp::rast::{self, Rast, COMPARE_LESS, Z_BUFFER_TEST_ONLY};
use crate::screens::hud_fields::EeScreensCommandUnitsObjects as CuO;
use crate::screens::uit_direct::{with_rec, Rec};

/// The values the arrow's draw and the point computations keep between calls (the C++ scratch slots).
struct State {
    ambient: [f32; 3],
    viewport: Option<GeViewport>,
    transform: GeTransformation,
    near: Ge3DPoint,
    far: Ge3DPoint,
    near_world: Ge3DPoint,
    far_world: Ge3DPoint,
    line: Ge3DLine,
    target: Ge3DPoint,
    bounds: GeRectangle,
    center: Ge2DPoint,
}

const ZERO: Ge3DPoint = Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 };

static STATE: Mutex<State> = Mutex::new(State {
    ambient: [0.0; 3],
    viewport: None,
    transform: GeTransformation::IDENTITY,
    near: ZERO,
    far: ZERO,
    near_world: ZERO,
    far_world: ZERO,
    line: Ge3DLine { start: ZERO, direction: GeVector { x: 1.0, y: 0.0, z: 0.0 } },
    target: ZERO,
    bounds: GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 },
    center: Ge2DPoint { x: 0.0, y: 0.0 },
});

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

fn on(screen: u32) -> Rast {
    rast::rast_on(screen as u32)
}

/// The frame's viewport (`gU4E8F08`).
fn view<'a>() -> &'a mut GeViewport {
    // SAFETY: the game's frame viewport, live for the process
    unsafe { &mut *rast::frame_viewport() }
}

/// The control's arrow model's Rust object (`static_cast<GEModel*>(CU(ctl)->mModel)->mRust`).
fn model(ctl: usize) -> *mut EeGeModel {
    let m = with_rec!(ctl, CommandUnits, CuO, |r| r.mModel as usize);
    // SAFETY: the control's live model
    unsafe { cppobj::counted(m) }
}

// ---- the facing arrow's draw

pub(crate) fn cu_screen() -> u32 {
    rast::screen_index() as u32
}
pub(crate) fn cu_save_ambient_color() {
    let c = rast::rast().ambient_color();
    state(|s| s.ambient = c)
}
pub(crate) fn cu_save_viewport() {
    // SAFETY: the current screen's live viewport
    let v = unsafe { *rast::rast().viewport() };
    state(|s| s.viewport = Some(v))
}
pub(crate) fn cu_ambient_intensity() -> f32 {
    rast::rast().ambient_intensity()
}
pub(crate) fn cu_lighting(screen: u32) -> u64 {
    on(screen).lighting() as u64
}
pub(crate) fn cu_zbuffer(screen: u32) -> u64 {
    on(screen).z_buffer() as u64
}
pub(crate) fn cu_zcompare(screen: u32) -> u64 {
    on(screen).z_compare() as u64
}
pub(crate) fn cu_depth_range(near: f32, far: f32) {
    // SAFETY: the frame's live viewport
    ee_render::geval::viewport_ffi::ee_ge_viewport_set_depth_range(&mut *view(), near, far)
}
pub(crate) fn cu_set_viewport_view(screen: u32) {
    on(screen).set_viewport(view())
}
pub(crate) fn cu_set_zbuffer_test_only(screen: u32) {
    on(screen).set_z_buffer(Z_BUFFER_TEST_ONLY)
}
pub(crate) fn cu_set_zcompare_less(screen: u32) {
    on(screen).set_z_compare(COMPARE_LESS)
}
pub(crate) fn cu_set_ambient_white(screen: u32) {
    on(screen).set_ambient_color(&[1.0, 1.0, 1.0])
}
pub(crate) fn cu_set_ambient_intensity(v: f32, screen: u32) {
    on(screen).set_ambient_intensity(v)
}
pub(crate) fn cu_set_lighting(v: u64, screen: u32) {
    on(screen).set_lighting(v as u32 as u32)
}
pub(crate) fn cu_set_zbuffer(v: u64, screen: u32) {
    on(screen).set_z_buffer(v as u32 as u32)
}
pub(crate) fn cu_set_zcompare(v: u64, screen: u32) {
    on(screen).set_z_compare(v as u32 as u32)
}
pub(crate) fn cu_restore_viewport(screen: u32) {
    if let Some(v) = state(|s| s.viewport) {
        on(screen).set_viewport(&v)
    }
}
pub(crate) fn cu_restore_ambient_color(screen: u32) {
    let c = state(|s| s.ambient);
    on(screen).set_ambient_color(&c)
}
pub(crate) fn cu_transform_reset() {
    state(|s| s.transform = GeTransformation::IDENTITY)
}
pub(crate) fn cu_transform_yaw(yaw: f32) {
    // SAFETY: the state's transformation
    state(|s| unsafe { ee_base::math::ffi::ee_ge_t_set_orientation(&mut s.transform, 4, yaw, 0.0, 0.0) })
}
pub(crate) fn cu_transform_position(x: f32, y: f32, z: f32) {
    state(|s| {
        s.transform.m[0][3] = x;
        s.transform.m[1][3] = y;
        s.transform.m[2][3] = z;
    })
}
pub(crate) fn cu_model_frame(ctl: usize) {
    // SAFETY: the control's live model
    unsafe { ee_ge_mod_set_current_frame(model(ctl), 0) }
}
pub(crate) fn cu_model_scale(ctl: usize, v: f32) {
    // SAFETY: as cu_model_frame
    unsafe { ee_ge_mod_set_graphics_scale(model(ctl), v) }
}
pub(crate) fn cu_model_transform(ctl: usize) {
    let t = state(|s| s.transform);
    // SAFETY: as cu_model_frame
    unsafe { ee_ge_mod_set_transform(model(ctl), EeGeModXf::Post, 0, &t) }
}
pub(crate) fn cu_model_prepare(ctl: usize) {
    // SAFETY: as cu_model_frame
    unsafe { ee_ge_mod_prepare_transforms(model(ctl)) }
}
pub(crate) fn cu_model_draw(ctl: usize, screen: u32) {
    let m = with_rec!(ctl, CommandUnits, CuO, |r| r.mModel as usize);
    on(screen).draw_model(m, 1.0, cu_ortho());
}

// ---- the ground point under the mouse

pub(crate) fn cu_half_width() -> f32 {
    view().half_width
}
pub(crate) fn cu_x_center() -> f32 {
    view().x_center
}
pub(crate) fn cu_y_center() -> f32 {
    view().y_center
}
/// `gOrthographicView`.
pub(crate) fn cu_ortho() -> bool {
    crate::gamecpp::records::settings().mB5D6
}
pub(crate) fn cu_near(x: f32, y: f32, z: f32) {
    state(|s| s.near = Ge3DPoint { x, y, z })
}
pub(crate) fn cu_far(x: f32, y: f32, z: f32) {
    state(|s| s.far = Ge3DPoint { x, y, z })
}
pub(crate) fn cu_denorm_persp_near() {
    let v = view();
    state(|s| s.near_world = v.denormalize_perspective_point(s.near, v.front_clipping_distance))
}
pub(crate) fn cu_denorm_persp_far() {
    let v = view();
    state(|s| s.far_world = v.denormalize_perspective_point(s.far, v.rear_clipping_distance))
}
pub(crate) fn cu_denorm_ortho_near() {
    let v = view();
    state(|s| s.near_world = v.denormalize_orthographic_point(s.near))
}
pub(crate) fn cu_denorm_ortho_far() {
    let v = view();
    state(|s| s.far_world = v.denormalize_orthographic_point(s.far))
}
pub(crate) fn cu_line_define() {
    state(|s| {
        let (a, b) = (s.near_world, s.far_world);
        s.line = Ge3DLine { start: a, direction: GeVector { x: b.x - a.x, y: b.y - a.y, z: b.z - a.z } };
    })
}
/// `SolveForZ(z, t, target)`: nothing written when the line runs parallel to the plane.
pub(crate) fn cu_line_solve(z: f32) {
    state(|s| {
        if let Some((_, p)) = s.line.solve_for_z_point(z) {
            s.target = p;
        }
    })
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
    let g = crate::screens::uit_direct::rec::<ee_sim::units::group_obj::EeUnitsGroup>(group, Rec::SelectedGroup);
    let mut out = [0f32; 4];
    state(|s| out = [s.bounds.bottom, s.bounds.left, s.bounds.right, s.bounds.top]);
    // SAFETY: the current player's live selected group
    ee_sim::units::group_host::ee_units_group_bounds(g, &mut out);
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

/// `static_cast<EEAMouseClick*>(CU(ctl)->mListener)->Execute(...)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cu_execute(
    ctl: usize,
    x: f32,
    y: f32,
    hit: bool,
    modifiers: u64,
    facing: bool,
    angle: f32,
    dragged: bool,
) {
    let listener = with_rec!(ctl, CommandUnits, CuO, |r| r.mListener as usize);
    let r = crate::screens::uit_direct::rec::<crate::screens::game_actions::EeScreensGaFields>(listener, Rec::Action);
    // SAFETY: the control's live click action
    unsafe {
        crate::screens::game_actions_ffi::ee_screens_ga_click_execute(
            r,
            x,
            y,
            hit,
            modifiers as u32 as u32,
            facing,
            angle,
            dragged,
        )
    }
}
pub(crate) fn cu_bounds(cu: usize) {
    // SAFETY: the control's live model
    unsafe { ee_ge_mod_compute_bounding_volumes(model(cu)) }
}

// ---- the arrow model's build (the constructor's quad: four vertices, two triangles, one material)

/// The arrow model's `GetVertexArrays()[0]` / `GetPolygonArrays()[0]` / `GetMaterials()[0]` (C++ objects).
fn model_part(cu: usize, which: ee_render::ge::modobj::EeGeModPtr) -> usize {
    // SAFETY: the control's live model's arrays (their first entry live with it)
    unsafe { *(ee_render::ge::modobj::ee_ge_mod_ptr(model(cu), which) as *const usize) }
}
/// An array's Rust object (`GEVertexArray`'s, `GEPolygonArray`'s `mRust`: after the vtable and the data).
fn array_rust(array: usize) -> *mut c_void {
    // SAFETY: a live array of that layout (cppobj.rs CppArray, checked by the C++)
    unsafe { (*(array as *const cppobj::CppArray)).rust }
}
fn vertex_set(cu: usize, field: ee_render::geval::vertarr::EeGeVaField, index: u32, value: &[f32]) {
    let va = array_rust(model_part(cu, ee_render::ge::modobj::EeGeModPtr::VertexArrays));
    // SAFETY: the model's live vertex array; the value's floats
    ee_render::geval::vertarr::ee_ge_va_set(unsafe { &mut *va.cast() }, field, index, value)
}
pub(crate) fn cu_point(cu: usize, index: u32, x: f32, y: f32, z: f32) {
    vertex_set(cu, ee_render::geval::vertarr::EeGeVaField::Point, index, &[x, y, z])
}
pub(crate) fn cu_normal(cu: usize, index: u32) {
    vertex_set(cu, ee_render::geval::vertarr::EeGeVaField::Normal, index, &[0.0, 0.0, 1.0])
}
pub(crate) fn cu_coordinate(cu: usize, index: u32, u: f32, v: f32) {
    vertex_set(cu, ee_render::geval::vertarr::EeGeVaField::Uv, index, &[u, v])
}
fn polygon_index(cu: usize, polygon: u32, corner: u32, vertex: u32) {
    let pa = array_rust(model_part(cu, ee_render::ge::modobj::EeGeModPtr::PolygonArrays));
    // SAFETY: the model's live polygon array
    ee_render::geval::vertarr::ee_ge_pa_set_index(unsafe { &mut *pa.cast() }, polygon, corner, vertex)
}
pub(crate) fn cu_vertex1(cu: usize, polygon: u32, vertex: u32) {
    polygon_index(cu, polygon, 0, vertex)
}
pub(crate) fn cu_vertex2(cu: usize, polygon: u32, vertex: u32) {
    polygon_index(cu, polygon, 1, vertex)
}
pub(crate) fn cu_vertex3(cu: usize, polygon: u32, vertex: u32) {
    polygon_index(cu, polygon, 2, vertex)
}
fn material(cu: usize) -> *mut ee_render::ge::smallobj::EeGeMat {
    // SAFETY: the model's live material
    unsafe { cppobj::counted(model_part(cu, ee_render::ge::modobj::EeGeModPtr::Materials)) }
}
fn material_set(cu: usize, field: ee_render::ge::smallobj::EeGeMatField, value: u32) {
    // SAFETY: the model's live material
    unsafe { ee_render::ge::smallobj::ee_ge_mat_set(material(cu), field, 0, value) }
}
pub(crate) fn cu_polygon_start(cu: usize) {
    material_set(cu, ee_render::ge::smallobj::EeGeMatField::PolygonStart, 0)
}
pub(crate) fn cu_polygon_length(cu: usize) {
    material_set(cu, ee_render::ge::smallobj::EeGeMatField::PolygonLength, 2)
}
pub(crate) fn cu_vertex_start(cu: usize) {
    material_set(cu, ee_render::ge::smallobj::EeGeMatField::VertexStart, 0)
}
pub(crate) fn cu_vertex_length(cu: usize) {
    material_set(cu, ee_render::ge::smallobj::EeGeMatField::VertexLength, 4)
}
/// `GetMaterial(0)->SetTexture(mTexture, gScreenIndex)`.
pub(crate) fn cu_material_texture(cu: usize) {
    let t = with_rec!(cu, CommandUnits, CuO, |r| r.mTexture);
    // SAFETY: the model's live material and the control's texture
    unsafe { ee_render::ge::smallobj::ee_ge_mat_set_texture(material(cu), t, rast::screen_index()) }
}
