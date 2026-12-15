use super::*;
use crate::units::player::Node;
use crate::units::player_stats::EeUnitsPlayerStats;

/// A player's world: its units by address (1..), their order, the tech nodes (id -> node kind, made class), the
/// classes that are heroes, the state bits, and every call but the reads.
#[derive(Default)]
struct World {
    units: Vec<EeUnitsPlayerUnit>,
    order: Vec<u64>,
    nodes: Vec<(i32, i32, i64)>,
    heroes: Vec<i64>,
    citizens: Vec<u32>,
    state: crate::units::player::PlayState,
    players: u32,
    me: u32,
    obsolete: bool,
    upgrades: Vec<i64>,
    set: Vec<i64>,
    queue: Vec<i32>,
    pending: Vec<i32>,
    log: Vec<String>,
    /// the upgrade's values before and after its level change, the complex units' flight time and power, the draws
    /// and the producers' answers
    upgrade: Option<[i32; 4]>,
    changed: Option<[i32; 4]>,
    values: (i32, i32),
    draws: Vec<f32>,
    produces: Vec<bool>,
}

impl UnitChanges for World {
    fn register(&mut self, unit: u64, keep: bool) {
        self.log.push(format!("register {unit} {keep}"));
    }
    fn activate(&mut self, unit: u64) {
        self.log.push(format!("activate {unit}"));
    }
    fn placed(&mut self, unit: u64) {
        self.log.push(format!("placed {unit}"));
    }
    fn reset_deaths(&mut self, unit: u64) {
        self.log.push(format!("reset_deaths {unit}"));
    }
    fn join_town(&mut self, unit: u64) {
        self.log.push(format!("join_town {unit}"));
    }
    fn join_herd(&mut self, unit: u64) {
        self.log.push(format!("join_herd {unit}"));
    }
    fn leave_town(&mut self, unit: u64) {
        self.log.push(format!("leave_town {unit}"));
    }
    fn leave_herd(&mut self, unit: u64) {
        self.log.push(format!("leave_herd {unit}"));
    }
    fn remove_site(&mut self, unit: u64) {
        self.log.push(format!("remove_site {unit}"));
    }
    fn lost(&mut self, unit: u64) {
        self.log.push(format!("lost {unit}"));
    }
    fn pulse(&mut self, unit: u64) {
        self.log.push(format!("pulse {unit}"));
    }
    fn wall(&mut self, unit: u64, remove: bool) {
        self.log.push(format!("wall {unit} {remove}"));
    }
    fn recompute(&mut self) {
        self.log.push("recompute".into());
    }
    fn remove_tree(&mut self, unit: u64) {
        self.log.push(format!("remove_tree {unit}"));
    }
    fn camouflage(&mut self, on: bool) {
        self.log.push(format!("camouflage {on}"));
    }
    fn register_wonder(&mut self, unit: u64) {
        self.log.push(format!("register_wonder {unit}"));
    }
    fn clear_footprint(&mut self, unit: u64) {
        self.log.push(format!("clear_footprint {unit}"));
    }
    fn wonder(&mut self, unit: u64, add: bool) {
        self.log.push(format!("wonder {unit} {add}"));
    }
    fn heal_set(&mut self, index: Option<u32>) {
        self.log.push(format!("heal_set {index:?}"));
    }
    fn rescale(&mut self, unit: u64, old: i32, target: Capacity) {
        let (key, value) = match target {
            Capacity::Flight(_) => ("flight", self.values.0),
            Capacity::Power(_) => ("power", self.values.1),
        };
        self.log.push(format!("{key} {unit} {}", target.scale(value, old)));
    }
    fn hit_points(&mut self, unit: u64, value: i32) {
        self.log.push(format!("hit_points {unit} {value}"));
    }
}
impl PlayerHost for World {
    fn changes(&mut self) -> &mut dyn UnitChanges {
        self
    }
    fn next_unit(&mut self, previous: u64) -> u64 {
        let index = if previous == 0 { 0 } else { self.order.iter().position(|&u| u == previous).map_or(0, |i| i + 1) };
        self.order.get(index).copied().unwrap_or(0)
    }
    fn next_complex(&mut self, previous: u64) -> u64 {
        let mut unit = self.next_unit(previous);
        while unit != 0 && self.units[unit as usize - 1].complex == 0 {
            unit = self.next_unit(unit)
        }
        unit
    }
    fn player_count(&mut self) -> u32 {
        self.players
    }
    fn player_id(&mut self) -> u32 {
        self.me
    }
    fn player_at(&mut self, index: u32) -> u64 {
        100 + u64::from(index)
    }
    fn queue_tech(&mut self, _: u64, i: usize) -> i32 {
        self.queue[i]
    }
    fn pending_population(&mut self) -> i32 {
        self.pending.iter().copied().fold(0, i32::wrapping_add)
    }
    fn set_contains(&mut self, _: i32, t: u32) -> bool {
        self.set.contains(&i64::from(t))
    }
    fn container_category(&mut self, u: u64) -> i32 {
        if u == 99 {
            CATEGORY_FORTRESS
        } else {
            0
        }
    }
    fn node(&mut self, tech: i32) -> u64 {
        self.nodes.iter().position(|n| n.0 == tech).map_or(0, |p| p as u64 + 1)
    }
    fn node_info(&mut self, node: u64) -> Node {
        let n = self.nodes[node as usize - 1];
        Node::for_test(n.1, n.2)
    }
    fn availability_flag(&mut self, _: u64) -> bool {
        false
    }
    fn citizen_contains(&mut self, unit_type: u32) -> bool {
        self.citizens.contains(&unit_type)
    }
    fn obsolete(&mut self, _: i64) -> bool {
        self.obsolete
    }
    fn civ_power(&mut self, _: i32) -> bool {
        false
    }
    fn allow(&mut self, tech: i64, on: bool) {
        self.log.push(format!("allow {tech} {on}"));
    }
    fn set_available(&mut self, tech: i32, on: bool) {
        self.log.push(format!("available {tech} {on}"));
    }
    fn research(&mut self, tech: i32) {
        self.log.push(format!("research {tech}"));
    }
    fn local(&self) -> bool {
        true
    }
    fn request_sharing(&mut self, other: u64, add: bool) {
        self.log.push(format!("request {other} {add}"));
    }
    fn complex_sight(&mut self, u: u64, on: bool) {
        self.log.push(format!("sight {u} {on}"));
    }

