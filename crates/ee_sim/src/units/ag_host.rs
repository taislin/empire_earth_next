//! The active group bodies' host in the game (R5b.4, the thirty-fifth round): [`AgHost`] over one C++ switch
//! (`ee_units_ag_host`, EEActiveGroup.cpp), and the entry points the `EEActiveGroup` members call. Groups, units,
//! goals and the other objects cross as their addresses. Absent from a test binary.

#![cfg(not(test))]

use std::ffi::c_void;

use crate::formations::units::{formation_arrange, with_formation_fields};
use crate::units::ag::{self, AgHost, EeUnitsAgGroup, EeUnitsAgUnit, LocationFields, NewLocation, Rect, Slot};
use crate::units::group_host::GameGroups;
use crate::units::group_obj as go;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;

// ---- the host operations (`ee_units_ag_host`'s `op`; `a`, `b` objects, `c`, `d` values)
/// group `a`'s state into `io.group`
pub const EE_UNITS_AG_GROUP: i32 = 1;
/// unit `a` into `io.unit`
pub const EE_UNITS_AG_UNIT: i32 = 20;
/// unit `a`'s `ClearGoalQueue(c)`
pub const EE_UNITS_AG_CLEAR_QUEUE: i32 = 22;
/// unit `a`'s `ClearGoals(c)`
pub const EE_UNITS_AG_CLEAR_GOALS: i32 = 23;
/// unit `a`'s `SetGoal(b, 0, c)`
pub const EE_UNITS_AG_SET_GOAL: i32 = 25;
/// unit `a`'s `mGoalQueues[1].AddTime(1)`
pub const EE_UNITS_AG_ADD_TIME: i32 = 27;
/// unit `a`'s `SetGatheredResource(NULL)`
pub const EE_UNITS_AG_CLEAR_GATHERED: i32 = 30;
/// unit `a`'s `CanTake(b, c)`
pub const EE_UNITS_AG_CAN_TAKE: i32 = 33;
/// `gContinentManager.CanGetTo(a, c, d)`
pub const EE_UNITS_AG_CAN_GET_TO: i32 = 37;
/// class `a`'s `FindAction(c) != NULL`
pub const EE_UNITS_AG_HAS_ACTION: i32 = 40;
// the compound statements as one-statement operations (the groups lane, round 2)
/// unit `a`'s `RefreshGoals()`
pub const EE_UNITS_AG_REFRESH_GOALS: i32 = 91;
/// unit `a`'s `RefreshActiveGoal()`
pub const EE_UNITS_AG_REFRESH_ACTIVE_GOAL: i32 = 92;
/// unit `a`'s `StartAction(c)`
pub const EE_UNITS_AG_START_ACTION: i32 = 93;
/// unit `a`'s class's `ActionChanged(unit)`
pub const EE_UNITS_AG_ACTION_CHANGED: i32 = 94;
/// unit `a`'s `QueueSquadronGoals(goal b, c)`
pub const EE_UNITS_AG_QUEUE_SQUADRON: i32 = 95;
/// unit `a`'s `SetSquadronGoals(goal b, c)`
pub const EE_UNITS_AG_SET_SQUADRON: i32 = 96;
/// unit `a`'s `GetPower()`
pub const EE_UNITS_AG_POWER: i32 = 97;
/// tech node `a`'s `Contains(unit b's class's mUnitType)`
pub const EE_UNITS_AG_NODE_HAS_TYPE: i32 = 99;

/// The game's world for the active group bodies.
pub struct AgGame;

impl AgGame {
    /// The statement `op`, answered in Rust (units round 20: the C++ switch, EEGroup.cpp's `ee_units_ag_host`, went;
    /// 0 for none, as its `default`).
    fn op(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
        if let Some(v) = crate::units::tech_cases::ag(op, a, b) {
            return v;
        }
        if let Some(v) = crate::units::dm_group_view::ag_plain(op, a, b, c) {
            return v;
        }
        crate::units::grp_fwd_view::ag_fwd(op, a, c, d).unwrap_or(0)
    }
}

