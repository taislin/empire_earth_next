//! Unit action changes. The handlers preserve random draws and effect ordering. A callback
//! can restart this handler or change a linked unit, so no record borrow spans a call.

use crate::units::store::EeUnitRecord;

#[cfg(not(test))]
type ActionHost<'a> = crate::units::unit_queries::ActionQueries<'a>;
#[cfg(test)]
type ActionHost<'a> = &'a mut tests::Mock;

/// The class behavior selected before any callbacks run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionSequence {
    Base,
    Land,
    Naval,
    SubmergedNaval,
    Spaceship,
    BasicPriest,
    Citizen,
    Building,
    BuildingPriest,
    Gate,
    MiningBuilding,
    Helicopter,
    HelicopterTransport,
    HelicopterPriest,
    AirAnimal,
    Landable,
    Airplane,
    PlanetSpaceship,
}

mod compound;
mod effects;
mod flight;
mod stores;
/// Stable capture tags for the action trace format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum ActionNote {
    ReleaseHealEffect = 200,
    HerdAttackBack = 201,
    HerdUnitHit = 202,
    ContactCheckRange = 203,
    ContactFollow = 204,
    Attacked = 205,
    FleeAttacker = 206,
    SetPhysicsAction = 207,
    SetAnimation = 208,
    ReturnToContact = 209,
    SetTargetSearchTimer = 210,
    FleeAfterCalamity = 211,
    SetNextTriggerTime = 212,
    PauseAnimation = 213,
    RandomAnimationTime = 214,
    DropPath = 215,
    UpdateWaterState = 216,
    UnitGoalDone = 217,
    ClearGoals = 218,
    ClearHeading = 219,
    CancelPaths = 220,
    SetRotting = 221,
    NextPartAction = 222,
    UnitDied = 223,
    GoalStep = 224,
    Deselect = 225,
    CloakChain = 226,
    OpaqueChain = 227,
    Kill = 228,
    KillUnitAndParts = 229,
    StartIdle = 230,
    PathToGoal = 231,
    MoveToTileCentre = 232,
    Flee = 233,
    NextWaypoint = 234,
    FindSafeLocation = 235,
    ClearArrived = 236,
    FaceYaw = 237,
    FindPath = 238,
    Heal = 239,
    FindHealee = 240,
    SetHealGoal = 241,
    ResetHealSearch = 242,
    GoalStartTime = 243,
    CallParatroopPlane = 244,
    PlaceTrackDecal = 245,
    DeathEffect = 246,
    DeathSound = 247,
    Stop = 248,
    ReleaseConversionEffect = 249,
    HideConversionEffects = 250,
    SetConversionStart = 251,
    SetWorkTimer = 252,
    FindStorageGoal = 253,
    SetResourceAmount = 254,
    SetProductionTime = 255,
    ClearShiftQueued = 256,
    RetargetNearestBuilding = 257,
    SetExitingUnit = 258,
    QueueTakeoff = 259,
    ReleaseUnit = 260,
    GateSound = 261,
    GatePartsAction = 262,
    SetPhysicsOrder = 263,
    ClearF220 = 264,
    HeightHere = 265,
    HeightAtNextWaypoint = 266,
    UnitNextWaypoint = 267,
    ReturnToAirport = 268,
    SetFlightTimeStats = 269,
    SetAmmunition = 270,
    DeathRoll = 271,
    HelicopterPath = 272,
    AirAnimalPath = 273,
    LandablePath = 274,
    CircleSide = 275,
    HoldingPattern = 276,
    FlyOffMap = 277,
    ApproachCarrier = 278,
    BoardCarrier = 279,
    TakeOffFromCarrier = 280,
    FlyCheckPath = 281,
    FindNearestAirport = 282,
    SetHomeBaseFound = 283,
    StartAction = 284,
    ClassActionChanged = 285,
    ApproachLanding = 286,
    SecondaryTarget = 287,
    Takeoff = 288,
    QueueLanding = 289,
    SetCommandable = 290,
    BomberGroundGoal = 291,
    MakeCommandable = 292,
    InitialAttackHeight = 293,
    ContactHere = 294,
}

// the original's constants (ee/EEUnitAction.h, ee/EEUnitGoal.h, ee/EEUnitClassIDs.h)
const ACTION_CONVERT_ENEMY_UNIT: u32 = 2004;
const ACTION_FACE_ENEMY_UNIT: u32 = 2012;
const ACTION_CHECK_RANGE: u32 = 2013;
const ACTION_CAST_CALAMITY: u32 = 2017;
const ACTION_RUN_FROM_ATTACKER: u32 = 2019;
const ACTION_RETALIATE_AGAINST_ATTACKER: u32 = 2020;
const ACTION_WAIT_FOR_RELOAD: u32 = 2021;
const ACTION_ANIMAL_RETALIATION: u32 = 2022;
const ACTION_ANIMAL_PARENTAL_VENGANCE: u32 = 2023;
const ACTION_SHOULD_I_FOLLOW_ENEMY_UNIT: u32 = 2024;
const ACTION_RETURN_TO_INITIAL_CONTACT_LOCATION: u32 = 2026;
const ACTION_FACE_LOCATION: u32 = 2027;
const ACTION_PREPARE_TO_CAST_CALAMITY: u32 = 2028;
const ACTION_POST_CALAMITY_FLEE: u32 = 2029;
const ACTION_CALAMITY_PRE_CAST: u32 = 2030;
const ACTION_CHANGE_TARGET_FOR_SPECIAL_ENEMY: u32 = 2031;
const ACTION_SPECIAL_LOCATION: u32 = 2032;
const ACTION_ATTACK_ENEMY_UNIT: u32 = 2001;
const ACTION_ATTACK_LOCATION: u32 = 2002;
const ACTION_INSUFFICIENT_RESOURCES: u32 = 4030;
const ACTION_CHANGE_TARGET_FOR_SPECIAL_REPAIR: u32 = 4031;
const ACTION_IDLE: u32 = 5000;
const ACTION_REACQUIRE_GOAL: u32 = 5001;
const ACTION_REACQUIRE_ENEMY_UNIT: u32 = 5002;
const ACTION_DYING: u32 = 6000;
const ACTION_RESOURCES_ROTTING: u32 = 6001;
const ACTION_UNIT_ROTTING: u32 = 6002;
const ACTION_DEAD: u32 = 6003;
const ACTION_RESOURCES_DEPLETING: u32 = 6004;
const ACTION_KILL: u32 = 6005;
const ACTION_KILL_SILENTLY: u32 = 6008;
const ACTION_FADING_OUT_IN_SPACE: u32 = 6009;
const ACTION_PREPARE_TO_MOVE: u32 = 8000;
const ACTION_FLEE_DANGER: u32 = 8019;
const ACTION_GET_NEXT_PATROL_POINT: u32 = 8020;
const ACTION_GET_NEXT_AUTO_WAYPOINT: u32 = 8021;
const ACTION_MOVE_TO_VALID_MAP_LOCATION: u32 = 8022;
const ACTION_GET_NEXT_MOVE_WAYPOINT: u32 = 9000;
const ACTION_REPATH_AROUND_OBSTACLE: u32 = 9002;
const ACTION_TURN_TO_UNIT_FACING: u32 = 9006;
const ACTION_ADVANCE: u32 = 10003;
const ACTION_FIND_SAFE_LOCATION: u32 = 11001;
const ACTION_FIND_UNEXPLORED_AREA: u32 = 11002;
const ACTION_LOAD_INTO_CONTAINER: u32 = 12000;
const ACTION_UNLOAD_TRANSPORT: u32 = 12001;
const ACTION_MOVE_TO_RENDEZVOUS: u32 = 12002;
const ACTION_PICKED_UP_LOADABLE_UNITS: u32 = 12003;
const ACTION_GET_CONTAINER_PROGRESS: u32 = 12004;
const ACTION_GET_NEXT_TRANSPORT_WAYPOINT: u32 = 12005;
const ACTION_BUMP_EXTRA_LOADABLE_UNITS: u32 = 12006;
const ACTION_GARRISON_UPGRADE: u32 = 12007;
const ACTION_WAIT_FOR_GARRISON_COST: u32 = 12008;
const ACTION_WAIT_FOR_PASSENGERS: u32 = 12010;
const ACTION_WAIT_FOR_TRANSPORT: u32 = 12011;
const ACTION_CANNOT_REACH_CONTAINER: u32 = 12012;
const ACTION_LOOK_FOR_HEALEE: u32 = 16000;
const ACTION_HEAL_UNIT: u32 = 16001;
const ACTION_TURN_TO_FACE_HEALEE: u32 = 16002;
const ACTION_REPAIR_BUILDING: u32 = 4002;
const ACTION_GATHER_RESOURCE: u32 = 4004;
const ACTION_ADD_RESOURCE_TO_STORAGE: u32 = 4005;
const ACTION_FIND_NEW_RESOURCE: u32 = 4006;
const ACTION_WAIT_FOR_BUILD_SITE_TO_CLEAR: u32 = 4012;
const ACTION_CONVERT_TO_LOCATION_GOAL: u32 = 4019;
const ACTION_MOVE_TO_WAITING_AREA: u32 = 4023;
const ACTION_NOTIFY_WAITING_CITIZEN: u32 = 4024;
const ACTION_CHECK_FOR_OPEN_POSITION: u32 = 4025;
const ACTION_WAIT_FOR_OPEN_POSITION: u32 = 4026;
const ACTION_FIND_FARM: u32 = 4029;
const ACTION_MOVE_TO_RESOURCE: u32 = 8008;
const ACTION_MOVE_TO_STORAGE: u32 = 8009;
const ACTION_MOVE_TO_REPAIR_SITE: u32 = 8017;
const ACTION_FIND_NEW_STORAGE: u32 = 4007;
const ACTION_FIND_STORAGE: u32 = 4021;
const ACTION_TASK_SMART_CITIZEN: u32 = 4028;
const ACTION_SEARCH_FOR_SECONDARY_TARGET: u32 = 1017;
const ACTION_TRACK_ENEMY_UNIT: u32 = 2011;
const ACTION_AIRPORT_OPEN: u32 = 13000;
const ACTION_WAIT_FOR_TAKEOFF_CLEARANCE: u32 = 13001;
const ACTION_LAUNCH_NEXT_AIRPLANE: u32 = 13002;
const ACTION_OPEN: u32 = 15000;
const ACTION_CLOSED: u32 = 15001;
const ACTION_OPENING: u32 = 15002;
const ACTION_CLOSING: u32 = 15003;
const ACTION_TAXI: u32 = 1002;
const ACTION_CLIMB: u32 = 1004;
const ACTION_FLY: u32 = 1006;
const ACTION_DESCEND: u32 = 1012;
const ACTION_BRAKE: u32 = 1014;
const ACTION_CIRCLE: u32 = 1008;
const ACTION_CONTINUE_TO_TAXI: u32 = 1003;
const ACTION_CONTINUE_TO_CLIMB: u32 = 1005;
const ACTION_CONTINUE_TO_FLY: u32 = 1007;
const ACTION_CONTINUE_TO_DESCEND: u32 = 1013;
const ACTION_CONTINUE_TO_BRAKE: u32 = 1015;
const ACTION_CONTINUE_TO_WAIT_FOR_LANDING_CLEARANCE: u32 = 1020;
const ACTION_LAND: u32 = 1011;
const ACTION_RECALCULATE_LANDING: u32 = 1019;
const ACTION_TAKEOFF: u32 = 1000;
const ACTION_HOLDING_PATTERN: u32 = 1010;
const ACTION_CIRCLE_AIRTRAFFIC_CONTROLLER: u32 = 1022;
const ACTION_SEND_PARATROOPER_PLANE_OFF_MAP: u32 = 1023;
const ACTION_BOARD_TRANSPORT: u32 = 1018;
const ACTION_EMERGENCY_TAKEOFF: u32 = 1016;
const ACTION_REQUEST_LANDING: u32 = 1021;
const ACTION_WAIT_FOR_LANDING_CLEARANCE: u32 = 1009;
const ACTION_INITIAL_ATTACK_STATE: u32 = 2016;
const GOAL_NONE: i32 = -1;
const GOAL_ATTACK_GROUND: i32 = 3;
const GOAL_LOCATION: i32 = 1;
const GOAL_LOAD_TRANSPORT: i32 = 7;
const GOAL_PATROL: i32 = 9;
const GOAL_EXPLORE: i32 = 10;
const CATEGORY_LAND_CITIZEN: u32 = 6;
const CATEGORY_NAVAL_CITIZEN: u32 = 0x16;
const CATEGORY_PLANET_SPACESHIP: u32 = 0x22;
const MOVEMENT_AIR: u8 = 1;
/// `kMovementSea | kMovementSpace` (`kMovementLand` is 2)
const MOVEMENT_SEA_OR_SPACE: u8 = 4 | 8;
const UNIT_TYPE_RADIO_MAN: u32 = 0x2ef;
const UNIT_TYPE_SP15_SPACE_CARRIER: u32 = 0x2f3;

