//! Owned unit-class storage for [`World`](crate::world::World) (Phase 3 WP-A).
//!
//! Replaces `gUnitClassTable` (`RawVec<*mut c_void>` in `ee_game::gamecpp::global_objects`),
//! `EeUnitClassObj` (`ee_game::gamecpp::unit_objs`), and unit-class reference counting.
//! Unit classes are loaded once at startup (`CreateUnitClasses`), owned by `World` as
//! `Vec<Option<Box<UnitClass>>>` indexed by [`ClassId`], and live until shutdown
//! (`ReleaseUnitClasses`).

use std::mem::{offset_of, size_of};

use ee_base::ustring::{ee_ustring_delete, ee_ustring_new, EeUString, EeUStringObj};

use crate::ids::ClassId;
use crate::world::heads::UnitClassHead;
use crate::world::unit_class_fields::{
    AiScriptHandle, EeUnitsUnitClassFields, EeUnitsUnitClassLinks, GraphicEffectHandle, EE_UNIT_CLASS_EFFECTS,
};

/// Takes the per-unit-type tech media info table out of [`World`](crate::World) so
/// `EETechTree::BuildUnitClassInfo` can populate it without holding a `World` borrow across host callbacks.
pub fn tech_class_info_take() -> std::collections::BTreeMap<i32, crate::tech::nodes::UnitClassInfo> {
    crate::world::game_hooks::with_world_mut(|w| std::mem::take(&mut w.tech_class_info))
}

/// Stores the populated per-unit-type tech media info table back into [`World`](crate::World).
pub fn tech_class_info_set(table: std::collections::BTreeMap<i32, crate::tech::nodes::UnitClassInfo>) {
    crate::world::game_hooks::with_world_mut(|w| {
        w.tech_class_info = table;
    });
}

/// Clones the tech media info entry for `unit_type`, if present (`EETechTree::IsLatestEffect`).
pub fn tech_class_info_get(unit_type: i32) -> Option<crate::tech::nodes::UnitClassInfo> {
    crate::world::game_hooks::with_world(|w| w.tech_class_info.get(&unit_type).cloned())
}

/// Owned simulation unit class, stored in [`World`](crate::world::World)'s [`UnitClassTable`].
///
/// The leading fields preserve the prefix offsets expected by transitional screen/UI code
/// (`UnitClassHead`, `ai_script_name`, `name`, and `(begin, end, cap)` for research tech ids).
#[repr(C)]
pub struct UnitClass {
    /// Transitional padding matching the two pointer words of `UReferenceCounterHead`.
    /// Class refcounts are retired; classes live for the game.
    _head_pad: [usize; 2],
    /// Plain numeric and boolean properties populated from `dbobjects`.
    pub fields: EeUnitsUnitClassFields,
    /// Media, graphic effect, AI script, physics model, and related-class pointers.
    pub links: EeUnitsUnitClassLinks,
    /// Transitional `UString` record address for `mAIScriptName` (stored as `usize` for `Send + Sync`).
    ai_script_name_rec: usize,
    /// Transitional `UString` record address for `mName` (stored as `usize` for `Send + Sync`).
    name_rec: usize,
    /// Transitional `(begin, end, cap)` mirror of `research_technologies` for screen readers.
    research_begin: usize,
    research_end: usize,
    research_cap: usize,
    /// Whether this class's media is currently loaded.
    pub is_media_loaded: bool,
    // ---- Pure-Rust owned fields ----
    /// Typed table id (`ClassId(mUnitType)`).
    pub id: ClassId,
    /// Owned list of research technology ids.
    research_technologies: Vec<i32>,
    /// Owned AI script name text.
    ai_script_name_text: String,
    /// Owned class name text.
    name_text: String,
    /// Typed related class ids (projectile, scaffolding, death, death spawn, packed, remains).
    pub related_ids: [Option<ClassId>; 6],
}

