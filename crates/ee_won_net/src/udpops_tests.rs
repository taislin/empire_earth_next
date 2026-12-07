//! The two ops over stand-ins: each op, socket, manager and datagram is a counted object with a name; an op has a
//! status, a mode and a check (a status per first byte, or a throw on 'X'). The run paths, the receive's address and
//! check rules, the retransmits, the clean-ups, and every reference given back.

use super::*;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn log(s: String) {
    LOG.lock().unwrap().push(s);
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

struct Obj {
    name: String,
    refs: AtomicI32,
    status: Mutex<Status>,
    mode: i32,
    accept: Vec<(u8, Status)>,
    /// a reply wait's Rust object
    object: Mutex<usize>,
}
static ALL: Mutex<Vec<WonObj>> = Mutex::new(Vec::new());
fn new_obj(name: &str, mode: i32, accept: Vec<(u8, Status)>) -> WonObj {
    let o = Box::leak(Box::new(Obj {
        name: name.to_string(),
        refs: AtomicI32::new(0),
        status: Mutex::new(WS_NONE),
        mode,
        accept,
        object: Mutex::new(0),
    }));
    let p = WonObj::of((o as *const Obj).cast_mut().cast());
    ALL.lock().unwrap().push(p);
    p
}
fn o(p: WonObj) -> &'static Obj {
    unsafe { &*(p.ptr() as *const Obj) }
}
fn name(x: WonObj) -> String {
    if x.is_null() {
        "-".into()
    } else {
        o(x).name.clone()
    }
}

static SOCKETS: AtomicI32 = AtomicI32::new(0);
static WAITS: AtomicI32 = AtomicI32::new(0);

struct FakeUdpOpHost;

impl UdpOpHost for FakeUdpOpHost {
    fn ref_add(&self, x: WonObj) {
        o(x).refs.fetch_add(1, SeqCst);
    }
    fn ref_release(&self, x: WonObj) {
        o(x).refs.fetch_sub(1, SeqCst);
    }
    fn op_mode(&self, x: WonObj) -> i32 {
        o(x).mode
    }
    fn op_timeout(&self, _x: WonObj) -> i32 {
        500
    }
    fn op_status(&self, x: WonObj) -> Status {
        *o(x).status.lock().unwrap()
    }
    fn op_finish(&self, x: WonObj, s: Status) {
        log(format!("{} finish {s}", o(x).name));
        *o(x).status.lock().unwrap() = s;
    }
    fn op_run_async(&self, x: WonObj, t: i32) {
        log(format!("{} run {t}", o(x).name));
        *o(x).status.lock().unwrap() = WS_PENDING;
    }
    fn op_kill(&self, x: WonObj) {
        log(format!("{} kill", o(x).name));
        *o(x).status.lock().unwrap() = WS_KILLED;
    }
    fn recv_check(&self, x: WonObj, d: &[u8]) -> Option<Status> {
        let first = d.first().copied().unwrap_or(0);
        log(format!("{} checks {}", o(x).name, first as char));
        if first == b'X' {
            return None;
        }
        Some(o(x).accept.iter().find(|e| e.0 == first).map_or(WS_NONE, |e| e.1))
    }
    fn socket_new_bound(&self) -> WonObj {
        let n = SOCKETS.fetch_add(1, SeqCst);
        let x = new_obj(&format!("sock{n}"), 1, vec![]);
        o(x).refs.fetch_add(1, SeqCst);
        log(format!("new {}", o(x).name));
        x
    }
    fn socket_kill(&self, x: WonObj) {
        log(format!("{} kill", o(x).name));
    }
    fn socket_queue_recv(&self, s: WonObj, op: WonObj) {
        log(format!("{} recv for {}", o(s).name, o(op).name));
    }
    fn socket_send(&self, s: WonObj, b: WonObj, a: &EeWonIpAddr) {
        log(format!("{} send {} to {}", o(s).name, name(b), a.port()));
    }
    fn manager_queue(&self, m: WonObj, op: WonObj, t: u32) {
        log(format!("{} queue {} {t}", o(m).name, o(op).name));
    }
    fn manager_send(&self, m: WonObj, b: WonObj, a: &EeWonIpAddr) {
        log(format!("{} send {} to {}", o(m).name, name(b), a.port()));
    }
    fn new_wait(&self, r: WonObj, a: &EeWonIpAddr) -> WonObj {
        let n = WAITS.fetch_add(1, SeqCst);
        let x = new_obj(&format!("wait{n}"), 1, vec![]);
        o(x).refs.fetch_add(1, SeqCst);
        let w = Box::into_raw(Box::new(EeWonUdpRecvOp::new(x.ptr(), &HOOKS, Some(a))));
        *o(x).object.lock().unwrap() = w as usize;
        log(format!("new {} for {} from {}", o(x).name, o(r).name, a.port()));
        x
    }
    fn recv_object(&self, x: WonObj) -> *const EeWonUdpRecvOp {
        *o(x).object.lock().unwrap() as *const EeWonUdpRecvOp
    }
}

