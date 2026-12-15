//! The unit path searches whole (`EEAIAStarMachine<EEAIAStarStorage, EEAIAStarPathfindingGoal, EEMap>`, the path
//! manager's `EEPathMachine`, and `EEAIAStarMachine<EEAIAStarBoundedStorage, EEAIAStarBoundedPathGoal, EEMap>`, its
//! bounded machine): the machine's members, the node storage and the goal (with `EEAIAStarGoalBase` and
//! `EEAIAStarPathfindingGoalBase`) as one Rust object. The goal's members are one C record, `EeAStarPathGoalRec`, at a
//! fixed address: the modifiers keep it as their goal (`modifier_obj.rs`, `mGoal`) and read and write it
//! during a search, as the C++ modifiers did.
//!
//! TileWorld supplies the map view, references and unit facts at each search boundary.
//! The hooks note the capture's events as `EEAIAStarHooks` did, and `run` writes the ASRN record.

use crate::astar::continent_grid::EePoint;
use crate::astar::ffi::{view, CView, EeAStarNodeView, EeAStarViewCallbacks};
use crate::astar::machine::{self, Host, MachineState};
use crate::astar::modifier_obj;
use crate::astar::path_goals::{self, EeAStarPathGoal};
use crate::astar::path_splice::EePathBounds;
use crate::astar::path_splice::EePathPoint;
use crate::astar::pm::*;
use crate::astar::search_note::*;
use crate::astar::storage::{AStarRect, GridKind, List, Storage, StorageKind, NIL};
use crate::astar::world_view::{read_world, write_world};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The machine types (`EEAIMachineType`).
const TYPE_BOUNDED: i32 = 4;
/// The goal's flags (`mSearchFailed`, `mB29`, `mAcceptNearest`, `mB2B`, `mB2C`, `mTookNearest`).
const FAILED: usize = 0;
const ACCEPT_NEAREST: usize = 2;
const TOOK_NEAREST: usize = 5;

/// The goal's members: `EEAIAStarGoalBase`'s, `EEAIAStarPathfindingGoalBase`'s and `EEAIAStarBoundedPathGoal`'s.
#[derive(Clone, Copy, Debug)]
pub struct EeAStarPathGoalRec {
    /// `mStartTile`, `mGoalTile`
    pub start: EePoint,
    pub goal: EePoint,
    /// `mRevLimit`, `mMaxRevs` (-1: none)
    pub rev_limit: i32,
    pub max_revs: i32,
    /// `mSearchFailed`, `mB29`, `mAcceptNearest`, `mB2B`, `mB2C`, `mTookNearest`
    pub flags: [bool; 6],
    /// `mBounds24`, `mGoalBounds`, `mStartBounds`
    pub bounds24: AStarRect,
    pub goal_bounds: AStarRect,
    pub start_bounds: AStarRect,
    /// `mDestination`
    pub destination: EePoint,
    /// `mUnit` (referenced), `mModifier` (referenced: an `EEAIPathGoalModifierBase*`)
    pub unit: u64,
    pub modifier: u64,
    pub l64: i32,
    /// `mOffsetX`, `mOffsetY`
    pub offset: [f32; 2],
    /// `mContinentID` (the unit's), `mIsBounded`, `mAvoidUnits`
    pub continent: u16,
    pub is_bounded: bool,
    pub avoid_units: bool,
    /// the bounded goal's `mBounds` (the search window), `mBoundedModifier` (referenced), `mB8`
    pub bounds: AStarRect,
    pub b8: bool,
}

impl EeAStarPathGoalRec {
    pub(crate) fn new() -> EeAStarPathGoalRec {
        EeAStarPathGoalRec {
            start: EePoint::default(),
            goal: EePoint::default(),
            rev_limit: -1,
            max_revs: -1,
            flags: [false; 6],
            bounds24: AStarRect::default(),
            goal_bounds: AStarRect::default(),
            start_bounds: AStarRect::default(),
            destination: EePoint::default(),
            unit: 0,
            modifier: 0,
            l64: 0,
            offset: [0.5, 0.5],
            continent: 0,
            is_bounded: false,
            avoid_units: false,
            bounds: AStarRect::default(),
            b8: true,
        }
    }
}

/// World data used by tile searches. The machine owns its view until its map changes.
pub trait TileWorld {
    fn map(&self) -> u64;
    fn map_size(&self, map: u64) -> i32;
    fn new_view(&mut self, map: u64) -> EeAStarViewCallbacks;
    fn release_view(&mut self, _view: EeAStarViewCallbacks) {}
    fn reference(&mut self, unit: u64, add: bool);
    fn goal_unit(&self, unit: u64) -> (u16, bool);
    fn unit_tiles(&self, unit: u64) -> Vec<EePoint>;
    fn blocked_tiles(&self, unit: u64, goal: EePoint, wide: bool) -> Vec<EePoint>;
}

/// `U2DRectangle<long>::Set(tile)` then `Grow(margin, true)`.
fn around(tile: EePoint, margin: i32) -> AStarRect {
    AStarRect {
        bottom: tile.y.wrapping_add(margin),
        left: tile.x.wrapping_sub(margin).max(0),
        right: tile.x.wrapping_add(margin),
        top: tile.y.wrapping_sub(margin).max(0),
    }
}

