//! The computer player's plain members as a Rust record the C++ class derives from
//! (`class EEComputerPlayer : public EEPlayer, public EeCpFields`, ee/EEComputerPlayer.h): the tuning values
//! `Init` takes from the behaviour table, the timers and the flags, every one `Load` and `Save` read and write. The
//! fields keep their C++ names, types and order (the original's offsets in the comments), so every reader is
//! unchanged. The containers, the managers' pointers and the engines' states stay C++ members.

#![allow(non_snake_case)]

use super::lists::EeCpLists;

/// `EEComputerPlayer`'s plain members, `mLBD4` (+0xbd4) to `mAttackStarted` (+0xf56), in the class's order.
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeCpFields {
    /// (unsigned: Load)
    pub mLBD4: u32,
    /// +0xbd8 0 or 2 (GetResearchFrequencyModifier; CheckBuildingCounts picks +0xe14/+0xe24/+0xe1c by it) (provisional name; unsigned: Load)
    pub mDifficulty: u32,
    pub mFavoriteLandType: u32,
    pub mFavoriteSeaType: u32,
    pub mFavoriteAirType: u32,
    pub mFavoriteSpaceType: u32,
    pub mUnitCostMedium: f32,
    /// +0xbf0 (fld at 0x47346f)
    pub mComputerAggression: f32,
    pub mCarrierChance: f32,
    pub mCarrierPopPercentage: f32,
    pub mAttackFrequencyPerEpoch: f32,
    pub mSpecializedUnitPercentage: f32,
    pub mRPSSelectionNonIslands: f32,
    pub mRPSSelectionIslands: f32,
    pub mSpecializedUnitChance: f32,
    /// +0xc10 (EECPDefenseCommander 0x783e7: the aid chance)
    pub mTownGuardPercentage: f32,
    /// +0xc14 (fld at 0x4734d2)
    pub mCitizenPercentage: f32,
    pub mDMEarlyAttackScale: f32,
    pub mEpochCatchUpEasy: f32,
    pub mEpochCatchUpHard: f32,
    pub mEpochCatchUpDeathmatch: f32,
    /// +0xc28
    pub mGuardContinentPercentage: f32,
    /// +0xc2c
    pub mGuardChokepointAirPercentage: f32,
    /// +0xc30
    pub mGuardChokepointPercentage: f32,
    /// +0xc34
    pub mGuardHighGroundPercentage: f32,
    pub mFC38: f32,
    pub mFC3C: f32,
    pub mFC40: f32,
    pub mFC44: f32,
    pub mFC48: f32,
    pub mFC4C: f32,
    pub mFC50: f32,
    pub mFC54: f32,
    pub mFC58: f32,
    /// +0xc5c
    pub mGuardTownPercentage: f32,
    /// +0xc60
    pub mGuardTownLandPercentage: f32,
    pub mGuardWaterwayPercentage: f32,
    pub mHeroChance: f32,
    pub mHeroPopPercentage: f32,
    /// +0xc70 (EECPDefenseCommander 0x799fa: the defense share)
    pub mDefensiveUnitCap: f32,
    /// (float: Load/Init)
    pub mSiegeWeaponPercentage: f32,
    /// (float: Load/Init)
    pub mMaxAttackResponseRange: f32,
    /// (float: Load/Init)
    pub mMilitaryPopPercentage: f32,
    /// +0xc80 (EECPDefenseCommander 0x785cb: the allies' threat limit)
    pub mAidThreatThreshold: f32,
    /// (float: Load/Init)
    pub mPriestPopPercentage: f32,
    /// (float: Load/Init)
    pub mPriestChance: f32,
    /// (float: Load/Init)
    pub mProphetPopPercentage: f32,
    /// (float: Load/Init)
    pub mProphetChance: f32,
    /// (float: Load/Init)
    pub mEnableInterval: f32,
    /// +0xc98 (EECPIntelligencePlayerFile::Update: the worker-count weight) (provisional name)
    pub mWorkerCountWeight: f32,
    /// +0xc9c (Update: the military-count weight) (provisional name)
    pub mMilitaryCountWeight: f32,
    /// (float: Load/Init)
    pub mNavalUnitWeight: f32,
    /// (float: Load/Init)
    pub mAirUnitWeight: f32,
    /// +0xca8 (float: EECPResourceCenter::FindBuildSite 0x48bee3 flds it)
    pub mTowerSpacing: f32,
    /// (float: Load/Init)
    pub mDMAttackFrequencyModifierEasy: f32,
    /// (float: Load/Init)
    pub mDMAttackFrequencyModifierMedium: f32,
    /// (float: Load/Init)
    pub mDMAttackFrequencyModifierHard: f32,
    /// (float: Load/Init)
    pub mDMInitialAttackModifierEasy: f32,
    /// (float: Load/Init)
    pub mDMInitialAttackModifierMedium: f32,
    /// (float: Load/Init)
    pub mDMInitialAttackModifierHard: f32,
    pub mLCC4: i32,
    pub mLCC8: i32,
    pub mLCCC: i32,
    pub mLCD0: i32,
    pub mLCD4: i32,
    /// +0xcd8 (EECPPlayerInteractionManager's ctor 0x895de copies it)
    pub mSeed: i32,
    pub mShipsToMaintainDMEasy: i32,
    pub mShipsToMaintainDMMedium: i32,
    pub mShipsToMaintainDMHard: i32,
    pub mShipsToMaintainEasy: i32,
    pub mShipsToMaintainMedium: i32,
    pub mShipsToMaintainHard: i32,
    pub mShipMaintenanceTimer: i32,
    /// +0xcf8 (EECPMilitaryAidPackage 0x84e42: the aid delay against a human, by mDifficulty) (provisional name)
    pub mAssistAlliesDelayEasy: i32,
    /// +0xcfc
    pub mAssistAlliesDelayMedium: i32,
    /// +0xd00
    pub mAssistAlliesDelayHard: i32,
    pub mPopulationCap: i32,
    pub mCarrierMaxPerGroup: i32,
    /// +0xd0c (EECPExplorationManager::Update: the wanted explorers of kind 2 when +0xf55)
    pub mNumAirExplorers: i32,
    pub mAttackEnemyChance: i32,
    pub mAttackToClaimResourceChance: i32,
    pub mAttackForRevengeChance: i32,
    pub mAttackGroupSizeMax: i32,
    pub mAttackGroupSizeMin: i32,
    pub mAttackFrequencyModifierEasy: i32,
    pub mAttackFrequencyModifierHard: i32,
    pub mAttackFrequencyCeiling: i32,
    pub mAttackFrequencyFloor: i32,
    pub mAttackFrequencyMax: i32,
    pub mAttackFrequencyMin: i32,
    pub mInitialAttackDelayPerEpoch: i32,
    pub mAttackDelayModifierEasy: i32,
    pub mAttackDelayModifierHard: i32,
    pub mLD48: i32,
    pub mLD4C: i32,
    pub mLD50: i32,
    pub mLD54: i32,
    pub mAttackDelayCeiling: i32,
    pub mAttackDelayFloor: i32,
    /// +0xd60 (EECPDefenseCommander 0x78866: minutes before the citizens' raid)
    pub mInitialAttackDelayMax: i32,
    pub mInitialAttackDelayMin: i32,
    pub mAttackGroupModifierEasy: i32,
    pub mAttackGroupModifierMedium: i32,
    pub mAttackGroupModifierHard: i32,
    /// +0xd74 (EECPDefenseCommander 0x78866: the building count limit)
    pub mBonzaiAttackLevel: i32,
    pub mLD78: i32,
    pub mLD7C: i32,
    pub mUnitCostReductionEasy: i32,
    pub mUnitCostReductionHard: i32,
    pub mDefenseGroupSizeMax: i32,
    pub mDefenseGroupSizeMin: i32,
    pub mEpochFrequencyMax: i32,
    pub mEpochFrequencyMin: i32,
    pub mEpochFrequencyModifierEasy: i32,
    pub mEpochFrequencyModifierHard: i32,
    pub mEpochCatchUpMin: i32,
    pub mEpochCatchUpMax: i32,
    pub mExpansionTimerEasy: i32,
    pub mExpansionTimerMedium: i32,
    pub mExpansionTimerHard: i32,
    pub mHeroMaxPerGroup: i32,
    pub mNumImprovedAttributes: i32,
    pub mNumImprovedUnitTypes: i32,
    pub mReplenishDelayMax: i32,
    pub mReplenishDelayMin: i32,
    pub mNumLandExplorers: i32,
    pub mNumChokePointsToGuard: i32,
    pub mAntiAirMax: i32,
    pub mAirportMax: i32,
    pub mArcheryRangeMax: i32,
    pub mBarracksMax: i32,
    pub mDockMax: i32,
    pub mGranaryMax: i32,
    pub mHospitalMax: i32,
    pub mCyberFactoryMax: i32,
    pub mCyberLabMax: i32,
    pub mNavalYardMax: i32,
    pub mSiegeFactoryMax: i32,
    pub mSpaceDockMax: i32,
    pub mStableMax: i32,
    pub mTankFactoryMax: i32,
    pub mTempleMax: i32,
    pub mTowerMax: i32,
    pub mUniversityMax: i32,
    pub mMinMilitaryBuildingsEasy: i32,
    pub mMinMilitaryBuildingsEasyDM: i32,
    pub mMinMilitaryBuildingsMedium: i32,
    pub mMinMilitaryBuildingsMediumDM: i32,
    pub mMinMilitaryBuildingsHard: i32,
    pub mMinMilitaryBuildingsHardDM: i32,
    pub mPopLimitAdjustmentEasy: i32,
    pub mPopLimitAdjustmentMedium: i32,
    pub mPopLimitAdjustmentHard: i32,
    pub mPriestMaxPerGroup: i32,
    pub mProphetMaxPerGroup: i32,
    /// +0xe40 (EECPResearchManager::SetNextTime 0x8b1fb scales it by GetResearchFrequencyModifier)
    pub mResearchFrequency: i32,
    pub mResearchFrequencyModifierEasy: i32,
    pub mResearchFrequencyModifierHard: i32,
    pub mDropOffDistance: i32,
    pub mExtraResources: i32,
    pub mNumSeaExplorers: i32,
    pub mTownCenterUpgradeTimer: i32,
    pub mMaxEnabledManagers: i32,
    pub mManagerAttackWait: i32,
    pub mManagerEpochAdvanceWait: i32,
    pub mEnableStockProduction: i32,
    pub mEnableStockResource: i32,
    pub mEnableStockCivilization: i32,
    pub mEnableStockExploration: i32,
    pub mEnableStockDefense: i32,
    pub mEnableStockBuild: i32,
    pub mLE80: i32,
    pub mEnableStockResearch: i32,
    pub mEnableStockCombat: i32,
    pub mUnitsPerAntiAirBuilding: i32,
    pub mUnitsPerAirport: i32,
    pub mUnitsPerArcheryRange: i32,
    pub mUnitsPerBarracks: i32,
    pub mUnitsPerDock: i32,
    pub mUnitsPerGranary: i32,
    pub mUnitsPerHospital: i32,
    pub mUnitsPerCyberFactory: i32,
    pub mUnitsPerCyberLab: i32,
    pub mUnitsPerNavalYard: i32,
    pub mUnitsPerSiegeFactory: i32,
    pub mUnitsPerSpaceDock: i32,
    pub mUnitsPerStable: i32,
    pub mUnitsPerTankFactory: i32,
    pub mUnitsPerTemple: i32,
    pub mUnitsPerTower: i32,
    pub mUnitsPerUniversity: i32,
    pub mCapitolUpgradeTimer: i32,
    pub mMaxFlameThrowers: i32,
    /// +0xed8
    pub mTownGuardUpdateEasy: i32,
    /// +0xedc
    pub mTownGuardUpdateMedium: i32,
    /// +0xee0
    pub mTownGuardUpdateHard: i32,
    /// +0xee4
    pub mDMTownGuardUpdateEasy: i32,
    /// +0xee8
    pub mDMTownGuardUpdateMedium: i32,
    /// +0xeec
    pub mDMTownGuardUpdateHard: i32,
    pub mDefensiveUnitUpdateEasy: i32,
    pub mDefensiveUnitUpdateMedium: i32,
    pub mDefensiveUnitUpdateHard: i32,
    pub mDMDefensiveUnitUpdateEasy: i32,
    pub mDMDefensiveUnitUpdateMedium: i32,
    pub mDMDefensiveUnitUpdateHard: i32,
    pub mIslandExpansionTimerEasy: i32,
    pub mIslandExpansionTimerMedium: i32,
    pub mIslandExpansionTimerHard: i32,
    pub mLF14: i32,
    pub mLF18: i32,
    pub mLF1C: i32,
    pub mLF20: i32,
    pub mLF24: i32,
    /// (unsigned: Load)
    pub mNextAttackTime: u32,
    /// (unsigned: Load)
    pub mNextEnableTime: u32,
    pub mLastDamagedTime: i32,
    pub mNextPopulationTime: i32,
    /// (unsigned: Load)
    pub mNextExpansionTime: u32,
    /// (unsigned: Load)
    pub mDMEarlyAttackTime: u32,
    /// (unsigned: Load)
    pub mNextIslandExpansionTime: u32,
    pub mCanAttack: bool,
    /// +0xf45 (set: Update skips the managers)
    pub mIsStarted: bool,
    pub mIsEnableTimeSet: bool,
    pub mCitizenDamaged: bool,
    pub mBuildingDamaged: bool,
    /// +0xf49 (Update is only called while set; provisional name)
    pub mActive: bool,
    pub mUsesFishing: bool,
    pub mIsCheating: bool,
    pub mCanBuild: bool,
    pub mCanExplore: bool,
    pub mBF4E: bool,
    pub mCanGather: bool,
    pub mCanDefend: bool,
    pub mIsCitizenPercentageSet: bool,
    pub mIgnoreOthers: bool,
    pub mReplaceOnLoad: bool,
    pub mRegroupPending: bool,
    pub mAttackStarted: bool,
    /// new (the AI Thread cluster, round 2): the lists (`cp::lists::EeCpLists`: the resource centres, the favourite
    /// types' history, the units to kill, the danger zones), made after `Init`; after the original's members, so the
    /// record's digests (CPEV: up to `mAttackStarted`) and its saved fields are as they were. Pointer-sized, null
    /// when none: the zeroed allocation (`ee_cp_pl_alloc`) is `None`.
    pub mLists: Option<Box<EeCpLists>>,
}