struct ActionReads<'a> {
    host: ActionHost<'a>,
    #[cfg(not(test))]
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    #[cfg(not(test))]
    random: &'a ee_base::random::RandomStream,
    #[cfg(not(test))]
    capture: Option<&'a crate::app::capture::Recording>,
    record: &'a mut dyn FnMut() -> Option<EeUnitRecord>,
}

impl ActionReads<'_> {
    fn random(&mut self) -> f32 {
        #[cfg(not(test))]
        {
            self.random.generate()
        }
        #[cfg(test)]
        {
            self.host.random()
        }
    }

    fn domains(&mut self) -> u8 {
        (self.record)().map_or_else(|| self.host.domains(), |r| r.domains)
    }
    fn category(&mut self) -> u32 {
        (self.record)().map_or_else(|| self.host.category(), |r| r.category as u32)
    }
    fn resource_amount(&mut self) -> i32 {
        (self.record)().map_or_else(|| self.host.resource_amount(), |r| r.resource_amount as i32)
    }
    fn container(&mut self) -> bool {
        (self.record)().map_or_else(|| self.host.container(), |r| r.container != 0)
    }
    fn herd(&mut self) -> bool {
        (self.record)().map_or_else(|| self.host.herd(), |r| r.herd != 0)
    }
    fn unit_type(&mut self) -> u32 {
        (self.record)().map_or_else(|| self.host.unit_type(), |r| r.unit_type as u32)
    }
    fn queued_goals(&mut self) -> bool {
        (self.record)()
            .and_then(|r| {
                #[cfg(not(test))]
                {
                    self.owner.inspect(|w| {
                        crate::units::rec::unit_in(w, r.object)?
                            .owned_goal_queue(0)
                            .map(crate::units::goals::EeUnitsGoalQueue::len)
                    })
                }
                #[cfg(test)]
                {
                    crate::units::goals::queue_len(r.object, 0)
                }
            })
            .map_or_else(|| self.host.queued_goals(), |n| n > 1)
    }
    fn fire_over_walls(&mut self) -> bool {
        (self.record)()
            .and_then(|r| {
                #[cfg(not(test))]
                {
                    self.owner
                        .inspect(|w| w.upgrade(r.stats).map(|u| crate::units::stats::stats_from_fields(&u.fields)))
                }
                #[cfg(test)]
                {
                    crate::units::stats::stats_of(r.stats)
                }
            })
            .map_or_else(|| self.host.fire_over_walls(), |s| s.can_fire_over_walls != 0)
    }
    fn gather_time_2(&mut self) -> i32 {
        (self.record)()
            .and_then(|r| {
                #[cfg(not(test))]
                {
                    self.owner
                        .inspect(|w| w.upgrade(r.stats).map(|u| crate::units::stats::stats_from_fields(&u.fields)))
                }
                #[cfg(test)]
                {
                    crate::units::stats::stats_of(r.stats)
                }
            })
            .map_or_else(|| self.host.gather_time_2(), |s| s.gather_times[2] as i32)
    }
    fn command(&mut self) -> u32 {
        (self.record)().map_or_else(|| self.host.command(), |r| r.command as u32)
    }
    fn goal(&mut self) -> i32 {
        (self.record)().map_or_else(|| self.host.goal_kind(), |r| r.goal_kind)
    }
    /// a goal of a kind the unit returns to after the new one (patrol, location, explore): queued behind it (1)
    fn queue_previous_goal(&mut self) -> bool {
        let goal = self.goal();
        matches!(goal, GOAL_PATROL | GOAL_LOCATION | GOAL_EXPLORE)
    }
    /// a land citizen carrying resources of a class that carries none
    fn carrying(&mut self) -> bool {
        self.category() == CATEGORY_LAND_CITIZEN && self.resource_amount() > 0 && self.host.class_resource_amount() == 0
    }
}

/// `EEUnitClass::ActionChanged`: the heal effect released, then the command's handling; the goal's start time
/// restarted unless the command is not handled (or the world is being cleared, or there is no goal).
fn base(u: &mut ActionReads<'_>) {
    u.release_heal_effect();
    match u.command() {
        ACTION_ANIMAL_PARENTAL_VENGANCE => {
            u.herd_attack_back();
        }
        ACTION_ANIMAL_RETALIATION => {
            if u.herd() {
                u.herd_unit_hit();
            }
        }
        ACTION_CHECK_RANGE => {
            if u.host.no_heading() {
                u.contact_check_range();
            }
        }
        ACTION_RETALIATE_AGAINST_ATTACKER => {
            u.attacked();
        }
        ACTION_RUN_FROM_ATTACKER => {
            u.flee_attacker();
        }
        ACTION_SHOULD_I_FOLLOW_ENEMY_UNIT => {
            if u.host.no_heading() {
                u.contact_follow();
            }
        }
        ACTION_WAIT_FOR_RELOAD => {
            if (u.domains() & MOVEMENT_AIR) == 0
                && u.category() != CATEGORY_PLANET_SPACESHIP
                && u.host.outside_attack_animation()
            {
                u.set_physics_action(3);
                if u.host.animation() != 0 {
                    u.animation(0, true);
                }
            }
        }
        ACTION_RETURN_TO_INITIAL_CONTACT_LOCATION => {
            let queue = u.queue_previous_goal();
            u.return_to_contact(queue);
            u.set_target_search_timer(0);
        }
        ACTION_POST_CALAMITY_FLEE => {
            u.flee_after_calamity();
        }
        ACTION_IDLE => idle(u),
        ACTION_RESOURCES_ROTTING => {
            u.set_physics_action(6);
            if !u.host.is_wall() {
                u.animation(5, false);
            }
            u.set_rotting(0);
            u.clear_goals();
            if u.host.has_next_part() {
                u.next_part_action(ACTION_RESOURCES_ROTTING);
            }
        }
        ACTION_DYING => {
            u.unit_died();
        }
        ACTION_REACQUIRE_GOAL => {
            if u.goal() == GOAL_LOAD_TRANSPORT {
                u.goal_step();
            }
        }
        ACTION_UNIT_ROTTING => {
            u.deselect();
            let time = u.host.rotting_time();
            u.set_rotting(time);
            if u.host.has_next_part() {
                u.next_part_action(ACTION_UNIT_ROTTING);
            }
        }
        ACTION_FADING_OUT_IN_SPACE => u.begin_space_fade(),
        ACTION_KILL_SILENTLY => {
            u.kill(false);
        }
        ACTION_KILL => {
            u.kill(true);
        }
        ACTION_RESOURCES_DEPLETING => {
            u.set_physics_action(3);
        }
        ACTION_DEAD => {
            u.set_physics_action(6);
            u.kill_unit_and_parts();
        }
        ACTION_PREPARE_TO_MOVE => {
            if u.host.path_attempts_exceeded() {
                u.start_idle();
            } else {
                u.path_to_goal();
            }
        }
        ACTION_MOVE_TO_VALID_MAP_LOCATION => {
            u.move_to_tile_centre();
        }
        ACTION_GET_NEXT_AUTO_WAYPOINT => {
            u.clear_goals();
        }
        ACTION_GET_NEXT_PATROL_POINT => {
            u.clear_heading();
            if u.goal() == GOAL_PATROL {
                u.goal_step();
            }
        }
        ACTION_FLEE_DANGER => {
            u.flee();
        }
        ACTION_GET_NEXT_MOVE_WAYPOINT => {
            u.next_waypoint();
        }
        ACTION_FIND_SAFE_LOCATION => {
            u.find_safe_location();
        }
        ACTION_ADVANCE => {
            u.set_physics_action(0);
            u.clear_arrived();
            if u.carrying() || u.host.swimming() {
                u.animation(2, false);
            } else {
                u.animation(0xd, false);
            }
        }
        ACTION_TURN_TO_UNIT_FACING => {
            if !(u.goal() == GOAL_LOCATION && u.face_yaw()) {
                u.set_physics_action(5);
                // (the original's two tests in order: a loaded citizen not walking loaded, a swimmer)
                if (u.carrying() && u.host.animation() != 2) || u.host.swimming() {
                    u.animation(2, false);
                } else if u.host.animation() != 0xd {
                    u.animation(0xd, false);
                }
            }
        }
        ACTION_REPATH_AROUND_OBSTACLE => {
            u.find_path();
        }
        ACTION_HEAL_UNIT => {
            u.heal();
        }
        ACTION_LOOK_FOR_HEALEE => {
            // the goal as it was before the search
            let queue = u.queue_previous_goal();
            if let Some(healee) = u.find_healee() {
                u.set_heal_goal(healee, queue);
            }
            u.reset_heal_search();
        }
        ACTION_ATTACK_ENEMY_UNIT
        | ACTION_ATTACK_LOCATION
        | ACTION_FACE_ENEMY_UNIT
        | ACTION_CAST_CALAMITY
        | ACTION_FACE_LOCATION
        | ACTION_PREPARE_TO_CAST_CALAMITY
        | ACTION_CALAMITY_PRE_CAST
        | ACTION_CHANGE_TARGET_FOR_SPECIAL_ENEMY
        | ACTION_INSUFFICIENT_RESOURCES
        | ACTION_CHANGE_TARGET_FOR_SPECIAL_REPAIR
        | ACTION_REACQUIRE_ENEMY_UNIT
        | ACTION_FIND_UNEXPLORED_AREA
        | ACTION_LOAD_INTO_CONTAINER
        | ACTION_UNLOAD_TRANSPORT
        | ACTION_MOVE_TO_RENDEZVOUS
        | ACTION_PICKED_UP_LOADABLE_UNITS
        | ACTION_GET_CONTAINER_PROGRESS
        | ACTION_GET_NEXT_TRANSPORT_WAYPOINT
        | ACTION_BUMP_EXTRA_LOADABLE_UNITS
        | ACTION_GARRISON_UPGRADE
        | ACTION_WAIT_FOR_GARRISON_COST
        | ACTION_WAIT_FOR_PASSENGERS
        | ACTION_WAIT_FOR_TRANSPORT
        | ACTION_CANNOT_REACH_CONTAINER
        | ACTION_TURN_TO_FACE_HEALEE => {
            if u.goal() != GOAL_NONE {
                u.goal_step();
            }
        }
        ACTION_SPECIAL_LOCATION => {}
        _ => return,
    }
    if u.goal() != GOAL_NONE && !u.host.world_clearing() {
        u.goal_start_time();
    }
}

