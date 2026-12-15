//! Owned simulation unit storage (`Unit`, `UnitLife`, `Units` arena; Phase 3 WP-E Stage 1).
//!
//! Replaces `EeUnitObj`, `EeComplexUnitObj`, `UMemoryPool<EEComplexUnit>`, and `UList<EEComplexUnit*>::sNodePool`
//! with a generational [`Arena<UnitId, UnitEntry>`] owned by [`Units`], implementing:
//! - **H6 lifetime (`Dying` holder-count state):** a killed unit transitions to [`UnitLife::Dying`] and stays
//!   readable in the arena while external holders (`holders > 0`: goals, effects, calamities, path manager) still
//!   reference it. When the last holder lets go (`LastDereference`), the entry is removed and its slot is returned
//!   to the arena's LIFO free list.
//! - **Deterministic saved-id index (`BTreeMap<SavedUnitId, UnitId>`):** maps serialized/network unit ids
//!   (`player << 24 | seq`) to in-memory [`UnitId`] keys in deterministic order.
//! - **H5 contact lists (`Vec<u64>`):** replaces the pooled doubly-linked contact list (`EeUtilList` / `NODE_POOL`)
//!   with a per-unit `Vec<u64>` preserving prepend order.

use std::collections::BTreeMap;

use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};

use crate::arena::Arena;
use crate::geom::collision::CollisionModelId;
use crate::ids::{SavedUnitId, UnitId};
use crate::records::EeAreaEffectList;
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

/// Select one record from a single arena. Only the legacy saved-ID lookup
/// may fall back to the plain-state store. A retained ID never does.
#[derive(Clone, Copy)]
pub enum UnitKey {
    Handle(u64),
    /// Published player slot and hash bucket, including staged reloads.
    PlayerBucket(u32),
    /// Resolve the parent and follow its generational link in the same arena.
    ComplexOf(u64),
    /// Resolve a passenger in the carrier's current cargo list, including holes.
    Cargo {
        carrier: u64,
        index: usize,
    },
    /// A building image points to its source unit through the image arena.
    Doppelganger(crate::ids::DoppelgangerId),
    Id(UnitId),
    SavedOrLegacy(SavedUnitId),
}

impl From<u64> for UnitKey {
    fn from(handle: u64) -> Self {
        Self::Handle(handle)
    }
}

impl From<UnitId> for UnitKey {
    fn from(id: UnitId) -> Self {
        Self::Id(id)
    }
}

impl From<SavedUnitId> for UnitKey {
    fn from(id: SavedUnitId) -> Self {
        Self::SavedOrLegacy(id)
    }
}

impl UnitKey {
    pub(crate) fn resolve(self, world: &crate::World) -> Option<(UnitId, &Unit)> {
        let units = world.units();
        let id = match self {
            Self::Handle(handle) => units.id_of_handle(handle)?,
            Self::PlayerBucket(id) => {
                units.id_of_handle(crate::units::player_units::UnitQuery::WorldId(id).resolve(world)?)?
            }
            Self::ComplexOf(handle) => units.get_by_handle(handle)?.unit.mComplexUnit?,
            Self::Cargo { carrier, index } => {
                units.get_by_handle(carrier)?.complex.mCargo.get(index).copied().flatten()?
            }
            Self::Doppelganger(id) => units.id_of_handle(world.doppelganger(id)?.base.mUnit.raw() as u64)?,
            Self::Id(id) => id,
            Self::SavedOrLegacy(saved) => {
                if let Some(id) = units.id_by_saved(saved) {
                    if let Some(unit) = units.get(id) {
                        return Some((id, unit));
                    }
                }
                units.id_of_handle(world.unit_store.object_of(saved.raw())?)?
            }
        };
        Some((id, units.get(id)?))
    }
}

/// The bounding volumes of a model built in the renderer (the farm's ground) that a unit's physical model holds in
/// place of a GE model: its centre, its radius and its box (one frame; its internal transform is the identity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelVolumes {
    /// The generated ground and crops used by physical intersection tests.
    pub collision_model: CollisionModelId,
    pub center: Ge3DPoint,
    pub radius: f32,
    pub bbox: GeBoundingBox,
}

/// `GEPhysicalModel` embedded in a complex unit (`location`, `model`, `collision_model`, `scale`, `frame`).
#[derive(Debug)]
pub struct UnitPhysicalModel {
    pub location: GeTransformation,
    pub model: Option<crate::geom::model_handle::ModelHandle>,
    pub collision_model: CollisionModelId,
    pub scale: f32,
    pub frame: u32,
    /// a built model's bounding volumes instead of `model` (then 0): the farm's ground (`SetScaledModel`); setting a GE model
    /// (or none) clears it
    pub built_volumes: Option<ModelVolumes>,
}

impl Default for UnitPhysicalModel {
    fn default() -> Self {
        Self::new()
    }
}

impl UnitPhysicalModel {
    /// Identity transformation, no model, scale `1.0`, frame `0`.
    pub const fn new() -> Self {
        Self {
            location: GeTransformation::IDENTITY,
            model: None,
            collision_model: CollisionModelId::NULL,
            scale: 1.0,
            frame: 0,
            built_volumes: None,
        }
    }
}

/// Lifecycle state of a unit entry in [`Units`] (Phase 3 design decision 6 / hazard H6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnitLife {
    /// Normal active unit.
    #[default]
    Live,
    /// Unit has been killed (`hp <= 0` / removed from play) but remains readable while `holders > 0`.
    Dying,
}

/// Temporary saved unit IDs read during `EEComplexUnit::Load` before `RepairPointers` resolves them to `Option<UnitId>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingComplexUnitRefs {
    pub previous_part: u32,
    pub next_part: u32,
    pub home_base: u32,
    pub container: u32,
    pub gathered_resource: u32,
    pub last_attacker: u32,
    pub owner: u32,
    pub mine: u32,
    pub holder: u32,
    pub last_resource: u32,
    pub patrol_group: u32,
    pub behavior: u32,
    pub cargo: Vec<u32>,
    pub held_units: Vec<u32>,
    pub citizen_build_queue: Vec<u32>,
}

