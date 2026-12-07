//! The goals whose class moved whole into Rust (RUST_PLAN R5b.4, rounds 16 and 17): one C++ class, `EEUGRust`
//! (ee/EEUGRust.h), keeps the base goal's fields and vtable; every virtual is one call of
//! [`ee_units_rust_goal`], which dispatches by the goal's kind to the class's bodies (`patrol`, `calamity`,
//! `explore`, `unload`, `load`), their state a Rust table by the goal's object. The C++ answers through one operation callback
//! ([`EeUnitsGoalHost`]): every read and world call the bodies make is one numbered operation
//! (`EE_UNITS_GOAL_HOST_*`) with two handles and an argument block ([`EeUnitsGoalIo`]).
//!
//! Units, groups and goals are C++ objects held by handle (their addresses; an `EEComplexUnit` is its `EEUnit` at
//! the same address). Text (the debug texts, the out-of-synch dump) is appended through the host as UTF-8.

// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the views' casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

use crate::units::build::{BuildHost, GOAL_BUILD_REPAIR};
use crate::units::calamity::CalamityHost;
use crate::units::explore::ExploreHost;
use crate::units::gather::{GatherHost, GOAL_GATHER};
use crate::units::load::{LoadClass, LoadHost, LoadUnit, GOAL_LOAD_GARRISON, GOAL_LOAD_TRANSPORT};
use crate::units::location::GOAL_LOCATION;
use crate::units::patrol::PatrolHost;
use crate::units::unload::UnloadHost;

/// What a unit or group field of a goal holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    None,
    /// a live object (referenced)
    Object(u64),
    /// a saved id read by `Load`, resolved by `RepairPointers`
    Saved(u32),
}

impl Held {
    /// the live object, 0 otherwise
    pub fn object(self) -> u64 {
        match self {
            Held::Object(o) => o,
            _ => 0,
        }
    }

    /// a live object or none
    pub fn of(object: u64) -> Held {
        if object == 0 {
            Held::None
        } else {
            Held::Object(object)
        }
    }

    /// the id `RepairPointers` reads back (`USavedID`): a saved id, -1 for none (a live object: not -1)
    pub fn saved_id(self) -> u32 {
        match self {
            Held::Saved(id) => id,
            Held::Object(_) => u32::MAX - 1,
            Held::None => 0,
        }
    }
}

/// The host calls every goal class makes (the FFI adapter; the tests' mocks).
pub trait GoalHost {
    /// `Reference()` / `Dereference()` of a patrol group (`group` true) or a unit
    fn reference(&mut self, object: u64, group: bool);
    fn dereference(&mut self, object: u64, group: bool);
    /// a unit's `mUnitID`, `mTileX`/`mTileY`, `mIsValid`, its command's type (0: none)
    fn unit_id(&mut self, unit: u64) -> u32;
    fn unit_tile(&mut self, unit: u64) -> (i64, i64);
    fn unit_valid(&mut self, unit: u64) -> bool;
    fn unit_command(&mut self, unit: u64) -> i64;
    /// the goal's `SetPathAttempts(0)`; the unit's `StartAction(a)` and its class's `ActionChanged`
    fn reset_path_attempts(&mut self, goal: u64);
    fn start_action(&mut self, unit: u64, action: i64);
    /// the world's unit of an id: its complex unit (`EEUnitCast<EEComplexUnit>`) or any unit (0: none)
    fn find_unit(&mut self, id: u32, complex: bool) -> u64;
    /// a unit's `GetPosition`; the map's `GetTileLocation(x, y)`
    fn unit_position(&mut self, unit: u64) -> [f32; 3];
    fn tile_location(&mut self, x: i64, y: i64) -> [f32; 3];
    /// the unit's active group's `TellGroup(unit, point)` when it has one
    fn tell_group(&mut self, unit: u64, point: [f32; 3]);
    /// the unit's `SetCurrentPhysicsAction(a)`, `SetAnimation(a, -1, 0)`, `DropPath()`
    fn set_physics_action(&mut self, unit: u64, action: i64);
    fn set_animation(&mut self, unit: u64, animation: i64);
    fn drop_path(&mut self, unit: u64);
    /// a new `EEUGRust` of the kind (`new EEUGRust(kind, arg)`, its state not made yet)
    fn new_goal(&mut self, kind: u8, arg: bool) -> u64;
    /// the file's `GetIsOpen()` and its typed calls (`unsigned long`, `long`, `bool`); a read takes the value the
    /// field held and gives back what the file left in it
    fn file_open(&mut self) -> bool;
    fn write_u32(&mut self, value: u32) -> i32;
    fn write_i32(&mut self, value: i32) -> i32;
    fn write_bool(&mut self, value: bool) -> i32;
    fn read_u32(&mut self, value: &mut u32) -> i32;
    fn read_i32(&mut self, value: &mut i32) -> i32;
    fn read_bool(&mut self, value: &mut bool) -> i32;
    /// text onto the debug text or the out-of-synch dump; a unit's class name (`mUnitClass->mName`)
    fn append(&mut self, text: &str);
    fn append_class_name(&mut self, unit: u64);
}

/// `kTriggerUnitFacingNotRequired`: the base goal's one trigger
pub const TRIGGER_UNIT_FACING_NOT_REQUIRED: i64 = 9014;

/// `EEUnitGoal::EvaluateCondition`
pub fn base_condition(event: i64) -> bool {
    event == TRIGGER_UNIT_FACING_NOT_REQUIRED
}

// ---- the C++ host: one operation callback
/// The argument block of one operation (ints, floats, text, a list sink, a list of handles).
#[repr(C)]
pub struct EeUnitsGoalIo {
    pub i: [i64; 8],
    pub f: [f32; 8],
    pub text: *const u8,
    pub len: usize,
    /// a `Vec<(i32, i32)>` the host pushes tiles onto (`ee_units_goal_push_tile`)
    pub sink: *mut c_void,
    /// handles (units) handed with the operation: the load goals' units
    pub list: *const u64,
    pub list_len: usize,
}

impl Default for EeUnitsGoalIo {
    fn default() -> Self {
        EeUnitsGoalIo {
            i: [0; 8],
            f: [0.0; 8],
            text: std::ptr::null(),
            len: 0,
            sink: std::ptr::null_mut(),
            list: std::ptr::null(),
            list_len: 0,
        }
    }
}

/// Where a goal body's file calls and text go (EEUGRust.cpp's `Goal` hands it as its table's `context`): the
/// C++ `FSFile*` of a Load or Save (Rust reads and writes it: goal_obj.rs), the `UWideString*` of a debug line and
/// the `FILE*` of an out-of-synch dump (the C++ appends to those).
/// Context carried into `EeUnitsGoalHost::op` (pure Rust).
pub struct EeUnitsGoalContext {
    pub file: *mut c_void,
    pub text: *mut c_void,
    pub dump: *mut c_void,
}

/// Opaque context handle passed to [`EeUnitsGoalHost::op`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoalHostCtx(pub usize);

impl GoalHostCtx {
    #[inline]
    pub fn from_ptr<T>(p: *mut T) -> Self {
        Self(p as usize)
    }
    #[inline]
    pub fn as_ptr<T>(self) -> *mut T {
        core::ptr::with_exposed_provenance_mut(self.0)
    }
}

/// The host: `op(context, operation, [a, b], io)` (`EE_UNITS_GOAL_HOST_*`).
pub struct EeUnitsGoalHost {
    pub context: *mut c_void,
    pub op: fn(GoalHostCtx, i32, [u64; 2], &mut EeUnitsGoalIo) -> i64,
}

