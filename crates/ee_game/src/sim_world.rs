//! Game-side ownership of the simulation [`ee_sim::World`] via [`WorldCell`].
//!
//! `ee_game` owns the single [`WorldCell`], unifying the former `gWorld.mLock` read-write thread lock
//! and `sim_world`'s world mutex into one synchronized cell. Threads acquire a shared read guard
//! ([`read_lock`] / [`read_unlock`]) or exclusive write guard ([`write_lock`] / [`write_unlock`])
//! around their frame, UI, preload, or physics-tick scope; transitional hooks ([`with_world`] and
//! [`with_world_mut`]) assert in debug builds that the calling thread holds a [`WorldCell`] guard while
//! [`WorldAccess`] rejects nested leaf borrows. The inner mutex serializes transitional leaf mutations
//! made under shared UI/session read scopes.

use std::cell::Cell;
use std::panic::Location;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use ee_sim::world::game_hooks::WorldAccess;
use ee_sim::World;

/// Reentry reaches the owner's borrow check instead of blocking on a mutex
/// already held by the same thread. Other threads still wait for the callback.
type WorldStore = parking_lot::ReentrantMutex<WorldAccess>;

fn owned_world() -> WorldStore {
    WorldStore::new(WorldAccess::new(World::new()))
}

#[derive(Default)]
struct GateState {
    readers: u32,
    writer_active: bool,
    writers_waiting: u32,
}

/// Cross-platform read-write gate matching `EeTsLock`'s reader-batch join semantics across Linux,
/// Windows, and macOS: waiting writers block *new* reader batches (`readers == 0`), while allowing
/// readers to join an *already-active* reader batch (`readers > 0`) so Graphics Pass 0
/// (`LOCK_UI -> WorldCell::read_lock`) and `UpdateInterface` (`WorldCell::read_lock -> LOCK_UI`)
/// cannot deadlock behind a queued Physics writer on Windows `SRWLOCK`.
struct RwGate {
    state: Mutex<GateState>,
    cvar: Condvar,
}

impl RwGate {
    fn new() -> Self {
        Self { state: Mutex::new(GateState::default()), cvar: Condvar::new() }
    }

