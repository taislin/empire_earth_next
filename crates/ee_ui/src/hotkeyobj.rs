//! `UIHotKey` whole in Rust: [`EeUiHotKey`] holds the hot key's state behind a mutex and is registered in
//! [`crate::direct`] as [`HotKeyRef`] (`Arc<EeUiHotKey>`). Every method runs here: construction, copy, event
//! setters, `SetModifier`, `SetKey`, `CalculateKeyCount`, `FireEvents` and release; the shared table (`sHotKey`) is
//! a Rust list `CreateHotKeys` fills and `DeleteHotKeys` empties. The logic is in `hotkey.rs` (pinned by goldens);
//! this object is its host.
//!
//! Every call out is an [`EeUiOp`] (570..581) on the object's host: the keys' questions, the keyboard's entities,
//! the events' calls and the hot keys' creation/deletion. No mutex guard is held across any host call.

use core::ffi::c_void;
use std::sync::{Arc, Mutex};

#[cfg(not(test))]
use crate::hotkey::CreateHost;
use crate::hotkey::{self, EventCall, EventSlotHost, FireHost, HotKeyEvent, KeysHost, KEY_SLOT};
#[cfg(not(test))]
use crate::lle_cpp::Cpp as _;
use crate::obj::{EeUiHostFn, EeUiOp as Op, Host};

#[derive(Debug, Default)]
struct HotKeyState {
    host: EeUiHostFn,
    key: usize,
    modifiers: [usize; 3],
    double_pressed: usize,
    just_pressed: usize,
    just_unpressed: usize,
    pressed: usize,
    form: usize,
    modifier_state: u32,
    key_count: u32,
    enabled: bool,
    always_fire: bool,
}

/// A `UIHotKey` object owned by [`HotKeyRef`].
#[derive(Debug)]
pub struct EeUiHotKey {
    st: Mutex<HotKeyState>,
}

/// Shared handle to an [`EeUiHotKey`].
pub type HotKeyRef = Arc<EeUiHotKey>;

/// The inward calls (legacy op dispatcher, being migrated to typed methods on [`EeUiHotKey`]).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeUiHotKeyCall {
    /// The default constructor's state.
    Init = 1,
    /// The copy constructor `UIHotKey(form b, *(record a))`.
    Copy = 2,
    /// The destructor: the four events released.
    Release = 3,
    /// `Set*Event(b)`: a 0 double-pressed, 1 just-pressed, 2 pressed, 3 just-unpressed (`HotKeyEvent`).
    SetEvent = 4,
    /// `SetModifier(a, slot b)`.
    SetModifier = 5,
    /// `SetKey(a)`.
    SetKey = 6,
    /// `CalculateKeyCount()`.
    CountKeys = 7,
    /// `FireEvents()`.
    FireEvents = 8,
}

impl EeUiHotKey {
    fn lock(&self) -> std::sync::MutexGuard<'_, HotKeyState> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Creates a new detached `EeUiHotKey` (not registered in `direct`).
    pub fn new_detached(host: EeUiHostFn) -> HotKeyRef {
        let hk = Arc::new(Self { st: Mutex::new(HotKeyState { host, enabled: true, ..HotKeyState::default() }) });
        hk.count_keys();
        hk
    }

    /// Creates a new `EeUiHotKey` and registers it in [`crate::direct`], returning its handle pointer.
    pub fn create(host: EeUiHostFn) -> *mut c_void {
        let hk = Self::new_detached(host);
        let cpp = Arc::as_ptr(&hk) as *mut c_void;
        crate::direct::put_ref(crate::direct::Kind::HotKey, cpp, hk);
        cpp
    }

    /// Copies `other` into a new detached `EeUiHotKey` bound to `form`.
    pub fn copy_detached(host: EeUiHostFn, other: &EeUiHotKey, form: *mut c_void) -> HotKeyRef {
        let (key, modifiers) = {
            let o = other.lock();
            (o.key, o.modifiers)
        };
        let hk = Arc::new(Self { st: Mutex::new(HotKeyState { host, key, modifiers, ..HotKeyState::default() }) });
        for e in
            [HotKeyEvent::DoublePressed, HotKeyEvent::JustPressed, HotKeyEvent::JustUnpressed, HotKeyEvent::Pressed]
        {
            hk.set_event(e, other.event(e));
        }
        let (count, enabled, state, always) = {
            let o = other.lock();
            (o.key_count, o.enabled, o.modifier_state, o.always_fire)
        };
        {
            let mut r = hk.lock();
            r.form = form as usize;
            r.key_count = count;
            r.enabled = enabled;
            r.modifier_state = state;
            r.always_fire = always;
        }
        hk
    }

