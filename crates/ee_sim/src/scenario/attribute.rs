//! Scenario object filters and /#OA text read a unit, its complex owner, the player's
//! upgrade and both class records in one borrow. Bonuses use the upgrade's class,
//! while percentages use the unit's current class.

use crate::scenario::aivar::lrintf;
use crate::scenario::ftol;
use crate::world::{Unit, UnitClass, UnitClassUpgrade};

pub(super) struct UnitParts<'w> {
    pub unit: &'w Unit,
    pub complex: Option<&'w Unit>,
    pub stats: Option<&'w UnitClassUpgrade>,
    pub class: Option<&'w UnitClass>,
    pub stats_class: Option<&'w UnitClass>,
}

fn percent_of(result: i32, capacity: f32) -> i32 {
    ftol(result as f32 * 100.0 / capacity)
}

fn current_percent(result: i32, capacity: f32, whole: i32) -> i32 {
    if capacity > 0.0 {
        if result == 0 {
            return 0;
        }
        if result != whole {
            return percent_of(result, capacity);
        }
    }
    100
}

impl UnitParts<'_> {
    pub(super) fn attribute(&self, attribute: u32, percent: bool) -> i32 {
        let unit = &self.unit.unit;
        let stats = self.stats.map(|s| &s.fields);
        let class = self.class.map(|c| &c.fields);
        let current = |value, capacity: Option<i32>| match capacity {
            Some(cap) if percent => current_percent(value, cap as f32, cap),
            _ => value,
        };
        match attribute {
            0 => current(unit.mHitPoints, stats.map(|s| s.mMaxHitPoints)),
            1..=6 => {
                // Stone, gold, wood, food and iron.
                const RESOURCES: [u32; 5] = [4, 5, 3, 2, 6];
                if attribute >= 2 && unit.mResourceType != RESOURCES[attribute as usize - 2] {
                    return 0;
                }
                current(unit.mResourceAmount, stats.map(|s| s.mCarryAmount))
            }
            13 => {
                let Some(owner) = self.complex else { return stats.map_or(1, |s| lrintf(s.mScale)) };
                let result = ftol(owner.physical_model.scale);
                match stats {
                    Some(s) if percent => current_percent(result, s.mScale, ftol(s.mScale)),
                    _ => result,
                }
            }
            7..=12 | 14..=19 => {
                let Some(owner) = self.complex else { return 0 };
                let c = &owner.complex;
                match attribute {
                    7 => current(ftol(c.mFlightTime as f32 / 1000.0), stats.map(|s| s.mFlightTime)),
                    8 => current(c.mCargo.len() as i32, stats.map(|s| s.mMaxObjectCarry)),
                    9 => current(c.mGarrisonCount, class.map(|k| k.mGarrisonCapacity)),
                    10 => {
                        let result = c.mAmmunition as i32;
                        match class {
                            // Compare signed counts, convert the capacity as unsigned.
                            Some(k) if percent => current_percent(result, k.mAmmunition as u32 as f32, k.mAmmunition),
                            _ => result,
                        }
                    }
                    11 => i32::from(c.mIsAnimationPaused),
                    12 => current(c.mReloadTimer, stats.map(|s| s.mReloadTime)),
                    14 => current(c.mPower, stats.map(|s| s.mPower)),
                    15 => current(c.mRottingAwayTime, class.map(|k| k.mRottingTime)),
                    16 => i32::from(c.mIsBuilt),
                    17..=19 => c.mUnitVariables.get((attribute - 17) as usize).copied().unwrap_or_default(),
                    _ => unreachable!(),
                }
            }
            20..=61 => self.upgrade_value(attribute, percent),
            64..=74 if percent => 100,
            64..=72 => {
                let Some(k) = class else {
                    let scale = self.fallback_scale();
                    return match attribute {
                        67 | 68 => ftol(scale),
                        69..=72 => i32::from(scale.to_bits() != 0),
                        _ => scale.to_bits() as i32,
                    };
                };
                match attribute {
                    64 => k.mTransportCapacity,
                    65 => k.mWeight,
                    66 => k.mTileSize,
                    67 => ftol(k.mCruiseAltitude),
                    68 => ftol(k.mMinRange),
                    69 => i32::from(k.mCanEnterAirTransports),
                    70 => i32::from(k.mCanEnterLandTransports),
                    71 => i32::from(k.mCanEnterSeaTransports),
                    72 => i32::from(k.mCanEnterFortresses),
                    _ => unreachable!(),
                }
            }
            _ => 0,
        }
    }

    // Missing members historically returned the owner's scale, including its raw
    // signed bit pattern when an integer was requested. Missing owners return zero.
    fn fallback_scale(&self) -> f32 {
        self.complex.map_or(0.0, |c| c.physical_model.scale)
    }

    fn upgrade_value(&self, attribute: u32, percent: bool) -> i32 {
        let stats = self.stats.map(|s| &s.fields);
        let base = self.stats_class.map(|c| &c.fields);
        let class = self.class.map(|c| &c.fields);
        let scale = self.fallback_scale();
        let missing = scale.to_bits() as i32;
        let bonus = attribute < 42;
        let over = |result: i32, capacity: f32| {
            if !percent {
                result
            } else if capacity > 0.0 {
                percent_of(result, capacity)
            } else {
                100
            }
        };
        let number = |value: i32, original: i32, capacity: i32| {
            let result = if bonus { value.wrapping_sub(original) } else { value };
            over(result, capacity as f32)
        };
        let float = |value: f32, original: f32, capacity: f32| {
            let result = if bonus { value - original } else { value };
            over(ftol(result), capacity)
        };
        match attribute {
            20..=25 | 42..=47 => {
                let i = (attribute - if bonus { 20 } else { 42 }) as usize;
                float(
                    stats.map_or(scale, |s| s.mArmor[i]),
                    base.map_or(missing, |k| k.mArmor[i]) as f32,
                    class.map_or(missing, |k| k.mArmor[i]) as f32,
                )
            }
            26 | 48 => number(
                stats.map_or(missing, |s| s.mReloadTime),
                base.map_or(missing, |k| k.mReloadTime),
                class.map_or(missing, |k| k.mReloadTime),
            ),
            27 | 49 => float(
                stats.map_or(scale, |s| s.mAttack),
                base.map_or(missing, |k| k.mAttack) as f32,
                class.map_or(missing, |k| k.mAttack) as f32,
            ),
            28 | 50 => number(
                stats.map_or(missing, |s| s.mWorkRate),
                base.map_or(missing, |k| k.mWorkRate),
                class.map_or(missing, |k| k.mWorkRate),
            ),
            29 | 51 => {
                let time = stats.map_or(missing, |s| s.mFlightTime);
                let time = if bonus { time.wrapping_sub(base.map_or(missing, |k| k.mFlightTime)) } else { time };
                over(ftol(time as f32 / 1000.), class.map_or(missing, |k| k.mFlightTime) as f32 / 1000.)
            }
            30 | 52 => float(
                stats.map_or(scale, |s| s.mLeadership),
                base.map_or(missing, |k| k.mLeadership) as f32,
                class.map_or(missing, |k| k.mLeadership) as f32,
            ),
            31 | 53 => {
                let count = stats.map_or(missing, |s| s.mMaxObjectCarry);
                if !bonus && count == 0 {
                    return if percent { 100 } else { class.map_or(missing, |k| k.mGarrisonCapacity) };
                }
                number(count, base.map_or(missing, |k| k.mMaxObjectCarry), class.map_or(missing, |k| k.mMaxObjectCarry))
            }
            32 | 54 => number(
                stats.map_or(missing, |s| s.mRepairRate),
                base.map_or(missing, |k| k.mRepairRate),
                class.map_or(missing, |k| k.mRepairRate),
            ),
            33 | 55 => number(
                stats.map_or(missing, |s| s.mMaxHitPoints),
                base.map_or(missing, |k| k.mHitPoints),
                class.map_or(missing, |k| k.mHitPoints),
            ),
            34 | 56 => number(
                stats.map_or(missing, |s| s.mCarryAmount),
                base.map_or(missing, |k| k.mCarryAmount),
                class.map_or(missing, |k| k.mCarryAmount),
            ),
            35 | 57 => number(
                stats.map_or(missing, |s| s.mHealingPoints),
                base.map_or(missing, |k| k.mHealingPoints),
                class.map_or(missing, |k| k.mHealingPoints),
            ),
            36 | 58 => float(
                stats.map_or(scale, |s| s.mRange),
                base.map_or(scale, |k| k.mRange),
                class.map_or(scale, |k| k.mRange),
            ),
            37 | 59 => float(
                stats.map_or(scale, |s| s.mLineOfSight),
                base.map_or(scale, |k| k.mLineOfSight),
                class.map_or(scale, |k| k.mLineOfSight),
            ),
            38 | 60 => {
                let speed = stats.map_or(scale, |s| s.mMaxVelocity);
                let speed = if bonus { speed - base.map_or(scale, |k| k.mMaxVelocity) } else { speed };
                let result = ftol(speed * 20.);
                let capacity = class.map_or(scale, |k| k.mMaxVelocity);
                if !percent {
                    result
                } else if capacity > 0.0001 {
                    percent_of(result, capacity * 20.)
                } else {
                    100
                }
            }
            39 | 61 => number(
                stats.map_or(missing, |s| s.mPower),
                base.map_or(missing, |k| k.mPower),
                class.map_or(missing, |k| k.mPower),
            ),
            40 => stats.map_or(missing, |s| i32::from(s.mIsInitialized)),
            41 => ftol(stats.map_or(scale, |s| s.mCameraFocus) * 100.),
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Records {
        unit: Unit,
        owner: Unit,
        stats: Box<UnitClassUpgrade>,
        base: Box<UnitClass>,
        class: Box<UnitClass>,
    }

    impl Records {
        fn new() -> Self {
            Self {
                unit: Unit::new(false),
                owner: Unit::new(true),
                stats: UnitClassUpgrade::new(None),
                base: UnitClass::new(),
                class: UnitClass::new(),
            }
        }
        fn parts(&self) -> UnitParts<'_> {
            UnitParts {
                unit: &self.unit,
                complex: Some(&self.owner),
                stats: Some(&self.stats),
                class: Some(&self.class),
                stats_class: Some(&self.base),
            }
        }
    }

    #[test]
    fn hit_points_and_their_percentage() {
        let mut m = Records::new();
        m.unit.unit.mHitPoints = 30;
        m.stats.fields.mMaxHitPoints = 90;
        assert_eq!(m.parts().attribute(0, false), 30);
        assert_eq!(m.parts().attribute(0, true), 33);
        m.unit.unit.mHitPoints = 90;
        assert_eq!(m.parts().attribute(0, true), 100);
        m.unit.unit.mHitPoints = 0;
        assert_eq!(m.parts().attribute(0, true), 0);
        m.stats.fields.mMaxHitPoints = 0;
        assert_eq!(m.parts().attribute(0, true), 100);
    }

    #[test]
    fn resources_by_type() {
        let mut m = Records::new();
        m.unit.unit.mResourceType = 5;
        m.unit.unit.mResourceAmount = 40;
        assert_eq!(m.parts().attribute(1, false), 40);
        assert_eq!(m.parts().attribute(3, false), 40);
        assert_eq!(m.parts().attribute(2, false), 0);
        m.unit.unit.mResourceType = 0xffff_fff0;
        assert_eq!(m.parts().attribute(3, false), 0);
    }

    #[test]
    fn complex_values_need_a_complex_unit() {
        let mut m = Records::new();
        m.owner.complex.mFlightTime = 2500;
        m.owner.complex.mIsBuilt = true;
        m.owner.complex.mIsAnimationPaused = true;
        m.stats.fields.mScale = 2.5;
        let mut p = m.parts();
        assert_eq!(p.attribute(7, false), 2);
        assert_eq!(p.attribute(16, false), 1);
        assert_eq!(p.attribute(11, false), 1);
        p.complex = None;
        assert_eq!(p.attribute(7, false), 0);
        assert_eq!(p.attribute(16, false), 0);
        assert_eq!(p.attribute(13, false), 2);
        p.stats = None;
        assert_eq!(p.attribute(13, false), 1);
    }

    #[test]
    fn armor_bonus_and_total() {
        let mut m = Records::new();
        m.stats.fields.mArmor[1] = 7.9;
        m.base.fields.mArmor[1] = 3;
        m.class.fields.mArmor[1] = 4;
        assert_eq!(m.parts().attribute(21, false), 4);
        assert_eq!(m.parts().attribute(43, false), 7);
        assert_eq!(m.parts().attribute(43, true), 175);
        m.class.fields.mArmor[1] = 0;
        assert_eq!(m.parts().attribute(43, true), 100);
    }

    #[test]
    fn all_upgrade_bonuses_and_totals_read_the_corresponding_base_fields() {
        let mut m = Records::new();
        let s = &mut m.stats.fields;
        let base = &mut m.base.fields;
        s.mArmor = [10., 11., 12., 13., 14., 15.];
        base.mArmor = [1, 2, 3, 4, 5, 6];
        s.mReloadTime = 16;
        base.mReloadTime = 7;
        s.mAttack = 17.75;
        base.mAttack = 8;
        s.mWorkRate = 18;
        base.mWorkRate = 9;
        s.mFlightTime = 19_500;
        base.mFlightTime = 10_500;
        s.mLeadership = 20.5;
        base.mLeadership = 11;
        s.mMaxObjectCarry = 21;
        base.mMaxObjectCarry = 12;
        s.mRepairRate = 22;
        base.mRepairRate = 13;
        s.mMaxHitPoints = 23;
        base.mHitPoints = 14;
        s.mCarryAmount = 24;
        base.mCarryAmount = 15;
        s.mHealingPoints = 25;
        base.mHealingPoints = 16;
        s.mRange = 26.5;
        base.mRange = 17.5;
        s.mLineOfSight = 27.25;
        base.mLineOfSight = 18.25;
        s.mMaxVelocity = 1.4375;
        base.mMaxVelocity = 0.9375;
        s.mPower = 29;
        base.mPower = 20;
        s.mIsInitialized = true;
        s.mCameraFocus = 0.75;
        let p = m.parts();
        for offset in 0..20 {
            let bonus = if offset == 18 { 10 } else { 9 };
            assert_eq!(p.attribute(20 + offset, false), bonus, "bonus {offset}");
            assert_eq!(p.attribute(42 + offset, false), 10 + offset as i32, "total {offset}");
        }
        assert_eq!(p.attribute(40, false), 1);
        assert_eq!(p.attribute(41, false), 75);
    }

    #[test]
    fn velocity_flight_and_carry() {
        let mut m = Records::new();
        m.stats.fields.mMaxVelocity = 1.5;
        m.class.fields.mMaxVelocity = 1.;
        m.stats.fields.mFlightTime = 30000;
        m.class.fields.mFlightTime = 20000;
        m.class.fields.mGarrisonCapacity = 12;
        let p = m.parts();
        assert_eq!(p.attribute(60, false), 30);
        assert_eq!(p.attribute(60, true), 150);
        assert_eq!(p.attribute(51, true), 150);
        assert_eq!(p.attribute(53, false), 12);
        assert_eq!(p.attribute(53, true), 100);
    }

    #[test]
    fn class_values_and_placeholders() {
        let mut m = Records::new();
        m.class.fields.mTileSize = 3;
        m.class.fields.mCanEnterSeaTransports = true;
        m.class.fields.mMinRange = 2.75;
        let p = m.parts();
        assert_eq!(p.attribute(66, false), 3);
        assert_eq!(p.attribute(66, true), 100);
        assert_eq!(p.attribute(71, false), 1);
        assert_eq!(p.attribute(68, false), 2);
        assert_eq!(p.attribute(62, true), 0);
        assert_eq!(p.attribute(73, true), 100);
        assert_eq!(p.attribute(74, false), 0);
        assert_eq!(p.attribute(200, true), 0);
    }

    #[test]
    fn missing_sources_keep_the_scale_fallback_but_variables_default_to_zero() {
        let mut m = Records::new();
        m.owner.physical_model.scale = 2.75;
        m.owner.complex.mUnitVariables = vec![8, -4];
        let mut p = m.parts();
        p.stats = None;
        p.class = None;
        p.stats_class = None;
        assert_eq!(p.attribute(17, false), 8);
        assert_eq!(p.attribute(18, false), -4);
        assert_eq!(p.attribute(19, false), 0);
        assert_eq!(p.attribute(58, false), 2);
        assert_eq!(p.attribute(55, false), 2.75f32.to_bits() as i32);
        assert_eq!(p.attribute(69, false), 1);
        p.complex = None;
        assert_eq!(p.attribute(55, false), 0);
    }

    #[test]
    fn percentages_cut_toward_zero_and_preserve_unsigned_ammunition_capacity() {
        assert_eq!(percent_of(-1, 3.0), -33);
        assert_eq!(percent_of(i32::MAX, 0.5), i32::MIN);
        let mut m = Records::new();
        m.owner.complex.mAmmunition = u32::MAX;
        m.class.fields.mAmmunition = -1;
        assert_eq!(m.parts().attribute(10, false), -1);
        assert_eq!(m.parts().attribute(10, true), 100);
        m.owner.complex.mAmmunition = 1;
        assert_eq!(m.parts().attribute(10, true), 0);
    }
}
