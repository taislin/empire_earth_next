//! The rasterizer's render states set by Rust directly (game core lane, round 13): the Graphics Thread's host
//! cases that only called a `GERasterizer` member forwarding to the rasterizer's Rust objects (lle/GERasterizer.h:
//! `SetFog`, `SetLighting`, `SetZBuffer`, ..., `ClearZBuffer`, `Clear`, `GetFog`) are calls of those objects'
//! functions here. [`rast`] asks the host once for the current rasterizer's two objects and the screen
//! (`gRasterizer`, `gScreenIndex`); each method is the member's one statement. Only a game with a window draws (the
//! tour). The textures' stage setters and `Reference` likewise (`tex_*`), and the
//! terrain render state's reads.

use std::ffi::c_void;

use ee_base::math::types::GeRectangle;
use ee_render::dx7::rastobj::{ee_dx7r_deactivate, ee_dx7r_video_memory, EeDx7Rasterizer};
use ee_render::ge::cppobj;
use ee_render::ge::rastobj::{
    ee_ge_rast_get, ee_ge_rast_set, EeGeRastColor, EeGeRastScreen, EeGeRastState, EeGeRastVal, EeGeRasterizer,
};
pub(crate) use ee_render::ge::texobj_tex::EeGeTexStageField as TexStage;
use ee_render::ge::texobj_tex::{ee_ge_tex_set_stage, ee_ge_tex_set_stage_bias, EeGeTexture};
use ee_render::gestate::{GEBlendFactor, GECompareFunction, GECullMode, GEZBufferMode};
use ee_render::geval::viewport::GeViewport;
use ee_render::renderer::scene_state::SceneState;
use ee_render::renderer::terrain_state::TerrainRender;
use ee_sim::terrain::TerrainField;