    fn class(&mut self, t: i64) -> Option<crate::units::player::Class> {
        Some(crate::units::player::Class { hero: self.heroes.contains(&t), ..Default::default() })
    }
    fn upgrade_values(&mut self, _: i32) -> Option<[i32; 4]> {
        self.upgrade
    }
    fn upgrade_type(&mut self, slot: usize) -> Option<Option<u32>> {
        self.upgrades.get(slot).map(|&v| u32::try_from(v).ok())
    }
    fn unit_node(&mut self, u: u64) -> u64 {
        self.order.first().map_or(0, |_| {
            let tech = self.units[u as usize - 1].technology;
            self.nodes.iter().position(|n| n.0 == tech).map_or(0, |p| p as u64 + 1)
        })
    }
    fn produce(&mut self, source: u64, made: usize) -> bool {
        self.log.push(format!("produce {source} {made}"));
        self.produces.remove(0)
    }

    fn play_state(&mut self) -> crate::units::player::PlayState {
        self.state
    }
    fn refresh_group(&mut self) {
        self.log.push("jit".into());
    }
    fn foundation(&mut self, _: u64) -> bool {
        false
    }
    fn share_bonus(&mut self, remove: bool) {
        self.log.push(format!("share {remove}"));
    }
    fn wonder_factors(&mut self, _: i64) -> (f32, f32) {
        (0.5, 100.)
    }
    fn upgrade_hit_points(&mut self, i: usize, value: f32) {
        self.log.push(format!("hp {i} {value}"));
    }
    fn change_level(&mut self, kind: i32, improvement: i32, delta: i32) {
        self.log.push(format!("level {kind} {improvement} {delta}"));
        self.upgrade = self.changed;
    }

    fn unit_info(&mut self, unit: u64) -> EeUnitsPlayerUnit {
        self.units[unit as usize - 1]
    }
}

fn unit(unit_type: u32) -> EeUnitsPlayerUnit {
    EeUnitsPlayerUnit { complex: 0, unit_type, population: 1, hit_points: 10, ..Default::default() }
}

/// the unit at address `n` with itself as its complex unit
fn complex(n: u64, mut u: EeUnitsPlayerUnit) -> EeUnitsPlayerUnit {
    u.complex = n;
    u.first_part = true;
    u
}

struct Records {
    saved: Box<EeUnitsPlayerSaved>,
    fields: Box<EeUnitsPlayerFields>,
    stats: EeUnitsPlayerStats,
}

impl Records {
    fn new() -> Self {
        Records { saved: Box::default(), fields: Box::default(), stats: EeUnitsPlayerStats::default() }
    }
    fn run<R>(&mut self, w: &mut World, body: impl FnOnce(&mut Player<World>) -> R) -> R {
        let saved = std::rc::Rc::new(std::cell::RefCell::new(std::mem::take(&mut *self.saved)));
        let fields = std::rc::Rc::new(std::cell::RefCell::new(std::mem::take(&mut *self.fields)));
        let mut p = Player {
            h: w,
            backing: crate::units::player::PlayerBacking::Test {
                saved: std::rc::Rc::clone(&saved),
                fields: std::rc::Rc::clone(&fields),
                stats: Some(&self.stats),
            },
        };
        let res = body(&mut p);
        *self.saved = saved.take();
        *self.fields = fields.take();
        res
    }
}

#[test]
fn add_unit_counts_population_vital_units_and_the_first_capitol() {
    let mut w = World { players: 3, citizens: vec![TYPE_CAPITOL], nodes: vec![(500, 0, 0)], ..Default::default() };
    let mut capitol = complex(1, unit(TYPE_CAPITOL));
    capitol.population = 0;
    capitol.technology = 500;
    capitol.land_building = true;
    capitol.built = true;
    let mut king = complex(2, unit(0x40));
    king.vital = true;
    king.population = 2;
    w.units = vec![capitol, king];
    let mut r = Records::new();
    r.run(&mut w, |p| {
        p.add_unit(1, false);
        p.add_unit(2, true);
    });
    assert_eq!(r.saved.mPopulationCount, 2);
    assert_eq!(r.saved.mEndOfGameCount, 1, "the king (not a land building) is vital");
    assert_eq!(r.saved.mNumCapitols, 1);
    assert_eq!(
        w.log[..9],
        [
            "register 1 false", // RTSPlayer::AddUnit
            "activate 1",       // activated (active class, first part, on the map)
            "available 500 true",
            "research 500",        // built: researched
            "available 500 false", // made unavailable again (it was)
            "placed 1",            // UnitPlaced
            "jit",                 // the first capitol: the JIT buttons
            "allow 1028 true",
            "allow 1025 false",
        ]
    );
    assert_eq!(w.log[9], "allow 1053 false");
    assert_eq!(w.log[10], "reset_deaths 1", "the dead units' statistic");
}

#[test]
fn add_unit_with_the_settlement_obsolete_allows_the_town_center() {
    let mut w = World { players: 3, citizens: vec![TYPE_CAPITOL], obsolete: true, ..Default::default() };
    w.units = vec![unit(TYPE_CAPITOL)];
    let mut r = Records::new();
    r.run(&mut w, |p| p.add_unit(1, false));
    let allows: Vec<&String> = w.log.iter().filter(|l| l.starts_with("allow ")).collect();
    assert_eq!(allows, ["allow 1025 true", "allow 1053 false"]);
    assert!(!w.log.iter().any(|l| l.starts_with("reset_deaths ")), "no complex unit: no statistic");
    // the shutdown skips it
    let mut w = World {
        players: 3,
        citizens: vec![TYPE_CAPITOL],
        state: crate::units::player::PlayState { shutdown: true, ..Default::default() },
        ..Default::default()
    };
    w.units = vec![unit(TYPE_CAPITOL)];
    r.run(&mut w, |p| p.add_unit(1, false));
    assert_eq!(r.saved.mNumCapitols, 2);
    assert!(!w.log.iter().any(|l| l.starts_with("allow ")));
}

#[test]
fn unit_placed_counts_heroes_and_teleporters_and_joins_the_town_and_herd() {
    let mut w = World {
        state: crate::units::player::PlayState { game_screen: true, ..Default::default() },
        ..Default::default()
    };
    let mut hero = complex(1, unit(0x50));
    hero.ai_kind = AI_KIND_HERO;
    let mut gate = complex(2, unit(TYPE_TELEPORTER));
    gate.category = CATEGORY_GATE;
    w.units = vec![hero, gate];
    let mut r = Records::new();
    r.run(&mut w, |p| {
        p.unit_placed(1);
        p.unit_placed(2);
    });
    assert_eq!((r.fields.mNumHeroes, r.fields.mNumTeleporters), (1, 1));
    assert_eq!(w.log, ["join_town 1", "join_herd 1", "join_town 2", "join_herd 2", "wall 2 false"]);
    // while loading nothing
    w.state.loading = true;
    w.log.clear();
    r.run(&mut w, |p| p.unit_placed(1));
    assert!(w.log.is_empty());
    assert_eq!(r.fields.mNumHeroes, 1);
}