// the operations: the common ones
pub const EE_UNITS_GOAL_HOST_REFERENCE: i32 = 1;
pub const EE_UNITS_GOAL_HOST_DEREFERENCE: i32 = 2;
pub const EE_UNITS_GOAL_HOST_UNIT_ID: i32 = 3;
pub const EE_UNITS_GOAL_HOST_UNIT_TILE: i32 = 4;
pub const EE_UNITS_GOAL_HOST_RESET_PATH_ATTEMPTS: i32 = 7;
/// `i[0]`: the action, `i[1]` 1: without the class's `ActionChanged`
pub const EE_UNITS_GOAL_HOST_START_ACTION: i32 = 8;
pub const EE_UNITS_GOAL_HOST_FIND_UNIT: i32 = 9;
pub const EE_UNITS_GOAL_HOST_TELL_GROUP: i32 = 12;
pub const EE_UNITS_GOAL_HOST_DROP_PATH: i32 = 15;
pub const EE_UNITS_GOAL_HOST_NEW_GOAL: i32 = 16;
pub const EE_UNITS_GOAL_HOST_FILE_OPEN: i32 = 17;
/// `i[0]`: the type (0 `unsigned long`, 1 `long`, 2 `bool`, 3 `float`: its bits), `i[1]` the value
pub const EE_UNITS_GOAL_HOST_WRITE: i32 = 18;
/// `i[0]`: the type, `i[1]` the value in and out
pub const EE_UNITS_GOAL_HOST_READ: i32 = 19;
pub const EE_UNITS_GOAL_HOST_APPEND: i32 = 20;
pub const EE_UNITS_GOAL_HOST_APPEND_CLASS_NAME: i32 = 21;
// the patrol's
pub const EE_UNITS_GOAL_HOST_NEW_PATROL_GROUP: i32 = 30;
pub const EE_UNITS_GOAL_HOST_GROUP_NEXT: i32 = 31;
pub const EE_UNITS_GOAL_HOST_GROUP_PREVIOUS: i32 = 32;
pub const EE_UNITS_GOAL_HOST_GROUP_COUNT: i32 = 33;
pub const EE_UNITS_GOAL_HOST_GROUP_ID: i32 = 34;
pub const EE_UNITS_GOAL_HOST_GROUP_NEAREST: i32 = 35;
pub const EE_UNITS_GOAL_HOST_PLAYER_GROUP: i32 = 36;
pub const EE_UNITS_GOAL_HOST_GROUP_POINTS: i32 = 37;
pub const EE_UNITS_GOAL_HOST_GROUP_POINT: i32 = 38;
// the cast calamity's
pub const EE_UNITS_GOAL_HOST_CALAMITY_CLASS: i32 = 50;
pub const EE_UNITS_GOAL_HOST_CALAMITY_PLACE: i32 = 51;
pub const EE_UNITS_GOAL_HOST_CALAMITY_INFO: i32 = 52;
pub const EE_UNITS_GOAL_HOST_CREATE_CALAMITY: i32 = 53;
pub const EE_UNITS_GOAL_HOST_RESET_SAVED_GROUP: i32 = 54;
pub const EE_UNITS_GOAL_HOST_CAN_CAST_AT: i32 = 56;
pub const EE_UNITS_GOAL_HOST_FACES_TARGET: i32 = 57;
pub const EE_UNITS_GOAL_HOST_FACES_POINT: i32 = 58;
pub const EE_UNITS_GOAL_HOST_UNIT_IN_SET: i32 = 59;
pub const EE_UNITS_GOAL_HOST_CONTACT_RANGE: i32 = 61;
pub const EE_UNITS_GOAL_HOST_HIT_POINTS: i32 = 64;
// the explore goal's
pub const EE_UNITS_GOAL_HOST_PATH_AREA_BOUNDS: i32 = 74;
pub const EE_UNITS_GOAL_HOST_TILE_SCREEN: i32 = 77;
pub const EE_UNITS_GOAL_HOST_CELL_TAKEN: i32 = 78;
// (80 was the path reach test: ee_sim::astar request.rs path_reachable)
pub const EE_UNITS_GOAL_HOST_MAP_DIMENSIONS: i32 = 82;
pub const EE_UNITS_GOAL_HOST_CONTINENT_POINT: i32 = 83;
pub const EE_UNITS_GOAL_HOST_NOTICE_FOREIGN: i32 = 85;
// the unload transport's
pub const EE_UNITS_GOAL_HOST_CAN_UNLOAD_AT: i32 = 95;
/// `i[0..8]`: the destination, unload, first cargo and found tiles in and out
pub const EE_UNITS_GOAL_HOST_FIND_UNLOAD_TILES: i32 = 96;
/// `i[0..6]`: the unload, first cargo and destination tiles in and out
pub const EE_UNITS_GOAL_HOST_CAN_UNLOAD_NEAR: i32 = 97;
pub const EE_UNITS_GOAL_HOST_FIRE_CARGO: i32 = 99;
pub const EE_UNITS_GOAL_HOST_UNLOAD_AT: i32 = 100;
/// `i[0]`: the space sound
pub const EE_UNITS_GOAL_HOST_UNLOAD_SOUND: i32 = 101;
// the load goals'
/// `i`: the garrison count, cargo room, hit points, disabled, no waypoints, animation (zeros for no unit)
pub const EE_UNITS_GOAL_HOST_LOAD_UNIT: i32 = 111;
pub const EE_UNITS_GOAL_HOST_CAN_LOAD: i32 = 114;
/// `f[0..3]`: the location, `f[3..6]` the result in and out
pub const EE_UNITS_GOAL_HOST_BOARDING: i32 = 115;
/// `list`: the units, `i[4]` the base class's rule; `i[0..4]` the tiles in and out
pub const EE_UNITS_GOAL_HOST_RENDEZVOUS: i32 = 117;
/// `i[0]`: the technology; out: the node, the class, available
pub const EE_UNITS_GOAL_HOST_GARRISON_UPGRADE: i32 = 119;
pub const EE_UNITS_GOAL_HOST_QUEUED_GOAL_KIND: i32 = 121;
pub const EE_UNITS_GOAL_HOST_CLEAR_GOALS: i32 = 122;
pub const EE_UNITS_GOAL_HOST_DEPOSIT: i32 = 123;
pub const EE_UNITS_GOAL_HOST_GARRISON_UNIT: i32 = 124;
pub const EE_UNITS_GOAL_HOST_LOAD_CARGO: i32 = 125;
pub const EE_UNITS_GOAL_HOST_HAS_CARGO: i32 = 126;
/// `i[0]`: the sound
pub const EE_UNITS_GOAL_HOST_PLAY_SOUND: i32 = 127;
pub const EE_UNITS_GOAL_HOST_REPLACE_CLASS: i32 = 128;
pub const EE_UNITS_GOAL_HOST_GENERATE: i32 = 129;
// the build/repair goal's (from 400: see the body operations below)
/// `a`: the unit, `sink`: an `EeUnitsBuildUnit` it fills (zeros for no unit; `b` 1: only the class, player, tile and
/// complex unit)
pub const EE_UNITS_GOAL_HOST_BUILD_UNIT: i32 = 400;
pub const EE_UNITS_GOAL_HOST_TECH_NODE: i32 = 401;
pub const EE_UNITS_GOAL_HOST_NODE_INFO: i32 = 402;
pub const EE_UNITS_GOAL_HOST_IN_WORK_REACH: i32 = 407;
pub const EE_UNITS_GOAL_HOST_SURROUNDING_TILES: i32 = 408;
pub const EE_UNITS_GOAL_HOST_COMPLETE_BUILDING: i32 = 409;
pub const EE_UNITS_GOAL_HOST_PLAY_EFFECT: i32 = 410;
pub const EE_UNITS_GOAL_HOST_FILL_PARTS: i32 = 412;
pub const EE_UNITS_GOAL_HOST_CANCEL_FOUNDATION: i32 = 414;
pub const EE_UNITS_GOAL_HOST_LOCATION_GOAL: i32 = 415;
pub const EE_UNITS_GOAL_HOST_GATE_SIDE_PART: i32 = 419;
pub const EE_UNITS_GOAL_HOST_BUILD_EVENT: i32 = 420;
pub const EE_UNITS_GOAL_HOST_FACE_TARGET: i32 = 422;
pub const EE_UNITS_GOAL_HOST_OTHER_GOAL_QUEUED: i32 = 428;
pub const EE_UNITS_GOAL_HOST_NEW_GATHER: i32 = 430;
pub const EE_UNITS_GOAL_HOST_SET_GOAL: i32 = 431;
pub const EE_UNITS_GOAL_HOST_NEAREST_SITE: i32 = 432;
pub const EE_UNITS_GOAL_HOST_CAN_PRODUCE: i32 = 434;
pub const EE_UNITS_GOAL_HOST_CAN_AFFORD_REPAIR: i32 = 435;
pub const EE_UNITS_GOAL_HOST_PAY: i32 = 439;
pub const EE_UNITS_GOAL_HOST_SET_HIT_POINTS: i32 = 440;
pub const EE_UNITS_GOAL_HOST_FOUNDATION_STARTED: i32 = 441;
pub const EE_UNITS_GOAL_HOST_GOAL_ARG: i32 = 442;
// the gather goal's
pub const EE_UNITS_GOAL_HOST_NEXT_RESOURCE: i32 = 452;
pub const EE_UNITS_GOAL_HOST_FIND_STORAGE: i32 = 453;
pub const EE_UNITS_GOAL_HOST_STORAGE_SEARCH: i32 = 458;
pub const EE_UNITS_GOAL_HOST_GATHER_SPOT: i32 = 459;
pub const EE_UNITS_GOAL_HOST_NEXT_TREE: i32 = 462;
pub const EE_UNITS_GOAL_HOST_HUNT: i32 = 464;
pub const EE_UNITS_GOAL_HOST_SET_GATHERED: i32 = 465;
pub const EE_UNITS_GOAL_HOST_LAST_WAYPOINT: i32 = 467;
pub const EE_UNITS_GOAL_HOST_SET_ACTIVE: i32 = 470;
pub const EE_UNITS_GOAL_HOST_FIND_GHOST: i32 = 471;
pub const EE_UNITS_GOAL_HOST_LINE_TO_UNIT_BLOCKED: i32 = 474;
pub const EE_UNITS_GOAL_HOST_ACCESSIBLE: i32 = 475;
pub const EE_UNITS_GOAL_HOST_RESET_ACTIVE_PATH: i32 = 479;
// the location goal's (from 490)
/// `a`: the unit; `mGoalQueues[0].mGoals.size()`
pub const EE_UNITS_GOAL_HOST_GOAL_QUEUE_LEN: i32 = 494;
// the base goal's (round 22)
/// `a`: the goal; `b` 0: its saved fields into `i[0..6]` ([`GoalBase`] in order), `b` 1: set from them
pub const EE_UNITS_GOAL_HOST_BASE_FIELDS: i32 = 495;
// the world searches' (world.rs; round 22): unit lists into `sink` (a `Vec<u64>`, `ee_units_goal_push_unit`)
/// `a`: the unit; its class's `ActionChanged(unit)`
pub const EE_UNITS_GOAL_HOST_ACTION_CHANGED: i32 = 502;
// the gathering's (world.rs; round 22): `a` the resource and `b` the gatherer, or `a` the gatherer and `b` the
// resource as named
/// `a`: the resource, `b`: the gatherer: `TakeHit(gatherer, UMFloatToLong(its attack), 0, 1)`
pub const EE_UNITS_GOAL_HOST_TAKE_HIT: i32 = 503;
/// `a`: the resource, `b`: the gatherer: `DepleteResource(1)`, `AddResourceAmount(1)`, `SetLastResource`
pub const EE_UNITS_GOAL_HOST_TAKE_ONE: i32 = 504;
/// `a`: the tree, `b`: the gatherer: `RegrowForest`
pub const EE_UNITS_GOAL_HOST_REGROW: i32 = 505;
/// `a`: the gatherer, `b`: the resource: the gathering's work timer
pub const EE_UNITS_GOAL_HOST_WORK_TIMER: i32 = 506;
/// `a`: the gatherer: its epoch's high-tech tools; `ReleaseFireEffect()`
pub const EE_UNITS_GOAL_HOST_HIGH_TECH_TOOLS: i32 = 507;
pub const EE_UNITS_GOAL_HOST_RELEASE_FIRE: i32 = 508;
/// `a`: the gatherer, `b`: the resource: the mining beam (the gatherer's fire effect)
pub const EE_UNITS_GOAL_HOST_MINING_BEAM: i32 = 509;
/// `a`: the gatherer, `b`: the centre: its class's `FindResourceOfKind(a, b, i[3], i[0], i[1], &list, i[2])`
pub const EE_UNITS_GOAL_HOST_RESOURCE_OF_KIND: i32 = 511;

/// The base goal's saved fields (`EEUnitGoal`'s `mAction`, `mB1C`, `mID`, `mB1D`, `mStartTime`, `mCreationTime`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoalBase {
    pub action: u32,
    pub b1c: bool,
    pub id: u32,
    pub b1d: bool,
    pub start_time: u32,
    pub creation_time: u32,
}

/// `kGoalHealUnit`: its Save and Load write and read no base record (`EEUGHealUnit`'s own)
pub const GOAL_HEAL_UNIT: u8 = 15;

/// `EEUnitGoal::Load` (0x23c6d1): the action, then by version the flags, the id (0 before minor 100 or after a
/// failed read), the start and creation times; the first read error. Every read gets the field's value in and
/// takes what the file left in it.
pub fn base_load<H: GoalHost + ?Sized>(h: &mut H, major: u32, minor: u32, f: &mut GoalBase) -> i32 {
    let mut result = h.read_u32(&mut f.action);
    if major == 0 && minor <= 14 {
        return result;
    }
    if result == 0 {
        result = h.read_bool(&mut f.b1c);
    }
    if minor >= 100 && result == 0 {
        result = h.read_u32(&mut f.id);
    } else {
        f.id = 0;
    }
    if major > 0 || minor >= 135 {
        if result == 0 {
            result = h.read_bool(&mut f.b1d);
        }
        if result == 0 && (major > 0 || minor >= 157) {
            result = h.read_u32(&mut f.start_time);
        }
        if result == 0 && (major > 0 || minor >= 164) {
            result = h.read_u32(&mut f.creation_time);
        }
    }
    result
}

/// `EEUnitGoal::Save` (0x23c7bd): the action, the flags, the id and both times; the first write error.
pub fn base_save<H: GoalHost + ?Sized>(h: &mut H, f: &GoalBase) -> i32 {
    let mut result = h.write_u32(f.action);
    if result == 0 {
        result = h.write_bool(f.b1c);
    }
    if result == 0 {
        result = h.write_u32(f.id);
    }
    if result == 0 {
        result = h.write_bool(f.b1d);
    }
    if result == 0 {
        result = h.write_u32(f.start_time);
    }
    if result == 0 {
        result = h.write_u32(f.creation_time);
    }
    result
}

impl OpHost<'_> {
    fn base_fields(&mut self, goal: u64) -> GoalBase {
        let mut io = EeUnitsGoalIo::default();
        self.call(EE_UNITS_GOAL_HOST_BASE_FIELDS, goal, 0, &mut io);
        GoalBase {
            action: io.i[0] as u32,
            b1c: io.i[1] != 0,
            id: io.i[2] as u32,
            b1d: io.i[3] != 0,
            start_time: io.i[4] as u32,
            creation_time: io.i[5] as u32,
        }
    }
    fn set_base_fields(&mut self, goal: u64, f: &GoalBase) {
        let mut io = EeUnitsGoalIo::default();
        io.i[..6].copy_from_slice(&[
            i64::from(f.action),
            i64::from(f.b1c),
            i64::from(f.id),
            i64::from(f.b1d),
            i64::from(f.start_time),
            i64::from(f.creation_time),
        ]);
        self.call(EE_UNITS_GOAL_HOST_BASE_FIELDS, goal, 1, &mut io);
    }

    /// the base record of a Save or Load (`a`, `b`: the version), before the kind's own; its status
    fn base_record(&mut self, op: i32, goal: u64, a: u64, b: u64) -> i32 {
        let mut f = self.base_fields(goal);
        if op == EE_UNITS_GOAL_SAVE {
            return base_save(self, &f);
        }
        let result = base_load(self, a as u32, b as u32, &mut f);
        self.set_base_fields(goal, &f);
        result
    }
}

/// A unit's fields the build/repair goal reads (`EE_UNITS_GOAL_HOST_BUILD_UNIT`; the complex unit's own only for
/// a complex unit).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsBuildUnit {
    /// `mComplexUnit`, `mUnitClass`, `mPlayer`; the first of the complex unit's linked parts (`mPreviousPart`
    /// walked), its `mNextPart`
    pub complex: u64,
    pub unit_class: u64,
    pub player: u64,
    pub first: u64,
    pub next: u64,
    /// the class's type, tile size, category; `gUnitClassTable[type]`'s technology (`kTechNone` without one)
    pub unit_type: i32,
    pub tile_size: i32,
    pub category: i32,
    pub table_technology: i32,
    /// `mHitPoints`, `mStats->mMaxHitPoints`, `mNumBuilders`, the tile, the command's type (0: none)
    pub hit_points: i32,
    pub max_hit_points: i32,
    pub builders: i32,
    pub tile_x: i32,
    pub tile_y: i32,
    pub command: i32,
    /// `mStats->mRepairRate`, `mStats->mWorkRate`, `mStats->mBuildTimeScale`, `GetLineOfSight()`, the physical
    /// model's location
    pub repair_rate: i32,
    pub work_rate: i32,
    pub build_time_scale: f32,
    pub line_of_sight: f32,
    pub location: [f32; 3],
    /// `mIsBuilt`, `mTileNode`, `mTile`, `mIsValid`, `mIsPaidFor`, `IsFoundation()`
    pub built: bool,
    pub tile_node: bool,
    pub tile: bool,
    pub valid: bool,
    pub paid_for: bool,
    pub foundation: bool,
    /// the class's `mIsWall`, `mIsTower`, `IsDropSite()`
    pub wall: bool,
    pub tower: bool,
    pub drop_site: bool,
    /// the player's `mInstantBuild`, `IsHuman()`, `mComputerPlayer != NULL`; the unit's `mHasShiftQueuedBuild`
    pub instant_build: bool,
    pub human: bool,
    pub computer: bool,
    pub shift_queued_build: bool,
    /// the gather goal's: `mResourceType`, `mResourceAmount`, `mStats->mCarryAmount`, the class's `mFamily` and
    /// `mIsTree`, the complex unit's `mStats->mMaxVelocity > 0`, `mIsDisabled`
    pub resource_type: i32,
    pub resource_amount: i32,
    pub carry_amount: i32,
    pub family: i32,
    pub is_tree: bool,
    pub moving: bool,
    pub disabled: bool,
    /// the class's `IsLandBuilding()` (round 22: the world searches)
    pub land_building: bool,
    /// the complex unit's `mAnimation` (the gathering)
    pub animation: i32,
}

