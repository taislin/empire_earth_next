//! The physics thread's own bodies (`EEPhysics`, world lane round 1): the tick, the input queue's drain, the
//! out-of-synch checksum and its dump, the unit swaps, the civilization and resource timers, the weather, the
//! messages, the autosave and the timing. Game core round 27: the object is Rust's ([`EePhysicsObject`], ee/EEPhysics.h
//! its view; EEPhysics.cpp is gone), and each call a body makes on another object is one operation ([`EePhysCpp`])
//! answered in Rust by `answers`.
//!
//! The saved block (`EeUnitsPhysicsSaved`, the record `EEPhysics` derives from) is read and written in place; a
//! read or write is never held across a call back into the C++. Every C++ call that writes a capture record (the
//! unit store check, the world view check, the executed message, the UI fixture's hook) is made in the C++'s place and
//! order, and so is every random draw (RUST_PLAN 2.1).

// the C++'s own casts (`long` and `unsigned long` are 32-bit here, 64-bit on LP64)
#![allow(
    clippy::unnecessary_cast,
    clippy::excessive_precision,
    clippy::collapsible_if,
    clippy::neg_cmp_op_on_partial_ord
)]

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

/// The civilization choice's time limit and its two warnings (300, 270 and 240 s: EEGetCivTimerLimit 0x27ffae,
/// EEGetCivTimerSecondWarning 0x27ffba, EEGetCivTimerFirstWarning 0x27ffb4)
const CIV_TIMER_LIMIT: u32 = 300_000;
const CIV_TIMER_SECOND_WARNING: u32 = 270_000;
const CIV_TIMER_FIRST_WARNING: u32 = 240_000;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{GeTransformation, GeVector};
use ee_base::math::um::lrintf;
use ee_base::time::{ee_time_get, ee_time_of_day, EeTimeOfDay};
use ee_sim::units::physics_save::EeUnitsPhysicsSaved;

use crate::gamecpp as gc;
use crate::gamecpp::message::{group_len, group_unit};
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_sim::world::view::{PlayerView, UnitView, WorldView};

/// `EEPhysics`' own members after its two records (game core round 27: the class is a Rust allocation,
/// [`EePhysicsObject`]; EEPhysics.cpp is gone). `mRandom` follows them in the object.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EePhysicsMembers {
    /// the save and load requests' lock (an ee_base `EeTsSection`)
    pub mSaveGameLock: *mut crate::rts::EeCxxTsSection,
    /// the user-input messages executed (Init clears it; part of the out-of-synch checksum)
    pub mInputMessagesProcessed: i32,
    /// GetOutOfSynchChecksum's last result (written, never read)
    pub mLastOutOfSynchChecksum: u32,
    /// the queued save and load requests and unit swaps (Rust's: [`Lists`]; were two `std::vector`s)
    pub mLists: *mut c_void,
}

/// An `EEPhysics` (ee/EEPhysics.h is its view: the two records, the members, then the `URandom`).
#[repr(C)]
pub struct EePhysicsObject {
    pub rts: crate::rts::physics::EeRtsPhysicsFields,
    pub saved: EeUnitsPhysicsSaved,
    pub members: EePhysicsMembers,
    /// `mRandom` (a `URandom`: seed, multiplier, modulus, increment)
    pub random: [u32; 4],
}

/// The physics' queues: the save and load requests (`NEMessage*`, referenced; under `mSaveGameLock`) and the unit
/// swaps (old, new).
#[cfg_attr(test, allow(dead_code))] // (the tests run no physics)
#[derive(Default)]
struct Lists {
    load_save: Vec<P>,
    swaps: Vec<[P; 2]>,
}

/// The swaps as the units' and players' Rust reads them (the `vector` argument of `ee_units_player_units_swapped_kind`:
/// was a `std::vector<EEPUnitSwap>*`).
#[repr(C)]
pub struct EePhysicsSwapList {
    pub data: *const [usize; 2],
    pub len: usize,
}

#[cfg_attr(test, allow(dead_code))] // (the tests run no physics)
fn object<'a>(p: P) -> &'a mut EePhysicsObject {
    // SAFETY: the live physics (a Rust allocation), used on its thread before the next call that could free it
    unsafe { &mut *(p as *mut EePhysicsObject) }
}

#[cfg_attr(test, allow(dead_code))] // (the tests run no physics)
fn lists<'a>(p: P) -> &'a mut Lists {
    // SAFETY: the live physics' lists (made by ee_physics_new)
    unsafe { &mut *(object(p).members.mLists as *mut Lists) }
}

/// `new EEPhysics(graphics, timer)`: the engine's part first (the thread, its events, the timer: 1 tick a second,
/// priority 0xf), then the save-game lock, the clocks reset and the thread's main loop started.
pub fn ee_physics_new(graphics: *mut c_void, timer: *mut c_void) -> *mut c_void {
    // SAFETY: every member is an integer, a float, a bool or a pointer: zero is a valid value of each
    let mut o: Box<EePhysicsObject> = Box::new(unsafe { std::mem::zeroed() });
    o.random = [1, 0x343fd, 0x8000_0000, 0x269ec3];
    o.members.mLists = Box::into_raw(Box::<Lists>::default()) as *mut c_void;
    let p = Box::into_raw(o) as *mut c_void;
    #[cfg(not(test))]
    crate::rts::physics::physics_construct(
        p as usize,
        crate::rts::physics::PhysicsConfig {
            graphics: graphics as usize,
            timer: timer as usize,
            default_ticks_per_second: 1,
            priority: 0xf,
        },
    );
    #[cfg(test)]
    let _ = (graphics, timer);
    ee_physics_construct(p);
    p
}

/// `delete gPhysics`: the save-game lock, then the engine's part (the thread stopped, its events and lock freed).
///
/// # Safety
/// `p` is from [`ee_physics_new`], not used again.
pub unsafe fn ee_physics_delete(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let o = p as *mut EePhysicsObject;
    // SAFETY: the caller's contract
    unsafe {
        ee_base::ts::ee_ts_section_free((*o).members.mSaveGameLock.cast());
        #[cfg(not(test))]
        crate::rts::physics::physics_destruct(p as usize);
        drop(Box::from_raw((*o).members.mLists as *mut Lists));
        drop(Box::from_raw(o));
    }
}

/// The physics' calls on other objects (p: the `EEPhysics`, or the object a call names), answered in Rust by
/// [`answers`] (each arm names the C++ statement it was).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EePhysCpp {
    // ---- the physics (p: the EEPhysics)
    /// `static_cast<EeUnitsPhysicsSaved*>(this)`
    Rec = 1,
    /// `TSScheduler::CreateCriticalSection(mSaveGameLock) == keseOK`
    CreateSaveLock,
    /// `mStartThreadMainLoop->Set()`
    StartMainLoop,
    InputMessages,
    SetInputMessages,
    SetLastChecksum,
    /// `mThread != NULL ? mThread->Post(a0, NULL, NULL, true) : 0`
    ThreadPost,
    /// `(*p)(a0)` (a loaded game's C fixup: ee_physics_after_load_call)
    FixupRun,
    ServerLockEnter,
    ServerLockLeave,
    SaveLockEnter,
    SaveLockLeave,
    LoadSaveCount,
    LoadSaveAt,
    LoadSaveSetNull,
    LoadSaveClear,
    LoadSavePush,
    SwapCount,
    SwapOld,
    SwapNew,
    SwapPush,
    SwapClear,
    // ---- a message (p: an NEMessage*)
    // ---- the captures
    TestHookCall,
    // ---- the communications
    /// `gCommunications != NULL && gCommunications->IsServer()`
    ProcessLocalInput,
    LogResponse,
    PauseGame,
    // ---- the world
    ScenarioCanShowDialog,
    UnitNext,
    CheckUnitList,
    // ---- a player (p: an EEPlayer*)
    /// `UnitsSwapped(((EEPhysics*)a0)->mUnitSwaps)`
    PlayerUnitsSwapped,
    PlayerAvailablePoints,
    PlayerSavedGroupLast,
    // ---- the groups (p: an EESelectedGroup*, an EEGroup* for the Group ones)
    // ---- a unit (p: an EEComplexUnit*)
    // ---- the other systems
    /// `new UWideString`
    /// `gResource->GetString(a0, *(UWideString*)p)`
    /// `gUserInterface->AddChatLogEntry(*(UWideString*)p, 0)`
    IsMainGameForm,
    OptionsButtonBlink,
    /// `gISKeyboard != NULL ? gISKeyboard->GetEntity(kKeyShift, *(ISEntity**)a0) : -1`
    ShiftKey,
    /// `((ISEntity*)p)->GetValue()`
    EntityValue,
    SetLastAutoSave,
}

use EePhysCpp as O;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub use super::answers::ee_physcpp;
    // the engine's part (rts physics.rs: the original's RTSPhysics bodies)
    pub use crate::rts::physics::{physics_handle_message, physics_load, physics_save, physics_set_speed};
    // the game's Rust the C++ cases called (not built in the tests)
    pub use crate::rts::units::ffi::ee_rts_eeplayer_add_pending_units;
    pub use crate::screens::area_effect_ffi::ee_screens_aem_tick;
    pub use crate::screens::civ_manager_ffi::ee_screens_civm_has_power;
    pub use crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking;
    // ee_sim's bodies the C++ cases called (their modules are the crate's own), the C runtime's generator
    pub(crate) use ee_base::plat_sys::file::imp::PlatFOpen;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_manager;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_round;
    pub(crate) use ee_sim::units::ai::game::ee_units_cu_ai_step;
    pub(crate) use ee_sim::units::uck_kinds::game::ee_units_uck_call;
    pub(crate) use ee_sim::units::unit_calls::game::ee_units_unit_call;
    pub(crate) use ee_sim::units::us_check::game::ee_units_us_check;
    extern "C" {
        pub fn srand(seed: core::ffi::c_uint);
        pub fn rand() -> core::ffi::c_int;
    }
}

/// The physics' calls, answered in Rust (game core round 27: were EEPhysics.cpp's `ee_physcpp` cases, one C++
/// statement each; each arm names the statement it replaces).
#[cfg(not(test))]
mod answers {
    use super::{lists, object, EePhysCpp, EePhysicsSwapList, P};
    use crate::gamecpp as gc;
    use ee_base::ts;
    use std::ffi::{c_char, c_void, CStr};

    fn enter_or_leave(section: *mut ts::EeTsSection, enter: bool) {
        // SAFETY: a live lock of the physics
        unsafe {
            if enter {
                ts::ee_ts_section_enter(section)
            } else {
                ts::ee_ts_section_leave(section)
            }
        }
    }

