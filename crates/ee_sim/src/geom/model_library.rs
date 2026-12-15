//! One generational table for a model's lifetime, immutable geometry, cache
//! membership and renderer resources. Eviction detaches whole nodes under
//! the table lock, then releases their collision geometry and draw entries
//! synchronously, in that order, on the releasing thread.
use super::collision::{CollisionModelId, CollisionStore};
use super::graphic::{ModelFrame, Tag};
use super::model_handle::ModelHandle;
use super::model_info::ModelInfo;
use crate::units::uc_create::TagChain;
use ee_base::math::types::GeTransformation;
use std::any::Any;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Geometry must be removed from the same registry that issued its ID.
pub struct ModelCollision {
    store: CollisionStore,
    id: CollisionModelId,
}

impl ModelCollision {
    pub fn insert(store: &CollisionStore, model: super::collision::CollisionModel) -> Self {
        Self { store: store.shared(), id: store.insert(model) }
    }
    pub fn id(&self) -> CollisionModelId {
        self.id
    }
}

impl Drop for ModelCollision {
    fn drop(&mut self) {
        self.store.remove(self.id);
    }
}

pub struct ModelNode {
    pub info: Arc<ModelInfo>,
    pub parent: Option<ModelHandle>,
    pub subs: Vec<Option<ModelHandle>>,
    pub references: u32,
    pub collision: Option<ModelCollision>,
    /// The simulation only owns the lifetime. The renderer knows the concrete
    /// mesh and draw state and releases device entries in its destructor.
    pub draw_data: Box<dyn Any + Send + Sync>,
}

impl ModelNode {
    pub fn collision_id(&self) -> CollisionModelId {
        self.collision.as_ref().map_or(CollisionModelId::NULL, ModelCollision::id)
    }
}

struct Slot {
    generation: NonZeroU32,
    node: Option<ModelNode>,
}

#[derive(Default)]
pub struct ModelTable {
    nodes: Vec<Slot>,
    free: Vec<u32>,
    pub by_name: BTreeMap<Vec<u8>, ModelHandle>,
}

impl ModelTable {
    pub fn insert(&mut self, node: ModelNode) -> ModelHandle {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.nodes[index as usize];
            slot.generation = slot.generation.checked_add(1).unwrap_or(NonZeroU32::MIN);
            slot.node = Some(node);
            ModelHandle::new(index, slot.generation)
        } else {
            let index = self.nodes.len() as u32;
            self.nodes.push(Slot { generation: NonZeroU32::MIN, node: Some(node) });
            ModelHandle::new(index, NonZeroU32::MIN)
        }
    }
    pub fn get(&self, h: ModelHandle) -> Option<&ModelNode> {
        self.nodes.get(h.index() as usize).filter(|s| s.generation == h.generation())?.node.as_ref()
    }
    pub fn get_mut(&mut self, h: ModelHandle) -> Option<&mut ModelNode> {
        self.nodes.get_mut(h.index() as usize).filter(|s| s.generation == h.generation())?.node.as_mut()
    }

    fn release(&mut self, h: ModelHandle, released: &mut Retired) {
        let Some(node) = self.get_mut(h) else { return };
        node.references = node.references.saturating_sub(1);
        if node.references > 0 {
            return;
        }
        let node = self.nodes[h.index() as usize].node.take().expect("a live node");
        self.free.push(h.index());
        released.collisions.extend(node.collision);
        released.payloads.push(node.draw_data);
        for sub in node.subs.into_iter().flatten() {
            if let Some(child) = self.get_mut(sub) {
                child.parent = None;
            }
            self.release(sub, released);
        }
    }

    fn remove_entry(&mut self, name: &[u8], h: ModelHandle, released: &mut Retired) -> bool {
        if self.get(h).is_none_or(|node| node.references != 1) {
            return false;
        }
        self.release(h, released);
        self.by_name.remove(name);
        true
    }

    fn remove_root(&mut self, h: ModelHandle, released: &mut Retired) -> Option<bool> {
        let name = self.by_name.iter().find(|&(_, &c)| c == h).map(|(name, _)| name.clone())?;
        Some(self.remove_entry(&name, h, released))
    }
}

// Field order matters. Destroy all collision IDs before unregistering any
// renderer entries, retaining the parent-first traversal order for both.
#[derive(Default)]
struct Retired {
    collisions: Vec<ModelCollision>,
    payloads: Vec<Box<dyn Any + Send + Sync>>,
}

#[derive(Default)]
pub struct ModelLibrary {
    table: OnceLock<ModelReader>,
}

#[derive(Clone, Default)]
pub struct ModelReader(Arc<RwLock<ModelTable>>);

impl ModelLibrary {
    pub const fn new() -> Self {
        Self { table: OnceLock::new() }
    }
    pub fn reader(&self) -> ModelReader {
        self.owner().clone()
    }
    pub fn owner(&self) -> &ModelReader {
        self.table.get_or_init(Default::default)
    }
    pub fn read(&self) -> RwLockReadGuard<'_, ModelTable> {
        self.owner().0.read().unwrap()
    }
    pub fn write(&self) -> RwLockWriteGuard<'_, ModelTable> {
        self.owner().0.write().unwrap()
    }

    pub fn remove(&self, h: ModelHandle) -> Option<bool> {
        let mut retired = Retired::default();
        let result = self.write().remove_root(h, &mut retired);
        drop(retired);
        result
    }
    pub fn remove_all(&self) -> bool {
        let mut retired = Retired::default();
        let mut removed = true;
        {
            let mut table = self.write();
            let entries: Vec<_> = table.by_name.iter().map(|(name, &h)| (name.clone(), h)).collect();
            for (name, h) in entries {
                removed &= table.remove_entry(&name, h, &mut retired);
            }
        }
        drop(retired);
        removed
    }
}

