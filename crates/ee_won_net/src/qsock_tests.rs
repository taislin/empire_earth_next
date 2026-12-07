//! `EeWonQueueSocket` over scripted C++ objects: the queue's order, the completions it routes, the repeat op's
//! reruns, the close hook's kills and the references it holds (every one released at the end).

use super::*;
use std::sync::Mutex;

/// a scripted op, completion or socket
struct Obj {
    name: String,
    refs: i32,
    status: Status,
    killed: bool,
    completion: WonObj,
    timeout: u32,
    /// a completion's: the fast completion's original
    original: WonObj,
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static OBJS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static LOCK: Mutex<()> = Mutex::new(());

fn log(s: String) {
    LOG.lock().unwrap().push(s);
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}
fn obj<'a>(p: *mut c_void) -> &'a mut Obj {
    // SAFETY: the test's leaked objects
    unsafe { &mut *(p as *mut Obj) }
}
fn new_obj(name: &str) -> *mut c_void {
    let p = Box::into_raw(Box::new(Obj {
        name: name.into(),
        refs: 0,
        status: WS_NONE,
        killed: false,
        completion: WonObj::NULL,
        timeout: u32::MAX,
        original: WonObj::NULL,
    })) as usize;
    OBJS.lock().unwrap().push(p);
    p as *mut c_void
}
fn name(p: WonObj) -> String {
    if p.is_null() {
        "null".into()
    } else {
        obj(p.ptr()).name.clone()
    }
}

struct FakeQueueHost;

impl QueueSocketHost for FakeQueueHost {
    fn completion_add_ref(&self, p: WonObj) {
        obj(p.ptr()).refs += 1;
    }
    fn completion_release(&self, p: WonObj) {
        obj(p.ptr()).refs -= 1;
    }
    fn completion_call(&self, c: WonObj, op: WonObj) {
        log(format!("{} completes {} {}", obj(c.ptr()).name, obj(op.ptr()).name, obj(op.ptr()).status));
    }
    fn op_add_ref(&self, p: WonObj) {
        obj(p.ptr()).refs += 1;
    }
    fn op_release(&self, p: WonObj) {
        obj(p.ptr()).refs -= 1;
    }
    fn op_status(&self, op: WonObj) -> Status {
        obj(op.ptr()).status
    }
    fn op_killed(&self, op: WonObj) -> bool {
        obj(op.ptr()).killed
    }
    fn op_timeout(&self, op: WonObj) -> u32 {
        obj(op.ptr()).timeout
    }
    fn op_completion(&self, op: WonObj) -> WonObj {
        obj(op.ptr()).completion
    }
    fn op_set_completion(&self, op: WonObj, c: WonObj) {
        if !c.is_null() {
            obj(c.ptr()).refs += 1;
        }
        let old = std::mem::replace(&mut obj(op.ptr()).completion, c);
        if !old.is_null() {
            obj(old.ptr()).refs -= 1;
        }
    }
    fn op_set_timeout(&self, op: WonObj, t: u32) {
        obj(op.ptr()).timeout = t;
    }
    fn op_run_async(&self, op: WonObj, t: i32) {
        let o = obj(op.ptr());
        log(format!("run {} {} via {}", o.name, t, name(o.completion)));
        o.status = WS_PENDING;
    }
    fn op_kill(&self, op: WonObj) {
        let o = obj(op.ptr());
        log(format!("kill {} via {}", o.name, name(o.completion)));
        o.killed = true;
        o.status = WS_KILLED;
    }
    fn op_force_finish(&self, op: WonObj, s: Status) {
        let o = obj(op.ptr());
        log(format!("force {} {} via {}", o.name, s, name(o.completion)));
    }
    fn op_set_socket(&self, _op: WonObj, _s: WonObj) {}
    fn op_duplicate(&self, op: WonObj) -> WonObj {
        let n = format!("{}'", obj(op.ptr()).name);
        log(format!("dup {n}"));
        WonObj::of(new_obj(&n))
    }
    fn fast_original(&self, c: WonObj) -> WonObj {
        obj(c.ptr()).original
    }
    fn new_op_completion(&self, _s: WonObj) -> WonObj {
        WonObj::of(new_obj("socket"))
    }
    fn new_fast_completion(&self, _s: WonObj, original: WonObj) -> WonObj {
        let c = new_obj("fast");
        obj(c).original = original;
        if !original.is_null() {
            obj(original.ptr()).refs += 1;
        }
        WonObj::of(c)
    }
    fn new_close_timer(&self, _s: WonObj) -> WonObj {
        WonObj::of(new_obj("timer"))
    }
    fn new_queue_close_op(&self, _s: WonObj) -> WonObj {
        WonObj::of(new_obj("queueclose"))
    }
    fn new_close_op(&self, _s: WonObj) -> WonObj {
        WonObj::of(new_obj("closeop"))
    }
    fn socket_close(&self, _s: WonObj) {
        log("socket close".into());
    }
    fn socket_valid(&self, _s: WonObj) -> bool {
        true
    }
    fn socket_datagram(&self, _s: WonObj) -> bool {
        false
    }
}

static HOOKS: FakeQueueHost = FakeQueueHost;

fn queue() -> EeWonQueueSocket {
    // SAFETY: a plain platform call (leaked with the test)
    let lock = unsafe { plat::PlatMutexCreate() };
    EeWonQueueSocket::new(new_obj("q"), &HOOKS, lock)
}

#[test]
fn the_queue_runs_its_ops_in_order() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    take();
    let q = queue();
    let default = new_obj("default");
    q.set_queue_completion(default);
    let a = new_obj("a");
    let b = new_obj("b");
    let own = new_obj("own");
    HOOKS.op_set_completion(WonObj::of(b), WonObj::of(own));
    q.queue_op(a, 100);
    q.queue_op(b, 200);
    assert_eq!(take(), ["run a 100 via socket"]);
    obj(a).status = WS_SUCCESS;
    q.op_callback(a);
    assert_eq!(take(), ["run b 200 via socket", "default completes a 0"]);
    // the close hook kills the running op with its own completion back
    let c = new_obj("c");
    q.queue_op(c, 300);
    q.close_hook();
    assert_eq!(take(), ["kill b via own", "kill c via default"]);
    // the killed queued op's callback: a close (the socket is not closing by itself here)
    assert_eq!(obj(b).refs, 0);
    drop(q);
    for o in [a, b, c] {
        assert_eq!(obj(o).refs, 0, "{}", obj(o).name);
    }
    OBJS.lock().unwrap().clear();
}

