//! The trigger host's compound answers over their C++ statements (the units' lane, round 8; were EEUnitAI.cpp
//! `ee_units_cls_cond_host`'s multi-statement cases and `EEUnitClass::AttackNearby`): the behaviour flags, the drop
//! location, the response range, the owner, the off-map tests, the obstacle wait, the herd, `AttackNearby`, the ground
//! height, the build queue, the attack goal's flags, the class members and the launch. The host processes
//! the queries in the original order.
//!
//! Determinism: the obstacle wait's `UMFloatToLong` is `lrintf` over the original's `float` products; the random
//! draw is the host's one `GetRandom(0.75f, 1.25f)`.

use crate::units::cls_condition::{MapCheck, Member, Owner};
use ee_base::math::um::{floor, floor_unsigned, lrintf};

const UNIT_AI_WAIT_SCALE: i32 = 4000;

/// `kUnitAINoHeading`
const NO_HEADING: f32 = -10000.0;
/// `kUnitAIShortWaitFactor`, `kUnitAILongWaitFactor`
const SHORT_WAIT: f32 = 0.5;
const LONG_WAIT: f32 = 1.5;
const GOAL_LOCATION: u8 = 1;
const GOAL_ATTACK_UNIT: u8 = 2;
const GOAL_BUILD_REPAIR: u8 = 4;
const GOAL_PATROL: u8 = 9;
const GOAL_EXPLORE: u8 = 10;
const CATEGORY_LAND_CITIZEN: u32 = 6;
const CATEGORY_NAVAL_CITIZEN: u32 = 0x16;
const CATEGORY_BUILDING_PRIEST: u32 = 0x1e;
const ACTION_MOVE_TO_REPAIR_SITE: i32 = 8017;

/// Read before the random draw. A blocked unit neither consumes a draw nor clears the collision count.
pub enum ObstacleState {
    Blocked,
    Waiting { goal: u64, random: f32 },
}

/// Current motion sampled after the wait draw, before any collision count reset.
#[derive(Default, Clone, Copy)]
pub struct Motion {
    pub melee: bool,
    pub category: u32,
    pub velocity: f32,
    pub collisions: f32,
}

/// The player flags and response range belong to the same owner. A computer
/// handle without a loaded brain has range zero, not the default AI range.
#[derive(Default, Clone, Copy)]
pub struct OwnerState {
    pub flags: Owner,
    pub range: f32,
}

impl OwnerState {
    pub(super) fn read(world: &crate::World, unit: u64) -> Self {
        let Some(id) = crate::units::rec::unit_in(world, unit).and_then(|u| u.rts.mPlayer) else {
            return Self::default();
        };
        let Some(player) = world.player_by_handle(world.player_handle(id)) else { return Self::default() };
        let flags = Owner {
            computer: !player.objects.mComputerPlayer.is_null(),
            human: !player.objects.mHumanPlayer.is_null(),
        };
        Self { flags, range: player.computer().map_or(0., |c| c.fields.mMaxAttackResponseRange) }
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub(super) struct ReadOwner;
#[cfg(not(test))]
impl crate::units::cu_records::RecordQuery for ReadOwner {
    type Value = OwnerState;
    fn resolve(self, world: &crate::World, unit: u64) -> OwnerState {
        OwnerState::read(world, unit)
    }
}

/// This decision precedes the target search, which may change the unit or its
/// class. The search timer is reset separately, after the callbacks.
#[derive(Debug, PartialEq)]
pub struct NearbySearch {
    kind: u8,
    contact: Option<[f32; 3]>,
}

trait SearchInput {
    fn kind(&mut self) -> u8;
    fn forced_move(&mut self) -> bool;
    fn timer(&mut self) -> i32;
    fn heading(&mut self) -> f32;
    fn returns_to_contact(&mut self) -> bool;
    fn suppress_contact(&mut self) -> bool;
    fn location(&mut self) -> [f32; 3];

    fn plan(&mut self) -> Option<NearbySearch> {
        let kind = self.kind();
        let attack_move = kind == GOAL_LOCATION && !self.forced_move();
        if self.timer() > 0 && !attack_move {
            return None;
        }
        let contact = (self.heading() != NO_HEADING && self.returns_to_contact() && !self.suppress_contact())
            .then(|| self.location());
        Some(NearbySearch { kind, contact })
    }
}

struct LiveSearch<'a> {
    unit: Option<&'a crate::world::Unit>,
    goal: Option<&'a crate::world::goal::Goal>,
}

impl SearchInput for LiveSearch<'_> {
    fn kind(&mut self) -> u8 {
        self.goal.map_or(0, |g| g.kind)
    }
    fn forced_move(&mut self) -> bool {
        matches!(self.goal.map(|g| &g.state), Some(crate::world::goal::GoalKind::Location(l)) if l.forced_move)
    }
    fn timer(&mut self) -> i32 {
        self.unit.map_or(0, |u| u.complex.mTargetSearchTimer)
    }
    fn heading(&mut self) -> f32 {
        self.unit.map_or(0., |u| u.complex.mInitialContactHeading)
    }
    fn returns_to_contact(&mut self) -> bool {
        crate::world::unit_fields::behavior_fields(self.unit.and_then(|u| u.complex.mBehavior))
            .is_some_and(|b| b.mReturnsToInitialContactLocation)
    }
    fn suppress_contact(&mut self) -> bool {
        self.goal.is_some_and(|g| g.b1c)
    }
    fn location(&mut self) -> [f32; 3] {
        let p = self.unit.map(|u| u.complex.mInitialContactLocation).unwrap_or_default();
        [p.x, p.y, p.z]
    }
}