#[test]
fn unit_taken_undoes_the_counts_and_the_last_capitol_allows_one_again() {
    let mut w = World {
        state: crate::units::player::PlayState { game_screen: true, interface: true, ..Default::default() },
        citizens: vec![TYPE_TOWN_CENTER],
        ..Default::default()
    };
    let mut center = complex(1, unit(TYPE_TOWN_CENTER));
    center.land_building = true;
    center.vital = true;
    center.built = true;
    center.blocks_tile = true;
    w.units = vec![center];
    let mut r = Records::new();
    r.saved.mPopulationCount = 5;
    r.saved.mEndOfGameCount = 1;
    r.saved.mNumVitalBuildings = 1;
    r.saved.mNumCapitols = 1;
    r.run(&mut w, |p| p.unit_taken(1, false));
    assert_eq!((r.saved.mPopulationCount, r.saved.mEndOfGameCount, r.saved.mNumVitalBuildings), (4, 0, 0));
    assert_eq!(r.saved.mNumCapitols, 0);
    assert_eq!(
        w.log,
        [
            "lost 1",           // the game log
            "camouflage false", // the last vital building: camouflage off
            "leave_town 1",     // out of its town
            "leave_herd 1",     // and its herd
            "jit",              // the last capitol: the JIT buttons
            "allow 1053 true",
            "allow 1028 false",
            "wall 1 true", // the walls
        ]
    );
}

#[test]
fn unit_taken_of_a_tree_removes_its_forest_tile_and_an_unbuilt_wall_its_site() {
    let mut w = World {
        state: crate::units::player::PlayState { game_screen: true, ..Default::default() },
        ..Default::default()
    };
    let mut tree = unit(0x60);
    tree.tree = true;
    tree.blocks_tile = true;
    tree.population = 0;
    let mut wall = complex(2, unit(0x61));
    wall.wall = true;
    wall.on_tile = true;
    wall.land_building = true;
    wall.population = 0;
    w.units = vec![tree, wall];
    let mut r = Records::new();
    r.run(&mut w, |p| {
        p.unit_taken(1, true);
        p.unit_taken(2, true);
    });
    assert_eq!(w.log, ["wall 1 true", "remove_tree 1", "leave_town 2", "leave_herd 2", "remove_site 2"]);
    // while the world clears, no town and no walls
    w.state.clearing = true;
    w.log.clear();
    r.run(&mut w, |p| p.unit_taken(1, true));
    assert!(w.log.is_empty());
}

#[test]
fn unit_completed_registers_the_wonder_before_camouflage_and_footprint() {
    let mut w = World {
        state: crate::units::player::PlayState { game_screen: true, ..Default::default() },
        players: 3,
        nodes: vec![(900, NODE_KIND_WONDER, 0)],
        ..Default::default()
    };
    let mut wonder = complex(1, unit(0x70));
    wonder.technology = 900;
    wonder.land_building = true;
    wonder.vital = true;
    w.units = vec![wonder];
    let mut r = Records::new();
    r.run(&mut w, |p| p.unit_completed(1));
    assert_eq!((r.saved.mEndOfGameCount, r.saved.mNumVitalBuildings), (1, 1));
    assert_eq!(w.log, ["register_wonder 1", "camouflage true", "clear_footprint 1", "join_town 1"]);
}

#[test]
fn recounts_walk_the_living_units() {
    let mut w = World { heroes: vec![0x90], nodes: vec![(700, 0, 0x90), (701, 0, 0x91)], ..Default::default() };
    let mut a = complex(1, unit(TYPE_TELEPORTER));
    a.current_research = 700;
    a.build_queue = 2;
    let mut b = complex(2, unit(0x30));
    b.container = 99;
    b.vital = true;
    b.land_building = true;
    b.built = true;
    let mut dead = complex(3, unit(0x31));
    dead.hit_points = 0;
    let plain = unit(0x32);
    w.units = vec![a, b, dead, plain];
    w.order = vec![1, 2, 3, 4];
    w.queue = vec![700, 701];
    let mut r = Records::new();
    r.run(&mut w, |p| {
        p.recount_population();
        p.recount_heroes_and_teleporters();
    });
    assert_eq!((r.saved.mPopulationCount, r.saved.mEndOfGameCount, r.saved.mNumVitalBuildings), (1, 1, 1));
    assert_eq!((r.fields.mNumHeroes, r.fields.mNumTeleporters, r.fields.mNumHeroesInProduction), (0, 1, 2));
    w.pending = vec![3, 4];
    let totals = r.run(&mut w, |p| {
        (p.total_population(false, false), p.total_population(true, false), p.total_population(true, true))
    });
    assert_eq!(totals, (1, 8, 9));
    r.fields.mNumHeroes = 2;
    assert_eq!(
        r.run(&mut w, |p| (p.num_heroes(true, false), p.num_heroes(true, true), p.num_heroes(false, false))),
        (2, 4, 0)
    );
}

#[test]
fn wonders_count_per_type_and_grant_their_power_once() {
    let mut w = World { players: 4, me: 1, ..Default::default() };
    let mut sight = complex(1, unit(0x80));
    sight.wonder_bonus = 5;
    let sight2 = complex(2, sight);
    w.units = vec![sight, sight2];
    let mut r = Records::new();
    r.saved.mEnemies[2] = 1;
    r.saved.mEnemies[3] = 0;
    r.run(&mut w, |p| {
        p.add_wonder(1, false);
        p.add_wonder(2, true);
    });
    assert_eq!(r.fields.mWonderState.powers, [5]);
    assert_eq!(r.fields.mWonderState.counts.get(&0x80), Some(&2));
    assert_eq!(w.log, ["wonder 1 true", "request 102 true"], "the listing, then the one enemy shares its sight");
    w.log.clear();
    r.run(&mut w, |p| {
        p.remove_wonder(1);
        p.remove_wonder(2);
    });
    assert!(r.fields.mWonderState.powers.is_empty());
    assert!(r.fields.mWonderState.counts.is_empty());
    assert_eq!(w.log, ["wonder 1 false", "wonder 2 false", "request 102 false"]);
}

