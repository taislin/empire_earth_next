//! Sim-owned collision geometry store (`CollisionStore` / `CollisionModel`) implementing [`Models`].
//!
//! Plain, safe simulation data owned by [`crate::World`] and populated once at model load from the
//! decoded glTF/`CemModel` hierarchy so `ee_sim` hit-tests (`line_walk`, `scaled_walk`, `model_walk`)
//! and UI picking never read `ee_render`'s live `GEModel` objects at runtime.
//!
//! # Coverage & Mutation Invariants
//!
//! - **Decoded models only:** `CollisionStore` is populated exclusively from decoded `.cem`/glTF
//!   models in the model cache's store (ee_render `model_cache.rs`) and freed individually when its node goes. Persistent
//!   models outlive a single game, so `World::clear` does not clear `CollisionStore`.
//! - **Procedural models:** The farm attaches its ground with a crop sub-model for shot
//!   intersections. The renderer refreshes these entries when the geometry changes and
//!   removes them when it releases the generated models. Other generated meshes are visual only.
//! - **No runtime mutation propagation:** Runtime mutations to a renderer `GEModel` (such as
//!   `set_transform(Internal)` or direct vertex writes) do **not** propagate to `CollisionStore`.

use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};

use crate::geom::physical_walk::{line_walk, scaled_walk, GePhysicalMaterial, Models, Placed, TriangleKey};
use crate::world::unit::Unit;

/// Typed generational handle identifying a [`CollisionModel`] inside [`CollisionStore`].
///
/// Generation `0` is reserved for [`CollisionModelId::NULL`] and is never allocated by
/// [`CollisionStore::insert`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CollisionModelId {
    pub index: u32,
    pub generation: u32,
}

impl CollisionModelId {
    /// Sentinel null handle (no collision model).
    pub const NULL: Self = Self { index: 0, generation: 0 };

    /// Returns `true` when this handle is [`Self::NULL`].
    #[inline]
    pub const fn is_null(self) -> bool {
        self.generation == 0
    }
}

/// One material's collision ranges: vertex offset and per-LOD `(polygon_start, polygon_length)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollisionMaterial {
    pub vertex_start: u32,
    pub lod_ranges: Vec<(u32, u32)>,
}

/// One animation frame's collision metadata and vertex-array slot.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionFrame {
    pub internal_transform: GeTransformation,
    pub radius: f32,
    pub bbox: GeBoundingBox,
    /// Index into [`CollisionModel::vertex_arrays`]; shared frames alias their source frame's slot.
    pub vertex_slot: Option<usize>,
}

/// Plain, sim-owned collision geometry for one model node (root or sub-model).
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionModel {
    pub has_parent: bool,
    pub center: Ge3DPoint,
    pub lod_count: u32,
    pub materials: Vec<CollisionMaterial>,
    /// Per-LOD triangle vertex indices (3 `u16` indices per polygon, matching `GEPolygonArray`).
    pub lod_indices: Vec<Vec<u16>>,
    /// Unique vertex-position arrays (one per non-shared frame).
    pub vertex_arrays: Vec<Vec<Ge3DPoint>>,
    pub frames: Vec<CollisionFrame>,
    pub sub_models: Vec<CollisionModelId>,
}

#[derive(Clone, Debug)]
struct Slot {
    generation: u32,
    model: Option<CollisionModel>,
}

#[derive(Clone, Debug, Default)]
struct CollisionInner {
    slots: Vec<Slot>,
    free: Vec<u32>,
    len: usize,
}

/// Sim-owned generational registry of loaded [`CollisionModel`]s indexed by [`CollisionModelId`].
///
/// Entries live for the lifetime of their owning model cache node (`insert_or_replace` at its store, `remove` when
/// it goes) and are retained across `World::clear`
/// because persistent unit/building models outlive a single game. Stale handles from removed models
/// fail generation checks and behave as null. [`Self::clear`] is reserved for explicit test resets.
///
/// Synchronized internally so on-demand model loads during Graphics Pass 0 (under a shared `&World`
/// read guard) can register decoded glTF collision geometry without racing concurrent UI picking reads.
#[derive(Debug, Default)]
pub struct CollisionStore {
    inner: std::sync::Arc<std::sync::RwLock<CollisionInner>>,
}

