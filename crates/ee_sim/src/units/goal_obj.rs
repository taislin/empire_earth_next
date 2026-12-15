//! Goal keys encode generational IDs in the world's goal arena. The arena owns both
//! the base fields and the kind-specific state. Release each arena borrow before
//! invoking a host callback, including destruction and cloning.
// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::rust_goal::GoalAction;
#[cfg(test)]
use crate::units::rust_goal::GoalOp;

use crate::units::gather::GOAL_GATHER;

use crate::units::location::GOAL_LOCATION;
use crate::units::rust_goal::{EeUnitsGoalContext, EeUnitsGoalHost, EeUnitsGoalIo, GoalEffect, GoalUpdate};
use crate::world::goal::Goals;
use crate::world::state::World;

/// Runs `f` with a mutable borrow of the simulation's [`Goals`] arena.
#[cfg(test)]
pub(super) fn with_goals_mut<R>(f: impl FnOnce(&mut Goals) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(w.goals_mut()))
}

/// A goal object's `mKind` in `w` (0 for none/stale).
pub fn goal_kind_at_in(w: &World, goal: usize) -> u8 {
    w.goals().get_raw(goal as u64).map_or(0, |x| x.kind)
}

/// A goal object's `mKind` (0 for none/stale).
pub fn goal_kind_at(goal: usize) -> u8 {
    goal_base(goal as u64).map_or(0, |base| base.kind)
}

/// A goal object's `mID` in `w` (0 for none/stale).
pub fn goal_id_at_in(w: &World, goal: usize) -> u32 {
    w.goals().get_raw(goal as u64).map_or(0, |x| x.id)
}

/// A goal object's `mB1C` flag in `w` (false for none/stale).
pub fn goal_b1c_in(w: &World, goal: u64) -> bool {
    w.goals().get_raw(goal).is_some_and(|x| x.b1c)
}

/// A goal object's `mB1C` flag (false for none/stale).
pub fn goal_b1c(goal: u64) -> bool {
    goal_base(goal).is_some_and(|base| base.b1c)
}

/// A goal object's `mB1D` flag in `w` (false for none/stale).
pub fn goal_b1d_in(w: &World, goal: u64) -> bool {
    w.goals().get_raw(goal).is_some_and(|x| x.b1d)
}

/// Sets a goal object's `mB1D` flag in `w`.
pub fn goal_set_b1d_in(w: &mut World, goal: u64, value: bool) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.b1d = value;
    }
}

/// A goal object's `mPathAttempts` in `w` (0 for none/stale).
pub fn goal_path_attempts_in(w: &World, goal: u64) -> i32 {
    w.goals().get_raw(goal).map_or(0, |x| x.path_attempts)
}

/// A goal object's `mPathAttempts` (0 for none/stale).
pub fn goal_path_attempts(goal: u64) -> i32 {
    goal_base(goal).map_or(0, |base| base.path_attempts)
}

/// Sets a goal object's `mPathAttempts` in `w`.
pub fn goal_set_path_attempts_in(w: &mut World, goal: u64, value: i32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.path_attempts = value;
    }
}

/// A restart updates the command and path attempts on the same generation.
/// Only attack goals implement the extra reset, clearing their sidestep count.
/// This is a local field edit, so don't dispatch another read and write.
pub(super) fn update_attempts(goals: &mut Goals, goal: u64, value: i32, action: Option<u32>, has_host: bool) {
    let Some(g) = goals.get_raw_mut(goal) else { return };
    if let Some(action) = action {
        g.action = action;
    }
    g.path_attempts = value;
    if value == 0 && has_host && g.kind == crate::combat::goal_dispatch::GOAL_ATTACK_UNIT {
        match &mut g.state {
            crate::world::GoalKind::AttackUnit(attack) => attack.sidestep = 0,
            _ => g.state = crate::world::GoalKind::AttackUnit(Default::default()),
        }
    }
}

/// Adds `delta` (wrapping) to a goal object's `mPathAttempts` in `w`.
pub fn goal_add_path_attempts_in(w: &mut World, goal: u64, delta: i32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.path_attempts = x.path_attempts.wrapping_add(delta);
    }
}

/// A goal object's `mIsActive` flag in `w` (false for none/stale).
pub fn goal_is_active_in(w: &World, goal: u64) -> bool {
    w.goals().get_raw(goal).is_some_and(|x| x.is_active)
}

/// A goal object's `mStartTime` in `w` (0 for none/stale).
pub fn goal_start_time_in(w: &World, goal: u64) -> u32 {
    w.goals().get_raw(goal).map_or(0, |x| x.start_time)
}

/// A goal object's `mCreationTime` in `w` (0 for none/stale).
pub fn goal_creation_time_in(w: &World, goal: u64) -> u32 {
    w.goals().get_raw(goal).map_or(0, |x| x.creation_time)
}

/// A goal object's `mCreationTime` (0 for none/stale).
pub fn goal_creation_time(goal: u64) -> u32 {
    goal_base(goal).map_or(0, |base| base.creation_time)
}

/// Sets a goal object's `mAction` in `w`.
pub fn goal_set_action_in(w: &mut World, goal: u64, value: u32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.action = value;
    }
}

/// Sets a goal object's `mStartTime` in `w`.
pub fn goal_set_start_time_in(w: &mut World, goal: u64, value: u32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.start_time = value;
    }
}

/// A unit action starts its current goal at the time read from the same World.
pub(super) fn start_current(world: &mut World, unit: u64) {
    let Some(goal) = world.units().get_by_handle(unit).and_then(|u| u.complex.mGoalState) else { return };
    let now = crate::world::WorldView::from_world(world).map_or(0, |w| w.game_time() as u32);
    goal_set_start_time_in(world, goal.to_raw(), now);
}

/// Sets a goal object's `mID` in `w`.
pub fn goal_set_id_in(w: &mut World, goal: u64, value: u32) {
    if let Some(x) = w.goals_mut().get_raw_mut(goal) {
        x.id = value;
    }
}

/// Sets a goal object's `mID`.
#[cfg(test)]
pub fn goal_set_id(goal: u64, value: u32) {
    with_goals_mut(|g| {
        if let Some(x) = g.get_raw_mut(goal) {
            x.id = value;
        }
    });
}

/// Snapshot of a goal's base fields (for queries and tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoalBaseSnapshot {
    pub is_active: bool,
    pub kind: u8,
    /// `mAction` (the action the goal starts: `kActionIdle` when made)
    pub action: u32,
    pub start_time: u32,
    pub creation_time: u32,
    /// `mID`: the goal's number (`sGoalCounter`'s value when made)
    pub id: u32,
    pub path_attempts: i32,
    pub b1c: bool,
    pub b1d: bool,
}

/// Returns a copy of a live goal's base fields from `w`, if present.
pub fn goal_base_in(w: &World, goal: u64) -> Option<GoalBaseSnapshot> {
    w.goals().get_raw(goal).map(snapshot)
}

fn snapshot(x: &crate::world::goal::Goal) -> GoalBaseSnapshot {
    GoalBaseSnapshot {
        is_active: x.is_active,
        kind: x.kind,
        action: x.action,
        start_time: x.start_time,
        creation_time: x.creation_time,
        id: x.id,
        path_attempts: x.path_attempts,
        b1c: x.b1c,
        b1d: x.b1d,
    }
}

/// Copy the base flags and fixed fields from the same generation. A caller
/// crossing a host callback must refresh this snapshot. Passenger manifests
/// and exploration sets are never copied for base or movement queries.
#[derive(Default)]
pub(super) struct GoalOrder {
    service: Option<GoalServiceFn>,
    pub base: Option<GoalBaseSnapshot>,
    pub body: crate::units::rust_goal::BodySnapshot,
}

impl GoalOrder {
    #[cfg(not(test))]
    #[inline]
    fn read(goal: u64) -> Self {
        use crate::world::game_hooks::GameWorld;
        let owner: &dyn GameWorld = &crate::astar::world_view::RegisteredWorld;
        owner.inspect(|world| Self::read_in(world.goals(), goal))
    }

    #[cfg(test)]
    #[inline]
    fn read(goal: u64) -> Self {
        crate::world::game_hooks::with_world(|world| Self::read_in(world.goals(), goal))
    }

    #[inline]
    pub(super) fn read_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) -> Self {
        match owner {
            Some(owner) => owner.inspect(|world| Self::read_in(world.goals(), goal)),
            None => Self::read(goal),
        }
    }

    fn from_record(record: &crate::world::Goal) -> Self {
        Self {
            service: None,
            base: Some(snapshot(record)),
            body: crate::units::rust_goal::BodySnapshot::from_state(&record.state),
        }
    }

    #[inline]
    pub(super) fn read_in(goals: &Goals, goal: u64) -> Self {
        if let Some(record) = goals.get_raw(goal) {
            return Self { service: goals.service, ..Self::from_record(record) };
        }
        // Standalone replay goals can have a body without an arena record.
        #[cfg(test)]
        if let Some(state) = goals.kind_state(goal) {
            return Self {
                service: goals.service,
                base: None,
                body: crate::units::rust_goal::BodySnapshot::from_state(state),
            };
        }
        Self { service: goals.service, ..Self::default() }
    }

    pub(super) fn auto_waypoint(&self) -> Option<bool> {
        self.base.filter(|b| b.kind == GOAL_LOCATION).map(|_| self.body.location().auto_waypoint)
    }
}

/// Returns a copy of a live goal's base fields, if present.
#[inline]
pub fn goal_base(goal: u64) -> Option<GoalBaseSnapshot> {
    crate::ids::GoalId::from_raw(goal)?;
    GoalOrder::read(goal).base
}

/// `kActionIdle`
#[cfg(test)]
const ACTION_IDLE: u32 = 5000;

/// Allocates a new goal in `w` stamped with `time`.
pub fn goal_new_in(w: &mut World, kind: u8, arg: bool, time: u32) -> u64 {
    w.goals_mut().alloc(kind, arg, time).to_raw()
}

/// `EEUnitGoal(inKind, inArg)` (0x23c375): an active, idle goal of `kind` with the next id, stamped with the game
/// time, its kind's state not made yet (the kinds' `NEW_*` operations make it). Its generational handle.
pub fn goal_new(kind: u8, arg: bool) -> u64 {
    goal_new_for(None, kind, arg)
}