    pub fn ee_physcpp(op: EePhysCpp, p: usize, a: &[i64; 6]) -> i64 {
        use EePhysCpp as O;
        match op {
            // static_cast<EeUnitsPhysicsSaved*>(this)
            O::Rec => &mut object(p).saved as *mut _ as i64,
            // TSScheduler::CreateCriticalSection(mSaveGameLock) == keseOK
            O::CreateSaveLock => {
                object(p).members.mSaveGameLock = ts::ee_ts_section_new().cast();
                1
            }
            // mStartThreadMainLoop->Set()
            O::StartMainLoop => {
                // SAFETY: the engine's live event
                unsafe { ts::ee_ts_event_set(object(p).rts.mStartThreadMainLoop.cast()) };
                0
            }
            O::InputMessages => object(p).members.mInputMessagesProcessed as i64,
            O::SetInputMessages => {
                object(p).members.mInputMessagesProcessed = a[0] as i32;
                0
            }
            O::SetLastChecksum => {
                object(p).members.mLastOutOfSynchChecksum = a[0] as u32;
                0
            }
            // mThread != NULL ? mThread->Post(a0, NULL, NULL, true) : 0
            O::ThreadPost => {
                let thread = object(p).rts.mThread;
                if thread.is_null() {
                    0
                } else {
                    // SAFETY: the physics' live thread
                    unsafe {
                        ts::ee_ts_thread_post(
                            thread.cast(),
                            a[0] as u32,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            true,
                        ) as i64
                    }
                }
            }
            // (*run)(data): a loaded game's C fixup (ee_physics_after_load_call)
            O::FixupRun => {
                // SAFETY: the queued C function and its data
                unsafe { std::mem::transmute::<usize, extern "C" fn(usize)>(p)(a[0] as usize) };
                0
            }
            O::ServerLockEnter | O::ServerLockLeave => {
                enter_or_leave(object(p).rts.mServerMessageQueueLock.cast(), op == O::ServerLockEnter);
                0
            }
            O::SaveLockEnter | O::SaveLockLeave => {
                enter_or_leave(object(p).members.mSaveGameLock.cast(), op == O::SaveLockEnter);
                0
            }
            O::LoadSaveCount => lists(p).load_save.len() as i64,
            O::LoadSaveAt => lists(p).load_save[a[0] as usize] as i64,
            O::LoadSaveSetNull => {
                lists(p).load_save[a[0] as usize] = 0;
                0
            }
            O::LoadSaveClear => {
                lists(p).load_save.clear();
                0
            }
            O::LoadSavePush => {
                lists(p).load_save.push(a[0] as P);
                0
            }
            O::SwapCount => lists(p).swaps.len() as i64,
            O::SwapOld => lists(p).swaps[a[0] as usize][0] as i64,
            O::SwapNew => lists(p).swaps[a[0] as usize][1] as i64,
            O::SwapPush => {
                lists(p).swaps.push([a[0] as P, a[1] as P]);
                0
            }
            O::SwapClear => {
                lists(p).swaps.clear();
                0
            }
            // gEEMessageExecutedTestHook(message, phase) (TEST ONLY)
            O::TestHookCall => {
                let hook = gc::globals::get!(gEEMessageExecutedTestHook);
                // SAFETY: the fixture's hook (the caller checked it is set), on the physics thread
                unsafe {
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32)>(hook)(
                        p as *mut c_void,
                        a[0] as i32,
                    )
                };
                0
            }
            // gCommunications->ProcessLocalUserInput(message, slot)
            O::ProcessLocalInput => i64::from(gc::net::global().local_input(p as *mut c_void, a[0] as u8)),
            // SERVER->LogResponse(message)
            O::LogResponse => i64::from(ee_net::net::ffi_server::ee_net_sv_log_response(gc::net::global().server, p)),
            // SERVER->PauseGame()
            O::PauseGame => {
                ee_net::net::ffi_server::ee_net_sv_pause_game(gc::net::global().server, true);
                0
            }
            // gWorld.mScenarioManager && !gScenarioSimDialogs
            O::ScenarioCanShowDialog => i64::from(
                !crate::screens::editor_trigx_ffi::scenario_manager().is_null()
                    && !gc::globals::get!(gScenarioSimDialogs),
            ),
            // unit->mTileNode->mNext
            O::UnitNext => {
                let node = ee_sim::ids::TileNodeHandle::opt_raw(gc::records::rts(p).mTileNode) as *const P;
                // SAFETY: a live chained unit's node
                unsafe { *node as i64 }
            }
            // EE_CHECK_UNIT_LIST(&gWorld.mUnits, "EEPhysics::FlushWorld (start)")
            O::CheckUnitList => {
                crate::rts::units::ffi::ee_rts_unit_check_list(
                    (gc::records::g_world() + core::mem::offset_of!(gc::global_objects::WorldM, mUnits))
                        as *const c_void,
                    c"EEPhysics::FlushWorld (start)",
                );
                0
            }
            // player->UnitsSwapped(physics->mUnitSwaps)
            O::PlayerUnitsSwapped => {
                let swaps = &lists(a[0] as P).swaps;
                let list = EePhysicsSwapList { data: swaps.as_ptr(), len: swaps.len() };
                ee_sim::units::player_kind::ee_units_player_units_swapped_kind(
                    p as *mut c_void,
                    swaps,
                    &list as *const EePhysicsSwapList as *mut c_void,
                );
                0
            }
            // player->mCivilization.GetAvailablePoints()
            O::PlayerAvailablePoints => {
                // SAFETY: a live player's civilization record
                unsafe { (*ee_sim::units::player_objects::civilization_of(p as u64)).mAvailablePoints as u32 as i64 }
            }
            // ee_units_stats_value(player->mSavedGroups.mStats, series, 1)
            O::PlayerSavedGroupLast => {
                // SAFETY: a live player's statistics
                unsafe {
                    let stats = &*(*ee_sim::units::player_objects::statistics_of(p as u64)).mStats.as_ptr();
                    ee_sim::units::player_stats::ee_units_stats_value(stats, a[0] as u32, 1) as i64
                }
            }
            // gUIManager->GetCurrentForm() != NULL && its kind is the main game form's
            O::IsMainGameForm => i64::from(crate::screens::civ_direct::current_form_is_main_game()),
            // ((UIBlinkingButton*)gUIManager->GetMainGameForm()->GetControl(kMainGameIngameOptions))->SetIsBlinking(true)
            O::OptionsButtonBlink => {
                crate::screens::ui_direct::options_button_blink();
                0
            }
            // gISKeyboard != NULL ? gISKeyboard->GetEntity(kKeyShift, *(ISEntity**)a0) : -1
            O::ShiftKey => {
                let k = ee_base::input::system::system_keyboard();
                if k.is_null() {
                    -1
                } else {
                    // SAFETY: the live keyboard; the caller's out slot
                    unsafe {
                        ee_base::input::ffi::ee_input_keyboard_entity(
                            k,
                            225,
                            core::ptr::with_exposed_provenance_mut(a[0] as usize),
                        ) as i64
                    }
                }
            }
            // entity->GetValue()
            O::EntityValue => ee_base::input::ffi::ee_input_entity_value(p as *const _) as i64,
            // gGamePreferences.mSettings.mLastAutoSave = UWideString(text)
            O::SetLastAutoSave => {
                // SAFETY: the caller's NUL-terminated text
                let text = unsafe { CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a[0] as usize)) };
                gc::wstr::assign(
                    gc::global_objects::settings() as usize + gc::global_objects::SET_LAST_AUTO_SAVE,
                    text.to_bytes(),
                );
                0
            }
        }
    }
}

/// The tests run no C++: a call is a bug of the test.
#[cfg(test)]
mod sys {
    use super::EePhysCpp;
    pub fn ee_physcpp(op: EePhysCpp, _: usize, _: &[i64; 6]) -> i64 {
        panic!("no C++ in the tests ({op:?})")
    }
    pub fn physics_handle_message(_: usize, _: u32) {
        panic!("no engine in the tests")
    }
    pub fn physics_load(_: usize, _: usize) -> i32 {
        panic!("no engine in the tests")
    }
    pub fn physics_save(_: usize, _: usize) -> i32 {
        panic!("no engine in the tests")
    }
    pub fn physics_set_speed(_: usize, _: f32) {
        panic!("no engine in the tests")
    }
    pub fn ee_units_us_check(_: u64) -> u64 {
        panic!("no world in the tests")
    }
    pub fn ee_units_unit_call(_: i32, _: *mut core::ffi::c_void, _: i64, _: i64, _: i64, _: i64) -> i64 {
        panic!("no world in the tests")
    }
    pub fn ee_scenario_en_manager(_: *mut core::ffi::c_void, _: u32) {
        panic!("no world in the tests")
    }
    pub fn ee_scenario_en_round(_: *mut core::ffi::c_void, _: u32, _: *const core::ffi::c_void, _: i32, _: i32) {
        panic!("no world in the tests")
    }
    pub unsafe fn srand(_: core::ffi::c_uint) {
        panic!("no C runtime in the tests")
    }
    pub unsafe fn rand() -> core::ffi::c_int {
        panic!("no C runtime in the tests")
    }
    pub fn ee_units_cu_ai_step(_: *mut core::ffi::c_void) {
        panic!("no world in the tests")
    }
    pub fn ee_units_uck_call(
        _: i32,
        _: *mut core::ffi::c_void,
        _: *mut core::ffi::c_void,
        _: u64,
        _: i64,
        _: i64,
        _: f32,
    ) -> i64 {
        panic!("no world in the tests")
    }
    pub fn ee_rts_eeplayer_add_pending_units(
        _: *mut core::ffi::c_void,
        _: &mut ee_sim::units::group_obj::EeUnitsPlayerGroups,
        _: bool,
        _: bool,
    ) {
        panic!("no world in the tests")
    }
    pub fn ee_screens_aem_tick(_: usize, _: f32) {
        panic!("no world in the tests")
    }
    pub fn ee_screens_civm_has_power(_: usize, _: i32) -> bool {
        panic!("no world in the tests")
    }
    pub fn ee_screens_cb_set_blinking(_: bool) -> i32 {
        panic!("no UI in the tests")
    }
    #[allow(non_snake_case)]
    pub unsafe fn PlatFOpen(_: *const core::ffi::c_char, _: *const core::ffi::c_char) -> *mut core::ffi::c_void {
        panic!("no files in the tests")
    }
}

/// The physics' `URandom` member (`mRandom`: the layout's offset).
fn random_of(p: P) -> *mut ee_base::random::EeURandom {
    (p + core::mem::offset_of!(EePhysicsObject, random)) as *mut ee_base::random::EeURandom
}

/// `mRandom.Generate()`
fn random(p: P) -> f32 {
    // SAFETY: the live physics' generator
    unsafe { ee_base::random::ee_urandom_generate(random_of(p)) }
}

/// `gPhysics->mRandom.Generate()`
#[cfg(not(test))]
pub(crate) fn random_generate() -> f32 {
    random(crate::gamecpp::globals::get!(gPhysics) as P)
}

/// `mRandom.GetSeed()`
fn random_seed(p: P) -> u32 {
    object(p).random[0]
}

/// A live player's pointer members (`EeUnitsPlayerObjects`).
fn objects<'a>(player: P) -> &'a ee_sim::units::player_objects::EeUnitsPlayerObjects {
    // SAFETY: a live player's record
    unsafe { &*ee_sim::world::player_fields::objects_of(player as u64) }
}

/// The player's running groups (`EE_UNITS_PLAYER_GROUPS_RUNNING`)
const RUNNING_GROUPS: u32 = ee_sim::units::group_obj::EE_UNITS_PLAYER_GROUPS_RUNNING;

/// `kCivPowerJustInTimeManufacturing`
const JIT_POWER: i32 = ee_sim::tech_consts::EECivPowerID::kCivPowerJustInTimeManufacturing as i32;

/// A unit's virtual call (`ee_units_unit_call`: `what`, two values)
fn unit_call(what: i32, unit: P, a: i64, b: i64) -> i64 {
    // SAFETY: a live unit
    sys::ee_units_unit_call(what, unit as *mut c_void, a, b, 0, 0)
}

/// `gWorld.mScenarioManager`'s `Update` or `ShowDialogMessage` (`EE_SCENARIO_MN_*`)
fn scenario_manager_op(op: u32) {
    let m = crate::gamecpp::records::g_fields().mScenarioManager as *mut c_void;
    sys::ee_scenario_en_manager(m, op)
}

/// `gWorld.mScenarioManager`'s round method `op` over two numbers (`ReplaceUnit(old, new)`)
fn scenario_manager_round(op: u32, a: i32, b: i32) {
    let m = crate::gamecpp::records::g_fields().mScenarioManager as *mut c_void;
    sys::ee_scenario_en_round(m, op, std::ptr::null(), a, b)
}

