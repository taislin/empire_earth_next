//! The path manager's host operations on a unit, its goals and a request (the paths lane's round 1; were
//! EEPathManager.cpp's host cases and `RequestUnitPaths`): a found graph path given to the unit (location goals) or
//! to the request (its tiles and length), the request count, the path-done flag, the capture's unit facts and
//! `ClampTile`. Queue changes are complete before the class receives its action notification.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

pub(super) fn tile_center((x, y): (i32, i32)) -> ee_base::math::types::Ge3DPoint {
    ee_base::math::types::Ge3DPoint { x: x as f32 + 0.5, y: y as f32 + 0.5, z: 0.0 }
}

pub(super) fn clamp(map: &crate::world::Map, tile: (i32, i32)) -> (i32, i32) {
    if map.tile(i64::from(tile.0), i64::from(tile.1)).is_some() {
        tile
    } else {
        map.terrain.closest_tile_to_point(tile_center(tile))
    }
}

/// `kGoalLocation`, `kGoalAttackUnit`
const GOAL_LOCATION: u8 = 1;
const GOAL_ATTACK_UNIT: u8 = 2;

/// A found graph path's request part: the tiles from the goal's end (the path's last sub sector first) and the
/// summed distance (`UMAbs` of each tile's offsets from the last, the start's offsets from it first).
pub fn request_path(locations: &[(i32, i32)], from: Option<(i32, i32)>) -> (Vec<(i32, i32)>, i32) {
    let mut tiles = Vec::new();
    let mut distance = 0i32;
    let mut last = (0, 0);
    if let Some(&l) = locations.last() {
        last = l;
        tiles.push(l);
        if let Some(f) = from {
            distance = f.0.wrapping_sub(l.0).wrapping_abs().wrapping_add(f.1.wrapping_sub(l.1).wrapping_abs());
        }
    }
    let n = locations.len() as i64;
    let mut i = n - 2;
    while i >= 0 {
        let t = locations[i as usize];
        tiles.push(t);
        distance = distance.wrapping_add(
            t.0.wrapping_sub(last.0).wrapping_abs().wrapping_add(t.1.wrapping_sub(last.1).wrapping_abs()),
        );
        i -= 1;
    }
    (tiles, distance)
}

/// How many location goals `RequestUnitPaths` gives a unit for a path of `n` sub sectors (`(long)n - 2`, none below).
pub fn unit_goal_count(n: usize) -> usize {
    (n as i64 - 2).max(0) as usize
}

fn complete_path(unit: &mut crate::world::Unit) {
    unit.complex.mIsPathDone = true;
    unit.complex.mBoundedPathTiles.clear();
}

#[derive(Debug, Eq, PartialEq)]
struct UnitPath {
    attack: bool,
    forced: bool,
}

/// Mark the request even if the queue or tile prevents accepting the path.
/// Release the unit and goal arena before any goal initialization or action callback.
fn prepare_unit_path(world: &mut crate::World, unit: u64) -> Option<UnitPath> {
    use crate::world::goal::GoalKind;
    let u = world.units().get_by_handle(unit)?;
    let on_tile = u.rts.mTile.is_some();
    let queue = u.owned_goal_queue(0);
    let queued = queue.map_or(0, |q| q.len());
    let back = queue.and_then(|q| q.goals.last().copied());
    let (attack, forced) = match u.complex.mGoalState.and_then(|id| world.goals_mut().get_mut(id)) {
        Some(goal) => {
            goal.b1d = true;
            let forced = goal.kind != GOAL_LOCATION || matches!(&goal.state,GoalKind::Location(l) if l.forced_move);
            (goal.kind == GOAL_ATTACK_UNIT && !goal.b1c, forced)
        }
        None => (false, true),
    };
    if !on_tile
        || queued == 0
        || (attack && queued <= 1)
        || (!attack && crate::units::goals::auto_waypoint_in(world.goals(), back?))
    {
        return None;
    }
    Some(UnitPath { attack, forced })
}

/// A PMRQ record must describe one unit generation and its current goal.
/// Snapshot these together after the waypoint callback has returned.
#[derive(Debug, PartialEq)]
pub(super) struct PathCapture {
    pub done: bool,
    pub requests: i32,
    pub bounded: u32,
    pub queued: u32,
    pub kind: i32,
    pub xy: (f32, f32),
}

