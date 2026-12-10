//! The plain members of the placement ghost and the complex doppelganger as Rust records the C++ classes derive from
//! (units round 10): `class EEGhostUnit : public EeUnitsGhostFields` (ee/EEGhostUnit.h) and `class
//! EEComplexDoppelganger : public EEDoppelganger, public EeUnitsComplexDopFields` (ee/EEComplexDoppelganger.h). The
//! fields keep their C++ names, types (`c_long`/`c_ulong` are the C++ `long`/`unsigned long`) and order, so no C++
//! reader changed; the transformations stay C++ members. The pointers are typed `class X*` in C++ (rust/cbindgen.toml's
//! renames, as for the unit records: ee_sim world unit_fields.rs).

#![allow(non_snake_case)]

use crate::ids::{ClassId, DoppelgangerId, GhostId};
use crate::units::player_objects::{HumanPlayerHandle, UnitPtrHandle};
use crate::world::unit_class_fields::GraphicObjectHandle;

/// `EEGhostUnit`'s plain members (first field of [`GhostObj`], followed by `transformation`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsGhostFields {
    /// the footprint's ground heights (Reset zeroes them)
    pub mHeights: [f32; 144],
    pub mTileX: i32,
    pub mTileY: i32,
    pub mFrame: i32,
    /// 7 after Reset
    pub mAnimation: i32,
    pub mPlayer: HumanPlayerHandle,
    /// `gUnitClassTable[inUnitClass]`
    pub mUnitClass: Option<ClassId>,
    pub mUnitSet: i32,
    /// per footprint tile: placeable (UpdateFootprint fills it with mCanPlace; Reset clears it)
    pub mFootprint: [[bool; 12]; 12],
    pub mCanPlace: bool,
    pub mNoMedia: bool,
    pub mU332: i16,
}

/// `EEDoppelganger`'s members (first field of [`DoppelgangerObj`], followed by [`EeUnitsComplexDopFields`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsDopFields {
    /// the tile it stands on (dense index in `Map::tiles`)
    pub mTile: Option<u32>,
    /// referenced; its id between Load and RepairPointers
    pub mUnit: UnitPtrHandle,
    /// the player who sees it; its index between Load and RepairPointers
    pub mPlayer: HumanPlayerHandle,
    /// the kind tag (units round 19: was the vtable): an `EEComplexDoppelganger` (its constructor sets it, its
    /// destructor clears it before `~EEDoppelganger`); dop_calls.rs matches it
    pub mIsComplex: bool,
}

impl EeUnitsGhostFields {
    /// Transitional handle of `mUnitClass` (0 when none).
    pub fn class_handle(&self) -> u64 {
        let Some(cid) = self.mUnitClass else { return 0 };
        crate::world::game_hooks::with_world(|w| w.class(cid).map_or(0, crate::world::unit_class::UnitClass::as_handle))
    }

    /// Sets `mUnitClass` from a transitional `UnitClass` handle (0 clears it).
    pub fn set_class_handle(&mut self, handle: u64) {
        self.mUnitClass = if handle == 0 {
            None
        } else {
            crate::world::game_hooks::with_world(|w| w.unit_classes().id_of_handle(handle))
        };
    }
}

impl EeUnitsDopFields {
    /// Transitional handle of `mTile` (0 when none).
    pub fn tile_handle(&self) -> u64 {
        let Some(idx) = self.mTile else { return 0 };
        crate::world::game_hooks::with_world(|w| {
            w.map().and_then(|m| m.tile_by_array_index(idx as usize)).map_or(0, crate::world::map::Tile::as_handle)
        })
    }

    /// Sets `mTile` from a transitional tile handle (0 clears it).
    pub fn set_tile_handle(&mut self, handle: u64) {
        self.mTile = if handle == 0 {
            None
        } else {
            crate::world::game_hooks::with_world(|w| w.map().and_then(|m| m.array_index_of_handle(handle)))
        };
    }
}

