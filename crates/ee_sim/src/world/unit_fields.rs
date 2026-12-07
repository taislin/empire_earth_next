//! The unit classes' plain members as Rust records the C++ classes derive from (R5b.4, the twenty-sixth round):
//! `class RTSUnit : public UReferenceCounter, public EeUnitsRtsUnitFields` (ee/RTSUnit.h), `class EEUnit : public
//! RTSUnit, public EeUnitsUnitFields` and `class EEComplexUnit : public EEUnit, public EeUnitsComplexUnitFields`
//! (ee/EEUnit.h), as `EEPlayer` derives from [`crate::world::player_fields::EeUnitsPlayerSaved`]. The fields keep their C++
//! names, types (`c_long`/`c_ulong` are the C++ `long`/`unsigned long` on every data model) and order, so no reader
//! changed; `RTSUnit` stays the first base at offset 0 of every unit object.
//!
//! The unit store (ee_sim::units::store) and the views (view.rs) read these records directly: a store record holds the addresses of its object's
//! records ([`crate::units::store::EeUnitRecord`]'s `rts_fields`, `unit_fields`, `complex_fields`) and every read of the
//! store refreshes the mirrored values from them ([`crate::units::store::refresh`]), where the C++ used to report each
//! write through a holder.
//!
//! The records' `bool`s are read by the store as bytes (a byte other than 0 or 1, as a hand-edited save can leave
//! through `FSFile::Read(bool&)`, is a valid C++ `bool` read but not a valid Rust one).

#![allow(non_snake_case)]

use ee_base::math::types::{Ge3DPoint, GeColor, GeOrientation, U2DPointFloat};

use crate::ids::{
    ActionHandle, BehaviorId, ClassId, GoalId, GroupId, HerdHandle, PatrolGroupId, PlayerId, SoundInstanceHandle,
    StatsHandle, TileNodeHandle, TilePos, UnitId,
};

/// `RTSUnit`'s plain members (ee/RTSUnit.h; RTSUnit.cpp's `Reset` sets them). Units round 15: the links, tile, owner,
/// object kind and store flag joined the record (before them the C++ members of `RTSUnit`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsRtsUnitFields {
    /// +0x08 the unit's link in the world's tile chain (`None`: not a valid target; the unit calamities' Virtual4C)
    pub mTileNode: Option<TileNodeHandle>,
    /// +0x0c the owner's next unit (`EEPlayer::mFirstUnit`), +0x10 the previous one
    pub mNext: Option<UnitId>,
    pub mPrevious: Option<UnitId>,
    /// +0x14 its tile (`None`: off the map / not selectable by the hot keys)
    pub mTile: Option<TilePos>,
    /// +0x18 its owner
    pub mPlayer: Option<PlayerId>,
    /// the unit's tile (-10000: off the map)
    pub mTileX: i32,
    pub mTileY: i32,
    /// the unit's id (0xffffffff: none; the owner in its top byte)
    pub mUnitID: u32,
    /// saved
    pub mIsQueuedForDelete: bool,
    /// saved as false; Load clears it
    pub mIsEditorSelected: bool,
    /// true after the constructor
    pub mIsNodeFreed: bool,
    /// named by the asserts "this->mIsValid == true"
    pub mIsValid: bool,
    /// New (port): RTSUnit 0, EEUnit 1, EEComplexUnit 2 (ee/EEUnitKind.h; ee_sim::units::kinds' `EE_OBJECT_*`)
    pub mObjectKind: EeUnitsObjectKind,
    /// New (port): its record is in the unit store (ee/EEUnitStore.h)
    pub mInUnitStore: bool,
}

/// A unit object's class as data: each constructor sets its class's value first thing and each destructor its own on entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsObjectKind {
    pub mValue: u8,
}

/// `EEUnit`'s plain members (ee/EEUnit.h), then its class, complex unit and stats handles (units round 10).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsUnitFields {
    /// saved
    pub mResourceType: u32,
    /// > 0: alive (a load holds the saved fraction's float bits here until `FinishLoad`)
    pub mHitPoints: i32,
    /// what a resource has left (saved)
    pub mResourceAmount: i32,
    /// 0x10: `MoveTo` moved it; 0x20 and the low 2 bits: `UpdateHidden`
    pub mHiddenFlags: u8,
    /// +0x2c (the unit store reads it: EEUnitStore.h)
    pub mUnitClass: Option<ClassId>,
    /// +0x30: the complex unit this unit belongs to (`Some(self_id)` for a complex unit, `None` for a plain `EEUnit`)
    pub mComplexUnit: Option<UnitId>,
    /// +0x34 (provisional name)
    pub mStats: Option<StatsHandle>,
}

