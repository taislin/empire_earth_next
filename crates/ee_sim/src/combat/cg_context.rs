//! The combat queries' context and host (units round 21: were EEComplexUnit.cpp's `EEQueryContext`, `EEQueryHostOf`,
//! `EEWorldOp` and the C++ trampoline `ee_units_cg_query`): one context per query call, made here on the stack, so
//! nested queries each have their own. Its record comes first (cg_view.rs answers the statements on it), then
//! Attacked's units near the attacked unit and EEIsSeenBy's footprint tiles as Rust lists. The host's statements
//! that reach other lanes' C++ (the model's parts and tag points, the physical model's intersection, the tiles'
//! sight, the to-hit table, the player's upgrades) are `ee_units_cgq_host`'s cases; the rest are answered here.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::cell::RefCell;
use std::ffi::c_void;

use crate::combat::cg_query::QueryContext;
use crate::combat::cg_world::*;
use crate::combat::reads::*;
use crate::combat::world::*;
use crate::combat::world_views::{read_unit, unit_view};
use crate::world::view::{ClassView, StatsView, UnitView, WorldRead};

fn p(h: u64) -> *mut c_void {
    core::ptr::with_exposed_provenance_mut(h as usize)
}

fn ptr_of<T>(h: u64) -> *const T {
    core::ptr::with_exposed_provenance(h as usize)
}

fn ptr_mut<T>(h: u64) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h as usize)
}

