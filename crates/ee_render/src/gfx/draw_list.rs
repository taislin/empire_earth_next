//! The effects' draw list: what an effect's draw does, as values (renderer plan, R4 step 5 "typed draw lists").
//!
//! An effect kind no longer calls the rasterizer: it pushes its state changes, its model operations and draws, and its
//! sprites, ground quads and strips into a [`DrawList`], in the order it made them. What it reads while drawing (the
//! camera, the scene's states as its own changes left them, the fog factor at a point) the list answers from a
//! [`SceneReads`] taken before the draw, so recording touches nothing outside the list. The list is then consumed in
//! one go, in its order: [`DrawList::replay`] hands each item to the renderer's recorders (the raster table) or, in the
//! tests, to `LogRaster`, whose lines (the kinds' pins) are therefore unchanged by the move.
//!
//! The scene's states the list answers are the renderer's `SceneState` as the draw found it, changed by every state
//! change the list holds (a lighting set-up's too: `lighting::lighting`'s ops), as the rasterizer's record was when the
//! effects called it directly.
//!
//! Drawn only (the renderer's thread).

use ee_base::math::types::{Ge3DPoint, GeRectangle, GeTransformation};

use crate::geval::viewport::GeViewport;
use crate::gfx::effects::EeGfxColor;
use crate::gfx::lighting::{lighting, EeGfxLighting, EeGfxLightingInputs, EeGfxRasterOpKind};
use crate::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex};
use crate::gfx::raster::{
    EeGfxFogAttributes, EeGfxModel, EeGfxObject, EeGfxScreenLine, EeGfxTexture, Raster, EE_GFX_SPRITE_BLENDED,
    EE_GFX_SPRITE_GLOW, EE_GFX_SPRITE_GROUND,
};
use crate::renderer::scene_state::{FogAttributes, SceneState};
use crate::renderer::world2d::BarSlot;

/// How a list answers `fog_factor` (`GetFogFactor`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FogAnswer {
    /// Computed as the game does (`picker::fog_factor`): from the fog's range and the camera inverse.
    Computed,
    /// The tests' rasterizer's fixed answer.
    #[cfg(test)]
    Fixed(f32),
}

/// How a list answers `screen_point` (`GetScreenPoint`).
#[derive(Clone, Debug, PartialEq)]
pub enum ScreenAnswer {
    /// Projected through the main viewport as the game does (`units::screen_point`).
    Viewport { viewport: Box<GeViewport>, orthographic: bool },
    /// The tests' rasterizer's answer: the point's x and y scaled.
    #[cfg(test)]
    Scaled(f32),
}

/// What a draw reads, taken before it.
#[derive(Clone, Debug)]
pub struct SceneReads {
    /// the 3D scene's draw state (the renderer's)
    pub state: SceneState,
    /// the render snapshot's camera, its yaw and pitch; the main viewport's camera inverse
    pub camera: GeTransformation,
    pub camera_inverse: GeTransformation,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    /// the standing plane model (`effect_batch::plane_model(true)`)
    pub standing_plane: EeGfxModel,
    /// what the lighting set-ups read (the environment's colours and intensities, the light fade, the sun ...)
    pub lighting: EeGfxLightingInputs,
    pub fog: FogAnswer,
    pub screen: ScreenAnswer,
    /// the card's `GetCanModulateTextureAlpha`
    pub can_modulate_alpha: bool,
    /// how a loaded model's sub-model offset is read
    pub models: ModelAnswer,
}

/// How a list answers `sub_model_offset` (a loaded model's geometry).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModelAnswer {
    /// Read from the model cache (`raster_direct::sub_model_offset`).
    Cache,
    /// The tests' rasterizer's answer: the identity.
    #[cfg(test)]
    Identity,
}

