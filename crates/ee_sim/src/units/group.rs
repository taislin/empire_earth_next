//! The group commands over the unit store (RUST_PLAN R5b.4 leaf 4 (c), leaf 5): which of a selection's units an
//! active group takes (`EEActiveGroup::Fill`'s test), and the first goal-giving body, Explore (`EEMExplore::Execute`).
//!
//! `EEActiveGroup::Fill(selection, sort, slot)` empties the active group, then takes each unit of the selection, in
//! the selection's order, that is valid, has hit points and belongs to the formation slot
//! (`EEActiveGroup::IsInFormationSlot`: 0 any; 1 air; 2 land or a land building; 3 sea but not submerged; 4 sea and
//! submerged; 5 the space domain; any other slot none). The test reads only the units' plain state, so it is
//! `fill_members` over the store; the C++ keeps the group's bookkeeping (the clear, the formation, the sort, each
//! taken unit's move out of its old active group) and applies the answer in order.
//!
//! A unit of a selection that is in no player's list has no record: it is not taken. The C++ test read the object;
//! a unit leaves its list only dead (`RTSPlayer::RemoveKilledUnits`), and the capture of the C++ test found no
//! such unit it would take (PORT_LEARNINGS "R5b.4, fifth round").

use crate::units::host::{EeGoalSpec, Host, HostRef, EE_UNIT_ID_NONE};
use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
use crate::units::select::EE_UNIT_TYPE_PATH_POINT;
use crate::units::store::{EeUnitRecord, UnitView};

/// `kMovement*` (ee/EEUnitClassIDs.h `EEMovementDomain`)
pub const EE_MOVEMENT_AIR: u8 = 1;
pub const EE_MOVEMENT_LAND: u8 = 2;
pub const EE_MOVEMENT_SEA: u8 = 4;
/// `kUnitCategorySubmergedNaval`
pub const EE_UNIT_CATEGORY_SUBMERGED_NAVAL: i64 = 0xa;
/// `kActionFindUnexploredArea` (ee/EEUnitAction.h)
pub const EE_ACTION_FIND_UNEXPLORED_AREA: i32 = 11002;

/// `EEActiveGroup::IsInFormationSlot` over a record.
pub fn in_formation_slot(unit: &EeUnitRecord, slot: i64) -> bool {
    let domains = unit.domains;
    match slot {
        0 => true,
        1 => domains & EE_MOVEMENT_AIR != 0,
        2 => domains & EE_MOVEMENT_LAND != 0 || unit.land_building != 0,
        3 => domains & EE_MOVEMENT_SEA != 0 && unit.category != EE_UNIT_CATEGORY_SUBMERGED_NAVAL,
        4 => domains & EE_MOVEMENT_SEA != 0 && unit.category == EE_UNIT_CATEGORY_SUBMERGED_NAVAL,
        5 => (domains >> 3) & 1 != 0,
        _ => false,
    }
}

/// `EEActiveGroup::Fill`'s test: the indices into `ids` (a selection's units in its order) of the units the group
/// takes for `slot`, in order (a unit listed twice is taken twice, as the original's loop did).
pub fn fill_members(view: &mut impl UnitView, ids: &[u32], slot: i64, out: &mut Vec<u32>) {
    for (index, &id) in ids.iter().enumerate() {
        let Some(unit) = view.unit(id) else { continue };
        if unit.valid != 0 && unit.hit_points > 0 && in_formation_slot(unit, slot) {
            out.push(index as u32);
        }
    }
}

/// `EEMExplore::Execute`: for each formation slot 1..5 a new active group filled from the sender's selection
/// (slowest first); a group that took units goes to the player's pending groups, keeps its mobile units, gets an
/// Explore goal (`new EEUGExplore(false)`) with the action Find Unexplored Area and plans it, and one of its units,
/// drawn by `GetRandom(0, n - 1)`, acknowledges; an empty group is released. The calls are the original's, in its
/// order, and so is the one draw per group that kept a unit.
pub fn explore(host: &mut impl Host, player: HostRef, selection: HostRef) {
    let mut ids = Vec::new();
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 1, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_keep_mobile(group);
        host.group_clear_goal(group);
        let goal = host.goal_new(&EeGoalSpec::Explore { b1c: false });
        if let Some(goal) = goal {
            host.group_set_goal(group, goal, false);
        }
        host.group_set_action(group, EE_ACTION_FIND_UNEXPLORED_AREA);
        host.group_plan(group);
        let draw = host.group_ids(group, &mut ids);
        if !ids.is_empty() {
            let index = host.random(draw, 0, ids.len() as i32 - 1);
            host.play_acknowledgement(player, group, index);
        }
    }
}

/// `kActionAttackLocation` (ee/EEUnitAction.h)
pub const EE_ACTION_ATTACK_LOCATION: i32 = 2002;
/// `kActionMoveToNextPatrolPoint`
pub const EE_ACTION_MOVE_TO_NEXT_PATROL_POINT: i32 = 8013;
/// `EESendGroupCommand`'s commands (EEClient.cpp: the local command markers)
pub const EE_GROUP_COMMAND_ATTACK: i32 = 0xb9;
pub const EE_GROUP_COMMAND_TARGET: i32 = 0xba;

/// The dry command recorder compares the store's filter with live unit fields.
/// It always keeps the store's answer, in selection order, including duplicates.
#[derive(Clone, Copy)]
pub enum MemberFilter {
    GroundAttackers,
    Citizens,
    NonCitizens,
}

impl MemberFilter {
    pub(super) fn retain(
        self,
        members: &mut Vec<u32>,
        mut read: impl FnMut(u32) -> (Option<EeUnitRecord>, bool),
    ) -> u32 {
        let mut mismatches = 0;
        members.retain(|&id| {
            let (record, object) = read(id);
            let keep = match self {
                Self::GroundAttackers => keeps_ground_attacker(record.as_ref()),
                Self::Citizens => keeps_citizen(record.as_ref()),
                Self::NonCitizens => keeps_non_citizen(record.as_ref()),
            };
            mismatches += u32::from(keep != object);
            keep
        });
        mismatches
    }

    pub(super) fn check(self, world: &crate::World, members: &mut Vec<u32>) -> u32 {
        self.retain(members, |id| {
            let object = crate::units::ffi::resolve_unit_in(world, id).is_some_and(|unit| {
                let class = unit.unit.mUnitClass.and_then(|key| world.class(key));
                if matches!(self, Self::GroundAttackers) {
                    return class.is_some_and(|c| c.fields.mCanAttackGround);
                }
                let citizen = class.is_some_and(|c| {
                    matches!(
                        i64::from(c.fields.mCategory),
                        EE_UNIT_CATEGORY_LAND_CITIZEN | EE_UNIT_CATEGORY_NAVAL_CITIZEN
                    )
                });
                unit.complex.mIsCommandable && unit.unit.mHitPoints > 0 && citizen == matches!(self, Self::Citizens)
            });
            (world.unit_record(id), object)
        })
    }
}

impl crate::World {
    /// A selected unit can outlive its list membership. Resolve the fallback
    /// via the same saved-ID lookup used by UnitView, not the live registry.
    pub(super) fn command_unit_type(&self, id: u32) -> i64 {
        if let Some(record) = self.unit_record(id) {
            return record.unit_type;
        }
        if id == EE_UNIT_ID_NONE {
            return -1;
        }
        let key = crate::world::unit::UnitKey::SavedOrLegacy(crate::ids::SavedUnitId::new(id));
        key.resolve(self)
            .and_then(|(_, u)| self.class(u.unit.mUnitClass?))
            .map_or(-1, |c| i64::from(c.fields.mUnitType))
    }
}

/// `EEActiveGroup::KeepGroundAttackers`' test: the unit's class can attack the ground. A unit in no list has no
/// record and is not kept (the groups it runs on were just filled from valid, living units).
pub fn keeps_ground_attacker(unit: Option<&EeUnitRecord>) -> bool {
    unit.is_some_and(|u| u.can_attack_ground != 0)
}

/// `EEUnitCast<EEComplexUnit>(gWorld.GetUnit(id))` over the store: `RTSWorld::GetUnit` looks in the list of the
/// player whose index is the id's top byte (`RTSPlayer::GetUnit`: its buckets), so the unit is found when its record
/// is in that player's list; then it must be a complex unit.
pub fn world_complex_unit(host: &mut impl Host, id: u32) -> Option<u32> {
    let unit = host.unit(id)?;
    (unit.owner == id >> 24 && unit.object_kind == EE_OBJECT_COMPLEX_UNIT).then_some(id)
}

/// A unit's class's type (`mUnitClass->mUnitType`): the store's, else (a selected unit already out of its list)
/// the object's through the host.
pub fn unit_type(host: &mut impl Host, id: u32) -> i64 {
    host.command_unit_type(id)
}

