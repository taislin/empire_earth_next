use std::collections::BTreeMap;

use super::*;

#[derive(Debug, Default)]
pub(crate) struct Records {
    pub(super) units: BTreeMap<u64, EeCombatStoredUnit>,
    pub(super) players: BTreeMap<u64, EeCombatStoredPlayer>,
    pub(super) stats: BTreeMap<u64, EeCombatStoredStats>,
}

impl Records {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn put_stats(&mut self, object: u64, record: EeCombatStoredStats) {
        self.stats.insert(object, record);
    }

    pub(crate) fn put_unit(&mut self, record: EeCombatStoredUnit) {
        self.units.insert(record.object, record);
    }

    pub(crate) fn put_player(&mut self, object: u64, id: u32, enemies: &[u32]) {
        let mut table = EeCombatStoredPlayer { id, enemies: [0; 17] };
        for &e in enemies {
            table.enemies[e as usize] = 1;
        }
        self.players.insert(object, table);
    }
}

fn complex(object: u64, id: u32, player: u64) -> EeCombatStoredUnit {
    EeCombatStoredUnit {
        object,
        player,
        id,
        object_kind: EE_COMBAT_STORED_COMPLEX_UNIT,
        complex: EE_COMBAT_STORED_COMPLEX_SELF,
        goal_kind: -1,
        unit_type: 0x10,
        category: 3,
        ..Default::default()
    }
}

#[test]
fn the_condition_record_takes_the_stores_fields() {
    let mut w = crate::World::new();
    let mut u = complex(0x100, 41, 0x9000);
    u.goal_kind = 2;
    u.reload_timer = 1500;
    u.herd = 1;
    u.crusader = 1;
    u.paratrooper_bomber = 1;
    u.heal_threshold = 0.75f32.to_bits();
    u.cloak_timer = 0xffff_fff0;
    u.flight_time = -7;
    w.combat_records.put_unit(u);
    let mut t = complex(0x200, 42, 0x9100);
    t.hit_points = 55;
    t.tile_x = 12;
    t.tile_y = -10000;
    t.cloak_radius = 3;
    t.family = 0x80000001;
    t.category = 0x19;
    t.land_building = 1;
    w.combat_records.put_unit(t);
    let mut c = complex(0x300, 43, 0x9100);
    c.velocity = 1.25f32.to_bits();
    c.cloakable = 0;
    c.cloaked = 1;
    c.container = 1;
    w.combat_records.put_unit(c);
    w.combat_records.put_player(0x9000, 1, &[2]);
    w.combat_records.put_player(0x9100, 2, &[]);
    let mut i = EeCombatConditionIn { human: 1, range: 9.0, reads: 3, ..Default::default() };
    fill_condition(&w, &mut i, 2, 0x100, 7, 0x200, 0x300);
    let want = EeCombatConditionIn {
        kind: 2,
        event: 7,
        unit_id: 41,
        goal_kind: 2,
        reload_timer: 1500,
        herd: 1,
        crusader: 1,
        paratrooper_bomber: 1,
        heal_threshold: 0.75,
        cloaked: 0xffff_fff0,
        flight_time: -7,
        has_target: 1,
        target_id: 42,
        target_hp: 55,
        target_tile: [12, -10000],
        target_complex: 1,
        target_velocity: 1.25,
        target_cloakable: 0,
        // not cloakable: never cloaked
        target_cloaked: 0,
        target_container: 1,
        target_same_player: 0,
        target_enemy: 1,
        target_enemy_of: 0,
        target_cloak_radius: 3,
        target_family: 0x80000001,
        target_category: 0x19,
        target_land_building: 1,
        ..Default::default()
    };
    assert_eq!(i, want, "zeroed first (the C++'s fields after), then the store's");
}

#[test]
fn the_condition_record_without_target_complex_class_or_players() {
    let mut w = crate::World::new();
    w.combat_records.put_unit(complex(0x110, 51, 0));
    let mut t = complex(0x210, 52, 0);
    t.unit_type = -1;
    t.category = -1;
    t.family = 9;
    w.combat_records.put_unit(t);
    let mut i = EeCombatConditionIn::default();
    fill_condition(&w, &mut i, 1, 0x110, 3, 0, 0);
    assert_eq!(i, EeCombatConditionIn { kind: 1, event: 3, unit_id: 51, goal_kind: -1, ..Default::default() });
    fill_condition(&w, &mut i, 1, 0x110, 3, 0x210, 0);
    assert_eq!(i.has_target, 1);
    assert_eq!(i.target_id, 52);
    assert_eq!(i.target_complex, 0);
    // both without a player: the same (NULL == NULL), no enemy table read
    assert_eq!((i.target_same_player, i.target_enemy, i.target_enemy_of), (1, 0, 0));
    // no class: its fields stay 0
    assert_eq!((i.target_family, i.target_category), (0, 0));
}