/// Tile-chain link (`RTSUnitLink`: `mNext` and `mPrev` unit/head handles) owned by [`Unit`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RtsUnitLink {
    pub next: usize,
    pub prev: usize,
}

/// Owned simulation unit (`EEUnit` or `EEComplexUnit`) stored in [`Units`].
#[derive(Debug)]
pub struct Unit {
    /// Transitional mirror of the arena entry's holder count.
    pub reference_count: u32,
    /// `RTSUnit` plain and pointer fields.
    pub rts: EeUnitsRtsUnitFields,
    /// Owned tile-chain link (`RTSUnitLink`, `mNext` and `mPrev`) when this unit has a live tile node.
    pub tile_node: Option<RtsUnitLink>,
    /// `EEUnit` plain and pointer fields.
    pub unit: EeUnitsUnitFields,
    /// Renderer see-through-obstacles cache (`0x10` moved, `0x20` hidden, bits 0-1 phase); atomic so Pass 0
    /// opacity queries can update the cache under a shared `&World` read guard without `&mut World`.
    pub hidden_flags: std::sync::atomic::AtomicU8,
    /// `EEComplexUnit` plain and pointer fields.
    pub complex: EeUnitsComplexUnitFields,
    /// Owned waypoint list for complex units (`None` for simple units or after complex teardown).
    pub waypoints: Option<Box<crate::units::waypoints::EeUnitsWaypoints>>,
    /// Embedded `GEPhysicalModel` (`location`, `model`, `scale`, `frame`).
    pub physical_model: UnitPhysicalModel,
    /// Temporary saved unit IDs loaded before `RepairPointers` resolves them to [`UnitId`]s.
    pub pending_load_refs: Option<Box<PendingComplexUnitRefs>>,
    /// Transitional goal-queue pointers kept in sync with `owned_goal_queues` for legacy readers.
    goal_queues_buf: Vec<usize>,
    /// Owned goal queues for complex units (heap-pinned so `goal_queues_buf` addresses stay stable across pushes).
    owned_goal_queues: Vec<std::pin::Pin<Box<crate::units::goals::EeUnitsGoalQueue>>>,
    /// Contact unit handles in H5 prepend order (replaces `EeUtilList` + `NODE_POOL`).
    contacts: Vec<u64>,
    /// Whether this unit was constructed as an `EEComplexUnit` (vs a simple `EEUnit`).
    is_complex_alloc: bool,
}

impl Unit {
    /// Creates a fresh default-initialized `Unit` with `reference_count = 1` and identity physical model.
    pub fn new(is_complex_alloc: bool) -> Self {
        let complex = EeUnitsComplexUnitFields {
            mAreaEffects: EeAreaEffectList::default(),
            mAffectingAreaEffects: EeAreaEffectList::default(),
            ..Default::default()
        };
        Self {
            reference_count: 1,
            rts: EeUnitsRtsUnitFields::default(),
            tile_node: None,
            unit: EeUnitsUnitFields::default(),
            hidden_flags: std::sync::atomic::AtomicU8::new(0),
            complex,
            waypoints: None,
            physical_model: UnitPhysicalModel::new(),
            pending_load_refs: None,
            goal_queues_buf: Vec::new(),
            owned_goal_queues: Vec::new(),
            contacts: Vec::new(),
            is_complex_alloc,
        }
    }

    /// Stable transitional handle (the boxed `Unit`'s address) while Wave C callers migrate to [`UnitId`].
    #[inline]
    pub fn as_handle(&self) -> u64 {
        core::ptr::from_ref(self) as usize as u64
    }

    /// Whether this allocation was constructed as an `EEComplexUnit`.
    #[inline]
    pub fn is_complex_alloc(&self) -> bool {
        self.is_complex_alloc
    }

    /// Read-only pointer to the owned waypoint list (null if none).
    #[inline]
    pub fn waypoints_ptr(&self) -> *const crate::units::waypoints::EeUnitsWaypoints {
        self.waypoints.as_deref().map_or(core::ptr::null(), core::ptr::from_ref)
    }

    /// Mutable pointer to the owned waypoint list (null if none).
    #[inline]
    pub fn waypoints_mut_ptr(&mut self) -> *mut crate::units::waypoints::EeUnitsWaypoints {
        self.waypoints.as_deref_mut().map_or(core::ptr::null_mut(), core::ptr::from_mut)
    }

    /// Returns the unit's goal-queue handles in index order.
    #[inline]
    pub fn goal_queues(&self) -> &[usize] {
        &self.goal_queues_buf
    }

    /// Pushes a goal-queue handle onto the end of `goal_queues_buf`.
    pub fn push_goal_queue(&mut self, queue: usize) {
        self.goal_queues_buf.push(queue);
    }

    /// Pops and returns the last goal-queue handle.
    pub fn pop_goal_queue(&mut self) -> Option<usize> {
        self.goal_queues_buf.pop()
    }

    /// Drains all goal-queue handles in index order.
    pub fn drain_goal_queues(&mut self) -> Vec<usize> {
        self.owned_goal_queues.clear();
        core::mem::take(&mut self.goal_queues_buf)
    }

    /// Borrows owned goal queue `index`, if present.
    #[inline]
    pub fn owned_goal_queue(&self, index: usize) -> Option<&crate::units::goals::EeUnitsGoalQueue> {
        self.owned_goal_queues.get(index).map(|q| q.as_ref().get_ref())
    }

    /// Mutably borrows owned goal queue `index`, if present.
    #[inline]
    pub fn owned_goal_queue_mut(&mut self, index: usize) -> Option<&mut crate::units::goals::EeUnitsGoalQueue> {
        self.owned_goal_queues.get_mut(index).map(|q| q.as_mut().get_mut())
    }

    /// Pushes an owned goal queue and mirrors its stable box address in `goal_queues_buf`.
    pub fn push_owned_goal_queue(&mut self, queue: Box<crate::units::goals::EeUnitsGoalQueue>) {
        let pinned = std::pin::Pin::new(queue);
        let addr = core::ptr::from_ref(pinned.as_ref().get_ref()).addr();
        self.goal_queues_buf.push(addr);
        self.owned_goal_queues.push(pinned);
    }

