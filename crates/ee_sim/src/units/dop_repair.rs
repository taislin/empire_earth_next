//! Resolve saved complex unit references in simulation order. World leases
//! must end before a goal repair, media lookup or action can re-enter the game.

use crate::ids::{BehaviorId, UnitId};
use crate::unit_ids::EEUnitGoalKind as Goal;
use crate::units::dop_records::UnitEdit;
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsProductionEntry};
use crate::world::Unit;

const TECH_NONE: i32 = 100000;
const TECH_LIMIT: i32 = 200000;
const ACTION_IDLE: i64 = 5000;
const NODE_KIND_WONDER: i32 = 4;
const PHYSICS_ACTION_REPAIRED: u32 = 3;

#[derive(Copy, Clone)]
struct Version {
    major: u32,
    minor: u32,
}

pub(super) fn clear_classless(u: &mut Unit) {
    UnitEdit::ClearCitizens.apply(u);
    UnitEdit::ClearCargo.apply(u);
    let c = &mut u.complex;
    c.mPatrolGroup = None;
    c.mCurrentResearch = TECH_NONE;
    c.mBuildQueue.clear();
    c.mPreviousPart = None;
    c.mNextPart = None;
    c.mHomeBase = None;
    c.mContainer = None;
    c.mGatheredResource = None;
    c.mLastResource = None;
    c.mLastAttacker = None;
    c.mOwner = None;
    c.mMine = None;
    c.mHolder = None;
    c.mBehavior = None;
    c.mHerd = None;
    c.mHeldUnits.fill(None);
}

/// The caller snapshots the queue before technology checks and commits it
/// once afterwards. A nested repair can never clear the outer list.
fn repair_build_queue(
    mut queue: Vec<EeUnitsProductionEntry>,
    mut exists: impl FnMut(i32) -> bool,
) -> Vec<EeUnitsProductionEntry> {
    queue.retain(|entry| entry.mTechnology < TECH_LIMIT && exists(entry.mTechnology));
    queue
}

pub(super) fn resize_turrets(c: &mut EeUnitsComplexUnitFields, parts: usize) {
    if c.mNumTurretAngles as i64 != parts as i64 {
        // The serialized count is retained. Only the angle storage is adapted.
        c.mTurretAngles.truncate(c.mNumTurretAngles as u32 as usize);
        c.mTurretAngles.resize(parts, 0.);
    }
}

fn carries(carrier: &Unit, passenger: UnitId, id: u32) -> bool {
    carrier.complex.mCargo.contains(&Some(passenger))
        || carrier.pending_load_refs().is_some_and(|refs| refs.cargo.contains(&id))
}

fn wonder_timer(version: Version, kind: Option<i32>, hp: i32, built: bool) -> Option<bool> {
    (kind == Some(NODE_KIND_WONDER) && hp > 0 && built).then_some(!(version.major == 0 && version.minor < 0xe2))
}

fn behavior(
    version: Version,
    index: u32,
    current: Option<BehaviorId>,
    class: Option<BehaviorId>,
    lookup: impl Fn(usize) -> Option<BehaviorId>,
) -> Option<BehaviorId> {
    let restored = match index {
        3 | 4 if !crate::save_versions::EESaveHasLiveState(version.major, version.minor) => None,
        0..8 => lookup(index as usize),
        _ => current.filter(|id| (0..8).any(|k| lookup(k) == Some(*id))),
    };
    restored.or(class).or_else(|| lookup(5))
}

/// Every queue lookup is made again after dispatch: a goal can change its
/// queue as part of repair. Return the last status, even after an earlier failure.
trait GoalRepair {
    fn queues(&self) -> usize;
    fn goal(&self, queue: usize, index: usize) -> Option<u64>;
    fn repair(&mut self, goal: u64) -> i32;
    fn kind(&self, goal: u64) -> u8;
    fn restore_attacker(&mut self, goal: u64);
    fn repatrol(&mut self);
    fn auto(&self, goal: u64) -> bool;
    fn resume_build(&mut self, goal: u64);
    fn clear(&mut self, queue: usize);
    fn idle_after_failure(&mut self);
}

fn repair_goals(host: &mut impl GoalRepair, version: Version, classed: bool) -> (i32, bool) {
    let (mut result, mut auto) = (0, false);
    let mut queue = 0;
    while queue < host.queues() {
        let mut failed = false;
        let mut index = 0;
        while let Some(goal) = host.goal(queue, index) {
            result = host.repair(goal);
            failed |= result != 0;
            if result == 0 {
                if host.kind(goal) == Goal::kGoalAttackUnit as u8 && version.major == 0 && version.minor < 0xe0 {
                    host.restore_attacker(goal);
                }
            } else if classed && host.kind(goal) == Goal::kGoalPatrol as u8 {
                host.repatrol();
            }
            if classed {
                auto = host.kind(goal) == Goal::kGoalLocation as u8 && host.auto(goal);
                if result == 0 && queue == 0 && host.kind(goal) == Goal::kGoalBuildRepair as u8 {
                    host.resume_build(goal);
                }
            }
            index += 1;
        }
        if failed {
            host.clear(queue);
            if classed && queue == 0 {
                host.idle_after_failure();
            }
        }
        queue += 1;
    }
    (result, auto)
}

fn trim_waypoints(count: usize, mut pop_auto: impl FnMut() -> bool) {
    for _ in 0..count {
        if !pop_auto() {
            break;
        }
    }
}

#[cfg(not(test))]
pub(crate) mod game;
mod links;
#[cfg(test)]
#[path = "dop_repair_tests.rs"]
mod tests;
