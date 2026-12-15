//! The herd over a fake world: the units by address, a scripted random stream, the calls recorded.

use std::collections::BTreeMap;

use ee_data::tables::EeDataAnimalFields;

use super::file::test_file;
use super::herd::*;

const HERD: u64 = 0x5000;
const PLAYER: u64 = 0x7000;
const ANIMAL: u64 = 0x9000;

use ee_base::math::types::Ge3DPoint;

#[derive(Debug, PartialEq)]
enum Goal {
    Attack(u64, u64),
    Move(u64, f32),
}

#[derive(Default)]
struct World {
    tries: usize,
    vulnerable: Option<u64>,
    units: BTreeMap<u64, EeHerdUnit>,
    refs: BTreeMap<u64, i64>,
    /// the draws `RANDOM_LONG` hands out in turn (then the minimum)
    draws: Vec<i64>,
    /// every long draw asked: (min, max)
    asked: Vec<(i64, i64)>,
    animal: Box<EeDataAnimalFields>,
    tiles: i64,
    hull: Vec<(i64, i64)>,
    media: BTreeMap<u64, i64>,
    off_map: bool,
    height: f32,
    formation_center: [f32; 3],
    goals: Vec<Goal>,
    fled: Vec<u64>,
    generate: f32,
    prey: Vec<u32>,
    prey_on_release: Option<Vec<u32>>,
    /// the formation's slots (x, y, z, heading)
    slots: Vec<[f32; 4]>,
}

impl World {
    fn new() -> World {
        let animal = EeDataAnimalFields {
            mAnimalID: 3,
            mHerdRadius: 6,
            mMinHerdSize: 4,
            mMaxHerdSize: 9,
            mMinBirthInterval: 100,
            mMaxBirthInterval: 200,
            mMinGrazeTime: 10,
            mMaxGrazeTime: 20,
            mMinTerritoryMargin: 2,
            mMaxTerritoryMargin: 6,
            mBreeds: true,
            ..Default::default()
        };
        World { animal: Box::new(animal), ..Default::default() }
    }
    fn unit(&mut self, p: u64, id: u32, x: i32, y: i32, hp: i32) {
        let u = EeHerdUnit {
            unit_id: id as _,
            handle: id,
            tile_x: x as _,
            tile_y: y as _,
            hit_points: hp as _,
            growth: 1.0,
            player: PLAYER,
            animal_id: 3,
            initialized: true,
            ..Default::default()
        };
        self.units.insert(p, u);
    }
}

