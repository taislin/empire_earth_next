//! `golden_asyncop.txt` replayed in Rust: WON's async machinery (AsyncOp's runs, finishes, kills and completions
//! through an op container; the timer thread; a thread's start, stop and auto-delete; the op's remaining
//! transitions and time left; the op tracker and an op tracking sub-ops; the socket thread), one line per event with
//! every op's reference count. The golden was recorded over the C++ classes by tests/won/won_asyncop_test.cpp (retired
//! in R6 WON round 54: this replay is its check); here the ops are the same Rust objects (opobj.rs, thread.rs,
//! sockthread.rs, sockop.rs) behind scripted stand-ins for the driver's C++ subclasses (their hooks, references and
//! destructors). A test binary of its own: the core table the Rust objects look objects up through is process-wide.
#![allow(clippy::missing_safety_doc)]

use ee_won_net::cppcore::{EeWonCoreHooks, EeWonCoreObject};
use ee_won_net::opobj::*;
use ee_won_net::sockop::*;
use ee_won_net::sockops::ee_won_socketop_start;
use ee_won_net::sockthread::*;
use ee_won_net::status::{WS_KILLED, WS_PENDING, WS_SUCCESS, WS_TIMED_OUT};
use ee_won_net::thread::*;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(120);

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static PUMPED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(s: impl Into<String>) {
    LINES.lock().unwrap().push(s.into());
}
fn logged(s: &str) -> bool {
    LINES.lock().unwrap().iter().any(|l| l == s)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// TestOp (TimedOp when `sleep` is set)
    Test,
    /// ScriptOp: a socket op with scripted Continue results
    Script,
    /// TrackingOp: an AsyncOpWithTracker
    Tracking,
    /// Done: a completion logging the op's status
    Done,
    /// CountedDone: a completion logging its own references
    Counted,
    /// ParentDone: a completion logging the tracking op's tracker
    ParentDone,
    /// a completion the Rust objects make (the table's new_completion): its body's call
    Rust,
}

/// A stand-in for one of the driver's C++ objects: a RefCount head (the vtable word, the count) and the members
/// its subclass had.
#[repr(C)]
struct Obj {
    vtable: usize,
    refs: AtomicI32,
    kind: Kind,
    name: String,
    op: *mut EeWonAsyncOp,
    sock: *mut EeWonSocketOp,
    tracker: *mut EeWonOpTracker,
    finish_in_run: bool,
    finish_with: i32,
    requeue: bool,
    timed: bool,
    sleep: u32,
    script: Vec<i32>,
    next: usize,
    finish_in_continue: bool,
    finish_on_last: bool,
    body: *mut EeWonCompletion,
}

impl Obj {
    fn op_ref(&self) -> &EeWonAsyncOp {
        // SAFETY: live op created by make
        unsafe { &*self.op }
    }
}

fn obj<'a>(p: *mut c_void) -> &'a mut Obj {
    // SAFETY: every object the hooks see is one of this test's
    unsafe { &mut *(p as *mut Obj) }
}

fn make(kind: Kind, name: &str) -> *mut c_void {
    let p = Box::into_raw(Box::new(Obj {
        vtable: 1,
        refs: AtomicI32::new(0),
        kind,
        name: name.into(),
        op: null_mut(),
        sock: null_mut(),
        tracker: null_mut(),
        finish_in_run: false,
        finish_with: WS_SUCCESS as i32,
        requeue: false,
        timed: false,
        sleep: 0,
        script: Vec::new(),
        next: 0,
        finish_in_continue: false,
        finish_on_last: false,
        body: null_mut(),
    })) as *mut c_void;
    // SAFETY: the new object; the tables live for the program
    unsafe {
        match kind {
            Kind::Test | Kind::Tracking => obj(p).op = ee_won_asyncop_new(p, hooks()),
            Kind::Script => {
                obj(p).op = ee_won_asyncop_new(p, hooks());
                obj(p).sock = ee_won_socketop_new(p, core());
                ee_won_socketop_set_socket(obj(p).sock, null_mut());
            }
            _ => {}
        }
        if kind == Kind::Tracking {
            obj(p).tracker = ee_won_op_tracker_new(hooks());
        }
    }
    p
}

unsafe extern "C" fn add(o: *mut c_void) {
    if !o.is_null() {
        obj(o).refs.fetch_add(1, Ordering::AcqRel);
    }
}
unsafe extern "C" fn release(o: *mut c_void) {
    if !o.is_null() && obj(o).refs.fetch_sub(1, Ordering::AcqRel) == 1 {
        // SAFETY: the last reference: the object's `delete` (the subclass's destructor, then its bases')
        let b = unsafe { Box::from_raw(o as *mut Obj) };
        match b.kind {
            Kind::Counted => log(format!("{} completion destroyed", b.name)),
            Kind::Test | Kind::Script | Kind::Tracking => log(format!("{} destroyed", b.name)),
            _ => {}
        }
        // SAFETY: the object's own Rust objects
        unsafe {
            ee_won_op_tracker_free(b.tracker);
            ee_won_socketop_free(b.sock);
            ee_won_asyncop_free(b.op);
            ee_won_completion_free(b.body);
        }
    }
}

