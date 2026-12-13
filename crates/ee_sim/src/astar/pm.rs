//! The path manager (`EEPathManager`, EEPathManager.cpp), whole but for the bounded searches: the searches in
//! progress (the nodes, `mPaths` and `mAutoPaths`), the spare machines, the units waiting for the map (`mPending`),
//! the counters, the request record (`pm_record.rs`), and every decision over them as the C++ bodies in their order:
//!
//! - the queues: `Update`, `UpdateAutoPaths`, `UpdatePaths` (with the prunes of the record), `CancelPaths`,
//!   `CancelAutoPaths`, `CancelAutoPathRequest`, `CancelAutoPath`, `CompletePath`, `CompleteAutoPath`,
//!   `HasAutoPath`, `IsPathDone`, `GetPathGoal`, `FindPath(unit)`, `FreePaths`, `FreeMachines`, `Reset`, `Clear`;
//! - the machines' pools: `NewPathMachine`, `NewGraphMachine`, `ReleasePathMachine`, `ReleaseGraphMachine`;
//! - the requests: `RequestPath`, `RequestGroupPath`, `StartGraphPath`, `RequestUnitPath`, `FinishGraphPath`,
//!   `SetGraphRevs`, `SetPathRevs`, `RequestPendingPaths`, `SetRegionUpdates`, `UpdateRegions`;
//! - the saved game's parts (save 0.256, 0.276, 0.277, 0.278; their layouts unchanged): `SaveRunningState`,
//!   `LoadRunningState`, `SaveSearches`, `LoadSearches`, `SaveGraphSearches`, `LoadGraphSearches` and the loaded
//!   game's first tick (the searches back in their queues), a request's record;
//! - the dump of EE-SIM (`DumpSim`'s lines but the bounded machine's).
//!
//! The C++ keeps the objects: the machines (`EEAIAStarMachine`, `EEAIAStarGraphMachine` with their C++ goals and
//! modifiers), the units, the requests; and the bounded machine's searches (`FindPath`, `FindBoundedPath`,
//! `TryShortPath`, the finished tile search's `FinishPath` with its splicing), `RequestUnitPaths`' goals, the
//! modifiers a loaded graph search gets back. Rust asks it everything through one host ([`PathHost`], the C++
//! `EEPathManagerHost`'s operations): handles are the C++ pointers as `u64`, a node's unit its unit id (the
//! `EEUnitHandle` it was).
//!
//! The nodes are a slab with the queues of their indices, so a call back into the manager while a node is out of
//! its queue's front (the original's hazard) sees what the C++ saw. `long` is the Windows build's `i32`, the game
//! time `unsigned long` (`u32`). No random draw, no float but the host's.

use crate::astar::world_view::{read_world, write_world};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

use ee_base::fs::{CppFile, FsFile, FsWrite};

use crate::astar::pm_record::PathRecord;

/// `EEUnitHandle::kNone`: no unit.
pub const EE_PATH_NO_UNIT: u32 = 0xffff_ffff;
/// The spare machines kept (`ReleasePathMachine`, `ReleaseGraphMachine`).
const SPARE_PATH_MACHINES: usize = 0x23;
const SPARE_GRAPH_MACHINES: usize = 0x19;
/// A search's first step budget per pass, and the one it grows to (`UpdatePaths`).
const STEP_LIMIT: i64 = 0xf;
const STEP_BUDGET: i64 = 0x20;

/// Typed side-channel data for internal `astar` host operations.
#[derive(Default)]
pub(crate) enum PathPayload {
    #[default]
    None,
    ViewCallbacks(Option<Box<crate::astar::ffi::EeAStarViewCallbacks>>),
    Points(Vec<crate::astar::path_splice::EePathPoint>),
    Tiles(Vec<crate::astar::continent_grid::EePoint>),
    TilePair(Vec<crate::astar::continent_grid::EePoint>, Vec<crate::astar::continent_grid::EePoint>),
    Bytes(Vec<u8>),
    #[cfg_attr(test, allow(dead_code))]
    Ids(Vec<i32>),
    TerrainFlags([bool; 17]),
    SavedMachine(Box<(EePathSavedMachine, EePathSavedLists)>),
    SavedGraph(Box<(EePathSavedGraph, Vec<u8>)>),
    RequestFlags(crate::astar::request::EePathAsgFlags),
    RequestRecord(Box<RequestRecord>),
}

/// One host call's values: handles in `h`, the arguments and answers in `i`.
#[derive(Default)]
pub struct EePathIo {
    pub h: [u64; 4],
    pub i: [i64; 12],
    pub(crate) payload: PathPayload,
}

// ---- the host's operations (h0 the object, `i` the values)
/// `h0` unit -> its id (`EEUnitHandleID`; none for 0)
pub const EE_PATH_UNIT_ID: i32 = 1;
/// `i0` id -> the complex unit (`EEUnitHandleResolve`, 0 none)
pub const EE_PATH_UNIT_RESOLVE: i32 = 2;
/// `h0` unit `Reference()`
pub const EE_PATH_UNIT_REFERENCE: i32 = 3;
/// `h0` unit `Dereference()`
pub const EE_PATH_UNIT_DEREFERENCE: i32 = 4;
/// `h0` request `Reference()`
pub const EE_PATH_REQUEST_REFERENCE: i32 = 5;
/// `h0` request `Dereference()`
pub const EE_PATH_REQUEST_DEREFERENCE: i32 = 6;
/// `gContinentManager.mPathSubSectors.size()`
pub const EE_PATH_SUB_SECTORS: i32 = 8;
/// `gWorld.mMap`
pub const EE_PATH_MAP: i32 = 9;
/// a new `EEPathMachine(1, h1 map)`
pub const EE_PATH_PM_NEW: i32 = 11;
/// `delete` path machine `h0`
pub const EE_PATH_PM_DELETE: i32 = 12;
/// path machine `h0`'s goal's map
pub const EE_PATH_PM_MAP: i32 = 13;
/// path machine `h0`: the modifier of type `i0` (sea 2, space 0x10, else none), then `mType = i0`
pub const EE_PATH_PM_TYPE: i32 = 14;
/// tile machine `h0` (path or bounded) `Run()` -> `mFound`
pub const EE_PATH_TM_RUN: i32 = 15;
/// tile machine `h0` `SetRevLimit(i0)`
pub const EE_PATH_TM_SET_REV_LIMIT: i32 = 16;
/// tile machine `h0` `GetRevLimit()`
pub const EE_PATH_TM_REV_LIMIT: i32 = 17;
/// tile machine `h0` `mSteps`
pub const EE_PATH_TM_STEPS: i32 = 18;
/// path machine `h0` `Reset()`
pub const EE_PATH_PM_RESET: i32 = 19;
/// path machine `h0`: `Reset()`, `mFound = false`, then when `i0` the goal's `ReleaseModifier()` and `SetUnit(0)`
pub const EE_PATH_PM_RELEASE: i32 = 20;
/// path machine `h0` ready for unit `h1`'s search from (`i0`, `i1`) to (`i2`, `i3`): `CancelSearch`, the step
/// limit `i4`, the rev limit `i5`, start, goal, `mTile`, the goal's destination, `SetUnit`, `mCheckCorners`
pub const EE_PATH_PM_START: i32 = 21;
/// unit `h0`'s `SetPathRevs` inputs from (`i0`, `i1`) to (`i2`, `i3`) -> `i0` distance, `i1` amphibious, `i2` the
/// same continent
pub const EE_PATH_PATH_REVS: i32 = 22;
/// a new `EEGraphPathMachine(i0, i1)`
pub const EE_PATH_GM_NEW: i32 = 23;
/// `delete` graph machine `h0`
pub const EE_PATH_GM_DELETE: i32 = 24;
/// graph machine `h0` `GetCount()`
pub const EE_PATH_GM_COUNT: i32 = 25;
/// graph machine `h0` `mType = i0`
pub const EE_PATH_GM_TYPE: i32 = 26;
/// graph machine `h0` `Run()` -> `mFound`
pub const EE_PATH_GM_RUN: i32 = 27;
/// graph machine `h0` `SetRevLimit(i0)`
pub const EE_PATH_GM_SET_REV_LIMIT: i32 = 28;
/// graph machine `h0` `GetRevLimit()`
pub const EE_PATH_GM_REV_LIMIT: i32 = 29;
/// graph machine `h0` `mSteps`
pub const EE_PATH_GM_STEPS: i32 = 30;
/// graph machine `h0`: `Reset()`, `mFound = false`, then when `i0` the goal's `ReleaseModifier()` and `SetUnit(0)`
pub const EE_PATH_GM_RELEASE: i32 = 31;
/// graph machine `h0` `Reset()`
pub const EE_PATH_GM_RESET: i32 = 32;
/// graph machine `h0` ready for unit `h1` / request `h2` from (`i0`, `i1`) to (`i2`, `i3`) for player `i4`, the
/// step limit unless `i5` (unlimited), modifier `h3`: `StartGraphPath`'s setup -> the tiles on the map in `i0..i3`
pub const EE_PATH_GM_START: i32 = 33;
/// graph machine `h0`'s `SetGraphRevs` inputs from (`i0`, `i1`) to (`i2`, `i3`) -> `i0` distance, `i1` the goal
/// sector's kind allowed, `i2` the goal unit's id when a computer player's citizen (else none)
pub const EE_PATH_GRAPH_REVS: i32 = 34;
/// machine `h0` (`i0` 0 tile, 1 graph) `SetMaxRevs(i1)`
pub const EE_PATH_SET_MAX_REVS: i32 = 35;
/// `RequestUnitPaths(h1 unit, h2 request, h0 graph machine)` -> its result
pub const EE_PATH_REQUEST_UNIT_PATHS: i32 = 37;
/// `FinishGraphPath`'s unit part: unit `h0`'s auto waypoint goal -> 1 and (`i0`, `i1`) its tile, (`i2`, `i3`) the
/// goal's (the unit's path dropped), else 0
pub const EE_PATH_AUTO_WAYPOINT: i32 = 38;
/// unit `h0`'s player id
pub const EE_PATH_UNIT_PLAYER: i32 = 40;
/// unit `h0`'s waypoint count
pub const EE_PATH_UNIT_WAYPOINTS: i32 = 41;
/// unit `h0`'s location goal when an auto waypoint -> 1 and its location truncated in `i0`, `i1`
pub const EE_PATH_UNIT_GOAL_TILE: i32 = 42;
/// unit `h0`'s search type (land 1, sea 2, space 0x10)
pub const EE_PATH_UNIT_PATH_TYPE: i32 = 43;
/// unit `h0`: `mNumPathRequests` counted; whether its request goes into the history
pub const EE_PATH_UNIT_COUNT_REQUEST: i32 = 44;
/// `RequestPendingPath`'s unit part: unit `h0`'s path dropped -> its tile in `i0`, `i1`, whether a graph search
pub const EE_PATH_PENDING_UNIT: i32 = 45;
/// `gContinentManager.Rebuild()`
pub const EE_PATH_REBUILD: i32 = 47;
/// the bounded machine deleted (`Reset` and `Clear`)
pub const EE_PATH_BOUNDED_FREE: i32 = 49;
/// the storages' node pools freed (`Clear`)
pub const EE_PATH_FREE_POOLS: i32 = 50;
/// a new request (`i0` id, `i1` player, from (`i2`, `i3`), to (`i4`, `i5`), the flags `h1`) -> it
pub const EE_PATH_REQUEST_NEW: i32 = 51;
/// request `h0` into the request record `h1` (a `RequestRecord`)
pub const EE_PATH_REQUEST_SAVE: i32 = 52;
/// tile machine `h0` (in `mPaths`) as the saved game holds it into the record `h1` -> whether it can be saved
pub const EE_PATH_PM_SAVE: i32 = 53;
/// path machine `h0` from the record `h1`, for unit `h2` -> whether its storage loaded
pub const EE_PATH_PM_LOAD: i32 = 54;
/// graph machine `h0` as the saved game holds it into the record `h1` -> whether it can be saved
pub const EE_PATH_GM_SAVE: i32 = 55;
/// graph machine `h0` from the record `h1` (its modifier `h2`, goal unit `h3`) -> whether its storage loaded
pub const EE_PATH_GM_LOAD: i32 = 56;
// (57, 58 were the C++ route planners' saved making and Dereference: modifier_obj.rs)
/// sub sector `i0` exists
pub const EE_PATH_SUB_SECTOR: i32 = 59;
/// the owners waiting for their requests: 0 take them (the first tick), 1 whether one waits for request id `i0`,
/// 2 give it request `h0`, 3 give the others none
pub const EE_PATH_AWAIT: i32 = 60;
/// the graph searches' resolve queued for the loaded game's first tick
pub const EE_PATH_QUEUE_RESOLVE: i32 = 61;
/// tile machine `h0` `mFound`
pub const EE_PATH_TM_FOUND: i32 = 65;
/// graph machine `h0` `mFound`
pub const EE_PATH_GM_FOUND: i32 = 66;
/// a loaded request from the request record `h0` (a `RequestRecord`) -> it (one reference, the caller's)
pub const EE_PATH_REQUEST_LOAD: i32 = 67;

