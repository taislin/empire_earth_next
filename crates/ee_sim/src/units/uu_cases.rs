//! The unit utilities' hosts' record statements answered in Rust (LLE/UI round 6, the records pass's phase 1): the
//! cases of `ee_units_sr_host`, `ee_units_lf_host`, `ee_units_ub_host`, `ee_units_uu_host_world`, `_world_f` and
//! `_spot` (User Interface Thread/EEFOFindNewTargetNearOldTarget.cpp) that only read or write a field of a unit's,
//! a complex unit's, a class's or an upgrade's Rust record (or the unit's player pointer) read the record in place
//! here, before the C++ is asked. None: the C++ answers. Each case is the C++ statement it replaced, with its casts.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![cfg_attr(test, allow(dead_code))] // the hooks are the game hosts' (not(test))
// an arm's constant that is not in scope would bind everything: refuse it
#![deny(non_snake_case, unreachable_patterns)]

use crate::units::rec::{with_unit, with_unit_mut};
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use crate::world::unit_class_fields::EeUnitsUnitClassFields;

/// The record at `object + offset`.
fn rec<'a, T>(object: usize, offset: u64) -> &'a mut T {
    // SAFETY: a live object's record (the C++ statement dereferenced the object; the handles are its pointers)
    unsafe { &mut *std::ptr::with_exposed_provenance_mut::<T>(object + offset as usize) }
}

/// A unit class's record (`c` a `UnitClass` handle).
fn kf<'a>(c: usize) -> &'a mut EeUnitsUnitClassFields {
    rec(c, std::mem::offset_of!(crate::world::UnitClass, fields) as u64)
}

/// An upgrade's record (`s` a `UnitClassUpgrade` handle).
fn sf<'a>(s: usize) -> &'a mut EeUnitsUnitClassUpgradeFields {
    rec(s, std::mem::offset_of!(crate::world::UnitClassUpgrade, fields) as u64)
}

/// `unit->mUnitClass`'s record.
pub fn class<'a>(u: u64) -> &'a mut EeUnitsUnitClassFields {
    kf(crate::units::rec::unit_class_handle(u) as usize)
}

/// `unit->mStats`'s record.
pub fn stats<'a>(u: u64) -> &'a mut EeUnitsUnitClassUpgradeFields {
    sf(with_unit(u, |unit| crate::ids::StatsHandle::opt_raw(unit.unit.mStats)).unwrap_or(0))
}

/// Unit class handle at table index `i` (0 if empty or out of bounds).
fn class_table(i: i64) -> usize {
    usize::try_from(i).ok().and_then(crate::world::unit_class::class_handle_at).unwrap_or(0) as usize
}

/// `unit->mPlayer`.
fn player(u: u64) -> usize {
    crate::units::rec::unit_player_handle(u) as usize
}

/// `unit->mComplexUnit`.
fn complex(u: u64) -> u64 {
    crate::units::rec::complex_handle(u)
}

/// `ee_units_sr_host`'s record cases (`unit` the searching complex unit, `a` the other object).
pub(crate) fn sr(op: i32, unit: u64, a: u64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::uu_search::{
        EE_UNITS_SR_CLASS, EE_UNITS_SR_COMPLEX, EE_UNITS_SR_DISABLED, EE_UNITS_SR_GOAL_STATE, EE_UNITS_SR_HIT_POINTS,
        EE_UNITS_SR_LAUNCHER, EE_UNITS_SR_MELEE, EE_UNITS_SR_MIN_RANGE, EE_UNITS_SR_OVER_WALLS,
        EE_UNITS_SR_SAME_PLAYER, EE_UNITS_SR_SHOOTS_HIGH, EE_UNITS_SR_TILE_X, EE_UNITS_SR_TILE_Y, EE_UNITS_SR_UNIT_ID,
    };
    Some(match op {
        EE_UNITS_SR_SAME_PLAYER => i64::from(player(a) == player(unit)),
        EE_UNITS_SR_HIT_POINTS => with_unit(a, |u| u.unit.mHitPoints as i64).unwrap_or(0),
        EE_UNITS_SR_DISABLED => with_unit(a, |u| i64::from(u.complex.mIsDisabled)).unwrap_or(0),
        EE_UNITS_SR_CLASS => crate::units::rec::unit_class_handle(a) as usize as i64,
        EE_UNITS_SR_LAUNCHER => with_unit(a, |u| i64::from(u.complex.mLauncherClass.is_some())).unwrap_or(0),
        EE_UNITS_SR_GOAL_STATE => {
            with_unit(a, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as i64).unwrap_or(0)
        }
        EE_UNITS_SR_COMPLEX => complex(a) as i64,
        EE_UNITS_SR_UNIT_ID => with_unit(a, |u| u.rts.mUnitID as i64).unwrap_or(0),
        EE_UNITS_SR_MIN_RANGE => {
            f[0] = class(unit).mMinRange;
            0
        }
        EE_UNITS_SR_MELEE => i64::from(class(unit).mIsMelee),
        EE_UNITS_SR_SHOOTS_HIGH => i64::from(class(unit).mShootsHigh),
        EE_UNITS_SR_OVER_WALLS => i64::from(stats(unit).mCanFireOverWalls),
        EE_UNITS_SR_TILE_X => with_unit(unit, |u| u.rts.mTileX as i64).unwrap_or(0),
        EE_UNITS_SR_TILE_Y => with_unit(unit, |u| u.rts.mTileY as i64).unwrap_or(0),
        _ => return None,
    })
}