/// `kZBufferDisabled`.
#[cfg(test)]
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
pub(crate) fn objects_of(rasterizer: *mut c_void) -> (*mut EeGeRasterizer, *mut EeDx7Rasterizer) {
    if rasterizer.is_null() {
        return (std::ptr::null_mut(), std::ptr::null_mut());
    }
    let cxx = super::records::ref_of(rasterizer.cast::<GeRasterizerCxx>());
    (cxx.ge, cxx.dx7)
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

enum RastCmd<'a> {
    ReadScreen(Rast, &'a mut dyn FnMut(&EeGeRastScreen)),
    SetScreenState(Rast, EeGeRastState, isize),
    GetVal(Rast, EeGeRastVal),
    ShowScene(Rast),
    Activate(Rast),
    Deactivate(Rast),
    VideoMemory(Rast, &'a mut u32),
    SetScreenId(Rast, u32),
    TexStage(usize, TexStage, u32),
    TexMipBias(usize, f32),
}

fn exec(cmd: RastCmd<'_>) -> isize {
    // SAFETY: live rasterizer/texture/terrain-mesh objects owned by the game globals
    unsafe {
        match cmd {
            RastCmd::ReadScreen(r, read) => {
                read((*r.ge).screen(r.screen));
                0
            }
            RastCmd::SetScreenState(r, state, value) => {
                (*r.ge).screen_mut(r.screen).set_state(state, value);
                0
            }
            RastCmd::GetVal(r, val) => ee_ge_rast_get(r.ge, val),
            RastCmd::ShowScene(r) => EeDx7Rasterizer::show_scene(r.dx7, r.screen) as isize,
            RastCmd::Activate(r) => ee_render::ge::rastobj::EeGeRasterizer::activate(r.ge) as isize,
            RastCmd::Deactivate(r) => ee_dx7r_deactivate(r.dx7) as isize,
            RastCmd::VideoMemory(r, out) => ee_dx7r_video_memory(r.dx7, r.screen, true, out) as isize,
            RastCmd::SetScreenId(r, id) => {
                ee_ge_rast_set(r.ge, EeGeRastVal::ScreenId, id as isize);
                0
            }
            RastCmd::TexStage(tex, field, mode) => {
                ee_ge_tex_set_stage(cppobj::counted::<EeGeTexture>(tex), field, mode);
                0
            }
            RastCmd::TexMipBias(tex, bias) => {
                ee_ge_tex_set_stage_bias(cppobj::counted::<EeGeTexture>(tex), bias);
                0
            }
        }
    }
}

impl Rast {
    pub(crate) fn dx7(&self) -> &EeDx7Rasterizer {
        assert!(!self.dx7.is_null(), "rasterizer not initialized");
        super::records::ref_of(self.dx7)
    }

    fn update_dx7(self, update: impl FnOnce(&mut EeDx7Rasterizer)) {
        assert!(!self.dx7.is_null(), "rasterizer not initialized");
        update(super::records::ref_mut(self.dx7));
    }
    /// Copy just the requested field. A screen borrow cannot outlive the
    /// command or be retained across a callback that deactivates the rasterizer.
    fn read_screen<T: Copy>(self, field: fn(&EeGeRastScreen) -> T) -> T {
        let mut value = None;
        exec(RastCmd::ReadScreen(self, &mut |screen| value = Some(field(screen))));
        value.expect("ReadScreen always runs its reader")
    }
    fn set_screen_state(self, state: EeGeRastState, value: isize) {
        exec(RastCmd::SetScreenState(self, state, value));
    }
    fn get_val(self, val: EeGeRastVal) -> isize {
        exec(RastCmd::GetVal(self, val))
    }
    #[cfg(not(test))]
    pub(crate) fn frames_per_second(self) -> f32 {
        self.read_screen(|state| state.frames_per_second)
    }
    pub(crate) fn window_handle(self) -> usize {
        self.read_screen(|state| state.window as usize)
    }
    /// `GetPrimarySurface(screen)`: the screen's primary `GESurface*`.
    pub(crate) fn primary_surface(self) -> *mut c_void {
        self.read_screen(|state| state.primary_surface)
    }
    /// `GetSecondarySurface(screen)`: the screen's secondary `GESurface*`.
    #[cfg_attr(test, allow(dead_code))] // (won_glue.rs's game host, not built for the tests)
    pub(crate) fn secondary_surface(self) -> *mut c_void {
        self.read_screen(|state| state.secondary_surface)
    }
    /// `SetFog`.
    pub(crate) fn set_fog(self, state: u32) {
        self.dx7().set_fog(state, self.screen);
    }
    /// `SetFogColor(GEColor(rgb))`.
    pub(crate) fn set_fog_color(self, rgb: &[f32]) {
        let color = EeGeRastColor { red: rgb[0], green: rgb[1], blue: rgb[2] };
        self.update_dx7(|d| d.set_fog_color(&color, self.screen));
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
        let color = EeGeRastColor { red: rgb[0], green: rgb[1], blue: rgb[2] };
        self.dx7().set_ambient(Some(&color), 0.0, self.screen);
    }
    /// `SetAmbientIntensity`.
    pub(crate) fn set_ambient_intensity(self, intensity: f32) {
        self.dx7().set_ambient(None, intensity, self.screen);
    }
    /// `SetAlphaTestingRefValue`.
    pub(crate) fn set_alpha_ref(self, value: f32) {
        self.dx7().set_alpha_testing_ref_value(value, self.screen);
    }
    /// `SetLighting`.
    pub(crate) fn set_lighting(self, state: u32) {
        self.dx7().set_lighting(state, self.screen);
    }
    /// `SetColorKeying`.
    pub(crate) fn set_color_keying(self, state: u32) {
        self.dx7().set_color_keying(state, self.screen);
    }
    /// `SetShading`.
    pub(crate) fn set_shading(self, state: u32) {
        self.dx7().set_shading(state, self.screen);
    }
    /// `SetSpecular`.
    pub(crate) fn set_specular(self, state: u32) {
        self.dx7().set_specular(state, self.screen);
    }
    /// `SetDithering`.
    pub(crate) fn set_dithering(self, state: u32) {
        self.dx7().set_dithering(state, self.screen);
    }
    /// `SetAntiAliasing`.
    pub(crate) fn set_anti_aliasing(self, state: u32) {
        self.dx7().set_anti_aliasing(state, self.screen);
    }
    /// `SetAlphaTesting`.
    pub(crate) fn set_alpha_testing(self, state: u32) {
        self.dx7().set_alpha_testing(state, self.screen);
    }
    /// `SetAlphaTestingCompareState`.
    pub(crate) fn set_alpha_compare(self, compare: u32) {
        self.dx7().set_alpha_testing_compare_state(compare, self.screen);
    }
    /// `SetWaitForVSync` (only recorded in the screen's state).
    pub(crate) fn set_wait_for_vsync(self, state: bool) {
        self.set_screen_state(EeGeRastState::WaitForVSync, state as isize)
    }
    /// `ShowScene`.
    pub(crate) fn show_scene(self) -> i32 {
        exec(RastCmd::ShowScene(self)) as i32
    }
    /// `Activate`.
    pub(crate) fn activate(self) -> i64 {
        exec(RastCmd::Activate(self)) as i64
    }
    /// `Deactivate`.
    pub(crate) fn deactivate(self) -> i32 {
        exec(RastCmd::Deactivate(self)) as i32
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
    #[cfg(not(test))]
    pub(crate) fn screen_object(self) -> *mut c_void {
        self.read_screen(|state| state.screen)
    }
    /// Borrow only the display owned by this rasterizer slot. Never retain it
    /// after returning or across reconfiguration of the rasterizer.
    #[cfg(not(test))]
    pub(crate) fn with_display<R>(
        self,
        visit: impl FnOnce(&mut ee_render::dx7::scrobj::EeDx7Screen) -> R,
    ) -> Option<R> {
        let screen = self.screen_object().cast::<ee_render::ge::cppobj::CppScreen>();
        if screen.is_null() {
            return None;
        }
        super::records::ref_mut(screen).dx7.as_deref_mut().map(visit)
    }
    /// `GetRenderTarget(screen)`: the screen's render target `GESurface*`.
    pub(crate) fn render_target(self) -> *mut c_void {
        self.read_screen(|state| state.render_target)
    }
    /// `GetTotalVideoMemory(screen, out)` -> (the result, the bytes).
    pub(crate) fn total_video_memory(self) -> (i32, u32) {
        let mut bytes: u32 = 0;
        let r = exec(RastCmd::VideoMemory(self, &mut bytes)) as i32;
        (r, bytes)
    }
    /// `SetScreenID`.
    pub(crate) fn set_screen_id(self, id: u32) {
        exec(RastCmd::SetScreenId(self, id));
    }
    /// `SetZBuffer`.
    pub(crate) fn set_z_buffer(self, mode: u32) {
        self.update_dx7(|d| d.set_z_buffer(mode, self.screen));
    }
    /// `SetZCompare`.
    pub(crate) fn set_z_compare(self, compare: u32) {
        self.dx7().set_z_compare(compare, self.screen);
    }
    /// `SetCulling` (every screen's).
    pub(crate) fn set_culling(self, mode: u32) {
        self.dx7().set_culling(mode);
    }
    /// The 3D scene's render states (`scene`) set on the rasterizer, for a draw of the 3D scene still made by the
    /// old UI's 2D path (the effects' screen lines): it draws in the states the scene's draws set, as when the two
    /// shared GE's record.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn set_scene_states(self) {
        let s = scene(|s| s.clone());
        self.update_dx7(|d| {
            d.set_lighting(s.lighting, self.screen);
            d.set_fog(s.fog_state, self.screen);
            d.set_blending(s.blending.0, s.blending.1, self.screen);
            d.set_z_buffer(s.z_buffer, self.screen);
            d.set_z_compare(s.z_compare, self.screen);
            d.set_alpha_testing(s.alpha_testing, self.screen);
            d.set_alpha_testing_compare_state(s.alpha_compare, self.screen);
            d.set_alpha_testing_ref_value(s.alpha_ref, self.screen);
            d.set_shading_color_source(s.shading_color_source, self.screen);
            d.set_color_keying(s.color_keying, self.screen);
            d.set_culling(s.culling);
        });
    }
    /// `ClearZBuffer(z, rectangle)`.
    pub(crate) fn clear_z(self, z: f32, rectangle: &GeRectangle) {
        self.dx7().clear_z(clear_rect(rectangle), z, self.screen);
    }
    /// `Clear(GEColor(0, 0, 0), rectangle)`.
    pub(crate) fn clear_black(self, rectangle: &GeRectangle) {
        self.dx7().clear(clear_rect(rectangle), [0.0, 0.0, 0.0], self.screen);
    }
    /// `GetCanModulateTextureAlpha` (the card flags' first).
    pub(crate) fn can_modulate_alpha(self) -> bool {
        self.dx7().card_flags(self.screen).0
    }
    /// `SetViewport(viewport)`.
    pub(crate) fn set_viewport(self, viewport: *const GeViewport) {
        self.update_dx7(|d| d.set_viewport(viewport_ref(viewport), self.screen));
    }
    /// Copy the active screen bounds for pointer hit testing.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn view_rectangle(self) -> GeRectangle {
        self.read_screen(|state| state.viewport.view_rectangle)
    }
}

// ---- the 3D scene's draw state (the renderer's: R4 step 5 part 2)

/// The 3D scene's draw state, to read or set: the render states, ambient, fog, viewport and water clock the 3D draws
/// set (the lighting set-ups, the render objects' scenes, the command units' arrow) and the renderer's recorders read.
/// The `Rast` setters above write GE's screen records and DX7's device: the old UI's 2D draws' state.
pub(crate) fn scene<R>(f: impl FnOnce(&mut SceneState) -> R) -> R {
    ee_render::gx::ffi::with_renderer(|r| f(r.scene_state_mut()))
}

/// A viewport set for the 3D scene (its view rectangle and depth range), as `SetViewport` sets it on the rasterizer.
pub(crate) fn scene_viewport(viewport: &GeViewport) {
    scene(|s| s.set_viewport(viewport.view_rectangle, viewport.near_depth, viewport.far_depth));
}

/// `Light(mesh)`: the lights the visible terrain's points are lit with (None with no visible tile row).
pub(crate) fn light_terrain(render: &TerrainRender) -> Option<ee_render::renderer::terrain::TerrainLights> {
    ee_render::gx::ffi::with_renderer(|r| r.gather_terrain_lights(render.visible_rows().len()))
}

/// `TransformToCamera(mesh, viewport, scale, water_only, orthographic)`: the water's ripple and its clock.
pub(crate) fn transform_to_camera(
    render: &TerrainRender,
    scale: f32,
    water_only: bool,
) -> (ee_render::renderer::terrain::Ripple, f32) {
    let (rows, water) = (render.visible_rows().len(), render.visible_water_percentage());
    scene(|s| s.transform_to_camera(rows, water, scale, water_only))
}

// ---- the viewports (GEViewport's inline members over its Rust record)

pub(crate) fn game_viewport() -> *mut GeViewport {
    super::global_objects::gViewport.as_mut_ptr().cast()
}

/// `&gU4E8F08`: the frame's copy of the game's viewport (the units', the picker's and the command units').
pub(crate) fn frame_viewport() -> *mut GeViewport {
    static FRAME_VIEWPORT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let addr = *FRAME_VIEWPORT.get_or_init(|| {
        let ptr = Box::into_raw(Box::new(std::mem::MaybeUninit::<GeViewport>::uninit())).cast::<GeViewport>();
        ee_render::geval::viewport_ffi::ee_ge_viewport_default(super::records::at_head_mut(ptr as usize, 0));
        ptr as usize
    });
    std::ptr::with_exposed_provenance_mut(addr)
}

/// A `GERectangle` (bottom, left, right, top) as the rasterizer's clears take it: left, top, right, bottom.
pub(crate) fn clear_rect(r: &GeRectangle) -> [f32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

/// `GERectangle(0, 0, inRight, inBottom)` as the rasterizer's clear takes it (left, top, right, bottom).
pub(crate) fn screen_clear_rect(right: f32, bottom: f32) -> [f32; 4] {
    clear_rect(&GeRectangle { bottom, left: 0.0, right, top: 0.0 })
}

fn viewport_ref<'a>(viewport: *const GeViewport) -> &'a GeViewport {
    super::records::at_head_mut(viewport as usize, 0)
}

/// `&gViewport` as a shared reference.
pub(crate) fn game_viewport_ref() -> &'static GeViewport {
    viewport_ref(game_viewport())
}

/// The frame's viewport (`gU4E8F08`) to read or change (the command units', the sky's; graphics and UI threads).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn frame_viewport_mut<'a>() -> &'a mut GeViewport {
    super::records::at_head_mut(frame_viewport() as usize, 0)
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
    exec(RastCmd::TexStage(texture, field, mode as u32));
}