/// Runs `f` under a `WorldRead` token (a goal body runs on the simulation thread, which holds the world).
fn with_read<R>(f: impl FnOnce(&crate::world::WorldRead) -> R) -> R {
    crate::units::rec::with_read(f)
}

/// Runs `f` on a live `PlayerView` (returns default when `player == 0`).
fn read_player<R: Default>(player: u64, f: impl FnOnce(crate::world::PlayerView<'_>) -> R) -> R {
    crate::units::rec::with_player(player, f).unwrap_or_default()
}

/// Runs `f` on a live `TileView` (returns default when `tile == 0`).
fn read_tile<R: Default>(tile: u64, f: impl FnOnce(crate::world::TileView<'_>) -> R) -> R {
    crate::units::rec::with_tile(tile, f).unwrap_or_default()
}

fn read_class<R: Default>(class: u64, f: impl FnOnce(crate::world::view::ClassView<'_>) -> R) -> R {
    crate::units::rec::with_class(class, f).unwrap_or_default()
}

/// A plain read of the unit `unit` (a handle the C++ passed in) through the world's views, where the adapter called
/// the C++ host for it before (the world views' lane: the `UNIT_ID`, `UNIT_TILE`, `UNIT_VALID`, `UNIT_COMMAND`,
/// `STATS_RANGE`, `UNIT_HEIGHT`, `HIT_POINTS`, `COMPLEX_UNIT`, `PLAYER_SEES_ALL`, `CONTAINER`, `UNIT_FAMILY`,
/// `UNLOAD_RANGE`, `CLASS_TYPE`, `CARGO_COUNT` and `CARGO_CATEGORY` operations, gone from `GoalOp`).
fn read_unit<R>(unit: u64, f: impl FnOnce(&crate::world::UnitView) -> R) -> R {
    with_read(|token| {
        let view = crate::units::rec::unit_view(token, unit).expect("a unit handle");
        f(&view)
    })
}

/// A store on the complex unit `unit`'s record, where the adapter called the C++ host's setter before (the units
/// behaviour lane, round 1: `SET_PHYSICS_ACTION`, `SPEND_POWER`, `BUILDERS_ADD`, `SET_PRODUCTION_TIME`,
/// `SET_WORK_TIMER`, `SET_TARGET_SEARCH_TIMER`, `SET_PAID` gone from `GoalOp`).
fn write_complex(unit: u64, f: impl FnOnce(&mut crate::world::unit_fields::EeUnitsComplexUnitFields)) {
    crate::units::rec::with_unit_mut(unit, |u| f(&mut u.complex));
}

/// The unit's class's kinds: 1 a transport, 2 an airplane (`EEUnitClassOfKind`, by its category)
fn transport_kind(unit: u64) -> i64 {
    use crate::units::kinds::{class_kinds_of, EE_CLASS_KIND_AIRPLANE, EE_CLASS_KIND_TRANSPORT};
    let category = read_unit(unit, |u| u.class().map_or(u64::MAX, |c| c.category()));
    let kinds = u32::try_from(category).map_or(0, class_kinds_of);
    i64::from(kinds & EE_CLASS_KIND_TRANSPORT != 0) | i64::from(kinds & EE_CLASS_KIND_AIRPLANE != 0) << 1
}

/// `inUnit->mPlayer->IsHuman()` (a virtual: the unit utilities' host)
fn player_human(unit: u64) -> bool {
    let player = read_unit(unit, |u| u.player().map_or(0, |p| p.handle()));
    crate::units::uu_direct::with_game(|g| g.is_human(player))
}

/// The squared 2D distance of the complex unit's location to a point, x first (`DistanceSquared2D`)
fn distance_squared_2d(u: &crate::world::UnitView, x: f32, y: f32) -> f32 {
    let l = u.location();
    (l[0] - x) * (l[0] - x) + (l[1] - y) * (l[1] - y)
}

/// The class's `mInnerCollisionSphere`
fn inner_sphere(u: &crate::world::UnitView) -> f32 {
    u.class().map_or(0.0, |c| c.unit_class().fields.mInnerCollisionSphere)
}

/// `kTechNone`; `kUnitTypeMechZeusPrototype`, `kUnitTypeFarm`, `kUnitTypeDock`, `kUnitTypeNavyYard`
const TECH_NONE: i32 = 100_000;
const UNIT_TYPE_MECH_ZEUS_PROTOTYPE: u64 = 0xc2;
const UNIT_TYPE_FARM: u64 = 0x2a;
/// `kUnitCategoryNavalCitizen`
const CATEGORY_NAVAL_CITIZEN: u64 = 0x16;
const UNIT_TYPE_DOCK: u64 = 0x24;
const UNIT_TYPE_NAVY_YARD: u64 = 0x41;

/// `EEUnitClass::IsDropSite()`
pub(crate) fn class_drop_site(c: &crate::world::view::ClassView) -> bool {
    let t = c.unit_type();
    let resource: i32 = c.unit_class().fields.mResourceType;
    t == UNIT_TYPE_MECH_ZEUS_PROTOTYPE
        || c.land_building()
            && t != UNIT_TYPE_FARM
            && t != UNIT_TYPE_DOCK
            && t != UNIT_TYPE_NAVY_YARD
            && resource > 0
            && resource < 7
}

/// The build/repair and gather goals' reads of a unit (`EE_UNITS_GOAL_HOST_BUILD_UNIT`, once a C++ record fill) over
/// the views; `basic`: RepairPointers' (the unit's other pointers are still saved ids: the class, player and tile
/// only). The second value: the unit has a player, whose `IsHuman()` the caller asks the host.
fn build_unit_fields(u: &crate::world::UnitView, basic: bool) -> (EeUnitsBuildUnit, bool) {
    let mut f = EeUnitsBuildUnit::default();
    let class = u.class();
    let player = u.player();
    f.complex = u.complex_unit_handle();
    f.unit_class = class.map_or(0, |c| c.handle());
    f.player = player.map_or(0, |p| p.handle());
    if let Some(c) = class {
        f.unit_type = c.unit_type() as i32;
        f.tile_size = c.tile_size() as i32;
        f.category = c.category() as i32;
        f.table_technology = with_read(|token| {
            crate::world::view::ClassView::by_index(token, c.unit_type() as usize)
                .map_or(TECH_NONE, |t| t.technology() as i32)
        });
    }
    let (x, y) = u.tile_xy();
    f.tile_x = x as i32;
    f.tile_y = y as i32;
    if basic {
        return (f, false);
    }
    let mut first = u.complex_unit();
    while let Some(p) = first.and_then(|v| v.previous_part()) {
        first = Some(p);
    }
    f.first = first.map_or(0, |v| v.handle());
    f.hit_points = u.hit_points() as i32;
    if let Some(s) = u.stats() {
        let sf = &s.upgrade().fields;
        f.max_hit_points = sf.mMaxHitPoints as i32;
        f.repair_rate = sf.mRepairRate as i32;
        f.work_rate = sf.mWorkRate as i32;
        f.build_time_scale = sf.mBuildTimeScale;
        f.carry_amount = sf.mCarryAmount as i32;
    }
    f.tile_node = u.has_tile_node();
    f.tile = u.tile().is_some();
    f.valid = u.valid();
    if let Some(c) = class {
        f.wall = c.wall();
        f.tower = c.unit_class().fields.mIsTower;
        f.drop_site = class_drop_site(&c);
        f.land_building = c.land_building();
        f.family = c.family() as i32;
        f.is_tree = c.tree();
    }
    if let Some(p) = player {
        f.instant_build = p.player().fields.mInstantBuild;
        f.computer = p.has_computer_player();
    }
    if u.is_complex() {
        let c = u.complex_fields();
        f.foundation = c.mIsFoundation;
        f.animation = c.mAnimation as i32;
        f.next = u.next_part_handle();
        f.builders = c.mNumBuilders as i32;
        f.command = u.command_type() as i32;
        // `GetLineOfSight()`: the stats' line of sight and the unit's own
        f.line_of_sight = unit_line_of_sight(u);
        f.location = u.location();
        f.built = u.is_built();
        f.paid_for = c.mIsPaidFor;
        f.shift_queued_build = c.mHasShiftQueuedBuild;
        f.disabled = c.mIsDisabled;
    }
    f.resource_type = u.resource_type() as i32;
    f.resource_amount = u.resource_amount() as i32;
    f.moving = u.complex_unit().and_then(|c| c.stats()).is_some_and(|s| s.upgrade().fields.mMaxVelocity > 0.0);
    (f, player.is_some())
}

/// `EEComplexUnit::GetLineOfSight()`: the stats' line of sight and the unit's own.
fn unit_line_of_sight(u: &crate::world::UnitView) -> f32 {
    u.stats().map_or(0.0, |s| s.upgrade().fields.mLineOfSight) + u.sight()
}

/// `kUnitTypeLighthouseAtAlexandria` (the owns-lighthouse test)
const LIGHTHOUSE_AT_ALEXANDRIA: i32 = 0x3b;

#[cfg(not(test))]
use crate::units::patrol_group as pg;

/// The FFI adapter over the callback.
pub struct OpHost<'a>(pub &'a EeUnitsGoalHost);

impl OpHost<'_> {
    fn call(&mut self, op: i32, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
        if let Some(v) = crate::units::tech_cases::goal(op, a, b, io.i[0]) {
            return v;
        }
        #[cfg(not(test))]
        if let Some(v) = crate::units::goal_view::goal_view(op, a, b, io) {
            return v;
        }
        (self.0.op)(GoalHostCtx::from_ptr(self.0.context), op, [a, b], io)
    }
    fn op(&mut self, op: i32, a: u64, b: u64) -> i64 {
        let mut io = EeUnitsGoalIo::default();
        self.call(op, a, b, &mut io)
    }
    fn op_ints(&mut self, op: i32, a: u64, b: u64, ints: &[i64]) -> i64 {
        let mut io = EeUnitsGoalIo::default();
        io.i[..ints.len()].copy_from_slice(ints);
        self.call(op, a, b, &mut io)
    }
    fn op_point(&mut self, op: i32, a: u64, b: u64, ints: &[i64]) -> [f32; 3] {
        let mut io = EeUnitsGoalIo::default();
        io.i[..ints.len()].copy_from_slice(ints);
        self.call(op, a, b, &mut io);
        [io.f[0], io.f[1], io.f[2]]
    }
    fn op_with_point(&mut self, op: i32, a: u64, b: u64, p: [f32; 3]) -> i64 {
        let mut io = EeUnitsGoalIo::default();
        io.f[..3].copy_from_slice(&p);
        self.call(op, a, b, &mut io)
    }
    fn write(&mut self, kind: i64, value: i64) -> i32 {
        self.op_ints(EE_UNITS_GOAL_HOST_WRITE, 0, 0, &[kind, value]) as i32
    }
    fn read(&mut self, kind: i64, value: i64) -> (i32, i64) {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = kind;
        io.i[1] = value;
        let result = self.call(EE_UNITS_GOAL_HOST_READ, 0, 0, &mut io) as i32;
        (result, io.i[1])
    }
}

impl GoalHost for OpHost<'_> {
    fn reference(&mut self, object: u64, group: bool) {
        if group {
            #[cfg(not(test))]
            pg::reference(object);
        } else {
            self.op(EE_UNITS_GOAL_HOST_REFERENCE, object, 0);
        }
    }
    fn dereference(&mut self, object: u64, group: bool) {
        if group {
            #[cfg(not(test))]
            pg::game_dereference(object);
        } else {
            self.op(EE_UNITS_GOAL_HOST_DEREFERENCE, object, 0);
        }
    }
    fn unit_id(&mut self, unit: u64) -> u32 {
        read_unit(unit, |u| u.id())
    }
    fn unit_tile(&mut self, unit: u64) -> (i64, i64) {
        read_unit(unit, |u| u.tile_xy())
    }
    fn unit_valid(&mut self, unit: u64) -> bool {
        read_unit(unit, |u| u.valid())
    }
    fn unit_command(&mut self, unit: u64) -> i64 {
        read_unit(unit, |u| i64::from(u.command_type()))
    }
    fn reset_path_attempts(&mut self, goal: u64) {
        self.op(EE_UNITS_GOAL_HOST_RESET_PATH_ATTEMPTS, goal, 0);
    }
    fn start_action(&mut self, unit: u64, action: i64) {
        self.op_ints(EE_UNITS_GOAL_HOST_START_ACTION, unit, 0, &[action]);
    }
    fn find_unit(&mut self, id: u32, complex: bool) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_FIND_UNIT, u64::from(id), u64::from(complex)) as u64
    }
    fn unit_position(&mut self, unit: u64) -> [f32; 3] {
        crate::units::uu_direct::with_game(|g| g.position(unit))
    }
    fn tile_location(&mut self, x: i64, y: i64) -> [f32; 3] {
        // EEMap::GetTileLocation: the tile's centre on the terrain mesh (no tile: the zero point)
        crate::units::uu_direct::with_game(|g| {
            let map = g.map();
            if g.map_tile(map, x as i32, y as i32) == 0 {
                return [0.0; 3];
            }
            let (px, py) = (x as i32 as f32 + 0.5, y as i32 as f32 + 0.5);
            [px, py, g.mesh_ground(px, py)]
        })
    }
    fn tell_group(&mut self, unit: u64, point: [f32; 3]) {
        self.op_with_point(EE_UNITS_GOAL_HOST_TELL_GROUP, unit, 0, point);
    }
    fn set_physics_action(&mut self, unit: u64, action: i64) {
        write_complex(unit, |c| c.mCurrentPhysicsAction = action as _);
    }
    fn set_animation(&mut self, unit: u64, animation: i64) {
        crate::units::uu_direct::with_game(|g| g.set_animation(unit, animation as i32));
    }
    fn drop_path(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_DROP_PATH, unit, 0);
    }
    fn new_goal(&mut self, kind: u8, arg: bool) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_NEW_GOAL, u64::from(kind), u64::from(arg)) as u64
    }
    fn file_open(&mut self) -> bool {
        self.op(EE_UNITS_GOAL_HOST_FILE_OPEN, 0, 0) != 0
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        self.write(0, i64::from(value))
    }
    fn write_i32(&mut self, value: i32) -> i32 {
        self.write(1, i64::from(value))
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.write(2, i64::from(value))
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        let (result, v) = self.read(0, i64::from(*value));
        *value = v as u32;
        result
    }
    fn read_i32(&mut self, value: &mut i32) -> i32 {
        let (result, v) = self.read(1, i64::from(*value));
        *value = v as i32;
        result
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        let (result, v) = self.read(2, i64::from(*value));
        *value = v != 0;
        result
    }
    fn append(&mut self, text: &str) {
        let mut io = EeUnitsGoalIo { text: text.as_ptr(), len: text.len(), ..Default::default() };
        self.call(EE_UNITS_GOAL_HOST_APPEND, 0, 0, &mut io);
    }
    fn append_class_name(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_APPEND_CLASS_NAME, unit, 0);
    }
}

