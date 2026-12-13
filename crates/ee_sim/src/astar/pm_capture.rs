//! TEST ONLY (docs/RUST_PLAN.md R5b.1, tools/sim_capture.py): the path manager's record PMRQ (was
//! `EEPathRequestCapture` of EEPathManager.cpp; AI Thread cluster round 6), one per outermost call of its entry
//! points (the units', the AI's, the storm's, the physics tick's): a u32 kind, the inputs, the result, then the
//! queued searches after the call (per search: the queue, unit, goal tile, passes, request id, the machine's type,
//! revs, steps, found, step and rev limits) and every unit and request whose search left the queues during the call
//! with what it got (a unit's waypoints, path-done flag, request count, bounded tiles, goals; a request's path,
//! length and done flag). An Update that leaves nothing and finds nothing queued writes no record.
//!
//! The record reads only the manager's queues and the objects, so it is the same over any implementation of them.
//! Each simulation world keeps a stack of scopes. Manager calls open theirs in `pm::call`. The two bounded
//! searches open theirs through `capture_open` and `capture_close`. Only the outermost records.

use crate::astar::world_view::{read_world, write_world};

use crate::app::capture_record::Record;
use crate::astar::pm::*;
use crate::astar::pm_bounded::EE_PATH_UNIT_WAYPOINT_POINTS;
use crate::world::WorldRead;

/// "PMRQ"
const TAG: u32 = 0x5152_4d50;
/// The entry points' kinds.
const KIND_PATH: u32 = 1;
const KIND_UNIT_PATH: u32 = 2;
const KIND_COMPLETE_PATH: u32 = 5;
const KIND_COMPLETE_AUTO_PATH: u32 = 6;
const KIND_CANCEL_PATHS: u32 = 7;
const KIND_CANCEL_REQUEST: u32 = 8;
const KIND_UPDATE: u32 = 9;
const KIND_PENDING: u32 = 10;
const KIND_REGION_UPDATES: u32 = 11;
const KIND_IS_PATH_DONE: u32 = 12;
const KIND_HAS_AUTO_PATH: u32 = 13;
const KIND_GET_PATH_GOAL: u32 = 14;
const KIND_RESET: u32 = 15;

/// A unit's goals as the record reads them (the C++ host's `EE_PATH_UNIT_CAPTURE`): the first queue's length into
/// the answer; `i0` whether the goal is a location goal, `i1`, `i2` its location's x and y (f32 bits).
pub const EE_PATH_UNIT_CAPTURE: i32 = 70;

/// A queued search as the record writes it.
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    words: [i32; 12],
    request: u64,
}

impl Entry {
    /// `operator==`: the queue, unit, tile and request.
    fn same(&self, o: &Entry) -> bool {
        self.words[..4] == o.words[..4] && self.request == o.request
    }
}

/// One open scope.
#[derive(Debug)]
pub(crate) struct Scope {
    on: bool,
    kind: u32,
    rec: Record,
    before: Vec<Entry>,
}

fn token() -> WorldRead {
    // SAFETY: the manager's calls run on the thread that holds the world
    crate::astar::world_view::token()
}

fn with_top(f: impl FnOnce(&mut Record)) {
    write_world(|world| {
        if let Some(top) = world.path_scopes.last_mut() {
            if top.on {
                f(&mut top.rec);
            }
        }
    });
}

fn top_on() -> bool {
    read_world(|world| world.path_scopes.last().is_some_and(|t| t.on))
}

fn request_record(host: &mut dyn PathHost, request: u64) -> RequestRecord {
    let mut io = EePathIo::default();
    io.h[0] = request;
    host.call(EE_PATH_REQUEST_SAVE, &mut io);
    match io.payload {
        crate::astar::pm::PathPayload::RequestRecord(r) => *r,
        _ => RequestRecord::default(),
    }
}

