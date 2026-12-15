//! The C ABI of the tile searches' storage and machine. The C++ storage classes (`EEAIAStarStorage` and the
//! classes over it) own one `EeAStarStorage` each and forward to it; the C++ machine's `Run` calls `ee_astar_start`
//! and `ee_astar_expand` with its goal behind `EeAStarCallbacks`.
//!
//! While `ee_astar_start` / `ee_astar_expand` run, the callbacks must not call any `ee_astar_*` function on the same
//! storage: what the goals read of the storage during a search comes in the callbacks' arguments.

use crate::astar::area_goals::{AreaView, EeAStarBlocker, EeAStarContinentInfo, EeAStarPathAreaInfo};
use crate::astar::goals::View;
use crate::astar::graph::{self, GraphStorage};
use crate::astar::modifiers::{ModView, Skip, Unit};
use crate::astar::path_goals::PathView;
use crate::astar::storage::{Storage, NIL};
use crate::astar::world_view::EeAStarWorldView;
pub use ee_base::sparse::EeSparseArray;
use std::ffi::c_void;

/// A node as the goals and the capture see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAStarNodeView {
    pub x: i32,
    pub y: i32,
    pub cost: u32,
    pub path_cost: i32,
    pub estimate: i32,
    pub has_parent: bool,
    pub parent_x: i32,
    pub parent_y: i32,
}

pub(crate) fn view(s: &Storage, node: i32) -> EeAStarNodeView {
    let n = s.node(node);
    let (has_parent, parent_x, parent_y) =
        if n.parent != NIL { (true, s.node(n.parent).x, s.node(n.parent).y) } else { (false, 0, 0) };
    EeAStarNodeView {
        x: n.x,
        y: n.y,
        cost: n.cost,
        path_cost: n.path_cost,
        estimate: n.estimate,
        has_parent,
        parent_x,
        parent_y,
    }
}

/// A goal's view (`EEAIAStarView`), as Rust function pointers over [`EeAStarWorldView`].
#[derive(Debug)]
pub struct EeAStarViewCallbacks {
    pub view: EeAStarWorldView,
    pub has_tile: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
    pub terrain: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub is_edge: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
    pub height_level: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub continent_id: fn(v: &EeAStarWorldView, x: i32, y: i32) -> u16,
    /// a choke tile at `index` (its area serial)
    pub choke_tile: fn(v: &EeAStarWorldView, index: i32) -> Option<u32>,
    // the modifiers' queries (`modifiers::ModView`)
    pub ai_value: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub tile_flag: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub can_move_on: fn(v: &EeAStarWorldView, walker: Unit, terrain: i32) -> bool,
    pub are_passable: fn(v: &EeAStarWorldView, walker: Unit, x: i32, y: i32, skip: Skip) -> bool,
    pub formation_rank: fn(v: &EeAStarWorldView, walker: Unit) -> i32,
    pub step_blocker: fn(v: &EeAStarWorldView, walker: Unit, sea: bool, x: i32, y: i32) -> bool,
    pub unit_region_state: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub epoch: fn(v: &EeAStarWorldView, walker: Unit) -> i32,
    pub is_alone: fn(v: &EeAStarWorldView, walker: Unit) -> bool,
    pub water_state: fn(v: &EeAStarWorldView, walker: Unit) -> i32,
    pub is_sea_going: fn(v: &EeAStarWorldView, walker: Unit) -> bool,
    pub has_hill: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
    pub random_at_most: fn(v: &EeAStarWorldView, chance: f32) -> bool,
    // the path goals' queries (`path_goals::PathView`)
    pub crowd_cost: fn(v: &EeAStarWorldView, walker: Unit, x: i32, y: i32) -> i32,
    pub is_wide: fn(v: &EeAStarWorldView, walker: Unit) -> bool,
    pub ignores_formation: fn(v: &EeAStarWorldView, walker: Unit) -> bool,
    pub rank_probe_blocked: fn(v: &EeAStarWorldView, walker: Unit, continent_id: u16, x: i32, y: i32) -> bool,
    pub can_enter: fn(v: &EeAStarWorldView, modifier: *mut c_void, x: i32, y: i32, at_goal: bool) -> bool,
    #[allow(clippy::type_complexity)]
    pub modifier_cost: fn(
        v: &EeAStarWorldView,
        modifier: *mut c_void,
        from_x: i32,
        from_y: i32,
        x: i32,
        y: i32,
        parent_x: i32,
        parent_y: i32,
    ) -> i32,
    // the area fills' queries (`area_goals::AreaView`)
    pub has_units: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
    pub continent_at: fn(v: &EeAStarWorldView, x: i32, y: i32) -> EeAStarContinentInfo,
    pub tile_value: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub path_area_at: fn(v: &EeAStarWorldView, x: i32, y: i32) -> EeAStarPathAreaInfo,
    pub path_area: fn(v: &EeAStarWorldView, id: u16) -> EeAStarPathAreaInfo,
    pub stored_path_area_id:
        fn(v: &EeAStarWorldView, storage: Option<&crate::astar::flood::EeAStarFlood>, x: i32, y: i32) -> u16,
    pub resource_kind: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub has_blocker: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
    pub first_blocker_id: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub first_blocker: fn(v: &EeAStarWorldView, x: i32, y: i32) -> EeAStarBlocker,
    pub first_obstacle_id: fn(v: &EeAStarWorldView, x: i32, y: i32) -> i32,
    pub own_wall_first: fn(v: &EeAStarWorldView, x: i32, y: i32, player_id: i32) -> bool,
    pub area_gate_owner: fn(v: &EeAStarWorldView, x: i32, y: i32, player_id: i32) -> i32,
    pub sector_gate_owner: fn(v: &EeAStarWorldView, x: i32, y: i32, player_id: i32) -> i32,
    pub live_dock: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
    pub live_space_dock: fn(v: &EeAStarWorldView, x: i32, y: i32) -> bool,
}

