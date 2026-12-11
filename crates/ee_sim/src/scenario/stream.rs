//! The scenario elements' saves: one I/O callback by operation code (`EE_SCENARIO_IO_*`) over the C++'s `FSFile`
//! (`Scenario Manager/EEScenarioHost.cpp`), so every value goes through the `FSFile` overload the original called
//! (`unsigned long` and `long` through their 4-byte adapters, `float`, `bool`), into or out of the field itself, and
//! the strings and id lists of the C++ object by slot.

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

/// `FSFile::Read(unsigned long&)` into `*value`.
pub const EE_SCENARIO_IO_READ_ULONG: u32 = 0;
/// `FSFile::Read(long&)` into `*value`.
pub const EE_SCENARIO_IO_READ_LONG: u32 = 1;
/// `FSFile::Read(float&)` into `*value`.
pub const EE_SCENARIO_IO_READ_FLOAT: u32 = 2;
/// `FSFile::Read(bool&)` into `*value` (a byte: the Rust reads any byte other than 0 as true).
pub const EE_SCENARIO_IO_READ_BOOL: u32 = 3;
/// `FSFile::Write(const unsigned long&)` of `*value`.
pub const EE_SCENARIO_IO_WRITE_ULONG: u32 = 4;
/// `FSFile::Write(const long&)` of `*value`.
pub const EE_SCENARIO_IO_WRITE_LONG: u32 = 5;
/// `FSFile::Write(const float&)` of `*value`.
pub const EE_SCENARIO_IO_WRITE_FLOAT: u32 = 6;
/// `FSFile::Write(const bool&)` of `*value`.
pub const EE_SCENARIO_IO_WRITE_BOOL: u32 = 7;
/// `UWideString::Load` of the object's string `slot`.
pub const EE_SCENARIO_IO_LOAD_STRING: u32 = 8;
/// `UWideString::Save` of the object's string `slot`.
pub const EE_SCENARIO_IO_SAVE_STRING: u32 = 9;
/// The object's id list `slot`: `clear()`.
pub const EE_SCENARIO_IO_LIST_CLEAR: u32 = 10;
/// The object's id list `slot`: `push_back(*value)` (an `unsigned long`).
pub const EE_SCENARIO_IO_LIST_PUSH: u32 = 11;
/// The object's id list `slot`: its `size()` into `*value` (an `unsigned long`).
pub const EE_SCENARIO_IO_LIST_COUNT: u32 = 12;
/// The object's id list `slot`: element `index` into `*value` (an `unsigned long`).
pub const EE_SCENARIO_IO_LIST_AT: u32 = 13;
/// The trigger's entries `slot` (0 conditions, 1 effects): their number into `*value` (an `unsigned long`).
pub const EE_SCENARIO_IO_ENTRY_COUNT: u32 = 14;
/// The trigger's entry `index` of `slot` into `*value` (an [`EeScenarioEntry`]).
pub const EE_SCENARIO_IO_ENTRY_AT: u32 = 15;
/// The trigger's entry `index` of `slot` set from `*value` (an [`EeScenarioEntry`]): `SetCondition(index, first,
/// value)` then `SetConditionOperator(index, op)`, or `SetEffect(index, first, value)` then `SetEffectOperator`.
pub const EE_SCENARIO_IO_ENTRY_SET: u32 = 16;

/// The manager's element list `slot` (`EE_SCENARIO_ELEMENT_*`): a new element read by its `Load` and kept as the
/// original kept it (the result the element's).
pub const EE_SCENARIO_IO_ELEMENT_LOAD: u32 = 17;
/// The manager's element `index` of list `slot`: its `Save` (the result).
pub const EE_SCENARIO_IO_ELEMENT_SAVE: u32 = 18;
/// The manager's element list `slot`: its `size()` into `*value` (an `unsigned long`).
pub const EE_SCENARIO_IO_ELEMENT_COUNT: u32 = 19;
/// The manager's media strings: `Load` (`slot` 0) or `Save` (1).
pub const EE_SCENARIO_IO_MEDIA: u32 = 20;
/// The media strings' `Save(major, minor, file)` (`EE_SCENARIO_IO_MEDIA` is their `Load`).
pub const EE_SCENARIO_IO_MEDIA_SAVE: u32 = 3000;
/// The manager's dialog messages (`EESMLoadVector` / `EESMSaveVector`): `slot` 0 load, 1 save.
pub const EE_SCENARIO_IO_MESSAGES: u32 = 21;
/// The stream's trigger (`EESMTrigger*`) into `*value` (a pointer): the entries are its members'
/// (trigger_members.rs). 32: manager_compose.rs's statements hold 22..31.
pub const EE_SCENARIO_IO_TRIGGER: u32 = 32;