/// `EEMAttackGround::Execute`: with a selection, the point (x, y) at the map's height (at least 0); for each formation
/// slot 1..5 a new active group filled from the selection (the selection sorted first); a group that took units goes
/// to the player's pending groups and keeps its ground attackers; when some are left, one is drawn
/// (`GetRandom(0, n - 1)`, before the goal), the group gets an Attack Ground goal (`new EEUGAttackGround(point, true)`)
/// with the action Attack Location, plans it, shows the attack marker (`EESendGroupCommand` 0xb9) and the drawn unit
/// acknowledges; an empty group is released.
pub fn attack_ground(host: &mut impl Host, player: HostRef, selection: HostRef, x: f32, y: f32) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    if ids.is_empty() {
        return;
    }
    let mut z = host.map_height(x, y);
    if z < 0.0 {
        z = 0.0;
    }
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 0, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_keep_ground_attackers(group);
        let draw = host.group_ids(group, &mut ids);
        if ids.is_empty() {
            continue;
        }
        let index = host.random(draw, 0, ids.len() as i32 - 1);
        let unit = ids[index as usize];
        host.group_clear_goal(group);
        let spec = EeGoalSpec::AttackGround { point: [x, y, z], b1c: true };
        if let Some(goal) = host.goal_new(&spec) {
            host.group_set_goal(group, goal, false);
        }
        host.group_set_action(group, EE_ACTION_ATTACK_LOCATION);
        host.group_plan(group);
        host.send_group_command(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_ATTACK, 0);
        host.acknowledge_unit(player, unit);
    }
}

/// `EEMPatrol::Execute`: the target is the complex unit with the id; for target -1 and a selection, the patrol
/// point nearest to the first selected unit on its nearest town's patrol route (when the town has one). With a
/// target and a selection: a selected path point adds the target's tile to its own route; else for each formation
/// slot 1..5 a new active group filled from the selection (sorted first) goes to the player's pending groups, keeps
/// its mobile units and patrols the target's route (`new EEUGPatrol(target->mPatrolGroup, target, true)`, made before
/// the group's goal is cleared; the route read once, before the loop), with the action Move To Next Patrol Point; it
/// plans, shows the target marker (0xba) and one unit, drawn after the plan, acknowledges; an empty group is released.
pub fn patrol(host: &mut impl Host, player: HostRef, selection: HostRef, target_id: i32) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    let first = ids.first().copied();
    let mut target = world_complex_unit(host, target_id as u32);
    if let Some(first) = first {
        if target_id == -1 {
            if let Some(point) = host.town_patrol_point(first) {
                target = (point != EE_UNIT_ID_NONE).then_some(point);
            }
        }
    }
    let (Some(target), Some(first)) = (target, first) else { return };
    if unit_type(host, first) == EE_UNIT_TYPE_PATH_POINT {
        host.patrol_add_unit_tile(first, target, player);
        return;
    }
    let route = host.unit_patrol_group(target);
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 0, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_keep_mobile(group);
        let spec = EeGoalSpec::PatrolRoute { route, target, b1c: true };
        let goal = host.goal_new(&spec);
        host.group_clear_goal(group);
        if let Some(goal) = goal {
            host.group_set_goal(group, goal, false);
        }
        host.group_set_action(group, EE_ACTION_MOVE_TO_NEXT_PATROL_POINT);
        host.group_plan(group);
        host.send_group_command(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_TARGET, 0);
        let draw = host.group_ids(group, &mut ids);
        if !ids.is_empty() {
            let index = host.random(draw, 0, ids.len() as i32 - 1);
            host.play_acknowledgement(player, group, index);
        }
    }
}

/// `kActionGatherResource` (ee/EEUnitAction.h)
pub const EE_ACTION_GATHER_RESOURCE: i32 = 4004;

/// `gWorld.GetUnit(id)` over the store: the unit when its record is in the list of the player whose index is the
/// id's top byte (`RTSWorld::GetUnit` -> `RTSPlayer::GetUnit`).
pub fn world_unit(host: &mut impl Host, id: u32) -> Option<EeUnitRecord> {
    host.unit(id).filter(|unit| unit.owner == id >> 24)
}

/// `EEMGatherResource::Execute`: with a selection and a target that has resources left (`mResourceAmount > 0`), one
/// active group of the whole selection (slot 0, the selection sorted first) goes to the player's pending groups,
/// takes the queued flag and spreads around the resource; when it kept units it gets a Gather goal
/// (`new EEUGGather(target, NULL, true)`, queued as the message says) with the action Gather Resource, plans, shows
/// the target marker on the resource (0xba) and one unit, drawn after the plan, acknowledges.
pub fn gather(host: &mut impl Host, player: HostRef, selection: HostRef, target_id: u32, queued: bool) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    let Some(target) = world_unit(host, target_id) else { return };
    if ids.is_empty() || target.resource_amount <= 0 {
        return;
    }
    let group = host.active_group_new(player);
    host.group_fill(group, selection, 0, 0);
    host.pending_push(player, group);
    host.group_set_queued(group, queued);
    host.group_spread_around_resource(group, target_id);
    host.group_ids(group, &mut ids);
    if ids.is_empty() {
        return;
    }
    host.group_clear_goal(group);
    let spec = EeGoalSpec::Gather { resource: target_id, dropoff: EE_UNIT_ID_NONE, b1c: true };
    if let Some(goal) = host.goal_new(&spec) {
        host.group_set_goal(group, goal, queued);
    }
    host.group_set_action(group, EE_ACTION_GATHER_RESOURCE);
    host.group_plan(group);
    host.send_group_command(group, target_id, player, EE_GROUP_COMMAND_TARGET, 0);
    let draw = host.group_ids(group, &mut ids);
    if !ids.is_empty() {
        let index = host.random(draw, 0, ids.len() as i32 - 1);
        host.play_acknowledgement(player, group, index);
    }
}

/// `EEMRepairUnit::Execute`: with a selection and a target, one active group of the whole selection (slot 0, sorted
/// first) goes to the player's pending groups and spreads around the target's tile; queued, each of its units adds
/// the target as a build target (and marks the build shift-queued); else each orders the repair (`OrderRepair`, the
/// idle action, the class's `ActionChanged`), and once all have, each is added back to the group (`AddMember(unit,
/// true)`). Then one unit, drawn, acknowledges.
pub fn repair(host: &mut impl Host, player: HostRef, selection: HostRef, target_id: u32, queued: bool) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    let Some(target) = world_unit(host, target_id) else { return };
    if ids.is_empty() {
        return;
    }
    let group = host.active_group_new(player);
    host.group_fill(group, selection, 0, 0);
    host.pending_push(player, group);
    host.group_spread_around_tile(group, target.tile_x, target.tile_y);
    host.group_ids(group, &mut ids);
    if ids.is_empty() {
        return;
    }
    let units = ids.clone();
    if queued {
        for &unit in &units {
            host.unit_add_build_target(unit, target_id);
        }
    } else {
        for &unit in &units {
            host.unit_order_repair(unit, target_id);
        }
        for &unit in &units {
            host.group_add_member(group, unit);
        }
    }
    let draw = host.group_ids(group, &mut ids);
    if !ids.is_empty() {
        let index = host.random(draw, 0, ids.len() as i32 - 1);
        host.play_acknowledgement(player, group, index);
    }
}

/// `EEActiveGroup::KeepNonCitizens`' test over the store: a commandable, living unit that is not a citizen (land or
/// naval). A unit in no list has no record and is not kept.
pub fn keeps_non_citizen(unit: Option<&EeUnitRecord>) -> bool {
    unit.is_some_and(|u| {
        u.commandable != 0
            && u.hit_points > 0
            && u.category != EE_UNIT_CATEGORY_LAND_CITIZEN
            && u.category != EE_UNIT_CATEGORY_NAVAL_CITIZEN
    })
}

/// `kUnitCategoryLandCitizen`, `kUnitCategoryNavalCitizen`
pub const EE_UNIT_CATEGORY_LAND_CITIZEN: i64 = 6;
pub const EE_UNIT_CATEGORY_NAVAL_CITIZEN: i64 = 0x16;

/// `EEMAddPatrolPoint::Execute`: with a first selected unit that is a path point, the point goes into its route after
/// it (`InsertPatrolPointAt`); a first unit patrolling adds the point to its goal's route; else for each formation slot
/// 1..5 a new active group filled from the selection goes to the player's pending groups, keeps its mobile units and
/// its non-citizens and gets a new patrol (`new EEUGPatrol(true)`, the point added to its route, the route registered
/// with the player) with the action Move To Next Patrol Point, plans, and one unit, drawn, acknowledges; an empty
/// group is released. With nothing selected, a lone patrol group with the point is registered with the player.
pub fn add_patrol_point(host: &mut impl Host, player: HostRef, selection: HostRef, x: f32, y: f32) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    let Some(&first) = ids.first() else {
        host.patrol_new_lone(player, x, y);
        return;
    };
    if unit_type(host, first) == EE_UNIT_TYPE_PATH_POINT {
        host.patrol_insert_point_at(first, x, y, player);
        return;
    }
    let route = host.unit_goal_patrol_route(first);
    if !route.0.is_null() {
        host.patrol_add_point(route, x, y, player);
        return;
    }
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 0, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_keep_mobile(group);
        host.group_keep_non_citizens(group);
        let goal = host.goal_new(&EeGoalSpec::Patrol { b1c: true });
        if let Some(goal) = &goal {
            host.goal_patrol_add_point(goal, x, y, player);
        }
        host.group_clear_goal(group);
        if let Some(goal) = goal {
            host.group_set_goal(group, goal, false);
        }
        host.group_set_action(group, EE_ACTION_MOVE_TO_NEXT_PATROL_POINT);
        host.group_plan(group);
        let draw = host.group_ids(group, &mut ids);
        if !ids.is_empty() {
            let index = host.random(draw, 0, ids.len() as i32 - 1);
            host.play_acknowledgement(player, group, index);
        }
    }
}

