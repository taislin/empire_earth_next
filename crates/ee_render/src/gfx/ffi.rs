//! The C ABI of the Graphics Thread's and the camera's math (`include/rust/ee_rust.h`), called by
//! `EECameraControl.cpp`, `RTSMouse.cpp`, `EEROUnits.cpp`, `EEUnitPicker.cpp`, `EEMiniMap.cpp`, `EEEffect2D/3D.cpp` and
//! `EERenderObject.cpp`. Every function copies its inputs before it writes an
//! output, so an output may alias an input; the terrain callbacks run while no Rust reference to a C++ object is held
//! (the inputs are copies).

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle, GeTransformation};

use crate::ge::viewport::GeViewport;
use crate::gfx::effect_batch;
use crate::gfx::minimap::{self, EeGfxMiniMapView};
use crate::gfx::mouse::{self};
use crate::gfx::raster::EeGfxRaster;
use crate::gfx::terrain::{self};
use crate::gfx::units::{self};
use crate::gfx::view;

/// The terrain mesh under the camera, as C++ callbacks over `context` (the `GETerrainMesh`).
#[derive(Clone, Copy)]
pub struct EeGfxGround {
    pub context: *mut c_void,
    /// `GetIsValidTile(UMFloorUnsigned(x), UMFloorUnsigned(y))`
    pub valid_tile: unsafe fn(context: *mut c_void, x: f32, y: f32) -> bool,
    /// `GetIsValidPoint(UMFloorUnsigned(x), UMFloorUnsigned(y))`
    pub valid_point: unsafe fn(context: *mut c_void, x: f32, y: f32) -> bool,
    /// `GetMeshZ(x, y)`
    pub mesh_z: unsafe fn(context: *mut c_void, x: f32, y: f32) -> f32,
}

/// `RTSMouse::ClampPosition`: `position` kept inside `bounds`.
pub fn ee_gfx_mouse_clamp(position: &mut Ge2DPoint, bounds: &GeRectangle) {
    *position = mouse::clamp_position(*position, bounds);
}

/// `GetScreenPoint` (`EEROUnits.cpp`): `point` to window coordinates in the game view `viewport`.
pub fn ee_gfx_units_screen_point(viewport: &GeViewport, orthographic: bool, point: Ge3DPoint) -> Ge2DPoint {
    units::screen_point(viewport, orthographic, point)
}

// ---- the unit picker (pick.rs, EEUnitPicker.cpp)

// ---- the mini map (minimap.rs, EEMiniMap.cpp)

/// `Refresh`'s view trapezoid of `viewport` through `map_to_pixel`.
pub fn ee_gfx_minimap_view(
    viewport: &GeViewport,
    orthographic: bool,
    map_to_pixel: &GeTransformation,
) -> EeGfxMiniMapView {
    minimap::view_trapezoid(viewport, orthographic, map_to_pixel)
}

// ---- the frame's view tests (view.rs, EEEffect2D/3D.cpp, EERenderObject.cpp)

/// The effects' frustum test of a sphere at `location`.
pub fn ee_gfx_effect_in_view(viewport: &GeViewport, orthographic: bool, location: Ge3DPoint, radius: f32) -> bool {
    view::effect_in_view(viewport, orthographic, location, radius)
}

// ---- the selection rings (units.rs, EEROUnits.cpp)

// ---- the ring models (models.rs, EEROUnits::LoadMedia)

// ---- the sky, the clouds and the grid mode (terrain.rs, EEROTerrain.cpp)

/// `StepGridMode`: the editor's grid mode stepped forwards or backwards through 0..17.
pub fn ee_gfx_terrain_grid_mode_step(mode: i32, backwards: bool) -> i32 {
    terrain::grid_mode_step(mode, backwards)
}

// ---- the earthquake's crack (quake.rs, EEE3DEarthquake.cpp)

// ---- the placement footprint and the labels (units.rs, EEROUnits.cpp)

// ---- the effects' quad batches and plane models (effect_batch.rs, EEEffect.cpp)

/// `BeginEffectBatches`: both batches empty with `texture` (`GETexture*`, may be null), referenced for each.
pub fn ee_gfx_effect_batches_begin(mut raster: &EeGfxRaster, texture: *mut c_void) {
    effect_batch::begin(&mut raster, texture)
}

/// `FlushEffectBatches`: what the ground batch and then the camera batch still hold, drawn.
pub fn ee_gfx_effect_batches_flush(mut raster: &EeGfxRaster) {
    effect_batch::flush_all(&mut raster)
}

/// `EndEffectBatches`: the references `begin` took dropped.
pub fn ee_gfx_effect_batches_end(mut raster: &EeGfxRaster) {
    effect_batch::end(&mut raster)
}

/// `CreatePlaneModels`, `ReleasePlaneModels` (the shared plane models).
pub fn ee_gfx_effect_planes_create(mut raster: &EeGfxRaster) {
    effect_batch::create_planes(&mut raster)
}

pub fn ee_gfx_effect_planes_release(mut raster: &EeGfxRaster) {
    effect_batch::release_planes(&mut raster)
}

// ---- the box selection (select.rs, EEUICSelectUnits.cpp)

// ---- the mini map's camera point (minimap.rs, EEUIMiniMap.cpp)