impl AreaBounds for World {
    fn hull_bounds(&mut self) -> EeHerdRect {
        let xs = self.hull.iter().map(|t| t.0 as i32);
        let ys = self.hull.iter().map(|t| t.1 as i32);
        EeHerdRect {
            mLeft: xs.clone().min().unwrap_or(0),
            mRight: xs.max().unwrap_or(0),
            mTop: ys.clone().min().unwrap_or(0),
            mBottom: ys.max().unwrap_or(0),
        }
    }
    fn random_long(&mut self, min: i32, max: i32) -> i32 {
        self.asked.push((min as i64, max as i64));
        if self.draws.is_empty() {
            min
        } else {
            self.draws.remove(0) as i32
        }
    }
    fn map_tile(&mut self, _: i32, _: i32) -> bool {
        self.tries += 1;
        !self.off_map
    }
    fn hull_contains(&mut self, x: i32, y: i32) -> bool {
        self.hull.contains(&(i64::from(x), i64::from(y)))
    }
}
impl AreaHost for World {
    fn has_map(&mut self) -> bool {
        true
    }
    fn base_point(&mut self) -> EeHerdPoint {
        EeHerdPoint { mX: 5, mY: 6 }
    }
}
impl World {
    fn lookup(&self, id: u32) -> u64 {
        self.units.iter().find(|(_, u)| u.handle == id).map_or(0, |(&p, _)| p)
    }
}
impl HerdHost for World {
    fn this(&self) -> u64 {
        HERD
    }
    fn unit(&mut self, u: u64) -> EeHerdUnit {
        self.units[&u]
    }
    fn resolve_members(&mut self, ids: &[u32]) -> Vec<u64> {
        ids.iter().map(|&id| self.lookup(id)).collect()
    }
    fn resolve(&mut self, id: u32) -> u64 {
        self.lookup(id)
    }
    fn reference(&mut self, u: u64) {
        *self.refs.entry(u).or_default() += 1;
    }
    fn dereference(&mut self, u: u64) {
        *self.refs.entry(u).or_default() -= 1;
        if let Some(prey) = self.prey_on_release.take() {
            self.prey = prey;
        }
    }
    fn set_herd(&mut self, u: u64, herd: u64) {
        self.units.get_mut(&u).unwrap().herd = herd
    }
    fn set_graze(&mut self, u: u64, t: u32) {
        self.units.get_mut(&u).unwrap().graze_time = t
    }
    fn set_growth(&mut self, u: u64, growth: f32) {
        self.units.get_mut(&u).unwrap().growth = growth
    }
    fn draw(&mut self) -> f32 {
        self.generate
    }
    fn game_time(&mut self) -> i32 {
        1000
    }
    fn continent_of(&mut self, _: u64) -> u16 {
        1
    }
    fn continent_at(&mut self, _: i32, _: i32) -> u16 {
        1
    }
    fn continent(&mut self, _: u16) -> Option<(i64, EeHerdRect)> {
        None
    }
    fn area(&mut self, _: u32) -> u64 {
        0
    }
    fn map_edge(&mut self) -> u64 {
        0
    }
    fn area_create(&mut self, tiles: &[EeHerdPoint]) {
        self.hull = tiles.iter().map(|t| (t.mX as i64, t.mY as i64)).collect();
        self.tiles = tiles.len() as i64;
    }
    fn num_tiles(&mut self) -> i64 {
        self.tiles
    }
    fn closest_hull(&mut self, _: i32, _: i32) -> (i32, i32) {
        (0, 0)
    }
    fn nearest_prey(&mut self, _: u64, herds: &[u64]) -> Vec<u64> {
        if nearest_herd(herds, |_| 0.) == 0 {
            return Vec::new();
        }
        self.prey.iter().map(|&id| self.lookup(id)).collect()
    }
    fn tiles(&mut self) -> Vec<EeHerdPoint> {
        self.hull.iter().map(|&(x, y)| EeHerdPoint { mX: x as i32, mY: y as i32 }).collect()
    }
    fn units_in_rect(&mut self, _: EeHerdRect, _: u16, _: bool, _: bool) -> Vec<u64> {
        vec![]
    }
    fn stand(&mut self, _: u64, _: i32, _: i32, _: &[u32]) -> bool {
        false
    }
    fn media(&mut self, media: u64, load: bool) {
        *self.media.entry(media).or_default() += if load { 1 } else { -1 };
    }
    fn animal(&mut self, _: i32) -> u64 {
        ANIMAL
    }
    fn animal_media(&mut self, _: u64) -> u64 {
        0
    }
    fn flee(&mut self, u: u64) {
        self.fled.push(u)
    }
    fn can_damage(&mut self, unit: u64, _: i32) -> bool {
        self.vulnerable == Some(unit)
    }
    fn clear_attacker(&mut self, u: u64) {
        self.units.get_mut(&u).unwrap().last_attacker = 0
    }
    fn held(&mut self, _: u64, _: usize) -> u64 {
        0
    }
    fn waypoint(&mut self, _: u64, _: usize) -> Ge3DPoint {
        Ge3DPoint::default()
    }
    fn position(&mut self, u: u64) -> Ge3DPoint {
        let u = self.units[&u];
        Ge3DPoint { x: u.tile_x as f32, y: u.tile_y as f32, z: 0. }
    }
    fn distance_squared(&mut self, _: u64, _: u64) -> f32 {
        0.
    }
    fn map_z(&mut self, _: i32, _: i32) -> f32 {
        if self.off_map {
            0.
        } else {
            self.height
        }
    }
    fn map_size(&mut self) -> MapSize {
        MapSize::default()
    }
    fn other_herds(&mut self, _: u64) -> Vec<Candidate> {
        if self.prey.is_empty() {
            return vec![];
        }
        vec![Candidate { handle: HERD + 1, animal_id: 4, animal: ANIMAL + 1, continent: 0 }]
    }
    fn goals(&mut self, _: u64) -> usize {
        0
    }
    fn goal_location(&mut self, _: u64, _: usize) -> Option<[f32; 2]> {
        None
    }
    fn physical(&mut self, u: u64) -> [f32; 2] {
        let u = self.units[&u];
        [u.tile_x as f32 + 0.5, u.tile_y as f32 + 0.5]
    }
    fn flags(&mut self) -> (bool, bool) {
        (false, false)
    }
    fn goal_attack(&mut self, u: u64, target: u64) -> bool {
        self.goals.push(Goal::Attack(u, target));
        true
    }
    fn goal_move(&mut self, u: u64, at: Ge3DPoint, _: MoveGoal) -> bool {
        self.goals.push(Goal::Move(u, at.x));
        true
    }
    fn player(&mut self, _: u32) -> u64 {
        0
    }
    fn player_id(&mut self, _: u64) -> u32 {
        4
    }
    fn unit_by_id(&mut self, _: u32) -> u64 {
        0
    }
    fn animal_on_map(&mut self, _: u64) -> bool {
        true
    }
    fn animal_fields(&mut self, animal: u64) -> EeDataAnimalFields {
        if animal == ANIMAL + 1 {
            return EeDataAnimalFields::default();
        }
        *self.animal
    }
}

