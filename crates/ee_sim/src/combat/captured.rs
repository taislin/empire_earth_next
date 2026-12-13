//! The captured calls of the combat formulas (`include/ee/EECombatFormulas.h`): the formula, then, with
//! `EE_SIM_CAPTURE` set, one record of the tag, the input record's bytes and the output's (every field 4 bytes, no
//! padding). These were the header's inline wrappers; the C++ callers now make one call.

use crate::app::capture;
use crate::combat::geometry::EeCombatWeaponIn;
use crate::combat::*;

/// Safe little-endian byte serialization for capture records (no raw-memory reinterpretation).
pub trait CaptureBytes {
    fn write_capture_bytes(&self, out: &mut Vec<u8>);
}

impl CaptureBytes for f32 {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_bits().to_le_bytes());
    }
}

impl CaptureBytes for i32 {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl CaptureBytes for u32 {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl CaptureBytes for bool {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
}

impl<T: CaptureBytes, const N: usize> CaptureBytes for [T; N] {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        for item in self {
            item.write_capture_bytes(out);
        }
    }
}

impl CaptureBytes for crate::cp::fields::EeCpFields {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        macro_rules! put {
            ($($f:ident),+ $(,)?) => {
                $(self.$f.write_capture_bytes(out);)+
            };
        }
        put!(
            mLBD4,
            mDifficulty,
            mFavoriteLandType,
            mFavoriteSeaType,
            mFavoriteAirType,
            mFavoriteSpaceType,
            mUnitCostMedium,
            mComputerAggression,
            mCarrierChance,
            mCarrierPopPercentage,
            mAttackFrequencyPerEpoch,
            mSpecializedUnitPercentage,
            mRPSSelectionNonIslands,
            mRPSSelectionIslands,
            mSpecializedUnitChance,
            mTownGuardPercentage,
            mCitizenPercentage,
            mDMEarlyAttackScale,
            mEpochCatchUpEasy,
            mEpochCatchUpHard,
            mEpochCatchUpDeathmatch,
            mGuardContinentPercentage,
            mGuardChokepointAirPercentage,
            mGuardChokepointPercentage,
            mGuardHighGroundPercentage,
            mFC38,
            mFC3C,
            mFC40,
            mFC44,
            mFC48,
            mFC4C,
            mFC50,
            mFC54,
            mFC58,
            mGuardTownPercentage,
            mGuardTownLandPercentage,
            mGuardWaterwayPercentage,
            mHeroChance,
            mHeroPopPercentage,
            mDefensiveUnitCap,
            mSiegeWeaponPercentage,
            mMaxAttackResponseRange,
            mMilitaryPopPercentage,
            mAidThreatThreshold,
            mPriestPopPercentage,
            mPriestChance,
            mProphetPopPercentage,
            mProphetChance,
            mEnableInterval,
            mWorkerCountWeight,
            mMilitaryCountWeight,
            mNavalUnitWeight,
            mAirUnitWeight,
            mTowerSpacing,
            mDMAttackFrequencyModifierEasy,
            mDMAttackFrequencyModifierMedium,
            mDMAttackFrequencyModifierHard,
            mDMInitialAttackModifierEasy,
            mDMInitialAttackModifierMedium,
            mDMInitialAttackModifierHard,
            mLCC4,
            mLCC8,
            mLCCC,
            mLCD0,
            mLCD4,
            mSeed,
            mShipsToMaintainDMEasy,
            mShipsToMaintainDMMedium,
            mShipsToMaintainDMHard,
            mShipsToMaintainEasy,
            mShipsToMaintainMedium,
            mShipsToMaintainHard,
            mShipMaintenanceTimer,
            mAssistAlliesDelayEasy,
            mAssistAlliesDelayMedium,
            mAssistAlliesDelayHard,
            mPopulationCap,
            mCarrierMaxPerGroup,
            mNumAirExplorers,
            mAttackEnemyChance,
            mAttackToClaimResourceChance,
            mAttackForRevengeChance,
            mAttackGroupSizeMax,
            mAttackGroupSizeMin,
            mAttackFrequencyModifierEasy,
            mAttackFrequencyModifierHard,
            mAttackFrequencyCeiling,
            mAttackFrequencyFloor,
            mAttackFrequencyMax,
            mAttackFrequencyMin,
            mInitialAttackDelayPerEpoch,
            mAttackDelayModifierEasy,
            mAttackDelayModifierHard,
            mLD48,
            mLD4C,
            mLD50,
            mLD54,
            mAttackDelayCeiling,
            mAttackDelayFloor,
            mInitialAttackDelayMax,
            mInitialAttackDelayMin,
            mAttackGroupModifierEasy,
            mAttackGroupModifierMedium,
            mAttackGroupModifierHard,
            mBonzaiAttackLevel,
            mLD78,
            mLD7C,
            mUnitCostReductionEasy,
            mUnitCostReductionHard,
            mDefenseGroupSizeMax,
            mDefenseGroupSizeMin,
            mEpochFrequencyMax,
            mEpochFrequencyMin,
            mEpochFrequencyModifierEasy,
            mEpochFrequencyModifierHard,
            mEpochCatchUpMin,
            mEpochCatchUpMax,
            mExpansionTimerEasy,
            mExpansionTimerMedium,
            mExpansionTimerHard,
            mHeroMaxPerGroup,
            mNumImprovedAttributes,
            mNumImprovedUnitTypes,
            mReplenishDelayMax,
            mReplenishDelayMin,
            mNumLandExplorers,
            mNumChokePointsToGuard,
            mAntiAirMax,
            mAirportMax,
            mArcheryRangeMax,
            mBarracksMax,
            mDockMax,
            mGranaryMax,
            mHospitalMax,
            mCyberFactoryMax,
            mCyberLabMax,
            mNavalYardMax,
            mSiegeFactoryMax,
            mSpaceDockMax,
            mStableMax,
            mTankFactoryMax,
            mTempleMax,
            mTowerMax,
            mUniversityMax,
            mMinMilitaryBuildingsEasy,
            mMinMilitaryBuildingsEasyDM,
            mMinMilitaryBuildingsMedium,
            mMinMilitaryBuildingsMediumDM,
            mMinMilitaryBuildingsHard,
            mMinMilitaryBuildingsHardDM,
            mPopLimitAdjustmentEasy,
            mPopLimitAdjustmentMedium,
            mPopLimitAdjustmentHard,
            mPriestMaxPerGroup,
            mProphetMaxPerGroup,
            mResearchFrequency,
            mResearchFrequencyModifierEasy,
            mResearchFrequencyModifierHard,
            mDropOffDistance,
            mExtraResources,
            mNumSeaExplorers,
            mTownCenterUpgradeTimer,
            mMaxEnabledManagers,
            mManagerAttackWait,
            mManagerEpochAdvanceWait,
            mEnableStockProduction,
            mEnableStockResource,
            mEnableStockCivilization,
            mEnableStockExploration,
            mEnableStockDefense,
            mEnableStockBuild,
            mLE80,
            mEnableStockResearch,
            mEnableStockCombat,
            mUnitsPerAntiAirBuilding,
            mUnitsPerAirport,
            mUnitsPerArcheryRange,
            mUnitsPerBarracks,
            mUnitsPerDock,
            mUnitsPerGranary,
            mUnitsPerHospital,
            mUnitsPerCyberFactory,
            mUnitsPerCyberLab,
            mUnitsPerNavalYard,
            mUnitsPerSiegeFactory,
            mUnitsPerSpaceDock,
            mUnitsPerStable,
            mUnitsPerTankFactory,
            mUnitsPerTemple,
            mUnitsPerTower,
            mUnitsPerUniversity,
            mCapitolUpgradeTimer,
            mMaxFlameThrowers,
            mTownGuardUpdateEasy,
            mTownGuardUpdateMedium,
            mTownGuardUpdateHard,
            mDMTownGuardUpdateEasy,
            mDMTownGuardUpdateMedium,
            mDMTownGuardUpdateHard,
            mDefensiveUnitUpdateEasy,
            mDefensiveUnitUpdateMedium,
            mDefensiveUnitUpdateHard,
            mDMDefensiveUnitUpdateEasy,
            mDMDefensiveUnitUpdateMedium,
            mDMDefensiveUnitUpdateHard,
            mIslandExpansionTimerEasy,
            mIslandExpansionTimerMedium,
            mIslandExpansionTimerHard,
            mLF14,
            mLF18,
            mLF1C,
            mLF20,
            mLF24,
            mNextAttackTime,
            mNextEnableTime,
            mLastDamagedTime,
            mNextPopulationTime,
            mNextExpansionTime,
            mDMEarlyAttackTime,
            mNextIslandExpansionTime,
            mCanAttack,
            mIsStarted,
            mIsEnableTimeSet,
            mCitizenDamaged,
            mBuildingDamaged,
            mActive,
            mUsesFishing,
            mIsCheating,
            mCanBuild,
            mCanExplore,
            mBF4E,
            mCanGather,
            mCanDefend,
            mIsCitizenPercentageSet,
            mIgnoreOthers,
            mReplaceOnLoad,
            mRegroupPending,
            mAttackStarted,
        );
    }
}

