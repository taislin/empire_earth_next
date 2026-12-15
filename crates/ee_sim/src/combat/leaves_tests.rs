const PLAYER: u64 = 0x100;
use super::*;
use crate::combat::query_views::{Field, FixtureReads};
use crate::combat::reads::Link;
use crate::combat::reads::QueryHost;
use crate::combat::world::Obstruction;
use ee_base::math::types::Ge3DLine;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Capture,
    OtherContinent,
    Line,
    PathStart,
    Tile([i32; 2]),
    Wall,
    Retarget(u64),
    Ring(i32),
    Map,
    Footprint,
    Seen(u64, [i32; 2], bool),
    Model,
    Height,
    Goal,
    Position,
}
use Event::*;
fn point([x, y, z]: [f32; 3]) -> Ge3DPoint {
    Ge3DPoint { x, y, z }
}
#[derive(Default)]
struct World {
    reads: HashMap<(Field, u64), u32>,
    handles: HashMap<(Link, u64), u64>,
    other_continent: bool,
    blocked: bool,
    on_map: bool,
    wall: bool,
    ring: bool,
    track: bool,
    seen: bool,
    footprint: usize,
    model: Option<[f32; 3]>,
    height: Option<f32>,
    goal: [f32; 3],
    hit: [f32; 3],
    locations: HashMap<u64, [f32; 3]>,
    path_start: [f32; 3],
    log: Vec<Event>,
    captures: Vec<(u32, Vec<u8>)>,
}

impl World {
    fn set(&mut self, code: Field, object: u64, value: u32) -> &mut Self {
        self.reads.insert((code, object), value);
        self
    }
    fn real(&mut self, code: Field, object: u64, value: f32) -> &mut Self {
        self.set(code, object, value.to_bits())
    }
}

