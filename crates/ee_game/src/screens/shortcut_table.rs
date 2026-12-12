//! Game shortcut database records and lifetime rules for their event slots.

#[cfg(test)]
use ee_base::input::hotkey::key_count;
use ee_base::input::hotkey::{HotKey, ScanCode, KEY_NONE};

/// A `UIEvent*`, opaque.
pub type Event = usize;

/// The calls a hot key's event setters make on an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventCall {
    /// `Uninitialize`.
    Uninitialize = 0,
    /// `Dereference` (the event deletes itself at 0).
    Dereference = 1,
    /// `Reference`.
    Reference = 2,
    /// `Initialize`.
    Initialize = 3,
}

/// One of a hot key's four event members and the calls on its events.
pub trait EventSlotHost {
    fn get(&self) -> Event;
    fn set(&mut self, e: Event);
    fn call(&mut self, e: Event, c: EventCall);
}

/// `SetDoublePressedEvent` .. `SetPressedEvent`: the old event (when set) uninitialised and released, the new one
/// (when not NULL) stored, referenced and initialised. Setting the event a slot already holds releases it first
/// (an event held only there is deleted before it is referenced again, as in the C++).
pub fn set_event(h: &mut impl EventSlotHost, event: Event) {
    let old = h.get();
    if old != 0 {
        h.call(old, EventCall::Uninitialize);
        h.call(old, EventCall::Dereference);
    }
    h.set(event);
    let new = h.get();
    if new != 0 {
        h.call(new, EventCall::Reference);
        h.call(new, EventCall::Initialize);
    }
}

/// `kErrorOK`.
const ERROR_OK: i32 = 0;

/// One UIDbDataHotKeys wire record. The four unused bytes and 100-byte label are skipped.
pub type HotKeyRecord = [u8; 124];
const _: () = assert!(core::mem::size_of::<HotKeyRecord>() == 124);

struct DbHotKey {
    id: i32,
    modifiers: [u32; 3],
    key: u32,
}

impl From<&HotKeyRecord> for DbHotKey {
    fn from(bytes: &HotKeyRecord) -> Self {
        let word = |offset: usize| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        Self { id: word(4) as i32, modifiers: [word(108), word(112), word(116)], key: word(120) }
    }
}

/// Which key member `GetEntity` fills: a modifier slot (0 to 2) or the key.
pub const KEY_SLOT: usize = 3;

/// A hot key's keys (`SetModifier`, `CreateHotKeys`).
pub trait KeysHost {
    /// `gISKeyboard->GetEntity(code, member)`, `member` a modifier slot or [`KEY_SLOT`]; its result.
    fn get_entity(&mut self, key: HotKey, code: ScanCode, member: usize) -> i32;
    /// `ISKeyboard::ComputeModifierState(code)`.
    fn modifier_state(&mut self, code: ScanCode) -> u32;
    /// `mModifierState`.
    fn state(&self, key: HotKey) -> u32;
    fn set_state(&mut self, key: HotKey, state: u32);
    /// `mModifiers[slot] = NULL`.
    fn clear_modifier(&mut self, key: HotKey, slot: usize);
    /// `CalculateKeyCount`.
    fn count_keys(&mut self, key: HotKey);
}

/// `SetModifier(code, slot)`: the code's modifier state added, the slot's entity set, the keys counted again.
pub fn set_modifier(h: &mut impl KeysHost, key: HotKey, code: ScanCode, slot: usize) {
    let s = h.state(key) | h.modifier_state(code);
    h.set_state(key, s);
    h.get_entity(key, code, slot);
    h.count_keys(key);
}

/// `CreateHotKeys`' file and table.
pub trait CreateHost: KeysHost {
    fn open(&mut self);
    fn read_count(&mut self, count: &mut u32) -> i32;
    fn read_record(&mut self, record: &mut HotKeyRecord) -> i32;
    /// `new UIHotKey`.
    fn create(&mut self) -> HotKey;
    /// `sHotKey.push_back(key)` (NULL for an unused record).
    fn push(&mut self, key: HotKey);
    fn close(&mut self);
}

/// `CreateHotKeys`: every record of the file into the shared table, a hot key for each record with an id (its
/// modifiers' entities and states, then its key's), NULL for the others. A record whose read fails keeps the
/// previous record's bytes (zeros before the first). The result is the count's read when it fails, else the last
/// record's read or key lookup, as the C++ left it.
pub fn create(h: &mut impl CreateHost) -> i32 {
    h.open();
    let mut count: u32 = 0;
    let mut result = h.read_count(&mut count);
    if result == ERROR_OK {
        let mut bytes: HotKeyRecord = [0; 124];
        let mut i: u32 = 0;
        while i < count {
            result = h.read_record(&mut bytes);
            let record = DbHotKey::from(&bytes);
            let key = if record.id >= 0 {
                let k = h.create();
                for m in 0..3 {
                    let code = record.modifiers[m];
                    if code != KEY_NONE {
                        h.get_entity(k, ScanCode(code), m);
                        let s = h.state(k) | h.modifier_state(ScanCode(code));
                        h.set_state(k, s);
                    } else {
                        h.clear_modifier(k, m);
                    }
                }
                result = h.get_entity(k, ScanCode(record.key), KEY_SLOT);
                h.count_keys(k);
                k
            } else {
                HotKey::default()
            };
            h.push(key);
            i += 1;
        }
    }
    h.close();
    result
}

#[cfg(test)]
mod setters_tests;
