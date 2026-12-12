//! Owns lobby logic references and runs initialization, ticks and shutdown in registration order.
//! Each pass re-reads the list without holding its lock across a callback. This lets a nested
//! registration join the same pass. The first failed callback stops dispatch.

use std::sync::{Arc, Mutex};

use crate::lobbyprv::EE_WON_LOBBY_THROWN;

/// The host's ops: each one C++ statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicMgrOp {
    /// `((LobbyLogic*)a)->AddRef()`.
    AddRef = 1,
    /// `((LobbyLogic*)a)->Release()`.
    Release,
    /// Initialize one registered logic.
    InitComponent,
    /// `return WON_GUARDED_V(((LobbyLogic*)a)->Kill())`.
    Kill,
    /// `return WON_GUARDED_V(((LobbyLogic*)a)->Reset())` (the timer tick: vtable slot 0xc).
    Reset = 7,
}

/// The host: `(op, a, b) -> result`.
pub type EeWonLogicMgrHostFn = Option<fn(op: EeWonLogicMgrOp, a: isize, b: isize) -> isize>;

/// The inward calls (the C++ class's methods).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicMgrCall {
    /// `AddLogic(a)`.
    AddLogic = 1,
    /// `Init(a)`.
    Init,
    /// `Kill()`.
    Kill,
    /// `DispatchTimerEvent()`.
    DispatchTimerEvent = 6,
}

/// The manager.
pub struct EeWonLogicMgr {
    host: EeWonLogicMgrHostFn,
    list: Mutex<Vec<isize>>,
}

impl EeWonLogicMgr {
    fn op(&self, op: EeWonLogicMgrOp, a: isize, b: isize) -> isize {
        // the logics' references in the game (ee_won_net rc.rs, R6 WON lobby and network round 44)
        if ee_won_core::game::is_game() {
            if let Some(r) = crate::hostops::logicmgr_ref(op, a) {
                return r;
            }
            if crate::logicshell::is_made(a as *const std::ffi::c_void) {
                use crate::logicshell::EeWonLogicShellV as V;
                use EeWonLogicMgrOp as O;
                let l = a as *mut std::ffi::c_void;
                match op {
                    O::InitComponent => return crate::logicshell::made_virtual(l, V::InitComponent, b, 0, 0, 0),
                    O::Kill => {
                        crate::logicshell::made_kill(l);
                        return 0;
                    }
                    O::Reset => return crate::logicshell::made_virtual(l, V::Reset, 0, 0, 0, 0),
                    _ => {}
                }
            }
        }
        match self.host {
            Some(f) => f(op, a, b),
            None => 0,
        }
    }

    /// The op on every logic, front to back; stops at a thrown exception (answered).
    fn each(&self, op: EeWonLogicMgrOp, b: isize) -> isize {
        let mut i = 0;
        loop {
            let logic = {
                let list = self.list.lock().unwrap_or_else(|e| e.into_inner());
                match list.get(i) {
                    Some(&l) => l,
                    None => return 0,
                }
            };
            if self.op(op, logic, b) == EE_WON_LOBBY_THROWN {
                return EE_WON_LOBBY_THROWN;
            }
            i += 1;
        }
    }

    fn call(&self, call: EeWonLogicMgrCall, a: isize) -> isize {
        use EeWonLogicMgrCall as C;
        use EeWonLogicMgrOp as O;
        match call {
            C::AddLogic => {
                // `push_back(SmartPtr<LobbyLogic>(a))`
                if a != 0 {
                    self.op(O::AddRef, a, 0);
                }
                self.list.lock().unwrap_or_else(|e| e.into_inner()).push(a);
                0
            }
            C::Init => self.each(O::InitComponent, a),
            C::Kill => self.each(O::Kill, 0),
            C::DispatchTimerEvent => self.each(O::Reset, 0),
        }
    }
}

impl Drop for EeWonLogicMgr {
    fn drop(&mut self) {
        // the list's nodes, front to back, each releasing its logic
        let list = std::mem::take(&mut *self.list.lock().unwrap_or_else(|e| e.into_inner()));
        for logic in list {
            if logic != 0 {
                self.op(EeWonLogicMgrOp::Release, logic, 0);
            }
        }
    }
}