/// One search: the machine, its storage, its goal.
#[derive(Debug)]
pub struct PathSearch {
    /// the bounded machine (`EEBoundedPathMachine`)
    bounded: bool,
    /// `EEAIAStarMachineBase::mType`
    pub machine_type: i32,
    /// the machine's map (`mMap`), the goal's (`Attach`'s; 0 before a search)
    map: u64,
    goal_map: u64,
    st: Storage,
    pub m: MachineState,
    /// the goal (modifiers share it via `GoalRef`)
    goal: modifier_obj::GoalRef,
    modifier: Option<modifier_obj::Modifier>,
    bounded_modifier: Option<modifier_obj::Modifier>,
    /// `mBlockedTiles`, `mUnitTiles`
    blocked: Vec<EePoint>,
    unit_tiles: Vec<EePoint>,
    /// the goal's view (`mView`, on the goal's map): the view callbacks
    view_cb: Option<EeAStarViewCallbacks>,
}

/// The goal and the machine's members as the machine sees them (`EEAIAStarHooks`), with the C++'s notes.
struct PathHost<'a> {
    bounded: bool,
    m: &'a mut MachineState,
    goal: &'a modifier_obj::GoalRef,
    bounded_modifier: Option<&'a modifier_obj::Modifier>,
    view: CView<'a>,
}

impl PathHost<'_> {
    fn g(&self) -> EeAStarPathGoalRec {
        *self.goal.lock().unwrap()
    }
    /// `PathState`: the goal's state for `path_goals`, read afresh (a modifier may have moved the goal tile)
    fn goal_state(&self) -> EeAStarPathGoal {
        let g = self.g();
        EeAStarPathGoal {
            bounded: self.bounded,
            bounds: if self.bounded { g.bounds } else { AStarRect::default() },
            goal_x: g.goal.x,
            goal_y: g.goal.y,
            walker: g.unit as crate::astar::modifiers::Unit,
            modifier: std::ptr::with_exposed_provenance_mut(g.modifier as usize),
            continent_id: g.continent,
            check_corners: self.m.check_corners,
            accept_nearest: g.flags[ACCEPT_NEAREST],
            search_failed: g.flags[FAILED],
            took_nearest: g.flags[TOOK_NEAREST],
            revs: self.m.revs,
            max_revs: g.max_revs,
        }
    }
}

impl Host for PathHost<'_> {
    fn accept_tile(&mut self, x: i32, y: i32, flag: bool) -> bool {
        let s = self.goal_state();
        let result = path_goals::accept_tile(&s, &mut self.view, x, y, flag);
        self.view.notes().flag(EV_ACCEPT, [x, y, i32::from(flag), 0, 0], result)
    }
    fn get_cost(&mut self, from_x: i32, from_y: i32, x: i32, y: i32, parent: Option<(i32, i32)>) -> i32 {
        let s = self.goal_state();
        let cost = path_goals::get_cost(&s, &mut self.view, from_x, from_y, x, y, parent);
        self.view.notes().answer(EV_COST, [from_x, from_y, x, y, 0], cost)
    }
    fn estimate(&mut self, from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> i32 {
        // EEAIAStarPathfindingGoalBase::Estimate: the Manhattan distance times 10
        let e = from_x
            .wrapping_sub(to_x)
            .wrapping_abs()
            .wrapping_add(from_y.wrapping_sub(to_y).wrapping_abs())
            .wrapping_mul(10);
        self.view.notes().answer(EV_ESTIMATE, [from_x, from_y, to_x, to_y, 0], e)
    }
    fn is_goal_node(&mut self, node: Option<(i32, i32)>) -> bool {
        let s = self.goal_state();
        let result = path_goals::is_goal_node(&s, &mut self.view, node);
        let g = self.g();
        if self.bounded && g.modifier != 0 {
            // the bounded modifier inspects the node (it may move the goal: the enemy-in-range modifier)
            if let Some(m) = self.bounded_modifier {
                m.check_node(node);
            }
        }
        let (x, y) = node.unwrap_or((0, 0));
        self.view.notes().flag(EV_GOAL_NODE, [i32::from(node.is_some()), x, y, 0, 0], result)
    }
    fn search_done(&mut self, current: Option<(i32, i32)>, has_open: bool) {
        let mut s = self.goal_state();
        path_goals::search_done(&mut s, &mut self.view, current, has_open);
        {
            let mut g = self.goal.lock().unwrap();
            g.flags[FAILED] = s.search_failed;
            g.flags[TOOK_NEAREST] = s.took_nearest;
        }
        self.view.notes().answer(EV_SEARCH_DONE, [i32::from(s.search_failed), i32::from(s.took_nearest), 0, 0, 0], 0);
    }
    fn search_failed(&mut self) -> bool {
        self.g().flags[FAILED]
    }
    fn accept_nearest(&mut self) -> bool {
        self.g().flags[ACCEPT_NEAREST]
    }
    fn is_step_limit(&mut self, steps: i32) -> bool {
        // the bounded goal's is false (its machine tests only the revs)
        let g = self.g();
        !self.bounded && g.rev_limit != -1 && steps >= g.rev_limit
    }
    fn is_rev_limit(&mut self, revs: i32) -> bool {
        let g = self.g();
        g.max_revs != -1 && revs >= g.max_revs
    }
    fn is_cheaper(&mut self, cost: u32, old: u32) -> bool {
        old > cost
    }
    fn start_tile(&mut self) -> (i32, i32) {
        let g = self.g();
        (g.start.x, g.start.y)
    }
    fn goal_tile(&mut self) -> (i32, i32) {
        let g = self.g();
        (g.goal.x, g.goal.y)
    }
    fn state(&mut self) -> MachineState {
        *self.m
    }
    fn set_state(&mut self, state: &MachineState) {
        let (w, h) = (self.m.map_width, self.m.map_height);
        *self.m = *state;
        self.m.map_width = w;
        self.m.map_height = h;
    }
}

