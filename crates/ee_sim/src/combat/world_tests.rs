use super::*;
use crate::combat::query_views::{Field, FixtureReads};
use crate::combat::reads::EE_COMBAT_CLASS_PROJECTILE;
use crate::combat::reads::{Effect, Link};
use ee_base::math::types::{Ge3DLine, GeTransformation};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    StoredMissile,
    Reload(i32),
    Drop,
    Line,
    Hit(u64),
    Sparks(u64),
    Terrain([i32; 2]),
    Launch,
    Turret,
    Special,
    CanAttack,
    Idle,
    Flash,
    Between,
    At,
    Ammo(u32),
    EndFlight,
    EndSpecial,
}
use Shot::*;
#[derive(Clone, Debug, Default)]
pub(crate) struct World {
    reads: HashMap<(Field, u64), u32>,
    handles: HashMap<(Link, u64), u64>,
    ignored: HashMap<u64, Vec<Ignored>>,
    shot: ShotClass,
    drop_target: u64,
    obstruction: Option<Obstruction>,
    can_attack: Vec<u64>,
    separate: bool,
    footprint: (i32, i32),
    attacker: u64,
    neighbors: Vec<u64>,
    reachable_helper: Option<u64>,
    ignoring_helper: Option<u64>,
    response: Vec<Response>,
    direct_reach: bool,
    continents: HashMap<u64, u64>,
    continent_reads: Vec<u64>,
    adjacent: Option<(u64, u64)>,
    connected: Option<(u64, (u64, u64))>,
    connection_reads: Vec<(u64, (u64, u64))>,
    blocked: Vec<usize>,
    corners: Vec<[i32; 4]>,
    paths: Vec<AttackPath>,
    first_tile: Option<(i32, i32)>,
    log: Vec<Shot>,
    acts: Vec<Effect>,
}

impl World {
    fn set(&mut self, code: Field, object: u64, value: u32) -> &mut Self {
        self.reads.insert((code, object), value);
        self
    }
    fn real(&mut self, code: Field, object: u64, value: f32) -> &mut Self {
        self.set(code, object, value.to_bits())
    }
    fn tile(&mut self, object: u64, x: i32, y: i32) -> &mut Self {
        self.set(Field::TileX, object, x as u32).set(Field::TileY, object, y as u32)
    }
}

