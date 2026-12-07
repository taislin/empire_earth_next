//! `RTSPhysics`' bodies (LLE round 8, from `src/RTS Engine/Physics/RTSPhysics.cpp`): the simulation thread's
//! construction and teardown, its main loop, its messages, the saved timing state and the speed.
//!
//! The class is `EEPhysics` (`ee/EEPhysics.h`: the original's pair EEPhysics > RTSPhysics folded into one class with
//! no virtuals, scenario/RTS lane round 3); RTSPhysics' plain timing members are the record [`EeRtsPhysicsFields`],
//! a base of the class, so the bodies here read and write them in place. The thread, the events, the timer and the
//! lock are Rust objects (ee_base ts, time) reached through their slots in the C++ object. What were the virtuals'
//! overrides are EEPhysics' Rust bodies (ee_game physics.rs), called directly, as are the world's lock and the
//! communications (gamecpp net.rs); the rest (the record's place in the class, the random generator,
//! `EEPhysics::Tick`, the debug output) is a one-statement shim of `EEPhysics.cpp` ([`PhysicsCpp`]). The server
//! messages' queue is Rust's ([`server_queue_push`]; was the C++ member `std::deque<NEMessage*> mServerMessages`).
//!
//! Volatile: the original's `mTimerRunning`, `mTicksOwed` and `mStopThread` are volatile (other threads write
//! them); the loop here reads and writes them with volatile accesses.

use core::ffi::{c_char, c_void};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};

use ee_base::shim::ShimOut;

use crate::rts::{EeCxxRtsGraphics, EeCxxTimeTimer, EeCxxTsEvent, EeCxxTsSection, EeCxxTsThread};

/// `RTSPhysics`' plain members (`ee/EEPhysics.h`), in the class's order: a base of the class.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsPhysicsFields {
    /// saved, otherwise unused (= 0)
    pub mL28: u32,
    /// the timer runs (= false)
    pub mTimerRunning: bool,
    /// seconds per tick (= 1)
    pub mSpeed: f32,
    /// the timer's interval in milliseconds (= 1000)
    pub mTimerInterval: u32,
    /// (= 1)
    pub mTicksPerSecond: u32,
    /// the ticks run since the timer started
    pub mTicksRun: u32,
    /// the ticks the loop still owes
    pub mTicksOwed: u32,
    /// the constructor's ticks per second
    pub mDefaultTicksPerSecond: u32,
    /// the thread is to end (message 0x401)
    pub mStopThread: bool,
    /// (= true before the thread starts)
    pub mSlowPlayback: bool,
    /// the ctor's graphics (the loop sets its `mRenderNow`)
    pub mGraphics: *mut EeCxxRtsGraphics,
    /// `CreateThread(this->mThread, RTSPhysics::Main, this)` (the game posts 0x502/0x503 through it)
    pub mThread: *mut EeCxxTsThread,
    pub mThreadCreated: *mut EeCxxTsEvent,
    pub mStartThreadMainLoop: *mut EeCxxTsEvent,
    pub mThreadDone: *mut EeCxxTsEvent,
    pub mTimerTick: *mut EeCxxTsEvent,
    /// the ctor's timer
    pub mTimer: *mut EeCxxTimeTimer,
    pub mServerMessageQueueLock: *mut EeCxxTsSection,
}

ee_base::cpp_shims! {
    trait PhysicsCpp;
    fn fields(physics: usize) -> *mut EeRtsPhysicsFields = rust::f;
    fn thread_slot(physics: usize) -> *mut *mut c_void = rust::thread_slot;
    fn created_slot(physics: usize) -> *mut *mut c_void = rust::created_slot;
    fn start_slot(physics: usize) -> *mut *mut c_void = rust::start_slot;
    fn done_slot(physics: usize) -> *mut *mut c_void = rust::done_slot;
    fn tick_slot(physics: usize) -> *mut *mut c_void = rust::tick_slot;
    fn lock_slot(physics: usize) -> *mut *mut c_void = rust::lock_slot;
    fn set_graphics(physics: usize, graphics: usize) = rust::set_graphics;
    fn render_now(physics: usize) -> *mut c_void = rust::render_now;
    fn set_timer(physics: usize, timer: usize) = rust::set_timer;
    fn timer(physics: usize) -> *mut c_void = rust::timer;
    fn thread_name() -> *const c_char = rust::thread_name;
    fn random_seed(physics: usize) -> u32 = rust::random_seed;
    fn set_random_seed(physics: usize, seed: u32) = rust::set_random_seed;
    fn random(physics: usize) -> f32 = crate::rts::physics::random;
    fn messages_size(physics: usize) -> usize = rust::messages_size;
    fn messages_front(physics: usize) -> usize = rust::messages_front;
    fn messages_pop_front(physics: usize) = rust::messages_pop_front;
    fn message_dereference(message: usize) = rust::message_dereference;
    fn handle_message(physics: usize, message: u32, first: usize, second: usize) = rust::handle_message;
    fn lock(physics: usize) = rust::lock;
    fn unlock(physics: usize) = rust::unlock;
    fn tick(physics: usize) = rust::tick;
    fn idle(physics: usize) = rust::idle;
    fn update_timing(physics: usize) = rust::update_timing;
    fn ee_physics(physics: usize) -> usize = rust::ee_physics;
    fn ticks_to_process(ee_physics: usize) -> u32 = rust::ticks_to_process;
    fn sim_server() -> usize = rust::sim_server;
    fn sim_communications_tick(server: usize) = rust::sim_communications_tick;
    fn after_tick_hook() -> Option<fn()> = rust::after_tick_hook;
    fn cts_processed() -> u32 = rust::cts_processed;
    fn current_ct() -> u32 = rust::current_ct;
    fn debug_out(text: *const c_char) = rust::debug_out;
    fn read_ulong(file: usize, out: ShimOut<u32>) -> i32 = rust::read_ulong;
    fn read_bool(file: usize, out: ShimOut<bool>) -> i32 = rust::read_bool;
    fn read_float(file: usize, out: ShimOut<f32>) -> i32 = rust::read_float;
    fn write_ulong(file: usize, value: u32) -> i32 = rust::write_ulong;
    fn write_bool(file: usize, value: bool) -> i32 = rust::write_bool;
    fn write_float(file: usize, value: f32) -> i32 = rust::write_float;
}

/// The calls [`PhysicsCpp`] answers in Rust: the record's pointer members (through the one C++ call, `fields`, that
/// finds the record in the class), the graphics' render event in its record, the saved file through ee_base's
/// `CppFile` (the `FSFile` overloads the C++ made), EEPhysics' bodies (were its virtuals' overrides; the class is
/// the only physics, so `ee_physics` is the object itself), the world's write lock, the communications.
#[cfg(not(test))]
pub(crate) mod rust {
    use super::*;
    use ee_base::fs::cppfile::CppFile;
    use ee_base::fs::{FsFile, FsWrite};

