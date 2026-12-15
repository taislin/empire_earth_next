//! `EETown`'s bodies (the AI Thread cluster, round 2): a player's town as an AI area (EETown.cpp 0xabbaf..0xac7b9).
//! Its counters, continent, reach and flags are the record [`EeTownFields`] the C++ class derives from (`class EETown :
//! public EEAIArea, public EeTownFields`, ee/EETown.h, the original's names and meanings); the owner and the patrol
//! group stay the class's typed members, reached through the host. Every body is here over the town's world
//! ([`TownHost`]: the units, the area the town is, the continent manager, the patrol groups; the game's host is
//! town_game.rs over town_world.rs, Rust's whole), in the original's order of calls.

#![allow(non_snake_case)]
// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

/// `EETown`'s counters, continent, reach and flags (+0x70 .. +0x99 in the original), then its owner and patrol group
/// (+0x68, +0x6c in the original; player/tech lane round 6: the class's last plain members). The constructor
/// value-initializes the record (null pointers) and sets the owner; the patrol group's holders write it in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeTownFields {
    /// +0x70 the town's continent (the first tile's)
    pub mContinent: u16,
    /// +0x74 the town id (the constructor's)
    pub mTownID: i32,
    /// +0x78 the buildings' influence (walls a tenth)
    pub mValue: u32,
    pub mNumWalls: i32,
    /// +0x80 the buildings that count (not walls or wonders)
    pub mL80: i32,
    pub mNumWonders: i32,
    pub mNumDocks: i32,
    pub mNumAirports: i32,
    pub mNumUnits: i32,
    /// +0x94 the reach (squared tiles) a building may stand from the hull and join
    pub mReach: i32,
    pub mNearWater: bool,
    pub mNearMapEdge: bool,
    /// +0x68 the owner (the constructor's)
    pub mPlayer: crate::units::player_objects::HumanPlayerHandle,
    /// +0x6c the town's patrol group (AddUnit makes one and registers it with mPlayer; Reset releases it)
    pub mPatrolGroup: Option<crate::ids::PatrolGroupId>,
}

impl EeTownFields {
    /// Writes the members a body changed on its copy (`after`, copied as `before`) over the World's record: a member
    /// written by nested code meanwhile (the patrol group's holders write `mPatrolGroup` in place), which the body
    /// left alone, is kept (cp/town_game.rs `with_town`).
    pub(crate) fn merge_changed(&mut self, before: &Self, after: Self) {
        let EeTownFields {
            mContinent,
            mTownID,
            mValue,
            mNumWalls,
            mL80,
            mNumWonders,
            mNumDocks,
            mNumAirports,
            mNumUnits,
            mReach,
            mNearWater,
            mNearMapEdge,
            mPlayer,
            mPatrolGroup,
        } = after;
        macro_rules! changed {
            ($($m:ident),*) => {$(
                if $m != before.$m {
                    self.$m = $m;
                }
            )*};
        }
        changed!(
            mContinent,
            mTownID,
            mValue,
            mNumWalls,
            mL80,
            mNumWonders,
            mNumDocks,
            mNumAirports,
            mNumUnits,
            mReach,
            mNearWater,
            mNearMapEdge,
            mPlayer,
            mPatrolGroup
        );
    }
}

impl Default for EeTownFields {
    /// zero counters and flags, null pointers (the C++ value initialization)
    fn default() -> Self {
        EeTownFields {
            mContinent: 0,
            mTownID: 0,
            mValue: 0,
            mNumWalls: 0,
            mL80: 0,
            mNumWonders: 0,
            mNumDocks: 0,
            mNumAirports: 0,
            mNumUnits: 0,
            mReach: 0,
            mNearWater: false,
            mNearMapEdge: false,
            mPlayer: crate::units::player_objects::HumanPlayerHandle::NONE,
            mPatrolGroup: None,
        }
    }
}