impl FixtureReads for World {
    fn sample(&mut self, code: Field, object: EeCombatHandle, _arg: i32) -> u32 {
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
    fn location(&mut self, object: EeCombatHandle) -> GeTransformation {
        let mut t = GeTransformation::IDENTITY;
        let p = self.locations.get(&object).copied().unwrap_or_default();
        t.m[0][3] = p[0];
        t.m[1][3] = p[1];
        t.m[2][3] = p[2];
        t
    }
    fn intersects(&mut self, _: EeCombatHandle, _: &Ge3DLine, _: bool, _: u32, _: f32) -> bool {
        false
    }
    fn footprint_tile(&mut self, _object: EeCombatHandle) -> (i32, i32) {
        (0, 0)
    }
}

impl WorldHost for World {
    fn path_start(&mut self, _: u64) -> Ge3DPoint {
        self.log.push(PathStart);
        point(self.path_start)
    }
    fn has_tile(&mut self, at: [i32; 2]) -> bool {
        self.log.push(Tile(at));
        self.on_map
    }
    fn wall_spot(&mut self, _: u64, _: u64, _: &mut Ge3DPoint) -> bool {
        self.log.push(Wall);
        self.wall
    }
    fn retarget_nearby(&mut self, _: u64, target: u64) {
        self.log.push(Retarget(target))
    }
    fn firing_ring(&mut self, _: u64, _: u64, range: i32, _: &mut Ge3DPoint) -> bool {
        self.log.push(Ring(range));
        self.ring
    }
    fn tracked_viewer(&mut self, viewer: Option<u64>) -> Option<u64> {
        self.log.push(Map);
        self.track.then_some(viewer.unwrap_or(PLAYER))
    }
    fn footprint(&mut self, _: u64) -> Vec<[i32; 2]> {
        self.log.push(Footprint);
        vec![[0, 0]; self.footprint]
    }
    fn sees_tile(&mut self, player: u64, at: [i32; 2], explored: bool) -> bool {
        self.log.push(Seen(player, at, explored));
        self.seen
    }
    fn goal_location(&mut self, _: u64) -> Ge3DPoint {
        self.log.push(Goal);
        point(self.goal)
    }
    fn model_offset(&mut self, _: u64) -> Option<[f32; 3]> {
        self.log.push(Model);
        self.model
    }
    fn tile_height(&mut self, _: u64) -> Option<f32> {
        self.log.push(Height);
        self.height
    }
    fn hit_position(&mut self, _: u64) -> Ge3DPoint {
        self.log.push(Position);
        point(self.hit)
    }
    fn other_continent(&mut self, _: u64, _: u64) -> bool {
        self.log.push(OtherContinent);
        self.other_continent
    }
    fn obstruction(&mut self, _: u64, _: u64) -> Option<Obstruction> {
        self.log.push(Line);
        self.blocked.then_some(Obstruction::Unit(TARGET))
    }
    fn capture_bytes(&mut self, tag: u32, first: &[u8], second: &[u8]) {
        self.log.push(Capture);
        let mut bytes = Vec::with_capacity(first.len() + second.len());
        bytes.extend_from_slice(first);
        bytes.extend_from_slice(second);
        self.captures.push((tag, bytes));
    }
}

const UNIT: u64 = 0x10;
const TARGET: u64 = 0x20;

fn ranged() -> World {
    let mut w = World::default();
    w.real(Field::Range, UNIT, 5.0).real(Field::HitDistanceSquared, TARGET, 16.0);
    w
}

#[test]
fn in_range_to_hit_tests_range_continent_and_line_in_order() {
    // in range, same continent, a clear line: true; CBRH recorded before the continent test
    let mut w = ranged();
    assert!(in_range_to_hit(&mut w, UNIT, TARGET));
    assert_eq!(w.log, [Capture, OtherContinent, Line]);
    assert_eq!(w.captures[0].0, u32::from_le_bytes(*b"CBRH"));
    assert_eq!(w.captures[0].1.len(), std::mem::size_of::<EeCombatRangeIn>() + 4);
    assert_eq!(&w.captures[0].1[24..], &1i32.to_le_bytes());
    // out of range: nothing after the capture
    let mut w = ranged();
    w.real(Field::HitDistanceSquared, TARGET, 26.0);
    assert!(!in_range_to_hit(&mut w, UNIT, TARGET));
    assert_eq!(w.log, [Capture]);
    // a land building's half inner sphere comes off the distance
    w.set(Field::LandBuilding, TARGET, 1).real(Field::InnerSphere, TARGET, 4.0);
    assert!(in_range_to_hit(&mut w, UNIT, TARGET));
    // a crusader's heal range
    let mut w = ranged();
    w.set(Field::Crusader, UNIT, 1).real(Field::HealRange, UNIT, 3.0);
    assert!(!in_range_to_hit(&mut w, UNIT, TARGET));
    // another continent; a blocked line; shooting high skips the line
    let mut w = ranged();
    w.other_continent = true;
    assert!(!in_range_to_hit(&mut w, UNIT, TARGET));
    assert_eq!(w.log, [Capture, OtherContinent]);
    let mut w = ranged();
    w.blocked = true;
    assert!(!in_range_to_hit(&mut w, UNIT, TARGET));
    w.set(Field::ShootsHigh, UNIT, 1);
    assert!(in_range_to_hit(&mut w, UNIT, TARGET));
    let mut w = ranged();
    w.blocked = true;
    w.set(Field::FireOverWalls, UNIT, 1);
    assert!(in_range_to_hit(&mut w, UNIT, TARGET));
}

#[test]
fn contact_range_reads_the_hit_distance_only_when_negative_and_walls_count_as_one() {
    let mut w = World::default();
    w.real(Field::InnerSphere, UNIT, 1.0).real(Field::InnerSphere, TARGET, 3.0);
    // reach (1.42 * 0.05 + 1 + 3) * 1.42 = 5.781; d * 4 < reach^2 (33.42): d 8.3 in, 8.4 out
    assert!(in_contact_range(&mut w, UNIT, TARGET, 8.3));
    assert!(!in_contact_range(&mut w, UNIT, TARGET, 8.4));
    // a wall: (0.071 + 2) * 1.42 = 2.941; 2.941^2 / 4 = 2.162
    w.set(Field::ClassFlags, TARGET, EE_COMBAT_CLASS_WALL);
    assert!(in_contact_range(&mut w, UNIT, TARGET, 2.1));
    assert!(!in_contact_range(&mut w, UNIT, TARGET, 2.2));
    // negative: the hit distance
    w.real(Field::HitDistanceSquared, TARGET, 2.0);
    assert!(in_contact_range(&mut w, UNIT, TARGET, -1.0));
    assert!(w.captures.iter().all(|c| c.0 == u32::from_le_bytes(*b"CBRC")));
    let last = &w.captures.last().unwrap().1;
    assert_eq!(&last[..4], &2.0f32.to_le_bytes());
    assert_eq!(&last[12..16], &CONTACT_MARGIN.to_le_bytes());
}

#[test]
fn attacked_by_needs_the_targets_attack_goal_on_the_unit() {
    const COMPLEX: u64 = 0x30;
    let mut w = World::default();
    assert!(!is_attacked_by(&mut w, UNIT, TARGET));
    w.handles.insert((Link::Complex, TARGET), COMPLEX);
    w.set(Field::GoalKind, COMPLEX, 2).set(Field::AttackGoal, COMPLEX, 1);
    w.handles.insert((Link::GoalTarget, COMPLEX), UNIT);
    assert!(is_attacked_by(&mut w, UNIT, TARGET));
    w.set(Field::Tower, UNIT, 1);
    assert!(!is_attacked_by(&mut w, UNIT, TARGET));
    w.set(Field::Tower, UNIT, 0).set(Field::GoalKind, COMPLEX, u32::MAX);
    assert!(!is_attacked_by(&mut w, UNIT, TARGET));
    w.set(Field::GoalKind, COMPLEX, 2).set(Field::AttackGoal, COMPLEX, 0);
    assert!(!is_attacked_by(&mut w, UNIT, TARGET));
}

fn moving() -> World {
    let mut w = World::default();
    w.handles.insert((Link::Complex, TARGET), TARGET);
    w.locations.insert(UNIT, [0.0, 0.0, 0.0]);
    w.locations.insert(TARGET, [10.0, 0.0, 0.0]);
    w.set(Field::Waypoints, TARGET, 2);
    w.real(Field::MaxVelocity, UNIT, 2.0).real(Field::MaxVelocity, TARGET, 1.0);
    w.on_map = true;
    w
}

#[test]
fn lead_position_intercepts_a_moving_target() {
    // the target moves along +y (its next waypoint), the attacker at the origin twice as fast
    let mut w = moving();
    w.path_start = [10.0, 5.0, 0.0];
    let mut out = Ge3DPoint { x: 7.0, y: 7.0, z: 7.0 };
    lead_position(&mut w, UNIT, TARGET, &mut out);
    // the quadratic 3 t^2 + 0 t - 100: t = 10 / sqrt(3)
    let (first, _) = um_quadratic(3.0, 0.0, -100.0).unwrap();
    assert_eq!(out, Ge3DPoint { x: 10.0, y: first, z: 0.0 });
    assert!(w.log.contains(&Tile([10, first as i32])));
    // off the map: the target's location
    w.on_map = false;
    lead_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 10.0, y: 0.0, z: 0.0 });
    // one waypoint: no path read, the location
    let mut w = moving();
    w.set(Field::Waypoints, TARGET, 1);
    let mut out = Ge3DPoint::default();
    lead_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 10.0, y: 0.0, z: 0.0 });
    assert!(w.log.is_empty());
}

