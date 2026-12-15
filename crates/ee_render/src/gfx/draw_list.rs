//! The effects' draw list: what an effect's draw does, as values (renderer plan, R4 step 5 "typed draw lists").
//!
//! An effect kind no longer calls the rasterizer: it pushes its state changes, its model operations and draws, and its
//! sprites, ground quads and strips into a [`DrawList`], in the order it made them. What it reads while drawing (the
//! camera, the scene's states as its own changes left them, the fog factor at a point) the list answers from a
//! [`SceneReads`] taken before the draw, so recording touches nothing outside the list. The list is then consumed in
//! one go, in its order: [`DrawList::replay`] hands each item to the renderer's recorders (the scene's draw state, the
//! models', the effect batches' and the raster table's) or, in the tests, `DrawList::log_lines` prints each as the
//! kinds' pins read it.
//!
//! The scene's states the list answers are the renderer's `SceneState` as the draw found it, changed by every state
//! change the list holds (a lighting set-up's too: `lighting::lighting`'s ops), as the rasterizer's record was when the
//! effects called it directly.
//!
//! Drawn only (the renderer's thread).

use ee_base::math::types::{Ge3DPoint, GeRectangle, GeTransformation};

use crate::geval::viewport::GeViewport;
use crate::gfx::effect_batch::BatchRecorder;
use crate::gfx::effects::EeGfxColor;
use crate::gfx::lighting::{lighting, EeGfxLighting, EeGfxLightingInputs, EeGfxRasterOpKind};
use crate::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex};
use crate::gfx::raster::{
    EeGfxFogAttributes, EeGfxModel, EeGfxObject, EeGfxRaster, EeGfxScreenLine, EeGfxTexture, EeGfxTextureLoad,
    EE_GFX_SPRITE_BLENDED, EE_GFX_SPRITE_GLOW, EE_GFX_SPRITE_GROUND,
};
use crate::gfx::raster_direct;
use crate::gfx::raster_direct::scene;
use crate::renderer::built_models::ModelCounts;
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
}

/// How a list builds models and loads textures, and reads models' geometry.
#[derive(Clone, Debug)]
pub enum Resources {
    /// The renderer's: the built models in its table (`raster_direct`), textures loaded by `load_texture`, the
    /// screen's 32-bit texture support.
    Live { load_texture: fn(&str, &EeGfxTextureLoad) -> EeGfxTexture, texture_32bit: fn() -> bool },
    /// The tests' rasterizer's: models built in the test thread's table, but neither referenced nor bounded (only
    /// logged); a loaded texture is test texture 0x7700, a bounding radius 2, a sub-model offset the identity.
    /// A loaded model's vertices are the log's `vertices`.
    #[cfg(test)]
    Log { texture_32bit: bool, vertices: Vec<Ge3DPoint> },
}

/// A model-building or texture call the list made at once (its answer was needed), kept for the log.
#[derive(Clone, Debug, PartialEq)]
pub enum BuildOp {
    /// a model made (`model`, the made one)
    Create {
        model: EeGfxModel,
        name: String,
        polygons: u32,
        vertices: u32,
        sub_models: u32,
        flags: u32,
    },
    CreateSub {
        model: EeGfxModel,
        polygons: u32,
        vertices: u32,
        parent: EeGfxModel,
    },
    Reference(EeGfxModel),
    Dereference(EeGfxModel),
    Radius(EeGfxModel),
    Copy {
        from: EeGfxModel,
        to: EeGfxModel,
        normals: bool,
    },
    Point {
        model: EeGfxModel,
        index: u32,
        point: Ge3DPoint,
    },
    Store {
        model: EeGfxModel,
        vertices: usize,
        triangles: usize,
    },
    Ranges {
        model: EeGfxModel,
        polygons: u32,
        vertices: u32,
    },
    Bounds,
    Normals,
    LoadTexture {
        name: String,
        load: EeGfxTextureLoad,
    },
}

