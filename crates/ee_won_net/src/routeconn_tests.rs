//! `EeWonRouteConn` over scripted C++ ops: the completions an op gets, the list's order, the dispatch (taken,
//! not wanted, waiting for more, a read past the end), unsolicited and derived messages, the close and kill hooks
//! and the references the object holds (every one released at the end).

use super::*;
use crate::routemsg::{EE_WON_RT_DONT_WANT, EE_WON_RT_NEED_MORE};
use std::sync::Mutex;

/// a scripted op or completion
struct Obj {
    name: String,
    refs: i32,
    completion: usize,
    op_type: i32,
    derived: bool,
    /// what HandleReply answers, in turn (None: a ReadBufferException)
    replies: Vec<Option<i32>>,
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LOCK: Mutex<()> = Mutex::new(());
/// the notification ops the hook made, by name
static MADE: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// whether derived messages make an op
static DERIVED_OPS: Mutex<bool> = Mutex::new(true);

fn log(s: String) {
    LOG.lock().unwrap().push(s);
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}
fn obj<'a>(p: usize) -> &'a mut Obj {
    // SAFETY: the test's leaked objects
    unsafe { &mut *(p as *mut Obj) }
}
fn new_obj(name: &str, op_type: i32, replies: &[Option<i32>]) -> usize {
    Box::into_raw(Box::new(Obj {
        name: name.into(),
        refs: 0,
        completion: 0,
        op_type,
        derived: false,
        replies: replies.to_vec(),
    })) as usize
}
fn name(p: usize) -> String {
    if p == 0 {
        "null".into()
    } else {
        obj(p).name.clone()
    }
}

struct FakeRouteHost;

impl RouteConnHost for FakeRouteHost {
    fn add_ref(&self, p: WonObj) {
        obj(p.addr()).refs += 1;
    }
    fn release(&self, p: WonObj) {
        obj(p.addr()).refs -= 1;
    }
    fn op_kill(&self, p: WonObj) {
        log(format!("kill {}", name(p.addr())));
    }
    fn op_completion(&self, p: WonObj) -> WonObj {
        WonObj::from_addr(obj(p.addr()).completion)
    }
    fn op_set_completion(&self, p: WonObj, c: WonObj) {
        obj(p.addr()).completion = c.addr();
    }
    fn op_type(&self, p: WonObj) -> i32 {
        obj(p.addr()).op_type
    }
    fn op_derived(&self, p: WonObj) -> bool {
        obj(p.addr()).derived
    }
    fn handle_reply(&self, p: WonObj, t: u8, data: &[u8], pos: usize) -> Option<i32> {
        let o = obj(p.addr());
        let r = if o.replies.is_empty() { Some(EE_WON_RT_DONT_WANT) } else { o.replies.remove(0) };
        log(format!("{} reply {t} {} at {pos} -> {r:?}", o.name, data.len()));
        r
    }
    fn op_end(&self, p: WonObj, unsolicited: bool, status: i32) {
        let how = if unsolicited { "force finish" } else { "finish" };
        log(format!("{how} {} {status} via {}", name(p.addr()), name(obj(p.addr()).completion)));
    }
    fn op_complete(&self, p: WonObj) {
        log(format!("complete {}", name(p.addr())));
    }
    fn complete_hook(&self, _c: WonObj, p: WonObj) {
        log(format!("hook {}", name(p.addr())));
    }
    fn new_unsolicited(&self, _c: WonObj, kind: i32, t: u8) -> WonObj {
        if kind == -1 && !*DERIVED_OPS.lock().unwrap() {
            return WonObj::NULL;
        }
        let p = new_obj(&format!("notice {kind} for {t}"), if kind == -1 { 60 } else { 10 }, &[Some(0)]);
        obj(p).derived = kind == -1;
        obj(p).refs = 1;
        MADE.lock().unwrap().push(p);
        WonObj::from_addr(p)
    }
    fn server_close_hook(&self, _c: WonObj) {
        log("server close hook".into());
    }
    fn server_kill_hook(&self, _c: WonObj) {
        log("server kill hook".into());
    }
}

static HOOKS: FakeRouteHost = FakeRouteHost;

fn with_conn(f: impl FnOnce(&EeWonRouteConn)) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    take();
    MADE.lock().unwrap().clear();
    *DERIVED_OPS.lock().unwrap() = true;
    // SAFETY: a fresh platform mutex for the test (recursive, as the socket's)
    let lock = unsafe { plat::PlatMutexCreate() };
    let c = EeWonRouteConn::new(std::ptr::null_mut(), &HOOKS, lock);
    f(&c);
    drop(c);
    // SAFETY: created above, no longer used
    unsafe { plat::PlatMutexDestroy(lock) };
}

#[test]
fn ops_get_their_own_their_types_or_the_default_completion() {
    with_conn(|c| {
        let typed = new_obj("typed", 0, &[]);
        let default = new_obj("default", 0, &[]);
        let own = new_obj("own", 0, &[]);
        c.set_completion(35, typed as *mut c_void);
        c.set_completion(-1, default as *mut c_void);
        c.set_completion(61, own as *mut c_void);
        assert_eq!((obj(typed).refs, obj(default).refs, obj(own).refs), (1, 1, 0));
        let a = new_obj("a", 35, &[]);
        let b = new_obj("b", 20, &[]);
        let d = new_obj("d", 99, &[]);
        let e = new_obj("e", 35, &[]);
        obj(e).completion = own;
        for o in [a, b, d, e] {
            c.add_op(o as *mut c_void);
        }
        assert_eq!([a, b, d, e].map(|o| name(obj(o).completion)), ["typed", "default", "default", "own"]);
        assert_eq!(c.st().ops, [a, b, d, e].map(WonObj::from_addr));
        // the kill hook drops every completion, the close hook kills the ops in order and empties the list
        c.kill_hook();
        assert_eq!((obj(typed).refs, obj(default).refs), (0, 0));
        assert_eq!(take(), ["server kill hook"]);
        c.close_hook();
        assert_eq!(take(), ["kill a", "kill b", "kill d", "kill e", "server close hook"]);
        assert_eq!([a, b, d, e].map(|o| obj(o).refs), [0, 0, 0, 0]);
    });
}

