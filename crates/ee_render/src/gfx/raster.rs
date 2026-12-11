//! The rasterizer as Rust draws call it: one C++ table (`EeGfxRaster`, filled once in `EERenderObject.cpp` over
//! `gRasterizer` and the current screen `gScreenIndex`) of the `GERasterizer` state and draw calls the effects' and
//! render objects' draw passes make, the capture's lighting set-ups and fog factor, and a model's draw by handle
//! (`GEModel*`). Rust code draws through the `Raster` trait: the table in the game, a log in the tests.
//!
//! Drawn only (the renderer's thread).

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle, GeTransformation};

use crate::gfx::draw_list::{FogAnswer, ModelAnswer, SceneReads, ScreenAnswer};
use crate::gfx::effects::{EeGfxColor, EeGfxEffectQuad};
use crate::gfx::lighting::{EeGfxLighting, EeGfxLightingInputs};
use crate::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex};
use crate::gfx::raster_direct;
use crate::gfx::raster_direct::scene;
use crate::renderer::built_models::BuiltModelId;
pub use crate::renderer::built_models::ModelCounts;
use crate::renderer::textures::{AnimatedTextureId, MaterialTexture};
use ee_sim::geom::model_handle::ModelHandle;
pub use ee_sim::world::unit::ModelVolumes;

/// `kZBufferTestOnly`, `kZBufferTestAndWrite` (rust/render/gestate.h).
pub(crate) const ZBUFFER_TEST_ONLY: u32 = 2;
pub(crate) const ZBUFFER_TEST_AND_WRITE: u32 = 3;
/// `kBlendOne`, `kBlendSrcAlpha`, `kBlendInvSrcAlpha`.
pub(crate) const BLEND_ZERO: u32 = 0;
pub(crate) const BLEND_ONE: u32 = 1;
pub(crate) const BLEND_SRC_ALPHA: u32 = 4;
pub(crate) const BLEND_INV_SRC_ALPHA: u32 = 5;
/// `kCompareLess`, `kCompareLessEqual` (the z compare).
pub(crate) const COMPARE_LESS: u32 = 1;
pub(crate) const COMPARE_LESS_EQUAL: u32 = 2;
/// `kCullCW` (the culling).
pub(crate) const CULL_CW: u32 = 1;
/// The effect quads of `sprite`: `AddGlowSprite` (the camera batch), `AddGroundSprite`, `AddBlendedSprite`.
pub const EE_GFX_SPRITE_GLOW: u32 = 0;
pub const EE_GFX_SPRITE_GROUND: u32 = 1;
pub const EE_GFX_SPRITE_BLENDED: u32 = 2;

/// A model to draw: none, a loaded one (a node of the model cache: the units' and effects' models, R4.5b step 6) or
/// one built in Rust (the procedural models: R4.5b step 3, `renderer::built_models`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGfxModel {
    None,
    Loaded(ModelHandle),
    Built(BuiltModelId),
}

impl EeGfxModel {
    /// No model.
    pub const NULL: EeGfxModel = EeGfxModel::None;

    /// The loaded model a record keeps (a graphic object's models, an orbital's, a turret's), none for none.
    pub fn loaded(model: Option<ModelHandle>) -> EeGfxModel {
        model.map_or(EeGfxModel::None, EeGfxModel::Loaded)
    }

    /// Whether this is no model.
    pub fn is_null(self) -> bool {
        self == EeGfxModel::None
    }

    /// The tests' stand-in for a loaded model (`n` its index, the log's number).
    #[cfg(test)]
    pub fn test_loaded(n: u32) -> EeGfxModel {
        EeGfxModel::Loaded(ModelHandle::new(n, std::num::NonZeroU32::MIN))
    }
}

impl Default for EeGfxModel {
    fn default() -> EeGfxModel {
        EeGfxModel::NULL
    }
}

/// The place of a built model the draws keep between calls (the effects' planes, the units' rings, the ground
/// shadows' quad, the sky's models: the original's statics).
pub(crate) struct BuiltSlot(std::sync::Mutex<Option<BuiltModelId>>);

impl BuiltSlot {
    pub(crate) const fn new() -> BuiltSlot {
        BuiltSlot(std::sync::Mutex::new(None))
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<BuiltModelId>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The model kept (none: `EeGfxModel::NULL`).
    pub(crate) fn get(&self) -> EeGfxModel {
        self.slot().map_or(EeGfxModel::NULL, EeGfxModel::Built)
    }

    /// `model` kept (a built one; any other keeps none).
    pub(crate) fn set(&self, model: EeGfxModel) {
        *self.slot() = match model {
            EeGfxModel::Built(id) => Some(id),
            EeGfxModel::None | EeGfxModel::Loaded(_) => None,
        };
    }

    /// The model kept, taken out (none left).
    pub(crate) fn take(&self) -> EeGfxModel {
        self.slot().take().map_or(EeGfxModel::NULL, EeGfxModel::Built)
    }
}

/// A texture a draw uses: one of the renderer's animated textures (`renderer::textures`), at a fixed frame or at the
/// frame it shows when drawn; none draws untextured. The texture handle of the `Raster` trait (R4.5b step 5): a typed
/// id into the renderer's table, never an address. Its frame and stage are the renderer's (`texture_frame`,
/// `texture_wrap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGfxTexture(Option<MaterialTexture>);

impl EeGfxTexture {
    /// No texture.
    pub const NONE: EeGfxTexture = EeGfxTexture(None);

    /// The renderer's texture `texture` (none: no texture).
    pub fn new(texture: Option<MaterialTexture>) -> EeGfxTexture {
        EeGfxTexture(texture)
    }

    /// A loaded texture (a graphic object's: none, or the renderer's animated texture) at the frame it shows when
    /// drawn.
    pub fn loaded(texture: Option<AnimatedTextureId>) -> EeGfxTexture {
        EeGfxTexture(texture.map(MaterialTexture::current))
    }

    /// What a material holding this texture samples (None: untextured).
    pub fn material(self) -> Option<MaterialTexture> {
        self.0
    }

    /// Whether this is no texture.
    pub fn is_none(self) -> bool {
        self.0.is_none()
    }

    /// A test texture numbered `n` (its id's index; 0 none), as the tests' logs print it ([`EeGfxTexture::log_value`]).
    #[cfg(test)]
    pub(crate) fn for_test(n: usize) -> EeGfxTexture {
        let id = crate::renderer::ids::Id::from_raw(n as u64 + 1).filter(|_| n != 0);
        EeGfxTexture(id.map(MaterialTexture::current))
    }