/// `object` read through the world views (a live unit the query was handed).
fn unit<R>(object: u64, f: impl FnOnce(&UnitView<'_>) -> Option<R>) -> Option<R> {
    crate::combat::world_views::with_read(|t| unit_view(t, object).and_then(|u| f(&u)))
}

/// The gate class's `IsSidePart(object's complex unit)`: the last part with one before it, or the one before
/// (None: no unit).
pub(crate) fn side_part(object: u64) -> Option<bool> {
    unit(object, |u| {
        let g = u.complex_unit()?;
        let (next, previous) = (g.next_part_handle(), g.previous_part_handle());
        let after_next = if next != 0 { unit(next, |n| Some(n.next_part_handle())).unwrap_or(0) } else { 0 };
        let middle = next != 0 && after_next == 0 && previous != 0;
        Some((next == 0 && previous != 0) || middle)
    })
}

/// Its behaviour's `CanMoveFreely(object)` (EEUnitBehavior.h; None: no unit or class).
pub(crate) fn moves_freely(object: u64) -> Option<bool> {
    let behavior = crate::world::unit_fields::behavior_ptr(read_unit(object, |u| u.complex.mBehavior)?);
    if behavior.is_null() {
        return None;
    }
    let melee: bool = unit(object, |u| Some(u.class()?.unit_class().fields.mIsMelee))?;
    // SAFETY: a live complex unit's behaviour (its record is its only base)
    let b = unsafe { &*behavior };
    Some(b.mCanMoveFreely || (melee && b.mMeleeCanMoveFreely) || (!melee && b.mRangedCanMoveFreely))
}

/// `EEQueryRead`'s reads left after the views' (reads.rs asks those first).
fn read(ctx: Option<&RefCell<QueryContext>>, code: i32, object: u64, _arg: i32) -> u32 {
    let me = ctx.map_or(0, |c| c.borrow().unit);
    // SAFETY: `object` and `me` are live unit handles from the active combat query
    let answer = unsafe {
        match code {
            EE_COMBAT_Q_DISTANCE_SQUARED => {
                let (a, b) = (unit(me, |u| Some(u.transform())), unit(object, |u| Some(u.transform())));
                a.zip(b).map(|(a, b)| crate::units::u12a_small::game::cu_distance_squared(&a, &b).to_bits())
            }
            // the gate class's IsSidePart(object's complex unit): the last part with one before it, or the one before
            EE_COMBAT_Q_SIDE_PART => side_part(object).map(u32::from),
            EE_COMBAT_Q_GOAL_B1C => {
                unit(object, |u| Some(u32::from(crate::units::goal_obj::goal_b1c(u.goal_handle()))))
            }
            EE_COMBAT_Q_MOVES_FREELY => moves_freely(object).map(u32::from),
            // units round 22 (were the C++ host's): the unit's top speed (its pace in a group)
            crate::combat::leaves::EE_COMBAT_Q_MAX_VELOCITY => {
                use crate::units::pm_flight::{unit_rate, EE_UNITS_PM_RATE_MAX_VELOCITY};
                Some(unit_rate(object, EE_UNITS_PM_RATE_MAX_VELOCITY).to_bits())
            }
            EE_COMBAT_Q_MODEL => Some(u32::from(!crate::units::host_fwd::unit_pm_model(object).is_null())),
            EE_COMBAT_Q_DUMMY_HEAD => Some(u32::from(object == 0 || crate::units::host_fwd::is_dummy_head(object))),
            EE_COMBAT_Q_HIGH_TECH_TOOLS => {
                let player = crate::units::rec::unit_player_handle(object);
                let epoch = crate::units::host_fwd::player_epoch(player);
                Some(crate::units::host_fwd::epoch_high_tech_tools(epoch) as u32)
            }
            EE_COMBAT_Q_TAG_COUNT => {
                let anim = read_unit(object, |u| u.complex.mAnimation as usize).unwrap_or(0);
                let model = crate::units::host_fwd::unit_model(object);
                let tags = (crate::host::game().ee_units_gobj_tag_points)(ptr_of(model), anim);
                Some((crate::host::game().ee_units_tag_op)(0, tags, 0).1 as u32)
            }
            EE_COMBAT_Q_TURRET_PARTS => {
                let model = crate::units::host_fwd::unit_model(object);
                Some((crate::host::game().ee_units_gobj_vec_len)(ptr_of(model), 0) as u32)
            }
            _ => None,
        }
    };
    answer.unwrap_or(0)
}

/// `EEQueryHandle`: every read is the views' (cg_view.rs).
fn handle(_ctx: Option<&RefCell<QueryContext>>, _code: i32, _object: u64, _arg: i32) -> u64 {
    0
}

/// `EEQueryAct`: every statement is the views' (cg_view.rs).
fn act(_ctx: Option<&RefCell<QueryContext>>, _code: i32, _object: u64, _arg: i32) {}

/// `mPhysicalModel.GetLocation()`'s rows.
fn location(_ctx: Option<&RefCell<QueryContext>>, object: u64) -> [f32; 16] {
    let m = unit(object, |u| Some(u.transform())).unwrap_or_default();
    [
        m[0][0], m[0][1], m[0][2], m[0][3], m[1][0], m[1][1], m[1][2], m[1][3], m[2][0], m[2][1], m[2][2], m[2][3],
        m[3][0], m[3][1], m[3][2], m[3][3],
    ]
}

/// `EERuleFloat(n)` (ee/EERulesWorld.h): a constant, or the world table's value it names.
fn rule_float(n: &ee_data::rules::RuleNumber) -> f32 {
    if n.world_row < 0 {
        return n.float;
    }
    let e = ee_data::tables::ee_data_world_entry(n.world_row as u32);
    match n.world_value {
        0 => e.mFloatValue,
        1 => e.mFloatValue2,
        2 => e.mLongValue as u32 as f32,
        _ => e.mLongValue2 as f32,
    }
}

/// `EEWorldOp`'s statements left after the views' (world.rs, cg_world.rs and cg_view.rs ask theirs first).
fn op(ctx: Option<&RefCell<QueryContext>>, code: i32, object: u64, other: u64, a: &mut EeCombatWorldArgs) -> u64 {
    let bits = |v: f32| u64::from(v.to_bits());
    let ctx = ctx.expect("query context");
    // SAFETY: (every call below) the handles/goals in the active combat query are live
    unsafe {
        match code {
            EE_COMBAT_W_AG_NEW_LOCATION => {
                let [x, y, _] = unit(other, |u| Some(u.location())).unwrap_or_default();
                let goal =
                    crate::units::goal_calls::ee_units_goal_new_location(false, x, y, 0.0, false, false, 0.0, false, 0);
                ctx.borrow_mut().attacked_goal = goal as usize as u64;
                0
            }
            EE_COMBAT_W_AG_NEW_ATTACK => {
                use crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK;
                let goal = crate::units::goal_calls::ee_units_goal_new_call(
                    2,
                    false,
                    EE_COMBAT_GOAL_NEW_ATTACK,
                    object,
                    other,
                    0,
                    0,
                    0,
                );
                ctx.borrow_mut().attacked_goal = goal as usize as u64;
                0
            }
            EE_COMBAT_W_NEAR_LIST => 0,
            EE_COMBAT_W_NEAR_UNIT => ctx.borrow().near[a[0] as usize],
            EE_COMBAT_W_HELP_CLONE => {
                let attacked_goal = ctx.borrow().attacked_goal;
                let goal = ptr_mut::<crate::units::goal_obj::EeUnitsGoalBase>(attacked_goal);
                let what = crate::units::rust_goal::EE_UNITS_GOAL_CLONE;
                let clone = crate::units::goal_obj::ee_units_goal_call(
                    what,
                    goal,
                    0,
                    u64::from(crate::units::goal_obj::goal_b1c(attacked_goal)),
                    std::ptr::null_mut(),
                );
                ctx.borrow_mut().help_goal = clone as u64;
                0
            }
            EE_COMBAT_W_HELP_HAS_ACTION => {
                let script = class_script(object);
                let action = start_action(ctx.borrow().help_goal);
                u64::from(crate::units::script::ee_units_script_find(script, action) != 0)
            }
            EE_COMBAT_W_HELP_START_ACTION => {
                use crate::units::cu_body::{game::ee_units_cu_body, EE_UNITS_CU_DO_START_ACTION};
                let action = start_action(ctx.borrow().help_goal);
                ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(object), action as i64, 0, 0);
                0
            }
            EE_COMBAT_W_SHOT_EFFECT_AT => {
                use crate::world::effects::{effects, EffectPlace, EffectRequest};
                let (class, at) = {
                    let c = ctx.borrow();
                    (c.class, c.point)
                };
                let effect = shot_effect(class);
                let place = EffectPlace::UnitToPoint { unit: object, at, goal_index: 0 };
                effects().create(&EffectRequest { graphic_effect: effect, place });
                0
            }
            EE_COMBAT_W_DI_WEAPON_FACTOR => {
                let weapon = unit(other, |u| u.class().map(|k| weapon_of(&k))).unwrap_or(0);
                bits(ee_data::tables::weapon_to_hit_factor(weapon as usize, a[0] as usize))
            }
            EE_COMBAT_W_RULE_FANATIC_FACTOR => bits(rule_float(&crate::tech::civ::rules().combat.fanatic_factor)),
            crate::combat::damage::EE_COMBAT_W_ELEVATION => {
                use crate::units::uc_rest::{game::ee_units_uc_rest_f, EE_UNITS_UC_DO_R_ELEVATION_FACTOR};
                let class = ctx.borrow().class;
                bits(ee_units_uc_rest_f(EE_UNITS_UC_DO_R_ELEVATION_FACTOR, p(class), p(object), other, 0.0, 0.0, 0.0))
            }
            EE_COMBAT_W_HC_SPECIAL_WEAPON => {
                let t = WorldRead::begin();
                ClassView::by_index(&t, 777).map_or(0, |k| k.handle())
            }
            EE_COMBAT_W_HC_UPGRADE_ATTACK => bits(upgrade_attack(a[0] as u64)),
            crate::combat::damage::EE_COMBAT_W_UNIT_DAMAGED => {
                let (class, complex) =
                    unit(object, |u| Some((u.class().map_or(0, |k| k.handle()), u.complex_unit_handle())))
                        .unwrap_or((0, 0));
                crate::units::cls_status_host::ee_units_st_unit_damaged(class, complex);
                0
            }
            EE_COMBAT_W_PATH_START_AT => {
                // `GetPathStart(a[0], a[1])`: the point and the length out, each if asked
                if let Some((point, length)) = crate::units::waypoints::list(object).path_start() {
                    let (out, out_length) = (ptr_mut::<[f32; 3]>(a[0] as u64), ptr_mut::<f32>(a[1] as u64));
                    if !out.is_null() {
                        *out = point;
                    }
                    if !out_length.is_null() {
                        *out_length = length;
                    }
                }
                0
            }
            crate::combat::leaves::EE_COMBAT_W_FOOTPRINT => {
                let mut tiles = Vec::new();
                crate::units::uu_ffi::unit_tiles(0, object, &mut tiles);
                let len = tiles.len() as u64;
                ctx.borrow_mut().footprint = tiles;
                len
            }
            EE_COMBAT_W_FOOTPRINT_X => ctx.borrow().footprint[a[0] as usize][0] as i32 as i64 as u64,
            EE_COMBAT_W_FOOTPRINT_Y => ctx.borrow().footprint[a[0] as usize][1] as i32 as i64 as u64,
            EE_COMBAT_W_GOAL_LOCATION_AT => {
                use crate::units::rust_goal::EE_UNITS_GOAL_LOCATION;
                let goal = unit(object, |u| Some(u.active_goal_handle())).unwrap_or(0);
                let point = ptr_mut::<[f32; 3]>(a[0] as u64);
                crate::units::goal_calls::ee_units_goal_point(
                    EE_UNITS_GOAL_LOCATION,
                    ptr_of(goal),
                    0,
                    &mut *point,
                    true,
                );
                0
            }
            // units round 22 (were the C++ host's)
            EE_COMBAT_W_CAN_ATTACK_CLASS => {
                let class = crate::units::rec::unit_class_handle(other);
                u64::from(crate::units::ag_host::can_attack_class(object, class))
            }
            EE_COMBAT_W_DI_ATTACK_FACTOR => {
                let player = |u: u64| unit(u, |v| v.player().map(|p| p.id())).unwrap_or(0) as u32;
                let class = crate::units::rec::unit_class_handle(other);
                let factor = crate::combat::captured::ee_combat_attack_factor_of(
                    a[0] as i32,
                    class,
                    player(object),
                    player(other),
                );
                bits(factor)
            }
            // (unsigned long)(long) and (unsigned long) of the int64s: the same low bits
            EE_COMBAT_W_TS_TILE_AT_LOCATION | EE_COMBAT_W_TS_TILE => crate::units::cu_view::map_tile(a[0], a[1]) as u64,
            EE_COMBAT_W_TS_SEEN => u64::from(crate::units::cu_view::tile_seen(a[0] as u64, object, 1)),
            EE_COMBAT_W_TS_VISIBLE => {
                let t = WorldRead::begin();
                let player = crate::world::view::PlayerView::of(&t, object).map_or(0, |p| p.id() as usize);
                let tile = crate::world::view::TileView::of(&t, a[0] as u64);
                u64::from(tile.is_some_and(|k| k.visibility(player) > 1))
            }
            EE_COMBAT_W_HC_UPGRADE => {
                let unit_type =
                    (*crate::units::host_fwd::at::<crate::world::UnitClass>(a[0] as u64, 0)).fields.mUnitType as usize;
                let player = crate::units::rec::unit_player_handle(object);
                crate::units::player_upgrades::at(player, unit_type)
            }
            EE_COMBAT_W_DM_HAS_MODEL => {
                let model = crate::units::host_fwd::unit_model(object);
                u64::from(!(crate::host::game().ee_units_gobj_main_model)(ptr_of(model)).is_null())
            }
            EE_COMBAT_W_DM_DEFAULT_POINT => {
                let model = crate::units::host_fwd::unit_model(object);
                (crate::host::game().ee_units_gobj_point)(ptr_of(model), false, ptr_mut(a[0] as u64));
                0
            }
            _ => 0,
        }
    }
}

