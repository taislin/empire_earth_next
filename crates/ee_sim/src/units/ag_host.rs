//! Active group planning and the commands it issues to units, goals and formations.

#![cfg(not(test))]

use crate::units::uc_body::{EditTarget, UnitEdit};
use std::ffi::c_void;

use super::player::PlayerMutation;
use crate::units::ag::{self, AgHost, EeUnitsAgGroup, EeUnitsAgUnit, LocationFields, NewLocation, Rect};
use crate::units::group_host::GameGroups;
use crate::units::group_obj as go;

use super::{cu_body::game::Game as ComplexUnitGame, cu_misc, cu_world, goals};

/// The game's world for the active group bodies.
pub(crate) struct AgGame(pub(crate) Option<ag::MarkerSender>);

impl AgHost for AgGame {
    // (`c_long` is 32 bits on Windows and 64 elsewhere: the cast is needed there)
    #[allow(clippy::unnecessary_cast)]
    fn group(&mut self, g: u64) -> EeUnitsAgGroup {
        GameGroups.inspect(|world, _| {
            let (f, goal, count) = world
                .groups()
                .get_raw(g)
                .map(|group| (group.fields, group.goal, group.units.len() as u32))
                .unwrap_or_default();
            EeUnitsAgGroup {
                goal,
                goal_kind: if goal == 0 {
                    -1
                } else {
                    i32::from(crate::units::goal_obj::goal_kind_at_in(world, goal as usize))
                },
                action: f.mAction as i32,
                count,
                speed: f.mSpeed,
                queued: f.mIsQueued as u8,
                moves_together: f.mMovesTogether as u8,
                special_attack: f.mIsSpecialAttack as u8,
            }
        })
    }
    fn group_unit(&mut self, g: u64, i: u32) -> u64 {
        GameGroups.inspect(|w, _| go::unit_at(w, g as usize as go::G, i as usize))
    }
    fn member(&mut self, g: u64, i: u32) -> (u64, EeUnitsAgUnit) {
        GameGroups.inspect(|world, _| {
            let unit = world.groups().get_raw(g).and_then(|gr| gr.units.get(i as usize)).copied().unwrap_or(0);
            (unit, ag_unit_fields(world, unit))
        })
    }
    fn remove(&mut self, g: u64, u: u64) {
        go::remove_unit(&mut GameGroups, g as go::G, u)
    }
    fn finish(&mut self, g: u64) {
        go::finish(&mut GameGroups, g as go::G)
    }
    fn set_moves_together(&mut self, g: u64) {
        go::GroupOrder { group: g, together: Some(true), ..Default::default() }.apply();
    }
    fn request_all_paths(&mut self, g: u64) {
        go::request_all_paths(&mut GameGroups, g as go::G)
    }
    fn request_paths(&mut self, g: u64, units: &[u64]) {
        go::request_paths(&mut GameGroups, g as go::G, units);
    }
    fn send_command(&mut self, g: u64, target: u64, command: u32) {
        if let Some(send) = self.0 {
            let id = GameGroups
                .inspect(|w, _| w.player_by_handle(go::player_of_in(w, g)).map_or(0, crate::world::Player::raw_id));
            send(ag::GroupMarker { group: g, target, player_id: id, command: command as i32, queue: 0 });
        }
    }
    fn arrange(&mut self, group: u64, center: [f32; 3], facing: ag::FormationFacing) -> Option<ag::Arrangement> {
        go::Arrange { group, center, facing }.apply()
    }
    fn new_group(&mut self, g: u64) -> u64 {
        let player = GameGroups.inspect(|w, _| go::player_of_in(w, g));
        go::new(&mut GameGroups, crate::world::group::GroupKind::Active, player, 0) as u64
    }
    fn add(&mut self, g: u64, u: u64) {
        go::add(&mut GameGroups, g as go::G, u)
    }
    fn set_formation(&mut self, ng: u64, g: u64) {
        go::set_formation(ng, crate::formations::units::FormationSource::FromGroup(g))
    }
    #[allow(clippy::too_many_arguments)] // as the trait's
    fn launch(&mut self, g: u64, ng: u64, goal: u64, queued: bool, action: i32, target: u64, command: u32) {
        let player = GameGroups.inspect(|w, _| go::player_of_in(w, g));
        go::order_goal(&mut GameGroups, ng as go::G, goal, queued, Some(action));
        GameGroups.player_groups_push(player, go::GroupList::Pending, ng);
        crate::units::ag::plan(self, ng);
        self.send_command(ng, target, command);
        let (count, random) = GameGroups.inspect(|world, _| {
            let count = world.groups().get_raw(ng).map_or(0, |group| group.units.len());
            (count, world.shared.random.clone())
        });
        if count > 0 {
            // A draw can invoke the trace observer. Read the member again afterwards.
            let i = random.generate_int(0, (count - 1) as i32);
            let unit = GameGroups.inspect(|w, _| go::unit_at(w, ng as go::G, i as usize));
            crate::units::selection::play_acknowledgement(&mut GameGroups, player, unit);
        }
    }
    fn unit(&mut self, u: u64) -> EeUnitsAgUnit {
        GameGroups.inspect(|world, _| ag_unit_fields(world, u))
    }
    fn queued_goal(&mut self, u: u64, q: u32) -> u64 {
        crate::units::goals::ee_units_unit_queued_goal(u, q)
    }
    fn clear_goal_queue(&mut self, u: u64, q: u32) {
        cu_misc::clear_goal_queue(&mut ComplexUnitGame::default(), u, i64::from(q));
    }
    fn clear_goals(&mut self, u: u64, q: u32) {
        super::cu_life::clear_goals(&mut ComplexUnitGame::default(), u, i64::from(q as i32));
    }
    fn queue_goal(&mut self, u: u64, goal: u64, q: u32) {
        queue_goal(u, goal, q as i32);
    }
    fn set_goal(&mut self, u: u64, goal: u64, q: u32) {
        goals::ee_units_unit_set_goal(u, goal, false, q as i32);
    }
    fn queue_add(&mut self, u: u64, goal: u64, q: u32) {
        // `mGoalQueues[q].Add(goal)` (goals.rs)
        crate::units::goals::add_goal(u, q as usize, usize::MAX, goal);
        goals::refresh_both(u);
    }
    fn add_time(&mut self, u: u64) {
        goals::change_timer(u, 1, goals::TimerUpdate::Extend { delay: 1 });
    }
    fn act(&mut self, u: u64, action: i32) {
        super::cu_body::start_action(&mut ComplexUnitGame::default(), u, i64::from(action));
        let class = super::rec::unit_class_handle(u);
        if class != 0 {
            super::uai_fwd_view::action_changed(class, u);
        }
    }
    fn squadron(&mut self, u: u64, goal: u64, flag: bool, queued: bool) {
        let mut game = ComplexUnitGame::default();
        if queued {
            cu_world::queue_squadron_goals(&mut game, u, goal, flag);
        } else {
            cu_world::set_squadron_goals(&mut game, u, goal, flag);
        }
    }
    fn clear_gathered(&mut self, u: u64) {
        cu_misc::set_gathered_resource(&mut ComplexUnitGame::default(), u, 0);
    }
    fn set_special_attack(&mut self, u: u64, v: bool) {
        EditTarget::Direct(u).edit(&mut super::eu_more::Game, UnitEdit::SpecialAttack(v));
    }
    fn set_formation_place(&mut self, u: u64, slot: Option<u32>, rank: i32) {
        EditTarget::Direct(u).edit(&mut super::eu_more::Game, UnitEdit::Formation { slot, rank });
    }
    fn can_take(&mut self, storage: u64, _unit: u64, resource_type: u32) -> bool {
        // Storage accepts any cargo of its own type, or everything for kResourceAny.
        const RESOURCE_ANY: u64 = 1;
        super::rec::with_unit(storage, |unit| {
            let accepted = unit.unit.mResourceType as u64;
            accepted == RESOURCE_ANY || accepted == u64::from(resource_type)
        })
        .unwrap_or(false)
    }
    fn nearest_footprint(&mut self, u: u64, target: u64, _x: i32, _y: i32) -> (i32, i32) {
        // `u->GetNearestFootprintTile(target, &x, &y)` (eu_body.rs)
        crate::units::eu_body::game::run_nearest_footprint_tile(u, target)
    }
    fn has_tile(&mut self, x: i32, y: i32) -> bool {
        crate::units::rec::MapSource::Active(0)
            .read(|_, m| m.tile(i64::from(x), i64::from(y)).is_some())
            .unwrap_or(false)
    }
    fn tile_at(&mut self, p: [f32; 3]) -> Option<(f32, i32)> {
        // `gWorld.mMap->GetTile(UMFloorUnsigned(p[0]), UMFloorUnsigned(p[1]))`: its `GetHeight()`, `mTerrainType`
        let (x, y) = (ee_base::math::um::floor_unsigned(p[0]), ee_base::math::um::floor_unsigned(p[1]));
        crate::units::rec::MapSource::Active(0)
            .read(|_, m| {
                let tile = m.tile(i64::from(x), i64::from(y))?;
                Some((tile.height(), tile.terrain_type()))
            })
            .flatten()
    }
    fn can_get_to(&mut self, u: u64, x: i32, y: i32) -> bool {
        crate::astar::cm_unit::ee_astar_cm_can_get_to(u, x, y)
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
        super::goal_view::class_has_action(class, action)
    }
    fn command_type(&mut self, u: u64) -> i32 {
        // SAFETY: as above; `u` is a live complex unit
        crate::world::RecordRead::scope(|t| crate::units::rec::unit_view(t, u).map_or(0, |v| v.command_type() as i32))
    }
    fn num_cargo(&mut self, u: u64) -> u32 {
        // `GetComplexUnit()->GetNumCargoUnits()`
        use crate::units::rec::{self, UnitKey};
        rec::with_unit(UnitKey::ComplexOf(u), |c| c.complex.mCargo.len() as u32).unwrap_or(0)
    }
    fn angle_from_north(&mut self, from: [f32; 3], to: [f32; 3]) -> f32 {
        // `EEGetAngleFromNorth(from, to)` (uu_ffi.rs)
        crate::units::uu_ffi::angle_from_north(from, to)
    }
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        // the tile's nodes' units in order (a NULL unit as 0)
        crate::units::rec::MapSource::Active(0)
            .read(|_, m| m.tile(i64::from(x), i64::from(y)).map_or_else(Vec::new, |t| t.units().to_vec()))
            .unwrap_or_default()
    }
    fn passable_by(&mut self, obj: u64, by: u64) -> bool {
        // `obj->IsPassableBy(by)` (unit_calls.rs)
        // SAFETY: two live units
        {
            crate::units::unit_calls::game::is_passable_by(obj, by)
        }
    }
    fn seen_by(&mut self, target: u64, player: u64) -> bool {
        // `EECombatIsSeenBy(target, player, true)` (cg_query.rs)
        // SAFETY: a live unit and player
        crate::combat::cg_query::ee_units_cgq_is_seen_by(target, player, true)
    }
    fn can_priest_convert(&mut self, u: u64, target: u64) -> bool {
        crate::units::uu_body::game::can_priest_convert(u, target)
    }
    fn can_cast(&mut self, u: u64, calamity: u64, node: u64) -> bool {
        super::rec::with_unit_and_class(u, |world, unit, class| {
            let cost = world
                .shared
                .environment
                .calamities
                .class(crate::tech::calamity_class::ClassKey::Handle(calamity))
                .map_or(0, |c| c.cost);
            unit.complex.mPower >= cost
                && class.is_some_and(|ty| {
                    crate::ids::TechNodeId::from_raw(node)
                        .and_then(|id| world.tech().node_data(id))
                        .is_some_and(|d| d.contains_class(ty.fields.mUnitType as i32))
                })
        })
        .unwrap_or(false)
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
    fn clone_goal(&mut self, goal: u64) -> u64 {
        crate::units::goal_obj::clone_goal(goal)
    }
    fn delete_goal(&mut self, goal: u64) {
        crate::units::goal_obj::delete_goal(goal);
    }
    fn location_fields(&mut self, goal: u64) -> LocationFields {
        let (b1c, l) = crate::units::location::with_argument(goal);
        LocationFields { b1c, forced: l.forced_move, should_face: l.should_face, yaw: l.yaw }
    }
    fn goal_b1c(&mut self, goal: u64) -> bool {
        goal_b1c(goal)
    }
    fn goal_location(&mut self, goal: u64) -> [f32; 3] {
        // `goal->GetGoalLocation(point)` (ee/EEUnitGoal.h: the goal call seeded with the point)
        let mut io = EeUnitsGoalIo::default();
        crate::units::goal_obj::invoke_io(goal, crate::units::rust_goal::GoalAction::Location, (0, 0), &mut io);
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
        goal_call(crate::units::rust_goal::GoalAction::NewUnload, goal, u, 0, &mut io);
        goal
    }
    fn can_unload_at_destination(&mut self, goal: u64) -> bool {
        goal_call(crate::units::rust_goal::GoalAction::UnloadCanUnload, goal, 0, 0, &mut EeUnitsGoalIo::default()) != 0
    }
    fn prepare_formation_goal(&mut self, goal: u64, behind: bool) {
        crate::units::rust_goal::GoalUpdate::Path(crate::units::location::PathEdit::Formation { behind }).apply(goal);
    }
    fn gather_targets(&mut self, goal: u64) -> Option<(u64, u64)> {
        if goal == 0 {
            return None;
        }
        GameGroups.inspect(|world, _| {
            let record = world.goals().get_raw(goal)?;
            if i32::from(record.kind) != ag::GOAL_GATHER {
                return None;
            }
            Some(match &record.state {
                crate::world::goal::GoalKind::Gather(g) => g.handles(),
                _ => (0, 0),
            })
        })
    }
    fn set_gather_storage(&mut self, goal: u64, storage: u64) {
        goal_call(
            crate::units::rust_goal::GoalAction::GatherSetStorage,
            goal,
            storage,
            0,
            &mut EeUnitsGoalIo::default(),
        );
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
        goal_call(crate::units::rust_goal::GoalAction::Suits, goal, u, 0, &mut EeUnitsGoalIo::default()) != 0
    }
    fn set_explore_tile(&mut self, goal: u64, x: i32, y: i32) {
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = x as i64;
        io.i[1] = y as i64;
        goal_call(crate::units::rust_goal::GoalAction::ExploreSetTile, goal, 0, 0, &mut io);
    }
    fn patrol_point(&mut self, goal: u64) -> u64 {
        // `GetPatrolTarget()`, else `ee_units_pg_last(GetPatrolGroup())` (a patrol goal's)
        GameGroups.inspect(|world, _| crate::units::patrol::order_point(world, goal))
    }
    fn new_attack_unit(&mut self, first: u64, target: u64) -> u64 {
        // `NewAttackUnit(first, target, true, false)`
        let goal = crate::units::goal_obj::goal_new(GOAL_ATTACK_UNIT, true);
        goal_call(
            crate::units::rust_goal::GoalAction::NewAttack { convert: false },
            goal,
            first,
            target,
            &mut EeUnitsGoalIo::default(),
        );
        goal
    }
}