/// `EEComplexUnit::Step`: the unit's AI step unless it is disabled, then its class's `Update(unit)`.
fn unit_step(unit: P) {
    if !crate::gamecpp::records::cx(unit).mIsDisabled {
        // SAFETY: the live unit
        sys::ee_units_cu_ai_step(unit as *mut c_void);
    }
    let class = std::ptr::with_exposed_provenance_mut::<c_void>(crate::gamecpp::records::unit_class(unit));
    // SAFETY: the live unit and its class
    sys::ee_units_uck_call(ee_sim::units::uck_kinds::EE_UNITS_UCK_DO_UPDATE, class, unit as *mut c_void, 0, 0, 0, 0.0);
}

/// TEST ONLY: the unit store's check at message `at` (0: the tick's)
fn unit_store_check(at: u64) {
    sys::ee_units_us_check(at);
}

/// `gContinentManagerChecksum`
fn continent_checksum() -> u32 {
    // SAFETY: the continent manager's live checksum member
    unsafe { *(crate::gamecpp::global_objects::gContinentManagerChecksum.0 as *const u32) }
}

/// `gWorld.mGameOptions.CanBuyCivilization()`
fn can_buy_civilization() -> bool {
    let options = crate::gamecpp::records::world_options_ptr(crate::gamecpp::records::g_world());
    crate::gamecpp::options::ee_gamecpp_options_can_buy_civilization(options as *mut c_void)
}

/// `RTSPhysics::SetSpeed` (rts physics.rs)
fn set_speed(p: P, speed: f32) {
    sys::physics_set_speed(p, speed)
}

/// `RTSPhysics::HandleMessage` (rts physics.rs): the engine's messages (the timer, the speed, the quit)
fn rts_handle_message(p: P, message: u32) {
    sys::physics_handle_message(p, message as u32)
}

type P = usize;

/// `mActiveGroup` of a live player (its `EeUnitsPlayerObjects` record)
fn active_group(p: P) -> P {
    objects(p).mActiveGroup.raw()
}

fn hf(op: O, p: P, a: &[i64], _f: &[f32]) -> i64 {
    let mut ai = [0i64; 6];
    ai[..a.len()].copy_from_slice(a);
    sys::ee_physcpp(op, p, &ai)
}

/// `inMessage->SetOriginatingSlot(slot)` (the per-unit interface's borrowed slot: ai_host.rs)
pub(crate) fn set_originating_slot(message: P, slot: u8) {
    crate::lle::nemsg::set_originating_slot(message, slot);
}

fn h(op: O, p: P, a: &[i64]) -> i64 {
    hf(op, p, a, &[])
}

fn h0(op: O) -> i64 {
    hf(op, 0, &[], &[])
}

/// `new EEMRecord(kind, {values})` (a Rust record: gamecpp mrecord.rs), its members integers.
fn int_record(kind: ee_sim::message_ids::EEMessageID, values: &[i64]) -> P {
    let values: Vec<_> = values.iter().map(|&v| crate::gamecpp::mrecord::EeGamecppMrValue::integer(v)).collect();
    crate::gamecpp::mrecord::new_record(kind as u8, &values)
}

fn hp(op: O, p: P, a: &[i64]) -> P {
    h(op, p, a) as P
}

/// `&gWorld` (constant: asked of the host once).
fn world() -> P {
    static WORLD: AtomicUsize = AtomicUsize::new(0);
    let mut w = WORLD.load(Ordering::Relaxed);
    if w == 0 {
        w = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
        WORLD.store(w, Ordering::Relaxed);
    }
    w
}

// ---- the world's, its players' and units' plain members, read through the world view (ee_sim world view.rs over
// the world layout: no C++ call; were the host's one-statement cases)

