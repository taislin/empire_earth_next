//! Typed identifiers for simulation objects (Phase 3 object model).
//!
//! Every simulation family has its own strongly typed id newtype:
//! - [`ClassId`]: fixed unit-class table index (`u16`), no generation.
//! - [`PlayerId`]: fixed player slot (`0..17`), no generation.
//! - [`TilePos`]: map tile coordinates (`x: u16, y: u16`).
//! - [`UnitId`], [`GoalId`], [`GroupId`], [`AreaId`], [`EffectId`]: generational `{ index: u32, gen: u32 }` arena keys
//!   implementing [`ArenaKey`].
//! - [`SavedUnitId`]: serialized/network unit id (`player << 24 | seq`), never reused in a game.
//!
//! Ids are `Copy`, `Clone`, `Eq`, `PartialEq`, `Ord`, `PartialOrd`, `Hash`, `Debug`, and never convert to or from raw
//! pointers.

use core::fmt;
use core::hash::Hash;

/// Trait implemented by generational arena keys (`{ index: u32, gen: u32 }`).
pub trait ArenaKey: Copy + Clone + Eq + PartialEq + Ord + PartialOrd + Hash + fmt::Debug {
    /// Construct a key from its slot index and generation counter.
    fn from_parts(index: u32, gen: u32) -> Self;
    /// Slot index inside the owning [`crate::arena::Arena`].
    fn index(self) -> u32;
    /// Generation counter for stale-key detection.
    fn gen(self) -> u32;
}

/// Unit class table index (`gUnitClassTable`), fixed after load.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct ClassId(u16);

impl ClassId {
    /// Creates a `ClassId` from a table index.
    pub const fn new(index: u16) -> Self {
        Self(index)
    }

    /// Returns the index as `usize` for slice indexing.
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the raw `u16` index.
    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// Unit behavior table index (`EEUnitBehavior::sTable` / `dbunitbehavior.dat`), fixed after load.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct BehaviorId(u8);

impl BehaviorId {
    /// Creates a `BehaviorId` from a table index.
    pub const fn new(index: u8) -> Self {
        Self(index)
    }

    /// Creates a `BehaviorId` from a `usize` table index if it fits in `u8`.
    pub const fn from_index(index: usize) -> Option<Self> {
        if index <= u8::MAX as usize {
            Some(Self(index as u8))
        } else {
            None
        }
    }

    /// Returns the index as `usize` for table lookup.
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the raw `u8` index.
    pub const fn raw(self) -> u8 {
        self.0
    }
}

/// Player slot index (`0..17`), matching `RTSWorld::mPlayers`.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct PlayerId(u8);

impl PlayerId {
    /// Total number of fixed player slots in a world (`EE_WORLD_PLAYER_SLOTS`).
    pub const MAX_SLOTS: usize = 17;

    /// Creates a `PlayerId` if `slot < MAX_SLOTS`, otherwise `None`.
    pub const fn new(slot: u8) -> Option<Self> {
        if (slot as usize) < Self::MAX_SLOTS {
            Some(Self(slot))
        } else {
            None
        }
    }

    /// Creates a `PlayerId` from a `usize` slot index if `< MAX_SLOTS`.
    pub const fn from_index(index: usize) -> Option<Self> {
        if index < Self::MAX_SLOTS {
            Some(Self(index as u8))
        } else {
            None
        }
    }

    /// Returns the slot index as `usize`.
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the raw `u8` slot index.
    pub const fn raw(self) -> u8 {
        self.0
    }
}

/// Tile coordinate on the map grid.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default)]
pub struct TilePos {
    pub x: u16,
    pub y: u16,
}

impl TilePos {
    /// Creates a tile position at `(x, y)`.
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }

    /// Row-major index into a map of `width` tiles per row.
    pub const fn linear_index(self, width: usize) -> usize {
        self.y as usize * width + self.x as usize
    }
}

/// Serialized/network unit identity (`player << 24 | seq`), never reused within a game.
///
/// The in-memory arena key is [`UnitId`]; `World` maps `SavedUnitId` <-> `UnitId` and rebuilds the map on load.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct SavedUnitId(u32);

impl SavedUnitId {
    /// Creates a `SavedUnitId` from its wire/save `u32` representation.
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Builds a `SavedUnitId` from its owning player slot and 24-bit per-player sequence number.
    pub const fn from_parts(player: PlayerId, sequence: u32) -> Self {
        Self(((player.raw() as u32) << 24) | (sequence & 0x00FF_FFFF))
    }

    /// Returns the raw `u32` value.
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns the raw high byte (owning player slot).
    pub const fn player_slot(self) -> u8 {
        (self.0 >> 24) as u8
    }