impl AgHost for AgGame {
    // (`c_long` is 32 bits on Windows and 64 elsewhere: the cast is needed there)
    #[allow(clippy::unnecessary_cast)]
    fn group(&mut self, g: u64) -> EeUnitsAgGroup {
        let f = go::active_group_fields(g);
        let goal = go::goal_of(g);
        let count = go::len(g as usize as go::G) as u32;
        EeUnitsAgGroup {
            goal,
            goal_kind: goal_kind_of(goal),
            action: f.mAction as i32,
            count,
            speed: f.mSpeed,
            queued: f.mIsQueued as u8,
            moves_together: f.mMovesTogether as u8,
            special_attack: f.mIsSpecialAttack as u8,
        }
    }
    fn group_unit(&mut self, g: u64, i: u32) -> u64 {
        go::unit_at(g as usize as go::G, i as usize)
    }
    fn remove(&mut self, g: u64, u: u64) {
        go::remove_unit(&mut GameGroups, g as go::G, u)
    }
    fn finish(&mut self, g: u64) {
        go::finish(&mut GameGroups, g as go::G)
    }
    fn set_moves_together(&mut self, g: u64) {
        with_group_fields(g, |f| f.mMovesTogether = true);
    }
    fn request_all_paths(&mut self, g: u64) {
        go::request_all_paths(&mut GameGroups, g as go::G)
    }
    fn request_paths(&mut self, g: u64, units: &[u64]) {
        go::request_paths(&mut GameGroups, g as go::G, units);
    }
    fn send_command(&mut self, g: u64, target: u64, command: u32) {
        let player = go::player_of(g);
        let id = GameGroups.player_id(player) as u32;
        crate::world::game_hooks::msg_group_command(g, target, id, command as i32, 0);
    }
    fn arrange(&mut self, g: u64, center: [f32; 3], yaw: Option<f32>) -> Vec<Slot> {
        let formation = go::formation_of(g);
        with_formation_fields(formation, |f| {
            f.mCenter = center;
            if let Some(yaw) = yaw {
                f.mHeading = yaw;
                let mut t = GeTransformation { m: f.mOrientation };
                t.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
                f.mOrientation = t.m;
            }
        });
        let slots = formation_arrange(formation, g);
        slots.into_iter().map(|s| Slot { position: s.position, unit: s.unit as u64, heading: s.heading }).collect()
    }
    fn new_group(&mut self, g: u64) -> u64 {
        let player = go::player_of(g);
        go::new(&mut GameGroups, go::EE_UNITS_GROUP_KIND_ACTIVE, player, 0) as u64
    }
    fn add(&mut self, g: u64, u: u64) {
        go::add(&mut GameGroups, g as go::G, u)
    }
    fn set_formation(&mut self, ng: u64, g: u64) {
        let formation = go::formation_of(g);
        go::set_formation(&mut GameGroups, ng as go::G, formation)
    }
    #[allow(clippy::too_many_arguments)] // as the trait's
    fn launch(&mut self, g: u64, ng: u64, goal: u64, queued: bool, action: i32, target: u64, command: u32) {
        let player = go::player_of(g);
        go::set_goal(&mut GameGroups, ng as go::G, goal, queued);
        with_group_fields(ng, |f| f.mAction = action);
        GameGroups.player_groups_push(player, go::EE_UNITS_PLAYER_GROUPS_PENDING, ng);
        crate::units::ag::plan(self, ng);
        self.send_command(ng, target, command);
        let n = go::len(ng as go::G) as i64;
        if n > 0 {
            let i = crate::units::uc_view::physics_random_range(0, (n - 1) as i32) as i64;
            let unit = go::unit_at(ng as go::G, i as i32 as usize);
            crate::units::selection::play_acknowledgement(&mut GameGroups, player, unit);
        }
    }
    fn destinations(&mut self, g: u64) -> Vec<(u32, [f32; 3])> {
        go::destinations(g as go::G)
    }
    fn world_unit_sphere(&mut self, id: u32) -> Option<f32> {
        // `gWorld.GetUnit(id)`'s class's inner collision sphere
        crate::world::game_hooks::with_world(|w| {
            let uid = w.units().id_by_saved(crate::ids::SavedUnitId::new(id))?;
            let cls = w
                .units()
                .get(uid)?
                .unit
                .mUnitClass
                .and_then(|cid| w.class(cid))
                .map_or(0, crate::world::UnitClass::as_handle);
            Some(w.unit_classes().by_handle(cls)?.fields.mInnerCollisionSphere)
        })
    }
    fn regions_size(&mut self) -> i32 {
        let regions = crate::units::host_fwd::with_map(|m| {
            std::ptr::with_exposed_provenance::<crate::combat::regions::EeCombatUnitRegions>(m.unit_regions_handle())
        })
        .unwrap_or(std::ptr::null());
        // SAFETY: the map's unit regions (`ee_combat_regions_size(gWorld.mMap->mUnitRegions)`)
        unsafe { &*regions }.size()
    }
    fn cap_factor(&mut self) -> f32 {
        ee_data::tables::ee_data_world_entry(
            ee_data::world_constants::EEWorldConstant::kWorldGroupSpeedCapFactor as u32,
        )
        .mFloatValue
    }
    fn set_values(&mut self, g: u64, values: &[f32; 17]) {
        with_group_fields(g, |f| f.set_values(values));
    }
    fn unit(&mut self, u: u64) -> EeUnitsAgUnit {
        // the unit's fields over the world views (the units' round 1: once the C++ host's fill, EE_UNITS_AG_UNIT)
        // SAFETY: a group body runs inside the C++ call that holds the world; `u` is a live unit
        crate::units::host_fwd::with_world_read(|t| match crate::units::rec::unit_view(t, u) {
            Some(v) => ag_unit_fields(&v),
            None => EeUnitsAgUnit::default(),
        })
    }
    fn queued_goal(&mut self, u: u64, q: u32) -> u64 {
        crate::units::goals::ee_units_unit_queued_goal(u, q)
    }
    fn clear_goal_queue(&mut self, u: u64, q: u32) {
        self.op(EE_UNITS_AG_CLEAR_QUEUE, u, 0, q as i64, 0);
    }
    fn clear_goals(&mut self, u: u64, q: u32) {
        self.op(EE_UNITS_AG_CLEAR_GOALS, u, 0, q as i64, 0);
    }
    fn queue_goal(&mut self, u: u64, goal: u64, q: u32) {
        queue_goal(u, goal, q as i32);
    }
    fn set_goal(&mut self, u: u64, goal: u64, q: u32) {
        self.op(EE_UNITS_AG_SET_GOAL, u, goal, q as i64, 0);
    }
    fn queue_add(&mut self, u: u64, goal: u64, q: u32) {
        // `mGoalQueues[q].Add(goal)` (goals.rs)
        crate::units::goals::with_queue(u, q as usize, |queue| queue.add_goal(usize::MAX, goal));
        self.op(EE_UNITS_AG_REFRESH_GOALS, u, 0, 0, 0);
        self.op(EE_UNITS_AG_REFRESH_ACTIVE_GOAL, u, 0, 0, 0);
    }
    fn add_time(&mut self, u: u64) {
        self.op(EE_UNITS_AG_ADD_TIME, u, 0, 0, 0);
    }
    fn act(&mut self, u: u64, action: i32) {
        self.op(EE_UNITS_AG_START_ACTION, u, 0, action as i64, 0);
        self.op(EE_UNITS_AG_ACTION_CHANGED, u, 0, 0, 0);
    }
    fn squadron(&mut self, u: u64, goal: u64, flag: bool, queued: bool) {
        let op = if queued { EE_UNITS_AG_QUEUE_SQUADRON } else { EE_UNITS_AG_SET_SQUADRON };
        self.op(op, u, goal, flag as i64, 0);
    }
    fn clear_gathered(&mut self, u: u64) {
        self.op(EE_UNITS_AG_CLEAR_GATHERED, u, 0, 0, 0);
    }
    fn set_special_attack(&mut self, u: u64, v: bool) {
        with_complex_fields(u, |c| c.mIsSpecialAttack = v);
    }
    fn set_formation_place(&mut self, u: u64, slot: Option<u32>, rank: i32) {
        with_complex_fields(u, |c| {
            if let Some(s) = slot {
                c.mFormationSlot = s;
            }
            c.mFormationRank = rank;
        });
    }
    fn can_take(&mut self, storage: u64, u: u64, resource_type: u32) -> bool {
        self.op(EE_UNITS_AG_CAN_TAKE, storage, u, resource_type as i64, 0) != 0
    }
    fn nearest_footprint(&mut self, u: u64, target: u64, _x: i32, _y: i32) -> (i32, i32) {
        // `u->GetNearestFootprintTile(target, &x, &y)` (eu_body.rs)
        crate::units::eu_body::game::run_nearest_footprint_tile(u, target)
    }
    fn has_tile(&mut self, x: i32, y: i32) -> bool {
        crate::units::host_fwd::with_map(|m| m.tile(i64::from(x), i64::from(y)).is_some()).unwrap_or(false)
    }
    fn tile_at(&mut self, p: [f32; 3]) -> Option<(f32, i32)> {
        // `gWorld.mMap->GetTile(UMFloorUnsigned(p[0]), UMFloorUnsigned(p[1]))`: its `GetHeight()`, `mTerrainType`
        let (x, y) = (ee_base::math::um::floor_unsigned(p[0]), ee_base::math::um::floor_unsigned(p[1]));
        crate::units::host_fwd::with_map(|m| {
            let tile = m.tile(i64::from(x), i64::from(y))?;
            Some((tile.height(), tile.terrain_type()))
        })
        .flatten()
    }
    fn can_get_to(&mut self, u: u64, x: i32, y: i32) -> bool {
        self.op(EE_UNITS_AG_CAN_GET_TO, u, 0, x as i64, y as i64) != 0
    }
    fn can_convert(&mut self, u: u64, target: u64, flag: &mut bool) -> bool {
        // (the flag in place: `io.list` names the caller's bool)
        crate::units::ucp_people::game::ee_units_ucp_can_convert(
            u as usize as *mut c_void,
            target as usize as *mut c_void,
            flag,
        )
    }
    fn can_attack_class(&mut self, u: u64, class: u64) -> bool {
        can_attack_class(u, class)
    }
    fn has_action(&mut self, class: u64, action: i32) -> bool {
        self.op(EE_UNITS_AG_HAS_ACTION, class, 0, action as i64, 0) != 0
    }
    fn command_type(&mut self, u: u64) -> i32 {
        // SAFETY: as above; `u` is a live complex unit
        crate::units::host_fwd::with_world_read(|t| {
            crate::units::rec::unit_view(t, u).map_or(0, |v| v.command_type() as i32)
        })
    }
    fn num_cargo(&mut self, u: u64) -> u32 {
        // `GetComplexUnit()->GetNumCargoUnits()`
        crate::units::host_fwd::with_complex_unit(u, |c| c.complex.mCargo.len() as u32).unwrap_or(0)
    }
    fn position(&mut self, u: u64) -> [f32; 3] {
        crate::units::unit_geom::position_of(u)
    }
    fn angle_from_north(&mut self, from: [f32; 3], to: [f32; 3]) -> f32 {
        // `EEGetAngleFromNorth(from, to)` (uu_ffi.rs)
        crate::units::uu_ffi::ee_units_uu_angle(1, 0, 0, from, to)
    }
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        // the tile's nodes' units in order (a NULL unit as 0)
        let mut cur = crate::units::host_fwd::with_map(|m| {
            m.tile(i64::from(x), i64::from(y)).map_or(0, crate::world::map::tile_cursor::first)
        })
        .unwrap_or(0);
        let mut out = Vec::new();
        while cur != 0 {
            out.push(crate::world::map::tile_cursor::unit(cur));
            cur = crate::world::map::tile_cursor::next(cur);
        }
        out
    }
    fn passable_by(&mut self, obj: u64, by: u64) -> bool {
        // `obj->IsPassableBy(by)` (unit_calls.rs)
        // SAFETY: two live units
        {
            crate::units::unit_calls::game::ee_units_unit_call(
                crate::units::unit_calls::EE_UNITS_VC_IS_PASSABLE_BY,
                obj as usize as *mut c_void,
                by as i64,
                0,
                0,
                0,
            ) != 0
        }
    }
    fn seen_by(&mut self, target: u64, player: u64) -> bool {
        // `EECombatIsSeenBy(target, player, true)` (cg_query.rs)
        // SAFETY: a live unit and player
        crate::combat::cg_query::ee_units_cgq_is_seen_by(target, player, true)
    }
    fn can_priest_convert(&mut self, u: u64, target: u64) -> bool {
        // `EECanPriestConvert(u, target)` (uu_body.rs)
        // SAFETY: two live complex units
        {
            crate::units::uu_body::game::ee_units_ub_body(
                crate::units::uu_body::EE_UNITS_UB_DO_CAN_PRIEST_CONVERT,
                u,
                target,
                0,
                0,
                0,
            ) != 0
        }
    }
    fn can_cast(&mut self, u: u64, calamity: u64, node: u64) -> bool {
        // the class's `GetCost()`: its record, at its address (no vtable)
        // SAFETY: a live calamity class
        let cost = unsafe { (*(calamity as *const crate::tech::calamity_class::EeCalamityClassFields)).mCost } as i64;
        self.op(EE_UNITS_AG_POWER, u, 0, 0, 0) >= cost && self.op(EE_UNITS_AG_NODE_HAS_TYPE, node, u, 0, 0) != 0
    }
    fn reference(&mut self, u: u64) {
        GameGroups.reference_unit(u)
    }
    fn dereference(&mut self, u: u64) {
        GameGroups.dereference_unit(u)
    }
    fn rect_closest(&mut self, r: Rect, p: [f32; 2]) -> [f32; 2] {
        // `U2DRectangle<float>::GetClosestPoint` (ee_base math u2d.rs)
        ee_base::math::u2d::rect_closest_point([r.left, r.top, r.right, r.bottom], p)
    }
    fn goal_kind(&mut self, goal: u64) -> i32 {
        goal_kind_of(goal)
    }
    // the goals are Rust objects (goal_obj.rs): the goal calls are the C++ accessors' (ee/EEUnitGoal.h)
    fn clone_goal(&mut self, goal: u64) -> u64 {
        // `Clone()`: the kind's clone with the goal's mB1C
        let b1c = goal_b1c(goal);
        goal_call(EE_UNITS_GOAL_CLONE, goal, 0, b1c as u64, &mut EeUnitsGoalIo::default()) as u64
    }
    fn delete_goal(&mut self, goal: u64) {
        crate::units::goal_obj::delete_goal(goal);
    }
    fn location_fields(&mut self, goal: u64) -> LocationFields {
        let l = crate::units::location::get(goal);
        LocationFields { b1c: goal_b1c(goal), forced: l.forced_move, should_face: l.should_face, yaw: l.yaw }
    }
    fn goal_b1c(&mut self, goal: u64) -> bool {
        goal_b1c(goal)
    }
    fn goal_location(&mut self, goal: u64) -> [f32; 3] {
        // `goal->GetGoalLocation(point)` (ee/EEUnitGoal.h: the goal call seeded with the point)
        let mut io = EeUnitsGoalIo::default();
        crate::units::goal_obj::invoke_io(goal, crate::units::rust_goal::EE_UNITS_GOAL_LOCATION, (0, 0), &mut io);
        [io.f[0], io.f[1], io.f[2]]
    }
    fn new_location(&mut self, l: NewLocation) -> u64 {
        // `EEUGRust::NewLocation(&point, b1c, forced, face, yaw, auto_waypoint, group_state)` (goal_calls.rs)
        let [x, y, z] = l.point;
        crate::units::goal_calls::ee_units_goal_new_location(
            l.b1c,
            x,
            y,
            z,
            l.forced,
            l.face,
            l.yaw,
            l.auto_waypoint,
            l.group_state,
        ) as usize as u64
    }
    fn new_unload(&mut self, u: u64, x: i32, y: i32) -> u64 {
        // `NewUnloadTransport(u, x, y, true)`
        let goal = crate::units::goal_obj::goal_new(GOAL_UNLOAD_TRANSPORT, true);
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = x as i64;
        io.i[1] = y as i64;
        goal_call(EE_UNITS_GOAL_NEW_UNLOAD, goal, u, 0, &mut io);
        goal
    }
    fn can_unload_at_destination(&mut self, goal: u64) -> bool {
        goal_call(EE_UNITS_GOAL_UNLOAD_CAN_UNLOAD, goal, 0, 0, &mut EeUnitsGoalIo::default()) != 0
    }
    fn unload_destination(&mut self, goal: u64) -> (i32, i32) {
        // `GetUnloadTransport(&x, &y)`'s tile (as `long`)
        let mut io = EeUnitsGoalIo::default();
        goal_call(EE_UNITS_GOAL_UNLOAD_FIELDS, goal, 0, 0, &mut io);
        (io.i[0] as i32, io.i[1] as i32)
    }
    fn set_b1d(&mut self, goal: u64) {
        crate::units::goal_obj::goal_set_b1d(goal, true);
    }
    fn clear_group_path_state(&mut self, goal: u64) {
        // `SetGroupPathState(0)`
        let l = crate::units::location::get(goal);
        crate::units::location::put(goal, crate::units::location::EeUnitsLocationGoal { group_path_state: 0, ..l });
    }
    fn gather_storage(&mut self, goal: u64) -> u64 {
        // `GetGatherStorage()`: the gather goal's record (another kind's answer: none)
        if goal_kind_of(goal) == GOAL_GATHER {
            crate::units::gather::storage_of(goal)
        } else {
            0
        }
    }
    fn gather_resource(&mut self, goal: u64) -> u64 {
        if goal_kind_of(goal) == GOAL_GATHER {
            crate::units::gather::resource_of(goal)
        } else {
            0
        }
    }
    fn set_gather_storage(&mut self, goal: u64, storage: u64) {
        goal_call(EE_UNITS_GOAL_GATHER_SET_STORAGE, goal, storage, 0, &mut EeUnitsGoalIo::default());
    }
    fn attack_target(&mut self, goal: u64) -> u64 {
        crate::combat::goal_attack::attack_of(goal).target
    }
    fn is_convert_attack(&mut self, goal: u64) -> bool {
        crate::combat::goal_attack::attack_of(goal).convert != 0
    }
    fn clear_attacker(&mut self, goal: u64) {
        // `SetAttacker(NULL)`
        let a = crate::combat::goal_attack::attack_of(goal);
        let cleared = crate::combat::goal_attack::EeCombatAttackGoal { attacker: 0, ..a };
        // SAFETY: a live attack goal's record
        crate::combat::goal_attack::ee_combat_attack_set(goal, &cleared);
    }
    fn heal_target(&mut self, goal: u64) -> u64 {
        crate::combat::goal_heal::heal_of(goal).target
    }
    fn suits(&mut self, goal: u64, u: u64) -> bool {
        goal_call(EE_UNITS_GOAL_SUITS, goal, u, 0, &mut EeUnitsGoalIo::default()) != 0
    }
    fn set_explore_tile(&mut self, goal: u64, x: i32, y: i32) {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = x as i64;
        io.i[1] = y as i64;
        goal_call(EE_UNITS_GOAL_EXPLORE_SET_TILE, goal, 0, 0, &mut io);
    }
    fn patrol_point(&mut self, goal: u64) -> u64 {
        // `GetPatrolTarget()`, else `ee_units_pg_last(GetPatrolGroup())` (a patrol goal's)
        match crate::units::patrol::target(goal) {
            0 => crate::units::patrol_group::game_last(crate::units::patrol::group(goal)),
            t => t,
        }
    }
    fn new_attack_unit(&mut self, first: u64, target: u64) -> u64 {
        // `NewAttackUnit(first, target, true, false)`
        let goal = crate::units::goal_obj::goal_new(GOAL_ATTACK_UNIT, true);
        goal_call(
            crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK,
            goal,
            first,
            target,
            &mut EeUnitsGoalIo::default(),
        );
        goal
    }
}

