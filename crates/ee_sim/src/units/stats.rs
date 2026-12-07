//! The units' stats (RUST_PLAN R5b.4): `EEUnitClassUpgrade`'s plain members, a player's upgrade of a unit class
//! (`mStats` of every unit of that class and player), as a Rust record the C++ class derives from (the
//! twenty-eighth round: `class EEUnitClassUpgrade : public EeUnitsUnitClassUpgradeFields`, ee/EEUnit.h), as
//! unit_class_fields.rs did for the class. The fields keep their C++ names and types (`c_long`/`c_ulong` are the
//! C++ `long`/`unsigned long` on every data model) and their order (+0x84 `mAreaEffectScale` .. +0x168
//! `mIsInitialized` in the original); the two volatile busy flags stay C++ members (a Rust field cannot be volatile).
//!
//! The readers (the combat reads through ee_rust's bridge, the update and `ActionChanged` hosts) read the record in
//! place by the stats object's address ([`stats_of`]): the fourteenth round's table of reported copies (its
//! `EEUnitStatsScope` at every writer, its versions, its USCK check) is gone. `Init`'s copies from the class's record
//! ([`init`], [`init_finish`]) and `SetMaxVelocity` ([`set_max_velocity`]) are Rust.

#![allow(non_snake_case)]

use crate::units::unit_class_fields::EeUnitsUnitClassFields;
pub use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;

/// The stats the Rust readers take from a stats object (floats as their bits), read in place ([`stats_of`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitStatsRecord {
    /// `mScale`, `mRange`, `mMaxVelocity`, `mAttack` (float bits)
    pub scale: u32,
    pub range: u32,
    pub max_velocity: u32,
    pub attack: u32,
    /// `mArmor[6]` (float bits)
    pub armor: [u32; 6],
    /// `mGatherTimes[7]`
    pub gather_times: [i64; 7],
    /// `mFlightTime`, `mReloadTime`, `mMaxHitPoints`, `mPower`, `mHealingPoints`, `mRegeneration` (`long`s)
    pub flight_time: i64,
    pub reload_time: i64,
    pub max_hit_points: i64,
    pub power: i64,
    pub healing_points: i64,
    pub regeneration: i64,
    /// `mCanFireOverWalls` (its byte as 0 or 1)
    pub can_fire_over_walls: u8,
}

/// Reads the compact [`EeUnitStatsRecord`] from a live stats record.
pub fn stats_from_fields(f: &EeUnitsUnitClassUpgradeFields) -> EeUnitStatsRecord {
    EeUnitStatsRecord {
        scale: f.mScale.to_bits(),
        range: f.mRange.to_bits(),
        max_velocity: f.mMaxVelocity.to_bits(),
        attack: f.mAttack.to_bits(),
        armor: f.mArmor.map(f32::to_bits),
        gather_times: f.mGatherTimes.map(i64::from),
        flight_time: f.mFlightTime as i64,
        reload_time: f.mReloadTime as i64,
        max_hit_points: f.mMaxHitPoints as i64,
        power: f.mPower as i64,
        healing_points: f.mHealingPoints as i64,
        regeneration: f.mRegeneration as i64,
        can_fire_over_walls: u8::from(f.mCanFireOverWalls),
    }
}

/// The stats of a stats object (a unit record's `stats`), read from its record in place; None for none.
///
/// The object is live while a live unit points to it (its player's upgrades outlive the player's units).
pub fn stats_of(object: u64) -> Option<EeUnitStatsRecord> {
    crate::units::rec::with_stats(object, |s| stats_from_fields(&s.upgrade().fields))
}

