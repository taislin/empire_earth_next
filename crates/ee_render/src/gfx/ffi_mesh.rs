//! The C ABI of the effects' mesh builders (`farm.rs`, `volcano.rs`) and the tracer beam (`beam.rs`), called by
//! `EEE3DFarm.cpp`, `EEE3DVolcano.cpp` and `EEE3DTracerBeam.cpp`, and of the effect manager's containers
//! (`effect_store.rs`, `EEEffectManager.cpp`). The terrain callbacks run while Rust holds no
//! reference to a C++ object: the outputs are the C++'s own arrays, which the callbacks do not touch.

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeVector};

use crate::gfx::effect_store::EffectStore;
use crate::gfx::effects::EeGfxColor;
use crate::gfx::farm::FarmTerrain;
use crate::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex, Mesh};
use crate::gfx::volcano::{self, EeGfxVolcanoArea, EeGfxVolcanoBuilt, VolcanoTerrain};

/// The terrain under a farm field, as callbacks over `context` (the `GETerrainMesh`).
#[derive(Clone, Copy)]
pub struct EeGfxFarmTerrain {
    pub context: *mut c_void,
    /// `GetZ(x, y)`
    pub z: fn(context: *mut c_void, x: u32, y: u32) -> f32,
    /// `*GetVertexNormal(x, y)`
    pub normal: fn(context: *mut c_void, x: u32, y: u32) -> GeVector,
    /// `GetMeshZ(x, y)`
    pub mesh_z: fn(context: *mut c_void, x: f32, y: f32) -> f32,
}

pub(crate) struct CppFarmTerrain(pub(crate) EeGfxFarmTerrain);

impl FarmTerrain for CppFarmTerrain {
    fn z(&mut self, x: u32, y: u32) -> f32 {
        (self.0.z)(self.0.context, x, y)
    }
    fn normal(&mut self, x: u32, y: u32) -> GeVector {
        (self.0.normal)(self.0.context, x, y)
    }
    fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
        (self.0.mesh_z)(self.0.context, x, y)
    }
}

/// The terrain under a volcano, as callbacks over `context` (the `EEMap`).
#[derive(Clone, Copy)]
pub struct EeGfxVolcanoTerrain {
    pub context: *mut c_void,
    /// `mTerrainMesh.GetZ(x, y)`
    pub z: fn(context: *mut c_void, x: u32, y: u32) -> f32,
    /// `EETerrainTable::Get(mTerrainMesh.GetTextureSetID(x, y))->mColor`
    pub color: fn(context: *mut c_void, x: u32, y: u32) -> EeGfxColor,
    /// `mTerrainMesh.GetIsValidTile(x, y)`
    pub valid_tile: fn(context: *mut c_void, x: u32, y: u32) -> bool,
    /// `GetVertexColor(x, y, corner)`
    pub light: fn(context: *mut c_void, x: i32, y: i32, corner: i32) -> EeGfxColor,
}

struct CppVolcanoTerrain(EeGfxVolcanoTerrain);

impl VolcanoTerrain for CppVolcanoTerrain {
    fn z(&mut self, x: u32, y: u32) -> f32 {
        (self.0.z)(self.0.context, x, y)
    }
    fn color(&mut self, x: u32, y: u32) -> EeGfxColor {
        (self.0.color)(self.0.context, x, y)
    }
    fn valid_tile(&mut self, x: u32, y: u32) -> bool {
        (self.0.valid_tile)(self.0.context, x, y)
    }
    fn light(&mut self, x: i32, y: i32, corner: i32) -> EeGfxColor {
        (self.0.light)(self.0.context, x, y, corner)
    }
}

/// `EEE3DVolcano::BuildModel`'s image: `pixels` is the locked image, `row` pixels a row (19 rows of at least 19),
/// into `colors` and `heights` (`mHeights`) of a mesh `side` vertices a side; returns the writes dropped.
pub fn ee_gfx_volcano_image(
    height_scale: f32,
    side: i32,
    image: &[u32],
    row: usize,
    colors: &mut [EeGfxColor],
    heights: &mut [f32],
) -> u32 {
    volcano::image(height_scale, side, image, row, colors, heights)
}

/// `EEE3DVolcano::BuildModel`'s mesh over the image's `colors` and `heights`; `points` and `heights` are `mPoints`
/// and `mHeights`.
pub fn ee_gfx_volcano_build(
    area: &EeGfxVolcanoArea,
    colors: &[EeGfxColor],
    terrain: EeGfxVolcanoTerrain,
    points: &mut [Ge3DPoint],
    heights: &mut [f32],
    vertices: &mut [EeGfxMeshVertex],
    triangles: &mut [EeGfxMeshTriangle],
) -> EeGfxVolcanoBuilt {
    let mut mesh = Mesh::new(vertices, triangles);
    volcano::build(area, colors, &mut CppVolcanoTerrain(terrain), points, heights, &mut mesh)
}

// ---- the effect manager's capture (effect_store.rs, ffi_manager.rs)

/// TEST ONLY (tools/sim_capture.py EFMU): the manager's state folded into six words: the last handle, the index's,
/// the list's and the destruction queue's sizes, and an FNV-1a 64 (low, high) of the index (handle, the effect's
/// kind and own handle, in handle order), the list (own handle and kind from the head) and the queue.
pub fn capture_words(s: &EffectStore, record: &dyn Fn(usize) -> (u32, u32)) -> [u32; 6] {
    fn word(hash: &mut u64, value: u32) {
        for i in 0..4 {
            *hash ^= u64::from((value >> (i * 8)) & 0xff);
            *hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    let mut hash = 0xcbf29ce484222325u64;
    let mut cursor = 0u64;
    while let Some((handle, effect)) = s.at_or_after(cursor) {
        let (kind, own) = record(effect);
        word(&mut hash, handle);
        word(&mut hash, kind);
        word(&mut hash, own);
        cursor = u64::from(handle) + 1;
    }
    let mut listed = 0u32;
    let mut effect = s.head();
    while effect != 0 {
        let (kind, own) = record(effect);
        word(&mut hash, own);
        word(&mut hash, kind);
        listed += 1;
        effect = s.next(effect);
    }
    for i in 0..s.destroyed_len() {
        word(&mut hash, s.destroyed_at(i));
    }
    [s.last_handle(), s.count() as u32, listed, s.destroyed_len() as u32, hash as u32, (hash >> 32) as u32]
}

#[cfg(test)]
mod capture_tests {
    use super::*;

    #[test]
    fn efmu_folds_the_index_the_list_and_the_queue() {
        let mut s = EffectStore::new();
        let a = s.add(0x100, true, 0);
        let b = s.add(0x200, true, 0);
        s.queue_destroy(a);
        let words = capture_words(&s, &|e| ((e / 0x100) as u32, if e == 0x100 { a } else { b }));
        assert_eq!(words[0], s.last_handle());
        assert_eq!(words[1..4], [2, 2, 1]);
        let empty = capture_words(&EffectStore::new(), &|_| (0, 0));
        assert_eq!(empty[4..], [0x84222325, 0xcbf29ce4]);
        assert_ne!(words[4..], empty[4..]);
    }
}