/// The little-endian bytes of a plain-data slice.
fn slice_bytes<T: CaptureBytes>(values: &[T]) -> Vec<u8> {
    let mut out = Vec::with_capacity(std::mem::size_of_val(values));
    for v in values {
        v.write_capture_bytes(&mut out);
    }
    out
}

pub(crate) fn bytes_of<T: CaptureBytes>(value: &T) -> Vec<u8> {
    let mut out = Vec::with_capacity(std::mem::size_of_val(value));
    value.write_capture_bytes(&mut out);
    out
}

/// A record's payload: the input's bytes, the chain's (may be empty), the output's.
pub fn payload(input: &[u8], chain: &[u8], output: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(input.len() + chain.len() + output.len());
    p.extend_from_slice(input);
    p.extend_from_slice(chain);
    p.extend_from_slice(output);
    p
}

fn record<I: CaptureBytes, O: CaptureBytes>(name: &[u8; 4], input: &I, output: &O) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let (i, o) = (bytes_of(input), bytes_of(output));
    capture::commit(u32::from_le_bytes(*name), &payload(&i, &[], &o));
}

/// The unit formulas keep their native inputs alive until capture completes.
/// Recording is optional, so no byte buffers are built in normal gameplay.
pub enum UnitCapture<'a> {
    Launch {
        tag: u32,
        input: &'a launch::EeCombatLaunchIn,
        chain: &'a [[f32; 16]],
        output: &'a launch::EeCombatLaunchOut,
    },
    Impact {
        water: bool,
        input: &'a impact::EeCombatImpactIn,
        output: &'a impact::EeCombatImpactOut,
    },
    CanConvert {
        input: &'a decide::EeCombatCanConvertIn,
        output: &'a decide::EeCombatCanConvertOut,
    },
}