/// One model operation (`GEModel`'s setters and its draw, by the raster table's names).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModelOp {
    Opacity(f32),
    Transform(GeTransformation),
    TransformScaled(GeTransformation, [f32; 3]),
    PreTransform(GeTransformation),
    Scale(f32),
    Texture(EeGfxTexture),
    OwnTexture(EeGfxTexture),
    Color(EeGfxColor),
    MaterialOpacity(f32),
    Frame(u32),
    Tween {
        next: u32,
        fraction: f32,
    },
    ScrollU(f32),
    RestoreU,
    ScrollV(f32),
    RestoreV,
    ShiftV(f32),
    Stretch {
        length: f32,
        width: f32,
        scroll: f32,
    },
    Unstretch,
    /// its materials' textures framed as `texture`'s frames (`frame_textures`)
    FrameTextures(EeGfxTexture),
    /// the model drawn at `opacity` (`Draw(model, screen, opacity, ...)`)
    Draw {
        opacity: f32,
    },
}

/// Which effect batch a sprite goes to (`AddGlowSprite`: the camera batch, `AddGroundSprite`, `AddBlendedSprite`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteKind {
    Glow,
    Ground,
    Blended,
}

impl SpriteKind {
    /// The raster table's number for it (`EE_GFX_SPRITE_*`).
    pub fn raster_kind(self) -> u32 {
        match self {
            SpriteKind::Glow => EE_GFX_SPRITE_GLOW,
            SpriteKind::Ground => EE_GFX_SPRITE_GROUND,
            SpriteKind::Blended => EE_GFX_SPRITE_BLENDED,
        }
    }
}

/// A camera-facing or ground sprite of the effect batches (`sprite`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub kind: SpriteKind,
    pub position: Ge3DPoint,
    pub color: EeGfxColor,
    pub rotation: f32,
    pub size: f32,
    pub alpha: f32,
    pub brightness: f32,
    pub alpha_ref: f32,
}

/// A ground quad of the ground batch (`ground_quad`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundQuad {
    pub center: Ge3DPoint,
    pub color: EeGfxColor,
    pub yaw: f32,
    pub size: f32,
    pub heights: [f32; 4],
    pub brightness: f32,
    pub alpha_ref: f32,
}

/// A ground strip of the ground batch (`ground_strip`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundStrip {
    pub from: Ge3DPoint,
    pub to: Ge3DPoint,
    pub width: f32,
    pub color: EeGfxColor,
    pub offset: (f32, f32),
    pub size: (f32, f32),
    pub alpha: f32,
    pub brightness: f32,
    pub alpha_ref: f32,
}

/// One item of a draw list: a state change, a model's operation or draw, a texture's, a batch's sprite, quad or strip,
/// a screen-space line or text.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawItem {
    AlphaRef(f32),
    Fog(u32),
    Ambient(EeGfxColor),
    ZBuffer(u32),
    ZCompare(u32),
    Blending(u32, u32),
    ShadingSource(u32),
    AlphaTesting(u32),
    Culling(u32),
    /// one of the capture's lighting set-ups
    Lighting(EeGfxLighting),
    /// `GetFogFactor` at a point: its answer was the list's; the rasterizer's fog is turned off when `fog` is 1
    FogFactor {
        at: Ge3DPoint,
        fog: u32,
    },
    /// the main viewport's depth range
    DepthRange {
        near: f32,
        far: f32,
    },
    Model(EeGfxModel, ModelOp),
    TextureFrame(EeGfxTexture, u32),
    TextureWrap(EeGfxTexture),
    Sprite(Sprite),
    GroundQuad(GroundQuad),
    GroundStrip(GroundStrip),
    /// `GetScreenPoint` of a point: its answer was the list's (kept for the log)
    ScreenPoint(Ge3DPoint),
    /// a line between two screen points, its opacity from `opacity.0` to `opacity.1` (the marching order lines)
    ScreenLine {
        from: (f32, f32),
        to: (f32, f32),
        opacity: (f32, f32),
    },
    FogType(u32),
    FogColor(EeGfxColor),
    FogRange(f32, f32),
    AmbientIntensity(f32),
    /// a graphic object's colour group `part` coloured (its tag store's)
    GroupColor {
        object: EeGfxObject,
        color: EeGfxColor,
        part: u32,
    },
    /// a loaded model's sub-model offset read (its answer was the list's)
    SubModelOffset {
        model: EeGfxModel,
        scale: f32,
    },
    /// a bar rhombus set (its rectangle and corner colours, each kept when none)
    BarSet {
        slot: BarSlot,
        rect: Option<GeRectangle>,
        colors: Option<[EeGfxColor; 4]>,
    },
    /// a bar rhombus drawn
    BarDraw(BarSlot),
    /// screen lines in the line texture from u `start_u` to `end_u`, one batch
    ScreenLines {
        lines: Vec<EeGfxScreenLine>,
        start_u: f32,
        end_u: f32,
    },
    /// a unit's label (its text without a NUL) in `font`, clipped by `view` and `strip`
    Label {
        text: Vec<u8>,
        x: f32,
        y: f32,
        color: EeGfxColor,
        font: u32,
        view: GeRectangle,
        strip: GeRectangle,
        bottom: f32,
    },
    /// a built model's mesh stored (its vertices and triangles as set: `EEEffectMesh::Store`)
    StoreMesh {
        model: EeGfxModel,
        vertices: Vec<EeGfxMeshVertex>,
        triangles: Vec<EeGfxMeshTriangle>,
    },
    /// a centred transparent text at a screen point (the 3D goal's)
    Text {
        x: f32,
        y: f32,
        text: String,
        color: EeGfxColor,
    },
}

