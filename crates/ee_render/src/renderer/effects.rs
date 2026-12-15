//! The effects pass's description (R3.6): what the ~40 effect kinds in `gfx/effect_*.rs` draw, organized by **draw
//! primitive** rather than by effect kind.
//!
//! Across all effect queues (`DrawPass2`, `DrawPass4`, `DrawPass5`, `DrawPass6`), every 3D effect emits one of two
//! primitive types:
//! - **Batched quads** ([`EffectQuadBatch`]): camera-facing additive glow sprites (`EE_GFX_BATCH_CAMERA`) and
//!   alpha-blended ground sprites, ground quads, blended sprites, and upright strips/ribbons (`EE_GFX_BATCH_GROUND`),
//!   with per-vertex position, D3D `ARGB` colour, and texture coordinates.
//! - **3D effect models** ([`ModelDraws`]): projectiles, calamities (volcano cone, tornadoes, shockwaves, beams),
//!   plane sprites, smoke/fire meshes, and walls.
//!
//! [`EffectDraws::ops`] records primitives in their exact submission order so interleaving between effect models and
//! quad batches matches the classic path; [`EffectDraws::draw_order`] draws the additive glows last.

use std::ops::Range;

use super::models::{AddressMode, Blend, ModelDraws, ModelState, StageOp};
use super::terrain::TerrainSampler;
use super::textures::TextureId;

/// Which classic effect batch produced a [`EffectQuadBatch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectBatchKind {
    /// `EE_GFX_BATCH_CAMERA` (0): camera-facing additive glow sprites (`Blend::Add`, no fog, white ambient).
    CameraAdditive,
    /// `EE_GFX_BATCH_GROUND` (1): alpha-blended ground sprites, quads, blended sprites, and strips/ribbons
    /// (`Blend::Alpha`, scene fog, prelit ambient).
    GroundBlended,
}

impl EffectBatchKind {
    pub fn from_batch(is_camera: bool) -> EffectBatchKind {
        if is_camera {
            EffectBatchKind::CameraAdditive
        } else {
            EffectBatchKind::GroundBlended
        }
    }
}

/// One vertex of an effect quad batch: world position, D3D `ARGB` colour dword, and texture coordinate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EffectVertex {
    pub position: [f32; 3],
    pub color: u32,
    pub uv: [f32; 2],
}

/// A vertex's bytes on the GPU (24: position, colour, texture coordinate).
pub const EFFECT_VERTEX_BYTES: u64 = 24;

impl EffectVertex {
    pub fn gpu(&self) -> [u32; 6] {
        let f = f32::to_bits;
        [f(self.position[0]), f(self.position[1]), f(self.position[2]), self.color, f(self.uv[0]), f(self.uv[1])]
    }
}

/// One flushed batch of effect quads (billboards, ground quads, or strips/ribbons) sharing one texture and state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectQuadBatch {
    pub kind: EffectBatchKind,
    /// first vertex in [`EffectDraws::quad_vertices`] (`quad_count * 4` vertices follow)
    pub vertex_start: u32,
    pub quad_count: u32,
    pub texture: Option<TextureId>,
    /// index into [`EffectDraws::models`]'s `states`
    pub state: u32,
    pub lod_bias: f32,
    pub address_mode: AddressMode,
    pub color_mode: StageOp,
    pub alpha_mode: StageOp,
}

/// One ordered draw operation inside an effect queue flush.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectOp {
    /// A quad batch at `EffectDraws::batches[index]`.
    Quads(usize),
    /// A contiguous slice of 3D effect model pieces in `EffectDraws::models.pieces`.
    Models(Range<usize>),
}

/// One flush's recorded effect primitives, in submission order.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectDraws {
    /// shared camera/viewport, state table, and 3D effect model pieces
    pub models: ModelDraws,
    pub sampler: TerrainSampler,
    /// vertex pool for all [`Self::batches`]
    pub quad_vertices: Vec<EffectVertex>,
    /// quad batches (sprites, ground quads, ground strips/ribbons)
    pub batches: Vec<EffectQuadBatch>,
    /// ordered draw list preserving interleaving between quad batches and 3D effect models
    pub ops: Vec<EffectOp>,
}

impl Default for EffectDraws {
    fn default() -> EffectDraws {
        EffectDraws {
            models: ModelDraws::default(),
            sampler: TerrainSampler { lod_bias: 0.0, ..Default::default() },
            quad_vertices: Vec::new(),
            batches: Vec::new(),
            ops: Vec::new(),
        }
    }
}

impl EffectDraws {
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Records a newly appended range `start..end` of pieces in `self.models.pieces`, merging with the previous
    /// [`EffectOp::Models`] when contiguous.
    pub fn record_models(&mut self, start: usize, end: usize) {
        if start >= end {
            return;
        }
        if let Some(EffectOp::Models(prev)) = self.ops.last_mut() {
            if prev.end == start {
                prev.end = end;
                return;
            }
        }
        self.ops.push(EffectOp::Models(start..end));
    }