fn entries(m: &PathManager, host: &mut dyn PathHost) -> Vec<Entry> {
    let mut out = Vec::new();
    for q in m.queued() {
        let mut w = [0i32; 12];
        w[0] = q.queue as i32;
        w[1] = q.unit as i32;
        w[2] = q.x;
        w[3] = q.y;
        w[4] = q.passes;
        w[5] = if q.request != 0 { request_record(host, q.request).r.id } else { -1 };
        if q.queue == 0 && q.machine != 0 {
            let i = crate::astar::path_search::path_search_info(q.machine, false);
            w[6..12].copy_from_slice(&[i.machine_type, i.revs, i.steps, i32::from(i.found), i.max_revs, i.rev_limit]);
        } else if q.queue == 1 && q.machine != 0 {
            let i = crate::astar::graph_search::graph_search_info(q.machine);
            w[6..12].copy_from_slice(&[i.machine_type, i.revs, i.steps, i32::from(i.found), i.max_revs, i.rev_limit]);
        }
        out.push(Entry { words: w, request: q.request });
    }
    out
}

/// `EEPathCaptureUnitID`: the unit's `mUnitID`, all ones for none.
fn unit_id(unit: u64) -> u32 {
    crate::astar::world_view::read_unit(unit, |u| u.rts.mUnitID).unwrap_or(u32::MAX)
}

/// `Unit(id)`: the unit's path state as it is now.
fn write_unit(rec: &mut Record, host: &mut dyn PathHost, id: u32) {
    let unit = if id == u32::MAX {
        0
    } else {
        let mut io = EePathIo::default();
        io.i[0] = i64::from(id);
        host.call(EE_PATH_UNIT_RESOLVE, &mut io) as u64
    };
    rec.u32(if unit != 0 { id } else { u32::MAX });
    if unit == 0 {
        return;
    }
    let mut io = EePathIo::default();
    io.h[0] = unit;
    host.call(EE_PATH_UNIT_WAYPOINT_POINTS, &mut io);
    let points = match io.payload {
        crate::astar::pm::PathPayload::Points(pts) => pts,
        _ => Vec::new(),
    };
    rec.u32(points.len() as u32);
    for p in &points {
        rec.f32(p.x);
        rec.f32(p.y);
        rec.f32(p.z);
    }
    let t = token();
    let Some(u) = crate::astar::world_view::unit_view(&t, unit) else { return };
    let c = u.complex_fields();
    rec.u32(u32::from(c.mIsPathDone));
    rec.i32(c.mNumPathRequests);
    rec.u32(u.bounded_path_tiles().len() as u32);
    let mut g = EePathIo::default();
    g.h[0] = unit;
    let goals = host.call(EE_PATH_UNIT_CAPTURE, &mut g);
    rec.u32(goals as u32);
    rec.i32(u.goal().map_or(-1, |(kind, _)| i32::from(kind)));
    let (x, y) = if g.i[0] != 0 { (f32::from_bits(g.i[1] as u32), f32::from_bits(g.i[2] as u32)) } else { (0.0, 0.0) };
    rec.f32(x);
    rec.f32(y);
}

/// `Request(request)`: its id, path, length and done flag (-1 alone for none).
fn write_request(rec: &mut Record, host: &mut dyn PathHost, request: u64) {
    if request == 0 {
        rec.i32(-1);
        return;
    }
    let r = request_record(host, request);
    rec.i32(r.r.id);
    rec.u32(r.path.len() as u32);
    for t in &r.path {
        rec.i32(t[0]);
        rec.i32(t[1]);
    }
    rec.i32(r.r.length);
    rec.u32(u32::from(r.r.done));
}

fn open(m: &PathManager, host: &mut dyn PathHost, kind: u32) -> bool {
    let record = read_world(|world| {
        (world.path_scopes.is_empty() && world.recording.active())
            .then(|| Record::for_recording(TAG, world.recording.clone()))
    });
    let on = record.is_some();
    let mut scope = Scope { on, kind, rec: record.unwrap_or_default(), before: Vec::new() };
    if on {
        scope.rec.u32(kind);
        scope.before = entries(m, host);
        for e in &scope.before {
            if e.request != 0 {
                // read after the call, whoever else let go of it
                let mut io = EePathIo::default();
                io.h[0] = e.request;
                host.call(EE_PATH_REQUEST_REFERENCE, &mut io);
            }
        }
    }
    write_world(|world| world.path_scopes.push(scope));
    on
}

