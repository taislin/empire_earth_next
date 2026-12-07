//! `UIEvent` whole in Rust (R6 ui round 21): the base of every triggered event. Its member is [`EeUiEventFields`], the
//! C++ class's private base (the inline constructor and `GetIsInitialized` read it in place); `Initialize` and
//! `Uninitialize` (round 7's count, `event.rs`) run over it, calling the virtual `InitializeEvent`/`UninitializeEvent`
//! through the C++ object (the game's events override them); `CreateControlEvents` and `CreateFormEvents` (round 7's
//! loop over the events file) call out to the file and the owners. The virtual `ProcessEvent` stays the subclasses'.
//!
//! Every call out is an [`EeUiOp`] on the host `UIEvent::HostOp` (`UIManager.cpp`): on the record (630, 631) or on the
//! file (the UI database file's ops shared with the background table, 597..600, and the owners' 632, 633).

use core::any::Any;
use core::ffi::{c_int, c_void};
use std::sync::Arc;

use crate::event::{self, DbEvent, EventCountHost, EventsHost};
use crate::obj::{EeUiHostFn, EeUiOp as Op, Host};

/// `UIEvent`'s member (`include/lle/UIEvent.h`), the C++ class's private base.
#[repr(C)]
#[allow(non_snake_case)]
#[derive(Debug)]
pub struct EeUiEventFields {
    /// `Initialize`/`Uninitialize`'s nesting: the event is initialised while it is not 0.
    pub mInitializeCount: u32,
    /// The event's class (LLE/UI round 11: `ProcessEvent` and the destructor are a match on it, [`ee_ui_event_process`]).
    pub mEventKind: EeUiEventKind,
    /// The class's members (its code and arguments, its Rust object, its count: by the kind).
    pub mEventArgs: [usize; 3],
    /// Optional typed shared payload owned by the event (e.g. `SliderChangeRef`, `SeeEventRef`).
    pub payload: Option<Arc<dyn Any + Send + Sync>>,
}

impl EeUiEventFields {
    /// Clones the typed payload `T` stored on this event, if present and matching `T`.
    pub fn payload<T: Any + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.payload.as_ref()?.clone().downcast::<T>().ok()
    }
}

/// A `UIEvent`'s class (LLE/UI round 11: the seven subclasses that only overrode `ProcessEvent` are this kind).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeUiEventKind {
    /// No class (nothing happens).
    Plain = 0,
    /// `UIEMouseWheelScroll`: the control under the mouse scrolled by the wheel.
    WheelScroll = 1,
    /// `UIESliderChange`: args[0] its `EeUiSliderChange`.
    SliderChange = 2,
    /// `EEScreenEvent`: args the code and its two arguments (the game's, ee_game).
    Screen = 3,
    /// `EESEERust`: args[0] its `EeScreensSeeEvent` (the game's).
    ScenarioEditor = 4,
    /// `EEUIEWonNetEvent`: args[0] its `EeWonFrontCall` (the game's).
    WonFront = 5,
    /// `EELobbyGameDoneEvent`: args[0] its count (the game's).
    LobbyGameDone = 6,
    /// `EESimEditorDone`: args[0] the driver's state (the game's).
    SimEditorDone = 7,
}

impl EeUiEventKind {
    /// The C++ class's name (what `typeid(*event).name()` gave without "class " while the kinds were subclasses).
    pub fn class_name(self) -> &'static str {
        match self {
            EeUiEventKind::Plain => "UIEvent",
            EeUiEventKind::WheelScroll => "UIEMouseWheelScroll",
            EeUiEventKind::SliderChange => "UIESliderChange",
            EeUiEventKind::Screen => "EEScreenEvent",
            EeUiEventKind::ScenarioEditor => "EESEERust",
            EeUiEventKind::WonFront => "EEUIEWonNetEvent",
            EeUiEventKind::LobbyGameDone => "EELobbyGameDoneEvent",
            EeUiEventKind::SimEditorDone => "EESimEditorDone",
        }
    }
}

