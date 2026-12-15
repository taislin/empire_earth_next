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

/// Whether `EE_UNIT_POOL` asks for heap units (its value starts with `0`): a debugging aid (a pool slot is reused
/// at once, so AddressSanitizer cannot see a unit released one reference too early).
fn pool_off(value: Option<&[u8]>) -> bool {
    value.is_some_and(|v| v.first() == Some(&b'0'))
}

/// EE-SIM uses exit code 3 after committing the last diagnostic record.
pub(crate) fn check_capture(
    recording: &ee_sim::app::capture::Recording,
    result: Result<(), ee_sim::app::capture::Divergence>,
) {
    if result.is_err() {
        recording.flush();
        std::process::exit(3);
    }
}

fn owned_world() -> WorldStore {
    // Install the renderer's cache before the world and AI share their session.
    #[cfg(not(test))]
    let effects = ee_sim::world::effects::Provider::new(&crate::gamecpp::fx_world::GameEffects);
    #[cfg(test)]
    let effects = Default::default();
    let mut world = World::with_renderer(ee_render::model_cache::cache().model_reader(), effects, || {
        ee_base::plat_core::time::PlatSleep(1);
    });
    world.goals_mut().set_service(crate::gamecpp::unit_ai_host::goal_host_op);
    if let Some(path) = std::env::var_os("EE_SIM_CAPTURE").filter(|v| !v.is_empty()) {
        world.shared.recording.set_astar_events(
            std::env::var_os("EE_SIM_CAPTURE_ASTAR_EVENTS")
                .is_some_and(|v| v.as_encoded_bytes().first() == Some(&b'1')),
        );
        let full_tags: Vec<_> = ee_sim::combat::capture_fold::TAGS
            .into_iter()
            .filter_map(|tag| {
                let name = std::str::from_utf8(tag).expect("ASCII combat tag");
                std::env::var_os(format!("EE_SIM_CAPTURE_{name}_FULL")).map(|_| u32::from_le_bytes(*tag))
            })
            .collect();
        let result = std::fs::File::create(&path)
            .and_then(|file| world.shared.recording.attach(std::io::BufWriter::new(file), &full_tags));
        if let Err(error) = result {
            eprintln!("Could not open simulation capture {path:?}: {error}");
        }
    }
    let heap = pool_off(std::env::var_os("EE_UNIT_POOL").as_ref().map(|v| v.as_encoded_bytes()));
    let check = std::env::var_os("EE_CHECK_UNIT_LIST").is_some_and(|v| !v.is_empty() && v != "0");
    if check {
        eprintln!("EE-UNITLIST: checking the unit chains (EE_CHECK_UNIT_LIST)");
    }
    world.units_mut().configure_diagnostics(heap, check);
    WorldStore::new(WorldAccess::new(world))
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
    #[cfg(test)]
    world: Option<WorldStore>,
    #[cfg(not(test))]
    pub(super) shared: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    #[cfg(test)]
    shared: Option<std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>>,
    lock_ready: AtomicBool,
    enforce_guard: AtomicBool,
    #[cfg(not(test))]
    has_teams: AtomicBool,
}