/// `ee_units_lf_host`'s record cases.
pub(crate) fn lf(op: i32, a: u64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::uu_fill::{
        EE_UNITS_LF_ANIMATION, EE_UNITS_LF_FIRING_HIGH, EE_UNITS_LF_LAUNCH_SPEED, EE_UNITS_LF_PLAYER,
        EE_UNITS_LF_SHOOTS_HIGH, EE_UNITS_LF_STATS_OVER_WALLS, EE_UNITS_LF_WONDER_SET,
    };
    use crate::units::uu_line::{
        EE_UNITS_LF_BUILT, EE_UNITS_LF_COMPLEX, EE_UNITS_LF_HIT_POINTS, EE_UNITS_LF_MAX_HIT_POINTS, EE_UNITS_LF_MELEE,
        EE_UNITS_LF_SKIPS_CHECK, EE_UNITS_LF_TILE_X, EE_UNITS_LF_TILE_Y, EE_UNITS_LF_UNIT_ID, EE_UNITS_LF_WEAPON_INDEX,
    };
    Some(match op {
        EE_UNITS_LF_TILE_X => with_unit(a, |u| u.rts.mTileX as i64).unwrap_or(0),
        EE_UNITS_LF_TILE_Y => with_unit(a, |u| u.rts.mTileY as i64).unwrap_or(0),
        EE_UNITS_LF_SKIPS_CHECK => i64::from(class(a).mSkipsLineOfFireCheck),
        EE_UNITS_LF_HIT_POINTS => with_unit(a, |u| u.unit.mHitPoints as i64).unwrap_or(0),
        EE_UNITS_LF_MELEE => i64::from(class(a).mIsMelee),
        EE_UNITS_LF_UNIT_ID => with_unit(a, |u| u.rts.mUnitID as i64).unwrap_or(0),
        EE_UNITS_LF_COMPLEX => complex(a) as i64,
        EE_UNITS_LF_WEAPON_INDEX => with_unit(a, |u| u.complex.mWeaponTagPoint as i64).unwrap_or(0),
        EE_UNITS_LF_BUILT => with_unit(a, |u| i64::from(u.complex.mIsBuilt)).unwrap_or(0),
        EE_UNITS_LF_MAX_HIT_POINTS => stats(a).mMaxHitPoints as i64,
        EE_UNITS_LF_LAUNCH_SPEED => {
            f[0] = sf(a as usize).mLaunchSpeed;
            0
        }
        EE_UNITS_LF_SHOOTS_HIGH => i64::from(class(a).mShootsHigh),
        EE_UNITS_LF_STATS_OVER_WALLS => i64::from(sf(a as usize).mCanFireOverWalls),
        EE_UNITS_LF_FIRING_HIGH => with_unit(a, |u| i64::from(u.complex.mIsFiringHigh)).unwrap_or(0),
        EE_UNITS_LF_ANIMATION => with_unit(a, |u| u.complex.mAnimation as i64).unwrap_or(0),
        EE_UNITS_LF_WONDER_SET => stats(a).mWonderUnitSet as i64,
        EE_UNITS_LF_PLAYER => player(a) as i64,
        _ => return None,
    })
}

