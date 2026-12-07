//! The mouse-pointer thread (was the C++ class `RTSMousePointer`, `src/RTS Engine/Graphics/RTSMousePointer.cpp`,
//! RTTI RTSMousePointer, vtable 0x441c8c; LLE round 8 moved its bodies, game headers round 8 the class): the pointer
//! drawn straight to the screen while the graphics thread does not draw it, its construction, teardown and messages.
//!
//! The object is Rust's ([`Pointer`], in `gMousePointer`'s storage, gamecpp globals.rs); the thread and the events are
//! Rust objects (ee_base ts). The C++ calls left (the thread's name, the mouse and the window) are one-statement
//! shims of `RTSMouse.cpp` ([`PointerCpp`]).

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[cfg(not(test))]
use ee_base::math::types::Ge2DPoint;

/// The pointer thread's object (were `RTSMousePointer`'s members, the vtable pointer's 0x20 bytes).
pub struct Pointer {
    /// +0x08 the thread (a `TSThread`)
    pub thread: AtomicUsize,
    /// +0x0c the thread's start event
    pub created: Option<Box<ee_base::ts::EeTsEvent>>,
    /// +0x10 the thread's end event
    pub done: Option<Box<ee_base::ts::EeTsEvent>>,
    /// +0x04 the surface the pointer is drawn on (a `GESurface*`, message 0x405)
    pub surface: AtomicUsize,
    /// +0x14 the `RTSMouse*`
    pub mouse: usize,
    /// +0x18 the `GEWindow*`
    pub window: usize,
    /// +0x1c drawing enabled (volatile in the original)
    pub shown: AtomicBool,
    /// +0x1d message 0x401: the thread ends
    pub quit: AtomicBool,
}

impl Pointer {
    /// Hidden with no surface, no thread yet.
    pub fn new(mouse: usize, window: usize) -> Self {
        Pointer {
            thread: AtomicUsize::new(0),
            created: None,
            done: None,
            surface: AtomicUsize::new(0),
            mouse,
            window,
            shown: AtomicBool::new(false),
            quit: AtomicBool::new(false),
        }
    }
}

#[cfg(not(test))]
const OK: i32 = 0;
const MESSAGE_QUIT: u32 = 0x401;

#[cfg(not(test))]
fn verify(ok: bool, line: u32, expression: &'static [u8]) {
    if !ok {
        ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Graphics\\RTSMousePointer.cpp", line, expression);
    }
}

/// `RTSMousePointer::RTSMousePointer`: the events, the thread (waited for).
#[cfg(not(test))]
pub fn construct(pointer: &mut Pointer, priority: i32) {
    let r = match ee_base::ts::EeTsEvent::create(&ee_base::ts::PlatHost, true) {
        Ok(ev) => {
            pointer.created = Some(ev);
            OK
        }
        Err(code) => code,
    };
    verify(r == OK, 44, b"TSScheduler::CreateEvent(this->mThreadCreated) == keseOK");
    let r = match ee_base::ts::EeTsEvent::create(&ee_base::ts::PlatHost, true) {
        Ok(ev) => {
            pointer.done = Some(ev);
            OK
        }
        Err(code) => code,
    };
    verify(r == OK, 45, b"TSScheduler::CreateEvent(this->mThreadDone) == keseOK");
    let mut raw: *mut ee_base::ts::EeTsThread = core::ptr::null_mut();
    let param = core::ptr::from_mut(pointer) as usize;
    let r = ee_base::ts::SCHEDULER.create_rust_thread_into(
        &ee_base::ts::PlatHost,
        &mut raw,
        ffi::ee_rts_mouse_pointer_main,
        param as *mut c_void,
        0,
        false,
    );
    let thread: *mut c_void = raw.cast();
    pointer.thread.store(thread as usize, Ordering::Release);
    verify(r == OK, 54, b"TSScheduler::CreateThread(this->mThread, RTSMousePointer::Main, (void*)this) == keseOK");
    let r = thread_ref(thread).set_priority(&ee_base::ts::PlatHost, priority);
    verify(r == OK, 55, b"this->mThread->SetPriority(inThreadPriority) == keseOK");
    if let Some(ev) = pointer.created.as_deref() {
        ev.wait(&ee_base::ts::PlatHost, u32::MAX);
    }
    thread_ref(thread).set_name(crate::rts::ge_direct::pointer_thread_name_str().as_bytes());
}