pub(crate) struct CView<'a>(pub(crate) &'a EeAStarViewCallbacks);

impl CView<'_> {
    pub(crate) fn notes(&self) -> &crate::astar::search_note::Notes {
        &self.0.view.notes
    }
}

impl View for CView<'_> {
    fn has_tile(&mut self, x: i32, y: i32) -> bool {
        (self.0.has_tile)(&self.0.view, x, y)
    }
    fn terrain(&mut self, x: i32, y: i32) -> i32 {
        (self.0.terrain)(&self.0.view, x, y)
    }
    fn is_edge(&mut self, x: i32, y: i32) -> bool {
        (self.0.is_edge)(&self.0.view, x, y)
    }
    fn height_level(&mut self, x: i32, y: i32) -> i32 {
        (self.0.height_level)(&self.0.view, x, y)
    }
    fn continent_id(&mut self, x: i32, y: i32) -> u16 {
        (self.0.continent_id)(&self.0.view, x, y)
    }
    fn choke_tile(&mut self, index: i32) -> Option<u32> {
        (self.0.choke_tile)(&self.0.view, index)
    }
}

impl ModView for CView<'_> {
    fn ai_value(&mut self, x: i32, y: i32) -> i32 {
        (self.0.ai_value)(&self.0.view, x, y)
    }
    fn tile_flag(&mut self, x: i32, y: i32) -> i32 {
        (self.0.tile_flag)(&self.0.view, x, y)
    }
    fn can_move_on(&mut self, walker: Unit, terrain: i32) -> bool {
        (self.0.can_move_on)(&self.0.view, walker, terrain)
    }
    fn are_passable(&mut self, walker: Unit, x: i32, y: i32, skip: Skip) -> bool {
        (self.0.are_passable)(&self.0.view, walker, x, y, skip)
    }
    fn formation_rank(&mut self, walker: Unit) -> i32 {
        (self.0.formation_rank)(&self.0.view, walker)
    }
    fn step_blocker(&mut self, walker: Unit, sea: bool, x: i32, y: i32) -> bool {
        (self.0.step_blocker)(&self.0.view, walker, sea, x, y)
    }
    fn unit_region_state(&mut self, x: i32, y: i32) -> i32 {
        (self.0.unit_region_state)(&self.0.view, x, y)
    }
    fn epoch(&mut self, walker: Unit) -> i32 {
        (self.0.epoch)(&self.0.view, walker)
    }
    fn is_alone(&mut self, walker: Unit) -> bool {
        (self.0.is_alone)(&self.0.view, walker)
    }
    fn water_state(&mut self, walker: Unit) -> i32 {
        (self.0.water_state)(&self.0.view, walker)
    }
    fn is_sea_going(&mut self, walker: Unit) -> bool {
        (self.0.is_sea_going)(&self.0.view, walker)
    }
    fn has_hill(&mut self, x: i32, y: i32) -> bool {
        (self.0.has_hill)(&self.0.view, x, y)
    }
    fn random_at_most(&mut self, chance: f32) -> bool {
        (self.0.random_at_most)(&self.0.view, chance)
    }
}

