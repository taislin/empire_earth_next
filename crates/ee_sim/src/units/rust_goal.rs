//! Goal behavior shared by movement, gathering, building and combat.
//! Goal records live in the simulation arena. Only services that depend on
//! game-side state cross the synchronous [`GoalService`] boundary.

// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the views' casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_body::{EditTarget, UnitEdit};
use crate::units::{
    goal_obj::{self, GoalFile},
    goals,
};
use std::ffi::c_void;

use crate::units::build::{BuildHost, WorkSite, GOAL_BUILD_REPAIR};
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
    /// Explicit world owner for goal arena reads and mutations when running against a scoped `GameWorld`.
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        None
    }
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

/// Shared scalar and collection results from goal requests.
#[derive(Default)]
pub struct EeUnitsGoalIo {
    pub i: [i64; 8],
    pub f: [f32; 8],

    /// Tiles collected by `GoalOp::SurroundingTiles`.
    pub tiles: Vec<(i32, i32)>,
    /// Handles (units) handed with the operation: the load goals' units.
    pub list: Vec<u64>,
}

/// Load/save file, debug string and per-command out-of-sync dump buffer.
/// The callback borrows this context only for the duration of the command.
#[derive(Debug, Default)]
pub struct EeUnitsGoalContext {
    pub file: *mut c_void,
    pub text: *mut c_void,
    pub dump: std::cell::RefCell<String>,
}

/// Only work requiring the game's UI, renderer or live application records
/// crosses this boundary. Borrowed text must be consumed synchronously.
#[derive(Debug)]
pub enum GoalService<'a> {
    AppendText { buffer: usize, text: &'a str },
    AppendClassName { buffer: usize, unit: u64 },
    ReplaceUnit { unit: u64, class: u64 },
    FinishBuilding { building: u64 },
    RefreshGroup,
    WonderChat { unit: u64, building: u64 },
    VerifyTarget { attacker: u64, target: u64 },
}

pub struct EeUnitsGoalHost {
    pub context: EeUnitsGoalContext,
    pub op: fn(GoalService<'_>) -> i64,
}

impl EeUnitsGoalHost {
    pub(crate) fn append(&self, text: &str) {
        if self.context.text.is_null() {
            self.context.dump.borrow_mut().push_str(text);
        } else {
            (self.op)(GoalService::AppendText { buffer: self.context.text as usize, text });
        }
    }
}

/// Shared goal requests. Combat and movement use the same Rust type without
/// reserving numeric ranges or duplicating the common operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GoalOp {
    Reference,
    Dereference,
    /// `i[0]`: the action, `i[1]` 1: without the class's `ActionChanged`
    StartAction,
    FindUnit,
    TellGroup,
    DropPath,
    NewPatrolGroup,
    GroupNext,
    GroupPrevious,
    GroupCount,
    GroupId,
    GroupNearest,
    PlayerGroup,
    GroupPoints,
    GroupPoint,
    CalamityClass,
    CalamityPlace,
    CreateCalamity,
    ResetSavedGroup,
    CanCastAt,
    FacesTarget,
    FacesPoint,
    UnitInSet,
    ContactRange,
    PathAreaBounds,
    TileScreen,
    CellTaken,
    ContinentPoint,
    NoticeForeign,
    CanUnloadAt,
    /// `i[0..8]`: the destination, unload, first cargo and found tiles in and out
    FindUnloadTiles,
    /// `i[0..6]`: the unload, first cargo and destination tiles in and out
    CanUnloadNear,
    FireCargo,
    UnloadAt,
    /// `i[0]`: the space sound
    UnloadSound,
    CanLoad,
    /// `f[0..3]`: the location, `f[3..6]` the result in and out
    Boarding,
    /// `list`: the units, `i[4]` the base class's rule; `i[0..4]` the tiles in and out
    Rendezvous,
    /// `i[0]`: the technology; out: the node, the class, available
    GarrisonUpgrade,
    QueuedGoalKind,
    ClearGoals,
    Deposit,
    GarrisonUnit,
    LoadCargo,
    HasCargo,
    /// `i[0]`: the sound
    PlaySound,
    ReplaceClass,
    /// `a`: the unit, `sink`: an `EeUnitsBuildUnit` it fills (zeros for no unit; `b` 1: only the class, player, tile and
    /// complex unit)
    BuildUnit,
    TechNode,
    NodeInfo,
    InWorkReach,
    SurroundingTiles,
    CompleteBuilding,
    PlayEffect,
    FillParts,
    CancelFoundation,
    GateSidePart,
    BuildEvent,
    FaceTarget,
    OtherGoalQueued,
    NearestSite,
    CanProduce,
    CanAffordRepair,
    Pay,
    SetHitPoints,
    FoundationStarted,
    NextResource,
    FindStorage,
    StorageSearch,
    GatherSpot,
    NextTree,
    Hunt,
    SetGathered,
    LastWaypoint,
    RestoreTarget {
        complex: bool,
    },
    LineToUnitBlocked,
    Accessible,
    /// `a`: the unit; `mGoalQueues[0].mGoals.size()`
    GoalQueueLen,
    /// `a`: the unit; its class's `ActionChanged(unit)`
    ActionChanged,
    /// `a`: the resource, `b`: the gatherer: `TakeHit(gatherer, UMFloatToLong(its attack), 0, 1)`
    TakeHit,
    /// `a`: the resource, `b`: the gatherer: `DepleteResource(1)`, `AddResourceAmount(1)`, `SetLastResource`
    TakeOne,
    /// `a`: the tree, `b`: the gatherer: `RegrowForest`
    Regrow,
    /// `a`: the gatherer, `b`: the resource: the gathering's work timer
    WorkTimer,
    /// `a`: the gatherer: its epoch's high-tech tools; `ReleaseFireEffect()`
    HighTechTools,
    ReleaseFire,
    /// `a`: the gatherer, `b`: the resource: the mining beam (the gatherer's fire effect)
    MiningBeam,
    /// `a`: the gatherer, `b`: the centre: its class's `FindResourceOfKind(a, b, i[3], i[0], i[1], &list, i[2])`
    ResourceOfKind,
    /// `a->StartAction(i[0])`
    BeginAction,
    /// `EEUnitCast<EEComplexUnit>(gWorld.GetUnit(a))`
    FindComplex,
    /// `gWorld.GetUnit(a)`
    FindPlain,
    /// `a->mActiveGroup->TellGroup(a, f[0..3])`
    NotifyGroup,
    /// `a->mPlayer->mTechnologies->Get(i[0])`
    #[cfg(test)]
    PlayerTech,
    /// node `a`'s `mData->mCalamity`
    #[cfg(test)]
    NodeCalamity,
    /// `EECalamityManager::GetInstance()->GetCalamityClass(i[0])`
    #[cfg(test)]
    CalamityClassOf,
    /// `a->mPlayer->GetPlayerID()`
    UnitPlayerId,
    /// `CreateUnitCalamity(i[0], i[1], i[2], i[3])`
    CreateUnitCalamity,
    /// `CreateLocationCalamity(i[0], i[1], i[2], i[3], i[4])`
    CreateLocationCalamity,
    /// `CreateGlobalCalamity(i[0], i[1], i[3])`
    CreateGlobalCalamity,
    /// `EEIsInContactRange(a, b, f[0])`
    InContactRange,
    /// `gContinentManager.GetPathAreaAt(a)`
    PathAreaAt,
    /// path area `a`'s `GetHullBounds().mTop`
    AreaTop,
    /// `.mBottom`
    AreaBottom,
    /// `.mLeft`
    AreaLeft,
    /// `.mRight`
    AreaRight,
    /// The published tile at (x,y), excluding the active map's border.
    InteriorTile,
    /// tile `b`'s `IsVisibleTo(a->mPlayer)`
    TileVisible,
    /// `a->mUnitClass->mDomains`
    ClassDomains,
    /// `gWorld.mMap->mTerrainMesh.GetIsSpaceMap()`
    SpaceMap,
    /// `a->mUnitClass->CanMoveOnTerrain(a, i[0])`
    CanMoveOnTerrain,
    /// `a->mUnitClass->mUnitType`
    ClassUnitType,
    /// `gContinentManager.GetContinentAt(a)` (as an `EEAIArea*`)
    ContinentAt,
    /// `gContinentManager.GetRandomContinent(kContinentCategoryNone, gPhysics->mRandom)` (a draw)
    RandomContinent,
    /// area `a`'s `GetRandomPoint()` into `i[0]`, `i[1]`
    AreaRandomPoint,
    /// `EEFindNearbyTarget(a)`
    FindNearbyTarget,
    /// `a->mPlayer->NoticeForeignUnit(b)`
    NoticeForeignUnit,
    /// `a`'s class is a transport (`EEUnitClassOfKind<EE_CLASS_KIND_TRANSPORT>` not NULL)
    IsTransport,
    /// the transport class's `CanUnloadAt(a, i[0], i[1])`
    TransportCanUnloadAt,
    /// `EEIsTileFree(a, i[0], i[1])`
    TileFree,
    /// the transport class's `FindUnloadTiles(a, the four tiles of `text`)`
    TransportUnloadTiles,
    /// the airplane class's `FindUnloadTiles`
    AirplaneUnloadTiles,
    /// the transport class's `CanUnloadNear(a, a->GetCargo(0), the three tiles of `text`)`
    CanUnloadAtPoint,
    /// `gSpaceUnloadSoundID`
    SpaceUnloadSound,
    /// `EESoundObject::Get(i[0])`
    #[cfg(test)]
    SoundGet,
    /// `a->mUnitClass->GetSoundParameters(a, b, &f[0], &f[1], &f[2])`
    #[cfg(test)]
    SoundParameters,
    /// sound `a`'s `Play(f[0], f[1], f[2])`
    #[cfg(test)]
    SoundPlay,
    /// sound `a`'s `Play()`
    #[cfg(test)]
    SoundPlayPlain,
    /// the transport class's `CanLoad(a, b)`
    TransportCanLoad,
    /// the transport class's `FindRendezvousTiles(&` the shared complex unit list (goal_more.rs) `, a, the two tiles of `text`)`
    FindRendezvous,
    /// `a->mPlayer->GetTechTree()->Get(i[0])`
    TechTreeGet,
    /// node `a`'s researched event's first effect's `mNewUnitClass`
    NodeNewClass,
    /// `gUnitClassTable[i[0]]`
    ClassTable,
    /// class `a`'s `GetTechnology()`
    ClassTechnology,
    /// node `a`'s `GetIsAvailable()`
    NodeAvailable,
    /// `EEReplaceUnit(a, a->mPlayer->mPlayerID, class b)`
    ReplaceUnit,
    /// node `a`'s `mData->mID`
    NodeId,
    /// node `a`'s `mData->mKind`
    NodeKind,
    /// node `a`'s `GetBuildTime()`
    NodeBuildTime,
    /// `a->mPlayer`
    UnitPlayer,
    /// player `a`'s `mTechnologies != NULL`
    PlayerHasTech,
    /// player `a`'s `mTechnologies->Research(b->mUnitClass->GetTechnology(), NULL)`
    ResearchClass,
    /// player `a`'s `CheckButtonsPreloaded(i[0])`
    CheckButtons,
    /// `a->SetBuilt(1, 1, 1)`
    SetBuilt,
    /// player `a`'s `mTechnologies->Get(i[0])->GetIsAvailable()`
    PlayerTechAvailable,
    /// `EECreateSpaceWallEnergyWall(a)`
    SpaceWall,
    /// `gWorld.GetCurrentPlayer()`
    CurrentPlayer,
    /// `a->mStats->mCreationSound`
    #[cfg(test)]
    CreationSound,
    /// `gSoundManager->Play(sound a's sample, its volume, 0, 1, false, NULL)`
    #[cfg(test)]
    PlaySample,
    /// `gUIManager->GetMainGameForm()->mRefreshGroup = true`
    RefreshGroup,
    /// `a->mNextPart`
    NextPart,
    /// `a->SetHitPoints(a->mStats->mMaxHitPoints)`
    FullHitPoints,
    /// `a->Kill(0, 0, 0)`
    Kill,
    /// `a->GetPlayer()->ScaleCost(node b's GetCost(i[0], 0x20, 1.0f))`
    ScaledCost,
    /// `a->GetPlayer()->AddResource(i[0], i[1])`
    AddResource,
    /// player `a`'s `mEvents.AddEvent(b's tile, 2, a, i[0], false)`
    AddEvent,
    /// the wonder's chat line (another player's `a` started `b`)
    WonderChat,
    /// `a->mPlayer->LoadUnitClassMedia(b->mUnitClass->GetUnitType())`
    LoadClassMedia,
    /// `a->LoadMedia(false)`
    LoadMedia,
    /// `gDataPreLoading->PostUnloadUnitClass(a's player id, a's unit type)`
    PostUnloadClass,
    /// `a->PartFinished()`
    PartFinished,
    /// `a->mPlayer->IsHuman()`
    IsHuman,
    /// `a->mPlayer->mComputerPlayer`
    ComputerPlayer,
    /// computer player `a`'s `mActiveGroup`
    CpActiveGroup,
    /// selected group `a`'s `GetNumUnits()`
    GroupNumUnits,
    /// selected group `a`'s `Clear()`
    GroupClear,
    /// the basic citizen class's `FindStorage(a, i[0] != 0)`
    CitizenFindStorage,
    /// `a->mUnitClass->FindAction(i[0])`
    FindAction,
    /// `a->SetGoal(EEUGRust::NewAttackUnit(a, b, i[0] != 0, false), 1, 0)`
    SetAttackGoal,
    /// `a->DepleteResource(1)`
    DepleteOne,
    /// Credit one unit to the gatherer and replace its last resource.
    CreditGatherer,
    /// `a->SetWorkTimer(i[0])`
    SetWorkTimer,
    /// container `b`'s transport class's `FindBoardingLocation(a, b, GE3DPoint(f[0..3]), ` the point at `f[3..6])`
    /// (800 and 801, the shared point's store and read, are gone: the points travel in `f`, round 14)
    BoardingFind,
    /// `a->mUnitClass->FindNextResource(a, b, i[0], &` the unit list `)`
    SelectNextResource,
    /// `a->mUnitClass->FindResourceOfKind(a, b, unit i[3], i[0], i[1], &` the unit list `, i[2] != 0)`
    LookupResourceOfKind,
    /// Append this unit's surrounding tiles to the caller's tile list.
    SurroundingFill,
    /// Assign the caller's handle `b` to `a->mFireEffect`.
    SetFireEffect,
}
/// The base goal's action, flags, ID, times and number of attempted paths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoalBase {
    pub action: u32,
    pub b1c: bool,
    pub id: u32,
    pub b1d: bool,
    pub start_time: u32,
    pub creation_time: u32,
    pub path_attempts: i32,
}

