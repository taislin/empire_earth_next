//! The rasterizer table the Rust draws call and the units' opacity host in Rust (game core lane, round 11; were
//! EERenderObject.cpp's `gEERustRaster` and its lambdas, EERasterCreateModel, EERasterCreateSubModel,
//! EERasterStoreMesh, EEEffect.cpp's batch draw, EEROUnits.cpp's bar draw, and `EEGetUnitOpacity` with its
//! `EEOpacityHost`). Each C++ call is a case of EERenderObject.cpp's `EECore9OpA` (the bar's EEROUnits.cpp's, the
//! batch's EEEffectHost.cpp's); the C++ that hands the table to ee_gfx asks [`ee_gamecpp_ro_raster`]. Only a game with
//! a window draws (the tour).

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeRectangle, GeTransformation};
use ee_render::gfx::effects::EeGfxColor;
use ee_render::gfx::fill::EeGfxOpacityHost;
use ee_render::gfx::lighting::EeGfxLighting;
use ee_render::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex};
use ee_render::gfx::raster::{EeGfxModel, EeGfxRaster, EeGfxScreenLine, EeGfxTextureLoad};

use super::render_object::{
    ee_gamecpp_ro_depth_range, ee_gamecpp_ro_draw_text, ee_gamecpp_ro_fog_factor, ee_gamecpp_ro_lighting,
    ee_gamecpp_ro_load_texture, ee_gamecpp_ro_rear_clipping, ee_gamecpp_ro_screen_line, ee_gamecpp_ro_screen_point,
};
use super::ro_units::{ee_gamecpp_ru_bar_set, ee_gamecpp_ru_label, ee_gamecpp_ru_screen_lines};
use super::P;

fn lighting(kind: EeGfxLighting) {
    ee_gamecpp_ro_lighting(kind as u32);
}
fn fog_factor(location: *const Ge3DPoint, fog: u32) -> f32 {
    ee_gamecpp_ro_fog_factor(*super::records::ref_of(location), fog)
}
fn model_draw(model: EeGfxModel, opacity: f32) -> i32 {
    if !super::ro_models::record(model, opacity) {
        super::ro_models::draw_model(model, opacity, super::rast::screen_index(), super::orthographic());
    }
    0
}
fn camera() -> GeTransformation {
    super::ro_views::snapshot().camera
}
fn camera_yaw() -> f32 {
    super::ro_views::snapshot().camera_yaw
}
fn screen_point(point: *const Ge3DPoint, x: *mut f32, y: *mut f32) {
    let (sx, sy) = ee_gamecpp_ro_screen_point(*super::records::ref_of(point));
    *super::records::ref_mut(x) = sx;
    *super::records::ref_mut(y) = sy;
}
fn draw_text(x: f32, y: f32, text: *const u8, color: EeGfxColor) {
    ee_gamecpp_ro_draw_text(x, y, text, color.red, color.green, color.blue)
}
fn create_model(polygons: u32, vertices: u32, sub_models: u32, name: *const u8, flags: u32) -> EeGfxModel {
    super::gfxops_direct::create_model(polygons, vertices, sub_models, name.cast(), flags, None) as EeGfxModel
}
fn create_sub_model(polygons: u32, vertices: u32, parent: EeGfxModel) -> EeGfxModel {
    super::gfxops_direct::create_model(polygons, vertices, 0, core::ptr::null(), 0, Some(parent as P)) as EeGfxModel
}
fn store_mesh(
    model: EeGfxModel,
    vertices: *const EeGfxMeshVertex,
    vertex_count: usize,
    triangles: *const EeGfxMeshTriangle,
    triangle_count: usize,
) {
    super::gfxops_direct::store_mesh(
        model as P,
        super::slice_from_raw(vertices, vertex_count),
        super::slice_from_raw(triangles, triangle_count),
    );
}
fn load_texture(name: *const u8, load: *const EeGfxTextureLoad) -> EeGfxModel {
    ee_gamecpp_ro_load_texture(name, super::records::ref_of(load))
}
fn draw_sky(_model: EeGfxModel, _sorted: bool) -> i32 {
    0
}
fn texture_32bit() -> bool {
    super::screen_flag(6, false)
}
fn bar_set(which: u32, rect: *const GeRectangle, colors: *const EeGfxColor) {
    ee_gamecpp_ru_bar_set(which, rect, colors);
}
fn bar_draw(which: u32) -> i32 {
    if let Some(slot) = ee_render::renderer::world2d::BarSlot::from_index(which) {
        super::ro_models::bar_draw(slot);
    }
    0
}
fn screen_lines(lines: *const EeGfxScreenLine, count: u32, start_u: f32, end_u: f32) -> i32 {
    ee_gamecpp_ru_screen_lines(super::slice_from_raw(lines, count as usize), start_u, end_u)
}
#[allow(clippy::too_many_arguments)]
fn label(
    text: *const u8,
    x: f32,
    y: f32,
    color: EeGfxColor,
    font: u32,
    view: *const GeRectangle,
    strip: *const GeRectangle,
    bottom: f32,
) {
    ee_gamecpp_ru_label(text, x, y, color, font, view, strip, bottom)
}
fn camera_inverse() -> GeTransformation {
    super::records::at_head_mut::<ee_render::ge::viewport::GeViewport>(super::rast::frame_viewport() as P, 0)
        .camera_inverse
}
fn camera_pitch() -> f32 {
    super::ro_views::snapshot().camera_pitch
}
/// `gRasterizer->Draw(polygons, count / 2, vertices, count, texture, ...)`: the flushed batch recorded into the
/// effects' pass.
fn batch_draw(
    batch: ee_render::renderer::effects::EffectBatchKind,
    vertices: &[ee_render::renderer::effects::EffectVertex],
    texture: EeGfxModel,
) -> i32 {
    super::ro_models::record_batch(batch, vertices, texture as usize);
    0
}
fn screen() -> u32 {
    super::rast::screen_index() as u32
}
fn rasterizer(base: *mut *mut c_void) -> *mut c_void {
    let (ge, dx7) = super::rast::rasterizer_objects();
    // SAFETY: the caller's out pointer
    *super::records::at_head_mut::<*mut c_void>(base as usize, 0) = ge.cast();
    dx7.cast()
}

