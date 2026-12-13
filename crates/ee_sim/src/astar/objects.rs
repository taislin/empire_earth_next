//! The continent manager's objects (areas, path sectors and sub sectors) owned by [`AreaTable`]
//! (`Arena<AreaId, Area>` inside [`World`](crate::world::World); Phase 3 WP-C).
//!
//! Each entry owns a heap-allocated record whose stable address serves as the transitional `u64`
//! handle for unmigrated callers (including `cp/herd.rs` and `cp/town.rs`, which share
//! [`EeAStarAreaObj`] as their base). Allocation order is tracked by [`AreaId`] slot index so
//! continent passes (`assign_kind_ids`, H2) are independent of heap addresses.

use std::collections::BTreeMap;
use std::mem::offset_of;

use crate::arena::Arena;
use crate::astar::area::EeAStarAreaRecord;
use crate::astar::area_kinds::{
    EeAStarChokeRecord, EeAStarForestRecord, EeAStarHillRecord, EeAStarPathAreaRecord, EeAStarRectRecord,
};
use crate::astar::cm::EeAStarCmTable;
use crate::astar::cm_io::EeAStarCmLayout;
use crate::astar::continent::EeAStarContinentRecord;
use crate::astar::ffi::EeSparseArray;
use crate::astar::sector_rec::{EeAStarSectorRecord, EeAStarSubSectorRecord};
use crate::cp::herd::{EeCpHerdObj, EeHerdFields};
use crate::cp::town::{EeCpTownObj, EeTownFields};
use crate::ids::AreaId;

/// Kind of area stored in [`AreaTable`]: the 8 continent-manager object tables plus CP herds and towns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaKind {
    Cm(EeAStarCmTable),
    Herd,
    Town,
}

/// `EEAIArea`: the record, then `mTiles` (`U2DSparseArrayPointContainer`).
#[repr(C)]
#[derive(Default)]
pub struct EeAStarAreaObj {
    pub area: EeAStarAreaRecord,
    pub tiles: EeSparseArray,
}

/// `EEAIContinent`.
#[repr(C)]
pub struct EeAStarContinentObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarContinentRecord,
}

/// `EEAIPathArea`.
#[repr(C)]
pub struct EeAStarPathAreaObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarPathAreaRecord,
}

/// `EEAIForest`.
#[repr(C)]
pub struct EeAStarForestObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarForestRecord,
}

/// `EEAIHill`.
#[repr(C)]
pub struct EeAStarHillObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarHillRecord,
}

/// `EEAIChokePoint`.
#[repr(C)]
pub struct EeAStarChokeObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarChokeRecord,
}

/// `EEAIRectangleArea`.
#[repr(C)]
pub struct EeAStarRectObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarRectRecord,
}

/// `EEAIPathSector`.
#[repr(C)]
pub struct EeAStarSectorObj {
    pub rec: EeAStarSectorRecord,
}

/// `EEAIPathSubSector`: the record, then `mTiles`.
#[repr(C)]
pub struct EeAStarSubSectorObj {
    pub rec: EeAStarSubSectorRecord,
    pub tiles: EeSparseArray,
}

/// Where each record is in its object (`cm_io.rs` reads the objects through it).
pub const LAYOUT: EeAStarCmLayout = EeAStarCmLayout {
    area_record: offset_of!(EeAStarAreaObj, area),
    area_tiles: offset_of!(EeAStarAreaObj, tiles),
    continent: offset_of!(EeAStarContinentObj, rec),
    path_area: offset_of!(EeAStarPathAreaObj, rec),
    forest: offset_of!(EeAStarForestObj, rec),
    hill: offset_of!(EeAStarHillObj, rec),
    choke: offset_of!(EeAStarChokeObj, rec),
    rect: offset_of!(EeAStarRectObj, rec),
    sector: offset_of!(EeAStarSectorObj, rec),
    sub_sector: offset_of!(EeAStarSubSectorObj, rec),
    sub_tiles: offset_of!(EeAStarSubSectorObj, tiles),
};

enum AreaPayload {
    Continent(Box<EeAStarContinentObj>),
    PathArea(Box<EeAStarPathAreaObj>),
    Forest(Box<EeAStarForestObj>),
    Hill(Box<EeAStarHillObj>),
    Choke(Box<EeAStarChokeObj>),
    Rect(Box<EeAStarRectObj>),
    Sector(Box<EeAStarSectorObj>),
    SubSector(Box<EeAStarSubSectorObj>),
}