/// The manager's element lists: triggers, conditions, effects, objects, areas, pending effects.
pub const EE_SCENARIO_ELEMENT_TRIGGERS: u32 = 0;
pub const EE_SCENARIO_ELEMENT_CONDITIONS: u32 = 1;
pub const EE_SCENARIO_ELEMENT_EFFECTS: u32 = 2;
pub const EE_SCENARIO_ELEMENT_OBJECTS: u32 = 3;
pub const EE_SCENARIO_ELEMENT_AREAS: u32 = 4;
pub const EE_SCENARIO_ELEMENT_PENDING: u32 = 5;

/// Typed scenario element list identifier for [`Stream`] load/save operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioElementKind {
    Triggers,
    Conditions,
    Effects,
    Objects,
    Areas,
    Pending,
}

impl ScenarioElementKind {
    pub const fn code(self) -> u32 {
        match self {
            Self::Triggers => EE_SCENARIO_ELEMENT_TRIGGERS,
            Self::Conditions => EE_SCENARIO_ELEMENT_CONDITIONS,
            Self::Effects => EE_SCENARIO_ELEMENT_EFFECTS,
            Self::Objects => EE_SCENARIO_ELEMENT_OBJECTS,
            Self::Areas => EE_SCENARIO_ELEMENT_AREAS,
            Self::Pending => EE_SCENARIO_ELEMENT_PENDING,
        }
    }
}

/// The trigger's condition entries (`EESMTConditionWrapper`) and effect entries (`EESMTEffectWrapper`).
pub const EE_SCENARIO_ENTRIES_CONDITIONS: u32 = 0;
pub const EE_SCENARIO_ENTRIES_EFFECTS: u32 = 1;

/// One trigger entry: the NOT flag (0/1) or the delay, the operator, the condition or effect index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioEntry {
    pub first: u32,
    pub op: i32,
    pub value: u32,
}

/// A save's file and the object's strings and lists.
pub trait Stream {
    fn read_ulong(&mut self, value: &mut u32) -> i32;
    fn read_long(&mut self, value: &mut i32) -> i32;
    fn read_float(&mut self, value: &mut f32) -> i32;
    fn read_bool(&mut self, value: &mut bool) -> i32;
    fn write_ulong(&mut self, value: u32) -> i32;
    fn write_long(&mut self, value: i32) -> i32;
    fn write_float(&mut self, value: f32) -> i32;
    fn write_bool(&mut self, value: bool) -> i32;
    fn load_string(&mut self, slot: u32) -> i32;
    fn save_string(&mut self, slot: u32) -> i32;
    fn list_clear(&mut self, slot: u32);
    fn list_push(&mut self, slot: u32, value: u32);
    fn list_count(&mut self, slot: u32) -> u32;
    fn list_at(&mut self, slot: u32, index: u32) -> u32;
    fn entry_count(&mut self, _slot: u32) -> u32 {
        0
    }
    fn entry_at(&mut self, _slot: u32, _index: u32) -> EeScenarioEntry {
        EeScenarioEntry::default()
    }
    fn entry_set(&mut self, _slot: u32, _index: u32, _entry: EeScenarioEntry) {}
    fn element_load(&mut self, _kind: ScenarioElementKind) -> i32 {
        0
    }
    fn element_save(&mut self, _kind: ScenarioElementKind, _index: u32) -> i32 {
        0
    }
    fn element_count(&mut self, _kind: ScenarioElementKind) -> u32 {
        0
    }
    fn media(&mut self, _save: bool) -> i32 {
        0
    }
    fn messages(&mut self, _save: bool) -> i32 {
        0
    }
}

