//! The next engine host's operations whose bodies moved to Rust in the AI Thread cluster's round 7 (were
//! EECPNext.cpp's ee_ai_next_host cases): the trace line under a scope, the town centre tile, the population
//! figures, the resource centres, a goal's target, a forest's point, the danger zones, the reflexes' orders, a
//! player's units of a type, the units' distance, the micro step's players, the "%.2f" text. What only C++ holds is
//! one case each (EE_AI_NEXT_HOST_* from 63; the computer player's EE_CP_PLAYER_* from ee_sim::cp).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::CStr;

use crate::ai::CpHandle;
use crate::astar::cm::EeAStarCmTable;
use crate::cp::lists::EeCpDangerZone;
use crate::cp::place_game::{self as pg, EeCpPlaceIo};
use crate::cp::player_game::{self as pl, ctx_of};

/// unit `a`'s `SetGoal(NewAttackUnit(a, b, false, false), 0, 0)`; `SetGoal(NewLocation(GE2DPoint(b, c), true, true,
/// false, 0, false, false), 0, 0)`
pub const EE_AI_NEXT_HOST_SET_ATTACK: i32 = 64;
pub const EE_AI_NEXT_HOST_SET_LOCATION: i32 = 65;
/// the units' sim hash (round 9): `gWorld.mUnits.mFirst`; unit `a`'s `mTileNode->mNext`; its `GetChecksum(3)`;
/// `gPhysics`'s `mCurrentTick`, `mRandom.GetSeed()`, `mInputMessagesProcessed`
pub const EE_AI_NEXT_HOST_SIM_FIRST_UNIT: i32 = 69;
pub const EE_AI_NEXT_HOST_SIM_NEXT_UNIT: i32 = 70;
pub const EE_AI_NEXT_HOST_SIM_CHECKSUM: i32 = 71;
pub const EE_AI_NEXT_HOST_SIM_SEED: i32 = 73;
pub const EE_AI_NEXT_HOST_SIM_INPUTS: i32 = 74;
/// player `a`'s `GetNearestArea(EETileCoordinate(b, c), true)` (an `EEAIArea*`)
pub const EE_AI_NEXT_HOST_NEAREST_AREA: i32 = 75;

/// `kActionPrepareToMove`
const ACTION_PREPARE_TO_MOVE: i64 = 8000;

/// Population / drop-off queries on a computer player.
#[derive(Clone, Copy)]
pub(super) enum PopQuery {
    TotalNoPending,
    Limit,
    TotalWithPending,
    BaseLimit,
    Cap,
    DropOffDistance,
}

/// Which unit handle to read from a goal.
#[derive(Clone, Copy)]
pub(super) enum GoalTargetKind {
    Gather,
    Attack,
    Build,
}

fn cpp(op: i32, me: CpHandle, args: [i64; 3]) -> i64 {
    super::host(op, me, args[0], args[1], args[2])
}

/// One of the computer player's host operations (ee_sim::cp's EE_CP_PLAYER_*, EE_CP_CENTER_*).
fn player_op(me: CpHandle, op: i32, a: u64, v: &[i64]) -> i64 {
    // the reflexes' orders have no player (`me` null): their unit operations read none
    let ctx = if me.is_null() {
        crate::cp::place_game::EeCpPlaceCtx {
            player: 0,
            player_id: 0,
            fields: std::ptr::null_mut(),
            town: std::ptr::null_mut(),
            placement: std::ptr::null_mut(),
            capture: 0,
        }
    } else {
        ctx_of(me.0)
    };
    let mut io = EeCpPlaceIo::default();
    io.v[..v.len()].copy_from_slice(v);
    pg::host_call(&ctx, op, a, 0, &mut io)
}

pub(super) fn stderr_write(text: &str) {
    use std::io::Write;
    let mut e = std::io::stderr();
    let _ = e.write_all(text.as_bytes());
    let _ = e.flush();
}

pub(super) fn area_hull(player: u64, tile: [i32; 2]) -> Option<(i32, i32)> {
    let area = cpp(EE_AI_NEXT_HOST_NEAREST_AREA, CpHandle::NULL, [player as i64, tile[0] as i64, tile[1] as i64]);
    if area == 0 {
        return None;
    }
    let p = crate::astar::hull::EeHullPoint { x: tile[0], y: tile[1] };
    crate::astar::objects::with_area(area as u64, |a, _| {
        let q = crate::astar::area_ops::closest_hull_point(a, p);
        (q.x, q.y)
    })
}