// The patrol groups are Rust objects (patrol_group.rs): their calls are made here (the units' behaviour lane, round
// 2; they were GoalOp's GROUP_* cases), the player's group by id is the C++'s.
// SAFETY (every call): `group` is a live patrol group the goal holds; `unit` a live unit.
#[cfg(not(test))]
impl PatrolHost for OpHost<'_> {
    fn new_group(&mut self) -> u64 {
        pg::ee_units_pg_new() as usize as u64
    }
    fn group_next(&mut self, group: u64, unit: u64) -> u64 {
        pg::game_next(group, unit)
    }
    fn group_previous(&mut self, group: u64, unit: u64) -> u64 {
        pg::game_previous(group, unit)
    }
    fn group_count(&mut self, group: u64) -> u32 {
        pg::group_points_len(group) as u32
    }
    fn group_id(&mut self, group: u64) -> u32 {
        pg::group_id(group)
    }
    fn group_nearest(&mut self, group: u64, x: i64, y: i64) -> u64 {
        pg::ee_units_pg_nearest(pg_of(group), x as i32, y as i32) as usize as u64
    }
    fn player_group(&mut self, unit: u64, id: u32) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_PLAYER_GROUP, unit, u64::from(id)) as u64
    }
    fn group_points(&mut self, group: u64) -> u32 {
        pg::group_points_len(group) as u32
    }
    fn group_point(&mut self, group: u64, index: u32) -> u64 {
        pg::group_point_at(group, index as usize)
    }
}

/// A test binary has no patrol group objects' entry points: the host's calls.
#[cfg(test)]
impl PatrolHost for OpHost<'_> {
    fn new_group(&mut self) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_NEW_PATROL_GROUP, 0, 0) as u64
    }
    fn group_next(&mut self, group: u64, unit: u64) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_GROUP_NEXT, group, unit) as u64
    }
    fn group_previous(&mut self, group: u64, unit: u64) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_GROUP_PREVIOUS, group, unit) as u64
    }
    fn group_count(&mut self, group: u64) -> u32 {
        self.op(EE_UNITS_GOAL_HOST_GROUP_COUNT, group, 0) as u32
    }
    fn group_id(&mut self, group: u64) -> u32 {
        self.op(EE_UNITS_GOAL_HOST_GROUP_ID, group, 0) as u32
    }
    fn group_nearest(&mut self, group: u64, x: i64, y: i64) -> u64 {
        self.op_ints(EE_UNITS_GOAL_HOST_GROUP_NEAREST, group, 0, &[x, y]) as u64
    }
    fn player_group(&mut self, unit: u64, id: u32) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_PLAYER_GROUP, unit, u64::from(id)) as u64
    }
    fn group_points(&mut self, group: u64) -> u32 {
        self.op(EE_UNITS_GOAL_HOST_GROUP_POINTS, group, 0) as u32
    }
    fn group_point(&mut self, group: u64, index: u32) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_GROUP_POINT, group, u64::from(index)) as u64
    }
}

#[cfg(not(test))]
fn pg_of(group: u64) -> *mut pg::EeUnitsPatrolGroup {
    std::ptr::with_exposed_provenance_mut(group as usize)
}

impl CalamityHost for OpHost<'_> {
    fn calamity_class(&mut self, unit: u64, technology: i32) -> (u64, i64, i64) {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = i64::from(technology);
        let class = self.call(EE_UNITS_GOAL_HOST_CALAMITY_CLASS, unit, 0, &mut io) as u64;
        (class, io.i[1], io.i[2])
    }
    fn calamity_place(&mut self, class: u64, unit: u64, x: i32, y: i32) {
        self.op_ints(EE_UNITS_GOAL_HOST_CALAMITY_PLACE, class, unit, &[i64::from(x), i64::from(y)]);
    }
    fn calamity_info(&mut self, class: u64) -> (i64, i32, i32) {
        let mut io = EeUnitsGoalIo::default();
        self.call(EE_UNITS_GOAL_HOST_CALAMITY_INFO, class, 0, &mut io);
        (io.i[0], io.i[1] as i32, io.i[2] as i32)
    }
    fn create_calamity(
        &mut self,
        kind: i64,
        calamity: i64,
        source: u64,
        target: u64,
        tile: (i32, i32),
        unit: u64,
    ) -> bool {
        self.op_ints(
            EE_UNITS_GOAL_HOST_CREATE_CALAMITY,
            source,
            target,
            &[kind, calamity, i64::from(tile.0), i64::from(tile.1), unit as i64],
        ) != 0
    }
    fn reset_saved_group(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_RESET_SAVED_GROUP, unit, 0);
    }
    fn spend_power(&mut self, unit: u64, cost: i32) {
        write_complex(unit, |c| c.mPower = (c.mPower as i32).wrapping_sub(cost) as _);
    }
    fn can_cast_at(&mut self, class: u64, unit: u64, x: i32, y: i32) -> bool {
        self.op_ints(EE_UNITS_GOAL_HOST_CAN_CAST_AT, class, unit, &[i64::from(x), i64::from(y)]) != 0
    }
    fn faces_target(&mut self, unit: u64, target: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_FACES_TARGET, unit, target) != 0
    }
    fn faces_point(&mut self, unit: u64, point: [f32; 3]) -> bool {
        self.op_with_point(EE_UNITS_GOAL_HOST_FACES_POINT, unit, 0, point) != 0
    }
    fn unit_in_set(&mut self, unit: u64, set: i64) -> bool {
        // gUnitSetManager.GetSet((long)set) != NULL && its Contains(the class's type) (the unit sets are Rust)
        #[cfg(not(test))]
        return crate::app::unit_sets::ee_unit_sets_contains(
            set as i32 as u32 as usize,
            read_unit(unit, |u| u.class().map_or(0, |c| c.unit_type())) as u32,
        );
        #[cfg(test)]
        {
            self.op_ints(EE_UNITS_GOAL_HOST_UNIT_IN_SET, unit, 0, &[set]) != 0
        }
    }
    fn stats_range(&mut self, unit: u64) -> f32 {
        read_unit(unit, |u| u.stats().expect("a unit's stats").range())
    }
    fn contact_range(&mut self, unit: u64, target: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_CONTACT_RANGE, unit, target) != 0
    }
    fn distance_to_unit(&mut self, unit: u64, target: u64) -> f32 {
        crate::units::unit_geom::distance_squared_to_unit_of(unit, target)
    }
    fn unit_height(&mut self, unit: u64) -> f32 {
        read_unit(unit, |u| u.height())
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        read_unit(unit, |u| u.hit_points() as i32)
    }
    fn undetectable(&mut self, unit: u64, target: u64) -> bool {
        // the target cloaked, an enemy's, and not a cloak detector itself
        read_unit(unit, |u| {
            with_read(|t| {
                let Some(v) = crate::units::rec::unit_view(t, target) else { return false };
                let Some(c) = v.complex_unit() else { return false };
                let (Some(mine), Some(theirs)) = (u.player(), v.player()) else { return false };
                c.cloakable()
                    && c.cloaked()
                    && theirs.handle() != mine.handle()
                    && mine.enemy(theirs.id() as usize) != 0
                    && v.class().is_some_and(|k| k.unit_class().fields.mCloakRadius == 0)
            })
        })
    }
    fn complex_unit(&mut self, unit: u64) -> u64 {
        read_unit(unit, |u| u.complex_unit_handle())
    }
}

impl ExploreHost for OpHost<'_> {
    fn player_human(&mut self, unit: u64) -> bool {
        player_human(unit)
    }
    fn player_sees_all(&mut self, unit: u64) -> bool {
        read_unit(unit, |u| u.player().expect("a unit's player").sees_all())
    }
    fn container(&mut self, unit: u64) -> u64 {
        read_unit(unit, |u| u.container_handle())
    }
    fn group_units(&mut self, unit: u64) -> i64 {
        // the active group's GetNumUnits() (-1: none)
        read_unit(unit, |u| crate::units::rec::with_group(u.active_group_handle(), |g| g.len() as i64).unwrap_or(-1))
    }
    fn path_area_bounds(&mut self, unit: u64) -> Option<[i32; 4]> {
        let mut io = EeUnitsGoalIo::default();
        if self.call(EE_UNITS_GOAL_HOST_PATH_AREA_BOUNDS, unit, 0, &mut io) == 0 {
            return None;
        }
        Some([io.i[0] as i32, io.i[1] as i32, io.i[2] as i32, io.i[3] as i32])
    }
    fn line_of_sight(&mut self, unit: u64) -> f32 {
        read_unit(unit, unit_line_of_sight)
    }
    fn ring_tiles(&mut self, x: i32, y: i32, ring: i32) -> Vec<(i32, i32)> {
        // EEGetSquareRingTiles (noted), then EEAIRandomShuffle over the physics' draws
        let mut tiles: Vec<(i32, i32)> =
            crate::units::uu_direct::square_ring_tiles(x, y, ring).into_iter().map(|t| (t[0], t[1])).collect();
        crate::units::uu_direct::ai_random_shuffle(&mut tiles, |lo, hi| {
            crate::units::uu_direct::with_game(|g| g.random_long(lo, hi))
        });
        tiles
    }
    fn tile_screen(&mut self, unit: u64, x: i32, y: i32) -> bool {
        self.op_ints(EE_UNITS_GOAL_HOST_TILE_SCREEN, unit, 0, &[i64::from(x), i64::from(y)]) != 0
    }
    fn cell_taken(&mut self, unit: u64, x: i32, y: i32) -> bool {
        // mActiveGroup != NULL && mActiveGroup->IsCellTaken(the tile's centre) (ag_host.rs)
        #[cfg(not(test))]
        {
            let group = read_unit(unit, |u| u.active_group_handle());
            let cell = [x as f32 + 0.5, y as f32 + 0.5, 0.0];
            // SAFETY: a live point
            group != 0 && crate::units::ag_host::ee_units_ag_reserved(group, &cell, 1) != 0
        }
        #[cfg(test)]
        {
            self.op_ints(EE_UNITS_GOAL_HOST_CELL_TAKEN, unit, 0, &[i64::from(x), i64::from(y)]) != 0
        }
    }
    fn can_stand(&mut self, unit: u64, x: i32, y: i32) -> bool {
        crate::units::uu_direct::can_stand_on(x, y, unit)
    }
    fn path_reachable(&mut self, unit: u64, from: (i32, i32), to: (i32, i32)) -> bool {
        #[cfg(not(test))]
        {
            // SAFETY: the goal's live unit
            crate::astar::request::path_reachable(unit, from, to)
        }
        #[cfg(test)]
        {
            let _ = (unit, from, to);
            false
        }
    }
    fn path_area_id(&mut self, x: i32, y: i32) -> u16 {
        crate::units::uu_direct::with_game(|g| g.path_area_id(x, y))
    }
    fn map_dimensions(&mut self) -> [i32; 4] {
        let mut io = EeUnitsGoalIo::default();
        self.call(EE_UNITS_GOAL_HOST_MAP_DIMENSIONS, 0, 0, &mut io);
        [io.i[0] as i32, io.i[1] as i32, io.i[2] as i32, io.i[3] as i32]
    }
    fn continent_point(&mut self, unit: u64) -> Option<(i32, i32)> {
        let mut io = EeUnitsGoalIo::default();
        if self.call(EE_UNITS_GOAL_HOST_CONTINENT_POINT, unit, 0, &mut io) == 0 {
            return None;
        }
        Some((io.i[0] as i32, io.i[1] as i32))
    }
    fn random(&mut self, low: i32, high: i32) -> i32 {
        crate::units::uu_direct::with_game(|g| g.random_long(low, high))
    }
    fn notice_foreign(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_NOTICE_FOREIGN, unit, 0);
    }
    fn unit_family(&mut self, unit: u64) -> i64 {
        read_unit(unit, |u| u.class().expect("a unit's class").family() as i64)
    }
    fn owns_lighthouse(&mut self, unit: u64) -> bool {
        let owner = read_unit(unit, |u| u.player().map_or(0, |p| p.id()));
        !crate::units::uu_direct::player_units_of_type(LIGHTHOUSE_AT_ALEXANDRIA, owner as i32).is_empty()
    }
}