#[test]
fn wonder_powers_set_their_members() {
    let mut w = World { upgrades: vec![5, -1, 6, 7], set: vec![5, 7], ..Default::default() };
    let mut u = complex(1, unit(0x81));
    w.units = vec![u];
    let mut r = Records::new();
    for bonus in 1..=6 {
        u.wonder_bonus = bonus;
        w.units[0] = u;
        r.run(&mut w, |p| p.add_wonder_power(1));
    }
    assert_eq!(r.fields.mWonderState.powers, [1, 2, 3, 4, 5, 6]);
    assert!(r.fields.mAreaConversion && r.fields.mHealsUnits);
    assert_eq!(r.saved.mHealTimer, EE_UNITS_PLAYER_HEAL_INTERVAL);
    assert_eq!(w.log, ["hp 0 150", "hp 3 150", "share true", "share false", "heal_set Some(0)"]);
    w.log.clear();
    for bonus in [2, 4, 6, 1] {
        u.wonder_bonus = bonus;
        w.units[0] = u;
        r.run(&mut w, |p| p.remove_wonder_power(1));
    }
    assert_eq!(r.fields.mWonderState.powers, [3, 5]);
    assert!(!r.fields.mAreaConversion && !r.fields.mHealsUnits);
    assert_eq!(w.log, ["hp 0 -150", "hp 3 -150", "share true", "share false", "heal_set None"]);
    // a power not held: nothing to take
    u.wonder_bonus = 1;
    w.units[0] = u;
    r.run(&mut w, |p| p.remove_wonder_power(1));
    assert_eq!(r.fields.mWonderState.powers, [3, 5]);
    assert_eq!(w.log, ["hp 0 -150", "hp 3 -150", "share true", "share false", "heal_set None"]);
}

fn view(holds: bool, enemies: &[(usize, u32)]) -> Option<ShareView> {
    let mut v = ShareView { holds, enemies: [1; 17] };
    for &(j, s) in enemies {
        v.enemies[j] = s;
    }
    Some(v)
}

#[test]
fn share_balance_follows_who_holds_the_power() {
    // 1 holds it with no enemy holding it; 2 (1's ally) holds none: an ally holds it
    let players = vec![None, view(true, &[(2, 0)]), view(false, &[(1, 0)]), view(false, &[]), None];
    assert_eq!(share_balance(&players, 1), 1);
    assert_eq!(share_balance(&players, 2), 1);
    assert_eq!(share_balance(&players, 3), -1, "only an enemy holds it");
    assert_eq!(share_balance(&players, 4), 0, "no player");
    // an enemy holds it too: none
    let players = vec![None, view(true, &[]), view(true, &[])];
    assert_eq!(share_balance(&players, 1), 0);
    // allies and enemies both: none, in either order
    let players = vec![None, view(false, &[(2, 0)]), view(true, &[]), view(true, &[])];
    assert_eq!(share_balance(&players, 1), 0);
    let players = vec![None, view(false, &[(3, 0)]), view(true, &[]), view(true, &[])];
    assert_eq!(share_balance(&players, 1), 0);
    // stance 2 (neutral) counts neither way
    let players = vec![None, view(false, &[(2, 2)]), view(true, &[])];
    assert_eq!(share_balance(&players, 1), 0);
}

#[test]
fn share_change_truncates_the_products() {
    assert_eq!(share_change(1, false, 0.1, 0.05, 75), 7);
    assert_eq!(share_change(-1, false, 0.1, 0.05, 75), -3);
    assert_eq!(share_change(1, true, 0.1, 0.05, 75), -7);
    assert_eq!(share_change(-1, true, 0.1, 0.05, 75), 3);
    assert_eq!(share_change(0, false, 0.1, 0.05, 75), 0);
}

#[test]
fn the_share_bonus_entry_changes_every_present_player() {
    let mut a = Records::new();
    let mut b = Records::new();
    a.fields.mWonderState.powers.push(4);
    a.saved.mEnemies[2] = 0;
    b.saved.mEnemies[1] = 0;
    a.fields.mShareBonus = 1;
    let mut players = [None, Some((&*a.saved, &mut *a.fields)), Some((&*b.saved, &mut *b.fields))];
    share_bonus_records(&mut players, false, 0.25, 0.5, 100);
    assert_eq!((a.fields.mShareBonus, b.fields.mShareBonus), (26, 25));
    let mut players = [None, Some((&*a.saved, &mut *a.fields)), Some((&*b.saved, &mut *b.fields))];
    share_bonus_records(&mut players, true, 0.25, 0.5, 100);
    assert_eq!((a.fields.mShareBonus, b.fields.mShareBonus), (1, 0));
    assert_eq!(ee_units_wonders_count(&a.fields.mWonderState, 4), 1);
}

#[test]
fn an_improvement_rescales_the_units_of_its_type() {
    let mut w =
        World { upgrade: Some([0, 0, 40, 100]), changed: Some([0, 0, 50, 120]), values: (0, 30), ..Default::default() };
    let mut a = complex(1, unit(0x90));
    a.hit_points = 50;
    a.built = true;
    let mut unbuilt = complex(2, unit(0x90));
    unbuilt.hit_points = 50;
    let other = complex(3, unit(0x91));
    w.units = vec![a, unbuilt, other];
    w.order = vec![1, 2, 3];
    let mut r = Records::new();
    r.run(&mut w, |p| p.apply_improvement(0x90, 9, false));
    // 50 / 100 * 120 = 60; the unbuilt unit keeps its hit points
    assert_eq!(w.log, ["level 144 9 1", "hit_points 1 60"]);
    // the power (a class that does not fly): 30 / 40 * 50 = 37.5, truncated
    w.log.clear();
    w.upgrade = Some([0, 0, 40, 100]);
    r.run(&mut w, |p| p.apply_improvement(0x90, 8, true));
    assert_eq!(w.log, ["level 144 8 -1", "power 1 37", "power 2 37"]);
    // A flying class rescales the remaining flight time and leaves power alone.
    w.log.clear();
    w.values = (8, 30);
    w.upgrade = Some([1, 12, 40, 100]);
    w.changed = Some([1, 20, 50, 120]);
    r.run(&mut w, |p| p.apply_improvement(0x90, 8, false));
    assert_eq!(w.log, ["level 144 8 1", "flight 1 13", "flight 2 13"]);
    // the sight: off before, on after; another improvement only changes the level
    w.log.clear();
    r.run(&mut w, |p| {
        p.apply_improvement(0x90, 11, false);
        p.apply_improvement(0x90, 3, false);
    });
    assert_eq!(
        w.log,
        ["sight 1 false", "sight 2 false", "level 144 11 1", "sight 1 true", "sight 2 true", "level 144 3 1"]
    );
    // no upgrade: nothing
    w.log.clear();
    w.upgrade = None;
    r.run(&mut w, |p| p.apply_improvement(0x90, 9, false));
    assert!(w.log.is_empty());
}