impl FixtureReads for World {
    fn sample(&mut self, code: Field, object: EeCombatHandle, _arg: i32) -> u32 {
        if code == Field::IgnoredCount {
            return self.ignored.get(&object).map_or(0, |l| l.len() as u32);
        }
        if code == Field::Id && !self.reads.contains_key(&(code, object)) {
            return object as u32;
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
    fn mark_firing_high(&mut self, object: u64) {
        self.acts.push(Effect::FiringHigh(object));
    }
    fn set_weapon_tag(&mut self, object: u64, tag: u32) {
        self.acts.push(Effect::WeaponTag(object, tag));
    }
    fn ignore_target(&mut self, object: u64) {
        self.acts.push(Effect::Ignore(object));
    }
    fn location(&mut self, _object: EeCombatHandle) -> GeTransformation {
        GeTransformation::IDENTITY
    }
    fn intersects(&mut self, _: EeCombatHandle, _: &Ge3DLine, _: bool, _: u32, _: f32) -> bool {
        false
    }
    fn footprint_tile(&mut self, _object: EeCombatHandle) -> (i32, i32) {
        self.footprint
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Response {
    Retaliate(u64, u64, bool),
    Nearby,
    Check(u64),
    Assist(u64, u64),
    Ignore(u64, u64),
    Release(u64),
}
impl WorldHost for World {
    fn last_attacker(&mut self, _: u64) -> u64 {
        self.attacker
    }
    fn retaliate(&mut self, unit: u64, target: u64, location: bool) -> u64 {
        self.response.push(Response::Retaliate(unit, target, location));
        987
    }
    fn nearby_allies(&mut self, _: u64) -> Vec<u64> {
        self.response.push(Response::Nearby);
        self.neighbors.clone()
    }
    fn helper_ignores(&mut self, unit: u64, _: u64) -> bool {
        self.response.push(Response::Check(unit));
        self.ignoring_helper == Some(unit)
    }
    fn helper_can_reach(&mut self, unit: u64, _: u64, _: &mut [i32; 2]) -> bool {
        self.reachable_helper == Some(unit)
    }
    fn assist(&mut self, unit: u64, goal: u64) {
        self.response.push(Response::Assist(unit, goal));
    }
    fn ignore_attacker(&mut self, unit: u64, target: u64) {
        self.response.push(Response::Ignore(unit, target));
    }
    fn release_attacker(&mut self, unit: u64) {
        self.response.push(Response::Release(unit));
    }

    fn hit_class(&mut self, _: u64) -> HitClass {
        HitClass::default()
    }
    fn damage_inputs(&mut self, _: u64, _: u64, _: Option<(i32, i32)>, _: &mut crate::combat::EeCombatDamageIn) {}
    fn capture_hit(&mut self, _: u64, target: u64) {
        self.log.push(Hit(target));
    }
    fn shot_class(&mut self) -> ShotClass {
        self.shot
    }
    fn other_continent(&mut self, _: u64, _: u64) -> bool {
        self.separate
    }
    fn can_attack_class(&mut self, unit: u64, _: u64) -> bool {
        self.log.push(CanAttack);
        self.can_attack.contains(&unit)
    }
    fn launch_stored(&mut self, _: u64) {
        self.log.push(StoredMissile);
    }
    fn reload(&mut self, unit: u64, source: ReloadSource) {
        use crate::combat::query_views::QueryReads;
        if let Some(time) = source.duration(self.reload_timer(unit), || self.reload_time(unit)) {
            self.log.push(Reload(time));
        }
    }
    fn drop_location(&mut self, _: u64) -> (u64, [f32; 3]) {
        self.log.push(Drop);
        (self.drop_target, [1., 2., 3.])
    }
    fn obstruction(&mut self, _: u64, _: u64) -> Option<Obstruction> {
        self.log.push(Line);
        self.obstruction
    }
    fn unit_sparks(&mut self, unit: u64) {
        self.log.push(Sparks(unit));
    }
    fn terrain_sparks(&mut self, tile: [i32; 2]) {
        self.log.push(Terrain(tile));
    }
    fn launch(&mut self, _: u64, _: u64, point: [f32; 3], turret: bool) {
        assert_eq!(point, [1., 2., 3.]);
        self.log.push(if turret { Turret } else { Launch });
    }
    fn idle(&mut self, _: u64) {
        self.log.push(Idle);
    }
    fn special_effect(&mut self, _: u64, _: u64) {
        self.log.push(Special);
    }
    fn flash(&mut self, _: u64) {
        self.log.push(Flash);
    }
    fn shot_effect(&mut self, _: u64, target: u64, point: [f32; 3]) {
        assert_eq!(point, [1., 2., 3.]);
        self.log.push(if target == 0 { At } else { Between });
    }
    fn set_ammunition(&mut self, _: u64, count: u32) {
        self.log.push(Ammo(count));
    }
    fn end_flight(&mut self, _: u64) {
        self.log.push(EndFlight);
    }
    fn end_special_attack(&mut self, _: u64) {
        self.log.push(EndSpecial);
    }

    fn direct_reach(&mut self, _: u64, _: u64) -> bool {
        self.direct_reach
    }
    fn continent(&mut self, unit: u64) -> u64 {
        self.continent_reads.push(unit);
        self.continents.get(&unit).copied().unwrap_or(0)
    }
    fn adjacent_continents(&mut self, from: u64, to: u64) -> bool {
        self.adjacent == Some((from, to))
    }
    fn continents_connected(&mut self, target: u64, pair: (u64, u64)) -> bool {
        self.connection_reads.push((target, pair));
        self.connected == Some((target, pair))
    }
    fn corner_blocked(&mut self, edge: [i32; 4]) -> bool {
        let i = self.corners.len();
        self.corners.push(edge);
        self.blocked.contains(&i)
    }
    fn attack_path(&mut self, _: u64, _: u64, path: AttackPath) -> Option<(i32, i32)> {
        self.paths.push(path);
        self.first_tile
    }

    fn ignored_list<R>(&mut self, unit: u64, read: impl FnOnce(&[Ignored]) -> R) -> Option<R> {
        self.ignored.get(&unit).map(|items| read(items))
    }
    fn edit_ignored(&mut self, unit: u64, edit: impl FnOnce(&mut Vec<Ignored>)) {
        edit(self.ignored.entry(unit).or_default())
    }
}

const UNIT: u64 = 0x100;
const TARGET: u64 = 0x200;

fn entry(tile: (i32, i32), from: (i32, i32), unit_id: u32, time: u32) -> Ignored {
    Ignored { mTileX: tile.0, mTileY: tile.1, mFromX: from.0, mFromY: from.1, mUnitID: unit_id, mTime: time }
}

// ---- the ignored targets

#[test]
fn an_unlisted_target_is_not_ignored_and_reads_no_tile() {
    let mut w = World::default();
    w.ignored.insert(UNIT, vec![entry((1, 1), (2, 2), 7, 900)]);
    assert!(!is_target_ignored(&mut w, UNIT, TARGET, true));
    assert_eq!(w.ignored[&UNIT].len(), 1);
    assert!(w.log.is_empty());
}

#[test]
fn an_expired_entry_goes_with_every_one_behind_it() {
    let mut w = World::default();
    let id = TARGET as u32;
    w.ignored.insert(
        UNIT,
        vec![entry((0, 0), (0, 0), 5, 9000), entry((1, 1), (2, 2), id, 1000), entry((0, 0), (0, 0), 6, 50)],
    );
    w.set(Field::GameTime, 0, 1000);
    assert!(!is_target_ignored(&mut w, UNIT, TARGET, false));
    assert_eq!(w.ignored[&UNIT], vec![entry((0, 0), (0, 0), 5, 9000)]);
}

#[test]
fn with_the_location_only_the_same_tiles_count_else_the_entry_goes() {
    let id = TARGET as u32;
    let mut w = World::default();
    w.ignored.insert(UNIT, vec![entry((3, 4), (5, 6), id, 2000), entry((0, 0), (0, 0), 9, 2000)]);
    w.set(Field::GameTime, 0, 1999).tile(UNIT, 3, 4).tile(TARGET, 5, 6);
    assert!(is_target_ignored(&mut w, UNIT, TARGET, true));
    assert_eq!(w.ignored[&UNIT].len(), 2);
    // the target moved: this entry alone goes
    w.tile(TARGET, 5, 7);
    assert!(!is_target_ignored(&mut w, UNIT, TARGET, true));
    assert_eq!(w.ignored[&UNIT], vec![entry((0, 0), (0, 0), 9, 2000)]);
    // without the location the tiles do not matter
    w.ignored.insert(UNIT, vec![entry((3, 4), (5, 6), id, 2000)]);
    assert!(is_target_ignored(&mut w, UNIT, TARGET, false));
}

#[test]
fn the_time_compares_unsigned() {
    let id = TARGET as u32;
    let mut w = World::default();
    w.ignored.insert(UNIT, vec![entry((0, 0), (0, 0), id, 0x8000_0000)]);
    w.set(Field::GameTime, 0, 5);
    assert!(is_target_ignored(&mut w, UNIT, TARGET, false));
}

#[test]
fn ignoring_pushes_a_new_entry_at_the_front_or_renews_the_old_one() {
    let id = TARGET as u32;
    let mut w = World::default();
    w.ignored.insert(UNIT, vec![entry((0, 0), (0, 0), 9, 10)]);
    w.set(Field::GameTime, 0, 4000).tile(UNIT, 3, 4).tile(TARGET, -1, 6);
    ignore_target(&mut w, UNIT, TARGET);
    assert_eq!(w.ignored[&UNIT], vec![entry((3, 4), (-1, 6), id, 34000), entry((0, 0), (0, 0), 9, 10)]);
    w.set(Field::GameTime, 0, 5000).tile(UNIT, 8, 8);
    ignore_target(&mut w, UNIT, TARGET);
    assert_eq!(w.ignored[&UNIT][0], entry((3, 4), (-1, 6), id, 35000));
    assert_eq!(w.ignored[&UNIT].len(), 2);
}

// ---- reach

#[test]
fn reach_tries_the_direct_test_the_link_then_the_connection_with_the_target() {
    let (from, to) = (0x10, 0x20);
    let mut w = World { direct_reach: true, ..Default::default() };
    assert!(can_reach_unit(&mut w, UNIT, TARGET));
    assert!(w.continent_reads.is_empty());
    w.direct_reach = false;
    w.continents.insert(UNIT, from);
    assert!(!can_reach_unit(&mut w, UNIT, TARGET));
    assert_eq!(w.continent_reads, [UNIT, TARGET]);
    w.continents.insert(TARGET, to);
    w.adjacent = Some((from, to));
    assert!(can_reach_unit(&mut w, UNIT, TARGET));
    assert!(w.connection_reads.is_empty());
    w.adjacent = None;
    w.connected = Some((TARGET, (from, to)));
    assert!(can_reach_unit(&mut w, UNIT, TARGET));
    assert_eq!(w.connection_reads, [(TARGET, (from, to))]);
}

fn bordering(unit: (i32, i32), target: (i32, i32), size: u32, range: f32, blocked: &[usize]) -> (bool, World) {
    let mut w = World::default();
    w.tile(UNIT, unit.0, unit.1).tile(TARGET, target.0, target.1).set(Field::TileSize, TARGET, size);
    w.real(Field::Range, UNIT, range);
    w.blocked = blocked.to_vec();
    let r = on_tile_bordering(&mut w, UNIT, TARGET);
    (r, w)
}

#[test]
fn bordering_needs_range_one_and_counts_the_own_tile() {
    assert!(!bordering((5, 5), (5, 5), 1, 1.5, &[]).0);
    let (r, w) = bordering((5, 5), (5, 5), 1, 1.0, &[]);
    assert!(r);
    assert!(w.corners.is_empty());
}

#[test]
fn bordering_takes_the_side_tiles_without_a_corner_test() {
    // a 2x2 target at (10, 20): the sides are x 9 and 12 for y 20..21, y 19 and 22 for x 10..11
    for side in [(9, 20), (12, 21), (10, 19), (11, 22)] {
        let (r, w) = bordering(side, (10, 20), 2, 1.0, &[]);
        assert!(r, "{side:?}");
        assert!(w.corners.is_empty());
    }
    // the tiles inside the footprint (not the corner tile) are no bordering tile
    assert!(!bordering((11, 21), (10, 20), 2, 1.0, &[]).0);
}

#[test]
fn bordering_corners_are_tested_in_order_and_a_blocked_one_does_not_count() {
    let (r, w) = bordering((9, 19), (10, 20), 2, 1.0, &[]);
    assert!(r);
    // the second test passes `inHeight + 1` (3) as its last y, as the original
    assert_eq!(w.corners, vec![[9, 20, 10, 19], [9, 21, 10, 3], [12, 20, 11, 19], [11, 22, 12, 21]]);
    assert!(!bordering((9, 19), (10, 20), 2, 1.0, &[0]).0);
    assert!(bordering((12, 22), (10, 20), 2, 1.0, &[0, 1, 2]).0);
    assert!(!bordering((12, 22), (10, 20), 2, 1.0, &[3]).0);
    assert!(!bordering((13, 22), (10, 20), 2, 1.0, &[]).0);
}

fn reachable_world() -> World {
    let mut w = World::default();
    w.tile(UNIT, 10, 10).tile(TARGET, 20, 14).set(Field::TileSize, TARGET, 1);
    w.real(Field::Range, UNIT, 3.0).real(Field::ClassMaxVelocity, UNIT, 2.0);
    w.set(Field::Domains, UNIT, 2).real(Field::DistanceSquared, TARGET, 116.0);
    w.real(Field::LineOfSight, UNIT, 6.2).set(Field::MapSize, 0, 25);
    w
}

#[test]
fn an_attack_off_the_map_or_on_another_continent_leaves_the_tile() {
    let mut w = reachable_world();
    w.tile(TARGET, -10000, 3);
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (false, None));
    let mut w = reachable_world();
    w.separate = true;
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (false, None));
}

#[test]
fn a_unit_that_does_not_move_or_is_close_reaches_at_once() {
    let mut w = reachable_world();
    w.real(Field::ClassMaxVelocity, UNIT, 0.0);
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (true, Some((0, 0))));
    let mut w = reachable_world();
    w.set(Field::Domains, UNIT, 1);
    assert!(attack_reachable(&mut w, UNIT, TARGET).0);
    let mut w = reachable_world();
    w.real(Field::DistanceSquared, TARGET, 9.0);
    assert!(attack_reachable(&mut w, UNIT, TARGET).0);
    // a range below the square root of 2 counts as 2
    let mut w = reachable_world();
    w.real(Field::Range, UNIT, 0.5).real(Field::DistanceSquared, TARGET, 2.0);
    assert!(attack_reachable(&mut w, UNIT, TARGET).0);
    assert!(w.paths.is_empty());
}

#[test]
fn a_contained_unit_or_target_searches_no_path() {
    let mut w = reachable_world();
    w.set(Field::Container, TARGET, 1);
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (false, Some((0, 0))));
    assert!(w.paths.is_empty());
}