/// Time-related values sampled at one boundary. Refresh after callbacks
/// that can advance or change the simulation.
#[derive(Clone, Copy, Debug, Default)]
pub struct PathClock {
    pub time: u32,
    pub loading: bool,
    pub speed: f32,
}

/// The search map and the two endpoint tiles in that map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoints {
    pub map: u64,
    pub tiles: [(i32, i32); 2],
}

pub trait PathHost {
    fn endpoints(&self, map: u64, tiles: [(i32, i32); 2]) -> Endpoints;
    fn clock(&self) -> PathClock;
    fn world_unit(&self, id: u32) -> u64;
    fn unit_stranded(&mut self, unit: u64);
    fn call(&mut self, op: i32, io: &mut EePathIo) -> i64;
}

/// A host call with handles and values.
fn ask(host: &mut dyn PathHost, op: i32, h: &[u64], i: &[i64]) -> (i64, EePathIo) {
    let mut io = EePathIo::default();
    io.h[..h.len()].copy_from_slice(h);
    io.i[..i.len()].copy_from_slice(i);
    let r = host.call(op, &mut io);
    (r, io)
}

fn op(host: &mut dyn PathHost, op: i32, h: &[u64], i: &[i64]) -> i64 {
    ask(host, op, h, i).0
}

/// `EEPathManagerNode`: a search in progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub l04: i32,
    pub tile: (i32, i32),
    /// an `EEPathMachine` (`EEAIAStarMachineBase*`)
    pub path_machine: u64,
    pub graph_machine: u64,
    /// referenced
    pub request: u64,
    /// referenced; [`EE_PATH_NO_UNIT`] for none
    pub unit: u32,
    pub l20: i32,
    pub l24: i32,
    pub l28: i32,
    pub l2c: i32,
    pub passes: i32,
    pub l34: i32,
}

/// `EEPathManagerPending`: a unit asking its path again when the map is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    pub unit: u32,
    pub x: i32,
    pub y: i32,
}

/// A queued search as the capture and the dumps see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EePathQueued {
    /// 0 `mPaths`, 1 `mAutoPaths`
    pub queue: u32,
    pub unit: u32,
    pub x: i32,
    pub y: i32,
    pub passes: i32,
    pub machine: u64,
    pub request: u64,
}

/// The manager.
#[derive(Debug, Default)]
pub struct PathManager {
    /// Standalone managers (including replay hosts) have no registered owner.
    owner: Weak<ManagerSlot>,
    nodes: Vec<Node>,
    /// Nested cancellation unlinks these nodes immediately. Their callers
    /// still own the machines until the host finishes using them.
    active: Vec<u32>,
    free: Vec<u32>,
    pub paths: VecDeque<u32>,
    pub auto_paths: VecDeque<u32>,
    spare_paths: VecDeque<u64>,
    spare_graphs: VecDeque<u64>,
    pub pending: Vec<Pending>,
    pub record: PathRecord,
    pub lcc: i32,
    pub next_request_id: i32,
    pub next_region_time: u32,
    pub updating_regions: bool,
    loaded_running: Option<RunningState>,
    loaded_searches: Vec<SavedSearch>,
    loaded_graphs: Vec<SavedGraph>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Queue {
    Tile,
    Graph,
}

impl Queue {
    fn entries(self, manager: &mut PathManager) -> &mut VecDeque<u32> {
        match self {
            Self::Tile => &mut manager.paths,
            Self::Graph => &mut manager.auto_paths,
        }
    }
}

/// Pop the active node even if the callback unwinds through Published.
struct ActiveSearch<'a>(&'a mut PathManager);
impl Drop for ActiveSearch<'_> {
    fn drop(&mut self) {
        self.0.active.pop();
    }
}

impl PathManager {
    pub fn node(&self, n: u32) -> &Node {
        &self.nodes[n as usize]
    }

    fn node_mut(&mut self, n: u32) -> &mut Node {
        &mut self.nodes[n as usize]
    }

    fn unit_id(host: &mut dyn PathHost, unit: u64) -> u32 {
        if unit == 0 {
            EE_PATH_NO_UNIT
        } else {
            op(host, EE_PATH_UNIT_ID, &[unit], &[]) as u32
        }
    }

    /// Whether node `n` holds `unit` (whose id is `id`): `(*it)->mUnit == inUnit`.
    fn holds(&self, n: u32, unit: u64, id: u32) -> bool {
        let u = self.node(n).unit;
        u == id && (u != EE_PATH_NO_UNIT || unit == 0)
    }

    fn release_unit(&mut self, host: &mut dyn PathHost, n: u32) {
        let id = self.node(n).unit;
        if id != EE_PATH_NO_UNIT {
            let unit = op(host, EE_PATH_UNIT_RESOLVE, &[], &[id as i64]) as u64;
            if unit != 0 {
                self.during_callback(|| op(host, EE_PATH_UNIT_DEREFERENCE, &[unit], &[]));
            }
        }
        self.node_mut(n).unit = EE_PATH_NO_UNIT;
    }

    fn set_unit(&mut self, host: &mut dyn PathHost, n: u32, unit: u64) {
        self.release_unit(host, n);
        self.node_mut(n).unit = Self::unit_id(host, unit);
        if unit != 0 {
            op(host, EE_PATH_UNIT_REFERENCE, &[unit], &[]);
        }
    }

    fn release_request(&mut self, host: &mut dyn PathHost, n: u32) {
        let r = self.node(n).request;
        if r != 0 {
            op(host, EE_PATH_REQUEST_DEREFERENCE, &[r], &[]);
            self.node_mut(n).request = 0;
        }
    }

    fn set_request(&mut self, host: &mut dyn PathHost, n: u32, request: u64) {
        self.release_request(host, n);
        if request != 0 {
            self.node_mut(n).request = request;
            op(host, EE_PATH_REQUEST_REFERENCE, &[request], &[]);
        }
    }

    /// The node's unit (resolved), 0 for none.
    pub fn unit_of(&self, host: &mut dyn PathHost, n: u32) -> u64 {
        let id = self.node(n).unit;
        if id == EE_PATH_NO_UNIT {
            0
        } else {
            op(host, EE_PATH_UNIT_RESOLVE, &[], &[id as i64]) as u64
        }
    }

    /// `NewNode`: an empty node from the pool (`Clear`: its unit and request released, `mL04`/`mL34` kept).
    fn new_node(&mut self, host: &mut dyn PathHost) -> u32 {
        let n = match self.free.pop() {
            Some(n) => n,
            None => {
                self.nodes.push(Node { unit: EE_PATH_NO_UNIT, ..Node::default() });
                (self.nodes.len() - 1) as u32
            }
        };
        self.release_unit(host, n);
        self.release_request(host, n);
        let node = self.node_mut(n);
        node.l20 = 0;
        node.l28 = 0;
        node.path_machine = 0;
        node.graph_machine = 0;
        node.l24 = 0;
        node.l2c = 0;
        node.passes = 0;
        node.tile = (0, 0);
        n
    }

    /// `ReleaseNode`: its unit released, back to the pool (its request stays until the node's reuse).
    fn release_node(&mut self, host: &mut dyn PathHost, n: u32) {
        self.release_unit(host, n);
        self.free.push(n);
    }

    /// The pool freed (`mNodePool.Release()`): every node's unit and request released.
    fn free_nodes(&mut self, host: &mut dyn PathHost) {
        for n in (0..self.nodes.len() as u32).rev() {
            self.release_unit(host, n);
            self.release_request(host, n);
        }
        self.nodes.clear();
        self.free.clear();
    }

    // ---- the machines' pools

    /// `NewGraphMachine`
    fn new_graph_machine(&mut self, host: &mut dyn PathHost, kind: i64) -> u64 {
        let count = op(host, EE_PATH_SUB_SECTORS, &[], &[]) + 1;
        let mut machine = 0;
        while let Some(&back) = self.spare_graphs.back() {
            if op(host, EE_PATH_GM_COUNT, &[back], &[]) == count {
                machine = back;
            } else {
                self.during_callback(|| op(host, EE_PATH_GM_DELETE, &[back], &[]));
            }
            self.spare_graphs.pop_back();
            if machine != 0 {
                break;
            }
        }
        if machine == 0 {
            machine = op(host, EE_PATH_GM_NEW, &[], &[kind, count]) as u64;
        }
        op(host, EE_PATH_GM_TYPE, &[machine], &[kind]);
        machine
    }

    /// `NewPathMachine`: a spare one built for the map, else a new one; the modifier and type of `kind`.
    fn new_path_machine(&mut self, host: &mut dyn PathHost, kind: i64, map: u64) -> u64 {
        let machine = match self.spare_paths.pop_back() {
            Some(m) => {
                if map != op(host, EE_PATH_PM_MAP, &[m], &[]) as u64 {
                    self.during_callback(|| op(host, EE_PATH_PM_DELETE, &[m], &[]));
                    op(host, EE_PATH_PM_NEW, &[0, map], &[]) as u64
                } else {
                    m
                }
            }
            None => op(host, EE_PATH_PM_NEW, &[0, map], &[]) as u64,
        };
        op(host, EE_PATH_PM_TYPE, &[machine], &[kind]);
        machine
    }