use crate::units::group_obj::GroupHost;
use crate::units::rust_goal::{
    EeUnitsGoalIo, EE_UNITS_GOAL_CLONE, EE_UNITS_GOAL_EXPLORE_SET_TILE, EE_UNITS_GOAL_GATHER_SET_STORAGE,
    EE_UNITS_GOAL_NEW_UNLOAD, EE_UNITS_GOAL_SUITS, EE_UNITS_GOAL_UNLOAD_CAN_UNLOAD, EE_UNITS_GOAL_UNLOAD_FIELDS,
};

/// `kGoalUnloadTransport`, `kGoalAttackUnit`
const GOAL_UNLOAD_TRANSPORT: u8 = 8;
const GOAL_ATTACK_UNIT: u8 = 2;

/// One body of a goal (`EEUnitGoal::Call`).
fn goal_call(op: i32, goal: u64, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
    crate::units::goal_obj::invoke_io(goal, op, (a, b), io)
}

/// A goal's `mB1C`.
fn goal_b1c(goal: u64) -> bool {
    crate::units::goal_obj::goal_b1c(goal)
}

// ---- the entry points (the `EEActiveGroup` members; `group` is the group's address)

/// `EEActiveGroup::Plan`.
pub fn ee_units_ag_plan(group: u64) {
    ag::plan(&mut AgGame, group)
}