#[test]
fn lead_position_falls_back_when_no_root_is_ahead() {
    // the target runs away along +x at the attacker's speed: a = 0, b > 0, root -c / b < 0
    let mut w = moving();
    w.real(Field::MaxVelocity, TARGET, 2.0);
    w.path_start = [20.0, 0.0, 0.0];
    let mut out = Ge3DPoint::default();
    lead_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 10.0, y: 0.0, z: 0.0 });
}

fn class(category: i32, unit_type: u32) -> EeCombatTargetableIn {
    EeCombatTargetableIn { category, unit_type, anti_air_damage: 1.0, can_be_attacked: 1, ..Default::default() }
}

#[test]
fn targetable_excludes_shots_storms_and_markers() {
    assert!(targetable(&class(1, 0x10)));
    for category in [9, 0xb, 0xc, 0x14] {
        assert!(!targetable(&class(category, 0x10)));
    }
    for t in [0xb6, 0x104, 0x148, 0x16e, 0x1dc, 0x1dd, 0x294] {
        assert!(!targetable(&class(1, t)));
    }
    for t in [0x1db, 0x1de, 0x293, 0x295] {
        assert!(targetable(&class(1, t)));
    }
    // an attacker without anti-air ammunition: the shot categories still out
    let mut i = class(9, 0x10);
    i.attacker = 1;
    i.ammo_type = 3;
    assert!(!targetable(&i));
    // anti-air ammunition: a flare class never; else by the damage table (a row past any table: factor 0)
    i.ammo_type = AMMO_ANTI_AIR;
    i.can_be_attacked = 0;
    assert!(!targetable(&i));
    i.can_be_attacked = 1;
    assert!(targetable(&i));
    i.anti_air_damage = 0.0;
    assert!(!targetable(&i));
    i.anti_air_damage = f32::NAN;
    assert!(targetable(&i), "the original rejection test is <= 0");
}