/// An effect's draw: its items in order and the reads it answers.
#[derive(Debug)]
pub struct DrawList {
    reads: Option<SceneReads>,
    items: Vec<DrawItem>,
}

impl DrawList {
    /// A list answering from `reads`.
    pub fn new(reads: SceneReads) -> DrawList {
        DrawList { reads: Some(reads), items: Vec::new() }
    }

    /// A list for an operation that draws nothing (a step, a load) or that only changes states: it answers no read.
    pub fn unread() -> DrawList {
        DrawList { reads: None, items: Vec::new() }
    }

    /// The items pushed, in order.
    pub fn items(&self) -> &[DrawItem] {
        &self.items
    }

    fn reads(&self) -> &SceneReads {
        self.reads.as_ref().expect("a draw list read outside a draw")
    }

    /// `f` on the tracked scene state (a list without reads tracks none: nothing reads it).
    fn track(&mut self, f: impl FnOnce(&mut SceneState)) {
        if let Some(reads) = self.reads.as_mut() {
            f(&mut reads.state);
        }
    }

    fn push(&mut self, item: DrawItem) {
        self.items.push(item);
    }

    /// The list's items handed to `x` in order: the renderer's recorders (the raster table) or the tests' log.
    pub fn replay<R: Raster + ?Sized>(self, x: &mut R) {
        for item in self.items {
            replay_item(x, item);
        }
    }

    // ---- the scene's states (the list's answers follow its own changes)

