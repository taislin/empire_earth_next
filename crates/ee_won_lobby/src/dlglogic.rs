//! DialogLogic whole in Rust (R6 WONLobby round 2): the lobby's modal boxes (status waits, errors, OK/Cancel and
//! Yes/No questions) and the dialog stack they run on, inline in the lobby window or in popup windows.
//!
//! The C++ class stays the type its callers hold (`gLobbyData->mDialogLogic`, a `LobbyLogic` in the logic manager)
//! with one member, this object; its methods forward here. Every call on another object (a window, a component,
//! an async operation, the status and OK/Cancel dialogs, the lobby's globals) is one op of the host given to
//! `ee_won_dlglogic_new` (`DialogLogicHost` in `WONLobby/DialogLogic.cpp`).
//!
//! What the original held by `SmartPtr` (the two dialogs, the status operation, each stack entry's window and
//! component) is held here by reference: an op hands a pointer with a reference added and `Release*` ends it, in
//! the order the original's assignments and destructors did (an assignment releases the old pointer, then adds a
//! reference to the new one, and does nothing when they are equal).
//!
//! Re-entry: `RunDialog` runs a modal loop in which any lobby code runs, this object's calls included (a nested
//! dialog, the status operation's completion, a reset); `RunOp` may complete at once. So the state is in `Cell`s and
//! one `RefCell` stack that is never borrowed across an op, and DoDialog finds its own entry again by id after the
//! loop (the original kept a reference into its `std::list`, which a nested ClearDialogs never erases: the entry
//! is modal then).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// `WS_Success`.
const WS_SUCCESS: i32 = 0;
/// `WS_Pending`.
const WS_PENDING: i32 = 100_000;

