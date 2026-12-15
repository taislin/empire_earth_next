//! The path manager over a fake host: the queues, the pools, the budgets, the cancels, the saved game's layouts.

use super::*;
use crate::astar::world_view::write_world;
use std::collections::HashMap;

/// A machine of the fake host: it runs `runs` more times before it is done, `steps` per run.
#[derive(Clone, Debug, Default)]
struct FakeMachine {
    #[allow(dead_code)]
    graph: bool,
    runs: i64,
    steps: i64,
    rev_limit: i64,
    max_revs: i64,
    kind: i64,
    found: bool,
    deleted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    TileRun,
    GraphRun,
    TileRelease,
    GraphRelease,
    ApplyGraph,
}
/// The fake world: units by id (pointer = id + 0x1000), machines by handle (>= 0x100), the calls in order.
#[derive(Default)]
pub(in crate::astar) struct Fake {
    short_runs: usize,
    snaps: usize,
    pending: Vec<u64>,
    capture: bool,
    pub(in crate::astar) records: Vec<Vec<u8>>,
    pub(in crate::astar) location: (f32, f32),
    pub(in crate::astar) dropped: u32,
    pub(in crate::astar) unit_ops: u32,

    machines: HashMap<u64, FakeMachine>,
    next: u64,
    log: Vec<Event>,
    calls: usize,
    refs: HashMap<u64, i64>,
    runs_per_search: i64,
    steps: i64,
    time: i64,
    waypoints: Vec<EePathPoint>,
    short_done: bool,
    cancel_on: Option<(Event, u64)>,
}

const UNIT: u64 = 0x1000;

use crate::astar::{
    continent_grid::EePoint,
    path_splice::{EePathBounds, EePathPoint},
};
type Tile = (i32, i32);
impl Fake {
    pub(in crate::astar) fn capture(waypoints: Vec<EePathPoint>, location: (f32, f32)) -> Self {
        Self { capture: true, waypoints, location, ..Default::default() }
    }

    fn new(runs: i64, steps: i64) -> Fake {
        Fake { next: 0x100, runs_per_search: runs, steps, ..Fake::default() }
    }
    fn machine(&mut self, graph: bool) -> u64 {
        self.next += 1;
        let m =
            FakeMachine { graph, runs: self.runs_per_search, steps: self.steps, rev_limit: -1, ..Default::default() };
        self.machines.insert(self.next, m);
        self.next
    }
    fn count(&self, event: Event) -> usize {
        self.log.iter().filter(|&&e| e == event).count()
    }
    fn note(&mut self, event: Event) {
        self.log.push(event);
        if self.cancel_on.is_some_and(|(trigger, _)| trigger == event) {
            let (_, unit) = self.cancel_on.take().unwrap();
            with_manager(|manager, _| manager.cancel_paths(self, unit, true)).unwrap();
        }
    }
    fn run(&mut self, h: u64, event: Event) -> bool {
        self.note(event);
        let m = self.machines.get_mut(&h).unwrap();
        m.runs -= 1;
        m.found = m.runs > 0;
        m.found
    }
    fn reset(&mut self, h: u64) {
        let m = self.machines.get_mut(&h).unwrap();
        m.found = false;
        m.runs = self.runs_per_search;
    }
    fn progress(&self, h: u64) -> (i64, bool) {
        let m = &self.machines[&h];
        (m.steps, m.found)
    }
}
impl PathHost for Fake {
    fn endpoints(&self, map: u64, tiles: [(i32, i32); 2]) -> Endpoints {
        Endpoints { map: if map == 0 { 0x77 } else { map }, tiles }
    }
    fn clock(&self) -> PathClock {
        PathClock { time: self.time as u32, ..Default::default() }
    }
    fn world_unit(&self, id: u32) -> u64 {
        unit(u64::from(id))
    }
    fn unit_stranded(&mut self, _unit: u64) {}
}
fn unit(id: u64) -> u64 {
    UNIT + id
}