/// `texture->SetStageMipMapBias(bias, -1)`.
pub(crate) fn tex_mip_bias(texture: usize, bias: f32) {
    exec(RastCmd::TexMipBias(texture, bias));
}

/// `texture->Reference()`.
pub(crate) fn tex_reference(texture: usize) {
    super::reference_counted(texture);
}

// ---- the terrain's render state (GETerrainMesh's drawing half: the map's render slot)

/// A new map's terrain render state, into its render slot (GE counts the textures' references).
pub(crate) fn attach_render_terrain(map: &mut ee_sim::world::Map) {
    map.render.set(TerrainRender::new());
}

/// A map's terrain render state (`map->mTerrainMesh`'s drawing half).
pub(crate) fn render_terrain_of<'a>(map: usize) -> &'a TerrainRender {
    crate::rts::map::map(map).render.get().expect("a map's terrain render state")
}

/// A map's terrain render state, to change (the map's set-up, the graphics thread's frame).
pub(crate) fn render_terrain_of_mut<'a>(map: usize) -> &'a mut TerrainRender {
    crate::rts::map::map_mut(map).render.get_mut().expect("a map's terrain render state")
}

/// The world's map's terrain render state.
pub(crate) fn world_render_terrain() -> &'static TerrainRender {
    render_terrain_of(super::map::world_map())
}