/// `kActionAttackEnemyUnit`, `kActionHealUnit` (ee/EEUnitAction.h)
pub const EE_ACTION_ATTACK_ENEMY_UNIT: i32 = 2001;
pub const EE_ACTION_HEAL_UNIT: i32 = 16001;

/// `EEMAttackUnit::Execute`: with a selection and a living target (`gWorld.GetUnit`, hit points above 0), for each
/// formation slot 1..5 a new active group filled from the selection (sorted, sort 1) takes the queued flag; one that
/// took units goes to the player's pending groups and spreads around the target (`SpreadAroundUnit(target, its
/// tile)`); when units are left one is drawn, the group gets an Attack Unit goal (`new EEUGAttackUnit(the selection's
/// first unit as it is then, target, 1, convert)`, queued as the message says) with the action Attack Enemy Unit,
/// plans, shows the attack marker on the target (0xb9) and the drawn unit acknowledges; an empty group is released.
pub fn attack_unit(
    host: &mut impl Host,
    player: HostRef,
    selection: HostRef,
    target_id: u32,
    queued: bool,
    convert: bool,
) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    if ids.is_empty() {
        return;
    }
    let Some(target) = world_unit(host, target_id) else { return };
    if target.hit_points <= 0 {
        return;
    }
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 1, slot);
        host.group_set_queued(group, queued);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_spread_around_unit(group, target_id, target.tile_x, target.tile_y);
        let draw = host.group_ids(group, &mut ids);
        if ids.is_empty() {
            continue;
        }
        let index = host.random(draw, 0, ids.len() as i32 - 1);
        let unit = ids[index as usize];
        host.group_clear_goal(group);
        host.group_ids(selection, &mut ids);
        let spec = EeGoalSpec::AttackUnit {
            attacker: ids.first().copied().unwrap_or(EE_UNIT_ID_NONE),
            target: target_id,
            convert,
            b1c: true,
        };
        if let Some(goal) = host.goal_new(&spec) {
            host.group_set_goal(group, goal, queued);
        }
        host.group_set_action(group, EE_ACTION_ATTACK_ENEMY_UNIT);
        host.group_plan(group);
        host.send_group_command(group, target_id, player, EE_GROUP_COMMAND_ATTACK, 0);
        host.acknowledge_unit(player, unit);
    }
}

/// `EEMHealUnit::Execute`: with a target (`gWorld.GetUnit`), for each formation slot 1..5 a new active group filled
/// from the selection (sort 1) that took units goes to the player's pending groups and gets a Heal Unit goal (`new
/// EEUGHealUnit(the target's complex unit, true)`) with the action Heal Unit, plans, and one unit, drawn, acknowledges;
/// an empty group is released. A target with no complex unit is refused before any group (the original built the
/// goal over NULL and its Plan dereferenced it: a crash; the UI sends only complex targets).
pub fn heal_unit(host: &mut impl Host, player: HostRef, selection: HostRef, target_id: u32) {
    if world_unit(host, target_id).is_none() {
        return;
    }
    let complex = host.unit_complex_id(target_id);
    if complex == EE_UNIT_ID_NONE {
        return;
    }
    let mut ids = Vec::new();
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 1, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_clear_goal(group);
        let spec = EeGoalSpec::Heal { target: complex, b1c: true };
        if let Some(goal) = host.goal_new(&spec) {
            host.group_set_goal(group, goal, false);
        }
        host.group_set_action(group, EE_ACTION_HEAL_UNIT);
        host.group_plan(group);
        let draw = host.group_ids(group, &mut ids);
        if !ids.is_empty() {
            let index = host.random(draw, 0, ids.len() as i32 - 1);
            host.play_acknowledgement(player, group, index);
        }
    }
}

/// `kActionPrepareToMove` (ee/EEUnitAction.h)
pub const EE_ACTION_PREPARE_TO_MOVE: i32 = 8000;
/// `EESendGroupCommand`'s move marker
pub const EE_GROUP_COMMAND_MOVE: i32 = 0xb8;

/// EEMPathTo's options
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PathToOptions {
    pub facing: f32,
    pub forced: bool,
    pub rotating: bool,
    pub queued: bool,
    pub group_movement: bool,
}

/// `EEMPathTo::Execute`: with a selection, the point is adjusted by the host from the first selected unit (the map's
/// closest tile, a building it cannot pass; the message keeps the adjusted point: returned) and takes the final tile's
/// height; for each formation slot 1..5 a new active group filled from the selection goes to the player's pending
/// groups, keeps its mobile units and gets a Location goal (`new EEUGLocation(&point, true, forced, rotating, facing,
/// false, 0)` with its group movement flag; made before the paths are reset and the goal cleared), queued as the
/// message says, with the action Prepare To Move; it plans, one unit, drawn, acknowledges, and the move marker (0xb8)
/// shows; an empty group is released. Returns the point (None: no selection, the message unchanged).
pub fn path_to(
    host: &mut impl Host,
    player: HostRef,
    selection: HostRef,
    x: f32,
    y: f32,
    o: PathToOptions,
) -> Option<(f32, f32)> {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    let &first = ids.first()?;
    let (x, y, z) = host.path_to_point(first, x, y);
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 0, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_keep_mobile(group);
        let spec = EeGoalSpec::Location {
            point: [x, y, z],
            forced: o.forced,
            rotating: o.rotating,
            facing: o.facing,
            group_movement: o.group_movement,
        };
        let goal = host.goal_new(&spec);
        host.group_reset_paths(group);
        host.group_clear_goal(group);
        if let Some(goal) = goal {
            host.group_set_goal(group, goal, o.queued);
        }
        host.group_set_action(group, EE_ACTION_PREPARE_TO_MOVE);
        host.group_plan(group);
        let draw = host.group_ids(group, &mut ids);
        if !ids.is_empty() {
            let index = host.random(draw, 0, ids.len() as i32 - 1);
            host.play_acknowledgement(player, group, index);
        }
        host.send_group_command(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_MOVE, 0);
    }
    Some((x, y))
}

/// `kActionDropoffResource` (ee/EEUnitAction.h)
pub const EE_ACTION_DROPOFF_RESOURCE: i32 = 4011;

/// `EEMDropoffResource::Execute`: with a selection and a drop-off that is a complex unit
/// (`EEUnitCast<EEComplexUnit>(gWorld.GetUnit(id))`), one active group of the whole selection (slot 0, unsorted) goes
/// to the player's pending groups and spreads around the drop-off's tile; when it kept units it gets a Gather goal
/// with no resource and the drop-off (`new EEUGGather(NULL, dropoff, true)`) with the action Dropoff Resource, plans,
/// and one unit, drawn after the plan, acknowledges.
pub fn dropoff_resource(host: &mut impl Host, player: HostRef, selection: HostRef, dropoff_id: u32) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    let dropoff =
        host.unit(dropoff_id).filter(|u| u.owner == dropoff_id >> 24 && u.object_kind == EE_OBJECT_COMPLEX_UNIT);
    let Some(dropoff) = dropoff else { return };
    if ids.is_empty() {
        return;
    }
    let group = host.active_group_new(player);
    host.group_fill(group, selection, 0, 0);
    host.pending_push(player, group);
    host.group_spread_around_tile(group, dropoff.tile_x, dropoff.tile_y);
    host.group_ids(group, &mut ids);
    if ids.is_empty() {
        return;
    }
    host.group_clear_goal(group);
    let spec = EeGoalSpec::Gather { resource: EE_UNIT_ID_NONE, dropoff: dropoff_id, b1c: true };
    if let Some(goal) = host.goal_new(&spec) {
        host.group_set_goal(group, goal, false);
    }
    host.group_set_action(group, EE_ACTION_DROPOFF_RESOURCE);
    host.group_plan(group);
    let draw = host.group_ids(group, &mut ids);
    if !ids.is_empty() {
        let index = host.random(draw, 0, ids.len() as i32 - 1);
        host.play_acknowledgement(player, group, index);
    }
}

/// `EEActiveGroup::KeepCitizens`' test over the store: a commandable, living land or naval citizen. A unit in no list
/// has no record and is not kept.
pub fn keeps_citizen(unit: Option<&EeUnitRecord>) -> bool {
    unit.is_some_and(|u| {
        u.commandable != 0
            && u.hit_points > 0
            && (u.category == EE_UNIT_CATEGORY_LAND_CITIZEN || u.category == EE_UNIT_CATEGORY_NAVAL_CITIZEN)
    })
}