/// Typed argument for [`EeScenarioStream`] I/O callbacks.
pub enum StreamArg<'a> {
    None,
    U32Ref(&'a mut u32),
    I32Ref(&'a mut i32),
    F32Ref(&'a mut f32),
    BoolRef(&'a mut bool),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    PtrRef(&'a mut *mut c_void),
    Ptr(*mut c_void),
}

/// The stream host: an I/O callback (`value` the typed field or local the operation reads or writes).
pub struct EeScenarioStream<'a> {
    pub io: &'a mut dyn FnMut(u32, u32, u32, StreamArg<'_>) -> i32,
}

impl EeScenarioStream<'_> {
    fn call(&mut self, op: u32, slot: u32, index: u32, value: StreamArg<'_>) -> i32 {
        (self.io)(op, slot, index, value)
    }
}

impl EeScenarioStream<'_> {
    /// The stream's trigger (`EE_SCENARIO_IO_TRIGGER`).
    fn trigger(&mut self) -> i64 {
        let mut t: *mut c_void = std::ptr::null_mut();
        self.call(EE_SCENARIO_IO_TRIGGER, 0, 0, StreamArg::PtrRef(&mut t));
        t as usize as i64
    }
}

impl Stream for EeScenarioStream<'_> {
    fn read_ulong(&mut self, value: &mut u32) -> i32 {
        self.call(EE_SCENARIO_IO_READ_ULONG, 0, 0, StreamArg::U32Ref(value))
    }
    fn read_long(&mut self, value: &mut i32) -> i32 {
        self.call(EE_SCENARIO_IO_READ_LONG, 0, 0, StreamArg::I32Ref(value))
    }
    fn read_float(&mut self, value: &mut f32) -> i32 {
        self.call(EE_SCENARIO_IO_READ_FLOAT, 0, 0, StreamArg::F32Ref(value))
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        self.call(EE_SCENARIO_IO_READ_BOOL, 0, 0, StreamArg::BoolRef(value))
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        self.call(EE_SCENARIO_IO_WRITE_ULONG, 0, 0, StreamArg::U32(value))
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.call(EE_SCENARIO_IO_WRITE_LONG, 0, 0, StreamArg::I32(value))
    }
    fn write_float(&mut self, value: f32) -> i32 {
        self.call(EE_SCENARIO_IO_WRITE_FLOAT, 0, 0, StreamArg::F32(value))
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.call(EE_SCENARIO_IO_WRITE_BOOL, 0, 0, StreamArg::Bool(value))
    }
    fn load_string(&mut self, slot: u32) -> i32 {
        self.call(EE_SCENARIO_IO_LOAD_STRING, slot, 0, StreamArg::None)
    }
    fn save_string(&mut self, slot: u32) -> i32 {
        self.call(EE_SCENARIO_IO_SAVE_STRING, slot, 0, StreamArg::None)
    }
    fn list_clear(&mut self, slot: u32) {
        self.call(EE_SCENARIO_IO_LIST_CLEAR, slot, 0, StreamArg::None);
    }
    fn list_push(&mut self, slot: u32, value: u32) {
        self.call(EE_SCENARIO_IO_LIST_PUSH, slot, 0, StreamArg::U32(value));
    }
    fn list_count(&mut self, slot: u32) -> u32 {
        let mut value: u32 = 0;
        self.call(EE_SCENARIO_IO_LIST_COUNT, slot, 0, StreamArg::U32Ref(&mut value));
        value
    }
    fn list_at(&mut self, slot: u32, index: u32) -> u32 {
        let mut value: u32 = 0;
        self.call(EE_SCENARIO_IO_LIST_AT, slot, index, StreamArg::U32Ref(&mut value));
        value
    }
    fn entry_count(&mut self, slot: u32) -> u32 {
        use crate::scenario::trigger_members::{GameTrHost, TrHost, EE_SCENARIO_TR_COUNT};
        let t = self.trigger();
        let b = crate::scenario::trigger_members::list(slot as i64);
        GameTrHost.op(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u32
    }
    fn entry_at(&mut self, slot: u32, index: u32) -> EeScenarioEntry {
        use crate::scenario::trigger_members::*;
        let (t, b, i) = (self.trigger(), list(slot as i64), index as i64);
        EeScenarioEntry {
            first: GameTrHost.op(b + EE_SCENARIO_TR_FIRST, t, i, 0) as u32,
            op: GameTrHost.op(b + EE_SCENARIO_TR_OPERATOR, t, i, 0) as i32,
            value: GameTrHost.op(b + EE_SCENARIO_TR_SECOND, t, i, 0) as u32,
        }
    }
    fn entry_set(&mut self, slot: u32, index: u32, entry: EeScenarioEntry) {
        use crate::scenario::trigger_members::*;
        let (t, k, i) = (self.trigger(), slot as i64, index as i64);
        // a condition's first number is its negation flag (`first != 0`), an effect's its delay (`(long)first`)
        let first = if k == 0 { (entry.first != 0) as i64 } else { entry.first as i32 as u32 as i64 };
        set_entry(&mut GameTrHost, t, k, i, first, entry.value as i64);
        set_operator(&mut GameTrHost, t, k, i, entry.op as i64);
    }
    fn element_load(&mut self, kind: ScenarioElementKind) -> i32 {
        // composed of the C++'s single statements (manager_compose.rs)
        crate::scenario::manager_compose::element_load(
            &mut |op, slot, index, value| self.call(op, slot, index, value),
            kind.code(),
        )
    }
    fn element_save(&mut self, kind: ScenarioElementKind, index: u32) -> i32 {
        self.call(EE_SCENARIO_IO_ELEMENT_SAVE, kind.code(), index, StreamArg::None)
    }
    fn element_count(&mut self, kind: ScenarioElementKind) -> u32 {
        let mut value: u32 = 0;
        self.call(EE_SCENARIO_IO_ELEMENT_COUNT, kind.code(), 0, StreamArg::U32Ref(&mut value));
        value
    }
    fn media(&mut self, save: bool) -> i32 {
        let op = if save { EE_SCENARIO_IO_MEDIA_SAVE } else { EE_SCENARIO_IO_MEDIA };
        self.call(op, 0, 0, StreamArg::None)
    }
    fn messages(&mut self, save: bool) -> i32 {
        crate::scenario::manager_compose::messages(
            &mut |op, slot, index, value| self.call(op, slot, index, value),
            save,
        )
    }
}

