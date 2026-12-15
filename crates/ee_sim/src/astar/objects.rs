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
#[derive(Default)]
pub struct EeAStarContinentObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarContinentRecord,
}

/// `EEAIPathArea`.
#[repr(C)]
#[derive(Default)]
pub struct EeAStarPathAreaObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarPathAreaRecord,
}

/// `EEAIForest`.
#[repr(C)]
#[derive(Default)]
pub struct EeAStarForestObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarForestRecord,
}

/// `EEAIHill`.
#[repr(C)]
#[derive(Default)]
pub struct EeAStarHillObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarHillRecord,
}

/// `EEAIChokePoint`.
#[repr(C)]
#[derive(Default)]
pub struct EeAStarChokeObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarChokeRecord,
}

/// `EEAIRectangleArea`.
#[repr(C)]
#[derive(Default)]
pub struct EeAStarRectObj {
    pub base: EeAStarAreaObj,
    pub rec: EeAStarRectRecord,
}

/// `EEAIPathSector`.
#[repr(C)]
#[derive(Default)]
pub struct EeAStarSectorObj {
    pub rec: EeAStarSectorRecord,
}

/// `EEAIPathSubSector`: the record, then `mTiles`.
#[repr(C)]
#[derive(Default)]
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

pub(super) enum AreaPayload {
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
    fn new(table: EeAStarCmTable) -> Self {
        use EeAStarCmTable as T;
        match table {
            T::Continents => AreaPayload::Continent(Box::default()),
            T::PathAreas => AreaPayload::PathArea(Box::default()),
            T::Forests => AreaPayload::Forest(Box::default()),
            T::Hills => AreaPayload::Hill(Box::default()),
            T::ChokePoints => AreaPayload::Choke(Box::default()),
            T::RectangleAreas => AreaPayload::Rect(Box::default()),
            T::PathSectors => AreaPayload::Sector(Box::default()),
            T::PathSubSectors => AreaPayload::SubSector(Box::default()),
        }
    }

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

    pub(super) fn area_base(&self) -> Option<&EeAStarAreaObj> {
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

    pub(super) fn area_base_mut(&mut self) -> Option<&mut EeAStarAreaObj> {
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
        Self::from_payload(AreaPayload::new(table))
    }

    fn from_payload(mut payload: AreaPayload) -> Self {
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
        self.insert(Area::new(table))
    }

    fn insert(&mut self, area: Area) -> (AreaId, u64) {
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

    pub(super) fn payload(&self, handle: u64) -> Option<&AreaPayload> {
        Some(&self.get(self.id_of(handle)?)?.payload)
    }

    pub(super) fn payload_mut(&mut self, handle: u64) -> Option<&mut AreaPayload> {
        let id = self.id_of(handle)?;
        Some(&mut self.arena.get_mut(id)?.payload)
    }

    pub(crate) fn path_area_mut(&mut self, id: AreaId) -> Option<&mut EeAStarPathAreaObj> {
        match &mut self.arena.get_mut(id)?.payload {
            AreaPayload::PathArea(area) => Some(area),
            _ => None,
        }
    }

    /// Resolve a path area only inside the current edit of its owning table.
    pub(super) fn path_record_mut(&mut self, handle: u64) -> Option<&mut EeAStarPathAreaRecord> {
        let id = self.id_of(handle)?;
        self.path_area_mut(id).map(|a| &mut a.rec)
    }

    pub(crate) fn continent(&self, handle: u64) -> Option<&EeAStarContinentObj> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::Continent(area) => Some(area),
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

    pub(crate) fn path_area(&self, handle: u64) -> Option<&EeAStarPathAreaObj> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::PathArea(area) => Some(area),
            _ => None,
        }
    }