    /// `ReleaseGraphMachine`
    fn release_graph_machine(&mut self, host: &mut dyn PathHost, machine: u64) {
        let keep = self.spare_graphs.len() < SPARE_GRAPH_MACHINES;
        self.during_callback(|| op(host, EE_PATH_GM_RELEASE, &[machine], &[keep as i64]));
        if keep {
            self.spare_graphs.push_back(machine);
        } else {
            self.during_callback(|| op(host, EE_PATH_GM_DELETE, &[machine], &[]));
        }
    }

    /// `ReleasePathMachine`
    fn release_path_machine(&mut self, host: &mut dyn PathHost, machine: u64) {
        let keep = self.spare_paths.len() < SPARE_PATH_MACHINES;
        self.during_callback(|| op(host, EE_PATH_PM_RELEASE, &[machine], &[keep as i64]));
        if keep {
            self.spare_paths.push_back(machine);
        } else {
            self.during_callback(|| op(host, EE_PATH_PM_DELETE, &[machine], &[]));
        }
    }

    /// `FreeMachines`
    pub fn free_machines(&mut self, host: &mut dyn PathHost) {
        while let Some(&m) = self.spare_paths.back() {
            self.during_callback(|| op(host, EE_PATH_PM_RESET, &[m], &[]));
            self.spare_paths.pop_back();
            self.during_callback(|| op(host, EE_PATH_PM_DELETE, &[m], &[]));
        }
        while let Some(&m) = self.spare_graphs.back() {
            self.during_callback(|| op(host, EE_PATH_GM_RESET, &[m], &[]));
            self.spare_graphs.pop_back();
            self.during_callback(|| op(host, EE_PATH_GM_DELETE, &[m], &[]));
        }
    }

    /// Detach before invoking release callbacks: a nested cancellation
    /// must never find this node again, or remove its successor.
    fn dequeue(&mut self, host: &mut dyn PathHost, queue: Queue, index: usize) {
        let n = queue.entries(self).remove(index).unwrap();
        if !self.active.contains(&n) {
            self.recycle(host, queue, n);
        }
    }

    fn recycle(&mut self, host: &mut dyn PathHost, queue: Queue, n: u32) {
        match queue {
            Queue::Tile => self.release_path_machine(host, self.node(n).path_machine),
            Queue::Graph => self.release_graph_machine(host, self.node(n).graph_machine),
        }
        self.release_node(host, n);
    }

    /// `FreePaths`
    pub fn free_paths(&mut self, host: &mut dyn PathHost) {
        for queue in [Queue::Tile, Queue::Graph] {
            while !queue.entries(self).is_empty() {
                self.dequeue(host, queue, 0);
            }
        }
    }

    // ---- the queries

    fn find_in(&self, queue: &VecDeque<u32>, unit: u64, id: u32) -> Option<usize> {
        queue.iter().position(|&n| self.holds(n, unit, id))
    }

    /// `HasAutoPath`
    pub fn has_auto_path(&self, host: &mut dyn PathHost, unit: u64) -> bool {
        if self.auto_paths.is_empty() {
            return false;
        }
        let id = Self::unit_id(host, unit);
        self.find_in(&self.auto_paths, unit, id).is_some()
    }

    /// `IsPathDone`
    pub fn is_path_done(&self, host: &mut dyn PathHost, unit: u64) -> bool {
        if self.paths.is_empty() || unit == 0 {
            return true;
        }
        let id = Self::unit_id(host, unit);
        self.find_in(&self.paths, unit, id).is_none()
    }

    /// `GetPathGoal`: the goal tile of the unit's queued tile search (the C++ answered false and the tile with one
    /// queued, else true).
    pub fn path_goal(&self, host: &mut dyn PathHost, unit: u64) -> Option<(i32, i32)> {
        if self.paths.is_empty() || unit == 0 {
            return None;
        }
        let id = Self::unit_id(host, unit);
        self.find_in(&self.paths, unit, id).map(|i| self.node(self.paths[i]).tile)
    }

    /// `FindPath(EEComplexUnit*)`: the unit's queued tile search.
    fn find_path(&self, host: &mut dyn PathHost, unit: u64) -> Option<u32> {
        if self.paths.is_empty() || unit == 0 {
            return None;
        }
        let id = Self::unit_id(host, unit);
        self.find_in(&self.paths, unit, id).map(|i| self.paths[i])
    }

    /// The queued searches, `mPaths` then `mAutoPaths`.
    pub fn queued(&self) -> Vec<EePathQueued> {
        let mut out = Vec::new();
        for (queue, list) in [(0u32, &self.paths), (1, &self.auto_paths)] {
            for &n in list {
                let node = self.node(n);
                out.push(EePathQueued {
                    queue,
                    unit: node.unit,
                    x: node.tile.0,
                    y: node.tile.1,
                    passes: node.passes,
                    machine: if queue == 0 { node.path_machine } else { node.graph_machine },
                    request: node.request,
                });
            }
        }
        out
    }

    // ---- the cancels

    /// `CancelAutoPaths`
    pub fn cancel_auto_paths(&mut self, host: &mut dyn PathHost, unit: u64) {
        if self.auto_paths.is_empty() {
            return;
        }
        let id = Self::unit_id(host, unit);
        if let Some(i) = self.find_in(&self.auto_paths, unit, id) {
            self.dequeue(host, Queue::Graph, i);
        }
    }

    /// `CancelAutoPathRequest`
    pub fn cancel_auto_path_request(&mut self, host: &mut dyn PathHost, request: u64) {
        if self.auto_paths.is_empty() {
            return;
        }
        if let Some(i) = self.auto_paths.iter().position(|&n| self.node(n).request == request) {
            self.dequeue(host, Queue::Graph, i);
        }
    }

    /// `CancelPaths`
    pub fn cancel_paths(&mut self, host: &mut dyn PathHost, unit: u64, auto_paths: bool) {
        if auto_paths {
            self.cancel_auto_paths(host, unit);
        }
        if self.paths.is_empty() {
            return;
        }
        let id = Self::unit_id(host, unit);
        if let Some(i) = self.find_in(&self.paths, unit, id) {
            self.dequeue(host, Queue::Tile, i);
        }
    }

    /// `CancelAutoPath`: the unit's graph search finished at once, applied and dropped.
    fn cancel_auto_path(&mut self, host: &mut dyn PathHost, unit: u64) {
        if self.auto_paths.is_empty() {
            return;
        }
        let id = Self::unit_id(host, unit);
        if let Some(i) = self.find_in(&self.auto_paths, unit, id) {
            self.advance(host, Queue::Graph, self.auto_paths[i], true);
        }
    }

    /// `CompleteAutoPath`
    pub fn complete_auto_path(&mut self, host: &mut dyn PathHost, request: u64) {
        if self.auto_paths.is_empty() {
            return;
        }
        if let Some(i) = self.auto_paths.iter().position(|&n| self.node(n).request == request) {
            self.advance(host, Queue::Graph, self.auto_paths[i], true);
        }
    }

    /// `CompletePath`: the unit's graph search, then its tile search, finished at once.
    pub fn complete_path(&mut self, host: &mut dyn PathHost, unit: u64) {
        if !self.auto_paths.is_empty() {
            self.cancel_auto_path(host, unit);
        }
        let Some(n) = self.find_path(host, unit) else {
            return;
        };
        self.advance(host, Queue::Tile, n, true);
    }

    // ---- the requests

    /// `FinishPath` on the node's machine and unit (pm_bounded.rs).
    fn finish_path(&mut self, host: &mut dyn PathHost, n: u32) {
        let m = self.node(n).path_machine;
        let unit = self.unit_of(host, n);
        self.during_callback(|| crate::astar::pm_bounded::finish_path(host, m, unit));
    }

    /// `SetGraphRevs`
    fn set_graph_revs(&mut self, host: &mut dyn PathHost, machine: u64, from: (i32, i32), to: (i32, i32)) {
        let (_, io) =
            ask(host, EE_PATH_GRAPH_REVS, &[machine], &[from.0 as i64, from.1 as i64, to.0 as i64, to.1 as i64]);
        let mut time = host.clock().time;
        if time > 4000 {
            time -= 4000;
        }
        let citizen = io.i[2] as u32;
        let repeated = citizen != EE_PATH_NO_UNIT && self.record.repeated(citizen as i32, to.0, to.1, time);
        let revs = crate::astar::path_splice::graph_revs(io.i[0] as i32, io.i[1] != 0, repeated);
        op(host, EE_PATH_SET_MAX_REVS, &[machine], &[1, revs as i64]);
    }

    /// `RequestPath`: a new request with the next id, its graph search started; the request (one reference, the
    /// caller's).
    #[allow(clippy::too_many_arguments)]
    pub fn request_path(
        &mut self,
        host: &mut dyn PathHost,
        player: i64,
        from: (i32, i32),
        to: (i32, i32),
        flags: crate::astar::request::EePathAsgFlags,
        kind: i64,
        revs: i64,
        modifier: u64,
        unlimited: bool,
    ) -> u64 {
        let id = self.next_request_id;
        let mut io = EePathIo::default();
        io.i[..6].copy_from_slice(&[id as i64, player, from.0 as i64, from.1 as i64, to.0 as i64, to.1 as i64]);
        io.payload = PathPayload::RequestFlags(flags);
        let request = host.call(EE_PATH_REQUEST_NEW, &mut io) as u64;
        self.next_request_id = self.next_request_id.wrapping_add(1);
        self.start_graph_path(host, 0, from, to, player, request, kind, revs, modifier, unlimited);
        request
    }

    /// `StartGraphPath`: queued while it runs (true), else applied and freed at once (false).
    #[allow(clippy::too_many_arguments)]
    pub fn start_graph_path(
        &mut self,
        host: &mut dyn PathHost,
        unit: u64,
        from: (i32, i32),
        to: (i32, i32),
        player: i64,
        request: u64,
        kind: i64,
        revs: i64,
        modifier: u64,
        unlimited: bool,
    ) -> bool {
        let machine = self.new_graph_machine(host, kind);
        if unit != 0 {
            self.cancel_auto_paths(host, unit);
        }
        let (_, io) = self.during_callback(|| {
            ask(
                host,
                EE_PATH_GM_START,
                &[machine, unit, request, modifier],
                &[from.0 as i64, from.1 as i64, to.0 as i64, to.1 as i64, player, unlimited as i64],
            )
        });
        let (from, to) = ((io.i[0] as i32, io.i[1] as i32), (io.i[2] as i32, io.i[3] as i32));
        if revs <= 0 {
            self.set_graph_revs(host, machine, from, to);
        } else {
            op(host, EE_PATH_SET_MAX_REVS, &[machine], &[1, revs]);
        }
        let started = self.during_callback(|| op(host, EE_PATH_GM_RUN, &[machine], &[])) != 0;
        if started {
            let n = self.new_node(host);
            self.set_request(host, n, request);
            self.set_unit(host, n, unit);
            let node = self.node_mut(n);
            node.graph_machine = machine;
            node.tile = to;
            node.passes = 1;
            self.auto_paths.push_back(n);
        } else {
            self.during_callback(|| op(host, EE_PATH_REQUEST_UNIT_PATHS, &[machine, unit, request], &[]));
            self.release_graph_machine(host, machine);
        }
        started
    }