impl PathSearch {
    /// `new EEPathMachine(type, map)` / `new EEBoundedPathMachine(4, map)`.
    pub fn new(bounded: bool, machine_type: i32, map: u64) -> PathSearch {
        PathSearch {
            bounded,
            machine_type,
            map,
            goal_map: 0,
            st: Storage::new(if bounded { StorageKind::Bounded } else { StorageKind::Hashed }),
            m: MachineState::default(),
            goal: Arc::new(Mutex::new(EeAStarPathGoalRec::new())),
            modifier: None,
            bounded_modifier: None,
            blocked: Vec::new(),
            unit_tiles: Vec::new(),
            view_cb: None,
        }
    }

    /// The goal record (shared with any attached modifiers).
    pub fn goal(&self) -> EeAStarPathGoalRec {
        *self.goal.lock().unwrap()
    }
    fn goal_mut(&mut self) -> MutexGuard<'_, EeAStarPathGoalRec> {
        self.goal.lock().unwrap()
    }

    /// The machine and the goal released: the C++ machine's dtor (the goal base's dtor drops the unit and its
    /// `mModifier`; the bounded modifier is not dropped there, as in the original) and the view.
    pub fn destroy(mut self, world: &mut dyn TileWorld) {
        self.set_unit(world, 0);
        self.release_base_modifier();
        if let Some(view) = self.view_cb.take() {
            world.release_view(view);
        }
    }

    // ---- the goal's members over the C++ (`EEAIAStarPathfindingGoalBase` and the derived goals)

    /// `SetUnit`: the reference moves; a new unit's continent and whether to avoid units.
    pub fn set_unit(&mut self, world: &mut dyn TileWorld, unit: u64) {
        let old = self.goal().unit;
        if unit == old {
            return;
        }
        if old != 0 {
            world.reference(old, false);
        }
        self.goal_mut().unit = unit;
        if unit == 0 {
            return;
        }
        world.reference(unit, true);
        self.goal_mut().offset = [0.5, 0.5];
        let (continent, avoid_units) = world.goal_unit(unit);
        let mut g = self.goal_mut();
        g.continent = continent;
        g.avoid_units = avoid_units;
    }

    fn release_base_modifier(&mut self) {
        self.modifier = None;
        self.goal_mut().modifier = 0;
    }

    /// `ReleaseModifier` (the bounded goal's drops its bounded modifier first).
    pub fn release_modifier(&mut self) {
        if self.bounded {
            self.bounded_modifier = None;
        }
        self.release_base_modifier();
    }

    /// `SetModifier`: referenced, pointed at the goal (the bounded goal's also as its bounded modifier).
    pub fn set_modifier(&mut self, modifier: u64) {
        self.release_modifier();
        self.goal_mut().modifier = modifier;
        let Some(m) = modifier_obj::lookup(modifier) else { return };
        self.attach_modifier(m);
    }

    fn attach_modifier(&mut self, m: modifier_obj::Modifier) {
        m.attach(&self.goal, false);
        if self.bounded && m.attach(&self.goal, true) {
            self.bounded_modifier = Some(m.clone());
        }
        self.modifier = Some(m);
    }

    /// Transfer a new sea or space modifier directly to the goal.
    fn type_modifier(&mut self, machine_type: i64) {
        if let Some(m) = modifier_obj::new_for_machine(machine_type, self.bounded, &self.goal) {
            self.release_modifier();
            self.goal_mut().modifier = modifier_obj::handle(&m);
            self.attach_modifier(m);
        }
    }

    /// `EEAIAStarPathfindingGoalBase::Reset`
    fn base_reset(&mut self, world: &mut dyn TileWorld) {
        self.set_unit(world, 0);
        self.blocked.clear();
        self.unit_tiles.clear();
        let mut g = self.goal_mut();
        g.l64 = 0;
        g.goal_bounds.clear();
        g.bounds24.clear();
        g.destination = EePoint::default();
        g.offset = [0.5, 0.5];
        g.continent = 0;
        g.is_bounded = false;
        g.avoid_units = false;
    }

    /// The machine's `Reset`: no nodes, not found, the goal's `Reset` (`ClearSearch`, the goal base's reset; the
    /// bounded goal's window cleared).
    pub fn reset(&mut self, world: &mut dyn TileWorld) {
        self.st.reset_nodes();
        self.m.found = false;
        // ClearSearch
        self.base_reset(world);
        self.release_modifier();
        self.blocked.clear();
        let bounded = self.bounded;
        let mut g = self.goal_mut();
        g.start_bounds.clear();
        g.goal_bounds.clear();
        // EEAIAStarGoalBase::Reset
        g.start = EePoint::default();
        g.goal = EePoint::default();
        g.max_revs = -1;
        g.rev_limit = -1;
        g.flags = [false; 6];
        if bounded {
            g.bounds.clear();
            g.b8 = true;
        }
    }

    /// `CancelSearch`
    pub fn cancel(&mut self) {
        self.m.found = false;
    }

    /// `Attach`: the goal on the map (its view).
    fn attach(&mut self, world: &mut dyn TileWorld, map: u64) {
        if self.view_cb.is_none() || self.goal_map != map {
            if let Some(view) = self.view_cb.take() {
                world.release_view(view);
            }
            self.view_cb = Some(world.new_view(map));
        }
        self.goal_map = map;
    }

    /// `Prepare` (both goals): the unit's own tiles, the blocked tiles marked, the start and goal bounds; the bounded
    /// goal also takes the nearest tile and its window's size flag.
    fn prepare(&mut self, world: &mut dyn TileWorld) {
        let g = self.goal();
        if g.unit != 0 {
            self.unit_tiles.extend(world.unit_tiles(g.unit));
            self.blocked.clear();
            self.blocked.extend(world.blocked_tiles(g.unit, g.goal, g.is_bounded));
        }
        let notes = &self.view_cb.as_ref().expect("the goal's view").view.notes;
        for p in self.blocked.iter().rev() {
            notes.answer(EV_MARK_TILE, [p.x, p.y, 0, 0, 0], 0);
            self.st.mark_tile(p.x as u32, p.y as u32, false);
        }
        let bounded = self.bounded;
        let mut g = self.goal_mut();
        g.start_bounds = around(g.start, 3);
        g.goal_bounds = around(g.goal, 3);
        if bounded {
            g.flags[ACCEPT_NEAREST] = true;
            g.b8 = g.bounds.right.wrapping_sub(g.bounds.left) > 20 && g.bounds.bottom.wrapping_sub(g.bounds.top) > 20;
        }
    }

    /// `Run()` with the capture's record (ASRN); returns `mFound`.
    pub fn run(&mut self, world: &mut dyn TileWorld) -> bool {
        let size = world.map_size(self.map);
        let fresh = !self.m.found;
        if fresh {
            self.m.num_runs = 0;
            self.m.map_width = size;
            self.m.map_height = size;
            self.m.revs = 0;
            self.st.init_begin(size, size);
            self.st.prepare_grid(size, size, if self.bounded { GridKind::Bounded } else { GridKind::Hashed }, false);
            self.st.alloc_tables();
            self.attach(world, self.map);
        }
        let mut cap = CaptureRun::begin(&self.view_cb.as_ref().expect("the goal's view").view.notes);
        let g = self.goal();
        if cap.on() {
            cap.i32(self.machine_type);
            cap.bool(self.m.found);
            cap.bool(self.m.check_corners);
            cap.bool(g.flags[ACCEPT_NEAREST]);
            cap.i32(g.start.x);
            cap.i32(g.start.y);
            cap.i32(g.goal.x);
            cap.i32(g.goal.y);
            cap.i32(g.rev_limit);
            cap.i32(g.max_revs);
            cap.i32(size);
        }
        if fresh {
            self.prepare(world);
        }
        let cb = self.view_cb.as_ref().expect("the goal's view");
        {
            let mut host = PathHost {
                bounded: self.bounded,
                m: &mut self.m,
                goal: &self.goal,
                bounded_modifier: self.bounded_modifier.as_ref(),
                view: CView(cb),
            };
            if fresh {
                machine::start(&mut self.st, &mut host);
            }
            machine::expand(&mut self.st, &mut host);
        }
        if cap.on() {
            let g = self.goal();
            cap.bool(self.m.found);
            cap.bool(self.m.check_corners);
            cap.i32(self.m.revs);
            cap.i32(self.m.steps);
            cap.i32(self.m.num_runs);
            cap.i32(self.m.tile_x);
            cap.i32(self.m.tile_y);
            cap.bool(g.flags[FAILED]);
            cap.bool(g.flags[TOOK_NEAREST]);
            cap.i32(g.start.x);
            cap.i32(g.start.y);
            cap.i32(g.goal.x);
            cap.i32(g.goal.y);
            capture_storage(&mut cap, &self.st);
        }
        cap.commit(TAG_TILE_RUN, &cb.view.notes);
        self.m.found
    }

    /// The found path's tiles in order (`GetPath`).
    pub fn path(&mut self) -> Vec<EePoint> {
        let mut out = Vec::new();
        if let Some((x, y)) = self.st.first_path_tile() {
            out.push(EePoint { x, y });
            while let Some((x, y)) = self.st.next_path_tile() {
                out.push(EePoint { x, y });
            }
        }
        out
    }

    /// The found path as points (`GetPoints`): the tile plus the goal's offsets (the bounded goal's 0.5), height 0.
    pub fn points(&mut self) -> Vec<EePathPoint> {
        let off = if self.bounded { [0.5f32, 0.5] } else { self.goal().offset };
        self.path()
            .into_iter()
            .map(|p| EePathPoint { x: p.x as f32 + off[0], y: p.y as f32 + off[1], z: 0.0 })
            .collect()
    }

    /// The closed, then the open nodes' tiles (`GetPath`'s visited tiles).
    pub fn visited(&self) -> Vec<EePoint> {
        let mut out = Vec::new();
        for list in [List::FastClosed, List::FastOpen] {
            for n in self.st.list(list) {
                out.push(EePoint { x: self.st.node(n).x, y: self.st.node(n).y });
            }
        }
        out
    }

    /// The saved game's record (`EESavePathMachine`; the path machines only).
    pub fn save(&self, out: &mut EePathSavedMachine, lists: &mut EePathSavedLists) -> bool {
        if self.machine_type == TYPE_BOUNDED || self.bounded {
            return false;
        }
        let g = self.goal();
        out.tile = [self.m.tile_x, self.m.tile_y];
        out.fields = [
            self.machine_type,
            self.m.revs,
            self.m.num_runs,
            self.m.steps,
            self.m.map_width,
            self.m.map_height,
            self.st.width,
            self.st.height,
        ];
        out.check_corners = self.m.check_corners;
        out.found = self.m.found;
        out.start = [g.start.x, g.start.y];
        out.goal = [g.goal.x, g.goal.y];
        out.rev_limit = g.rev_limit;
        out.max_revs = g.max_revs;
        out.flags = g.flags;
        lists.blocked.extend(self.blocked.iter().map(|p| [p.x, p.y]));
        lists.unit_tiles.extend(self.unit_tiles.iter().map(|p| [p.x, p.y]));
        let rect = |r: AStarRect| [r.bottom, r.left, r.right, r.top];
        out.bounds = [rect(g.bounds24), rect(g.goal_bounds), rect(g.start_bounds)];
        out.destination = [g.destination.x, g.destination.y];
        out.l64 = g.l64;
        out.offset = g.offset;
        out.continent = g.continent;
        out.bounded = g.is_bounded;
        out.avoid_units = g.avoid_units;
        lists.storage = self.st.to_bytes();
        true
    }

    /// A saved search back (`EELoadPathMachine`) for `unit`; false when its storage does not load.
    pub fn load(
        &mut self,
        world: &mut dyn TileWorld,
        s: &EePathSavedMachine,
        lists: &EePathSavedLists,
        unit: u64,
    ) -> bool {
        let Some(loaded) = Storage::from_bytes(self.st.kind, &lists.storage) else {
            return false;
        };
        self.st = loaded;
        self.st.width = s.fields[6];
        self.st.height = s.fields[7];
        self.m.tile_x = s.tile[0];
        self.m.tile_y = s.tile[1];
        self.m.revs = s.fields[1];
        self.m.num_runs = s.fields[2];
        self.m.steps = s.fields[3];
        self.m.map_width = s.fields[4];
        self.m.map_height = s.fields[5];
        self.m.check_corners = s.check_corners;
        self.m.found = s.found;
        // as Run does at a search's start
        let world_map = world.map();
        self.attach(world, world_map);
        self.set_unit(world, unit);
        self.blocked = lists.blocked.iter().map(|p| EePoint { x: p[0], y: p[1] }).collect();
        self.unit_tiles = lists.unit_tiles.iter().map(|p| EePoint { x: p[0], y: p[1] }).collect();
        let rect = |r: [i32; 4]| AStarRect { bottom: r[0], left: r[1], right: r[2], top: r[3] };
        let mut g = self.goal_mut();
        g.start = EePoint { x: s.start[0], y: s.start[1] };
        g.goal = EePoint { x: s.goal[0], y: s.goal[1] };
        g.rev_limit = s.rev_limit;
        g.max_revs = s.max_revs;
        g.flags = s.flags;
        g.bounds24 = rect(s.bounds[0]);
        g.goal_bounds = rect(s.bounds[1]);
        g.start_bounds = rect(s.bounds[2]);
        g.destination = EePoint { x: s.destination[0], y: s.destination[1] };
        g.l64 = s.l64;
        g.offset = s.offset;
        g.continent = s.continent;
        g.is_bounded = s.bounded;
        g.avoid_units = s.avoid_units;
        true
    }
}