#[test]
fn can_target_class_keeps_balloons_for_buildings_and_computers() {
    let mut i = class(1, TYPE_BALLOON_HOT_AIR);
    assert!(can_target_class(&i));
    i.attacker = 1;
    assert!(!can_target_class(&i));
    i.computer = 1;
    assert!(can_target_class(&i));
    i.computer = 0;
    i.land_building = 1;
    i.unit_type = TYPE_BALLOON_OBSERVATION;
    assert!(can_target_class(&i));
    i.land_building = 0;
    assert!(!can_target_class(&i));
    i.unit_type = 0x10;
    assert!(can_target_class(&i));
    assert!(!can_target_class(&class(9, 0x10)));
}

#[test]
fn firing_position_stays_put_when_in_reach() {
    // a ranged unit in range: its own location; nothing past the range test's operations
    let mut w = ranged();
    w.locations.insert(UNIT, [1.0, 2.0, 3.0]);
    let mut out = Ge3DPoint { x: 9.0, y: 9.0, z: 9.0 };
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
    assert_eq!(w.log, [Capture, OtherContinent, Line]);
    // a launcher of projectiles: the ballistic reach (inner sphere + range)^2 and the ballistic test
    let mut w = World::default();
    w.locations.insert(UNIT, [1.0, 2.0, 3.0]);
    w.set(Field::ProjectileCategory, UNIT, 9).real(Field::Range, UNIT, 4.0);
    w.real(Field::InnerSphere, UNIT, 1.0).real(Field::HitDistanceSquared, TARGET, 25.0);
    w.set(Field::BallisticHit, TARGET, 1);
    let mut out = Ge3DPoint::default();
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 1.0, y: 2.0, z: 3.0 });
    assert!(w.log.is_empty());
}