    /// Copies `other` into a new `EeUiHotKey` registered in [`crate::direct`], returning its handle pointer.
    pub fn create_copy(host: EeUiHostFn, other: &EeUiHotKey, form: *mut c_void) -> *mut c_void {
        let hk = Self::copy_detached(host, other, form);
        let cpp = Arc::as_ptr(&hk) as *mut c_void;
        crate::direct::put_ref(crate::direct::Kind::HotKey, cpp, hk);
        cpp
    }

    /// Releases events and removes `cpp` from [`crate::direct`].
    pub fn destroy(cpp: *mut c_void) {
        if let Some(hk) = crate::direct::hotkey(cpp) {
            crate::direct::forget_cpp(crate::direct::Kind::HotKey, cpp);
            hk.release();
        }
    }

    fn as_cpp(&self) -> *mut c_void {
        (self as *const Self) as *mut c_void
    }

    fn host(&self) -> Host {
        let h = self.lock().host;
        Host::new(self.as_cpp(), h)
    }

    fn op(&self, op: Op, a: isize, b: isize) -> isize {
        self.host().op(op, a, b, 0, 0)
    }

    fn event(&self, e: HotKeyEvent) -> *mut c_void {
        let r = self.lock();
        let v = match e {
            HotKeyEvent::DoublePressed => r.double_pressed,
            HotKeyEvent::JustPressed => r.just_pressed,
            HotKeyEvent::Pressed => r.pressed,
            HotKeyEvent::JustUnpressed => r.just_unpressed,
        };
        v as *mut c_void
    }

    /// Sets one of the four event slots, updating event refcounts.
    pub fn set_event(&self, e: HotKeyEvent, event: *mut c_void) {
        hotkey::set_event(&mut Slot(self, e), event);
    }

    /// Recomputes `mKeyCount` from the active key and modifier slots.
    pub fn count_keys(&self) {
        let n = {
            let r = self.lock();
            hotkey::key_count(r.key != 0, [r.modifiers[0] != 0, r.modifiers[1] != 0, r.modifiers[2] != 0])
        };
        self.lock().key_count = n;
    }

    /// Releases all four event slots.
    pub fn release(&self) {
        for e in
            [HotKeyEvent::DoublePressed, HotKeyEvent::JustPressed, HotKeyEvent::JustUnpressed, HotKeyEvent::Pressed]
        {
            self.set_event(e, core::ptr::null_mut());
        }
    }

    /// `SetModifier(key_code, slot)`.
    pub fn set_modifier(&self, key_code: u32, slot: usize) {
        hotkey::set_modifier(&mut SingleKey(self), self.as_cpp(), key_code, slot);
    }

    /// `SetKey(key_code)`.
    pub fn set_key(&self, key_code: u32) {
        SingleKey(self).get_entity(self.as_cpp(), key_code, KEY_SLOT);
        self.count_keys();
    }

    /// `FireEvents()`.
    pub fn fire_events(&self) -> bool {
        hotkey::fire_events(&mut Fire(self))
    }

    pub fn key(&self) -> *mut c_void {
        self.lock().key as *mut c_void
    }

    pub fn modifiers(&self) -> [*mut c_void; 3] {
        let m = self.lock().modifiers;
        [m[0] as *mut c_void, m[1] as *mut c_void, m[2] as *mut c_void]
    }

    pub fn modifier(&self, slot: usize) -> *mut c_void {
        self.lock().modifiers[slot] as *mut c_void
    }

    pub fn form(&self) -> *mut c_void {
        self.lock().form as *mut c_void
    }

    pub fn set_form(&self, form: *mut c_void) {
        self.lock().form = form as usize;
    }

    pub fn enabled(&self) -> bool {
        self.lock().enabled
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.lock().enabled = enabled;
    }

    pub fn always_fire(&self) -> bool {
        self.lock().always_fire
    }

    pub fn set_always_fire(&self, always: bool) {
        self.lock().always_fire = always;
    }

    pub fn key_count(&self) -> u32 {
        self.lock().key_count
    }

    /// Snapshot of all fields for the golden digest test.
    #[cfg(test)]
    pub(crate) fn snapshot(&self) -> (usize, [usize; 3], [usize; 4], usize, u32, u32, bool, bool) {
        let r = self.lock();
        (
            r.key,
            r.modifiers,
            [r.double_pressed, r.just_pressed, r.just_unpressed, r.pressed],
            r.form,
            r.modifier_state,
            r.key_count,
            r.enabled,
            r.always_fire,
        )
    }