/// `f` over the world's view (the physics thread holds the world).
fn view<R>(f: impl FnOnce(&WorldView<'_>) -> R) -> R {
    // SAFETY: the physics thread's reads of the world it runs, as the C++ cases made them
    let token = crate::gamecpp::records::world_read();
    f(&WorldView::global(&token).expect("the world's layout"))
}

/// `gWorld.mNumPlayers`.
fn num_players() -> i64 {
    view(|w| w.num_players() as u32 as i64)
}

/// `gWorld.mPlayers[i]`.
fn player_at(i: i64) -> P {
    view(|w| w.player(i as usize).map_or(0, |pl| pl.handle() as P))
}

/// `gWorld.GetCurrentPlayer()`.
fn current_player() -> P {
    view(|w| w.current_player().map_or(0, |pl| pl.handle() as P))
}

/// `f` over the live player `pl`'s view.
fn player_view<R>(pl: P, f: impl FnOnce(PlayerView<'_>) -> R) -> R {
    // SAFETY: as view
    let token = crate::gamecpp::records::world_read();
    // SAFETY: a live player of the world
    f(unsafe { PlayerView::of(&token, pl as u64) }.expect("a player"))
}

/// `mPlayerID`, `mSlot` (`GetSlot()`), `mObserverMode`, `mGameResult`, `mCivilizationChosen`, `mShiftMode`.
fn player_id(pl: P) -> i64 {
    player_view(pl, |v| v.id() as u32 as i64)
}
fn player_slot(pl: P) -> i64 {
    player_view(pl, |v| v.slot() as i64)
}
fn player_observer(pl: P) -> bool {
    player_view(pl, |v| v.observer())
}
fn player_game_result(pl: P) -> i64 {
    player_view(pl, |v| {
        let r: u32 = v.player().saved.mGameResult;
        r as i64
    })
}
fn player_civ_chosen(pl: P) -> bool {
    player_view(pl, |v| v.player().saved.mCivilizationChosen)
}
fn player_shift_mode(pl: P) -> bool {
    player_view(pl, |v| v.player().fields.mShiftMode)
}

/// `f` over the live unit `u`'s view.
fn unit_view<R>(u: P, f: impl FnOnce(UnitView<'_>) -> R) -> R {
    // SAFETY: as view
    let token = crate::gamecpp::records::world_read();
    // SAFETY: a live unit of the world
    f(unsafe { UnitView::of(&token, u as u64) }.expect("a unit"))
}

/// A complex unit's `GetPlayer()`, `mIsCitizen`; a unit's `mUnitID`.
fn unit_player(u: P) -> P {
    unit_view(u, |v| v.player().map_or(0, |pl| pl.handle() as P))
}
fn unit_is_citizen(u: P) -> bool {
    unit_view(u, |v| v.complex_fields().mIsCitizen)
}
fn unit_id(u: P) -> i64 {
    unit_view(u, |v| v.id() as u32 as i64)
}

/// `gWorld.mGameOptions`' plain members (the world's options record).
fn options<'a>() -> &'a crate::app::game_options::EeAppOptionsFields {
    // SAFETY: the world's options record, read before the next C++ call
    unsafe { &*crate::gamecpp::records::world_options_at(world()) }
}

/// The client's `mHasLeftGame` (gCommunications an `EEClient`).
fn client_has_left() -> bool {
    gc::session_objs::with_client_tail(gc::globals::get!(gCommunications) as P, |t| t.mHasLeftGame)
}

/// The host's auto-save request to every client and itself (`SendToAllAndWait(new EEMRecord(kMessageLoadOrSaveGame,
/// {0, 1, CTs processed, TMGetTime(), 1, 0, name}), 15000, 12)`; the record's string a UWideString of `name`, a C
/// string).
fn send_auto_save(name: &[u8]) {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    let net = gc::net::global();
    let text = gc::hp(gc::O::StrNew, 0, &[]);
    gc::wstr::append(text, name);
    let cts = net.get(EeNetCommsField::CtsProcessed) as i64;
    let values = [
        V::integer(0),
        V::integer(1),
        V::integer(cts),
        V::integer(ee_time_get() as i64),
        V::integer(1),
        V::integer(0),
        V::string(text),
    ];
    let record = new_record(ee_sim::message_ids::EEMessageID::kMessageLoadOrSaveGame as u8, &values);
    gc::h(gc::O::StrFree, text, &[]);
    ee_net::net::ffi_server::ee_net_sv_send_to_all_and_wait(net.server, record, 15000, 12);
}

/// `gGamePreferences.mSettings`' plain members.
fn settings<'a>() -> &'a crate::app::settings::EeAppSettingsFields {
    // SAFETY: the preferences' settings record (Rust's global object), read before the next C++ call
    unsafe { &*gc::global_objects::settings() }
}

/// `gWorld.mWindYaw` (its address: the world's case).
fn wind_yaw<'a>() -> &'a mut f32 {
    // SAFETY: the world's float member, used before the next C++ call
    &mut crate::gamecpp::records::world(world()).mWindYaw
}

/// `EEPlayer::SetGameResult` (player_rest.rs).
fn set_game_result(player: P, result: i32) {
    use ee_sim::units::player_rest as pr;
    // SAFETY: a live player of the world, on the physics thread
    pr::game::ee_units_player_rest(
        player as *mut c_void,
        pr::EE_UNITS_PLAYER_REST_SET_GAME_RESULT,
        0,
        result as i64,
        0,
    );
}

/// `static_cast<NEMRecord*>(m)->Get<T>(index)` of a `size`-byte member, zero-extended (netrecord.rs, the size
/// verified)
fn ne_get(m: P, index: u32, size: usize) -> u64 {
    let at = crate::lle::netrecord::field_at(&mut crate::lle::netrecord::Native, m, index, size);
    let mut v = [0u8; 8];
    // SAFETY: the member's `size` bytes
    unsafe { core::ptr::copy_nonoverlapping(at, v.as_mut_ptr(), size) };
    u64::from_le_bytes(v)
}

/// A C string the C++ reads for the call.
fn cstr(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn sa(bytes: &[u8]) -> i64 {
    bytes.as_ptr() as usize as i64
}

/// `physics->mRandom.SetSeed(seed)` (no 0 -> 1 fix-up; a seed is taken as its low 32 bits).
pub(crate) fn set_random_seed(physics: *mut c_void, seed: u32) {
    object(physics as P).random[0] = seed;
}

/// The physics' saved block. Each use reads or writes one field; none is held across a C++ call.
pub(crate) fn rec(p: P) -> *mut EeUnitsPhysicsSaved {
    hp(O::Rec, p, &[]) as *mut EeUnitsPhysicsSaved
}

macro_rules! get {
    ($r:expr, $f:ident) => {
        // SAFETY: the physics' live record (rec), read now
        unsafe { (*$r).$f }
    };
}

macro_rules! set {
    ($r:expr, $f:ident, $v:expr) => {{
        let value = $v;
        // SAFETY: the physics' live record (rec), written now
        unsafe { (*$r).$f = value }
    }};
}

fn time() -> u32 {
    ee_time_get()
}

fn time_of_day() -> EeTimeOfDay {
    let mut t = EeTimeOfDay::default();
    // SAFETY: a live record
    unsafe { ee_time_of_day(&mut t) };
    t
}

const MESSAGE_PHYSICS_TICK: i64 = 0x28;
const MESSAGE_REMOVE_PLAYER: i64 = 0x2b;
/// The selection messages (kMessageSelectUnit .. kMessageSelectTheseUnits).
const SELECTION_MESSAGES: [i64; 11] = [0x48, 0x49, 0x4a, 0x4b, 0x4e, 0x4f, 0x50, 0x76, 0x82, 0x84, 0x96];
const SLOT_SERVER: i64 = 0xfe;
const SLOT_NONE: i64 = 0xff;
/// kWorldDeathmatchJitManufacturingDelay
const WORLD_JIT_DELAY: i64 = 94;
/// the area effects' period (ms)
const AREA_EFFECT_INTERVAL: f32 = 2000.0;
/// the wind direction's random walk step
const WIND_DRIFT: f32 = 0.005;

// ---- the loaded game's seed (Load sets it, the first tick spends it: "load equals continue", R5a.2)
/// A loaded game's fixup: a C function and its data (the C++ callers': ee_physics_after_load_call) or a Rust
/// body's (ee_sim's, through game_hooks.rs), in one queue so they run in the order they were queued.
#[cfg_attr(test, allow(dead_code))] // (the tests register no Rust fixup)
enum Fixup {
    Cpp(P, P),
    Rust(Box<dyn FnOnce() + Send>),
    World(Box<dyn FnOnce(&mut ee_sim::World) + Send>),
}

/// The loaded game's fixups (EEAfterLoad's, then EEAfterLoadLast's), run at its first tick (R5a.2, "load equals
/// continue").
static AFTER_LOAD: Mutex<(Vec<Fixup>, Vec<Fixup>)> = Mutex::new((Vec::new(), Vec::new()));

fn queue_fixup(last: bool, fixup: Fixup) {
    let mut lists = AFTER_LOAD.lock().unwrap_or_else(|e| e.into_inner());
    if last { &mut lists.1 } else { &mut lists.0 }.push(fixup);
}

/// Queues a C fixup, `run(data)` at the loaded game's first tick (`last`: after every other fixup of that tick; was
/// EEAfterLoad / EEAfterLoadLast's `std::function`).
pub fn ee_physics_after_load_call(last: bool, run: extern "C" fn(usize), data: usize) {
    queue_fixup(last, Fixup::Cpp(run as P, data));
}

/// Queues a Rust fixup (ee_sim's `game_hooks::after_load`: EEAfterLoad's list).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn after_load_rust(fixup: Box<dyn FnOnce() + Send>) {
    queue_fixup(false, Fixup::Rust(fixup));
}

/// Queues a Rust fixup receiving `&mut World` (ee_sim's `game_hooks::after_load_world`: EEAfterLoad's list).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn after_load_world_rust(fixup: Box<dyn FnOnce(&mut ee_sim::World) + Send>) {
    queue_fixup(false, Fixup::World(fixup));
}

/// Runs and frees the queued fixups (a fixup may queue more: they run at the next tick); the stepped units reordered
/// after the first list (R5b.4: as a fixup ordered them). A Rust fixup is freed when it ran (its captures: only
/// memory).
fn run_after_load() {
    for last in [false, true] {
        let fixups = {
            let mut lists = AFTER_LOAD.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(if last { &mut lists.1 } else { &mut lists.0 })
        };
        if fixups.is_empty() {
            continue;
        }
        for fixup in fixups {
            match fixup {
                Fixup::Cpp(run, data) => {
                    h(O::FixupRun, run, &[data as i64]);
                }
                Fixup::Rust(f) => f(),
                Fixup::World(f) => crate::sim_world::with_world_mut(f),
            }
        }
        if !last {
            ee_sim::units::us_fill::game::ee_units_order_reset_world();
        }
    }
}

/// IDS_JUST_IN_TIME_MANUFANUFACTURING_IS_NOW (ee/EEStringIDs.h).
const IDS_JUST_IN_TIME_MANUFANUFACTURING_IS_NOW: i64 = 31891;

/// A string of the resource file as a chat log line.
fn chat(id: i64) {
    let text = gc::hp(gc::O::StrNew, 0, &[]);
    gc::h(gc::O::ResString, text, &[id]);
    gc::wstr::add_chat(text);
    gc::h(gc::O::StrFree, text, &[]);
}

/// The shift key is up (no keyboard: not).
fn shift_key_up() -> bool {
    let mut entity: P = 0;
    h(O::ShiftKey, 0, &[&mut entity as *mut P as usize as i64]) == 0 && h(O::EntityValue, entity, &[]) == 0
}

/// The campaign texts as bytes: the campaign progress's user (`gCampaignUser`, "default"), the game's campaign (1) or
/// scenario (2) name.
fn campaign_text(which: i64) -> Vec<u8> {
    let options = crate::gamecpp::records::world_options_ptr(crate::gamecpp::records::g_world());
    match which {
        0 => b"default".to_vec(),
        1 => crate::gamecpp::wstr::bytes(options + crate::gamecpp::global_objects::OPT_CAMPAIGN_NAME),
        _ => crate::gamecpp::wstr::bytes(options + crate::gamecpp::global_objects::OPT_SCENARIO_NAME),
    }
}

/// `gWorld.mGameOptions.mCampaignName.GetLength()`
fn campaign_name_length() -> i64 {
    let options = crate::gamecpp::records::world_options_ptr(crate::gamecpp::records::g_world());
    crate::gamecpp::wstr::len(options + crate::gamecpp::global_objects::OPT_CAMPAIGN_NAME)
}

/// EndGame's won campaign scenario: the user's progress loaded, the scenario saved as completed.
fn campaign_win() {
    let (user, campaign, scenario) = (campaign_text(0), campaign_text(1), campaign_text(2));
    let checksum = options().mCampaignChecksum;
    let mut progress = crate::campaign::EeCampaignProgress::default();
    if progress.load(&user, &campaign, checksum, true) == 0 {
        progress.save_completed_scenario(&user, &campaign, &scenario, checksum);
    }
}

/// The constructor's body: the save-game lock, the clocks and queues reset (`Init`), the thread's main loop started.
pub fn ee_physics_construct(p: *mut c_void) {
    crate::gamecpp::gameops_direct::verify(0, &[h(O::CreateSaveLock, this(p), &[]), 281], &[]);
    ee_physics_init(p);
    h(O::StartMainLoop, this(p), &[]);
}

/// A save's or load's physics and file for [`save_operation`].
struct SaveFile {
    physics: P,
    file: *mut c_void,
}

/// ee_units physics_save.rs' calls: the base's part (RTSPhysics' Load or Save), else the file's primitives.
unsafe fn save_operation(
    context: *mut c_void,
    op: i32,
    _: u32,
    io: *mut ee_sim::units::player_save::EeUnitsPlayerSaveIo,
) -> i32 {
    // SAFETY: `load`'s or `save`'s local
    let c = unsafe { &*(context as *const SaveFile) };
    match op {
        ee_sim::units::physics_save::EE_UNITS_PHYSICS_SAVE_RTS_LOAD => sys::physics_load(c.physics, c.file as usize),
        ee_sim::units::physics_save::EE_UNITS_PHYSICS_SAVE_RTS_SAVE => sys::physics_save(c.physics, c.file as usize),
        // SAFETY: the live file; io lives for the call
        _ => unsafe { ee_sim::units::save_prim::game::ee_units_save_primitive(c.file, op, io) },
    }
}

/// `EEPhysics::Load`: the record's two era bodies (ee_units physics_save.rs); the loaded seed comes back at the first
/// tick.
pub fn physics_load(p: usize, file: usize, version: (u32, u32)) -> i32 {
    let c = SaveFile { physics: p, file: file as *mut c_void };
    let result = ee_sim::units::physics_save::ee_units_physics_load(
        &c as *const SaveFile as *mut c_void,
        save_operation,
        rec(p),
        version.0,
        version.1,
    );
    if result == 0 {
        ee_physics_loaded_seed(random_seed(p));
    }
    result as i32
}

/// `EEPhysics::Save`: as [`physics_load`].
pub fn physics_save(p: usize, file: usize) -> i32 {
    let c = SaveFile { physics: p, file: file as *mut c_void };
    ee_sim::units::physics_save::ee_units_physics_save(&c as *const SaveFile as *mut c_void, save_operation, rec(p))
        as i32
}

static LOADED_SEED: AtomicU32 = AtomicU32::new(0);
static LOADED_SEED_PENDING: AtomicBool = AtomicBool::new(false);

/// A loaded game's seed, put back at its first tick.
pub fn ee_physics_loaded_seed(seed: u32) {
    LOADED_SEED.store(seed, Ordering::Relaxed);
    LOADED_SEED_PENDING.store(true, Ordering::Relaxed);
}

/// `Init`: the clocks, tick counters and game flags reset; the queued server messages and load/save requests dropped.
fn init(p: P) {
    let r = rec(p);
    set!(r, mCurrentTick, 0);
    set!(r, mNumTicksDone, 0);
    set!(r, mF84, 0.0);
    set!(r, mTicksPerGameSecond, 0.0);
    set!(r, mGameTime, 0);
    set!(r, mTickSeconds, 0.0);
    set!(r, mTickRandom, 0);
    set!(r, mTimeOfDayStep, 0.0);
    set!(r, mTickTime, 0.0);
    set!(r, mGameClock, 0.0);
    set!(r, mTickStartTime, time() as i32);
    set!(r, mPreviousTickStartTime, time() as i32);
    set!(r, mAreaEffectsClock, 0.0);
    set!(r, mTickTimeMs, 0);
    set!(r, mShiftModeClock, 0.0);
    set!(r, mTicksToProcess, 0);
    set!(r, mTickGapSum, 0);
    set!(r, mTickGapCount, 0);
    set!(r, mTickWorkSum, 0);
    set!(r, mTickWorkCount, 0);
    set!(r, mAveragePhysicsUpdateTime, 0);
    set!(r, mAverageTimeBetweenPhysicsTicks, 0);
    set!(r, mLD4, 0);
    set!(r, mTimeOfDayRuns, false);
    set!(r, mGameStarted, false);
    set!(r, mBE2, false);
    set!(r, mCivTimerRuns, true);
    set!(r, mCivTimerFirstWarning, false);
    set!(r, mCivTimerSecondWarning, false);
    set!(r, mGameOver, false);
    set!(r, mBE7, false);
    set!(r, mResourceTimerPending, true);
    clear_server_messages(p);
    h(O::SaveLockEnter, p, &[]);
    let mut i = 0;
    while i < h(O::LoadSaveCount, p, &[]) {
        crate::lle::nemsg::release(hp(O::LoadSaveAt, p, &[i]));
        i += 1;
    }
    h(O::LoadSaveClear, p, &[]);
    h(O::SaveLockLeave, p, &[]);
    h(O::SetInputMessages, p, &[0]);
    set_speed(p, crate::gamecpp::records::physics_rts(p).mSpeed);
}

/// `ClearServerMessages`: every queued server message dropped (under the queue's lock).
fn clear_server_messages(p: P) {
    h(O::ServerLockEnter, p, &[]);
    while crate::rts::physics::server_queue_len(p) > 0 {
        let message = crate::rts::physics::server_queue_front(p);
        crate::rts::physics::server_queue_pop_front(p);
        crate::lle::nemsg::release(message);
    }
    h(O::ServerLockLeave, p, &[]);
}

/// `AutoSave`: with autosaves on, names the file "AutoSave <date - time>", records it in the preferences and sends
/// every player the save request.
fn auto_save(_p: P) {
    if settings().mNumberOfAutoSaves > 0 {
        let t = time_of_day();
        let mut ext = [0u8; 64];
        {
            // `gSavedGameExtension` into the buffer (as the C++'s snprintf: at most 63 bytes)
            let g = std::ptr::addr_of!(crate::gamecpp::global_objects::gSavedGameExtension)
                .cast::<ee_base::ustring::EeUStringObj>();
            // SAFETY: the constructed UString global
            let e = unsafe { (*g).bytes() };
            let n = e.len().min(ext.len() - 1);
            ext[..n].copy_from_slice(&e[..n]);
        }
        let ext_len = ext.iter().position(|&c| c == 0).unwrap_or(ext.len());
        let name = format!(
            "{} {:4}.{:02}.{:02} - {:02}h.{:02}m.{:02}s{}",
            "AutoSave",
            t.mYear as i32,
            (t.mMonth as i32).wrapping_add(1),
            t.mDay as i32,
            t.mHour as i32,
            t.mMinute as i32,
            t.mSecond as i32,
            String::from_utf8_lossy(&ext[..ext_len])
        );
        let name = cstr(&name);
        h(O::SetLastAutoSave, 0, &[sa(&name)]);
        crate::gamecpp::preferences::save_g_prefs();
        send_auto_save(&name);
    }
}

/// `FlushWorld`: the queued placements, every player's pending units, the born units' deactivations, the queued unit
/// swaps, then every player's killed units removed.
fn flush_world(p: P) {
    let players = num_players();
    h0(O::CheckUnitList);
    crate::gamecpp::world::rts_flush_queued(world());
    for i in 0..players {
        let player = player_at(i);
        if player != 0 {
            // `AddPendingUnits(false, true)`
            // SAFETY: the live player's group lists
            let groups = unsafe { &mut *objects(player).mGroupLists.as_ptr() };
            sys::ee_rts_eeplayer_add_pending_units(player as *mut c_void, groups, false, true);
        }
    }
    crate::gamecpp::world::ee_gamecpp_world_queue_born();
    process_unit_swaps(p);
    for i in 0..players {
        let player = player_at(i);
        if player != 0 {
            crate::gamecpp::world::rts_remove_killed(player);
        }
    }
}

/// `EndGame`: every non-observer player but player 0 wins or loses, a won campaign scenario is recorded, the in-game
/// options button blinks, the teams are cleared and a server pauses the game.
fn end_game(p: P, victory: bool) {
    crate::gamecpp::globals::set!(gB529065, true);
    for i in 1..num_players() {
        let player = player_at(i);
        if !player_observer(player) {
            crate::gamecpp::world::ee_gamecpp_world_remove_player(world() as *mut c_void, victory, i as u32);
            set_game_result(player_at(i), if victory { 1 } else { 2 });
        }
    }
    if campaign_name_length() > 0 && options().mCampaignChecksum > 0 && player_game_result(current_player()) == 1 {
        campaign_win();
    }
    if player_game_result(current_player()) != 0 {
        sys::ee_screens_cb_set_blinking(false);
        if h0(O::IsMainGameForm) != 0 {
            h0(O::OptionsButtonBlink);
        }
    }
    ee_sim::app::teams_ffi::ee_app_teams_clear();
    if crate::gamecpp::net::global().is_server() {
        h0(O::PauseGame);
    }
    set!(rec(p), mGameOver, true);
}

/// One line of the out-of-synch dump.
fn put(file: P, line: &str) {
    let text = cstr(line);
    gc::crt_fputs(file, text.as_ptr().cast::<std::ffi::c_char>());
}

/// `GetOutOfSynchChecksum`'s dump to "OOS <date>.log".
fn dump_out_of_synch(p: P, flags: u32) {
    let t = time_of_day();
    let name = format!(
        "OOS {:4}.{:02}.{:02} - {:02}h.{:02}m.{:02}s.log",
        t.mYear as i32,
        (t.mMonth as i32).wrapping_add(1),
        t.mDay as i32,
        t.mHour as i32,
        t.mMinute as i32,
        t.mSecond as i32
    );
    let name = cstr(&name);
    // SAFETY: a NUL-terminated name
    let file = unsafe { sys::PlatFOpen(name.as_ptr().cast(), c"w".as_ptr()) } as P;
    crate::gamecpp::gameops_direct::verify(0, &[(file != 0) as i64, 544], &[]);
    for i in 0..num_players() {
        let player = player_at(i);
        put(file, "\n");
        put(
            file,
            &format!(
                "OUT OF SYNCH DUMP:  **************  Player Number: {}  *************\n",
                player_id(player) as i32
            ),
        );
        let group = active_group(player);
        if group != 0 {
            put(file, "\n");
            let count = group_len(group);
            put(
                file,
                &format!("OUT OF SYNCH DUMP:  **************  Selected Group Count: {}  *************\n", count as i32),
            );
            for j in 0..count {
                let id = unit_id(group_unit(group, j as i32)) as u32;
                put(file, &format!("OUT OF SYNCH DUMP: Unit #{} has an id of {}({:08x})\n", j as i32, id as i32, id));
            }
        }
        put(file, "\n");
        let running = ee_sim::units::group_obj::ee_units_player_groups_len(
            // SAFETY: the live player's group lists
            unsafe { &*objects(player).mGroupLists.as_ptr() },
            RUNNING_GROUPS,
        );
        put(
            file,
            &format!("OUT OF SYNCH DUMP:  **************  Active Group Count: {}  *************\n", running as i32),
        );
        for j in 0..running {
            // SAFETY: as above
            let group = unsafe {
                ee_sim::units::group_obj::ee_units_player_groups_at(
                    &*objects(player).mGroupLists.as_ptr(),
                    RUNNING_GROUPS,
                    j as u32,
                )
            } as P;
            put(file, "\n");
            let count = group_len(group);
            put(
                file,
                &format!("OUT OF SYNCH DUMP:  Active Group #{} has a unit count of {}\n", j as i32, count as i32),
            );
            for m in 0..count {
                let id = unit_id(group_unit(group, m as i32)) as u32;
                put(file, &format!("OUT OF SYNCH DUMP: Unit #{} has an id of {}({:08x})\n", m as i32, id as i32, id));
            }
        }
        for k in 0..4 {
            // SAFETY: the player's live air traffic control, the open dump file
            ee_sim::units::atc::ee_units_atc_dump(objects(player).mAirTraffic[k].as_ptr(), file as *mut c_void);
        }
    }
    // SAFETY: the live path manager's Rust object, the open dump file
    unsafe { ee_sim::astar::pm::dump_file(ee_sim::astar::pm::PathDump::OutOfSynch, file as *mut c_void) };
    if flags & 4 != 0 {
        crate::gamecpp::map::ee_gamecpp_map_dump(
            crate::gamecpp::records::g_rts().mMap as *mut c_void,
            file as *mut c_void,
        );
    }
    if flags & 0x10 != 0 {
        crate::gamecpp::calamity_objects::ee_gamecpp_calamity_dump_all(
            crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void,
            file as *mut c_void,
        );
        // the world's contagion manager, the open dump file
        crate::gamecpp::calamity_objects::contagion_rust()
            .dump(&mut ee_sim::tech::contagion_store_ffi::CppWorld, file as u64);
    }
    let mut unit = crate::gamecpp::records::world_units_first();
    while unit != 0 {
        unit_call(
            ee_sim::units::unit_calls::EE_UNITS_VC_OUT_OF_SYNCH_DUMP,
            unit,
            file as i64,
            flags as i64 as u32 as i64,
        );
        unit = hp(O::UnitNext, unit, &[]);
    }
    let r = rec(p);
    put(file, &format!("OUT OF SYNCH DUMP: ******* Dumped on PT {} *******\n", get!(r, mNumTicksDone) as i32));
    put(file, &format!("OUT OF SYNCH DUMP: ******* Current PT {} *******\n", get!(r, mCurrentTick) as i32));
    put(
        file,
        &format!("OUT OF SYNCH DUMP: ******* Continent Manager Checksum: {} *******\n", continent_checksum() as i32),
    );
    put(file, &format!("OUT OF SYNCH DUMP: ******* Overall Checksum: {} *******\n", 0));
    put(
        file,
        &format!(
            "OUT OF SYNCH DUMP: ******* this->mRandomNumberGenerator.GetSeed(): {} *******\n",
            random_seed(p) as i32
        ),
    );
    put(
        file,
        &format!(
            "OUT OF SYNCH DUMP: ******* Number of user-input messages processed: {} *******\n",
            h(O::InputMessages, p, &[]) as i32
        ),
    );
    put(
        file,
        &format!(
            "OUT OF SYNCH DUMP: ******* Number of Messages in Server Queue: {} *******\n",
            crate::rts::physics::server_queue_len(p)
        ),
    );
    put(
        file,
        &format!(
            "OUT OF SYNCH DUMP: ******* Number of CT Physics Ticks To Process: {} *******\n",
            get!(r, mTicksToProcess) as i32
        ),
    );
    extern "C" {
        fn fclose(file: *mut c_void) -> i32;
    }
    // SAFETY: the C runtime's file PlatFOpen opened above (FileOpen's FILE*: not an FSFile)
    unsafe { fclose(file as *mut c_void) };
}

/// `GetOutOfSynchChecksum`: the world's out-of-synch checksum (`flags` picks the parts: map, calamities, air traffic,
/// continents, selections); `dump` also writes everything to "OOS <date>.log". The units' flags 1 and 2 are the unit
/// store's sums (R5b.4); the sums wrap and commute as the C++'s `unsigned long`.
fn out_of_synch_checksum(p: P, dump: bool, flags: u32) -> u32 {
    if dump {
        dump_out_of_synch(p, flags);
    }
    let mut sum: u32 = 0;
    let add = |sum: &mut u32, v: i64| *sum = sum.wrapping_add(v as u32);
    if flags & 1 != 0 {
        add(&mut sum, ee_sim::units::ffi::ee_units_store_checksum_flag1() as i64);
    }
    if flags & 2 != 0 {
        add(&mut sum, ee_sim::units::ffi::ee_units_store_checksum_flag2() as i64);
    }
    let unit_flags = flags & !3;
    if unit_flags & (0x20 | 8) != 0 {
        let mut unit = crate::gamecpp::records::world_units_first();
        while unit != 0 {
            add(
                &mut sum,
                unit_call(ee_sim::units::unit_calls::EE_UNITS_VC_GET_CHECKSUM, unit, unit_flags as i64 as u32 as i64, 0)
                    as i32 as i64,
            );
            unit = hp(O::UnitNext, unit, &[]);
        }
    }
    for i in 0..num_players() {
        let player = player_at(i);
        if flags & 0x200 != 0 {
            let group = active_group(player);
            if group != 0 {
                let count = group_len(group);
                for j in 0..count {
                    let id = unit_id(group_unit(group, j as i32)) as u32;
                    let player_id = player_id(player) as u32;
                    sum = sum.wrapping_add(id.wrapping_mul(player_id));
                }
            }
        }
        if flags & 0x40 == 0 {
            continue;
        }
        for k in 0..4 {
            // SAFETY: the player's live air traffic control
            let atc = { ee_sim::units::atc::ee_units_atc_checksum(objects(player).mAirTraffic[k].as_ptr()) };
            add(&mut sum, atc as i64);
        }
    }
    let r = rec(p);
    let tick_sum =
        (get!(r, mCurrentTick) as u32)
            .wrapping_add(random_seed(p) as u32)
            .wrapping_add(h(O::InputMessages, p, &[]) as u32);
    sum = sum.wrapping_add(tick_sum);
    add(&mut sum, ee_sim::ai::next_game::trace::ee_ai_out_of_synch_checksum() as i64);
    if flags & 4 != 0 {
        let map = crate::gamecpp::records::world_rts(world()).mMap as usize;
        add(&mut sum, crate::gamecpp::map::ee_gamecpp_map_checksum(map as *mut c_void) as i64);
    }
    if flags & 0x100 != 0 {
        add(&mut sum, continent_checksum() as i64);
    }
    if flags & 0x10 != 0 {
        add(
            &mut sum,
            crate::gamecpp::calamity_objects::ee_gamecpp_calamity_checksum_all(
                crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void,
            ) as i64,
        );
    }
    h(O::SetLastChecksum, p, &[sum as i64]);
    sum
}

/// `GetTimeString`: the game speed and the elapsed game time ("<speed> hh:mm:ss"; three digits of hours past 99).
fn time_string(p: P) -> String {
    let time = get!(rec(p), mGameClock);
    let hours: u32 = if time >= 3600000.0 { ee_base::math::um::floor_unsigned(time * 2.7777778e-07) as u32 } else { 0 };
    let mut minutes: u32 = 0;
    if time >= 60000.0 {
        minutes = ((time as u32).wrapping_sub(hours.wrapping_mul(3600000))) / 60000;
    }
    let seconds =
        ((time as u32).wrapping_sub(hours.wrapping_mul(3600000)).wrapping_sub(minutes.wrapping_mul(60000))) / 1000;
    let speed = view(|w| w.game_speed());
    if hours < 100 {
        format!("{:03.2} {:02}:{:02}:{:02}", speed, hours as i32, minutes as i32, seconds as i32)
    } else {
        format!("{:03.2} {:03}:{:02}:{:02}", speed, hours as i32, minutes as i32, seconds as i32)
    }
}

/// `GetUnitSwapKind`: the unit's role in the queued unit swaps (the earliest wins): old 1, new 3; another owner 2 /
/// 4; citizen to non-citizen 5 / 7, non-citizen to citizen 6 / 8; 0 when it is not swapped.
fn unit_swap_kind(p: P, unit: P) -> i32 {
    let mut result = 0;
    let mut i = h(O::SwapCount, p, &[]) - 1;
    while i >= 0 {
        let old = hp(O::SwapOld, p, &[i]);
        let new = hp(O::SwapNew, p, &[i]);
        let is_old = old == unit;
        if is_old || new == unit {
            if (unit_player(old) as i64) == (unit_player(new) as i64) {
                result = if is_old { 1 } else { 3 };
                if unit_is_citizen(old) {
                    if !unit_is_citizen(new) {
                        result = if is_old { 5 } else { 7 };
                    }
                } else if unit_is_citizen(new) {
                    result = if is_old { 6 } else { 8 };
                }
            } else {
                result = if is_old { 2 } else { 4 };
            }
        }
        i -= 1;
    }
    result
}

/// `HandleMessage`: start (the tick clock restarts), the time of day's toggle and reset, the scenario dialog, re-init,
/// autosave, a load/save request (queued with no lock), 0x50c; the rest to the base.
fn handle_message(p: P, message: u32, parameter1: usize) {
    let r = rec(p);
    match message {
        0x404 => {
            let now = time() as i32;
            set!(r, mTickStartTime, now);
            set!(r, mPreviousTickStartTime, now);
            rts_handle_message(p, 0x404);
        }
        0x502 => set!(r, mTimeOfDayRuns, !get!(r, mTimeOfDayRuns)),
        0x503 => {
            set!(r, mTimeOfDayRuns, false);
            gc::h(gc::O::WorldWriteLock, 0, &[]);
            crate::gamecpp::world::ee_gamecpp_world_set_time_of_day(world() as *mut c_void, 0.35);
            gc::h(gc::O::WorldWriteUnlock, 0, &[]);
        }
        0x508 => {
            if h0(O::ScenarioCanShowDialog) != 0 {
                scenario_manager_op(ee_sim::scenario::entry::EE_SCENARIO_MN_SHOW_DIALOG);
            }
        }
        0x509 => init(p),
        0x50a => auto_save(p),
        0x50b => {
            h(O::LoadSavePush, p, &[parameter1 as i64]);
        }
        0x50c => {
            set!(r, mLD4, parameter1 as isize as i32);
            set!(r, mBE7, true);
        }
        _ => {
            rts_handle_message(p, message);
        }
    }
}

/// `Idle`: with the free camera on, drains the input queue and flushes the world under the world's lock.
fn idle(p: P) {
    if !crate::gamecpp::globals::get!(gFreeCamera) {
        return;
    }
    gc::h(gc::O::WorldWriteLock, 0, &[]);
    drain_input(p);
    flush_world(p);
    gc::h(gc::O::WorldWriteUnlock, 0, &[]);
}

/// `UpdateUnits`: the collision period set (the active units spread over `gCollisionDetectionUnit` ticks, at least
/// 1), every player updated, then each stepped unit stepped (last first); the stepped units' count.
fn update_units() -> u32 {
    let players = num_players() as u32;
    let detection_unit = crate::gamecpp::globals::get!(gCollisionDetectionUnit) as u32;
    crate::sim_world::with_world_mut(|world| world.note_tick());
    let count = ee_sim::units::tick::run_ordered_units(
        &mut |value| crate::gamecpp::globals::set!(gCollisionPeriod, value as u32),
        &mut |index| {
            let player = player_at(i64::from(index));
            if player != 0 {
                let physics = crate::gamecpp::globals::get!(gPhysics) as P;
                let time = if physics != 0 { get!(rec(physics), mGameTime) as u32 } else { 0 };
                crate::gamecpp::player_hosts::player_update(player, time);
            }
        },
        &mut |_index, id| {
            let unit = crate::rts::units::ee_rts_unit_resolve(id) as gc::P; // the stepped list's unit
            crate::gamecpp::globals::set!(gPhysicsSteppingUnit, unit as *mut c_void); // TEST ONLY: named by EE-SIM's random-draw trace
            unit_step(unit);
            ee_sim::units::notes::ee_units_note_update_commit(id); // TEST ONLY (USST kind 12)
        },
        players,
        detection_unit,
    );
    crate::gamecpp::globals::set!(gPhysicsSteppingUnit, std::ptr::null_mut());
    // TEST ONLY: the step leaves' records (USTM, USST; ee_sim units/notes.rs)
    let physics = crate::gamecpp::globals::get!(gPhysics) as P;
    ee_sim::units::notes::ee_units_note_step_commit(if physics != 0 {
        get!(rec(physics), mNumTicksDone) as u32
    } else {
        0
    });
    count
}

/// `Tick`: one physics tick (the game clock, the civilization and resource timers, the weather, the paths, the area
/// effects, the units, the effects, the calamities, the AI, the scenario and the game over), then the timing averages
/// and, on a server, the autosave clock.
/// `gWorld.mScenarioManager`'s record (`EeScenarioManagerFields`: its cast, entry.rs).
fn scenario<'a>() -> &'a mut ee_sim::scenario::manager::EeScenarioManagerFields {
    use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER_FIELDS};
    let m = crate::gamecpp::records::g_fields().mScenarioManager as u64;
    // SAFETY: the world's live scenario manager's record, used before the next C++ call
    unsafe { &mut *(element_record(EE_SCENARIO_EN_MANAGER_FIELDS, m) as usize as *mut _) }
}

fn tick(p: P) {
    if ee_sim::app::capture::ee_app_capture_active() {
        // TEST ONLY: the unit store equals the objects; the world views' check
        unit_store_check(0);
        let ticks = get!(rec(p), mNumTicksDone) as u32;
        // SAFETY: the live world, on the physics thread
        ee_sim::world::check::ee_world_view_check(world() as u64, ticks);
    }
    if LOADED_SEED_PENDING.swap(false, Ordering::Relaxed) {
        // a loaded game goes on from the saved seed
        set_random_seed(p as *mut c_void, LOADED_SEED.load(Ordering::Relaxed) as u32);
    }
    run_after_load();
    report_statistics(p);
    let r = rec(p);
    if get!(r, mTicksToProcess) == 0 {
        drain_input(p);
        serve_load_save_requests(p);
    }
    if get!(r, mTicksToProcess) != 0
        || gc::net::global().get(EeNetCommsField::IsGamePaused) != 0
        || get!(r, mGameOver)
        || crate::gamecpp::camera_io::unit(0) == 0
    {
        crate::gamecpp::camera_io::update(crate::gamecpp::records::physics_rts(p).mSpeed);
    }
    if !(get!(r, mTicksToProcess) > 0) {
        return;
    }
    set!(r, mGameClock, get!(r, mTickTime) + get!(r, mGameClock));
    set!(r, mGameTime, get!(r, mGameClock) as i32);
    set!(r, mTickRandom, lrintf(random(p)) as i32);
    set!(r, mPreviousTickStartTime, get!(r, mTickStartTime));
    set!(r, mTickStartTime, time() as i32);
    set!(r, mTicksToProcess, get!(r, mTicksToProcess).wrapping_sub(1));
    if get!(r, mGameOver) {
        return;
    }
    crate::gamecpp::world::ee_gamecpp_world_update_active();
    if get!(r, mCivTimerRuns) {
        update_civ_timer(p);
    }
    if get!(r, mResourceTimerPending) {
        let resource_time =
            (ee_data::tables::ee_data_world_entry(WORLD_JIT_DELAY as u32).mLongValue as u32 as i32).wrapping_mul(1000);
        if resource_time as f32 <= get!(r, mGameClock) {
            set!(r, mResourceTimerPending, false);
            if options().mResources == 4 && sys::ee_screens_civm_has_power(current_player(), JIT_POWER) {
                chat(IDS_JUST_IN_TIME_MANUFANUFACTURING_IS_NOW);
            }
        }
    }
    update_weather(p);
    // `gPathManager.Update()`
    ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::Update);
    update_area_effects_clock(p);
    check_shift_mode(p);
    update_units();
    // SAFETY: the world's live effect manager (its Rust object the first member)
    ee_render::gfx::ffi_manager::ee_gfx_manager_update(unsafe {
        *(crate::gamecpp::records::g_fields().mEffectManager
            as *const *mut ee_render::gfx::ffi_manager::EeGfxEffectManager)
    });
    crate::gamecpp::calamity_objects::ee_gamecpp_calamity_update_all(
        crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void,
        get!(r, mTickTime),
    );
    // SAFETY: on the physics thread, under the world (the AI's one computer player per interval)
    ee_sim::ai::next_game::schedule::ee_ai_update();
    let mut result = 0;
    if (view(|w| w.in_cinematic()) as i64) == 0 {
        result = scenario().mGameResult as i64;
    }
    scenario_manager_op(ee_sim::scenario::entry::EE_SCENARIO_MN_UPDATE);
    let mut new_result = if (view(|w| w.in_cinematic()) as i64) != 0 { 0 } else { scenario().mGameResult as i64 };
    if new_result == 0 {
        if (view(|w| w.in_cinematic()) as i64) == 0 {
            new_result = ee_sim::units::game_over_host::ee_units_check_game_over(world() as u64) as i32 as i64;
            if new_result != 0 {
                scenario().mGameResult = new_result as i32;
                end_game(p, new_result == 1);
            }
        }
    } else if result == 0 {
        end_game(p, new_result == 1);
    }
    flush_world(p);
    let start = get!(r, mTickStartTime) as u32;
    set!(r, mTickWorkSum, get!(r, mTickWorkSum).wrapping_add((time() as u32).wrapping_sub(start)));
    set!(r, mTickWorkCount, get!(r, mTickWorkCount).wrapping_add(1));
    if get!(r, mTickWorkSum) >= 1000 {
        set!(r, mAveragePhysicsUpdateTime, (get!(r, mTickWorkSum) / get!(r, mTickWorkCount)) as i32);
        set!(r, mTickWorkSum, 0);
        set!(r, mTickWorkCount, 0);
    }
    set!(r, mTickGapSum, get!(r, mTickGapSum).wrapping_add(start.wrapping_sub(get!(r, mPreviousTickStartTime) as u32)));
    set!(r, mTickGapCount, get!(r, mTickGapCount).wrapping_add(1));
    if get!(r, mTickGapSum) >= 1000 {
        set!(r, mAverageTimeBetweenPhysicsTicks, (get!(r, mTickGapSum) / get!(r, mTickGapCount)) as i32);
        set!(r, mTickGapSum, 0);
        set!(r, mTickGapCount, 0);
    }
    set!(r, mNumTicksDone, get!(r, mNumTicksDone).wrapping_add(1));
    if get!(r, mGameStarted) {
        set!(r, mGameStarted, false);
        if (campaign_name_length() > 0 && options().mCampaignChecksum > 0) || options().mIsScenarioGame {
            if h(O::PlayerAvailablePoints, current_player(), &[]) as u32 > 0 {
                sys::ee_screens_cb_set_blinking(true);
            }
        }
    }
    if !crate::gamecpp::net::global().is_server() || !(settings().mAutoSaveInMilliseconds > 0) {
        return;
    }
    set!(
        r,
        mAutoSaveClock,
        get!(r, mAutoSaveClock).wrapping_add((crate::gamecpp::records::physics_rts(p).mTimerInterval as i64) as i32)
    );
    if !(get!(r, mAutoSaveClock) as u32 > settings().mAutoSaveInMilliseconds)
        || (view(|w| w.in_cinematic()) as i64) != 0
        || scenario().mIsShowingDialog
    {
        return;
    }
    set!(r, mAutoSaveClock, 0);
    h(O::ThreadPost, p, &[0x50a]);
    gc::net::global().current_ct();
    gc::net::global().current_ct();
}

