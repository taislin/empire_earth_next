//! The rasterizer's render states set by Rust directly (game core lane, round 13): the Graphics Thread's host
//! cases that only called a `GERasterizer` member forwarding to the rasterizer's Rust objects (lle/GERasterizer.h:
//! `SetFog`, `SetLighting`, `SetZBuffer`, ..., `ClearZBuffer`, `Clear`, `GetFog`) are calls of those objects'
//! functions here. [`rast`] asks the host once for the current rasterizer's two objects and the screen
//! (`gRasterizer`, `gScreenIndex`); each method is the member's one statement. Only a game with a window draws (the
//! tour). The textures' stage setters and `Reference` likewise (`tex_*`), and the
//! terrain mesh's reads (`mesh_*`).

use std::ffi::c_void;

use ee_base::math::types::GeRectangle;
use ee_render::dx7::draw_ffi::{
    ee_dx7r_draw_grid_lines, ee_dx7r_draw_terrain, ee_dx7r_draw_terrain_grid, ee_dx7r_draw_terrain_highlight,
    ee_dx7r_draw_water, ee_dx7r_light_terrain, ee_dx7r_transform_to_camera,
};
use ee_render::dx7::rastobj::{
    ee_dx7r_card_flag, ee_dx7r_clear, ee_dx7r_deactivate, ee_dx7r_set, ee_dx7r_set_blending, ee_dx7r_set_color,
    ee_dx7r_set_culling, ee_dx7r_set_float, ee_dx7r_set_fog_range, ee_dx7r_set_viewport, ee_dx7r_show_scene,
    ee_dx7r_video_memory, EeDx7RastColor, EeDx7RastSet, EeDx7Rasterizer,
};
use ee_render::ge::cppobj;
use ee_render::ge::rastobj::{
    ee_ge_rast_get, ee_ge_rast_ripple_values, ee_ge_rast_screen, ee_ge_rast_screen_set, ee_ge_rast_set, EeGeRastColor,
    EeGeRastScreen, EeGeRastState, EeGeRastVal, EeGeRasterizer,
};
pub(crate) use ee_render::ge::texobj_tex::EeGeTexStageField as TexStage;
use ee_render::ge::texobj_tex::{ee_ge_tex_set_stage, ee_ge_tex_set_stage_bias, EeGeTexture};
use ee_render::ge::tmobj::{ee_ge_tm_get, ee_ge_tm_visible_row_parts, EeGeTerrainMesh, EeGeTmVal};
use ee_render::gestate::{GEBlendFactor, GECompareFunction, GECullMode, GEZBufferMode};
use ee_render::geval::viewport::GeViewport;
use ee_sim::terrain::TerrainField;

/// `kZBufferDisabled`.
pub(crate) const Z_BUFFER_DISABLED: u32 = GEZBufferMode::kZBufferDisabled as u32;
/// `kZBufferTestOnly`.
pub(crate) const Z_BUFFER_TEST_ONLY: u32 = GEZBufferMode::kZBufferTestOnly as u32;
/// `kCompareLess`.
#[cfg_attr(test, allow(dead_code))] // (the command units' arrow, screens cu_direct.rs, not built for the tests)
pub(crate) const COMPARE_LESS: u32 = GECompareFunction::kCompareLess as u32;
/// `kCompareLessEqual`.
pub(crate) const COMPARE_LESS_EQUAL: u32 = GECompareFunction::kCompareLessEqual as u32;
/// `kCullNone`.
pub(crate) const CULL_NONE: u32 = GECullMode::kCullNone as u32;
/// `kBlendSrcAlpha`.
pub(crate) const BLEND_SRC_ALPHA: u32 = GEBlendFactor::kBlendSrcAlpha as u32;
/// `kBlendInvSrcAlpha`.
pub(crate) const BLEND_INV_SRC_ALPHA: u32 = GEBlendFactor::kBlendInvSrcAlpha as u32;

/// The current rasterizer's Rust objects (`mDX7`, `mRust`) and the current screen.
#[derive(Clone, Copy)]
pub(crate) struct Rast {
    dx7: *mut EeDx7Rasterizer,
    ge: *mut EeGeRasterizer,
    screen: u32,
}