#[test]
fn the_slavery_power_makes_a_citizen_every_interval() {
    let mut w = World { draws: vec![0.7, 0.2], produces: vec![false, true], ..Default::default() };
    w.units = vec![unit(TYPE_TOWN_CENTER), unit(TYPE_CAPITOL)];
    w.order = vec![1, 2];
    let mut r = Records::new();
    r.saved.mFreeUnitInterval = 2;
    // without the power nothing counts
    r.run(&mut w, |p| p.update_free_unit_power());
    assert_eq!(r.saved.mFreeUnitCounter, 0);
    struct Slavery(World);
    impl PlayerHost for Slavery {
        fn next_unit(&mut self, previous: u64) -> u64 {
            self.0.next_unit(previous)
        }
        fn producer_draw(&mut self, unit: u64, producer: u32) -> Option<f32> {
            (self.0.unit_info(unit).unit_type == producer).then(|| self.0.draws.remove(0))
        }
        fn local(&self) -> bool {
            true
        }
        fn produce(&mut self, source: u64, made: usize) -> bool {
            self.0.produce(source, made)
        }

        fn play_slavery_sound(&mut self) {
            self.0.log.push("slavery".into());
        }
        fn unit_info(&mut self, unit: u64) -> EeUnitsPlayerUnit {
            self.0.unit_info(unit)
        }
        fn civ_power(&mut self, power: i32) -> bool {
            power == POWER_SLAVERY
        }
    }
    let mut h = Slavery(w);
    let saved = std::rc::Rc::new(std::cell::RefCell::new(std::mem::take(&mut *r.saved)));
    let fields = std::rc::Rc::new(std::cell::RefCell::new(std::mem::take(&mut *r.fields)));
    let mut p = Player {
        h: &mut h,
        backing: crate::units::player::PlayerBacking::Test {
            saved: std::rc::Rc::clone(&saved),
            fields: std::rc::Rc::clone(&fields),
            stats: Some(&r.stats),
        },
    };
    p.update_free_unit_power();
    p.update_free_unit_power();
    *r.saved = saved.take();
    *r.fields = fields.take();
    // the capitol first (a male citizen: refused), then the town center (a female one)
    assert_eq!(r.saved.mFreeUnitCounter, 0);
    assert_eq!(r.saved.mFreeUnitInterval, 3);
    assert_eq!(h.0.log, ["produce 2 32", "produce 1 480", "slavery"]);
    assert!(h.0.draws.is_empty(), "one draw per matching producer");
}

#[test]
fn staged_player_list_reads_one_link_at_a_time_in_its_own_world() {
    use crate::world::unit::Unit;
    let mut w = crate::World::new();
    let (first, head) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    let (last, tail) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    w.units_mut().get_mut(first).unwrap().rts.mNext = Some(last);
    let mut player = Box::new(crate::world::Player::new());
    player.objects.mFirstUnit = crate::units::player_objects::UnitPtrHandle::from_raw(head as usize);
    let player = w.register_unplaced_player(player);
    use super::super::player::PlayerQuery;
    let snapshot = |w: &crate::World| UnitList { source: Roster::Player(player), complex: false }.read(w, 0);
    assert_eq!(snapshot(&w), [head, tail]);
    assert_eq!(next_unit_in(&w, player, 0), Some(head));
    assert_eq!(next_unit_in(&w, player, head), Some(tail));
    assert_eq!(next_unit_in(&w, player, tail), Some(0));
    w.units_mut().remove(last);
    assert_eq!(next_unit_in(&w, player, head), Some(0));
    assert_eq!(next_unit_in(&w, player, tail), None);
    assert_eq!(snapshot(&w), [head]);
}

#[test]
fn next_bookkeeping_record_rereads_the_list_after_a_callback() {
    use crate::units::player_objects::UnitPtrHandle;
    use crate::world::unit::Unit;
    let mut w = crate::World::new();
    let mut insert = |hp| {
        let mut u = Box::new(Unit::new(true));
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.unit.mHitPoints = hp;
        w.units_mut().insert(u, true)
    };
    let (first, head) = insert(2);
    let (second, _) = insert(11);
    let (replacement, next) = insert(23);
    w.units_mut().get_mut(first).unwrap().rts.mNext = Some(second);
    let mut player = Box::new(crate::world::Player::new());
    player.objects.mFirstUnit = UnitPtrHandle::from_raw(head as usize);
    let player = w.register_unplaced_player(player);
    let next_unit_info_in =
        |w: &crate::World, player, previous| unit_record(w, UnitQuery::Next { player, previous }.resolve(w)?);
    let (taken, unit) = next_unit_info_in(&w, player, 0).unwrap();
    assert_eq!((taken, unit.hit_points), (head, 2));
    w.units_mut().get_mut(first).unwrap().rts.mNext = Some(replacement);
    let (taken, unit) = next_unit_info_in(&w, player, head).unwrap();
    assert_eq!((taken, unit.hit_points), (next, 23));
    assert_eq!(next_unit_info_in(&w, player, next), None);
    w.units_mut().remove(replacement);
    assert_eq!(next_unit_info_in(&w, player, head), None);
}

#[test]
fn arena_bucket_stops_at_count_and_stale_next_id() {
    use crate::world::unit::{Unit, Units};
    let mut units = Units::new();
    let (first_id, first) = units.insert(Box::new(Unit::new(true)), false);
    let (second_id, second) = units.insert(Box::new(Unit::new(true)), false);
    let head = units.get_mut(first_id).unwrap();
    head.rts.mNext = Some(second_id);
    head.rts.mUnitID = 7;
    units.get_mut(second_id).unwrap().rts.mUnitID = 135;
    assert_eq!(find_bucket_unit(&units, EeRtsUnitBucket { first: first as usize, count: 1 }, 135), 0);
    assert_eq!(find_bucket_unit(&units, EeRtsUnitBucket { first: first as usize, count: 2 }, 135), second as usize);
    units.remove(second_id).unwrap();
    let (replacement, _) = units.insert(Box::new(Unit::new(true)), false);
    units.get_mut(replacement).unwrap().rts.mUnitID = 135;
    assert_eq!(find_bucket_unit(&units, EeRtsUnitBucket { first: first as usize, count: 2 }, 135), 0);
}

