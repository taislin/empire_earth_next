//! The civilization manager's tables, its simulation and the civilization files (civ.rs, civ_apply.rs,
//! civ_file.rs) over the default rules (civbuilder.yaml's and civpowers.yaml's vanilla values) and test hosts.

use crate::tech::civ::*;
use crate::tech::civ_apply::*;
use crate::tech::civ_file::*;
use std::os::raw::c_char;

fn with_tables<R>(f: impl FnOnce(&CivTables) -> R) -> R {
    f(&catalog())
}

fn with_tables_mut<R>(f: impl FnOnce(&mut CivTables) -> R) -> R {
    super::store::with_mut(|store| f(store.civ_mut()))
}

fn load_database(source: CivDatabase, bytes: &[u8]) -> i32 {
    super::store::with_mut(|store| source.install(store, bytes))
}

#[test]
fn database_install_targets_only_the_supplied_store() {
    let mut destination = super::store::TechStore::default();
    let before = destination.civ.clone();
    let bytes = bytes_of(&[EeTechCivEntry { mNameID: 37, mEraNameID: 99, ..Default::default() }]);
    assert_eq!(CivDatabase::Premade.install(&mut destination, &bytes), CIV_OK);
    assert!(before.civilizations.is_empty());
    assert_eq!(destination.civ.eras, [99]);
    assert_eq!(destination.civ.civilizations[0].mNameID, 37);
}