    pub(super) fn f(physics: usize) -> *mut EeRtsPhysicsFields {
        core::ptr::with_exposed_provenance_mut(physics)
    }
    fn p<'a>(physics: usize) -> &'a mut EeRtsPhysicsFields {
        pf(&mut ee_base::shim::ShimFfi, physics)
    }
    /// `gPhysicsThreadName` ("Physics")
    pub fn thread_name() -> *const c_char {
        c"Physics".as_ptr()
    }
    /// `mRandom.GetSeed()`
    pub fn random_seed(physics: usize) -> u32 {
        random_ref(physics).seed
    }
    /// `mRandom.SetSeed(seed)`
    pub fn set_random_seed(physics: usize, seed: u32) {
        random_ref(physics).seed = seed;
    }
    /// `EEPhysics::Tick()`
    pub fn tick(physics: usize) {
        crate::physics::ee_physics_tick(physics as *mut c_void)
    }
    /// `ESDebugOut("%s", text)` (cut at 1023 bytes, as ESDebugOut did)
    pub fn debug_out(text: *const c_char) {
        // SAFETY: the caller's NUL-terminated text
        let bytes = unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes();
        ee_base::error::debug_out(bytes);
    }
    pub fn messages_size(physics: usize) -> usize {
        super::server_queue_len(physics)
    }
    pub fn messages_front(physics: usize) -> usize {
        super::server_queue_front(physics)
    }
    pub fn messages_pop_front(physics: usize) {
        super::server_queue_pop_front(physics)
    }
    pub fn thread_slot(physics: usize) -> *mut *mut c_void {
        core::ptr::from_mut(&mut p(physics).mThread).cast()
    }
    pub fn created_slot(physics: usize) -> *mut *mut c_void {
        core::ptr::from_mut(&mut p(physics).mThreadCreated).cast()
    }
    pub fn start_slot(physics: usize) -> *mut *mut c_void {
        core::ptr::from_mut(&mut p(physics).mStartThreadMainLoop).cast()
    }
    pub fn done_slot(physics: usize) -> *mut *mut c_void {
        core::ptr::from_mut(&mut p(physics).mThreadDone).cast()
    }
    pub fn tick_slot(physics: usize) -> *mut *mut c_void {
        core::ptr::from_mut(&mut p(physics).mTimerTick).cast()
    }
    pub fn lock_slot(physics: usize) -> *mut *mut c_void {
        core::ptr::from_mut(&mut p(physics).mServerMessageQueueLock).cast()
    }
    pub fn set_graphics(physics: usize, graphics: usize) {
        p(physics).mGraphics = core::ptr::with_exposed_provenance_mut(graphics);
    }
    pub fn render_now(physics: usize) -> *mut c_void {
        let graphics = p(physics).mGraphics as usize;
        let g = crate::rts::graphics::GraphicsCpp::fields(&mut ee_base::shim::ShimFfi, graphics);
        // SAFETY: the live object's graphics record.
        unsafe { (*g).mRenderNow.cast() }
    }
    pub fn set_timer(physics: usize, timer: usize) {
        p(physics).mTimer = core::ptr::with_exposed_provenance_mut(timer);
    }
    pub fn timer(physics: usize) -> *mut c_void {
        p(physics).mTimer.cast()
    }
    pub fn message_dereference(message: usize) {
        crate::lle::nemsg::release(message)
    }
    pub fn handle_message(physics: usize, message: u32, first: usize, second: usize) {
        crate::physics::ee_physics_handle_message(
            physics as *mut c_void,
            message as u32,
            first as *mut c_void,
            second as *mut c_void,
        )
    }
    /// `EEPhysics::Lock`, `Unlock`: the world's write lock
    pub fn lock(_physics: usize) {
        crate::gamecpp::h(crate::gamecpp::O::WorldWriteLock, 0, &[]);
    }
    pub fn unlock(_physics: usize) {
        crate::gamecpp::h(crate::gamecpp::O::WorldWriteUnlock, 0, &[]);
    }
    pub fn idle(physics: usize) {
        crate::physics::ee_physics_idle(physics as *mut c_void)
    }
    pub fn update_timing(physics: usize) {
        crate::physics::ee_physics_update_timing(physics as *mut c_void)
    }
    pub fn ee_physics(physics: usize) -> usize {
        physics
    }
    pub fn ticks_to_process(physics: usize) -> u32 {
        crate::gamecpp::records::physics_saved(physics).mTicksToProcess
    }
    /// `dynamic_cast<NESynchronousServer*>(gCommunications)`: the server's Rust object (0 for a client or none)
    pub fn sim_server() -> usize {
        if crate::gamecpp::net::present() {
            crate::gamecpp::net::global().server as usize
        } else {
            0
        }
    }
    pub fn sim_communications_tick(server: usize) {
        ee_net::net::ffi_server::ee_net_sv_sim_communications_tick(server)
    }
    pub fn after_tick_hook() -> Option<fn()> {
        let hook = crate::gamecpp::globals::get!(gPhysicsAfterTickHook);
        if hook.is_null() {
            None
        } else {
            // SAFETY: the TEST ONLY hook EE-SIM set, a `fn()`
            Some(unsafe { core::mem::transmute::<*mut c_void, fn()>(hook) })
        }
    }
    pub fn cts_processed() -> u32 {
        crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed) as u32
    }
    pub fn current_ct() -> u32 {
        crate::gamecpp::net::global().current_ct() as u32
    }
    fn file(file: usize) -> CppFile {
        CppFile(file as *mut c_void)
    }
    pub fn read_ulong(f: usize, out: ShimOut<u32>) -> i32 {
        // SAFETY: the body's out value
        file(f).read_u32(unsafe { &mut *out.0 })
    }
    pub fn read_bool(f: usize, out: ShimOut<bool>) -> i32 {
        // SAFETY: the body's out value
        file(f).read_bool(unsafe { &mut *out.0 }) as i32
    }
    pub fn read_float(f: usize, out: ShimOut<f32>) -> i32 {
        // SAFETY: the body's out value
        file(f).read_f32(unsafe { &mut *out.0 }) as i32
    }
    pub fn write_ulong(f: usize, value: u32) -> i32 {
        // `Write(const unsigned long&)` is `Write(uint32_t)`
        file(f).write_u32(value as u32) as i32
    }
    pub fn write_bool(f: usize, value: bool) -> i32 {
        file(f).write_bool(value) as i32
    }
    pub fn write_float(f: usize, value: f32) -> i32 {
        file(f).write_f32(value) as i32
    }
}

