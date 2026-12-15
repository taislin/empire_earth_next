//! The game's Rust bodies ee_sim calls (ee_sim cannot depend on ee_game): ee_game registers them at start
//! (`ee_rust_init`). Standalone simulations own a [`WorldAccess`] and pass its borrowed world
//! to the explicit APIs. Optional queries can use [`try_with_world`] before registration.

use crate::app::capture::Recording;
use crate::tech::area_records::AreaRecords;
use std::cell::{Cell, RefCell, RefMut};
use std::panic::Location;
use std::sync::{Arc, OnceLock};

/// Independently synchronized records shared with the presentation thread.
/// Each World has its own allocation. Ordered teardown can access these
/// records while the unit arena is already borrowed.
#[derive(Debug)]
pub struct SharedWorld {
    pub(crate) shutdown: std::sync::atomic::AtomicBool,
    /// The physics stream also supplies pathing, unit and scenario draws.
    pub random: Arc<ee_base::random::RandomStream>,
    /// Spans game resets while this session remains alive.
    pub recording: Arc<Recording>,
    /// Diagnostic identity while UpdateUnits is stepping a unit.
    pub stepping_unit: std::sync::atomic::AtomicU32,
    pub clock: Arc<crate::units::physics_save::SessionClock>,
    pub farms: super::farm_orders::FarmInput,
    pub fixups: Arc<LoadQueue>,
    pub restorables: super::restore::Restorables,
    pub ui: super::ui_posts::UiRegistration,
    pub preload: super::preload::PreloadQueue,
    pub editor: super::ui_posts::EditorRegistration,
    pub log: Arc<super::game_log::GameLog>,
    /// Stateless adapter to the renderer's effect manager.
    pub effects: super::effects::Provider,
    pub graphic_effects: Arc<super::graphic_effects::GraphicEffects>,
    pub graphics: Arc<crate::geom::graphic_store::GraphicLibrary>,
    pub models: crate::geom::model_library::ModelReader,
    pub collision: crate::geom::collision::CollisionStore,
    pub areas: Arc<AreaRecords>,
    pub environment: Arc<super::environment::Environment>,
    pub camera: Arc<super::camera_targets::CameraTargets>,
    pub minimap: Arc<crate::app::minimap_state::MiniMap>,
    /// Recursive section shared by simulation placement, the editor and rendering.
    /// Never wait on it while borrowing the arena.
    pub ghost_units: std::sync::LazyLock<Arc<crate::app::ghosts::GhostPreview>>,
    pub sounds: Arc<crate::units::audio::Sounds>,
}

impl SharedWorld {
    /// Signal the end of this session before running teardown callbacks.
    /// Clearing the current map for another game leaves this flag alone.
    pub fn begin_shutdown(&self) {
        self.shutdown.store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn shutting_down(&self) -> bool {
        self.shutdown.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Default for SharedWorld {
    fn default() -> Self {
        // Templates may release their media while the world's unit arena is
        // already in use. Keep only the three catalogs alive with them.
        let environment = Arc::new(super::environment::Environment::default());
        let areas = environment.areas.clone();
        Self {
            shutdown: Default::default(),
            random: environment.random.clone(),
            recording: environment.calamities.recording.clone(),
            stepping_unit: Default::default(),
            clock: environment.calamities.recording.clock.clone(),
            effects: Default::default(),
            graphic_effects: areas.graphic_effects.clone(),
            graphics: areas.graphics.clone(),
            sounds: areas.sounds.clone(),
            areas,
            farms: Default::default(),
            fixups: Default::default(),
            restorables: Default::default(),
            ui: Default::default(),
            preload: Default::default(),
            editor: Default::default(),
            log: Default::default(),
            models: Default::default(),
            collision: Default::default(),
            environment,
            camera: Default::default(),
            minimap: Default::default(),
            ghost_units: Default::default(),
        }
    }
}

/// The game binds its owning cell once.
pub trait GameWorld: Sync {
    fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&crate::World));
    fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World));
}

