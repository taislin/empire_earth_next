//! WONSocket's `AsyncSocket` as a Rust object (round 14): the socket's core ([`Socket`]: its handle, type, flags,
//! status and times), the length prefix's size, the message transforms (the C++ `MsgTransform` objects, owned), the
//! socket thread's close callback, and every step of `AsyncSocket.cpp`: open, bind, connect, listen, accept, the
//! sends and receives, the datagram calls, disconnect, close, kill, the waits, the type change and the transform
//! chains. The C++ `AsyncSocket` is a shim holding an [`EeWonAsyncSocket`]; its virtual `OpenHook`, `CloseHook` and
//! `KillHook` and the transforms' `Send`, `Recv` and deletion come back to it as the [`EeWonAsyncSocketHooks`].
//!
//! Since round 15 the object also owns the lock (the original's `mDataCrit`, a recursive platform mutex), which the
//! subclasses (QueueSocket, the routing and server connections) take around their own state as well through
//! [`ee_won_asyncsocket_mutex`], and the destination address (`mDestAddr`, an [`EeWonIpAddr`] read and written under
//! the lock). This object takes the lock where `AsyncSocket.cpp` took it, and calls the hooks under it as the C++ did.
//! No borrow of the core lives across a hook. The behaviour is `golden_sockobj.txt`, recorded over the C++ class.

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};

use ee_base::plat_sys::thread::imp as plat;

use crate::ipaddr::Addr;
use crate::ipobj::EeWonIpAddr;
use crate::ops::LockedSocket;
use crate::platlock::PlatLock;
use crate::socket::{self, Socket, SocketHandle, KIND_STREAM};
use crate::status::*;

/// A call on a socket (`AsyncSocket*`).
pub type EeWonAsyncSocketFn = Option<unsafe fn(socket: *mut c_void)>;
/// A transform's `Send` / `Recv` on a message (`MsgTransform*`, `ByteBufferPtr*`): its status.
pub type EeWonTransformFn = Option<unsafe fn(transform: *mut c_void, message: *mut c_void) -> i32>;

/// What the socket object calls back in the host. One static table serves every socket.
#[derive(Clone, Copy)]
pub struct EeWonAsyncSocketHooks {
    /// the virtual `OpenHook`, `CloseHook`, `KillHook`
    pub open_hook: EeWonAsyncSocketFn,
    pub close_hook: EeWonAsyncSocketFn,
    pub kill_hook: EeWonAsyncSocketFn,
    /// `transform->Send(message)`, `transform->Recv(message)`
    pub transform_send: EeWonTransformFn,
    pub transform_recv: EeWonTransformFn,
    /// `delete transform`
    pub transform_free: Option<unsafe fn(transform: *mut c_void)>,
}

/// `AsyncSocket`'s state and steps.
pub struct EeWonAsyncSocket {
    /// the C++ `AsyncSocket*` the hooks get
    socket: *mut c_void,
    hooks: &'static EeWonAsyncSocketHooks,
    /// `mDataCrit`: the socket's recursive lock, owned
    lock: PlatLock,
    /// `mDestAddr`: the peer of a connect or an accept (under the lock)
    dest: UnsafeCell<EeWonIpAddr>,
    core: UnsafeCell<Socket>,
    length_field_size: AtomicU8,
    /// the C++ `MsgTransform*`s, owned, in chain order
    transforms: UnsafeCell<Vec<*mut c_void>>,
    /// `mThreadCloseCallback` (a `void (*)(AsyncSocket*)`, 0 for none)
    close_callback: AtomicUsize,
}

// SAFETY: the core and the transforms are touched under `lock` (or, where the C++ read them unlocked, read so); the
// hooks' contract makes the C++ calls thread-safe as the C++ was
unsafe impl Send for EeWonAsyncSocket {}

