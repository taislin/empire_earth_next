//! Assign units to targets and issue orders for TaskUnitsToObject and
//! TaskUnitsToArea. The active run owns the group, goals and rejected
//! load candidates. Rejected units accumulate throughout the run.

#![allow(clippy::unnecessary_cast, clippy::collapsible_match)]

use crate::scenario::effect::*;
use crate::scenario::effect_types::{LoadKind, TaskTarget};
use crate::scenario::fields::EeScenarioEffectFields;
use crate::scenario::host::ScenarioRead;
use crate::scenario::host::*;
use crate::scenario::placement::TileQuery;
use crate::tech::calamity_class::{EE_CALAMITY_TARGET_LOCATION, EE_CALAMITY_TARGET_UNIT};

const TASK_NORMAL: u32 = 0;
const TASK_PATROL: u32 = 1;
const TASK_ATTACK_MOVE: u32 = 2;
const TASK_LOAD: u32 = 3;
const TASK_UNLOAD: u32 = 4;
const TASK_GARRISON: u32 = 5;
/// `kSMTaskActionCalamityBase`: above it, calamity `mTaskAction - 6`.
const TASK_CALAMITY_BASE: u32 = 6;
/// No tile (`-10000`).
const OFF: i64 = -10000;

/// A unit the task effects take: living, complex, not rotting or dead, commandable or disabled.
fn taskable(u: &EffectUnit) -> bool {
    u.alive_complex()
        && (u.disabled || u.commandable)
        && !matches!(
            i64::from(u.command),
            EE_SCENARIO_K_ACTION_RESOURCES_ROTTING
                | EE_SCENARIO_K_ACTION_UNIT_ROTTING
                | EE_SCENARIO_K_ACTION_DEAD
                | EE_SCENARIO_K_ACTION_RESOURCES_DEPLETING
        )
}

/// A unit on a map tile, or an aircraft in a container.
fn on_map_or_carried(u: &EffectUnit) -> bool {
    let (x, y) = u.tile;
    (i64::from(x) != OFF && i64::from(y) != OFF) || (flies(i64::from(u.category)) && u.container.is_some())
}

fn idle_aircraft(u: &EffectUnit) -> bool {
    flies(i64::from(u.category)) && (!u.complex() || i64::from(u.command) == EE_SCENARIO_K_ACTION_IDLE)
}

/// The group's units, each read when the loop reaches it (the group's count read each time, as the originals did).
fn for_group<H: EffectHost>(h: &mut H, mut each: impl FnMut(&mut H, i64)) {
    let mut u = 0;
    while u < h.group_count() {
        let id = h.group_unit(u);
        each(h, id.map_or(-1, i64::from));
        u += 1;
    }
}

/// Splits units by their player's index (the originals' 16 lists; an index outside them is dropped).
fn by_player<H: EffectHost>(h: &mut H, units: &[i64]) -> Vec<Vec<i64>> {
    let mut per = vec![Vec::new(); 16];
    for &id in units {
        let p = unit(h, id).player_index;
        if (0..16).contains(&p) {
            per[p as usize].push(id);
        }
    }
    per
}

/// Each unit of the group that may cast, given the kept class and technologies: `valid` tests it.
fn cast_group<H: EffectHost>(h: &mut H, player: u32, target: TaskTarget) {
    for_group(h, |h, id| {
        let caster = id as u32;
        if h.valid_calamity_target(caster, target) {
            h.order_calamity(caster, player, target);
        }
    });
}

enum Next {
    Done,
    Move,
}

