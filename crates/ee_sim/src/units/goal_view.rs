//! The goals' host's plain statements over the world views (the units' lane, round 13, second leg): each
//! `EE_UNITS_GOAL_HOST_*` statement of EEUGRust.cpp's `GoalOp` that reads or stores one member of a Rust record
//! (the unit's, its class's, its stats', its player's, the world's) or that called a unit or class member whose
//! inline body is one call of a Rust entry point, answered here before the C++ table is asked (the three places
//! that call it: rust_goal.rs `OpHost`, goal_split.rs `FfiSplit`, combat goal_objects.rs `TableHost`); their cases
//! left `GoalOp`. `a` and `b` are the operation's handles, `io` its block; the conversions are the C++ returns'.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_body::game::ee_units_cu_body;
use crate::units::cu_body::*;
use crate::units::cu_cargo::*;
use crate::units::cu_life::*;
use crate::units::cu_misc::*;
use crate::units::cu_world::*;
use crate::units::goal_more::{
    EE_UNITS_GOAL_HOST_X_MINING_BEAM_EFFECT, EE_UNITS_GOAL_HOST_X_RESET_EFFECT, EE_UNITS_GOAL_HOST_X_SET_FIRE_EFFECT,
};
use crate::units::goal_split::*;
use crate::units::rust_goal::*;
fn edit_unit(unit: u64, f: impl FnOnce(&mut crate::world::unit::Unit)) -> Option<i64> {
    crate::units::rec::with_unit_mut(unit, |u| {
        f(u);
        0
    })
}
use crate::world::view::{ClassView, PlayerView, WorldRead, WorldView};
use std::cell::Cell;
use std::os::raw::c_void;

/// `kResourceAny`
const RESOURCE_ANY: u64 = 1;

thread_local! {
    /// The statements' shared locals that were EEUGRust.cpp's file statics (units round 16): `CanCastAt`'s point (in
    /// and out), the mining beam's effect, the line of fire's blocker and last tile.
    static CAST: Cell<[f32; 3]> = const { Cell::new([0.0; 3]) };
    static EFFECT: Cell<u32> = const { Cell::new(0) };
    static BLOCKER: Cell<u64> = const { Cell::new(0) };
    static BLOCK_TILE: Cell<[i32; 2]> = const { Cell::new([0; 2]) };
}

/// A cell's address for the C++ statement that still writes it (`io.i[7]`, which those statements leave unused).
fn addr<T>(cell: &'static std::thread::LocalKey<Cell<T>>) -> i64 {
    cell.with(|c| c.as_ptr() as usize as i64)
}