#[test]
fn the_path_window_is_the_two_tiles_grown_by_twice_the_sight() {
    let mut w = reachable_world();
    w.first_tile = Some((18, 13));
    // the first tile (18, 13) is 5 from (20, 14): within the range squared 9
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (true, Some((18, 13))));
    let path = w.paths[0];
    // sight 6.2 > 9? no: the range squared 9 is the radius (ceil 9), margin 18; bounds top 10-18 -> 0, left 0,
    // bottom min(14 + 18, 24), right min(20 + 18, 24); the limit max(116, 18) * 2 capped at 35
    assert_eq!(
        path,
        AttackPath {
            from: (10, 10),
            to: (20, 14),
            window: EePathWindow { top: 0, left: 0, bottom: 24, right: 24 },
            limit: 35
        }
    );
    // the first tile out of range
    w.first_tile = Some((10, 13));
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (false, Some((10, 13))));
    // no path: the tile stays (0, 0)
    w.first_tile = None;
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (false, Some((0, 0))));
}

#[test]
fn the_sight_sets_the_margin_when_beyond_the_range_and_a_big_target_its_nearest_tile() {
    let mut w = reachable_world();
    w.real(Field::Range, UNIT, 1.0).real(Field::LineOfSight, UNIT, 2.2);
    w.set(Field::TileSize, TARGET, 3);
    w.footprint = (19, 13);
    w.set(Field::MapSize, 0, 200);
    attack_reachable(&mut w, UNIT, TARGET);
    let path = w.paths[0];
    // the range 1 counts 2; the sight 2.2 > 2: radius ceil(2.2) 3, margin 6; the limit 9*9+3*3 = 90 -> 35
    assert_eq!(
        path,
        AttackPath {
            from: (10, 10),
            to: (19, 13),
            window: EePathWindow { top: 4, left: 4, bottom: 19, right: 25 },
            limit: 35
        }
    );
}

