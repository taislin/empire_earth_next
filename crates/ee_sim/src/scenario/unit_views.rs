//! The scenario host's unit reads answered from the world views (calamities and scenario lane, round 4): what
//! `EESMUnitField` (EESMObject.cpp) read of a unit, its complex unit, its upgrade and a class for
//! `EESMObject::GetUnitAttribute` ([`EE_SCENARIO_READ_UNIT_FIELD`]). The field adapter leaves variables
//! and model scale to its host. The native attribute reader borrows both from the same complex unit.
//!
//! The answers are the C++'s `int64_t` conversions: a `long` sign-extended, an `unsigned long` zero-extended, a
//! `(long)` cast of an `unsigned long` sign-extended from 32 bits, a `bool` 0 or 1, a `float` its bits.

// the records keep the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use crate::scenario::attribute::*;

/// The body of [`unit_field_in`] over the records of one source: `$get!(record, member)` reads a member, `$unit` is the
/// unit's record, `$complex`, `$stats` and `$class` (the unit's class, or the upgrade's for a field past
/// `EE_SCENARIO_OF_STATS`) options of theirs, `$cargo` the cargo count.
macro_rules! unit_field_body {
    ($field:expr, $unit:expr, $complex:expr, $stats:expr, $class:expr, $cargo:expr, $get:ident) => {{
        let field: i32 = $field;
        let bits = |v: f32| v.to_bits() as i64;
        let f = if field >= EE_SCENARIO_OF_STATS { field - EE_SCENARIO_OF_STATS } else { field };
        let c = $complex;
        let s = $stats;
        let k = $class;
        if (EE_SCENARIO_UNIT_VARIABLE..EE_SCENARIO_UNIT_VARIABLE + 3).contains(&f) || f == EE_SCENARIO_UNIT_SCALE {
            return None;
        }
        if (EE_SCENARIO_STATS_ARMOR..EE_SCENARIO_STATS_ARMOR + 6).contains(&f) {
            let armor: [f32; 6] = $get!(s?, mArmor);
            return Some(bits(armor[(f - EE_SCENARIO_STATS_ARMOR) as usize]));
        }
        if (EE_SCENARIO_CLASS_ARMOR..EE_SCENARIO_CLASS_ARMOR + 6).contains(&f) {
            let armor: [i32; 6] = $get!(k?, mArmor);
            return Some(armor[(f - EE_SCENARIO_CLASS_ARMOR) as usize] as i64);
        }
        Some(match f {
            EE_SCENARIO_UNIT_HAS_COMPLEX => c.is_some() as i64,
            EE_SCENARIO_UNIT_HAS_STATS => s.is_some() as i64,
            EE_SCENARIO_UNIT_HAS_CLASS => k.is_some() as i64,
            EE_SCENARIO_UNIT_HIT_POINTS => $get!($unit, mHitPoints) as i64,
            EE_SCENARIO_UNIT_RESOURCE_TYPE => $get!($unit, mResourceType) as i64,
            EE_SCENARIO_UNIT_RESOURCE_AMOUNT => $get!($unit, mResourceAmount) as i64,
            EE_SCENARIO_UNIT_FLIGHT_TIME => $get!(c?, mFlightTime) as i64,
            EE_SCENARIO_UNIT_CARGO => $cargo as i32 as i64,
            EE_SCENARIO_UNIT_GARRISON => $get!(c?, mGarrisonCount) as i64,
            EE_SCENARIO_UNIT_AMMUNITION => $get!(c?, mAmmunition) as i32 as i64,
            EE_SCENARIO_UNIT_PAUSED => $get!(c?, mIsAnimationPaused) as i64,
            EE_SCENARIO_UNIT_RELOAD_TIMER => $get!(c?, mReloadTimer) as i64,
            EE_SCENARIO_UNIT_POWER => $get!(c?, mPower) as i64,
            EE_SCENARIO_UNIT_ROTTING => $get!(c?, mRottingAwayTime) as i64,
            EE_SCENARIO_UNIT_BUILT => $get!(c?, mIsBuilt) as i64,
            EE_SCENARIO_STATS_MAX_HIT_POINTS => $get!(s?, mMaxHitPoints) as i64,
            EE_SCENARIO_STATS_CARRY => $get!(s?, mCarryAmount) as i64,
            EE_SCENARIO_STATS_FLIGHT_TIME => $get!(s?, mFlightTime) as i64,
            EE_SCENARIO_STATS_MAX_CARRY => $get!(s?, mMaxObjectCarry) as i64,
            EE_SCENARIO_STATS_RELOAD => $get!(s?, mReloadTime) as i64,
            EE_SCENARIO_STATS_SCALE => bits($get!(s?, mScale)),
            EE_SCENARIO_STATS_POWER => $get!(s?, mPower) as i64,
            EE_SCENARIO_STATS_ATTACK => bits($get!(s?, mAttack)),
            EE_SCENARIO_STATS_WORK_RATE => $get!(s?, mWorkRate) as i64,
            EE_SCENARIO_STATS_LEADERSHIP => bits($get!(s?, mLeadership)),
            EE_SCENARIO_STATS_REPAIR => $get!(s?, mRepairRate) as i64,
            EE_SCENARIO_STATS_HEALING => $get!(s?, mHealingPoints) as i64,
            EE_SCENARIO_STATS_RANGE => bits($get!(s?, mRange)),
            EE_SCENARIO_STATS_LINE_OF_SIGHT => bits($get!(s?, mLineOfSight)),
            EE_SCENARIO_STATS_VELOCITY => bits($get!(s?, mMaxVelocity)),
            EE_SCENARIO_STATS_INITIALIZED => $get!(s?, mIsInitialized) as i64,
            EE_SCENARIO_STATS_CAMERA_FOCUS => bits($get!(s?, mCameraFocus)),
            EE_SCENARIO_CLASS_GARRISON => $get!(k?, mGarrisonCapacity) as i64,
            EE_SCENARIO_CLASS_AMMUNITION => $get!(k?, mAmmunition) as i64,
            EE_SCENARIO_CLASS_ROTTING => $get!(k?, mRottingTime) as i64,
            EE_SCENARIO_CLASS_POWER => $get!(k?, mPower) as i64,
            EE_SCENARIO_CLASS_RELOAD => $get!(k?, mReloadTime) as i64,
            EE_SCENARIO_CLASS_ATTACK => $get!(k?, mAttack) as i64,
            EE_SCENARIO_CLASS_WORK_RATE => $get!(k?, mWorkRate) as i64,
            EE_SCENARIO_CLASS_FLIGHT_TIME => $get!(k?, mFlightTime) as i64,
            EE_SCENARIO_CLASS_LEADERSHIP => $get!(k?, mLeadership) as i64,
            EE_SCENARIO_CLASS_MAX_CARRY => $get!(k?, mMaxObjectCarry) as i64,
            EE_SCENARIO_CLASS_REPAIR => $get!(k?, mRepairRate) as i64,
            EE_SCENARIO_CLASS_HIT_POINTS => $get!(k?, mHitPoints) as i64,
            EE_SCENARIO_CLASS_CARRY => $get!(k?, mCarryAmount) as i64,
            EE_SCENARIO_CLASS_HEALING => $get!(k?, mHealingPoints) as i64,
            EE_SCENARIO_CLASS_RANGE => bits($get!(k?, mRange)),
            EE_SCENARIO_CLASS_LINE_OF_SIGHT => bits($get!(k?, mLineOfSight)),
            EE_SCENARIO_CLASS_VELOCITY => bits($get!(k?, mMaxVelocity)),
            EE_SCENARIO_CLASS_TRANSPORT => $get!(k?, mTransportCapacity) as i64,
            EE_SCENARIO_CLASS_WEIGHT => $get!(k?, mWeight) as i64,
            EE_SCENARIO_CLASS_TILE_SIZE => $get!(k?, mTileSize) as i64,
            EE_SCENARIO_CLASS_CRUISE => bits($get!(k?, mCruiseAltitude)),
            EE_SCENARIO_CLASS_MIN_RANGE => bits($get!(k?, mMinRange)),
            EE_SCENARIO_CLASS_AIR => $get!(k?, mCanEnterAirTransports) as i64,
            EE_SCENARIO_CLASS_LAND => $get!(k?, mCanEnterLandTransports) as i64,
            EE_SCENARIO_CLASS_SEA => $get!(k?, mCanEnterSeaTransports) as i64,
            EE_SCENARIO_CLASS_FORTRESS => $get!(k?, mCanEnterFortresses) as i64,
            _ => 0,
        })
    }};
}