/// The platform's calls (the Rust Thread System, Time Manager and simulation flags), a trait so that the tests can
/// stand in for them.
pub trait PhysicsPlat {
    fn event_new(&mut self, slot: &mut *mut c_void, manual: bool) -> i32;
    fn event_free(&mut self, event: *mut c_void);
    fn event_set(&mut self, event: *mut c_void);
    fn event_clear(&mut self, event: *mut c_void);
    fn event_wait(&mut self, event: *mut c_void, timeout: u32) -> i32;
    fn section_new(&mut self, slot: &mut *mut c_void);
    fn section_enter(&mut self, section: *mut c_void);
    fn section_leave(&mut self, section: *mut c_void);
    fn section_free(&mut self, section: *mut c_void);
    fn thread_new(&mut self, slot: &mut *mut c_void, parameter: usize) -> i32;
    fn thread_free(&mut self, thread: *mut c_void);
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32;
    fn thread_set_name(&mut self, thread: *mut c_void, name: *const c_char);
    fn thread_receive(&mut self, thread: *mut c_void, message: &mut u32, first: &mut usize, second: &mut usize) -> i32;
    fn timer_stop(&mut self, timer: *mut c_void);
    fn timer_start(&mut self, timer: *mut c_void) -> i32;
    fn timer_set_interval(&mut self, timer: *mut c_void, interval: u32);
    fn timer_set_type(&mut self, timer: *mut c_void, kind: u32);
    fn timer_set_event(&mut self, timer: *mut c_void, event: *mut c_void);
    fn fp_precision53(&mut self);
    fn fp_check53(&mut self);
    fn time(&mut self) -> u32;
    fn sleep(&mut self, milliseconds: u32);
    fn sim_mode(&mut self) -> bool;
    fn sim_run(&mut self) -> bool;
    fn sim_after_tick(&mut self);
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]);
}

/// `kErrorOK`, `keseOK`.
const OK: i32 = 0;
/// `TSEvent::Wait`'s timeout.
const WAIT_TIMEOUT: i32 = 0x11;
/// `kThreadMessageQuit`.
const MESSAGE_QUIT: u32 = 0x401;
/// `kFPPrecision53`'s `_PC_53`.
#[cfg(not(test))]
const FP_PRECISION_53: u32 = 0x10000;

/// The server messages each physics object queues (was `std::deque<NEMessage*> mServerMessages`, RTSPhysics +0x04;
/// game core round 25), by the object's address; used under the object's server message lock, as the deque was.
static SERVER_MESSAGES: std::sync::Mutex<std::collections::BTreeMap<usize, std::collections::VecDeque<usize>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn with_queue<R>(physics: usize, f: impl FnOnce(&mut std::collections::VecDeque<usize>) -> R) -> R {
    let mut all = SERVER_MESSAGES.lock().unwrap_or_else(|e| e.into_inner());
    let q = all.entry(physics).or_default();
    let r = f(q);
    if q.is_empty() {
        all.remove(&physics);
    }
    r
}

/// The physics' `mRandom` (a `URandom`: ee_base's `EeURandom`).
pub fn random_of(physics: usize) -> *mut ee_base::random::EeURandom {
    (physics + core::mem::offset_of!(crate::physics::EePhysicsObject, random)) as *mut ee_base::random::EeURandom
}

fn random_ref<'a>(physics: usize) -> &'a mut ee_base::random::EeURandom {
    // SAFETY: the live physics' generator
    unsafe { &mut *random_of(physics) }
}

/// `mRandom.Generate()` (was EEPhysics.cpp's `ee_rtsphyscpp_random`).
pub fn random(physics: usize) -> f32 {
    random_ref(physics).generate()
}

pub fn server_queue_push(physics: usize, message: usize) {
    with_queue(physics, |q| q.push_back(message));
}

/// `mServerMessages.size()`.
pub fn server_queue_len(physics: usize) -> usize {
    with_queue(physics, |q| q.len())
}

/// `mServerMessages.front()` (the queue is not empty).
pub fn server_queue_front(physics: usize) -> usize {
    with_queue(physics, |q| *q.front().expect("a queued server message"))
}

/// `mServerMessages.pop_front()`.
pub fn server_queue_pop_front(physics: usize) {
    with_queue(physics, |q| {
        q.pop_front();
    });
}

fn pf<'a, C: PhysicsCpp>(c: &mut C, physics: usize) -> &'a mut EeRtsPhysicsFields {
    // SAFETY: the live physics object's record
    unsafe { &mut *c.fields(physics) }
}

fn slot_ref<'a>(slot: *mut *mut c_void) -> &'a mut *mut c_void {
    // SAFETY: a live physics object's pointer slot
    unsafe { &mut *slot }
}

fn read_vol<T: Copy>(r: &T) -> T {
    // SAFETY: a live volatile field of the physics record
    unsafe { read_volatile(addr_of!(*r)) }
}

fn write_vol<T>(r: &mut T, v: T) {
    // SAFETY: a live volatile field of the physics record
    unsafe { write_volatile(addr_of_mut!(*r), v) }
}

/// `RTSPhysics::RTSPhysics`: the events, a stopped timer, the thread (waited for until it starts) and the server
/// messages' lock.
pub fn construct<C: PhysicsCpp, P: PhysicsPlat>(
    c: &mut C,
    p: &mut P,
    physics: usize,
    graphics: usize,
    timer: usize,
    default_ticks_per_second: i32,
    priority: i32,
) {
    let r = p.event_new(slot_ref(c.created_slot(physics)), true);
    p.verify(r == OK, 49, b"TSScheduler::CreateEvent(this->mThreadCreated) == keseOK");
    let r = p.event_new(slot_ref(c.done_slot(physics)), true);
    p.verify(r == OK, 50, b"TSScheduler::CreateEvent(this->mThreadDone) == keseOK");
    let r = p.event_new(slot_ref(c.start_slot(physics)), true);
    p.verify(r == OK, 51, b"TSScheduler::CreateEvent(this->mStartThreadMainLoop) == keseOK");
    let r = p.event_new(slot_ref(c.tick_slot(physics)), false);
    p.verify(r == OK, 52, b"TSScheduler::CreateEvent(this->mTimerTick,false) == keseOK");
    {
        let f = pf(c, physics);
        f.mSpeed = 1.0;
        f.mDefaultTicksPerSecond = default_ticks_per_second as u32;
        f.mTicksPerSecond = 1;
        f.mTimerInterval = 1000;
        f.mTicksRun = 0;
        f.mTicksOwed = 0;
        f.mL28 = 0;
        f.mTimerRunning = false;
        f.mStopThread = false;
    }
    c.set_graphics(physics, graphics);
    c.set_random_seed(physics, 1);
    c.set_timer(physics, timer);
    let t = c.timer(physics);
    p.timer_stop(t);
    p.timer_set_type(t, 1);
    p.timer_set_event(t, *slot_ref(c.tick_slot(physics)));
    let interval = pf(c, physics).mTimerInterval;
    p.timer_set_interval(t, interval);
    pf(c, physics).mSlowPlayback = true;
    let r = p.thread_new(slot_ref(c.thread_slot(physics)), physics);
    p.verify(r == OK, 81, b"TSScheduler::CreateThread(this->mThread, RTSPhysics::Main, (void*)this) == keseOK");
    let thread = *slot_ref(c.thread_slot(physics));
    let r = p.thread_set_priority(thread, priority);
    p.verify(r == OK, 82, b"this->mThread->SetPriority(inThreadPriority) == keseOK");
    p.event_wait(*slot_ref(c.created_slot(physics)), u32::MAX);
    p.thread_set_name(thread, c.thread_name());
    p.section_new(slot_ref(c.lock_slot(physics)));
    let lock = *slot_ref(c.lock_slot(physics));
    p.verify(!lock.is_null(), 91, b"TSScheduler::CreateCriticalSection(this->mServerMessageQueueLock) == keseOK");
}

