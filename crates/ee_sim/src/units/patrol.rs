//! The patrol goal whole in Rust (RUST_PLAN R5b.4, the sixteenth round): `EEUGPatrol`'s state (its patrol group,
//! its current point, its direction) and every body (`Step`, `Start`, `Clone`'s start point, the checksum, `Save`,
//! `Load`, `RepairPointers`, `SetPatrolGroup`, the destructor's releases) by the goal's object. The C++ class is
//! gone: a patrol goal is an `EEUGRust` of kind `kGoalPatrol` (ee/EEUGRust.h), whose virtuals call these over the
//! Rust goals' host (rust_goal.rs: the units' reads, the references, the typed file calls) and the patrol group's
//! walk (`PatrolHost`). The debug texts and the out-of-synch dump are Rust's too (the seventeenth round).
//!
//! The group and the point are reference-counted C++ objects held by handle (their addresses); between `Load` and
//! `RepairPointers` they are the saved ids, as the original kept them in its pointer fields.

use crate::units::goal_obj::{detach_for, GoalOrder};
use crate::units::rust_goal::GoalAction;
use crate::units::rust_goal::GoalUpdate;
use crate::units::rust_goal::{hex8, EeUnitsGoalIo, GoalHost, Held};
use crate::world::goal::GoalKind;

/// `kActionGetNextPatrolPoint`, `kActionPrepareToMove`
const ACTION_GET_NEXT_PATROL_POINT: i64 = 8020;
const ACTION_PREPARE_TO_MOVE: i64 = 8000;

/// One patrol goal's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patrol {
    group: Held,
    target: Held,
    forward: bool,
}

impl Patrol {
    pub(super) fn target_handle(&self) -> u64 {
        self.target.object()
    }

    pub(super) fn empty(group: u64) -> Self {
        Self { group: Held::Object(group), target: Held::None, forward: true }
    }
}

fn state_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) -> Patrol {
    use crate::units::rust_goal::BodySnapshot;
    match GoalOrder::read_for(owner, goal).body {
        BodySnapshot::Patrol(state) => state,
        _ => Patrol { group: Held::None, target: Held::None, forward: true },
    }
}

fn state<H: PatrolHost + ?Sized>(host: &H, goal: u64) -> Patrol {
    state_for(host.world_owner(), goal)
}

fn put<H: PatrolHost + ?Sized>(host: &H, goal: u64, state: Patrol) {
    GoalUpdate::Patrol(state).apply_for(host.world_owner(), goal);
}

pub(super) fn order_point(world: &crate::World, goal: u64) -> u64 {
    let Some(GoalKind::Patrol(p)) = world.goals().kind_state(goal) else { return 0 };
    match p.target.object() {
        0 => world
            .patrol_groups()
            .get_raw(p.group.object())
            .and_then(|route| route.points().last().copied())
            .unwrap_or(0),
        point => point,
    }
}

/// Select the fields needed by each synchronous goal operation. The debug
/// text is the only operation that needs the list of point tiles.
pub enum RouteInfo {
    Identity,
    SavedId,
    Count,
    Tiles,
}

#[derive(Default)]
pub struct RouteDetails {
    id: u32,
    count: u32,
    tiles: Vec<(i64, i64)>,
}

impl RouteInfo {
    pub(super) fn read_in(self, world: &crate::World, goal: u64) -> (Patrol, RouteDetails) {
        let p = match world.goals().kind_state(goal) {
            Some(GoalKind::Patrol(p)) => *p,
            _ => Patrol { group: Held::None, target: Held::None, forward: true },
        };
        let mut summary = RouteDetails::default();
        if let Some(route) = world.patrol_groups().get_raw(p.group.object()) {
            summary.id = route.id();
            summary.count = route.points().len() as u32;
            if matches!(self, Self::Tiles) {
                summary.tiles = route
                    .points()
                    .iter()
                    .filter(|&&u| u != 0)
                    .map(|&u| crate::world::UnitView::from_world_handle(world, u).expect("a patrol point").tile_xy())
                    .collect();
            }
        }
        (p, summary)
    }
}

