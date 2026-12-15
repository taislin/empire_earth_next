//! The computer player's block of a saved game (`EEComputerPlayer::Load` 0x2fd50 and `Save` 0x3d677) as one
//! sequence each over the record ([`EeCpFields`]) and its stream ([`SaveFile`]), including
//! the placement's blocks, the resource centres, the favourite types' history).
//!
//! Load and Save share their field order: the `seg_*` lists below are used by both. Between them sit the parts the
//! two do differently: the enable-time flag (saved as false: a loaded game schedules its next manager-enable check
//! afresh), the next attack and expansion times (saved relative to the game clock; `RestoreManagers` rebases them),
//! the centres and the history. A retail file (to 0.250) holds the deleted C++ managers' blocks, stepped over
//! ([`legacy_load`]); a port save of 0.251-0.280 holds them with the port's additions and does not load. The
//! original's 0.229-0.231 block (its seventh) lacks the four fields `mLF14`.. (read from 0.232), the space dock pair
//! is read from 0.236 and the favourite space type from 0.237.
//!
//! Kept quirks: a field read leaves what the file left when it fails (the host's read-into-the-old-value); the
//! history's first value of each entry is read even after a failed read (its second is not); the running state
//! (0.256 on) is read into temporaries the caller applies at the first tick (`EEAfterLoad`), and `favorites_ok`
//! tells the caller whether the original would have registered the favourite types' restore before those reads.
//!
//! The record is read and written through its raw pointer field by field, never by a reference held across a host
//! call.

#![allow(non_snake_case)]
// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts to and from the 32-bit file words are
// needed there
#![allow(clippy::unnecessary_cast)]

use super::ffi::EE_CP_LEGACY_LAST_VERSION;
use super::fields::EeCpFields;
use super::file::{SaveFile, FAILED, OK};
use super::legacy_load;
/// The live placement and resource centres are stored separately from the
/// player's copied fields. Keep the shared stream position across sections.
pub trait Sections {
    fn load_placement(&mut self, file: &mut SaveFile) -> i32;
    fn save_placement(&mut self, file: &mut SaveFile) -> i32;
    fn town_tile(&self) -> [i32; 2];
    fn set_town_tile(&mut self, tile: [i32; 2]);
    fn load_center(&mut self, file: &mut SaveFile) -> i32;
    fn save_center(&mut self, file: &mut SaveFile, index: usize) -> i32;
}

/// What a load read past the fields: the running state of a 0.256-or-later save (the caller puts it back at the
/// first tick) and whether the fields read without an error before it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCpLoaded {
    /// the result was kErrorOK after the favourite space type (the original registered the favourites' restore
    /// there, for a 0.254-or-later save)
    pub favorites_ok: bool,
    /// the running state below was read
    pub running: bool,
    pub population_cap: i32,
    pub enable_time_set: bool,
    pub regroup_pending: bool,
    pub next_population_time: i32,
    pub last_damaged_time: i32,
}

/// Apply the stream snapshot after file callbacks and capture the post-load
/// slot, history and queue together. A partially read block still changes
/// the live fields but need not register both first-tick edits.
pub(super) struct LoadedPlayer {
    pub player: u64,
    pub snapshot: EeCpFields,
    pub loaded: EeCpLoaded,
    pub live: bool,
}

struct Favorites {
    types: [u32; 4],
    history: Vec<(u32, i32)>,
}

pub(super) struct Restore {
    fixups: std::sync::Arc<crate::world::game_hooks::LoadQueue>,
    player: u64,
    slot: Option<crate::ids::PlayerId>,
    favorites: Option<Favorites>,
    running: Option<EeCpLoaded>,
}

impl super::Change for LoadedPlayer {
    type Output = Restore;
    fn apply_in(self, world: &mut crate::World) -> Restore {
        let player = world.player_by_handle_mut(self.player).expect("registered player");
        let slot = player.player_id();
        let f = &mut player.computer_mut().expect("computer player").fields;
        f.apply_load(self.snapshot);
        let favorites = (self.live && self.loaded.favorites_ok).then(|| Favorites {
            types: [f.mFavoriteLandType, f.mFavoriteSeaType, f.mFavoriteAirType, f.mFavoriteSpaceType],
            history: f.lists().history.clone(),
        });
        Restore {
            fixups: world.shared.fixups.clone(),
            slot,
            player: self.player,
            favorites,
            running: self.loaded.running.then_some(self.loaded),
        }
    }
}