/// `RTSMousePointer::~RTSMousePointer`: the events and the thread.
#[cfg(not(test))]
pub fn destruct(pointer: &mut Pointer) {
    if let Some(ev) = pointer.created.take() {
        ev.destroy(&ee_base::ts::PlatHost);
    }
    if let Some(ev) = pointer.done.take() {
        ev.destroy(&ee_base::ts::PlatHost);
    }
    ee_base::ts::SCHEDULER.destroy_thread(&ee_base::ts::PlatHost, pointer.thread.load(Ordering::Acquire) as *mut _);
}

/// `RTSMousePointer::Main`: while shown with a surface, the input mouse updated and, when the pointer moved, the
/// pointer redrawn (restore, save, draw: at the window's client origin unless full screen); every 25 ms.
#[cfg(not(test))]
pub fn main_loop(me: &Pointer) -> u32 {
    use crate::rts::ge_direct as gd;
    let mut last = Ge2DPoint { x: -1.0, y: -1.0 };
    if let Some(ev) = me.created.as_deref() {
        ev.set(&ee_base::ts::PlatHost);
    }
    ee_base::util::ee_util_fp_set_precision(0x10000);
    while !me.quit.load(Ordering::Acquire) {
        let mut thread_addr = me.thread.load(Ordering::Acquire);
        while thread_addr == 0 {
            if me.quit.load(Ordering::Acquire) {
                return 0;
            }
            core::hint::spin_loop();
            thread_addr = me.thread.load(Ordering::Acquire);
        }
        let thread = thread_addr as *mut c_void;
        let (r, taken) = thread_ref(thread).receive(&ee_base::ts::PlatHost, &ee_base::ts::SCHEDULER);
        if ee_base::util::ee_util_fp_precision() != 0x10000 {
            ee_base::util::ee_util_fp_set_precision(0x10000);
        }
        if ee_base::util::ee_util_fp_rounding() != 0 {
            ee_base::util::ee_util_fp_set_rounding(0);
        }
        if r == OK {
            if let Some(m) = taken {
                handle_message(me, m.message, m.parameter1 as usize);
            }
        }
        let surface = me.surface.load(Ordering::Acquire);
        if me.shown.load(Ordering::Acquire) && !me.quit.load(Ordering::Acquire) && surface != 0 {
            // the input mouse (RTSGetInputMouse, the game's gMouse) updated under its lock
            gd::mouse_input_enter();
            gd::mouse_refresh_xy();
            gd::mouse_update();
            gd::mouse_input_leave();
            let mut position = Ge2DPoint { x: 0.0, y: 0.0 };
            gd::mouse_position(me.mouse, &mut position);
            if position != last {
                gd::mouse_begin_frame(me.mouse);
                last = position;
                let mut origin = Ge2DPoint { x: 0.0, y: 0.0 };
                if !gd::full_screen(surface) {
                    gd::client_origin(me.window, &mut origin);
                }
                gd::mouse_restore_at(me.mouse, surface, &origin);
                gd::mouse_save_at(me.mouse, surface, &origin);
                gd::mouse_draw_at(me.mouse, surface, &origin);
                gd::mouse_end_frame(me.mouse);
            }
        }
        ee_base::plat_core::time::PlatSleep(0x19);
    }
    if let Some(ev) = me.done.as_deref() {
        ev.set(&ee_base::ts::PlatHost);
    }
    0
}

/// `RTSMousePointer::HandleMessage`: quit, hide (0x402), show (0x404), the surface to draw on (0x405).
pub fn handle_message(pointer: &Pointer, message: u32, first: usize) {
    match message {
        MESSAGE_QUIT => pointer.quit.store(true, Ordering::Release),
        0x402 => pointer.shown.store(false, Ordering::Release),
        0x404 => pointer.shown.store(true, Ordering::Release),
        0x405 => pointer.surface.store(first, Ordering::Release),
        _ => {}
    }
}

/// The live pointer (`gMousePointer`), or NULL.
fn current() -> *mut Pointer {
    crate::gamecpp::globals::get!(gMousePointer).cast()
}

