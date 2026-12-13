//! `EECivilizationManager.cpp`'s C++ logic in Rust over one-statement shims (UI lane round 11): the simulation's
//! host whole (the old `EECivHostCall`: the unit sets, the player's class upgrades read and written, the units'
//! sight, the player's fields, the powers' research, media, sight pulse, camouflage and tech nodes, for
//! `ee_sim::tech::civ_apply`), and `FillCivilizationList` (the premade civilizations' list, one header per era).

use ee_sim::tech::civ_apply::*;
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved};
use ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;

use crate::screens::civ_whole::CbHost;
use crate::screens::game_cpp::Cpp;

/// The records are borrowed only for arithmetic and field copies. Host calls
/// must happen before or after the operation, never under a world borrow.
trait Records {
    fn class(&mut self, handle: usize, read: impl FnOnce(&EeUnitsUnitClassUpgradeFields, &EeUnitsUnitClassFields));
    fn upgrade(&mut self, handle: usize, write: impl FnOnce(&mut EeUnitsUnitClassUpgradeFields));
    fn player(&mut self, handle: usize, visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields));
}

struct WorldRecords;

impl Records for WorldRecords {
    fn class(&mut self, handle: usize, read: impl FnOnce(&EeUnitsUnitClassUpgradeFields, &EeUnitsUnitClassFields)) {
        ee_sim::world::unit_class_upgrade::with_upgrade_class(handle as u64, |upgrade, class| {
            if let Some(class) = class {
                read(&upgrade.fields, &class.fields);
            }
        });
    }

    fn upgrade(&mut self, handle: usize, write: impl FnOnce(&mut EeUnitsUnitClassUpgradeFields)) {
        ee_sim::world::unit_class_upgrade::with_upgrade_mut(handle as u64, |u| write(&mut u.fields));
    }

    fn player(&mut self, handle: usize, visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields)) {
        ee_sim::world::player_fields::with_player_fields_mut(handle as u64, visit);
    }
}

/// One call of the civilization simulation's host (`EeTechCivHost`'s): its reply in `r`.
pub(crate) fn host<C: Cpp + ?Sized>(c: &mut C, call: &EeTechCivCall, r: &mut EeTechCivReply) {
    host_with_records(c, &mut WorldRecords, call, r);
}

