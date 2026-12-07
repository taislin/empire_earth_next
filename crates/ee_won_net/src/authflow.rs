//! `AuthContext`'s peer sessions and certificate flow (WONAuth/AuthContext.cpp) as a Rust object: the session cache
//! (a map from an address to its last use and its sessions, with the clean-up cursor that `PutSession` advances
//! five entries a call), the waiting `LightGetCertOp`s (a set in address order), the running `GetCertOp`, the
//! auto-refresh timer, the refresh status and the auto-refresh flag, and every step that touches them:
//! `PutSession`, `GetSession`, `SetPeerData`'s clear, `AutoRefreshCallback`, `StopAutoRefresh`,
//! `SetDoAutoRefresh`, `Kill`, `StartAutoRefresh`, `GetCertCallback`, `RefreshAsync` and `RefreshBlock`; and
//! the context's peer data (`mPeerData`: `GetPeerData`, `SetPeerData`, `IsExpired`, and the auto-refresh's reads
//! of its validity and expire delta) and `LightGetCertOp`'s own member, the peer data a refresh hands it
//! ([`EeWonLightCert`]).
//!
//! No borrow of the state lives across a host call: an op's `Kill`, `Run` or `Finish` can complete it inside the
//! call, and its completion comes back into this object. The behaviour is `golden_authflow.txt`, recorded over the
//! original's statements.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::authctx;
use crate::peerobj::{self, EeWonAuthObj, PeerData};
use crate::rc::WonObj;

/// Host callbacks for [`EeWonAuthFlow`].
pub(crate) trait AuthFlowHost: Send + Sync {
    /// `RefCount::AddRef`
    fn add_ref(&self, obj: WonObj);
    /// `RefCount::Release`
    fn release(&self, obj: WonObj);
    /// `AsyncOp::Kill(true)`
    fn op_kill(&self, op: WonObj);
    /// `AsyncOp::IsKilled`
    fn op_killed(&self, op: WonObj) -> bool;
    /// `AsyncOp::GetStatus`
    fn op_status(&self, op: WonObj) -> i32;
    /// `AsyncOp::RunAsync`
    fn op_run_async(&self, op: WonObj, timeout: i32);
    /// `AsyncOp::Run(mode, timeout)`
    fn op_run(&self, op: WonObj, mode: i32, timeout: u32) -> i32;
    /// `AsyncOp::Finish`
    fn op_finish(&self, op: WonObj, status: i32);
    /// a new `AsyncOp` (one reference) whose completion is `StaticAutoRefreshCallback` on the context
    fn new_timer(&self) -> WonObj;
    /// a new `GetCertOp` on the context (one reference), its completion `StaticGetCertCallback` when asked
    fn new_cert_op(&self, with_completion: bool) -> WonObj;
    /// `GetCertOp::GetPeerData`: its peer data, or None
    fn cert_peer_data(&self, op: WonObj) -> Option<Arc<PeerData>>;
    /// Optional stand-in session last-use (for unit tests); `None` uses `hostauth` session handles.
    fn stand_in_session_last_use(&self, _session: WonObj) -> Option<i64> {
        None
    }
    /// Whether sessions are stand-in objects held via `add_ref`/`release` (tests) instead of `hostauth` handles.
    fn uses_stand_in_sessions(&self) -> bool {
        false
    }
}

/// `LightGetCertOp`'s member: the peer data `GetCertCallback` hands the waiting op (`SetPeerData`), read by its
/// owner when the op completes (`GetPeerData`). Shared (an `Arc`) by the owner and the context's refresh set.
#[derive(Default)]
pub struct EeWonLightCert {
    peer: Mutex<Option<Arc<PeerData>>>,
}

impl EeWonLightCert {
    pub(crate) fn new() -> Arc<EeWonLightCert> {
        Arc::new(EeWonLightCert::default())
    }

