//! The world calls a Rust decision makes (RUST_PLAN R5b.4 leaf 5, stage one): the host is the C++ game
//! (`src/Empire Earth/Units/EEUnitHost.cpp`, `include/ee/EEUnitStore.h`). A decision reads units' plain state from
//! the store (`store`) and acts through these calls; it gets the objects it acts on as opaque references and never
//! dereferences them.
//!
//! - A group (`EEGroup*`: the sender's selected group, an active group a body builds) is a `HostRef`; its units are
//!   read as ids (`Host::group_ids`: the group's vector in its order, the game's order).
//! - A goal is created by the host from a `EeGoalSpec` (the constructor and its arguments, units by id) and comes
//!   back as a `GoalHandle` that owns it until a host call consumes it or `Host::goal_release` deletes it.
//!
//! No Rust reference lives across a host call: the calls take and return plain values.

use std::ffi::c_void;
use std::ptr::NonNull;

#[cfg(test)]
use crate::units::players::PlayerRecord;
use crate::units::store::EeUnitRecord;

/// A missing unit in a group command.
pub const EE_UNIT_ID_NONE: u32 = u32::MAX;

/// Group commands carry unit IDs until the host resolves them in the live world.
/// The b1c flag is passed to the goal allocator unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EeGoalSpec {
    Explore { b1c: bool },
    AttackGround { point: [f32; 3], b1c: bool },
    AttackUnit { attacker: u32, target: u32, b1c: bool, convert: bool },
    Gather { resource: u32, dropoff: u32, b1c: bool },
    Heal { target: u32, b1c: bool },
    Patrol { b1c: bool },
    PatrolRoute { route: HostRef, target: u32, b1c: bool },
    Location { point: [f32; 3], forced: bool, rotating: bool, facing: f32, group_movement: bool },
    Unload { first: u32, tile: [f32; 2], b1c: bool },
    Move { point: [f32; 2], b1c: bool },
    Cast { caster: u32, target: u32, tile: [i32; 2], technology: i32, b1c: bool },
    Build { target: u32, b1c: bool },
}

/// An object the host owns (a group), as Rust holds it: an address handed back to the host, never read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostRef(pub *mut c_void);

/// A goal the host created; it owns the goal until a host call consumes it or `Host::goal_release` deletes it.
#[derive(Debug, PartialEq, Eq)]
pub struct GoalHandle(NonNull<c_void>);

impl GoalHandle {
    pub fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
    /// The handle of a goal the host just created (null: none)
    pub fn from_ptr(goal: *mut c_void) -> Option<Self> {
        NonNull::new(goal).map(GoalHandle)
    }
}