    /// One method ([`EeUiHotKeyCall`]).
    pub fn call(&self, call: EeUiHotKeyCall, a: isize, b: isize) -> isize {
        use EeUiHotKeyCall as C;
        match call {
            C::Init | C::Copy => unreachable!("use EeUiHotKey::create / create_copy"),
            C::Release => self.release(),
            C::SetEvent => {
                let e = match a {
                    0 => HotKeyEvent::DoublePressed,
                    1 => HotKeyEvent::JustPressed,
                    2 => HotKeyEvent::Pressed,
                    _ => HotKeyEvent::JustUnpressed,
                };
                self.set_event(e, b as *mut c_void);
            }
            C::SetModifier => self.set_modifier(a as u32, b as usize),
            C::SetKey => self.set_key(a as u32),
            C::CountKeys => self.count_keys(),
            C::FireEvents => return self.fire_events() as isize,
        }
        0
    }
}

/// One event member.
struct Slot<'a>(&'a EeUiHotKey, HotKeyEvent);

impl EventSlotHost for Slot<'_> {
    fn get(&self) -> hotkey::Event {
        self.0.event(self.1)
    }
    fn set(&mut self, e: hotkey::Event) {
        let which = self.1;
        let mut r = self.0.lock();
        match which {
            HotKeyEvent::DoublePressed => r.double_pressed = e as usize,
            HotKeyEvent::JustPressed => r.just_pressed = e as usize,
            HotKeyEvent::Pressed => r.pressed = e as usize,
            HotKeyEvent::JustUnpressed => r.just_unpressed = e as usize,
        }
    }
    fn call(&mut self, e: hotkey::Event, c: EventCall) {
        self.0.op(Op::HkEventCall, e as isize, c as isize);
    }
}

/// `FireEvents`' view.
struct Fire<'a>(&'a EeUiHotKey);

impl FireHost for Fire<'_> {
    fn enabled(&self) -> bool {
        self.0.enabled()
    }
    fn modifier_value(&mut self, i: usize) -> Option<i32> {
        let m = self.0.modifier(i);
        (!m.is_null()).then(|| self.0.op(Op::HkValue, m as isize, 0) as i32)
    }
    fn keyboard_state(&mut self) -> u32 {
        self.0.op(Op::HkKeyboardState, 0, 0) as u32
    }
    fn own_state(&self) -> u32 {
        self.0.lock().modifier_state
    }
    fn key_state(&mut self) -> u32 {
        let index = self.0.op(Op::HkKeyIndex, self.0.key() as isize, 0);
        self.0.op(Op::HkModifierState, index, 0) as u32
    }
    fn has_event(&self, e: HotKeyEvent) -> bool {
        !self.0.event(e).is_null()
    }
    fn key_test(&mut self, e: HotKeyEvent) -> bool {
        let key = self.0.key() as isize;
        match e {
            HotKeyEvent::DoublePressed => self.0.op(Op::HkDoublePressed, key, 0) != 0,
            HotKeyEvent::JustPressed => self.0.op(Op::HkJustPressed, key, 0) != 0,
            HotKeyEvent::Pressed => self.0.op(Op::HkValue, key, 0) > 0,
            HotKeyEvent::JustUnpressed => self.0.op(Op::HkJustUnpressed, key, 0) != 0,
        }
    }
    fn process(&mut self, e: HotKeyEvent) {
        self.0.op(Op::HkProcess, self.0.event(e) as isize, 0);
    }
}

/// `KeysHost` for a single hot key (`SetModifier`, `SetKey`).
struct SingleKey<'a>(&'a EeUiHotKey);

impl KeysHost for SingleKey<'_> {
    fn get_entity(&mut self, _key: hotkey::HotKey, code: u32, member: usize) -> i32 {
        let host = self.0.host();
        let entity = host.op(Op::HkEntity, code as isize, 0, 0, 0) as usize;
        {
            let mut r = self.0.lock();
            match member {
                KEY_SLOT => r.key = entity,
                m => r.modifiers[m] = entity,
            }
        }
        host.op(Op::HkEntityResult, code as isize, 0, 0, 0) as i32
    }
    fn modifier_state(&mut self, code: u32) -> u32 {
        self.0.op(Op::HkModifierState, code as isize, 0) as u32
    }
    fn state(&self, _key: hotkey::HotKey) -> u32 {
        self.0.lock().modifier_state
    }
    fn set_state(&mut self, _key: hotkey::HotKey, state: u32) {
        self.0.lock().modifier_state = state;
    }
    fn clear_modifier(&mut self, _key: hotkey::HotKey, slot: usize) {
        self.0.lock().modifiers[slot] = 0;
    }
    fn count_keys(&mut self, _key: hotkey::HotKey) {
        self.0.count_keys();
    }
}