pub(super) fn goal_new_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, kind: u8, arg: bool) -> u64 {
    GoalSeed::Bare(kind).allocate_for(owner, arg).expect("a resolved goal needs no targets")
}

/// Constructors with no external callbacks initialize the arena record at
/// allocation. The others need an address before they can acquire references.
pub(super) enum GoalSeed {
    Bare(u8),
    Ground([f32; 3]),
    Location(crate::units::location::EeUnitsLocationGoal),
    Explore,
    Patrol,
    Saved(u8),
}

impl GoalSeed {
    pub(super) fn insert_in(self, world: &mut World, arg: bool, registered: bool) -> Option<u64> {
        use crate::units::rust_goal::{GOAL_EXPLORE, GOAL_PATROL};
        use crate::world::GoalKind;
        let loading = matches!(self, Self::Saved(_));
        let (kind, state) = match self {
            Self::Bare(kind) => (kind, GoalKind::Empty),
            Self::Ground(point) => (
                crate::combat::goal_dispatch::GOAL_ATTACK_GROUND,
                GoalKind::AttackGround(crate::combat::goal_objects::GroundGoal { target: point.map(f32::to_bits) }),
            ),
            Self::Location(record) => (GOAL_LOCATION, GoalKind::Location(record)),
            Self::Explore => (GOAL_EXPLORE, GoalKind::Explore(Default::default())),
            Self::Patrol => (GOAL_PATROL, crate::units::goal_calls::empty_goal(world, GOAL_PATROL, registered)?),
            Self::Saved(kind) => (kind, crate::units::goal_calls::empty_goal(world, kind, registered)?),
        };
        let time = crate::world::WorldView::from_world(world).map_or(0, |view| view.game_time() as u32);
        let goal = goal_new_in(world, kind, arg, time);
        let goals = world.goals_mut();
        if registered && !matches!(state, GoalKind::Empty) {
            goals.set_kind_state(goal, state);
        }
        if loading {
            goals.return_load_id(goal);
        }
        Some(goal)
    }
}

/// The arena owner binds a service once, alongside the mutation. Only
/// owned callback inputs may leave the borrow. Dispatch happens afterwards
/// even when a constructor or a reference release re-enters the same arena.
pub(super) trait GoalMutation: Sized {
    type Pending;
    fn prepare_in(self, world: &mut World, registered: bool) -> Self::Pending;

    fn bind_in(self, world: &mut World) -> (Option<GoalServiceFn>, Self::Pending) {
        let service = world.goals().service;
        (service, self.prepare_in(world, service.is_some()))
    }

    #[cfg(not(test))]
    fn commit(self) -> (Option<GoalServiceFn>, Self::Pending) {
        use crate::world::game_hooks::GameWorld;
        let owner: &dyn GameWorld = &crate::astar::world_view::RegisteredWorld;
        owner.update(|world| self.bind_in(world))
    }

    #[cfg(test)]
    fn commit(self) -> (Option<GoalServiceFn>, Self::Pending) {
        crate::world::game_hooks::with_world_mut(|world| self.bind_in(world))
    }

    fn commit_for(
        self,
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    ) -> (Option<GoalServiceFn>, Self::Pending) {
        match owner {
            Some(owner) => owner.update(|world| self.bind_in(world)),
            None => self.commit(),
        }
    }
}

impl GoalMutation for (GoalSeed, bool) {
    type Pending = Option<u64>;
    fn prepare_in(self, world: &mut World, registered: bool) -> Self::Pending {
        self.0.insert_in(world, self.1, registered)
    }
}
impl GoalSeed {
    pub(super) fn allocate(self, arg: bool) -> Option<u64> {
        self.allocate_for(None, arg)
    }

    pub(super) fn allocate_for(
        self,
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        arg: bool,
    ) -> Option<u64> {
        (self, arg).commit_for(owner).1
    }
}

impl GoalMutation for (u64, GoalUpdate) {
    type Pending = GoalEffect;
    fn prepare_in(self, world: &mut World, registered: bool) -> Self::Pending {
        let (goal, update) = self;
        let edit = if !registered && matches!(update, GoalUpdate::Delete) { GoalUpdate::FreeSlot } else { update };
        edit.apply_in(world.goals_mut(), goal)
    }
}

/// Supplied by the owner of a goal arena. Copy it alongside the prepared
/// operation so game callbacks run after releasing the arena borrow.
pub type GoalServiceFn = fn(crate::units::rust_goal::GoalService<'_>) -> i64;

/// The typed calls of a C++ `FSFile` the goals make ([`ee_base::fs::cppfile::CppFile`]; a test file in the tests).
pub trait GoalFile {
    fn is_open(&mut self) -> bool;
    fn write_u32(&mut self, v: u32) -> i32;
    fn write_i32(&mut self, v: i32) -> i32;
    fn write_f32(&mut self, v: f32) -> i32;
    fn write_bool(&mut self, v: bool) -> i32;
    fn read_u32(&mut self, v: &mut u32) -> i32;
    fn read_i32(&mut self, v: &mut i32) -> i32;
    fn read_f32(&mut self, v: &mut f32) -> i32;
    fn read_bool(&mut self, v: &mut bool) -> i32;
}

impl GoalFile for ee_base::fs::cppfile::CppFile {
    fn is_open(&mut self) -> bool {
        ee_base::fs::cppfile::CppFile::is_open(self)
    }
    fn write_u32(&mut self, v: u32) -> i32 {
        ee_base::fs::FsWrite::write_u32(self, v)
    }
    fn write_i32(&mut self, v: i32) -> i32 {
        ee_base::fs::cppfile::CppFile::write_i32(self, v)
    }
    fn write_f32(&mut self, v: f32) -> i32 {
        ee_base::fs::cppfile::CppFile::write_f32(self, v)
    }
    fn write_bool(&mut self, v: bool) -> i32 {
        ee_base::fs::cppfile::CppFile::write_bool(self, v)
    }
    fn read_u32(&mut self, v: &mut u32) -> i32 {
        ee_base::fs::FsFile::read_u32(self, v)
    }
    fn read_i32(&mut self, v: &mut i32) -> i32 {
        ee_base::fs::cppfile::CppFile::read_i32(self, v)
    }
    fn read_f32(&mut self, v: &mut f32) -> i32 {
        ee_base::fs::cppfile::CppFile::read_f32(self, v)
    }
    fn read_bool(&mut self, v: &mut bool) -> i32 {
        ee_base::fs::cppfile::CppFile::read_bool(self, v)
    }
}

/// No callback separates allocation from initialization. Dispatch with the
/// allocated kind, leaving all world borrows behind before the constructor.
pub(super) fn construct_goal_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    spec: (u8, bool),
    action: GoalAction,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
) -> u64 {
    let (kind, arg) = spec;
    let (service, goal) = (GoalSeed::Bare(kind), arg).commit_for(owner);
    let goal = goal.expect("a resolved goal needs no targets");
    initialize_for_owner(owner, service, goal, kind, action, targets, io);
    goal
}

#[cfg(not(test))]
pub(super) fn initialize(
    service: Option<GoalServiceFn>,
    goal: u64,
    kind: u8,
    action: GoalAction,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
) {
    initialize_for_owner(None, service, goal, kind, action, targets, io);
}

pub(super) fn initialize_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    service: Option<GoalServiceFn>,
    goal: u64,
    kind: u8,
    action: GoalAction,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
) {
    if let Some(op) = service {
        let host = EeUnitsGoalHost { context: EeUnitsGoalContext::default(), op };
        crate::units::rust_goal::run_goal_in(owner, (action, kind), goal, targets, io, &host);
    }
}

enum Dispatch {
    Manifest(crate::units::load::ManifestRead, std::sync::Arc<crate::units::load::Load>),
    Unload(crate::units::unload::Unload),
    Explore(crate::units::explore::ExploreRead),
    Kind(u8),
    Build(crate::units::build::BuildRead, crate::units::build::Build),
    Patrol(crate::units::patrol::PatrolRead, crate::units::patrol::Patrol),
    Calamity(crate::units::calamity::CastRead, crate::units::calamity::Cast),
    Archive(u8, crate::units::rust_goal::GoalBase),
    Gather(crate::units::gather::GatherRead, crate::units::gather::Gather),
    Location(crate::units::location::LocationRead, crate::units::location::EeUnitsLocationGoal),
}

fn resolve_dispatch(record: Option<&crate::world::Goal>, action: GoalAction) -> Dispatch {
    record.map(GoalOrder::from_record).unwrap_or_default().dispatch(action)
}

impl GoalOrder {
    fn dispatch(self, action: GoalAction) -> Dispatch {
        use crate::units::rust_goal::BodySnapshot;
        let Some(record) = self.base else { return Dispatch::Kind(0) };
        if matches!(action, GoalAction::Save | GoalAction::Load)
            && record.kind != crate::units::rust_goal::GOAL_HEAL_UNIT
        {
            return Dispatch::Archive(record.kind, record.into());
        }
        match (record.kind, self.body) {
            (crate::units::build::GOAL_BUILD_REPAIR, BodySnapshot::Build(b)) => {
                if let Some(read) = crate::units::build::BuildRead::for_action(action) {
                    return Dispatch::Build(read, b);
                }
            }
            (crate::units::rust_goal::GOAL_PATROL, BodySnapshot::Patrol(p)) => {
                if let Some(read) = crate::units::patrol::PatrolRead::for_action(action) {
                    return Dispatch::Patrol(read, p);
                }
            }
            (crate::units::rust_goal::GOAL_CAST_CALAMITY, BodySnapshot::Calamity(c)) => {
                if let Some(read) = crate::units::calamity::CastRead::for_action(action) {
                    return Dispatch::Calamity(read, c);
                }
            }
            (GOAL_GATHER, BodySnapshot::Gather(g)) => {
                if let Some(read) = crate::units::gather::GatherRead::for_action(action) {
                    return Dispatch::Gather(read, g);
                }
            }
            (GOAL_LOCATION, BodySnapshot::Location(l)) => {
                if let Some(read) = crate::units::location::LocationRead::for_action(action) {
                    return Dispatch::Location(read, l);
                }
            }
            (crate::units::rust_goal::GOAL_UNLOAD_TRANSPORT, BodySnapshot::Unload(u))
                if matches!(
                    action,
                    GoalAction::Clone
                        | GoalAction::Checksum
                        | GoalAction::Dump
                        | GoalAction::DebugLine
                        | GoalAction::DebugText
                        | GoalAction::Location
                        | GoalAction::Destination
                        | GoalAction::Start
                        | GoalAction::Repair
                        | GoalAction::Evaluate
                        | GoalAction::ReplaceUnit
                        | GoalAction::Suits
                        | GoalAction::UnloadSetTransport
                        | GoalAction::UnloadCanUnload
                        | GoalAction::UnloadForgetTransport
                        | GoalAction::UnloadSetDestination
                        | GoalAction::UnloadFields
                ) =>
            {
                return Dispatch::Unload(u);
            }
            (
                crate::units::load::GOAL_LOAD_TRANSPORT | crate::units::load::GOAL_LOAD_GARRISON,
                BodySnapshot::Load(l),
            ) => {
                if let Some(read) = crate::units::load::ManifestRead::for_action(action) {
                    return Dispatch::Manifest(read, l);
                }
            }
            (crate::units::rust_goal::GOAL_EXPLORE, BodySnapshot::Explore(search)) => {
                if let Some(read) = search.prepare(action) {
                    return Dispatch::Explore(read);
                }
            }
            _ => {}
        }
        Dispatch::Kind(record.kind)
    }
}