#[test]
fn firing_position_of_melee_contact_wall_spot_and_new_target() {
    const COMPLEX: u64 = 0x30;
    let mut w = World::default();
    w.handles.insert((Link::Complex, TARGET), COMPLEX);
    w.set(Field::ClassFlags, UNIT, EE_COMBAT_CLASS_MELEE);
    w.real(Field::InnerSphere, UNIT, 1.0).real(Field::InnerSphere, TARGET, 1.0);
    w.real(Field::HitDistanceSquared, TARGET, 100.0);
    // out of contact, no wall spot: the point back as the host left it, then a new target near the old one
    let mut out = Ge3DPoint { x: 5.0, y: 6.0, z: 7.0 };
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 5.0, y: 6.0, z: 7.0 });
    assert_eq!(w.log, [Capture, Wall, Retarget(COMPLEX)]);

    // a found wall spot: no new target
    w.log.clear();
    w.wall = true;
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(w.log, [Capture, Wall]);
    // the Roman legionnaire's special attack is no melee: it goes on to the range test
    w.log.clear();
    w.set(Field::UnitType, UNIT, TYPE_ROMAN_LEGIONNAIRE).set(Field::SpecialAttack, UNIT, 1);
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert!(matches!(w.log[..2], [Capture, Ring(_)]));
}

#[test]
fn firing_position_ring_at_half_the_range_then_the_target() {
    const COMPLEX: u64 = 0x30;
    let mut w = World::default();
    w.real(Field::Range, UNIT, 7.9).set(Field::TileSize, TARGET, 2);
    w.real(Field::HitDistanceSquared, TARGET, 1000.0);
    w.set(Field::TileX, TARGET, 12).set(Field::TileY, TARGET, 20);
    // no ring tile, no complex unit: the tile's centre, z as it was
    let mut out = Ge3DPoint { x: 0.0, y: 0.0, z: 4.0 };
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert!(w.log.contains(&Ring(2)));
    assert_eq!(out, Ge3DPoint { x: 12.5, y: 20.5, z: 4.0 });
    // a complex target: its position
    w.handles.insert((Link::Complex, TARGET), COMPLEX);
    w.locations.insert(COMPLEX, [3.0, 4.0, 5.0]);
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert_eq!(out, Ge3DPoint { x: 3.0, y: 4.0, z: 5.0 });
    // a range under the tile size: 0
    w.log.clear();
    w.real(Field::Range, UNIT, 1.0);
    w.ring = true;
    let before = out;
    firing_position(&mut w, UNIT, TARGET, &mut out);
    assert!(w.log.contains(&Ring(0)));
    assert_eq!(out, before);
}

#[test]

fn seen_by_skips_without_a_map_and_hides_cloaked_enemies() {
    const COMPLEX: u64 = 0x30;
    const OWNER: u64 = 0x200;
    // no map (or a player without visibility): seen, nothing else asked
    let mut w = World::default();
    assert!(is_seen_by(&mut w, TARGET, Some(PLAYER), true));
    assert_eq!(w.log, [Map]);
    // no complex unit (a simple unit): its tile
    w.track = true;
    w.seen = true;
    assert!(is_seen_by(&mut w, TARGET, Some(PLAYER), true));
    // a cloaked enemy: never; a cloaked ally: its tile
    w.handles.insert((Link::Complex, TARGET), COMPLEX);
    w.handles.insert((Link::Player, TARGET), OWNER);
    w.set(Field::Cloakable, COMPLEX, 1).set(Field::Cloaked, COMPLEX, 1);
    w.set(Field::PlayerId, OWNER, 3).set(Field::Enemy, PLAYER, 1);
    assert!(!is_seen_by(&mut w, TARGET, Some(PLAYER), true));
    assert!(!is_seen_by(&mut w, TARGET, None, true));
    w.set(Field::Enemy, PLAYER, 0);
    w.set(Field::TileX, TARGET, 7).set(Field::TileY, TARGET, 9);
    w.log.clear();
    assert!(is_seen_by(&mut w, TARGET, Some(PLAYER), false));
    assert!(w.log.contains(&Seen(PLAYER, [7, 9], false)));
    w.seen = false;
    assert!(!is_seen_by(&mut w, TARGET, Some(PLAYER), false));
}

