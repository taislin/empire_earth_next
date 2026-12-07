//! `DetectFirewallOp` (WONMisc/DetectFirewallOp.cpp) as a Rust object: the op's members (the listen port, the
//! longest connect wait, the listening socket, the listen, wait-for-connect and UDP flags, the datagram receive op,
//! the public address the server saw) and every step: `RunHook`'s socket, `CallbackHook`'s datagram rule,
//! `CleanupHook`'s close, `GetNextRequest`, `CheckResponse` and `RecvServerDatagram` (the messages and the wait
//! are `miscops.rs`'s).
//!
//! The C++ class stays a `ServerRequestOp` (the base's exchange calls these steps through its virtuals; its
//! `mLengthFieldSize` and `mMaxRecvTime` stay the base's). The socket and receive ops are C++ objects reached through
//! [`EeWonFirewallHooks`]. What can complete the op or call back into it (`Finish`, the base class's hooks,
//! `Track` with `RunAsync`, the virtual `RecvServerDatagram`) is the C++ side's next statement after a call returns:
//! no step here calls back into the op.
//!
//! The behaviour is `golden_fwop.txt` (sequences over the original's statements, recorded first). Reached by
//! nothing in the game (the WON servers are gone; the lobby starts it only for an Internet login).

// i32 is 32 bits on Windows: its casts from and to i32 are needed elsewhere
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::ptr;

use crate::miscops::{firewall_reply, firewall_request, firewall_wait, FirewallReply};

/// A C++ `RefCount*` (NULL for none).
pub(crate) type Obj = *mut c_void;

const ST_SUCCESS: i32 = 0;
const ST_RECV: i32 = 100059;
const MODE_ASYNC: i32 = 1;

/// The C++ side: `context` is the op; objects are `RefCount*` (a new one carries one reference for the caller).
pub(crate) trait Env {
    fn release(&mut self, o: Obj);
    /// `new BlockingSocket(udp ? 1 : 0)`
    fn new_socket(&mut self, udp: bool) -> Obj;
    /// `socket->Fn2B0D90(port, 0)` (the bind)
    fn bind(&mut self, socket: Obj, port: u16) -> i32;
    /// `socket->Listen(1000)`
    fn listen(&mut self, socket: Obj) -> i32;
    /// `socket->GetLocalPort()`
    fn local_port(&mut self, socket: Obj) -> u16;
    /// `socket->Close()`
    fn close(&mut self, socket: Obj);
    /// `new RecvBytesFromOp(255, socket)` (the socket may be NULL)
    fn new_recv(&mut self, socket: Obj) -> Obj;
    /// `recv->Run(2, wait)` (blocking)
    fn recv_run(&mut self, recv: Obj, wait: u32) -> i32;
    /// `recv->GetAddr().GetHost() == GetCurAddr().GetHost()`
    fn recv_from_current(&mut self, recv: Obj) -> bool;
    /// `TimeLeft()`
    fn time_left(&mut self) -> u32;
    /// `GetMode()`
    fn mode(&mut self) -> i32;
    /// `mRequest = new ByteBuffer(message)`
    fn set_request(&mut self, message: &[u8]);
    /// `mResponse`'s bytes
    fn response(&mut self) -> Vec<u8>;
    /// `return InvalidReplyHeader()`
    fn invalid_header(&mut self) -> i32;
    /// the public address set from a host (a driver logs it; the op keeps it)
    fn set_public(&mut self, host: i32);
}

/// `CallbackHook`'s outcome.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Callback {
    /// `return ServerRequestOp::CallbackHook(op, param)`
    Base,
    /// `RecvServerDatagram(); return true`
    Datagram,
    /// `Finish(status); return true`
    Finish(i32),
}

/// `CheckResponse`'s outcome (a read past the end is `Err`).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Status(i32),
    /// `return RecvServerDatagram()`
    Datagram,
}

/// `RecvServerDatagram`'s outcome.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Datagram {
    /// `Track(mRecvBytesFromOp, 1000); mRecvBytesFromOp->RunAsync(wait); return WS_ServerReq_ExitCommunicationLoop`
    Async(u32),
    Status(i32),
}

/// A read past the reply's end: the C++ throws `ReadBufferException`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Cut;

/// The op's members.
pub(crate) struct FirewallOp {
    pub(crate) listen_port: u16,
    pub(crate) max_wait: u32,
    pub(crate) socket: Obj,
    pub(crate) do_listen: bool,
    pub(crate) wait_for_connect: bool,
    pub(crate) use_udp: bool,
    pub(crate) recv: Obj,
    /// `mPublicAddr`'s host (set with port 0), None while unset
    pub(crate) public: Option<i32>,
}