/// The storage as `CaptureOutputs` writes it: the current and the path's node, the bounds, the lists' digests.
pub(crate) fn capture_storage(cap: &mut CaptureRun, st: &Storage) {
    for which in 0..2 {
        let node = if which == 0 { st.current } else { st.path };
        cap.bool(node != NIL);
        if node != NIL {
            cap.node(&view(st, node));
        }
    }
    let b = st.bounds;
    cap.i32(b.bottom);
    cap.i32(b.left);
    cap.i32(b.right);
    cap.i32(b.top);
    cap.bool(st.has_bounds);
    for list in [List::SortedOpen, List::FastOpen, List::FastClosed, List::OpenTable, List::ClosedTable] {
        let nodes: Vec<EeAStarNodeView> = st.list(list).into_iter().map(|n| view(st, n)).collect();
        cap.nodes(&nodes);
    }
}

#[derive(Debug, Default)]
pub(crate) struct Searches {
    next: u64,
    bounded: u64,
    machines: BTreeMap<u64, PathSearch>,
}

impl Searches {
    fn insert(&mut self, machine: PathSearch) -> u64 {
        self.next = self.next.wrapping_add(1).max(1);
        if machine.bounded {
            self.bounded = self.next;
        }
        self.machines.insert(self.next, machine);
        self.next
    }
}