pub(super) fn sim_hash() -> [i64; 5] {
    let (mut units, mut count): (u32, u32) = (0, 0);
    let mut u = cpp(EE_AI_NEXT_HOST_SIM_FIRST_UNIT, CpHandle::NULL, [0, 0, 0]);
    while u != 0 {
        units = units.wrapping_add(cpp(EE_AI_NEXT_HOST_SIM_CHECKSUM, CpHandle::NULL, [u, 0, 0]) as u32);
        count = count.wrapping_add(1);
        u = cpp(EE_AI_NEXT_HOST_SIM_NEXT_UNIT, CpHandle::NULL, [u, 0, 0]);
    }
    let tick = crate::ai::ai_world_read(|t| {
        crate::world::WorldView::global(t).and_then(|w| w.physics()).map_or(0, |r| r.get().mCurrentTick as i64)
    });
    let seed = cpp(EE_AI_NEXT_HOST_SIM_SEED, CpHandle::NULL, [0, 0, 0]);
    let inputs = cpp(EE_AI_NEXT_HOST_SIM_INPUTS, CpHandle::NULL, [0, 0, 0]);
    [tick, count as i64, units as i64, seed, inputs]
}

pub(super) fn forests_len() -> usize {
    cm_table(EeAStarCmTable::Forests).len()
}

pub(super) fn forest_id(index: usize) -> i32 {
    let h = cm_table(EeAStarCmTable::Forests).get(index).copied().unwrap_or(0);
    if h != 0 {
        crate::astar::objects::with_forest(h, |f| f.id as i32).unwrap_or(-1)
    } else {
        -1
    }
}

pub(super) fn forest_point(index: usize, tile: [i32; 2], hull: bool) -> (i32, i32) {
    let h = cm_table(EeAStarCmTable::Forests).get(index).copied().unwrap_or(0);
    if h == 0 {
        return (0, 0);
    }
    crate::astar::objects::with_area(h, |a, tiles| {
        if hull {
            let q = crate::astar::area_ops::closest_hull_point(
                a,
                crate::astar::hull::EeHullPoint { x: tile[0], y: tile[1] },
            );
            (q.x, q.y)
        } else {
            let q = tiles.set.closest_point(crate::astar::continent_grid::EePoint { x: tile[0], y: tile[1] });
            (q.x, q.y)
        }
    })
    .unwrap_or((0, 0))
}

fn plat_open(path: &CStr, read: bool) -> Option<Vec<u8>> {
    // SAFETY: `path` is a valid NUL-terminated path passed to `PlatFOpen`
    unsafe {
        let f = ee_base::plat_sys::file::imp::PlatFOpen(path.as_ptr(), c"rb".as_ptr()).cast::<libc::FILE>();
        if f.is_null() {
            return None;
        }
        let mut bytes = Vec::new();
        let mut ok = true;
        if read {
            let mut buffer = [0u8; 4096];
            loop {
                let n = libc::fread(buffer.as_mut_ptr().cast(), 1, buffer.len(), f);
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..n]);
            }
            ok = libc::ferror(f) == 0;
        }
        libc::fclose(f);
        ok.then_some(bytes)
    }
}

pub(super) fn read_file(path: &CStr) -> Option<Vec<u8>> {
    plat_open(path, true)
}

pub(super) fn file_exists(path: &CStr) -> bool {
    plat_open(path, false).is_some()
}

pub(super) fn town_tile_raw(me: CpHandle) -> Option<(i32, i32)> {
    ctx_of(me.0).town_tile().map(|t| (t[0], t[1]))
}

pub(super) fn population(me: CpHandle, query: PopQuery) -> i64 {
    let ctx = ctx_of(me.0);
    match query {
        PopQuery::TotalNoPending => player_op(me, pl::EE_CP_PLAYER_TOTAL_POPULATION, 0, &[1, 0]),
        PopQuery::Limit => pl::ee_cp_pl_population_limit(me.0, 0) as i64,
        PopQuery::TotalWithPending => player_op(me, pl::EE_CP_PLAYER_TOTAL_POPULATION, 0, &[1, 1]),
        PopQuery::BaseLimit => player_op(me, pg::EE_CP_PLAYER_BASE_POP_LIMIT, 0, &[]),
        PopQuery::Cap => ctx.record().mPopulationCap as i64,
        PopQuery::DropOffDistance => ctx.record().mDropOffDistance as i64,
    }
}

pub(super) fn rc_count(me: CpHandle) -> usize {
    ctx_of(me.0).record().lists().centers.len()
}

pub(super) fn rc_info(me: CpHandle, k: usize) -> [i64; 3] {
    pg::center_info(&ctx_of(me.0), k)
}

pub(super) fn rc_unit(me: CpHandle, k: usize, u: usize) -> u64 {
    pg::center_unit(&ctx_of(me.0), k, u)
}

pub(super) fn rc_center(me: CpHandle, k: usize) -> [i32; 2] {
    let mut tile = [0i32; 2];
    pg::center_get_center_at(&ctx_of(me.0), k, &mut tile);
    tile
}

