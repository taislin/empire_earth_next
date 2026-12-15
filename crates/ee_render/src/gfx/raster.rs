//! The rasterizer as Rust draws reach it: the game's table (`EeGfxRaster`, ee_game's `ro_raster.rs`) of what a draw
//! list's replay hands on (the capture's lighting set-ups, a model's draw, the depth range, the screen-space texts,
//! lines and bars, a flushed effect batch) and what a list answers (the camera, the screen, the lighting inputs, the
//! texture loads). Rust code draws into a [`DrawList`] and replays it into the table (`DrawList::replay`); the tests
//! log it (`DrawList::log_lines` into a `LogRaster`, the tests' answers).
//!
//! Drawn only (the renderer's thread).

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, GeRectangle, GeTransformation};

use crate::gfx::draw_list::{DrawList, FogAnswer, Resources, SceneReads, ScreenAnswer};
use crate::gfx::effects::EeGfxColor;
use crate::gfx::lighting::{EeGfxLighting, EeGfxLightingInputs};
#[cfg(test)]
use crate::gfx::raster_direct;
use crate::gfx::raster_direct::scene;
use crate::renderer::built_models::BuiltModelId;
pub use crate::renderer::built_models::ModelCounts;
use crate::renderer::textures::{AnimatedTextureId, MaterialTexture};
use crate::renderer::world2d::BarSlot;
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
    /// `Draw(model, screen, opacity, gOrthographicView)`
    pub model_draw: fn(model: EeGfxModel, opacity: f32),
    /// the render snapshot's camera transformation (`gRenderSnapshot.mCamera`)
    pub camera: fn() -> GeTransformation,
    /// the main viewport's depth range, then the viewport set on the rasterizer (`gU4E8F08`)
    pub depth_range: fn(near: f32, far: f32),
    /// the camera's yaw (`gRenderSnapshot.mCameraYaw`)
    pub camera_yaw: fn() -> f32,
    /// `GetScreenPoint`: the world point's place on the screen (the camera, then the main viewport)
    pub frame_view: fn() -> (crate::geval::viewport::GeViewport, bool),
    /// a `GEText` in Tahoma 10, transparent and centred at (`x`, `y`) in `color`, its text the UTF-8
    /// `text`, drawn by `DrawClippedText` clipped to the viewport's view rectangle on the main game form (the scenario
    /// editor's under a free camera)
    pub draw_text: fn(x: f32, y: f32, text: &[u8], color: EeGfxColor),
    /// the renderer's texture `name` (a game texture name) loaded as `load` asks, sampled with its stage (the
    /// texture manager's `LoadTexture(name, description)` and stage settings, made by the renderer: R4.5b step 5);
    /// none when its file is not found
    pub load_texture: fn(name: &str, load: &EeGfxTextureLoad) -> EeGfxTexture,
    /// a `GELine` from (`x0`, `y0`) to (`x1`, `y1`) on the screen, its opacity `opacity0` to `opacity1`
    /// (`SetOpacityPerVertex`), drawn (`Draw(&line, 1, screen)`); the draw's result
    pub screen_line: fn(x0: f32, y0: f32, x1: f32, y1: f32, opacity0: f32, opacity1: f32) -> i32,

    /// the screen's `Get32BitTextureSupport`
    pub texture_32bit: fn() -> bool,
    /// Update the bar rectangle and vertex colours independently. Omitted values stay unchanged.
    pub bar_set: fn(slot: BarSlot, rect: Option<GeRectangle>, colors: Option<[EeGfxColor; 4]>),
    pub bar_draw: fn(slot: BarSlot),
    /// One batch of at most 64 lines in the line texture from u `start_u` to `end_u`.
    pub screen_lines: fn(lines: &[EeGfxScreenLine], start_u: f32, end_u: f32),
    /// a unit's label (`EEROUnits::DrawLabels`, 0x516692): a transparent centred `GEText` in the labels' font (`font`:
    /// 0 the default, 1 Tahoma 12, 2 Tahoma 16) and `color`, its text the UTF-8 `text`, at (`x`, `y`),
    /// drawn clipped by the targets `label_targets` gives for its height (none under the free camera): the main game
    /// form's `view` and `strip`, or the scenario editor's `view`
    pub label: fn(
        text: &[u8],
        x: f32,
        y: f32,
        color: EeGfxColor,
        font: u32,
        view: &GeRectangle,
        strip: &GeRectangle,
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
    ),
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