/// `ee_units_ub_host`'s record cases.
pub(crate) fn ub(op: i32, a: u64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::uu_body::{
        EE_UNITS_UB_AMMO_TYPE, EE_UNITS_UB_CATEGORY, EE_UNITS_UB_CLASS_OF_TYPE, EE_UNITS_UB_CLASS_TECHNOLOGY,
        EE_UNITS_UB_CLASS_TYPE, EE_UNITS_UB_CLEAR_COLLISION_COUNT, EE_UNITS_UB_CLEAR_COLLISION_STATE,
        EE_UNITS_UB_CLEAR_PRODUCTION_TIME, EE_UNITS_UB_COLLISION_STATE, EE_UNITS_UB_COMPLEX_OF, EE_UNITS_UB_DOMAINS,
        EE_UNITS_UB_FIRES_OVER_WALLS, EE_UNITS_UB_GOAL_STATE, EE_UNITS_UB_HEIGHT, EE_UNITS_UB_HIT_FRACTION,
        EE_UNITS_UB_HIT_POINTS, EE_UNITS_UB_IS_BUILT, EE_UNITS_UB_IS_PAID_FOR, EE_UNITS_UB_IS_TOWER,
        EE_UNITS_UB_IS_WALL, EE_UNITS_UB_MAX_HIT_POINTS, EE_UNITS_UB_NEXT_PART, EE_UNITS_UB_PLAYER_OF,
        EE_UNITS_UB_POINT, EE_UNITS_UB_PREVIOUS_PART, EE_UNITS_UB_PRODUCTION_TIME, EE_UNITS_UB_READ_LONG,
        EE_UNITS_UB_SET_HEIGHT, EE_UNITS_UB_SET_LONG, EE_UNITS_UB_SET_PAID_FOR, EE_UNITS_UB_SET_POINT,
        EE_UNITS_UB_SET_UPGRADE_MAX_HIT_POINTS, EE_UNITS_UB_SHOOTS_HIGH, EE_UNITS_UB_SHUTDOWN, EE_UNITS_UB_TILE_SIZE,
        EE_UNITS_UB_TILE_X, EE_UNITS_UB_TILE_Y, EE_UNITS_UB_UNIT_CLASS,
    };
    Some(match op {
        EE_UNITS_UB_UNIT_CLASS => crate::units::rec::unit_class_handle(a) as usize as i64,
        EE_UNITS_UB_CLASS_TYPE => kf(a as usize).mUnitType as i64,
        EE_UNITS_UB_IS_BUILT => {
            let cx = complex(a);
            with_unit(cx, |u| i64::from(u.complex.mIsBuilt)).unwrap_or(0)
        }
        EE_UNITS_UB_HIT_FRACTION => {
            let (hp, st) = with_unit(a, |u| (u.unit.mHitPoints, crate::ids::StatsHandle::opt_raw(u.unit.mStats)))
                .unwrap_or((0, 0));
            (hp as f32 / sf(st).mMaxHitPoints as f32).to_bits() as i64
        }
        EE_UNITS_UB_COMPLEX_OF => complex(a) as i64,
        EE_UNITS_UB_IS_WALL => i64::from(kf(a as usize).mIsWall),
        EE_UNITS_UB_IS_TOWER => i64::from(kf(a as usize).mIsTower),
        EE_UNITS_UB_CATEGORY => kf(a as usize).mCategory as i64,
        EE_UNITS_UB_PREVIOUS_PART => crate::units::rec::with_units(|units| {
            units.get_by_handle(a).map_or(0, |u| units.handle_of_opt(u.complex.mPreviousPart))
        }) as i64,
        EE_UNITS_UB_PRODUCTION_TIME => with_unit(a, |u| u.complex.mProductionTime as i64).unwrap_or(0),
        EE_UNITS_UB_CLEAR_PRODUCTION_TIME => {
            with_unit_mut(a, |u| u.complex.mProductionTime = 0);
            0
        }
        EE_UNITS_UB_TILE_X => with_unit(a, |u| u.rts.mTileX as i64).unwrap_or(0),
        EE_UNITS_UB_TILE_Y => with_unit(a, |u| u.rts.mTileY as i64).unwrap_or(0),
        EE_UNITS_UB_MAX_HIT_POINTS => stats(a).mMaxHitPoints as i64,
        EE_UNITS_UB_PLAYER_OF => player(a) as i64,
        EE_UNITS_UB_NEXT_PART => crate::units::rec::with_units(|units| {
            units.get_by_handle(a).map_or(0, |u| units.handle_of_opt(u.complex.mNextPart))
        }) as i64,
        EE_UNITS_UB_HIT_POINTS => with_unit(a, |u| u.unit.mHitPoints as i64).unwrap_or(0),
        EE_UNITS_UB_IS_PAID_FOR => with_unit(a, |u| i64::from(u.complex.mIsPaidFor)).unwrap_or(0),
        EE_UNITS_UB_SET_PAID_FOR => {
            with_unit_mut(a, |u| u.complex.mIsPaidFor = true);
            0
        }
        EE_UNITS_UB_CLASS_TECHNOLOGY => kf(a as usize).mTechnology as i64,
        EE_UNITS_UB_CLEAR_COLLISION_COUNT => {
            with_unit_mut(a, |u| u.complex.mCollisionResolutionCount = 0.0);
            0
        }
        EE_UNITS_UB_COLLISION_STATE => with_unit(a, |u| u.complex.mCollisionState as i64).unwrap_or(0),
        EE_UNITS_UB_CLEAR_COLLISION_STATE => {
            with_unit_mut(a, |u| u.complex.mCollisionState = 0);
            0
        }
        EE_UNITS_UB_SET_LONG => {
            *rec::<i32>(a as usize, 0) = c as i32;
            0
        }
        EE_UNITS_UB_READ_LONG => *rec::<i32>(a as usize, 0) as i64,
        EE_UNITS_UB_SET_POINT => {
            *rec::<[f32; 3]>(a as usize, 0) = [f[0], f[1], f[2]];
            0
        }
        EE_UNITS_UB_POINT => {
            let p = *rec::<[f32; 3]>(a as usize, 0);
            f[..3].copy_from_slice(&p);
            0
        }
        EE_UNITS_UB_DOMAINS => kf(a as usize).mDomains as i64,
        EE_UNITS_UB_HEIGHT => with_unit(a, |u| u.complex.mHeight.to_bits() as i64).unwrap_or(0),
        EE_UNITS_UB_SET_HEIGHT => {
            with_unit_mut(a, |u| u.complex.mHeight = f32::from_bits(c as u32));
            0
        }
        EE_UNITS_UB_GOAL_STATE => {
            with_unit(a, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as i64).unwrap_or(0)
        }
        EE_UNITS_UB_SET_UPGRADE_MAX_HIT_POINTS => {
            sf(a as usize).mMaxHitPoints = c as i32;
            0
        }
        EE_UNITS_UB_TILE_SIZE => kf(a as usize).mTileSize as i64,
        EE_UNITS_UB_AMMO_TYPE => kf(a as usize).mAmmoType as i64,
        EE_UNITS_UB_SHOOTS_HIGH => i64::from(kf(a as usize).mShootsHigh),
        EE_UNITS_UB_FIRES_OVER_WALLS => i64::from(stats(a).mCanFireOverWalls),
        EE_UNITS_UB_CLASS_OF_TYPE => class_table(c) as i64,
        EE_UNITS_UB_SHUTDOWN => i64::from(ee_base::util::system::ee_util_shutdown_in_progress()),
        _ => return None,
    })
}

