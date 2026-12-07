//! The records C++ classes derive from or embed (the data records pass, docs/progress/headers.md "How to add a
//! record"). Their C declarations, and those of the types they name, go to `include/rust/sim/records.h`
//! (xtask split.rs), a header that declares no function, so a class header that includes only it is not rebuilt
//! by a change to a function. A record is listed here by a `pub use` of its definition, or defined here.

#![allow(non_snake_case)]

pub use crate::app::options_fields::{EeAppOptionsFields, EeAppOptionsPlayerFields};
pub use crate::app::storm::EeAppStormFields;
pub use crate::app::voting::EeAppVoting;
pub use crate::astar::area::EeAStarAreaRecord;
pub use crate::astar::area_kinds::{
    EeAStarChokeRecord, EeAStarForestRecord, EeAStarHillRecord, EeAStarPathAreaRecord, EeAStarRectRecord,
};
pub use crate::astar::cm::EeAStarCmRecord;
pub use crate::astar::continent::EeAStarContinentRecord;
pub use crate::astar::sector_rec::{EeAStarSectorRecord, EeAStarSubSectorRecord};
pub use crate::cp::fields::EeCpFields;
pub use crate::cp::herd::EeHerdFields;
pub use crate::cp::objects::EeCpObjects;
pub use crate::cp::town::EeTownFields;
pub use crate::scenario::area_fields::EeScenarioAreaFields;
pub use crate::scenario::elements::{
    EESMArea, EESMCondition, EESMDialogMessage, EESMEffect, EESMMediaStrings, EESMObject, EESMTrigger,
    EeScenarioManagerData, EeScenarioMessages,
};
pub use crate::scenario::fields::{
    EeScenarioConditionFields, EeScenarioEffectFields, EeScenarioMessageFields, EeScenarioObjectFields,
    EeScenarioTriggerFields,
};
pub use crate::scenario::manager::EeScenarioManagerFields;
pub use crate::tech::area_effect::{
    EeAreaEffectCount, EeAreaEffectFields, EeAreaEffectList, EeAreaEffectManagerFields, EeAreaEffectTemplateFields,
    EeAreaEffectTemplateLinks, EeAreaEffectTemplateList,
};
pub use crate::tech::calamity_class::EeCalamityClassFields;
pub use crate::tech::calamity_record::{
    EeCalamityFields, EeCalamityLinks, EeCalamityManagerFields, EeCalamityTail, EeCalamityTile,
};
pub use crate::tech::contagion_functor::EeContagionFunctorFields;
pub use crate::tech::nodes::{EeTechNodeFields, EeTechTreeFields};
pub use crate::units::goal_obj::EeUnitsGoalBase;
pub use crate::units::group_obj::EeUnitsGroup;
pub use crate::units::obj_fields::{EeUnitsComplexDopFields, EeUnitsGhostFields};
pub use crate::units::physics_save::EeUnitsPhysicsSaved;
pub use crate::units::player_civ::{EeCivUpgradeList, EeGameCivFields};
pub use crate::units::player_kind::EeUnitsPlayerKind;
pub use crate::units::player_objects::{EeRtsUnitBucket, EeUnitsPlayerNames, EeUnitsPlayerObjects};
pub use crate::world::map_fields::{EeUnitsMapFields, EeUnitsRtsMapFields};
pub use crate::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};
pub use crate::world::stats_fields::{EeUnitsUnitClassUpgradeFields, EeUnitsUnitClassUpgradeLinks};
pub use crate::world::unit_class_fields::{EeUnitsUnitClassFields, EeUnitsUnitClassLinks};
pub use crate::world::unit_fields::{
    EeUnitsComplexUnitFields, EeUnitsIgnoredTarget, EeUnitsProductionEntry, EeUnitsRtsUnitFields, EeUnitsUnitFields,
};
// types the class headers name in members and declarations (EEPlayer.h: its lists, events, groups, statistics)
pub use crate::units::atc::EeUnitsAtc;
pub use crate::units::goals::EeUnitsGoalQueue;
pub use crate::units::group_obj::EeUnitsPlayerGroups;
pub use crate::units::patrol_group::EeUnitsPatrolGroup;
pub use crate::units::player::EeUnitsPlayerRefs;
pub use crate::units::player_events::{EeUnitsPlayerEvent, EeUnitsPlayerEventList, EeUnitsPlayerEvents};
pub use crate::units::player_lists::{EeUnitsOffMapInfo, EeUnitsPlayerLists};
pub use crate::units::player_save::EeUnitsPlayerSaveIo;
pub use crate::units::player_stats::{EeUnitsPlayerStatistics, EeUnitsPlayerStats, EeUnitsStatPoint};
pub use crate::units::unit_save::EeUnitsUnitSaveIo;
pub use crate::units::waypoints::{EeUnitsWaypoint, EeUnitsWaypoints};
// the unit kind bits and the class bodies' rows (ee/EEUnitKind.h's templates and their callers read them)
pub use crate::units::cls_dispatch::{
    EE_UNITS_BODY_ACTION_CHANGED, EE_UNITS_BODY_ADD_TO_REGION, EE_UNITS_BODY_ADD_TO_TILE, EE_UNITS_BODY_ADJUST_PATH,
    EE_UNITS_BODY_BADLY_HURT, EE_UNITS_BODY_CALL_PARATROOP_PLANE, EE_UNITS_BODY_CAN_ATTACK_MOVE,
    EE_UNITS_BODY_CARGO_ADDED, EE_UNITS_BODY_CARGO_REMOVED, EE_UNITS_BODY_CARGO_UNLOADED,
    EE_UNITS_BODY_CHECK_GROUND_IMPACT, EE_UNITS_BODY_CHECK_WATER_IMPACT, EE_UNITS_BODY_COUNT,
    EE_UNITS_BODY_CREATE_UNIT, EE_UNITS_BODY_CREATE_UNIT_AT, EE_UNITS_BODY_FLIES_OVER, EE_UNITS_BODY_GATE_REPLACED,
    EE_UNITS_BODY_GET_SOUND_PARAMETERS, EE_UNITS_BODY_GET_UNLOAD_FAILED_TEXT_ID, EE_UNITS_BODY_GROUND_LOCATION,
    EE_UNITS_BODY_HAS_SUNK, EE_UNITS_BODY_IS_BUILDING, EE_UNITS_BODY_IS_LAND_BUILDING, EE_UNITS_BODY_IS_PART_LEFT_OUT,
    EE_UNITS_BODY_IS_PICKABLE, EE_UNITS_BODY_IS_SELECTABLE, EE_UNITS_BODY_LAUNCH_PROJECTILE, EE_UNITS_BODY_LOAD_MEDIA,
    EE_UNITS_BODY_LOCATION_TO_TILE, EE_UNITS_BODY_REMOVE_FROM_REGION, EE_UNITS_BODY_REMOVE_FROM_TILE,
    EE_UNITS_BODY_SIMPLE_UNIT_CREATED, EE_UNITS_BODY_UNIT_CREATED, EE_UNITS_BODY_UNLOAD_AT, EE_UNITS_BODY_UNLOAD_MEDIA,
    EE_UNITS_BODY_UPDATE, EE_UNITS_BODY_UPDATE_EFFECTS, EE_UNITS_BODY_VIRTUAL70,
};
pub use crate::units::kinds::{
    EE_CLASS_KIND_AIRPLANE, EE_CLASS_KIND_AIR_ANIMAL, EE_CLASS_KIND_AMBIENT, EE_CLASS_KIND_BASIC_CITIZEN,
    EE_CLASS_KIND_BASIC_PRIEST, EE_CLASS_KIND_BOMB, EE_CLASS_KIND_BUILDING, EE_CLASS_KIND_BUILDING_PRIEST,
    EE_CLASS_KIND_FORTRESS, EE_CLASS_KIND_GATE, EE_CLASS_KIND_HELICOPTER, EE_CLASS_KIND_HELICOPTER_PRIEST,
    EE_CLASS_KIND_HELICOPTER_TRANSPORT, EE_CLASS_KIND_LAND, EE_CLASS_KIND_LANDABLE, EE_CLASS_KIND_LAND_CITIZEN,
    EE_CLASS_KIND_LAND_MILITARY_HERO, EE_CLASS_KIND_LAND_PRIEST, EE_CLASS_KIND_LAND_TRANSPORT,
    EE_CLASS_KIND_MINING_BUILDING, EE_CLASS_KIND_MISSILE, EE_CLASS_KIND_NAVAL, EE_CLASS_KIND_NAVAL_BUILDING,
    EE_CLASS_KIND_NAVAL_CITIZEN, EE_CLASS_KIND_NAVAL_PRIEST, EE_CLASS_KIND_NAVAL_TRANSPORT,
    EE_CLASS_KIND_PLANET_SPACESHIP, EE_CLASS_KIND_PROJECTILE, EE_CLASS_KIND_RESOURCE, EE_CLASS_KIND_SEA_ANIMAL,
    EE_CLASS_KIND_SPACESHIP, EE_CLASS_KIND_SPACE_BUILDING, EE_CLASS_KIND_SPACE_TRANSPORT,
    EE_CLASS_KIND_SUBMERGED_NAVAL, EE_CLASS_KIND_TORPEDO, EE_CLASS_KIND_TRANSPORT, EE_GOAL_KIND_ATTACK_GROUND,
    EE_GOAL_KIND_ATTACK_UNIT, EE_GOAL_KIND_BUILD_REPAIR, EE_GOAL_KIND_CAST_CALAMITY, EE_GOAL_KIND_EXPLORE,
    EE_GOAL_KIND_GATHER, EE_GOAL_KIND_HEAL_UNIT, EE_GOAL_KIND_LOAD_CONTAINER, EE_GOAL_KIND_LOAD_GARRISON,
    EE_GOAL_KIND_LOAD_TRANSPORT, EE_GOAL_KIND_LOCATION, EE_GOAL_KIND_PATROL, EE_GOAL_KIND_UNLOAD_TRANSPORT,
    EE_OBJECT_COMPLEX_UNIT, EE_OBJECT_KIND_COMPLEX_UNIT, EE_OBJECT_KIND_UNIT, EE_OBJECT_RTS_UNIT, EE_OBJECT_UNIT,
};