/// The game's event kinds (ee_game registers them at start): `(fields, form, entity, drop)` -> `ProcessEvent`'s
/// result, or with `drop` the class's destructor part.
pub type EventKindFn = fn(*mut EeUiEventFields, *mut c_void, *mut c_void, bool) -> i32;

static EVENT_KINDS: std::sync::OnceLock<EventKindFn> = std::sync::OnceLock::new();

/// Registers the game's event kinds (ee_game's `ee_rust_init`).
pub fn register_event_kinds(f: EventKindFn) {
    let _ = EVENT_KINDS.set(f);
}

/// The record of the C++ event `event` (a `UIEvent*`): its base after `UReferenceCounter`'s vtable and count
/// (lle/UIEvent.h's static_assert).
pub fn fields_of(event: *mut c_void) -> *mut EeUiEventFields {
    (event as *mut u8).wrapping_add(16).cast()
}

/// A Rust-allocated `UIEvent`: `UReferenceCounter` head (16 bytes: kind word + refcount + padding), then
/// `EeUiEventFields` at offset 16 (matching `class UIEvent : public UReferenceCounter, public EeUiEventFields`).
#[repr(C)]
struct RustEvent {
    kind: usize,
    count: u32,
    fields: EeUiEventFields,
}

unsafe extern "C" fn drop_rust_event(object: *mut c_void) {
    // SAFETY: allocated by `event_new`, freed once on the last Dereference
    unsafe {
        let mut boxed = Box::from_raw(object as *mut RustEvent);
        ee_ui_event_drop(&mut boxed.fields);
    }
}

/// Allocates a `UIEvent` in Rust (`new UIEvent(kind, a, b, c)`). Freed via `UReferenceCounter::Dereference`.
pub fn event_new(kind: EeUiEventKind, a: usize, b: usize, c: usize) -> *mut c_void {
    event_new_payload(kind, a, b, c, None)
}

/// Allocates a `UIEvent` in Rust with an optional typed shared payload.
pub fn event_new_payload(
    kind: EeUiEventKind,
    a: usize,
    b: usize,
    c: usize,
    payload: Option<Arc<dyn Any + Send + Sync>>,
) -> *mut c_void {
    const _: () = assert!(core::mem::offset_of!(RustEvent, fields) == 16);
    // SAFETY: `drop_rust_event` deletes a `RustEvent`
    let ref_kind = unsafe {
        ee_base::util::refcount::ee_ref_kind(ee_base::util::refcount::EeRefKind::UiEventRust, drop_rust_event)
    };
    Box::into_raw(Box::new(RustEvent {
        kind: ref_kind,
        count: 1,
        fields: EeUiEventFields { mInitializeCount: 0, mEventKind: kind, mEventArgs: [a, b, c], payload },
    })) as *mut c_void
}

/// `UIEvent::ProcessEvent(form, entity)` by the event's kind (once its subclasses' virtual).
///
/// # Safety
/// `rec` a live event's record; `form` and `entity` the event's form and control (or NULL).
pub unsafe fn ee_ui_event_process(rec: *mut EeUiEventFields, form: *mut c_void, entity: *mut c_void) -> i32 {
    // SAFETY: the contract
    let kind = unsafe { (*rec).mEventKind };
    match kind {
        EeUiEventKind::Plain => 0,
        #[cfg(not(test))]
        EeUiEventKind::WheelScroll => {
            crate::direct::form_call(form as crate::direct::Cpp, crate::formobj::EeUiFormCall::WheelScroll, 0, 0) as i32
        }
        EeUiEventKind::SliderChange => {
            // SAFETY: the contract
            unsafe { (*rec).payload::<crate::slider_change::EeUiSliderChange>() }.map_or(0, |sc| sc.process(entity))
        }
        _ => EVENT_KINDS.get().map_or(0, |f| f(rec, form, entity, false)),
    }
}