// Keep the caller's location and unwind checks when a session owner is
// passed explicitly. Neither operation consults the registered game.
impl dyn GameWorld + '_ {
    #[track_caller]
    pub fn inspect<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
        self.inspect_at(Location::caller(), f)
    }

    fn inspect_at<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&crate::World) -> R) -> R {
        let mut f = Some(f);
        let mut out = None;
        self.read(caller, &mut |w| {
            if let Some(cb) = f.take() {
                out = Some(cb(w));
            }
        });
        out.expect("world_read hook must invoke callback once")
    }

    #[track_caller]
    pub fn update<R>(&self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        self.update_at(Location::caller(), f)
    }

    fn update_at<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&mut crate::World) -> R) -> R {
        let mut f = Some(f);
        let mut out = None;
        self.write(caller, &mut |w| {
            if let Some(cb) = f.take() {
                out = Some(cb(w));
            }
        });
        out.expect("world_write hook must invoke callback once")
    }
}

/// Callback queued for the loaded game's first tick with exclusive `&mut World` access.
pub type AfterLoadWorldFn = Box<dyn FnOnce(&mut crate::World) + Send>;

/// Work that must run without the World borrow, before the next queued
/// restore. A caller can return a final edit after this work re-enters gameplay.
pub type AfterWorld = Box<dyn FnOnce() -> Option<AfterLoadWorldFn> + Send>;
pub type WorldStep = Box<dyn FnOnce(&mut crate::World) -> Option<AfterWorld> + Send>;

/// A single first-tick queue entry. Pure edits need no continuation.
pub enum WorldFixup {
    Apply(AfterLoadWorldFn),
    Then(WorldStep),
}

impl WorldFixup {
    pub fn apply(self, world: &mut crate::World) -> Option<AfterWorld> {
        match self {
            Self::Apply(f) => {
                f(world);
                None
            }
            Self::Then(f) => f(world),
        }
    }
}

/// Owners must restore their saved requests before graph searches attach to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadPhase {
    Restore,
    Resolve,
}

#[path = "load_queue.rs"]
mod load_queue;
pub use load_queue::LoadQueue;

/// The bodies ee_game registers.
pub struct GameHooks {
    /// The owner of this session's simulation and independent resources.
    pub world: &'static dyn GameWorld,
}

// This registration still exposes the active game and is tracked as a
// global service until its callers take the session explicitly.
static HOOKS: OnceLock<GameHooks> = OnceLock::new();

fn hooks() -> Option<&'static GameHooks> {
    HOOKS.get()
}

/// Only the test fixture has an implicit resource owner. Live clients pass
/// their own session or borrow the specific resource from their World.
#[cfg(any(test, feature = "test-world"))]
pub fn test_shared() -> Arc<SharedWorld> {
    TEST_WORLD.with(WorldAccess::shared)
}

#[cfg(any(test, feature = "test-world"))]
thread_local! {
    static TEST_WORLD: WorldAccess = WorldAccess::new(crate::World::new());
}

/// Owns the simulation world and checks each leaf borrow, independently of any
/// other world on the thread. The game synchronizes access between threads.
/// Even a read requires an exclusive borrow because callbacks may mutate the
/// world. A nested call must fail before it can observe the borrowed state.
pub struct WorldAccess {
    recording: Arc<Recording>,
    shared: Arc<SharedWorld>,
    world: RefCell<crate::World>,
    caller: Cell<&'static Location<'static>>,
}

impl WorldAccess {
    pub fn new(world: crate::World) -> Self {
        Self {
            recording: Arc::clone(&world.shared.recording),
            shared: Arc::clone(&world.shared),
            world: RefCell::new(world),
            caller: Cell::new(Location::caller()),
        }
    }

    /// Clone the session handle, leaving the game-state borrow untouched.
    pub fn recording(&self) -> Arc<Recording> {
        Arc::clone(&self.recording)
    }

    pub fn shared(&self) -> Arc<SharedWorld> {
        Arc::clone(&self.shared)
    }

    /// The area tables have their own synchronization. They stay accessible
    /// during final release, which can run inside unit teardown.
    pub fn areas(&self) -> Arc<AreaRecords> {
        Arc::clone(&self.shared.areas)
    }