impl NearbySearch {
    pub(super) fn read(world: &crate::World, unit: u64, goal: u64) -> Option<Self> {
        LiveSearch { unit: world.units().get_by_handle(unit), goal: world.goals().get_raw(goal) }.plan()
    }
}

/// Simulation queries and commands used by unit AI conditions, in decision order.
pub trait UaiHost {
    /// Read the current behavior once per decision. No attached behavior means no permissions.
    fn behavior(&mut self, unit: u64) -> ee_data::tables::EeDataUnitBehaviorFields;
    /// Conversion result and shield status, if checked, for this target only.
    fn conversion(&mut self, priest: u64, target: u64) -> (bool, Option<bool>);
    fn goal_kind(&mut self, goal: u64) -> u8;
    fn nearby_search(&mut self, unit: u64, goal: u64) -> Option<NearbySearch>;
    fn goal_b1c(&mut self, goal: u64) -> bool;
    fn find_target_near(&mut self, unit: u64, x: i32, y: i32, radius: f32) -> u64;
    fn find_nearby_target(&mut self, unit: u64) -> u64;
    fn goal_state(&mut self, unit: u64) -> u64;
    fn obstacle_state(&mut self, unit: u64) -> ObstacleState;
    fn is_land_building(&mut self, target: u64) -> bool;
    fn attack_of(&mut self, target: u64) -> f32;
    fn category(&mut self, unit: u64) -> u32;
    fn as_complex(&mut self, target: u64) -> u64;
    fn new_attack(&mut self, unit: u64, target: u64) -> u64;
    fn set_goal(&mut self, unit: u64, goal: u64, keep: bool);
    fn notice_foreign(&mut self, unit: u64, target: u64);
    fn restart_search(&mut self, unit: u64);
    fn find_drop(&mut self, unit: u64, point: &mut [f32; 3]) -> u64;
    fn owner_state(&mut self, unit: u64) -> OwnerState;
    fn default_response_range(&mut self) -> f32;
    fn valid_tile(&mut self, x: u32, y: u32) -> bool;
    fn in_space(&mut self, unit: u64) -> bool;
    fn stray(&mut self, unit: u64) -> bool;

    fn motion(&mut self, unit: u64) -> Motion;
    fn clear_collision_count(&mut self, unit: u64);
    fn ground_point(&mut self, point: [f32; 3]) -> f32;
    fn has_queued_build(&mut self, unit: u64) -> bool;
    fn pop_build_target(&mut self, unit: u64) -> u64;
    fn new_build_repair(&mut self, unit: u64, site: u64) -> u64;
    fn start_action(&mut self, unit: u64, action: i32);
    fn select_to_release(&mut self, unit: u64, class: u64) -> bool;
    fn erupt_volcano(&mut self, unit: u64, class: u64) -> bool;
    fn has_sunk(&mut self, unit: u64, class: u64) -> bool;
    fn enemies_near(&mut self, unit: u64, class: u64) -> bool;
    fn passer_near(&mut self, unit: u64, class: u64) -> bool;
    fn traffic_queue_length(&mut self, unit: u64) -> u32;
    fn exiting_id(&mut self, unit: u64) -> Option<u32>;
    fn find_passenger(&mut self, unit: u64, id: u32) -> u64;
    fn clearance(&mut self, cargo: u64) -> bool;
    fn clear_exiting(&mut self, unit: u64);
    fn world_unit(&mut self, id: u32) -> u64;
    fn complex_of(&mut self, target: u64) -> u64;
    fn remove_plane(&mut self, unit: u64, plane: u64);
    /// unit `a`'s location (`mPhysicalModel.GetLocation()`'s x, y, z)
    fn uai_location(&mut self, unit: u64) -> [f32; 3];
}

