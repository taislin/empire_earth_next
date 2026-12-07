//! The data pre-loading thread's bodies (`EEDataPreLoading`, world lane round 1): its loop, its messages, the queue it
//! holds while queueing, the media loads and the game's load. The C++ class's members are the record
//! [`EePreloadFields`] (its thread and events, Rust objects of ee_base ts, which this module drives directly since game
//! core round 26) and its one-statement posts; the queue and the two flags are Rust's (one pre-loader per game). Each
//! remaining C++ call is one operation ([`EePreloadCpp`]) answered by a one-statement case of `ee_preloadcpp`
//! (`src/Empire Earth/Data Pre-Loading Thread/EEDataPreLoading.cpp`).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Mutex;

use ee_base::ts::{
    ee_ts_event_clear, ee_ts_event_free, ee_ts_event_new, ee_ts_event_set, ee_ts_event_wait, ee_ts_thread_free,
    ee_ts_thread_new, ee_ts_thread_post, ee_ts_thread_priority, ee_ts_thread_receive, ee_ts_thread_set_name,
    ee_ts_thread_set_priority, EeTsThread,
};
use ee_base::util::fp;

use crate::gamecpp::globals;
use crate::rts::{EeCxxTsEvent, EeCxxTsThread};

/// `EEDataPreLoading`'s members (the class's record base since game core round 26): the thread and its three events.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EePreloadFields {
    pub mThread: *mut EeCxxTsThread,
    pub mThreadCreated: *mut EeCxxTsEvent,
    pub mThreadDone: *mut EeCxxTsEvent,
    pub mMessageQueueDone: *mut EeCxxTsEvent,
}

/// The pre-loader's members.
fn fields<'a>(p: P) -> &'a mut EePreloadFields {
    // SAFETY: `p` is the live `EEDataPreLoading` (its record at its address)
    unsafe { &mut *(p as *mut EePreloadFields) }
}

/// The pre-loader's thread.
fn thread(p: P) -> *const EeTsThread {
    fields(p).mThread.cast()
}

/// The event `which`: 0 `mThreadCreated`, 1 `mThreadDone`, 2 `mMessageQueueDone`.
fn event<'a>(p: P, which: i64) -> &'a mut *mut EeCxxTsEvent {
    let f = fields(p);
    match which {
        0 => &mut f.mThreadCreated,
        1 => &mut f.mThreadDone,
        _ => &mut f.mMessageQueueDone,
    }
}

/// `TSEvent::Set` of the event `which`.
fn event_set(p: P, which: i64) {
    // SAFETY: the pre-loader's live event (made by its constructor)
    unsafe { ee_ts_event_set((*event(p, which)).cast()) };
}

/// `TSEvent::Clear` of the event `which`.
fn event_clear(p: P, which: i64) {
    // SAFETY: as above
    unsafe { ee_ts_event_clear((*event(p, which)).cast()) };
}

/// `TSEvent::Wait(kTSWaitInfinite)` of the event `which`.
fn event_wait(p: P, which: i64) {
    // SAFETY: as above
    unsafe { ee_ts_event_wait((*event(p, which)).cast(), WAIT_INFINITE) };
}

/// `kTSWaitInfinite` (`PLAT_WAIT_INFINITE`)
const WAIT_INFINITE: u32 = 0xffff_ffff;

/// The load's texts (ee/EEStringIDs.h): IDS_LOADING_GLOBAL_MEDIA, IDS_POPULATING_WORLD, IDS_LOADING_COMPLETE,
/// IDS_WAITING_FOR_PLAYERS.
const IDS_LOADING_GLOBAL_MEDIA: i32 = 30291;
const IDS_POPULATING_WORLD: i32 = 30294;
const IDS_LOADING_COMPLETE: i32 = 30296;
const IDS_WAITING_FOR_PLAYERS: i32 = 30606;

type P = usize;

/// `player->SetUnitClassMedia(unit_type, 0x7f)` (every media kind; the pre-loader's own case, which the tech tree's
/// and the calamities' media loads share).
pub fn set_unit_class_media(player: P, unit_type: i64) {
    player_media(player, unit_type, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD);
}