#[test]
fn a_legionnaires_special_attack_reaches_by_its_heal_range() {
    let mut w = reachable_world();
    w.set(Field::UnitType, UNIT, W_TYPE_ROMAN_LEGIONNAIRE).set(Field::SpecialAttack, UNIT, 1);
    w.real(Field::HealRange, UNIT, 11.0);
    assert_eq!(attack_reachable(&mut w, UNIT, TARGET), (true, Some((0, 0))));
}

#[test]
fn the_short_limit_is_doubled() {
    let mut w = reachable_world();
    w.tile(TARGET, 12, 10).real(Field::Range, UNIT, 1.0).real(Field::LineOfSight, UNIT, 1.0);
    w.real(Field::DistanceSquared, TARGET, 4.0);
    attack_reachable(&mut w, UNIT, TARGET);
    let path = w.paths[0];
    // margin 2 * ceil(2) = 4, the squared distance 4: limit 4 * 2 = 8
    assert_eq!(path.limit, 8);
}

// ---- Attacked

const PLAYER: u64 = 0x1;
const ENEMY: u64 = 0x2;
const GOAL_TARGET: u64 = 0x300;

fn attacked_world() -> World {
    let mut w = World { attacker: TARGET, ..Default::default() };
    w.set(Field::Seen, TARGET, 1);
    w.handles.insert((Link::Player, UNIT), PLAYER);
    w.handles.insert((Link::Player, TARGET), ENEMY);
    w.set(Field::PlayerId, PLAYER, 2).set(Field::PlayerId, ENEMY, 3);
    w
}

