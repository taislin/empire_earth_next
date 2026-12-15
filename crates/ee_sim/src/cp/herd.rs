//! Wild animal herds and their AI areas. A herd runs over a local copy of its
//! record because a host call can reenter it. For example, a newborn placed
//! by `GiveBirth` joins through its player's `AssignHerds`.
//!
//! The game merges only the changed members back into the live record.

#![allow(non_snake_case)]
// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]
// the original's tests read as it wrote them (`!(a < b)` is not `a >= b` for a NaN)
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::field_reassign_with_default)]

use std::collections::BTreeMap;

use ee_base::math::types::Ge3DPoint;
use ee_base::math::um;
use ee_data::tables::EeDataAnimalFields;

use super::file::SaveFile;

/// `EEUnitHandle`'s none.
pub const NO_UNIT: u32 = 0xffff_ffff;

/// `U2DRectangle<long>` (its layout: bottom, left, right, top).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeHerdRect {
    pub mBottom: i32,
    pub mLeft: i32,
    pub mRight: i32,
    pub mTop: i32,
}

impl EeHerdRect {
    /// `Extend`.
    fn extend(&mut self, x: i32, y: i32) {
        self.mLeft = self.mLeft.min(x);
        self.mRight = self.mRight.max(x);
        self.mTop = self.mTop.min(y);
        self.mBottom = self.mBottom.max(y);
    }
}

/// `U2DPoint<long>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeHerdPoint {
    pub mX: i32,
    pub mY: i32,
}

impl EeHerdPoint {
    pub(crate) fn new(x: i32, y: i32) -> EeHerdPoint {
        EeHerdPoint { mX: x, mY: y }
    }
}

/// The herd's lists (Rust's): the units (`mUnits`, unit handles in the original's order), the looks by unit id
/// (`mMedia`, `EEMedia*`), a loaded game's area tiles (from Load to RepairPointers; the original's side table).
#[derive(Default, Debug, Clone, PartialEq)]
pub struct EeHerdLists {
    pub units: Vec<u32>,
    media: BTreeMap<u32, u64>,
    loaded_tiles: Option<Vec<EeHerdPoint>>,
}

/// `EEHerd`'s members (+0x68 .. +0xf9 in the original; the media map is in [`EeHerdLists`]).
#[derive(Debug, Clone, PartialEq)]
pub struct EeHerdFields {
    /// +0x84 the territory
    pub mBounds2: EeHerdRect,
    /// +0x94
    pub mP94: EeHerdPoint,
    /// +0x9c the target's tile
    pub mCenter: EeHerdPoint,
    /// +0xa4 one-based animal table handle (a load's saved index until RepairPointers)
    pub mAnimal: u64,
    /// +0xa8 `UReferenceCounter*`: a path request (cancelled through the path manager)
    pub mPathRequest: u64,
    /// +0xac `EEPlayer*` (a load's saved id until RepairPointers)
    pub mPlayer: u64,
    /// +0xb0 the leader (a unit handle: its id)
    pub mLeader: u32,
    /// +0xb4 the target (a unit handle)
    pub mTarget: u32,
    pub mFB8: f32,
    /// +0xbc the animal index (the units' class `mAnimalID`)
    pub mAnimalID: u32,
    /// +0xc0 an area serial (`gContinentManager.GetArea`)
    pub mGrazeAreaID: u32,
    /// +0xc4 (0, 2, 3, 4, 7, 9, 0xa, 0xb)
    pub mState: u32,
    pub mLC8: u32,
    /// +0xcc the next birth
    pub mBirthTimer: u32,
    pub mFollowTime: u32,
    /// +0xd4 the next update
    pub mNextUpdateTime: u32,
    pub mLD8: u32,
    pub mChaseTime: u32,
    pub mHuntTime: u32,
    pub mLE4: u32,
    /// +0xe8 the animal's herd radius squared (the joining range)
    pub mRadiusSquared: i32,
    /// +0xec the young ones
    pub mNumYoung: i32,
    /// +0xf0 the most units
    pub mMaxUnits: i32,
    pub mContinent: u16,
    pub mID: u16,
    pub mBreeds: bool,
    pub mIsActive: bool,
    /// the lists (owned by value)
    pub mLists: EeHerdLists,
}

impl EeHerdFields {
    /// Writes the members a body changed on its copy (`after`, copied as `before`) over the World's record: a member
    /// written by nested code meanwhile, which the body left alone, is kept (cp/herd_game.rs `with_herd`).
    pub(crate) fn merge_changed(&mut self, before: &Self, after: Self) {
        let EeHerdFields {
            mBounds2,
            mP94,
            mCenter,
            mAnimal,
            mPathRequest,
            mPlayer,
            mLeader,
            mTarget,
            mFB8,
            mAnimalID,
            mGrazeAreaID,
            mState,
            mLC8,
            mBirthTimer,
            mFollowTime,
            mNextUpdateTime,
            mLD8,
            mChaseTime,
            mHuntTime,
            mLE4,
            mRadiusSquared,
            mNumYoung,
            mMaxUnits,
            mContinent,
            mID,
            mBreeds,
            mIsActive,
            mLists,
        } = after;
        macro_rules! changed {
            ($($m:ident),*) => {$(
                if $m != before.$m {
                    self.$m = $m;
                }
            )*};
        }
        changed!(
            mBounds2,
            mP94,
            mCenter,
            mAnimal,
            mPathRequest,
            mPlayer,
            mLeader,
            mTarget,
            mFB8,
            mAnimalID,
            mGrazeAreaID,
            mState,
            mLC8,
            mBirthTimer,
            mFollowTime,
            mNextUpdateTime,
            mLD8,
            mChaseTime,
            mHuntTime,
            mLE4,
            mRadiusSquared,
            mNumYoung,
            mMaxUnits,
            mContinent,
            mID,
            mBreeds,
            mIsActive,
            mLists
        );
    }
}