/// `EEMBuildWall::Execute` (the sender is the message's player, `gWorld.mPlayers[mPlayerID]`): with a selection, one
/// active group of the whole selection (slot 0, unsorted) goes to the player's pending groups and keeps its citizens;
/// when some are left the wall of the technology's class is planned from start to end as foundations
/// (`EEPlanWall(.., true, false, pieces)`) and one unit, drawn, acknowledges; then, when the plan made pieces, the
/// group builds them (`EEBuildWall`).
pub fn build_wall(
    host: &mut impl Host,
    player: HostRef,
    selection: HostRef,
    technology: i32,
    start: (f32, f32),
    end: (f32, f32),
) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    if ids.is_empty() {
        return;
    }
    let group = host.active_group_new(player);
    host.group_fill(group, selection, 0, 0);
    host.pending_push(player, group);
    host.group_keep_citizens(group);
    host.group_ids(group, &mut ids);
    if ids.is_empty() {
        return;
    }
    let pieces = host.wall_plan(player, technology, start, end);
    let draw = host.group_ids(group, &mut ids);
    if !ids.is_empty() {
        let index = host.random(draw, 0, ids.len() as i32 - 1);
        host.play_acknowledgement(player, group, index);
    }
    if !pieces.is_empty() {
        host.wall_build(group, &pieces);
    }
}

/// `kActionUnloadTransport` (ee/EEUnitAction.h)
pub const EE_ACTION_UNLOAD_TRANSPORT: i32 = 12001;