pub(super) fn capture_facts_in(world: &crate::World, unit: u64) -> Option<PathCapture> {
    let u = world.units().get_by_handle(unit)?;
    let queued = u.owned_goal_queue(0).map_or(0, |queue| queue.len() as u32);
    use crate::world::goal::{Goal, GoalKind};
    let xy = match u.complex.mGoalState.and_then(|id| world.goals().get(id)) {
        Some(Goal { kind: GOAL_LOCATION, state: GoalKind::Location(l), .. }) => (l.location[0], l.location[1]),
        _ => (0.0, 0.0),
    };
    // No handle is -1 on the wire. A stale nonzero handle was encoded as 0.
    let kind = u.complex.mGoalState.map_or(-1, |id| i32::from(world.goals().kind_id(id.to_raw()).0));
    Some(PathCapture {
        done: u.complex.mIsPathDone,
        requests: u.complex.mNumPathRequests,
        bounded: u.complex.mBoundedPathTiles.len() as u32,
        queued,
        kind,
        xy,
    })
}

#[cfg(not(test))]
pub use game::*;

#[cfg(not(test))]
mod game {

    use super::*;
    use crate::astar::cm::EeAStarCmTable;
    use crate::astar::world_view::{unit_id_in, write_world};
    use crate::units::goals;
    use crate::units::waypoints as wp;

    /// Sub sector `id`'s location (`GetPathSubSector(id)->GetLocation()`).
    fn sub_location(id: i32) -> (i32, i32) {
        let r = crate::astar::world_view::cm().expect("the continent manager");
        let h = r.tables().tables[EeAStarCmTable::PathSubSectors as usize][id as u16 as usize];
        let l = crate::astar::objects::with_sub(h, |s, _| s.location).unwrap_or_default();
        (l.x as i32, l.y as i32)
    }

    /// `EEPathManager::RequestUnitPaths(unit, request, path, from)`: the found graph path's sub sector ids `path` (the
    /// goal's first) given to the unit as location goals (before a pending attack, or replacing its goal), or to the
    /// request as tiles.
    pub fn request_unit_paths(unit: u64, request: u64, path: &[i32], from: u64) {
        if unit != 0 {
            let Some(UnitPath { attack, forced }) = write_world(|world| prepare_unit_path(world, unit)) else {
                return;
            };
            if path.len() > 1 {
                let mut set = false;
                for &id in &path[..unit_goal_count(path.len())] {
                    let tile = sub_location(id);
                    let g = wp::new_auto_waypoint(
                        unit,
                        wp::WaypointSource::Individual { forced },
                        [tile.0 as f32 + 0.5, tile.1 as f32 + 0.5, 0.0],
                    );
                    if !attack {
                        goals::ee_units_unit_set_goal(unit, g, true, 0);
                        set = true;
                    } else {
                        goals::add_goal(unit, 0, 1, g);
                        goals::refresh_both(unit);
                    }
                }
                goals::refresh_both(unit);
                if set {
                    wp::prepare_to_move(unit);
                }
            }
        } else if request != 0 {
            let locations: Vec<(i32, i32)> = path.iter().map(|&id| sub_location(id)).collect();
            let start = crate::astar::objects::with_sub(from, |s, _| (s.location.x as i32, s.location.y as i32));
            let (tiles, length) = request_path(&locations, start);
            crate::astar::request::set_path(request, &tiles, length);
        }
    }

    /// Count every request, including detached units and parts omitted from the history.
    pub fn count_request(unit: u64) -> bool {
        write_world(|w| {
            let Some(id) = unit_id_in(w, unit) else {
                return false;
            };
            let Some(u) = w.units_mut().get_mut(id) else {
                return false;
            };
            u.complex.mNumPathRequests = u.complex.mNumPathRequests.wrapping_add(1);
            if u.complex.mIsDetachedFromAI || u.complex.mPreviousPart.is_some() {
                return false;
            }
            let owner = u.rts.mPlayer;
            let player = w.player_by_handle(crate::units::rec::player_handle_in(w, owner));
            player.is_none_or(|p| !p.is_human() || p.raw_id() == 0)
        })
    }

