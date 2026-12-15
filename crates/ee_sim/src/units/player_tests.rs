use super::*;
use std::cell::RefCell;
use std::rc::Rc;

type NodeRow = (i32, bool, i64, i32, i32, i32, bool, bool, Vec<i32>, [i32; 7]);
type ClassRow = (i64, i32, i64, i32, bool, bool, bool);
type UpgradeRow = (i64, [i32; 13], [i32; 13], i32, bool);

/// A player's world: tech nodes by id (their node data and costs by resource), unit classes, upgrades (level, cost
/// per improvement), the resources the takes and adds change, and the calls made.
#[derive(Default)]
struct World {
    /// id -> (makes unit, unit class, cost resource, required statistic, required value, available, researched,
    /// unit classes, costs [7])
    nodes: Vec<NodeRow>,
    /// type -> (tech, weight, population, teleporter, hero, improvements)
    classes: Vec<ClassRow>,
    /// type -> (level per improvement, cost per improvement, total cost, can upgrade)
    upgrades: Vec<UpgradeRow>,
    scale: i32,
    metallurgy: bool,
    iron_after_gold_debit: Option<i32>,
    extra: i32,
    limit: i32,
    heroes: i32,
    scenario: bool,
    local: bool,
    points_max: i32,
    max_level: i32,
    step: f32,
    factor: f32,
    saved: Rc<RefCell<EeUnitsPlayerSaved>>,
    log: Vec<String>,
}

impl World {
    fn node_at(&self, ptr: u64) -> &NodeRow {
        &self.nodes[ptr as usize - 1]
    }
    fn upgrade(&self, t: i64) -> Option<&UpgradeRow> {
        self.upgrades.iter().find(|u| u.0 == t)
    }
}

impl PlayerHost for World {
    fn population_limit(&mut self) -> i32 {
        self.limit
    }
    fn extra_population(&mut self, _: i64) -> i32 {
        self.extra
    }
    fn hero_count(&mut self, _: bool, _: bool) -> i32 {
        self.heroes
    }
    fn can_afford(&mut self, _: u64, _: i32, _: i32) -> bool {
        self.log.push("can afford".into());
        true
    }

    fn local(&self) -> bool {
        self.local
    }
    fn class(&mut self, t: i64) -> Option<Class> {
        let c = self.classes.iter().find(|c| c.0 == t)?;
        Some(Class {
            handle: t as u64,
            tech: c.1,
            weight: c.2,
            population: c.3,
            teleporter: c.4,
            hero: c.5,
            improvements: c.6,
        })
    }
    fn improvement(&mut self, t: u32, i: i32) -> Option<Improvement> {
        let u = self.upgrade(t.into())?;
        Some(Improvement {
            can_upgrade: u.4,
            cost: u.2[i as usize],
            total: u.3,
            level: u.1[i as usize],
            max_level: self.max_level,
            points_max: self.points_max,
            step: if i == 12 { 0. } else { self.step },
            factor: self.factor,
        })
    }
    fn level(&mut self, t: u32, i: i32) -> Option<i32> {
        Some(self.upgrade(t.into())?.1[i as usize])
    }
    fn queued_cost(&mut self, t: u32, i: i32) -> i32 {
        self.upgrade(t.into()).map_or(0, |u| u.2[i as usize])
    }
    fn pay_upgrade(&mut self, t: u32, i: i32) {
        self.log.push(format!("pay improvement {t} {i}"));
    }
    fn improvement_time(&mut self, _: u32, second: bool) -> i32 {
        if second {
            2000
        } else {
            1000
        }
    }

    fn refresh_group(&mut self) {
        self.log.push("jit".into());
    }
    fn is_scenario_game(&self) -> bool {
        self.scenario
    }