/// The world's map's terrain render state, to change.
pub(crate) fn world_render_terrain_mut<'a>() -> &'a mut TerrainRender {
    render_terrain_of_mut(super::map::world_map())
}

/// A map's terrain (`map->mTerrainMesh`'s height field: the map's own).
pub(crate) fn terrain_of(map: usize) -> &'static TerrainField {
    // SAFETY: a live map's record (the maps' transitional handles, as `map_ref`'s other readers)
    &crate::rts::map::map(map).terrain
}

/// A map's terrain, to edit.
pub(crate) fn terrain_of_mut<'a>(map: usize) -> &'a mut TerrainField {
    // SAFETY: as above; the edits run where the map's other edits run (the simulation, the editor)
    &mut crate::rts::map::map_mut(map).terrain
}

/// The world's map's terrain (`gWorld.mMap->mTerrainMesh`).
pub(crate) fn world_terrain() -> &'static TerrainField {
    terrain_of(super::map::world_map())
}

/// The bytes of a C++ `UString` (none for NULL).
pub(crate) fn ustring_bytes(s: *const c_void) -> Vec<u8> {
    if s.is_null() {
        return Vec::new();
    }
    // SAFETY: a live UString record
    super::records::at_head_mut::<ee_base::ustring::EeUString>(s as usize, 0).as_bytes().to_vec()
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
    fn a_clear_takes_the_rectangle_as_left_top_right_bottom() {
        // the rasterizer's Clear and ClearZBuffer (ee_render dx7 raster.rs) take [left, top, right, bottom]; a
        // GERectangle's members are bottom, left, right, top (the editor's view was never cleared in the order of
        // the members)
        let r = GeRectangle { bottom: 600.0, left: 10.0, right: 1024.0, top: 20.0 };
        assert_eq!(clear_rect(&r), [10.0, 20.0, 1024.0, 600.0]);
    }

    #[test]
    fn the_screen_clear_is_the_whole_screen() {
        // rts::ge_direct raster_clear_rect (the boxed WON lobby's letterbox): GERectangle(0, 0, inRight, inBottom),
        // not the zero-height [bottom, 0, right, 0] that the direct call took after ee_dx7r_clear's reorder went
        assert_eq!(screen_clear_rect(640.0, 480.0), [0.0, 0.0, 640.0, 480.0]);
    }
}