impl AreaPayload {
    fn kind(&self) -> EeAStarCmTable {
        match self {
            Self::Continent(_) => EeAStarCmTable::Continents,
            Self::PathArea(_) => EeAStarCmTable::PathAreas,
            Self::Forest(_) => EeAStarCmTable::Forests,
            Self::Hill(_) => EeAStarCmTable::Hills,
            Self::Choke(_) => EeAStarCmTable::ChokePoints,
            Self::Rect(_) => EeAStarCmTable::RectangleAreas,
            Self::Sector(_) => EeAStarCmTable::PathSectors,
            Self::SubSector(_) => EeAStarCmTable::PathSubSectors,
        }
    }

    fn expose_mut_addr(&mut self) -> usize {
        match self {
            Self::Continent(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::PathArea(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::Forest(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::Hill(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::Choke(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::Rect(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::Sector(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
            Self::SubSector(b) => std::ptr::from_mut(b.as_mut()).expose_provenance(),
        }
    }

    fn area_base(&self) -> Option<&EeAStarAreaObj> {
        match self {
            Self::Continent(b) => Some(&b.base),
            Self::PathArea(b) => Some(&b.base),
            Self::Forest(b) => Some(&b.base),
            Self::Hill(b) => Some(&b.base),
            Self::Choke(b) => Some(&b.base),
            Self::Rect(b) => Some(&b.base),
            Self::Sector(_) | Self::SubSector(_) => None,
        }
    }

    fn area_base_mut(&mut self) -> Option<&mut EeAStarAreaObj> {
        match self {
            Self::Continent(b) => Some(&mut b.base),
            Self::PathArea(b) => Some(&mut b.base),
            Self::Forest(b) => Some(&mut b.base),
            Self::Hill(b) => Some(&mut b.base),
            Self::Choke(b) => Some(&mut b.base),
            Self::Rect(b) => Some(&mut b.base),
            Self::Sector(_) | Self::SubSector(_) => None,
        }
    }
}

/// An owned continent-manager area, sector, or sub-sector stored in [`AreaTable`].
pub struct Area {
    payload: AreaPayload,
    handle: u64,
}

impl std::fmt::Debug for Area {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Area").field("kind", &self.kind()).field("handle", &self.handle).finish()
    }
}

impl Area {
    /// Allocates a new area object of table `table`'s kind.
    pub fn new(table: EeAStarCmTable) -> Self {
        use EeAStarCmTable as T;
        let mut payload = match table {
            T::Continents => AreaPayload::Continent(Box::new(EeAStarContinentObj {
                base: EeAStarAreaObj::default(),
                rec: EeAStarContinentRecord::new(),
            })),
            T::PathAreas => AreaPayload::PathArea(Box::new(EeAStarPathAreaObj {
                base: EeAStarAreaObj::default(),
                rec: EeAStarPathAreaRecord::new(),
            })),
            T::Forests => AreaPayload::Forest(Box::new(EeAStarForestObj {
                base: EeAStarAreaObj::default(),
                rec: EeAStarForestRecord::default(),
            })),
            T::Hills => AreaPayload::Hill(Box::new(EeAStarHillObj {
                base: EeAStarAreaObj::default(),
                rec: EeAStarHillRecord::default(),
            })),
            T::ChokePoints => AreaPayload::Choke(Box::new(EeAStarChokeObj {
                base: EeAStarAreaObj::default(),
                rec: EeAStarChokeRecord::new(),
            })),
            T::RectangleAreas => AreaPayload::Rect(Box::new(EeAStarRectObj {
                base: EeAStarAreaObj::default(),
                rec: EeAStarRectRecord::default(),
            })),
            T::PathSectors => AreaPayload::Sector(Box::new(EeAStarSectorObj { rec: EeAStarSectorRecord::new() })),
            T::PathSubSectors => AreaPayload::SubSector(Box::new(EeAStarSubSectorObj {
                rec: EeAStarSubSectorRecord::new(),
                tiles: EeSparseArray::default(),
            })),
        };
        let handle = payload.expose_mut_addr() as u64;
        Self { payload, handle }
    }

    /// Table kind of this area.
    #[inline]
    pub fn kind(&self) -> EeAStarCmTable {
        self.payload.kind()
    }

    /// Stable heap address of this area's boxed payload (for transitional `u64` handle callers).
    #[inline]
    pub fn as_handle(&self) -> u64 {
        self.handle
    }

    /// If this is a `PathSectors` entry, drains and returns its owned sub-sector handles.
    fn take_sub_sector_handles(&mut self) -> Vec<u64> {
        let AreaPayload::Sector(o) = &mut self.payload else {
            return Vec::new();
        };
        std::mem::take(&mut o.rec.lists.sub_sectors).into_iter().map(|s| s.sub).collect()
    }
}

/// Owned arena of continent-manager areas (`Arena<AreaId, Area>`), plus CP herds,
/// stored in [`World`](crate::world::World).
///
/// Herds use a separate arena so continent-manager `AreaId` slot ordering (H2) is
/// completely unaffected by herd allocation and deallocation. CP towns are stored in
/// [`TownTable`] alongside [`AreaTable`] on [`World`](crate::world::World).
#[derive(Default)]
pub struct AreaTable {
    arena: Arena<AreaId, Area>,
    by_handle: BTreeMap<u64, AreaId>,
    herds: Arena<AreaId, Box<EeCpHerdObj>>,
    herd_by_handle: BTreeMap<u64, AreaId>,
}

impl std::fmt::Debug for AreaTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AreaTable").field("areas", &self.arena.len()).field("herds", &self.herds.len()).finish()
    }
}

/// Owned arena of CP towns (`EeCpTownObj`), stored in [`World`](crate::world::World).
#[derive(Default)]
pub struct TownTable {
    towns: Arena<AreaId, Box<EeCpTownObj>>,
    town_by_handle: BTreeMap<u64, AreaId>,
}

impl std::fmt::Debug for TownTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TownTable").field("towns", &self.towns.len()).finish()
    }
}

impl TownTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn alloc_town(&mut self, player: u64) -> (AreaId, u64) {
        let town = EeTownFields {
            mPlayer: crate::units::player_objects::HumanPlayerHandle::from_raw(player as usize),
            ..EeTownFields::default()
        };
        let mut obj = Box::new(EeCpTownObj { area: EeAStarAreaObj::default(), town });
        let handle = std::ptr::from_mut(obj.as_mut()).expose_provenance() as u64;
        let id = self.towns.insert(obj);
        self.town_by_handle.insert(handle, id);
        (id, handle)
    }

    pub fn remove_town(&mut self, handle: u64) -> Option<Box<EeCpTownObj>> {
        let id = self.town_by_handle.remove(&handle)?;
        self.towns.remove(id)
    }

    pub fn contains(&self, handle: u64) -> bool {
        self.town_by_handle.contains_key(&handle)
    }

    pub fn get(&self, handle: u64) -> Option<&EeCpTownObj> {
        let id = *self.town_by_handle.get(&handle)?;
        self.towns.get(id).map(Box::as_ref)
    }

    pub fn get_mut(&mut self, handle: u64) -> Option<&mut EeCpTownObj> {
        let id = *self.town_by_handle.get(&handle)?;
        self.towns.get_mut(id).map(Box::as_mut)
    }
}

impl AreaTable {
    /// Creates an empty area table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a new area of table `table`'s kind, returning its generational [`AreaId`] and handle.
    pub fn alloc(&mut self, table: EeAStarCmTable) -> (AreaId, u64) {
        let area = Area::new(table);
        let handle = area.as_handle();
        let id = self.arena.insert(area);
        self.by_handle.insert(handle, id);
        (id, handle)
    }

