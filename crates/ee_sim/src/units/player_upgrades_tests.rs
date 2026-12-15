//! The unit's stats set by `Init` over a local [`crate::World`]: the upgrade of the player `Init` was given.

use super::*;
use crate::ids::{ClassId, PlayerId};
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

    assert_eq!(with_world_mut(|w| assign_stats_in(w, unit, loaded_handle)), Some(()));
    assert_eq!(stats(unit), NEW_UPGRADE);
    // without a player given: the unit's own player (the id's)
    assert_eq!(with_world_mut(|w| assign_stats_in(w, unit, 0)), Some(()));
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
    let mut upgrade = crate::world::unit_class_upgrade::UnitClassUpgrade::new(Some(launcher));
    upgrade.fields.mLaunchSpeed = 17.5;
    owner.objects.upgrades[1] = w.register_upgrade(upgrade);
    w.set_player(id, owner);
    let (uid, handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    let u = w.units_mut().get_mut(uid).unwrap();
    u.rts.mPlayer = Some(id);
    u.unit.mUnitClass = Some(normal);
    u.complex.mLauncherClass = Some(launcher);
    let token = crate::world::WorldRead::unpublished();
    assert_eq!(crate::units::rec::unit_view_in(&token, &w, handle).unwrap().handle(), handle);
    assert_eq!(class_upgrade_in(&w, handle, 0), Some(OLD_UPGRADE));
    let shot = launcher_in(&w, handle).unwrap();
    assert_eq!(shot.unit_type, 1);
    assert_eq!(shot.speed, Some(17.5));
    w.player_mut(id).unwrap().objects.upgrades.clear();
    assert_eq!(class_upgrade_in(&w, handle, 0), Some(0));
    assert_eq!(launcher_in(&w, handle).unwrap().speed, None);
    w.units_mut().remove(uid);
    assert!(crate::units::rec::unit_view_in(&token, &w, handle).is_none());
    assert_eq!(class_upgrade_in(&w, handle, 0), None);
}

#[test]
fn class_and_upgrade_queries_distinguish_missing_slots_from_empty_upgrades() {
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
    for missing in [1, 3, usize::MAX] {
        assert!(ClassAt(missing).read(&w, p).is_none());
        assert!(Quote(missing as u32, 3).read(&w, p).is_none());
    }
    let c = ClassAt(2).read(&w, p).unwrap();
    assert_eq!(
        c,
        Class { handle, tech: 1025, weight: 2, population: 2, teleporter: true, hero: true, improvements: false }
    );
    assert_eq!(UpgradeAt(3).read(&w, p), None);
    assert_eq!(UpgradeAt(1).read(&w, p), Some(None));
    assert_eq!(UpgradeAt(2).read(&w, p), Some(Some(0x313)));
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
    assert_eq!(UpgradeStats(2).read(&w, p), Some([11, 13, 15, 18]));
    assert_eq!(UpgradeLevel(2, 1).read(&w, p), Some(3));
    let (address, q) = Quote(2, 1).read(&w, p).unwrap();
    assert_eq!(address, 0);
    let mut table = ee_data::tables::upgrade_default();
    table.mMaxLevel = 5;
    table.mFactors[1].mOffset = 0.5;
    table.mFactors[1].mScale = 1.5;
    table.mFactors[12] = table.mFactors[1];
    assert_eq!(
        q.priced(1, Some(&table), 20),
        Improvement {
            can_upgrade: true,
            cost: 2,
            total: 90,
            level: 3,
            max_level: 5,
            points_max: 20,
            step: 0.5,
            factor: 1.5
        }
    );
    let repair = q.priced(12, Some(&table), 20);
    assert_eq!((repair.step, repair.factor), (0., 1.5));
    let missing = q.priced(1, None, 20);
    assert_eq!((missing.step, missing.factor, missing.max_level), (0., 0., 0));
    w.player_by_handle_mut(p).unwrap().objects.upgrades.clear();
    assert_eq!(Quote(2, 1).read(&w, p), None);
    assert_eq!(UpgradeLevel(2, 1).read(&w, p), None);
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
    let production = Production { source: handle, made: 4 }.read(&world, 0);
    let node = UnitTechnology(handle).read(&world, 0);
    world.units_mut().remove(uid);
    assert_eq!(production, Some((class, handle, made)));
    assert_eq!(node, Some((None, 1025)));
}

#[test]
fn research_skips_holes_but_visits_classes_without_an_upgrade() {
    let mut world = crate::World::new();
    let owner = world.register_unplaced_player(player(NEW_UPGRADE));
    let first = world.unit_classes_mut().insert(ClassId::new(2), UnitClass::new());
    let second = world.unit_classes_mut().insert(ClassId::new(4), UnitClass::new());
    assert_eq!(
        NextResearch(0).read(&world, owner),
        Some(ResearchClass { index: 2, class: first, upgrade: NEW_UPGRADE })
    );
    assert_eq!(NextResearch(3).read(&world, owner), Some(ResearchClass { index: 4, class: second, upgrade: 0 }));
    assert_eq!(NextResearch(5).read(&world, owner), None);
}