/// `EEUnitClassUpgrade::Init`'s copies from the class before `Reapply` (the original's statements in order; the
/// media setters and `SetRange` stay C++, which write none of these): the gather times, the scale, the speeds, the
/// armour, attack and the other numbers, the flags, the conversions and scales, `mBC` and the inverses.
pub fn init(u: &mut EeUnitsUnitClassUpgradeFields, c: &EeUnitsUnitClassFields) {
    u.mGatherTimes = c.mGatherTimes;
    u.mScale = c.mScale;
    u.mAreaEffect = c.mAreaEffect;
    u.mLineOfSight = c.mLineOfSight;
    u.mAcceleration = c.mAcceleration;
    u.mMaxVelocity = c.mMaxVelocity;
    u.mAngularAcceleration = c.mAngularAcceleration;
    u.mMaxAngularVelocity = c.mMaxAngularVelocity;
    u.mTurretMaxAngularVelocity = c.mTurretMaxAngularVelocity;
    for i in 0..6 {
        u.mArmor[i] = c.mArmor[i] as f32;
    }
    u.mReloadTime = c.mReloadTime;
    u.mAttack = c.mAttack as f32;
    u.mWorkRate = c.mWorkRate;
    u.mFlightTime = c.mFlightTime;
    u.mPowerRegeneration = c.mPowerRegeneration;
    u.mLeadership = c.mLeadership as f32;
    u.mMaxObjectCarry = c.mMaxObjectCarry;
    u.mRepairRate = c.mRepairRate;
    u.mMaxHitPoints = c.mHitPoints;
    u.mCarryAmount = c.mCarryAmount;
    u.mHealingPoints = c.mHealingPoints;
    u.mCanFireOverWalls = c.mCanFireOverWalls;
    u.mBuildsOnElevation = c.mBuildsOnElevation;
    u.mConvertsBuildings = c.mConvertsBuildings;
    u.mConvertsPriests = c.mConvertsPriests;
    u.mConversionResistance = c.mConversionResistance;
    u.mConversionRate = c.mConversionRate;
    u.mCostScale = c.mCostScale;
    u.mBuildTimeScale = c.mBuildTimeScale;
    u.mAreaEffectScale = c.mAreaEffectScale;
    u.mPower = c.mPower;
    u.mRegeneration = c.mRegeneration;
    u.mBC = if u.mAcceleration < u.mMaxVelocity { u.mAcceleration } else { u.mMaxVelocity };
    u.mInverseAcceleration = 1.0f32 / u.mAcceleration;
    u.mInverseAngularAcceleration = 1.0f32 / u.mAngularAcceleration;
    u.mInverseMaxAngularVelocity = 1.0f32 / u.mMaxAngularVelocity;
    u.mInverseMaxVelocity = 1.0f32 / u.mMaxVelocity;
    u.mInverseTurretMaxAngularVelocity = 1.0f32 / u.mTurretMaxAngularVelocity;
}

/// `Init` after `Reapply`: the area-effect templates, the wonder unit set, initialised, the camera focus (0.5) and
/// the terrain mask (a bit per terrain the class crosses; 0x4000 added for a forest crosser).
pub fn init_finish(u: &mut EeUnitsUnitClassUpgradeFields, c: &EeUnitsUnitClassFields) {
    u.mAreaEffectTemplates = c.mAreaEffectTemplates;
    u.mWonderUnitSet = c.mWonderUnitSet;
    u.mIsInitialized = true;
    u.mCameraFocus = 0.5f32;
    u.mTerrainMask = 0;
    for j in 0..0x11u32 {
        if !c.mTerrainTypes[j as usize] {
            continue;
        }
        let bit = 1 << j;
        if bit & u.mTerrainMask == 0 {
            u.mTerrainMask |= bit;
        }
    }
    if c.mCanCrossForest && (u.mTerrainMask >> 0xe) & 1 == 0 {
        u.mTerrainMask |= 0x4000;
    }
}

/// `EEUnitClassUpgrade::SetMaxVelocity`: the top speed, the acceleration and turn rates (turret too) scaled by its
/// ratio to the class's, and the inverses.
pub fn set_max_velocity(u: &mut EeUnitsUnitClassUpgradeFields, c: &EeUnitsUnitClassFields, value: f32) {
    let ratio = value / c.mMaxVelocity;
    u.mMaxVelocity = value;
    u.mAcceleration = c.mAcceleration * ratio;
    u.mAngularAcceleration = c.mAngularAcceleration * ratio;
    u.mMaxAngularVelocity = c.mMaxAngularVelocity * ratio;
    u.mTurretMaxAngularVelocity = c.mTurretMaxAngularVelocity * ratio;
    u.mInverseAcceleration = 1.0f32 / u.mAcceleration;
    u.mInverseAngularAcceleration = 1.0f32 / u.mAngularAcceleration;
    u.mInverseMaxAngularVelocity = 1.0f32 / u.mMaxAngularVelocity;
    u.mInverseMaxVelocity = 1.0f32 / value;
    u.mInverseTurretMaxAngularVelocity = 1.0f32 / u.mTurretMaxAngularVelocity;
}