    pub fn set_alpha_ref(&mut self, value: f32) {
        self.track(|s| s.alpha_ref = value);
        self.push(DrawItem::AlphaRef(value));
    }
    pub fn get_alpha_ref(&mut self) -> f32 {
        self.reads().state.alpha_ref
    }
    pub fn get_fog(&mut self) -> u32 {
        self.reads().state.fog_state
    }
    pub fn set_fog(&mut self, state: u32) {
        self.track(|s| s.fog_state = state);
        self.push(DrawItem::Fog(state));
    }
    pub fn get_ambient(&mut self) -> EeGfxColor {
        let [red, green, blue] = self.reads().state.ambient_color();
        EeGfxColor { red, green, blue }
    }
    pub fn set_ambient(&mut self, color: EeGfxColor) {
        self.track(|s| s.set_ambient_color([color.red, color.green, color.blue]));
        self.push(DrawItem::Ambient(color));
    }
    pub fn get_zbuffer(&mut self) -> u32 {
        self.reads().state.z_buffer
    }
    pub fn set_zbuffer(&mut self, mode: u32) {
        self.track(|s| s.z_buffer = mode);
        self.push(DrawItem::ZBuffer(mode));
    }
    pub fn get_zcompare(&mut self) -> u32 {
        self.reads().state.z_compare
    }
    pub fn set_zcompare(&mut self, mode: u32) {
        self.track(|s| s.z_compare = mode);
        self.push(DrawItem::ZCompare(mode));
    }
    pub fn get_blending(&mut self) -> (u32, u32) {
        self.reads().state.blending
    }
    pub fn set_blending(&mut self, source: u32, destination: u32) {
        self.track(|s| s.blending = (source, destination));
        self.push(DrawItem::Blending(source, destination));
    }
    pub fn set_shading_source(&mut self, source: u32) {
        self.track(|s| s.shading_color_source = source);
        self.push(DrawItem::ShadingSource(source));
    }
    pub fn get_alpha_testing(&mut self) -> u32 {
        self.reads().state.alpha_testing
    }
    pub fn set_alpha_testing(&mut self, state: u32) {
        self.track(|s| s.alpha_testing = state);
        self.push(DrawItem::AlphaTesting(state));
    }
    pub fn get_culling(&mut self) -> u32 {
        self.reads().state.culling
    }
    pub fn set_culling(&mut self, mode: u32) {
        self.track(|s| s.culling = mode);
        self.push(DrawItem::Culling(mode));
    }
    pub fn get_fog_attributes(&mut self) -> EeGfxFogAttributes {
        let f = self.reads().state.fog;
        let [red, green, blue] = f.color;
        EeGfxFogAttributes {
            kind: f.kind,
            color: EeGfxColor { red, green, blue },
            start: f.start,
            end: f.end,
            scale: f.scale,
        }
    }

    /// One of the capture's lighting set-ups: its changes of the scene's states made on the list's answers too.
    pub fn lighting(&mut self, kind: EeGfxLighting) {
        let Some(reads) = self.reads.as_mut() else {
            self.push(DrawItem::Lighting(kind));
            return;
        };
        let ops = lighting(kind, &reads.lighting);
        let s = &mut reads.state;
        for op in ops.as_slice() {
            let (v, f) = (op.value, op.f);
            match op.kind {
                EeGfxRasterOpKind::Fog => s.fog_state = v,
                EeGfxRasterOpKind::FogColor => s.set_fog_color(f),
                EeGfxRasterOpKind::FogRange => s.set_fog_range(f[0], f[1]),
                EeGfxRasterOpKind::FogType => s.fog.kind = v,
                EeGfxRasterOpKind::AmbientColor => s.set_ambient_color(f),
                EeGfxRasterOpKind::AmbientIntensity => s.set_ambient_intensity(f[0]),
                EeGfxRasterOpKind::Lighting => s.lighting = v,
                // the scene's lights: not a state the draws read
                EeGfxRasterOpKind::RemoveLights
                | EeGfxRasterOpKind::LightColor
                | EeGfxRasterOpKind::LightIntensity
                | EeGfxRasterOpKind::LightDirection
                | EeGfxRasterOpKind::AddLight
                | EeGfxRasterOpKind::UpdateLight => {}
            }
        }
        self.push(DrawItem::Lighting(kind));
    }

    /// `GetFogFactor` (the picker's `fog_factor`): 1 unless `fog` is 1 (linear); else the fog's fade at the point's
    /// distance from the camera, and the scene's fog turned off.
    pub fn fog_factor(&mut self, location: &Ge3DPoint, fog: u32) -> f32 {
        self.push(DrawItem::FogFactor { at: *location, fog });
        if fog != 1 {
            return match self.reads().fog {
                FogAnswer::Computed => 1.0,
                #[cfg(test)]
                FogAnswer::Fixed(value) => value,
            };
        }
        let reads = self.reads.as_mut().expect("a draw list read outside a draw");
        reads.state.fog_state = 0;
        let attributes: FogAttributes = reads.state.fog;
        match reads.fog {
            FogAnswer::Computed => fog_fade(&attributes, &reads.camera_inverse, location),
            #[cfg(test)]
            FogAnswer::Fixed(value) => value,
        }
    }

    // ---- the units' scene