/// The shared table (`UIHotKey::sHotKey`): the handle pointers of the hot keys `CreateHotKeys` made (0 for unused).
static HOT_KEYS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn table() -> std::sync::MutexGuard<'static, Vec<usize>> {
    HOT_KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `CreateHotKeys`' file (`FSFileSpec&`) and the table.
#[cfg(not(test))]
struct Create {
    host: Host,
    file: *mut c_void,
}

#[cfg(not(test))]
impl KeysHost for Create {
    fn get_entity(&mut self, key: hotkey::HotKey, code: u32, member: usize) -> i32 {
        let entity = self.host.op(Op::HkEntity, code as isize, 0, 0, 0) as usize;
        if let Some(hk) = crate::direct::hotkey(key) {
            let mut r = hk.lock();
            match member {
                KEY_SLOT => r.key = entity,
                m => r.modifiers[m] = entity,
            }
        }
        self.host.op(Op::HkEntityResult, code as isize, 0, 0, 0) as i32
    }
    fn modifier_state(&mut self, code: u32) -> u32 {
        self.host.op(Op::HkModifierState, code as isize, 0, 0, 0) as u32
    }
    fn state(&self, key: hotkey::HotKey) -> u32 {
        crate::direct::hotkey(key).map_or(0, |hk| hk.lock().modifier_state)
    }
    fn set_state(&mut self, key: hotkey::HotKey, state: u32) {
        if let Some(hk) = crate::direct::hotkey(key) {
            hk.lock().modifier_state = state;
        }
    }
    fn clear_modifier(&mut self, key: hotkey::HotKey, slot: usize) {
        if let Some(hk) = crate::direct::hotkey(key) {
            hk.lock().modifiers[slot] = 0;
        }
    }
    fn count_keys(&mut self, key: hotkey::HotKey) {
        if let Some(hk) = crate::direct::hotkey(key) {
            hk.count_keys();
        }
    }
}

#[cfg(not(test))]
impl CreateHost for Create {
    fn open(&mut self) {
        crate::lle_cpp::Ffi.file_open(self.file as usize)
    }
    fn read_count(&mut self, count: &mut u32) -> i32 {
        crate::lle_cpp::Ffi.file_read_count(self.file as usize, crate::lle_cpp::EeUiShimULongOut::of(count))
    }
    fn read_record(&mut self, record: &mut hotkey::DbHotKey) -> i32 {
        let p = (record as *mut hotkey::DbHotKey).cast::<u8>();
        let n = core::mem::size_of::<hotkey::DbHotKey>() as u32;
        crate::lle_cpp::Ffi.file_read(self.file as usize, crate::lle_cpp::EeUiShimU8Out(p), n)
    }
    fn create(&mut self) -> hotkey::HotKey {
        self.host.op(Op::HkNew, 0, 0, 0, 0) as hotkey::HotKey
    }
    fn push(&mut self, key: hotkey::HotKey) {
        table().push(key as usize);
    }
    fn close(&mut self) {
        crate::lle_cpp::Ffi.file_close(self.file as usize)
    }
}

/// `UIHotKey::CreateHotKeys(*file)`: the table filled from the file (`host` answers `HkNew` and the keyboard's
/// questions for the new hot keys).
#[cfg(not(test))]
pub fn ee_ui_hotkey_create_all(file: *mut c_void, host: EeUiHostFn) -> i32 {
    let host = Host::new(core::ptr::null_mut(), host);
    hotkey::create(&mut Create { host, file })
}

/// `UIHotKey::DeleteHotKeys()`: each hot key of the table deleted (`HkDelete`), in order; the table emptied.
pub fn ee_ui_hotkey_delete_all(host: EeUiHostFn) {
    let all = core::mem::take(&mut *table());
    let h = Host::new(core::ptr::null_mut(), host);
    for k in all {
        if k != 0 {
            h.op(Op::HkDelete, k as isize, 0, 0, 0);
        }
    }
}

/// `UIHotKey::GetHotKeyCount()`.
pub fn ee_ui_hotkey_count() -> u32 {
    table().len() as u32
}

/// `UIHotKey::GetHotKey(i)`: its handle pointer (NULL for an unused entry).
pub fn ee_ui_hotkey_at(i: u32) -> *mut c_void {
    table()[i as usize] as *mut c_void
}

#[cfg(test)]
#[path = "hotkeyobj_tests.rs"]
mod tests;