// ---- the game core's records (defined here; game core rounds 18-19)
// The game core's data records (the data records pass, census/PLAN.md): the plain members of the game's C++
// classes as `#[repr(C)]` records the classes derive from, emitted by cbindgen into `rust/sim/records.h` (a header
// of records only: no functions, so a class header includes it without depending on the FFI). C++ keeps reading
// the members by name; Rust reads them typed, through the record's address (the world layout's `rts_world_fields`
// and `world_fields` offsets for the world).
//
// - [`EeRtsWorldFields`]: `RTSWorld`'s plain members (its first base, after the vtable pointer);
// - [`EeWorldFields`]: `EEWorld`'s plain members (its second base, after `RTSWorld`); the game options, the voting,
//   the camera control and the `GE` math members stay C++ members of the class;
// - [`EeGameStateFields`]: `EEGameState`'s plain members (its second base, after `TSLockable`); the options, the map
//   centre last; the checksum and the file spec stay C++ members;
// - [`EeServerFields`], [`EeClientFields`]: the session objects' plain tails (votes, loads, selection ids, flags);
// - [`EeEnvironmentFields`]: the weather manager's numbers and its storms (a Rust vector, gamecpp weather.rs).

use crate::world::cxx as x;
use ee_base::math::types as m;

/// `RTSWorld`'s plain members, their C++ names and types (ee/EEWorld.h; was +0x74..+0xd8 of the original).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeRtsWorldFields {
    /// the players by index (`mNumPlayers` used; the rest 0)
    pub mPlayers: [*mut x::EeCxxWorldPlayer; 17],
    /// made by the constructor (`CreateReadWriteLock`)
    pub mLock: *mut x::EeCxxReadWriteLock,
    /// deleted through its vtable by the destructor
    pub mMap: *mut x::EeCxxMap,
    /// 1.0 (EEPWorldHelper's "TheGameSpeed")
    pub mGameSpeed: f32,
    pub mCameraYaw: f32,
    pub mCameraPitch: f32,
    pub mNumPlayers: u32,
    /// 800 (EEPWorldHelper's "ThePopulationLimit")
    pub mPopulationLimit: i32,
    /// the limit split among the active players (`UpdatePlayerPopulationLimit`)
    pub mPlayerPopulationLimit: i32,
    /// the camera (`SetCameraTransformation`; the original's +0x1c)
    pub mTransformation: m::GeTransformation,
    /// the camera's line of sight (the original's +0x5c)
    pub mLine: m::Ge3DLine,
}

