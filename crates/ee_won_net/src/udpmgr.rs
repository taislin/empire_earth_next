//! WONSocket's `UDPManager` as a Rust object (round 15): the shared datagram socket (a `QueueSocket`), the default
//! completion, the auto-receive op, the receive ops waiting without an address (a list, in order) and by sender
//! address (a multimap in the address's wire order, an equal address after the ones already there), the clean-up
//! cursors of both, the receive size, and every step of UDPManager.cpp's class: `Bind`, `Close`, `SetAutoRecv`,
//! `QueueOp`, `Send`, `CleanOps`, the iterator-keeping erases and `RecvCallback`'s dispatch. The C++ class is a
//! shim; the ops (`UDPManagerRecvOp`, an `AsyncOp` the lobby subclasses), their message checks and completions,
//! the socket and the ops it queues come back through the [`EeWonUdpHooks`]. Every object held is a `RefCount*` with
//! a reference.
//!
//! The list's and the map's iterators are the entries' ids (an erased entry's id is gone, the end is none), so a
//! cursor survives the inserts and erases the original's node-based containers allowed. No borrow of the state lives
//! across a hook (an op's check, finish or completion may call back into the manager). Like the original, the
//! manager takes no lock: it runs on the thread that pumps the ops' completions. The behaviour is
//! `golden_sockobj.txt`'s UDPManager lines, recorded over the C++ class.

use std::cell::UnsafeCell;
use std::cmp::Ordering;
use std::ffi::c_void;

use crate::ipobj::EeWonIpAddr;
use crate::rc::WonObj;
use crate::status::*;

/// `WS_ServerReq_Recv`: a check asking for a new op for the sender.
const WS_SERVER_REQ_RECV: Status = 100059;

/// Host callbacks for [`EeWonUdpManager`].
pub trait UdpHost: Send + Sync {
    /// any object's `AddRef()` / `Release()` (`RefCount*`)
    fn ref_add(&self, object: WonObj);
    fn ref_release(&self, object: WonObj);
    /// an op's `GetStatus()`, `GetCompletion()`, `SetCompletion(c)`, `RunAsync(t)`, `Kill(true)`, `Finish(s)`,
    /// `ForceFinish(s)`, `TimeLeft()`
    fn op_status(&self, op: WonObj) -> Status;
    fn op_completion(&self, op: WonObj) -> WonObj;
    fn op_set_completion(&self, op: WonObj, completion: WonObj);
    fn op_run_async(&self, op: WonObj, timeout: i32);
    fn op_kill(&self, op: WonObj);
    fn op_finish(&self, op: WonObj, status: Status);
    fn op_force_finish(&self, op: WonObj, status: Status);
    fn op_time_left(&self, op: WonObj) -> u32;
    /// a receive op's `mAddress` and its store, its `SetMsg(bytes)`, and its virtual `CheckMessage` over the
    /// datagram (`None` for a `ReadBufferException`).
    fn recv_address(&self, op: WonObj) -> EeWonIpAddr;
    fn recv_set_address(&self, op: WonObj, addr: &EeWonIpAddr);
    fn recv_set_msg(&self, op: WonObj, bytes: WonObj);
    fn recv_check(&self, op: WonObj, data: &[u8]) -> Option<Status>;
    /// `new UDPManagerRecvOp` (from `addr`, none for None), a reference taken
    fn new_recv_op(&self, addr: Option<&EeWonIpAddr>) -> WonObj;
    /// `new QueueSocket(UDP)`, a reference taken; its `Kill()`, `SetBroadcast(on)`, `Fn2B0D90(port, false)`
    fn socket_new(&self) -> WonObj;
    fn socket_kill(&self, socket: WonObj);
    fn socket_set_broadcast(&self, socket: WonObj, on: bool);
    fn socket_bind(&self, socket: WonObj, port: i32) -> Status;
    /// the repeat receive: `SetRepeatCompletion(ParamCompletion(StaticRecvCallback, manager))` and
    /// `SetRepeatOp(new RecvBytesFromOp(size))`
    fn socket_repeat(&self, socket: WonObj, manager: WonObj, size: i32);
    /// `QueueOp(new SendBytesToOp(bytes, addr), -1)`
    fn socket_send(&self, socket: WonObj, bytes: WonObj, addr: &EeWonIpAddr);
}