impl std::fmt::Debug for WorldCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Formatting the UI during a callback must never borrow the arena.
        f.debug_struct("WorldCell")
            .field("lock_ready", &self.lock_ready.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl WorldCell {
    /// Build the publication from this owner's clock and the game's stable
    /// record addresses. No arena borrow is needed during nested callbacks.
    #[cfg(not(test))]
    pub(super) fn publication(&self) -> ee_sim::world::view::PublishedWorld {
        use crate::gamecpp::global_objects::WorldM;
        let object = crate::gamecpp::records::g_world();
        ee_sim::world::view::PublishedWorld {
            clock: self.shared.clock.clone(),
            records: ee_sim::world::view::WorldRecords {
                object,
                rts: object + core::mem::offset_of!(WorldM, rts),
                fields: object + core::mem::offset_of!(WorldM, fields),
                game_options: object + core::mem::offset_of!(WorldM, mGameOptions),
                lobby_options: object + core::mem::offset_of!(WorldM, mLobbyOptions),
            },
        }
    }

    fn new() -> Self {
        #[cfg(not(test))]
        let world = owned_world();
        #[cfg(not(test))]
        let shared = world.lock().shared();
        Self {
            gate: RwGate::new(),
            #[cfg(not(test))]
            shared,
            #[cfg(test)]
            shared: None,
            #[cfg(not(test))]
            world,
            #[cfg(test)]
            world: None,
            lock_ready: AtomicBool::new(false),
            enforce_guard: AtomicBool::new(false),
            #[cfg(not(test))]
            has_teams: AtomicBool::new(false),
        }
    }

    #[cfg(test)]
    pub(crate) fn isolated() -> Self {
        let access = WorldAccess::new(World::new());
        let shared = access.shared();
        Self {
            gate: RwGate::new(),
            world: Some(WorldStore::new(access)),
            shared: Some(shared),
            lock_ready: AtomicBool::new(false),
            enforce_guard: AtomicBool::new(false),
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

pub(crate) fn cell() -> &'static WorldCell {
    WORLD.get_or_init(WorldCell::new)
}

/// Records that remain available during drawing and reentrant teardown.
pub fn shared() -> std::sync::Arc<ee_sim::world::game_hooks::SharedWorld> {
    cell().shared()
}

impl WorldCell {
    /// Session identity remains available even during reentrant callbacks.
    #[cfg(not(test))]
    pub(crate) fn shared(&self) -> std::sync::Arc<ee_sim::world::game_hooks::SharedWorld> {
        self.shared.clone()
    }

    #[cfg(test)]
    pub(crate) fn shared(&self) -> std::sync::Arc<ee_sim::world::game_hooks::SharedWorld> {
        match &self.shared {
            Some(shared) => shared.clone(),
            None => ee_sim::world::game_hooks::test_shared(),
        }
    }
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

fn guard_enforced(owner: &WorldCell) -> bool {
    #[cfg(test)]
    if let Some(override_val) = TEST_ENFORCE_OVERRIDE.with(Cell::get) {
        return override_val;
    }
    owner.enforce_guard.load(Ordering::Acquire)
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

/// Thread-bound access to the published game records. The token and all views
/// borrowed from it expire before the corresponding lock can be released.
pub(crate) struct WorldScope {
    pub(crate) owner: Option<&'static WorldCell>,
    token: ee_sim::world::WorldRead,
    _guard: Option<AccessMode>,
}

enum AccessMode {
    Reader,
    Writer,
}

impl Drop for AccessMode {
    fn drop(&mut self) {
        match self {
            Self::Reader => read_unlock(),
            Self::Writer => write_unlock(),
        }
    }
}

impl WorldScope {
    pub(crate) fn read() -> Self {
        Self::read_if(is_lock_ready())
    }

    fn read_if(ready: bool) -> Self {
        let guard = ready.then(|| {
            read_lock();
            AccessMode::Reader
        });
        Self::new(guard)
    }

    pub(crate) fn write() -> Self {
        Self::write_if(is_lock_ready())
    }

    fn write_if(ready: bool) -> Self {
        let guard = ready.then(|| {
            write_lock();
            AccessMode::Writer
        });
        Self::new(guard)
    }

    /// Borrow published records during a synchronous physics callback.
    /// The caller already owns the simulation thread or a game lock.
    /// In particular StopAndReset updates timing before the writer enters
    /// the gate, while the UI may be waiting for that acknowledgement.
    /// Never reacquire the gate here. Arena accesses still require their
    /// normal guards and this scope cannot escape the callback.
    #[track_caller]
    pub(crate) fn with_current<R>(body: impl FnOnce(&Self) -> R) -> R {
        debug_assert!(!in_render_draw_pass(), "unlocked draw callback entered the world");
        body(&Self::new(None))
    }

    fn new(guard: Option<AccessMode>) -> Self {
        use ee_sim::world::WorldRead;
        #[cfg(not(test))]
        let (token, owner) = if ee_sim::world::game_hooks::is_installed() {
            let owner = cell();
            (WorldRead::from_publication(&owner.publication()), Some(owner))
        } else {
            (WorldRead::unpublished(), None)
        };
        #[cfg(test)]
        let (token, owner) = (WorldRead::unpublished(), Some(cell()));
        Self { token, owner, _guard: guard }
    }

    pub(crate) fn token(&self) -> &ee_sim::world::WorldRead {
        &self.token
    }

    pub(crate) fn view(&self) -> Option<ee_sim::world::WorldView<'_>> {
        self.token().view()
    }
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

impl WorldCell {
    fn check_access(&self, caller: &'static Location<'static>) {
        debug_assert!(
            !in_render_draw_pass(),
            "Graphics Passes 1-3 (unlocked draw) entered World at {caller}; snapshot draw facts in Pass 0 instead"
        );
        debug_assert!(
            !guard_enforced(self) || is_locked_on_current_thread(),
            "entered World hook without holding WorldCell read or write guard at {caller}"
        );
    }

    #[cfg(not(test))]
    pub(crate) fn inspect<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&World) -> R) -> R {
        self.check_access(caller);
        self.world.lock().read(caller, f)
    }

    #[cfg(test)]
    pub(crate) fn inspect<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&World) -> R) -> R {
        self.check_access(caller);
        match &self.world {
            Some(world) => world.lock().read(caller, f),
            None => ee_sim::world::game_hooks::with_world_at(caller, f),
        }
    }

    #[cfg(not(test))]
    pub(crate) fn update<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&mut World) -> R) -> R {
        self.check_access(caller);
        self.world.lock().write(caller, |world| {
            let out = f(world);
            self.has_teams.store(world.has_teams(), Ordering::Release);
            out
        })
    }

    #[cfg(test)]
    pub(crate) fn update<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&mut World) -> R) -> R {
        self.check_access(caller);
        match &self.world {
            Some(world) => world.lock().write(caller, f),
            None => ee_sim::world::game_hooks::with_world_mut_at(caller, f),
        }
    }
}

