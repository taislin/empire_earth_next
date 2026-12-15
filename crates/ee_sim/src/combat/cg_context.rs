//! Each nested combat query keeps its own context. Temporary geometry and footprint
//! data belong to the operation that consumes them.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::rust_goal::GoalAction;
use std::cell::RefCell;

use crate::combat::cg_query::QueryContext;
use crate::combat::reads::*;
use crate::combat::world::*;
use crate::combat::world_views::{inspect_or_global, read_world};
use crate::world::game_hooks::GameWorld;
use crate::world::view::UnitView;

/// `object` read through the world views (a live unit the query was handed).
fn unit<R>(
    owner: Option<&dyn GameWorld>,
    object: u64,
    f: impl FnOnce(&crate::World, &UnitView<'_>) -> Option<R>,
) -> Option<R> {
    inspect_or_global(owner, |w| f(w, &UnitView::from_world_handle(w, object)?))
}

pub(crate) fn side_part_for(owner: Option<&dyn GameWorld>, object: u64) -> Option<bool> {
    inspect_or_global(owner, |w| {
        let u = UnitView::from_world_handle(w, object)?;
        let g = u.complex_unit_in(w)?;
        let (next, previous) = (g.next_part_id(), g.previous_part_id());
        let after_next = next.and_then(|nid| UnitView::from_world_id(w, nid)?.next_part_id());
        let middle = next.is_some() && after_next.is_none() && previous.is_some();
        Some((next.is_none() && previous.is_some()) || middle)
    })
}

/// The gate class's `IsSidePart(object's complex unit)`: the last part with one before it, or the one before
/// (None: no unit).
pub(crate) fn side_part(object: u64) -> Option<bool> {
    side_part_for(None, object)
}

pub(crate) fn moves_freely_for(owner: Option<&dyn GameWorld>, object: u64) -> Option<bool> {
    inspect_or_global(owner, |w| {
        let u = w.units().get_by_handle(object)?;
        let b = crate::world::unit_fields::behavior_fields(u.complex.mBehavior)?;
        let melee = w.class(u.unit.mUnitClass?)?.fields.mIsMelee;
        Some(b.mCanMoveFreely || (melee && b.mMeleeCanMoveFreely) || (!melee && b.mRangedCanMoveFreely))
    })
}

/// Its behaviour's `CanMoveFreely(object)` (EEUnitBehavior.h; None: no unit or class).
pub(crate) fn moves_freely(object: u64) -> Option<bool> {
    moves_freely_for(None, object)
}

/// `mPhysicalModel.GetLocation()`'s rows.
fn location(_ctx: Option<&RefCell<QueryContext>>, object: u64) -> [f32; 16] {
    let m = unit(None, object, |w, u| Some(u.transform_in(w))).unwrap_or_default();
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

pub(super) fn damage_inputs(
    owner: Option<&dyn GameWorld>,
    source: u64,
    target: u64,
    factors: Option<(i32, i32)>,
    i: &mut crate::combat::EeCombatDamageIn,
) {
    if let Some((ammo, weapon)) = factors {
        i.attack_factor = crate::combat::captured::attack_factor_for(owner, source, target, Some(ammo));
        let column = unit(owner, target, |w, u| u.class_in(w).map(|k| k.unit_class().fields.mWeapon)).unwrap_or(0);
        i.weapon_factor = ee_data::tables::weapon_to_hit_factor(column as usize, weapon as usize);
    }
    let rules = &crate::tech::civ::rules().combat;
    i.minimum_damage = rules.minimum_damage as i32;
    i.fanatic_factor = rule_float(&rules.fanatic_factor);
    i.elevation_step = rules.elevation_step;
    i.ally_factor = rules.ally_factor;
    i.herd_ally_factor = rules.herd_ally_factor;
    i.trample_damage = rules.trample_damage as i32;
    i.trample_threshold = rules.trample_threshold;
}

pub(super) fn notify_damage(owner: Option<&dyn GameWorld>, victim: u64) {
    let roll = inspect_or_global(owner, |world| {
        crate::units::cls_status::DamageRoll::prepare(world, world.units().get_by_handle(victim)?)
    });
    if let Some(roll) = roll {
        roll.apply();
    }
}

pub(super) fn goal_location(owner: Option<&dyn GameWorld>, object: u64) -> ee_base::math::types::Ge3DPoint {
    let goal = unit(owner, object, |_, u| Some(u.active_goal_handle())).unwrap_or(0);
    let mut p = [0.; 3];
    crate::units::goal_calls::ee_units_goal_point(GoalAction::Location, goal, 0, &mut p, true);
    ee_base::math::types::Ge3DPoint::new(p[0], p[1], p[2])
}

pub(super) fn retaliate(owner: Option<&dyn GameWorld>, object: u64, target: u64, location: bool) -> u64 {
    let goal = if location {
        let [x, y, _] = unit(owner, target, |w, u| Some(u.location_in(w))).unwrap_or_default();
        crate::units::goal_calls::ee_units_goal_new_location(false, x, y, 0., false, false, 0., false, 0)
    } else {
        crate::units::goal_calls::attack(false, object, target, false)
    };
    crate::units::goals::ee_units_unit_set_goal(object, goal, true, 0);
    goal
}
pub(super) fn assist(owner: Option<&dyn GameWorld>, helper: u64, goal: u64) {
    let clone = crate::units::goal_obj::clone_goal(goal);
    // GetStartAction only queries the cloned goal. Resolve it outside the
    // helper's borrow, then check the script and class together.
    let action = start_action(clone);
    if unit(owner, helper, |world, u| {
        Some(crate::units::script::class_action(world, u.class_in(world)?.unit_class(), action))
    })
    .unwrap_or(0)
        == 0
    {
        return;
    }
    crate::units::goals::ee_units_unit_set_goal(helper, clone, true, 0);
    crate::units::cu_body::start_action(
        &mut crate::units::cu_body::game::Game::default(),
        helper,
        start_action(clone) as i64,
    );
    // The goal or action may have changed the helper's class.
    if let Some(class) = unit(owner, helper, |w, u| Some(u.class_in(w)?.handle())) {
        match owner {
            Some(owner) => crate::units::uck_kinds::game::action_for_owner(owner, class, helper),
            None => crate::units::uck_kinds::game::action_changed(class, helper),
        }
    }
}

/// `mHelpGoal->GetStartAction()`
fn start_action(help_goal: u64) -> i32 {
    let what = GoalAction::StartAction;
    crate::units::goal_obj::invoke(help_goal, what, (0, 0)) as i32
}

/// `body` over a new context and host of `unit`, `goal` and `class` (the call's).
pub(super) fn with_context_for<R>(
    owner: Option<&dyn GameWorld>,
    (unit, goal): (u64, u64),
    class: u64,
    body: impl FnOnce(&mut EeCombatWorldHost<'_>) -> R,
) -> R {
    let c = RefCell::new(QueryContext { unit, goal });
    fn intersects(
        ctx: Option<&RefCell<QueryContext>>,
        candidate: u64,
        line: Option<&[f32; 6]>,
        lod: u32,
        scale: f32,
    ) -> i32 {
        let me = ctx.map_or(0, |c| c.borrow().unit);
        i32::from(read_world(|w| {
            let (Some(a), Some(b)) = (w.units().get_by_handle(me), w.units().get_by_handle(candidate)) else {
                return false;
            };
            crate::geom::collision::units_scaled_walk(w.collision(), a, b, line, lod, scale)
        }))
    }
    let query = EeCombatQueryHost {
        owner,
        ctx: Some(&c),
        location,
        intersects,
        footprint_tile: crate::combat::cg_query::footprint_tile,
    };
    body(&mut EeCombatWorldHost { query, class })
}

pub(crate) fn with_stored_query_for<R>(
    owner: Option<&dyn GameWorld>,
    unit: u64,
    class: u64,
    body: impl FnOnce(&mut Stored<'_, EeCombatWorldHost<'_>>) -> R,
) -> R {
    with_context_for(owner, (unit, 0), class, |host| body(&mut Stored::new(host)))
}

/// Give one attack or reachability query its own query context, including on reentry.
pub(crate) fn with_stored_query<R>(
    unit: u64,
    class: u64,
    body: impl FnOnce(&mut Stored<'_, EeCombatWorldHost<'_>>) -> R,
) -> R {
    with_stored_query_for(None, unit, class, body)
}