/// All the sources for one attribute, resolved in one World. The stats can still
/// refer to a different class after an upgrade, so keep both class records.
struct UnitParts<'w> {
    unit: &'w crate::world::Unit,
    complex: Option<&'w crate::world::Unit>,
    stats: Option<&'w crate::world::UnitClassUpgrade>,
    class: Option<&'w crate::world::UnitClass>,
    stats_class: Option<&'w crate::world::UnitClass>,
}

impl<'w> UnitParts<'w> {
    fn resolve(world: &'w crate::World, id: crate::ids::UnitId) -> Option<Self> {
        let unit = world.units().get(id)?;
        let complex = unit.unit.mComplexUnit.and_then(|cid| world.units().get(cid));
        let stats = world.upgrade(crate::ids::StatsHandle::opt_raw(unit.unit.mStats) as u64);
        let class = unit.unit.mUnitClass.and_then(|cid| world.class(cid));
        let stats_class = stats.and_then(|s| s.class_id()).and_then(|cid| world.class(cid));
        Some(Self { unit, complex, stats, class, stats_class })
    }

    fn field(&self, field: i32) -> Option<i64> {
        macro_rules! get {
            ($record:expr, $member:ident) => {
                $record.$member
            };
        }
        let class = if field >= EE_SCENARIO_OF_STATS { self.stats_class } else { self.class };
        unit_field_body!(
            field,
            &self.unit.unit,
            self.complex.map(|c| &c.complex),
            self.stats.map(|s| &s.fields),
            class.map(|k| &k.fields),
            self.complex.map_or(0, |c| c.complex.mCargo.len()),
            get
        )
    }