/// `kGoalHealUnit`: its Save and Load write and read no base record (`EEUGHealUnit`'s own)
pub const GOAL_HEAL_UNIT: u8 = 15;

/// `EEUnitGoal::Load` (0x23c6d1): the action, then by version the flags, the id (0 before minor 100 or after a
/// failed read), the start and creation times and the path attempts. Return the first read error. Every read gets the field's value in and
/// takes what the file left in it.
pub fn base_load<H: GoalHost + ?Sized>(h: &mut H, major: u32, minor: u32, f: &mut GoalBase) -> i32 {
    let has_attempts = crate::save_versions::EESaveHasGoalPathAttempts(major, minor);
    if !has_attempts {
        f.path_attempts = 0;
    }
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
        if result == 0 && has_attempts {
            result = h.read_i32(&mut f.path_attempts);
        }
    }
    result
}

/// `EEUnitGoal::Save` (0x23c7bd): the action, flags, id, both times and versioned path attempt count.
pub fn base_save<H: GoalHost + ?Sized>(h: &mut H, major: u32, minor: u32, f: &GoalBase) -> i32 {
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
    if result == 0 && crate::save_versions::EESaveHasGoalPathAttempts(major, minor) {
        result = h.write_i32(f.path_attempts);
    }
    result
}

/// Retain fixed-size fields or an immutable manifest. An order never
/// copies passenger lists or the sparse set of rejected destinations.
#[derive(Default)]
pub(super) enum BodySnapshot {
    #[default]
    Other,
    Heal([u32; 3]),
    Explore(crate::units::explore::Explore),
    Load(std::sync::Arc<crate::units::load::Load>),
    Unload(crate::units::unload::Unload),
    Build(crate::units::build::Build),
    Calamity(crate::units::calamity::Cast),
    Gather(crate::units::gather::Gather),
    Patrol(crate::units::patrol::Patrol),
    Location(crate::units::location::EeUnitsLocationGoal),
}

impl BodySnapshot {
    #[inline]
    pub(super) fn from_state(state: &crate::world::GoalKind) -> Self {
        use crate::world::GoalKind;
        match state {
            GoalKind::Build(b) => Self::Build(*b),
            GoalKind::Calamity(c) => Self::Calamity(*c),
            GoalKind::Gather(g) => Self::Gather(*g),
            GoalKind::Patrol(p) => Self::Patrol(*p),
            GoalKind::Location(l) => Self::Location(*l),
            GoalKind::Heal(h) => Self::Heal(h.location),
            GoalKind::Explore(e) => Self::Explore(e.clone()),
            GoalKind::Load(l) => Self::Load(l.clone()),
            GoalKind::Unload(u) => Self::Unload(*u),
            _ => Self::Other,
        }
    }
}

/// Only owned data and reference changes may survive a goal edit.
/// A reference callback may reenter and change the same goal.
pub(super) enum GoalEffect {
    Done,
    Restored(BodySnapshot),
    Detached(crate::world::GoalKind),
    Destroy(u8),
    Reference(u64),
    Release(u64),
    ReleaseAll(Vec<u64>),
}

/// Loading the six serialized fields must preserve the runtime active flag.
/// Gathering changes only that flag.
pub(super) enum GoalUpdate {
    Restore(GoalBase),
    /// Remove only the body, leaving the arena slot to its owner.
    Detach,
    /// Start retirement and return any pending callbacks.
    Delete,
    /// Finish retirement by generation, after any callbacks.
    FreeSlot,
    Path(crate::units::location::PathEdit),
    Gather(crate::units::gather::Edit),
    Manifest(crate::units::load::Edit),
    Unload(crate::units::unload::Unload),
    Build(crate::units::build::Build),
    Calamity(crate::units::calamity::Cast),
    Patrol(crate::units::patrol::Patrol),
    Active(bool),
    Attempts {
        value: i32,
        explicit_host: bool,
    },
    Explore {
        state: crate::units::explore::Explore,
        reset_attempts: bool,
    },
    ExploreTile(crate::astar::continent_grid::EePoint),
}

impl GoalUpdate {
    pub(super) fn apply(self, goal: u64) -> GoalEffect {
        use goal_obj::GoalMutation;
        (goal, self).commit().1
    }
    pub(super) fn apply_for(self, owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) -> GoalEffect {
        use goal_obj::GoalMutation;
        (goal, self).commit_for(owner).1
    }
    pub(super) fn apply_in(self, goals: &mut crate::world::goal::Goals, goal: u64) -> GoalEffect {
        use crate::world::GoalKind;
        match self {
            Self::Detach => return goals.take_kind_state(goal).map_or(GoalEffect::Done, GoalEffect::Detached),
            Self::Delete => return goal_obj::retire_in(goals, goal),
            Self::FreeSlot => {
                goals.remove_raw(goal);
            }
            Self::Path(edit) => edit.apply_in(goals, goal),
            Self::Gather(edit) => edit.apply_in(goals, goal),
            Self::Manifest(edit) => return edit.apply_in(goals, goal),
            Self::Unload(state) => goals.set_kind_state(goal, GoalKind::Unload(state)),
            Self::Build(state) => goals.set_kind_state(goal, GoalKind::Build(state)),
            Self::Calamity(state) => goals.set_kind_state(goal, GoalKind::Calamity(state)),
            Self::Patrol(state) => goals.set_kind_state(goal, GoalKind::Patrol(state)),
            Self::Attempts { value, explicit_host } => {
                let bound = explicit_host || goals.service.is_some();
                goal_obj::update_attempts(goals, goal, value, None, bound);
            }
            Self::Explore { state, reset_attempts } => {
                goals.set_kind_state(goal, crate::world::GoalKind::Explore(state));
                if reset_attempts {
                    goal_obj::update_attempts(goals, goal, 0, None, true);
                }
            }
            Self::ExploreTile(tile) => crate::units::explore::set_tile_in(goals, goal, tile),
            Self::Active(active) => {
                if let Some(g) = goals.get_raw_mut(goal) {
                    g.is_active = active
                }
            }
            Self::Restore(f) => {
                let Some(g) = goals.get_raw_mut(goal) else { return GoalEffect::Restored(BodySnapshot::Other) };
                g.action = f.action;
                g.b1c = f.b1c;
                g.id = f.id;
                g.b1d = f.b1d;
                g.start_time = f.start_time;
                g.creation_time = f.creation_time;
                g.path_attempts = f.path_attempts;
                return GoalEffect::Restored(BodySnapshot::from_state(&g.state));
            }
        }
        GoalEffect::Done
    }
}

impl From<goal_obj::GoalBaseSnapshot> for GoalBase {
    fn from(g: goal_obj::GoalBaseSnapshot) -> Self {
        GoalBase {
            action: g.action,
            b1c: g.b1c,
            id: g.id,
            b1d: g.b1d,
            start_time: g.start_time,
            creation_time: g.creation_time,
            path_attempts: g.path_attempts,
        }
    }
}
impl OpHost<'_> {
    pub(super) fn base_fields(&self, goal: u64) -> GoalBase {
        let snap = match self.owner {
            Some(owner) => owner.inspect(|w| goal_obj::goal_base_in(w, goal)),
            None => goal_obj::goal_base(goal),
        };
        snap.map(GoalBase::from).unwrap_or_default()
    }
}

/// A unit's fields the build/repair goal reads (`GoalOp::BuildUnit`; the complex unit's own only for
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

/// Runs `f` on a live `PlayerView` (returns default when `player == 0`).
fn read_player<R: Default>(player: u64, f: impl FnOnce(crate::world::PlayerView<'_>) -> R) -> R {
    crate::units::rec::with_player(player, f).unwrap_or_default()
}

fn read_player_for<R: Default>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    player: u64,
    f: impl FnOnce(crate::world::PlayerView<'_>) -> R,
) -> R {
    match owner {
        Some(owner) => {
            owner.inspect(|w| crate::world::PlayerView::from_world_handle(w, player).map(f)).unwrap_or_default()
        }
        None => read_player(player, f),
    }
}

fn read_class<R: Default>(class: u64, f: impl FnOnce(crate::world::view::ClassView<'_>) -> R) -> R {
    crate::units::rec::with_class(class, f).unwrap_or_default()
}

fn read_class_for<R: Default>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    class: u64,
    f: impl FnOnce(crate::world::view::ClassView<'_>) -> R,
) -> R {
    match owner {
        Some(owner) => {
            owner.inspect(|w| crate::world::view::ClassView::from_world_handle(w, class).map(f)).unwrap_or_default()
        }
        None => read_class(class, f),
    }
}

/// Resolve linked fields under the same borrow as the unit. No host calls or
/// independent arena lookups may run inside the read.
fn read_unit<R>(unit: u64, f: impl FnOnce(&crate::World, &crate::world::UnitView<'_>) -> R) -> R {
    super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
        let view = target.view().expect("a unit handle");
        f(target.world, &view)
    })
}

fn read_unit_for<R>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    f: impl FnOnce(&crate::World, &crate::world::UnitView<'_>) -> R,
) -> R {
    match owner {
        Some(owner) => owner.inspect(|world| {
            let view = crate::world::UnitView::from_world_handle(world, unit).expect("a unit handle");
            f(world, &view)
        }),
        None => read_unit(unit, f),
    }
}

fn same_player_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64, other: u64) -> bool {
    read_unit_for(owner, unit, |world, u| {
        let other = crate::world::UnitView::from_world_handle(world, other).expect("a unit handle");
        u.player_in(world).map(|p| p.handle()) == other.player_in(world).map(|p| p.handle())
    })
}

/// The unit's class's kinds: 1 a transport, 2 an airplane (`EEUnitClassOfKind`, by its category)
fn transport_kind_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) -> i64 {
    use crate::units::kinds::{class_kinds_of, EE_CLASS_KIND_AIRPLANE, EE_CLASS_KIND_TRANSPORT};
    let category = read_unit_for(owner, unit, |world, u| u.class_in(world).map_or(u64::MAX, |c| c.category()));
    let kinds = u32::try_from(category).map_or(0, class_kinds_of);
    i64::from(kinds & EE_CLASS_KIND_TRANSPORT != 0) | i64::from(kinds & EE_CLASS_KIND_AIRPLANE != 0) << 1
}

/// `inUnit->mPlayer->IsHuman()` (a virtual: the unit utilities' host)
fn player_human_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, unit: u64) -> bool {
    if let Some(owner) = owner {
        return read_unit_for(Some(owner), unit, |world, u| {
            u.player_in(world)
                .is_some_and(|p| world.player_by_handle(p.handle()).is_some_and(crate::world::Player::is_human))
        });
    }
    let player = read_unit(unit, |world, u| u.player_in(world).map_or(0, |p| p.handle()));
    crate::units::uu_direct::with_game(|g| g.is_human(player))
}

/// The squared 2D distance of the complex unit's location to a point, x first (`DistanceSquared2D`)
fn distance_squared_2d(u: &crate::world::UnitView, x: f32, y: f32) -> f32 {
    let l = u.location();
    (l[0] - x) * (l[0] - x) + (l[1] - y) * (l[1] - y)
}

/// The class's `mInnerCollisionSphere`
fn inner_sphere(world: &crate::World, u: &crate::world::UnitView) -> f32 {
    u.class_in(world).map_or(0.0, |c| c.unit_class().fields.mInnerCollisionSphere)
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

/// The build/repair and gather goals' reads of a unit (`GoalOp::BuildUnit`, once a C++ record fill) over
/// the views; `basic`: RepairPointers' (the unit's other pointers are still saved ids: the class, player and tile
/// only).
fn build_unit_fields_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    basic: bool,
) -> EeUnitsBuildUnit {
    read_unit_for(owner, unit, |world, u| build_unit_in(world, u, basic))
}

