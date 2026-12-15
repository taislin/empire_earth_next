//! TEST ONLY (docs/RUST_PLAN.md R5b.1, tools/sim_capture.py): the path manager's record PMRQ (was
//! `EEPathRequestCapture` of EEPathManager.cpp; AI Thread cluster round 6), one per outermost call of its entry
//! points (the units', the AI's, the storm's, the physics tick's): a u32 kind, the inputs, the result, then the
//! queued searches after the call (per search: the queue, unit, goal tile, passes, request id, the machine's type,
//! revs, steps, found, step and rev limits) and every unit and request whose search left the queues during the call
//! with what it got (a unit's waypoints, path-done flag, request count, bounded tiles, goals; a request's path,
//! length and done flag). An Update that leaves nothing and finds nothing queued writes no record.
//!
//! The record reads only the manager's queues and the objects, so it is the same over any implementation of them.
//! Each caller keeps its own scope. Manager calls open theirs in `pm::call`. The two bounded
//! searches open theirs through `bounded`. Only the outermost records.

use crate::app::capture::Recording;
use crate::astar::world_view::read_world;
use std::sync::{atomic::Ordering, Arc};

use crate::app::capture_record::Record;
use crate::astar::pm::*;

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

/// Only the outer manager operation owns a record. Nested callbacks
/// receive no record, even when the queues become temporarily available.
struct ActivePath(Arc<Recording>);

impl Drop for ActivePath {
    fn drop(&mut self) {
        self.0.path_query.store(false, Ordering::Release);
    }
}

pub(crate) struct Scope {
    active: Option<ActivePath>,
    kind: u32,
    rec: Record,
    before: Vec<Entry>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        for e in &self.before {
            if e.request != 0 {
                request::dereference(e.request);
            }
        }
    }
}

use crate::astar::request;
fn entries(m: &PathManager) -> Vec<Entry> {
    let mut out = Vec::new();
    for q in m.queued() {
        let mut w = [0i32; 12];
        w[0] = q.queue as i32;
        w[1] = q.unit as i32;
        w[2] = q.x;
        w[3] = q.y;
        w[4] = q.passes;
        w[5] = if q.request != 0 { request::record(q.request).r.id } else { -1 };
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
    let unit = if id == u32::MAX { 0 } else { host.resolve_unit(id) };
    rec.u32(if unit != 0 { id } else { u32::MAX });
    if unit == 0 {
        return;
    }
    let points = host.waypoints(unit);
    rec.u32(points.len() as u32);
    for p in &points {
        rec.f32(p.x);
        rec.f32(p.y);
        rec.f32(p.z);
    }
    let Some(facts) = read_world(|w| super::pm_apply::capture_facts_in(w, unit)) else {
        return;
    };
    rec.u32(u32::from(facts.done));
    rec.i32(facts.requests);
    rec.u32(facts.bounded);
    rec.u32(facts.queued);
    rec.i32(facts.kind);
    let (x, y) = facts.xy;
    rec.f32(x);
    rec.f32(y);
}

/// `Request(request)`: its id, path, length and done flag (-1 alone for none).
fn write_request(rec: &mut Record, request: u64) {
    if request == 0 {
        rec.i32(-1);
        return;
    }
    let r = request::record(request);
    rec.i32(r.r.id);
    rec.u32(r.path.len() as u32);
    for t in &r.path {
        rec.i32(t[0]);
        rec.i32(t[1]);
    }
    rec.i32(r.r.length);
    rec.u32(u32::from(r.r.done));
}

fn open(m: &PathManager, recording: &Arc<Recording>, kind: u32) -> Option<Scope> {
    if !recording.active() || recording.path_query.swap(true, Ordering::AcqRel) {
        return None;
    }
    let active = ActivePath(recording.clone());
    let mut rec = Record::for_recording(TAG, recording.clone());
    rec.u32(kind);
    let before = entries(m);
    for e in &before {
        if e.request != 0 {
            // Read after the call, whoever else let go of it.
            request::reference(e.request);
        }
    }
    Some(Scope { active: Some(active), kind, rec, before })
}

pub(super) fn open_update(m: &PathManager, host: &PathServices) -> Option<Scope> {
    open(m, &host.recording, KIND_UPDATE)
}

pub(super) fn close(mut s: Scope, m: &PathManager, host: &mut dyn PathHost) {
    // As with the old stack pop, callbacks resolving the results can
    // initiate a new outer operation.
    drop(s.active.take());
    let after = entries(m);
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
                write_request(&mut s.rec, e.request);
            }
        }
        s.rec.commit();
    }
}