/// `EEWorld`'s plain members, their C++ names and types, in the class's order (ee/EEWorld.h; the original's
/// +0xb18..+0xba5 but the voting).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeWorldFields {
    /// `CreateCriticalSection` in the constructor
    pub mGhostUnitsLock: *mut x::EeCxxCriticalSection,
    /// what ee/EEEffectManager.h calls gEffectManager
    pub mEffectManager: *mut x::EeCxxEffectManager,
    pub mInfluenceTable: *mut x::EeCxxInfluenceTable,
    /// "The Scenario Manager"
    pub mScenarioManager: *mut x::EeCxxScenarioManager,
    pub mEnvironmentManager: *mut x::EeCxxEnvironmentManager,
    /// the saved calamities (its +0xc is the contagion manager)
    pub mCalamityHelper: *mut x::EeCxxCalamityHelper,
    /// all 1
    pub mUB30: [i32; 10],
    /// 2
    pub mUB58: i32,
    /// "HerdIDCounter"
    pub mHerdIDCounter: u16,
    /// "TownIDCounter"
    pub mTownIDCounter: i32,
    pub mSavedGameSpeed: f32,
    /// "TheTimeOfDay"
    pub mTimeOfDay: f32,
    pub mWindYaw: f32,
    /// 15
    pub mCollisionDetectionFlags: i32,
    pub mUB80: i32,
    /// the local player's index
    pub mCurrentPlayer: i32,
    /// "TheNumberOfWondersToWin" (1)
    pub mNumberOfWondersToWin: u32,
    /// 3
    pub mMaxPlayers: i32,
    pub mStartTime: i32,
    pub mLagStatus: u16,
    /// "TheVictoryEnabled"
    pub mVictoryEnabled: bool,
    pub mGameScreenActive: bool,
    pub mLoadingSavedGame: bool,
    pub mClearing: bool,
    /// "TheCheatCodesAllowed"
    pub mCheatsEnabled: bool,
    /// "TheUnitImprovementsAllowed" (true)
    pub mUnitImprovementsAllowed: bool,
    pub mShowCollisionSpheres: bool,
    /// true
    pub mBB9D: bool,
    pub mExecutingLocalSelection: bool,
    /// "TheTeamsLocked"
    pub mTeamsLocked: bool,
    /// the wheel/hot-key zoom skip the camera-mode reset
    pub mInCinematic: bool,
    pub mMediaLoaded: bool,
    pub mUserPaused: bool,
    pub mLoadingPlayerMedia: bool,
    /// "UsingCarbon"
    pub mUsingCarbon: bool,
    /// the original's +0x928 (a vector or point: three fldz)
    pub mU928: m::GeVector,
    pub mU934: m::GeVector,
    pub mU940: m::GeTransformation,
    /// the sky's directions (the time of day's transformation of the sun's and moon's)
    pub mMoonDirection: m::GeVector,
    pub mSunDirection: m::GeVector,
    /// the wind (10 readers each of the original's +0x998/+0x99c/+0x9a0)
    pub mWindDirection: m::GeVector,
}