impl AreaView for CView<'_> {
    fn has_units(&mut self, x: i32, y: i32) -> bool {
        (self.0.has_units)(&self.0.view, x, y)
    }
    fn continent_at(&mut self, x: i32, y: i32) -> EeAStarContinentInfo {
        (self.0.continent_at)(&self.0.view, x, y)
    }
    fn tile_value(&mut self, x: i32, y: i32) -> i32 {
        (self.0.tile_value)(&self.0.view, x, y)
    }
    fn path_area_at(&mut self, x: i32, y: i32) -> EeAStarPathAreaInfo {
        (self.0.path_area_at)(&self.0.view, x, y)
    }
    fn path_area(&mut self, id: u16) -> EeAStarPathAreaInfo {
        (self.0.path_area)(&self.0.view, id)
    }
    fn stored_path_area_id(&mut self, storage: Option<&crate::astar::flood::EeAStarFlood>, x: i32, y: i32) -> u16 {
        (self.0.stored_path_area_id)(&self.0.view, storage, x, y)
    }
    fn resource_kind(&mut self, x: i32, y: i32) -> i32 {
        (self.0.resource_kind)(&self.0.view, x, y)
    }
    fn has_blocker(&mut self, x: i32, y: i32) -> bool {
        (self.0.has_blocker)(&self.0.view, x, y)
    }
    fn first_blocker_id(&mut self, x: i32, y: i32) -> i32 {
        (self.0.first_blocker_id)(&self.0.view, x, y)
    }
    fn first_blocker(&mut self, x: i32, y: i32) -> EeAStarBlocker {
        (self.0.first_blocker)(&self.0.view, x, y)
    }
    fn first_obstacle_id(&mut self, x: i32, y: i32) -> i32 {
        (self.0.first_obstacle_id)(&self.0.view, x, y)
    }
    fn own_wall_first(&mut self, x: i32, y: i32, player_id: i32) -> bool {
        (self.0.own_wall_first)(&self.0.view, x, y, player_id)
    }
    fn area_gate_owner(&mut self, x: i32, y: i32, player_id: i32) -> i32 {
        (self.0.area_gate_owner)(&self.0.view, x, y, player_id)
    }
    fn sector_gate_owner(&mut self, x: i32, y: i32, player_id: i32) -> i32 {
        (self.0.sector_gate_owner)(&self.0.view, x, y, player_id)
    }
    fn live_dock(&mut self, x: i32, y: i32) -> bool {
        (self.0.live_dock)(&self.0.view, x, y)
    }
    fn live_space_dock(&mut self, x: i32, y: i32) -> bool {
        (self.0.live_space_dock)(&self.0.view, x, y)
    }
}

impl PathView for CView<'_> {
    fn crowd_cost(&mut self, walker: Unit, x: i32, y: i32) -> i32 {
        (self.0.crowd_cost)(&self.0.view, walker, x, y)
    }
    fn is_wide(&mut self, walker: Unit) -> bool {
        (self.0.is_wide)(&self.0.view, walker)
    }
    fn ignores_formation(&mut self, walker: Unit) -> bool {
        (self.0.ignores_formation)(&self.0.view, walker)
    }
    fn rank_probe_blocked(&mut self, walker: Unit, continent_id: u16, x: i32, y: i32) -> bool {
        (self.0.rank_probe_blocked)(&self.0.view, walker, continent_id, x, y)
    }
    fn can_enter(&mut self, modifier: *mut c_void, x: i32, y: i32, at_goal: bool) -> bool {
        (self.0.can_enter)(&self.0.view, modifier, x, y, at_goal)
    }
    fn modifier_cost(
        &mut self,
        modifier: *mut c_void,
        from_x: i32,
        from_y: i32,
        x: i32,
        y: i32,
        px: i32,
        py: i32,
    ) -> i32 {
        (self.0.modifier_cost)(&self.0.view, modifier, from_x, from_y, x, y, px, py)
    }
}

// (the modifiers' slots: modifier_obj.rs, over modifiers.rs)

/// A graph node as the capture sees it (`EEAIAStarGraphStorage::CaptureNodes`): the parent's index in `parent_x`
/// and the node's own index in `parent_y`.
pub(crate) fn graph_view(s: &GraphStorage, node: i32) -> EeAStarNodeView {
    let n = s.node(node);
    EeAStarNodeView {
        x: n.x,
        y: n.y,
        cost: n.cost,
        path_cost: n.path_cost,
        estimate: n.estimate,
        has_parent: n.parent != graph::NIL,
        parent_x: if n.parent != graph::NIL { s.node(n.parent).index } else { 0 },
        parent_y: n.index,
    }
}
