//! `EEPlayer`'s pointer members (and, round 6, its two colours) as a Rust record ([`EeUnitsPlayerObjects`], the data records pilot, player/tech
//! round 5): the fourth record base of `class EEPlayer` (ee/EEPlayer.h), after [`EeUnitsRtsPlayerFields`],
//! [`EeUnitsPlayerSaved`] and [`EeUnitsPlayerFields`] (world player_fields.rs). The members keep their C++ names,
//! types (cbindgen writes the opaque `EeCxx*` as `class X`) and order; C++ reads and writes them as before.
//!
//! [`EePlayerHead`] is the start of every `EEPlayer` (the vtable pointer, then the four record bases): Rust reads a
//! player's records through it instead of registered offsets. `EEWorldLayout.cpp` checks at start-up that the
//! compiler put the bases where the head says (`ee_world_record_bases_check`, world heads.rs).

#![allow(non_snake_case)]

use super::atc::EeUnitsAtc;
use super::group_obj::EeUnitsPlayerGroups;
use super::player_lists::EeUnitsPlayerLists;
use crate::tech::nodes::EeCxxTechTree;
use crate::units::obj_fields::EeCxxPlayer;
use crate::world::unit_fields::{
    EeCxxComputerPlayer, EeCxxGroup, EeCxxRtsUnit, EeCxxSelectedGroup, EeCxxUnit, EeCxxUnitClassUpgrade, EeCxxUnitSet,
};
use ee_base::math::types::GeColor;
use ee_base::ustring::{EeUString, EeUStringObj, EeUWideString, EeUWideStringObj};

/// The saved (hot-key) groups: one per digit key and the extra ones (`mGroups`)
pub const EE_UNITS_PLAYER_HOT_KEY_GROUPS: usize = 20;
/// The air traffic controls, one per airport kind (`mAirTraffic`, indexed by a class's `mAirTrafficType - 1`)
pub const EE_UNITS_PLAYER_AIR_TRAFFIC: usize = 4;

pub(crate) use crate::world::unit_class_fields::define_opaque_handle as define_player_handle;

define_player_handle! {
    /// Opaque handle to a player's linked `EEUnit` (`mFirstUnit`, `mLastUnit`).
    UnitPtrHandle => EeCxxUnit;
    /// Opaque handle to `EeUnitsPlayerLists`.
    PlayerListsHandle => EeUnitsPlayerLists;
    /// Opaque handle to `EeUnitsPlayerGroups`.
    PlayerGroupsHandle => EeUnitsPlayerGroups;
    /// Opaque handle to a player hot-key `EEGroup`.
    GroupHandle => EeCxxGroup;
    /// Opaque handle to a `EEComputerPlayer`.
    ComputerPlayerHandle => EeCxxComputerPlayer;
    /// Opaque handle to a human `EEPlayer`.
    HumanPlayerHandle => EeCxxPlayer;
    /// Opaque handle to a `EESelectedGroup`.
    SelectedGroupHandle => EeCxxSelectedGroup;
    /// Opaque handle to a `EEUnitSet`.
    UnitSetHandle => EeCxxUnitSet;
    /// Opaque handle to an `EeUnitsAtc`.
    AtcHandle => EeUnitsAtc;
    /// Opaque handle to a `EETechTree`.
    TechTreeHandle => EeCxxTechTree;
    /// Opaque handle to an `RTSUnit` (`mViewedUnit`, `mSelectedViewedUnit`).
    RtsUnitHandle => EeCxxRtsUnit;
    /// Opaque handle to the player's `mUnitClassUpgrades` array.
    UnitClassUpgradesHandle => *mut EeCxxUnitClassUpgrade;
    /// `Send`-safe transparent handle to a `UString` record (same layout as [`EeUStringObj`]).
    UStringHandle => EeUString;
    /// `Send`-safe transparent handle to a `UWideString` record (same layout as [`EeUWideStringObj`]).
    UWideStringHandle => EeUWideString;
}