/// The ops (`a`..`d` as documented).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonDlgLogicOp {
    /// `SafeGetComponent(a, aPtr, "OkCancelDialog", "DialogLogic.cpp", 48)` into a `SmartPtr<OkCancelDialog>`: the
    /// dialog with a reference added, or NULL.
    FindOkCancel = 1,
    /// `SafeGetComponent(a, aPtr, "StatusDialog", "DialogLogic.cpp", 49)`: the dialog with a reference, or NULL.
    FindStatus,
    /// `WindowManager::GetDefaultWindowManager()`: -1 when NULL, else its `GetPopupsInOwnWindow()` (0 or 1).
    WmPopups,
    /// `a->Release()` of a component (a dialog, a container).
    ReleaseComponent,
    /// `a->AddRef()` of a component.
    AddRefComponent,
    /// `a->Release()` of a window.
    ReleaseWindow,
    /// `a->AddRef()` of a window.
    AddRefWindow,
    /// `a->Release()` of an async operation.
    ReleaseOp,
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
    /// `GetLobbyWindow()->EndDialog(-1, NULL, a)` (the status dialog).
    EndDialog,
    /// `GetLobbyRoot()` (not held).
    LobbyRoot,
    /// `LobbyGetRootWindow()` (not held).
    RootWindow,
    /// `a->mParent` (a component).
    Parent,
    /// `((Container*)a)->RemoveChild(b)`.
    RemoveChild,
    /// `((Window*)a)->Close()`.
    WindowClose,
    /// `a->Width()` (a component).
    Width,
    /// `a->Height()`.
    Height,
    /// `a->GetBounds()` into `*(int(*)[4])b`: x, y, width, height.
    Bounds,
    /// `CreateNativeWindow()` into a `SmartPtr<Window>`, then its `SetOneComponentWindow(true)`: the window with a
    /// reference added.
    NewWindow,
    /// `a->SetParent(b); a->SetStyle(0x22); a->Create(WONRectangle(0, 0, 100, 100));
    /// LobbyAddLogicListener(a->mRoot); a->mRoot->SetColorScheme(LobbyGetColorScheme())`.
    SetUpPopup,
    /// `((Window*)a)->SetClientSize(b, c)`.
    SetClientSize,
    /// `((Window*)a)->mRoot.get()` (not held).
    WindowRoot,
    /// `((Window*)a)->Center(true)`.
    WindowCenter,
    /// `CenterLayout::Center((Container*)a, b, true, true)`.
    CenterLayout,
    /// `((Container*)a)->AddChild(b)`.
    AddChild,
    /// `((Window*)a)->Show(true)`.
    WindowShow,
    /// `((Window*)a)->RunDialog(b)`: the dialog's result.
    RunDialog,
    /// `LobbyIsSuspended()` (0 or 1).
    LobbySuspended,
    /// `((StatusDialog*)a)->SetText(*(GUIString*)b, *(GUIString*)c, d != 0)`.
    StatusSetText,
    /// `((StatusDialog*)a)->mStartTick = WONTickCount()`.
    StatusSetStartTick,
    /// `((StatusDialog*)a)->SetStatus(GetWONStatusString(b), false)`.
    StatusSetStatus,
    /// `LobbyGetLobbySoundEffects()` (0 or 1).
    SoundEffects,
    /// `LobbyPlaySound(LobbyGlobal_Error_Sound.get())`.
    PlayErrorSound,
    /// `((OkCancelDialog*)a)->SetText(*(GUIString*)b, *(GUIString*)c, OK or Yes, Cancel or No)`: Yes/No when
    /// `d != 0`.
    OkCancelSetText,
    /// `a->GetRootWindow()` (a component; not held).
    RootWindowOf,
    /// `((Container*)a)->InvalidateRect(WONRectangle(*(int(*)[4])b))`.
    InvalidateRect,
    // R6 WON lobby and network round 35: the statements of the cases logicsplit.rs composes in the game
    /// `WindowManager::GetDefaultWindowManager()` (not held).
    WmDefault,
    /// `((WindowManager*)a)->GetPopupsInOwnWindow()` (0 or 1).
    WmPopupsOf,
    /// `a->GetBounds().x` (a component).
    BoundsX,
    /// `a->GetBounds().y`.
    BoundsY,
    /// `a->GetBounds().width`.
    BoundsWidth,
    /// `a->GetBounds().height`.
    BoundsHeight,
    /// `sDlgNewWindow = CreateNativeWindow()` (NewWindow's local).
    NewWindowMake,
    /// `sDlgNewWindow->SetOneComponentWindow(true)`.
    NewWindowOneComponent,
    /// `sDlgNewWindow.get()`.
    NewWindowGet,
    /// `sDlgNewWindow = NULL`.
    NewWindowDrop,
    /// `((Window*)a)->SetParent((Window*)b)`.
    WindowSetParent,
    /// `((Window*)a)->SetStyle(0x22)`.
    WindowSetPopupStyle,
    /// `((Window*)a)->Create(WONRectangle(0, 0, 100, 100))`.
    WindowCreatePopup,
    /// `LobbyAddLogicListener(((Window*)a)->mRoot.get())`.
    WindowListenRoot,
    /// `((Window*)a)->mRoot->SetColorScheme(LobbyGetColorScheme())`.
    WindowRootSetScheme,
    /// `sDlgStatusText = GetWONStatusString(a)` (StatusSetStatus's local).
    StatusTextOf,
    /// `((StatusDialog*)a)->SetStatus(sDlgStatusText, false)`.
    StatusSetHeldText,
    /// `sDlgStatusText = GUIString()`.
    StatusTextDrop,
    /// `sDlgButtons[a] = &gLobbyResources[b].mString` (OkCancelSetText's local).
    ButtonTextSet,
    /// `((OkCancelDialog*)a)->SetText(*(GUIString*)b, *(GUIString*)c, sDlgButtons)`.
    OkCancelSetHeldText,
}

/// The inward calls (the C++ class's methods).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonDlgLogicCall {
    /// `InitComponent(a)`.
    Init = 1,
    /// `KillHook()`.
    KillHook,
    /// `Reset()` (= ClearDialogs).
    Reset,
    /// `StatusOpComplete(a)`.
    StatusOpComplete,
    /// `ClearDialogs()`.
    ClearDialogs,
    /// `DoDialog(a)`: the dialog's result.
    DoDialog,
    /// `RunOpWithStatus(a, title b, status c, mode d, timeout e)`.
    RunOpWithStatus,
    /// `ShowStatus(title a, status b, cancel c != 0)`.
    ShowStatus,
    /// `ShowError(title a, text b)`.
    ShowError,
    /// `UpdateStatus(a)`.
    UpdateStatus,
    /// `ShowOkCancel(title a, text b, sound c != 0)`.
    ShowOkCancel,
    /// `ShowYesNo(title a, text b, sound c != 0)`.
    ShowYesNo,
    /// a field: 0 `mStatusCancelled`, 1 `mPopupWindows`, 2 `mStatusVisible`, 3 `mStatusMode`, 4 `mStatusOp`,
    /// 5 the OK/Cancel dialog, 6 the status dialog, 7 the stack's depth.
    Field,
}