impl crate::units::world::WorldHost for OpHost<'_> {
    fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64> {
        crate::units::uu_direct::units_in_radius(center[0], center[1], radius)
    }
    fn footprint_tiles(&mut self, unit: u64) -> Vec<(i32, i32)> {
        crate::units::uu_direct::footprint_tiles(unit).into_iter().map(|t| (t[0], t[1])).collect()
    }
    fn footprint_units(&mut self, unit: u64) -> Vec<u64> {
        crate::units::uu_direct::units_on(&crate::units::uu_direct::footprint_tiles(unit))
    }
    fn blocking_units(&mut self, player: u64, unit_type: i32, x: i32, y: i32) -> Vec<u64> {
        crate::units::uu_direct::tile_units_standing(player, unit_type, crate::units::uu_direct::map_tile(x, y), 2)
    }
    fn movable_units(&mut self, player: u64, unit_type: i32, x: i32, y: i32) -> Vec<u64> {
        crate::units::uu_direct::tile_units_standing(player, unit_type, crate::units::uu_direct::map_tile(x, y), 1)
    }
    fn tile_standing(&mut self, unit: u64, player: u64, unit_type: i32) -> i32 {
        crate::units::uu_direct::tile_unit_standing(unit, player, unit_type, false)
    }
    fn action_changed(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_ACTION_CHANGED, unit, 0);
    }
    fn new_build_goal(&mut self, player: u64, target: u64) -> u64 {
        // EEUGRust::NewBuildRepair(player, target, false): the object, then the build body's constructor
        let goal = self.new_goal(GOAL_BUILD_REPAIR, false);
        let mut io = EeUnitsGoalIo::default();
        crate::units::build::body(EE_UNITS_GOAL_NEW_BUILD, goal, player, target, &mut io, self);
        goal
    }
    fn set_gather_storage(&mut self, goal: u64, storage: u64) {
        let mut io = EeUnitsGoalIo::default();
        crate::units::gather::body(EE_UNITS_GOAL_GATHER_SET_STORAGE, goal, storage, 0, &mut io, self);
    }
}

impl crate::units::world::GatheringHost for OpHost<'_> {
    fn animation(&mut self, unit: u64) -> i64 {
        i64::from(self.build_unit(unit).animation)
    }
    fn take_hit(&mut self, resource: u64, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_TAKE_HIT, resource, unit);
    }
    fn take_one(&mut self, resource: u64, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_TAKE_ONE, resource, unit);
    }
    fn regrow(&mut self, resource: u64, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_REGROW, resource, unit);
    }
    fn work_timer(&mut self, unit: u64, resource: u64) {
        self.op(EE_UNITS_GOAL_HOST_WORK_TIMER, unit, resource);
    }
    fn high_tech_tools(&mut self, unit: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_HIGH_TECH_TOOLS, unit, 0) != 0
    }
    fn release_fire(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_RELEASE_FIRE, unit, 0);
    }
    fn mining_beam(&mut self, unit: u64, resource: u64) {
        self.op(EE_UNITS_GOAL_HOST_MINING_BEAM, unit, resource);
    }
    fn set_resource_type(&mut self, unit: u64, resource_type: i32) {
        crate::units::rec::with_unit_mut(unit, |u| u.unit.mResourceType = resource_type as u32);
    }
    fn find_fish(&mut self, unit: u64, fish: u64) -> u64 {
        // the naval citizen's FindResourceOfKind around the fish: five times its sight, the fish's type
        let range = read_unit(unit, |u| crate::units::physics::lrintf(unit_line_of_sight(u) * 5.0));
        let kind = read_unit(fish, |f| f.resource_type()) as i32;
        crate::units::gather_world::GatherWorldHost::resource_of_kind(self, unit, fish, fish, range, kind, &[], true)
    }
    fn random_draw(&mut self) -> f32 {
        self.op_point(EE_UNITS_GOAL_HOST_GENERATE, 0, 0, &[])[0]
    }
    fn can_fire_over_walls(&mut self, unit: u64) -> bool {
        read_unit(unit, |u| u.stats().is_some_and(|s| s.upgrade().fields.mCanFireOverWalls))
    }
}

fn tiles_in(io: &mut EeUnitsGoalIo, tiles: &[(i32, i32)]) {
    for (k, t) in tiles.iter().enumerate() {
        io.i[2 * k] = i64::from(t.0);
        io.i[2 * k + 1] = i64::from(t.1);
    }
}

fn tiles_out(io: &EeUnitsGoalIo, tiles: &mut [(i32, i32)]) {
    for (k, t) in tiles.iter_mut().enumerate() {
        *t = (io.i[2 * k] as i32, io.i[2 * k + 1] as i32);
    }
}

impl UnloadHost for OpHost<'_> {
    fn unload_range(&mut self, unit: u64) -> f32 {
        read_unit(unit, |u| u.class().expect("a unit's class").unload_range())
    }
    fn class_type(&mut self, unit: u64) -> i64 {
        read_unit(unit, |u| u.class().expect("a unit's class").unit_type() as i64)
    }
    fn cargo_count(&mut self, unit: u64) -> u32 {
        read_unit(unit, |u| u.cargo_len() as u32)
    }
    fn cargo_category(&mut self, unit: u64) -> i64 {
        read_unit(unit, |u| {
            let cargo = u.cargo(0).expect("a transport's first cargo");
            cargo.class().expect("a unit's class").category() as i64
        })
    }
    fn transport_kind(&mut self, unit: u64) -> i64 {
        transport_kind(unit)
    }
    fn can_unload_at(&mut self, unit: u64, tile: (i32, i32)) -> bool {
        self.op_ints(EE_UNITS_GOAL_HOST_CAN_UNLOAD_AT, unit, 0, &[i64::from(tile.0), i64::from(tile.1)]) != 0
    }
    fn find_unload_tiles(&mut self, unit: u64, tiles: &mut [(i32, i32); 4]) {
        let mut io = EeUnitsGoalIo::default();
        tiles_in(&mut io, tiles);
        self.call(EE_UNITS_GOAL_HOST_FIND_UNLOAD_TILES, unit, 0, &mut io);
        tiles_out(&io, tiles);
    }
    fn can_unload_near(&mut self, unit: u64, tiles: &mut [(i32, i32); 3]) -> bool {
        let mut io = EeUnitsGoalIo::default();
        tiles_in(&mut io, tiles);
        let near = self.call(EE_UNITS_GOAL_HOST_CAN_UNLOAD_NEAR, unit, 0, &mut io) != 0;
        tiles_out(&io, tiles);
        near
    }
    fn human(&mut self, unit: u64) -> bool {
        player_human(unit)
    }
    fn same_player(&mut self, unit: u64, other: u64) -> bool {
        read_unit(unit, |u| u.player().map(|p| p.handle()) == read_unit(other, |o| o.player().map(|p| p.handle())))
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        read_unit(unit, |u| u.hit_points() as i32)
    }
    fn start_action_only(&mut self, unit: u64, action: i64) {
        self.op_ints(EE_UNITS_GOAL_HOST_START_ACTION, unit, 0, &[action, 1]);
    }
    fn fire_cargo(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_FIRE_CARGO, unit, 0);
    }
    fn unload_at(&mut self, unit: u64, tile: (i32, i32)) {
        self.op_ints(EE_UNITS_GOAL_HOST_UNLOAD_AT, unit, 0, &[i64::from(tile.0), i64::from(tile.1)]);
    }
    fn unload_sound(&mut self, unit: u64, space: bool) {
        self.op_ints(EE_UNITS_GOAL_HOST_UNLOAD_SOUND, unit, 0, &[i64::from(space)]);
    }
    fn complex_unit(&mut self, unit: u64) -> u64 {
        read_unit(unit, |u| u.complex_unit_handle())
    }
}

impl LoadHost for OpHost<'_> {
    fn load_class(&mut self, unit: u64) -> LoadClass {
        // (zeros for no unit)
        let class = (unit != 0).then(|| read_unit(unit, |u| u.class().map(|c| c.handle()))).flatten().unwrap_or(0);
        if class == 0 {
            return LoadClass {
                garrison_capacity: 0,
                transport_capacity: 0,
                weight: 0,
                garrison_technology: 0,
                unit_type: 0,
                can_garrison: false,
                tile_size: 0,
                load_range: 0.0,
                inner_sphere: 0.0,
            };
        }
        read_class(class, |c| {
            let f = &c.unit_class().fields;
            LoadClass {
                garrison_capacity: f.mGarrisonCapacity as i32,
                transport_capacity: f.mTransportCapacity as i32,
                weight: f.mWeight as i32,
                garrison_technology: f.mGarrisonTechnology as i32,
                unit_type: c.unit_type() as i64,
                can_garrison: f.mCanGarrison,
                tile_size: c.tile_size() as i32,
                load_range: f.mLoadRange,
                inner_sphere: f.mInnerCollisionSphere,
            }
        })
    }
    fn load_unit(&mut self, unit: u64) -> LoadUnit {
        let mut io = EeUnitsGoalIo::default();
        self.call(EE_UNITS_GOAL_HOST_LOAD_UNIT, unit, 0, &mut io);
        LoadUnit {
            garrison_count: io.i[0] as i32,
            cargo_room: io.i[1] as i32,
            hit_points: io.i[2] as i32,
            disabled: io.i[3] != 0,
            no_waypoints: io.i[4] != 0,
            animation: io.i[5],
        }
    }
    fn unit_location(&mut self, unit: u64) -> [f32; 3] {
        read_unit(unit, |u| u.location())
    }
    fn line_blocked(&mut self, from: (i32, i32), to: (i32, i32)) -> bool {
        crate::units::uu_direct::line_blocked(from.0, from.1, to.0, to.1)
    }
    fn transport_kind(&mut self, unit: u64) -> i64 {
        transport_kind(unit)
    }
    fn can_load(&mut self, container: u64, unit: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_CAN_LOAD, container, unit) != 0
    }
    fn boarding_location(&mut self, unit: u64, container: u64, location: [f32; 3], out: &mut [f32; 3]) {
        let mut io = EeUnitsGoalIo::default();
        io.f[..3].copy_from_slice(&location);
        io.f[3..6].copy_from_slice(out);
        self.call(EE_UNITS_GOAL_HOST_BOARDING, unit, container, &mut io);
        out.copy_from_slice(&io.f[3..6]);
    }
    fn pick_tile_near(&mut self, unit: u64, container: u64, out: &mut [f32; 3]) -> bool {
        let tiles = crate::units::uu_direct::tiles_around(unit, container, 1, 0, false);
        crate::units::uu_direct::pick_tile_near(&tiles, unit, container, false, out)
    }
    fn rendezvous_tiles(&mut self, container: u64, units: &[u64], base: bool, tiles: &mut [(i32, i32); 2]) {
        let mut io = EeUnitsGoalIo { list: units.as_ptr(), list_len: units.len(), ..Default::default() };
        tiles_in(&mut io, tiles);
        io.i[4] = i64::from(base);
        self.call(EE_UNITS_GOAL_HOST_RENDEZVOUS, container, 0, &mut io);
        tiles_out(&io, tiles);
    }
    fn center_offset(&mut self, container: u64, point: &mut [f32; 2]) {
        let (x, y) = crate::units::uu_direct::with_game(|g| g.center_offset(container, point[0], point[1]));
        *point = [x, y];
    }
    fn garrison_upgrade(&mut self, container: u64, technology: i32) -> (bool, i32, bool) {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = i64::from(technology);
        self.call(EE_UNITS_GOAL_HOST_GARRISON_UPGRADE, container, 0, &mut io);
        (io.i[0] != 0, io.i[1] as i32, io.i[2] != 0)
    }
    fn unit_goal(&mut self, unit: u64, goal_state: bool) -> (u64, i64) {
        // GetGoal() (mGoalState) or GetLoadGoal() (mActiveGoal), its kind (-1: none)
        read_unit(unit, |u| {
            let (goal, kind) =
                if goal_state { (u.goal_handle(), u.goal()) } else { (u.active_goal_handle(), u.active_goal()) };
            (goal, kind.map_or(-1, |(k, _)| i64::from(k)))
        })
    }
    fn queued_goal_kind(&mut self, unit: u64, index: i64) -> i64 {
        self.op(EE_UNITS_GOAL_HOST_QUEUED_GOAL_KIND, unit, index as u64)
    }
    fn clear_goals(&mut self, unit: u64, index: i64) {
        self.op(EE_UNITS_GOAL_HOST_CLEAR_GOALS, unit, index as u64);
    }
    fn holder(&mut self, unit: u64) -> u64 {
        read_unit(unit, |u| u.container_handle())
    }
    fn deposit(&mut self, unit: u64, container: u64) {
        self.op(EE_UNITS_GOAL_HOST_DEPOSIT, unit, container);
    }
    fn garrison_unit(&mut self, container: u64, unit: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_GARRISON_UNIT, container, unit) != 0
    }
    fn load_cargo(&mut self, container: u64, unit: u64) -> i64 {
        self.op(EE_UNITS_GOAL_HOST_LOAD_CARGO, container, unit)
    }
    fn has_cargo(&mut self, container: u64, unit: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_HAS_CARGO, container, unit) != 0
    }
    fn play_sound(&mut self, unit: u64, sound: i64) {
        self.op_ints(EE_UNITS_GOAL_HOST_PLAY_SOUND, unit, 0, &[sound]);
    }
    fn replace_class(&mut self, container: u64, class: i32) {
        self.op_ints(EE_UNITS_GOAL_HOST_REPLACE_CLASS, container, 0, &[i64::from(class)]);
    }
    fn generate(&mut self) -> f32 {
        self.op_point(EE_UNITS_GOAL_HOST_GENERATE, 0, 0, &[])[0]
    }
    fn fires_over_walls(&mut self, unit: u64) -> bool {
        read_unit(unit, |u| u.stats().is_some_and(|s| s.upgrade().fields.mCanFireOverWalls))
    }
    fn same_player(&mut self, unit: u64, other: u64) -> bool {
        read_unit(unit, |u| u.player().map(|p| p.handle()) == read_unit(other, |o| o.player().map(|p| p.handle())))
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        read_unit(unit, |u| u.hit_points() as i32)
    }
    fn complex_unit(&mut self, unit: u64) -> u64 {
        read_unit(unit, |u| u.complex_unit_handle())
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.write(3, i64::from(value.to_bits()))
    }
    fn read_f32(&mut self, value: &mut f32) -> i32 {
        let (result, v) = self.read(3, i64::from(value.to_bits()));
        *value = f32::from_bits(v as u32);
        result
    }
}