    /// Pops and returns the last owned goal queue.
    pub fn pop_owned_goal_queue(&mut self) -> Option<Box<crate::units::goals::EeUnitsGoalQueue>> {
        self.goal_queues_buf.pop();
        self.owned_goal_queues.pop().map(std::pin::Pin::into_inner)
    }

    /// Drains and returns all owned goal queues in index order.
    pub fn drain_owned_goal_queues(&mut self) -> Vec<Box<crate::units::goals::EeUnitsGoalQueue>> {
        self.goal_queues_buf.clear();
        core::mem::take(&mut self.owned_goal_queues).into_iter().map(std::pin::Pin::into_inner).collect()
    }

    // ---- Contacts (H5 prepend order, replacing EeUtilList + NODE_POOL) ----

    /// Contact unit handles in H5 prepend order (most recently added first).
    #[inline]
    pub fn contacts(&self) -> &[u64] {
        &self.contacts
    }

    /// Inserts `other` at the front of the contact list.
    pub fn add_contact_head(&mut self, other: u64) {
        self.contacts.insert(0, other);
    }

    /// Returns `true` if `other` is currently in this unit's contact list.
    #[inline]
    pub fn has_contact(&self, other: u64) -> bool {
        self.contacts.contains(&other)
    }

    /// Removes the first occurrence of `other` from this unit's contact list; returns `true` if found.
    pub fn remove_contact(&mut self, other: u64) -> bool {
        if let Some(pos) = self.contacts.iter().position(|&c| c == other) {
            self.contacts.remove(pos);
            true
        } else {
            false
        }
    }

    /// Detach before dereferencing peers. A callback can clear this unit again or add new contacts.
    pub(crate) fn take_contacts(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.contacts)
    }

    /// Reset the list without callbacks when initializing a pooled unit.
    pub fn clear_contacts(&mut self) {
        self.contacts.clear();
    }

    /// Returns the pending load-time saved unit IDs, if any were populated by `Load`.
    #[inline]
    pub fn pending_load_refs(&self) -> Option<&PendingComplexUnitRefs> {
        self.pending_load_refs.as_deref()
    }

    /// Lazily initializes and returns mutable access to the pending load-time saved unit IDs.
    #[inline]
    pub fn pending_load_refs_mut(&mut self) -> &mut PendingComplexUnitRefs {
        self.pending_load_refs.get_or_insert_with(|| Box::new(PendingComplexUnitRefs::default()))
    }
}

/// One arena slot's entry in [`Units`], pairing the owned `Box<Unit>` with its H6 lifecycle state and holder count.
#[derive(Debug)]
pub struct UnitEntry {
    /// Owned unit payload (boxed so its address remains stable for transitional Wave C callers).
    pub unit: Box<Unit>,
    /// H6 lifecycle state (`Live` or `Dying`).
    pub life: UnitLife,
    /// Number of active holders keeping this entry alive (`>= 1` while live; removed when released at 1).
    pub holders: u32,
    /// Whether this entry came from the pooled `EEComplexUnit` allocation path (for `LEAKED_GET`).
    pub pooled: bool,
    /// Serialized/network unit id registered in `Units::by_saved_id`, if any.
    pub saved_id: Option<SavedUnitId>,
    /// `(chunk_index, slot_index)` in `Units::contact_loc_pool` for pooled complex units.
    pool_slot: Option<(usize, usize)>,
}

#[derive(Debug)]
struct ContactLocChunk {
    contact_locs: Vec<Ge3DPoint>,
    free: Vec<u32>,
}

impl ContactLocChunk {
    fn new(size: u32) -> Self {
        let len = size as usize;
        Self { contact_locs: vec![Ge3DPoint::default(); len], free: (0..size).collect() }
    }

    #[inline]
    fn count_free(&self) -> usize {
        self.free.len()
    }

    #[inline]
    fn count_used(&self) -> usize {
        self.contact_locs.len() - self.free.len()
    }

    #[inline]
    fn alloc(&mut self) -> Option<(usize, Ge3DPoint)> {
        let index = self.free.pop()? as usize;
        Some((index, self.contact_locs[index]))
    }

    #[inline]
    fn free(&mut self, index: usize, loc: Ge3DPoint) {
        self.contact_locs[index] = loc;
        self.free.push(index as u32);
    }
}

/// Multi-chunk free-slot tracker mirroring `UMemoryPool<EEComplexUnit>` (`SetSize`, `AddChunk`,
/// `New`, `Delete`, `Release`) so recycled `mInitialContactLocation` values match C++ slot reuse
/// across chunk boundaries (verified by `PMST` capture).
#[derive(Debug)]
struct ContactLocPool {
    chunks: Option<Vec<Option<ContactLocChunk>>>,
    current: Option<usize>,
    last: Option<isize>,
    chunk_size: u32,
    max_chunks: u32,
    chunk_count: u32,
}

impl Default for ContactLocPool {
    fn default() -> Self {
        Self { chunks: None, current: None, last: None, chunk_size: 250, max_chunks: 1, chunk_count: 0 }
    }
}

impl ContactLocPool {
    fn chunk(&self, i: usize) -> &ContactLocChunk {
        self.chunks.as_ref().and_then(|c| c[i].as_ref()).expect("a set chunk")
    }

    fn chunk_mut(&mut self, i: usize) -> &mut ContactLocChunk {
        self.chunks.as_mut().and_then(|c| c[i].as_mut()).expect("a set chunk")
    }

    /// The chunks `New` scans: those before `mLastChunk`.
    fn scanned(&self) -> usize {
        match (self.chunks.is_some(), self.last) {
            (true, Some(l)) if l > 0 => l as usize,
            _ => 0,
        }
    }

    fn release(&mut self) {
        self.chunks = None;
        self.last = None;
        self.chunk_count = 0;
        self.current = None;
    }