    /// Read this owner directly, without consulting registered hooks.
    #[track_caller]
    pub fn inspect<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
        self.read(Location::caller(), f)
    }

    /// Mutate this owner directly, without consulting registered hooks.
    #[track_caller]
    pub fn update<R>(&self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        self.write(Location::caller(), f)
    }

    fn borrow(&self, caller: &'static Location<'static>) -> RefMut<'_, crate::World> {
        let world = self.world.try_borrow_mut().unwrap_or_else(|_| {
            panic!("nested World access on same thread: inner at {caller}, outer already held at {}", self.caller.get())
        });
        // Only read on contention. The RefMut, including on unwind, determines
        // whether there is an active caller and releases the borrow on drop.
        self.caller.set(caller);
        world
    }

    pub fn read<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&crate::World) -> R) -> R {
        f(&self.borrow(caller))
    }

    pub fn write<R>(&self, caller: &'static Location<'static>, f: impl FnOnce(&mut crate::World) -> R) -> R {
        f(&mut self.borrow(caller))
    }
}

/// Probe the game world. Before registration, return `None` without constructing
/// a world or invoking the callback. Unit tests supply their own fixture.
#[track_caller]
pub fn try_with_world<R>(f: impl FnOnce(&crate::World) -> R) -> Option<R> {
    read(Location::caller(), f)
}

/// Runs `f` with shared read access to the registered game world.
/// Standalone simulations use [`WorldAccess::inspect`].
#[track_caller]
pub fn with_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    read(Location::caller(), f).expect("game world unavailable, use WorldAccess::inspect for standalone simulations")
}

/// Runs `f` with exclusive mutable access to the registered game world.
/// Standalone simulations use [`WorldAccess::update`].
#[track_caller]
pub fn with_world_mut<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    write(Location::caller(), f)
}

/// [`with_world`] for `caller` (ee_game unit tests share the same fixture).
pub fn with_world_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&crate::World) -> R) -> R {
    read(caller, f).expect("game world unavailable, use WorldAccess::inspect for standalone simulations")
}

/// [`with_world_mut`] for `caller`.
pub fn with_world_mut_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut crate::World) -> R) -> R {
    write(caller, f)
}

/// The read access of [`with_world`] and [`with_world_at`]: the registered game world or a test fixture.
fn read<R>(caller: &'static Location<'static>, f: impl FnOnce(&crate::World) -> R) -> Option<R> {
    if let Some(h) = hooks() {
        return Some(h.world.inspect_at(caller, f));
    }
    #[cfg(any(test, feature = "test-world"))]
    {
        Some(TEST_WORLD.with(|cell| cell.read(caller, f)))
    }
    #[cfg(not(any(test, feature = "test-world")))]
    {
        None
    }
}

/// The write access of [`with_world_mut`] and [`with_world_mut_at`].
fn write<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut crate::World) -> R) -> R {
    if let Some(h) = hooks() {
        return h.world.update_at(caller, f);
    }
    #[cfg(any(test, feature = "test-world"))]
    {
        TEST_WORLD.with(|cell| cell.write(caller, f))
    }
    #[cfg(not(any(test, feature = "test-world")))]
    {
        panic!("game world unavailable, use WorldAccess::update for standalone simulations")
    }
}

/// The session resources needed by the two phases of game startup.
pub struct GameSession {
    pub ai: Arc<crate::ai::Session>,
    pub shared: Arc<SharedWorld>,
}

impl Default for GameSession {
    fn default() -> Self {
        let ai = Arc::new(crate::ai::Session::default());
        Self { shared: ai.shared.clone(), ai }
    }
}

/// Registers the game's bodies once. Hand the world-owned AI session to the
/// startup code while the world is available. The caller must not hold a
/// world borrow during database compilation or network initialization.
pub fn register(hooks: GameHooks, records: super::view::PublishedWorld) -> GameSession {
    let mut session = None;
    let registered = HOOKS.get_or_init(|| {
        hooks.world.write(Location::caller(), &mut |world| {
            world.published_rts = Some(records.clone());
            session = Some(GameSession { ai: Arc::clone(&world.ai_session), shared: world.shared.clone() });
        });
        assert!(session.is_some(), "world_write hook must invoke callback once");
        hooks
    });
    if session.is_none() {
        registered.world.read(Location::caller(), &mut |world| {
            session = Some(GameSession { ai: Arc::clone(&world.ai_session), shared: world.shared.clone() });
        });
    }
    session.expect("world_read hook must invoke callback once")
}

/// Whether the game hooks have been registered (`false` in standalone unit tests).
pub fn is_installed() -> bool {
    hooks().is_some()
}
