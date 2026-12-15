//! TEST ONLY: the dry host (the units' lane, round 2; it was C++, `EEUnitHost.cpp`'s `sDry` branches). Each
//! sweep case owns a fresh dry host. Every group command body used by `ffi::unit_order`
//! runs over `DryHost` instead of the game's host: every call logs what it would do and answers without changing the
//! world (no group, goal, draw, order or effect: groups are plain unit lists, a goal a record of its arguments, a draw a
//! counter), so a body's decisions over the live world can be recorded at any point of a game without changing it. The
//! reads (the map's height, the nearest town's patrol point, a route, a unit's type) are the game host's; Fill takes the
//! selection's units by the store's test (`group::fill_members`), the keeps test the objects as the originals did (the
//! store's keep tests are compared with the objects': a disagreement counts as a mismatch); the spreads keep the group
//! as it is (logged). The group command sweep (group_sweep.rs) writes the log as its USGC record, the gate
//! of the bodies (tools/sim_capture.py), so every word below is the C++ dry host's, in its order.

use std::ffi::c_void;

use crate::units::host::EE_UNIT_ID_NONE;
use crate::units::host::{EeGoalSpec, GoalHandle, Host, HostRef};

/// USGC output fields. Constructor numbers are recorded for comparisons only.
pub(super) struct GoalTrace {
    pub tag: u32,
    pub kind: u8,
    pub units: [u32; 2],
    pub point: [f32; 3],
    pub first: bool,
    second: bool,
    pub route: HostRef,
}
pub(super) fn goal_trace(spec: EeGoalSpec) -> GoalTrace {
    use EeGoalSpec::*;
    let base = |tag, kind, first| GoalTrace {
        tag,
        kind,
        first,
        second: false,
        units: [EE_UNIT_ID_NONE; 2],
        point: [0.; 3],
        route: HostRef(std::ptr::null_mut()),
    };
    match spec {
        Explore { b1c } => base(1, 10, b1c),
        AttackGround { point, b1c } => GoalTrace { point, ..base(2, 3, b1c) },
        AttackUnit { attacker, target, b1c, convert } => {
            GoalTrace { units: [attacker, target], second: convert, ..base(3, 2, b1c) }
        }
        Gather { resource, dropoff, b1c } => GoalTrace { units: [resource, dropoff], ..base(4, 6, b1c) },
        Heal { target, b1c } => GoalTrace { units: [target, EE_UNIT_ID_NONE], ..base(5, 15, b1c) },
        Patrol { b1c } => base(6, 9, b1c),
        PatrolRoute { route, target, b1c } => GoalTrace { route, units: [target, EE_UNIT_ID_NONE], ..base(7, 9, b1c) },
        Location { point, forced, rotating, .. } => GoalTrace { point, second: rotating, ..base(8, 1, forced) },
        Unload { first, tile: [x, y], b1c } => {
            GoalTrace { units: [first, EE_UNIT_ID_NONE], point: [x, y, 0.], ..base(9, 8, b1c) }
        }
        Move { point: [x, y], b1c } => GoalTrace { point: [x, y, 0.], ..base(if b1c { 11 } else { 10 }, 1, false) },
        Cast { caster, target, b1c, .. } => GoalTrace { units: [caster, target], ..base(12, 11, b1c) },
        Build { target, b1c } => GoalTrace { units: [target, EE_UNIT_ID_NONE], ..base(13, 4, b1c) },
    }
}

// the log's events (the words after each code are its values)
const NEW_GROUP: u32 = 1; // tag
const FILL: u32 = 2; // tag, selection tag, sort, slot, the count, the ids
const RELEASE: u32 = 3; // tag
const PENDING: u32 = 4; // player id, tag
const KEEP_MOBILE: u32 = 5; // tag, the count, the ids kept
const KEEP_GROUND: u32 = 6; // tag, the count, the ids kept
const CLEAR_GOAL: u32 = 7; // tag
const LOG_GOAL_NEW: u32 = 8; // ctor, unit a, unit b, the point's three bits, flag a, flag b, the route (2 words), made
const LOG_GOAL_RELEASE: u32 = 9; // ctor
const SET_GOAL: u32 = 10; // tag, ctor, queued
const SET_ACTION: u32 = 11; // tag, action
const PLAN: u32 = 12; // tag
const RANDOM: u32 = 13; // low, high, the answer
const ACKNOWLEDGE: u32 = 14; // player id, tag, index, the unit at it
const MAP_HEIGHT: u32 = 15; // x, y, the height (bits)
const SEND_COMMAND: u32 = 16; // tag, target, player id, command, queue
const ACKNOWLEDGE_UNIT: u32 = 17; // player id, unit
const TOWN_POINT: u32 = 18; // unit, found, the point
const ADD_UNIT_TILE: u32 = 19; // unit, target, player id, the target's tile x, y
const ROUTE: u32 = 20; // unit, the route (2 words)
                       // 21: a unit's type (never logged)