static MGRS: Mutex<Vec<Option<Arc<EeWonLogicMgr>>>> = Mutex::new(Vec::new());

/// A new, empty manager (1-based handle).
pub(crate) fn ee_won_logicmgr_new(host: EeWonLogicMgrHostFn) -> usize {
    let arc = Arc::new(EeWonLogicMgr { host, list: Mutex::new(Vec::new()) });
    let mut g = MGRS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pos) = g.iter().position(|s| s.is_none()) {
        g[pos] = Some(arc);
        pos + 1
    } else {
        g.push(Some(arc));
        g.len()
    }
}

/// Frees a manager, releasing its logics.
pub(crate) fn ee_won_logicmgr_free(handle: usize) {
    let removed = {
        let mut g = MGRS.lock().unwrap_or_else(|e| e.into_inner());
        handle.checked_sub(1).and_then(|i| g.get_mut(i)).and_then(Option::take)
    };
    drop(removed);
}

/// A call on a manager: 0, or `EE_WON_LOBBY_THROWN` when a logic's call threw.
pub(crate) fn ee_won_logicmgr_call(handle: usize, call: EeWonLogicMgrCall, a: isize) -> isize {
    let mgr = {
        let g = MGRS.lock().unwrap_or_else(|e| e.into_inner());
        handle.checked_sub(1).and_then(|i| g.get(i)).and_then(|s| s.as_ref()).cloned()
    };
    match mgr {
        Some(m) => m.call(call, a),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static THROW_AT: RefCell<isize> = const { RefCell::new(0) };
        static MGR: RefCell<usize> = const { RefCell::new(0) };
    }

    fn host(op: EeWonLogicMgrOp, a: isize, b: isize) -> isize {
        LOG.with(|l| l.borrow_mut().push(format!("{op:?} {a} {b}")));
        match op {
            EeWonLogicMgrOp::Reset if a == 30 => {
                // a logic added while the dispatch runs is visited too
                let m = MGR.with(|m| *m.borrow());
                ee_won_logicmgr_call(m, EeWonLogicMgrCall::AddLogic, 40);
                0
            }
            _ if THROW_AT.with(|t| *t.borrow()) == a && op != EeWonLogicMgrOp::AddRef => EE_WON_LOBBY_THROWN,
            _ => 0,
        }
    }

    fn log() -> Vec<String> {
        LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
    }

    fn make(logics: &[isize]) -> usize {
        let m = ee_won_logicmgr_new(Some(host));
        MGR.with(|g| *g.borrow_mut() = m);
        for &l in logics {
            ee_won_logicmgr_call(m, EeWonLogicMgrCall::AddLogic, l);
        }
        log();
        m
    }

    #[test]
    fn dispatches_in_order_and_releases_front_to_back() {
        THROW_AT.with(|t| *t.borrow_mut() = 0);
        let m = make(&[10, 20, 30]);
        ee_won_logicmgr_call(m, EeWonLogicMgrCall::Init, 5);
        assert_eq!(log(), vec!["InitComponent 10 5", "InitComponent 20 5", "InitComponent 30 5"]);
        ee_won_logicmgr_call(m, EeWonLogicMgrCall::DispatchTimerEvent, 0);
        assert_eq!(log(), vec!["Reset 10 0", "Reset 20 0", "Reset 30 0", "AddRef 40 0", "Reset 40 0"]);
        ee_won_logicmgr_free(m);
        assert_eq!(log(), vec!["Release 10 0", "Release 20 0", "Release 30 0", "Release 40 0"]);
    }

    #[test]
    fn a_thrown_call_stops_the_dispatch() {
        THROW_AT.with(|t| *t.borrow_mut() = 20);
        let m = make(&[10, 20, 30]);
        let r = ee_won_logicmgr_call(m, EeWonLogicMgrCall::Init, 5);
        assert_eq!(r, EE_WON_LOBBY_THROWN);
        assert_eq!(log(), vec!["InitComponent 10 5", "InitComponent 20 5"]);
        THROW_AT.with(|t| *t.borrow_mut() = 0);
        ee_won_logicmgr_free(m);
    }
}