    pub fn can_modulate_alpha(&mut self) -> bool {
        self.reads().can_modulate_alpha
    }
    /// The fog's attributes set back as one value (`SetFogType`, `SetFogColor`, `SetFogRange`, in that order).
    pub fn set_fog_attributes(&mut self, fog: &EeGfxFogAttributes) {
        let kind = fog.kind;
        self.track(|s| s.fog.kind = kind);
        self.push(DrawItem::FogType(kind));
        self.set_fog_color(fog.color);
        self.set_fog_range(fog.start, fog.end);
    }
    pub fn set_fog_color(&mut self, color: EeGfxColor) {
        self.track(|s| s.set_fog_color([color.red, color.green, color.blue]));
        self.push(DrawItem::FogColor(color));
    }
    pub fn set_fog_range(&mut self, start: f32, end: f32) {
        self.track(|s| s.set_fog_range(start, end));
        self.push(DrawItem::FogRange(start, end));
    }
    pub fn set_ambient_intensity(&mut self, value: f32) {
        self.track(|s| s.set_ambient_intensity(value));
        self.push(DrawItem::AmbientIntensity(value));
    }
    pub fn group_color(&mut self, object: EeGfxObject, color: EeGfxColor, part: u32) {
        self.push(DrawItem::GroupColor { object, color, part });
    }
    /// A loaded model's sub-model offset at `scale` (its geometry, read now).
    pub fn sub_model_offset(&mut self, model: EeGfxModel, scale: f32) -> GeTransformation {
        self.push(DrawItem::SubModelOffset { model, scale });
        match self.reads().models {
            ModelAnswer::Cache => crate::gfx::raster_direct::sub_model_offset(model, scale),
            #[cfg(test)]
            ModelAnswer::Identity => GeTransformation::IDENTITY,
        }
    }
    pub fn bar_set(&mut self, slot: BarSlot, rect: Option<&GeRectangle>, colors: Option<&[EeGfxColor; 4]>) {
        self.push(DrawItem::BarSet { slot, rect: rect.copied(), colors: colors.copied() });
    }
    /// The bar rhombus drawn; the draw's result (the recorders' 0).
    pub fn bar_draw(&mut self, slot: BarSlot) -> i32 {
        self.push(DrawItem::BarDraw(slot));
        0
    }
    /// Screen lines as one batch; the draw's result (the recorders' 0).
    pub fn screen_lines(&mut self, lines: &[EeGfxScreenLine], start_u: f32, end_u: f32) -> i32 {
        self.push(DrawItem::ScreenLines { lines: lines.to_vec(), start_u, end_u });
        0
    }
    #[allow(clippy::too_many_arguments)]
    pub fn label(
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
        self.push(DrawItem::Label { text: text.to_vec(), x, y, color, font, view: *view, strip: *strip, bottom });
    }

    // ---- the screen

    /// The world point's place on the screen (`GetScreenPoint`: the camera, then the main viewport).
    pub fn screen_point(&mut self, point: &Ge3DPoint) -> (f32, f32) {
        self.push(DrawItem::ScreenPoint(*point));
        match &self.reads().screen {
            ScreenAnswer::Viewport { viewport, orthographic } => {
                let p = crate::gfx::units::screen_point(viewport, *orthographic, *point);
                (p.x, p.y)
            }
            #[cfg(test)]
            ScreenAnswer::Scaled(scale) => (point.x * scale, point.y * scale),
        }
    }
    /// A line between two screen points, its opacity per end; the draw's result (the recorders' 0).
    pub fn screen_line(&mut self, from: (f32, f32), to: (f32, f32), opacity0: f32, opacity1: f32) -> i32 {
        self.push(DrawItem::ScreenLine { from, to, opacity: (opacity0, opacity1) });
        0
    }
    /// A centred transparent text in Tahoma 10 at a screen point, clipped to the view.
    pub fn draw_text(&mut self, x: f32, y: f32, text: &str, color: EeGfxColor) {
        self.push(DrawItem::Text { x, y, text: text.to_owned(), color });
    }

    // ---- the camera

