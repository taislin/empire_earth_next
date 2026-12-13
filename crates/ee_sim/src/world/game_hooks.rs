//! The game's Rust bodies ee_sim calls (ee_sim cannot depend on ee_game): ee_game registers them at start
//! (`ee_rust_init`). Standalone simulations own a [`WorldAccess`] and pass its borrowed world
//! to the explicit APIs. Optional queries can use [`try_with_world`] before registration.

use crate::app::capture::Recording;
use std::cell::{Cell, RefCell, RefMut};
use std::panic::Location;
use std::sync::{Arc, OnceLock};

/// A recorder is independent of the current state borrow. Reentrant callbacks
/// may obtain the recorder, but cannot take a second borrow of the world.
pub enum ReadRequest<'a> {
    State(&'a mut dyn FnMut(&crate::World)),
    Recording(&'a mut Option<Arc<Recording>>),
}

pub type WorldReadHook = fn(&'static Location<'static>, ReadRequest<'_>);
/// Exclusive write hook into the game's single owned [`crate::World`].
pub type WorldWriteHook = fn(&'static std::panic::Location<'static>, &mut dyn FnMut(&mut crate::World));
/// Callback queued for the loaded game's first tick with exclusive `&mut World` access.
pub type AfterLoadWorldFn = Box<dyn FnOnce(&mut crate::World) + Send>;

/// The bodies ee_game registers.
pub struct GameHooks {
    /// Stateless adapter to the renderer's effect manager.
    pub effects: super::effects::Provider,
    /// `gWorld.GetUnit(id)`: the unit of an id in the one world, 0 if none (ee_game rts/world.rs `g_world_unit`)
    pub world_unit: fn(u32) -> usize,
    /// `EEAfterLoad(f)`: `f` run at the loaded game's first tick, in order with the C++ fixups (ee_game physics.rs)
    pub after_load: fn(Box<dyn FnOnce() + Send>),
    /// `EEAfterLoad(f)` with exclusive `&mut World` access at the loaded game's first tick (ee_game physics.rs)
    pub after_load_world: fn(AfterLoadWorldFn),
    /// `RTSUnit::FreeNode()` on a unit (ee_game rts/units.rs `free_node`; units unit_calls.rs: `EEUnit::FreeNode`)
    pub rts_free_node: fn(u64),
    /// `RTSUnit::Reset()` on a unit (ee_game rts/units.rs `reset`; units round 20: the hosts' `Reset()` calls)
    pub rts_reset: fn(u64),
    /// `RTSUnit::Initialize(linked)` on a unit (ee_game rts/units.rs `initialize`)
    pub rts_initialize: fn(u64, i64),
    /// `EESendGroupCommand(group, target, player id, command, queue)` (ee_game gamecpp message.rs
    /// `ee_gamecpp_msg_group_command`; units round 20: were EEGroup.cpp's)
    pub msg_group_command: fn(u64, u64, u32, i32, i32),
    /// `RTSPlayer::KillUnit(unit, false)` of the player on the unit (ee_game rts/units.rs `ee_rts_player_kill_unit`;
    /// scenario/RTS round 5: the scenario statements' kills)
    pub player_kill_unit: fn(u64, u64),
    /// The scenario manager's world statements on ee_game's exports (ee_game gamecpp scenario_world.rs; scenario/RTS
    /// round 5): the operation's answer, None for the C++ host's
    pub scenario_world: fn(*mut std::ffi::c_void, u32, &[i64]) -> Option<i64>,
    /// Shared read access to the game's single owned [`crate::World`] (for transitional callers without `&World`).
    pub world_read: WorldReadHook,
    /// Exclusive mutable access to the game's single owned [`crate::World`] (for transitional callers without `&mut World`).
    pub world_write: WorldWriteHook,
    /// `&gWorld` (0 if none).
    pub world_address: fn() -> u64,
    /// `RTSWorld`'s record (`EeRtsWorldFields`) of a world object.
    pub world_rts_fields: fn(u64) -> *const crate::records::EeRtsWorldFields,
    /// `EEWorld`'s record (`EeWorldFields`) of a world object.
    pub world_fields: fn(u64) -> *mut crate::records::EeWorldFields,
    /// `&world->mGameOptions` (an `EEGameOptions*`) of a world object.
    pub world_game_options: fn(u64) -> u64,
    /// `&world->mLobbyOptions` (an `EEGameOptions*`) of a world object.
    pub world_lobby_options: fn(u64) -> u64,
    /// `gWorld.mUnits.mFirst` (first unit in the world's unit chain, 0 if none).
    pub world_units_first: fn() -> u64,
    /// `RTSDummyHead(link) != NULL`: whether `link` is `&gWorld.mUnits`.
    pub is_world_units_head: fn(u64) -> bool,
    /// `EETechHost`: the tech tree walk host callback.
    pub tech_host: crate::tech::nodes::EeTechHostFn,
    /// `gPhysics` pointer (0 before physics exists).
    pub physics_ptr: fn() -> u64,
    /// `gPhysics`'s saved block (`EeUnitsPhysicsSaved`), null before physics exists.
    pub physics_saved: fn() -> *const crate::units::physics_save::EeUnitsPhysicsSaved,
    /// `gPhysics->mRandom.Generate()`.
    pub physics_generate: fn() -> f32,
    /// `gEffectDetail` preference value.
    pub effect_detail: fn() -> u32,
    /// `EeDataGraphicEffectFields` of a live `EEGraphicEffect*`.
    pub graphic_effect_fields: fn(u64) -> *const ee_data::tables::EeDataGraphicEffectFields,
    /// `((EESoundObject*)sound)->mSampleID`.
    pub sound_sample_id: fn(u64) -> u32,
}

// The registration stores only immutable dispatch and whether capture is enabled.
// Neither game state nor a handle into a particular recording belongs here.
static HOOKS: OnceLock<(GameHooks, bool)> = OnceLock::new();

pub(super) fn hooks() -> Option<&'static GameHooks> {
    HOOKS.get().map(|(game, _)| game)
}

/// Legacy producers that do not yet receive a recording explicitly use the
/// same host read boundary as other simulation queries. Skip the lock entirely
/// when capture is disabled. Never hold the world lock across a stream write.
#[track_caller]
pub(crate) fn recording() -> Option<Arc<Recording>> {
    if let Some((game, enabled)) = HOOKS.get() {
        let mut owner = None;
        if *enabled {
            (game.world_read)(Location::caller(), ReadRequest::Recording(&mut owner));
        }
        return owner;
    }
    #[cfg(any(test, feature = "test-world"))]
    {
        TEST_WORLD.with(|access| Some(access.recording()))
    }
    #[cfg(not(any(test, feature = "test-world")))]
    {
        None
    }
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
    world: RefCell<crate::World>,
    caller: Cell<&'static Location<'static>>,
}

impl WorldAccess {
    pub fn new(world: crate::World) -> Self {
        Self {
            recording: Arc::clone(&world.recording),
            world: RefCell::new(world),
            caller: Cell::new(Location::caller()),
        }
    }

    /// Clone the session handle, leaving the game-state borrow untouched.
    pub fn recording(&self) -> Arc<Recording> {
        Arc::clone(&self.recording)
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
        let mut f = Some(f);
        let mut out = None;
        (h.world_read)(
            caller,
            ReadRequest::State(&mut |w| {
                if let Some(cb) = f.take() {
                    out = Some(cb(w));
                }
            }),
        );
        return Some(out.expect("world_read hook must invoke callback once"));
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
        let mut f = Some(f);
        let mut out = None;
        (h.world_write)(caller, &mut |w| {
            if let Some(cb) = f.take() {
                out = Some(cb(w));
            }
        });
        return out.expect("world_write hook must invoke callback once");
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

/// Registers the game's bodies once. Hand the world-owned AI session to the
/// startup code while the world is available. The caller must not hold a
/// world borrow during database compilation or network initialization.
pub fn register(hooks: GameHooks) -> Arc<crate::ai::Session> {
    let mut session = None;
    let (registered, _) = HOOKS.get_or_init(|| {
        let mut enabled = false;
        (hooks.world_read)(
            Location::caller(),
            ReadRequest::State(&mut |world| {
                session = Some(Arc::clone(&world.ai_session));
                enabled = world.recording.active();
            }),
        );
        assert!(session.is_some(), "world_read hook must invoke callback once");
        (hooks, enabled)
    });
    if session.is_none() {
        (registered.world_read)(
            Location::caller(),
            ReadRequest::State(&mut |world| {
                session = Some(Arc::clone(&world.ai_session));
            }),
        );
    }
    session.expect("world_read hook must invoke callback once")
}

/// Whether the game hooks have been registered (`false` in standalone unit tests).
pub fn is_installed() -> bool {
    hooks().is_some()
}

/// `&gWorld` (0 if unregistered).
pub fn world_address() -> u64 {
    hooks().map_or(0, |h| (h.world_address)())
}

/// `RTSWorld`'s record (`EeRtsWorldFields`) of a world object (null if unregistered).
pub fn world_rts_fields(world: u64) -> *const crate::records::EeRtsWorldFields {
    hooks().map_or(std::ptr::null(), |h| (h.world_rts_fields)(world))
}

/// `EEWorld`'s record (`EeWorldFields`) of a world object (null if unregistered).
pub fn world_fields(world: u64) -> *mut crate::records::EeWorldFields {
    hooks().map_or(std::ptr::null_mut(), |h| (h.world_fields)(world))
}

/// `&world->mGameOptions` (an `EEGameOptions*`) of a world object (0 if unregistered).
pub fn world_game_options(world: u64) -> u64 {
    hooks().map_or(0, |h| (h.world_game_options)(world))
}

/// `&world->mLobbyOptions` (an `EEGameOptions*`) of a world object (0 if unregistered).
pub fn world_lobby_options(world: u64) -> u64 {
    hooks().map_or(0, |h| (h.world_lobby_options)(world))
}

/// `gWorld.mUnits.mFirst` (0 if unregistered or empty).
pub fn world_units_first() -> u64 {
    hooks().map_or(0, |h| (h.world_units_first)())
}

/// `RTSDummyHead(link) != NULL`: whether `link` is `&gWorld.mUnits` (`false` if unregistered).
pub fn is_world_units_head(link: u64) -> bool {
    hooks().is_some_and(|h| (h.is_world_units_head)(link))
}

/// `EETechHost`: the tech tree walk host callback (`None` if unregistered).
pub fn tech_host() -> Option<crate::tech::nodes::EeTechHostFn> {
    hooks().map(|h| h.tech_host)
}

/// `gPhysics` pointer (0 if unregistered or before physics exists).
pub fn physics_ptr() -> u64 {
    hooks().map_or(0, |h| (h.physics_ptr)())
}

/// `gPhysics`'s saved block (`EeUnitsPhysicsSaved`), null if unregistered or before physics exists.
pub fn physics_saved() -> *const crate::units::physics_save::EeUnitsPhysicsSaved {
    hooks().map_or(std::ptr::null(), |h| (h.physics_saved)())
}

/// `gPhysics->mRandom.Generate()` (0.0 if unregistered).
pub fn physics_generate() -> f32 {
    hooks().map_or(0.0, |h| (h.physics_generate)())
}

/// `gEffectDetail` preference value (0 if unregistered).
pub fn effect_detail() -> u32 {
    hooks().map_or(0, |h| (h.effect_detail)())
}

/// `EeDataGraphicEffectFields` of a live `EEGraphicEffect*` (null if unregistered).
pub fn graphic_effect_fields(effect: u64) -> *const ee_data::tables::EeDataGraphicEffectFields {
    hooks().map_or(std::ptr::null(), |h| (h.graphic_effect_fields)(effect))
}

/// `((EESoundObject*)sound)->mSampleID` (0 if unregistered).
pub fn sound_sample_id(sound: u64) -> u32 {
    hooks().map_or(0, |h| (h.sound_sample_id)(sound))
}

/// `gWorld.GetUnit(id)` (0: none, or no world registered).
pub fn world_unit(id: u32) -> u64 {
    hooks().map_or(0, |h| (h.world_unit)(id)) as u64
}

/// `EEAfterLoad(f)` (unregistered: dropped, as no game runs).
pub fn after_load(f: Box<dyn FnOnce() + Send>) {
    if let Some(h) = hooks() {
        (h.after_load)(f);
    }
}

/// `EEAfterLoad(f)` with exclusive `&mut World` access (unregistered: dropped, as no game runs).
pub fn after_load_world(f: AfterLoadWorldFn) {
    if let Some(h) = hooks() {
        (h.after_load_world)(f);
    }
}

/// `RTSUnit::FreeNode()` on `unit` (unregistered: nothing).
pub fn rts_free_node(unit: u64) {
    if let Some(h) = hooks() {
        (h.rts_free_node)(unit);
    }
}

/// `RTSUnit::Reset()` on `unit` (unregistered: nothing).
pub fn rts_reset(unit: u64) {
    if let Some(h) = hooks() {
        (h.rts_reset)(unit);
    }
}

/// `RTSUnit::Initialize(linked)` on `unit` (unregistered: nothing).
pub fn rts_initialize(unit: u64, linked: i64) {
    if let Some(h) = hooks() {
        (h.rts_initialize)(unit, linked);
    }
}

/// `EESendGroupCommand(group, target, player id, command, queue)` (unregistered: nothing).
pub fn msg_group_command(group: u64, target: u64, player_id: u32, command: i32, queue: i32) {
    if let Some(h) = hooks() {
        (h.msg_group_command)(group, target, player_id, command, queue);
    }
}

/// `player->KillUnit(unit, false)` (unregistered: nothing).
pub fn player_kill_unit(player: u64, unit: u64) {
    if let Some(h) = hooks() {
        (h.player_kill_unit)(player, unit);
    }
}

/// The scenario world statement `op` (arguments `a`, context `ctx`: a host context, an effect run for the run's
/// statements) on ee_game's exports (unregistered: None, the C++ host's).
pub fn scenario_world(ctx: *mut std::ffi::c_void, op: u32, a: &[i64]) -> Option<i64> {
    hooks().and_then(|h| (h.scenario_world)(ctx, op, a))
}

/// `EEUnitCast<T>(gWorld.GetUnit(id))` (or its `dynamic_cast`): the unit of `id` when its object is of the kind `bit`
/// (`EE_OBJECT_KIND_UNIT`, `EE_OBJECT_KIND_COMPLEX_UNIT`), else 0.
pub fn world_unit_of_kind(id: u32, bit: u32) -> u64 {
    let unit = world_unit(id);
    if unit != 0
        && crate::units::rec::with_unit(unit, |u| crate::units::kinds::object_kinds_of(u.rts.mObjectKind.mValue))
            .is_some_and(|k| k & bit != 0)
    {
        unit
    } else {
        0
    }
}

/// `EEUnitCast<EEComplexUnit>(gWorld.GetUnit(id))`
pub fn world_complex(id: u32) -> u64 {
    world_unit_of_kind(id, crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT)
}

/// `dynamic_cast<EEUnit*>(gWorld.GetUnit(id))`
pub fn world_eeunit(id: u32) -> u64 {
    world_unit_of_kind(id, crate::units::kinds::EE_OBJECT_KIND_UNIT)
}