impl std::fmt::Debug for ModelReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelReader").finish_non_exhaustive()
    }
}

impl ModelReader {
    pub fn info(&self, handle: ModelHandle) -> Option<Arc<ModelInfo>> {
        self.0.read().unwrap().get(handle).map(|n| Arc::clone(&n.info))
    }

    pub fn reference(&self, h: ModelHandle) -> CollisionModelId {
        let mut table = self.0.write().unwrap();
        let Some(node) = table.get_mut(h) else { return CollisionModelId::NULL };
        node.references = node.references.wrapping_add(1);
        node.collision_id()
    }

    pub fn dereference(&self, h: ModelHandle) {
        let mut retired = Retired::default();
        {
            let mut table = self.0.write().unwrap();
            let Some(node) = table.get_mut(h) else { return };
            if node.references > 1 {
                node.references -= 1;
            }
            if node.references == 1 {
                let _ = table.remove_root(h, &mut retired);
            }
        }
        drop(retired);
    }

    /// The original releases first, even when both handles are equal.
    pub fn set_placed_model(&self, slot: &mut Option<ModelHandle>, model: Option<ModelHandle>) -> CollisionModelId {
        if let Some(old) = slot.take() {
            self.dereference(old);
        }
        *slot = model;
        model.map_or(CollisionModelId::NULL, |h| self.reference(h))
    }

    pub fn frame(&self, model: Option<ModelHandle>, frame: u32) -> ModelFrame {
        let info = model.and_then(|h| self.info(h));
        ModelFrame {
            bounds: info.as_ref().and_then(|i| i.bounding_box(frame as usize)).unwrap_or_default(),
            internal: info.as_ref().and_then(|i| i.internal(frame as usize)).unwrap_or(GeTransformation::IDENTITY),
            count: info.map_or(0, |i| i.frame_count()),
        }
    }

    pub fn tag_chain(&self, (model, index): Tag, frame: u32) -> TagChain {
        let info = self.info(model).unwrap_or_else(ModelInfo::constructed);
        let point = info.tag_point(index as usize, frame as usize).unwrap_or_default();
        let transforms = info
            .chain_at(frame as usize)
            .into_iter()
            .map(|step| std::array::from_fn(|i| step.m[i / 4][i % 4]))
            .collect();
        TagChain { point: [point.x, point.y, point.z], transforms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_startup_binds_the_render_table_before_sharing_it_with_ai() {
        let models = ModelLibrary::new();
        let mut world = crate::World::with_models(models.reader());
        assert!(Arc::ptr_eq(&models.owner().0, &world.shared.models.0));
        assert!(Arc::ptr_eq(&world.shared, &world.ai_session().shared));
        world.clear();
        assert!(Arc::ptr_eq(&models.owner().0, &world.ai_session().shared.models.0));
    }

    #[test]
    fn release_runs_on_the_callers_thread_after_unlocking_the_table() {
        struct Probe(std::sync::Weak<RwLock<ModelTable>>, std::thread::ThreadId, Arc<std::sync::atomic::AtomicBool>);
        impl Drop for Probe {
            fn drop(&mut self) {
                assert_eq!(self.1, std::thread::current().id());
                let table = self.0.upgrade().unwrap();
                assert!(table.try_read().expect("eviction must unlock first").by_name.is_empty());
                self.2.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let library = ModelLibrary::new();
        let reader = library.reader();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let probe = Probe(Arc::downgrade(&reader.0), std::thread::current().id(), Arc::clone(&done));
        let h = {
            let mut table = library.write();
            let h = table.insert(ModelNode {
                info: ModelInfo::constructed(),
                parent: None,
                subs: vec![],
                references: 1,
                collision: None,
                draw_data: Box::new(probe),
            });
            table.by_name.insert(b"root".to_vec(), h);
            h
        };
        let mut slot = None;
        reader.set_placed_model(&mut slot, Some(h));
        assert_eq!(library.read().get(h).unwrap().references, 2);
        assert!(!done.load(std::sync::atomic::Ordering::Relaxed));
        // Releasing the sole outstanding reference must evict before the
        // identical (now stale) handle is assigned again.
        assert!(reader.set_placed_model(&mut slot, Some(h)).is_null());
        assert_eq!(slot, Some(h));
        assert!(reader.info(h).is_none());
        assert!(done.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn held_record_survives_release_but_stale_handles_do_not_alias_a_replacement() {
        let models = ModelLibrary::default();
        let insert = |name: &[u8], info| {
            let mut table = models.write();
            let h = table.insert(ModelNode {
                info,
                parent: None,
                subs: vec![],
                references: 1,
                collision: None,
                draw_data: Box::new(()),
            });
            table.by_name.insert(name.to_vec(), h);
            h
        };
        let reader = models.reader();
        let original = ModelInfo::constructed();
        let old = insert(b"one", original.clone());
        let held = reader.info(old).unwrap();
        reader.dereference(old);
        reader.dereference(old);
        let new = insert(b"two", ModelInfo::constructed());
        assert_eq!(new.index(), old.index());
        assert_ne!(old, new);
        reader.dereference(old);
        assert!(reader.info(old).is_none());
        assert!(Arc::ptr_eq(&held, &original));
        assert!(!Arc::ptr_eq(&held, &reader.info(new).unwrap()));
        assert_eq!(reader.frame(Some(old), 0).internal, GeTransformation::IDENTITY);
        assert_ne!(insert(b"three", ModelInfo::constructed()).index(), old.index());
    }
}