#[cfg(not(test))]
fn player_media(player: P, unit_type: i64, media_op: i32) {
    // SAFETY: `player` is a live `EEPlayer*`
    {
        ee_sim::units::host_fwd::player_class_media(player as u64, unit_type as i32, media_op);
    }
}

#[cfg(test)]
fn player_media(_player: P, _unit_type: i64, _media_op: i32) {
    panic!("no C++ in the tests (player_media)")
}

/// `EEDataPreLoading::LoadGameErrorDone`: tells the user interface that loading the game failed once the error box is closed.
extern "C" fn load_game_error_done(_form: *mut c_void) {
    crate::screens::ui_objects::ui_post(0x430, null_mut(), null_mut());
}

/// `kThreadMessageQuit` and the pre-loader's messages.
const MESSAGE_QUIT: u32 = 0x401;
const MESSAGE_LOAD_GAME: u32 = 0x402;
const MESSAGE_LOAD_CLASS: u32 = 0x404;
const MESSAGE_START_QUEUEING: u32 = 0x407;
const MESSAGE_FLUSH_QUEUE: u32 = 0x408;
const MESSAGE_UNLOAD_CLASS: u32 = 0x409;
const MESSAGE_LOAD_TECHNOLOGY: u32 = 0x40a;
const MESSAGE_UNLOAD_TECHNOLOGY: u32 = 0x40b;
const MESSAGE_QUEUE_DONE: u32 = 0x40c;
/// `kSlotNone`
const SLOT_NONE: u8 = 0xff;
/// `PLAT_PRIORITY_ABOVE_NORMAL`
const PRIORITY_ABOVE_NORMAL: i32 = 1;
/// `kFPPrecision53`.
const FP_PRECISION_53: u32 = ee_base::lle_enums::UMFloatingPointPrecision::kFPPrecision53 as u32;

/// The pre-loader's state that was its `mQuit`, `mQueueing` and `mQueue`.
struct State {
    quit: bool,
    queueing: bool,
    queue: Vec<(u32, usize, usize)>,
}

static STATE: Mutex<State> = Mutex::new(State { quit: false, queueing: false, queue: Vec::new() });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `HandleMessage`: quit, queueing on and the flush, a unit class's or a technology's media (un)loaded, the game
/// loaded, the queue's end reported.
fn handle_message(p: P, message: u32, parameter1: usize, parameter2: usize) {
    match message {
        MESSAGE_QUIT => state().quit = true,
        MESSAGE_START_QUEUEING => state().queueing = true,
        MESSAGE_FLUSH_QUEUE => flush_queue(p),
        MESSAGE_LOAD_CLASS | MESSAGE_UNLOAD_CLASS => {
            let player = crate::gamecpp::records::g_player(parameter1 as isize as usize);
            if player != 0 {
                // `gUnitClassTable[parameter2]`
                // SAFETY: the pre-loader's read of the class table (the classes live for the game)
                let token = crate::gamecpp::records::world_read();
                let class = ee_sim::world::ClassView::by_index(&token, parameter2 as isize as usize)
                    .map_or(0, |c| c.handle() as P);
                drop(token);
                if class != 0 {
                    let unit_type = crate::gamecpp::records::uc(class).mUnitType as i64;
                    if message == MESSAGE_LOAD_CLASS {
                        player_media(player, unit_type, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD);
                        player_media(
                            player,
                            unit_type,
                            ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS,
                        );
                    } else {
                        player_media(player, unit_type, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD);
                        player_media(
                            player,
                            unit_type,
                            ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS,
                        );
                    }
                }
            }
        }
        MESSAGE_LOAD_TECHNOLOGY | MESSAGE_UNLOAD_TECHNOLOGY => {
            let player = crate::gamecpp::records::g_player(parameter1 as isize as usize);
            if player != 0 {
                let node = crate::tech_tree::objects::get(
                    crate::tech_tree::objects::player_tree(player),
                    parameter2 as isize as i32,
                );
                if node != 0 {
                    crate::tech_tree::objects::ee_gamecpp_tech_obj_media(
                        node as *mut std::ffi::c_void,
                        player as *mut std::ffi::c_void,
                        message == MESSAGE_LOAD_TECHNOLOGY,
                    );
                }
            }
        }
        MESSAGE_LOAD_GAME => load_game(p, parameter1 != 0, parameter2 != 0),
        MESSAGE_QUEUE_DONE => event_set(p, 2),
        _ => {}
    }
}