/// A frame can refer to the registry that issued its model IDs without keeping
/// the geometry alive after the world and model cache have released it.
#[derive(Default)]
pub struct WeakCollisionStore {
    inner: std::sync::Weak<std::sync::RwLock<CollisionInner>>,
}

impl WeakCollisionStore {
    pub fn upgrade(&self) -> Option<CollisionStore> {
        self.inner.upgrade().map(|inner| CollisionStore { inner })
    }
}

impl Clone for CollisionStore {
    fn clone(&self) -> Self {
        let g = self.inner.read().unwrap_or_else(|e| e.into_inner());
        Self { inner: std::sync::Arc::new(std::sync::RwLock::new(g.clone())) }
    }
}

impl CollisionStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn downgrade(&self) -> WeakCollisionStore {
        WeakCollisionStore { inner: std::sync::Arc::downgrade(&self.inner) }
    }

    /// Collision IDs are local to a registry, even when their index and generation match.
    pub fn shares_storage(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// Returns an `O(1)` shared handle to this store so callers (such as unit picking) can release
    /// their `&World` borrow before invoking host callbacks while still observing live model loads.
    pub fn shared(&self) -> Self {
        Self { inner: std::sync::Arc::clone(&self.inner) }
    }

    /// Inserts `model` and returns its newly allocated generational [`CollisionModelId`].
    pub fn insert(&self, model: CollisionModel) -> CollisionModelId {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        Self::insert_inner(&mut inner, model)
    }

    fn insert_inner(inner: &mut CollisionInner, model: CollisionModel) -> CollisionModelId {
        if let Some(index) = inner.free.pop() {
            let slot = &mut inner.slots[index as usize];
            debug_assert!(slot.model.is_none(), "free CollisionStore slot {index} still occupied");
            slot.model = Some(model);
            inner.len += 1;
            CollisionModelId { index, generation: slot.generation }
        } else {
            let index = u32::try_from(inner.slots.len()).expect("CollisionStore slot count exceeds u32::MAX");
            inner.slots.push(Slot { generation: 1, model: Some(model) });
            inner.len += 1;
            CollisionModelId { index, generation: 1 }
        }
    }

    /// Updates `existing` in place if it is still live and its generation matches (keeping the same
    /// [`CollisionModelId`] so existing unit references never go stale); otherwise inserts `model` as
    /// a new entry.
    pub fn insert_or_replace(&self, existing: CollisionModelId, model: CollisionModel) -> CollisionModelId {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if !existing.is_null() {
            if let Some(slot) = inner.slots.get_mut(existing.index as usize) {
                if slot.generation == existing.generation && slot.model.is_some() {
                    slot.model = Some(model);
                    return existing;
                }
            }
        }
        Self::insert_inner(&mut inner, model)
    }

    /// Removes `id` if it is live and its generation matches, invalidating `id` for all future lookups.
    pub fn remove(&self, id: CollisionModelId) -> Option<CollisionModel> {
        if id.is_null() {
            return None;
        }
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let slot = inner.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation || slot.model.is_none() {
            return None;
        }
        let removed = slot.model.take();
        slot.generation = next_generation(slot.generation);
        inner.free.push(id.index);
        inner.len -= 1;
        removed
    }

    /// Runs `f` with shared access to `id`'s model if it is live and its generation matches.
    pub fn with_model<R>(&self, id: CollisionModelId, f: impl FnOnce(&CollisionModel) -> R) -> Option<R> {
        if id.is_null() {
            return None;
        }
        let inner = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let slot = inner.slots.get(id.index as usize)?;
        if slot.generation == id.generation {
            slot.model.as_ref().map(f)
        } else {
            None
        }
    }

    /// Returns whether `id` currently refers to a live model in this store.
    pub fn contains(&self, id: CollisionModelId) -> bool {
        self.with_model(id, |_| ()).is_some()
    }

    /// Removes every live model and bumps every slot's generation so all previously issued
    /// [`CollisionModelId`]s become stale.
    pub fn clear(&self) {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        inner.free.clear();
        let n = inner.slots.len();
        for i in 0..n {
            if inner.slots[i].model.take().is_some() {
                inner.slots[i].generation = next_generation(inner.slots[i].generation);
            }
        }
        inner.free.extend(0..n as u32);
        inner.len = 0;
    }

    pub fn len(&self) -> usize {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[inline]
fn next_generation(gen: u32) -> u32 {
    let next = gen.wrapping_add(1);
    if next == 0 {
        1
    } else {
        next
    }
}

impl Models for CollisionStore {
    type M = CollisionModelId;

    fn is_null(&self, m: Self::M) -> bool {
        !self.contains(m)
    }

    fn has_parent(&self, m: Self::M) -> bool {
        self.with_model(m, |cm| cm.has_parent).unwrap_or(false)
    }

    fn internal_transform(&self, m: Self::M, frame: u32) -> GeTransformation {
        self.with_model(m, |cm| cm.frames.get(frame as usize).map(|f| f.internal_transform))
            .flatten()
            .unwrap_or(GeTransformation::IDENTITY)
    }

    fn center(&self, m: Self::M) -> Ge3DPoint {
        self.with_model(m, |cm| cm.center).unwrap_or_default()
    }

    fn radius(&self, m: Self::M, frame: u32) -> f32 {
        self.with_model(m, |cm| cm.frames.get(frame as usize).map(|f| f.radius)).flatten().unwrap_or(0.0)
    }

    fn bbox(&self, m: Self::M, frame: u32) -> GeBoundingBox {
        self.with_model(m, |cm| cm.frames.get(frame as usize).map(|f| f.bbox)).flatten().unwrap_or_default()
    }

    fn material_count(&self, m: Self::M) -> u32 {
        self.with_model(m, |cm| cm.materials.len() as u32).unwrap_or(0)
    }

    fn material(&self, m: Self::M, index: u32, lod: u32) -> GePhysicalMaterial {
        self.with_model(m, |cm| {
            let mat = cm.materials.get(index as usize)?;
            let (polygon_start, polygon_length) = mat.lod_ranges.get(lod as usize).copied().unwrap_or((0, 0));
            Some(GePhysicalMaterial { vertex_start: mat.vertex_start, polygon_start, polygon_length })
        })
        .flatten()
        .unwrap_or_default()
    }

    fn triangle(&self, m: Self::M, key: TriangleKey) -> [Ge3DPoint; 3] {
        self.with_model(m, |cm| {
            let slot = cm.frames.get(key.frame as usize)?.vertex_slot?;
            let verts = cm.vertex_arrays.get(slot)?;
            let indices = cm.lod_indices.get(key.lod as usize)?;
            let base = key.polygon as usize * 3;
            let corner = |c: usize| -> Ge3DPoint {
                let idx = u32::from(indices.get(base + c).copied().unwrap_or(0)).wrapping_add(key.vertex_start);
                verts.get(idx as usize).copied().unwrap_or_default()
            };
            Some([corner(0), corner(1), corner(2)])
        })
        .flatten()
        .unwrap_or_default()
    }

    fn sub_model_count(&self, m: Self::M) -> u32 {
        self.with_model(m, |cm| cm.sub_models.len() as u32).unwrap_or(0)
    }

    fn sub_model(&self, m: Self::M, index: u32) -> Self::M {
        self.with_model(m, |cm| cm.sub_models.get(index as usize).copied()).flatten().unwrap_or(CollisionModelId::NULL)
    }

    fn lod_count(&self, m: Self::M) -> u32 {
        self.with_model(m, |cm| cm.lod_count).unwrap_or(0)
    }

    fn polygon_count(&self, m: Self::M, lod: u32) -> u32 {
        self.with_model(m, |cm| {
            cm.materials
                .iter()
                .fold(0u32, |acc, mat| acc.wrapping_add(mat.lod_ranges.get(lod as usize).map_or(0, |r| r.1)))
        })
        .unwrap_or(0)
    }

    fn retry_line(
        &self,
        location: &GeTransformation,
        model: Self::M,
        frame: u32,
        scale: f32,
        line: &Ge3DLine,
        lod: u32,
    ) -> bool {
        let mut distance = 0.0f32;
        line_walk(self, scale, location, model, frame, line, lod, &mut distance, true)
    }
}

/// Combat unit-vs-unit physical intersection test (`EEComplexUnit::mPhysicalModel.Intersects(...)`)
/// backed directly by the [`crate::World`]-owned [`CollisionStore`].
pub fn units_scaled_walk(
    store: &CollisionStore,
    a_unit: &Unit,
    b_unit: &Unit,
    line: Option<&[f32; 6]>,
    lod: u32,
    scale: f32,
) -> bool {
    let a = &a_unit.physical_model;
    let b = &b_unit.physical_model;
    debug_assert!(
        a.model.is_none() || !a.collision_model.is_null(),
        "unit A has a loaded model ({:?}) without a registered CollisionModelId",
        a.model
    );
    debug_assert!(
        b.model.is_none() || !b.collision_model.is_null(),
        "unit B has a loaded model ({:?}) without a registered CollisionModelId",
        b.model
    );
    let l = line.map_or(
        Ge3DLine { start: Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 }, direction: GeVector { x: 0.0, y: 0.0, z: 0.0 } },
        |f| Ge3DLine {
            start: Ge3DPoint { x: f[0], y: f[1], z: f[2] },
            direction: GeVector { x: f[3], y: f[4], z: f[5] },
        },
    );
    let this = Placed { location: a.location, model: a.collision_model, scale: a.scale, frame: a.frame };
    scaled_walk(
        store,
        &this,
        &b.location,
        b.built_volumes.map_or(b.collision_model, |v| v.collision_model),
        if b.built_volumes.is_some() { 0 } else { b.frame },
        &l,
        line.is_some(),
        lod,
        b.scale,
        b.scale,
        b.scale * scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::physical_walk::model_walk;

    fn unit_cube_model(has_parent: bool, sub_models: Vec<CollisionModelId>) -> CollisionModel {
        // Two triangles forming the z = 0 face of a [-1, 1] x [-1, 1] x [-1, 1] box.
        let verts = vec![
            Ge3DPoint::new(-1.0, -1.0, 0.0),
            Ge3DPoint::new(1.0, -1.0, 0.0),
            Ge3DPoint::new(1.0, 1.0, 0.0),
            Ge3DPoint::new(-1.0, 1.0, 0.0),
        ];
        let bbox = GeBoundingBox::new(Ge3DPoint::new(-1.0, -1.0, -1.0), Ge3DPoint::new(1.0, 1.0, 1.0));
        CollisionModel {
            has_parent,
            center: Ge3DPoint::new(0.0, 0.0, 0.0),
            lod_count: 1,
            materials: vec![CollisionMaterial { vertex_start: 0, lod_ranges: vec![(0, 2)] }],
            lod_indices: vec![vec![0, 1, 2, 0, 2, 3]],
            vertex_arrays: vec![verts],
            frames: vec![
                CollisionFrame {
                    internal_transform: GeTransformation::IDENTITY,
                    radius: 1.75,
                    bbox,
                    vertex_slot: Some(0),
                },
                // Shared frame aliasing slot 0 with a shifted internal transform.
                CollisionFrame {
                    internal_transform: {
                        let mut t = GeTransformation::IDENTITY;
                        t.m[0][3] = 5.0;
                        t
                    },
                    radius: 1.75,
                    bbox,
                    vertex_slot: Some(0),
                },
            ],
            sub_models,
        }
    }

    #[test]
    fn projectile_tests_the_generated_farm_mesh_at_its_tile_scale() {
        let store = CollisionStore::new();
        let mut projectile = Unit::new(true);
        projectile.physical_model.collision_model = store.insert(unit_cube_model(false, vec![]));
        projectile.physical_model.location.m[2][3] = 4.0;
        let mut farm = Unit::new(true);
        farm.physical_model.scale = 2.0;
        // Start outside the scaled sphere and cross the triangle plane.
        let shot = [0.0, 0.0, 4.0, 0.0, 0.0, -8.0];
        assert!(!units_scaled_walk(&store, &projectile, &farm, Some(&shot), 2, 1.0));
        let mesh = unit_cube_model(false, vec![]);
        farm.physical_model.built_volumes = Some(crate::world::unit::ModelVolumes {
            center: mesh.center,
            radius: mesh.frames[0].radius,
            bbox: mesh.frames[0].bbox,
            collision_model: store.insert(mesh),
        });
        assert!(units_scaled_walk(&store, &projectile, &farm, Some(&shot), 2, 1.0));
        farm.physical_model.location.m[0][3] = 10.0;
        assert!(!units_scaled_walk(&store, &projectile, &farm, Some(&shot), 2, 1.0));
    }

    #[test]
    fn line_walk_hits_and_misses_triangles_and_shared_frames() {
        let store = CollisionStore::new();
        let id = store.insert(unit_cube_model(false, vec![]));

        // Ray straight through origin from z = 2 to z = -2 (length 4 -> hit at t = 0.5).
        let ray = Ge3DLine { start: Ge3DPoint::new(0.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
        let mut dist = 0.0f32;
        assert!(line_walk(&store, 1.0, &GeTransformation::IDENTITY, id, 0, &ray, 2, &mut dist, true));
        assert!((dist - 0.5).abs() < 1e-5, "expected t=0.5, got {dist}");

        // Ray outside the quad misses at LOD 2.
        let miss_ray = Ge3DLine { start: Ge3DPoint::new(3.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
        let mut miss_dist = 0.0f32;
        assert!(!line_walk(&store, 1.0, &GeTransformation::IDENTITY, id, 0, &miss_ray, 2, &mut miss_dist, true));

        // Frame 1 shares vertex slot 0 and shifts x by +5.0.
        let shifted_ray = Ge3DLine { start: Ge3DPoint::new(5.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
        let mut shifted_dist = 0.0f32;
        assert!(line_walk(&store, 1.0, &GeTransformation::IDENTITY, id, 1, &shifted_ray, 2, &mut shifted_dist, true));
        assert!((shifted_dist - 0.5).abs() < 1e-5, "expected t=0.5, got {shifted_dist}");
    }

    #[test]
    fn line_walk_traverses_sub_models() {
        let store = CollisionStore::new();
        let mut child = unit_cube_model(true, vec![]);
        child.frames[0].internal_transform.m[0][3] = 10.0;
        let child_id = store.insert(child);
        let parent_id = store.insert(unit_cube_model(false, vec![child_id]));

        // Ray misses parent at x=0, hits child at x=10.
        let ray = Ge3DLine { start: Ge3DPoint::new(10.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
        let mut dist = 0.0f32;
        assert!(line_walk(&store, 1.0, &GeTransformation::IDENTITY, parent_id, 0, &ray, 2, &mut dist, true));
        assert!((dist - 0.5).abs() < 1e-5);
    }

    #[test]
    fn scaled_walk_and_model_walk_match_overlap_and_retry_line() {
        let store = CollisionStore::new();
        let a_id = store.insert(unit_cube_model(false, vec![]));
        let b_id = store.insert(unit_cube_model(false, vec![]));

        let this = Placed { location: GeTransformation::IDENTITY, model: a_id, scale: 1.0, frame: 0 };
        let zero_line = Ge3DLine::default();

        // Overlapping at origin -> hit.
        assert!(scaled_walk(&store, &this, &GeTransformation::IDENTITY, b_id, 0, &zero_line, false, 2, 1.0, 1.0, 1.0));
        assert!(model_walk(
            &store,
            &this,
            &GeTransformation::IDENTITY,
            a_id,
            &GeTransformation::IDENTITY,
            &GeTransformation::IDENTITY,
            1.0,
            b_id,
            0,
            2,
        ));

        // Separated by x=20 -> miss without retry line.
        let mut far = GeTransformation::IDENTITY;
        far.m[0][3] = 20.0;
        assert!(!scaled_walk(&store, &this, &far, b_id, 0, &zero_line, false, 2, 1.0, 1.0, 1.0));

        // Separated by x=20, but exact=true with a line passing through b at x=20 -> retry_line hits!
        let hit_b_line = Ge3DLine { start: Ge3DPoint::new(20.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
        assert!(scaled_walk(&store, &this, &far, b_id, 0, &hit_b_line, true, 2, 1.0, 1.0, 1.0));
    }

    #[test]
    fn generational_ids_invalidate_on_remove_reuse_and_clear() {
        let store = CollisionStore::new();
        let id1 = store.insert(unit_cube_model(false, vec![]));
        assert_eq!(id1, CollisionModelId { index: 0, generation: 1 });
        assert!(store.contains(id1));
        assert!(!store.is_null(id1));
        assert_eq!(store.len(), 1);

        assert!(store.remove(id1).is_some());
        assert!(store.remove(id1).is_none());
        assert!(!store.contains(id1));
        assert!(store.is_null(id1));
        assert!(store.is_empty());

        // Reusing slot 0 allocates a bumped generation so stale id1 cannot alias or remove id2.
        let id2 = store.insert(unit_cube_model(false, vec![]));
        assert_eq!(id2, CollisionModelId { index: 0, generation: 2 });
        assert!(!store.contains(id1));
        assert!(store.contains(id2));
        assert!(store.remove(id1).is_none());
        assert!(store.contains(id2));

        // clear() invalidates id2 and bumps generation again for subsequent inserts.
        store.clear();
        assert!(store.is_empty());
        assert!(!store.contains(id2));
        let id3 = store.insert(unit_cube_model(false, vec![]));
        assert_eq!(id3, CollisionModelId { index: 0, generation: 3 });
        assert!(!store.contains(id2));
        assert!(store.contains(id3));

        // Stale and NULL handles are safe in walks.
        let ray = Ge3DLine { start: Ge3DPoint::new(0.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
        let mut dist = 0.0f32;
        assert!(!line_walk(&store, 1.0, &GeTransformation::IDENTITY, id1, 0, &ray, 2, &mut dist, true));
        assert!(!line_walk(&store, 1.0, &GeTransformation::IDENTITY, id2, 0, &ray, 2, &mut dist, true));
        assert!(!line_walk(
            &store,
            1.0,
            &GeTransformation::IDENTITY,
            CollisionModelId::NULL,
            0,
            &ray,
            2,
            &mut dist,
            true,
        ));
    }

    #[test]
    fn frame_observes_live_collision_updates_without_retaining_the_registry() {
        let store = CollisionStore::new();
        let frame = store.downgrade();
        let id = store.insert(unit_cube_model(false, vec![]));
        assert!(frame.upgrade().unwrap().contains(id));
        store.remove(id).unwrap();
        assert!(!frame.upgrade().unwrap().contains(id));
        let replacement = CollisionStore::new();
        assert_eq!(replacement.insert(unit_cube_model(false, vec![])), id);
        drop(store);
        assert!(frame.upgrade().is_none());
    }

    #[test]
    fn insert_or_replace_preserves_live_id_and_world_clear_retains_entries() {
        let mut world = crate::World::new();
        let m1 = unit_cube_model(false, vec![]);
        let id = world.collision().insert_or_replace(CollisionModelId::NULL, m1);
        assert!(world.collision().contains(id));

        // Re-running store_loaded updates the live slot in place so existing unit handles stay valid.
        let mut m2 = unit_cube_model(false, vec![]);
        m2.center = Ge3DPoint::new(1.0, 2.0, 3.0);
        let id_replaced = world.collision().insert_or_replace(id, m2);
        assert_eq!(id_replaced, id);
        assert_eq!(world.collision().with_model(id, |m| m.center), Some(Ge3DPoint::new(1.0, 2.0, 3.0)));
        assert_eq!(world.collision().len(), 1);

        // World::clear retains persistent CollisionStore entries (freed individually on EeGeModel::destroy).
        world.clear();
        assert!(world.collision().contains(id));
        assert_eq!(world.collision().len(), 1);

        // Removing frees the entry; a subsequent insert_or_replace with the stale id allocates a fresh generation.
        assert!(world.collision().remove(id).is_some());
        let id_fresh = world.collision().insert_or_replace(id, unit_cube_model(false, vec![]));
        assert_ne!(id_fresh, id);
        assert!(world.collision().contains(id_fresh));
    }
}