/// A unit's tile search: queued while it runs, the step budget and the growing step limit, finished and its machine
/// kept as a spare, the unit's reference given back.
#[test]
fn tile_search_runs_until_done() {
    // 32 steps a run: one run per update (a lone search under the budget runs again in the same update)
    let mut host = Fake::new(3, 32);
    let mut m = PathManager::default();
    m.request_unit_path(&mut host, unit(7), (1, 2), (5, 6), false, -1, false, 0, false);
    assert_eq!(m.paths.len(), 1);
    let n = m.paths[0];
    assert_eq!(m.node(n).tile, (5, 6));
    assert_eq!(m.node(n).passes, 1);
    assert_eq!(m.node(n).unit, 7);
    assert_eq!(host.refs[&unit(7)], 1);
    // the history counts the request at its unclamped goal; the short search ran first
    assert_eq!(m.record.history.len(), 1);
    assert_eq!(host.short_runs, 1);
    assert!(!m.is_path_done(&mut host, unit(7)));
    assert_eq!(m.path_goal(&mut host, unit(7)), Some((5, 6)));
    m.update(&mut host, &crate::astar::cm_passes::Fixture);
    // the second run is still running: the step limit grew from 0xf to 0x10, back in the queue
    let mach = m.node(m.paths[0]).path_machine;
    assert_eq!(host.machines[&mach].rev_limit, 0x10);
    m.update(&mut host, &crate::astar::cm_passes::Fixture);
    assert!(m.paths.is_empty());
    // the short search's result and the tile search's: each snaps the unit's last waypoint
    assert_eq!(host.snaps, 2);
    assert_eq!(host.refs[&unit(7)], 0);
    assert_eq!(m.spare_paths.len(), 1);
    assert!(m.is_path_done(&mut host, unit(7)));
    // the spare machine is the next search's
    m.request_unit_path(&mut host, unit(8), (1, 2), (3, 3), false, -1, false, 0, false);
    assert_eq!(m.node(m.paths[0]).path_machine, mach);
}

/// The budget: searches run in turn until 32 steps are spent.
#[test]
fn update_spends_32_steps() {
    let mut host = Fake::new(100, 10);
    let mut m = PathManager::default();
    for id in 1..=5 {
        m.request_unit_path(&mut host, unit(id), (0, 0), (id as i32, 0), false, -1, false, 0, false);
    }
    let first: Vec<u32> = m.paths.iter().copied().collect();
    m.update(&mut host, &crate::astar::cm_passes::Fixture);
    // four runs of 10 steps: the first four moved to the back in order
    let after: Vec<u32> = m.paths.iter().copied().collect();
    assert_eq!(after, [first[4], first[0], first[1], first[2], first[3]]);
    for (k, &n) in first.iter().enumerate() {
        assert_eq!(m.node(n).passes, if k < 4 { 2 } else { 1 });
    }
}

/// The short search settles a request: no tile search queued.
#[test]
fn short_path_settles() {
    let mut host = Fake::new(3, 1);
    host.short_done = true;
    let mut m = PathManager::default();
    m.request_unit_path(&mut host, unit(1), (0, 0), (2, 2), false, -1, false, 0, false);
    assert!(m.paths.is_empty());
    // an unlimited request skips it
    m.request_unit_path(&mut host, unit(1), (0, 0), (2, 2), true, -1, false, 0, false);
    assert_eq!(m.paths.len(), 1);
    let mach = m.node(m.paths[0]).path_machine;
    assert_eq!(host.machines[&mach].rev_limit, -1);
    // a start of -10000 asks nothing
    let calls = host.calls;
    m.request_unit_path(&mut host, unit(1), (-10000, 0), (2, 2), true, -1, false, 0, false);
    assert_eq!(host.calls, calls);
}