/// `EEActiveGroup::KeepAttackers`.
pub fn ee_units_ag_keep_attackers(group: u64) {
    ag::keep_attackers(&mut AgGame, group)
}

/// `EEActiveGroup::KeepMobileUnits`.
pub fn ee_units_ag_keep_mobile(group: u64) {
    ag::keep_mobile(&mut AgGame, group)
}

/// `EEActiveGroup::SpreadAroundUnit(target, x, y)`.
pub fn ee_units_ag_spread_around_unit(group: u64, target: u64, x: i32, y: i32) {
    ag::spread_around_unit(&mut AgGame, group, target, x, y)
}

/// `EEActiveGroup::SpreadAroundResource(target)`.
pub fn ee_units_ag_spread_around_resource(group: u64, target: u64) {
    ag::spread_around_resource(&mut AgGame, group, target)
}

/// `EEActiveGroup::SpreadAroundTile(x, y)` (`for_unload` 0) and `SpreadForUnload(x, y)` (1).
pub fn ee_units_ag_spread_around_tile(group: u64, x: i32, y: i32, for_unload: u8) {
    ag::spread_around_tile(&mut AgGame, group, x, y, for_unload != 0)
}

/// `EEActiveGroup::SplitCalamityCasters(calamity, node, target)`.
pub fn ee_units_ag_split_calamity_casters(group: u64, calamity: u64, node: u64, target: u64) {
    ag::split_calamity_casters(&mut AgGame, group, calamity, node, target)
}