    /// `RequestUnitPath`
    #[allow(clippy::too_many_arguments)]
    pub fn request_unit_path(
        &mut self,
        host: &mut dyn PathHost,
        unit: u64,
        from: (i32, i32),
        to: (i32, i32),
        unlimited: bool,
        revs: i64,
        use_graph: bool,
        modifier: u64,
        arg8: bool,
    ) {
        let (raw_from, raw_to) = (from, to);
        if from.0 == -10000 || from.1 == -10000 {
            return;
        }
        let Endpoints { map, tiles: [mut from, mut to] } = host.endpoints(0, [from, to]);
        let mut started = false;
        let mut no_path = true;
        if use_graph {
            let player = op(host, EE_PATH_UNIT_PLAYER, &[unit], &[]);
            started = self.start_graph_path(host, unit, raw_from, to, player, 0, 1, -1, modifier, unlimited);
            if !started {
                let (has, io) = ask(host, EE_PATH_UNIT_GOAL_TILE, &[unit], &[]);
                if has != 0 {
                    to = (io.i[0] as i32, io.i[1] as i32);
                }
            }
            no_path = op(host, EE_PATH_UNIT_WAYPOINTS, &[unit], &[]) == 0;
        }
        if unit != 0 && !no_path {
            return;
        }
        let kind = op(host, EE_PATH_UNIT_PATH_TYPE, &[unit], &[]);
        if op(host, EE_PATH_UNIT_COUNT_REQUEST, &[unit], &[]) != 0 {
            let time = host.clock().time;
            let id = Self::unit_id(host, unit);
            self.record.add_history(id as i32, raw_to.0, raw_to.1, time);
        }
        self.cancel_paths(host, unit, false);
        if !unlimited && (!arg8 || unit == 0 || op(host, EE_PATH_UNIT_WAYPOINTS, &[unit], &[]) < 7) {
            let queued = self.paths.len() as i32;
            let mut short = to;
            let done = self.during_callback(|| {
                crate::astar::pm_bounded::try_short_path(host, unit, map, kind, from, &mut short, queued)
            });
            from = short;
            if done {
                return;
            }
        }
        if !started || !use_graph {
            let n = self.new_node(host);
            let machine = self.new_path_machine(host, kind, map);
            let limit = if unlimited { -1 } else { STEP_LIMIT };
            // (SetPathRevs between the rev limit and the node: pure reads of the unit and the continents)
            let max_revs = if revs <= 0 {
                let (_, io) =
                    ask(host, EE_PATH_PATH_REVS, &[unit], &[from.0 as i64, from.1 as i64, to.0 as i64, to.1 as i64]);
                crate::astar::path_splice::path_revs(io.i[0] as i32, io.i[1] != 0, io.i[2] != 0) as i64
            } else {
                revs
            };
            self.set_unit(host, n, unit);
            let node = self.node_mut(n);
            node.path_machine = machine;
            node.tile = to;
            self.during_callback(|| {
                op(
                    host,
                    EE_PATH_PM_START,
                    &[machine, unit],
                    &[from.0 as i64, from.1 as i64, to.0 as i64, to.1 as i64, limit, max_revs],
                )
            });
            if self.during_callback(|| op(host, EE_PATH_TM_RUN, &[machine], &[])) != 0 {
                self.node_mut(n).passes = 1;
                self.paths.push_back(n);
            } else {
                self.finish_path(host, n);
                self.during_callback(|| op(host, EE_PATH_PM_RESET, &[machine], &[]));
                self.release_path_machine(host, machine);
                self.release_node(host, n);
            }
        }
    }

    /// `FinishGraphPath`: the graph path applied; a unit that now has an auto waypoint goal asks its tile path.
    fn finish_graph_path(&mut self, host: &mut dyn PathHost, n: u32) -> bool {
        let node = *self.node(n);
        let unit = self.unit_of(host, n);
        let result = self
            .during_callback(|| op(host, EE_PATH_REQUEST_UNIT_PATHS, &[node.graph_machine, unit, node.request], &[]))
            != 0;
        if unit != 0 && self.auto_paths.contains(&n) {
            let (has, io) = ask(host, EE_PATH_AUTO_WAYPOINT, &[unit], &[]);
            if has != 0 {
                let (from, to) = ((io.i[0] as i32, io.i[1] as i32), (io.i[2] as i32, io.i[3] as i32));
                self.request_unit_path(host, unit, from, to, false, -1, false, 0, false);
            }
        }
        result
    }

    /// `RequestPendingPath`: one unit's path asked again.
    pub fn request_pending_path(&mut self, host: &mut dyn PathHost, unit: u64, tile: (i32, i32)) {
        let (graph, io) = ask(host, EE_PATH_PENDING_UNIT, &[unit], &[]);
        let from = (io.i[0] as i32, io.i[1] as i32);
        self.request_unit_path(host, unit, from, tile, false, -1, graph != 0, 0, false);
    }

    /// `RequestPendingPaths`: last first, then none is pending.
    pub fn request_pending_paths(&mut self, host: &mut dyn PathHost) {
        for i in (0..self.pending.len()).rev() {
            let p = self.pending[i];
            let unit = host.world_unit(p.unit);
            if unit != 0 {
                self.request_pending_path(host, unit, (p.x, p.y));
            }
        }
        self.pending.clear();
    }

    // ---- the updates

    /// `Update`
    pub fn update(&mut self, host: &mut dyn PathHost) {
        if !self.auto_paths.is_empty() {
            self.update_auto_paths(host);
        }
        if !self.paths.is_empty() {
            self.update_paths(host);
        }
        if self.updating_regions {
            self.update_regions(host);
        }
    }

    /// Run a queued node without losing its identity during callbacks.
    /// A cancelled node cannot be reused by a replacement search until
    /// both the run and any application of its result have returned.
    fn advance(&mut self, host: &mut dyn PathHost, queue: Queue, n: u32, complete: bool) -> i64 {
        if self.active.contains(&n) {
            return 0;
        }
        self.active.push(n);
        let guard = ActiveSearch(self);
        let manager = &mut *guard.0;
        let (machine, run, steps, limit, set_limit) = match queue {
            Queue::Tile => (
                manager.node(n).path_machine,
                EE_PATH_TM_RUN,
                EE_PATH_TM_STEPS,
                EE_PATH_TM_REV_LIMIT,
                EE_PATH_TM_SET_REV_LIMIT,
            ),
            Queue::Graph => (
                manager.node(n).graph_machine,
                EE_PATH_GM_RUN,
                EE_PATH_GM_STEPS,
                EE_PATH_GM_REV_LIMIT,
                EE_PATH_GM_SET_REV_LIMIT,
            ),
        };
        if complete {
            op(host, set_limit, &[machine], &[-1]);
        }
        let running = manager.during_callback(|| op(host, run, &[machine], &[])) != 0;
        let spent = if complete {
            0
        } else {
            let node = manager.node_mut(n);
            node.passes = node.passes.wrapping_add(1);
            op(host, steps, &[machine], &[])
        };
        let resume = running && !complete;
        if queue.entries(manager).contains(&n) {
            if resume {
                let current = op(host, limit, &[machine], &[]);
                if (current as u32) < STEP_BUDGET as u32 {
                    op(host, set_limit, &[machine], &[current + 1]);
                }
            } else if queue == Queue::Graph {
                manager.finish_graph_path(host, n);
            } else {
                manager.finish_path(host, n);
                if complete && manager.paths.contains(&n) {
                    let unit = manager.unit_of(host, n);
                    manager.cancel_auto_paths(host, unit);
                }
            }
        }
        drop(guard);
        // Another callback may have removed this node, or earlier nodes.
        let entries = queue.entries(self);
        if let Some(i) = entries.iter().position(|&id| id == n) {
            entries.remove(i);
            if resume {
                entries.push_back(n);
                return spent;
            }
        }
        self.recycle(host, queue, n);
        spent
    }

    fn update_queue(&mut self, host: &mut dyn PathHost, queue: Queue) {
        let mut revs: i64 = 0;
        while let Some(&n) = queue.entries(self).front() {
            if revs >= STEP_BUDGET || self.active.contains(&n) {
                break;
            }
            revs = revs.wrapping_add(self.advance(host, queue, n, false));
        }
    }

    /// `UpdateAutoPaths`: the graph searches in turn until 32 steps are spent.
    fn update_auto_paths(&mut self, host: &mut dyn PathHost) {
        self.update_queue(host, Queue::Graph);
    }

    /// `UpdatePaths`: the tile searches in turn until 32 steps are spent, then the record's prunes.
    fn update_paths(&mut self, host: &mut dyn PathHost) {
        let time = host.clock().time;
        self.update_queue(host, Queue::Tile);
        let (history, regions) = self.record.due(time);
        if !history && !regions {
            return;
        }
        let clock = host.clock();
        if history {
            self.record.prune_history(clock.time, clock.loading);
        }
        if regions {
            for id in self.record.prune_regions(clock.loading) {
                let unit = host.world_unit(id as u32);
                if unit != 0 {
                    self.cancel_paths(host, unit, true);
                    self.during_callback(|| host.unit_stranded(unit));
                }
            }
        }
    }

    /// `UpdateRegions`: when due and no graph search is queued, the regions rebuilt (again in 0.1 s until done).
    fn update_regions(&mut self, host: &mut dyn PathHost) {
        let time = host.clock().time;
        if self.next_region_time > time || !self.auto_paths.is_empty() {
            return;
        }
        if self.during_callback(|| op(host, EE_PATH_REBUILD, &[], &[])) == 0 {
            self.next_region_time = time.wrapping_add(100);
            return;
        }
        self.updating_regions = false;
    }

    /// `SetRegionUpdates`
    pub fn set_region_updates(&mut self, host: &mut dyn PathHost, on: bool, now: bool) {
        if self.updating_regions == on {
            return;
        }
        if on {
            let clock = host.clock();
            let delay = if now { 1 } else { ee_base::math::um::lrintf(clock.speed * 10000.0) as u32 };
            self.next_region_time = clock.time.wrapping_add(delay);
        }
        self.updating_regions = on;
    }

    /// `Reset`
    pub fn reset(&mut self, host: &mut dyn PathHost) {
        self.during_callback(|| op(host, EE_PATH_BOUNDED_FREE, &[], &[]));
        self.free_paths(host);
        self.free_machines(host);
        self.record = PathRecord::default();
        self.free_nodes(host);
        self.lcc = 0;
        self.next_request_id = 0;
        self.updating_regions = false;
        self.next_region_time = 0;
    }

    /// `Clear` (keeps the prune timers)
    pub fn clear(&mut self, host: &mut dyn PathHost) {
        self.during_callback(|| op(host, EE_PATH_BOUNDED_FREE, &[], &[]));
        self.free_paths(host);
        self.free_machines(host);
        let (h, r) = (self.record.next_history_prune, self.record.next_region_prune);
        self.record = PathRecord { next_history_prune: h, next_region_prune: r, ..PathRecord::default() };
        self.free_nodes(host);
        op(host, EE_PATH_FREE_POOLS, &[], &[]);
    }