impl BuildHost for OpHost<'_> {
    fn build_unit(&mut self, unit: u64) -> EeUnitsBuildUnit {
        if unit == 0 {
            return EeUnitsBuildUnit::default();
        }
        let (mut fields, human) = read_unit(unit, |u| build_unit_fields(u, false));
        // `IsHuman()` (a virtual) is the host's
        if human {
            fields.human = player_human(unit);
        }
        fields
    }
    fn build_unit_basic(&mut self, unit: u64) -> EeUnitsBuildUnit {
        if unit == 0 {
            return EeUnitsBuildUnit::default();
        }
        read_unit(unit, |u| build_unit_fields(u, true)).0
    }
    fn tech_node(&mut self, player: u64, technology: i32) -> u64 {
        // GetTechTree()->Get(technology) (the tree's view)
        #[cfg(not(test))]
        {
            read_player(player, |p| {
                p.tech_tree().and_then(|tree| tree.node(i64::from(technology))).map_or(0, |n| n.handle())
            })
        }
        #[cfg(test)]
        {
            self.op_ints(EE_UNITS_GOAL_HOST_TECH_NODE, player, 0, &[i64::from(technology)]) as u64
        }
    }
    fn node_info(&mut self, node: u64) -> (i32, i32, i32) {
        let mut io = EeUnitsGoalIo::default();
        self.call(EE_UNITS_GOAL_HOST_NODE_INFO, node, 0, &mut io);
        (io.i[0] as i32, io.i[1] as i32, io.i[2] as i32)
    }
    fn player_id(&mut self, player: u64) -> i32 {
        read_player(player, |p| p.id() as i32)
    }
    fn class_type(&mut self, class: u64) -> i32 {
        read_class(class, |c| c.unit_type() as i32)
    }
    fn builders_add(&mut self, unit: u64, delta: i32) {
        write_complex(unit, |c| c.mNumBuilders = (c.mNumBuilders as i32).wrapping_add(delta) as _);
    }
    fn attack_part(&mut self, unit: u64, target: u64) -> u64 {
        crate::units::uu_direct::attack_part(unit, target)
    }
    fn in_work_reach(&mut self, unit: u64, target: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_IN_WORK_REACH, unit, target) != 0
    }
    fn surrounding_tiles(&mut self, target: u64) -> Vec<(i32, i32)> {
        let mut tiles: Vec<(i32, i32)> = Vec::new();
        let mut io = EeUnitsGoalIo { sink: std::ptr::from_mut(&mut tiles).cast(), ..Default::default() };
        self.call(EE_UNITS_GOAL_HOST_SURROUNDING_TILES, target, 0, &mut io);
        tiles
    }
    fn complete_building(&mut self, worker: u64, outer: u64, target_type: i32) {
        self.op_ints(EE_UNITS_GOAL_HOST_COMPLETE_BUILDING, worker, outer, &[i64::from(target_type)]);
    }
    fn play_effect(&mut self, unit: u64, effect: i32) {
        self.op_ints(EE_UNITS_GOAL_HOST_PLAY_EFFECT, unit, 0, &[i64::from(effect)]);
    }
    fn set_production_time(&mut self, unit: u64, time: i32) {
        write_complex(unit, |c| c.mProductionTime = time as _);
    }
    fn set_work_timer(&mut self, unit: u64, time: i32) {
        write_complex(unit, |c| c.mWorkTimer = time as _);
    }
    fn face_target(&mut self, unit: u64, target: u64) {
        self.op(EE_UNITS_GOAL_HOST_FACE_TARGET, unit, target);
    }
    fn fill_parts(&mut self, outer: u64) {
        self.op(EE_UNITS_GOAL_HOST_FILL_PARTS, outer, 0);
    }
    fn next_free_tile(&mut self, unit: u64, target: u64) -> Option<[f32; 3]> {
        let mut p = [0.0; 3];
        crate::units::uu_direct::spot(2, unit, target, &mut p).then_some(p)
    }
    fn cancel_foundation(&mut self, outer: u64, worker: u64, node: u64) {
        self.op_ints(EE_UNITS_GOAL_HOST_CANCEL_FOUNDATION, outer, worker, &[node as i64]);
    }
    fn location_goal(&mut self, unit: u64, point: [f32; 3]) {
        self.op_with_point(EE_UNITS_GOAL_HOST_LOCATION_GOAL, unit, 0, point);
    }
    fn help_build_nearby(&mut self, unit: u64, target: u64) {
        crate::units::world::help_build_nearby(self, unit, target);
    }
    fn tend_next_farm(&mut self, unit: u64, target: u64) {
        crate::units::gather_world::tend_next_farm(self, unit, target);
    }
    fn gather_near(&mut self, unit: u64, target: u64) {
        crate::units::gather_world::gather_near_building(self, unit, target);
    }
    fn gate_side_part(&mut self, target: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_GATE_SIDE_PART, target, 0) != 0
    }
    fn build_event(&mut self, player: u64, target: u64, repair: bool) {
        self.op_ints(EE_UNITS_GOAL_HOST_BUILD_EVENT, player, target, &[i64::from(repair)]);
    }
    fn abandon_building(&mut self, _unit: u64, _target: u64) {
        // (main's stage 6: the C++ build manager is gone; the Lua verbs send builders to the foundations left
        // without one, data/ai/lib/verbs.lua)
    }
    fn halt(&mut self, unit: u64, action: i64) {
        // `SetCurrentPhysicsAction((long)action)`, `SetVelocity(0.0f)`, `mAngularVelocity = GEOrientation()`
        read_unit(unit, |u| crate::units::update_views::halt(u, Some(action as i32 as u32)));
    }
    fn site_taken(&mut self, target: u64, player: u64, target_type: i32) -> bool {
        crate::units::world::site_taken(self, target, player, target_type)
    }
    fn footprint_clear(&mut self, target: u64, player: u64, target_type: i32) -> bool {
        crate::units::world::footprint_clear(self, target, player, target_type)
    }
    fn site_free(&mut self, target: u64, player: u64, target_type: i32) -> bool {
        crate::units::world::site_free(self, target, player, target_type)
    }
    fn other_goal_queued(&mut self, unit: u64, goal: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_OTHER_GOAL_QUEUED, unit, goal) != 0
    }
    fn resource_users(&mut self, unit: u64) -> i32 {
        crate::units::uu_direct::with_game(|g| g.resource_users(unit))
    }
    fn new_gather(&mut self, resource: u64, storage: u64, arg: bool) -> u64 {
        self.op_ints(EE_UNITS_GOAL_HOST_NEW_GATHER, resource, storage, &[i64::from(arg)]) as u64
    }
    fn set_goal(&mut self, unit: u64, goal: u64, queue: i32, flag: i32) {
        self.op_ints(EE_UNITS_GOAL_HOST_SET_GOAL, unit, goal, &[i64::from(queue), i64::from(flag)]);
    }
    fn nearest_site(&mut self, unit: u64) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_NEAREST_SITE, unit, 0) as u64
    }
    fn clear_site(&mut self, target: u64) {
        crate::units::uu_direct::clear_site(target);
    }
    fn can_produce(&mut self, target: u64, outer: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_CAN_PRODUCE, target, outer) != 0
    }
    fn can_afford_repair(&mut self, unit: u64, outer: u64, amount: i32) -> bool {
        self.op_ints(EE_UNITS_GOAL_HOST_CAN_AFFORD_REPAIR, unit, outer, &[i64::from(amount)]) != 0
    }
    fn friendly(&mut self, player: u64, unit: u64) -> bool {
        // the unit is the player's, or the player is not at war with its owner
        read_unit(unit, |u| {
            let owner = u.player().expect("a unit's player");
            read_player(player, |p| owner.handle() == p.handle() || p.enemy(owner.id() as usize) == 0)
        })
    }
    fn in_cinematic(&mut self) -> bool {
        with_read(|t| crate::world::WorldView::global(t).is_some_and(|w| w.in_cinematic()))
    }
    fn set_paid(&mut self, outer: u64) {
        write_complex(outer, |c| c.mIsPaidFor = true);
    }
    fn pay(&mut self, player: u64, node: u64, fraction: f32) {
        let mut io = EeUnitsGoalIo::default();
        io.f[0] = fraction;
        self.call(EE_UNITS_GOAL_HOST_PAY, player, node, &mut io);
    }
    fn set_hit_points(&mut self, unit: u64, hit_points: i32) {
        self.op_ints(EE_UNITS_GOAL_HOST_SET_HIT_POINTS, unit, 0, &[i64::from(hit_points)]);
    }
    fn foundation_started(&mut self, outer: u64, target: u64, wonder: bool) {
        self.op_ints(EE_UNITS_GOAL_HOST_FOUNDATION_STARTED, outer, target, &[i64::from(wonder)]);
    }
    fn goal_arg(&mut self, goal: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_GOAL_ARG, goal, 0) != 0
    }
    fn deposit(&mut self, unit: u64, target: u64) {
        self.op(EE_UNITS_GOAL_HOST_DEPOSIT, unit, target);
    }
    fn goal_state(&mut self, unit: u64) -> u64 {
        read_unit(unit, |u| u.goal_handle())
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.write(3, i64::from(value.to_bits()))
    }
    fn read_f32(&mut self, value: &mut f32) -> i32 {
        let (result, v) = self.read(3, i64::from(value.to_bits()));
        *value = f32::from_bits(v as u32);
        result
    }
}