/// The statement `op` of the goals' host when it is a plain one (None for the C++ table's).
pub(crate) fn goal_view(op: i32, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> Option<i64> {
    // SAFETY: a goal body runs inside the C++ call that handed out the host, which holds the world; the handles are
    // the live objects the C++ dereferenced as such
    {
        // SAFETY: the statement on the objects its body passed (unverified: census-laundering.md)
        if let Some(v) = unsafe { crate::units::goal_fwd_view::goal_fwd(op, a, b, io) } {
            return Some(v);
        }
        match op {
            EE_UNITS_GOAL_HOST_CAN_CAST_AT => {
                io.i[7] = addr(&CAST);
                return None;
            }
            EE_UNITS_GOAL_HOST_X_MINING_BEAM_EFFECT => {
                io.i[7] = addr(&EFFECT);
                return None;
            }
            EE_UNITS_GOAL_HOST_X_RESET_EFFECT => {
                EFFECT.set(0);
                return Some(0);
            }
            EE_UNITS_GOAL_HOST_LINE_TO_UNIT_BLOCKED => {
                let mut tile = BLOCK_TILE.get();
                let mut blocker = BLOCKER.get();
                let [x, y] = &mut tile;
                let blocked = crate::units::uu_line::game::ee_units_lf_line_blocked(a, b, &mut blocker, x, y);
                BLOCKER.set(blocker);
                BLOCK_TILE.set(tile);
                return Some(i64::from(blocked != 0));
            }
            // units round 16 (fork C): the one-call statements
            EE_UNITS_GOAL_HOST_REGROW => {
                let w = crate::units::eu_more::EE_UNITS_EUM_DO_REGROW_FOREST;
                crate::units::eu_more::game::ee_units_eu_more(w, a as usize as _, b as usize as _, 0, 0);
                return Some(0);
            }
            crate::combat::goal_heal::EE_COMBAT_G_RELEASE_HEAL_EFFECT => {
                let w = crate::units::cu_small::EE_UNITS_CU_S_DO_RELEASE_HEAL_EFFECT;
                crate::units::cu_small::game::ee_units_cu_small(w, a as usize as _, std::ptr::null_mut(), 0);
                return Some(0);
            }
            _ => {}
        }
        let t = WorldRead::begin();
        let u = || crate::units::rec::unit_view(&t, a);
        let o = || crate::units::rec::unit_view(&t, b);
        let p = |h: u64| h as usize as *mut c_void;
        let i0 = io.i[0];
        Some(match op {
            EE_UNITS_GOAL_HOST_X_UNIT_PLAYER_ID => i64::from(u()?.player()?.id()),
            EE_UNITS_GOAL_HOST_X_CLASS_DOMAINS => i64::from(u()?.class()?.domains()),
            EE_UNITS_GOAL_HOST_X_CLASS_UNIT_TYPE => u()?.class()?.unit_type() as i64,
            EE_UNITS_GOAL_HOST_X_CLASS_TABLE => {
                ClassView::by_index(&t, i0 as i32 as usize).map_or(0, |k| k.handle() as i64)
            }
            EE_UNITS_GOAL_HOST_X_CLASS_TECHNOLOGY => ClassView::of(&t, a)?.technology(),
            EE_UNITS_GOAL_HOST_X_UNIT_PLAYER => u()?.player().map_or(0, |q| q.handle() as i64),
            EE_UNITS_GOAL_HOST_X_PLAYER_HAS_TECH => i64::from(PlayerView::of(&t, a)?.tech_tree().is_some()),
            EE_UNITS_GOAL_HOST_X_CURRENT_PLAYER => {
                let w = WorldView::global(&t)?;
                w.player(w.current_player_index() as usize).map_or(0, |q| q.handle() as i64)
            }
            EE_UNITS_GOAL_HOST_X_CREATION_SOUND => u()?.stats()?.links().mCreationSound.raw() as i64,
            EE_UNITS_GOAL_HOST_X_NEXT_PART => u()?.next_part_handle() as i64,
            EE_UNITS_GOAL_HOST_X_COMPUTER_PLAYER => u()?.player()?.computer_player_handle() as i64,
            EE_UNITS_GOAL_HOST_X_GATHER_TIME => *u()?.stats()?.upgrade().fields.mGatherTimes.get(i0 as usize)? as i64,
            EE_UNITS_GOAL_HOST_X_SET_WORK_TIMER => edit_unit(a, |u| u.complex.mWorkTimer = i0 as i32)?,
            EE_UNITS_GOAL_HOST_X_SET_FIRE_EFFECT => {
                let eff = EFFECT.get();
                edit_unit(a, |u| u.complex.mFireEffect.mValue = eff)?
            }
            EE_UNITS_GOAL_HOST_X_ADD_RESOURCE_AMOUNT => edit_unit(a, |u| u.unit.mResourceAmount += 1)?,
            EE_UNITS_GOAL_HOST_HAS_CARGO => {
                let u = u()?;
                i64::from((0..u.cargo_len()).any(|i| u.cargo_handle(i) == b))
            }
            EE_UNITS_GOAL_HOST_X_CAN_TAKE => {
                let kind = o()?.resource_type();
                i64::from(kind == RESOURCE_ANY || kind == i0 as u32 as u64)
            }
            // the one-call members
            EE_UNITS_GOAL_HOST_X_START_ACTION => {
                let action = i0 as u32 as i32 as i64;
                ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(a), action, 0, 0);
                0
            }
            EE_UNITS_GOAL_HOST_DROP_PATH => {
                crate::units::waypoints::ee_units_waypoints_drop(a);
                0
            }
            EE_UNITS_GOAL_HOST_FIRE_CARGO => {
                let class = u()?.class()?.handle();
                crate::units::ucn_noted::ee_units_ucn_fire_shot(class, a);
                0
            }
            EE_UNITS_GOAL_HOST_ACTION_CHANGED => {
                let class = u()?.class()?.handle();
                let w = crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
                crate::units::uck_kinds::game::ee_units_uck_call(w, p(class), p(a), 0, 0, 0, 0.0);
                0
            }
            EE_UNITS_GOAL_HOST_CLEAR_GOALS => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_CLEAR_GOALS, p(a), long(b as i64), 0, 0))
            }
            EE_UNITS_GOAL_HOST_LOAD_CARGO => long(ee_units_cu_body(EE_UNITS_CU_DO_LOAD_CARGO, p(a), b as i64, 0, 0)),
            EE_UNITS_GOAL_HOST_GARRISON_UNIT => {
                i64::from(ee_units_cu_body(EE_UNITS_CU_DO_GARRISON_UNIT, p(a), b as i64, 0, 0) != 0)
            }
            EE_UNITS_GOAL_HOST_X_SET_BUILT => done(ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, p(a), 1, 1, 1)),
            EE_UNITS_GOAL_HOST_PLAY_EFFECT => done(ee_units_cu_body(EE_UNITS_CU_DO_PLAY_EFFECT, p(a), long(i0), 0, 0)),
            EE_UNITS_GOAL_HOST_X_KILL => done(ee_units_cu_body(EE_UNITS_CU_DO_KILL, p(a), 0, 0, 0)),
            EE_UNITS_GOAL_HOST_X_FULL_HIT_POINTS => {
                let max = u()?.stats()?.max_hit_points();
                set_hit_points(a, max)
            }
            EE_UNITS_GOAL_HOST_SET_HIT_POINTS => set_hit_points(a, long(i0)),
            EE_UNITS_GOAL_HOST_FACE_TARGET => {
                let w = crate::units::cu_more::EE_UNITS_CUM_DO_FACE_TARGET;
                crate::units::cu_more::game::ee_units_cu_more(w, a, b as i64, 0, 0, 0.0, 0.0, 0.0, None, None);
                0
            }
            EE_UNITS_GOAL_HOST_X_PART_FINISHED => {
                let w = crate::units::cu_small::EE_UNITS_CU_S_DO_PART_FINISHED;
                crate::units::cu_small::game::ee_units_cu_small(w, p(a), std::ptr::null_mut(), 0);
                0
            }
            EE_UNITS_GOAL_HOST_SET_GATHERED => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_GATHERED_RESOURCE, p(a), b as i64, 0, 0))
            }
            EE_UNITS_GOAL_HOST_RELEASE_FIRE => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_RELEASE_FIRE_EFFECT, p(a), 0, 0, 0))
            }
            EE_UNITS_GOAL_HOST_X_SET_LAST_RESOURCE => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_LAST_RESOURCE, p(a), b as i64, 0, 0))
            }
            EE_UNITS_GOAL_HOST_X_DEPLETE_ONE => {
                let w = crate::units::eu_body::EE_UNITS_EU_DO_DEPLETE_RESOURCE;
                done(crate::units::eu_body::game::ee_units_eu_body(w, p(a), 1, 0, 0))
            }
            _ => return None,
        })
    }
}

