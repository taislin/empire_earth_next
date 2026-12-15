//! The path manager's bounded searches and a finished tile search's result (EEPathManager.cpp), the C++ bodies in
//! their order over the manager's host: `TryShortPath` (the short search before a tile search), `FindPath` (the
//! wall manager's and the storm's bounded path), `FindBoundedPath` (`EEUnitClass`'s), `FinishPath` with
//! `FinishFoundPath` and `FinishFailedPath` (the path found so far joined through a short detour), and the
//! splicing between them: `TrimPath`, `AppendWaypoints`, `JoinPaths`, `RunBoundedPath` (the decisions are
//! `path_splice.rs`'s). The PMSP records (TEST ONLY) are written here in the C++'s layout and committed through
//! the host. The bounded machine, its goal and modifiers, the units and the C++ vectors stay the host's.

use crate::astar::path_splice::{
    append_waypoints, bounds_around, detour_join_count, join_paths, short_path_revs, trim_index, um_floor,
    EePathBounds, EePathPoint,
};
use crate::astar::pm::PathHost;
/// PMSP and its kinds
const PMSP: u32 = 0x5053_4d50;
const KIND_TRIM: u32 = 1;
const KIND_APPEND: u32 = 2;
const KIND_JOIN: u32 = 3;
const KIND_DETOUR: u32 = 4;
const KIND_SHORT_PATH: u32 = 5;
const KIND_FAILED_BOUNDS: u32 = 6;

/// A PMSP record (TEST ONLY): kept only while the capture is on.
struct Record {
    on: bool,
    data: Vec<u8>,
}