#[test]
fn pending_entries_are_reloaded_after_each_add() {
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    use crate::world::game_hooks::with_world_mut;
    let mut pl = Box::new(crate::world::Player::new());
    let mut lists = Box::<EeUnitsPlayerLists>::default();
    lists[PlayerList::Pending] = vec![11, 12];
    pl.lists = Some(lists);
    let player = with_world_mut(|w| w.register_unplaced_player(pl));
    let mut seen = Vec::new();
    visit_pending(player, PendingPass::Add { release: false }, |_, unit| {
        seen.push(unit);
        if unit == 11 {
            crate::units::player::with_player_mut(player, |p| {
                p.lists.as_deref_mut().unwrap()[PlayerList::Pending].push(13)
            });
        }
    });
    assert_eq!(seen, [11, 12, 13]);
    with_world_mut(|w| assert_eq!(pending_unit(w, player, 3), None));
    with_world_mut(|w| {
        assert_eq!(UnitQuery::Pending { player, index: 2 }.resolve(w), Some(13));
        assert_eq!(UnitQuery::Pending { player, index: 3 }.resolve(w), None);
    });
    with_world_mut(|w| drop(w.take_player_by_addr(player as usize)));
}

#[test]
fn pending_groups_and_units_transition_together_but_callbacks_may_append() {
    use crate::units::player_lists::PlayerList;
    use crate::world::game_hooks::with_world_mut;
    use PendingPass::{Add, Release};
    let mut pl = Box::new(crate::world::Player::new());
    let groups = pl.group_lists.get_or_insert_with(Default::default);
    groups.pending.push(20);
    pl.lists = Some(Box::default());
    pl.lists.as_deref_mut().unwrap()[PlayerList::Pending].push(1);
    let player = with_world_mut(|w| w.register_unplaced_player(pl));
    let mut seen = Vec::new();
    let add = Add { release: true };
    visit_pending(player, add, |pass, u| {
        seen.push((pass, u));
        crate::units::player::with_player_mut(player, |p| {
            let groups = p.group_lists.as_ref().unwrap();
            assert_eq!(groups.running, [20]);
            assert_eq!(groups.pending.is_empty(), pass == Release);
            if pass == Release && u == 1 {
                p.lists.as_deref_mut().unwrap()[PlayerList::Pending].push(2);
            }
        });
    });
    assert_eq!(seen, [(add, 1), (Release, 1), (Release, 2)]);
    with_world_mut(|w| assert_eq!(pending_unit(w, player, 0), None));
    crate::units::player::with_player_mut(player, |p| p.group_lists.as_mut().unwrap().pending.push(21));
    visit_pending(player, add, |_, _| panic!("no units queued"));
    with_world_mut(|w| {
        let p = w.take_player_by_addr(player as usize).unwrap();
        let groups = p.group_lists.as_ref().unwrap();
        assert_eq!(groups.running, [20, 21]);
        assert!(groups.pending.is_empty());
    });
}

#[test]
fn kills_are_queued_once_unless_forced() {
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    let mut w = crate::World::new();
    let mut pl = Box::new(crate::world::Player::new());
    pl.lists = Some(Box::<EeUnitsPlayerLists>::default());
    let player = w.register_unplaced_player(pl);
    let (_, u) = w.units_mut().insert(Box::new(crate::world::unit::Unit::new(true)), false);
    for force in [false, false, true] {
        assert_eq!(queue_kill_in(&mut w, player, u, force), Some(()));
    }
    assert!(w.units().get_by_handle(u).unwrap().rts.mIsQueuedForDelete);
    assert_eq!(w.player_by_handle(player).unwrap().lists.as_deref().unwrap()[PlayerList::Killed], [u, u]);
}

#[test]
fn rts_checksum_writes_the_name_then_both_fixed_tags() {
    let mut p = crate::world::Player::new();
    p.rts.mPlayerID = 2;
    p.rts.mUnitCount = 2;
    p.rts.mNextUniqueID = 0x81;
    let mut out = ee_base::error::checksum::EeErrorChecksum::new(true);
    checksum(&p, &mut out);
    assert_eq!(out.entries.len(), 3);
    assert!(out.entries[0].description.starts_with(b"UWideString ("));
    assert_eq!(out.entries[1].description, b"RTSPlayer-HashChecksum");
    assert_eq!(out.entries[1].checksum, 0);
    assert_eq!(out.entries[2].description, b"RTSPlayer");
    assert_eq!(out.entries[2].checksum, 151);
}

#[test]
fn player_unit_uses_the_staged_owners_bucket_and_never_crosses_its_boundary() {
    use crate::world::unit::Unit;
    let mut w = crate::World::new();
    let [first, second, last] = [0x0200_007f, 0x0200_00ff, 0x0200_0080].map(|id| {
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mUnitID = id;
        w.units_mut().insert(unit, false)
    });
    w.units_mut().get_mut(first.0).unwrap().rts.mNext = Some(second.0);
    w.units_mut().get_mut(second.0).unwrap().rts.mNext = Some(last.0);
    w.units_mut().get_mut(last.0).unwrap().rts.mPrevious = Some(second.0);
    let mut p = Box::new(crate::world::Player::new());
    p.buckets[0x7f] = EeRtsUnitBucket { first: first.1 as usize, count: 2 };
    p.buckets[0] = EeRtsUnitBucket { first: last.1 as usize, count: 1 };
    let player = w.register_unplaced_player(p);
    let lookup = |id| UnitQuery::ById { player, id }.resolve(&w);
    assert_eq!(lookup(0x0200_00ff), Some(second.1));
    assert_eq!(lookup(0x0200_0080), Some(last.1));
    assert_eq!(lookup(0x0200_0001), Some(0));
    assert_eq!(player_unit_in(&w, player, 0x0200_00ff).unwrap().as_handle(), second.1);
    assert!(player_unit_in(&w, player, 0x0200_0001).is_none());
    assert_eq!(UnitQuery::Previous(last.1).resolve(&w), Some(second.1));
}