    /// `DumpSim`'s lines but the bounded machine's (EE-SIM, TEST ONLY).
    pub fn dump(&self, host: &mut dyn PathHost) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        for (name, list, graph) in [("PATHS", &self.paths, false), ("\nAUTOPATHS", &self.auto_paths, true)] {
            let _ = write!(s, "{} {}:", name, list.len());
            for &n in list {
                let node = *self.node(n);
                let unit = if self.unit_of(host, n) != 0 { node.unit } else { 0 };
                let m = if graph { node.graph_machine } else { node.path_machine };
                let (steps, found) = if m == 0 {
                    (-1, 0)
                } else if graph {
                    (op(host, EE_PATH_GM_STEPS, &[m], &[]), op(host, EE_PATH_GM_FOUND, &[m], &[]))
                } else {
                    (op(host, EE_PATH_TM_STEPS, &[m], &[]), op(host, EE_PATH_TM_FOUND, &[m], &[]))
                };
                let _ = write!(s, " u{}@{},{}/p{}/s{}/f{}", unit, node.tile.0, node.tile.1, node.passes, steps, found);
            }
        }
        let _ = write!(s, "\nPENDING {}:", self.pending.len());
        for p in &self.pending {
            let _ = write!(s, " u{}@{},{}", p.unit, p.x, p.y);
        }
        let _ = writeln!(
            s,
            "\nPATHMANAGER history={} regions={} prunehistory={} pruneregions={} nextrequest={} nextregion={} updating={}",
            self.record.history.len(),
            self.record.regions.len(),
            self.record.next_history_prune,
            self.record.next_region_prune,
            self.next_request_id,
            self.next_region_time,
            self.updating_regions as i32
        );
        s
    }
}

// ---- the saved game

/// One typed value of the file (the layouts below are these in order).
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    U32(u32),
    I32(i32),
    U16(u16),
    Bool(bool),
    F32(f32),
    Bytes(Vec<u8>),
}

/// A typed writer (the C++ file, or a test's list).
pub trait FileOut {
    fn put(&mut self, item: Item);
}

impl FileOut for Vec<Item> {
    fn put(&mut self, item: Item) {
        self.push(item);
    }
}

/// A typed reader: `Err(code)` for the file's error.
pub trait FileIn {
    fn u32(&mut self) -> Result<u32, i32>;
    fn i32(&mut self) -> Result<i32, i32>;
    fn u16(&mut self) -> Result<u16, i32>;
    fn bool(&mut self) -> Result<bool, i32>;
    fn f32(&mut self) -> Result<f32, i32>;
    fn bytes(&mut self, len: usize) -> Result<Vec<u8>, i32>;
}

/// The C++ `FSFile` (ee_base's [`CppFile`]): each typed value as the bytes of its C++ type (the memory and disk
/// files' typed calls write `sizeof(T)` bytes of the value, as these do); a read answers the file's status.
pub struct CFile(pub CppFile);

impl CFile {
    fn get<const N: usize>(&mut self) -> Result<[u8; N], i32> {
        let mut b = [0u8; N];
        match self.0.read_bytes(&mut b).0 {
            0 => Ok(b),
            e => Err(e),
        }
    }
}

impl FileOut for CFile {
    fn put(&mut self, item: Item) {
        match item {
            Item::U32(v) => self.0.write_u32(v),
            Item::I32(v) => self.0.write_u32(v as u32),
            Item::U16(v) => self.0.write_bytes(&v.to_le_bytes()).0,
            Item::Bool(v) => self.0.write_bytes(&[u8::from(v)]).0,
            Item::F32(v) => self.0.write_u32(v.to_bits()),
            Item::Bytes(b) => self.0.write_bytes(&b).0,
        };
    }
}

impl FileIn for CFile {
    fn u32(&mut self) -> Result<u32, i32> {
        let mut v = 0u32;
        match self.0.read_u32(&mut v) {
            0 => Ok(v),
            e => Err(e),
        }
    }
    fn i32(&mut self) -> Result<i32, i32> {
        self.u32().map(|v| v as i32)
    }
    fn u16(&mut self) -> Result<u16, i32> {
        self.get::<2>().map(u16::from_le_bytes)
    }
    fn bool(&mut self) -> Result<bool, i32> {
        self.get::<1>().map(|b| b[0] != 0)
    }
    fn f32(&mut self) -> Result<f32, i32> {
        self.u32().map(f32::from_bits)
    }
    fn bytes(&mut self, len: usize) -> Result<Vec<u8>, i32> {
        let mut b = vec![0u8; len];
        match self.0.read_bytes(&mut b) {
            (0, n) if n as usize == len => Ok(b),
            (0, _) => Err(1),
            (e, _) => Err(e),
        }
    }
}

/// A list of items read back (the tests).
impl FileIn for VecDeque<Item> {
    fn u32(&mut self) -> Result<u32, i32> {
        match self.pop_front() {
            Some(Item::U32(v)) => Ok(v),
            _ => Err(-1),
        }
    }
    fn i32(&mut self) -> Result<i32, i32> {
        match self.pop_front() {
            Some(Item::I32(v)) => Ok(v),
            _ => Err(-1),
        }
    }
    fn u16(&mut self) -> Result<u16, i32> {
        match self.pop_front() {
            Some(Item::U16(v)) => Ok(v),
            _ => Err(-1),
        }
    }
    fn bool(&mut self) -> Result<bool, i32> {
        match self.pop_front() {
            Some(Item::Bool(v)) => Ok(v),
            _ => Err(-1),
        }
    }
    fn f32(&mut self) -> Result<f32, i32> {
        match self.pop_front() {
            Some(Item::F32(v)) => Ok(v),
            _ => Err(-1),
        }
    }
    fn bytes(&mut self, len: usize) -> Result<Vec<u8>, i32> {
        match self.pop_front() {
            Some(Item::Bytes(v)) if v.len() == len => Ok(v),
            _ => Err(-1),
        }
    }
}

fn put_points(w: &mut dyn FileOut, points: &[[i32; 2]]) {
    w.put(Item::U32(points.len() as u32));
    for p in points {
        w.put(Item::I32(p[0]));
        w.put(Item::I32(p[1]));
    }
}

fn get_points(r: &mut dyn FileIn) -> Result<Vec<[i32; 2]>, i32> {
    let count = r.u32()?;
    let mut out = Vec::new();
    for _ in 0..count {
        out.push([r.i32()?, r.i32()?]);
    }
    Ok(out)
}

fn put_bytes(w: &mut dyn FileOut, bytes: &[u8]) {
    w.put(Item::U32(bytes.len() as u32));
    if !bytes.is_empty() {
        w.put(Item::Bytes(bytes.to_vec()));
    }
}

fn get_bytes(r: &mut dyn FileIn) -> Result<Vec<u8>, i32> {
    let len = r.u32()? as usize;
    if len == 0 {
        Ok(Vec::new())
    } else {
        r.bytes(len)
    }
}

/// The running state of `SaveRunningState`: the record, then `mLCC`, `mNextRequestID`, `mNextRegionTime`,
/// `mIsUpdatingRegions`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunningState {
    pub record: PathRecord,
    pub lcc: i32,
    pub next_request_id: i32,
    pub next_region_time: u32,
    pub updating_regions: bool,
}

impl RunningState {
    pub fn write(&self, w: &mut dyn FileOut) {
        for v in self.record.save_words() {
            w.put(Item::U32(v));
        }
        w.put(Item::I32(self.lcc));
        w.put(Item::I32(self.next_request_id));
        w.put(Item::U32(self.next_region_time));
        w.put(Item::Bool(self.updating_regions));
    }

    pub fn read(r: &mut dyn FileIn) -> Result<RunningState, i32> {
        // (a failed read inside the record is the original's kErrorBeyondEnd, whatever the file said)
        let record = PathRecord::load_words(|| r.u32().ok()).ok_or(EE_PATH_ERROR_BEYOND_END)?;
        Ok(RunningState {
            record,
            lcc: r.i32()?,
            next_request_id: r.i32()?,
            next_region_time: r.u32()?,
            updating_regions: r.bool()?,
        })
    }
}

/// `kErrorBeyondEnd`, `LoadRunningState`'s answer for a short record.
pub const EE_PATH_ERROR_BEYOND_END: i32 = 0xa;

/// A path request as the saved game holds it (save 0.277, `EESaveAutoPathRequest`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePathRequestRecord {
    pub from: [i32; 2],
    pub to: [i32; 2],
    pub player: i32,
    pub id: i32,
    pub length: i32,
    pub done: bool,
    pub flags_player: i32,
    pub flags: [bool; 17],
}

/// A request's record and its path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestRecord {
    pub r: EePathRequestRecord,
    pub path: Vec<[i32; 2]>,
}

impl RequestRecord {
    pub fn write(&self, w: &mut dyn FileOut) {
        let r = &self.r;
        for v in [r.from[0], r.from[1], r.to[0], r.to[1], r.player, r.id, r.length] {
            w.put(Item::I32(v));
        }
        w.put(Item::Bool(r.done));
        w.put(Item::I32(r.flags_player));
        for f in r.flags {
            w.put(Item::Bool(f));
        }
        put_points(w, &self.path);
    }

    pub fn read(rd: &mut dyn FileIn) -> Result<RequestRecord, i32> {
        let mut r = EePathRequestRecord {
            from: [rd.i32()?, rd.i32()?],
            to: [rd.i32()?, rd.i32()?],
            player: rd.i32()?,
            id: rd.i32()?,
            length: rd.i32()?,
            done: rd.bool()?,
            flags_player: rd.i32()?,
            ..EePathRequestRecord::default()
        };
        for f in r.flags.iter_mut() {
            *f = rd.bool()?;
        }
        Ok(RequestRecord { r, path: get_points(rd)? })
    }
}

/// A tile search's machine and goal as the saved game holds them (save 0.276; the C++ fills and applies it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePathSavedMachine {
    pub tile: [i32; 2],
    /// `mType`, `mRevs`, `mNumRuns`, `mSteps`, `mMapWidth`, `mMapHeight`, the storage's `mWidth`, `mHeight`
    pub fields: [i32; 8],
    pub check_corners: bool,
    pub found: bool,
    pub start: [i32; 2],
    pub goal: [i32; 2],
    pub rev_limit: i32,
    pub max_revs: i32,
    /// `mSearchFailed`, `mB29`, `mAcceptNearest`, `mB2B`, `mB2C`, `mTookNearest`
    pub flags: [bool; 6],
    /// `mBounds24`, `mGoalBounds`, `mStartBounds`: bottom, left, right, top
    pub bounds: [[i32; 4]; 3],
    pub destination: [i32; 2],
    pub l64: i32,
    pub offset: [f32; 2],
    pub continent: u16,
    pub bounded: bool,
    pub avoid_units: bool,
}

/// The lists a saved search carries beside its record (the C++ fills them through `ee_path_saved_*`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EePathSavedLists {
    pub blocked: Vec<[i32; 2]>,
    pub unit_tiles: Vec<[i32; 2]>,
    pub storage: Vec<u8>,
}

/// A unit's tile search as saved (`SaveSearches`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedSearch {
    pub unit: u32,
    pub tile: [i32; 2],
    /// `mPasses`, `mL04`, `mL20`, `mL24`, `mL28`, `mL2C`
    pub node: [i32; 6],
    pub m: EePathSavedMachine,
    pub lists: EePathSavedLists,
}