/// `EEComplexUnit`'s plain members (ee/EEUnit.h), pointer members, collision tile, effect handles, points, orientations,
/// color, patrol group, and owned arrays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeUnitsComplexUnitFields {
    pub mHeight: f32,
    pub mInitialContactHeading: f32,
    pub mOpacity: f32,
    pub mF21C: f32,
    pub mF220: f32,
    pub mLaunchYaw: f32,
    pub mOpenFraction: f32,
    pub mHealSearchTimer: f32,
    pub mPushVelocityX: f32,
    pub mPushVelocityY: f32,
    pub mVelocity: f32,
    pub mAnimationFraction: f32,
    pub mGrowth: f32,
    pub mCollisionRadius: f32,
    pub mCollisionResolutionCount: f32,
    pub mF24C: f32,
    pub mSight: f32,
    pub mCalamityFlags: u32,
    /// unsigned: AIStep compares it with the game time unsigned
    pub mNextTriggerTime: u32,
    pub mCurrentResearch: i32,
    pub mAnimation: u32,
    pub mCurrentPhysicsAction: u32,
    pub mCurrentPhysicsOrder: u32,
    pub mFacing: u32,
    pub mGateDirection: u32,
    pub mNumBuilders: i32,
    pub mCrewHitPoints: i32,
    pub mProductionTime: i32,
    pub mTrailEffectTimer: i32,
    /// a load holds the saved fraction's float bits here until `FinishLoad`
    pub mGarrisonCount: i32,
    pub mGarrisonPopulation: i32,
    /// a load holds the saved fraction's float bits here until `FinishLoad`
    pub mFlightTime: i32,
    pub mRegenerationTimer: i32,
    pub mExitingUnitID: i32,
    pub mFormationSlot: u32,
    /// a load holds the saved fraction's float bits here until `FinishLoad`
    pub mLastHitPoints: i32,
    pub mReloadTimer: i32,
    pub mCargoRoom: i32,
    pub mRottingAwayTime: i32,
    pub mTargetSearchTimer: i32,
    pub mNumAreaEffects: u32,
    pub mWakeTimer: i32,
    pub mWorkTimer: i32,
    pub mPositiveMorale: i32,
    pub mNegativeMorale: i32,
    pub mPowerRegenTimer: i32,
    /// a load holds the saved fraction's float bits here until `FinishLoad`
    pub mPower: i32,
    pub mNumPathRequests: i32,
    pub mIsCollidable: i32,
    pub mFormationRank: i32,
    pub mWaterState: i32,
    pub mAmmunition: u32,
    pub mWeaponTagPoint: u32,
    pub mNumOrbitals: u32,
    pub mNumWheels: u32,
    pub mNumTurretAngles: i32,
    pub mU2FC: u32,
    pub mAnimationTime: u32,
    pub mConversionStartTime: u32,
    pub mTimesUpdated: u32,
    pub mNextFrame: i32,
    pub mGrazeTime: u32,
    pub mGrowTime: u32,
    pub mNumAttackers: u32,
    /// the cloak's timer (the cloaking calamity sets it)
    pub mCloaked: u32,
    /// a game time (compared unsigned)
    pub mPushImmuneUntil: u32,
    pub mCamouflageTimer: u32,
    pub mU32C: u32,
    pub mAIState: i32,
    pub mL334: i32,
    pub mL338: i32,
    pub mCollisionState: u16,
    pub mExperience: u16,
    pub mIsDeletable: bool,
    pub mIsCommandable: bool,
    pub mIsClearanceGranted: bool,
    pub mIsAnimationPaused: bool,
    pub mIsPaidFor: bool,
    pub mIsCloakable: bool,
    pub mIsCloaked: bool,
    pub mIsDisabled: bool,
    pub mIsLocked: bool,
    pub mIsTinted: bool,
    pub mIsPathDone: bool,
    pub mHasArrived: bool,
    pub mIsBuilt: bool,
    pub mIsDetachedFromAI: bool,
    pub mIsFiringHigh: bool,
    pub mB34F: bool,
    pub mIsRegrowing: bool,
    pub mIsFoundation: bool,
    pub mCanBeHidden: bool,
    pub mIsCitizen: bool,
    pub mIsPacked: bool,
    pub mIsSpecialAttack: bool,
    /// untouched by the constructor and Load/Save
    pub mU356: u16,
    pub mDisabledReason: u32,
    pub mPlanetID: u16,
    pub mU35E: u16,
    pub mRoll: f32,
    /// port: a human shift-queued a build or repair (EEMBuildUnit, EEMRepairUnit)
    pub mHasShiftQueuedBuild: bool,
    /// +0x1b8 owned copies of the model's orbitals (was `EEOrbital**`)
    pub mOrbitals: Vec<EeUnitsOrbital>,
    /// +0x1bc owned copies of the model's wheels (was `EEWheel**`)
    pub mWheels: Vec<EeUnitsWheel>,
    /// +0x1c0 provisional name (drop object: the dropped class)
    pub mLauncherClass: Option<ClassId>,
    /// +0x1c8 provisional name (0x5e407 and the teleport calamity call into it; the unit store reads it)
    pub mActiveGroup: Option<GroupId>,
    /// +0x1cc: the unit carrying this one (None: selectable by the aircraft hot key; the fire and plague
    /// functors walk the chain to the outermost carrier)
    pub mPreviousPart: Option<UnitId>,
    /// +0x1d0 the next unit of a linked group (EEDoppelgangerManager 0x20278c walks it)
    pub mNextPart: Option<UnitId>,
    /// +0x1d4
    pub mHomeBase: Option<UnitId>,
    /// +0x1d8 provisional name (aircraft in an airport: its position is the holder's; the unit store reads it)
    pub mContainer: Option<UnitId>,
    /// +0x1dc (released by Virtual04)
    pub mLastAttacker: Option<UnitId>,
    /// +0x1e0 provisional name (SetOwner; referenced)
    pub mOwner: Option<UnitId>,
    /// +0x1e4 (Virtual04: mRegeneration->ReleaseHeld(this))
    pub mHolder: Option<UnitId>,
    /// +0x1e8 the unit's current script action (ee/EEUnitAction.h; the unit store reads it)
    pub mCommand: Option<ActionHandle>,
    /// +0x1ec: a goal (EECPASGUHero::CheckCondition tests its mKind == 0xb; EECPASGUProphet::CanStillCast casts it
    /// to EEUnitGoal)
    pub mActiveGoal: Option<GoalId>,
    /// +0x1f0: the unit's goal (EEMAddPatrolPoint casts it to EEUGPatrol; mKind 0xb: not to be cloaked); the unit
    /// store reads it
    pub mGoalState: Option<GoalId>,
    /// +0x1f4
    pub mLastResource: Option<UnitId>,
    /// +0x1f8 (SetGatheredResource: referenced, its +0x2b tested)
    pub mGatheredResource: Option<UnitId>,
    /// +0x1fc (a unit: the mining building tests its +0x2b/+0x40; provisional name)
    pub mMine: Option<UnitId>,
    /// +0x200 the unit's herd (EEHerd AddUnit 0xa1b45 sets it, RemoveUnit 0xa3749 clears it; the unit store reads
    /// it)
    pub mHerd: Option<HerdHandle>,
    /// +0x204 (ResizeTurretAngles: owned Vec<f32> of turret angles)
    pub mTurretAngles: Vec<f32>,
    /// +0x208 the unit's behaviour index into `EEUnitBehavior::sTable`
    pub mBehavior: Option<BehaviorId>,
    /// +0x20c
    pub mBlockingUnit: Option<UnitId>,
    /// +0x25c
    pub mSound: Option<SoundInstanceHandle>,
    /// the tile of the last collision (-10000: none; units round 12, with the handles below)
    pub mCollisionTile: EeUnitsTilePoint,
    /// saved; -1: none (`ReleaseConversionEffect`)
    pub mConversionEffect: EeUnitsEffectHandle,
    /// saved; -1: none (`ReleaseHealEffect`)
    pub mHealEffect: EeUnitsEffectHandle,
    /// the fire functor's effect on the unit (saved; 0: none)
    pub mFireEffect: EeUnitsEffectHandle,
    // ---- units round 17: the math members, declared in the records header with their C++ classes
    /// +0x0dc (Set2DPosition; the teleport floors it; saved; -10000: none)
    pub mU0DC: U2DPointFloat,
    /// +0x10c provisional name (SetPosition; saved)
    pub mProjectileStart: Ge3DPoint,
    /// +0x118 (three fldz; not saved)
    pub mInitialContactLocation: Ge3DPoint,
    /// +0x124 (saved)
    pub mLastMapPosition: Ge3DPoint,
    /// +0x17c (saved)
    pub mAngularVelocity: GeOrientation,
    /// +0x188 (saved)
    pub mOrientation: GeOrientation,
    /// +0x1ac (1, 1, 1; saved)
    pub mColor: GeColor,
    /// +0x1c4 (referenced; ee/EEPPatrolGroup.h names the type `EEPPatrolGroup`)
    pub mPatrolGroup: Option<PatrolGroupId>,
    // ---- units round 18 / Phase 3 Step E3: owned Vec containers (were std::vector / std::deque)
    /// +0x06c the cargo
    pub mCargo: Vec<Option<UnitId>>,
    /// +0x048 the production queue
    pub mBuildQueue: Vec<EeUnitsProductionEntry>,
    /// +0x0b4
    pub mHeldUnits: Vec<Option<UnitId>>,
    /// +0x0cc the script's unit variables (3 when made)
    pub mUnitVariables: Vec<i32>,
    /// +0x194 the tiles the path is bounded to
    pub mBoundedPathTiles: Vec<EeUnitsTilePoint>,
    /// +0x058 the citizen's build targets (was a `std::deque<EEUnit*>`: pushed at either end, popped at the front)
    pub mCitizenBuildQueue: Vec<Option<UnitId>>,
    /// +0x0a0 the attackers the unit ignores (`IgnoreTarget`; was a `std::deque`: the newest first)
    pub mIgnoredTargets: Vec<EeUnitsIgnoredTarget>,
    // ---- player/tech round 8: the area-effect lists (were `EEUnitAreaEffectList` members at +0x0e4, +0x0f8)
    /// the unit's own area effects (ee_game area_effect_store.rs owns the array; freed by `~EEComplexUnit`)
    pub mAreaEffects: crate::tech::area_effect::EeAreaEffectList,
    /// the effects acting on the unit (likewise)
    pub mAffectingAreaEffects: crate::tech::area_effect::EeAreaEffectList,
}

