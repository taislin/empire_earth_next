//! Forward active group and unit helper operations to the corresponding Rust bodies.
//! Unit ids are resolved before the call. An unresolved unit falls back to the host.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

use crate::units::ag_host::{EE_UNITS_AG_ADD_TIME, EE_UNITS_AG_CAN_GET_TO, EE_UNITS_AG_HAS_ACTION};
use crate::units::uai_fwd_view::{action_changed, class_of, start_action};
use crate::units::uh_body::*;

fn long(v: i64) -> i64 {
    v as i32 as i64
}

/// `mComplexUnit`
fn complex_of(unit: u64) -> u64 {
    crate::units::rec::complex_handle(unit)
}

/// `class->FindAction(key) != NULL`
fn has_action(class: u64, key: i64) -> bool {
    crate::units::goal_fwd_view::find_action(class, key) != 0
}

/// The answer of the active group bodies' host's statement `op` when its member's body is Rust (None: the C++
/// host's).
pub(crate) fn ag_fwd(op: i32, a: u64, c: i64, d: i64) -> Option<i64> {
    Some(match op {
        // `theUnit->mGoalQueues[1].AddTime(1)`
        EE_UNITS_AG_ADD_TIME => {
            let now = crate::units::goals::game_time_now();
            crate::units::goals::with_queue(a, 1, |q| q.add_time(1, now))?;
            0
        }
        // SAFETY: the caller's contract (`a` is a live unit)
        EE_UNITS_AG_CAN_GET_TO => i64::from(crate::astar::cm_unit::ee_astar_cm_can_get_to(a, c as i32, d as i32)),
        EE_UNITS_AG_HAS_ACTION => i64::from(has_action(a, c)),
        _ => return None,
    })
}