/// The idle command: physics action 3, no next trigger; a swimmer swims, a unit that may fight (no land building or
/// an armed one) not already idling idles in the stance 7 or (by a draw, unless it fires over walls) 8 with a random
/// hold; the path dropped, a ship's or spaceship's water state, the player told, the goals cleared (not a citizen's
/// queue in a container), no heading, the paths cancelled without a goal.
fn idle(u: &mut ActionReads<'_>) {
    u.set_physics_action(3);
    u.set_next_trigger_time(-1);
    let state = u.host.animation();
    let hold = if u.host.swimming() {
        u.animation(2, false);
        None
    } else if u.host.can_idle_armed() && state != 7 && (u.fire_over_walls() || state != 8) {
        let draw = u.random();
        if draw < 0.5 || u.fire_over_walls() {
            u.animation(7, false);
        } else {
            u.animation(8, false);
        }
        Some(u.random_animation_time())
    } else {
        None
    };
    u.drop_path_after(hold);
    if u.domains() & MOVEMENT_SEA_OR_SPACE != 0 {
        u.update_water_state();
    }
    u.unit_goal_done();
    let category = u.category();
    if !((category == CATEGORY_LAND_CITIZEN || category == CATEGORY_NAVAL_CITIZEN) && u.container() && u.queued_goals())
    {
        u.clear_goals();
    }
    u.clear_heading();
    if u.goal() == GOAL_NONE {
        u.cancel_paths();
    }
}

/// `EEUCLand::ActionChanged`: a radio man's special location calls the paratroop plane, a rotting body with a blood
/// stain leaves its decal; then the common handling.
fn land(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_SPECIAL_LOCATION => {
            if u.unit_type() == UNIT_TYPE_RADIO_MAN {
                u.set_physics_action(1);
                u.animation(0xb, false);
                u.call_paratroop_plane();
            }
        }
        ACTION_RESOURCES_ROTTING if u.host.blood_stain() => {
            u.place_track_decal();
        }
        _ => {}
    }
    base(u);
}

/// A ship's death (`EEUCNaval`'s and `EEUCSubmergedNaval`'s): the death effect and sound, physics action 2, stopped,
/// the sinking animation, the path dropped. Any other command: the common handling.
fn ship(u: &mut ActionReads<'_>) {
    if u.command() != ACTION_DYING {
        base(u);
        return;
    }
    if u.host.death_effect() {
        u.death_effect();
    }
    if u.host.death_sound() {
        u.play_death_sound();
    }
    u.set_physics_action(2);
    u.stop();
    u.animation(4, false);
    u.drop_path();
}

/// `EEUCSpaceship::ActionChanged`: idle as any unit, then the flying animation; dying: the sound, then the effect,
/// physics action 2, the flying animation, the path dropped; else the common handling.
fn spaceship(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_IDLE => {
            base(u);
            u.animation(0xd, false);
        }
        ACTION_DYING => {
            if u.host.death_sound() {
                u.play_death_sound();
            }
            if u.host.death_effect() {
                u.death_effect();
            }
            u.set_physics_action(2);
            u.animation(0xd, false);
            u.drop_path();
        }
        _ => base(u),
    }
}

/// `EEUCBasicPriest::ActionChanged`: the conversion's and heal's effects released and hidden; converting: physics
/// action 1, the search timer, the conversion animation, the start time and work timer when not started, the path
/// dropped; waiting to reload: physics action 3; else the common handling.
fn basic_priest(u: &mut ActionReads<'_>) {
    u.release_conversion_effect();
    u.release_heal_effect();
    u.hide_conversion_effects();
    match u.command() {
        ACTION_CONVERT_ENEMY_UNIT => {
            u.set_physics_action(1);
            u.set_target_search_timer(0);
            u.animation(9, false);
            if let Some(now) = u.host.pending_conversion_time() {
                if now != 0 {
                    u.set_conversion_start(now);
                }
                u.set_work_timer(0);
            }
            u.drop_path();
        }
        ACTION_WAIT_FOR_RELOAD => {
            u.set_physics_action(3);
        }
        _ => base(u),
    }
}

/// the helpers of the fourteenth round's overrides
impl ActionReads<'_> {
    /// `SetCurrentPhysicsAction(a)`, `SetCurrentPhysicsOrder(5)`, `SetHasArrived(false)`, `SetF220(0.0f)`
    fn moving(&mut self, action: u32) {
        self.set_physics_action(action);
        self.set_physics_order(5);
        self.arrived_cleared();
    }
    fn arrived_cleared(&mut self) {
        self.clear_arrived();
        self.clear_f220();
    }
    /// `SetCurrentPhysicsOrder(5)`, `inUnit->NextWaypoint()`
    fn continue_flying(&mut self) {
        self.set_physics_order(5);
        self.unit_next_waypoint();
    }
    /// a random side to circle (`gPhysics->GetRandom() < 0.5f`: order 0, else 1)
    fn random_side(&mut self) {
        let draw = self.random();
        self.set_physics_order(if draw < 0.5 { 0 } else { 1 });
    }
    /// a goal other than exploring dropped (`ClearGoals(0)`)
    fn drop_unless_exploring(&mut self) {
        let goal = self.goal();
        if goal != GOAL_NONE && goal != GOAL_EXPLORE {
            self.clear_goals();
        }
    }
    fn death_sound(&mut self) {
        if self.host.death_sound() {
            self.play_death_sound();
        }
    }
}

/// `EEUCBasicCitizen::ActionChanged`: the work actions step the goal and end; the storage searches step it or, with
/// no goal and a load, look for a storage; the smart task steps a human's goal; rotting (with the blood stain's decal)
/// and dying empty the load, idling ends the production and the shift-queued build; then the common handling.
fn citizen(u: &mut ActionReads<'_>) {
    let command = u.command();
    match command {
        ACTION_REPAIR_BUILDING
        | ACTION_GATHER_RESOURCE
        | ACTION_ADD_RESOURCE_TO_STORAGE
        | ACTION_FIND_NEW_RESOURCE
        | ACTION_WAIT_FOR_BUILD_SITE_TO_CLEAR
        | ACTION_CONVERT_TO_LOCATION_GOAL
        | ACTION_MOVE_TO_WAITING_AREA
        | ACTION_NOTIFY_WAITING_CITIZEN
        | ACTION_CHECK_FOR_OPEN_POSITION
        | ACTION_WAIT_FOR_OPEN_POSITION
        | ACTION_FIND_FARM
        | ACTION_MOVE_TO_RESOURCE
        | ACTION_MOVE_TO_STORAGE
        | ACTION_MOVE_TO_REPAIR_SITE => {
            if u.goal() != GOAL_NONE {
                u.goal_step();
            }
            return;
        }
        ACTION_FIND_NEW_STORAGE | ACTION_FIND_STORAGE => {
            if u.goal() != GOAL_NONE {
                u.goal_step();
            } else if u.resource_amount() > 0 {
                u.find_storage_goal(command == ACTION_FIND_NEW_STORAGE);
            }
            return;
        }
        ACTION_TASK_SMART_CITIZEN => {
            if u.goal() != GOAL_NONE && u.host.is_human() {
                u.goal_step();
            }
            return;
        }
        ACTION_RESOURCES_ROTTING => {
            if u.host.blood_stain() {
                u.place_track_decal();
            }
            u.set_resource_amount(0);
        }
        ACTION_DYING => {
            u.set_resource_amount(0);
        }
        ACTION_IDLE => {
            u.set_production_time(0);
            if u.host.build_queue_empty() {
                u.clear_shift_queued();
            }
        }
        _ => {}
    }
    base(u);
}

