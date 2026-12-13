//! The data pre-loading thread's queue and media loader. The scheduler owns the
//! worker registration. The preloader and its waiters share its events. The
//! opaque gDataPreLoading value identifies the active worker but is never read
//! as a pointer to a mutable record.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ee_base::ts::{EeTsThread, PlatHost, ScopedEvent, SCHEDULER};
use ee_base::util::fp;

use crate::gamecpp::globals;

struct Preloader {
    thread: Arc<EeTsThread>,
    created: ScopedEvent,
    done: ScopedEvent,
    queue_done: ScopedEvent,
    stopping: AtomicBool,
}

static WORKER: Mutex<Option<Arc<Preloader>>> = Mutex::new(None);

fn worker() -> Option<Arc<Preloader>> {
    WORKER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn post(message: u32, first: usize, second: usize) {
    let slot = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(loader) = slot.as_ref().filter(|loader| !loader.stopping.load(Ordering::Relaxed)) {
        loader.thread.post(&PlatHost, message, first as *mut c_void, second as *mut c_void, true);
    }
}

pub(crate) fn shutdown() {
    let loader = {
        let slot = WORKER.lock().unwrap_or_else(|e| e.into_inner());
        let Some(loader) = slot.as_ref() else { return };
        if !loader.stopping.swap(true, Ordering::Relaxed) {
            loader.thread.post(&PlatHost, MESSAGE_QUIT, null_mut(), null_mut(), true);
        }
        Arc::clone(loader)
    };
    loader.done.wait(&PlatHost, WAIT_INFINITE);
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
fn load_game_error_done(_: &[u8]) {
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
fn handle_message(message: u32, parameter1: usize, parameter2: usize) {
    match message {
        MESSAGE_QUIT => state().quit = true,
        MESSAGE_START_QUEUEING => state().queueing = true,
        MESSAGE_FLUSH_QUEUE => flush_queue(),
        MESSAGE_LOAD_CLASS | MESSAGE_UNLOAD_CLASS => {
            crate::gamecpp::world_write_lock(true);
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
            crate::gamecpp::world_write_lock(false);
        }
        MESSAGE_LOAD_TECHNOLOGY | MESSAGE_UNLOAD_TECHNOLOGY => {
            crate::gamecpp::world_write_lock(true);
            let player = crate::gamecpp::records::g_player(parameter1 as isize as usize);
            if player != 0 {
                let node = crate::tech_tree::objects::get(
                    crate::tech_tree::objects::player_tree(player),
                    parameter2 as isize as i32,
                );
                if let Some(node) = node {
                    crate::tech_tree::objects::ee_gamecpp_tech_obj_media(
                        node,
                        player as *mut std::ffi::c_void,
                        message == MESSAGE_LOAD_TECHNOLOGY,
                    );
                }
            }
            crate::gamecpp::world_write_lock(false);
        }
        MESSAGE_LOAD_GAME => {
            if let Some(loader) = worker() {
                load_game(&loader.thread, parameter1 != 0, parameter2 != 0);
            }
        }
        MESSAGE_QUEUE_DONE => {
            if let Some(loader) = worker() {
                loader.queue_done.set(&PlatHost);
            }
        }
        _ => {}
    }
}

/// `LoadGame`: the game world built from the current game options with the load progress, then loaded reported to
/// the host; on failure the game exits and shows the error.
fn load_game(thread: &EeTsThread, skip_game_media: bool, clear_world: bool) {
    let error = crate::gamecpp::wstr::WStr::new();
    let options = crate::gamecpp::global_objects::copy_lobby_options();
    let options = crate::gamecpp::OwnedPtr::new(options, crate::gamecpp::global_objects::delete_game_options);
    let priority = thread.priority(&PlatHost);
    thread.set_priority(&PlatHost, PRIORITY_ABOVE_NORMAL);
    // TEST ONLY: the fixture's start hold (the loading screen as it opens: no progress, no status yet)
    #[cfg(feature = "test_profile")]
    crate::fixture::scene::wait_load_hold(crate::fixture::scene::LoadPoint::Start);
    crate::screens::ui_objects::ui_set_load_progress(0.0);
    crate::screens::ui_objects::ui_set_loading_text(IDS_LOADING_GLOBAL_MEDIA);
    if !skip_game_media {
        crate::gamecpp::with_world_read_lock(crate::gamecpp::startup::ee_gamecpp_startup_load_media);
    }
    crate::gamecpp::world_write_lock(true);
    let load_type = crate::gamecpp::records::lobby_options().mLoadType as i64;
    let saved = load_type == 4 || load_type == 1 || load_type == 2;
    if saved {
        crate::gamecpp::records::g_fields().mLoadingSavedGame = true;
    }
    let state = crate::gamecpp::global_objects::gGameState.as_mut_ptr().cast();
    let created =
        crate::gamecpp::state::ee_gamecpp_state_create(state, options.0 as *mut c_void, error.0 as *mut c_void);
    crate::gamecpp::world_write_lock(false);
    if created {
        if clear_world {
            // `gGraphics->PostReleaseScene()`
            #[cfg(not(test))]
            crate::gamecpp::scenario_host::graphics_post(0x504, 0);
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
    crate::gamecpp::world_write_lock(true);
    crate::gamecpp::state::ee_gamecpp_state_reset(state);
    if saved {
        crate::gamecpp::records::g_fields().mLoadingSavedGame = false;
    }
    crate::gamecpp::world_write_lock(false);
    if created {
        let net = crate::gamecpp::net::global();
        if net.get(ee_net::net::ffi_comms::EeNetCommsField::IsMultiplayerSession) == 0 {
            crate::screens::ui_objects::ui_set_loading_text(IDS_LOADING_COMPLETE);
        } else {
            crate::screens::ui_objects::ui_set_loading_text(IDS_WAITING_FOR_PLAYERS);
        }
        crate::screens::ui_objects::ui_set_load_progress(1.0);
        // TEST ONLY: the fixture's load hold (every end on its loading screen, loaded, before it tells the server)
        #[cfg(feature = "test_profile")]
        crate::fixture::scene::wait_load_hold(crate::fixture::scene::LoadPoint::Loaded);
        // kMessageStartLoadingResponse {the client's send-to slot (the server's 0xfe), the local player's id, 0}
        let slot = if net.is_client() {
            ee_net::net::ffi_client::ee_net_cl_my_send_to_slot(crate::gamecpp::net::global().client) as i64
        } else {
            0xfe
        };
        let id = crate::gamecpp::with_world_read_lock(|| {
            let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
            crate::gamecpp::player_id(player)
        });
        let values = [slot, id, 0].map(crate::gamecpp::mrecord::EeGamecppMrValue::integer);
        let response = crate::gamecpp::mrecord::new_record(
            ee_sim::message_ids::EEMessageID::kMessageStartLoadingResponse as u8,
            &values,
        );
        net.local_input(response, SLOT_NONE);
        if net.is_client() {
            crate::gamecpp::session_objs::with_client_tail(
                crate::gamecpp::globals::get!(gCommunications) as usize,
                |t| t.mHasLoaded = true,
            );
        }
    } else {
        crate::gamecpp::utilities::ee_gamecpp_exit_game();
        crate::gamecpp::server_direct::error_display(
            &crate::gamecpp::wstr::bytes(error.0),
            Some(load_game_error_done),
            true,
        );
    }
    thread.set_priority(&PlatHost, priority);
    drop(error);
    drop(options);
}

/// `FlushQueue`: queueing off, every queued message handled in order, the queue emptied.
fn flush_queue() {
    let queue = {
        let mut s = state();
        s.queueing = false;
        std::mem::take(&mut s.queue)
    };
    for (message, parameter1, parameter2) in queue {
        handle_message(message, parameter1, parameter2);
    }
}

/// `QueueMessage`: a message held for later; the flush message handles the queue now.
fn queue_message(message: u32, parameter1: usize, parameter2: usize) {
    if message == MESSAGE_FLUSH_QUEUE {
        flush_queue();
    } else {
        state().queue.push((message, parameter1, parameter2));
    }
}

/// One `Receive` of the thread: its result, the message and the two parameters.
fn receive(thread: &EeTsThread) -> (i64, u32, usize, usize) {
    let (result, taken) = thread.receive(&PlatHost, &SCHEDULER);
    match taken {
        Some(m) => (result as i64, m.message, m.parameter1 as usize, m.parameter2 as usize),
        None => (result as i64, 0, 0, 0),
    }
}

/// `Main`: the thread drains its messages (queueing or handling each, 1 ms apart) until told to quit.
fn ee_preload_main(_: *mut c_void) -> u32 {
    let Some(loader) = worker() else { return 0 };
    receive(&loader.thread);
    loader.created.set(&PlatHost);
    fp::ee_util_fp_set_precision(FP_PRECISION_53);
    while !state().quit {
        loop {
            let (result, message, parameter1, parameter2) = receive(&loader.thread);
            if fp::ee_util_fp_precision() != FP_PRECISION_53 {
                fp::ee_util_fp_set_precision(FP_PRECISION_53);
            }
            if fp::ee_util_fp_rounding() != 0 {
                fp::ee_util_fp_set_rounding(0);
            }
            if result == 0 {
                if state().queueing {
                    queue_message(message, parameter1, parameter2);
                } else {
                    handle_message(message, parameter1, parameter2);
                }
            }
            ee_base::plat_core::time::PlatSleep(1);
            if result != 0 {
                break;
            }
        }
    }
    loader.done.set(&PlatHost);
    0
}

pub fn ee_preload_start_queueing() {
    state().queueing = true;
}

/// Publish the worker before its first receive. The worker takes the same
/// mutex at startup. No scheduler or event wait holds this mutex.
pub fn ee_preload_construct(priority: i32) -> *mut c_void {
    let verify = |ok: bool, line: i64| crate::gamecpp::gameops_direct::verify(0, &[i64::from(ok), line], &[]);
    let event = |line| {
        let event = ScopedEvent::create(true);
        verify(event.is_ok(), line);
        event
    };
    let Ok(created) = event(55) else { return null_mut() };
    let Ok(done) = event(56) else { return null_mut() };
    let Ok(queue_done) = event(57) else { return null_mut() };
    ee_preload_reset();
    let mut slot = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    let (raw, made) = SCHEDULER.create_rust_thread(&PlatHost, ee_preload_main, null_mut(), 0, false);
    if made != 0 {
        drop(slot);
        SCHEDULER.destroy_thread(&PlatHost, raw);
        verify(false, 65);
        return null_mut();
    }
    let thread = SCHEDULER.lookup(raw).expect("registered preloader");
    let loader = Arc::new(Preloader { thread, created, done, queue_done, stopping: false.into() });
    *slot = Some(Arc::clone(&loader));
    drop(slot);
    verify(loader.thread.set_priority(&PlatHost, priority) == 0, 66);
    loader.created.wait(&PlatHost, WAIT_INFINITE);
    let name: &ee_base::ustring::EeUStringObj = crate::gamecpp::records::at_head_mut(
        core::ptr::addr_of!(crate::gamecpp::global_objects::gDataPreLoadingThreadName) as usize,
        0,
    );
    loader.thread.set_name(name.bytes());
    Arc::as_ptr(&loader).cast_mut().cast()
}

/// Unregister only the preloader that was shut down.
pub fn ee_preload_destruct(p: *mut c_void) {
    let old = WORKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take_if(|loader| Arc::as_ptr(loader).cast_mut().cast::<c_void>() == p);
    if let Some(loader) = old {
        ee_preload_reset();
        SCHEDULER.destroy_thread(&PlatHost, Arc::as_ptr(&loader.thread).cast_mut());
    }
}

pub fn ee_preload_reset() {
    let mut s = state();
    s.quit = false;
    s.queueing = false;
    s.queue.clear();
}

/// `WaitForMessageQueue`: waits until the thread has handled every message posted so far -> the post's result.
///
/// If the calling thread currently holds [`crate::sim_world::WorldCell`]'s write lock (as `leave_map` and
/// `reload_saved_game` do after pausing graphics and physics), temporarily releases it while waiting so queued
/// class/tech media messages on the pre-loader thread can acquire [`crate::sim_world::WorldCell`] without deadlocking.
pub fn ee_preload_wait_for_queue(p: *mut c_void) -> i64 {
    let Some(loader) = worker().filter(|loader| Arc::as_ptr(loader).cast_mut().cast::<c_void>() == p) else {
        return ee_base::ts::EE_TS_NOT_FOUND as i64;
    };
    let (reads, writes) = crate::sim_world::held_depths();
    let suspend_write = writes > 0 && reads == 0;
    if suspend_write {
        crate::sim_world::write_unlock();
    }
    // Serialize admission with quit, without holding the registry while waiting.
    let result = {
        let slot = WORKER.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|active| Arc::ptr_eq(active, &loader)) && !loader.stopping.load(Ordering::Relaxed)
        {
            loader.thread.post(&PlatHost, MESSAGE_QUEUE_DONE, null_mut(), null_mut(), true) as i64
        } else {
            ee_base::ts::EE_TS_NOT_FOUND as i64
        }
    };
    if result == 0 {
        let ev = &loader.queue_done;
        ev.wait(&PlatHost, WAIT_INFINITE);
        ev.clear(&PlatHost);
    }
    if suspend_write {
        crate::sim_world::write_lock();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_wait_rejects_a_missing_worker_before_releasing_any_locks() {
        assert_eq!(ee_preload_wait_for_queue(null_mut()), ee_base::ts::EE_TS_NOT_FOUND as i64);
    }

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
        queue_message(0x500, 1, 2);
        assert_eq!(state().queue, vec![(0x500, 1, 2)]);
        ee_preload_reset();
        assert!(state().queue.is_empty() && !state().queueing && !state().quit);
        handle_message(0x555, 0, 0);
        handle_message(MESSAGE_QUIT, 0, 0);
        assert!(state().quit);
        ee_preload_reset();
    }
}