/// `RTSPhysics::~RTSPhysics`: the timer stopped, the events and the thread destroyed, the queued server messages
/// dereferenced under their lock, the lock destroyed.
pub fn destruct<C: PhysicsCpp, P: PhysicsPlat>(c: &mut C, p: &mut P, physics: usize) {
    p.timer_stop(c.timer(physics));
    p.event_free(*slot_ref(c.created_slot(physics)));
    p.event_free(*slot_ref(c.done_slot(physics)));
    p.event_free(*slot_ref(c.start_slot(physics)));
    p.event_free(*slot_ref(c.tick_slot(physics)));
    p.thread_free(*slot_ref(c.thread_slot(physics)));
    let lock = *slot_ref(c.lock_slot(physics));
    p.section_enter(lock);
    while c.messages_size(physics) > 0 {
        let m = c.messages_front(physics);
        c.messages_pop_front(physics);
        c.message_dereference(m);
    }
    p.section_leave(lock);
    p.section_free(lock);
}

/// `RTSPhysics::GetRandom(long, long)`: an integer from `min` to `max` inclusive from one draw (`UMFloatToLong`, a
/// result past `max` clamped).
pub fn random_range<C: PhysicsCpp>(c: &mut C, physics: usize, min: i32, max: i32) -> i32 {
    let limit = max.wrapping_add(1);
    let value = c.random(physics) * limit.wrapping_sub(min) as f32 + min as f32;
    let result = ee_base::math::um::lrintf(value);
    if result == limit {
        max
    } else {
        result
    }
}

/// `RTSPhysics::Load`: the seed, the counters and flags (the saved running flag read and dropped), then the timer
/// reset at the saved interval and restarted only when it already ran; the first read error.
pub fn load<C: PhysicsCpp, P: PhysicsPlat>(c: &mut C, p: &mut P, physics: usize, file: usize) -> i32 {
    let mut seed: u32 = 0;
    let mut running = false;
    let mut stop = false;
    let mut r = c.read_ulong(file, ShimOut::of(&mut seed));
    if r == OK {
        c.set_random_seed(physics, seed);
        let mut v = pf(c, physics).mL28;
        r = c.read_ulong(file, ShimOut::of(&mut v));
        pf(c, physics).mL28 = v;
    }
    if r == OK {
        r = c.read_bool(file, ShimOut::of(&mut running));
    }
    if r == OK {
        let mut v = pf(c, physics).mSpeed;
        r = c.read_float(file, ShimOut::of(&mut v));
        pf(c, physics).mSpeed = v;
    }
    if r == OK {
        let mut v = pf(c, physics).mTimerInterval;
        r = c.read_ulong(file, ShimOut::of(&mut v));
        pf(c, physics).mTimerInterval = v;
    }
    if r == OK {
        let mut v = pf(c, physics).mTicksPerSecond;
        r = c.read_ulong(file, ShimOut::of(&mut v));
        pf(c, physics).mTicksPerSecond = v;
    }
    if r == OK {
        let mut v = pf(c, physics).mTicksRun;
        r = c.read_ulong(file, ShimOut::of(&mut v));
        pf(c, physics).mTicksRun = v;
    }
    if r == OK {
        let mut v = pf(c, physics).mDefaultTicksPerSecond;
        r = c.read_ulong(file, ShimOut::of(&mut v));
        pf(c, physics).mDefaultTicksPerSecond = v;
    }
    if r == OK {
        r = c.read_bool(file, ShimOut::of(&mut stop));
        if r == OK {
            write_vol(&mut pf(c, physics).mStopThread, stop);
            let mut v = pf(c, physics).mSlowPlayback;
            r = c.read_bool(file, ShimOut::of(&mut v));
            pf(c, physics).mSlowPlayback = v;
        }
    }
    write_vol(&mut pf(c, physics).mTicksOwed, 0);
    let t = c.timer(physics);
    p.timer_stop(t);
    let interval = pf(c, physics).mTimerInterval;
    p.timer_set_interval(t, interval);
    if read_vol(&pf(c, physics).mTimerRunning) {
        r = p.timer_start(t);
    }
    r
}

/// `RTSPhysics::Save`: the seed, the counters and flags; the first write error.
pub fn save<C: PhysicsCpp>(c: &mut C, physics: usize, file: usize) -> i32 {
    let f = pf(c, physics);
    let running = read_vol(&f.mTimerRunning);
    let stop = read_vol(&f.mStopThread);
    let (l28, speed, interval, tps, ticks_run, default_tps, slow) =
        (f.mL28, f.mSpeed, f.mTimerInterval, f.mTicksPerSecond, f.mTicksRun, f.mDefaultTicksPerSecond, f.mSlowPlayback);
    let seed = c.random_seed(physics);
    let steps: [&dyn Fn(&mut C) -> i32; 9] = [
        &|c: &mut C| c.write_ulong(file, seed),
        &|c: &mut C| c.write_ulong(file, l28),
        &|c: &mut C| c.write_bool(file, running),
        &|c: &mut C| c.write_float(file, speed),
        &|c: &mut C| c.write_ulong(file, interval),
        &|c: &mut C| c.write_ulong(file, tps),
        &|c: &mut C| c.write_ulong(file, ticks_run),
        &|c: &mut C| c.write_ulong(file, default_tps),
        &|c: &mut C| c.write_bool(file, stop),
    ];
    for step in steps {
        let r = step(c);
        if r != OK {
            return r;
        }
    }
    c.write_bool(file, slow)
}

/// `RTSPhysics::SetSpeed`: seconds per tick; a change reprograms the timer (restarted when it runs); then the
/// timing is updated (a virtual).
pub fn set_speed<C: PhysicsCpp, P: PhysicsPlat>(c: &mut C, p: &mut P, physics: usize, speed: f32) {
    let changed = speed != pf(c, physics).mSpeed;
    if changed {
        let (interval, running) = {
            let f = pf(c, physics);
            f.mSpeed = speed;
            f.mTimerInterval = ee_base::math::um::floor_unsigned(speed * 1000.0);
            f.mTicksPerSecond = ee_base::math::um::floor_unsigned(1.0 / speed);
            (f.mTimerInterval, read_vol(&f.mTimerRunning))
        };
        let t = c.timer(physics);
        p.timer_stop(t);
        p.timer_set_interval(t, interval);
        if running {
            p.timer_start(t);
        }
    }
    c.update_timing(physics);
}