impl HerdTickHost for World {
    fn area_point(&mut self, _: u64) -> EeHerdPoint {
        EeHerdPoint::default()
    }
    fn set_grow_time(&mut self, u: u64, t: u32) {
        self.units.get_mut(&u).unwrap().grow_time = t
    }
    fn formation(&mut self, plan: Formation, ids: &[u32]) -> (Vec<u64>, Vec<Slot>) {
        let units =
            if matches!(plan, Formation::MoveTo { place: false, .. }) { Vec::new() } else { self.resolve_members(ids) };
        let center = match plan {
            Formation::MoveTo { center, .. } => center,
            Formation::Chase { target_id } => self.position(self.lookup(target_id)),
            Formation::Surround { target } => self.position(target),
        };
        self.formation_center = [center.x, center.y, center.z];
        let slots =
            self.slots.iter().map(|&[x, y, z, heading]| Slot { position: Ge3DPoint { x, y, z }, heading }).collect();
        (units, slots)
    }
    fn release_holder(&mut self, u: u64) {
        self.units.get_mut(&u).unwrap().holder = 0
    }
    fn birth(&mut self, _: u64, _: u64) {}
}

fn record() -> EeHerdFields {
    EeHerdFields {
        mBounds2: EeHerdRect::default(),
        mP94: EeHerdPoint::default(),
        mCenter: EeHerdPoint::default(),
        mAnimal: 0,
        mPathRequest: 0,
        mPlayer: 0,
        mLeader: NO_UNIT,
        mTarget: NO_UNIT,
        mFB8: 0.0,
        mAnimalID: 0,
        mGrazeAreaID: 0,
        mState: 0,
        mLC8: 0,
        mBirthTimer: 0,
        mFollowTime: 0,
        mNextUpdateTime: 0,
        mLD8: 0,
        mChaseTime: 0,
        mHuntTime: 0,
        mLE4: 0,
        mRadiusSquared: 0,
        mNumYoung: 0,
        mMaxUnits: 0,
        mContinent: 0,
        mID: 0,
        mBreeds: false,
        mIsActive: false,
        mLists: EeHerdLists::default(),
    }
}

fn units_of(f: &EeHerdFields) -> Vec<u32> {
    f.mLists.units.to_vec()
}

fn free(_f: &EeHerdFields) {}

/// A herd of the given units made by the constructor (draws at their minimum unless scripted).
fn herd_of(w: &mut World, units: &[u64]) -> EeHerdFields {
    let mut f = record();
    let mut h = Herd::new(w, &mut f);
    h.construct(PLAYER, 3, 1);
    for &u in units {
        h.add_unit(u);
    }
    f
}

