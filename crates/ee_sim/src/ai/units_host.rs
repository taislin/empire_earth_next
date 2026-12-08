//! The classic_lua units host's operations whose bodies moved to Rust in the AI Thread cluster's round 7 (were
//! EECPNextUnits.cpp's cases and helpers): a unit's facts (`EE_AI_UNITS_HOST_FACTS`), ai.tuning's values, the
//! continent manager's random points (an area's, a forest's, a hill's, a choke point's), the largest sea's shore, the
//! wall lines and their blocking test, the gate side. What only C++ holds is one `ee_ai_units_host_cpp` case each
//! (EE_AI_UNITS_HOST_* from 95). The capture notes (UUNT, CNTQ) are the same Rust calls the C++ made, in its order.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use super::more::{self, EeAiUnitsArea, EeAiUnitsAreaPick, EeAiUnitsTiles, EeAiUnitsTuning};
use super::*;
use crate::ai::personality;
use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::continent::EeAStarContinentList;
use crate::world::UnitView;

// ---- the C++ host's cases these bodies ask (EECPNextUnits.cpp ee_ai_units_host_cpp)
/// `((EEUnitGoal*)a)->GetGoalLocation(*(GE3DPoint*)out)`
pub const EE_AI_UNITS_HOST_GOAL_LOCATION: i32 = 95;
/// the complex unit `a`'s class is no building and moves (`GetMaxVelocity() > 0`)
pub const EE_AI_UNITS_HOST_MOVES: i32 = 96;
/// `EEUnitBehavior::sTable.size()`, `sTable[a]`
pub const EE_AI_UNITS_HOST_BEHAVIORS: i32 = 98;
pub const EE_AI_UNITS_HOST_BEHAVIOR_AT: i32 = 99;
/// `EEDoesWallGateFitOnUnit(a, b, c, units)`
pub const EE_AI_UNITS_HOST_GATE_FITS: i32 = 100;
/// unit `a` is a living piece of the player's finished wall (`GetIsWall()`, `GetHitPoints() > 0`, its player, built)
pub const EE_AI_UNITS_HOST_GATE_WALL: i32 = 124;
/// ai.tuning's C++ value: the space map (`IsDeathmatch()` and the game options' resources and epochs: Rust's,
/// `world_options`)
pub const EE_AI_UNITS_HOST_T_SPACE: i32 = 105;
/// `EEPlayer::GetPopulationLimit(0)`
pub const EE_AI_UNITS_HOST_T_POP_LIMIT: i32 = 106;
/// `gCPBehaviors`
pub const EE_AI_UNITS_HOST_T_BEHAVIORS: i32 = 123;

/// cbindgen:ignore
mod k {
    pub(super) const GOAL_ATTACK_UNIT: u8 = 2;
    pub(super) const GOAL_BUILD_REPAIR: u8 = 4;
    pub(super) const GOAL_GATHER: u8 = 6;
    pub(super) const ACTION_WAIT_FOR_SITE: u32 = 4012;
    pub(super) const CATEGORY_WATER: i32 = 2;
    pub(super) const CATEGORY_GATE: u64 = 0x19;
    /// `kAITileCliff`, `kAITileForest`
    pub(super) const TILE_CLIFF: usize = 3;
    pub(super) const TILE_FOREST: usize = 4;
}

use super::cpp_call as cpp;

/// The computer player's id (`me` its `EEPlayer*`; 0: none).
fn me_id(me: *mut c_void) -> u64 {
    crate::ai::ai_world_read(|t| crate::ai::player_view(t, me).map_or(0, |p| p.id() as u64))
}

fn record() -> Option<&'static EeAStarCmRecord> {
    crate::astar::world_view::cm()
}

fn table(r: &EeAStarCmRecord, t: EeAStarCmTable) -> &[u64] {
    &r.tables().tables[t as usize][..]
}