    /// `GetPeerData()`.
    pub(crate) fn peer(&self) -> Option<Arc<PeerData>> {
        self.peer.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// `SetPeerData(data)`.
    pub(crate) fn set_peer(&self, peer: Option<Arc<PeerData>>) {
        let old = std::mem::replace(&mut *self.peer.lock().unwrap_or_else(|e| e.into_inner()), peer);
        drop(old);
    }
}

/// `SessionStruct`.
#[derive(Default)]
struct Record {
    last_use: i64,
    sessions: VecDeque<WonObj>,
}

#[derive(Default)]
struct State {
    /// `mRefreshSet`: by the op's address (`SmartPtr::Comp`), the op and its member
    refresh: BTreeMap<usize, (WonObj, Arc<EeWonLightCert>)>,
    /// `mGetCertOp`
    get_cert: Option<WonObj>,
    /// `mAutoRefreshOp`
    auto_op: Option<WonObj>,
    /// `mRefreshStatus`
    refresh_status: i32,
    /// `mDoAutoRefresh`
    do_auto: bool,
    /// `mSessionMap`: by the address's 6-byte wire form (`IPAddr::operator<`)
    sessions: BTreeMap<[u8; 6], Record>,
    /// `mSessionCleanItr`: the entry's key, `None` for `end()`
    clean: Option<[u8; 6]>,
    /// `mPeerData` (None: the original's NULL, which it never held after `Init`)
    peer: Option<Arc<PeerData>>,
}

/// `AuthContext`'s sessions and certificate flow.
pub struct EeWonAuthFlow {
    host: Arc<dyn AuthFlowHost>,
    state: Mutex<State>,
}

/// `INFINITE` as `RefreshAsync`'s `(long)timeout`.
const INFINITE: u32 = 0xffff_ffff;

fn next_key<K: Ord + Copy, V>(map: &BTreeMap<K, V>, key: K) -> Option<K> {
    use std::ops::Bound::{Excluded, Unbounded};
    map.range((Excluded(key), Unbounded)).next().map(|(k, _)| *k)
}

impl EeWonAuthFlow {
    pub(crate) fn new(host: Arc<dyn AuthFlowHost>) -> Self {
        EeWonAuthFlow { host, state: Mutex::new(State { refresh_status: 0x186a4, ..State::default() }) }
    }

    fn session_add_ref(&self, p: WonObj) {
        if self.host.uses_stand_in_sessions() {
            self.host.add_ref(p);
        } else {
            crate::hostauth::add_ref(crate::hostop::Obj(p.addr()));
        }
    }

    fn session_release(&self, p: WonObj) {
        if self.host.uses_stand_in_sessions() {
            self.host.release(p);
        } else {
            crate::hostauth::release(crate::hostop::Obj(p.addr()));
        }
    }

    fn sessions_release(&self, list: impl IntoIterator<Item = WonObj>) {
        for p in list {
            self.session_release(p);
        }
    }

