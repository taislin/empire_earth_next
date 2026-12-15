//! The world's active unit lists as one object (`EEWorld`'s `mActivateQueue`, `mDeactivateQueue`, `mActiveUnits`
//! and, through [`crate::units::order`], `mUpdateUnits`): the queues of units to start and stop stepping, the set of
//! the stepped units, and the moves between them (`ActivateUnit`, `DeactivateUnit`, `UpdateActiveUnits`,
//! `RebuildActiveUnits`, `Clear`'s and a load's). Units are their handle ids (`EEUnitHandleID`: the unit's id).
//!
//! The C++ keeps the units' reference counts: every move says which unit gains or loses references, and the C++
//! applies each change when it is reported (a unit whose last reference goes is freed then, as the C++'s loops freed
//! it), with no lock of this object held over the call.
//!
//! Determinism: vectors in the deques' order and a `BTreeSet` (`std::map`'s order by id); nothing hashes.

use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::units::ffi::UnitIds;
use crate::units::order::UpdateOrder;

/// Unit lists tracked by the tick and persisted in save order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepList {
    Update,
    Activate,
    Deactivate,
}

impl StepList {
    pub const SAVE_ORDER: [Self; 3] = [Self::Update, Self::Activate, Self::Deactivate];

    pub(super) fn ids<'a>(self, lists: &'a ActiveLists, order: &'a UpdateOrder) -> &'a [u32] {
        match self {
            Self::Update => order.ids(),
            Self::Activate => &lists.activate,
            Self::Deactivate => &lists.deactivate,
        }
    }
}

/// The queues and the stepped set.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct ActiveLists {
    /// Each pair holds both unit references until the physics flush.
    swaps: Vec<[usize; 2]>,
    /// `mActivateQueue` (each entry holds a reference)
    pub activate: Vec<u32>,
    /// `mDeactivateQueue` (each entry holds a reference)
    pub deactivate: Vec<u32>,
    /// Waiting deactivations before assignment of an RTS id. Each holds its unit alive.
    unborn: Vec<u64>,
    /// Ordered (unit, creator) pairs. Each entry holds its unit alive until flush.
    pub(crate) placements: Vec<(u64, u64)>,
    /// `mActiveUnits`' keys (each holds a reference, as does its entry in the stepped list)
    pub active: BTreeSet<u32>,
}

impl ActiveLists {
    fn activate(&mut self, id: u32) -> bool {
        if self.activate.contains(&id) {
            return false;
        }
        self.activate.push(id);
        true
    }

    fn deactivate(&mut self, id: u32) -> bool {
        if self.deactivate.contains(&id) {
            return false;
        }
        self.deactivate.push(id);
        true
    }

    /// Even after assignment of an id, the waiting queue keeps its reference
    /// until it drains at the start of the tick.
    pub(super) fn deactivate_unit(&mut self, unit: u64, id: u32) -> bool {
        if self.unborn.contains(&unit) {
            return false;
        }
        if id == u32::MAX {
            self.unborn.push(unit);
            true
        } else {
            self.deactivate(id)
        }
    }
}

/// The earliest matching pair determines the role, even when a unit is
/// replaced twice before the world flushes.
fn classify(swaps: &[[usize; 2]], unit: usize, facts: impl Fn(usize) -> (u64, bool)) -> i32 {
    let Some(&[old, new]) = swaps.iter().find(|pair| pair.contains(&unit)) else { return 0 };
    let (from, was_citizen) = facts(old);
    let (to, citizen) = facts(new);
    let kind = match (from == to, was_citizen, citizen) {
        (false, _, _) => 2,
        (true, true, false) => 5,
        (true, false, true) => 6,
        _ => 1,
    };
    if old == unit {
        kind
    } else {
        kind + 2
    }
}

/// Resolve the first matching replacement in the caller's unit snapshot.
/// Keep staged player handles in comparisons during load and conversion.
pub(crate) fn swap_kind(w: &crate::World, unit: u64) -> i32 {
    if w.units().get_by_handle(unit).is_none() {
        return 0;
    }
    classify(&w.active_lists.swaps, unit as usize, |handle| {
        let u = w.units().get_by_handle(handle as u64).expect("referenced swap unit");
        (crate::units::rec::player_handle_in(w, u.rts.mPlayer), u.complex.mIsCitizen)
    })
}

