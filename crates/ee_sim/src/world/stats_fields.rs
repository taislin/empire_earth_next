//! `EEUnitClassUpgrade`'s plain members, a player's upgrade of a unit class (`mStats` of every unit of that class and
//! player), as a Rust record the C++ class derives from (R5b.4, the twenty-eighth round: `class EEUnitClassUpgrade :
//! public EeUnitsUnitClassUpgradeFields`, ee/EEUnit.h). The fields keep their C++ names and types and their order
//! (+0x84 `mAreaEffectScale` .. +0x168 `mIsInitialized` in the original); the two volatile busy flags stay C++
//! members (a Rust field cannot be volatile). `Init` and the readers are ee_sim::units::stats'.

#![allow(non_snake_case)]

use crate::ids::ClassId;
use crate::world::unit_class_fields::{ButtonHandle, GraphicObjectHandle, SoundObjectHandle};

/// `EEUnitClassUpgrade`'s plain members (ee/EEUnit.h), in the class's order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsUnitClassUpgradeFields {
    pub mAreaEffectScale: f32,
    pub mConversionResistance: f32,
    pub mConversionRate: f32,
    pub mCostScale: f32,
    pub mBuildTimeScale: f32,
    pub mScale: f32,
    pub mRange: f32,
    pub mAreaEffect: f32,
    pub mLineOfSight: f32,
    pub mAcceleration: f32,
    pub mMaxVelocity: f32,
    pub mAngularAcceleration: f32,
    pub mMaxAngularVelocity: f32,
    pub mTurretMaxAngularVelocity: f32,
    /// `EEComplexUnit::SetVelocity` keeps `mF21C` at least this (`Init`: the smaller of acceleration and top speed)
    pub mBC: f32,
    /// the projectile's launch speed (`SetRange`)
    pub mLaunchSpeed: f32,
    pub mInverseAcceleration: f32,
    pub mInverseAngularAcceleration: f32,
    pub mInverseMaxAngularVelocity: f32,
    pub mInverseMaxVelocity: f32,
    pub mInverseTurretMaxAngularVelocity: f32,
    pub mAttack: f32,
    pub mLeadership: f32,
    /// per weapon kind
    pub mArmor: [f32; 6],
    pub mCameraFocus: f32,
    pub mAreaEffectTemplates: [i32; 4],
    pub mWonderUnitSet: i32,
    pub mGatherTimes: [i32; 7],
    pub mPowerRegeneration: i32,
    pub mFlightTime: i32,
    pub mWorkRate: i32,
    pub mReloadTime: i32,
    pub mMaxObjectCarry: i32,
    pub mRepairRate: i32,
    pub mMaxHitPoints: i32,
    pub mPower: i32,
    pub mCarryAmount: i32,
    pub mHealingPoints: i32,
    /// the media loads (`EEPlayer::LoadUnitClassMedia`; signed: the `> 0` tests)
    pub mMediaCount: i32,
    pub mButtonLoadCount: i32,
    pub mRegeneration: i32,
    /// the terrains the unit crosses, a bit per terrain type (0x4000: forest)
    pub mTerrainMask: u32,
    pub mCanFireOverWalls: bool,
    pub mBuildsOnElevation: bool,
    pub mConvertsBuildings: bool,
    pub mConvertsPriests: bool,
    pub mIsInitialized: bool,
}

/// `EEUnitClassUpgrade`'s handle and ID members (units round 11; were C++ members of ee/EEUnit.h), its first base
/// before [`EeUnitsUnitClassUpgradeFields`]: the class it upgrades, then the eight media members `Media()` walks as
/// one array from `mButton` (button, model, creation and death sounds, two acknowledge and two selection sounds).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsUnitClassUpgradeLinks {
    /// the constructor's argument (`Init` reads the class)
    pub mUnitClass: Option<ClassId>,
    /// the unit's portrait button
    pub mButton: ButtonHandle,
    /// `EEUnit::GetModel`'s
    pub mModel: GraphicObjectHandle,
    pub mCreationSound: SoundObjectHandle,
    /// `EEUnitClass::UnitDied` plays it where the unit dies
    pub mDeathSound: SoundObjectHandle,
    pub mAcknowledgeSounds: [SoundObjectHandle; 2],
    pub mSelectionSounds: [SoundObjectHandle; 2],
}

#[cfg(test)]
mod links_tests {
    use super::*;

    #[test]
    fn the_eight_media_members_are_one_array() {
        let p = std::mem::size_of::<SoundObjectHandle>();
        assert_eq!(std::mem::offset_of!(EeUnitsUnitClassUpgradeLinks, mSelectionSounds) + 2 * p, 9 * p);
        assert_eq!(std::mem::offset_of!(EeUnitsUnitClassUpgradeLinks, mButton), p);
        assert!(EeUnitsUnitClassUpgradeLinks::default().mModel.is_null());
        assert!(EeUnitsUnitClassUpgradeLinks::default().mUnitClass.is_none());
    }
}