#[test]
fn move_center_uses_half_depth_only_at_submerged_tiles() {
    let mut world = World::new();
    let mut fields = herd_of(&mut world, &[]);
    for (off_map, height, z) in [(false, -6.0, -3.0), (false, 2.0, 0.0), (true, -6.0, 0.0)] {
        world.off_map = off_map;
        world.height = height;
        Herd::new(&mut world, &mut fields).move_to(7, 2, 3);
        assert_eq!(world.formation_center, [7.5, 2.5, z]);
    }
}

#[test]
fn construct_draws_the_birth_timer_then_the_size() {
    let mut w = World::new();
    w.draws = vec![150, 7];
    let f = herd_of(&mut w, &[]);
    assert_eq!(w.asked, vec![(100, 200), (4, 9)]);
    assert_eq!((f.mBirthTimer, f.mMaxUnits, f.mRadiusSquared, f.mID), (150, 7, 36, 1));
    assert_eq!((f.mAnimal, f.mPlayer, f.mAnimalID, f.mIsActive), (ANIMAL, PLAYER, 3, true));
    free(&f);
}

#[test]
fn units_join_lead_and_leave() {
    let mut w = World::new();
    w.unit(0x100, 11, 10, 10, 40);
    w.unit(0x200, 12, 12, 11, 90);
    let mut f = herd_of(&mut w, &[0x100, 0x200]);
    assert_eq!(units_of(&f), vec![11, 12]);
    // the second, stronger animal leads (referenced twice: the herd, the leader)
    assert_eq!(f.mLeader, 12);
    assert_eq!((w.refs[&0x100], w.refs[&0x200]), (1, 2));
    assert_eq!(w.units[&0x100].herd, HERD);
    // the graze time: the clock plus the draw (the minimum here)
    assert_eq!(w.units[&0x100].graze_time, 1010);
    // the area from the units' tiles, from the last
    assert_eq!(w.hull, vec![(12, 11), (10, 10)]);
    let mut h = Herd::new(&mut w, &mut f);
    assert!(h.has_unit(0x200));
    assert!(h.remove_unit(0x200));
    assert!(!h.remove_unit(0x200));
    assert!(!h.has_unit(0x200));
    assert_eq!(units_of(&f), vec![11]);
    assert_eq!(f.mLeader, NO_UNIT);
    assert_eq!(w.refs[&0x200], 0);
    assert_eq!(w.units[&0x200].herd, 0);
    // every look loaded was unloaded but the one of the unit still in the herd
    assert_eq!(w.media.values().sum::<i64>(), 1);
    free(&f);
}

#[test]
fn the_territory_grows_by_a_margin() {
    let mut w = World::new();
    let mut f = herd_of(&mut w, &[]);
    w.draws = vec![3];
    Herd::new(&mut w, &mut f).create(&[EeHerdPoint { mX: 10, mY: 20 }, EeHerdPoint { mX: 14, mY: 22 }]);
    // the margin drawn from ((6 - 2) / 2, 6), then the corners pushed out by it
    assert_eq!(w.asked.last(), Some(&(2, 6)));
    assert_eq!(f.mBounds2, EeHerdRect { mBottom: 25, mLeft: 7, mRight: 17, mTop: 17 });
    free(&f);
}

#[test]
fn save_and_load_keep_the_record() {
    let mut w = World::new();
    w.unit(0x100, 11, 10, 10, 40);
    let mut f = herd_of(&mut w, &[0x100]);
    f.mState = 7;
    f.mCenter = EeHerdPoint { mX: 3, mY: 4 };
    f.mFB8 = 1.5;
    let mut bytes = test_file::Bytes::default();
    assert_eq!(Herd::new(&mut w, &mut f).save(0, 300, &mut test_file::file(&mut bytes)), 0);
    let mut g = record();
    bytes.at = 0;
    assert_eq!(Herd::new(&mut w, &mut g).load(0, 300, &mut test_file::file(&mut bytes)), 0);
    assert_eq!(bytes.at, bytes.data.len());
    // the animal and player as their saved ids, the leader as its unit id
    assert_eq!((g.mAnimal, g.mPlayer, g.mLeader, g.mTarget), (3, 4, 11, NO_UNIT));
    assert_eq!((g.mState, g.mCenter, g.mFB8, g.mID), (7, EeHerdPoint { mX: 3, mY: 4 }, 1.5, 1));
    assert_eq!((g.mBounds2, g.mMaxUnits, g.mBreeds), (f.mBounds2, f.mMaxUnits, f.mBreeds));
    assert_eq!(units_of(&g), vec![11]);
    free(&f);
    free(&g);
}

