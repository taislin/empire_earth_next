//! `HTTPSession`'s and `HTTPConnection`'s native host implementations over the library's core table.

use std::ffi::c_void;
use std::ptr::null_mut;

use ee_base::plat_sys::thread::imp as plat;

use crate::cppcore::{
    completion, core, hold, n_completion_call, n_op_completion, n_op_force_finish, n_op_kill, n_op_set_completion,
    n_op_status, object_of, op, ref_add, ref_release, socket, EeWonCoreHooks, EeWonCoreObject,
};
use crate::hostop::{ee_won_hostop_num, ee_won_hostop_set, EeWonHostOp};
use crate::httpengine::{EeWonHttpConn, EeWonHttpSession, HttpConnHost, HttpObj, HttpSessionHost};
use crate::httpget::{
    EE_WON_HTTPGET_CLOSE, EE_WON_HTTPGET_HOST, EE_WON_HTTPGET_MODE, EE_WON_HTTPGET_RANGE_RESUME, EE_WON_HTTPGET_SOCKET,
};

fn lock_of(o: HttpObj) -> *mut plat::PlatMutex {
    object_of(o.ptr(), EeWonCoreObject::Lock).cast()
}

fn lock_obj(o: HttpObj) {
    let m = lock_of(o);
    if !m.is_null() {
        // SAFETY: the object's live mutex
        unsafe { plat::PlatMutexLock(m) };
    }
}

fn unlock_obj(o: HttpObj) {
    let m = lock_of(o);
    if !m.is_null() {
        // SAFETY: locked by lock_obj
        unsafe { plat::PlatMutexUnlock(m) };
    }
}

fn host_op(o: HttpObj) -> *const EeWonHostOp {
    object_of(o.ptr(), EeWonCoreObject::HostOp).cast()
}

fn set_num(o: HttpObj, which: i32, num: i64, obj: *mut c_void) {
    let h = host_op(o);
    if !h.is_null() {
        // SAFETY: the op's live Rust op
        unsafe { ee_won_hostop_set(h, which, num, std::ptr::null(), 0, std::ptr::null(), obj) };
    }
}

fn conn_of(c: HttpObj) -> Option<&'static EeWonHttpConn> {
    let p = object_of(c.ptr(), EeWonCoreObject::HttpConn).cast::<EeWonHttpConn>();
    // SAFETY: the connection's live Rust object (caller holds a reference to `c`)
    unsafe { p.as_ref() }
}

pub(crate) struct NativeHttpConn(pub(crate) HttpObj);