    fn session_last_use(&self, p: WonObj) -> i64 {
        if let Some(t) = self.host.stand_in_session_last_use(p) {
            t
        } else {
            crate::hostauth::session_last_use(crate::hostop::Obj(p.addr()))
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn release(&self, o: Option<WonObj>) {
        if let Some(p) = o {
            self.host.release(p);
        }
    }

    fn release_all(&self, objs: impl IntoIterator<Item = WonObj>) {
        for p in objs {
            self.release(Some(p));
        }
    }

    #[cfg(test)]
    pub(crate) fn refresh_status(&self) -> i32 {
        self.lock().refresh_status
    }

    /// `PutSession`: the session (a new reference) appended to the address's list and its last use set; then up to
    /// five steps of the clean-up cursor, each dropping an entry unused for over 300 seconds (or wrapping to the
    /// first entry at the end, which ends the walk).
    pub(crate) fn put_session(&self, key: [u8; 6], session: WonObj, now: i64) {
        if session.is_null() {
            return;
        }
        self.session_add_ref(session);
        let mut dropped = Vec::new();
        {
            let mut s = self.lock();
            let r = s.sessions.entry(key).or_default();
            r.last_use = now;
            r.sessions.push_back(session);
            for _ in 0..5 {
                let Some(at) = s.clean else {
                    s.clean = s.sessions.keys().next().copied();
                    break;
                };
                let next = next_key(&s.sessions, at);
                if now.wrapping_sub(s.sessions[&at].last_use) > 300 {
                    let r = s.sessions.remove(&at).unwrap_or_default();
                    dropped.push(r.sessions);
                }
                s.clean = next;
            }
        }
        for list in dropped {
            self.sessions_release(list);
        }
    }

    /// `GetSession`: the address's entry gets its last use; its sessions are taken from the front until one was
    /// used within 300 seconds (returned, a reference the caller adopts); `WonObj::NULL` when none.
    pub(crate) fn get_session(&self, key: [u8; 6], now: i64) -> WonObj {
        {
            let mut s = self.lock();
            let Some(r) = s.sessions.get_mut(&key) else {
                return WonObj::NULL;
            };
            r.last_use = now;
        }
        loop {
            let next = {
                let mut s = self.lock();
                match s.sessions.get_mut(&key) {
                    Some(r) => r.sessions.pop_front(),
                    None => None,
                }
            };
            let Some(session) = next else {
                return WonObj::NULL;
            };
            let used = self.session_last_use(session);
            if now.wrapping_sub(used) < 300 {
                return session;
            }
            self.session_release(session);
        }
    }

    /// `GetPeerData`.
    pub(crate) fn peer_data(&self) -> Option<Arc<PeerData>> {
        self.lock().peer.clone()
    }

    /// `IsExpired(extra)` at `now`: the second certificate's (no peer data: expired).
    pub(crate) fn is_expired(&self, extra: i64, now: i64) -> bool {
        self.lock().peer.as_ref().is_none_or(|p| p.cert2_expired(now, extra))
    }

    /// `SetPeerData`: the peer data replaced, then every cached session dropped, the cursor at the end.
    pub(crate) fn set_peer_data(&self, peer: Option<Arc<PeerData>>) {
        let (old, map) = {
            let mut s = self.lock();
            let old = std::mem::replace(&mut s.peer, peer);
            s.clean = None;
            (old, std::mem::take(&mut s.sessions))
        };
        drop(old);
        for (_, r) in map {
            self.sessions_release(r.sessions);
        }
    }

    /// `AutoRefreshCallback`: only the current timer counts; it is dropped, and unless it was killed a refresh
    /// starts.
    pub(crate) fn auto_refresh_callback(&self, op: WonObj) {
        let old = {
            let mut s = self.lock();
            if s.auto_op != Some(op) {
                return;
            }
            s.auto_op.take()
        };
        self.release(old);
        if self.host.op_killed(op) {
            return;
        }
        self.refresh_async(WonObj::NULL, None, INFINITE);
    }

    /// `StopAutoRefresh`: the timer killed (its completion may come back inside), then dropped.
    pub(crate) fn stop_auto_refresh(&self) {
        let Some(op) = self.lock().auto_op else {
            return;
        };
        self.host.op_kill(op);
        let old = self.lock().auto_op.take();
        self.release(old);
    }

    /// `SetDoAutoRefresh` (`now` the time the peer data's expire delta is read at).
    pub(crate) fn set_do_auto_refresh(&self, enabled: bool, now: i64) {
        self.lock().do_auto = enabled;
        self.start_auto_refresh(false, now);
    }

    /// `Kill`: the running request killed, then the timer stopped.
    pub(crate) fn kill(&self) {
        let op = self.lock().get_cert;
        if let Some(op) = op {
            self.host.op_kill(op);
        }
        self.stop_auto_refresh();
    }

    /// `StartAutoRefresh`: the timer stopped, then a new one started for `auto_refresh_wait`'s seconds.
    pub(crate) fn start_auto_refresh(&self, force: bool, now: i64) {
        self.stop_auto_refresh();
        let (enabled, peer) = {
            let s = self.lock();
            (s.do_auto, s.peer.clone())
        };
        let valid = enabled && peer.as_ref().is_some_and(|p| p.is_valid());
        let delta = if valid { peer.as_ref().map_or(0, |p| p.expire_delta(now)) } else { 0 };
        drop(peer);
        let Some(wait) = authctx::auto_refresh_wait(enabled, force, valid, delta) else {
            return;
        };
        let op = self.host.new_timer();
        let old = self.lock().auto_op.replace(op);
        self.release(old);
        let ms = (wait as u32).wrapping_mul(1000) as i32;
        self.host.op_run_async(op, ms);
    }

    /// `GetCertCallback`: only the current request counts; each waiting op (in address order, including those a
    /// completion adds during the walk past the current one) gets the request's peer data and is finished with its
    /// status; then the set is cleared, the request dropped, its status kept and the timer restarted (forced).
    pub(crate) fn get_cert_callback(&self, op: WonObj, now: i64) {
        if self.lock().get_cert != Some(op) {
            return;
        }
        let peer = self.host.cert_peer_data(op);
        let entry = |s: &State, k: usize| (k, s.refresh[&k].0, s.refresh[&k].1.clone());
        let mut at = {
            let s = self.lock();
            s.refresh.keys().next().map(|&k| entry(&s, k))
        };
        while let Some((key, waiting, cert)) = at {
            cert.set_peer(peer.clone());
            let status = self.host.op_status(op);
            self.host.op_finish(waiting, status);
            let s = self.lock();
            at = next_key(&s.refresh, key).map(|k| entry(&s, k));
        }
        let set = std::mem::take(&mut self.lock().refresh);
        self.release_all(set.into_values().map(|(o, _)| o));
        let old = self.lock().get_cert.take();
        self.release(old);
        let status = self.host.op_status(op);
        self.lock().refresh_status = status;
        self.start_auto_refresh(true, now);
        drop(peer);
    }

    /// `RefreshAsync`: the timer stopped; the waiting op (if any: its run `light`, its member `cert`) added to the
    /// set and run; a request started when none runs (`Run(1, 60000)`: it may complete inside), its status the
    /// refresh status.
    pub(crate) fn refresh_async(&self, light: WonObj, cert: Option<Arc<EeWonLightCert>>, timeout: u32) {
        self.stop_auto_refresh();
        if !light.is_null() {
            let new = {
                let mut s = self.lock();
                let key = light.addr();
                let fresh = !s.refresh.contains_key(&key);
                if fresh {
                    s.refresh.insert(key, (light, cert.unwrap_or_default()));
                }
                fresh
            };
            if new {
                self.host.add_ref(light);
            }
            self.host.op_run_async(light, timeout as i32);
        }
        if self.lock().get_cert.is_some() {
            return;
        }
        let op = self.host.new_cert_op(true);
        let old = self.lock().get_cert.replace(op);
        self.release(old);
        let status = self.host.op_run(op, 1, 60000);
        self.lock().refresh_status = status;
    }

    /// `RefreshBlock`: a request of its own run blocking; on success the timer restarts. Returns the refresh
    /// status, read again after the restart as the original did.
    pub(crate) fn refresh_block(&self, timeout: u32, now: i64) -> i32 {
        let op = self.host.new_cert_op(false);
        let status = self.host.op_run(op, 2, timeout);
        self.lock().refresh_status = status;
        if self.lock().refresh_status == 0 {
            self.start_auto_refresh(false, now);
        }
        let status = self.lock().refresh_status;
        self.release(Some(op));
        status
    }
}

impl Drop for EeWonAuthFlow {
    /// The members in the original's reverse order: the sessions, the timer, the request, the waiting ops.
    fn drop(&mut self) {
        let s = std::mem::take(&mut *self.lock());
        for (_, r) in s.sessions {
            self.sessions_release(r.sessions);
        }
        self.release(s.auto_op);
        self.release(s.get_cert);
        self.release_all(s.refresh.into_values().map(|(o, _)| o));
    }
}

/// `SetPeerData(data)`: a reference of its own to `peer` (none: none), then the sessions cleared.
#[cfg(test)]
pub fn ee_won_auth_flow_set_peer_data(f: &EeWonAuthFlow, peer: Option<&EeWonAuthObj>) {
    f.set_peer_data(peerobj::peer_of(peer))
}

/// `GetPeerData()`: a new reference the caller frees (`ee_won_authobj_free`), NULL for none.
#[cfg(test)]
pub fn ee_won_auth_flow_peer_data(f: &EeWonAuthFlow) -> *mut EeWonAuthObj {
    f.peer_data().map_or(std::ptr::null_mut(), peerobj::peer_ref)
}

/// A new reference of the caller's to a borrowed light op member.
///
/// # Safety
/// `cert` NULL or from `ee_won_light_cert_new` (alive).
pub(crate) unsafe fn light_ref(cert: *const EeWonLightCert) -> Option<Arc<EeWonLightCert>> {
    if cert.is_null() {
        return None;
    }
    // SAFETY: a live Arc's pointer (contract): one more count, then an Arc for it
    unsafe {
        Arc::increment_strong_count(cert);
        Some(Arc::from_raw(cert))
    }
}

/// `new LightGetCertOp`'s member (no peer data): a reference, freed with `ee_won_light_cert_free`.
pub fn ee_won_light_cert_new() -> *mut EeWonLightCert {
    Arc::into_raw(EeWonLightCert::new()).cast_mut()
}

/// Drops a reference (NULL: nothing).
///
/// # Safety
/// `cert` from `ee_won_light_cert_new`, not used afterwards.
pub unsafe fn ee_won_light_cert_free(cert: *mut EeWonLightCert) {
    if !cert.is_null() {
        // SAFETY: the caller's reference
        drop(unsafe { Arc::from_raw(cert.cast_const()) });
    }
}

/// `GetPeerData()`: a new reference (`ee_won_authobj_free`), NULL for none.
pub fn ee_won_light_cert_peer(cert: &EeWonLightCert) -> *mut EeWonAuthObj {
    cert.peer().map_or(std::ptr::null_mut(), peerobj::peer_ref)
}

/// `SetPeerData(data)` (none: none; a reference of its own).
pub fn ee_won_light_cert_set_peer(cert: &EeWonLightCert, peer: Option<&EeWonAuthObj>) {
    cert.set_peer(peerobj::peer_of(peer))
}

#[cfg(test)]
#[path = "authflow_tests.rs"]
mod tests;
