//! The graphic effects' tables (EEGraphicEffect.cpp 0xd6bed..0xd72c1; the graphics + LLE cluster's third round):
//! the effects by table index (`sEffects`), every loaded graphic object filed under its kind (`sMediaByKind`, 0x48
//! kinds: the kind-only effects draw one), the ids of the effects used before their graphic was loaded (`sIDs`,
//! the media dump's), and the effects' `Load` / `Unload` (a use counted, the graphic or every graphic of the kind
//! loaded, then the three follow-on effects).
//!
//! Active table rows are distinct from the lifetime of a graphic effect.
//! Units and running effects retain references after an unload. Their final
//! release removes the record. Never hold the table lock over a media call.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, RwLock};

use ee_data::tables::EeDataGraphicEffectFields;

/// The kinds a graphic object is filed under (`sMediaByKind[0x48]`).
pub const EE_GFX_GEFFECT_KINDS: usize = 0x48;

/// Graphic objects are owned by the game. A missing count denotes a stale object.
pub struct EeGfxGeffectHost {
    pub media_count: fn(usize) -> Option<u32>,
    pub media_load: fn(usize),
    pub media_unload: fn(usize),
}

/// An effect stays at one address from table publication to last release.
/// Integer links are non-owning. Readers resolve them against the live records.
#[repr(C)]
pub struct GraphicEffectRecord {
    // UReferenceCounter prefix, shared with the game and simulation.
    ref_kind: usize,
    references: AtomicU32,
    pub media_kind: usize,
    pub fields: EeDataGraphicEffectFields,
    pub object: usize,
    pub linked: [usize; 3],
    loads: AtomicI32,
}

/// A decoded row, before resolving forward references.
pub struct EffectRow {
    pub fields: EeDataGraphicEffectFields,
    pub object: usize,
    pub linked: [u32; 3],
}

impl GraphicEffectRecord {
    fn new(row: &EffectRow, ref_kind: usize, media_kind: usize) -> Self {
        Self {
            ref_kind,
            references: AtomicU32::new(1),
            media_kind,
            fields: row.fields,
            object: row.object,
            linked: [0; 3],
            loads: AtomicI32::new(0),
        }
    }
}

/// A record can outlive its database row. Always copy the requested fields
/// while the registry holds the record alive.
pub(super) fn read_effect<T>(handle: usize, read: impl FnOnce(&GraphicEffectRecord) -> T) -> Option<T> {
    let effects = EFFECTS.read().unwrap();
    effects.records.get(&handle).map(|record| read(record))
}

pub(super) fn set_kind(handle: usize, kind: i32) {
    if let Some(record) = EFFECTS.write().unwrap().records.get_mut(&handle) {
        record.fields.mKind = kind;
    }
}

/// Test records share the production lookup path without taking over the
/// process-wide database rows used by other tests.
#[cfg(test)]
pub(crate) struct TestEffect(pub usize);

#[cfg(test)]
impl TestEffect {
    pub(crate) fn new(fields: EeDataGraphicEffectFields, object: usize) -> Self {
        let mut owner = Box::new(GraphicEffectRecord::new(&EffectRow { fields, object, linked: [0; 3] }, 11, 3));
        let handle = std::ptr::from_mut(owner.as_mut()) as usize;
        EFFECTS.write().unwrap().records.insert(handle, owner);
        Self(handle)
    }
}

#[cfg(test)]
impl Drop for TestEffect {
    fn drop(&mut self) {
        release_effect(self.0);
    }
}

struct Effects {
    rows: Vec<usize>,
    records: BTreeMap<usize, Box<GraphicEffectRecord>>,
}

static EFFECTS: RwLock<Effects> = RwLock::new(Effects { rows: Vec::new(), records: BTreeMap::new() });
static BY_KIND: RwLock<Vec<Vec<usize>>> = RwLock::new(Vec::new());
static IDS: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

// ---- the tables (no C++ object)

/// The kinds' lists, filed in media table order: each graphic of a kind below 0x48 (`kinds[i]`: None for an empty
/// slot of the media table).
pub fn file_by_kind(media: &[(usize, Option<u32>)]) -> Vec<Vec<usize>> {
    let mut by_kind = vec![Vec::new(); EE_GFX_GEFFECT_KINDS];
    for &(m, kind) in media {
        if let Some(k) = kind.filter(|&k| (k as usize) < EE_GFX_GEFFECT_KINDS) {
            by_kind[k as usize].push(m);
        }
    }
    by_kind
}

fn kind_list(kind: i32) -> Vec<usize> {
    let by_kind = BY_KIND.read().unwrap();
    usize::try_from(kind).ok().and_then(|k| by_kind.get(k)).cloned().unwrap_or_default()
}

/// Resolve links before publishing the table. Release each table-owned
/// reference exactly once, outside the lock so its finalizer can re-enter.
pub fn replace_effects(rows: Vec<Option<EffectRow>>, ref_kind: usize, media_kind: usize, release: impl FnMut(usize)) {
    let mut records: Vec<_> = rows
        .iter()
        .map(|row| row.as_ref().map(|row| Box::new(GraphicEffectRecord::new(row, ref_kind, media_kind))))
        .collect();
    let handles: Vec<_> =
        records.iter_mut().map(|record| record.as_deref_mut().map_or(0, |r| std::ptr::from_mut(r) as usize)).collect();
    for (record, row) in records.iter_mut().zip(rows) {
        if let (Some(record), Some(row)) = (record, row) {
            record.linked = row.linked.map(|index| handles.get(index as usize).copied().unwrap_or(0));
        }
    }
    let mut effects = EFFECTS.write().unwrap();
    for (&handle, record) in handles.iter().zip(records) {
        if let Some(record) = record {
            effects.records.insert(handle, record);
        }
    }
    let old = std::mem::replace(&mut effects.rows, handles);
    drop(effects);
    retire(old, release);
}