fn host_with_records<C: Cpp + ?Sized>(
    c: &mut C,
    records: &mut impl Records,
    call: &EeTechCivCall,
    r: &mut EeTechCivReply,
) {
    let player = call.player;
    let kind = call.a;
    match call.op {
        EE_TECH_CIV_OP_SET_EXISTS => r.value = c.civh_set_exists(call.a) as i64,
        EE_TECH_CIV_OP_CLASS_COUNT => r.value = c.civh_class_count(),
        EE_TECH_CIV_OP_SET_CONTAINS => r.value = c.civh_set_contains(call.a, call.b) as i64,
        EE_TECH_CIV_OP_CLASS => {
            if !c.civh_class_listed(kind) {
                return;
            }
            let u = c.civh_upgrade(player, kind);
            if u == 0 {
                return;
            }
            records.class(u, |up, cl| {
                let s = &mut r.stats;
                s.up_attack = up.mAttack;
                s.up_reload_time = up.mReloadTime as i64;
                s.up_range = up.mRange;
                s.up_line_of_sight = up.mLineOfSight;
                s.up_max_velocity = up.mMaxVelocity;
                s.up_flight_time = up.mFlightTime as i64;
                s.up_area_effect = up.mAreaEffect;
                s.up_build_time_scale = up.mBuildTimeScale;
                s.up_repair_rate = up.mRepairRate as i64;
                s.up_area_effect_scale = up.mAreaEffectScale;
                s.up_cost_scale = up.mCostScale;
                s.class_attack = cl.mAttack as i64;
                s.class_reload_time = cl.mReloadTime as i64;
                s.class_range = cl.mRange;
                s.class_line_of_sight = cl.mLineOfSight;
                s.class_max_velocity = cl.mMaxVelocity;
                s.class_flight_time = cl.mFlightTime as i64;
                s.class_area_effect = cl.mAreaEffect;
                s.class_repair_rate = cl.mRepairRate as i64;
                s.class_area_effect_scale = cl.mAreaEffectScale;
                s.class_category = cl.mCategory as i32 as i64;
                for i in 0..6 {
                    s.up_armor[i] = up.mArmor[i];
                    s.class_armor[i] = cl.mArmor[i] as i64;
                }
                for i in 0..7 {
                    s.up_gather_times[i] = up.mGatherTimes[i] as i64;
                    s.class_gather_times[i] = cl.mGatherTimes[i] as i64;
                }
                r.value = 1;
            });
        }
        EE_TECH_CIV_OP_PUT => {
            let u = c.civh_upgrade(player, kind);
            let s = &call.stats;
            // the range and the speed through their setters; the rest written in place
            match call.b {
                EE_TECH_CIV_STAT_RANGE => return c.civh_put_range(u, s.up_range),
                EE_TECH_CIV_STAT_SPEED => return c.civh_put_max_velocity(u, s.up_max_velocity),
                _ => {}
            }
            records.upgrade(u, |up| match call.b {
                EE_TECH_CIV_STAT_ATTACK => up.mAttack = s.up_attack,
                EE_TECH_CIV_STAT_RELOAD_TIME => up.mReloadTime = s.up_reload_time as i32,
                EE_TECH_CIV_STAT_ARMOR => up.mArmor = s.up_armor,
                EE_TECH_CIV_STAT_LINE_OF_SIGHT => up.mLineOfSight = s.up_line_of_sight,
                EE_TECH_CIV_STAT_FLIGHT_TIME => up.mFlightTime = s.up_flight_time as i32,
                EE_TECH_CIV_STAT_AREA_EFFECT => up.mAreaEffect = s.up_area_effect,
                EE_TECH_CIV_STAT_GATHER_TIMES => {
                    for (i, &v) in s.up_gather_times.iter().enumerate() {
                        up.mGatherTimes[i] = v as i32;
                    }
                }
                EE_TECH_CIV_STAT_BUILD_TIME => up.mBuildTimeScale = s.up_build_time_scale,
                EE_TECH_CIV_STAT_REPAIR_RATE => up.mRepairRate = s.up_repair_rate as i32,
                EE_TECH_CIV_STAT_AREA_EFFECT_SCALE => up.mAreaEffectScale = s.up_area_effect_scale,
                EE_TECH_CIV_STAT_COST => up.mCostScale = s.up_cost_scale,
                _ => {}
            });
        }
        EE_TECH_CIV_OP_VARIANT_FACTOR => r.real = c.civh_variant_factor(kind),
        EE_TECH_CIV_OP_HIT_POINTS => c.civh_hit_points(player, kind, call.real),
        EE_TECH_CIV_OP_SIGHT => {
            // the units of the class type (`(unsigned long)(long)a`)
            let ty = kind as i32 as u32 as u64;
            let mut unit = c.civh_first_unit(player);
            while unit != 0 {
                if c.civh_unit_type(unit) == ty {
                    if call.b != 0 {
                        c.civh_sight_on(unit);
                    } else {
                        c.civh_sight_off(unit);
                    }
                }
                unit = c.civh_next_unit(unit);
            }
        }
        EE_TECH_CIV_OP_GET_FIELD => records.player(c.civc_player(player as i64), |saved, fields| {
            if call.a == EE_TECH_CIV_FIELD_CONVERSION as i64 {
                r.real = fields.mConversionFactor;
            } else if call.a == EE_TECH_CIV_FIELD_HIGH_GROUND as i64 {
                r.real = saved.mHighGroundBonus;
            } else {
                r.value = fields.mShareBonus as i64;
            }
        }),
        EE_TECH_CIV_OP_SET_FIELD => records.player(c.civc_player(player as i64), |saved, fields| {
            if call.a == EE_TECH_CIV_FIELD_CONVERSION as i64 {
                fields.mConversionFactor = call.real;
            } else if call.a == EE_TECH_CIV_FIELD_HIGH_GROUND as i64 {
                saved.mHighGroundBonus = call.real;
            } else {
                fields.mShareBonus = call.b as i32;
            }
        }),
        EE_TECH_CIV_OP_POPULATION_LIMIT => r.value = c.civh_population_limit(player),
        EE_TECH_CIV_OP_AREA_EFFECTS => {
            c.civh_recompute_area_effects(player);
            c.civh_show_selection_areas(player);
        }
        EE_TECH_CIV_OP_RESEARCH => c.civh_research(player, kind),
        EE_TECH_CIV_OP_NODE_RESEARCHED => {
            let node = c.civh_node(player, kind);
            r.value = if node == 0 {
                -1
            } else if c.civh_node_researched(node) {
                1
            } else {
                0
            };
        }
        EE_TECH_CIV_OP_RESEARCH_NODE => {
            let node = c.civh_node(player, kind);
            if node != 0 {
                c.civh_node_research(node);
            }
        }
        EE_TECH_CIV_OP_LOAD_SOUND => {
            let sound = c.civh_sound(kind);
            if sound != 0 {
                c.civh_sound_load(sound);
                c.civh_add_sound(player, sound);
            }
        }
        EE_TECH_CIV_OP_LOAD_EFFECT => {
            let effect = c.civh_effect(kind);
            if effect != 0 {
                c.civh_effect_load(effect);
                c.civh_add_effect(player, effect);
            }
        }
        EE_TECH_CIV_OP_PULSE_SIGHT => c.civh_pulse_sight(player, call.real, kind),
        EE_TECH_CIV_OP_MINING_LIMIT => {
            records.player(c.civc_player(player as i64), |_, fields| fields.mMiningLimit = kind as i32)
        }
        EE_TECH_CIV_OP_CAMOUFLAGE => c.civh_camouflage(player),
        EE_TECH_CIV_OP_ALLOW_TECH => {
            let node = c.civh_node(player, kind);
            if node == 0 {
                return;
            }
            c.civh_node_set_allowed(node, call.b != 0);
            if call.b == 0 {
                c.civh_node_set_obsolete(node);
            }
        }
        _ => {}
    }
}