#[test]
fn a_shuffle_draws_once_a_position_from_the_second() {
    let mut w = World::new();
    for i in 0..4u32 {
        w.unit(0x100 * u64::from(i + 1), 20 + i, 10, 10, 40);
    }
    let mut f = herd_of(&mut w, &[0x100, 0x200, 0x300, 0x400]);
    w.asked.clear();
    f.mState = 7;
    // a chase with no target ends at once: the graze times reset after a shuffle, the chase timer drawn
    Herd::new(&mut w, &mut f).update(5000);
    assert_eq!(&w.asked[..3], &[(0, 1), (0, 2), (0, 3)]);
    assert!(w.units.values().all(|u| u.graze_time == 0));
    assert_eq!((f.mState, f.mNextUpdateTime), (0, 6000));
    free(&f);
}

#[test]
fn a_leaving_herd_is_gone_once_every_unit_is_off_the_map() {
    let mut w = World::new();
    w.unit(0x100, 11, 10, 10, 40);
    let mut f = herd_of(&mut w, &[0x100]);
    f.mState = 0xa;
    w.off_map = true;
    Herd::new(&mut w, &mut f).update(5000);
    assert_eq!(f.mState, 0xb);
    free(&f);
}

#[test]
fn random_points_keep_signed_coordinates_and_draw_x_then_y() {
    let mut w = World { hull: vec![(-5, 3), (-3, 7)], draws: vec![2, 4], ..World::new() };
    assert_eq!(random_area_point(&mut w), EeHerdPoint { mX: -3, mY: 7 });
    assert_eq!(w.asked, [(0, 2), (0, 4)]);
    assert_eq!(w.tries, 1);
}

#[test]
fn the_random_point_falls_back_to_the_area_after_sixteen_tries() {
    let mut w = World { off_map: true, ..World::new() };
    let point = random_area_point(&mut w);
    assert_eq!(w.tries, 16);
    assert_eq!(w.asked.len(), 32);
    assert_eq!(point, EeHerdPoint { mX: 5, mY: 6 });
}

#[test]
fn a_hit_animal_flees_unless_a_predator_strikes_back() {
    let mut w = World::new();
    w.unit(0x100, 11, 10, 10, 40);
    w.unit(0x900, 50, 12, 10, 80);
    w.vulnerable = Some(0x900);
    let mut f = herd_of(&mut w, &[0x100]);
    w.units.get_mut(&0x100).unwrap().last_attacker = 0x900;
    w.units.get_mut(&0x100).unwrap().attack = 5;
    // a harmless animal flees, and forgets its attacker
    Herd::new(&mut w, &mut f).handle_unit_hit(0x100);
    assert_eq!((w.fled.clone(), w.goals.len()), (vec![0x100], 0));
    assert_eq!(w.units[&0x100].last_attacker, 0);
    // a predator strikes back when the draw is not below 0.75
    w.animal.mIsPredator = true;
    w.generate = 0.8;
    w.units.get_mut(&0x100).unwrap().last_attacker = 0x900;
    Herd::new(&mut w, &mut f).handle_unit_hit(0x100);
    assert_eq!(w.goals, vec![Goal::Attack(0x100, 0x900)]);
    assert_eq!(w.fled.len(), 1);
    free(&f);
}

