//! The mouse-pointer thread (was the C++ class `RTSMousePointer`, `src/RTS Engine/Graphics/RTSMousePointer.cpp`,
//! RTTI RTSMousePointer, vtable 0x441c8c; LLE round 8 moved its bodies, game headers round 8 the class): the pointer
//! drawn straight to the screen while the graphics thread does not draw it, its construction, teardown and messages.
//!
//! The object is Rust's ([`Pointer`], in `gMousePointer`'s storage, gamecpp globals.rs); the thread and the events are
//! Rust objects (ee_base ts). The C++ calls left (the thread's name, the mouse and the window) are one-statement
//! shims of `RTSMouse.cpp` ([`PointerCpp`]).

use core::ffi::{c_char, c_void};
use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ee_base::math::types::Ge2DPoint;

ee_base::cpp_shims! {
    trait PointerCpp;
    fn thread_name() -> *const c_char = crate::rts::ge_direct::pointer_thread_name;
    fn mouse_input_enter() = crate::rts::ge_direct::mouse_input_enter;
    fn mouse_input_leave() = crate::rts::ge_direct::mouse_input_leave;
    fn mouse_refresh_xy() = crate::rts::ge_direct::mouse_refresh_xy;
    fn mouse_update() = crate::rts::ge_direct::mouse_update;
    fn mouse_position(mouse: usize, out: *mut Ge2DPoint) = crate::rts::ge_direct::mouse_position;
    fn full_screen(surface: usize) -> bool = crate::rts::ge_direct::full_screen;
    fn client_origin(window: usize, out: *mut Ge2DPoint) = crate::rts::ge_direct::client_origin;
    fn mouse_begin_frame(mouse: usize) = crate::rts::ge_direct::mouse_begin_frame;
    fn mouse_restore_at(mouse: usize, surface: usize, origin: *const Ge2DPoint) = crate::rts::ge_direct::mouse_restore_at;
    fn mouse_save_at(mouse: usize, surface: usize, origin: *const Ge2DPoint) = crate::rts::ge_direct::mouse_save_at;
    fn mouse_draw_at(mouse: usize, surface: usize, origin: *const Ge2DPoint) = crate::rts::ge_direct::mouse_draw_at;
    fn mouse_end_frame(mouse: usize) = crate::rts::ge_direct::mouse_end_frame;
}

/// The pointer thread's object (were `RTSMousePointer`'s members, the vtable pointer's 0x20 bytes).
pub struct Pointer {
    /// +0x08 the thread (a `TSThread`)
    pub thread: *mut c_void,
    /// +0x0c the thread's start event
    pub created: *mut c_void,
    /// +0x10 the thread's end event
    pub done: *mut c_void,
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
            thread: core::ptr::null_mut(),
            created: core::ptr::null_mut(),
            done: core::ptr::null_mut(),
            surface: AtomicUsize::new(0),
            mouse,
            window,
            shown: AtomicBool::new(false),
            quit: AtomicBool::new(false),
        }
    }
}

/// The platform's calls (Thread System, floating-point control, sleep).
pub trait PointerPlat {
    fn event_new(&mut self, slot: *mut *mut c_void) -> i32;
    fn event_free(&mut self, event: *mut c_void);
    fn event_set(&mut self, event: *mut c_void);
    fn event_wait(&mut self, event: *mut c_void);
    fn thread_new(&mut self, slot: *mut *mut c_void, parameter: usize) -> i32;
    fn thread_free(&mut self, thread: *mut c_void);
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32;
    fn thread_set_name(&mut self, thread: *mut c_void, name: *const c_char);
    fn thread_receive(&mut self, thread: *mut c_void, message: &mut u32, first: &mut usize, second: &mut usize) -> i32;
    fn fp_precision53(&mut self);
    fn fp_check53(&mut self);
    fn sleep(&mut self, milliseconds: u32);
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]);
}

const OK: i32 = 0;
const MESSAGE_QUIT: u32 = 0x401;