    fn attribute(&self, attribute: u32, percent: bool) -> i32 {
        let mut read = |field| {
            self.field(field).unwrap_or_else(|| {
                // Match the fallback in object_reads::compose, including a short variable vector.
                let Some(c) = self.complex else { return 0 };
                let f = if field >= EE_SCENARIO_OF_STATS { field - EE_SCENARIO_OF_STATS } else { field };
                if (EE_SCENARIO_UNIT_VARIABLE..EE_SCENARIO_UNIT_VARIABLE + 3).contains(&f) {
                    c.complex.mUnitVariables.get((f - EE_SCENARIO_UNIT_VARIABLE) as usize).copied().map_or(0, i64::from)
                } else {
                    i64::from(c.physical_model.scale.to_bits())
                }
            })
        };
        attribute_from(&mut read, attribute, percent)
    }
}

/// `EESMUnitField(unit, field)` from a borrowed world (None for the host's fallback).
pub fn unit_field_id_in(world: &crate::World, id: crate::ids::UnitId, field: i32) -> Option<i64> {
    UnitParts::resolve(world, id)?.field(field)
}

pub fn unit_field_in(world: &crate::World, unit: u64, field: i32) -> Option<i64> {
    let id = crate::scenario::world_views::unit_id_in(world, unit)?;
    unit_field_id_in(world, id, field)
}

/// Evaluate a native attribute without re-entering the host for each member.
#[cfg(not(test))]
pub(super) fn read_attribute(unit: u64, attribute: u32, percent: bool) -> i32 {
    crate::scenario::world_views::read_world(|world| {
        crate::scenario::world_views::unit_id_in(world, unit)
            .and_then(|id| UnitParts::resolve(world, id))
            .map_or(0, |parts| parts.attribute(attribute, percent))
    })
}

