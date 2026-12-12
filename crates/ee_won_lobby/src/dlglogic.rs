//! Lobby notices, questions and cancellable asynchronous operations.
//! Dialog callbacks operate directly on the model stack in lanview.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// `WS_Success`.
const WS_SUCCESS: i32 = 0;
/// `WS_Pending`.
const WS_PENDING: i32 = 100_000;

/// The ops (`a`..`d` as documented).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonDlgLogicOp {
    /// `a->Release()` of an async operation.
    ReleaseOp = 8,
    /// `a->AddRef()` of an async operation.
    AddRefOp,
    /// `((AsyncOp*)a)->Kill(true)`.
    OpKill,
    /// `((AsyncOp*)a)->ForceFinish(WS_Killed)`.
    OpForceFinishKilled,
    /// `((AsyncOp*)a)->GetStatus()`.
    OpGetStatus,
    /// `this->RunOp(a, new LogicCompletion<DialogLogic>(&DialogLogic::StatusOpComplete, this), b)`.
    RunOp,
    /// `LobbyIsSuspended()` (0 or 1).
    LobbySuspended = 32,
    /// `LobbyGetLobbySoundEffects()` (0 or 1).
    SoundEffects = 36,
    /// `LobbyPlaySound(LobbyGlobal_Error_Sound.get())`.
    PlayErrorSound,
}

/// The inward calls (the C++ class's methods).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonDlgLogicCall {
    /// `InitComponent(a)`.
    Init = 1,
    /// `KillHook()`.
    KillHook,
    /// Reset is handled by the owner of the model stack.
    Reset,
    /// `StatusOpComplete(a)`.
    StatusOpComplete,
    /// 0 cancelled, 2 visible, 3 mode, 4 held operation.
    Field = 13,
}

/// The host: `(logic, op, a, b, c, d) -> result`; `logic` is the C++ DialogLogic.
pub type EeWonDlgLogicHostFn =
    Option<fn(logic: *mut c_void, op: EeWonDlgLogicOp, a: isize, b: isize, c: isize, d: isize) -> isize>;

use EeWonDlgLogicOp as Op;

/// DialogLogic's Rust half.
pub struct EeWonDlgLogic {
    logic: usize,
    host: EeWonDlgLogicHostFn,
    status_cancelled: AtomicBool,
    /// unset by the original's constructor (InitComponent sets it): false here
    status_visible: AtomicBool,
    status_op: AtomicIsize,
    /// unset by the original's constructor: 0 here
    status_mode: AtomicI32,
}

impl EeWonDlgLogic {
    pub fn new(logic: *mut c_void, host: EeWonDlgLogicHostFn) -> Self {
        Self {
            logic: logic as usize,
            host,
            status_cancelled: AtomicBool::new(false),
            status_visible: AtomicBool::new(false),
            status_op: AtomicIsize::new(0),
            status_mode: AtomicI32::new(0),
        }
    }

    fn op(&self, op: Op, a: isize, b: isize, c: isize, d: isize) -> isize {
        if let Some(r) = crate::logicshell::dlg_op(self.logic as *mut c_void, op, a, b) {
            return r;
        }
        if let Some(r) = crate::gameprv::dlglogic_op(op) {
            return r;
        }
        match self.host {
            Some(f) => f(self.logic as *mut c_void, op, a, b, c, d),
            None => 0,
        }
    }

    fn op1(&self, op: Op, a: isize) -> isize {
        self.op(op, a, 0, 0, 0)
    }

    /// A `SmartPtr` assignment: the old pointer released, then a reference added to the new one; nothing when equal.
    fn assign(&self, cell: &AtomicIsize, new: isize, add: Op, release: Op) {
        let old = cell.load(Ordering::Relaxed);
        if old == new {
            return;
        }
        if old != 0 {
            self.op1(release, old);
        }
        cell.store(new, Ordering::Relaxed);
        if new != 0 {
            self.op1(add, new);
        }
    }

    fn init(&self, _config: isize) {
        self.status_visible.store(false, Ordering::Relaxed);
        self.status_mode.store(0, Ordering::Relaxed);
        self.assign(&self.status_op, 0, Op::AddRefOp, Op::ReleaseOp);
    }

    fn kill_hook(&self) {
        let op = self.status_op.load(Ordering::Relaxed);
        if op != 0 {
            self.op1(Op::OpKill, op);
            self.assign(&self.status_op, 0, Op::AddRefOp, Op::ReleaseOp);
        }
    }

    fn status_op_complete(&self, op: isize) {
        if op != self.status_op.load(Ordering::Relaxed) || self.status_cancelled.load(Ordering::Relaxed) {
            return;
        }
        let mode = self.status_mode.load(Ordering::Relaxed);
        let done = mode == 2 || (mode == 1 && self.op1(Op::OpGetStatus, op) as i32 == WS_SUCCESS);
        let wait = ee_won_net::rc::WonObj::from_addr(op as usize);
        if done {
            crate::lanview::finish_status(wait, None);
        } else {
            let status = self.op1(Op::OpGetStatus, op) as i32;
            if crate::lanview::finish_status(wait, Some(status)) && status != WS_SUCCESS {
                self.play_error_sound();
            }
        }
    }

