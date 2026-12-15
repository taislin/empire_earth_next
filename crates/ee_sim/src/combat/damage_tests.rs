use super::*;
use crate::combat::query_views::{Field, FixtureReads};
use crate::combat::reads::Link;
use crate::combat::reads::QueryHost;
use ee_base::math::types::{Ge3DLine, GeTransformation};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Factors,
    Elevation,
    Weapon,
    Immunity,
    Hit,
    React,
    Experience,
    Food,
    Damage,
    Area,
    EndHit,
}

const UNIT: u64 = 0x100;
const TARGET: u64 = 0x200;
const OTHER: u64 = 0x300;
const PLAYER: u64 = 0x9000;
const ENEMY: u64 = 0x9100;

/// A world of plain values: reads by (code, object), handles by (code, object), the C++'s damage part (to-hit 1,
/// the weapon factor 1, armour `armor`, minimum 1), each tile's unit list, every operation logged; a hit takes its
/// amount off the reads' hit points.
struct World {
    reads: BTreeMap<(Field, u64), u32>,
    handles: BTreeMap<(Link, u64), u64>,
    class: HitClass,
    armor: f32,
    elevation: f32,
    tiles: BTreeMap<(i32, i32), Vec<u64>>,
    effect: bool,
    log: Vec<(Event, u64, u64, i32)>,
    records: Vec<EeCombatDamageIn>,
    victims: Vec<u64>,
}

impl World {
    fn new() -> World {
        let mut w = World {
            reads: BTreeMap::new(),
            handles: BTreeMap::new(),
            class: HitClass::default(),
            armor: 2.0,
            elevation: 1.5,
            tiles: BTreeMap::new(),
            effect: false,
            log: Vec::new(),
            records: Vec::new(),
            victims: Vec::new(),
        };
        for (unit, player, id) in [(UNIT, PLAYER, 1), (TARGET, ENEMY, 2), (OTHER, ENEMY, 2)] {
            w.handles.insert((Link::Player, unit), player);
            w.handles.insert((Link::Complex, unit), unit);
            w.reads.insert((Field::PlayerId, player), id);
            w.reads.insert((Field::HitPoints, unit), 100);
        }
        // the attacker's player is at war with player 2
        w.reads.insert((Field::Enemy, PLAYER), 1);
        w.set_class(10.0, 0.0);
        w
    }
    fn set_class(&mut self, attack: f32, radius: f32) {
        self.class.attack = attack;
        self.class.radius = radius;
        self.class.dead_food_share = 0.25;
    }
    fn set(&mut self, code: Field, object: u64, value: u32) {
        self.reads.insert((code, object), value);
    }
    fn ops(&self) -> Vec<Event> {
        self.log.iter().map(|l| l.0).collect()
    }
}

impl FixtureReads for World {
    fn sample(&mut self, code: Field, object: EeCombatHandle, arg: i32) -> u32 {
        if code == Field::Enemy {
            // only the attacker's player's table: at war with every other id but its own
            return u32::from(object == PLAYER && arg != 1 && self.reads.get(&(code, object)) == Some(&1));
        }
        if code == Field::Targetable {
            return 1;
        }
        if code == Field::Armor {
            return self.armor.to_bits();
        }
        self.reads.get(&(code, object)).copied().unwrap_or(0)
    }
}
impl QueryHost for World {
    fn complex_unit(&mut self, object: u64) -> u64 {
        self.handles.get(&(Link::Complex, object)).copied().unwrap_or(0)
    }
    fn previous_part(&mut self, _object: u64) -> u64 {
        0
    }
    fn unit_owner(&mut self, object: u64) -> u64 {
        self.handles.get(&(Link::Owner, object)).copied().unwrap_or(0)
    }
    fn goal_target(&mut self, object: u64) -> u64 {
        self.handles.get(&(Link::GoalTarget, object)).copied().unwrap_or(0)
    }
    fn unit_player(&mut self, object: u64) -> u64 {
        self.handles.get(&(Link::Player, object)).copied().unwrap_or(0)
    }
    fn previous_on_tile(&mut self, _object: u64) -> u64 {
        0
    }
    fn next_on_tile(&mut self, _object: u64) -> u64 {
        0
    }
    fn attack_target(&mut self) -> u64 {
        0
    }
    fn active_goal_target(&mut self, object: u64) -> u64 {
        self.handles.get(&(Link::ActiveGoalTarget, object)).copied().unwrap_or(0)
    }
    fn mark_firing_high(&mut self, _object: u64) {}
    fn set_weapon_tag(&mut self, _object: u64, _tag: u32) {}
    fn ignore_target(&mut self, _object: u64) {}
    fn location(&mut self, _object: EeCombatHandle) -> GeTransformation {
        GeTransformation::IDENTITY
    }
    fn intersects(&mut self, _: EeCombatHandle, _: &Ge3DLine, _: bool, _: u32, _: f32) -> bool {
        false
    }
    fn footprint_tile(&mut self, _object: EeCombatHandle) -> (i32, i32) {
        (0, 0)
    }
}

