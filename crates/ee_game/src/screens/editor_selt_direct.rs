//! The scenario editor's load thread as a Rust record (UI round 14; was the C++ class `EESELoadThread`, made and
//! deleted by Scenario Editor/EEUIFScenarioEditor.cpp, its members driven by `ee_screenscpp_seltx` cases): the
//! thread's own statements (`EE_SCREENS_SELTX_*`: its events, its thread, its quit flag, its text action), the object
//! made and freed here, and the messages the editor's tabs post to it (were `Post401` .. `Post409`, one
//! `TSThread::Post` each). The bodies stay editor_selt.rs's compositions.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64
#![allow(non_snake_case)]

use core::ffi::c_void;

use ee_base::ts::{self, EeTsEvent, EeTsThread};

use crate::screens::editor_selt::*;

/// `EESELoadThread` (ee/EESELoadThread.h is its C++ view: the layout asserted there).
#[repr(C)]
pub struct EeScreensSeLoadThread {
    /// The editor (the ghost statement reads its mouse location and unit tab).
    pub mEditor: usize,
    pub mThread: *mut EeTsThread,
    pub mThreadCreated: *mut EeTsEvent,
    pub mThreadDone: *mut EeTsEvent,
    pub mMessageQueueDone: *mut EeTsEvent,
    /// The text action (an `EESEAChangeLoadText*`: made in the constructor, released by the destructor).
    pub mChangeLoadText: usize,
    /// The quit flag (Main loops until it is set).
    pub mIsDone: bool,
}

/// `ESVERIFY_AT(ok, line)` with the C++ statement's text.
fn verify(ok: bool, line: u32, expression: &core::ffi::CStr) {
    if !ok {
        ee_base::error::verify_bytes(
            b"C:\\EEX\\Empire Earth\\Scenario Editor\\EEUIFScenarioEditor.cpp",
            line,
            expression.to_bytes(),
        );
    }
}

/// `new EESELoadThread(editor, 0)`.
pub(crate) fn new(editor: usize) -> usize {
    // SAFETY: a record of pointers and a flag: zeros until the constructor's statements fill it
    let t = Box::into_raw(Box::new(unsafe { core::mem::zeroed::<EeScreensSeLoadThread>() }));
    crate::screens::editor_selt_ffi::ee_screens_selt_construct(t as *mut c_void, editor as *mut c_void, 0);
    t as usize
}

/// The editor's load thread's `mThread->Post(message, p1, p2, true)`.
pub(crate) fn post_editor(message: u32, p1: usize, p2: usize) {
    use crate::screens::editor_form::EE_SCREENS_SEFM_LOAD_THREAD;
    post(super::editor_form_ffi::active_handle(EE_SCREENS_SEFM_LOAD_THREAD), message, p1, p2);
}

/// Flush pending work before the scripted editor reads loaded names and tech trees.
pub(crate) fn drain_editor_queue() {
    use crate::screens::editor_form::EE_SCREENS_SEFM_LOAD_THREAD;
    let thread = crate::screens::editor_form_ffi::editor_handle(EE_SCREENS_SEFM_LOAD_THREAD);
    if thread != 0 {
        send(thread, None);
    }
}

pub(crate) fn post(thread: usize, message: u32, p1: usize, p2: usize) {
    send(thread, Some((message, p1, p2)));
}

/// A normal message is asynchronous. A queue barrier waits for all earlier messages.
fn send(thread: usize, message: Option<(u32, usize, usize)>) {
    use crate::screens::editor_ids::EE_SCREENS_SE_LOAD_THREAD_MESSAGE_QUEUE_DONE;
    let (id, p1, p2) = message.unwrap_or((EE_SCREENS_SE_LOAD_THREAD_MESSAGE_QUEUE_DONE as u32, 0, 0));
    // SAFETY: the UI step holds the editor and its load thread alive through the barrier.
    unsafe {
        let t = &*(thread as *const EeScreensSeLoadThread);
        let status = ts::ee_ts_thread_post(t.mThread, id, p1 as *mut c_void, p2 as *mut c_void, true);
        if message.is_none() && status == 0 {
            ts::ee_ts_event_wait(t.mMessageQueueDone, u32::MAX);
            ts::ee_ts_event_clear(t.mMessageQueueDone);
        }
    }
}