#[test]
fn the_step_record_takes_command_and_ids() {
    let mut w = crate::World::new();
    let mut u = complex(0x120, 61, 0);
    u.command = 15001;
    w.combat_records.put_unit(u);
    w.combat_records.put_unit(complex(0x220, 62, 0));
    let mut i = EeCombatStepIn { count: 4, reload_time: 3, ..Default::default() };
    fill_step(&w, &mut i, 3, 0x120, 0x220);
    assert_eq!(i, EeCombatStepIn { kind: 3, command: 15001, unit_id: 61, target_id: 62, ..Default::default() });
    fill_step(&w, &mut i, 3, 0x120, 0);
    assert_eq!(i.target_id, 0);
}

#[test]
fn no_object_no_record() {
    let w = crate::World::new();
    assert_eq!(unit_of_in(&w, 0), None);
    assert_eq!(player_of_in(&w, 0), None);
    assert_eq!(unit_of_in(&w, 0xdead), None);
    assert!(!at_war_in(&w, 0xdead, 1));
}

#[test]
fn the_heal_work_record_takes_command_hit_points_and_players() {
    let mut w = crate::World::new();
    let mut u = complex(0x130, 71, 0x9200);
    u.command = 16001;
    w.combat_records.put_unit(u);
    let mut t = complex(0x230, 72, 0x9300);
    t.hit_points = 40;
    w.combat_records.put_unit(t);
    w.combat_records.put_player(0x9200, 1, &[]);
    w.combat_records.put_player(0x9300, 2, &[1]);
    let mut i = EeCombatHealWorkIn { elapsed: 9, healing: 3, ..Default::default() };
    fill_heal_work(&w, &mut i, 0x130, 0x230);
    let want = EeCombatHealWorkIn {
        command: 16001,
        has_target: 1,
        target_hp: 40,
        same_player: 0,
        target_enemy_of: 1,
        ..Default::default()
    };
    assert_eq!(i, want);
    // no target: the command alone
    fill_heal_work(&w, &mut i, 0x130, 0);
    assert_eq!(i, EeCombatHealWorkIn { command: 16001, ..Default::default() });
    // the same player: no enemy table read
    w.combat_records.put_unit(complex(0x231, 73, 0x9200));
    fill_heal_work(&w, &mut i, 0x130, 0x231);
    assert_eq!((i.same_player, i.target_enemy_of), (1, 0));
}

fn some_stats() -> EeCombatStoredStats {
    EeCombatStoredStats {
        scale: 1.5f32.to_bits(),
        range: 7.25f32.to_bits(),
        max_velocity: 2.0f32.to_bits(),
        attack: 12.5f32.to_bits(),
        flight_time: 900,
        reload_time: 2400,
        max_hit_points: 0x1_0000_0050,
        healing_points: 6,
        armor: [0; 6],
        can_fire_over_walls: 1,
    }
}

#[test]
fn the_records_take_the_stats_tables_fields() {
    let mut w = crate::World::new();
    w.combat_records.put_stats(0x7000, some_stats());
    let mut target_stats = some_stats();
    target_stats.attack = 3.0f32.to_bits();
    target_stats.max_hit_points = 250;
    w.combat_records.put_stats(0x7100, target_stats);
    let mut u = complex(0x140, 81, 0);
    u.stats = 0x7000;
    w.combat_records.put_unit(u);
    let mut t = complex(0x240, 82, 0);
    t.stats = 0x7100;
    w.combat_records.put_unit(t);
    let mut i = EeCombatConditionIn::default();
    fill_condition(&w, &mut i, 1, 0x140, 3, 0x240, 0);
    assert_eq!((i.range, i.reload_time, i.fire_over_walls, i.flight_time_max), (7.25, 2400, 1, 900));
    // the `long`'s low 32 bits, as the C++'s cast
    assert_eq!((i.target_attack, i.target_max_hp), (3.0, 250));
    let mut s = EeCombatStepIn::default();
    fill_step(&w, &mut s, 1, 0x140, 0x240);
    assert_eq!((s.reload_time, s.fire_over_walls), (2400, 1));
    let mut h = EeCombatHealWorkIn::default();
    fill_heal_work(&w, &mut h, 0x140, 0x240);
    assert_eq!((h.healing, h.max_hp), (6, 250));
    // the target's own stats are the unit's here: max hit points 0x1_0000_0050 -> 0x50
    t.stats = 0x7000;
    w.combat_records.put_unit(t);
    fill_condition(&w, &mut i, 1, 0x140, 3, 0x240, 0);
    assert_eq!(i.target_max_hp, 0x50);
}