fn insert_search(s: PathSearch) -> u64 {
    write_world(|world| world.tile_searches.insert(s))
}

pub(crate) fn bounded_handle() -> u64 {
    read_world(|world| world.tile_searches.bounded)
}

fn take_search(h: u64) -> Option<PathSearch> {
    if h == 0 {
        return None;
    }
    write_world(|world| world.tile_searches.machines.remove(&h))
}

/// Searches can invoke host and modifier callbacks. Detach the machine before
/// running one so neither a world borrow nor a goal lock spans a callback.
fn try_with_search<R>(h: u64, f: impl FnOnce(&mut PathSearch) -> R) -> Option<R> {
    let mut s = take_search(h)?;
    let r = f(&mut s);
    write_world(|world| world.tile_searches.machines.insert(h, s));
    Some(r)
}

fn with_search<R>(h: u64, f: impl FnOnce(&mut PathSearch) -> R) -> R {
    try_with_search(h, f).expect("live path search handle")
}

#[derive(Debug, Clone, Copy)]
pub struct TileStart {
    pub unit: u64,
    pub tiles: [Tile; 2],
    pub limit: i32,
    pub max_revs: i32,
}

pub trait TileMachines {
    fn new_tile(&mut self, map: u64) -> u64;
    fn delete_tile(&mut self, h: u64);
    fn tile_map(&mut self, h: u64) -> u64;
    fn set_tile_kind(&mut self, h: u64, kind: i64);
    fn run_tile(&mut self, h: u64) -> bool;
    fn tile_progress(&mut self, h: u64) -> (i64, bool);
    fn tile_limit(&mut self, h: u64) -> i32;
    fn set_tile_limit(&mut self, h: u64, limit: i32);
    fn reset_tile(&mut self, h: u64);
    fn release_tile(&mut self, h: u64, keep: bool);
    fn start_tile(&mut self, h: u64, args: TileStart);
    fn save_tile(&mut self, h: u64, out: &mut EePathSavedMachine, lists: &mut EePathSavedLists) -> bool;
    fn load_tile(&mut self, h: u64, unit: u64, saved: &EePathSavedMachine, lists: &EePathSavedLists) -> bool;
}
impl<T: TileWorld> TileMachines for T {
    fn new_tile(&mut self, map: u64) -> u64 {
        insert_search(PathSearch::new(false, 1, map))
    }
    fn delete_tile(&mut self, h: u64) {
        if let Some(s) = take_search(h) {
            s.destroy(self);
        }
    }
    fn tile_map(&mut self, h: u64) -> u64 {
        with_search(h, |s| s.goal_map)
    }
    fn set_tile_kind(&mut self, h: u64, kind: i64) {
        with_search(h, |s| {
            s.type_modifier(kind);
            s.machine_type = kind as i32;
        });
    }
    fn run_tile(&mut self, h: u64) -> bool {
        with_search(h, |s| s.run(self))
    }
    fn tile_progress(&mut self, h: u64) -> (i64, bool) {
        with_search(h, |s| (s.m.steps.into(), s.m.found))
    }
    fn tile_limit(&mut self, h: u64) -> i32 {
        with_search(h, |s| s.goal().rev_limit)
    }
    fn set_tile_limit(&mut self, h: u64, limit: i32) {
        with_search(h, |s| s.goal_mut().rev_limit = limit);
    }
    fn reset_tile(&mut self, h: u64) {
        try_with_search(h, |s| s.reset(self));
    }
    fn release_tile(&mut self, h: u64, keep: bool) {
        try_with_search(h, |s| {
            s.reset(self);
            s.m.found = false;
            if keep {
                s.release_modifier();
                s.set_unit(self, 0);
            }
        });
    }
    fn start_tile(&mut self, h: u64, args: TileStart) {
        with_search(h, |s| {
            let TileStart { unit, tiles, limit, max_revs } = args;
            let [from, to] = tiles.map(point);
            s.cancel();
            {
                let mut g = s.goal_mut();
                g.rev_limit = limit;
                g.max_revs = max_revs;
                g.start = from;
                g.goal = to;
                g.destination = to;
            }
            s.m.tile_x = to.x;
            s.m.tile_y = to.y;
            s.set_unit(self, unit);
            s.m.check_corners = true;
        });
    }
    fn save_tile(&mut self, h: u64, out: &mut EePathSavedMachine, lists: &mut EePathSavedLists) -> bool {
        with_search(h, |s| s.save(out, lists))
    }
    fn load_tile(&mut self, h: u64, unit: u64, saved: &EePathSavedMachine, lists: &EePathSavedLists) -> bool {
        with_search(h, |s| s.load(self, saved, lists, unit))
    }
}