use crate::units::group_obj::GroupHost;
use crate::units::rust_goal::EeUnitsGoalIo;

/// `kGoalUnloadTransport`, `kGoalAttackUnit`
const GOAL_UNLOAD_TRANSPORT: u8 = 8;
const GOAL_ATTACK_UNIT: u8 = 2;

/// One body of a goal (`EEUnitGoal::Call`).
fn goal_call(op: crate::units::rust_goal::GoalAction, goal: u64, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
    crate::units::goal_obj::invoke_io(goal, op, (a, b), io)
}

/// A goal's `mB1C`.
fn goal_b1c(goal: u64) -> bool {
    crate::units::goal_obj::goal_b1c(goal)
}

// ---- the entry points (the `EEActiveGroup` members; `group` is the group's address)

/// `EEActiveGroup::Plan`.
pub fn ee_units_ag_plan(send: ag::MarkerSender, group: u64) {
    ag::plan(&mut AgGame(Some(send)), group)
}

/// `EEActiveGroup::KeepAttackers`.
pub fn ee_units_ag_keep_attackers(group: u64) {
    ag::keep_attackers(&mut AgGame(None), group)
}

/// `EEActiveGroup::KeepMobileUnits`.
pub fn ee_units_ag_keep_mobile(group: u64) {
    ag::keep_mobile(&mut AgGame(None), group)
}