#[test]
fn no_stats_object_leaves_the_stats_fields_zero() {
    let mut w = crate::World::new();
    let mut u = complex(0x150, 91, 0);
    // a stats object the table lacks reads as none
    u.stats = 0x7fff;
    w.combat_records.put_unit(u);
    w.combat_records.put_unit(complex(0x250, 92, 0));
    let mut i = EeCombatConditionIn::default();
    fill_condition(&w, &mut i, 1, 0x150, 3, 0x250, 0);
    assert_eq!((i.range, i.reload_time, i.fire_over_walls, i.flight_time_max), (0.0, 0, 0, 0));
    assert_eq!((i.target_attack, i.target_max_hp), (0.0, 0));
    let mut h = EeCombatHealWorkIn::default();
    fill_heal_work(&w, &mut h, 0x150, 0);
    assert_eq!((h.healing, h.max_hp), (0, 0));
    assert_eq!(unit_stats_in(&w, 0x150), None);
    assert_eq!(stats_of_in(&w, 0), None);
}

#[test]
fn world_store_reads_unit_class_stats_and_players_directly() {
    use crate::ids::{ClassId, PlayerId, StatsHandle};
    use crate::world::{Player, Unit, UnitClass, UnitClassUpgrade};

    let mut w = crate::World::new();
    let p1 = PlayerId::new(1).unwrap();
    let p2 = PlayerId::new(2).unwrap();
    let mut pl1 = Box::new(Player::new());
    pl1.rts.mPlayerID = 1;
    pl1.saved.mEnemies[2] = 1;
    w.set_player(p1, pl1);
    let mut pl2 = Box::new(Player::new());
    pl2.rts.mPlayerID = 2;
    w.set_player(p2, pl2);
    let p1_handle = w.player_handle(p1);
    let p2_handle = w.player_handle(p2);

    let cid = ClassId::new(1);
    let mut cls = UnitClass::new();
    cls.fields.mCategory = 7;
    cls.fields.mUnitType = 0x2e6; // crusader
    cls.fields.mDomains = 3;
    cls.fields.mIsLandBuildingClass = true;
    cls.fields.mFamily = 11;
    cls.fields.mCloakRadius = 4;
    cls.fields.mIsWall = true;
    cls.fields.mIsMelee = true;
    cls.fields.mHealThreshold = 0.5;
    w.unit_classes_mut().insert(cid, cls);

    let mut upg = UnitClassUpgrade::new(Some(cid));
    upg.fields.mRange = 8.5;
    upg.fields.mAttack = 14.0;
    upg.fields.mReloadTime = 1200;
    upg.fields.mMaxHitPoints = 300;
    upg.fields.mHealingPoints = 9;
    upg.fields.mCanFireOverWalls = true;
    let stats_handle = w.register_upgrade(upg);

    let gid = w.goals_mut().alloc(2, true, 55);

    let mut unit1 = Box::new(Unit::new(true));
    unit1.rts.mUnitID = 101;
    unit1.rts.mPlayer = Some(p1);
    unit1.rts.mObjectKind.mValue = EE_COMBAT_STORED_COMPLEX_UNIT;
    unit1.rts.mTileX = 15;
    unit1.rts.mTileY = 25;
    unit1.unit.mHitPoints = 180;
    unit1.unit.mUnitClass = Some(cid);
    unit1.unit.mStats = StatsHandle::from_raw(stats_handle as usize);
    unit1.complex.mIsBuilt = true;
    unit1.complex.mIsCloakable = true;
    unit1.complex.mIsCloaked = true;
    unit1.complex.mGoalState = Some(gid);
    unit1.complex.mReloadTimer = 450;
    unit1.physical_model.location.m[0][3] = 3.25;
    unit1.physical_model.location.m[1][3] = -1.5;
    unit1.physical_model.location.m[2][3] = 0.75;
    let (uid1, u1_handle) = w.units_mut().insert(unit1, false);
    w.units_mut().get_mut(uid1).unwrap().unit.mComplexUnit = Some(uid1);

    let mut unit2 = Box::new(Unit::new(true));
    unit2.rts.mUnitID = 202;
    unit2.rts.mPlayer = Some(p2);
    unit2.rts.mObjectKind.mValue = EE_COMBAT_STORED_COMPLEX_UNIT;
    unit2.rts.mTileX = 16;
    unit2.rts.mTileY = 26;
    unit2.unit.mHitPoints = 90;
    unit2.unit.mUnitClass = Some(cid);
    unit2.unit.mStats = StatsHandle::from_raw(stats_handle as usize);
    let (uid2, u2_handle) = w.units_mut().insert(unit2, false);
    w.units_mut().get_mut(uid2).unwrap().unit.mComplexUnit = Some(uid2);

    let r1 = unit_of_in(&w, u1_handle).expect("u1 record");
    assert_eq!((r1.id, r1.player, r1.goal_kind, r1.crusader), (101, p1_handle, 2, 1));
    assert_eq!((r1.category, r1.unit_type, r1.family, r1.cloak_radius), (7, 0x2e6, 11, 4));
    assert_eq!(r1.location, [3.25f32.to_bits(), (-1.5f32).to_bits(), 0.75f32.to_bits()]);
    assert_eq!(player_of_in(&w, p2_handle).unwrap().id, 2);
    assert!(at_war_in(&w, p1_handle, 2));
    assert!(!at_war_in(&w, p2_handle, 1));
    assert_eq!(unit_stats_in(&w, u1_handle).unwrap().max_hit_points, 300);

    let mut cond = EeCombatConditionIn::default();
    fill_condition(&w, &mut cond, 2, u1_handle, 4, u2_handle, u2_handle);
    assert_eq!((cond.unit_id, cond.target_id, cond.target_enemy, cond.target_enemy_of), (101, 202, 1, 0));
    assert_eq!((cond.range, cond.target_max_hp, cond.crusader), (8.5, 300, 1));

    // A snapshot must see a subsequent upgrade, and a removed upgrade must not be dereferenced.
    w.upgrade_mut(stats_handle).unwrap().fields.mMaxHitPoints = 400;
    assert_eq!(unit_stats_in(&w, u1_handle).unwrap().max_hit_points, 400);
    let live_unit = crate::world::UnitView::from_world_handle(&w, u1_handle).unwrap();
    assert_eq!(crate::combat::world_views::stats_in(&w, &live_unit).unwrap().max_hit_points(), 400);
    drop(w.remove_upgrade(stats_handle));
    let live_unit = crate::world::UnitView::from_world_handle(&w, u1_handle).unwrap();
    assert!(crate::combat::world_views::stats_in(&w, &live_unit).is_none());
    assert_eq!(unit_stats_in(&w, u1_handle), None);
}

#[test]
fn mock_records_are_local_to_one_world_and_reset_with_it() {
    let mut a = crate::World::new();
    let mut b = crate::World::new();
    a.combat_records.put_unit(complex(0x123, 99, 0x456));
    a.combat_records.put_player(0x456, 2, &[1]);
    a.combat_records.put_stats(0x789, some_stats());
    assert_eq!(unit_of_in(&a, 0x123).unwrap().id, 99);
    assert!(at_war_in(&a, 0x456, 1));
    assert_eq!(stats_of_in(&a, 0x789), Some(some_stats()));
    let assert_empty = |empty: &crate::World| {
        assert_eq!(unit_of_in(empty, 0x123), None);
        assert_eq!(player_of_in(empty, 0x456), None);
        assert_eq!(stats_of_in(empty, 0x789), None);
    };
    assert_empty(&b);
    b.combat_records.put_unit(complex(0x123, 7, 0x456));
    assert_eq!(unit_of_in(&a, 0x123).unwrap().id, 99);
    a.clear();
    assert_empty(&a);
    assert_eq!(unit_of_in(&b, 0x123).unwrap().id, 7);
}