    pub fn camera(&mut self) -> GeTransformation {
        self.reads().camera
    }
    pub fn camera_inverse(&mut self) -> GeTransformation {
        self.reads().camera_inverse
    }
    pub fn camera_yaw(&mut self) -> f32 {
        self.reads().camera_yaw
    }
    pub fn camera_pitch(&mut self) -> f32 {
        self.reads().camera_pitch
    }
    pub fn standing_plane(&mut self) -> EeGfxModel {
        self.reads().standing_plane
    }
    pub fn depth_range(&mut self, near: f32, far: f32) {
        self.push(DrawItem::DepthRange { near, far });
    }

    // ---- the models

    fn model(&mut self, model: EeGfxModel, op: ModelOp) {
        self.push(DrawItem::Model(model, op));
    }
    pub fn model_opacity(&mut self, model: EeGfxModel, opacity: f32) {
        self.model(model, ModelOp::Opacity(opacity));
    }
    pub fn model_transform(&mut self, model: EeGfxModel, transformation: &GeTransformation) {
        self.model(model, ModelOp::Transform(*transformation));
    }
    pub fn model_transform_scaled(
        &mut self,
        model: EeGfxModel,
        transformation: &GeTransformation,
        x: f32,
        y: f32,
        z: f32,
    ) {
        self.model(model, ModelOp::TransformScaled(*transformation, [x, y, z]));
    }
    pub fn model_pre_transform(&mut self, model: EeGfxModel, transformation: &GeTransformation) {
        self.model(model, ModelOp::PreTransform(*transformation));
    }
    pub fn model_scale(&mut self, model: EeGfxModel, scale: f32) {
        self.model(model, ModelOp::Scale(scale));
    }
    pub fn model_texture(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        self.model(model, ModelOp::Texture(texture));
    }
    pub fn model_own_texture(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        self.model(model, ModelOp::OwnTexture(texture));
    }
    pub fn model_color(&mut self, model: EeGfxModel, color: EeGfxColor) {
        self.model(model, ModelOp::Color(color));
    }
    pub fn model_material_opacity(&mut self, model: EeGfxModel, opacity: f32) {
        self.model(model, ModelOp::MaterialOpacity(opacity));
    }
    pub fn model_frame(&mut self, model: EeGfxModel, frame: u32) {
        self.model(model, ModelOp::Frame(frame));
    }
    pub fn model_tween(&mut self, model: EeGfxModel, next: u32, fraction: f32) {
        self.model(model, ModelOp::Tween { next, fraction });
    }
    pub fn model_scroll_u(&mut self, model: EeGfxModel, delta: f32) {
        self.model(model, ModelOp::ScrollU(delta));
    }
    pub fn model_restore_u(&mut self, model: EeGfxModel) {
        self.model(model, ModelOp::RestoreU);
    }
    pub fn model_scroll_v(&mut self, model: EeGfxModel, delta: f32) {
        self.model(model, ModelOp::ScrollV(delta));
    }
    pub fn model_restore_v(&mut self, model: EeGfxModel) {
        self.model(model, ModelOp::RestoreV);
    }
    pub fn model_shift_v(&mut self, model: EeGfxModel, delta: f32) {
        self.model(model, ModelOp::ShiftV(delta));
    }
    pub fn model_stretch(&mut self, model: EeGfxModel, length: f32, width: f32, scroll: f32) {
        self.model(model, ModelOp::Stretch { length, width, scroll });
    }
    pub fn frame_textures(&mut self, model: EeGfxModel, texture: EeGfxTexture) {
        self.model(model, ModelOp::FrameTextures(texture));
    }
    /// A built model's mesh stored, in the list's order (a draw after it shows it).
    pub fn store_mesh(&mut self, model: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
        self.push(DrawItem::StoreMesh { model, vertices: vertices.to_vec(), triangles: triangles.to_vec() });
    }
    pub fn model_unstretch(&mut self, model: EeGfxModel) {
        self.model(model, ModelOp::Unstretch);
    }
    /// The model drawn; the draw's result (the recorders' 0).
    pub fn model_draw(&mut self, model: EeGfxModel, opacity: f32) -> i32 {
        self.model(model, ModelOp::Draw { opacity });
        0
    }

    // ---- the textures