impl Restore {
    pub(super) fn enqueue(self) {
        let Self { fixups, slot, player, favorites, running } = self;
        if let Some(saved) = favorites {
            fixups.after_load_world(Box::new(move |w| {
                let Some(f) = restored_fields(w, slot, player) else { return };
                [f.mFavoriteLandType, f.mFavoriteSeaType, f.mFavoriteAirType, f.mFavoriteSpaceType] = saved.types;
                f.lists_mut().history = saved.history;
            }));
        }
        if let Some(loaded) = running {
            fixups.after_load_world(Box::new(move |w| {
                let Some(f) = restored_fields(w, slot, player) else { return };
                f.mPopulationCap = loaded.population_cap as _;
                f.mIsEnableTimeSet = loaded.enable_time_set;
                f.mRegroupPending = loaded.regroup_pending;
                f.mNextPopulationTime = loaded.next_population_time as _;
                f.mLastDamagedTime = loaded.last_damaged_time as _;
            }));
        }
    }
}

fn restored_fields(
    world: &mut crate::World,
    slot: Option<crate::ids::PlayerId>,
    player: u64,
) -> Option<&mut EeCpFields> {
    let p = world.player_mut(slot?)?;
    if p.as_handle() != player {
        return None;
    }
    Some(&mut p.computer_mut()?.fields)
}

/// The save versions' predicates (ee/EESaveGameFiles.h).
pub fn has_live_state(major: u32, minor: u32) -> bool {
    major > 0 || minor >= 254
}
pub fn has_running_state(major: u32, minor: u32) -> bool {
    major > 0 || minor >= 256
}
pub fn has_lua_only_computers(major: u32, minor: u32) -> bool {
    major > 0 || minor >= 281
}

/// A field's `FSFile` overload: 4-byte `long`/`unsigned long`, `float`, `bool`.
pub trait Prim: Copy {
    fn load(f: &mut SaveFile, old: Self) -> (i32, Self);
    fn save(f: &mut SaveFile, v: Self) -> i32;
}
impl Prim for i32 {
    fn load(f: &mut SaveFile, old: Self) -> (i32, Self) {
        let (r, v) = f.read_long(old as i32);
        (r, v as i32)
    }
    fn save(f: &mut SaveFile, v: Self) -> i32 {
        f.write_long(v as i32)
    }
}
impl Prim for u32 {
    fn load(f: &mut SaveFile, old: Self) -> (i32, Self) {
        let (r, v) = f.read_ulong(old as u32);
        (r, v as u32)
    }
    fn save(f: &mut SaveFile, v: Self) -> i32 {
        f.write_ulong(v as u32)
    }
}
impl Prim for f32 {
    fn load(f: &mut SaveFile, old: Self) -> (i32, Self) {
        f.read_float(old)
    }
    fn save(f: &mut SaveFile, v: Self) -> i32 {
        f.write_float(v)
    }
}
impl Prim for bool {
    fn load(f: &mut SaveFile, old: Self) -> (i32, Self) {
        f.read_bool(old)
    }
    fn save(f: &mut SaveFile, v: Self) -> i32 {
        f.write_bool(v)
    }
}

/// `if (theResult == kErrorOK) theResult = inFile.Read(field)` per field: the value read (or left) stored back.
macro_rules! load_fields {
    ($f:expr, $r:expr, $p:expr; $($n:ident),* $(,)?) => {
        $(
            if $r == OK {
                let (res, v) = Prim::load($f, $p.$n);
                $p.$n = v;
                $r = res;
            }
        )*
    };
}

/// `if (theResult == kErrorOK) theResult = outFile.Write(field)` per field.
macro_rules! save_fields {
    ($f:expr, $r:expr, $p:expr; $($n:ident),* $(,)?) => {
        $(
            if $r == OK {
                $r = Prim::save($f, $p.$n);
            }
        )*
    };
}