impl WorldHost for World {
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        self.tiles.get(&(x, y)).cloned().unwrap_or_default()
    }

    fn damage_inputs(&mut self, unit: u64, target: u64, factors: Option<(i32, i32)>, i: &mut EeCombatDamageIn) {
        self.log.push((Event::Factors, unit, target, i32::from(factors.is_some())));
        if factors.is_some() {
            i.attack_factor = 1.;
            i.weapon_factor = 1.;
        }
        i.minimum_damage = 1;
        i.fanatic_factor = 2.;
        i.elevation_step = 1.;
        i.ally_factor = 0.5;
        i.herd_ally_factor = 0.1;
        i.trample_damage = 5;
        i.trample_threshold = 1.;
    }
    fn elevation_factor(&mut self, unit: u64, target: u64) -> f32 {
        self.log.push((Event::Elevation, unit, target, 0));
        self.elevation
    }
    fn hit_class(&mut self, unit: u64) -> HitClass {
        self.log.push((Event::Weapon, unit, 0, 0));
        self.class
    }
    fn volcano_effect(&mut self, victim: u64) -> bool {
        self.log.push((Event::Immunity, victim, 0, 0));
        self.effect
    }
    fn take_hit(&mut self, victim: u64, source: u64, amount: i32) {
        self.log.push((Event::Hit, victim, source, amount));
        let hp = self.reads.entry((Field::HitPoints, victim)).or_default();
        *hp = (*hp as i32 - amount).max(0) as u32;
    }
    fn notify_damage(&mut self, victim: u64, source: u64, amount: i32) {
        self.log.push((Event::React, victim, source, amount));
    }
    fn occupant_complex(&mut self, unit: u64) -> u64 {
        unit
    }
    fn capture_hit(&mut self, unit: u64, target: u64) {
        self.log.push((Event::EndHit, unit, target, 0));
    }
    fn gain_experience(&mut self, unit: u64) {
        self.log.push((Event::Experience, unit, 0, 0));
    }
    fn set_food(&mut self, victim: u64, amount: i32) {
        self.log.push((Event::Food, victim, 0, amount));
    }
    fn capture_damage(
        &mut self,
        unit: EeCombatHandle,
        target: EeCombatHandle,
        input: &EeCombatDamageIn,
        _output: &EeCombatDamageOut,
    ) {
        self.log.push((Event::Damage, unit, target, 0));
        self.records.push(*input);
    }
    fn capture_area(
        &mut self,
        unit: EeCombatHandle,
        target: EeCombatHandle,
        victims: &[u64],
        _tile: [i32; 2],
        _radius: f32,
        _friendly: bool,
    ) {
        self.log.push((Event::Area, unit, target, 0));
        self.victims = victims.to_vec();
    }
}

fn direct(attack: f32) -> EeCombatDamageCall {
    EeCombatDamageCall { form: DAMAGE_DIRECT, attack, ammo: 3, weapon: 1, friendly_factor: 0.0, amount: 0 }
}

// ---- ComputeDamage

