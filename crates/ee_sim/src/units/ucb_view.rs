//! The buildings' host's statements answered over the world views (the units' lane, round 14):
//! EEUnitClassBuildings.cpp's reads of the goal queues and stores of the resource members. Asked by
//! [`kind_view`](super::uc_kind_view::kind_view) for the buildings' kind after its plain reads.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::rec::with_unit_mut;
use crate::units::uc_view::Ctx;
use crate::units::ucb_release::*;
use crate::world::view::UnitView;

/// Unit `u`'s goal queue `i`'s goals (`mGoalQueues[i].mGoals`).
fn queue(u: &UnitView<'_>, i: i64) -> Vec<u64> {
    crate::units::goals::with_queue(u.handle(), i as u32 as usize, |q| q.goals.clone()).unwrap_or_default()
}

/// The buildings' statement `op` when it is one of these.
pub(crate) fn buildings_view(x: &Ctx<'_>, op: i32, b: i64, c: i64) -> Option<i64> {
    Some(match op {
        EE_UNITS_UCB_UNIT_QUEUE_LEN => queue(&x.u()?, b).len() as i64,
        EE_UNITS_UCB_UNIT_QUEUE_GOAL => queue(&x.u()?, b).get(c as usize).copied().unwrap_or(0) as i64,
        EE_UNITS_UCB_QUEUE_LEN_OF => queue(&x.o()?, b).len() as i64,
        EE_UNITS_UCB_QUEUE_GOAL_OF => queue(&x.o()?, b).get(c as usize).copied().unwrap_or(0) as i64,
        // `theUnit->SetResourceType(theClass->mResourceType)`, `SetResourceAmount(theClass->mResourceAmount)`
        EE_UNITS_UCB_SET_RESOURCE_TYPE | EE_UNITS_UCB_SET_RESOURCE_AMOUNT => {
            let class = &x.cls()?.unit_class().fields;
            let (ty, amount) = (class.mResourceType, class.mResourceAmount);
            with_unit_mut(x.unit, |u| {
                if op == EE_UNITS_UCB_SET_RESOURCE_TYPE {
                    u.unit.mResourceType = ty as u32;
                } else {
                    u.unit.mResourceAmount = amount;
                }
            })?;
            0
        }
        _ => return None,
    })
}