/// `EEMUnloadTransport::Execute`: with a selection, for each formation slot 1..5 a new active group filled from it
/// (sort 1); one that took units goes to the player's pending groups and spreads for the unload at the tile (x, y);
/// with units left, an unload goal is made for its first unit (`new EEUGUnloadTransport(first's complex unit, x, y,
/// false)`) and its units are walked in order until one carries cargo. That transport, when the goal can unload at
/// the destination with it (`SetTransport`, `CanUnloadAtDestination`), gets the group the goal with the action Unload
/// Transport, a plan and its acknowledgement. Else the goal is deleted, a last unit (the transport, or the walk's last
/// unit) still carrying cargo raises the "cannot unload there" event, and the group moves to the tile (`new
/// EEUGLocation(x, y, 0, false, true, false, 0, false, 0)`, Prepare To Move), plans, shows the move marker (0xb8) and
/// that unit acknowledges. An empty group is released.
pub fn unload_transport(host: &mut impl Host, player: HostRef, selection: HostRef, x: i64, y: i64) {
    let mut ids = Vec::new();
    host.group_ids(selection, &mut ids);
    if ids.is_empty() {
        return;
    }
    for slot in 1..6 {
        let group = host.active_group_new(player);
        host.group_fill(group, selection, 1, slot);
        host.group_ids(group, &mut ids);
        if ids.is_empty() {
            host.group_release(group);
            continue;
        }
        host.pending_push(player, group);
        host.group_spread_for_unload(group, x, y);
        host.group_ids(group, &mut ids);
        let Some(&first) = ids.first() else { continue };
        let spec = EeGoalSpec::Unload { first, tile: [x as f32, y as f32], b1c: false };
        let goal = host.goal_new(&spec);
        let selected = host.choose_transport(&ids, goal.as_ref());
        // Failed searches acknowledge the last unit tested, including
        // when the unload goal constructor returned no goal.
        let unit = selected.unwrap_or_else(|| *ids.last().unwrap());
        if let Some(goal) = goal {
            if selected.is_some() && host.goal_can_unload(&goal) {
                host.group_clear_goal(group);
                host.group_set_goal(group, goal, false);
                host.group_set_action(group, EE_ACTION_UNLOAD_TRANSPORT);
                host.group_plan(group);
                host.acknowledge_unit(player, unit);
                continue;
            }
            host.goal_release(goal);
        }
        if host.unit_can_unload(unit) {
            host.unload_warning(player, x, y);
        }
        host.group_clear_goal(group);
        let spec = EeGoalSpec::Move { point: [x as f32, y as f32], b1c: false };
        if let Some(goal) = host.goal_new(&spec) {
            host.group_set_goal(group, goal, false);
        }
        host.group_set_action(group, EE_ACTION_PREPARE_TO_MOVE);
        host.group_plan(group);
        host.send_group_command(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_MOVE, 0);
        host.acknowledge_unit(player, unit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::host::tests::{Call, MockHost};
    use std::collections::BTreeMap;

    fn unit(id: u32, domains: u8) -> EeUnitRecord {
        EeUnitRecord { id, valid: 1, hit_points: 10, domains, category: 1, unit_type: 3, ..Default::default() }
    }

    #[test]
    fn command_types_use_the_list_then_saved_units_while_dry_checks_use_live_ids() {
        let mut world = crate::World::new();
        let class = crate::ids::ClassId::new(2);
        let mut fields = crate::world::UnitClass::new();
        fields.fields.mUnitType = 42;
        fields.fields.mCanAttackGround = true;
        world.unit_classes_mut().insert(class, fields);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.unit.mUnitClass = Some(class);
        let (key, handle) = world.units_mut().insert(unit, false);
        world.units_mut().register_saved_id(crate::ids::SavedUnitId::new(7), key);
        assert_eq!(world.command_unit_type(7), 42);
        assert_eq!(world.command_unit_type(EE_UNIT_ID_NONE), -1);
        world.with_unit_store_ctx(|store, _| {
            store.insert(EeUnitRecord {
                id: 7,
                object: handle,
                unit_type: 13,
                can_attack_ground: 1,
                ..Default::default()
            });
        });
        assert_eq!(world.command_unit_type(7), 13);
        assert_eq!(world.update_record(7, handle).unwrap().unit_type, 13);
        assert!(world.update_record(7, handle.wrapping_add(1)).is_none());
        let mut members = vec![7, 8, 7];
        assert_eq!(MemberFilter::GroundAttackers.check(&world, &mut members), 2);
        assert_eq!(members, [7, 7]);
        world.unit_ids.register(7, handle as usize);
        assert_eq!(MemberFilter::GroundAttackers.check(&world, &mut members), 0);
        world.units_mut().remove(key);
        assert_eq!(MemberFilter::GroundAttackers.check(&world, &mut members), 2);
    }

    #[test]
    fn a_missing_object_class_is_distinct_from_all_unsigned_type_ids() {
        let mut host = MockHost::default();
        assert_eq!(unit_type(&mut host, 7), -1);
        host.object_types.insert(7, u32::MAX);
        assert_eq!(unit_type(&mut host, 7), i64::from(u32::MAX));
        assert_eq!(host.calls, [Call::ObjectType(7), Call::ObjectType(7)]);
    }

    #[test]
    fn the_formation_slots() {
        let land = unit(1, EE_MOVEMENT_LAND);
        let air = unit(2, EE_MOVEMENT_AIR);
        let sea = unit(3, EE_MOVEMENT_SEA);
        let sub = EeUnitRecord { category: EE_UNIT_CATEGORY_SUBMERGED_NAVAL, ..unit(4, EE_MOVEMENT_SEA) };
        let space = unit(5, 8);
        let building = EeUnitRecord { land_building: 1, ..unit(6, 0) };
        let amphibious = unit(7, EE_MOVEMENT_LAND | EE_MOVEMENT_SEA);
        let all = [land, air, sea, sub, space, building, amphibious];
        let slots: Vec<Vec<u32>> =
            (0..7).map(|s| all.iter().filter(|u| in_formation_slot(u, s)).map(|u| u.id).collect()).collect();
        assert_eq!(
            slots,
            vec![vec![1, 2, 3, 4, 5, 6, 7], vec![2], vec![1, 6, 7], vec![3, 7], vec![4], vec![5], vec![]]
        );
        assert!(!in_formation_slot(&land, -1));
    }

    #[test]
    fn fill_takes_valid_living_units_of_the_slot_in_order() {
        let mut view = BTreeMap::new();
        for u in [
            unit(10, EE_MOVEMENT_LAND),
            EeUnitRecord { valid: 0, ..unit(11, EE_MOVEMENT_LAND) },
            EeUnitRecord { hit_points: 0, ..unit(12, EE_MOVEMENT_LAND) },
            EeUnitRecord { hit_points: -5, ..unit(13, EE_MOVEMENT_LAND) },
            unit(14, EE_MOVEMENT_AIR),
            unit(15, EE_MOVEMENT_LAND),
        ] {
            view.insert(u.id, u);
        }
        let mut out = Vec::new();
        // 99 is in no list: not taken; 10 twice: taken twice
        fill_members(&mut view, &[15, 99, 10, 11, 12, 13, 14, 10], 2, &mut out);
        assert_eq!(out, vec![0, 2, 7]);
        out.clear();
        fill_members(&mut view, &[15, 14, 10], 1, &mut out);
        assert_eq!(out, vec![1]);
        out.clear();
        fill_members(&mut view, &[], 0, &mut out);
        assert!(out.is_empty());
    }

    /// The host calls of `EEMExplore::Execute` for a selection whose land units fill slot 2 (the C++ body's order)
    #[test]
    fn explore_makes_the_original_calls_in_order() {
        let mut host = MockHost::default();
        let player = HostRef(0x500 as *mut std::ffi::c_void);
        let selection = HostRef(0x600 as *mut std::ffi::c_void);
        // the mock's Fill: slot 2 takes three units, KeepMobileUnits keeps two of them
        host.fills.insert(2, vec![0x0100_0001, 0x0100_0002, 0x0100_0003]);
        host.mobile = vec![0x0100_0001, 0x0100_0003];
        host.draws = vec![1];
        explore(&mut host, player, selection);
        let g = |n: usize| HostRef((0x1000 + n) as *mut std::ffi::c_void);
        let mut expected = Vec::new();
        for slot in 1..6 {
            let group = g(slot as usize);
            expected.push(Call::NewGroup(player, group));
            expected.push(Call::Fill(group, selection, 1, slot));
            if slot != 2 {
                expected.push(Call::Release(group));
                continue;
            }
            expected.extend([
                Call::Pending(player, group),
                Call::KeepMobile(group),
                Call::ClearGoal(group),
                Call::GoalNew(1, 0),
                Call::SetGoal(group, 10, false),
                Call::SetAction(group, EE_ACTION_FIND_UNEXPLORED_AREA),
                Call::Plan(group),
                Call::Random(0, 1),
                Call::Acknowledge(player, group, 1),
            ]);
        }
        assert_eq!(host.calls, expected);
        assert_eq!(host.live, 0, "the goal went to the group");
    }

    #[test]
    fn explore_draws_nothing_when_no_unit_stays_mobile() {
        let mut host = MockHost::default();
        host.fills.insert(1, vec![7]);
        host.fills.insert(3, vec![8, 9]);
        host.mobile = vec![9];
        explore(&mut host, HostRef(std::ptr::null_mut()), HostRef(std::ptr::null_mut()));
        let draws: Vec<_> = host.calls.iter().filter(|c| matches!(c, Call::Random(..))).collect();
        assert_eq!(draws, vec![&Call::Random(0, 0)]);
        let plans = host.calls.iter().filter(|c| matches!(c, Call::Plan(_))).count();
        assert_eq!(plans, 2);
        let releases = host.calls.iter().filter(|c| matches!(c, Call::Release(_))).count();
        assert_eq!(releases, 3);
    }

    fn complex(id: u32, unit_type: i64) -> EeUnitRecord {
        EeUnitRecord {
            id,
            owner: id >> 24,
            object_kind: EE_OBJECT_COMPLEX_UNIT,
            valid: 1,
            hit_points: 10,
            unit_type,
            can_attack_ground: 1,
            ..Default::default()
        }
    }

    fn r(n: usize) -> HostRef {
        HostRef(n as *mut std::ffi::c_void)
    }

    /// `EEMAttackGround::Execute`'s calls: the height clamped at 0, the draw before the goal, the drawn unit
    /// acknowledging, a group whose ground attackers are all gone kept pending without a goal
    #[test]
    fn attack_ground_makes_the_original_calls_in_order() {
        let mut host = MockHost { specs: true, height: -2.5, ..Default::default() };
        let (player, selection) = (r(0x500), r(0x600));
        host.groups.insert(0x600, vec![0x0100_0001, 0x0100_0002, 0x0100_0003]);
        host.fills.insert(2, vec![0x0100_0001, 0x0100_0002, 0x0100_0003]);
        host.fills.insert(3, vec![0x0100_0004]);
        host.ground = vec![0x0100_0001, 0x0100_0003];
        host.draws = vec![1];
        attack_ground(&mut host, player, selection, 10.5, 20.25);
        let g = |n: usize| r(0x1000 + n);
        let mut expected = vec![Call::MapHeight(10.5f32.to_bits(), 20.25f32.to_bits())];
        for slot in 1..6 {
            let group = g(slot as usize);
            expected.push(Call::NewGroup(player, group));
            expected.push(Call::Fill(group, selection, 0, slot));
            match slot {
                2 => expected.extend([
                    Call::Pending(player, group),
                    Call::KeepGround(group),
                    Call::Random(0, 1),
                    Call::ClearGoal(group),
                    Call::GoalNew(2, 1),
                    Call::Spec(
                        2,
                        EE_UNIT_ID_NONE,
                        EE_UNIT_ID_NONE,
                        [10.5f32.to_bits(), 20.25f32.to_bits(), 0.0f32.to_bits()],
                        1,
                        0,
                    ),
                    Call::SetGoal(group, 3, false),
                    Call::SetAction(group, EE_ACTION_ATTACK_LOCATION),
                    Call::Plan(group),
                    Call::Send(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_ATTACK, 0),
                    Call::AcknowledgeUnit(player, 0x0100_0003),
                ]),
                3 => expected.extend([Call::Pending(player, group), Call::KeepGround(group)]),
                _ => expected.push(Call::Release(group)),
            }
        }
        assert_eq!(host.calls, expected);
        assert_eq!(host.live, 0);
    }

    #[test]
    fn attack_ground_without_a_selection_does_nothing() {
        let mut host = MockHost::default();
        host.fills.insert(1, vec![7]);
        attack_ground(&mut host, r(1), r(2), 1.0, 1.0);
        assert!(host.calls.is_empty());
        // a positive height stays; NaN is not below 0
        for (height, z) in [(3.0f32, 3.0f32), (f32::NAN, f32::NAN)] {
            let mut host = MockHost { specs: true, height, ..Default::default() };
            host.groups.insert(2, vec![7]);
            host.fills.insert(1, vec![7]);
            host.ground = vec![7];
            attack_ground(&mut host, r(1), r(2), 1.0, 1.0);
            let spec = host.calls.iter().find_map(|c| match c {
                Call::Spec(_, _, _, bits, ..) => Some(bits[2]),
                _ => None,
            });
            assert_eq!(spec, Some(z.to_bits()));
        }
    }

    #[test]
    fn the_ground_attackers_test() {
        assert!(keeps_ground_attacker(Some(&complex(1, 3))));
        assert!(!keeps_ground_attacker(Some(&EeUnitRecord { can_attack_ground: 0, ..complex(1, 3) })));
        assert!(!keeps_ground_attacker(None));
    }

    /// `EEMPatrol::Execute`'s calls for a target of another player: the route read once, the goal made before the
    /// clear, the marker, the draw after the plan
    #[test]
    fn patrol_makes_the_original_calls_in_order() {
        let mut host = MockHost { specs: true, ..Default::default() };
        let (player, selection) = (r(0x500), r(0x600));
        let target = 0x0200_0009;
        host.units.insert(target, complex(target, 5));
        host.units.insert(0x0100_0001, complex(0x0100_0001, 3));
        host.routes.insert(target, 0x7700);
        host.groups.insert(0x600, vec![0x0100_0001, 0x0100_0002]);
        host.fills.insert(4, vec![0x0100_0001, 0x0100_0002]);
        host.mobile = vec![0x0100_0001, 0x0100_0002];
        host.draws = vec![1];
        patrol(&mut host, player, selection, target as i32);
        let g = |n: usize| r(0x1000 + n);
        let mut expected = vec![Call::Route(target)];
        for slot in 1..6 {
            let group = g(slot as usize);
            expected.push(Call::NewGroup(player, group));
            expected.push(Call::Fill(group, selection, 0, slot));
            if slot != 4 {
                expected.push(Call::Release(group));
                continue;
            }
            expected.extend([
                Call::Pending(player, group),
                Call::KeepMobile(group),
                Call::GoalNew(7, 1),
                Call::Spec(7, target, EE_UNIT_ID_NONE, [0; 3], 1, 0x7700),
                Call::ClearGoal(group),
                Call::SetGoal(group, 9, false),
                Call::SetAction(group, EE_ACTION_MOVE_TO_NEXT_PATROL_POINT),
                Call::Plan(group),
                Call::Send(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_TARGET, 0),
                Call::Random(0, 1),
                Call::Acknowledge(player, group, 1),
            ]);
        }
        assert_eq!(host.calls, expected);
        assert_eq!(host.live, 0);
    }

    #[test]
    fn patrol_targets() {
        let (player, selection) = (r(0x500), r(0x600));
        let first = 0x0100_0001;
        let base = || {
            let mut host = MockHost::default();
            host.units.insert(first, complex(first, 3));
            host.groups.insert(0x600, vec![first]);
            host
        };
        // no such unit, a unit of another list than its id names, a simple unit: no target, nothing done
        for (id, rec) in [
            (0x0200_0001u32, None),
            (0x0200_0002, Some(EeUnitRecord { owner: 3, ..complex(0x0200_0002, 5) })),
            (
                0x0200_0003,
                Some(EeUnitRecord { object_kind: crate::units::kinds::EE_OBJECT_UNIT, ..complex(0x0200_0003, 5) }),
            ),
        ] {
            let mut host = base();
            if let Some(rec) = rec {
                host.units.insert(id, rec);
            }
            patrol(&mut host, player, selection, id as i32);
            assert!(host.calls.is_empty(), "{id:x}");
        }
        // -1: the nearest town's point; a town without a route keeps the target (none); a route without points
        // clears it
        for (point, calls) in [
            (None, vec![Call::TownPoint(first)]),
            (Some(EE_UNIT_ID_NONE), vec![Call::TownPoint(first)]),
            (Some(0x0100_0005), vec![Call::TownPoint(first), Call::Route(0x0100_0005)]),
        ] {
            let mut host = base();
            host.town_point = point;
            patrol(&mut host, player, selection, -1);
            let head: Vec<_> = host.calls.iter().take(calls.len()).collect();
            assert_eq!(head, calls.iter().collect::<Vec<_>>());
            if point.is_none_or(|p| p == EE_UNIT_ID_NONE) {
                assert_eq!(host.calls.len(), 1);
            }
        }
        // -1 without a selection: no town asked
        let mut host = MockHost { town_point: Some(0x0100_0005), ..Default::default() };
        patrol(&mut host, player, selection, -1);
        assert!(host.calls.is_empty());
        // a selected path point takes the target's tile; a path point out of the store is read on the object
        let mut host = base();
        host.units.insert(first, complex(first, EE_UNIT_TYPE_PATH_POINT));
        host.units.insert(0x0100_0002, complex(0x0100_0002, 3));
        patrol(&mut host, player, selection, 0x0100_0002);
        assert_eq!(host.calls, vec![Call::AddUnitTile(first, 0x0100_0002, player)]);
        let mut host = base();
        host.units.remove(&first);
        host.object_types.insert(first, EE_UNIT_TYPE_PATH_POINT as u32);
        host.units.insert(0x0100_0002, complex(0x0100_0002, 3));
        patrol(&mut host, player, selection, 0x0100_0002);
        assert_eq!(host.calls, vec![Call::ObjectType(first), Call::AddUnitTile(first, 0x0100_0002, player)]);
    }

    fn resource(id: u32, amount: i64) -> EeUnitRecord {
        EeUnitRecord { resource_amount: amount, tile_x: 40, tile_y: 41, ..complex(id, 7) }
    }

    /// `EEMGatherResource::Execute`'s calls: one group of the whole selection, the queued flag before the spread, the
    /// goal queued as the message says, the marker on the resource, the draw after the plan
    #[test]
    fn gather_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let target = 0x0000_0042;
        for queued in [false, true] {
            let mut host = MockHost { specs: true, ..Default::default() };
            host.units.insert(target, resource(target, 300));
            host.groups.insert(0x600, vec![0x0100_0001, 0x0100_0002]);
            host.fills.insert(0, vec![0x0100_0001, 0x0100_0002]);
            host.draws = vec![1];
            gather(&mut host, player, selection, target, queued);
            let group = r(0x1001);
            assert_eq!(
                host.calls,
                vec![
                    Call::NewGroup(player, group),
                    Call::Fill(group, selection, 0, 0),
                    Call::Pending(player, group),
                    Call::Queued(group, queued),
                    Call::SpreadResource(group, target),
                    Call::ClearGoal(group),
                    Call::GoalNew(4, 1),
                    Call::Spec(4, target, EE_UNIT_ID_NONE, [0; 3], 1, 0),
                    Call::SetGoal(group, 6, queued),
                    Call::SetAction(group, EE_ACTION_GATHER_RESOURCE),
                    Call::Plan(group),
                    Call::Send(group, target, player, EE_GROUP_COMMAND_TARGET, 0),
                    Call::Random(0, 1),
                    Call::Acknowledge(player, group, 1),
                ]
            );
            assert_eq!(host.live, 0);
        }
    }

    #[test]
    fn gather_needs_a_selection_and_a_resource_left() {
        let (player, selection) = (r(0x500), r(0x600));
        for (amount, selected, owner) in [(0, true, 0), (-1, true, 0), (5, false, 0), (5, true, 3)] {
            let mut host = MockHost::default();
            host.units.insert(0x42, EeUnitRecord { owner, ..resource(0x42, amount) });
            if selected {
                host.groups.insert(0x600, vec![0x0100_0001]);
            }
            host.fills.insert(0, vec![0x0100_0001]);
            gather(&mut host, player, selection, 0x42, false);
            assert!(host.calls.is_empty(), "{amount} {selected} {owner}");
        }
        // the spread left no unit: pending, no goal
        let mut host = MockHost { mobile: vec![0x0100_0009], ..Default::default() };
        host.units.insert(0x42, resource(0x42, 5));
        host.groups.insert(0x600, vec![0x0100_0001]);
        host.fills.insert(0, vec![0x0100_0001]);
        gather(&mut host, player, selection, 0x42, false);
        assert!(matches!(host.calls.last(), Some(Call::SpreadResource(..))));
    }

    /// `EEMRepairUnit::Execute`'s calls: the spread around the target's tile; queued: build targets only; else every
    /// unit orders the repair, then every one is added back; the draw last
    #[test]
    fn repair_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let target = 0x0100_0007;
        let units = [0x0100_0001, 0x0100_0002];
        for queued in [false, true] {
            let mut host = MockHost::default();
            host.units.insert(target, resource(target, 0));
            host.groups.insert(0x600, units.to_vec());
            host.fills.insert(0, units.to_vec());
            repair(&mut host, player, selection, target, queued);
            let group = r(0x1001);
            let mut expected = vec![
                Call::NewGroup(player, group),
                Call::Fill(group, selection, 0, 0),
                Call::Pending(player, group),
                Call::SpreadTile(group, 40, 41),
            ];
            if queued {
                expected.extend(units.iter().map(|&u| Call::AddBuildTarget(u, target)));
            } else {
                expected.extend(units.iter().map(|&u| Call::OrderRepair(u, target)));
                expected.extend(units.iter().map(|&u| Call::AddMember(group, u)));
            }
            expected.extend([Call::Random(0, 1), Call::Acknowledge(player, group, 0)]);
            assert_eq!(host.calls, expected);
        }
        // no target, no selection: nothing
        let mut host = MockHost::default();
        host.groups.insert(0x600, units.to_vec());
        repair(&mut host, player, selection, 0x0100_0099, false);
        assert!(host.calls.is_empty());
        let mut host = MockHost::default();
        host.units.insert(target, resource(target, 0));
        repair(&mut host, player, selection, target, false);
        assert!(host.calls.is_empty());
    }
    /// `EEMAddPatrolPoint::Execute`'s calls: the keeps, the new patrol's point before the clear, the draw last
    #[test]
    fn add_patrol_point_makes_the_original_calls_in_order() {
        let mut host = MockHost { specs: true, ..Default::default() };
        let (player, selection) = (r(0x500), r(0x600));
        let first = 0x0100_0001;
        host.units.insert(first, complex(first, 3));
        host.groups.insert(0x600, vec![first, 0x0100_0002, 0x0100_0003]);
        host.fills.insert(2, vec![first, 0x0100_0002, 0x0100_0003]);
        host.fills.insert(3, vec![0x0100_0004]);
        host.mobile = vec![first, 0x0100_0002, 0x0100_0003];
        host.non_citizens = vec![0x0100_0002, 0x0100_0003];
        host.draws = vec![1];
        add_patrol_point(&mut host, player, selection, 12.5, 30.0);
        let (x, y) = (12.5f32.to_bits(), 30.0f32.to_bits());
        let g = |n: usize| r(0x1000 + n);
        let mut expected = vec![Call::GoalRoute(first)];
        for slot in 1..6 {
            let group = g(slot as usize);
            expected.push(Call::NewGroup(player, group));
            expected.push(Call::Fill(group, selection, 0, slot));
            match slot {
                2 | 3 => {
                    expected.extend([
                        Call::Pending(player, group),
                        Call::KeepMobile(group),
                        Call::KeepNonCitizens(group),
                        Call::GoalNew(6, 1),
                        Call::Spec(6, EE_UNIT_ID_NONE, EE_UNIT_ID_NONE, [0; 3], 1, 0),
                        Call::GoalAddPoint(9, x, y, player),
                        Call::ClearGoal(group),
                        Call::SetGoal(group, 9, false),
                        Call::SetAction(group, EE_ACTION_MOVE_TO_NEXT_PATROL_POINT),
                        Call::Plan(group),
                    ]);
                    if slot == 2 {
                        expected.extend([Call::Random(0, 1), Call::Acknowledge(player, group, 1)]);
                    }
                }
                _ => expected.push(Call::Release(group)),
            }
        }
        assert_eq!(host.calls, expected);
        assert_eq!(host.live, 0);
    }

    #[test]
    fn add_patrol_point_routes() {
        let (player, selection) = (r(0x500), r(0x600));
        let first = 0x0100_0001;
        let (x, y) = (4.0f32.to_bits(), 5.0f32.to_bits());
        // nothing selected: a lone patrol
        let mut host = MockHost::default();
        add_patrol_point(&mut host, player, selection, 4.0, 5.0);
        assert_eq!(host.calls, vec![Call::LonePatrol(player, x, y)]);
        // a path point first: the point into its route (out of the store: its type read on the object)
        for in_store in [true, false] {
            let mut host = MockHost::default();
            host.groups.insert(0x600, vec![first]);
            if in_store {
                host.units.insert(first, complex(first, EE_UNIT_TYPE_PATH_POINT));
            } else {
                host.object_types.insert(first, EE_UNIT_TYPE_PATH_POINT as u32);
            }
            add_patrol_point(&mut host, player, selection, 4.0, 5.0);
            let tail = host.calls.last().unwrap();
            assert_eq!(tail, &Call::InsertPoint(first, x, y, player));
        }
        // a patrolling first unit: the point added to its goal's route
        let mut host = MockHost::default();
        host.groups.insert(0x600, vec![first]);
        host.units.insert(first, complex(first, 3));
        host.goal_routes.insert(first, 0x7700);
        add_patrol_point(&mut host, player, selection, 4.0, 5.0);
        assert_eq!(host.calls, vec![Call::GoalRoute(first), Call::AddPoint(r(0x7700), x, y, player)]);
    }

    #[test]
    fn the_non_citizens_test() {
        let soldier = EeUnitRecord { commandable: 1, category: 1, ..complex(1, 3) };
        assert!(keeps_non_citizen(Some(&soldier)));
        assert!(!keeps_non_citizen(Some(&EeUnitRecord { commandable: 0, ..soldier })));
        assert!(!keeps_non_citizen(Some(&EeUnitRecord { hit_points: 0, ..soldier })));
        assert!(!keeps_non_citizen(Some(&EeUnitRecord { category: EE_UNIT_CATEGORY_LAND_CITIZEN, ..soldier })));
        assert!(!keeps_non_citizen(Some(&EeUnitRecord { category: EE_UNIT_CATEGORY_NAVAL_CITIZEN, ..soldier })));
        assert!(!keeps_non_citizen(None));
    }
    /// `EEMAttackUnit::Execute`'s calls: the queued flag on every new group, the spread, the draw before the goal,
    /// the goal's attacker the selection's first unit as it is then, the marker on the target, the drawn unit
    #[test]
    fn attack_unit_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let target = 0x0200_0009;
        for (queued, convert) in [(false, false), (true, true)] {
            let mut host = MockHost { specs: true, ..Default::default() };
            host.units.insert(target, EeUnitRecord { tile_x: 7, tile_y: 8, ..complex(target, 5) });
            host.groups.insert(0x600, vec![0x0100_0003, 0x0100_0001]);
            host.fills.insert(2, vec![0x0100_0001, 0x0100_0003]);
            host.fills.insert(4, vec![0x0100_0005]);
            host.mobile = vec![0x0100_0001, 0x0100_0003];
            host.draws = vec![1];
            attack_unit(&mut host, player, selection, target, queued, convert);
            let g = |n: usize| r(0x1000 + n);
            let mut expected = Vec::new();
            for slot in 1..6 {
                let group = g(slot as usize);
                expected.push(Call::NewGroup(player, group));
                expected.push(Call::Fill(group, selection, 1, slot));
                expected.push(Call::Queued(group, queued));
                match slot {
                    2 => expected.extend([
                        Call::Pending(player, group),
                        Call::SpreadUnit(group, target, 7, 8),
                        Call::Random(0, 1),
                        Call::ClearGoal(group),
                        Call::GoalNew(3, 1),
                        Call::Spec(3, 0x0100_0003, target, [0; 3], 1, 0),
                        Call::SetGoal(group, 2, queued),
                        Call::SetAction(group, EE_ACTION_ATTACK_ENEMY_UNIT),
                        Call::Plan(group),
                        Call::Send(group, target, player, EE_GROUP_COMMAND_ATTACK, 0),
                        Call::AcknowledgeUnit(player, 0x0100_0003),
                    ]),
                    4 => expected.extend([Call::Pending(player, group), Call::SpreadUnit(group, target, 7, 8)]),
                    _ => expected.push(Call::Release(group)),
                }
            }
            assert_eq!(host.calls, expected);
            assert_eq!(host.live, 0);
        }
    }

    #[test]
    fn attack_unit_needs_a_selection_and_a_living_target() {
        let (player, selection) = (r(0x500), r(0x600));
        let target = 0x0200_0009;
        for (hit_points, selected, owner) in [(0, true, 2), (-3, true, 2), (5, false, 2), (5, true, 3)] {
            let mut host = MockHost::default();
            host.units.insert(target, EeUnitRecord { hit_points, owner, ..complex(target, 5) });
            if selected {
                host.groups.insert(0x600, vec![0x0100_0001]);
            }
            host.fills.insert(1, vec![0x0100_0001]);
            attack_unit(&mut host, player, selection, target, false, false);
            assert!(host.calls.is_empty(), "{hit_points} {selected} {owner}");
        }
    }

    /// `EEMHealUnit::Execute`'s calls: the target's complex unit read once, a goal per group that took units, the
    /// draw after the plan; a target without a complex unit is refused
    #[test]
    fn heal_unit_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let target = 0x0100_0007;
        let mut host = MockHost { specs: true, ..Default::default() };
        host.units.insert(target, complex(target, 5));
        host.complex_of.insert(target, 0x0100_0008);
        host.fills.insert(5, vec![0x0100_0001, 0x0100_0002]);
        host.draws = vec![1];
        heal_unit(&mut host, player, selection, target);
        let g = |n: usize| r(0x1000 + n);
        let mut expected = vec![Call::ComplexOf(target)];
        for slot in 1..6 {
            let group = g(slot as usize);
            expected.push(Call::NewGroup(player, group));
            expected.push(Call::Fill(group, selection, 1, slot));
            if slot != 5 {
                expected.push(Call::Release(group));
                continue;
            }
            expected.extend([
                Call::Pending(player, group),
                Call::ClearGoal(group),
                Call::GoalNew(5, 1),
                Call::Spec(5, 0x0100_0008, EE_UNIT_ID_NONE, [0; 3], 1, 0),
                Call::SetGoal(group, 15, false),
                Call::SetAction(group, EE_ACTION_HEAL_UNIT),
                Call::Plan(group),
                Call::Random(0, 1),
                Call::Acknowledge(player, group, 1),
            ]);
        }
        assert_eq!(host.calls, expected);
        assert_eq!(host.live, 0);
        // no such unit, a unit of another list than its id names: nothing; no complex unit: refused after the read
        for owner in [None, Some(3)] {
            let mut host = MockHost::default();
            if let Some(owner) = owner {
                host.units.insert(target, EeUnitRecord { owner, ..complex(target, 5) });
            }
            heal_unit(&mut host, player, selection, target);
            assert!(host.calls.is_empty());
        }
        let mut host = MockHost::default();
        host.units.insert(target, complex(target, 5));
        host.complex_of.insert(target, EE_UNIT_ID_NONE);
        heal_unit(&mut host, player, selection, target);
        assert_eq!(host.calls, vec![Call::ComplexOf(target)]);
    }
    /// `EEMPathTo::Execute`'s calls: the point adjusted once, the goal before the paths' reset and the clear, the
    /// draw after the plan, the marker after the acknowledgement (also for a group the keep emptied)
    #[test]
    fn path_to_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let first = 0x0100_0001;
        let o = PathToOptions { facing: 0.75, forced: true, rotating: false, queued: true, group_movement: true };
        let mut host = MockHost { specs: true, path_point: Some((20.5, 21.5, 3.25)), ..Default::default() };
        host.groups.insert(0x600, vec![first, 0x0100_0002]);
        host.fills.insert(2, vec![first, 0x0100_0002]);
        host.fills.insert(3, vec![0x0100_0009]);
        host.mobile = vec![first, 0x0100_0002];
        host.draws = vec![1];
        assert_eq!(path_to(&mut host, player, selection, 20.2, 21.9, o), Some((20.5, 21.5)));
        let bits = [20.5f32.to_bits(), 21.5f32.to_bits(), 3.25f32.to_bits()];
        let g = |n: usize| r(0x1000 + n);
        let mut expected = vec![Call::PathPoint(first, 20.2f32.to_bits(), 21.9f32.to_bits())];
        for slot in 1..6 {
            let group = g(slot as usize);
            expected.push(Call::NewGroup(player, group));
            expected.push(Call::Fill(group, selection, 0, slot));
            if slot != 2 && slot != 3 {
                expected.push(Call::Release(group));
                continue;
            }
            expected.extend([
                Call::Pending(player, group),
                Call::KeepMobile(group),
                Call::GoalNew(8, 1),
                Call::Spec(8, EE_UNIT_ID_NONE, EE_UNIT_ID_NONE, bits, 1, 0),
                Call::Location(0.75f32.to_bits(), 0, 1),
                Call::ResetPaths(group),
                Call::ClearGoal(group),
                Call::SetGoal(group, 1, true),
                Call::SetAction(group, EE_ACTION_PREPARE_TO_MOVE),
                Call::Plan(group),
            ]);
            if slot == 2 {
                expected.extend([Call::Random(0, 1), Call::Acknowledge(player, group, 1)]);
            }
            expected.push(Call::Send(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_MOVE, 0));
        }
        assert_eq!(host.calls, expected);
        assert_eq!(host.live, 0);
        // no selection: nothing, the point unchanged
        let mut host = MockHost::default();
        assert_eq!(path_to(&mut host, player, selection, 1.0, 2.0, o), None);
        assert!(host.calls.is_empty());
    }

    /// `EEMDropoffResource::Execute`'s calls: one group of the whole selection spread around the drop-off's tile, the
    /// Gather goal with no resource, the draw after the plan; nothing for a drop-off that is not a complex unit of the
    /// id's player, or for no selection; a group the spread emptied stays pending with no goal
    #[test]
    fn dropoff_resource_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let dropoff = 0x0100_0007;
        let mut host = MockHost { specs: true, ..Default::default() };
        host.units.insert(dropoff, EeUnitRecord { tile_x: 30, tile_y: 41, ..complex(dropoff, 0x50) });
        host.groups.insert(0x600, vec![0x0100_0001, 0x0100_0002]);
        host.fills.insert(0, vec![0x0100_0001, 0x0100_0002]);
        host.draws = vec![1];
        dropoff_resource(&mut host, player, selection, dropoff);
        let group = r(0x1001);
        assert_eq!(
            host.calls,
            vec![
                Call::NewGroup(player, group),
                Call::Fill(group, selection, 0, 0),
                Call::Pending(player, group),
                Call::SpreadTile(group, 30, 41),
                Call::ClearGoal(group),
                Call::GoalNew(4, 1),
                Call::Spec(4, EE_UNIT_ID_NONE, dropoff, [0; 3], 1, 0),
                Call::SetGoal(group, 6, false),
                Call::SetAction(group, EE_ACTION_DROPOFF_RESOURCE),
                Call::Plan(group),
                Call::Random(0, 1),
                Call::Acknowledge(player, group, 1),
            ]
        );
        assert_eq!(host.live, 0);
        // a drop-off of another player's id, a simple unit, an unknown id, or no selection: nothing
        for (id, record) in [
            (dropoff, EeUnitRecord { owner: 2, ..complex(dropoff, 0x50) }),
            (dropoff, EeUnitRecord { object_kind: crate::units::kinds::EE_OBJECT_UNIT, ..complex(dropoff, 0x50) }),
            (0x0100_0099, complex(dropoff, 0x50)),
        ] {
            let mut host = MockHost::default();
            host.units.insert(dropoff, record);
            host.groups.insert(0x600, vec![0x0100_0001]);
            dropoff_resource(&mut host, player, selection, id);
            assert!(host.calls.is_empty());
        }
        let mut host = MockHost::default();
        host.units.insert(dropoff, complex(dropoff, 0x50));
        dropoff_resource(&mut host, player, selection, dropoff);
        assert!(host.calls.is_empty());
        // the group is empty after the spread (here: Fill took nobody): pending, no goal, no draw
        let mut host = MockHost::default();
        host.units.insert(dropoff, complex(dropoff, 0x50));
        host.groups.insert(0x600, vec![0x0100_0001]);
        dropoff_resource(&mut host, player, selection, dropoff);
        let group = r(0x1001);
        assert_eq!(
            host.calls,
            vec![
                Call::NewGroup(player, group),
                Call::Fill(group, selection, 0, 0),
                Call::Pending(player, group),
                Call::SpreadTile(group, 0, 0),
            ]
        );
    }

    #[test]
    fn keeps_citizen_tests_the_store() {
        let citizen = EeUnitRecord { commandable: 1, category: EE_UNIT_CATEGORY_LAND_CITIZEN, ..complex(1, 0x20) };
        assert!(keeps_citizen(Some(&citizen)));
        assert!(keeps_citizen(Some(&EeUnitRecord { category: EE_UNIT_CATEGORY_NAVAL_CITIZEN, ..citizen })));
        assert!(!keeps_citizen(Some(&EeUnitRecord { category: 1, ..citizen })));
        assert!(!keeps_citizen(Some(&EeUnitRecord { commandable: 0, ..citizen })));
        assert!(!keeps_citizen(Some(&EeUnitRecord { hit_points: 0, ..citizen })));
        assert!(!keeps_citizen(None));
    }

    /// `EEMBuildWall::Execute`'s calls: the plan after the keep, the draw before the build, the pieces always
    /// released; no plan when no citizen is left, no build when the plan made no piece
    #[test]
    fn build_wall_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let bits = [1.5f32.to_bits(), 2.5f32.to_bits(), 9.5f32.to_bits(), 2.5f32.to_bits()];
        for pieces in [vec![31, 8, 31], vec![]] {
            let count = pieces.len();
            let mut host = MockHost { wall_pieces: pieces.clone(), ..Default::default() };
            host.groups.insert(0x600, vec![0x0100_0001, 0x0100_0002, 0x0100_0003]);
            host.fills.insert(0, vec![0x0100_0001, 0x0100_0002, 0x0100_0003]);
            host.citizens = vec![0x0100_0001, 0x0100_0003];
            host.draws = vec![1];
            build_wall(&mut host, player, selection, 0x2a, (1.5, 2.5), (9.5, 2.5));
            let group = r(0x1001);
            let mut expected = vec![
                Call::NewGroup(player, group),
                Call::Fill(group, selection, 0, 0),
                Call::Pending(player, group),
                Call::KeepCitizens(group),
                Call::WallPlan(player, 0x2a, bits),
                Call::Random(0, 1),
                Call::Acknowledge(player, group, 1),
            ];
            if count > 0 {
                expected.push(Call::WallBuild(group, pieces));
            }
            assert_eq!(host.calls, expected, "{count} pieces");
        }
        // no citizen left: pending, kept, nothing planned
        let mut host = MockHost::default();
        host.groups.insert(0x600, vec![0x0100_0001]);
        host.fills.insert(0, vec![0x0100_0001]);
        build_wall(&mut host, player, selection, 0x2a, (1.5, 2.5), (9.5, 2.5));
        let group = r(0x1001);
        assert_eq!(
            host.calls,
            vec![
                Call::NewGroup(player, group),
                Call::Fill(group, selection, 0, 0),
                Call::Pending(player, group),
                Call::KeepCitizens(group),
            ]
        );
        // no selection: nothing
        let mut host = MockHost::default();
        build_wall(&mut host, player, selection, 0x2a, (1.5, 2.5), (9.5, 2.5));
        assert!(host.calls.is_empty());
    }

    /// `EEMUnloadTransport::Execute`'s calls: the unload goal for the group's first unit, the cargo walk stopping at
    /// the first transport, the goal given when it can unload there; else deleted, the warning for a loaded last unit,
    /// the move with its marker; a group the spread emptied stays pending with no goal
    #[test]
    fn unload_transport_makes_the_original_calls_in_order() {
        let (player, selection) = (r(0x500), r(0x600));
        let (a, b, c) = (0x0100_0001, 0x0100_0002, 0x0100_0003);
        let xy = [10.0f32.to_bits(), 12.0f32.to_bits(), 0];
        for (there, cargo) in [(true, vec![b]), (false, vec![b]), (true, vec![])] {
            let mut host = MockHost { specs: true, unload_there: there, cargo: cargo.clone(), ..Default::default() };
            host.groups.insert(0x600, vec![a, b, c]);
            host.fills.insert(2, vec![a, b, c]);
            unload_transport(&mut host, player, selection, 10, 12);
            let g = |n: usize| r(0x1000 + n);
            let mut expected = Vec::new();
            for slot in 1..6 {
                let group = g(slot as usize);
                expected.push(Call::NewGroup(player, group));
                expected.push(Call::Fill(group, selection, 1, slot));
                if slot != 2 {
                    expected.push(Call::Release(group));
                    continue;
                }
                expected.extend([
                    Call::Pending(player, group),
                    Call::SpreadUnload(group, 10, 12),
                    Call::GoalNew(9, 0),
                    Call::Spec(9, a, EE_UNIT_ID_NONE, xy, 0, 0),
                    Call::CanUnload(a),
                    Call::CanUnload(b),
                ]);
                let unit = if cargo.is_empty() {
                    expected.push(Call::CanUnload(c));
                    c
                } else {
                    expected.extend([Call::SetTransport(8, b), Call::CanUnloadThere(8)]);
                    b
                };
                if there && !cargo.is_empty() {
                    expected.extend([
                        Call::ClearGoal(group),
                        Call::SetGoal(group, 8, false),
                        Call::SetAction(group, EE_ACTION_UNLOAD_TRANSPORT),
                        Call::Plan(group),
                        Call::AcknowledgeUnit(player, unit),
                    ]);
                    continue;
                }
                expected.push(Call::CanUnload(unit));
                if !cargo.is_empty() {
                    expected.push(Call::UnloadWarning(player, 10, 12));
                }
                expected.extend([
                    Call::ClearGoal(group),
                    Call::GoalNew(10, 0),
                    Call::Spec(10, EE_UNIT_ID_NONE, EE_UNIT_ID_NONE, xy, 0, 0),
                    Call::SetGoal(group, 1, false),
                    Call::SetAction(group, EE_ACTION_PREPARE_TO_MOVE),
                    Call::Plan(group),
                    Call::Send(group, EE_UNIT_ID_NONE, player, EE_GROUP_COMMAND_MOVE, 0),
                    Call::AcknowledgeUnit(player, unit),
                ]);
            }
            assert_eq!(host.calls, expected, "there {there} cargo {cargo:?}");
            assert_eq!(host.live, 0, "every goal given or deleted");
        }
        // no selection: nothing
        let mut host = MockHost::default();
        unload_transport(&mut host, player, selection, 10, 12);
        assert!(host.calls.is_empty());
    }
}
