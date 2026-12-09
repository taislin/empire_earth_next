//! The game's global objects' storage, the references the original's code made to their members and the save
//! version, stored by Rust under the C++ symbols (were EEGlobals.cpp's `EE_GLOBAL_STORAGE` lines, reference
//! definitions and constants; game core lane, round 13, fork A).
//!
//! - **Objects** (gWorld, gGamePreferences, the tables, the managers, the strings, the unit class vectors): zeroed
//!   bytes aligned to 16 under the object's symbol. C++ constructs each in place (`EE_CONSTRUCT_GLOBAL` in Empire
//!   Earth.cpp, EEUnitClass.cpp and EEScreens.cpp: ee/EEGlobalStorage.h) and reads it through the headers' `extern`
//!   declarations. A storage is [`EE_GAME_STORAGE_FACTOR`] times its `EE_GAME_SIZE_*` (the Windows `sizeof`): the
//!   LP64 builds' `long`s and standard containers are larger. `EE_CONSTRUCT_GLOBAL` static_asserts that the type fits
//!   (size and alignment), on every platform, so a class that outgrows its storage stops the build.
//! - **References** (`long& gNumPlayers`-style globals, which C++ stores as a pointer): a pointer to the member, the
//!   object's storage plus the member's offset. The offsets come from C-layout mirrors of the members' path
//!   (the classes' plain members are already Rust's C-layout structs: EeAppSettingsFields, EeAppOptionsFields,
//!   EeAppOptionsPlayerFields, EeUString, EeUWideString, EeAStarCmRecord), so they hold on LP64 too; the test
//!   `offsets_match_the_build_layout` pins every one against the Windows build's record layouts
//!   (build/clang/layout.json, written by tools/harness/layout_gen.py at each build). gWorld's and gGameState's
//!   members past their standard containers stay C++ references (Empire Earth.cpp): their LP64 offsets depend on the
//!   standard library (libstdc++'s std::map is 48 bytes, libc++'s 24).
//!
//! Rust never reads or writes these: they are storage. Symbols: MSVC's mangled names on Windows (the link map), the
//! plain (Itanium) names elsewhere.
#![allow(non_upper_case_globals, non_snake_case)]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::mem::offset_of;
#[cfg(not(test))]
use core::ptr::addr_of_mut;

use ee_base::ustring::{EeUStringObj, EeUWideStringObj};
use ee_sim::astar::cm::EeAStarCmRecord;

use crate::app::game_options::{EeAppOptionsFields, EeAppOptionsPlayerFields};
use crate::app::settings::EeAppSettingsFields;

/// A storage holds this many times its `EE_GAME_SIZE_*` bytes (ee/EEGlobalStorage.h's static_assert reads it).
pub const EE_GAME_STORAGE_FACTOR: usize = 2;

// The objects' sizes on Windows (`sizeof`: build/clang/layout.json; UString 8, UWideString 8, std::vector 24);
// each storage is EE_GAME_STORAGE_FACTOR times its size.
pub const EE_GAME_SIZE_gU530BC8: usize = 8;
pub const EE_GAME_SIZE_gSavedGameExtension: usize = 8;
pub const EE_GAME_SIZE_gScenarioExtension: usize = 8;
pub const EE_GAME_SIZE_gU530B88: usize = 8;
pub const EE_GAME_SIZE_gCampaignExtension: usize = 8;
pub const EE_GAME_SIZE_gViewport: usize = 648;
pub const EE_GAME_SIZE_gGamePreferences: usize = 2096;
pub const EE_GAME_SIZE_gWorld: usize = 3712;
pub const EE_GAME_SIZE_gTechTree: usize = 88;
pub const EE_GAME_SIZE_gPathManager: usize = 16;
pub const EE_GAME_SIZE_gContinentManager: usize = 136;
pub const EE_GAME_SIZE_gGameState: usize = 1680;
pub const EE_GAME_SIZE_gAEManager: usize = 64;
pub const EE_GAME_SIZE_gAmbientSoundManager: usize = 128;
pub const EE_GAME_SIZE_gCampaignAOCRoman: usize = 8;
pub const EE_GAME_SIZE_gCampaignAOCPacific: usize = 8;
pub const EE_GAME_SIZE_gCampaignAOCAsian: usize = 8;
pub const EE_GAME_SIZE_gCampaignEEDemo: usize = 8;
pub const EE_GAME_SIZE_gCampaignEELearning: usize = 8;
pub const EE_GAME_SIZE_gU52A280: usize = 8;
pub const EE_GAME_SIZE_gGraphicsThreadName: usize = 8;
pub const EE_GAME_SIZE_gDataPreLoadingThreadName: usize = 8;
pub const EE_GAME_SIZE_gMousePointerThreadName: usize = 8;
pub const EE_GAME_SIZE_gMultiplayerString: usize = 8;

/// An object's storage: zeroed bytes, aligned to 16 (a compiler assumes that alignment for a global object of 16
/// bytes or more: clang's movaps on gWorld's members).
#[repr(C, align(16))]
pub struct Storage<const N: usize>(pub UnsafeCell<[u8; N]>);