impl UnitCapture<'_> {
    fn encode(self) -> (u32, Vec<u8>) {
        match self {
            Self::Launch { tag, input, chain, output } => {
                (tag, payload(&bytes_of(input), &slice_bytes(chain), &bytes_of(output)))
            }
            Self::Impact { water, input, output } => {
                let tag = if water { *b"CBWI" } else { *b"CBGI" };
                (u32::from_le_bytes(tag), payload(&bytes_of(input), &[], &bytes_of(output)))
            }
            Self::CanConvert { input, output } => {
                (u32::from_le_bytes(*b"CBCN"), payload(&bytes_of(input), &[], &bytes_of(output)))
            }
        }
    }

    pub(crate) fn commit(self) {
        if capture::ee_app_capture_active() {
            let (tag, bytes) = self.encode();
            capture::commit(tag, &bytes);
        }
    }
}

/// `EECombatCapture(tag, input, output)`: one record of two plain values, when the capture is on.
pub fn ee_combat_capture(tag: u32, input: &[u8], output: &[u8]) {
    if !capture::ee_app_capture_active() {
        return;
    }
    capture::commit(tag, &payload(input, &[], output));
}

/// `EECombatChainCapture(tag, input, chain, output)`: the same with `chain` floats between the two.
pub fn chain_capture(tag: u32, input: &[u8], chain: &[f32], output: &[u8]) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let mut c = Vec::with_capacity(chain.len() * 4);
    for &f in chain {
        c.extend_from_slice(&f.to_le_bytes());
    }
    capture::commit(tag, &payload(input, &c, output));
}