/// The operations whose bodies are Rust (None: the C++ host's).
pub(super) fn op(op: i32, player: crate::ai::CpHandle, args: [i64; 3], out: usize) -> Option<i64> {
    use crate::world::unit_arrays::{mut_at, ref_at};
    let me = player.as_ptr();
    let [a, b, _] = args;
    Some(match op {
        EE_AI_UNITS_HOST_FACTS => {
            facts(me, a as u64, mut_at::<EeAiUnitsFacts>(out));
            0
        }
        more::EE_AI_UNITS_HOST_TUNING => {
            tuning(me, mut_at::<EeAiUnitsTuning>(out));
            0
        }
        more::EE_AI_UNITS_HOST_AREA_POINT => area_point(a as u64, b, mut_at::<EeAiUnitsArea>(out)),
        more::EE_AI_UNITS_HOST_AREA_PICK => {
            area_pick(mut_at::<EeAiUnitsAreaPick>(out));
            0
        }
        more::EE_AI_UNITS_HOST_WATER_SHORE => water_shore(mut_at::<EeAiUnitsTiles>(out)),
        more::EE_AI_UNITS_HOST_WALL_LINE => {
            let t = mut_at::<EeAiUnitsTiles>(out);
            let (from, to) = ([t.from[0] as i32, t.from[1] as i32], [t.to[0] as i32, t.to[1] as i32]);
            let n = crate::units::uu_note::Note::begin(37);
            n.i(from[0].into()).i(from[1].into()).i(to[0].into()).i(to[1].into());
            let tiles = crate::units::uu::wall_line(&mut crate::units::uu_host::Game, from, to);
            n.t(&tiles);
            drop(n);
            tiles_out(t, tiles.iter().map(|p| (p[0] as i32, p[1] as i32)).collect())
        }
        more::EE_AI_UNITS_HOST_WALL_BLOCKED => i64::from(wall_blocked(me, ref_at::<EeAiUnitsTiles>(out))),
        more::EE_AI_UNITS_HOST_GATE_SIDE => gate_side(me, a as i32, b as i32),
        _ => return None,
    })
}

pub(super) fn tiles_out(t: &mut EeAiUnitsTiles, tiles: Vec<(i32, i32)>) -> i64 {
    let n = tiles.len() as i64;
    t.xy = tiles;
    n
}

/// `EE_AI_UNITS_HOST_FACTS`: the goal's place and target, a gatherer's kind and wait, a stalled builder, the home
/// base, the terrain it crosses, the garrison, the stance.
fn facts(me: *mut c_void, unit: u64, f: &mut EeAiUnitsFacts) {
    f.reset();
    let Some(uid) = crate::ai::unit_id_of(unit) else { return };
    crate::ai::ai_world_read(|t| {
        let Some(u) = UnitView::of_id(t, uid) else { return };
        let g = u.goal_handle();
        let call = |op: i32| {
            let mut io = crate::units::rust_goal::EeUnitsGoalIo::default();
            let r = crate::units::goal_obj::ee_units_goal_call(
                op,
                std::ptr::with_exposed_provenance::<crate::units::goal_obj::EeUnitsGoalBase>(g as usize),
                0,
                0,
                &mut io,
            );
            (r, io)
        };
        let mut target = 0u64;
        let mut check_stalled = false;
        if g != 0 {
            f.has_goal = true;
            let mut place = [0.0f32; 3];
            cpp(EE_AI_UNITS_HOST_GOAL_LOCATION, me, g as i64, 0, 0, place.as_mut_ptr().cast());
            f.tx = ee_base::math::um::floor(place[0]) as i32;
            f.ty = ee_base::math::um::floor(place[1]) as i32;
            target = match u.goal().map(|k| k.0) {
                Some(k::GOAL_GATHER) => {
                    let target = call(crate::units::rust_goal::EE_UNITS_GOAL_GATHER_FIELDS).0 as u64;
                    let r = u.resource_type() as i32 - 2;
                    if (0..5).contains(&r) {
                        f.gathers = r;
                    }
                    f.waiting = call(crate::units::rust_goal::EE_UNITS_GOAL_GATHER_FIELDS).1.i[2] != 0
                        && u.complex_fields().mCurrentPhysicsAction != 0;
                    target
                }
                Some(k::GOAL_BUILD_REPAIR) => {
                    let target = call(crate::units::rust_goal::EE_UNITS_GOAL_BUILD_FIELDS).0 as u64;
                    check_stalled = u.command_type() == k::ACTION_WAIT_FOR_SITE && target != 0;
                    target
                }
                Some(k::GOAL_ATTACK_UNIT) => crate::combat::goal_attack::attack_of(g).target,
                _ => 0,
            };
        }
        let home_base = u.home_base_handle();
        let (unbuilt, target_id, home_base_id) = crate::ai::ai_world(|w| {
            let units = w.units();
            let target_u =
                (target != 0).then(|| crate::ai::unit_id_in(w, target).and_then(|id| units.get(id))).flatten();
            let unbuilt = check_stalled
                && target_u
                    .and_then(|v| v.unit.mComplexUnit)
                    .and_then(|cid| units.get(cid))
                    .is_some_and(|cu| !cu.complex.mIsBuilt);
            let target_id = target_u.filter(|v| v.rts.mIsValid).map(|v| v.rts.mUnitID as i32);
            let home_base_id = crate::ai::unit_id_in(w, home_base)
                .and_then(|id| units.get(id))
                .filter(|v| v.rts.mIsValid)
                .map(|v| v.rts.mUnitID as i32);
            (unbuilt, target_id, home_base_id)
        });
        if unbuilt {
            f.stalled = call(crate::units::rust_goal::EE_UNITS_GOAL_BUILD_SITE_TAKEN).0 != 0;
        }
        if let Some(id) = target_id {
            f.target = id;
        }
        if let Some(id) = home_base_id {
            f.home_base = id;
        }
        if cpp(EE_AI_UNITS_HOST_MOVES, me, unit as i64, 0, 0, std::ptr::null_mut()) != 0 {
            f.moves = true;
            // the terrain it crosses (EEUnitClass::GetTerrainFlags, the classic's sub-group common move flags)
            let class = u.class().map_or(0, |c| c.handle());
            let crosses = crate::units::gather_spot::class_terrain_flags(class, unit);
            f.crosses_forest = crosses[k::TILE_FOREST];
            f.crosses_cliff = crosses[k::TILE_CLIFF];
        }
        f.garrisoned = u.complex_fields().mGarrisonCount as i32;
        let behavior = u.behavior_handle();
        let n = cpp(EE_AI_UNITS_HOST_BEHAVIORS, me, 0, 0, 0, std::ptr::null_mut());
        for k in 0..n {
            if cpp(EE_AI_UNITS_HOST_BEHAVIOR_AT, me, k, 0, 0, std::ptr::null_mut()) as u64 == behavior {
                f.stance = k as i32;
            }
        }
    });
}

