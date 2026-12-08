//! The frame description: what the frame draws, built on the CPU each frame and tested without a device. Each pass
//! reads its own typed list; there are no render states here, only what to draw.

use super::effects::EffectDraws;
use super::minimap::MinimapDesc;
use super::models::ModelDraws;
use super::pointer::PointerDesc;
use super::shadows::ShadowDraws;
use super::sky::SkyDraw;
use super::terrain::TerrainDraw;
use super::world2d::World2dDraws;

/// An RGBA colour, straight (not premultiplied) alpha, 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Rgba {
        Rgba { r, g, b, a }
    }

    /// From a D3D `ARGB` dword (the classic path's vertex colours).
    pub fn from_argb(argb: u32) -> Rgba {
        let channel = |shift: u32| ((argb >> shift) & 0xff) as f32 / 255.0;
        Rgba { r: channel(16), g: channel(8), b: channel(0), a: channel(24) }
    }
}

/// A rectangle in the game's (logical) pixels: left, top, width, height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// The rectangle in clip space (-1..1, y up) of a target of `size` logical pixels: (x0, y0, x1, y1).
    pub fn to_clip(self, size: (u32, u32)) -> [f32; 4] {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        [
            self.x / w * 2.0 - 1.0,
            1.0 - self.y / h * 2.0,
            (self.x + self.w) / w * 2.0 - 1.0,
            1.0 - (self.y + self.h) / h * 2.0,
        ]
    }

    /// The part of the rectangle inside a target of `size` (None when nothing is).
    pub fn clipped(self, size: (u32, u32)) -> Option<Rect> {
        let x0 = self.x.max(0.0);
        let y0 = self.y.max(0.0);
        let x1 = (self.x + self.w).min(size.0 as f32);
        let y1 = (self.y + self.h).min(size.1 as f32);
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// A flat screen-space quad (the skeleton's own pass, the template of the 2D passes): a rectangle and its colour,
/// blended over the frame by its alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenQuad {
    pub rect: Rect,
    pub color: Rgba,
}

/// One frame's description.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameDesc {
    /// the frame's size in the game's pixels
    pub size: (u32, u32),
    /// flat quads over the frame (tests and diagnostics; drawn by [`super::quad::QuadPass`])
    pub quads: Vec<ScreenQuad>,
    /// the sky (its meshes from the terrain's frame start, its camera and lights from the scene's); None: no sky
    pub sky: Option<SkyDraw>,
    /// the terrain (its chunks, window, polygons from the terrain's frame start; its camera and fog from the
    /// scene's); None: no terrain
    pub terrain: Option<TerrainDraw>,
    /// the ground shadows recorded since the last shadows' flush (`EEROGroundShadows::RenderScene`)
    pub shadows: ShadowDraws,
    /// the models recorded since the last models' flush (the units' scene), and how their textures are sampled
    pub models: ModelDraws,
    pub model_sampler: super::terrain::TerrainSampler,
    /// the effects recorded since the last effects' flush (quad batches + 3D effect models, in order)
    pub effects: EffectDraws,
    /// the in-world 2D primitives recorded since the last `Pass::World2d` flush (bars, placement lines, selection
    /// box, floating labels)
    pub world2d: World2dDraws,
    /// the latest minimap pixels + camera trapezoid to upload to the GPU minimap texture (R3.8)
    pub minimap: Option<MinimapDesc>,
    /// the pointer sprite drawn last over the frame (after the iced overlay, R3.9)
    pub pointer: Option<PointerDesc>,
}

impl FrameDesc {
    pub fn new(size: (u32, u32)) -> FrameDesc {
        FrameDesc {
            size,
            quads: Vec::new(),
            sky: None,
            terrain: None,
            shadows: ShadowDraws::default(),
            models: ModelDraws::default(),
            model_sampler: super::terrain::TerrainSampler { lod_bias: 0.0, ..Default::default() },
            effects: EffectDraws::default(),
            world2d: World2dDraws::default(),
            minimap: None,
            pointer: None,
        }
    }

    /// A quad added when any of it is on the frame (cut to the frame).
    pub fn push_quad(&mut self, rect: Rect, color: Rgba) {
        if let Some(rect) = rect.clipped(self.size) {
            if color.a > 0.0 {
                self.quads.push(ScreenQuad { rect, color });
            }
        }
    }

    /// The quads' vertices for the GPU: two triangles each, `[x, y, r, g, b, a]` in clip space.
    pub fn quad_vertices(&self) -> Vec<[f32; 6]> {
        let mut out = Vec::with_capacity(self.quads.len() * 6);
        for q in &self.quads {
            let [x0, y0, x1, y1] = q.rect.to_clip(self.size);
            let Rgba { r, g, b, a } = q.color;
            for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y0), (x1, y1), (x0, y1)] {
                out.push([x, y, r, g, b, a]);
            }
        }
        out
    }
}
