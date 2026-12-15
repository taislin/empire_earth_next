//! Live keyboard shortcuts, their event slots and the database table. Each handle names an Arc owned by
//! the game registry until destruction. Lookups clone the Arc before invoking any event or keyboard code.
//! Database keys and form-local copies use the system keyboard and delegate events to the form host.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use super::shortcut_table::{self as hotkey, CreateHost, EventCall, EventSlotHost, KeysHost, KEY_SLOT};
use ee_base::input::{
    bindings::EntityHandle,
    devices, ffi,
    hotkey::{self as keys, FireHost, HotKey, HotKeyEvent, ScanCode},
    system,
};

/// The keyboard reads use the system keyboard. A form only supplies its event lifetime and delivery.
pub trait HotKeyHost: std::fmt::Debug + Sync {
    fn event_call(&self, key: HotKey, event: hotkey::Event, call: EventCall);
    fn process(&self, key: HotKey, event: hotkey::Event);
    fn binding(&self, scan: ScanCode) -> (usize, i32) {
        ffi::binding(scan)
    }
    fn modifier_state(&self, scan: ScanCode) -> u32 {
        devices::modifier_state(scan.0)
    }
    fn keyboard_state(&self) -> u32 {
        ffi::ee_input_keyboard_modifiers(system::system_keyboard())
    }
    fn key_index(&self, handle: usize) -> ScanCode {
        ffi::key_index(handle)
    }
    fn value(&self, handle: usize) -> i32 {
        EntityHandle(handle).value()
    }
    fn key_test(&self, handle: usize, event: HotKeyEvent) -> bool {
        EntityHandle(handle).test(event)
    }
}

static LIVE: Mutex<BTreeMap<HotKey, HotKeyRef>> = Mutex::new(BTreeMap::new());

fn register(key: HotKeyRef) -> HotKey {
    let handle = key.handle();
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).insert(handle, key);
    handle
}

pub fn hotkey(handle: HotKey) -> Option<HotKeyRef> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).get(&handle).cloned()
}

/// The display name for a live binding, or no bytes when the shortcut has no named key.
pub fn display_name(handle: HotKey) -> Vec<u8> {
    let Some(key) = hotkey(handle) else { return Vec::new() };
    let (modifiers, key) = {
        let state = key.lock();
        (state.modifiers, state.key)
    };
    ffi::shortcut_name(modifiers, key)
}

#[derive(Debug, Default)]
struct HotKeyState {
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
    host: &'static dyn HotKeyHost,
    st: Mutex<HotKeyState>,
}

/// Shared handle to an [`EeUiHotKey`].
pub type HotKeyRef = Arc<EeUiHotKey>;

impl EeUiHotKey {
    fn lock(&self) -> std::sync::MutexGuard<'_, HotKeyState> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Creates a new detached `EeUiHotKey` (unregistered).
    pub fn new_detached(host: &'static dyn HotKeyHost) -> HotKeyRef {
        let hk = Arc::new(Self { host, st: Mutex::new(HotKeyState { enabled: true, ..HotKeyState::default() }) });
        hk.count_keys();
        hk
    }

    /// Creates a new `EeUiHotKey` and registers it in the game registry, returning its handle.
    pub fn create(host: &'static dyn HotKeyHost) -> HotKey {
        let hk = Self::new_detached(host);
        register(hk)
    }

    /// Bind a temporary shortcut before publishing its handle to the form.
    pub fn create_bound(host: &'static dyn HotKeyHost, form: usize, scan: ScanCode) -> HotKey {
        let key = Self::new_detached(host);
        key.set_form(form);
        key.set_key(scan.0);
        register(key)
    }