/// A smart pointer to one of the objects (the driver's SmartPtr).
struct P(*mut c_void);
impl P {
    fn new(p: *mut c_void) -> P {
        // SAFETY: a live object
        unsafe { add(p) };
        P(p)
    }
    fn o(&self) -> &mut Obj {
        obj(self.0)
    }
    fn op(&self) -> &EeWonAsyncOp {
        // SAFETY: live op created by make
        unsafe { &*self.o().op }
    }
}
impl Drop for P {
    fn drop(&mut self) {
        // SAFETY: this pointer's reference
        unsafe { release(self.0) }
    }
}

fn status(p: *mut c_void) -> i32 {
    // SAFETY: a live op
    obj(p).op_ref().status() as i32
}
fn killed(p: *mut c_void) -> bool {
    // SAFETY: as above
    obj(p).op_ref().killed()
}
fn pending(p: *mut c_void) -> bool {
    // SAFETY: as above
    obj(p).op_ref().completion_pending()
}
fn finish(p: *mut c_void, s: i32) {
    // SAFETY: as above
    obj(p).op_ref().finish(s as _)
}
fn run(p: &P, mode: i32, timeout: u32) -> i32 {
    // SAFETY: as above
    p.op().run(mode, timeout) as i32
}
fn run_async(p: &P, timeout: u32) {
    run(p, 1, timeout);
}
fn tracked(t: *const EeWonOpTracker) -> usize {
    // SAFETY: a live tracker
    unsafe { ee_won_op_tracker_len(t) }
}

// ---- the op table's hooks (the drivers' C++ virtuals and references)

fn run_hook(p: *mut c_void) {
    let o = obj(p);
    match o.kind {
        Kind::Script => {
            // SAFETY: SocketOp::RunHook on the op's own socket op
            unsafe { ee_won_socketop_run_hook(o.sock) }
        }
        Kind::Tracking => log(format!("{} RunHook tracked {}", o.name, tracked(o.tracker))),
        _ => {
            if o.timed {
                if o.sleep != 0 {
                    std::thread::sleep(Duration::from_millis(o.sleep as u64));
                }
                let (left, real, timeout, mode) =
                    (o.op_ref().time_left(), o.op_ref().real_time_left(), o.op_ref().timeout(), o.op_ref().run_mode());
                let near = |x: u32| {
                    if x == 0 {
                        "0"
                    } else if x.wrapping_add(1000) > timeout {
                        "near"
                    } else {
                        "far"
                    }
                };
                log(format!("{} left {} real {} mode {}", o.name, near(left), near(real), mode));
            }
            log(format!("{} RunHook status {}", o.name, status(p)));
            if o.requeue {
                o.requeue = false;
                // SAFETY: a live op
                o.op_ref().queue_in_container();
                log(format!("{} requeued itself", o.name));
            }
            if o.finish_in_run {
                finish(p, o.finish_with);
            }
        }
    }
}
fn cleanup_hook(p: *mut c_void) {
    let o = obj(p);
    match o.kind {
        Kind::Script => {
            // SAFETY: a live socket op
            let t = unsafe { ee_won_socketop_in_socket_thread(o.sock) };
            log(format!("{} CleanupHook in thread {}", o.name, t as i32));
        }
        Kind::Tracking => {
            log(format!("{} CleanupHook tracked {}", o.name, tracked(o.tracker)));
            // SAFETY: AsyncOpWithTracker::CleanupHook: its tracker's ops killed
            unsafe { ee_won_op_tracker_kill_all(o.tracker) };
            log(format!("{} after cleanup tracked {}", o.name, tracked(o.tracker)));
        }
        _ => log(format!("{} CleanupHook", o.name)),
    }
}
fn callback_hook(p: *mut c_void, child: *mut c_void, param: i32) -> bool {
    let o = obj(p);
    if o.kind != Kind::Tracking {
        return false;
    }
    log(format!(
        "{} CallbackHook {} param {} status {} tracked {}",
        o.name,
        obj(child).name,
        param,
        status(child),
        tracked(o.tracker)
    ));
    if o.finish_on_last && tracked(o.tracker) == 0 {
        finish(p, WS_SUCCESS as i32);
    }
    true
}
unsafe extern "C" fn completion_call(c: *mut c_void, p: *mut c_void) {
    // SAFETY: Complete(AsyncOpPtr): the op held for the call
    unsafe { add(p) };
    let done = obj(c);
    match done.kind {
        Kind::Done => log(format!("{} completed status {} killed {}", obj(p).name, status(p), killed(p) as i32)),
        Kind::Counted => log(format!("{} got {} refs {}", done.name, obj(p).name, done.refs.load(Ordering::Acquire))),
        Kind::ParentDone => {
            log(format!("{} completed status {} tracked {}", obj(p).name, status(p), tracked(obj(p).tracker)))
        }
        Kind::Rust => {
            // SAFETY: the completion's own body
            unsafe { ee_won_completion_run(done.body, p) }
        }
        _ => {}
    }
    // SAFETY: as above
    unsafe { release(p) };
}
fn op_add_hook(p: *mut c_void) {
    // SAFETY: test stand-in
    unsafe { add(p) }
}
fn op_release_hook(p: *mut c_void) {
    // SAFETY: test stand-in
    unsafe { release(p) }
}
fn op_completion_call(c: *mut c_void, p: *mut c_void) {
    // SAFETY: test stand-in
    unsafe { completion_call(c, p) }
}
fn op_kill(p: *mut c_void) {
    // SAFETY: a live op
    obj(p).op_ref().kill(true)
}
fn timer_add(p: *mut c_void, _timeout: u32) {
    // WONAPICore::AddTimerOp with no core: killed
    op_kill_no_core(p)
}
fn op_kill_no_core(p: *mut c_void) {
    // SAFETY: as above
    obj(p).op_ref().kill(true)
}
unsafe extern "C" fn new_completion(body: *mut EeWonCompletion) -> *mut c_void {
    let p = make(Kind::Rust, "");
    obj(p).body = body;
    p
}
fn nothing(_p: *mut c_void) {}