    /// The number the tests' logs print for this texture (0 none).
    #[cfg(test)]
    pub(crate) fn log_value(self) -> usize {
        self.0.map_or(0, |m| m.texture.index() as usize)
    }
}

/// A graphic object (`EEGraphicObject*`: its tag store's colour groups, `group_color`), opaque to Rust.
pub type EeGfxObject = *mut c_void;

/// `kStageOpModulate` (a texture stage's colour and alpha operations).
pub(crate) const STAGE_OP_MODULATE: u32 = 2;
/// `kMipFilterPoint`.
pub(crate) const MIP_FILTER_POINT: u32 = 1;
/// `kAddressingClamp`.
pub(crate) const ADDRESSING_CLAMP: u32 = 0;
/// `kAddressingWrap` (the graphic objects' textures).
pub(crate) const ADDRESSING_WRAP: u32 = 2;

/// A texture's load (`GETextureDescription`: not 3D-renderable, no transparency) and the stage settings made on it
/// after (`SetStageAlphaMode`, `SetStageColorMode`, `SetStageMinFilterMode`, `SetStageMagFilterMode`,
/// `SetStageMipFilterMode`, `SetStageMipMapBias`, `SetStageTextureAddressingMode`, each on every stage: -1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeGfxTextureLoad {
    /// `mPixelDepth` (16 or 32)
    pub pixel_depth: u32,
    /// `mNumMipLevelsToDrop`
    pub mip_levels_to_drop: u32,
    /// `mFrameFormat`
    pub frame_format: u32,
    /// `mSurfaceVolatility`
    pub volatility: u32,
    /// `mUseTexturePack`: the texture pack's file when the pack is on and has it (`texture_files`)
    pub use_pack: bool,
    /// `mHasAlpha`, `mCreateMIPMaps`
    pub has_alpha: bool,
    pub mip_maps: bool,
    pub alpha_mode: u32,
    pub color_mode: u32,
    pub min_filter: u32,
    pub mag_filter: u32,
    pub mip_filter: u32,
    pub mip_bias: f32,
    pub addressing: u32,
}

impl EeGfxTextureLoad {
    /// The effects' common load: 16 bits, alpha and MIP maps, modulated, bilinear with point MIP filtering biased by -1,
    /// `addressing` as given.
    pub fn effect(addressing: u32) -> EeGfxTextureLoad {
        EeGfxTextureLoad {
            pixel_depth: 16,
            mip_levels_to_drop: 0,
            frame_format: 0,
            volatility: 1,
            use_pack: true,
            has_alpha: true,
            mip_maps: true,
            alpha_mode: STAGE_OP_MODULATE,
            color_mode: STAGE_OP_MODULATE,
            min_filter: 1,
            mag_filter: 1,
            mip_filter: MIP_FILTER_POINT,
            mip_bias: -1.0,
            addressing,
        }
    }
}

/// The C++'s rasterizer calls, each on the current screen.
pub struct EeGfxRaster {
    /// one of the capture's lighting set-ups (`SetWhiteLighting` ...)
    pub lighting: fn(kind: EeGfxLighting),
    /// `GetFogFactor` (it reads the fog's attributes and turns the fog off when it is on)
    pub fog_factor: fn(location: *const Ge3DPoint, fog: u32) -> f32,
    /// `Draw(model, screen, opacity, gOrthographicView)`
    pub model_draw: fn(model: EeGfxModel, opacity: f32) -> i32,
    /// the render snapshot's camera transformation (`gRenderSnapshot.mCamera`)
    pub camera: fn() -> GeTransformation,
    /// the main viewport's depth range, then the viewport set on the rasterizer (`gU4E8F08`)
    pub depth_range: fn(near: f32, far: f32),
    /// the camera's yaw (`gRenderSnapshot.mCameraYaw`)
    pub camera_yaw: fn() -> f32,
    /// `GetScreenPoint`: the world point's place on the screen (the camera, then the main viewport)
    pub frame_view: fn() -> (crate::geval::viewport::GeViewport, bool),
    /// a `GEText` in Tahoma 10, transparent and centred at (`x`, `y`) in `color`, its text the NUL-terminated UTF-8
    /// `text`, drawn by `DrawClippedText` clipped to the viewport's view rectangle on the main game form (the scenario
    /// editor's under a free camera)
    pub draw_text: fn(x: f32, y: f32, text: *const u8, color: EeGfxColor),
    /// the renderer's texture `name` (a game texture name) loaded as `load` asks, sampled with its stage (the
    /// texture manager's `LoadTexture(name, description)` and stage settings, made by the renderer: R4.5b step 5);
    /// none when its file is not found
    pub load_texture: fn(name: &str, load: &EeGfxTextureLoad) -> EeGfxTexture,
    /// a `GELine` from (`x0`, `y0`) to (`x1`, `y1`) on the screen, its opacity `opacity0` to `opacity1`
    /// (`SetOpacityPerVertex`), drawn (`Draw(&line, 1, screen)`); the draw's result
    pub screen_line: fn(x0: f32, y0: f32, x1: f32, y1: f32, opacity0: f32, opacity1: f32) -> i32,

    /// the screen's `Get32BitTextureSupport`
    pub texture_32bit: fn() -> bool,
    /// the bar rhombus `which` (0 the fill, 1 its back): its rectangle (null: kept) and four vertex colours
    /// (`SetColorPerVertex`; null: kept)
    pub bar_set: fn(which: u32, rect: *const GeRectangle, colors: *const EeGfxColor),
    /// the bar rhombus `which` drawn (`Draw(rhombus, screen)`)
    pub bar_draw: fn(which: u32) -> i32,
    /// `count` (at most 64) screen lines in the line texture from u `start_u` to `end_u`, drawn as one batch
    pub screen_lines: fn(lines: *const EeGfxScreenLine, count: u32, start_u: f32, end_u: f32) -> i32,
    /// a unit's label (`EEROUnits::DrawLabels`, 0x516692): a transparent centred `GEText` in the labels' font (`font`:
    /// 0 the default, 1 Tahoma 12, 2 Tahoma 16) and `color`, its text the NUL-terminated UTF-8 `text`, at (`x`, `y`),
    /// drawn clipped by the targets `label_targets` gives for its height (none under the free camera): the main game
    /// form's `view` and `strip`, or the scenario editor's `view`
    pub label: fn(
        text: *const u8,
        x: f32,
        y: f32,
        color: EeGfxColor,
        font: u32,
        view: *const GeRectangle,
        strip: *const GeRectangle,
        bottom: f32,
    ),
    /// the main viewport's camera inverse (`gU4E8F08.GetCameraInverse()`), the render snapshot's camera pitch
    pub camera_inverse: fn() -> GeTransformation,
    pub camera_pitch: fn() -> f32,
    /// an effect batch (`effect_batch.rs`: 0 the camera batch, 1 the ground batch) drawn: its vertices, a quad each
    /// four, in `texture` (the effects' pass records it)
    pub batch_draw: fn(
        kind: crate::renderer::effects::EffectBatchKind,
        vertices: &[crate::renderer::effects::EffectVertex],
        texture: EeGfxTexture,
    ) -> i32,
    /// the card's `GetCanModulateTextureAlpha` on the current screen (a capability, not a render state: the 3D
    /// scene's draw state is the renderer's, raster_direct.rs `scene`)
    pub can_modulate_alpha: fn() -> bool,
    /// what the lighting set-ups read now (`lighting::lighting`'s inputs: a draw list's answers follow them)
    pub lighting_inputs: fn() -> EeGfxLightingInputs,
}