/// `GERasterizer`'s members (lle/GERasterizer.h, whose static_assert checks this layout): `URust<EeGeRasterizer>
/// mRust`, `EeDx7Rasterizer* mDX7`.
#[repr(C)]
struct GeRasterizerCxx {
    ge: *mut EeGeRasterizer,
    dx7: *mut EeDx7Rasterizer,
}

/// `gRasterizer`'s two Rust objects (`mRust`, `mDX7`); null before the start-up selects one.
pub(crate) fn rasterizer_objects() -> (*mut EeGeRasterizer, *mut EeDx7Rasterizer) {
    objects_of(super::globals::get!(gRasterizer))
}

/// A `GERasterizer*`'s two Rust objects (null for null).
fn objects_of(rasterizer: *mut c_void) -> (*mut EeGeRasterizer, *mut EeDx7Rasterizer) {
    let cxx = rasterizer as *const GeRasterizerCxx;
    if cxx.is_null() {
        return (std::ptr::null_mut(), std::ptr::null_mut());
    }
    // SAFETY: the live GERasterizer's two pointer members
    unsafe { ((*cxx).ge, (*cxx).dx7) }
}

/// `gScreenIndex` (a reference to the preferences' `mScreenID`: global_objects.rs).
pub(crate) fn screen_index() -> u32 {
    super::records::settings().mScreenID as u32
}

/// `gRasterizer` on `gScreenIndex`.
pub(crate) fn rast() -> Rast {
    rast_on(screen_index())
}

/// A `GERasterizer*` (one of `GERasterizer::GetRasterizer`'s) on a screen.
pub(crate) fn rast_of(rasterizer: *mut c_void, screen: u32) -> Rast {
    let (ge, dx7) = objects_of(rasterizer);
    Rast { dx7, ge, screen }
}

/// `gRasterizer` on a screen.
pub(crate) fn rast_on(screen: u32) -> Rast {
    let (ge, dx7) = rasterizer_objects();
    Rast { dx7, ge, screen }
}

