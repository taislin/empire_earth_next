//! More of the goal host's compound operations split into their C++ statements (the units' lane, round 8; were
//! EEUGRust.cpp `GoalOp`'s BOARDING, SURROUNDING_TILES, NEXT_RESOURCE, RESOURCE_OF_KIND and MINING_BEAM cases and
//! the rendezvous' unit list): [`split_more`] answers them after goal_split.rs's `split`, each C++ statement one
//! `EE_UNITS_GOAL_HOST_X_*` case of `GoalOp` (from 800), asked in the original's order. The lists the C++ took as
//! fresh locals travel with the operation in `EeUnitsGoalIo`.

use crate::units::goal_split::GoalSplitHost;
use crate::units::rust_goal::*;

// ---- the statements (`GoalOp`'s cases)
/// container `b`'s transport class's `FindBoardingLocation(a, b, GE3DPoint(f[0..3]), ` the point at `f[3..6])`
/// (800 and 801, the shared point's store and read, are gone: the points travel in `f`, round 14)
pub const EE_UNITS_GOAL_HOST_X_BOARDING_FIND: i32 = 802;
/// `a->mUnitClass->FindNextResource(a, b, i[0], &` the unit list `)`
pub const EE_UNITS_GOAL_HOST_X_NEXT_RESOURCE: i32 = 807;
/// `a->mUnitClass->FindResourceOfKind(a, b, unit i[3], i[0], i[1], &` the unit list `, i[2] != 0)`
pub const EE_UNITS_GOAL_HOST_X_RESOURCE_OF_KIND: i32 = 808;
/// Append this unit's surrounding tiles to the caller's tile list.
pub const EE_UNITS_GOAL_HOST_X_SURROUNDING_FILL: i32 = 810;
/// Create the mining beam from `a` to `f[0..3]` and return its handle (zero if none).
pub const EE_UNITS_GOAL_HOST_X_MINING_BEAM_EFFECT: i32 = 814;
/// Assign the caller's handle `b` to `a->mFireEffect`.
pub const EE_UNITS_GOAL_HOST_X_SET_FIRE_EFFECT: i32 = 815;

fn op0<H: GoalSplitHost + ?Sized>(h: &mut H, op: i32, a: u64, b: u64) -> i64 {
    h.raw(op, a, b, &mut EeUnitsGoalIo::default())
}

/// Answers the compound operation `op` (`Some`) from its statements, or `None`.
pub fn split_more<H: GoalSplitHost + ?Sized>(
    h: &mut H,
    op: i32,
    a: u64,
    b: u64,
    io: &mut EeUnitsGoalIo,
) -> Option<i64> {
    Some(match op {
        EE_UNITS_GOAL_HOST_BOARDING => {
            // FindBoardingLocation(unit, container, f[0..3], out f[3..6]): the out point starts as the one handed
            let mut q = EeUnitsGoalIo::default();
            q.f[..6].copy_from_slice(&io.f[..6]);
            h.raw(EE_UNITS_GOAL_HOST_X_BOARDING_FIND, a, b, &mut q);
            io.f[3..6].copy_from_slice(&q.f[3..6]);
            0
        }
        EE_UNITS_GOAL_HOST_SURROUNDING_TILES => h.raw(EE_UNITS_GOAL_HOST_X_SURROUNDING_FILL, a, 0, io),
        EE_UNITS_GOAL_HOST_NEXT_RESOURCE => h.raw(EE_UNITS_GOAL_HOST_X_NEXT_RESOURCE, a, b, io),
        EE_UNITS_GOAL_HOST_RESOURCE_OF_KIND => h.raw(EE_UNITS_GOAL_HOST_X_RESOURCE_OF_KIND, a, b, io),
        EE_UNITS_GOAL_HOST_MINING_BEAM => {
            // the beam from the unit to the resource's position, kept as the unit's fire effect
            let at = h.position(b);
            let mut q = EeUnitsGoalIo::default();
            q.f[..3].copy_from_slice(&at);
            let handle = h.raw(EE_UNITS_GOAL_HOST_X_MINING_BEAM_EFFECT, a, 0, &mut q) as u32;
            op0(h, EE_UNITS_GOAL_HOST_X_SET_FIRE_EFFECT, a, u64::from(handle));
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "goal_more_tests.rs"]
mod tests;