/// A town (player/tech round 12: a Rust allocation; was the C++ class `EETown : EEAIArea, EeTownFields`, ee/EETown.h):
/// the area first (the handle is its `EEAIArea*`, as a herd's is: herd.rs `EeCpHerdObj`), then the town's record.
/// Made by town_game.rs `new_town`, freed by `delete_town`.
#[repr(C)]
pub struct EeCpTownObj {
    pub area: crate::astar::objects::EeAStarAreaObj,
    pub town: EeTownFields,
}

/// A building as the town reads it (`EEUnit` and its class; one host call).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeTownUnit {
    /// the class's `GetInfluence()`
    pub influence: i32,
    /// the unit's tech node is a wonder (`mData->mKind == 4`)
    pub wonder: bool,
    pub wall: bool,
    pub unit_type: i32,
    /// `FindAreaTile(true, 1)`
    pub area_x: i32,
    pub area_y: i32,
    /// `mPlayer`
    pub player: u64,
}

const CONTINENT_WATER: i64 = 2;
const CONTINENT_SPACE: i64 = 4;

pub type Point = (i32, i32);

/// The live world and the simulation fixtures share these town operations.
/// Point slices are consumed synchronously, with no World borrow across calls.
pub trait TownHost {
    fn unit(&self, unit: u64) -> EeTownUnit;
    fn is_town_unit(&self, unit: u64) -> bool;
    fn has_tiles(&self) -> bool;
    fn hull_contains(&self, p: Point) -> bool;
    fn hull_points(&self) -> Vec<Point>;
    fn insert_tile(&mut self, p: Point);
    fn contains_tile(&self, p: Point) -> bool;
    fn remove_tile(&mut self, p: Point);
    fn tiles(&self, other: Option<u64>) -> Vec<Point>;
    fn create(&mut self, points: &[Point]);
    fn set_hull(&mut self, points: &[Point]);
    fn clear_hull(&mut self);
    fn closest_hull(&self, p: Point) -> Point;
    fn continent_at(&self, p: Point) -> u16;
    fn connected(&self, id: u16) -> Vec<u16>;
    fn category(&self, id: u16) -> i64;
    fn closest_points(&mut self, id: u16) -> Option<(Point, Point)>;
    fn find_patrol(&mut self, f: &mut EeTownFields);
    fn new_patrol(&mut self, f: &mut EeTownFields);
    fn set_patrol(&mut self, f: &EeTownFields, points: &[Point]);
    fn drop_patrol(&mut self, f: &mut EeTownFields);
    fn flags(&self) -> (bool, bool);
}

/// The town over its record and its host.
pub struct Town<'h, H: TownHost + ?Sized> {
    h: &'h mut H,
    f: &'h mut EeTownFields,
}