impl EeWonAsyncSocket {
    /// `AsyncSocket::AsyncSocket(type)`: closed, a 4-byte length prefix, no transforms, no destination, a new
    /// lock; counts it.
    pub fn new(socket: *mut c_void, hooks: &'static EeWonAsyncSocketHooks, kind: i32) -> EeWonAsyncSocket {
        EeWonAsyncSocket {
            socket,
            hooks,
            // SAFETY: a plain platform call; destroyed in `drop`
            lock: PlatLock::new(),
            dest: UnsafeCell::new(EeWonIpAddr::default()),
            core: UnsafeCell::new(Socket::new(kind)),
            length_field_size: AtomicU8::new(4),
            transforms: UnsafeCell::new(Vec::new()),
            close_callback: AtomicUsize::new(0),
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn core(&self) -> &mut Socket {
        // SAFETY: the callers hold the lock (or read a field the C++ read unlocked) and drop the borrow before any
        // hook
        unsafe { &mut *self.core.get() }
    }

    #[allow(clippy::mut_from_ref)]
    fn transforms(&self) -> &mut Vec<*mut c_void> {
        // SAFETY: the callers hold the lock and drop the borrow before any hook
        unsafe { &mut *self.transforms.get() }
    }

    fn call(&self, hook: EeWonAsyncSocketFn) {
        if let Some(h) = hook {
            // SAFETY: the hooks' contract: `socket` is the live C++ socket
            unsafe { h(self.socket) };
        }
    }

    /// The socket for the ops' loops (`ops::send_all`, `ops::recv_line`): the core and the lock.
    pub fn locked(&self) -> LockedSocket {
        LockedSocket { core: self.core.get(), lock: self.lock.raw().cast() }
    }

    pub fn kind(&self) -> i32 {
        self.core().kind
    }
    pub fn is_valid(&self) -> bool {
        self.core().is_valid()
    }
    pub fn is_open(&self) -> bool {
        self.core().open
    }
    pub fn is_connected(&self) -> bool {
        self.core().connected
    }
    /// the last socket error recorded (`mCore.status`)
    pub fn status(&self) -> Status {
        self.core().status as Status
    }
    pub fn handle(&self) -> Option<SocketHandle> {
        let _held = self.lock.hold();
        self.core().handle.clone()
    }
    pub fn length_field_size(&self) -> u8 {
        self.length_field_size.load(Relaxed)
    }
    pub fn set_length_field_size(&self, size: u8) {
        self.length_field_size.store(size, Relaxed);
    }
    pub fn set_close_callback(&self, callback: usize) {
        self.close_callback.store(callback, Relaxed);
    }

    /// The lock (`mDataCrit`'s), for the subclasses and the connections.
    pub fn mutex(&self) -> *mut plat::PlatMutex {
        self.lock.raw()
    }

    #[allow(clippy::mut_from_ref)]
    fn dest(&self) -> &mut EeWonIpAddr {
        // SAFETY: the callers hold the lock and drop the borrow before any hook
        unsafe { &mut *self.dest.get() }
    }

    /// `GetDestAddr`: a copy, taken under the lock (the original returned a reference to the member).
    pub fn dest_addr(&self) -> EeWonIpAddr {
        let _held = self.lock.hold();
        self.dest().clone()
    }

    /// `SetDestAddr`.
    pub fn set_dest_addr(&self, addr: &EeWonIpAddr) {
        let _held = self.lock.hold();
        *self.dest() = addr.clone();
    }

    /// `Fn2B0E60`: `WS_InvalidAddress` for an invalid address; under the lock, [`connect_prepare`]
    /// (`local_host` is `IPAddr::GetLocalHost()`), the destination's store, then the connect.
    ///
    /// [`connect_prepare`]: Self::connect_prepare
    pub fn connect_to(&self, addr: &EeWonIpAddr, local_host: u32) -> Status {
        if !addr.valid {
            return WS_INVALID_ADDRESS;
        }
        let _held = self.lock.hold();
        let s = self.connect_prepare(local_host);
        if s != WS_SUCCESS {
            return s;
        }
        *self.dest() = addr.clone();
        self.connect(addr.addr())
    }

    /// `GetLastSocketError`.
    pub fn last_error(&self) -> Status {
        self.core().last_error()
    }

    fn notify_thread(&self) {
        let c = self.close_callback.load(Relaxed);
        if c != 0 {
            // SAFETY: a `void (*)(AsyncSocket*)` the C++ set
            let f: unsafe extern "C" fn(*mut c_void) = unsafe { std::mem::transmute(c) };
            // SAFETY: the C++ socket
            unsafe { f(self.socket) };
        }
    }

    /// `Close`: the socket thread's callback, then under the lock the close hook and the handle's close.
    pub fn close(&self) {
        self.notify_thread();
        let _held = self.lock.hold();
        self.call(self.hooks.close_hook);
        self.core().close_handle();
    }

    /// `ClosePrv`: the handle's close alone.
    pub fn close_handle(&self) {
        let _held = self.lock.hold();
        self.core().close_handle();
    }

    /// `Kill`: as `Close`, with the kill hook after the close hook.
    pub fn kill(&self) {
        self.notify_thread();
        let _held = self.lock.hold();
        self.call(self.hooks.close_hook);
        self.call(self.hooks.kill_hook);
        self.core().close_handle();
    }

    /// `Open`: an open socket is closed first; a fresh handle, then the open hook. 0 or the error.
    pub fn open(&self) -> Status {
        let _held = self.lock.hold();
        if self.is_valid() {
            self.close();
        }
        let s = self.core().open_handle();
        if s != WS_SUCCESS {
            return s;
        }
        self.call(self.hooks.open_hook);
        WS_SUCCESS
    }

    /// `Bind`: opened first when closed; address reuse when asked.
    pub fn bind(&self, addr: Addr, reuse: bool) -> Status {
        let _held = self.lock.hold();
        if !self.is_valid() {
            let s = self.open();
            if s != WS_SUCCESS {
                return s;
            }
        }
        self.core().bind(addr, reuse)
    }

    /// `Fn2B0E60`'s first part (the caller holds the lock and has checked the address): a connected stream socket
    /// is disconnected; a closed socket is opened and, when the local host is set, bound to it (`Fn2B0D90(0, 0)`).
    pub fn connect_prepare(&self, local_host: u32) -> Status {
        let _held = self.lock.hold();
        if self.kind() == KIND_STREAM && self.is_connected() {
            self.disconnect();
        }
        if !self.is_valid() {
            let s = self.open();
            if s != WS_SUCCESS {
                return s;
            }
            if local_host != 0 {
                let s = self.bind(Addr::from_host(local_host, 0), false);
                if s != WS_SUCCESS {
                    return s;
                }
            }
        }
        WS_SUCCESS
    }

    /// `Fn2B0E60`'s connect (after `connect_prepare` and the destination's store).
    pub fn connect(&self, addr: Addr) -> Status {
        let _held = self.lock.hold();
        self.core().connect(addr)
    }

    /// `Listen`.
    pub fn listen(&self, backlog: i32) -> Status {
        let _held = self.lock.hold();
        self.core().listen(backlog)
    }

    /// `f` under the socket's lock (`AutoCrit aCrit(GetDataLock())`).
    pub(crate) fn with_lock<R>(&self, f: impl FnOnce() -> R) -> R {
        let _held = self.lock.hold();
        f()
    }

    /// `Accept`'s system part (the caller duplicates the socket and [`adopt`](Self::adopt)s the handle into it).
    pub fn accept(&self) -> Result<(SocketHandle, Addr), Status> {
        let _held = self.lock.hold();
        self.core().accept()
    }

    /// The accepted handle into this new socket, and its peer as the destination (an address made from the
    /// sockaddr, as `Accept`'s `IPAddr(sockaddr)`).
    pub fn adopt(&self, handle: SocketHandle, peer: Addr) {
        let _held = self.lock.hold();
        self.core().adopt(handle);
        let mut a = EeWonIpAddr::default();
        a.set_sockaddr(peer_sockaddr(peer));
        *self.dest() = a;
    }

    /// `WaitForConnect`: the handle read under the lock, the wait without it.
    pub fn wait_for_connect(&self, timeout: u32) -> Status {
        socket::wait_for_connect(self.handle().as_ref(), timeout)
    }

    /// `WaitForRead` / `WaitForWrite` (`socket::WAIT_READ` / `WAIT_WRITE`): nothing for 0.
    pub fn wait(&self, mask: u32, timeout: u32) {
        if timeout == 0 {
            return;
        }
        socket::wait(self.handle().as_ref(), mask, timeout);
    }

    /// `Send`.
    pub fn send(&self, data: &[u8], sent: &mut i32) -> Status {
        let _held = self.lock.hold();
        self.core().send(data, sent)
    }

    /// `Recv`.
    pub fn recv(&self, buffer: &mut [u8], received: &mut i32) -> Status {
        let _held = self.lock.hold();
        self.core().recv(buffer, received)
    }

    /// `SendTo`: a datagram socket only; opened first when closed.
    pub fn send_to(&self, data: &[u8], to: Addr) -> Status {
        let _held = self.lock.hold();
        let s = self.core().datagram_only();
        if s != WS_SUCCESS {
            return s;
        }
        if !self.is_valid() {
            let s = self.open();
            if s != WS_SUCCESS {
                return s;
            }
        }
        self.core().send_to(data, to)
    }

    /// `RecvFrom`.
    pub fn recv_from(&self, buffer: &mut [u8], from: &mut Option<Addr>, received: &mut i32) -> Status {
        let _held = self.lock.hold();
        self.core().recv_from(buffer, from, received)
    }

    /// `Disconnect`: a stream socket closes; a datagram socket dissolves its peer (and closes when that fails).
    pub fn disconnect(&self) {
        let _held = self.lock.hold();
        if self.kind() != KIND_STREAM {
            if !self.core().dissolve_peer() {
                self.close();
            }
        } else {
            self.close();
        }
    }

    /// `SetType`: a change of type closes the socket.
    pub fn set_type(&self, kind: i32) {
        let _held = self.lock.hold();
        if self.kind() != kind {
            self.close();
        }
        self.core().kind = kind;
    }

    /// `GetLocalPort` (unlocked, as the C++).
    pub fn local_port(&self) -> u16 {
        self.core().local_port()
    }

    /// `SetBroadcast` (unlocked, as the C++).
    pub fn set_broadcast(&self, on: bool) -> Status {
        self.core().set_broadcast(on)
    }

    /// `SetNagling` (unlocked, as the C++).
    pub fn set_nagling(&self, on: bool) -> Status {
        self.core().set_nagling(on)
    }

    /// `AddMsgTransform`: appended; the socket owns it.
    pub fn add_transform(&self, transform: *mut c_void) {
        let _held = self.lock.hold();
        self.transforms().push(transform);
    }

    /// `RemoveAllMsgTransforms`: each deleted, in order.
    pub fn remove_all_transforms(&self) {
        let _held = self.lock.hold();
        let all = std::mem::take(self.transforms());
        self.free_transforms(&all);
    }

    fn free_transforms(&self, all: &[*mut c_void]) {
        if let Some(h) = self.hooks.transform_free {
            for &t in all {
                // SAFETY: an owned transform, deleted once
                unsafe { h(t) };
            }
        }
    }

    /// `TransformSendMsg`: each transform's `Send` in order; the first failure ends the chain.
    ///
    /// # Safety
    /// `message` is the caller's live `ByteBufferPtr*`.
    pub unsafe fn transform_send(&self, message: *mut c_void) -> Status {
        let _held = self.lock.hold();
        let chain = self.transforms().clone();
        for t in chain {
            // SAFETY: the hooks' contract; an owned transform and the caller's message
            let s = self.hooks.transform_send.map_or(WS_SUCCESS, |h| unsafe { h(t, message) } as Status);
            if s != WS_SUCCESS {
                return s;
            }
        }
        WS_SUCCESS
    }

    /// `TransformRecvMsg`: each transform's `Recv` in reverse order; the first failure ends the chain.
    ///
    /// # Safety
    /// `message` is the caller's live `ByteBufferPtr*`.
    pub unsafe fn transform_recv(&self, message: *mut c_void) -> Status {
        let _held = self.lock.hold();
        let chain = self.transforms().clone();
        for &t in chain.iter().rev() {
            // SAFETY: as transform_send
            let s = self.hooks.transform_recv.map_or(WS_SUCCESS, |h| unsafe { h(t, message) } as Status);
            if s != WS_SUCCESS {
                return s;
            }
        }
        WS_SUCCESS
    }
}

impl Drop for EeWonAsyncSocket {
    fn drop(&mut self) {
        // `~AsyncSocket`: closed, every transform deleted, uncounted
        self.close();
        let all = std::mem::take(self.transforms());
        self.free_transforms(&all);
        self.core().destroyed();
    }
}

/// An accepted peer's sockaddr (family, network-order port and address, zero padding).
fn peer_sockaddr(a: Addr) -> ee_base::plat_sys::constants::PlatSockAddrIn {
    ee_base::plat_sys::constants::PlatSockAddrIn {
        mFamily: ee_base::plat_sys::constants::PLAT_AF_INET,
        mPort: a.port,
        mAddress: a.address,
        mZero: [0; 8],
    }
}

// ---- the C ABI

/// A new socket object for the C++ `socket` (the hooks get it), with its own lock.
///
/// # Safety
/// `hooks` is a static table; `socket` outlives the object.
pub unsafe fn ee_won_asyncsocket_new(
    socket: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    kind: i32,
) -> *mut EeWonAsyncSocket {
    crate::cppcore::bind(core);
    let s = Box::into_raw(Box::new(EeWonAsyncSocket::new(socket, &crate::cppcore::NATIVE_SOCKET, kind)));
    crate::objreg::enter(socket, crate::cppcore::EeWonCoreObject::Socket, s.cast());
    s
}

/// `~AsyncSocket`: closes the socket, deletes the transforms, frees the object.
///
/// # Safety
/// `s` came from `ee_won_asyncsocket_new` and is freed once.
pub unsafe fn ee_won_asyncsocket_free(s: *mut EeWonAsyncSocket) {
    if !s.is_null() {
        crate::objreg::leave(s as *const std::ffi::c_void);
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(s) });
    }
}

macro_rules! sock {
    ($s:expr) => {
        // SAFETY: the callers pass a live socket object
        unsafe { &*$s }
    };
}

/// `SetLengthFieldSize`.
///
/// # Safety
/// As `ee_won_asyncsocket_kind`.
pub unsafe fn ee_won_asyncsocket_set_length_field_size(s: *const EeWonAsyncSocket, size: u8) {
    sock!(s).set_length_field_size(size)
}
/// `Bind` (network-order address and port).
///
/// # Safety
/// As `ee_won_asyncsocket_kind`.
pub unsafe fn ee_won_asyncsocket_bind(s: *const EeWonAsyncSocket, address: u32, port: u16, reuse: bool) -> i32 {
    sock!(s).bind(Addr { address, port }, reuse) as i32
}
/// The lock (a `PlatMutex*`, recursive), alive as long as the object.
///
/// # Safety
/// As `ee_won_asyncsocket_kind`.
pub unsafe fn ee_won_asyncsocket_mutex(s: *const EeWonAsyncSocket) -> *mut c_void {
    sock!(s).mutex().cast()
}

#[cfg(test)]
#[path = "sockobj_tests.rs"]
mod tests;
