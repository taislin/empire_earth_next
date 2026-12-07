//! `AuthContext`'s native host implementation over the library's core table.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Arc;

use crate::authflow::AuthFlowHost;
use crate::authobj::EeWonAuthCtx;
use crate::cppcore::{
    completion, core, hold, n_op_finish, n_op_kill, n_op_killed, n_op_run_async, n_op_set_completion, n_op_status,
    object_of, op, ref_add, ref_release, EeWonCoreObject,
};
use crate::hostop::{ee_won_hostop_num, EeWonHostOp};
use crate::peerobj::{self, EeWonAuthObj, PeerData};
use crate::rc::WonObj;

/// The auth context's Rust object (none for null).
fn auth_ctx(ctx: *mut c_void) -> Option<&'static EeWonAuthCtx> {
    let p = object_of(ctx, EeWonCoreObject::AuthCtx).cast::<EeWonAuthCtx>();
    // SAFETY: the context's live Rust object (the context is held by caller)
    unsafe { p.as_ref() }
}

/// A completion holding the context for its life; its call holds the op and the context (the by-value parameters)
/// and runs `call` on the context's Rust object.
fn ctx_completion(ctx: *mut c_void, call: fn(&EeWonAuthCtx, WonObj)) -> *mut c_void {
    let held = hold(ctx);
    completion(move |o| {
        let _param = hold(held.get());
        let _op = hold(o);
        if let Some(c) = auth_ctx(held.get()) {
            call(c, WonObj::of(o));
        }
    })
}

/// `new GetCertOp(context)`, the maker (one for the program)
pub type EeWonNewCertOp = unsafe fn(context: *mut c_void) -> *mut c_void;
static NEW_CERT_OP: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

fn new_cert_op(ctx: *mut c_void) -> *mut c_void {
    let f = NEW_CERT_OP.load(Ordering::Acquire);
    if f.is_null() {
        return null_mut();
    }
    // SAFETY: a maker stored by ee_won_authctx_new_core
    unsafe { std::mem::transmute::<*mut c_void, EeWonNewCertOp>(f)(ctx) }
}

pub(crate) struct NativeAuthHost(pub(crate) WonObj);

impl AuthFlowHost for NativeAuthHost {
    fn add_ref(&self, obj: WonObj) {
        ref_add(obj.ptr());
    }
    fn release(&self, obj: WonObj) {
        ref_release(obj.ptr());
    }
    fn op_kill(&self, o: WonObj) {
        n_op_kill(o.ptr());
    }
    fn op_killed(&self, o: WonObj) -> bool {
        n_op_killed(o.ptr())
    }
    fn op_status(&self, o: WonObj) -> i32 {
        n_op_status(o.ptr())
    }
    fn op_run_async(&self, o: WonObj, timeout: i32) {
        n_op_run_async(o.ptr(), timeout as _);
    }
    fn op_run(&self, o: WonObj, mode: i32, timeout: u32) -> i32 {
        op(o.ptr()).map_or(crate::status::WS_NONE as i32, |x| x.run(mode, timeout) as i32)
    }
    fn op_finish(&self, o: WonObj, status: i32) {
        n_op_finish(o.ptr(), status as _);
    }
    fn new_timer(&self) -> WonObj {
        // SAFETY: the table's contract
        let t = core().and_then(|c| c.new_op).map_or(null_mut(), |h| unsafe { h() });
        ref_add(t);
        // SAFETY: the new op takes the completion's reference
        unsafe { n_op_set_completion(t, ctx_completion(self.0.ptr(), EeWonAuthCtx::auto_refresh_callback)) };
        WonObj::of(t)
    }
    fn new_cert_op(&self, with_completion: bool) -> WonObj {
        let ctx = self.0.ptr();
        let o = new_cert_op(ctx);
        ref_add(o);
        if with_completion {
            // SAFETY: the new op
            unsafe { n_op_set_completion(o, ctx_completion(ctx, EeWonAuthCtx::get_cert_callback)) };
        }
        WonObj::of(o)
    }
    fn cert_peer_data(&self, o: WonObj) -> Option<Arc<PeerData>> {
        let h = object_of(o.ptr(), EeWonCoreObject::HostOp) as *const EeWonHostOp;
        if h.is_null() {
            return None;
        }
        // SAFETY: the op's live Rust op; its returned peer obj is adopted by take_peer
        unsafe {
            let p = ee_won_hostop_num(h, crate::certhost::EE_WON_GETCERT_PEER_DATA, 0) as isize as *mut EeWonAuthObj;
            peerobj::take_peer(p)
        }
    }
}