/// `LoadGame`: the game world built from the current game options with the load progress, then loaded reported to
/// the host; on failure the game exits and shows the error.
fn load_game(p: P, skip_game_media: bool, clear_world: bool) {
    let mut error = ee_base::ustring::EeUWideStringObj::new();
    // SAFETY: `gWorld.mLobbyOptions` is live; the pre-loader's thread is live (this runs on it)
    let (options, priority) = unsafe {
        let options =
            crate::gamecpp::global_objects::new_game_options_copy(crate::gamecpp::records::lobby_options_ptr());
        let priority = ee_ts_thread_priority(thread(p));
        ee_ts_thread_set_priority(thread(p), PRIORITY_ABOVE_NORMAL);
        (options, priority)
    };
    crate::screens::ui_objects::ui_set_load_progress(0.0);
    crate::screens::ui_objects::ui_set_loading_text(IDS_LOADING_GLOBAL_MEDIA);
    if !skip_game_media {
        crate::gamecpp::startup::ee_gamecpp_startup_load_media();
    }
    let load_type = crate::gamecpp::records::lobby_options().mLoadType as i64;
    let saved = load_type == 4 || load_type == 1 || load_type == 2;
    if saved {
        crate::gamecpp::records::g_fields().mLoadingSavedGame = true;
    }
    let state = crate::gamecpp::global_objects::gGameState.as_mut_ptr().cast();
    let created = crate::gamecpp::state::ee_gamecpp_state_create(
        state,
        options as *mut c_void,
        core::ptr::from_mut(&mut error).cast(),
    );
    if created {
        if clear_world {
            // `gGraphics->PostReleaseScene()`
            #[cfg(not(test))]
            // SAFETY: gGraphics, set for the game's whole run
            unsafe {
                crate::rts::graphics::post(globals::get!(gGraphics), 0x504, 0, 0);
            }
            crate::gamecpp::render_to::ee_gamecpp_gfx_post_50a_and_wait(globals::get!(gGraphics));
            crate::sim_driver::sim_host::world_lock(crate::sim_driver::host::EE_SIM_DRIVER_WRITE_LOCK);
            crate::gamecpp::world::clear_g_world();
            crate::physics::ee_physics_clear_server_messages(globals::get!(gPhysics));
            crate::sim_driver::sim_host::world_lock(crate::sim_driver::host::EE_SIM_DRIVER_WRITE_UNLOCK);
        }
        crate::screens::ui_objects::ui_set_load_progress(0.6);
        crate::screens::ui_objects::ui_set_loading_text(IDS_POPULATING_WORLD);
        crate::gamecpp::world::ee_gamecpp_world_start_game(
            crate::gamecpp::global_objects::gWorld.as_mut_ptr().cast(),
            crate::gamecpp::global_objects::gGameState.as_mut_ptr().cast(),
            false,
        );
        crate::screens::ui_objects::ui_resume_graphics();
    }
    crate::gamecpp::state::ee_gamecpp_state_reset(state);
    if saved {
        crate::gamecpp::records::g_fields().mLoadingSavedGame = false;
    }
    if created {
        let net = crate::gamecpp::net::global();
        if net.get(ee_net::net::ffi_comms::EeNetCommsField::IsMultiplayerSession) == 0 {
            crate::screens::ui_objects::ui_set_loading_text(IDS_LOADING_COMPLETE);
        } else {
            crate::screens::ui_objects::ui_set_loading_text(IDS_WAITING_FOR_PLAYERS);
        }
        crate::screens::ui_objects::ui_set_load_progress(1.0);
        // kMessageStartLoadingResponse {the client's send-to slot (the server's 0xfe), the local player's id, 0}
        let slot = if net.is_client() {
            ee_net::net::ffi_client::ee_net_cl_my_send_to_slot(crate::gamecpp::net::global().client) as i64
        } else {
            0xfe
        };
        let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
        let id = crate::gamecpp::h(crate::gamecpp::O::RoPlayerId, player, &[]);
        let values = [slot, id, 0].map(crate::gamecpp::mrecord::EeGamecppMrValue::integer);
        let response = crate::gamecpp::mrecord::new_record(
            ee_sim::message_ids::EEMessageID::kMessageStartLoadingResponse as u8,
            &values,
        );
        net.local_input(response as *mut c_void, SLOT_NONE);
        if net.is_client() {
            crate::gamecpp::session_objs::with_client_tail(
                crate::gamecpp::globals::get!(gCommunications) as usize,
                |t| t.mHasLoaded = true,
            );
        }
    } else {
        crate::gamecpp::utilities::ee_gamecpp_exit_game();
        crate::gamecpp::server_direct::error_display_at(
            crate::gamecpp::globals::get!(gUIManager),
            0,
            core::ptr::from_ref(&error).cast(),
            null_mut(),
            Some(load_game_error_done),
            None,
            true,
        );
    }
    // SAFETY: live thread; local error string; `options` allocated by `new_game_options_copy` above
    unsafe {
        ee_ts_thread_set_priority(thread(p), priority);
        error.free();
        crate::gamecpp::global_objects::delete_game_options(options);
    }
}