/// A request's graph search: queued with its request referenced, cancelled by the request, completed at once.
#[test]
fn graph_requests() {
    let mut host = Fake::new(3, 1);
    let mut m = PathManager::default();
    let r =
        m.request_path(&mut host, 2, (0, 0), (9, 9), crate::astar::request::EePathAsgFlags::default(), 1, -1, 0, false);
    assert_ne!(r, 0);
    assert_eq!(request::record(r).r.id, 0);
    assert_eq!(m.next_request_id, 1);
    assert_eq!(m.auto_paths.len(), 1);
    assert_eq!(request::references(r), Some(2));
    // a node without a unit: `HasAutoPath(NULL)` sees it, as the C++'s handle compare did
    assert!(m.has_auto_path(&mut host, 0));
    assert!(!m.has_auto_path(&mut host, unit(3)));
    let r2 =
        m.request_path(&mut host, 2, (0, 0), (8, 8), crate::astar::request::EePathAsgFlags::default(), 1, -1, 0, false);
    m.complete_auto_path(&mut host, r2);
    assert_eq!(m.auto_paths.len(), 1);
    assert_eq!(host.count(Event::ApplyGraph), 1);
    m.cancel_auto_path_request(&mut host, r);
    assert!(m.auto_paths.is_empty());
    assert_eq!(m.spare_graphs.len(), 2);
    // the released nodes keep their requests until reused (the pool's)
    assert_eq!(request::references(r), Some(2));
    m.reset(&mut host);
    for handle in [r, r2] {
        assert_eq!(request::references(handle), Some(1));
        request::dereference(handle);
        assert_eq!(request::references(handle), None);
    }
    assert_eq!(m.next_request_id, 0);
}

/// The spare pools keep 35 path machines and 25 graph machines.
#[test]
fn spare_pool_caps() {
    let mut host = Fake::new(100, 1);
    let mut m = PathManager::default();
    for id in 0..40 {
        m.request_unit_path(&mut host, unit(id), (0, 0), (1, 1), false, -1, false, 0, false);
    }
    m.free_paths(&mut host);
    assert_eq!(m.spare_paths.len(), SPARE_PATH_MACHINES);
    assert_eq!(host.machines.values().filter(|x| x.deleted).count(), 40 - SPARE_PATH_MACHINES);
    m.free_machines(&mut host);
    assert!(m.spare_paths.is_empty());
    assert!(host.machines.values().all(|x| x.deleted));
}

/// The pending units ask again last first, then none is pending.
#[test]
fn pending_last_first() {
    let mut host = Fake::new(3, 1);
    let mut m = PathManager::default();
    m.pending.push(Pending { unit: 4, x: 1, y: 1 });
    m.pending.push(Pending { unit: 5, x: 2, y: 2 });
    m.request_pending_paths(&mut host);
    assert!(m.pending.is_empty());
    let units = host.pending;
    assert_eq!(units, [unit(5), unit(4)]);
}

/// The region updates: scheduled now or after the delay, rebuilt when due.
#[test]
fn region_updates() {
    let mut host = Fake::new(3, 1);
    host.time = 500;
    let mut m = PathManager::default();
    m.set_region_updates(&mut host, true, true);
    assert!(m.updating_regions);
    assert_eq!(m.next_region_time, 501);
    host.time = 501;
    m.update(&mut host, &crate::astar::cm_passes::Fixture);
    // the fake's rebuild answers 0: not done, again in 0.1 s
    assert!(m.updating_regions);
    assert_eq!(m.next_region_time, 601);
}

/// The dump's lines.
#[test]
fn dump_lines() {
    let mut host = Fake::new(3, 2);
    let mut m = PathManager::default();
    m.request_unit_path(&mut host, unit(7), (1, 2), (5, 6), false, -1, false, 0, false);
    m.pending.push(Pending { unit: 9, x: 3, y: 4 });
    let s = m.dump(&mut host);
    assert_eq!(
        s,
        "PATHS 1: u7@5,6/p1/s2/f1\nAUTOPATHS 0:\nPENDING 1: u9@3,4\nPATHMANAGER history=1 regions=0 prunehistory=0 \
         pruneregions=0 nextrequest=0 nextregion=0 updating=0\n"
    );
}