// SAFETY: game global object storage accessed under the game's thread/lock protocol.
unsafe impl<const N: usize> Sync for Storage<N> {}

impl<const N: usize> Storage<N> {
    pub const fn zeroed() -> Self {
        Self(UnsafeCell::new([0; N]))
    }

    pub const fn as_mut_ptr(&self) -> *mut u8 {
        self.0.get().cast()
    }

    pub const fn as_ptr(&self) -> *const u8 {
        self.0.get().cast_const().cast()
    }
}

/// A reference global's pointer (C++ stores `T& gX = ...;` as a `T*`).
#[repr(transparent)]
pub struct EeRef(pub *mut u8);

// SAFETY: the pointer is a constant address; Rust never dereferences it.
unsafe impl Sync for EeRef {}

macro_rules! ee_objects {
    ($($name:ident: $size:expr;)*) => {
        $(
            pub static $name: Storage<{ $size * EE_GAME_STORAGE_FACTOR }> = Storage::zeroed();
        )*
        /// The objects' names and Windows sizes, for the tests.
        #[cfg(test)]
        pub(crate) const OBJECTS: &[(&str, usize)] = &[$((stringify!($name), $size),)*];
    };
}

ee_objects! {
    gU530BC8: EE_GAME_SIZE_gU530BC8;
    gSavedGameExtension: EE_GAME_SIZE_gSavedGameExtension;
    gScenarioExtension: EE_GAME_SIZE_gScenarioExtension;
    gU530B88: EE_GAME_SIZE_gU530B88;
    gCampaignExtension: EE_GAME_SIZE_gCampaignExtension;
    gViewport: EE_GAME_SIZE_gViewport;
    gGamePreferences: EE_GAME_SIZE_gGamePreferences;
    gWorld: EE_GAME_SIZE_gWorld;
    gTechTree: EE_GAME_SIZE_gTechTree;
    gPathManager: EE_GAME_SIZE_gPathManager;
    gContinentManager: EE_GAME_SIZE_gContinentManager;
    gGameState: EE_GAME_SIZE_gGameState;
    gAEManager: EE_GAME_SIZE_gAEManager;
    gAmbientSoundManager: EE_GAME_SIZE_gAmbientSoundManager;
    gCampaignAOCRoman: EE_GAME_SIZE_gCampaignAOCRoman;
    gCampaignAOCPacific: EE_GAME_SIZE_gCampaignAOCPacific;
    gCampaignAOCAsian: EE_GAME_SIZE_gCampaignAOCAsian;
    gCampaignEEDemo: EE_GAME_SIZE_gCampaignEEDemo;
    gCampaignEELearning: EE_GAME_SIZE_gCampaignEELearning;
    gU52A280: EE_GAME_SIZE_gU52A280;
    gGraphicsThreadName: EE_GAME_SIZE_gGraphicsThreadName;
    gDataPreLoadingThreadName: EE_GAME_SIZE_gDataPreLoadingThreadName;
    gMousePointerThreadName: EE_GAME_SIZE_gMousePointerThreadName;
    // 0x562fd8 the WON password the UI thread keeps
    gMultiplayerString: EE_GAME_SIZE_gMultiplayerString;
    // "2002.8.17.v1.00" (was Empire Earth.cpp's UWideString gGameVersion)
    gGameVersion: EE_GAME_SIZE_gU530BC8;
}

/// `&EEGamePreferences::sDefaultSettings` (16-byte aligned heap storage, initialized once).
pub fn default_settings() -> usize {
    static DEFAULT_SETTINGS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *DEFAULT_SETTINGS.get_or_init(|| {
        Box::into_raw(Box::new(Storage::<{ EE_GAME_SIZE_gGamePreferences * EE_GAME_STORAGE_FACTOR }>::zeroed()))
            as usize
    })
}

/// `gMiniMapTransformation` (was Empire Earth.cpp's `GETransformation gMiniMapTransformation`).
static MINI_MAP_TRANSFORMATION: std::sync::Mutex<ee_base::math::types::GeTransformation> =
    std::sync::Mutex::new(ee_base::math::types::GeTransformation {
        m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
    });