/// The rasterizer as the Rust draws call it, on the current screen (was `gEERustRaster`).
static RASTER: EeGfxRaster = EeGfxRaster {
    lighting,
    fog_factor,
    model_draw,
    camera,
    depth_range: ee_gamecpp_ro_depth_range,
    camera_yaw,
    screen_point,
    draw_text,
    create_model,
    create_sub_model,
    store_mesh,
    load_texture,
    screen_line: ee_gamecpp_ro_screen_line,
    rear_clipping: ee_gamecpp_ro_rear_clipping,
    draw_sky,
    texture_32bit,
    bar_set,
    bar_draw,
    screen_lines,
    label,
    camera_inverse,
    camera_pitch,
    batch_draw,
    screen,
    rasterizer,
};

/// The raster table (the C++ hands it to ee_gfx's plane models and ground shadows).
pub fn ee_gamecpp_ro_raster() -> &'static EeGfxRaster {
    &RASTER
}

// ---- the units' opacity (ee_gfx fill.rs EeGfxOpacityHost; was EERenderObject.cpp's EEOpacity*)

fn opacity_own(_: *mut c_void, complex: u64, translucent: bool, opacity: *mut f32) -> bool {
    crate::gamecpp::sim_calls::ck_translucent(complex as usize, opacity as usize as u64, translucent) != 0
}
fn opacity_land_building(_: *mut c_void, class: u64) -> bool {
    crate::gamecpp::gameops_direct::uc_is_land_building(class as P, &[], &[]) != 0
}
/// `unit->GetModel()->mModels[index]`.
fn unit_model_part(unit: u64, index: u32) -> usize {
    let object = crate::gamecpp::gameops_direct::un_get_model(unit as P, &[], &[]) as usize;
    ee_render::gfx::effect_reads::Gobj(object).model(index as usize)
}
fn opacity_model_center(_: *mut c_void, unit: u64, index: u32) -> Ge3DPoint {
    ee_render::gfx::effect_reads::model_center(unit_model_part(unit, index))
}
fn opacity_model_radius(_: *mut c_void, unit: u64, index: u32, frame: u32) -> f32 {
    ee_render::gfx::effect_reads::model_radius(unit_model_part(unit, index), frame as usize)
}
fn opacity_physical_scale(_: *mut c_void, complex: u64) -> f32 {
    super::physical_scale(complex as P)
}
fn opacity_physical_frame(_: *mut c_void, complex: u64) -> u32 {
    super::physical_frame(complex as P)
}
fn opacity_mesh_z(_: *mut c_void, x: f32, y: f32) -> f32 {
    super::rast::world_terrain().mesh_z(x, y)
}

/// EERenderObject::GetUnitOpacity: a unit's opacity this frame (see-through modes, its own fade, buildings fading in
/// front of the near clipping plane); whether it is drawn translucent.
pub(super) fn unit_opacity(unit: P, show_hidden: i32, opacity: *mut f32) -> bool {
    let host = EeGfxOpacityHost {
        context: std::ptr::null_mut(),
        own: opacity_own,
        land_building: opacity_land_building,
        model_center: opacity_model_center,
        model_radius: opacity_model_radius,
        physical_scale: opacity_physical_scale,
        physical_frame: opacity_physical_frame,
        mesh_z: opacity_mesh_z,
    };
    let viewport = super::rast::game_viewport();
    let cinematic = super::records::g_fields().mInCinematic;
    let orthographic = super::global_objects::with_pref(|p| p.mB5D6);
    super::gfxops_direct::fill_unit_opacity(unit as u64, show_hidden, cinematic, orthographic, viewport, &host, opacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_one_static() {
        assert!(std::ptr::eq(ee_gamecpp_ro_raster(), &RASTER));
    }
}