/// `EEActiveGroup::IsReserved(point)` (`which` 0) and `IsCellTaken(point)` (1).
pub fn ee_units_ag_reserved(group: u64, point: &[f32; 3], which: u8) -> u8 {
    (if which == 0 {
        ag::is_reserved(&mut AgGame, group, *point)
    } else {
        ag::is_cell_taken(&mut AgGame, group, *point)
    }) as u8
}

/// `kUnitCategory*` of `IsPriest()` and `IsTransport()`; the crusaders' unit types (`IsCrusader()`)
const PRIEST_CATEGORIES: [u64; 4] = [0xd, 0xe, 0x1a, 0x1e];
const TRANSPORT_CATEGORIES: [u64; 5] = [0x10, 0x11, 0x12, 0x21, 0x1d];
const CRUSADER_TYPES: [u64; 4] = [0x2e6, 0x2e7, 0x2e8, 0x2e9];

/// The fields of a unit the group bodies read (`EE_UNITS_AG_UNIT`, once a C++ fill) over the views: the unit's, its
/// complex unit's (`mComplexUnit`), its class's and its stats'.
// ---- the records in place (the units' state lane, round 1)
use crate::units::ag_fields::EeUnitsActiveGroupFields;
use crate::units::unit_fields::EeUnitsComplexUnitFields;