/// `EEActiveGroup::SpreadAroundUnit(target, x, y)`.
pub fn ee_units_ag_spread_around_unit(send: ag::MarkerSender, group: u64, target: u64, x: i32, y: i32) {
    ag::spread_around_unit(&mut AgGame(Some(send)), group, target, x, y)
}

/// `EEActiveGroup::SpreadAroundResource(target)`.
pub fn ee_units_ag_spread_around_resource(send: ag::MarkerSender, group: u64, target: u64) {
    ag::spread_around_resource(&mut AgGame(Some(send)), group, target)
}

/// `EEActiveGroup::SpreadAroundTile(x, y)` (`for_unload` 0) and `SpreadForUnload(x, y)` (1).
pub fn ee_units_ag_spread_around_tile(send: ag::MarkerSender, group: u64, x: i32, y: i32, for_unload: u8) {
    ag::spread_around_tile(&mut AgGame(Some(send)), group, x, y, for_unload != 0)
}

/// `kUnitCategory*` of `IsPriest()` and `IsTransport()`; the crusaders' unit types (`IsCrusader()`)
const PRIEST_CATEGORIES: [u64; 4] = [0xd, 0xe, 0x1a, 0x1e];
const TRANSPORT_CATEGORIES: [u64; 5] = [0x10, 0x11, 0x12, 0x21, 0x1d];
const CRUSADER_TYPES: [u64; 4] = [0x2e6, 0x2e7, 0x2e8, 0x2e9];