    fn node(&mut self, tech: i32) -> u64 {
        self.nodes.iter().position(|n| n.0 == tech).map_or(0, |p| p as u64 + 1)
    }
    fn node_info(&mut self, node: u64) -> Node {
        let n = self.node_at(node);
        Node {
            makes_unit: n.1,
            unit_class: n.2,
            cost_resource: n.3,
            required_statistic: n.4,
            required_value: n.5,
            kind: 0,
            unit_classes: n.8.len() as i64,
            researched: n.7,
        }
    }
    fn available(&mut self, node: u64) -> bool {
        self.node_at(node).6
    }
    fn node_class(&mut self, node: u64, index: usize) -> i32 {
        self.node_at(node).8[index]
    }
    fn cost(&mut self, node: u64, resource: i32, _: i32) -> i32 {
        self.log.push(format!("cost {} {}", self.node_at(node).0, resource));
        self.node_at(node).9[resource as usize]
    }
    fn scale_cost(&mut self, cost: i32) -> i32 {
        cost * self.scale
    }
    fn civ_power(&mut self, power: i32) -> bool {
        assert_eq!(power, crate::tech_consts::EECivPowerID::kCivPowerMetallurgy as i32);
        self.metallurgy
    }
    fn take(&mut self, resource: i32, amount: i32) {
        self.saved.borrow_mut().mResourceCaps[resource as usize] -= amount;
        if resource == GOLD {
            if let Some(iron) = self.iron_after_gold_debit.take() {
                self.saved.borrow_mut().mResourceCaps[IRON as usize] = iron;
            }
        }
        self.log.push(format!("take {resource} {amount}"));
    }
    fn add(&mut self, resource: i32, amount: i32) {
        self.saved.borrow_mut().mResourceCaps[resource as usize] += amount;
        self.log.push(format!("add {resource} {amount}"));
    }
    fn lower_stat(&mut self, series: i32, value: i32) {
        self.log.push(format!("lower {series} {value}"));
    }
}

struct Run {
    w: World,
    fields: Box<EeUnitsPlayerFields>,
    stats: Box<EeUnitsPlayerStats>,
}

impl Run {
    fn new(w: World) -> Self {
        let mut fields = Box::new(EeUnitsPlayerFields::default());
        reset_fields(&mut fields, 3, 5);
        Run { w, fields, stats: Box::default() }
    }
    fn caps(&mut self, caps: [i32; 7]) -> &mut Self {
        self.w.saved.borrow_mut().mResourceCaps = caps;
        self
    }
    fn p<R>(&mut self, body: impl FnOnce(&mut Player<World>) -> R) -> R {
        let saved = Rc::clone(&self.w.saved);
        let fields = Rc::new(RefCell::new(std::mem::take(&mut *self.fields)));
        let res = body(&mut Player {
            h: &mut self.w,
            backing: PlayerBacking::Test { saved, fields: Rc::clone(&fields), stats: Some(&self.stats) },
        });
        *self.fields = fields.take();
        res
    }
}

fn node(id: i32, costs: [i32; 7]) -> NodeRow {
    (id, false, 0, 0, 0, 0, true, false, vec![], costs)
}

#[test]
fn reset_sets_the_members_and_leaves_the_queue() {
    let mut f = EeUnitsPlayerFields { mNumHeroes: 9, mDamageFrom: [4; 17], mInstantBuild: true, ..Default::default() };
    f.mQueued.map.insert(7, (1.5, vec![2]));
    reset_fields(&mut f, 7, 8);
    assert_eq!((f.mConversionFactor, f.mTributeFee, f.mHeroLimit, f.mNumHeroes), (1.0, 0.4, 1, 0));
    assert_eq!((f.mMaxStartingCitizens, f.mMiningLimit, f.mHackUnitClass), (7, 8, 0xffff_ffff));
    assert_eq!(f.mDamageFrom, [0; 17]);
    assert!(!f.mInstantBuild && f.mQueued.map.contains_key(&7));
}

