//! The 32 bits after the reference count identify which destructor releases
//! a Rust-owned object. Keep the explicit numeric values stable across the
//! lobby and network crates, including the gaps left by the retired toolkit.

/// A Rust-made RefCount's kind.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRcKind {
    /// A lobby text handle (ee_won_lobby::text_handle).
    Text = 0,
    /// a network completion (opobj.rs)
    Completion = 32,
    /// an HTTP connection's or session's reference (rustref.rs, R6 WON lobby and network round 46)
    RustRef = 33,
    /// a server list's context (servctx.rs, R6 WON lobby and network round 46)
    ServerContext = 34,
    /// the op, socket and routing classes the game makes (netmade.rs, R6 WON round 53): `AsyncOp`, `SocketOp`,
    /// `UDPManagerRecvOp`, `UDPManagerSendRecvOp`, `RoutingOp`, `RustServerOp` (the ops, in this order: netmade.rs
    /// frees by it), `AsyncSocket`, `QueueSocket`, `BlockingSocket`, `LobbyLanSocket`, `RoutingConnection` and
    /// `UDPManager`
    NetOp = 35,
    NetSocketOp = 36,
    NetUdpRecvOp = 37,
    NetUdpSendRecvOp = 38,
    NetRouteOp = 39,
    NetHostOp = 40,
    NetSocket = 41,
    NetQueueSocket = 42,
    NetBlockingSocket = 43,
    NetLanSocket = 44,
    NetRouteConn = 45,
    NetUdpManager = 46,
    /// a Rust object of a higher crate held by a RefCount ([`boxed_new`]; the lobby's saved-game transfer,
    /// `EELobbyFileTransfer`: R6 WON round 54)
    Boxed = 47,
    /// a plain `ConfigObject` of the game (cfgobject.rs `made_new`: R6 WON round 55)
    CfgObject = 100,
    /// a game `ConfigObject` subclass over one Rust object (cfgobject.rs `made_new_ext`: ResourceConfig, LobbyConfig)
    CfgObjectExt = 101,
    /// a Rust-made RefCount with two pointer slots (`data` at +16, `extra` at +24; [`boxed_new_extra`]: model
    /// shells, `LobbyGame` with `mEE`, `LobbyLanClient` with `mSocket`, R6 WON round 56)
    BoxedExtra = 103,
}

impl EeWonRcKind {
    /// Whether a Rust-made RefCount of the kind `raw` is the network's (freed by [`crate::rckind::free_net`]).
    pub const fn is_net(raw: u32) -> bool {
        raw == Self::Completion as u32
            || raw == Self::RustRef as u32
            || raw == Self::ServerContext as u32
            || raw == Self::Boxed as u32
            || raw == Self::CfgObject as u32
            || raw == Self::CfgObjectExt as u32
            || raw == Self::BoxedExtra as u32
            || crate::netmade::is_made(raw)
    }
}

/// Releases the final reference to a network object by its kind.
///
/// # Safety
/// `p` is a Rust-made RefCount of a network kind ([`EeWonRcKind::is_net`]) whose last reference went.
pub unsafe fn free_net(p: *mut std::ffi::c_void, kind: u32) {
    if kind == EeWonRcKind::Boxed as u32 {
        // SAFETY: the contract: one boxed_new made
        let b = unsafe { Box::from_raw(p as *mut RcBoxed) };
        // SAFETY: its object, freed once by the free it was made with
        unsafe { (b.free)(b.data) };
    } else if kind == EeWonRcKind::BoxedExtra as u32 {
        // SAFETY: the contract: one boxed_new_extra made
        let b = unsafe { Box::from_raw(p as *mut RcBoxedExtra) };
        // SAFETY: its objects, freed once by the free it was made with
        unsafe { (b.free)(b.data, b.extra) };
    } else if kind == EeWonRcKind::CfgObjectExt as u32 {
        // SAFETY: the contract: one cfgobject.rs made
        unsafe { crate::cfgobject::free_made_ext(p) }
    } else if kind == EeWonRcKind::CfgObject as u32 {
        // SAFETY: the contract: one cfgobject.rs made
        unsafe { crate::cfgobject::free_made(p) }
    } else if crate::netmade::is_made(kind) {
        // SAFETY: the contract: one netmade.rs made
        unsafe { crate::netmade::free_rc(p) }
    } else if kind == EeWonRcKind::ServerContext as u32 {
        // SAFETY: the contract: one servctx.rs made
        unsafe { crate::servctx::free_rc(p) }
    } else if kind == EeWonRcKind::RustRef as u32 {
        // SAFETY: the contract: one rustref.rs made
        unsafe { crate::rustref::free_rc(p) }
    } else {
        // SAFETY: the contract: one opobj.rs made
        unsafe { crate::opobj::ee_won_completion_free_rc(p) }
    }
}