/// `EECombatEffectWeaponPoint`'s end: the weapon point of `input` over `chain` into `out` (three floats), and its
/// CBEW record (the site, the input, the chain, the point).
pub fn effect_weapon_point(site: i32, input: &EeCombatWeaponIn, chain: &[[f32; 16]], out: &mut [f32; 3]) {
    let n = if input.chain <= 0 { 0 } else { (input.chain as usize).min(chain.len()) };
    let chain_slice = &chain[..n];
    crate::combat::geometry::ee_combat_weapon_point(input, chain_slice, out);
    if !capture::ee_app_capture_active() {
        return;
    }
    let (i, c, o) = (bytes_of(input), slice_bytes(chain_slice), slice_bytes(out));
    capture::commit(u32::from_le_bytes(*b"CBEW"), &payload(&site.to_le_bytes(), &payload(&i, &c, &[]), &o));
}

/// EEToHitTable::GetAttackFactor, with its CBAF record.
/// EEUnitClass::GetElevationFactor, with its CBEL record.
pub fn ee_combat_elevation_captured(input: &EeCombatElevationIn) -> f32 {
    let output = elevation(input);
    record(b"CBEL", input, &output);
    output
}

/// EEComplexUnit::ApplyMorale, with its CBMO record.
pub fn ee_combat_morale_captured(input: &EeCombatMoraleIn) -> i32 {
    let output = morale(input);
    record(b"CBMO", input, &output);
    output
}

/// EEUnit::TakeHit's hit points, with its CBTH record.
pub fn ee_combat_hit_points_captured(input: &EeCombatHitPointsIn) -> EeCombatHitPointsOut {
    let output = hit_points(input);
    record(b"CBTH", input, &output);
    output
}

/// EEUnit::TakeHit's damage effect test, with its CBDE record.
pub fn ee_combat_damage_effect_captured(input: &EeCombatDamageEffectIn) -> i32 {
    let output = damage_effect(input);
    record(b"CBDE", input, &output);
    output
}

/// EEUnitClass::Regenerate, with its CBRG record (no C++ caller: uc_scratch_view's).
pub fn ee_combat_regenerate_captured(input: &EeCombatRegenerateIn) -> EeCombatRegenerateOut {
    let output = regenerate(input);
    record(b"CBRG", input, &output);
    output
}

/// EEUnitClass::HealGarrison's timer, with its CBTM record (no C++ caller: uc_scratch_view's).
pub fn ee_combat_timer_captured(input: &EeCombatTimerIn) -> EeCombatTimerOut {
    let output = timer(input);
    record(b"CBTM", input, &output);
    output
}

/// a heal, with its CBHL record (no C++ caller: uc_scratch_view's).
pub fn ee_combat_heal_captured(input: &EeCombatHealIn) -> EeCombatHealOut {
    let output = heal(input);
    record(b"CBHL", input, &output);
    output
}

/// EEGetConversionCost, with its CBCC record.
pub fn ee_combat_conversion_cost_captured(input: &EeCombatConversionCostIn) -> i32 {
    let output = conversion_cost(input);
    record(b"CBCC", input, &output);
    output
}

/// UpdateConversion's clock and chance, with its CBCV record.
pub fn ee_combat_conversion_captured(input: &EeCombatConversionIn) -> EeCombatConversionOut {
    let output = conversion(input);
    record(b"CBCV", input, &output);
    output
}