/// `ee_units_uu_host_world`'s record cases (the C++ switch's numbers).
pub(crate) fn world(which: i32, a: u64, x: i32) -> Option<u64> {
    Some(match which {
        41 => kf(class_table(i64::from(x))).mWeight as i64 as u64,
        12 => crate::units::rec::with_units(|units| {
            units.get_by_handle(a).map_or(0, |u| units.handle_of_opt(u.complex.mLastResource))
        }),
        20 => {
            if a == 0 {
                -2i64 as u64
            } else {
                with_unit(a, |u| u.rts.mUnitID as i32 as i64 as u64).unwrap_or(0)
            }
        }
        28 => class(a).mUnitType as i64 as u64,
        29 => u64::from(class(a).mIsDeletable),
        30 => with_unit(a, |u| u.unit.mResourceAmount as i64 as u64).unwrap_or(0),
        31 => {
            with_unit_mut(a, |u| u.unit.mResourceAmount = 0);
            0
        }
        37 => complex(a),
        38 => player(a) as u64,
        39 => class(a).mTransportCapacity as i64 as u64,
        40 => with_unit(a, |u| u.complex.mCargoRoom as i64 as u64).unwrap_or(0),
        49 => {
            let k = class(a);
            u64::from(k.mIsWall && !k.mIsTower)
        }
        51 => stats(a).mMaxHitPoints as i64 as u64,
        55 => with_unit(a, |u| u64::from(u.complex.mIsPaidFor)).unwrap_or(0),
        56 => {
            with_unit_mut(a, |u| u.complex.mIsPaidFor = true);
            0
        }
        57 => class(a).mCategory as i64 as u64,
        58 => {
            let cx = complex(a);
            with_unit(cx, |u| u64::from(u.complex.mIsBuilt)).unwrap_or(0)
        }
        _ => return None,
    })
}