/// An active group's record (`EeUnitsActiveGroupFields`), for one access.
fn with_group_fields<R: Default>(g: u64, f: impl FnOnce(&mut EeUnitsActiveGroupFields) -> R) -> R {
    go::with_fields_mut(g, f)
}

/// A complex unit's record (`EeUnitsComplexUnitFields`), for one store.
fn with_complex_fields(u: u64, f: impl FnOnce(&mut EeUnitsComplexUnitFields)) {
    crate::units::rec::with_unit_mut(u, |unit| f(&mut unit.complex));
}

/// `kGoalGather`
const GOAL_GATHER: i32 = 6;

/// A goal's `mKind` (-1: no goal)
fn goal_kind_of(goal: u64) -> i32 {
    if goal == 0 {
        return -1;
    }
    // SAFETY: a live group's goal (the C++ deletes it only through ClearGoal, which clears the member)
    i32::from(crate::units::goal_obj::goal_kind_at(goal as usize))
}

// (`c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there)
#[allow(clippy::unnecessary_cast)]
pub(crate) fn ag_unit_fields(u: &crate::world::UnitView) -> EeUnitsAgUnit {
    let class = u.class();
    let (x, y) = u.tile_xy();
    let mut o = EeUnitsAgUnit {
        obj: u.handle(),
        class_obj: class.map_or(0, |c| c.handle()),
        complex: u.complex_unit_handle(),
        player: u.player().map_or(0, |p| p.handle()),
        tile_x: x as i32,
        tile_y: y as i32,
        hit_points: u.hit_points() as i32,
        resource_amount: u.resource_amount() as i32,
        resource_type: u.resource_type() as u32,
        is_valid: u8::from(u.valid()),
        tile_height: u.tile().map_or(0.0, |t| t.height()),
        ..EeUnitsAgUnit::default()
    };
    if let Some(x) = u.complex_unit() {
        let c = x.complex_fields();
        o.goal_state = x.goal_handle();
        o.container = x.container_handle();
        o.power = x.power() as i32;
        o.formation_slot = x.formation_slot() as u32;
        o.velocity = c.mVelocity;
        o.location = x.location();
        o.commandable = u8::from(x.commandable());
        o.is_built = u8::from(x.is_built());
        o.detached = u8::from(c.mIsDetachedFromAI);
    }
    if let Some(c) = class {
        let f = &c.unit_class().fields;
        o.category = c.category() as u32;
        o.unit_type = c.unit_type() as u32;
        o.ai_kind = c.ai_kind() as u32;
        o.family = c.family() as u32;
        o.tile_size = c.tile_size() as i32;
        o.air_traffic_type = f.mAirTrafficType;
        o.class_max_velocity = f.mMaxVelocity;
        o.inner_sphere = f.mInnerCollisionSphere;
        o.can_attack_ground = u8::from(f.mCanAttackGround);
        o.paratrooper_bomber = u8::from(f.mIsParatrooperBomber);
        o.can_patrol = u8::from(f.mCanPatrol);
        o.has_special_attack = u8::from(f.mHasSpecialAttack);
        o.is_priest = u8::from(PRIEST_CATEGORIES.contains(&c.category()));
        o.is_crusader = u8::from(CRUSADER_TYPES.contains(&c.unit_type()));
        o.is_transport = u8::from(TRANSPORT_CATEGORIES.contains(&c.category()));
    }
    if let Some(s) = u.stats() {
        let f = &s.upgrade().fields;
        o.max_velocity = f.mMaxVelocity;
        o.acceleration = f.mAcceleration;
        o.max_angular_velocity = f.mMaxAngularVelocity;
        o.angular_acceleration = f.mAngularAcceleration;
        o.range = f.mRange;
        o.line_of_sight = f.mLineOfSight;
        o.attack = f.mAttack;
    }
    o
}