/// `FillCivilizationList` of the eras' name ids and the premade civilizations' era and name ids: the list `list`
/// emptied, then per era with a name its header line (`<era>/0/Category`) and a line per civilization of that era
/// with a name (`<era>/<name>/ / / / / `) (the list's ops through `h`: a model-backed screen's list,
/// `civ_list_state::OwnList`; its line 0 selected by the caller when it takes tabs).
pub(crate) fn fill_civilization_list_of<H: CbHost>(h: &mut H, list: usize, eras: &[i32], civilizations: &[(i32, i32)]) {
    use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_L_DELETE_ALL};
    h.v(EE_SCREENS_CBW_L_DELETE_ALL, list, 0, 0, 0);
    for &era in eras {
        let (error, category) = h.string(era as i64);
        if error != 0 {
            continue;
        }
        let mut header = category.clone();
        header.extend_from_slice(b"/0/Category");
        crate::screens::civ_list::add_line(h, list, &header);
        for &(_, name_id) in civilizations.iter().filter(|&&(e, _)| e == era) {
            let (error, name) = h.string(name_id as i64);
            if error != 0 {
                continue;
            }
            let mut line = category.clone();
            line.push(b'/');
            line.extend_from_slice(&name);
            line.extend_from_slice(b"/ / / / / ");
            crate::screens::civ_list::add_line(h, list, &line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[derive(Default)]
    struct TestRecords {
        up: EeUnitsUnitClassUpgradeFields,
        class: EeUnitsUnitClassFields,
        saved: EeUnitsPlayerSaved,
        fields: EeUnitsPlayerFields,
    }

    impl Records for TestRecords {
        fn class(&mut self, handle: usize, read: impl FnOnce(&EeUnitsUnitClassUpgradeFields, &EeUnitsUnitClassFields)) {
            assert_eq!(handle, 100);
            read(&self.up, &self.class);
        }
        fn upgrade(&mut self, handle: usize, write: impl FnOnce(&mut EeUnitsUnitClassUpgradeFields)) {
            assert_eq!(handle, 100);
            write(&mut self.up);
        }
        fn player(&mut self, handle: usize, visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields)) {
            assert_eq!(handle, 9);
            visit(&mut self.saved, &mut self.fields);
        }
    }

    fn call(op: u32, a: i64, b: i64) -> EeTechCivCall {
        EeTechCivCall { op, player: 2, a, b, real: 1.5, stats: EeTechCivStats::default() }
    }

    #[test]
    fn a_class_without_an_upgrade_answers_nothing() {
        let mut fake = Fake::default();
        fake.answer("civh_class_listed", &[1]);
        let mut r = EeTechCivReply::default();
        host(&mut fake, &call(EE_TECH_CIV_OP_CLASS, 7, 0), &mut r);
        assert_eq!(r, EeTechCivReply::default());
        assert_eq!(fake.calls(), "civh_class_listed(7)\ncivh_upgrade(2, 7)");
    }

    #[test]
    fn a_class_reads_the_upgrade_and_its_class() {
        let mut up = EeUnitsUnitClassUpgradeFields::default();
        let mut cl = EeUnitsUnitClassFields::default();
        (up.mAttack, up.mArmor[2], cl.mCategory, cl.mGatherTimes[1]) = (3.0, 4.0, 5, 9);
        let mut fake = Fake::default();
        fake.answer("civh_class_listed", &[1]).answer("civh_upgrade", &[100]);
        let mut records = TestRecords { up, class: cl, ..Default::default() };
        let mut r = EeTechCivReply::default();
        host_with_records(&mut fake, &mut records, &call(EE_TECH_CIV_OP_CLASS, 7, 0), &mut r);
        assert_eq!(r.value, 1);
        assert_eq!((r.stats.up_attack, r.stats.class_category), (3.0, 5));
        assert_eq!((r.stats.up_armor[2], r.stats.class_gather_times[1]), (4.0, 9));
        assert_eq!(fake.calls(), "civh_class_listed(7)\ncivh_upgrade(2, 7)");
    }

    #[test]
    fn a_put_writes_its_stat_only() {
        let mut records = TestRecords::default();
        let mut fake = Fake::default();
        fake.answer("civh_upgrade", &[100]);
        let mut c = call(EE_TECH_CIV_OP_PUT, 7, EE_TECH_CIV_STAT_GATHER_TIMES);
        c.stats.up_gather_times[6] = 12;
        host_with_records(&mut fake, &mut records, &c, &mut EeTechCivReply::default());
        assert_eq!(fake.calls(), "civh_upgrade(2, 7)");
        assert_eq!((records.up.mGatherTimes[6], records.up.mGatherTimes[5]), (12, 0));
    }

    #[test]
    fn the_sight_walks_the_units_of_the_type() {
        let mut fake = Fake::default();
        fake.answer("civh_first_unit", &[10]).answer("civh_next_unit", &[11, 0]).answer("civh_unit_type", &[7, 8]);
        host(&mut fake, &call(EE_TECH_CIV_OP_SIGHT, 7, 1), &mut EeTechCivReply::default());
        assert_eq!(
            fake.calls(),
            "civh_first_unit(2)\ncivh_unit_type(10)\ncivh_sight_on(10)\ncivh_next_unit(10)\ncivh_unit_type(11)\n\
             civh_next_unit(11)"
        );
    }

    #[test]
    fn the_nodes_answers_and_the_allowed_tech() {
        let mut fake = Fake::default();
        let mut r = EeTechCivReply::default();
        host(&mut fake, &call(EE_TECH_CIV_OP_NODE_RESEARCHED, 7, 0), &mut r);
        assert_eq!(r.value, -1);
        fake.answer("civh_node", &[40]);
        host(&mut fake, &call(EE_TECH_CIV_OP_ALLOW_TECH, 7, 0), &mut r);
        assert!(fake
            .calls()
            .ends_with("civh_node(2, 7)\ncivh_node_set_allowed(40, false)\ncivh_node_set_obsolete(40)"));
    }

    #[test]
    fn a_missing_player_does_not_project_any_records() {
        let mut fake = Fake::default();
        let mut reply = EeTechCivReply::default();
        host(&mut fake, &call(EE_TECH_CIV_OP_GET_FIELD, EE_TECH_CIV_FIELD_SHARE_BONUS as i64, 0), &mut reply);
        assert_eq!(reply, EeTechCivReply::default());
        assert_eq!(fake.calls(), "civc_player(2)");
    }

    #[test]
    fn a_mining_limit_changes_only_the_live_player_field() {
        let mut records = TestRecords::default();
        records.saved.mHighGroundBonus = 3.5;
        let mut fake = Fake::default();
        fake.answer("civc_player", &[9]);
        host_with_records(
            &mut fake,
            &mut records,
            &call(EE_TECH_CIV_OP_MINING_LIMIT, 12, 0),
            &mut EeTechCivReply::default(),
        );
        assert_eq!(records.fields.mMiningLimit, 12);
        assert_eq!(records.saved.mHighGroundBonus, 3.5);
        assert_eq!(fake.calls(), "civc_player(2)");
    }

    #[test]
    fn the_fields_by_their_code() {
        let mut records = TestRecords::default();
        records.fields.mShareBonus = 3;
        let mut fake = Fake::default();
        fake.answer("civc_player", &[9, 9]);
        let mut r = EeTechCivReply::default();
        host_with_records(
            &mut fake,
            &mut records,
            &call(EE_TECH_CIV_OP_GET_FIELD, EE_TECH_CIV_FIELD_SHARE_BONUS as i64, 0),
            &mut r,
        );
        assert_eq!(r.value, 3);
        host_with_records(
            &mut fake,
            &mut records,
            &call(EE_TECH_CIV_OP_SET_FIELD, EE_TECH_CIV_FIELD_HIGH_GROUND as i64, 0),
            &mut r,
        );
        assert_eq!(records.saved.mHighGroundBonus, 1.5);
        assert_eq!(records.fields.mShareBonus, 3);
    }
}
