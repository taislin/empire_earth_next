//! First-tick work belongs to the session receiving a save. Run callbacks
//! outside both the queue lock and the previous callback's World borrow.

use super::{AfterLoadWorldFn, LoadPhase, WorldFixup};
use std::sync::Mutex;

enum Fixup {
    Run(Box<dyn FnOnce() + Send>),
    Edit(WorldFixup),
}

#[derive(Default)]
pub struct LoadQueue {
    restore: Mutex<Vec<Fixup>>,
    resolve: Mutex<Vec<Fixup>>,
}

impl std::fmt::Debug for LoadQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadQueue").finish_non_exhaustive()
    }
}

impl LoadQueue {
    fn batch(&self, phase: LoadPhase) -> std::sync::MutexGuard<'_, Vec<Fixup>> {
        let batch = match phase {
            LoadPhase::Restore => &self.restore,
            LoadPhase::Resolve => &self.resolve,
        };
        batch.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn after_load(&self, phase: LoadPhase, f: Box<dyn FnOnce() + Send>) {
        self.batch(phase).push(Fixup::Run(f));
    }

    pub fn after_load_world(&self, f: AfterLoadWorldFn) {
        self.queue(WorldFixup::Apply(f));
    }

    pub fn queue(&self, task: WorldFixup) {
        self.batch(LoadPhase::Restore).push(Fixup::Edit(task));
    }

    /// Abandon a load before its first tick. Release captured resources
    /// outside both locks, after detaching work from both phases.
    pub fn discard(&self) {
        let restore = std::mem::take(&mut *self.batch(LoadPhase::Restore));
        let resolve = std::mem::take(&mut *self.batch(LoadPhase::Resolve));
        drop((restore, resolve));
    }

    /// A callback can add work to the upcoming phase. Work added to the
    /// current or a completed phase stays queued for the next tick.
    pub fn run(&self, mut edit: impl FnMut(WorldFixup)) {
        for phase in [LoadPhase::Restore, LoadPhase::Resolve] {
            let tasks = std::mem::take(&mut *self.batch(phase));
            for task in tasks {
                match task {
                    Fixup::Run(run) => run(),
                    Fixup::Edit(task) => edit(task),
                }
            }
        }
    }
}

#[test]
fn same_thread_queues_preserve_owner_order_and_reentrant_phase_boundaries() {
    use std::sync::{mpsc, Arc};
    let mut a = crate::World::new();
    let b = crate::World::new();
    let queue = a.shared.fixups.clone();
    let (tx, rx) = mpsc::channel();
    let record = |n| {
        let tx = tx.clone();
        Box::new(move || tx.send(n).unwrap()) as Box<dyn FnOnce() + Send>
    };
    queue.after_load(LoadPhase::Resolve, record(3));
    queue.after_load(LoadPhase::Restore, record(1));
    b.shared.fixups.after_load(LoadPhase::Restore, record(6));
    let (resolve, later, log) = (record(4), record(5), tx.clone());
    let owner = Arc::downgrade(&queue);
    queue.after_load_world(Box::new(move |world| {
        assert!(Arc::ptr_eq(&owner.upgrade().unwrap(), &world.shared.fixups));
        log.send(2).unwrap();
        world.shared.fixups.after_load(LoadPhase::Resolve, resolve);
        world.shared.fixups.after_load(LoadPhase::Restore, later);
    }));
    queue.run(|task| assert!(task.apply(&mut a).is_none()));
    assert_eq!(rx.try_iter().collect::<Vec<_>>(), [1, 2, 3, 4]);
    queue.run(|_| unreachable!());
    assert_eq!(rx.try_iter().collect::<Vec<_>>(), [5]);
    b.shared.fixups.run(|_| unreachable!());
    assert_eq!(rx.try_iter().collect::<Vec<_>>(), [6]);
}

#[test]
fn an_aborted_load_releases_captures_and_cannot_edit_the_next_game() {
    use std::sync::{Arc, Weak};

    struct Pending(Weak<LoadQueue>);
    impl Drop for Pending {
        fn drop(&mut self) {
            let queue = self.0.upgrade().unwrap();
            assert!(queue.restore.try_lock().unwrap().is_empty());
            assert!(queue.resolve.try_lock().unwrap().is_empty());
        }
    }

    let queue = Arc::new(LoadQueue::default());
    let capture = Arc::new(Pending(Arc::downgrade(&queue)));
    let weak = Arc::downgrade(&capture);
    queue.after_load(LoadPhase::Restore, Box::new(move || drop(capture)));
    queue.after_load_world(Box::new(|_| panic!("stale world edit")));
    queue.after_load(LoadPhase::Resolve, Box::new(|| panic!("stale resolution")));
    queue.discard();
    assert!(weak.upgrade().is_none());

    queue.after_load_world(Box::new(|_| {}));
    let mut edits = 0;
    queue.run(|_| edits += 1);
    assert_eq!(edits, 1);
}