    pub(crate) fn forest(&self, handle: u64) -> Option<&EeAStarForestObj> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::Forest(area) => Some(area),
            _ => None,
        }
    }

    pub(crate) fn forest_mut(&mut self, handle: u64) -> Option<&mut EeAStarForestObj> {
        let id = self.id_of(handle)?;
        match &mut self.arena.get_mut(id)?.payload {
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
        self.sub_object(handle).map(|area| &area.rec)
    }

    pub(super) fn sub_object(&self, handle: u64) -> Option<&EeAStarSubSectorObj> {
        match &self.get(self.id_of(handle)?)?.payload {
            AreaPayload::SubSector(area) => Some(area),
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

    /// The herd's record, borrowed from the table that owns the handle.
    pub fn herd_fields(&self, handle: u64) -> Option<&EeHerdFields> {
        let id = *self.herd_by_handle.get(&handle)?;
        Some(&self.herds.get(id)?.herd)
    }

    /// Mutable fields of a live herd in this table.
    pub fn herd_fields_mut(&mut self, handle: u64) -> Option<&mut EeHerdFields> {
        let id = *self.herd_by_handle.get(&handle)?;
        Some(&mut self.herds.get_mut(id)?.herd)
    }

    #[cfg(test)]
    pub(crate) fn insert_continent_for_test(&mut self, handle: u64, obj: Box<EeAStarContinentObj>) -> AreaId {
        self.insert_payload_for_test(handle, AreaPayload::Continent(obj))
    }

    #[cfg(test)]
    pub(super) fn insert_payload_for_test(&mut self, handle: u64, payload: AreaPayload) -> AreaId {
        let id = self.arena.insert(Area { payload, handle });
        self.by_handle.insert(handle, id);
        id
    }

    #[cfg(test)]
    pub(crate) fn insert_herd_for_test(&mut self, handle: u64, area_type: i32) -> AreaId {
        let mut area = EeAStarAreaObj::default();
        area.area.area_type = area_type;
        let id = self.herds.insert(Box::new(EeCpHerdObj { area, herd: EeHerdFields::default() }));
        self.herd_by_handle.insert(handle, id);
        id
    }
}

#[cfg(test)]
impl TownTable {
    pub(crate) fn insert_town_for_test(&mut self, handle: u64, player: u64) -> AreaId {
        let town = EeTownFields {
            mPlayer: crate::units::player_objects::HumanPlayerHandle::from_raw(player as usize),
            ..EeTownFields::default()
        };
        let mut area = EeAStarAreaObj::default();
        area.area.area_type = 5;
        let id = self.towns.insert(Box::new(EeCpTownObj { area, town }));
        self.town_by_handle.insert(handle, id);
        id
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

/// Publish the completed fill together with its parent link. Geometry,
/// captures and sorting use the owned payload before the store is borrowed.
pub(super) fn publish(session: super::cm_passes::RegionOwner<'_>, payload: AreaPayload) -> u64 {
    let parent = match &payload {
        AreaPayload::SubSector(sub) => Some((sub.rec.sector, sub.rec.id)),
        _ => None,
    };
    session.update(|world| {
        let store = world.areas_mut();
        let (_, handle) = store.insert(Area::from_payload(payload));
        if let Some((sector, id)) = parent {
            if let Some(record) = store.sector_mut(sector) {
                record.insert_sub(id, handle);
            }
        }
        handle
    })
}

/// Publish a fixture with the same defaults as a region load.
#[cfg(test)]
pub fn new_object(t: EeAStarCmTable) -> u64 {
    publish(crate::astar::cm_passes::RegionOwner(&crate::astar::cm_passes::Fixture), AreaPayload::new(t))
}

/// Releases a fixture object. Production teardown frees complete CM tables.
#[cfg(test)]
pub fn free_object(h: u64) {
    if h == 0 {
        return;
    }
    crate::world::game_hooks::with_world_mut(|w| w.areas_mut().free_by_handle(h));
}

/// An area handle can name one of three independently owned record types.
/// Resolve it once, then project the requested fields within the same borrow.
enum AreaMut<'a> {
    Cm(&'a mut AreaPayload),
    Herd(&'a mut EeCpHerdObj),
    Town(&'a mut EeCpTownObj),
}

impl<'a> AreaMut<'a> {
    fn resolve(world: &'a mut crate::World, handle: u64) -> Option<Self> {
        // Town and CM objects are boxed separately. Select the owner before
        // borrowing its table mutably, then validate the arena generation.
        if world.towns().contains(handle) {
            return Some(AreaMut::Town(world.towns_mut().get_mut(handle)?));
        }
        let store = world.areas_mut();
        if let Some(id) = store.id_of(handle) {
            return Some(AreaMut::Cm(&mut store.arena.get_mut(id)?.payload));
        }
        let id = *store.herd_by_handle.get(&handle)?;
        Some(AreaMut::Herd(store.herds.get_mut(id)?))
    }

    fn base(self) -> Option<&'a mut EeAStarAreaObj> {
        match self {
            AreaMut::Cm(payload) => payload.area_base_mut(),
            AreaMut::Herd(herd) => Some(&mut herd.area),
            AreaMut::Town(town) => Some(&mut town.area),
        }
    }
}

pub(super) fn restore_serial(world: &mut crate::World, handle: u64, saved: Option<u32>) -> Option<u32> {
    let area = &mut AreaMut::resolve(world, handle)?.base()?.area;
    if let Some(serial) = saved {
        area.serial = serial;
    }
    Some(area.serial)
}

/// Read any shared inputs before borrowing the selected area mutably.
fn with_area_object<R, T>(
    handle: u64,
    inputs: impl FnOnce(&crate::World) -> T,
    f: impl FnOnce(AreaMut<'_>, T) -> Option<R>,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|world| {
        let inputs = inputs(world);
        let selected = AreaMut::resolve(world, handle)?;
        f(selected, inputs)
    })
}

/// Capture the region size from the same world that owns the area.
pub(crate) fn rebuild_hull_in(
    world: &mut crate::World,
    h: u64,
    points: Option<&[crate::astar::continent_grid::EePoint]>,
) {
    if h == 0 {
        return;
    }
    let region =
        crate::world::WorldView::from_world(world).and_then(|view| view.influence_table()).map_or(0, |(_, size)| size);
    let recording = world.shared.recording.clone();
    let Some(base) = AreaMut::resolve(world, h).and_then(AreaMut::base) else { return };
    if let Some(points) = points {
        base.tiles.set.create(points);
    }
    crate::astar::area_ops::update_hull_captured(&recording, &mut base.area, &base.tiles, region);
}

pub(super) fn rebuild_hull(h: u64, points: Option<&[crate::astar::continent_grid::EePoint]>) {
    with_area_object(
        h,
        |world| {
            let region = crate::world::WorldView::from_world(world)
                .and_then(|view| view.influence_table())
                .map_or(0, |(_, size)| size);
            (region, world.shared.recording.clone())
        },
        |obj, (region, recording)| {
            let base = obj.base()?;
            if let Some(points) = points {
                base.tiles.set.create(points);
            }
            crate::astar::area_ops::update_hull_captured(&recording, &mut base.area, &base.tiles, region);
            Some(())
        },
    );
}

pub(crate) fn set_hull_in(world: &mut crate::World, h: u64, points: &[crate::astar::hull::EeHullPoint]) {
    if h == 0 {
        return;
    }
    let recording = world.shared.recording.clone();
    if let Some(base) = AreaMut::resolve(world, h).and_then(AreaMut::base) {
        super::area_ops::set_hull_points(&recording, &mut base.area, points);
    }
}

/// Return the affected area kind so that forest bookkeeping runs after the edit.
pub(crate) fn remove_tile_in(world: &mut crate::World, h: u64, p: crate::astar::hull::EeHullPoint) -> Option<i32> {
    if h == 0 {
        return None;
    }
    let recording = world.shared.recording.clone();
    let base = AreaMut::resolve(world, h)?.base()?;
    super::area_ops::remove_tile_captured(&recording, &mut base.area, &mut base.tiles, p).then_some(base.area.area_type)
}

fn with_payload<R>(handle: u64, f: impl FnOnce(&mut AreaPayload) -> Option<R>) -> Option<R> {
    with_area_object(
        handle,
        |_| (),
        |obj, ()| match obj {
            AreaMut::Cm(payload) => f(payload),
            _ => None,
        },
    )
}

/// Runs `f` on the `EeAStarAreaRecord` and `EeSparseArray` of a live CM area, herd, or town handle in `world`.
#[cfg(not(test))]
pub(crate) fn with_area_in<R>(
    world: &mut crate::World,
    handle: u64,
    f: impl FnOnce(&mut EeAStarAreaRecord, &mut EeSparseArray) -> R,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    let base = AreaMut::resolve(world, handle)?.base()?;
    Some(f(&mut base.area, &mut base.tiles))
}

/// Runs `f` on the `EeAStarAreaRecord` and `EeSparseArray` of a live CM area, herd, or town handle.
pub(crate) fn with_area<R>(handle: u64, f: impl FnOnce(&mut EeAStarAreaRecord, &mut EeSparseArray) -> R) -> Option<R> {
    with_area_object(
        handle,
        |_| (),
        |obj, ()| {
            let base = obj.base()?;
            Some(f(&mut base.area, &mut base.tiles))
        },
    )
}

pub(crate) fn area_ref_in<'a>(store: &'a AreaTable, towns: &'a TownTable, handle: u64) -> Option<&'a EeAStarAreaObj> {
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

/// Player areas may call the simulation while changing their membership.
/// Read the initial fields and transition flags together, then merge only
/// the changed fields back into the original generation.
pub(crate) trait PlayerArea: Clone + Default + PartialEq {
    type Init;
    type Object;
    fn allocate(world: &mut crate::World, init: Self::Init) -> u64;
    fn lookup(world: &crate::World, handle: u64) -> Option<(AreaId, &Self)>;
    fn merge(world: &mut crate::World, id: AreaId, before: &Self, after: Self);
    fn remove(world: &mut crate::World, handle: u64) -> Option<Box<Self::Object>>;
}

impl PlayerArea for EeTownFields {
    type Init = u64;
    type Object = EeCpTownObj;

    fn allocate(world: &mut crate::World, player: u64) -> u64 {
        let towns = world.towns_mut();
        let (id, handle) = towns.alloc_town(player);
        towns.towns.get_mut(id).unwrap().area.area.area_type = 5; // kAIAreaTown
        handle
    }
    fn lookup(world: &crate::World, handle: u64) -> Option<(AreaId, &Self)> {
        let towns = world.towns();
        let id = *towns.town_by_handle.get(&handle)?;
        Some((id, &towns.towns.get(id)?.town))
    }
    fn merge(world: &mut crate::World, id: AreaId, before: &Self, after: Self) {
        if let Some(obj) = world.towns_mut().towns.get_mut(id) {
            obj.town.merge_changed(before, after);
        }
    }
    fn remove(world: &mut crate::World, handle: u64) -> Option<Box<Self::Object>> {
        world.towns_mut().remove_town(handle)
    }
}

impl PlayerArea for EeHerdFields {
    type Init = i32;
    type Object = EeCpHerdObj;

    fn allocate(world: &mut crate::World, area_type: i32) -> u64 {
        world.areas_mut().alloc_herd(area_type).1
    }
    fn lookup(world: &crate::World, handle: u64) -> Option<(AreaId, &Self)> {
        let store = world.areas();
        let id = *store.herd_by_handle.get(&handle)?;
        Some((id, &store.herds.get(id)?.herd))
    }
    fn merge(world: &mut crate::World, id: AreaId, before: &Self, after: Self) {
        if let Some(obj) = world.areas_mut().herds.get_mut(id) {
            obj.herd.merge_changed(before, after);
        }
    }
    fn remove(world: &mut crate::World, handle: u64) -> Option<Box<Self::Object>> {
        world.areas_mut().remove_herd(handle)
    }
}

/// A herd may enter the simulation several times during an edit, but
/// physics cannot advance until that edit returns. Keep an absent clock
/// distinct from a signed tick that wrapped below zero.
#[derive(Clone, Copy, Default)]
pub(crate) struct AreaRuntime {
    pub(crate) transition: (bool, bool),
    pub(crate) time: Option<i32>,
}

impl AreaRuntime {
    fn read(world: &crate::World, timed: bool) -> Self {
        crate::world::WorldView::from_world(world).map_or_else(Self::default, |view| {
            let fields = view.fields().get();
            Self {
                transition: (fields.mLoadingSavedGame, fields.mClearing),
                time: if timed { view.physics().map(|clock| clock.mGameTime) } else { None },
            }
        })
    }
}

/// Player ticks and archives already own the roster read. Keep that generation through
/// the callback and merge only the fields that the update itself changed.
pub(crate) struct HerdSnapshot {
    id: Option<AreaId>,
    handle: u64,
    before: EeHerdFields,
    runtime: AreaRuntime,
    shared: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
}

impl HerdSnapshot {
    /// Missing handles still consume a record, without committing it to the roster.
    pub(crate) fn archive(world: &crate::World, handle: u64) -> Self {
        let current = EeHerdFields::lookup(world, handle);
        Self {
            id: current.map(|(id, _)| id),
            handle,
            before: current.map(|(_, f)| f.clone()).unwrap_or_default(),
            runtime: AreaRuntime::read(world, false),
            shared: world.shared.clone(),
        }
    }

    pub(crate) fn inspect(
        world: &crate::World,
        handle: u64,
        time: Option<u32>,
    ) -> Option<crate::units::player_tick::HerdTick<Self>> {
        let (id, fields) = EeHerdFields::lookup(world, handle)?;
        let due = time.is_some_and(|time| fields.mNextUpdateTime <= time && fields.mIsActive);
        Some(crate::units::player_tick::HerdTick {
            due: due.then(|| Self {
                id: Some(id),
                handle,
                before: fields.clone(),
                runtime: AreaRuntime::read(world, true),
                shared: world.shared.clone(),
            }),
            ended_members: (!due && fields.mState == 0xb).then(|| {
                fields
                    .mLists
                    .units
                    .iter()
                    .map(|&id| world.unit_ids.resolve(id, crate::units::ffi::UnitLookup::Live) as u64)
                    .collect()
            }),
        })
    }

    pub(crate) fn run<R>(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        body: impl FnOnce(u64, &mut EeHerdFields, AreaRuntime, std::sync::Arc<crate::world::game_hooks::SharedWorld>) -> R,
    ) -> R {
        let mut after = self.before.clone();
        let result = body(self.handle, &mut after, self.runtime, self.shared);
        if let Some(id) = self.id.filter(|_| after != self.before) {
            owner.update(|world| EeHerdFields::merge(world, id, &self.before, after));
        }
        result
    }
}

pub(crate) enum AreaEdit<F: PlayerArea> {
    Create(F::Init),
    Update(u64),
    /// A herd operation that schedules growth, birth or grazing.
    TimedUpdate(u64),
    Delete(u64),
}

impl<F: PlayerArea> AreaEdit<F> {
    pub(crate) fn run_in<R>(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        body: impl FnOnce(u64, &mut F, AreaRuntime) -> R,
    ) -> R {
        self.run_with_in(owner, |_| (), |h, fields, runtime, ()| body(h, fields, runtime))
    }

    /// Project companion fields in the same generation as the destination, using
    /// the supplied simulation owner across callbacks and nested deletions.
    pub(crate) fn run_with_in<T, R>(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        inputs: impl FnOnce(&crate::World) -> T,
        body: impl FnOnce(u64, &mut F, AreaRuntime, T) -> R,
    ) -> R {
        let session = super::cm_passes::RegionOwner(owner);
        let deleting = matches!(self, Self::Delete(_));
        let timed = matches!(self, Self::TimedUpdate(_));
        let (handle, before, runtime, companion) = session.update(|world| {
            let h = match self {
                Self::Create(init) => F::allocate(world, init),
                Self::Update(h) | Self::TimedUpdate(h) | Self::Delete(h) => h,
            };
            let before = F::lookup(world, h).map(|(id, fields)| (id, fields.clone()));
            let runtime = AreaRuntime::read(world, timed);
            (h, before, runtime, inputs(world))
        });
        let Some((id, before)) = before else { return body(handle, &mut F::default(), runtime, companion) };
        let mut fields = before.clone();
        let result = body(handle, &mut fields, runtime, companion);
        if !deleting && fields == before {
            return result;
        }
        let removed = session.update(|world| {
            if deleting {
                if F::lookup(world, handle)?.0 == id {
                    return F::remove(world, handle);
                }
            } else {
                F::merge(world, id, &before, fields);
            }
            None
        });
        drop(removed);
        result
    }
}

#[cfg(test)]
pub fn new_herd(area_type: i32) -> u64 {
    AreaEdit::<EeHerdFields>::Create(area_type).run_in(&super::cm_passes::Fixture, |h, _, _| h)
}
#[cfg(test)]
pub fn delete_herd_storage(h: u64) {
    AreaEdit::<EeHerdFields>::Delete(h).run_in(&super::cm_passes::Fixture, |_, _, _| ());
}
#[cfg(test)]
pub fn new_town_storage(player: u64) -> u64 {
    AreaEdit::<EeTownFields>::Create(player).run_in(&super::cm_passes::Fixture, |h, _, _| h)
}
#[cfg(test)]
pub fn delete_town_storage(h: u64) {
    AreaEdit::<EeTownFields>::Delete(h).run_in(&super::cm_passes::Fixture, |_, _, _| ());
}

/// Runs `f` mutably on the `EeTownFields` of a live town handle in `world`.
pub(crate) fn with_town_fields_mut_in<R>(
    world: &mut crate::World,
    handle: u64,
    f: impl FnOnce(&mut EeTownFields) -> R,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    world.towns_mut().get_mut(handle).map(|town| f(&mut town.town))
}

/// Runs `f` mutably on the `EeTownFields` of a live town handle owned by [`World::towns`](crate::world::World::towns).
#[cfg(not(test))]
pub(crate) fn with_town_fields_mut<R>(handle: u64, f: impl FnOnce(&mut EeTownFields) -> R) -> Option<R> {
    with_area_object(
        handle,
        |_| (),
        |obj, ()| match obj {
            AreaMut::Town(town) => Some(f(&mut town.town)),
            _ => None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_herd_fields<R>(h: u64, f: impl FnOnce(&EeHerdFields) -> R) -> Option<R> {
        crate::world::game_hooks::with_world(|world| world.areas().herd_fields(h).map(f))
    }

    fn with_town_fields<R>(h: u64, f: impl FnOnce(&EeTownFields) -> R) -> Option<R> {
        crate::world::game_hooks::with_world(|w| w.towns().get(h).map(|obj| f(&obj.town)))
    }

    #[test]
    fn no_local_changes_keep_nested_updates_but_deletion_still_retires_the_object() {
        let owner = &super::super::cm_passes::Fixture;
        let town = new_town_storage(0);
        AreaEdit::<EeTownFields>::Update(town).run_in(owner, |_, _, _| {
            AreaEdit::<EeTownFields>::Update(town).run_in(owner, |_, inner, _| inner.mValue = 42);
        });
        assert_eq!(with_town_fields(town, |t| t.mValue), Some(42));
        delete_town_storage(town);
        assert_eq!(with_town_fields(town, |t| t.mValue), None);
    }

    #[test]
    fn companion_town_can_be_retired_during_the_edit() {
        let owner = &super::super::cm_passes::Fixture;
        let source = AreaEdit::<EeTownFields>::Create(0).run_in(owner, |h, fields, _| {
            fields.mValue = 23;
            h
        });
        let dest = new_town_storage(0);
        AreaEdit::<EeTownFields>::Update(dest).run_with_in(
            owner,
            |world| world.towns().get(source).map(|obj| obj.town),
            |_, fields, _, before| {
                delete_town_storage(source);
                fields.mValue = before.unwrap().mValue;
            },
        );
        assert_eq!(with_town_fields(dest, |t| t.mValue), Some(23));
        assert!(with_town_fields(source, |_| ()).is_none());
        delete_town_storage(dest);
    }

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
    fn scheduled_herd_uses_the_supplied_owner_and_rejects_recycled_slots() {
        struct Owner(std::sync::Mutex<crate::World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().expect("no outstanding herd borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().expect("no outstanding herd borrow"));
            }
        }
        let cell = Owner(std::sync::Mutex::new(crate::World::new()));
        let owner: &dyn crate::world::game_hooks::GameWorld = &cell;
        let h = owner.update(|world| {
            let (_, h) = world.areas_mut().alloc_herd(9);
            let herd = world.areas_mut().herd_fields_mut(h).unwrap();
            herd.mNextUpdateTime = 15;
            herd.mIsActive = true;
            h
        });
        let pending = |time| owner.inspect(|w| HerdSnapshot::inspect(w, h, time).unwrap().due);
        assert!(pending(Some(14)).is_none());
        assert!(pending(None).is_none());
        pending(Some(15)).unwrap().run(owner, |handle, fields, runtime, assets| {
            assert_eq!(handle, h);
            assert_eq!(runtime.time, None);
            fields.mBirthTimer = 4000;
            owner.update(|world| {
                assert!(std::sync::Arc::ptr_eq(&assets, &world.shared));
                world.areas_mut().herd_fields_mut(h).unwrap().mNumYoung = 1;
            });
        });
        let read = |handle| {
            owner.inspect(|w| {
                let fields = w.areas().herd_fields(handle).unwrap();
                (fields.mBirthTimer, fields.mNumYoung)
            })
        };
        assert_eq!(read(h), (4000, 1));
        let missing = owner.inspect(|w| HerdSnapshot::archive(w, 0));
        assert_eq!(
            missing.run(owner, |handle, fields, _, _| {
                assert_eq!(handle, 0);
                fields.mBirthTimer = 77;
                assert_eq!(read(h), (4000, 1));
                -10
            }),
            -10
        );
        let load = owner.inspect(|w| HerdSnapshot::archive(w, h));
        assert_eq!(
            load.run(owner, |_, fields, _, _| {
                fields.mBirthTimer = 111;
                assert_eq!(read(h), (4000, 1));
                -1
            }),
            -1
        );
        assert_eq!(read(h), (111, 1));
        let mut replacement = 0;
        pending(Some(15)).unwrap().run(owner, |_, fields, _, _| {
            fields.mBirthTimer = 999;
            replacement = owner.update(|w| {
                w.areas_mut().remove_herd(h).unwrap();
                let (_, next) = w.areas_mut().alloc_herd(9);
                w.areas_mut().herd_fields_mut(next).unwrap().mBirthTimer = 55;
                next
            });
        });
        assert_eq!(read(replacement).0, 55);
    }

    #[test]
    fn timed_herd_update_without_physics_keeps_reentrant_membership_changes() {
        let owner = &super::super::cm_passes::Fixture;
        let h = new_herd(9);
        AreaEdit::<EeHerdFields>::TimedUpdate(h).run_in(owner, |_, fields, runtime| {
            assert_eq!(runtime.transition, (false, false));
            assert_eq!(runtime.time, None);
            fields.mBirthTimer = 4000;
            AreaEdit::<EeHerdFields>::Update(h).run_in(owner, |_, nested, _| nested.mNumYoung = 1);
        });
        assert_eq!(with_herd_fields(h, |f| (f.mBirthTimer, f.mNumYoung)), Some((4000, 1)));
        delete_herd_storage(h);
    }

    #[test]
    fn nested_area_updates_merge_and_a_recycled_slot_rejects_the_outer_edit() {
        let owner = &super::super::cm_passes::Fixture;
        let h = new_town_storage(0);
        AreaEdit::<EeTownFields>::Update(h).run_in(owner, |_, outer, _| {
            outer.mTownID = 42;
            AreaEdit::<EeTownFields>::Update(h).run_in(owner, |_, inner, _| {
                inner.mValue = 9;
            });
        });
        assert_eq!(with_town_fields(h, |t| (t.mTownID, t.mValue)), Some((42, 9)));
        let replacement = AreaEdit::<EeTownFields>::Update(h).run_in(owner, |_, outer, _| {
            outer.mTownID = 99;
            delete_town_storage(h);
            AreaEdit::<EeTownFields>::Create(0).run_in(owner, |new, t, _| {
                t.mTownID = 77;
                new
            })
        });
        assert_eq!(with_town_fields(replacement, |t| t.mTownID), Some(77));
        delete_town_storage(replacement);
    }

    #[test]
    fn shared_area_access_rejects_cross_kind_and_released_handles() {
        let town = new_town_storage(0);
        let herd = new_herd(9);
        for (h, serial) in [(town, 17), (herd, 23)] {
            with_area(h, |a, _| a.serial = serial).expect("area base");
            assert!(with_continent(h, |_| ()).is_none());
            assert_eq!(with_area(h, |a, _| a.serial), Some(serial));
        }
        assert!(with_town_fields(herd, |_| ()).is_none());
        assert!(with_herd_fields(town, |_| ()).is_none());
        delete_town_storage(town);
        delete_herd_storage(herd);
        for h in [0, town, herd] {
            assert!(with_area(h, |_, _| ()).is_none());
            assert!(with_town_fields(h, |_| ()).is_none());
            assert!(with_herd_fields(h, |_| ()).is_none());
        }
    }

    #[test]
    fn a_sector_frees_its_sub_sectors() {
        let s = new_object(EeAStarCmTable::PathSectors);
        let mut child = Box::<EeAStarSubSectorObj>::default();
        child.rec.sector = s;
        child.rec.id = 3;
        let sub = publish(
            crate::astar::cm_passes::RegionOwner(&crate::astar::cm_passes::Fixture),
            AreaPayload::SubSector(child),
        );
        let sub_id = crate::world::game_hooks::with_world(|world| world.areas().id_of(sub)).unwrap();
        assert_eq!(with_sector(s, |sec| sec.lists.sub_sectors[0].sub), Some(sub));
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
        world.areas_mut().herd_fields_mut(h_herd).unwrap().mID = 432;
        let fields = world.areas().herd_fields(h_herd).unwrap();
        assert_eq!(fields.mID, 432);
        assert!(world.areas().herd_fields(h_town).is_none());
        assert!(world.towns().get(h_town).is_some());
        assert!(area_ref_in(world.areas(), world.towns(), h_herd).is_some());
        assert!(area_ref_in(world.areas(), world.towns(), h_town).is_some());

        let herd = world.areas_mut().remove_herd(h_herd).expect("herd removed");
        assert_eq!(world.areas().area_kind_of(h_herd), None);
        drop(herd);

        let town = world.towns_mut().remove_town(h_town).expect("town removed");
        assert!(!world.towns().contains(h_town));
        assert!(world.areas().herd_fields(h_herd).is_none());
        drop(town);
    }

    #[test]
    fn area_edits_isolate_equal_handles_across_worlds_and_handle_reentrant_deletion() {
        struct Owner(std::sync::Mutex<crate::World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().expect("no outstanding area borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().expect("no outstanding area borrow"));
            }
        }
        const TOWN: u64 = 0x7100;
        const COMPANION: u64 = 0x7101;
        const HERD: u64 = 0x8100;
        let make_owner = |town_id: i32, value: u32, birth_timer: u32| {
            let cell = Owner(std::sync::Mutex::new(crate::World::new()));
            let owner: &dyn crate::world::game_hooks::GameWorld = &cell;
            owner.update(|w| {
                let tid = w.towns_mut().insert_town_for_test(TOWN, 0);
                let cid = w.towns_mut().insert_town_for_test(COMPANION, 0);
                let hid = w.areas_mut().insert_herd_for_test(HERD, 9);
                assert_eq!((tid.index(), cid.index(), hid.index()), (0, 1, 0));
                let main = w.towns_mut().get_mut(TOWN).unwrap();
                main.town.mTownID = town_id;
                main.town.mValue = value;
                w.towns_mut().get_mut(COMPANION).unwrap().town.mValue = value + 5;
                w.areas_mut().herd_fields_mut(HERD).unwrap().mBirthTimer = birth_timer;
            });
            cell
        };
        let first_cell = make_owner(1, 10, 100);
        let second_cell = make_owner(2, 90, 900);
        let first: &dyn crate::world::game_hooks::GameWorld = &first_cell;
        let second: &dyn crate::world::game_hooks::GameWorld = &second_cell;

        // Nested re-entrant town updates merge only into `first`, leaving `second` untouched.
        AreaEdit::<EeTownFields>::Update(TOWN).run_in(first, |_, outer, _| {
            outer.mTownID = 11;
            AreaEdit::<EeTownFields>::Update(TOWN).run_in(first, |_, inner, _| {
                inner.mValue = 42;
            });
        });
        assert_eq!(first.inspect(|w| w.towns().get(TOWN).map(|t| (t.town.mTownID, t.town.mValue))), Some((11, 42)));
        assert_eq!(second.inspect(|w| w.towns().get(TOWN).map(|t| (t.town.mTownID, t.town.mValue))), Some((2, 90)));

        // Retiring the companion town during `run_with_in` only retires `first`'s companion.
        AreaEdit::<EeTownFields>::Update(TOWN).run_with_in(
            first,
            |w| w.towns().get(COMPANION).map(|t| t.town),
            |_, fields, _, companion| {
                AreaEdit::<EeTownFields>::Delete(COMPANION).run_in(first, |_, _, _| ());
                fields.mValue = companion.unwrap().mValue;
            },
        );
        assert_eq!(first.inspect(|w| w.towns().get(TOWN).map(|t| t.town.mValue)), Some(15));
        assert!(first.inspect(|w| w.towns().get(COMPANION).is_none()));
        assert_eq!(second.inspect(|w| w.towns().get(COMPANION).map(|t| t.town.mValue)), Some(95));

        // Nested deletion + slot recycling on `first`'s herd rejects the outer merge and keeps `second` intact.
        let replacement = AreaEdit::<EeHerdFields>::TimedUpdate(HERD).run_in(first, |_, outer, _| {
            outer.mBirthTimer = 777;
            AreaEdit::<EeHerdFields>::Delete(HERD).run_in(first, |_, _, _| ());
            AreaEdit::<EeHerdFields>::Create(9).run_in(first, |new_h, inner, _| {
                inner.mBirthTimer = 333;
                new_h
            })
        });
        assert_eq!(first.inspect(|w| w.areas().herd_fields(replacement).map(|h| h.mBirthTimer)), Some(333));
        assert_eq!(second.inspect(|w| w.areas().herd_fields(HERD).map(|h| h.mBirthTimer)), Some(900));
    }
}