    /// Frees the area with key `id` (and any owned sub-sectors for `PathSectors`).
    pub fn free(&mut self, id: AreaId) -> bool {
        let Some(mut area) = self.arena.remove(id) else {
            return false;
        };
        self.by_handle.remove(&area.as_handle());
        let subs = area.take_sub_sector_handles();
        drop(area);
        for sub in subs {
            self.free_by_handle(sub);
        }
        true
    }

    /// Frees the area with transitional handle `handle` (0 is a no-op).
    pub fn free_by_handle(&mut self, handle: u64) -> bool {
        if handle == 0 {
            return false;
        }
        let Some(id) = self.by_handle.remove(&handle) else {
            return false;
        };
        if let Some(mut area) = self.arena.remove(id) {
            let subs = area.take_sub_sector_handles();
            drop(area);
            for sub in subs {
                self.free_by_handle(sub);
            }
            true
        } else {
            false
        }
    }

    /// Looks up the [`AreaId`] for transitional `handle`.
    #[inline]
    pub fn id_of(&self, handle: u64) -> Option<AreaId> {
        self.by_handle.get(&handle).copied()
    }

    /// Looks up the transitional `u64` handle for `id`.
    #[inline]
    pub fn handle_of(&self, id: AreaId) -> Option<u64> {
        self.arena.get(id).map(Area::as_handle)
    }