impl Rast {
    fn screen_state_mut<'a>(self) -> &'a mut EeGeRastScreen {
        // SAFETY: the live rasterizer's screen record (read before the next state call)
        unsafe { &mut *ee_ge_rast_screen(self.ge, self.screen) }
    }
    fn screen_state<'a>(self) -> &'a EeGeRastScreen {
        self.screen_state_mut()
    }
    fn set_screen_state(self, state: EeGeRastState, value: isize) {
        // SAFETY: the live rasterizer
        unsafe { ee_ge_rast_screen_set(self.ge, self.screen, state, value) }
    }
    fn set_float(self, ambient: bool, value: f32) {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_set_float(self.dx7, ambient, value, self.screen) }
    }
    fn get_val(self, val: EeGeRastVal) -> isize {
        // SAFETY: the live rasterizer
        unsafe { ee_ge_rast_get(self.ge, val) }
    }
    fn clear(self, rectangle: &GeRectangle, color: Option<&EeGeRastColor>, z: f32) {
        let r = rectangle as *const GeRectangle as *const [f32; 4];
        let c = color.map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: the live rasterizer; a GERectangle is four floats
        unsafe { ee_dx7r_clear(self.dx7, r, c, z, self.screen) };
    }
    /// `GetPrimarySurface(screen)`: the screen's primary `GESurface*`.
    pub(crate) fn primary_surface(self) -> *mut c_void {
        self.screen_state().primary_surface
    }
    /// `GetSecondarySurface(screen)`: the screen's secondary `GESurface*`.
    #[cfg_attr(test, allow(dead_code))] // (won_glue.rs's game host, not built for the tests)
    pub(crate) fn secondary_surface(self) -> *mut c_void {
        self.screen_state().secondary_surface
    }
    fn set(self, which: EeDx7RastSet, value: u32) {
        // SAFETY: the live rasterizer, on the graphics thread
        unsafe { ee_dx7r_set(self.dx7, which, value as u32, self.screen) }
    }
    fn set_color(self, which: EeDx7RastColor, rgb: &[f32]) {
        let color = EeGeRastColor { red: rgb[0], green: rgb[1], blue: rgb[2] };
        // SAFETY: the live rasterizer; the colour outlives the call
        unsafe { ee_dx7r_set_color(self.dx7, which, &color, self.screen) }
    }
    /// `SetFog`.
    pub(crate) fn set_fog(self, state: u32) {
        self.set(EeDx7RastSet::Fog, state)
    }
    /// `GetFog`.
    pub(crate) fn fog(self) -> u32 {
        self.screen_state().fog_state as u32
    }
    /// `SetFogColor(GEColor(rgb))`.
    pub(crate) fn set_fog_color(self, rgb: &[f32]) {
        self.set_color(EeDx7RastColor::Fog, rgb)
    }
    /// `SetFogRange`.
    pub(crate) fn set_fog_range(self, start: f32, end: f32) {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_set_fog_range(self.dx7, start, end, self.screen) }
    }
    /// `SetFogType` (only recorded in the screen's state).
    pub(crate) fn set_fog_type(self, kind: u32) {
        self.set_screen_state(EeGeRastState::FogType, kind as isize)
    }
    /// `SetProjectionMode` (only recorded in the screen's state).
    pub(crate) fn set_projection_mode(self, mode: u32) {
        self.set_screen_state(EeGeRastState::ProjectionMode, mode as isize)
    }
    /// `SetAmbientColor(GEColor(rgb))`.
    pub(crate) fn set_ambient_color(self, rgb: &[f32]) {
        self.set_color(EeDx7RastColor::Ambient, rgb)
    }
    /// `SetAmbientIntensity`.
    pub(crate) fn set_ambient_intensity(self, intensity: f32) {
        self.set_float(true, intensity)
    }
    /// `SetAlphaTestingRefValue`.
    pub(crate) fn set_alpha_ref(self, value: f32) {
        self.set_float(false, value)
    }
    /// `GetAlphaTestingRefValue`.
    pub(crate) fn alpha_ref(self) -> f32 {
        self.screen_state().alpha_testing_ref_value
    }
    /// `RemoveAllLights`.
    pub(crate) fn remove_all_lights(self) {
        // SAFETY: the live rasterizer
        unsafe { ee_render::dx7::rastobj::EeDx7Rasterizer::remove_all_lights(self.dx7, self.screen) };
    }
    /// `SetLighting`.
    pub(crate) fn set_lighting(self, state: u32) {
        self.set(EeDx7RastSet::Lighting, state)
    }
    /// `SetColorKeying`.
    pub(crate) fn set_color_keying(self, state: u32) {
        self.set(EeDx7RastSet::ColorKeying, state)
    }
    /// `SetShading`.
    pub(crate) fn set_shading(self, state: u32) {
        self.set(EeDx7RastSet::Shading, state)
    }
    /// `SetSpecular`.
    pub(crate) fn set_specular(self, state: u32) {
        self.set(EeDx7RastSet::Specular, state)
    }
    /// `SetDithering`.
    pub(crate) fn set_dithering(self, state: u32) {
        self.set(EeDx7RastSet::Dithering, state)
    }
    /// `SetAntiAliasing`.
    pub(crate) fn set_anti_aliasing(self, state: u32) {
        self.set(EeDx7RastSet::AntiAliasing, state)
    }
    /// `SetAlphaTesting`.
    pub(crate) fn set_alpha_testing(self, state: u32) {
        self.set(EeDx7RastSet::AlphaTesting, state)
    }
    /// `SetAlphaTestingCompareState`.
    pub(crate) fn set_alpha_compare(self, compare: u32) {
        self.set(EeDx7RastSet::AlphaTestingCompareState, compare)
    }
    /// `SetWaitForVSync` (only recorded in the screen's state).
    pub(crate) fn set_wait_for_vsync(self, state: bool) {
        self.set_screen_state(EeGeRastState::WaitForVSync, state as isize)
    }
    /// `SetWaterRippleEffect`.
    pub(crate) fn set_water_ripple(self, ripple: &[f32; 3]) {
        // SAFETY: the live rasterizer
        unsafe { ee_ge_rast_ripple_values(self.ge, ripple[0], ripple[1], ripple[2]) }
    }
    /// `ShowScene`.
    pub(crate) fn show_scene(self) -> i32 {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_show_scene(self.dx7, self.screen) }
    }
    /// `Activate`.
    pub(crate) fn activate(self) -> i64 {
        // SAFETY: the live rasterizer
        unsafe { ee_render::ge::rastobj::EeGeRasterizer::activate(self.ge) as i64 }
    }
    /// `Deactivate`.
    pub(crate) fn deactivate(self) -> i32 {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_deactivate(self.dx7) }
    }
    /// `GetIsActivated`.
    pub(crate) fn is_activated(self) -> bool {
        self.get_val(EeGeRastVal::IsActivated) != 0
    }
    /// `GetScreenCount`.
    pub(crate) fn screen_count(self) -> u32 {
        self.get_val(EeGeRastVal::ScreenCount) as u32
    }
    /// `GetName()`: the rasterizer's name (its C++ `UString`'s bytes).
    pub(crate) fn name(self) -> Vec<u8> {
        ustring_bytes(self.get_val(EeGeRastVal::Name) as *const c_void)
    }
    /// `GetScreen(screen)`: the screen's `GEScreen*`.
    pub(crate) fn screen_object(self) -> *mut c_void {
        self.screen_state().screen
    }
    /// `GetRenderTarget(screen)`: the screen's render target `GESurface*`.
    pub(crate) fn render_target(self) -> *mut c_void {
        self.screen_state().render_target
    }
    /// `GetIsScreenActivated(screen)`.
    #[cfg_attr(test, allow(dead_code))] // (the editor form, screens editor_sefmx_direct.rs, not built for the tests)
    pub(crate) fn is_screen_activated(self) -> bool {
        self.screen_state().is_screen_activated
    }
    /// `GetTotalVideoMemory(screen, out)` -> (the result, the bytes).
    pub(crate) fn total_video_memory(self) -> (i32, u32) {
        let mut bytes: u32 = 0;
        // SAFETY: the live rasterizer; our output
        let r = unsafe { ee_dx7r_video_memory(self.dx7, self.screen, true, &mut bytes) };
        (r, bytes)
    }
    /// `SetScreenID`.
    pub(crate) fn set_screen_id(self, id: u32) {
        // SAFETY: the live rasterizer
        unsafe { ee_ge_rast_set(self.ge, EeGeRastVal::ScreenId, id as isize) }
    }
    /// `SetShadingColorSource`.
    pub(crate) fn set_shading_color_source(self, source: u32) {
        self.set(EeDx7RastSet::ShadingColorSource, source)
    }
    /// `SetZBuffer`.
    pub(crate) fn set_z_buffer(self, mode: u32) {
        self.set(EeDx7RastSet::ZBuffer, mode)
    }
    /// `SetZCompare`.
    pub(crate) fn set_z_compare(self, compare: u32) {
        self.set(EeDx7RastSet::ZCompare, compare)
    }
    /// `SetCulling` (every screen's).
    pub(crate) fn set_culling(self, mode: u32) {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_set_culling(self.dx7, mode as u32) }
    }
    /// `SetBlending`.
    pub(crate) fn set_blending(self, source: u32, destination: u32) {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_set_blending(self.dx7, source as u32, destination as u32, self.screen) }
    }
    /// `ClearZBuffer(z, rectangle)`.
    pub(crate) fn clear_z(self, z: f32, rectangle: &GeRectangle) {
        self.clear(rectangle, None, z);
    }
    /// `Clear(GEColor(0, 0, 0), rectangle)`.
    pub(crate) fn clear_black(self, rectangle: &GeRectangle) {
        let black = EeGeRastColor { red: 0.0, green: 0.0, blue: 0.0 };
        self.clear(rectangle, Some(&black), 0.0);
    }
    /// `GetDirtyRectangleSupport`.
    pub(crate) fn dirty_rectangle_support(self) -> bool {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_card_flag(self.dx7, self.screen, true) }
    }
    /// `Light(mesh)`: the visible terrain's vertices lit.
    pub(crate) fn light_terrain(self, mesh: *const EeGeTerrainMesh, terrain: &TerrainField) {
        // SAFETY: the live rasterizer and a live map's mesh
        unsafe { ee_dx7r_light_terrain(self.dx7, self.screen, mesh.cast_mut(), terrain) }
    }
    /// `Draw(mesh, orthographic)`: the visible terrain.
    pub(crate) fn draw_terrain(self, mesh: *const EeGeTerrainMesh, terrain: &TerrainField, orthographic: bool) {
        // SAFETY: the live rasterizer and a live map's mesh
        unsafe { ee_dx7r_draw_terrain(self.dx7, self.screen, mesh.cast_mut(), terrain, orthographic) };
    }
    /// `DrawWater(mesh, orthographic)`.
    pub(crate) fn draw_water(self, mesh: *const EeGeTerrainMesh, terrain: &TerrainField, orthographic: bool) {
        // SAFETY: the live rasterizer and a live map's mesh
        unsafe { ee_dx7r_draw_water(self.dx7, self.screen, mesh.cast_mut(), terrain, orthographic) };
    }
    /// `DrawTerrainGrid(mesh, orthographic)`.
    pub(crate) fn draw_terrain_grid(self, mesh: *const EeGeTerrainMesh, terrain: &TerrainField, orthographic: bool) {
        // SAFETY: the live rasterizer and a live map's mesh
        unsafe { ee_dx7r_draw_terrain_grid(self.dx7, self.screen, mesh.cast_mut(), terrain, orthographic) };
    }
    /// `DrawTerrainHighlight(mesh, rectangle, orthographic, colour, opacity)`: `rectangle` is a `U2DRectangle<long>`'s
    /// members (bottom, left, right, top).
    pub(crate) fn draw_terrain_highlight(
        self,
        mesh: *const EeGeTerrainMesh,
        terrain: &TerrainField,
        rectangle: &[i32; 4],
        color: &[f32; 3],
        opacity: f32,
        orthographic: bool,
    ) {
        // SAFETY: the live rasterizer, a live map's mesh; the rectangle and colour outlive the call
        unsafe {
            ee_dx7r_draw_terrain_highlight(
                self.dx7,
                self.screen,
                mesh.cast_mut(),
                terrain,
                rectangle.as_ptr(),
                color.as_ptr(),
                opacity,
                orthographic,
            )
        };
    }
    /// `DrawGridLines(mesh, runs, texture, width, orthographic)`: each run is four longs.
    pub(crate) fn draw_grid_lines(
        self,
        mesh: *const EeGeTerrainMesh,
        terrain: &TerrainField,
        runs: &[[i32; 4]],
        texture: usize,
        width: f32,
        orthographic: bool,
    ) {
        // SAFETY: the live rasterizer, a live map's mesh; the runs outlive the call
        unsafe {
            ee_dx7r_draw_grid_lines(
                self.dx7,
                self.screen,
                mesh.cast_mut(),
                terrain,
                runs.as_ptr(),
                runs.len(),
                texture as *mut c_void,
                width,
                orthographic,
            )
        };
    }
    /// `TransformToCamera(mesh, viewport, scale, water_only, orthographic)`.
    pub(crate) fn transform_to_camera(
        self,
        mesh: *const EeGeTerrainMesh,
        terrain: &TerrainField,
        viewport: *const GeViewport,
        scale: f32,
        water_only: bool,
        orthographic: bool,
    ) {
        // SAFETY: the live rasterizer, a live map's mesh and viewport
        unsafe {
            ee_dx7r_transform_to_camera(
                self.dx7,
                mesh.cast_mut(),
                terrain,
                viewport.cast(),
                scale,
                water_only,
                orthographic,
            )
        }
    }
    /// `SetViewport(viewport)`.
    pub(crate) fn set_viewport(self, viewport: *const GeViewport) {
        // SAFETY: the live rasterizer and viewport
        unsafe { ee_dx7r_set_viewport(self.dx7, viewport.cast(), self.screen) }
    }
    /// `GetLighting(screen)`, `GetZBuffer(screen)`, `GetZCompare(screen)`.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn lighting(self) -> u32 {
        self.screen_state().lighting
    }
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn z_buffer(self) -> u32 {
        self.screen_state().z_buffer
    }
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn z_compare(self) -> u32 {
        self.screen_state().z_compare
    }
    /// `GetAmbientColor()` (the set colour, not the computed one).
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn ambient_color(self) -> [f32; 3] {
        // SAFETY: the live rasterizer's colour
        let c = unsafe { &*ee_render::ge::rastobj::ee_ge_rast_color(self.ge, false) };
        [c.red, c.green, c.blue]
    }
    /// `GetAmbientIntensity()`.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn ambient_intensity(self) -> f32 {
        // SAFETY: the live rasterizer
        unsafe { ee_render::ge::rastobj::ee_ge_rast_ambient_intensity(self.ge) }
    }
    /// `Draw(model, screen, opacity, orthographic)`.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn draw_model(self, model: usize, opacity: f32, orthographic: bool) -> i32 {
        // SAFETY: the live rasterizer and model
        unsafe {
            ee_render::dx7::draw_ffi::ee_dx7r_draw_model(self.dx7, self.screen, model as _, opacity, orthographic)
        }
    }
    /// `Draw(bitmap, screen)` of a `GEBitmap*` (its Rust bitmap's, read in place).
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn draw_bitmap(self, bitmap: usize) -> i32 {
        // SAFETY: the live rasterizer; a live GEBitmap (or NULL)
        unsafe { ee_render::dx7::draw_ffi::ee_dx7r_draw_bitmap(self.dx7, self.screen, cppobj::counted(bitmap)) }
    }
    /// `&GetViewport()`: the screen's viewport.
    pub(crate) fn viewport(self) -> *mut GeViewport {
        &mut self.screen_state_mut().viewport
    }
}