pub fn minimap_transformation() -> ee_base::math::types::GeTransformation {
    *MINI_MAP_TRANSFORMATION.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_minimap_transformation(t: ee_base::math::types::GeTransformation) {
    *MINI_MAP_TRANSFORMATION.lock().unwrap_or_else(|e| e.into_inner()) = t;
}

/// The save-game version (.rdata 0x4420ac/0x4420b0; the original wrote 0/250). The port's minor versions:
/// 251 the computer slots' engine (EEGameOptionsPlayer, EEPPlayerHelper; docs/AI_LUA_PLAN.md S0); 252 the next
/// engine's state and its script's memory after each computer player (docs/AI_LUA_PLAN.md 3.2); 253 the next engine's
/// AI id after each computer player's engine, and the lobby choices' new numbering (ee/EECPEngine.h); 254 the running
/// game's own values (ee/EESaveGameFiles.h EESaveHasLiveState, docs/RUST_PLAN.md R5a.2); 255 the UTF-8 text
/// (EESaveTextIsUtf8); 256 more of the running state (the AI's schedule, timers, targets and path requests, the path
/// manager, the area effects, contacts and tile order: EESaveHasRunningState); 257 the units' order in each map region
/// (EESaveHasRegionOrder); 258 the computer players' experiment timers (EESaveHasExperimentTimers); 259 their count of
/// units in production (EESaveHasProductionCount); 260 the towns' ids, order and counters (EESaveHasTowns); 261 the
/// computer players' gatherer lists as saved (EESaveHasGathererOrder); 262 the dead attackers the units still hold
/// (EESaveHasGhosts); 263 the continent manager as it is, with the herds' and towns' serials
/// (EESaveHasContinentRegions); 264 the attack sub groups' positions (EESaveHasSubGroupPosition); 265 the computer
/// players' claim ranges and danger zones (EESaveHasResourceState); 266 the order of the units their unit managers
/// track (EESaveHasUnitManagerOrder); 267 their repair and site timers (EESaveHasCivilizationTimers); 268 the towns'
/// areas (EESaveHasTownAreas); 269 the computer players' manager timers (EESaveHasManagerTimers); 270 the order of each
/// player's unit list (EESaveHasPlayerUnitOrder); 271 the computer players' intelligence files
/// (EESaveHasIntelligence); 272 the ghosts' resources and the gather goals' dead resources (EESaveHasGhostResources);
/// 273 the contagion manager's last helper id (EESaveHasContagionCounter); 274 the next engine's site walkers
/// (EECPNextState::mExplore: its state block's version 4); 275 the attack goals' dying targets and the goals' units out
/// of the world (EESaveHasGoalGhosts); 276 the units' tile searches in progress (EESaveHasPathSearches); 277 the wall
/// manager's path request (EESaveHasWallRequest); 278 the graph searches in progress (EESaveHasGraphSearches); 279 the
/// players' active groups (EESaveHasActiveGroups); 280 the per-unit Lua interface's state after the next engine's
/// (ee/EECPNextUnits.h, EESaveHasUnitsLuaState); 281 the computer players without the C++ managers' timers and
/// intelligence files, main's next engine state block (EESaveHasLuaOnlyComputers); 282 the players' tech nodes that
/// are not allowed (EESaveHasTechAllowed), the location goals' group path state; 283 every map tile's terrain type
/// (EESaveHasTileTypes).
pub static kSaveGameMajorVersion: u32 = 0;
/// See [`kSaveGameMajorVersion`].
pub static kSaveGameMinorVersion: u32 = 283;

// ---- the members' paths: C-layout mirrors of the C++ classes, for the offsets only (never instantiated)

/// `UString`: its Rust record's pointer.
type UStringM = EeUStringObj;

/// `UWideString`: its Rust record's pointer.
pub(crate) type UWideStringM = EeUWideStringObj;

/// `EEGameOptionsPlayer` (ee/EEGameOptions.h): its plain members' base, then the name.
#[repr(C)]
struct GameOptionsPlayerM {
    base: EeAppOptionsPlayerFields,
    mName: UWideStringM,
}

/// `EEGameOptions`: the plain members' base, the 16 slots, the four names, the lock.
#[repr(C)]
pub(crate) struct GameOptionsM {
    base: EeAppOptionsFields,
    mPlayers: [GameOptionsPlayerM; 16],
    mCampaignName: UWideStringM,
    mScenarioName: UWideStringM,
    mMapType: UWideStringM,
    mMapName: UWideStringM,
    mLock: *mut c_void,
}

/// `EEGameSettings` (ee/EEGamePreferences.h): the plain members' base, the options, the strings.
#[repr(C)]
struct GameSettingsM {
    base: EeAppSettingsFields,
    mGameOptions: GameOptionsM,
    mHostGameName: UWideStringM,
    mLoadGameName: UWideStringM,
    mLastQuickSave: UWideStringM,
    mLastAutoSave: UWideStringM,
    mPlayerName: UWideStringM,
    mSierraUserID: UWideStringM,
    mSierraGameName: UWideStringM,
    mRasterizerName: UStringM,
    mInstalledFromVolume: UStringM,
    mInstalledFromDirectory: UStringM,
    mLastGameFile: UStringM,
    mLastScenarioFile: UStringM,
    mWonNetPassword: UStringM,
    mScenarioAI: UStringM,
}

/// `EEGamePreferences`: the settings.
#[repr(C)]
struct GamePreferencesM {
    mSettings: GameSettingsM,
}

/// `EEPathManager`'s first members: the Rust manager, the region size (no vtable since game core round 25).
#[repr(C)]
struct PathManagerM {
    mRust: *mut c_void,
    mLC8: i32,
}

/// `EEAIContinentManager`: the Rust record (no vtable since player/tech round 9).
#[repr(C)]
struct ContinentManagerM {
    mRecord: EeAStarCmRecord,
}

/// `EEGameState`'s first members: its record (`EeGameStateFields`), the options.
#[repr(C)]
struct GameStateM {
    fields: ee_sim::records::EeGameStateFields,
    mGameOptions: GameOptionsM,
    /// (an `ESChecksum`: its Rust set)
    mChecksum: *mut ee_base::error::checksum::EeErrorChecksum,
}

/// `EEWorld` (ee/EEWorld.h): its two records, the dummy unit head, the two options, the camera control and voting.
#[repr(C)]
pub(crate) struct WorldM {
    pub(crate) rts: ee_sim::records::EeRtsWorldFields,
    pub(crate) fields: ee_sim::records::EeWorldFields,
    pub(crate) mUnits: *mut c_void,
    pub(crate) mGameOptions: GameOptionsM,
    pub(crate) mLobbyOptions: GameOptionsM,
    pub(crate) mCameraControl: crate::app::camera::EeAppCameraFields,
    pub(crate) mVoting: ee_sim::app::voting::EeAppVoting,
}

/// A member of the settings: its offset in `EEGamePreferences`.
macro_rules! pref {
    ($($f:tt)+) => { offset_of!(GamePreferencesM, mSettings.$($f)+) };
}

macro_rules! ee_refs {
    ($($name:ident = $object:ident + $offset:expr, $path:literal;)*) => {
        $(
            pub static $name: EeRef = EeRef($object.as_mut_ptr().wrapping_add($offset));
        )*
        /// The references: name, object, offset, and the member's path in build/clang/layout.json.
        #[cfg(test)]
        pub(crate) const REFS: &[(&str, &str, usize, &str)] =
            &[$((stringify!($name), stringify!($object), $offset, $path),)*];
    };
}

// data the original placed inside gGamePreferences, gPathManager, gContinentManager and gGameState (it addressed
// them as globals); the original's offsets are in the C++ headers' comments
ee_refs! {
    gDifficultyLevel2 = gGamePreferences + pref!(mGameOptions.base.mDifficulty), "mSettings.mGameOptions.mDifficulty";
    gPlayerName = gGamePreferences + pref!(mPlayerName), "mSettings.mPlayerName";
    gWonPlayerName = gGamePreferences + pref!(mSierraUserID), "mSettings.mSierraUserID";
    gHostedGameName = gGamePreferences + pref!(mSierraGameName), "mSettings.mSierraGameName";
    gLoadSavedGameName = gGamePreferences + pref!(mLastGameFile), "mSettings.mLastGameFile";
    gLoadScenarioName = gGamePreferences + pref!(mLastScenarioFile), "mSettings.mLastScenarioFile";
    gZoomLock = gGamePreferences + pref!(base.mZoomLock), "mSettings.mZoomLock";
    gDifficultyLevel = gGamePreferences + pref!(base.mComputerPlayerDifficultyLevel),
        "mSettings.mComputerPlayerDifficultyLevel";
    gGameWindowHeight = gGamePreferences + pref!(base.mGameWindowHeight), "mSettings.mGameWindowHeight";
    gGameWindowWidth = gGamePreferences + pref!(base.mGameWindowWidth), "mSettings.mGameWindowWidth";
    gTextureMipLevelsToDrop = gGamePreferences + pref!(base.mMIPLevelsToDrop), "mSettings.mMIPLevelsToDrop";
    gEffectDetail = gGamePreferences + pref!(base.mEffectDetail), "mSettings.mEffectDetail";
    gNetworkAdapter = gGamePreferences + pref!(base.mNetworkAdapter), "mSettings.mNetworkAdapter";
    gScreenIndex = gGamePreferences + pref!(base.mScreenID), "mSettings.mScreenID";
    gTexturePixelDepth = gGamePreferences + pref!(base.mTextureBitDepth), "mSettings.mTextureBitDepth";
    gHiddenUnitsMode = gGamePreferences + pref!(base.mL5BC), "mSettings.mL5BC";
    gZoomEnabled = gGamePreferences + pref!(base.mZoomEnabled), "mSettings.mZoomEnabled";
    gTrilinearFilter = gGamePreferences + pref!(base.mTrilinearFilter), "mSettings.mTrilinearFilter";
    gAmbientSoundEnabled = gGamePreferences + pref!(base.mAmbientSounds), "mSettings.mAmbientSounds";
    gMusicFollowsBattle = gGamePreferences + pref!(base.mMusicEnabled), "mSettings.mMusicEnabled";
    gOrthographicView = gGamePreferences + pref!(base.mB5D6), "mSettings.mB5D6";
    gUnitLighting = gGamePreferences + pref!(base.mUnitLighting), "mSettings.mUnitLighting";
    gEEAIRegionSize = gPathManager + offset_of!(PathManagerM, mLC8), "mLC8";
    gContinentManagerChecksum = gContinentManager + offset_of!(ContinentManagerM, mRecord.checksum),
        "mRecord.checksum";
    gGameStateLoadType = gGameState + offset_of!(GameStateM, mGameOptions.base.mLoadType), "mGameOptions.mLoadType";
    gGameStateIsMultiplayer = gGameState + offset_of!(GameStateM, mGameOptions.base.mIsMultiplayer),
        "mGameOptions.mIsMultiplayer";
}

// ---- the members' addresses, for Rust's direct use (the settings' and options' plain members, strings, lock)

/// `&gGameState`.
pub fn state() -> usize {
    gGameState.as_mut_ptr() as usize
}

/// `EEGameState::mGameOptions`.
pub const STATE_OPTIONS: usize = offset_of!(GameStateM, mGameOptions);
/// `EEGameState::mChecksum` (`ESChecksum::mRust`).
pub const STATE_CHECKSUM: usize = offset_of!(GameStateM, mChecksum);

/// `&gGamePreferences`.
pub fn prefs() -> usize {
    gGamePreferences.as_mut_ptr() as usize
}

/// `gGamePreferences.mSettings`' plain members (its base, EeAppSettingsFields).
pub fn settings() -> *mut EeAppSettingsFields {
    (prefs() + PREFS_SETTINGS) as *mut EeAppSettingsFields
}

/// The settings' plain members in place: the C++ preference globals (gAntiAliasing, gScreenIndex, gModelDetail, ...)
/// are references into them, so a Rust read or write here is the C++ global's.
pub fn with_pref<R>(f: impl FnOnce(&mut EeAppSettingsFields) -> R) -> R {
    // SAFETY: gGamePreferences' storage lives as long as the program; C++ and Rust use it on the same threads as before
    f(super::records::at_head_mut(settings() as usize, 0))
}

/// `EEGamePreferences::mSettings`.
pub const PREFS_SETTINGS: usize = offset_of!(GamePreferencesM, mSettings);
// EEGameSettings' members (the plain ones are its base, at 0)
pub const SET_OPTIONS: usize = offset_of!(GameSettingsM, mGameOptions);
pub const SET_HOST_GAME_NAME: usize = offset_of!(GameSettingsM, mHostGameName);
pub const SET_LAST_QUICK_SAVE: usize = offset_of!(GameSettingsM, mLastQuickSave);
pub const SET_LAST_AUTO_SAVE: usize = offset_of!(GameSettingsM, mLastAutoSave);
pub const SET_PLAYER_NAME: usize = offset_of!(GameSettingsM, mPlayerName);
pub const SET_SIERRA_USER_ID: usize = offset_of!(GameSettingsM, mSierraUserID);
pub const SET_SIERRA_GAME_NAME: usize = offset_of!(GameSettingsM, mSierraGameName);
pub const SET_RASTERIZER_NAME: usize = offset_of!(GameSettingsM, mRasterizerName);
pub const SET_INSTALLED_VOLUME: usize = offset_of!(GameSettingsM, mInstalledFromVolume);
pub const SET_INSTALLED_DIRECTORY: usize = offset_of!(GameSettingsM, mInstalledFromDirectory);
pub const SET_LAST_GAME_FILE: usize = offset_of!(GameSettingsM, mLastGameFile);
pub const SET_LAST_SCENARIO_FILE: usize = offset_of!(GameSettingsM, mLastScenarioFile);
pub const SET_WON_NET_PASSWORD: usize = offset_of!(GameSettingsM, mWonNetPassword);
/// `EEGameSettings.mScenarioAI` (the `ai.scenario_engine` setting; a `UString`)
pub const SET_SCENARIO_AI: usize = offset_of!(GameSettingsM, mScenarioAI);
/// the last game options' map type
pub const SET_MAP_TYPE: usize = offset_of!(GameSettingsM, mGameOptions) + offset_of!(GameOptionsM, mMapType);
// EEGameOptions' members (the plain ones are its base, at 0)
pub const OPT_CAMPAIGN_NAME: usize = offset_of!(GameOptionsM, mCampaignName);
pub const OPT_SCENARIO_NAME: usize = offset_of!(GameOptionsM, mScenarioName);
pub const OPT_MAP_TYPE: usize = offset_of!(GameOptionsM, mMapType);
pub const OPT_MAP_NAME: usize = offset_of!(GameOptionsM, mMapName);
pub const OPT_LOCK: usize = offset_of!(GameOptionsM, mLock);

/// `&o->mPlayers[i]` (its plain members, the slot's base).
pub fn opt_slot(o: usize, i: u32) -> usize {
    o + offset_of!(GameOptionsM, mPlayers) + i as usize * core::mem::size_of::<GameOptionsPlayerM>()
}

/// `&o->mPlayers[i].mName`.
pub fn opt_slot_name(o: usize, i: u32) -> usize {
    opt_slot(o, i) + offset_of!(GameOptionsPlayerM, mName)
}

/// `&player->mName` of an `EEGameOptionsPlayer`.
pub fn opt_player_name(player: usize) -> usize {
    player + offset_of!(GameOptionsPlayerM, mName)
}

/// Allocates an `EEGameOptions` on the Rust heap and initializes it as a copy of `other` (was `new EEGameOptions(other)`).
///
/// # Safety
/// `other` is a live `EEGameOptions*`.
pub(crate) unsafe fn new_game_options_copy(other: usize) -> usize {
    let mut opts = Box::new(GameOptionsM {
        base: core::mem::zeroed(),
        mPlayers: core::array::from_fn(|_| {
            let mut slot = GameOptionsPlayerM { base: core::mem::zeroed(), mName: UWideStringM::new() };
            slot.base = crate::app::game_options::player_default();
            slot
        }),
        mCampaignName: UWideStringM::new(),
        mScenarioName: UWideStringM::new(),
        mMapType: UWideStringM::new(),
        mMapName: UWideStringM::new(),
        mLock: core::ptr::null_mut(),
    });
    let ptr = (&mut *opts as *mut GameOptionsM).cast::<c_void>();
    crate::gamecpp::options::ee_gamecpp_options_copy(ptr, other as *const c_void);
    Box::into_raw(opts) as usize
}

/// Destroys and frees an `EEGameOptions` allocated by [`new_game_options_copy`] (was `delete options`).
///
/// # Safety
/// `ptr` was returned by [`new_game_options_copy`] (or 0) and is not used again.
pub(crate) fn delete_game_options(ptr: usize) {
    if ptr == 0 {
        return;
    }
    let mut opts = super::take_boxed::<GameOptionsM>(ptr);
    let lock = opts.mLock as usize;
    if lock != 0 {
        super::take_boxed::<ee_base::ts::EeTsLock>(lock).destroy(&ee_base::ts::PlatHost);
    }
    super::wstr::free_wide(&mut opts.mCampaignName);
    super::wstr::free_wide(&mut opts.mScenarioName);
    super::wstr::free_wide(&mut opts.mMapType);
    super::wstr::free_wide(&mut opts.mMapName);
    for slot in &mut opts.mPlayers {
        super::wstr::free_wide(&mut slot.mName);
    }
}

/// Initializes an `EEGameOptions` in place (was `EEGameOptions::EEGameOptions`).
#[cfg(not(test))]
fn init_game_options(o: &mut GameOptionsM) {
    for slot in &mut o.mPlayers {
        slot.base = crate::app::game_options::player_default();
        slot.mName = UWideStringM::new();
    }
    o.mCampaignName = UWideStringM::new();
    o.mScenarioName = UWideStringM::new();
    o.mMapType = UWideStringM::new();
    o.mMapName = UWideStringM::new();
    o.mLock = core::ptr::null_mut();
    crate::gamecpp::options::ee_gamecpp_options_init((o as *mut GameOptionsM).cast());
}

/// Initializes an `EEGameSettings` in place (was `EEGameSettings::EEGameSettings`).
#[cfg(not(test))]
fn init_game_settings(s: &mut GameSettingsM) {
    init_game_options(&mut s.mGameOptions);
    s.mHostGameName = UWideStringM::new();
    s.mLoadGameName = UWideStringM::new();
    s.mLastQuickSave = UWideStringM::new();
    s.mLastAutoSave = UWideStringM::new();
    s.mPlayerName = UWideStringM::new();
    s.mSierraUserID = UWideStringM::new();
    s.mSierraGameName = UWideStringM::new();
    s.mRasterizerName = UStringM::new();
    s.mInstalledFromVolume = UStringM::new();
    s.mInstalledFromDirectory = UStringM::new();
    s.mLastGameFile = UStringM::new();
    s.mLastScenarioFile = UStringM::new();
    s.mWonNetPassword = UStringM::new();
    // SAFETY: `s.base` is valid for initialization.
    unsafe { crate::app::settings_ffi::ee_app_settings_default(&mut s.base) };
    s.mRasterizerName.assign_str("Direct3D");
}

/// Constructs all Rust-owned global objects in original link order (was `EE_CONSTRUCT_GLOBAL` in Empire Earth.cpp).
/// Called once at startup from `ee_rust_init`.
#[cfg(not(test))]
pub(crate) unsafe fn init_globals() {
    fn init_us(slot: *mut u8, s: &core::ffi::CStr) {
        *crate::gamecpp::records::at_head_mut::<EeUStringObj>(slot as usize, 0) =
            EeUStringObj::from_bytes(s.to_bytes());
    }
    fn init_uws(slot: *mut u8, s: Option<&core::ffi::CStr>) {
        *crate::gamecpp::records::at_head_mut::<EeUWideStringObj>(slot as usize, 0) = match s {
            Some(t) => EeUWideStringObj::from_bytes(t.to_bytes()),
            None => EeUWideStringObj::new(),
        };
    }
    init_uws(gGameVersion.as_mut_ptr().cast(), Some(c"2002.8.17.v1.00"));
    init_game_settings(crate::gamecpp::records::at_head_mut(default_settings(), 0));
    init_uws(gU530BC8.as_mut_ptr().cast(), None);
    init_us(gSavedGameExtension.as_mut_ptr().cast(), c".ees");
    init_us(gScenarioExtension.as_mut_ptr().cast(), c".scn");
    init_us(gU530B88.as_mut_ptr().cast(), c".ssa");
    init_us(gCampaignExtension.as_mut_ptr().cast(), c".ssa");
    init_game_settings(crate::gamecpp::records::ref_mut(gGamePreferences.as_mut_ptr().cast()));

    let w = gWorld.as_mut_ptr().cast::<WorldM>();
    (*w).mUnits = core::ptr::null_mut();
    init_game_options(crate::gamecpp::records::ref_mut(addr_of_mut!((*w).mGameOptions)));
    init_game_options(crate::gamecpp::records::ref_mut(addr_of_mut!((*w).mLobbyOptions)));
    let cam = addr_of_mut!((*w).mCameraControl);
    crate::gamecpp::camera_io::ee_gamecpp_camera_new(cam.cast(), cam);
    crate::rts::world::ffi::construct_direct(w as usize);
    crate::gamecpp::world::ee_gamecpp_world_init(w.cast());

    let pm = gPathManager.as_mut_ptr().cast::<PathManagerM>();
    (*pm).mRust = ee_sim::astar::pm::install(crate::path_host::ee_game_path_host).cast();
    (*pm).mLC8 = 5;

    let cm = gContinentManager.as_mut_ptr().cast::<ContinentManagerM>();
    addr_of_mut!((*cm).mRecord).write(EeAStarCmRecord::new());
    ee_sim::astar::world_view::ee_astar_world_view_set_manager(addr_of_mut!((*cm).mRecord));

    let st = gGameState.as_mut_ptr().cast::<GameStateM>();
    init_game_options(crate::gamecpp::records::ref_mut(addr_of_mut!((*st).mGameOptions)));
    (*st).mChecksum = Box::into_raw(Box::new(ee_base::error::checksum::EeErrorChecksum::new(true)));
    crate::gamecpp::state::ee_gamecpp_state_init(st.cast());

    // gUnitSetManager: empty; gAEManager: Rust Vecs initialized in place.
    gAEManager
        .as_mut_ptr()
        .cast::<ee_sim::tech::area_effect::EeAreaEffectManagerFields>()
        .write(ee_sim::tech::area_effect::EeAreaEffectManagerFields::default());
    crate::gamecpp::ambient_io::init_game();

    init_uws(gCampaignAOCRoman.as_mut_ptr().cast(), Some(c"AOCRoman"));
    init_uws(gCampaignAOCPacific.as_mut_ptr().cast(), Some(c"AOCPacific"));
    init_uws(gCampaignAOCAsian.as_mut_ptr().cast(), Some(c"AOCAsian"));
    init_uws(gCampaignEEDemo.as_mut_ptr().cast(), Some(c"EEDemo"));
    init_uws(gCampaignEELearning.as_mut_ptr().cast(), Some(c"EELearningCampaign"));
    init_uws(gU52A280.as_mut_ptr().cast(), Some(c"een1ve1s_"));
    init_us(gGraphicsThreadName.as_mut_ptr().cast(), c"Graphics");
    init_us(gDataPreLoadingThreadName.as_mut_ptr().cast(), c"DataPreLd");
    init_us(gMousePointerThreadName.as_mut_ptr().cast(), c"MousePtr");
}

/// The C++ class each storage holds, as build/clang/layout.json names it (the tests).
#[cfg(test)]
fn class_of(object: &str) -> &'static str {
    match object {
        "gGamePreferences" => "EEGamePreferences",
        "gPathManager" => "EEPathManager",
        "gContinentManager" => "EEAIContinentManager",
        "gGameState" => "EEGameState",
        "gViewport" => "GEViewport",
        "gWorld" => "EEWorld",
        "gTechTree" => "EETechTree",
        "gAEManager" => "EEAEManager",
        "gAmbientSoundManager" => "EEAmbientSoundManager",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_and_counts() {
        assert_eq!(OBJECTS.len(), 25);
        assert_eq!(REFS.len(), 26);
        let mut names: Vec<_> = OBJECTS.iter().map(|o| o.0).chain(REFS.iter().map(|r| r.0)).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), OBJECTS.len() + REFS.len());
    }

    #[test]
    fn references_point_into_their_objects() {
        let base = gGamePreferences.as_mut_ptr() as usize;
        assert_eq!(gPlayerName.0 as usize - base, pref!(mPlayerName));
        let cm = gContinentManager.as_mut_ptr() as usize;
        assert_eq!(gContinentManagerChecksum.0 as usize - cm, offset_of!(ContinentManagerM, mRecord.checksum));
        for (name, _, offset, _) in REFS {
            assert!(*offset < EE_GAME_SIZE_gGamePreferences, "{name}");
        }
        assert_eq!(core::mem::align_of::<Storage<8>>(), 16);
        assert_eq!(kSaveGameMinorVersion, 283);
    }

    type Layout = std::collections::HashMap<String, (u64, std::collections::HashMap<String, u64>)>;

    /// layout.json (`{"class": {"fields": {"path": offset, ...}, "size": n}, ...}`, one key per line) -> class ->
    /// (size, fields).
    fn parse_layout(text: &str) -> Layout {
        let mut layout = Layout::new();
        let mut class: Option<String> = None;
        let mut fields = std::collections::HashMap::new();
        let key = |line: &str| {
            line.strip_prefix('"').and_then(|l| l.rsplit_once("\": ")).map(|(k, v)| (k.to_string(), v.to_string()))
        };
        for line in text.lines() {
            let Some((k, v)) = key(line.trim()) else { continue };
            if v == "{" && k != "fields" {
                class = Some(k);
                fields = std::collections::HashMap::new();
            } else if k == "size" {
                if let Some(c) = class.take() {
                    layout.insert(c, (v.trim_end_matches(',').parse().unwrap_or(0), std::mem::take(&mut fields)));
                }
            } else if let Ok(n) = v.trim_end_matches(',').parse() {
                fields.insert(k, n);
            }
        }
        layout
    }

    /// The Windows build's record layouts (tools/harness/layout_gen.py: build/clang/layout.json), when a build left
    /// them: every reference's offset, and every object's size within its storage.
    #[test]
    fn offsets_match_the_build_layout() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/clang/layout.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("{}: no build layout, not checked", path.display());
            return;
        };
        let layout = parse_layout(&text);
        let field = |class: &str, path: &str| -> Option<u64> {
            let fields = &layout.get(class)?.1;
            // (an empty member prefixed its successors' names with "(empty)." until layout_gen.py's depth fix, LLE/UI
            // round 2)
            fields.get(path).or_else(|| fields.get(&format!("(empty).{path}"))).copied()
        };
        let size = |class: &str| layout.get(class).map(|r| r.0).unwrap_or_else(|| panic!("{class}: no record"));
        if !cfg!(windows) {
            return; // the layouts are the Windows build's
        }
        for (name, object, offset, path) in REFS {
            let class = class_of(object);
            if !layout.contains_key(class) {
                continue; // class is now 100% Rust-owned (header deleted)
            }
            assert_eq!(field(class, path), Some(*offset as u64), "{name}: {class}.{path}");
        }
        for (name, bytes) in OBJECTS {
            let class = class_of(name);
            // (EE_CONSTRUCT_GLOBAL's static_assert checks every size; the dump sees most of the classes)
            let Some(&(real, _)) = layout.get(class) else { continue };
            assert!(real as usize <= bytes * EE_GAME_STORAGE_FACTOR, "{name}: {class} is {real} bytes");
        }
        for (class, bytes) in [("UString", EE_GAME_SIZE_gSavedGameExtension), ("UWideString", EE_GAME_SIZE_gU52A280)] {
            if layout.contains_key(class) {
                assert_eq!(size(class), bytes as u64, "{class}");
            }
        }
        assert_eq!(opt_slot_name(0, 1) - opt_slot(0, 1), 40, "EEGameOptionsPlayer.mName");
        if layout.contains_key("EEGameOptions") {
            assert_eq!(size("EEGameOptions"), core::mem::size_of::<GameOptionsM>() as u64);
            assert_eq!(field("EEGameOptions", "mPlayers"), Some((opt_slot(0, 0)) as u64));
            assert_eq!(field("EEGameOptions", "mLock"), Some(OPT_LOCK as u64));
        }
        if layout.contains_key("EEGameState") {
            assert_eq!(field("EEGameState", "mChecksum"), Some(STATE_CHECKSUM as u64));
            assert_eq!(field("EEGameState", "mGameOptions"), Some(STATE_OPTIONS as u64));
        }
        if layout.contains_key("EEWorld") {
            assert_eq!(size("EEWorld"), core::mem::size_of::<WorldM>() as u64);
            assert_eq!(field("EEWorld", "mGameOptions"), Some(offset_of!(WorldM, mGameOptions) as u64));
            assert_eq!(field("EEWorld", "mLobbyOptions"), Some(offset_of!(WorldM, mLobbyOptions) as u64));
            assert_eq!(field("EEWorld", "mCameraControl"), Some(offset_of!(WorldM, mCameraControl) as u64));
            assert_eq!(field("EEWorld", "mVoting"), Some(offset_of!(WorldM, mVoting) as u64));
        }
        if layout.contains_key("EEGameSettings") {
            assert_eq!(field("EEGameSettings", "mWonNetPassword"), Some(SET_WON_NET_PASSWORD as u64));
            assert_eq!(field("EEGameSettings", "mGameOptions.mMapType"), Some(SET_MAP_TYPE as u64));
            assert_eq!(field("EEGamePreferences", "mSettings"), Some(PREFS_SETTINGS as u64));
            assert_eq!(size("EEGameSettings"), core::mem::size_of::<GameSettingsM>() as u64);
        }
    }
}