// Compile-time guarantees for transitional screen/view prefix offsets.
const _: () = {
    assert!(offset_of!(UnitClass, fields) == offset_of!(UnitClassHead, fields));
    assert!(offset_of!(UnitClass, links) == offset_of!(UnitClassHead, links));
    assert!(
        offset_of!(UnitClass, ai_script_name_rec)
            == offset_of!(UnitClassHead, links) + size_of::<EeUnitsUnitClassLinks>()
    );
    assert!(offset_of!(UnitClass, name_rec) == offset_of!(UnitClass, ai_script_name_rec) + size_of::<EeUStringObj>());
    assert!(offset_of!(UnitClass, research_begin) == offset_of!(UnitClass, name_rec) + size_of::<EeUStringObj>());
    assert!(offset_of!(UnitClass, is_media_loaded) == offset_of!(UnitClass, research_begin) + 3 * size_of::<usize>());
};

impl std::fmt::Debug for UnitClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnitClass")
            .field("id", &self.id)
            .field("name", &self.name_text)
            .field("is_media_loaded", &self.is_media_loaded)
            .finish_non_exhaustive()
    }
}

impl UnitClass {
    /// Byte offset of the transitional `mName` (`EeUStringObj`) field for screen code.
    pub const NAME_REC_OFFSET: usize = offset_of!(UnitClass, name_rec);

    /// Allocates a fresh zero-initialized `UnitClass` on the heap.
    pub fn new() -> Box<Self> {
        let ai_script_name_rec = ee_ustring_new() as usize;
        let name_rec = ee_ustring_new() as usize;
        Box::new(Self {
            _head_pad: [0; 2],
            fields: EeUnitsUnitClassFields::default(),
            links: EeUnitsUnitClassLinks::default(),
            ai_script_name_rec,
            name_rec,
            research_begin: 0,
            research_end: 0,
            research_cap: 0,
            is_media_loaded: false,
            id: ClassId::new(0),
            research_technologies: Vec::new(),
            ai_script_name_text: String::new(),
            name_text: String::new(),
            related_ids: [None; 6],
        })
    }

    /// Stable address of this `Box<UnitClass>` for transitional handle callers.
    pub fn as_handle(&self) -> u64 {
        std::ptr::from_ref(self) as usize as u64
    }

    /// Address of the transitional `mName` (`EeUStringObj`) field.
    #[inline]
    pub fn name_rec_addr(&self) -> usize {
        std::ptr::addr_of!(self.name_rec) as usize
    }

    /// Handle of `mProjectileClass` (0: none).
    #[inline]
    pub fn projectile_class_handle(&self) -> u64 {
        class_id_to_handle(self.links.mProjectileClass)
    }

    /// `GetEffects()[i]` (the class's i-th `EEGraphicEffect*`, `i < 29`; 0: none).
    #[inline]
    pub fn effect_handle(&self, i: usize) -> u64 {
        self.links.effect_member(i).raw() as u64
    }

    /// Typed class id (`ClassId`).
    pub fn id(&self) -> ClassId {
        self.id
    }

    /// Class name as UTF-8.
    pub fn name_str(&self) -> &str {
        &self.name_text
    }

    /// AI script name as UTF-8.
    pub fn ai_script_name_str(&self) -> &str {
        &self.ai_script_name_text
    }

    pub fn name_ustring(&self) -> *mut EeUString {
        std::ptr::with_exposed_provenance_mut(self.name_rec)
    }

    fn ai_script_name_ustring(&self) -> *mut EeUString {
        std::ptr::with_exposed_provenance_mut(self.ai_script_name_rec)
    }

    fn assign_owned_ustring(&mut self, is_name: bool, raw: &[u8]) {
        let len = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let ptr = if is_name { self.name_ustring() } else { self.ai_script_name_ustring() };
        // SAFETY: `self.name_rec` and `self.ai_script_name_rec` are allocated by `ee_ustring_new()` in
        // `UnitClass::new()` and exclusively owned by `self` until `Drop`.
        unsafe { &mut *ptr }.assign_bytes(&raw[..len]);
        let text = String::from_utf8_lossy(&raw[..len]).into_owned();
        if is_name {
            self.name_text = text;
        } else {
            self.ai_script_name_text = text;
        }
    }

    /// Sets `mName` and `name_text` from a NUL-terminated or fixed-length byte buffer.
    pub fn set_name_bytes(&mut self, raw: &[u8]) {
        self.assign_owned_ustring(true, raw);
    }

    /// Sets `mAIScriptName` and `ai_script_name_text` from a NUL-terminated or fixed-length byte buffer.
    pub fn set_ai_script_name_bytes(&mut self, raw: &[u8]) {
        self.assign_owned_ustring(false, raw);
    }