/// `EEComplexDoppelganger`'s plain members and its `mTransformation`, the unit's location.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsComplexDopFields {
    pub mModel: GraphicObjectHandle,
    /// the unit's animation
    pub mAnimation: u32,
    /// the unit's model scale
    pub mScale: f32,
    /// the hit points, bit 31 the built flag
    pub mPackedHitPoints: i32,
    pub mTileX: i32,
    pub mTileY: i32,
    /// the unit's model frame
    pub mFrame: u32,
    pub mIsFoundation: bool,
    /// the unit's location (units round 18: was the class's C++ member; Initialize, GetTransformation)
    pub mTransformation: ee_base::math::types::GeTransformation,
}

impl Default for EeUnitsGhostFields {
    fn default() -> Self {
        Self {
            mHeights: [0.0; 144],
            mTileX: 0,
            mTileY: 0,
            mFrame: 0,
            mAnimation: 0,
            mPlayer: HumanPlayerHandle::NONE,
            mUnitClass: None,
            mUnitSet: 0,
            mFootprint: [[false; 12]; 12],
            mCanPlace: false,
            mNoMedia: false,
            mU332: 0,
        }
    }
}

impl Default for EeUnitsComplexDopFields {
    fn default() -> Self {
        Self {
            mModel: GraphicObjectHandle::NONE,
            mAnimation: 0,
            mScale: 0.0,
            mPackedHitPoints: 0,
            mTileX: 0,
            mTileY: 0,
            mFrame: 0,
            mIsFoundation: false,
            mTransformation: ee_base::math::types::GeTransformation { m: [[0.0; 4]; 4] },
        }
    }
}

impl Default for EeUnitsDopFields {
    fn default() -> Self {
        Self { mTile: None, mUnit: UnitPtrHandle::NONE, mPlayer: HumanPlayerHandle::NONE, mIsComplex: false }
    }
}

/// Rust-owned `EEDoppelganger` / `EEComplexDoppelganger` (its base record, then the complex one's).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DoppelgangerObj {
    pub base: EeUnitsDopFields,
    pub complex: EeUnitsComplexDopFields,
}

/// The doppelganger an integer handle names (the doppelganger managers' and units' integer channels carry a
/// [`DoppelgangerId`] as its `to_raw`): checked, None for 0 or a handle that never named one.
pub fn doppelganger_id(handle: u64) -> Option<DoppelgangerId> {
    DoppelgangerId::from_raw(handle)
}

/// Allocates a Rust-owned [`DoppelgangerObj`] in [`World`](crate::world::World) and returns its integer handle
/// (the id's `to_raw`).
pub fn new_doppelganger(is_complex: bool) -> u64 {
    let mut obj = DoppelgangerObj::default();
    obj.base.mIsComplex = is_complex;
    crate::world::game_hooks::with_world_mut(|w| w.register_doppelganger(obj)).to_raw()
}

/// Shared checked access to a live [`DoppelgangerObj`] by handle.
pub fn with_doppelganger<R>(handle: u64, f: impl FnOnce(&DoppelgangerObj) -> R) -> Option<R> {
    let id = doppelganger_id(handle)?;
    crate::world::game_hooks::with_world(|w| w.doppelganger(id).map(f))
}

/// Mutable checked access to a live [`DoppelgangerObj`] by handle.
pub fn with_doppelganger_mut<R>(handle: u64, f: impl FnOnce(&mut DoppelgangerObj) -> R) -> Option<R> {
    let id = doppelganger_id(handle)?;
    crate::world::game_hooks::with_world_mut(|w| w.doppelganger_mut(id).map(f))
}

/// Sets the doppelganger `handle`'s tile (`mTile`) from a tile handle (0, or a tile off the map, clears it).
pub fn set_doppelganger_tile(handle: u64, tile: u64) {
    let Some(id) = doppelganger_id(handle) else { return };
    crate::world::game_hooks::with_world_mut(|w| {
        let index = if tile == 0 { None } else { w.map().and_then(|m| m.array_index_of_handle(tile)) };
        if let Some(d) = w.doppelganger_mut(id) {
            d.base.mTile = index;
        }
    });
}

/// Removes and returns a live [`DoppelgangerObj`] by handle.
pub fn remove_doppelganger(handle: u64) -> Option<DoppelgangerObj> {
    let id = doppelganger_id(handle)?;
    crate::world::game_hooks::with_world_mut(|w| w.remove_doppelganger(id))
}