/// ai.tuning's values beyond the computer player's record.
fn tuning(me: *mut c_void, t: &mut EeAiUnitsTuning) {
    let q = |op: i32, a: i64| cpp(op, me, a, 0, 0, std::ptr::null_mut());
    t.deathmatch = crate::cp::player_game::is_deathmatch();
    let options = crate::world::view::world_options(false);
    t.all_managers = options.mResources == 5;
    t.epoch_start = options.mEpochStart;
    t.epoch_end = options.mEpochEnd;
    t.space = q(EE_AI_UNITS_HOST_T_SPACE, 0) != 0;
    if let Some(r) = record() {
        t.water_tiles = r.num_water_tiles;
        t.land_tiles = r.num_land_tiles;
        t.space_tiles = r.num_space_tiles;
        t.largest_sea = r.largest_continent(k::CATEGORY_WATER);
    }
    t.fills_garrison = q(more::EE_AI_UNITS_HOST_FILLS_GARRISON, 0) != 0;
    t.sees_all = q(EE_AI_UNITS_HOST_SEES_ALL, 0) != 0;
    t.population_limit = q(EE_AI_UNITS_HOST_T_POP_LIMIT, 0) as i32;
    let id = me_id(me);
    for k in 0..7 {
        t.cheats[k] = personality::cheat_on(id, 1 << k);
    }
    let p = personality::rule(id);
    let n = p.id.len().min(127);
    for (slot, &c) in t.id.iter_mut().zip(&p.id[..n]) {
        *slot = c as _;
    }
    t.id[n] = 0;
    t.epoch_pressure_start = p.epoch_pressure_start;
    t.epoch_pressure_full = p.epoch_pressure_full;
    t.stone_span = personality::stone_span(id);
    t.safe_bonus = personality::safe_bonus(id);
    t.surplus = p.surplus as i32;
    t.surplus_cut = p.surplus_cut;
    t.low_stock = p.low_stock as i32;
    t.floor = p.floor;
    t.max_citizen_share = p.max_citizen_share;
    t.wood_slots = p.wood_slots as i32;
    t.moves_per_cycle = p.moves_per_cycle as i32;
    t.demand_split = personality::demand_split_on(id);
    t.coast_fishing = personality::coast_fishing_on(id);
    t.forage_patches = personality::forage_patches_on(id);
    t.claim_range = personality::claim_range_on(id);
    t.claim_needed = personality::claim_needed_on(id);
    t.early_town_centers = personality::early_town_centers(id);
    t.early_trainers = personality::early_trainers(id);
    t.patch_expand = personality::patch_expand_on(id);
    t.standing_army = p.standing_army;
    t.army_floor = p.army_floor;
    t.militia = personality::militia_on(id);
    t.militia_towers = personality::militia_towers_on(id);
    t.prehistoric_army = personality::prehistoric_army(id);
    t.prehistoric_peace = personality::prehistoric_peace_on(id);
    t.stone_peace = personality::stone_peace_on(id);
    t.naval_flee = personality::naval_flee_on(id);
    let row = |i: usize| ee_data::tables::cp_behavior(i);
    t.epoch_advance_time_scale = row(94).mFloatValue;
    let (f, d) = (row(124), row(125));
    let fighters = [
        f.mIntValue1 as i32,
        f.mIntValue2 as i32,
        f.mFloatValue as i32 as i32,
        d.mIntValue1 as i32,
        d.mIntValue2 as i32,
        d.mFloatValue as i32 as i32,
    ];
    for (slot, n) in t.carrier_fighters.iter_mut().zip(fighters) {
        *slot = n as i32;
    }
    t.population_cap_own_weight = row(93).mFloatValue;
    t.population_cap_other_weight = row(92).mFloatValue;
}