impl UStringHandle {
    /// Null (unallocated) handle.
    #[inline]
    pub const fn null() -> Self {
        Self::NONE
    }

    /// Builds a temporary [`EeUStringObj`] view (same pointer, no ownership change).
    #[inline]
    pub fn as_obj(self) -> EeUStringObj {
        EeUStringObj { rec: self.as_ptr() }
    }

    /// `GetLength()`.
    #[inline]
    pub fn length(self) -> u32 {
        self.as_obj().length()
    }

    /// Copies the text bytes up to the NUL terminator (empty for a NULL handle).
    #[inline]
    pub fn bytes_vec(self) -> Vec<u8> {
        self.as_obj().bytes().to_vec()
    }

    /// Runs `f` with a shared reference to the underlying record, if non-null.
    #[inline]
    pub fn with_record<R>(self, f: impl FnOnce(&EeUString) -> R) -> Option<R> {
        self.as_obj().as_record().map(f)
    }

    /// Runs `f` with a mutable reference to the underlying record, if non-null.
    #[inline]
    pub fn with_record_mut<R>(&mut self, f: impl FnOnce(&mut EeUString) -> R) -> Option<R> {
        self.as_obj().as_record_mut().map(f)
    }

    /// Assigns a Rust `&str` if the handle is non-null.
    #[inline]
    pub fn assign_str(&mut self, source: &str) {
        self.as_obj().assign_str(source);
    }
}

impl UWideStringHandle {
    /// Null (unallocated) handle.
    #[inline]
    pub const fn null() -> Self {
        Self::NONE
    }

    /// Allocates a new empty `UWideString` record.
    #[inline]
    pub fn new() -> Self {
        Self::from_ptr(EeUWideStringObj::new().rec)
    }

    /// Allocates a new `UWideString` record initialized with `bytes`.
    #[inline]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self::from_ptr(EeUWideStringObj::from_bytes(bytes).rec)
    }

    /// Builds a temporary [`EeUWideStringObj`] view (same pointer, no ownership change).
    #[inline]
    pub fn as_obj(self) -> EeUWideStringObj {
        EeUWideStringObj { rec: self.as_ptr() }
    }

    /// `GetLength()`.
    #[inline]
    pub fn length(self) -> u32 {
        self.as_obj().length()
    }

    /// Copies the text bytes up to the NUL terminator (empty for a NULL handle).
    #[inline]
    pub fn bytes_vec(self) -> Vec<u8> {
        self.as_obj().bytes().to_vec()
    }

    /// `GetString()` pointer (C string, NULL for an unallocated handle).
    #[inline]
    pub fn string(self) -> *const core::ffi::c_char {
        self.as_obj().string()
    }

    /// Runs `f` with a shared reference to the underlying record, if non-null.
    #[inline]
    pub fn with_record<R>(self, f: impl FnOnce(&EeUWideString) -> R) -> Option<R> {
        self.as_obj().as_record().map(f)
    }

    /// Runs `f` with a mutable reference to the underlying record, if non-null.
    #[inline]
    pub fn with_record_mut<R>(&mut self, f: impl FnOnce(&mut EeUWideString) -> R) -> Option<R> {
        self.as_obj().as_record_mut().map(f)
    }

    /// Deep-copies the underlying `UWideString` record.
    #[inline]
    pub fn clone_handle(&self) -> Self {
        Self::from_ptr(self.as_obj().clone_handle().rec)
    }

    /// Clears the underlying `UWideString` contents without freeing the record.
    #[inline]
    pub fn clear(&mut self) {
        self.as_obj().clear();
    }

    /// `operator=(const UWideString&)`.
    #[inline]
    pub fn assign(&mut self, src: &Self) {
        self.as_obj().assign(&src.as_obj());
    }

    /// Assigns from an [`EeUWideStringObj`] handle.
    #[inline]
    pub fn assign_obj(&mut self, src: &EeUWideStringObj) {
        self.as_obj().assign(src);
    }

    /// Assigns a Rust `&str` if the handle is non-null.
    #[inline]
    pub fn assign_str(&mut self, source: &str) {
        self.as_obj().assign_str(source);
    }

    /// Assigns a byte slice if the handle is non-null.
    #[inline]
    pub fn assign_bytes(&mut self, source: &[u8]) {
        self.as_obj().assign_bytes(source);
    }
}