/// The rasterizer's fog (`GERFogAttributes`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeGfxFogAttributes {
    pub kind: u32,
    pub color: EeGfxColor,
    pub start: f32,
    pub end: f32,
    /// `mScale` (the linear fade a unit of distance)
    pub scale: f32,
}

/// One screen line of a batch (`screen_lines`): its colour and ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeGfxScreenLine {
    pub color: EeGfxColor,
    pub start: Ge2DPoint,
    pub end: Ge2DPoint,
}

/// The rasterizer as the draws call it.
pub trait Raster {
    fn set_alpha_ref(&mut self, value: f32);
    fn get_fog(&mut self) -> u32;
    fn set_fog(&mut self, state: u32);
    fn get_ambient(&mut self) -> EeGfxColor;
    fn set_ambient(&mut self, color: EeGfxColor);
    fn set_zbuffer(&mut self, mode: u32);
    fn set_blending(&mut self, source: u32, destination: u32);
    fn set_shading_source(&mut self, source: u32);
    fn set_alpha_testing(&mut self, state: u32);
    fn lighting(&mut self, kind: EeGfxLighting);
    fn fog_factor(&mut self, location: &Ge3DPoint, fog: u32) -> f32;
    fn model_opacity(&mut self, model: EeGfxModel, opacity: f32);
    fn model_transform(&mut self, model: EeGfxModel, transformation: &GeTransformation);
    fn model_scale(&mut self, model: EeGfxModel, scale: f32);
    fn model_draw(&mut self, model: EeGfxModel, opacity: f32) -> i32;
    fn model_texture(&mut self, model: EeGfxModel, texture: EeGfxTexture);
    fn model_scroll_v(&mut self, model: EeGfxModel, delta: f32);
    fn model_restore_v(&mut self, model: EeGfxModel);
    fn model_color(&mut self, model: EeGfxModel, color: EeGfxColor);
    fn model_own_texture(&mut self, model: EeGfxModel, texture: EeGfxTexture);
    fn camera(&mut self) -> GeTransformation;
    fn standing_plane(&mut self) -> EeGfxModel;
    fn depth_range(&mut self, near: f32, far: f32);
    fn set_zcompare(&mut self, mode: u32);
    fn model_material_opacity(&mut self, model: EeGfxModel, opacity: f32);
    fn model_transform_scaled(&mut self, model: EeGfxModel, transformation: &GeTransformation, x: f32, y: f32, z: f32);
    fn model_frame(&mut self, model: EeGfxModel, frame: u32);
    fn model_pre_transform(&mut self, model: EeGfxModel, transformation: &GeTransformation);
    fn model_scroll_u(&mut self, model: EeGfxModel, delta: f32);
    fn model_restore_u(&mut self, model: EeGfxModel);
    fn get_culling(&mut self) -> u32;
    fn set_culling(&mut self, mode: u32);
    fn model_shift_v(&mut self, model: EeGfxModel, delta: f32);
    #[allow(clippy::too_many_arguments)]
    fn ground_quad(
        &mut self,
        center: &Ge3DPoint,
        color: EeGfxColor,
        yaw: f32,
        size: f32,
        heights: &[f32; 4],
        brightness: f32,
        alpha_ref: f32,
    );
    #[allow(clippy::too_many_arguments)]
    fn ground_strip(
        &mut self,
        from: &Ge3DPoint,
        to: &Ge3DPoint,
        width: f32,
        color: EeGfxColor,
        offset: (f32, f32),
        size: (f32, f32),
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    );
    fn texture_frame(&mut self, texture: EeGfxTexture, frame: u32);
    fn camera_yaw(&mut self) -> f32;
    fn get_zbuffer(&mut self) -> u32;
    fn get_zcompare(&mut self) -> u32;
    fn model_tween(&mut self, model: EeGfxModel, next: u32, fraction: f32);
    fn screen_point(&mut self, point: &Ge3DPoint) -> (f32, f32);
    /// `text` without a NUL
    fn draw_text(&mut self, x: f32, y: f32, text: &str, color: EeGfxColor);
    fn model_stretch(&mut self, model: EeGfxModel, length: f32, width: f32, scroll: f32);
    fn model_unstretch(&mut self, model: EeGfxModel);
    fn vertex_count(&mut self, model: EeGfxModel) -> u32;
    fn vertex_point(&mut self, model: EeGfxModel, index: u32) -> Ge3DPoint;
    fn set_vertex_point(&mut self, model: EeGfxModel, index: u32, point: &Ge3DPoint);
    fn model_bounds(&mut self, model: EeGfxModel);
    fn model_normals(&mut self, model: EeGfxModel);
    #[allow(clippy::too_many_arguments)]
    fn sprite(
        &mut self,
        kind: u32,
        position: &Ge3DPoint,
        color: EeGfxColor,
        rotation: f32,
        size: f32,
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    );
    fn get_alpha_ref(&mut self) -> f32;
    fn get_blending(&mut self) -> (u32, u32);
    fn create_model(&mut self, polygons: u32, vertices: u32, sub_models: u32, name: &str, flags: u32) -> EeGfxModel;
    fn create_sub_model(&mut self, polygons: u32, vertices: u32, parent: EeGfxModel) -> EeGfxModel;
    fn model_reference(&mut self, model: EeGfxModel);
    fn model_dereference(&mut self, model: EeGfxModel);
    fn sub_model(&mut self, model: EeGfxModel, index: u32) -> EeGfxModel;
    fn store_mesh(&mut self, model: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]);
    fn material_ranges(&mut self, model: EeGfxModel, polygons: u32, vertices: u32);
    fn bounding_radius(&mut self, model: EeGfxModel) -> f32;
    /// A built model's centre, radius and box (what its unit's physical model keeps of the farm's ground); None for
    /// a GE model or none
    fn bounding_volumes(&mut self, model: EeGfxModel) -> Option<ModelVolumes>;
    fn copy_vertices(&mut self, from: EeGfxModel, to: EeGfxModel, normals: bool);
    fn texture_wrap(&mut self, texture: EeGfxTexture);
    fn load_texture(&mut self, name: &str, load: &EeGfxTextureLoad) -> EeGfxTexture;
    fn screen_line(&mut self, from: (f32, f32), to: (f32, f32), opacity0: f32, opacity1: f32) -> i32;

    fn get_alpha_testing(&mut self) -> u32;
    fn texture_32bit(&mut self) -> bool;
    fn can_modulate_alpha(&mut self) -> bool;
    fn set_ambient_intensity(&mut self, value: f32);
    fn get_fog_attributes(&mut self) -> EeGfxFogAttributes;
    fn set_fog_type(&mut self, kind: u32);
    fn set_fog_color(&mut self, color: EeGfxColor);
    fn set_fog_range(&mut self, start: f32, end: f32);
    fn frame_textures(&mut self, model: EeGfxModel, texture: EeGfxTexture);
    fn group_color(&mut self, object: EeGfxObject, color: EeGfxColor, part: u32);
    fn sub_model_offset(&mut self, model: EeGfxModel, scale: f32) -> GeTransformation;
    fn bar_set(&mut self, which: u32, rect: Option<&GeRectangle>, colors: Option<&[EeGfxColor; 4]>);
    fn bar_draw(&mut self, which: u32) -> i32;
    fn screen_lines(&mut self, lines: &[EeGfxScreenLine], start_u: f32, end_u: f32) -> i32;
    /// `text` without a NUL
    #[allow(clippy::too_many_arguments)]
    fn label(
        &mut self,
        text: &[u8],
        x: f32,
        y: f32,
        color: EeGfxColor,
        font: u32,
        view: &GeRectangle,
        strip: &GeRectangle,
        bottom: f32,
    );
    fn camera_inverse(&mut self) -> GeTransformation;
    fn camera_pitch(&mut self) -> f32;
    fn batch_quad(&mut self, which: u32, quad: &EeGfxEffectQuad, index: u32);
    fn batch_draw(&mut self, which: u32, count: u32, texture: EeGfxTexture) -> i32;
    /// What a draw list answers (`draw_list.rs`), taken now.
    fn scene_reads(&mut self) -> SceneReads;
}