const QUEUED: u32 = 22; // tag, queued
const SPREAD_RESOURCE: u32 = 23; // tag, target
const SPREAD_TILE: u32 = 24; // tag, x, y
const ADD_BUILD_TARGET: u32 = 25; // unit, target
const ORDER_REPAIR: u32 = 26; // unit, target
const ADD_MEMBER: u32 = 27; // tag, unit
const KEEP_NON_CITIZENS: u32 = 28; // tag, the count, the ids kept
const LONE_PATROL: u32 = 29; // player id, x, y
const INSERT_POINT: u32 = 30; // unit, player id, x, y
const LOG_GOAL_ROUTE: u32 = 31; // unit, the route (2 words)
const ADD_POINT: u32 = 32; // the route (2 words), player id, x, y
const LOG_GOAL_ADD_POINT: u32 = 33; // ctor, player id, x, y
const SPREAD_UNIT: u32 = 34; // tag, target, x, y
const COMPLEX_OF: u32 = 35; // unit, its complex unit
const PATH_POINT: u32 = 36; // unit, x, y in, x, y out, the height (bits)
const RESET_PATHS: u32 = 37; // tag
const KEEP_CITIZENS: u32 = 38; // tag, the count, the ids kept
const WALL_PLAN: u32 = 39; // player id, technology, the start's and end's bits (the dry plan makes 2 pieces)
const WALL_BUILD: u32 = 40; // tag
const WALL_RELEASE: u32 = 41; // -
const SPREAD_UNLOAD: u32 = 42; // tag, x, y
const CAN_UNLOAD: u32 = 43; // unit, the answer
const SET_TRANSPORT: u32 = 44; // ctor, unit
const CAN_UNLOAD_THERE: u32 = 45; // ctor (the dry answer: yes)
const UNLOAD_WARNING: u32 = 46; // player id, x, y
const TECH_CLASS: u32 = 47; // player id, technology, found, the class
const CAPITOLS: u32 = 48; // player id, the count
const CAN_PRODUCE: u32 = 49; // player id, technology (the dry answer: yes, not asked)
const CAN_PLACE: u32 = 50; // player id, unit type, x, y, the real answer (the dry answer: yes)
const MAKE_BUILDING: u32 = 51; // player id, unit type, x, y (the dry building: DRY_BUILDING)
const FREE_FARMS: u32 = 52; // unit, the count, the ids (a unit the dry host does not know: two dry farms)
const SORT_FARMS: u32 = 53; // x, y, greater, the count, the ids before, the ids after
const ADD_FARM: u32 = 54; // unit, target
const ORDER_BUILD: u32 = 55; // unit, target
const START_ACTION: u32 = 56; // unit, action
const LOAD_FARM: u32 = 57; // unit, the farm
const DROP_SITES: u32 = 58; // farm, found, the count, the ids
const CAN_TAKE: u32 = 59; // target, unit, the answer
const DROP_GATHERED: u32 = 60; // unit
const WORK_FARM: u32 = 61; // farm, unit
const UNIT_SET_GOAL: u32 = 62; // unit, ctor
const FINISH: u32 = 63; // tag
const CALAMITY_OF: u32 = 64; // player id, technology, found, class enum, cast by all
const CAN_CAST: u32 = 65; // unit, x, y, target (the dry answer: 0, it can; not asked)
const CONTAINS: u32 = 66; // player id, technology, unit type, the answer
const POWER: u32 = 67; // unit, its power
const COST: u32 = 68; // the cost
const UNIT_PLAYER: u32 = 69; // unit, its player's id
const SPLIT: u32 = 70; // tag, technology, target, the count, the ids kept
const CLONE: u32 = 71; // ctor
const REMOVE_UNIT: u32 = 72; // tag, unit
const CLEAR_GOALS: u32 = 73; // unit
const PLAYER_SELECTION: u32 = 74; // player id
const CLEAR_QUEUE: u32 = 75; // unit, queue
const CLEAR_ALL_QUEUES: u32 = 76; // unit
const QUEUE_GOAL: u32 = 77; // unit, ctor, queue
const QUEUE_TIMER: u32 = 78; // unit, queue, ms
const LOG_GOAL_STATE_CLONE: u32 = 79; // unit, its goal's kind
const GARRISON_LOAD: u32 = 80; // garrison (the dry answer: valid)
const QUEUE_CLEAR: u32 = 81; // unit, queue
const CLEAR_AIR_TRAFFIC: u32 = 82; // unit, its air traffic type
const REFRESH_GOALS: u32 = 83; // unit
const CLEAR_BUILD_TARGETS: u32 = 84; // unit
const LOG_ACTION_CHANGED: u32 = 85; // unit
const HALT: u32 = 86; // unit
const LOAD_GOAL: u32 = 87; // unit, kind, found
const ADD_LOAD_UNITS: u32 = 88; // ctor, the count, the ids
const NEW_LOAD: u32 = 89; // kind, carrier, flag, the count, the ids
const LOAD_FIELDS: u32 = 90; // ctor, valid, the tile x, y
const EVENT: u32 = 91; // player id, x, y, code
const ADD_UNIT: u32 = 92; // tag, unit
const FILTER: u32 = 93; // transport, the count kept, the ids, the count rejected, the ids
const QUEUE_RESEARCH: u32 = 94; // unit, technology, front
const HACK_UNIT: u32 = 95; // unit type, x, y (bits), player id
const HACK_BUILDING: u32 = 96; // unit type, x, y, player id

/// The dry goals made without a goal spec: a unit's active goal's clone, the garrison's load goal; a carrier's load
/// goal (the real one, read through) and a load goal the dry host made.
const CTOR_GOAL_STATE: u32 = 0x101;
const CTOR_GARRISON_LOAD: u32 = 0x102;
const CTOR_OLD_LOAD: u32 = 0x103;
const CTOR_NEW_LOAD: u32 = 0x104;
/// `kGoalLoadGarrison`
const GOAL_LOAD_GARRISON: u8 = 12;
/// The dry building (`EEMakeBuilding` makes none) and the two dry farms (ids no unit has).
const DRY_BUILDING: u32 = 0x7e00_0002;
const DRY_FARMS: [u32; 2] = [0x7e00_0004, 0x7e00_0003];

#[derive(Clone, Copy)]
struct DryGoal {
    ctor: u32,
    kind: u8,
    /// a load goal's carrier
    unit: u32,
    /// a carrier's real load goal (its reads are made on it; null: none)
    real: *mut c_void,
}

/// One sweep case owns the dry groups, goals, draws and log. Only reads reach the game.
pub(super) struct DryHost<G> {
    game: G,
    /// the dry groups' units (ids; EE_UNIT_ID_NONE for a unit no id resolves), by tag (0: the sweep's selection)
    groups: Vec<Vec<u32>>,
    goals: Vec<DryGoal>,
    log: Vec<u32>,
    mismatches: u32,
    draws: u32,
}

fn bits(v: f32) -> u32 {
    v.to_bits()
}

