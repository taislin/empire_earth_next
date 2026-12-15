//! The active unit lists' tests over lists of their own.

use std::cell::RefCell;

use super::active::{ActiveLists, Lists, StepList};
use crate::units::order::UpdateOrder;

#[test]
fn units_start_and_stop_stepping_with_their_references() {
    let (l, o) = (RefCell::new(ActiveLists::new()), RefCell::new(UpdateOrder::new()));
    let s = Lists::Local { lists: &l, order: &o };
    let mut refs = Vec::new();
    assert!(s.activate(7) && s.activate(3) && !s.activate(7));
    s.update(&mut |id, d| refs.push((id, d)));
    assert_eq!(refs, vec![(7, 2), (7, -1), (3, 2), (3, -1)]);
    assert_eq!(s.list(StepList::Update), vec![7, 3]);
    // a unit already stepped only gives its queue reference back
    refs.clear();
    s.activate(7);
    s.update(&mut |id, d| refs.push((id, d)));
    assert_eq!(refs, vec![(7, -1)]);
    // stopping: in the set and the list -> two references go; one not stepped only its queue's
    refs.clear();
    assert!(s.deactivate(7) && s.deactivate(9) && !s.deactivate(9));
    s.update(&mut |id, d| refs.push((id, d)));
    assert_eq!(refs, vec![(7, -2), (7, -1), (9, -1)]);
    assert_eq!(s.list(StepList::Update), vec![3]);
    assert!(l.borrow().active.contains(&3) && !l.borrow().active.contains(&7));
}

#[test]
fn clear_drops_every_reference_in_the_cs_order() {
    let (l, o) = (RefCell::new(ActiveLists::new()), RefCell::new(UpdateOrder::new()));
    let s = Lists::Local { lists: &l, order: &o };
    s.start(20);
    s.start(10);
    s.activate(5);
    s.deactivate(6);
    let mut log = Vec::new();
    let between = std::cell::RefCell::new(0);
    s.clear(&mut |id, d| log.push((id, d)), &mut || *between.borrow_mut() += 1);
    // the queues, (the C++'s step), the stepped list in its order, the set by id
    assert_eq!(log, vec![(5, -1), (6, -1), (20, -1), (10, -1), (10, -1), (20, -1)]);
    assert_eq!(*between.borrow(), 1);
    assert!(
        s.list(StepList::Update).is_empty()
            && s.list(StepList::Activate).is_empty()
            && s.list(StepList::Deactivate).is_empty()
    );
    s.set_list(StepList::Activate, &[4, 5]);
    s.set_active(4, true);
    assert_eq!(s.list(StepList::Activate), vec![4, 5]);
    s.set_active(4, false);
    assert!(l.borrow().active.is_empty());
}

#[test]
fn pending_deactivation_holds_one_reference_until_the_unit_has_an_id() {
    let (l, o) = (RefCell::new(ActiveLists::new()), RefCell::new(UpdateOrder::new()));
    let s = Lists::Local { lists: &l, order: &o };
    assert!(l.borrow_mut().deactivate_unit(10, u32::MAX));
    assert!(!l.borrow_mut().deactivate_unit(10, u32::MAX));
    assert!(l.borrow_mut().deactivate_unit(20, u32::MAX));
    assert!(!l.borrow_mut().deactivate_unit(10, 4));
    assert!(s.list(StepList::Deactivate).is_empty());
    assert_eq!(s.take_unborn(), [10, 20]);
    assert!(s.deactivate(4));
    assert!(!l.borrow_mut().deactivate_unit(10, 4));
    assert_eq!(s.list(StepList::Deactivate), [4]);
    assert!(s.take_unborn().is_empty());
}

#[test]
fn save_order_and_index_reads_distinguish_pending_lists_from_the_tick() {
    use super::active_ffi::{active_at_in, active_list_in, active_set_list_in};
    let mut world = crate::World::new();
    active_set_list_in(&mut world, StepList::Activate, &[13, 17]);
    active_set_list_in(&mut world, StepList::Deactivate, &[23, 19]);
    active_set_list_in(&mut world, StepList::Update, &[11, 7]);
    assert_eq!(
        StepList::SAVE_ORDER.map(|kind| active_list_in(&world, kind)),
        [vec![11, 7], vec![13, 17], vec![23, 19]]
    );
    assert_eq!(StepList::SAVE_ORDER.map(|kind| active_at_in(&world, kind, 1)), [7, 17, 19]);
    assert_eq!(active_at_in(&world, StepList::Update, 2), u32::MAX);
}

#[test]
fn activation_checks_the_class_and_retains_only_new_queue_entries() {
    let mut world = crate::World::new();
    let cid = crate::ids::ClassId::new(1);
    let mut class = crate::world::UnitClass::new();
    class.fields.mUnitType = 0xdf;
    world.unit_classes_mut().insert(cid, class);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mUnitClass = Some(cid);
    unit.rts.mUnitID = 11;
    let (key, handle) = world.units_mut().insert(unit, false);
    let world = RefCell::new(&mut world);
    let lists = Lists::InWorld(&world);
    lists.queue_unit(handle, true);
    lists.queue_unit(handle, false);
    assert_eq!(world.borrow().units().holders(key), Some(1));
    world.borrow_mut().class_mut(cid).unwrap().fields.mUnitType = 7;
    for _ in 0..2 {
        lists.queue_unit(handle, true);
        lists.queue_unit(handle, false);
    }
    assert_eq!(lists.list(StepList::Activate), [11]);
    assert_eq!(lists.list(StepList::Deactivate), [11]);
    assert_eq!(world.borrow().units().holders(key), Some(3));
}
