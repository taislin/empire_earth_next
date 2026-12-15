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

use std::ffi::c_void;
use std::sync::Mutex;

/// The civilization choice's time limit and its two warnings (300, 270 and 240 s: EEGetCivTimerLimit 0x27ffae,
/// EEGetCivTimerSecondWarning 0x27ffba, EEGetCivTimerFirstWarning 0x27ffb4)
const CIV_TIMER_LIMIT: u32 = 300_000;
const CIV_TIMER_SECOND_WARNING: u32 = 270_000;
const CIV_TIMER_FIRST_WARNING: u32 = 240_000;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{GeTransformation, GeVector};
use ee_base::math::um::lrintf;
use ee_base::time::{ee_time_get, EeTimeOfDay};
use ee_sim::units::group_host::GameGroups;
use ee_sim::units::group_obj::{GroupHost, PlayerGroups};
use ee_sim::units::physics_save::EeUnitsPhysicsSaved;

use crate::gamecpp as gc;
use crate::sim_world::WorldScope;
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_sim::world::view::WorldView;

/// `EEPhysics`' own members after its two records (game core round 27: the class is a Rust allocation,
/// [`EePhysicsObject`]; EEPhysics.cpp is gone). The session owns its random stream.
#[repr(C)]
#[allow(non_snake_case)]
#[derive(Default)]
pub struct EePhysicsMembers {
    /// the save and load requests' lock (an ee_base `EeTsSection`)
    mSaveGameLock: Option<std::sync::Arc<ee_base::ts::safe::OwnedSection>>,
    /// the user-input messages executed (Init clears it; part of the out-of-synch checksum)
    pub mInputMessagesProcessed: i32,
    /// GetOutOfSynchChecksum's last result (written, never read)
    pub mLastOutOfSynchChecksum: u32,
    /// the queued save and load requests (Rust's: [`Lists`]; were two `std::vector`s)
    mLists: Box<Lists>,
    /// Restored after load fixups and before processing the first tick.
    loaded_seed: Option<u32>,
}

/// The RTS fields remain the prefix. The worker shares its saved record with its own session.
#[repr(C)]
pub struct EePhysicsObject {
    pub rts: crate::rts::physics::EeRtsPhysicsFields,
    pub shared: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    pub members: EePhysicsMembers,
    pub(crate) owner: &'static crate::sim_world::WorldCell,
}

#[cfg(test)]
impl Default for EePhysicsObject {
    fn default() -> Self {
        Self {
            owner: crate::sim_world::cell(),
            shared: Default::default(),
            rts: Default::default(),
            members: Default::default(),
        }
    }
}

/// The physics' queues: the save and load requests (`NEMessage*`, referenced; under `mSaveGameLock`).
#[cfg_attr(test, allow(dead_code))] // (the tests run no physics)
#[derive(Default)]
struct Lists {
    load_save: Vec<P>,
}

#[cfg_attr(test, allow(dead_code))] // (the tests run no physics)
fn object<'a>(p: P) -> &'a mut EePhysicsObject {
    crate::gamecpp::records::at_head_mut(p, 0)
}

#[cfg_attr(test, allow(dead_code))] // (the tests run no physics)
fn lists<'a>(p: P) -> &'a mut Lists {
    &mut object(p).members.mLists
}

impl EePhysicsObject {
    /// The worker has finished and the global has been cleared. Release the save
    /// lock before the engine's thread and events, then drop the owned queues.
    pub(crate) fn destroy(mut self: Box<Self>) {
        self.shared.clock.retire();
        self.members.mSaveGameLock = None;
        #[cfg(not(test))]
        crate::rts::physics::physics_destruct(core::ptr::from_mut(&mut *self) as usize);
        // Keep the original allocation alive through the native teardown call.
        drop(self);
    }
}

/// Construct the thread and events first, then initialize save state and start the loop.
pub(crate) fn new_physics(
    owner: &'static crate::sim_world::WorldCell,
    shared: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    graphics: usize,
    timer: usize,
) -> *mut EePhysicsObject {
    let p = Box::into_raw(Box::new(EePhysicsObject {
        owner,
        shared,
        rts: Default::default(),
        members: Default::default(),
    }));
    #[cfg(not(test))]
    crate::rts::physics::physics_construct(
        p as usize,
        crate::rts::physics::PhysicsConfig { graphics, timer, default_ticks_per_second: 1, priority: 0xf },
    );
    #[cfg(test)]
    let _ = (graphics, timer);
    ee_physics_construct(p.cast());
    p
}

/// The physics' calls on other objects (p: the `EEPhysics`, or the object a call names), answered in Rust by
/// [`answers`] (each arm names the C++ statement it was).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EePhysCpp {
    // ---- the physics (p: the EEPhysics)
    /// `TSScheduler::CreateCriticalSection(mSaveGameLock) == keseOK`
    CreateSaveLock = 1,
    /// `mStartThreadMainLoop->Set()`
    StartMainLoop,
    InputMessages,
    SetInputMessages,
    SetLastChecksum,
    /// `mThread != NULL ? mThread->Post(a0, NULL, NULL, true) : 0`
    ThreadPost,
    LoadSaveCount,
    LoadSaveAt,
    LoadSaveSetNull,
    LoadSaveClear,
    LoadSavePush,
    // ---- the communications
    /// `gCommunications != NULL && gCommunications->IsServer()`
    ProcessLocalInput,
    LogResponse,
    PauseGame,
    // ---- the world
    UnitNext,
    // ---- a player (p: an EEPlayer*)
    PlayerSavedGroupLast,
    // ---- the groups (p: an EESelectedGroup*, an EEGroup* for the Group ones)
    // ---- a unit (p: an EEComplexUnit*)
    // ---- the other systems
    /// `new UWideString`
    /// `gResource->GetString(a0, *(UWideString*)p)`
    /// `gUserInterface->AddChatLogEntry(*(UWideString*)p, 0)`
    IsMainGameForm,
    OptionsButtonBlink,
}

use EePhysCpp as O;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub use super::answers::ee_physcpp;
    // the engine's part (rts physics.rs: the original's RTSPhysics bodies)
    pub use crate::rts::physics::{physics_handle_message, physics_load, physics_save, physics_set_speed};
    // the game's Rust the C++ cases called (not built in the tests)
    pub(super) use crate::screens::area_effect_ffi::ee_screens_aem_tick;
    pub use crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking;
    pub use ee_sim::units::player_civ::has_power as ee_screens_civm_has_power;
    // ee_sim's bodies the C++ cases called (their modules are the crate's own), the C runtime's generator
    pub(crate) use ee_sim::units::ai::game::ee_units_cu_ai_step;
    pub(crate) fn update_after_ai(owner: &crate::sim_world::WorldCell, unit: u64) {
        ee_sim::units::uck_kinds::game::update_after_ai(owner, unit, crate::gamecpp::unit_ai_host::apply_unit_action);
    }
    pub(crate) use ee_sim::units::unit_calls::game::checksum;
    pub(super) fn check_store(owner: &crate::sim_world::WorldCell, at: u64, tick: Option<u32>) {
        let publish =
            owner.update(std::panic::Location::caller(), |w| ee_sim::units::us_check::game::check_store(w, at, tick));
        crate::sim_world::check_capture(&owner.shared.recording, publish());
    }
}

/// The physics' calls, answered in Rust (game core round 27: were EEPhysics.cpp's `ee_physcpp` cases, one C++
/// statement each; each arm names the statement it replaces).
#[cfg(not(test))]
mod answers {
    use super::{lists, object, EePhysCpp, P};
    use crate::gamecpp as gc;
    use ee_base::ts;