#[test]
fn table_bounds_and_class_presence_are_distinct_during_load() {
    let owner = with_world_mut(|w| {
        let mut class = UnitClass::new();
        class.fields.mUnitType = 42;
        class.fields.mIsComplex = 1;
        w.unit_classes_mut().insert(ClassId::new(3), class);
        let mut pl = player(OLD_UPGRADE);
        pl.objects.upgrades.extend([0, NEW_UPGRADE]);
        w.register_unplaced_player(pl)
    });
    let hole = SlotAt(2).query(owner);
    assert_eq!((hole.count, hole.handle, hole.details, hole.upgrade), (4, 0, None, OLD_UPGRADE));
    let present = SlotAt(3).query(0);
    assert_ne!(present.handle, 0);
    assert_eq!(present.details, Some((42, 1)));
    assert_eq!(SlotAt(4).query(owner).upgrade, 0);
    assert_eq!(SlotAt(usize::MAX).query(0).details, None);
    with_world_mut(|w| {
        drop(w.take_player_by_addr(owner as usize));
        w.clear_unit_classes();
    });
}

#[test]
fn loaded_media_skips_holes_and_rechecks_counts_after_a_load() {
    let mut w = crate::World::new();
    let id = ClassId::new(3);
    w.unit_classes_mut().insert(id, UnitClass::new());
    let up = w.register_upgrade(crate::world::UnitClassUpgrade::new(Some(id)));
    w.upgrade_mut(up).unwrap().fields.mMediaCount = 2;
    let mut p = player(up);
    p.objects.upgrades.push(up);
    let owner = w.register_unplaced_player(p);
    let media = LoadedMedia(0).read(&w, owner).unwrap();
    assert_eq!(media, LoadedClass { index: 2, stats: up, class: w.class(id).unwrap().as_handle() });
    w.player_by_handle_mut(owner).unwrap().lists = Some(Box::default());
    w.unit_classes_mut().by_handle_mut(media.class).unwrap().fields.mUnitType = 42;
    RecordLoadedClass { player: owner, media }.record(&mut w);
    let lists = w.player_by_handle(owner).unwrap().lists.as_ref().unwrap();
    assert_eq!(lists[crate::units::player_lists::PlayerList::SoundClasses], [42]);
    assert_eq!(MissingMedia { class: 2, buttons: false }.read(&w, owner), None);
    assert!(MissingMedia { class: 2, buttons: true }.read(&w, owner).is_some());
    w.upgrade_mut(up).unwrap().fields.mMediaCount = 0;
    assert_eq!(LoadedMedia(3).read(&w, owner), None);
    assert!(MissingMedia { class: 3, buttons: false }.read(&w, owner).is_some());
    assert_eq!(MissingMedia { class: -1, buttons: true }.read(&w, owner), None);
}

#[test]
fn unit_and_launcher_stats_require_a_live_upgrade() {
    use crate::world::UnitClassUpgrade;
    let (unit, weapon, base) = with_world_mut(|w| {
        let owner = PlayerId::new(1).unwrap();
        let [normal, launcher] = [1, 2].map(|ty| {
            let mut class = UnitClass::new();
            class.fields.mUnitType = ty;
            let id = ClassId::new(ty as u16);
            w.unit_classes_mut().insert(id, class);
            id
        });
        let mut base = UnitClassUpgrade::new(Some(normal));
        base.fields.mMaxHitPoints = 164;
        let mut weapon = UnitClassUpgrade::new(Some(launcher));
        weapon.fields.mLaunchSpeed = 25.5;
        let weapon = w.register_upgrade(weapon);
        let mut pl = player(weapon);
        let base = w.register_upgrade(base);
        pl.objects.upgrades[1] = base;
        w.set_player(owner, pl);
        let mut u = Box::new(Unit::new(true));
        u.rts.mPlayer = Some(owner);
        u.unit.mUnitClass = Some(normal);
        u.complex.mLauncherClass = Some(launcher);
        (w.units_mut().insert(u, false).1, weapon, base)
    });
    assert_eq!(with_world(|w| max_hit_points_in(w, unit)), Some(164));
    assert_eq!(with_world(|w| launcher_in(w, unit).unwrap().speed), Some(25.5));
    with_world_mut(|w| drop(w.remove_upgrade(weapon)));
    assert_eq!(with_world(|w| launcher_in(w, unit).unwrap().speed), None);
    with_world_mut(|w| {
        w.clear();
        drop(w.remove_upgrade(base));
        w.clear_unit_classes();
    });
}

#[test]
fn next_upgrade_skips_stale_slots_and_rechecks_the_table_after_changes() {
    let mut world = crate::World::new();
    let class = ClassId::new(3);
    world.unit_classes_mut().insert(class, UnitClass::new());
    let first = world.register_upgrade(crate::world::UnitClassUpgrade::new(None));
    let second = world.register_upgrade(crate::world::UnitClassUpgrade::new(Some(class)));
    let mut p = player(first);
    p.objects.upgrades.push(second);
    p.objects.upgrades.push(first);
    let owner = world.register_unplaced_player(p);
    assert_eq!(NextUpgrade(0).find(&world, owner), Some((2, first, None)));
    assert_eq!(NextUpgrade(3).find(&world, owner), Some((3, second, Some(class))));
    assert!(NextUpgrade(4).find(&world, owner).is_none());
    world.remove_upgrade(first);
    assert_eq!(NextUpgrade(0).find(&world, owner), Some((3, second, Some(class))));
    world.clear_unit_classes();
    assert!(NextUpgrade(0).find(&world, owner).is_none());
}
