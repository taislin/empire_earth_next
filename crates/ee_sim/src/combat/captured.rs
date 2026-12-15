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

/// Retain only the stream belonging to the source of a combat formula.
/// The world can be released before rule lookup and reentrant callbacks.
#[derive(Default, Debug)]
pub struct FormulaTrace(Option<std::sync::Arc<capture::Recording>>);

impl FormulaTrace {
    pub(crate) fn for_session(session: &crate::world::game_hooks::SharedWorld) -> Self {
        Self(session.recording.active().then(|| session.recording.clone()))
    }

    pub(super) fn recording(&self) -> Option<std::sync::Arc<capture::Recording>> {
        self.0.clone()
    }

    pub(super) fn record_bytes(&self, tag: u32, input: &[u8], output: &[u8]) {
        if let Some(owner) = &self.0 {
            owner.commit(tag, &payload(input, &[], output));
        }
    }

    pub(super) fn record<I: CaptureBytes, O: CaptureBytes>(&self, name: &[u8; 4], input: &I, output: &O) {
        if let Some(owner) = &self.0 {
            let (i, o) = (bytes_of(input), bytes_of(output));
            owner.commit(u32::from_le_bytes(*name), &payload(&i, &[], &o));
        }
    }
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

    pub(crate) fn commit(self, trace: FormulaTrace) {
        if let Some(owner) = trace.0 {
            let (tag, bytes) = self.encode();
            owner.commit(tag, &bytes);
        }
    }
}

/// `EECombatEffectWeaponPoint`'s end: the weapon point of `input` over `chain` into `out` (three floats), and its
/// CBEW record (the site, the input, the chain, the point).
pub fn effect_weapon_point(
    owner: &capture::Recording,
    site: i32,
    input: &EeCombatWeaponIn,
    chain: &[[f32; 16]],
    out: &mut [f32; 3],
) {
    let n = if input.chain <= 0 { 0 } else { (input.chain as usize).min(chain.len()) };
    let chain_slice = &chain[..n];
    crate::combat::geometry::ee_combat_weapon_point(input, chain_slice, out);
    if !owner.active() {
        return;
    }
    let (i, c, o) = (bytes_of(input), slice_bytes(chain_slice), slice_bytes(out));
    owner.commit(u32::from_le_bytes(*b"CBEW"), &payload(&site.to_le_bytes(), &payload(&i, &c, &[]), &o));
}

impl FormulaTrace {
    /// EEUnitClass::GetElevationFactor, with its CBEL record.
    pub fn elevation(&self, input: &EeCombatElevationIn) -> f32 {
        let output = elevation(input);
        self.record(b"CBEL", input, &output);
        output
    }

    /// EEComplexUnit::ApplyMorale, with its CBMO record.
    pub fn morale(&self, input: &EeCombatMoraleIn) -> i32 {
        let output = morale(input);
        self.record(b"CBMO", input, &output);
        output
    }

    /// EEUnit::TakeHit's hit points, with its CBTH record.
    pub fn hit_points(&self, input: &EeCombatHitPointsIn) -> EeCombatHitPointsOut {
        let output = hit_points(input);
        self.record(b"CBTH", input, &output);
        output
    }

    /// EEUnit::TakeHit's damage effect test, with its CBDE record.
    pub fn damage_effect(&self, input: &EeCombatDamageEffectIn) -> i32 {
        let output = damage_effect(input);
        self.record(b"CBDE", input, &output);
        output
    }

    /// EEUnitClass::Regenerate, with its CBRG record.
    pub fn regenerate(&self, input: &EeCombatRegenerateIn) -> EeCombatRegenerateOut {
        let output = regenerate(input);
        self.record(b"CBRG", input, &output);
        output
    }

    /// EEUnitClass::HealGarrison's timer, with its CBTM record.
    pub fn timer(&self, input: &EeCombatTimerIn) -> EeCombatTimerOut {
        let output = timer(input);
        self.record(b"CBTM", input, &output);
        output
    }

    /// a heal, with its CBHL record.
    pub fn heal(&self, input: &EeCombatHealIn) -> EeCombatHealOut {
        let output = heal(input);
        self.record(b"CBHL", input, &output);
        output
    }

    /// EEGetConversionCost, with its CBCC record.
    pub fn conversion_cost(&self, input: &EeCombatConversionCostIn) -> i32 {
        let output = conversion_cost(input);
        self.record(b"CBCC", input, &output);
        output
    }

    /// UpdateConversion's clock and chance, with its CBCV record.
    pub fn conversion(&self, input: &EeCombatConversionIn) -> EeCombatConversionOut {
        let output = conversion(input);
        self.record(b"CBCV", input, &output);
        output
    }
}

/// Search uses the attacker's class ammunition. Damage already has a
/// weapon-specific choice and can run while player slots are still staged.
fn attack_pair(
    world: &crate::World,
    source: u64,
    target: u64,
    ammo: Option<i32>,
) -> Option<(i32, &crate::world::UnitClass, [u32; 2])> {
    use crate::world::view::UnitView;
    let source = world.units().get_by_handle(source);
    let target = world.units().get_by_handle(target)?;
    let class = world.class(target.unit.mUnitClass?)?;
    let kind =
        ammo.unwrap_or_else(|| source.and_then(|u| world.class(u.unit.mUnitClass?)).map_or(0, |c| c.fields.mAmmoType));
    let owner = |unit: &crate::world::Unit| {
        if ammo.is_some() {
            UnitView::from_world_handle(world, unit.as_handle()).and_then(|u| u.player_in(world)).map_or(0, |p| p.id())
        } else {
            let handle = crate::units::rec::player_handle_in(world, unit.rts.mPlayer);
            world.player_by_handle(handle).map_or(0, |p| p.raw_id())
        }
    };
    Some((kind, class, [source.map_or(0, owner), owner(target)]))
}

