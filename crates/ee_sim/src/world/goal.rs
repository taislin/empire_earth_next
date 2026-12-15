//! Owned simulation goal storage (`Goal`, `GoalKind`, `Goals` arena; Phase 3 WP-D).
//!
//! Replaces the heap-allocated `EeUnitsGoalBase` boxes, `GOAL_COUNTER`, and the 11 per-kind
//! `Mutex<BTreeMap<u64, State>>` tables (`BUILDS`, `CASTS`, `EXPLORES`, `GATHERS`, `LOADS`,
//! `LOCATIONS`, `PATROLS`, `UNLOADS`, and `combat::goal_objects::GOALS`) with a single
//! `Arena<GoalId, Goal>` where each goal carries its base fields and its [`GoalKind`] state.

#![allow(clippy::unnecessary_cast)]

use crate::arena::Arena;
use crate::combat::goal_attack::EeCombatAttackGoal;
use crate::combat::goal_heal::EeCombatHealGoal;
use crate::combat::goal_objects::GroundGoal;
use crate::ids::GoalId;
use crate::units::build::Build;
use crate::units::calamity::Cast;
use crate::units::explore::Explore;
use crate::units::gather::Gather;
use crate::units::load::Load;
use crate::units::location::EeUnitsLocationGoal;
use crate::units::patrol::Patrol;
use crate::units::unload::Unload;

/// `kActionIdle`
pub const ACTION_IDLE: u32 = 5000;

/// Per-kind state owned by a [`Goal`].
#[derive(Clone, Debug, Default)]
pub enum GoalKind {
    #[default]
    Empty,
    Location(EeUnitsLocationGoal),
    AttackUnit(EeCombatAttackGoal),
    AttackGround(GroundGoal),
    Build(Build),
    Gather(Gather),
    /// Orders can retain immutable manifests across host calls. Only a
    /// concurrent snapshot requires copying the passenger vectors on edit.
    Load(std::sync::Arc<Load>),
    Unload(Unload),
    Patrol(Patrol),
    Explore(Explore),
    Calamity(Cast),
    Heal(EeCombatHealGoal),
}

/// Owned unit goal stored in [`Goals`].
#[derive(Clone, Debug)]
pub struct Goal {
    pub is_active: bool,
    pub kind: u8,
    pub action: u32,
    pub start_time: u32,
    pub creation_time: u32,
    pub id: u32,
    pub path_attempts: i32,
    pub b1c: bool,
    pub b1d: bool,
    pub state: GoalKind,
}

impl Default for Goal {
    fn default() -> Self {
        Self {
            is_active: false,
            kind: 0,
            action: 0,
            start_time: 0,
            creation_time: 0,
            id: 0,
            path_attempts: 0,
            b1c: false,
            b1d: false,
            state: GoalKind::Empty,
        }
    }
}

/// Arena of live simulation goals and the monotonic `sGoalCounter` (H7).
#[derive(Debug)]
pub struct Goals {
    pub(crate) service: Option<crate::units::goal_obj::GoalServiceFn>,
    arena: Arena<GoalId, Goal>,
    counter: u32,
    /// Unit-test fallback for synthetic non-arena `u64` goal handles passed directly to kind-table helpers.
    #[cfg(test)]
    test_fallback: std::collections::BTreeMap<u64, GoalKind>,
}

impl Default for Goals {
    fn default() -> Self {
        Self::new()
    }
}

impl Goals {
    /// Attach this session's game operations. Standalone worlds have no game callbacks.
    pub fn set_service(&mut self, service: crate::units::goal_obj::GoalServiceFn) {
        self.service = Some(service);
    }

    /// Creates an empty goal arena with `sGoalCounter = 0`.
    pub fn new() -> Self {
        Self {
            service: None,
            arena: Arena::new(),
            counter: 0,
            #[cfg(test)]
            test_fallback: std::collections::BTreeMap::new(),
        }
    }

    /// Allocates a new active, idle goal of `kind` with the next `sGoalCounter` id and `creation_time`.
    pub fn alloc(&mut self, kind: u8, arg: bool, creation_time: u32) -> GoalId {
        self.counter = self.counter.wrapping_add(1);
        let id = self.counter;
        self.arena.insert(Goal {
            is_active: true,
            kind,
            action: ACTION_IDLE,
            start_time: 0,
            creation_time,
            id,
            path_attempts: 0,
            b1c: arg,
            b1d: false,
            state: GoalKind::Empty,
        })
    }

    /// Returns a shared reference to the live goal for `id`, if present.
    pub fn get(&self, id: GoalId) -> Option<&Goal> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to the live goal for `id`, if present.
    pub fn get_mut(&mut self, id: GoalId) -> Option<&mut Goal> {
        self.arena.get_mut(id)
    }

    /// Looks up a live goal by its transitional `u64` handle.
    pub fn get_raw(&self, raw: u64) -> Option<&Goal> {
        self.arena.get(GoalId::from_raw(raw)?)
    }

    pub(crate) fn kind_id(&self, raw: u64) -> (u8, u32) {
        self.get_raw(raw).map_or((0, 0), |g| (g.kind, g.id))
    }