// ---- the viewports (GEViewport's inline members over its Rust record)

/// `&gViewport`: the game's viewport (its storage is Rust's: global_objects.rs).
pub(crate) fn game_viewport() -> *mut GeViewport {
    super::global_objects::gViewport.as_mut_ptr().cast()
}

/// `&gU4E8F08`: the frame's copy of the game's viewport (the units', the picker's and the command units').
pub(crate) fn frame_viewport() -> *mut GeViewport {
    static FRAME_VIEWPORT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let addr = *FRAME_VIEWPORT.get_or_init(|| {
        let ptr = Box::into_raw(Box::new(std::mem::MaybeUninit::<GeViewport>::uninit())).cast::<GeViewport>();
        // SAFETY: one-time initialization before any caller reads FRAME_VIEWPORT.
        ee_render::geval::viewport_ffi::ee_ge_viewport_default(unsafe { &mut *ptr });
        ptr as usize
    });
    std::ptr::with_exposed_provenance_mut(addr)
}

fn viewport_ref<'a>(viewport: *const GeViewport) -> &'a GeViewport {
    // SAFETY: a live viewport
    unsafe { &*viewport }
}

/// `viewport.GetViewRectangle()`.
pub(crate) fn view_rectangle(viewport: *const GeViewport) -> GeRectangle {
    viewport_ref(viewport).view_rectangle
}