#[test]
fn the_damage_record_takes_the_cpps_part_then_the_players_and_the_elevation() {
    let mut w = World::new();
    // (10 - 2) x 1.5 = 12
    assert_eq!(compute_damage(&mut w, UNIT, TARGET, &direct(10.0)), Some(12));
    let i = w.records[0];
    assert_eq!((i.form, i.attack, i.attack_factor, i.armor, i.elevation), (DAMAGE_DIRECT, 10.0, 1.0, 2.0, 1.5));
    assert_eq!((i.same_player, i.allied, i.herd, i.fanatic), (0, 0, 0, 0));
    assert_eq!(w.ops(), vec![Event::Factors, Event::Elevation, Event::Damage]);
    // the ammunition and the weapon to the C++, the elevation of the target's complex unit
    assert_eq!(w.log[0].2, TARGET);
    assert_eq!(w.log[1].2, TARGET);
}

#[test]
fn a_direct_hit_without_attack_reads_no_elevation_and_does_nothing() {
    let mut w = World::new();
    assert_eq!(compute_damage(&mut w, UNIT, TARGET, &direct(0.0)), None);
    assert_eq!((w.records[0].attack_factor, w.records[0].elevation), (0.0, 1.0));
    assert_eq!(w.ops(), vec![Event::Factors, Event::Damage]);
}

#[test]
fn a_cloaked_owner_makes_a_fanatic_hit_and_an_ally_takes_a_share() {
    let mut w = World::new();
    w.handles.insert((Link::Owner, UNIT), OTHER);
    w.set(Field::CloakTimer, OTHER, 500);
    compute_damage(&mut w, UNIT, TARGET, &direct(10.0));
    assert_eq!(w.records[0].fanatic, 1);
    // splash is never fanatic
    let splash = EeCombatDamageCall { form: DAMAGE_SPLASH, ..direct(10.0) };
    compute_damage(&mut w, UNIT, TARGET, &splash);
    assert_eq!(w.records[1].fanatic, 0);
    // the own player's unit
    w.handles.insert((Link::Player, TARGET), PLAYER);
    w.set(Field::Herd, UNIT, 1);
    compute_damage(&mut w, UNIT, TARGET, &direct(10.0));
    assert_eq!((w.records[2].same_player, w.records[2].allied, w.records[2].herd), (1, 1, 1));
}

#[test]
fn the_trample_reads_no_elevation() {
    let mut w = World::new();
    let trample = EeCombatDamageCall { form: DAMAGE_TRAMPLE, ..direct(10.0) };
    assert_eq!(compute_damage(&mut w, UNIT, TARGET, &trample), Some(5));
    assert_eq!(w.records[0].elevation, 1.0);
    assert!(!w.ops().contains(&Event::Elevation));
}

// ---- ApplyHit

#[test]
fn a_hit_damages_the_target_and_its_class_reacts() {
    let mut w = World::new();
    apply_hit(&mut w, UNIT, TARGET);
    let ops = w.ops();
    assert_eq!(
        ops,
        vec![Event::Weapon, Event::Factors, Event::Elevation, Event::Damage, Event::Hit, Event::React, Event::EndHit,]
    );
    assert_eq!(w.log[4], (Event::Hit, TARGET, UNIT, 12));
    assert_eq!(w.log[5], (Event::React, TARGET, UNIT, 12));
    // a class with a shot effect: no reaction
    let mut w = World::new();
    w.class.shot_effect = true;
    apply_hit(&mut w, UNIT, TARGET);
    assert!(!w.ops().contains(&Event::React));
    // no target: only the capture
    let mut w = World::new();
    apply_hit(&mut w, UNIT, 0);
    assert_eq!(w.ops(), vec![Event::Weapon, Event::EndHit]);
}

#[test]
fn the_volcano_projectile_only_plays_the_targets_effect() {
    let mut w = World::new();
    w.set(Field::UnitType, UNIT, TYPE_VOLCANO_PROJECTILE);
    w.effect = true;
    apply_hit(&mut w, UNIT, TARGET);
    assert_eq!(w.ops(), vec![Event::Immunity, Event::EndHit]);
    // without the effect it hits as any shot
    w.effect = false;
    w.log.clear();
    apply_hit(&mut w, UNIT, TARGET);
    assert!(w.ops().contains(&Event::Hit));
}