impl crate::units::location::LocationHost for OpHost<'_> {
    fn unit_category(&mut self, unit: u64) -> i64 {
        read_unit(unit, |u| u.class().map_or(0, |c| c.category() as i64))
    }
    fn unit_transformation(&mut self, unit: u64) -> ee_base::math::types::GeTransformation {
        ee_base::math::types::GeTransformation { m: read_unit(unit, |u| u.transform()) }
    }
    fn set_transformation(&mut self, unit: u64, t: &ee_base::math::types::GeTransformation) {
        crate::units::uu_direct::with_game(|g| g.set_transformation(unit, t));
    }
    fn set_target_search_timer(&mut self, unit: u64, value: i64) {
        write_complex(unit, |c| c.mTargetSearchTimer = value as _);
    }
    fn goal_queue_len(&mut self, unit: u64) -> i64 {
        self.op(EE_UNITS_GOAL_HOST_GOAL_QUEUE_LEN, unit, 0)
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.write(3, i64::from(value.to_bits()))
    }
    fn read_f32(&mut self, value: &mut f32) -> i32 {
        let (result, v) = self.read(3, i64::from(value.to_bits()));
        *value = f32::from_bits(v as u32);
        result
    }
}

impl OpHost<'_> {
    #[cfg(test)]
    fn op_point_io(&mut self, op: i32, a: u64, b: u64, out: &mut [f32; 3]) -> bool {
        let mut io = EeUnitsGoalIo::default();
        io.f[..3].copy_from_slice(out);
        let found = self.call(op, a, b, &mut io) != 0;
        out.copy_from_slice(&io.f[..3]);
        found
    }
}

impl GatherHost for OpHost<'_> {
    fn farm_tile(&mut self, farm: u64, near: u64) -> (i32, i32) {
        // the farm's footprint (noted) sorted the MSVC way by EETileDistanceLess(near's tile): the nearest first
        let mut tiles = crate::units::uu_direct::footprint_tiles(farm);
        let (cx, cy) = read_unit(near, |n| n.tile_xy());
        let d = |t: &[i32; 2]| {
            let dy = (cy as i32).wrapping_sub(t[1]);
            let dx = (cx as i32).wrapping_sub(t[0]);
            dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
        };
        crate::units::msvc_sort::sort_by(&mut tiles, |a, b| d(a) < d(b));
        (tiles[0][0], tiles[0][1])
    }
    fn resource_spot(&mut self, unit: u64, resource: u64, out: &mut [f32; 3]) -> bool {
        crate::units::uu_direct::spot(1, unit, resource, out)
    }
    fn next_resource(&mut self, unit: u64, resource: u64, kind: i32, passed: &[u64]) -> u64 {
        let mut io = EeUnitsGoalIo { list: passed.as_ptr(), list_len: passed.len(), ..Default::default() };
        io.i[0] = i64::from(kind);
        self.call(EE_UNITS_GOAL_HOST_NEXT_RESOURCE, unit, resource, &mut io) as u64
    }
    fn find_storage(&mut self, unit: u64, new: bool) -> u64 {
        self.op_ints(EE_UNITS_GOAL_HOST_FIND_STORAGE, unit, 0, &[i64::from(new)]) as u64
    }
    fn free_tile(&mut self, unit: u64, storage: u64, out: &mut [f32; 3]) -> bool {
        crate::units::uu_direct::spot(2, unit, storage, out)
    }
    fn tile_height(&mut self, unit: u64) -> f32 {
        read_unit(unit, |u| u.tile().expect("a unit's tile").height())
    }
    fn at_resource_spot(&mut self, unit: u64, resource: u64) -> bool {
        crate::units::gather_world::at_resource_spot(self, unit, resource)
    }
    fn next_farm(&mut self, unit: u64, resource: u64) {
        crate::units::gather_world::next_farm(self, unit, resource);
    }
    fn storage_search(&mut self, unit: u64) -> Option<u64> {
        let found = self.op(EE_UNITS_GOAL_HOST_STORAGE_SEARCH, unit, 0);
        if found == -1 {
            None
        } else {
            Some(found as u64)
        }
    }
    fn gather_spot(&mut self, unit: u64, resource: u64) -> Option<[f32; 3]> {
        // EEGatherFindSpot (gather_spot.rs; the goal host's case once)
        #[cfg(not(test))]
        return crate::units::gather_spot::game_find_spot(unit, resource);
        #[cfg(test)]
        {
            let mut out = [0.0f32; 3];
            self.op_point_io(EE_UNITS_GOAL_HOST_GATHER_SPOT, unit, resource, &mut out).then_some(out)
        }
    }
    fn begin_gathering(&mut self, unit: u64, resource: u64) {
        crate::units::world::begin_gathering(self, unit, resource);
    }
    fn deposit_load(&mut self, unit: u64, storage: u64) {
        crate::units::uu_direct::deposit_load(unit, storage);
    }
    fn next_tree(&mut self, unit: u64, resource: u64) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_NEXT_TREE, unit, resource) as u64
    }
    fn build_farms(&mut self, unit: u64, goal: u64) {
        crate::units::world::build_farms(self, unit, goal);
    }
    fn hunt(&mut self, unit: u64, resource: u64, arg: bool) -> bool {
        self.op_ints(EE_UNITS_GOAL_HOST_HUNT, unit, resource, &[i64::from(arg)]) != 0
    }
    fn set_gathered(&mut self, unit: u64, resource: u64) {
        self.op(EE_UNITS_GOAL_HOST_SET_GATHERED, unit, resource);
    }
    fn gather_room(&mut self, unit: u64, resource: u64) -> bool {
        crate::units::gather_world::has_gather_room(self, unit, resource)
    }
    fn last_waypoint(&mut self, unit: u64) -> [f32; 3] {
        self.op_point(EE_UNITS_GOAL_HOST_LAST_WAYPOINT, unit, 0, &[])
    }
    fn resource_reach(&mut self, unit: u64, resource: u64, point: [f32; 3]) -> bool {
        crate::units::uu_direct::within_reach_of(point, unit, resource)
    }
    fn storage_reach(&mut self, storage: u64, point: [f32; 3]) -> bool {
        // IsStorageInReach: within the storage's inner radius times sqrt 2, squared
        read_unit(storage, |s| {
            let c = s.complex_unit().expect("a storage's complex unit");
            let range = inner_sphere(s) * std::f32::consts::SQRT_2;
            distance_squared_2d(&c, point[0], point[1]) <= range * range
        })
    }
    fn set_active(&mut self, goal: u64, active: bool) {
        self.op_ints(EE_UNITS_GOAL_HOST_SET_ACTIVE, goal, 0, &[i64::from(active)]);
    }
    fn find_ghost(&mut self, id: u32, complex: bool) -> u64 {
        self.op(EE_UNITS_GOAL_HOST_FIND_GHOST, u64::from(id), u64::from(complex)) as u64
    }
    fn at_resource(&mut self, unit: u64, resource: u64) -> bool {
        // IsAtResource: on its farm's tile or within reach of another resource; a land gatherer faces it
        let (x, y) = read_unit(unit, |u| u.tile_xy());
        let tile = crate::units::uu_direct::map_tile(x as i32, y as i32);
        let on_tile = read_tile(tile, |v| v.units().any(|u| u.is_some_and(|u| u.handle() == resource)));
        let farm = read_unit(resource, |r| r.class().map_or(0, |c| c.unit_type())) == UNIT_TYPE_FARM;
        let result = if farm { on_tile } else { crate::units::uu_direct::within_reach(unit, resource) };
        let naval = read_unit(unit, |u| u.class().map_or(0, |c| c.category())) == CATEGORY_NAVAL_CITIZEN;
        if result && !naval {
            self.op(EE_UNITS_GOAL_HOST_FACE_TARGET, unit, resource);
        }
        result
    }
    fn at_storage(&mut self, unit: u64, storage: u64) -> bool {
        // IsAtStorage: within the storage's inner radius squared times sqrt 2 (DistanceSquaredTo: y first)
        read_unit(storage, |s| {
            let c = s.complex_unit().expect("a storage's complex unit");
            let (a, b) = (c.location(), read_unit(unit, |u| u.location()));
            let dy = a[1] - b[1];
            let dx = a[0] - b[0];
            let range = inner_sphere(s);
            dx * dx + dy * dy <= range * range * std::f32::consts::SQRT_2
        })
    }
    fn line_to_unit_blocked(&mut self, unit: u64, target: u64) -> bool {
        self.op(EE_UNITS_GOAL_HOST_LINE_TO_UNIT_BLOCKED, unit, target) != 0
    }
    fn accessible(&mut self, unit: u64, resource: u64) -> bool {
        // EEGatherAccessible (gather_spot.rs; the goal host's case once)
        #[cfg(not(test))]
        return crate::units::gather_spot::game_accessible(unit, resource);
        #[cfg(test)]
        {
            self.op(EE_UNITS_GOAL_HOST_ACCESSIBLE, unit, resource) != 0
        }
    }
    fn path_length(&mut self, unit: u64, tile: (i32, i32)) -> f32 {
        crate::units::uu_direct::path_length_to(unit, [tile.0, tile.1], 0x10, false)
    }
    fn gather_work(&mut self, unit: u64, resource: u64) {
        crate::units::world::gather_work(self, unit, resource);
    }
    fn naval_search(&mut self, unit: u64, resource: u64) -> (i64, u64) {
        crate::units::world::naval_search(self, unit, resource)
    }
    fn reset_active_path(&mut self, unit: u64) {
        self.op(EE_UNITS_GOAL_HOST_RESET_ACTIVE_PATH, unit, 0);
    }
}

// ---- the goal's bodies, by operation (`EEUGRust`'s virtuals and accessors)
pub const EE_UNITS_GOAL_DESTROY: i32 = 1;
/// `b`: the base goal's `GetB1C()`; the new goal's handle
pub const EE_UNITS_GOAL_CLONE: i32 = 2;
pub const EE_UNITS_GOAL_DUMP: i32 = 3;
pub const EE_UNITS_GOAL_CHECKSUM: i32 = 4;
pub const EE_UNITS_GOAL_DEBUG_LINE: i32 = 5;
pub const EE_UNITS_GOAL_DEBUG_TEXT: i32 = 6;
/// `io.f`: the location
pub const EE_UNITS_GOAL_LOCATION: i32 = 7;
/// `a`: the unit; `io.f`: the destination (the unit's active group told)
pub const EE_UNITS_GOAL_DESTINATION: i32 = 8;
pub const EE_UNITS_GOAL_START_ACTION: i32 = 9;
pub const EE_UNITS_GOAL_SET_OWNER: i32 = 10;
pub const EE_UNITS_GOAL_STEP: i32 = 11;
pub const EE_UNITS_GOAL_LOAD: i32 = 12;
/// `a`, `b`: the save's major and minor version
pub const EE_UNITS_GOAL_SAVE: i32 = 13;
pub const EE_UNITS_GOAL_REPAIR: i32 = 14;
pub const EE_UNITS_GOAL_START: i32 = 15;
/// `a`: the unit, `b`: the event; 0 or 1
pub const EE_UNITS_GOAL_EVALUATE: i32 = 16;
/// `a`: the old complex unit, `b`: the new one, `io.i[0]` the unit whose goal it is
pub const EE_UNITS_GOAL_REPLACE_UNIT: i32 = 17;
/// `GetMaxPathAttempts` (the base goal's 3 but for the unload's 9)
pub const EE_UNITS_GOAL_MAX_PATH_ATTEMPTS: i32 = 18;
/// `a`: the unit; `Suits` (true but for the unload)
pub const EE_UNITS_GOAL_SUITS: i32 = 19;
/// `a`: the new path attempt count (`SetPathAttempts`, after the base goal's; nothing more for these kinds)
pub const EE_UNITS_GOAL_SET_PATH_ATTEMPTS: i32 = 22;
/// `a`: the unit; `AddCreatedUnit` and `Abandon` (the base goal's do nothing)
pub const EE_UNITS_GOAL_ADD_CREATED_UNIT: i32 = 20;
pub const EE_UNITS_GOAL_ABANDON: i32 = 21;
// the classes' own: creation (the goal made by `new EEUGRust(kind, arg)`) and accessors
/// a patrol: `a` the group (0: a new empty one), `b` the point
pub const EE_UNITS_GOAL_NEW_PATROL: i32 = 30;
pub const EE_UNITS_GOAL_PATROL_TARGET: i32 = 31;
pub const EE_UNITS_GOAL_PATROL_GROUP: i32 = 32;
pub const EE_UNITS_GOAL_PATROL_SET_GROUP: i32 = 33;
pub const EE_UNITS_GOAL_PATROL_NEW_EMPTY: i32 = 34;
/// a cast: `a` the source, `b` the target, `io.i` the tile x, y and the technology
pub const EE_UNITS_GOAL_NEW_CALAMITY: i32 = 40;
/// `io.i`: the technology, the tile x, y; the target unit (the result)
pub const EE_UNITS_GOAL_CALAMITY_FIELDS: i32 = 41;
/// `io.f`: where the calamity goes
pub const EE_UNITS_GOAL_CALAMITY_TARGET_LOCATION: i32 = 42;
/// the load's empty cast
pub const EE_UNITS_GOAL_CALAMITY_NEW_EMPTY: i32 = 43;
pub const EE_UNITS_GOAL_NEW_EXPLORE: i32 = 50;
/// `io.i`: the tile x, y (out; in for the set)
pub const EE_UNITS_GOAL_EXPLORE_TILE: i32 = 51;
pub const EE_UNITS_GOAL_EXPLORE_SET_TILE: i32 = 52;
/// an unload: `a` the transport, `io.i` the tile
pub const EE_UNITS_GOAL_NEW_UNLOAD: i32 = 60;
pub const EE_UNITS_GOAL_UNLOAD_NEW_EMPTY: i32 = 61;
pub const EE_UNITS_GOAL_UNLOAD_SET_TRANSPORT: i32 = 62;
pub const EE_UNITS_GOAL_UNLOAD_CAN_UNLOAD: i32 = 63;
/// the transport (the result), `io.i` the unload tile
pub const EE_UNITS_GOAL_UNLOAD_FIELDS: i32 = 64;
/// `io.i`: a new unload tile, the unload tiles found for it
pub const EE_UNITS_GOAL_UNLOAD_SET_DESTINATION: i32 = 65;
/// the transport dropped without its release
pub const EE_UNITS_GOAL_UNLOAD_FORGET_TRANSPORT: i32 = 66;
/// a load goal of the kind: `a` the container, `io.list` the units (already sorted by id, no duplicates)
pub const EE_UNITS_GOAL_NEW_LOAD: i32 = 70;
pub const EE_UNITS_GOAL_LOAD_NEW_EMPTY: i32 = 71;
/// `a`: a unit to load (referenced, unless listed)
pub const EE_UNITS_GOAL_LOAD_ADD_UNIT: i32 = 72;
/// `a`: whether the unit is listed
pub const EE_UNITS_GOAL_LOAD_HAS_UNIT: i32 = 73;
pub const EE_UNITS_GOAL_LOAD_UNIT_COUNT: i32 = 74;
/// `a`: the index; the unit
pub const EE_UNITS_GOAL_LOAD_UNIT_AT: i32 = 75;
/// the container (the result), `io.i`: the container and unit tiles, the garrison's valid flag, the unit count
pub const EE_UNITS_GOAL_LOAD_FIELDS: i32 = 76;