impl ActiveLists {
    fn start(&mut self, order: &mut UpdateOrder, id: u32) {
        order.push(id);
        self.active.insert(id);
    }

    pub const fn new() -> Self {
        ActiveLists {
            swaps: Vec::new(),
            activate: Vec::new(),
            deactivate: Vec::new(),
            unborn: Vec::new(),
            placements: Vec::new(),
            active: BTreeSet::new(),
        }
    }
}

/// Rebuild the stepping order after the old queues have released their references.
/// Walking the placement chain and retaining units never dispatches callbacks.
pub fn start_placed(world: &mut crate::World) {
    fn candidate(world: &crate::World, unit: &crate::world::Unit) -> Option<(crate::ids::UnitId, u32)> {
        let key = unit.unit.mComplexUnit?;
        let cx = world.units().get(key)?;
        if cx.complex.mPreviousPart.is_some()
            || cx.rts.mTileX == -10000
            || world.class(cx.unit.mUnitClass?)?.fields.mUnitType
                == crate::units::select::EE_UNIT_TYPE_PATH_POINT as u32
            || (world.class(unit.unit.mUnitClass?)?.fields.mIsInactive && cx.unit.mHitPoints > 0)
        {
            return None;
        }
        Some((key, cx.rts.mUnitID))
    }
    let mut next = world.units().chain_first;
    while let Some(unit) = next.and_then(|key| world.units().get(key)) {
        next = unit.tile_node.and_then(|link| world.units().id_of_handle(link.next as u64));
        if let Some((key, id)) = candidate(world, unit) {
            world.active_lists.start(&mut world.update_order, id);
            // The stepped list and active set each hold a reference.
            world.units_mut().add_holder(key);
            world.units_mut().add_holder(key);
        }
    }
}

/// Active lists use the caller's session or an already borrowed World.
pub enum Lists<'a> {
    /// A sequence of short borrows from the game session, separated by callbacks.
    Session(&'a dyn crate::world::game_hooks::GameWorld),
    /// Borrowed directly from an already-locked [`crate::World`].
    InWorld(&'a RefCell<&'a mut crate::World>),
    /// A test's own lists (no global `World` touched).
    Local { lists: &'a RefCell<ActiveLists>, order: &'a RefCell<UpdateOrder> },
}

pub(crate) struct Roster<'a> {
    pub(crate) ids: &'a UnitIds,
    pub(crate) units: &'a mut crate::world::unit::Units,
    pub(crate) classes: &'a crate::world::UnitClassTable,
}

impl<'a> Lists<'a> {
    /// Both references must survive notification and release callbacks.
    /// If a swap names the same generation twice it needs both holders.
    pub(crate) fn queue_swap(&self, old: u64, new: u64) {
        self.with_lists(|lists, _, roster| {
            if let Some(roster) = roster {
                for handle in [old, new] {
                    if let Some(key) = roster.units.id_of_handle(handle) {
                        roster.units.add_holder(key);
                    }
                }
            }
            lists.swaps.push([old as usize, new as usize]);
        });
    }

    /// Keep the queue visible to swap-kind queries until notifications
    /// and releases have run. Either may enqueue more swaps.
    pub fn flush_swaps(&self, mut notify: impl FnMut(&[[usize; 2]]), mut apply: impl FnMut(usize, usize)) {
        let swaps = self.with_lists(|lists, _, _| lists.swaps.clone());
        if swaps.is_empty() {
            return;
        }
        notify(&swaps);
        let mut index = 0;
        while let Some([old, new]) = self.with_lists(|lists, _, _| lists.swaps.get(index).copied()) {
            apply(old, new);
            index += 1;
        }
        self.with_lists(|lists, _, _| lists.swaps.clear());
    }