#[cfg(test)]
impl std::fmt::Display for BuildOp {
    /// The tests' log line (`LogRaster`'s).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::gfx::raster::log_id;
        match self {
            BuildOp::Create { name, polygons, vertices, sub_models, flags, .. } => {
                write!(f, "create {name} {polygons} {vertices} {sub_models} {flags}")
            }
            BuildOp::CreateSub { polygons, vertices, parent, .. } => {
                write!(f, "create sub {polygons} {vertices} of {}", log_id(*parent))
            }
            BuildOp::Reference(m) => write!(f, "reference {}", log_id(*m)),
            BuildOp::Dereference(m) => write!(f, "dereference {}", log_id(*m)),
            BuildOp::Store { model, vertices, triangles } => {
                write!(f, "store {} {vertices} {triangles}", log_id(*model))
            }
            BuildOp::Ranges { model, polygons, vertices } => {
                write!(f, "ranges {} {polygons} {vertices}", log_id(*model))
            }
            BuildOp::Bounds => write!(f, "bounds"),
            BuildOp::Normals => write!(f, "normals"),
            BuildOp::Radius(m) => write!(f, "radius {}", log_id(*m)),
            BuildOp::Copy { from, to, normals } => write!(f, "copy {} {} {normals}", log_id(*from), log_id(*to)),
            BuildOp::Point { index, point: p, .. } => write!(f, "point {index} {} {} {}", p.x, p.y, p.z),
            BuildOp::LoadTexture { name, load } => write!(
                f,
                "texture {name} {} {} {} {} {}",
                load.pixel_depth, load.has_alpha, load.min_filter, load.mip_filter, load.addressing
            ),
        }
    }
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
    /// a model built or a texture loaded at once (done when recorded; replayed to the log only)
    Built(BuildOp),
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
    resources: Resources,
    reads: Option<SceneReads>,
    items: Vec<DrawItem>,
}

impl DrawList {
    /// A list answering from `reads`.
    pub fn new(resources: Resources, reads: SceneReads) -> DrawList {
        DrawList { resources, reads: Some(reads), items: Vec::new() }
    }

    /// A list for an operation that draws nothing (a step, a load) or that only changes states: it answers no read.
    pub fn unread(resources: Resources) -> DrawList {
        DrawList { resources, reads: None, items: Vec::new() }
    }

    /// Whether the list's models are the renderer's (not the tests' log).
    fn live(&self) -> bool {
        matches!(self.resources, Resources::Live { .. })
    }

    fn build(&mut self, op: BuildOp) {
        self.push(DrawItem::Built(op));
    }

    // ---- model building and texture loads (done at once: their answers are read)