/// Detach the current rows before releasing their table references.
pub fn clear_effects(release: impl FnMut(usize)) {
    let old = std::mem::take(&mut EFFECTS.write().unwrap().rows);
    retire(old, release);
}

fn retire(rows: Vec<usize>, release: impl FnMut(usize)) {
    rows.into_iter().filter(|&handle| handle != 0).for_each(release);
}

/// The final UReferenceCounter release owns removal, including records
/// retained by a unit after the original table was detached.
pub fn release_effect(handle: usize) {
    EFFECTS.write().unwrap().records.remove(&handle);
}

/// Process one record at a time. Copy the three links before entering the
/// loader, which may itself access the table.
fn visit(handle: usize, loading: bool, on_demand: bool, host: &EeGfxGeffectHost) {
    let (object, kind, id, linked) = {
        let effects = EFFECTS.read().unwrap();
        let Some(record) = effects.records.get(&handle) else { return };
        record.loads.fetch_add(if loading { 1 } else { -1 }, Ordering::Relaxed);
        (record.object, record.fields.mKind, record.fields.mID, record.linked)
    };
    let apply = if loading { host.media_load } else { host.media_unload };
    if object != 0 {
        if on_demand && (host.media_count)(object) == Some(0) {
            IDS.lock().unwrap().insert(id);
        }
        apply(object);
    } else {
        for object in kind_list(kind) {
            apply(object);
        }
    }
    for next in linked {
        if next != 0 {
            visit(next, loading, on_demand, host);
        }
    }
}

/// `EEGraphicEffect::Get(index)`: NULL past the end.
pub fn ee_gfx_geffect_get(index: u32) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(EFFECTS.read().unwrap().rows.get(index as usize).copied().unwrap_or(0))
}

pub fn geffect_fields(index: u32) -> Option<EeDataGraphicEffectFields> {
    let effects = EFFECTS.read().unwrap();
    effects.records.get(effects.rows.get(index as usize)?).map(|record| record.fields)
}

/// Simulation lookups are limited to active rows, even if a caller retains a reference.
pub fn geffect_fields_by_handle(handle: u64) -> Option<EeDataGraphicEffectFields> {
    let effects = EFFECTS.read().unwrap();
    let handle = handle as usize;
    if !effects.rows.contains(&handle) {
        return None;
    }
    effects.records.get(&handle).map(|record| record.fields)
}

/// `EEGraphicEffect::GetCount()`.
pub fn ee_gfx_geffect_count() -> u32 {
    EFFECTS.read().unwrap().rows.len() as u32
}

/// The effect's table index (the captures' `std::find`): the count when it is not in the table.
pub fn ee_gfx_geffect_index_of(effect: *const c_void) -> u32 {
    let effects = EFFECTS.read().unwrap();
    effects.rows.iter().position(|&e| e == effect as usize).unwrap_or(effects.rows.len()) as u32
}

/// `SortMediaByKind`: every graphic object of the media table (`EEGraphicObject*`s, NULL for none) filed
/// under its kind, after those filed before.
pub fn ee_gfx_geffect_sort_media(media: &[(usize, Option<u32>)]) {
    let filed = file_by_kind(media);
    let mut by_kind = BY_KIND.write().unwrap();
    by_kind.resize(EE_GFX_GEFFECT_KINDS, Vec::new());
    for (k, list) in filed.into_iter().enumerate() {
        by_kind[k].extend(list);
    }
}

/// The number of graphics filed under `kind` (`sMediaByKind[kind].size()`; 0 for a kind out of range).
pub fn ee_gfx_geffect_kind_count(kind: i32) -> u32 {
    kind_list(kind).len() as u32
}

/// The graphic `index` of `kind` (`GetMedia`'s random pick; NULL out of range).
pub fn ee_gfx_geffect_kind_at(kind: i32, index: i32) -> *mut c_void {
    let list = kind_list(kind);
    std::ptr::with_exposed_provenance_mut(usize::try_from(index).ok().and_then(|i| list.get(i)).copied().unwrap_or(0))
}

/// `Load(on_demand)` (0xd7100): a use counted (`mNumLoads`), the graphic loaded (recording the effect when used on
/// demand before its graphic was) or every graphic of its kind, then the three follow-on effects.
pub fn ee_gfx_geffect_load(effect: usize, on_demand: bool, host: &EeGfxGeffectHost) {
    visit(effect, true, on_demand, host);
}

/// Unload the same objects in the same order as load.
pub fn ee_gfx_geffect_unload(effect: usize, host: &EeGfxGeffectHost) {
    visit(effect, false, false, host);
}

/// The recorded ids in order (`DumpIDs`).
pub fn ee_gfx_geffect_ids() -> Vec<u32> {
    IDS.lock().unwrap().iter().copied().collect()
}

#[cfg(test)]
#[path = "geffect_table_tests.rs"]
mod tests;