unsafe extern "C" fn object_of(p: *mut c_void, kind: EeWonCoreObject) -> *mut c_void {
    let o = obj(p);
    match kind {
        EeWonCoreObject::Op => o.op as *mut c_void,
        EeWonCoreObject::SocketOp => o.sock as *mut c_void,
        _ => null_mut(),
    }
}
unsafe extern "C" fn socketop_continue(p: *mut c_void) -> i32 {
    let o = obj(p);
    let s = if o.next < o.script.len() {
        o.next += 1;
        o.script[o.next - 1]
    } else {
        WS_SUCCESS as i32
    };
    // SAFETY: a live socket op
    let t = unsafe { ee_won_socketop_in_socket_thread(o.sock) };
    PUMPED.lock().unwrap().push(format!("{} Continue -> {} in thread {}", o.name, s, t as i32));
    if o.finish_in_continue {
        finish(p, WS_KILLED as i32);
    }
    s
}
unsafe extern "C" fn socketop_start(p: *mut c_void) -> i32 {
    // SAFETY: SocketOp::Start: the kind's
    unsafe { ee_won_socketop_start(obj(p).sock, obj(p).op_ref().timing()) }
}

struct Tables(EeWonAsyncOpHooks, EeWonCoreHooks);
// SAFETY: the tables are read-only function tables
unsafe impl Sync for Tables {}
unsafe impl Send for Tables {}
static TABLES: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();

fn tables() -> &'static Tables {
    TABLES.get_or_init(|| {
        let ops = EeWonAsyncOpHooks {
            run_hook: Some(run_hook),
            cleanup_hook: Some(cleanup_hook),
            core_queue: Some(nothing),
            timer_add: Some(timer_add),
            timer_remove: Some(nothing),
            completion_add_ref: Some(op_add_hook),
            completion_release: Some(op_release_hook),
            completion_call: Some(op_completion_call),
            op_add_ref: Some(op_add_hook),
            op_release: Some(op_release_hook),
            op_kill: Some(op_kill),
            ref_add: Some(op_add_hook),
            ref_release: Some(op_release_hook),
            new_completion: Some(new_completion),
            callback_hook: Some(callback_hook),
        };
        let core = EeWonCoreHooks {
            ref_add: Some(add),
            ref_release: Some(release),
            completion_call: Some(completion_call),
            object_of: Some(object_of),
            socketop_duplicate: None,
            new_op: None,
            new_completion: Some(new_completion),
            new_socket_op: None,
            new_queue_socket: None,
            new_udp_recv_op: None,
            udp_check: None,
            udp_response_check: null_mut(),
            socket_bind_local: None,
            bytes_of: None,
            socketop_continue: Some(socketop_continue),
            socketop_start: Some(socketop_start),
            socket_thread_add: Some(ee_won_net::cppcore::ee_won_cpp_socket_thread_add),
            bytes_adopt: None,
            transform: None,
            socket_duplicate: None,
            socket_hook: None,
            new_route_op: None,
            route_virtual: None,
            new_http_conn: None,
        };
        Tables(ops, core)
    })
}
fn hooks() -> *const EeWonAsyncOpHooks {
    &tables().0
}
fn core() -> *const EeWonCoreHooks {
    &tables().1
}

// ---- the driver's helpers

struct Container(Box<EeWonOpContainer>);
impl Container {
    fn new() -> Container {
        Container(Box::new(EeWonOpContainer::new_native(core())))
    }
    fn pump(&self, max: i32) {
        self.0.pump(0, max);
    }
    fn purge(&self) {
        self.0.purge();
    }
}

fn set_container(p: &P, c: &Container) {
    let raw: *mut EeWonOpContainer = (&*c.0 as *const EeWonOpContainer).cast_mut();
    // SAFETY: a live op and container (the C++ AsyncOpContainer* is the Rust one's address here)
    p.op().set_container(raw as *mut c_void, raw)
}
fn set_completion(p: &P, c: Option<&P>) {
    // SAFETY: a live op and completion
    unsafe { p.op().set_completion(c.map_or(null_mut(), |c| c.0)) }
}

fn new_op(kind: Kind, name: &str, c: &Container, done: &P) -> P {
    let p = P::new(make(kind, name));
    set_container(&p, c);
    set_completion(&p, Some(done));
    p
}

fn state(p: &P) -> String {
    let refs = p.o().refs.load(Ordering::Acquire) - 1;
    format!(
        "{} status {} refs {} pending {} killed {}",
        p.o().name,
        status(p.0),
        refs,
        pending(p.0) as i32,
        killed(p.0) as i32
    )
}
fn show(step: &str, ops: &[&P]) {
    let s: Vec<String> = ops.iter().map(|p| state(p)).collect();
    log(format!("{step}: {}", s.join(" | ")));
}