/// The saved layouts: the typed values in the C++ writers' order, read back.
#[test]
fn saved_layouts() {
    let mut s = SavedSearch { unit: 12, tile: [3, 4], node: [1, 0, 0, 0, 0, 0], ..SavedSearch::default() };
    s.m.fields = [1, 2, 3, 4, 5, 6, 7, 8];
    s.m.offset = [0.5, 0.25];
    s.m.continent = 3;
    s.m.flags[2] = true;
    s.lists.blocked = vec![[1, 1], [2, 2]];
    s.lists.storage = vec![9, 8, 7];
    let mut w: Vec<Item> = Vec::new();
    s.write(&mut w);
    // unit, tile 2, node 6, machine tile 2, fields 8, 2 flags, goal 6, 6 flags, blocked 1 + 4, unit tiles 1,
    // bounds 12, destination 2, l64, offsets 2, continent, 2 flags, length, bytes
    assert_eq!(w.len(), 1 + 2 + 6 + 2 + 8 + 2 + 6 + 6 + 5 + 1 + 12 + 2 + 1 + 2 + 1 + 2 + 1 + 1);
    assert_eq!(w[0], Item::U32(12));
    assert_eq!(w[w.len() - 6], Item::F32(0.25));
    assert_eq!(w[w.len() - 5], Item::U16(3));
    assert_eq!(w[w.len() - 1], Item::Bytes(vec![9, 8, 7]));
    let mut r: VecDeque<Item> = w.into_iter().collect();
    assert_eq!(SavedSearch::read(&mut r).unwrap(), s);
    assert!(r.is_empty());

    let mut g = SavedGraph { unit: -1, node: [0, 5, 6, 0, 0, 0, 0, 2, 0], ..SavedGraph::default() };
    g.request = Some(RequestRecord {
        r: EePathRequestRecord { id: 4, done: true, flags: [true; 17], ..Default::default() },
        path: vec![[1, 2]],
    });
    g.g.modifier = 1;
    g.g.weights[3] = 2.5;
    let mut w: Vec<Item> = Vec::new();
    g.write(&mut w);
    let mut r: VecDeque<Item> = w.clone().into_iter().collect();
    assert_eq!(SavedGraph::read(&mut r).unwrap(), g);
    // a storm modifier carries no influence values
    g.g.modifier = EE_PATH_MODIFIER_STORM_RAIN;
    let mut w2: Vec<Item> = Vec::new();
    g.write(&mut w2);
    assert_eq!(w.len() - w2.len(), 15 + 2 + 2 + 3);
    // empty storage: only its length
    assert_eq!(w2.last(), Some(&Item::U32(0)));

    let mut rs =
        RunningState { lcc: 3, next_request_id: 7, next_region_time: 9, updating_regions: true, ..Default::default() };
    rs.record.add_history(1, 2, 3, 4);
    let mut w: Vec<Item> = Vec::new();
    rs.write(&mut w);
    let mut r: VecDeque<Item> = w.into_iter().collect();
    assert_eq!(RunningState::read(&mut r).unwrap(), rs);
    // a short record is the file's end
    let mut r: VecDeque<Item> = vec![Item::U32(1), Item::U32(2)].into_iter().collect();
    assert_eq!(RunningState::read(&mut r), Err(EE_PATH_ERROR_BEYOND_END));
}

/// A loaded game: the searches' units ask no path again, the searches go back at the queues' front.
#[test]
fn loaded_searches_go_first() {
    let mut host = Fake::new(5, 1);
    let mut m = PathManager::default();
    m.request_unit_path(&mut host, unit(1), (0, 0), (1, 1), false, -1, false, 0, false);
    let s = SavedSearch { unit: 2, tile: [7, 7], ..SavedSearch::default() };
    let mut w: Vec<Item> = vec![Item::U32(1)];
    s.write(&mut w);
    m.pending.push(Pending { unit: 2, x: 7, y: 7 });
    m.pending.push(Pending { unit: 3, x: 1, y: 1 });
    let mut r: VecDeque<Item> = w.into_iter().collect();
    assert_eq!(m.load_searches(&mut r), 0);
    assert_eq!(m.pending, [Pending { unit: 3, x: 1, y: 1 }]);
    // the fake's map is there and its machines load: the loaded search goes first
    m.restore_searches(&mut host);
    assert_eq!(m.paths.len(), 2);
    assert_eq!(m.node(m.paths[0]).unit, 2);
    assert_eq!(m.node(m.paths[0]).tile, (7, 7));
}

