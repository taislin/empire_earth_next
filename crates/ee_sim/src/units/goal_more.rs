//! Compound boarding, resource search and mining requests.
use crate::units::goal_split::GoalSplitHost;
use crate::units::rust_goal::*;

fn op0<H: GoalSplitHost + ?Sized>(h: &mut H, op: GoalOp, a: u64, b: u64) -> i64 {
    h.raw(op, a, b, &mut EeUnitsGoalIo::default())
}

/// Answers the compound operation `op` (`Some`) from its statements, or `None`.
pub fn split_more<H: GoalSplitHost + ?Sized>(
    h: &mut H,
    op: GoalOp,
    a: u64,
    b: u64,
    io: &mut EeUnitsGoalIo,
) -> Option<i64> {
    Some(match op {
        GoalOp::Boarding => {
            // FindBoardingLocation(unit, container, f[0..3], out f[3..6]): the out point starts as the one handed
            let mut q = EeUnitsGoalIo::default();
            q.f[..6].copy_from_slice(&io.f[..6]);
            h.raw(GoalOp::BoardingFind, a, b, &mut q);
            io.f[3..6].copy_from_slice(&q.f[3..6]);
            0
        }
        GoalOp::SurroundingTiles => h.raw(GoalOp::SurroundingFill, a, 0, io),
        GoalOp::NextResource => h.raw(GoalOp::SelectNextResource, a, b, io),
        GoalOp::ResourceOfKind => h.raw(GoalOp::LookupResourceOfKind, a, b, io),
        GoalOp::MiningBeam => {
            // the beam from the unit to the resource's position, kept as the unit's fire effect
            let handle = h.beam_effect(a, b);
            op0(h, GoalOp::SetFireEffect, a, u64::from(handle));
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "goal_more_tests.rs"]
mod tests;