impl SavedSearch {
    pub fn write(&self, w: &mut dyn FileOut) {
        let m = &self.m;
        w.put(Item::U32(self.unit));
        w.put(Item::I32(self.tile[0]));
        w.put(Item::I32(self.tile[1]));
        for v in self.node {
            w.put(Item::I32(v));
        }
        w.put(Item::I32(m.tile[0]));
        w.put(Item::I32(m.tile[1]));
        for v in m.fields {
            w.put(Item::I32(v));
        }
        w.put(Item::Bool(m.check_corners));
        w.put(Item::Bool(m.found));
        for v in [m.start[0], m.start[1], m.goal[0], m.goal[1], m.rev_limit, m.max_revs] {
            w.put(Item::I32(v));
        }
        for f in m.flags {
            w.put(Item::Bool(f));
        }
        put_points(w, &self.lists.blocked);
        put_points(w, &self.lists.unit_tiles);
        for b in m.bounds {
            for v in b {
                w.put(Item::I32(v));
            }
        }
        w.put(Item::I32(m.destination[0]));
        w.put(Item::I32(m.destination[1]));
        w.put(Item::I32(m.l64));
        w.put(Item::F32(m.offset[0]));
        w.put(Item::F32(m.offset[1]));
        w.put(Item::U16(m.continent));
        w.put(Item::Bool(m.bounded));
        w.put(Item::Bool(m.avoid_units));
        put_bytes(w, &self.lists.storage);
    }

    pub fn read(r: &mut dyn FileIn) -> Result<SavedSearch, i32> {
        let mut s = SavedSearch { unit: r.u32()?, tile: [r.i32()?, r.i32()?], ..SavedSearch::default() };
        for v in s.node.iter_mut() {
            *v = r.i32()?;
        }
        let m = &mut s.m;
        m.tile = [r.i32()?, r.i32()?];
        for v in m.fields.iter_mut() {
            *v = r.i32()?;
        }
        m.check_corners = r.bool()?;
        m.found = r.bool()?;
        m.start = [r.i32()?, r.i32()?];
        m.goal = [r.i32()?, r.i32()?];
        m.rev_limit = r.i32()?;
        m.max_revs = r.i32()?;
        for f in m.flags.iter_mut() {
            *f = r.bool()?;
        }
        s.lists.blocked = get_points(r)?;
        s.lists.unit_tiles = get_points(r)?;
        let m = &mut s.m;
        for b in m.bounds.iter_mut() {
            for v in b.iter_mut() {
                *v = r.i32()?;
            }
        }
        m.destination = [r.i32()?, r.i32()?];
        m.l64 = r.i32()?;
        m.offset = [r.f32()?, r.f32()?];
        m.continent = r.u16()?;
        m.bounded = r.bool()?;
        m.avoid_units = r.bool()?;
        s.lists.storage = get_bytes(r)?;
        Ok(s)
    }
}

/// The graph search's modifier kinds (`EEGraphModifierKind`; 3..8, the deleted sub groups' route planners, unused).
pub const EE_PATH_MODIFIER_NONE: i32 = 0;
pub const EE_PATH_MODIFIER_STORM_RAIN: i32 = 9;
pub const EE_PATH_MODIFIER_STORM_SNOW: i32 = 10;

/// A graph search's machine, goal and modifier as the saved game holds them (save 0.278).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePathSavedGraph {
    /// `mTile`'s x, y, `mType`, `mRevs`, `mNumRuns`, `mSteps`, `mSector`, `mNodeCount`, `mCount`
    pub machine: [i32; 9],
    pub found: bool,
    /// start x, y, goal x, y, `mPoint38`, `mPoint40`, `mPlayerID`, `mRevLimit`, `mMaxRevs`, `mGoalSector`,
    /// `mStartSector`, `mL70`, the goal unit's id (-1 none), the from and to sub sectors (-1 none)
    pub goal: [i32; 17],
    /// `mSearchFailed`, `mB31`, `mAcceptNearest`, `mB33`, `mB34`, `mTookNearest`
    pub flags: [bool; 6],
    pub path_flags_player: i32,
    pub path_flags: [bool; 17],
    pub modifier: i32,
    pub weights: [f32; 15],
    pub modifier_player: u32,
    pub modifier_enemy: u32,
    pub continents: [u16; 2],
    pub any_continent: bool,
    pub avoid_friendly_blockers: bool,
    pub sub_group: bool,
}

impl EePathSavedGraph {
    fn has_influence(&self) -> bool {
        self.modifier != EE_PATH_MODIFIER_NONE
            && self.modifier != EE_PATH_MODIFIER_STORM_RAIN
            && self.modifier != EE_PATH_MODIFIER_STORM_SNOW
    }
}

/// A graph search as saved (`SaveGraphSearches`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedGraph {
    /// -1 none
    pub unit: i32,
    pub request: Option<RequestRecord>,
    /// the loaded request (one reference, the load's), 0 none
    pub request_object: u64,
    /// `mL04`, tile x, y, `mL20`, `mL24`, `mL28`, `mL2C`, `mPasses`, `mL34`
    pub node: [i32; 9],
    pub g: EePathSavedGraph,
    pub storage: Vec<u8>,
}

impl SavedGraph {
    pub fn write(&self, w: &mut dyn FileOut) {
        let g = &self.g;
        w.put(Item::I32(self.unit));
        w.put(Item::Bool(self.request.is_some()));
        if let Some(r) = &self.request {
            r.write(w);
        }
        for v in self.node {
            w.put(Item::I32(v));
        }
        for v in g.machine {
            w.put(Item::I32(v));
        }
        w.put(Item::Bool(g.found));
        for v in g.goal {
            w.put(Item::I32(v));
        }
        for f in g.flags {
            w.put(Item::Bool(f));
        }
        w.put(Item::I32(g.path_flags_player));
        for f in g.path_flags {
            w.put(Item::Bool(f));
        }
        w.put(Item::I32(g.modifier));
        if g.has_influence() {
            for v in g.weights {
                w.put(Item::F32(v));
            }
            w.put(Item::U32(g.modifier_player));
            w.put(Item::U32(g.modifier_enemy));
            w.put(Item::U16(g.continents[0]));
            w.put(Item::U16(g.continents[1]));
            w.put(Item::Bool(g.any_continent));
            w.put(Item::Bool(g.avoid_friendly_blockers));
            w.put(Item::Bool(g.sub_group));
        }
        put_bytes(w, &self.storage);
    }

    /// The search read (the caller makes its request's object).
    pub fn read(r: &mut dyn FileIn) -> Result<SavedGraph, i32> {
        let unit = r.i32()?;
        let request = if r.bool()? { Some(RequestRecord::read(r)?) } else { None };
        let mut s = SavedGraph { unit, request, ..SavedGraph::default() };
        {
            for v in s.node.iter_mut() {
                *v = r.i32()?;
            }
            let g = &mut s.g;
            for v in g.machine.iter_mut() {
                *v = r.i32()?;
            }
            g.found = r.bool()?;
            for v in g.goal.iter_mut() {
                *v = r.i32()?;
            }
            for f in g.flags.iter_mut() {
                *f = r.bool()?;
            }
            g.path_flags_player = r.i32()?;
            for f in g.path_flags.iter_mut() {
                *f = r.bool()?;
            }
            g.modifier = r.i32()?;
            if g.has_influence() {
                for v in g.weights.iter_mut() {
                    *v = r.f32()?;
                }
                g.modifier_player = r.u32()?;
                g.modifier_enemy = r.u32()?;
                g.continents = [r.u16()?, r.u16()?];
                g.any_continent = r.bool()?;
                g.avoid_friendly_blockers = r.bool()?;
                g.sub_group = r.bool()?;
            }
            s.storage = get_bytes(r)?;
        }
        Ok(s)
    }
}

impl PathManager {
    /// `SaveRunningState`
    pub fn save_running(&self, w: &mut dyn FileOut) {
        RunningState {
            record: self.record.clone(),
            lcc: self.lcc,
            next_request_id: self.next_request_id,
            next_region_time: self.next_region_time,
            updating_regions: self.updating_regions,
        }
        .write(w);
    }

    /// `LoadRunningState`: read now, put back at the loaded game's first tick ([`Self::apply_running`]).
    pub fn load_running(&mut self, r: &mut dyn FileIn) -> i32 {
        match RunningState::read(r) {
            Ok(s) => {
                self.loaded_running = Some(s);
                0
            }
            Err(e) => e,
        }
    }

    /// The loaded running state put back (the first tick).
    pub fn apply_running(&mut self) {
        if let Some(s) = self.loaded_running.take() {
            self.record = s.record;
            self.lcc = s.lcc;
            self.next_request_id = s.next_request_id;
            self.next_region_time = s.next_region_time;
            self.updating_regions = s.updating_regions;
        }
    }

    /// `SaveSearches`: the units' own tile searches (no request, not the bounded machine) that the host can save.
    pub fn save_searches(&self, host: &mut dyn PathHost, w: &mut dyn FileOut) {
        let mut out = Vec::new();
        for &n in &self.paths {
            let node = *self.node(n);
            let unit = self.unit_of(host, n);
            if unit == 0 || node.request != 0 || node.path_machine == 0 {
                continue;
            }
            let mut s = SavedSearch { unit: node.unit, tile: [node.tile.0, node.tile.1], ..SavedSearch::default() };
            s.node = [node.passes, node.l04, node.l20, node.l24, node.l28, node.l2c];
            let (saved, io) = ask(host, EE_PATH_PM_SAVE, &[node.path_machine], &[]);
            if saved != 0 {
                if let PathPayload::SavedMachine(b) = io.payload {
                    s.m = b.0;
                    s.lists = b.1;
                }
                out.push(s);
            }
        }
        w.put(Item::U32(out.len() as u32));
        for s in &out {
            s.write(w);
        }
    }

    /// The units the loaded searches hold ask no path again (their unit's load put them in `mPending`).
    fn drop_pending(&mut self, units: impl Iterator<Item = u32> + Clone) {
        for id in units {
            for p in (0..self.pending.len()).rev() {
                if self.pending[p].unit == id {
                    self.pending.remove(p);
                }
            }
        }
    }

    /// `LoadSearches`: read now, back in `mPaths` at the first tick ([`Self::restore_searches`]).
    pub fn load_searches(&mut self, r: &mut dyn FileIn) -> i32 {
        let count = match r.u32() {
            Ok(c) => c,
            Err(e) => return e,
        };
        let mut searches = Vec::new();
        for _ in 0..count {
            match SavedSearch::read(r) {
                Ok(s) => searches.push(s),
                Err(e) => return e,
            }
        }
        self.drop_pending(searches.iter().map(|s| s.unit).collect::<Vec<_>>().into_iter());
        self.loaded_searches.extend(searches);
        0
    }

    /// The loaded tile searches back at the queue's front (the loaded game's first tick).
    pub fn restore_searches(&mut self, host: &mut dyn PathHost) {
        let searches = std::mem::take(&mut self.loaded_searches);
        let mut restored = Vec::new();
        for s in &searches {
            let unit = host.world_unit(s.unit);
            if unit == 0 {
                continue;
            }
            let map = op(host, EE_PATH_MAP, &[], &[]) as u64;
            if map == 0 {
                continue;
            }
            let machine = self.new_path_machine(host, s.m.fields[0] as i64, map);
            let mut io = EePathIo::default();
            io.h[0] = machine;
            io.h[3] = unit;
            io.payload = PathPayload::SavedMachine(Box::new((s.m, s.lists.clone())));
            let ok = self.during_callback(|| host.call(EE_PATH_PM_LOAD, &mut io));
            if ok == 0 {
                self.release_path_machine(host, machine);
                continue;
            }
            let n = self.new_node(host);
            self.set_unit(host, n, unit);
            let node = self.node_mut(n);
            node.path_machine = machine;
            node.tile = (s.tile[0], s.tile[1]);
            [node.passes, node.l04, node.l20, node.l24, node.l28, node.l2c] = s.node;
            restored.push(n);
        }
        for n in restored.into_iter().rev() {
            self.paths.push_front(n);
        }
    }