/// Rust-owned `EEGhostUnit` (its record, then its transformation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GhostObj {
    pub fields: EeUnitsGhostFields,
    pub transformation: ee_base::math::types::GeTransformation,
}

impl Default for GhostObj {
    fn default() -> Self {
        Self { fields: EeUnitsGhostFields::default(), transformation: ee_base::math::types::GeTransformation::IDENTITY }
    }
}

/// The ghost an integer handle names (the ghost hosts' integer channels carry a [`GhostId`] as its `to_raw`):
/// checked, None for 0 or a handle that never named one.
pub fn ghost_id(handle: u64) -> Option<GhostId> {
    GhostId::from_raw(handle)
}

/// Allocates a Rust-owned [`GhostObj`] in [`World`](crate::world::World) and returns its integer handle (the id's
/// `to_raw`).
pub fn new_ghost() -> u64 {
    crate::world::game_hooks::with_world_mut(|w| w.register_ghost(GhostObj::default())).to_raw()
}

/// Shared checked access to a live [`GhostObj`] by handle.
pub fn with_ghost<R>(handle: u64, f: impl FnOnce(&GhostObj) -> R) -> Option<R> {
    let id = ghost_id(handle)?;
    crate::world::game_hooks::with_world(|w| w.ghost(id).map(f))
}

/// Mutable checked access to a live [`GhostObj`] by handle.
pub fn with_ghost_mut<R>(handle: u64, f: impl FnOnce(&mut GhostObj) -> R) -> Option<R> {
    let id = ghost_id(handle)?;
    crate::world::game_hooks::with_world_mut(|w| w.ghost_mut(id).map(f))
}

/// Removes and returns a live [`GhostObj`] by handle.
pub fn remove_ghost(handle: u64) -> Option<GhostObj> {
    let id = ghost_id(handle)?;
    crate::world::game_hooks::with_world_mut(|w| w.remove_ghost(id))
}

/// The C++ classes these records point to (opaque; `class EEPlayer`, `class EEGraphicObject` in the generated header).
pub struct EeCxxPlayer {
    _opaque: [u8; 0],
}
pub struct EeCxxGraphicObject {
    _opaque: [u8; 0],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn the_records_have_the_c_layout_of_their_members() {
        let ptr = size_of::<usize>();
        assert_eq!(offset_of!(EeUnitsComplexDopFields, mAnimation), ptr);
        assert!(offset_of!(EeUnitsComplexDopFields, mIsFoundation) > offset_of!(EeUnitsComplexDopFields, mFrame));
    }

    #[test]
    fn the_defaults_are_zero_and_null() {
        let (g, d) = (EeUnitsGhostFields::default(), EeUnitsComplexDopFields::default());
        assert!(g.mPlayer.is_null() && g.mUnitClass.is_none() && d.mModel.is_null());
        assert!(g.mHeights.iter().all(|h| *h == 0.0) && !g.mFootprint[11][11] && d.mPackedHitPoints == 0);
    }

    #[test]
    fn world_owns_doppelgangers_and_ghosts() {
        let mut w = crate::world::World::new();
        let mut dop = DoppelgangerObj::default();
        dop.base.mIsComplex = true;
        let dh = w.register_doppelganger(dop);
        assert_eq!(w.doppelganger(dh).map(|d| d.base.mIsComplex), Some(true));
        w.doppelganger_mut(dh).unwrap().complex.mTileX = 12;
        assert_eq!(w.doppelganger(dh).map(|d| d.complex.mTileX), Some(12));
        assert!(w.remove_doppelganger(dh).is_some());
        assert!(w.doppelganger(dh).is_none());

        let gh = w.register_ghost(GhostObj::default());
        w.ghost_mut(gh).unwrap().fields.mCanPlace = true;
        assert_eq!(w.ghost(gh).map(|g| g.fields.mCanPlace), Some(true));
        assert!(w.remove_ghost(gh).is_some());
        assert!(w.ghost(gh).is_none());
    }
}