impl<'h, H: TownHost + ?Sized> Town<'h, H> {
    pub fn new(h: &'h mut H, f: &'h mut EeTownFields) -> Self {
        Town { h, f }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn set_town_id(&mut self, id: i32) {
        self.f.mTownID = id;
    }

    fn f(&mut self) -> &mut EeTownFields {
        self.f
    }
    /// The patrol group found or made once the hull has two points (`!gLoadingSavedGame` already tested by the
    /// callers that need it), its points the hull's.
    fn patrol_hull(&mut self, make: bool) {
        if make && self.f.mPatrolGroup.is_none() && self.h.hull_points().len() > 1 {
            self.h.find_patrol(self.f);
            if self.f.mPatrolGroup.is_none() {
                self.h.new_patrol(self.f);
            }
        }
        if self.f.mPatrolGroup.is_some() {
            let points = self.h.hull_points();
            self.h.set_patrol(self.f, &points);
        }
    }

    /// `AddUnit` (0xabc27): a building joins when it is the first or the town can take it: its tile added, the patrol
    /// group's points set to the hull, the counters (walls at a tenth of their value).
    pub fn add_unit(&mut self, unit: u64) -> bool {
        let u = self.h.unit(unit);
        let mut value = u.influence as u32;
        let mut count: i32 = 1;
        let mut result = false;
        if self.h.has_tiles() || self.can_take(unit) {
            let tile = (u.area_x, u.area_y);
            result = true;
            self.add_tile(tile);
            if !self.h.flags().0 {
                self.patrol_hull(true);
            }
            if u.wall {
                self.f().mNumWalls = self.f().mNumWalls.wrapping_add(1);
                value = (value as f32 * 0.1f32) as u32;
                count = 0;
            }
            match u.unit_type {
                TYPE_AIRPORT => self.f().mNumAirports = self.f().mNumAirports.wrapping_add(1),
                TYPE_DOCK | TYPE_NAVY_YARD => self.f().mNumDocks = self.f().mNumDocks.wrapping_add(1),
                _ => {}
            }
            if u.wonder {
                self.f().mNumWonders = self.f().mNumWonders.wrapping_add(1);
                count -= 1;
            }
            let f = self.f();
            f.mNumUnits = f.mNumUnits.wrapping_add(1);
            if count > 0 {
                f.mL80 = f.mL80.wrapping_add(1);
            }
            f.mValue = f.mValue.wrapping_add(value);
        }
        result
    }

    /// `AddTile` (0xabdf3): a tile joins (the first sets the continent); the hull is made again, and the water flags
    /// worked out, unless the tile is inside the hull and not one of its points.
    pub fn add_tile(&mut self, t: Point) -> bool {
        if self.f().mContinent == 0 {
            self.f().mContinent = self.h.continent_at(t);
        }
        let remake = if self.h.hull_contains(t) {
            let on_hull = self.h.hull_points().contains(&t);
            self.h.insert_tile(t);
            on_hull
        } else {
            self.h.insert_tile(t);
            true
        };
        if remake {
            let points = self.h.tiles(None);
            self.h.create(&points);
            if !self.h.flags().0 {
                self.update_near_water();
            }
        }
        true
    }

    /// `Merge` (0xabede): the other town's counters and tiles added (the hull is not made again).
    pub fn merge(&mut self, other: u64, o: &EeTownFields) {
        let points = self.h.tiles(Some(other));
        let f = self.f();
        f.mNumAirports = f.mNumAirports.wrapping_add(o.mNumAirports);
        f.mNumUnits = f.mNumUnits.wrapping_add(o.mNumUnits);
        f.mL80 = f.mL80.wrapping_add(o.mL80);
        f.mNumDocks = f.mNumDocks.wrapping_add(o.mNumDocks);
        f.mValue = f.mValue.wrapping_add(o.mValue);
        f.mNumWalls = f.mNumWalls.wrapping_add(o.mNumWalls);
        f.mNumWonders = f.mNumWonders.wrapping_add(o.mNumWonders);
        for &t in points.iter().rev() {
            self.h.insert_tile(t);
        }
    }

    /// `Reset` (0xabf8f): the counters and continent zeroed, the reach 256, the patrol group released.
    pub fn reset(&mut self) {
        let f = self.f();
        f.mNumAirports = 0;
        f.mNumUnits = 0;
        f.mL80 = 0;
        f.mNumDocks = 0;
        f.mValue = 0;
        f.mNumWalls = 0;
        f.mNumWonders = 0;
        f.mContinent = 0;
        f.mReach = 0x100;
        self.h.drop_patrol(self.f);
    }

    /// `UpdateNearWater` (0xabfda): within 10 tiles of a connected water continent (and of a space one: the map-edge
    /// flag); the water flag returned.
    pub fn update_near_water(&mut self) -> bool {
        self.f().mNearWater = false;
        self.f().mNearMapEdge = false;
        let continent = self.f().mContinent;
        if continent != 0 && self.h.has_tiles() {
            let ids = self.h.connected(continent);
            for id in ids.into_iter().rev() {
                if self.f().mNearWater {
                    break;
                }
                let category = self.h.category(id);
                if category == CONTINENT_WATER || category == CONTINENT_SPACE {
                    if let Some(((x, y), (a, b))) = self.h.closest_points(id) {
                        let dx = x.wrapping_sub(a);
                        let dy = y.wrapping_sub(b);
                        let near = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= 100;
                        if category == CONTINENT_WATER {
                            self.f().mNearWater = near;
                        } else {
                            self.f().mNearMapEdge = near;
                        }
                    }
                }
            }
        }
        self.f().mNearWater
    }

    /// `RemoveUnit` (0xac351): the mirror of `AddUnit`, the counters down to 0 at least; whether its tile was in the
    /// town (true when the town cannot take it).
    pub fn remove_unit(&mut self, unit: u64) -> bool {
        let u = self.h.unit(unit);
        let mut value = u.influence as u32;
        let mut count: i32 = 1;
        let mut result = true;
        let down = |n: i32| if n > 0 { n - 1 } else { 0 };
        if self.can_take(unit) {
            result = self.remove_hull_tile((u.area_x, u.area_y));
            if u.wall {
                self.f().mNumWalls = down(self.f().mNumWalls);
                count = 0;
                value = (value as f32 * 0.1f32) as u32;
            }
            match u.unit_type {
                TYPE_AIRPORT => self.f().mNumAirports = down(self.f().mNumAirports),
                TYPE_DOCK | TYPE_NAVY_YARD => self.f().mNumDocks = down(self.f().mNumDocks),
                _ => {}
            }
            if u.wonder {
                self.f().mNumWonders = down(self.f().mNumWonders);
                count -= 1;
            }
            let f = self.f();
            f.mNumUnits = down(f.mNumUnits);
            if count > 0 {
                f.mL80 = down(f.mL80);
            }
            if f.mValue > value {
                f.mValue -= value;
            } else {
                f.mValue = 0;
            }
        }
        result
    }

    /// `RefreshPatrolGroup` (0xac4b6): the patrol group found or made, its points the hull's.
    pub fn refresh_patrol_group(&mut self) {
        self.patrol_hull(true);
    }

    /// `RemoveHullTile` (0xac573): a tile leaves; when it was a hull point the hull is made again (cleared when no tile
    /// is left) and the patrol points set. Whether the tile was in the town.
    pub fn remove_hull_tile(&mut self, t: Point) -> bool {
        let on_hull = self.h.hull_points().contains(&t);
        let mut result = false;
        if self.h.contains_tile(t) {
            result = true;
            self.h.remove_tile(t);
        }
        if on_hull {
            let points = self.h.tiles(None);
            let (loading, clearing) = self.h.flags();
            if !points.is_empty() {
                self.h.set_hull(&points);
                if !loading && !clearing {
                    self.update_near_water();
                }
            } else {
                self.h.clear_hull();
            }
            if !self.h.flags().0 {
                if self.f.mPatrolGroup.is_none() {
                    self.h.find_patrol(self.f);
                }
                self.patrol_hull(false);
            }
        }
        result
    }

    /// `CanTake` (0xac6f7): an own town building belongs when the town is empty, else when it stands on the town's
    /// continent inside the hull or within the reach of its closest hull point.
    pub fn can_take(&mut self, unit: u64) -> bool {
        let mut result = false;
        let player = self.f.mPlayer.raw() as u64;
        let u = self.h.unit(unit);
        if u.player == player && self.h.is_town_unit(unit) {
            result = !self.h.has_tiles();
            if !result {
                let t = (u.area_x, u.area_y);
                let id = self.h.continent_at(t);
                let continent = self.f().mContinent;
                if id == continent || continent == 0 {
                    result = self.h.hull_contains(t);
                    if !result {
                        let (x, y) = self.h.closest_hull(t);
                        let dx = x.wrapping_sub(t.0);
                        let dy = y.wrapping_sub(t.1);
                        result = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= self.f().mReach;
                    }
                } else {
                    result = false;
                }
            }
        }
        result
    }
}

/// `kUnitTypeAirport`, `kUnitTypeDock`, `kUnitTypeNavyYard` (ee/EEUnitClassIDs.h).
const TYPE_AIRPORT: i32 = 0x42;
const TYPE_DOCK: i32 = 0x24;
const TYPE_NAVY_YARD: i32 = 0x41;