    /// Looks up an area by [`AreaId`].
    #[inline]
    pub fn get(&self, id: AreaId) -> Option<&Area> {
        self.arena.get(id)
    }

    pub(crate) fn path_area_mut(&mut self, id: AreaId) -> Option<&mut EeAStarPathAreaObj> {
        match &mut self.arena.get_mut(id)?.payload {
            AreaPayload::PathArea(area) => Some(area),
            _ => None,
        }
    }

    pub(crate) fn continent_mut(&mut self, handle: u64) -> Option<&mut EeAStarContinentObj> {
        let id = self.id_of(handle)?;
        match &mut self.arena.get_mut(id)?.payload {
            AreaPayload::Continent(area) => Some(area),
            _ => None,
        }
    }

    pub(crate) fn forest(&self, handle: u64) -> Option<&EeAStarForestObj> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::Forest(area) => Some(area),
            _ => None,
        }
    }

    pub(crate) fn sector(&self, handle: u64) -> Option<&EeAStarSectorRecord> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::Sector(area) => Some(&area.rec),
            _ => None,
        }
    }

    pub(crate) fn sub(&self, handle: u64) -> Option<&EeAStarSubSectorRecord> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::SubSector(area) => Some(&area.rec),
            _ => None,
        }
    }

    pub(crate) fn sector_mut(&mut self, handle: u64) -> Option<&mut EeAStarSectorRecord> {
        let id = self.id_of(handle)?;
        match &mut self.arena.get_mut(id)?.payload {
            AreaPayload::Sector(area) => Some(&mut area.rec),
            _ => None,
        }
    }

    pub(crate) fn sub_mut(&mut self, handle: u64) -> Option<&mut EeAStarSubSectorObj> {
        let id = self.id_of(handle)?;
        match &mut self.arena.get_mut(id)?.payload {
            AreaPayload::SubSector(area) => Some(area),
            _ => None,
        }
    }

    pub(crate) fn serial(&self, handle: u64) -> Option<u32> {
        Some(self.get(self.id_of(handle)?)?.payload.area_base()?.area.serial)
    }

    /// Number of live areas in this table.
    #[inline]
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    /// True if no areas are currently allocated.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Frees every area in this table.
    pub fn clear(&mut self) {
        self.by_handle.clear();
        self.arena.clear();
    }

    /// Allocates a new CP herd in this table, returning its [`AreaId`] and transitional handle.
    pub fn alloc_herd(&mut self, area_type: i32) -> (AreaId, u64) {
        let mut area = EeAStarAreaObj::default();
        area.area.area_type = area_type;
        let herd = EeHerdFields::default();
        let mut obj = Box::new(EeCpHerdObj { area, herd });
        let handle = std::ptr::from_mut(obj.as_mut()).expose_provenance() as u64;
        let id = self.herds.insert(obj);
        self.herd_by_handle.insert(handle, id);
        (id, handle)
    }

    /// Removes a CP herd from this table and returns its owned box for teardown.
    pub fn remove_herd(&mut self, handle: u64) -> Option<Box<EeCpHerdObj>> {
        let id = self.herd_by_handle.remove(&handle)?;
        self.herds.remove(id)
    }

    /// Resolves a transitional handle's [`AreaKind`] across CM areas and herds in this table.
    pub fn area_kind_of(&self, handle: u64) -> Option<AreaKind> {
        if let Some(&id) = self.by_handle.get(&handle) {
            return self.arena.get(id).map(|a| AreaKind::Cm(a.kind()));
        }
        if self.herd_by_handle.contains_key(&handle) {
            return Some(AreaKind::Herd);
        }
        None
    }

    /// Returns the `EeHerdFields` pointer for a herd handle owned by this table.
    pub fn herd_fields_ptr(&self, handle: u64) -> Option<*mut EeHerdFields> {
        let id = *self.herd_by_handle.get(&handle)?;
        let obj = self.herds.get(id)?;
        Some(core::ptr::from_ref(&obj.herd).cast_mut())
    }
}