/// An area's random point (`GetTileSet().GetRandomPoint(URandom(seed))`); false for an empty area.
fn random_point(area: u64, seed: i64) -> Option<(i32, i32)> {
    let mut random = ee_base::random::URandom::new(seed as u32);
    crate::astar::objects::with_area(area, |_, tiles| {
        if tiles.set.size() == 0 {
            return None;
        }
        let p = tiles.set.random_point(&mut || random.generate());
        Some((p.x, p.y))
    })
    .flatten()
}

fn area_point(area: u64, seed: i64, out: &mut EeAiUnitsArea) -> i64 {
    match random_point(area, seed) {
        Some((x, y)) => {
            out.x = x;
            out.y = y;
            1
        }
        None => 0,
    }
}

fn hull_point(x: i32, y: i32) -> crate::astar::hull::EeHullPoint {
    crate::astar::hull::EeHullPoint { x, y }
}

fn distance2(a: crate::astar::hull::EeHullPoint, x: i32, y: i32) -> i32 {
    let (dx, dy) = (a.x.wrapping_sub(x), a.y.wrapping_sub(y));
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

/// `EECPUnitsPickOf`: the pick of the found areas, its random point.
fn pick_of(found: &[u64], p: &mut EeAiUnitsAreaPick) {
    p.found = found.len() as i32;
    if found.is_empty() {
        return;
    }
    let mut pick = (p.pick % found.len() as i64) as i32;
    if pick < 0 {
        pick += found.len() as i32;
    }
    if let Some((x, y)) = random_point(found[pick as usize], p.seed) {
        p.ok = true;
        p.px = x;
        p.py = y;
    }
}

/// ai.forest_point, ai.hill_point, ai.choke_point (`kind` 0, 1, 2) on the land `land`.
fn area_pick(p: &mut EeAiUnitsAreaPick) {
    let Some(r) = record() else { return };
    let land = p.land;
    let (x, y, radius) = (p.x, p.y, p.r);
    if p.kind == 0 || p.kind == 1 {
        let (list, objects) = if p.kind == 0 {
            (EeAStarContinentList::Forests, table(r, EeAStarCmTable::Forests))
        } else {
            (EeAStarContinentList::Hills, table(r, EeAStarCmTable::Hills))
        };
        let ids: Vec<u16> =
            crate::astar::objects::with_continent(land, |c| c.lists().map_or(Vec::new(), |l| l.ids(list).to_vec()))
                .unwrap_or_default();
        let mut found = Vec::new();
        for &id in &ids {
            let area = objects.get(id as usize).copied().unwrap_or(0);
            if area == 0 {
                continue;
            }
            let hit = crate::astar::objects::with_area(area, |a, _| {
                crate::astar::area_ops::hull_contains(a, hull_point(x, y))
                    || distance2(crate::astar::area_ops::closest_hull_point(a, hull_point(x, y)), x, y)
                        <= radius.wrapping_mul(radius)
            })
            .unwrap_or(false);
            if hit {
                found.push(area);
            }
        }
        p.total = ids.len() as i32;
        pick_of(&found, p);
        return;
    }
    // the choke points of the land; of the `r` nearest (by their closest point) when r is above 0
    let mut chokes: Vec<u64> = Vec::new();
    let Some(id) = crate::astar::objects::with_continent(land, |c| c.id as u16) else { return };
    crate::astar::cm_queries::choke_points(r, id, false, &mut chokes);
    p.total = chokes.len() as i32;
    if radius > 0 && !chokes.is_empty() {
        // a multimap by distance: ties keep their insertion order (from the back)
        let mut keyed: Vec<(i32, u64)> = chokes
            .iter()
            .rev()
            .map(|&ch| {
                let c = crate::astar::objects::with_area(ch, |_, tiles| {
                    tiles.set.closest_point(crate::astar::continent_grid::EePoint { x, y })
                })
                .unwrap_or_default();
                (distance2(hull_point(c.x, c.y), x, y), ch)
            })
            .collect();
        keyed.sort_by_key(|e| e.0);
        chokes = keyed.into_iter().take(radius as usize).map(|e| e.1).collect();
    }
    pick_of(&chokes, p);
}

/// The largest water body's shore tiles next to the land mass at the tile; -1 when it does not touch it.
fn water_shore(t: &mut EeAiUnitsTiles) -> i64 {
    let Some(r) = record() else { return -1 };
    let water_id = r.largest_continent(k::CATEGORY_WATER) as u16;
    let continents = table(r, EeAStarCmTable::Continents);
    let water = if water_id != 0 { continents[water_id as usize] } else { 0 };
    let land_id = r.continent_id_at(t.from[0], t.from[1]);
    let land = if land_id != 0 { continents[land_id as usize] } else { 0 };
    if water == 0 || land == 0 {
        return -1;
    }
    let Some(land_id) = crate::astar::objects::with_continent(land, |c| c.id as i32) else { return -1 };
    let adjacent = r.adjacent(water_id as usize, land_id as usize);
    if !adjacent {
        return -1;
    }
    let own = crate::astar::objects::with_continent(water, |c| c.lists().map_or(Vec::new(), |l| l.shore().to_vec()))
        .unwrap_or_default();
    let mut shore: Vec<(i32, i32)> = Vec::new();
    for pt in own.iter().rev() {
        if land_id == 0 || crate::astar::cm_queries::is_next_to_area(r, pt.x, pt.y, land_id as u16) {
            shore.push((pt.x, pt.y));
        }
    }
    tiles_out(t, shore)
}

/// IsPathBlocked (EECPWallManager::PlanWall): a land building on the line or within 2 tiles of it, the player's own
/// wall pieces on the line excepted.
fn wall_blocked(me: *mut c_void, t: &EeAiUnitsTiles) -> bool {
    let line: Vec<[i32; 2]> = t.xy.iter().map(|&(x, y)| [x, y]).collect();
    let mut all: Vec<[i32; 2]> = Vec::new();
    for p in &line {
        all.push(*p);
        for radius in 1..=2 {
            all.extend(crate::units::uu_ffi::square_ring_tiles(p[0], p[1], radius));
        }
    }
    // U2DPoint's order: lower y first, then larger x
    all.sort_by(|a, b| a[1].cmp(&b[1]).then(b[0].cmp(&a[0])));
    all.dedup();
    let mut units = Vec::new();
    crate::units::uu_ffi::units_on(&all, &mut units);
    let unit_ids: Vec<crate::ids::UnitId> =
        crate::ai::ai_world(|world| units.iter().filter_map(|&u| crate::ai::unit_id_in(world, u)).collect());
    crate::ai::ai_world_read(|w| {
        for uid in unit_ids {
            let Some(v) = UnitView::of_id(w, uid) else { continue };
            let Some(class) = v.class() else { continue };
            if !class.land_building() {
                continue;
            }
            let (x, y) = v.tile_xy();
            let own_wall = v.player().is_some_and(|p| p.handle() == me as u64)
                && class.wall()
                && class.category() != k::CATEGORY_GATE
                && line.contains(&[x as i32, y as i32]);
            if !own_wall {
                return true;
            }
        }
        false
    })
}

/// The side (1..4) a gate fits on over the player's finished wall at the tile, as the classic wall manager picks it.
fn gate_side(me: *mut c_void, x: i32, y: i32) -> i64 {
    let n = crate::units::uu_note::Note::begin(41);
    n.i(x as i64).i(y as i64);
    let mut units = Vec::new();
    let count = crate::units::uu::units_on(&mut crate::units::uu_host::Game, &[[x as i32, y as i32]], &mut units);
    n.i(count.into()).us(&units);
    // the note closes here, as EEGetUnitsOnTile returned: the gate fits' own notes are outermost
    drop(n);
    // GetHitPoints() and the rest are the unit's own (a wall piece answers for its whole wall)
    let wall =
        units.iter().copied().find(|&u| cpp(EE_AI_UNITS_HOST_GATE_WALL, me, u as i64, 0, 0, std::ptr::null_mut()) != 0);
    let Some(wall) = wall else { return 0 };
    let Some(uid) = crate::ai::unit_id_of(wall) else { return 0 };
    let wall_type = crate::ai::ai_world_read(|w| {
        UnitView::of_id(w, uid).and_then(|v| v.class()).map_or(0, |c| c.unit_type()) as i64
    });
    for side in 1..=4 {
        if cpp(EE_AI_UNITS_HOST_GATE_FITS, me, wall as i64, side, wall_type, std::ptr::null_mut()) != 0 {
            return side;
        }
    }
    0
}