    /// The order the flush draws [`Self::ops`] in: submission order, but the additive quad batches (`Blend::Add`, no
    /// depth write: camera glows, fire trails) after everything else, still in their own submission order.
    ///
    /// The classic drew a pass's effects grouped by texture in texture *address* order (`gEffectQueues`), so whether
    /// a glow went over or under the alpha-blended smoke beside it followed where the heap put their textures. The
    /// reference look (the `stone-volcano-later` crater: `sfx_lavaglow` over `sfx_smokepuff`) has the glows last;
    /// drawn first, the smoke covered the crater's red (on Windows from 36b992b3f, a change of nothing but
    /// allocations). Additive draws without depth writes commute with each other, so drawing them last gives that look
    /// whatever the queue order.
    pub fn draw_order(&self) -> Vec<EffectOp> {
        let additive = |op: &EffectOp| match op {
            EffectOp::Quads(i) => {
                let s = &self.models.states[self.batches[*i].state as usize];
                s.blend == Blend::Add && !s.depth.write
            }
            EffectOp::Models(_) => false,
        };
        let (glows, rest): (Vec<EffectOp>, Vec<EffectOp>) = self.ops.iter().cloned().partition(additive);
        rest.into_iter().chain(glows).collect()
    }

    /// Appends a quad batch (`vertices.len()` must be a multiple of 4; trailing vertices are ignored).
    #[allow(clippy::too_many_arguments)]
    pub fn push_quad_batch(
        &mut self,
        kind: EffectBatchKind,
        vertices: &[EffectVertex],
        texture: Option<TextureId>,
        state: ModelState,
        lod_bias: f32,
        address_mode: AddressMode,
        color_mode: StageOp,
        alpha_mode: StageOp,
    ) {
        let quad_count = (vertices.len() / 4) as u32;
        if quad_count == 0 {
            return;
        }
        let vertex_start = self.quad_vertices.len() as u32;
        self.quad_vertices.extend_from_slice(&vertices[..(quad_count as usize * 4)]);
        let state = self.models.state(state);
        let batch_index = self.batches.len();
        self.batches.push(EffectQuadBatch {
            kind,
            vertex_start,
            quad_count,
            texture,
            state,
            lod_bias,
            address_mode,
            color_mode,
            alpha_mode,
        });
        self.ops.push(EffectOp::Quads(batch_index));
    }

    /// Takes the recorded primitives for drawing, keeping the camera, viewport and sampler for the next flush.
    pub fn take_draws(&mut self) -> EffectDraws {
        let draws = std::mem::take(self);
        self.models = ModelDraws {
            camera_inverse: draws.models.camera_inverse,
            camera_to_clip: draws.models.camera_to_clip,
            viewport: draws.models.viewport,
            pieces: Vec::new(),
            states: Vec::new(),
        };
        self.sampler = draws.sampler;
        draws
    }
}

/// Triangle indices for `quad_count` quads in the classic `effect_host.rs` winding: `[0, 1, 2, 0, 2, 3]` per quad.
pub fn quad_indices(quad_count: u32) -> Vec<u16> {
    let mut out = Vec::with_capacity(quad_count as usize * 6);
    for i in 0..quad_count {
        let base = (i * 4) as u16;
        out.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    out
}

/// A column-major matrix packed into 16 `u32` bit words for the GPU uniform buffer.
fn matrix_words(m: &[[f32; 4]; 4]) -> [u32; 16] {
    let mut out = [0u32; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = m[row][col].to_bits();
        }
    }
    out
}

/// Packed uniform buffer words (52 `u32`s = 208 bytes) for one [`EffectQuadBatch`] in [`super::effect_pass::EffectPass`].
pub fn batch_uniform_words(
    camera_inverse: &[[f32; 4]; 4],
    camera_to_clip: &[[f32; 4]; 4],
    viewport: [u32; 4],
    state: &ModelState,
    batch: &EffectQuadBatch,
) -> [u32; 52] {
    let f = f32::to_bits;
    let [_, _, w, h] = viewport;
    let dx = if w != 0 { 1.0 / w as f32 } else { 0.0 };
    let dy = if h != 0 { 1.0 / h as f32 } else { 0.0 };
    let (ambient, lit) = match &state.lighting {
        Some(l) => (l.ambient, 1.0f32),
        None => ([1.0; 3], 0.0f32),
    };
    let (fog_start, fog_end, fog_on, fog_color) = match state.fog {
        Some(fg) => (fg.start, fg.end, 1.0f32, fg.color.map(|c| f32::from(c) / 255.0)),
        None => (0.0, 1.0, 0.0, [0.0; 3]),
    };
    let (alpha_func, alpha_ref) = match state.alpha_test {
        Some((cmp, r)) => (cmp.code(), r),
        None => (0, 0.0),
    };
    let stage_flags =
        batch.color_mode.bits() | (batch.alpha_mode.bits() << 2) | (u32::from(batch.texture.is_some()) << 4);
    let mut out = [0u32; 52];
    out[0..16].copy_from_slice(&matrix_words(camera_inverse));
    out[16..32].copy_from_slice(&matrix_words(camera_to_clip));
    out[32..36].copy_from_slice(&[f(dx), f(dy), f(batch.lod_bias), 0]);
    out[36..40].copy_from_slice(&[f(ambient[0]), f(ambient[1]), f(ambient[2]), f(lit)]);
    out[40..44].copy_from_slice(&[f(fog_start), f(fog_end), f(fog_on), 0]);
    out[44..48].copy_from_slice(&[f(fog_color[0]), f(fog_color[1]), f(fog_color[2]), 0]);
    out[48..52].copy_from_slice(&[u32::from(state.color_key), alpha_func, f(alpha_ref), stage_flags]);
    out
}