    pub fn path_done(unit: u64) {
        write_world(|w| {
            if let Some(u) = unit_id_in(w, unit).and_then(|id| w.units_mut().get_mut(id)) {
                super::complete_path(u);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepting_a_path_marks_the_current_goal_even_when_rejected() {
        use crate::units::goals::EeUnitsGoalQueue;
        use crate::units::location::EeUnitsLocationGoal;
        use crate::world::goal::GoalKind;
        let mut world = crate::World::new();
        let original = world.goals_mut().alloc(GOAL_LOCATION, false, 0);
        let attack = world.goals_mut().alloc(GOAL_ATTACK_UNIT, false, 0);
        let mut location = EeUnitsLocationGoal { location: [1.25, -2.5, 4.0], forced_move: true, ..Default::default() };
        world.goals_mut().set_kind_state(original.to_raw(), GoalKind::Location(location));
        let mut u = Box::new(crate::world::Unit::new(true));
        u.complex.mGoalState = Some(original);
        let (id, handle) = world.units_mut().insert(u, false);
        assert_eq!(prepare_unit_path(&mut world, handle), None);
        assert!(world.goals().get(original).unwrap().b1d);
        let u = world.units_mut().get_mut(id).unwrap();
        u.rts.mTile = Some(crate::ids::TilePos::new(0, 0));
        u.push_owned_goal_queue(Box::new(EeUnitsGoalQueue {
            unit: handle,
            goals: vec![original.to_raw()],
            ..Default::default()
        }));
        let captured = capture_facts_in(&world, handle).unwrap();
        assert_eq!((captured.queued, captured.kind, captured.xy), (1, 1, (1.25, -2.5)));
        assert_eq!(prepare_unit_path(&mut world, handle), Some(UnitPath { attack: false, forced: true }));
        location.auto_waypoint = true;
        world.goals_mut().set_kind_state(original.to_raw(), GoalKind::Location(location));
        assert_eq!(prepare_unit_path(&mut world, handle), None);
        world.units_mut().get_mut(id).unwrap().complex.mGoalState = Some(attack);
        assert_eq!(prepare_unit_path(&mut world, handle), None);
        world.units_mut().get_mut(id).unwrap().owned_goal_queue_mut(0).unwrap().goals.insert(0, attack.to_raw());
        assert_eq!(prepare_unit_path(&mut world, handle), Some(UnitPath { attack: true, forced: true }));
        let captured = capture_facts_in(&world, handle).unwrap();
        assert_eq!((captured.queued, captured.kind, captured.xy), (2, 2, (0.0, 0.0)));
        world.goals_mut().get_mut(attack).unwrap().b1c = true;
        assert_eq!(prepare_unit_path(&mut world, handle), None);
    }

    #[test]
    fn path_capture_keeps_absent_and_stale_goals_distinct() {
        let mut world = crate::World::new();
        let mut u = Box::new(crate::world::Unit::new(true));
        u.complex.mIsPathDone = true;
        u.complex.mNumPathRequests = -2;
        u.complex.mBoundedPathTiles.push(Default::default());
        let (id, handle) = world.units_mut().insert(u, false);
        assert_eq!(capture_facts_in(&world, 0), None);
        let facts = capture_facts_in(&world, handle).unwrap();
        assert_eq!((facts.done, facts.requests, facts.bounded, facts.kind), (true, -2, 1, -1));
        let other = crate::World::new().goals_mut().alloc(GOAL_LOCATION, false, 0);
        world.units_mut().get_mut(id).unwrap().complex.mGoalState = Some(other);
        assert_eq!(capture_facts_in(&world, handle).unwrap().kind, 0);
    }

    #[test]
    fn completed_path_discards_its_bounded_tiles() {
        let mut u = crate::world::Unit::new(true);
        u.complex.mIsPathDone = false;
        u.complex.mBoundedPathTiles.push(Default::default());
        complete_path(&mut u);
        assert!(u.complex.mIsPathDone);
        assert!(u.complex.mBoundedPathTiles.is_empty());
    }

    #[test]
    fn the_request_path_is_last_first_with_the_distances_from_the_last() {
        // the ids' locations, the goal's first: the path runs from the last back to the first
        let l = [(10, 10), (7, 9), (3, 2)];
        let (tiles, d) = request_path(&l, Some((1, 1)));
        assert_eq!(tiles, vec![(3, 2), (7, 9), (10, 10)]);
        // |1-3|+|1-2| = 3, then each from the last (3, 2): (4 + 7) + (7 + 8)
        assert_eq!(d, 3 + 11 + 15);
        let (tiles, d) = request_path(&l, None);
        assert_eq!((tiles.len(), d), (3, 26));
        assert_eq!(request_path(&[], Some((5, 5))), (vec![], 0));
        assert_eq!(request_path(&[(4, 4)], Some((5, 6))), (vec![(4, 4)], 3));
    }

    #[test]
    fn a_unit_gets_a_goal_per_sub_sector_but_the_last_two() {
        assert_eq!(unit_goal_count(0), 0);
        assert_eq!(unit_goal_count(1), 0);
        assert_eq!(unit_goal_count(2), 0);
        assert_eq!(unit_goal_count(5), 3);
    }
}