#[test]
fn pending_tile_uses_the_supplied_map_and_preserves_off_map_coordinates() {
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    use crate::world::{Map, Unit};
    let mut w = crate::World::new();
    let mut map = Box::new(Map::new(1.0));
    map.rts.mSize = 8;
    map.reserve_tiles(1);
    map.reset_grid(64);
    let (slot, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(4, 5, Some(slot));
    let staged = w.install_map(map);
    let active = w.install_map(Box::new(Map::new(1.0)));
    let (id, unit) = w.units_mut().insert(Box::new(Unit::new(false)), false);
    let mut pl = Box::new(crate::world::Player::new());
    let mut lists = Box::<EeUnitsPlayerLists>::default();
    lists[PlayerList::Pending].push(unit);
    pl.lists = Some(lists);
    let player = w.register_unplaced_player(pl);
    let mut check = |map, x, y| {
        let f = &mut w.units_mut().get_mut(id).unwrap().rts;
        f.mTileX = x;
        f.mTileY = y;
        let mut pending = PendingPlacements::new(player);
        assert_eq!(pending.next_in(&mut w, map), Some(PendingPlacement { unit, linked: false }));
        assert_eq!(pending.next_in(&mut w, map), None);
        let f = &w.units().get(id).unwrap().rts;
        (f.mTileX, f.mTileY, f.mTile)
    };
    assert_eq!(check(staged, 4, 5), (4, 5, Some(crate::ids::TilePos::new(4, 5))));
    assert_eq!(check(staged, -10000, 5), (-10000, 5, None));
    assert_eq!(check(staged, 4, -10000), (4, -10000, None));
    assert_eq!(check(staged, -3, 5), (-10000, -10000, None));
    assert_eq!(check(staged, 4, 4), (-10000, -10000, None));
    assert_eq!(check(active, 4, 5), (-10000, -10000, None));
    w.remove_map(staged);
    w.units_mut().get_mut(id).unwrap().rts.mTileX = 4;
    w.units_mut().get_mut(id).unwrap().rts.mTileY = 5;
    let mut pending = PendingPlacements::new(player);
    assert_eq!(pending.next_in(&mut w, staged).unwrap().unit, unit);
    assert!(pending.next_in(&mut w, staged).is_none());
    w.player_by_handle_mut(player).unwrap().lists.as_deref_mut().unwrap()[PlayerList::Pending].push(unit);
    w.units_mut().get_mut(id).unwrap().rts.mTileNode = crate::ids::TileNodeHandle::from_u64(5);
    assert_eq!(pending.next_in(&mut w, staged), Some(PendingPlacement { unit, linked: true }));
    assert_eq!(w.units().get(id).unwrap().rts.mTileX, -10000);
}

#[test]
fn pending_queue_pauses_before_effects_and_resumes_with_units_added_by_the_callback() {
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    use crate::world::Unit;
    let mut w = crate::World::new();
    let (_, a) = w.units_mut().insert(Box::new(Unit::new(false)), false);
    let (id, b) = w.units_mut().insert(Box::new(Unit::new(false)), false);
    w.units_mut().get_mut(id).unwrap().rts.mTileNode = crate::ids::TileNodeHandle::from_u64(5);
    let mut owner = Box::new(crate::world::Player::new());
    let mut lists = Box::<EeUnitsPlayerLists>::default();
    lists[PlayerList::Pending].extend([a, b]);
    owner.lists = Some(lists);
    let player = w.register_unplaced_player(owner);
    let mut pending = PendingPlacements::new(player);
    assert_eq!(pending.queue_in(&mut w, 0, true), Some(b));
    assert_eq!(w.active_lists.placements, [(a, 0)]);
    let (_, c) = w.units_mut().insert(Box::new(Unit::new(false)), false);
    w.player_by_handle_mut(player).unwrap().lists.as_deref_mut().unwrap()[PlayerList::Pending].push(c);
    super::super::placement::Change::Queue(0).apply_in(&mut w, b);
    assert_eq!(pending.queue_in(&mut w, 0, true), None);
    assert_eq!(w.active_lists.placements, [(a, 0), (b, 0), (c, 0)]);
    EditorPending { player, index: 3 }.queue_in(&mut w);
    assert_eq!(w.active_lists.placements.len(), 3);
    let mut loaded = PendingPlacements::new(player);
    assert_eq!(loaded.queue_in(&mut w, 0, false), None);
    assert_eq!(&w.active_lists.placements[3..], &[(a, 0), (b, 0), (c, 0)]);
    w.player_by_handle_mut(player).unwrap().lists.as_deref_mut().unwrap()[PlayerList::Pending][1] = c;
    EditorPending { player, index: 1 }.queue_in(&mut w);
    assert_eq!(&w.active_lists.placements[6..], &[(c, 0)]);
}

#[test]
fn population_reads_the_supplied_player_and_skips_noncomplex_units() {
    use super::super::player::PlayerQuery;
    use crate::units::player_objects::UnitPtrHandle;
    let mut w = crate::World::new();
    let class = crate::ids::ClassId::new(5);
    let mut cls = crate::world::unit_class::UnitClass::new();
    cls.fields.mWeight = 7;
    w.unit_classes_mut().insert(class, cls);
    let (first, head) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
    let (second, tail) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    w.units_mut().get_mut(first).unwrap().rts.mNext = Some(second);
    w.units_mut().get_mut(first).unwrap().rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
    let u = w.units_mut().get_mut(second).unwrap();
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.unit.mComplexUnit = Some(second);
    u.unit.mUnitClass = Some(class);
    u.unit.mHitPoints = 1;
    let mut p = Box::new(crate::world::Player::new());
    p.objects.mFirstUnit = UnitPtrHandle::from_raw(head as usize);
    p.objects.mLastUnit = UnitPtrHandle::from_raw(tail as usize);
    let player = w.register_unplaced_player(p);
    let mut observer = Box::new(crate::world::Player::new());
    observer.rts.mObserverMode = true;
    let observer = w.register_unplaced_player(observer);
    let roster = ActivePopulation(&[0, player, observer]);
    assert_eq!(roster.read(&w, 0), 1);
    w.player_by_handle_mut(observer).unwrap().saved.mGameResult = 1;
    assert_eq!(ActivePopulation(&[0, player, observer]).read(&w, 0), 2);
    assert_eq!(Population::scan(&w, player).units, 7);
    let mut gaia = Box::new(crate::world::Player::new());
    gaia.saved.mPopulationCount = 15;
    let gaia = w.register_unplaced_player(gaia);
    w.player_by_handle_mut(observer).unwrap().saved.mPopulationCount = 22;
    RecountRoster(&[player, 0, observer]).apply_in(&mut w);
    assert_eq!(w.player_by_handle(gaia).unwrap().saved.mPopulationCount, 15);
    assert_eq!(w.player_by_handle(player).unwrap().saved.mPopulationCount, 7);
    assert_eq!(w.player_by_handle(observer).unwrap().saved.mPopulationCount, 0);

    assert_eq!(TakePopulation { player, unit: tail }.apply_in(&mut w), Some(tail));
    assert_eq!(w.player_by_handle(player).unwrap().saved.mPopulationCount, 0);
    RecountRoster(&[player]).apply_in(&mut w);

    let fortress = crate::ids::ClassId::new(8);
    let mut cls = crate::world::unit_class::UnitClass::new();
    cls.fields.mCategory = CATEGORY_FORTRESS as _;
    w.unit_classes_mut().insert(fortress, cls);
    w.units_mut().get_mut(first).unwrap().unit.mUnitClass = Some(fortress);
    w.units_mut().get_mut(second).unwrap().complex.mContainer = Some(first);
    assert_eq!(Population::scan(&w, player).units, 0);
    RecountRoster(&[player]).apply_in(&mut w);
    assert_eq!(w.player_by_handle(player).unwrap().saved.mPopulationCount, 0);
    let mut lists = Box::<super::super::player_lists::EeUnitsPlayerLists>::default();
    lists[super::super::player_lists::PlayerList::Pending].push(tail);
    w.player_by_handle_mut(player).unwrap().lists = Some(lists);
    use super::super::player_views::TotalPopulation;
    let total = |w: &crate::World, pending, garrisoned| TotalPopulation { pending, garrisoned }.read(w, player);
    assert_eq!(total(&w, true, true), 7, "pending uses an installed slot only");
    w.install_player_from_handle(crate::ids::PlayerId::new(2).unwrap(), player);
    assert_eq!(total(&w, true, true), 14);
    assert_eq!(total(&w, true, false), 7);
    w.units_mut().get_mut(second).unwrap().complex.mContainer = None;
    w.units_mut().get_mut(second).unwrap().unit.mHitPoints = 0;
    assert_eq!(Population::scan(&w, player).units, 0);
}

#[test]
fn camera_projects_both_coordinates_and_resolves_tile_on_the_supplied_map() {
    use ee_base::math::types::Ge3DPoint;
    let mut w = crate::World::new();
    let mut map = Box::new(crate::world::Map::new(1.0));
    map.rts.mSize = 8;
    map.reserve_tiles(1);
    map.reset_grid(64);
    let (slot, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(4, 5, Some(slot));
    let map = w.install_map(map);
    let (id, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
    CameraPlacement { unit, map, point: Ge3DPoint { x: 4.5, y: 5.5, z: 0.0 } }.place(&mut w);
    let f = &w.units().get(id).unwrap().rts;
    assert_eq!((f.mTileX, f.mTileY, f.mTile), (4, 5, Some(crate::ids::TilePos::new(4, 5))));
    CameraPlacement { unit, map, point: Ge3DPoint { x: -2.5, y: 8.5, z: 0.0 } }.place(&mut w);
    let f = &w.units().get(id).unwrap().rts;
    assert_eq!((f.mTileX, f.mTileY, f.mTile), (-10000, -10000, None));
}

#[test]
fn hero_recount_uses_the_owners_tree_and_ignores_dead_producers() {
    use crate::units::player_objects::UnitPtrHandle;
    let mut w = crate::World::new();
    let mut class = crate::world::unit_class::UnitClass::new();
    class.fields.mAIKind = AI_KIND_HERO;
    class.fields.mUnitType = TYPE_TELEPORTER;
    let id = crate::ids::ClassId::new(5);
    w.unit_classes_mut().insert(id, class);
    let store = w.tech_mut();
    let tree = store.new_tree();
    let epoch = store.new_node(true);
    let data = store.new_data();
    let fields = &mut store.data_mut(data).unwrap().fields;
    fields.mID = 0;
    fields.mUnitClass = 5;
    store.fields_mut(epoch).mData = Some(data);
    store.tree_fields_mut(tree).epochs_mut().push(epoch);
    let (unit, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let u = w.units_mut().get_mut(unit).unwrap();
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.unit.mComplexUnit = Some(unit);
    u.unit.mUnitClass = Some(id);
    u.unit.mHitPoints = 1;
    u.complex.mCurrentResearch = 0;
    u.complex.mBuildQueue.push(Default::default());
    let mut p = Box::new(crate::world::Player::new());
    p.objects.mFirstUnit = UnitPtrHandle::from_raw(handle as usize);
    p.objects.mTechnologies = Some(tree);
    let player = w.register_unplaced_player(p);
    let recount = |w: &mut crate::World| {
        RecountHeroes(player).apply_in(w);
        let fields = &w.player_by_handle(player).unwrap().fields;
        (fields.mNumHeroes, fields.mNumHeroesInProduction, fields.mNumTeleporters)
    };
    assert_eq!(recount(&mut w), (1, 2, 1));
    w.player_by_handle_mut(player).unwrap().objects.mTechnologies = None;
    assert_eq!(recount(&mut w), (1, 0, 1));
    w.units_mut().get_mut(unit).unwrap().unit.mHitPoints = 0;
    assert_eq!(recount(&mut w), (0, 0, 0));
}

#[test]
fn deferred_owner_follows_staged_installed_and_removed_players() {
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    let mut world = crate::World::new();
    let slot = crate::ids::PlayerId::new(2).unwrap();
    let mut u = Box::new(crate::world::Unit::new(true));
    u.rts.mPlayer = Some(slot);
    let (_, handle) = world.units_mut().insert(u, false);
    let source = || Roster::OwnerOf(handle);
    let query = super::super::unit_queries::UnitQueries { unit: handle, class: 0 };

    assert_eq!(source().resolve(&world), 0);
    assert_eq!(queue_kill_in(&mut world, source(), handle, false), None);
    assert!(!world.units().get_by_handle(handle).unwrap().rts.mIsQueuedForDelete);
    let mut player = Box::new(crate::world::Player::new());
    player.rts.mPlayerID = 7;
    player.lists = Some(Box::<EeUnitsPlayerLists>::default());
    let staged = world.register_unplaced_player(player);
    world.stage_player(slot, staged as usize);
    assert_eq!(source().resolve(&world), staged);
    assert_eq!(query.resolve(&world).owner().unwrap().raw_id(), 7);
    assert_eq!(queue_kill_in(&mut world, source(), handle, false), Some(()));
    world.install_player_from_handle(slot, staged);
    assert_eq!(source().resolve(&world), staged);
    assert_eq!(queue_kill_in(&mut world, source(), handle, false), Some(()));
    assert_eq!(world.player(slot).unwrap().lists.as_deref().unwrap()[PlayerList::Killed], [handle]);
    world.take_player(slot);
    assert_eq!(source().resolve(&world), 0);
    assert!(query.resolve(&world).owner().is_none());
    assert_eq!(queue_kill_in(&mut world, source(), handle, true), None);
}