fn containers() {
    let done = P::new(make(Kind::Done, ""));
    let c = Container::new();
    {
        let a = new_op(Kind::Test, "a", &c, &done);
        let b = new_op(Kind::Test, "b", &c, &done);
        let d = new_op(Kind::Test, "d", &c, &done);
        a.o().finish_in_run = true;
        run_async(&a, u32::MAX);
        run_async(&b, u32::MAX);
        show("queued", &[&a, &b]);
        c.pump(0);
        show("pumped", &[&a, &b]);
        c.pump(0);
        show("pumped again", &[&a, &b]);
        finish(b.0, WS_SUCCESS as i32);
        show("b finished", &[&b]);
        c.pump(0);
        show("b delivered", &[&b]);
        log(format!("rerun a -> {}", run(&a, 1, u32::MAX)));
        c.pump(0);
        show("a rerun pumped", &[&a]);
        run_async(&d, u32::MAX);
        // SAFETY: live ops (here and below)
        d.op().kill(false);
        show("d killed", &[&d]);
        c.pump(0);
        show("d pumped", &[&d]);
        d.op().kill(true);
        show("d killed finishing", &[&d]);
        c.pump(0);
        show("d delivered", &[&d]);
        let e = new_op(Kind::Test, "e", &c, &done);
        e.o().requeue = true;
        run_async(&e, u32::MAX);
        c.pump(0);
        show("e pumped", &[&e]);
        c.pump(0);
        show("e pumped again", &[&e]);
        finish(e.0, WS_KILLED as i32);
        c.pump(0);
        show("e delivered", &[&e]);
        let f = new_op(Kind::Test, "f", &c, &done);
        let g = new_op(Kind::Test, "g", &c, &done);
        let h = new_op(Kind::Test, "h", &c, &done);
        f.o().finish_in_run = true;
        g.o().finish_in_run = true;
        h.o().finish_in_run = true;
        run_async(&f, u32::MAX);
        run_async(&g, u32::MAX);
        run_async(&h, u32::MAX);
        c.pump(2);
        show("limit 2", &[&f, &g, &h]);
        c.pump(2);
        show("limit 2 again", &[&f, &g, &h]);
        c.pump(0);
        show("rest", &[&f, &g, &h]);
        let i = new_op(Kind::Test, "i", &c, &done);
        i.op().set_run_async_immediately(true);
        i.o().finish_in_run = true;
        run_async(&i, u32::MAX);
        show("i immediate", &[&i]);
        c.pump(0);
        show("i delivered", &[&i]);
        let j = new_op(Kind::Test, "j", &c, &done);
        j.o().finish_in_run = true;
        j.o().finish_with = WS_SUCCESS as i32;
        log(format!("j block -> {}", (run(&j, 2, u32::MAX) == 0) as i32));
        show("j", &[&j]);
        let k = new_op(Kind::Test, "k", &c, &done);
        run_async(&k, 0);
        c.pump(0);
        show("k zero timeout", &[&k]);
        c.pump(0);
        show("k delivered", &[&k]);
        let l = new_op(Kind::Test, "l", &c, &done);
        let m = new_op(Kind::Test, "m", &c, &done);
        let n = new_op(Kind::Test, "n", &c, &done);
        run_async(&l, u32::MAX);
        run_async(&m, u32::MAX);
        run_async(&n, u32::MAX);
        finish(n.0, WS_SUCCESS as i32);
        show("before purge", &[&l, &m, &n]);
        c.purge();
        show("purged", &[&l, &m, &n]);
        let o = new_op(Kind::Test, "o", &c, &done);
        run_async(&o, u32::MAX);
        show("before delete", &[&o]);
        // the container deleted with the op queued (the ops outlive it below)
        drop(c);
        show("container deleted", &[&o]);
        log("ops released");
    }
    log("containers done");
}

struct Timer(Box<EeWonTimerThread>);
impl Timer {
    fn add(&self, p: &P, timeout: u32) {
        // SAFETY: TimerThread::AddTimerOp: a reference taken, dropped when refused
        unsafe {
            add(p.0);
            if self.0.add(p.0 as ee_won_net::asyncop::OpHandle, timeout) {
                release(p.0);
            }
        }
    }
    fn remove(&self, p: &P) {
        // SAFETY: as above
        unsafe {
            if self.0.remove(p.0 as ee_won_net::asyncop::OpHandle) {
                release(p.0);
            }
        }
    }
}

fn timers() {
    let done = P::new(make(Kind::Done, ""));
    let c = Container::new();
    {
        let t = Timer(EeWonTimerThread::new_native(core()));
        let a = new_op(Kind::Test, "ta", &c, &done);
        let b = new_op(Kind::Test, "tb", &c, &done);
        let d = new_op(Kind::Test, "td", &c, &done);
        run_async(&a, u32::MAX);
        run_async(&b, u32::MAX);
        run_async(&d, u32::MAX);
        c.pump(0);
        t.add(&a, 0);
        t.add(&b, 3_600_000);
        show("added", &[&a, &b]);
        t.add(&b, 3_600_000);
        show("b added again", &[&b]);
        std::thread::sleep(Duration::from_millis(5));
        // Measure the bound with the same wrapping clock as TimerThread::pump and add.
        // The Windows platform clock can stay unchanged across a WON tick.
        let pumped = ee_won_net::ops::tick();
        t.0.pump();
        show("pumped", &[&a, &b]);
        c.pump(0);
        show("delivered", &[&a, &b]);
        t.remove(&b);
        show("b removed", &[&b]);
        t.remove(&b);
        show("b removed again", &[&b]);
        t.add(&b, 3_600_000);
        t.add(&d, 3_600_000);
        let wait = t.0.wait_time() as u64;
        let since = u64::from(ee_won_net::ops::tick().wrapping_sub(pumped));
        log(format!("wait time below an hour+1 -> {}", (wait >= 3_600_000 && wait <= 3_600_000 + since) as i32));
        t.0.purge();
        show("purged", &[&b, &d]);
        c.pump(0);
        show("purged delivered", &[&b, &d]);
        let e = new_op(Kind::Test, "te", &c, &done);
        e.op().run_as_timer(0);
        show("te as timer (no core)", &[&e]);
        let f = new_op(Kind::Test, "tf", &c, &done);
        run_async(&f, u32::MAX);
        c.pump(0);
        // SAFETY: `t.0` is boxed and stays at its address while it runs
        t.0.start();
        t.add(&f, 1);
        let end = Instant::now() + PATIENCE;
        while status(f.0) == WS_PENDING as i32 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
        show("tf timed out on the thread", &[&f]);
        t.0.stop(true);
        t.add(&f, 3_600_000);
        show("tf added after stop", &[&f]);
        drop(t);
        show("timer thread deleted", &[&f]);
        c.pump(0);
        show("tf delivered", &[&f]);
        show("te delivered", &[&e]);
    }
    drop(c);
    log("timers done");
}