/// `EEUCBuilding::ActionChanged`: the secondary target's retarget, no tracking, dying with the next part, rotting
/// empty, moving only for carriers, the airport's exits; then the common handling.
fn building(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_SEARCH_FOR_SECONDARY_TARGET => {
            u.retarget_nearest_building();
            return;
        }
        ACTION_TRACK_ENEMY_UNIT => return,
        ACTION_DYING => {
            u.set_resource_amount(0);
            if u.host.has_next_part() {
                u.next_part_action(ACTION_DYING);
            }
        }
        ACTION_RESOURCES_ROTTING => {
            u.set_resource_amount(0);
        }
        ACTION_PREPARE_TO_MOVE => {
            if !u.host.aircraft_carrier() && u.unit_type() != UNIT_TYPE_SP15_SPACE_CARRIER {
                return;
            }
        }
        ACTION_AIRPORT_OPEN => {
            u.set_exiting_unit(-1);
            return;
        }
        ACTION_WAIT_FOR_TAKEOFF_CLEARANCE => {
            if u.host.exiting_unit() != -1 {
                u.queue_takeoff();
            }
            return;
        }
        ACTION_LAUNCH_NEXT_AIRPLANE => {
            u.release_unit();
            return;
        }
        _ => {}
    }
    base(u);
}

/// `EEUCBuildingPriest::ActionChanged`: the building's actions as a building, the rest as a priest (its
/// `PriestVirtual74`, the basic priest's body).
fn building_priest(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_SEARCH_FOR_SECONDARY_TARGET
        | ACTION_TRACK_ENEMY_UNIT
        | ACTION_DYING
        | ACTION_RESOURCES_ROTTING
        | ACTION_PREPARE_TO_MOVE
        | ACTION_AIRPORT_OPEN
        | ACTION_WAIT_FOR_TAKEOFF_CLEARANCE
        | ACTION_LAUNCH_NEXT_AIRPLANE => building(u),
        _ => basic_priest(u),
    }
}

/// `EEUCGate::ActionChanged`: the next two pieces open, close, open or close moving (with the gate's sound); else as
/// a building.
fn gate(u: &mut ActionReads<'_>) {
    let action = match u.command() {
        ACTION_OPEN => ACTION_OPEN,
        ACTION_CLOSED => ACTION_CLOSED,
        ACTION_OPENING => {
            u.gate_sound();
            ACTION_OPENING
        }
        ACTION_CLOSING => {
            u.gate_sound();
            ACTION_CLOSING
        }
        _ => {
            building(u);
            return;
        }
    };
    u.gate_parts_action(action);
}

/// `EEUCMiningBuilding::ActionChanged`: gathering starts the work timer at the stats' gather time 2; else as a
/// building.
fn mining_building(u: &mut ActionReads<'_>) {
    if u.command() != ACTION_GATHER_RESOURCE {
        building(u);
    } else {
        let time = u.gather_time_2();
        u.set_work_timer(time);
    }
}

/// Discriminants are part of the HelicopterPath trace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Helicopter {
    Basic = 0,
    Transport = 1,
    Priest = 2,
}

/// Helicopters idle
/// as any unit, dying with the sound and falling, preparing to move a path to the goal, each then flying; the rest
/// the common (the priest's: the priest's) handling.
fn helicopter(u: &mut ActionReads<'_>, variant: Helicopter) {
    match u.command() {
        ACTION_IDLE => base(u),
        ACTION_DYING => {
            u.death_sound();
            u.set_physics_action(2);
            u.animation(0xd, false);
            u.drop_path();
            return;
        }
        ACTION_PREPARE_TO_MOVE => {
            u.set_physics_action(6);
            u.drop_path();
            u.helicopter_path(variant);
        }
        _ => {
            if variant == Helicopter::Priest {
                basic_priest(u);
            } else {
                base(u);
            }
            return;
        }
    }
    u.animation(0xd, false);
}

/// `EEUCAirAnimal::ActionChanged`: flying, circling (a goal other than exploring dropped, a random side, the height
/// here), the waypoints, landing, taking off, dying (falling with the roll at the yaw rate), a path to the goal; the
/// rest the common handling. After landing, taking off or a path: flying, the next waypoint's height.
fn air_animal(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_TAXI | ACTION_CLIMB | ACTION_FLY | ACTION_DESCEND | ACTION_BRAKE => {
            u.moving(0);
            return;
        }
        ACTION_CIRCLE => {
            u.set_physics_action(0);
            u.arrived_cleared();
            u.drop_unless_exploring();
            u.random_side();
            u.set_height(compound::Height::Here);
            return;
        }
        ACTION_CONTINUE_TO_TAXI
        | ACTION_CONTINUE_TO_CLIMB
        | ACTION_CONTINUE_TO_FLY
        | ACTION_CONTINUE_TO_DESCEND
        | ACTION_CONTINUE_TO_BRAKE
        | ACTION_CONTINUE_TO_WAIT_FOR_LANDING_CLEARANCE => {
            u.continue_flying();
            return;
        }
        ACTION_LAND | ACTION_RECALCULATE_LANDING => {
            u.set_physics_action(0);
            u.set_physics_order(5);
        }
        ACTION_TAKEOFF => {
            u.set_physics_order(5);
            u.return_to_airport();
            u.set_flight_time_stats();
            u.set_ammunition();
        }
        ACTION_DYING => {
            u.death_sound();
            u.set_physics_action(2);
            u.animation(4, false);
            u.drop_path();
            u.death_roll(false);
            return;
        }
        ACTION_PREPARE_TO_MOVE => {
            u.set_physics_action(0);
            u.set_physics_order(5);
            u.drop_path();
            u.air_animal_path();
        }
        _ => {
            base(u);
            return;
        }
    }
    u.animation(0xd, false);
    u.set_height(compound::Height::NextWaypoint);
}

/// `EEUCLandable::ActionChanged`: a plane's taxiing, takeoffs and landings (runway or carrier), landing requests,
/// emergencies, secondary targets, bombing runs, its initial contact and its death; the rest the common handling.
fn landable(u: &mut ActionReads<'_>) {
    let command = u.command();
    match command {
        ACTION_BRAKE => {
            if u.host.carrier_traffic(false) {
                u.approach_carrier(false);
            }
            u.moving(0);
        }
        ACTION_BOARD_TRANSPORT => {
            u.set_physics_action(6);
            if u.host.home_base() {
                u.board_carrier();
            }
        }
        ACTION_CONTINUE_TO_TAXI if u.host.carrier_traffic(true) => {
            u.take_off_from_carrier();
            u.moving(0);
        }
        ACTION_CONTINUE_TO_TAXI
        | ACTION_CONTINUE_TO_CLIMB
        | ACTION_CONTINUE_TO_DESCEND
        | ACTION_CONTINUE_TO_BRAKE
        | ACTION_CONTINUE_TO_WAIT_FOR_LANDING_CLEARANCE => u.continue_flying(),
        ACTION_TAXI | ACTION_CLIMB | ACTION_DESCEND => u.moving(0),
        ACTION_FLY | ACTION_CONTINUE_TO_FLY => {
            if command == ACTION_FLY {
                u.moving(0);
            } else {
                u.continue_flying();
            }
            u.fly_check_path();
        }
        ACTION_EMERGENCY_TAKEOFF => {
            u.set_physics_action(0);
            let airport = u.find_nearest_airport();
            if u.host.waypoints() <= 3 || airport == 0 {
                u.kill(true);
                return;
            }
            u.set_home_base_found(airport);
            u.start_action(ACTION_REQUEST_LANDING);
            u.class_action_changed();
        }
        ACTION_LAND | ACTION_RECALCULATE_LANDING => {
            u.approach_landing(command == ACTION_LAND);
            u.set_physics_action(0);
            u.set_physics_order(5);
            u.animation(0xd, false);
            u.set_height(compound::Height::NextWaypoint);
        }
        ACTION_SEARCH_FOR_SECONDARY_TARGET => {
            u.set_physics_action(6);
            u.secondary_target();
        }
        ACTION_TAKEOFF => {
            u.set_physics_order(5);
            u.takeoff();
        }
        ACTION_REQUEST_LANDING => {
            let result = if u.host.home_base() { u.queue_landing() } else { 9 };
            if result != 0 {
                let airport = u.find_nearest_airport();
                if airport == 0 {
                    u.kill(true);
                } else {
                    u.set_home_base_found(airport);
                    u.start_action(ACTION_REQUEST_LANDING);
                    u.class_action_changed();
                }
            }
            u.clear_heading();
        }
        ACTION_WAIT_FOR_LANDING_CLEARANCE => {
            u.set_physics_action(0);
            u.arrived_cleared();
        }
        ACTION_ATTACK_ENEMY_UNIT | ACTION_FACE_ENEMY_UNIT => {
            // (the attack falls through to facing)
            if command == ACTION_ATTACK_ENEMY_UNIT && u.host.bomber() {
                u.set_commandable(false);
                let goal = u.goal();
                if goal != GOAL_NONE && goal != GOAL_ATTACK_GROUND {
                    u.bomber_ground_goal();
                }
            }
            u.set_physics_order(5);
            base(u);
        }
        ACTION_RUN_FROM_ATTACKER => {
            if u.host.fleeing_bomber_needs_control() {
                u.make_commandable();
            }
            base(u);
        }
        ACTION_INITIAL_ATTACK_STATE => {
            u.initial_attack_height();
            base(u);
        }
        ACTION_CHECK_RANGE | ACTION_SHOULD_I_FOLLOW_ENEMY_UNIT => {
            if u.host.no_heading() {
                u.contact_here(command == ACTION_SHOULD_I_FOLLOW_ENEMY_UNIT);
            }
        }
        ACTION_PREPARE_TO_MOVE => {
            u.set_physics_action(0);
            u.set_physics_order(5);
            u.drop_path();
            if u.host.no_heading() {
                u.contact_here(true);
            }
            u.landable_path();
            u.animation(0xd, false);
            u.set_height(compound::Height::NextWaypoint);
        }
        ACTION_DYING => {
            u.death_sound();
            u.set_physics_action(2);
            u.animation(4, false);
            u.drop_path();
            u.death_roll(true);
        }
        _ => base(u),
    }
}

/// `EEUCAirplane::ActionChanged`: circling (its side, the height here, no heading, a goal other than exploring
/// dropped), the holding pattern over its home airport, circling the controller, the paratroopers' plane off the
/// map; the rest the landable's.
fn airplane(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_CIRCLE => {
            u.set_physics_action(0);
            u.arrived_cleared();
            if u.host.waypoints() > 0 {
                u.drop_path();
            }
            u.circle_side();
            u.set_height(compound::Height::HereAndClearHeading);
            u.drop_unless_exploring();
        }
        ACTION_HOLDING_PATTERN => {
            u.set_physics_action(0);
            u.holding_pattern(false);
        }
        ACTION_CIRCLE_AIRTRAFFIC_CONTROLLER => {
            u.set_physics_action(0);
            u.set_physics_order(0);
            u.arrived_cleared();
        }
        ACTION_SEND_PARATROOPER_PLANE_OFF_MAP => {
            u.fly_off_map();
        }
        _ => landable(u),
    }
}