/// An owned copy of a model's orbital (`EEOrbital`: model handle, speed, angle).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsOrbital {
    pub model: usize,
    pub speed: f32,
    pub angle: f32,
}

/// An owned copy of a model's wheel (`EEWheel`: model handle, radius, angle).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsWheel {
    pub model: usize,
    pub radius: f32,
    pub angle: f32,
}

/// Resolves an `Option<BehaviorId>` to its `EeDataUnitBehaviorFields` pointer (null if `None` or out of range).
pub fn behavior_ptr(id: Option<BehaviorId>) -> *const ee_data::tables::EeDataUnitBehaviorFields {
    match id {
        Some(b) => ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, b.index()).cast(),
        None => std::ptr::null(),
    }
}

/// Resolves an `Option<BehaviorId>` to its legacy `u64` pointer handle (0 if `None` or out of range).
pub fn behavior_handle(id: Option<BehaviorId>) -> u64 {
    behavior_ptr(id) as usize as u64
}

/// Resolves a table index into `Option<BehaviorId>`, returning `None` if `UnitBehaviors` has no entry at `index`.
pub fn behavior_id_from_index(index: usize) -> Option<BehaviorId> {
    if !ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, index).is_null() {
        BehaviorId::from_index(index)
    } else {
        None
    }
}