impl EeWonRcKind {
    /// The kind's number (the RefCount's 32 bits).
    pub const fn raw(self) -> u32 {
        self as u32
    }
}

/// A RefCount without a vtable over a Rust object of another crate ([`EeWonRcKind::Boxed`]): freed with its
/// object at its last reference.
#[repr(C)]
struct RcBoxed {
    vtable: *const std::ffi::c_void,
    refs: i32,
    kind: u32,
    data: *mut std::ffi::c_void,
    free: unsafe fn(*mut std::ffi::c_void),
}

/// A new RefCount (no reference yet) whose object `make` makes from the RefCount itself, freed by `free`.
pub fn boxed_new(
    make: impl FnOnce(*mut std::ffi::c_void) -> *mut std::ffi::c_void,
    free: unsafe fn(*mut std::ffi::c_void),
) -> *mut std::ffi::c_void {
    let r = Box::into_raw(Box::new(RcBoxed {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EeWonRcKind::Boxed.raw(),
        data: std::ptr::null_mut(),
        free,
    }));
    // SAFETY: the new RefCount, its object set once
    unsafe { (*r).data = make(r.cast()) };
    r.cast()
}

/// The object of a RefCount [`boxed_new`] made.
///
/// # Safety
/// `r` is a live RefCount [`boxed_new`] made.
pub unsafe fn boxed_data(r: *const std::ffi::c_void) -> *mut std::ffi::c_void {
    // SAFETY: the contract
    unsafe { (*(r as *const RcBoxed)).data }
}

/// A RefCount without a vtable over a Rust object (`data` at +16) and a second pointer (`extra` at +24)
/// ([`EeWonRcKind::BoxedExtra`]): freed with its objects at its last reference.
#[repr(C)]
struct RcBoxedExtra {
    vtable: *const std::ffi::c_void,
    refs: i32,
    kind: u32,
    data: *mut std::ffi::c_void,
    extra: *mut std::ffi::c_void,
    free: unsafe fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
}

/// A new RefCount (no reference yet) whose `(data, extra)` `make` makes from the RefCount itself, freed by `free`.
pub fn boxed_new_extra(
    make: impl FnOnce(*mut std::ffi::c_void) -> (*mut std::ffi::c_void, *mut std::ffi::c_void),
    free: unsafe fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
) -> *mut std::ffi::c_void {
    let r = Box::into_raw(Box::new(RcBoxedExtra {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EeWonRcKind::BoxedExtra.raw(),
        data: std::ptr::null_mut(),
        extra: std::ptr::null_mut(),
        free,
    }));
    let (data, extra) = make(r.cast());
    // SAFETY: the new RefCount, its slots set once
    unsafe {
        (*r).data = data;
        (*r).extra = extra;
    }
    r.cast()
}

/// The second pointer (`extra`, at +24) of a RefCount [`boxed_new_extra`] made.
///
/// # Safety
/// `r` is a live RefCount [`boxed_new_extra`] made.
pub unsafe fn boxed_extra(r: *const std::ffi::c_void) -> *mut std::ffi::c_void {
    // SAFETY: the contract
    unsafe { (*(r as *const RcBoxedExtra)).extra }
}

/// Sets the second pointer (`extra`, at +24) of a RefCount [`boxed_new_extra`] made.
///
/// # Safety
/// `r` is a live RefCount [`boxed_new_extra`] made.
pub unsafe fn boxed_set_extra(r: *mut std::ffi::c_void, extra: *mut std::ffi::c_void) {
    // SAFETY: the contract
    unsafe { (*(r as *mut RcBoxedExtra)).extra = extra };
}