/// Each worker already has a private test world. Save and restore its tables
/// so nested fixtures are independent and no world borrow spans a test.
pub(crate) struct CivFixture {
    saved: std::sync::Arc<CivTables>,
    saved_sets: crate::app::unit_sets::UnitSetTable,
    // The tables must go back to the same thread's world on drop.
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl CivFixture {
    pub(crate) fn empty() -> Self {
        crate::world::game_hooks::with_world_mut(|world| Self {
            saved: std::mem::take(&mut world.tech_mut().civ),
            saved_sets: std::mem::take(&mut world.unit_classes_mut().unit_sets),
            _thread: std::marker::PhantomData,
        })
    }
}

impl Drop for CivFixture {
    fn drop(&mut self) {
        crate::world::game_hooks::with_world_mut(|world| {
            std::mem::swap(&mut world.tech_mut().civ, &mut self.saved);
            std::mem::swap(&mut world.unit_classes_mut().unit_sets, &mut self.saved_sets);
        });
    }
}

#[test]
fn builder_catalog_outlives_a_reload_and_keeps_its_original_prices() {
    let _fixture = CivFixture::empty();
    with_tables_mut(|tables| {
        tables.eras.push(5);
        tables.levels.push(vec![EeTechCivLevel { mBonus: 0.5, mValue: 1. }]);
    });
    let old = catalog();
    assert!(std::sync::Arc::ptr_eq(&old, &catalog()));
    with_tables_mut(|tables| {
        tables.eras.clear();
        tables.levels[0][0].mBonus = 0.75;
    });
    let new = catalog();
    assert!(!std::sync::Arc::ptr_eq(&old, &new));
    assert_eq!(old.eras, [5]);
    assert_eq!(old.levels[0][0].mBonus, 0.5);
    assert!(new.eras.is_empty());
    assert_eq!(new.levels[0][0].mBonus, 0.75);
}

#[test]
fn nested_fixtures_restore_the_outer_civilization_tables() {
    let _outer = CivFixture::empty();
    with_tables_mut(|tables| tables.eras.push(7));
    {
        let _inner = CivFixture::empty();
        assert_eq!(ee_tech_civ_era_count(), 0);
        with_tables_mut(|tables| tables.eras.push(9));
    }
    with_tables(|tables| assert_eq!(tables.eras, [7]));
}

fn category(index: i32, set: i32, cost: i32, levels: &[(f32, f32)]) -> EeTechCivCategory {
    let mut c = EeTechCivCategory {
        mDatabaseID: index + 100,
        mIndex: index,
        mUnitSet: set,
        mCost: cost,
        mNameID: 9000 + index,
        ..Default::default()
    };
    for (k, (v, b)) in levels.iter().enumerate() {
        c.mLevels[k] = EeTechCivLevel { mValue: *v, mBonus: *b };
    }
    c
}

fn bytes_of<T: CivRecord>(records: &[T]) -> Vec<u8> {
    let mut out = (records.len() as u32).to_le_bytes().to_vec();
    for r in records {
        r.write_le_bytes(&mut out);
    }
    out
}

fn name(text: &str) -> [c_char; 100] {
    let mut out = [0 as c_char; 100];
    for (i, b) in text.bytes().enumerate() {
        out[i] = b as c_char;
    }
    out
}

fn power(id: i32, bonus: f32) -> EeTechCivPower {
    EeTechCivPower {
        mID: id,
        mBonus: bonus,
        mTechnology: 7000 + id,
        mMiningLimit: 4,
        mAmount: 12.5,
        ..Default::default()
    }
}

/// 23 powers (ids 0x26..0x3c) and three categories (the second with index 0: skipped)
fn load_standard() {
    use crate::app::unit_sets::{replace_records, DbUnitSet};
    let mut rows = vec![DbUnitSet::default(); 6];
    rows[5].mID = 5;
    rows[5].mUnitTypes[..2].copy_from_slice(&[3, 2]);
    replace_records(&rows);
    let powers: Vec<EeTechCivPower> = (0..23).map(|i| power(0x26 + i, 0.25 + i as f32)).collect();
    assert_eq!(load_database(CivDatabase::Powers, &bytes_of(&powers)), CIV_OK);
    let cats = [category(1, 5, 3, &[(0.1, 2.0), (0.2, 3.0)]), category(0, 6, 4, &[]), category(2, 7, 5, &[(0.5, 6.0)])];
    assert_eq!(load_database(CivDatabase::categories(77), &bytes_of(&cats)), CIV_OK);
}

#[test]
fn records_keep_the_cpp_sizes() {
    assert_eq!(std::mem::size_of::<EeTechCivCategory>(), 600);
    assert_eq!(std::mem::size_of::<EeTechCivEntry>(), 120);
    assert_eq!(std::mem::size_of::<EeTechCivPower>(), 152);
    assert_eq!(std::mem::offset_of!(EeTechCivCategory, mLevels), 0x78);
    assert_eq!(std::mem::offset_of!(EeTechCivEntry, mChecksum), 0x6c);
    assert_eq!(std::mem::offset_of!(EeTechCivPower, mAmount), 0x84);
    assert_eq!(std::mem::offset_of!(EeTechCivPower, mUnitType), 0x94);
}

#[test]
fn reader_reads_nothing_past_the_end() {
    let mut r = Reader::new(&[1, 0, 0, 0, 9]);
    assert_eq!(r.u32(), Ok(1));
    let mut e = EeTechCivEntry { mIndex: 4, ..Default::default() };
    assert_eq!(r.record(&mut e), CIV_END_OF_FILE);
    assert_eq!(e, EeTechCivEntry::default());
    assert_eq!(r.u32(), Err(CIV_END_OF_FILE));
    let mut one = [7u8];
    assert_eq!(r.bytes(&mut one), CIV_OK);
    assert_eq!(one, [9]);
}

#[test]
fn load_skips_unindexed_categories_and_appends_the_powers() {
    let _fixture = CivFixture::empty();
    load_standard();
    with_tables(|t| {
        assert_eq!(t.category_count(), 3);
        assert_eq!(t.powers_category, 2);
        let p = t.category(2).unwrap();
        // the last indexed category's ids plus one; the rules' name, set and level value; the C++'s cost
        assert_eq!((p.mDatabaseID, p.mIndex, p.mNameID, p.mUnitSet, p.mCost), (103, 3, 32850, 102, 77));
        // flaming arrows at level 38: its power's bonus, the rules' level value
        assert_eq!(t.category_level(2, 38), Some(EeTechCivLevel { mValue: 0.01, mBonus: 0.25 }));
        assert_eq!(t.category_level(2, 60), Some(EeTechCivLevel { mValue: 0.01, mBonus: 22.25 }));
        assert_eq!(t.category_level(2, 1), Some(EeTechCivLevel::default()));
        assert_eq!(t.level_count(0), 60);
        assert_eq!(t.lookup_level(make_upgrade(0, 2)), Some(EeTechCivLevel { mValue: 0.2, mBonus: 3.0 }));
        assert_eq!(t.lookup_level(make_upgrade(0, 61)), Some(EeTechCivLevel::default()));
        assert_eq!(t.lookup_level(make_upgrade(3, 1)), None);
        assert_eq!(t.extra_cost(make_upgrade(1, 1)), 5);
        assert_eq!(t.extra_cost(make_upgrade(9, 1)), 0);
        assert_eq!(t.upgrades().len(), 180);
        assert_eq!(t.upgrades()[61], (1 << 16) | 2);
        assert_eq!(t.power_upgrade(0x26), (2 << 16) | 0x26);
        // the default rules have no category texts: no ids, no keys
        assert!(t.ids.iter().all(|id| id.is_empty()));
        assert_eq!(t.upgrade_key(&rules(), make_upgrade(0, 1)), None);
    });
}

#[test]
fn loaded_levels_preserve_unknown_outputs_and_incremental_prices() {
    use super::civilization::{ee_tech_civ_can_afford, ee_tech_civ_can_afford_all};
    let _fixture = CivFixture::empty();
    load_standard();
    let (mut value, mut bonus) = (-1.0, -2.0);
    assert!(!ee_tech_civ_category_level(99, 1, &mut value, &mut bonus));
    assert_eq!((value, bonus), (-1.0, -2.0));
    assert!(ee_tech_civ_category_level(0, 2, &mut value, &mut bonus));
    assert_eq!(upgrade_info(0, 2).unwrap().name_id, 9001);
    assert_eq!((value, bonus), (0.2, 3.0));
    let items = [make_upgrade(0, 1), make_upgrade(0, 2)];
    let mut quoted = 0;
    let tables = catalog();
    assert!(!ee_tech_civ_can_afford(&tables, items[1], &items[..1], 302, true, Some(&mut quoted)));
    assert_eq!(quoted, 303);
    assert!(!ee_tech_civ_can_afford_all(&tables, &[], &items, 302, true));
    assert!(ee_tech_civ_can_afford_all(&tables, &[], &items, 303, true));
    assert!(ee_tech_civ_can_afford_all(&tables, &[], &items, 0, false));
}

#[test]
fn load_of_a_short_count_is_its_error() {
    let _fixture = CivFixture::empty();
    assert_eq!(load_database(CivDatabase::categories(0), &[1, 0]), CIV_END_OF_FILE);
    assert_eq!(with_tables(CivTables::category_count), 0);
    assert_eq!(load_database(CivDatabase::Powers, &[]), CIV_END_OF_FILE);
}

#[test]
fn keys_use_the_category_ids() {
    let _fixture = CivFixture::empty();
    load_standard();
    with_tables_mut(|t| {
        t.ids[0] = b"vanilla".to_vec();
        t.ids[2] = b"special_powers".to_vec();
        let r = rules();
        let r = &*r;
        assert_eq!(t.upgrade_key(r, make_upgrade(0, 5)), Some(b"vanilla.range".to_vec()));
        assert_eq!(t.upgrade_key(r, make_upgrade(2, 0x31)), Some(b"special_powers.camouflage".to_vec()));
        assert_eq!(t.upgrade_key(r, make_upgrade(1, 1)), None);
        assert_eq!(t.upgrade_key(r, make_upgrade(0, 22)), None); // no attribute at level 22
        assert_eq!(t.find_upgrade_key(r, b"vanilla.range"), Some(make_upgrade(0, 5)));
        assert_eq!(t.find_upgrade_key(r, b"special_powers.sas"), Some(make_upgrade(2, 51)));
        assert_eq!(t.find_upgrade_key(r, b"vanilla"), None);
        assert_eq!(t.find_upgrade_key(r, b"vanilla.nothing"), None);
        assert_eq!(t.find_upgrade_key(r, b"nothing.range"), None);
    });
}

#[test]
fn premade_civilizations_sort_by_index_and_match_their_checksums() {
    let _fixture = CivFixture::empty();
    let civs = [
        EeTechCivEntry {
            mIndex: 3,
            mFileName: name("Rome"),
            mChecksum: 0,
            mNameID: 11,
            mEraNameID: 501,
            ..Default::default()
        },
        EeTechCivEntry {
            mIndex: 1,
            mFileName: name("Greece"),
            mChecksum: 0,
            mNameID: 12,
            mEraNameID: 500,
            ..Default::default()
        },
        EeTechCivEntry {
            mIndex: 2,
            mFileName: name("Egypt"),
            mChecksum: 0,
            mNameID: 13,
            mEraNameID: 501,
            ..Default::default()
        },
    ];
    assert_eq!(load_database(CivDatabase::Premade, &bytes_of(&civs)), CIV_OK);
    let snapshot = premade_civilizations();
    with_tables_mut(|t| {
        assert_eq!(t.civilizations.iter().map(|c| c.mIndex).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(t.eras, vec![500, 501]);
        assert_eq!(t.civilizations_of_type(501).iter().map(|c| c.mNameID).collect::<Vec<_>>(), vec![13, 11]);
        // checksum: the count, the characters, the legacy ids
        let upgrades = [make_upgrade(1, 3), make_upgrade(0, 38)];
        let characters: Vec<c_char> = "Ab".bytes().map(|b| b as c_char).collect();
        let sum = 2 + 65 + 98 + ((1 << 6) | 3) + 38;
        t.civilizations[2].mChecksum = sum;
        assert_eq!(t.matches_premade(b"Rome", &characters, &upgrades), (true, 11));
        assert_eq!(t.matches_premade(b"Rome", &characters, &upgrades[..1]), (false, 11));
        assert_eq!(t.matches_premade(b"Nowhere", &characters, &upgrades), (false, 0));
    });
    assert_eq!(load_database(CivDatabase::Premade, &bytes_of::<EeTechCivEntry>(&[])), CIV_OK);
    with_tables(|t| assert!(t.civilizations.is_empty() && t.eras.is_empty()));
    assert_eq!(snapshot, [civs[1], civs[2], civs[0]]);
}

#[test]
fn character_bytes_read_each_characters_first_byte() {
    let text = "a\u{e9}b\0";
    let got = character_bytes(text.as_bytes(), 3);
    assert_eq!(got, vec![b'a' as c_char, 0xc3u8 as c_char, b'b' as c_char]);
    // past the end: the terminator
    assert_eq!(character_bytes(text.as_bytes(), 4)[3], 0);
}

#[test]
fn legacy_ids_and_levels() {
    assert_eq!(from_legacy((3 << 6) | 7), (3 << 16) | 7);
    assert_eq!(to_legacy((3 << 16) | 7), (true, (3 << 6) | 7));
    assert_eq!(to_legacy(5 << 16 | 0x40), (false, (5 << 6)));
    assert_eq!(to_legacy(0x400 << 16), (false, 0x400 << 6));
    let r = rules();
    let r = &*r;
    assert_eq!(level_name_id(r, 1), 29717);
    assert_eq!(level_name_id(r, 22), 22 + IDS_CIV_BONUS_BASE);
    assert_eq!(level_name_id(r, 0x50), 0x50 + IDS_CIV_POWER_BASE);
    assert!(!is_power_level(r, 21) && !is_power_level(r, 22) && is_power_level(r, 0x26) && is_power_level(r, 0x3d));
    assert_eq!(power_level(r, 0x31), 49);
    assert_eq!(power_level(r, 0x70), 0x70);
    assert!(has_power(r, &[make_upgrade(4, 1), make_upgrade(2, 49)], 0x31));
    assert!(!has_power(r, &[make_upgrade(2, 49)], 0x30));
    assert!(!has_power(r, &[], 0x31));
}

#[test]
fn powers_by_id() {
    let _fixture = CivFixture::empty();
    load_standard();
    with_tables(|t| {
        assert_eq!(t.power(0x27).map(|p| p.mTechnology), Some(7039));
        assert_eq!(t.power(0x25), None);
        assert_eq!(t.power(0x3d), None);
    });
    with_tables_mut(|t| t.powers[1].mID = 0);
    assert_eq!(with_tables(|t| t.power(0x27).copied()), None);
    assert_eq!(with_tables(|t| t.powers[1].mID), 0);
    let mut w = World::new();
    apply_power(&mut w, 1, 0x27);
    assert!(w.log.is_empty());
}

// ------------------------------------------------------------------------------------------------ the simulation

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    HitPoints(i64, f32),
    Sight(i64, bool),
    ReadBonus,
    SetBonus(i32),
    Population,
    AreaEffects,
    Research(i64),
    Check(i64),
    Node(i64),
    Sound(i64),
    Effect(i64),
    Pulse(i64, f32),
    Mining(i32),
    Camouflage,
    Allow(i64, bool),
}

/// A test world: one player, unit types 1..=4 with stats; the set 5 holds types 2 and 3.
struct World {
    stats: Vec<EeTechCivStats>,
    log: Vec<Event>,
    conversion: f32,
    high_ground: f32,
    share_bonus: i32,
    population: i32,
    researched: bool,
}

impl World {
    fn new() -> World {
        let s = EeTechCivStats {
            up_attack: 10.0,
            up_reload_time: 1000,
            up_armor: [1.0, 2.0, 3.0, 4.0, 5.0, 0.0],
            up_range: 0.5,
            up_line_of_sight: 8.0,
            up_max_velocity: 2.0,
            up_flight_time: 3,
            up_area_effect: 2.0,
            up_gather_times: [100, 200, 300, 400, 500, 600, 700],
            up_build_time_scale: 1.0,
            up_repair_rate: 7,
            up_area_effect_scale: 4.0,
            up_cost_scale: 1.0,
            class_attack: 10,
            class_reload_time: 1000,
            class_armor: [1, 2, 3, 4, 5, 0],
            class_range: 0.5,
            class_line_of_sight: 8.0,
            class_max_velocity: 2.0,
            class_flight_time: 3,
            class_area_effect: 2.0,
            class_gather_times: [100, 200, 300, 400, 500, 600, 700],
            class_repair_rate: 7,
            class_area_effect_scale: 4.0,
            class_category: 5,
        };
        World {
            stats: vec![s; 5],
            log: Vec::new(),
            conversion: 1.0,
            high_ground: 0.25,
            share_bonus: 10,
            population: 75,
            researched: true,
        }
    }
}

impl CivHost for World {
    fn class_stats(&mut self, player: i32, unit: i64) -> Option<EeTechCivStats> {
        assert_eq!(player, 1);
        (1..5).contains(&unit).then(|| self.stats[unit as usize])
    }
    fn write_stat(&mut self, player: i32, unit: i64, stat: UpgradeChange) {
        assert_eq!(player, 1);
        let s = &mut self.stats[unit as usize];
        match stat {
            UpgradeChange::Attack(v) => s.up_attack = v,
            UpgradeChange::ReloadTime(v) => s.up_reload_time = v,
            UpgradeChange::Armor(v) => s.up_armor = v,
            UpgradeChange::Range(v) => s.up_range = v,
            UpgradeChange::LineOfSight(v) => s.up_line_of_sight = v,
            UpgradeChange::Speed(v) => s.up_max_velocity = v,
            UpgradeChange::FlightTime(v) => s.up_flight_time = v,
            UpgradeChange::AreaEffect(v) => s.up_area_effect = v,
            UpgradeChange::GatherTimes(v) => s.up_gather_times = v,
            UpgradeChange::BuildTime(v) => s.up_build_time_scale = v,
            UpgradeChange::RepairRate(v) => s.up_repair_rate = v,
            UpgradeChange::AreaEffectScale(v) => s.up_area_effect_scale = v,
            UpgradeChange::Cost(v) => s.up_cost_scale = v,
        }
    }
    fn hit_point_factor(&mut self, player: i32, unit: i64) -> Option<f32> {
        self.class_stats(player, unit).map(|_| 0.5)
    }
    fn hit_points(&mut self, player: i32, unit: i64, value: f32) {
        assert_eq!(player, 1);
        self.log.push(Event::HitPoints(unit, value))
    }
    fn sight(&mut self, player: i32, unit: i64, enabled: bool) {
        assert_eq!(player, 1);
        self.log.push(Event::Sight(unit, enabled))
    }
    fn conversion(&mut self, player: i32) -> f32 {
        assert_eq!(player, 1);
        self.conversion
    }
    fn set_conversion(&mut self, player: i32, value: f32) {
        assert_eq!(player, 1);
        self.conversion = value
    }
    fn high_ground(&mut self, player: i32) -> f32 {
        assert_eq!(player, 1);
        self.high_ground
    }
    fn set_high_ground(&mut self, player: i32, value: f32) {
        assert_eq!(player, 1);
        self.high_ground = value
    }
    fn share_bonus(&mut self, player: i32) -> i32 {
        assert_eq!(player, 1);
        self.log.push(Event::ReadBonus);
        self.share_bonus
    }
    fn set_share_bonus(&mut self, player: i32, value: i32) {
        assert_eq!(player, 1);
        self.log.push(Event::SetBonus(value));
        self.share_bonus = value
    }
    fn population_limit(&mut self, player: i32) -> i32 {
        assert_eq!(player, 1);
        self.log.push(Event::Population);
        self.population
    }
    fn area_effects(&mut self, player: i32) {
        assert_eq!(player, 1);
        self.log.push(Event::AreaEffects)
    }
    fn research(&mut self, player: i32, tech: i64) {
        assert_eq!(player, 1);
        self.log.push(Event::Research(tech))
    }
    fn researched(&mut self, player: i32, tech: i64) -> Option<bool> {
        assert_eq!(player, 1);
        self.log.push(Event::Check(tech));
        Some(self.researched)
    }
    fn research_node(&mut self, player: i32, tech: i64) {
        assert_eq!(player, 1);
        self.log.push(Event::Node(tech))
    }
    fn load_sound(&mut self, player: i32, id: i64) {
        assert_eq!(player, 1);
        self.log.push(Event::Sound(id))
    }
    fn load_effect(&mut self, player: i32, id: i64) {
        assert_eq!(player, 1);
        self.log.push(Event::Effect(id))
    }
    fn pulse_sight(&mut self, player: i32, unit: i64, radius: f32) {
        assert_eq!(player, 1);
        self.log.push(Event::Pulse(unit, radius))
    }
    fn mining_limit(&mut self, player: i32, value: i32) {
        assert_eq!(player, 1);
        self.log.push(Event::Mining(value))
    }
    fn camouflage(&mut self, player: i32) {
        assert_eq!(player, 1);
        self.log.push(Event::Camouflage)
    }
    fn allow_tech(&mut self, player: i32, tech: i64, allow: bool) {
        assert_eq!(player, 1);
        self.log.push(Event::Allow(tech, allow))
    }
}
fn apply_upgrade_level(h: &mut World, index: u32, unit_type: i64, value: f32, player: i32) {
    let changes = find_attribute(&rules(), index as i32).map(|a| a.applies.clone()).unwrap_or_default();
    let effect = with_tables(|tables| LevelEffect::resolve(tables, changes));
    apply_level(h, &effect, unit_type, value, player);
}

fn apply_power(h: &mut World, player: i32, id: i32) {
    let power = with_tables(|tables| tables.power(id).copied());
    apply_level(h, &LevelEffect::Power(power), 0, 0., player);
}

#[test]
fn each_eligible_class_researches_the_power_and_an_empty_row_suppresses_it() {
    let _fixture = CivFixture::empty();
    load_standard();
    let mut h = World::new();
    let level = make_upgrade(0, 38);
    assert!(UpgradePlan::prepare(level).apply(&mut h, 1));
    let mut expected = World::new();
    apply_upgrade_level(&mut expected, 38, 2, 0., 1);
    apply_upgrade_level(&mut expected, 38, 3, 0., 1);
    assert!(!expected.log.is_empty());
    assert_eq!(h.log, expected.log);
    h.log.clear();
    with_tables_mut(|t| t.powers[0].mID = 0);
    assert!(UpgradePlan::prepare(level).apply(&mut h, 1));
    assert!(h.log.is_empty());
}

#[test]
fn upgrade_targets_survive_set_replacement() {
    let _fixture = CivFixture::empty();
    load_standard();
    let upgrade = make_upgrade(0, 1);
    let targets = UpgradePlan::prepare(upgrade).targets.unwrap();
    crate::app::unit_sets::replace_records(&[]);
    assert_eq!(targets.unit_types, [2, 3]);
    assert_eq!(targets.value, 0.1);
    assert!(UpgradePlan::prepare(upgrade).targets.unwrap().unit_types.is_empty());
}

#[test]
fn an_upgrade_walks_its_category_set() {
    let _fixture = CivFixture::empty();
    load_standard();
    let mut w = World::new();
    // category 0 (set 5), level 1 (attack, 0.1): types 2 and 3, a share of the base (at least 1)
    assert!(UpgradePlan::prepare(make_upgrade(0, 1)).apply(&mut w, 1));
    assert_eq!(w.stats[2].up_attack, 11.0);
    assert_eq!(w.stats[3].up_attack, 11.0);
    assert_eq!(w.stats[1].up_attack, 10.0);
    // a category whose set is missing still answers true; an unknown category false
    assert!(UpgradePlan::prepare(make_upgrade(1, 1)).apply(&mut w, 1));
    assert!(!UpgradePlan::prepare(make_upgrade(7, 1)).apply(&mut w, 1));
    assert_eq!(w.stats[2].up_attack, 11.0);
}

#[test]
fn hit_points_scale_by_the_game_variant() {
    let _fixture = CivFixture::empty();
    load_standard();
    let mut w = World::new();
    assert!(UpgradePlan::prepare(make_upgrade(0, 2)).apply(&mut w, 1));
    assert_eq!(w.log, [Event::HitPoints(2, 1.5f32 * 0.2), Event::HitPoints(3, 1.5f32 * 0.2)]);
}

#[test]
fn range_takes_the_sight_off_around_it() {
    let _fixture = CivFixture::empty();
    let mut w = World::new();
    apply_upgrade_level(&mut w, 5, 2, 0.1, 1);
    assert_eq!(w.log, [Event::Sight(2, false), Event::Sight(2, true)]);
    // range: 0.5 + max(0.05, 1) (through SetRange); line of sight 8 + max(0.8, 1)
    assert_eq!(w.stats[2].up_range, 1.5);
    assert_eq!(w.stats[2].up_line_of_sight, 9.0);
}

#[test]
fn share_rules_per_stat() {
    let _fixture = CivFixture::empty();
    let mut w = World::new();
    apply_upgrade_level(&mut w, 3, 1, 0.25, 1); // reload: 1000 - (long)(250.5)
    assert_eq!(w.stats[1].up_reload_time, 750);
    apply_upgrade_level(&mut w, 4, 1, 0.25, 1); // armor: + max((long)(base * 0.25 + 0.5), 1)
    assert_eq!(w.stats[1].up_armor, [2.0, 3.0, 4.0, 5.0, 6.0, 1.0]);
    apply_upgrade_level(&mut w, 6, 1, 0.5, 1); // speed: 2 * 0.5 + 2
    assert_eq!(w.stats[1].up_max_velocity, 3.0);
    apply_upgrade_level(&mut w, 7, 1, 0.1, 1); // flight time: + max((long)0.8, 1)
    assert_eq!(w.stats[1].up_flight_time, 4);
    apply_upgrade_level(&mut w, 8, 1, 0.5, 1); // area effect: + 2 * 0.5
    assert_eq!(w.stats[1].up_area_effect, 3.0);
    apply_upgrade_level(&mut w, 9, 1, 0.1, 1); // gather slots 5 and 4, not the naval citizens
    assert_eq!(w.stats[1].up_gather_times, [100, 200, 300, 400, 450, 540, 700]);
    w.stats[1].class_category = 22;
    apply_upgrade_level(&mut w, 9, 1, 0.1, 1);
    assert_eq!(w.stats[1].up_gather_times, [100, 200, 300, 400, 450, 540, 700]);
    apply_upgrade_level(&mut w, 17, 1, 0.1, 1); // fishing: only the naval citizens
    assert_eq!(w.stats[1].up_gather_times[4], 400);
    apply_upgrade_level(&mut w, 15, 1, 0.2, 1); // build time: x (1 - 0.2)
    assert_eq!(w.stats[1].up_build_time_scale, 0.8);
    apply_upgrade_level(&mut w, 16, 1, 0.5, 1); // conversion: x 0.5
    assert_eq!(w.conversion, 0.5);
    apply_upgrade_level(&mut w, 18, 1, 0.1, 1); // repair: + max((long)1.2, 1)
    assert_eq!(w.stats[1].up_repair_rate, 8);
    w.log.clear();
    apply_upgrade_level(&mut w, 19, 1, 0.1, 1); // area effect scale: + max(0.4, 1), then the area effects
    assert_eq!(w.stats[1].up_area_effect_scale, 5.0);
    assert_eq!(w.log, [Event::AreaEffects]);
    apply_upgrade_level(&mut w, 20, 1, 0.5, 1); // high ground: + 0.5
    assert_eq!(w.high_ground, 0.75);
    w.log.clear();
    apply_upgrade_level(&mut w, 21, 1, 0.1, 1); // population: + (long)(75 * 0.1 + 0.5)
    assert_eq!(w.share_bonus, 18);
    assert_eq!(w.log, [Event::Population, Event::Population, Event::ReadBonus, Event::SetBonus(18), Event::Population]);
    apply_upgrade_level(&mut w, 23, 1, 0.25, 1); // cost: x (1 - 0.25)
    assert_eq!(w.stats[1].up_cost_scale, 0.75);
    apply_upgrade_level(&mut w, 1, 1, 0.01, 1); // attack: a share below 1 adds 1
    assert_eq!(w.stats[1].up_attack, 11.0);
    w.stats[1].class_attack = 0;
    apply_upgrade_level(&mut w, 1, 1, 0.5, 1); // no base attack: nothing
    assert_eq!(w.stats[1].up_attack, 11.0);
    w.log.clear();
    apply_upgrade_level(&mut w, 22, 1, 0.5, 1); // no attribute at level 22
    assert!(w.log.is_empty());
}

#[test]
fn modes_add_and_multiply() {
    assert_eq!(mode_f32(2.0, K_MODE_ADD, 0.5), 2.5);
    assert_eq!(mode_f32(2.0, K_MODE_MULTIPLY, 0.5), 3.0);
    assert_eq!(mode_long(10, K_MODE_ADD, 2.4), 12);
    assert_eq!(mode_long(10, K_MODE_ADD, -2.6), 7);
    assert_eq!(mode_long(10, K_MODE_MULTIPLY, 0.25), 13);
    assert_eq!(to_long(f32::NAN), i32::MIN);
    assert_eq!(to_long(-1.9), -1);
}

const K_MODE_ADD: i32 = ee_data::generated::rules_gen::K_CIV_MODE_ADD;
const K_MODE_MULTIPLY: i32 = ee_data::generated::rules_gen::K_CIV_MODE_MULTIPLY;

#[test]
fn a_power_level_applies_only_its_power() {
    let _fixture = CivFixture::empty();
    load_standard();
    let mut w = World::new();
    // flaming arrows (0x26): its technology, then each upgrade whose tech is researched
    apply_upgrade_level(&mut w, 38, 2, 1.0, 1);
    assert_eq!(
        w.log,
        [
            Event::Research(7038),
            Event::Check(3060),
            Event::Node(3059),
            Event::Check(5080),
            Event::Node(5081),
            Event::Check(6080),
            Event::Node(6078)
        ]
    );
    w.log.clear();
    w.researched = false;
    apply_power(&mut w, 1, 0x26);
    assert_eq!(w.log.len(), 4);
    // exploration: a pulse of the power's amount per unit type; advanced mining: its limit; camouflage
    w.log.clear();
    apply_power(&mut w, 1, 0x2c);
    assert_eq!(w.log[1..], [Event::Pulse(35, 12.5), Event::Pulse(41, 12.5)]);
    w.log.clear();
    apply_power(&mut w, 1, 0x2f);
    assert_eq!(w.log[1], Event::Mining(4));
    w.log.clear();
    apply_power(&mut w, 1, 0x31);
    assert_eq!(w.log[1], Event::Camouflage);
    // expansionism: disallow, then allow
    w.log.clear();
    apply_power(&mut w, 1, 0x3a);
    assert_eq!(w.log[1..], [Event::Allow(1028, false), Event::Allow(1025, true)]);
    // a power without a rule: only its technology; an unknown power: nothing
    w.log.clear();
    apply_power(&mut w, 1, 0x27 + 3);
    assert_eq!(w.log[0], Event::Research(7042));
    w.log.clear();
    apply_power(&mut w, 1, 0x70);
    assert!(w.log.is_empty());
}

// ------------------------------------------------------------------------------------------------ the files

fn legacy_file(name: &[u8], ids: &[u32]) -> Vec<u8> {
    let mut out = (name.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(name);
    out.extend_from_slice(&(ids.len() as u32).to_le_bytes());
    for id in ids {
        out.extend_from_slice(&id.to_le_bytes());
    }
    out
}

#[test]
fn a_legacy_file_reads_its_name_and_ids() {
    let _fixture = CivFixture::empty();
    with_tables(|t| {
        let f = read_file(t, &legacy_file(b"Rome\0junk", &[(1 << 6) | 2, 38]), b"Rome.civ");
        assert_eq!(
            f,
            CivFile { result: 0, name: Some(b"Rome".to_vec()), upgrades: vec![(1 << 16) | 2, 38], error: None }
        );
        let f = read_file(t, &legacy_file(b"", &[]), b"x.civ");
        assert_eq!(f.name, Some(Vec::new()));
        // short: the ids read so far, the read's error
        let mut b = legacy_file(b"Ab", &[1, 2]);
        b.truncate(b.len() - 2);
        let f = read_file(t, &b, b"x.civ");
        assert_eq!((f.result, f.upgrades.clone()), (CIV_END_OF_FILE, vec![1]));
        // a name longer than the file: not set, and the count is read where the name was
        let f = read_file(t, &[9, 0, 0, 0, 1, 0, 0, 0], b"x.civ");
        assert_eq!((f.result, f.name, f.upgrades), (CIV_END_OF_FILE, None, vec![]));
        let f = read_file(t, &[20, 0, 0, 0, 1, 0, 0, 0, 0x45, 0, 0, 0, 0, 0, 0, 0], b"x.civ");
        assert_eq!((f.result, f.name, f.upgrades), (0, None, vec![(1 << 16) | 5]));
        assert_eq!(read_file(t, &[], b"x.civ").result, CIV_END_OF_FILE);
    });
}

#[test]
fn a_keyed_file_reads_its_keys_until_one_is_not_an_upgrade() {
    let _fixture = CivFixture::empty();
    load_standard();
    with_tables_mut(|t| t.ids[0] = b"vanilla".to_vec());
    with_tables(|t| {
        let text = b"eedata: civilization\nname: Sparta\nupgrades:\n  - vanilla.attack\n  - vanilla.armor\n";
        let f = read_file(t, text, b"Sparta.civ");
        assert_eq!(f, CivFile { result: 0, name: Some(b"Sparta".to_vec()), upgrades: vec![1, 4], error: None });
        let text = b"# mine\nname: Sparta\nupgrades:\n  - vanilla.attack\n  - vanilla.nothing\n  - vanilla.armor\n";
        let f = read_file(t, text, b"Sparta.civ");
        assert_eq!(f.result, CIV_FAILED);
        assert_eq!(f.upgrades, vec![1]);
        assert_eq!(f.name, Some(b"Sparta".to_vec()));
        assert_eq!(
            f.error.unwrap(),
            b"Sparta.civ line 5: 'vanilla.nothing' is not an upgrade (<dbcivilization id>.<civbuilder attribute id>)"
                .to_vec()
        );
        let f = read_file(t, b"# just a list\n- a\n- b\n", b"L.civ");
        assert_eq!((f.result, f.name, f.error), (CIV_FAILED, None, Some(b"L.civ: not a civilization".to_vec())));
        assert!(!is_keyed(b"#abc") && is_keyed(b"#abcde") && !is_keyed(b"eedat\0"));
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Load(bool),
    State,
    Name(i32),
    Reset,
    Buy(u32),
    Finish,
    CanBuy,
    Purchased,
    AcceptsCustom,
    Afford,
    Grant(i32),
    Refuse,
}

/// A test file host: its name and upgrades, its loads' results, the steps logged.
struct Files {
    name: Vec<u8>,
    upgrades: Vec<u32>,
    loads: Vec<(i64, Vec<u32>)>,
    log: Vec<Step>,
    flags: [bool; 4],
}

impl CivFileHost for Files {
    fn load(&mut self, user: bool) -> i32 {
        self.log.push(Step::Load(user));
        let (result, ids) = self.loads.remove(0);
        self.upgrades.extend(ids);
        result as i32
    }
    fn state(&mut self) -> CivFileState {
        self.log.push(Step::State);
        CivFileState {
            text: self.name.clone(),
            characters: self.name.len() as u32 - 1,
            upgrades: self.upgrades.clone(),
        }
    }
    fn localize_name(&mut self, id: i32) {
        self.log.push(Step::Name(id))
    }
    fn reset(&mut self) {
        self.log.push(Step::Reset)
    }
    fn buy_free(&mut self, u: u32) {
        self.log.push(Step::Buy(u))
    }
    fn finish(&mut self) {
        self.log.push(Step::Finish)
    }
}

impl UpgradeRequest for Files {
    fn can_buy(&mut self) -> bool {
        self.log.push(Step::CanBuy);
        self.flags[0]
    }
    fn purchased(&mut self) -> bool {
        self.log.push(Step::Purchased);
        self.flags[1]
    }
    fn accepts_custom(&mut self) -> bool {
        self.log.push(Step::AcceptsCustom);
        self.flags[2]
    }
    fn details(&self) -> (&[u8], u32, &[u32]) {
        (&self.name, self.name.len() as u32 - 1, &self.upgrades)
    }
    fn can_afford_all(&mut self) -> bool {
        self.log.push(Step::Afford);
        self.flags[3]
    }
    fn grant(&mut self, id: i32) {
        self.log.push(Step::Grant(id))
    }
    fn refuse(&mut self) {
        self.log.push(Step::Refuse)
    }
}

fn files(loads: Vec<(i64, Vec<u32>)>) -> Files {
    Files { name: b"Ab\0".to_vec(), upgrades: Vec::new(), loads, log: Vec::new(), flags: [false, false, false, true] }
}

#[test]
fn a_file_applied_buys_its_upgrades_at_no_cost() {
    let _fixture = CivFixture::empty();
    let civs = [EeTechCivEntry {
        mIndex: 1,
        mFileName: name("Rome"),
        mChecksum: 2 + 65 + 98 + 3 + 4,
        mNameID: 44,
        ..Default::default()
    }];
    with_tables_mut(|t| t.load_premade(&bytes_of(&civs)));
    let tables = catalog();
    // the game's file: the premade name's string, then the reset and the buys
    let mut h = files(vec![(0, vec![3, 4])]);
    assert_eq!(apply_file(&mut h, b"Rome", &tables), 0);
    assert_eq!(
        h.log,
        vec![
            Step::Load(false),
            Step::State,
            Step::Name(44),
            Step::Reset,
            Step::State,
            Step::Buy(3),
            Step::Buy(4),
            Step::Finish
        ]
    );
    // the user's file after the game's failed (what the first load read is kept)
    let mut h = files(vec![(5, vec![9]), (0, vec![3])]);
    assert_eq!(apply_file(&mut h, b"Mine", &tables), 0);
    assert_eq!(h.log[1], Step::Load(true));
    assert!(h.log.ends_with(&[Step::Buy(9), Step::Buy(3), Step::Finish]));
    // neither: nothing changes
    let mut h = files(vec![(5, vec![]), (6, vec![])]);
    assert_eq!(apply_file(&mut h, b"None", &tables), 6);
    assert_eq!(h.log.len(), 2);
    // a game file that is not premade: no string
    let mut h = files(vec![(0, vec![])]);
    apply_file(&mut h, b"Other", &tables);
    assert!(!h.log.iter().any(|l| matches!(l, Step::Name(_))));
}

#[test]
fn a_request_is_granted_only_when_allowed_valid_and_affordable() {
    let _fixture = CivFixture::empty();
    let civs = [EeTechCivEntry {
        mIndex: 1,
        mFileName: name("Ab"),
        mChecksum: 1 + 65 + 98 + 7,
        mNameID: 55,
        ..Default::default()
    }];
    with_tables_mut(|t| t.load_premade(&bytes_of(&civs)));
    let grant = |flags: [bool; 4], upgrades: Vec<u32>| {
        let mut h = files(Vec::new());
        h.flags = flags;
        h.upgrades = upgrades;
        let granted = request_upgrades(&mut h);
        (granted, h.log.last().copied().unwrap())
    };
    // premade and matching: granted with its name id
    assert_eq!(grant([false, false, false, true], vec![7]), (true, Step::Grant(55)));
    // not matching
    assert_eq!(grant([false, false, false, true], vec![8]), (false, Step::Refuse));
    // any civilization: name id 0
    assert_eq!(grant([false, false, true, true], vec![8]), (true, Step::Grant(0)));
    // one purchase and done already
    assert_eq!(grant([true, true, true, true], vec![8]), (false, Step::Refuse));
    assert_eq!(grant([true, false, true, true], vec![8]), (true, Step::Grant(0)));
    // not affordable
    assert_eq!(grant([false, false, true, false], vec![8]), (false, Step::Refuse));
}