    fn enter_read(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while st.writer_active || (st.writers_waiting > 0 && st.readers == 0) {
            st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.readers += 1;
    }

    fn try_enter_read(&self) -> bool {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.writer_active || (st.writers_waiting > 0 && st.readers == 0) {
            return false;
        }
        st.readers += 1;
        true
    }

    fn leave_read(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        assert!(st.readers > 0, "RwGate::leave_read with zero active readers");
        st.readers -= 1;
        if st.readers == 0 {
            self.cvar.notify_all();
        }
    }

    fn enter_write(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.writers_waiting += 1;
        while st.writer_active || st.readers > 0 {
            st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.writers_waiting -= 1;
        st.writer_active = true;
    }

    fn leave_write(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        assert!(st.writer_active, "RwGate::leave_write with no active writer");
        st.writer_active = false;
        self.cvar.notify_all();
    }
}

/// Unified game-side [`World`] container and read-write lock (replacing `gWorld.mLock` + `SimWorldOwner`).
pub struct WorldCell {
    gate: RwGate,
    #[cfg(not(test))]
    world: WorldStore,
    lock_ready: AtomicBool,
    enforce_guard: AtomicBool,
    #[cfg(not(test))]
    has_teams: AtomicBool,
}

impl WorldCell {
    fn new() -> Self {
        Self {
            gate: RwGate::new(),
            #[cfg(not(test))]
            world: owned_world(),
            lock_ready: AtomicBool::new(false),
            enforce_guard: AtomicBool::new(false),
            #[cfg(not(test))]
            has_teams: AtomicBool::new(false),
        }
    }
}

static WORLD: OnceLock<WorldCell> = OnceLock::new();

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct LockCounts {
    reads: u32,
    writing: bool,
}

thread_local! {
    static IN_RENDER_DRAW_PASS: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Cell<LockCounts> = const { Cell::new(LockCounts { reads: 0, writing: false }) };
    #[cfg(test)]
    static TEST_ENFORCE_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

fn cell() -> &'static WorldCell {
    WORLD.get_or_init(WorldCell::new)
}

/// Marks whether `gWorld`'s lock lifecycle has been initialized (`RTSWorld::RTSWorld`).
pub fn mark_lock_ready(ready: bool) {
    cell().lock_ready.store(ready, Ordering::Release);
}

/// Returns whether `gWorld`'s lock lifecycle has been initialized.
pub fn is_lock_ready() -> bool {
    cell().lock_ready.load(Ordering::Acquire)
}

/// Enables or disables debug-build enforcement that every [`with_world`] / [`with_world_mut`] hook
/// runs on a thread already holding a [`WorldCell`] read or write guard.
pub fn set_enforce_guard(enforce: bool) {
    cell().enforce_guard.store(enforce, Ordering::Release);
}

fn guard_enforced() -> bool {
    #[cfg(test)]
    if let Some(override_val) = TEST_ENFORCE_OVERRIDE.with(Cell::get) {
        return override_val;
    }
    cell().enforce_guard.load(Ordering::Acquire)
}

/// Acquires a shared read guard on [`WorldCell`] for the calling thread.
///
/// Re-entrant on threads that already hold a read guard or a write guard (incrementing the
/// per-thread read count without re-entering [`RwGate`], avoiding writer-starvation and
/// read-under-write deadlocks).
pub fn read_lock() {
    let c = COUNTS.with(Cell::get);
    if !c.writing && c.reads == 0 {
        cell().gate.enter_read();
        COUNTS.with(|slot| slot.set(LockCounts { reads: 1, writing: false }));
    } else {
        COUNTS.with(|slot| slot.set(LockCounts { reads: c.reads + 1, writing: c.writing }));
    }
}

/// Attempts to acquire a shared read guard on [`WorldCell`] without blocking.
///
/// Returns `true` (with one read guard acquired that must be paired with [`read_unlock`]) if no
/// writer is active or waiting on a fresh reader batch; returns `false` without blocking otherwise.
pub fn try_read_lock() -> bool {
    let c = COUNTS.with(Cell::get);
    if !c.writing && c.reads == 0 {
        if !cell().gate.try_enter_read() {
            return false;
        }
        COUNTS.with(|slot| slot.set(LockCounts { reads: 1, writing: false }));
        true
    } else {
        COUNTS.with(|slot| slot.set(LockCounts { reads: c.reads + 1, writing: c.writing }));
        true
    }
}

/// Returns whether [`World`] currently has at least one team (`!World::teams.is_empty()`),
/// mirrored atomically on every mutable [`WorldCell`] borrow so `sv_send_thread` never blocks on
/// [`WorldCell`] while holding `send_ct_lock`.
#[cfg(not(test))]
pub fn has_teams() -> bool {
    cell().has_teams.load(Ordering::Acquire)
}

/// Test-build [`has_teams`] reading the thread-local fallback [`World`].
#[cfg(test)]
pub fn has_teams() -> bool {
    with_world(World::has_teams)
}

/// Releases one shared read guard on [`WorldCell`] for the calling thread.
pub fn read_unlock() {
    let c = COUNTS.with(Cell::get);
    assert!(c.reads > 0, "WorldCell::read_unlock called without matching read_lock");
    if c.writing || c.reads > 1 {
        COUNTS.with(|slot| slot.set(LockCounts { reads: c.reads - 1, writing: c.writing }));
    } else {
        COUNTS.with(|slot| slot.set(LockCounts { reads: 0, writing: false }));
        cell().gate.leave_read();
    }
}

/// Acquires an exclusive write guard on [`WorldCell`] for the calling thread.
pub fn write_lock() {
    let c = COUNTS.with(Cell::get);
    assert!(!c.writing, "attempted recursive WorldCell::write_lock on same thread");
    assert!(c.reads == 0, "attempted WorldCell::write_lock while holding WorldCell::read_lock on same thread");
    cell().gate.enter_write();
    COUNTS.with(|slot| slot.set(LockCounts { reads: 0, writing: true }));
}

/// Releases the exclusive write guard on [`WorldCell`] for the calling thread.
pub fn write_unlock() {
    let c = COUNTS.with(Cell::get);
    assert!(c.writing, "WorldCell::write_unlock called without matching write_lock");
    assert!(c.reads == 0, "WorldCell::write_unlock called while nested read_lock is still held");
    COUNTS.with(|slot| slot.set(LockCounts { reads: 0, writing: false }));
    cell().gate.leave_write();
}

/// Returns `(read_depth, write_depth)` held on [`WorldCell`] by the calling thread.
pub fn held_depths() -> (i32, i32) {
    let c = COUNTS.with(Cell::get);
    (c.reads as i32, i32::from(c.writing))
}

/// Returns whether the calling thread currently holds a read or write guard on [`WorldCell`].
pub fn is_locked_on_current_thread() -> bool {
    let c = COUNTS.with(Cell::get);
    c.writing || c.reads > 0
}

/// RAII guard marking Graphics Passes 1–3 (`scene_starting`, `render_scene`, `frame_done`), during
/// which the graphics thread holds no [`World`] lock and must never read [`World`].
pub struct RenderDrawPassGuard {
    prev: bool,
}

impl Drop for RenderDrawPassGuard {
    fn drop(&mut self) {
        let prev = self.prev;
        IN_RENDER_DRAW_PASS.with(|c| c.set(prev));
    }
}

/// Marks the current thread as executing Graphics Passes 1–3 until the returned guard drops.
pub fn enter_render_draw_pass() -> RenderDrawPassGuard {
    let prev = IN_RENDER_DRAW_PASS.with(|c| {
        let old = c.get();
        c.set(true);
        old
    });
    RenderDrawPassGuard { prev }
}

fn in_render_draw_pass() -> bool {
    IN_RENDER_DRAW_PASS.with(Cell::get)
}

/// State requests retain all draw-pass and guard checks. Recording requests
/// clone only the independent session handle while under the reentrant lock.
#[cfg(not(test))]
pub(crate) fn read_request(caller: &'static Location<'static>, request: ee_sim::world::game_hooks::ReadRequest<'_>) {
    use ee_sim::world::game_hooks::ReadRequest;
    match request {
        ReadRequest::State(f) => with_world_at(caller, f),
        ReadRequest::Recording(slot) => *slot = Some(cell().world.lock().recording()),
    }
}

/// Runs `f` with shared read access to the game's [`World`], tracking `caller` for nesting checks.
#[cfg(not(test))]
pub fn with_world_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&World) -> R) -> R {
    debug_assert!(
        !in_render_draw_pass(),
        "Graphics Passes 1-3 (unlocked draw) entered World at {caller}; snapshot draw facts in Pass 0 instead"
    );
    debug_assert!(
        !guard_enforced() || is_locked_on_current_thread(),
        "entered World hook without holding WorldCell read or write guard at {caller}"
    );
    cell().world.lock().read(caller, f)
}