/// A group as the bodies hold it: its tag + 1 (never dereferenced: every group call is the dry host's).
fn group_ref(tag: usize) -> HostRef {
    HostRef((tag + 1) as *mut c_void)
}

fn tag(group: HostRef) -> usize {
    group.0 as usize - 1
}

/// `EEGroup::RemoveUnit` over a dry group: its first place.
fn remove_first(units: &mut Vec<u32>, unit: u32) {
    if let Some(i) = units.iter().position(|&u| u == unit) {
        units.remove(i);
    }
}

/// Read a selection from the live generation, including the stationary
/// airport exception. No callbacks can change membership during this pass.
fn retain_mobile(world: &crate::World, units: &mut Vec<u32>) {
    units.retain(|&id| {
        let Some(u) = crate::units::ffi::resolve_unit_in(world, id) else { return false };
        if !u.complex.mIsCommandable || u.unit.mHitPoints <= 0 {
            return false;
        }
        let stats = u.unit.mStats.and_then(|stats| world.upgrade(stats.raw_u64()));
        stats.is_some_and(|stats| stats.fields.mMaxVelocity != 0.0)
            || u.unit
                .mUnitClass
                .and_then(|class| world.class(class))
                .is_some_and(|class| class.fields.mUnitType == crate::unit_ids::EEUnitTypeID::kUnitTypeAirport as u32)
    });
}

/// Reads needed only for dry command capture. The game host supplies
/// the very same owner for the dry log and the orders it delegates.
pub(super) trait SweepReads: Host {
    fn resolved(&self, unit: u32) -> u32;
    fn pid(&self, player: HostRef) -> u32;
    fn keep_mobile(&self, units: &mut Vec<u32>);
    fn caster_type(&self, id: u32) -> Option<u32>;
    fn goal_state_kind(&self, id: u32) -> u8;
    fn tile(&self, id: u32) -> (i64, i64);
    fn route_words(&self, route: *mut std::ffi::c_void) -> [u32; 2];
}

#[cfg(not(test))]
impl SweepReads for crate::units::host::GameHost<(), &dyn crate::world::game_hooks::GameWorld> {
    fn resolved(&self, unit: u32) -> u32 {
        self.owner.inspect(|w| {
            if w.unit_ids.resolve(unit, crate::units::ffi::UnitLookup::Live) != 0 {
                unit
            } else {
                EE_UNIT_ID_NONE
            }
        })
    }
    /// `PlayerID(player)`: `mPlayerID`
    fn pid(&self, player: HostRef) -> u32 {
        self.owner.inspect(|w| w.player_by_handle(player.0 as u64).map_or(0, |p| p.raw_id()))
    }

    fn keep_mobile(&self, units: &mut Vec<u32>) {
        self.owner.inspect(|world| retain_mobile(world, units));
    }

    /// Copy the caster's type before querying power, cost or technology.
    fn caster_type(&self, id: u32) -> Option<u32> {
        crate::units::uh_body::game::UhGame(self.owner).inspect_order(id, |order| {
            let u = order.unit()?;
            let class = order.world.class(u.unit.mUnitClass?)?;
            (u.complex.mIsCommandable && u.unit.mHitPoints > 0 && class.fields.mHasSpecialAttack)
                .then_some(class.fields.mUnitType)
        })
    }

    fn goal_state_kind(&self, id: u32) -> u8 {
        crate::units::uh_body::game::UhGame(self.owner).inspect_order(id, |order| {
            let Some(unit) = order.unit() else { return 0 };
            crate::world::UnitView::from_world_handle(order.world, unit.as_handle())
                .and_then(|view| view.goal_in(order.world))
                .map_or(0, |(kind, _)| kind)
        })
    }

    fn tile(&self, id: u32) -> (i64, i64) {
        crate::units::uh_body::game::UhGame(self.owner).inspect_order(id, |order| {
            order.unit().map_or((0, 0), |u| (i64::from(u.rts.mTileX), i64::from(u.rts.mTileY)))
        })
    }

    /// A route's two words: its points' count + 1 (0: none) and its first point's id (heap addresses differ between
    /// runs).
    fn route_words(&self, route: *mut std::ffi::c_void) -> [u32; 2] {
        if route.is_null() {
            return [0, crate::units::host::EE_UNIT_ID_NONE];
        }
        self.owner.inspect(|world| {
            let points = world.patrol_groups().get_raw(route as u64).map_or(&[][..], |route| route.points());
            let first = points
                .first()
                .and_then(|&handle| world.units().get_by_handle(handle))
                .map_or(crate::units::host::EE_UNIT_ID_NONE, |unit| unit.rts.mUnitID);
            [points.len() as u32 + 1, first]
        })
    }
}

#[cfg(test)]
impl SweepReads for crate::units::host::tests::MockHost {
    // The mock host has no live unit registry.
    fn resolved(&self, _unit: u32) -> u32 {
        EE_UNIT_ID_NONE
    }
    fn pid(&self, player: HostRef) -> u32 {
        player.0 as usize as u32
    }
    fn keep_mobile(&self, _units: &mut Vec<u32>) {}
    fn caster_type(&self, _id: u32) -> Option<u32> {
        Some(1)
    }
    fn goal_state_kind(&self, _id: u32) -> u8 {
        0
    }
    fn tile(&self, id: u32) -> (i64, i64) {
        (i64::from(id), i64::from(id) + 1)
    }
    fn route_words(&self, route: *mut std::ffi::c_void) -> [u32; 2] {
        if route.is_null() {
            [0, crate::units::host::EE_UNIT_ID_NONE]
        } else {
            [1, crate::units::host::EE_UNIT_ID_NONE]
        }
    }
}

impl<G: SweepReads> DryHost<G> {
    pub(super) fn new(game: G, units: &[u32]) -> Self {
        Self { game, groups: vec![units.to_vec()], goals: Vec::new(), log: Vec::new(), mismatches: 0, draws: 0 }
    }

    /// Group zero always holds the sweep's selection.
    pub(super) fn selection(&self) -> HostRef {
        group_ref(0)
    }