    /// `SaveGraphSearches`: the graph searches the host can rebuild.
    pub fn save_graph_searches(&self, host: &mut dyn PathHost, w: &mut dyn FileOut) {
        let mut out = Vec::new();
        for &n in &self.auto_paths {
            let node = *self.node(n);
            if node.graph_machine == 0 {
                continue;
            }
            let mut s = SavedGraph::default();
            let (saved, io) = ask(host, EE_PATH_GM_SAVE, &[node.graph_machine], &[]);
            if saved == 0 {
                continue;
            }
            if let PathPayload::SavedGraph(b) = io.payload {
                s.g = b.0;
                s.storage = b.1;
            }
            let unit = self.unit_of(host, n);
            s.unit = if unit != 0 { node.unit as i32 } else { -1 };
            if node.request != 0 {
                let (_, rio) = ask(host, EE_PATH_REQUEST_SAVE, &[node.request], &[]);
                let r = match rio.payload {
                    PathPayload::RequestRecord(rec) => *rec,
                    _ => RequestRecord::default(),
                };
                s.request = Some(r);
            }
            s.node =
                [node.l04, node.tile.0, node.tile.1, node.l20, node.l24, node.l28, node.l2c, node.passes, node.l34];
            out.push(s);
        }
        w.put(Item::U32(out.len() as u32));
        for s in &out {
            s.write(w);
        }
    }

    /// `LoadGraphSearches`: read now (each request made), resolved at the first tick ([`Self::resolve_graphs`]).
    pub fn load_graph_searches(&mut self, host: &mut dyn PathHost, r: &mut dyn FileIn) -> i32 {
        let mut searches: Vec<SavedGraph> = Vec::new();
        let mut result = 0;
        match r.u32() {
            Ok(count) => {
                for _ in 0..count {
                    match SavedGraph::read(r) {
                        Ok(mut s) => {
                            if let Some(rr) = &s.request {
                                s.request_object = new_request(host, rr);
                            }
                            searches.push(s);
                        }
                        Err(e) => {
                            result = e;
                            break;
                        }
                    }
                }
            }
            Err(e) => result = e,
        }
        if result != 0 {
            for s in &searches {
                if s.request_object != 0 {
                    op(host, EE_PATH_REQUEST_DEREFERENCE, &[s.request_object], &[]);
                }
            }
            return result;
        }
        self.drop_pending(
            searches.iter().filter(|s| s.unit != -1).map(|s| s.unit as u32).collect::<Vec<_>>().into_iter(),
        );
        for s in &self.loaded_graphs {
            // (a load that never reached its first tick)
            if s.request_object != 0 {
                op(host, EE_PATH_REQUEST_DEREFERENCE, &[s.request_object], &[]);
            }
        }
        self.loaded_graphs = searches;
        self.during_callback(|| op(host, EE_PATH_QUEUE_RESOLVE, &[], &[]));
        0
    }

    /// The loaded game's first tick (after the owners' own fix-ups): each loaded graph search back at the queue's
    /// front, its request given to the owner that waited for it; the owners whose search could not be rebuilt ask
    /// again.
    pub fn resolve_graphs(&mut self, host: &mut dyn PathHost) {
        let searches = std::mem::take(&mut self.loaded_graphs);
        self.during_callback(|| op(host, EE_PATH_AWAIT, &[], &[0]));
        let mut restored = Vec::new();
        for s in &searches {
            let subsectors = op(host, EE_PATH_SUB_SECTORS, &[], &[]);
            let request = s.request_object;
            let request_id = if request != 0 { s.request.as_ref().map_or(0, |r| r.r.id) } else { 0 };
            let owner =
                request != 0 && self.during_callback(|| op(host, EE_PATH_AWAIT, &[], &[1, request_id as i64])) != 0;
            let resolve = |host: &mut dyn PathHost, id: i32| -> u64 {
                if id == -1 {
                    0
                } else {
                    host.world_unit(id as u32)
                }
            };
            let unit = resolve(host, s.unit);
            let goal_unit = resolve(host, s.g.goal[14]);
            let sector_ok =
                |host: &mut dyn PathHost, id: i32| id == -1 || op(host, EE_PATH_SUB_SECTOR, &[], &[id as i64]) != 0;
            let mut ok = (s.unit == -1 || unit != 0)
                && (s.g.goal[14] == -1 || goal_unit != 0)
                && s.g.machine[7] as i64 == subsectors + 1
                && sector_ok(host, s.g.goal[15])
                && sector_ok(host, s.g.goal[16]);
            let mut modifier = None;
            if ok && s.g.modifier != EE_PATH_MODIFIER_NONE {
                modifier = crate::astar::modifier_obj::from_saved(&s.g);
                ok = modifier.is_some();
            }
            let mut machine = 0;
            if ok {
                machine = self.new_graph_machine(host, s.g.machine[2] as i64);
                let mut io = EePathIo::default();
                io.h[0] = machine;
                io.h[2] = crate::astar::modifier_obj::handle_of(modifier.as_ref());
                io.h[3] = goal_unit;
                io.payload = PathPayload::SavedGraph(Box::new((s.g, s.storage.clone())));
                ok = self.during_callback(|| host.call(EE_PATH_GM_LOAD, &mut io)) != 0;
            }
            if ok {
                let n = self.new_node(host);
                self.set_request(host, n, request);
                self.set_unit(host, n, unit);
                let node = self.node_mut(n);
                node.graph_machine = machine;
                let v = s.node;
                node.l04 = v[0];
                node.tile = (v[1], v[2]);
                node.l20 = v[3];
                node.l24 = v[4];
                node.l28 = v[5];
                node.l2c = v[6];
                node.passes = v[7];
                node.l34 = v[8];
                restored.push(n);
            } else if machine != 0 {
                self.release_graph_machine(host, machine);
            }
            // the maker's reference
            drop(modifier);
            if unit != 0 && !ok {
                // (as the load did before 0.278)
                self.request_pending_path(host, unit, (s.node[1], s.node[2]));
            }
            if request != 0 {
                if ok && owner {
                    // the owner takes the load's reference
                    self.during_callback(|| op(host, EE_PATH_AWAIT, &[request], &[2, request_id as i64]));
                } else {
                    op(host, EE_PATH_REQUEST_DEREFERENCE, &[request], &[]);
                }
            }
        }
        for n in restored.into_iter().rev() {
            self.auto_paths.push_front(n);
        }
        self.during_callback(|| op(host, EE_PATH_AWAIT, &[], &[3]));
    }
}

/// A loaded request (`EELoadAutoPathRequest`'s object).
fn new_request(host: &mut dyn PathHost, r: &RequestRecord) -> u64 {
    let mut io = EePathIo { payload: PathPayload::RequestRecord(Box::new(r.clone())), ..Default::default() };
    host.call(EE_PATH_REQUEST_LOAD, &mut io) as u64
}

// ---- the game's manager

/// Only the game's unit registry and alternate terrain maps need game callbacks.
#[derive(Clone, Copy, Debug)]
pub struct PathServices {
    pub lookup_unit: fn(u32) -> u64,
    pub closest_tile: fn(u64, ee_base::math::types::Ge3DPoint) -> (i32, i32),
}

impl PathHost for PathServices {
    fn endpoints(&self, map: u64, tiles: [(i32, i32); 2]) -> Endpoints {
        // Both current-map lookups are pure. The alternate-map callback may
        // re-enter the simulation, so call it after releasing the borrow.
        read_world(|world| {
            let current = world.map();
            let handle = current.map_or(0, |m| m.as_handle());
            if map != 0 && map != handle {
                return None;
            }
            Some(Endpoints {
                map: handle,
                tiles: current.map_or(tiles, |m| tiles.map(|tile| crate::astar::pm_apply::clamp(m, tile))),
            })
        })
        .unwrap_or_else(|| Endpoints {
            map,
            tiles: tiles.map(|tile| (self.closest_tile)(map, crate::astar::pm_apply::tile_center(tile))),
        })
    }

    fn clock(&self) -> PathClock {
        let token = crate::astar::world_view::token();
        crate::world::WorldView::global(&token).map_or_else(PathClock::default, |w| PathClock {
            time: w.game_time() as u32,
            speed: w.game_speed(),
            loading: w.loading_saved_game(),
        })
    }

    fn world_unit(&self, id: u32) -> u64 {
        let handle = (self.lookup_unit)(id);
        read_world(|w| {
            crate::world::UnitView::from_world_handle(w, handle).filter(|u| u.is_complex()).map_or(0, |u| u.handle())
        })
    }

    fn unit_stranded(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            let player = read_world(|w| {
                crate::world::UnitView::from_world_handle(w, unit)
                    .and_then(|u| u.player_in(w))
                    .map_or(0, |p| p.handle())
            });
            crate::units::player_kind::unit_stranded(player, unit);
        }
        #[cfg(test)]
        let _ = unit;
    }

    fn call(&mut self, op: i32, io: &mut EePathIo) -> i64 {
        let mut raw = |op: i32, io: &mut EePathIo| crate::astar::pm_host::answer(op, io, self).unwrap_or(0);
        // the searches' operations are the Rust searches'; the rest is the host's
        if let Some(r) = crate::astar::path_search::intercept(op, io, &mut raw) {
            return r;
        }
        if let Some(r) = crate::astar::graph_search::intercept(op, io, &mut raw) {
            return r;
        }
        raw(op, io)
    }
}

/// The simulation owns the queues. A running call takes them out of this
/// slot, returning them temporarily when the host can call the manager back.
type ManagerSlot = Mutex<Option<PathManager>>;

#[derive(Clone, Debug)]
pub(crate) struct Installed {
    slot: Arc<ManagerSlot>,
    services: PathServices,
}

/// Keep the first host registered for this world.
pub fn install(services: PathServices) {
    write_world(|world| {
        world.path_manager.get_or_insert_with(|| Installed {
            services,
            slot: Arc::new_cyclic(|owner| {
                Mutex::new(Some(PathManager { owner: owner.clone(), ..PathManager::default() }))
            }),
        });
    });
}

/// Restore the queues even if a host callback unwinds.
struct Running<'a> {
    slot: &'a ManagerSlot,
    manager: PathManager,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.slot.lock().unwrap() = Some(std::mem::take(&mut self.manager));
    }
}

struct Published<'a> {
    slot: &'a ManagerSlot,
    caller: &'a mut PathManager,
}

impl Drop for Published<'_> {
    fn drop(&mut self) {
        *self.caller = self.slot.lock().unwrap().take().expect("nested path call returned its manager");
    }
}

impl PathManager {
    /// Give nested calls the live queues, then resume with their changes.
    /// No world borrow, lock or reference to a queue crosses the callback.
    fn during_callback<R>(&mut self, body: impl FnOnce() -> R) -> R {
        let Some(slot) = self.owner.upgrade() else { return body() };
        *slot.lock().unwrap() = Some(std::mem::take(self));
        let _published = Published { slot: &slot, caller: self };
        body()
    }
}