/// Runs `f` with exclusive mutable access to the game's [`World`], tracking `caller` for nesting checks.
#[cfg(not(test))]
pub fn with_world_mut_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut World) -> R) -> R {
    debug_assert!(
        !in_render_draw_pass(),
        "Graphics Passes 1-3 (unlocked draw) entered World at {caller}; snapshot draw facts in Pass 0 instead"
    );
    debug_assert!(
        !guard_enforced() || is_locked_on_current_thread(),
        "entered World hook without holding WorldCell read or write guard at {caller}"
    );
    let c = cell();
    c.world.lock().write(caller, |world| {
        let out = f(world);
        c.has_teams.store(world.has_teams(), Ordering::Release);
        out
    })
}

/// The unit tests (no hooks registered): ee_sim's own fallback World, so that ee_game's accesses and ee_sim's reach
/// one World as in the game, with the same nesting and [`WorldCell`] guard checks.
#[cfg(test)]
pub fn with_world_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&World) -> R) -> R {
    debug_assert!(
        !in_render_draw_pass(),
        "Graphics Passes 1-3 (unlocked draw) entered World at {caller}; snapshot draw facts in Pass 0 instead"
    );
    debug_assert!(
        !guard_enforced() || is_locked_on_current_thread(),
        "entered World hook without holding WorldCell read or write guard at {caller}"
    );
    ee_sim::world::game_hooks::with_world_at(caller, f)
}

/// As [`with_world_at`] (the unit tests).
#[cfg(test)]
pub fn with_world_mut_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut World) -> R) -> R {
    debug_assert!(
        !in_render_draw_pass(),
        "Graphics Passes 1-3 (unlocked draw) entered World at {caller}; snapshot draw facts in Pass 0 instead"
    );
    debug_assert!(
        !guard_enforced() || is_locked_on_current_thread(),
        "entered World hook without holding WorldCell read or write guard at {caller}"
    );
    ee_sim::world::game_hooks::with_world_mut_at(caller, f)
}

/// Runs `f` with shared read access to the game's [`World`].
#[track_caller]
pub fn with_world<R>(f: impl FnOnce(&World) -> R) -> R {
    with_world_at(Location::caller(), f)
}