#[test]
fn loaded_owner_can_enqueue_while_the_graph_queue_resolves() {
    install_for_test();
    let fixups = read_world(|world| world.shared.fixups.clone());
    request::queue_resolve(None);
    fixups.after_load(
        crate::world::game_hooks::LoadPhase::Restore,
        Box::new(|| {
            call(PathCall::AddPending { unit: 3, tile: (1, 2) });
        }),
    );
    crate::astar::request::await_request(
        27,
        Box::new(|handle| {
            assert_eq!(handle, 0);
            let before = with_manager(|m, _| m.pending.len());
            assert_eq!(before, Some(1));
            call(PathCall::AddPending { unit: 4, tile: (5, 6) });
            request::await_request(
                28,
                Box::new(|handle| {
                    assert_eq!(handle, 0);
                    call(PathCall::AddPending { unit: 5, tile: (7, 8) });
                }),
            );
        }),
    );
    crate::World::new().shared.fixups.run(|_| unreachable!());
    assert_eq!(with_manager(|m, _| m.pending.len()), Some(0));
    fixups.run(|_| unreachable!());
    let pending = with_manager(|m, _| m.pending.iter().map(|p| (p.unit, p.x, p.y)).collect::<Vec<_>>()).unwrap();
    assert_eq!(pending, vec![(3, 1, 2), (4, 5, 6)]);
    // Both the graph reader and its owner scheduled the first resolution.
    // The request registered from inside it must wait for the next tick.
    fixups.run(|_| unreachable!());
    assert_eq!(with_manager(|m, _| m.pending.last().copied()), Some(Some(Pending { unit: 5, x: 7, y: 8 })));
}

#[test]
fn nested_manager_calls_restore_the_queues_on_unwind() {
    install_for_test();
    let result = std::panic::catch_unwind(|| {
        with_manager(|m, _| {
            m.lcc = 7;
            m.during_callback(|| {
                with_manager(|inner, _| {
                    assert_eq!(inner.lcc, 7);
                    inner.lcc = 13;
                    panic!("host unwound");
                });
            });
        });
    });
    assert!(result.is_err());
    assert_eq!(with_manager(|m, _| m.lcc), Some(13));
}

#[test]
fn cancelling_the_running_search_leaves_the_next_unit_queued() {
    install_for_test();
    for graph in [false, true] {
        with_manager(|m, _| {
            let mut host = Fake::new(3, 32);
            for id in [7, 8] {
                m.request_unit_path(&mut host, unit(id), (0, 0), (3, 4), true, -1, graph, 0, false);
            }
            let before = m.queued();
            assert_eq!(before.len(), 2);
            let (run, release) =
                if graph { (Event::GraphRun, Event::GraphRelease) } else { (Event::TileRun, Event::TileRelease) };
            host.cancel_on = Some((run, unit(7)));
            m.update(&mut host, &crate::astar::cm_passes::Fixture);
            assert!(host.cancel_on.is_none());
            assert_eq!(m.queued(), [before[1]]);
            assert_eq!(host.count(release), 1);
            assert_eq!(host.refs[&unit(7)], 0);
            assert_eq!(host.refs[&unit(8)], 1);
            m.reset(&mut host);
        })
        .unwrap();
    }
}

#[test]
fn cancellation_during_release_does_not_free_a_machine_twice() {
    install_for_test();
    with_manager(|m, _| {
        let mut host = Fake::new(3, 32);
        for id in [7, 8] {
            m.request_unit_path(&mut host, unit(id), (0, 0), (3, 4), true, -1, false, 0, false);
        }
        let before = m.queued();
        host.cancel_on = Some((Event::TileRelease, unit(7)));
        m.cancel_paths(&mut host, unit(7), false);
        assert_eq!(host.count(Event::TileRelease), 1);
        assert_eq!(m.queued(), [before[1]]);
        assert_eq!(m.spare_paths.len(), 1);
        assert_eq!(m.free.len(), 1);
    })
    .unwrap();
}

fn install_for_test() {
    write_world(|world| install(world, test_services().closest_tile));
}

#[test]
fn two_worlds_install_independent_path_queues_and_keep_their_first_service() {
    let mut first = crate::World::new();
    let mut second = crate::World::new();
    install(&mut first, test_services().closest_tile);
    let slot = first.path_manager.as_ref().unwrap().slot.clone();
    install(&mut first, test_services().closest_tile);
    install(&mut second, test_services().closest_tile);
    let a = first.path_manager.as_ref().unwrap();
    let b = second.path_manager.as_ref().unwrap();
    assert!(Arc::ptr_eq(&slot, &a.slot));
    assert!(!Arc::ptr_eq(&slot, &b.slot));
    assert!(Arc::ptr_eq(&a.services.recording, &first.shared.recording));
    assert!(Arc::ptr_eq(&b.services.recording, &second.shared.recording));
}