/// The patrol group's calls (the FFI adapter; the tests' mock).
pub trait PatrolHost: GoalHost {
    /// a new, empty patrol group (`new EEPPatrolGroup`: one reference, the goal's)
    #[cfg(test)]
    fn new_group(&mut self) -> u64;
    /// the group's `GetNext(unit)`, `GetPrevious(unit)`, `GetNumPoints()`, `mID`, `GetNearest(x, y)`
    #[cfg(test)]
    fn group_next(&mut self, group: u64, unit: u64) -> u64;
    fn group_previous(&mut self, group: u64, unit: u64) -> u64;
    #[cfg(test)]
    fn group_count(&mut self, group: u64) -> u32;
    #[cfg(test)]
    fn group_id(&mut self, group: u64) -> u32;
    #[cfg(not(test))]
    fn details(&mut self, goal: u64, info: RouteInfo) -> (Patrol, RouteDetails);
    #[cfg(test)]
    fn details(&mut self, goal: u64, info: RouteInfo) -> (Patrol, RouteDetails) {
        let p = state(self, goal);
        let group = p.group.object();
        let mut d = RouteDetails::default();
        if matches!(info, RouteInfo::Identity) {
            d.id = self.group_id(group);
        } else if group != 0 {
            d.count = self.group_count(group);
            if matches!(info, RouteInfo::SavedId) && d.count != 0 {
                d.id = self.group_id(group);
            }
            if matches!(info, RouteInfo::Tiles) {
                for i in 0..self.group_points(group) {
                    let point = self.group_point(group, i);
                    if point != 0 {
                        d.tiles.push(self.unit_tile(point));
                    }
                }
            }
        }
        (p, d)
    }
    #[cfg(test)]
    fn group_nearest(&mut self, group: u64, x: i64, y: i64) -> u64;
    #[cfg(test)]
    fn nearest_for(&mut self, group: u64, unit: u64) -> u64 {
        let (x, y) = self.unit_tile(unit);
        self.group_nearest(group, x, y)
    }
    #[cfg(not(test))]
    fn nearest_for(&mut self, group: u64, unit: u64) -> u64;
    #[cfg(test)]
    fn advance(&mut self, goal: u64, unit: u64) -> Option<(Patrol, u64)> {
        if self.unit_command(unit) != ACTION_GET_NEXT_PATROL_POINT {
            return None;
        }
        let patrol = state(self, goal);
        let Held::Object(group) = patrol.group else { return None };
        let current = patrol.target.object();
        if current != 0 && self.group_count(group) == 1 && self.unit_tile(unit) == self.unit_tile(current) {
            return None;
        }
        Some(patrol.advance(|forward| {
            if forward {
                self.group_next(group, current)
            } else {
                self.group_previous(group, current)
            }
        }))
    }
    #[cfg(not(test))]
    fn advance(&mut self, goal: u64, unit: u64) -> Option<(Patrol, u64)>;
    /// the unit's player's patrol group of an id (0: none)
    fn player_group(&mut self, unit: u64, id: u32) -> u64;
    /// the group's `mPatrolPoints.size()` and its point `i` (0: an empty slot)
    #[cfg(test)]
    fn group_points(&mut self, group: u64) -> u32;
    #[cfg(test)]
    fn group_point(&mut self, group: u64, index: u32) -> u64;
}

struct NewPatrol(u64);

impl NewPatrol {
    fn attach(self, world: &mut crate::World) {
        let state = super::goal_calls::empty_goal(world, super::rust_goal::GOAL_PATROL, true);
        let _ = world.goals_mut().replace_kind_state(self.0, state);
    }
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for NewPatrol {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        self.attach(world);
    }
}

/// `EEUGPatrol(inArg)`: the route and the goal's first reference are
/// installed together, just as for direct creation through GoalSeed.
#[cfg(not(test))]
pub fn create_empty(goal: u64, host: &mut dyn PatrolHost) {
    match host.world_owner() {
        Some(owner) => owner.update(|world| NewPatrol(goal).attach(world)),
        None => {
            use super::player_native::PlayerMutation;
            NewPatrol(goal).apply();
        }
    }
}

#[cfg(test)]
pub fn create_empty(goal: u64, host: &mut dyn PatrolHost) {
    let group = host.new_group();
    put(host, goal, Patrol::empty(group));
}

/// `EEUGPatrol(inGroup, inTarget, inArg)`: both referenced, forward.
pub fn create(goal: u64, group: u64, target: u64, host: &mut dyn PatrolHost) {
    if group != 0 {
        host.reference(group, true);
    }
    if target != 0 {
        host.reference(target, false);
    }
    put(host, goal, Patrol { group: Held::of(group), target: Held::of(target), forward: true });
}