fn prepare(world: &mut dyn TileWorld, map: Option<u64>) -> u64 {
    let free = map.is_none();
    let map = map.unwrap_or_default();
    // A repeated prepare on the same map only inspects the machine.
    // On replacement the old handle stays visible during cleanup,
    // whereas freeing clears the handle before the callbacks run.
    let (reuse, old) = write_world(|world| {
        let searches = &mut world.tile_searches;
        let current = searches.bounded;
        if free {
            searches.bounded = 0;
        } else if searches.machines.get(&current).is_some_and(|s| s.map == map) {
            return (current, None);
        }
        (0, searches.machines.remove(&current))
    });
    if let Some(mut s) = old {
        s.reset(world);
        s.destroy(world);
    }
    if free || reuse != 0 {
        reuse
    } else {
        let mut s = PathSearch::new(true, TYPE_BOUNDED, map);
        s.m.check_corners = true;
        insert_search(s)
    }
}

type Tile = (i32, i32);
fn point((x, y): Tile) -> EePoint {
    EePoint { x, y }
}

/// The reusable bounded search and the tile results used to splice a path.
pub trait Bounded {
    fn prepare_bounded(&mut self, map: u64) -> u64;
    fn free_bounded(&mut self);
    fn bounded_kind(&mut self, kind: i64);
    fn bounded_modifier(&mut self, modifier: u64);
    fn bounded_unit(&mut self, unit: u64);
    fn bounded_endpoints(&mut self, from: Tile, to: Tile);
    fn bounded_limit(&mut self, limit: i32);
    fn bounded_max(&mut self) -> i32;
    fn set_bounds(&mut self, bounds: &EePathBounds);
    fn run_bounded(&mut self);
    fn bounded_tile(&mut self) -> Tile;
    fn reset_bounded(&mut self);
    fn bounded_path(&mut self, include_visited: bool) -> (Vec<EePoint>, Vec<EePoint>);
    fn start_bounded(&mut self, unit: u64, limit: i32, from: Tile, to: Tile);
    fn release_bounded_modifier(&mut self);
    fn run_detour(&mut self, unit: u64, limit: i32, from: Tile, to: Tile) -> bool;
    fn detour_points(&mut self) -> Vec<EePathPoint>;
    fn tile_points(&mut self, machine: u64) -> Vec<EePathPoint>;
    fn tile_flags(&mut self, machine: u64) -> (bool, bool);
    fn tile_kind(&mut self, machine: u64) -> i64;
}
impl<T: TileWorld> Bounded for T {
    fn prepare_bounded(&mut self, map: u64) -> u64 {
        prepare(self, Some(map))
    }
    fn free_bounded(&mut self) {
        prepare(self, None);
    }
    fn bounded_kind(&mut self, kind: i64) {
        with_search(bounded_handle(), |s| s.type_modifier(kind))
    }
    fn bounded_modifier(&mut self, modifier: u64) {
        with_search(bounded_handle(), |s| s.set_modifier(modifier))
    }
    fn bounded_unit(&mut self, unit: u64) {
        with_search(bounded_handle(), |s| s.set_unit(self, unit))
    }
    fn bounded_endpoints(&mut self, from: Tile, to: Tile) {
        with_search(bounded_handle(), |s| {
            {
                let mut g = s.goal_mut();
                g.start = point(from);
                g.goal = point(to);
            }
            (s.m.tile_x, s.m.tile_y) = to;
        })
    }
    fn bounded_limit(&mut self, limit: i32) {
        with_search(bounded_handle(), |s| {
            s.goal_mut().max_revs = limit;
        })
    }
    fn bounded_max(&mut self) -> i32 {
        with_search(bounded_handle(), |s| s.goal().max_revs)
    }
    fn set_bounds(&mut self, bounds: &EePathBounds) {
        with_search(bounded_handle(), |s| {
            s.goal_mut().bounds =
                AStarRect { top: bounds.top, left: bounds.left, bottom: bounds.bottom, right: bounds.right };
        })
    }
    fn run_bounded(&mut self) {
        with_search(bounded_handle(), |s| {
            s.run(self);
        })
    }
    fn bounded_tile(&mut self) -> Tile {
        with_search(bounded_handle(), |s| (s.m.tile_x, s.m.tile_y))
    }
    fn reset_bounded(&mut self) {
        with_search(bounded_handle(), |s| s.reset(self))
    }
    fn bounded_path(&mut self, include_visited: bool) -> (Vec<EePoint>, Vec<EePoint>) {
        with_search(bounded_handle(), |s| {
            let path = s.path();
            let visited = if include_visited { s.visited() } else { Vec::new() };
            (path, visited)
        })
    }
    fn start_bounded(&mut self, unit: u64, limit: i32, from: Tile, to: Tile) {
        with_search(bounded_handle(), |s| {
            s.cancel();
            {
                let mut g = s.goal_mut();
                g.max_revs = limit;
                g.start = point(from);
                g.goal = point(to);
                g.destination = point(to);
                g.rev_limit = -1;
            }
            s.set_unit(self, unit);
            s.goal_mut().is_bounded = true;
        })
    }
    fn release_bounded_modifier(&mut self) {
        with_search(bounded_handle(), PathSearch::release_modifier)
    }
    fn run_detour(&mut self, unit: u64, limit: i32, from: Tile, to: Tile) -> bool {
        with_search(bounded_handle(), |s| {
            s.goal_mut().max_revs = limit;
            s.set_unit(self, unit);
            {
                let mut g = s.goal_mut();
                g.flags[ACCEPT_NEAREST] = true;
                g.start = point(from);
                g.goal = point(to);
            }
            s.run(self);
            !s.goal().flags[FAILED]
        })
    }
    fn detour_points(&mut self) -> Vec<EePathPoint> {
        with_search(bounded_handle(), |s| s.points())
    }
    fn tile_points(&mut self, machine: u64) -> Vec<EePathPoint> {
        with_search(machine, |s| s.points())
    }
    fn tile_flags(&mut self, machine: u64) -> (bool, bool) {
        with_search(machine, |s| {
            let g = s.goal();
            (g.flags[ACCEPT_NEAREST], g.flags[TOOK_NEAREST])
        })
    }
    fn tile_kind(&mut self, machine: u64) -> i64 {
        with_search(machine, |s| i64::from(s.machine_type))
    }
}