fn first_part<'a>(
    world: &'a crate::World,
    mut first: Option<crate::world::UnitView<'a>>,
) -> Option<crate::world::UnitView<'a>> {
    while let Some(p) = first.and_then(|v| crate::world::UnitView::from_world_id(world, v.previous_part_id()?)) {
        first = Some(p);
    }
    first
}

fn work_site_in(world: &crate::World, target: &crate::world::UnitView) -> WorkSite {
    let Some(complex) = target.complex_unit_in(world) else {
        return WorkSite::default();
    };
    let outer = first_part(world, complex.complex_unit_in(world)).unwrap_or(complex);
    let max_hit_points = outer.stats().map_or(0, |stats| stats.upgrade().fields.mMaxHitPoints as i32);
    let can_work = (outer.hit_points() as i32) < max_hit_points
        && !crate::world::WorldView::from_world(world).is_some_and(|view| view.in_cinematic());
    WorkSite { outer: outer.handle(), max_hit_points, can_work }
}

fn build_unit_in(world: &crate::World, u: &crate::world::UnitView, basic: bool) -> EeUnitsBuildUnit {
    let mut f = EeUnitsBuildUnit::default();
    let class = u.class_in(world);
    let player = u.player_in(world);
    f.complex = u.complex_unit_handle_in(world);
    f.unit_class = class.map_or(0, |c| c.handle());
    f.player = player.map_or(0, |p| p.handle());
    if let Some(c) = class {
        f.unit_type = c.unit_type() as i32;
        f.tile_size = c.tile_size() as i32;
        f.category = c.category() as i32;
        f.table_technology = world
            .unit_classes()
            .handle_at(c.unit_type() as usize)
            .and_then(|handle| crate::world::ClassView::from_world_handle(world, handle))
            .map_or(TECH_NONE, |t| t.technology() as i32);
    }
    let (x, y) = u.tile_xy();
    f.tile_x = x as i32;
    f.tile_y = y as i32;
    if basic {
        return f;
    }
    let complex = u.complex_unit_in(world);
    f.first = first_part(world, complex).map_or(0, |v| v.handle());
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
    f.tile = u.tile_in(world).is_some();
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
        f.human = world.player_by_handle(p.handle()).is_some_and(crate::world::Player::is_human);
        f.instant_build = p.player().fields.mInstantBuild;
        f.computer = p.has_computer_player();
    }
    if u.is_complex() {
        let c = u.complex_fields();
        f.foundation = c.mIsFoundation;
        f.animation = c.mAnimation as i32;
        f.next = world.units().handle_of_opt(u.next_part_id());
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
    f.moving = complex.and_then(|c| c.stats()).is_some_and(|s| s.upgrade().fields.mMaxVelocity > 0.0);
    f
}

/// `EEComplexUnit::GetLineOfSight()`: the stats' line of sight and the unit's own.
fn unit_line_of_sight(u: &crate::world::UnitView) -> f32 {
    u.stats().map_or(0.0, |s| s.upgrade().fields.mLineOfSight) + u.sight()
}

/// `kUnitTypeLighthouseAtAlexandria` (the owns-lighthouse test)
const LIGHTHOUSE_AT_ALEXANDRIA: i32 = 0x3b;

#[cfg(not(test))]
use crate::units::patrol_group as pg;

/// Tuple wrapper exposing `.0` (`&EeUnitsGoalHost`) via `Deref` on [`OpHost`].
pub struct OpHostTable<'a>(pub &'a EeUnitsGoalHost);

/// The FFI adapter over the callback, optionally bound to an explicit [`GameWorld`].
pub struct OpHost<'a> {
    inner: OpHostTable<'a>,
    owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
}

/// Unscoped [`OpHost`] constructor preserving tuple-struct call syntax (`OpHost(table)`).
#[allow(non_snake_case)]
pub const fn OpHost(table: &EeUnitsGoalHost) -> OpHost<'_> {
    OpHost { inner: OpHostTable(table), owner: None }
}

impl<'a> std::ops::Deref for OpHost<'a> {
    type Target = OpHostTable<'a>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> OpHost<'a> {
    pub(super) const fn with_owner(
        table: &'a EeUnitsGoalHost,
        owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
    ) -> Self {
        Self { inner: OpHostTable(table), owner }
    }
}

impl OpHost<'_> {
    pub(crate) fn call(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
        self.call_in(self.owner, op, a, b, io)
    }
    pub(crate) fn call_in(
        &mut self,
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        op: GoalOp,
        a: u64,
        b: u64,
        io: &mut EeUnitsGoalIo,
    ) -> i64 {
        if let Some(v) =
            crate::units::tech_cases::goal_in(owner, crate::units::tech_cases::GoalCall { op, a, b, arg: io.i[0] })
        {
            return v;
        }
        #[cfg(not(test))]
        if let Some(v) = crate::units::goal_view::goal_view_in(owner, op, a, b, io) {
            return v;
        }
        use crate::units::goal_split::{split, GoalSplitHost, ScopedFfiSplit};
        let mut h = ScopedFfiSplit { host: self.0, owner };
        split(&mut h, op, a, b, io).unwrap_or_else(|| h.raw(op, a, b, io))
    }
    fn op(&mut self, op: GoalOp, a: u64, b: u64) -> i64 {
        let mut io = EeUnitsGoalIo::default();
        self.call(op, a, b, &mut io)
    }
    fn op_ints(&mut self, op: GoalOp, a: u64, b: u64, ints: &[i64]) -> i64 {
        let mut io = EeUnitsGoalIo::default();
        io.i[..ints.len()].copy_from_slice(ints);
        self.call(op, a, b, &mut io)
    }
    fn op_point(&mut self, op: GoalOp, a: u64, b: u64, ints: &[i64]) -> [f32; 3] {
        let mut io = EeUnitsGoalIo::default();
        io.i[..ints.len()].copy_from_slice(ints);
        self.call(op, a, b, &mut io);
        [io.f[0], io.f[1], io.f[2]]
    }
    fn op_with_point(&mut self, op: GoalOp, a: u64, b: u64, p: [f32; 3]) -> i64 {
        let mut io = EeUnitsGoalIo::default();
        io.f[..3].copy_from_slice(&p);
        self.call(op, a, b, &mut io)
    }
    fn file(&self) -> ee_base::fs::CppFile {
        ee_base::fs::CppFile(self.0.context.file)
    }
}

impl GoalHost for OpHost<'_> {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        self.owner
    }
    fn reference(&mut self, object: u64, group: bool) {
        if group {
            #[cfg(not(test))]
            match self.owner {
                Some(owner) => owner.update(|w| {
                    w.patrol_groups_mut().get_raw_mut(object).expect("live patrol group handle").retain();
                }),
                None => pg::reference(object),
            }
        } else {
            self.op(GoalOp::Reference, object, 0);
        }
    }
    fn dereference(&mut self, object: u64, group: bool) {
        if group {
            #[cfg(not(test))]
            pg::game_dereference(object);
        } else {
            self.op(GoalOp::Dereference, object, 0);
        }
    }
    fn unit_id(&mut self, unit: u64) -> u32 {
        read_unit_for(self.owner, unit, |_, u| u.id())
    }
    fn unit_tile(&mut self, unit: u64) -> (i64, i64) {
        read_unit_for(self.owner, unit, |_, u| u.tile_xy())
    }
    fn unit_valid(&mut self, unit: u64) -> bool {
        read_unit_for(self.owner, unit, |_, u| u.valid())
    }
    fn unit_command(&mut self, unit: u64) -> i64 {
        read_unit_for(self.owner, unit, |_, u| i64::from(u.command_type()))
    }
    fn reset_path_attempts(&mut self, goal: u64) {
        GoalUpdate::Attempts { value: 0, explicit_host: true }.apply_for(self.owner, goal);
    }
    fn start_action(&mut self, unit: u64, action: i64) {
        self.op_ints(GoalOp::StartAction, unit, 0, &[action]);
    }
    fn find_unit(&mut self, id: u32, complex: bool) -> u64 {
        if let Some(owner) = self.owner {
            return owner.inspect(|w| {
                let lookup =
                    if complex { crate::units::ffi::UnitLookup::Live } else { crate::units::ffi::UnitLookup::Held };
                w.unit_ids.resolve(id, lookup) as u64
            });
        }
        self.op(GoalOp::FindUnit, u64::from(id), u64::from(complex)) as u64
    }
    fn unit_position(&mut self, unit: u64) -> [f32; 3] {
        if self.owner.is_some() {
            return read_unit_for(self.owner, unit, |_, u| u.location());
        }
        crate::units::uu_direct::with_game(|g| g.position(unit))
    }
    fn tile_location(&mut self, x: i64, y: i64) -> [f32; 3] {
        if let Some(owner) = self.owner {
            return owner
                .inspect(|w| w.map().and_then(|map| map.tile_location(x as i32, y as i32)).unwrap_or([0.0; 3]));
        }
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
        self.op_with_point(GoalOp::TellGroup, unit, 0, point);
    }
    fn set_physics_action(&mut self, unit: u64, action: i64) {
        EditTarget::Direct(unit).edit(&mut super::eu_more::Game, UnitEdit::PhysicsAction(action as u32));
    }
    fn set_animation(&mut self, unit: u64, animation: i64) {
        crate::units::uu_direct::with_game(|g| g.set_animation(unit, animation as i32));
    }
    fn drop_path(&mut self, unit: u64) {
        self.op(GoalOp::DropPath, unit, 0);
    }
    fn new_goal(&mut self, kind: u8, arg: bool) -> u64 {
        goal_obj::goal_new_for(self.owner, kind, arg)
    }
    fn file_open(&mut self) -> bool {
        self.file().is_open()
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        self.file().write_u32(value)
    }
    fn write_i32(&mut self, value: i32) -> i32 {
        self.file().write_i32(value)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.file().write_bool(value)
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        self.file().read_u32(value)
    }
    fn read_i32(&mut self, value: &mut i32) -> i32 {
        self.file().read_i32(value)
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        self.file().read_bool(value)
    }
    fn append(&mut self, text: &str) {
        self.0.append(text);
    }
    fn append_class_name(&mut self, unit: u64) {
        (self.0.op)(GoalService::AppendClassName { buffer: self.0.context.text as usize, unit });
    }
}

// The patrol groups are Rust objects (patrol_group.rs): their calls are made here (the units' behaviour lane, round
// 2; they were GoalOp's GROUP_* cases), the player's group by id is the C++'s.
// SAFETY (every call): `group` is a live patrol group the goal holds; `unit` a live unit.
#[cfg(not(test))]
impl PatrolHost for OpHost<'_> {
    fn advance(&mut self, goal: u64, unit: u64) -> Option<(crate::units::patrol::Patrol, u64)> {
        read_unit_for(self.owner, unit, |world, u| crate::units::patrol::advance_in(world, goal, u))
    }
    fn group_previous(&mut self, group: u64, unit: u64) -> u64 {
        if let Some(owner) = self.owner {
            return owner.inspect(|w| {
                w.patrol_groups().get_raw(group).map_or(0, |route| route.adjacent_to(w.units(), unit, false))
            });
        }
        super::player_units::UnitQuery::Unit(unit)
            .read(|w, current| {
                w.patrol_groups().get_raw(group).map_or(0, |route| route.adjacent_to(w.units(), current, false))
            })
            .unwrap_or_default()
    }
    fn details(
        &mut self,
        goal: u64,
        info: super::patrol::RouteInfo,
    ) -> (super::patrol::Patrol, super::patrol::RouteDetails) {
        if let Some(owner) = self.owner {
            return owner.inspect(|world| info.read_in(world, goal));
        }
        use super::group_obj::GroupHost;
        super::group_host::GameGroups.inspect(|world, _| info.read_in(world, goal))
    }
    fn nearest_for(&mut self, group: u64, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |world, u| {
            let (x, y) = u.tile_xy();
            world.patrol_groups().get_raw(group).map_or(0, |route| route.closest(world.units(), [x as i32, y as i32]))
        })
    }
    fn player_group(&mut self, unit: u64, id: u32) -> u64 {
        self.op(GoalOp::PlayerGroup, unit, u64::from(id)) as u64
    }
}