/// The destructor: the group and the point released.
pub fn destroy(goal: u64, host: &mut dyn PatrolHost) {
    let Some(GoalKind::Patrol(p)) = detach_for(host.world_owner(), goal) else { return };
    release(p, host);
}

pub(super) fn release(p: Patrol, host: &mut dyn PatrolHost) {
    if let Held::Object(g) = p.group {
        host.dereference(g, true);
    }
    if let Held::Object(t) = p.target {
        host.dereference(t, false);
    }
}

/// The current point (`mTarget`; 0: none or not resolved), the group (`mPatrolGroup`), the direction.
#[cfg(test)]
pub fn target(goal: u64) -> u64 {
    state_for(None, goal).target_handle()
}

impl Patrol {
    pub(super) fn group_handle(&self) -> u64 {
        self.group.object()
    }
}

pub fn group(goal: u64) -> u64 {
    state_for(None, goal).group_handle()
}

pub fn group_in(world: &crate::World, goal: u64) -> u64 {
    match GoalOrder::read_in(world.goals(), goal).body {
        crate::units::rust_goal::BodySnapshot::Patrol(p) => p.group_handle(),
        _ => 0,
    }
}

#[cfg(test)]
pub fn forward(goal: u64) -> bool {
    state_for(None, goal).forward
}

/// `SetPatrolGroup(inGroup)`: the old group released, the new one referenced.
pub fn set_group(goal: u64, group: u64, host: &mut dyn PatrolHost) {
    change_group(goal, Held::of(group), host);
}

fn change_group(goal: u64, group: Held, host: &mut dyn PatrolHost) -> Patrol {
    let mut p = state(host, goal);
    if let Held::Object(old) = p.group {
        host.dereference(old, true);
    }
    if let Held::Object(new) = group {
        host.reference(new, true);
    }
    p.group = group;
    put(host, goal, p);
    p
}

/// `Clone`'s start point: the point before the current one (none without a group).
#[cfg(test)]
pub fn clone_target(goal: u64, host: &mut dyn PatrolHost) -> u64 {
    let p = state(host, goal);
    match p.group {
        Held::Object(g) => host.group_previous(g, p.target.object()),
        _ => 0,
    }
}

/// `GetOutOfSynchChecksum`'s part: the group's id, the point's unit id, the direction (the original reads the
/// group's id unguarded; a goal always has one when checked).
pub fn checksum(goal: u64, host: &mut dyn PatrolHost) -> i64 {
    let (p, details) = host.details(goal, RouteInfo::Identity);
    let id = i64::from(details.id as i32);
    let target = match p.target {
        Held::Object(t) => i64::from(host.unit_id(t) as i32),
        _ => 0,
    };
    id.wrapping_add(target).wrapping_add(i64::from(p.forward))
}

impl Patrol {
    fn advance(mut self, mut neighbor: impl FnMut(bool) -> u64) -> (Self, u64) {
        let mut next = neighbor(self.forward);
        if next == 0 {
            self.forward = !self.forward;
            next = neighbor(self.forward);
        }
        (self, next)
    }
}

/// Resolve command, movement, turnaround and the single-point stop before
/// any reference callback can change the route.
pub(super) fn advance_in(world: &crate::World, goal: u64, unit: &crate::world::UnitView<'_>) -> Option<(Patrol, u64)> {
    if i64::from(unit.command_type()) != ACTION_GET_NEXT_PATROL_POINT {
        return None;
    }
    let GoalKind::Patrol(p) = world.goals().kind_state(goal)? else { return None };
    let Held::Object(group) = p.group else { return None };
    let current = p.target.object();
    let route = world.patrol_groups().get_raw(group);
    if current != 0
        && route.is_some_and(|r| r.points().len() == 1)
        && crate::world::UnitView::from_world_handle(world, current)
            .is_some_and(|point| point.tile_xy() == unit.tile_xy())
    {
        return None;
    }
    Some(p.advance(|forward| route.map_or(0, |r| r.adjacent_to(world.units(), current, forward))))
}

/// `Step`: turn back at either end and stay on a one-point patrol already reached.
pub fn step(goal: u64, unit: u64, host: &mut dyn PatrolHost) {
    let Some((mut p, next)) = host.advance(goal, unit) else { return };
    let current = p.target.object();
    // (the direction is the goal's even when no point follows)
    if next == 0 || current != 0 {
        put(host, goal, p);
    }
    if next == 0 {
        return;
    }
    if current != 0 {
        host.dereference(current, false);
    }
    p.target = Held::Object(next);
    put(host, goal, p);
    host.reference(next, false);
    host.reset_path_attempts(goal);
    host.start_action(unit, ACTION_PREPARE_TO_MOVE);
}