/// A run of reads or writes that stops at the first error, as the originals' `if (theResult == kErrorOK)` chains:
/// each step runs only while the result so far is 0, and the result is the first error.
pub struct Seq<'a, S: Stream> {
    pub s: &'a mut S,
    pub r: i32,
}

impl<'a, S: Stream> Seq<'a, S> {
    pub fn new(s: &'a mut S) -> Self {
        Seq { s, r: 0 }
    }
    pub fn ok(&self) -> bool {
        self.r == 0
    }
    pub fn ulong(&mut self, v: &mut u32) {
        if self.r == 0 {
            self.r = self.s.read_ulong(v);
        }
    }
    pub fn long(&mut self, v: &mut i32) {
        if self.r == 0 {
            self.r = self.s.read_long(v);
        }
    }
    pub fn float(&mut self, v: &mut f32) {
        if self.r == 0 {
            self.r = self.s.read_float(v);
        }
    }
    pub fn bool(&mut self, v: &mut bool) {
        if self.r == 0 {
            self.r = self.s.read_bool(v);
        }
    }
    pub fn string(&mut self, slot: u32) {
        if self.r == 0 {
            self.r = self.s.load_string(slot);
        }
    }
    pub fn put_ulong(&mut self, v: u32) {
        if self.r == 0 {
            self.r = self.s.write_ulong(v);
        }
    }
    pub fn put_long(&mut self, v: i32) {
        if self.r == 0 {
            self.r = self.s.write_long(v);
        }
    }
    pub fn put_float(&mut self, v: f32) {
        if self.r == 0 {
            self.r = self.s.write_float(v);
        }
    }
    pub fn put_bool(&mut self, v: bool) {
        if self.r == 0 {
            self.r = self.s.write_bool(v);
        }
    }
    pub fn put_string(&mut self, slot: u32) {
        if self.r == 0 {
            self.r = self.s.save_string(slot);
        }
    }
    /// A list read as the effect's (the original's): its count into a local, the list cleared, then each element
    /// pushed until a read fails.
    pub fn list_replace(&mut self, slot: u32) {
        if self.r != 0 {
            return;
        }
        let mut count: u32 = 0;
        self.r = self.s.read_ulong(&mut count);
        if self.r != 0 {
            return;
        }
        self.s.list_clear(slot);
        let mut i: u32 = 0;
        while i < count {
            let mut value: u32 = 0;
            self.r = self.s.read_ulong(&mut value);
            if self.r != 0 {
                break;
            }
            self.s.list_push(slot, value);
            i += 1;
        }
    }
    /// A list written as the effect's and the object's: its count, then each element until a write fails.
    pub fn put_list(&mut self, slot: u32) {
        if self.r != 0 {
            return;
        }
        let count = self.s.list_count(slot);
        self.r = self.s.write_ulong(count);
        if self.r != 0 {
            return;
        }
        let mut i: u32 = 0;
        while i < count {
            let value = self.s.list_at(slot, i);
            self.r = self.s.write_ulong(value);
            if self.r != 0 {
                break;
            }
            i += 1;
        }
    }
}