impl ee_sim::world::game_hooks::GameWorld for WorldCell {
    fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&World)) {
        self.inspect(caller, f);
    }
    fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut World)) {
        self.update(caller, f);
    }
}

/// Runs `f` with shared read access to the game's [`World`].
#[track_caller]
pub fn with_world<R>(f: impl FnOnce(&World) -> R) -> R {
    cell().inspect(Location::caller(), f)
}

/// Runs `f` with exclusive mutable access to the game's [`World`].
#[track_caller]
pub fn with_world_mut<R>(f: impl FnOnce(&mut World) -> R) -> R {
    cell().update(Location::caller(), f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn heap_units_require_a_leading_zero() {
        assert!(pool_off(Some(b"0")) && pool_off(Some(b"0x")) && !pool_off(Some(b"1")) && !pool_off(None));
        assert!(!pool_off(Some(b"")));
    }

    #[test]
    fn scoped_access_releases_only_its_own_locks_on_unwind() {
        let _inactive = WorldScope::write_if(false);
        assert_eq!(held_depths(), (0, 0));
        let result = std::panic::catch_unwind(|| {
            let _outer = WorldScope::write_if(true);
            let _reader = WorldScope::read_if(true);
            assert_eq!(held_depths(), (1, 1));
            panic!("leave the scope early");
        });
        assert!(result.is_err());
        assert_eq!(held_depths(), (0, 0));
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
        let _w = WorldScope::write_if(true);
        with_world_mut(World::clear);
        let (goal_id, group_id) = with_world_mut(|w| {
            let gid = w.goals_mut().alloc(6, true, 500);
            let grid = w.groups_mut().alloc(ee_sim::world::Group { units: vec![42, 99], ..Default::default() });
            (gid, grid)
        });
        with_world(|w| {
            assert_eq!(w.goal_kind(goal_id), Some(6));
            assert_eq!(w.group_len(group_id), Some(2));
        });
        with_world_mut(World::clear);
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
            let _r1 = WorldScope::read_if(true);
            assert_eq!(held_depths(), (1, 0));
            assert!(is_locked_on_current_thread());
            {
                let _r2 = WorldScope::read_if(true);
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
            let _w = WorldScope::write_if(true);
            assert_eq!(held_depths(), (0, 1));
            {
                let _r = WorldScope::read_if(true);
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
    fn physics_callback_borrows_the_outer_writer_even_when_it_unwinds() {
        let outer = WorldScope::write_if(true);
        let _enforced = ScopedEnforce::enable();
        let result = std::panic::catch_unwind(|| {
            WorldScope::with_current(|scope| {
                let _ = scope.token();
                assert_eq!(held_depths(), (0, 1));
                panic!("abort the callback");
            })
        });
        assert_eq!(result.unwrap_err().downcast_ref::<&str>().copied(), Some("abort the callback"));
        assert_eq!(held_depths(), (0, 1));
        drop(outer);
        assert_eq!(held_depths(), (0, 0));
    }

    #[test]
    fn physics_timing_does_not_take_the_gate_while_processing_stop() {
        assert_eq!(held_depths(), (0, 0));
        WorldScope::with_current(|_| assert_eq!(held_depths(), (0, 0)));
        assert_eq!(held_depths(), (0, 0));
    }

    #[test]
    fn world_cell_allows_concurrent_readers_across_threads() {
        let barrier = Arc::new(Barrier::new(2));
        let b2 = Arc::clone(&barrier);
        let handle = std::thread::spawn(move || {
            let _r = WorldScope::read_if(true);
            b2.wait();
            with_world(|w| w.goals().len())
        });
        let _r = WorldScope::read_if(true);
        barrier.wait();
        let _ = with_world(|w| w.goals().len());
        let _ = handle.join().expect("reader thread panicked");
    }

    #[test]
    fn with_world_mut_under_read_guard_succeeds_during_wave1_transition() {
        let _r = WorldScope::read_if(true);
        let _enforced = ScopedEnforce::enable();
        with_world_mut(|w| {
            let _ = w.goals_mut().len();
        });
    }

    #[test]
    #[should_panic(expected = "attempted WorldCell::write_lock while holding WorldCell::read_lock")]
    fn write_lock_under_read_lock_panics() {
        let _r = WorldScope::read_if(true);
        write_lock();
    }

    #[test]
    #[should_panic(expected = "attempted recursive WorldCell::write_lock")]
    fn recursive_write_lock_panics() {
        let _w = WorldScope::write_if(true);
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
        let _r = WorldScope::read_if(true);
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
        let _r = WorldScope::read_if(true);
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
        let _w = WorldScope::write_if(true);
        with_world_mut(ee_sim::app::teams_ffi::clear_in);
        assert!(!has_teams());
        with_world_mut(|world| ee_sim::app::teams_ffi::append_in(world, vec![vec![1]]));
        assert!(has_teams());
        with_world_mut(ee_sim::app::teams_ffi::clear_in);
        assert!(!has_teams());
    }

    #[test]
    fn independent_world_cells_isolate_map_lifecycle_and_class_ref_lookups() {
        use crate::gamecpp::map_more::{map_delete, map_new_empty};
        use crate::gamecpp::records::{try_with_class_in, uc_at_in, with_class_at_in};
        use ee_sim::ids::ClassId;
        use ee_sim::units::rec::ClassRef;
        use ee_sim::world::UnitClass;

        let owner_a = WorldCell::isolated();
        let owner_b = WorldCell::isolated();
        assert!(!Arc::ptr_eq(&owner_a.shared(), &owner_b.shared()));

        // Map installation and deletion stay strictly isolated per WorldCell owner.
        let map_a = map_new_empty(&owner_a);
        let map_b = map_new_empty(&owner_b);
        assert!(!map_a.is_null() && !map_b.is_null());
        assert_ne!(map_a, map_b);

        let caller = Location::caller();
        owner_a.inspect(caller, |world| {
            assert!(world.map_by_handle(map_a as u64).is_some());
            assert!(world.map_by_handle(map_b as u64).is_none());
        });
        owner_b.inspect(caller, |world| {
            assert!(world.map_by_handle(map_b as u64).is_some());
            assert!(world.map_by_handle(map_a as u64).is_none());
        });

        map_delete(&owner_a, map_a);
        owner_a.inspect(caller, |world| {
            assert!(world.map().is_none());
            assert!(world.map_by_handle(map_a as u64).is_none());
        });
        owner_b.inspect(caller, |world| {
            assert!(world.map_by_handle(map_b as u64).is_some());
        });
        map_delete(&owner_b, map_b);
        owner_b.inspect(caller, |world| {
            assert!(world.map().is_none());
            assert!(world.map_by_handle(map_b as u64).is_none());
        });

        // Unit-class tables and ClassRef::resolve lookups stay strictly isolated per WorldCell owner.
        let slot = ClassId::new(3);
        let handle_a = owner_a.update(caller, |world| {
            let mut class = UnitClass::new();
            class.fields.mUnitType = 101;
            class.fields.mNameStringID = 7001;
            world.unit_classes_mut().insert(slot, class)
        });
        let handle_b = owner_b.update(caller, |world| {
            let mut class = UnitClass::new();
            class.fields.mUnitType = 202;
            class.fields.mNameStringID = 8002;
            world.unit_classes_mut().insert(slot, class)
        });
        assert_ne!(handle_a, handle_b);

        assert_eq!(uc_at_in(&owner_a, 3), handle_a as usize);
        assert_eq!(uc_at_in(&owner_b, 3), handle_b as usize);
        assert_eq!(with_class_at_in(&owner_a, 3, |c| c.unit_type()), Some(101));
        assert_eq!(with_class_at_in(&owner_b, 3, |c| c.unit_type()), Some(202));
        assert_eq!(try_with_class_in(&owner_a, handle_a as usize, |c| c.fields.mNameStringID), Some(7001));
        assert_eq!(try_with_class_in(&owner_a, handle_b as usize, |c| c.fields.mNameStringID), None);
        assert_eq!(try_with_class_in(&owner_b, handle_b as usize, |c| c.fields.mNameStringID), Some(8002));
        assert_eq!(try_with_class_in(&owner_b, handle_a as usize, |c| c.fields.mNameStringID), None);

        owner_a.inspect(caller, |world| {
            assert_eq!(ClassRef::at(3).unwrap().resolve(world).unwrap().fields.mUnitType, 101);
            assert!(ClassRef::Handle(handle_b).resolve(world).is_none());
        });
        owner_b.inspect(caller, |world| {
            assert_eq!(ClassRef::at(3).unwrap().resolve(world).unwrap().fields.mUnitType, 202);
            assert!(ClassRef::Handle(handle_a).resolve(world).is_none());
        });
    }
}