// the round-19 operations (from 300: the combat goals' own take 200-299, their host's from 1000)
/// `a`: the unit; `Work` (the base goal's does nothing)
pub const EE_UNITS_GOAL_WORK: i32 = 300;
/// `a`: the unit; `PathTaken` (the base goal's does nothing)
pub const EE_UNITS_GOAL_PATH_TAKEN: i32 = 301;
/// a build/repair goal: `a` the player, `b` the building
pub const EE_UNITS_GOAL_NEW_BUILD: i32 = 310;
pub const EE_UNITS_GOAL_BUILD_NEW_EMPTY: i32 = 311;
/// the building (the result), `io.i`: its type, technology, tech tree node and class
pub const EE_UNITS_GOAL_BUILD_FIELDS: i32 = 312;
/// `IsBuildSiteTaken`
pub const EE_UNITS_GOAL_BUILD_SITE_TAKEN: i32 = 313;
/// a gather goal: `a` the resource, `b` the storage
pub const EE_UNITS_GOAL_NEW_GATHER: i32 = 320;
pub const EE_UNITS_GOAL_GATHER_NEW_EMPTY: i32 = 321;
/// the resource (the result), `io.i`: the storage, the gathering and waiting flags; `io.f` the destination
pub const EE_UNITS_GOAL_GATHER_FIELDS: i32 = 322;
/// `a`: the new resource, storage (`SetResource`, `SetStorage`)
pub const EE_UNITS_GOAL_GATHER_SET_RESOURCE: i32 = 323;
pub const EE_UNITS_GOAL_GATHER_SET_STORAGE: i32 = 324;
/// `a`: the unit; `FindGatherSpot`
pub const EE_UNITS_GOAL_GATHER_FIND_SPOT: i32 = 325;
// the round-21 operations (from 480)
/// a location goal: `io.f` the location and yaw, `io.i` the forced-move, facing, auto-waypoint flags and the group
/// path state (no group movement)
pub const EE_UNITS_GOAL_NEW_LOCATION: i32 = 480;
/// `a`: the unit; `FaceYaw` (0 or 1)
pub const EE_UNITS_GOAL_FACE_YAW: i32 = 481;
/// `a`: the unit; `FindUnfinishedFarm` (any kind; world.rs): the settlement or 0
pub const EE_UNITS_GOAL_UNFINISHED_FARM: i32 = 482;

/// `kGoalUnloadTransport`, `kGoalPatrol`, `kGoalExplore`, `kGoalCastCalamity`
pub const GOAL_UNLOAD_TRANSPORT: u8 = 8;
pub const GOAL_PATROL: u8 = 9;
pub const GOAL_EXPLORE: u8 = 10;
pub const GOAL_CAST_CALAMITY: u8 = 11;

/// One body of a Rust goal: `op` (`EE_UNITS_GOAL_*`) on the goal object `goal` of kind `kind` (`a`, `b`, `io` as
/// the operation takes them); its result (a handle, a status, a checksum or a flag; 0 otherwise).
///
/// # Safety
/// `host` points to a valid table for the call, `io` to a valid block.
pub unsafe fn ee_units_rust_goal(
    op: i32,
    kind: u8,
    goal: u64,
    a: u64,
    b: u64,
    io: *mut EeUnitsGoalIo,
    host: *const EeUnitsGoalHost,
) -> i64 {
    // the base goal's fields are Rust's (goal_obj.rs): every table is wrapped once in their operations
    let wrapped;
    // SAFETY: the caller's contract: `host` and `io` are valid for the call
    unsafe {
        let (host_ptr, table) = {
            let base_op = [(*host).op, crate::units::goal_obj::base_host_op][1];
            if std::ptr::fn_addr_eq((*host).op, base_op) {
                (host, &*host)
            } else {
                wrapped = EeUnitsGoalHost { context: host.cast_mut().cast(), op: crate::units::goal_obj::base_host_op };
                (std::ptr::from_ref(&wrapped), &wrapped)
            }
        };
        // the base goal's record first (EEUnitGoal's Save and Load; not the heal goal's), for every kind
        if (op == EE_UNITS_GOAL_LOAD || op == EE_UNITS_GOAL_SAVE) && kind != GOAL_HEAL_UNIT {
            let result = OpHost(table).base_record(op, goal, a, b);
            if result != 0 {
                return i64::from(result);
            }
        }
        if op == EE_UNITS_GOAL_UNFINISHED_FARM {
            return crate::units::world::unfinished_farm(&mut OpHost(table), a) as i64;
        }
        if !matches!(
            kind,
            GOAL_LOCATION
                | GOAL_PATROL
                | GOAL_CAST_CALAMITY
                | GOAL_EXPLORE
                | GOAL_UNLOAD_TRANSPORT
                | GOAL_LOAD_TRANSPORT
                | GOAL_LOAD_GARRISON
                | GOAL_BUILD_REPAIR
                | GOAL_GATHER
        ) {
            // another crate's kinds (the combat lane's attack goals: ee_combat), through the same host
            let other = *OTHER_KINDS.lock().unwrap_or_else(|e| e.into_inner());
            return other.map_or(0, |f| f(op, kind, goal, a, b, io.cast(), host_ptr.cast()));
        }
        let io = &mut *io;
        let mut h = OpHost(table);
        // the base goal's answers for the classes that keep them
        if kind != GOAL_UNLOAD_TRANSPORT
            && kind != GOAL_LOAD_TRANSPORT
            && kind != GOAL_LOAD_GARRISON
            && kind != GOAL_BUILD_REPAIR
            && kind != GOAL_GATHER
        {
            match op {
                EE_UNITS_GOAL_MAX_PATH_ATTEMPTS => return 3,
                EE_UNITS_GOAL_SUITS => return 1,
                _ => {}
            }
        }
        match kind {
            GOAL_LOCATION => crate::units::location::body(op, goal, a, b, io, &mut h),
            GOAL_PATROL => crate::units::patrol::body(op, goal, a, b, io, &mut h),
            GOAL_CAST_CALAMITY => crate::units::calamity::body(op, goal, a, b, io, &mut h),
            GOAL_EXPLORE => crate::units::explore::body(op, goal, a, b, io, &mut h),
            GOAL_UNLOAD_TRANSPORT => crate::units::unload::body(op, goal, a, b, io, &mut h),
            GOAL_LOAD_TRANSPORT | GOAL_LOAD_GARRISON => crate::units::load::body(op, kind, goal, a, b, io, &mut h),
            GOAL_BUILD_REPAIR => crate::units::build::body(op, goal, a, b, io, &mut h),
            GOAL_GATHER => crate::units::gather::body(op, goal, a, b, io, &mut h),
            _ => 0,
        }
    }
}

/// The bodies of the goal kinds other crates own: `f(op, kind, goal, a, b, io, host)` with the `EeUnitsGoalIo` and
/// `EeUnitsGoalHost` pointers (ee_combat's goal_objects.rs mirrors their layout). ee_rust registers them at start-up
/// (ee_units cannot depend on ee_combat, whose bridges are ee_rust's).
#[allow(clippy::type_complexity)]
static OTHER_KINDS: std::sync::Mutex<Option<unsafe fn(i32, u8, u64, u64, u64, *mut c_void, *const c_void) -> i64>> =
    std::sync::Mutex::new(None);

/// Registers the other crates' goal bodies (see `OTHER_KINDS`).
pub fn register_other_goal_kinds(f: unsafe fn(i32, u8, u64, u64, u64, *mut c_void, *const c_void) -> i64) {
    *OTHER_KINDS.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
}

/// `%08lx` of an `unsigned long`
pub fn hex8(value: u32) -> String {
    format!("{value:08x}")
}

impl crate::units::gather_world::GatherWorldHost for OpHost<'_> {
    fn start_only(&mut self, unit: u64, action: i64) {
        self.op_ints(EE_UNITS_GOAL_HOST_START_ACTION, unit, 0, &[action, 1]);
    }
    fn farm_drop_sites(&mut self, farm: u64) -> (bool, Vec<u64>) {
        crate::units::uu_direct::farm_drop_sites(farm)
    }
    fn find_free_farm(&mut self, unit: u64, ring: &mut i32) -> u64 {
        crate::units::uu_direct::find_free_farm(unit, true, ring)
    }
    #[allow(clippy::too_many_arguments)]
    fn resource_of_kind(
        &mut self,
        unit: u64,
        center: u64,
        resource: u64,
        range: i32,
        kind: i32,
        taken: &[u64],
        farms: bool,
    ) -> u64 {
        let mut io = EeUnitsGoalIo { list: taken.as_ptr(), list_len: taken.len(), ..Default::default() };
        io.i[0] = i64::from(range);
        io.i[1] = i64::from(kind);
        io.i[2] = i64::from(farms);
        io.i[3] = resource as i64;
        self.call(EE_UNITS_GOAL_HOST_RESOURCE_OF_KIND, unit, center, &mut io) as u64
    }
    fn resource_class(&mut self, class: u64) -> (bool, i32) {
        read_class(class, |c| (c.tree(), c.unit_class().fields.mAnimalID))
    }
    fn mining_limit(&mut self, player: u64) -> i32 {
        read_player(player, |p| p.player().fields.mMiningLimit)
    }
    fn users_of(&mut self, resource: u64) -> u32 {
        crate::units::uu_direct::with_game(|g| g.resource_users(resource)) as u32
    }
    fn shuffle_units(&mut self, units: &mut [u64]) {
        crate::units::uu_direct::ai_random_shuffle(units, |lo, hi| {
            crate::units::uu_direct::with_game(|g| g.random_long(lo, hi))
        });
    }
    fn squared_distance_to_unit(&mut self, complex: u64, other: u64) -> f32 {
        crate::units::unit_geom::distance_squared_to_unit_of(complex, other)
    }
    fn resource_spots(&mut self, resource: u64) -> Vec<(i32, i32)> {
        crate::units::uu_direct::resource_spots(resource).into_iter().map(|t| (t[0], t[1])).collect()
    }
    fn place_on_tile(&mut self, unit: u64, class: u64, x: i32, y: i32) -> bool {
        let mut p = [0.0f32; 3];
        crate::units::uu_direct::place_on_tile(unit, class, x, y, 1, x, y, 1, &mut p)
    }
    fn side_tiles(&mut self, x: i32, y: i32, size: i32) -> Vec<(i32, i32)> {
        crate::units::uu_direct::square_ring(x, y, size, size, true).into_iter().map(|t| (t[0], t[1])).collect()
    }
    fn corner_tiles(&mut self, x: i32, y: i32, size: i32) -> Vec<(i32, i32)> {
        crate::units::uu_direct::ring_corners(0, x, y, size, size, true).into_iter().map(|t| (t[0], t[1])).collect()
    }
    fn map_tile_units(&mut self, x: i32, y: i32) -> Option<Vec<u64>> {
        let tile = crate::units::uu_direct::map_tile(x, y);
        if tile == 0 {
            return None;
        }
        read_tile(tile, |v| Some(v.units().map(|u| u.map_or(0, |u| u.handle())).collect()))
    }
    fn passable_by(&mut self, unit: u64, by: u64) -> bool {
        crate::units::uu_direct::with_game(|g| g.passable_by(unit, by))
    }
}