impl Default for EeHerdFields {
    fn default() -> Self {
        Self {
            mBounds2: EeHerdRect::default(),
            mP94: EeHerdPoint::default(),
            mCenter: EeHerdPoint::default(),
            mAnimal: 0,
            mPathRequest: 0,
            mPlayer: 0,
            mLeader: 0,
            mTarget: 0,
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
}

/// A herd (player/tech round 11: a Rust allocation; was the C++ class `EEHerd : EEAIArea, EeHerdFields`, ee/EEHerd.h):
/// the area first (the handle is its `EEAIArea*`: the continent manager's areas read the same way, astar objects.rs),
/// then the herd's record. Made by `ee_cp_herd_new`/`ee_cp_herd_new_default`, freed by `ee_cp_herd_delete`.
#[repr(C)]
pub struct EeCpHerdObj {
    pub area: crate::astar::objects::EeAStarAreaObj,
    pub herd: EeHerdFields,
}

/// A unit as the herd reads it (`EEComplexUnit` and its class; one host call).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeHerdUnit {
    /// `mUnitID`
    pub unit_id: u32,
    /// `EEUnitHandleID`: what a handle to it holds
    pub handle: u32,
    pub tile_x: i32,
    pub tile_y: i32,
    pub hit_points: i32,
    pub growth: f32,
    pub graze_time: u32,
    pub grow_time: u32,
    /// `mCommand ? mCommand->mType : 0`
    pub command: i32,
    /// `mWaypoints.size()`
    pub waypoints: i64,
    /// `mHeldUnits.size()`
    pub held: i64,
    /// `mHolder`
    pub holder: u64,
    /// `mHerd` (`EEHerd*`)
    pub herd: u64,
    pub herd_animal: Option<u64>,
    /// `mPlayer`
    pub player: u64,
    pub last_attacker: u64,
    /// `mStats->mModel` (its `EEMedia`)
    pub model: u64,
    /// the class's `mAttack`, `mAmmoType`, `mAnimalID`
    pub attack: i32,
    pub ammo_type: i32,
    pub animal_id: i32,
    pub disabled: bool,
    /// `mStats->mIsInitialized`
    pub initialized: bool,
    /// `GetGoal() != NULL`
    pub has_goal: bool,
    pub regrowing: bool,
    pub b34f: bool,
}

/// Queries shared by towns and herds when sampling their area.
pub trait AreaBounds {
    fn hull_bounds(&mut self) -> EeHerdRect;
    fn random_long(&mut self, min: i32, max: i32) -> i32;
    fn map_tile(&mut self, x: i32, y: i32) -> bool;
    fn hull_contains(&mut self, x: i32, y: i32) -> bool;
}
pub trait AreaHost: AreaBounds {
    fn has_map(&mut self) -> bool;
    fn base_point(&mut self) -> EeHerdPoint;
}
#[derive(Default)]
pub struct MapSize {
    pub width: u32,
    pub height: u32,
    /// The map's side length for placing young animals adjacent to their parent.
    pub side: i32,
}

pub enum Formation {
    Chase { target_id: u32 },
    MoveTo { center: Ge3DPoint, radius: f32, place: bool },
    Surround { target: u64 },
}

pub struct MoveGoal {
    pub forced: bool,
    pub face: bool,
    pub heading: f32,
    pub keep: bool,
}

/// `kActionIdle`, `kActionCircle` (ee/EEUnitAction.h).
const ACTION_IDLE: i32 = 5000;
const ACTION_CIRCLE: i32 = 1008;
/// `kContinentCategoryWater`.
const CONTINENT_WATER: i64 = 2;
/// `kHeightEpsilon`.
const HEIGHT_EPSILON: f32 = 0.01;
/// a unit off the map (`GetTileX()`).
const OFF_MAP: i32 = -10000;

/// Visit in reverse order. A zero distance resets the best comparison,
/// and ties replace the previous choice.
pub(super) fn nearest_herd(herds: &[u64], mut distance: impl FnMut(u64) -> f32) -> u64 {
    let mut best = 0.0;
    let mut chosen = 0;
    for &herd in herds.iter().rev() {
        let d = distance(herd);
        if best == 0.0 || d <= best {
            chosen = herd;
            best = d;
        }
    }
    chosen
}

/// Non-owning hunting candidate. Only the winner needs its unit roster.
pub struct Candidate {
    pub handle: u64,
    pub animal_id: u32,
    pub animal: u64,
    pub continent: u16,
}

/// The world the herd asks.
pub trait HerdHost: AreaBounds {
    /// The `EEHerd*` the herd is.
    fn this(&self) -> u64;
    fn unit(&mut self, u: u64) -> EeHerdUnit;
    fn resolve_members(&mut self, ids: &[u32]) -> Vec<u64>;
    fn resolve(&mut self, id: u32) -> u64;
    fn reference(&mut self, u: u64);
    fn dereference(&mut self, u: u64);
    fn set_herd(&mut self, u: u64, herd: u64);
    fn join(&mut self, unit: u64, herd: u64) -> (bool, u32) {
        self.set_herd(unit, herd);
        let animal = self.unit(unit);
        (animal.initialized, animal.graze_time)
    }
    fn set_graze(&mut self, u: u64, t: u32);
    fn set_growth(&mut self, u: u64, growth: f32);
    fn draw(&mut self) -> f32;
    fn game_time(&mut self) -> i32;
    fn continent_of(&mut self, u: u64) -> u16;
    fn continent_at(&mut self, x: i32, y: i32) -> u16;
    fn continent(&mut self, id: u16) -> Option<(i64, EeHerdRect)>;
    fn area(&mut self, id: u32) -> u64;
    fn map_edge(&mut self) -> u64;
    fn area_create(&mut self, tiles: &[EeHerdPoint]);
    fn num_tiles(&mut self) -> i64;
    fn closest_hull(&mut self, x: i32, y: i32) -> (i32, i32);
    fn nearest_prey(&mut self, hunter: u64, herds: &[u64]) -> Vec<u64>;
    fn tiles(&mut self) -> Vec<EeHerdPoint>;
    fn units_in_rect(&mut self, rect: EeHerdRect, continent: u16, huntable: bool, moving: bool) -> Vec<u64>;
    fn stand(&mut self, u: u64, x: i32, y: i32, members: &[u32]) -> bool;
    fn media(&mut self, media: u64, load: bool);
    fn animal(&mut self, index: i32) -> u64;
    fn animal_media(&mut self, animal: u64) -> u64;
    fn flee(&mut self, u: u64);
    fn can_damage(&mut self, unit: u64, ammo: i32) -> bool;
    fn clear_attacker(&mut self, u: u64);
    fn held(&mut self, u: u64, index: usize) -> u64;
    fn waypoint(&mut self, u: u64, index: usize) -> Ge3DPoint;
    fn position(&mut self, u: u64) -> Ge3DPoint;
    fn distance_squared(&mut self, a: u64, b: u64) -> f32;
    fn map_z(&mut self, x: i32, y: i32) -> f32;
    fn map_size(&mut self) -> MapSize;
    fn other_herds(&mut self, player: u64) -> Vec<Candidate>;
    fn goals(&mut self, u: u64) -> usize;
    fn goal_location(&mut self, u: u64, index: usize) -> Option<[f32; 2]>;
    fn physical(&mut self, u: u64) -> [f32; 2];
    fn flags(&mut self) -> (bool, bool);
    fn goal_attack(&mut self, u: u64, target: u64) -> bool;
    fn goal_move(&mut self, u: u64, at: Ge3DPoint, move_goal: MoveGoal) -> bool;
    fn player(&mut self, index: u32) -> u64;
    fn player_id(&mut self, player: u64) -> u32;
    fn unit_by_id(&mut self, id: u32) -> u64;
    fn animal_on_map(&mut self, u: u64) -> bool;
    fn animal_fields(&mut self, animal: u64) -> EeDataAnimalFields;
}

/// Only physics updates may move formations or advance births and growth.
pub trait HerdTickHost: HerdHost {
    fn area_point(&mut self, area: u64) -> EeHerdPoint;
    fn set_grow_time(&mut self, u: u64, t: u32);
    fn formation(&mut self, plan: Formation, ids: &[u32]) -> (Vec<u64>, Vec<Slot>);
    fn release_holder(&mut self, u: u64);
    fn birth(&mut self, parent: u64, animal: u64);
}

/// A slot of a placed formation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slot {
    pub position: Ge3DPoint,
    pub heading: f32,
}

/// The herd over its record and its host.
pub struct Herd<'h, H: HerdHost + ?Sized> {
    h: &'h mut H,
    f: &'h mut EeHerdFields,
}

impl<'h, H: HerdHost + ?Sized> Herd<'h, H> {
    pub fn new(h: &'h mut H, f: &'h mut EeHerdFields) -> Self {
        Herd { h, f }
    }