/// A new auth context object for `ctx` with its login secret file, its calls over the core table and the
/// certificate op's maker; one reference.
pub(crate) fn new_authctx_core(
    ctx: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    new_cert_op: Option<unsafe fn(context: *mut c_void) -> *mut c_void>,
    secret_file: &[u8],
) -> *const EeWonAuthCtx {
    crate::cppcore::bind(core);
    if let Some(f) = new_cert_op {
        NEW_CERT_OP.store(f as *mut c_void, Ordering::Release);
    }
    let host: Arc<dyn AuthFlowHost> = Arc::new(NativeAuthHost(WonObj::of(ctx)));
    Arc::into_raw(Arc::new(EeWonAuthCtx::new(host, secret_file)))
}

/// `AuthContext::Init`: creates the context with "_wonlogin.ks", registers it, sets its server list and
/// initializes the verifier key.
///
/// # Safety
/// `core` is the library's static table; `ctx` and `servers` are live objects.
pub unsafe fn ee_won_authctx_new_default(
    ctx: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    new_cert_op: Option<unsafe fn(context: *mut c_void) -> *mut c_void>,
    servers: *mut c_void,
) -> *const EeWonAuthCtx {
    let mut file = crate::hostnative::file_directory();
    file.extend_from_slice(b"_wonlogin.ks");
    let c = new_authctx_core(ctx, core, new_cert_op, &file);
    crate::objreg::enter(ctx, crate::cppcore::EeWonCoreObject::AuthCtx, c.cast());
    // SAFETY: `c` and `servers` are live
    unsafe { crate::authobj::ee_won_authctx_set_server_context(c, servers) };
    let dir = crate::hostnative::file_directory();
    crate::authobj::ee_won_auth_verifier_init(&dir);
    c
}

unsafe fn new_cert_op_made(ctx: *mut c_void) -> *mut c_void {
    // SAFETY: `ctx` is a live Rust-made `AuthContext` (`RcBoxed`)
    let core = unsafe { crate::rckind::boxed_data(ctx) } as *const EeWonAuthCtx;
    // SAFETY: `core` is live
    let servers = unsafe { crate::authobj::ee_won_authctx_server_context_borrowed(core) };
    // SAFETY: `servers` and `ctx` are live `RefCount*`s
    unsafe {
        crate::netmade::ee_won_netmade_host_op_init(
            crate::certhost::ee_won_hostop_getcert(),
            crate::hostbase::EeWonHostInit::GetCert,
            servers,
            ctx,
            0,
        )
    }
}

unsafe fn free_made_auth(data: *mut c_void) {
    crate::objreg::leave(data);
    // SAFETY: `data` came from `ee_won_authctx_new_default`
    unsafe { crate::authobj::ee_won_authctx_free(data as *const EeWonAuthCtx) };
}

/// A new Rust-made `AuthContext` (`EeWonRcKind::Boxed`, 0 references; R6 WON round 56).
pub fn ee_won_authctx_made_new() -> *mut c_void {
    crate::rckind::boxed_new(
        |rc| {
            let servers = crate::servctx::ee_won_ctx_make();
            // SAFETY: `rc` and `servers` are live Rust-made `RefCount*`s
            let c = unsafe {
                ee_won_authctx_new_default(rc, crate::cppcore::bound_core(), Some(new_cert_op_made), servers)
            };
            c.cast_mut().cast()
        },
        free_made_auth,
    )
}

/// The `EeWonAuthCtx*` inside a Rust-made `AuthContext*` (`RcBoxed`; null for null).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn made_auth_core(auth: *const c_void) -> *const EeWonAuthCtx {
    if auth.is_null() {
        return std::ptr::null();
    }
    // SAFETY: `auth` is a live Rust-made `AuthContext` (`RcBoxed`)
    unsafe { crate::rckind::boxed_data(auth) as *const EeWonAuthCtx }
}

#[cfg(test)]
#[path = "authcpp_tests.rs"]
mod tests;
