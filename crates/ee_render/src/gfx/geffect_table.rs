//! The graphic effects' tables (EEGraphicEffect.cpp 0xd6bed..0xd72c1; the graphics + LLE cluster's third round):
//! the effects by table index (`sEffects`), every loaded graphic object filed under its kind (`sMediaByKind`, 0x48
//! kinds: the kind-only effects draw one), the ids of the effects used before their graphic was loaded (`sIDs`,
//! the media dump's), and the effects' `Load` / `Unload` (a use counted, the graphic or every graphic of the kind
//! loaded, then the three follow-on effects).
//!
//! The effects and graphic objects stay C++ objects (their members read through the registered layout,
//! effect_reads.rs); their media loads are the `EEMedia` virtuals, asked of [`EeGfxGeffectHost`]. No lock is held
//! across a call into C++: each walk copies its list first.

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::sync::{Mutex, RwLock};

use ee_data::media::EeDataMediaUse;
use ee_data::tables::{EeDataGraphicEffectFields, EeDataGraphicObjectFields};

use crate::gfx::effect_reads::layout;

/// The kinds a graphic object is filed under (`sMediaByKind[0x48]`).
pub const EE_GFX_GEFFECT_KINDS: usize = 0x48;

/// The C++ calls of the loads: an `EEMedia*`'s virtual `LoadMedia` and `UnloadMedia`.
#[derive(Clone, Copy)]
pub struct EeGfxGeffectHost {
    pub media_load: fn(media: *mut c_void),
    pub media_unload: fn(media: *mut c_void),
}

static EFFECTS: RwLock<Vec<usize>> = RwLock::new(Vec::new());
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

// ---- the C++ objects

#[derive(Clone, Copy)]
struct Effect(usize);

impl Effect {
    fn fields(self) -> EeDataGraphicEffectFields {
        // SAFETY: a live effect's record base (the layout's)
        unsafe {
            std::ptr::read_unaligned(std::ptr::with_exposed_provenance::<EeDataGraphicEffectFields>(
                self.0 + layout().geffect_fields as usize,
            ))
        }
    }
    fn word(self, off: u64, i: usize) -> usize {
        // SAFETY: a live effect's pointer member
        unsafe {
            std::ptr::read_unaligned(std::ptr::with_exposed_provenance::<usize>(
                self.0 + off as usize + i * std::mem::size_of::<usize>(),
            ))
        }
    }
    fn object(self) -> usize {
        self.word(layout().geffect_object, 0)
    }
    fn linked(self) -> [usize; 3] {
        let l = layout();
        [self.word(l.geffect_linked, 0), self.word(l.geffect_linked, 1), self.word(l.geffect_linked, 2)]
    }
    fn count_load(self, delta: i32) {
        let at: *mut i32 = std::ptr::with_exposed_provenance_mut(self.0 + layout().geffect_num_loads as usize);
        // SAFETY: the effect's `mNumLoads`
        unsafe { std::ptr::write_unaligned(at, std::ptr::read_unaligned(at).wrapping_add(delta)) }
    }
}

/// A graphic object's `mMediaCount` (its `EeDataMediaUse` base).
pub fn media_count(object: usize) -> u32 {
    // SAFETY: a live graphic object's use count base
    unsafe {
        (&*std::ptr::with_exposed_provenance::<EeDataMediaUse>(object + layout().gobj_media_use as usize)).count()
    }
}

/// `RecordNotPreloaded` (0xd723c): the effect's id, when its graphic is not loaded yet.
fn record_not_preloaded(effect: Effect) {
    let object = effect.object();
    if object != 0 && media_count(object) == 0 {
        IDS.lock().unwrap().insert(effect.fields().mID);
    }
}

fn load(effect: Effect, on_demand: bool, host: &EeGfxGeffectHost) {
    effect.count_load(1);
    let object = effect.object();
    if object != 0 {
        if on_demand {
            record_not_preloaded(effect);
        }
        (host.media_load)(std::ptr::with_exposed_provenance_mut(object));
    } else {
        for m in kind_list(effect.fields().mKind) {
            (host.media_load)(std::ptr::with_exposed_provenance_mut(m));
        }
    }
    for linked in effect.linked() {
        if linked != 0 {
            load(Effect(linked), on_demand, host);
        }
    }
}