/// `RTSMousePointer::RTSMousePointer`: the events, the thread (waited for).
///
/// # Safety
/// `pointer` is the object made by [`Pointer::new`], at its final address (the thread is given it).
pub unsafe fn construct<C: PointerCpp, P: PointerPlat>(c: &mut C, p: &mut P, pointer: *mut Pointer, priority: i32) {
    unsafe {
        let r = p.event_new(addr_of_mut!((*pointer).created));
        p.verify(r == OK, 44, b"TSScheduler::CreateEvent(this->mThreadCreated) == keseOK");
        let r = p.event_new(addr_of_mut!((*pointer).done));
        p.verify(r == OK, 45, b"TSScheduler::CreateEvent(this->mThreadDone) == keseOK");
        let r = p.thread_new(addr_of_mut!((*pointer).thread), pointer as usize);
        p.verify(
            r == OK,
            54,
            b"TSScheduler::CreateThread(this->mThread, RTSMousePointer::Main, (void*)this) == keseOK",
        );
        let thread = core::ptr::read_volatile(addr_of!((*pointer).thread));
        let r = p.thread_set_priority(thread, priority as i32);
        p.verify(r == OK, 55, b"this->mThread->SetPriority(inThreadPriority) == keseOK");
        p.event_wait((*pointer).created);
        p.thread_set_name(thread, c.thread_name());
    }
}

/// `RTSMousePointer::~RTSMousePointer`: the events and the thread.
///
/// # Safety
/// `pointer` is a constructed object whose thread has ended.
pub unsafe fn destruct<P: PointerPlat>(p: &mut P, pointer: *mut Pointer) {
    unsafe {
        p.event_free((*pointer).created);
        p.event_free((*pointer).done);
        p.thread_free((*pointer).thread);
    }
}

