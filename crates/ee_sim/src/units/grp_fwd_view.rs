//! EEGroup.cpp's hosts' statements that were one call of a unit, class, goal queue or continent manager member whose
//! inline body is one call of a Rust entry point (the units' lane, round 17, fork B): the groups' host
//! (`ee_units_group_host`), the active group bodies' (`ee_units_ag_host`) and the unit bodies' (`ee_units_uh_host`:
//! its units are ids, resolved as `UnitOf`/`ComplexOf` did) answered here with the entry point the member called,
//! before the C++ host is asked; their cases left the switches. As the members: a `long` truncated, a bool 0 or 1,
//! `CreateUnit`'s tile x and y in one word. A unit id that resolves to none is left to the C++ host.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::tech::calamity_class::EeCalamityClassFields;
use crate::units::ag_host::{EE_UNITS_AG_ADD_TIME, EE_UNITS_AG_CAN_GET_TO, EE_UNITS_AG_HAS_ACTION};
use crate::units::group_host::{EE_UNITS_GROUP_OP_CONTINENT_OF, EE_UNITS_GROUP_OP_UPGRADE_INIT};
use crate::units::rust_goal;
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

/// The answer of the groups' host's statement `op` when its member's body is Rust (None: the C++ host's).
pub(crate) fn group_fwd(op: i32, a: u64) -> Option<i64> {
    Some(match op {
        // `gContinentManager.GetContinentID(theUnit)`
        EE_UNITS_GROUP_OP_CONTINENT_OF => {
            let r = crate::astar::world_view::cm()?;
            i64::from(r.unit_continent_id(a))
        }
        // `ee_units_uc_rest(EE_UNITS_UC_DO_R_UPGRADE_INIT, NULL, NULL, a, 0, 0, NULL)` (units round 21)
        EE_UNITS_GROUP_OP_UPGRADE_INIT => {
            crate::units::uc_rest::game::run_rest(
                crate::units::uc_rest::EE_UNITS_UC_DO_R_UPGRADE_INIT,
                (0, 0),
                (a, 0, 0),
                &mut [0.0; 4],
            );
            0
        }
        _ => return None,
    })
}

/// The answer of the active group bodies' host's statement `op` when its member's body is Rust (None: the C++
/// host's).
pub(crate) fn ag_fwd(op: i32, a: u64, c: i64, d: i64) -> Option<i64> {
    Some(match op {
        // `theUnit->mGoalQueues[1].AddTime(1)`
        EE_UNITS_AG_ADD_TIME => {
            crate::units::goals::with_queue(a, 1, |q| q.add_time_now(1))?;
            0
        }
        // SAFETY: the caller's contract (`a` is a live unit)
        EE_UNITS_AG_CAN_GET_TO => i64::from(crate::astar::cm_unit::ee_astar_cm_can_get_to(a, c as i32, d as i32)),
        EE_UNITS_AG_HAS_ACTION => i64::from(has_action(a, c)),
        _ => return None,
    })
}