    pub(super) fn finish(self) -> (Vec<u32>, u32) {
        (self.log, self.mismatches)
    }

    fn log(&mut self, words: &[u32]) {
        self.log.extend_from_slice(words);
    }

    fn log_ids(log: &mut Vec<u32>, ids: &[u32]) {
        log.push(ids.len() as u32);
        log.extend_from_slice(ids);
    }

    fn log_route(&mut self, route: HostRef) {
        self.log(&self.game.route_words(route.0));
    }

    fn log_group(&mut self, code: u32, group: HostRef) {
        self.log(&[code, tag(group) as u32]);
        Self::log_ids(&mut self.log, &self.groups[tag(group)]);
    }

    fn new_goal(&mut self, goal: DryGoal) -> *mut c_void {
        self.goals.push(goal);
        self.goals.len() as *mut c_void
    }

    fn goal_of(&self, goal: *mut c_void) -> DryGoal {
        self.goals[goal as usize - 1]
    }

    fn handle(&mut self, goal: DryGoal) -> GoalHandle {
        GoalHandle::from_ptr(self.new_goal(goal)).expect("a dry goal's handle")
    }

    fn keep(&mut self, group: HostRef, code: u32, filter: crate::units::group::MemberFilter) {
        self.mismatches += self.game.check_members(&mut self.groups[tag(group)], filter);
        self.log_group(code, group);
    }
}