/// `RTSMousePointer::Main`: while shown with a surface, the input mouse updated and, when the pointer moved, the
/// pointer redrawn (restore, save, draw: at the window's client origin unless full screen); every 25 ms.
///
/// # Safety
/// `pointer` is the live object.
pub unsafe fn main_loop<C: PointerCpp, P: PointerPlat>(c: &mut C, p: &mut P, pointer: *mut Pointer) -> u32 {
    let mut last = Ge2DPoint { x: -1.0, y: -1.0 };
    let (mut message, mut first, mut second) = (0 as u32, 0usize, 0usize);
    // SAFETY: the caller's live object; its thread, events, mouse and window are not written while it runs
    let me = unsafe { &*pointer };
    p.event_set(me.created);
    p.fp_precision53();
    while !me.quit.load(Ordering::Acquire) {
        // the slot the constructor's thread_new filled (it may still be writing it when the thread starts)
        let thread = unsafe { core::ptr::read_volatile(addr_of!((*pointer).thread)) };
        let r = p.thread_receive(thread, &mut message, &mut first, &mut second);
        p.fp_check53();
        if r == OK {
            handle_message(me, message, first);
        }
        let surface = me.surface.load(Ordering::Acquire);
        if me.shown.load(Ordering::Acquire) && !me.quit.load(Ordering::Acquire) && surface != 0 {
            // the input mouse (RTSGetInputMouse, the game's gMouse) updated under its lock
            c.mouse_input_enter();
            c.mouse_refresh_xy();
            c.mouse_update();
            c.mouse_input_leave();
            let mut position = Ge2DPoint { x: 0.0, y: 0.0 };
            c.mouse_position(me.mouse, &mut position);
            if position != last {
                c.mouse_begin_frame(me.mouse);
                last = position;
                let mut origin = Ge2DPoint { x: 0.0, y: 0.0 };
                if !c.full_screen(surface) {
                    c.client_origin(me.window, &mut origin);
                }
                c.mouse_restore_at(me.mouse, surface, &origin);
                c.mouse_save_at(me.mouse, surface, &origin);
                c.mouse_draw_at(me.mouse, surface, &origin);
                c.mouse_end_frame(me.mouse);
            }
        }
        p.sleep(0x19);
    }
    p.event_set(me.done);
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

/// `gMousePointer != NULL`.
pub fn exists() -> bool {
    !current().is_null()
}

/// `gMousePointer->mThread->Post(message, first, NULL, true)`.
pub fn post(message: u32, first: *mut c_void) {
    let pointer = current();
    // SAFETY: the live pointer's thread (the callers post only while it exists, as the C++ did)
    unsafe {
        ee_base::ts::ee_ts_thread_post((*pointer).thread.cast(), message as u32, first, core::ptr::null_mut(), true)
    };
}

/// `gMousePointer->mThread->Post(message, NULL, NULL, true)`.
pub fn post_message(message: u32) {
    post(message, core::ptr::null_mut())
}

/// `gMousePointer->mIsShown`.
pub fn shown() -> bool {
    // SAFETY: the live pointer
    unsafe { (*current()).shown.load(Ordering::Acquire) }
}

/// The thread's Shutdown: the quit message posted, its end awaited.
pub fn shutdown() {
    let pointer = current();
    // SAFETY: the live pointer's thread and end event
    unsafe { crate::gamecpp::startup::ee_gamecpp_startup_quit_thread((*pointer).thread, (*pointer).done) };
}

/// `new RTSMousePointer(gMouse, gGameWindow, 0)` into `gMousePointer`.
#[cfg(not(test))]
pub fn create() {
    use crate::gamecpp::globals::{get, set};
    let pointer = Box::into_raw(Box::new(Pointer::new(get!(gMouse) as usize, get!(gGameWindow) as usize)));
    // SAFETY: the new object at its final address
    unsafe { construct(&mut ee_base::shim::ShimFfi, &mut ffi::Plat, pointer, 0) };
    set!(gMousePointer, pointer.cast());
}

/// `delete std::exchange(gMousePointer, nullptr)` (after [`shutdown`]).
#[cfg(not(test))]
pub fn delete() {
    let pointer = current();
    crate::gamecpp::globals::set!(gMousePointer, core::ptr::null_mut());
    // SAFETY: the object create made, its thread ended
    unsafe {
        destruct(&mut ffi::Plat, pointer);
        drop(Box::from_raw(pointer));
    }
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

    pub(super) struct Plat;
    impl PointerPlat for Plat {
        fn event_new(&mut self, slot: *mut *mut c_void) -> i32 {
            // SAFETY: the C++ object's event slot
            unsafe { ee_base::ts::ee_ts_event_new(slot.cast(), true) }
        }
        fn event_free(&mut self, event: *mut c_void) {
            // SAFETY: an event the constructor made
            unsafe { ee_base::ts::ee_ts_event_free(event.cast()) }
        }
        fn event_set(&mut self, event: *mut c_void) {
            // SAFETY: a live event
            unsafe { ee_base::ts::ee_ts_event_set(event.cast()) };
        }
        fn event_wait(&mut self, event: *mut c_void) {
            // SAFETY: a live event
            unsafe { ee_base::ts::ee_ts_event_wait(event.cast(), u32::MAX) };
        }
        fn thread_new(&mut self, slot: *mut *mut c_void, parameter: usize) -> i32 {
            // SAFETY: the C++ object's thread slot
            unsafe {
                ee_base::ts::ee_ts_thread_new(
                    slot.cast(),
                    Some(ee_rts_mouse_pointer_main),
                    parameter as *mut c_void,
                    0,
                    false,
                )
            }
        }
        fn thread_free(&mut self, thread: *mut c_void) {
            // SAFETY: the constructor's thread
            unsafe { ee_base::ts::ee_ts_thread_free(thread.cast()) };
        }
        fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32 {
            // SAFETY: a live thread
            unsafe { ee_base::ts::ee_ts_thread_set_priority(thread.cast(), priority) }
        }
        fn thread_set_name(&mut self, thread: *mut c_void, name: *const c_char) {
            // SAFETY: a live thread, a C string
            unsafe { ee_base::ts::ee_ts_thread_set_name(thread.cast(), name) }
        }
        fn thread_receive(
            &mut self,
            thread: *mut c_void,
            message: &mut u32,
            first: &mut usize,
            second: &mut usize,
        ) -> i32 {
            let (mut a, mut b) = (core::ptr::null_mut::<c_void>(), core::ptr::null_mut::<c_void>());
            // SAFETY: a live thread
            let r = unsafe { ee_base::ts::ee_ts_thread_receive(thread.cast(), message, &mut a, &mut b) };
            *first = a as usize;
            *second = b as usize;
            r
        }
        fn fp_precision53(&mut self) {
            ee_base::util::ee_util_fp_set_precision(0x10000);
        }
        fn fp_check53(&mut self) {
            if ee_base::util::ee_util_fp_precision() != 0x10000 {
                ee_base::util::ee_util_fp_set_precision(0x10000);
            }
            if ee_base::util::ee_util_fp_rounding() != 0 {
                ee_base::util::ee_util_fp_set_rounding(0);
            }
        }
        fn sleep(&mut self, milliseconds: u32) {
            ee_base::plat_core::time::PlatSleep(milliseconds);
        }
        fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]) {
            if !ok {
                ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Graphics\\RTSMousePointer.cpp", line, expression);
            }
        }
    }

    /// `RTSMousePointer::Main` (the thread's function).
    ///
    /// # Safety
    /// `pointer` is the live object.
    pub unsafe extern "C" fn ee_rts_mouse_pointer_main(pointer: *mut c_void) -> u32 {
        unsafe { main_loop(&mut ee_base::shim::ShimFfi, &mut Plat, pointer.cast()) }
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