impl HttpConnHost for NativeHttpConn {
    fn lock(&self) {
        lock_obj(self.0);
    }
    fn unlock(&self) {
        unlock_obj(self.0);
    }
    fn add_ref(&self, obj: HttpObj) {
        ref_add(obj.ptr());
    }
    fn release(&self, obj: HttpObj) {
        ref_release(obj.ptr());
    }
    fn op_status(&self, o: HttpObj) -> i32 {
        n_op_status(o.ptr())
    }
    fn op_kill(&self, o: HttpObj) {
        n_op_kill(o.ptr());
    }
    fn op_force_finish(&self, o: HttpObj, status: i32) {
        n_op_force_finish(o.ptr(), status as _);
    }
    fn op_completion(&self, o: HttpObj) -> Option<HttpObj> {
        let c = n_op_completion(o.ptr());
        if c.is_null() {
            return None;
        }
        ref_add(c);
        Some(HttpObj(c))
    }
    fn op_set_completion(&self, o: HttpObj, comp: Option<HttpObj>) {
        // SAFETY: the op
        unsafe { n_op_set_completion(o.ptr(), comp.map_or(null_mut(), HttpObj::ptr)) };
    }
    fn op_set_conn_completion(&self, o: HttpObj) {
        let held = hold(self.0.ptr());
        let c = completion(move |x| {
            let _param = hold(held.get());
            let _op = hold(x);
            if let Some(impl_) = conn_of(HttpObj(held.get())) {
                impl_.op_callback(HttpObj(x));
            }
        });
        // SAFETY: the op takes the completion's reference
        unsafe { n_op_set_completion(o.ptr(), c) };
    }
    fn op_prepare(&self, o: HttpObj, sock: Option<HttpObj>) {
        set_num(o, EE_WON_HTTPGET_CLOSE, 0, null_mut());
        set_num(o, EE_WON_HTTPGET_RANGE_RESUME, 0, null_mut());
        set_num(o, EE_WON_HTTPGET_SOCKET, 0, sock.map_or(null_mut(), HttpObj::ptr));
    }
    fn op_run_async(&self, o: HttpObj) {
        if let Some(x) = op(o.ptr()) {
            x.run(1, x.timeout());
        }
    }
    fn op_socket(&self, o: HttpObj) -> Option<HttpObj> {
        let h = host_op(o);
        if h.is_null() {
            return None;
        }
        // SAFETY: the op's live Rust op
        let s = unsafe { ee_won_hostop_num(h, EE_WON_HTTPGET_SOCKET, 0) } as isize as *mut c_void;
        if s.is_null() || !socket(s).is_some_and(|x| x.is_connected()) {
            return None;
        }
        ref_add(s);
        Some(HttpObj(s))
    }
    fn op_set_mode(&self, o: HttpObj, mode: i32) {
        let m = if mode == 2 {
            2
        } else if mode == 0 {
            0
        } else {
            1
        };
        set_num(o, EE_WON_HTTPGET_MODE, m, null_mut());
    }
    fn complete(&self, comp: HttpObj, o: HttpObj) {
        // SAFETY: the completion and op
        unsafe { n_completion_call(comp.ptr(), o.ptr()) };
    }
    fn socket_kill(&self, s: HttpObj) {
        if let Some(x) = socket(s.ptr()) {
            x.kill();
        }
    }
    fn now(&self) -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
}

pub(crate) struct NativeHttpSession(pub(crate) HttpObj);

impl HttpSessionHost for NativeHttpSession {
    fn lock(&self) {
        lock_obj(self.0);
    }
    fn unlock(&self) {
        unlock_obj(self.0);
    }
    fn add_ref(&self, obj: HttpObj) {
        ref_add(obj.ptr());
    }
    fn release(&self, obj: HttpObj) {
        ref_release(obj.ptr());
    }
    fn op_host(&self, o: HttpObj) -> Vec<u8> {
        let h = host_op(o);
        if h.is_null() {
            Vec::new()
        } else {
            // SAFETY: the op's live Rust op
            unsafe { &*h }.bytes(EE_WON_HTTPGET_HOST, 0).unwrap_or_default()
        }
    }
    fn new_conn(&self) -> HttpObj {
        // SAFETY: the table's contract
        let c = core().and_then(|x| x.new_http_conn).map_or(null_mut(), |h| unsafe { h() });
        ref_add(c);
        HttpObj(c)
    }
    fn conn_queue_op(&self, conn: HttpObj, o: HttpObj) {
        if let Some(x) = conn_of(conn) {
            x.queue_op(o);
        }
    }
    fn conn_kill(&self, conn: HttpObj) {
        if let Some(x) = conn_of(conn) {
            x.kill();
        }
    }
    #[cfg(test)]
    fn conn_num_ops(&self, conn: HttpObj) -> i32 {
        conn_of(conn).map_or(0, EeWonHttpConn::num_ops)
    }
}

/// A new connection object for the reference `conn`, its calls over the core table.
pub(crate) fn new_conn(conn: *mut c_void, core: *const EeWonCoreHooks) -> Box<EeWonHttpConn> {
    crate::cppcore::bind(core);
    Box::new(EeWonHttpConn::new(Box::new(NativeHttpConn(HttpObj(conn)))))
}

/// A new session object for the reference `session`, its calls over the core table.
pub(crate) fn new_session(session: *mut c_void, core: *const EeWonCoreHooks) -> Box<EeWonHttpSession> {
    crate::cppcore::bind(core);
    Box::new(EeWonHttpSession::new(Box::new(NativeHttpSession(HttpObj(session)))))
}

#[cfg(test)]
#[path = "httpcpp_tests.rs"]
mod tests;