/// The host's calls. A group made by `active_group_new` is the body's until `pending_push` hands it to the player
/// or `group_release` drops it.
pub trait Host {
    /// A unit's record in the store (a copy: no store lock is held across a host call), None when the unit is in no
    /// player's list.
    fn unit(&mut self, id: u32) -> Option<EeUnitRecord>;
    /// A live group snapshot retains its simulation stream. Dry and recording hosts
    /// supply their own deterministic draws and need no shared state.
    type Draw;
    fn group_ids(&mut self, group: HostRef, out: &mut Vec<u32>) -> Self::Draw;
    /// A new goal, or None when the host builds no goal of that constructor (or a unit it names is gone).
    fn goal_new(&mut self, spec: &EeGoalSpec) -> Option<GoalHandle>;
    /// The kind of a goal (`EEUnitGoal::mKind`).
    fn goal_kind(&mut self, goal: &GoalHandle) -> u8;
    /// Deletes a goal no call consumed.
    fn goal_release(&mut self, goal: GoalHandle);
    /// `new EEActiveGroup(player)`
    fn active_group_new(&mut self, player: HostRef) -> HostRef;
    /// `EEActiveGroup::Fill(selection, sort, slot)` (its test is `group::fill_members`)
    fn group_fill(&mut self, group: HostRef, selection: HostRef, sort: i32, slot: i32);
    /// `group->Dereference()`: a group nothing took
    fn group_release(&mut self, group: HostRef);
    /// `player->mPendingGroups.push_back(group)` (the player takes the body's reference)
    fn pending_push(&mut self, player: HostRef, group: HostRef);
    /// `EEActiveGroup::KeepMobileUnits`
    fn group_keep_mobile(&mut self, group: HostRef);
    /// `EEActiveGroup::ClearGoal`
    fn group_clear_goal(&mut self, group: HostRef);
    /// `EEActiveGroup::SetGoal(goal, queued)`: the group takes the goal
    fn group_set_goal(&mut self, group: HostRef, goal: GoalHandle, queued: bool);
    /// `group->mAction = action`
    fn group_set_action(&mut self, group: HostRef, action: i32);
    /// `EEActiveGroup::Plan`
    fn group_plan(&mut self, group: HostRef);
    /// `gPhysics->GetRandom(low, high)` (the simulation's draw)
    fn random(&mut self, draw: Self::Draw, low: i32, high: i32) -> i32;
    /// `player->PlayAcknowledgement(group->GetUnit(index))`
    fn play_acknowledgement(&mut self, player: HostRef, group: HostRef, index: i32);
    /// `gWorld.GetMap()->GetHeight(point)` for a point at (x, y)
    fn map_height(&mut self, x: f32, y: f32) -> f32;
    /// `EEActiveGroup::KeepGroundAttackers` (its test is `group::keeps_ground_attacker` over the store)
    fn group_keep_ground_attackers(&mut self, group: HostRef);
    /// `EESendGroupCommand(group, target (EE_UNIT_ID_NONE: NULL), player->mPlayerID, command, queue)`: the local
    /// command markers
    fn send_group_command(&mut self, group: HostRef, target: u32, player: HostRef, command: i32, queue: i32);
    /// `player->PlayAcknowledgement(unit)`
    fn acknowledge_unit(&mut self, player: HostRef, unit: u32);
    /// `unit->FindNearestTown()`: None when there is none or it has no patrol group, else its patrol group's point
    /// nearest to the unit's tile (`GetNearest`; EE_UNIT_ID_NONE: the route has no point)
    fn town_patrol_point(&mut self, unit: u32) -> Option<u32>;
    /// `unit->mPatrolGroup->AddPoint(GE2DPoint(target's tile), player->mPlayerID)`
    fn patrol_add_unit_tile(&mut self, unit: u32, target: u32, player: HostRef);
    /// `unit->mPatrolGroup` (a route, for a goal spec's `object`)
    fn unit_patrol_group(&mut self, unit: u32) -> HostRef;
    /// The listed type or the saved object's class when the unit has left its list.
    fn command_unit_type(&mut self, unit: u32) -> i64;
    /// Compare the dry group's object and store predicates in one read.
    fn check_members(&self, ids: &mut Vec<u32>, filter: crate::units::group::MemberFilter) -> u32;
    /// `group->mIsQueued = queued`
    fn group_set_queued(&mut self, group: HostRef, queued: bool);
    /// `EEActiveGroup::SpreadAroundResource(target)`
    fn group_spread_around_resource(&mut self, group: HostRef, target: u32);
    /// `EEActiveGroup::SpreadAroundTile(x, y)`
    fn group_spread_around_tile(&mut self, group: HostRef, x: i64, y: i64);
    /// `unit->mComplexUnit->AddBuildTarget(target)`, then its `mHasShiftQueuedBuild = true`
    fn unit_add_build_target(&mut self, unit: u32, target: u32);
    /// `unit->mComplexUnit`'s `OrderRepair(target)`, `StartAction(kActionIdle)`, `mUnitClass->ActionChanged(it)`
    fn unit_order_repair(&mut self, unit: u32, target: u32);
    /// `group->AddMember(unit->mComplexUnit->mComplexUnit, true)`
    fn group_add_member(&mut self, group: HostRef, unit: u32);
    /// `EEActiveGroup::KeepNonCitizens` (its test is `group::keeps_non_citizen` over the store)
    fn group_keep_non_citizens(&mut self, group: HostRef);
    /// `new EEPPatrolGroup`, `AddPoint(GE2DPoint(x, y), player->mPlayerID)`, `player->AddPatrolGroup(it)`, the
    /// body's reference released
    fn patrol_new_lone(&mut self, player: HostRef, x: f32, y: f32);
    /// `unit->mPatrolGroup->InsertPatrolPointAt(GE2DPoint(x, y), player->mPlayerID, unit)`
    fn patrol_insert_point_at(&mut self, unit: u32, x: f32, y: f32, player: HostRef);
    /// the route of the unit's current goal when it is a patrol (`EEGoalCast<EEUGPatrol>(unit->GetGoal())`), else null
    fn unit_goal_patrol_route(&mut self, unit: u32) -> HostRef;
    /// `route->AddPoint(GE2DPoint(x, y), player->mPlayerID)`
    fn patrol_add_point(&mut self, route: HostRef, x: f32, y: f32, player: HostRef);
    /// a new patrol goal's route: `goal->mPatrolGroup->AddPoint(GE2DPoint(x, y), player->mPlayerID)`, then
    /// `player->AddPatrolGroup(goal->mPatrolGroup)`
    fn goal_patrol_add_point(&mut self, goal: &GoalHandle, x: f32, y: f32, player: HostRef);
    /// `EEActiveGroup::SpreadAroundUnit(target, x, y)`
    fn group_spread_around_unit(&mut self, group: HostRef, target: u32, x: i64, y: i64);
    /// `unit->GetComplexUnit()` as an id (EE_UNIT_ID_NONE: none), read on the object
    fn unit_complex_id(&mut self, unit: u32) -> u32;
    /// EEMPathTo's point before its loop (the map's closest tile, a building the unit cannot pass): (x, y) in, the
    /// point the body uses and its height out
    fn path_to_point(&mut self, first: u32, x: f32, y: f32) -> (f32, f32, f32);
    /// `EEActiveGroup::ResetUnitsPaths`
    fn group_reset_paths(&mut self, group: HostRef);
    /// `EEActiveGroup::KeepCitizens` (its test is `group::keeps_citizen` over the store)
    fn group_keep_citizens(&mut self, group: HostRef);
    /// Plan the foundations in build order. The resulting list belongs to the calling order.
    fn wall_plan(&mut self, player: HostRef, technology: i32, start: (f32, f32), end: (f32, f32)) -> Vec<u64>;
    /// `EEBuildWall(group, pieces)`
    fn wall_build(&mut self, group: HostRef, pieces: &[u64]);
    /// `EEActiveGroup::SpreadForUnload(x, y)`
    fn group_spread_for_unload(&mut self, group: HostRef, x: i64, y: i64);
    /// the unit carries cargo it can unload: `(mUnitClass->IsTransport() || mUnitClass->mIsParatrooperBomber) &&
    /// mComplexUnit->GetNumCargoUnits() > 0`, read on the object
    fn unit_can_unload(&mut self, unit: u32) -> bool;
    /// Select the first carrier with cargo, and assign it to the goal if present.
    fn choose_transport(&mut self, ids: &[u32], goal: Option<&GoalHandle>) -> Option<u32>;
    /// `goal->CanUnloadAtDestination()` on an unload goal not yet given
    fn goal_can_unload(&mut self, goal: &GoalHandle) -> bool;
    /// `player->mEvents.AddEvent(U2DPoint<long>(x, y), 2, player, 0x7c3b, false)`: "cannot unload there"
    fn unload_warning(&mut self, player: HostRef, x: i64, y: i64);
    /// `player->mTechnologies->Get(technology)->mData->mUnitClass` (None: the player has no such node)
    fn technology_unit_class(&mut self, player: HostRef, technology: i32) -> Option<i32>;
    /// `player->mNumCapitols`
    fn player_num_capitols(&mut self, player: HostRef) -> i32;
    /// `player->CanProduce(technology, 0x20, 1, true, 3, NULL)`
    fn can_produce(&mut self, player: HostRef, technology: i32) -> bool;
    /// `EECanPlaceOnTile(player, unit_type, x, y, false, 1)`
    fn can_place_on_tile(&mut self, player: HostRef, unit_type: i32, x: i64, y: i64) -> bool;
    /// the farms `EEFindFreeFarm(unit, true, &ring)` finds from ring 1 on until it finds none, in order (unit: a
    /// complex unit's id; EE_UNIT_ID_NONE: none)
    fn free_farms(&mut self, unit: u32, out: &mut Vec<u32>);
    /// `std::sort` of the farms (complex units' ids) around the tile (x, y): `EETileDistanceLess` (built first, then
    /// paid for, then the nearer; EEMBuildUnit) or, `greater`, `EEFarmDistanceGreater` (the reverse; EEMSmartFarmers)
    fn sort_farms(&mut self, farms: &mut [u32], x: i64, y: i64, greater: bool);
    /// `unit->AddBuildTarget(target)` (a granary's farm: the shift flag is not touched)
    fn unit_add_farm_target(&mut self, unit: u32, target: u32);
    /// `unit->OrderRepair(target)`
    fn unit_order_build(&mut self, unit: u32, target: u32);
    /// `unit->StartAction(action)`, then `unit->mUnitClass->ActionChanged(unit)`
    fn unit_start_action(&mut self, unit: u32, action: i32);
    /// the farm of the unit's load goal: `EEGoalCast<EEUGGather>(unit->GetLoadGoal())`'s resource when it is a farm,
    /// its complex unit as an id (EE_UNIT_ID_NONE: no such goal, no resource or not a farm)
    fn unit_load_farm(&mut self, unit: u32) -> u32;
    /// `EEGetFarmDropSites(farm, sites)`: the player's granaries at the farm's corners and sides, as ids
    fn farm_drop_sites(&mut self, farm: u32, out: &mut Vec<u32>) -> bool;
    /// `target->CanTake(unit, unit->mResourceType)`
    fn can_take(&mut self, target: u32, unit: u32) -> bool;
    /// Non-farm orders require a positive load before checking the destination.
    fn can_drop_carried(&mut self, target: u32, unit: u32) -> bool {
        self.unit(unit).is_some_and(|u| u.resource_amount > 0) && self.can_take(target, unit)
    }
    /// `unit->SetGatheredResource(NULL)`
    fn unit_drop_gathered(&mut self, unit: u32);
    /// `EEWorkFarm(farm, unit)`
    fn work_farm(&mut self, farm: u32, unit: u32);
    /// `unit->SetGoal(goal, false, 0)`: the unit takes the goal
    fn unit_set_goal(&mut self, unit: u32, goal: GoalHandle);
    /// `EEActiveGroup::Finish`
    fn group_finish(&mut self, group: HostRef);
    /// the calamity class of the technology's node (`EECalamityManager::GetCalamityClass(node->mData->mCalamity)`):
    /// the class, its `mClassEnum`, its `mIsCastByAllSelected` (None: no node, or no class)
    fn calamity_of(&mut self, player: HostRef, technology: i32) -> Option<(HostRef, i32, bool)>;
    /// `class->CanCastAt(unit, location, x, y, true, target (EE_UNIT_ID_NONE: NULL))`: 0 when it can
    fn calamity_can_cast_at(&mut self, class: HostRef, unit: u32, x: i32, y: i32, target: u32) -> i32;
    /// `player->mTechnologies->Get(technology)->Contains(unit_type)`
    fn technology_contains(&mut self, player: HostRef, technology: i32, unit_type: i64) -> bool;
    /// The caster's power and its class's cost in the same world.
    fn casting_power(&mut self, unit: u32, class: HostRef) -> (i32, i32);
    /// `unit->mPlayer` (the player object, as the bodies' player references are)
    fn unit_player(&mut self, unit: u32) -> HostRef;
    /// `EEActiveGroup::SplitCalamityCasters(class, player's node of the technology, target)`
    fn group_split_calamity_casters(
        &mut self,
        group: HostRef,
        class: HostRef,
        player: HostRef,
        technology: i32,
        target: u32,
    );
    /// `goal->Clone()`
    fn goal_clone(&mut self, goal: &GoalHandle) -> Option<GoalHandle>;
    /// `EEActiveGroup::RemoveUnit(unit)`
    fn group_remove_unit(&mut self, group: HostRef, unit: u32);
    /// `unit->ClearGoals(0)`
    fn unit_clear_goals(&mut self, unit: u32);
    /// `unit->mHitPoints` read on the object, for a unit the store does not hold
    fn object_hit_points(&mut self, unit: u32) -> i32;
    /// The target owner's stance towards the acting player, looked up in one table snapshot.
    fn hostile_to(&mut self, owner: u64, player: u64) -> bool;
    /// `player->mActiveGroup` (null: none)
    fn player_selection(&mut self, player: HostRef) -> HostRef;
    /// `EEIsSeenBy(unit, player, true)`, read on the objects
    fn unit_seen_by(&mut self, unit: u32, player: HostRef) -> bool;
    /// `unit->mUnitClass->CanBeAttacked() && EEDamageFactor(unit->mUnitClass->mFamily, index) > 0.0f`
    fn unit_attackable(&mut self, unit: u32, damage_index: i64) -> bool;
    /// A rally target must be visible or have a live image, and have a targetable class.
    fn rally_targetable(&mut self, unit: u32, seen: bool) -> bool;
    /// `unit->mComplexUnit->CanAttackClass(target->mUnitClass)`
    fn unit_can_attack_class(&mut self, unit: u32, target: u32) -> bool;
    /// `unit->mStats->mMaxHitPoints`
    fn unit_max_hit_points(&mut self, unit: u32) -> i32;
    /// `unit->mUnitClass->mGarrisonCapacity`
    fn unit_garrison_capacity(&mut self, unit: u32) -> i32;
    /// `unit->mTileNode != NULL`
    fn unit_has_tile_node(&mut self, unit: u32) -> bool;
    /// `unit->mUnitClass->SharesRallyPoint(unit_type)`
    fn unit_shares_rally_point(&mut self, unit: u32, unit_type: i64) -> bool;
    /// `unit->GetNumGoalQueues()`
    fn unit_num_goal_queues(&mut self, unit: u32) -> usize;
    /// `unit->ClearGoalQueue(queue)`
    fn unit_clear_goal_queue(&mut self, unit: u32, queue: i64);
    /// `unit->ClearAllGoalQueues()`
    fn unit_clear_all_goal_queues(&mut self, unit: u32);
    /// `unit->QueueGoal(goal, queue)`: the unit takes the goal
    fn unit_queue_goal(&mut self, unit: u32, goal: GoalHandle, queue: i64);
    /// `unit->mGoalQueues[queue].ResetTimer()`, then `AddTime(ms)`
    fn unit_queue_timer(&mut self, unit: u32, queue: i64, ms: i64);
    /// `unit->mGoalState->Clone()` (the unit's active goal)
    fn unit_goal_clone(&mut self, unit: u32) -> Option<GoalHandle>;
    /// EEMSetRallyGoal's garrison: a new load garrison goal with no units (`EEUGRust::NewLoad`); when
    /// `IsLoadGarrisonValid`, the garrison takes it (`SetGoal(goal, 0, 0)`, `StartAction(mMaxVelocity > 0 ?
    /// PrepareToMove : PickedUpLoadableUnits)`, `ActionChanged`) and its clone comes back; else it is deleted (None)
    fn garrison_rally_load(&mut self, garrison: u32) -> Option<GoalHandle>;
    /// A unit the store does not hold, read on the object (a selected unit already out of its list): its id, hit
    /// points, class category and type (-1: no class), command and tile; None when no unit has the id.
    fn object_record(&mut self, unit: u32) -> Option<EeUnitRecord>;
    /// `unit->mUnitClass->mAirTrafficType`
    fn unit_air_traffic_type(&mut self, unit: u32) -> i32;
    /// `unit->mGoalQueues[queue].Clear()` (the queue alone: not `ClearGoalQueue`)
    fn unit_queue_clear(&mut self, unit: u32, queue: i64);
    /// `unit->GetPlayer()->mAirTraffic[unit->mUnitClass->mAirTrafficType - 1]->ClearAirportQueue(unit, 0)`
    fn unit_clear_air_traffic(&mut self, unit: u32);
    /// `unit->RefreshGoals()`, then `RefreshActiveGoal()`
    fn unit_refresh_goals(&mut self, unit: u32);
    /// `unit->ClearBuildTargets()`
    fn unit_clear_build_targets(&mut self, unit: u32);
    /// `unit->mUnitClass->ActionChanged(unit)`
    fn unit_action_changed(&mut self, unit: u32);
    /// `unit->Halt()`
    fn unit_halt(&mut self, unit: u32);
    /// The class flags the load orders read on the object: `EE_UNITS_LOAD_CAN_GARRISON` (`mUnitClass->mCanGarrison`),
    /// `EE_UNITS_LOAD_TRANSPORT` (`mUnitClass->IsTransport()`), `EE_UNITS_LOAD_MOVES` (`mStats->mMaxVelocity > 0.0f`)
    fn unit_load_traits(&mut self, unit: u32) -> u8;
    /// The carrier's load goal of the kind, a goal the carrier owns (null: none): a garrison's `mGoalState`, a
    /// transport's `GetLoadGoal()`, when its `mKind` is `kind`
    fn unit_load_goal(&mut self, unit: u32, kind: u8) -> HostRef;
    /// `goal->AddLoadUnits(units)` on a load goal
    fn load_goal_add_units(&mut self, goal: HostRef, units: &[u32]);
    /// `EEUGRust::NewLoad(kind, carrier, units, flag)` (the units sorted by id, no id twice): a goal the host keeps
    /// (the carrier takes it through `unit_take_load_goal`; an invalid garrison goal is never deleted, as the original)
    fn load_goal_new(&mut self, kind: u8, carrier: u32, units: &[u32], flag: bool) -> HostRef;
    /// A load goal's `IsLoadGarrisonValid()` and `GetLoadUnitTile()`
    fn load_goal_fields(&mut self, goal: HostRef) -> (bool, i32, i32);
    /// `goal->Clone()` of a load goal
    fn load_goal_clone(&mut self, goal: HostRef) -> Option<GoalHandle>;
    /// `unit->SetGoal(goal, 0, 0)`: the carrier takes the new load goal
    fn unit_take_load_goal(&mut self, unit: u32, goal: HostRef);
    /// `player->mEvents.AddEvent(U2DPoint<long>(x, y), 2, player, code, false)`
    fn player_event(&mut self, player: HostRef, x: i64, y: i64, code: i32);
    /// `group->AddMember(unit, true)` (a complex unit)
    fn group_add_unit(&mut self, group: HostRef, unit: u32);
    /// `EEUCTransport::FilterLoadable(&units, transport, &rejected)`: the units the transport cannot take leave
    /// `units` (in order) for `rejected`
    fn transport_filter(&mut self, transport: u32, units: &mut Vec<u32>, rejected: &mut Vec<u32>);
    /// The player's node of the technology (`player->GetTechTree()->Get(technology)`), None when it has none
    fn research_node(&mut self, player: HostRef, technology: i32) -> Option<crate::units::research::ResearchNode>;
    /// `gWorld.mGameOptions.mIsScenarioGame`
    fn scenario_game(&mut self, player: HostRef) -> bool;
    /// `unit->mUnitClass->SharesResearch(unit_type)`
    fn unit_shares_research(&mut self, unit: u32, unit_type: i64) -> bool;
    /// `unit->GetBuildQueueSize()`, `mCurrentResearch`, `mIsDisabled`
    fn unit_research_state(&mut self, unit: u32) -> (usize, i32, bool);
    /// `unit->QueueResearch(technology, front)`
    fn unit_queue_research(&mut self, unit: u32, technology: i32, front: bool);
    /// `player->mHackUnitClass`
    fn player_hack_class(&mut self, player: HostRef) -> i32;
    /// `gUnitClassTable[unit_type]`'s `mCategory` and `IsLandBuilding()`, None for no class
    fn unit_class_info(&mut self, unit_type: i32) -> Option<(u32, bool)>;
    /// A lower-left corner when the player's class footprint fits the published map.
    fn building_origin(&mut self, player_id: i64, unit_type: i32, center: [f32; 2]) -> Option<[i64; 2]>;
    /// The cheat's unit of the class for the player at the point's ground, facing pi (its reload cleared, its power
    /// full; the creation sound for the current player)
    fn hack_create_unit(&mut self, unit_type: i32, x: f32, y: f32, player_id: i64);
}

/// Commands that can complete a building need access to the initiating input
/// stream. Query-only hosts and ordinary selection commands need no such access.
pub trait ConstructionHost: Host {
    /// `EEMakeBuilding(player, unit_type, x, y)` as an id (EE_UNIT_ID_NONE: none)
    fn make_building(&mut self, player: HostRef, unit_type: i32, x: i64, y: i64) -> u32;
    /// The cheat's building of the class for the player at its lower left corner, built (the creation sound for the
    /// current player)
    fn hack_create_building(&mut self, unit_type: i32, x: i64, y: i64, player_id: i64);
}