#[test]
fn the_scaled_cost_adds_its_epsilon_and_truncates_and_metallurgy_pools_iron_and_gold() {
    let mut r = Run::new(World { nodes: vec![node(1000, [0, 0, 10, 0, 0, 50, 50])], scale: 1, ..Default::default() });
    r.caps([0, 0, 15, 0, 0, 30, 80]);
    // food 10 * 1.5 = 15 (+ 0.0001: 15); gold 75 > 30
    assert!(!r.p(|p| p.can_afford_scaled(1, 0, 1.5, 1)));
    // the costs asked in order, stopping at the gold
    assert_eq!(r.w.log, ["cost 1000 2", "cost 1000 3", "cost 1000 4", "cost 1000 5"]);
    r.w.metallurgy = true;
    r.w.log.clear();
    // gold short: iron 75 and gold 75 against 30 + 80 = 110 < 150, still short
    assert!(!r.p(|p| p.can_afford_scaled(1, 0, 1.5, 1)));
    assert_eq!(r.w.log[4..], ["cost 1000 6", "cost 1000 5"]);
    r.caps([0, 0, 15, 0, 0, 30, 130]);
    assert!(r.p(|p| p.can_afford_scaled(1, 0, 1.5, 1)));
    // a count multiplies each scaled cost
    assert!(!r.p(|p| p.can_afford_scaled(1, 0, 1.0, 2)));
    assert_eq!(trunc_long(f32::NAN), i32::MIN);
    assert_eq!(trunc_long(-2.9), -2);
}

#[test]
fn a_single_resource_needs_the_required_statistic() {
    let mut n = node(1001, [0, 0, 40, 40, 0, 0, 0]);
    n.3 = 2;
    n.4 = 0x18;
    n.5 = 3;
    let mut r = Run::new(World { nodes: vec![n], scale: 1, ..Default::default() });
    r.caps([0, 0, 50, 0, 0, 0, 0]);
    // food covers its 40, but the statistic is 0 < 3
    assert!(!r.p(|p| p.can_afford_single(1, 0, 1)));
    r.stats.set(0x18, 3, 1, 0);
    assert!(r.p(|p| p.can_afford_single(1, 0, 1)));
    // CanAfford: all resources (wood 40 > 0) fail, the single one holds
    assert!(r.p(|p| p.can_afford(1, 0, 1)));
    // no required value: never
    r.w.nodes[0].5 = 0;
    assert!(!r.p(|p| p.can_afford_single(1, 0, 1)));
}

#[test]
fn pay_takes_the_single_resource_and_lowers_the_statistic() {
    let mut n = node(1001, [0, 0, 40, 40, 0, 0, 0]);
    n.3 = 2;
    n.4 = 0x18;
    n.5 = 3;
    let mut r = Run::new(World { nodes: vec![n], scale: 1, ..Default::default() });
    r.caps([0, 0, 50, 0, 0, 0, 0]);
    r.stats.set(0x18, 3, 1, 0);
    r.p(|p| p.pay(1, 0, 0.5));
    assert_eq!(r.w.saved.borrow().mResourceCaps[2], 30);
    assert!(r.w.log.contains(&"lower 24 3".to_string()));
}

#[test]
fn pay_takes_every_resource_or_nothing_past_a_short_one_and_metallurgy_covers_gold_with_iron() {
    let mut r = Run::new(World { nodes: vec![node(1002, [0, 0, 10, 20, 0, 30, 0])], scale: 1, ..Default::default() });
    r.caps([0, 0, 100, 100, 0, 100, 100]);
    r.p(|p| p.pay(1, 0, 1.0));
    assert_eq!(r.w.saved.borrow().mResourceCaps, [0, 0, 90, 80, 0, 70, 100]);
    // gold short (30 > 20): with metallurgy, gold 20 and iron 10
    r.caps([0, 0, 100, 100, 0, 20, 100]);
    r.w.metallurgy = true;
    r.p(|p| p.pay(1, 0, 1.0));
    assert_eq!(r.w.saved.borrow().mResourceCaps, [0, 0, 90, 80, 0, 0, 90]);
    // wood short: nothing taken
    r.caps([0, 0, 100, 10, 0, 100, 100]);
    r.p(|p| p.pay(1, 0, 1.0));
    assert_eq!(r.w.saved.borrow().mResourceCaps, [0, 0, 100, 10, 0, 100, 100]);
}