/// `Start`: the point nearest the unit, the unit moves (nothing without one).
pub fn start(goal: u64, unit: u64, host: &mut dyn PatrolHost) {
    let mut p = state(host, goal);
    if let Held::Object(t) = p.target {
        host.dereference(t, false);
    }
    p.target = Held::None;
    put(host, goal, p);
    let nearest = host.nearest_for(p.group.object(), unit);
    if nearest == 0 {
        return;
    }
    p.target = Held::Object(nearest);
    put(host, goal, p);
    host.reference(nearest, false);
    host.start_action(unit, ACTION_PREPARE_TO_MOVE);
}

/// `Save`'s part after the base goal's: the group's id (-1: none or empty), the point's unit id (-1: none or
/// invalid), the direction; the first failing status.
pub fn save(goal: u64, host: &mut dyn PatrolHost) -> i32 {
    let (p, details) = host.details(goal, RouteInfo::SavedId);
    let group = if details.count == 0 { u32::MAX } else { details.id };
    let result = host.write_u32(group);
    if result != 0 {
        return result;
    }
    let unit = match p.target {
        Held::Object(t) if host.unit_valid(t) => host.unit_id(t),
        _ => u32::MAX,
    };
    let result = host.write_u32(unit);
    if result != 0 {
        return result;
    }
    host.write_bool(p.forward)
}

/// `Load`'s part after the base goal's: the group's id (the goal's own group released first), the point's id, the
/// direction; the first failing status. The ids wait for `repair`.
pub fn load(goal: u64, host: &mut dyn PatrolHost) -> i32 {
    let mut id = 0u32;
    let result = host.read_u32(&mut id);
    if result != 0 {
        return result;
    }
    let mut p = change_group(goal, Held::Saved(id), host);
    let mut point = 0u32;
    let mut result = host.read_u32(&mut point);
    if result == 0 {
        p.target = Held::Saved(point);
        let mut forward = p.forward;
        result = host.read_bool(&mut forward);
        p.forward = forward;
    }
    put(host, goal, p);
    result
}

/// `RepairPointers`: the point's unit from its id (referenced), then the group from the point's player by its id
/// (referenced); 3 when the point or the group is gone.
pub fn repair(goal: u64, host: &mut dyn PatrolHost) -> i32 {
    let mut p = state(host, goal);
    let point = p.target.saved_id();
    let mut result = 0;
    if point != u32::MAX {
        let unit = host.find_unit(point, true);
        p.target = Held::of(unit);
        if unit != 0 {
            host.reference(unit, false);
            let group = p.group.saved_id();
            if group != u32::MAX {
                let g = host.player_group(unit, group);
                p.group = Held::of(g);
                if g != 0 {
                    host.reference(g, true);
                } else {
                    result = 3;
                }
            } else {
                p.group = Held::None;
            }
        } else {
            result = 3;
            p.group = Held::None;
        }
    } else {
        p.target = Held::None;
        result = 3;
        p.group = Held::None;
    }
    put(host, goal, p);
    result
}

/// The out-of-synch dump (the group's id, the point's id, the direction; the base goal's dump is empty).
pub fn dump(goal: u64, host: &mut dyn PatrolHost) {
    let (p, details) = host.details(goal, RouteInfo::Identity);
    let id = details.id as i32;
    host.append(&format!("OUT OF SYNCH DUMP:  EEUGPatrol - Patrol Group ID is {id}\n"));
    let point = match p.target {
        Held::Object(t) => host.unit_id(t),
        _ => u32::MAX,
    };
    host.append(&format!("OUT OF SYNCH DUMP:  EEUGPatrol - Current Patrol Point #{}\n", hex8(point)));
    host.append(&format!("OUT OF SYNCH DUMP:  EEUGPatrol - Going Forward Flag is {}\n", i32::from(p.forward)));
}

/// `GetDebugLine`: "pat <points>:".
pub fn debug_line(goal: u64, host: &mut dyn PatrolHost) {
    let count = host.details(goal, RouteInfo::Count).1.count as i32;
    host.append(&format!("pat {count}:"));
}

