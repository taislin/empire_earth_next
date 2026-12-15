//! The path manager's graph searches whole (`EEAIAStarGraphMachine<EEAIAStarGraphStorage, EEAIAStarPathGraphGoal,
//! EEAIPathSubSector>`, its `EEGraphPathMachine`): the machine's members, the node storage and the goal (with
//! `EEAIAStarGraphGoalBase`) as one Rust object over the sub sectors (the C++ objects, by their graph handle:
//! `EEAIPathSubSector*` is its own `AStarGraphableObjectBase*`). The search owns the goal and the immutable
//! route planner settings. Host unit and sub-sector handles stay opaque.
//!
//! GraphWorld supplies live sub-sector facts to the search. Hooks record events in the original order.

use crate::astar::continent_grid::EePoint;
use crate::astar::flood::capture_graph_storage;
use crate::astar::graph::{self, GraphHost, GraphKind, GraphMachineState, GraphNodeView, GraphStorage, Obj};
use crate::astar::modifier_obj::{self, Kind};
use crate::astar::pm::*;
use crate::astar::search_note::*;
use crate::astar::world_view::{read_world, write_world};
use std::collections::BTreeMap;

const KIND_GATE: i64 = 0xe;
/// The goal's flags (`mSearchFailed`, `mB31`, `mAcceptNearest`, `mB33`, `mB34`, `mTookNearest`).
const FAILED: usize = 0;
const ACCEPT_NEAREST: usize = 2;
const TOOK_NEAREST: usize = 5;

/// `EEAIAStarPathGraphGoal`'s members with its base's.
#[derive(Clone, Copy, Debug)]
pub struct EeAStarGraphGoalRec {
    /// `mStartTile`, `mGoalTile`
    pub start: EePoint,
    pub goal: EePoint,
    pub player_id: i32,
    /// `mRevLimit`, `mMaxRevs` (-1: none)
    pub rev_limit: i32,
    pub max_revs: i32,
    pub goal_sector: i32,
    pub start_sector: i32,
    /// `mSearchFailed`, `mB31`, `mAcceptNearest`, `mB33`, `mB34`, `mTookNearest`
    pub flags: [bool; 6],
    pub point38: EePoint,
    /// the goal sub sector's sector center (`Prepare`)
    pub point40: EePoint,
    /// Referenced unit handle, or zero.
    pub unit: u64,
    /// `mFrom`, `mTo` (`EEAIPathSubSector*`)
    pub from: Obj,
    pub to: Obj,
    /// `mPathFlags` (`EECPASGFlags`: the player, the passable sub sector kinds)
    pub flags_player: i32,
    pub path_flags: [bool; 17],
    pub l70: i32,
}