/// `slot = new X(...)`: `o` carries the reference the slot keeps.
fn adopt<E: Env>(env: &mut E, slot: &mut Obj, o: Obj) {
    let old = std::mem::replace(slot, o);
    if !old.is_null() {
        env.release(old);
    }
}

impl FirewallOp {
    /// `Init`: listen on any port over TCP, wait for the connect, no longest wait.
    pub(crate) fn new() -> FirewallOp {
        FirewallOp {
            listen_port: 0,
            max_wait: 0,
            socket: ptr::null_mut(),
            do_listen: true,
            wait_for_connect: true,
            use_udp: false,
            recv: ptr::null_mut(),
            public: None,
        }
    }

    /// The destructor's releases.
    #[cfg(test)]
    pub(crate) fn release_all<E: Env>(&mut self, env: &mut E) {
        for o in [&mut self.recv, &mut self.socket] {
            let old = std::mem::replace(o, ptr::null_mut());
            if !old.is_null() {
                env.release(old);
            }
        }
    }

    /// `RunHook` up to `ServerRequestOp::RunHook`: Some(status) to `Finish` with instead.
    pub(crate) fn run_hook<E: Env>(&mut self, env: &mut E) -> Option<i32> {
        if self.do_listen || self.use_udp {
            let s = env.new_socket(self.use_udp);
            adopt(env, &mut self.socket, s);
            let status = env.bind(self.socket, self.listen_port);
            if status != ST_SUCCESS {
                return Some(status);
            }
            if !self.use_udp {
                let status = env.listen(self.socket);
                if status != ST_SUCCESS {
                    return Some(status);
                }
            }
            self.listen_port = env.local_port(self.socket);
        }
        None
    }

    /// `CallbackHook(op, param)` with the completed op's status. Without a receive op (the original dereferenced
    /// NULL) a success finishes.
    pub(crate) fn callback_hook<E: Env>(&mut self, env: &mut E, param: i32, status: i32) -> Callback {
        if param != 1000 {
            return Callback::Base;
        }
        if status == ST_SUCCESS && !self.recv.is_null() && !env.recv_from_current(self.recv) {
            return Callback::Datagram;
        }
        Callback::Finish(status)
    }

    /// `CleanupHook` after `ServerRequestOp::CleanupHook`.
    pub(crate) fn cleanup_hook<E: Env>(&mut self, env: &mut E) {
        if !self.socket.is_null() {
            env.close(self.socket);
            let s = std::mem::replace(&mut self.socket, ptr::null_mut());
            env.release(s);
        }
    }

    /// `GetNextRequest` (`lfs` the base's length field size).
    pub(crate) fn get_next_request<E: Env>(&mut self, env: &mut E, lfs: u8) -> i32 {
        env.set_request(&firewall_request(lfs, self.use_udp, self.listen_port, self.wait_for_connect, self.max_wait));
        ST_RECV
    }

    /// `CheckResponse`.
    pub(crate) fn check_response<E: Env>(&mut self, env: &mut E) -> Result<Check, Cut> {
        match firewall_reply(&env.response()) {
            Err(_) => Err(Cut),
            Ok(FirewallReply::BadHeader) => Ok(Check::Status(env.invalid_header())),
            Ok(FirewallReply::Status(status, host)) => {
                if let Some(h) = host {
                    self.public = Some(h);
                    env.set_public(h);
                }
                if self.use_udp {
                    Ok(Check::Datagram)
                } else {
                    Ok(Check::Status(status as i32))
                }
            }
        }
    }

    /// `RecvServerDatagram`: waits for a datagram from the server's host on the listening socket.
    pub(crate) fn recv_datagram<E: Env>(&mut self, env: &mut E) -> Datagram {
        if env.mode() == MODE_ASYNC {
            let r = env.new_recv(self.socket);
            adopt(env, &mut self.recv, r);
            return Datagram::Async(firewall_wait(env.time_left(), self.max_wait, true));
        }
        loop {
            let r = env.new_recv(self.socket);
            adopt(env, &mut self.recv, r);
            let wait = firewall_wait(env.time_left(), self.max_wait, false);
            let status = env.recv_run(self.recv, wait);
            if status != ST_SUCCESS {
                return Datagram::Status(status);
            }
            if env.recv_from_current(self.recv) {
                return Datagram::Status(ST_SUCCESS);
            }
        }
    }
}

#[cfg(test)]
#[path = "fwop_tests.rs"]
mod tests;