/// The read ops the world views answer (the rest are the host's): `cpp(op)` asks the host for the context's unit
/// (`EE_SCENARIO_READ_CONTEXT_UNIT`); None when the host must answer (a member no record holds, an index the arrays
/// do not have).
#[cfg(not(test))]
pub fn read(cpp: &mut dyn FnMut(u32) -> i64, op: u32, a: i32, b: i32) -> Option<i64> {
    use crate::scenario::host::*;
    use crate::world::{ClassView, WorldView};
    let pack = |x: i64, y: i64| (x as u32 as i64) | (((y as u32) as u64) << 32) as i64;
    match op {
        EE_SCENARIO_READ_UNIT_FIELD | EE_SCENARIO_READ_UNIT_TILE | EE_SCENARIO_READ_UNIT_HAS_COMPLEX => {
            let h = cpp(EE_SCENARIO_READ_CONTEXT_UNIT) as u64;
            return crate::scenario::world_views::read_world(|w| {
                let id = crate::scenario::world_views::unit_id_in(w, h)?;
                match op {
                    EE_SCENARIO_READ_UNIT_FIELD => unit_field_id_in(w, id, a),
                    _ => {
                        let u = w.units().get(id)?;
                        Some(if op == EE_SCENARIO_READ_UNIT_TILE {
                            pack(u.rts.mTileX as i64, u.rts.mTileY as i64)
                        } else {
                            u.unit.mComplexUnit.is_some() as i64
                        })
                    }
                }
            });
        }
        _ => {}
    }
    crate::scenario::world_views::with_read(|t| {
        let class = || if a < 0 { None } else { ClassView::by_index(t, a as usize) };
        match op {
            EE_SCENARIO_READ_CLASS_COUNT => return Some(ClassView::count(t) as i64),
            EE_SCENARIO_READ_CLASS_EXISTS => return Some(class().is_some() as i64),
            EE_SCENARIO_READ_CLASS_SELECTABLE => {
                return Some(class().is_some_and(|k| k.unit_class().fields.mIsScenarioSelectable) as i64)
            }
            EE_SCENARIO_READ_CLASS_CATEGORY => return Some(class()?.category() as i64),
            EE_SCENARIO_READ_CLASS_EPOCH => return Some(class()?.unit_class().fields.mEpoch as i64),
            EE_SCENARIO_READ_CLASS_FAMILY => return Some(class()?.family() as i64),
            EE_SCENARIO_READ_CLASS_AI_KIND => return Some(class()?.ai_kind() as i64),
            EE_SCENARIO_READ_CLASS_TYPE => return Some(class()?.unit_type() as i32 as i64),
            _ => {}
        }
        let w = WorldView::global(t)?;
        if op == EE_SCENARIO_READ_NUM_PLAYERS {
            return Some(w.num_players() as i64);
        }
        // the world's player slot a (none outside the array, as no original index reached)
        let player = if a < 0 { None } else { w.player(a as usize) };
        if op == EE_SCENARIO_READ_PLAYER_EXISTS {
            return Some(player.is_some() as i64);
        }
        let p = player?;
        let pl = p.player();
        let at = |len: usize| (b >= 0 && (b as usize) < len).then_some(b as usize);
        Some(match op {
            EE_SCENARIO_READ_ENEMY => p.enemy(at(17)?) as i64,
            EE_SCENARIO_READ_RESOURCE => pl.saved.mResourceCaps[at(7)?] as i64,
            EE_SCENARIO_READ_UNIT_COUNT => pl.rts.mUnitCount as i64,
            EE_SCENARIO_READ_VARIABLE => pl.saved.mScenarioVariables[at(10)?] as i64,
            EE_SCENARIO_READ_TRIBUTE => pl.saved.mTributes[at(10)?] as i64,
            EE_SCENARIO_READ_MINING_LIMIT => pl.fields.mMiningLimit as i64,
            EE_SCENARIO_READ_SHARE_BONUS => pl.fields.mShareBonus as i64,
            EE_SCENARIO_READ_PLAYER_ID => pl.rts.mPlayerID as i64,
            _ => return None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;
    use crate::world::unit_class_fields::EeUnitsUnitClassFields;
    use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsUnitFields};

    macro_rules! get {
        ($record:expr, $member:ident) => {
            $record.$member
        };
    }

    fn field(
        f: i32,
        u: &EeUnitsUnitFields,
        c: Option<&EeUnitsComplexUnitFields>,
        s: Option<&EeUnitsUnitClassUpgradeFields>,
        k: Option<&EeUnitsUnitClassFields>,
    ) -> Option<i64> {
        unit_field_body!(f, u, c, s, k, 3usize, get)
    }

    #[test]
    fn the_fields_convert_as_the_cpp_returned_them() {
        let u = EeUnitsUnitFields { mHitPoints: -5, mResourceType: 0xffff_fff0, ..Default::default() };
        let c = EeUnitsComplexUnitFields { mAmmunition: 0xffff_ffff, mIsBuilt: true, ..Default::default() };
        let mut s = EeUnitsUnitClassUpgradeFields { mRange: 2.5, ..Default::default() };
        s.mArmor[2] = 1.5;
        let mut k = EeUnitsUnitClassFields { mCanEnterFortresses: true, ..Default::default() };
        k.mArmor[5] = -7;
        let all = |f| field(f, &u, Some(&c), Some(&s), Some(&k));
        assert_eq!(all(EE_SCENARIO_UNIT_HIT_POINTS), Some(-5));
        assert_eq!(all(EE_SCENARIO_UNIT_RESOURCE_TYPE), Some(0xffff_fff0));
        assert_eq!(all(EE_SCENARIO_UNIT_AMMUNITION), Some(0xffff_ffffu32 as i32 as i64));
        assert_eq!(all(EE_SCENARIO_UNIT_BUILT), Some(1));
        assert_eq!(all(EE_SCENARIO_UNIT_CARGO), Some(3));
        assert_eq!(all(EE_SCENARIO_STATS_RANGE), Some(2.5f32.to_bits() as i64));
        assert_eq!(all(EE_SCENARIO_STATS_ARMOR + 2), Some(1.5f32.to_bits() as i64));
        assert_eq!(all(EE_SCENARIO_CLASS_ARMOR + 5), Some(-7));
        assert_eq!(all(EE_SCENARIO_CLASS_FORTRESS + EE_SCENARIO_OF_STATS), Some(1));
        assert_eq!(all(EE_SCENARIO_UNIT_HAS_COMPLEX), Some(1));
        assert_eq!(all(99), Some(0));
    }

    #[test]
    fn the_cpp_keeps_the_variables_and_the_scale_and_a_missing_part_has_no_answer() {
        let u = EeUnitsUnitFields::default();
        let c = EeUnitsComplexUnitFields::default();
        assert_eq!(field(EE_SCENARIO_UNIT_VARIABLE + 1, &u, Some(&c), None, None), None);
        assert_eq!(field(EE_SCENARIO_UNIT_SCALE, &u, Some(&c), None, None), None);
        assert_eq!(field(EE_SCENARIO_UNIT_HAS_STATS, &u, None, None, None), Some(0));
        assert_eq!(field(EE_SCENARIO_STATS_POWER, &u, None, None, None), None);
    }

    #[test]
    fn attributes_borrow_the_current_and_upgrade_classes_and_complex_owner() {
        use crate::ids::{ClassId, StatsHandle};
        use crate::world::{Unit, UnitClass, UnitClassUpgrade};
        let mut world = crate::World::new();
        let base = ClassId::new(1);
        let current = ClassId::new(2);
        for (id, hp) in [(base, 90), (current, 60)] {
            let mut class = UnitClass::new();
            class.fields.mHitPoints = hp;
            world.unit_classes_mut().insert(id, class);
        }
        let mut upgrade = UnitClassUpgrade::new(Some(base));
        upgrade.fields.mMaxHitPoints = 120;
        let stats = world.register_upgrade(upgrade);
        let mut owner = Box::new(Unit::new(true));
        owner.complex.mUnitVariables = vec![6, -3];
        owner.physical_model.scale = 2.9;
        let (cid, _) = world.units_mut().insert(owner, false);
        let mut part = Box::new(Unit::new(false));
        part.unit.mComplexUnit = Some(cid);
        part.unit.mUnitClass = Some(current);
        part.unit.mStats = StatsHandle::from_u64(stats);
        part.unit.mHitPoints = 30;
        let (id, h) = world.units_mut().insert(part, false);
        let parts = UnitParts::resolve(&world, id).unwrap();
        assert_eq!(parts.attribute(0, true), 25);
        assert_eq!(parts.attribute(13, false), 2);
        assert_eq!(parts.attribute(18, false), -3);
        assert_eq!(parts.attribute(19, false), 0);
        assert_eq!(parts.attribute(33, false), 30);
        assert_eq!(parts.attribute(33, true), 50);
        assert_eq!(unit_field_in(&world, h, EE_SCENARIO_CLASS_HIT_POINTS), Some(60));
        assert_eq!(unit_field_in(&crate::World::new(), h, EE_SCENARIO_CLASS_HIT_POINTS), None);
        world.remove_upgrade(stats);
        assert_eq!(UnitParts::resolve(&world, id).unwrap().attribute(0, true), 30);
    }
}