/// `viewport.GetRearClippingDistance()`.
pub(crate) fn rear_clipping(viewport: *const GeViewport) -> f32 {
    viewport_ref(viewport).rear_clipping_distance
}

// ---- a texture's stage (GETexture's inline setters over its Rust object; the stage argument is unused)

/// `texture->SetStage<Field>Mode(mode, -1)`.
pub(crate) fn tex_stage(texture: usize, field: TexStage, mode: i64) {
    // SAFETY: a live GETexture (its Rust object after the reference count)
    unsafe { ee_ge_tex_set_stage(cppobj::counted::<EeGeTexture>(texture), field, mode as u32) }
}

/// `texture->SetStageMipMapBias(bias, -1)`.
pub(crate) fn tex_mip_bias(texture: usize, bias: f32) {
    // SAFETY: a live GETexture
    unsafe { ee_ge_tex_set_stage_bias(cppobj::counted::<EeGeTexture>(texture), bias) }
}

/// `texture->Reference()`.
pub(crate) fn tex_reference(texture: usize) {
    // SAFETY: a live GETexture
    unsafe { cppobj::reference(texture) }
}

// ---- the terrain mesh (GETerrainMesh's inline members over its Rust object)

/// A map's terrain mesh (`map->mTerrainMesh`'s Rust object).
pub(crate) fn mesh_of(map: usize) -> *const EeGeTerrainMesh {
    // SAFETY: a live map's record; its GETerrainMesh (no vtable) is the one pointer to its Rust object
    unsafe { *(crate::rts::map::map_ref(map).terrain_mesh_handle() as *const *const EeGeTerrainMesh) }
}