/// A test binary has no patrol group objects' entry points: the host's calls.
#[cfg(test)]
impl PatrolHost for OpHost<'_> {
    fn new_group(&mut self) -> u64 {
        self.op(GoalOp::NewPatrolGroup, 0, 0) as u64
    }
    fn group_next(&mut self, group: u64, unit: u64) -> u64 {
        self.op(GoalOp::GroupNext, group, unit) as u64
    }
    fn group_previous(&mut self, group: u64, unit: u64) -> u64 {
        self.op(GoalOp::GroupPrevious, group, unit) as u64
    }
    fn group_count(&mut self, group: u64) -> u32 {
        self.op(GoalOp::GroupCount, group, 0) as u32
    }
    fn group_id(&mut self, group: u64) -> u32 {
        self.op(GoalOp::GroupId, group, 0) as u32
    }
    fn group_nearest(&mut self, group: u64, x: i64, y: i64) -> u64 {
        self.op_ints(GoalOp::GroupNearest, group, 0, &[x, y]) as u64
    }
    fn player_group(&mut self, unit: u64, id: u32) -> u64 {
        self.op(GoalOp::PlayerGroup, unit, u64::from(id)) as u64
    }
    fn group_points(&mut self, group: u64) -> u32 {
        self.op(GoalOp::GroupPoints, group, 0) as u32
    }
    fn group_point(&mut self, group: u64, index: u32) -> u64 {
        self.op(GoalOp::GroupPoint, group, u64::from(index)) as u64
    }
}

impl CalamityHost for OpHost<'_> {
    fn calamity_class(&mut self, unit: u64, technology: i32) -> Option<crate::units::calamity::CastClass> {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = i64::from(technology);
        let handle = self.call(GoalOp::CalamityClass, unit, 0, &mut io) as u64;
        (handle != 0).then_some(crate::units::calamity::CastClass {
            handle,
            index: io.i[0],
            calamity: io.i[0],
            target: io.i[1],
            cost: io.i[2] as i32,
            range: io.i[3] as i32,
            volcano_unit: (io.i[4] != 0).then_some(io.i[5] as i32),
        })
    }
    fn place_volcano(&mut self, unit_class: i32, unit: u64, x: i32, y: i32) {
        self.op_ints(GoalOp::CalamityPlace, 0, unit, &[i64::from(x), i64::from(y), i64::from(unit_class)]);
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
            GoalOp::CreateCalamity,
            source,
            target,
            &[kind, calamity, i64::from(tile.0), i64::from(tile.1), unit as i64],
        ) != 0
    }
    fn reset_saved_group(&mut self, unit: u64) {
        self.op(GoalOp::ResetSavedGroup, unit, 0);
    }
    fn spend_power(&mut self, unit: u64, cost: i32) {
        EditTarget::Direct(unit).edit(&mut super::eu_more::Game, UnitEdit::SpendFaith(cost));
    }
    fn can_cast_at(&mut self, class: u64, unit: u64, x: i32, y: i32) -> bool {
        self.op_ints(GoalOp::CanCastAt, class, unit, &[i64::from(x), i64::from(y)]) != 0
    }
    fn faces_target(&mut self, unit: u64, target: u64) -> bool {
        self.op(GoalOp::FacesTarget, unit, target) != 0
    }
    fn faces_point(&mut self, unit: u64, point: [f32; 3]) -> bool {
        self.op_with_point(GoalOp::FacesPoint, unit, 0, point) != 0
    }
    fn unit_in_set(&mut self, unit: u64, set: i64) -> bool {
        // gUnitSetManager.GetSet((long)set) != NULL && its Contains(the class's type) (the unit sets are Rust)
        #[cfg(not(test))]
        return read_unit_for(self.owner, unit, |world, u| {
            let kind = u.class_in(world).map_or(0, |c| c.unit_type()) as u32;
            crate::app::unit_sets::contains_in(world, set as i32 as u32 as usize, kind)
        });
        #[cfg(test)]
        {
            self.op_ints(GoalOp::UnitInSet, unit, 0, &[set]) != 0
        }
    }
    fn stats_range(&mut self, unit: u64) -> f32 {
        read_unit_for(self.owner, unit, |_, u| u.stats().expect("a unit's stats").range())
    }
    fn contact_range(&mut self, unit: u64, target: u64) -> bool {
        self.op(GoalOp::ContactRange, unit, target) != 0
    }
    fn distance_to_unit(&mut self, unit: u64, target: u64) -> f32 {
        crate::units::unit_geom::distance_squared_to_unit_of_for_owner(self.owner, unit, target)
    }
    fn unit_height(&mut self, unit: u64) -> f32 {
        read_unit_for(self.owner, unit, |_, u| u.height())
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        read_unit_for(self.owner, unit, |_, u| u.hit_points() as i32)
    }
    fn undetectable(&mut self, unit: u64, target: u64) -> bool {
        // the target cloaked, an enemy's, and not a cloak detector itself
        read_unit_for(self.owner, unit, |world, u| {
            let Some(v) = crate::world::UnitView::from_world_handle(world, target) else { return false };
            let Some(c) = v.complex_unit_in(world) else { return false };
            let (Some(mine), Some(theirs)) = (u.player_in(world), v.player_in(world)) else { return false };
            c.cloakable()
                && c.cloaked()
                && theirs.handle() != mine.handle()
                && mine.enemy(theirs.id() as usize) != 0
                && v.class_in(world).is_some_and(|k| k.unit_class().fields.mCloakRadius == 0)
        })
    }
    fn complex_unit(&mut self, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |world, u| u.complex_unit_handle_in(world))
    }
}

impl ExploreHost for OpHost<'_> {
    fn finish_search(&mut self, goal: u64, state: crate::units::explore::Explore) {
        GoalUpdate::Explore { state, reset_attempts: true }.apply_for(self.owner, goal);
    }
    fn player_human(&mut self, unit: u64) -> bool {
        player_human_for(self.owner, unit)
    }
    fn player_sees_all(&mut self, unit: u64) -> bool {
        read_unit_for(self.owner, unit, |world, u| u.player_in(world).expect("a unit's player").sees_all())
    }
    fn container(&mut self, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |world, u| world.units().handle_of_opt(u.container_id()))
    }
    fn group_units(&mut self, unit: u64) -> i64 {
        // the active group's GetNumUnits() (-1: none)
        read_unit_for(self.owner, unit, |world, u| {
            let Some(id) = u.complex_fields().mActiveGroup else { return -1 };
            world.groups().get(id).map_or(0, |group| group.units.len() as i64)
        })
    }
    fn path_area_bounds(&mut self, unit: u64) -> Option<[i32; 4]> {
        let mut io = EeUnitsGoalIo::default();
        if self.call(GoalOp::PathAreaBounds, unit, 0, &mut io) == 0 {
            return None;
        }
        Some([io.i[0] as i32, io.i[1] as i32, io.i[2] as i32, io.i[3] as i32])
    }
    fn line_of_sight(&mut self, unit: u64) -> (f32, std::sync::Arc<ee_base::random::RandomStream>) {
        read_unit_for(self.owner, unit, |world, u| (unit_line_of_sight(u), world.shared.random.clone()))
    }
    fn ring_tiles(&mut self, (x, y): (i32, i32), ring: i32, random: &ee_base::random::RandomStream) -> Vec<(i32, i32)> {
        // EEGetSquareRingTiles (noted), then EEAIRandomShuffle over the physics' draws
        let mut tiles: Vec<(i32, i32)> =
            crate::units::uu_direct::square_ring_tiles(x, y, ring).into_iter().map(|t| (t[0], t[1])).collect();
        crate::units::uu_direct::ai_random_shuffle(&mut tiles, |lo, hi| random.generate_int(lo, hi));
        tiles
    }
    fn tile_screen(&mut self, unit: u64, (x, y): (i32, i32)) -> bool {
        self.op_ints(GoalOp::TileScreen, unit, 0, &[i64::from(x), i64::from(y)]) != 0
    }
    fn cell_taken(&mut self, unit: u64, (x, y): (i32, i32)) -> bool {
        // mActiveGroup != NULL && mActiveGroup->IsCellTaken(the tile's centre) (ag_host.rs)
        #[cfg(not(test))]
        {
            let cell = [x as f32 + 0.5, y as f32 + 0.5, 0.0];
            read_unit_for(self.owner, unit, |world, u| {
                u.active_group_id()
                    .and_then(|id| world.groups().get(id))
                    .is_some_and(|group| crate::units::ag::is_cell_taken(world, group, cell))
            })
        }
        #[cfg(test)]
        {
            self.op_ints(GoalOp::CellTaken, unit, 0, &[i64::from(x), i64::from(y)]) != 0
        }
    }
    fn can_stand(&mut self, unit: u64, (x, y): (i32, i32)) -> bool {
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
    fn map_dimensions(&mut self) -> ([i32; 4], std::sync::Arc<ee_base::random::RandomStream>) {
        let map = crate::astar::world_view::search_map();
        let (width, height) = map.dimensions.unwrap_or_default();
        let [span, edge] = map.limits;
        ([width as i32, height as i32, span, edge], map.random)
    }
    fn continent_point(&mut self, unit: u64) -> Option<(i32, i32)> {
        let mut io = EeUnitsGoalIo::default();
        if self.call(GoalOp::ContinentPoint, unit, 0, &mut io) == 0 {
            return None;
        }
        Some((io.i[0] as i32, io.i[1] as i32))
    }
    fn random(&mut self, low: i32, high: i32, random: &ee_base::random::RandomStream) -> i32 {
        random.generate_int(low, high)
    }
    fn notice_foreign(&mut self, unit: u64) {
        self.op(GoalOp::NoticeForeign, unit, 0);
    }
    fn unit_family(&mut self, unit: u64) -> i64 {
        read_unit_for(self.owner, unit, |world, u| u.class_in(world).expect("a unit's class").family() as i64)
    }
    fn owns_lighthouse(&mut self, unit: u64) -> bool {
        let owner = read_unit_for(self.owner, unit, |world, u| u.player_in(world).map_or(0, |p| p.id()));
        !crate::units::uu_direct::player_units_of_type(LIGHTHOUSE_AT_ALEXANDRIA, owner as i32).is_empty()
    }
}

pub(super) struct ScopedExploreHost<'a> {
    pub host: OpHost<'a>,
    pub owner: &'a dyn crate::world::game_hooks::GameWorld,
}

impl ScopedExploreHost<'_> {
    fn inspect_unit<R>(&self, unit: u64, f: impl FnOnce(&crate::World, &crate::world::UnitView<'_>) -> R) -> R {
        self.owner.inspect(|world| {
            let view = crate::world::UnitView::from_world_handle(world, unit).expect("a unit handle");
            f(world, &view)
        })
    }
}

impl GoalHost for ScopedExploreHost<'_> {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        Some(self.owner)
    }
    fn reference(&mut self, object: u64, group: bool) {
        self.host.reference(object, group);
    }
    fn dereference(&mut self, object: u64, group: bool) {
        self.host.dereference(object, group);
    }
    fn unit_id(&mut self, unit: u64) -> u32 {
        self.inspect_unit(unit, |_, u| u.id())
    }
    fn unit_tile(&mut self, unit: u64) -> (i64, i64) {
        self.inspect_unit(unit, |_, u| u.tile_xy())
    }
    fn unit_valid(&mut self, unit: u64) -> bool {
        self.inspect_unit(unit, |_, u| u.valid())
    }
    fn unit_command(&mut self, unit: u64) -> i64 {
        self.inspect_unit(unit, |_, u| i64::from(u.command_type()))
    }
    fn reset_path_attempts(&mut self, goal: u64) {
        self.owner.update(|w| {
            GoalUpdate::Attempts { value: 0, explicit_host: true }.apply_in(w.goals_mut(), goal);
        });
    }
    fn start_action(&mut self, unit: u64, action: i64) {
        self.host.start_action(unit, action);
    }
    fn find_unit(&mut self, id: u32, complex: bool) -> u64 {
        self.owner.inspect(|w| {
            let lookup =
                if complex { crate::units::ffi::UnitLookup::Live } else { crate::units::ffi::UnitLookup::Held };
            w.unit_ids.resolve(id, lookup) as u64
        })
    }
    fn unit_position(&mut self, unit: u64) -> [f32; 3] {
        self.inspect_unit(unit, |_, u| u.location())
    }
    fn tile_location(&mut self, x: i64, y: i64) -> [f32; 3] {
        self.owner.inspect(|w| w.map().and_then(|map| map.tile_location(x as i32, y as i32)).unwrap_or([0.0; 3]))
    }
    fn tell_group(&mut self, unit: u64, point: [f32; 3]) {
        if self.inspect_unit(unit, |_, u| u.active_group_handle()) != 0 {
            self.host.tell_group(unit, point);
        }
    }
    fn set_physics_action(&mut self, unit: u64, action: i64) {
        self.host.set_physics_action(unit, action);
    }
    fn set_animation(&mut self, unit: u64, animation: i64) {
        self.host.set_animation(unit, animation);
    }
    fn drop_path(&mut self, unit: u64) {
        self.host.drop_path(unit);
    }
    fn new_goal(&mut self, kind: u8, arg: bool) -> u64 {
        self.owner
            .update(|w| goal_obj::GoalSeed::Bare(kind).insert_in(w, arg, w.goals().service.is_some()))
            .expect("a resolved goal needs no targets")
    }
    fn file_open(&mut self) -> bool {
        self.host.file_open()
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        self.host.write_u32(value)
    }
    fn write_i32(&mut self, value: i32) -> i32 {
        self.host.write_i32(value)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.host.write_bool(value)
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        self.host.read_u32(value)
    }
    fn read_i32(&mut self, value: &mut i32) -> i32 {
        self.host.read_i32(value)
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        self.host.read_bool(value)
    }
    fn append(&mut self, text: &str) {
        self.host.append(text);
    }
    fn append_class_name(&mut self, unit: u64) {
        self.host.append_class_name(unit);
    }
}