#[test]
fn the_whole_herd_attacks_back_from_the_last() {
    let mut w = World::new();
    w.unit(0x100, 11, 10, 10, 40);
    w.unit(0x200, 12, 10, 11, 40);
    w.unit(0x900, 50, 12, 10, 80);
    w.vulnerable = Some(0x900);
    let mut f = herd_of(&mut w, &[0x100, 0x200]);
    w.units.get_mut(&0x100).unwrap().last_attacker = 0x900;
    w.units.get_mut(&0x100).unwrap().attack = 5;
    Herd::new(&mut w, &mut f).attack_back(0x100, true);
    assert_eq!(w.goals, vec![Goal::Attack(0x200, 0x900), Goal::Attack(0x100, 0x900)]);
    // an animal that cannot hurt does not
    w.goals.clear();
    w.units.get_mut(&0x100).unwrap().attack = 0;
    Herd::new(&mut w, &mut f).attack_back(0x100, true);
    assert!(w.goals.is_empty());
    free(&f);
}

#[test]
fn hunting_follows_the_roster_after_releasing_the_old_target() {
    let mut w = World::new();
    w.animal.mIsPredator = true;
    w.unit(0x100, 11, 10, 10, 40);
    w.unit(0x200, 12, 20, 10, 40);
    w.unit(0x300, 13, 21, 10, 40);
    w.unit(0x400, 14, 22, 10, 40);
    let mut f = herd_of(&mut w, &[0x100]);
    f.mTarget = 12;
    f.mIsActive = true;
    f.mBreeds = false;
    f.mFollowTime = 0;
    f.mContinent = 0;
    w.prey = vec![12];
    w.prey_on_release = Some(vec![13, 14]);
    // Resolve the new members in order. Reverse iteration and <= favor
    // the first member when two targets are equally far away.
    Herd::new(&mut w, &mut f).update(1);
    assert_eq!((f.mState, f.mTarget), (2, 13));
    assert_eq!(w.refs.get(&0x300), Some(&1));
    free(&f);
}

#[test]
fn a_surrounding_herd_attacks_when_its_follow_time_is_up() {
    let mut w = World::new();
    w.unit(0x100, 11, 10, 10, 40);
    w.unit(0x200, 12, 20, 10, 40);
    w.unit(0x900, 50, 15, 10, 80);
    // the last slot (taken first) is by the second animal
    w.slots = vec![[10.0, 10.0, 0.0, 0.0], [20.0, 10.0, 0.0, 0.0]];
    let mut f = herd_of(&mut w, &[0x100, 0x200]);
    f.mTarget = 50;
    f.mState = 2;
    f.mFollowTime = 9000;
    // the target moved: the herd surrounds it, the nearest animal to each slot from the last
    Herd::new(&mut w, &mut f).update(5000);
    assert_eq!(w.goals, vec![Goal::Move(0x200, 20.), Goal::Move(0x100, 10.)]);
    assert_eq!((f.mCenter, f.mState, f.mNextUpdateTime), (EeHerdPoint { mX: 15, mY: 10 }, 2, 7000));
    // the follow time is up: every animal attacks (from the last), the state is the attack's
    w.goals.clear();
    Herd::new(&mut w, &mut f).update(9000);
    assert_eq!(w.goals, vec![Goal::Attack(0x200, 0x900), Goal::Attack(0x100, 0x900)]);
    assert_eq!(f.mState, 3);
    free(&f);
}

/// As the town's: a herd body's changed members are written back, a nested write to another member kept.
#[test]
fn a_herd_bodys_changes_merge_over_a_nested_write() {
    let before = EeHerdFields { mState: 2, ..Default::default() };
    let mut after = before.clone();
    after.mState = 7;
    after.mLists.units.push(42);
    let mut stored = before.clone();
    stored.mIsActive = !before.mIsActive;
    stored.merge_changed(&before, after);
    assert_eq!((stored.mState, stored.mIsActive, stored.mLists.units.as_slice()), (7, !before.mIsActive, &[42][..]));
}

#[test]
fn nearest_herd_uses_reverse_tie_order_and_resets_after_zero_distance() {
    let mut order = Vec::new();
    let chosen = nearest_herd(&[1, 2, 3], |id| {
        order.push(id);
        if id == 3 {
            0.0
        } else {
            7.0
        }
    });
    assert_eq!(order, [3, 2, 1]);
    assert_eq!(chosen, 1);
    assert_eq!(nearest_herd(&[], |_| unreachable!()), 0);
}
