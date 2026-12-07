//! WONMisc's HTTPEngine (HTTPEngine.cpp) as Rust objects: `HTTPConnection`'s state (the shared socket, the send
//! and receive queues, the two running ops and their saved completions, the pipelining flag and counts, the retry
//! mode, the last use) and every step (`QueueOp`, `RunOp`, `OpCallback`'s pipelining and retry rules, `Kill`,
//! `GetNumOps`); `HTTPSession`'s connection map (by host, case-insensitively: `StringLessNoCase`) with `AddOp`,
//! `KillAll` and `GetNumOps`.
//!
//! No borrow of the state lives across a host call: a kill, a run or a completion can come back into the connection
//! or the session inside the call. The behaviour is `golden_httpengine.txt`, recorded over the original's statements.
//!
//! Reached by the internet lobby's InitLogic (its HTTP documents: the MOTD, the terms of use, the ads; the servers
//! are gone): no LAN game, tour or EE-SIM run.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard};

pub(crate) use crate::rc::WonObj as HttpObj;
use crate::strcase;

/// `WS_Success`, `WS_Pending`, `WS_Killed`, `WS_HTTP_SendSuccess`
const WS_SUCCESS: i32 = 0;
const WS_PENDING: i32 = 100000;
const WS_KILLED: i32 = 100002;
const WS_HTTP_SEND_SUCCESS: i32 = 100097;

/// Host callbacks for [`EeWonHttpConn`].
pub(crate) trait HttpConnHost: Send + Sync {
    /// `mDataCrit.Enter()` / `Leave()`
    fn lock(&self);
    fn unlock(&self);
    fn add_ref(&self, obj: HttpObj);
    fn release(&self, obj: HttpObj);
    /// the op's `GetStatus`
    fn op_status(&self, op: HttpObj) -> i32;
    /// `Kill(true)`
    fn op_kill(&self, op: HttpObj);
    /// `ForceFinish`
    fn op_force_finish(&self, op: HttpObj, status: i32);
    /// `GetCompletion`: a reference, or None
    fn op_completion(&self, op: HttpObj) -> Option<HttpObj>;
    /// `SetCompletion` (None clears it)
    fn op_set_completion(&self, op: HttpObj, comp: Option<HttpObj>);
    /// `SetCompletion(new ParamCompletion(StaticOpCallback, connection))`
    fn op_set_conn_completion(&self, op: HttpObj);
    /// `SetCloseConnection(false)`, `SetDoRangeResume(false)`, `SetSocket(socket)` (None for none)
    fn op_prepare(&self, op: HttpObj, socket: Option<HttpObj>);
    /// `RunAsync(GetTimeout())`
    fn op_run_async(&self, op: HttpObj);
    /// `GetSocket`: a reference, or None
    fn op_socket(&self, op: HttpObj) -> Option<HttpObj>;
    /// the op's send / receive flags: 0 send only, 1 send and receive, 2 receive only (`SetOnlyRecv`)
    fn op_set_mode(&self, op: HttpObj, mode: i32);
    /// `completion->Complete(AsyncOpPtr(op))`
    fn complete(&self, comp: HttpObj, op: HttpObj);
    /// the socket's `Kill`
    fn socket_kill(&self, sock: HttpObj);
    /// `time(NULL)`
    fn now(&self) -> i64;
}

#[derive(Default)]
struct Conn {
    /// `mSocket`
    socket: Option<HttpObj>,
    /// `mNumPipelineFailures`, `mNumPipelineSuccesses`
    failures: i32,
    successes: i32,
    /// `mDoPipeline`
    do_pipeline: bool,
    /// `mLastUseTime`
    last_use: i64,
    /// `mOpQueue`: a reference each
    queue: [VecDeque<HttpObj>; 2],
    /// `mRetryMode`
    retry: bool,
    /// `mCurOp` (not held)
    cur: [Option<HttpObj>; 2],
    /// `mCurOpCompletion`
    cur_completion: [Option<HttpObj>; 2],
}

