//! The game's Rust bodies ee_sim calls (ee_sim cannot depend on ee_game): ee_game registers them at start
//! (`ee_rust_init`), as it does the loading progress (rmap object.rs). Unregistered (the unit tests): the defaults
//! below.

use std::cell::{Cell, RefCell};
use std::panic::Location;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Shared read hook into the game's single owned [`crate::World`].
pub type WorldReadHook = fn(&'static std::panic::Location<'static>, &mut dyn FnMut(&crate::World));
/// Exclusive write hook into the game's single owned [`crate::World`].
pub type WorldWriteHook = fn(&'static std::panic::Location<'static>, &mut dyn FnMut(&mut crate::World));
/// Callback queued for the loaded game's first tick with exclusive `&mut World` access.
pub type AfterLoadWorldFn = Box<dyn FnOnce(&mut crate::World) + Send>;

/// The bodies ee_game registers.
pub struct GameHooks {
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
    /// `EeDataGraphicObjectFields` of a live `EEGraphicObject*` (`EEModel*`).
    pub graphic_object_fields: fn(u64) -> *mut ee_data::tables::EeDataGraphicObjectFields,
    /// `((EESoundObject*)sound)->mSampleID`.
    pub sound_sample_id: fn(u64) -> u32,
}

static HOOKS: OnceLock<GameHooks> = OnceLock::new();

thread_local! {
    /// Fallback [`crate::World`] used only when `ee_game` has not registered hooks (i.e. `ee_sim` unit tests).
    static FALLBACK_WORLD: RefCell<crate::World> = RefCell::new(crate::World::new());
    /// The caller holding the [`crate::World`] on this thread (production and the test fallback alike).
    static HELD: Cell<Option<&'static Location<'static>>> = const { Cell::new(None) };
}

/// Marks the [`crate::World`] held on this thread for its lifetime. Any second access on the same thread, a read
/// included, panics naming both callers: ee_game's owner (`sim_world.rs`) and the unit tests' fallback below take
/// it alike, so a nested access a test runs fails the test the way it would crash the game.
pub struct WorldHeld(());

impl WorldHeld {
    /// Takes the thread's hold for `caller`; panics if this thread already holds the World.
    pub fn enter(caller: &'static Location<'static>) -> Self {
        if let Some(prev) = HELD.with(Cell::get) {
            panic!("nested World access on same thread: inner at {caller}, outer already held at {prev}");
        }
        HELD.with(|c| c.set(Some(caller)));
        Self(())
    }
}

impl Drop for WorldHeld {
    fn drop(&mut self) {
        HELD.with(|c| c.set(None));
    }
}

/// Runs `f` with shared read access to the simulation's single owned [`crate::World`].
#[track_caller]
pub fn with_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    read(Location::caller(), f)
}

/// Runs `f` with exclusive mutable access to the simulation's single owned [`crate::World`].
#[track_caller]
pub fn with_world_mut<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    write(Location::caller(), f)
}

/// [`with_world`] for `caller` (ee_game's unit tests reach the same fallback World through it).
pub fn with_world_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&crate::World) -> R) -> R {
    read(caller, f)
}

/// [`with_world_mut`] for `caller`.
pub fn with_world_mut_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut crate::World) -> R) -> R {
    write(caller, f)
}

/// The read access of [`with_world`] and [`with_world_at`]: the registered game's World, else the tests' fallback.
fn read<R>(caller: &'static Location<'static>, f: impl FnOnce(&crate::World) -> R) -> R {
    if let Some(h) = HOOKS.get() {
        let mut f = Some(f);
        let mut out = None;
        (h.world_read)(caller, &mut |w| {
            if let Some(cb) = f.take() {
                out = Some(cb(w));
            }
        });
        out.expect("world_read hook must invoke callback once")
    } else {
        let _held = WorldHeld::enter(caller);
        FALLBACK_WORLD.with(|cell| f(&cell.borrow()))
    }
}

/// The write access of [`with_world_mut`] and [`with_world_mut_at`].
fn write<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut crate::World) -> R) -> R {
    if let Some(h) = HOOKS.get() {
        let mut f = Some(f);
        let mut out = None;
        (h.world_write)(caller, &mut |w| {
            if let Some(cb) = f.take() {
                out = Some(cb(w));
            }
        });
        out.expect("world_write hook must invoke callback once")
    } else {
        let _held = WorldHeld::enter(caller);
        FALLBACK_WORLD.with(|cell| f(&mut cell.borrow_mut()))
    }
}

/// Registers the game's bodies (once).
pub fn register(hooks: GameHooks) {
    let _ = HOOKS.set(hooks);
}

/// Whether the game hooks have been registered (`false` in standalone unit tests).
pub fn is_installed() -> bool {
    HOOKS.get().is_some()
}

/// `&gWorld` (0 if unregistered).
pub fn world_address() -> u64 {
    HOOKS.get().map_or(0, |h| (h.world_address)())
}

/// `RTSWorld`'s record (`EeRtsWorldFields`) of a world object (null if unregistered).
pub fn world_rts_fields(world: u64) -> *const crate::records::EeRtsWorldFields {
    HOOKS.get().map_or(std::ptr::null(), |h| (h.world_rts_fields)(world))
}

/// `EEWorld`'s record (`EeWorldFields`) of a world object (null if unregistered).
pub fn world_fields(world: u64) -> *mut crate::records::EeWorldFields {
    HOOKS.get().map_or(std::ptr::null_mut(), |h| (h.world_fields)(world))
}

/// `&world->mGameOptions` (an `EEGameOptions*`) of a world object (0 if unregistered).
pub fn world_game_options(world: u64) -> u64 {
    HOOKS.get().map_or(0, |h| (h.world_game_options)(world))
}