#[test]
fn seen_by_walks_a_large_units_footprint_until_a_tile_is_seen() {
    const COMPLEX: u64 = 0x30;
    let mut w = World { track: true, ..Default::default() };
    w.handles.insert((Link::Complex, TARGET), COMPLEX);
    w.set(Field::TileSize, TARGET, 2);
    w.footprint = 4;
    w.seen = true;
    assert!(is_seen_by(&mut w, TARGET, Some(PLAYER), true));
    // the first tile seen ends the walk
    assert_eq!(w.log, [Map, Footprint, Seen(PLAYER, [0, 0], true)]);
    // none seen: every tile asked; a gate's footprint too
    w.log.clear();
    w.seen = false;
    w.set(Field::TileSize, TARGET, 1).set(Field::Category, TARGET, 0x19);
    assert!(!is_seen_by(&mut w, TARGET, Some(PLAYER), true));
    assert_eq!(w.log.iter().filter(|c| matches!(c, Seen(..))).count(), 4);
}

const DROP_COMPLEX: u64 = 0x40;

fn dropping() -> World {
    let mut w = World::default();
    w.handles.insert((Link::Complex, TARGET), DROP_COMPLEX);
    w.model = Some([1., 2., 4.]);
    w.real(Field::Scale, DROP_COMPLEX, 2.0).set(Field::Built, DROP_COMPLEX, 1);
    w.set(Field::HitPoints, TARGET, 50).set(Field::MaxHitPoints, TARGET, 100);
    w.set(Field::Id, TARGET, 77);
    w.locations.insert(DROP_COMPLEX, [10.0, 20.0, 30.0]);
    w
}

fn drop_record(w: &World) -> (EeCombatDropIn, [f32; 3], i32) {
    let (tag, bytes) = w.captures.iter().find(|c| c.0 == u32::from_le_bytes(*b"CBDP")).unwrap();
    assert_eq!(*tag, u32::from_le_bytes(*b"CBDP"));
    let n = std::mem::size_of::<EeCombatDropIn>();
    assert_eq!(bytes.len(), n + 16);
    let input: EeCombatDropIn = crate::combat::capture::Plain::read_le(&mut &bytes[..n]);
    let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    (input, [f(n), f(n + 4), f(n + 8)], i32::from_le_bytes(bytes[n + 12..n + 16].try_into().unwrap()))
}

#[test]
fn the_drop_location_is_the_models_drop_point_through_its_location() {
    let mut w = dropping();
    let (target, p) = find_drop_location(&mut w, UNIT, TARGET);
    let expected = drop_point(&EeCombatDropIn {
        kind: DROP_KIND_MODEL,
        offset: [1.0, 2.0, 4.0],
        scale: 2.0,
        built: 1,
        hit_points: 50,
        max_hit_points: 100,
        transformation: w.location(DROP_COMPLEX).m,
        ..Default::default()
    });
    assert_eq!(target, TARGET);
    assert_eq!((p.x, p.y, p.z), (expected.x, expected.y, expected.z));
    let (input, out, id) = drop_record(&w);
    assert_eq!((input.kind, input.scale, input.built, input.hit_points), (DROP_KIND_MODEL, 2.0, 1, 50));
    assert_eq!((out, id), ([p.x, p.y, p.z], 77));
    // an unbuilt unit's point is lowered by its health
    let mut w = dropping();
    w.set(Field::Built, DROP_COMPLEX, 0);
    let (_, q) = find_drop_location(&mut w, UNIT, TARGET);
    assert_eq!(drop_record(&w).0.built, 0);
    assert!(q.z != p.z);
}