impl EeAStarGraphGoalRec {
    pub(crate) fn new() -> EeAStarGraphGoalRec {
        EeAStarGraphGoalRec {
            start: EePoint::default(),
            goal: EePoint::default(),
            player_id: 0,
            rev_limit: -1,
            max_revs: -1,
            goal_sector: 0,
            start_sector: 0,
            flags: [false; 6],
            point38: EePoint::default(),
            point40: EePoint::default(),
            unit: 0,
            from: 0,
            to: 0,
            flags_player: 0,
            path_flags: [false; 17],
            l70: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SubSector {
    pub id: i32,
    pub kind: i64,
    pub neighbors: u32,
    pub center: (i32, i32),
    pub links: usize,
    pub sector: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct GraphEnd {
    pub tile: (i32, i32),
    pub handle: Obj,
    pub center: EePoint,
    pub id: i32,
}

pub trait GraphWorld {
    fn sector_count(&self) -> usize;
    fn object(&self, id: i32) -> Obj;
    fn sector(&self, obj: Obj) -> SubSector;
    fn neighbor(&self, obj: Obj, index: u32) -> Obj;
    fn is_neighbor(&self, obj: Obj, other: Obj) -> bool;
    fn reference(&mut self, unit: u64, add: bool);
    fn unit_id(&self, unit: u64) -> u32;
    fn terrain_flags(&self, unit: u64) -> Option<[bool; 17]>;
    fn endpoints(&self, tiles: [(i32, i32); 2]) -> [GraphEnd; 2];
    fn graph_cost(&self, unit: u64, tiles: [(i32, i32); 2]) -> (i64, usize, u32);
    fn apply_path(&mut self, unit: u64, request: u64, ids: &[i32], start: Obj);
}

/// One graph search.
#[derive(Debug)]
pub struct GraphSearch {
    notes: Notes,
    pub machine_type: i32,
    /// `mNodeCount`
    node_count: i32,
    st: GraphStorage,
    pub m: GraphMachineState,
    goal: EeAStarGraphGoalRec,
    modifier: Option<Kind>,
}

struct Hooks<'a> {
    notes: &'a Notes,
    m: &'a mut GraphMachineState,
    goal: &'a mut EeAStarGraphGoalRec,
    modifier: Option<&'a Kind>,
    world: &'a mut dyn GraphWorld,
}

impl Hooks<'_> {
    fn g(&self) -> EeAStarGraphGoalRec {
        *self.goal
    }
    fn id(&mut self, o: Obj) -> i32 {
        self.world.sector(o).id
    }
}

impl GraphHost for Hooks<'_> {
    fn start_object(&mut self) -> Obj {
        let from = self.g().from;
        let id = if from != 0 { self.id(from) } else { -1 };
        self.notes.answer(EV_GRAPH_START, [0, 0, 0, 0, 0], id);
        from
    }
    fn goal_id(&mut self) -> i32 {
        let to = self.g().to;
        // `mTo->GetID()`: an unsigned short
        i32::from(self.id(to) as u16)
    }
    fn estimate(&mut self, from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> i32 {
        let e = from_x
            .wrapping_sub(to_x)
            .wrapping_abs()
            .wrapping_add(from_y.wrapping_sub(to_y).wrapping_abs())
            .wrapping_mul(10);
        self.notes.answer(EV_GRAPH_ESTIMATE, [from_x, from_y, to_x, to_y, 0], e)
    }
    fn is_goal_node(&mut self, node: Option<&GraphNodeView>) -> bool {
        let g = self.g();
        let result = match node {
            None => true,
            Some(n) => {
                let to = g.to;
                if n.object == to {
                    true
                } else {
                    let s = self.world.sector(n.object);
                    if s.center.0.wrapping_sub(g.point40.x).wrapping_abs() <= 1
                        && s.center.1.wrapping_sub(g.point40.y).wrapping_abs() <= 1
                        && self.world.is_neighbor(n.object, to)
                    {
                        let kind = self.world.sector(to).kind;
                        !g.path_flags[kind as usize]
                    } else {
                        false
                    }
                }
            }
        };
        self.notes.flag(EV_GRAPH_GOAL_NODE, [node.map_or(-1, |n| n.index), 0, 0, 0, 0], result)
    }
    fn object_id(&mut self, object: Obj) -> i32 {
        self.id(object)
    }
    fn num_neighbors(&mut self, object: Obj) -> u32 {
        self.world.sector(object).neighbors
    }
    fn neighbor(&mut self, object: Obj, i: u32) -> Obj {
        self.world.neighbor(object, i)
    }
    fn graph_location(&mut self, object: Obj) -> (i32, i32) {
        self.world.sector(object).center
    }
    fn can_enter(&mut self, neighbor: Obj, from: Obj) -> bool {
        let g = self.g();
        let result = if let Some(m) = self.modifier {
            m.graph_can_enter(&g, neighbor as u64, from as u64)
        } else {
            // AcceptNeighbor: a passable kind (or a gate open to the player), then a passable link from `from`
            let s = self.world.sector(neighbor);
            let pass = g.path_flags[s.kind as usize];
            let links = from != 0 && s.links > 0;
            if (!pass && s.kind == KIND_GATE) || (pass && links) {
                read_world(|world| {
                    let areas = world.areas();
                    let Some(dest) = areas.sub_object(neighbor as u64) else { return pass };
                    (pass
                        || crate::astar::sub_sector_pass::GateCheck::Path.allows(
                            world,
                            dest,
                            crate::ids::PlayerId::from_index(g.player_id as usize),
                        ))
                        && (!links || modifier_obj::has_passable_link(areas, &g.path_flags, &dest.rec, from as u64))
                })
            } else {
                pass
            }
        };
        let (n, f) = (self.id(neighbor), self.id(from));
        self.notes.flag(EV_GRAPH_ENTER, [n, f, 0, 0, 0], result)
    }
    fn step_cost(&mut self, parent: &GraphNodeView, object: Obj) -> i32 {
        let cost = if let Some(m) = self.modifier {
            m.graph_cost(parent.object as u64, object as u64)
        } else {
            // the default: 1 inside one sector, else 10 straight or 14 diagonal between the sectors' centers
            let (a, b) = (self.world.sector(parent.object), self.world.sector(object));
            if a.sector != b.sector {
                if a.center.0 == b.center.0 || a.center.1 == b.center.1 {
                    10
                } else {
                    14
                }
            } else {
                1
            }
        };
        let id = self.id(object);
        self.notes.answer(EV_GRAPH_COST, [parent.index, id, 0, 0, 0], cost)
    }
    fn search_done(&mut self, current: Option<&GraphNodeView>, has_open: bool) {
        let mut g = self.g();
        let mut found = false;
        match current {
            None => {
                if !has_open {
                    g.flags[FAILED] = true;
                    g.flags[TOOK_NEAREST] = g.flags[ACCEPT_NEAREST];
                }
            }
            Some(n) => {
                if n.x.wrapping_sub(g.goal.x).wrapping_abs() <= 1 && n.y.wrapping_sub(g.goal.y).wrapping_abs() <= 1 {
                    g.flags[FAILED] = false;
                    g.flags[TOOK_NEAREST] = g.flags[ACCEPT_NEAREST];
                    found = n.index == g.start_sector;
                }
            }
        }
        if !g.flags[FAILED] {
            g.flags[FAILED] = !found && self.m.revs >= g.max_revs;
        }
        self.goal.flags[FAILED] = g.flags[FAILED];
        self.goal.flags[TOOK_NEAREST] = g.flags[TOOK_NEAREST];
        self.notes.answer(
            EV_GRAPH_SEARCH_DONE,
            [i32::from(g.flags[FAILED]), i32::from(g.flags[TOOK_NEAREST]), 0, 0, 0],
            0,
        );
    }
    fn search_failed(&mut self) -> bool {
        self.g().flags[FAILED]
    }
    fn rev_limit(&mut self) -> i32 {
        self.g().rev_limit
    }
    fn max_revs(&mut self) -> i32 {
        self.g().max_revs
    }
    fn start_tile(&mut self) -> (i32, i32) {
        let g = self.g();
        (g.start.x, g.start.y)
    }
    fn goal_tile(&mut self) -> (i32, i32) {
        let g = self.g();
        (g.goal.x, g.goal.y)
    }
    fn state(&mut self) -> GraphMachineState {
        *self.m
    }
    fn set_state(&mut self, state: &GraphMachineState) {
        *self.m = *state;
    }
}

impl GraphSearch {
    /// `new EEGraphPathMachine(type, node count)`
    pub fn new(machine_type: i32, node_count: i32) -> GraphSearch {
        GraphSearch {
            notes: Default::default(),
            machine_type,
            node_count,
            st: GraphStorage::new(GraphKind::Hashed),
            m: GraphMachineState::default(),
            goal: EeAStarGraphGoalRec::new(),
            modifier: None,
        }
    }

    pub fn goal(&self) -> EeAStarGraphGoalRec {
        self.goal
    }
    fn goal_mut(&mut self) -> &mut EeAStarGraphGoalRec {
        &mut self.goal
    }

    /// The machine's dtor: the goal's (its unit and its route planner released).
    pub fn destroy(mut self, world: &mut dyn GraphWorld) {
        self.set_unit(world, 0);
        self.release_modifier();
    }

    pub fn set_unit(&mut self, world: &mut dyn GraphWorld, unit: u64) {
        let old = self.goal.unit;
        if unit == old {
            return;
        }
        if old != 0 {
            world.reference(old, false);
        }
        self.goal.unit = unit;
        if unit != 0 {
            world.reference(unit, true);
        }
    }

    pub fn release_modifier(&mut self) {
        self.modifier = None;
    }

    pub fn set_modifier(&mut self, modifier: u64) {
        self.release_modifier();
        self.modifier = modifier_obj::graph_planner(modifier);
    }

    /// The goal's `Reset` (its base's, the unit and planner released, the ends and flags cleared).
    fn goal_reset(&mut self, world: &mut dyn GraphWorld) {
        {
            let g = self.goal_mut();
            g.start = EePoint::default();
            g.goal = EePoint::default();
            g.max_revs = -1;
            g.rev_limit = -1;
            g.goal_sector = 0;
            g.start_sector = 0;
            g.player_id = 0;
            g.flags = [false; 6];
        }
        self.set_unit(world, 0);
        self.release_modifier();
        let g = self.goal_mut();
        g.l70 = 0;
        g.from = 0;
        g.to = 0;
        g.path_flags = [false; 17];
        g.flags_player = 0;
    }

    /// The machine's `Reset` (the nodes; the goal's; `mFound` stays).
    pub fn reset(&mut self, world: &mut dyn GraphWorld) {
        self.st.reset_nodes();
        self.goal_reset(world);
    }

    /// `Run()` with the capture's record (ASGR); returns `mFound`.
    pub fn run(&mut self, world: &mut dyn GraphWorld) -> bool {
        let mut cap = CaptureRun::begin(&self.notes);
        let g = self.goal();
        if cap.on() {
            cap.i32(self.machine_type);
            cap.bool(self.m.found);
            cap.bool(g.flags[ACCEPT_NEAREST]);
            cap.i32(g.start.x);
            cap.i32(g.start.y);
            cap.i32(g.goal.x);
            cap.i32(g.goal.y);
            cap.i32(g.start_sector);
            cap.i32(g.goal_sector);
            cap.i32(g.player_id);
            cap.i32(g.rev_limit);
            cap.i32(g.max_revs);
            cap.i32(self.node_count);
        }
        let fresh = !self.m.found;
        if fresh {
            self.m.num_runs = 0;
            self.m.revs = 0;
            self.st.init(self.node_count);
            // Prepare: the unit's terrain flags, the goal sub sector's sector center
            let unit = self.goal.unit;
            let to = self.goal.to;
            if unit != 0 {
                if let Some(flags) = world.terrain_flags(unit) {
                    self.goal.path_flags = flags;
                }
            }
            let center = world.sector(to).center;
            self.goal.point40 = EePoint { x: center.0, y: center.1 };
        }
        {
            let mut hooks = Hooks {
                notes: &self.notes,
                m: &mut self.m,
                goal: &mut self.goal,
                modifier: self.modifier.as_ref(),
                world: &mut *world,
            };
            if fresh {
                graph::start(&mut self.st, &mut hooks);
            }
            graph::expand(&mut self.st, &mut hooks);
        }
        if cap.on() {
            let g = self.goal();
            cap.bool(self.m.found);
            cap.i32(self.m.revs);
            cap.i32(self.m.steps);
            cap.i32(self.m.num_runs);
            cap.i32(self.m.tile_x);
            cap.i32(self.m.tile_y);
            cap.i32(self.m.sector);
            cap.bool(g.flags[FAILED]);
            cap.bool(g.flags[TOOK_NEAREST]);
            capture_graph_storage(&mut cap, &self.st);
        }
        cap.commit(TAG_GRAPH_RUN, &self.notes);
        self.m.found
    }

    /// The found path's node indices (`GetPath`).
    pub fn path(&mut self) -> Vec<i32> {
        let mut out = Vec::new();
        if let Some((_, _, index)) = self.st.first_path_node() {
            out.push(index);
            while let Some((_, _, index)) = self.st.next_path_node() {
                out.push(index);
            }
        }
        out
    }

    /// Clamp endpoints once and return the tiles used to compute the budget.
    fn start(&mut self, world: &mut dyn GraphWorld, args: GraphStart) -> [Tile; 2] {
        self.reset(world);
        self.goal_reset(world);
        if !args.unlimited {
            self.goal_mut().rev_limit = 0xf;
        }
        if args.modifier != 0 {
            self.set_modifier(args.modifier);
        }
        let [start, end] = world.endpoints(args.tiles);
        let (from, to) = (start.handle, end.handle);
        let (from_center, to_center) = (start.center, end.center);
        let (from_id, to_id) = (start.id, end.id);
        self.set_unit(world, args.target.unit);
        if args.target.request != 0 {
            let r = crate::astar::request::record(args.target.request);
            let g = self.goal_mut();
            g.flags_player = r.r.flags_player;
            g.path_flags = r.r.flags;
        }
        let g = self.goal_mut();
        g.start = from_center;
        g.goal_sector = from_id;
        g.goal = to_center;
        g.start_sector = to_id;
        g.point38 = to_center;
        g.from = from;
        g.to = to;
        g.player_id = args.player;
        self.m.tile_x = to_center.x;
        self.m.tile_y = to_center.y;
        self.m.sector = to_id;
        [start.tile, end.tile]
    }

    /// The saved game's record (`EESaveGraphMachine`) when a load can make every part of it.
    fn save(&self, world: &mut dyn GraphWorld, out: &mut EePathSavedGraph, storage: &mut Vec<u8>) -> bool {
        let g = self.goal();
        let kind = self.modifier.as_ref().map_or(Some(modifier_obj::SAVED_NONE), |m| m.save(out));
        let sectors = world.sector_count() as i64;
        let Some(kind) = kind else { return false };
        if i64::from(self.node_count) != sectors + 1 || !self.st.objects_match(&mut |k| world.object(k)) {
            return false;
        }
        out.machine = [
            self.m.tile_x,
            self.m.tile_y,
            self.machine_type,
            self.m.revs,
            self.m.num_runs,
            self.m.steps,
            self.m.sector,
            self.node_count,
            self.st.count,
        ];
        out.found = self.m.found;
        let unit = if g.unit == 0 { -1 } else { world.unit_id(g.unit) as i32 };
        let id = |world: &mut dyn GraphWorld, s: Obj| if s == 0 { -1 } else { world.sector(s).id };
        let (from, to) = (id(world, g.from), id(world, g.to));
        out.goal = [
            g.start.x,
            g.start.y,
            g.goal.x,
            g.goal.y,
            g.point38.x,
            g.point38.y,
            g.point40.x,
            g.point40.y,
            g.player_id,
            g.rev_limit,
            g.max_revs,
            g.goal_sector,
            g.start_sector,
            g.l70,
            unit,
            from,
            to,
        ];
        out.flags = g.flags;
        out.path_flags_player = g.flags_player;
        out.path_flags = g.path_flags;
        out.modifier = kind as i32;
        *storage = self.st.to_bytes();
        true
    }

    /// A saved graph search back (`EELoadGraphMachine`), with its route planner and goal unit.
    fn load(
        &mut self,
        world: &mut dyn GraphWorld,
        s: &EePathSavedGraph,
        modifier: Option<&modifier_obj::Modifier>,
        unit: u64,
        bytes: &[u8],
    ) -> bool {
        self.reset(world);
        let object_of = &mut |k: i32| world.object(k);
        let Some(loaded) = GraphStorage::from_bytes(self.st.kind, bytes, object_of) else {
            return false;
        };
        self.st = loaded;
        self.st.count = s.machine[8];
        self.m.tile_x = s.machine[0];
        self.m.tile_y = s.machine[1];
        self.m.revs = s.machine[3];
        self.m.num_runs = s.machine[4];
        self.m.steps = s.machine[5];
        self.m.sector = s.machine[6];
        self.m.found = s.found;
        {
            let g = self.goal_mut();
            g.start = EePoint { x: s.goal[0], y: s.goal[1] };
            g.goal = EePoint { x: s.goal[2], y: s.goal[3] };
            g.player_id = s.goal[8];
            g.rev_limit = s.goal[9];
            g.max_revs = s.goal[10];
            g.goal_sector = s.goal[11];
            g.start_sector = s.goal[12];
            g.flags = s.flags;
            g.point38 = EePoint { x: s.goal[4], y: s.goal[5] };
            g.point40 = EePoint { x: s.goal[6], y: s.goal[7] };
        }
        self.set_unit(world, unit);
        if let Some(planner) = modifier {
            self.modifier = Some(planner.kind);
        }
        let from = world.object(s.goal[15]);
        let to = world.object(s.goal[16]);
        let g = self.goal_mut();
        g.from = from;
        g.to = to;
        g.flags_player = s.path_flags_player;
        g.path_flags = s.path_flags;
        g.l70 = s.goal[13];
        true
    }
}

/// A graph search's members as the path manager's dumps and its PMRQ capture read them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAStarGraphSearchInfo {
    pub machine_type: i32,
    pub revs: i32,
    pub steps: i32,
    pub found: bool,
    pub max_revs: i32,
    pub rev_limit: i32,
}

#[derive(Debug, Default)]
pub(crate) struct Searches {
    next: u64,
    machines: BTreeMap<u64, GraphSearch>,
}

impl Searches {
    fn insert(&mut self, machine: GraphSearch) -> u64 {
        self.next = self.next.wrapping_add(1).max(1);
        self.machines.insert(self.next, machine);
        self.next
    }
}

/// Scalar reads and assignments cannot call back and need only one world borrow.
fn inspect<R>(h: u64, read: impl FnOnce(&GraphSearch) -> R) -> Option<R> {
    read_world(|world| world.graph_searches.machines.get(&h).map(read))
}

fn edit(h: u64, change: impl FnOnce(&mut GraphSearch)) {
    write_world(|world| {
        if let Some(machine) = world.graph_searches.machines.get_mut(&h) {
            change(machine);
        }
    });
}

/// Running a machine can call the path manager again. Only lend the world for the
/// transfer, so a nested call sees the other machines but cannot alias this one.
fn with_search<R>(h: u64, f: impl FnOnce(&mut GraphSearch) -> R) -> Option<R> {
    let mut s = write_world(|world| world.graph_searches.machines.remove(&h))?;
    let r = f(&mut s);
    write_world(|world| world.graph_searches.machines.insert(h, s));
    Some(r)
}

pub fn graph_search_info(search: u64) -> EeAStarGraphSearchInfo {
    inspect(search, |s| {
        let g = s.goal();
        EeAStarGraphSearchInfo {
            machine_type: s.machine_type,
            revs: s.m.revs,
            steps: s.m.steps,
            found: s.m.found,
            max_revs: g.max_revs,
            rev_limit: g.rev_limit,
        }
    })
    .unwrap_or_default()
}

type Tile = (i32, i32);
#[derive(Clone, Copy, Debug)]
pub struct GraphTarget {
    pub unit: u64,
    pub request: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct GraphStart {
    pub target: GraphTarget,
    pub modifier: u64,
    pub tiles: [Tile; 2],
    pub player: i32,
    pub unlimited: bool,
}
pub trait GraphMachines {
    fn new_graph(&mut self, kind: i32, count: i32) -> u64;
    fn delete_graph(&mut self, h: u64);
    fn graph_count(&mut self, h: u64) -> i64;
    fn set_graph_kind(&mut self, h: u64, kind: i64);
    fn run_graph(&mut self, h: u64) -> bool;
    fn graph_progress(&mut self, h: u64) -> (i64, bool);
    fn graph_limit(&mut self, h: u64) -> i32;
    fn set_graph_limit(&mut self, h: u64, limit: i32);
    fn reset_graph(&mut self, h: u64);
    fn release_graph(&mut self, h: u64, keep: bool);
    fn start_graph(&mut self, h: u64, args: GraphStart) -> [Tile; 2];
    fn graph_budget(&mut self, h: u64, tiles: [Tile; 2]) -> (i32, bool, u32);
    fn graph_max_revs(&mut self, h: u64, revs: i32);
    fn apply_graph(&mut self, h: u64, target: GraphTarget) -> bool;
    fn save_graph(&mut self, h: u64, out: &mut EePathSavedGraph, storage: &mut Vec<u8>) -> bool;
    fn load_graph(
        &mut self,
        h: u64,
        modifier: Option<&modifier_obj::Modifier>,
        unit: u64,
        saved: &EePathSavedGraph,
        storage: &[u8],
    ) -> bool;
}
impl<T: GraphWorld> GraphMachines for T {
    fn new_graph(&mut self, kind: i32, count: i32) -> u64 {
        let mut search = GraphSearch::new(kind, count);
        write_world(|w| {
            search.notes = Notes::new(w.shared.recording.clone());
            w.graph_searches.insert(search)
        })
    }
    fn delete_graph(&mut self, h: u64) {
        if let Some(s) = write_world(|w| w.graph_searches.machines.remove(&h)) {
            s.destroy(self);
        }
    }
    fn graph_count(&mut self, h: u64) -> i64 {
        inspect(h, |s| i64::from(s.st.count)).unwrap_or(0)
    }
    fn set_graph_kind(&mut self, h: u64, kind: i64) {
        edit(h, |s| s.machine_type = kind as i32);
    }
    fn run_graph(&mut self, h: u64) -> bool {
        with_search(h, |s| s.run(self)).unwrap_or(false)
    }
    fn graph_progress(&mut self, h: u64) -> (i64, bool) {
        inspect(h, |s| (s.m.steps.into(), s.m.found)).unwrap_or_default()
    }
    fn graph_limit(&mut self, h: u64) -> i32 {
        inspect(h, |s| s.goal().rev_limit).unwrap_or(0)
    }
    fn set_graph_limit(&mut self, h: u64, limit: i32) {
        edit(h, |s| s.goal_mut().rev_limit = limit);
    }
    fn reset_graph(&mut self, h: u64) {
        with_search(h, |s| s.reset(self));
    }
    fn release_graph(&mut self, h: u64, keep: bool) {
        with_search(h, |s| {
            s.reset(self);
            s.m.found = false;
            if keep {
                s.release_modifier();
                s.set_unit(self, 0);
            }
        });
    }
    fn start_graph(&mut self, h: u64, args: GraphStart) -> [Tile; 2] {
        with_search(h, |s| s.start(self, args)).unwrap_or(args.tiles)
    }
    fn graph_budget(&mut self, h: u64, tiles: [Tile; 2]) -> (i32, bool, u32) {
        let g = inspect(h, GraphSearch::goal).unwrap_or_else(EeAStarGraphGoalRec::new);
        let (distance, kind, citizen) = self.graph_cost(g.unit, tiles);
        (distance as i32, g.path_flags[kind], citizen)
    }
    fn graph_max_revs(&mut self, h: u64, revs: i32) {
        edit(h, |s| s.goal_mut().max_revs = revs);
    }
    fn apply_graph(&mut self, h: u64, target: GraphTarget) -> bool {
        with_search(h, |s| {
            let path = s.path();
            let g = s.goal();
            self.apply_path(target.unit, target.request, &path, g.from);
            i32::from(self.sector(g.to).id as u16) == s.m.sector
        })
        .unwrap_or(false)
    }
    fn save_graph(&mut self, h: u64, out: &mut EePathSavedGraph, storage: &mut Vec<u8>) -> bool {
        with_search(h, |s| s.save(self, out, storage)).unwrap_or(false)
    }
    fn load_graph(
        &mut self,
        h: u64,
        modifier: Option<&modifier_obj::Modifier>,
        unit: u64,
        saved: &EePathSavedGraph,
        storage: &[u8],
    ) -> bool {
        with_search(h, |s| s.load(self, saved, modifier, unit, storage)).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of sub sectors 1..=n (sector = id, center (10 id, 0)), each a neighbour of the next; kinds land (1).
    struct Row {
        n: i64,
        refs: Vec<(bool, u64)>,
    }

    impl GraphWorld for Row {
        fn sector_count(&self) -> usize {
            self.n as usize
        }
        fn object(&self, id: i32) -> Obj {
            id as Obj
        }
        fn sector(&self, obj: Obj) -> SubSector {
            let id = obj as i32;
            SubSector {
                id,
                kind: 1,
                neighbors: if id == 1 || id == self.n as i32 { 1 } else { 2 },
                center: (10 * id, 0),
                links: 0,
                sector: obj as u64,
            }
        }
        fn neighbor(&self, obj: Obj, index: u32) -> Obj {
            if obj == 1 {
                2
            } else if obj == self.n as usize || index == 0 {
                obj - 1
            } else {
                obj + 1
            }
        }
        fn is_neighbor(&self, obj: Obj, other: Obj) -> bool {
            obj.abs_diff(other) == 1
        }
        fn reference(&mut self, unit: u64, add: bool) {
            self.refs.push((add, unit));
        }
        fn unit_id(&self, _: u64) -> u32 {
            unreachable!()
        }
        fn terrain_flags(&self, _: u64) -> Option<[bool; 17]> {
            let mut flags = [false; 17];
            flags[1] = true;
            Some(flags)
        }
        fn endpoints(&self, tiles: [Tile; 2]) -> [GraphEnd; 2] {
            // The caller must release the world before resolving sectors.
            read_world(|_| {
                tiles.map(|(x, _)| {
                    let id = x.clamp(1, self.n as i32);
                    GraphEnd { tile: (id, 0), handle: id as Obj, id, center: EePoint { x: id * 10, y: 0 } }
                })
            })
        }
        fn graph_cost(&self, _: u64, _: [(i32, i32); 2]) -> (i64, usize, u32) {
            unreachable!()
        }
        fn apply_path(&mut self, _: u64, _: u64, _: &[i32], _: Obj) {
            unreachable!()
        }
    }
    #[test]
    fn graph_start_returns_clamped_tiles_and_uses_sector_centers_for_the_goal() {
        let mut row = Row { n: 5, refs: Vec::new() };
        let machine = row.new_graph(1, 6);
        let args = GraphStart {
            target: GraphTarget { unit: 0x900, request: 0 },
            modifier: 0,
            tiles: [(-2, 4), (8, 9)],
            player: 3,
            unlimited: false,
        };
        assert_eq!(row.start_graph(machine, args), [(1, 0), (5, 0)]);
        let goal = inspect(machine, GraphSearch::goal).unwrap();
        assert_eq!((goal.from, goal.to), (1, 5));
        assert_eq!((goal.start.x, goal.goal.x), (10, 50));
        // These sector fields are reversed in the saved game layout.
        assert_eq!((goal.goal_sector, goal.start_sector), (1, 5));
        assert_eq!((goal.player_id, goal.rev_limit), (3, 15));
        row.delete_graph(machine);
        assert_eq!(row.refs, [(true, 0x900), (false, 0x900)]);
    }

    #[test]
    fn graph_handles_are_local_to_each_world() {
        let mut a = crate::World::new();
        let mut b = crate::World::new();
        let first = a.graph_searches.insert(GraphSearch::new(3, 6));
        let second = b.graph_searches.insert(GraphSearch::new(8, 6));
        assert_eq!(first, second);
        assert_eq!(a.graph_searches.machines[&first].machine_type, 3);
        assert_eq!(b.graph_searches.machines[&second].machine_type, 8);
    }

    #[test]
    fn a_running_search_can_call_back_into_the_manager() {
        let mut row = Row { n: 5, refs: Vec::new() };
        let first = row.new_graph(1, 6);
        let second = with_search(first, |search| {
            assert_eq!(graph_search_info(first), EeAStarGraphSearchInfo::default());
            let other = row.new_graph(7, 6);
            assert_eq!(graph_search_info(other).machine_type, 7);
            search.m.steps = 12;
            other
        })
        .unwrap();
        assert_eq!(graph_search_info(first).steps, 12);
        for h in [first, second] {
            row.delete_graph(h);
            assert_eq!(graph_search_info(h), EeAStarGraphSearchInfo::default());
        }
    }

    #[test]
    fn a_saved_planner_outlives_its_handle_and_restores_its_weights() {
        let mut row = Row { n: 5, refs: Vec::new() };
        let mut search = GraphSearch::new(1, 6);
        search.st.init(6);
        search.goal.from = 1;
        search.goal.to = 5;
        let mut weights = modifier_obj::Influence { player: 4, enemy: 3, ..Default::default() };
        weights.weights[6] = 9.5;
        let kind = Kind::EnemyAvoidance(weights);
        let owner = modifier_obj::new(kind);
        search.set_modifier(modifier_obj::handle(&owner));
        drop(owner);
        let mut saved = EePathSavedGraph::default();
        let mut bytes = Vec::new();
        assert!(search.save(&mut row, &mut saved, &mut bytes));
        assert_eq!(saved.modifier, modifier_obj::SAVED_ENEMY_AVOIDANCE as i32);
        assert_eq!(saved.weights[6], 9.5);
        let restored = modifier_obj::from_saved(&saved).unwrap();
        let mut loaded = GraphSearch::new(1, 6);
        assert!(loaded.load(&mut row, &saved, Some(&restored), 0, &bytes));
        drop(restored);
        assert_eq!(loaded.modifier, Some(kind));
        assert_eq!((loaded.goal.from, loaded.goal.to), (1, 5));
    }

    #[test]
    fn a_graph_search_walks_the_row() {
        let mut row = Row { n: 5, refs: Vec::new() };
        let mut s = GraphSearch::new(1, 6);
        s.set_unit(&mut row, 0x900);
        {
            let g = s.goal_mut();
            g.from = 1;
            g.to = 5;
            g.start = EePoint { x: 10, y: 0 };
            g.goal = EePoint { x: 50, y: 0 };
            g.start_sector = 5;
            g.goal_sector = 1;
        }
        s.m.tile_x = 50;
        s.m.sector = 5;
        s.run(&mut row);
        assert_eq!(s.goal().point40, EePoint { x: 50, y: 0 });
        assert!(s.goal().path_flags[1]);
        let path = s.path();
        assert_eq!(path, vec![5, 4, 3, 2, 1]);
        let notes = s.notes.take();
        assert_eq!(notes[0], (EV_GRAPH_START, [0, 0, 0, 0, 0], 1));
        assert!(notes.iter().any(|n| n.0 == EV_GRAPH_COST && n.2 == 10));
        s.destroy(&mut row);
        assert_eq!(row.refs, vec![(true, 0x900), (false, 0x900)]);
    }
}