    fn f(&mut self) -> &mut EeHerdFields {
        self.f
    }
    fn lists(&mut self) -> &mut EeHerdLists {
        &mut self.f.mLists
    }
    /// Initializes leader and target handles to `NO_UNIT` on a freshly allocated herd.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn reset_handles(&mut self) {
        self.f().mLeader = NO_UNIT;
        self.f().mTarget = NO_UNIT;
    }

    fn unit_count(&mut self) -> usize {
        self.lists().units.len()
    }
    fn unit_handle(&mut self, i: usize) -> u32 {
        self.lists().units[i]
    }
    fn animal(&mut self) -> EeDataAnimalFields {
        let a = self.f().mAnimal;
        self.h.animal_fields(a)
    }

    /// `mUnits[i]` as the original's handle read it.
    fn unit_at(&mut self, i: usize) -> u64 {
        let handle = self.unit_handle(i);
        self.h.resolve(handle)
    }
    /// `mUnits` as a list of units (`assign(mUnits.begin(), mUnits.end())`).
    fn units(&mut self) -> Vec<u64> {
        self.h.resolve_members(&self.f.mLists.units)
    }
    fn random_float(&mut self, min: f32, max: f32) -> f32 {
        self.h.draw() * (max - min) + min
    }
    fn stand(&mut self, u: u64, x: i32, y: i32) -> bool {
        self.h.stand(u, x, y, &self.f.mLists.units)
    }

    // ---- the record's own steps
    /// `ReleaseLeader`.
    fn release_leader(&mut self) {
        let leader = self.f().mLeader;
        let p = self.h.resolve(leader);
        if p != 0 {
            self.h.dereference(p);
        }
        self.f().mLeader = NO_UNIT;
    }
    /// `ReleaseTarget`.
    fn release_target(&mut self) {
        let target = self.f().mTarget;
        let p = self.h.resolve(target);
        if p != 0 {
            self.h.dereference(p);
        }
        self.f().mTarget = NO_UNIT;
    }
    fn target(&mut self) -> u64 {
        let target = self.f().mTarget;
        self.h.resolve(target)
    }

    /// The constructor's body (`EEHerd(player, animal, id)` after `Clear`).
    pub fn construct(&mut self, player: u64, animal_index: i32, id: u16) {
        self.f().mLeader = NO_UNIT;
        self.f().mPathRequest = 0;
        self.f().mTarget = NO_UNIT;
        self.clear();
        self.f().mPlayer = player;
        self.f().mID = id;
        self.f().mAnimalID = animal_index as u32;
        let animal = self.h.animal(animal_index);
        self.f().mAnimal = animal;
        self.f().mPathRequest = 0;
        let a = self.animal();
        self.f().mRadiusSquared = a.mHerdRadius.wrapping_mul(a.mHerdRadius);
        self.f().mBreeds = a.mBreeds;
        if self.f().mBreeds {
            let t = self.h.random_long(a.mMinBirthInterval, a.mMaxBirthInterval);
            self.f().mBirthTimer = t as u32;
        }
        let n = self.h.random_long(a.mMinHerdSize, a.mMaxHerdSize);
        self.f().mMaxUnits = n;
    }

    /// `Clear`: no units, looks, path request, leader or target; the timers and state zeroed (the area kind is the
    /// C++'s: `SetAreaType(kAIAreaHerd)`).
    pub fn clear(&mut self) {
        self.clear_units();
        self.f().mBounds2 = EeHerdRect::default();
        self.f().mCenter = EeHerdPoint::default();
        self.f().mAnimal = 0;
        self.f().mPlayer = 0;
        let request = self.f().mPathRequest;
        if request != 0 {
            // `gPathManager.CancelAutoPathRequest(request)`, then `request->Dereference()` (request.rs)
            // SAFETY: the herd's reference to its live request
            crate::astar::request::cancel_and_release(request);
            self.f().mPathRequest = 0;
        }
        self.release_leader();
        self.release_target();
        let f = self.f();
        f.mNumYoung = 0;
        f.mP94 = EeHerdPoint::default();
        f.mFB8 = 0.0;
        f.mFollowTime = 0;
        f.mGrazeAreaID = 0;
        f.mState = 0;
        f.mBirthTimer = 0;
        f.mLE4 = 0;
        f.mNextUpdateTime = 0;
        f.mLD8 = 0;
        f.mMaxUnits = 0;
        f.mContinent = 0;
        f.mID = 0;
        f.mBreeds = false;
        f.mLC8 = 0;
        f.mChaseTime = 0;
        f.mHuntTime = 0;
        f.mAnimalID = 0x3e8;
        f.mRadiusSquared = 0x169;
        f.mIsActive = true;
    }

    /// `ClearUnits`: every unit released (those still in this herd detached), the looks forgotten (not unloaded).
    pub fn clear_units(&mut self) {
        let this = self.h.this();
        for i in (0..self.unit_count()).rev() {
            let u = self.unit_at(i);
            if self.h.unit(u).herd == this {
                self.h.set_herd(u, 0);
            }
            self.h.dereference(u);
        }
        self.lists().units.clear();
        self.lists().media.clear();
    }

    /// `AddUnit`: an animal joins (unchecked once the herd has tiles, else if `CanTake` accepts it); the area is made
    /// again when it is adult or the territory small.
    pub fn add_unit(&mut self, unit: u64) -> bool {
        let mut tiles = Vec::new();
        let mut result = false;
        if self.h.num_tiles() != 0 || self.can_take(unit, true) {
            result = true;
            let u = self.h.unit(unit);
            if u.growth != 1.0 {
                self.f().mNumYoung = self.f().mNumYoung.wrapping_add(1);
            }
            let continent = self.h.continent_of(unit);
            self.f().mContinent = continent;
            self.h.reference(unit);
            let this = self.h.this();
            let (initialized, graze_time) = self.h.join(unit, this);
            self.lists().units.push(u.handle);
            self.f().mIsActive = initialized;
            let a = self.animal();
            let now = self.h.game_time();
            if now >= 0 {
                let r = self.h.random_long(a.mMinGrazeTime, a.mMaxGrazeTime);
                self.h.set_graze(unit, (now as i32).wrapping_add(r) as u32);
            } else {
                self.h.set_graze(unit, graze_time.wrapping_add(a.mMinGrazeTime as u32));
            }
            for i in (0..self.unit_count()).rev() {
                let p = self.unit_at(i);
                let t = self.h.unit(p);
                tiles.push(EeHerdPoint::new(t.tile_x, t.tile_y));
            }
            let u = self.h.unit(unit);
            self.set_unit_media(u.model, u.unit_id);
            let b = self.f().mBounds2;
            if u.growth == 1.0 || (b.mRight.wrapping_sub(b.mLeft) <= 4 && b.mBottom.wrapping_sub(b.mTop) <= 4) {
                self.create(&tiles);
            }
            if self.h.unit(unit).regrowing {
                self.f().mState = 10;
            }
        }
        result
    }

    /// `HandleUnitHit`: a predator strikes back one time in four at an attacker it can hurt, else the animal flees;
    /// its last attacker is forgotten.
    pub fn handle_unit_hit(&mut self, unit: u64) {
        let u = self.h.unit(unit);
        let attacker = u.last_attacker;
        let herd = u.herd;
        let herd_animal = if herd == self.h.this() { self.f.mAnimal } else { u.herd_animal.expect("live herd fields") };
        let predator = self.h.animal_fields(herd_animal).mIsPredator;
        if predator && !(self.h.draw() < 0.75) {
            if attacker != 0 && u.attack > 0 && self.h.can_damage(attacker, u.ammo_type) {
                self.attack(attacker, &[unit]);
            }
        } else {
            self.h.flee(unit);
        }
        self.h.clear_attacker(unit);
    }

    /// `Attack`: an attack goal per unit, from the last.
    fn attack(&mut self, target: u64, units: &[u64]) {
        for &u in units.iter().rev() {
            self.h.goal_attack(u, target);
        }
    }

    /// `Attack` over the herd's own list (read live, as the original's reference was).
    fn attack_all(&mut self, target: u64) {
        for i in (0..self.unit_count()).rev() {
            let u = self.unit_at(i);
            self.h.goal_attack(u, target);
        }
    }

    fn target_moving(&mut self) -> bool {
        let t = self.target();
        if t == 0 {
            return false;
        }
        let u = self.h.unit(t);
        u.tile_x != OFF_MAP && u.waypoints > 1 && u.hit_points > 0
    }

    /// `Chase`: on a water continent, a random moving ship when the target is lost; the herd circles it or heads for
    /// one of its next waypoints. Whether there is a live moving target.
    pub fn chase(&mut self) -> bool
    where
        H: HerdTickHost,
    {
        let continent = self.f().mContinent;
        if let Some((category, hull)) = self.h.continent(continent) {
            if category == CONTINENT_WATER && !self.target_moving() {
                self.release_target();
                let targets = self.h.units_in_rect(hull, continent, false, true);
                if !targets.is_empty() {
                    let i = self.h.random_long(0, (targets.len() as i32).wrapping_sub(1));
                    let t = targets[i as usize];
                    let handle = self.h.unit(t).handle;
                    self.f().mTarget = handle;
                    self.h.reference(t);
                    let u = self.h.unit(t);
                    self.f().mCenter = EeHerdPoint::new(u.tile_x, u.tile_y);
                }
            }
        }
        if self.target_moving() {
            let plan = Formation::Chase { target_id: self.f.mTarget };
            let (mut units, slots) = self.h.formation(plan, &self.f.mLists.units);
            while let Some(&u) = units.last() {
                let info = self.h.unit(u);
                if info.tile_x != OFF_MAP && !info.disabled {
                    let mut heading = 0.0;
                    let mut face = false;
                    let location;
                    let target = self.target();
                    if self.h.distance_squared(u, target) > 9.0 && !slots.is_empty() {
                        let i = self.h.random_long(0, (slots.len() as i32).wrapping_sub(1)) as usize;
                        location = slots[i].position;
                        face = true;
                        heading = slots[i].heading;
                    } else {
                        let mut waypoint = self.h.random_long(1, 7) as i64;
                        let count = self.h.unit(target).waypoints;
                        if waypoint >= count {
                            waypoint = count;
                        }
                        // the clamp lands one past the last waypoint: that slot reads as the zero location
                        location = if waypoint < count {
                            self.h.waypoint(target, waypoint as usize)
                        } else {
                            Ge3DPoint::default()
                        };
                    }
                    self.h.goal_move(u, location, MoveGoal { forced: true, face, heading, keep: false });
                }
                units.pop();
            }
            true
        } else {
            self.release_target();
            false
        }
    }

    /// `MoveTo`: every animal walks through all the slots of a ring of `radius` round the tile (on the herd's
    /// continent). Whether any animal was ordered.
    pub fn move_to(&mut self, x: i32, y: i32, radius: u32) -> bool
    where
        H: HerdTickHost,
    {
        let mut result = false;
        let mut center = Ge3DPoint { x: x as f32 + 0.5, y: y as f32 + 0.5, z: 0.0 };
        let z = self.h.map_z(x, y);
        if z < 0.0 {
            center.z = z * 0.5;
        }
        let dims = self.h.map_size();
        let on_map = (x as u32) < dims.width && (y as u32) < dims.height;
        let place = on_map && self.h.continent_at(x, y) == self.f().mContinent;
        let plan = Formation::MoveTo { center, radius: radius as f32, place };
        let (mut units, slots) = self.h.formation(plan, &self.f.mLists.units);
        if place {
            while let Some(&u) = units.last() {
                let info = self.h.unit(u);
                if info.tile_x != OFF_MAP && !info.disabled {
                    result = true;
                    for slot in slots.iter().rev() {
                        self.h.goal_move(
                            u,
                            slot.position,
                            MoveGoal { forced: false, face: true, heading: slot.heading, keep: true },
                        );
                    }
                }
                units.pop();
            }
        }
        result
    }

    /// `Hunt`: on a water continent, a random fishing boat to circle. Whether the herd was ordered.
    pub fn hunt(&mut self) -> bool
    where
        H: HerdTickHost,
    {
        let continent = self.f().mContinent;
        match self.h.continent(continent) {
            Some((category, _)) if category == CONTINENT_WATER => {}
            _ => return false,
        }
        self.release_target();
        let units = self.prey(continent);
        if units.is_empty() {
            return false;
        }
        let i = self.h.random_long(0, (units.len() as i32).wrapping_sub(1));
        let t = units[i as usize];
        let info = self.h.unit(t);
        self.f().mTarget = info.handle;
        self.h.reference(t);
        let info = self.h.unit(t);
        self.f().mCenter = EeHerdPoint::new(info.tile_x, info.tile_y);
        let radius = self.h.random_long(2, 5);
        self.move_to(info.tile_x, info.tile_y, radius as u32)
    }

    /// `GetPrey`: the living fishing boats in the bounds of the herd's continent (on `continent` unless 0).
    fn prey(&mut self, continent: u16) -> Vec<u64> {
        let own = self.f().mContinent;
        match self.h.continent(own) {
            Some((_, hull)) => self.h.units_in_rect(hull, continent, true, false),
            None => Vec::new(),
        }
    }

    /// `PickLeader`: the unit with the most hit points leads, with the leader's look (the old one's back).
    pub fn pick_leader(&mut self) {
        let mut best = 0u64;
        let mut best_hp = 0;
        for i in 0..self.unit_count() {
            let u = self.unit_at(i);
            let hp = self.h.unit(u).hit_points;
            if best != 0 {
                if hp > best_hp {
                    best = u;
                    best_hp = hp;
                }
            } else {
                best = u;
                best_hp = hp;
            }
        }
        let leader = self.f().mLeader;
        let leader = self.h.resolve(leader);
        if best == 0 || best == leader {
            return;
        }
        let animal = self.f().mAnimal;
        let media = self.h.animal_media(animal);
        if media != 0 {
            let id = self.h.unit(best).unit_id;
            self.set_unit_media(media, id);
        }
        if leader != 0 {
            let l = self.h.unit(leader);
            self.set_unit_media(l.model, l.unit_id);
        }
        self.release_leader();
        self.f().mLeader = self.h.unit(best).handle;
        self.h.reference(best);
    }

    /// `Create` (the area's override): the area made, then (unless a load) the territory widened by a random
    /// margin; then `PickLeader`. A 0.254 save's loaded area keeps its territory and leader.
    pub fn create(&mut self, tiles: &[EeHerdPoint]) {
        self.h.area_create(tiles);
        let (loading, _) = self.h.flags();
        if loading && self.lists().loaded_tiles.is_some() {
            return;
        }
        let b = self.f().mBounds2;
        let big = b.mRight.wrapping_sub(b.mLeft) > 4 || b.mBottom.wrapping_sub(b.mTop) > 4;
        if !(loading && big) {
            let bounds = self.h.hull_bounds();
            self.f().mBounds2 = bounds;
            let a = self.animal();
            let margin = self
                .h
                .random_long(a.mMaxTerritoryMargin.wrapping_sub(a.mMinTerritoryMargin) / 2, a.mMaxTerritoryMargin);
            let b = self.f().mBounds2;
            let y = b.mTop.wrapping_sub(margin).max(0);
            let x = b.mLeft.wrapping_sub(margin).max(0);
            self.f().mBounds2.extend(x, y);
            let b = self.f().mBounds2;
            self.f().mBounds2.extend(b.mRight.wrapping_add(margin), b.mBottom.wrapping_add(margin));
        }
        self.pick_leader();
    }

    /// `Graze`: a free animal walks to a random tile it can stand on (the graze area's, else the territory's); its
    /// young follow to tiles near it.
    pub fn graze(&mut self, unit: u64, time: u32)
    where
        H: HerdTickHost,
    {
        let mut tried: Vec<EeHerdPoint> = Vec::new();
        let area_id = self.f().mGrazeAreaID;
        let area = self.h.area(area_id);
        let mut found = false;
        let u = self.h.unit(unit);
        if u.holder != 0 {
            return;
        }
        let mut tile = EeHerdPoint::new(u.tile_x, u.tile_y);
        let continent = self.h.continent_at(tile.mX, tile.mY);
        if area != 0 {
            let mut i = 0;
            while i < 15 && !found {
                tile = self.h.area_point(area);
                found = self.stand(unit, tile.mX, tile.mY);
                i += 1;
            }
        }
        let mut j = 0;
        while j < 15 && !found {
            tile = self.random_tile();
            found = self.stand(unit, tile.mX, tile.mY);
            j += 1;
        }
        let dims = self.h.map_size();
        if !((tile.mX as u32) < dims.width)
            || !((tile.mY as u32) < dims.height)
            || self.h.continent_at(tile.mX, tile.mY) != continent
        {
            return;
        }
        let mut location = Ge3DPoint::default();
        location.x = tile.mX as f32 + self.random_float(HEIGHT_EPSILON, 0.99);
        location.y = tile.mY as f32 + self.random_float(HEIGHT_EPSILON, 0.99);
        let a = self.animal();
        let moved = self.h.goal_move(
            unit,
            location,
            MoveGoal { forced: !a.mIsPredator, face: false, heading: 0.0, keep: false },
        );
        let r = self.h.random_long(a.mMinGrazeTime, a.mMaxGrazeTime);
        self.h.set_graze(unit, (r as u32).wrapping_add(time));
        if !moved || self.h.unit(unit).held == 0 {
            return;
        }
        let start = tile;
        let top = start.mY.wrapping_sub(1).max(0);
        let left = start.mX.wrapping_sub(1).max(0);
        let limit = dims.side.wrapping_sub(1);
        let right = start.mX.wrapping_add(1).min(limit);
        let bottom = start.mY.wrapping_add(1).min(limit);
        let held = self.h.unit(unit).held;
        for k in (0..held).rev() {
            let young = self.h.held(unit, k as usize);
            tile = start;
            if self.h.unit(young).growth > 0.79 {
                found = false;
                let mut other = EeHerdPoint::default();
                let mut m = 0;
                while !found && m < 5 {
                    other.mX = self.h.random_long(0, right.wrapping_sub(left)).wrapping_add(left);
                    other.mY = self.h.random_long(0, bottom.wrapping_sub(top)).wrapping_add(top);
                    if !tried.contains(&other) {
                        found = self.stand(young, other.mX, other.mY);
                    }
                    m += 1;
                }
                if found {
                    tried.push(other);
                    tile = other;
                }
            }
            location.x = tile.mX as f32 + self.random_float(HEIGHT_EPSILON, 0.99);
            location.y = tile.mY as f32 + self.random_float(HEIGHT_EPSILON, 0.99);
            self.h.goal_move(
                young,
                location,
                MoveGoal { forced: !a.mIsPredator, face: false, heading: 0.0, keep: false },
            );
            let r = self.h.random_long(a.mMinGrazeTime, a.mMaxGrazeTime);
            self.h.set_graze(young, (r as u32).wrapping_add(time));
        }
    }

    /// `FindMother`: the parent of a newborn (rarely one with one or two young, else an adult with none, or failing
    /// that one with young); none when the pick has more than two.
    fn find_mother(&mut self) -> u64 {
        let mut result = 0u64;
        let mut best = 0u64;
        let mut count: i64 = -1;
        if self.h.draw() <= 0.065 {
            for i in (0..self.unit_count()).rev() {
                let p = self.unit_at(i);
                let u = self.h.unit(p);
                if u.tile_x == OFF_MAP || u.disabled || u.held <= 0 || u.held > 2 {
                    continue;
                }
                result = p;
                count = u.held;
                break;
            }
        }
        if result == 0 {
            for j in (0..self.unit_count()).rev() {
                let p = self.unit_at(j);
                let u = self.h.unit(p);
                if u.growth != 1.0 || u.tile_x == OFF_MAP || u.disabled {
                    continue;
                }
                if u.held != 0 {
                    best = p;
                    if count < 0 || count >= u.held {
                        count = u.held;
                    }
                } else {
                    result = p;
                    count = 0;
                    break;
                }
            }
            if result == 0 && best != 0 {
                result = best;
            }
        }
        if count > 2 {
            result = 0;
        }
        result
    }

    /// `GetRandomTile`: a random tile of the territory.
    fn random_tile(&mut self) -> EeHerdPoint {
        let b = self.f().mBounds2;
        let x = self.h.random_long(0, b.mRight.wrapping_sub(b.mLeft));
        let px = b.mLeft.wrapping_add(x);
        let b = self.f().mBounds2;
        let y = self.h.random_long(0, b.mBottom.wrapping_sub(b.mTop));
        EeHerdPoint::new(px, b.mTop.wrapping_add(y))
    }

    /// `AttackBack`: the hit animal (or the whole herd) attacks its last attacker when it can hurt it.
    pub fn attack_back(&mut self, unit: u64, all: bool) {
        let u = self.h.unit(unit);
        let attacker = u.last_attacker;
        if attacker == 0 || u.attack <= 0 {
            return;
        }
        if !self.h.can_damage(attacker, u.ammo_type) {
            return;
        }
        let units = if all { self.units() } else { vec![unit] };
        self.attack(attacker, &units);
    }

    /// `GrowUnit`: a young one grows a step; an adult is let go by its parent.
    fn grow_unit(&mut self, unit: u64)
    where
        H: HerdTickHost,
    {
        let a = self.animal();
        let mut growth = a.mGrowthStep + self.h.unit(unit).growth;
        if 1.0 < growth {
            growth = 1.0;
        }
        self.h.set_growth(unit, growth);
        let t = (self.h.game_time() as u32).wrapping_add(a.mGrowInterval as u32);
        self.h.set_grow_time(unit, t);
        let u = self.h.unit(unit);
        if !(u.growth >= 1.0) || u.holder == 0 {
            return;
        }
        self.f().mNumYoung = self.f().mNumYoung.wrapping_sub(1);
        self.h.release_holder(unit);
    }

    /// `FollowNearestHerd`: the herd surrounds the animal nearest its leader in the nearest other herd of another,
    /// harmless animal on its continent. Whether the herd has a target.
    fn follow_nearest_herd(&mut self) -> bool
    where
        H: HerdTickHost,
    {
        let leader = self.f().mLeader;
        let mut leader = self.h.resolve(leader);
        if leader == 0 {
            leader = if self.unit_count() > 0 { self.unit_at(0) } else { 0 };
        }
        let this = self.h.this();
        let player = self.f().mPlayer;
        let all = self.h.other_herds(player);
        let (own_animal, own_continent) = (self.f().mAnimalID, self.f().mContinent);
        let mut herds = Vec::new();
        for Candidate { handle: herd, animal_id, animal, continent } in all {
            if animal_id != own_animal
                && animal != 0
                && !self.h.animal_fields(animal).mIsPredator
                && continent == own_continent
            {
                herds.push(herd);
            }
        }
        self.release_target();
        if !herds.is_empty() {
            // Releasing the previous target can mutate the live roster.
            let others = self.h.nearest_prey(this, &herds);
            let mut target = 0u64;
            let mut nearest = 0.0f32;
            for &u in others.iter().rev() {
                let d = self.h.distance_squared(leader, u);
                if target == 0 || d <= nearest {
                    target = u;
                    nearest = d;
                }
            }
            if target != 0 {
                self.surround(target);
            }
        }
        self.target() != 0
    }

    /// `Update`: the young that are due grow, the state's handler runs, the next update is set.
    pub fn update(&mut self, time: u32)
    where
        H: HerdTickHost,
    {
        let mut delay: u32 = 1000;
        if self.f().mNumYoung != 0 {
            self.f().mNumYoung = 0;
            for i in (0..self.unit_count()).rev() {
                let u = self.unit_at(i);
                let info = self.h.unit(u);
                if !(info.growth < 1.0) {
                    continue;
                }
                self.f().mNumYoung = self.f().mNumYoung.wrapping_add(1);
                if info.grow_time <= time {
                    self.grow_unit(u);
                }
            }
        }
        match self.f().mState {
            0 => delay = self.update_resting(time),
            2 => delay = self.update_surrounding(time),
            3 => delay = self.update_attacking(time),
            4 => delay = 1000,
            7 => delay = self.update_chasing(time),
            9 => delay = self.update_hunting(time),
            0xa => delay = self.update_leaving(),
            _ => {}
        }
        self.f().mNextUpdateTime = delay.wrapping_add(time);
    }

    /// `RemoveUnit`: an animal leaves (leader, herd link, look); the area is made again once the herd is empty.
    pub fn remove_unit(&mut self, unit: u64) -> bool {
        let mut tiles = Vec::new();
        let mut at = None;
        for i in 0..self.unit_count() {
            if self.unit_at(i) == unit {
                at = Some(i);
                break;
            }
        }
        let Some(at) = at else {
            return false;
        };
        self.lists().units.remove(at);
        self.h.dereference(unit);
        for i in (0..self.unit_count()).rev() {
            let u = self.unit_at(i);
            let t = self.h.unit(u);
            tiles.push(EeHerdPoint::new(t.tile_x, t.tile_y));
        }
        let leader = self.f().mLeader;
        if unit == self.h.resolve(leader) {
            self.release_leader();
        }
        let this = self.h.this();
        let u = self.h.unit(unit);
        if u.herd == this && u.herd != 0 {
            self.h.set_herd(unit, 0);
        }
        self.remove_unit_media(u.unit_id);
        let (_, clearing) = self.h.flags();
        if !clearing && tiles.is_empty() {
            self.create(&tiles);
        }
        true
    }

    /// `HasUnit`.
    pub fn has_unit(&mut self, unit: u64) -> bool {
        (0..self.unit_count()).any(|i| self.unit_at(i) == unit)
    }

    /// `GiveBirth`: a newborn held by a parent (when one is found); the next birth set.
    fn give_birth(&mut self, time: u32) -> bool
    where
        H: HerdTickHost,
    {
        let parent = self.find_mother();
        let mut result = false;
        if parent != 0 {
            let animal = self.f().mAnimal;
            self.h.birth(parent, animal);
            result = true;
        }
        let a = self.animal();
        let r = self.h.random_long(a.mMinBirthInterval, a.mMaxBirthInterval);
        self.f().mBirthTimer = (r as u32).wrapping_add(time);
        result
    }

    /// `ResetGrazeTimes`: the animals graze at once (all, or the first `index` after an optional shuffle).
    fn reset_graze_times(&mut self, index: i32, shuffle: bool) {
        let mut units = self.units();
        if shuffle && !units.is_empty() {
            // Dinkum's random_shuffle (EEAIRandomShuffle): a draw of GetRandom(0, count - 1) per position from the second
            for (count, at) in (2 as i32..).zip(1..units.len()) {
                let j = self.h.random_long(0, (count - 1).max(0));
                units.swap(at, j as usize);
            }
        }
        if index >= 0 && (index as usize) < units.len() {
            units.truncate(index as usize);
        }
        for &u in units.iter().rev() {
            self.h.set_graze(u, 0);
        }
    }

    /// `SetUnitMedia`: the look kept for a unit id, loaded (the one it replaces unloaded).
    fn set_unit_media(&mut self, media: u64, key: u32) {
        match self.lists().media.get(&key).copied() {
            Some(old) => {
                if media != old {
                    self.h.media(old, false);
                    self.lists().media.insert(key, media);
                    self.h.media(media, true);
                }
            }
            None => {
                self.h.media(media, true);
                self.lists().media.insert(key, media);
            }
        }
    }

    /// `RemoveUnitMedia`.
    fn remove_unit_media(&mut self, key: u32) {
        if let Some(old) = self.lists().media.get(&key).copied() {
            self.h.media(old, false);
            self.lists().media.remove(&key);
        }
    }

    /// `CanTake`: the same player and animal, room left, and no tiles yet or (`check_range`) on the herd's continent
    /// within the herd radius of its hull.
    pub fn can_take(&mut self, unit: u64, check_range: bool) -> bool {
        let u = self.h.unit(unit);
        let mut result = false;
        if u.player == self.f().mPlayer
            && self.h.animal_on_map(unit)
            && self.f().mAnimalID == u.animal_id as u32
            && (self.unit_count() as u64) < (self.f().mMaxUnits as i64 as u64)
        {
            result = self.h.num_tiles() == 0;
            if !result && check_range {
                let id = self.h.continent_at(u.tile_x, u.tile_y);
                let continent = self.f().mContinent;
                if id == continent || continent == 0 {
                    result = self.h.hull_contains(u.tile_x, u.tile_y);
                    if !result {
                        let (cx, cy) = self.h.closest_hull(u.tile_x, u.tile_y);
                        let dx = cx.wrapping_sub(u.tile_x);
                        let dy = cy.wrapping_sub(u.tile_y);
                        result = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= self.f().mRadiusSquared;
                    }
                }
            }
        }
        result
    }

    /// `Surround`: the herd on a ring round the target (the nearest animal to each slot, from the last); it becomes
    /// the target.
    fn surround(&mut self, target: u64)
    where
        H: HerdTickHost,
    {
        let (mut units, mut slots) = self.h.formation(Formation::Surround { target }, &self.f.mLists.units);
        while !units.is_empty() && !slots.is_empty() {
            let mut best = 0u64;
            let mut best_index = 0usize;
            let mut best_distance = -1.0f32;
            let slot = *slots.last().unwrap();
            for i in (0..units.len()).rev() {
                let p = self.h.position(units[i]);
                let d = slot.position.distance_to_squared(p);
                if best_distance != -1.0 && !(d < best_distance) {
                    continue;
                }
                best = units[i];
                best_index = i;
                best_distance = d;
            }
            units.remove(best_index);
            self.h.goal_move(
                best,
                slot.position,
                MoveGoal { forced: false, face: true, heading: slot.heading, keep: false },
            );
            slots.pop();
        }
        self.h.reference(target);
        self.release_target();
        let u = self.h.unit(target);
        self.f().mTarget = u.handle;
        self.f().mCenter = EeHerdPoint::new(u.tile_x, u.tile_y);
    }

    /// `UpdateSurrounding` (state 2): the herd follows the moving target and attacks once the follow timer runs out;
    /// it rests again when the target is gone.
    fn update_surrounding(&mut self, time: u32) -> u32
    where
        H: HerdTickHost,
    {
        let t = self.target();
        if t != 0 && self.h.unit(t).hit_points > 0 {
            let u = self.h.unit(t);
            if EeHerdPoint::new(u.tile_x, u.tile_y) != self.f().mCenter {
                self.surround(t);
            }
            if self.f().mFollowTime <= time {
                let t = self.target();
                self.attack_all(t);
                self.f().mState = 3;
            }
        } else {
            self.release_target();
            let n = self.unit_count() as i32;
            self.reset_graze_times(n, true);
            self.f().mState = 0;
        }
        2000
    }

    /// `UpdateChasing` (state 7).
    fn update_chasing(&mut self, time: u32) -> u32
    where
        H: HerdTickHost,
    {
        let mut following = true;
        let t = self.target();
        if t != 0 && self.h.unit(t).hit_points > 0 && self.f().mChaseTime > time {
            let u = self.h.unit(t);
            let tile = EeHerdPoint::new(u.tile_x, u.tile_y);
            if distance_squared_f(tile, self.f().mCenter) > 9.0 {
                following = self.chase();
                self.f().mCenter = tile;
            }
        } else {
            following = false;
        }
        if following {
            return 1000;
        }
        self.release_target();
        let n = self.unit_count() as i32;
        self.reset_graze_times(n, true);
        self.f().mState = 0;
        let a = self.animal();
        let r = self.h.random_long(a.mMinHuntInterval, a.mMaxHuntInterval);
        self.f().mChaseTime = (r as u32).wrapping_add(time);
        1000
    }

    /// `UpdateHunting` (state 9).
    fn update_hunting(&mut self, time: u32) -> u32
    where
        H: HerdTickHost,
    {
        let t = self.target();
        if t != 0 && self.h.unit(t).hit_points > 0 && self.f().mHuntTime > time {
            let u = self.h.unit(t);
            let tile = EeHerdPoint::new(u.tile_x, u.tile_y);
            if tile == self.f().mCenter {
                return 1000;
            }
            let radius = self.h.random_long(2, 5);
            let following = self.move_to(tile.mX, tile.mY, radius as u32);
            self.f().mCenter = tile;
            if following {
                return 1000;
            }
        }
        self.release_target();
        let n = self.unit_count() as i32;
        self.reset_graze_times(n, true);
        self.f().mState = 0;
        let a = self.animal();
        let r = self.h.random_long(a.mMinHuntInterval, a.mMaxHuntInterval);
        self.f().mHuntTime = (r as u32).wrapping_add(time);
        1000
    }

    /// `UpdateAttacking` (state 3).
    fn update_attacking(&mut self, time: u32) -> u32 {
        let t = self.target();
        if t != 0 && self.h.unit(t).hit_points > 0 {
            for i in (0..self.unit_count()).rev() {
                let u = self.unit_at(i);
                if self.h.unit(u).has_goal {
                    continue;
                }
                let target = self.target();
                self.h.goal_attack(u, target);
            }
        } else {
            let n = (self.unit_count() as i32).wrapping_sub(1);
            let index = self.h.random_long(0, n);
            self.reset_graze_times(index, true);
            let a = self.animal();
            let r = self.h.random_long(a.mMinRestInterval, a.mMaxRestInterval);
            self.f().mFollowTime = (r as u32).wrapping_add(time);
            self.f().mState = 0;
        }
        1000
    }

    /// `UpdateResting` (state 0): idle animals graze, a birth when due, a chase (animal 0xb), a hunt (0xa) or a
    /// predator's following the nearest herd.
    fn update_resting(&mut self, time: u32) -> u32
    where
        H: HerdTickHost,
    {
        if !self.f().mIsActive {
            return 1000;
        }
        for i in (0..self.unit_count()).rev() {
            let u = self.unit_at(i);
            let info = self.h.unit(u);
            if !info.disabled
                && info.tile_x != OFF_MAP
                && (info.command == ACTION_IDLE || info.command == ACTION_CIRCLE)
                && self.f().mState == 0
                && info.initialized
                && info.graze_time < time
                && info.holder == 0
            {
                self.graze(u, time);
            }
        }
        if self.f().mBreeds
            && (self.unit_count() as u64) < (self.f().mMaxUnits as i64 as u64)
            && self.f().mBirthTimer < time
        {
            self.give_birth(time);
        }
        let a = self.animal();
        if self.f().mState == 0 && a.mAnimalID == 0xb && self.f().mChaseTime <= time {
            if self.h.draw() <= 0.45 && self.chase() && self.target() != 0 {
                let t = self.target();
                let u = self.h.unit(t);
                self.f().mCenter = EeHerdPoint::new(u.tile_x, u.tile_y);
                self.f().mState = 7;
            }
            let a = self.animal();
            let r = self.h.random_long(a.mMinHuntInterval, a.mMaxHuntInterval);
            self.f().mChaseTime = (r as u32).wrapping_add(time);
        }
        let a = self.animal();
        if self.f().mState == 0 && a.mAnimalID == 0xa && self.f().mHuntTime <= time {
            if self.h.draw() <= 0.45 && self.hunt() && self.target() != 0 {
                let t = self.target();
                let u = self.h.unit(t);
                self.f().mCenter = EeHerdPoint::new(u.tile_x, u.tile_y);
                self.f().mState = 9;
            }
            let a = self.animal();
            let r = self.h.random_long(a.mMinHuntInterval, a.mMaxHuntInterval);
            self.f().mHuntTime = (r as u32).wrapping_add(time);
        }
        let a = self.animal();
        if !a.mIsPredator || !(self.f().mFollowTime <= time) {
            return 1000;
        }
        if self.follow_nearest_herd() {
            self.f().mState = 2;
        }
        let a = self.animal();
        let r = self.h.random_long(a.mMinFollowInterval, a.mMaxFollowInterval);
        self.f().mFollowTime = (r as u32).wrapping_add(time);
        1000
    }

    /// `UpdateLeaving` (state 0xa): each animal still on the map heads for an off-map tile by a random map-edge
    /// area; state 0xb once all are off.
    fn update_leaving(&mut self) -> u32
    where
        H: HerdTickHost,
    {
        let mut off_map: usize = 0;
        for i in (0..self.unit_count()).rev() {
            let u = self.unit_at(i);
            let mut leaving = false;
            let [x, y] = self.h.physical(u);
            if self.h.map_tile(um::floor(x) as i32, um::floor(y) as i32) {
                for j in (0..self.h.goals(u)).rev() {
                    if let Some([x, y]) = self.h.goal_location(u, j) {
                        if !self.h.map_tile(um::floor(x) as i32, um::floor(y) as i32) {
                            leaving = true;
                            break;
                        }
                    }
                }
                if !leaving {
                    let mut exit = EeHerdPoint::default();
                    let area = self.h.map_edge();
                    if area != 0 {
                        let EeHerdPoint { mX: px, mY: py } = self.h.area_point(area);
                        // EEAIAStarBounds of the point, grown by 10 (unclamped)
                        let b = EeHerdRect {
                            mLeft: px.wrapping_sub(10),
                            mTop: py.wrapping_sub(10),
                            mRight: px.wrapping_add(10),
                            mBottom: py.wrapping_add(10),
                        };
                        let corners =
                            [(b.mLeft, b.mTop), (b.mRight, b.mTop), (b.mRight, b.mBottom), (b.mLeft, b.mBottom)];
                        exit = EeHerdPoint::new(OFF_MAP, OFF_MAP);
                        for (x, y) in corners {
                            if !self.h.map_tile(x, y) {
                                exit = EeHerdPoint::new(x, y);
                                break;
                            }
                        }
                    } else {
                        exit.mX = OFF_MAP;
                        exit.mY = OFF_MAP;
                    }
                    let at = Ge3DPoint { x: exit.mX as f32 + 0.5, y: exit.mY as f32 + 0.5, z: 0.0 };
                    self.h.goal_move(u, at, MoveGoal { forced: true, face: false, heading: 0.0, keep: false });
                }
            } else {
                off_map += 1;
            }
        }
        if off_map == self.unit_count() {
            self.f().mState = 0xb;
        }
        1000
    }

    /// `Load`: the herd from a saved game (ids for its animal, player, leader, target and units until
    /// RepairPointers); the first read error.
    pub fn load(&mut self, major: u32, minor: u32, file: &mut SaveFile) -> i32 {
        let (mut r, v) = file.read_ulong(0);
        self.f().mAnimal = u64::from(v);
        if r == 0 {
            let (r2, v) = file.read_ulong(0);
            r = r2;
            self.f().mPlayer = u64::from(v);
        }
        if r == 0 {
            let (r2, v) = file.read_ulong(NO_UNIT);
            r = r2;
            self.f().mLeader = v;
        }
        if r == 0 {
            let (r2, v) = file.read_ulong(NO_UNIT);
            r = r2;
            self.f().mTarget = v;
            if r == 0 {
                let b = self.f().mBounds2;
                let (r2, v) = file.read_long(b.mLeft as i32);
                r = r2;
                self.f().mBounds2.mLeft = v as i32;
                if r == 0 {
                    let (r2, v) = file.read_long(b.mTop as i32);
                    r = r2;
                    self.f().mBounds2.mTop = v as i32;
                    if r == 0 {
                        let (r2, v) = file.read_long(b.mRight as i32);
                        r = r2;
                        self.f().mBounds2.mRight = v as i32;
                        if r == 0 {
                            let (r2, v) = file.read_long(b.mBottom as i32);
                            r = r2;
                            self.f().mBounds2.mBottom = v as i32;
                        }
                    }
                }
            }
            macro_rules! rd {
                ($f:ident, ulong) => {
                    if r == 0 {
                        let (r2, v) = file.read_ulong(self.f().$f as u32);
                        r = r2;
                        self.f().$f = v as u32;
                    }
                };
                ($f:ident, long) => {
                    if r == 0 {
                        let (r2, v) = file.read_long(self.f().$f as i32);
                        r = r2;
                        self.f().$f = v as i32;
                    }
                };
            }
            if r == 0 {
                let (r2, v) = file.read_ushort(self.f().mID);
                r = r2;
                self.f().mID = v;
            }
            if r == 0 {
                let (r2, v) = file.read_float(self.f().mFB8);
                r = r2;
                self.f().mFB8 = v;
            }
            if r == 0 {
                let (r2, v) = file.read_bool(self.f().mBreeds);
                r = r2;
                self.f().mBreeds = v;
            }
            rd!(mAnimalID, ulong);
            rd!(mGrazeAreaID, ulong);
            rd!(mState, ulong);
            rd!(mBirthTimer, ulong);
            rd!(mLE4, ulong);
            rd!(mNextUpdateTime, ulong);
            rd!(mLD8, ulong);
            rd!(mRadiusSquared, long);
            rd!(mMaxUnits, long);
            if r == 0 {
                let (r2, v) = file.read_ushort(self.f().mContinent);
                r = r2;
                self.f().mContinent = v;
            }
            rd!(mFollowTime, ulong);
            if r == 0 {
                r = read_point(file, &mut self.f().mCenter);
            }
            if r == 0 {
                r = read_point(file, &mut self.f().mP94);
            }
        }
        let mut count = 0u32;
        // an earlier read error is kept
        if r == 0 {
            let (r2, v) = file.read_ulong(0);
            r = r2;
            count = v;
        }
        if r != 0 {
            return r;
        }
        self.lists().units.resize(count as usize, NO_UNIT);
        for i in 0..count as usize {
            if r == 0 {
                let (r2, v) = file.read_ulong(0);
                r = r2;
                self.lists().units[i] = v;
            }
        }
        macro_rules! rdu {
            ($f:ident) => {
                if r == 0 {
                    let (r2, v) = file.read_ulong(self.f().$f as u32);
                    r = r2;
                    self.f().$f = v as u32;
                }
            };
        }
        rdu!(mHuntTime);
        rdu!(mChaseTime);
        rdu!(mLC8);
        // port (0.254): the area's tiles (RepairPointers)
        if r == 0 && crate::save_versions::EESaveHasLiveState(major, minor) {
            let (r2, n) = file.read_ulong(0);
            r = r2;
            let mut tiles = Vec::new();
            let mut i = 0;
            while i < n && r == 0 {
                let mut tile = EeHerdPoint::default();
                let (r2, x) = file.read_long(tile.mX as i32);
                r = r2;
                tile.mX = x as i32;
                if r == 0 {
                    let (r2, y) = file.read_long(tile.mY as i32);
                    r = r2;
                    tile.mY = y as i32;
                }
                tiles.push(tile);
                i += 1;
            }
            if r == 0 {
                self.lists().loaded_tiles = Some(tiles);
            }
        }
        r
    }

    /// `Save`: the herd to the saved game (ids for its animal, player, leader, target and units); the first write
    /// error.
    pub fn save(&mut self, major: u32, minor: u32, file: &mut SaveFile) -> i32 {
        let a = self.animal();
        let mut r = file.write_ulong(a.mAnimalID as u32);
        let player = self.f().mPlayer;
        let player_id = self.h.player_id(player);
        if r == 0 {
            r = file.write_ulong(player_id);
        }
        let leader = self.f().mLeader;
        let leader = self.h.resolve(leader);
        let v = if leader == 0 { NO_UNIT } else { self.h.unit(leader).unit_id as u32 };
        if r == 0 {
            r = file.write_ulong(v);
        }
        let target = self.target();
        let v = if target == 0 { NO_UNIT } else { self.h.unit(target).unit_id as u32 };
        if r == 0 {
            r = file.write_ulong(v);
            let f = self.f();
            if r == 0 {
                let b = f.mBounds2;
                r = file.write_long(b.mLeft as i32);
                if r == 0 {
                    r = file.write_long(b.mTop as i32);
                    if r == 0 {
                        r = file.write_long(b.mRight as i32);
                        if r == 0 {
                            r = file.write_long(b.mBottom as i32);
                        }
                    }
                }
            }
            let f = self.f();
            let steps: [&dyn Fn(&mut SaveFile) -> i32; 16] = [
                &|file| file.write_ushort(f.mID),
                &|file| file.write_float(f.mFB8),
                &|file| file.write_bool(f.mBreeds),
                &|file| file.write_ulong(f.mAnimalID as u32),
                &|file| file.write_ulong(f.mGrazeAreaID as u32),
                &|file| file.write_ulong(f.mState as u32),
                &|file| file.write_ulong(f.mBirthTimer as u32),
                &|file| file.write_ulong(f.mLE4 as u32),
                &|file| file.write_ulong(f.mNextUpdateTime as u32),
                &|file| file.write_ulong(f.mLD8 as u32),
                &|file| file.write_long(f.mRadiusSquared as i32),
                &|file| file.write_long(f.mMaxUnits as i32),
                &|file| file.write_ushort(f.mContinent),
                &|file| file.write_ulong(f.mFollowTime as u32),
                &|file| write_point(file, f.mCenter),
                &|file| write_point(file, f.mP94),
            ];
            for step in steps {
                if r == 0 {
                    r = step(file);
                }
            }
        }
        let count = self.unit_count();
        // an earlier write error is kept
        if r == 0 {
            r = file.write_ulong(count as u32);
        }
        if r != 0 {
            return r;
        }
        for i in 0..count {
            let u = self.unit_at(i);
            let id = self.h.unit(u).unit_id as u32;
            if r == 0 {
                r = file.write_ulong(id);
            }
        }
        let f = self.f();
        for v in [f.mHuntTime, f.mChaseTime, f.mLC8] {
            if r == 0 {
                r = file.write_ulong(v as u32);
            }
        }
        // port (0.254): the area's tiles, so a loaded herd keeps its area, territory and leader
        if r == 0 && crate::save_versions::EESaveHasLiveState(major, minor) {
            let tiles = self.h.tiles();
            r = file.write_ulong(tiles.len() as u32);
            for t in &tiles {
                if r != 0 {
                    break;
                }
                r = write_point(file, *t);
            }
        }
        r
    }

    /// `RepairPointers`: the saved ids back to the player, animal, units, leader and target; the looks, the area
    /// (as saved from 0.254), the young counted.
    pub fn repair_pointers(&mut self, major: u32, minor: u32) -> i32 {
        let player = self.f().mPlayer;
        let player = self.h.player(player as u32);
        self.f().mPlayer = player;
        let animal = self.f().mAnimal;
        let animal = self.h.animal(animal as i32);
        self.f().mAnimal = animal;
        if animal != 0 {
            let a = self.animal();
            self.f().mRadiusSquared = a.mHerdRadius.wrapping_mul(a.mHerdRadius);
        }
        let this = self.h.this();
        for i in (0..self.unit_count()).rev() {
            let saved = self.unit_handle(i);
            if saved != NO_UNIT {
                let p = self.h.unit_by_id(saved);
                let handle = if p != 0 { self.h.unit(p).handle } else { NO_UNIT };
                self.lists().units[i] = handle;
                let p = self.h.resolve(handle);
                if p != 0 {
                    self.h.reference(p);
                    self.h.set_herd(p, this);
                }
            } else {
                self.lists().units[i] = NO_UNIT;
            }
            if self.unit_at(i) == 0 {
                self.lists().units.remove(i);
            }
        }
        if self.unit_count() > 0 {
            let first = self.unit_at(0);
            let class_animal = self.h.unit(first).animal_id;
            let animal = self.f().mAnimal;
            if animal == 0 || self.h.animal_fields(animal).mAnimalID != class_animal {
                let animal = self.h.animal(class_animal);
                self.f().mAnimal = animal;
            }
        }
        let leader = self.f().mLeader;
        if leader != NO_UNIT {
            let p = self.h.unit_by_id(leader);
            self.f().mLeader = if p != 0 { self.h.unit(p).handle } else { NO_UNIT };
            let l = self.f().mLeader;
            let p = self.h.resolve(l);
            if p != 0 {
                self.h.reference(p);
            }
        } else {
            self.f().mLeader = NO_UNIT;
        }
        let animal = self.f().mAnimal;
        if animal != 0 {
            for j in (0..self.unit_count()).rev() {
                let p = self.unit_at(j);
                let u = self.h.unit(p);
                self.set_unit_media(u.model, u.unit_id);
                let media = self.h.animal_media(animal);
                if u.b34f && media != 0 {
                    self.set_unit_media(media, u.unit_id);
                }
            }
            let leader = self.f().mLeader;
            if self.h.resolve(leader) == 0 && self.h.animal_fields(animal).mHasLeader {
                self.pick_leader();
            }
        }
        let target = self.f().mTarget;
        if target != NO_UNIT {
            let p = self.h.unit_by_id(target);
            self.f().mTarget = if p != 0 { self.h.unit(p).handle } else { NO_UNIT };
            let p = self.target();
            if p != 0 {
                self.h.reference(p);
            }
        } else {
            self.f().mTarget = NO_UNIT;
        }
        // port (0.263): a save with its continent regions keeps the saved continent
        if self.unit_count() > 0 && !crate::save_versions::EESaveHasContinentRegions(major, minor) {
            let first = self.unit_at(0);
            self.f().mContinent = self.h.continent_of(first);
        }
        let mut tiles = Vec::new();
        for k in (0..self.unit_count()).rev() {
            let p = self.unit_at(k);
            let u = self.h.unit(p);
            tiles.push(EeHerdPoint::new(u.tile_x, u.tile_y));
        }
        if let Some(loaded) = self.lists().loaded_tiles.clone() {
            tiles = loaded;
        }
        self.create(&tiles);
        self.lists().loaded_tiles = None;
        let mut young = 0;
        for i in (0..self.unit_count()).rev() {
            let p = self.unit_at(i);
            if self.h.unit(p).growth < 1.0 {
                young += 1;
            }
        }
        self.f().mNumYoung = young;
        0
    }
}