/// Resolves a legacy `EEUnitBehavior*` pointer handle back to `Option<BehaviorId>`.
pub fn behavior_id_from_handle(handle: u64) -> Option<BehaviorId> {
    if handle == 0 {
        return None;
    }
    let target = handle as usize;
    let count = ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::UnitBehaviors);
    for i in 0..count {
        if ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, i) as usize == target {
            return BehaviorId::from_index(i);
        }
    }
    None
}

/// A tile as two C++ `long`s (`EEComplexUnit::mCollisionTile`; the layout of a `U2DPoint<long>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsTilePoint {
    pub mX: i32,
    pub mY: i32,
}

/// An effect's handle (units round 12: the C++ `EEEffectHandle`, rust/cbindgen.toml's rename; ee/EEEffect.h has its
/// comparisons and the "no effect" constant). A struct, not an integer: the original compares and copies it through
/// memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsEffectHandle {
    pub mValue: u32,
}

/// `EEComplexUnit::mBuildQueue`'s element (units round 11: the C++ `EEProductionEntry`, rust/cbindgen.toml's rename): a
/// queued research or production order, its technology and its player flag (0x1f5f97 pushes the pair). The layout's
/// build entry stride and offsets are derived from it (layout.rs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsProductionEntry {
    pub mTechnology: i32,
    pub mFlag: i32,
}