const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<AreaTable>();
    assert_send::<TownTable>();
    assert_send::<Area>();
    assert_send::<EeAStarAreaObj>();
    assert_send::<EeAStarSubSectorObj>();
};

/// Allocates a new area object of table `t`'s kind in [`World::areas`](crate::world::World::areas); returns its transitional handle.
pub fn new_object(t: EeAStarCmTable) -> u64 {
    crate::world::game_hooks::with_world_mut(|w| w.areas_mut().alloc(t).1)
}

/// Frees object `h` (0: nothing).
pub fn free_object(h: u64) {
    if h == 0 {
        return;
    }
    crate::world::game_hooks::with_world_mut(|w| w.areas_mut().free_by_handle(h));
}

fn with_payload<R>(handle: u64, f: impl FnOnce(&mut AreaPayload) -> Option<R>) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| {
        let store = w.areas_mut();
        let id = *store.by_handle.get(&handle)?;
        let area = store.arena.get_mut(id)?;
        f(&mut area.payload)
    })
}

/// Runs `f` on the `EeAStarAreaRecord` and `EeSparseArray` of a live CM area, herd, or town handle.
pub(crate) fn with_area<R>(handle: u64, f: impl FnOnce(&mut EeAStarAreaRecord, &mut EeSparseArray) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| {
        {
            let store = w.areas_mut();
            if let Some(&id) = store.by_handle.get(&handle) {
                let area = store.arena.get_mut(id)?;
                let base = area.payload.area_base_mut()?;
                return Some(f(&mut base.area, &mut base.tiles));
            }
            if let Some(&id) = store.herd_by_handle.get(&handle) {
                let obj = store.herds.get_mut(id)?;
                return Some(f(&mut obj.area.area, &mut obj.area.tiles));
            }
        }
        let obj = w.towns_mut().get_mut(handle)?;
        Some(f(&mut obj.area.area, &mut obj.area.tiles))
    })
}

pub(super) fn area_ref_in<'a>(store: &'a AreaTable, towns: &'a TownTable, handle: u64) -> Option<&'a EeAStarAreaObj> {
    if handle == 0 {
        return None;
    }
    if let Some(&id) = store.by_handle.get(&handle) {
        return store.arena.get(id)?.payload.area_base();
    }
    if let Some(&id) = store.herd_by_handle.get(&handle) {
        return Some(&store.herds.get(id)?.area);
    }
    towns.get(handle).map(|o| &o.area)
}

pub(crate) fn with_two_areas<R>(
    a: u64,
    b: u64,
    f: impl FnOnce(&EeAStarAreaRecord, &EeSparseArray, &EeAStarAreaRecord, &EeSparseArray) -> R,
) -> Option<R> {
    crate::world::game_hooks::with_world(|w| {
        let oa = area_ref_in(w.areas(), w.towns(), a)?;
        let ob = area_ref_in(w.areas(), w.towns(), b)?;
        Some(f(&oa.area, &oa.tiles, &ob.area, &ob.tiles))
    })
}