/// `EEPhysicsLog`: the game log's human orders and selections (TEST ONLY; ee_sim units order_log.rs).
fn physics_log(message: P, time: i32, select: u8) {
    let player = if crate::game_log::ee_game_log_on() {
        let slot = crate::lle::nemsg::originating_slot(message);
        crate::gamecpp::world::ee_gamecpp_world_player_by_slot(world() as *mut c_void, slot) as P
    } else {
        0
    };
    let record = if player != 0 && crate::lle::nemsg::is_game(message) { message } else { 0 };
    if player != 0 {
        let bytes = if record != 0 { crate::gamecpp::mrecord::record(record) } else { core::ptr::null_mut() };
        let (group, kind) = (active_group(player) as i64, i64::from(crate::lle::nemsg::message_type(message)));
        let slice = if bytes.is_null() {
            &[]
        } else {
            // SAFETY: the message's record holds `EE_NETMSG_RECORD_BYTES` readable bytes
            unsafe { std::slice::from_raw_parts(bytes, ee_sim::netmsg::records::EE_NETMSG_RECORD_BYTES) }
        };
        ee_sim::units::order_log::ee_units_order_log(
            player as u64,
            group as u64,
            kind as u8,
            slice,
            time as u32,
            select,
        );
    }
}

/// `DrainInput`: runs the queued physics tick messages (one while the timer runs): the world checksummed or dumped
/// when asked, the owed ticks and the speed taken, the tick's player inputs executed; a stray message at the head is
/// dropped.
fn drain_input(p: P) {
    h(O::ServerLockEnter, p, &[]);
    while crate::rts::physics::server_queue_len(p) > 0 {
        if get!(rec(p), mTicksToProcess) != 0 && (crate::gamecpp::records::physics_rts(p).mTimerRunning as i64) != 0 {
            break;
        }
        let message = crate::rts::physics::server_queue_front(p);
        if i64::from(crate::lle::nemsg::message_type(message)) != MESSAGE_PHYSICS_TICK {
            crate::rts::physics::server_queue_pop_front(p);
            crate::lle::nemsg::release(message);
            continue;
        }
        crate::rts::physics::server_queue_pop_front(p);
        if ne_get(message, 2, 1) != 0
            && (crate::gamecpp::net::global().is_server() || (gc::net::global().is_client() && !client_has_left()))
        {
            let dump = ne_get(message, 3, 1) != 0;
            let checksum = out_of_synch_checksum(p, dump, 1);
            if !dump {
                let tick =
                    i64::from(crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed));
                // new NEMRecord(kNetMessageWorldDatabaseChecksumResponse, {tick, checksum})
                let values = [tick as u32, checksum as u32];
                let response = crate::lle::nemsg::make_fixed(
                    ee_net::msgid::NEMessageID::kNetMessageWorldDatabaseChecksumResponse as u8,
                    values.as_ptr(),
                    values.len(),
                );
                crate::lle::nemsg::set_originating_slot(response, player_slot(current_player()) as u8);
                if gc::net::global().is_client() {
                    h(O::ProcessLocalInput, response, &[SLOT_NONE]);
                } else {
                    // SERVER->LogChecksumResponse(response): its tick, its checksum, its slot
                    ee_net::net::ffi_server::ee_net_sv_log_checksum_response(
                        gc::net::global().server,
                        tick as u32,
                        checksum as u32,
                        player_slot(current_player()) as u8,
                    );
                    crate::lle::nemsg::release(response);
                }
            }
        }
        gc::net::global().increment_cts();
        let r = rec(p);
        let net = gc::net::global();
        net.set(EeNetCommsField::AveragePhysicsUpdateTime, get!(r, mAveragePhysicsUpdateTime) as u32 as u32);
        net.set(
            EeNetCommsField::AverageTimeBetweenPhysicsTicks,
            get!(r, mAverageTimeBetweenPhysicsTicks) as u32 as u32,
        );
        let ticks = ne_get(message, 1, 1) as u32;
        set!(r, mCurrentTick, get!(r, mCurrentTick).wrapping_add(ticks));
        set!(r, mTicksToProcess, ne_get(message, 1, 1) as u32);
        set_speed(p, 1.0f32 / ne_get(message, 4, 1) as u8 as f32);
        let mut count = ne_get(message, 0, 4) as u32;
        crate::lle::nemsg::release(message);
        while count > 0 {
            let input = crate::rts::physics::server_queue_front(p);
            crate::rts::physics::server_queue_pop_front(p);
            if i64::from(crate::lle::nemsg::for_specific_slot(input)) == SLOT_NONE {
                h(O::SetInputMessages, p, &[(h(O::InputMessages, p, &[]) as i32).wrapping_add(1) as i64]);
            }
            // TEST ONLY: the simulation capture's NMEX record; the unit store before the message; the UI fixture
            crate::gamecpp::msg_capture::ee_gamecpp_msgcap_executed(input as *mut c_void);
            if ee_sim::app::capture::ee_app_capture_active() {
                unit_store_check(u64::from(crate::lle::nemsg::message_type(input)));
            }
            if crate::gamecpp::globals::have!(gEEMessageExecutedTestHook) {
                h(O::TestHookCall, input, &[0]);
            }
            let ty = i64::from(crate::lle::nemsg::message_type(input));
            let game_time = get!(rec(p), mGameTime);
            if ty == MESSAGE_REMOVE_PLAYER {
                // ExecuteRemovePlayer with the record's player, booted (3), out of synch (1) and exiting (2)
                crate::gamecpp::session_objs::remove_player(
                    ne_get(input, 0, 1) as u8,
                    ne_get(input, 3, 1) != 0,
                    ne_get(input, 1, 1) != 0,
                    ne_get(input, 2, 1) != 0,
                );
            } else if SELECTION_MESSAGES.contains(&ty) {
                // EEGameMessageCast(input)->ExecuteSelectionMessage()
                crate::gamecpp::mrecord::execute(input, 1);
                physics_log(input, game_time, 1);
            } else {
                physics_log(input, game_time, 0);
                if crate::lle::nemsg::is_game(input) {
                    crate::gamecpp::mrecord::execute(input, 2); // ExecuteMessage
                } else {
                    crate::lle::nemsg::execute(input);
                }
            }
            if crate::gamecpp::globals::have!(gEEMessageExecutedTestHook) {
                h(O::TestHookCall, input, &[1]);
            }
            crate::lle::nemsg::release(input);
            count -= 1;
        }
    }
    h(O::ServerLockLeave, p, &[]);
}