/// `RTSPhysics::HandleMessage`: quit; stop the timer; stop it and reset the speed; start it.
pub fn handle_message<C: PhysicsCpp, P: PhysicsPlat>(c: &mut C, p: &mut P, physics: usize, message: u32) {
    match message {
        MESSAGE_QUIT => write_vol(&mut pf(c, physics).mStopThread, true),
        0x402 | 0x403 => {
            write_vol(&mut pf(c, physics).mTimerRunning, false);
            p.timer_stop(c.timer(physics));
            p.event_clear(*slot_ref(c.tick_slot(physics)));
            if message == 0x403 {
                let default_tps = pf(c, physics).mDefaultTicksPerSecond;
                set_speed(c, p, physics, 1.0 / default_tps as f32);
            }
            let f = pf(c, physics);
            f.mTicksRun = 0;
            write_vol(&mut f.mTicksOwed, 0);
        }
        0x404 => {
            {
                let f = pf(c, physics);
                f.mTicksRun = 0;
                write_vol(&mut f.mTicksOwed, 0);
            }
            p.event_clear(*slot_ref(c.tick_slot(physics)));
            p.timer_start(c.timer(physics));
            write_vol(&mut pf(c, physics).mTimerRunning, true);
        }
        _ => {}
    }
}

/// One step of the loop's tick: a tick run and counted (`Tick`, `mTicksRun++`).
fn tick_once<C: PhysicsCpp>(c: &mut C, physics: usize) {
    c.tick(physics);
    let f = pf(c, physics);
    f.mTicksRun = f.mTicksRun.wrapping_add(1);
}

/// `RTSPhysics::Main`: the simulation thread. Handles its messages and, while the timer runs, ticks the game (at
/// most twice per timer tick, limited by the communication ticks) and wakes the renderer; idles otherwise. In the
/// headless simulation (`gPlatSimMode`) it ticks as fast as the server's ticks allow, while `gPlatSimRun` is set.
pub fn main_loop<C: PhysicsCpp, P: PhysicsPlat>(c: &mut C, p: &mut P, physics: usize) -> u32 {
    let mut last_time: u32 = 0;
    let (mut message, mut first, mut second) = (0u32, 0usize, 0usize);
    let stop = |c: &mut C| read_vol(&pf(c, physics).mStopThread);
    let running = |c: &mut C| read_vol(&pf(c, physics).mTimerRunning);
    let owed = |c: &mut C| read_vol(&pf(c, physics).mTicksOwed);
    let set_owed = |c: &mut C, v: u32| write_vol(&mut pf(c, physics).mTicksOwed, v);
    p.event_set(*slot_ref(c.created_slot(physics)));
    p.event_wait(*slot_ref(c.start_slot(physics)), u32::MAX);
    p.fp_precision53();
    while !stop(c) {
        let thread = *slot_ref(c.thread_slot(physics));
        let r = p.thread_receive(thread, &mut message, &mut first, &mut second);
        p.fp_check53();
        if r == OK {
            c.handle_message(physics, message, first, second);
        }
        if running(c) && !stop(c) && p.sim_mode() {
            let ee = c.ee_physics(physics);
            let server = c.sim_server();
            if !p.sim_run() || ee == 0 || server == 0 {
                p.sleep(1);
                continue;
            }
            c.sim_communications_tick(server);
            loop {
                c.lock(physics);
                tick_once(c, physics);
                if let Some(hook) = c.after_tick_hook() {
                    hook();
                }
                let more = c.ticks_to_process(ee) > 0 && running(c) && !stop(c);
                if !more {
                    p.sim_after_tick();
                }
                c.unlock(physics);
                if !more {
                    break;
                }
                let thread = *slot_ref(c.thread_slot(physics));
                if p.thread_receive(thread, &mut message, &mut first, &mut second) == OK {
                    c.handle_message(physics, message, first, second);
                }
            }
        } else if running(c) && !stop(c) {
            let interval = pf(c, physics).mTimerInterval;
            let ticks = p.time().wrapping_sub(last_time) / interval;
            if ticks > 1 {
                let next = owed(c).wrapping_add(ticks - 1);
                set_owed(c, next);
            }
            loop {
                let r = p.event_wait(*slot_ref(c.tick_slot(physics)), 3000);
                last_time = p.time();
                if r == WAIT_TIMEOUT {
                    let t = c.timer(physics);
                    p.timer_stop(t);
                    let interval = pf(c, physics).mTimerInterval;
                    p.timer_set_interval(t, interval);
                    p.timer_start(t);
                    c.debug_out(
                        c"!RTSPhysics::Main: the timer wasn't ticking. Performed a hard reset on the timer.\n".as_ptr(),
                    );
                }
                if r != WAIT_TIMEOUT {
                    break;
                }
            }
            c.lock(physics);
            let next = owed(c).wrapping_add(1);
            set_owed(c, next);
            let ee = c.ee_physics(physics);
            let behind = c.cts_processed().wrapping_add(1) < c.current_ct();
            if behind {
                set_owed(c, 100000);
            }
            if !behind && ee != 0 && c.ticks_to_process(ee) < owed(c) {
                let to_proc = c.ticks_to_process(ee);
                set_owed(c, to_proc);
                if owed(c) == 0 {
                    set_owed(c, 1);
                }
            }
            if owed(c) > 0 && running(c) && !test_halted() {
                tick_once(c, physics);
                let next = owed(c).wrapping_sub(1);
                set_owed(c, next);
                if owed(c) > 0 && running(c) && !test_halted() {
                    tick_once(c, physics);
                    let next = owed(c).wrapping_sub(1);
                    set_owed(c, next);
                }
            }
            p.event_set(c.render_now(physics));
            c.unlock(physics);
        } else {
            c.idle(physics);
            p.event_set(c.render_now(physics));
            p.sleep(1);
        }
    }
    p.event_set(*slot_ref(c.done_slot(physics)));
    0
}

/// TEST ONLY: the reference scenes' halt (fixture `halt`, [`crate::fixture::scene`]): no tick while it holds.
#[cfg(not(test))]
fn test_halted() -> bool {
    crate::fixture::scene::physics_held()
}
#[cfg(test)]
fn test_halted() -> bool {
    false
}

/// The platform calls on the Rust objects themselves.
#[cfg(not(test))]
pub struct Plat;

#[cfg(not(test))]
impl Plat {
    fn event(event: *mut c_void) -> &'static ee_base::ts::EeTsEvent {
        // SAFETY: live event created by `event_new`
        unsafe { &*(event as *const ee_base::ts::EeTsEvent) }
    }
    fn section(section: *mut c_void) -> &'static ee_base::ts::EeTsSection {
        // SAFETY: live section created by `section_new`
        unsafe { &*(section as *const ee_base::ts::EeTsSection) }
    }
    fn thread(thread: *mut c_void) -> &'static ee_base::ts::EeTsThread {
        // SAFETY: live thread created by `thread_new`
        unsafe { &*(thread as *const ee_base::ts::EeTsThread) }
    }
}