/// Task-Object: the object's living units dealt round-robin to the task object's units, grouped per player.
pub fn task_units_to_object<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let (object, task) = (e.mObject, e.mTaskObject);
    if h.object(object as i32).is_none() || h.object(task as i32).is_none() {
        return;
    }
    evaluate(h, object);
    evaluate(h, task);
    let ta = e.mTaskAction;
    let n = count(h, object);
    let mut sources = Vec::new();
    for i in 0..n {
        let id = unit_at(h, object, i);
        let source = unit(h, id);
        if !taskable(&source)
            || (!source.on_tile
                && (source.container.is_none() || i64::from(source.container_type) != EE_SCENARIO_K_TYPE_AIRPORT))
        {
            continue;
        }
        h.prepare_task_unit(id as u32);
        sources.push(id);
    }
    let nt = count(h, task);
    let mut targets = Vec::new();
    for j in 0..nt {
        let id = unit_at(h, task, j);
        if exists(h, id) {
            targets.push(id);
        }
    }
    if sources.is_empty() || targets.is_empty() {
        return;
    }
    let pairs = sources.len().min(targets.len());
    let mut buckets = vec![Vec::new(); pairs];
    for (s, &id) in sources.iter().enumerate() {
        buckets[s % pairs].push(id);
    }
    let normal = ta == TASK_NORMAL;
    for (t, &target) in targets.iter().take(pairs).enumerate() {
        let (tx, ty) = tile(h, target);
        if tx == OFF || ty == OFF {
            continue;
        }
        let per = by_player(h, &buckets[t]);
        for (p, units) in per.iter().enumerate() {
            if units.is_empty() {
                continue;
            }
            let p = p as u32;
            if ta > TASK_CALAMITY_BASE {
                h.collect_calamity_nodes(p, super::calamity_effects::CalamityIndex(ta - TASK_CALAMITY_BASE));
            }
            h.new_task_group(p);
            for &id in units {
                h.group_add_tasked(id as u32);
            }
            let next = object_order(h, ta, p, target, (tx, ty));
            if let Next::Done = next {
                continue;
            }
            // move
            if !unit(h, target).on_tile {
                continue;
            }
            let (x, y) = tile(h, target);
            let (x, y) = (x as i32 as f32, y as i32 as f32);
            h.group_keep_mobile();
            let Some(first) = h.group_first() else { continue };
            match ta {
                TASK_PATROL => {
                    h.group_patrol_to(p, x, y, false);
                }
                TASK_NORMAL | TASK_ATTACK_MOVE | TASK_LOAD | TASK_UNLOAD | TASK_GARRISON => {
                    if idle_aircraft(&unit(h, i64::from(first))) {
                        for_group(h, |h, id| {
                            let source = unit(h, id);
                            if source.container.is_some() {
                                h.queue_aircraft(id as u32, [x, y], normal);
                            } else if source.on_tile {
                                h.takeoff_to(id as u32, [x, y], normal, false);
                            }
                        });
                    } else {
                        h.group_move(x, y, normal);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The order of one player's group against `target` before any move: `Move` when it falls to the move.
fn object_order<H: EffectHost>(h: &mut H, ta: u32, p: u32, target: i64, (tx, ty): (i64, i64)) -> Next {
    if ta == TASK_ATTACK_MOVE || ta == TASK_PATROL {
        return Next::Move;
    }
    if ta > TASK_CALAMITY_BASE {
        if h.task_calamity_target(super::calamity_effects::CalamityIndex(ta - TASK_CALAMITY_BASE))
            != Some(EE_CALAMITY_TARGET_UNIT)
        {
            return Next::Done;
        }
        cast_group(h, p, TaskTarget::Unit(target as u32));
        return Next::Done;
    }
    if h.group_can_gather(target as u32) {
        h.group_gather(target as u32);
        return Next::Done;
    }
    let target_player = i64::from(unit(h, target).player);
    let me = h.read(ScenarioRead::PlayerId(p as i32));
    let first = h.group_first();
    if target_player != me
        && h.read(ScenarioRead::Enemy(p as i32, target_player as i32)) != 0
        && first.is_some_and(|id| i64::from(unit(h, i64::from(id)).category) != EE_SCENARIO_K_CATEGORY_NAVAL_CITIZEN)
    {
        if ta != TASK_NORMAL {
            return Next::Move;
        }
        h.group_attack(target as u32);
        return Next::Done;
    }
    let target_complex = unit(h, target).complex();
    if target_complex && first.is_some_and(|id| h.can_heal(id, target as u32)) {
        for_group(h, |h, id| {
            if h.can_heal(id as u32, target as u32) {
                h.order_heal(id as u32, target as u32);
            }
        });
        return Next::Done;
    }
    if target_player != me {
        return Next::Move;
    }
    if ta == TASK_GARRISON && target_complex && unit(h, target).garrison > 0 {
        h.group_spread(tx as i32, ty as i32);
        h.clear_load();
        for_group(h, |h, id| {
            h.push_load(id as u32);
        });
        if h.load_count() == 0 {
            return Next::Done;
        }
        let mut delete = false;
        if h.prepare_load_goal(LoadKind::Garrison, target as u32) {
            if h.load_goal_valid() {
                h.assign_load_goal(target as u32);
            } else {
                delete = true;
            }
        }
        if h.load_goal_valid() {
            load_units_follow(h);
            if h.load_count() > 0 {
                delete = false;
            }
        }
        if delete {
            h.delete_load_goal();
        }
        return Next::Done;
    }
    if ta == TASK_LOAD && target_complex {
        if !unit(h, target).transport {
            return Next::Move;
        }
        h.filter_loadable(target as u32);
        let mut done = false;
        let destination = if h.load_count() > 0 {
            done = true;
            if h.prepare_load_goal(LoadKind::Transport, target as u32) {
                h.assign_load_goal(target as u32);
            }
            let [x, y] = h.goal_load_tile();
            load_units_follow(h);
            (i64::from(x), i64::from(y))
        } else {
            tile(h, target)
        };
        if h.has_rejected_units() {
            h.move_rejected([destination.0 as i32, destination.1 as i32]);
        }
        return if done { Next::Done } else { Next::Move };
    }
    let destination = unit(h, target);
    let target_type = i64::from(destination.unit_type);
    if destination.land_building && destination.damaged {
        h.group_spread(tx as i32, ty as i32);
        let n = h.group_count();
        for u in 0..n {
            let id = h.group_unit(u).unwrap_or(u32::MAX);
            h.order_repair(id, target as u32);
        }
    } else if destination.drop_site
        || target_type == EE_SCENARIO_K_TYPE_DOCK
        || target_type == EE_SCENARIO_K_TYPE_NAVY_YARD
    {
        h.group_dropoff(target as u32);
        if h.group_count() != 0 {
            h.acknowledge_group(p);
        }
        return Next::Done;
    } else if target_type == EE_SCENARIO_K_TYPE_PATH_POINT {
        h.group_patrol_point(target as u32);
    } else {
        return Next::Move;
    }
    if h.group_first().is_some() {
        h.acknowledge_group(p);
    }
    Next::Done
}

/// Each unit of the load list takes a clone of the run's goal (the list's count read each time).
fn load_units_follow<H: EffectHost>(h: &mut H) {
    let mut k = 0;
    while k < h.load_count() {
        let id = h.load_unit_id(k);
        h.assign_load_clone(id);
        k += 1;
    }
}

/// Task-Area: the object's living units sent to a random tile of the task area per player (move, patrol, unload,
/// calamity); off-map units placed in the area; with the area unset, every unit taken off the map.
pub fn task_units_to_area<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let (object, area) = (e.mObject, e.mTaskArea);
    let state = area_state(h, area);
    if let (Some(_), Some((unset, off))) = (h.object(object as i32), state) {
        let mut target = (0.0, 0.0);
        if !unset && !off {
            let tiles = h.tiles(TileQuery::Area(area as i32));
            // an area with no tiles (anchored to a unit that is gone) has no destination
            if tiles.is_empty() {
                return;
            }
            let index = h.read(ScenarioRead::Random(0, tiles.len() as i32 - 1));
            let (x, y) = tiles[index as usize];
            target = (x as f32, y as f32);
            h.set_area_location(target);
        }
        evaluate(h, object);
        let n = count(h, object);
        let mut moving = Vec::new();
        for i in 0..n {
            let id = unit_at(h, object, i);
            if !taskable(&unit(h, id)) {
                continue;
            }
            h.prepare_task_unit(id as u32);
            if unset {
                h.take_off_map(id as u32);
            } else if on_map_or_carried(&unit(h, id)) {
                moving.push(id);
            } else {
                h.place_in_area(id as u32);
            }
        }
        let per = by_player(h, &moving);
        let ta = e.mTaskAction;
        let normal = ta == TASK_NORMAL;
        let (tx, ty) = target;
        let (ix, iy) = (tx as i64 as i32, ty as i64 as i32);
        for (p, units) in per.iter().enumerate() {
            if unset || area_state(h, area).is_some_and(|s| s.1) {
                break;
            }
            if units.is_empty() {
                continue;
            }
            let p = p as u32;
            if ta > TASK_CALAMITY_BASE {
                h.collect_calamity_nodes(p, super::calamity_effects::CalamityIndex(ta - TASK_CALAMITY_BASE));
            }
            h.new_task_group(p);
            for &id in units {
                h.group_add(id as u32);
            }
            h.group_keep_mobile();
            if h.group_count() == 0 {
                continue;
            }
            let first = h.group_first().map_or(-1, i64::from);
            match ta {
                TASK_NORMAL | TASK_ATTACK_MOVE => {
                    if idle_aircraft(&unit(h, first)) {
                        for_group(h, |h, id| {
                            h.takeoff_to(id as u32, [tx, ty], normal, true);
                        });
                    } else {
                        h.group_move(tx, ty, normal);
                    }
                }
                TASK_PATROL => {
                    h.group_patrol_to(p, tx, ty, true);
                }
                TASK_UNLOAD => {
                    for_group(h, |h, id| {
                        h.order_unload(id as u32, [tx, ty]);
                    });
                }
                _ if ta > TASK_CALAMITY_BASE => {
                    if h.task_calamity_target(super::calamity_effects::CalamityIndex(ta - TASK_CALAMITY_BASE))
                        == Some(EE_CALAMITY_TARGET_LOCATION)
                    {
                        cast_group(h, p, TaskTarget::Tile(ix, iy));
                    }
                }
                _ => {}
            }
        }
    }
    h.update_active_units();
}