/// TEST ONLY: a stream over bytes, the file's fixed widths (4-byte `long`s, 1-byte `bool`s, a string as its 4-byte
/// size with the NUL and its bytes), the strings and lists as slots; a read past the end fails (9) and leaves the
/// value.
#[cfg(test)]
#[derive(Default)]
pub struct Bytes {
    pub data: Vec<u8>,
    pub at: usize,
    pub strings: Vec<Vec<u8>>,
    pub lists: Vec<Vec<u32>>,
    pub entries: [Vec<EeScenarioEntry>; 2],
    /// The manager's element lists: each element is one 4-byte value in the file.
    pub elements: [Vec<u32>; 6],
    /// The media strings' and the messages' stand-ins: one 4-byte value each.
    pub media: u32,
    pub messages: u32,
    /// The number of element loads after which an element load fails (9); `None` never.
    pub fail_element_after: Option<usize>,
}

#[cfg(test)]
impl Bytes {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.at + n > self.data.len() {
            return None;
        }
        self.at += n;
        Some(&self.data[self.at - n..self.at])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[cfg(test)]
impl Stream for Bytes {
    fn read_ulong(&mut self, value: &mut u32) -> i32 {
        match self.u32() {
            Some(v) => {
                *value = v as u32;
                0
            }
            None => 9,
        }
    }
    fn read_long(&mut self, value: &mut i32) -> i32 {
        match self.u32() {
            Some(v) => {
                *value = v as i32 as i32;
                0
            }
            None => 9,
        }
    }
    fn read_float(&mut self, value: &mut f32) -> i32 {
        match self.u32() {
            Some(v) => {
                *value = f32::from_bits(v);
                0
            }
            None => 9,
        }
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        match self.take(1) {
            Some(b) => {
                *value = b[0] != 0;
                0
            }
            None => 9,
        }
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        self.data.extend_from_slice(&(value as u32).to_le_bytes());
        0
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.data.extend_from_slice(&(value as i32).to_le_bytes());
        0
    }
    fn write_float(&mut self, value: f32) -> i32 {
        self.data.extend_from_slice(&value.to_bits().to_le_bytes());
        0
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.data.push(value as u8);
        0
    }
    fn load_string(&mut self, slot: u32) -> i32 {
        let Some(size) = self.u32() else { return 9 };
        let Some(b) = self.take(size as usize) else { return 9 };
        let text = b.iter().take_while(|&&c| c != 0).copied().collect();
        self.slot(slot);
        self.strings[slot as usize] = text;
        0
    }
    fn save_string(&mut self, slot: u32) -> i32 {
        self.slot(slot);
        let text = self.strings[slot as usize].clone();
        self.data.extend_from_slice(&(text.len() as u32 + 1).to_le_bytes());
        self.data.extend_from_slice(&text);
        self.data.push(0);
        0
    }
    fn list_clear(&mut self, slot: u32) {
        self.list(slot).clear();
    }
    fn list_push(&mut self, slot: u32, value: u32) {
        self.list(slot).push(value);
    }
    fn list_count(&mut self, slot: u32) -> u32 {
        self.list(slot).len() as u32
    }
    fn list_at(&mut self, slot: u32, index: u32) -> u32 {
        self.list(slot)[index as usize]
    }
    fn entry_count(&mut self, slot: u32) -> u32 {
        self.entries[slot as usize].len() as u32
    }
    fn entry_at(&mut self, slot: u32, index: u32) -> EeScenarioEntry {
        self.entries[slot as usize][index as usize]
    }
    fn entry_set(&mut self, slot: u32, index: u32, entry: EeScenarioEntry) {
        let list = &mut self.entries[slot as usize];
        let i = index as usize;
        list[i].first = entry.first;
        list[i].value = entry.value;
        if i == list.len() - 1 && entry.op != 0 {
            list.push(EeScenarioEntry::default());
        }
        list[i].op = entry.op;
    }
    fn element_load(&mut self, kind: ScenarioElementKind) -> i32 {
        if let Some(n) = self.fail_element_after.as_mut() {
            if *n == 0 {
                return 9;
            }
            *n -= 1;
        }
        let Some(v) = self.u32() else { return 9 };
        self.elements[kind.code() as usize].push(v);
        0
    }
    fn element_save(&mut self, kind: ScenarioElementKind, index: u32) -> i32 {
        let v = self.elements[kind.code() as usize][index as usize];
        self.data.extend_from_slice(&v.to_le_bytes());
        0
    }
    fn element_count(&mut self, kind: ScenarioElementKind) -> u32 {
        self.elements[kind.code() as usize].len() as u32
    }
    fn media(&mut self, save: bool) -> i32 {
        if save {
            self.data.extend_from_slice(&self.media.to_le_bytes());
            0
        } else {
            match self.u32() {
                Some(v) => {
                    self.media = v;
                    0
                }
                None => 9,
            }
        }
    }
    fn messages(&mut self, save: bool) -> i32 {
        if save {
            self.data.extend_from_slice(&self.messages.to_le_bytes());
            0
        } else {
            match self.u32() {
                Some(v) => {
                    self.messages = v;
                    0
                }
                None => 9,
            }
        }
    }
}

#[cfg(test)]
impl Bytes {
    fn slot(&mut self, slot: u32) {
        while self.strings.len() <= slot as usize {
            self.strings.push(Vec::new());
        }
    }
    fn list(&mut self, slot: u32) -> &mut Vec<u32> {
        while self.lists.len() <= slot as usize {
            self.lists.push(Vec::new());
        }
        &mut self.lists[slot as usize]
    }
    /// A reader over `data`.
    pub fn over(data: Vec<u8>) -> Self {
        Bytes { data, ..Default::default() }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // the tests set a few fields of a sample
mod tests {
    use super::*;

    #[test]
    fn the_media_strings_load_and_save_are_two_operations() {
        let mut log: Vec<(u32, u32)> = Vec::new();
        let mut io = |op: u32, slot: u32, _index: u32, _value: StreamArg<'_>| {
            log.push((op, slot));
            0
        };
        let mut s = EeScenarioStream { io: &mut io };
        s.media(false);
        s.media(true);
        assert_eq!(log, vec![(EE_SCENARIO_IO_MEDIA, 0), (EE_SCENARIO_IO_MEDIA_SAVE, 0)]);
    }

    #[test]
    fn a_seq_stops_at_the_first_error_and_keeps_it() {
        let mut b = Bytes::over(vec![1, 0, 0, 0, 2, 0]);
        let mut s = Seq::new(&mut b);
        let (mut x, mut y, mut z) = (7 as u32, 8 as u32, 9 as u32);
        s.ulong(&mut x);
        s.ulong(&mut y);
        s.ulong(&mut z);
        assert_eq!((x, y, z, s.r), (1, 8, 9, 9));
    }

    #[test]
    fn lists_round_trip_and_a_short_list_stops_with_what_it_read() {
        let mut b = Bytes::default();
        b.lists = vec![vec![], vec![5, 6, 0xffff_ffff]];
        let mut s = Seq::new(&mut b);
        s.put_list(1);
        assert_eq!(s.r, 0);
        let data = b.data.clone();
        assert_eq!(data.len(), 16);
        let mut r = Bytes::over(data[..12].to_vec());
        r.lists = vec![vec![], vec![1, 2, 3, 4]];
        let mut s = Seq::new(&mut r);
        s.list_replace(1);
        assert_eq!(s.r, 9);
        assert_eq!(r.lists[1], vec![5, 6]);
    }
}