/// Keep the saved goal identity even when its generation has expired. Callers
/// take only owned condition fields or a prepared operation out of the borrow.
pub(super) struct GoalLink<'w> {
    service: Option<GoalServiceFn>,
    pub handle: u64,
    pub record: Option<&'w crate::world::Goal>,
}

impl<'w> GoalLink<'w> {
    pub(super) fn read(world: &'w World, id: Option<crate::ids::GoalId>) -> Self {
        Self {
            service: world.goals().service,
            handle: id.map_or(0, crate::ids::GoalId::to_raw),
            record: id.and_then(|id| world.goals().get(id)),
        }
    }

    pub(super) fn is_kind(&self, kind: crate::unit_ids::EEUnitGoalKind) -> bool {
        self.record.is_some_and(|record| record.kind == kind as u8)
    }

    /// GatherFields returns the held object without making callbacks. A
    /// standalone arena without the goal service still returns zero.
    pub(super) fn gather_resource(&self) -> u64 {
        match self.record.map(|g| &g.state) {
            Some(crate::world::GoalKind::Gather(gather)) if self.service.is_some() => gather.handles().0,
            _ => 0,
        }
    }

    pub(super) fn movement(&self) -> Option<crate::units::location::EeUnitsLocationGoal> {
        self.record.and_then(crate::units::location::movement_of)
    }

    pub(super) fn prepare(&self, action: GoalAction) -> GoalCall {
        GoalCall::from_record(self.service, self.handle, action, self.record)
    }
}

impl crate::units::step::UnitStep<'_> {
    pub(super) fn current_goal_call(self, action: GoalAction) -> GoalCall {
        let goal = self.key.and_then(|id| self.world.units().get(id)).and_then(|unit| unit.complex.mGoalState);
        GoalLink::read(self.world, goal).prepare(action)
    }
}

/// A single operation resolved alongside its owner's goal link. Consume it
/// immediately after releasing the world, before any intervening host call.
pub(super) struct GoalCall {
    service: Option<GoalServiceFn>,
    goal: u64,
    action: GoalAction,
    dispatch: Dispatch,
}

impl GoalCall {
    /// SetOwner on an attack changes only its attacker. Other handlers
    /// (notably a calamity) can release references and must run after the borrow.
    pub(super) fn bind_owner(goals: &mut Goals, goal: u64, owner: u64) -> Option<Self> {
        use crate::world::GoalKind;
        let service = goals.service?;
        let record = goals.get_raw_mut(goal);
        if let Some(attack) = record.filter(|g| g.kind == crate::combat::goal_dispatch::GOAL_ATTACK_UNIT) {
            match &mut attack.state {
                GoalKind::AttackUnit(state) => state.attacker = owner,
                state => {
                    *state = GoalKind::AttackUnit(crate::combat::goal_attack::EeCombatAttackGoal {
                        attacker: owner,
                        ..Default::default()
                    })
                }
            }
            return None;
        }
        Some(Self::from_record(Some(service), goal, GoalAction::SetOwner, goals.get_raw(goal)))
    }

    pub(super) fn from_record(
        service: Option<GoalServiceFn>,
        goal: u64,
        action: GoalAction,
        record: Option<&crate::world::Goal>,
    ) -> Self {
        Self { service, goal, action, dispatch: resolve_dispatch(record, action) }
    }

    #[cfg(not(test))]
    pub(super) fn invoke(self, targets: (u64, u64)) -> i64 {
        self.invoke_for_owner(None, targets)
    }

    pub(super) fn invoke_for_owner(
        self,
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        targets: (u64, u64),
    ) -> i64 {
        let Some(op) = self.service else { return 0 };
        let host = EeUnitsGoalHost { context: EeUnitsGoalContext::default(), op };
        self.run_in(owner, targets, &mut EeUnitsGoalIo::default(), &host)
    }

    pub(crate) fn invoke_in(self, owner: &dyn crate::world::game_hooks::GameWorld, targets: (u64, u64)) -> i64 {
        self.invoke_for_owner(Some(owner), targets)
    }

    fn run_in(
        self,
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        targets: (u64, u64),
        io: &mut EeUnitsGoalIo,
        host: &EeUnitsGoalHost,
    ) -> i64 {
        use crate::units::rust_goal::{run_goal_in, run_record_in, OpHost, ScopedExploreHost};
        let mut scoped = OpHost::with_owner(host, owner);
        match self.dispatch {
            Dispatch::Kind(kind) => run_goal_in(owner, (self.action, kind), self.goal, targets, io, host),
            Dispatch::Archive(kind, base) => {
                run_record_in(owner, (self.action, kind), self.goal, targets, io, host, base)
            }
            Dispatch::Build(read, b) => read.run(b, self.goal, targets, io, &mut scoped),
            Dispatch::Patrol(read, p) => read.run(p, targets, io, &mut scoped),
            Dispatch::Calamity(read, c) => read.run(c, targets, io, &mut scoped),
            Dispatch::Manifest(read, load) => read.run(&load, targets, io, &mut scoped),
            Dispatch::Unload(u) => u.run_in(owner, self.action, self.goal, targets, io, &mut scoped),
            Dispatch::Explore(read) => match owner {
                Some(owner) => {
                    read.run(targets, io, &mut ScopedExploreHost { host: OpHost::with_owner(host, Some(owner)), owner })
                }
                None => read.run(targets, io, &mut scoped),
            },
            Dispatch::Gather(read, g) => read.run(g, targets, io, &mut scoped),
            Dispatch::Location(read, l) => read.run(l, targets, io, &mut scoped),
        }
    }
}

fn prepare_call_from_order(order: GoalOrder, goal: u64, action: GoalAction) -> (u8, u32, GoalCall) {
    let (kind, id) = order.base.map_or((0, 0), |g| (g.kind, g.id));
    (kind, id, GoalCall { service: order.service, goal, action, dispatch: order.dispatch(action) })
}

/// Resolve the goal number and the operation against the same generation.
/// A capture writes the number even if no host can answer the operation.
fn prepare_call_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
    action: GoalAction,
) -> (u8, u32, GoalCall) {
    prepare_call_from_order(GoalOrder::read_for(owner, goal), goal, action)
}

#[cfg(not(test))]
pub(super) fn capture_location(goal: u64) -> (u8, u32, [f32; 3]) {
    let (kind, id, call) = prepare_call_for_owner(None, goal, GoalAction::Location);
    (kind, id, call.location_for_owner(None))
}

#[cfg(not(test))]
pub fn capture_location_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> (u8, u32, [f32; 3]) {
    let (kind, id, call) = prepare_call_for_owner(Some(owner), goal, GoalAction::Location);
    (kind, id, call.location_for_owner(Some(owner)))
}

#[cfg(not(test))]
impl GoalCall {
    pub(super) fn location(self) -> [f32; 3] {
        self.location_for_owner(None)
    }

    pub(super) fn location_for_owner(self, owner: Option<&dyn crate::world::game_hooks::GameWorld>) -> [f32; 3] {
        self.point_for_owner(owner, [0.; 3])
    }
}

impl GoalCall {
    /// The dump seeds the output with the preceding point. Some actions
    /// only replace a subset of the three coordinates.
    pub(super) fn point(self, seed: [f32; 3]) -> [f32; 3] {
        self.point_for_owner(None, seed)
    }

    pub(super) fn point_for_owner(
        self,
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        seed: [f32; 3],
    ) -> [f32; 3] {
        debug_assert!(matches!(self.action, GoalAction::Location | GoalAction::CalamityTargetLocation));
        let mut io = EeUnitsGoalIo::default();
        io.f[..3].copy_from_slice(&seed);
        if let Some(op) = self.service {
            let host = EeUnitsGoalHost { context: EeUnitsGoalContext::default(), op };
            self.run_in(owner, (0, 0), &mut io, &host);
        }
        [io.f[0], io.f[1], io.f[2]]
    }
}

fn dispatch_goal(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    action: GoalAction,
    goal: u64,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
    context: EeUnitsGoalContext,
) -> i64 {
    let (_, _, call) = prepare_call_for_owner(owner, goal, action);
    let Some(op) = call.service else { return 0 };
    let host = EeUnitsGoalHost { context, op };
    call.run_in(owner, targets, io, &host)
}

/// Runs one body of `goal` in `owner` with the goal arena's service and a default `EeUnitsGoalIo`.
pub fn invoke_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    goal: u64,
    action: GoalAction,
    targets: (u64, u64),
) -> i64 {
    let mut local = EeUnitsGoalIo::default();
    invoke_io_in(owner, goal, action, targets, &mut local)
}

/// Runs one body of `goal` in `owner` with the goal arena's service and a caller-owned `EeUnitsGoalIo`.
pub fn invoke_io_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    goal: u64,
    action: GoalAction,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
) -> i64 {
    invoke_io_for_owner(Some(owner), goal, action, targets, io)
}

pub(crate) fn invoke_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
    action: GoalAction,
    targets: (u64, u64),
) -> i64 {
    let mut local = EeUnitsGoalIo::default();
    invoke_io_for_owner(owner, goal, action, targets, &mut local)
}