/// `EEPlayer`'s plain handle members.
#[derive(Clone, Debug, PartialEq)]
pub struct EeUnitsPlayerObjects {
    /// its units, linked through `RTSUnit::mNext` (`RTSPlayer::RemoveKilledUnits` fixes both ends)
    pub mFirstUnit: UnitPtrHandle,
    pub mLastUnit: UnitPtrHandle,
    /// the private lists (player_lists.rs; made by the constructors, freed by the destructor)
    pub mLists: PlayerListsHandle,
    /// the running, pending and finished groups (group_obj.rs; made by the constructors, freed by the destructor)
    pub mGroupLists: PlayerGroupsHandle,
    /// the saved (hot-key) groups, indexed by a byte
    pub mGroups: [GroupHandle; EE_UNITS_PLAYER_HOT_KEY_GROUPS],
    /// non-null for a computer player (its `EEComputerPlayer`), for a human player (itself; player/tech round 9:
    /// EEHumanPlayer is folded into EEPlayer)
    pub mComputerPlayer: ComputerPlayerHandle,
    pub mHumanPlayer: HumanPlayerHandle,
    /// the selection the messages act on, the selected group
    pub mActiveGroup: SelectedGroupHandle,
    pub mSelectedGroup: SelectedGroupHandle,
    /// the unit types its healing heals (`ComputeLoadDistance`)
    pub mHealedUnitSet: UnitSetHandle,
    /// the air traffic controls (atc.rs)
    pub mAirTraffic: [AtcHandle; EE_UNITS_PLAYER_AIR_TRAFFIC],
    /// its tech tree
    pub mTechnologies: TechTreeHandle,
    /// the unit the interface views, and the selected one (referenced)
    pub mViewedUnit: RtsUnitHandle,
    pub mSelectedViewedUnit: RtsUnitHandle,
    /// the player's colour (saved; `SetColor`), and its shade (0.6 of it): `GEColor`s, (1, 1, 1) as constructed
    pub mColor: GeColor,
    pub mShadeColor: GeColor,
    /// one stats object per unit class (`mUnitClassUpgrades[i]`, `EEUnitClassUpgrade*`; was a `std::vector`),
    /// resized by `Reset` and cleared on destroy.
    pub upgrades: Vec<u64>,
}

/// `GEColor()`: (1, 1, 1)
const WHITE: GeColor = GeColor { red: 1.0, green: 1.0, blue: 1.0 };

impl Default for EeUnitsPlayerObjects {
    /// every handle null, the colours white (the constructors' state before `Reset`)
    fn default() -> Self {
        EeUnitsPlayerObjects {
            mFirstUnit: UnitPtrHandle::NONE,
            mLastUnit: UnitPtrHandle::NONE,
            mLists: PlayerListsHandle::NONE,
            mGroupLists: PlayerGroupsHandle::NONE,
            mGroups: [GroupHandle::NONE; EE_UNITS_PLAYER_HOT_KEY_GROUPS],
            mComputerPlayer: ComputerPlayerHandle::NONE,
            mHumanPlayer: HumanPlayerHandle::NONE,
            mActiveGroup: SelectedGroupHandle::NONE,
            mSelectedGroup: SelectedGroupHandle::NONE,
            mHealedUnitSet: UnitSetHandle::NONE,
            mAirTraffic: [AtcHandle::NONE; EE_UNITS_PLAYER_AIR_TRAFFIC],
            mTechnologies: TechTreeHandle::NONE,
            mViewedUnit: RtsUnitHandle::NONE,
            mSelectedViewedUnit: RtsUnitHandle::NONE,
            mColor: WHITE,
            mShadeColor: WHITE,
            upgrades: Vec::new(),
        }
    }
}