    fn set_size(&mut self, chunk_size: u32, max_chunks: u32) -> bool {
        let mut ok = self.chunks.is_none();
        if !ok {
            ok = (0..self.chunk_count as usize).all(|i| self.chunk(i).count_used() == 0);
            if ok {
                self.release();
            }
        }
        if ok {
            let chunk_count = 1u32.min(max_chunks);
            self.chunk_size = chunk_size;
            self.max_chunks = max_chunks;
            self.chunk_count = chunk_count;
            let mut chunks: Vec<Option<ContactLocChunk>> = (0..max_chunks).map(|_| None).collect();
            for slot in chunks.iter_mut().take(chunk_count as usize) {
                *slot = Some(ContactLocChunk::new(chunk_size));
            }
            self.current = if chunks.first().is_some_and(Option::is_some) { Some(0) } else { None };
            self.chunks = Some(chunks);
            self.last = Some(chunk_count as isize - 1);
        }
        ok
    }

    fn add_chunk(&mut self) -> bool {
        if self.chunk_count >= self.max_chunks {
            return false;
        }
        let i = self.chunk_count as usize;
        if self.chunks.is_some() {
            let chunk = ContactLocChunk::new(self.chunk_size);
            if let Some(chunks) = &mut self.chunks {
                chunks[i] = Some(chunk);
            }
            self.current = Some(i);
            self.last = Some(i as isize);
            self.chunk_count += 1;
        } else {
            self.set_size(self.chunk_size, self.max_chunks);
        }
        true
    }

    fn alloc(&mut self) -> (Option<(usize, usize)>, Ge3DPoint) {
        let mut add = self.chunks.is_none();
        if !add && self.current.is_none() {
            add = true;
            for i in 0..self.scanned() {
                if self.chunk(i).count_free() != 0 {
                    self.current = Some(i);
                    add = false;
                    break;
                }
            }
        }
        if add {
            self.add_chunk();
        }
        if let Some(c) = self.current {
            if let Some((slot, loc)) = self.chunk_mut(c).alloc() {
                if self.chunk(c).count_free() == 0 {
                    self.current = None;
                }
                return (Some((c, slot)), loc);
            }
            self.current = None;
        } else {
            for i in 0..self.scanned() {
                if self.chunk(i).count_free() > 0 {
                    if let Some((slot, loc)) = self.chunk_mut(i).alloc() {
                        self.current = if self.chunk(i).count_free() > 0 { Some(i) } else { None };
                        return (Some((i, slot)), loc);
                    }
                }
            }
        }
        (None, Ge3DPoint::default())
    }

    fn free(&mut self, slot: (usize, usize), loc: Ge3DPoint) {
        let (chunk_idx, elem_idx) = slot;
        if self.chunks.is_some() && chunk_idx < self.chunk_count as usize && elem_idx < self.chunk_size as usize {
            self.current = Some(chunk_idx);
            self.chunk_mut(chunk_idx).free(elem_idx, loc);
        }
    }
}

impl UnitEntry {
    /// Returns the transitional `u64` handle (heap address) of this entry's unit.
    #[inline]
    pub fn handle(&self) -> u64 {
        self.unit.as_handle()
    }
}

/// Arena of all live and dying simulation units, with deterministic `SavedUnitId -> UnitId` lookup
/// and H6 holder-count lifetime tracking.
#[derive(Debug, Default)]
pub struct Units {
    heap_complex_units: bool,
    check_links: bool,
    /// First unit of the x-sorted world chain.
    pub(crate) chain_first: Option<UnitId>,
    /// Gatherers using each resource, keyed by the RTS unit id. Like the original
    /// world member, counts persist across arena removals and pool resets.
    resource_users: BTreeMap<u32, u32>,
    arena: Arena<UnitId, UnitEntry>,
    by_saved_id: BTreeMap<SavedUnitId, UnitId>,
    by_addr: BTreeMap<u64, UnitId>,
    /// Multi-chunk `mInitialContactLocation` slot pool mirroring `UMemoryPool<EEComplexUnit>`
    /// for fields `EEComplexUnit::Reset` leaves untouched (verified by `PMST` capture).
    contact_loc_pool: ContactLocPool,
}

impl Units {
    /// The allocation and chain diagnostics belong to this arena, including across map resets.
    pub fn configure_diagnostics(&mut self, heap_complex_units: bool, check_links: bool) {
        self.heap_complex_units = heap_complex_units;
        self.check_links = check_links;
    }

    pub(crate) fn checks_links(&self) -> bool {
        cfg!(test) || self.check_links
    }

    pub(crate) fn pools_complex_units(&self) -> bool {
        !self.heap_complex_units
    }

    /// Creates an empty unit arena.
    pub fn new() -> Self {
        Self::default()
    }

    /// Looking up an untracked resource creates its zero count.
    pub(crate) fn resource_users(&mut self, handle: u64) -> u32 {
        let Some(id) = self.get_by_handle(handle).map(|u| u.rts.mUnitID) else { return 0 };
        *self.resource_users.entry(id).or_default()
    }

    /// Follow the gatherer's generational link and update the resource in the
    /// same arena. A release must not insert an absent key or underflow it.
    pub(crate) fn set_gathering(&mut self, gatherer: u64, add: bool) {
        let Some(id) =
            self.get_by_handle(gatherer).and_then(|u| self.get(u.complex.mGatheredResource?)).map(|r| r.rts.mUnitID)
        else {
            return;
        };
        if add {
            let n = self.resource_users.entry(id).or_default();
            *n = n.wrapping_add(1);
        } else if let Some(n) = self.resource_users.get_mut(&id) {
            *n = n.saturating_sub(1);
        }
    }

    /// Preallocates `count` empty LIFO slots when the arena is empty, mirroring `UMemoryPool` reuse order (H1/H3).
    pub fn preallocate(&mut self, count: usize) {
        if self.arena.is_empty() && count > 0 {
            self.arena = Arena::with_preallocated(count);
        }
    }

