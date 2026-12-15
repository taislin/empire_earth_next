//! The path requests (`EEAutoPathRequest`, a C++ class of EEPathManager.cpp until the paths lane's round 2): a
//! player's graph path request between two tiles with its walker flags, its found path (the sub sectors' tiles),
//! its summed length and whether it is done. A request is a Rust record behind the `EEAutoPathRequest*` handle the
//! C++ keeps (an opaque type: ee/EEAutoPathRequest.h), reference counted as the `UReferenceCounter` was (one
//! reference at creation, freed at the last `Dereference`).
//!
//! Also the owners waiting for a loaded request (`EEAwaitAutoPathRequest`: the saved game's graph searches give
//! their requests back at the loaded game's first tick) and the request's saved record (`EESaveAutoPathRequest`,
//! `EELoadAutoPathRequest`; save 0.277).

use std::collections::BTreeMap;

use crate::astar::pm::{EePathRequestRecord, RequestRecord};
use crate::astar::world_view::write_world;
use crate::ids::PathRequestId;

/// `EECPASGFlags`' layout (ee/EECPASGFlags.h): the player and the 17 walker flags.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePathAsgFlags {
    pub player: i32,
    pub flags: [bool; 17],
}

/// A request: its reference count and its fields (the saved record's) and path.
#[derive(Debug)]
pub struct PathRequest {
    refs: u32,
    pub r: EePathRequestRecord,
    pub path: Vec<[i32; 2]>,
}

/// A request's integer handle (the path manager's IO and the group and herd records carry requests as integers): its
/// [`PathRequestId`] packed by `to_raw`; 0 is none.
fn handle_of(id: PathRequestId) -> u64 {
    id.to_raw()
}

/// The request id of an integer handle, checked: `None` for 0 or a handle that never named a request.
fn id_of(h: u64) -> Option<PathRequestId> {
    PathRequestId::from_raw(h)
}

pub(crate) fn with_request<R>(h: u64, f: impl FnOnce(&mut PathRequest) -> R) -> Option<R> {
    access_request(h, |q| (f(q), false))
}

fn access_request<R>(h: u64, f: impl FnOnce(&mut PathRequest) -> (R, bool)) -> Option<R> {
    let id = id_of(h)?;
    write_world(|w| access_in(w, id, f))
}

fn access_in<R>(
    world: &mut crate::World,
    id: PathRequestId,
    f: impl FnOnce(&mut PathRequest) -> (R, bool),
) -> Option<R> {
    let (value, drop_it) = f(world.path_requests.get_mut(id)?);
    if drop_it {
        world.path_requests.remove(id);
    }
    Some(value)
}

pub(crate) fn add_ref(h: u64) {
    with_request(h, |q| q.refs = q.refs.wrapping_add(1));
}

pub(crate) fn release(h: u64) {
    access_request(h, drop_reference);
}

fn drop_reference(q: &mut PathRequest) -> ((), bool) {
    q.refs = q.refs.wrapping_sub(1);
    ((), q.refs == 0)
}

/// Release a request from the arena that owns the caller's route list.
/// Removing a path only drops its record and tiles. It cannot invoke callbacks.
pub(crate) fn release_in(world: &mut crate::World, h: u64) {
    if let Some(id) = id_of(h) {
        access_in(world, id, drop_reference);
    }
}

pub(crate) fn record_of(h: u64) -> RequestRecord {
    with_request(h, |q| RequestRecord { r: q.r, path: q.path.clone() }).expect("live path request handle")
}

/// `new EEAutoPathRequest(id, player, from, to, flags)`: not done, no path; the flags' player 0 (the copy
/// constructor's) -> its handle (one reference, the caller's).
pub fn new(id: i32, player: i32, from: [i32; 2], to: [i32; 2], flags: &[bool; 17]) -> u64 {
    let r = EePathRequestRecord { from, to, player, id, length: 0, done: false, flags_player: 0, flags: *flags };
    from_record(&RequestRecord { r, path: Vec::new() })
}