#[test]
fn a_reply_goes_to_the_first_op_that_wants_it() {
    with_conn(|c| {
        let default = new_obj("default", 0, &[]);
        c.set_completion(-1, default as *mut c_void);
        let a = new_obj("a", 20, &[Some(EE_WON_RT_DONT_WANT), Some(EE_WON_RT_NEED_MORE)]);
        let b = new_obj("b", 35, &[Some(-1)]);
        c.add_op(a as *mut c_void);
        c.add_op(b as *mut c_void);
        // an unknown type with no notification: a does not want it, b finishes with -1
        c.msg_callback(&[3, 7, 200, 9]);
        assert_eq!(
            take(),
            [
                "a reply 200 4 at 3 -> Some(100104)",
                "b reply 200 4 at 3 -> Some(-1)",
                "finish b -1 via default",
                "hook b",
                "complete b",
            ]
        );
        assert_eq!(c.st().ops, [WonObj::from_addr(a)]);
        assert_eq!(obj(b).refs, 0);
        // a waits for more: it stays
        c.msg_callback(&[3, 7, 201]);
        assert_eq!(take(), ["a reply 201 3 at 3 -> Some(100105)"]);
        assert_eq!(c.st().ops, [WonObj::from_addr(a)]);
        // a short header: nothing
        c.msg_callback(&[3, 7]);
        assert!(take().is_empty());
        // a derived message is not offered to a solicited op (no derived op made here)
        *DERIVED_OPS.lock().unwrap() = false;
        c.msg_callback(&[3, 8, 5]);
        assert!(take().is_empty());
        c.close_hook();
        take();
        assert_eq!(obj(a).refs, 0);
    });
}

#[test]
fn a_notification_goes_first_and_is_forced_to_finish() {
    with_conn(|c| {
        let typed = new_obj("left", 0, &[]);
        c.set_completion(10, typed as *mut c_void);
        let a = new_obj("a", 35, &[]);
        c.add_op(a as *mut c_void);
        c.msg_callback(&[3, 7, 10, 5, 0]);
        let n = MADE.lock().unwrap()[0];
        assert_eq!(name(n), "notice 24 for 10");
        assert_eq!(
            take(),
            [
                "notice 24 for 10 reply 10 5 at 3 -> Some(0)",
                "force finish notice 24 for 10 0 via left",
                "hook notice 24 for 10",
                "complete notice 24 for 10"
            ]
        );
        assert_eq!(obj(n).refs, 0);
        assert_eq!(c.st().ops, [WonObj::from_addr(a)]);
        // a derived message: the derived op, which only derived ops see
        c.msg_callback(&[3, 8, 9, 1]);
        let d = MADE.lock().unwrap()[1];
        assert_eq!(
            take(),
            [
                "notice -1 for 9 reply 9 4 at 3 -> Some(0)",
                "force finish notice -1 for 9 0 via null",
                "hook notice -1 for 9",
                "complete notice -1 for 9"
            ]
        );
        assert_eq!(obj(d).refs, 0);
        c.close_hook();
        take();
    });
}

#[test]
fn a_read_past_the_end_finishes_the_op_with_the_last_status() {
    with_conn(|c| {
        let a = new_obj("a", 20, &[Some(EE_WON_RT_DONT_WANT)]);
        let b = new_obj("b", 35, &[None]);
        c.add_op(a as *mut c_void);
        c.add_op(b as *mut c_void);
        c.msg_callback(&[3, 7, 66]);
        assert_eq!(
            take(),
            [
                "a reply 66 3 at 3 -> Some(100104)",
                "b reply 66 3 at 3 -> None",
                "finish b 100104 via null",
                "complete b"
            ]
        );
        // the first op's read fails: no status yet, an unpack failure
        let e = new_obj("e", 35, &[None]);
        c.add_op(e as *mut c_void);
        c.close_hook();
        take();
        c.add_op(e as *mut c_void);
        c.msg_callback(&[3, 7, 66]);
        assert_eq!(
            take(),
            [
                "e reply 66 3 at 3 -> None",
                format!("finish e {EE_WON_RT_UNPACK_FAILURE} via null").as_str(),
                "complete e"
            ]
        );
        assert_eq!([a, b, e].map(|o| obj(o).refs), [0, 0, 0]);
    });
}

#[test]
fn the_object_releases_what_it_holds() {
    let mut held = Vec::new();
    with_conn(|c| {
        let d = new_obj("default", 0, &[]);
        let t = new_obj("typed", 0, &[]);
        let a = new_obj("a", 3, &[]);
        c.set_completion(-1, d as *mut c_void);
        c.set_completion(60, t as *mut c_void);
        c.add_op(a as *mut c_void);
        held = vec![d, t, a];
    });
    for h in held {
        assert_eq!(obj(h).refs, 0, "{}", name(h));
    }
}