/// `UIEvent`'s destructor part by the kind (the subclasses' members freed).
pub(crate) fn ee_ui_event_drop(rec: &mut EeUiEventFields) {
    if rec.mEventKind == EeUiEventKind::ScenarioEditor {
        if let Some(f) = EVENT_KINDS.get() {
            f(rec, core::ptr::null_mut(), core::ptr::null_mut(), true);
        }
    }
}

/// UIEvent's inward calls on an event.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeUiEventCall {
    /// `Initialize()`: one more user, `InitializeEvent` on the first -> its result.
    Initialize = 1,
    /// `Uninitialize()`: one user less, `UninitializeEvent` when the last leaves -> its result.
    Uninitialize = 2,
}

struct Count {
    rec: *mut EeUiEventFields,
    host: Host,
}

impl EventCountHost for Count {
    fn count(&self) -> u32 {
        // SAFETY: a live record (ee_ui_event_call's contract), read afresh
        unsafe { (*self.rec).mInitializeCount }
    }
    fn set_count(&mut self, count: u32) {
        // SAFETY: as count
        unsafe { (*self.rec).mInitializeCount = count }
    }
    fn initialize_event(&mut self) -> i32 {
        self.host.op(Op::EvInitialize, 0, 0, 0, 0) as i32
    }
    fn uninitialize_event(&mut self) -> i32 {
        self.host.op(Op::EvUninitialize, 0, 0, 0, 0) as i32
    }
}

/// An events file and its owners: `kind` 0 the control tables (`CreateControlEvents`), 1 the manager's forms
/// (`CreateFormEvents`).
struct Events {
    host: Host,
    kind: c_int,
    manager: *mut c_void,
}

impl EventsHost for Events {
    fn open(&mut self) {
        self.host.op(Op::BgtFileOpen, 0, 0, 0, 0);
    }
    fn read_count(&mut self, count: &mut u32) -> i32 {
        let mut f = [0.0f32; 4];
        let r = self.host.op_f(Op::BgtFileCount, 0, 0, 0, 0, &mut f);
        *count = f[0].to_bits();
        r as i32
    }
    fn read_record(&mut self, record: &mut DbEvent) -> i32 {
        let p = (record as *mut DbEvent) as isize;
        self.host.op(Op::BgtFileRead, 0, p, core::mem::size_of::<DbEvent>() as isize, 0) as i32
    }
    fn owner(&mut self, owner: u32) -> *mut c_void {
        self.host.op(Op::EvOwner, self.kind as isize, owner as isize, self.manager as isize, 0) as *mut c_void
    }
    fn add(&mut self, owner: *mut c_void, event_id: u32, event_type: u32) {
        self.host.op(Op::EvAdd, self.kind as isize, owner as isize, event_id as isize, event_type as isize);
    }
    fn close(&mut self) {
        self.host.op(Op::BgtFileClose, 0, 0, 0, 0);
    }
}

/// One of UIEvent's methods on an event's record ([`EeUiEventCall`]); the host's object is the record.
///
/// # Safety
/// `rec` is a live record (a C++ event's base) for the call; the host's object is live.
pub(crate) unsafe fn ee_ui_event_call(rec: *mut EeUiEventFields, host: EeUiHostFn, call: EeUiEventCall) -> i32 {
    let mut c = Count { rec, host: Host::new(rec.cast(), host) };
    match call {
        EeUiEventCall::Initialize => event::initialize(&mut c),
        EeUiEventCall::Uninitialize => event::uninitialize(&mut c),
    }
}

/// `UIEvent::CreateControlEvents` (`kind` 0, no manager) and `CreateFormEvents` (`kind` 1): the host's object is the
/// file.
///
/// # Safety
/// `file` is the C++ caller's live file; the host answers the file's and owners' ops.
pub(crate) unsafe fn ee_ui_event_create(file: *mut c_void, host: EeUiHostFn, kind: c_int, manager: *mut c_void) -> i32 {
    event::create_events(&mut Events { host: Host::new(file, host), kind, manager })
}

#[cfg(test)]
#[path = "eventobj_tests.rs"]
mod tests;