fn test_services() -> PathServices {
    PathServices { recording: Default::default(), closest_tile: |_, _| panic!("unexpected tile lookup") }
}

#[test]
fn bounded_searches_use_the_manager_session_recording() {
    install_for_test();
    let recording = read_world(|world| world.shared.recording.clone());
    let unrelated = crate::World::new();
    with_path_host(|services| {
        assert!(std::sync::Arc::ptr_eq(&recording, &services.recording));
        assert!(!std::sync::Arc::ptr_eq(&unrelated.shared.recording, &services.recording));
    })
    .unwrap();
}

#[test]
fn alternate_map_clamp_calls_back_outside_the_world_borrow() {
    let services = PathServices {
        recording: Default::default(),
        closest_tile: |map, point| {
            assert_eq!(map, 0x7000);
            let second = read_world(|world| world.reported_missing_path_unit);
            assert_eq!((point.x, point.y, point.z), if second { (7.5, 8.5, 0.0) } else { (-1.5, 4.5, 0.0) });
            write_world(|world| world.reported_missing_path_unit = true);
            if second {
                (4, 5)
            } else {
                (-7, 9)
            }
        },
    };
    assert_eq!(services.endpoints(0x7000, [(-2, 4), (7, 8)]), Endpoints { map: 0x7000, tiles: [(-7, 9), (4, 5)] });
    assert!(read_world(|world| world.reported_missing_path_unit));
}

#[test]
fn request_endpoints_resolve_the_current_map_before_clamping() {
    let services = test_services();
    let tiles = [(1, 2), (2, 3)];
    assert_eq!(services.endpoints(0, tiles), Endpoints { map: 0, tiles });
    let mut map = Box::new(crate::world::Map::new(1.0));
    map.rts.mSize = 4;
    map.rts.mU19561C = 4;
    map.reserve_tiles(16);
    map.reset_grid(16);
    for (x, y) in tiles {
        let (idx, _) = map.take_next_tile(2.5).unwrap();
        map.set_grid_slot(x as usize, y as usize, Some(idx));
    }
    let handle = write_world(|world| world.install_map(map));
    assert_eq!(services.endpoints(0, tiles), Endpoints { map: handle, tiles });
    assert_eq!(services.endpoints(handle, tiles), Endpoints { map: handle, tiles });
    write_world(|world| world.remove_map(handle));
}

impl crate::astar::path_search::Bounded for Fake {
    fn prepare_bounded(&mut self, _: u64) -> u64 {
        self.calls += 1;
        0
    }
    fn free_bounded(&mut self) {
        self.calls += 1;
    }
    fn bounded_kind(&mut self, _: i64) {
        self.calls += 1;
    }
    fn bounded_modifier(&mut self, _: u64) {
        self.calls += 1;
    }
    fn bounded_unit(&mut self, _: u64) {
        self.calls += 1;
    }
    fn bounded_endpoints(&mut self, _: Tile, _: Tile) {
        self.calls += 1;
    }
    fn bounded_limit(&mut self, _: i32) {
        self.calls += 1;
    }
    fn bounded_max(&mut self) -> i32 {
        self.calls += 1;
        0
    }
    fn set_bounds(&mut self, _: &EePathBounds) {
        self.calls += 1;
    }
    fn run_bounded(&mut self) {
        self.calls += 1;
        self.short_runs += 1;
    }
    fn bounded_tile(&mut self) -> Tile {
        self.calls += 1;
        (0, 0)
    }
    fn reset_bounded(&mut self) {
        self.calls += 1;
    }
    fn bounded_path(&mut self, _: bool) -> (Vec<EePoint>, Vec<EePoint>) {
        self.calls += 1;
        (Vec::new(), Vec::new())
    }
    fn start_bounded(&mut self, _: u64, _: i32, _: Tile, _: Tile) {
        self.calls += 1;
    }
    fn release_bounded_modifier(&mut self) {
        self.calls += 1;
    }
    fn run_detour(&mut self, _: u64, _: i32, _: Tile, _: Tile) -> bool {
        self.calls += 1;
        false
    }
    fn detour_points(&mut self) -> Vec<EePathPoint> {
        self.calls += 1;
        Vec::new()
    }
    fn tile_points(&mut self, _: u64) -> Vec<EePathPoint> {
        self.calls += 1;
        Vec::new()
    }
    fn tile_flags(&mut self, _: u64) -> (bool, bool) {
        self.calls += 1;
        (self.short_done, self.short_done)
    }
    fn tile_kind(&mut self, _: u64) -> i64 {
        self.calls += 1;
        0
    }
}