/// `Host::unit_load_traits`' bits
pub const EE_UNITS_LOAD_CAN_GARRISON: u8 = 1;
pub const EE_UNITS_LOAD_TRANSPORT: u8 = 2;
pub const EE_UNITS_LOAD_MOVES: u8 = 4;
/// `Host::research_node`'s bits: the node was found, `ResearchNode`'s flags
pub const EE_UNITS_RESEARCH_FOUND: u8 = 1;
pub const EE_UNITS_RESEARCH_HERO: u8 = 2;
pub const EE_UNITS_RESEARCH_BUNDESWEHR: u8 = 4;
pub const EE_UNITS_RESEARCH_MAKES_UNIT: u8 = 8;
pub const EE_UNITS_RESEARCH_EPOCH: u8 = 16;

/// The sweep records patrol decisions as part of USGC. Its town hull queries
/// still run, but only the live host emits independent geometry records.
pub(super) struct GameHost<C = (), A = ()> {
    pub(super) owner: A,
    commands: C,
    /// Only a live order host can present markers. Dry sweeps record the orders themselves.
    pub(super) markers: Option<super::ag::MarkerSender>,
    pub(super) town_capture: crate::astar::area_ops::GeometryCapture,
}

impl GameHost {
    pub(super) fn orders<C, A>(owner: A, commands: C, send: super::ag::MarkerSender) -> GameHost<C, A> {
        GameHost {
            owner,
            commands,
            markers: Some(send),
            town_capture: crate::astar::area_ops::GeometryCapture::TopLevel,
        }
    }

    pub(super) fn for_sweep<A>(owner: A) -> GameHost<(), A> {
        GameHost {
            owner,
            commands: (),
            markers: None,
            town_capture: crate::astar::area_ops::GeometryCapture::Suppressed,
        }
    }
}