#[cfg(not(test))]
impl PhysicsPlat for Plat {
    fn event_new(&mut self, slot: &mut *mut c_void, manual: bool) -> i32 {
        match ee_base::ts::EeTsEvent::create(&ee_base::ts::PlatHost, manual) {
            Ok(ev) => {
                *slot = Box::into_raw(ev).cast();
                OK
            }
            Err(code) => code,
        }
    }
    fn event_free(&mut self, event: *mut c_void) {
        // SAFETY: an event the constructor made
        unsafe { ee_base::ts::ee_ts_event_free(event.cast()) }
    }
    fn event_set(&mut self, event: *mut c_void) {
        Self::event(event).set(&ee_base::ts::PlatHost);
    }
    fn event_clear(&mut self, event: *mut c_void) {
        Self::event(event).clear(&ee_base::ts::PlatHost);
    }
    fn event_wait(&mut self, event: *mut c_void, timeout: u32) -> i32 {
        Self::event(event).wait(&ee_base::ts::PlatHost, timeout)
    }
    fn section_new(&mut self, slot: &mut *mut c_void) {
        *slot = ee_base::ts::ee_ts_section_new().cast();
    }
    fn section_enter(&mut self, section: *mut c_void) {
        Self::section(section).enter(&ee_base::ts::PlatHost);
    }
    fn section_leave(&mut self, section: *mut c_void) {
        Self::section(section).leave(&ee_base::ts::PlatHost);
    }
    fn section_free(&mut self, section: *mut c_void) {
        // SAFETY: the constructor's section
        unsafe { ee_base::ts::ee_ts_section_free(section.cast()) }
    }
    fn thread_new(&mut self, slot: &mut *mut c_void, parameter: usize) -> i32 {
        // SAFETY: `slot` is the physics object's `mThread`, written before the OS thread starts
        let out = unsafe { &mut *(core::ptr::from_mut(slot) as *mut *mut ee_base::ts::EeTsThread) };
        ee_base::ts::SCHEDULER.create_rust_thread_into(
            &ee_base::ts::PlatHost,
            out,
            ee_rts_physics_main,
            parameter as *mut c_void,
            0,
            false,
        )
    }
    fn thread_free(&mut self, thread: *mut c_void) {
        ee_base::ts::SCHEDULER.destroy_thread(&ee_base::ts::PlatHost, thread.cast());
    }
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32 {
        Self::thread(thread).set_priority(&ee_base::ts::PlatHost, priority)
    }
    fn thread_set_name(&mut self, thread: *mut c_void, _name: *const c_char) {
        Self::thread(thread).set_name(b"Physics");
    }
    fn thread_receive(&mut self, thread: *mut c_void, message: &mut u32, first: &mut usize, second: &mut usize) -> i32 {
        let (r, taken) = Self::thread(thread).receive(&ee_base::ts::PlatHost, &ee_base::ts::SCHEDULER);
        if let Some(m) = taken {
            *message = m.message;
            *first = m.parameter1 as usize;
            *second = m.parameter2 as usize;
        }
        r
    }
    fn timer_stop(&mut self, timer: *mut c_void) {
        ee_base::time::timer_stop(ee_base::time::TimerId(timer as usize));
    }
    fn timer_start(&mut self, timer: *mut c_void) -> i32 {
        ee_base::time::timer_start(ee_base::time::TimerId(timer as usize))
    }
    fn timer_set_interval(&mut self, timer: *mut c_void, interval: u32) {
        ee_base::time::timer_set_interval(ee_base::time::TimerId(timer as usize), interval, 0);
    }
    fn timer_set_type(&mut self, timer: *mut c_void, kind: u32) {
        ee_base::time::timer_set_type(ee_base::time::TimerId(timer as usize), kind);
    }
    fn timer_set_event(&mut self, timer: *mut c_void, event: *mut c_void) {
        let handle = if event.is_null() { core::ptr::null_mut() } else { Self::event(event).handle() };
        ee_base::time::timer_set_event(ee_base::time::TimerId(timer as usize), handle.cast());
    }
    fn fp_precision53(&mut self) {
        ee_base::util::ee_util_fp_set_precision(FP_PRECISION_53);
    }
    fn fp_check53(&mut self) {
        if ee_base::util::ee_util_fp_precision() != FP_PRECISION_53 {
            ee_base::util::ee_util_fp_set_precision(FP_PRECISION_53);
        }
        if ee_base::util::ee_util_fp_rounding() != 0 {
            ee_base::util::ee_util_fp_set_rounding(0);
        }
    }
    fn time(&mut self) -> u32 {
        ee_base::time::ee_time_get() as u32
    }
    fn sleep(&mut self, milliseconds: u32) {
        ee_base::plat_core::time::PlatSleep(milliseconds);
    }
    fn sim_mode(&mut self) -> bool {
        ee_base::plat_core::sim::gPlatSimMode.get() != 0
    }
    fn sim_run(&mut self) -> bool {
        ee_base::plat_core::sim::gPlatSimRun.get() != 0
    }
    fn sim_after_tick(&mut self) {
        if let Some(f) = ee_base::plat_core::sim::gPlatSimAfterTick.get() {
            f();
        }
    }
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]) {
        if !ok {
            ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Physics\\RTSPhysics.cpp", line, expression);
        }
    }
}

#[cfg(not(test))]
use ee_base::shim::ShimFfi as Ffi;

/// `RTSPhysics::RTSPhysics` configuration.
#[cfg(not(test))]
pub struct PhysicsConfig {
    pub graphics: usize,
    pub timer: usize,
    pub default_ticks_per_second: i32,
    pub priority: i32,
}

/// `RTSPhysics::RTSPhysics`.
#[cfg(not(test))]
pub fn physics_construct(physics: usize, cfg: PhysicsConfig) {
    construct(&mut Ffi, &mut Plat, physics, cfg.graphics, cfg.timer, cfg.default_ticks_per_second, cfg.priority)
}

/// `RTSPhysics::~RTSPhysics`.
#[cfg(not(test))]
pub fn physics_destruct(physics: usize) {
    destruct(&mut Ffi, &mut Plat, physics)
}

/// `RTSPhysics::Main` (the thread's function).
///
/// # Safety
/// `physics` is the live `RTSPhysics*`.
#[cfg(not(test))]
pub unsafe fn ee_rts_physics_main(physics: *mut c_void) -> u32 {
    main_loop(&mut Ffi, &mut Plat, physics as usize)
}

/// `RTSPhysics::GetRandom(long, long)`.
#[cfg(not(test))]
pub fn physics_random_range(physics: usize, range: (i32, i32)) -> i32 {
    random_range(&mut Ffi, physics, range.0, range.1)
}

/// `RTSPhysics::Load`.
#[cfg(not(test))]
pub fn physics_load(physics: usize, file: usize) -> i32 {
    load(&mut Ffi, &mut Plat, physics, file)
}

/// `RTSPhysics::Save`.
#[cfg(not(test))]
pub fn physics_save(physics: usize, file: usize) -> i32 {
    save(&mut Ffi, physics, file)
}

/// `RTSPhysics::SetSpeed`.
#[cfg(not(test))]
pub fn physics_set_speed(physics: usize, speed: f32) {
    set_speed(&mut Ffi, &mut Plat, physics, speed)
}