    /// Length of `mAIScriptName`.
    pub fn ai_script_name_len(&self) -> usize {
        self.ai_script_name_text.len()
    }

    /// Research technology ids for this class.
    pub fn research_technologies(&self) -> &[i32] {
        &self.research_technologies
    }

    /// Resizes `research_technologies` and keeps the transitional `(begin, end, cap)` mirror in sync.
    pub fn resize_research(&mut self, new_len: usize) {
        self.research_technologies.resize(new_len, 0);
        self.sync_research_mirror();
    }

    /// Sets `research_technologies[index] = tech`.
    pub fn set_research(&mut self, index: usize, tech: i32) {
        if let Some(slot) = self.research_technologies.get_mut(index) {
            *slot = tech;
        }
    }

    fn sync_research_mirror(&mut self) {
        let len = self.research_technologies.len();
        let cap = self.research_technologies.capacity();
        if cap == 0 {
            self.research_begin = 0;
            self.research_end = 0;
            self.research_cap = 0;
        } else {
            let ptr = self.research_technologies.as_ptr() as usize;
            let stride = size_of::<i32>();
            self.research_begin = ptr;
            self.research_end = ptr + len * stride;
            self.research_cap = ptr + cap * stride;
        }
    }

    /// Sets related class slot `k` (0..6) to `target_id`.
    pub fn set_related(&mut self, k: usize, target_id: Option<ClassId>) {
        if k < 6 {
            self.related_ids[k] = target_id;
            *self.links.related_slot(k) = target_id;
        }
    }

    /// Clears related class slot `k` (0..6).
    pub fn clear_related(&mut self, k: usize) {
        self.set_related(k, None);
    }

    /// Releases the class's referenced graphic effects and clears AI script and related links.
    pub fn release_effects_and_links(&mut self) {
        for i in 0..EE_UNIT_CLASS_EFFECTS {
            let slot = self.links.effect_slot(i);
            let eff = *slot;
            if !eff.is_null() {
                // SAFETY: each effect pointer was referenced during class construction.
                unsafe { ee_base::util::refcount::release(eff.as_ptr().cast()) };
                *slot = GraphicEffectHandle::NONE;
            }
        }
        self.links.mAIScript = AiScriptHandle::NONE;
        for k in 0..6 {
            self.clear_related(k);
        }
    }
}

impl Drop for UnitClass {
    fn drop(&mut self) {
        // SAFETY: both handles were created with `ee_ustring_new` and are owned by `self`.
        unsafe {
            if self.name_rec != 0 {
                ee_ustring_delete(self.name_ustring());
                self.name_rec = 0;
            }
            if self.ai_script_name_rec != 0 {
                ee_ustring_delete(self.ai_script_name_ustring());
                self.ai_script_name_rec = 0;
            }
        }
    }
}

/// Owned table of all unit classes in [`World`](crate::world::World), indexed by [`ClassId`].
#[derive(Default, Debug)]
pub struct UnitClassTable {
    slots: Vec<Option<Box<UnitClass>>>,
    /// O(1) reverse map from stable `Box<UnitClass>` handle (`u64`) to its registered [`ClassId`].
    handle_to_id: std::collections::HashMap<u64, ClassId>,
    /// Newly allocated classes awaiting `register` during `CreateUnitClasses` (boxed for address stability).
    #[allow(clippy::vec_box)]
    pending: Vec<Box<UnitClass>>,
    /// Registered class ids sorted by name (`EEUnitClass::sUnitTypes`).
    sorted_types: Vec<ClassId>,
}

impl UnitClassTable {
    /// Creates an empty unit-class table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets the table to `slot_count` empty slots (`gUnitClassTable.assign(n, NULL)`).
    pub fn assign_slots(&mut self, slot_count: usize) {
        self.clear();
        self.slots.resize_with(slot_count, || None);
    }

    /// Allocates a new `UnitClass` in `pending` and returns its stable handle (`u64`).
    pub fn alloc_pending(&mut self) -> u64 {
        let cls = UnitClass::new();
        let handle = cls.as_handle();
        self.pending.push(cls);
        handle
    }