impl Raster for &EeGfxRaster {
    fn set_alpha_ref(&mut self, value: f32) {
        scene(|s| s.alpha_ref = value)
    }
    fn get_fog(&mut self) -> u32 {
        scene(|s| s.fog_state)
    }
    fn set_fog(&mut self, state: u32) {
        scene(|s| s.fog_state = state)
    }
    fn get_ambient(&mut self) -> EeGfxColor {
        let [red, green, blue] = scene(|s| s.ambient_color());
        EeGfxColor { red, green, blue }
    }
    fn set_ambient(&mut self, color: EeGfxColor) {
        scene(|s| s.set_ambient_color([color.red, color.green, color.blue]))
    }
    fn set_zbuffer(&mut self, mode: u32) {
        scene(|s| s.z_buffer = mode)
    }
    fn set_blending(&mut self, source: u32, destination: u32) {
        scene(|s| s.blending = (source, destination))
    }
    fn set_shading_source(&mut self, source: u32) {
        scene(|s| s.shading_color_source = source)
    }
    fn set_alpha_testing(&mut self, state: u32) {
        scene(|s| s.alpha_testing = state)
    }
    fn lighting(&mut self, kind: EeGfxLighting) {
        (self.lighting)(kind)
    }
    fn fog_factor(&mut self, location: &Ge3DPoint, fog: u32) -> f32 {
        (self.fog_factor)(location, fog)
    }
    fn model_opacity(&mut self, model: EeGfxModel, opacity: f32) {
        raster_direct::opacity(model, opacity)
    }
    fn model_transform(&mut self, model: EeGfxModel, transformation: &GeTransformation) {
        raster_direct::transform(model, transformation)
    }
    fn model_scale(&mut self, model: EeGfxModel, scale: f32) {
        raster_direct::scale(model, scale)
    }
    fn model_draw(&mut self, model: EeGfxModel, opacity: f32) -> i32 {
        (self.model_draw)(model, opacity)
    }
    fn model_texture(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        raster_direct::material_texture(model, texture)
    }
    fn model_scroll_v(&mut self, model: EeGfxModel, delta: f32) {
        raster_direct::scroll_v(model, delta)
    }
    fn model_restore_v(&mut self, model: EeGfxModel) {
        raster_direct::restore_v(model)
    }
    fn model_color(&mut self, model: EeGfxModel, color: EeGfxColor) {
        raster_direct::color(model, color)
    }
    fn model_own_texture(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        raster_direct::own_texture(model, texture)
    }
    fn camera(&mut self) -> GeTransformation {
        (self.camera)()
    }
    fn standing_plane(&mut self) -> EeGfxModel {
        crate::gfx::effect_batch::plane_model(true)
    }
    fn depth_range(&mut self, near: f32, far: f32) {
        (self.depth_range)(near, far)
    }
    fn set_zcompare(&mut self, mode: u32) {
        scene(|s| s.z_compare = mode)
    }
    fn model_material_opacity(&mut self, model: EeGfxModel, opacity: f32) {
        raster_direct::material_opacity(model, opacity)
    }
    fn model_transform_scaled(&mut self, model: EeGfxModel, transformation: &GeTransformation, x: f32, y: f32, z: f32) {
        raster_direct::transform_scaled(model, transformation, x, y, z)
    }
    fn model_frame(&mut self, model: EeGfxModel, frame: u32) {
        raster_direct::frame(model, frame)
    }
    fn model_pre_transform(&mut self, model: EeGfxModel, transformation: &GeTransformation) {
        raster_direct::pre_transform(model, transformation)
    }
    fn model_scroll_u(&mut self, model: EeGfxModel, delta: f32) {
        raster_direct::scroll_u(model, delta)
    }
    fn model_restore_u(&mut self, model: EeGfxModel) {
        raster_direct::restore_u(model)
    }
    fn get_culling(&mut self) -> u32 {
        scene(|s| s.culling)
    }
    fn set_culling(&mut self, mode: u32) {
        scene(|s| s.culling = mode)
    }
    fn model_shift_v(&mut self, model: EeGfxModel, delta: f32) {
        raster_direct::shift_v(model, delta)
    }
    fn ground_quad(
        &mut self,
        center: &Ge3DPoint,
        color: EeGfxColor,
        yaw: f32,
        size: f32,
        heights: &[f32; 4],
        brightness: f32,
        alpha_ref: f32,
    ) {
        crate::gfx::effect_batch::ground_quad(self, center, color, yaw, size, heights, brightness, alpha_ref)
    }
    fn ground_strip(
        &mut self,
        from: &Ge3DPoint,
        to: &Ge3DPoint,
        width: f32,
        color: EeGfxColor,
        offset: (f32, f32),
        size: (f32, f32),
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    ) {
        crate::gfx::effect_batch::ground_strip(self, from, to, width, color, offset, size, alpha, brightness, alpha_ref)
    }
    fn texture_frame(&mut self, texture: EeGfxTexture, frame: u32) {
        raster_direct::texture_frame(texture, frame)
    }
    fn camera_yaw(&mut self) -> f32 {
        (self.camera_yaw)()
    }
    fn get_zbuffer(&mut self) -> u32 {
        scene(|s| s.z_buffer)
    }
    fn get_zcompare(&mut self) -> u32 {
        scene(|s| s.z_compare)
    }
    fn model_tween(&mut self, model: EeGfxModel, next: u32, fraction: f32) {
        raster_direct::tween(model, next, fraction)
    }
    fn screen_point(&mut self, point: &Ge3DPoint) -> (f32, f32) {
        let (viewport, orthographic) = (self.frame_view)();
        let p = crate::gfx::units::screen_point(&viewport, orthographic, *point);
        (p.x, p.y)
    }
    fn draw_text(&mut self, x: f32, y: f32, text: &str, color: EeGfxColor) {
        let mut bytes = Vec::with_capacity(text.len() + 1);
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
        (self.draw_text)(x, y, bytes.as_ptr(), color)
    }
    fn model_stretch(&mut self, model: EeGfxModel, length: f32, width: f32, scroll: f32) {
        raster_direct::stretch(model, length, width, scroll)
    }
    fn model_unstretch(&mut self, model: EeGfxModel) {
        raster_direct::unstretch(model)
    }
    fn vertex_count(&mut self, model: EeGfxModel) -> u32 {
        raster_direct::vertex_count(model)
    }
    fn vertex_point(&mut self, model: EeGfxModel, index: u32) -> Ge3DPoint {
        raster_direct::vertex_point(model, index)
    }
    fn set_vertex_point(&mut self, model: EeGfxModel, index: u32, point: &Ge3DPoint) {
        raster_direct::set_vertex_point(model, index, point)
    }
    fn model_bounds(&mut self, model: EeGfxModel) {
        raster_direct::bounds(model)
    }
    fn model_normals(&mut self, model: EeGfxModel) {
        raster_direct::normals(model)
    }
    fn sprite(
        &mut self,
        kind: u32,
        position: &Ge3DPoint,
        color: EeGfxColor,
        rotation: f32,
        size: f32,
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    ) {
        crate::gfx::effect_batch::sprite(self, kind, position, color, rotation, size, alpha, brightness, alpha_ref)
    }
    fn get_alpha_ref(&mut self) -> f32 {
        scene(|s| s.alpha_ref)
    }
    fn get_blending(&mut self) -> (u32, u32) {
        scene(|s| s.blending)
    }
    fn create_model(&mut self, polygons: u32, vertices: u32, sub_models: u32, name: &str, flags: u32) -> EeGfxModel {
        raster_direct::create_model(ModelCounts { polygons, vertices, sub_models }, name, flags)
    }
    fn create_sub_model(&mut self, polygons: u32, vertices: u32, parent: EeGfxModel) -> EeGfxModel {
        raster_direct::create_sub_model(polygons, vertices, parent)
    }
    fn model_reference(&mut self, model: EeGfxModel) {
        raster_direct::reference(model)
    }
    fn model_dereference(&mut self, model: EeGfxModel) {
        raster_direct::dereference(model)
    }
    fn sub_model(&mut self, model: EeGfxModel, index: u32) -> EeGfxModel {
        raster_direct::sub_model(model, index)
    }
    fn store_mesh(&mut self, model: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
        raster_direct::store_mesh(model, vertices, triangles)
    }
    fn material_ranges(&mut self, model: EeGfxModel, polygons: u32, vertices: u32) {
        raster_direct::material_ranges(model, polygons, vertices)
    }
    fn bounding_radius(&mut self, model: EeGfxModel) -> f32 {
        raster_direct::bounding_radius(model)
    }
    fn bounding_volumes(&mut self, model: EeGfxModel) -> Option<ModelVolumes> {
        raster_direct::bounding_volumes(model)
    }
    fn copy_vertices(&mut self, from: EeGfxModel, to: EeGfxModel, normals: bool) {
        raster_direct::copy_vertices(from, to, normals)
    }
    fn texture_wrap(&mut self, texture: EeGfxTexture) {
        raster_direct::texture_wrap(texture)
    }
    fn load_texture(&mut self, name: &str, load: &EeGfxTextureLoad) -> EeGfxTexture {
        (self.load_texture)(name, load)
    }
    fn screen_line(&mut self, from: (f32, f32), to: (f32, f32), opacity0: f32, opacity1: f32) -> i32 {
        (self.screen_line)(from.0, from.1, to.0, to.1, opacity0, opacity1)
    }