/// `GetDebugText`: the point count, then each point's tile.
pub fn debug_text(goal: u64, host: &mut dyn PatrolHost) {
    let (p, details) = host.details(goal, RouteInfo::Tiles);
    let count = details.count as i32;
    host.append(&format!("Patrol\nPatrol Points: {count}"));
    if p.group.object() == 0 {
        return;
    }
    host.append("Patrol Points: ( ");
    for (x, y) in details.tiles {
        host.append(&format!("{{{},{}}} ", x as i32, y as i32));
    }
    host.append(" )\n");
}

/// These operations consume the current body immediately. None can read
/// the goal after first invoking a callback.
pub(super) enum PatrolRead {
    Clone,
    Location,
    Destination,
    PatrolTarget,
    PatrolGroup,
}
impl PatrolRead {
    pub(super) fn for_action(action: GoalAction) -> Option<Self> {
        Some(match action {
            GoalAction::Clone => Self::Clone,
            GoalAction::Location => Self::Location,
            GoalAction::Destination => Self::Destination,
            GoalAction::PatrolTarget => Self::PatrolTarget,
            GoalAction::PatrolGroup => Self::PatrolGroup,
            _ => return None,
        })
    }

    pub(super) fn run(self, p: Patrol, (a, b): (u64, u64), io: &mut EeUnitsGoalIo, host: &mut dyn PatrolHost) -> i64 {
        use crate::units::rust_goal::*;
        match self {
            Self::Clone => {
                let group = p.group.object();
                let start = if group != 0 { host.group_previous(group, p.target.object()) } else { 0 };
                let copy = host.new_goal(GOAL_PATROL, b != 0);
                create(copy, group, start, host);
                return copy as i64;
            }
            Self::Location | Self::Destination => {
                let target = p.target_handle();
                if target != 0 {
                    let p = host.unit_position(target);
                    io.f[..3].copy_from_slice(&p);
                }
                if matches!(self, Self::Destination) {
                    host.tell_group(a, [io.f[0], io.f[1], io.f[2]]);
                }
            }
            Self::PatrolTarget => return p.target_handle() as i64,
            Self::PatrolGroup => return p.group_handle() as i64,
        }
        0
    }
}