fn helper(w: &mut World, near: u64) {
    w.handles.insert((Link::Player, near), PLAYER);
    w.set(Field::HitPoints, near, 10).set(Field::TargetsEnemies, near, 1);
    w.set(Field::MovesFreely, near, 1).set(Field::GoalKind, near, u32::MAX);
    w.can_attack.push(near);
}

#[test]
fn an_attacked_unit_attacks_a_seen_attacker_and_goes_to_an_unseen_one() {
    let mut w = attacked_world();
    w.set(Field::PlayerId, PLAYER, 0);
    attacked(&mut w);
    assert_eq!(w.response, [Response::Retaliate(UNIT, TARGET, false), Response::Release(UNIT)]);
    w.set(Field::Seen, TARGET, 0);
    w.response.clear();
    attacked(&mut w);
    assert_eq!(w.response[0], Response::Retaliate(UNIT, TARGET, false));
    w.real(Field::StatsMaxVelocity, UNIT, 1.5);
    w.response.clear();
    attacked(&mut w);
    assert_eq!(w.response[0], Response::Retaliate(UNIT, TARGET, true));
}

fn attacked(w: &mut World) {
    super::attacked(w, UNIT);
}

#[test]
fn a_citizen_calls_for_help_only_against_a_player_not_nature() {
    let mut w = attacked_world();
    w.set(Field::Category, UNIT, W_CATEGORY_NAVAL_CITIZEN).set(Field::PlayerId, ENEMY, 0);
    attacked(&mut w);
    assert!(!w.response.contains(&Response::Nearby));
    w.set(Field::PlayerId, ENEMY, 3);
    attacked(&mut w);
    assert!(w.response.contains(&Response::Nearby));
}