pub(crate) fn with_continent<R>(handle: u64, f: impl FnOnce(&mut EeAStarContinentRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::Continent(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_path_area<R>(handle: u64, f: impl FnOnce(&mut EeAStarPathAreaRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::PathArea(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_forest<R>(handle: u64, f: impl FnOnce(&mut EeAStarForestRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::Forest(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_hill<R>(handle: u64, f: impl FnOnce(&mut EeAStarHillRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::Hill(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_choke<R>(handle: u64, f: impl FnOnce(&mut EeAStarChokeRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::Choke(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_rect<R>(handle: u64, f: impl FnOnce(&mut EeAStarRectRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::Rect(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_sector<R>(handle: u64, f: impl FnOnce(&mut EeAStarSectorRecord) -> R) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::Sector(o) => Some(f(&mut o.rec)),
        _ => None,
    })
}

pub(crate) fn with_sub<R>(
    handle: u64,
    f: impl FnOnce(&mut EeAStarSubSectorRecord, &mut EeSparseArray) -> R,
) -> Option<R> {
    with_payload(handle, |p| match p {
        AreaPayload::SubSector(o) => Some(f(&mut o.rec, &mut o.tiles)),
        _ => None,
    })
}

/// Allocates a new CP herd in [`World::areas`](crate::world::World::areas); returns its transitional handle.
pub fn new_herd(area_type: i32) -> u64 {
    crate::world::game_hooks::with_world_mut(|w| w.areas_mut().alloc_herd(area_type).1)
}

/// Removes a CP herd from [`World::areas`](crate::world::World::areas) and frees its area hull and tile set.
pub fn delete_herd_storage(h: u64) {
    if h == 0 {
        return;
    }
    let removed = crate::world::game_hooks::with_world_mut(|w| w.areas_mut().remove_herd(h));
    drop(removed);
}

/// Allocates a new CP town in [`World::towns`](crate::world::World::towns); returns its transitional handle.
pub fn new_town_storage(player: u64) -> u64 {
    crate::world::game_hooks::with_world_mut(|w| w.towns_mut().alloc_town(player).1)
}

/// Removes a CP town from [`World::towns`](crate::world::World::towns) and frees its area hull and tile set.
pub fn delete_town_storage(h: u64) {
    if h == 0 {
        return;
    }
    let removed = crate::world::game_hooks::with_world_mut(|w| w.towns_mut().remove_town(h));
    drop(removed);
}

/// Resolves a transitional area handle's [`AreaKind`] across CM areas, herds, and towns.
pub fn area_kind_of(handle: u64) -> Option<AreaKind> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| {
        w.areas().area_kind_of(handle).or_else(|| w.towns().contains(handle).then_some(AreaKind::Town))
    })
}

/// Resolves a herd handle's `EeHerdFields` pointer via [`World::areas`](crate::world::World::areas) (null for 0 or a
/// handle the world does not hold).
pub fn herd_fields_ptr(handle: u64) -> *mut EeHerdFields {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    crate::world::game_hooks::with_world(|w| w.areas().herd_fields_ptr(handle)).unwrap_or(std::ptr::null_mut())
}

/// Resolves a town handle's `EeTownFields` pointer via [`World::towns`](crate::world::World::towns) (null for 0 or a
/// handle the world does not hold).
pub fn town_fields_ptr(handle: u64) -> *mut EeTownFields {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    if let Some(ptr) =
        crate::world::game_hooks::with_world(|w| w.towns().get(handle).map(|o| core::ptr::from_ref(&o.town).cast_mut()))
    {
        return ptr;
    }
    std::ptr::null_mut()
}

/// Runs `f` on the `EeHerdFields` of a live herd handle owned by [`World::areas`](crate::world::World::areas).
pub(crate) fn with_herd_fields<R>(handle: u64, f: impl FnOnce(&EeHerdFields) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| {
        let store = w.areas();
        let id = *store.herd_by_handle.get(&handle)?;
        let obj = store.herds.get(id)?;
        Some(f(&obj.herd))
    })
}

/// Runs `f` mutably on the `EeHerdFields` of a live herd handle owned by [`World::areas`](crate::world::World::areas).
#[cfg(not(test))]
pub(crate) fn with_herd_fields_mut<R>(handle: u64, f: impl FnOnce(&mut EeHerdFields) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| {
        let store = w.areas_mut();
        let id = *store.herd_by_handle.get(&handle)?;
        let obj = store.herds.get_mut(id)?;
        Some(f(&mut obj.herd))
    })
}

/// Runs `f` on the `EeTownFields` of a live town handle owned by [`World::towns`](crate::world::World::towns).
#[cfg(not(test))]
pub(crate) fn with_town_fields<R>(handle: u64, f: impl FnOnce(&EeTownFields) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| w.towns().get(handle).map(|obj| f(&obj.town)))
}

/// Reads a copy of the `EeTownFields` of a live town handle owned by [`World::towns`](crate::world::World::towns).
#[cfg(not(test))]
pub(crate) fn town_fields_get(handle: u64) -> Option<EeTownFields> {
    with_town_fields(handle, |f| *f)
}

/// Runs `f` mutably on the `EeTownFields` of a live town handle owned by [`World::towns`](crate::world::World::towns).
#[cfg(not(test))]
pub(crate) fn with_town_fields_mut<R>(handle: u64, f: impl FnOnce(&mut EeTownFields) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| w.towns_mut().get_mut(handle).map(|obj| f(&mut obj.town)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [EeAStarCmTable; 8] = [
        EeAStarCmTable::Continents,
        EeAStarCmTable::PathSectors,
        EeAStarCmTable::PathSubSectors,
        EeAStarCmTable::Forests,
        EeAStarCmTable::PathAreas,
        EeAStarCmTable::Hills,
        EeAStarCmTable::ChokePoints,
        EeAStarCmTable::RectangleAreas,
    ];

    #[test]
    fn objects_are_made_as_the_constructors_made_them_and_freed() {
        for t in ALL {
            let h = new_object(t);
            assert_ne!(h, 0);
            let id = crate::world::game_hooks::with_world(|world| {
                let table = world.areas();
                let id = table.id_of(h).expect("allocated handle has AreaId");
                assert_eq!(table.handle_of(id), Some(h));
                id
            });
            if !matches!(t, EeAStarCmTable::PathSectors | EeAStarCmTable::PathSubSectors) {
                let area_type = with_area(h, |a, _| a.area_type).expect("area record");
                assert_eq!(area_type, 0);
            }
            if t == EeAStarCmTable::PathAreas {
                assert_eq!(with_path_area(h, |r| r.unit_id), Some(-1));
            }
            free_object(h);
            crate::world::game_hooks::with_world(|world| {
                assert_eq!(world.areas().id_of(h), None);
                assert_eq!(world.areas().handle_of(id), None);
            });
        }
    }

    #[test]
    fn a_sector_frees_its_sub_sectors() {
        let s = new_object(EeAStarCmTable::PathSectors);
        let sub = new_object(EeAStarCmTable::PathSubSectors);
        let sub_id = crate::world::game_hooks::with_world(|world| world.areas().id_of(sub)).unwrap();
        with_sector(s, |sec| sec.lists.insert_sub(3, sub)).expect("sector");
        free_object(s);
        assert_eq!(crate::world::game_hooks::with_world(|world| world.areas().handle_of(sub_id)), None);
        assert_eq!(LAYOUT.area_record, 0);
        assert_eq!(LAYOUT.sector, 0);
        assert_eq!(LAYOUT.sub_sector, 0);
    }

    #[test]
    fn area_table_assigns_deterministic_slot_order() {
        let mut table = AreaTable::new();
        let (a, ha) = table.alloc(EeAStarCmTable::PathAreas);
        let (b, hb) = table.alloc(EeAStarCmTable::PathAreas);
        let (c, hc) = table.alloc(EeAStarCmTable::PathAreas);
        assert!(a < b && b < c);
        assert_eq!(table.id_of(ha), Some(a));
        assert_eq!(table.id_of(hb), Some(b));
        assert_eq!(table.id_of(hc), Some(c));
        assert!(table.free(b));
        let (d, _) = table.alloc(EeAStarCmTable::PathAreas);
        assert_eq!(d.index(), b.index());
        assert_ne!(d.gen(), b.gen());
        table.clear();
        assert!(table.is_empty());
    }

    #[test]
    fn area_table_tracks_herds_and_towns_without_affecting_cm_slot_order() {
        let mut world = crate::world::World::new();
        let (cm0, h_cm0) = world.areas_mut().alloc(EeAStarCmTable::PathAreas);
        let (_, h_herd) = world.areas_mut().alloc_herd(9);
        let (_, h_town) = world.towns_mut().alloc_town(0x1234);
        let (cm1, _) = world.areas_mut().alloc(EeAStarCmTable::PathAreas);

        assert_eq!(cm0.index() + 1, cm1.index());
        assert_eq!(world.areas().area_kind_of(h_cm0), Some(AreaKind::Cm(EeAStarCmTable::PathAreas)));
        assert_eq!(world.areas().area_kind_of(h_herd), Some(AreaKind::Herd));
        assert!(world.towns().contains(h_town));
        assert!(world.areas().herd_fields_ptr(h_herd).is_some());
        assert!(world.towns().get(h_town).is_some());
        assert!(area_ref_in(world.areas(), world.towns(), h_herd).is_some());
        assert!(area_ref_in(world.areas(), world.towns(), h_town).is_some());

        let herd = world.areas_mut().remove_herd(h_herd).expect("herd removed");
        assert_eq!(world.areas().area_kind_of(h_herd), None);
        drop(herd);

        let town = world.towns_mut().remove_town(h_town).expect("town removed");
        assert!(!world.towns().contains(h_town));
        drop(town);
    }
}