    /// Configures the complex-unit pool chunk size and max chunk count (`EEComplexUnit::SetPoolSize`),
    /// preallocating the initial chunk when the arena is empty.
    pub fn set_pool_size(&mut self, chunk_size: u32, max_chunks: u32) -> bool {
        self.preallocate(chunk_size as usize);
        self.contact_loc_pool.set_size(chunk_size, max_chunks)
    }

    /// Inserts an owned `Box<Unit>` into the arena with `life = UnitLife::Live` and `holders = 1`.
    /// Returns its generational [`UnitId`] and stable transitional `u64` handle.
    pub fn insert(&mut self, mut unit: Box<Unit>, pooled: bool) -> (UnitId, u64) {
        unit.reference_count = 1;
        let pool_slot = if pooled && unit.is_complex_alloc() {
            let (slot, loc) = self.contact_loc_pool.alloc();
            unit.complex.mInitialContactLocation = loc;
            slot
        } else {
            None
        };
        let handle = unit.as_handle();
        let entry = UnitEntry { unit, life: UnitLife::Live, holders: 1, pooled, saved_id: None, pool_slot };
        let id = self.arena.insert(entry);
        self.by_addr.insert(handle, id);
        (id, handle)
    }

    /// Number of entries currently in the arena (both `Live` and `Dying`).
    #[inline]
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no units are currently in the arena.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Returns `true` if `id` refers to a present (`Live` or `Dying`) entry.
    #[inline]
    pub fn contains(&self, id: UnitId) -> bool {
        self.arena.contains(id)
    }

    /// Returns the entry for `id` (whether `Live` or `Dying` — H6).
    #[inline]
    pub fn entry(&self, id: UnitId) -> Option<&UnitEntry> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to the entry for `id` (whether `Live` or `Dying`).
    #[inline]
    pub fn entry_mut(&mut self, id: UnitId) -> Option<&mut UnitEntry> {
        self.arena.get_mut(id)
    }

    /// Returns a shared reference to the unit for `id` (readable while `Live` or `Dying` — H6).
    #[inline]
    pub fn get(&self, id: UnitId) -> Option<&Unit> {
        self.arena.get(id).map(|e| &*e.unit)
    }

    /// Returns a mutable reference to the unit for `id`.
    #[inline]
    pub fn get_mut(&mut self, id: UnitId) -> Option<&mut Unit> {
        self.arena.get_mut(id).map(|e| &mut *e.unit)
    }

    /// Returns a shared reference to the unit for `id` only if it is [`UnitLife::Live`].
    #[inline]
    pub fn get_live(&self, id: UnitId) -> Option<&Unit> {
        self.arena.get(id).filter(|e| e.life == UnitLife::Live).map(|e| &*e.unit)
    }

    /// Returns the H6 lifecycle state (`Live` or `Dying`) of `id`, if present.
    #[inline]
    pub fn life(&self, id: UnitId) -> Option<UnitLife> {
        self.arena.get(id).map(|e| e.life)
    }

    /// Returns the current holder count of `id`, if present.
    #[inline]
    pub fn holders(&self, id: UnitId) -> Option<u32> {
        self.arena.get(id).map(|e| e.holders)
    }

    /// Transitions `id` to [`UnitLife::Dying`] (H6). The unit stays readable while `holders > 0`.
    /// Returns `true` if `id` was found in the arena.
    pub fn mark_dying(&mut self, id: UnitId) -> bool {
        if let Some(entry) = self.arena.get_mut(id) {
            entry.life = UnitLife::Dying;
            true
        } else {
            false
        }
    }

    /// Increments the holder count of `id` and syncs `unit.reference_count`. Returns the new count.
    pub fn add_holder(&mut self, id: UnitId) -> Option<u32> {
        let entry = self.arena.get_mut(id)?;
        entry.holders = entry.holders.wrapping_add(1);
        entry.unit.reference_count = entry.holders;
        Some(entry.holders)
    }

    /// Releases one holder from `id`.
    ///
    /// If `holders > 1`, decrements `holders` (syncing `unit.reference_count`) and returns `Some(new_holders)` (`>= 1`).
    /// If `holders <= 1`, returns `Some(0)` without removing the entry so the caller can run `LastDereference`
    /// cleanup and then call [`Self::remove`].
    pub fn release_holder(&mut self, id: UnitId) -> Option<u32> {
        let entry = self.arena.get_mut(id)?;
        if entry.holders > 1 {
            entry.holders -= 1;
            entry.unit.reference_count = entry.holders;
            Some(entry.holders)
        } else {
            Some(0)
        }
    }

    /// Sets the holder count of `id` explicitly (`REFERENCE_ONE` / `ZERO_REFERENCES`), syncing `unit.reference_count`.
    pub fn set_holders(&mut self, id: UnitId, count: u32) -> bool {
        if let Some(entry) = self.arena.get_mut(id) {
            entry.holders = count;
            entry.unit.reference_count = count;
            if count > 0 && entry.life == UnitLife::Dying {
                // Re-initialized unit (e.g. pool/init reset) becomes live again.
                entry.life = UnitLife::Live;
            }
            true
        } else {
            false
        }
    }

    /// Removes and returns the entry for `id`, cleaning up `by_addr` and `by_saved_id`.
    pub fn remove(&mut self, id: UnitId) -> Option<UnitEntry> {
        let entry = self.arena.remove(id)?;
        if let Some(slot) = entry.pool_slot {
            self.contact_loc_pool.free(slot, entry.unit.complex.mInitialContactLocation);
        }
        let handle = entry.handle();
        if self.by_addr.get(&handle) == Some(&id) {
            self.by_addr.remove(&handle);
        }
        if let Some(saved) = entry.saved_id {
            if self.by_saved_id.get(&saved) == Some(&id) {
                self.by_saved_id.remove(&saved);
            }
        }
        Some(entry)
    }

    /// Looks up the [`UnitId`] for a transitional `u64` unit handle.
    #[inline]
    pub fn id_of_handle(&self, handle: u64) -> Option<UnitId> {
        self.by_addr.get(&handle).copied()
    }

    /// Returns the transitional `u64` unit handle for `id`, if present.
    #[inline]
    pub fn handle_of(&self, id: UnitId) -> Option<u64> {
        self.arena.get(id).map(UnitEntry::handle)
    }