    pub fn texture_frame(&mut self, texture: EeGfxTexture, frame: u32) {
        self.push(DrawItem::TextureFrame(texture, frame));
    }
    pub fn texture_wrap(&mut self, texture: EeGfxTexture) {
        self.push(DrawItem::TextureWrap(texture));
    }

    // ---- the effect batches

    #[allow(clippy::too_many_arguments)]
    pub fn sprite(
        &mut self,
        kind: SpriteKind,
        position: &Ge3DPoint,
        color: EeGfxColor,
        rotation: f32,
        size: f32,
        alpha: f32,
        brightness: f32,
        alpha_ref: f32,
    ) {
        self.push(DrawItem::Sprite(Sprite {
            kind,
            position: *position,
            color,
            rotation,
            size,
            alpha,
            brightness,
            alpha_ref,
        }));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ground_quad(
        &mut self,
        center: &Ge3DPoint,
        color: EeGfxColor,
        yaw: f32,
        size: f32,
        heights: &[f32; 4],
        brightness: f32,
        alpha_ref: f32,
    ) {
        self.push(DrawItem::GroundQuad(GroundQuad {
            center: *center,
            color,
            yaw,
            size,
            heights: *heights,
            brightness,
            alpha_ref,
        }));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ground_strip(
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
        self.push(DrawItem::GroundStrip(GroundStrip {
            from: *from,
            to: *to,
            width,
            color,
            offset,
            size,
            alpha,
            brightness,
            alpha_ref,
        }));
    }
}

/// The fog's linear fade at `location` (`GetFogFactor` with the fog on): 1 before its start, 0 past its end.
fn fog_fade(fog: &FogAttributes, camera_inverse: &GeTransformation, location: &Ge3DPoint) -> f32 {
    let ci = camera_inverse;
    let distance = location.y * ci.m[1][1] + location.z * ci.m[1][2] + location.x * ci.m[1][0] + ci.m[1][3];
    if distance <= fog.start {
        1.0
    } else if distance <= fog.end {
        1.0 - (distance - fog.start) * fog.scale
    } else {
        0.0
    }
}

/// One item handed to the rasterizer.
fn replay_item<R: Raster + ?Sized>(x: &mut R, item: DrawItem) {
    match item {
        DrawItem::AlphaRef(v) => x.set_alpha_ref(v),
        DrawItem::Fog(v) => x.set_fog(v),
        DrawItem::Ambient(c) => x.set_ambient(c),
        DrawItem::ZBuffer(v) => x.set_zbuffer(v),
        DrawItem::ZCompare(v) => x.set_zcompare(v),
        DrawItem::Blending(s, d) => x.set_blending(s, d),
        DrawItem::ShadingSource(v) => x.set_shading_source(v),
        DrawItem::AlphaTesting(v) => x.set_alpha_testing(v),
        DrawItem::Culling(v) => x.set_culling(v),
        DrawItem::Lighting(kind) => x.lighting(kind),
        DrawItem::FogFactor { at, fog } => {
            // the answer was the list's; the rasterizer's fog turned off as the call does
            x.fog_factor(&at, fog);
        }
        DrawItem::DepthRange { near, far } => x.depth_range(near, far),
        DrawItem::Model(m, op) => match op {
            ModelOp::Opacity(v) => x.model_opacity(m, v),
            ModelOp::Transform(t) => x.model_transform(m, &t),
            ModelOp::TransformScaled(t, [sx, sy, sz]) => x.model_transform_scaled(m, &t, sx, sy, sz),
            ModelOp::PreTransform(t) => x.model_pre_transform(m, &t),
            ModelOp::Scale(v) => x.model_scale(m, v),
            ModelOp::Texture(t) => x.model_texture(m, t),
            ModelOp::OwnTexture(t) => x.model_own_texture(m, t),
            ModelOp::Color(c) => x.model_color(m, c),
            ModelOp::MaterialOpacity(v) => x.model_material_opacity(m, v),
            ModelOp::Frame(f) => x.model_frame(m, f),
            ModelOp::Tween { next, fraction } => x.model_tween(m, next, fraction),
            ModelOp::ScrollU(d) => x.model_scroll_u(m, d),
            ModelOp::RestoreU => x.model_restore_u(m),
            ModelOp::ScrollV(d) => x.model_scroll_v(m, d),
            ModelOp::RestoreV => x.model_restore_v(m),
            ModelOp::ShiftV(d) => x.model_shift_v(m, d),
            ModelOp::Stretch { length, width, scroll } => x.model_stretch(m, length, width, scroll),
            ModelOp::Unstretch => x.model_unstretch(m),
            ModelOp::FrameTextures(t) => x.frame_textures(m, t),
            ModelOp::Draw { opacity } => {
                x.model_draw(m, opacity);
            }
        },
        DrawItem::TextureFrame(t, f) => x.texture_frame(t, f),
        DrawItem::TextureWrap(t) => x.texture_wrap(t),
        DrawItem::ScreenPoint(at) => {
            // the answer was the list's: the call only reads
            x.screen_point(&at);
        }
        DrawItem::ScreenLine { from, to, opacity } => {
            x.screen_line(from, to, opacity.0, opacity.1);
        }
        DrawItem::Text { x: tx, y: ty, text, color } => x.draw_text(tx, ty, &text, color),
        DrawItem::StoreMesh { model, vertices, triangles } => x.store_mesh(model, &vertices, &triangles),
        DrawItem::FogType(v) => x.set_fog_type(v),
        DrawItem::FogColor(c) => x.set_fog_color(c),
        DrawItem::FogRange(start, end) => x.set_fog_range(start, end),
        DrawItem::AmbientIntensity(v) => x.set_ambient_intensity(v),
        DrawItem::GroupColor { object, color, part } => x.group_color(object, color, part),
        DrawItem::SubModelOffset { model, scale } => {
            // the answer was the list's: the call only reads
            x.sub_model_offset(model, scale);
        }
        DrawItem::BarSet { slot, rect, colors } => x.bar_set(slot.index() as u32, rect.as_ref(), colors.as_ref()),
        DrawItem::BarDraw(slot) => {
            x.bar_draw(slot.index() as u32);
        }
        DrawItem::ScreenLines { lines, start_u, end_u } => {
            x.screen_lines(&lines, start_u, end_u);
        }
        DrawItem::Label { text, x: lx, y: ly, color, font, view, strip, bottom } => {
            x.label(&text, lx, ly, color, font, &view, &strip, bottom)
        }
        DrawItem::Sprite(s) => {
            x.sprite(s.kind.raster_kind(), &s.position, s.color, s.rotation, s.size, s.alpha, s.brightness, s.alpha_ref)
        }
        DrawItem::GroundQuad(q) => {
            x.ground_quad(&q.center, q.color, q.yaw, q.size, &q.heights, q.brightness, q.alpha_ref)
        }
        DrawItem::GroundStrip(s) => {
            x.ground_strip(&s.from, &s.to, s.width, s.color, s.offset, s.size, s.alpha, s.brightness, s.alpha_ref)
        }
    }
}

/// `f`'s draw list made on `x`'s reads (none for an operation that does not draw: `draws` false), then replayed into
/// `x`; `f`'s result. The bridge while the kinds move to draw lists: their dispatchers still hold a rasterizer.
pub fn drawn_into<R: Raster + ?Sized>(x: &mut R, draws: bool, f: impl FnOnce(&mut DrawList) -> i32) -> i32 {
    let mut list = if draws { DrawList::new(x.scene_reads()) } else { DrawList::unread() };
    let result = f(&mut list);
    list.replay(x);
    result
}

#[cfg(test)]
impl DrawList {
    /// The list's lines as the tests' rasterizer logs them (`LogRaster`'s), replayed into `x` (its fixed answers kept).
    pub fn log_lines(self, x: &mut crate::gfx::raster::LogRaster) -> Vec<String> {
        let start = x.calls.len();
        self.replay(x);
        x.calls[start..].to_vec()
    }
}

#[cfg(test)]
#[path = "draw_list_tests.rs"]
mod tests;
