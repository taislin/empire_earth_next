//! The ground shadows pass's description (R3.5): what the classic `EEROGroundShadows::RenderScene` drew for static
//! map-object shadows and unit shadows (the shared `StaticShadow` quad or a unit's custom shadow model, placed just
//! above the ground, scaled by height fade, alpha-blended with depth test only and no culling).
//!
//! Pieces are recorded during `EEROGroundShadows::RenderScene` (before the effects' ground queue) and drawn by the
//! model pass into the frame's colour and depth targets (`Pass::Shadows`), preserving exact depth-test, blend, fog,
//! lighting, and instancing behaviour.

use super::models::{Blend, Compare, Depth, Lighting, MeshData, ModelDraws, ModelState, ModelVertex};
use super::terrain::{Fog, TerrainSampler};

/// `kShadowHeight`: the shadows' lift above the ground plane (`gfx/shadows.rs`).
pub const SHADOW_HEIGHT: f32 = 0.01;
/// `kShadowFade`: a unit's shadow shrinks by this per unit of height above the ground (`gfx/shadows.rs`).
pub const SHADOW_FADE: f32 = 0.1;

/// One frame's recorded ground shadows and their sampler settings.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowDraws {
    pub draws: ModelDraws,
    pub sampler: TerrainSampler,
}

impl Default for ShadowDraws {
    fn default() -> ShadowDraws {
        ShadowDraws { draws: ModelDraws::default(), sampler: TerrainSampler { lod_bias: 0.0, ..Default::default() } }
    }
}

impl ShadowDraws {
    pub fn is_empty(&self) -> bool {
        self.draws.pieces.is_empty()
    }

    pub fn len(&self) -> usize {
        self.draws.pieces.len()
    }

    /// Takes the recorded shadow pieces and states for drawing, keeping the camera, viewport and sampler.
    pub fn take_draws(&mut self) -> ModelDraws {
        let draws = std::mem::take(&mut self.draws);
        self.draws = ModelDraws { pieces: Vec::new(), states: Vec::new(), ..draws };
        draws
    }
}

/// The shared `StaticShadow` unit square in the ground plane (`z = 0`), white, two triangles (`[0, 3, 1], [0, 2, 3]`),
/// matching `gfx/shadows.rs::create_shadow_model`.
pub fn static_shadow_mesh() -> MeshData {
    let corners = [(-0.5, 0.5, 0.0, 0.0), (0.5, 0.5, 1.0, 0.0), (-0.5, -0.5, 0.0, 1.0), (0.5, -0.5, 1.0, 1.0)];
    let vertices = corners
        .iter()
        .map(|&(x, y, u, v)| ModelVertex {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            color: 0xffff_ffff,
            uv: [u, v],
        })
        .collect();
    MeshData {
        vertex_count: 4,
        frame_count: 1,
        vertices,
        indices: vec![0, 3, 1, 0, 2, 3],
        lods: std::iter::once(0..6).collect(),
    }
}

/// The classic ground-shadow render state: white ambient scaled by `light_fade`, no directional lights, material
/// colour source, optional scene fog, alpha blending (`SrcAlpha` / `InvSrcAlpha`), depth test `LessEqual` without
/// depth writes, alpha test `> 0`, and no culling.
pub fn shadow_state(fog: Option<Fog>, light_fade: f32) -> ModelState {
    let a = (light_fade.clamp(0.0, 1.0) * 255.0).round() / 255.0;
    ModelState {
        lighting: Some(Lighting { ambient: [a, a, a], lights: Vec::new() }),
        vertex_color: false,
        fog,
        blend: Blend::Alpha,
        depth: Depth { test: Some(Compare::LessEqual), write: false, range: (0.0, 1.0) },
        alpha_test: Some((Compare::Greater, 0.0)),
        culling: 0,
        color_key: false,
        specular: false,
    }
}

/// A unit's ground-shadow scale after height fade (`gfx/shadows.rs::draw_unit_shadows`), or `None` when the unit casts
/// no shadow (`shadow_scale <= 0` or `height >= 10`).
pub fn unit_shadow_scale(scale: f32, class_scale: f32, shadow_scale: f32, z: f32, ground_z: f32) -> Option<f32> {
    if shadow_scale <= 0.0 || shadow_scale.is_nan() {
        return None;
    }
    let fade = (1.0 - (z - ground_z) * SHADOW_FADE).min(1.0);
    (fade > 0.0).then(|| (scale / class_scale * shadow_scale) * fade)
}