pub(crate) fn invoke_io_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
    action: GoalAction,
    targets: (u64, u64),
    io: &mut EeUnitsGoalIo,
) -> i64 {
    io.list.clear();
    dispatch_goal(owner, action, goal, targets, io, EeUnitsGoalContext::default())
}

/// Runs one body of `goal` with the goal arena’s service and a default `EeUnitsGoalIo`.
pub fn invoke(goal: u64, action: GoalAction, targets: (u64, u64)) -> i64 {
    let mut local = EeUnitsGoalIo::default();
    invoke_io(goal, action, targets, &mut local)
}

/// Runs one body of `goal` with the goal arena’s service and a caller-owned `EeUnitsGoalIo`.
pub(crate) fn invoke_io(goal: u64, action: GoalAction, targets: (u64, u64), io: &mut EeUnitsGoalIo) -> i64 {
    invoke_io_for_owner(None, goal, action, targets, io)
}

pub(super) fn detach_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
) -> Option<crate::world::GoalKind> {
    match GoalUpdate::Detach.apply_for(owner, goal) {
        GoalEffect::Detached(state) => Some(state),
        GoalEffect::Done => None,
        _ => unreachable!("state removal cannot dispatch another destructor"),
    }
}

/// A detached reference owner stays alive until its callbacks return. Empty
/// non-combat goals have no reference to release. Combat destructors can
/// inspect live state, even when their specific body has not been installed.
pub(super) fn retire_in(goals: &mut Goals, goal: u64) -> GoalEffect {
    use crate::units::{
        build::GOAL_BUILD_REPAIR,
        load::{GOAL_LOAD_GARRISON, GOAL_LOAD_TRANSPORT},
        rust_goal::{GOAL_CAST_CALAMITY, GOAL_EXPLORE, GOAL_PATROL, GOAL_UNLOAD_TRANSPORT},
    };
    use crate::world::GoalKind;
    let Some(record) = goals.get_raw_mut(goal) else {
        return GoalEffect::Done;
    };
    match (record.kind, &record.state) {
        (GOAL_LOCATION | GOAL_EXPLORE, _)
        | (
            GOAL_BUILD_REPAIR
            | GOAL_LOAD_GARRISON
            | GOAL_LOAD_TRANSPORT
            | GOAL_UNLOAD_TRANSPORT
            | GOAL_CAST_CALAMITY
            | GOAL_GATHER
            | GOAL_PATROL,
            GoalKind::Empty,
        ) => {
            goals.remove_raw(goal);
            GoalEffect::Done
        }
        (GOAL_BUILD_REPAIR, GoalKind::Build(_))
        | (GOAL_LOAD_GARRISON | GOAL_LOAD_TRANSPORT, GoalKind::Load(_))
        | (GOAL_UNLOAD_TRANSPORT, GoalKind::Unload(_))
        | (GOAL_CAST_CALAMITY, GoalKind::Calamity(_))
        | (GOAL_GATHER, GoalKind::Gather(_))
        | (GOAL_PATROL, GoalKind::Patrol(_)) => GoalEffect::Detached(std::mem::take(&mut record.state)),
        (kind, _) => GoalEffect::Destroy(kind),
    }
}

/// The owner never holds the arena during a reference release. A callback
/// can inspect the base or delete and recycle its slot before deallocation.
pub(crate) fn delete_goal(goal: u64) {
    delete_goal_for_owner(None, goal);
}

pub(crate) fn delete_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) {
    delete_goal_for_owner(Some(owner), goal);
}

pub(crate) fn delete_goal_for_owner(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) {
    if goal == 0 {
        return;
    }
    let (service, effect) = (goal, GoalUpdate::Delete).commit_for(owner);
    if let Some(op) = service {
        PendingDelete { goal, op, effect }.finish_for_owner(owner);
    }
}

/// A reference release or combat destructor must run while the goal's
/// base is still visible, after releasing the world borrow.
pub(super) struct PendingDelete {
    goal: u64,
    op: GoalServiceFn,
    effect: GoalEffect,
}

impl PendingDelete {
    pub(super) fn prepare(world: &mut World, goal: u64) -> Option<Self> {
        let (service, effect) = (goal, GoalUpdate::Delete).bind_in(world);
        match effect {
            GoalEffect::Done => None,
            _ => Some(Self { goal, op: service?, effect }),
        }
    }

    pub(super) fn finish_for_owner(self, owner: Option<&dyn crate::world::game_hooks::GameWorld>) {
        use crate::units::rust_goal::{run_goal_in, OpHost};
        use crate::world::GoalKind;
        let Self { goal, op, effect } = self;
        let host = EeUnitsGoalHost { context: EeUnitsGoalContext::default(), op };
        match effect {
            GoalEffect::Done => return,
            GoalEffect::Detached(state) => {
                let mut h = OpHost::with_owner(&host, owner);
                match state {
                    GoalKind::Build(b) => crate::units::build::release(b, &mut h),
                    GoalKind::Gather(g) => crate::units::gather::release(g, &mut h),
                    GoalKind::Load(l) => crate::units::load::release(&l, &mut h),
                    GoalKind::Unload(u) => crate::units::unload::release(u, &mut h),
                    GoalKind::Calamity(c) => crate::units::calamity::release(c, &mut h),
                    GoalKind::Patrol(p) => crate::units::patrol::release(p, &mut h),
                    _ => unreachable!("only detached reference owners enter release"),
                }
            }
            GoalEffect::Destroy(kind) => {
                run_goal_in(owner, (GoalAction::Destroy, kind), goal, (0, 0), &mut EeUnitsGoalIo::default(), &host);
            }
            _ => unreachable!("goal retirement cannot edit a manifest or restore the base"),
        }
        match owner {
            Some(owner) => owner.update(|w| dealloc_in(w, goal)),
            None => dealloc(goal),
        }
    }
}

/// Only orders with no external references can be copied directly during
/// allocation. Exploration starts a fresh search, whereas movement preserves
/// all location flags (including formation and automatic waypoint).
fn copy_seed(record: &crate::world::Goal) -> Option<GoalSeed> {
    use crate::world::GoalKind;
    match (record.kind, &record.state) {
        (GOAL_LOCATION, GoalKind::Location(l)) => Some(GoalSeed::Location(*l)),
        (crate::units::rust_goal::GOAL_EXPLORE, _) => Some(GoalSeed::Explore),
        (crate::combat::goal_dispatch::GOAL_ATTACK_GROUND, GoalKind::AttackGround(g)) => {
            Some(GoalSeed::Ground(g.target.map(f32::from_bits)))
        }
        _ => None,
    }
}

/// Clone a goal with its original construction argument. Release the read
/// of the base fields before any constructor invokes its host.
pub fn clone_goal(goal: u64) -> u64 {
    clone_order_for_owner(None, goal, false)
}

/// Clone `goal` in `owner` with its original construction argument.
pub fn clone_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> u64 {
    clone_order_for_owner(Some(owner), goal, false)
}

pub(super) fn clone_goal_for_owner(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) -> u64 {
    clone_order_for_owner(owner, goal, false)
}

/// The unit host historically dispatched kind zero and a false argument
/// for missing goal handles, unlike the queue's clone which returns zero.
pub(super) fn clone_unit_order(goal: u64) -> u64 {
    clone_order_for_owner(None, goal, true)
}

pub fn clone_unit_order_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> u64 {
    clone_order_for_owner(Some(owner), goal, true)
}

struct CloneOrder {
    goal: u64,
    dispatch_missing: bool,
}

enum PreparedClone {
    Copied(u64),
    Dispatch(Dispatch, bool),
}

impl GoalMutation for CloneOrder {
    type Pending = Option<PreparedClone>;
    fn prepare_in(self, world: &mut World, registered: bool) -> Self::Pending {
        if !registered {
            return None;
        }
        let record = world.goals().get_raw(self.goal);
        if record.is_none() && !self.dispatch_missing {
            return None;
        }
        let arg = record.is_some_and(|r| r.b1c);
        if let Some(seed) = record.and_then(copy_seed) {
            return seed.insert_in(world, arg, registered).map(PreparedClone::Copied);
        }
        // Copy dispatch data before the reference-owning constructor can run.
        Some(PreparedClone::Dispatch(resolve_dispatch(record, GoalAction::Clone), arg))
    }
}

fn clone_order_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
    dispatch_missing: bool,
) -> u64 {
    let (service, prepared) = CloneOrder { goal, dispatch_missing }.commit_for(owner);
    match prepared {
        Some(PreparedClone::Copied(copy)) => copy,
        Some(PreparedClone::Dispatch(dispatch, arg)) => GoalCall { service, goal, action: GoalAction::Clone, dispatch }
            .invoke_for_owner(owner, (0, u64::from(arg)))
            as u64,
        None => 0,
    }
}

pub use crate::units::gather::{gather_units, gather_units_in};

/// One body (`GoalAction`) of `goal` with the goal arena’s service over `context` (a file body's context: the
/// goal queue's record loads and saves, goals.rs): its result.
pub(crate) fn call_in(op: GoalAction, goal: u64, a: u64, b: u64, context: EeUnitsGoalContext) -> i64 {
    call_for_owner(None, op, goal, (a, b), context)
}

pub(crate) fn call_for_owner(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    action: GoalAction,
    goal: u64,
    targets: (u64, u64),
    context: EeUnitsGoalContext,
) -> i64 {
    let mut io = EeUnitsGoalIo::default();
    dispatch_goal(owner, action, goal, targets, &mut io, context)
}

/// Deletes the goal `goal`: its kind's destroy (the references it holds dropped), then the object.
///
/// # Safety
/// `goal` is a live goal's handle, used by no one afterwards.
pub fn goal_delete(goal: u64) {
    delete_goal(goal);
}

/// Deletes `goal` in `owner`: its kind's destroy, then the object.
pub fn goal_delete_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) {
    delete_goal_in(owner, goal);
}

/// Frees the goal object `goal` in `w` without its destroy.
pub fn dealloc_in(w: &mut World, goal: u64) {
    if goal != 0 {
        w.goals_mut().remove_raw(goal);
    }
}

/// Frees the goal object `goal` without its destroy.
pub fn dealloc(goal: u64) {
    if goal != 0 {
        GoalUpdate::FreeSlot.apply(goal);
    }
}