    pub fn ee_physcpp(op: EePhysCpp, p: usize, a: &[i64; 6]) -> i64 {
        use EePhysCpp as O;
        match op {
            // TSScheduler::CreateCriticalSection(mSaveGameLock) == keseOK
            O::CreateSaveLock => {
                object(p).members.mSaveGameLock = Some(std::sync::Arc::new(ts::safe::OwnedSection::default()));
                1
            }
            // mStartThreadMainLoop->Set()
            O::StartMainLoop => {
                object(p).rts.mStartThreadMainLoop.as_deref().expect("physics start event").set(&ts::PlatHost);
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
            O::ThreadPost => object(p).rts.mThread.as_ref().map_or(0, |thread| {
                i64::from(thread.post(&ts::PlatHost, a[0] as u32, std::ptr::null_mut(), std::ptr::null_mut(), true))
            }),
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
            // gCommunications->ProcessLocalUserInput(message, slot)
            O::ProcessLocalInput => i64::from(gc::net::global().local_input(p, a[0] as u8)),
            // SERVER->LogResponse(message)
            O::LogResponse => i64::from(ee_net::net::ffi_server::ee_net_sv_log_response(gc::net::global().server, p)),
            // SERVER->PauseGame()
            O::PauseGame => {
                ee_net::net::ffi_server::ee_net_sv_pause_game(gc::net::global().server, true);
                0
            }
            // unit->mTileNode->mNext
            O::UnitNext => gc::records::unit_tile_next(p) as i64,
            O::PlayerSavedGroupLast => i64::from(gc::world_stats::player_last(p, a[0] as u32 as usize)),
            // gUIManager->GetCurrentForm() != NULL && its kind is the main game form's
            O::IsMainGameForm => i64::from(crate::screens::civ_direct::current_form_is_main_game()),
            // ((UIBlinkingButton*)gUIManager->GetMainGameForm()->GetControl(kMainGameIngameOptions))->SetIsBlinking(true)
            O::OptionsButtonBlink => {
                crate::screens::ui_direct::options_button_blink();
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
    pub(super) fn check_store(_: &crate::sim_world::WorldCell, _: u64, _: Option<u32>) {
        panic!("no world in the tests")
    }
    pub fn checksum(_: u64, _: u32) -> i64 {
        panic!("no world in the tests")
    }
    pub fn ee_units_cu_ai_step(_: &crate::sim_world::WorldCell, _: u64) {
        panic!("no world in the tests")
    }
    pub fn update_after_ai(_: &crate::sim_world::WorldCell, _: u64) {
        panic!("no world in the tests")
    }
    pub fn ee_screens_aem_tick(_: &crate::sim_world::WorldCell, _: &ee_sim::world::game_hooks::SharedWorld, _: f32) {
        panic!("no world in the tests")
    }
    pub fn ee_screens_civm_has_power(_: usize, _: i32) -> bool {
        panic!("no world in the tests")
    }
    pub fn ee_screens_cb_set_blinking(_: bool) -> i32 {
        panic!("no UI in the tests")
    }
}

/// `mRandom.Generate()`
fn random(p: P) -> f32 {
    // Generate in place so the trace sees the same physics stream as RTS draws.
    crate::rts::physics::random(p)
}

/// `mRandom.GetSeed()`
fn random_seed(p: P) -> u32 {
    object(p).shared.random.seed()
}

/// A live player's pointer members (`EeUnitsPlayerObjects`).
fn objects<'a>(player: P) -> &'a ee_sim::units::player_objects::EeUnitsPlayerObjects {
    crate::gamecpp::pobj(player)
}

/// `kCivPowerJustInTimeManufacturing`
const JIT_POWER: i32 = ee_sim::tech_consts::EECivPowerID::kCivPowerJustInTimeManufacturing as i32;

pub(crate) fn show_dialog(owner: &crate::sim_world::WorldCell, view: WorldView<'_>) {
    #[cfg(test)]
    let _ = (view, owner);
    #[cfg(not(test))]
    ee_sim::scenario::entry::with_current_round::<crate::gamecpp::scenario_host::Game>(owner, view, |host| {
        ee_sim::scenario::round::show_dialog(host)
    });
    #[cfg(test)]
    panic!("no world in the tests");
}
fn scenario_replace_unit(frame: PhysicsFrame<'_>, old: i32, new: i32) {
    #[cfg(test)]
    let _ = frame;
    #[cfg(not(test))]
    ee_sim::scenario::entry::with_current_round::<crate::gamecpp::scenario_host::Game>(
        frame.owner,
        frame.world,
        |host| ee_sim::scenario::cinematic::replace_unit(host, old, new),
    );
    #[cfg(test)]
    panic!("no world in the tests ({old}, {new})");
}
/// `EEComplexUnit::Step`: the unit's AI step unless it is disabled, then its class's `Update(unit)`.
fn unit_step(owner: &crate::sim_world::WorldCell, unit: P) {
    if !crate::gamecpp::records::cx(unit).mIsDisabled {
        sys::ee_units_cu_ai_step(owner, unit as u64);
    }
    sys::update_after_ai(owner, unit as u64);
}

/// `gContinentManagerChecksum`
fn continent_checksum() -> u32 {
    ee_sim::astar::world_view::cm().map_or(0, |record| record.checksum as u32)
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

fn hf(op: O, p: P, a: &[i64], _f: &[f32]) -> i64 {
    let mut ai = [0i64; 6];
    ai[..a.len()].copy_from_slice(a);
    sys::ee_physcpp(op, p, &ai)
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

use crate::gamecpp::records::g_world as world;

// ---- the world's, its players' and units' plain members, read through the world view (ee_sim world view.rs over
// the world layout: no C++ call; were the host's one-statement cases)

/// The physics thread holds the world for each entry. Only the published
/// layout is stable across callbacks. Resolve player slots anew on each use.
#[derive(Clone, Copy)]
struct PhysicsFrame<'t> {
    owner: &'static crate::sim_world::WorldCell,
    token: &'t ee_sim::world::WorldRead,
    world: WorldView<'t>,
}
impl<'t> PhysicsFrame<'t> {
    fn for_scope(scope: &'t WorldScope) -> Self {
        Self {
            owner: scope.owner.expect("physics world owner"),
            token: scope.token(),
            world: scope.view().expect("the world's layout"),
        }
    }

    fn player_at(self, index: usize) -> P {
        self.world.player(index).map_or(0, |pl| pl.handle() as P)
    }
    fn current_slot(self) -> u8 {
        self.world.current_player().expect("local player").slot()
    }
    fn current_result(self) -> u32 {
        self.world.current_player().expect("local player").player().saved.mGameResult
    }
}

/// `gWorld.mGameOptions`' plain members (the world's options record).
fn options<'a>() -> &'a crate::app::game_options::EeAppOptionsFields {
    crate::gamecpp::records::world_options_mut(world())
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
    let cts = net.get(EeNetCommsField::CtsProcessed) as i64;
    let values = [
        V::integer(0),
        V::integer(1),
        V::integer(cts),
        V::integer(ee_time_get() as i64),
        V::integer(1),
        V::integer(0),
        V::string(name),
    ];
    let record = new_record(ee_sim::message_ids::EEMessageID::kMessageLoadOrSaveGame as u8, &values);
    ee_net::net::ffi_server::ee_net_sv_send_to_all_and_wait(net.server, record, 15000, 12);
}

/// `gGamePreferences.mSettings`' plain members.
fn settings() -> crate::app::settings::EeAppSettingsFields {
    gc::global_objects::with_pref(|s| *s)
}

/// `gWorld.mWindYaw` (its address: the world's case).
fn wind_yaw<'a>() -> &'a mut f32 {
    // SAFETY: the world's float member, used before the next C++ call
    &mut crate::gamecpp::records::world(world()).mWindYaw
}

/// `EEPlayer::SetGameResult` (player_rest.rs).
fn set_game_result(player: P, result: i32) {
    // SAFETY: a live player of the world, on the physics thread
    ee_sim::units::player_rest::set_game_result(&mut ee_sim::units::player_rest::game::Game, player as u64, result);
}

/// `static_cast<NEMRecord*>(m)->Get<T>(index)` of a `size`-byte member, zero-extended (netrecord.rs, the size
/// verified)
fn ne_get(m: P, index: u32, size: usize) -> u64 {
    crate::lle::netrecord::integer(m, index, size)
}

/// A C string the C++ reads for the call.
fn cstr(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

macro_rules! get {
    ($p:expr, $f:ident) => {
        object($p).shared.clock.saved().$f
    };
}

macro_rules! set {
    ($p:expr, $f:ident, $v:expr) => {{
        let value = $v;
        object($p).shared.clock.update(|s| s.$f = value)
    }};
}

fn time() -> u32 {
    ee_time_get()
}

fn time_of_day() -> EeTimeOfDay {
    EeTimeOfDay::from_local(&ee_base::plat_core::time::local_time())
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

use ee_sim::world::game_hooks::{LoadQueue, WorldFixup};

/// Unit release can re-enter the simulation. Clear the records immediately
/// afterwards without letting the next fixup observe a partial cleanup.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn after_load_ghosts(queue: &LoadQueue) {
    queue.queue(WorldFixup::Then(Box::new(|world| {
        let release = ee_sim::units::world_save::take_ghost_references(world);
        Some(Box::new(move || {
            for unit in release {
                crate::gamecpp::unit_dereference(unit);
            }
            Some(Box::new(ee_sim::units::world_save::clear_ghost_records))
        }))
    })));
}

/// Run both batches in order. Restoring the active list updates the tick's
/// World order directly. Reentrant fixups for the current batch wait for the next tick.
fn run_after_load(owner: &crate::sim_world::WorldCell, queue: &LoadQueue) {
    queue.run(|mut task| {
        while let Some(next) = owner.update(std::panic::Location::caller(), |world| task.apply(world)) {
            let Some(edit) = next() else { break };
            task = WorldFixup::Apply(edit);
        }
    });
}

/// IDS_JUST_IN_TIME_MANUFANUFACTURING_IS_NOW (ee/EEStringIDs.h).
const IDS_JUST_IN_TIME_MANUFANUFACTURING_IS_NOW: i64 = 31891;

/// A string of the resource file as a chat log line.
fn chat(id: i64) {
    let text = gc::str_new();
    gc::wstr::resource(text, id as i32 as i64);
    gc::wstr::add_chat(text);
    gc::str_free(text);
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

/// The physics base and primitive stream share one file for the whole save or load.
struct SaveFile {
    physics: P,
    file: ee_sim::units::player_save::SaveCtx,
}

impl ee_sim::units::save_prim::SaveIo for SaveFile {
    fn transfer(&mut self, field: ee_sim::units::save_prim::Primitive<'_>) -> i32 {
        self.file.transfer(field)
    }
}
impl ee_sim::units::physics_save::PhysicsSave for SaveFile {
    fn load_rts(&mut self) -> i32 {
        sys::physics_load(self.physics, self.file.0)
    }
    fn save_rts(&mut self) -> i32 {
        sys::physics_save(self.physics, self.file.0)
    }
}

/// Fixture instrumentation runs synchronously before and after executing each input.
static MESSAGE_HOOK: std::sync::OnceLock<fn(usize, i32)> = std::sync::OnceLock::new();

pub(crate) fn install_message_hook(hook: fn(usize, i32)) {
    let _ = MESSAGE_HOOK.set(hook);
}

/// The HUD reads only the clock. The physics thread publishes the exact
/// single-precision value when it advances, resets or restores the saved block.
static HUD_CLOCK: gc::globals::AtomicF32 = gc::globals::AtomicF32::new(0.0);

#[cfg(not(test))]
pub(crate) fn hud_game_clock() -> f32 {
    HUD_CLOCK.load()
}

fn set_clock(saved: &mut EeUnitsPhysicsSaved, value: f32, display: &gc::globals::AtomicF32) {
    saved.mGameClock = value;
    display.store(value);
}

/// `EEPhysics::Load`: the record's two era bodies (ee_units physics_save.rs); the loaded seed comes back at the first
/// tick.
pub fn physics_load(p: usize, file: usize, version: (u32, u32)) -> i32 {
    let mut c = SaveFile { physics: p, file: ee_sim::units::player_save::SaveCtx(file) };
    // the record loaded into a copy: no `&mut` into the physics object is held across the RTS part's host call
    // (it loads RTSPhysics' record, never these members)
    let mut saved = object(p).shared.clock.saved();
    let result = ee_sim::units::physics_save::load(&mut c, &mut saved, version.0, version.1);
    object(p).shared.clock.update(|s| *s = saved);
    HUD_CLOCK.store(saved.mGameClock);
    if result == 0 {
        object(p).members.loaded_seed = Some(random_seed(p));
    }
    result as i32
}

/// `EEPhysics::Save`: as [`physics_load`].
pub fn physics_save(p: usize, file: usize) -> i32 {
    let mut c = SaveFile { physics: p, file: ee_sim::units::player_save::SaveCtx(file) };
    let saved = object(p).shared.clock.saved();
    ee_sim::units::physics_save::save(&mut c, &saved)
}

fn restore_loaded_seed(physics: &mut EePhysicsObject) {
    if let Some(seed) = physics.members.loaded_seed.take() {
        physics.shared.random.set_seed(seed);
    }
}

/// `Init`: the clocks, tick counters and game flags reset; the queued server messages and load/save requests dropped.
fn init(p: P) {
    let r = p;
    set!(r, mCurrentTick, 0);
    set!(r, mNumTicksDone, 0);
    set!(r, mF84, 0.0);
    set!(r, mTicksPerGameSecond, 0.0);
    set!(r, mGameTime, 0);
    set!(r, mTickSeconds, 0.0);
    set!(r, mTickRandom, 0);
    set!(r, mTimeOfDayStep, 0.0);
    set!(r, mTickTime, 0.0);
    object(r).shared.clock.update(|s| set_clock(s, 0.0, &HUD_CLOCK));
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
    let save = object(p).members.mSaveGameLock.as_ref().expect("live save lock").lock();
    let mut i = 0;
    while i < h(O::LoadSaveCount, p, &[]) {
        crate::lle::nemsg::release(hp(O::LoadSaveAt, p, &[i]));
        i += 1;
    }
    h(O::LoadSaveClear, p, &[]);
    drop(save);
    h(O::SetInputMessages, p, &[0]);
    set_speed(p, crate::gamecpp::records::physics_rts(p).mSpeed);
}

/// `ClearServerMessages`: every queued server message dropped (under the queue's lock).
fn clear_server_messages(p: P) {
    let _queue = object(p).rts.mServerMessageQueueLock.as_ref().expect("live server queue lock").lock();
    while crate::rts::physics::server_queue_len(p) > 0 {
        let message = crate::rts::physics::server_queue_front(p);
        crate::rts::physics::server_queue_pop_front(p);
        crate::lle::nemsg::release(message);
    }
}

/// `AutoSave`: with autosaves on, names the file "AutoSave <date - time>", records it in the preferences and sends
/// every player the save request.
fn auto_save(_p: P) {
    if settings().mNumberOfAutoSaves > 0 {
        let t = time_of_day();
        let mut ext = [0u8; 64];
        {
            // `gSavedGameExtension` into the buffer (as the C++'s snprintf: at most 63 bytes)
            let e = gc::wstr::narrow::bytes(
                std::ptr::addr_of!(crate::gamecpp::global_objects::gSavedGameExtension) as usize
            );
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
        gc::wstr::assign(
            gc::global_objects::settings() as usize + gc::global_objects::SET_LAST_AUTO_SAVE,
            name.as_bytes(),
        );
        let name = cstr(&name);
        crate::gamecpp::preferences::save_g_prefs();
        send_auto_save(&name);
    }
}

/// `FlushWorld`: the queued placements, every player's pending units, the born units' deactivations, the queued unit
/// swaps, then every player's killed units removed.
fn flush_world(frame: PhysicsFrame<'_>, camera: &ee_sim::world::camera_targets::CameraTargets) {
    let players = frame.world.num_players() as usize;
    ee_sim::units::placement::flush_physics(frame.owner);
    for i in 0..players {
        let player = frame.player_at(i);
        if player != 0 {
            // `AddPendingUnits(false, true)`
            ee_sim::units::player_units::add_pending_units(player as u64, false, true);
        }
    }
    ee_sim::app::active::Lists::Session(frame.owner).queue_born(|unit| crate::gamecpp::unit_dereference(unit as P));
    process_unit_swaps(frame, camera);
    for i in 0..players {
        let player = frame.player_at(i);
        if player != 0 {
            crate::gamecpp::world::rts_remove_killed(player);
        }
    }
}

/// `EndGame`: every non-observer player but player 0 wins or loses, a won campaign scenario is recorded, the in-game
/// options button blinks, the teams are cleared and a server pauses the game.
fn end_game(p: P, victory: bool, frame: PhysicsFrame<'_>) {
    crate::gamecpp::globals::set!(gB529065, true);
    for i in 1..frame.world.num_players() as usize {
        if !frame.world.player(i).expect("installed player").observer() {
            crate::gamecpp::world::ee_gamecpp_world_remove_player(
                frame.world.handle() as *mut c_void,
                victory,
                i as u32,
            );
            set_game_result(frame.player_at(i), if victory { 1 } else { 2 });
        }
    }
    if campaign_name_length() > 0 && options().mCampaignChecksum > 0 && frame.current_result() == 1 {
        campaign_win();
    }
    if frame.current_result() != 0 {
        sys::ee_screens_cb_set_blinking(false);
        if h0(O::IsMainGameForm) != 0 {
            h0(O::OptionsButtonBlink);
        }
    }
    object(p).owner.update(std::panic::Location::caller(), ee_sim::app::teams_ffi::clear_in);
    if crate::gamecpp::net::global().is_server() {
        h0(O::PauseGame);
    }
    set!(p, mGameOver, true);
}

/// One line of the out-of-synch dump.
fn put(file: P, line: &str) {
    gc::write_dump_text(file, line);
}

/// `GetOutOfSynchChecksum`'s dump to "OOS <date>.log".
fn dump_out_of_synch(p: P, flags: u32, frame: PhysicsFrame<'_>) {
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
    // TempSpec starts with an empty directory, preserving the working-directory path.
    // Its destructor also closes the shared dump stream on early return.
    let mut dump = ee_base::fs::spec::TempSpec::new();
    dump.0.file.assign_str(&name);
    let opened = dump.0.fopen(c"w") == 0;
    crate::gamecpp::gameops_direct::verify(0, &[i64::from(opened), 544], &[]);
    if !opened {
        return;
    }
    let file = dump.0.stream as P;
    for i in 0..frame.world.num_players() as usize {
        let pl = frame.world.player(i).expect("installed player");
        let (player, id) = (pl.handle() as P, pl.id());
        put(file, "\n");
        put(file, &format!("OUT OF SYNCH DUMP:  **************  Player Number: {}  *************\n", id as i32));
        let dump = GameGroups::for_owner(frame.owner).inspect(|world, _| {
            PlayerGroups::in_world(world, player as u64).expect("live player in synchronization dump").dump()
        });
        if let Some(ids) = dump.selected {
            put(file, "\n");
            let count = ids.len();
            put(
                file,
                &format!("OUT OF SYNCH DUMP:  **************  Selected Group Count: {}  *************\n", count as i32),
            );
            for (j, id) in ids.into_iter().enumerate() {
                put(file, &format!("OUT OF SYNCH DUMP: Unit #{} has an id of {}({:08x})\n", j as i32, id as i32, id));
            }
        }
        put(file, "\n");
        let running = dump.running.len() as u32;
        put(
            file,
            &format!("OUT OF SYNCH DUMP:  **************  Active Group Count: {}  *************\n", running as i32),
        );
        for (j, ids) in dump.running.into_iter().enumerate() {
            put(file, "\n");
            let count = ids.len();
            put(
                file,
                &format!("OUT OF SYNCH DUMP:  Active Group #{} has a unit count of {}\n", j as i32, count as i32),
            );
            for (m, id) in ids.into_iter().enumerate() {
                put(file, &format!("OUT OF SYNCH DUMP: Unit #{} has an id of {}({:08x})\n", m as i32, id as i32, id));
            }
        }
        for atc in objects(player).mAirTraffic.into_iter().flatten() {
            ee_sim::units::atc::ee_units_atc_dump(atc, |line| put(file, &line));
        }
    }
    let pm_dump = ee_sim::astar::pm::dump_text(ee_sim::astar::pm::PathDump::OutOfSynch);
    if !pm_dump.is_empty() {
        put(file, &pm_dump);
    }
    if flags & 4 != 0 {
        crate::gamecpp::map::map_dump(object(p).owner, crate::gamecpp::records::g_rts().mMap as P, file);
    }
    if flags & 0x10 != 0 {
        crate::gamecpp::calamity_objects::calamity_dump_all(&object(p).shared.environment.calamities.clone(), file);
        crate::gamecpp::calamity_objects::contagion_rust()
            .dump(&mut crate::gamecpp::calamity_io::GameContagion, file as u64);
    }
    use crate::gamecpp::records::{read_unit_in, UnitKey};
    use ee_sim::units::cu_dump::UnitDump;
    let owner = object(p).owner;
    let mut next = read_unit_in(owner, UnitKey::FirstPlaced, UnitDump::first);
    while let Some(report) = next {
        let id = report.id();
        let text = report.render(crate::gamecpp::unit_ai_host::goal_dump);
        put(file, &text);
        next = read_unit_in(owner, UnitKey::Id(id), UnitDump::following);
    }
    let r = p;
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
}

/// `GetOutOfSynchChecksum`: the world's out-of-synch checksum (`flags` picks the parts: map, calamities, air traffic,
/// continents, selections); `dump` also writes everything to "OOS <date>.log". The units' flags 1 and 2 are the unit
/// store's sums (R5b.4); the sums wrap and commute as the C++'s `unsigned long`.
fn out_of_synch_checksum(p: P, dump: bool, flags: u32, frame: PhysicsFrame<'_>) -> u32 {
    if dump {
        dump_out_of_synch(p, flags, frame);
    }
    let groups = |world: &ee_sim::World| {
        let players = (0..frame.world.num_players() as usize).map(|i| frame.player_at(i) as u64);
        PlayerGroups::sync_checksum(world, players, flags)
    };
    let include_groups = flags & (0x200 | 0x40) != 0;
    let (mut sum, mut unit) = if flags & (3 | 8 | 0x20) != 0 || include_groups {
        GameGroups::for_owner(frame.owner).inspect(|world, _| {
            let (mut sum, first) = world.checksum_inputs(flags);
            if first == 0 && include_groups {
                sum = sum.wrapping_add(groups(world));
            }
            (sum, first)
        })
    } else {
        (0, 0)
    };
    let add = |sum: &mut u32, v: i64| *sum = sum.wrapping_add(v as u32);
    if unit != 0 {
        let unit_flags = flags & !3;
        while unit != 0 {
            add(&mut sum, sys::checksum(unit as u64, unit_flags) as i32 as i64);
            unit = hp(O::UnitNext, unit, &[]);
        }
        // A unit or goal callback may change the player lists or group members.
        if include_groups {
            sum = sum.wrapping_add(GameGroups::for_owner(frame.owner).inspect(|world, _| groups(world)));
        }
    }
    let r = p;
    let tick_sum =
        (get!(r, mCurrentTick) as u32)
            .wrapping_add(random_seed(p) as u32)
            .wrapping_add(h(O::InputMessages, p, &[]) as u32);
    sum = sum.wrapping_add(tick_sum);
    add(&mut sum, i64::from(object(p).owner.inspect(std::panic::Location::caller(), ee_sim::ai::checksum)));
    if flags & 4 != 0 {
        let map = frame.world.rts().get().mMap as usize;
        let recording = object(p).shared.recording.clone();
        add(
            &mut sum,
            crate::gamecpp::map::ee_gamecpp_map_checksum(object(p).owner, &recording, map as *mut c_void) as i64,
        );
    }
    if flags & 0x100 != 0 {
        add(&mut sum, continent_checksum() as i64);
    }
    if flags & 0x10 != 0 {
        add(
            &mut sum,
            crate::gamecpp::calamity_objects::calamity_checksum_all(&object(p).shared.environment.calamities.clone())
                as i64,
        );
    }
    h(O::SetLastChecksum, p, &[sum as i64]);
    sum
}

/// `GetTimeString`: the game speed and the elapsed game time ("<speed> hh:mm:ss"; three digits of hours past 99).
#[cfg(not(test))]
pub(crate) fn physics_time_string(p: P) -> String {
    format_game_clock(
        get!(p, mGameClock),
        WorldScope::with_current(|scope| scope.view().expect("the world's layout").game_speed()),
    )
}

fn format_game_clock(time: f32, speed: f32) -> String {
    let hours: u32 = if time >= 3600000.0 { ee_base::math::um::floor_unsigned(time * 2.7777778e-07) as u32 } else { 0 };
    let mut minutes: u32 = 0;
    if time >= 60000.0 {
        minutes = ((time as u32).wrapping_sub(hours.wrapping_mul(3600000))) / 60000;
    }
    let seconds =
        ((time as u32).wrapping_sub(hours.wrapping_mul(3600000)).wrapping_sub(minutes.wrapping_mul(60000))) / 1000;
    if hours < 100 {
        format!("{:03.2} {:02}:{:02}:{:02}", speed, hours as i32, minutes as i32, seconds as i32)
    } else {
        format!("{:03.2} {:03}:{:02}:{:02}", speed, hours as i32, minutes as i32, seconds as i32)
    }
}

/// `HandleMessage`: start (the tick clock restarts), the time of day's toggle and reset, the scenario dialog, re-init,
/// autosave, a load/save request (queued with no lock), 0x50c; the rest to the base.
fn handle_message(p: P, message: u32, parameter1: usize) {
    let r = p;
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
            gc::world_write_lock(true);
            crate::gamecpp::world::ee_gamecpp_world_set_time_of_day(world() as *mut c_void, 0.35);
            gc::world_write_lock(false);
        }
        0x508 => WorldScope::with_current(|scope| {
            if let Some(view) = scope.view().filter(|view| {
                !view.fields().get().mScenarioManager.is_null() && !gc::globals::get!(gScenarioSimDialogs)
            }) {
                show_dialog(scope.owner.expect("live scenario owner"), view);
            }
        }),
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
    if !object(p).shared.camera.free() {
        return;
    }
    let scope = WorldScope::write();
    let frame = PhysicsFrame::for_scope(&scope);
    drain_input(p, frame);
    let camera = object(p).shared.camera.clone();
    flush_world(frame, &camera);
}

/// `UpdateUnits`: the collision period set (the active units spread over `gCollisionDetectionUnit` ticks, at least
/// 1), every player updated, then each stepped unit stepped (last first).
fn update_units(
    owner: &crate::sim_world::WorldCell,
    shared: &ee_sim::world::game_hooks::SharedWorld,
    view: WorldView<'_>,
    tick: ee_sim::units::player_tick::PlayerTick,
) {
    let detection_unit = crate::gamecpp::globals::get!(gCollisionDetectionUnit) as u32;
    tick.update_units(owner, view, detection_unit, &mut |id, unit| {
        shared.stepping_unit.store(if unit == 0 { 0 } else { id }, std::sync::atomic::Ordering::Relaxed);
        unit_step(owner, unit);
        ee_sim::units::notes::ee_units_note_update_commit(id, &shared.recording);
    });
    shared.stepping_unit.store(0, std::sync::atomic::Ordering::Relaxed);
    // TEST ONLY: the step leaves' records (USTM, USST; ee_sim units/notes.rs)
    let result = ee_sim::units::notes::ee_units_note_step_commit(ticks_done().unwrap_or(0) as u32, &shared.recording);
    crate::sim_world::check_capture(&shared.recording, result);
}

/// The live game's physics ticks done (`mNumTicksDone`; None without a physics object).
pub fn ticks_done() -> Option<u64> {
    let physics = crate::gamecpp::globals::get!(gPhysics) as P;
    (physics != 0).then(|| get!(physics, mNumTicksDone) as u64)
}

fn scenario_id(view: WorldView<'_>) -> ee_sim::ids::ScenarioManagerId {
    ee_sim::ids::ScenarioManagerId::from_raw(view.fields().get().mScenarioManager as usize as u64)
        .expect("live scenario manager")
}

/// Run `f` on `gWorld.mScenarioManager`'s fields in `ScenarioStore`.
fn with_scenario<R>(
    view: WorldView<'_>,
    f: impl FnOnce(&mut ee_sim::scenario::manager::EeScenarioManagerFields) -> R,
) -> R {
    ee_sim::scenario::store::with_manager_mut(scenario_id(view), |mgr| f(&mut mgr.fields))
        .expect("live scenario manager")
}

/// The world's live effect manager (its Rust object is the first member).
fn effect_manager() -> *mut ee_render::gfx::ffi_manager::EeGfxEffectManager {
    *crate::gamecpp::records::at_head_mut(crate::gamecpp::records::g_fields().mEffectManager as usize, 0)
}

/// `Tick`: one physics tick (the game clock, the civilization and resource timers, the weather, the paths, the area
/// effects, the units, the effects, the calamities, the AI, the scenario and the game over), then the timing averages
/// and, on a server, the autosave clock.
fn tick(p: P, frame: PhysicsFrame<'_>) {
    object(p).shared.clock.set_presentation_ms(ee_base::time::ee_time_get());
    if object(p).shared.recording.active() {
        // TEST ONLY: the unit store equals the objects; the world views' check
        let ticks = get!(p, mNumTicksDone) as u32;
        sys::check_store(frame.owner, 0, Some(ticks));
    }
    restore_loaded_seed(object(p));
    let fixups = object(p).shared.fixups.clone();
    run_after_load(frame.owner, &fixups);
    report_statistics(frame);
    let r = p;
    if get!(r, mTicksToProcess) == 0 {
        drain_input(p, frame);
        serve_load_save_requests(p, frame);
    }
    let session = object(p).shared.clone();
    if get!(r, mTicksToProcess) != 0
        || gc::net::global().get(EeNetCommsField::IsGamePaused) != 0
        || get!(r, mGameOver)
        || crate::gamecpp::camera_io::unit(frame.owner, &session.camera, 0) == 0
    {
        crate::gamecpp::camera_host::update(frame.owner, &session, crate::gamecpp::records::physics_rts(p).mSpeed);
    }
    if !(get!(r, mTicksToProcess) > 0) {
        return;
    }
    let clock = get!(r, mTickTime) + get!(r, mGameClock);
    object(r).shared.clock.update(|s| set_clock(s, clock, &HUD_CLOCK));
    set!(r, mGameTime, get!(r, mGameClock) as i32);
    set!(r, mTickRandom, lrintf(random(p)) as i32);
    set!(r, mPreviousTickStartTime, get!(r, mTickStartTime));
    set!(r, mTickStartTime, time() as i32);
    set!(r, mTicksToProcess, get!(r, mTicksToProcess).wrapping_sub(1));
    if get!(r, mGameOver) {
        return;
    }
    advance_tick(p, frame);
}

// The layout is fixed for the duration of this tick. Each player lookup
// still reads the current slot after any preceding callback.
fn advance_tick(p: P, frame: PhysicsFrame<'_>) {
    let view = frame.world;
    let r = p;
    ee_sim::app::active::Lists::Session(frame.owner).update_active_units();
    if get!(r, mCivTimerRuns) {
        update_civ_timer(p, view);
    }
    if get!(r, mResourceTimerPending) {
        let resource_time =
            (ee_data::tables::ee_data_world_entry(WORLD_JIT_DELAY as u32).mLongValue as u32 as i32).wrapping_mul(1000);
        if resource_time as f32 <= get!(r, mGameClock) {
            set!(r, mResourceTimerPending, false);
            if options().mResources == 4
                && sys::ee_screens_civm_has_power(view.current_player().map_or(0, |pl| pl.handle() as P), JIT_POWER)
            {
                chat(IDS_JUST_IN_TIME_MANUFANUFACTURING_IS_NOW);
            }
        }
    }
    update_weather(p);
    // `gPathManager.Update()`
    ee_sim::astar::pm::update(frame.owner);
    update_area_effects_clock(p);
    check_shift_mode(p, view);
    update_units(
        object(p).owner,
        &object(p).shared.clone(),
        view,
        ee_sim::units::player_tick::PlayerTick {
            game_time: get!(r, mGameTime) as u32,
            tick_ms: get!(r, mTickTimeMs),
            elapsed: get!(r, mTickTime),
        },
    );
    crate::sim_world::WorldScope::with_current(|scope| {
        ee_render::gfx::ffi_manager::ee_gfx_manager_update(scope.token(), effect_manager())
    });
    {
        let owner = object(p).owner;
        crate::gamecpp::calamity_objects::calamity_update_all(
            owner,
            &object(p).shared.environment.clone(),
            get!(r, mTickTime),
        );
    }
    finish_tick(p, frame);
}

/// The published World record stays in place throughout the physics write
/// scope. Read its current fields again after AI and scenario callbacks.
fn finish_tick(p: P, frame: PhysicsFrame<'_>) {
    let view = frame.world;
    let r = p;
    // The log can open on this tick. Sample its state after advancing it.
    let ai_time = get!(r, mGameTime) as u32;
    let game_log = object(p).shared.log.clone();
    crate::game_log::ee_game_log_tick(&game_log, ai_time, &view);
    #[cfg(not(test))]
    crate::ai_host::resign_queued(object(p).owner);
    #[cfg(not(test))]
    let ai_tick = {
        let log = game_log.is_open();
        let physics = object(p);
        ee_sim::ai::next_game::schedule::Tick::begin(
            physics.owner,
            ai_time,
            log,
            &physics.members.mInputMessagesProcessed,
        )
    };
    #[cfg(not(test))]
    if let Some(tick) = ai_tick {
        let scripts = ee_sim::ai::next_game::ScriptInputs::new::<crate::ai_host::Commands>(
            object(p).owner,
            frame.token,
            crate::screens::ui_objects::ui().map(|ui| ui.seed()),
            crate::cp_engine::ais(),
        );
        if let Some(turn) = tick.prepare(scripts, || {
            let start = std::time::Instant::now();
            move || start.elapsed().as_micros() as i64
        }) {
            if let Some((player, path)) = turn.civilization_file() {
                crate::screens::civ_whole_ffi::apply_civilization_file(path, player as usize);
            }
            turn.finish();
        }
    }
    let mut result = 0;
    if !view.in_cinematic() {
        result = with_scenario(view, |s| s.mGameResult) as i64;
    }
    #[cfg(not(test))]
    {
        let manager = scenario_id(view);
        let difficulty = crate::gamecpp::global_objects::with_pref(|p| p.mComputerPlayerDifficultyLevel);
        let shared = object(p).shared.clone();
        ee_sim::scenario::entry::update_manager::<crate::gamecpp::scenario_host::Game>(
            manager,
            difficulty,
            view,
            frame.owner,
            &shared,
        );
    }
    let mut new_result = if view.in_cinematic() { 0 } else { with_scenario(view, |s| s.mGameResult) as i64 };
    if new_result == 0 {
        new_result = crate::gamecpp::game_over::result(object(p).owner, frame.token, view) as i32 as i64;
        if new_result != 0 {
            with_scenario(view, |s| s.mGameResult = new_result as i32);
            end_game(p, new_result == 1, frame);
        }
    } else if result == 0 {
        end_game(p, new_result == 1, frame);
    }
    let camera = object(p).shared.camera.clone();
    flush_world(frame, &camera);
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
            if view.current_player().is_some_and(|pl| pl.player().civilization.mAvailablePoints > 0) {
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
        || view.in_cinematic()
        || with_scenario(view, |s| s.mIsShowingDialog)
    {
        return;
    }
    set!(r, mAutoSaveClock, 0);
    h(O::ThreadPost, p, &[0x50a]);
    gc::net::global().current_ct();
    gc::net::global().current_ct();
}

/// `EEPhysicsLog`: the game log's human orders and selections (TEST ONLY; ee_sim units order_log.rs).
fn physics_log(log: &ee_sim::world::game_log::GameLog, frame: PhysicsFrame<'_>, message: P, time: i32, select: u8) {
    if !log.is_open() {
        return;
    }
    let slot = crate::lle::nemsg::originating_slot(message);
    let Some(player) =
        (1..frame.world.num_players() as usize).find_map(|i| frame.world.player(i).filter(|p| p.slot() == slot))
    else {
        return;
    };
    let kind = crate::lle::nemsg::message_type(message);
    let record = crate::lle::nemsg::is_game(message).then(|| gc::mrecord::fixed_fields(message));
    let bytes = record.as_ref().map_or(&[][..], |bytes| bytes.as_slice());
    if let Some(line) =
        ee_sim::units::order_log::ee_units_order_log(log, frame.token, player, kind, bytes, time as u32, select)
    {
        log.line(line.split('\0').next().unwrap_or_default().as_bytes());
    }
}

/// `DrainInput`: runs the queued physics tick messages (one while the timer runs): the world checksummed or dumped
/// when asked, the owed ticks and the speed taken, the tick's player inputs executed; a stray message at the head is
/// dropped.
fn drain_input(p: P, frame: PhysicsFrame<'_>) {
    let physics = object(p);
    let shared = physics.shared.clone();
    let _queue = physics.rts.mServerMessageQueueLock.as_ref().expect("live server queue lock").lock();
    while crate::rts::physics::server_queue_len(p) > 0 {
        if get!(p, mTicksToProcess) != 0 && crate::gamecpp::records::physics_rts(p).timer_running() {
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
            let checksum = out_of_synch_checksum(p, dump, 1, frame);
            if !dump {
                let tick =
                    i64::from(crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed));
                // new NEMRecord(kNetMessageWorldDatabaseChecksumResponse, {tick, checksum})
                let values = [tick as u32, checksum as u32];
                let response = crate::lle::nemsg::make_fixed(
                    ee_net::msgid::NEMessageID::kNetMessageWorldDatabaseChecksumResponse as u8,
                    &values,
                );
                crate::lle::nemsg::set_originating_slot(response, frame.current_slot());
                if gc::net::global().is_client() {
                    h(O::ProcessLocalInput, response, &[SLOT_NONE]);
                } else {
                    // SERVER->LogChecksumResponse(response): its tick, its checksum, its slot
                    ee_net::net::ffi_server::ee_net_sv_log_checksum_response(
                        gc::net::global().server,
                        tick as u32,
                        checksum as u32,
                        frame.current_slot(),
                    );
                    crate::lle::nemsg::release(response);
                }
            }
        }
        gc::net::global().increment_cts();
        let r = p;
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
            crate::gamecpp::msg_capture::ee_gamecpp_msgcap_executed(&shared.recording, input);
            if shared.recording.active() {
                sys::check_store(frame.owner, u64::from(crate::lle::nemsg::message_type(input)), None);
            }
            if let Some(hook) = MESSAGE_HOOK.get() {
                hook(input, 0);
            }
            let ty = i64::from(crate::lle::nemsg::message_type(input));
            let game_time = get!(p, mGameTime);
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
                crate::gamecpp::mrecord::execute(frame.owner, input, 1, &shared);
                physics_log(&shared.log, frame, input, game_time, 1);
            } else {
                physics_log(&shared.log, frame, input, game_time, 0);
                if crate::lle::nemsg::is_game(input) {
                    crate::gamecpp::mrecord::execute(frame.owner, input, 2, &shared);
                // ExecuteMessage
                } else {
                    crate::lle::nemsg::execute(frame.owner, input, &shared);
                }
            }
            if let Some(hook) = MESSAGE_HOOK.get() {
                hook(input, 1);
            }
            crate::lle::nemsg::release(input);
            count -= 1;
        }
    }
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
fn report_statistics(frame: PhysicsFrame<'_>) {
    let (first, second) = {
        let mut report = REPORT.lock().unwrap_or_else(|e| e.into_inner());
        let last = match report.last {
            Some(last) => last,
            None => {
                let now = time();
                report.last = Some(now);
                // the first call also draws the period
                let mut rng = ee_base::random::EeURandom {
                    seed: time(),
                    multiplier: 0x343fd,
                    modulus: 0x8000_0000,
                    increment: 0x269ec3,
                };
                report.period = rng.generate_int(2500, 4999) as u32;
                now
            }
        };
        let now = time();
        if !(now.wrapping_sub(last) > report.period) {
            return;
        }
        report.last = Some(now);
        let player = frame.world.current_player().map_or(0, |pl| pl.handle() as P);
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
    let save = object(p).members.mSaveGameLock.as_ref().expect("live save lock").lock();
    h(O::LoadSavePush, p, &[message as i64]);
    crate::lle::nemsg::reference(message as usize);
    drop(save);
}

/// `SwapUnit`: the camera follows the new unit (or drops the old one); the contagions, the scenario and the effects
/// switch to it.
fn swap_unit(frame: PhysicsFrame<'_>, camera: &ee_sim::world::camera_targets::CameraTargets, old: P, new: P) {
    crate::gamecpp::camera_io::swap_unit(frame.owner, camera, old, new);
    crate::gamecpp::calamity_objects::contagion_rust().swap_unit(
        &mut crate::gamecpp::calamity_io::GameContagion,
        old as u64,
        new as u64,
    );
    let (old_id, new_id) = frame
        .owner
        .inspect(std::panic::Location::caller(), |world| {
            let before = world.units().get_by_handle(old as u64)?;
            let after = world.units().get_by_handle(new as u64)?;
            Some((before.rts.mUnitID as i32, after.rts.mUnitID as i32))
        })
        .expect("live swap units");
    scenario_replace_unit(frame, old_id, new_id);
    ee_render::gfx::ffi_manager::ee_gfx_manager_replace_unit(effect_manager(), old as u64, new as u64);
}

/// `ProcessUnitSwaps`: every player but player 0 told, each pair swapped and both units released, the queue cleared.
fn process_unit_swaps(frame: PhysicsFrame<'_>, camera: &ee_sim::world::camera_targets::CameraTargets) {
    ee_sim::app::active::Lists::Session(frame.owner).flush_swaps(
        |swaps| {
            #[cfg(not(test))]
            for i in 1..frame.world.num_players() as usize {
                ee_sim::units::player_kind::ee_units_player_units_swapped_kind(
                    frame.player_at(i) as *mut c_void,
                    swaps,
                );
            }
            #[cfg(test)]
            let _ = (swaps, frame);
        },
        |old, new| {
            swap_unit(frame, camera, old, new);
            ee_sim::units::cu_fwd_view::unit_dereference(old as u64);
            ee_sim::units::cu_fwd_view::unit_dereference(new as u64);
        },
    );
}

/// `UpdateTiming`: the ticks per game second and the tick's length (s and ms) from the tick rate and the game speed.
fn update_timing(p: P) {
    let r = p;
    set!(
        r,
        mTicksPerGameSecond,
        (crate::gamecpp::records::physics_rts(p).mTicksPerSecond as i64) as u32 as f32
            / WorldScope::with_current(|scope| scope.view().expect("the world's layout").game_speed())
    );
    set!(r, mTickSeconds, 1.0f32 / get!(r, mTicksPerGameSecond));
    set!(r, mTickTime, get!(r, mTickSeconds) * 1000.0f32);
    set!(r, mTickTimeMs, lrintf(get!(r, mTickTime)) as i32);
}

/// `UpdateAreaEffectsClock`: the area effects tick once per 2 s of game time.
fn update_area_effects_clock(p: P) {
    let r = p;
    set!(r, mAreaEffectsClock, get!(r, mAreaEffectsClock) + get!(r, mTickTime));
    if get!(r, mAreaEffectsClock) >= AREA_EFFECT_INTERVAL {
        let shared = object(p).shared.clone();
        sys::ee_screens_aem_tick(object(p).owner, &shared, AREA_EFFECT_INTERVAL);
        set!(r, mAreaEffectsClock, get!(r, mAreaEffectsClock) - AREA_EFFECT_INTERVAL);
    }
}

/// `UpdateCivTimer`: on a server, the warnings at 240 s and 270 s and the expiry at 300 s, and the civilization
/// builder's button blinks for a player with no civilization; elsewhere (or with no civilization to buy) the timer
/// stops.
fn update_civ_timer(p: P, view: WorldView<'_>) {
    let r = p;
    let needs_choice = || {
        let player = view.current_player().expect("local player");
        !player.player().saved.mCivilizationChosen && !player.observer()
    };
    if gc::net::present() && gc::net::global().server != 0 {
        if can_buy_civilization() {
            if get!(r, mTickWorkCount) == 0 && needs_choice() {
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
        if can_buy_civilization() && needs_choice() {
            sys::ee_screens_cb_set_blinking(true);
        }
    }
}

/// `ServeLoadSaveRequests`: between ticks every queued load/save request runs (under the save-game lock) and one
/// response carries the last result (logged on a server); with ticks owed it waits.
fn serve_load_save_requests(p: P, frame: PhysicsFrame<'_>) {
    let save = object(p).members.mSaveGameLock.as_ref().expect("live save lock").lock();
    if h(O::LoadSaveCount, p, &[]) > 0 {
        if get!(p, mTicksToProcess) == 0 {
            let mut result = 0;
            let mut i = 0;
            while i < h(O::LoadSaveCount, p, &[]) {
                result = crate::gamecpp::message::ee_gamecpp_msg_load_or_save(frame.owner, hp(O::LoadSaveAt, p, &[i]))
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
            crate::lle::nemsg::set_originating_slot(response, frame.current_slot());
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
    drop(save);
}

/// `CheckShiftMode`: every 4 s of game time the current player leaves shift mode when the Shift key is up.
fn check_shift_mode(p: P, view: WorldView<'_>) {
    let r = p;
    set!(r, mShiftModeClock, get!(r, mShiftModeClock) + get!(r, mTickTime));
    if !(get!(r, mShiftModeClock) >= 4000.0) {
        return;
    }
    set!(r, mShiftModeClock, get!(r, mShiftModeClock) - 4000.0);
    if !view.current_player().expect("local player").player().fields.mShiftMode {
        return;
    }
    if ee_base::input::bindings::shift_key_up() {
        let message =
            int_record(ee_sim::message_ids::EEMessageID::kMessageExitShiftMode, &[get!(r, mGameTime) as i32 as i64]);
        h(O::ProcessLocalInput, message, &[SLOT_NONE]);
    }
}

/// `UpdateWeather`: the day/night clock (when it runs) and the wind direction's random walk, then the environment.
fn update_weather(p: P) {
    let r = p;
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
    let env = crate::gamecpp::records::env_mut(manager);
    if env.mNextStep <= time && env.mIsEnabled {
        let recording = object(p).shared.recording.clone();
        crate::gamecpp::weather::ee_gamecpp_env_step(manager as *mut c_void, time, &recording);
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

pub(crate) fn flush_with_camera(camera: &ee_sim::world::camera_targets::CameraTargets) {
    WorldScope::with_current(|scope| flush_world(PhysicsFrame::for_scope(scope), camera))
}

/// `RunOwedTicks`: every owed tick, draining the input queue for more whenever none are left.
pub fn ee_physics_run_owed_ticks(p: *mut c_void) {
    let p = this(p);
    WorldScope::with_current(|scope| {
        let frame = PhysicsFrame::for_scope(scope);
        if get!(p, mTicksToProcess) == 0 {
            drain_input(p, frame);
        }
        while get!(p, mTicksToProcess) > 0 {
            tick(p, frame);
            if get!(p, mTicksToProcess) == 0 {
                drain_input(p, frame);
            }
        }
    })
}

pub fn ee_physics_end_game(p: *mut c_void, victory: bool) {
    WorldScope::with_current(|scope| end_game(this(p), victory, PhysicsFrame::for_scope(scope)))
}

pub fn ee_physics_out_of_synch_checksum(p: *mut c_void, dump: bool, flags: u32) -> u32 {
    WorldScope::with_current(|scope| out_of_synch_checksum(this(p), dump, flags, PhysicsFrame::for_scope(scope)))
}

#[test]
fn game_clock_keeps_hours_past_two_digits() {
    assert_eq!(format_game_clock(0.0, 1.0), "1.00 00:00:00");
    assert_eq!(format_game_clock(3_661_000.0, 0.75), "0.75 01:01:01");
    assert_eq!(format_game_clock(360_000_000.0, 1.5), "1.50 100:00:00");
}

#[test]
fn physics_draws_keep_the_live_rng_identity_and_seed_order() {
    use std::sync::{Arc, Mutex};
    let draws = Arc::new(Mutex::new(Vec::new()));
    let recorded = draws.clone();
    let mut physics = Box::<EePhysicsObject>::default();
    let handle = std::ptr::from_mut(&mut *physics) as usize;
    let stream = Arc::as_ptr(&physics.shared.random) as usize;
    physics.shared.random.set_trace(Some(Arc::new(move |r, seed| {
        recorded.lock().unwrap().push((std::ptr::from_ref(r) as usize, seed));
    })));
    let first = random(handle);
    let second = crate::rts::physics::random(handle);
    let third = physics.shared.random.generate();
    physics.shared.random.set_trace(None);
    let mut expected = ee_base::random::EeURandom::default();
    assert_eq!(first.to_bits(), expected.generate().to_bits());
    let first_seed = expected.seed;
    assert_eq!(second.to_bits(), expected.generate().to_bits());
    let second_seed = expected.seed;
    assert_eq!(third.to_bits(), expected.generate().to_bits());
    assert_eq!(physics.shared.random.seed(), expected.seed);
    assert_eq!(*draws.lock().unwrap(), [(stream, first_seed), (stream, second_seed), (stream, expected.seed)]);
    physics.destroy();
}

#[test]
fn physics_owns_independent_queues_and_has_the_original_random_seed() {
    let mut a = Box::<EePhysicsObject>::default();
    let b = Box::<EePhysicsObject>::default();
    a.members.mLists.load_save.push(17);
    assert!(b.members.mLists.load_save.is_empty());
    let mut expected =
        ee_base::random::EeURandom { seed: 1, multiplier: 0x343fd, modulus: 0x8000_0000, increment: 0x269ec3 };
    assert_eq!(a.shared.random.seed(), expected.seed);
    assert_eq!(a.shared.random.generate().to_bits(), expected.generate().to_bits());
    assert_eq!(a.shared.random.seed(), expected.seed);
    assert_eq!(b.shared.random.seed(), 1);
    assert_eq!(core::mem::offset_of!(EePhysicsObject, rts), 0);
    assert_eq!(core::mem::offset_of!(EePhysicsMembers, mLists), core::mem::size_of::<usize>() + 8);
    a.destroy();
    b.destroy();
}

/// `GetMinutesAndSeconds`: a game time in ms (0: the current one) as whole minutes and the seconds past them.
pub(crate) fn minutes_and_seconds(p: *mut c_void, time: u32) -> (u32, u32) {
    let time = if time == 0 { get!(this(p), mGameTime) as u32 } else { time };
    (time / 60_000, time / 1000 % 60)
}

#[test]
fn explicit_hud_times_split_at_minute_boundaries() {
    for (time, expected) in [(999, (0, 0)), (59_999, (0, 59)), (60_000, (1, 0)), (u32::MAX, (71582, 47))] {
        assert_eq!(minutes_and_seconds(core::ptr::null_mut(), time), expected);
    }
}

pub fn ee_physics_handle_message(p: *mut c_void, message: u32, parameter1: *mut c_void, _parameter2: *mut c_void) {
    handle_message(this(p), message, parameter1 as usize)
}

pub fn ee_physics_idle(p: *mut c_void) {
    idle(this(p))
}

#[cfg(not(test))]
pub(crate) fn ee_physics_tick(p: usize, scope: &WorldScope) {
    tick(p, PhysicsFrame::for_scope(scope))
}

pub fn ee_physics_queue_message(p: *mut c_void, message: P) {
    queue_message(this(p), message)
}

/// `PostAutoSave` (0x50a), `PostShowDialogMessage` (0x508), `PostInit` (0x509): the message posted to the physics
/// thread -> the post's result (0 with no thread).
pub fn ee_physics_post(p: *mut c_void, message: u32) -> i32 {
    h(O::ThreadPost, this(p), &[message as i64]) as i32
}

pub fn ee_physics_update_timing(p: *mut c_void) {
    update_timing(this(p))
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
    fn hud_clock_tracks_fractional_ticks_and_reset_exactly() {
        let display = gc::globals::AtomicF32::new(0.0);
        let mut saved = EeUnitsPhysicsSaved::default();
        for value in [1999.75, 2001.125, 0.0] {
            set_clock(&mut saved, value, &display);
            assert_eq!(display.load().to_bits(), saved.mGameClock.to_bits());
            assert_eq!(display.load(), value);
        }
    }

    #[test]
    fn a_loaded_seed_is_pending_until_spent() {
        let mut physics = EePhysicsObject::default();
        let mut other = EePhysicsObject::default();
        physics.members.loaded_seed = Some(77);
        physics.shared.random.generate();
        restore_loaded_seed(&mut other);
        assert_eq!(other.shared.random.seed(), 1);
        assert_eq!(physics.members.loaded_seed, Some(77));
        restore_loaded_seed(&mut physics);
        assert_eq!(physics.shared.random.seed(), 77);
        physics.shared.random.generate();
        let advanced = physics.shared.random.seed();
        restore_loaded_seed(&mut physics);
        assert_eq!(physics.shared.random.seed(), advanced);
        assert_ne!(advanced, 77);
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