    /// Begin a cancellable operation. The callback owns the held operation until cancellation,
    /// automatic completion, or dismissal of a result that requires acknowledgement.
    pub(crate) fn begin_op_with_status(
        self: &Arc<Self>,
        wait_op: ee_won_net::rc::WonObj,
        dialog: crate::lanview::LobbyDialog,
        mode: i32,
        timeout: u32,
        then: Box<dyn FnOnce() + Send>,
    ) {
        if self.status_visible.load(Ordering::Relaxed) {
            self.op1(Op::OpForceFinishKilled, wait_op.addr() as isize);
            return then();
        }
        self.assign(&self.status_op, wait_op.addr() as isize, Op::AddRefOp, Op::ReleaseOp);
        self.status_cancelled.store(false, Ordering::Relaxed);
        self.status_mode.store(mode, Ordering::Relaxed);
        self.status_visible.store(true, Ordering::Relaxed);
        let me = Arc::clone(self);
        crate::lanview::ask_status(dialog, wait_op, move || {
            me.op_with_status_ended();
            me.status_visible.store(false, Ordering::Relaxed);
            then();
        });
        let suspended = self.op(Op::LobbySuspended, 0, 0, 0, 0) != 0;
        self.op(Op::RunOp, wait_op.addr() as isize, timeout as isize, 0, 0);
        if suspended {
            crate::lanview::finish_status(wait_op, None);
        }
    }

    /// RunOpWithStatus after its status dialog: a still pending operation cancelled and killed, the operation let go.
    fn op_with_status_ended(&self) {
        let held = self.status_op.load(Ordering::Relaxed);
        // a KillHook in the dialog's run had cleared it: nothing to cancel then
        if held != 0 && self.op1(Op::OpGetStatus, held) as i32 == WS_PENDING {
            self.status_cancelled.store(true, Ordering::Relaxed);
            self.op1(Op::OpKill, held);
        }
        self.assign(&self.status_op, 0, Op::AddRefOp, Op::ReleaseOp);
    }

    /// An error shares the status slot with network waits. Release it before resuming the caller.
    pub(crate) fn begin_notice(
        self: &Arc<Self>,
        dialog: crate::lanview::LobbyDialog,
        sound: bool,
        then: Box<dyn FnOnce() + Send>,
    ) {
        if self.status_visible.load(Ordering::Relaxed) {
            return then();
        }
        if sound {
            self.play_error_sound();
        }
        if self.op(Op::LobbySuspended, 0, 0, 0, 0) != 0 {
            return then();
        }
        self.status_visible.store(true, Ordering::Relaxed);
        let me = Arc::clone(self);
        crate::lanview::ask_prompt(dialog, move |_| {
            me.status_visible.store(false, Ordering::Relaxed);
            then();
        });
    }

    /// A question may cover a file picker or another prompt. Its caller receives the decision.
    pub(crate) fn begin_question(&self, dialog: crate::lanview::LobbyDialog, then: Box<dyn FnOnce(bool) + Send>) {
        self.play_error_sound();
        crate::lanview::ask_prompt(dialog, move |answer| then(answer.accepted));
    }

    fn play_error_sound(&self) {
        if self.op(Op::SoundEffects, 0, 0, 0, 0) != 0 {
            self.op(Op::PlayErrorSound, 0, 0, 0, 0);
        }
    }

    pub fn call(&self, call: EeWonDlgLogicCall, a: isize) -> isize {
        use EeWonDlgLogicCall as C;
        match call {
            C::Init => self.init(a),
            C::KillHook => self.kill_hook(),
            C::Reset => {}
            C::StatusOpComplete => self.status_op_complete(a),
            C::Field => {
                return match a {
                    0 => self.status_cancelled.load(Ordering::Relaxed) as isize,
                    2 => self.status_visible.load(Ordering::Relaxed) as isize,
                    3 => self.status_mode.load(Ordering::Relaxed) as isize,
                    4 => self.status_op.load(Ordering::Relaxed),
                    _ => 0,
                }
            }
        }
        0
    }

    fn release_all(&self) {
        let op = self.status_op.swap(0, Ordering::Relaxed);
        if op != 0 {
            self.op1(Op::ReleaseOp, op);
        }
    }
}

static DLG_LOGICS: OnceLock<Mutex<Vec<Option<Arc<EeWonDlgLogic>>>>> = OnceLock::new();

fn dlg_logics() -> std::sync::MutexGuard<'static, Vec<Option<Arc<EeWonDlgLogic>>>> {
    DLG_LOGICS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap()
}

/// A new DialogLogic object for `logic`.
pub(crate) fn ee_won_dlglogic_new(logic: *mut c_void, host: EeWonDlgLogicHostFn) -> *mut EeWonDlgLogic {
    let x = Arc::new(EeWonDlgLogic::new(logic, host));
    let mut g = dlg_logics();
    let idx = if let Some(pos) = g.iter().position(|s| s.is_none()) {
        g[pos] = Some(x);
        pos + 1
    } else {
        g.push(Some(x));
        g.len()
    };
    idx as *mut EeWonDlgLogic
}

/// The DialogLogic object `id` (`ee_won_dlglogic_new`'s; None when freed).
pub(crate) fn dlg_logic(id: usize) -> Option<Arc<EeWonDlgLogic>> {
    let g = dlg_logics();
    id.checked_sub(1).and_then(|i| g.get(i).and_then(|s| s.clone()))
}

/// Releases what the object holds and frees it.
pub(crate) fn ee_won_dlglogic_free(obj: *mut EeWonDlgLogic) {
    let id = obj as usize;
    let x = {
        let mut g = dlg_logics();
        id.checked_sub(1).and_then(|i| g.get_mut(i).and_then(Option::take))
    };
    if let Some(x) = x {
        x.release_all();
    }
}

/// One inward call (`EeWonDlgLogicCall`).
pub(crate) fn ee_won_dlglogic_call(obj: *const EeWonDlgLogic, call: EeWonDlgLogicCall, a: isize) -> isize {
    let id = obj as usize;
    let x = {
        let g = dlg_logics();
        id.checked_sub(1).and_then(|i| g.get(i).and_then(|s| s.clone()))
    };
    match x {
        Some(x) => x.call(call, a),
        None => 0,
    }
}

#[cfg(test)]
#[path = "dlglogic_tests.rs"]
mod tests;