/// The two statistics the current player last reported, and the report clock (`ReportStatistics`' statics).
struct Report {
    last: Option<u32>,
    period: u32,
    first: u32,
    second: u32,
}

static REPORT: Mutex<Report> = Mutex::new(Report { last: None, period: 0, first: 0, second: 0 });

/// `ReportStatistics`: every 2.5 .. 5 s (a random period drawn once), the current player's two statistics to the
/// others when they changed.
fn report_statistics(_p: P) {
    let (first, second) = {
        let mut report = REPORT.lock().unwrap_or_else(|e| e.into_inner());
        let last = match report.last {
            Some(last) => last,
            None => {
                let now = time();
                report.last = Some(now);
                // the first call also draws the period
                // SAFETY: the C runtime's generator
                let draw = unsafe {
                    sys::srand(time() as std::ffi::c_uint);
                    sys::rand()
                };
                report.period = (draw as u32 % 2500).wrapping_add(2500);
                now
            }
        };
        let now = time();
        if !(now.wrapping_sub(last) > report.period) {
            return;
        }
        report.last = Some(now);
        let player = current_player();
        let first = h(O::PlayerSavedGroupLast, player, &[0x14]) as u32;
        let second = h(O::PlayerSavedGroupLast, player, &[0x15]) as u32;
        if first == report.first && second == report.second {
            return;
        }
        report.first = first;
        report.second = second;
        (first, second)
    };
    let message = int_record(
        ee_sim::message_ids::EEMessageID::kMessageReportStatistics,
        &[first as u32 as i64, second as u32 as i64],
    );
    h(O::ProcessLocalInput, message, &[SLOT_NONE]);
}