/// A loaded request from its saved record (every field) -> its handle (one reference, the caller's).
pub fn from_record(rr: &RequestRecord) -> u64 {
    let req = PathRequest { refs: 1, r: rr.r, path: rr.path.clone() };
    handle_of(write_world(|w| w.path_requests.insert(req)))
}

/// The request's saved record (`EERequestRecordOf`).
pub fn record(h: u64) -> RequestRecord {
    record_of(h)
}

/// `Reference()`.
pub fn reference(h: u64) {
    add_ref(h);
}

/// `Dereference()`: freed at the last reference.
pub fn dereference(h: u64) {
    release(h);
}

/// A found graph path's tiles, its summed length; done (`RequestUnitPaths`' request half).
pub fn set_path(h: u64, tiles: &[(i32, i32)], length: i32) {
    with_request(h, |q| {
        q.path.clear();
        q.path.extend(tiles.iter().map(|t| [t.0, t.1]));
        q.r.length = length;
        q.r.done = true;
    });
}

// ---- the owners waiting for their loaded requests

/// An owner's attach: the rebuilt request (one reference, the owner's) or 0 (it asks again).
pub type Attach = Box<dyn FnOnce(u64) + Send + Sync>;

#[derive(Default)]
pub(crate) struct Waits {
    awaited: BTreeMap<i64, Attach>,
    resolving: BTreeMap<i64, Attach>,
    queued: bool,
}

impl std::fmt::Debug for Waits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Waits")
            .field("awaited", &self.awaited.keys())
            .field("resolving", &self.resolving.keys())
            .field("queued", &self.queued)
            .finish()
    }
}

/// `EEAwaitAutoPathRequest(id, attach)`: the owner of the running request `id` of a saved graph search waits for it
/// until the loaded game's first tick (ids are unique: a second owner of one makes the first ask again).
pub fn await_request(id: i64, attach: Attach) {
    // Detach callbacks before invoking them, so they can access the simulation again.
    let old = write_world(|w| w.path_waits.awaited.remove(&id));
    if let Some(old) = old {
        old(0);
    }
    queue_resolve(Some((id, attach)));
}

/// The graph searches' resolve queued for the loaded game's first tick, after every owner's own fix-up (once).
pub(super) fn queue_resolve(owner: Option<(i64, Attach)>) {
    // Publish the new owner and mark the queue in one write. A displaced owner's
    // callback can register another request, so drop any replacement outside the borrow.
    let (fixups, replaced) = write_world(|world| {
        let waits = &mut world.path_waits;
        let replaced = owner.and_then(|(id, attach)| waits.awaited.insert(id, attach));
        let first = !std::mem::replace(&mut waits.queued, true);
        (first.then(|| world.shared.fixups.clone()), replaced)
    });
    drop(replaced);
    if let Some(fixups) = fixups {
        fixups.after_load(crate::world::game_hooks::LoadPhase::Resolve, Box::new(ee_path_resolve_graph_searches));
    }
}

/// Transfer this load's waiting owners before invoking any callbacks. Owners
/// registered during resolution wait for a subsequent pass.
pub(super) fn begin_resolve() {
    write_world(|world| {
        let w = &mut world.path_waits;
        w.resolving = std::mem::take(&mut w.awaited);
    });
}

pub(super) fn is_awaited(id: i32) -> bool {
    crate::astar::world_view::read_world(|w| w.path_waits.resolving.contains_key(&i64::from(id)))
}

/// Transfer the loaded request's reference after releasing the world.
pub(super) fn attach_request(id: i32, request: u64) {
    if let Some(attach) = write_world(|w| w.path_waits.resolving.remove(&i64::from(id))) {
        attach(request);
    }
}

pub(super) fn finish_resolve() {
    let rest = write_world(|w| std::mem::take(&mut w.path_waits.resolving));
    for (_, attach) in rest {
        attach(0);
    }
}