/// `EEToHitTable::GetAttackFactor` (0xdbe44; was EETerrainTable.cpp's): the factor of an attack kind against a unit
/// class (its family row of the damage table), 0 when the class cannot be attacked or a player is missing; scaled by
/// the game's difficulty rule (gameoptions.yaml) when exactly one side is human (player 0 aside). With its CBAF record.
#[allow(clippy::unnecessary_cast)] // (c_long: 32 bits on Windows, 64 on LP64)
pub fn ee_combat_attack_factor_of(kind: i32, class: u64, player: u32, target: u32) -> f32 {
    let mut input = EeCombatAttackFactorIn::default();
    let Some((is_flare, factor)) = crate::combat::world_views::read_world(|w| {
        let c = w.unit_classes().by_handle(class)?;
        let factor = crate::combat::damage_table::damage_factor_in(w, c.fields.mFamily as i32, kind);
        Some((c.fields.mIsFlare, factor))
    }) else {
        return 0.0;
    };
    input.attackable = i32::from(!is_flare);
    if input.attackable != 0 {
        let p = crate::tech::tree_objects::world_player(player as i64) as u64;
        let q = crate::tech::tree_objects::world_player(target as i64) as u64;
        input.players_present = i32::from(p != 0 && q != 0);
        if input.players_present != 0 {
            use crate::units::player_kind::{kind_of, EeUnitsPlayerKindTag};
            input.attacker_human = i32::from(kind_of(p) == EeUnitsPlayerKindTag::Human && player != 0);
            input.target_human = i32::from(kind_of(q) == EeUnitsPlayerKindTag::Human && target != 0);
            input.factor = factor;
            let rules = ee_data::ffi::game_rules();
            let list = &rules.game_options.difficulties;
            let difficulty = crate::world::view::world_options(false).mDifficulty as usize;
            if let Some(rule) = list.get(difficulty) {
                input.has_rule = 1;
                input.scale_human_target = rule.scale_human_target.as_float();
                input.scale_human_attacker = rule.scale_human_attacker.as_float();
            }
        }
    }
    let output = attack_factor(&input);
    record(b"CBAF", &input, &output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_records_preserve_tag_and_inline_chain_position() {
        let input = launch::EeCombatLaunchIn { chain: 1, ..Default::default() };
        let output = launch::EeCombatLaunchOut { index: -1, ..Default::default() };
        let chain = [[-1.25; 16]];
        let (tag, bytes) =
            UnitCapture::Launch { tag: u32::from_le_bytes(*b"CBLS"), input: &input, chain: &chain, output: &output }
                .encode();
        assert_eq!(tag.to_le_bytes(), *b"CBLS");
        let offset = std::mem::size_of_val(&input);
        assert_eq!(&bytes[offset - 4..offset], &1_i32.to_le_bytes());
        assert_eq!(&bytes[offset..offset + 64], (-1.25_f32).to_le_bytes().repeat(16));
        assert_eq!(&bytes[offset + 64..offset + 68], &(-1_i32).to_le_bytes());
        for (water, name) in [(true, b"CBWI"), (false, b"CBGI")] {
            let i = impact::EeCombatImpactIn::default();
            let o = impact::EeCombatImpactOut::default();
            let (tag, bytes) = UnitCapture::Impact { water, input: &i, output: &o }.encode();
            assert_eq!(tag.to_le_bytes(), *name);
            assert_eq!(bytes, crate::combat::capture::encode(name, &i, &o)[8..]);
        }
        let i = decide::EeCombatCanConvertIn::default();
        let o = decide::EeCombatCanConvertOut::default();
        let (tag, bytes) = UnitCapture::CanConvert { input: &i, output: &o }.encode();
        assert_eq!(tag.to_le_bytes(), *b"CBCN");
        assert_eq!(bytes, crate::combat::capture::encode(b"CBCN", &i, &o)[8..]);
    }

    #[test]
    fn the_payload_is_input_chain_output() {
        assert_eq!(payload(&[1, 2], &[], &[3]), vec![1, 2, 3]);
        assert_eq!(payload(&[1], &[7, 8], &[3, 4]), vec![1, 7, 8, 3, 4]);
        assert!(payload(&[], &[], &[]).is_empty());
    }

    #[test]
    fn bytes_of_nothing_are_empty() {
        assert!(slice_bytes::<u32>(&[]).is_empty());
        let v = 0x0403_0201u32;
        assert_eq!(bytes_of(&v), &[1, 2, 3, 4]);
        let cp = crate::cp::fields::EeCpFields::default();
        let expected = std::mem::offset_of!(crate::cp::fields::EeCpFields, mAttackStarted) + 1;
        assert_eq!(bytes_of(&cp).len(), expected);
    }

    #[test]
    fn without_a_capture_file_nothing_is_written() {
        // no EE_SIM_CAPTURE in the tests: the calls return before reading anything
        let v = [1.0f32, 2.0];
        ee_combat_capture(1, &[0u8; 8], &[0u8; 4]);
        chain_capture(1, &[0u8; 8], &v, &[0u8; 4]);
        assert!(!capture::ee_app_capture_active());
    }
}