/// Run a manager operation without holding a world borrow across host calls.
pub(crate) fn with_manager<R>(body: impl FnOnce(&mut PathManager, &mut dyn PathHost) -> R) -> Option<R> {
    let mut installed = read_world(|world| world.path_manager.clone())?;
    let manager = installed.slot.lock().unwrap().take()?;
    let mut running = Running { slot: &installed.slot, manager };
    Some(body(&mut running.manager, &mut installed.services))
}

/// Bounded queries only need the host. Leave the manager available to callbacks.
#[cfg(not(test))]
pub(crate) fn with_path_host<R>(body: impl FnOnce(&mut dyn PathHost) -> R) -> Option<R> {
    let mut services = read_world(|world| world.path_manager.as_ref().map(|owner| owner.services))?;
    Some(body(&mut services))
}

/// The game's manager's bounded machine handle (0 for none).
#[cfg(not(test))]
fn bounded() -> u64 {
    crate::astar::path_search::bounded_handle()
}

/// One of the manager's calls with its inputs (the C++ `EEPathManager` entry points): tiles as `(x, y)`, units,
/// requests, flags and modifiers as their handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCall {
    Update,
    Reset,
    Clear,
    FreePaths,
    RequestPendingPaths,
    SetRegionUpdates {
        on: bool,
        now: bool,
    },
    CancelPaths {
        unit: u64,
        auto_paths: bool,
    },
    CancelAutoPathRequest {
        request: u64,
    },
    CompletePath {
        unit: u64,
    },
    CompleteAutoPath {
        request: u64,
    },
    HasAutoPath {
        unit: u64,
    },
    IsPathDone {
        unit: u64,
    },
    /// `GetPathGoal`
    PathGoal {
        unit: u64,
    },
    /// `RequestPath`: `flags` an `EECPASGFlags`
    RequestPath {
        player: i64,
        from: (i32, i32),
        to: (i32, i32),
        flags: crate::astar::request::EePathAsgFlags,
        kind: i64,
        revs: i64,
        modifier: u64,
        unlimited: bool,
    },
    RequestUnitPath {
        unit: u64,
        from: (i32, i32),
        to: (i32, i32),
        unlimited: bool,
        revs: i64,
        graph: bool,
        modifier: u64,
        arg8: bool,
    },
    /// `AddPending`: unit id `unit` waits for the map to ask its path to `tile`
    AddPending {
        unit: u32,
        tile: (i32, i32),
    },
    /// the loaded running state put back (the loaded game's first tick)
    ApplyRunning,
    /// the loaded graph searches back in their queue (the loaded game's first tick)
    ResolveGraphs,
    /// the loaded tile searches back in their queue (the loaded game's first tick)
    RestoreSearches,
}

/// A call's answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathReply {
    Done,
    /// `HasAutoPath`, `IsPathDone`
    Flag(bool),
    /// `GetPathGoal`: the goal tile of the unit's queued tile search
    Goal(Option<(i32, i32)>),
    /// `RequestPath`: the request (one reference, the caller's)
    Request(u64),
}

impl PathReply {
    /// The answer of `HasAutoPath` or `IsPathDone` (false for the others).
    pub fn flag(self) -> bool {
        matches!(self, PathReply::Flag(true))
    }

    /// The request of `RequestPath` (0 for the others).
    pub fn request(self) -> u64 {
        match self {
            PathReply::Request(r) => r,
            _ => 0,
        }
    }
}

impl PathManager {
    /// One call's body.
    fn run(&mut self, host: &mut dyn PathHost, c: PathCall) -> PathReply {
        use PathCall as C;
        match c {
            C::Update => self.update(host),
            C::Reset => self.reset(host),
            C::Clear => self.clear(host),
            C::FreePaths => self.free_paths(host),
            C::RequestPendingPaths => self.request_pending_paths(host),
            C::SetRegionUpdates { on, now } => self.set_region_updates(host, on, now),
            C::CancelPaths { unit, auto_paths } => self.cancel_paths(host, unit, auto_paths),
            C::CancelAutoPathRequest { request } => self.cancel_auto_path_request(host, request),
            C::CompletePath { unit } => self.complete_path(host, unit),
            C::CompleteAutoPath { request } => self.complete_auto_path(host, request),
            C::HasAutoPath { unit } => return PathReply::Flag(self.has_auto_path(host, unit)),
            C::IsPathDone { unit } => return PathReply::Flag(self.is_path_done(host, unit)),
            C::PathGoal { unit } => return PathReply::Goal(self.path_goal(host, unit)),
            C::RequestPath { player, from, to, flags, kind, revs, modifier, unlimited } => {
                return PathReply::Request(
                    self.request_path(host, player, from, to, flags, kind, revs, modifier, unlimited),
                )
            }
            C::RequestUnitPath { unit, from, to, unlimited, revs, graph, modifier, arg8 } => {
                self.request_unit_path(host, unit, from, to, unlimited, revs, graph, modifier, arg8)
            }
            C::AddPending { unit, tile } => self.pending.push(Pending { unit, x: tile.0, y: tile.1 }),
            C::ApplyRunning => self.apply_running(),
            C::ResolveGraphs => self.resolve_graphs(host),
            C::RestoreSearches => self.restore_searches(host),
        }
        PathReply::Done
    }
}

/// The game's manager's call `c` in its PMRQ scope; [`PathReply::Done`] before the manager is made.
pub fn call(c: PathCall) -> PathReply {
    with_manager(|m, host| {
        let scope = crate::astar::pm_capture::open_call(m, host, &c);
        let r = m.run(host, c);
        if scope {
            crate::astar::pm_capture::close_call(m, host, &c, &r);
        }
        r
    })
    .unwrap_or(PathReply::Done)
}

/// The saved game's parts of the manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedPart {
    /// the running state
    Running,
    /// the tile searches
    Searches,
    /// the graph searches
    GraphSearches,
}

/// Writes the game's manager's part `part` into the saved game's file.
pub fn save_part(part: SavedPart, file: CppFile) {
    let mut file = CFile(file);
    with_manager(|m, host| match part {
        SavedPart::Running => m.save_running(&mut file),
        SavedPart::Searches => m.save_searches(host, &mut file),
        SavedPart::GraphSearches => m.save_graph_searches(host, &mut file),
    });
}

/// Reads the game's manager's part `part` from the C++ file; the file's error when it fails. A loaded running
/// state and tile searches go back at the loaded game's first tick.
pub fn load_part(part: SavedPart, file: CppFile) -> Result<(), i32> {
    let mut file = CFile(file);
    let r = with_manager(|m, host| match part {
        SavedPart::Running => m.load_running(&mut file),
        SavedPart::Searches => m.load_searches(&mut file),
        SavedPart::GraphSearches => m.load_graph_searches(host, &mut file),
    })
    .unwrap_or(-1);
    if r != 0 {
        return Err(r);
    }
    match part {
        SavedPart::Running => (crate::host::game().ee_path_after_load)(after_load_running),
        SavedPart::Searches => (crate::host::game().ee_path_after_load)(after_load_searches),
        SavedPart::GraphSearches => {}
    }
    Ok(())
}

fn after_load_running() {
    call(PathCall::ApplyRunning);
}

fn after_load_searches() {
    call(PathCall::RestoreSearches);
}

/// The dumps of the game's manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathDump {
    /// `DumpSim`
    Sim,
    /// `DumpOutOfSynch`
    OutOfSynch,
}

#[cfg(test)]
#[path = "pm_tests.rs"]
mod tests;

/// A dump's text (empty before the manager is made).
#[cfg(not(test))]
pub fn dump_text(dump: PathDump) -> String {
    let bounded = bounded();
    with_manager(|m, host| match dump {
        PathDump::Sim => m.dump(host) + &dump_bounded(bounded),
        PathDump::OutOfSynch => m.dump_out_of_synch(host),
    })
    .unwrap_or_default()
}

/// `DumpSim`'s last line: the bounded machine (0 for none) and its storage's digest.
#[cfg(not(test))]
fn dump_bounded(bounded: u64) -> String {
    let i = if bounded == 0 {
        crate::astar::path_search::EeAStarPathSearchInfo { storage_hash: 2_166_136_261, ..Default::default() }
    } else {
        crate::astar::path_search::path_search_info(bounded, true)
    };
    let mut s = format!("BOUNDED {} bytes={} hash={:08x}", i32::from(bounded != 0), i.storage_len, i.storage_hash);
    if bounded != 0 {
        s += &format!(
            " size={},{} map={},{} found={}",
            i.width,
            i.height,
            i.map_width,
            i.map_height,
            i32::from(i.found)
        );
    }
    s + "
"
}

impl PathManager {
    /// `DumpOutOfSynch`: the sub sectors (last first, the first not), then the tile and graph searches queued.
    pub fn dump_out_of_synch(&self, host: &mut dyn PathHost) -> String {
        use std::fmt::Write;
        const P: &str = "OUT OF SYNCH DUMP:";
        let mut s = format!(
            "{P} Pathfinding Information
{P}----------------------------------
"
        );
        let subs: &[u64] = match crate::astar::world_view::cm() {
            Some(r) => &r.tables().tables[crate::astar::cm::EeAStarCmTable::PathSubSectors as usize],
            None => &[],
        };
        let _ = writeln!(s, "{P} Path SubSectors: {}", subs.len());
        for k in (1..subs.len()).rev() {
            if let Some((id, loc)) = crate::astar::objects::with_sub(subs[k], |sub, _| (sub.id, sub.location)) {
                let _ = writeln!(s, "{P} PathSubSector[{id}] with center point: {},{}", loc.x, loc.y);
            }
        }
        let queued = self.queued();
        for q in 0..2u32 {
            let count = queued.iter().filter(|e| e.queue == q).count();
            let _ = writeln!(s, "{P} {} In progress: {count}", if q == 0 { "Paths" } else { "Graphs" });
            for (k, e) in queued.iter().filter(|e| e.queue == q).enumerate() {
                let unit =
                    if e.unit == EE_PATH_NO_UNIT { 0 } else { op(host, EE_PATH_UNIT_RESOLVE, &[], &[e.unit as i64]) };
                let id = if unit == 0 { 0 } else { op(host, EE_PATH_UNIT_ID, &[unit as u64], &[]) };
                let _ = writeln!(s, "{P}");
                let (queue, what) = if q == 0 { ("Paths", "Path") } else { ("AutoPaths", "AutoPath") };
                let _ = writeln!(s, "{P} {queue} Queue[{k}]: ");
                let _ =
                    writeln!(s, "{P} {what} for Unit: {id} to ({},{}) has been queued {} time.", e.x, e.y, e.passes);
                if e.machine == 0 {
                    continue;
                }
                if q == 0 {
                    let i = crate::astar::path_search::path_search_info(e.machine, false);
                    let _ = writeln!(
                        s,
                        "{P} Revs completed: {}. Tile Cap is: {} Pathfinder Type is: {}",
                        i.revs, i.max_revs, i.machine_type
                    );
                } else {
                    let i = crate::astar::graph_search::graph_search_info(e.machine);
                    let _ = writeln!(s, "{P} Revs completed: {}. Tile Cap is: {}", i.revs, i.max_revs);
                }
            }
        }
        s
    }
}