impl Record {
    fn new(host: &mut dyn PathHost, on: bool) -> Record {
        Record { on: on && host.recording(), data: Vec::new() }
    }
    fn u32(&mut self, v: u32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.data.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    /// `EEPathCapturePoints` / `EEPathCaptureWaypoints`: the count, then x, y, z
    fn points(&mut self, p: &[EePathPoint]) {
        self.u32(p.len() as u32);
        for q in p {
            self.f32(q.x);
            self.f32(q.y);
            self.f32(q.z);
        }
    }
    /// `EEPathCaptureBounds`: top, left, bottom, right
    fn bounds(&mut self, b: &EePathBounds) {
        for v in [b.top, b.left, b.bottom, b.right] {
            self.i32(v);
        }
    }
    fn commit(self, host: &mut dyn PathHost) {
        if self.on {
            host.commit_record(PMSP, &self.data);
        }
    }
}

/// `TrimPath`: the path cut from its last point on the unit's tile on (the part walked), the unit's path dropped.
pub fn trim_path(host: &mut dyn PathHost, unit: u64, path: &mut Vec<EePathPoint>) -> bool {
    let waypoints = host.waypoint_count(unit);
    let (x, y) = host.unit_location(unit);
    let mut rec = Record::new(host, true);
    if rec.on {
        rec.u32(KIND_TRIM);
        rec.u32(waypoints as u32);
        rec.f32(x);
        rec.f32(y);
        rec.points(path);
    }
    let mut result = false;
    if let Some(cut) = trim_index(path, waypoints, x, y) {
        result = true;
        path.truncate(cut);
        host.drop_path(unit);
    }
    if rec.on {
        rec.u32(result as u32);
        rec.u32(path.len() as u32);
    }
    rec.commit(host);
    result
}

/// `AppendWaypoints`: unless `TrimPath` cuts the path, the unit's waypoints after it, then its path dropped.
pub fn append_unit_waypoints(host: &mut dyn PathHost, unit: u64, path: &mut Vec<EePathPoint>) {
    if unit == 0 {
        return;
    }
    let mut rec = Record::new(host, true);
    if rec.on {
        rec.u32(KIND_APPEND);
        rec.points(path);
        let w = host.waypoints(unit);
        rec.points(&w);
    }
    if trim_path(host, unit, path) {
        if rec.on {
            rec.u32(1);
        }
        rec.commit(host);
        return;
    }
    let waypoints = host.waypoints(unit);
    append_waypoints(path, &waypoints);
    if rec.on {
        rec.u32(0);
        rec.points(path);
    }
    rec.commit(host);
    if !path.is_empty() {
        host.drop_path(unit);
    }
}

/// `JoinPaths` (its out path always given here): the path up to its point `count` from the end, then the detour.
fn join(
    host: &mut dyn PathHost,
    path: &[EePathPoint],
    detour: &[EePathPoint],
    out: &mut Vec<EePathPoint>,
    count: usize,
) -> bool {
    let mut rec = Record::new(host, true);
    if rec.on {
        rec.u32(KIND_JOIN);
        rec.points(path);
        rec.points(detour);
        rec.i32(count as i32);
    }
    let mut result = false;
    if !detour.is_empty() {
        if let Some(joined) = join_paths(path, detour, count) {
            out.extend(joined);
            result = true;
        }
    }
    if rec.on {
        rec.u32(result as u32);
        rec.points(out);
    }
    rec.commit(host);
    result
}

/// `FinishPath`: a failed path unless the goal accepted the nearest tile and did not take it. No unit (a request's
/// search): nothing to apply.
pub fn finish_path(host: &mut dyn PathHost, machine: u64, unit: u64) {
    let (found, blocked) = host.tile_flags(machine);
    if !found || blocked {
        finish_failed_path(host, machine, unit);
    } else {
        // FinishFoundPath
        let path = host.tile_points(machine);
        if unit == 0 {
            return;
        }
        host.take_path(unit, &path, false);
        host.path_done(unit);
        host.snap_path(unit, false);
    }
}

/// `FinishFailedPath`: the points found so far, joined through a short bounded detour (50 revs inside 26 tiles)
/// onto the unit's waypoints when one of the last ten points is reached, else with the waypoints appended.
pub fn finish_failed_path(host: &mut dyn PathHost, machine: u64, unit: u64) {
    let mut path = host.tile_points(machine);
    if unit == 0 {
        // a request's search: the machine's points are not a unit's to keep
        return;
    }
    let mut joined: Vec<EePathPoint> = Vec::new();
    host.path_done(unit);
    let waypoints = host.waypoint_count(unit);
    if path.len() > waypoints && waypoints > 0 {
        let from = host.unit_tile(unit);
        let p = path[path.len() - waypoints];
        let to = (um_floor(p.x), um_floor(p.y));
        let (dx, dy) = (from.0.wrapping_sub(to.0), from.1.wrapping_sub(to.1));
        if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= 2 {
            trim_path(host, unit, &mut path);
        }
    }
    let waypoints = host.waypoint_count(unit);
    let detour_wanted = waypoints >= 1 && {
        if path.len() > 4 {
            true
        } else if path.is_empty() {
            false
        } else {
            let first = host.waypoints(unit)[0];
            let t = host.unit_tile(unit);
            um_floor(first.x).wrapping_sub(t.0).wrapping_abs() > 1
                || um_floor(first.y).wrapping_sub(t.1).wrapping_abs() > 1
        }
    };
    if !detour_wanted {
        append_unit_waypoints(host, unit, &mut path);
        host.take_path(unit, &path, true);
    } else {
        let map = host.current_map();
        host.prepare_bounded(map);
        let count = path.len().min(10);
        let p = path[path.len() - count];
        let to = (um_floor(p.x), um_floor(p.y));
        let from = host.unit_tile(unit);
        let size = host.map_extent(map);
        let bounds = bounds_around(from, 26, size);
        let mut rec = Record::new(host, true);
        if rec.on {
            rec.u32(KIND_FAILED_BOUNDS);
            rec.i32(from.0);
            rec.i32(from.1);
            rec.i32(size);
            rec.bounds(&bounds);
        }
        rec.commit(host);
        host.set_bounds(&bounds);
        host.bounded_limit(50);
        let kind = host.tile_kind(machine);
        host.bounded_kind(kind);
        let mut done = false;
        // one detour list: the goal's GetPoints appends, so a second call after a failed join doubles it, as in
        // the C++
        let mut detour: Vec<EePathPoint> = Vec::new();
        // RunBoundedPath(50)
        if host.run_detour(unit, 50, from, to) {
            detour.extend(host.detour_points());
            done = join(host, &path, &detour, &mut joined, count);
        }
        if !done && !path.is_empty() {
            detour.extend(host.detour_points());
            if !detour.is_empty() {
                let index = detour_join_count(&path, &detour);
                let mut rec = Record::new(host, true);
                if rec.on {
                    rec.u32(KIND_DETOUR);
                    rec.points(&path);
                    rec.points(&detour);
                    rec.i32(index.map_or(-1, |i| i as i32));
                }
                rec.commit(host);
                if let Some(index) = index {
                    done = join(host, &path, &detour, &mut joined, index);
                }
            }
            if !done {
                append_unit_waypoints(host, unit, &mut path);
                host.take_path(unit, &path, true);
            }
        }
        if done {
            host.drop_path(unit);
            host.take_path(unit, &joined, true);
        }
        host.reset_bounded();
    }
    host.snap_path(unit, true);
}

/// `TryShortPath`: a short bounded search toward `to` (a few steps, more with the queue and the distance), its
/// result given to the unit; `to` becomes the tile reached. The goal's took-nearest flag.
pub fn try_short_path(
    host: &mut dyn PathHost,
    unit: u64,
    map: u64,
    kind: i64,
    from: (i32, i32),
    to: &mut (i32, i32),
    queued: i32,
) -> bool {
    let machine = host.prepare_bounded(map);
    host.bounded_kind(kind);
    host.bounded_unit(unit);
    // (the original's search node held the unit; a request's search has none)
    let held = unit != 0;
    if held {
        host.unit_reference(unit, true);
    }
    host.bounded_endpoints(from, *to);
    let revs = short_path_revs(queued, from, *to);
    host.bounded_limit(revs);
    let size = host.map_extent(map);
    let bounds = bounds_around(from, revs.wrapping_add(1), size);
    let mut rec = Record::new(host, true);
    if rec.on {
        rec.u32(KIND_SHORT_PATH);
        for v in [queued, from.0, from.1, to.0, to.1, size, revs] {
            rec.i32(v);
        }
        rec.bounds(&bounds);
    }
    rec.commit(host);
    host.set_bounds(&bounds);
    host.run_bounded();
    finish_path(host, machine, unit);
    let result = host.tile_flags(machine).1;
    *to = host.bounded_tile();
    if held {
        host.path_done(unit);
    }
    host.reset_bounded();
    if held {
        host.unit_reference(unit, false);
    }
    result
}

/// `FindPath(unit, map, ...)`: a bounded search of at most 200 steps (a window around `from` when `bounds` is
/// empty) into the C++ vectors `out_path` and `out_visited` (0: none). `bounds` is bottom, left, right, top.
#[allow(clippy::too_many_arguments)]
pub fn find_path(
    host: &mut dyn PathHost,
    unit: u64,
    map: u64,
    from: (i32, i32),
    to: (i32, i32),
    bounds: [i32; 4],
    out_path: &mut Vec<crate::astar::continent_grid::EePoint>,
    kind: i64,
    revs: i64,
    modifier: u64,
    out_visited: Option<&mut Vec<crate::astar::continent_grid::EePoint>>,
) {
    let (raw_from, _) = (from, to);
    let mut b = bounds;
    let mut revs = revs;
    let [from, to] = host.endpoints(map, [from, to]).tiles;
    host.prepare_bounded(map);
    if modifier != 0 {
        host.bounded_modifier(modifier);
    } else {
        host.bounded_kind(kind);
    }
    host.bounded_unit(unit);
    host.bounded_endpoints(from, to);
    if revs <= 0 {
        if unit != 0 {
            let r = host.path_budget(unit, from, to);
            host.bounded_limit(r);
        } else {
            host.bounded_limit(200);
        }
        revs = i64::from(host.bounded_max());
        if revs > 200 {
            revs = 200;
            host.bounded_limit(revs as i32);
        }
    } else {
        if revs > 200 {
            revs = 200;
        }
        host.bounded_limit(revs as i32);
    }
    let revs = revs as i32;
    // the window grows from the unclamped start (bottom, left, right, top)
    if b[1] == b[2] || b[0] == b[3] {
        b[3] = raw_from.1.wrapping_sub(revs).wrapping_sub(1);
        if b[3] <= 0 {
            b[3] = 0;
        }
        b[1] = raw_from.0.wrapping_sub(revs).wrapping_sub(1);
        if b[1] <= 0 {
            b[1] = 0;
        }
        let last = host.map_extent(map).wrapping_sub(1);
        b[2] = raw_from.0.wrapping_add(1).wrapping_add(revs);
        if b[2] >= last {
            b[2] = last;
        }
        b[0] = raw_from.1.wrapping_add(1).wrapping_add(revs);
        if b[0] >= last {
            b[0] = last;
        }
    }
    host.set_bounds(&EePathBounds { top: b[3], left: b[1], bottom: b[0], right: b[2] });
    host.run_bounded();
    {
        let (path, visited) = host.bounded_path(out_visited.is_some());
        out_path.extend(path);
        if let Some(v) = out_visited {
            v.extend(visited);
        }
    }
    host.reset_bounded();
}

/// `FindBoundedPath`: a bounded search within `margin` tiles of `from`; when it reaches `to`, its path (start
/// first). Returns the path and whether it reached `to`.
pub fn find_bounded_path(
    host: &mut dyn PathHost,
    unit: u64,
    map: u64,
    kind: i64,
    from: (i32, i32),
    to: (i32, i32),
    margin: i32,
) -> (bool, Vec<EePathPoint>) {
    let raw_from = from;
    let [from, to] = host.endpoints(map, [from, to]).tiles;
    host.prepare_bounded(map);
    let machine = host.prepare_bounded(map);
    let last = host.map_extent(map).wrapping_sub(1);
    let low = |v: i32| if v.wrapping_sub(margin) > 0 { v.wrapping_sub(margin) } else { 0 };
    let high = |v: i32| if v.wrapping_add(margin) < last { v.wrapping_add(margin) } else { last };
    let bounds =
        EePathBounds { top: low(raw_from.1), left: low(raw_from.0), right: high(raw_from.0), bottom: high(raw_from.1) };
    host.set_bounds(&bounds);
    host.bounded_kind(kind);
    host.start_bounded(unit, margin, from, to);
    host.run_bounded();
    let path = host.tile_points(machine);
    let reached = host.bounded_tile() == to;
    let out: Vec<EePathPoint> = if reached { path.iter().rev().copied().collect() } else { Vec::new() };
    host.release_bounded_modifier();
    host.reset_bounded();
    (reached, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::astar::pm::tests::Fake;
    fn p(x: f32, y: f32) -> EePathPoint {
        EePathPoint { x, y, z: 0.0 }
    }

    fn word(b: &[u8], k: usize) -> u32 {
        u32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]])
    }

    /// TrimPath's record: kind, waypoints, location, the path, then the result and the length; the unit's path
    /// dropped when cut.
    #[test]
    fn trim_records_and_cuts() {
        let mut host = Fake::capture(vec![p(9.5, 9.5)], (2.7, 2.1));
        let mut path = vec![p(1.5, 1.5), p(2.5, 2.5), p(2.2, 2.9), p(5.5, 5.5)];
        assert!(trim_path(&mut host, 1, &mut path));
        assert_eq!(path.len(), 2);
        assert_eq!(host.dropped, 1);
        let r = &host.records[0];
        assert_eq!(word(r, 0), KIND_TRIM);
        assert_eq!(word(r, 1), 1);
        assert_eq!(f32::from_bits(word(r, 2)), 2.7);
        assert_eq!(word(r, 4), 4);
        assert_eq!(r.len(), 4 * (5 + 12 + 2));
        assert_eq!(word(r, 17), 1);
        assert_eq!(word(r, 18), 2);
    }

    /// AppendWaypoints: TrimPath's record first, then its own; the waypoints after the path, the unit's path
    /// dropped.
    #[test]
    fn append_after_no_trim() {
        let mut host = Fake::capture(vec![p(7.5, 7.5), p(8.5, 8.5)], (0.5, 0.5));
        let mut path = vec![p(1.5, 1.5)];
        append_unit_waypoints(&mut host, 1, &mut path);
        assert_eq!(path, vec![p(1.5, 1.5), p(8.5, 8.5), p(7.5, 7.5)]);
        assert_eq!(host.dropped, 1);
        assert_eq!(host.records.len(), 2);
        assert_eq!(word(&host.records[0], 0), KIND_TRIM);
        let r = &host.records[1];
        assert_eq!(word(r, 0), KIND_APPEND);
        // kind, the path (1 point), the waypoints (2), the trim flag, the path after (3)
        assert_eq!(r.len(), 4 * (1 + 4 + 7 + 1 + 10));
        assert_eq!(word(r, 12), 0);
    }

    /// JoinPaths' record and result.
    #[test]
    fn join_records() {
        let mut host = Fake::capture(Vec::new(), (0.0, 0.0));
        let path = [p(0.5, 0.5), p(1.5, 1.5), p(2.5, 2.5)];
        let mut out = Vec::new();
        assert!(join(&mut host, &path, &[p(1.9, 1.1), p(4.5, 4.5)], &mut out, 2));
        assert_eq!(out, vec![p(0.5, 0.5), p(1.9, 1.1), p(4.5, 4.5)]);
        let r = &host.records[0];
        assert_eq!(word(r, 0), KIND_JOIN);
        assert_eq!(word(r, 1 + 10 + 7), 2);
        assert_eq!(word(r, 1 + 10 + 7 + 1), 1);
        assert!(!join(&mut host, &path, &[], &mut Vec::new(), 1));
    }

    /// A request's search has no unit: FinishPath applies nothing to one (the original's node held a pointer; a
    /// dead unit's id resolves to 0 in the port, so 0 reaches here).
    #[test]
    fn a_unit_less_finish_applies_nothing() {
        let mut host = Fake::capture(vec![p(1.5, 1.5)], (0.0, 0.0));
        finish_path(&mut host, 9, 0);
        assert_eq!(host.unit_ops, 0);
        assert_eq!(host.dropped, 0);
        assert!(host.records.is_empty());
    }
}