    fn get_alpha_testing(&mut self) -> u32 {
        scene(|s| s.alpha_testing)
    }
    fn texture_32bit(&mut self) -> bool {
        (self.texture_32bit)()
    }
    fn can_modulate_alpha(&mut self) -> bool {
        (self.can_modulate_alpha)()
    }
    fn set_ambient_intensity(&mut self, value: f32) {
        scene(|s| s.set_ambient_intensity(value))
    }
    fn get_fog_attributes(&mut self) -> EeGfxFogAttributes {
        let f = scene(|s| s.fog);
        let [red, green, blue] = f.color;
        EeGfxFogAttributes {
            kind: f.kind,
            color: EeGfxColor { red, green, blue },
            start: f.start,
            end: f.end,
            scale: f.scale,
        }
    }
    fn set_fog_type(&mut self, kind: u32) {
        scene(|s| s.fog.kind = kind)
    }
    fn set_fog_color(&mut self, color: EeGfxColor) {
        scene(|s| s.set_fog_color([color.red, color.green, color.blue]))
    }
    fn set_fog_range(&mut self, start: f32, end: f32) {
        scene(|s| s.set_fog_range(start, end))
    }
    fn frame_textures(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        raster_direct::frame_textures(model, texture)
    }
    fn group_color(&mut self, object: EeGfxObject, color: EeGfxColor, part: u32) {
        raster_direct::group_color(object, color, part)
    }
    fn sub_model_offset(&mut self, model: EeGfxModel, scale: f32) -> GeTransformation {
        raster_direct::sub_model_offset(model, scale)
    }
    fn bar_set(&mut self, which: u32, rect: Option<&GeRectangle>, colors: Option<&[EeGfxColor; 4]>) {
        let r = rect.map_or(std::ptr::null(), |r| r as *const GeRectangle);
        let c = colors.map_or(std::ptr::null(), |c| c.as_ptr());
        (self.bar_set)(which, r, c)
    }
    fn bar_draw(&mut self, which: u32) -> i32 {
        (self.bar_draw)(which)
    }
    fn screen_lines(&mut self, lines: &[EeGfxScreenLine], start_u: f32, end_u: f32) -> i32 {
        (self.screen_lines)(lines.as_ptr(), lines.len() as u32, start_u, end_u)
    }
    fn label(
        &mut self,
        text: &[u8],
        x: f32,
        y: f32,
        color: EeGfxColor,
        font: u32,
        view: &GeRectangle,
        strip: &GeRectangle,
        bottom: f32,
    ) {
        let mut bytes = Vec::with_capacity(text.len() + 1);
        bytes.extend_from_slice(text);
        bytes.push(0);
        (self.label)(bytes.as_ptr(), x, y, color, font, view, strip, bottom)
    }
    fn camera_inverse(&mut self) -> GeTransformation {
        (self.camera_inverse)()
    }
    fn camera_pitch(&mut self) -> f32 {
        (self.camera_pitch)()
    }
    fn batch_quad(&mut self, which: u32, quad: &EeGfxEffectQuad, index: u32) {
        let kind = crate::renderer::effects::EffectBatchKind::from_batch(
            which == crate::gfx::effect_batch::EE_GFX_BATCH_CAMERA,
        );
        crate::gfx::effect_batch::store_quad(kind, quad, index)
    }
    fn batch_draw(&mut self, which: u32, count: u32, texture: EeGfxTexture) -> i32 {
        let kind = crate::renderer::effects::EffectBatchKind::from_batch(
            which == crate::gfx::effect_batch::EE_GFX_BATCH_CAMERA,
        );
        crate::gfx::effect_batch::with_vertices(kind, count, |vertices| (self.batch_draw)(kind, vertices, texture))
    }
    fn scene_reads(&mut self) -> SceneReads {
        SceneReads {
            state: scene(|s| s.clone()),
            camera: (self.camera)(),
            camera_inverse: (self.camera_inverse)(),
            camera_yaw: (self.camera_yaw)(),
            camera_pitch: (self.camera_pitch)(),
            standing_plane: crate::gfx::effect_batch::plane_model(true),
            lighting: (self.lighting_inputs)(),
            fog: FogAnswer::Computed,
            screen: {
                let (viewport, orthographic) = (self.frame_view)();
                ScreenAnswer::Viewport { viewport: Box::new(viewport), orthographic }
            },
            can_modulate_alpha: (self.can_modulate_alpha)(),
            models: ModelAnswer::Cache,
        }
    }
}