#[cfg(test)]
pub(super) fn references(h: u64) -> Option<u32> {
    with_request(h, |q| q.refs)
}

/// Attach graph searches after the owners have restored their saved requests.
fn ee_path_resolve_graph_searches() {
    write_world(|w| w.path_waits.queued = false);
    crate::astar::pm::call(crate::astar::pm::PathCall::ResolveGraphs);
}

// ---- the request's readers

/// `mIsDone` (false for a request that is gone).
pub fn is_done(h: u64) -> bool {
    with_request(h, |q| q.r.done).unwrap_or(false)
}

/// The request's finished path tiles (`mPath`).
pub fn path_tiles(h: u64) -> Vec<[i32; 2]> {
    with_request(h, |q| q.path.clone()).unwrap_or_default()
}

// ---- the game's manager's calls for a request (pm.rs `call`)

/// `gPathManager.RequestPath(player, from, to, flags, kind, revs, modifier, unlimited)` -> the request (one
/// reference, the caller's).
#[allow(clippy::too_many_arguments)]
pub fn request_path(
    player: i64,
    from: (i64, i64),
    to: (i64, i64),
    flags: &EePathAsgFlags,
    kind: i64,
    revs: i64,
    modifier: u64,
    unlimited: bool,
) -> u64 {
    crate::astar::pm::call(crate::astar::pm::PathCall::RequestPath {
        player,
        from: (from.0 as i32, from.1 as i32),
        to: (to.0 as i32, to.1 as i32),
        flags: *flags,
        kind,
        revs,
        modifier,
        unlimited,
    })
    .request()
}

/// `gPathManager.CancelAutoPathRequest(request)`.
pub fn cancel(h: u64) {
    crate::astar::pm::call(crate::astar::pm::PathCall::CancelAutoPathRequest { request: h });
}

/// `gPathManager.CancelAutoPathRequest(request)` then `request->Dereference()`.
pub fn cancel_and_release(h: u64) {
    cancel(h);
    release(h);
}