// ---- threads: the driver's TestThread (its ThreadFunc and destructor)

struct TestThread {
    name: &'static str,
    thread: Option<Box<EeWonThread>>,
    in_this: AtomicBool,
}
static DESTROYED: AtomicBool = AtomicBool::new(false);

unsafe fn thread_run(p: *mut c_void) {
    // SAFETY: the TestThread the body was made with
    let t = unsafe { &*(p as *const TestThread) };
    let th = t.thread.as_deref().unwrap();
    t.in_this.store(th.in_this_thread(), Ordering::Release);
    while !th.is_stopped() {
        th.wait_signal(1000);
    }
}
unsafe fn thread_delete(p: *mut c_void) {
    // SAFETY: the TestThread's `delete`: its destructor, then ThreadBase's
    let t = unsafe { Box::from_raw(p as *mut TestThread) };
    log(format!("{} thread destroyed", t.name));
    DESTROYED.store(true, Ordering::Release);
    drop(t);
}
fn new_thread(name: &'static str) -> *mut TestThread {
    let mut boxed = Box::new(TestThread { name, thread: None, in_this: AtomicBool::new(false) });
    let t: *mut TestThread = &mut *boxed;
    boxed.thread = Some(Box::new(EeWonThread::new(EeWonThreadBody {
        run: Some(thread_run),
        destroy: Some(thread_delete),
        context: t as *mut c_void,
    })));
    Box::into_raw(boxed)
}

fn threads() {
    let t = new_thread("t1");
    // SAFETY: the live thread object (until deleted below)
    unsafe {
        let th = (*t).thread.as_deref().unwrap();
        log(format!("before start in this thread -> {}", th.in_this_thread() as i32));
        th.start();
        th.start();
        let end = Instant::now() + PATIENCE;
        while !(*t).in_this.load(Ordering::Acquire) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
        log(format!("ThreadFunc saw InThisThread -> {}", (*t).in_this.load(Ordering::Acquire) as i32));
        log(format!("main in this thread -> {}", th.in_this_thread() as i32));
        th.stop(true);
        log("stopped");
        th.stop(true);
        th.wait_for_stop();
        thread_delete(t as *mut c_void);
    }
    DESTROYED.store(false, Ordering::Release);
    let u = new_thread("t2");
    // SAFETY: the live thread (it deletes itself after the stop)
    unsafe {
        let th = (*u).thread.as_deref().unwrap();
        th.set_priority(3);
        th.set_auto_delete(true);
        th.start();
        std::thread::sleep(Duration::from_millis(20));
        th.stop(false);
    }
    let end = Instant::now() + PATIENCE;
    while !DESTROYED.load(Ordering::Acquire) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(1));
    }
    log(if logged("t2 thread destroyed") { "threads done" } else { "threads done (t2 not destroyed)" });
}