fn long(v: i64) -> i64 {
    v as i32 as i64
}

/// A statement's answer: 0 (the member returned nothing).
fn done(_: i64) -> i64 {
    0
}

/// `SetHitPoints(value)` of the unit `unit`.
fn set_hit_points(unit: u64, value: i64) -> i64 {
    let w = crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS;
    crate::units::eu_body::game::run_eu(w, unit, (value, 0, 0));
    0
}

/// `ee_units_gt_host`'s plain statements (the tree gathering's: `a` a unit or a tile node, `b` a unit; EEUGRust.cpp).
pub(crate) fn gt_view(op: i32, a: u64, b: u64, c: i64, d: i64) -> Option<i64> {
    use crate::units::uu_gather_tree::*;
    crate::units::goal_obj::with_world_read(|t| {
        let u = || crate::units::rec::unit_view(t, a);
        Some(match op {
            EE_UNITS_GT_RESOURCE_AMOUNT => u()?.resource_amount(),
            EE_UNITS_GT_RESOURCE_TYPE => u()?.resource_type() as i64,
            EE_UNITS_GT_CLEAR_RESOURCE_AMOUNT => edit_unit(a, |u| u.unit.mResourceAmount = 0)?,
            EE_UNITS_GT_TILE_X => u()?.tile_xy().0,
            EE_UNITS_GT_TILE_Y => u()?.tile_xy().1,
            EE_UNITS_GT_LINE_OF_SIGHT => {
                let u = u()?;
                let sight: f32 = u.stats()?.upgrade().fields.mLineOfSight;
                i64::from((sight + u.sight()).to_bits())
            }
            EE_UNITS_GT_PLAYER => u()?.player().map_or(0, |q| q.handle() as i64),
            // `CanTake(b, kResourceWood)` asks the unit's own resource type
            EE_UNITS_GT_CAN_TAKE => {
                let kind = u()?.resource_type();
                i64::from(kind == RESOURCE_ANY || kind == 3)
            }
            EE_UNITS_GT_MAP_TILE => {
                let map = WorldView::global(t)?.map()?;
                map.tile(c as i32 as i64, d as i32 as i64).map_or(0, |k| k.handle() as i64)
            }
            EE_UNITS_GT_FIRST_NODE => {
                crate::units::host_fwd::with_tile(a, |tl| crate::world::map::tile_cursor::first(tl) as i64).unwrap_or(0)
            }
            EE_UNITS_GT_NODE_UNIT => crate::world::map::tile_cursor::unit(a) as i64,
            EE_UNITS_GT_NEXT_NODE => crate::world::map::tile_cursor::next(a) as i64,
            EE_UNITS_GT_SET_GATHERED => {
                // SAFETY: the member's call on the live unit
                done({
                    ee_units_cu_body(EE_UNITS_CU_DO_SET_GATHERED_RESOURCE, a as usize as *mut c_void, b as i64, 0, 0)
                })
            }
            EE_UNITS_GT_FAMILY => u()?.class()?.family() as i64,
            _ => return None,
        })
    })
}