fn unload(effect: Effect, host: &EeGfxGeffectHost) {
    effect.count_load(-1);
    let object = effect.object();
    if object != 0 {
        (host.media_unload)(std::ptr::with_exposed_provenance_mut(object));
    } else {
        for m in kind_list(effect.fields().mKind) {
            (host.media_unload)(std::ptr::with_exposed_provenance_mut(m));
        }
    }
    for linked in effect.linked() {
        if linked != 0 {
            unload(Effect(linked), host);
        }
    }
}

// ---- the C interface (EEGraphicEffect.cpp, ee/EEGraphicEffect.h)

/// The table replaced by `effects` (`LoadTable`, after its links; empty: `UnloadTable`'s clear).
pub fn ee_gfx_geffect_table_set(effects: &[usize]) {
    *EFFECTS.write().unwrap() = effects.to_vec();
}

/// `EEGraphicEffect::Get(index)`: NULL past the end.
pub fn ee_gfx_geffect_get(index: u32) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(EFFECTS.read().unwrap().get(index as usize).copied().unwrap_or(0))
}

/// Copy of `EEGraphicEffect::Get(index)`'s fields record, or `None` past the end / null.
pub fn geffect_fields(index: u32) -> Option<EeDataGraphicEffectFields> {
    let ptr = EFFECTS.read().unwrap().get(index as usize).copied().unwrap_or(0);
    (ptr != 0).then(|| Effect(ptr).fields())
}

/// Copies the `EeDataGraphicEffectFields` of `handle` if `handle` is registered in the effects table.
pub fn geffect_fields_by_handle(handle: u64) -> Option<EeDataGraphicEffectFields> {
    let ptr = handle as usize;
    (ptr != 0 && EFFECTS.read().unwrap().contains(&ptr)).then(|| Effect(ptr).fields())
}

/// `EEGraphicEffect::GetCount()`.
pub fn ee_gfx_geffect_count() -> u32 {
    EFFECTS.read().unwrap().len() as u32
}

/// The effect's table index (the captures' `std::find`): the count when it is not in the table.
pub fn ee_gfx_geffect_index_of(effect: *const c_void) -> u32 {
    let effects = EFFECTS.read().unwrap();
    effects.iter().position(|&e| e == effect as usize).unwrap_or(effects.len()) as u32
}

/// `SortMediaByKind`: every graphic object of the media table (`EEGraphicObject*`s, NULL for none) filed
/// under its kind, after those filed before.
///
/// # Safety
/// Each non-null entry in `media` is a live graphic object of the registered layout.
pub unsafe fn ee_gfx_geffect_sort_media(media: &[*mut c_void]) {
    let l = layout();
    let entries: Vec<(usize, Option<u32>)> = media
        .iter()
        .map(|&m| {
            let m = m as usize;
            let kind = (m != 0).then(|| {
                // SAFETY: a live graphic object's record base
                unsafe {
                    std::ptr::read_unaligned(std::ptr::with_exposed_provenance::<EeDataGraphicObjectFields>(
                        m + l.gobj_fields as usize,
                    ))
                    .mKind
                }
            });
            (m, kind)
        })
        .collect();
    let filed = file_by_kind(&entries);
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
///
/// # Safety
/// `effect` is a live effect of the registered layout (its graphics and links live).
pub unsafe fn ee_gfx_geffect_load(effect: *mut c_void, on_demand: bool, host: &EeGfxGeffectHost) {
    load(Effect(effect as usize), on_demand, host);
}

/// `Unload()`: a use counted down, the graphic (or every graphic of the kind) unloaded, then the follow-on effects.
///
/// # Safety
/// As [`ee_gfx_geffect_load`].
pub unsafe fn ee_gfx_geffect_unload(effect: *mut c_void, host: &EeGfxGeffectHost) {
    unload(Effect(effect as usize), host);
}

/// The recorded ids in order (`DumpIDs`).
pub fn ee_gfx_geffect_ids() -> Vec<u32> {
    IDS.lock().unwrap().iter().copied().collect()
}

#[cfg(test)]
#[path = "geffect_table_tests.rs"]
mod tests;