    /// The registry, pending lists and update order belong to the same World.
    fn with_lists<R>(&self, f: impl FnOnce(&mut ActiveLists, &mut UpdateOrder, Option<Roster<'_>>) -> R) -> R {
        match self {
            Lists::Session(owner) => owner.update(|world| world.with_active_lists(f)),
            Lists::InWorld(w) => w.borrow_mut().with_active_lists(f),
            Lists::Local { lists, order } => f(&mut lists.borrow_mut(), &mut order.borrow_mut(), None),
        }
    }

    /// `ActivateUnit` after its checks: queued unless already queued -> true when queued (the C++ takes a reference).
    pub fn activate(&self, id: u32) -> bool {
        self.with_lists(|lists, _, _| lists.activate(id))
    }

    /// Queue a known id. A waiting unit's reference transfers on insertion.
    pub fn deactivate(&self, id: u32) -> bool {
        self.with_lists(|lists, _, _| lists.deactivate(id))
    }

    /// Validate the class, enqueue and retain the same generation before
    /// releasing the roster. Path points never step. Unassigned units may
    /// wait for deactivation only.
    pub(crate) fn queue_unit(&self, handle: u64, activate: bool) {
        const UNIT_TYPE_PATH_POINT: u32 = 0xdf;
        self.with_lists(|lists, _, roster| {
            let Some(roster) = roster else { return };
            let Some(key) = roster.units.id_of_handle(handle) else { return };
            let Some(unit) = roster.units.get(key) else { return };
            let Some(class) = unit.unit.mUnitClass.and_then(|id| roster.classes.get(id)) else { return };
            if class.fields.mUnitType == UNIT_TYPE_PATH_POINT {
                return;
            }
            let id = unit.rts.mUnitID;
            let queued =
                if activate { id != u32::MAX && lists.activate(id) } else { lists.deactivate_unit(handle, id) };
            if queued {
                roster.units.add_holder(key);
            }
        });
    }

    /// Placement callbacks may reenter. Iterate a snapshot, then take the actual queue.
    pub(crate) fn placements(&self, check: impl FnOnce(&crate::world::unit::Units)) -> Vec<(u64, u64)> {
        self.with_lists(|l, _, roster| {
            if let Some(roster) = roster {
                check(roster.units);
            }
            l.placements.clone()
        })
    }

    pub fn take_placements(&self) -> Vec<(u64, u64)> {
        self.with_lists(|l, _, _| std::mem::take(&mut l.placements))
    }

    /// Drain in insertion order, releasing the list borrow before any final dereference.
    pub fn take_unborn(&self) -> Vec<u64> {
        self.with_lists(|lists, _, _| std::mem::take(&mut lists.unborn))
    }

    /// Process born units first, then activate and deactivate in queue order.
    /// Every final release may re-enter simulation and change the next holder.
    #[cfg(not(test))]
    pub fn update_active_units(&self) {
        use crate::units::cu_fwd_view::unit_dereference;
        self.queue_born(unit_dereference);
        self.update(&mut |id, delta| self.adjust_holders(id, delta, |unit| unit_dereference(unit as u64)));
    }

    /// Transfer a waiting holder to the deactivation queue only if its unit
    /// has received an ID and is not already queued. A final release can
    /// reenter, so drain once and look up each subsequent ID afresh.
    pub fn queue_born(&self, mut release: impl FnMut(u64)) {
        for handle in self.take_unborn() {
            let transferred = self.with_lists(|lists, _, roster| {
                let Some(roster) = roster else { return false };
                let Some(unit) = roster.units.get_by_handle(handle) else { return false };
                let id = unit.rts.mUnitID;
                id != u32::MAX && lists.deactivate(id)
            });
            if !transferred {
                release(handle);
            }
        }
    }

    /// Resolve the held generation and retain it for the order and set
    /// together. Last releases must run after the roster borrow ends.
    pub fn adjust_holders(&self, id: u32, delta: i32, mut release: impl FnMut(usize)) {
        let handle = self.with_lists(|_, _, roster| {
            let Some(roster) = roster else { return 0 };
            let handle = roster.ids.resolve(id, crate::units::ffi::UnitLookup::Held);
            if delta > 0 {
                if let Some(key) = roster.units.id_of_handle(handle as u64) {
                    for _ in 0..delta {
                        roster.units.add_holder(key);
                    }
                }
            }
            handle
        });
        if handle != 0 {
            for _ in delta..0 {
                release(handle);
            }
        }
    }

    /// `UpdateActiveUnits` after the born deactivations joined the queue: each queued unit not stepped yet starts
    /// (the stepped list's back, the set; two references), each queued unit stepped stops (two references go); every
    /// queue entry's own reference goes. `refs(id, delta)` applies a unit's change as it is made.
    pub fn update(&self, refs: &mut dyn FnMut(u32, i32)) {
        let queue = self.with_lists(|l, _, _| std::mem::take(&mut l.activate));
        for id in queue {
            let start = self.with_lists(|l, o, _| {
                let inserted = l.active.insert(id);
                if inserted {
                    o.push(id);
                }
                inserted
            });
            if start {
                refs(id, 2);
            }
            refs(id, -1);
        }
        let queue = self.with_lists(|l, _, _| std::mem::take(&mut l.deactivate));
        for id in queue {
            let stopped = self.with_lists(|l, o, _| {
                if l.active.contains(&id) && o.erase(id) {
                    l.active.remove(&id);
                    true
                } else {
                    false
                }
            });
            if stopped {
                refs(id, -2);
            }
            refs(id, -1);
        }
    }

    /// Every list emptied (`RebuildActiveUnits`' and `Clear`'s start): the references go in the C++'s order (the
    /// activation queue's, the deactivation queue's, then `between` (the C++'s own: the unborn deactivations), the
    /// stepped list's, the set's).
    pub fn clear(&self, refs: &mut dyn FnMut(u32, i32), between: &mut dyn FnMut()) {
        let (activate, deactivate) =
            self.with_lists(|l, _, _| (std::mem::take(&mut l.activate), std::mem::take(&mut l.deactivate)));
        for id in activate.into_iter().chain(deactivate) {
            refs(id, -1);
        }
        between();
        let stepped = self.with_lists(|_, o, _| {
            let ids = o.ids().to_vec();
            o.clear();
            ids
        });
        for id in stepped {
            refs(id, -1);
        }
        let set = self.with_lists(|l, _, _| std::mem::take(&mut l.active));
        for id in set {
            refs(id, -1);
        }
    }

    /// A unit stepped from now (`RebuildActiveUnits`' walk): the stepped list's back and the set (the C++ takes two
    /// references).
    pub fn start(&self, id: u32) {
        self.with_lists(|l, o, _| l.start(o, id));
    }

    /// Copy the list in save and dump order.
    pub fn list(&self, which: StepList) -> Vec<u32> {
        self.with_lists(|lists, order, _| which.ids(lists, order).to_vec())
    }

    /// The tick visits each position without copying the entire list.
    pub fn at(&self, which: StepList, index: usize) -> Option<u32> {
        self.with_lists(|lists, order, _| which.ids(lists, order).get(index).copied())
    }

    /// The list `which` replaced (a load's saved order; the references are the load's own moves).
    pub fn set_list(&self, which: StepList, ids: &[u32]) {
        self.with_lists(|l, o, _| match which {
            StepList::Update => o.reset(ids),
            StepList::Activate => l.activate = ids.to_vec(),
            StepList::Deactivate => l.deactivate = ids.to_vec(),
        });
    }

    /// A unit in the set or out of it (a load's moves).
    pub fn set_active(&self, id: u32, on: bool) {
        self.with_lists(|l, _, _| {
            if on {
                l.active.insert(id);
            } else {
                l.active.remove(&id);
            }
        });
    }
}

#[cfg(test)]
mod swap_tests {
    use super::*;