/// `EEGameState`'s plain members, their C++ names and types, in the class's order (ee/EEGameState.h; the
/// original's +0x4c0..+0x503): the made game's objects and the numbers `Init`, `Create` and the loader set.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeGameStateFields {
    /// `Create`: new EEMap
    pub mMap: *mut x::EeCxxMap,
    pub mScenarioManager: *mut x::EeCxxScenarioManager,
    pub mEnvironmentManager: *mut x::EeCxxEnvironmentManager,
    pub mEffectManager: *mut x::EeCxxEffectManager,
    pub mCalamityHelper: *mut x::EeCxxCalamityHelper,
    /// `Init`: 1.0
    pub mZoom: f32,
    /// `Init`: 0.35
    pub mTimeOfDay: f32,
    /// `Init`: 1.0
    pub mGameSpeed: f32,
    pub mLocalPlayer: i32,
    pub mRandomSeed: i32,
    pub mMajorVersion: i32,
    pub mMinorVersion: u32,
    /// `Init`: 3; `Create`: 0
    pub mNumPlayersMade: i32,
    pub mTownIDCounter: i32,
    pub mHerdIDCounter: i16,
    /// EEPWorldHelper::Restore copies its signed char byte for byte
    pub mC4FA: i8,
    pub mB4FB: bool,
    pub mIsLoadedGame: bool,
    pub mInScenarioEditor: bool,
    /// `Init`: true
    pub mTeamsLocked: bool,
    /// `Init`: true
    pub mUnitImprovementsAllowed: bool,
    pub mUsingCarbon: bool,
    pub mB501: bool,
    pub mRevealMap: bool,
    /// `Create`: the map's size * 0.5, z 0 (the loader's camera centre)
    pub mMapCenter: m::Ge3DPoint,
    /// the state's read-write lock (TSLockable's until LLE/UI round 13): made by the first Init, freed by the
    /// destructor (gamecpp state.rs); the loader writes under it, the world's setup reads
    pub mLock: *mut x::EeCxxReadWriteLock,
}