#[test]
fn the_helpers_go_backwards_and_join_or_ignore_by_reach() {
    let (a, b, c) = (0x401, 0x402, 0x403);
    let mut w = attacked_world();
    w.neighbors = vec![a, b, c];
    for near in [a, b, c] {
        helper(&mut w, near);
    }
    w.reachable_helper = Some(a);
    w.ignoring_helper = Some(c);
    attacked(&mut w);
    use Response::*;
    assert_eq!(
        w.response,
        [
            Retaliate(UNIT, TARGET, false),
            Nearby,
            Check(c),
            Check(b),
            Ignore(b, TARGET),
            Check(a),
            Assist(a, 987),
            Release(UNIT)
        ]
    );
}

#[test]
fn a_helper_must_be_idle_or_besieging_an_unarmed_building() {
    let near = 0x401;
    let screen = |setup: &dyn Fn(&mut World)| {
        let mut w = attacked_world();
        helper(&mut w, near);
        setup(&mut w);
        helps(&mut w, near, PLAYER, TARGET)
    };
    assert!(screen(&|_| {}));
    assert!(!screen(&|w| {
        w.set(Field::HitPoints, near, 0);
    }));
    assert!(!screen(&|w| {
        w.handles.insert((Link::Player, near), ENEMY);
    }));
    assert!(!screen(&|w| {
        w.set(Field::TargetsEnemies, near, 0);
    }));
    assert!(!screen(&|w| {
        w.set(Field::MovesFreely, near, 0);
    }));
    assert!(!screen(&|w| {
        w.set(Field::ClassFlags, near, EE_COMBAT_CLASS_PROJECTILE);
    }));
    assert!(!screen(&|w| {
        w.set(Field::Category, near, W_CATEGORY_LAND_CITIZEN);
    }));
    assert!(!screen(&|w| {
        w.can_attack.clear();
    }));
    let goal = |b1c: u32, kind: u32, building: u32, attack: f32| {
        move |w: &mut World| {
            w.set(Field::GoalKind, near, kind).set(Field::GoalB1C, near, b1c);
            w.handles.insert((Link::GoalTarget, near), GOAL_TARGET);
            w.set(Field::LandBuilding, GOAL_TARGET, building).real(Field::Attack, GOAL_TARGET, attack);
        }
    };
    assert!(screen(&goal(0, W_GOAL_ATTACK_UNIT, 1, 0.0)));
    assert!(!screen(&goal(1, W_GOAL_ATTACK_UNIT, 1, 0.0)));
    assert!(!screen(&goal(0, 3, 1, 0.0)));
    assert!(!screen(&goal(0, W_GOAL_ATTACK_UNIT, 0, 0.0)));
    assert!(!screen(&goal(0, W_GOAL_ATTACK_UNIT, 1, 4.0)));
}

// ---- FireShot

const DROP: u64 = 0x500;
const BLOCKER: u64 = 0x600;

fn shot_world(shot: ShotClass) -> World {
    let mut w = World { shot, drop_target: DROP, ..Default::default() };
    w.set(Field::TagCount, UNIT, 3).set(Field::ReloadTimer, UNIT, 100);
    w.real(Field::Range, UNIT, 6.0);
    w
}

#[test]
fn a_missile_base_only_launches_its_missile() {
    let mut w = shot_world(ShotClass::default());
    w.set(Field::UnitType, UNIT, W_TYPE_CP_MISSILE_BASE);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![StoredMissile]);
    assert!(w.acts.is_empty());
}