impl<C: FnMut(crate::units::uu_body::UnitAction), A> GameHost<C, A> {
    fn replant(&mut self, unit_id: u32) {
        (self.commands)(crate::units::uu_body::UnitAction::Replant { unit_id });
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;

    use crate::units::patrol_group as pg;
    use crate::world::game_hooks::GameWorld;

    /// Wraps a handle integer as a [`HostRef`].
    fn href(v: u64) -> HostRef {
        HostRef(std::ptr::with_exposed_provenance_mut(v as usize))
    }

    /// Wraps a goal handle integer as a [`GoalHandle`].
    fn goal_from_u64(v: u64) -> Option<GoalHandle> {
        GoalHandle::from_ptr(std::ptr::with_exposed_provenance_mut(v as usize))
    }

    use crate::units::ag_host::AgGame;
    use crate::units::group_host::GameGroups;
    use crate::units::group_obj::{self as go, GroupHost};
    use crate::units::player::PlayerMutation;

    /// A group the host handed out (its handle is the group object's address).
    fn grp(group: HostRef) -> go::G {
        group.0.cast()
    }

    impl<C> GameHost<C, &dyn GameWorld> {
        fn with_player<R>(&self, player: HostRef, f: impl FnOnce(crate::world::PlayerView<'_>) -> R) -> Option<R> {
            self.owner.inspect(|world| crate::world::PlayerView::from_world_handle(world, player.0 as u64).map(f))
        }

        fn player_id(&self, player: HostRef) -> u32 {
            self.with_player(player, |p| p.id()).unwrap_or(0)
        }

        fn by_id(&self, id: u32) -> u64 {
            self.owner.inspect(|world| crate::units::ffi::UnitLookup::Live.resolve_in(world, id) as u64)
        }

        fn view_of<R>(&self, id: u32, f: impl FnOnce(&crate::world::UnitView) -> R) -> Option<R> {
            self.owner.inspect(|world| order_unit(world, id).as_ref().map(f))
        }
    }

    fn order_unit(world: &crate::World, id: u32) -> Option<crate::world::UnitView<'_>> {
        if id == u32::MAX {
            return None;
        }
        let key = crate::units::rec::UnitKey::SavedOrLegacy(crate::ids::SavedUnitId::new(id));
        let (unit, _) = key.resolve(world)?;
        crate::world::UnitView::from_world_id(world, unit)
    }

    use crate::units::uh_body::{self as uh, game::UhGame};

    impl<C> Host for GameHost<C, &dyn GameWorld> {
        fn unit(&mut self, id: u32) -> Option<EeUnitRecord> {
            self.owner.inspect(|world| world.unit_record(id))
        }
        type Draw = std::sync::Arc<ee_base::random::RandomStream>;
        fn group_ids(&mut self, group: HostRef, out: &mut Vec<u32>) -> Self::Draw {
            // Freeze all IDs before an order can change membership.
            out.clear();
            self.owner.inspect(|world| {
                if let Some(group) = world.groups().get_raw(grp(group) as u64) {
                    out.extend(group.units.iter().map(|&member| {
                        if member == 0 {
                            u32::MAX
                        } else {
                            world.units().get_by_handle(member).map_or(0, |unit| unit.rts.mUnitID)
                        }
                    }));
                }
                world.shared.random.clone()
            })
        }
        fn goal_new(&mut self, spec: &EeGoalSpec) -> Option<GoalHandle> {
            // SAFETY: the sweep runs on the simulation's thread holding the world (goal_spec.rs)
            GoalHandle::from_ptr(crate::units::goal_spec::new_goal(spec))
        }
        fn goal_kind(&mut self, goal: &GoalHandle) -> u8 {
            // SAFETY: a goal the host created and nothing consumed: its `mKind`
            crate::units::goal_obj::goal_kind_at(goal.as_ptr() as usize)
        }
        fn goal_release(&mut self, goal: GoalHandle) {
            crate::units::goal_obj::delete_goal(goal.as_ptr() as usize as u64);
        }
        // SAFETY (each call below): the references are objects the host handed out (the sender, its selection, a
        // group from active_group_new) and live for the body's call
        fn active_group_new(&mut self, player: HostRef) -> HostRef {
            HostRef(go::new(&mut GameGroups, crate::world::group::GroupKind::Active, player.0 as u64, 0).cast())
        }
        fn group_fill(&mut self, group: HostRef, selection: HostRef, sort: i32, slot: i32) {
            go::fill(&mut GameGroups, grp(group), grp(selection), sort as i64, slot as i64)
        }
        fn group_release(&mut self, group: HostRef) {
            go::dereference(&mut GameGroups, grp(group))
        }
        fn pending_push(&mut self, player: HostRef, group: HostRef) {
            GameGroups.player_groups_push(player.0 as u64, crate::units::group_obj::GroupList::Pending, group.0 as u64)
        }
        fn group_keep_mobile(&mut self, group: HostRef) {
            crate::units::ag::keep_mobile(&mut AgGame(self.markers), group.0 as u64)
        }
        fn group_clear_goal(&mut self, group: HostRef) {
            go::clear_goal(&mut GameGroups, grp(group))
        }
        fn group_set_goal(&mut self, group: HostRef, goal: GoalHandle, queued: bool) {
            go::set_goal(&mut GameGroups, grp(group), goal.as_ptr() as usize as u64, queued)
        }
        fn group_set_action(&mut self, group: HostRef, action: i32) {
            self.owner.update(|world| {
                go::GroupOrder { group: group.0 as usize as u64, action: Some(action), ..Default::default() }
                    .apply_in(world)
            });
        }
        fn group_plan(&mut self, group: HostRef) {
            crate::units::ag::plan(&mut AgGame(self.markers), group.0 as u64)
        }
        fn random(&mut self, draw: Self::Draw, low: i32, high: i32) -> i32 {
            draw.generate_int(low, high)
        }
        fn play_acknowledgement(&mut self, player: HostRef, group: HostRef, index: i32) {
            // SAFETY: a live group the host handed out
            let unit = self.owner.inspect(|w| go::unit_at(w, grp(group), index as usize));
            crate::units::selection::play_acknowledgement(&mut GameGroups, player.0 as u64, unit)
        }
        // SAFETY (each call below): plain values, and objects the host handed out as above; a unit id the host
        // resolves through the registry (the units a body names are alive for its call)
        fn map_height(&mut self, x: f32, y: f32) -> f32 {
            uh::map_height(&mut UhGame(self.owner), x, y)
        }
        fn group_keep_ground_attackers(&mut self, group: HostRef) {
            go::keep(&mut GameGroups, grp(group), 1)
        }
        fn send_group_command(&mut self, group: HostRef, target: u32, player: HostRef, command: i32, queue: i32) {
            if let Some(send) = self.markers {
                send(crate::units::ag::GroupMarker {
                    group: group.0 as u64,
                    target: self.by_id(target),
                    player_id: self.player_id(player),
                    command,
                    queue,
                });
            }
        }
        fn acknowledge_unit(&mut self, player: HostRef, unit: u32) {
            crate::units::selection::play_acknowledgement(&mut GameGroups, player.0 as u64, self.by_id(unit))
        }
        fn town_patrol_point(&mut self, unit: u32) -> Option<u32> {
            let object = self.by_id(unit);
            if object == 0 {
                return None;
            }
            let town = crate::units::cu_world::find_nearest_town_with_capture(
                &mut crate::units::cu_body::game::Game::default(),
                object,
                self.town_capture,
            );
            uh::town_patrol_point(&mut UhGame(self.owner), unit, town)
        }
        fn patrol_add_unit_tile(&mut self, unit: u32, target: u32, player: HostRef) {
            let (route, (x, y)) = self.owner.inspect(|w| {
                (
                    order_unit(w, unit).map_or(0, |u| u.patrol_group_handle()),
                    order_unit(w, target).map_or((0, 0), |u| u.tile_xy()),
                )
            });
            pg::game_add_point(route, x as f32, y as f32, self.player_id(player))
        }
        fn unit_patrol_group(&mut self, unit: u32) -> HostRef {
            href(self.view_of(unit, |u| u.patrol_group_handle()).unwrap_or(0))
        }
        fn command_unit_type(&mut self, unit: u32) -> i64 {
            self.owner.inspect(|world| world.command_unit_type(unit))
        }
        fn check_members(&self, ids: &mut Vec<u32>, filter: crate::units::group::MemberFilter) -> u32 {
            self.owner.inspect(|world| filter.check(world, ids))
        }
        fn group_set_queued(&mut self, group: HostRef, queued: bool) {
            self.owner.update(|world| {
                go::GroupOrder { group: group.0 as usize as u64, queued: Some(queued), ..Default::default() }
                    .apply_in(world)
            });
        }
        fn group_spread_around_resource(&mut self, group: HostRef, target: u32) {
            let target = self.by_id(target);
            crate::units::ag::spread_around_resource(&mut AgGame(self.markers), group.0 as u64, target)
        }
        fn group_spread_around_tile(&mut self, group: HostRef, x: i64, y: i64) {
            crate::units::ag::spread_around_tile(&mut AgGame(self.markers), group.0 as u64, x as i32, y as i32, false)
        }
        fn unit_add_build_target(&mut self, unit: u32, target: u32) {
            uh::unit_add_build_target(&mut UhGame(self.owner), unit, target)
        }
        fn unit_order_repair(&mut self, unit: u32, target: u32) {
            uh::unit_order_repair(&mut UhGame(self.owner), unit, target)
        }
        fn group_add_member(&mut self, group: HostRef, unit: u32) {
            // `UnitOf(unit)->mComplexUnit->mComplexUnit`
            let complex = self.view_of(unit, |u| u.complex_unit_handle()).unwrap_or(0);
            go::add_member(&mut GameGroups, grp(group), complex, true)
        }
        fn group_keep_non_citizens(&mut self, group: HostRef) {
            go::keep(&mut GameGroups, grp(group), 0)
        }
        fn patrol_new_lone(&mut self, player: HostRef, x: f32, y: f32) {
            uh::patrol_new_lone(&mut UhGame(self.owner), player.0 as usize as u64, x, y)
        }
        fn patrol_insert_point_at(&mut self, unit: u32, x: f32, y: f32, player: HostRef) {
            let (object, route) = self.owner.inspect(|w| {
                (
                    w.unit_ids.resolve(unit, crate::units::ffi::UnitLookup::Live) as u64,
                    order_unit(w, unit).map_or(0, |u| u.patrol_group_handle()),
                )
            });
            pg::game_insert_at(route, x, y, self.player_id(player), object)
        }
        fn unit_goal_patrol_route(&mut self, unit: u32) -> HostRef {
            href(UhGame(self.owner).unit_goal_patrol_route(unit))
        }
        fn patrol_add_point(&mut self, route: HostRef, x: f32, y: f32, player: HostRef) {
            pg::game_add_point(route.0 as usize as u64, x, y, self.player_id(player))
        }
        fn goal_patrol_add_point(&mut self, goal: &GoalHandle, x: f32, y: f32, player: HostRef) {
            // a goal the host created and nothing consumed yet
            uh::goal_patrol_add_point(
                &mut UhGame(self.owner),
                goal.as_ptr() as usize as u64,
                x,
                y,
                player.0 as usize as u64,
            )
        }
        fn group_spread_around_unit(&mut self, group: HostRef, target: u32, x: i64, y: i64) {
            let target = self.by_id(target);
            crate::units::ag::spread_around_unit(&mut AgGame(self.markers), group.0 as u64, target, x as i32, y as i32)
        }
        fn unit_complex_id(&mut self, unit: u32) -> u32 {
            // `GetComplexUnit()`: `mComplexUnit`
            self.view_of(unit, |u| u.complex_unit().map_or(EE_UNIT_ID_NONE, |c| c.id())).unwrap_or(EE_UNIT_ID_NONE)
        }
        fn path_to_point(&mut self, first: u32, x: f32, y: f32) -> (f32, f32, f32) {
            uh::path_to_point(&mut UhGame(self.owner), first, x, y)
        }
        fn group_reset_paths(&mut self, group: HostRef) {
            go::reset_units_paths(&mut GameGroups, grp(group))
        }
        fn group_keep_citizens(&mut self, group: HostRef) {
            go::keep(&mut GameGroups, grp(group), 2)
        }
        fn wall_plan(&mut self, player: HostRef, technology: i32, start: (f32, f32), end: (f32, f32)) -> Vec<u64> {
            uh::wall_plan(&mut UhGame(self.owner), player.0 as usize as u64, technology, start, end)
        }
        fn wall_build(&mut self, group: HostRef, pieces: &[u64]) {
            crate::units::uu_ffi::build_wall(group.0 as u64, pieces)
        }
        fn group_spread_for_unload(&mut self, group: HostRef, x: i64, y: i64) {
            crate::units::ag::spread_around_tile(&mut AgGame(self.markers), group.0 as u64, x as i32, y as i32, true)
        }
        fn unit_can_unload(&mut self, unit: u32) -> bool {
            self.owner.inspect(|world| crate::units::goal_spec::can_unload_in(world, unit))
        }
        fn choose_transport(&mut self, ids: &[u32], goal: Option<&GoalHandle>) -> Option<u32> {
            let (unit, assignment) = self.owner.inspect(|world| {
                let id = ids.iter().copied().find(|&id| crate::units::goal_spec::can_unload_in(world, id))?;
                let assignment =
                    goal.map(|g| crate::units::goal_spec::transport_assignment(world, g.as_ptr() as usize as u64, id));
                Some((id, assignment))
            })?;
            // SetTransport can release the old transport and re-enter the world.
            if let Some((call, complex)) = assignment {
                call.invoke_in(self.owner, (complex, 0));
            }
            Some(unit)
        }
        fn goal_can_unload(&mut self, goal: &GoalHandle) -> bool {
            // SAFETY: as above
            crate::units::goal_spec::can_unload(goal.as_ptr() as usize as u64)
        }
        fn unload_warning(&mut self, player: HostRef, x: i64, y: i64) {
            self.player_event(player, x, y, 0x7c3b)
        }
        fn technology_unit_class(&mut self, player: HostRef, technology: i32) -> Option<i32> {
            self.owner.inspect(|world| {
                let tree = world.player_by_handle(player.0 as u64)?.objects.mTechnologies?;
                let tech = world.tech();
                let node = tech.tree_get(tree, technology)?;
                Some(tech.node_data(node).map_or(-1, |d| d.fields.mUnitClass))
            })
        }
        fn player_num_capitols(&mut self, player: HostRef) -> i32 {
            self.with_player(player, |p| p.player().saved.mNumCapitols).unwrap_or(0)
        }
        // `c_long` is 32 bits on Windows and 64 elsewhere: the cast is needed there
        #[allow(clippy::unnecessary_cast)]
        fn can_produce(&mut self, player: HostRef, technology: i32) -> bool {
            // CanProduce(technology, 0x20, 1, true, 3, NULL): the player's kind's body (player_kind.rs)
            crate::units::player_kind::can_produce(
                player.0 as usize as u64,
                (technology as i32, 0x20, 1),
                true,
                3,
                None,
            )
        }
        fn can_place_on_tile(&mut self, player: HostRef, unit_type: i32, x: i64, y: i64) -> bool {
            // EECanPlaceOnTile(player, type, x, y, false, true) (uu_ffi.rs)
            crate::units::uu_ffi::ee_units_uu_can_place_unit_on_tile(
                player.0 as usize as u64,
                0,
                unit_type,
                x as i32,
                y as i32,
                0,
                1,
                None,
            ) != 0
        }
        fn free_farms(&mut self, unit: u32, out: &mut Vec<u32>) {
            uh::free_farms(&mut UhGame(self.owner), unit, out)
        }
        fn sort_farms(&mut self, farms: &mut [u32], x: i64, y: i64, greater: bool) {
            uh::sort_farms(&mut UhGame(self.owner), farms, x, y, greater)
        }
        fn unit_add_farm_target(&mut self, unit: u32, target: u32) {
            crate::units::cu_cargo::add_build_target(
                &mut crate::units::cu_body::game::Game::default(),
                self.by_id(unit),
                self.by_id(target),
            )
        }
        fn unit_order_build(&mut self, unit: u32, target: u32) {
            crate::units::cu_cargo::order_repair(
                &mut crate::units::cu_body::game::Game::default(),
                self.by_id(unit),
                self.by_id(target),
            )
        }
        fn unit_start_action(&mut self, unit: u32, action: i32) {
            uh::unit_start_action(&mut UhGame(self.owner), unit, action)
        }
        fn unit_load_farm(&mut self, unit: u32) -> u32 {
            UhGame(self.owner).unit_load_farm(unit)
        }
        fn farm_drop_sites(&mut self, farm: u32, out: &mut Vec<u32>) -> bool {
            uh::farm_drop_sites(&mut UhGame(self.owner), farm, out)
        }
        fn can_take(&mut self, target: u32, unit: u32) -> bool {
            UhGame(self.owner).can_deliver(unit, target, false)
        }
        fn can_drop_carried(&mut self, target: u32, unit: u32) -> bool {
            UhGame(self.owner).can_deliver(unit, target, true)
        }
        fn unit_drop_gathered(&mut self, unit: u32) {
            crate::units::cu_misc::set_gathered_resource(
                &mut crate::units::cu_body::game::Game::default(),
                self.by_id(unit),
                0,
            )
        }
        fn work_farm(&mut self, farm: u32, unit: u32) {
            // `EEWorkFarm(ComplexOf(farm), ComplexOf(unit))` (uu_body.rs)
            // SAFETY: registered units are live
            crate::units::uu_body::work_farm(
                &mut crate::units::uu_body::game::host(),
                self.by_id(farm),
                self.by_id(unit),
            );
        }
        fn unit_set_goal(&mut self, unit: u32, goal: GoalHandle) {
            // the unit's SetGoal(goal, 0, 0) (goals.rs); the unit takes the goal
            let object = self.by_id(unit);
            crate::units::goals::set_goal(
                object,
                goal.as_ptr() as usize as u64,
                false,
                0,
                &mut crate::units::goals::Goals,
            );
        }
        fn group_finish(&mut self, group: HostRef) {
            go::finish(&mut GameGroups, grp(group))
        }
        fn calamity_of(&mut self, player: HostRef, technology: i32) -> Option<(HostRef, i32, bool)> {
            let (class, class_enum, all) =
                uh::calamity_of(&mut UhGame(self.owner), player.0 as usize as u64, technology);
            (class != 0).then_some((href(class), class_enum, all))
        }
        fn calamity_can_cast_at(&mut self, class: HostRef, unit: u32, x: i32, y: i32, target: u32) -> i32 {
            uh::calamity_can_cast_at(&mut UhGame(self.owner), class.0 as usize as u64, unit, x, y, target)
        }
        fn technology_contains(&mut self, player: HostRef, technology: i32, unit_type: i64) -> bool {
            // `mTechnologies->Get(technology)->Contains(unit_type)` (nodes.rs)
            self.owner.inspect(|world| {
                let tech = world.tech();
                world
                    .player_by_handle(player.0 as u64)
                    .and_then(|p| p.objects.mTechnologies)
                    .and_then(|tree| tech.tree_get(tree, technology))
                    .and_then(|node| tech.node_data(node))
                    .is_some_and(|data| data.contains_class(unit_type as i32))
            })
        }
        fn casting_power(&mut self, unit: u32, class: HostRef) -> (i32, i32) {
            use crate::units::rec::UnitKey;
            self.owner.inspect(|world| {
                let power = if unit == u32::MAX {
                    0
                } else {
                    UnitKey::SavedOrLegacy(crate::ids::SavedUnitId::new(unit))
                        .resolve(world)
                        .and_then(|(id, _)| crate::world::UnitView::from_world_id(world, id))
                        .map_or(0, |u| u.complex_fields().mPower)
                };
                let cost = world
                    .shared
                    .environment
                    .calamities
                    .class(crate::tech::calamity_class::ClassKey::Handle(class.0 as usize as u64))
                    .map_or(0, |c| c.cost);
                (power, cost)
            })
        }
        fn unit_player(&mut self, unit: u32) -> HostRef {
            // the unit's mPlayer
            href(self.view_of(unit, |u| u.player().map_or(0, |p| p.handle())).unwrap_or(0))
        }
        fn group_split_calamity_casters(
            &mut self,
            group: HostRef,
            class: HostRef,
            player: HostRef,
            technology: i32,
            target: u32,
        ) {
            let node = uh::ResearchQueries::tech_node(&mut UhGame(self.owner), player.0 as u64, i64::from(technology));
            let target = self.by_id(target);
            crate::units::ag::split_calamity_casters(
                &mut AgGame(self.markers),
                group.0 as u64,
                class.0 as u64,
                node,
                target,
            );
        }
        fn goal_clone(&mut self, goal: &GoalHandle) -> Option<GoalHandle> {
            // SAFETY: a goal the host created and nothing consumed
            goal_from_u64(crate::units::goal_spec::clone(goal.as_ptr() as usize as u64))
        }
        fn group_remove_unit(&mut self, group: HostRef, unit: u32) {
            // `UnitOf(unit)->GetComplexUnit()`
            let complex = self.view_of(unit, |u| u.complex_unit_handle()).unwrap_or(0);
            go::remove_unit(&mut GameGroups, grp(group), complex)
        }
        fn unit_clear_goals(&mut self, unit: u32) {
            crate::units::cu_life::clear_goals(&mut crate::units::cu_body::game::Game::default(), self.by_id(unit), 0)
        }
        fn object_hit_points(&mut self, unit: u32) -> i32 {
            self.view_of(unit, |u| u.unit_fields().mHitPoints).unwrap_or(0)
        }
        fn hostile_to(&mut self, owner: u64, player: u64) -> bool {
            self.owner.inspect(|w| w.unit_players.hostile_to(owner, player))
        }
        fn player_selection(&mut self, player: HostRef) -> HostRef {
            // `static_cast<EEGroup*>(mActiveGroup)` (the group base at offset 0: EEWorldLayout.cpp checks it)
            let g =
                self.with_player(player, |p| p.player().objects.mActiveGroup.cast()).unwrap_or(std::ptr::null_mut());
            HostRef(g)
        }
        fn unit_seen_by(&mut self, unit: u32, player: HostRef) -> bool {
            // `EECombatIsSeenBy(UnitOf(unit), player, true)` (cg_query.rs)
            // SAFETY: a registered unit and a live player
            crate::combat::cg_query::ee_units_cgq_is_seen_by(self.by_id(unit), player.0 as u64, true)
        }
        fn unit_attackable(&mut self, unit: u32, damage_index: i64) -> bool {
            let object = self.by_id(unit);
            if object == 0 {
                return false;
            }
            self.owner.inspect(|world| {
                crate::units::rec::unit_in(world, object).and_then(|u| world.class(u.unit.mUnitClass?)).is_some_and(
                    |c| {
                        !c.fields.mIsFlare
                            && world.unit_classes().damage_factor(c.fields.mFamily as i32, damage_index as i32) > 0.
                    },
                )
            })
        }
        fn rally_targetable(&mut self, unit: u32, seen: bool) -> bool {
            UhGame(self.owner).rally_targetable(unit, seen)
        }
        fn unit_can_attack_class(&mut self, unit: u32, target: u32) -> bool {
            let class = self.view_of(target, |u| u.class().map_or(0, |c| c.handle())).unwrap_or(0);
            crate::units::ag_host::can_attack_class(self.by_id(unit), class)
        }
        fn unit_max_hit_points(&mut self, unit: u32) -> i32 {
            self.view_of(unit, |u| u.stats().map_or(0, |s| s.upgrade().fields.mMaxHitPoints)).unwrap_or(0)
        }
        fn unit_garrison_capacity(&mut self, unit: u32) -> i32 {
            self.view_of(unit, |u| u.class().map_or(0, |c| c.unit_class().fields.mGarrisonCapacity)).unwrap_or(0)
        }
        fn unit_has_tile_node(&mut self, unit: u32) -> bool {
            self.view_of(unit, |u| u.has_tile_node()).unwrap_or(false)
        }
        fn unit_shares_rally_point(&mut self, unit: u32, unit_type: i64) -> bool {
            self.view_of(unit, |u| {
                u.class().is_some_and(|c| {
                    crate::units::cls_answers::shares_rally_point(&c.unit_class().fields, unit_type as u64)
                })
            })
            .unwrap_or(false)
        }
        fn unit_num_goal_queues(&mut self, unit: u32) -> usize {
            // mGoalQueues.size()
            self.view_of(unit, |u| u.goal_queues().len()).unwrap_or(0)
        }
        fn unit_clear_goal_queue(&mut self, unit: u32, queue: i64) {
            // (the queue an `unsigned long`)
            crate::units::cu_misc::clear_goal_queue(
                &mut crate::units::cu_body::game::Game::default(),
                self.by_id(unit),
                queue as u32 as i64,
            )
        }
        fn unit_clear_all_goal_queues(&mut self, unit: u32) {
            crate::units::cu_small::clear_all_goal_queues(
                &mut crate::units::cu_body::game::Game::default(),
                self.by_id(unit),
            );
        }
        fn unit_queue_goal(&mut self, unit: u32, goal: GoalHandle, queue: i64) {
            // SAFETY: the unit takes the goal the host created
            crate::units::ag_host::queue_goal(self.by_id(unit), goal.as_ptr() as usize as u64, queue as i32)
        }
        fn unit_queue_timer(&mut self, unit: u32, queue: i64, ms: i64) {
            // the queue's ResetTimer, then AddTime((unsigned long)ms) (goals.rs)
            crate::units::goals::change_timer(
                self.by_id(unit),
                queue as usize,
                crate::units::goals::TimerUpdate::Restart { delay: ms as i32 },
            );
        }
        fn unit_goal_clone(&mut self, unit: u32) -> Option<GoalHandle> {
            // mGoalState->Clone()
            let goal = self.view_of(unit, |u| u.goal_handle()).unwrap_or(0);
            if goal == 0 {
                return None;
            }
            // SAFETY: the unit's live goal
            goal_from_u64(crate::units::goal_spec::clone(goal))
        }
        fn garrison_rally_load(&mut self, garrison: u32) -> Option<GoalHandle> {
            goal_from_u64(uh::garrison_rally_load(&mut UhGame(self.owner), garrison))
        }
        fn object_record(&mut self, unit: u32) -> Option<EeUnitRecord> {
            // a unit the store does not hold, read on the object (rally.rs `selected`): the fields
            // EEMClearAirportCommands and EEMStopActiveGroup read
            self.view_of(unit, |u| {
                let class = u.class();
                let (x, y) = u.tile_xy();
                EeUnitRecord {
                    id: unit,
                    hit_points: u.hit_points(),
                    category: class.map_or(-1, |c| c.category() as i64),
                    unit_type: class.map_or(-1, |c| c.unit_type() as i64),
                    command: if u.is_complex() { i64::from(u.command_type()) } else { 0 },
                    tile_x: x,
                    tile_y: y,
                    goal_kind: -1,
                    domains: class.map_or(0, |c| c.domains()),
                    land_building: u8::from(class.is_some_and(|c| c.land_building())),
                    ..EeUnitRecord::default()
                }
            })
        }
        fn unit_air_traffic_type(&mut self, unit: u32) -> i32 {
            self.view_of(unit, |u| u.class().map_or(0, |c| c.unit_class().fields.mAirTrafficType)).unwrap_or(0)
        }
        fn unit_queue_clear(&mut self, unit: u32, queue: i64) {
            crate::units::goals::clear_queue(self.by_id(unit), queue as usize);
        }
        fn unit_clear_air_traffic(&mut self, unit: u32) {
            use crate::units::host_fwd::p;
            let object = self.by_id(unit);
            let atc = self.owner.inspect(|world| {
                let target = crate::units::unit_queries::UnitQueries { unit: object, class: 0 }.resolve(world);
                let idx = target
                    .unit()?
                    .unit
                    .mUnitClass
                    .and_then(|id| target.world.class(id))
                    .map_or(0, |class| class.fields.mAirTrafficType as usize - 1);
                target.owner()?.objects.mAirTraffic[idx]
            });
            if let Some(atc) = atc {
                crate::units::atc::host_clear_airport_queue(atc, p(object), 0);
            }
        }
        fn unit_refresh_goals(&mut self, unit: u32) {
            // RefreshGoals, then RefreshActiveGoal (goals.rs)
            let object = self.by_id(unit);
            crate::units::goals::refresh_both(object);
        }
        fn unit_clear_build_targets(&mut self, unit: u32) {
            crate::units::cu_world::clear_build_targets(
                &mut crate::units::cu_body::game::Game::default(),
                self.by_id(unit),
            )
        }
        fn unit_action_changed(&mut self, unit: u32) {
            let (complex, class) = self.owner.inspect(|world| {
                let complex = world.unit_ids.resolve(unit, crate::units::ffi::UnitLookup::Live) as u64;
                let class = crate::units::rec::unit_in(world, complex)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .map_or(0, crate::world::UnitClass::as_handle);
                (complex, class)
            });
            crate::units::uck_kinds::game::action_for_owner(self.owner, class, complex);
        }
        fn unit_halt(&mut self, unit: u32) {
            crate::units::cu_misc::halt(&mut crate::units::cu_body::game::Game::default(), self.by_id(unit))
        }
        fn unit_load_traits(&mut self, unit: u32) -> u8 {
            uh::unit_load_traits(&mut UhGame(self.owner), unit)
        }
        fn unit_load_goal(&mut self, unit: u32, kind: u8) -> HostRef {
            href(uh::unit_load_goal(&mut UhGame(self.owner), unit, kind))
        }
        fn load_goal_add_units(&mut self, goal: HostRef, units: &[u32]) {
            uh::load_goal_add_units(&mut UhGame(self.owner), goal.0 as usize as u64, units)
        }
        fn load_goal_new(&mut self, kind: u8, carrier: u32, units: &[u32], flag: bool) -> HostRef {
            href(uh::load_goal_new(&mut UhGame(self.owner), kind, carrier, units, flag))
        }
        fn load_goal_fields(&mut self, goal: HostRef) -> (bool, i32, i32) {
            uh::load_goal_fields(&mut UhGame(self.owner), goal.0 as usize as u64)
        }
        fn load_goal_clone(&mut self, goal: HostRef) -> Option<GoalHandle> {
            // SAFETY: a live load goal the unit's queue holds
            goal_from_u64(crate::units::goal_spec::clone(goal.0 as usize as u64))
        }
        fn unit_take_load_goal(&mut self, unit: u32, goal: HostRef) {
            let object = self.by_id(unit);
            crate::units::goals::set_goal(object, goal.0 as usize as u64, false, 0, &mut crate::units::goals::Goals);
        }
        fn player_event(&mut self, player: HostRef, x: i64, y: i64, code: i32) {
            use crate::units::host_fwd::{add_event, NO_SOURCE};
            add_event(player.0 as u64, x as i32, y as i32, NO_SOURCE, 2, code);
        }
        fn group_add_unit(&mut self, group: HostRef, unit: u32) {
            let complex = self.by_id(unit);
            go::add_member(&mut GameGroups, grp(group), complex, true)
        }
        fn transport_filter(&mut self, transport: u32, units: &mut Vec<u32>, rejected: &mut Vec<u32>) {
            // the kept ids in place, the rejected as the first `gone` of a zeroed buffer as long as the units
            let (kept, out) = uh::transport_filter(&mut UhGame(self.owner), transport, units);
            let gone = units.len() - kept.len().min(units.len());
            let mut buffer = vec![0u32; units.len()];
            for (slot, id) in buffer.iter_mut().zip(out) {
                *slot = id;
            }
            units.truncate(kept.len());
            let n = units.len();
            units.copy_from_slice(&kept[..n]);
            rejected.extend_from_slice(&buffer[..gone]);
        }
        fn research_node(&mut self, player: HostRef, technology: i32) -> Option<crate::units::research::ResearchNode> {
            let (bits, kind) = uh::research_node(&mut UhGame(self.owner), player.0 as usize as u64, technology);
            (bits & EE_UNITS_RESEARCH_FOUND != 0).then_some(crate::units::research::ResearchNode {
                kind,
                hero: bits & EE_UNITS_RESEARCH_HERO != 0,
                bundeswehr: bits & EE_UNITS_RESEARCH_BUNDESWEHR != 0,
                makes_unit: bits & EE_UNITS_RESEARCH_MAKES_UNIT != 0,
                epoch: bits & EE_UNITS_RESEARCH_EPOCH != 0,
            })
        }
        fn scenario_game(&mut self, player: HostRef) -> bool {
            crate::units::player::scenario_for_player(player.0 as usize as u64)
        }
        fn unit_shares_research(&mut self, unit: u32, unit_type: i64) -> bool {
            self.view_of(unit, |u| {
                u.class().is_some_and(|c| crate::units::cls_answers::shares_research(&c.unit_class().fields, unit_type))
            })
            .unwrap_or(false)
        }
        fn unit_research_state(&mut self, unit: u32) -> (usize, i32, bool) {
            // GetBuildQueueSize(), mCurrentResearch, mIsDisabled
            self.view_of(unit, |u| {
                (u.build_queue_len(), u.complex_fields().mCurrentResearch, u.complex_fields().mIsDisabled)
            })
            .unwrap_or((0, 0, false))
        }
        fn unit_queue_research(&mut self, unit: u32, technology: i32, front: bool) {
            let (handle, owner) = self.owner.inspect(|world| {
                (
                    world.unit_ids.resolve(unit, crate::units::ffi::UnitLookup::Live) as u64,
                    world.shared.recording.clone(),
                )
            });
            if let Some(record) = crate::units::cu_more::queue_research(
                &mut crate::units::cu_body::game::Game::default(),
                handle,
                technology,
                front,
                owner.active().then_some(owner),
            ) {
                record.commit();
            }
        }
        fn player_hack_class(&mut self, player: HostRef) -> i32 {
            self.with_player(player, |p| p.player().fields.mHackUnitClass as i32).unwrap_or(0)
        }
        fn unit_class_info(&mut self, unit_type: i32) -> Option<(u32, bool)> {
            self.owner.inspect(|w| {
                let class = w.unit_classes().at(usize::try_from(unit_type).ok()?)?;
                Some((class.fields.mCategory, class.fields.mIsLandBuildingClass))
            })
        }
        fn building_origin(&mut self, player_id: i64, unit_type: i32, center: [f32; 2]) -> Option<[i64; 2]> {
            self.owner.inspect(|world| {
                crate::units::host_fwd::placement_upgrade(
                    world,
                    player_id,
                    crate::units::host_fwd::Placement::Origin(unit_type, center),
                )
                .origin
            })
        }
        fn hack_create_unit(&mut self, unit_type: i32, x: f32, y: f32, player_id: i64) {
            uh::hack_create_unit(&mut UhGame(self.owner), unit_type, x, y, player_id)
        }
    }

    impl<C: FnMut(crate::units::uu_body::UnitAction)> ConstructionHost for GameHost<C, &dyn GameWorld> {
        fn make_building(&mut self, player: HostRef, unit_type: i32, x: i64, y: i64) -> u32 {
            let building = crate::units::uu_body::game::place(
                self.owner,
                player.0 as usize as u64,
                unit_type,
                [x as i32, y as i32],
                &mut self.commands,
            );
            uh::building_id(&mut UhGame(self.owner), building)
        }

        fn hack_create_building(&mut self, unit_type: i32, x: i64, y: i64, player_id: i64) {
            uh::hack_create_building(&mut UhGame(self.owner), unit_type, x, y, player_id, |unit| {
                let complex = self.owner.inspect(|w| {
                    crate::units::rec::UnitKey::ComplexOf(unit).resolve(w).map_or(0, |(_, u)| u.as_handle())
                });
                crate::units::cu_body::game::set_built_with_input(complex, true, false, true, |unit_id| {
                    self.replant(unit_id);
                });
            })
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn construction_routes_replants_to_the_active_sender() {
        use crate::units::uu_body::UnitAction;
        let mut sent = Vec::new();
        let mut first = GameHost::orders((), |action| sent.push(action), |_| unreachable!());
        let mut other = Vec::new();
        let mut second = GameHost::orders((), |action| other.push(action), |_| unreachable!());
        first.replant(17);
        second.replant(9);
        first.replant(42);
        assert!(matches!(other[..], [UnitAction::Replant { unit_id: 9 }]));
        assert!(matches!(sent[..], [UnitAction::Replant { unit_id: 17 }, UnitAction::Replant { unit_id: 42 }]));
    }

    /// A host call as the mock saw it (goals by kind)
    #[derive(Debug, PartialEq)]
    pub(crate) enum Call {
        NewGroup(HostRef, HostRef),
        Fill(HostRef, HostRef, i32, i32),
        Release(HostRef),
        Pending(HostRef, HostRef),
        KeepMobile(HostRef),
        ClearGoal(HostRef),
        GoalNew(u32, u8),
        SetGoal(HostRef, u8, bool),
        SetAction(HostRef, i32),
        Plan(HostRef),
        Random(i32, i32),
        Acknowledge(HostRef, HostRef, i32),
        MapHeight(u32, u32),
        KeepGround(HostRef),
        Send(HostRef, u32, HostRef, i32, i32),
        AcknowledgeUnit(HostRef, u32),
        TownPoint(u32),
        AddUnitTile(u32, u32, HostRef),
        Route(u32),
        ObjectType(u32),
        Queued(HostRef, bool),
        SpreadResource(HostRef, u32),
        SpreadTile(HostRef, i64, i64),
        AddBuildTarget(u32, u32),
        OrderRepair(u32, u32),
        AddMember(HostRef, u32),
        KeepNonCitizens(HostRef),
        LonePatrol(HostRef, u32, u32),
        InsertPoint(u32, u32, u32, HostRef),
        GoalRoute(u32),
        AddPoint(HostRef, u32, u32, HostRef),
        GoalAddPoint(u8, u32, u32, HostRef),
        SpreadUnit(HostRef, u32, i64, i64),
        ComplexOf(u32),
        PathPoint(u32, u32, u32),
        ResetPaths(HostRef),
        KeepCitizens(HostRef),
        /// player, technology, the points' bits
        WallPlan(HostRef, i32, [u32; 4]),
        WallBuild(HostRef, Vec<u64>),
        SpreadUnload(HostRef, i64, i64),
        CanUnload(u32),
        SetTransport(u8, u32),
        CanUnloadThere(u8),
        UnloadWarning(HostRef, i64, i64),
        /// a location goal's facing and group movement flag
        Location(u32, u8, u8),
        TechClass(i32),
        Capitols,
        CanProduce(i32),
        CanPlace(i32, i64, i64),
        MakeBuilding(i32, i64, i64),
        FreeFarms(u32),
        SortFarms(Vec<u32>, i64, i64, bool),
        AddFarm(u32, u32),
        OrderBuild(u32, u32),
        StartAction(u32, i32),
        LoadFarm(u32),
        DropSites(u32),
        CanTake(u32, u32),
        DropGathered(u32),
        WorkFarm(u32, u32),
        UnitSetGoal(u32, u8),
        Finish(HostRef),
        CalamityOf(i32),
        CanCast(u32, i32, i32, u32),
        Contains(i64),
        Power(u32),
        Cost,
        UnitPlayer(u32),
        Split(HostRef, i32, u32),
        Clone(u8),
        RemoveUnit(HostRef, u32),
        ClearGoals(u32),
        ObjectHitPoints(u32),
        /// a cast goal's integers
        Ints([i64; 3]),
        /// a goal's arguments: (ctor, unit a, unit b, the point's bits, flag a, object)
        Spec(u32, u32, u32, [u32; 3], u8, usize),
        PlayerSelection(HostRef),
        SeenBy(u32, HostRef),
        GhostSeen(u32),
        Attackable(u32, i64),
        Targetable(u32),
        CanAttackClass(u32, u32),
        MaxHitPoints(u32),
        GarrisonCapacity(u32),
        TileNode(u32),
        SharesRally(u32, i64),
        NumQueues(u32),
        ClearQueue(u32, i64),
        ClearAllQueues(u32),
        /// unit, the goal's kind, the queue
        QueueGoal(u32, u8, i64),
        QueueTimer(u32, i64, i64),
        GoalStateClone(u32),
        GarrisonLoad(u32),
        ObjectRecord(u32),
        QueueClear(u32, i64),
        ClearAirTraffic(u32),
        RefreshGoals(u32),
        ClearBuildTargets(u32),
        ActionChanged(u32),
        Halt(u32),
        /// the load orders' calls (goals by address)
        LoadGoal(u32, u8),
        AddLoadUnits(usize, Vec<u32>),
        NewLoad(u8, u32, Vec<u32>, bool),
        TakeLoadGoal(u32, usize),
        Event(HostRef, i64, i64, i32),
        AddUnit(HostRef, u32),
        Filter(u32, Vec<u32>),
        QueueResearch(u32, i32, bool),
        /// the cheat's unit (type, the point's bits, player id) and building (type, corner, player id)
        HackUnit(i32, u32, u32, i64),
        HackBuilding(i32, i64, i64, i64),
    }

    /// A host over plain values: groups as id lists (new ones at 0x1001, 0x1002, ...), goals as boxed kinds; Fill
    /// gives a group `fills[slot]`, KeepMobileUnits keeps the ids in `mobile`, the draws come from `draws` (else the
    /// low bound). Every call is logged.
    #[derive(Default)]
    pub(crate) struct MockHost {
        pub groups: BTreeMap<usize, Vec<u32>>,
        pub live: usize,
        pub calls: Vec<Call>,
        pub fills: BTreeMap<i32, Vec<u32>>,
        pub mobile: Vec<u32>,
        pub draws: Vec<i32>,
        /// the store as the mock's body reads it
        pub units: BTreeMap<u32, EeUnitRecord>,
        /// KeepGroundAttackers keeps these; the map's height; the town's patrol point; the units' routes
        pub ground: Vec<u32>,
        pub height: f32,
        pub town_point: Option<u32>,
        pub routes: BTreeMap<u32, usize>,
        pub object_types: BTreeMap<u32, u32>,
        /// KeepNonCitizens keeps these; the units' patrol goals' routes
        pub non_citizens: Vec<u32>,
        pub goal_routes: BTreeMap<u32, usize>,
        /// the units' complex units (absent: the unit itself)
        pub complex_of: BTreeMap<u32, u32>,
        /// Path To's point as the host adjusts it (x, y, z; None: unchanged, height 0)
        pub path_point: Option<(f32, f32, f32)>,
        /// KeepCitizens keeps these; the wall's pieces (EEPlanWall's count)
        pub citizens: Vec<u32>,
        pub wall_pieces: Vec<u64>,
        /// the units that carry cargo; whether an unload goal can unload at its destination
        pub cargo: Vec<u32>,
        pub unload_there: bool,
        /// log the goals' arguments too (Call::Spec)
        pub specs: bool,
        pub made: usize,
        /// the technologies' unit classes; the capitols; CanProduce's and EECanPlaceOnTile's answers; the new building
        pub tech_classes: BTreeMap<i32, i32>,
        pub capitols: i32,
        pub produce: bool,
        pub place: bool,
        pub building: u32,
        /// the free farms; the units that leave their group when given a build target or a build order
        pub free: Vec<u32>,
        pub leave_on_order: Vec<u32>,
        /// the units' load goals' farms; the farms' drop sites (absent: none); the units the target can take from
        pub load_farms: BTreeMap<u32, u32>,
        pub drop_sites: BTreeMap<u32, Vec<u32>>,
        pub takes: Vec<u32>,
        /// the calamity (class, enum, cast by all); CanCastAt's answers by unit (absent: 1); the unit types the node
        /// contains; the units' power; the class's cost; hit points read on the objects
        pub calamity: Option<(usize, i32, bool)>,
        pub cast_at: BTreeMap<u32, i32>,
        pub contains: Vec<i64>,
        pub power: BTreeMap<u32, i32>,
        pub cost: i32,
        pub object_hp: BTreeMap<u32, i32>,
        /// the players' diplomacy tables by object; the players' selections (by object)
        pub players: BTreeMap<u64, PlayerRecord>,
        pub selections: BTreeMap<usize, usize>,
        /// the units seen, with a seen doppelganger, attackable (and attackable by a class), targetable classes
        pub seen: Vec<u32>,
        pub ghosts: Vec<u32>,
        pub attackable: Vec<u32>,
        pub targetable: Vec<u32>,
        /// the maximum hit points; the garrison capacities; the units without a tile node; the units that share a
        /// rally point; the goal queue counts (absent: 2); whether a garrison's load goal is valid
        pub max_hp: BTreeMap<u32, i32>,
        pub garrison_capacity: BTreeMap<u32, i32>,
        pub off_tiles: Vec<u32>,
        pub shares_rally: Vec<u32>,
        pub num_queues: BTreeMap<u32, usize>,
        pub garrison_valid: bool,
        /// the units read on the objects (absent from the store); the classes' air traffic types
        pub objects: BTreeMap<u32, EeUnitRecord>,
        pub air_traffic: BTreeMap<u32, i32>,
        /// the load orders: the units' class flags; the carriers' load goals (by address); the load goals' fields by
        /// address (new ones at 0x9001, ...: `new_load` gives their fields); the units a transport rejects
        pub load_traits: BTreeMap<u32, u8>,
        pub load_goals: BTreeMap<u32, usize>,
        pub load_fields: BTreeMap<usize, (bool, i32, i32)>,
        pub new_load: (bool, i32, i32),
        pub unloadable: Vec<u32>,
        /// the research order: the technologies' nodes; the buildings' (queue, research, disabled) (absent: (0,
        /// kTechNone, false)); the units sharing the research; a scenario game
        pub research_nodes: BTreeMap<i32, crate::units::research::ResearchNode>,
        pub research_states: BTreeMap<u32, (usize, i32, bool)>,
        pub shares_research: Vec<u32>,
        pub scenario: bool,
        /// the cheat: the class table's size, its classes (category, land building), the sender's cheat class, the
        /// classes' scale, the map's size (tiles 0..size on both axes)
        pub class_count: usize,
        pub classes: BTreeMap<i32, (u32, bool)>,
        pub hack_class: i32,
        pub scale: f32,
        pub map_size: i64,
    }

    impl Host for MockHost {
        type Draw = ();
        fn unit(&mut self, id: u32) -> Option<EeUnitRecord> {
            self.units.get(&id).copied()
        }
        fn group_ids(&mut self, group: HostRef, out: &mut Vec<u32>) {
            out.clear();
            out.extend(self.groups.get(&(group.0 as usize)).into_iter().flatten());
        }
        fn goal_new(&mut self, spec: &EeGoalSpec) -> Option<GoalHandle> {
            let trace = crate::units::dry::goal_trace(*spec);
            self.calls.push(Call::GoalNew(trace.tag, trace.first as u8));
            if self.specs {
                self.calls.push(Call::Spec(
                    trace.tag,
                    trace.units[0],
                    trace.units[1],
                    trace.point.map(f32::to_bits),
                    trace.first as u8,
                    trace.route.0 as usize,
                ));
                match *spec {
                    EeGoalSpec::Location { facing, rotating, group_movement, .. } => {
                        self.calls.push(Call::Location(facing.to_bits(), rotating as u8, group_movement as u8))
                    }
                    EeGoalSpec::Cast { tile: [x, y], technology, .. } => {
                        self.calls.push(Call::Ints([x, y, technology].map(i64::from)))
                    }
                    _ => {}
                }
            }
            let kind = trace.kind;
            self.live += 1;
            GoalHandle::from_ptr(std::ptr::without_provenance_mut(usize::from(kind) + 1))
        }
        fn goal_kind(&mut self, goal: &GoalHandle) -> u8 {
            ((goal.as_ptr() as usize) - 1) as u8
        }
        fn goal_release(&mut self, _goal: GoalHandle) {
            self.live -= 1;
        }
        fn active_group_new(&mut self, player: HostRef) -> HostRef {
            self.made += 1;
            let group = HostRef((0x1000 + self.made) as *mut c_void);
            self.groups.insert(group.0 as usize, Vec::new());
            self.calls.push(Call::NewGroup(player, group));
            group
        }
        fn group_fill(&mut self, group: HostRef, selection: HostRef, sort: i32, slot: i32) {
            let ids = self.fills.get(&slot).cloned().unwrap_or_default();
            self.groups.insert(group.0 as usize, ids);
            self.calls.push(Call::Fill(group, selection, sort, slot));
        }
        fn group_release(&mut self, group: HostRef) {
            self.groups.remove(&(group.0 as usize));
            self.calls.push(Call::Release(group));
        }
        fn pending_push(&mut self, player: HostRef, group: HostRef) {
            self.calls.push(Call::Pending(player, group));
        }
        fn group_keep_mobile(&mut self, group: HostRef) {
            let mobile = self.mobile.clone();
            if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                ids.retain(|id| mobile.contains(id));
            }
            self.calls.push(Call::KeepMobile(group));
        }
        fn group_clear_goal(&mut self, group: HostRef) {
            self.calls.push(Call::ClearGoal(group));
        }
        fn group_set_goal(&mut self, group: HostRef, goal: GoalHandle, queued: bool) {
            let kind = self.goal_kind(&goal);
            self.goal_release(goal);
            self.calls.push(Call::SetGoal(group, kind, queued));
        }
        fn group_set_action(&mut self, group: HostRef, action: i32) {
            self.calls.push(Call::SetAction(group, action));
        }
        fn group_plan(&mut self, group: HostRef) {
            self.calls.push(Call::Plan(group));
        }
        fn random(&mut self, _: Self::Draw, low: i32, high: i32) -> i32 {
            self.calls.push(Call::Random(low, high));
            if self.draws.is_empty() {
                low
            } else {
                self.draws.remove(0)
            }
        }
        fn play_acknowledgement(&mut self, player: HostRef, group: HostRef, index: i32) {
            self.calls.push(Call::Acknowledge(player, group, index));
        }
        fn map_height(&mut self, x: f32, y: f32) -> f32 {
            self.calls.push(Call::MapHeight(x.to_bits(), y.to_bits()));
            self.height
        }
        fn group_keep_ground_attackers(&mut self, group: HostRef) {
            let ground = self.ground.clone();
            if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                ids.retain(|id| ground.contains(id));
            }
            self.calls.push(Call::KeepGround(group));
        }
        fn send_group_command(&mut self, group: HostRef, target: u32, player: HostRef, command: i32, queue: i32) {
            self.calls.push(Call::Send(group, target, player, command, queue));
        }
        fn acknowledge_unit(&mut self, player: HostRef, unit: u32) {
            self.calls.push(Call::AcknowledgeUnit(player, unit));
        }
        fn town_patrol_point(&mut self, unit: u32) -> Option<u32> {
            self.calls.push(Call::TownPoint(unit));
            self.town_point
        }
        fn patrol_add_unit_tile(&mut self, unit: u32, target: u32, player: HostRef) {
            self.calls.push(Call::AddUnitTile(unit, target, player));
        }
        fn unit_patrol_group(&mut self, unit: u32) -> HostRef {
            self.calls.push(Call::Route(unit));
            HostRef(self.routes.get(&unit).copied().unwrap_or(0) as *mut c_void)
        }
        fn command_unit_type(&mut self, unit: u32) -> i64 {
            if let Some(record) = self.unit(unit) {
                return record.unit_type;
            }
            self.calls.push(Call::ObjectType(unit));
            self.object_types.get(&unit).map_or(-1, |&kind| i64::from(kind))
        }
        fn check_members(&self, ids: &mut Vec<u32>, filter: crate::units::group::MemberFilter) -> u32 {
            // The dry fixture models commandable non-citizens able to attack ground.
            let object = !matches!(filter, crate::units::group::MemberFilter::Citizens);
            filter.retain(ids, |id| (self.units.get(&id).copied(), object))
        }
        fn group_set_queued(&mut self, group: HostRef, queued: bool) {
            self.calls.push(Call::Queued(group, queued));
        }
        fn group_spread_around_resource(&mut self, group: HostRef, target: u32) {
            // the spread keeps the ids in `mobile` when it is set (a unit that cannot reach the resource leaves)
            if !self.mobile.is_empty() {
                let mobile = self.mobile.clone();
                if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                    ids.retain(|id| mobile.contains(id));
                }
            }
            self.calls.push(Call::SpreadResource(group, target));
        }
        fn group_spread_around_tile(&mut self, group: HostRef, x: i64, y: i64) {
            self.calls.push(Call::SpreadTile(group, x, y));
        }
        fn unit_add_build_target(&mut self, unit: u32, target: u32) {
            self.calls.push(Call::AddBuildTarget(unit, target));
            self.leave(unit);
        }
        fn unit_order_repair(&mut self, unit: u32, target: u32) {
            self.calls.push(Call::OrderRepair(unit, target));
        }
        fn group_add_member(&mut self, group: HostRef, unit: u32) {
            self.calls.push(Call::AddMember(group, unit));
        }
        fn group_keep_non_citizens(&mut self, group: HostRef) {
            let keep = self.non_citizens.clone();
            if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                ids.retain(|id| keep.contains(id));
            }
            self.calls.push(Call::KeepNonCitizens(group));
        }
        fn patrol_new_lone(&mut self, player: HostRef, x: f32, y: f32) {
            self.calls.push(Call::LonePatrol(player, x.to_bits(), y.to_bits()));
        }
        fn patrol_insert_point_at(&mut self, unit: u32, x: f32, y: f32, player: HostRef) {
            self.calls.push(Call::InsertPoint(unit, x.to_bits(), y.to_bits(), player));
        }
        fn unit_goal_patrol_route(&mut self, unit: u32) -> HostRef {
            self.calls.push(Call::GoalRoute(unit));
            HostRef(self.goal_routes.get(&unit).copied().unwrap_or(0) as *mut c_void)
        }
        fn patrol_add_point(&mut self, route: HostRef, x: f32, y: f32, player: HostRef) {
            self.calls.push(Call::AddPoint(route, x.to_bits(), y.to_bits(), player));
        }
        fn goal_patrol_add_point(&mut self, goal: &GoalHandle, x: f32, y: f32, player: HostRef) {
            let kind = self.goal_kind(goal);
            self.calls.push(Call::GoalAddPoint(kind, x.to_bits(), y.to_bits(), player));
        }
        fn group_spread_around_unit(&mut self, group: HostRef, target: u32, x: i64, y: i64) {
            // the spread keeps the ids in `mobile` when it is set
            if !self.mobile.is_empty() {
                let mobile = self.mobile.clone();
                if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                    ids.retain(|id| mobile.contains(id));
                }
            }
            self.calls.push(Call::SpreadUnit(group, target, x, y));
        }
        fn unit_complex_id(&mut self, unit: u32) -> u32 {
            self.calls.push(Call::ComplexOf(unit));
            self.complex_of.get(&unit).copied().unwrap_or(unit)
        }
        fn path_to_point(&mut self, first: u32, x: f32, y: f32) -> (f32, f32, f32) {
            self.calls.push(Call::PathPoint(first, x.to_bits(), y.to_bits()));
            self.path_point.unwrap_or((x, y, 0.0))
        }
        fn group_reset_paths(&mut self, group: HostRef) {
            self.calls.push(Call::ResetPaths(group));
        }
        fn group_keep_citizens(&mut self, group: HostRef) {
            let keep = self.citizens.clone();
            if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                ids.retain(|id| keep.contains(id));
            }
            self.calls.push(Call::KeepCitizens(group));
        }
        fn wall_plan(&mut self, player: HostRef, technology: i32, start: (f32, f32), end: (f32, f32)) -> Vec<u64> {
            let bits = [start.0.to_bits(), start.1.to_bits(), end.0.to_bits(), end.1.to_bits()];
            self.calls.push(Call::WallPlan(player, technology, bits));
            std::mem::take(&mut self.wall_pieces)
        }
        fn wall_build(&mut self, group: HostRef, pieces: &[u64]) {
            self.calls.push(Call::WallBuild(group, pieces.to_vec()));
        }
        fn group_spread_for_unload(&mut self, group: HostRef, x: i64, y: i64) {
            self.calls.push(Call::SpreadUnload(group, x, y));
        }
        fn unit_can_unload(&mut self, unit: u32) -> bool {
            self.calls.push(Call::CanUnload(unit));
            self.cargo.contains(&unit)
        }
        fn choose_transport(&mut self, ids: &[u32], goal: Option<&GoalHandle>) -> Option<u32> {
            let unit = ids.iter().copied().find(|&id| self.unit_can_unload(id))?;
            if let Some(goal) = goal {
                let kind = self.goal_kind(goal);
                self.calls.push(Call::SetTransport(kind, unit));
            }
            Some(unit)
        }
        fn goal_can_unload(&mut self, goal: &GoalHandle) -> bool {
            let kind = self.goal_kind(goal);
            self.calls.push(Call::CanUnloadThere(kind));
            self.unload_there
        }
        fn unload_warning(&mut self, player: HostRef, x: i64, y: i64) {
            self.calls.push(Call::UnloadWarning(player, x, y));
        }
        fn technology_unit_class(&mut self, _player: HostRef, technology: i32) -> Option<i32> {
            self.calls.push(Call::TechClass(technology));
            self.tech_classes.get(&technology).copied()
        }
        fn player_num_capitols(&mut self, _player: HostRef) -> i32 {
            self.calls.push(Call::Capitols);
            self.capitols
        }
        fn can_produce(&mut self, _player: HostRef, technology: i32) -> bool {
            self.calls.push(Call::CanProduce(technology));
            self.produce
        }
        fn can_place_on_tile(&mut self, _player: HostRef, unit_type: i32, x: i64, y: i64) -> bool {
            self.calls.push(Call::CanPlace(unit_type, x, y));
            self.place
        }
        fn free_farms(&mut self, unit: u32, out: &mut Vec<u32>) {
            self.calls.push(Call::FreeFarms(unit));
            out.clear();
            out.extend(&self.free);
        }
        fn sort_farms(&mut self, farms: &mut [u32], x: i64, y: i64, greater: bool) {
            self.calls.push(Call::SortFarms(farms.to_vec(), x, y, greater));
            if greater {
                farms.sort_by(|a, b| b.cmp(a));
            } else {
                farms.sort();
            }
        }
        fn unit_add_farm_target(&mut self, unit: u32, target: u32) {
            self.calls.push(Call::AddFarm(unit, target));
        }
        fn unit_order_build(&mut self, unit: u32, target: u32) {
            self.calls.push(Call::OrderBuild(unit, target));
            self.leave(unit);
        }
        fn unit_start_action(&mut self, unit: u32, action: i32) {
            self.calls.push(Call::StartAction(unit, action));
        }
        fn unit_load_farm(&mut self, unit: u32) -> u32 {
            self.calls.push(Call::LoadFarm(unit));
            self.load_farms.get(&unit).copied().unwrap_or(EE_UNIT_ID_NONE)
        }
        fn farm_drop_sites(&mut self, farm: u32, out: &mut Vec<u32>) -> bool {
            self.calls.push(Call::DropSites(farm));
            out.clear();
            out.extend(self.drop_sites.get(&farm).into_iter().flatten());
            !out.is_empty()
        }
        fn can_take(&mut self, target: u32, unit: u32) -> bool {
            self.calls.push(Call::CanTake(target, unit));
            self.takes.contains(&unit)
        }
        fn unit_drop_gathered(&mut self, unit: u32) {
            self.calls.push(Call::DropGathered(unit));
        }
        fn work_farm(&mut self, farm: u32, unit: u32) {
            self.calls.push(Call::WorkFarm(farm, unit));
        }
        fn unit_set_goal(&mut self, unit: u32, goal: GoalHandle) {
            let kind = self.goal_kind(&goal);
            self.goal_release(goal);
            self.calls.push(Call::UnitSetGoal(unit, kind));
        }
        fn group_finish(&mut self, group: HostRef) {
            self.calls.push(Call::Finish(group));
        }
        fn calamity_of(&mut self, _player: HostRef, technology: i32) -> Option<(HostRef, i32, bool)> {
            self.calls.push(Call::CalamityOf(technology));
            self.calamity.map(|(class, class_enum, all)| (HostRef(class as *mut c_void), class_enum, all))
        }
        fn calamity_can_cast_at(&mut self, _class: HostRef, unit: u32, x: i32, y: i32, target: u32) -> i32 {
            self.calls.push(Call::CanCast(unit, x, y, target));
            self.cast_at.get(&unit).copied().unwrap_or(1)
        }
        fn technology_contains(&mut self, _player: HostRef, _technology: i32, unit_type: i64) -> bool {
            self.calls.push(Call::Contains(unit_type));
            self.contains.contains(&unit_type)
        }
        fn casting_power(&mut self, unit: u32, _class: HostRef) -> (i32, i32) {
            self.calls.push(Call::Power(unit));
            self.calls.push(Call::Cost);
            (self.power.get(&unit).copied().unwrap_or(0), self.cost)
        }
        fn unit_player(&mut self, unit: u32) -> HostRef {
            self.calls.push(Call::UnitPlayer(unit));
            HostRef(0x9000 as *mut c_void)
        }
        fn group_split_calamity_casters(
            &mut self,
            group: HostRef,
            _class: HostRef,
            _player: HostRef,
            technology: i32,
            target: u32,
        ) {
            // the split keeps the ids in `mobile` when it is set
            if !self.mobile.is_empty() {
                let mobile = self.mobile.clone();
                if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                    ids.retain(|id| mobile.contains(id));
                }
            }
            self.calls.push(Call::Split(group, technology, target));
        }
        fn goal_clone(&mut self, goal: &GoalHandle) -> Option<GoalHandle> {
            let kind = self.goal_kind(goal);
            self.calls.push(Call::Clone(kind));
            self.live += 1;
            GoalHandle::from_ptr(std::ptr::without_provenance_mut(usize::from(kind) + 1))
        }
        fn group_remove_unit(&mut self, group: HostRef, unit: u32) {
            if let Some(ids) = self.groups.get_mut(&(group.0 as usize)) {
                if let Some(at) = ids.iter().position(|&id| id == unit) {
                    ids.remove(at);
                }
            }
            self.calls.push(Call::RemoveUnit(group, unit));
        }
        fn unit_clear_goals(&mut self, unit: u32) {
            self.calls.push(Call::ClearGoals(unit));
        }
        fn object_hit_points(&mut self, unit: u32) -> i32 {
            self.calls.push(Call::ObjectHitPoints(unit));
            self.object_hp.get(&unit).copied().unwrap_or(0)
        }
        fn hostile_to(&mut self, owner: u64, player: u64) -> bool {
            crate::units::players::hostile_to(&self.players, owner, player)
        }
        fn player_selection(&mut self, player: HostRef) -> HostRef {
            self.calls.push(Call::PlayerSelection(player));
            HostRef(self.selections.get(&(player.0 as usize)).copied().unwrap_or(0) as *mut c_void)
        }
        fn unit_seen_by(&mut self, unit: u32, player: HostRef) -> bool {
            self.calls.push(Call::SeenBy(unit, player));
            self.seen.contains(&unit)
        }
        fn unit_attackable(&mut self, unit: u32, damage_index: i64) -> bool {
            self.calls.push(Call::Attackable(unit, damage_index));
            self.attackable.contains(&unit)
        }
        fn rally_targetable(&mut self, unit: u32, seen: bool) -> bool {
            if !seen {
                self.calls.push(Call::GhostSeen(unit));
                if self.off_tiles.contains(&unit) || !self.ghosts.contains(&unit) {
                    return false;
                }
            }
            self.calls.push(Call::Targetable(unit));
            self.targetable.contains(&unit)
        }
        fn unit_can_attack_class(&mut self, unit: u32, target: u32) -> bool {
            self.calls.push(Call::CanAttackClass(unit, target));
            self.attackable.contains(&target)
        }
        fn unit_max_hit_points(&mut self, unit: u32) -> i32 {
            self.calls.push(Call::MaxHitPoints(unit));
            self.max_hp.get(&unit).copied().unwrap_or(0)
        }
        fn unit_garrison_capacity(&mut self, unit: u32) -> i32 {
            self.calls.push(Call::GarrisonCapacity(unit));
            self.garrison_capacity.get(&unit).copied().unwrap_or(0)
        }
        fn unit_has_tile_node(&mut self, unit: u32) -> bool {
            self.calls.push(Call::TileNode(unit));
            !self.off_tiles.contains(&unit)
        }
        fn unit_shares_rally_point(&mut self, unit: u32, unit_type: i64) -> bool {
            self.calls.push(Call::SharesRally(unit, unit_type));
            self.shares_rally.contains(&unit)
        }
        fn unit_num_goal_queues(&mut self, unit: u32) -> usize {
            self.calls.push(Call::NumQueues(unit));
            self.num_queues.get(&unit).copied().unwrap_or(2)
        }
        fn unit_clear_goal_queue(&mut self, unit: u32, queue: i64) {
            self.calls.push(Call::ClearQueue(unit, queue));
        }
        fn unit_clear_all_goal_queues(&mut self, unit: u32) {
            self.calls.push(Call::ClearAllQueues(unit));
        }
        fn unit_queue_goal(&mut self, unit: u32, goal: GoalHandle, queue: i64) {
            let kind = self.goal_kind(&goal);
            self.goal_release(goal);
            self.calls.push(Call::QueueGoal(unit, kind, queue));
        }
        fn unit_queue_timer(&mut self, unit: u32, queue: i64, ms: i64) {
            self.calls.push(Call::QueueTimer(unit, queue, ms));
        }
        fn unit_goal_clone(&mut self, unit: u32) -> Option<GoalHandle> {
            self.calls.push(Call::GoalStateClone(unit));
            let kind = self.units.get(&unit).map_or(0, |u| u.goal_kind as u8);
            self.live += 1;
            GoalHandle::from_ptr(std::ptr::without_provenance_mut(usize::from(kind) + 1))
        }
        fn garrison_rally_load(&mut self, garrison: u32) -> Option<GoalHandle> {
            self.calls.push(Call::GarrisonLoad(garrison));
            if !self.garrison_valid {
                return None;
            }
            self.live += 1;
            GoalHandle::from_ptr(std::ptr::without_provenance_mut(12 + 1))
        }
        fn object_record(&mut self, unit: u32) -> Option<EeUnitRecord> {
            self.calls.push(Call::ObjectRecord(unit));
            self.objects.get(&unit).copied()
        }
        fn unit_air_traffic_type(&mut self, unit: u32) -> i32 {
            self.air_traffic.get(&unit).copied().unwrap_or(0)
        }
        fn unit_queue_clear(&mut self, unit: u32, queue: i64) {
            self.calls.push(Call::QueueClear(unit, queue));
        }
        fn unit_clear_air_traffic(&mut self, unit: u32) {
            self.calls.push(Call::ClearAirTraffic(unit));
        }
        fn unit_refresh_goals(&mut self, unit: u32) {
            self.calls.push(Call::RefreshGoals(unit));
        }
        fn unit_clear_build_targets(&mut self, unit: u32) {
            self.calls.push(Call::ClearBuildTargets(unit));
        }
        fn unit_action_changed(&mut self, unit: u32) {
            self.calls.push(Call::ActionChanged(unit));
        }
        fn unit_halt(&mut self, unit: u32) {
            self.calls.push(Call::Halt(unit));
        }
        fn unit_load_traits(&mut self, unit: u32) -> u8 {
            self.load_traits.get(&unit).copied().unwrap_or(0)
        }
        fn unit_load_goal(&mut self, unit: u32, kind: u8) -> HostRef {
            self.calls.push(Call::LoadGoal(unit, kind));
            HostRef(self.load_goals.get(&unit).copied().unwrap_or(0) as *mut c_void)
        }
        fn load_goal_add_units(&mut self, goal: HostRef, units: &[u32]) {
            self.calls.push(Call::AddLoadUnits(goal.0 as usize, units.to_vec()));
        }
        fn load_goal_new(&mut self, kind: u8, carrier: u32, units: &[u32], flag: bool) -> HostRef {
            self.calls.push(Call::NewLoad(kind, carrier, units.to_vec(), flag));
            let at = 0x9001 + self.load_fields.len();
            self.load_fields.insert(at, self.new_load);
            HostRef(at as *mut c_void)
        }
        fn load_goal_fields(&mut self, goal: HostRef) -> (bool, i32, i32) {
            self.load_fields.get(&(goal.0 as usize)).copied().unwrap_or((false, 0, 0))
        }
        fn load_goal_clone(&mut self, _goal: HostRef) -> Option<GoalHandle> {
            self.calls.push(Call::Clone(7));
            self.live += 1;
            GoalHandle::from_ptr(std::ptr::without_provenance_mut(7 + 1))
        }
        fn unit_take_load_goal(&mut self, unit: u32, goal: HostRef) {
            self.calls.push(Call::TakeLoadGoal(unit, goal.0 as usize));
        }
        fn player_event(&mut self, player: HostRef, x: i64, y: i64, code: i32) {
            self.calls.push(Call::Event(player, x, y, code));
        }
        fn group_add_unit(&mut self, group: HostRef, unit: u32) {
            self.calls.push(Call::AddUnit(group, unit));
            self.groups.entry(group.0 as usize).or_default().push(unit);
        }
        fn transport_filter(&mut self, transport: u32, units: &mut Vec<u32>, rejected: &mut Vec<u32>) {
            self.calls.push(Call::Filter(transport, units.clone()));
            let gone: Vec<u32> = units.iter().copied().filter(|u| self.unloadable.contains(u)).collect();
            units.retain(|u| !gone.contains(u));
            rejected.extend(gone);
        }
        fn research_node(&mut self, _player: HostRef, technology: i32) -> Option<crate::units::research::ResearchNode> {
            self.research_nodes.get(&technology).copied()
        }
        fn scenario_game(&mut self, _player: HostRef) -> bool {
            self.scenario
        }
        fn unit_shares_research(&mut self, unit: u32, _unit_type: i64) -> bool {
            self.shares_research.contains(&unit)
        }
        fn unit_research_state(&mut self, unit: u32) -> (usize, i32, bool) {
            self.research_states.get(&unit).copied().unwrap_or((0, 100000, false))
        }
        fn unit_queue_research(&mut self, unit: u32, technology: i32, front: bool) {
            self.calls.push(Call::QueueResearch(unit, technology, front));
        }
        fn player_hack_class(&mut self, _player: HostRef) -> i32 {
            self.hack_class
        }
        fn unit_class_info(&mut self, unit_type: i32) -> Option<(u32, bool)> {
            if unit_type as u32 as usize >= self.class_count {
                return None;
            }
            self.classes.get(&unit_type).copied()
        }
        fn building_origin(&mut self, _player_id: i64, _unit_type: i32, center: [f32; 2]) -> Option<[i64; 2]> {
            crate::units::hack::building_origin(center, self.scale, |x, y| {
                (0..self.map_size).contains(&x) && (0..self.map_size).contains(&y)
            })
        }
        fn hack_create_unit(&mut self, unit_type: i32, x: f32, y: f32, player_id: i64) {
            self.calls.push(Call::HackUnit(unit_type, x.to_bits(), y.to_bits(), player_id));
        }
    }
    impl ConstructionHost for MockHost {
        fn make_building(&mut self, _player: HostRef, unit_type: i32, x: i64, y: i64) -> u32 {
            self.calls.push(Call::MakeBuilding(unit_type, x, y));
            self.building
        }
        fn hack_create_building(&mut self, unit_type: i32, x: i64, y: i64, player_id: i64) {
            self.calls.push(Call::HackBuilding(unit_type, x, y, player_id));
        }
    }

    impl MockHost {
        /// a unit of `leave_on_order` leaves every group (once)
        fn leave(&mut self, unit: u32) {
            if let Some(at) = self.leave_on_order.iter().position(|&id| id == unit) {
                self.leave_on_order.remove(at);
                for ids in self.groups.values_mut() {
                    ids.retain(|&id| id != unit);
                }
            }
        }
    }

    #[test]
    fn goals_and_groups_through_a_host() {
        let mut host = MockHost::default();
        host.groups.insert(0x10, vec![0x0100_0002, 0x0100_0001]);
        let mut ids = vec![7];
        host.group_ids(HostRef(0x10 as *mut c_void), &mut ids);
        assert_eq!(ids, vec![0x0100_0002, 0x0100_0001]);
        host.group_ids(HostRef(0x20 as *mut c_void), &mut ids);
        assert!(ids.is_empty());
        let goal = host.goal_new(&EeGoalSpec::Explore { b1c: false }).unwrap();
        assert_eq!(host.goal_kind(&goal), 10);
        host.goal_release(goal);
        assert_eq!(host.live, 0);
        assert!(GoalHandle::from_ptr(std::ptr::null_mut()).is_none());
    }
}