/// `FlushQueue`: queueing off, every queued message handled in order, the queue emptied.
fn flush_queue(p: P) {
    let queue = {
        let mut s = state();
        s.queueing = false;
        std::mem::take(&mut s.queue)
    };
    for (message, parameter1, parameter2) in queue {
        handle_message(p, message, parameter1, parameter2);
    }
}

/// `QueueMessage`: a message held for later; the flush message handles the queue now.
fn queue_message(p: P, message: u32, parameter1: usize, parameter2: usize) {
    if message == MESSAGE_FLUSH_QUEUE {
        flush_queue(p);
    } else {
        state().queue.push((message, parameter1, parameter2));
    }
}

/// One `Receive` of the thread: its result, the message and the two parameters.
fn receive(p: P) -> (i64, u32, usize, usize) {
    let mut message: u32 = 0;
    let mut parameter1: *mut c_void = null_mut();
    let mut parameter2: *mut c_void = null_mut();
    // SAFETY: the pre-loader's live thread; the three outs are locals
    let result = unsafe { ee_ts_thread_receive(thread(p), &mut message, &mut parameter1, &mut parameter2) } as i64;
    (result, message, parameter1 as usize, parameter2 as usize)
}

/// `Main`: the thread drains its messages (queueing or handling each, 1 ms apart) until told to quit.
pub extern "C" fn ee_preload_main(p: *mut c_void) -> u32 {
    let p = p as P;
    receive(p);
    event_set(p, 0);
    fp::ee_util_fp_set_precision(FP_PRECISION_53);
    while !state().quit {
        loop {
            let (result, message, parameter1, parameter2) = receive(p);
            if fp::ee_util_fp_precision() != FP_PRECISION_53 {
                fp::ee_util_fp_set_precision(FP_PRECISION_53);
            }
            if fp::ee_util_fp_rounding() != 0 {
                fp::ee_util_fp_set_rounding(0);
            }
            if result == 0 {
                if state().queueing {
                    queue_message(p, message, parameter1, parameter2);
                } else {
                    handle_message(p, message, parameter1, parameter2);
                }
            }
            ee_base::plat_core::time::PlatSleep(1);
            if result != 0 {
                break;
            }
        }
    }
    event_set(p, 1);
    0
}

pub fn ee_preload_start_queueing() {
    state().queueing = true;
}