/// `RTSPhysics::HandleMessage` (the base's: EEPhysics calls it for the messages it does not take).
#[cfg(not(test))]
pub fn physics_handle_message(physics: usize, message: u32) {
    handle_message(&mut Ffi, &mut Plat, physics, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    /// The platform's calls, logged into the same log as the C++ shims' (`plat:` lines).
    struct FakePlat<'a> {
        log: &'a std::cell::RefCell<Vec<String>>,
        waits: Vec<i32>,
        receives: Vec<(i32, u32)>,
        times: Vec<u32>,
        sim: bool,
    }
    impl FakePlat<'_> {
        fn note(&self, s: String) {
            self.log.borrow_mut().push(format!("plat:{s}"));
        }
    }
    impl PhysicsPlat for FakePlat<'_> {
        fn event_new(&mut self, slot: &mut *mut c_void, manual: bool) -> i32 {
            self.note(format!("event_new({manual})"));
            *slot = 0x100 as *mut c_void;
            0
        }
        fn event_free(&mut self, _e: *mut c_void) {
            self.note("event_free".into());
        }
        fn event_set(&mut self, e: *mut c_void) {
            self.note(format!("event_set({:x})", e as usize));
        }
        fn event_clear(&mut self, _e: *mut c_void) {
            self.note("event_clear".into());
        }
        fn event_wait(&mut self, _e: *mut c_void, t: u32) -> i32 {
            self.note(format!("event_wait({t})"));
            if self.waits.is_empty() {
                0
            } else {
                self.waits.remove(0)
            }
        }
        fn section_new(&mut self, slot: &mut *mut c_void) {
            self.note("section_new".into());
            *slot = 0x200 as *mut c_void;
        }
        fn section_enter(&mut self, _s: *mut c_void) {
            self.note("section_enter".into());
        }
        fn section_leave(&mut self, _s: *mut c_void) {
            self.note("section_leave".into());
        }
        fn section_free(&mut self, _s: *mut c_void) {
            self.note("section_free".into());
        }
        fn thread_new(&mut self, slot: &mut *mut c_void, _p: usize) -> i32 {
            self.note("thread_new".into());
            *slot = 0x300 as *mut c_void;
            0
        }
        fn thread_free(&mut self, _t: *mut c_void) {
            self.note("thread_free".into());
        }
        fn thread_set_priority(&mut self, _t: *mut c_void, p: i32) -> i32 {
            self.note(format!("priority({p})"));
            0
        }
        fn thread_set_name(&mut self, _t: *mut c_void, _n: *const c_char) {
            self.note("name".into());
        }
        fn thread_receive(&mut self, _t: *mut c_void, m: &mut u32, _a: &mut usize, _b: &mut usize) -> i32 {
            let (r, msg) = if self.receives.is_empty() { (1, 0) } else { self.receives.remove(0) };
            *m = msg;
            r
        }
        fn timer_stop(&mut self, _t: *mut c_void) {
            self.note("timer_stop".into());
        }
        fn timer_start(&mut self, _t: *mut c_void) -> i32 {
            self.note("timer_start".into());
            0
        }
        fn timer_set_interval(&mut self, _t: *mut c_void, i: u32) {
            self.note(format!("timer_interval({i})"));
        }
        fn timer_set_type(&mut self, _t: *mut c_void, k: u32) {
            self.note(format!("timer_type({k})"));
        }
        fn timer_set_event(&mut self, _t: *mut c_void, _e: *mut c_void) {
            self.note("timer_event".into());
        }
        fn fp_precision53(&mut self) {}
        fn fp_check53(&mut self) {}
        fn time(&mut self) -> u32 {
            if self.times.is_empty() {
                0
            } else {
                self.times.remove(0)
            }
        }
        fn sleep(&mut self, ms: u32) {
            self.note(format!("sleep({ms})"));
        }
        fn sim_mode(&mut self) -> bool {
            self.sim
        }
        fn sim_run(&mut self) -> bool {
            true
        }
        fn sim_after_tick(&mut self) {
            self.note("sim_after_tick".into());
        }
        fn verify(&mut self, ok: bool, line: u32, _e: &'static [u8]) {
            assert!(ok, "verify at {line}");
        }
    }

    fn record() -> Box<EeRtsPhysicsFields> {
        Box::new(EeRtsPhysicsFields {
            mL28: 0,
            mTimerRunning: false,
            mSpeed: 1.0,
            mTimerInterval: 1000,
            mTicksPerSecond: 1,
            mTicksRun: 0,
            mTicksOwed: 0,
            mDefaultTicksPerSecond: 0,
            mStopThread: false,
            mSlowPlayback: false,
            mGraphics: core::ptr::null_mut(),
            mThread: core::ptr::null_mut(),
            mThreadCreated: core::ptr::null_mut(),
            mStartThreadMainLoop: core::ptr::null_mut(),
            mThreadDone: core::ptr::null_mut(),
            mTimerTick: core::ptr::null_mut(),
            mTimer: core::ptr::null_mut(),
            mServerMessageQueueLock: core::ptr::null_mut(),
        })
    }

    /// A fake whose `fields` is the record and whose slots are cells.
    fn fake(f: &mut EeRtsPhysicsFields, slots: &mut [*mut c_void; 6]) -> ShimFake {
        let mut c = ShimFake::default();
        c.answer("fields", &[f as *mut _ as i64; 64]);
        for (i, name) in
            ["thread_slot", "created_slot", "start_slot", "done_slot", "tick_slot", "lock_slot"].into_iter().enumerate()
        {
            c.answer(name, &[&mut slots[i] as *mut _ as i64; 64]);
        }
        c
    }

    #[test]
    fn construction_makes_the_events_timer_thread_and_lock_in_order() {
        let mut f = record();
        let mut slots = [core::ptr::null_mut(); 6];
        let mut c = fake(&mut f, &mut slots);
        let log = std::cell::RefCell::new(Vec::new());
        let mut p = FakePlat { log: &log, waits: vec![], receives: vec![], times: vec![], sim: false };
        construct(&mut c, &mut p, 7, 8, 9, 15, 3);
        assert_eq!(f.mDefaultTicksPerSecond, 15);
        assert!(f.mSlowPlayback);
        assert_eq!(f.mTimerInterval, 1000);
        assert_eq!(
            log.borrow().join(" "),
            "plat:event_new(true) plat:event_new(true) plat:event_new(true) plat:event_new(false) plat:timer_stop \
             plat:timer_type(1) plat:timer_event plat:timer_interval(1000) plat:thread_new plat:priority(3) \
             plat:event_wait(4294967295) plat:name plat:section_new"
        );
        assert!(c.calls().contains("set_graphics(7, 8)\nset_random_seed(7, 1)\nset_timer(7, 9)"));
    }

    #[test]
    fn load_stops_at_the_first_error_and_resets_the_timer() {
        let mut f = record();
        let mut slots = [core::ptr::null_mut(); 6];
        let mut c = fake(&mut f, &mut slots);
        c.out("read_ulong", 77).out("read_ulong", 5);
        c.answer("read_bool", &[0, 4]);
        c.out("read_bool", 1);
        c.out("read_float", 0);
        let log = std::cell::RefCell::new(Vec::new());
        let mut p = FakePlat { log: &log, waits: vec![], receives: vec![], times: vec![], sim: false };
        f.mTicksOwed = 9;
        let r = load(&mut c, &mut p, 1, 2);
        assert_eq!(r, 4, "the second bool's error");
        assert!(c.calls().contains("set_random_seed(1, 77)"));
        assert_eq!(f.mL28, 5);
        assert_eq!(f.mTicksOwed, 0);
        assert_eq!(c.count("read_bool"), 2, "the slow playback flag is not read after an error");
        assert_eq!(log.borrow().join(" "), "plat:timer_stop plat:timer_interval(0)");
        // an error stops the reads
        let mut g = record();
        let mut c2 = fake(&mut g, &mut slots);
        c2.answer("read_ulong", &[0, 3]);
        let r = load(&mut c2, &mut p, 1, 2);
        assert_eq!(r, 3);
        assert_eq!(c2.count("read_bool"), 0);
    }

    #[test]
    fn save_writes_ten_fields_and_stops_at_an_error() {
        let mut f = record();
        f.mL28 = 4;
        let mut slots = [core::ptr::null_mut(); 6];
        let mut c = fake(&mut f, &mut slots);
        c.answer("random_seed", &[99]);
        assert_eq!(save(&mut c, 1, 2), 0);
        let writes: Vec<_> = c.log.iter().filter(|l| l.starts_with("write")).cloned().collect();
        assert_eq!(writes.len(), 10);
        assert_eq!(writes[0], "write_ulong(2, 99)");
        assert_eq!(writes[1], "write_ulong(2, 4)");
        assert_eq!(writes[3], "write_float(2, 1.0)");
        let mut c2 = fake(&mut f, &mut slots);
        c2.answer("write_bool", &[6]);
        assert_eq!(save(&mut c2, 1, 2), 6);
        assert_eq!(c2.log.iter().filter(|l| l.starts_with("write")).count(), 3);
    }

    #[test]
    fn set_speed_and_messages() {
        let mut f = record();
        let mut slots = [core::ptr::null_mut(); 6];
        let mut c = fake(&mut f, &mut slots);
        let log = std::cell::RefCell::new(Vec::new());
        let mut p = FakePlat { log: &log, waits: vec![], receives: vec![], times: vec![], sim: false };
        set_speed(&mut c, &mut p, 1, 0.25);
        assert_eq!((f.mTimerInterval, f.mTicksPerSecond), (250, 4));
        set_speed(&mut c, &mut p, 1, 0.25);
        assert_eq!(c.count("update_timing"), 2);
        assert_eq!(log.borrow().iter().filter(|l| *l == "plat:timer_stop").count(), 1);
        f.mDefaultTicksPerSecond = 10;
        f.mTicksRun = 5;
        handle_message(&mut c, &mut p, 1, 0x403);
        assert_eq!((f.mSpeed, f.mTicksRun, f.mTimerRunning), (0.1, 0, false));
        handle_message(&mut c, &mut p, 1, 0x404);
        assert!(f.mTimerRunning);
        handle_message(&mut c, &mut p, 1, 0x401);
        assert!(f.mStopThread);
    }

    #[test]
    fn random_range_draws_once() {
        let mut z = ShimFake::default();
        assert_eq!(random_range(&mut z, 1, 3, 9), 3, "a draw of 0 is the minimum");
        assert_eq!(z.calls(), "random(1)");
    }

    #[test]
    fn the_loop_ticks_twice_at_most_and_stops_on_quit() {
        let mut f = record();
        f.mTimerRunning = true;
        f.mTimerInterval = 10;
        let mut slots = [core::ptr::null_mut(); 6];
        let mut c = fake(&mut f, &mut slots);
        c.answer("ee_physics", &[1, 1]);
        c.answer("ticks_to_process", &[5, 5, 5, 5]);
        c.answer("cts_processed", &[3]);
        c.answer("current_ct", &[4]);
        c.answer("render_now", &[0x55]);
        let log = std::cell::RefCell::new(Vec::new());
        // no message; the time 35 after 0 at an interval of 10 is 3 ticks: 2 owed late
        let mut p = FakePlat { log: &log, waits: vec![0], receives: vec![(1, 0)], times: vec![35, 40], sim: false };
        let mut pass = PassOnce { inner: c };
        let n = main_loop(&mut pass, &mut p, 1);
        assert_eq!(n, 0);
        assert_eq!(pass.inner.count("tick"), 2, "two ticks at most per timer tick");
        assert_eq!(f.mTicksRun, 2);
        // 2 owed late + 1, two run: 1 left
        assert_eq!(f.mTicksOwed, 1);
        assert!(log.borrow().iter().any(|l| l == "plat:event_set(55)"));
    }

    /// The fake, with `unlock` ending the loop (sets the stop flag) so that one pass runs.
    struct PassOnce {
        inner: ShimFake,
    }
    macro_rules! forward {
        ($($name:ident($($a:ident: $t:ty),*) $(-> $r:ty)?;)*) => {
            $(fn $name(&mut self, $($a: $t),*) $(-> $r)? { self.inner.$name($($a),*) })*
        };
    }
    impl PhysicsCpp for PassOnce {
        forward! {
            fields(physics: usize) -> *mut EeRtsPhysicsFields;
            thread_slot(physics: usize) -> *mut *mut c_void;
            created_slot(physics: usize) -> *mut *mut c_void;
            start_slot(physics: usize) -> *mut *mut c_void;
            done_slot(physics: usize) -> *mut *mut c_void;
            tick_slot(physics: usize) -> *mut *mut c_void;
            lock_slot(physics: usize) -> *mut *mut c_void;
            set_graphics(physics: usize, graphics: usize);
            render_now(physics: usize) -> *mut c_void;
            set_timer(physics: usize, timer: usize);
            timer(physics: usize) -> *mut c_void;
            thread_name() -> *const c_char;
            random_seed(physics: usize) -> u32;
            set_random_seed(physics: usize, seed: u32);
            random(physics: usize) -> f32;
            messages_size(physics: usize) -> usize;
            messages_front(physics: usize) -> usize;
            messages_pop_front(physics: usize);
            message_dereference(message: usize);
            handle_message(physics: usize, message: u32, first: usize, second: usize);
            lock(physics: usize);
            tick(physics: usize);
            idle(physics: usize);
            update_timing(physics: usize);
            ee_physics(physics: usize) -> usize;
            ticks_to_process(ee_physics: usize) -> u32;
            sim_server() -> usize;
            sim_communications_tick(server: usize);
            after_tick_hook() -> Option<fn()>;
            cts_processed() -> u32;
            current_ct() -> u32;
            debug_out(text: *const c_char);
            read_ulong(file: usize, out: ShimOut<u32>) -> i32;
            read_bool(file: usize, out: ShimOut<bool>) -> i32;
            read_float(file: usize, out: ShimOut<f32>) -> i32;
            write_ulong(file: usize, value: u32) -> i32;
            write_bool(file: usize, value: bool) -> i32;
            write_float(file: usize, value: f32) -> i32;
        }
        fn unlock(&mut self, physics: usize) {
            self.inner.unlock(physics);
            pf(&mut self.inner, physics).mStopThread = true;
        }
    }
}
