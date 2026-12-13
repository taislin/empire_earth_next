//! The unit's stats set by `Init` over a local [`crate::World`]: the upgrade of the player `Init` was given.

use super::*;
use crate::ids::{ClassId, PlayerId};
use crate::units::eu_more::EE_UNITS_EUM_SET_STATS;
use crate::world::game_hooks::{with_world, with_world_mut};
use crate::world::player::Player;
use crate::world::unit::Unit;
use crate::world::unit_class::UnitClass;

/// The upgrades (fake addresses) at unit type 2 of the old world's player 1 and of the reload's.
const OLD_UPGRADE: u64 = 0x0a1d_0000;
const NEW_UPGRADE: u64 = 0x0e40_0000;

fn player(upgrade: u64) -> Box<Player> {
    let mut p = Box::new(Player::new());
    p.rts.mPlayerID = 1;
    p.objects.upgrades = vec![0, 0, upgrade];
    p
}

fn stats(unit: u64) -> u64 {
    with_world(|w| crate::ids::StatsHandle::opt_u64(crate::units::rec::unit_in(w, unit).unwrap().unit.mStats))
}

/// A reload (`ReloadSavedGame`) loads its game state while the old world is up: the loaded player 1 is staged but
/// the world's slot 1 is still the old world's player, freed by the clear that follows. A loaded unit's `Init`
/// (`mPlayer = player; mStats = mPlayer->mUnitClassUpgrades[type]`) must take the loaded player's upgrade, not the
/// upgrade of whatever player its id names (the scenario editor's Return to Editor read a freed upgrade's model).
#[test]
fn init_stats_are_the_given_players_while_a_reload_shares_the_id() {
    let id = PlayerId::new(1).unwrap();
    let class = ClassId::new(3);
    let loaded = player(NEW_UPGRADE);
    let (loaded_handle, unit) = with_world_mut(|w| {
        let mut c = UnitClass::new();
        c.fields.mUnitType = 2;
        w.unit_classes_mut().insert(class, c);
        w.set_player(id, player(OLD_UPGRADE));
        let loaded_handle = w.register_unplaced_player(loaded);
        w.stage_player(id, loaded_handle as usize); // occupied: the old player still answers the id
        let (uid, handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let u = w.units_mut().get_mut(uid).unwrap();
        u.rts.mPlayer = Some(id);
        u.unit.mUnitClass = Some(class);
        (loaded_handle, handle)
    });
    assert_eq!(with_world(|w| w.player_handle(id)), with_world(|w| w.player(id).unwrap().as_handle()));

    assert_eq!(eum(EE_UNITS_EUM_SET_STATS, unit, loaded_handle), Some(0));
    assert_eq!(stats(unit), NEW_UPGRADE);
    // without a player given: the unit's own player (the id's)
    assert_eq!(eum(EE_UNITS_EUM_SET_STATS, unit, 0), Some(0));
    assert_eq!(stats(unit), OLD_UPGRADE);
    with_world_mut(|w| {
        let _ = w.take_player_by_addr(loaded_handle as usize);
        w.clear();
    });
}

#[test]
fn local_arena_views_and_launcher_upgrades_use_only_the_supplied_world() {
    let mut w = crate::World::new();
    let id = PlayerId::new(1).unwrap();
    let normal = ClassId::new(3);
    let launcher = ClassId::new(4);
    for (class, ty) in [(normal, 2), (launcher, 1)] {
        let mut c = UnitClass::new();
        c.fields.mUnitType = ty;
        w.unit_classes_mut().insert(class, c);
    }
    let mut owner = player(OLD_UPGRADE);
    owner.objects.upgrades[1] = NEW_UPGRADE;
    w.set_player(id, owner);
    let (uid, handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    let u = w.units_mut().get_mut(uid).unwrap();
    u.rts.mPlayer = Some(id);
    u.unit.mUnitClass = Some(normal);
    u.complex.mLauncherClass = Some(launcher);
    let token = crate::world::WorldRead::begin();
    assert_eq!(crate::units::rec::unit_view_in(&token, &w, handle).unwrap().handle(), handle);
    assert_eq!(class_upgrade_in(&w, handle, 0, false), Some(OLD_UPGRADE));
    assert_eq!(class_upgrade_in(&w, handle, 0, true), Some(NEW_UPGRADE));
    w.player_mut(id).unwrap().objects.upgrades.clear();
    assert_eq!(class_upgrade_in(&w, handle, 0, false), Some(0));
    w.units_mut().remove(uid);
    assert!(crate::units::rec::unit_view_in(&token, &w, handle).is_none());
    assert_eq!(class_upgrade_in(&w, handle, 0, false), None);
}

fn request(query: Query, world: &crate::World, p: u64, slot: i64, index: i64) -> (Reply, EeUnitsPlayerIo) {
    let mut io = EeUnitsPlayerIo::default();
    io.i[..2].copy_from_slice(&[slot, index]);
    (query.read(world, p, &mut io).unwrap(), io)
}

#[test]
fn class_and_upgrade_queries_distinguish_missing_slots_from_empty_upgrades() {
    use crate::units::player::EE_UNITS_PLAYER_CLASS;
    use crate::units::player_units::EE_UNITS_PLAYER_UPGRADE_TYPE;
    assert_eq!(Query::decode(EE_UNITS_PLAYER_CLASS), Some(Query::Class));
    assert_eq!(Query::decode(EE_UNITS_PLAYER_UPGRADE_TYPE), Some(Query::UpgradeType));
    assert_eq!(Query::decode(-1), None);
    let mut w = crate::World::new();
    let id = ClassId::new(2);
    let mut class = UnitClass::new();
    class.fields.mTechnology = 1025;
    class.fields.mWeight = 2;
    class.fields.mUnitType = 0x313;
    class.fields.mAIKind = 0x1b;
    let handle = w.unit_classes_mut().insert(id, class);
    let up = w.register_upgrade(crate::world::UnitClassUpgrade::new(Some(id)));
    let p = w.register_unplaced_player(player(up));
    for missing in [1, 3, -1] {
        assert_eq!(request(Query::Class, &w, p, missing, 0).0, Reply::Answer(0));
        assert_eq!(request(Query::Pay, &w, p, missing, 3).0, Reply::Payment { class: 0, improvement: 3 });
        assert_eq!(request(Query::Cost, &w, p, missing, 3).0, Reply::Answer(0));
    }
    let (reply, io) = request(Query::Class, &w, p, 2, 0);
    assert_eq!(reply, Reply::Answer(1));
    assert_eq!(io.i, [1025, 2, 2, 1, 1, 0, 0, 0]);
    assert_eq!(request(Query::Pay, &w, p, 2, 3).0, Reply::Payment { class: handle, improvement: 3 });
    for (slot, result) in [(3, -2), (1, -1), (2, 0x313)] {
        assert_eq!(request(Query::UpgradeType, &w, p, slot, 0).0, Reply::Answer(result));
    }
}

#[test]
fn improvement_reads_the_upgrades_linked_class_and_copies_its_values() {
    let mut w = crate::World::new();
    let mut source = UnitClass::new();
    source.fields.mFlightTime = 11;
    w.unit_classes_mut().insert(ClassId::new(2), source);
    let linked = ClassId::new(3);
    let mut class = UnitClass::new();
    class.fields.mAttack = 7;
    w.unit_classes_mut().insert(linked, class);
    let mut upgrade = crate::world::UnitClassUpgrade::new(Some(linked));
    upgrade.levels[1] = 3;
    upgrade.total_cost = 90;
    upgrade.fields.mFlightTime = 13;
    upgrade.fields.mPower = 15;
    upgrade.fields.mMaxHitPoints = 18;
    let up = w.register_upgrade(upgrade);
    let p = w.register_unplaced_player(player(up));
    assert_eq!(request(Query::Values, &w, p, 2, 0).1.i[..4], [11, 13, 15, 18]);
    assert_eq!(request(Query::Level, &w, p, 2, 1).1.i[0], 3);
    assert_eq!(request(Query::Cost, &w, p, 2, 1).0, Reply::Answer(2));
    let (result, mut io) = request(Query::Improvement, &w, p, 2, 1);
    assert_eq!(result, Reply::Factors { table: 0, index: 1, found: true });
    let mut table = ee_data::tables::upgrade_default();
    table.mMaxLevel = 5;
    table.mFactors[1].mOffset = 0.5;
    table.mFactors[1].mScale = 1.5;
    table.mFactors[12] = table.mFactors[1];
    assert_eq!(factors(&mut io, 1, Some(&table), Some(20)), 1);
    assert_eq!(io.i[..6], [1, 2, 90, 3, 5, 20]);
    assert_eq!(io.f, [0.5, 1.5]);
    assert_eq!(factors(&mut io, 12, Some(&table), None), 0);
    assert_eq!(io.f, [0.0, 1.5]);
    assert_eq!(factors(&mut io, 1, None, Some(20)), 1);
    assert_eq!(io.f, [0.0, 0.0]);
    assert_eq!(io.i[4], 0);
    w.player_by_handle_mut(p).unwrap().objects.upgrades.clear();
    assert_eq!(request(Query::Improvement, &w, p, 2, 1).0, Reply::Factors { table: 0, index: 1, found: false });
    assert_eq!(request(Query::Cost, &w, p, 2, 1).0, Reply::Answer(0));
}

#[test]
fn production_and_node_queries_copy_inputs_before_reentry() {
    let mut world = crate::World::new();
    let pid = PlayerId::new(1).unwrap();
    world.set_player(pid, player(0));
    let mut source = UnitClass::new();
    source.fields.mTechnology = 1025;
    let source_id = ClassId::new(3);
    let class = world.unit_classes_mut().insert(source_id, source);
    let made = world.unit_classes_mut().insert(ClassId::new(4), UnitClass::new());
    let (uid, handle) = world.units_mut().insert(Box::new(Unit::new(true)), true);
    let unit = world.units_mut().get_mut(uid).unwrap();
    unit.rts.mPlayer = Some(pid);
    unit.unit.mUnitClass = Some(source_id);
    unit.unit.mComplexUnit = Some(uid);
    let (production, _) = request(Query::Produce, &world, 0, handle as i64, 4);
    let (node, _) = request(Query::UnitNode, &world, 0, handle as i64, 0);
    world.units_mut().remove(uid);
    assert_eq!(production, Reply::Production { class, complex: handle, made });
    assert_eq!(node, Reply::Node { tree: None, technology: 1025 });
}