impl ExploreHost for ScopedExploreHost<'_> {
    fn search_state(&mut self, goal: u64) -> crate::units::explore::Explore {
        self.owner.inspect(|w| match goal_obj::GoalOrder::read_in(w.goals(), goal).body {
            BodySnapshot::Explore(search) => search,
            _ => Default::default(),
        })
    }
    fn finish_search(&mut self, goal: u64, state: crate::units::explore::Explore) {
        self.owner.update(|w| {
            GoalUpdate::Explore { state, reset_attempts: true }.apply_in(w.goals_mut(), goal);
        });
    }
    fn player_human(&mut self, unit: u64) -> bool {
        self.inspect_unit(unit, |world, u| {
            u.player_in(world)
                .is_some_and(|p| world.player_by_handle(p.handle()).is_some_and(crate::world::Player::is_human))
        })
    }
    fn player_sees_all(&mut self, unit: u64) -> bool {
        self.inspect_unit(unit, |world, u| u.player_in(world).expect("a unit's player").sees_all())
    }
    fn container(&mut self, unit: u64) -> u64 {
        self.inspect_unit(unit, |world, u| world.units().handle_of_opt(u.container_id()))
    }
    fn group_units(&mut self, unit: u64) -> i64 {
        self.inspect_unit(unit, |world, u| {
            let Some(id) = u.complex_fields().mActiveGroup else { return -1 };
            world.groups().get(id).map_or(0, |group| group.units.len() as i64)
        })
    }
    fn path_area_bounds(&mut self, unit: u64) -> Option<[i32; 4]> {
        self.owner.inspect(|world| {
            let (_, x, y) = crate::astar::cm_queries::unit_facts_in(world, unit);
            let r = crate::astar::world_view::RegisteredManager::in_world(world).record()?;
            let area = r.area_at_in(
                world,
                crate::astar::cm_queries::CmArea::PathArea,
                crate::astar::continent_grid::EePoint { x, y },
            );
            if area == 0 {
                return None;
            }
            let b = crate::astar::objects::area_ref_in(world.areas(), world.towns(), area)?.area.hull_bounds;
            Some([b.top, b.bottom, b.left, b.right])
        })
    }
    fn line_of_sight(&mut self, unit: u64) -> (f32, std::sync::Arc<ee_base::random::RandomStream>) {
        self.inspect_unit(unit, |world, u| (unit_line_of_sight(u), world.shared.random.clone()))
    }
    fn ring_tiles(&mut self, center: (i32, i32), ring: i32, random: &ee_base::random::RandomStream) -> Vec<(i32, i32)> {
        self.host.ring_tiles(center, ring, random)
    }
    fn tile_screen(&mut self, unit: u64, (x, y): (i32, i32)) -> bool {
        self.owner.inspect(|world| {
            let Some(tile) = crate::world::WorldView::from_world(world)
                .and_then(|v| v.map())
                .and_then(|m| m.tile(i64::from(x), i64::from(y)))
            else {
                return true;
            };
            let border = world.map().is_some_and(|map| {
                let m = &map.rts;
                let h = m.mL195610;
                x + y == m.mL195608 || y - x == h || x + y == m.mL19560C || x - y == h
            });
            if border || crate::units::tile_sight::VisibleTile(tile.handle()).for_owner(world, unit) {
                return true;
            }
            let u = crate::world::UnitView::from_world_handle(world, unit);
            let class = u.as_ref().and_then(|u| u.class_in(world));
            if !class.as_ref().is_some_and(|c| c.domains() & 1 != 0) {
                return false;
            }
            !crate::astar::world_view::published_map(world).is_some_and(|m| m.terrain.is_space_map())
                || u.as_ref().zip(class.as_ref()).is_some_and(|(u, c)| {
                    crate::units::cls_answers::can_move_on_terrain(
                        &c.unit_class().fields,
                        u.stats().map(|s| &s.upgrade().fields),
                        12,
                    )
                })
        })
    }
    fn cell_taken(&mut self, unit: u64, (x, y): (i32, i32)) -> bool {
        let cell = [x as f32 + 0.5, y as f32 + 0.5, 0.0];
        self.inspect_unit(unit, |world, u| {
            u.active_group_id()
                .and_then(|id| world.groups().get(id))
                .is_some_and(|group| crate::units::ag::is_cell_taken(world, group, cell))
        })
    }
    fn can_stand(&mut self, unit: u64, tile: (i32, i32)) -> bool {
        self.host.can_stand(unit, tile)
    }
    fn path_reachable(&mut self, unit: u64, from: (i32, i32), to: (i32, i32)) -> bool {
        self.host.path_reachable(unit, from, to)
    }
    fn path_area_id(&mut self, x: i32, y: i32) -> u16 {
        self.host.path_area_id(x, y)
    }
    fn map_dimensions(&mut self) -> ([i32; 4], std::sync::Arc<ee_base::random::RandomStream>) {
        let map = self.owner.inspect(crate::astar::world_view::search_map_in);
        let (width, height) = map.dimensions.unwrap_or_default();
        let [span, edge] = map.limits;
        ([width as i32, height as i32, span, edge], map.random)
    }
    fn continent_point(&mut self, unit: u64) -> Option<(i32, i32)> {
        crate::astar::cm_inline::explore_continent_point_in(self.owner, unit)
    }
    fn random(&mut self, low: i32, high: i32, random: &ee_base::random::RandomStream) -> i32 {
        random.generate_int(low, high)
    }
    fn notice_foreign(&mut self, unit: u64) {
        if self.owner.inspect(|w| w.units().len()) > 1 {
            self.host.notice_foreign(unit);
        }
    }
    fn unit_family(&mut self, unit: u64) -> i64 {
        self.inspect_unit(unit, |world, u| u.class_in(world).expect("a unit's class").family() as i64)
    }
    fn owns_lighthouse(&mut self, unit: u64) -> bool {
        #[cfg(not(test))]
        {
            let pid = self.inspect_unit(unit, |world, u| u.player_in(world).map_or(0, |p| p.id()));
            let mut units = Vec::new();
            crate::units::uu_ffi::player_units_of_type_in(self.owner, LIGHTHOUSE_AT_ALEXANDRIA, pid as i32, &mut units)
                > 0
        }
        #[cfg(test)]
        {
            self.inspect_unit(unit, |world, u| {
                u.player_in(world).is_some_and(|p| {
                    p.units_in(world).any(|member| {
                        member.class_in(world).is_some_and(|c| c.unit_type() as i32 == LIGHTHOUSE_AT_ALEXANDRIA)
                    })
                })
            })
        }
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
        self.op(GoalOp::ActionChanged, unit, 0);
    }
    fn new_build_goal(&mut self, player: u64, target: u64) -> u64 {
        // EEUGRust::NewBuildRepair(player, target, false): the object, then the build body's constructor
        let goal = self.new_goal(GOAL_BUILD_REPAIR, false);
        let mut io = EeUnitsGoalIo::default();
        crate::units::build::body(GoalAction::NewBuild, goal, player, target, &mut io, self);
        goal
    }
    fn set_gather_storage(&mut self, goal: u64, storage: u64) {
        let mut io = EeUnitsGoalIo::default();
        crate::units::gather::body(GoalAction::GatherSetStorage, goal, storage, 0, &mut io, self);
    }
}

impl crate::units::world::GatheringHost for OpHost<'_> {
    fn animation(&mut self, unit: u64) -> i64 {
        i64::from(self.build_unit(unit).animation)
    }
    fn take_hit(&mut self, resource: u64, unit: u64) {
        self.op(GoalOp::TakeHit, resource, unit);
    }
    fn take_one(&mut self, resource: u64, unit: u64) {
        self.op(GoalOp::TakeOne, resource, unit);
    }
    fn regrow(&mut self, resource: u64, unit: u64) {
        self.op(GoalOp::Regrow, resource, unit);
    }
    fn work_timer(&mut self, unit: u64, resource: u64) {
        self.op(GoalOp::WorkTimer, unit, resource);
    }
    fn high_tech_tools(&mut self, unit: u64) -> bool {
        self.op(GoalOp::HighTechTools, unit, 0) != 0
    }
    fn release_fire(&mut self, unit: u64) {
        self.op(GoalOp::ReleaseFire, unit, 0);
    }
    fn mining_beam(&mut self, unit: u64, resource: u64) {
        self.op(GoalOp::MiningBeam, unit, resource);
    }
    fn adopt_resource(&mut self, unit: u64, resource_type: i32, face: Option<u64>) {
        use crate::units::{dop_records::RecordUpdate, world::AdoptResource};
        let facing = AdoptResource { kind: resource_type, face }.commit(unit);
        #[cfg(not(test))]
        {
            use crate::units::{cu_more, world::Facing};
            let game = &mut crate::units::cu_body::game::Game::default();
            match facing {
                None => {}
                Some(Facing::Point(target)) => cu_more::face_point_target(game, unit, target),
                Some(Facing::Square { x, y, size }) => cu_more::face_toward_square(game, unit, x, y, size),
            }
        }
        #[cfg(test)]
        let _ = facing;
    }
    fn find_fish(&mut self, unit: u64, fish: u64) -> u64 {
        // the naval citizen's FindResourceOfKind around the fish: five times its sight, the fish's type
        let (range, kind) = read_unit(unit, |world, u| {
            let range = crate::units::physics::lrintf(unit_line_of_sight(u) * 5.0);
            let fish = crate::world::UnitView::from_world_handle(world, fish).expect("a unit handle");
            (range, fish.resource_type() as i32)
        });
        crate::units::gather_world::GatherWorldHost::resource_of_kind(self, unit, fish, fish, range, kind, &[], true)
    }
    fn naval_start(&mut self, unit: u64) -> (bool, std::sync::Arc<ee_base::random::RandomStream>) {
        super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let computer = unit != 0
                && target
                    .view()
                    .expect("a unit handle")
                    .player_in(target.world)
                    .is_some_and(|p| p.has_computer_player());
            (computer, target.world.shared.random.clone())
        })
    }
    fn can_fire_over_walls(&mut self, unit: u64) -> bool {
        read_unit(unit, |_, u| u.stats().is_some_and(|s| s.upgrade().fields.mCanFireOverWalls))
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
        read_unit_for(self.owner, unit, |world, u| u.class_in(world).expect("a unit's class").unload_range())
    }
    fn class_type(&mut self, unit: u64) -> i64 {
        read_unit_for(self.owner, unit, |world, u| u.class_in(world).expect("a unit's class").unit_type() as i64)
    }
    fn cargo_count(&mut self, unit: u64) -> u32 {
        read_unit_for(self.owner, unit, |_, u| u.cargo_len() as u32)
    }
    fn cargo_category(&mut self, unit: u64) -> i64 {
        read_unit_for(self.owner, unit, |world, u| {
            let cargo = u.cargo_in(world, 0).expect("a transport's first cargo");
            cargo.class_in(world).expect("a unit's class").category() as i64
        })
    }
    fn transport_kind(&mut self, unit: u64) -> i64 {
        transport_kind_for(self.owner, unit)
    }
    fn can_unload_at(&mut self, unit: u64, tile: (i32, i32)) -> bool {
        self.op_ints(GoalOp::CanUnloadAt, unit, 0, &[i64::from(tile.0), i64::from(tile.1)]) != 0
    }
    fn find_unload_tiles(&mut self, unit: u64, tiles: &mut [(i32, i32); 4]) {
        let mut io = EeUnitsGoalIo::default();
        tiles_in(&mut io, tiles);
        self.call(GoalOp::FindUnloadTiles, unit, 0, &mut io);
        tiles_out(&io, tiles);
    }
    fn can_unload_near(&mut self, unit: u64, tiles: &mut [(i32, i32); 3]) -> bool {
        let mut io = EeUnitsGoalIo::default();
        tiles_in(&mut io, tiles);
        let near = self.call(GoalOp::CanUnloadNear, unit, 0, &mut io) != 0;
        tiles_out(&io, tiles);
        near
    }
    fn human(&mut self, unit: u64) -> bool {
        player_human_for(self.owner, unit)
    }
    fn same_player(&mut self, unit: u64, other: u64) -> bool {
        same_player_for(self.owner, unit, other)
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        read_unit_for(self.owner, unit, |_, u| u.hit_points() as i32)
    }
    fn start_action_only(&mut self, unit: u64, action: i64) {
        self.op_ints(GoalOp::StartAction, unit, 0, &[action, 1]);
    }
    fn fire_cargo(&mut self, unit: u64) {
        self.op(GoalOp::FireCargo, unit, 0);
    }
    fn unload_at(&mut self, unit: u64, tile: (i32, i32)) {
        self.op_ints(GoalOp::UnloadAt, unit, 0, &[i64::from(tile.0), i64::from(tile.1)]);
    }
    fn unload_sound(&mut self, unit: u64, space: bool) {
        self.op_ints(GoalOp::UnloadSound, unit, 0, &[i64::from(space)]);
    }
    fn complex_unit(&mut self, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |world, u| u.complex_unit_handle_in(world))
    }
}