    /// Registers a class (previously allocated via [`alloc_pending`]) into slot `id`, or
    /// releases slot `id` when `handle == 0`.
    pub fn set_slot(&mut self, id: ClassId, handle: u64) {
        let idx = id.index();
        if idx >= self.slots.len() {
            return;
        }
        if handle == 0 {
            if let Some(mut old) = self.slots[idx].take() {
                self.handle_to_id.remove(&old.as_handle());
                old.release_effects_and_links();
            }
            return;
        }
        if let Some(pos) = self.pending.iter().position(|c| c.as_handle() == handle) {
            let mut cls = self.pending.swap_remove(pos);
            cls.id = id;
            let addr = cls.as_handle() as usize;
            if let Some(mut old) = self.slots[idx].replace(cls) {
                self.handle_to_id.remove(&old.as_handle());
                old.release_effects_and_links();
            }
            self.handle_to_id.insert(addr as u64, id);
        }
    }

    /// Inserts an already-built `Box<UnitClass>` directly at `id` (growing the table if needed).
    pub fn insert(&mut self, id: ClassId, mut cls: Box<UnitClass>) -> u64 {
        let idx = id.index();
        if idx >= self.slots.len() {
            self.slots.resize_with(idx + 1, || None);
        }
        cls.id = id;
        let handle = cls.as_handle();
        if let Some(old) = self.slots[idx].replace(cls) {
            self.handle_to_id.remove(&old.as_handle());
        }
        self.handle_to_id.insert(handle, id);
        handle
    }

    /// Number of slots in the table (`EEUnitClassCount()`).
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether the table has no slots.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Looks up a class by [`ClassId`].
    pub fn get(&self, id: ClassId) -> Option<&UnitClass> {
        self.slots.get(id.index()).and_then(|s| s.as_deref())
    }

    /// Returns the transitional `u64` handle at `index`, or `None` if empty or out of bounds.
    pub fn handle_at(&self, index: usize) -> Option<u64> {
        self.slots.get(index).and_then(|s| s.as_deref()).map(UnitClass::as_handle)
    }

    /// Mutably looks up a class by [`ClassId`].
    pub fn get_mut(&mut self, id: ClassId) -> Option<&mut UnitClass> {
        self.slots.get_mut(id.index()).and_then(|s| s.as_deref_mut())
    }

    /// Looks up a class by its stable handle (`u64`) in O(1).
    pub fn by_handle(&self, handle: u64) -> Option<&UnitClass> {
        let id = self.id_of_handle(handle)?;
        self.get(id)
    }

    /// Mutably looks up a class (registered or pending) by its stable handle (`u64`).
    pub fn by_handle_mut(&mut self, handle: u64) -> Option<&mut UnitClass> {
        if handle == 0 {
            return None;
        }
        if let Some(id) = self.id_of_handle(handle) {
            return self.get_mut(id);
        }
        self.pending.iter_mut().map(Box::as_mut).find(|c| c.as_handle() == handle)
    }

    /// Looks up the [`ClassId`] of a registered class by its stable handle (`u64`) in O(1).
    pub fn id_of_handle(&self, handle: u64) -> Option<ClassId> {
        if handle == 0 {
            return None;
        }
        self.handle_to_id.get(&handle).copied()
    }

    /// Iterates over every occupied `(ClassId, &UnitClass)` slot in index order.
    pub fn iter(&self) -> impl Iterator<Item = (ClassId, &UnitClass)> {
        self.slots.iter().enumerate().filter_map(|(i, slot)| slot.as_deref().map(|c| (ClassId::new(i as u16), c)))
    }

    /// Appends `id` to the registered-types list (`sUnitTypes.push_back`).
    pub fn push_sorted_type(&mut self, id: ClassId) {
        self.sorted_types.push(id);
    }

    /// Sorts `sorted_types` by `name(id)` in MSVC sort order (`std::sort(sUnitTypes, EEUnitClassNameLess())`).
    pub fn sort_types(&mut self, name: impl Fn(ClassId) -> Vec<u8>) {
        crate::units::msvc_sort::sort_by(&mut self.sorted_types, |a, b| name(*a) < name(*b));
    }

    /// Sorts `sorted_types` by each class's localized resource name (`mNameStringID`) in MSVC sort order.
    pub fn sort_types_by_resource_name(&mut self) {
        let slots = &self.slots;
        crate::units::msvc_sort::sort_by(&mut self.sorted_types, |a, b| {
            let name = |id: ClassId| {
                let sid = slots.get(id.index()).and_then(|s| s.as_deref()).map_or(0, |c| c.fields.mNameStringID);
                ee_base::util::strings::resource_string(sid as u16).unwrap_or("").as_bytes().to_vec()
            };
            name(*a) < name(*b)
        });
    }