/// `&world->mLobbyOptions` (an `EEGameOptions*`) of a world object (0 if unregistered).
pub fn world_lobby_options(world: u64) -> u64 {
    HOOKS.get().map_or(0, |h| (h.world_lobby_options)(world))
}

/// `gWorld.mUnits.mFirst` (0 if unregistered or empty).
pub fn world_units_first() -> u64 {
    HOOKS.get().map_or(0, |h| (h.world_units_first)())
}

/// `RTSDummyHead(link) != NULL`: whether `link` is `&gWorld.mUnits` (`false` if unregistered).
pub fn is_world_units_head(link: u64) -> bool {
    HOOKS.get().is_some_and(|h| (h.is_world_units_head)(link))
}

/// `EETechHost`: the tech tree walk host callback (`None` if unregistered).
pub fn tech_host() -> Option<crate::tech::nodes::EeTechHostFn> {
    HOOKS.get().map(|h| h.tech_host)
}

/// `gPhysics` pointer (0 if unregistered or before physics exists).
pub fn physics_ptr() -> u64 {
    HOOKS.get().map_or(0, |h| (h.physics_ptr)())
}

/// `gPhysics`'s saved block (`EeUnitsPhysicsSaved`), null if unregistered or before physics exists.
pub fn physics_saved() -> *const crate::units::physics_save::EeUnitsPhysicsSaved {
    HOOKS.get().map_or(std::ptr::null(), |h| (h.physics_saved)())
}

/// `gPhysics->mRandom.Generate()` (0.0 if unregistered).
pub fn physics_generate() -> f32 {
    HOOKS.get().map_or(0.0, |h| (h.physics_generate)())
}

/// `gEffectDetail` preference value (0 if unregistered).
pub fn effect_detail() -> u32 {
    HOOKS.get().map_or(0, |h| (h.effect_detail)())
}

/// `EeDataGraphicEffectFields` of a live `EEGraphicEffect*` (null if unregistered).
pub fn graphic_effect_fields(effect: u64) -> *const ee_data::tables::EeDataGraphicEffectFields {
    HOOKS.get().map_or(std::ptr::null(), |h| (h.graphic_effect_fields)(effect))
}

/// `EeDataGraphicObjectFields` of a live `EEGraphicObject*` (`EEModel*`) (null if unregistered).
pub fn graphic_object_fields(object: u64) -> *mut ee_data::tables::EeDataGraphicObjectFields {
    HOOKS.get().map_or(std::ptr::null_mut(), |h| (h.graphic_object_fields)(object))
}

/// `((EESoundObject*)sound)->mSampleID` (0 if unregistered).
pub fn sound_sample_id(sound: u64) -> u32 {
    HOOKS.get().map_or(0, |h| (h.sound_sample_id)(sound))
}

/// `gWorld.GetUnit(id)` (0: none, or no world registered).
pub fn world_unit(id: u32) -> u64 {
    HOOKS.get().map_or(0, |h| (h.world_unit)(id)) as u64
}

/// `EEAfterLoad(f)` (unregistered: dropped, as no game runs).
pub fn after_load(f: Box<dyn FnOnce() + Send>) {
    if let Some(h) = HOOKS.get() {
        (h.after_load)(f);
    }
}

/// `EEAfterLoad(f)` with exclusive `&mut World` access (unregistered: dropped, as no game runs).
pub fn after_load_world(f: AfterLoadWorldFn) {
    if let Some(h) = HOOKS.get() {
        (h.after_load_world)(f);
    }
}

/// `RTSUnit::FreeNode()` on `unit` (unregistered: nothing).
pub fn rts_free_node(unit: u64) {
    if let Some(h) = HOOKS.get() {
        (h.rts_free_node)(unit);
    }
}

/// `RTSUnit::Reset()` on `unit` (unregistered: nothing).
pub fn rts_reset(unit: u64) {
    if let Some(h) = HOOKS.get() {
        (h.rts_reset)(unit);
    }
}

/// `RTSUnit::Initialize(linked)` on `unit` (unregistered: nothing).
pub fn rts_initialize(unit: u64, linked: i64) {
    if let Some(h) = HOOKS.get() {
        (h.rts_initialize)(unit, linked);
    }
}

/// `EESendGroupCommand(group, target, player id, command, queue)` (unregistered: nothing).
pub fn msg_group_command(group: u64, target: u64, player_id: u32, command: i32, queue: i32) {
    if let Some(h) = HOOKS.get() {
        (h.msg_group_command)(group, target, player_id, command, queue);
    }
}

/// `player->KillUnit(unit, false)` (unregistered: nothing).
pub fn player_kill_unit(player: u64, unit: u64) {
    if let Some(h) = HOOKS.get() {
        (h.player_kill_unit)(player, unit);
    }
}

/// The scenario world statement `op` (arguments `a`, context `ctx`: a host context, an effect run for the run's
/// statements) on ee_game's exports (unregistered: None, the C++ host's).
pub fn scenario_world(ctx: *mut std::ffi::c_void, op: u32, a: &[i64]) -> Option<i64> {
    HOOKS.get().and_then(|h| (h.scenario_world)(ctx, op, a))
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

/// `GetIsLoadingScenario()`: set while a scenario file is loaded (ee_game persist_save.rs `loader_load`).
static LOADING_SCENARIO: AtomicBool = AtomicBool::new(false);

/// Sets `GetIsLoadingScenario()`'s flag (ee_game's loader).
pub fn set_loading_scenario(on: bool) {
    LOADING_SCENARIO.store(on, Ordering::Release);
}

/// `GetIsLoadingScenario()`.
pub fn loading_scenario() -> bool {
    LOADING_SCENARIO.load(Ordering::Acquire)
}