/// `ee_units_uu_host_world_f`'s record cases.
pub(crate) fn world_f(which: i32, a: u64) -> Option<f32> {
    Some(match which {
        7 => {
            let cx = complex(a);
            with_unit(cx, |u| u.unit.mHitPoints as f32).unwrap_or(0.0)
        }
        8 => stats(complex(a)).mMaxHitPoints as f32,
        _ => return None,
    })
}

/// `ee_units_uu_host_spot`'s record cases.
pub(crate) fn spot(which: i32, unit: u64) -> Option<i32> {
    Some(match which {
        4 => with_unit(unit, |u| u.unit.mHitPoints as i32).unwrap_or(0),
        5 => i32::from(complex(unit) != 0),
        _ => return None,
    })
}

/// The hosts' cases that only called back into a Rust export (a Rust -> C++ -> Rust round trip): the export is
/// called here. Each arm is its C++ statement.
/// cbindgen:ignore
#[cfg(not(test))]
pub(crate) mod calls {
    use std::os::raw::c_void;

    use super::{with_unit, with_unit_mut};
    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::cu_small::game::ee_units_cu_small;
    use crate::units::dm_body::game::ee_units_dm_body;
    use crate::units::eu_body::game::ee_units_eu_nearest_footprint_tile;
    use crate::units::ucp_people::game::ee_units_ucp_can_convert;
    use crate::units::uu_body::game::ee_units_ub_body;
    use crate::units::uu_fill::game::{ee_units_lf_attach_point, ee_units_lf_ballistic_pitch};

    use crate::units::uu_line::game::ee_units_lf_line_blocked;
    use crate::units::uu_search::game::ee_units_sr_search_along_list;