static HOOKS: FakeUdpOpHost = FakeUdpOpHost;

fn at(port: u16) -> EeWonIpAddr {
    let mut a = EeWonIpAddr::default();
    a.set_host_order(0x7f00_0001, port);
    a
}

/// frees the reply waits' objects, then checks that nothing holds a reference
fn all_given_back() {
    for x in ALL.lock().unwrap().drain(..) {
        let w = std::mem::take(&mut *o(x).object.lock().unwrap());
        if w != 0 {
            drop(unsafe { Box::from_raw(w as *mut EeWonUdpRecvOp) });
        }
    }
}

#[test]
fn the_receive_op_runs_on_a_manager_its_own_socket_or_a_given_one() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    take();
    SOCKETS.store(0, SeqCst);
    // blocking: refused
    let blk = new_obj("blk", OP_MODE_BLOCK, vec![]);
    let r = EeWonUdpRecvOp::new(blk.ptr(), &HOOKS, None);
    r.run();
    assert_eq!(take(), ["blk finish 100009"]);
    drop(r);
    // through a manager, with the op's time-out
    let op = new_obj("op", 1, vec![(b'A', WS_SUCCESS), (b'R', 100059)]);
    let m = new_obj("mgr", 1, vec![]);
    let r = EeWonUdpRecvOp::new(op.ptr(), &HOOKS, Some(&at(9)));
    r.set_manager(m);
    assert_eq!(o(m).refs.load(SeqCst), 1);
    r.run();
    assert_eq!(take(), ["mgr queue op 500"]);
    assert_eq!(r.socket(), WonObj::NULL);
    r.set_manager(WonObj::NULL);
    assert_eq!(o(m).refs.load(SeqCst), 0);
    // its own socket, made once
    r.run();
    r.run();
    assert_eq!(take(), ["new sock0", "sock0 recv for op", "sock0 recv for op"]);
    let s0 = r.socket();
    *o(op).status.lock().unwrap() = WS_PENDING;
    // another sender: received again; a refusal and a throw: again; an accepted one: finished, no message kept
    r.recv(b"A", &at(8));
    r.recv(b"Q", &at(9));
    r.recv(b"X", &at(9));
    r.recv(b"R", &at(9));
    assert_eq!(
        take(),
        [
            "sock0 recv for op",
            "op checks Q",
            "sock0 recv for op",
            "op checks X",
            "sock0 recv for op",
            "op checks R",
            "op finish 100059"
        ]
    );
    // not pending: ignored
    r.recv(b"A", &at(9));
    assert_eq!(take(), Vec::<String>::new());
    assert_eq!(r.msg(), WonObj::NULL);
    // the own socket is killed and let go
    r.cleanup();
    assert_eq!(take(), ["sock0 kill"]);
    assert_eq!(o(s0).refs.load(SeqCst), 0);
    r.cleanup();
    assert_eq!(take(), Vec::<String>::new());
    // a given socket stays; an address-less op takes any sender
    let given = new_obj("given", 1, vec![]);
    let any = new_obj("any", 1, vec![(b'A', WS_SUCCESS)]);
    let r2 = EeWonUdpRecvOp::new(any.ptr(), &HOOKS, None);
    r2.set_socket(given);
    r2.run();
    *o(any).status.lock().unwrap() = WS_PENDING;
    r2.recv(b"A", &at(3));
    r2.cleanup();
    assert_eq!(take(), ["given recv for any", "any checks A", "any finish 0"]);
    assert_eq!(o(given).refs.load(SeqCst), 1);
    // the message and the check are kept as given
    let d = new_obj("dgram", 1, vec![]);
    r2.set_msg(d);
    r2.set_verifier(11, 12);
    assert_eq!((r2.msg(), r2.verifier()), (d, (11, 12)));
    r2.set_address(&at(4));
    assert_eq!(r2.address().port(), 4);
    drop(r);
    drop(r2);
    for x in [blk, op, m, given, any, d] {
        assert_eq!(o(x).refs.load(SeqCst), 0, "{}", o(x).name);
    }
    all_given_back();
}