fn op_cases() {
    let c = Container::new();
    {
        let x = P::new(make(Kind::Counted, "x"));
        let y = P::new(make(Kind::Counted, "y"));
        let a = new_op(Kind::Test, "oa", &c, &x);
        // SAFETY: live ops (here and below)
        let set = a.op().container() == (&*c.0 as *const EeWonOpContainer).cast_mut().cast();
        log(format!("x refs {} container set {}", x.o().refs.load(Ordering::Acquire), set as i32));
        set_completion(&a, Some(&y));
        log(format!(
            "replaced: x refs {} y refs {}",
            x.o().refs.load(Ordering::Acquire),
            y.o().refs.load(Ordering::Acquire)
        ));
        set_completion(&a, None);
        let none = a.op().completion().is_null();
        log(format!("cleared: y refs {} completion {}", y.o().refs.load(Ordering::Acquire), (!none) as i32));
        set_completion(&a, Some(&x));
        a.op().set_timeout(1234);
        a.op().set_mode(2);
        log(format!(
            "idle set: timeout {} mode {} async {} immediate {}",
            a.op().timeout(),
            a.op().run_mode(),
            (a.op().run_mode() == 1) as i32,
            a.op().run_async_immediately() as i32
        ));
        run_async(&a, u32::MAX);
        a.op().set_timeout(99);
        a.op().set_mode(2);
        log(format!(
            "pending set: timeout {} mode {} async {}",
            a.op().timeout(),
            a.op().run_mode(),
            (a.op().run_mode() == 1) as i32
        ));
        finish(a.0, WS_SUCCESS as i32);
        finish(a.0, WS_TIMED_OUT as i32);
        a.op().force_finish(WS_KILLED);
        let succeeded = |p: &P| (status(p.0) == 0 && !killed(p.0)) as i32;
        show("finished twice, forced", &[&a]);
        log(format!("succeeded {}", succeeded(&a)));
        c.pump(0);
        show("delivered", &[&a]);
        a.op().force_finish(WS_TIMED_OUT);
        show("forced after delivery", &[&a]);
        c.pump(0);
        show("forced delivered", &[&a]);
        log(format!("succeeded {}", succeeded(&a)));
        a.op().complete();
        show("complete with nothing pending", &[&a]);
        a.op().kill(true);
        show("idle killed", &[&a]);
        run_async(&a, u32::MAX);
        show("run after kill", &[&a]);
        a.op().kill(true);
        c.pump(0);
        show("killed delivered", &[&a]);
        log(format!("succeeded {}", succeeded(&a)));
        let b = new_op(Kind::Test, "ob", &c, &x);
        log(format!("ob block -> {}", run(&b, 2, u32::MAX)));
        show("ob pending", &[&b]);
        finish(b.0, WS_SUCCESS as i32);
        show("ob finished", &[&b]);
        c.pump(0);
        show("ob after pump", &[&b]);
        b.op().complete();
        show("ob completed", &[&b]);
        let t = P::new(make(Kind::Test, "ot"));
        t.o().timed = true;
        set_container(&t, &c);
        set_completion(&t, Some(&x));
        t.o().finish_in_run = true;
        log(format!("ot block hour -> {}", run(&t, 2, 3_600_000)));
        t.o().sleep = 40;
        log(format!("ot block 1ms -> {}", run(&t, 2, 1)));
        log(format!("ot after: left {} start set {}", t.op().time_left(), (t.op().start_time() != 0) as i32));
        t.o().sleep = 0;
        t.op().set_mode(1);
        t.op().set_run_async_immediately(true);
        log(format!("ot async hour -> {}", run(&t, 1, 3_600_000)));
        show("ot async", &[&t]);
        c.pump(0);
        let d = new_op(Kind::Test, "od", &c, &x);
        d.op().queue_in_container();
        c.pump(0);
        show("od queued idle and pumped", &[&d]);
        log(format!("x refs at end {}", x.o().refs.load(Ordering::Acquire)));
    }
    drop(c);
    log("op cases done");
}

fn tracker_line(t: *const EeWonOpTracker) -> String {
    let n = tracked(t);
    let mut s = format!("tracked {} empty {}:", n, (n == 0) as i32);
    for i in 0..n {
        // SAFETY: a live tracker
        s += &format!(" {}", obj(unsafe { ee_won_op_tracker_at(t, i) }).name);
    }
    s
}

fn track(parent: &P, child: &P, param: i32) -> *mut c_void {
    // SAFETY: AsyncOpWithTracker::Track over live ops
    unsafe { parent.op().track(parent.o().tracker, child.0, child.op(), param) }
}