/// `HTTPConnection`.
pub struct EeWonHttpConn {
    host: Box<dyn HttpConnHost>,
    state: Mutex<Conn>,
}

/// The connection lock, held until dropped.
struct Locked<'a>(&'a dyn HttpConnHost);
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        self.0.unlock();
    }
}

impl EeWonHttpConn {
    pub(crate) fn new(host: Box<dyn HttpConnHost>) -> Self {
        EeWonHttpConn { host, state: Mutex::new(Conn { do_pipeline: true, ..Conn::default() }) }
    }

    fn st(&self) -> MutexGuard<'_, Conn> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn enter(&self) -> Locked<'_> {
        self.host.lock();
        Locked(&*self.host)
    }

    fn release(&self, o: Option<HttpObj>) {
        if let Some(p) = o {
            self.host.release(p);
        }
    }

    #[cfg(test)]
    pub(crate) fn last_use(&self) -> i64 {
        self.st().last_use
    }

    /// `Kill`: the counts and flags reset; per queue, the running op killed (its completion may come back inside)
    /// and forgotten with its saved completion, then every queued op killed (and force-finished as killed when it
    /// was not pending) and the queue cleared; the socket killed and dropped.
    pub(crate) fn kill(&self) {
        let _l = self.enter();
        {
            let mut s = self.st();
            s.retry = false;
            s.failures = 0;
            s.successes = 0;
            s.do_pipeline = true;
        }
        for id in 0..2 {
            let cur = self.st().cur[id];
            if let Some(op) = cur {
                self.host.op_kill(op);
                let old = {
                    let mut s = self.st();
                    s.cur[id] = None;
                    s.cur_completion[id].take()
                };
                self.release(old);
            }
            // the walk reaches ops queued from inside a kill, as the original's list iterator did
            let mut i = 0;
            loop {
                let Some(op) = self.st().queue[id].get(i).copied() else { break };
                let was_not_pending = self.host.op_status(op) != WS_PENDING;
                self.host.op_kill(op);
                if was_not_pending {
                    self.host.op_force_finish(op, WS_KILLED);
                }
                i += 1;
            }
            let q = std::mem::take(&mut self.st().queue[id]);
            for op in q {
                self.release(Some(op));
            }
        }
        let socket = self.st().socket;
        if let Some(sock) = socket {
            self.host.socket_kill(sock);
            let old = self.st().socket.take();
            self.release(old);
        }
    }

    /// `QueueOp(op)`: send only on the send queue while pipelining, else send and receive on the receive queue.
    pub(crate) fn queue_op(&self, op: HttpObj) {
        let _l = self.enter();
        let pipeline = self.st().do_pipeline;
        self.host.op_set_mode(op, if pipeline { 0 } else { 1 });
        self.queue_op_id(op, if pipeline { 0 } else { 1 });
    }

    /// `QueueOp(op, id)`: appended (a reference); run when the queue was empty.
    pub(crate) fn queue_op_id(&self, op: HttpObj, id: usize) {
        let _l = self.enter();
        self.host.add_ref(op);
        let alone = {
            let mut s = self.st();
            s.queue[id].push_back(op);
            s.queue[id].len() == 1
        };
        if alone {
            self.run_op(id);
        }
    }

    /// `RunOp`: unless retrying, the queue's front op becomes the running one (when none runs): its completion
    /// saved and replaced by the connection's, the socket handed over, run with its timeout.
    pub(crate) fn run_op(&self, id: usize) {
        let _l = self.enter();
        let op = {
            let mut s = self.st();
            if s.retry || s.queue[id].is_empty() || s.cur[id].is_some() {
                return;
            }
            let op = s.queue[id].pop_front().unwrap_or(HttpObj::NULL);
            s.cur[id] = Some(op);
            op
        };
        let completion = self.host.op_completion(op);
        let old = std::mem::replace(&mut self.st().cur_completion[id], completion);
        self.release(old);
        self.host.op_set_conn_completion(op);
        let socket = self.st().socket;
        self.host.op_prepare(op, socket);
        self.host.op_run_async(op);
        self.release(Some(op));
    }