/// `QueueMessage`: a load/save request queued under the save-game lock, referenced.
fn queue_message(p: P, message: P) {
    h(O::SaveLockEnter, p, &[]);
    h(O::LoadSavePush, p, &[message as i64]);
    crate::lle::nemsg::reference(message as usize);
    h(O::SaveLockLeave, p, &[]);
}

/// `SwapUnit`: the camera follows the new unit (or drops the old one); the contagions, the scenario and the effects
/// switch to it.
fn swap_unit(old: P, new: P) {
    let unit_a = crate::gamecpp::camera_io::unit(0);
    if crate::gamecpp::camera_io::unit(1) == old && unit_a == old {
        crate::gamecpp::camera_io::follow_swapped(new);
    } else {
        if unit_a == old {
            crate::gamecpp::camera_io::clear_unit_a();
        }
        if crate::gamecpp::camera_io::unit(1) == old {
            crate::gamecpp::camera_io::clear_unit_b();
        }
    }
    crate::gamecpp::calamity_objects::contagion_rust().swap_unit(
        &mut ee_sim::tech::contagion_store_ffi::CppWorld,
        old as u64,
        new as u64,
    );
    scenario_manager_round(
        ee_sim::scenario::entry::EE_SCENARIO_MN_REPLACE_UNIT,
        unit_id(old) as i32,
        unit_id(new) as i32,
    );
    // SAFETY: the world's live effect manager (its Rust object the first member)
    ee_render::gfx::ffi_manager::ee_gfx_manager_replace_unit(
        unsafe {
            *(crate::gamecpp::records::g_fields().mEffectManager
                as *const *mut ee_render::gfx::ffi_manager::EeGfxEffectManager)
        },
        old as u64,
        new as u64,
    );
}

/// `ProcessUnitSwaps`: every player but player 0 told, each pair swapped and both units released, the queue cleared.
fn process_unit_swaps(p: P) {
    if h(O::SwapCount, p, &[]) <= 0 {
        return;
    }
    for i in 1..num_players() {
        h(O::PlayerUnitsSwapped, player_at(i), &[p as i64]);
    }
    let mut k = 0;
    while k < h(O::SwapCount, p, &[]) {
        let old = hp(O::SwapOld, p, &[k]);
        let new = hp(O::SwapNew, p, &[k]);
        swap_unit(old, new);
        // SAFETY: the swap's live units
        {
            ee_sim::units::cu_fwd_view::unit_dereference(old as u64);
            ee_sim::units::cu_fwd_view::unit_dereference(new as u64);
        }
        k += 1;
    }
    h(O::SwapClear, p, &[]);
}

/// `UpdateTiming`: the ticks per game second and the tick's length (s and ms) from the tick rate and the game speed.
fn update_timing(p: P) {
    let r = rec(p);
    set!(
        r,
        mTicksPerGameSecond,
        (crate::gamecpp::records::physics_rts(p).mTicksPerSecond as i64) as u32 as f32 / view(|w| w.game_speed())
    );
    set!(r, mTickSeconds, 1.0f32 / get!(r, mTicksPerGameSecond));
    set!(r, mTickTime, get!(r, mTickSeconds) * 1000.0f32);
    set!(r, mTickTimeMs, lrintf(get!(r, mTickTime)) as i32);
}

/// `QueueUnitSwap`: `old` replaced by `new` at the next flush, both referenced.
fn queue_unit_swap(p: P, old: P, new: P) {
    // SAFETY: the swap's live units
    {
        ee_sim::units::cu_fwd_view::unit_reference(old as u64);
        ee_sim::units::cu_fwd_view::unit_reference(new as u64);
    }
    h(O::SwapPush, p, &[old as i64, new as i64]);
}