/// `EEUCPlanetSpaceship::ActionChanged`: circling (a random side), the holding pattern, circling the controller and
/// dying (the sound, falling, the effect) of a planet spaceship; the rest the landable's.
fn planet_spaceship(u: &mut ActionReads<'_>) {
    match u.command() {
        ACTION_CIRCLE => {
            u.set_physics_action(0);
            u.arrived_cleared();
            if u.host.waypoints() > 0 {
                u.drop_path();
            }
            u.random_side();
            u.set_height(compound::Height::HereAndClearHeading);
            u.drop_unless_exploring();
        }
        ACTION_HOLDING_PATTERN => {
            u.set_physics_action(3);
            u.holding_pattern(true);
        }
        ACTION_CIRCLE_AIRTRAFFIC_CONTROLLER => {
            u.set_physics_action(3);
            u.arrived_cleared();
        }
        ACTION_DYING => {
            u.death_sound();
            u.set_physics_action(2);
            u.animation(4, false);
            u.drop_path();
            if u.host.death_effect() {
                u.death_effect();
            }
        }
        _ => landable(u),
    }
}

impl ActionSequence {
    pub(super) fn run<'a>(
        self,
        host: ActionHost<'a>,
        #[cfg(not(test))] owner: &'a dyn crate::world::game_hooks::GameWorld,
        #[cfg(not(test))] random: &'a ee_base::random::RandomStream,
        #[cfg(not(test))] capture: Option<&'a crate::app::capture::Recording>,
        record: &'a mut dyn FnMut() -> Option<EeUnitRecord>,
    ) {
        let mut reads = ActionReads {
            host,
            #[cfg(not(test))]
            owner,
            #[cfg(not(test))]
            random,
            #[cfg(not(test))]
            capture,
            record,
        };
        let u = &mut reads;
        match self {
            ActionSequence::Base => base(u),
            ActionSequence::Land => land(u),
            ActionSequence::Naval | ActionSequence::SubmergedNaval => ship(u),
            ActionSequence::Spaceship => spaceship(u),
            ActionSequence::BasicPriest => basic_priest(u),
            ActionSequence::Citizen => citizen(u),
            ActionSequence::Building => building(u),
            ActionSequence::BuildingPriest => building_priest(u),
            ActionSequence::Gate => gate(u),
            ActionSequence::MiningBuilding => mining_building(u),
            ActionSequence::Helicopter => helicopter(u, Helicopter::Basic),
            ActionSequence::HelicopterTransport => helicopter(u, Helicopter::Transport),
            ActionSequence::HelicopterPriest => helicopter(u, Helicopter::Priest),
            ActionSequence::AirAnimal => air_animal(u),
            ActionSequence::Landable => landable(u),
            ActionSequence::Airplane => airplane(u),
            ActionSequence::PlanetSpaceship => planet_spaceship(u),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    pub(in crate::units) struct Mock {
        pub(super) face_yaw: bool,
        pub(super) airport: u64,
        pub(super) animation: u32,
        pub(super) attack_frame_set: u32,
        pub(super) swimming: bool,
        pub(super) land_building: bool,
        pub(super) class_armed: bool,
        pub(super) fire_over_walls: bool,
        pub(super) random: f32,
        pub(super) random_reads: usize,
        pub(super) is_wall: bool,
        pub(super) rotting_time: i32,
        pub(super) path_attempts_exceeded: bool,
        pub(super) class_resource_amount: i32,
        pub(super) no_heading: bool,
        pub(super) world_clearing: bool,
        pub(super) queued_goals: bool,
        pub(super) queued_goals_reads: usize,
        pub(super) death_effect: bool,
        pub(super) death_sound: bool,
        pub(super) blood_stain: bool,
        pub(super) domains: u8,
        pub(super) category: u32,
        pub(super) container: bool,
        pub(super) resource_amount: i32,
        pub(super) is_human: bool,
        pub(super) build_queue_empty: bool,
        pub(super) aircraft_carrier: bool,
        pub(super) exiting_unit: i32,
        pub(super) air_traffic_type: i32,
        pub(super) waypoints: usize,
        pub(super) home_base: bool,
        pub(super) clearance_granted: bool,
        pub(super) bomber: bool,
        pub(super) commandable: bool,
        pub(super) command: u32,
        pub(super) goal_kind: i32,
        pub(super) unit_type: u32,
        pub(super) herd: bool,
        pub(super) game_time: i32,
        pub(super) gather_time_2: i32,
        pub(super) gather_time_2_reads: usize,
        pub(super) conversion_start: u32,
        pub(super) flight_time: i32,
        pub(super) has_next_part: bool,
        pub(super) healee: Option<u64>,
        pub(super) log: Vec<(ActionNote, i64, i64)>,
    }
    impl Mock {
        pub(super) fn outside_attack_animation(&mut self) -> bool {
            self.animation != self.attack_frame_set
        }
        pub(super) fn can_idle_armed(&mut self) -> bool {
            !self.land_building || self.class_armed
        }
        pub(super) fn carrier_traffic(&mut self, require_clearance: bool) -> bool {
            matches!(self.air_traffic_type, 2 | 4) && (!require_clearance || self.clearance_granted)
        }
        pub(super) fn fleeing_bomber_needs_control(&mut self) -> bool {
            self.bomber && !self.commandable && self.flight_time != 0
        }
        pub(super) fn pending_conversion_time(&mut self) -> Option<i32> {
            (self.conversion_start == 0).then_some(self.game_time)
        }
        pub(super) fn animation(&mut self) -> u32 {
            self.animation
        }
        pub(super) fn swimming(&mut self) -> bool {
            self.swimming
        }
        pub(super) fn fire_over_walls(&mut self) -> bool {
            self.fire_over_walls
        }
        pub(super) fn random(&mut self) -> f32 {
            self.random_reads += 1;
            self.random
        }
        pub(super) fn is_wall(&mut self) -> bool {
            self.is_wall
        }
        pub(super) fn rotting_time(&mut self) -> i32 {
            self.rotting_time
        }
        pub(super) fn path_attempts_exceeded(&mut self) -> bool {
            self.path_attempts_exceeded
        }
        pub(super) fn class_resource_amount(&mut self) -> i32 {
            self.class_resource_amount
        }
        pub(super) fn no_heading(&mut self) -> bool {
            self.no_heading
        }
        pub(super) fn world_clearing(&mut self) -> bool {
            self.world_clearing
        }
        pub(super) fn queued_goals(&mut self) -> bool {
            self.queued_goals_reads += 1;
            self.queued_goals
        }
        pub(super) fn death_effect(&mut self) -> bool {
            self.death_effect
        }
        pub(super) fn death_sound(&mut self) -> bool {
            self.death_sound
        }
        pub(super) fn blood_stain(&mut self) -> bool {
            self.blood_stain
        }
        pub(super) fn domains(&mut self) -> u8 {
            self.domains
        }
        pub(super) fn category(&mut self) -> u32 {
            self.category
        }
        pub(super) fn container(&mut self) -> bool {
            self.container
        }
        pub(super) fn resource_amount(&mut self) -> i32 {
            self.resource_amount
        }
        pub(super) fn is_human(&mut self) -> bool {
            self.is_human
        }
        pub(super) fn build_queue_empty(&mut self) -> bool {
            self.build_queue_empty
        }
        pub(super) fn aircraft_carrier(&mut self) -> bool {
            self.aircraft_carrier
        }
        pub(super) fn exiting_unit(&mut self) -> i32 {
            self.exiting_unit
        }
        pub(super) fn waypoints(&mut self) -> usize {
            self.waypoints
        }
        pub(super) fn home_base(&mut self) -> bool {
            self.home_base
        }
        pub(super) fn bomber(&mut self) -> bool {
            self.bomber
        }
        pub(super) fn command(&mut self) -> u32 {
            self.command
        }
        pub(super) fn goal_kind(&mut self) -> i32 {
            self.goal_kind
        }
        pub(super) fn unit_type(&mut self) -> u32 {
            self.unit_type
        }
        pub(super) fn herd(&mut self) -> bool {
            self.herd
        }
        pub(super) fn gather_time_2(&mut self) -> i32 {
            self.gather_time_2_reads += 1;
            self.gather_time_2
        }
        pub(super) fn has_next_part(&mut self) -> bool {
            self.has_next_part
        }
    }
    fn unit(command: u32) -> Mock {
        Mock { command, goal_kind: GOAL_NONE, ..Default::default() }
    }
    fn run(kind: ActionSequence, m: &mut Mock) -> Vec<(ActionNote, i64, i64)> {
        kind.run(m, &mut || None);
        m.log.clone()
    }

    fn ops(log: &[(ActionNote, i64, i64)]) -> Vec<ActionNote> {
        log.iter().map(|l| l.0).collect()
    }

    #[test]
    fn unhandled_commands_skip_the_start_time() {
        let mut m = unit(12345);
        m.goal_kind = GOAL_LOCATION;
        assert_eq!(ops(&run(ActionSequence::Base, &mut m)), vec![ActionNote::ReleaseHealEffect]);
        // a handled one with a goal restarts it, not while the world is cleared
        let mut m = unit(ACTION_SPECIAL_LOCATION);
        m.goal_kind = GOAL_LOCATION;
        assert_eq!(
            ops(&run(ActionSequence::Base, &mut m)),
            vec![ActionNote::ReleaseHealEffect, ActionNote::GoalStartTime]
        );
        m.log.clear();
        m.world_clearing = true;
        assert_eq!(ops(&run(ActionSequence::Base, &mut m)), vec![ActionNote::ReleaseHealEffect]);
    }

    #[test]
    fn idle() {
        // a soldier not idling: the draw picks stance 8, then the hold's draw
        let mut m = unit(ACTION_IDLE);
        m.random = 0.75;
        m.domains = 4;
        let log = run(ActionSequence::Base, &mut m);
        assert_eq!(
            log,
            vec![
                (ActionNote::ReleaseHealEffect, 0, 0),
                (ActionNote::SetPhysicsAction, 3, 0),
                (ActionNote::SetNextTriggerTime, -1, 0),
                (ActionNote::SetAnimation, 8, 0),
                (ActionNote::PauseAnimation, 0, 0),
                (ActionNote::RandomAnimationTime, 0, 0),
                (ActionNote::DropPath, 0, 0),
                (ActionNote::UpdateWaterState, 0, 0),
                (ActionNote::UnitGoalDone, 0, 0),
                (ActionNote::ClearGoals, 0, 0),
                (ActionNote::ClearHeading, 0, 0),
                (ActionNote::CancelPaths, 0, 0),
            ]
        );
        // the draw is made once, after the stance tests
        assert_eq!(m.random_reads, 1);
        // a land unit (kMovementLand 2) has no water state
        let mut m = unit(ACTION_IDLE);
        m.domains = 2;
        assert!(!ops(&run(ActionSequence::Base, &mut m)).contains(&ActionNote::UpdateWaterState));
        // below 0.5 or firing over walls: stance 7
        let mut m = unit(ACTION_IDLE);
        m.random = 0.25;
        assert!(run(ActionSequence::Base, &mut m).contains(&(ActionNote::SetAnimation, 7, 0)));
        // already in stance 7, or 8 without firing over walls, or an unarmed land building: no stance, no draw
        for (animation, land_building) in [(7, false), (8, false), (0, true)] {
            let mut m = unit(ACTION_IDLE);
            m.animation = animation;
            m.land_building = land_building;
            let log = run(ActionSequence::Base, &mut m);
            assert!(!ops(&log).contains(&ActionNote::SetAnimation));
            assert_eq!(m.random_reads, 0);
        }
        // a swimmer swims; a citizen with queued goals in a container keeps them; a goal: no paths cancelled
        let mut m = unit(ACTION_IDLE);
        m.swimming = true;
        m.category = CATEGORY_NAVAL_CITIZEN;
        m.container = true;
        m.queued_goals = true;
        m.goal_kind = GOAL_PATROL;
        let log = run(ActionSequence::Base, &mut m);
        assert!(log.contains(&(ActionNote::SetAnimation, 2, 0)));
        assert!(!ops(&log).contains(&ActionNote::ClearGoals));
        assert!(!ops(&log).contains(&ActionNote::CancelPaths));
        assert_eq!(*ops(&log).last().unwrap(), ActionNote::GoalStartTime);
    }

    #[test]
    fn rotting_dying_and_killing() {
        let mut m = unit(ACTION_RESOURCES_ROTTING);
        m.has_next_part = true;
        assert_eq!(
            run(ActionSequence::Base, &mut m)[1..].to_vec(),
            vec![
                (ActionNote::SetPhysicsAction, 6, 0),
                (ActionNote::SetAnimation, 5, 0),
                (ActionNote::SetRotting, 0, 0),
                (ActionNote::ClearGoals, 0, 0),
                (ActionNote::NextPartAction, i64::from(ACTION_RESOURCES_ROTTING), 0),
            ]
        );
        let mut m = unit(ACTION_RESOURCES_ROTTING);
        m.is_wall = true;
        assert!(!ops(&run(ActionSequence::Base, &mut m)).contains(&ActionNote::SetAnimation));
        let mut m = unit(ACTION_UNIT_ROTTING);
        m.rotting_time = 30_000;
        assert_eq!(
            run(ActionSequence::Base, &mut m)[1..].to_vec(),
            vec![(ActionNote::Deselect, 0, 0), (ActionNote::SetRotting, 30_000, 0)]
        );
        assert_eq!(run(ActionSequence::Base, &mut unit(ACTION_KILL))[1], (ActionNote::Kill, 1, 0));
        assert_eq!(run(ActionSequence::Base, &mut unit(ACTION_KILL_SILENTLY))[1], (ActionNote::Kill, 0, 0));
        assert_eq!(
            ops(&run(ActionSequence::Base, &mut unit(ACTION_DEAD))),
            vec![ActionNote::ReleaseHealEffect, ActionNote::SetPhysicsAction, ActionNote::KillUnitAndParts]
        );
        let mut m = unit(ACTION_PREPARE_TO_MOVE);
        assert_eq!(ops(&run(ActionSequence::Base, &mut m))[1], ActionNote::PathToGoal);
        let mut m = unit(ACTION_PREPARE_TO_MOVE);
        m.path_attempts_exceeded = true;
        assert_eq!(ops(&run(ActionSequence::Base, &mut m))[1], ActionNote::StartIdle);
    }

    #[test]
    fn moving_and_turning() {
        // advancing: a citizen carrying resources of an empty class walks loaded
        let mut m = unit(ACTION_ADVANCE);
        m.category = CATEGORY_LAND_CITIZEN;
        m.resource_amount = 5;
        assert_eq!(
            run(ActionSequence::Base, &mut m)[1..].to_vec(),
            vec![
                (ActionNote::SetPhysicsAction, 0, 0),
                (ActionNote::ClearArrived, 0, 0),
                (ActionNote::SetAnimation, 2, 0)
            ]
        );
        m.log.clear();
        m.class_resource_amount = 10;
        assert!(run(ActionSequence::Base, &mut m).contains(&(ActionNote::SetAnimation, 0xd, 0)));
        // turning: the location goal's yaw ends it; a carrier already walking loaded falls to the next tests
        let mut m = unit(ACTION_TURN_TO_UNIT_FACING);
        m.goal_kind = GOAL_LOCATION;
        m.face_yaw = true;
        assert_eq!(
            ops(&run(ActionSequence::Base, &mut m)),
            vec![ActionNote::ReleaseHealEffect, ActionNote::FaceYaw, ActionNote::GoalStartTime]
        );
        let mut m = unit(ACTION_TURN_TO_UNIT_FACING);
        m.category = CATEGORY_LAND_CITIZEN;
        m.resource_amount = 5;
        m.animation = 2;
        let log = run(ActionSequence::Base, &mut m);
        assert_eq!(log[1], (ActionNote::SetPhysicsAction, 5, 0));
        assert!(log.contains(&(ActionNote::SetAnimation, 0xd, 0)));
        let mut m = unit(ACTION_TURN_TO_UNIT_FACING);
        m.animation = 0xd;
        assert!(!ops(&run(ActionSequence::Base, &mut m)).contains(&ActionNote::SetAnimation));
        // waiting to reload on the ground, not in the attack set: stop and stand
        let mut m = unit(ACTION_WAIT_FOR_RELOAD);
        m.animation = 3;
        m.attack_frame_set = 6;
        assert_eq!(
            run(ActionSequence::Base, &mut m)[1..].to_vec(),
            vec![(ActionNote::SetPhysicsAction, 3, 0), (ActionNote::SetAnimation, 0, 1)]
        );
        let mut m = unit(ACTION_WAIT_FOR_RELOAD);
        m.domains = MOVEMENT_AIR;
        assert_eq!(run(ActionSequence::Base, &mut m).len(), 1);
    }

    #[test]
    fn goals_contacts_and_healing() {
        // returning to the contact location behind a patrol
        let mut m = unit(ACTION_RETURN_TO_INITIAL_CONTACT_LOCATION);
        m.goal_kind = GOAL_PATROL;
        assert_eq!(
            run(ActionSequence::Base, &mut m)[1..].to_vec(),
            vec![
                (ActionNote::ReturnToContact, 1, 0),
                (ActionNote::SetTargetSearchTimer, 0, 0),
                (ActionNote::GoalStartTime, 0, 0)
            ]
        );
        // a healer finding a healee: the heal goal in front of an attack goal
        let mut m = unit(ACTION_LOOK_FOR_HEALEE);
        m.healee = Some(1);
        assert_eq!(
            ops(&run(ActionSequence::Base, &mut m))[1..].to_vec(),
            vec![ActionNote::FindHealee, ActionNote::SetHealGoal, ActionNote::ResetHealSearch]
        );
        let mut m = unit(ACTION_LOOK_FOR_HEALEE);
        assert!(!ops(&run(ActionSequence::Base, &mut m)).contains(&ActionNote::SetHealGoal));
        // the contact location only without a heading
        let mut m = unit(ACTION_CHECK_RANGE);
        assert_eq!(run(ActionSequence::Base, &mut m).len(), 1);
        m.no_heading = true;
        assert_eq!(*ops(&run(ActionSequence::Base, &mut m)).last().unwrap(), ActionNote::ContactCheckRange);
        // the goal steps: only with a goal
        let mut m = unit(ACTION_UNLOAD_TRANSPORT);
        assert_eq!(run(ActionSequence::Base, &mut m).len(), 1);
        m.log.clear();
        m.goal_kind = 7;
        assert_eq!(
            ops(&run(ActionSequence::Base, &mut m))[1..].to_vec(),
            vec![ActionNote::GoalStep, ActionNote::GoalStartTime]
        );
        // the herd's retaliation needs a herd
        let mut m = unit(ACTION_ANIMAL_RETALIATION);
        assert_eq!(run(ActionSequence::Base, &mut m).len(), 1);
        m.log.clear();
        m.herd = true;
        assert_eq!(ops(&run(ActionSequence::Base, &mut m))[1], ActionNote::HerdUnitHit);
    }

    #[test]
    fn signed_times_survive_the_action_trace() {
        let mut priest = unit(ACTION_CONVERT_ENEMY_UNIT);
        priest.game_time = i32::MIN;
        assert!(run(ActionSequence::BasicPriest, &mut priest).contains(&(
            ActionNote::SetConversionStart,
            -2_147_483_648,
            0
        )));

        let mut mine = unit(ACTION_GATHER_RESOURCE);
        mine.gather_time_2 = -1;
        assert_eq!(run(ActionSequence::MiningBuilding, &mut mine), [(ActionNote::SetWorkTimer, -1, 0)]);
    }

    #[test]
    fn the_overrides() {
        // a radio man calls the plane, then the common handling
        let mut m = unit(ACTION_SPECIAL_LOCATION);
        m.unit_type = UNIT_TYPE_RADIO_MAN;
        assert_eq!(
            ops(&run(ActionSequence::Land, &mut m)),
            vec![
                ActionNote::SetPhysicsAction,
                ActionNote::SetAnimation,
                ActionNote::CallParatroopPlane,
                ActionNote::ReleaseHealEffect
            ]
        );
        let mut m = unit(ACTION_RESOURCES_ROTTING);
        m.blood_stain = true;
        assert_eq!(ops(&run(ActionSequence::Land, &mut m))[0], ActionNote::PlaceTrackDecal);
        // a dying ship sinks; a dying spaceship plays its sound before its effect
        let mut m = unit(ACTION_DYING);
        m.death_effect = true;
        m.death_sound = true;
        assert_eq!(
            run(ActionSequence::Naval, &mut m),
            vec![
                (ActionNote::DeathEffect, 0, 0),
                (ActionNote::DeathSound, 0, 0),
                (ActionNote::SetPhysicsAction, 2, 0),
                (ActionNote::Stop, 0, 0),
                (ActionNote::SetAnimation, 4, 0),
                (ActionNote::DropPath, 0, 0)
            ]
        );
        m.log.clear();
        assert_eq!(
            ops(&run(ActionSequence::Spaceship, &mut m))[..2].to_vec(),
            vec![ActionNote::DeathSound, ActionNote::DeathEffect]
        );
        assert_eq!(ops(&run(ActionSequence::SubmergedNaval, &mut unit(ACTION_KILL)))[0], ActionNote::ReleaseHealEffect);
        let mut m = unit(ACTION_IDLE);
        m.animation = 7;
        assert_eq!(*run(ActionSequence::Spaceship, &mut m).last().unwrap(), (ActionNote::SetAnimation, 0xd, 0));
        // a priest converting starts its conversion once
        let mut m = unit(ACTION_CONVERT_ENEMY_UNIT);
        m.game_time = 5000;
        assert_eq!(
            run(ActionSequence::BasicPriest, &mut m)[3..].to_vec(),
            vec![
                (ActionNote::SetPhysicsAction, 1, 0),
                (ActionNote::SetTargetSearchTimer, 0, 0),
                (ActionNote::SetAnimation, 9, 0),
                (ActionNote::SetConversionStart, 5000, 0),
                (ActionNote::SetWorkTimer, 0, 0),
                (ActionNote::DropPath, 0, 0)
            ]
        );
        let mut m = unit(ACTION_CONVERT_ENEMY_UNIT);
        m.conversion_start = 4000;
        assert!(!ops(&run(ActionSequence::BasicPriest, &mut m)).contains(&ActionNote::SetWorkTimer));
        let mut m = unit(ACTION_WAIT_FOR_RELOAD);
        assert_eq!(run(ActionSequence::BasicPriest, &mut m).len(), 4);
    }

    #[test]
    fn the_stats_reads_come_from_the_record() {
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mCanFireOverWalls = true;
        stats.fields.mGatherTimes[2] = 1234;
        let object = std::ptr::from_ref(&*stats) as u64;
        let record = EeUnitRecord {
            command: i64::from(ACTION_GATHER_RESOURCE),
            goal_kind: -1,
            stats: object,
            ..Default::default()
        };
        // the mine's work timer: the record's gather time, not the host's (0)
        let mut m = unit(ACTION_GATHER_RESOURCE);
        ActionSequence::MiningBuilding.run(&mut m, &mut || Some(record));
        assert_eq!(m.log, vec![(ActionNote::SetWorkTimer, 1234, 0)]);
        assert_eq!(m.gather_time_2_reads, 0);
        // idling with fire over walls (the record's): stance 7 whatever the draw
        let mut m = unit(ACTION_IDLE);
        m.random = 0.75;
        let idle = EeUnitRecord { command: i64::from(ACTION_IDLE), ..record };
        ActionSequence::Base.run(&mut m, &mut || Some(idle));
        assert!(m.log.contains(&(ActionNote::SetAnimation, 7, 0)));
        drop(stats);
    }

    #[test]
    fn the_queued_goals_come_from_the_queues() {
        // a citizen in a container with two queued goals keeps them when it idles (its queue 0)
        use crate::units::{goals, rec};
        let mut citizen = Box::new(crate::world::unit::Unit::new(true));
        goals::resize_unit_goal_queues(&mut citizen, 1);
        citizen.owned_goal_queue_mut(0).unwrap().goals.extend([1, 2]);
        let (id, object) = rec::with_units_mut(|units| units.insert(citizen, false));
        let record = EeUnitRecord {
            object,
            command: i64::from(ACTION_IDLE),
            goal_kind: -1,
            category: i64::from(CATEGORY_LAND_CITIZEN),
            container: 1,
            ..Default::default()
        };
        let mut m = unit(ACTION_IDLE);
        ActionSequence::Base.run(&mut m, &mut || Some(record));
        assert!(!ops(&m.log).contains(&ActionNote::ClearGoals));
        assert_eq!(m.queued_goals_reads, 0);
        // one goal: cleared
        assert_eq!(goals::fixture_queue(object, 0, |q| q.goals.pop()), Some(Some(2)));
        let mut m = unit(ACTION_IDLE);
        ActionSequence::Base.run(&mut m, &mut || Some(record));
        assert!(ops(&m.log).contains(&ActionNote::ClearGoals));
        assert_eq!(m.queued_goals_reads, 0);
        assert!(rec::with_units_mut(|units| units.remove(id)).is_some());
        assert_eq!(goals::queue_len(object, 0), None);
        // Without an arena queue the action must ask its host.
        let mut m = unit(ACTION_IDLE);
        m.queued_goals = true;
        ActionSequence::Base.run(&mut m, &mut || Some(record));
        assert_eq!(m.queued_goals_reads, 1);
        assert!(!ops(&m.log).contains(&ActionNote::ClearGoals));
    }

    #[test]
    fn the_citizen() {
        // a work action steps the goal and ends (no common handling)
        let mut m = unit(ACTION_GATHER_RESOURCE);
        m.goal_kind = 6;
        assert_eq!(ops(&run(ActionSequence::Citizen, &mut m)), vec![ActionNote::GoalStep]);
        assert!(run(ActionSequence::Citizen, &mut unit(ACTION_MOVE_TO_REPAIR_SITE)).is_empty());
        // the storage search with no goal and a load: the new storage flag
        let mut m = unit(ACTION_FIND_NEW_STORAGE);
        m.resource_amount = 3;
        assert_eq!(run(ActionSequence::Citizen, &mut m), vec![(ActionNote::FindStorageGoal, 1, 0)]);
        let mut m = unit(ACTION_FIND_STORAGE);
        m.resource_amount = 3;
        assert_eq!(run(ActionSequence::Citizen, &mut m), vec![(ActionNote::FindStorageGoal, 0, 0)]);
        assert!(run(ActionSequence::Citizen, &mut unit(ACTION_FIND_STORAGE)).is_empty());
        // the smart task: a human's goal only
        let mut m = unit(ACTION_TASK_SMART_CITIZEN);
        m.goal_kind = 4;
        assert!(run(ActionSequence::Citizen, &mut m).is_empty());
        m.is_human = true;
        assert_eq!(ops(&run(ActionSequence::Citizen, &mut m)), vec![ActionNote::GoalStep]);
        // rotting: the decal, the load emptied, then the common handling
        let mut m = unit(ACTION_RESOURCES_ROTTING);
        m.blood_stain = true;
        assert_eq!(
            ops(&run(ActionSequence::Citizen, &mut m))[..3].to_vec(),
            vec![ActionNote::PlaceTrackDecal, ActionNote::SetResourceAmount, ActionNote::ReleaseHealEffect]
        );
        // idling with an empty build queue
        let mut m = unit(ACTION_IDLE);
        m.build_queue_empty = true;
        assert_eq!(
            ops(&run(ActionSequence::Citizen, &mut m))[..3].to_vec(),
            vec![ActionNote::SetProductionTime, ActionNote::ClearShiftQueued, ActionNote::ReleaseHealEffect]
        );
    }

    #[test]
    fn the_buildings() {
        assert_eq!(
            ops(&run(ActionSequence::Building, &mut unit(ACTION_SEARCH_FOR_SECONDARY_TARGET))),
            vec![ActionNote::RetargetNearestBuilding]
        );
        assert!(run(ActionSequence::Building, &mut unit(ACTION_TRACK_ENEMY_UNIT)).is_empty());
        // dying: the load, the next part, then the common handling
        let mut m = unit(ACTION_DYING);
        m.has_next_part = true;
        assert_eq!(
            run(ActionSequence::Building, &mut m)[..3].to_vec(),
            vec![
                (ActionNote::SetResourceAmount, 0, 0),
                (ActionNote::NextPartAction, i64::from(ACTION_DYING), 0),
                (ActionNote::ReleaseHealEffect, 0, 0)
            ]
        );
        // moving: carriers only
        assert!(run(ActionSequence::Building, &mut unit(ACTION_PREPARE_TO_MOVE)).is_empty());
        let mut m = unit(ACTION_PREPARE_TO_MOVE);
        m.unit_type = UNIT_TYPE_SP15_SPACE_CARRIER;
        assert_eq!(
            ops(&run(ActionSequence::Building, &mut m))[..2].to_vec(),
            vec![ActionNote::ReleaseHealEffect, ActionNote::PathToGoal]
        );
        // the airport
        assert_eq!(
            run(ActionSequence::Building, &mut unit(ACTION_AIRPORT_OPEN)),
            vec![(ActionNote::SetExitingUnit, -1, 0)]
        );
        let mut m = unit(ACTION_WAIT_FOR_TAKEOFF_CLEARANCE);
        m.exiting_unit = -1;
        assert!(run(ActionSequence::Building, &mut m).is_empty());
        m.exiting_unit = 7;
        assert_eq!(ops(&run(ActionSequence::Building, &mut m)), vec![ActionNote::QueueTakeoff]);
        // the temple: a building's action as a building, the rest as a priest
        assert_eq!(
            ops(&run(ActionSequence::BuildingPriest, &mut unit(ACTION_LAUNCH_NEXT_AIRPLANE))),
            vec![ActionNote::ReleaseUnit]
        );
        assert_eq!(
            ops(&run(ActionSequence::BuildingPriest, &mut unit(ACTION_WAIT_FOR_RELOAD)))[0],
            ActionNote::ReleaseConversionEffect
        );
        // the gate: moving pieces with the sound; other actions as a building
        assert_eq!(
            run(ActionSequence::Gate, &mut unit(ACTION_OPENING)),
            vec![(ActionNote::GateSound, 0, 0), (ActionNote::GatePartsAction, i64::from(ACTION_OPENING), 0)]
        );
        assert_eq!(
            run(ActionSequence::Gate, &mut unit(ACTION_CLOSED)),
            vec![(ActionNote::GatePartsAction, i64::from(ACTION_CLOSED), 0)]
        );
        assert!(run(ActionSequence::Gate, &mut unit(ACTION_TRACK_ENEMY_UNIT)).is_empty());
        // the mine: gathering's work timer
        let mut m = unit(ACTION_GATHER_RESOURCE);
        m.gather_time_2 = 2500;
        assert_eq!(run(ActionSequence::MiningBuilding, &mut m), vec![(ActionNote::SetWorkTimer, 2500, 0)]);
    }

    #[test]
    fn the_helicopters() {
        let mut m = unit(ACTION_DYING);
        m.death_sound = true;
        assert_eq!(
            run(ActionSequence::Helicopter, &mut m),
            vec![
                (ActionNote::DeathSound, 0, 0),
                (ActionNote::SetPhysicsAction, 2, 0),
                (ActionNote::SetAnimation, 0xd, 0),
                (ActionNote::DropPath, 0, 0)
            ]
        );
        for (kind, variant) in [
            (ActionSequence::Helicopter, 0),
            (ActionSequence::HelicopterTransport, 1),
            (ActionSequence::HelicopterPriest, 2),
        ] {
            assert_eq!(
                run(kind, &mut unit(ACTION_PREPARE_TO_MOVE)),
                vec![
                    (ActionNote::SetPhysicsAction, 6, 0),
                    (ActionNote::DropPath, 0, 0),
                    (ActionNote::HelicopterPath, variant, 0),
                    (ActionNote::SetAnimation, 0xd, 0)
                ]
            );
        }
        // idling: the common handling, then flying; others: the common (the priest's) handling only
        let mut m = unit(ACTION_IDLE);
        m.animation = 7;
        assert_eq!(*run(ActionSequence::HelicopterPriest, &mut m).last().unwrap(), (ActionNote::SetAnimation, 0xd, 0));
        assert_eq!(ops(&run(ActionSequence::Helicopter, &mut unit(ACTION_KILL)))[0], ActionNote::ReleaseHealEffect);
        assert_eq!(
            ops(&run(ActionSequence::HelicopterPriest, &mut unit(ACTION_KILL)))[0],
            ActionNote::ReleaseConversionEffect
        );
    }

    #[test]
    fn the_air_animal() {
        // circling: the goal dropped unless exploring, the side by the draw, the height
        let mut m = unit(ACTION_CIRCLE);
        m.goal_kind = GOAL_PATROL;
        m.random = 0.75;
        assert_eq!(
            run(ActionSequence::AirAnimal, &mut m),
            vec![
                (ActionNote::SetPhysicsAction, 0, 0),
                (ActionNote::ClearArrived, 0, 0),
                (ActionNote::ClearF220, 0, 0),
                (ActionNote::ClearGoals, 0, 0),
                (ActionNote::SetPhysicsOrder, 1, 0),
                (ActionNote::HeightHere, 0, 0)
            ]
        );
        let mut m = unit(ACTION_CIRCLE);
        m.goal_kind = GOAL_EXPLORE;
        assert!(!ops(&run(ActionSequence::AirAnimal, &mut m)).contains(&ActionNote::ClearGoals));
        // taking off: then flying and the waypoint's height
        assert_eq!(
            ops(&run(ActionSequence::AirAnimal, &mut unit(ACTION_TAKEOFF))),
            vec![
                ActionNote::SetPhysicsOrder,
                ActionNote::ReturnToAirport,
                ActionNote::SetFlightTimeStats,
                ActionNote::SetAmmunition,
                ActionNote::SetAnimation,
                ActionNote::HeightAtNextWaypoint
            ]
        );
        assert_eq!(
            *run(ActionSequence::AirAnimal, &mut unit(ACTION_DYING)).last().unwrap(),
            (ActionNote::DeathRoll, 0, 0)
        );
        assert_eq!(
            ops(&run(ActionSequence::AirAnimal, &mut unit(ACTION_CONTINUE_TO_BRAKE))),
            vec![ActionNote::SetPhysicsOrder, ActionNote::UnitNextWaypoint]
        );
        assert_eq!(ops(&run(ActionSequence::AirAnimal, &mut unit(ACTION_KILL)))[0], ActionNote::ReleaseHealEffect);
    }

    #[test]
    fn the_landable() {
        // braking on a carrier approaches it first
        let mut m = unit(ACTION_BRAKE);
        m.air_traffic_type = 4;
        assert_eq!(run(ActionSequence::Landable, &mut m)[0], (ActionNote::ApproachCarrier, 0, 0));
        // taxiing: a cleared carrier plane takes off, else the next waypoint
        let mut m = unit(ACTION_CONTINUE_TO_TAXI);
        m.air_traffic_type = 2;
        assert_eq!(
            ops(&run(ActionSequence::Landable, &mut m)),
            vec![ActionNote::SetPhysicsOrder, ActionNote::UnitNextWaypoint]
        );
        m.log.clear();
        m.clearance_granted = true;
        assert_eq!(ops(&run(ActionSequence::Landable, &mut m))[0], ActionNote::TakeOffFromCarrier);
        // an emergency: killed with few waypoints or no airport, else a landing request handled again
        let mut m = unit(ACTION_EMERGENCY_TAKEOFF);
        m.airport = 1;
        m.waypoints = 3;
        assert_eq!(*run(ActionSequence::Landable, &mut m).last().unwrap(), (ActionNote::Kill, 1, 0));
        m.log.clear();
        m.waypoints = 4;
        assert_eq!(
            run(ActionSequence::Landable, &mut m)[2..].to_vec(),
            vec![
                (ActionNote::SetHomeBaseFound, 0, 0),
                (ActionNote::StartAction, i64::from(ACTION_REQUEST_LANDING), 0),
                (ActionNote::ClassActionChanged, 0, 0)
            ]
        );
        // a landing request: no home base is a refusal (9); then the nearest airport or death; no heading after
        let mut m = unit(ACTION_REQUEST_LANDING);
        assert_eq!(
            run(ActionSequence::Landable, &mut m),
            vec![(ActionNote::FindNearestAirport, 0, 0), (ActionNote::Kill, 1, 0), (ActionNote::ClearHeading, 0, 0)]
        );
        let mut m = unit(ACTION_REQUEST_LANDING);
        m.home_base = true;
        assert_eq!(
            ops(&run(ActionSequence::Landable, &mut m)),
            vec![ActionNote::QueueLanding, ActionNote::ClearHeading]
        );
        // a bomber's attack: not commandable, a ground goal, then facing's order and the common handling
        let mut m = unit(ACTION_ATTACK_ENEMY_UNIT);
        m.bomber = true;
        m.goal_kind = 2;
        assert_eq!(
            ops(&run(ActionSequence::Landable, &mut m))[..4].to_vec(),
            vec![
                ActionNote::SetCommandable,
                ActionNote::BomberGroundGoal,
                ActionNote::SetPhysicsOrder,
                ActionNote::ReleaseHealEffect
            ]
        );
        let mut m = unit(ACTION_FACE_ENEMY_UNIT);
        m.bomber = true;
        assert_eq!(ops(&run(ActionSequence::Landable, &mut m))[0], ActionNote::SetPhysicsOrder);
        // running: a flying bomber becomes commandable
        let mut m = unit(ACTION_RUN_FROM_ATTACKER);
        m.bomber = true;
        m.flight_time = 100;
        assert_eq!(ops(&run(ActionSequence::Landable, &mut m))[0], ActionNote::MakeCommandable);
        // the contact: only without a heading, no common handling
        assert!(run(ActionSequence::Landable, &mut unit(ACTION_CHECK_RANGE)).is_empty());
        let mut m = unit(ACTION_SHOULD_I_FOLLOW_ENEMY_UNIT);
        m.no_heading = true;
        assert_eq!(run(ActionSequence::Landable, &mut m), vec![(ActionNote::ContactHere, 1, 0)]);
        // moving: the contact, the path, flying, the height
        let mut m = unit(ACTION_PREPARE_TO_MOVE);
        m.no_heading = true;
        assert_eq!(
            ops(&run(ActionSequence::Landable, &mut m)),
            vec![
                ActionNote::SetPhysicsAction,
                ActionNote::SetPhysicsOrder,
                ActionNote::DropPath,
                ActionNote::ContactHere,
                ActionNote::LandablePath,
                ActionNote::SetAnimation,
                ActionNote::HeightAtNextWaypoint
            ]
        );
        assert_eq!(run(ActionSequence::Landable, &mut unit(ACTION_LAND))[0], (ActionNote::ApproachLanding, 1, 0));
        assert_eq!(
            *run(ActionSequence::Landable, &mut unit(ACTION_DYING)).last().unwrap(),
            (ActionNote::DeathRoll, 1, 0)
        );
        assert_eq!(ops(&run(ActionSequence::Landable, &mut unit(ACTION_IDLE)))[0], ActionNote::ReleaseHealEffect);
    }

    #[test]
    fn the_planes() {
        // the airplane circles to its side; the planet spaceship by a draw
        let mut m = unit(ACTION_CIRCLE);
        m.waypoints = 2;
        assert_eq!(
            ops(&run(ActionSequence::Airplane, &mut m)),
            vec![
                ActionNote::SetPhysicsAction,
                ActionNote::ClearArrived,
                ActionNote::ClearF220,
                ActionNote::DropPath,
                ActionNote::CircleSide,
                ActionNote::HeightHere,
                ActionNote::ClearHeading
            ]
        );
        let mut m = unit(ACTION_CIRCLE);
        m.random = 0.25;
        assert!(run(ActionSequence::PlanetSpaceship, &mut m).contains(&(ActionNote::SetPhysicsOrder, 0, 0)));
        assert_eq!(
            run(ActionSequence::Airplane, &mut unit(ACTION_HOLDING_PATTERN)),
            vec![(ActionNote::SetPhysicsAction, 0, 0), (ActionNote::HoldingPattern, 0, 0)]
        );
        assert_eq!(
            run(ActionSequence::PlanetSpaceship, &mut unit(ACTION_HOLDING_PATTERN)),
            vec![(ActionNote::SetPhysicsAction, 3, 0), (ActionNote::HoldingPattern, 1, 0)]
        );
        assert_eq!(
            run(ActionSequence::Airplane, &mut unit(ACTION_CIRCLE_AIRTRAFFIC_CONTROLLER))[..2].to_vec(),
            vec![(ActionNote::SetPhysicsAction, 0, 0), (ActionNote::SetPhysicsOrder, 0, 0)]
        );
        assert_eq!(
            ops(&run(ActionSequence::Airplane, &mut unit(ACTION_SEND_PARATROOPER_PLANE_OFF_MAP))),
            vec![ActionNote::FlyOffMap]
        );
        // a dying planet spaceship: the sound first, the effect last; the rest the landable's
        let mut m = unit(ACTION_DYING);
        m.death_sound = true;
        m.death_effect = true;
        let log = ops(&run(ActionSequence::PlanetSpaceship, &mut m));
        assert_eq!((log[0], *log.last().unwrap()), (ActionNote::DeathSound, ActionNote::DeathEffect));
        assert_eq!(
            ops(&run(ActionSequence::Airplane, &mut unit(ACTION_TAKEOFF))),
            vec![ActionNote::SetPhysicsOrder, ActionNote::Takeoff]
        );
    }
}