/// The world's terrain mesh (`gWorld.mMap->mTerrainMesh`).
pub(crate) fn world_mesh() -> *const EeGeTerrainMesh {
    mesh_of(super::map::world_map())
}

/// A map's terrain (`map->mTerrainMesh`'s height field: the map's own).
pub(crate) fn terrain_of(map: usize) -> &'static TerrainField {
    // SAFETY: a live map's record (the maps' transitional handles, as `map_ref`'s other readers)
    unsafe { &crate::rts::map::map_ref(map).terrain }
}

/// A map's terrain, to edit.
pub(crate) fn terrain_of_mut<'a>(map: usize) -> &'a mut TerrainField {
    // SAFETY: as above; the edits run where the map's other edits run (the simulation, the editor)
    unsafe { &mut crate::rts::map::map_mut(map).terrain }
}

/// The world's map's terrain (`gWorld.mMap->mTerrainMesh`).
pub(crate) fn world_terrain() -> &'static TerrainField {
    terrain_of(super::map::world_map())
}

fn mesh_get(mesh: *const EeGeTerrainMesh, val: EeGeTmVal) -> usize {
    // SAFETY: a live map's mesh
    unsafe { ee_ge_tm_get(mesh, val) as usize }
}

/// `GetNumVisibleTileRows()`.
pub(crate) fn mesh_visible_rows(mesh: *const EeGeTerrainMesh) -> usize {
    mesh_get(mesh, EeGeTmVal::VisibleTileRows)
}