#[cfg(test)]
pub(super) fn ee_units_goal_counter() -> u32 {
    crate::world::game_hooks::with_world(World::goal_counter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_services_follow_the_arena_even_for_equal_goal_ids() {
        let mut first = World::new();
        let mut second = World::new();
        first.goals_mut().set_service(inner_op);
        second.goals_mut().set_service(|_| 81);
        let id = goal_new_in(&mut first, 9, false, 0);
        assert_eq!(id, goal_new_in(&mut second, 9, false, 0));
        let prepare =
            |world: &World| GoalLink::read(world, crate::ids::GoalId::from_raw(id)).prepare(GoalAction::Location);
        let a = prepare(&first);
        let b = prepare(&second);
        let unbound = prepare(&World::new());
        drop(first);
        drop(second);
        assert_eq!(a.service.unwrap()(crate::units::rust_goal::GoalService::RefreshGroup), 3042);
        assert_eq!(b.service.unwrap()(crate::units::rust_goal::GoalService::RefreshGroup), 81);
        assert!(unbound.service.is_none());
    }

    #[test]
    fn goal_in_world_helpers_work_without_global_world() {
        let mut world = World::new();
        let g = goal_new_in(&mut world, 9, true, 1234);
        assert_eq!(goal_kind_at_in(&world, g as usize), 9);
        assert!(goal_b1c_in(&world, g));
        assert!(!goal_b1d_in(&world, g));
        assert!(goal_is_active_in(&world, g));
        assert_eq!(goal_creation_time_in(&world, g), 1234);
        goal_set_b1d_in(&mut world, g, true);
        goal_set_path_attempts_in(&mut world, g, 2);
        goal_add_path_attempts_in(&mut world, g, 3);
        goal_set_action_in(&mut world, g, 42);
        goal_set_start_time_in(&mut world, g, 5678);
        goal_set_id_in(&mut world, g, 99);
        assert!(goal_b1d_in(&world, g));
        assert_eq!(goal_path_attempts_in(&world, g), 5);
        assert_eq!(goal_start_time_in(&world, g), 5678);
        assert_eq!(goal_id_at_in(&world, g as usize), 99);
        let snap = goal_base_in(&world, g).unwrap();
        assert_eq!((snap.action, snap.id, snap.path_attempts, snap.b1d), (42, 99, 5, true));
        dealloc_in(&mut world, g);
        assert!(goal_base_in(&world, g).is_none());
    }

    #[test]
    fn a_prepared_action_keeps_its_generation_and_never_dispatches_to_a_replacement() {
        use crate::units::step::UnitStep;
        let mut world = World::new();
        let id = world.goals_mut().alloc(GOAL_LOCATION, true, 0);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.complex.mGoalState = Some(id);
        let (key, handle) = world.units_mut().insert(unit, false);
        let call = UnitStep::new(&mut world, handle, false).current_goal_call(GoalAction::Work);
        world.goals_mut().remove(id);
        let other = world.goals_mut().alloc(GOAL_GATHER, true, 0);
        assert_ne!(other, id);
        assert_eq!(call.goal, id.to_raw());
        let stale = UnitStep::new(&mut world, handle, false).current_goal_call(GoalAction::Step);
        assert_eq!(stale.goal, id.to_raw());
        assert!(matches!(stale.dispatch, Dispatch::Kind(0)));
        world.units_mut().remove(key);
        let missing = UnitStep::new(&mut world, handle, false).current_goal_call(GoalAction::FaceYaw);
        assert_eq!(missing.goal, 0);
        assert!(matches!(missing.dispatch, Dispatch::Kind(0)));
    }

    #[test]
    fn current_goal_is_stamped_by_live_generation_only() {
        let mut world = World::new();
        let goal = world.goals_mut().alloc(GOAL_LOCATION, false, 123);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.complex.mGoalState = Some(goal);
        let (_, handle) = world.units_mut().insert(unit, false);
        world.goals_mut().get_mut(goal).unwrap().start_time = 42;
        start_current(&mut world, handle);
        assert_eq!(goal_start_time_in(&world, goal.to_raw()), 0);
        world.goals_mut().remove(goal);
        let other = world.goals_mut().alloc(GOAL_LOCATION, false, 321);
        world.goals_mut().get_mut(other).unwrap().start_time = 17;
        start_current(&mut world, handle);
        assert_eq!(goal_start_time_in(&world, other.to_raw()), 17);
    }

    #[test]
    fn attack_restart_only_resets_sidestep_at_zero_with_host() {
        use crate::world::GoalKind;
        let mut goals = Goals::new();
        let goal = goals.alloc(crate::combat::goal_dispatch::GOAL_ATTACK_UNIT, false, 22).to_raw();
        goals.set_kind_state(
            goal,
            GoalKind::AttackUnit(crate::combat::goal_attack::EeCombatAttackGoal {
                sidestep: 5,
                target: 44,
                ..Default::default()
            }),
        );
        for (attempts, host, expected) in [(2, true, 5), (0, false, 5), (0, true, 0)] {
            update_attempts(&mut goals, goal, attempts, Some(8), host);
            let g = goals.get_raw(goal).unwrap();
            let GoalKind::AttackUnit(a) = &g.state else { panic!() };
            assert_eq!((g.action, g.path_attempts, a.sidestep, a.target), (8, attempts, expected, 44));
        }
    }

    #[test]
    fn standalone_destroy_detaches_unload_and_keeps_its_base_until_free() {
        use crate::world::GoalKind;
        let mut goals = Goals::new();
        let id = goals.alloc(crate::units::rust_goal::GOAL_UNLOAD_TRANSPORT, false, 22);
        goals.set_kind_state(id.to_raw(), GoalKind::Unload(crate::units::unload::EMPTY));
        assert!(matches!(
            GoalUpdate::Detach.apply_in(&mut goals, id.to_raw()),
            GoalEffect::Detached(GoalKind::Unload(_))
        ));
        let record = goals.get(id).unwrap();
        assert!(matches!(&record.state, GoalKind::Empty));
        assert_eq!(record.creation_time, 22);
        goals.set_kind_state(id.to_raw(), GoalKind::Unload(crate::units::unload::EMPTY));
        assert!(matches!(
            GoalUpdate::Delete.apply_in(&mut goals, id.to_raw()),
            GoalEffect::Detached(GoalKind::Unload(_))
        ));
        GoalUpdate::FreeSlot.apply_in(&mut goals, id.to_raw());
        assert!(goals.get(id).is_none());
    }

    #[test]
    fn cloning_missing_orders_keeps_unit_dispatch_distinct_and_never_allocates() {
        let mut world = World::new();
        let missing = |dispatch_missing| CloneOrder { goal: 0, dispatch_missing };
        assert!(missing(true).bind_in(&mut world).1.is_none());
        world.goals_mut().set_service(inner_op);
        let before = world.goal_counter();
        assert!(missing(false).bind_in(&mut world).1.is_none());
        let (service, pending) = missing(true).bind_in(&mut world);
        assert!(matches!(pending, Some(PreparedClone::Dispatch(_, false))));
        assert_eq!(world.goal_counter(), before);
        drop(world);
        assert_eq!(service.unwrap()(crate::units::rust_goal::GoalService::RefreshGroup), 3042);
    }

    #[test]
    fn location_clone_preserves_flags_but_gets_a_new_base() {
        use crate::world::GoalKind;
        let mut world = World::new();
        let state = crate::units::location::EeUnitsLocationGoal {
            group_movement: true,
            group_path_state: 9,
            auto_waypoint: true,
            ..Default::default()
        };
        world.goals_mut().set_service(inner_op);
        let source = (GoalSeed::Location(state), true).bind_in(&mut world).1.unwrap();
        let original = world.goals_mut().get_raw_mut(source).unwrap();
        original.path_attempts = 77;
        let (_, Some(PreparedClone::Copied(copy))) =
            (CloneOrder { goal: source, dispatch_missing: false }).bind_in(&mut world)
        else {
            panic!("location clone must not run a constructor callback")
        };
        let copied = world.goals().get_raw(copy).unwrap();
        assert_ne!(copied.id, world.goals().get_raw(source).unwrap().id);
        assert_eq!((copied.b1c, copied.path_attempts), (true, 0));
        assert!(matches!(&copied.state,GoalKind::Location(l) if *l==state));
    }

    #[test]
    fn restarting_keeps_the_kind_and_updates_only_the_live_goal() {
        let mut world = World::new();
        let goal = goal_new_in(&mut world, GOAL_GATHER, true, 123);
        update_attempts(world.goals_mut(), goal, 2, Some(71), true);
        update_attempts(world.goals_mut(), goal, -1, None, true);
        let g = goal_base_in(&world, goal).unwrap();
        assert_eq!((g.action, g.path_attempts, g.creation_time), (71, -1, 123));
        dealloc_in(&mut world, goal);
        let other = goal_new_in(&mut world, GOAL_LOCATION, false, 321);
        update_attempts(world.goals_mut(), goal, 42, Some(87), true);
        let g = goal_base_in(&world, other).unwrap();
        assert_eq!((g.action, g.path_attempts), (ACTION_IDLE, 0));
    }

    #[test]
    fn unload_step_refreshes_the_transport_after_reading_the_unit_command() {
        use crate::units::rust_goal::GOAL_UNLOAD_TRANSPORT;
        let mut goals = Goals::new();
        let id = goals.alloc(GOAL_UNLOAD_TRANSPORT, false, 0);
        goals.set_kind_state(id.to_raw(), crate::world::GoalKind::Unload(crate::units::unload::EMPTY));
        assert!(matches!(resolve_dispatch(goals.get(id), GoalAction::UnloadFields), Dispatch::Unload(_)));
        assert!(matches!(resolve_dispatch(goals.get(id), GoalAction::Step), Dispatch::Kind(GOAL_UNLOAD_TRANSPORT)));
        assert!(matches!(
            resolve_dispatch(goals.get(id), GoalAction::Save),
            Dispatch::Archive(GOAL_UNLOAD_TRANSPORT, _)
        ));
    }

    #[test]
    fn dispatch_uses_only_live_initialized_gather_state_before_callbacks() {
        use crate::units::gather::{Gather, GatherRead};

        let mut goals = Goals::new();
        let id = goals.alloc(GOAL_GATHER, false, 0);
        assert!(matches!(resolve_dispatch(goals.get(id), GoalAction::Work), Dispatch::Kind(GOAL_GATHER)));
        goals.set_kind_state(id.to_raw(), crate::world::goal::GoalKind::Gather(Gather::empty()));
        assert!(matches!(resolve_dispatch(goals.get(id), GoalAction::Work), Dispatch::Gather(GatherRead::Work, _)));
        assert!(matches!(resolve_dispatch(goals.get(id), GoalAction::Step), Dispatch::Kind(GOAL_GATHER)));
        let order = GoalOrder::read_in(&goals, id.to_raw());
        let copy = GoalCall::from_record(goals.service, id.to_raw(), GoalAction::Clone, goals.get(id));
        goals.remove(id).unwrap();
        let replacement = goals.alloc(GOAL_LOCATION, true, 0);
        assert_eq!(order.base.unwrap().kind, GOAL_GATHER);
        assert!(matches!(order.body, crate::units::rust_goal::BodySnapshot::Gather(_)));
        assert!(matches!(copy.dispatch, Dispatch::Gather(GatherRead::Clone, _)));
        assert!(GoalOrder::read_in(&goals, id.to_raw()).base.is_none());
        assert!(GoalOrder::read_in(&goals, replacement.to_raw()).base.unwrap().b1c);
        assert!(matches!(resolve_dispatch(goals.get(id), GoalAction::Work), Dispatch::Kind(0)));
    }

    #[test]
    fn build_patrol_and_cast_reads_require_matching_live_records() {
        use crate::units::{
            build::{Build, BuildRead, GOAL_BUILD_REPAIR},
            calamity::{CastRead, EMPTY},
            patrol::{Patrol, PatrolRead},
            rust_goal::{GOAL_CAST_CALAMITY, GOAL_PATROL},
        };
        use crate::world::GoalKind;
        let mut goals = Goals::new();
        let build = goals.alloc(GOAL_BUILD_REPAIR, false, 0);
        assert!(matches!(
            resolve_dispatch(goals.get(build), GoalAction::BuildFields),
            Dispatch::Kind(GOAL_BUILD_REPAIR)
        ));
        goals.set_kind_state(build.to_raw(), GoalKind::Build(Build::empty()));
        assert!(matches!(
            resolve_dispatch(goals.get(build), GoalAction::BuildFields),
            Dispatch::Build(BuildRead::BuildFields, _)
        ));
        assert!(matches!(resolve_dispatch(goals.get(build), GoalAction::Step), Dispatch::Kind(GOAL_BUILD_REPAIR)));
        let route = goals.alloc(GOAL_PATROL, false, 0);
        goals.set_kind_state(route.to_raw(), GoalKind::Patrol(Patrol::empty(123)));
        let prepared = resolve_dispatch(goals.get(route), GoalAction::PatrolGroup);
        goals.remove(route);
        assert!(matches!(prepared,Dispatch::Patrol(PatrolRead::PatrolGroup,p) if p.group_handle()==123));
        assert!(matches!(resolve_dispatch(goals.get(route), GoalAction::PatrolTarget), Dispatch::Kind(0)));
        let cast = goals.alloc(GOAL_CAST_CALAMITY, false, 0);
        goals.set_kind_state(cast.to_raw(), GoalKind::Calamity(EMPTY));
        assert!(matches!(
            resolve_dispatch(goals.get(cast), GoalAction::CalamityFields),
            Dispatch::Calamity(CastRead::CalamityFields, _)
        ));
        assert!(matches!(
            resolve_dispatch(goals.get(cast), GoalAction::Load),
            Dispatch::Archive(GOAL_CAST_CALAMITY, _)
        ));
    }

    #[test]
    fn location_dispatch_reads_the_point_but_leaves_codec_lookups_live() {
        use crate::units::location::{EeUnitsLocationGoal, LocationRead};

        let mut goals = Goals::new();
        let id = goals.alloc(GOAL_LOCATION, true, 0);
        let location = EeUnitsLocationGoal { location: [2.0, 3.0, 4.0], ..Default::default() };
        goals.set_kind_state(id.to_raw(), crate::world::GoalKind::Location(location));
        assert!(matches!(
            resolve_dispatch(goals.get(id), GoalAction::Destination),
            Dispatch::Location(LocationRead::Destination, point) if point == location
        ));
        let heal = goals.alloc(crate::units::rust_goal::GOAL_HEAL_UNIT, true, 0);
        for action in [GoalAction::Save, GoalAction::Load] {
            let Dispatch::Archive(GOAL_LOCATION, base) = resolve_dispatch(goals.get(id), action) else { panic!() };
            assert_eq!(base.id, goals.get(id).unwrap().id);
            assert!(base.b1c);
            assert!(matches!(
                resolve_dispatch(goals.get(heal), action),
                Dispatch::Kind(crate::units::rust_goal::GOAL_HEAL_UNIT)
            ));
        }
    }

    #[test]
    fn retiring_a_move_discards_the_slot_but_a_reference_owner_keeps_its_base() {
        use crate::world::GoalKind;
        let mut goals = Goals::new();
        let movement = goals.alloc(GOAL_LOCATION, false, 0);
        assert!(matches!(retire_in(&mut goals, movement.to_raw()), GoalEffect::Done));
        assert!(goals.get(movement).is_none());
        let empty = goals.alloc(GOAL_GATHER, true, 0);
        assert!(matches!(GoalUpdate::Delete.apply_in(&mut goals, empty.to_raw()), GoalEffect::Done));
        assert!(goals.get(empty).is_none());
        let gather = goals.alloc(GOAL_GATHER, true, 0);
        goals.set_kind_state(gather.to_raw(), GoalKind::Gather(crate::units::gather::Gather::empty()));
        assert!(matches!(retire_in(&mut goals, gather.to_raw()), GoalEffect::Detached(GoalKind::Gather(_))));
        let record = goals.get(gather).unwrap();
        assert!(record.b1c && matches!(record.state, GoalKind::Empty));
        goals.remove(gather);
        let replacement = goals.alloc(2, false, 0);
        assert!(matches!(retire_in(&mut goals, gather.to_raw()), GoalEffect::Done));
        assert!(matches!(retire_in(&mut goals, replacement.to_raw()), GoalEffect::Destroy(2)));
        assert!(goals.get(replacement).is_some());
    }

    #[test]
    fn a_new_goal_is_active_idle_and_numbered() {
        let first = crate::world::game_hooks::with_world_mut(|world| goal_new_in(world, 9, true, 1234));
        let second = goal_new(1, false);
        let (f, s) = (goal_base(first).unwrap(), goal_base(second).unwrap());
        assert!(
            f.is_active && f.b1c && !f.b1d && f.kind == 9 && f.action == ACTION_IDLE as u32 && f.path_attempts == 0
        );
        assert_eq!(f.creation_time, 1234);
        assert_eq!(s.creation_time, 0, "no physics clock installed");
        assert_eq!(s.id, f.id.wrapping_add(1));
        assert!(!s.b1c && s.kind == 1);
        assert_eq!(ee_units_goal_counter(), s.id);
        assert_eq!(with_goals_mut(Goals::counter_back), f.id);
        with_goals_mut(|goals| goals.set_counter(s.id));
        dealloc(first);
        dealloc(second);
    }

    fn inner_op(service: crate::units::rust_goal::GoalService<'_>) -> i64 {
        match service {
            crate::units::rust_goal::GoalService::RefreshGroup => 3042,
            _ => panic!("unexpected game request: {service:?}"),
        }
    }
    #[test]
    fn the_base_operations_are_answered_and_the_rest_forwarded() {
        let goal = goal_new(1, true);
        let inner = EeUnitsGoalHost { context: EeUnitsGoalContext::default(), op: inner_op };
        let mut io = EeUnitsGoalIo::default();
        use super::super::rust_goal::{GoalBase, GoalUpdate, OpHost};
        let host = OpHost(&inner);
        assert!(goal_b1c(goal));
        let fields =
            GoalBase { action: 7, b1c: false, id: 99, b1d: true, start_time: 5, creation_time: 6, path_attempts: 4 };
        GoalUpdate::Active(false).apply(goal);
        GoalUpdate::Restore(fields).apply(goal);
        assert!(!goal_base(goal).unwrap().is_active);
        assert_eq!(host.base_fields(goal), fields);
        let mut split = crate::units::goal_split::FfiSplit(&inner);
        assert_eq!(crate::units::goal_split::GoalSplitHost::raw(&mut split, GoalOp::RefreshGroup, 0, 0, &mut io), 3042);
        inner.append("goal dump");
        dealloc(goal);
        assert_eq!(inner.context.dump.into_inner(), "goal dump");
    }

    /// A file of a byte buffer: each call logged, reads from the front, writes appended.
    #[derive(Default)]
    struct TestFile {
        data: Vec<u8>,
        log: Vec<String>,
    }

    impl TestFile {
        fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
            if self.data.len() < N {
                return None;
            }
            let bytes: [u8; N] = self.data[..N].try_into().ok()?;
            self.data.drain(..N);
            Some(bytes)
        }
    }

    impl GoalFile for TestFile {
        fn is_open(&mut self) -> bool {
            self.log.push("open".into());
            true
        }
        fn write_u32(&mut self, v: u32) -> i32 {
            self.log.push(format!("w u32 {v}"));
            0
        }
        fn write_i32(&mut self, v: i32) -> i32 {
            self.log.push(format!("w i32 {v}"));
            0
        }
        fn write_f32(&mut self, v: f32) -> i32 {
            self.log.push(format!("w f32 {v}"));
            0
        }
        fn write_bool(&mut self, v: bool) -> i32 {
            self.log.push(format!("w bool {v}"));
            0
        }
        fn read_u32(&mut self, v: &mut u32) -> i32 {
            self.log.push("r u32".into());
            self.take::<4>().map_or(0x12, |b| {
                *v = u32::from_le_bytes(b);
                0
            })
        }
        fn read_i32(&mut self, v: &mut i32) -> i32 {
            self.log.push("r i32".into());
            self.take::<4>().map_or(0x12, |b| {
                *v = i32::from_le_bytes(b);
                0
            })
        }
        fn read_f32(&mut self, v: &mut f32) -> i32 {
            self.log.push("r f32".into());
            self.take::<4>().map_or(0x12, |b| {
                *v = f32::from_le_bytes(b);
                0
            })
        }
        fn read_bool(&mut self, v: &mut bool) -> i32 {
            self.log.push("r bool".into());
            self.take::<1>().map_or(0x12, |b| {
                *v = b[0] != 0;
                0
            })
        }
    }

    #[test]
    fn combat_fields_retain_wire_width_and_failed_read_values() {
        use crate::combat::goal_objects::{load_point, save_point};
        let mut f = TestFile::default();
        assert_eq!(f.write_u32(u32::MAX), 0);
        assert_eq!(f.write_i32(-2), 0);
        assert_eq!(save_point(&mut f, [1.5f32, 2.5, -3.0].map(f32::to_bits)), 0);
        assert_eq!(f.write_bool(true), 0);
        assert_eq!(
            f.log,
            [
                "w u32 4294967295",
                "w i32 -2",
                "open",
                "w f32 1.5",
                "open",
                "w f32 2.5",
                "open",
                "w f32 -3",
                "w bool true"
            ]
        );
        f.data = [0xffu8, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff, 0xff].to_vec();
        let mut raw = 0;
        assert_eq!(f.read_u32(&mut raw), 0);
        assert_eq!(raw, u32::MAX);
        let mut signed = 0;
        assert_eq!(f.read_i32(&mut signed), 0);
        assert_eq!(signed, -2);
        f.data.push(3);
        let mut flag = false;
        assert_eq!(f.read_bool(&mut flag), 0);
        assert!(flag);
        assert_eq!(f.read_bool(&mut flag), 0x12);
        assert!(flag);
        assert_eq!(f.read_i32(&mut signed), 0x12);
        assert_eq!(signed, -2);
        let mut point = [0, 1, 2];
        f.data.extend_from_slice(&2.5f32.to_le_bytes());
        assert_eq!(load_point(&mut f, &mut point), 0x12);
        assert_eq!(point, [2.5f32.to_bits(), 1, 2]);
    }

    #[test]
    fn explore_goal_step_runs_isolated_on_independent_worlds_with_equal_ids() {
        use crate::astar::cm::EeAStarCmTable;
        use crate::astar::continent_grid::EePoint;
        struct Owner(std::sync::Mutex<World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&World)) {
                f(&self.0.try_lock().expect("no outstanding goal world borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut World)) {
                f(&mut self.0.try_lock().expect("no outstanding goal world borrow"));
            }
        }
        const CONTINENT: u64 = 0xc201;
        let action = Box::new(crate::units::script::Action::new(11002));
        let action_addr = std::ptr::from_ref(action.as_ref()).addr();
        let make_world = |target: EePoint| {
            let cell = Owner(std::sync::Mutex::new(World::new()));
            let owner: &dyn crate::world::game_hooks::GameWorld = &cell;
            let (goal, unit) = owner.update(|w| {
                w.goals_mut().set_service(inner_op);
                let goal = GoalSeed::Explore.insert_in(w, true, true).unwrap();
                let mut cont = Box::<crate::astar::objects::EeAStarContinentObj>::default();
                cont.rec.id = 1;
                cont.rec.category = 1;
                cont.base.tiles.set.create(&[target]);
                w.areas_mut().insert_continent_for_test(CONTINENT, cont);
                crate::astar::world_view::install_manager(w, |mut rec| {
                    rec.width = 8;
                    rec.height = 8;
                    rec.continent_ids = Some(vec![1u16; 64].into_boxed_slice());
                    rec.tables_mut().tables[EeAStarCmTable::Continents as usize] = vec![0, CONTINENT];
                    Box::into_raw(Box::new(rec))
                });
                let pid = crate::ids::PlayerId::new(1).unwrap();
                let mut player = Box::new(crate::world::Player::new());
                player.rts.mPlayerID = 1;
                player.rts.mSeesAll = true;
                w.set_player(pid, player);
                let cid = crate::ids::ClassId::new(0);
                let mut cls = crate::world::UnitClass::new();
                cls.fields.mFamily = 1;
                w.unit_classes_mut().insert(cid, cls);
                let mut u = Box::new(crate::world::Unit::new(true));
                u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                u.rts.mPlayer = Some(pid);
                u.rts.mTileX = 2;
                u.rts.mTileY = 3;
                u.unit.mUnitClass = Some(cid);
                u.complex.mGoalState = crate::ids::GoalId::from_raw(goal);
                u.complex.mCommand = crate::ids::ActionHandle::from_raw(action_addr);
                let (uid, uh) = w.units_mut().insert(u, true);
                w.units_mut().get_mut(uid).unwrap().unit.mComplexUnit = Some(uid);
                (goal, uh)
            });
            (cell, goal, unit)
        };
        let (first_cell, goal_a, unit_a) = make_world(EePoint { x: 19, y: 23 });
        let (second_cell, goal_b, unit_b) = make_world(EePoint { x: 61, y: 67 });
        assert_eq!(goal_a, goal_b);
        let first: &dyn crate::world::game_hooks::GameWorld = &first_cell;
        let second: &dyn crate::world::game_hooks::GameWorld = &second_cell;

        let prepared_a =
            first.inspect(|w| GoalLink::read(w, crate::ids::GoalId::from_raw(goal_a)).prepare(GoalAction::Step));
        prepared_a.invoke_in(first, (unit_a, 0));
        invoke_in(second, goal_b, GoalAction::Step, (unit_b, 0));

        let mut io_a = EeUnitsGoalIo::default();
        let mut io_b = EeUnitsGoalIo::default();
        invoke_io_in(first, goal_a, GoalAction::ExploreTile, (0, 0), &mut io_a);
        invoke_io_in(second, goal_b, GoalAction::ExploreTile, (0, 0), &mut io_b);
        assert_eq!((io_a.i[0], io_a.i[1]), (19, 23));
        assert_eq!((io_b.i[0], io_b.i[1]), (61, 67));
        drop(action);
    }

    #[test]
    fn goal_reads_dispatch_clones_and_deletions_stay_isolated_across_equal_handles() {
        use crate::units::goal_calls::{
            explore_in, gather_in, goal_location_point_any_in, goal_location_yaw_any_in, goal_new_location_in,
            location_goal_of_in, location_goal_set_point_in, new_load_in, patrol_in, set_group_movement_in,
            set_path_attempts_in,
        };
        use crate::units::load::{is_valid_in, load_unit_tile_in, GOAL_LOAD_TRANSPORT};
        use crate::units::location::EeUnitsLocationGoal;
        use crate::units::patrol_group::new_group_in;

        struct Owner(std::sync::Mutex<World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&World)) {
                f(&self.0.try_lock().expect("no outstanding goal world borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut World)) {
                f(&mut self.0.try_lock().expect("no outstanding goal world borrow"));
            }
        }

        let seed_world = |offset: i32| {
            let cell = Owner(std::sync::Mutex::new(World::new()));
            let owner: &dyn crate::world::game_hooks::GameWorld = &cell;
            let handles = owner.update(|w| {
                w.goals_mut().set_service(inner_op);
                let cid = crate::ids::ClassId::new(0);
                let mut cls = crate::world::UnitClass::new();
                cls.fields.mLoadRange = 2.0 + offset as f32;
                w.unit_classes_mut().insert(cid, cls);
                let mut insert_unit = |unit_id: u32, tx: i32, ty: i32| {
                    let mut u = Box::new(crate::world::Unit::new(true));
                    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                    u.rts.mUnitID = unit_id;
                    u.rts.mTileX = tx;
                    u.rts.mTileY = ty;
                    u.unit.mUnitClass = Some(cid);
                    let (id, handle) = w.units_mut().insert(u, true);
                    w.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
                    handle
                };
                let resource = insert_unit(100 + offset as u32, 3 + offset, 4 + offset);
                let storage = insert_unit(200 + offset as u32, 7 + offset, 8 + offset);
                let alt_storage = insert_unit(300 + offset as u32, 11 + offset, 12 + offset);
                let transport = insert_unit(400 + offset as u32, 15 + offset, 16 + offset);
                let passenger = insert_unit(500 + offset as u32, 17 + offset, 18 + offset);
                let extra = insert_unit(600 + offset as u32, 19 + offset, 20 + offset);
                let route = new_group_in(w.patrol_groups_mut());
                (resource, storage, alt_storage, transport, passenger, extra, route)
            });
            (cell, handles)
        };

        let (first_cell, (res_a, sto_a, alt_a, tr_a, pax_a, extra_a, route_a)) = seed_world(1);
        let (second_cell, (res_b, sto_b, alt_b, tr_b, pax_b, extra_b, route_b)) = seed_world(40);
        let first: &dyn crate::world::game_hooks::GameWorld = &first_cell;
        let second: &dyn crate::world::game_hooks::GameWorld = &second_cell;

        // Ambient thread-local world remains untouched while two independent worlds allocate identical handles.
        let loc_a = goal_new_location_in(
            first,
            true,
            EeUnitsLocationGoal { location: [1.0, 2.0, 3.0], yaw: 0.25, forced_move: true, ..Default::default() },
        );
        let loc_b = goal_new_location_in(
            second,
            false,
            EeUnitsLocationGoal { location: [9.0, 8.0, 7.0], yaw: 1.5, auto_waypoint: true, ..Default::default() },
        );
        assert_eq!(loc_a, loc_b);
        assert_eq!(goal_base(loc_a), None);

        let gather_a = gather_in(first, true, res_a, sto_a);
        let gather_b = gather_in(second, false, res_b, sto_b);
        assert_eq!(gather_a, gather_b);

        let mut list_a = vec![pax_a];
        let mut list_b = vec![pax_b];
        let load_a = new_load_in(first, GOAL_LOAD_TRANSPORT, true, tr_a, &mut list_a);
        let load_b = new_load_in(second, GOAL_LOAD_TRANSPORT, false, tr_b, &mut list_b);
        assert_eq!(load_a, load_b);

        let patrol_a = patrol_in(first, true, route_a, res_a);
        let patrol_b = patrol_in(second, false, route_b, res_b);
        assert_eq!(patrol_a, patrol_b);

        let explore_a = explore_in(first, true);
        let explore_b = explore_in(second, false);
        assert_eq!(explore_a, explore_b);

        // Reads and direct world mutations remain strictly scoped to the target World.
        first.update(|w| {
            set_group_movement_in(w, loc_a, true);
            location_goal_set_point_in(w, loc_a, [4.5, 5.5, 6.5]);
            set_path_attempts_in(w, loc_a, 2);
        });
        first.inspect(|w| {
            assert!(goal_b1c_in(w, loc_a));
            assert_eq!(goal_path_attempts_in(w, loc_a), 2);
            assert_eq!(location_goal_of_in(w, loc_a).location, [4.5, 5.5, 6.5]);
            assert!(location_goal_of_in(w, loc_a).group_movement);
            assert_eq!(goal_location_yaw_any_in(w, loc_a), 0.25);
            assert_eq!(gather_units_in(w, gather_a), (res_a, sto_a));
            assert!(!is_valid_in(w, load_a));
            assert_eq!(load_unit_tile_in(w, load_a), [0, 0]);
        });
        second.inspect(|w| {
            assert!(!goal_b1c_in(w, loc_b));
            assert_eq!(goal_path_attempts_in(w, loc_b), 0);
            assert_eq!(goal_location_point_any_in(w, loc_b).x, 9.0);
            assert!(!location_goal_of_in(w, loc_b).group_movement);
            assert_eq!(goal_location_yaw_any_in(w, loc_b), 1.5);
            assert_eq!(gather_units_in(w, gather_b), (res_b, sto_b));
        });

        // Dispatch mutations through invoke_in / invoke_io_in touch only the specified owner.
        invoke_in(first, gather_a, GoalAction::GatherSetStorage, (alt_a, 0));
        invoke_in(first, load_a, GoalAction::LoadAddUnit, (extra_a, 0));
        let mut tile_io = EeUnitsGoalIo::default();
        tile_io.i[0] = 13;
        tile_io.i[1] = 29;
        invoke_io_in(first, explore_a, GoalAction::ExploreSetTile, (0, 0), &mut tile_io);
        tile_io.i[0] = 71;
        tile_io.i[1] = 83;
        invoke_io_in(second, explore_b, GoalAction::ExploreSetTile, (0, 0), &mut tile_io);
        let _ = alt_b;
        let _ = extra_b;

        first.inspect(|w| assert_eq!(gather_units_in(w, gather_a), (res_a, alt_a)));
        second.inspect(|w| assert_eq!(gather_units_in(w, gather_b), (res_b, sto_b)));
        assert_eq!(invoke_in(first, load_a, GoalAction::LoadUnitCount, (0, 0)), 2);
        assert_eq!(invoke_in(second, load_b, GoalAction::LoadUnitCount, (0, 0)), 1);
        assert_eq!(invoke_in(first, patrol_a, GoalAction::PatrolTarget, (0, 0)) as u64, res_a);
        assert_eq!(invoke_in(second, patrol_b, GoalAction::PatrolTarget, (0, 0)) as u64, res_b);

        let mut out_a = EeUnitsGoalIo::default();
        let mut out_b = EeUnitsGoalIo::default();
        invoke_io_in(first, explore_a, GoalAction::ExploreTile, (0, 0), &mut out_a);
        invoke_io_in(second, explore_b, GoalAction::ExploreTile, (0, 0), &mut out_b);
        assert_eq!((out_a.i[0], out_a.i[1]), (13, 29));
        assert_eq!((out_b.i[0], out_b.i[1]), (71, 83));

        // Cloning both seed-copied and reference-owning goals stays isolated per owner.
        let loc_copy_a = clone_goal_in(first, loc_a);
        let loc_copy_b = clone_goal_in(second, loc_b);
        assert_eq!(loc_copy_a, loc_copy_b);
        let gather_copy_a = clone_goal_in(first, gather_a);
        let gather_copy_b = clone_goal_in(second, gather_b);
        assert_eq!(gather_copy_a, gather_copy_b);
        first.inspect(|w| {
            assert_eq!(location_goal_of_in(w, loc_copy_a).location, [4.5, 5.5, 6.5]);
            assert_eq!(gather_units_in(w, gather_copy_a), (res_a, alt_a));
        });
        second.inspect(|w| {
            assert_eq!(location_goal_of_in(w, loc_copy_b).location, [9.0, 8.0, 7.0]);
            assert_eq!(gather_units_in(w, gather_copy_b), (res_b, sto_b));
        });

        // Deleting in the first world retires only that world's goals, leaving equal handles in the second world live.
        for g in [loc_a, gather_a, load_a, patrol_a, explore_a, loc_copy_a, gather_copy_a] {
            goal_delete_in(first, g);
        }
        first.inspect(|w| assert_eq!(w.goals().len(), 0));
        second.inspect(|w| {
            assert_eq!(w.goals().len(), 7);
            assert_eq!(goal_kind_at_in(w, gather_b as usize), GOAL_GATHER);
            assert_eq!(gather_units_in(w, gather_b), (res_b, sto_b));
        });
    }

    #[test]
    fn unit_queues_and_goal_geometry_run_isolated_across_two_game_worlds() {
        use crate::units::goal_calls::{
            goal_location_point_any_for, goal_location_yaw_any_for, goal_new_location_in,
            goal_set_location_point_any_for, location_goal_of_for, location_goal_point_for,
            location_goal_set_point_for, set_group_movement_for, set_path_attempts_for,
        };
        use crate::units::goals::{
            queued_goal_in, unit_drop_finished_goals_in, unit_drop_unsuited_goals_in, unit_queue_goal_in,
            unit_set_goal_in, EeUnitsGoalQueue, QueueEntry,
        };
        use crate::units::location::EeUnitsLocationGoal;

        struct Owner(std::sync::Mutex<World>);
        impl crate::world::game_hooks::GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&World)) {
                f(&self.0.try_lock().expect("no outstanding goal world borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut World)) {
                f(&mut self.0.try_lock().expect("no outstanding goal world borrow"));
            }
        }

        let make_world = |pos: [f32; 3]| {
            let cell = Owner(std::sync::Mutex::new(World::new()));
            let owner: &dyn crate::world::game_hooks::GameWorld = &cell;
            let unit = owner.update(|w| {
                w.goals_mut().set_service(inner_op);
                let cid = crate::ids::ClassId::new(0);
                let mut cls = crate::world::UnitClass::new();
                cls.fields.mCategory = 1;
                w.unit_classes_mut().insert(cid, cls);
                let mut u = Box::new(crate::world::Unit::new(true));
                u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
                u.unit.mUnitClass = Some(cid);
                u.physical_model.location.m[0][3] = pos[0];
                u.physical_model.location.m[1][3] = pos[1];
                u.physical_model.location.m[2][3] = pos[2];
                let (id, handle) = w.units_mut().insert(u, true);
                let u_mut = w.units_mut().get_mut(id).unwrap();
                u_mut.unit.mComplexUnit = Some(id);
                u_mut.push_owned_goal_queue(Box::new(EeUnitsGoalQueue { unit: handle, ..Default::default() }));
                handle
            });
            (cell, unit)
        };

        let (cell_a, unit_a) = make_world([10.0, 20.0, 3.0]);
        let (cell_b, unit_b) = make_world([50.0, 60.0, 7.0]);
        let first: &dyn crate::world::game_hooks::GameWorld = &cell_a;
        let second: &dyn crate::world::game_hooks::GameWorld = &cell_b;

        let auto_a = goal_new_location_in(
            first,
            false,
            EeUnitsLocationGoal { location: [1.0, 2.0, 0.0], auto_waypoint: true, ..Default::default() },
        );
        let auto_b = goal_new_location_in(
            second,
            false,
            EeUnitsLocationGoal { location: [8.0, 9.0, 0.0], auto_waypoint: true, ..Default::default() },
        );
        assert_eq!(auto_a, auto_b);
        // Global TLS world stays untouched.
        assert_eq!(goal_base(auto_a), None);

        let dest_a = goal_new_location_in(
            first,
            true,
            EeUnitsLocationGoal { location: [11.0, 22.0, 33.0], yaw: 0.5, ..Default::default() },
        );
        let dest_b = goal_new_location_in(
            second,
            true,
            EeUnitsLocationGoal { location: [77.0, 88.0, 99.0], yaw: 1.25, ..Default::default() },
        );
        assert_eq!(dest_a, dest_b);

        set_path_attempts_for(first, dest_a, 3);
        set_group_movement_for(first, dest_a, true);
        location_goal_set_point_for(first, dest_a, [12.0, 23.0, 34.0]);
        goal_set_location_point_any_for(second, dest_b, [78.0, 89.0, 90.0]);

        assert_eq!(location_goal_of_for(first, dest_a).location, [12.0, 23.0, 34.0]);
        assert!(location_goal_of_for(first, dest_a).group_movement);
        assert_eq!(location_goal_point_for(second, dest_b).x, 78.0);
        assert_eq!(goal_location_point_any_for(first, dest_a).y, 23.0);
        assert_eq!(goal_location_yaw_any_for(first, dest_a), 0.5);
        assert_eq!(goal_location_yaw_any_for(second, dest_b), 1.25);

        unit_set_goal_in(first, unit_a, QueueEntry { index: 0, goal: auto_a }, false);
        unit_queue_goal_in(first, unit_a, QueueEntry { index: 0, goal: dest_a });
        unit_set_goal_in(second, unit_b, QueueEntry { index: 0, goal: auto_b }, false);
        unit_queue_goal_in(second, unit_b, QueueEntry { index: 0, goal: dest_b });

        assert_eq!(queued_goal_in(first, unit_a, 0), auto_a);
        assert_eq!(queued_goal_in(second, unit_b, 0), auto_b);

        // Location goals always suit; drop_unsuited_goals_in preserves them on `first` without touching `second`.
        unit_drop_unsuited_goals_in(first, unit_a, 0);
        assert_eq!(queued_goal_in(first, unit_a, 0), auto_a);

        // Dropping finished auto-waypoints on `first` pops `auto_a` and starts `dest_a`, leaving `second` on `auto_b`.
        unit_drop_finished_goals_in(first, unit_a, false);
        assert_eq!(queued_goal_in(first, unit_a, 0), dest_a);
        assert_eq!(queued_goal_in(second, unit_b, 0), auto_b);
        first.inspect(|w| assert!(goal_base_in(w, auto_a).is_none()));
        second.inspect(|w| assert!(goal_base_in(w, auto_b).is_some()));
    }
}