impl LoadHost for OpHost<'_> {
    fn load_class(&mut self, unit: u64) -> LoadClass {
        // (zeros for no unit)
        let class = (unit != 0)
            .then(|| read_unit_for(self.owner, unit, |world, u| u.class_in(world).map(|c| c.handle())))
            .flatten()
            .unwrap_or(0);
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
        read_class_for(self.owner, class, |c| {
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
        if unit == 0 {
            return LoadUnit::default();
        }
        read_unit_for(self.owner, unit, |world, view| {
            let c = view.complex_fields();
            let no_waypoints = world
                .units()
                .get_by_handle(unit)
                .expect("a unit handle")
                .waypoints
                .as_deref()
                .is_none_or(|w| w.is_empty());
            LoadUnit {
                garrison_count: c.mGarrisonCount,
                cargo_room: c.mCargoRoom,
                hit_points: view.hit_points() as i32,
                disabled: c.mIsDisabled,
                no_waypoints,
            }
        })
    }
    fn unit_location(&mut self, unit: u64) -> [f32; 3] {
        read_unit_for(self.owner, unit, |_, u| u.location())
    }
    fn line_blocked(&mut self, from: (i32, i32), to: (i32, i32)) -> bool {
        crate::units::uu_direct::line_blocked(from.0, from.1, to.0, to.1)
    }
    fn transport_kind(&mut self, unit: u64) -> i64 {
        transport_kind_for(self.owner, unit)
    }
    fn can_load(&mut self, container: u64, unit: u64) -> bool {
        self.op(GoalOp::CanLoad, container, unit) != 0
    }
    fn boarding_location(&mut self, unit: u64, container: u64, location: [f32; 3], out: &mut [f32; 3]) {
        let mut io = EeUnitsGoalIo::default();
        io.f[..3].copy_from_slice(&location);
        io.f[3..6].copy_from_slice(out);
        self.call(GoalOp::Boarding, unit, container, &mut io);
        out.copy_from_slice(&io.f[3..6]);
    }
    fn pick_tile_near(&mut self, unit: u64, container: u64, out: &mut [f32; 3]) -> bool {
        let tiles = crate::units::uu_direct::tiles_around(unit, container, 1, 0, false);
        crate::units::uu_direct::pick_tile_near(&tiles, unit, container, false, out)
    }
    fn rendezvous_tiles(&mut self, container: u64, units: &[u64], base: bool, tiles: &mut [(i32, i32); 2]) {
        let mut io = EeUnitsGoalIo { list: units.to_vec(), ..Default::default() };
        tiles_in(&mut io, tiles);
        io.i[4] = i64::from(base);
        self.call(GoalOp::Rendezvous, container, 0, &mut io);
        tiles_out(&io, tiles);
    }
    fn center_offset(&mut self, container: u64, point: &mut [f32; 2]) {
        let (x, y) = crate::units::uu_direct::with_game(|g| g.center_offset(container, point[0], point[1]));
        *point = [x, y];
    }
    fn garrison_upgrade(&mut self, container: u64, technology: i32) -> (bool, i32, bool) {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = i64::from(technology);
        self.call(GoalOp::GarrisonUpgrade, container, 0, &mut io);
        (io.i[0] != 0, io.i[1] as i32, io.i[2] != 0)
    }
    fn contains_passenger(&mut self, container: u64, unit: u64) -> bool {
        read_unit_for(self.owner, container, |world, u| {
            crate::units::load::contains_in(world, u.active_goal_handle(), unit)
        })
    }
    fn remove_passenger(&mut self, container: u64, unit: u64, current_kind: Option<u8>) {
        use crate::units::dop_records::RecordUpdate;
        let removal = crate::units::load::RemovePassenger { unit, current_kind };
        let effect = match self.owner {
            Some(owner) => owner.update(|w| removal.apply(w, container)),
            None => removal.commit(container),
        };
        crate::units::load::apply_references(effect, self);
    }
    fn queued_goal_kind(&mut self, unit: u64, index: i64) -> i64 {
        self.op(GoalOp::QueuedGoalKind, unit, index as u64)
    }
    fn clear_goals(&mut self, unit: u64, index: i64) {
        self.op(GoalOp::ClearGoals, unit, index as u64);
    }
    fn holder(&mut self, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |world, u| world.units().handle_of_opt(u.container_id()))
    }
    fn deposit(&mut self, unit: u64, container: u64) {
        self.op(GoalOp::Deposit, unit, container);
    }
    fn garrison_unit(&mut self, container: u64, unit: u64) -> bool {
        self.op(GoalOp::GarrisonUnit, container, unit) != 0
    }
    fn load_cargo(&mut self, container: u64, unit: u64) -> i64 {
        self.op(GoalOp::LoadCargo, container, unit)
    }
    fn has_cargo(&mut self, container: u64, unit: u64) -> bool {
        self.op(GoalOp::HasCargo, container, unit) != 0
    }
    fn play_sound(&mut self, unit: u64, sound: i64) {
        self.op_ints(GoalOp::PlaySound, unit, 0, &[sound]);
    }
    fn replace_class(&mut self, container: u64, class: i32) {
        self.op_ints(GoalOp::ReplaceClass, container, 0, &[i64::from(class)]);
    }
    fn waiting_animation(&mut self, unit: u64) -> (i64, std::sync::Arc<ee_base::random::RandomStream>) {
        if let Some(owner) = self.owner {
            return owner.inspect(|world| {
                let animation = if unit == 0 {
                    0
                } else {
                    crate::world::UnitView::from_world_handle(world, unit)
                        .expect("a unit handle")
                        .complex_fields()
                        .mAnimation as i64
                };
                (animation, world.shared.random.clone())
            });
        }
        super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let animation =
                if unit == 0 { 0 } else { target.view().expect("a unit handle").complex_fields().mAnimation as i64 };
            (animation, target.world.shared.random.clone())
        })
    }
    fn fires_over_walls(&mut self, unit: u64) -> bool {
        read_unit_for(self.owner, unit, |_, u| u.stats().is_some_and(|s| s.upgrade().fields.mCanFireOverWalls))
    }
    fn same_player(&mut self, unit: u64, other: u64) -> bool {
        same_player_for(self.owner, unit, other)
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        read_unit_for(self.owner, unit, |_, u| u.hit_points() as i32)
    }
    fn complex_unit(&mut self, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |world, u| u.complex_unit_handle_in(world))
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.file().write_f32(value)
    }
    fn read_f32(&mut self, value: &mut f32) -> i32 {
        self.file().read_f32(value)
    }
}

impl BuildHost for OpHost<'_> {
    fn build_unit(&mut self, unit: u64) -> EeUnitsBuildUnit {
        if unit == 0 {
            return EeUnitsBuildUnit::default();
        }
        build_unit_fields_for(self.owner, unit, false)
    }
    fn build_unit_basic(&mut self, unit: u64) -> EeUnitsBuildUnit {
        if unit == 0 {
            return EeUnitsBuildUnit::default();
        }
        build_unit_fields_for(self.owner, unit, true)
    }
    fn tech_node(&mut self, player: u64, technology: i32) -> u64 {
        // GetTechTree()->Get(technology) (the tree's view)
        #[cfg(not(test))]
        {
            read_player_for(self.owner, player, |p| {
                p.tech_tree().and_then(|tree| tree.node(i64::from(technology))).map_or(0, |n| n.handle())
            })
        }
        #[cfg(test)]
        {
            self.op_ints(GoalOp::TechNode, player, 0, &[i64::from(technology)]) as u64
        }
    }
    fn node_info(&mut self, node: u64) -> (i32, i32, i32) {
        let mut io = EeUnitsGoalIo::default();
        self.call(GoalOp::NodeInfo, node, 0, &mut io);
        (io.i[0] as i32, io.i[1] as i32, io.i[2] as i32)
    }
    fn player_id(&mut self, player: u64) -> i32 {
        read_player_for(self.owner, player, |p| p.id() as i32)
    }
    fn class_type(&mut self, class: u64) -> i32 {
        read_class_for(self.owner, class, |c| c.unit_type() as i32)
    }
    fn builders_add(&mut self, unit: u64, delta: i32) {
        EditTarget::Direct(unit).edit(&mut super::eu_more::Game, UnitEdit::BuilderDelta(delta));
    }
    fn attack_part(&mut self, unit: u64, target: u64) -> u64 {
        crate::units::uu_direct::attack_part(unit, target)
    }
    fn in_work_reach(&mut self, unit: u64, target: u64) -> bool {
        self.op(GoalOp::InWorkReach, unit, target) != 0
    }
    fn surrounding_tiles(&mut self, target: u64) -> Vec<(i32, i32)> {
        let mut io = EeUnitsGoalIo::default();
        self.call(GoalOp::SurroundingTiles, target, 0, &mut io);
        io.tiles
    }
    fn complete_building(&mut self, worker: u64, outer: u64, target_type: i32) {
        self.op_ints(GoalOp::CompleteBuilding, worker, outer, &[i64::from(target_type)]);
    }
    fn play_effect(&mut self, unit: u64, effect: i32) {
        self.op_ints(GoalOp::PlayEffect, unit, 0, &[i64::from(effect)]);
    }
    fn set_production_time(&mut self, unit: u64, time: i32) {
        EditTarget::Direct(unit).edit(&mut super::eu_more::Game, UnitEdit::ProductionTime(time));
    }
    fn set_work_timer(&mut self, unit: u64, time: i32) {
        EditTarget::Direct(unit).edit(&mut super::eu_more::Game, UnitEdit::WorkTimer(time));
    }
    fn face_target(&mut self, unit: u64, target: u64) {
        self.op(GoalOp::FaceTarget, unit, target);
    }
    fn fill_parts(&mut self, outer: u64) {
        self.op(GoalOp::FillParts, outer, 0);
    }
    fn next_free_tile(&mut self, unit: u64, target: u64) -> Option<[f32; 3]> {
        let mut p = [0.0; 3];
        crate::units::uu_direct::find_next_free_tile(unit, target, &mut p).then_some(p)
    }
    fn cancel_foundation(&mut self, outer: u64, worker: u64, node: u64) {
        self.op_ints(GoalOp::CancelFoundation, outer, worker, &[node as i64]);
    }
    fn location_goal(&mut self, unit: u64, point: [f32; 3]) {
        let record =
            crate::units::location::EeUnitsLocationGoal { location: point, forced_move: true, ..Default::default() };
        let goal =
            goal_obj::GoalSeed::Location(record).allocate_for(self.owner, false).expect("a location needs no targets");
        goals::set_goal(unit, goal, false, 0, &mut goals::ScopedGoals(self.owner));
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
        self.op(GoalOp::GateSidePart, target, 0) != 0
    }
    fn build_event(&mut self, player: u64, target: u64, repair: bool) {
        self.op_ints(GoalOp::BuildEvent, player, target, &[i64::from(repair)]);
    }
    fn abandon_building(&mut self, _unit: u64, _target: u64) {
        // (main's stage 6: the C++ build manager is gone; the Lua verbs send builders to the foundations left
        // without one, data/ai/lib/verbs.lua)
    }
    fn halt(&mut self, unit: u64, action: i64) {
        // `SetCurrentPhysicsAction((long)action)`, `SetVelocity(0.0f)`, `mAngularVelocity = GEOrientation()`
        crate::units::step::UnitStep::live(unit, |step| step.halt_goal(action as i32 as u32));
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
        self.op(GoalOp::OtherGoalQueued, unit, goal) != 0
    }
    fn work_target(&mut self, unit: u64) -> (EeUnitsBuildUnit, u32) {
        if unit == 0 {
            return (EeUnitsBuildUnit::default(), 0);
        }
        let read_in = |world: &mut crate::World| {
            let view = crate::world::UnitView::from_world_handle(world, unit).expect("a unit handle");
            let fields = build_unit_in(world, &view, false);
            let users = if fields.unit_type == super::gather_world::UNIT_TYPE_FARM {
                world.units_mut().resource_users(unit)
            } else {
                0
            };
            (fields, users)
        };
        match self.owner {
            Some(owner) => owner.update(read_in),
            None => super::step::UnitStep::live(unit, |step| read_in(step.world)),
        }
    }
    fn new_gather(&mut self, resource: u64, storage: u64, arg: bool) -> u64 {
        crate::units::goal_calls::gather_for_owner(self.owner, arg, (resource, storage))
    }
    fn set_goal(&mut self, unit: u64, goal: u64, queue: i32, flag: i32) {
        if let Ok(index) = usize::try_from(flag) {
            goals::set_goal(unit, goal, queue != 0, index, &mut goals::ScopedGoals(self.owner));
        }
    }
    fn nearest_site(&mut self, unit: u64) -> u64 {
        self.op(GoalOp::NearestSite, unit, 0) as u64
    }
    fn clear_site(&mut self, target: u64) {
        crate::units::uu_direct::clear_site(target);
    }
    fn can_produce(&mut self, target: u64, outer: u64) -> bool {
        self.op(GoalOp::CanProduce, target, outer) != 0
    }
    fn can_afford_repair(&mut self, unit: u64, outer: u64, amount: i32) -> bool {
        self.op_ints(GoalOp::CanAffordRepair, unit, outer, &[i64::from(amount)]) != 0
    }
    fn friendly(&mut self, player: u64, unit: u64) -> bool {
        // the unit is the player's, or the player is not at war with its owner
        let (handle, id) = read_unit_for(self.owner, unit, |world, u| {
            let owner = u.player_in(world).expect("a unit's player");
            (owner.handle(), owner.id())
        });
        // The player may be staged during load and absent from the owned player slots.
        read_player_for(self.owner, player, |p| handle == p.handle() || p.enemy(id as usize) == 0)
    }
    fn work_site(&mut self, target: u64) -> WorkSite {
        if target == 0 {
            return WorkSite::default();
        }
        read_unit_for(self.owner, target, work_site_in)
    }
    fn set_paid(&mut self, outer: u64) {
        use super::cu_records::{Change, Field};
        use super::eu_more::UnitRecords;
        match self.owner {
            Some(owner) => owner.update(|world| Change::Field(Field::Paid).apply(world, outer)),
            None => super::eu_more::Game.records(|world| Change::Field(Field::Paid).apply(world, outer)),
        };
    }
    fn pay(&mut self, player: u64, node: u64, fraction: f32) {
        let mut io = EeUnitsGoalIo::default();
        io.f[0] = fraction;
        self.call(GoalOp::Pay, player, node, &mut io);
    }
    fn set_hit_points(&mut self, unit: u64, hit_points: i32) {
        self.op_ints(GoalOp::SetHitPoints, unit, 0, &[i64::from(hit_points)]);
    }
    fn foundation_started(&mut self, outer: u64, target: u64, wonder: bool) {
        self.op_ints(GoalOp::FoundationStarted, outer, target, &[i64::from(wonder)]);
    }
    fn goal_arg(&mut self, goal: u64) -> bool {
        match self.owner {
            Some(owner) => owner.inspect(|w| goal_obj::goal_b1c_in(w, goal)),
            None => goal_obj::goal_b1c(goal),
        }
    }
    fn deposit(&mut self, unit: u64, target: u64) {
        self.op(GoalOp::Deposit, unit, target);
    }
    fn goal_state(&mut self, unit: u64) -> u64 {
        read_unit_for(self.owner, unit, |_, u| u.goal_handle())
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.file().write_f32(value)
    }
    fn read_f32(&mut self, value: &mut f32) -> i32 {
        self.file().read_f32(value)
    }
}