/// The goal host's reach test (EEUGRust.cpp's `PATH_REACHABLE`): unit `unit`'s player's request from `from` to `to`
/// with the unit class's terrain flags (`RequestPath(player, from, to, flags, 1, 10, NULL, 1)`); whether its path's
/// last tile is in `to`'s sub sector, or in a neighbour whose links to it are blocked for the flags. The request is
/// released (not cancelled), as the C++ did.
#[cfg(not(test))]
pub fn path_reachable(unit: u64, from: (i32, i32), to: (i32, i32)) -> bool {
    use crate::astar::pm_host::sub_sector_at;
    let (class, player) = crate::astar::world_view::read_world(|world| {
        let u = crate::world::UnitView::from_world_handle(world, unit).expect("a live unit");
        (u.class_in(world).map_or(0, |c| c.handle()), u.player_in(world).map_or(0, |p| i64::from(p.id())))
    });
    let flags = EePathAsgFlags { player: 0, flags: crate::units::gather_spot::class_terrain_flags(class, unit) };
    let to64 = (i64::from(to.0), i64::from(to.1));
    let path = request_path(player, (i64::from(from.0), i64::from(from.1)), to64, &flags, 1, 10, 0, true);
    let mut reachable = false;
    if let Some(last) = with_request(path, |q| q.path.last().copied()).flatten() {
        let record = crate::astar::world_view::cm();
        let first = sub_sector_at(record, i64::from(last[0]), i64::from(last[1]));
        let second = sub_sector_at(record, to64.0, to64.1);
        reachable = first == second;
        let neighbor = first != 0
            && second != 0
            && crate::astar::objects::with_sub(first, |s, _| s.lists.neighbors.contains(&second)).unwrap_or(false);
        if !reachable && neighbor {
            reachable = crate::astar::modifier_obj::sub_sector_links_blocked(first, second, &flags.flags);
        }
    }
    release(path);
    reachable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_request_is_not_done_and_its_flags_player_is_zero() {
        let mut f = [false; 17];
        f[3] = true;
        let h = new(7, 2, [1, 2], [3, 4], &f);
        let rr = record_of(h);
        assert_eq!(rr.r.id, 7);
        assert_eq!(rr.r.player, 2);
        assert_eq!(rr.r.from, [1, 2]);
        assert_eq!(rr.r.to, [3, 4]);
        assert_eq!(rr.r.flags_player, 0);
        assert!(rr.r.flags[3] && !rr.r.flags[2]);
        assert!(!rr.r.done && rr.path.is_empty() && rr.r.length == 0);
        release(h);
    }

    #[test]
    fn releasing_player_routes_rejects_removed_requests_and_retains_shared_paths() {
        let shared = new(1, 1, [0, 0], [1, 1], &[true; 17]);
        let unique = new(2, 1, [0, 0], [1, 1], &[true; 17]);
        add_ref(shared);
        write_world(|world| {
            release_in(world, unique);
            release_in(world, unique);
            release_in(world, 0);
            release_in(world, shared);
        });
        assert_eq!(references(shared), Some(1));
        assert_eq!(references(unique), None);
        release(shared);
    }

    #[test]
    fn the_path_set_marks_it_done_and_the_tiles_read_back() {
        let h = new(1, 1, [0, 0], [9, 9], &[true; 17]);
        add_ref(h);
        set_path(h, &[(1, 1), (5, 6), (9, 9)], 42);
        assert!(is_done(h));
        assert_eq!(path_tiles(h), vec![[1, 1], [5, 6], [9, 9]]);
        assert_eq!(record_of(h).r.length, 42);
        release(h);
        // still one reference
        assert_eq!(with_request(h, |q| q.refs), Some(1));
        release(h);
    }

    #[test]
    fn a_loaded_request_keeps_every_field() {
        let rr = RequestRecord {
            r: EePathRequestRecord {
                from: [1, 2],
                to: [3, 4],
                player: 5,
                id: 6,
                length: 7,
                done: true,
                flags_player: 8,
                flags: [true; 17],
            },
            path: vec![[1, 2], [3, 4]],
        };
        let h = from_record(&rr);
        assert_eq!(record_of(h), rr);
        release(h);
    }

    #[test]
    fn queued_resolution_is_local_to_each_world() {
        let mut first = crate::World::new();
        first.path_waits.queued = true;
        first.path_waits.awaited.insert(7, Box::new(|_| {}));
        let second = crate::World::new();
        assert!(!second.path_waits.queued);
        assert!(second.path_waits.awaited.is_empty());
        assert!(first.path_waits.awaited.contains_key(&7));
    }

    #[test]
    fn the_waits_resolve_in_id_order_and_a_second_owner_replaces_the_first() {
        use std::sync::{Arc, Mutex};
        let got: Arc<Mutex<Vec<(i64, u64)>>> = Arc::default();
        let mk = |tag: i64| -> Attach {
            let g = got.clone();
            Box::new(move |r| {
                // A real owner re-enters the world to attach its request.
                crate::astar::world_view::read_world(|world| {
                    assert!(!world.path_waits.resolving.contains_key(&30));
                });
                g.lock().unwrap().push((tag, r));
            })
        };
        await_request(30, mk(1));
        await_request(10, mk(2));
        await_request(30, mk(3));
        assert_eq!(*got.lock().unwrap(), vec![(1, 0)]);
        begin_resolve();
        assert!(is_awaited(30));
        assert!(!is_awaited(20));
        attach_request(30, 0x55);
        finish_resolve();
        assert_eq!(*got.lock().unwrap(), vec![(1, 0), (3, 0x55), (2, 0)]);
        // the queue was taken once; the resolve clears it
        write_world(|w| {
            assert!(w.path_waits.queued);
            w.path_waits.queued = false;
        });
    }
}