#[test]
fn can_produce_checks_population_teleporter_heroes_cost_and_a_producer() {
    let mut n = node(1003, [0; 7]);
    n.1 = true;
    n.2 = 40;
    n.8 = vec![1];
    let mut r = Run::new(World {
        nodes: vec![n],
        classes: vec![(40, 1003, 1, 2, false, true, false)],
        scale: 1,
        limit: 10,
        heroes: 1,
        ..Default::default()
    });
    r.w.saved.borrow_mut().mPopulationCount = 9;
    // 2 + 9 > 0 + 10, and 9 == 10 - 1 but 11 > 10: over the limit
    let mut reason = None;
    assert!(!r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut reason)));
    assert_eq!(reason.take(), Some(Rejection::Population));
    r.w.extra = 1;
    // the hero limit (1 hero of 1)
    r.w.log.clear();
    assert!(!r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut reason)));
    assert_eq!(reason.take(), Some(Rejection::HeroLimit));
    // no wonder mode: no hero test; the cost asked through the virtual CanAfford
    r.w.log.clear();
    assert!(r.p(|p| p.can_produce(1003, 0, 1, true, 0, &mut reason)));
    assert_eq!(r.w.log, ["can afford"]);
    // a scenario game ignores the hero limit
    r.w.scenario = true;
    assert!(r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut None)));
    r.w.scenario = false;
    assert!(!r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut None)));
    // the teleporter: one
    r.w.classes[0].4 = true;
    r.fields.mNumTeleporters = 1;
    assert!(!r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut None)));
    // an unavailable node or one without a unit class: no
    r.w.nodes[0].6 = false;
    assert!(!r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut None)));
    r.w.nodes[0].6 = true;
    r.w.nodes[0].1 = false;
    r.w.nodes[0].8.clear();
    assert!(!r.p(|p| p.can_produce(1003, 0, 1, false, 3, &mut None)));
}

fn improving() -> Run {
    let mut levels = [0; 13];
    levels[3] = 1;
    let mut costs = [0; 13];
    costs[3] = 2;
    costs[4] = 3;
    Run::new(World {
        nodes: vec![node(1004, [0, 0, 100, 0, 0, 0, 0])],
        classes: vec![(40, 1004, 1, 1, false, false, true)],
        upgrades: vec![(40, levels, costs, 1, true)],
        scale: 1,
        points_max: 10,
        max_level: 3,
        step: 0.5,
        factor: 0.5,
        ..Default::default()
    })
}

#[test]
fn the_level_counts_the_queue_and_can_buy_counts_its_points_and_cost() {
    let mut r = improving();
    r.fields.mQueued.map.insert(40, (0.0, vec![3, 4, 3]));
    assert_eq!(r.p(|p| p.level(40, 3)), 3);
    assert_eq!(r.p(|p| p.count_queued(40, 3)), 1);
    assert_eq!(r.p(|p| p.level(41, 3)), -1);
    // points: 2 (its own) + 1 + 2 + 3 + 2 = 10 > 10 is false: 10 <= 10; the level 3 <= 3; the cost 100 * 3 * 0.5
    r.caps([0, 0, 149, 0, 0, 0, 0]);
    let mut reason = None;
    assert!(!r.p(|p| p.can_buy(40, 3, &mut reason)));
    assert_eq!(reason.take(), Some(Rejection::Construction));
    r.caps([0, 0, 150, 0, 0, 0, 0]);
    assert!(r.p(|p| p.can_buy(40, 3, &mut reason)));
    // one more queued: 12 points, the maximum
    r.fields.mQueued.map.get_mut(&40).unwrap().1.push(3);
    assert!(!r.p(|p| p.can_buy(40, 3, &mut reason)));
    assert_eq!(reason.take(), Some(Rejection::Improvements));
    assert!(r.p(|p| p.is_improvement_maxed(40, 3)));
    // CanImprove ignores the queue; improvement 12 has no step
    assert!(r.p(|p| p.can_improve(40, 3)));
    assert!(!r.p(|p| p.can_improve(40, 12)));
}