impl crate::units::location::LocationHost for OpHost<'_> {
    fn unit_category(&mut self, unit: u64) -> i64 {
        read_unit_for(self.owner, unit, |world, u| u.class_in(world).map_or(0, |c| c.category() as i64))
    }
    fn unit_transformation(&mut self, unit: u64) -> ee_base::math::types::GeTransformation {
        ee_base::math::types::GeTransformation { m: read_unit_for(self.owner, unit, |_, u| u.transform()) }
    }
    fn set_transformation(&mut self, unit: u64, t: &ee_base::math::types::GeTransformation) {
        crate::units::uu_direct::with_game(|g| g.set_transformation(unit, t));
    }
    fn set_target_search_timer(&mut self, unit: u64, value: i64) {
        EditTarget::Direct(unit).edit(&mut super::eu_more::Game, UnitEdit::SearchTimer(value as i32));
    }
    fn goal_queue_len(&mut self, unit: u64) -> i64 {
        self.op(GoalOp::GoalQueueLen, unit, 0)
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.file().write_f32(value)
    }
    fn read_f32(&mut self, value: &mut f32) -> i32 {
        self.file().read_f32(value)
    }
}

impl OpHost<'_> {
    #[cfg(test)]
    fn op_point_io(&mut self, op: GoalOp, a: u64, b: u64, out: &mut [f32; 3]) -> bool {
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
        let (cx, cy) = read_unit_for(self.owner, near, |_, n| n.tile_xy());
        let d = |t: &[i32; 2]| {
            let dy = (cy as i32).wrapping_sub(t[1]);
            let dx = (cx as i32).wrapping_sub(t[0]);
            dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
        };
        crate::units::msvc_sort::sort_by(&mut tiles, |a, b| d(a) < d(b));
        (tiles[0][0], tiles[0][1])
    }
    fn resource_spot(&mut self, unit: u64, resource: u64, out: &mut [f32; 3]) -> bool {
        crate::units::uu_direct::find_resource_spot(unit, resource, out)
    }
    fn next_resource(&mut self, unit: u64, resource: u64, kind: i32, passed: &[u64]) -> u64 {
        let mut io = EeUnitsGoalIo { list: passed.to_vec(), ..Default::default() };
        io.i[0] = i64::from(kind);
        self.call(GoalOp::NextResource, unit, resource, &mut io) as u64
    }
    fn find_storage(&mut self, unit: u64, new: bool) -> u64 {
        self.op_ints(GoalOp::FindStorage, unit, 0, &[i64::from(new)]) as u64
    }
    fn free_tile(&mut self, unit: u64, storage: u64, out: &mut [f32; 3]) -> bool {
        crate::units::uu_direct::find_next_free_tile(unit, storage, out)
    }
    fn tile_height(&mut self, unit: u64) -> f32 {
        read_unit_for(self.owner, unit, |world, u| u.tile_in(world).expect("a unit's tile").height())
    }
    fn at_resource_spot(&mut self, unit: u64, resource: u64) -> bool {
        crate::units::gather_world::at_resource_spot(self, unit, resource)
    }
    fn next_farm(&mut self, unit: u64, resource: u64) {
        crate::units::gather_world::next_farm(self, unit, resource);
    }
    fn storage_search(&mut self, unit: u64) -> Option<u64> {
        let found = self.op(GoalOp::StorageSearch, unit, 0);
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
            self.op_point_io(GoalOp::GatherSpot, unit, resource, &mut out).then_some(out)
        }
    }
    fn begin_gathering(&mut self, unit: u64, resource: u64) {
        crate::units::world::begin_gathering(self, unit, resource);
    }
    fn deposit_load(&mut self, unit: u64, storage: u64) {
        crate::units::uu_direct::deposit_load(unit, storage);
    }
    fn next_tree(&mut self, unit: u64, resource: u64) -> u64 {
        self.op(GoalOp::NextTree, unit, resource) as u64
    }
    fn build_farms(&mut self, unit: u64, goal: u64) {
        crate::units::world::build_farms(self, unit, goal);
    }
    fn hunt(&mut self, unit: u64, resource: u64, arg: bool) -> bool {
        self.op_ints(GoalOp::Hunt, unit, resource, &[i64::from(arg)]) != 0
    }
    fn set_gathered(&mut self, unit: u64, resource: u64) {
        self.op(GoalOp::SetGathered, unit, resource);
    }
    fn gather_room(&mut self, unit: u64, resource: u64) -> bool {
        crate::units::gather_world::has_gather_room(self, unit, resource)
    }
    fn last_waypoint(&mut self, unit: u64) -> [f32; 3] {
        self.op_point(GoalOp::LastWaypoint, unit, 0, &[])
    }
    fn resource_reach(&mut self, unit: u64, resource: u64, point: [f32; 3]) -> bool {
        crate::units::uu_direct::within_reach_of(point, unit, resource)
    }
    fn storage_reach(&mut self, storage: u64, point: [f32; 3]) -> bool {
        // IsStorageInReach: within the storage's inner radius times sqrt 2, squared
        read_unit_for(self.owner, storage, |world, s| {
            let c = s.complex_unit_in(world).expect("a storage's complex unit");
            let range = inner_sphere(world, s) * std::f32::consts::SQRT_2;
            distance_squared_2d(&c, point[0], point[1]) <= range * range
        })
    }
    fn set_active(&mut self, goal: u64, active: bool) {
        GoalUpdate::Active(active).apply_for(self.owner, goal);
    }
    fn restore_target(&mut self, id: u32, complex: bool) -> u64 {
        self.op(GoalOp::RestoreTarget { complex }, u64::from(id), 0) as u64
    }
    fn at_resource(&mut self, unit: u64, resource: u64) -> bool {
        // IsAtResource: on its farm's tile or within reach of another resource; a land gatherer faces it
        let (on_tile, farm) = read_unit_for(self.owner, unit, |world, u| {
            let (x, y) = u.tile_xy();
            let resource = crate::world::UnitView::from_world_handle(world, resource).expect("a unit handle");
            let farm = resource.class_in(world).map_or(0, |c| c.unit_type()) == UNIT_TYPE_FARM;
            let on_tile = crate::units::rec::MapSource::Published
                .select(world)
                .and_then(|map| map.tile(x, y))
                .is_some_and(|tile| tile.units().contains(&resource.handle()));
            (on_tile, farm)
        });
        let result = if farm { on_tile } else { crate::units::uu_direct::within_reach(unit, resource) };
        let naval = read_unit_for(self.owner, unit, |world, u| u.class_in(world).map_or(0, |c| c.category()))
            == CATEGORY_NAVAL_CITIZEN;
        if result && !naval {
            self.op(GoalOp::FaceTarget, unit, resource);
        }
        result
    }
    fn at_storage(&mut self, unit: u64, storage: u64) -> bool {
        // IsAtStorage: within the storage's inner radius squared times sqrt 2 (DistanceSquaredTo: y first)
        read_unit_for(self.owner, storage, |world, s| {
            let c = s.complex_unit_in(world).expect("a storage's complex unit");
            let (a, b) = (
                c.location(),
                crate::world::UnitView::from_world_handle(world, unit).expect("a unit handle").location(),
            );
            let dy = a[1] - b[1];
            let dx = a[0] - b[0];
            let range = inner_sphere(world, s);
            dx * dx + dy * dy <= range * range * std::f32::consts::SQRT_2
        })
    }
    fn line_to_unit_blocked(&mut self, unit: u64, target: u64) -> bool {
        self.op(GoalOp::LineToUnitBlocked, unit, target) != 0
    }
    fn accessible(&mut self, unit: u64, resource: u64) -> bool {
        // EEGatherAccessible (gather_spot.rs; the goal host's case once)
        #[cfg(not(test))]
        return crate::units::gather_spot::game_accessible(unit, resource);
        #[cfg(test)]
        {
            self.op(GoalOp::Accessible, unit, resource) != 0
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
    fn reset_active_path(&mut self, unit: u64, finished: Option<u64>) {
        use crate::units::dop_records::RecordUpdate;
        match self.owner {
            Some(owner) => owner.update(|w| crate::units::gather::ResetPath(finished).apply(w, unit)),
            None => crate::units::gather::ResetPath(finished).commit(unit),
        };
    }
}

/// Goal bodies shared by unit and combat kinds. Kind identifiers remain
/// part of saved games. These requests never cross the file boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalAction {
    Destroy,
    /// `b`: the base goal's `GetB1C()`; the new goal's handle
    Clone,
    Dump,
    Checksum,
    DebugLine,
    DebugText,
    /// `io.f`: the location
    Location,
    /// `a`: the unit; `io.f`: the destination (the unit's active group told)
    Destination,
    StartAction,
    SetOwner,
    Step,
    Load,
    /// `a`, `b`: the save's major and minor version
    Save,
    Repair,
    Start,
    /// `a`: the unit, `b`: the event; 0 or 1
    Evaluate,
    /// `a`: the old complex unit, `b`: the new one, `io.i[0]` the unit whose goal it is
    ReplaceUnit,
    /// `GetMaxPathAttempts` (the base goal's 3 but for the unload's 9)
    MaxPathAttempts,
    /// `a`: the unit; `Suits` (true but for the unload)
    Suits,
    /// `a`: the new path attempt count (`SetPathAttempts`, after the base goal's; nothing more for these kinds)
    SetPathAttempts,
    /// `a`: the unit; `AddCreatedUnit` and `Abandon` (the base goal's do nothing)
    AddCreatedUnit,
    Abandon,
    /// a patrol: `a` the group (0: a new empty one), `b` the point
    NewPatrol,
    PatrolTarget,
    PatrolGroup,
    PatrolSetGroup,
    PatrolNewEmpty,
    /// a cast: `a` the source, `b` the target, `io.i` the tile x, y and the technology
    NewCalamity,
    /// `io.i`: the technology, the tile x, y; the target unit (the result)
    CalamityFields,
    /// `io.f`: where the calamity goes
    CalamityTargetLocation,
    /// the load's empty cast
    CalamityNewEmpty,
    NewExplore,
    /// `io.i`: the tile x, y (out; in for the set)
    ExploreTile,
    ExploreSetTile,
    /// an unload: `a` the transport, `io.i` the tile
    NewUnload,
    UnloadNewEmpty,
    UnloadSetTransport,
    UnloadCanUnload,
    /// the transport (the result), `io.i` the unload tile
    UnloadFields,
    /// `io.i`: a new unload tile, the unload tiles found for it
    UnloadSetDestination,
    /// the transport dropped without its release
    UnloadForgetTransport,
    /// a load goal of the kind: `a` the container, `io.list` the units (already sorted by id, no duplicates)
    NewLoad,
    LoadNewEmpty,
    /// `a`: a unit to load (referenced, unless listed)
    LoadAddUnit,
    /// `a`: whether the unit is listed
    LoadHasUnit,
    LoadUnitCount,
    /// `a`: the index; the unit
    LoadUnitAt,
    /// the container (the result), `io.i`: the container and unit tiles, the garrison's valid flag, the unit count
    LoadFields,

    /// `a`: the unit; `Work` (the base goal's does nothing)
    Work,
    /// `a`: the unit; `PathTaken` (the base goal's does nothing)
    PathTaken,
    /// a build/repair goal: `a` the player, `b` the building
    NewBuild,
    BuildNewEmpty,
    /// the building (the result), `io.i`: its type, technology, tech tree node and class
    BuildFields,
    /// `IsBuildSiteTaken`
    BuildSiteTaken,
    /// a gather goal: `a` the resource, `b` the storage
    NewGather,
    GatherNewEmpty,
    /// the resource (the result), `io.i`: the storage, the gathering and waiting flags; `io.f` the destination
    GatherFields,
    /// `a`: the new resource, storage (`SetResource`, `SetStorage`)
    GatherSetResource,
    GatherSetStorage,
    /// `a`: the unit; `FindGatherSpot`
    GatherFindSpot,
    /// a location goal: `io.f` the location and yaw, `io.i` the forced-move, facing, auto-waypoint flags and the group
    /// path state (no group movement)
    NewLocation,
    /// `a`: the unit; `FaceYaw` (0 or 1)
    FaceYaw,
    /// `a`: the unit; `FindUnfinishedFarm` (any kind; world.rs): the settlement or 0
    UnfinishedFarm,

    /// a new attack on the ground at `io.f`
    NewGround,
    /// Attack target `b` with unit `a`.
    NewAttack {
        convert: bool,
    },
    /// Allocate an empty attack record for a saved game.
    AttackNewEmpty,
    /// `SetTarget(a)`, `RetargetGatePart`, `UpdateTargetTile`
    SetTarget,
    RetargetGate,
    UpdateTile,
    /// Heal unit `a`.
    NewHeal,
    /// Allocate an empty heal record for a saved game.
    HealNewEmpty,
}
/// `kGoalUnloadTransport`, `kGoalPatrol`, `kGoalExplore`, `kGoalCastCalamity`
pub const GOAL_UNLOAD_TRANSPORT: u8 = 8;
pub const GOAL_PATROL: u8 = 9;
pub const GOAL_EXPLORE: u8 = 10;
pub const GOAL_CAST_CALAMITY: u8 = 11;