// The field order the two share (the original's `Load` and `Save`, in their order)
macro_rules! seg_a {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mLBD4, mFavoriteLandType, mNextEnableTime,
        )
    };
}
macro_rules! seg_b {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mBuildingDamaged, mCitizenDamaged, mIsStarted,
        )
    };
}
macro_rules! seg_c {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mActive,
        )
    };
}
macro_rules! seg_d {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mUsesFishing, mUnitCostMedium, mCarrierMaxPerGroup, mCarrierPopPercentage, mCarrierChance,
            mNumAirExplorers, mComputerAggression, mAttackEnemyChance, mAttackToClaimResourceChance,
            mAttackForRevengeChance, mAttackGroupSizeMax, mAttackGroupSizeMin, mAttackFrequencyPerEpoch,
            mAttackFrequencyCeiling, mAttackFrequencyFloor, mAttackFrequencyMax, mAttackFrequencyMin,
            mInitialAttackDelayPerEpoch, mAttackDelayCeiling, mAttackDelayFloor, mInitialAttackDelayMax,
            mInitialAttackDelayMin, mSpecializedUnitPercentage, mTownGuardPercentage, mLD78, mLD7C,
            mCitizenPercentage, mDefenseGroupSizeMax, mDefenseGroupSizeMin, mEpochFrequencyMax,
            mEpochFrequencyMin, mGuardContinentPercentage, mGuardChokepointAirPercentage,
            mGuardChokepointPercentage, mGuardHighGroundPercentage, mFC38, mFC3C, mFC40, mFC44, mFC48, mFC4C,
            mFC50, mFC54, mFC58, mGuardTownPercentage, mGuardTownLandPercentage, mGuardWaterwayPercentage,
            mHeroMaxPerGroup, mHeroPopPercentage, mHeroChance, mNumImprovedUnitTypes, mNumImprovedAttributes,
            mReplenishDelayMax, mReplenishDelayMin, mNumLandExplorers, mNumChokePointsToGuard, mAirportMax,
            mArcheryRangeMax, mBarracksMax, mDockMax, mGranaryMax, mHospitalMax, mCyberFactoryMax, mCyberLabMax,
            mNavalYardMax, mUniversityMax, mSiegeFactoryMax, mStableMax, mTempleMax, mDefensiveUnitCap,
            mMaxAttackResponseRange, mMilitaryPopPercentage, mAidThreatThreshold, mPriestMaxPerGroup,
            mPriestPopPercentage, mPriestChance, mProphetMaxPerGroup, mProphetPopPercentage, mProphetChance,
            mResearchFrequency, mDropOffDistance, mNumSeaExplorers, mMaxEnabledManagers, mManagerAttackWait,
            mManagerEpochAdvanceWait, mEnableStockProduction, mEnableStockResource, mEnableStockCivilization,
            mEnableStockExploration, mEnableStockDefense, mEnableStockBuild, mLE80, mEnableStockResearch,
            mEnableStockCombat, mEnableInterval, mMilitaryCountWeight, mWorkerCountWeight, mUnitsPerAirport,
            mUnitsPerArcheryRange, mUnitsPerBarracks, mUnitsPerDock, mUnitsPerGranary, mUnitsPerHospital,
            mUnitsPerCyberFactory, mUnitsPerCyberLab, mUnitsPerNavalYard, mUnitsPerUniversity,
            mUnitsPerSiegeFactory, mUnitsPerStable, mUnitsPerTemple, mCanBuild, mIsCheating, mCanDefend, mBF4E,
            mCanExplore, mCanGather, mIsCitizenPercentageSet, mCanAttack, mIgnoreOthers, mDifficulty,
            mAttackFrequencyModifierEasy, mAttackFrequencyModifierHard, mAttackDelayModifierEasy,
            mAttackDelayModifierHard, mAttackGroupModifierEasy, mAttackGroupModifierHard,
            mUnitCostReductionEasy, mUnitCostReductionHard, mEpochFrequencyModifierEasy,
            mEpochFrequencyModifierHard, mPopLimitAdjustmentEasy, mPopLimitAdjustmentHard,
            mResearchFrequencyModifierEasy, mResearchFrequencyModifierHard,
        )
    };
}
macro_rules! seg_e {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mUnitsPerTankFactory, mTankFactoryMax, mMinMilitaryBuildingsEasy, mMinMilitaryBuildingsEasyDM,
            mMinMilitaryBuildingsMedium, mMinMilitaryBuildingsMediumDM, mMinMilitaryBuildingsHard,
            mMinMilitaryBuildingsHardDM, mRPSSelectionNonIslands, mRPSSelectionIslands, mSpecializedUnitChance,
            mDMEarlyAttackTime, mDMEarlyAttackScale, mNavalUnitWeight, mAirUnitWeight,
        )
    };
}
macro_rules! seg_f {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mMaxFlameThrowers, mAttackStarted, mDefensiveUnitUpdateEasy, mDefensiveUnitUpdateMedium,
            mDefensiveUnitUpdateHard, mDMDefensiveUnitUpdateEasy, mDMDefensiveUnitUpdateMedium,
            mDMDefensiveUnitUpdateHard, mTownGuardUpdateEasy, mTownGuardUpdateMedium, mTownGuardUpdateHard,
            mDMTownGuardUpdateEasy, mDMTownGuardUpdateMedium, mDMTownGuardUpdateHard, mPopLimitAdjustmentMedium,
            mAttackGroupModifierMedium, mAssistAlliesDelayEasy, mAssistAlliesDelayMedium,
            mAssistAlliesDelayHard, mShipsToMaintainDMEasy, mShipsToMaintainDMMedium, mShipsToMaintainDMHard,
            mShipsToMaintainEasy, mShipsToMaintainMedium, mShipsToMaintainHard, mShipMaintenanceTimer,
            mSiegeWeaponPercentage, mBonzaiAttackLevel, mFavoriteSeaType, mFavoriteAirType,
            mNextIslandExpansionTime, mExpansionTimerEasy, mExpansionTimerMedium, mExpansionTimerHard,
        )
    };
}
macro_rules! seg_g {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mLF14, mLF1C, mLF18, mLF20,
        )
    };
}
macro_rules! seg_h {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mUnitsPerSpaceDock, mSpaceDockMax,
        )
    };
}
macro_rules! seg_i {
    ($m:ident, $($a:tt)*) => {
        $m!($($a)*;
            mFavoriteSpaceType,
        )
    };
}
/// `EEComputerPlayer::Load` after `EEPlayer::Load` (whose result is `r`): the refusals, the managers' blocks (or a
/// retail file's legacy blocks), the fields, the centres, the history; `out` gets the running state.
pub fn load(
    sections: &mut impl Sections,
    f: &mut SaveFile<'_>,
    p: &mut EeCpFields,
    major: u32,
    minor: u32,
    r: i32,
    out: &mut EeCpLoaded,
) -> i32 {
    let mut r = r;
    *out = EeCpLoaded::default();
    // only the original's last two blocks load (from 0.229: the Learning Campaign's scenarios are 0.231 files)
    if r == OK && major == 0 && minor < 0xe5 {
        return FAILED;
    }
    let legacy = major == 0 && minor <= EE_CP_LEGACY_LAST_VERSION;
    if r == OK && !legacy && !has_lua_only_computers(major, minor) {
        return FAILED;
    }
    // the combat manager's block: a retail file's (skipped); none since stage 6 (the empty EECPCombatManager wrote
    // nothing; deleted in the AI Thread cluster's round 2)
    if r == OK && legacy {
        r = legacy_load::skip_combat_manager(f, major, minor);
    }
    if r == OK && legacy {
        let mut tile = sections.town_tile();
        r = legacy_load::skip_civilization_manager(f, major, minor, &mut tile);
        sections.set_town_tile(tile);
        if r == OK {
            r = legacy_load::skip_exploration_manager(f, major, minor);
        }
    } else if r == OK {
        r = sections.load_placement(f); // (stage 6: the managers' block is the town centre tile)
    }
    seg_a!(load_fields, f, r, p);
    load_fields!(f, r, p; mIsEnableTimeSet);
    seg_b!(load_fields, f, r, p);
    load_fields!(f, r, p; mNextAttackTime);
    seg_c!(load_fields, f, r, p);
    let mut count = 0u32;
    if r == OK {
        (r, count) = f.read_ulong(count);
        if r == OK {
            // a resource center's read error is reported (it used to be discarded)
            let mut i = 0;
            while i < count && r == OK {
                r = sections.load_center(f);
                i += 1;
            }
        }
    }
    seg_d!(load_fields, f, r, p);
    load_fields!(f, r, p; mNextExpansionTime);
    seg_e!(load_fields, f, r, p);
    if r == OK {
        (r, count) = f.read_ulong(count);
        if r == OK {
            let history = &mut p.lists_mut().history;
            history.resize(count as usize, (0, 0));
            for entry in history.iter_mut() {
                let (rf, first) = f.read_ulong(entry.0 as u32);
                entry.0 = first as u32;
                r = rf;
                if r == OK {
                    let (rs, second) = f.read_long(entry.1 as i32);
                    entry.1 = second as i32;
                    r = rs;
                }
            }
        }
    }
    seg_f!(load_fields, f, r, p);
    // (0.229-0.231, the original's seventh block: the same fields up to here, without these four)
    if major > 0 || minor >= 0xe8 {
        seg_g!(load_fields, f, r, p);
    }
    if major > 0 || minor >= 0xec {
        seg_h!(load_fields, f, r, p);
    }
    if major > 0 || minor >= 0xed {
        seg_i!(load_fields, f, r, p);
    }
    out.favorites_ok = r == OK;
    // port (0.256): the running values the original saved otherwise or not at all, put back at the first tick
    if r == OK && has_running_state(major, minor) {
        let mut v = EeCpLoaded { favorites_ok: true, ..Default::default() };
        let mut word = 0i32;
        (r, word) = f.read_long(word);
        v.population_cap = word as i32;
        if r == OK {
            (r, v.enable_time_set) = f.read_bool(false);
        }
        if r == OK {
            (r, v.regroup_pending) = f.read_bool(false);
        }
        if r == OK {
            (r, word) = f.read_long(0);
            v.next_population_time = word as i32;
        }
        if r == OK {
            (r, word) = f.read_long(0);
            v.last_damaged_time = word as i32;
        }
        if r == OK {
            v.running = true;
            *out = v;
        }
    }
    r
}