/// The pre-loader made (`fresh`) or destroyed: the flags cleared, the queued messages dropped.
/// The constructor's body: the three events, the queue reset, the thread made at `priority` and waited for, then
/// named.
pub fn ee_preload_construct(p: *mut c_void, priority: i32) {
    let p = p as P;
    let verify = |ok: bool, line: i64| crate::gamecpp::gameops_direct::verify(0, &[i64::from(ok), line], &[]);
    for (which, line) in [(0, 55), (1, 56), (2, 57)] {
        // `TSScheduler::CreateEvent(event) == keseOK`
        // SAFETY: the event's slot in the live pre-loader
        let made = unsafe { ee_ts_event_new(core::ptr::from_mut(event(p, which)).cast(), true) };
        verify(made == 0, line);
    }
    ee_preload_reset();
    // `TSScheduler::CreateThread(mThread, EEDataPreLoading::Main, this) == keseOK`
    // SAFETY: the thread's slot in the live pre-loader; the thread runs `ee_preload_main` over it
    let (made, prio_ok) = unsafe {
        let made = ee_ts_thread_new(
            core::ptr::from_mut(&mut fields(p).mThread).cast(),
            Some(ee_preload_main),
            p as *mut c_void,
            0,
            false,
        );
        (made, ee_ts_thread_set_priority(thread(p), priority) == 0)
    };
    verify(made == 0, 65);
    verify(prio_ok, 66);
    event_wait(p, 0);
    // `mThread->SetName(gDataPreLoadingThreadName)` (a UString global: its handle)
    // SAFETY: the global's storage holds the constructed UString's handle; the thread is live
    unsafe {
        let name = &*(core::ptr::addr_of!(crate::gamecpp::global_objects::gDataPreLoadingThreadName)
            as *const ee_base::ustring::EeUStringObj);
        ee_ts_thread_set_name(thread(p), name.string());
    }
}

/// The destructor's body: the events destroyed, the queue reset, the thread destroyed.
pub fn ee_preload_destruct(p: *mut c_void) {
    let p = p as P;
    ee_preload_reset();
    // SAFETY: the pre-loader's events and thread (NULL is ignored)
    unsafe {
        for which in 0..3 {
            ee_ts_event_free((*event(p, which)).cast());
        }
        ee_ts_thread_free(fields(p).mThread.cast());
    }
}

pub fn ee_preload_reset() {
    let mut s = state();
    s.quit = false;
    s.queueing = false;
    s.queue.clear();
}

/// `WaitForMessageQueue`: waits until the thread has handled every message posted so far -> the post's result.
pub fn ee_preload_wait_for_queue(p: *mut c_void) -> i64 {
    let p = p as P;
    // SAFETY: the pre-loader's live thread
    let result = unsafe { ee_ts_thread_post(thread(p), MESSAGE_QUEUE_DONE, null_mut(), null_mut(), true) } as i64;
    if result == 0 {
        event_wait(p, 2);
        event_clear(p, 2);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_texts_are_the_resource_strings() {
        let text = |id: i32| ee_base::util::strings::resource_string(id as u16).unwrap();
        assert!(text(IDS_LOADING_GLOBAL_MEDIA).starts_with("Loading Global Media"));
        assert!(text(IDS_POPULATING_WORLD).starts_with("Populating World"));
        assert!(text(IDS_LOADING_COMPLETE).starts_with("Loading Complete"));
        assert!(text(IDS_WAITING_FOR_PLAYERS).starts_with("Waiting for players"));
    }

    /// One test: the state is the process's (tests run in parallel).
    #[test]
    fn queueing_holds_messages_and_quit_touches_no_cpp() {
        ee_preload_reset();
        ee_preload_start_queueing();
        assert!(state().queueing);
        queue_message(0, 0x500, 1, 2);
        assert_eq!(state().queue, vec![(0x500, 1, 2)]);
        ee_preload_reset();
        assert!(state().queue.is_empty() && !state().queueing && !state().quit);
        handle_message(0, 0x555, 0, 0);
        handle_message(0, MESSAGE_QUIT, 0, 0);
        assert!(state().quit);
        ee_preload_reset();
    }
}