/// `UpdateAreaEffectsClock`: the area effects tick once per 2 s of game time.
fn update_area_effects_clock(p: P) {
    let r = rec(p);
    set!(r, mAreaEffectsClock, get!(r, mAreaEffectsClock) + get!(r, mTickTime));
    if get!(r, mAreaEffectsClock) >= AREA_EFFECT_INTERVAL {
        sys::ee_screens_aem_tick(
            std::ptr::addr_of!(crate::gamecpp::global_objects::gAEManager) as usize,
            AREA_EFFECT_INTERVAL,
        );
        set!(r, mAreaEffectsClock, get!(r, mAreaEffectsClock) - AREA_EFFECT_INTERVAL);
    }
}

/// `UpdateCivTimer`: on a server, the warnings at 240 s and 270 s and the expiry at 300 s, and the civilization
/// builder's button blinks for a player with no civilization; elsewhere (or with no civilization to buy) the timer
/// stops.
fn update_civ_timer(p: P) {
    let r = rec(p);
    let current = || current_player();
    if gc::net::present() && gc::net::global().server != 0 {
        if can_buy_civilization() {
            if get!(r, mTickWorkCount) == 0 && !player_civ_chosen(current()) && !player_observer(current()) {
                sys::ee_screens_cb_set_blinking(true);
            }
            let game_time = get!(r, mGameTime) as u32;
            let message = if game_time > CIV_TIMER_LIMIT {
                set!(r, mCivTimerRuns, false);
                int_record(ee_sim::message_ids::EEMessageID::kMessageCivTimerExpired, &[0])
            } else if game_time > CIV_TIMER_SECOND_WARNING && !get!(r, mCivTimerSecondWarning) {
                set!(r, mCivTimerSecondWarning, true);
                int_record(ee_sim::message_ids::EEMessageID::kMessageCivTimerExpired, &[1])
            } else if game_time > CIV_TIMER_FIRST_WARNING && !get!(r, mCivTimerFirstWarning) {
                set!(r, mCivTimerFirstWarning, true);
                int_record(ee_sim::message_ids::EEMessageID::kMessageCivTimerExpired, &[1])
            } else {
                return;
            };
            if message != 0 {
                h(O::ProcessLocalInput, message, &[SLOT_NONE]);
            }
        } else {
            set!(r, mCivTimerRuns, false);
        }
    } else {
        set!(r, mCivTimerRuns, false);
        if can_buy_civilization() && !player_civ_chosen(current()) && !player_observer(current()) {
            sys::ee_screens_cb_set_blinking(true);
        }
    }
}

/// `ServeLoadSaveRequests`: between ticks every queued load/save request runs (under the save-game lock) and one
/// response carries the last result (logged on a server); with ticks owed it waits.
fn serve_load_save_requests(p: P) {
    h(O::SaveLockEnter, p, &[]);
    if h(O::LoadSaveCount, p, &[]) > 0 {
        if get!(rec(p), mTicksToProcess) == 0 {
            let mut result = 0;
            let mut i = 0;
            while i < h(O::LoadSaveCount, p, &[]) {
                result = crate::gamecpp::message::ee_gamecpp_msg_load_or_save(hp(O::LoadSaveAt, p, &[i]) as *mut c_void)
                    as i64;
                crate::lle::nemsg::release(hp(O::LoadSaveAt, p, &[i]));
                h(O::LoadSaveSetNull, p, &[i]);
                i += 1;
            }
            h(O::LoadSaveClear, p, &[]);
            let response = crate::gamecpp::mrecord::new_record(
                ee_sim::message_ids::EEMessageID::kMessageLoadOrSaveGameResponse as u8,
                &[crate::gamecpp::mrecord::EeGamecppMrValue::integer(result as i32 as i64)],
            );
            crate::lle::nemsg::set_originating_slot(response, player_slot(current_player()) as u8);
            if crate::gamecpp::net::global().is_server() {
                h(O::LogResponse, response, &[]);
                crate::lle::nemsg::release(response);
            } else {
                h(O::ProcessLocalInput, response, &[SLOT_SERVER]);
            }
        } else {
            gc::net::global().current_ct();
        }
    }
    h(O::SaveLockLeave, p, &[]);
}

/// `CheckShiftMode`: every 4 s of game time the current player leaves shift mode when the Shift key is up.
fn check_shift_mode(p: P) {
    let r = rec(p);
    set!(r, mShiftModeClock, get!(r, mShiftModeClock) + get!(r, mTickTime));
    if !(get!(r, mShiftModeClock) >= 4000.0) {
        return;
    }
    set!(r, mShiftModeClock, get!(r, mShiftModeClock) - 4000.0);
    if !player_shift_mode(current_player()) {
        return;
    }
    if shift_key_up() {
        let message =
            int_record(ee_sim::message_ids::EEMessageID::kMessageExitShiftMode, &[get!(r, mGameTime) as i32 as i64]);
        h(O::ProcessLocalInput, message, &[SLOT_NONE]);
    }
}

/// `UpdateWeather`: the day/night clock (when it runs) and the wind direction's random walk, then the environment.
fn update_weather(p: P) {
    let r = rec(p);
    if get!(r, mTimeOfDayRuns) {
        let mut t = get!(r, mTickSeconds) * 0.0016666667 + get!(r, mTimeOfDayStep);
        if t >= 0.0 {
            let mut time_of_day = t + crate::gamecpp::records::g_fields().mTimeOfDay;
            if time_of_day >= 1.0 {
                time_of_day = 0.0;
            }
            crate::gamecpp::world::ee_gamecpp_world_set_time_of_day(world() as *mut c_void, time_of_day);
            t = 0.0;
        }
        set!(r, mTimeOfDayStep, t);
    }
    let angle = *wind_yaw();
    let elapsed = get!(r, mTickTime);
    let yaw = ((random(p) * 2.0 - 1.0) * elapsed) * WIND_DRIFT + angle;
    *wind_yaw() = yaw;
    let yaw = *wind_yaw();
    let mut transformation = GeTransformation::IDENTITY;
    transformation.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
    let wind = transformation.apply_vector(GeVector::new(0.0, 0.001, 0.0));
    crate::gamecpp::records::g_fields().mWindDirection = wind;
    // the environment manager's Tick (game core 24: was its C++ forwarder): a step when one is due and it is enabled
    let manager = crate::gamecpp::records::g_fields().mEnvironmentManager as P;
    let time = get!(r, mGameTime) as u32;
    // SAFETY: the world's live environment manager (set for every game)
    let env = unsafe { &*crate::gamecpp::records::env_fields(manager) };
    if env.mNextStep <= time && env.mIsEnabled {
        crate::gamecpp::weather::ee_gamecpp_env_step(manager as *mut c_void, time);
    }
}

// ---- the C++ class's forwards (EEPhysics.cpp)

fn this(p: *mut c_void) -> P {
    p as P
}

pub fn ee_physics_init(p: *mut c_void) {
    init(this(p))
}

pub fn ee_physics_clear_server_messages(p: *mut c_void) {
    clear_server_messages(this(p))
}

pub fn ee_physics_flush_world(p: *mut c_void) {
    flush_world(this(p))
}

/// `RunOwedTicks`: every owed tick, draining the input queue for more whenever none are left.
pub fn ee_physics_run_owed_ticks(p: *mut c_void) {
    let p = this(p);
    if get!(rec(p), mTicksToProcess) == 0 {
        drain_input(p);
    }
    while get!(rec(p), mTicksToProcess) > 0 {
        tick(p);
        if get!(rec(p), mTicksToProcess) == 0 {
            drain_input(p);
        }
    }
}

pub fn ee_physics_end_game(p: *mut c_void, victory: bool) {
    end_game(this(p), victory)
}

pub fn ee_physics_out_of_synch_checksum(p: *mut c_void, dump: bool, flags: u32) -> u32 {
    out_of_synch_checksum(this(p), dump, flags)
}

/// `GetTimeString` into `out` (room for `capacity` bytes, NUL-terminated).
///
/// # Safety
/// `out` has room for `capacity` bytes.
pub unsafe fn ee_physics_time_string(p: *mut c_void, out: *mut c_char, capacity: usize) {
    let text = time_string(this(p));
    let n = text.len().min(capacity.saturating_sub(1));
    // SAFETY: the caller's guarantee
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), out as *mut u8, n);
        *out.add(n) = 0;
    }
}

/// `GetMinutesAndSeconds`: a game time in ms (0: the current one) as whole minutes and the seconds past them.
///
/// # Safety
/// Both outputs are writable.
pub unsafe fn ee_physics_minutes_and_seconds(p: *mut c_void, minutes: *mut u32, seconds: *mut u32, time: u32) {
    let time = if time == 0 { get!(rec(this(p)), mGameTime) as u32 } else { time };
    let m = time / 1000 / 60;
    // SAFETY: the caller's guarantee
    unsafe {
        *minutes = m;
        *seconds = time.wrapping_sub(m.wrapping_mul(60000)) / 1000;
    }
}

pub fn ee_physics_unit_swap_kind(p: *mut c_void, unit: *mut c_void) -> i32 {
    unit_swap_kind(this(p), unit as P)
}

pub fn ee_physics_handle_message(p: *mut c_void, message: u32, parameter1: *mut c_void, _parameter2: *mut c_void) {
    handle_message(this(p), message, parameter1 as usize)
}

pub fn ee_physics_idle(p: *mut c_void) {
    idle(this(p))
}

pub fn ee_physics_tick(p: *mut c_void) {
    tick(this(p))
}

pub fn ee_physics_queue_message(p: *mut c_void, message: *mut c_void) {
    queue_message(this(p), message as P)
}

/// `PostAutoSave` (0x50a), `PostShowDialogMessage` (0x508), `PostInit` (0x509): the message posted to the physics
/// thread -> the post's result (0 with no thread).
pub fn ee_physics_post(p: *mut c_void, message: u32) -> i32 {
    h(O::ThreadPost, this(p), &[message as i64]) as i32
}

pub fn ee_physics_update_timing(p: *mut c_void) {
    update_timing(this(p))
}

pub fn ee_physics_queue_unit_swap(p: *mut c_void, old: *mut c_void, new: *mut c_void) {
    queue_unit_swap(this(p), old as P, new as P)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_messages_are_the_elevens() {
        assert_eq!(SELECTION_MESSAGES.len(), 11);
        assert!(SELECTION_MESSAGES.contains(&0x48) && SELECTION_MESSAGES.contains(&0x96));
        assert!(!SELECTION_MESSAGES.contains(&MESSAGE_REMOVE_PLAYER));
    }

    #[test]
    fn a_loaded_seed_is_pending_until_spent() {
        ee_physics_loaded_seed(77);
        assert!(LOADED_SEED_PENDING.load(Ordering::Relaxed));
        assert_eq!(LOADED_SEED.load(Ordering::Relaxed), 77);
        LOADED_SEED_PENDING.store(false, Ordering::Relaxed);
    }

    #[test]
    fn the_time_string_formats_as_sprintf() {
        assert_eq!(format!("{:03.2}", 1.0f32), "1.00");
        assert_eq!(format!("{:03.2} {:02}:{:02}:{:02}", 1.5f32, 1, 2, 3), "1.50 01:02:03");
        assert_eq!(format!("{:4}", 7), "   7");
        assert_eq!(format!("{:08x}", 0x1234u32), "00001234");
    }

    #[test]
    fn the_wind_points_north_rotated_by_the_yaw() {
        let mut t = GeTransformation::IDENTITY;
        t.set_orientation(RotationOrder::Ypr, 0.0, 0.0, 0.0);
        let wind = t.apply_vector(GeVector::new(0.0, 0.001, 0.0));
        assert_eq!((wind.x, wind.y, wind.z), (0.0, 0.001, 0.0));
    }
}