    /// Copies `other` into a new detached `EeUiHotKey` bound to `form`.
    pub fn copy_detached(host: &'static dyn HotKeyHost, other: &EeUiHotKey, form: usize) -> HotKeyRef {
        let (key, modifiers) = {
            let o = other.lock();
            (o.key, o.modifiers)
        };
        let hk = Arc::new(Self { host, st: Mutex::new(HotKeyState { key, modifiers, ..HotKeyState::default() }) });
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
            r.form = form;
            r.key_count = count;
            r.enabled = enabled;
            r.modifier_state = state;
            r.always_fire = always;
        }
        hk
    }

    /// Copies `other` into a new `EeUiHotKey` registered in the game registry, returning its handle.
    pub fn create_copy(host: &'static dyn HotKeyHost, other: &EeUiHotKey, form: usize) -> HotKey {
        let hk = Self::copy_detached(host, other, form);
        register(hk)
    }

    /// Removes the handle before releasing events that can re-enter the game registry.
    pub fn destroy(handle: HotKey) {
        let removed = LIVE.lock().unwrap_or_else(|e| e.into_inner()).remove(&handle);
        if let Some(hk) = removed {
            hk.release();
        }
    }

    fn handle(&self) -> HotKey {
        HotKey(core::ptr::from_ref(self).addr())
    }

    fn event(&self, e: HotKeyEvent) -> usize {
        let r = self.lock();
        match e {
            HotKeyEvent::DoublePressed => r.double_pressed,
            HotKeyEvent::JustPressed => r.just_pressed,
            HotKeyEvent::Pressed => r.pressed,
            HotKeyEvent::JustUnpressed => r.just_unpressed,
        }
    }

    /// Sets one of the four event slots, updating event refcounts.
    pub fn set_event(&self, e: HotKeyEvent, event: usize) {
        hotkey::set_event(&mut Slot(self, e), event);
    }

    /// Recomputes `mKeyCount` from the active key and modifier slots.
    pub fn count_keys(&self) {
        let n = {
            let r = self.lock();
            keys::key_count(r.key != 0, [r.modifiers[0] != 0, r.modifiers[1] != 0, r.modifiers[2] != 0])
        };
        self.lock().key_count = n;
    }

    /// Releases all four event slots.
    pub fn release(&self) {
        for e in
            [HotKeyEvent::DoublePressed, HotKeyEvent::JustPressed, HotKeyEvent::JustUnpressed, HotKeyEvent::Pressed]
        {
            self.set_event(e, 0);
        }
    }

    /// `SetModifier(key_code, slot)`.
    pub fn set_modifier(&self, key_code: u32, slot: usize) {
        hotkey::set_modifier(&mut SingleKey(self), self.handle(), ScanCode(key_code), slot);
    }

    /// `SetKey(key_code)`.
    pub fn set_key(&self, key_code: u32) {
        SingleKey(self).get_entity(self.handle(), ScanCode(key_code), KEY_SLOT);
        self.count_keys();
    }

    /// `FireEvents()`.
    pub fn fire_events(&self) -> bool {
        keys::fire_events(&mut Fire(self))
    }

    pub fn key(&self) -> usize {
        self.lock().key
    }

    pub fn modifier(&self, slot: usize) -> usize {
        self.lock().modifiers[slot]
    }

    pub fn form(&self) -> usize {
        self.lock().form
    }

    pub fn set_form(&self, form: usize) {
        self.lock().form = form;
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
            HotKeyEvent::DoublePressed => r.double_pressed = e,
            HotKeyEvent::JustPressed => r.just_pressed = e,
            HotKeyEvent::Pressed => r.pressed = e,
            HotKeyEvent::JustUnpressed => r.just_unpressed = e,
        }
    }
    fn call(&mut self, e: hotkey::Event, c: EventCall) {
        self.0.host.event_call(self.0.handle(), e, c);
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
        (m != 0).then(|| self.0.host.value(m))
    }
    fn keyboard_state(&mut self) -> u32 {
        self.0.host.keyboard_state()
    }
    fn own_state(&self) -> u32 {
        self.0.lock().modifier_state
    }
    fn key_state(&mut self) -> u32 {
        self.0.host.modifier_state(self.0.host.key_index(self.0.key()))
    }
    fn has_event(&self, e: HotKeyEvent) -> bool {
        self.0.event(e) != 0
    }
    fn key_test(&mut self, e: HotKeyEvent) -> bool {
        self.0.host.key_test(self.0.key(), e)
    }
    fn process(&mut self, e: HotKeyEvent) {
        self.0.host.process(self.0.handle(), self.0.event(e));
    }
}

/// `KeysHost` for a single hot key (`SetModifier`, `SetKey`).
struct SingleKey<'a>(&'a EeUiHotKey);