    #[test]
    fn a_removed_handle_is_not_classified_against_the_reused_slot() {
        let mut world = crate::World::new();
        let (id, old) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        let (_, new) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.active_lists.swaps.push([old as usize, new as usize]);
        assert_eq!(swap_kind(&world, old), 1);
        assert_eq!(swap_kind(&world, new), 3);
        let removed = world.units_mut().remove(id).unwrap();
        let (_, replacement) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        assert_eq!(swap_kind(&world, old), 0);
        assert_eq!(swap_kind(&world, replacement), 0);
        drop(removed);
    }

    #[test]
    fn first_pair_wins_and_owner_change_precedes_citizen_change() {
        let facts = |unit| (u64::from(unit == 3), unit == 1);
        let pairs = [[1, 2], [2, 3]];
        assert_eq!(classify(&pairs, 1, facts), 5);
        assert_eq!(classify(&pairs, 2, facts), 7);
        assert_eq!(classify(&pairs, 3, facts), 4);
        assert_eq!(classify(&pairs, 4, facts), 0);
        assert_eq!(classify(&[[2, 1]], 1, facts), 8);
        assert_eq!(classify(&[[2, 1]], 2, facts), 6);
        assert_eq!(classify(&[[1, 3]], 1, facts), 2);
        assert_eq!(classify(&[[2, 4]], 2, facts), 1);
        assert_eq!(classify(&[[2, 4]], 4, facts), 3);
    }