/// A rasterizer that logs every call (the tests').
#[cfg(test)]
#[derive(Default)]
pub struct LogRaster {
    pub calls: Vec<String>,
    pub fog: u32,
    pub ambient: EeGfxColor,
    pub fog_value: f32,
    pub camera: GeTransformation,
    pub culling: u32,
    /// vertex array 0's points
    pub vertices: Vec<Ge3DPoint>,
    /// the alpha reference `get_alpha_ref` answers
    pub alpha_ref: f32,
    /// the models made (`create_model`, `create_sub_model`), built in Rust, and in the order made
    pub built: crate::renderer::built_models::BuiltModels,
    pub made: Vec<EeGfxModel>,
    /// what `get_alpha_testing`, `texture_32bit`, `can_modulate_alpha`, `get_fog_attributes` answer
    pub alpha_testing: u32,
    pub texture_32bit: bool,
    pub can_modulate: bool,
    pub fog_attributes: EeGfxFogAttributes,
}

#[cfg(test)]
impl LogRaster {
    /// The model behind a handle `create_model` or `create_sub_model` gave.
    pub fn model(&self, model: EeGfxModel) -> crate::renderer::built_models::BuiltView {
        match model {
            EeGfxModel::Built(id) => self.built.view(id).expect("a live built model"),
            EeGfxModel::None | EeGfxModel::Loaded(_) => panic!("not a built model"),
        }
    }
    /// The names of the models made, in the order made.
    pub fn made_names(&self) -> Vec<String> {
        self.made.iter().map(|&m| self.model(m).name).collect()
    }
    /// A model's sub-model `index` (`GetSubModel`).
    pub fn sub(&self, model: EeGfxModel, index: usize) -> EeGfxModel {
        EeGfxModel::Built(self.model(model).subs[index].expect("a sub-model"))
    }
}

/// A model's number in the log: a built one's slot + 1 (the order made, while none went), a loaded one's index (0 for
/// none).
#[cfg(test)]
pub fn log_id(model: EeGfxModel) -> usize {
    match model {
        EeGfxModel::Built(id) => id.index() as usize + 1,
        EeGfxModel::Loaded(h) => h.index() as usize,
        EeGfxModel::None => 0,
    }
}