/// `SetMaxVelocity` ([`set_max_velocity`]).
pub fn ee_units_upgrade_set_max_velocity(
    upgrade: &mut EeUnitsUnitClassUpgradeFields,
    class: &EeUnitsUnitClassFields,
    value: f32,
) {
    set_max_velocity(upgrade, class, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class() -> Box<EeUnitsUnitClassFields> {
        let mut c = Box::<EeUnitsUnitClassFields>::default();
        c.mGatherTimes = [1, 2, 3, 4, 5, 6, 7];
        c.mScale = 1.25;
        c.mAreaEffect = 0.5;
        c.mLineOfSight = 9.0;
        c.mAcceleration = 3.0;
        c.mMaxVelocity = 2.0;
        c.mAngularAcceleration = 4.0;
        c.mMaxAngularVelocity = 8.0;
        c.mTurretMaxAngularVelocity = 0.0;
        c.mArmor = [1, -2, 3, 16_777_217, 5, 6];
        c.mReloadTime = 2000;
        c.mAttack = 7;
        c.mLeadership = 3;
        c.mHitPoints = 120;
        c.mHealingPoints = 4;
        c.mPower = 50;
        c.mRegeneration = 2;
        c.mCanFireOverWalls = true;
        c.mConvertsPriests = true;
        c.mAreaEffectTemplates = [9, 8, 7, 6];
        c.mWonderUnitSet = 11;
        c.mTerrainTypes[0] = true;
        c.mTerrainTypes[3] = true;
        c.mTerrainTypes[16] = true;
        c.mCanCrossForest = true;
        c
    }

    #[test]
    fn init_copies_the_class_as_the_original() {
        let c = class();
        let mut u = EeUnitsUnitClassUpgradeFields { mRange: 6.0, mLaunchSpeed: 1.5, ..Default::default() };
        init(&mut u, &c);
        assert_eq!(u.mGatherTimes, [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!((u.mScale, u.mMaxVelocity, u.mAcceleration), (1.25, 2.0, 3.0));
        // (float)long: round to nearest even past 2^24
        assert_eq!(u.mArmor, [1.0, -2.0, 3.0, 16_777_216.0, 5.0, 6.0]);
        assert_eq!((u.mAttack, u.mLeadership, u.mMaxHitPoints, u.mReloadTime), (7.0, 3.0, 120, 2000));
        assert!(u.mCanFireOverWalls && u.mConvertsPriests && !u.mBuildsOnElevation && !u.mConvertsBuildings);
        // the smaller of acceleration and top speed; the inverses, a zero turret rate's infinite
        assert_eq!(u.mBC, 2.0);
        assert_eq!((u.mInverseAcceleration, u.mInverseMaxVelocity), (1.0 / 3.0, 0.5));
        assert_eq!(u.mInverseTurretMaxAngularVelocity, f32::INFINITY);
        // SetRange's two are not Init's copies
        assert_eq!((u.mRange, u.mLaunchSpeed), (6.0, 1.5));
        assert!(!u.mIsInitialized);
        init_finish(&mut u, &c);
        assert_eq!((u.mAreaEffectTemplates, u.mWonderUnitSet), ([9, 8, 7, 6], 11));
        assert!(u.mIsInitialized);
        assert_eq!(u.mCameraFocus, 0.5);
        assert_eq!(u.mTerrainMask, 1 | 8 | 0x1_0000 | 0x4000);
        // a forest terrain already set: no second bit
        let mut c2 = class();
        c2.mTerrainTypes[14] = true;
        init_finish(&mut u, &c2);
        assert_eq!(u.mTerrainMask, 1 | 8 | 0x1_0000 | 0x4000);
        c2.mCanCrossForest = false;
        c2.mTerrainTypes[14] = false;
        init_finish(&mut u, &c2);
        assert_eq!(u.mTerrainMask, 1 | 8 | 0x1_0000);
    }

    #[test]
    fn set_max_velocity_scales_by_the_ratio() {
        let c = class();
        let mut u = EeUnitsUnitClassUpgradeFields::default();
        init(&mut u, &c);
        set_max_velocity(&mut u, &c, 3.0);
        let ratio = 3.0f32 / 2.0;
        assert_eq!(u.mMaxVelocity, 3.0);
        assert_eq!(u.mAcceleration, 3.0 * ratio);
        assert_eq!(u.mMaxAngularVelocity, 8.0 * ratio);
        assert_eq!(u.mInverseMaxVelocity, 1.0 / 3.0);
        assert_eq!(u.mInverseAngularAcceleration, 1.0 / (4.0 * ratio));
        // mBC is Init's only
        assert_eq!(u.mBC, 2.0);
    }

    #[test]
    fn stats_are_read_in_place() {
        let c = class();
        let mut u = crate::world::UnitClassUpgrade::new(None);
        init(&mut u.fields, &c);
        u.fields.mRange = 4.5;
        let object = &*u as *const crate::world::UnitClassUpgrade as u64;
        let s = stats_of(object).unwrap();
        assert_eq!(f32::from_bits(s.range), 4.5);
        assert_eq!(f32::from_bits(s.attack), 7.0);
        assert_eq!(f32::from_bits(s.armor[1]), -2.0);
        assert_eq!((s.reload_time, s.max_hit_points, s.power, s.regeneration), (2000, 120, 50, 2));
        assert_eq!((s.gather_times[6], s.can_fire_over_walls), (7, 1));
        // a write is seen at the next read (no report)
        u.fields.mMaxHitPoints = 150;
        assert_eq!(stats_of(object).unwrap().max_hit_points, 150);
        assert_eq!(stats_of(0), None);
    }
}