    /// Registered class ids in sorted order.
    pub fn sorted_types(&self) -> &[ClassId] {
        &self.sorted_types
    }

    /// Releases every class's graphic effects and drops all classes, clearing the table.
    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            if let Some(mut cls) = slot.take() {
                cls.release_effects_and_links();
            }
        }
        self.slots.clear();
        self.handle_to_id.clear();
        for mut cls in self.pending.drain(..) {
            cls.release_effects_and_links();
        }
        self.sorted_types.clear();
    }
}

/// Transitional reader: number of slots in the active unit-class table (`EEUnitClassCount()`).
pub fn class_table_len() -> usize {
    crate::world::game_hooks::with_world(|w| w.unit_classes().len())
}

/// Transitional reader: handle at `index` in the active unit-class table (`None` if empty or out of bounds).
pub fn class_handle_at(index: usize) -> Option<u64> {
    crate::world::game_hooks::with_world(|w| w.unit_classes().handle_at(index))
}

/// Transitional reader: resolves an `Option<ClassId>` to its class handle (`0` if `None` or absent).
#[inline]
pub fn class_id_to_handle(id: Option<ClassId>) -> u64 {
    id.and_then(|c| class_handle_at(c.index())).unwrap_or(0)
}

/// Transitional reader: looks up the [`ClassId`] of a registered class handle (`0` -> `None`).
pub fn class_id_of_handle(handle: u64) -> Option<ClassId> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| w.unit_classes().id_of_handle(handle))
}

/// TEST ONLY: installs `classes` (slot `i` = `classes[i]`) as the World's unit-class table, through the World lock as
/// the game's own `CreateUnitClasses` does, until the guard drops (the table is cleared then). Returns the guard and
/// each slot's handle (0 for an empty slot).
#[cfg(test)]
pub fn install_test_classes(classes: Vec<Option<Box<UnitClass>>>) -> (TestClassTable, Vec<u64>) {
    (TestClassTable(()), set_test_classes(classes))
}

/// The World's unit-class table set to `classes` (each slot's handle back).
#[cfg(test)]
fn set_test_classes(classes: Vec<Option<Box<UnitClass>>>) -> Vec<u64> {
    crate::world::game_hooks::with_world_mut(|w| {
        let table = w.unit_classes_mut();
        table.clear();
        classes.into_iter().enumerate().map(|(i, c)| c.map_or(0, |c| table.insert(ClassId::new(i as u16), c))).collect()
    })
}

/// Clears the World's unit-class table on drop (see [`install_test_classes`]).
#[cfg(test)]
pub struct TestClassTable(());

#[cfg(test)]
impl Drop for TestClassTable {
    fn drop(&mut self) {
        set_test_classes(Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_class_table_insert_lookup_and_clear() {
        let mut table = UnitClassTable::new();
        table.assign_slots(10);
        assert_eq!(table.len(), 10);
        assert!(table.get(ClassId::new(3)).is_none());

        let h = table.alloc_pending();
        table.set_slot(ClassId::new(3), h);
        let cls = table.get(ClassId::new(3)).expect("registered class");
        assert_eq!(cls.id(), ClassId::new(3));
        assert_eq!(cls.as_handle(), h);
        assert_eq!(table.handle_at(3), Some(h));
        assert_eq!(table.handle_at(4), None);
        assert_eq!(table.id_of_handle(h), Some(ClassId::new(3)));

        table.get_mut(ClassId::new(3)).unwrap().resize_research(2);
        table.get_mut(ClassId::new(3)).unwrap().set_research(0, 101);
        table.get_mut(ClassId::new(3)).unwrap().set_research(1, 202);
        assert_eq!(table.get(ClassId::new(3)).unwrap().research_technologies(), &[101, 202]);

        table.set_slot(ClassId::new(3), 0);
        assert!(table.get(ClassId::new(3)).is_none());
        assert_eq!(table.handle_at(3), None);
        assert_eq!(table.id_of_handle(h), None);

        table.clear();
        assert!(table.is_empty());
        assert_eq!(table.len(), 0);
    }
}