/// `EEServer`'s plain members, in the class's order (ee/EEServer.h; the original's +0x22c..+0x34d): the votes, the
/// loads, the lag mask, the fast selection ids and the session flags (the server's second base, after
/// `NESynchronousServer`; gamecpp session_objs.rs `server_tail`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeServerFields {
    /// `CastVote`: who voted, by index
    pub mVoted: [bool; 256],
    pub mVoteEdict: u16,
    pub mYesVotes: u16,
    pub mNoVotes: u16,
    pub mLagMask: u16,
    /// `CastVote`: the votes so far
    pub mNumVotes: u8,
    /// the load responses so far (`EEMStartLoadingResponse`); the lobby's Start clears it
    pub mNumLoadResponses: u8,
    /// 2 when all have loaded, 0 at the start; the lobby's Start sets it
    pub mLoadState: u8,
    /// `BootPlayer` counts the dropped loaders
    pub mNumDroppedLoaders: u8,
    /// the last selection id of each player (indexed by player id)
    pub mFastSelection: [u8; 16],
    pub mU348: u8,
    /// the local player's
    pub mFastSelectionID: u8,
    /// some selection messages execute twice when set
    pub mIsExecutingSelection: bool,
    pub mIsMigrating: bool,
    pub mHasLeftGame: bool,
}

/// `EEClient`'s plain members, in the class's order (ee/EEClient.h; the original's +0xe0..+0xfc; the client's
/// second base, after `NESynchronousClient`; gamecpp session_objs.rs `client_tail`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeClientFields {
    /// set once the local player has left
    pub mHasLeftGame: bool,
    /// 0xff
    pub mUISlotNumber: u8,
    /// the last selection id of each player (indexed by player id)
    pub mFastSelection: [u8; 16],
    pub mUF2: u8,
    /// the local player's
    pub mFastSelectionID: u8,
    /// some selection messages execute twice when set
    pub mIsExecutingSelection: bool,
    pub mIsMigrating: bool,
    /// true
    pub mAllowServerMigration: bool,
    pub mIgnoreConnectionTimeout: bool,
    pub mIsServerLost: bool,
    pub mHasLoaded: bool,
    pub mServerLostAfterLoading: bool,
    pub mWasBooted: bool,
}

/// `EEEnvironmentManager`'s plain members (its colours last), in the class's order (ee/EEEnvironmentManager.h; the
/// original's +0x30..+0x59; the manager's second base, after `FSPersistent`; gamecpp weather.rs).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EeEnvironmentFields {
    pub mState: i32,
    pub mWind: f32,
    pub mWindTarget: f32,
    pub mWindRate: f32,
    /// 0.25
    pub mF40: f32,
    /// 0.75
    pub mF44: f32,
    pub mNextStep: u32,
    /// 3
    pub mMaxStorms: i32,
    pub mL50: u32,
    /// 5000
    pub mInterval: i32,
    pub mIsEnabled: bool,
    /// the storm colours (`gStormColor` on a reset; Load and Save: the colour's own)
    pub mC18: m::GeColor,
    pub mC24: m::GeColor,
    /// the storms (was `std::vector<EEEMStorm*> mStorms`): a `Box<Vec<_>>` of ee_game gamecpp weather.rs' storms,
    /// 0 until the first one (game core round 25)
    pub mStorms: usize,
}