/// The live pointer reference (callers require `exists()`).
fn current_ref() -> &'static Pointer {
    // SAFETY: `gMousePointer` is live while the pointer thread exists
    unsafe { &*current() }
}

/// `gMousePointer != NULL`.
pub fn exists() -> bool {
    !current().is_null()
}

fn thread_ref(thread: *mut c_void) -> &'static ee_base::ts::EeTsThread {
    // SAFETY: live thread created by `thread_new`
    unsafe { &*(thread as *const ee_base::ts::EeTsThread) }
}

/// `gMousePointer->mThread->Post(message, first, NULL, true)`.
pub fn post(message: u32, first: *mut c_void) {
    let thread = current_ref().thread.load(Ordering::Acquire) as *mut c_void;
    thread_ref(thread).post(&ee_base::ts::PlatHost, message, first, core::ptr::null_mut(), true);
}

/// `gMousePointer->mThread->Post(message, NULL, NULL, true)`.
pub fn post_message(message: u32) {
    post(message, core::ptr::null_mut())
}

/// `gMousePointer->mIsShown`.
pub fn shown() -> bool {
    current_ref().shown.load(Ordering::Acquire)
}

/// The thread's Shutdown: the quit message posted, its end awaited.
pub fn shutdown() {
    let pointer = current_ref();
    let thread = pointer.thread.load(Ordering::Acquire) as *mut c_void;
    let done = pointer.done.as_deref().map_or(core::ptr::null_mut(), |e| core::ptr::from_ref(e).cast_mut().cast());
    // SAFETY: the live pointer's thread and end event
    unsafe { crate::gamecpp::startup::ee_gamecpp_startup_quit_thread(thread, done) };
}

/// `new RTSMousePointer(gMouse, gGameWindow, 0)` into `gMousePointer`.
#[cfg(not(test))]
pub fn create() {
    use crate::gamecpp::globals::{get, set};
    let pointer = Box::into_raw(Box::new(Pointer::new(get!(gMouse) as usize, get!(gGameWindow) as usize)));
    // SAFETY: the new object at its final address
    construct(unsafe { &mut *pointer }, 0);
    set!(gMousePointer, pointer.cast());
}

/// `delete std::exchange(gMousePointer, nullptr)` (after [`shutdown`]).
#[cfg(not(test))]
pub fn delete() {
    let pointer = current();
    crate::gamecpp::globals::set!(gMousePointer, core::ptr::null_mut());
    // SAFETY: the object create made, its thread ended
    let mut boxed = unsafe { Box::from_raw(pointer) };
    destruct(&mut boxed);
}

/// The tests run no C++ (and make no thread).
#[cfg(test)]
pub fn create() {
    panic!("no mouse pointer thread in the tests")
}

/// The tests run no C++.
#[cfg(test)]
pub fn delete() {
    panic!("no mouse pointer thread in the tests")
}

/// `gMousePointer->mThread->Post(message, surface, NULL, true)` (the C++ callers that pass the primary surface).
pub fn ee_rts_mouse_pointer_post(message: u32, surface: *mut c_void) {
    post(message, surface)
}

#[cfg(not(test))]
mod ffi {
    use super::*;

    /// `RTSMousePointer::Main` (the thread's function).
    ///
    /// # Safety
    /// `pointer` is the live object.
    pub unsafe fn ee_rts_mouse_pointer_main(pointer: *mut c_void) -> u32 {
        // SAFETY: `pointer` is the live `Pointer` passed by `construct`
        main_loop(unsafe { &*(pointer as *const Pointer) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_show_hide_quit_and_set_the_surface() {
        let pointer = Pointer::new(1, 2);
        handle_message(&pointer, 0x404, 0);
        assert!(pointer.shown.load(Ordering::Relaxed));
        handle_message(&pointer, 0x402, 0);
        assert!(!pointer.shown.load(Ordering::Relaxed));
        handle_message(&pointer, 0x405, 0x33);
        assert_eq!(pointer.surface.load(Ordering::Relaxed), 0x33);
        assert!(!pointer.quit.load(Ordering::Relaxed));
        handle_message(&pointer, 0x401, 0);
        assert!(pointer.quit.load(Ordering::Relaxed));
    }
}