    fn p(handle: u64) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(handle as usize)
    }

    fn ptr_ref<T>(addr: u64) -> *const T {
        std::ptr::with_exposed_provenance(addr as usize)
    }

    fn ptr_mut<T>(addr: u64) -> *mut T {
        std::ptr::with_exposed_provenance_mut(addr as usize)
    }

    /// `ee_units_sr_host`'s.
    pub(crate) fn sr(op: i32, unit: u64, a: u64, c: i64) -> Option<i64> {
        use crate::units::cu_small::EE_UNITS_CU_S_DO_IGNORE_TARGET;
        use crate::units::uu_body::EE_UNITS_UB_DO_CAN_PRIEST_CONVERT;
        use crate::units::uu_search::{
            EeUnitsSrLine, EE_UNITS_SR_CAN_PRIEST_CONVERT, EE_UNITS_SR_FOOTPRINT_TILE, EE_UNITS_SR_IGNORE,
            EE_UNITS_SR_LINE_BLOCKED, EE_UNITS_SR_REACHABLE,
        };
        // SAFETY: the search runs inside the C++ call that handed over its live objects; `c` is the case's out record
        unsafe {
            Some(match op {
                EE_UNITS_SR_CAN_PRIEST_CONVERT => {
                    i64::from(ee_units_ub_body(EE_UNITS_UB_DO_CAN_PRIEST_CONVERT, unit, a, 0, 0, 0) != 0)
                }
                EE_UNITS_SR_LINE_BLOCKED => {
                    let line = &mut *ptr_mut::<EeUnitsSrLine>(c as u64);
                    i64::from(ee_units_lf_line_blocked(unit, a, &mut line.blocker, &mut line.x, &mut line.y) != 0)
                }
                EE_UNITS_SR_REACHABLE => {
                    let tile = ptr_mut::<i32>(c as u64);
                    i64::from(crate::combat::cg_query::cgq_is_attack_reachable(unit, a, &mut *tile, &mut *tile.add(1)))
                }
                EE_UNITS_SR_IGNORE => {
                    ee_units_cu_small(EE_UNITS_CU_S_DO_IGNORE_TARGET, p(unit), p(a), 0);
                    0
                }
                EE_UNITS_SR_FOOTPRINT_TILE => {
                    let tile = ptr_mut::<i32>(c as u64);
                    ee_units_eu_nearest_footprint_tile(unit, a, &mut *tile, &mut *tile.add(1));
                    0
                }
                _ => return None,
            })
        }
    }

    /// `ee_units_ub_host`'s.
    pub(crate) fn ub(op: i32, a: u64, b: u64, c: i64, d: i64, e: i64) -> Option<i64> {
        use crate::units::cu_small::{EE_UNITS_CU_S_DO_CLEAR_ALL_GOAL_QUEUES, EE_UNITS_CU_S_DO_IGNORE_TARGET};
        use crate::units::dm_body::EE_UNITS_DM_DO_ADD_FOR_UNSEEN;
        use crate::units::uu_body::{
            EE_UNITS_UB_ADD_FOR_UNSEEN, EE_UNITS_UB_APPROACH_ATTACH_POINT, EE_UNITS_UB_BALLISTIC_PITCH,
            EE_UNITS_UB_CAN_CONVERT, EE_UNITS_UB_CLEAR_ALL_GOAL_QUEUES, EE_UNITS_UB_CLEAR_BLOCKING,
            EE_UNITS_UB_CLEAR_BUILD_TARGETS, EE_UNITS_UB_CLEAR_GARRISON, EE_UNITS_UB_DROP_PATH, EE_UNITS_UB_DROP_TILES,
            EE_UNITS_UB_DROP_UNSUITED_GOALS, EE_UNITS_UB_IGNORE_TARGET, EE_UNITS_UB_LINE_TO_UNIT_BLOCKED,
            EE_UNITS_UB_NUM_POWERS, EE_UNITS_UB_OUTERMOST_CARRIER, EE_UNITS_UB_PLAY_EFFECT,
            EE_UNITS_UB_REPLACE_RESEARCH, EE_UNITS_UB_SEARCH_ALONG_LIST,
        };
        // SAFETY: the body runs inside the C++ function that handed over its live objects; the pointers are its own
        unsafe {
            Some(match op {
                EE_UNITS_UB_CLEAR_GARRISON => {
                    with_unit_mut(a, |u| crate::units::u12a_small::clear_garrison(&mut u.complex));
                    0
                }
                EE_UNITS_UB_CLEAR_ALL_GOAL_QUEUES => {
                    ee_units_cu_small(EE_UNITS_CU_S_DO_CLEAR_ALL_GOAL_QUEUES, p(a), std::ptr::null_mut(), 0);
                    0
                }
                EE_UNITS_UB_CLEAR_BUILD_TARGETS => {
                    ee_units_cu_body(crate::units::cu_world::EE_UNITS_CU_DO_CLEAR_BUILD_TARGETS, p(a), 0, 0, 0);
                    0
                }
                EE_UNITS_UB_PLAY_EFFECT => {
                    ee_units_cu_body(crate::units::cu_misc::EE_UNITS_CU_DO_PLAY_EFFECT, p(a), c as i32 as i64, 0, 0);
                    0
                }
                EE_UNITS_UB_DROP_UNSUITED_GOALS => {
                    crate::units::goals::ee_units_unit_drop_unsuited_goals(a, 0);
                    0
                }
                EE_UNITS_UB_ADD_FOR_UNSEEN => {
                    ee_units_dm_body(EE_UNITS_DM_DO_ADD_FOR_UNSEEN, p(a), 0, 0, 0);
                    0
                }
                EE_UNITS_UB_REPLACE_RESEARCH => {
                    ee_units_cu_body(
                        crate::units::cu_cargo::EE_UNITS_CU_DO_REPLACE_RESEARCH,
                        p(a),
                        c as i32 as i64,
                        d as i32 as i64,
                        0,
                    );
                    0
                }
                EE_UNITS_UB_CLEAR_BLOCKING => {
                    ee_units_cu_body(crate::units::cu_world::EE_UNITS_CU_DO_SET_BLOCKING_UNIT, p(a), 0, 0, 0);
                    0
                }
                EE_UNITS_UB_DROP_PATH => {
                    crate::units::waypoints::ee_units_waypoints_drop(a);
                    0
                }
                EE_UNITS_UB_IGNORE_TARGET => {
                    ee_units_cu_small(EE_UNITS_CU_S_DO_IGNORE_TARGET, p(a), p(b), 0);
                    0
                }
                EE_UNITS_UB_OUTERMOST_CARRIER => {
                    crate::units::cu_inline::ee_units_cu_outermost_carrier(ptr_mut(a)) as usize as i64
                }
                EE_UNITS_UB_APPROACH_ATTACH_POINT => {
                    i64::from(ee_units_lf_attach_point(a, &mut *ptr_mut::<[f32; 3]>(b)) != 0)
                }
                EE_UNITS_UB_BALLISTIC_PITCH => {
                    let st = with_unit(a, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or(0);
                    i64::from(
                        ee_units_lf_ballistic_pitch(
                            a,
                            st,
                            *ptr_ref::<[f32; 3]>(b),
                            *ptr_ref::<[f32; 3]>(c as u64),
                            &mut *ptr_mut::<f32>(d as u64),
                        ) != 0,
                    )
                }
                EE_UNITS_UB_LINE_TO_UNIT_BLOCKED => i64::from(
                    ee_units_lf_line_blocked(
                        a,
                        b,
                        &mut *ptr_mut::<u64>(c as u64),
                        &mut *ptr_mut::<i32>(d as u64),
                        &mut *ptr_mut::<i32>(e as u64),
                    ) != 0,
                ),
                EE_UNITS_UB_CAN_CONVERT => {
                    i64::from(ee_units_ucp_can_convert(p(a), p(b), &mut *ptr_mut::<bool>(c as u64)))
                }
                EE_UNITS_UB_SEARCH_ALONG_LIST => {
                    ee_units_sr_search_along_list(a, c as i32 as i32, d as i32 as i32, f32::from_bits(e as u32)) as i64
                }
                EE_UNITS_UB_DROP_TILES => {
                    crate::units::uu_ffi::drop_tiles_handle(c as i32, a);
                    0
                }
                EE_UNITS_UB_NUM_POWERS => crate::tech::civ::ee_tech_civ_power_count() as i64,
                _ => return None,
            })
        }
    }

    /// `ee_units_uu_host_world`'s.
    pub(crate) fn world(which: i32, a: u64, b: u64) -> Option<u64> {
        use crate::units::dm_body::EE_UNITS_DM_DO_ADD_FOR_UNSEEN;
        // SAFETY: the objects are live ones the C++ gave
        {
            match which {
                21 => ee_units_cu_body(
                    crate::units::cu_cargo::EE_UNITS_CU_DO_ADD_BUILD_TARGET,
                    p(a),
                    b as usize as i64,
                    0,
                    0,
                ),
                22 => ee_units_cu_body(crate::units::cu_life::EE_UNITS_CU_DO_CLEAR_GOALS, p(a), 0, 0, 0),
                47 => ee_units_dm_body(EE_UNITS_DM_DO_ADD_FOR_UNSEEN, p(a), 0, 0, 0),
                _ => return None,
            };
        }
        Some(0)
    }

    /// `ee_units_uu_host_world_f`'s.
    pub(crate) fn world_f(which: i32, a: u64, b: u64, f: f32) -> Option<f32> {
        (which == 1).then(|| if crate::combat::cg_query::cgq_in_gather_reach(f, a, b) { 1.0 } else { 0.0 })
    }
}

