//! The plain members of the placement ghost and the complex doppelganger as Rust records the C++ classes derive from
//! (units round 10): `class EEGhostUnit : public EeUnitsGhostFields` (ee/EEGhostUnit.h) and `class
//! EEComplexDoppelganger : public EEDoppelganger, public EeUnitsComplexDopFields` (ee/EEComplexDoppelganger.h). The
//! fields keep their C++ names, types (`c_long`/`c_ulong` are the C++ `long`/`unsigned long`) and order, so no C++
//! reader changed; the transformations stay C++ members. The pointers are typed `class X*` in C++ (rust/cbindgen.toml's
//! renames, as for the unit records: ee_sim world unit_fields.rs).

#![allow(non_snake_case)]

use crate::world::unit_fields::{EeCxxRtsTile, EeCxxUnit, EeCxxUnitClass};

/// `EEGhostUnit`'s plain members (its first base, at offset 0 since units round 19; its `mTransformation` follows the
/// record).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsGhostFields {
    /// the footprint's ground heights (Reset zeroes them)
    pub mHeights: [f32; 144],
    pub mTileX: i32,
    pub mTileY: i32,
    pub mFrame: i32,
    /// 7 after Reset
    pub mAnimation: i32,
    pub mPlayer: *mut EeCxxPlayer,
    /// `gUnitClassTable[inUnitClass]`
    pub mUnitClass: *mut EeCxxUnitClass,
    pub mUnitSet: i32,
    /// per footprint tile: placeable (UpdateFootprint fills it with mCanPlace; Reset clears it)
    pub mFootprint: [[bool; 12]; 12],
    pub mCanPlace: bool,
    pub mNoMedia: bool,
    pub mU332: i16,
}

/// `EEDoppelganger`'s members (units round 15): `class EEDoppelganger : public EeUnitsDopFields`, the record at
/// offset 0 (units round 19: no vtable, the FSRestorable base gone; EEComplexUnit.cpp asserts it). Every doppelganger
/// handle is its `EEDoppelganger*` (the first base of `EEComplexDoppelganger`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsDopFields {
    /// the tile it stands on
    pub mTile: *mut EeCxxRtsTile,
    /// referenced; its id between Load and RepairPointers
    pub mUnit: *mut EeCxxUnit,
    /// the player who sees it; its index between Load and RepairPointers
    pub mPlayer: *mut EeCxxPlayer,
    /// the kind tag (units round 19: was the vtable): an `EEComplexDoppelganger` (its constructor sets it, its
    /// destructor clears it before `~EEDoppelganger`); dop_calls.rs matches it
    pub mIsComplex: bool,
}

impl EeUnitsDopFields {
    /// The record of the doppelganger `handle` (an `EEDoppelganger*`).
    pub fn of(handle: u64) -> *mut EeUnitsDopFields {
        handle as usize as *mut EeUnitsDopFields
    }
}

impl EeUnitsComplexDopFields {
    /// The record of the complex doppelganger `handle` (an `EEDoppelganger*`): the second base, right after
    /// `EEDoppelganger` (its [`EeUnitsDopFields`]; EEComplexUnit.cpp asserts it).
    pub fn of(handle: u64) -> *mut EeUnitsComplexDopFields {
        let at = std::mem::size_of::<EeUnitsDopFields>();
        (handle as usize + at.next_multiple_of(std::mem::align_of::<EeUnitsComplexDopFields>()))
            as *mut EeUnitsComplexDopFields
    }
}

/// `EEComplexDoppelganger`'s plain members and its `mTransformation`, the unit's location.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsComplexDopFields {
    pub mModel: *mut EeCxxGraphicObject,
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
            mPlayer: std::ptr::null_mut(),
            mUnitClass: std::ptr::null_mut(),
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
            mModel: std::ptr::null_mut(),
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
        let long = size_of::<i32>();
        let ptr = size_of::<usize>();
        assert_eq!(offset_of!(EeUnitsGhostFields, mTileX), 144 * 4);
        assert_eq!(offset_of!(EeUnitsGhostFields, mPlayer), (144 * 4 + 4 * long).next_multiple_of(ptr));
        let footprint = offset_of!(EeUnitsGhostFields, mFootprint);
        assert_eq!(offset_of!(EeUnitsGhostFields, mCanPlace), footprint + 144);
        assert_eq!(offset_of!(EeUnitsGhostFields, mU332), footprint + 146);
        assert_eq!(offset_of!(EeUnitsComplexDopFields, mAnimation), ptr);
        assert_eq!((offset_of!(EeUnitsDopFields, mPlayer), size_of::<EeUnitsDopFields>()), (2 * ptr, 4 * ptr));
        assert!(offset_of!(EeUnitsComplexDopFields, mIsFoundation) > offset_of!(EeUnitsComplexDopFields, mFrame));
    }

    #[test]
    fn the_defaults_are_zero_and_null() {
        let (g, d) = (EeUnitsGhostFields::default(), EeUnitsComplexDopFields::default());
        assert!(g.mPlayer.is_null() && g.mUnitClass.is_null() && d.mModel.is_null());
        assert!(g.mHeights.iter().all(|h| *h == 0.0) && !g.mFootprint[11][11] && d.mPackedHitPoints == 0);
    }
}