/// A search's members as the path manager's dumps and its PMRQ capture read them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAStarPathSearchInfo {
    pub machine_type: i32,
    pub revs: i32,
    pub steps: i32,
    pub found: bool,
    pub max_revs: i32,
    pub rev_limit: i32,
    /// the storage's `mWidth`, `mHeight`; the machine's `mMapWidth`, `mMapHeight`
    pub width: i32,
    pub height: i32,
    pub map_width: i32,
    pub map_height: i32,
    /// with `storage`: the storage's bytes (`storage_save.rs`), their length and FNV-1a 32
    pub storage_len: u32,
    pub storage_hash: u32,
}

impl PathSearch {
    pub fn info(&self, storage: bool) -> EeAStarPathSearchInfo {
        let g = self.goal();
        let mut info = EeAStarPathSearchInfo {
            machine_type: self.machine_type,
            revs: self.m.revs,
            steps: self.m.steps,
            found: self.m.found,
            max_revs: g.max_revs,
            rev_limit: g.rev_limit,
            width: self.st.width,
            height: self.st.height,
            map_width: self.m.map_width,
            map_height: self.m.map_height,
            storage_len: 0,
            storage_hash: 0x811c_9dc5,
        };
        if storage {
            let bytes = self.st.to_bytes();
            info.storage_len = bytes.len() as u32;
            for b in bytes {
                info.storage_hash = (info.storage_hash ^ u32::from(b)).wrapping_mul(16_777_619);
            }
        }
        info
    }
}