    /// Loading a goal should not consume a new ID. Its saved record supplies
    /// the real ID after the empty goal has been initialized.
    pub(crate) fn return_load_id(&mut self, raw: u64) {
        let previous = self.counter_back();
        if let Some(goal) = self.get_raw_mut(raw) {
            goal.id = previous;
        }
    }

    /// Mutably looks up a live goal by its transitional `u64` handle.
    pub fn get_raw_mut(&mut self, raw: u64) -> Option<&mut Goal> {
        self.arena.get_mut(GoalId::from_raw(raw)?)
    }

    /// Removes and returns the goal for `id`, if present.
    pub fn remove(&mut self, id: GoalId) -> Option<Goal> {
        self.arena.remove(id)
    }

    /// Removes a goal by its transitional `u64` handle.
    pub fn remove_raw(&mut self, raw: u64) -> Option<Goal> {
        let id = GoalId::from_raw(raw)?;
        self.arena.remove(id)
    }

    /// Returns the number of live goals in the arena.
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no goals are currently live.
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all goals and resets the goal counter to 0.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.counter = 0;
        #[cfg(test)]
        self.test_fallback.clear();
    }

    /// Current value of `sGoalCounter`.
    pub fn counter(&self) -> u32 {
        self.counter
    }

    /// Sets `sGoalCounter` (player load).
    pub fn set_counter(&mut self, value: u32) {
        self.counter = value;
    }

    /// Decrements `sGoalCounter` by 1 and returns the new value (`CreateGoal` hand-back).
    pub fn counter_back(&mut self) -> u32 {
        self.counter = self.counter.wrapping_sub(1);
        self.counter
    }

    /// Reads the [`GoalKind`] state for a transitional `u64` goal handle.
    pub fn kind_state(&self, raw: u64) -> Option<&GoalKind> {
        if let Some(g) = self.get_raw(raw) {
            return Some(&g.state);
        }
        #[cfg(test)]
        if let Some(s) = self.test_fallback.get(&raw) {
            return Some(s);
        }
        None
    }

    /// Borrow kind state for an in-place edit. A stale id never addresses its replacement.
    pub(crate) fn kind_state_mut(&mut self, raw: u64) -> Option<&mut GoalKind> {
        if let Some(g) = GoalId::from_raw(raw).and_then(|id| self.arena.get_mut(id)) {
            return Some(&mut g.state);
        }
        #[cfg(test)]
        if let Some(s) = self.test_fallback.get_mut(&raw) {
            return Some(s);
        }
        None
    }

    /// Stores the [`GoalKind`] state for a transitional `u64` goal handle.
    pub fn set_kind_state(&mut self, raw: u64, state: GoalKind) {
        if let Some(g) = self.get_raw_mut(raw) {
            g.state = state;
        } else {
            #[cfg(test)]
            self.test_fallback.insert(raw, state);
        }
    }

    /// Resets the [`GoalKind`] state for a transitional `u64` goal handle to [`GoalKind::Empty`] and returns the
    /// previous state if any.
    pub fn take_kind_state(&mut self, raw: u64) -> Option<GoalKind> {
        self.replace_kind_state(raw, None)
    }

    /// Install or clear a goal's state before returning the old references to the caller for release.
    pub(crate) fn replace_kind_state(&mut self, raw: u64, state: Option<GoalKind>) -> Option<GoalKind> {
        if let Some(g) = self.get_raw_mut(raw) {
            return Some(std::mem::replace(&mut g.state, state.unwrap_or_default()));
        }
        #[cfg(test)]
        {
            match state {
                Some(state) => self.test_fallback.insert(raw, state),
                None => self.test_fallback.remove(&raw),
            }
        }
        #[cfg(not(test))]
        None
    }

    /// Resets the [`GoalKind`] state for a transitional `u64` goal handle to [`GoalKind::Empty`].
    pub fn clear_kind_state(&mut self, raw: u64) {
        let _ = self.take_kind_state(raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_arena_alloc_counter_and_stale_key() {
        let mut goals = Goals::new();
        assert!(goals.is_empty());
        let id1 = goals.alloc(1, true, 100);
        let id2 = goals.alloc(4, false, 200);
        assert_eq!(goals.len(), 2);
        assert_eq!(goals.counter(), 2);

        let g1 = goals.get(id1).unwrap();
        assert!(g1.is_active && g1.b1c && !g1.b1d && g1.kind == 1 && g1.id == 1 && g1.creation_time == 100);
        let g2 = goals.get(id2).unwrap();
        assert_eq!(g2.id, 2);

        goals.set_kind_state(id1.to_raw(), GoalKind::Location(EeUnitsLocationGoal { yaw: 1.25, ..Default::default() }));
        assert!(matches!(goals.kind_state(id1.to_raw()), Some(GoalKind::Location(l)) if l.yaw == 1.25));

        assert!(goals.remove(id1).is_some());
        assert!(goals.get(id1).is_none());
        assert!(goals.get_raw(id1.to_raw()).is_none());

        assert_eq!(goals.counter_back(), 1);
        goals.set_counter(42);
        assert_eq!(goals.counter(), 42);
    }
}