/// Runs `f` with exclusive mutable access to the game's [`World`].
#[track_caller]
pub fn with_world_mut<R>(f: impl FnOnce(&mut World) -> R) -> R {
    with_world_mut_at(Location::caller(), f)
}

/// Resets the game's [`World`] state between games.
pub fn reset_world() {
    with_world_mut(World::clear);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    struct ScopedRead;
    impl ScopedRead {
        fn new() -> Self {
            read_lock();
            Self
        }
    }
    impl Drop for ScopedRead {
        fn drop(&mut self) {
            read_unlock();
        }
    }

    struct ScopedWrite;
    impl ScopedWrite {
        fn new() -> Self {
            write_lock();
            Self
        }
    }
    impl Drop for ScopedWrite {
        fn drop(&mut self) {
            write_unlock();
        }
    }

    struct ScopedEnforce(Option<bool>);
    impl ScopedEnforce {
        fn enable() -> Self {
            let prev = TEST_ENFORCE_OVERRIDE.with(|c| c.replace(Some(true)));
            Self(prev)
        }
    }
    impl Drop for ScopedEnforce {
        fn drop(&mut self) {
            let prev = self.0;
            TEST_ENFORCE_OVERRIDE.with(|c| c.set(prev));
        }
    }

    #[test]
    fn world_persists_wp_d_arenas_and_resets() {
        let _w = ScopedWrite::new();
        reset_world();
        let (goal_id, group_id) = with_world_mut(|w| {
            let gid = w.goals_mut().alloc(6, true, 500);
            let grid = w.groups_mut().alloc(ee_sim::world::Group { units: vec![42, 99], ..Default::default() });
            (gid, grid)
        });
        with_world(|w| {
            assert_eq!(w.goal_kind(goal_id), Some(6));
            assert_eq!(w.group_len(group_id), Some(2));
        });
        reset_world();
        with_world(|w| {
            assert!(w.goals().is_empty());
            assert!(w.groups().is_empty());
            assert!(w.patrol_groups().is_empty());
        });
    }

    #[test]
    fn world_cell_tracks_recursive_reads_and_reads_under_write() {
        assert_eq!(held_depths(), (0, 0));
        assert!(!is_locked_on_current_thread());
        {
            let _r1 = ScopedRead::new();
            assert_eq!(held_depths(), (1, 0));
            assert!(is_locked_on_current_thread());
            {
                let _r2 = ScopedRead::new();
                assert_eq!(held_depths(), (2, 0));
                let _enforced = ScopedEnforce::enable();
                with_world(|w| {
                    let _ = w.goals().len();
                });
            }
            assert_eq!(held_depths(), (1, 0));
        }
        assert_eq!(held_depths(), (0, 0));

        {
            let _w = ScopedWrite::new();
            assert_eq!(held_depths(), (0, 1));
            {
                let _r = ScopedRead::new();
                assert_eq!(held_depths(), (1, 1));
                let _enforced = ScopedEnforce::enable();
                with_world(|w| {
                    let _ = w.goals().len();
                });
                with_world_mut(|w| {
                    let _ = w.goals_mut().len();
                });
            }
            assert_eq!(held_depths(), (0, 1));
        }
        assert_eq!(held_depths(), (0, 0));
    }

    #[test]
    fn world_cell_allows_concurrent_readers_across_threads() {
        let barrier = Arc::new(Barrier::new(2));
        let b2 = Arc::clone(&barrier);
        let handle = std::thread::spawn(move || {
            let _r = ScopedRead::new();
            b2.wait();
            with_world(|w| w.goals().len())
        });
        let _r = ScopedRead::new();
        barrier.wait();
        let _ = with_world(|w| w.goals().len());
        let _ = handle.join().expect("reader thread panicked");
    }

    #[test]
    fn with_world_mut_under_read_guard_succeeds_during_wave1_transition() {
        let _r = ScopedRead::new();
        let _enforced = ScopedEnforce::enable();
        with_world_mut(|w| {
            let _ = w.goals_mut().len();
        });
    }

    #[test]
    #[should_panic(expected = "attempted WorldCell::write_lock while holding WorldCell::read_lock")]
    fn write_lock_under_read_lock_panics() {
        let _r = ScopedRead::new();
        write_lock();
    }

    #[test]
    #[should_panic(expected = "attempted recursive WorldCell::write_lock")]
    fn recursive_write_lock_panics() {
        let _w = ScopedWrite::new();
        write_lock();
    }

    #[test]
    fn a_world_rejects_nested_reads_and_writes_and_recovers_after_unwind() {
        use std::panic::{catch_unwind, AssertUnwindSafe};

        let world = owned_world();
        let outer = Location::caller();
        let inner = Location::caller();
        for write in [false, true] {
            let result = catch_unwind(AssertUnwindSafe(|| {
                world.lock().read(outer, |_| {
                    if write {
                        world.lock().write(inner, |_| ());
                    } else {
                        world.lock().read(inner, |_| ());
                    }
                });
            }));
            let panic = result.unwrap_err().downcast::<String>().unwrap();
            assert!(panic.contains(&format!("inner at {inner}, outer already held at {outer}")));
            world.lock().write(outer, World::clear);
        }
    }

    #[test]
    fn world_borrows_are_local_to_the_owner_and_exclusive_between_threads() {
        let first = owned_world();
        let second = owned_world();
        let caller = Location::caller();
        first.lock().write(caller, |_| {
            second.lock().read(caller, |_| ());
            std::thread::scope(|scope| {
                scope.spawn(|| assert!(first.try_lock().is_none()));
            });
        });
        assert!(first.try_lock().is_some());
    }

    #[test]
    #[should_panic(expected = "nested World access on same thread")]
    fn nested_with_world_panics() {
        let _r = ScopedRead::new();
        with_world(|_| {
            with_world(|_| {});
        });
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "entered World hook without holding WorldCell read or write guard")]
    fn unguarded_with_world_panics_when_enforced() {
        let _enforced = ScopedEnforce::enable();
        with_world(|_| {});
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "entered World hook without holding WorldCell read or write guard")]
    fn unguarded_with_world_mut_panics_when_enforced() {
        let _enforced = ScopedEnforce::enable();
        with_world_mut(|_| {});
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "Graphics Passes 1-3 (unlocked draw) entered World")]
    fn render_draw_pass_entering_world_panics() {
        let _r = ScopedRead::new();
        let _draw = enter_render_draw_pass();
        with_world(|_| {});
    }

    #[test]
    fn reader_joins_active_batch_while_writer_waits_without_deadlock() {
        use std::sync::{Arc, Barrier};
        let gate = Arc::new(RwGate::new());
        let r1_held = Arc::new(Barrier::new(2));
        let release_r1 = Arc::new(Barrier::new(2));
        let w_done = Arc::new(AtomicBool::new(false));

        let g1 = Arc::clone(&gate);
        let b1 = Arc::clone(&r1_held);
        let br1 = Arc::clone(&release_r1);
        let t_r1 = std::thread::spawn(move || {
            g1.enter_read();
            b1.wait();
            br1.wait();
            g1.leave_read();
        });
        r1_held.wait();

        let gw = Arc::clone(&gate);
        let wd = Arc::clone(&w_done);
        let t_w = std::thread::spawn(move || {
            gw.enter_write();
            wd.store(true, Ordering::Release);
            gw.leave_write();
        });
        while gate.state.lock().unwrap().writers_waiting == 0 {
            std::thread::yield_now();
        }

        // Second reader joins active reader batch (`readers == 1`) even while writer is queued.
        let gr2 = Arc::clone(&gate);
        let t_r2 = std::thread::spawn(move || {
            gr2.enter_read();
            gr2.leave_read();
        });
        t_r2.join().expect("second reader must join active batch without deadlocking behind waiting writer");
        assert!(!w_done.load(Ordering::Acquire));

        release_r1.wait();
        t_r1.join().unwrap();
        t_w.join().unwrap();
        assert!(w_done.load(Ordering::Acquire));
    }

    #[test]
    fn try_read_lock_returns_false_without_blocking_when_writer_holds_gate() {
        let gate = Arc::new(RwGate::new());
        gate.enter_write();
        assert!(!gate.try_enter_read());
        gate.leave_write();
        assert!(gate.try_enter_read());
        gate.leave_read();
    }

    #[test]
    fn has_teams_tracks_world_team_state() {
        let _w = ScopedWrite::new();
        ee_sim::app::teams_ffi::ee_app_teams_clear();
        assert!(!has_teams());
        ee_sim::app::teams_ffi::set_team(0, &[1]);
        assert!(has_teams());
        ee_sim::app::teams_ffi::ee_app_teams_clear();
        assert!(!has_teams());
    }
}