// (`c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there)
#[allow(clippy::unnecessary_cast)]
fn ag_unit_fields(world: &crate::World, unit: u64) -> EeUnitsAgUnit {
    let Some(u) = crate::world::UnitView::from_world_handle(world, unit) else { return EeUnitsAgUnit::default() };
    let class = u.class_in(world);
    let (x, y) = u.tile_xy();
    let mut o = EeUnitsAgUnit {
        obj: u.handle(),
        class_obj: class.map_or(0, |c| c.handle()),
        complex: u.complex_unit_handle_in(world),
        player: u.player_in(world).map_or(0, |p| p.handle()),
        tile_x: x as i32,
        tile_y: y as i32,
        hit_points: u.hit_points() as i32,
        resource_amount: u.resource_amount() as i32,
        resource_type: u.resource_type() as u32,
        is_valid: u8::from(u.valid()),
        tile_height: u.tile_in(world).map_or(0.0, |t| t.height()),
        ..EeUnitsAgUnit::default()
    };
    if let Some(x) = u.complex_unit_in(world) {
        let c = x.complex_fields();
        o.goal_state = x.goal_handle();
        o.container = world.units().handle_of_opt(c.mContainer);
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
pub(crate) fn can_attack_class(unit: u64, class: u64) -> bool {
    GameGroups.inspect(|world, _| {
        let Some(target) = world.unit_classes().by_handle(class) else { return false };
        let Some(u) = crate::world::UnitView::from_world_handle(world, unit) else { return false };
        can_attack_class_in(world, u, target)
    })
}

/// Shared attack test for the simulation and the cursor, with the attack and
/// target classes resolved under the caller's existing world borrow.
pub fn can_attack_class_in(
    world: &crate::World,
    u: crate::world::UnitView<'_>,
    target: &crate::world::UnitClass,
) -> bool {
    let (Some(stats), Some(uclass)) = (u.stats(), u.class_in(world)) else { return false };
    stats.upgrade().fields.mAttack > 0.0
        && !target.fields.mIsFlare
        && world.unit_classes().damage_factor(target.fields.mFamily as i32, uclass.unit_class().fields.mAmmoType) > 0.0
}

/// `EEComplexUnit::QueueGoal(goal, item)`: the goal appended to queue `item` (the unit its owner), then
/// `RefreshGoals()` and `RefreshActiveGoal()` (units round 20: was C++, EEComputerPlayer.cpp, through EEGroup.cpp's
/// hosts).
pub(crate) fn queue_goal(unit: u64, goal: u64, item: i32) {
    use crate::units::goals;
    goals::add_goal(unit, item as usize, usize::MAX, goal);
    goals::refresh_both(unit);
}