    /// Returns the owning [`PlayerId`] if the high byte is a valid player slot.
    pub const fn player(self) -> Option<PlayerId> {
        PlayerId::new(self.player_slot())
    }

    /// Returns the 24-bit per-player sequence number.
    pub const fn sequence(self) -> u32 {
        self.0 & 0x00FF_FFFF
    }
}

macro_rules! define_generational_id {
    ($($(#[$meta:meta])* $name:ident;)*) => {
        $(
            $(#[$meta])*
            #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
            pub struct $name {
                index: u32,
                gen: u32,
            }

            impl $name {
                /// Constructs a key from its slot index and generation counter.
                pub const fn from_parts(index: u32, gen: u32) -> Self {
                    Self { index, gen }
                }

                /// Slot index in the owning arena.
                pub const fn index(self) -> u32 {
                    self.index
                }

                /// Slot index as `usize`.
                pub const fn slot_index(self) -> usize {
                    self.index as usize
                }

                /// Generation counter for stale-key detection.
                pub const fn gen(self) -> u32 {
                    self.gen
                }

                /// Packs this key into a non-zero `u64` handle (`gen << 32 | index`) for transitional callers.
                pub const fn to_raw(self) -> u64 {
                    ((self.gen as u64) << 32) | (self.index as u64)
                }

                /// Unpacks a `u64` handle into a key, returning `None` when `gen == 0` (including `0`).
                pub const fn from_raw(raw: u64) -> Option<Self> {
                    let gen = (raw >> 32) as u32;
                    if gen == 0 {
                        None
                    } else {
                        Some(Self { index: raw as u32, gen })
                    }
                }
            }

            impl ArenaKey for $name {
                fn from_parts(index: u32, gen: u32) -> Self {
                    Self::from_parts(index, gen)
                }

                fn index(self) -> u32 {
                    self.index
                }

                fn gen(self) -> u32 {
                    self.gen
                }
            }
        )*
    };
}

define_generational_id! {
    /// Generational key for a unit in the world's unit arena.
    UnitId;
    /// Generational key for a unit goal in the world's goal arena.
    GoalId;
    /// Generational key for an active/selected group in the world's group arena.
    GroupId;
    /// Generational key for a patrol group in the world's patrol-group arena.
    PatrolGroupId;
    /// Generational key for a pathfinding/continent area in the world's area arena.
    AreaId;
    /// Generational key for an area/visual effect in the world's effect arena.
    EffectId;
    /// Generational key for a tech tree (`EETechTree`) in the world's tech store.
    TechTreeId;
    /// Generational key for a tech tree node or epoch in the world's tech store.
    TechNodeId;
    /// Generational key for a tech tree node's data in the world's tech store.
    TechDataId;
    /// Generational key for a scenario element (`EESMTrigger`, `EESMCondition`, `EESMArea`, `EESMObject`, `EESMEffect`).
    ScenarioElementId;
    /// Generational key for a trigger's condition wrapper (`EeScenarioTConditionWrapper`).
    ScenarioCondEntryId;
    /// Generational key for a trigger's effect wrapper (`EeScenarioTEffectWrapper`).
    ScenarioEffEntryId;
    /// Generational key for an air traffic controller (`EeUnitsAtc`).
    AtcId;
    /// Generational key for a scenario dialog message (`EESMDialogMessage`).
    ScenarioMessageId;
    /// Generational key for a scenario manager (`ScenarioManager`) in `ScenarioStore`.
    ScenarioManagerId;
    /// Generational key for a path request (`EEAutoPathRequest`) in the world's path-request arena.
    PathRequestId;
    /// Generational key for a doppelganger (`EEDoppelganger` / `EEComplexDoppelganger`) in the world's arena.
    DoppelgangerId;
    /// Generational key for a placement ghost (`EEGhostUnit`) in the world's arena.
    GhostId;
}

macro_rules! define_opaque_handle {
    ($($(#[$meta:meta])* $name:ident;)*) => {
        $(
            $(#[$meta])*
            #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
            pub struct $name(core::num::NonZeroUsize);

            impl $name {
                /// Wraps a non-zero raw address handle, returning `None` for `0`.
                #[inline]
                pub const fn from_raw(raw: usize) -> Option<Self> {
                    match core::num::NonZeroUsize::new(raw) {
                        Some(nz) => Some(Self(nz)),
                        None => None,
                    }
                }

                /// Wraps a non-zero `u64` handle, returning `None` for `0`.
                #[inline]
                pub const fn from_u64(raw: u64) -> Option<Self> {
                    Self::from_raw(raw as usize)
                }

                /// Returns the underlying non-zero `usize` handle.
                #[inline]
                pub const fn raw(self) -> usize {
                    self.0.get()
                }

                /// Returns the underlying non-zero handle as `u64`.
                #[inline]
                pub const fn raw_u64(self) -> u64 {
                    self.0.get() as u64
                }

                /// Unwraps an optional handle to its `usize` address (`0` for `None`).
                #[inline]
                pub const fn opt_raw(opt: Option<Self>) -> usize {
                    match opt {
                        Some(h) => h.0.get(),
                        None => 0,
                    }
                }

                /// Unwraps an optional handle to its `u64` address (`0` for `None`).
                #[inline]
                pub const fn opt_u64(opt: Option<Self>) -> u64 {
                    match opt {
                        Some(h) => h.0.get() as u64,
                        None => 0,
                    }
                }
            }
        )*
    };
}

define_opaque_handle! {
    /// Non-zero handle to a unit's tile-chain link node (`RTSUnitLink`).
    TileNodeHandle;
    /// Non-zero handle to a player's unit-class upgrade record (`UnitClassUpgrade`).
    StatsHandle;
    /// Non-zero handle to a unit's active script action (`EEUnitAction`).
    ActionHandle;
    /// Retained effect in a unit or manager list.
    AreaEffectHandle;
    /// An area effect's retained source template.
    AreaTemplateHandle;
    /// An area effect's retained complex unit.
    AreaOwnerHandle;
    /// A template's graphic effect.
    AreaGraphicHandle;
    /// A template's sound media.
    AreaMediaHandle;
    /// Non-zero handle to a computer-player herd (`EEHerd`).
    HerdHandle;
    /// Non-zero handle to a sound-manager node (`SoundInstance`).
    SoundInstanceHandle;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn class_id_round_trips() {
        let c = ClassId::new(42);
        assert_eq!(c.raw(), 42);
        assert_eq!(c.index(), 42);
        assert!(ClassId::new(1) < ClassId::new(2));
    }

    #[test]
    fn player_id_bounds_checked() {
        for slot in 0..PlayerId::MAX_SLOTS {
            let p = PlayerId::new(slot as u8).expect("valid player slot");
            assert_eq!(p.index(), slot);
            assert_eq!(p.raw(), slot as u8);
            assert_eq!(PlayerId::from_index(slot), Some(p));
        }
        assert_eq!(PlayerId::new(17), None);
        assert_eq!(PlayerId::new(255), None);
        assert_eq!(PlayerId::from_index(17), None);
    }

    #[test]
    fn tile_pos_linear_index() {
        let t = TilePos::new(3, 5);
        assert_eq!(t.linear_index(100), 503);
        assert!(TilePos::new(1, 2) < TilePos::new(1, 3));
    }

    #[test]
    fn saved_unit_id_packs_player_and_sequence() {
        let p = PlayerId::new(3).unwrap();
        let saved = SavedUnitId::from_parts(p, 0x0012_3456);
        assert_eq!(saved.raw(), 0x0312_3456);
        assert_eq!(saved.player_slot(), 3);
        assert_eq!(saved.player(), Some(p));
        assert_eq!(saved.sequence(), 0x0012_3456);

        let invalid_player = SavedUnitId::new(0xFF00_0001);
        assert_eq!(invalid_player.player(), None);
        assert_eq!(invalid_player.sequence(), 1);
    }

    #[test]
    fn generational_ids_sort_by_slot_index_first() {
        let a = UnitId::from_parts(1, 99);
        let b = UnitId::from_parts(2, 1);
        let c = UnitId::from_parts(1, 100);
        assert!(a < c);
        assert!(c < b);

        let mut set = BTreeSet::new();
        set.insert(b);
        set.insert(c);
        set.insert(a);
        assert_eq!(set.into_iter().collect::<Vec<_>>(), vec![a, c, b]);
    }

    #[test]
    fn all_generational_types_implement_arena_key() {
        fn check<K: ArenaKey>() {
            let k = K::from_parts(7, 3);
            assert_eq!(k.index(), 7);
            assert_eq!(k.gen(), 3);
        }
        check::<UnitId>();
        check::<GoalId>();
        check::<GroupId>();
        check::<PatrolGroupId>();
        check::<AreaId>();
        check::<EffectId>();
    }

    #[test]
    fn generational_ids_pack_and_unpack_raw_u64() {
        assert_eq!(GoalId::from_raw(0), None);
        assert_eq!(GoalId::from_raw(42), None); // gen == 0 is invalid
        let id = GoalId::from_parts(0x1234_5678, 7);
        let raw = id.to_raw();
        assert_ne!(raw, 0);
        assert_eq!(GoalId::from_raw(raw), Some(id));
    }
}