fn close(m: &PathManager, host: &mut dyn PathHost) {
    let Some(mut s) = write_world(|world| world.path_scopes.pop()) else { return };
    if !s.on {
        return;
    }
    let after = entries(m, host);
    let left: Vec<Entry> = s.before.iter().filter(|b| !after.iter().any(|a| a.same(b))).copied().collect();
    if s.kind != KIND_UPDATE || !s.before.is_empty() || !after.is_empty() {
        s.rec.u32(0x2d2d_2d2d);
        s.rec.u32(after.len() as u32);
        for e in &after {
            for w in e.words {
                s.rec.i32(w);
            }
        }
        s.rec.u32(left.len() as u32);
        for e in &left {
            for w in e.words {
                s.rec.i32(w);
            }
            write_unit(&mut s.rec, host, e.words[1] as u32);
            if e.request != 0 {
                write_request(&mut s.rec, host, e.request);
            }
        }
        s.rec.commit();
    }
    for e in &s.before {
        if e.request != 0 {
            let mut io = EePathIo::default();
            io.h[0] = e.request;
            host.call(EE_PATH_REQUEST_DEREFERENCE, &mut io);
        }
    }
}

/// The scope of the manager's call `c` with its inputs; false (no scope opened, none to close) for a call the
/// record does not cover.
pub(crate) fn open_call(m: &PathManager, host: &mut dyn PathHost, c: &PathCall) -> bool {
    use PathCall as C;
    if !crate::app::capture_record::active() {
        return false;
    }
    let kind = match c {
        C::Update => KIND_UPDATE,
        C::Reset => KIND_RESET,
        C::RequestPendingPaths => KIND_PENDING,
        C::SetRegionUpdates { .. } => KIND_REGION_UPDATES,
        C::CancelPaths { .. } => KIND_CANCEL_PATHS,
        C::CancelAutoPathRequest { .. } => KIND_CANCEL_REQUEST,
        C::CompletePath { .. } => KIND_COMPLETE_PATH,
        C::CompleteAutoPath { .. } => KIND_COMPLETE_AUTO_PATH,
        C::HasAutoPath { .. } => KIND_HAS_AUTO_PATH,
        C::IsPathDone { .. } => KIND_IS_PATH_DONE,
        C::PathGoal { .. } => KIND_GET_PATH_GOAL,
        C::RequestPath { .. } => KIND_PATH,
        C::RequestUnitPath { .. } => KIND_UNIT_PATH,
        _ => return false,
    };
    if !open(m, host, kind) {
        return true;
    }
    let tile = |r: &mut Record, t: (i32, i32)| {
        r.i32(t.0);
        r.i32(t.1);
    };
    let mut rec = write_world(|world| std::mem::take(&mut world.path_scopes.last_mut().expect("open").rec));
    match *c {
        C::RequestPendingPaths => {
            rec.u32(m.pending.len() as u32);
            for p in &m.pending {
                rec.u32(p.unit);
                rec.i32(p.x);
                rec.i32(p.y);
            }
        }
        C::SetRegionUpdates { on, now } => {
            rec.u32(u32::from(on));
            rec.u32(u32::from(now));
            rec.u32(u32::from(m.updating_regions));
            rec.u32(m.next_region_time);
        }
        C::CancelPaths { unit, auto_paths } => {
            rec.u32(unit_id(unit));
            rec.u32(u32::from(auto_paths));
        }
        C::CancelAutoPathRequest { request } | C::CompleteAutoPath { request } => {
            write_request(&mut rec, host, request)
        }
        C::CompletePath { unit } => {
            let id = unit_id(unit);
            rec.u32(id);
            write_unit(&mut rec, host, id);
        }
        C::HasAutoPath { unit } | C::IsPathDone { unit } | C::PathGoal { unit } => rec.u32(unit_id(unit)),
        C::RequestPath { player, from, to, flags, kind, revs, modifier, unlimited } => {
            rec.u32(player as u32);
            tile(&mut rec, from);
            tile(&mut rec, to);
            rec.i32(i64::from(flags.player) as i32);
            for b in flags.flags {
                rec.u32(u32::from(b));
            }
            rec.i32(kind as i32);
            rec.i32(revs as i32);
            rec.u32(u32::from(modifier != 0));
            rec.u32(u32::from(unlimited));
        }
        C::RequestUnitPath { unit, from, to, unlimited, revs, graph, modifier, arg8 } => {
            let id = unit_id(unit);
            rec.u32(id);
            tile(&mut rec, from);
            tile(&mut rec, to);
            rec.u32(u32::from(unlimited));
            rec.i32(revs as i32);
            rec.u32(u32::from(graph));
            rec.u32(u32::from(modifier != 0));
            rec.u32(u32::from(arg8));
            write_unit(&mut rec, host, id);
        }
        _ => {}
    }
    write_world(|world| world.path_scopes.last_mut().expect("open").rec = rec);
    true
}