/// The goal's body `op` (rust_goal.rs `GoalAction`).
pub fn body(op: GoalAction, goal: u64, a: u64, b: u64, io: &mut EeUnitsGoalIo, host: &mut dyn PatrolHost) -> i64 {
    use crate::units::rust_goal::*;
    if let Some(read) = PatrolRead::for_action(op) {
        return read.run(state(host, goal), (a, b), io, host);
    }
    match op {
        GoalAction::PatrolNewEmpty => create_empty(goal, host),
        GoalAction::NewPatrol => create(goal, a, b, host),
        GoalAction::Destroy => destroy(goal, host),
        GoalAction::PatrolSetGroup => set_group(goal, a, host),
        GoalAction::Checksum => return checksum(goal, host),
        GoalAction::Dump => dump(goal, host),
        GoalAction::DebugLine => debug_line(goal, host),
        GoalAction::DebugText => debug_text(goal, host),
        GoalAction::StartAction => return ACTION_GET_NEXT_PATROL_POINT,
        GoalAction::Step => step(goal, a, host),
        GoalAction::Start => start(goal, a, host),
        GoalAction::Save => return i64::from(save(goal, host)),
        GoalAction::Load => return i64::from(load(goal, host)),
        GoalAction::Repair => return i64::from(repair(goal, host)),
        GoalAction::Evaluate => return i64::from(base_condition(b as i64)),
        _ => {}
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A host with one group of points (unit handles in order) and a log.
    #[derive(Default)]
    struct World {
        points: Vec<u64>,
        tiles: BTreeMap<u64, (i64, i64)>,
        command: i64,
        log: Vec<String>,
        file: Vec<u32>,
        reads: Vec<u32>,
        text: String,
    }
    const G: u64 = 0x6000;

    impl GoalHost for World {
        fn reference(&mut self, o: u64, g: bool) {
            self.log.push(format!("ref {o:x} {g}"));
        }
        fn dereference(&mut self, o: u64, g: bool) {
            self.log.push(format!("deref {o:x} {g}"));
        }
        fn unit_tile(&mut self, u: u64) -> (i64, i64) {
            *self.tiles.get(&u).unwrap_or(&(0, 0))
        }
        fn unit_id(&mut self, u: u64) -> u32 {
            u as u32
        }
        fn unit_valid(&mut self, _u: u64) -> bool {
            true
        }
        fn unit_command(&mut self, _u: u64) -> i64 {
            self.command
        }
        fn reset_path_attempts(&mut self, _g: u64) {
            self.log.push("attempts 0".into());
        }
        fn start_action(&mut self, u: u64, a: i64) {
            self.log.push(format!("start {u:x} {a}"));
        }
        fn find_unit(&mut self, id: u32, _c: bool) -> u64 {
            u64::from(id)
        }
        fn write_u32(&mut self, v: u32) -> i32 {
            self.file.push(v);
            0
        }
        fn write_bool(&mut self, v: bool) -> i32 {
            self.file.push(u32::from(v));
            0
        }
        fn read_u32(&mut self, v: &mut u32) -> i32 {
            *v = self.reads.remove(0);
            0
        }
        fn read_bool(&mut self, v: &mut bool) -> i32 {
            *v = self.reads.remove(0) != 0;
            0
        }
        fn unit_position(&mut self, u: u64) -> [f32; 3] {
            let (x, y) = self.unit_tile(u);
            [x as f32, y as f32, 0.0]
        }
        fn tile_location(&mut self, x: i64, y: i64) -> [f32; 3] {
            [x as f32, y as f32, 0.0]
        }
        fn tell_group(&mut self, u: u64, p: [f32; 3]) {
            self.log.push(format!("tell {u:x} {p:?}"));
        }
        fn set_physics_action(&mut self, _u: u64, _a: i64) {}
        fn set_animation(&mut self, _u: u64, _a: i64) {}
        fn drop_path(&mut self, _u: u64) {}
        fn new_goal(&mut self, _k: u8, _a: bool) -> u64 {
            0x7a7e_0f00
        }
        fn file_open(&mut self) -> bool {
            true
        }
        fn write_i32(&mut self, v: i32) -> i32 {
            self.file.push(v as u32);
            0
        }
        fn read_i32(&mut self, v: &mut i32) -> i32 {
            *v = self.reads.remove(0) as i32;
            0
        }
        fn append(&mut self, t: &str) {
            self.text.push_str(t);
        }
        fn append_class_name(&mut self, _u: u64) {}
    }

    #[test]
    fn the_empty_patrol_and_its_goal_share_the_same_world() {
        let mut world = crate::World::new();
        let goal = crate::units::goal_obj::goal_new_in(&mut world, crate::units::rust_goal::GOAL_PATROL, false, 0);
        NewPatrol(goal).attach(&mut world);
        let Some(GoalKind::Patrol(state)) = world.goals().kind_state(goal) else { panic!("patrol state") };
        let route = world.patrol_groups().get_raw(state.group.object()).unwrap();
        assert!(route.points().is_empty());
        assert!(state.forward);
        assert_eq!(state.target_handle(), 0);
        assert_eq!(world.patrol_groups().len(), 1);
    }

    #[test]
    fn a_patrol_reads_its_points_and_turns_back_in_the_goal_world() {
        let command = Box::new(crate::units::script::Action::new(ACTION_GET_NEXT_PATROL_POINT as u32));
        let mut world = crate::World::new();
        let mut actor = Box::new(crate::world::Unit::new(true));
        actor.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        actor.complex.mCommand = crate::ids::ActionHandle::from_raw(std::ptr::from_ref(command.as_ref()) as usize);
        actor.rts.mTileX = 12;
        let (_, mover) = world.units_mut().insert(actor, true);
        let point = |world: &mut crate::World, x| {
            let mut p = Box::new(crate::world::Unit::new(true));
            p.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            p.rts.mTileX = x;
            world.units_mut().insert(p, true).1
        };
        let first = point(&mut world, 8);
        let last = point(&mut world, 12);
        let goal = crate::units::goal_obj::goal_new_in(&mut world, crate::units::rust_goal::GOAL_PATROL, false, 0);
        for points in [vec![last], vec![first, last]] {
            let count = points.len();
            let group =
                world.patrol_groups_mut().alloc(crate::units::patrol_group::EeUnitsPatrolGroup::for_test(points));
            let p = Patrol { group: Held::Object(group.to_raw()), target: Held::Object(last), forward: true };
            world.goals_mut().set_kind_state(goal, GoalKind::Patrol(p));
            let actor = crate::world::UnitView::from_world_handle(&world, mover).unwrap();
            let (status, details) = RouteInfo::Tiles.read_in(&world, goal);
            assert_eq!(status, p);
            assert_eq!(details.tiles.len(), count);
            assert_eq!(details.count, count as u32);
            let step = advance_in(&world, goal, &actor);
            if count == 1 {
                assert!(step.is_none());
            } else {
                assert_eq!(step, Some((Patrol { forward: false, ..p }, first)));
            }
        }
    }

    impl PatrolHost for World {
        fn new_group(&mut self) -> u64 {
            self.log.push("new group".into());
            G
        }
        fn group_points(&mut self, _g: u64) -> u32 {
            self.points.len() as u32 + 1
        }
        fn group_point(&mut self, _g: u64, i: u32) -> u64 {
            // a NULL slot at the end
            self.points.get(i as usize).copied().unwrap_or(0)
        }
        fn group_next(&mut self, _g: u64, u: u64) -> u64 {
            if u == 0 {
                return self.points.first().copied().unwrap_or(0);
            }
            let i = self.points.iter().position(|p| *p == u).unwrap();
            self.points.get(i + 1).copied().unwrap_or(0)
        }
        fn group_previous(&mut self, _g: u64, u: u64) -> u64 {
            if u == 0 {
                return self.points.last().copied().unwrap_or(0);
            }
            let i = self.points.iter().position(|p| *p == u).unwrap();
            if i == 0 {
                0
            } else {
                self.points[i - 1]
            }
        }
        fn group_count(&mut self, _g: u64) -> u32 {
            self.points.len() as u32
        }
        fn group_id(&mut self, _g: u64) -> u32 {
            7
        }
        fn group_nearest(&mut self, _g: u64, x: i64, _y: i64) -> u64 {
            self.points.iter().copied().min_by_key(|p| (self.tiles[p].0 - x).abs()).unwrap_or(0)
        }
        fn player_group(&mut self, _u: u64, id: u32) -> u64 {
            if id == 7 {
                G
            } else {
                0
            }
        }
    }

    fn world() -> World {
        let mut w =
            World { points: vec![0x101, 0x102, 0x103], command: ACTION_GET_NEXT_PATROL_POINT, ..Default::default() };
        for (i, p) in w.points.iter().enumerate() {
            w.tiles.insert(*p, (10 * i as i64, 0));
        }
        w
    }

    #[test]
    fn order_uses_current_point_then_last_live_route_point() {
        let mut w = crate::World::new();
        let route = crate::units::patrol_group::EeUnitsPatrolGroup::for_test(vec![11, 22, 33]);
        let group = w.patrol_groups_mut().alloc(route).to_raw();
        let goal = w.goals_mut().alloc(9, false, 0).to_raw();
        let mut p = Patrol { group: Held::Object(group), target: Held::Object(11), forward: false };
        w.goals_mut().set_kind_state(goal, GoalKind::Patrol(p));
        assert_eq!(order_point(&w, goal), 11);
        p.target = Held::None;
        w.goals_mut().set_kind_state(goal, GoalKind::Patrol(p));
        assert_eq!(order_point(&w, goal), 33);
        w.patrol_groups_mut().remove_raw(group);
        assert_eq!(order_point(&w, goal), 0);
        assert!(matches!(w.goals_mut().take_kind_state(goal),Some(GoalKind::Patrol(old)) if old==p));
        assert_eq!(order_point(&w, goal), 0);
    }

    #[test]
    fn the_patrol_walks_and_turns_back() {
        let goal = 0x7a7e_0001u64;
        let mut w = world();
        create(goal, G, 0x101, &mut w);
        w.log.clear();
        // forward to the end, then back
        let mut seen = vec![];
        for _ in 0..5 {
            step(goal, 0x900, &mut w);
            seen.push(target(goal));
        }
        assert_eq!(seen, vec![0x102, 0x103, 0x102, 0x101, 0x102]);
        assert!(forward(goal));
        // each move: the old point released, the new one held, the attempts reset, the unit moving
        assert_eq!(&w.log[..4], ["deref 101 false", "ref 102 false", "attempts 0", "start 900 8000"]);
        // another command: nothing
        w.command = 5000;
        w.log.clear();
        step(goal, 0x900, &mut w);
        assert!(w.log.is_empty());
        destroy(goal, &mut w);
        assert_eq!(w.log, ["deref 6000 true", "deref 102 false"]);
        assert_eq!(target(goal), 0);
    }

    #[test]
    fn a_one_point_patrol_reached_stays() {
        let goal = 0x7a7e_0002u64;
        let mut w = world();
        w.points = vec![0x101];
        w.tiles.insert(0x900, (0, 0));
        create(goal, G, 0x101, &mut w);
        w.log.clear();
        step(goal, 0x900, &mut w);
        assert!(w.log.is_empty());
        destroy(goal, &mut w);
    }

    #[test]
    fn the_texts_and_the_dispatcher() {
        use crate::units::rust_goal::*;
        let goal = 0x7a7e_0006u64;
        let mut w = world();
        let mut io = EeUnitsGoalIo::default();
        body(GoalAction::NewPatrol, goal, G, 0x102, &mut io, &mut w);
        body(GoalAction::Dump, goal, 0, 0, &mut io, &mut w);
        assert_eq!(
            w.text,
            "OUT OF SYNCH DUMP:  EEUGPatrol - Patrol Group ID is 7\n\
             OUT OF SYNCH DUMP:  EEUGPatrol - Current Patrol Point #00000102\n\
             OUT OF SYNCH DUMP:  EEUGPatrol - Going Forward Flag is 1\n"
        );
        w.text.clear();
        body(GoalAction::DebugLine, goal, 0, 0, &mut io, &mut w);
        body(GoalAction::DebugText, goal, 0, 0, &mut io, &mut w);
        assert_eq!(w.text, "pat 3:Patrol\nPatrol Points: 3Patrol Points: ( {0,0} {10,0} {20,0}  )\n");
        assert_eq!(body(GoalAction::StartAction, goal, 0, 0, &mut io, &mut w), 8020);
        assert_eq!(body(GoalAction::Evaluate, goal, 0x900, 9014, &mut io, &mut w), 1);
        assert_eq!(body(GoalAction::Evaluate, goal, 0x900, 2003, &mut io, &mut w), 0);
        body(GoalAction::Destination, goal, 0x900, 0, &mut io, &mut w);
        assert_eq!(io.f[..3], [10.0, 0.0, 0.0]);
        assert_eq!(w.log.last().unwrap(), "tell 900 [10.0, 0.0, 0.0]");
        // the copy starts at the point before the current one, in the same group
        let copy = body(GoalAction::Clone, goal, 0, 1, &mut io, &mut w) as u64;
        assert_eq!((group(copy), target(copy)), (G, 0x101));
        // no group: no text past the count
        let empty = 0x7a7e_0007u64;
        create(empty, 0, 0, &mut w);
        w.text.clear();
        debug_text(empty, &mut w);
        assert_eq!(w.text, "Patrol\nPatrol Points: 0");
        for g in [goal, copy, empty] {
            destroy(g, &mut w);
        }
    }

    #[test]
    fn start_clone_checksum_save_load_repair() {
        let goal = 0x7a7e_0003u64;
        let mut w = world();
        create_empty(goal, &mut w);
        assert_eq!(group(goal), G);
        // the start picks the nearest point
        w.tiles.insert(0x900, (19, 0));
        start(goal, 0x900, &mut w);
        assert_eq!(target(goal), 0x103);
        assert_eq!(clone_target(goal, &mut w), 0x102);
        assert_eq!(checksum(goal, &mut w), 7 + 0x103 + 1);
        save(goal, &mut w);
        assert_eq!(w.file, vec![7, 0x103, 1]);
        // load into another goal: the ids, then the repair resolves them
        let other = 0x7a7e_0004u64;
        create_empty(other, &mut w);
        w.reads = vec![7, 0x102, 0];
        w.log.clear();
        assert_eq!(load(other, &mut w), 0);
        assert_eq!(w.log, ["deref 6000 true"]);
        assert_eq!((target(other), group(other), forward(other)), (0, 0, false));
        assert_eq!(repair(other, &mut w), 0);
        assert_eq!((target(other), group(other)), (0x102, G));
        // a saved point of -1: none, status 3
        let third = 0x7a7e_0005u64;
        create_empty(third, &mut w);
        w.reads = vec![u32::MAX, u32::MAX, 1];
        load(third, &mut w);
        assert_eq!(repair(third, &mut w), 3);
        for g in [goal, other, third] {
            destroy(g, &mut w);
        }
    }
}