pub(super) fn goal_unit(goal: u64, target: GoalTargetKind) -> u64 {
    if matches!(target, GoalTargetKind::Attack) {
        return crate::combat::goal_attack::attack_of(goal).target;
    }
    let what = match target {
        GoalTargetKind::Gather => crate::units::rust_goal::EE_UNITS_GOAL_GATHER_FIELDS,
        GoalTargetKind::Build => crate::units::rust_goal::EE_UNITS_GOAL_BUILD_FIELDS,
        GoalTargetKind::Attack => unreachable!(),
    };
    let mut io = crate::units::rust_goal::EeUnitsGoalIo::default();
    crate::units::goal_obj::ee_units_goal_call(what, std::ptr::with_exposed_provenance(goal as usize), 0, 0, &mut io)
        as u64
}

pub(super) fn danger_count(me: CpHandle) -> usize {
    ctx_of(me.0).record().lists().zones.len()
}

pub(super) fn danger_at(me: CpHandle, i: usize) -> EeCpDangerZone {
    ctx_of(me.0).record().lists().zones[i]
}

pub(super) fn danger_add(me: CpHandle, zone: EeCpDangerZone) {
    ctx_of(me.0).record().lists_mut().zones.push(zone);
}

pub(super) fn danger_erase(me: CpHandle, i: usize) {
    ctx_of(me.0).record().lists_mut().zones.remove(i);
}

fn order_common(unit: u64, reference: bool, set_goal: impl FnOnce()) {
    let me = CpHandle::NULL;
    if reference {
        player_op(me, pg::EE_CP_CENTER_UNIT_REFERENCE, unit, &[]);
    }
    player_op(me, pl::EE_CP_PLAYER_CLEAR_GOALS, unit, &[]);
    set_goal();
    player_op(me, pl::EE_CP_PLAYER_START_ACTION, unit, &[ACTION_PREPARE_TO_MOVE]);
    player_op(me, pl::EE_CP_PLAYER_ACTION_CHANGED, unit, &[]);
    if reference {
        player_op(me, pg::EE_CP_CENTER_UNIT_DEREFERENCE, unit, &[]);
    }
}

pub(super) fn order_attack(unit: u64, target: u64, reference: bool) {
    order_common(unit, reference, || {
        cpp(EE_AI_NEXT_HOST_SET_ATTACK, CpHandle::NULL, [unit as i64, target as i64, 0]);
    });
}

pub(super) fn order_move(unit: u64, tile: [i32; 2]) {
    order_common(unit, true, || {
        cpp(EE_AI_NEXT_HOST_SET_LOCATION, CpHandle::NULL, [unit as i64, tile[0] as i64, tile[1] as i64]);
    });
}

pub(super) fn micro_player(slot: u8) -> CpHandle {
    let cp = crate::ai::ai_world(|w| {
        let pid = crate::ids::PlayerId::new(slot)?;
        let p = w.player(pid)?;
        let cp = p.computer()?;
        if cp.objects.mUnitsState.is_null() || cp.objects.mNextState.is_null() || !cp.fields.mActive {
            return None;
        }
        Some(CpHandle(std::ptr::from_ref(p) as usize as u64))
    });
    cp.unwrap_or(CpHandle::NULL)
}

fn cm_table(t: crate::astar::cm::EeAStarCmTable) -> &'static [u64] {
    crate::astar::world_view::cm().map_or(&[], |r| &r.tables().tables[t as usize][..])
}

/// EE-SIM's AREAS line: the continent manager's areas (serial/kind), its serial counter and its lists' sizes.
pub(super) fn areas_line() -> Vec<u8> {
    let Some(r) = crate::astar::world_view::cm() else { return b"\n".to_vec() };
    let n = |t| cm_table(t).len();
    let areas = &r.tables().areas;
    let mut l = format!(
        "AREAS digest={:08x} last={} continents={} hills={} pathareas={} sectors={} subsectors={} chokepoints={} forests={} areas={}:",
        crate::astar::cm_io::regions_digest(r) as u32,
        r.last_serial as u32,
        n(EeAStarCmTable::Continents),
        n(EeAStarCmTable::Hills),
        n(EeAStarCmTable::PathAreas),
        n(EeAStarCmTable::PathSectors),
        n(EeAStarCmTable::PathSubSectors),
        n(EeAStarCmTable::ChokePoints),
        n(EeAStarCmTable::Forests),
        areas.len(),
    );
    for a in areas.iter() {
        let kind = if a.area != 0 {
            crate::astar::objects::with_area(a.area, |r, _| r.area_type as i64).unwrap_or(-1)
        } else {
            -1
        };
        l.push_str(&format!(" {}/{}", a.serial as u32, kind));
    }
    l.push('\n');
    l.into_bytes()
}