/// The end of the scope `open_call` opened: the call's results, then the queues.
pub(crate) fn close_call(m: &PathManager, host: &mut dyn PathHost, c: &PathCall, reply: &PathReply) {
    match (c, *reply) {
        (PathCall::HasAutoPath { .. } | PathCall::IsPathDone { .. }, PathReply::Flag(f)) => {
            with_top(|r| r.u32(u32::from(f)))
        }
        (PathCall::PathGoal { .. }, PathReply::Goal(goal)) => with_top(|r| {
            let (x, y) = goal.unwrap_or((0, 0));
            r.u32(u32::from(goal.is_none()));
            r.i32(x);
            r.i32(y);
        }),
        (PathCall::RequestPath { .. }, PathReply::Request(request)) if top_on() => {
            let mut rec = write_world(|world| std::mem::take(&mut world.path_scopes.last_mut().expect("open").rec));
            write_request(&mut rec, host, request);
            write_world(|world| world.path_scopes.last_mut().expect("open").rec = rec);
        }
        _ => {}
    }
    close(m, host);
}

/// Opens the record of a search the callers make (`kind`: 3 `FindPath`, 4 `FindBoundedPath`); whether it
/// records.
pub fn capture_open(kind: u32) -> bool {
    crate::app::capture_record::active() && with_manager(|m, host| open(m, host, kind)).unwrap_or(false)
}

/// The open record's next word (a u32, i32 or f32's bits).
pub fn capture_word(bits: u32) {
    with_top(|r| r.u32(bits));
}

/// Closes the record `capture_open` opened.
pub fn capture_close() {
    if crate::app::capture_record::active() {
        with_manager(|m, host| close(m, host));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoHost;
    impl PathHost for NoHost {
        fn endpoints(&self, map: u64, tiles: [(i32, i32); 2]) -> crate::astar::pm::Endpoints {
            crate::astar::pm::Endpoints { map, tiles }
        }
        fn clock(&self) -> crate::astar::pm::PathClock {
            unreachable!()
        }
        fn world_unit(&self, _id: u32) -> u64 {
            unreachable!()
        }
        fn unit_stranded(&mut self, _unit: u64) {
            unreachable!()
        }
        fn call(&mut self, _op: i32, _io: &mut EePathIo) -> i64 {
            0
        }
    }

    #[test]
    fn entries_match_by_queue_unit_tile_and_request() {
        let a = Entry { words: [0, 7, 3, 4, 1, 9, 2, 5, 6, 1, 8, 8], request: 0x10 };
        let mut b = a;
        b.words[4..].copy_from_slice(&[9, 9, 9, 9, 9, 9, 9, 9]);
        assert!(a.same(&b), "the search's progress is not its identity");
        b.request = 0x20;
        assert!(!a.same(&b));
        let mut c = a;
        c.words[2] = 5;
        assert!(!a.same(&c));
    }

    #[test]
    fn a_scope_without_the_capture_records_nothing_and_nests() {
        let m = PathManager::default();
        let mut host = NoHost;
        assert!(!open(&m, &mut host, KIND_UPDATE));
        assert!(!open(&m, &mut host, KIND_RESET), "an inner scope is off");
        assert!(!top_on());
        capture_word(1);
        close(&m, &mut host);
        close(&m, &mut host);
        assert!(read_world(|world| world.path_scopes.is_empty()));
        assert!(!open_call(&m, &mut host, &PathCall::Clear), "Clear has no record");
        open(&m, &mut host, 3);
        assert!(!open_call(&m, &mut host, &PathCall::ApplyRunning), "the loaded game's put back opens none");
        assert_eq!(read_world(|world| world.path_scopes.len()), 1, "and leaves the C++ scope open");
        close(&m, &mut host);
    }
}