/// The hosts' cases that read the world, the physics or a player through the world views (ee_sim world view.rs).
/// cbindgen:ignore
#[cfg(not(test))]
pub(crate) mod views {

    use super::player;
    use crate::units::rec::unit_view;
    use crate::units::uu_host::{player_read, read};
    use crate::world::WorldView;

    /// `pl->mEnemies[of->GetPlayerID()]` for the players `pl` and `of` (handles).
    fn enemy(pl: usize, of: usize) -> u64 {
        player_read(pl as u64, |pl| player_read(of as u64, |of| pl.enemy(of.id() as usize)))
    }

    /// `gPhysics->mNumTicksDone` (0 before the physics exists): the UUTL record's tick.
    pub(crate) fn ticks() -> u32 {
        read(|t| WorldView::global(t).and_then(|w| crate::units::rec::physics_saved(&w)).map_or(0, |p| p.mNumTicksDone))
    }

    /// `ee_units_sr_host`'s.
    pub(crate) fn sr(op: i32, unit: u64, a: u64) -> Option<i64> {
        use crate::units::uu_search::{EE_UNITS_SR_ENEMY, EE_UNITS_SR_TICK_RANDOM};
        Some(match op {
            EE_UNITS_SR_ENEMY => i64::from(enemy(player(unit), player(a)) != 0),
            EE_UNITS_SR_TICK_RANDOM => {
                let p = read(|t| crate::units::rec::physics_saved(&WorldView::global(t)?))?;
                i64::from(p.mTickRandom)
            }
            _ => return None,
        })
    }