impl EeCpFields {
    /// Loading updates tuning and history in a detached snapshot. The host
    /// restores centres on the live player and keeps their addresses stable.
    pub(super) fn apply_load(&mut self, mut loaded: Self) {
        if let (Some(live), Some(saved)) = (&mut self.mLists, &mut loaded.mLists) {
            live.history = std::mem::take(&mut saved.history);
        }
        loaded.mLists = self.mLists.take();
        *self = loaded;
    }

    /// The lists (made by `Init`: a computer player's record always has them after it).
    pub fn lists(&self) -> &EeCpLists {
        self.mLists.as_deref().expect("ee_sim::cp: the computer player's lists (made by Init)")
    }
    /// The lists, to change.
    pub fn lists_mut(&mut self) -> &mut EeCpLists {
        self.mLists.as_deref_mut().expect("ee_sim::cp: the computer player's lists (made by Init)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cp::lists::new_center;

    #[test]
    fn loading_history_keeps_live_centers_and_callback_changes() {
        let mut live = EeCpFields { mLists: Some(Box::default()), ..Default::default() };
        live.lists_mut().centers.push(new_center());
        let first = live.lists().handle_at(0);
        let mut loaded = live.clone();
        loaded.mDifficulty = 3;
        loaded.lists_mut().history.push((2, 4));
        live.lists_mut().centers.push(new_center());
        let second = live.lists().handle_at(1);
        live.lists_mut().kill.push(45);
        live.apply_load(loaded);
        assert_eq!(live.mDifficulty, 3);
        assert_eq!(live.lists().history, [(2, 4)]);
        assert_eq!(live.lists().kill, [45]);
        assert_eq!(live.lists().handles().collect::<Vec<_>>(), [first, second]);
    }
}