thread_local! {
    /// The unit bodies' shared locals (EEUnitAI.cpp's `sUhTile`, `sUhRing` until units round 21).
    static UH_TILE: std::cell::Cell<[i32; 2]> = const { std::cell::Cell::new([0; 2]) };
    static UH_RING: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// The answer of the unit bodies' host's statement `op` when its member's body is Rust (None: the C++ host's).
///
/// # Safety
/// As the host's: `a` a unit id (or a class index), `b` a unit, `c` and `d` values.
pub(crate) fn uh_fwd(op: i32, a: u64, b: u64, c: i64, d: i64) -> Option<i64> {
    use crate::units::cu_body::game::ee_units_cu_body;
    let p = |h: u64| h as usize as *mut c_void;
    // `UnitOf(a)` / `ComplexOf(a)` (the registry's unit of the id a; None for none)
    let id = || match crate::units::goal_spec::resolve(a as u32) {
        0 => None,
        u => Some(u),
    };
    // SAFETY: the host's contract: each statement calls the member's Rust body on live objects, as its C++ did
    unsafe {
        Some(match op {
            EE_UNITS_UH_NEAREST_TOWN => {
                ee_units_cu_body(crate::units::cu_world::EE_UNITS_CU_DO_FIND_NEAREST_TOWN, p(id()?), 0, 0, 0)
            }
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
                // SAFETY: the database's classes, live while the bodies run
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
            // calamity class `b`'s `mClassEnum`, `mIsCastByAllSelected` (its record at its address: no vtable)
            EE_UNITS_UH_CLASS_ENUM => (*(b as *const EeCalamityClassFields)).mClassEnum as i32 as i64,
            EE_UNITS_UH_CAST_BY_ALL => i64::from(crate::world::unit_fields::bool_byte(std::ptr::addr_of!(
                (*(b as *const EeCalamityClassFields)).mIsCastByAllSelected
            ))),
            // `ee_units_ag_split_calamity_casters(ActiveOf(a), b, node c, d == -1 ? NULL : UnitOf(d))`
            EE_UNITS_UH_SPLIT_CASTERS => {
                let target = if d as u32 != u32::MAX { crate::units::goal_spec::resolve(d as u32) } else { 0 };
                crate::units::ag_host::ee_units_ag_split_calamity_casters(a, b, c as u64, target);
                0
            }
            // `UnitOf(a)->mUnitClass->CanBeAttacked() && EEDamageFactor(its mFamily, c) > 0`
            EE_UNITS_UH_ATTACKABLE => {
                let class = &*crate::units::rec::class(id()?);
                i64::from(
                    crate::world::unit_fields::bool_byte(std::ptr::addr_of!(class.mIsFlare)) == 0
                        && crate::combat::damage_table::ee_combat_damage_factor(class.mFamily as i32, long(c) as i32)
                            > 0.0,
                )
            }
            // node `b`'s `mData->mMakesUnit`
            EE_UNITS_UH_NODE_MAKES_UNIT => i64::from(crate::world::unit_fields::bool_byte(std::ptr::addr_of!(
                (*crate::units::rec::node_data(b)).mMakesUnit
            ))),
            // `EEIsEpochID(c)`
            EE_UNITS_UH_IS_EPOCH => {
                i64::from(long(c) >= 0 && long(c) < i64::from(crate::tech::tech_ids::ee_tech_epoch_count()))
            }
            // goal `b`'s `IsLoadGarrisonValid()`
            EE_UNITS_UH_LOAD_VALID => i64::from(
                crate::units::goal_calls::ee_units_goal_field(
                    crate::units::rust_goal::EE_UNITS_GOAL_LOAD_FIELDS,
                    b as usize as *const _,
                    4,
                ) != 0,
            ),
            // `ComplexOf(a)->GetLoadGoal()` (mActiveGoal)
            EE_UNITS_UH_LOAD_GOAL => {
                (*crate::units::rec::complex(id()?)).mActiveGoal.map_or(0, crate::ids::GoalId::to_raw) as i64
            }
            // units round 21 (fork G): town `b`'s `mPatrolGroup` (its record); player `a`'s patrol groups list gets `b`
            EE_UNITS_UH_TOWN_PATROL_GROUP => (*crate::astar::objects::town_fields_ptr(b)).mPatrolGroup as usize as i64,
            EE_UNITS_UH_ADD_PATROL_GROUP => {
                let lists = &mut *(*crate::world::player_fields::objects_of(a)).mLists.as_ptr();
                crate::units::player_lists::ee_units_lists_add(
                    lists,
                    crate::units::player_lists::EE_UNITS_LISTS_PATROLS,
                    b,
                );
                0
            }
            // `EEPatrolGoalCast(ComplexOf(a)->GetGoal())`, `EEGatherGoalCast(ComplexOf(a)->GetLoadGoal())`: the goal when
            // it is of the kind (kGoalPatrol 9, kGoalGather 6), else NULL
            EE_UNITS_UH_PATROL_GOAL | EE_UNITS_UH_LOAD_GATHER_GOAL => {
                let cx = &*crate::units::rec::complex(id()?);
                let (goal, kind) = if op == EE_UNITS_UH_PATROL_GOAL {
                    (cx.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as usize, 9)
                } else {
                    (cx.mActiveGoal.map_or(0, crate::ids::GoalId::to_raw) as usize, 6)
                };
                if goal != 0 && crate::units::goal_obj::goal_kind_at(goal) == kind {
                    goal as i64
                } else {
                    0
                }
            }
            // units round 21 (fork B): `UnitOf(b)->mComplexUnit`'s `mReloadTimer = 0`, `SetPower(mStats->mPower)`
            EE_UNITS_UH_CLEAR_RELOAD => {
                (*crate::units::rec::complex(complex_of(b))).mReloadTimer = 0;
                0
            }
            EE_UNITS_UH_FULL_POWER => {
                let cx = complex_of(b);
                let power = (*crate::units::rec::stats(cx)).mPower;
                let c = crate::units::rec::complex(cx);
                if (*c).mPower != power {
                    (*c).mPower = power;
                }
                0
            }
            // `delete goal b` (its destructor's call, then the Rust object freed)
            EE_UNITS_UH_DELETE_GOAL => {
                if b != 0 {
                    let g = b as usize as *mut crate::units::goal_obj::EeUnitsGoalBase;
                    crate::units::goal_obj::ee_units_goal_call(rust_goal::EE_UNITS_GOAL_DESTROY, g, 0, 0, null_mut());
                    crate::units::goal_obj::ee_units_goal_dealloc(g);
                }
                0
            }
            // goal `b`'s `Clone()`
            EE_UNITS_UH_GOAL_CLONE => {
                let g = b as usize as *const crate::units::goal_obj::EeUnitsGoalBase;
                let arg = u64::from(crate::units::goal_obj::goal_b1c(b));
                crate::units::goal_obj::ee_units_goal_call(rust_goal::EE_UNITS_GOAL_CLONE, g, 0, arg, null_mut())
            }
            // goal `b`'s `GetLoadUnitTile()` into the shared tile, read by TILE_POINT_X and _Y
            EE_UNITS_UH_LOAD_UNIT_TILE => {
                let field = |i| {
                    crate::units::goal_calls::ee_units_goal_field(
                        rust_goal::EE_UNITS_GOAL_LOAD_FIELDS,
                        b as usize as *const _,
                        i,
                    )
                };
                UH_TILE.set([field(2) as i32, field(3) as i32]);
                0
            }
            EE_UNITS_UH_TILE_POINT_X => UH_TILE.get()[0] as i64,
            EE_UNITS_UH_TILE_POINT_Y => UH_TILE.get()[1] as i64,
            // `EEFindFreeFarm(b, 1, &ring)` from ring 1
            EE_UNITS_UH_RESET_RING => {
                UH_RING.set(1);
                0
            }
            EE_UNITS_UH_FIND_FREE_FARM => {
                let mut ring = UH_RING.get();
                let farm = crate::units::uu_adapt::ee_units_uu_find_free_farm_at(b, true, &mut ring);
                UH_RING.set(ring);
                farm as i64
            }
            // `EEMakeBuilding(player a, type b, c, d)`
            EE_UNITS_UH_MAKE_BUILDING => {
                let w = crate::units::uu_body::EE_UNITS_UB_DO_MAKE_BUILDING;
                crate::units::uu_body::game::ee_units_ub_body(w, a, 0, long(b as i64), long(c), long(d))
            }
            // `ComplexOf(a)->CanTake(ComplexOf(b), ComplexOf(b)->mResourceType)`
            EE_UNITS_UH_CAN_TAKE => {
                let other = crate::units::goal_spec::resolve(b as u32);
                if other == 0 {
                    return None;
                }
                let have = (*crate::units::rec::unit(id()?)).mResourceType as u64;
                let want = (*crate::units::rec::unit(other)).mResourceType as u64;
                i64::from(have == 1 || have == want)
            }
            // goal `b`'s `GetPatrolGroup()`, `GetGatherResource()` (goal_obj.rs)
            EE_UNITS_UH_GOAL_PATROL_GROUP | EE_UNITS_UH_GATHER_RESOURCE => {
                use crate::units::rust_goal::{EE_UNITS_GOAL_GATHER_FIELDS, EE_UNITS_GOAL_PATROL_GROUP};
                let what = if op == EE_UNITS_UH_GOAL_PATROL_GROUP {
                    EE_UNITS_GOAL_PATROL_GROUP
                } else {
                    EE_UNITS_GOAL_GATHER_FIELDS
                };
                crate::units::goal_obj::ee_units_goal_call(what, b as usize as *const _, 0, 0, std::ptr::null_mut())
            }
            // units round 21 (fork E): node `b`'s unit blocks unit `a`: wider than a tile and not passable by it
            EE_UNITS_UH_NODE_BLOCKS => {
                let unit = crate::world::map::tile_cursor::unit(b);
                if (*crate::units::rec::class(unit)).mTileSize <= 1 {
                    0
                } else {
                    let complex = crate::units::rec::complex_handle(id()?) as i64;
                    let w = crate::units::unit_calls::EE_UNITS_VC_IS_PASSABLE_BY;
                    i64::from(crate::units::unit_calls::game::ee_units_unit_call(w, p(unit), complex, 0, 0, 0) == 0)
                }
            }
            // units round 21 (fork E): the wall pieces' and farm drop sites' list (a fresh `std::vector<EEUnit*>`)
            EE_UNITS_UH_NEW_PIECES => crate::units::uu_host::units_vector_new() as i64,
            EE_UNITS_UH_PIECES_SIZE => crate::units::uu_host::units_of_handle(b).len() as i64,
            EE_UNITS_UH_PIECE_ID => {
                let unit = crate::units::uu_host::units_of_handle(b)[c as usize];
                (*crate::units::rec::rts(unit)).mUnitID as u32 as i64
            }
            EE_UNITS_UH_DELETE_PIECES => {
                crate::units::uu_host::units_vector_delete(b);
                0
            }
            _ => return None,
        })
    }
}