/// One body of a Rust goal: `op` (`GoalAction`) on the goal object `goal` of kind `kind` (`a`, `b`, `io` as
/// the operation takes them); its result (a handle, a status, a checksum or a flag; 0 otherwise).
///
/// Safe internal dispatch for all Rust goal kinds (units + combat).
pub fn run_goal(
    dispatch: (GoalAction, u8),
    goal: u64,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
    host: &EeUnitsGoalHost,
) -> i64 {
    run_goal_in(None, dispatch, goal, targets, io, host)
}

pub fn run_goal_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    dispatch: (GoalAction, u8),
    goal: u64,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
    host: &EeUnitsGoalHost,
) -> i64 {
    run_goal_in(owner, dispatch, goal, targets, io, host)
}

pub(super) fn run_goal_in(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    dispatch: (GoalAction, u8),
    goal: u64,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
    host: &EeUnitsGoalHost,
) -> i64 {
    let (op, kind) = dispatch;
    if matches!(op, GoalAction::Save | GoalAction::Load) && kind != GOAL_HEAL_UNIT {
        let base = OpHost::with_owner(host, owner).base_fields(goal);
        return run_record_in(owner, dispatch, goal, targets, io, host, base);
    }
    run_kind_in(owner, dispatch, goal, targets, io, host)
}

/// Only the base is captured before the stream callbacks. The kind-specific
/// body resolves its own live state after the final base field has transferred.
pub(super) fn run_record_in(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    dispatch: (GoalAction, u8),
    goal: u64,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
    host: &EeUnitsGoalHost,
    base: GoalBase,
) -> i64 {
    let mut h = OpHost::with_owner(host, owner);
    let version = (targets.0 as u32, targets.1 as u32);
    if dispatch.0 == GoalAction::Save {
        let result = base_save(&mut h, version.0, version.1, &base);
        if result != 0 {
            return i64::from(result);
        }
    } else {
        let mut fields = base;
        let result = base_load(&mut h, version.0, version.1, &mut fields);
        let restored = match owner {
            Some(owner) => owner.update(|w| GoalUpdate::Restore(fields).apply_in(w.goals_mut(), goal)),
            None => GoalUpdate::Restore(fields).apply(goal),
        };
        let GoalEffect::Restored(start) = restored else { unreachable!("base field restoration returns the body") };
        if result != 0 {
            return i64::from(result);
        }
        match (dispatch.1, start) {
            (GOAL_EXPLORE, BodySnapshot::Explore(search)) => {
                return match owner {
                    Some(owner) => i64::from(crate::units::explore::load_state(
                        search,
                        goal,
                        &mut ScopedExploreHost { host: h, owner },
                    )),
                    None => i64::from(crate::units::explore::load_state(search, goal, &mut h)),
                };
            }
            (GOAL_UNLOAD_TRANSPORT, BodySnapshot::Unload(u)) => {
                return u.run_in(owner, GoalAction::Load, goal, targets, io, &mut h)
            }
            (GOAL_BUILD_REPAIR, BodySnapshot::Build(b)) => {
                return i64::from(crate::units::build::load_state(b, goal, version, &mut h))
            }
            (GOAL_CAST_CALAMITY, BodySnapshot::Calamity(c)) => {
                return i64::from(crate::units::calamity::load_state(c, goal, &mut h))
            }
            (GOAL_GATHER, BodySnapshot::Gather(g)) => {
                return i64::from(crate::units::gather::load_state(g, goal, &mut h))
            }
            (GOAL_LOCATION, BodySnapshot::Location(l)) => {
                return i64::from(crate::units::location::load_state(l, goal, version, &mut h))
            }
            _ => {}
        }
    }
    run_kind_in(owner, dispatch, goal, targets, io, host)
}

fn run_kind_in(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    dispatch: (GoalAction, u8),
    goal: u64,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
    table: &EeUnitsGoalHost,
) -> i64 {
    let (op, kind) = dispatch;
    let (a, b) = targets;
    let mut h = OpHost::with_owner(table, owner);
    if op == GoalAction::UnfinishedFarm {
        return crate::units::world::unfinished_farm(&mut h, a) as i64;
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
        return crate::combat::goal_dispatch::run_combat_goal((op, kind), goal, (a, b), io, table);
    }
    // the base goal's answers for the classes that keep them
    if kind != GOAL_UNLOAD_TRANSPORT
        && kind != GOAL_LOAD_TRANSPORT
        && kind != GOAL_LOAD_GARRISON
        && kind != GOAL_BUILD_REPAIR
        && kind != GOAL_GATHER
    {
        match op {
            GoalAction::MaxPathAttempts => return 3,
            GoalAction::Suits => return 1,
            _ => {}
        }
    }
    match kind {
        GOAL_LOCATION => crate::units::location::body(op, goal, a, b, io, &mut h),
        GOAL_PATROL => crate::units::patrol::body(op, goal, a, b, io, &mut h),
        GOAL_CAST_CALAMITY => crate::units::calamity::body(op, goal, a, b, io, &mut h),
        GOAL_EXPLORE => match owner {
            Some(owner) => crate::units::explore::body(op, goal, a, b, io, &mut ScopedExploreHost { host: h, owner }),
            None => crate::units::explore::body(op, goal, a, b, io, &mut h),
        },
        GOAL_UNLOAD_TRANSPORT => crate::units::unload::body_in(owner, op, goal, (a, b), io, &mut h),
        GOAL_LOAD_TRANSPORT | GOAL_LOAD_GARRISON => crate::units::load::body(op, kind, goal, a, b, io, &mut h),
        GOAL_BUILD_REPAIR => crate::units::build::body(op, goal, a, b, io, &mut h),
        GOAL_GATHER => crate::units::gather::body(op, goal, a, b, io, &mut h),
        _ => 0,
    }
}

/// `%08lx` of an `unsigned long`
pub fn hex8(value: u32) -> String {
    format!("{value:08x}")
}

impl crate::units::gather_world::GatherWorldHost for OpHost<'_> {
    fn start_only(&mut self, unit: u64, action: i64) {
        self.op_ints(GoalOp::StartAction, unit, 0, &[action, 1]);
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
        let mut io = EeUnitsGoalIo { list: taken.to_vec(), ..Default::default() };
        io.i[0] = i64::from(range);
        io.i[1] = i64::from(kind);
        io.i[2] = i64::from(farms);
        io.i[3] = resource as i64;
        self.call(GoalOp::ResourceOfKind, unit, center, &mut io) as u64
    }
    fn mine_full(&mut self, player: u64, resource: u64) -> bool {
        super::step::UnitStep::live(resource, |step| step.mine_full(player))
    }
    fn open_spot(&mut self, worker: u64, resource: u64, space: super::gather_world::GatherSpace) -> bool {
        super::step::UnitStep::live(resource, |step| step.open_spot(worker, space))
    }
    fn gather_owner(&mut self, unit: u64) -> (u64, std::sync::Arc<ee_base::random::RandomStream>) {
        read_unit_for(self.owner, unit, |world, u| {
            (u.player_in(world).map_or(0, |p| p.handle()), world.shared.random.clone())
        })
    }
    fn shuffle_units(&mut self, units: &mut [u64], random: &ee_base::random::RandomStream) {
        crate::units::uu_direct::ai_random_shuffle(units, |lo, hi| random.generate_int(lo, hi));
    }
    fn squared_distance_to_unit(&mut self, complex: u64, other: u64) -> f32 {
        crate::units::unit_geom::distance_squared_to_unit_of_for_owner(self.owner, complex, other)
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
        crate::units::rec::TileSource::Published(x.into(), y.into()).unit_handles()
    }
    fn passable_by(&mut self, unit: u64, by: u64) -> bool {
        crate::units::uu_direct::with_game(|g| g.passable_by(unit, by))
    }
}

#[cfg(test)]
mod work_site_tests {
    use super::*;

    #[test]
    fn site_uses_the_first_part_and_only_owned_players_report_human() {
        let mut world = crate::World::new();
        let owner = crate::ids::PlayerId::new(1).unwrap();
        let mut human = Box::new(crate::world::Player::new());
        human.kind.mKind = crate::units::player_kind::EeUnitsPlayerKindTag::Human;
        world.stage_player(owner, human.as_handle() as usize);
        let (first, first_handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let (second, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        for id in [first, second] {
            world.units_mut().get_mut(id).unwrap().rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        }
        let target = world.units_mut().get_mut(second).unwrap();
        target.rts.mPlayer = Some(owner);
        target.unit.mComplexUnit = Some(second);
        target.complex.mPreviousPart = Some(first);
        let view = crate::world::UnitView::from_world_handle(&world, handle).unwrap();
        assert_eq!(work_site_in(&world, &view).outer, first_handle);
        assert!(!build_unit_in(&world, &view, false).human);
        world.set_player(owner, human);
        let view = crate::world::UnitView::from_world_handle(&world, handle).unwrap();
        assert!(build_unit_in(&world, &view, false).human);
        assert!(!build_unit_in(&world, &view, true).human);
    }
}

#[cfg(test)]
mod archive_tests {
    use super::*;
    use crate::units::location::EeUnitsLocationGoal;
    use crate::world::{goal::Goals, GoalKind};

    #[test]
    fn body_load_starts_from_the_live_state_after_base_field_callbacks() {
        let mut arena = Goals::new();
        let id = arena.alloc(GOAL_LOCATION, true, 0);
        let handle = id.to_raw();
        arena.set_kind_state(handle, GoalKind::Location(EeUnitsLocationGoal::default()));
        let base = GoalBase { action: 14, id: 77, ..Default::default() };
        // A stream callback can update the live goal between the initial
        // dispatch and the last base field. Older versions omit some fields.
        let updated = EeUnitsLocationGoal { forced_move: true, location: [9., -7., 3.], ..Default::default() };
        arena.set_kind_state(handle, GoalKind::Location(updated));
        let start = GoalUpdate::Restore(base).apply_in(&mut arena, handle);
        assert!(matches!(start,GoalEffect::Restored(BodySnapshot::Location(location)) if location==updated));
        let record = arena.get(id).unwrap();
        assert!(record.is_active);
        assert_eq!(record.id, 77);
        arena.remove(id);
        let replacement = arena.alloc(GOAL_LOCATION, false, 0);
        let current_id = arena.get(replacement).unwrap().id;
        assert!(matches!(
            GoalUpdate::Restore(base).apply_in(&mut arena, handle),
            GoalEffect::Restored(BodySnapshot::Other)
        ));
        assert_eq!(arena.get(replacement).unwrap().id, current_id);
    }
}