    /// `OpCallback`: a running op ended. Its saved completion is put back. Outside retry mode the connection takes
    /// the op's socket (a receive with a socket counts toward pipelining's successes); no socket while pipelining
    /// with more on the line starts the retry mode, killing the running ops. In retry mode a received op completes
    /// and the rest are queued again; when nothing runs, the queues are queued again (pipelining off after three
    /// failures) and the next op runs. Otherwise a sent op with a socket moves to the receive queue, any other
    /// completes; then the queue's next op runs.
    pub(crate) fn op_callback(&self, op: HttpObj) {
        let found = {
            let mut s = self.st();
            match (0..2).find(|&i| s.cur[i] == Some(op)) {
                Some(id) => {
                    s.cur[id] = None;
                    Some((id, s.cur_completion[id].take()))
                }
                None => None,
            }
        };
        let Some((id, completion)) = found else { return };
        self.host.op_set_completion(op, completion);

        if !self.st().retry {
            let socket = self.host.op_socket(op);
            let old = std::mem::replace(&mut self.st().socket, socket);
            self.release(old);
            let drop_line = {
                let mut s = self.st();
                if id == 1 && s.socket.is_some() {
                    s.successes += 1;
                    if s.successes > 2 {
                        s.failures = 0;
                    }
                }
                s.socket.is_none()
                    && s.do_pipeline
                    && (!s.queue[1].is_empty() || s.cur[1].is_some() || s.cur[0].is_some())
            };
            if drop_line {
                let _l = self.enter();
                self.st().retry = true;
                for i in 0..2 {
                    let cur = self.st().cur[i];
                    if let Some(c) = cur {
                        self.host.op_kill(c);
                    }
                }
            }
        }

        if self.st().retry {
            if id != 0 && self.host.op_status(op) == WS_SUCCESS {
                if let Some(c) = completion {
                    self.host.complete(c, op);
                }
            } else {
                self.queue_op(op);
            }
            let idle = {
                let s = self.st();
                s.cur[0].is_none() && s.cur[1].is_none()
            };
            if idle {
                let _l = self.enter();
                let last = {
                    let mut s = self.st();
                    let mut last = 1;
                    if s.do_pipeline && {
                        s.failures += 1;
                        s.failures > 2
                    } {
                        s.do_pipeline = false;
                        last = 0;
                    }
                    last
                };
                for q in (last..=1).rev() {
                    let ops = std::mem::take(&mut self.st().queue[q]);
                    for &o in &ops {
                        self.queue_op(o);
                    }
                    for o in ops {
                        self.release(Some(o));
                    }
                }
                let pipeline = {
                    let mut s = self.st();
                    s.retry = false;
                    s.do_pipeline
                };
                self.run_op(if pipeline { 0 } else { 1 });
            }
            self.release(completion);
            return;
        }
        let has_socket = self.st().socket.is_some();
        if id == 0 && has_socket && self.host.op_status(op) == WS_HTTP_SEND_SUCCESS {
            self.host.op_set_mode(op, 2);
            self.queue_op_id(op, 1);
        } else {
            if let Some(c) = completion {
                self.host.complete(c, op);
            }
            let now = self.host.now();
            self.st().last_use = now;
        }
        self.run_op(id);
        self.release(completion);
    }

    /// `GetNumOps`: the queued ops and the running ones (no lock, as the original).
    #[cfg(test)]
    pub(crate) fn num_ops(&self) -> i32 {
        let s = self.st();
        let mut n = 0;
        for i in 0..2 {
            n += s.queue[i].len() as i32;
            if s.cur[i].is_some() {
                n += 1;
            }
        }
        n
    }
}

impl Drop for EeWonHttpConn {
    /// The members in the original's reverse order: the saved completions, the queues, the socket.
    fn drop(&mut self) {
        let s = std::mem::take(&mut *self.st());
        for c in s.cur_completion.into_iter().rev() {
            self.release(c);
        }
        for q in s.queue.into_iter().rev() {
            for op in q {
                self.release(Some(op));
            }
        }
        self.release(s.socket);
    }
}

// ---- HTTPSession