/// `object->GetClass()->mAIScript`
fn class_script(object: u64) -> u64 {
    unit(object, |u| Some(u.class()?.links().mAIScript.raw() as u64)).unwrap_or(0)
}

/// `class->mShotEffect`
fn shot_effect(class: u64) -> u64 {
    crate::combat::world_views::read_class(class, |k| k.links.mShotEffect.raw() as u64).unwrap_or(0)
}

/// the class's `mWeapon`
fn weapon_of(k: &ClassView<'_>) -> i32 {
    k.unit_class().fields.mWeapon
}

/// upgrade `stats`'s `GetAttack()`
fn upgrade_attack(stats: u64) -> f32 {
    // SAFETY: the live upgrade (the world held)
    unsafe {
        let t = WorldRead::begin();
        StatsView::of(&t, stats).map_or(0.0, |s| s.upgrade().fields.mAttack)
    }
}

/// `mHelpGoal->GetStartAction()`
fn start_action(help_goal: u64) -> i32 {
    let what = crate::units::rust_goal::EE_UNITS_GOAL_START_ACTION;
    let goal = ptr_mut::<crate::units::goal_obj::EeUnitsGoalBase>(help_goal);
    crate::units::goal_obj::ee_units_goal_call(what, goal, 0, 0, std::ptr::null_mut()) as i32
}

/// `body` over a new context and host of `unit`, `goal` and `class` (the call's).
pub(crate) fn with_context(unit: u64, goal: u64, class: u64, body: &mut dyn FnMut(&EeCombatWorldHost<'_>)) {
    let c = RefCell::new(QueryContext { unit, goal, class, ..QueryContext::default() });
    fn intersects(
        ctx: Option<&RefCell<QueryContext>>,
        candidate: u64,
        line: Option<&[f32; 6]>,
        lod: u32,
        scale: f32,
    ) -> i32 {
        let me = ctx.map_or(0, |c| c.borrow().unit);
        // SAFETY: `me` and `candidate` are live unit handles in the active combat query
        unsafe {
            let a = &*std::ptr::with_exposed_provenance::<crate::world::unit::Unit>(me as usize);
            let b = &*std::ptr::with_exposed_provenance::<crate::world::unit::Unit>(candidate as usize);
            (crate::host::game().ee_units_cgq_intersects)(a, b, line, lod, scale)
        }
    }
    let query = EeCombatQueryHost {
        ctx: Some(&c),
        read,
        handle,
        act,
        location,
        intersects,
        footprint_tile: crate::combat::cg_query::footprint_tile,
    };
    body(&EeCombatWorldHost { query, op, class });
}