#[test]
fn the_request_retransmits_until_its_limit() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    take();
    SOCKETS.store(0, SeqCst);
    WAITS.store(0, SeqCst);
    let req = new_obj("req", 1, vec![]);
    let bytes = new_obj("bytes", 1, vec![]);
    let r = EeWonUdpSendRecvOp::new(req.ptr(), &HOOKS);
    assert_eq!((r.retry_limit(), r.attempts(), r.timeout()), (0, 0, 10000));
    r.set_address(&at(7));
    r.set_outgoing(bytes);
    r.set_retry_limit(2);
    r.set_timeout(60);
    // on its own socket: sent there, the wait given the socket
    r.run();
    assert_eq!(take(), ["new sock0", "new wait0 for req from 7", "sock0 send bytes to 7", "wait0 run 60"]);
    let w0 = r.recv_op();
    let obj0 = *o(w0).object.lock().unwrap() as *const EeWonUdpRecvOp;
    assert_eq!(unsafe { &*obj0 }.socket(), r.socket());
    *o(req).status.lock().unwrap() = WS_PENDING;
    // a stale wait's end is ignored; a time-out retransmits (twice), then WS_NoReply
    r.recv_done(bytes);
    *o(w0).status.lock().unwrap() = WS_TIMED_OUT;
    r.recv_done(w0);
    let w1 = r.recv_op();
    *o(w1).status.lock().unwrap() = WS_TIMED_OUT;
    r.recv_done(w1);
    let w2 = r.recv_op();
    *o(w2).status.lock().unwrap() = WS_TIMED_OUT;
    r.recv_done(w2);
    assert_eq!(
        take(),
        [
            "new wait1 for req from 7",
            "sock0 send bytes to 7",
            "wait1 run 60",
            "new wait2 for req from 7",
            "sock0 send bytes to 7",
            "wait2 run 60",
            "req finish 100015"
        ]
    );
    assert_eq!(r.attempts(), 2);
    r.cleanup();
    assert_eq!(take(), ["wait2 kill", "sock0 kill"]);
    assert_eq!((r.recv_op(), r.socket()), (WonObj::NULL, WonObj::NULL));
    // through a manager: the attempts start over; the wait's status ends the request
    let m = new_obj("mgr", 1, vec![]);
    r.set_manager(m);
    r.run();
    let w3 = r.recv_op();
    let obj3 = *o(w3).object.lock().unwrap() as *const EeWonUdpRecvOp;
    assert_eq!(unsafe { &*obj3 }.manager(), m);
    *o(req).status.lock().unwrap() = WS_PENDING;
    *o(w3).status.lock().unwrap() = WS_KILLED;
    r.recv_done(w3);
    assert_eq!(take(), ["new wait3 for req from 7", "mgr send bytes to 7", "wait3 run 60", "req finish 100002"]);
    assert_eq!(r.attempts(), 0);
    // blocking: refused
    let blk = new_obj("blk", OP_MODE_BLOCK, vec![]);
    let b = EeWonUdpSendRecvOp::new(blk.ptr(), &HOOKS);
    b.run();
    assert_eq!(take(), ["blk finish 100009"]);
    drop(b);
    drop(r);
    // the waits' C++ references: the request let them go; their objects hold the socket and manager they were given
    all_given_back();
    for x in [req, bytes, m, blk] {
        assert_eq!(o(x).refs.load(SeqCst), 0, "{}", o(x).name);
    }
}