#[cfg(test)]
impl Raster for LogRaster {
    fn set_alpha_ref(&mut self, value: f32) {
        self.calls.push(format!("alpharef {value}"));
    }
    fn get_fog(&mut self) -> u32 {
        self.fog
    }
    fn set_fog(&mut self, state: u32) {
        self.calls.push(format!("fog {state}"));
    }
    fn get_ambient(&mut self) -> EeGfxColor {
        self.ambient
    }
    fn set_ambient(&mut self, c: EeGfxColor) {
        self.calls.push(format!("ambient {} {} {}", c.red, c.green, c.blue));
    }
    fn set_zbuffer(&mut self, mode: u32) {
        self.calls.push(format!("zbuffer {mode}"));
    }
    fn set_blending(&mut self, source: u32, destination: u32) {
        self.calls.push(format!("blend {source} {destination}"));
    }
    fn set_shading_source(&mut self, source: u32) {
        self.calls.push(format!("shading {source}"));
    }
    fn set_alpha_testing(&mut self, state: u32) {
        self.calls.push(format!("alphatest {state}"));
    }
    fn lighting(&mut self, kind: EeGfxLighting) {
        self.calls.push(format!("lighting {kind:?}"));
    }
    fn fog_factor(&mut self, l: &Ge3DPoint, fog: u32) -> f32 {
        self.calls.push(format!("fogfactor {} {} {} {fog}", l.x, l.y, l.z));
        self.fog_value
    }
    fn model_opacity(&mut self, _model: EeGfxModel, opacity: f32) {
        self.calls.push(format!("opacity {opacity}"));
    }
    fn model_transform(&mut self, _model: EeGfxModel, t: &GeTransformation) {
        self.calls.push(format!("transform {} {} {}", t.m[0][3], t.m[1][3], t.m[2][3]));
    }
    fn model_scale(&mut self, _model: EeGfxModel, scale: f32) {
        self.calls.push(format!("scale {scale}"));
    }
    fn model_draw(&mut self, _model: EeGfxModel, opacity: f32) -> i32 {
        self.calls.push(format!("draw {opacity}"));
        0
    }
    fn model_texture(&mut self, _model: EeGfxModel, _texture: EeGfxTexture) {
        self.calls.push("texture".into());
    }
    fn model_scroll_v(&mut self, _model: EeGfxModel, delta: f32) {
        self.calls.push(format!("scroll {delta}"));
    }
    fn model_restore_v(&mut self, _model: EeGfxModel) {
        self.calls.push("restore".into());
    }
    fn model_color(&mut self, _model: EeGfxModel, c: EeGfxColor) {
        self.calls.push(format!("color {} {} {}", c.red, c.green, c.blue));
    }
    fn model_own_texture(&mut self, _model: EeGfxModel, _texture: EeGfxTexture) {
        self.calls.push("own texture".into());
    }
    fn camera(&mut self) -> GeTransformation {
        self.camera
    }
    fn standing_plane(&mut self) -> EeGfxModel {
        EeGfxModel::NULL
    }
    fn depth_range(&mut self, near: f32, far: f32) {
        self.calls.push(format!("depth {near} {far}"));
    }
    fn set_zcompare(&mut self, mode: u32) {
        self.calls.push(format!("zcompare {mode}"));
    }
    fn model_material_opacity(&mut self, _model: EeGfxModel, opacity: f32) {
        self.calls.push(format!("material opacity {opacity}"));
    }
    fn model_transform_scaled(&mut self, _model: EeGfxModel, t: &GeTransformation, x: f32, y: f32, z: f32) {
        self.calls.push(format!("transform {} {} {} scaled {x} {y} {z}", t.m[0][3], t.m[1][3], t.m[2][3]));
    }
    fn model_frame(&mut self, _model: EeGfxModel, frame: u32) {
        self.calls.push(format!("frame {frame}"));
    }
    fn model_pre_transform(&mut self, _model: EeGfxModel, t: &GeTransformation) {
        self.calls.push(format!("pre {}", t.m[0][0]));
    }
    fn model_scroll_u(&mut self, _model: EeGfxModel, delta: f32) {
        self.calls.push(format!("scroll u {delta}"));
    }
    fn model_restore_u(&mut self, _model: EeGfxModel) {
        self.calls.push("restore u".into());
    }
    fn get_culling(&mut self) -> u32 {
        self.culling
    }
    fn set_culling(&mut self, mode: u32) {
        self.calls.push(format!("culling {mode}"));
    }
    fn model_shift_v(&mut self, _model: EeGfxModel, delta: f32) {
        self.calls.push(format!("shift v {delta}"));
    }
    fn ground_quad(
        &mut self,
        c: &Ge3DPoint,
        k: EeGfxColor,
        yaw: f32,
        size: f32,
        heights: &[f32; 4],
        brightness: f32,
        alpha_ref: f32,
    ) {
        self.calls.push(format!(
            "quad {} {} {} color {} {} {} yaw {yaw} size {size} heights {heights:?} {brightness} {alpha_ref}",
            c.x, c.y, c.z, k.red, k.green, k.blue
        ));
    }
    fn ground_strip(
        &mut self,
        a: &Ge3DPoint,
        b: &Ge3DPoint,
        width: f32,
        k: EeGfxColor,
        offset: (f32, f32),
        size: (f32, f32),
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    ) {
        self.calls.push(format!(
            "strip {} {} {} to {} {} {} width {width} color {} {} {} offset {offset:?} size {size:?} {alpha} {brightness} {alpha_ref}",
            a.x, a.y, a.z, b.x, b.y, b.z, k.red, k.green, k.blue
        ));
    }
    fn texture_frame(&mut self, _texture: EeGfxTexture, frame: u32) {
        self.calls.push(format!("frame {frame}"));
    }
    fn camera_yaw(&mut self) -> f32 {
        0.25
    }
    fn get_zbuffer(&mut self) -> u32 {
        0
    }
    fn get_zcompare(&mut self) -> u32 {
        0
    }
    fn model_tween(&mut self, _model: EeGfxModel, next: u32, fraction: f32) {
        self.calls.push(format!("tween {next} {fraction}"));
    }
    fn screen_point(&mut self, p: &Ge3DPoint) -> (f32, f32) {
        self.calls.push(format!("screen {} {} {}", p.x, p.y, p.z));
        (p.x * 10.0, p.y * 10.0)
    }
    fn draw_text(&mut self, x: f32, y: f32, text: &str, k: EeGfxColor) {
        self.calls.push(format!("text {x} {y} {text} color {} {} {}", k.red, k.green, k.blue));
    }
    fn model_stretch(&mut self, _model: EeGfxModel, length: f32, width: f32, scroll: f32) {
        self.calls.push(format!("stretch {length} {width} {scroll}"));
    }
    fn model_unstretch(&mut self, _model: EeGfxModel) {
        self.calls.push("unstretch".into());
    }
    // a made model's own points; `vertices` for any other (a GE) model
    fn vertex_count(&mut self, model: EeGfxModel) -> u32 {
        match model {
            EeGfxModel::Built(id) => self.built.vertex_count(id),
            EeGfxModel::None | EeGfxModel::Loaded(_) => self.vertices.len() as u32,
        }
    }
    fn vertex_point(&mut self, model: EeGfxModel, index: u32) -> Ge3DPoint {
        match model {
            EeGfxModel::Built(id) => self.built.vertex_point(id, index),
            EeGfxModel::None | EeGfxModel::Loaded(_) => self.vertices[index as usize],
        }
    }
    fn set_vertex_point(&mut self, model: EeGfxModel, index: u32, p: &Ge3DPoint) {
        match model {
            EeGfxModel::Built(id) => self.built.set_vertex_point(id, index, p),
            EeGfxModel::None | EeGfxModel::Loaded(_) => self.vertices[index as usize] = *p,
        }
        self.calls.push(format!("point {index} {} {} {}", p.x, p.y, p.z));
    }
    fn model_bounds(&mut self, _model: EeGfxModel) {
        self.calls.push("bounds".into());
    }
    fn model_normals(&mut self, _model: EeGfxModel) {
        self.calls.push("normals".into());
    }
    fn sprite(
        &mut self,
        kind: u32,
        p: &Ge3DPoint,
        k: EeGfxColor,
        rotation: f32,
        size: f32,
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    ) {
        self.calls.push(format!(
            "sprite {kind} {} {} {} color {} {} {} rotation {rotation} size {size} {alpha} {brightness} {alpha_ref}",
            p.x, p.y, p.z, k.red, k.green, k.blue
        ));
    }
    fn get_alpha_ref(&mut self) -> f32 {
        self.alpha_ref
    }
    fn get_blending(&mut self) -> (u32, u32) {
        (7, 8)
    }
    fn create_model(&mut self, polygons: u32, vertices: u32, sub_models: u32, name: &str, flags: u32) -> EeGfxModel {
        self.calls.push(format!("create {name} {polygons} {vertices} {sub_models} {flags}"));
        let counts = ModelCounts { polygons, vertices, sub_models };
        let model = EeGfxModel::Built(self.built.create(counts, name, flags == 1));
        self.made.push(model);
        model
    }
    fn create_sub_model(&mut self, polygons: u32, vertices: u32, parent: EeGfxModel) -> EeGfxModel {
        self.calls.push(format!("create sub {polygons} {vertices} of {}", log_id(parent)));
        let EeGfxModel::Built(parent) = parent else { return EeGfxModel::NULL };
        let model = self.built.create_sub(polygons, vertices, parent).map_or(EeGfxModel::NULL, EeGfxModel::Built);
        self.made.push(model);
        model
    }
    fn model_reference(&mut self, model: EeGfxModel) {
        self.calls.push(format!("reference {}", log_id(model)));
    }
    fn model_dereference(&mut self, model: EeGfxModel) {
        self.calls.push(format!("dereference {}", log_id(model)));
    }
    fn sub_model(&mut self, model: EeGfxModel, index: u32) -> EeGfxModel {
        match model {
            EeGfxModel::Built(id) => self.built.sub_model(id, index).map_or(EeGfxModel::NULL, EeGfxModel::Built),
            EeGfxModel::None | EeGfxModel::Loaded(_) => EeGfxModel::NULL,
        }
    }
    fn store_mesh(&mut self, model: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
        self.calls.push(format!("store {} {} {}", log_id(model), vertices.len(), triangles.len()));
        if let EeGfxModel::Built(id) = model {
            self.built.store_mesh(id, vertices, triangles);
        }
    }
    fn material_ranges(&mut self, model: EeGfxModel, polygons: u32, vertices: u32) {
        self.calls.push(format!("ranges {} {polygons} {vertices}", log_id(model)));
    }
    fn bounding_radius(&mut self, model: EeGfxModel) -> f32 {
        self.calls.push(format!("radius {}", log_id(model)));
        2.0
    }
    fn bounding_volumes(&mut self, model: EeGfxModel) -> Option<ModelVolumes> {
        match model {
            EeGfxModel::Built(id) => self.built.bounding_volumes(id),
            EeGfxModel::None | EeGfxModel::Loaded(_) => None,
        }
    }
    fn copy_vertices(&mut self, from: EeGfxModel, to: EeGfxModel, normals: bool) {
        self.calls.push(format!("copy {} {} {normals}", log_id(from), log_id(to)));
        if let (EeGfxModel::Built(from), EeGfxModel::Built(to)) = (from, to) {
            self.built.copy_vertices(from, to, normals);
        }
    }
    fn texture_wrap(&mut self, _texture: EeGfxTexture) {
        self.calls.push("wrap".into());
    }
    fn load_texture(&mut self, name: &str, load: &EeGfxTextureLoad) -> EeGfxTexture {
        self.calls.push(format!(
            "texture {name} {} {} {} {} {}",
            load.pixel_depth, load.has_alpha, load.min_filter, load.mip_filter, load.addressing
        ));
        EeGfxTexture::for_test(0x7700)
    }
    fn screen_line(&mut self, from: (f32, f32), to: (f32, f32), opacity0: f32, opacity1: f32) -> i32 {
        self.calls.push(format!("line {} {} {} {} {opacity0} {opacity1}", from.0, from.1, to.0, to.1));
        0
    }