impl Default for EeGameStateFields {
    /// All zero (no objects made).
    fn default() -> Self {
        Self {
            mMap: core::ptr::null_mut(),
            mScenarioManager: core::ptr::null_mut(),
            mEnvironmentManager: core::ptr::null_mut(),
            mEffectManager: core::ptr::null_mut(),
            mCalamityHelper: core::ptr::null_mut(),
            mZoom: 0.0,
            mTimeOfDay: 0.0,
            mGameSpeed: 0.0,
            mLocalPlayer: 0,
            mRandomSeed: 0,
            mMajorVersion: 0,
            mMinorVersion: 0,
            mNumPlayersMade: 0,
            mTownIDCounter: 0,
            mHerdIDCounter: 0,
            mC4FA: 0,
            mB4FB: false,
            mIsLoadedGame: false,
            mInScenarioEditor: false,
            mTeamsLocked: false,
            mUnitImprovementsAllowed: false,
            mUsingCarbon: false,
            mB501: false,
            mRevealMap: false,
            mMapCenter: m::Ge3DPoint::default(),
            mLock: core::ptr::null_mut(),
        }
    }
}

impl Default for EeRtsWorldFields {
    /// All zero (no players, no map, no lock).
    fn default() -> Self {
        Self {
            mPlayers: [core::ptr::null_mut(); 17],
            mLock: core::ptr::null_mut(),
            mMap: core::ptr::null_mut(),
            mGameSpeed: 0.0,
            mCameraYaw: 0.0,
            mCameraPitch: 0.0,
            mNumPlayers: 0,
            mPopulationLimit: 0,
            mPlayerPopulationLimit: 0,
            mTransformation: m::GeTransformation::default(),
            mLine: m::Ge3DLine::default(),
        }
    }
}

impl Default for EeWorldFields {
    /// All zero (no managers, every flag false).
    fn default() -> Self {
        Self {
            mGhostUnitsLock: core::ptr::null_mut(),
            mEffectManager: core::ptr::null_mut(),
            mInfluenceTable: core::ptr::null_mut(),
            mScenarioManager: core::ptr::null_mut(),
            mEnvironmentManager: core::ptr::null_mut(),
            mCalamityHelper: core::ptr::null_mut(),
            mUB30: [0; 10],
            mUB58: 0,
            mHerdIDCounter: 0,
            mTownIDCounter: 0,
            mSavedGameSpeed: 0.0,
            mTimeOfDay: 0.0,
            mWindYaw: 0.0,
            mCollisionDetectionFlags: 0,
            mUB80: 0,
            mCurrentPlayer: 0,
            mNumberOfWondersToWin: 0,
            mMaxPlayers: 0,
            mStartTime: 0,
            mLagStatus: 0,
            mVictoryEnabled: false,
            mGameScreenActive: false,
            mLoadingSavedGame: false,
            mClearing: false,
            mCheatsEnabled: false,
            mUnitImprovementsAllowed: false,
            mShowCollisionSpheres: false,
            mBB9D: false,
            mExecutingLocalSelection: false,
            mTeamsLocked: false,
            mInCinematic: false,
            mMediaLoaded: false,
            mUserPaused: false,
            mLoadingPlayerMedia: false,
            mUsingCarbon: false,
            mU928: m::GeVector::default(),
            mU934: m::GeVector::default(),
            mU940: m::GeTransformation::default(),
            mMoonDirection: m::GeVector::default(),
            mSunDirection: m::GeVector::default(),
            mWindDirection: m::GeVector::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_records_are_plain_c_layouts() {
        // the pointers first, then the 32-bit members (as the C++ compiles them on Windows: `long` is 32-bit)
        assert_eq!(std::mem::offset_of!(EeRtsWorldFields, mLock), 17 * std::mem::size_of::<usize>());
        assert_eq!(std::mem::offset_of!(EeWorldFields, mUB30), 6 * std::mem::size_of::<usize>());
        let l = std::mem::size_of::<i32>();
        assert_eq!(std::mem::offset_of!(EeWorldFields, mUB58), 6 * std::mem::size_of::<usize>() + 10 * l);
    }
}