impl KeysHost for SingleKey<'_> {
    fn get_entity(&mut self, _key: HotKey, scan: ScanCode, member: usize) -> i32 {
        let (entity, result) = self.0.host.binding(scan);
        {
            let mut r = self.0.lock();
            match member {
                KEY_SLOT => r.key = entity,
                m => r.modifiers[m] = entity,
            }
        }
        result
    }
    fn modifier_state(&mut self, scan: ScanCode) -> u32 {
        self.0.host.modifier_state(scan)
    }
    fn state(&self, _key: HotKey) -> u32 {
        self.0.lock().modifier_state
    }
    fn set_state(&mut self, _key: HotKey, state: u32) {
        self.0.lock().modifier_state = state;
    }
    fn clear_modifier(&mut self, _key: HotKey, slot: usize) {
        self.0.lock().modifiers[slot] = 0;
    }
    fn count_keys(&mut self, _key: HotKey) {
        self.0.count_keys();
    }
}

/// The shared table (`UIHotKey::sHotKey`): the handles of the hot keys `CreateHotKeys` made (0 for unused).
static HOT_KEYS: Mutex<Vec<HotKey>> = Mutex::new(Vec::new());

fn table() -> std::sync::MutexGuard<'static, Vec<HotKey>> {
    HOT_KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Database reads supplied by the caller. The game owns the record layout and table lifetime.
pub trait HotKeyFile {
    fn open(&mut self);
    fn read_count(&mut self, count: &mut u32) -> i32;
    fn read_record(&mut self, record: &mut hotkey::HotKeyRecord) -> i32;
    fn close(&mut self);
}

impl HotKeyFile for ee_base::fs::CppFile {
    fn open(&mut self) {
        const READ: u32 = 1;
        self.open(READ);
    }
    fn read_count(&mut self, count: &mut u32) -> i32 {
        ee_base::fs::FsFile::read_u32(self, count)
    }
    fn read_record(&mut self, record: &mut hotkey::HotKeyRecord) -> i32 {
        ee_base::fs::FsFile::read_bytes(self, record).0
    }
    fn close(&mut self) {
        self.close();
    }
}

struct Create<'a> {
    host: &'static dyn HotKeyHost,
    file: &'a mut dyn HotKeyFile,
}

impl KeysHost for Create<'_> {
    fn get_entity(&mut self, key: HotKey, scan: ScanCode, member: usize) -> i32 {
        let (entity, result) = self.host.binding(scan);
        if let Some(hk) = hotkey(key) {
            let mut r = hk.lock();
            match member {
                KEY_SLOT => r.key = entity,
                m => r.modifiers[m] = entity,
            }
        }
        result
    }
    fn modifier_state(&mut self, scan: ScanCode) -> u32 {
        self.host.modifier_state(scan)
    }
    fn state(&self, key: HotKey) -> u32 {
        hotkey(key).map_or(0, |hk| hk.lock().modifier_state)
    }
    fn set_state(&mut self, key: HotKey, state: u32) {
        if let Some(hk) = hotkey(key) {
            hk.lock().modifier_state = state;
        }
    }
    fn clear_modifier(&mut self, key: HotKey, slot: usize) {
        if let Some(hk) = hotkey(key) {
            hk.lock().modifiers[slot] = 0;
        }
    }
    fn count_keys(&mut self, key: HotKey) {
        if let Some(hk) = hotkey(key) {
            hk.count_keys();
        }
    }
}

impl CreateHost for Create<'_> {
    fn open(&mut self) {
        self.file.open()
    }
    fn read_count(&mut self, count: &mut u32) -> i32 {
        self.file.read_count(count)
    }
    fn read_record(&mut self, record: &mut hotkey::HotKeyRecord) -> i32 {
        self.file.read_record(record)
    }
    fn create(&mut self) -> HotKey {
        EeUiHotKey::create(self.host)
    }
    fn push(&mut self, key: HotKey) {
        table().push(key);
    }
    fn close(&mut self) {
        self.file.close()
    }
}

pub fn create_all(file: &mut dyn HotKeyFile, host: &'static dyn HotKeyHost) -> i32 {
    hotkey::create(&mut Create { host, file })
}

/// Detach the table before releasing events, which may call back into the registry.
pub fn delete_all() {
    let all = core::mem::take(&mut *table());
    for k in all {
        if k != HotKey::default() {
            EeUiHotKey::destroy(k);
        }
    }
}

/// Database indices start at one. Invalid indices and unused records have no key.
pub fn database_key(index: i32) -> HotKey {
    if index <= 0 {
        return HotKey::default();
    }
    table().get(index as usize).copied().unwrap_or_default()
}

#[cfg(test)]
#[path = "hotkeyobj_tests.rs"]
mod tests;