/// `U2DPoint<long>::Load`.
fn read_point(file: &mut SaveFile, p: &mut EeHerdPoint) -> i32 {
    let (mut r, x) = file.read_long(p.mX as i32);
    p.mX = x as i32;
    if r == 0 {
        let (r2, y) = file.read_long(p.mY as i32);
        r = r2;
        p.mY = y as i32;
    }
    r
}

/// `U2DPoint<long>::Save`.
fn write_point(file: &mut SaveFile, p: EeHerdPoint) -> i32 {
    let mut r = file.write_long(p.mX as i32);
    if r == 0 {
        r = file.write_long(p.mY as i32);
    }
    r
}

/// `U2DPoint<long>::DistanceToSquaredF`: the x square as a float plus the y square.
fn distance_squared_f(p: EeHerdPoint, q: EeHerdPoint) -> f32 {
    let dx = p.mX.wrapping_sub(q.mX);
    let dy = p.mY.wrapping_sub(q.mY);
    dx.wrapping_mul(dx) as f32 + dy.wrapping_mul(dy) as f32
}

/// `EETown::GetRandomPoint` 0xac203 (the herd's slot by ICF): 16 tries of a random tile in the hull's bounds that is
/// on the map and in the hull, else `EEAIArea::GetRandomPoint`.
pub fn random_area_point(area: &mut (impl AreaHost + ?Sized)) -> EeHerdPoint {
    if area.has_map() {
        for _ in 0..16 {
            let b = area.hull_bounds();
            let x = b.mLeft.wrapping_add(area.random_long(0, b.mRight.wrapping_sub(b.mLeft)));
            let b = area.hull_bounds();
            let y = b.mTop.wrapping_add(area.random_long(0, b.mBottom.wrapping_sub(b.mTop)));
            if area.map_tile(x, y) && area.hull_contains(x, y) {
                return EeHerdPoint::new(x, y);
            }
        }
    }
    area.base_point()
}