    /// Returns the transitional `u64` unit handle for `id`, or `0` when `None` or absent.
    #[inline]
    pub fn handle_of_opt(&self, id: Option<UnitId>) -> u64 {
        id.and_then(|id| self.handle_of(id)).unwrap_or(0)
    }

    /// The first live unit of the x-sorted placement chain.
    pub fn first_placed(&self) -> Option<&Unit> {
        self.get(self.chain_first?)
    }

    /// Looks up a unit by transitional `u64` handle.
    #[inline]
    pub fn get_by_handle(&self, handle: u64) -> Option<&Unit> {
        let id = self.id_of_handle(handle)?;
        self.get(id)
    }

    /// Mutably looks up a unit by transitional `u64` handle.
    #[inline]
    pub fn get_by_handle_mut(&mut self, handle: u64) -> Option<&mut Unit> {
        let id = self.id_of_handle(handle)?;
        self.get_mut(id)
    }

    /// Returns disjoint mutable references to two distinct units by transitional `u64` handle.
    #[inline]
    pub fn get2_by_handle_mut(&mut self, handles: [u64; 2]) -> Option<(&mut Unit, &mut Unit)> {
        let id_a = self.id_of_handle(handles[0])?;
        let id_b = self.id_of_handle(handles[1])?;
        let (ea, eb) = self.arena.get2_mut(id_a, id_b)?;
        Some((&mut *ea.unit, &mut *eb.unit))
    }

    /// Removes and returns the entry for a transitional `u64` handle, if present.
    pub fn remove_by_handle(&mut self, handle: u64) -> Option<UnitEntry> {
        let id = self.id_of_handle(handle)?;
        self.remove(id)
    }

    // ---- SavedUnitId index (`BTreeMap<SavedUnitId, UnitId>`) ----

    /// Registers `saved -> id` in the deterministic saved-id map (replacing any previous mapping for `saved`).
    pub fn register_saved_id(&mut self, saved: SavedUnitId, id: UnitId) {
        if let Some(entry) = self.arena.get_mut(id) {
            if let Some(prev) = entry.saved_id {
                if prev != saved && self.by_saved_id.get(&prev) == Some(&id) {
                    self.by_saved_id.remove(&prev);
                }
            }
            entry.saved_id = Some(saved);
            self.by_saved_id.insert(saved, id);
        }
    }

    /// Unregisters `saved` if it currently maps to `id`.
    pub fn unregister_saved_id(&mut self, saved: SavedUnitId, id: UnitId) {
        if self.by_saved_id.get(&saved) == Some(&id) {
            self.by_saved_id.remove(&saved);
        }
        if let Some(entry) = self.arena.get_mut(id) {
            if entry.saved_id == Some(saved) {
                entry.saved_id = None;
            }
        }
    }

    /// Looks up the [`UnitId`] currently mapped to `saved`, if any.
    #[inline]
    pub fn id_by_saved(&self, saved: SavedUnitId) -> Option<UnitId> {
        self.by_saved_id.get(&saved).copied()
    }

    /// Looks up a unit directly by [`SavedUnitId`].
    #[inline]
    pub fn get_by_saved(&self, saved: SavedUnitId) -> Option<&Unit> {
        let id = self.id_by_saved(saved)?;
        self.get(id)
    }

    /// Number of entries currently indexed in `by_saved_id`.
    #[inline]
    pub fn saved_id_len(&self) -> usize {
        self.by_saved_id.len()
    }