#[test]
fn queue_pays_unless_paid_and_remove_refunds_and_stops_the_running_one() {
    let mut r = improving();
    r.caps([0, 0, 1000, 0, 0, 0, 0]);
    r.p(|p| p.queue_improvement(40, 3, false, false));
    r.p(|p| p.queue_improvement(40, 4, true, true));
    assert_eq!(r.fields.mQueued.map[&40].1, vec![4, 3]);
    assert_eq!(r.w.log.iter().filter(|l| l.starts_with("pay improvement")).count(), 1);
    r.fields.mQueued.map.get_mut(&40).unwrap().0 = 5.0;
    // not the running one: 4 is running, so 4 is not found past it
    r.p(|p| p.remove_queued(40, 4, true));
    assert_eq!(r.fields.mQueued.map[&40].1, vec![4, 3]);
    r.w.log.clear();
    r.p(|p| p.remove_queued(40, 4, false));
    assert_eq!(r.fields.mQueued.map[&40], (0.0, vec![3]));
    // the refund at the level after the removal: improvement 4's is 0 (none queued now), so nothing
    assert_eq!(r.w.log.iter().filter(|l| l.starts_with("add 2")).collect::<Vec<_>>(), ["add 2 0"]);
    r.p(|p| p.remove_queued(40, 3, false));
    assert!(r.fields.mQueued.map.is_empty());
}

#[test]
fn advance_starts_the_first_improvement_for_its_level_and_reports_an_empty_queue() {
    let mut r = improving();
    r.w.local = true;
    r.fields.mQueued.map.insert(40, (0.0, vec![3]));
    assert!(!r.p(|p| p.advance(40)));
    // its level is 1: the first time
    assert_eq!(r.fields.mQueued.map[&40].0, 1000.0);
    assert_eq!(r.w.log, ["jit"]);
    r.fields.mInstantBuild = true;
    r.p(|p| p.advance(40));
    assert_eq!(r.fields.mQueued.map[&40].0, 1.0);
    r.fields.mQueued.map.get_mut(&40).unwrap().1.clear();
    assert!(r.p(|p| p.advance(40)));
    assert!(!r.p(|p| p.advance(99)));
}

#[test]
fn the_requeue_keeps_what_can_be_bought() {
    let mut r = improving();
    r.caps([0, 0, 1000, 0, 0, 0, 0]);
    r.fields.mQueued.map.insert(40, (7.0, vec![3, 3, 3]));
    r.fields.mQueued.map.insert(41, (0.0, vec![3]));
    r.w.max_level = 2;
    r.p(|p| p.requeue());
    // 40: the level may reach 2 (1 + 1 queued, then 2 <= 2), a third asks at 3 > 2; 41 has no class: erased
    assert_eq!(r.fields.mQueued.map.len(), 1);
    assert_eq!(r.fields.mQueued.map[&40], (7.0, vec![3, 3]));
    assert!(!r.w.log.iter().any(|l| l.starts_with("pay improvement")));
}

#[test]
fn pay_and_refund_improvement_at_the_queued_level() {
    let mut r = improving();
    r.caps([0, 0, 30, 0, 0, 0, 0]);
    // level 1 * 0.5: food 50; short: no cover outside gold and iron, so nothing taken for food
    r.p(|p| p.pay_improvement(40, 3));
    assert_eq!(r.w.saved.borrow().mResourceCaps[2], 30);
    r.caps([0, 0, 60, 0, 0, 0, 0]);
    r.p(|p| p.pay_improvement(40, 3));
    assert_eq!(r.w.saved.borrow().mResourceCaps[2], 10);
    r.p(|p| p.refund_improvement(40, 3, 0.5));
    assert_eq!(r.w.saved.borrow().mResourceCaps[2], 35);
}