/// `EEComplexUnit::CanAttackClass(class)`: its stats' attack is positive, the class can be attacked (`!mIsFlare`) and
/// the damage table's entry of the class's family against the unit's ammo is positive (units round 20: was C++,
/// EEMessage.cpp, through EEGroup.cpp's hosts).
#[allow(clippy::unnecessary_cast)] // `c_long` is 32 bits on Windows and 64 elsewhere
pub(crate) fn can_attack_class(unit: u64, class: u64) -> bool {
    let Some(tf) = crate::units::host_fwd::class_fields_opt(class) else {
        return false;
    };
    crate::units::goal_obj::with_world_read(|t| {
        let Some(u) = crate::units::rec::unit_view(t, unit) else { return false };
        let (Some(stats), Some(uclass)) = (u.stats(), u.class()) else { return false };
        stats.upgrade().fields.mAttack > 0.0
            && !tf.mIsFlare
            && crate::combat::damage_table::ee_combat_damage_factor(
                tf.mFamily as i32,
                uclass.unit_class().fields.mAmmoType,
            ) > 0.0
    })
}

/// `EEComplexUnit::QueueGoal(goal, item)`: the goal appended to queue `item` (the unit its owner), then
/// `RefreshGoals()` and `RefreshActiveGoal()` (units round 20: was C++, EEComputerPlayer.cpp, through EEGroup.cpp's
/// hosts).
pub(crate) fn queue_goal(unit: u64, goal: u64, item: i32) {
    use crate::units::goals;
    // SAFETY: the unit's live queue (the C++ indexed it unchecked) and a goal the unit takes
    goals::with_queue(unit, item as usize, |q| q.add_goal(usize::MAX, goal));
    goals::ee_units_unit_refresh_goals(unit);
    goals::ee_units_unit_refresh_active_goal(unit);
}