/// The host: `(logic, op, a, b, c, d) -> result`; `logic` is the C++ DialogLogic.
pub type EeWonDlgLogicHostFn =
    Option<fn(logic: *mut c_void, op: EeWonDlgLogicOp, a: isize, b: isize, c: isize, d: isize) -> isize>;

/// One entry of the dialog stack (the original's `DialogInfo`).
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    id: u64,
    window: isize,
    component: isize,
    rect: [i32; 4],
    in_modal: bool,
}

use EeWonDlgLogicOp as Op;

/// A dialog DoDialog runs: its stack entry and the root and window it holds over the run.
#[derive(Clone, Copy)]
struct DialogRun {
    id: u64,
    root: isize,
    window: isize,
}

/// DialogLogic's Rust half.
pub struct EeWonDlgLogic {
    logic: usize,
    host: EeWonDlgLogicHostFn,
    stack: Mutex<Vec<Entry>>,
    next_id: AtomicU64,
    popup_windows: AtomicBool,
    status_cancelled: AtomicBool,
    ok_cancel: AtomicIsize,
    status: AtomicIsize,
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
            stack: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            popup_windows: AtomicBool::new(false),
            status_cancelled: AtomicBool::new(false),
            ok_cancel: AtomicIsize::new(0),
            status: AtomicIsize::new(0),
            status_visible: AtomicBool::new(false),
            status_op: AtomicIsize::new(0),
            status_mode: AtomicI32::new(0),
        }
    }

    fn op(&self, op: Op, a: isize, b: isize, c: isize, d: isize) -> isize {
        // the game's texts and dialog calls (lobbytext.rs), then its compound cases (logicsplit.rs) over the host's
        // one-statement ones
        if let Some(r) = crate::lobbytext::dlglogic_op(op, a, b, c, d) {
            return r;
        }
        if let Some(r) = crate::logicshell::dlg_op(self.logic as *mut c_void, op, a, b) {
            return r;
        }
        if let Some(r) = crate::widgets::dlglogic_op(op, a, b) {
            return r;
        }
        if let Some(r) = crate::gameprv::dlglogic_op(op, a, b, c) {
            return r;
        }
        let out = |op, a, b, c, d| {
            crate::widgets::dlglogic_op(op, a, b)
                .or_else(|| crate::gameprv::dlglogic_op(op, a, b, c))
                .unwrap_or_else(|| self.host_op(op, a, b, c, d))
        };
        if let Some(r) = crate::logicsplit::game_dlg_op(op, a, b, c, d, &out) {
            return r;
        }
        self.host_op(op, a, b, c, d)
    }

    fn host_op(&self, op: Op, a: isize, b: isize, c: isize, d: isize) -> isize {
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

    /// `SafeGetComponent` into a member: the found dialog (a reference added by the op) replaces the old one.
    fn find(&self, cell: &AtomicIsize, op: Op, config: isize) {
        let found = self.op1(op, config);
        let old = cell.swap(found, Ordering::Relaxed);
        if old != 0 {
            self.op1(Op::ReleaseComponent, old);
        }
    }

    fn init(&self, config: isize) {
        self.status_visible.store(false, Ordering::Relaxed);
        self.status_mode.store(0, Ordering::Relaxed);
        self.assign(&self.status_op, 0, Op::AddRefOp, Op::ReleaseOp);
        self.find(&self.ok_cancel, Op::FindOkCancel, config);
        self.find(&self.status, Op::FindStatus, config);
        let popups = self.op(Op::WmPopups, 0, 0, 0, 0);
        if popups >= 0 {
            self.popup_windows.store(popups != 0, Ordering::Relaxed);
        }
    }

    fn kill_hook(&self) {
        let op = self.status_op.load(Ordering::Relaxed);
        if op != 0 {
            self.op1(Op::OpKill, op);
            self.assign(&self.status_op, 0, Op::AddRefOp, Op::ReleaseOp);
        }
        self.clear_dialogs();
    }

    fn status_op_complete(&self, op: isize) {
        if op != self.status_op.load(Ordering::Relaxed) {
            return;
        }
        let mode = self.status_mode.load(Ordering::Relaxed);
        let done = mode == 2 || (mode == 1 && self.op1(Op::OpGetStatus, op) as i32 == WS_SUCCESS);
        if done {
            self.op1(Op::EndDialog, self.status.load(Ordering::Relaxed));
        } else {
            let status = self.op1(Op::OpGetStatus, op);
            self.update_status(status as i32);
        }
    }

    fn back(&self) -> Option<Entry> {
        self.stack.lock().unwrap().last().copied()
    }

    fn clear_dialogs(&self) {
        if self.stack.lock().unwrap().is_empty() || self.op(Op::LobbyRoot, 0, 0, 0, 0) == 0 {
            return;
        }
        let mut changed = false;
        let mut i = self.stack.lock().unwrap().len();
        while i > 0 {
            i -= 1;
            let Some(e) = self.stack.lock().unwrap().get(i).copied() else { break };
            if e.in_modal {
                break;
            }
            let parent = self.op1(Op::Parent, e.component);
            if parent != 0 {
                self.op(Op::RemoveChild, parent, e.component, 0, 0);
            }
            if self.popup_windows.load(Ordering::Relaxed) {
                self.op1(Op::WindowClose, e.window);
            }
            changed = true;
        }
        if !changed {
            return;
        }
        // every entry not running is erased (its SmartPtrs destroyed: the component, then the window)
        let gone: Vec<Entry> = {
            let mut stack = self.stack.lock().unwrap();
            let gone = stack.iter().filter(|e| !e.in_modal).copied().collect();
            stack.retain(|e| e.in_modal);
            gone
        };
        for e in gone {
            if e.component != 0 {
                self.op1(Op::ReleaseComponent, e.component);
            }
            if e.window != 0 {
                self.op1(Op::ReleaseWindow, e.window);
            }
        }
    }

    /// `CheckDialog`: whether `dialog` is the top entry, and whether its size changed since it was shown.
    fn check_dialog(&self, dialog: isize) -> (bool, bool) {
        let Some(e) = self.back() else { return (false, true) };
        if e.component != dialog {
            return (false, true);
        }
        let same = self.op1(Op::Width, dialog) as i32 == e.rect[2] && self.op1(Op::Height, dialog) as i32 == e.rect[3];
        (true, !same)
    }

    /// `GetDialogWindow`: the window held (a reference added), or 0.
    fn get_dialog_window(&self, reuse: bool) -> isize {
        if !self.popup_windows.load(Ordering::Relaxed) {
            let w = self.op(Op::RootWindow, 0, 0, 0, 0);
            if w != 0 {
                self.op1(Op::AddRefWindow, w);
            }
            return w;
        }
        if reuse {
            if let Some(e) = self.back() {
                if e.window != 0 {
                    self.op1(Op::AddRefWindow, e.window);
                }
                return e.window;
            }
        }
        let w = self.op(Op::NewWindow, 0, 0, 0, 0);
        let parent = match self.back() {
            Some(e) => e.window,
            None => self.op(Op::RootWindow, 0, 0, 0, 0),
        };
        self.op(Op::SetUpPopup, w, parent, 0, 0);
        w
    }

    fn do_dialog(&self, dialog: isize) -> i32 {
        let Some(run) = self.enter_dialog(dialog) else { return -1 };
        let result = self.op(Op::RunDialog, run.window, dialog, 0, 0) as i32;
        self.leave_dialog(run);
        result
    }

    /// DoDialog without its nested loop: the dialog set up on the stack as DoDialog sets it up and shown modal by
    /// the window manager (`begin_dialog`); this returns at once, and `on_end` runs with the dialog's result once
    /// it has ended and its entry is out of the modal state, as DoDialog returned it. Without a window `on_end` runs
    /// at once with -1 (DoDialog's), without a window manager with 0 (`RunDialog`'s).
    pub(crate) fn begin_dialog(self: &Arc<Self>, dialog: isize, on_end: ee_won_gui::wmobj::DialogEnd) {
        let Some(run) = self.enter_dialog(dialog) else { return on_end(-1) };
        let me = Arc::clone(self);
        let end: ee_won_gui::wmobj::DialogEnd = Box::new(move |result| {
            me.leave_dialog(run);
            on_end(result);
        });
        if let Err(end) = ee_won_gui::gamewin::begin_dialog(run.window, dialog, end) {
            end(0);
        }
    }

    /// DoDialog up to its run: the stack's entry (reused or new) given the window and the dialog, laid out and
    /// marked modal. None (nothing held) without a window or a root.
    fn enter_dialog(&self, dialog: isize) -> Option<DialogRun> {
        let (reuse, size_changed) = self.check_dialog(dialog);
        if !reuse {
            self.clear_dialogs();
        }
        let window = self.get_dialog_window(reuse);
        if window == 0 {
            return None;
        }
        let popup = self.popup_windows.load(Ordering::Relaxed);
        let root = if popup {
            let w = self.op1(Op::Width, dialog);
            let h = self.op1(Op::Height, dialog);
            self.op(Op::SetClientSize, window, w, h, 0);
            self.op1(Op::WindowRoot, window)
        } else {
            self.op(Op::LobbyRoot, 0, 0, 0, 0)
        };
        if root != 0 {
            self.op1(Op::AddRefComponent, root);
        }
        if root == 0 {
            self.op1(Op::ReleaseWindow, window);
            return None;
        }
        if size_changed {
            if popup {
                self.op1(Op::WindowCenter, window);
            } else {
                self.op(Op::CenterLayout, root, dialog, 0, 0);
            }
        }
        if !reuse {
            self.op(Op::AddChild, root, dialog, 0, 0);
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            self.stack.lock().unwrap().push(Entry { id, ..Entry::default() });
        }
        let id = self.back().map(|e| e.id).unwrap_or(0);
        self.set_entry_window(id, window);
        self.set_entry_component(id, dialog);
        let mut rect = [0i32; 4];
        self.op(Op::Bounds, dialog, rect.as_mut_ptr() as isize, 0, 0);
        self.with_entry(id, |e| {
            e.in_modal = true;
            e.rect = rect;
        });
        if popup {
            self.op1(Op::WindowShow, window);
        }
        Some(DialogRun { id, root, window })
    }

    /// DoDialog after its run: the entry no longer modal, the root and the window given back.
    fn leave_dialog(&self, run: DialogRun) {
        self.with_entry(run.id, |e| e.in_modal = false);
        self.op1(Op::ReleaseComponent, run.root);
        self.op1(Op::ReleaseWindow, run.window);
    }

    fn with_entry(&self, id: u64, f: impl FnOnce(&mut Entry)) {
        if let Some(e) = self.stack.lock().unwrap().iter_mut().find(|e| e.id == id) {
            f(e);
        }
    }

    fn entry_field(&self, id: u64, window: bool) -> Option<isize> {
        self.stack.lock().unwrap().iter().find(|e| e.id == id).map(|e| if window { e.window } else { e.component })
    }

    /// `anInfo.mWindow = aWindow.get()`: the SmartPtr assignment on the entry.
    fn set_entry_window(&self, id: u64, window: isize) {
        let Some(old) = self.entry_field(id, true) else { return };
        if old == window {
            return;
        }
        if old != 0 {
            self.op1(Op::ReleaseWindow, old);
        }
        self.with_entry(id, |e| e.window = window);
        if window != 0 {
            self.op1(Op::AddRefWindow, window);
        }
    }

    /// `anInfo.mComponent = inDialog`.
    fn set_entry_component(&self, id: u64, component: isize) {
        let Some(old) = self.entry_field(id, false) else { return };
        if old == component {
            return;
        }
        if old != 0 {
            self.op1(Op::ReleaseComponent, old);
        }
        self.with_entry(id, |e| e.component = component);
        if component != 0 {
            self.op1(Op::AddRefComponent, component);
        }
    }

    fn run_op_with_status(&self, op: isize, title: isize, status: isize, mode: i32, timeout: isize) {
        if self.status_visible.load(Ordering::Relaxed) {
            self.op1(Op::OpForceFinishKilled, op);
            return;
        }
        self.assign(&self.status_op, op, Op::AddRefOp, Op::ReleaseOp);
        self.status_cancelled.store(false, Ordering::Relaxed);
        self.op(Op::RunOp, self.status_op.load(Ordering::Relaxed), timeout, 0, 0);
        self.status_mode.store(mode, Ordering::Relaxed);
        self.show_status(title, status, true);
        // the original read the operation again here (a NULL read after a KillHook in the dialog's loop)
        self.op_with_status_ended();
    }

    /// RunOpWithStatus without its nested loop: the AsyncOp `wait_op` (a WON RefCount object) run behind the status
    /// dialog, which is shown modal (`begin_dialog`); `then` runs once the dialog has ended (the operation done, or
    /// the dialog cancelled: a pending operation then killed), as RunOpWithStatus returned. With the status already up the operation is
    /// finished as killed and `then` runs at once.
    pub(crate) fn begin_op_with_status(
        self: &Arc<Self>,
        wait_op: ee_won_net::rc::WonObj,
        title: isize,
        status: isize,
        mode: i32,
        timeout: isize,
        then: Box<dyn FnOnce() + Send>,
    ) {
        if self.status_visible.load(Ordering::Relaxed) {
            self.op1(Op::OpForceFinishKilled, wait_op.addr() as isize);
            return then();
        }
        self.assign(&self.status_op, wait_op.addr() as isize, Op::AddRefOp, Op::ReleaseOp);
        self.status_cancelled.store(false, Ordering::Relaxed);
        self.op(Op::RunOp, self.status_op.load(Ordering::Relaxed), timeout, 0, 0);
        self.status_mode.store(mode, Ordering::Relaxed);
        let me = Arc::clone(self);
        self.begin_status(
            title,
            status,
            true,
            Box::new(move || {
                me.op_with_status_ended();
                then();
            }),
        );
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

    /// ShowStatus without its nested loop: `then` runs once the status dialog has ended (at once when it is up
    /// already or the lobby is suspended, as ShowStatus returned then).
    pub(crate) fn begin_status(
        self: &Arc<Self>,
        title: isize,
        status: isize,
        cancel: bool,
        then: Box<dyn FnOnce() + Send>,
    ) {
        if self.status_visible.load(Ordering::Relaxed) || self.op(Op::LobbySuspended, 0, 0, 0, 0) != 0 {
            return then();
        }
        self.status_visible.store(true, Ordering::Relaxed);
        let dialog = self.status.load(Ordering::Relaxed);
        self.op(Op::StatusSetText, dialog, title, status, cancel as isize);
        let me = Arc::clone(self);
        self.begin_dialog(
            dialog,
            Box::new(move |_| {
                me.op1(Op::StatusSetStartTick, me.status.load(Ordering::Relaxed));
                me.status_visible.store(false, Ordering::Relaxed);
                then();
            }),
        );
    }

    /// ShowError without its nested loop: `then` runs once the box has ended (at once while a status is up).
    pub(crate) fn begin_error(self: &Arc<Self>, title: isize, text: isize, then: Box<dyn FnOnce() + Send>) {
        if self.status_visible.load(Ordering::Relaxed) {
            return then();
        }
        self.play_error_sound();
        self.begin_status(title, text, false, then);
    }

    /// ShowOkCancel / ShowYesNo without the nested loop: `then` gets the dialog's result once it has ended.
    pub(crate) fn begin_ok_cancel(
        self: &Arc<Self>,
        title: isize,
        text: isize,
        sound: bool,
        yes_no: bool,
        then: ee_won_gui::wmobj::DialogEnd,
    ) {
        self.op(Op::OkCancelSetText, self.ok_cancel.load(Ordering::Relaxed), title, text, yes_no as isize);
        if sound {
            self.play_error_sound();
        }
        self.begin_dialog(self.ok_cancel.load(Ordering::Relaxed), then)
    }

    fn show_status(&self, title: isize, status: isize, cancel: bool) {
        if self.status_visible.load(Ordering::Relaxed) || self.op(Op::LobbySuspended, 0, 0, 0, 0) != 0 {
            return;
        }
        self.status_visible.store(true, Ordering::Relaxed);
        let dialog = self.status.load(Ordering::Relaxed);
        self.op(Op::StatusSetText, dialog, title, status, cancel as isize);
        self.do_dialog(dialog);
        self.op1(Op::StatusSetStartTick, self.status.load(Ordering::Relaxed));
        self.status_visible.store(false, Ordering::Relaxed);
    }

    fn play_error_sound(&self) {
        if self.op(Op::SoundEffects, 0, 0, 0, 0) != 0 {
            self.op(Op::PlayErrorSound, 0, 0, 0, 0);
        }
    }

    fn show_error(&self, title: isize, text: isize) {
        if self.status_visible.load(Ordering::Relaxed) {
            return;
        }
        self.play_error_sound();
        self.show_status(title, text, false);
    }

    fn update_status(&self, status: i32) {
        let dialog = self.status.load(Ordering::Relaxed);
        let mut old = [0i32; 4];
        self.op(Op::Bounds, dialog, old.as_mut_ptr() as isize, 0, 0);
        self.op(Op::StatusSetStatus, dialog, status as isize, 0, 0);
        if status != WS_SUCCESS {
            self.play_error_sound();
        }
        if old[2] == self.op1(Op::Width, dialog) as i32 && old[3] == self.op1(Op::Height, dialog) as i32 {
            return;
        }
        if self.popup_windows.load(Ordering::Relaxed) {
            let window = self.op1(Op::RootWindowOf, dialog);
            if window == 0 {
                return;
            }
            let w = self.op1(Op::Width, dialog);
            let h = self.op1(Op::Height, dialog);
            self.op(Op::SetClientSize, window, w, h, 0);
            self.op1(Op::WindowCenter, window);
        } else {
            let root = self.op(Op::LobbyRoot, 0, 0, 0, 0);
            if root != 0 {
                self.op(Op::CenterLayout, root, dialog, 0, 0);
                let mut rect = [0i32; 4];
                self.op(Op::Bounds, dialog, rect.as_mut_ptr() as isize, 0, 0);
                self.op(Op::InvalidateRect, root, rect.as_ptr() as isize, 0, 0);
            }
        }
    }

    fn show_ok_cancel(&self, title: isize, text: isize, sound: bool, yes_no: bool) -> i32 {
        self.op(Op::OkCancelSetText, self.ok_cancel.load(Ordering::Relaxed), title, text, yes_no as isize);
        if sound {
            self.play_error_sound();
        }
        self.do_dialog(self.ok_cancel.load(Ordering::Relaxed))
    }

    /// One inward call.
    pub fn call(&self, call: EeWonDlgLogicCall, a: isize, b: isize, c: isize, d: isize, e: isize) -> isize {
        use EeWonDlgLogicCall as C;
        match call {
            C::Init => self.init(a),
            C::KillHook => self.kill_hook(),
            C::Reset | C::ClearDialogs => self.clear_dialogs(),
            C::StatusOpComplete => self.status_op_complete(a),
            C::DoDialog => return self.do_dialog(a) as isize,
            C::RunOpWithStatus => self.run_op_with_status(a, b, c, d as i32, e),
            C::ShowStatus => self.show_status(a, b, c != 0),
            C::ShowError => self.show_error(a, b),
            C::UpdateStatus => self.update_status(a as i32),
            C::ShowOkCancel => return self.show_ok_cancel(a, b, c != 0, false) as isize,
            C::ShowYesNo => return self.show_ok_cancel(a, b, c != 0, true) as isize,
            C::Field => {
                return match a {
                    0 => self.status_cancelled.load(Ordering::Relaxed) as isize,
                    1 => self.popup_windows.load(Ordering::Relaxed) as isize,
                    2 => self.status_visible.load(Ordering::Relaxed) as isize,
                    3 => self.status_mode.load(Ordering::Relaxed) as isize,
                    4 => self.status_op.load(Ordering::Relaxed),
                    5 => self.ok_cancel.load(Ordering::Relaxed),
                    6 => self.status.load(Ordering::Relaxed),
                    7 => self.stack.lock().unwrap().len() as isize,
                    _ => 0,
                }
            }
        }
        0
    }

    /// The destructor: the members in reverse order (the status operation, the two dialogs, then the stack's
    /// entries in order, each its component then its window).
    fn release_all(&self) {
        let op = self.status_op.swap(0, Ordering::Relaxed);
        if op != 0 {
            self.op1(Op::ReleaseOp, op);
        }
        for cell in [&self.status, &self.ok_cancel] {
            let c = cell.swap(0, Ordering::Relaxed);
            if c != 0 {
                self.op1(Op::ReleaseComponent, c);
            }
        }
        let entries = std::mem::take(&mut *self.stack.lock().unwrap());
        for e in entries {
            if e.component != 0 {
                self.op1(Op::ReleaseComponent, e.component);
            }
            if e.window != 0 {
                self.op1(Op::ReleaseWindow, e.window);
            }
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
pub(crate) fn ee_won_dlglogic_call(
    obj: *const EeWonDlgLogic,
    call: EeWonDlgLogicCall,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    e: isize,
) -> isize {
    let id = obj as usize;
    let x = {
        let g = dlg_logics();
        id.checked_sub(1).and_then(|i| g.get(i).and_then(|s| s.clone()))
    };
    match x {
        Some(x) => x.call(call, a, b, c, d, e),
        None => 0,
    }
}

#[cfg(test)]
#[path = "dlglogic_tests.rs"]
mod tests;