#[derive(Default)]
struct State {
    socket: WonObj,
    default_completion: WonObj,
    auto_op: WonObj,
    /// (id, op)
    list: Vec<(u64, WonObj)>,
    /// (id, address, op), in the address's order
    map: Vec<(u64, EeWonIpAddr, WonObj)>,
    list_cursor: Option<u64>,
    map_cursor: Option<u64>,
    next_id: u64,
    max_recv: i32,
}

/// `UDPManager`'s state and steps.
pub struct EeWonUdpManager {
    /// the manager (the repeat completion's parameter)
    manager: WonObj,
    host: &'static dyn UdpHost,
    state: UnsafeCell<State>,
}

// SAFETY: the state is touched by the thread running the manager's calls (the C++ contract); no borrow lives across
// a hook
unsafe impl Send for EeWonUdpManager {}

impl EeWonUdpManager {
    /// `UDPManager()`: unbound, no ops, 1024-byte receives.
    pub fn new(manager: *mut c_void, host: &'static dyn UdpHost) -> EeWonUdpManager {
        EeWonUdpManager {
            manager: WonObj::of(manager),
            host,
            state: UnsafeCell::new(State { max_recv: 1024, ..State::default() }),
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn st(&self) -> &mut State {
        // SAFETY: the one caller at a time; no borrow lives across a hook
        unsafe { &mut *self.state.get() }
    }

    fn hold(&self, p: WonObj) -> WonObj {
        if !p.is_null() {
            self.host.ref_add(p);
        }
        p
    }
    fn release(&self, p: WonObj) {
        if !p.is_null() {
            self.host.ref_release(p);
        }
    }
    fn status(&self, op: WonObj) -> Status {
        self.host.op_status(op)
    }
    fn address(&self, op: WonObj) -> EeWonIpAddr {
        self.host.recv_address(op)
    }
    fn new_recv_op(&self, addr: Option<&EeWonIpAddr>) -> WonObj {
        self.host.new_recv_op(addr)
    }

    pub fn socket(&self) -> usize {
        self.st().socket.addr()
    }
    /// `mDefaultCompletion = completion`: the new one's reference first, then the old one's goes.
    pub fn set_default_completion(&self, completion: usize) {
        let new = self.hold(WonObj::from_addr(completion));
        let old = std::mem::replace(&mut self.st().default_completion, new);
        self.release(old);
    }

    /// `Close`: the socket killed and dropped, the auto-receive op and every waiting op killed, the containers
    /// emptied, the cursors at their ends.
    pub fn close(&self) {
        let s = self.st().socket;
        if s.is_null() {
            return;
        }
        self.host.socket_kill(s);
        self.st().socket = WonObj::NULL;
        self.release(s);
        let auto = self.st().auto_op;
        if !auto.is_null() {
            self.host.op_kill(auto);
            self.st().auto_op = WonObj::NULL;
            self.release(auto);
        }
        let list: Vec<WonObj> = self.st().list.iter().map(|e| e.1).collect();
        let map: Vec<WonObj> = self.st().map.iter().map(|e| e.2).collect();
        for &op in list.iter().chain(map.iter()) {
            if !op.is_null() {
                self.host.op_kill(op);
            }
        }
        let st = self.st();
        let list = std::mem::take(&mut st.list);
        let map = std::mem::take(&mut st.map);
        st.list_cursor = None;
        st.map_cursor = None;
        for (_, op) in list {
            self.release(op);
        }
        for (_, _, op) in map {
            self.release(op);
        }
    }

    /// `SetAutoRecv`: on makes an auto-receive op when there is none; off drops it.
    pub fn set_auto_recv(&self, on: bool) {
        if on {
            if self.st().auto_op.is_null() {
                let op = self.new_recv_op(None);
                self.st().auto_op = op;
            }
        } else {
            let old = std::mem::replace(&mut self.st().auto_op, WonObj::NULL);
            self.release(old);
        }
    }

    /// `QueueOp`: the default completion for an op without one; unbound, the op is run (when not pending) and
    /// killed; else the containers cleaned, the op filed by its address (or in the list), and run when not pending.
    pub fn queue_op(&self, op: usize, timeout: u32) {
        self.queue_op_obj(WonObj::from_addr(op), timeout);
    }

    fn queue_op_obj(&self, op: WonObj, timeout: u32) {
        if self.host.op_completion(op).is_null() {
            let c = self.st().default_completion;
            self.host.op_set_completion(op, c);
        }
        let run = |m: &Self| {
            if m.status(op) != WS_PENDING {
                m.host.op_run_async(op, timeout as i32);
            }
        };
        if self.st().socket.is_null() {
            run(self);
            if !op.is_null() {
                self.host.op_kill(op);
            }
            return;
        }
        self.clean_ops();
        let addr = self.address(op);
        let op = self.hold(op);
        let st = self.st();
        let id = st.next_id;
        st.next_id += 1;
        if addr.valid {
            // a multimap's insert: after the equal keys
            let at = st.map.partition_point(|e| e.1.compare(&addr) != Ordering::Greater);
            st.map.insert(at, (id, addr, op));
        } else {
            st.list.push((id, op));
        }
        run(self);
    }

    /// `Send`: a datagram queued on the socket (nothing when unbound: the original used the null socket).
    pub fn send(&self, bytes: usize, addr: &EeWonIpAddr) {
        let s = self.st().socket;
        if !s.is_null() {
            self.host.socket_send(s, WonObj::from_addr(bytes), addr);
        }
    }

    fn list_next(&self, id: u64) -> Option<u64> {
        let l = &self.st().list;
        let i = l.iter().position(|e| e.0 == id)?;
        l.get(i + 1).map(|e| e.0)
    }
    fn map_next(&self, id: u64) -> Option<u64> {
        let m = &self.st().map;
        let i = m.iter().position(|e| e.0 == id)?;
        m.get(i + 1).map(|e| e.0)
    }

    /// `Erase(list iterator)`: the cursor moved past it first.
    fn erase_list(&self, id: u64) {
        if self.st().list_cursor == Some(id) {
            self.st().list_cursor = self.list_next(id);
        }
        let st = self.st();
        if let Some(i) = st.list.iter().position(|e| e.0 == id) {
            let (_, op) = st.list.remove(i);
            self.release(op);
        }
    }
    /// `Erase(map iterator)`.
    fn erase_map(&self, id: u64) {
        if self.st().map_cursor == Some(id) {
            self.st().map_cursor = self.map_next(id);
        }
        let st = self.st();
        if let Some(i) = st.map.iter().position(|e| e.0 == id) {
            let (_, _, op) = st.map.remove(i);
            self.release(op);
        }
    }

    /// `CleanOps`: up to 10 entries of each container from its cursor, the finished ones dropped; at the end the
    /// cursor goes back to the start for the next time.
    pub fn clean_ops(&self) {
        for _ in 0..10 {
            let Some(id) = self.st().list_cursor else {
                self.st().list_cursor = self.st().list.first().map(|e| e.0);
                break;
            };
            let op = self.st().list.iter().find(|e| e.0 == id).map_or(WonObj::NULL, |e| e.1);
            let next = self.list_next(id);
            if self.status(op) != WS_PENDING {
                let st = self.st();
                if let Some(i) = st.list.iter().position(|e| e.0 == id) {
                    let (_, op) = st.list.remove(i);
                    self.release(op);
                }
            }
            self.st().list_cursor = next;
        }
        for _ in 0..10 {
            let Some(id) = self.st().map_cursor else {
                self.st().map_cursor = self.st().map.first().map(|e| e.0);
                break;
            };
            let op = self.st().map.iter().find(|e| e.0 == id).map_or(WonObj::NULL, |e| e.2);
            let next = self.map_next(id);
            if self.status(op) != WS_PENDING {
                let st = self.st();
                if let Some(i) = st.map.iter().position(|e| e.0 == id) {
                    let (_, _, op) = st.map.remove(i);
                    self.release(op);
                }
            }
            self.st().map_cursor = next;
        }
    }

    /// An op's message check: `None` for a `ReadBufferException`.
    fn check(&self, op: WonObj, data: &[u8]) -> Option<Status> {
        self.host.recv_check(op, data)
    }

    fn deliver(&self, op: WonObj, bytes: WonObj, status: Status) {
        self.host.recv_set_msg(op, bytes);
        self.host.op_finish(op, status);
    }

    /// `RecvCallback`: the datagram (`bytes`, a `ByteBuffer`, and its `data`) from `from` to the first waiting op
    /// for that sender whose check accepts it (`WS_ServerReq_Recv` queues a new op for the sender instead), then to
    /// the first address-less op that accepts it (the sender stored in it), else to the auto-receive op with the
    /// default completion (finished at once; a new one armed). A finished op met on the way is dropped.
    pub fn recv(&self, bytes: usize, data: &[u8], from: &EeWonIpAddr) {
        let bytes = WonObj::from_addr(bytes);
        let first = self.st().map.iter().find(|e| e.1.compare(from) != Ordering::Less).map(|e| e.0);
        let mut cur = first;
        while let Some(id) = cur {
            let Some(op) =
                self.st().map.iter().find(|e| e.0 == id && e.1.compare(from) == Ordering::Equal).map(|e| e.2)
            else {
                break;
            };
            if self.status(op) != WS_PENDING {
                cur = self.map_next(id);
                self.erase_map(id);
                continue;
            }
            let op = self.hold(op);
            match self.check(op, data) {
                Some(WS_SERVER_REQ_RECV) => {
                    let a = self.address(op);
                    let left = self.host.op_time_left(op);
                    let new = self.new_recv_op(Some(&a));
                    self.queue_op_obj(new, left);
                    self.release(new);
                }
                Some(s) if s != WS_NONE => {
                    self.deliver(op, bytes, s);
                    self.erase_map(id);
                    self.release(op);
                    return;
                }
                _ => {}
            }
            self.release(op);
            cur = self.map_next(id);
        }
        let mut cur = self.st().list.first().map(|e| e.0);
        while let Some(id) = cur {
            let Some(op) = self.st().list.iter().find(|e| e.0 == id).map(|e| e.1) else { break };
            if self.status(op) != WS_PENDING {
                cur = self.list_next(id);
                self.erase_list(id);
                continue;
            }
            let op = self.hold(op);
            if let Some(s) = self.check(op, data) {
                if s != WS_NONE {
                    self.host.recv_set_address(op, from);
                    self.deliver(op, bytes, s);
                    self.erase_list(id);
                    self.release(op);
                    return;
                }
            }
            self.release(op);
            cur = self.list_next(id);
        }
        let auto = self.st().auto_op;
        if !auto.is_null() {
            self.host.recv_set_msg(auto, bytes);
            self.host.recv_set_address(auto, from);
            self.host.op_set_completion(auto, self.st().default_completion);
            self.host.op_force_finish(auto, WS_SUCCESS);
            let new = self.new_recv_op(None);
            let old = std::mem::replace(&mut self.st().auto_op, new);
            self.release(old);
        }
    }

    /// `Bind`: closed first; a new datagram socket (broadcast when asked) bound to the local host's `port`; on
    /// success the repeat receive of `mMaxRecvBytes`.
    pub fn bind(&self, port: i32, broadcast: bool) -> Status {
        self.close();
        let s = self.host.socket_new();
        let old = std::mem::replace(&mut self.st().socket, s);
        self.release(old);
        if s.is_null() {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        }
        if broadcast {
            self.host.socket_set_broadcast(s, true);
        }
        let status = self.host.socket_bind(s, port);
        if status == WS_SUCCESS {
            self.host.socket_repeat(s, self.manager, self.st().max_recv);
        }
        status
    }
}

impl Drop for EeWonUdpManager {
    fn drop(&mut self) {
        // the members' destructors: references only (the original's implicit destructor closed nothing)
        let st = std::mem::take(self.st());
        for p in [st.socket, st.default_completion, st.auto_op] {
            self.release(p);
        }
        for (_, op) in st.list {
            self.release(op);
        }
        for (_, _, op) in st.map {
            self.release(op);
        }
    }
}

// ---- the C ABI (`m` is a live manager object)

macro_rules! mgr {
    ($m:expr) => {
        // SAFETY: the callers pass a live manager object
        unsafe { &*$m }
    };
}

/// A new manager object for the C++ `manager`; its calls are answered in Rust over the library's `core` table
/// (cppcore.rs).
///
/// # Safety
/// `core` is the library's static table; `manager` outlives the object.
pub unsafe fn ee_won_udpmanager_new(
    manager: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
) -> *mut EeWonUdpManager {
    crate::cppcore::bind(core);
    let m = Box::into_raw(Box::new(EeWonUdpManager::new(manager, &crate::cppcore::NATIVE_UDP)));
    crate::objreg::enter(manager, crate::cppcore::EeWonCoreObject::UdpManager, m.cast());
    m
}
/// Frees the object (its references go).
///
/// # Safety
/// `m` came from `ee_won_udpmanager_new` and is freed once.
pub unsafe fn ee_won_udpmanager_free(m: *mut EeWonUdpManager) {
    if !m.is_null() {
        crate::objreg::leave(m as *const std::ffi::c_void);
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(m) });
    }
}
/// `LobbyBindUDPPort`'s binds (LobbyUDPManager.cpp until R6 WON lobby and network round 37): the manager bound to
/// `port` with broadcast; when that fails, `srand(time(NULL))` and a bind without broadcast to
/// `rand() % 10000 + 10000` (the CRT's); automatic receives on when a bind worked. Returns the port last tried
/// (`port` itself without a manager).
///
/// # Safety
/// `m` is NULL or as `ee_won_udpmanager_bind`.
pub unsafe fn ee_won_udpmanager_bind_lobby(m: *const EeWonUdpManager, port: u16) -> u16 {
    if m.is_null() {
        return port;
    }
    let m = mgr!(m);
    let mut port = port;
    let mut status = m.bind(i32::from(port), true);
    if status != WS_SUCCESS {
        crate::hostnative::crt_srand_and_rand(true);
        port = (crate::hostnative::crt_srand_and_rand(false) % 10000 + 10000) as u16;
        status = m.bind(i32::from(port), false);
    }
    if status == WS_SUCCESS {
        m.set_auto_recv(true);
    }
    port
}
/// `Close`.
///
/// # Safety
/// As `ee_won_udpmanager_bind`.
pub unsafe fn ee_won_udpmanager_close(m: *const EeWonUdpManager) {
    mgr!(m).close()
}
/// `Send`.
///
/// # Safety
/// As `ee_won_udpmanager_bind`; `bytes` is a live `ByteBuffer` (or null), `addr` a live value.
pub unsafe fn ee_won_udpmanager_send(m: *const EeWonUdpManager, bytes: *mut c_void, addr: *const EeWonIpAddr) {
    // SAFETY: the caller's value
    mgr!(m).send(bytes as usize, unsafe { &*addr })
}

#[cfg(test)]
#[path = "udpmgr_tests.rs"]
mod tests;