fn trackers() {
    let done = P::new(make(Kind::Done, ""));
    let parent_done = P::new(make(Kind::ParentDone, ""));
    let c = Container::new();
    {
        let t = ee_won_op_tracker_new_for_test();
        let a = new_op(Kind::Test, "ka", &c, &done);
        let b = new_op(Kind::Test, "kb", &c, &done);
        let d = new_op(Kind::Test, "kd", &c, &done);
        let e = new_op(Kind::Test, "ke", &c, &done);
        let f = new_op(Kind::Test, "kf", &c, &done);
        // SAFETY: the live tracker and ops (here and below)
        unsafe {
            log(tracker_line(t));
            log(format!("add ka 1 -> {}", (ee_won_op_tracker_add(t, a.0, 1) == a.0) as i32));
            ee_won_op_tracker_add(t, b.0, 1);
            ee_won_op_tracker_add(t, d.0, 0);
            ee_won_op_tracker_add(t, e.0, 7);
            ee_won_op_tracker_add(t, f.0, 1);
            log(format!("add ka 2 again -> {}", (ee_won_op_tracker_add(t, a.0, 2) == a.0) as i32));
            log(tracker_line(t));
            let first = ee_won_op_tracker_remove(t, b.0);
            let second = ee_won_op_tracker_remove(t, b.0);
            log(format!("remove kb -> {} again -> {}", first as i32, second as i32));
            show("kb untracked", &[&b]);
            log(tracker_line(t));
            run_async(&a, u32::MAX);
            run_async(&d, u32::MAX);
            run(&e, 2, u32::MAX);
            c.pump(0);
            ee_won_op_tracker_kill_all(t);
            log(tracker_line(t));
            show("killed all", &[&a, &d, &e]);
            c.pump(0);
            show("kills delivered", &[&a, &d, &f]);
            ee_won_op_tracker_add(t, a.0, 3);
            ee_won_op_tracker_add(t, d.0, 3);
            log(tracker_line(t));
            ee_won_op_tracker_free(t);
            show("tracker deleted", &[&a, &d]);
        }
    }
    {
        let p = P::new(make(Kind::Tracking, "p"));
        p.o().finish_on_last = true;
        set_container(&p, &c);
        set_completion(&p, Some(&parent_done));
        let s1 = new_op(Kind::Test, "s1", &c, &done);
        let s2 = new_op(Kind::Test, "s2", &c, &done);
        let s3 = new_op(Kind::Test, "s3", &c, &done);
        run_async(&p, u32::MAX);
        c.pump(0);
        log(format!("track s1 -> {}", (track(&p, &s1, 11) == s1.0) as i32));
        track(&p, &s2, 12);
        track(&p, &s3, 13);
        log(format!("p {}", tracker_line(p.o().tracker)));
        s1.o().finish_in_run = true;
        s2.o().finish_in_run = true;
        run_async(&s1, u32::MAX);
        run_async(&s2, u32::MAX);
        run_async(&s3, u32::MAX);
        c.pump(0);
        log(format!("p after s1 s2 {}", tracker_line(p.o().tracker)));
        finish(s3.0, WS_TIMED_OUT as i32);
        c.pump(0);
        show("p after s3", &[&s1, &s2, &s3]);
        c.pump(0);
        log(format!("p status {}", status(p.0)));
        let q = P::new(make(Kind::Tracking, "q"));
        set_container(&q, &c);
        set_completion(&q, Some(&parent_done));
        let s4 = new_op(Kind::Test, "s4", &c, &done);
        let s5 = new_op(Kind::Test, "s5", &c, &done);
        run_async(&q, u32::MAX);
        c.pump(0);
        track(&q, &s4, 1);
        track(&q, &s5, 2);
        run_async(&s4, u32::MAX);
        run_async(&s5, u32::MAX);
        c.pump(0);
        finish(q.0, WS_SUCCESS as i32);
        c.pump(0);
        show("q finished", &[&s4, &s5]);
        c.pump(0);
        show("q sub-ops delivered", &[&s4, &s5]);
        let r = P::new(make(Kind::Tracking, "r"));
        set_container(&r, &c);
        let s6 = new_op(Kind::Test, "s6", &c, &done);
        track(&r, &s6, 4);
        s6.o().finish_in_run = true;
        run_async(&s6, u32::MAX);
        c.pump(0);
        log(format!("r {}", tracker_line(r.o().tracker)));
        log("sub-ops released");
    }
    drop(c);
    log("trackers done");
}

fn ee_won_op_tracker_new_for_test() -> *mut EeWonOpTracker {
    // SAFETY: the table lives for the program
    unsafe { ee_won_op_tracker_new(hooks()) }
}

// ---- the socket threads: SocketThreadSimple (a Rust op set on a Rust thread) and the game's (sockthread.rs, through
// the core's table)

trait SocketThread {
    fn need_thread(&self) -> bool;
    fn add(&self, p: &P);
    fn remove(&self, p: &P);
    fn pump(&self, wait: u32);
    fn purge(&self);
    fn start(&self);
    fn stop(&self, wait: bool);
}

struct Simple {
    ops: Option<Box<EeWonSocketThread>>,
    thread: Option<Box<EeWonThread>>,
}
// SAFETY: the Rust objects are shared with the thread as in the C++ class
unsafe impl Send for Simple {}
unsafe impl Sync for Simple {}
unsafe fn simple_run(p: *mut c_void) {
    // SAFETY: the Simple the body was made with
    let s = unsafe { &*(p as *const Simple) };
    let th = s.thread.as_deref().unwrap();
    while !th.is_stopped() {
        ee_won_socket_thread_pump_wait(s.ops(), th, 20);
    }
}
fn simple_delete(_p: *mut c_void) {}
impl Simple {
    fn new() -> Box<Simple> {
        let mut s = Box::new(Simple { ops: Some(ee_won_socket_thread_new(core())), thread: None });
        let ctx = &mut *s as *mut Simple as *mut c_void;
        s.thread = Some(Box::new(EeWonThread::new(EeWonThreadBody {
            run: Some(simple_run),
            destroy: Some(simple_delete),
            context: ctx,
        })));
        s
    }
    fn ops(&self) -> &EeWonSocketThread {
        self.ops.as_deref().unwrap()
    }
}
impl Drop for Simple {
    fn drop(&mut self) {
        // ~SocketThreadSimple (every op held killed), then ~ThreadBase (dropped via field)
        drop(self.ops.take());
    }
}
impl SocketThread for Simple {
    fn need_thread(&self) -> bool {
        true
    }
    fn add(&self, p: &P) {
        ee_won_socket_thread_add(self.ops(), p.0)
    }
    fn remove(&self, p: &P) {
        ee_won_socket_thread_remove(self.ops(), p.0)
    }
    fn pump(&self, wait: u32) {
        let th = self.thread.as_deref().unwrap();
        ee_won_socket_thread_pump_wait(self.ops(), th, wait)
    }
    fn purge(&self) {
        ee_won_socket_thread_purge(self.ops())
    }
    fn start(&self) {
        unsafe { self.thread.as_deref().unwrap().start() }
    }
    fn stop(&self, wait: bool) {
        self.thread.as_deref().unwrap().stop(wait);
    }
}