/// The answer of the unit bodies' host's statement `op` when its member's body is Rust (None: the C++ host's).
pub(crate) fn uh_fwd(host: &mut game::UhGame, op: i32, a: u64, b: u64, c: i64, d: i64) -> Option<i64> {
    use crate::units::cu_body::game::ee_units_cu_body;
    let p = |h: u64| h as usize as *mut c_void;
    // `UnitOf(a)` / `ComplexOf(a)` (the registry's unit of the id a; None for none)
    let id = || match crate::units::goal_spec::resolve(a as u32) {
        0 => None,
        u => Some(u),
    };
    Some(match op {
        EE_UNITS_UH_START_ACTION => start_action(complex_of(id()?), c),
        EE_UNITS_UH_ACTION_CHANGED => {
            let complex = complex_of(id()?);
            action_changed(class_of(complex), complex)
        }
        EE_UNITS_UH_C_START_ACTION => start_action(id()?, c),
        EE_UNITS_UH_C_ACTION_CHANGED => {
            let unit = id()?;
            action_changed(class_of(unit), unit)
        }
        // `gUnitClassTable[a]->CreateUnit(c, d, b, false, NULL)`
        EE_UNITS_UH_CREATE_BUILDING => {
            let t = crate::world::view::WorldRead::begin();
            let class = crate::world::view::ClassView::by_index(&t, a as i32 as usize)?.handle();
            let tile = (long(c) as u32 as u64 | ((long(d) as u32 as u64) << 32)) as i64;
            crate::units::uc_fwd_view::create_unit(class, 0, tile, long(b as i64), false)
        }
        EE_UNITS_UH_SET_BUILT => {
            ee_units_cu_body(crate::units::cu_body::EE_UNITS_CU_DO_SET_BUILT, p(complex_of(b)), 1, 0, 1);
            0
        }
        EE_UNITS_UH_IS_TRANSPORT => {
            let w = crate::units::uc_is::EE_UNITS_UC_IS_TRANSPORT;
            i64::from(crate::units::uc_is::ee_units_uc_is(class_of(id()?), w))
        }
        // units round 20 (EEGroup.cpp deleted): one Rust call or record read each
        // `UnitOf(a)->mComplexUnit`'s AddBuildTarget / OrderRepair of `UnitOf(b)`
        EE_UNITS_UH_ADD_BUILD_TARGET | EE_UNITS_UH_ORDER_REPAIR => {
            use crate::units::cu_cargo::{EE_UNITS_CU_DO_ADD_BUILD_TARGET, EE_UNITS_CU_DO_ORDER_REPAIR};
            let what = if op == EE_UNITS_UH_ADD_BUILD_TARGET {
                EE_UNITS_CU_DO_ADD_BUILD_TARGET
            } else {
                EE_UNITS_CU_DO_ORDER_REPAIR
            };
            let target = crate::units::goal_spec::resolve(b as u32);
            ee_units_cu_body(what, p(complex_of(id()?)), target as i64, 0, 0);
            0
        }
        // `ee_units_unit_set_goal(ComplexOf(a), goal b, 0, 0)`
        EE_UNITS_UH_SET_GOAL => {
            crate::units::goals::ee_units_unit_set_goal(id()?, b, false, 0);
            0
        }
        // calamity class `b`'s `mClassEnum`, `mIsCastByAllSelected`
        EE_UNITS_UH_CLASS_ENUM => {
            (crate::host::game().ee_units_g_calamity_class_fields)(b).map_or(0, |c| c.mClassEnum as i32 as i64)
        }
        EE_UNITS_UH_CAST_BY_ALL => {
            i64::from((crate::host::game().ee_units_g_calamity_class_fields)(b).is_some_and(|c| c.mIsCastByAllSelected))
        }
        // `ee_units_ag_split_calamity_casters(ActiveOf(a), b, node c, d == -1 ? NULL : UnitOf(d))`
        EE_UNITS_UH_SPLIT_CASTERS => {
            let target = if d as u32 != u32::MAX { crate::units::goal_spec::resolve(d as u32) } else { 0 };
            crate::units::ag_host::ee_units_ag_split_calamity_casters(a, b, c as u64, target);
            0
        }
        // `UnitOf(a)->mUnitClass->CanBeAttacked() && EEDamageFactor(its mFamily, c) > 0`
        EE_UNITS_UH_ATTACKABLE => {
            let (is_flare, family) =
                crate::units::rec::with_unit_class(id()?, |_, cls| (cls.fields.mIsFlare, cls.fields.mFamily))?;
            i64::from(
                !is_flare && crate::combat::damage_table::ee_combat_damage_factor(family as i32, long(c) as i32) > 0.0,
            )
        }
        // node `b`'s `mData->mMakesUnit`
        EE_UNITS_UH_NODE_MAKES_UNIT => {
            i64::from(crate::units::rec::with_node_data(b, |d| d.fields.mMakesUnit).unwrap_or(false))
        }
        // `EEIsEpochID(c)`
        EE_UNITS_UH_IS_EPOCH => {
            i64::from(long(c) >= 0 && long(c) < i64::from(crate::tech::tech_ids::ee_tech_epoch_count()))
        }
        // goal `b`'s `IsLoadGarrisonValid()`
        EE_UNITS_UH_LOAD_VALID => i64::from(crate::units::load::is_valid(b)),
        // units round 21 (fork G): town `b`'s `mPatrolGroup` (its record); player `a`'s patrol groups list gets `b`
        EE_UNITS_UH_TOWN_PATROL_GROUP => {
            crate::astar::objects::with_town_fields(b, |f| f.mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw))
                .unwrap_or(0) as i64
        }
        EE_UNITS_UH_ADD_PATROL_GROUP => {
            crate::units::player_lists::player_op(
                a,
                crate::units::player_lists::EE_UNITS_LISTS_PATROLS,
                crate::units::player_lists::ListOp::Add(b),
            );
            0
        }
        // An absent registry entry falls through to the host. An absent
        // or stale goal on a live unit is a successful zero result.
        EE_UNITS_UH_PATROL_GOAL | EE_UNITS_UH_LOAD_GATHER_GOAL | EE_UNITS_UH_LOAD_GOAL | EE_UNITS_UH_CAN_TAKE => {
            if a as u32 == crate::units::host::EE_UNIT_ID_NONE {
                return None;
            }
            crate::units::ffi::with_resolved_id(a as u32, false, |world, handle| {
                if handle == 0 {
                    return None;
                }
                let unit = world.units().get_by_handle(handle as u64);
                if op == EE_UNITS_UH_CAN_TAKE {
                    if b as u32 == crate::units::host::EE_UNIT_ID_NONE {
                        return None;
                    }
                    let other = world.unit_ids.resolve(b as u32, false);
                    if other == 0 {
                        return None;
                    }
                    let have = unit.map_or(0, |u| u.unit.mResourceType);
                    let want = world.units().get_by_handle(other as u64).map_or(0, |u| u.unit.mResourceType);
                    return Some(i64::from(have == 1 || have == want));
                }
                if op == EE_UNITS_UH_LOAD_GOAL {
                    return Some(unit.and_then(|u| u.complex.mActiveGoal).map_or(0, crate::ids::GoalId::to_raw) as i64);
                }
                let (goal, kind) = if op == EE_UNITS_UH_PATROL_GOAL {
                    (unit?.complex.mGoalState, 9)
                } else {
                    (unit?.complex.mActiveGoal, 6)
                };
                Some(goal.filter(|&id| world.goal_kind(id) == Some(kind)).map_or(0, crate::ids::GoalId::to_raw) as i64)
            })?
        }
        EE_UNITS_UH_CLEAR_RELOAD | EE_UNITS_UH_FULL_POWER => {
            use crate::units::uc_body::{apply_unit_edit, EditTarget, UnitEdit};
            let edit = if op == EE_UNITS_UH_CLEAR_RELOAD { UnitEdit::ClearReload } else { UnitEdit::PowerFromStats };
            apply_unit_edit(EditTarget::ComplexOf(b), edit);
            0
        }
        // `delete goal b` (its destructor's call, then the Rust object freed)
        EE_UNITS_UH_DELETE_GOAL => {
            crate::units::goal_obj::delete_goal(b);
            0
        }
        // goal `b`'s `Clone()`
        EE_UNITS_UH_GOAL_CLONE => crate::units::goal_obj::clone_goal(b) as i64,
        // goal `b`'s `GetLoadUnitTile()` into the current call's tile, read by TILE_POINT_X and _Y
        EE_UNITS_UH_LOAD_UNIT_TILE => {
            host.load_tile = crate::units::load::load_unit_tile(b);
            0
        }
        EE_UNITS_UH_TILE_POINT_X => host.load_tile[0] as i64,
        EE_UNITS_UH_TILE_POINT_Y => host.load_tile[1] as i64,
        // `EEFindFreeFarm(b, 1, &ring)` from ring 1
        EE_UNITS_UH_RESET_RING => {
            host.ring = 1;
            0
        }
        EE_UNITS_UH_FIND_FREE_FARM => {
            crate::units::uu_adapt::ee_units_uu_find_free_farm_at(b, true, &mut host.ring) as i64
        }
        // `EEMakeBuilding(player a, type b, c, d)`
        EE_UNITS_UH_MAKE_BUILDING => {
            let w = crate::units::uu_body::EE_UNITS_UB_DO_MAKE_BUILDING;
            crate::units::uu_body::game::ee_units_ub_body(w, a, 0, long(b as i64), long(c), long(d))
        }
        // goal `b`'s `GetPatrolGroup()`, `GetGatherResource()` (goal_obj.rs)
        EE_UNITS_UH_GOAL_PATROL_GROUP | EE_UNITS_UH_GATHER_RESOURCE => {
            use crate::units::rust_goal::{EE_UNITS_GOAL_GATHER_FIELDS, EE_UNITS_GOAL_PATROL_GROUP};
            let what = if op == EE_UNITS_UH_GOAL_PATROL_GROUP {
                EE_UNITS_GOAL_PATROL_GROUP
            } else {
                EE_UNITS_GOAL_GATHER_FIELDS
            };
            crate::units::goal_obj::invoke(b, what, (0, 0))
        }
        // units round 21 (fork E): unit `b` blocks unit `a`: wider than a tile and not passable by it
        EE_UNITS_UH_UNIT_BLOCKS => {
            let unit = b;
            if crate::units::rec::with_unit_class(unit, |_, cls| cls.fields.mTileSize).unwrap_or(0) <= 1 {
                0
            } else {
                let complex = crate::units::rec::complex_handle(id()?) as i64;
                let w = crate::units::unit_calls::EE_UNITS_VC_IS_PASSABLE_BY;
                i64::from(crate::units::unit_calls::game::ee_units_unit_call(w, p(unit), complex, 0, 0, 0) == 0)
            }
        }
        _ => return None,
    })
}