impl<G: SweepReads> Host for DryHost<G> {
    type Draw = ();
    fn unit(&mut self, id: u32) -> Option<crate::units::store::EeUnitRecord> {
        self.game.unit(id)
    }
    fn group_ids(&mut self, group: HostRef, out: &mut Vec<u32>) {
        out.clone_from(&self.groups[tag(group)]);
    }
    fn goal_new(&mut self, spec: &EeGoalSpec) -> Option<GoalHandle> {
        use EeGoalSpec::*;
        let made = match *spec {
            AttackUnit { target, .. }
            | Heal { target, .. }
            | Build { target, .. }
            | Cast { caster: target, .. }
            | Unload { first: target, .. } => self.game.resolved(target) != EE_UNIT_ID_NONE,
            _ => true,
        };
        let trace = goal_trace(*spec);
        let [x, y, z] = trace.point.map(bits);
        self.log(&[
            LOG_GOAL_NEW,
            trace.tag,
            trace.units[0],
            trace.units[1],
            x,
            y,
            z,
            u32::from(trace.first),
            u32::from(trace.second),
        ]);
        match *spec {
            Location { facing, group_movement, .. } => self.log(&[bits(facing), u32::from(group_movement)]),
            Cast { tile: [x, y], technology, .. } => self.log(&[x as u32, y as u32, technology as u32]),
            _ => {}
        }
        self.log_route(trace.route);
        self.log(&[u32::from(made)]);
        made.then(|| self.handle(DryGoal { ctor: trace.tag, kind: trace.kind, unit: 0, real: std::ptr::null_mut() }))
    }
    fn goal_kind(&mut self, goal: &GoalHandle) -> u8 {
        self.goal_of(goal.as_ptr()).kind
    }
    fn goal_release(&mut self, goal: GoalHandle) {
        self.log(&[LOG_GOAL_RELEASE, self.goal_of(goal.as_ptr()).ctor]);
    }
    fn active_group_new(&mut self, _player: HostRef) -> HostRef {
        self.groups.push(Vec::new());
        let t = self.groups.len() - 1;
        self.log(&[NEW_GROUP, t as u32]);
        group_ref(t)
    }
    fn group_fill(&mut self, group: HostRef, selection: HostRef, sort: i32, slot: i32) {
        // EEActiveGroup::Fill: the units the store's test takes, in the selection's order (the dry host sorts neither
        // the selection nor the group: the sort is logged)
        let from = &self.groups[tag(selection)];
        let taken = crate::units::ffi::fill_members(from, i64::from(slot));
        self.groups[tag(group)] = taken.iter().map(|&k| from[k as usize]).collect();
        self.log(&[FILL, tag(group) as u32, tag(selection) as u32, sort as u32, slot as u32]);
        Self::log_ids(&mut self.log, &self.groups[tag(group)]);
    }
    fn group_release(&mut self, group: HostRef) {
        self.log(&[RELEASE, tag(group) as u32]);
    }
    fn pending_push(&mut self, player: HostRef, group: HostRef) {
        self.log(&[PENDING, self.game.pid(player), tag(group) as u32]);
    }
    fn group_keep_mobile(&mut self, group: HostRef) {
        self.game.keep_mobile(&mut self.groups[tag(group)]);
        self.log_group(KEEP_MOBILE, group);
    }
    fn group_clear_goal(&mut self, group: HostRef) {
        self.log(&[CLEAR_GOAL, tag(group) as u32]);
    }
    fn group_set_goal(&mut self, group: HostRef, goal: GoalHandle, queued: bool) {
        self.log(&[SET_GOAL, tag(group) as u32, self.goal_of(goal.as_ptr()).ctor, u32::from(queued)]);
    }
    fn group_set_action(&mut self, group: HostRef, action: i32) {
        self.log(&[SET_ACTION, tag(group) as u32, action as u32]);
    }
    fn group_plan(&mut self, group: HostRef) {
        self.log(&[PLAN, tag(group) as u32]);
    }
    fn random(&mut self, _: Self::Draw, low: i32, high: i32) -> i32 {
        // no draw: the answers walk the range
        let answer = if high >= low {
            let draw = self.draws;
            self.draws = self.draws.wrapping_add(1);
            low.wrapping_add((draw % (high.wrapping_sub(low).wrapping_add(1) as u32)) as i32)
        } else {
            low
        };
        self.log(&[RANDOM, low as u32, high as u32, answer as u32]);
        answer
    }
    fn play_acknowledgement(&mut self, player: HostRef, group: HostRef, index: i32) {
        let units = &self.groups[tag(group)];
        let unit = usize::try_from(index).ok().and_then(|i| units.get(i).copied()).unwrap_or(EE_UNIT_ID_NONE);
        self.log(&[ACKNOWLEDGE, self.game.pid(player), tag(group) as u32, index as u32, unit]);
    }
    fn map_height(&mut self, x: f32, y: f32) -> f32 {
        let h = self.game.map_height(x, y);
        self.log(&[MAP_HEIGHT, bits(x), bits(y), bits(h)]);
        h
    }
    fn group_keep_ground_attackers(&mut self, group: HostRef) {
        self.keep(group, KEEP_GROUND, crate::units::group::MemberFilter::GroundAttackers);
    }
    fn send_group_command(&mut self, group: HostRef, target: u32, player: HostRef, command: i32, queue: i32) {
        self.log(&[SEND_COMMAND, tag(group) as u32, target, self.game.pid(player), command as u32, queue as u32]);
    }
    fn acknowledge_unit(&mut self, player: HostRef, unit: u32) {
        self.log(&[ACKNOWLEDGE_UNIT, self.game.pid(player), unit]);
    }
    fn town_patrol_point(&mut self, unit: u32) -> Option<u32> {
        let point = self.game.town_patrol_point(unit);
        self.log(&[TOWN_POINT, unit, u32::from(point.is_some()), point.unwrap_or(EE_UNIT_ID_NONE)]);
        point
    }
    fn patrol_add_unit_tile(&mut self, unit: u32, target: u32, player: HostRef) {
        let (x, y) = self.game.tile(target);
        self.log(&[ADD_UNIT_TILE, unit, target, self.game.pid(player), bits(x as f32), bits(y as f32)]);
    }
    fn unit_patrol_group(&mut self, unit: u32) -> HostRef {
        let route = self.game.unit_patrol_group(unit);
        self.log(&[ROUTE, unit]);
        self.log_route(route);
        route
    }
    fn command_unit_type(&mut self, unit: u32) -> i64 {
        self.game.command_unit_type(unit)
    }
    fn check_members(&self, ids: &mut Vec<u32>, filter: crate::units::group::MemberFilter) -> u32 {
        self.game.check_members(ids, filter)
    }
    fn group_set_queued(&mut self, group: HostRef, queued: bool) {
        self.log(&[QUEUED, tag(group) as u32, u32::from(queued)]);
    }
    fn group_spread_around_resource(&mut self, group: HostRef, target: u32) {
        self.log(&[SPREAD_RESOURCE, tag(group) as u32, target]);
    }
    fn group_spread_around_tile(&mut self, group: HostRef, x: i64, y: i64) {
        self.log(&[SPREAD_TILE, tag(group) as u32, x as u32, y as u32]);
    }
    fn unit_add_build_target(&mut self, unit: u32, target: u32) {
        self.log(&[ADD_BUILD_TARGET, unit, target]);
    }
    fn unit_order_repair(&mut self, unit: u32, target: u32) {
        self.log(&[ORDER_REPAIR, unit, target]);
    }
    fn group_add_member(&mut self, group: HostRef, unit: u32) {
        self.log(&[ADD_MEMBER, tag(group) as u32, unit]);
    }
    fn group_keep_non_citizens(&mut self, group: HostRef) {
        self.keep(group, KEEP_NON_CITIZENS, crate::units::group::MemberFilter::NonCitizens);
    }
    fn patrol_new_lone(&mut self, player: HostRef, x: f32, y: f32) {
        self.log(&[LONE_PATROL, self.game.pid(player), bits(x), bits(y)]);
    }
    fn patrol_insert_point_at(&mut self, unit: u32, x: f32, y: f32, player: HostRef) {
        self.log(&[INSERT_POINT, unit, self.game.pid(player), bits(x), bits(y)]);
    }
    fn unit_goal_patrol_route(&mut self, unit: u32) -> HostRef {
        let route = self.game.unit_goal_patrol_route(unit);
        self.log(&[LOG_GOAL_ROUTE, unit]);
        self.log_route(route);
        route
    }
    fn patrol_add_point(&mut self, route: HostRef, x: f32, y: f32, player: HostRef) {
        self.log(&[ADD_POINT]);
        self.log_route(route);
        self.log(&[self.game.pid(player), bits(x), bits(y)]);
    }
    fn goal_patrol_add_point(&mut self, goal: &GoalHandle, x: f32, y: f32, player: HostRef) {
        self.log(&[LOG_GOAL_ADD_POINT, self.goal_of(goal.as_ptr()).ctor, self.game.pid(player), bits(x), bits(y)]);
    }
    fn group_spread_around_unit(&mut self, group: HostRef, target: u32, x: i64, y: i64) {
        self.log(&[SPREAD_UNIT, tag(group) as u32, target, x as u32, y as u32]);
    }
    fn unit_complex_id(&mut self, unit: u32) -> u32 {
        let id = self.game.unit_complex_id(unit);
        self.log(&[COMPLEX_OF, unit, id]);
        id
    }
    fn path_to_point(&mut self, first: u32, x: f32, y: f32) -> (f32, f32, f32) {
        let (nx, ny, z) = self.game.path_to_point(first, x, y);
        self.log(&[PATH_POINT, first, bits(x), bits(y), bits(nx), bits(ny), bits(z)]);
        (nx, ny, z)
    }
    fn group_reset_paths(&mut self, group: HostRef) {
        self.log(&[RESET_PATHS, tag(group) as u32]);
    }
    fn group_keep_citizens(&mut self, group: HostRef) {
        self.keep(group, KEEP_CITIZENS, crate::units::group::MemberFilter::Citizens);
    }
    fn wall_plan(&mut self, player: HostRef, technology: i32, start: (f32, f32), end: (f32, f32)) -> Vec<u64> {
        self.log(&[
            WALL_PLAN,
            self.game.pid(player),
            technology as u32,
            bits(start.0),
            bits(start.1),
            bits(end.0),
            bits(end.1),
        ]);
        // the dry plan's pieces (never read: the dry build only logs)
        vec![0; 2]
    }
    fn wall_build(&mut self, group: HostRef, _pieces: &[u64]) {
        self.log(&[WALL_BUILD, tag(group) as u32]);
        // The dry plan always yields two pieces. Preserve the historical end-of-plan trace.
        self.log(&[WALL_RELEASE]);
    }
    fn group_spread_for_unload(&mut self, group: HostRef, x: i64, y: i64) {
        self.log(&[SPREAD_UNLOAD, tag(group) as u32, x as u32, y as u32]);
    }
    fn unit_can_unload(&mut self, unit: u32) -> bool {
        let r = self.game.unit_can_unload(unit);
        self.log(&[CAN_UNLOAD, unit, u32::from(r)]);
        r
    }
    fn choose_transport(&mut self, ids: &[u32], goal: Option<&GoalHandle>) -> Option<u32> {
        let unit = ids.iter().copied().find(|&id| self.unit_can_unload(id))?;
        if let Some(goal) = goal {
            self.log(&[SET_TRANSPORT, self.goal_of(goal.as_ptr()).ctor, unit]);
        }
        Some(unit)
    }
    fn goal_can_unload(&mut self, goal: &GoalHandle) -> bool {
        self.log(&[CAN_UNLOAD_THERE, self.goal_of(goal.as_ptr()).ctor]);
        true
    }
    fn unload_warning(&mut self, player: HostRef, x: i64, y: i64) {
        self.log(&[UNLOAD_WARNING, self.game.pid(player), x as u32, y as u32]);
    }
    fn technology_unit_class(&mut self, player: HostRef, technology: i32) -> Option<i32> {
        let class = self.game.technology_unit_class(player, technology);
        self.log(&[
            TECH_CLASS,
            self.game.pid(player),
            technology as u32,
            u32::from(class.is_some()),
            class.unwrap_or(-1) as u32,
        ]);
        class
    }
    fn player_num_capitols(&mut self, player: HostRef) -> i32 {
        let n = self.game.player_num_capitols(player);
        self.log(&[CAPITOLS, self.game.pid(player), n as u32]);
        n
    }
    fn can_produce(&mut self, player: HostRef, technology: i32) -> bool {
        // yes without asking (so the sweep reaches the rest of the body; CanProduce's cost reads are the tech
        // capture's TCST records, which the sweep must not add)
        self.log(&[CAN_PRODUCE, self.game.pid(player), technology as u32]);
        true
    }
    fn can_place_on_tile(&mut self, player: HostRef, unit_type: i32, x: i64, y: i64) -> bool {
        let r = self.game.can_place_on_tile(player, unit_type, x, y);
        self.log(&[CAN_PLACE, self.game.pid(player), unit_type as u32, x as u32, y as u32, u32::from(r)]);
        true
    }
    fn free_farms(&mut self, unit: u32, out: &mut Vec<u32>) {
        // a unit the dry host does not know (the dry building's complex unit): its two dry farms
        if self.game.resolved(unit) != EE_UNIT_ID_NONE {
            self.game.free_farms(unit, out);
        } else {
            *out = DRY_FARMS.to_vec();
        }
        self.log(&[FREE_FARMS, unit]);
        Self::log_ids(&mut self.log, out);
    }
    fn sort_farms(&mut self, farms: &mut [u32], x: i64, y: i64, greater: bool) {
        let before = farms.to_vec();
        self.game.sort_farms(farms, x, y, greater);
        self.log(&[SORT_FARMS, x as u32, y as u32, u32::from(greater)]);
        Self::log_ids(&mut self.log, &before);
        self.log(farms);
    }
    fn unit_add_farm_target(&mut self, unit: u32, target: u32) {
        self.log(&[ADD_FARM, unit, target]);
    }
    fn unit_order_build(&mut self, unit: u32, target: u32) {
        self.log(&[ORDER_BUILD, unit, target]);
    }
    fn unit_start_action(&mut self, unit: u32, action: i32) {
        self.log(&[START_ACTION, unit, action as u32]);
    }
    fn unit_load_farm(&mut self, unit: u32) -> u32 {
        let farm = self.game.unit_load_farm(unit);
        self.log(&[LOAD_FARM, unit, farm]);
        farm
    }
    fn farm_drop_sites(&mut self, farm: u32, out: &mut Vec<u32>) -> bool {
        let found = self.game.farm_drop_sites(farm, out);
        self.log(&[DROP_SITES, farm, u32::from(found)]);
        Self::log_ids(&mut self.log, out);
        found
    }
    fn can_take(&mut self, target: u32, unit: u32) -> bool {
        let r = self.game.can_take(target, unit);
        self.log(&[CAN_TAKE, target, unit, u32::from(r)]);
        r
    }
    fn unit_drop_gathered(&mut self, unit: u32) {
        self.log(&[DROP_GATHERED, unit]);
    }
    fn work_farm(&mut self, farm: u32, unit: u32) {
        self.log(&[WORK_FARM, farm, unit]);
    }
    fn unit_set_goal(&mut self, unit: u32, goal: GoalHandle) {
        self.log(&[UNIT_SET_GOAL, unit, self.goal_of(goal.as_ptr()).ctor]);
    }
    fn group_finish(&mut self, group: HostRef) {
        self.log(&[FINISH, tag(group) as u32]);
    }
    fn calamity_of(&mut self, player: HostRef, technology: i32) -> Option<(HostRef, i32, bool)> {
        let c = self.game.calamity_of(player, technology);
        let (class_enum, all) = c.map_or((0, false), |(_, e, a)| (e, a));
        self.log(&[
            CALAMITY_OF,
            self.game.pid(player),
            technology as u32,
            u32::from(c.is_some()),
            class_enum as u32,
            u32::from(all),
        ]);
        c
    }
    fn calamity_can_cast_at(&mut self, _class: HostRef, unit: u32, x: i32, y: i32, target: u32) -> i32 {
        // 0 ("can") without asking: CanCastAt is the tech capture's CCAS record, which the sweep must not add
        self.log(&[CAN_CAST, unit, x as u32, y as u32, target]);
        0
    }
    fn technology_contains(&mut self, player: HostRef, technology: i32, unit_type: i64) -> bool {
        let r = self.game.technology_contains(player, technology, unit_type);
        self.log(&[CONTAINS, self.game.pid(player), technology as u32, unit_type as u32, u32::from(r)]);
        r
    }
    fn casting_power(&mut self, unit: u32, class: HostRef) -> (i32, i32) {
        let (p, c) = self.game.casting_power(unit, class);
        self.log(&[POWER, unit, p as u32]);
        self.log(&[COST, c as u32]);
        (p, c)
    }
    fn unit_player(&mut self, unit: u32) -> HostRef {
        let p = self.game.unit_player(unit);
        self.log(&[UNIT_PLAYER, unit, self.game.pid(p)]);
        p
    }
    fn group_split_calamity_casters(
        &mut self,
        group: HostRef,
        class: HostRef,
        player: HostRef,
        technology: i32,
        target: u32,
    ) {
        // the keep test on the objects (the units that cannot cast leave; the attack group they would form is not
        // made: logged)
        let units = &mut self.groups[tag(group)];
        let mut i = 0;
        while i < units.len() {
            let u = units[i];
            if self.game.caster_type(u).is_some_and(|kind| {
                let (power, cost) = self.game.casting_power(u, class);
                power >= cost && self.game.technology_contains(player, technology, i64::from(kind))
            }) {
                i += 1;
            } else {
                remove_first(units, u);
            }
        }
        self.log(&[SPLIT, tag(group) as u32, technology as u32, target]);
        Self::log_ids(&mut self.log, &self.groups[tag(group)]);
    }
    fn goal_clone(&mut self, goal: &GoalHandle) -> Option<GoalHandle> {
        let g = self.goal_of(goal.as_ptr());
        let h = self.handle(g);
        self.log(&[CLONE, g.ctor]);
        Some(h)
    }
    fn group_remove_unit(&mut self, group: HostRef, unit: u32) {
        self.log(&[REMOVE_UNIT, tag(group) as u32, unit]);
        let units = &mut self.groups[tag(group)];
        remove_first(units, self.game.resolved(unit));
    }
    fn unit_clear_goals(&mut self, unit: u32) {
        self.log(&[CLEAR_GOALS, unit]);
    }
    fn object_hit_points(&mut self, unit: u32) -> i32 {
        self.game.object_hit_points(unit)
    }
    fn hostile_to(&mut self, owner: u64, player: u64) -> bool {
        self.game.hostile_to(owner, player)
    }
    fn player_selection(&mut self, player: HostRef) -> HostRef {
        self.log(&[PLAYER_SELECTION, self.game.pid(player)]);
        group_ref(0) // the sweep's selection
    }
    fn unit_seen_by(&mut self, unit: u32, player: HostRef) -> bool {
        self.game.unit_seen_by(unit, player)
    }
    fn unit_attackable(&mut self, unit: u32, damage_index: i64) -> bool {
        self.game.unit_attackable(unit, damage_index)
    }
    fn rally_targetable(&mut self, unit: u32, seen: bool) -> bool {
        self.game.rally_targetable(unit, seen)
    }
    fn unit_can_attack_class(&mut self, unit: u32, target: u32) -> bool {
        self.game.unit_can_attack_class(unit, target)
    }
    fn unit_max_hit_points(&mut self, unit: u32) -> i32 {
        self.game.unit_max_hit_points(unit)
    }
    fn unit_garrison_capacity(&mut self, unit: u32) -> i32 {
        self.game.unit_garrison_capacity(unit)
    }
    fn unit_has_tile_node(&mut self, unit: u32) -> bool {
        self.game.unit_has_tile_node(unit)
    }
    fn unit_shares_rally_point(&mut self, unit: u32, unit_type: i64) -> bool {
        self.game.unit_shares_rally_point(unit, unit_type)
    }
    fn unit_num_goal_queues(&mut self, unit: u32) -> usize {
        self.game.unit_num_goal_queues(unit)
    }
    fn unit_clear_goal_queue(&mut self, unit: u32, queue: i64) {
        self.log(&[CLEAR_QUEUE, unit, queue as u32]);
    }
    fn unit_clear_all_goal_queues(&mut self, unit: u32) {
        self.log(&[CLEAR_ALL_QUEUES, unit]);
    }
    fn unit_queue_goal(&mut self, unit: u32, goal: GoalHandle, queue: i64) {
        self.log(&[QUEUE_GOAL, unit, self.goal_of(goal.as_ptr()).ctor, queue as u32]);
    }
    fn unit_queue_timer(&mut self, unit: u32, queue: i64, ms: i64) {
        self.log(&[QUEUE_TIMER, unit, queue as u32, ms as u32]);
    }
    fn unit_goal_clone(&mut self, unit: u32) -> Option<GoalHandle> {
        let kind = self.game.goal_state_kind(unit);
        let h = self.handle(DryGoal { ctor: CTOR_GOAL_STATE, kind, unit: 0, real: std::ptr::null_mut() });
        self.log(&[LOG_GOAL_STATE_CLONE, unit, u32::from(kind)]);
        Some(h)
    }
    fn garrison_rally_load(&mut self, garrison: u32) -> Option<GoalHandle> {
        // valid (the load goal is not made: a goal is a world change)
        let h = self.handle(DryGoal {
            ctor: CTOR_GARRISON_LOAD,
            kind: GOAL_LOAD_GARRISON,
            unit: 0,
            real: std::ptr::null_mut(),
        });
        self.log(&[GARRISON_LOAD, garrison]);
        Some(h)
    }
    fn object_record(&mut self, unit: u32) -> Option<crate::units::store::EeUnitRecord> {
        self.game.object_record(unit)
    }
    fn unit_air_traffic_type(&mut self, unit: u32) -> i32 {
        self.game.unit_air_traffic_type(unit)
    }
    fn unit_queue_clear(&mut self, unit: u32, queue: i64) {
        self.log(&[QUEUE_CLEAR, unit, queue as u32]);
    }
    fn unit_clear_air_traffic(&mut self, unit: u32) {
        let t = self.game.unit_air_traffic_type(unit);
        self.log(&[CLEAR_AIR_TRAFFIC, unit, t as u32]);
    }
    fn unit_refresh_goals(&mut self, unit: u32) {
        self.log(&[REFRESH_GOALS, unit]);
    }
    fn unit_clear_build_targets(&mut self, unit: u32) {
        self.log(&[CLEAR_BUILD_TARGETS, unit]);
    }
    fn unit_action_changed(&mut self, unit: u32) {
        self.log(&[LOG_ACTION_CHANGED, unit]);
    }
    fn unit_halt(&mut self, unit: u32) {
        self.log(&[HALT, unit]);
    }
    fn unit_load_traits(&mut self, unit: u32) -> u8 {
        self.game.unit_load_traits(unit)
    }
    fn unit_load_goal(&mut self, unit: u32, kind: u8) -> HostRef {
        // the real goal, wrapped
        let real = self.game.unit_load_goal(unit, kind);
        self.log(&[LOAD_GOAL, unit, u32::from(kind), u32::from(!real.0.is_null())]);
        if real.0.is_null() {
            return HostRef(std::ptr::null_mut());
        }
        HostRef(self.new_goal(DryGoal { ctor: CTOR_OLD_LOAD, kind, unit, real: real.0 }))
    }
    fn load_goal_add_units(&mut self, goal: HostRef, units: &[u32]) {
        self.log(&[ADD_LOAD_UNITS, self.goal_of(goal.0).ctor]);
        Self::log_ids(&mut self.log, units);
    }
    fn load_goal_new(&mut self, kind: u8, carrier: u32, units: &[u32], flag: bool) -> HostRef {
        self.log(&[NEW_LOAD, u32::from(kind), carrier, u32::from(flag)]);
        Self::log_ids(&mut self.log, units);
        HostRef(self.new_goal(DryGoal { ctor: CTOR_NEW_LOAD, kind, unit: carrier, real: std::ptr::null_mut() }))
    }
    fn load_goal_fields(&mut self, goal: HostRef) -> (bool, i32, i32) {
        // a load goal the dry host made is valid for an even carrier id and its tile is the carrier's
        let g = self.goal_of(goal.0);
        let (valid, x, y) = if g.real.is_null() {
            let (x, y) = self.game.tile(g.unit);
            (g.unit & 1 == 0, x as i32, y as i32)
        } else {
            self.game.load_goal_fields(HostRef(g.real))
        };
        self.log(&[LOAD_FIELDS, g.ctor, u32::from(valid), x as u32, y as u32]);
        (valid, x, y)
    }
    fn load_goal_clone(&mut self, goal: HostRef) -> Option<GoalHandle> {
        let g = self.goal_of(goal.0);
        let h = self.handle(g);
        self.log(&[CLONE, g.ctor]);
        Some(h)
    }
    fn unit_take_load_goal(&mut self, unit: u32, goal: HostRef) {
        self.log(&[UNIT_SET_GOAL, unit, self.goal_of(goal.0).ctor]);
    }
    fn player_event(&mut self, player: HostRef, x: i64, y: i64, code: i32) {
        self.log(&[EVENT, self.game.pid(player), x as u32, y as u32, code as u32]);
    }
    fn group_add_unit(&mut self, group: HostRef, unit: u32) {
        self.log(&[ADD_UNIT, tag(group) as u32, unit]);
        let units = &mut self.groups[tag(group)];
        units.push(self.game.resolved(unit));
    }
    fn transport_filter(&mut self, transport: u32, units: &mut Vec<u32>, rejected: &mut Vec<u32>) {
        let first = rejected.len();
        self.game.transport_filter(transport, units, rejected);
        self.log(&[FILTER, transport]);
        Self::log_ids(&mut self.log, units);
        Self::log_ids(&mut self.log, &rejected[first..]);
    }
    fn research_node(&mut self, player: HostRef, technology: i32) -> Option<crate::units::research::ResearchNode> {
        self.game.research_node(player, technology)
    }
    fn scenario_game(&mut self, player: HostRef) -> bool {
        self.game.scenario_game(player)
    }
    fn unit_shares_research(&mut self, unit: u32, unit_type: i64) -> bool {
        self.game.unit_shares_research(unit, unit_type)
    }
    fn unit_research_state(&mut self, unit: u32) -> (usize, i32, bool) {
        self.game.unit_research_state(unit)
    }
    fn unit_queue_research(&mut self, unit: u32, technology: i32, front: bool) {
        self.log(&[QUEUE_RESEARCH, unit, technology as u32, u32::from(front)]);
    }
    fn player_hack_class(&mut self, player: HostRef) -> i32 {
        self.game.player_hack_class(player)
    }
    fn unit_class_info(&mut self, unit_type: i32) -> Option<(u32, bool)> {
        self.game.unit_class_info(unit_type)
    }
    fn building_origin(&mut self, player_id: i64, unit_type: i32, center: [f32; 2]) -> Option<[i64; 2]> {
        self.game.building_origin(player_id, unit_type, center)
    }
    fn hack_create_unit(&mut self, unit_type: i32, x: f32, y: f32, player_id: i64) {
        self.log(&[HACK_UNIT, unit_type as u32, bits(x), bits(y), player_id as u32]);
    }
}

impl<G: SweepReads> crate::units::host::ConstructionHost for DryHost<G> {
    fn make_building(&mut self, player: HostRef, unit_type: i32, x: i64, y: i64) -> u32 {
        self.log(&[MAKE_BUILDING, self.game.pid(player), unit_type as u32, x as u32, y as u32]);
        DRY_BUILDING
    }
    fn hack_create_building(&mut self, unit_type: i32, x: i64, y: i64, player_id: i64) {
        self.log(&[HACK_BUILDING, unit_type as u32, x as u32, y as u32, player_id as u32]);
    }
}

#[cfg(test)]
#[path = "dry_tests.rs"]
mod tests;