struct Game {
    hooks: &'static ee_won_net::apicore::EeWonApiHooks,
    thread: usize,
}
impl Game {
    fn new() -> Box<Game> {
        let hooks = ee_won_api_socket_hooks();
        let thread = hooks.host.new_socket();
        Box::new(Game { hooks, thread })
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        self.hooks.host.delete(self.thread)
    }
}
impl SocketThread for Game {
    fn need_thread(&self) -> bool {
        self.hooks.host.need_thread(self.thread)
    }
    fn add(&self, p: &P) {
        self.hooks.host.add(self.thread, p.0 as usize)
    }
    fn remove(&self, p: &P) {
        self.hooks.host.remove(self.thread, p.0 as usize)
    }
    fn pump(&self, wait: u32) {
        self.hooks.host.pump(self.thread, wait)
    }
    fn purge(&self) {
        self.hooks.host.purge(self.thread)
    }
    fn start(&self) {
        self.hooks.host.start(self.thread)
    }
    fn stop(&self, wait: bool) {
        self.hooks.host.stop(self.thread, wait)
    }
}

fn flush_pumped(step: &str) {
    let mut p = std::mem::take(&mut *PUMPED.lock().unwrap());
    p.sort();
    for l in p {
        log(format!("{step}: {l}"));
    }
}

fn sock_state(p: &P) -> String {
    // SAFETY: a live socket op
    let t = unsafe { ee_won_socketop_in_socket_thread(p.o().sock) };
    format!(
        "{} status {} refs {} in thread {} pending {} killed {}",
        p.o().name,
        status(p.0),
        p.o().refs.load(Ordering::Acquire) - 1,
        t as i32,
        pending(p.0) as i32,
        killed(p.0) as i32
    )
}
fn sock_show(step: &str, ops: &[&P]) {
    let s: Vec<String> = ops.iter().map(|p| sock_state(p)).collect();
    log(format!("{step}: {}", s.join(" | ")));
}
fn new_script_op(name: &str, c: &Container, start: bool) -> P {
    let p = P::new(make(Kind::Script, name));
    set_container(&p, c);
    if start {
        run_async(&p, u32::MAX);
    }
    p
}

fn socket_threads<T: SocketThread>(make_thread: fn() -> Box<T>) {
    let c = Container::new();
    {
        let t = make_thread();
        log(format!("socket thread need thread {}", t.need_thread() as i32));
        let a = new_script_op("sa", &c, true);
        let b = new_script_op("sb", &c, true);
        let d = new_script_op("sd", &c, false);
        a.o().script = vec![WS_TIMED_OUT as i32, WS_SUCCESS as i32];
        b.o().script = vec![WS_TIMED_OUT as i32; 3];
        t.add(&a);
        t.add(&a);
        t.add(&b);
        t.add(&d);
        sock_show("added", &[&a, &b, &d]);
        t.pump(0);
        flush_pumped("pump 1");
        sock_show("pumped once", &[&a, &b, &d]);
        t.pump(0);
        flush_pumped("pump 2");
        sock_show("pumped twice", &[&a, &b, &d]);
        t.remove(&b);
        sock_show("sb removed", &[&b]);
        t.remove(&b);
        sock_show("sb removed again", &[&b]);
        t.pump(0);
        flush_pumped("pump 3");
        c.pump(0);
        sock_show("container pumped", &[&a, &b, &d]);
        let e = new_script_op("se", &c, true);
        e.o().script = vec![WS_TIMED_OUT as i32];
        e.o().finish_in_continue = true;
        t.add(&e);
        t.pump(0);
        flush_pumped("pump 4");
        sock_show("se finished in Continue", &[&e]);
        let f = new_script_op("sf", &c, true);
        let g = new_script_op("sg", &c, true);
        f.o().script = vec![WS_TIMED_OUT as i32];
        t.add(&f);
        t.add(&g);
        t.pump(0);
        flush_pumped("pump 5");
        t.purge();
        sock_show("purged", &[&f, &g]);
        t.pump(0);
        flush_pumped("pump after purge");
        c.pump(0);
        sock_show("purged delivered", &[&f, &g]);
        let h = new_script_op("sh", &c, true);
        h.o().script = vec![WS_TIMED_OUT as i32, WS_SUCCESS as i32];
        t.start();
        t.add(&h);
        let end = Instant::now() + PATIENCE;
        while status(h.0) == WS_PENDING as i32 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
        t.stop(true);
        PUMPED.lock().unwrap().clear();
        sock_show("sh finished on the thread", &[&h]);
        let k = new_script_op("sk", &c, true);
        k.o().script = vec![WS_TIMED_OUT as i32];
        t.add(&k);
        drop(t);
        sock_show("socket thread deleted", &[&k]);
        c.pump(0);
        sock_show("sk delivered", &[&k]);
    }
    drop(c);
    log("socket threads done");
}

#[test]
fn replays_golden_asyncop() {
    containers();
    timers();
    threads();
    op_cases();
    trackers();
    socket_threads(Simple::new);
    // the game's socket thread must log what SocketThreadSimple's phase did (the golden holds that phase once)
    let lines = LINES.lock().unwrap().clone();
    let start = lines.iter().rposition(|l| l == "trackers done").unwrap() + 1;
    let simple: Vec<String> = lines[start..].to_vec();
    socket_threads(Game::new);
    let mut all = LINES.lock().unwrap();
    let game: Vec<String> = all.split_off(lines.len());
    assert_eq!(game, simple, "the game's socket thread");
    let want: Vec<&str> = include_str!("../src/golden_asyncop.txt").lines().map(|l| l.trim_end_matches('\r')).collect();
    for (i, (g, w)) in all.iter().zip(want.iter()).enumerate() {
        assert_eq!(g, w, "line {}", i + 1);
    }
    assert_eq!(all.len(), want.len());
}