/// `EEComputerPlayer::Save` after `EEPlayer::Save` (whose result is `r`): the managers' blocks, the fields (the
/// enable-time flag as false, the next attack and expansion times relative to `game_time`), the centres, the
/// history and the running state.
pub fn save(
    sections: &mut impl Sections,
    f: &mut SaveFile<'_>,
    p: &EeCpFields,
    major: u32,
    minor: u32,
    game_time: u32,
    r: i32,
) -> i32 {
    let mut r = r;
    if r == OK {
        r = sections.save_placement(f);
    }
    seg_a!(save_fields, f, r, p);
    if r == OK {
        r = f.write_bool(false);
    }
    seg_b!(save_fields, f, r, p);
    if r == OK {
        r = f.write_ulong((p.mNextAttackTime as u32).wrapping_sub(game_time));
    }
    seg_c!(save_fields, f, r, p);
    if r == OK {
        let count = p.lists().centers.len() as u32;
        r = f.write_ulong(count);
        // a resource center's write error is reported (it used to be discarded)
        let mut i = 0;
        while i < count && r == OK {
            r = sections.save_center(f, i as usize);
            i += 1;
        }
    }
    seg_d!(save_fields, f, r, p);
    if r == OK {
        r = f.write_ulong((p.mNextExpansionTime as u32).wrapping_sub(game_time));
    }
    seg_e!(save_fields, f, r, p);
    if r == OK {
        let history = p.lists().history.clone();
        r = f.write_ulong(history.len() as u32);
        for (first, second) in history {
            if r == OK {
                r = f.write_ulong(first as u32);
            }
            if r == OK {
                r = f.write_long(second as i32);
            }
        }
    }
    seg_f!(save_fields, f, r, p);
    seg_g!(save_fields, f, r, p);
    seg_h!(save_fields, f, r, p);
    seg_i!(save_fields, f, r, p);
    // port (0.256): the running values, without changing the running game
    if r == OK && has_running_state(major, minor) {
        save_fields!(f, r, p; mPopulationCap, mIsEnableTimeSet, mRegroupPending, mNextPopulationTime, mLastDamagedTime);
    }
    r
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