#[test]
fn the_reload_timer_is_drawn_when_run_out_and_half_again_when_firing_high_over_walls() {
    let mut w = shot_world(ShotClass::default());
    w.set(Field::ReloadTimer, UNIT, 0).set(Field::ReloadTime, UNIT, 2500);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log[0], Reload(2500));
    let mut w = shot_world(ShotClass::default());
    w.set(Field::FireOverWalls, UNIT, 1).set(Field::FiringHigh, UNIT, 1).set(Field::ReloadTimer, UNIT, 1001);
    fire_shot(&mut w, UNIT);
    // lrintf(1001 * 1.5) = 1502 (1501.5 to even)
    assert_eq!(w.log[0], Reload(1502));
    // over walls the line is not tested
    assert!(!w.log.contains(&Line));
}

#[test]
fn a_direct_shot_hits_the_target_or_its_blocker() {
    let mut w = shot_world(ShotClass::default());
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Line, Hit(w.drop_target)]);
    // the weapon tag point moves on (0 + 1) % 3
    assert_eq!(w.acts, vec![Effect::WeaponTag(UNIT, 1)]);

    // an enemy blocker takes the hit
    let mut w = shot_world(ShotClass::default());
    w.obstruction = Some(Obstruction::Unit(BLOCKER));
    w.handles.insert((Link::Player, UNIT), PLAYER);
    w.handles.insert((Link::Player, BLOCKER), ENEMY);
    w.set(Field::PlayerId, ENEMY, 3);
    w.reads.insert((Field::Enemy, PLAYER), 1);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log.last(), Some(&Hit(BLOCKER)));

    // an allied blocker only sparks (when its class has sparks)
    w.reads.insert((Field::Enemy, PLAYER), 0);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert!(w.log == [Drop, Line]);
    w.set(Field::SparksEffect, BLOCKER, 1);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log.last(), Some(&Sparks(BLOCKER)));

    // open ground blocks: the sparks on its tile
    let mut w = shot_world(ShotClass::default());
    w.obstruction = Some(Obstruction::Terrain([7, 9]));
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log.last(), Some(&Terrain([7, 9])));

    // a melee unit (range 1) or no target: no line test
    let mut w = shot_world(ShotClass::default());
    w.real(Field::Range, UNIT, 1.0);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Hit(w.drop_target)]);
}

#[test]
fn a_projectile_class_launches_from_the_model_or_its_turrets() {
    let mut w = shot_world(ShotClass { projectile: true, ..Default::default() });
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Launch]);
    w.set(Field::TurretParts, UNIT, 2);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Turret]);
    // a legionnaire without its special attack hits directly
    w.set(Field::UnitType, UNIT, W_TYPE_ROMAN_LEGIONNAIRE);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Hit(w.drop_target)]);
    // with it, it throws (and plays no shot effect)
    w.set(Field::SpecialAttack, UNIT, 1);
    w.shot.shot_effect = true;
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Launch]);
}

#[test]
fn a_capital_ships_special_attack_fires_from_its_last_tag_point_once() {
    let mut w = shot_world(ShotClass { projectile: true, ..Default::default() });
    w.set(Field::UnitType, UNIT, W_TYPE_SP15_CAPITAL_SHIP).set(Field::SpecialAttack, UNIT, 1);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Special, Hit(w.drop_target), CanAttack, Idle, EndSpecial,]);
    // the last tag point (2) set; the mock keeps the read at 0, so the next is (0 + 1) % 3 = 1
    assert_eq!(w.acts, vec![Effect::WeaponTag(UNIT, 2), Effect::WeaponTag(UNIT, 1)]);
    // a capital ship skips its last (special) tag point in the turn
    let mut w = shot_world(ShotClass { projectile: true, ..Default::default() });
    w.set(Field::UnitType, UNIT, W_TYPE_CAPITAL_SHIP_YAMATO).set(Field::WeaponTag, UNIT, 1);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Hit(w.drop_target)]);
    assert_eq!(w.acts, vec![Effect::WeaponTag(UNIT, 0)]);
}

#[test]
fn the_effects_follow_the_tag_points_and_a_low_tech_citizen_plays_no_shot() {
    let all = ShotClass { muzzle_flash: true, shot_effect: true, ..Default::default() };
    let mut w = shot_world(all);
    w.real(Field::Range, UNIT, 1.0);
    fire_shot(&mut w, UNIT);
    assert_eq!(&w.log[2..], &[Flash, Between]);
    w.drop_target = 0;
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(&w.log[2..], &[Flash, At]);
    w.set(Field::Category, UNIT, W_CATEGORY_LAND_CITIZEN);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(&w.log[2..], &[Flash]);
    w.set(Field::HighTechTools, UNIT, 1);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(&w.log[2..], &[Flash, At]);
    // no tag points: no effect and the weapon tag point stays 0
    w.set(Field::TagCount, UNIT, 0);
    w.log.clear();
    w.acts.clear();
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log, vec![Drop, Hit(w.drop_target)]);
    assert!(w.acts.is_empty());
}