/// The thread's own statements (p0 the load thread; were `ee_screenscpp_seltx` cases); None for another statement.
pub(crate) fn answer(op: u32, p: [usize; 3], a: [i64; 4]) -> Option<i64> {
    if op > EE_SCREENS_SELTX_DELETE && op != EE_SCREENS_SELTX_QUEUE_DONE {
        return None;
    }
    // SAFETY: (every arm) p0 the live load thread; its events and thread live between their statements
    unsafe {
        let t = &mut *(p[0] as *mut EeScreensSeLoadThread);
        match op {
            EE_SCREENS_SELTX_SET_DONE => t.mIsDone = a[0] != 0,
            EE_SCREENS_SELTX_SET_EDITOR => t.mEditor = p[1],
            EE_SCREENS_SELTX_CREATE_EVENT_CREATED => verify(
                ts::ee_ts_event_new(&mut t.mThreadCreated, true) == 0,
                80,
                c"TSScheduler::CreateEvent(T(p)->mThreadCreated) == keseOK",
            ),
            EE_SCREENS_SELTX_CREATE_EVENT_DONE => verify(
                ts::ee_ts_event_new(&mut t.mThreadDone, true) == 0,
                81,
                c"TSScheduler::CreateEvent(T(p)->mThreadDone) == keseOK",
            ),
            EE_SCREENS_SELTX_CREATE_EVENT_QUEUE => verify(
                ts::ee_ts_event_new(&mut t.mMessageQueueDone, true) == 0,
                82,
                c"TSScheduler::CreateEvent(T(p)->mMessageQueueDone) == keseOK",
            ),
            EE_SCREENS_SELTX_CREATE_THREAD => {
                unsafe extern "C" fn main(thread: *mut c_void) -> u32 {
                    crate::screens::editor_selt_ffi::ee_screens_selt_main(thread)
                }
                let this = t as *mut EeScreensSeLoadThread as *mut c_void;
                verify(
                    ts::ee_ts_thread_new(&mut t.mThread, Some(main), this, 0, false) == 0,
                    85,
                    c"TSScheduler::CreateThread(T(p)->mThread, EESELoadThread::Main, (void*)T(p)) == keseOK",
                )
            }
            EE_SCREENS_SELTX_SET_PRIORITY => verify(
                ts::ee_ts_thread_set_priority(t.mThread, a[0] as i32 as i32) == 0,
                86,
                c"T(p)->mThread->SetPriority((long)a[0]) == keseOK",
            ),
            EE_SCREENS_SELTX_WAIT_CREATED => {
                ts::ee_ts_event_wait(t.mThreadCreated, 0xFFFF_FFFF);
            }
            // (`gScenarioEditorThreadName`, the C++ global "ScenEdit")
            EE_SCREENS_SELTX_SET_NAME => ts::ee_ts_thread_set_name(t.mThread, c"ScenEdit".as_ptr()),
            EE_SCREENS_SELTX_NEW_LOAD_TEXT => {
                t.mChangeLoadText =
                    crate::screens::editor_seunx_direct::ga_new(crate::screens::game_actions::EE_SCREENS_GA_LOAD_TEXT)
            }
            EE_SCREENS_SELTX_LOAD_TEXT_RELEASE => crate::screens::obj_direct::ref_release(t.mChangeLoadText),
            EE_SCREENS_SELTX_DESTROY_EVENT_CREATED => ts::ee_ts_event_free(t.mThreadCreated),
            EE_SCREENS_SELTX_DESTROY_EVENT_DONE => ts::ee_ts_event_free(t.mThreadDone),
            EE_SCREENS_SELTX_DESTROY_EVENT_QUEUE => ts::ee_ts_event_free(t.mMessageQueueDone),
            EE_SCREENS_SELTX_DESTROY_THREAD => {
                ts::ee_ts_thread_free(t.mThread);
            }
            EE_SCREENS_SELTX_SIGNAL_CREATED => {
                ts::ee_ts_event_set(t.mThreadCreated);
            }
            EE_SCREENS_SELTX_PRIORITY_ABOVE_NORMAL => {
                ts::ee_ts_thread_set_priority(t.mThread, ee_base::plat_sys::constants::PLAT_PRIORITY_ABOVE_NORMAL);
            }
            EE_SCREENS_SELTX_IS_DONE => return Some(t.mIsDone as i64),
            EE_SCREENS_SELTX_RECEIVE => {
                let q = p[2] as *mut *mut c_void;
                return Some(ts::ee_ts_thread_receive(t.mThread, p[1] as *mut u32, q, q.add(1)) as i64);
            }
            EE_SCREENS_SELTX_DELETE => {
                // `delete thread`: the destructor's statements, then the record
                let this = t as *mut EeScreensSeLoadThread;
                crate::screens::editor_selt_ffi::ee_screens_selt_destroy(this as *mut c_void);
                drop(Box::from_raw(this));
            }
            EE_SCREENS_SELTX_QUEUE_DONE => {
                ts::ee_ts_event_set(t.mMessageQueueDone);
            }
            _ => return None,
        }
    }
    Some(0)
}