/// `GetVisibleTileRow(row)`: its y, first and last x.
pub(crate) fn mesh_visible_row(mesh: *const EeGeTerrainMesh, row: usize) -> [i32; 3] {
    let mut out: [i32; 3] = [0; 3];
    let [y, first, last] = &mut out;
    // SAFETY: a live map's mesh; row is below the count
    unsafe { ee_ge_tm_visible_row_parts(mesh, row as u32, y, first, last) };
    out
}

/// `NumSpaceCliffTextures()`.
pub(crate) fn mesh_cliff_textures(mesh: *const EeGeTerrainMesh) -> usize {
    mesh_get(mesh, EeGeTmVal::SpaceCliffTextureCount)
}

/// The bytes of a C++ `UString` (none for NULL).
pub(crate) fn ustring_bytes(s: *const c_void) -> Vec<u8> {
    if s.is_null() {
        return Vec::new();
    }
    // SAFETY: a live UString record
    unsafe { (*(s as *const ee_base::ustring::EeUString)).as_bytes().to_vec() }
}

/// `GEScreen`'s members (lle/GEScreen.h, no vtable): the texture manager, the rasterizer index, `mDX7`.
#[repr(C)]
struct GeScreenCxx {
    texture_manager: *mut c_void,
    rasterizer_index: u32,
    dx7: *mut ee_render::dx7::scrobj::EeDx7Screen,
}

/// A `GEScreen*`'s screen object (`mDX7`; NULL for NULL).
pub(crate) fn screen_dx7(screen: *mut c_void) -> *mut ee_render::dx7::scrobj::EeDx7Screen {
    if screen.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: a live GEScreen
    unsafe { (*(screen as *const GeScreenCxx)).dx7 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_the_headers() {
        // include/rust/render/gestate.h
        assert_eq!((Z_BUFFER_DISABLED, Z_BUFFER_TEST_ONLY), (0, 2));
        assert_eq!(COMPARE_LESS_EQUAL, 2);
        assert_eq!(CULL_NONE, 0);
        assert_eq!((BLEND_SRC_ALPHA, BLEND_INV_SRC_ALPHA), (4, 5));
    }

    #[test]
    fn a_rectangle_is_four_floats() {
        // ee_dx7r_clear reads the GERectangle as float[4]
        assert_eq!(std::mem::size_of::<GeRectangle>(), std::mem::size_of::<[f32; 4]>());
        assert_eq!(std::mem::align_of::<GeRectangle>(), std::mem::align_of::<[f32; 4]>());
    }
}