impl crate::astar::pm_host::PathUnits for Fake {
    fn path_unit_id(&mut self, unit: u64) -> u32 {
        self.calls += 1;
        (unit - UNIT) as u32
    }
    fn resolve_unit(&mut self, id: u32) -> u64 {
        self.calls += 1;
        UNIT + u64::from(id)
    }
    fn unit_reference(&mut self, unit: u64, add: bool) {
        self.calls += 1;
        *self.refs.entry(unit).or_default() += if add { 1 } else { -1 };
    }
    fn rebuild_regions(&mut self, _: &dyn crate::world::game_hooks::GameWorld) -> bool {
        self.calls += 1;
        false
    }
    fn sub_sectors(&mut self) -> i64 {
        self.calls += 1;
        9
    }
    fn has_sector(&mut self, _: i32) -> bool {
        self.calls += 1;
        false
    }
    fn current_map(&mut self) -> u64 {
        self.calls += 1;
        0x77
    }
    fn map_extent(&mut self, _: u64) -> i32 {
        self.calls += 1;
        0
    }
    fn recording(&mut self) -> bool {
        self.calls += 1;
        self.capture
    }
    fn commit_record(&mut self, tag: u32, bytes: &[u8]) {
        self.calls += 1;
        assert_eq!(tag, 0x5053_4d50);
        self.records.push(bytes.to_vec());
    }
    fn unit_location(&mut self, _: u64) -> (f32, f32) {
        self.calls += 1;
        self.location
    }
    fn unit_tile(&mut self, _: u64) -> Tile {
        self.calls += 1;
        (0, 0)
    }
    fn unit_player(&mut self, _: u64) -> i64 {
        self.calls += 1;
        1
    }
    fn path_type(&mut self, _: u64) -> i64 {
        self.calls += 1;
        1
    }
    fn path_budget(&mut self, _: u64, _: Tile, _: Tile) -> i32 {
        self.calls += 1;
        crate::astar::path_splice::path_revs(10, true, true)
    }
    fn waypoint_count(&mut self, _: u64) -> usize {
        self.calls += 1;
        self.waypoints.len()
    }
    fn waypoints(&mut self, _: u64) -> Vec<EePathPoint> {
        self.calls += 1;
        self.waypoints.clone()
    }
    fn goal_tile(&mut self, _: u64) -> Option<Tile> {
        self.calls += 1;
        None
    }
    fn drop_path(&mut self, _: u64) {
        self.calls += 1;
        self.dropped += 1;
        self.waypoints.clear();
    }
    fn take_path(&mut self, _: u64, _: &[EePathPoint], _: bool) {
        self.calls += 1;
        self.unit_ops += 1;
    }
    fn snap_path(&mut self, _: u64, _: bool) {
        self.calls += 1;
        self.unit_ops += 1;
        self.snaps += 1;
    }
    fn auto_path(&mut self, _: u64) -> Option<(Tile, Tile)> {
        self.calls += 1;
        None
    }
    fn pending_path(&mut self, unit: u64) -> (Tile, bool) {
        self.calls += 1;
        self.pending.push(unit);
        ((0, 0), false)
    }
    fn count_request(&mut self, _: u64) -> bool {
        self.calls += 1;
        true
    }
    fn path_done(&mut self, _: u64) {
        self.calls += 1;
        self.unit_ops += 1;
    }
}
impl crate::astar::path_search::TileMachines for Fake {
    fn new_tile(&mut self, _: u64) -> u64 {
        self.calls += 1;
        self.machine(false)
    }
    fn delete_tile(&mut self, h: u64) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().deleted = true;
    }
    fn tile_map(&mut self, _: u64) -> u64 {
        self.calls += 1;
        0x77
    }
    fn set_tile_kind(&mut self, h: u64, kind: i64) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().kind = kind;
    }
    fn run_tile(&mut self, h: u64) -> bool {
        self.calls += 1;
        self.run(h, Event::TileRun)
    }
    fn tile_progress(&mut self, h: u64) -> (i64, bool) {
        self.calls += 1;
        self.progress(h)
    }
    fn tile_limit(&mut self, h: u64) -> i32 {
        self.calls += 1;
        self.machines[&h].rev_limit as i32
    }
    fn set_tile_limit(&mut self, h: u64, limit: i32) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().rev_limit = limit.into();
    }
    fn reset_tile(&mut self, h: u64) {
        self.calls += 1;
        self.reset(h);
    }
    fn release_tile(&mut self, h: u64, _: bool) {
        self.calls += 1;
        self.note(Event::TileRelease);
        self.reset(h);
    }
    fn start_tile(&mut self, h: u64, args: TileStart) {
        let TileStart { limit, max_revs, .. } = args;
        self.calls += 1;
        let m = self.machines.get_mut(&h).unwrap();
        m.rev_limit = limit.into();
        m.max_revs = max_revs.into();
    }
    fn save_tile(&mut self, _: u64, _: &mut EePathSavedMachine, _: &mut EePathSavedLists) -> bool {
        self.calls += 1;
        false
    }
    fn load_tile(&mut self, _: u64, _: u64, _: &EePathSavedMachine, _: &EePathSavedLists) -> bool {
        self.calls += 1;
        true
    }
}
impl crate::astar::graph_search::GraphMachines for Fake {
    fn new_graph(&mut self, _: i32, _: i32) -> u64 {
        self.calls += 1;
        self.machine(true)
    }
    fn delete_graph(&mut self, h: u64) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().deleted = true;
    }
    fn graph_count(&mut self, _: u64) -> i64 {
        self.calls += 1;
        10
    }
    fn set_graph_kind(&mut self, h: u64, kind: i64) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().kind = kind;
    }
    fn run_graph(&mut self, h: u64) -> bool {
        self.calls += 1;
        self.run(h, Event::GraphRun)
    }
    fn graph_progress(&mut self, h: u64) -> (i64, bool) {
        self.calls += 1;
        self.progress(h)
    }
    fn graph_limit(&mut self, h: u64) -> i32 {
        self.calls += 1;
        self.machines[&h].rev_limit as i32
    }
    fn set_graph_limit(&mut self, h: u64, limit: i32) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().rev_limit = limit.into();
    }
    fn reset_graph(&mut self, h: u64) {
        self.calls += 1;
        self.reset(h);
    }
    fn release_graph(&mut self, h: u64, _: bool) {
        self.calls += 1;
        self.note(Event::GraphRelease);
        self.reset(h);
    }
    fn start_graph(&mut self, h: u64, args: GraphStart) -> [Tile; 2] {
        self.calls += 1;
        if !args.unlimited {
            self.machines.get_mut(&h).unwrap().rev_limit = 0xf;
        }
        args.tiles
    }
    fn graph_budget(&mut self, _: u64, _: [Tile; 2]) -> (i32, bool, u32) {
        self.calls += 1;
        (10, true, EE_PATH_NO_UNIT)
    }
    fn graph_max_revs(&mut self, h: u64, revs: i32) {
        self.calls += 1;
        self.machines.get_mut(&h).unwrap().max_revs = revs.into();
    }
    fn apply_graph(&mut self, _: u64, _: GraphTarget) -> bool {
        self.calls += 1;
        self.note(Event::ApplyGraph);
        false
    }
    fn save_graph(&mut self, _: u64, _: &mut EePathSavedGraph, _: &mut Vec<u8>) -> bool {
        self.calls += 1;
        false
    }
    fn load_graph(
        &mut self,
        _: u64,
        _: Option<&crate::astar::modifier_obj::Modifier>,
        _: u64,
        _: &EePathSavedGraph,
        _: &[u8],
    ) -> bool {
        self.calls += 1;
        false
    }
}