#[test]
fn a_kill_counts_and_a_hunted_animal_keeps_a_share_of_its_food() {
    let mut w = World::new();
    w.set(Field::HitPoints, TARGET, 5);
    w.set(Field::Category, TARGET, CATEGORY_LAND);
    w.set(Field::ResourceType, TARGET, RESOURCE_FOOD);
    w.set(Field::ResourceAmount, TARGET, 150);
    apply_hit(&mut w, UNIT, TARGET);
    let ops = w.ops();
    assert_eq!(&ops[ops.len() - 3..], &[Event::Experience, Event::Food, Event::EndHit]);
    // lrintf(150 x 0.25 = 37.5) = 38 (to even)
    assert_eq!(w.log[w.log.len() - 2], (Event::Food, TARGET, 0, 38));
    // a citizen's kill leaves the food whole; a unit already dead before the hit too
    for (category, before) in [(CATEGORY_LAND_CITIZEN, 5), (0, 0)] {
        let mut w = World::new();
        w.class.category = category;
        w.set(Field::HitPoints, TARGET, before);
        w.set(Field::Category, TARGET, CATEGORY_LAND);
        w.set(Field::ResourceType, TARGET, RESOURCE_FOOD);
        w.set(Field::ResourceAmount, TARGET, 150);
        apply_hit(&mut w, UNIT, TARGET);
        assert!(!w.ops().contains(&Event::Food));
    }
}

// ---- ApplyAreaDamage

#[test]
fn the_splash_hits_each_unit_around_once_and_rounds_the_food_up() {
    let mut w = World::new();
    w.set_class(10.0, 1.0);
    w.class.splash_category = 3;
    w.set(Field::TileX, UNIT, 4);
    w.set(Field::TileY, UNIT, 4);
    // the target (counted as hit), another unit twice (two tiles), the attacker's own unit (no friendly factor)
    const OWN: u64 = 0x400;
    w.handles.insert((Link::Player, OWN), PLAYER);
    w.tiles.insert((4, 4), vec![TARGET, OTHER, OWN]);
    w.tiles.insert((5, 4), vec![OTHER]);
    w.set(Field::HitPoints, OTHER, 5);
    w.set(Field::Category, OTHER, CATEGORY_LAND);
    w.set(Field::ResourceType, OTHER, RESOURCE_FOOD);
    w.set(Field::ResourceAmount, OTHER, 150);
    apply_hit(&mut w, UNIT, TARGET);
    assert_eq!(w.victims, vec![OTHER]);
    let takes: Vec<_> = w.log.iter().filter(|l| l.0 == Event::Hit).map(|l| (l.1, l.3)).collect();
    // splash: (10 - 2) x 1.5 = 12 on the other unit, then the direct hit on the target
    assert_eq!(takes, vec![(OTHER, 12), (TARGET, 12)]);
    // UMCeil(37.5) = 38
    assert!(w.log.contains(&(Event::Food, OTHER, 0, 38)));
    let capture = w.log.iter().find(|l| l.0 == Event::Area).unwrap();
    assert_eq!((capture.1, capture.2), (UNIT, TARGET));
    // the splash's damage records come first, the target's last
    assert_eq!(w.records.iter().map(|r| r.form).collect::<Vec<_>>(), vec![DAMAGE_SPLASH, DAMAGE_DIRECT]);
}

#[test]
fn a_splash_with_a_friendly_factor_hits_the_own_units() {
    let mut w = World::new();
    w.set_class(10.0, 1.0);
    w.class.friendly_factor = 0.5;
    const OWN: u64 = 0x400;
    w.handles.insert((Link::Player, OWN), PLAYER);
    w.tiles.insert((0, 0), vec![OWN]);
    apply_hit(&mut w, UNIT, 0);
    assert_eq!(w.victims, vec![OWN]);
    assert_eq!(w.records[0].friendly_factor, 0.5);
    assert_eq!(w.records[0].same_player, 1);
}

#[test]
fn direct_and_splash_classes_diverge_only_for_the_special_weapon() {
    assert_eq!(hit_sources(3, 0, None), (3, 3));
    assert_eq!(hit_sources(3, 40, None), (40, 40));
    assert_eq!(hit_sources(3, 0, Some(50)), (50, 3));
    assert_eq!(hit_sources(3, 40, Some(50)), (50, 40));
}