#[test]
fn the_list_io_reads_into_the_last_value_and_writes_until_a_failure() {
    use crate::units::save_prim::{Primitive, WordFile};
    let mut words = WordFile { words: vec![2, 7, 9], at: 0 };
    let mut list = vec![1];
    assert_eq!(load_list(&mut list, &mut words), 0);
    assert_eq!(list, [1, 7, 9]);
    let mut short = WordFile { words: vec![3, 4], at: 0 };
    assert_eq!(load_list(&mut list, &mut short), 5);
    assert_eq!(list, [1, 7, 9, 4, 4, 4]);
    let mut out = WordFile::default();
    assert_eq!(save_list(&[4, 5], &mut out), 0);
    assert_eq!(out.words, [2, 4, 5]);
    struct Fails(usize);
    impl SaveIo for Fails {
        fn transfer(&mut self, field: Primitive<'_>) -> i32 {
            assert!(matches!(field, Primitive::WriteU32(_)));
            self.0 += 1;
            if self.0 == 2 {
                5
            } else {
                0
            }
        }
    }
    let mut fails = Fails(0);
    assert_eq!(save_list(&[4, 5], &mut fails), 5);
    assert_eq!(fails.0, 2);
}

#[test]
fn the_queue_ffi_erases_moves_and_reads() {
    let mut q = EeUnitsQueued::default();
    q.map.insert(3, (2.5, vec![9, 1]));
    assert_eq!(ee_units_queued_timer(&q, 3), 2.5);
    assert_eq!(ee_units_queued_timer(&q, 4), 0.0);
    assert_eq!(q.first_improvement(3), 9);
    assert_eq!(q.first_improvement(4), 0x10);
    q.move_improvements(3, 8);
    assert_eq!(q.map.keys().copied().collect::<Vec<_>>(), [8]);
    let d = ee_units_queued_digest(&q);
    q.erase(8);
    assert!(q.map.is_empty());
    assert_ne!(d, ee_units_queued_digest(&q));
}

#[test]
fn staged_handle_and_installed_slot_remain_distinct_during_reload() {
    let mut world = crate::World::new();
    let id = crate::ids::PlayerId::new(1).unwrap();
    let staged = world.register_unplaced_player(Box::new(crate::world::Player::new()));
    let slot = PlayerLookup::SlotOf(staged);
    let handle = PlayerLookup::Handle(staged);
    assert!(slot.get(&world).is_none());
    world.stage_player(id, staged as usize);
    assert!(slot.get_mut(&mut world).is_none());
    handle.get_mut(&mut world).unwrap().rts.mPlayerID = 7;
    assert!(slot.get(&world).is_none());
    assert_eq!(handle.get(&world).unwrap().raw_id(), 7);
    world.install_player_from_handle(id, staged);
    assert_eq!(slot.get(&world).unwrap().raw_id(), 7);
    slot.get_mut(&mut world).unwrap().rts.mPlayerID = 3;
    assert_eq!(handle.get(&world).unwrap().raw_id(), 3);
}

#[test]
fn equal_metals_debit_gold_first_and_refresh_iron_after_the_callback() {
    let mut run = Run::new(World { iron_after_gold_debit: Some(12), ..World::default() });
    run.caps([0, 0, 0, 0, 0, 20, 20]);
    run.p(|p| {
        let metals = p.saved_ref(Metals::read);
        p.take_gold_and_iron(30, metals);
    });
    assert_eq!(run.w.log, ["take 5 10", "take 6 12"]);
    assert_eq!(run.w.saved.borrow().mResourceCaps, [0, 0, 0, 0, 0, 10, 0]);
}