/// `EEToHitTable::GetAttackFactor` (0xdbe44). Read the pair, damage row and
/// player kinds and difficulty together, then consult rules and emit CBAF after release.
#[cfg(not(test))]
pub(crate) fn ee_combat_attack_factor_of(source: u64, target: u64, ammo: Option<i32>) -> f32 {
    attack_factor_for(None, source, target, ammo)
}

#[cfg(not(test))]
pub(crate) fn attack_factor_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    source: u64,
    target: u64,
    ammo: Option<i32>,
) -> f32 {
    let Some((mut input, difficulty, trace)) = crate::combat::world_views::inspect_or_global(owner, |w| {
        let (kind, class, players) = attack_pair(w, source, target, ammo)?;
        let mut difficulty = 0;
        let mut input = EeCombatAttackFactorIn { attackable: i32::from(!class.fields.mIsFlare), ..Default::default() };
        if input.attackable != 0 {
            let view = crate::world::WorldView::from_world(w);
            let [p, q] = players.map(|id| view.as_ref().and_then(|v| v.player(id as usize)).map_or(0, |p| p.handle()));
            if p != 0 && q != 0 {
                let human = |handle, id| {
                    id != 0
                        && w.player_by_handle(handle)
                            .is_some_and(|p| p.kind.mKind == crate::units::player_kind::EeUnitsPlayerKindTag::Human)
                };
                difficulty = view.map_or(0, |v| v.game_options().get().mDifficulty as usize);
                input.players_present = 1;
                input.attacker_human = i32::from(human(p, players[0]));
                input.target_human = i32::from(human(q, players[1]));
                input.factor = w.unit_classes().damage_factor(class.fields.mFamily as i32, kind);
            }
        }
        Some((input, difficulty, FormulaTrace::for_session(&w.shared)))
    }) else {
        return 0.0;
    };
    if input.players_present != 0 {
        let rules = ee_data::ffi::game_rules();
        let list = &rules.game_options.difficulties;
        if let Some(rule) = list.get(difficulty) {
            input.has_rule = 1;
            input.scale_human_target = rule.scale_human_target.as_float();
            input.scale_human_attacker = rule.scale_human_attacker.as_float();
        }
    }
    let output = attack_factor(&input);
    trace.record(b"CBAF", &input, &output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_keep_the_source_session_across_a_nested_capture() {
        use crate::app::capture::tests::recorded_as;
        use crate::combat::capture::{records, replay, tag};
        use crate::world::game_hooks::SharedWorld;

        let timer = EeCombatTimerIn { timer: 4, tick_ms: 17, interval: 20 };
        let heal = EeCombatHealIn { hit_points: 3, healing: 2, max_hit_points: 8 };
        let outer = recorded_as("combat-source", |owner| {
            let trace = FormulaTrace::for_session(&SharedWorld { recording: owner.clone(), ..Default::default() });
            let inner = recorded_as("combat-nested", |nested| {
                let other = FormulaTrace::for_session(&SharedWorld { recording: nested.clone(), ..Default::default() });
                assert_eq!(trace.timer(&timer).due, 1);
                assert_eq!(other.heal(&heal).hit_points, 5);
            });
            let records = records(&inner).unwrap();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].tag, tag(b"CBHL"));
            assert_eq!(replay(&records[0]), Some(Ok(true)));
        });
        let records = records(&outer).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].tag, tag(b"CBTM"));
        assert_eq!(replay(&records[0]), Some(Ok(true)));
    }

    #[test]
    fn attack_pair_preserves_ammunition_and_owner_ids() {
        use crate::ids::{ClassId, PlayerId};
        use crate::world::{player::Player, Unit, UnitClass};
        let mut world = crate::World::new();
        let slot = PlayerId::new(2).unwrap();
        let mut p = Box::new(Player::new());
        p.rts.mPlayerID = 5;
        world.set_player(slot, p);
        let id = ClassId::new(6);
        let mut class = UnitClass::new();
        class.fields.mAmmoType = 7;
        class.fields.mFamily = 9;
        world.unit_classes_mut().insert(id, class);
        let mut unit = Box::new(Unit::new(true));
        unit.unit.mUnitClass = Some(id);
        unit.rts.mPlayer = Some(slot);
        let (_, handle) = world.units_mut().insert(unit, true);
        let (kind, class, players) = attack_pair(&world, handle, handle, None).unwrap();
        assert_eq!((kind, class.fields.mFamily, players), (7, 9, [5, 5]));
        let (kind, _, players) = attack_pair(&world, 0, handle, Some(-1)).unwrap();
        assert_eq!((kind, players), (-1, [0, 5]));
        assert_eq!(attack_pair(&world, 0, handle, None).unwrap().0, 0);
        assert!(attack_pair(&world, handle, 0, None).is_none());
    }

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
}