/// `EEUnitClass::AttackNearby(unit, goal)`: when the search timer ran out or the unit attack-moves, a target near
/// the initial contact or seen, an attack goal on it (ahead of a move, patrol or explore goal); the search timer
/// restarted. Returns whether it gave the goal.
pub fn attack_nearby<H: UaiHost + ?Sized>(h: &mut H, unit: u64, goal: u64) -> bool {
    let mut result = false;
    if let Some(NearbySearch { kind, contact }) = h.nearby_search(unit, goal) {
        let target = if let Some([x, y, _]) = contact {
            h.find_target_near(unit, floor(x), floor(y), 1.0)
        } else {
            h.find_nearby_target(unit)
        };
        if target != 0 {
            let state = h.goal_state(unit);
            if state == 0
                || h.goal_kind(state) != GOAL_ATTACK_UNIT
                || h.goal_b1c(state)
                || !h.is_land_building(target)
                || h.attack_of(target) != 0.0
            {
                let mut attack = true;
                if h.category(unit) == CATEGORY_BUILDING_PRIEST {
                    let other = h.as_complex(target);
                    if other != 0 {
                        let (allowed, shielded) = h.conversion(unit, other);
                        attack = allowed && shielded != Some(true);
                    }
                }
                if attack {
                    let new_goal = h.new_attack(unit, target);
                    let keep = goal != 0 && matches!(kind, GOAL_LOCATION | GOAL_PATROL | GOAL_EXPLORE);
                    h.set_goal(unit, new_goal, keep);
                    result = true;
                    h.notice_foreign(unit, target);
                }
            }
        }
        h.restart_search(unit);
    }
    result
}

/// Blocked, or the collision count past a random wait (shorter for a melee attacker,
/// longer for a citizen going to build); the count cleared when it is.
pub(super) fn obstacle<H: UaiHost + ?Sized>(h: &mut H, unit: u64) -> bool {
    let ObstacleState::Waiting { goal, random } = h.obstacle_state(unit) else { return true };
    let motion = h.motion(unit);
    let scale = UNIT_AI_WAIT_SCALE;
    let mut wait = lrintf(random * scale as f32) as u32;
    if motion.melee && motion.velocity > 0.0 && goal != 0 && h.goal_kind(goal) == GOAL_ATTACK_UNIT {
        wait = lrintf(wait as f32 * SHORT_WAIT) as u32;
    } else if matches!(motion.category, CATEGORY_LAND_CITIZEN | CATEGORY_NAVAL_CITIZEN)
        && motion.velocity > 0.0
        && goal != 0
        && h.goal_kind(goal) == GOAL_BUILD_REPAIR
    {
        wait = lrintf(wait as f32 * LONG_WAIT) as u32;
    }

    if motion.collisions <= wait as f32 {
        return false;
    }
    h.clear_collision_count(unit);
    true
}

/// A vanished exiting plane is dropped when checking its clearance.
pub(super) fn launch<H: UaiHost + ?Sized>(h: &mut H, unit: u64, clearance: bool) -> bool {
    if !clearance {
        return h.traffic_queue_length(unit) == 0 || h.exiting_id(unit).is_none();
    }
    let Some(id) = h.exiting_id(unit) else {
        return false;
    };
    let cargo = h.find_passenger(unit, id);
    if cargo != 0 {
        return h.clearance(cargo);
    }
    h.clear_exiting(unit);
    let other = h.world_unit(id);
    if other != 0 {
        let complex = h.complex_of(other);
        if complex != 0 {
            h.remove_plane(unit, complex);
        }
    }
    false
}

pub(super) fn drop_location<H: UaiHost + ?Sized>(h: &mut H, unit: u64) -> (u64, [f32; 3]) {
    let mut point = [0.0; 3];
    let target = h.find_drop(unit, &mut point);
    (target, point)
}

pub(super) fn response_range<H: UaiHost + ?Sized>(h: &mut H, unit: u64) -> f32 {
    let player = h.owner_state(unit);
    if player.flags.computer {
        player.range
    } else {
        h.default_response_range()
    }
}

pub(super) fn owner<H: UaiHost + ?Sized>(h: &mut H, unit: u64) -> Owner {
    h.owner_state(unit).flags
}

pub(super) fn map_test<H: UaiHost + ?Sized>(h: &mut H, unit: u64, test: MapCheck) -> bool {
    match test {
        MapCheck::Stray => h.stray(unit),
        MapCheck::Space => h.in_space(unit),
        MapCheck::OffMap => {
            let [x, y, _] = h.uai_location(unit);
            !h.valid_tile(floor_unsigned(x), floor_unsigned(y))
        }
    }
}

pub(super) fn start_next_build<H: UaiHost + ?Sized>(h: &mut H, unit: u64) -> bool {
    let site = h.pop_build_target(unit);
    if site == 0 {
        return false;
    }
    let goal = h.new_build_repair(unit, site);
    h.set_goal(unit, goal, false);
    h.start_action(unit, ACTION_MOVE_TO_REPAIR_SITE);
    true
}

pub(super) fn member<H: UaiHost + ?Sized>(h: &mut H, unit: u64, class: u64, member: Member) -> bool {
    match member {
        Member::SelectRelease => h.select_to_release(unit, class),
        Member::EruptVolcano => h.erupt_volcano(unit, class),
        Member::HasSunk => h.has_sunk(unit, class),
        Member::EnemiesNear => h.enemies_near(unit, class),
        Member::PasserNear => h.passer_near(unit, class),
    }
}

#[cfg(test)]
#[path = "uai_cond_tests.rs"]
mod tests;