    #[test]
    fn rebuild_steps_in_placement_order_and_retains_only_eligible_units() {
        use crate::world::{unit::RtsUnitLink, Unit, UnitClass};
        let mut world = crate::World::new();
        let mut keys = Vec::new();
        let mut next = 0;
        // Insertion order and id order both differ from the desired stepping order.
        for id in 1..=6 {
            let class = crate::ids::ClassId::new(id);
            let mut record = UnitClass::new();
            record.fields.mIsInactive = matches!(id, 2 | 3);
            record.fields.mUnitType = if id == 4 { 0xdf } else { 1 };
            world.unit_classes_mut().insert(class, record);
            let mut unit = Box::new(Unit::new(true));
            unit.rts.mUnitID = id as u32;
            unit.rts.mTileX = if id == 5 { -10000 } else { 1 };
            unit.unit.mHitPoints = if id == 3 { 0 } else { 1 };
            unit.unit.mUnitClass = Some(class);
            unit.tile_node = Some(RtsUnitLink { next, prev: 0 });
            let (key, handle) = world.units_mut().insert(unit, false);
            world.units_mut().get_mut(key).unwrap().unit.mComplexUnit = Some(key);
            world.units_mut().chain_first = Some(key);
            next = handle as usize;
            keys.push(key);
        }
        start_placed(&mut world);
        assert_eq!(StepList::Update.ids(&world.active_lists, &world.update_order), [6, 3, 1]);
        assert_eq!(world.active_lists.active, BTreeSet::from([1, 3, 6]));
        let holders: Vec<_> = keys.into_iter().map(|key| world.units().holders(key).unwrap()).collect();
        assert_eq!(holders, [3, 1, 3, 1, 1, 3]);
    }

    #[test]
    fn born_transfer_rechecks_ids_after_release_and_defers_new_entries() {
        let mut world = crate::World::new();
        let units = [u32::MAX, u32::MAX, 8].map(|id| {
            let mut unit = crate::world::Unit::new(true);
            unit.rts.mUnitID = id;
            world.units_mut().insert(Box::new(unit), false).1
        });
        world.active_lists.unborn.extend(units);
        let world = RefCell::new(&mut world);
        let lists = Lists::InWorld(&world);
        let mut released = Vec::new();
        lists.queue_born(|handle| {
            released.push(handle);
            if handle == units[0] {
                let mut world = world.borrow_mut();
                world.units_mut().get_by_handle_mut(units[1]).unwrap().rts.mUnitID = 8;
                world.active_lists.unborn.push(handle);
            }
        });
        assert_eq!(released, [units[0], units[2]]);
        assert_eq!(lists.take_unborn(), [units[0]]);
        assert_eq!(lists.list(StepList::Deactivate), [8]);
    }

    #[test]
    fn a_queued_swap_retains_every_occurrence_in_the_same_arena() {
        let mut w = crate::World::new();
        let (key, handle) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let w = RefCell::new(&mut w);
        let lists = Lists::InWorld(&w);
        lists.queue_swap(handle, handle);
        assert_eq!(w.borrow().units().holders(key), Some(3));
        lists.flush_swaps(
            |pairs| assert_eq!(pairs, [[handle as usize; 2]]),
            |_, _| {
                let mut w = w.borrow_mut();
                assert_eq!(w.units_mut().release_holder(key), Some(2));
                assert_eq!(w.units_mut().release_holder(key), Some(1));
            },
        );
        assert!(w.borrow().active_lists.swaps.is_empty());
    }

    #[test]
    fn notifications_and_unit_releases_may_enqueue_during_flush() {
        let lists = RefCell::new(ActiveLists::new());
        let order = RefCell::new(UpdateOrder::new());
        let active = Lists::Local { lists: &lists, order: &order };
        lists.borrow_mut().swaps.push([1, 2]);
        let mut seen = Vec::new();
        active.flush_swaps(
            |pairs| {
                assert_eq!(pairs, [[1, 2]]);
                lists.borrow_mut().swaps.push([2, 3]);
            },
            |a, b| {
                seen.push([a, b]);
                if b == 3 {
                    lists.borrow_mut().swaps.push([3, 4]);
                }
            },
        );
        assert_eq!(seen, [[1, 2], [2, 3], [3, 4]]);
        assert!(lists.borrow().swaps.is_empty());
    }
}