    /// `ee_units_lf_host`'s.
    pub(crate) fn lf(op: i32, a: u64, b: u64) -> Option<i64> {
        (op == crate::units::uu_fill::EE_UNITS_LF_ALLIED).then(|| i64::from(enemy(player(a), player(b)) == 0))
    }

    /// `ee_units_ub_host`'s.
    pub(crate) fn ub(op: i32, a: u64, c: i64) -> Option<i64> {
        use crate::units::uu_body::{
            EE_UNITS_UB_COMMAND, EE_UNITS_UB_CURRENT_PLAYER, EE_UNITS_UB_FIRST_UNIT, EE_UNITS_UB_GOAL_KIND,
            EE_UNITS_UB_LOADING_SAVED_GAME, EE_UNITS_UB_NEXT_UNIT, EE_UNITS_UB_NUM_PLAYERS, EE_UNITS_UB_PLAYER_AT,
            EE_UNITS_UB_PLAYER_ID, EE_UNITS_UB_TILE_NODE,
        };
        let a = a as usize;
        read(|t| {
            Some(match op {
                EE_UNITS_UB_PLAYER_AT => WorldView::global(t)?.player(c as usize).map_or(0, |p| p.handle() as i64),
                EE_UNITS_UB_CURRENT_PLAYER => WorldView::global(t)?.current_player().map_or(0, |p| p.handle() as i64),
                EE_UNITS_UB_NUM_PLAYERS => WorldView::global(t)?.num_players() as i64,
                EE_UNITS_UB_LOADING_SAVED_GAME => i64::from(WorldView::global(t)?.loading_saved_game()),
                EE_UNITS_UB_PLAYER_ID => player_read(a as u64, |p| Some(i64::from(p.id())))?,
                EE_UNITS_UB_FIRST_UNIT => player_read(a as u64, |p| Some(p.player().objects.mFirstUnit.raw() as i64))?,
                EE_UNITS_UB_NEXT_UNIT => crate::units::rec::with_units(|units| {
                    units.get_by_handle(a as u64).map(|u| units.handle_of_opt(u.rts.mNext) as i64)
                })?,
                EE_UNITS_UB_TILE_NODE => crate::units::rec::with_unit(a as u64, |u| {
                    crate::ids::TileNodeHandle::opt_raw(u.rts.mTileNode) as i64
                })?,
                EE_UNITS_UB_GOAL_KIND => i64::from(crate::units::goal_obj::goal_kind_at(a as usize)),
                EE_UNITS_UB_COMMAND => i64::from(unit_view(t, a as u64)?.command_type()),
                _ => return None,
            })
        })
    }

    /// `ee_units_uu_host_world`'s.
    pub(crate) fn world(which: i32) -> Option<u64> {
        (which == 9).then(|| read(|t| u64::from(WorldView::global(t).is_some_and(|w| w.loading_saved_game()))))
    }
}