    /// Iterates over all `(SavedUnitId, UnitId)` pairs in ascending `SavedUnitId` order.
    pub fn saved_ids(&self) -> impl Iterator<Item = (SavedUnitId, UnitId)> + '_ {
        self.by_saved_id.iter().map(|(&s, &id)| (s, id))
    }

    /// Iterates over all `(UnitId, &Unit)` pairs in ascending arena slot order (H1).
    pub fn iter(&self) -> impl Iterator<Item = (UnitId, &Unit)> {
        self.arena.iter().map(|(id, e)| (id, &*e.unit))
    }

    /// Iterates over all `(UnitId, &UnitEntry)` pairs in ascending arena slot order.
    pub fn entries(&self) -> impl Iterator<Item = (UnitId, &UnitEntry)> {
        self.arena.iter()
    }

    /// Returns transitional handles of all currently allocated pooled complex units.
    pub fn pooled_handles(&self) -> Vec<u64> {
        self.arena.values().filter(|e| e.pooled).map(UnitEntry::handle).collect()
    }

    /// Clear references only for pool allocations, last used slot first.
    pub fn clear_pooled_holders(&mut self) {
        for handle in self.pooled_handles().into_iter().rev() {
            if let Some(id) = self.id_of_handle(handle) {
                self.set_holders(id, 0);
            }
        }
    }

    /// Drains and returns all entries in ascending slot order, clearing the arena and indices.
    pub fn drain_all(&mut self) -> Vec<UnitEntry> {
        self.chain_first = None;
        let ids: Vec<UnitId> = self.arena.keys().collect();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(entry) = self.arena.remove(id) {
                out.push(entry);
            }
        }
        self.by_saved_id.clear();
        self.by_addr.clear();
        self.arena.clear();
        self.contact_loc_pool.release();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::PlayerId;

    #[test]
    fn cargo_selection_keeps_holes_and_requires_the_passenger_generation() {
        let mut world = crate::World::new();
        let (id, _) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let mut vehicle = Box::new(Unit::new(true));
        vehicle.complex.mCargo = vec![None, Some(id)];
        let (_, carrier) = world.units_mut().insert(vehicle, false);
        let key = UnitKey::Cargo { carrier, index: 1 };
        assert_eq!(key.resolve(&world).unwrap().0, id);
        for index in [0, 2] {
            assert!(UnitKey::Cargo { carrier, index }.resolve(&world).is_none());
        }
        world.units_mut().remove(id);
        world.units_mut().insert(Box::new(Unit::new(true)), false);
        assert!(key.resolve(&world).is_none());
    }

    #[test]
    fn image_selection_checks_the_image_generation_and_the_source_unit() {
        use crate::units::obj_fields::DoppelgangerObj;
        use crate::units::player_objects::UnitPtrHandle;
        let mut world = crate::World::new();
        let (unit, handle) = world.units_mut().insert(Box::new(Unit::new(false)), false);
        let mut image = DoppelgangerObj::default();
        image.base.mUnit = UnitPtrHandle::from_raw(handle as usize);
        let id = world.register_doppelganger(image);
        let key = UnitKey::Doppelganger(id);
        assert_eq!(key.resolve(&world).unwrap().0, unit);
        let old = world.remove_doppelganger(id).unwrap();
        let replacement = world.register_doppelganger(old);
        assert!(key.resolve(&world).is_none());
        world.units_mut().remove(unit);
        assert!(UnitKey::Doppelganger(replacement).resolve(&world).is_none());
    }

    #[test]
    fn resource_users_count_as_the_cpp_map_did() {
        let mut units = Units::new();
        let (one, a) = units.insert(Box::new(Unit::new(false)), false);
        let (two, b) = units.insert(Box::new(Unit::new(false)), false);
        let (worker, gatherer) = units.insert(Box::new(Unit::new(true)), false);
        units.get_mut(one).unwrap().rts.mUnitID = 7;
        units.get_mut(two).unwrap().rts.mUnitID = 8;
        units.get_mut(worker).unwrap().complex.mGatheredResource = Some(one);
        units.set_gathering(gatherer, false);
        assert!(units.resource_users.is_empty(), "a release of an untracked unit adds nothing");
        assert_eq!(units.resource_users(a), 0);
        assert_eq!(units.resource_users.get(&7), Some(&0), "a read adds the unit at 0");
        units.set_gathering(gatherer, false);
        assert_eq!(units.resource_users.get(&7), Some(&0), "not below 0");
        units.set_gathering(gatherer, true);
        units.set_gathering(gatherer, true);
        units.get_mut(worker).unwrap().complex.mGatheredResource = Some(two);
        units.set_gathering(gatherer, true);
        units.get_mut(worker).unwrap().complex.mGatheredResource = Some(one);
        units.set_gathering(gatherer, false);
        assert_eq!(units.resource_users(a), 1);
        assert_eq!(units.resource_users(b), 1);
        units.remove(one);
        units.set_gathering(gatherer, false);
        assert_eq!(units.resource_users.get(&7), Some(&1), "a stale link cannot release a new unit's claim");
    }

    #[test]
    fn units_arena_h6_dying_holder_count_and_removal() {
        let mut units = Units::new();
        assert!(units.is_empty());

        let (id, handle) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.len(), 1);
        assert_eq!(units.life(id), Some(UnitLife::Live));
        assert_eq!(units.holders(id), Some(1));
        assert_eq!(units.id_of_handle(handle), Some(id));
        assert_eq!(units.handle_of(id), Some(handle));

        // Second holder (e.g. goal or effect) references the unit.
        assert_eq!(units.add_holder(id), Some(2));
        assert_eq!(units.get(id).unwrap().reference_count, 2);

        // Unit is killed -> transitions to Dying, but remains readable while holders > 0 (H6).
        assert!(units.mark_dying(id));
        assert_eq!(units.life(id), Some(UnitLife::Dying));
        assert!(units.get(id).is_some());
        assert!(units.get_live(id).is_none());

        // First holder releases -> still 1 holder left, still readable.
        assert_eq!(units.release_holder(id), Some(1));
        assert_eq!(units.get(id).unwrap().reference_count, 1);

        // Last holder releases -> returns 0 signaling LastDereference -> caller removes entry.
        assert_eq!(units.release_holder(id), Some(0));
        assert!(units.remove(id).is_some());
        assert!(units.is_empty());
        assert!(units.get(id).is_none());
        assert_eq!(units.id_of_handle(handle), None);
    }

    #[test]
    fn units_saved_id_map_is_deterministic_and_cleans_up_on_remove() {
        let mut units = Units::new();
        let (id_a, _) = units.insert(Box::new(Unit::new(true)), true);
        let (id_b, _) = units.insert(Box::new(Unit::new(false)), false);

        let p1 = PlayerId::new(1).unwrap();
        let s2 = SavedUnitId::from_parts(p1, 20);
        let s1 = SavedUnitId::from_parts(p1, 10);

        units.register_saved_id(s2, id_b);
        units.register_saved_id(s1, id_a);
        assert_eq!(units.id_by_saved(s1), Some(id_a));
        assert_eq!(units.id_by_saved(s2), Some(id_b));

        // BTreeMap iteration is strictly ascending by SavedUnitId.
        let ordered: Vec<(SavedUnitId, UnitId)> = units.saved_ids().collect();
        assert_eq!(ordered, vec![(s1, id_a), (s2, id_b)]);

        // Removing id_a automatically removes s1 from by_saved_id.
        assert!(units.remove(id_a).is_some());
        assert_eq!(units.id_by_saved(s1), None);
        assert_eq!(units.id_by_saved(s2), Some(id_b));
    }

    #[test]
    fn units_preallocate_preserves_lifo_slot_order() {
        let mut units = Units::new();
        units.preallocate(3);
        let (k0, _) = units.insert(Box::new(Unit::new(true)), true);
        let (k1, _) = units.insert(Box::new(Unit::new(true)), true);
        let (k2, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!([k0.index(), k1.index(), k2.index()], [2, 1, 0]);

        units.remove(k1);
        let (reused, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(reused.index(), k1.index());
        assert_ne!(reused.gen(), k1.gen());
        assert!(units.get(k1).is_none());
        assert!(units.get(reused).is_some());
    }

    #[test]
    fn detached_contacts_preserve_h5_prepend_order() {
        let mut u = Unit::new(true);
        u.add_contact_head(100);
        u.add_contact_head(200);
        u.add_contact_head(300);
        assert_eq!(u.contacts(), &[300, 200, 100]);
        assert!(u.has_contact(200));
        assert!(!u.has_contact(999));

        assert!(u.remove_contact(200));
        assert_eq!(u.contacts(), &[300, 100]);
        u.add_contact_head(100);
        let batch = u.take_contacts();
        assert!(u.take_contacts().is_empty());
        u.add_contact_head(400);
        assert_eq!(batch, [100, 300, 100]);
        assert_eq!(u.contacts(), &[400]);
        u.clear_contacts();
        assert!(u.contacts().is_empty());
    }

    #[test]
    fn goal_queues_push_pop_and_drain() {
        let mut u = Unit::new(true);
        assert!(u.goal_queues().is_empty());

        u.push_goal_queue(0x1111);
        u.push_goal_queue(0x2222);
        assert_eq!(u.goal_queues(), &[0x1111, 0x2222]);
        assert_eq!(u.pop_goal_queue(), Some(0x2222));
        assert_eq!(u.goal_queues(), &[0x1111]);

        u.push_goal_queue(0x3333);
        let drained = u.drain_goal_queues();
        assert_eq!(drained, vec![0x1111, 0x3333]);
        assert!(u.goal_queues().is_empty());
    }

    #[test]
    fn pooled_complex_units_recycle_initial_contact_location_lifo() {
        let mut units = Units::new();
        let (a, _) = units.insert(Box::new(Unit::new(true)), true);
        let (b, _) = units.insert(Box::new(Unit::new(true)), true);
        let loc_a = Ge3DPoint { x: 10.0, y: 20.0, z: 0.5 };
        let loc_b = Ge3DPoint { x: 30.0, y: 40.0, z: 1.5 };
        units.get_mut(a).unwrap().complex.mInitialContactLocation = loc_a;
        units.get_mut(b).unwrap().complex.mInitialContactLocation = loc_b;
        // Non-pooled and simple units do not participate in pool recycling.
        let (np, _) = units.insert(Box::new(Unit::new(true)), false);
        units.get_mut(np).unwrap().complex.mInitialContactLocation = Ge3DPoint { x: 99.0, y: 99.0, z: 9.0 };
        units.remove(np);

        units.remove(a);
        units.remove(b);

        // LIFO: b is popped first, then a, then default.
        let (c, _) = units.insert(Box::new(Unit::new(true)), true);
        let (d, _) = units.insert(Box::new(Unit::new(true)), true);
        let (e, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(c).unwrap().complex.mInitialContactLocation, loc_b);
        assert_eq!(units.get(d).unwrap().complex.mInitialContactLocation, loc_a);
        assert_eq!(units.get(e).unwrap().complex.mInitialContactLocation, Ge3DPoint::default());

        units.remove(c);
        units.drain_all();
        let (f, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(f).unwrap().complex.mInitialContactLocation, Ge3DPoint::default());
    }

    #[test]
    fn leak_reporting_keeps_heap_units_and_clears_both_reference_counts() {
        let mut units = Units::new();
        let (first, first_handle) = units.insert(Box::new(Unit::new(true)), true);
        let (heap, _) = units.insert(Box::new(Unit::new(true)), false);
        let (last, last_handle) = units.insert(Box::new(Unit::new(true)), true);
        units.add_holder(last);
        assert_eq!(units.pooled_handles(), [first_handle, last_handle]);
        units.clear_pooled_holders();
        for (id, count) in [(first, 0), (last, 0), (heap, 1)] {
            assert_eq!(units.holders(id), Some(count));
            assert_eq!(units.get(id).unwrap().reference_count, count);
        }
    }

    #[test]
    fn pooled_complex_units_match_multichunk_pool_semantics() {
        let mut units = Units::new();
        assert!(units.set_pool_size(2, 3));

        // Fill chunk 0 (2 slots).
        let (u0, _) = units.insert(Box::new(Unit::new(true)), true);
        let (u1, _) = units.insert(Box::new(Unit::new(true)), true);
        let p0 = Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 };
        units.get_mut(u0).unwrap().complex.mInitialContactLocation = p0;

        // 3rd unit allocates chunk 1 (last = 1, 1 free slot left in chunk 1).
        let (u2, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(u2).unwrap().complex.mInitialContactLocation, Ge3DPoint::default());

        // Free u0 in chunk 0: sets current = Some(0), so next alloc reuses u0's slot and clears current.
        units.remove(u0);
        let (u3, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(u3).unwrap().complex.mInitialContactLocation, p0);

        // Next alloc scans 0..last (only chunk 0, which is full) and allocates chunk 2 rather than chunk 1.
        let (u4, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(u4).unwrap().complex.mInitialContactLocation, Ge3DPoint::default());

        // Deleting u2 in chunk 1 switches current back to chunk 1, so next alloc reuses u2's slot.
        let p2 = Ge3DPoint { x: 7.0, y: 8.0, z: 9.0 };
        units.get_mut(u2).unwrap().complex.mInitialContactLocation = p2;
        units.remove(u2);
        let (u5, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(u5).unwrap().complex.mInitialContactLocation, p2);

        // Next alloc takes chunk 1's remaining unused slot (default contact location).
        let (u6, _) = units.insert(Box::new(Unit::new(true)), true);
        assert_eq!(units.get(u6).unwrap().complex.mInitialContactLocation, Ge3DPoint::default());

        // Pool is now at max_chunks (3) with chunk 2 having 1 slot left; keep u1, u3, u4, u5, u6 live.
        let _ = (u1, u3, u4, u5, u6);
    }

    #[test]
    fn tile_node_is_owned_on_unit_and_defaults_to_none() {
        let mut units = Units::new();
        let (id, _) = units.insert(Box::new(Unit::new(false)), false);
        assert_eq!(units.get(id).unwrap().tile_node, None);
        units.get_mut(id).unwrap().tile_node = Some(RtsUnitLink { next: 0x100, prev: 0x200 });
        assert_eq!(units.get(id).unwrap().tile_node, Some(RtsUnitLink { next: 0x100, prev: 0x200 }));
        units.get_mut(id).unwrap().tile_node = None;
        assert_eq!(units.get(id).unwrap().tile_node, None);
    }
}