#[test]
fn the_ammunition_runs_down_and_the_last_round_ends_the_flight() {
    let mut w = shot_world(ShotClass { ammunition: true, ..Default::default() });
    w.set(Field::Ammunition, UNIT, 4);
    fire_shot(&mut w, UNIT);
    assert_eq!(w.log.last(), Some(&Ammo(3)));
    w.set(Field::Ammunition, UNIT, 1);
    w.log.clear();
    fire_shot(&mut w, UNIT);
    assert!(w.log.ends_with(&[Ammo(0), EndFlight]));
}

#[test]
fn stored_queries_distinguish_an_unset_tile_from_zero_and_remember_ignored_targets() {
    // Exercise the complete callback table with a world owned by this invocation.
    use crate::combat::cg_query::QueryContext;
    use std::cell::RefCell;
    fn fixture(ctx: Option<&RefCell<QueryContext>>) -> std::cell::RefMut<'_, World> {
        std::cell::RefMut::map(ctx.unwrap().borrow_mut(), |ctx| ctx.fixture.as_deref_mut().unwrap())
    }
    fn location(_: Option<&RefCell<QueryContext>>, _: u64) -> [f32; 16] {
        [0.0; 16]
    }
    fn intersects(_: Option<&RefCell<QueryContext>>, _: u64, _: Option<&[f32; 6]>, _: u32, _: f32) -> i32 {
        0
    }
    fn footprint(_: Option<&RefCell<QueryContext>>, _: u64) -> [i32; 2] {
        [0, 0]
    }
    let ctx = RefCell::new(QueryContext { fixture: Some(Box::new(reachable_world())), ..Default::default() });
    let host = EeCombatWorldHost {
        query: EeCombatQueryHost { owner: None, ctx: Some(&ctx), location, intersects, footprint_tile: footprint },
        class: 0,
    };
    let mut host = host;
    let h = &mut Stored::new(&mut host);
    assert_eq!(attack_reachable(h, UNIT, TARGET), (false, Some((0, 0))));
    *fixture(Some(&ctx)) =
        World { reads: reachable_world().tile(TARGET, -10000, 0).reads.clone(), ..Default::default() };
    assert_eq!(attack_reachable(h, UNIT, TARGET), (false, None));
    {
        let mut w = fixture(Some(&ctx));
        *w = World::default();
        w.ignored.insert(UNIT, vec![entry((0, 0), (0, 0), TARGET as u32, 10)]);
        w.set(Field::GameTime, 0, 5);
    }
    assert!(is_target_ignored(h, UNIT, TARGET, false));
    assert!(is_target_ignored(h, UNIT, TARGET, true));
    ignore_target(h, UNIT, 0x999);
    assert_eq!(fixture(Some(&ctx)).ignored[&UNIT].len(), 2);
}

#[test]
fn combat_uses_the_supplied_map_and_keeps_each_scan_order() {
    use crate::combat::query_views::QueryReads;
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mTileX = 3;
    unit.rts.mTileY = 1;
    let (_, handle) = world.units_mut().insert(unit, false);
    let mut map = Box::new(crate::world::Map::new(1.0));
    map.rts.mSize = 4;
    map.rts.mU19561C = 4;
    map.reserve_tiles(16);
    map.reset_grid(16);
    let (index, _) = map.take_next_tile(0.).unwrap();
    map.set_grid_slot(3, 1, Some(index));
    let tile = map.tile_mut(3, 1).unwrap();
    tile.add_unit_raw(12);
    tile.add_unit_raw(13);
    map.init_unit_regions(2, 2);
    let regions = map.unit_regions_mut().unwrap();
    regions.add(1, 0, 12);
    regions.add(1, 0, 13);
    world.install_map(map);

    let mut fallback = World::default();
    let mut stored = Stored::with_world(&mut fallback, &world);
    assert_eq!(stored.map_size(), 4);
    assert_eq!(stored.region_units(handle), Some(vec![12, 13]));
    assert_eq!(stored.tile_units(3, 1), [13, 12]);
    assert!(stored.tile_units(-1, 1).is_empty());
    // Disabled capture must not attempt to resolve fixture handles as live victims.
    stored.capture_area(handle, 0, &[12, 13], [3, 1], 1., false);
}