    fn get_alpha_testing(&mut self) -> u32 {
        self.alpha_testing
    }
    fn texture_32bit(&mut self) -> bool {
        self.texture_32bit
    }
    fn can_modulate_alpha(&mut self) -> bool {
        self.can_modulate
    }
    fn set_ambient_intensity(&mut self, value: f32) {
        self.calls.push(format!("ambient intensity {value}"));
    }
    fn get_fog_attributes(&mut self) -> EeGfxFogAttributes {
        self.fog_attributes
    }
    fn set_fog_type(&mut self, kind: u32) {
        self.calls.push(format!("fog type {kind}"));
    }
    fn set_fog_color(&mut self, c: EeGfxColor) {
        self.calls.push(format!("fog color {} {} {}", c.red, c.green, c.blue));
    }
    fn set_fog_range(&mut self, start: f32, end: f32) {
        self.calls.push(format!("fog range {start} {end}"));
    }
    fn frame_textures(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        self.calls.push(format!("frame textures {} {}", log_id(model), texture.log_value()));
    }
    fn group_color(&mut self, object: EeGfxObject, c: EeGfxColor, part: u32) {
        self.calls.push(format!("group {} {} {} {} {part}", object as usize, c.red, c.green, c.blue));
    }
    fn sub_model_offset(&mut self, model: EeGfxModel, scale: f32) -> GeTransformation {
        self.calls.push(format!("offset {} {scale}", log_id(model)));
        GeTransformation::IDENTITY
    }
    fn bar_set(&mut self, which: u32, rect: Option<&GeRectangle>, colors: Option<&[EeGfxColor; 4]>) {
        if let Some(r) = rect {
            self.calls.push(format!("bar {which} rect {} {} {} {}", r.left, r.top, r.right, r.bottom));
        }
        if let Some(c) = colors {
            self.calls.push(format!("bar {which} colors {} {} {}", c[0].green, c[1].green, c[2].green));
        }
    }
    fn bar_draw(&mut self, which: u32) -> i32 {
        self.calls.push(format!("bar {which} draw"));
        0
    }
    fn screen_lines(&mut self, lines: &[EeGfxScreenLine], start_u: f32, end_u: f32) -> i32 {
        self.calls.push(format!("lines {} {start_u} {end_u}", lines.len()));
        0
    }
    fn label(
        &mut self,
        text: &[u8],
        x: f32,
        y: f32,
        c: EeGfxColor,
        font: u32,
        _view: &GeRectangle,
        _strip: &GeRectangle,
        bottom: f32,
    ) {
        let t = String::from_utf8_lossy(text);
        self.calls.push(format!("label {t} {x} {y} {} {font} {bottom}", c.red));
    }
    fn camera_inverse(&mut self) -> GeTransformation {
        GeTransformation::IDENTITY
    }
    fn camera_pitch(&mut self) -> f32 {
        0.0
    }
    fn batch_quad(&mut self, which: u32, _quad: &EeGfxEffectQuad, index: u32) {
        self.calls.push(format!("batch quad {which} {index}"));
    }
    fn batch_draw(&mut self, which: u32, count: u32, texture: EeGfxTexture) -> i32 {
        self.calls.push(format!("batch draw {which} {count} {}", texture.log_value()));
        0
    }
    /// The log's fixed answers as a draw list's (they do not follow the list's changes here either: a getter after a
    /// change answers the list's tracked value, which a pin would show).
    fn scene_reads(&mut self) -> SceneReads {
        let mut state = crate::renderer::scene_state::SceneState::default();
        state.fog_state = self.fog;
        state.set_ambient_color([self.ambient.red, self.ambient.green, self.ambient.blue]);
        state.culling = self.culling;
        state.alpha_ref = self.alpha_ref;
        state.alpha_testing = self.alpha_testing;
        state.blending = self.get_blending();
        state.z_buffer = self.get_zbuffer();
        state.z_compare = self.get_zcompare();
        let f = self.fog_attributes;
        state.fog = crate::renderer::scene_state::FogAttributes {
            kind: f.kind,
            color: [f.color.red, f.color.green, f.color.blue],
            start: f.start,
            end: f.end,
            scale: f.scale,
        };
        SceneReads {
            state,
            camera: self.camera,
            camera_inverse: self.camera_inverse(),
            camera_yaw: self.camera_yaw(),
            camera_pitch: self.camera_pitch(),
            standing_plane: self.standing_plane(),
            lighting: EeGfxLightingInputs::default(),
            fog: FogAnswer::Fixed(self.fog_value),
            screen: ScreenAnswer::Scaled(10.0),
            can_modulate_alpha: self.can_modulate,
            models: ModelAnswer::Identity,
        }
    }
}