/// Begin the outer call's record before yielding to its implementation.
pub(crate) fn open_call(m: &PathManager, host: &mut PathServices, c: &PathCall) -> Option<Scope> {
    use PathCall as C;
    let kind = match c {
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
        _ => return None,
    };
    let mut scope = open(m, &host.recording, kind)?;
    let tile = |r: &mut Record, t: (i32, i32)| {
        r.i32(t.0);
        r.i32(t.1);
    };
    let rec = &mut scope.rec;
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
        C::CancelAutoPathRequest { request } | C::CompleteAutoPath { request } => write_request(rec, request),
        C::CompletePath { unit } => {
            let id = unit_id(unit);
            rec.u32(id);
            write_unit(rec, host, id);
        }
        C::HasAutoPath { unit } | C::IsPathDone { unit } | C::PathGoal { unit } => rec.u32(unit_id(unit)),
        C::RequestPath { player, from, to, flags, kind, revs, modifier, unlimited } => {
            rec.u32(player as u32);
            tile(rec, from);
            tile(rec, to);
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
            tile(rec, from);
            tile(rec, to);
            rec.u32(u32::from(unlimited));
            rec.i32(revs as i32);
            rec.u32(u32::from(graph));
            rec.u32(u32::from(modifier != 0));
            rec.u32(u32::from(arg8));
            write_unit(rec, host, id);
        }
        _ => {}
    }
    Some(scope)
}

pub(crate) fn close_call(mut scope: Scope, m: &PathManager, host: &mut dyn PathHost, c: &PathCall, reply: &PathReply) {
    let r = &mut scope.rec;
    match (c, *reply) {
        (PathCall::HasAutoPath { .. } | PathCall::IsPathDone { .. }, PathReply::Flag(f)) => r.u32(u32::from(f)),
        (PathCall::PathGoal { .. }, PathReply::Goal(goal)) => {
            let (x, y) = goal.unwrap_or((0, 0));
            r.u32(u32::from(goal.is_none()));
            r.i32(x);
            r.i32(y);
        }
        (PathCall::RequestPath { .. }, PathReply::Request(request)) => write_request(r, request),
        _ => {}
    }
    close(scope, m, host);
}

/// Keep the scope local while the manager remains available to callbacks.
#[cfg(not(test))]
pub(super) fn bounded<R>(
    host: &mut PathServices,
    kind: u32,
    search: impl FnOnce(&mut dyn PathHost, Option<&mut Record>) -> R,
) -> R {
    if !host.recording.active() {
        return search(host, None);
    }
    let Some(mut scope) = with_manager(|m, _| open(m, &host.recording, kind)).flatten() else {
        return search(host, None);
    };
    let result = search(host, Some(&mut scope.rec));
    with_manager(|m, host| close(scope, m, host));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn manager_callbacks_are_suppressed_only_for_their_own_recording() {
        use crate::app::capture::{
            record_bytes,
            tests::{recorded, recorded_as},
        };
        let m = PathManager::default();
        let mut inner = Vec::new();
        let bytes = recorded(|owner| {
            let mut services = PathServices { recording: owner.clone(), closest_tile: |_, _| unreachable!() };
            assert!(open_call(&m, &mut services, &PathCall::Clear).is_none());
            let scope = open_call(&m, &mut services, &PathCall::Reset).unwrap();
            assert!(open_call(&m, &mut services, &PathCall::Reset).is_none());
            inner = recorded_as("path", |other| {
                let mut nested = PathServices { recording: other.clone(), closest_tile: |_, _| unreachable!() };
                let own = open_call(&m, &mut nested, &PathCall::Reset).unwrap();
                close_call(own, &m, &mut nested, &PathCall::Reset, &PathReply::Done);
            });
            assert!(open(&m, owner, KIND_UPDATE).is_none());
            close_call(scope, &m, &mut services, &PathCall::Reset, &PathReply::Done);
            drop(open(&m, owner, 3).unwrap());
            assert!(open(&m, owner, 4).is_some());
        });
        let payload = [KIND_RESET, 0x2d2d_2d2d, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
        assert_eq!(bytes, record_bytes(TAG, &payload));
        assert_eq!(inner, bytes);
    }
}