/// A search's members (`search` a path machine's handle or the bounded machine); with `storage` its storage digest.
pub fn path_search_info(search: u64, storage: bool) -> EeAStarPathSearchInfo {
    read_world(|world| world.tile_searches.machines.get(&search).map(|s| s.info(storage)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::astar::flood::test_view;
    use crate::astar::world_view::EeAStarWorldView;
    use std::ffi::c_void;

    /// The fake host: the unit's facts, the references and modifier calls it saw.
    #[derive(Default)]
    struct Fake {
        refs: Vec<(bool, u64)>,
        blocked: Vec<EePoint>,
        walls: Vec<(usize, usize)>,
        map_size: i64,
        views: i64,
    }

    fn can_move_on(_: &EeAStarWorldView, _: *mut c_void, terrain: i32) -> bool {
        terrain == 0
    }
    fn are_passable(_: &EeAStarWorldView, _: *mut c_void, _: i32, _: i32, _: crate::astar::modifiers::Skip) -> bool {
        true
    }
    fn crowd_cost(_: &EeAStarWorldView, _: *mut c_void, _: i32, _: i32) -> i32 {
        0
    }
    fn is_wide(_: &EeAStarWorldView, _: *mut c_void) -> bool {
        false
    }

    impl TileWorld for Fake {
        fn map(&self) -> u64 {
            0x5000
        }
        fn map_size(&self, _: u64) -> i32 {
            self.map_size as i32
        }
        fn new_view(&mut self, _: u64) -> EeAStarViewCallbacks {
            let mut rows = vec![vec![0; self.map_size as usize]; self.map_size as usize];
            for &(x, y) in &self.walls {
                rows[y][x] = 1;
            }
            let mut cb = test_view::callbacks(rows);
            cb.can_move_on = can_move_on;
            cb.are_passable = are_passable;
            cb.crowd_cost = crowd_cost;
            cb.is_wide = is_wide;

            self.views += 1;
            cb
        }
        fn release_view(&mut self, _: EeAStarViewCallbacks) {
            self.views -= 1;
        }
        fn reference(&mut self, unit: u64, add: bool) {
            self.refs.push((add, unit));
        }
        fn goal_unit(&self, _: u64) -> (u16, bool) {
            (3, true)
        }
        fn unit_tiles(&self, _: u64) -> Vec<EePoint> {
            Vec::new()
        }
        fn blocked_tiles(&self, _: u64, _: EePoint, _: bool) -> Vec<EePoint> {
            self.blocked.clone()
        }
    }
    #[test]
    fn bounded_machine_reuses_one_map_and_releases_the_previous_map() {
        let mut fake = Fake::default();
        let first = fake.prepare_bounded(17);
        assert_ne!(first, 0);
        assert_eq!(bounded_handle(), first);
        assert_eq!(fake.prepare_bounded(17), first);
        let second = fake.prepare_bounded(18);
        assert_ne!(second, first);
        assert!(take_search(first).is_none());
        with_search(second, |s| {
            assert_eq!(s.map, 18);
            assert!(s.m.check_corners);
            assert_eq!(bounded_handle(), second);
            assert!(take_search(second).is_none());
        });
        fake.free_bounded();
        assert_eq!(bounded_handle(), 0);
        assert!(take_search(second).is_none());
    }

    #[test]
    fn a_path_search_goes_around_a_wall() {
        let mut fake = Fake { map_size: 8, walls: (1..=5).map(|y| (3, y)).collect(), ..Default::default() };
        let h = fake.new_tile(0x5000);
        fake.start_tile(h, TileStart { unit: 0x900, tiles: [(1, 3), (6, 3)], limit: -1, max_revs: -1 });
        with_search(h, |s| {
            assert_eq!(s.goal().continent, 3);
            assert!(s.goal().avoid_units);
            assert!(!s.run(&mut fake));
            let path = s.path();
            assert_eq!(path.first(), Some(&EePoint { x: 6, y: 3 }));
            assert_eq!(path.last(), Some(&EePoint { x: 1, y: 3 }));
            assert!(path.iter().all(|p| !(p.x == 3 && (1..=5).contains(&p.y))), "{path:?}");
            assert_eq!(s.goal().start_bounds, AStarRect { bottom: 6, left: 0, right: 4, top: 0 });
        });
        fake.delete_tile(h);
        assert_eq!(fake.refs, vec![(true, 0x900), (false, 0x900)]);
        assert_eq!(fake.views, 0);
    }

    #[test]
    fn blocked_tiles_are_marked_before_the_search() {
        let mut fake = Fake { map_size: 8, blocked: vec![EePoint { x: 2, y: 2 }], ..Default::default() };
        let mut s = PathSearch::new(false, 1, 0x5000);
        s.set_unit(&mut fake, 0x900);
        s.goal_mut().start = EePoint { x: 0, y: 2 };
        s.goal_mut().goal = EePoint { x: 4, y: 2 };
        s.run(&mut fake);
        let notes = s.view_cb.as_ref().unwrap().view.notes.take();
        assert_eq!(notes[0], (EV_MARK_TILE, [2, 2, 0, 0, 0], 0));
        assert!(!s.path().contains(&EePoint { x: 2, y: 2 }));
        // the goal's offsets on the points
        assert_eq!(s.points()[0], EePathPoint { x: 4.5, y: 2.5, z: 0.0 });
        s.destroy(&mut fake);
    }

    #[test]
    fn the_saved_search_comes_back() {
        let mut fake = Fake { map_size: 8, ..Default::default() };
        let mut s = PathSearch::new(false, 1, 0x5000);
        s.set_unit(&mut fake, 0x900);
        s.goal_mut().start = EePoint { x: 0, y: 0 };
        s.goal_mut().goal = EePoint { x: 7, y: 7 };
        s.goal_mut().max_revs = 3;
        s.run(&mut fake);
        let mut rec = EePathSavedMachine::default();
        let mut lists = EePathSavedLists::default();
        assert!(s.save(&mut rec, &mut lists));
        let mut t = PathSearch::new(false, 1, 0x5000);
        assert!(t.load(&mut fake, &rec, &lists, 0x901));
        let mut rec2 = EePathSavedMachine::default();
        let mut lists2 = EePathSavedLists::default();
        assert!(t.save(&mut rec2, &mut lists2));
        assert_eq!(rec, rec2);
        assert_eq!(lists, lists2);
        assert_eq!(t.goal().unit, 0x901);
        t.destroy(&mut fake);
        s.destroy(&mut fake);
    }
}