/// `EEPlayer`'s strings (player/tech round 7).
#[repr(C)]
#[derive(Debug)]
pub struct EeUnitsPlayerNames {
    /// the player's name (saved; the chat log compares senders with it)
    pub mName: UWideStringHandle,
    /// the civilization file it plays (saved)
    pub mCivilizationFile: UStringHandle,
    /// a human player's own name ("" as made; was EEHumanPlayer's member: the network's player name)
    pub mHumanName: UWideStringHandle,
}

impl Default for EeUnitsPlayerNames {
    /// null handles (no text: the test fakes' state; the constructors make the records)
    fn default() -> Self {
        EeUnitsPlayerNames {
            mName: UWideStringHandle::null(),
            mCivilizationFile: UStringHandle::null(),
            mHumanName: UWideStringHandle::null(),
        }
    }
}

/// `RTSUnitBucket`: the first unit of the bucket's chain and its count.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRtsUnitBucket {
    pub first: usize,
    pub count: u32,
}

/// `EEPlayer::mUnitBuckets`: the units whose id & 0x7f is the bucket's index (a head's member type: one name).
pub type EePlayerUnitBuckets = [EeRtsUnitBucket; EE_UNITS_PLAYER_UNIT_BUCKETS];

/// The number of `EEPlayer::mUnitBuckets`.
pub const EE_UNITS_PLAYER_UNIT_BUCKETS: usize = 128;

/// Player `p`'s unit buckets (`mUnitBuckets`, its head's member: ee_game rts units.rs).
pub fn buckets_of(p: usize) -> *mut EeRtsUnitBucket {
    p.wrapping_add(std::mem::offset_of!(EePlayerHead, buckets)) as *mut EeRtsUnitBucket
}

/// Player `p`'s civilization (`&mCivilization`, an `EECivilization*`: its record is the class).
pub fn civilization_of(p: u64) -> *mut crate::units::player_civ::EeGameCivFields {
    (p as usize).wrapping_add(std::mem::offset_of!(EePlayerHead, civilization)) as *mut _
}

/// Player `p`'s statistics (`&mSavedGroups`, an `EEPlayerStatistics*`: its record is the class).
pub fn statistics_of(p: u64) -> *mut crate::units::player_stats::EeUnitsPlayerStatistics {
    (p as usize).wrapping_add(std::mem::offset_of!(EePlayerHead, statistics)) as *mut _
}

/// Player `p`'s strings in place.
pub fn names_of(p: u64) -> *mut EeUnitsPlayerNames {
    (p as usize).wrapping_add(std::mem::offset_of!(EePlayerHead, names)) as *mut EeUnitsPlayerNames
}

/// The start of an `EEPlayer`: its vtable pointer, then the five record bases (world heads.rs `PlayerHead`, which
/// `EEWorldLayoutRegister` checks at start-up).
pub use crate::world::heads::PlayerHead as EePlayerHead;

/// Player `p`'s head (`p` an `EEPlayer*` address, a [`crate::world::PlayerView`]'s handle).
pub fn head_of(p: u64) -> *mut EePlayerHead {
    p as usize as *mut EePlayerHead
}

/// Player `p`'s pointer members in place.
pub fn objects_of(p: u64) -> *mut EeUnitsPlayerObjects {
    (p as usize).wrapping_add(std::mem::offset_of!(EePlayerHead, objects)) as *mut EeUnitsPlayerObjects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_player_objects_have_white_colors() {
        let o = EeUnitsPlayerObjects::default();
        assert_eq!(o.mColor, WHITE);
        assert_eq!(o.mShadeColor, WHITE);
        assert!(o.mFirstUnit.is_null());
        assert!(o.mComputerPlayer.is_null());
    }
}