#[test]
fn the_repeat_op_reruns_its_copies_and_a_failure_closes() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    take();
    let q = queue();
    let rep = new_obj("repeat");
    let close = new_obj("close");
    q.set_repeat_completion(rep);
    q.set_close_completion(close);
    let r = new_obj("r");
    q.set_repeat_op(r);
    assert_eq!(take(), ["run r -1 via socket"]);
    obj(r).status = WS_SUCCESS;
    q.op_callback(r);
    assert_eq!(take(), ["dup r'", "run r' -1 via socket", "repeat completes r 0"]);
    assert_eq!(obj(r).refs, 0);
    // a failure of the copy drops the repeat op, closes the socket and reports it
    let r2 = q.slot(Slot::RepeatOp).ptr();
    obj(r2).status = WS_TIMED_OUT;
    q.op_callback(r2);
    assert_eq!(take(), ["repeat completes r' 100001", "socket close", "force closeop 100001 via close"]);
    assert!(q.slot(Slot::RepeatOp).is_null());
    // a queued close kills the repeat op (a new one here) and queues its own op
    let r3 = new_obj("r3");
    q.set_repeat_op(r3);
    q.queue_close(-1);
    assert_eq!(take(), ["run r3 -1 via socket", "kill r3 via socket", "run queueclose -1 via socket"]);
    // the close timer: started, replaced, expired
    q.start_close_timer(50);
    let t1 = q.slot(Slot::CloseTimer).ptr();
    q.start_close_timer(60);
    let t2 = q.slot(Slot::CloseTimer).ptr();
    assert_eq!(take(), ["run timer 50 via null", "kill timer via null", "run timer 60 via null"]);
    obj(t1).status = WS_TIMED_OUT;
    q.close_timer_callback(t1);
    assert!(take().is_empty(), "an old timer does nothing");
    obj(t2).status = WS_TIMED_OUT;
    q.close_timer_callback(t2);
    assert_eq!(take(), ["socket close", "force closeop 100002 via close"]);
    assert_eq!(obj(t2).refs, 0);
    q.kill_hook();
    drop(q);
    assert_eq!(obj(rep).refs, 0);
    assert_eq!(obj(close).refs, 2, "the two scripted close ops keep their completion");
    OBJS.lock().unwrap().clear();
}

#[test]
fn a_fast_op_runs_now_and_routes_to_its_original() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    take();
    let q = queue();
    let own = new_obj("own");
    let f = new_obj("f");
    HOOKS.op_set_completion(WonObj::of(f), WonObj::of(own));
    q.queue_op_fast(f, 70);
    assert_eq!(take(), ["run f 70 via fast"]);
    assert_eq!(*q.slot(Slot::QueueOp), WonObj::of(f), "pending: it is the queued op");
    obj(f).status = WS_SUCCESS;
    // an op that is neither the queued nor the repeat op goes to its fast completion's original
    let g = new_obj("g");
    HOOKS.op_set_completion(WonObj::of(g), WonObj::of(own));
    let fast = HOOKS.new_fast_completion(WonObj::NULL, WonObj::of(own));
    HOOKS.op_set_completion(WonObj::of(g), fast);
    obj(g).status = WS_SUCCESS;
    q.op_callback(g);
    assert_eq!(take(), ["own completes g 0"]);
    drop(q);
    OBJS.lock().unwrap().clear();
}

#[test]
fn a_lan_socket_links_its_client_both_ways() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    static LINKS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    unsafe extern "C" fn link(c: *mut c_void, s: *mut c_void) {
        LINKS.lock().unwrap().push((c as usize, s as usize));
    }
    unsafe extern "C" fn lan_add_ref(p: *mut c_void) {
        obj(p).refs += 1;
    }
    unsafe extern "C" fn lan_release(p: *mut c_void) {
        obj(p).refs -= 1;
    }
    static LAN: EeWonLanSocketHooks = EeWonLanSocketHooks {
        client_add_ref: Some(lan_add_ref),
        client_release: Some(lan_release),
        client_set_socket: Some(link),
    };
    let socket = new_obj("lan");
    let l = EeWonLanSocket::new(socket, &LAN);
    assert!(l.client().is_null() && l.last_message_time() == 0);
    let a = new_obj("a");
    let b = new_obj("b");
    l.set_client(a);
    l.set_client(b);
    assert_eq!((obj(a).refs, obj(b).refs), (0, 1));
    let (a, b, s) = (a as usize, b as usize, socket as usize);
    assert_eq!(*LINKS.lock().unwrap(), [(a, s), (a, 0), (b, s)]);
    l.set_last_message_time(1234);
    assert_eq!(l.last_message_time(), 1234);
    drop(l);
    assert_eq!(obj(b as *mut c_void).refs, 0);
    assert_eq!(LINKS.lock().unwrap().len(), 3, "no unlink at the destruction");
    OBJS.lock().unwrap().clear();
}