impl EeGfxRaster {
    /// What a draw list answers, taken now.
    pub fn scene_reads(&self) -> SceneReads {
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
        }
    }

    /// How a draw list builds models and loads textures.
    pub fn resources(&self) -> Resources {
        Resources::Live { load_texture: self.load_texture, texture_32bit: self.texture_32bit }
    }

    /// A list for a draw (`draws`: answering the reads taken now) or for an operation that draws nothing (a step, a
    /// load, a build: no reads).
    pub fn list(&self, draws: bool) -> DrawList {
        if draws {
            DrawList::new(self.resources(), self.scene_reads())
        } else {
            DrawList::unread(self.resources())
        }
    }

    /// `f`'s list (made as [`EeGfxRaster::list`] makes it) replayed into the table; `f`'s result.
    pub fn drawn<T>(&self, draws: bool, f: impl FnOnce(&mut DrawList) -> T) -> T {
        let mut list = self.list(draws);
        let result = f(&mut list);
        list.replay(self);
        result
    }
}

/// The tests' rasterizer: its answers to a draw list's reads and the log of every item (`DrawList::log_lines`).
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
    pub vertices: Vec<ee_base::math::types::Ge3DPoint>,
    /// the alpha reference `get_alpha_ref` answers
    pub alpha_ref: f32,
    /// the models made (`create_model`, `create_sub_model`) in the order made; they are built in the test thread's
    /// table (`raster_direct`), which the draw lists share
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
            EeGfxModel::Built(id) => raster_direct::built_view(id).expect("a live built model"),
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
pub(crate) fn log_id(model: EeGfxModel) -> usize {
    match model {
        EeGfxModel::Built(id) => id.index() as usize + 1,
        EeGfxModel::Loaded(h) => h.index() as usize,
        EeGfxModel::None => 0,
    }
}

#[cfg(test)]
impl LogRaster {
    /// The log's fixed answers as a draw list's (they do not follow the list's changes here either: a getter after a
    /// change answers the list's tracked value, which a pin would show).
    pub fn scene_reads(&self) -> SceneReads {
        let mut state = crate::renderer::scene_state::SceneState::default();
        state.fog_state = self.fog;
        state.set_ambient_color([self.ambient.red, self.ambient.green, self.ambient.blue]);
        state.culling = self.culling;
        state.alpha_ref = self.alpha_ref;
        state.alpha_testing = self.alpha_testing;
        state.blending = (7, 8);
        state.z_buffer = 0;
        state.z_compare = 0;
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
            camera_inverse: GeTransformation::IDENTITY,
            camera_yaw: 0.25,
            camera_pitch: 0.0,
            standing_plane: EeGfxModel::NULL,
            lighting: EeGfxLightingInputs::default(),
            fog: FogAnswer::Fixed(self.fog_value),
            screen: ScreenAnswer::Scaled(10.0),
            can_modulate_alpha: self.can_modulate,
        }
    }

    /// How the tests' lists build models (the shared table, logged only) and load textures.
    pub fn resources(&self) -> Resources {
        Resources::Log { texture_32bit: self.texture_32bit, vertices: self.vertices.clone() }
    }

    /// A list on the log's answers (`draws`: with reads), as the table's `list`.
    pub fn list(&self, draws: bool) -> DrawList {
        if draws {
            DrawList::new(self.resources(), self.scene_reads())
        } else {
            DrawList::unread(self.resources())
        }
    }

    /// `f`'s list logged (`DrawList::log_lines`); `f`'s result. The tests' `EeGfxRaster::drawn`.
    pub fn drawn<T>(&mut self, draws: bool, f: impl FnOnce(&mut DrawList) -> T) -> T {
        let mut list = self.list(draws);
        let result = f(&mut list);
        list.log_lines(self);
        result
    }
}