/// `EEComplexUnit::mIgnoredTargets`' element (units round 11: the C++ `EEComplexUnitAttacker`, rust/cbindgen.toml's
/// rename): an attacker the unit ignores until a game time. All zero when made (`push_front(EEComplexUnitAttacker())`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsIgnoredTarget {
    /// the attacked unit's tile
    pub mTileX: i32,
    pub mTileY: i32,
    /// the attacker's tile
    pub mFromX: i32,
    pub mFromY: i32,
    pub mUnitID: u32,
    /// the game time the entry runs out (the tick's time plus 30000)
    pub mTime: u32,
}

/// A `bool` member's byte, read without making a Rust `bool` of it (any non-zero byte is true, as C++ tests it).
///
/// # Safety
/// `field` must point to a readable byte.
pub(crate) unsafe fn bool_byte(field: *const bool) -> u8 {
    u8::from(std::ptr::read_volatile(field.cast::<u8>()) != 0)
}

const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<crate::world::unit::Unit>();
};

/// The C++ classes the records' pointer members point to: opaque to Rust, written `class X` in the generated
/// header (rust/cbindgen.toml's renames; they are excluded, so no `struct X;` is emitted: MSVC's mangling follows
/// the tag of a class's last declaration).
pub struct EeCxxUnitClass {
    _opaque: [u8; 0],
}
pub struct EeCxxComplexUnit {
    _opaque: [u8; 0],
}
pub struct EeCxxUnitClassUpgrade {
    _opaque: [u8; 0],
}
pub struct EeCxxOrbital {
    _opaque: [u8; 0],
}
pub struct EeCxxWheel {
    _opaque: [u8; 0],
}
pub struct EeCxxActiveGroup {
    _opaque: [u8; 0],
}
pub struct EeCxxUnitAction {
    _opaque: [u8; 0],
}
pub struct EeCxxUnitGoal {
    _opaque: [u8; 0],
}
pub struct EeCxxRtsUnit {
    _opaque: [u8; 0],
}
pub struct EeCxxRtsUnitLink {
    _opaque: [u8; 0],
}
pub struct EeCxxRtsTile {
    _opaque: [u8; 0],
}
/// A tile's unit list node (`struct EETUnitList`, ee/EEMap.h's `RTSTileUnitNode`; C++ only).
pub struct EeCxxTileUnitNode {
    _opaque: [u8; 0],
}
pub struct EeCxxUnit {
    _opaque: [u8; 0],
}
pub struct EeCxxHerd {
    _opaque: [u8; 0],
}
pub struct EeCxxUnitBehavior {
    _opaque: [u8; 0],
}
pub struct EeCxxSoundInstance {
    _opaque: [u8; 0],
}
/// the player record's (ee_sim units player_objects.rs)
pub struct EeCxxGroup {
    _opaque: [u8; 0],
}
pub struct EeCxxSelectedGroup {
    _opaque: [u8; 0],
}
pub struct EeCxxComputerPlayer {
    _opaque: [u8; 0],
}
pub struct EeCxxUnitSet {
    _opaque: [u8; 0],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bool_member_reads_as_a_byte() {
        let mut bytes = [0u8, 1, 2, 0xff];
        let p = bytes.as_mut_ptr().cast::<bool>();
        // SAFETY: four readable bytes
        let read: Vec<u8> = (0..4).map(|i| unsafe { bool_byte(p.add(i)) }).collect();
        assert_eq!(read, [0, 1, 1, 1]);
    }

    #[test]
    fn the_pointer_members_default_to_null() {
        let (r, u, c) =
            (EeUnitsRtsUnitFields::default(), EeUnitsUnitFields::default(), EeUnitsComplexUnitFields::default());
        assert!(
            r.mTileNode.is_none()
                && r.mTile.is_none()
                && r.mPlayer.is_none()
                && u.mUnitClass.is_none()
                && u.mStats.is_none()
                && c.mLauncherClass.is_none()
                && c.mOwner.is_none()
                && c.mCommand.is_none()
                && c.mHerd.is_none()
                && c.mSound.is_none()
        );
    }
}