    /// `CreateModel(polygons, vertices, 1, 0, 1, sub_models, name, flags)` as a model built in Rust.
    pub fn create_model(&mut self, counts: ModelCounts, name: &str, flags: u32) -> EeGfxModel {
        let ModelCounts { polygons, vertices, sub_models } = counts;
        let model = raster_direct::create_model(counts, name, flags);
        self.build(BuildOp::Create { model, name: name.to_owned(), polygons, vertices, sub_models, flags });
        model
    }
    pub fn create_sub_model(&mut self, polygons: u32, vertices: u32, parent: EeGfxModel) -> EeGfxModel {
        let model = raster_direct::create_sub_model(polygons, vertices, parent);
        self.build(BuildOp::CreateSub { model, polygons, vertices, parent });
        model
    }
    pub fn sub_model(&mut self, model: EeGfxModel, index: u32) -> EeGfxModel {
        raster_direct::sub_model(model, index)
    }
    pub fn model_reference(&mut self, model: EeGfxModel) {
        if self.live() {
            raster_direct::reference(model);
        }
        self.build(BuildOp::Reference(model));
    }
    pub fn model_dereference(&mut self, model: EeGfxModel) {
        if self.live() {
            raster_direct::dereference(model);
        }
        self.build(BuildOp::Dereference(model));
    }
    /// A built model's mesh stored (`EEEffectMesh::Store`), at once: its bounds and readers follow.
    pub fn store_mesh(&mut self, model: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
        raster_direct::store_mesh(model, vertices, triangles);
        self.build(BuildOp::Store { model, vertices: vertices.len(), triangles: triangles.len() });
    }
    /// Material 0 over `polygons` and `vertices`.
    pub fn material_ranges(&mut self, model: EeGfxModel, polygons: u32, vertices: u32) {
        if self.live() {
            raster_direct::material_ranges(model, polygons, vertices);
        }
        self.build(BuildOp::Ranges { model, polygons, vertices });
    }
    /// The bounding volumes computed over the mesh as stored and moved.
    pub fn model_bounds(&mut self, model: EeGfxModel) {
        if self.live() {
            raster_direct::bounds(model);
        }
        self.build(BuildOp::Bounds);
    }
    /// The normals computed.
    pub fn model_normals(&mut self, model: EeGfxModel) {
        if self.live() {
            raster_direct::normals(model);
        }
        self.build(BuildOp::Normals);
    }
    pub fn bounding_radius(&mut self, model: EeGfxModel) -> f32 {
        self.build(BuildOp::Radius(model));
        match self.resources {
            Resources::Live { .. } => raster_direct::bounding_radius(model),
            #[cfg(test)]
            Resources::Log { .. } => 2.0,
        }
    }
    pub fn bounding_volumes(&mut self, model: EeGfxModel) -> Option<crate::gfx::raster::ModelVolumes> {
        raster_direct::bounding_volumes(model)
    }
    pub fn copy_vertices(&mut self, from: EeGfxModel, to: EeGfxModel, normals: bool) {
        raster_direct::copy_vertices(from, to, normals);
        self.build(BuildOp::Copy { from, to, normals });
    }
    /// A built model's vertex count (0 for any other).
    pub fn vertex_count(&mut self, model: EeGfxModel) -> u32 {
        match (&self.resources, model) {
            #[cfg(test)]
            (Resources::Log { vertices, .. }, EeGfxModel::None | EeGfxModel::Loaded(_)) => vertices.len() as u32,
            _ => raster_direct::vertex_count(model),
        }
    }
    pub fn vertex_point(&mut self, model: EeGfxModel, index: u32) -> Ge3DPoint {
        match (&self.resources, model) {
            #[cfg(test)]
            (Resources::Log { vertices, .. }, EeGfxModel::None | EeGfxModel::Loaded(_)) => vertices[index as usize],
            _ => raster_direct::vertex_point(model, index),
        }
    }
    pub fn set_vertex_point(&mut self, model: EeGfxModel, index: u32, point: &Ge3DPoint) {
        match (&mut self.resources, model) {
            #[cfg(test)]
            (Resources::Log { vertices, .. }, EeGfxModel::None | EeGfxModel::Loaded(_)) => {
                vertices[index as usize] = *point
            }
            _ => raster_direct::set_vertex_point(model, index, point),
        }
        self.build(BuildOp::Point { model, index, point: *point });
    }
    /// The screen's 32-bit texture support.
    pub fn texture_32bit(&mut self) -> bool {
        match self.resources {
            Resources::Live { texture_32bit, .. } => texture_32bit(),
            #[cfg(test)]
            Resources::Log { texture_32bit, .. } => texture_32bit,
        }
    }
    /// The renderer's texture `name` loaded as `load` asks (none when its file is not found).
    pub fn load_texture(&mut self, name: &str, load: &EeGfxTextureLoad) -> EeGfxTexture {
        self.build(BuildOp::LoadTexture { name: name.to_owned(), load: *load });
        match self.resources {
            Resources::Live { load_texture, .. } => load_texture(name, load),
            #[cfg(test)]
            Resources::Log { .. } => EeGfxTexture::for_test(0x7700),
        }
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

    /// The list's items handed in order to the renderer's recorders: the 3D scene's draw state, the models' and
    /// textures' (`raster_direct`), the effect batches' ([`BatchRecorder`]) and the raster table's.
    pub fn replay(self, table: &EeGfxRaster) {
        for item in self.items {
            replay_item(table, item);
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
        match self.resources {
            Resources::Live { .. } => raster_direct::sub_model_offset(model, scale),
            #[cfg(test)]
            Resources::Log { .. } => GeTransformation::IDENTITY,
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
    /// A built mesh refilled between its draws (the units' area rings): stored when replayed, in order with the
    /// draws, so each draw shows the mesh stored before it.
    pub fn refill_mesh(&mut self, model: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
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

/// Preserve the old C string boundary for embedded NULs without allocating a terminated copy.
fn visible_text(text: &[u8]) -> &[u8] {
    text.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// One item handed to the renderer's recorders.
fn replay_item(table: &EeGfxRaster, item: DrawItem) {
    match item {
        DrawItem::AlphaRef(v) => scene(|s| s.alpha_ref = v),
        DrawItem::Fog(v) => scene(|s| s.fog_state = v),
        DrawItem::Ambient(c) => scene(|s| s.set_ambient_color([c.red, c.green, c.blue])),
        DrawItem::ZBuffer(v) => scene(|s| s.z_buffer = v),
        DrawItem::ZCompare(v) => scene(|s| s.z_compare = v),
        DrawItem::Blending(source, destination) => scene(|s| s.blending = (source, destination)),
        DrawItem::ShadingSource(v) => scene(|s| s.shading_color_source = v),
        DrawItem::AlphaTesting(v) => scene(|s| s.alpha_testing = v),
        DrawItem::Culling(v) => scene(|s| s.culling = v),
        DrawItem::Lighting(kind) => (table.lighting)(kind),
        DrawItem::FogFactor { fog, .. } => {
            // the answer was the list's; the scene's fog turned off as the call does (linear fog only)
            if fog == 1 {
                scene(|s| s.fog_state = 0);
            }
        }
        DrawItem::DepthRange { near, far } => (table.depth_range)(near, far),
        DrawItem::Model(m, op) => match op {
            ModelOp::Opacity(v) => raster_direct::opacity(m, v),
            ModelOp::Transform(t) => raster_direct::transform(m, &t),
            ModelOp::TransformScaled(t, [sx, sy, sz]) => raster_direct::transform_scaled(m, &t, sx, sy, sz),
            ModelOp::PreTransform(t) => raster_direct::pre_transform(m, &t),
            ModelOp::Scale(v) => raster_direct::scale(m, v),
            ModelOp::Texture(t) => raster_direct::material_texture(m, t),
            ModelOp::OwnTexture(t) => raster_direct::own_texture(m, t),
            ModelOp::Color(c) => raster_direct::color(m, c),
            ModelOp::MaterialOpacity(v) => raster_direct::material_opacity(m, v),
            ModelOp::Frame(f) => raster_direct::frame(m, f),
            ModelOp::Tween { next, fraction } => raster_direct::tween(m, next, fraction),
            ModelOp::ScrollU(d) => raster_direct::scroll_u(m, d),
            ModelOp::RestoreU => raster_direct::restore_u(m),
            ModelOp::ScrollV(d) => raster_direct::scroll_v(m, d),
            ModelOp::RestoreV => raster_direct::restore_v(m),
            ModelOp::ShiftV(d) => raster_direct::shift_v(m, d),
            ModelOp::Stretch { length, width, scroll } => raster_direct::stretch(m, length, width, scroll),
            ModelOp::Unstretch => raster_direct::unstretch(m),
            ModelOp::FrameTextures(t) => raster_direct::frame_textures(m, t),
            ModelOp::Draw { opacity } => {
                (table.model_draw)(m, opacity);
            }
        },
        DrawItem::TextureFrame(t, f) => raster_direct::texture_frame(t, f),
        DrawItem::TextureWrap(t) => raster_direct::texture_wrap(t),
        // answered by the list, done when recorded: nothing left to hand on
        DrawItem::ScreenPoint(_) | DrawItem::SubModelOffset { .. } | DrawItem::Built(_) => {}
        DrawItem::ScreenLine { from, to, opacity } => {
            (table.screen_line)(from.0, from.1, to.0, to.1, opacity.0, opacity.1);
        }
        DrawItem::Text { x, y, text, color } => (table.draw_text)(x, y, visible_text(text.as_bytes()), color),
        DrawItem::StoreMesh { model, vertices, triangles } => raster_direct::store_mesh(model, &vertices, &triangles),
        DrawItem::FogType(v) => scene(|s| s.fog.kind = v),
        DrawItem::FogColor(c) => scene(|s| s.set_fog_color([c.red, c.green, c.blue])),
        DrawItem::FogRange(start, end) => scene(|s| s.set_fog_range(start, end)),
        DrawItem::AmbientIntensity(v) => scene(|s| s.set_ambient_intensity(v)),
        DrawItem::GroupColor { object, color, part } => raster_direct::group_color(object, color, part),
        DrawItem::BarSet { slot, rect, colors } => (table.bar_set)(slot, rect, colors),
        DrawItem::BarDraw(slot) => (table.bar_draw)(slot),
        DrawItem::ScreenLines { lines, start_u, end_u } => (table.screen_lines)(&lines, start_u, end_u),
        DrawItem::Label { text, x, y, color, font, view, strip, bottom } => {
            (table.label)(visible_text(&text), x, y, color, font, &view, &strip, bottom)
        }
        DrawItem::Sprite(s) => BatchRecorder::new(table).sprite(&s),
        DrawItem::GroundQuad(q) => BatchRecorder::new(table).ground_quad(&q),
        DrawItem::GroundStrip(s) => BatchRecorder::new(table).ground_strip(&s),
    }
}

#[cfg(test)]
impl DrawList {
    /// The list's lines as the tests' log prints them, appended to `x.calls` too; what the log keeps of the list's
    /// builds (the models made, a loaded model's vertices) and a refilled mesh (stored in the shared table) kept.
    pub fn log_lines(self, x: &mut crate::gfx::raster::LogRaster) -> Vec<String> {
        let mut lines = Vec::new();
        for item in self.items {
            match &item {
                DrawItem::Built(op) => {
                    // a loaded model's vertex is the log's own (a built one's is in the shared table already)
                    if let BuildOp::Point { model: EeGfxModel::None | EeGfxModel::Loaded(_), index, point } = op {
                        x.vertices[*index as usize] = *point;
                    }
                    // the models made (only the ones made, as a sub-model of a built one)
                    match op {
                        BuildOp::Create { model, .. } => x.made.push(*model),
                        BuildOp::CreateSub { model, parent: EeGfxModel::Built(_), .. } => x.made.push(*model),
                        _ => {}
                    }
                }
                DrawItem::StoreMesh { model, vertices, triangles } => {
                    raster_direct::store_mesh(*model, vertices, triangles)
                }
                _ => {}
            }
            item.log(&mut lines);
        }
        x.calls.extend(lines.iter().cloned());
        lines
    }
}

#[cfg(test)]
impl DrawItem {
    /// The item's log lines (a bar's set: one for its rectangle, one for its colours, each when given).
    fn log(&self, out: &mut Vec<String>) {
        use crate::gfx::raster::log_id;
        let line = match self {
            DrawItem::AlphaRef(v) => format!("alpharef {v}"),
            DrawItem::Fog(v) => format!("fog {v}"),
            DrawItem::Ambient(c) => format!("ambient {} {} {}", c.red, c.green, c.blue),
            DrawItem::ZBuffer(v) => format!("zbuffer {v}"),
            DrawItem::ZCompare(v) => format!("zcompare {v}"),
            DrawItem::Blending(source, destination) => format!("blend {source} {destination}"),
            DrawItem::ShadingSource(v) => format!("shading {v}"),
            DrawItem::AlphaTesting(v) => format!("alphatest {v}"),
            DrawItem::Culling(v) => format!("culling {v}"),
            DrawItem::Lighting(kind) => format!("lighting {kind:?}"),
            DrawItem::FogFactor { at: l, fog } => format!("fogfactor {} {} {} {fog}", l.x, l.y, l.z),
            DrawItem::DepthRange { near, far } => format!("depth {near} {far}"),
            DrawItem::Model(m, op) => match op {
                ModelOp::Opacity(v) => format!("opacity {v}"),
                ModelOp::Transform(t) => format!("transform {} {} {}", t.m[0][3], t.m[1][3], t.m[2][3]),
                ModelOp::TransformScaled(t, [x, y, z]) => {
                    format!("transform {} {} {} scaled {x} {y} {z}", t.m[0][3], t.m[1][3], t.m[2][3])
                }
                ModelOp::PreTransform(t) => format!("pre {}", t.m[0][0]),
                ModelOp::Scale(v) => format!("scale {v}"),
                ModelOp::Texture(_) => "texture".into(),
                ModelOp::OwnTexture(_) => "own texture".into(),
                ModelOp::Color(c) => format!("color {} {} {}", c.red, c.green, c.blue),
                ModelOp::MaterialOpacity(v) => format!("material opacity {v}"),
                ModelOp::Frame(f) => format!("frame {f}"),
                ModelOp::Tween { next, fraction } => format!("tween {next} {fraction}"),
                ModelOp::ScrollU(d) => format!("scroll u {d}"),
                ModelOp::RestoreU => "restore u".into(),
                ModelOp::ScrollV(d) => format!("scroll {d}"),
                ModelOp::RestoreV => "restore".into(),
                ModelOp::ShiftV(d) => format!("shift v {d}"),
                ModelOp::Stretch { length, width, scroll } => format!("stretch {length} {width} {scroll}"),
                ModelOp::Unstretch => "unstretch".into(),
                ModelOp::FrameTextures(t) => format!("frame textures {} {}", log_id(*m), t.log_value()),
                ModelOp::Draw { opacity } => format!("draw {opacity}"),
            },
            DrawItem::TextureFrame(_, f) => format!("frame {f}"),
            DrawItem::TextureWrap(_) => "wrap".into(),
            DrawItem::ScreenPoint(p) => format!("screen {} {} {}", p.x, p.y, p.z),
            DrawItem::ScreenLine { from, to, opacity } => {
                format!("line {} {} {} {} {} {}", from.0, from.1, to.0, to.1, opacity.0, opacity.1)
            }
            DrawItem::Text { x, y, text, color: k } => {
                format!("text {x} {y} {text} color {} {} {}", k.red, k.green, k.blue)
            }
            DrawItem::StoreMesh { model, vertices, triangles } => {
                format!("store {} {} {}", log_id(*model), vertices.len(), triangles.len())
            }
            DrawItem::Built(op) => op.to_string(),
            DrawItem::FogType(v) => format!("fog type {v}"),
            DrawItem::FogColor(c) => format!("fog color {} {} {}", c.red, c.green, c.blue),
            DrawItem::FogRange(start, end) => format!("fog range {start} {end}"),
            DrawItem::AmbientIntensity(v) => format!("ambient intensity {v}"),
            DrawItem::GroupColor { object, color: c, part } => {
                format!("group {} {} {} {} {part}", *object as usize, c.red, c.green, c.blue)
            }
            DrawItem::SubModelOffset { model, scale } => format!("offset {} {scale}", log_id(*model)),
            DrawItem::BarSet { slot, rect, colors } => {
                let which = slot.index();
                if let Some(r) = rect {
                    out.push(format!("bar {which} rect {} {} {} {}", r.left, r.top, r.right, r.bottom));
                }
                if let Some(c) = colors {
                    out.push(format!("bar {which} colors {} {} {}", c[0].green, c[1].green, c[2].green));
                }
                return;
            }
            DrawItem::BarDraw(slot) => format!("bar {} draw", slot.index()),
            DrawItem::ScreenLines { lines, start_u, end_u } => format!("lines {} {start_u} {end_u}", lines.len()),
            DrawItem::Label { text, x, y, color, font, bottom, .. } => {
                format!("label {} {x} {y} {} {font} {bottom}", String::from_utf8_lossy(text), color.red)
            }
            DrawItem::Sprite(s) => {
                let (p, k) = (s.position, s.color);
                format!(
                    "sprite {} {} {} {} color {} {} {} rotation {} size {} {} {} {}",
                    s.kind.raster_kind(),
                    p.x,
                    p.y,
                    p.z,
                    k.red,
                    k.green,
                    k.blue,
                    s.rotation,
                    s.size,
                    s.alpha,
                    s.brightness,
                    s.alpha_ref
                )
            }
            DrawItem::GroundQuad(q) => {
                let (c, k) = (q.center, q.color);
                format!(
                    "quad {} {} {} color {} {} {} yaw {} size {} heights {:?} {} {}",
                    c.x, c.y, c.z, k.red, k.green, k.blue, q.yaw, q.size, q.heights, q.brightness, q.alpha_ref
                )
            }
            DrawItem::GroundStrip(s) => {
                let (a, b, k) = (s.from, s.to, s.color);
                format!(
                    "strip {} {} {} to {} {} {} width {} color {} {} {} offset {:?} size {:?} {} {} {}",
                    a.x,
                    a.y,
                    a.z,
                    b.x,
                    b.y,
                    b.z,
                    s.width,
                    k.red,
                    k.green,
                    k.blue,
                    s.offset,
                    s.size,
                    s.alpha,
                    s.brightness,
                    s.alpha_ref
                )
            }
        };
        out.push(line);
    }
}

#[cfg(test)]
#[path = "draw_list_tests.rs"]
mod tests;