/// Host callbacks for [`EeWonHttpSession`].
pub(crate) trait HttpSessionHost: Send + Sync {
    fn lock(&self);
    fn unlock(&self);
    fn add_ref(&self, obj: HttpObj);
    fn release(&self, obj: HttpObj);
    /// the op's `mHost`
    fn op_host(&self, op: HttpObj) -> Vec<u8>;
    /// `new HTTPConnection(NULL)`: a reference
    fn new_conn(&self) -> HttpObj;
    /// the connection's `QueueOp(op)`
    fn conn_queue_op(&self, conn: HttpObj, op: HttpObj);
    /// the connection's `Kill`
    fn conn_kill(&self, conn: HttpObj);
    /// the connection's `GetNumOps`
    #[cfg(test)]
    fn conn_num_ops(&self, conn: HttpObj) -> i32;
}

/// `HTTPSession`: the connections by host, `StringLessNoCase`'s order (the upper-cased bytes, signed, then the
/// length; a host equal but for case finds the first one's connection).
pub struct EeWonHttpSession {
    host: Box<dyn HttpSessionHost>,
    conns: Mutex<BTreeMap<Vec<i8>, Option<HttpObj>>>,
}

fn host_key(host: &[u8]) -> Vec<i8> {
    host.iter().map(|&b| strcase::upper_byte(b) as i8).collect()
}

struct SessionLocked<'a>(&'a dyn HttpSessionHost);
impl Drop for SessionLocked<'_> {
    fn drop(&mut self) {
        self.0.unlock();
    }
}

impl EeWonHttpSession {
    pub(crate) fn new(host: Box<dyn HttpSessionHost>) -> Self {
        EeWonHttpSession { host, conns: Mutex::new(BTreeMap::new()) }
    }

    fn map(&self) -> MutexGuard<'_, BTreeMap<Vec<i8>, Option<HttpObj>>> {
        self.conns.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn enter(&self) -> SessionLocked<'_> {
        self.host.lock();
        SessionLocked(&*self.host)
    }

    /// `AddOp`: the op queued on its host's connection, made on first use.
    pub(crate) fn add_op(&self, op: HttpObj) {
        let _l = self.enter();
        let host = self.host.op_host(op);
        let key = host_key(&host);
        let stored = *self.map().entry(key.clone()).or_insert(None);
        let conn = match stored {
            Some(c) => c,
            None => {
                let c = self.host.new_conn();
                let old = self.map().insert(key, Some(c)).flatten();
                if let Some(o) = old {
                    self.host.release(o);
                }
                c
            }
        };
        // a reference for the call, as the original's local SmartPtr
        self.host.add_ref(conn);
        self.host.conn_queue_op(conn, op);
        self.host.release(conn);
    }

    /// The connections in map order, walked past inserts made inside a call.
    fn each(&self, mut f: impl FnMut(HttpObj)) {
        use std::ops::Bound::{Excluded, Unbounded};
        let mut at = self.map().iter().next().map(|(k, v)| (k.clone(), *v));
        while let Some((key, conn)) = at {
            if let Some(c) = conn {
                f(c);
            }
            let m = self.map();
            at = m.range::<Vec<i8>, _>((Excluded(&key), Unbounded)).next().map(|(k, v)| (k.clone(), *v));
        }
    }

    /// `KillAll`: every connection killed, in host order.
    pub(crate) fn kill_all(&self) {
        let _l = self.enter();
        self.each(|c| self.host.conn_kill(c));
    }

    /// `GetNumOps`: the connections' ops summed.
    #[cfg(test)]
    pub(crate) fn num_ops(&self) -> i32 {
        let _l = self.enter();
        let mut n = 0;
        self.each(|c| n += self.host.conn_num_ops(c));
        n
    }
}

impl Drop for EeWonHttpSession {
    fn drop(&mut self) {
        let m = std::mem::take(&mut *self.map());
        for c in m.into_values().flatten() {
            self.host.release(c);
        }
    }
}

#[cfg(test)]
#[path = "httpengine_tests.rs"]
mod tests;