#[test]
fn the_drop_location_falls_back_to_the_tile_then_to_none() {
    // no model: the tile's centre at its height
    let mut w = dropping();
    w.model = None;
    w.height = Some(3.5);
    w.set(Field::TileX, TARGET, 4).set(Field::TileY, TARGET, 6);
    let (target, p) = find_drop_location(&mut w, UNIT, TARGET);
    assert_eq!((target, p.x, p.y, p.z), (TARGET, 4.5, 6.5, 3.5));
    assert_eq!(drop_record(&w).0.kind, DROP_KIND_TILE);
    // no complex unit: the model is never asked
    let mut w = dropping();
    w.handles.clear();
    w.height = Some(0.);
    find_drop_location(&mut w, UNIT, TARGET);
    assert!(!w.log.contains(&Model));
    // neither: no target, the point 0, the record's id -1
    let mut w = dropping();
    w.model = None;
    let (target, p) = find_drop_location(&mut w, UNIT, TARGET);
    assert_eq!((target, p.x, p.y, p.z), (0, 0.0, 0.0, 0.0));
    let (input, out, id) = drop_record(&w);
    assert_eq!((input.kind, out, id), (DROP_KIND_NONE, [0.0; 3], -1));
}

#[test]
fn the_drop_location_without_a_target_asks_the_active_goal() {
    // an attack goal: its target
    let mut w = dropping();
    w.set(Field::ActiveGoalKind, UNIT, 2);
    w.handles.insert((Link::ActiveGoalTarget, UNIT), TARGET);
    let (target, _) = find_drop_location(&mut w, UNIT, 0);
    assert_eq!(target, TARGET);
    assert!(!w.log.contains(&Goal));
    // another goal: its location, no target, a record of kind 0 and id -1
    let mut w = dropping();
    w.set(Field::ActiveGoalKind, UNIT, 1);
    w.goal = [5., 6., 7.];
    let (target, p) = find_drop_location(&mut w, UNIT, 0);
    assert_eq!((target, p.x, p.y, p.z), (0, 5.0, 6.0, 7.0));
    assert_eq!(w.log, [Goal, Capture]);
    let (input, out, id) = drop_record(&w);
    assert_eq!((input, out, id), (EeCombatDropIn::default(), [5.0, 6.0, 7.0], -1));
    // a given target: the goal is not read
    let mut w = dropping();
    w.set(Field::ActiveGoalKind, UNIT, 1);
    assert_eq!(find_drop_location(&mut w, UNIT, TARGET).0, TARGET);
}

#[test]
fn the_hit_distance_measures_to_the_drop_point_or_a_melee_targets_position() {
    // ranged: from the unit's position to the drop point, on the ground; CBDP then CBHD
    let mut w = dropping();
    w.locations.insert(UNIT, [0.0, 0.0, 9.0]);
    let (_, p) = find_drop_location(&mut w, UNIT, TARGET);
    w.captures.clear();
    let d = hit_distance_squared(&mut w, UNIT, TARGET, -10000.0, -10000.0);
    let unit = translation(&w.location(UNIT));
    let input = EeCombatHitDistanceIn { from: [unit.x, unit.y, unit.z], to: [p.x, p.y, p.z], x: -10000.0, y: -10000.0 };
    assert_eq!(d, screen_hit_distance(&input));
    let tags: Vec<u32> = w.captures.iter().map(|c| c.0).collect();
    assert_eq!(tags, [u32::from_le_bytes(*b"CBDP"), u32::from_le_bytes(*b"CBHD")]);
    // melee: the target's position (the virtual), no drop record; a given point replaces the unit's
    let mut w = dropping();
    w.set(Field::ClassFlags, UNIT, EE_COMBAT_CLASS_MELEE);
    w.hit = [3., 4., 100.];
    assert_eq!(hit_distance_squared(&mut w, UNIT, TARGET, -10000.0, -10000.0), 25.0);
    assert_eq!(hit_distance_squared(&mut w, UNIT, TARGET, 3.0, 0.0), 16.0);
    assert!(w.captures.iter().all(|c| c.0 == u32::from_le_bytes(*b"CBHD")));
}
