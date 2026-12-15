//! Scenario streams carry a file, a typed record target, and the save version.
//! Nested records borrow their fields only for the duration of each read or write.

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

pub use super::lists::ScenarioElementKind;
use super::save;
#[cfg(test)]
use super::store;
use crate::ids::{ScenarioElementId, ScenarioManagerId};
use crate::world::game_hooks::GameWorld;
use crate::world::unit_arrays::VecMember;
use ee_base::fs::{CppFile, FsFile};

use super::trigger_members::TriggerList;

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
    fn list_clear(&mut self);
    fn list_push(&mut self, value: u32);
    fn list_count(&mut self) -> u32;
    fn list_at(&mut self, index: u32) -> u32;
    fn entry_set(&mut self, _slot: TriggerList, _index: u32, _entry: EeScenarioEntry) {}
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

enum StreamTarget<'a> {
    TriggerStrings([crate::wide_text::WideText; 2]),
    Element(crate::ids::ScenarioElementId),
    ManagerStrings(crate::ids::ScenarioManagerId),
    ManagerMedia(crate::ids::ScenarioManagerId),
    ManagerMessage(crate::ids::ScenarioManagerId, usize),
    Media(&'a mut crate::scenario::elements::EESMMediaStrings),
}

pub(super) struct EeScenarioStream<'a> {
    owner: Option<&'a dyn GameWorld>,
    file: CppFile,
    target: StreamTarget<'a>,
    major: u32,
    minor: u32,
}

fn with_target_stream<'a, R>(
    owner: Option<&'a dyn GameWorld>,
    file: CppFile,
    target: StreamTarget<'a>,
    (major, minor): (u32, u32),
    f: impl FnOnce(&mut EeScenarioStream<'a>) -> R,
) -> R {
    f(&mut EeScenarioStream { owner, file, target, major, minor })
}

impl<'a> EeScenarioStream<'a> {
    pub(super) fn for_manager_with_owner(
        owner: Option<&'a dyn GameWorld>,
        file: CppFile,
        mid: ScenarioManagerId,
        (major, minor): (u32, u32),
    ) -> Self {
        Self { owner, file, target: StreamTarget::ManagerStrings(mid), major, minor }
    }
    fn inspect<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
        match self.owner {
            Some(owner) => owner.inspect(f),
            None => super::world_views::read_world(f),
        }
    }
    fn update<R>(&self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        match self.owner {
            Some(owner) => owner.update(f),
            None => super::world_views::write_world(f),
        }
    }
    fn manager_id(&self) -> ScenarioManagerId {
        let StreamTarget::ManagerStrings(id) = self.target else { panic!("expected manager stream") };
        id
    }
    fn element_id(&self) -> ScenarioElementId {
        let StreamTarget::Element(id) = self.target else { panic!("expected element stream") };
        id
    }
    fn id_list<R: Default>(&mut self, f: impl FnOnce(&mut super::elements::EeScenarioObjectUnits) -> R) -> R {
        let id = self.element_id();
        self.update(|w| w.scenario_mut().element_mut(id).and_then(|e| e.id_list_mut().map(f))).unwrap_or_default()
    }
    fn string(&mut self, slot: u32, save: bool) -> i32 {
        use crate::wide_text::WideText;
        let mut file = self.file;
        let owner = self.owner;
        let update = |f: &mut dyn FnMut(&mut crate::World) -> i32| match owner {
            Some(owner) => owner.update(f),
            None => super::world_views::write_world(f),
        };
        let io_str = |s: &mut WideText, file: &mut CppFile| if save { s.save(file) } else { s.load(file) };
        match &mut self.target {
            StreamTarget::TriggerStrings(strings) => strings[slot as usize].save(&mut file),
            StreamTarget::Element(id) => {
                let id = *id;
                update(&mut |w| {
                    w.scenario_mut()
                        .element_mut(id)
                        .and_then(|elem| elem.string_mut(slot).map(|s| io_str(s, &mut file)))
                        .unwrap_or(0)
                })
            }
            StreamTarget::ManagerStrings(mid) => {
                let mid = *mid;
                update(&mut |w| {
                    w.scenario_mut().manager_mut(mid).map_or(0, |mgr| {
                        let s = if slot == 0 { &mut mgr.data.mExportFileName } else { &mut mgr.data.mLastChatText };
                        io_str(s, &mut file)
                    })
                })
            }
            StreamTarget::ManagerMedia(mid) => {
                let mid = *mid;
                update(&mut |w| {
                    w.scenario_mut().manager_mut(mid).map_or(0, |mgr| {
                        // The save stream has seven fields. Trigger text sections use a different order.
                        io_str(mgr.media_strings.string(slot as usize), &mut file)
                    })
                })
            }
            StreamTarget::ManagerMessage(mid, msg_idx) => {
                let (mid, msg_idx) = (*mid, *msg_idx);
                update(&mut |w| {
                    w.scenario_mut().manager_mut(mid).map_or(0, |mgr| {
                        let msg = &mut mgr.messages.as_mut_slice()[msg_idx];
                        let s = if slot == 0 { &mut msg.mText } else { &mut msg.mSound };
                        io_str(s, &mut file)
                    })
                })
            }
            StreamTarget::Media(media) => io_str(media.string(slot as usize), &mut file),
        }
    }
}

/// Save or load just one element, committing partial fields even if the file ended early.
pub(super) fn record_io_for(
    owner: Option<&dyn GameWorld>,
    kind: ScenarioElementKind,
    id: ScenarioElementId,
    file: CppFile,
    (major, minor): (u32, u32),
    save: bool,
) -> i32 {
    with_target_stream(owner, file, StreamTarget::Element(id), (major, minor), |stream| match kind {
        ScenarioElementKind::Conditions => {
            let mut fields = stream
                .inspect(|w| w.scenario().element(id)?.as_condition().map(|r| r.mFields))
                .expect("live condition");
            let result =
                if save { save::condition_save(stream, &fields) } else { save::condition_load(stream, &mut fields) };
            if !save {
                stream.update(|w| {
                    if let Some(r) = w.scenario_mut().element_mut(id).and_then(|e| e.as_condition_mut()) {
                        r.mFields = fields;
                    }
                });
            }
            result
        }
        ScenarioElementKind::Effects | ScenarioElementKind::Pending => {
            let mut fields =
                stream.inspect(|w| w.scenario().element(id)?.as_effect().map(|r| r.mFields)).expect("live effect");
            let result = if save {
                save::effect_save(stream, &fields, major, minor)
            } else {
                save::effect_load(stream, &mut fields, major, minor)
            };
            if !save {
                stream.update(|w| {
                    if let Some(r) = w.scenario_mut().element_mut(id).and_then(|e| e.as_effect_mut()) {
                        r.mFields = fields;
                    }
                });
            }
            result
        }
        ScenarioElementKind::Objects => {
            let mut fields =
                stream.inspect(|w| w.scenario().element(id)?.as_object().map(|r| r.mFields)).expect("live object");
            let result = if save {
                save::object_save(stream, &fields, minor)
            } else {
                save::object_load(stream, &mut fields, major, minor)
            };
            if !save {
                stream.update(|w| {
                    if let Some(r) = w.scenario_mut().element_mut(id).and_then(|e| e.as_object_mut()) {
                        r.mFields = fields;
                    }
                });
            }
            result
        }
        ScenarioElementKind::Triggers if save => {
            // A save writes the strings, fields and both lists of one generation.
            // Drop the arena borrow before making the first file call.
            let (strings, fields, conditions, effects) = stream.inspect(|world| {
                let store = world.scenario();
                let trigger = store.element(id).and_then(|e| e.as_trigger()).expect("live trigger");
                let entries = |slot| {
                    (0..store.entry_count(id, slot))
                        .map(|index| store.trigger_entry(id, slot, index))
                        .collect::<Vec<_>>()
                };
                (
                    [trigger.mName.clone(), trigger.mText.clone()],
                    trigger.mFields,
                    entries(TriggerList::Conditions),
                    entries(TriggerList::Effects),
                )
            });
            stream.target = StreamTarget::TriggerStrings(strings);
            save::trigger_save(stream, &fields, &conditions, &effects)
        }
        ScenarioElementKind::Triggers => {
            let mut fields =
                stream.inspect(|w| w.scenario().element(id)?.as_trigger().map(|r| r.mFields)).expect("live trigger");
            let result = save::trigger_load(stream, &mut fields);
            stream.update(|w| {
                if let Some(r) = w.scenario_mut().element_mut(id).and_then(|e| e.as_trigger_mut()) {
                    r.mFields = fields;
                }
            });
            result
        }
        ScenarioElementKind::Areas => {
            let mut fields = stream
                .inspect(|w| w.scenario().element(id)?.as_area().map(|r| r.mFields.save_record()))
                .expect("live area");
            let result = if save { save::area_save(stream, &fields) } else { save::area_load(stream, &mut fields) };
            stream.update(|w| {
                if let Some(r) = w.scenario_mut().element_mut(id).and_then(|e| e.as_area_mut()) {
                    r.mFields.store_save_record(&fields);
                }
            });
            result
        }
    })
}

pub(super) fn media_io(media: &mut super::elements::EESMMediaStrings, file: CppFile, save: bool) -> i32 {
    with_target_stream(None, file, StreamTarget::Media(media), (0, 0), |stream| save::strings(stream, 7, save))
}

/// `EESMDialogMessage::Load` / `Save` for a manager's message at `index`.
fn manager_message_io(
    owner: Option<&dyn GameWorld>,
    mid: crate::ids::ScenarioManagerId,
    index: usize,
    file: CppFile,
    (major, minor): (u32, u32),
    save: bool,
) -> i32 {
    let read_msg = |w: &crate::World| {
        let mgr = w.scenario().manager(mid)?;
        let message = &mgr.messages.as_slice()[index];
        Some(save::MessageNumbers {
            scroll_speed: message.mFields.mScrollSpeed,
            unit_type: message.mFields.mUnitType,
            duration: message.mFields.mDuration,
            unit_id: message.mFields.mUnitID,
            cinematic: message.mFields.mIsCinematic,
        })
    };
    let mut n = match owner {
        Some(owner) => owner.inspect(read_msg),
        None => super::world_views::read_world(read_msg),
    }
    .expect("live manager");
    let r = with_target_stream(owner, file, StreamTarget::ManagerMessage(mid, index), (major, minor), |t| {
        save::message_io(t, &mut n, major, minor, save)
    });
    if !save {
        let write_msg = |w: &mut crate::World| {
            if let Some(mgr) = w.scenario_mut().manager_mut(mid) {
                let message = &mut mgr.messages.as_mut_slice()[index];
                message.mFields.mScrollSpeed = n.scroll_speed;
                message.mFields.mUnitType = n.unit_type;
                message.mFields.mDuration = n.duration;
                message.mFields.mUnitID = n.unit_id;
                message.mFields.mIsCinematic = n.cinematic;
            }
        };
        match owner {
            Some(owner) => owner.update(write_msg),
            None => super::world_views::write_world(write_msg),
        }
    }
    r
}

impl Stream for EeScenarioStream<'_> {
    fn read_ulong(&mut self, value: &mut u32) -> i32 {
        self.file.read_u32(value)
    }
    fn read_long(&mut self, value: &mut i32) -> i32 {
        self.file.read_i32(value)
    }
    fn read_float(&mut self, value: &mut f32) -> i32 {
        self.file.read_f32(value)
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        self.file.read_bool(value)
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        self.file.write_i32(value as i32)
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.file.write_i32(value)
    }
    fn write_float(&mut self, value: f32) -> i32 {
        self.file.write_f32(value)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.file.write_bool(value)
    }
    fn load_string(&mut self, slot: u32) -> i32 {
        self.string(slot, false)
    }
    fn save_string(&mut self, slot: u32) -> i32 {
        self.string(slot, true)
    }
    fn list_clear(&mut self) {
        self.id_list(|v| v.clear());
    }
    fn list_push(&mut self, value: u32) {
        self.id_list(|v| v.push(value));
    }
    fn list_count(&mut self) -> u32 {
        self.id_list(|v| v.len() as u32)
    }
    fn list_at(&mut self, index: u32) -> u32 {
        self.id_list(|v| v.as_slice()[index as usize])
    }
    fn entry_set(&mut self, slot: TriggerList, index: u32, entry: EeScenarioEntry) {
        let t = self.element_id();
        self.update(|w| w.scenario_mut().trigger_entries(t).put(slot, index as usize, entry));
    }
    fn element_load(&mut self, kind: ScenarioElementKind) -> i32 {
        use super::ids::EE_SCENARIO_SM_CONDITION_OBJECT;
        let id = self.update(|w| w.scenario_mut().new_element(kind));
        let result = record_io_for(self.owner, kind, id, self.file, (self.major, self.minor), false);
        // The original drops conditions on object zero, and restores pending
        // effects only for saved games. Failed reads still free the new record.
        let mid = self.manager_id();
        self.update(|world| {
            let s = world.scenario_mut();
            let keep = result == 0
                && match kind {
                    ScenarioElementKind::Conditions => !s.element(id).and_then(|e| e.as_condition()).is_some_and(|c| {
                        c.mFields.mType == EE_SCENARIO_SM_CONDITION_OBJECT as u32 && c.mFields.mObjectIndex == 0
                    }),
                    ScenarioElementKind::Pending => !s.loading_scenario(),
                    _ => true,
                };
            if keep {
                if let Some(manager) = s.manager_mut(mid) {
                    manager.lists.list_mut(kind).push(id);
                }
            } else {
                s.remove_element(id);
            }
        });
        result
    }
    fn element_save(&mut self, kind: ScenarioElementKind, index: u32) -> i32 {
        let mid = self.manager_id();
        let id = self
            .inspect(|w| w.scenario().manager(mid).map(|mgr| mgr.lists.list(kind)[index as usize]))
            .expect("live manager");
        record_io_for(self.owner, kind, id, self.file, (self.major, self.minor), true)
    }
    fn element_count(&mut self, kind: ScenarioElementKind) -> u32 {
        let mid = self.manager_id();
        self.inspect(|w| w.scenario().manager(mid).map_or(0, |mgr| mgr.lists.list(kind).len() as u32))
    }
    fn media(&mut self, save: bool) -> i32 {
        with_target_stream(self.owner, self.file, StreamTarget::ManagerMedia(self.manager_id()), (0, 0), |stream| {
            save::strings(stream, 7, save)
        })
    }
    fn messages(&mut self, save: bool) -> i32 {
        let mid = self.manager_id();
        let mut count = 0;
        let mut result = if save {
            count = self.inspect(|w| w.scenario().manager(mid).map_or(0, |mgr| mgr.messages.len() as u32));
            self.write_ulong(count)
        } else {
            let r = self.read_ulong(&mut count);
            self.update(|w| {
                if let Some(mgr) = w.scenario_mut().manager_mut(mid) {
                    mgr.messages.resize(count as usize);
                }
            });
            r
        };
        for index in 0..count {
            if result != 0 {
                break;
            }
            result = manager_message_io(self.owner, mid, index as usize, self.file, (self.major, self.minor), save);
        }
        result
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
    pub fn list_replace(&mut self) {
        if self.r != 0 {
            return;
        }
        let mut count: u32 = 0;
        self.r = self.s.read_ulong(&mut count);
        if self.r != 0 {
            return;
        }
        self.s.list_clear();
        let mut i: u32 = 0;
        while i < count {
            let mut value: u32 = 0;
            self.r = self.s.read_ulong(&mut value);
            if self.r != 0 {
                break;
            }
            self.s.list_push(value);
            i += 1;
        }
    }
    /// A list written as the effect's and the object's: its count, then each element until a write fails.
    pub fn put_list(&mut self) {
        if self.r != 0 {
            return;
        }
        let count = self.s.list_count();
        self.r = self.s.write_ulong(count);
        if self.r != 0 {
            return;
        }
        let mut i: u32 = 0;
        while i < count {
            let value = self.s.list_at(i);
            self.r = self.s.write_ulong(value);
            if self.r != 0 {
                break;
            }
            i += 1;
        }
    }
}

/// TEST ONLY: a stream over bytes, the file's fixed widths (4-byte `long`s, 1-byte `bool`s, a string as its 4-byte
/// size with the NUL and its bytes), the string slots and one id list; a read past the end fails (9) and leaves the
/// value.
#[cfg(test)]
#[derive(Default)]
pub struct Bytes {
    pub data: Vec<u8>,
    pub at: usize,
    pub strings: Vec<Vec<u8>>,
    pub ids: Vec<u32>,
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
    fn list_clear(&mut self) {
        self.ids.clear();
    }
    fn list_push(&mut self, value: u32) {
        self.ids.push(value);
    }
    fn list_count(&mut self) -> u32 {
        self.ids.len() as u32
    }
    fn list_at(&mut self, index: u32) -> u32 {
        self.ids[index as usize]
    }
    fn entry_set(&mut self, slot: TriggerList, index: u32, entry: EeScenarioEntry) {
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
    fn file_scalars_keep_the_saved_bytes_and_bypass_record_dispatch() {
        use ee_base::fs::{spec::EeFsMemFileObj, EeFsMemFile};
        let owner = crate::scenario::world_views::TestOwner::new();
        let mut memory = EeFsMemFileObj::new(EeFsMemFile::new(1000, true, 1));
        let file = CppFile(std::ptr::from_mut(&mut memory).cast());
        let mid = owner.update(|w| w.scenario_mut().new_manager());
        let mut stream = EeScenarioStream::for_manager_with_owner(Some(&owner), file, mid, (1, 0));
        assert_eq!(stream.write_ulong(0x81234567), 0);
        assert_eq!(stream.write_long(-2), 0);
        assert_eq!(stream.write_float(1.25), 0);
        assert_eq!(stream.write_bool(true), 0);
        assert_eq!(stream.write_bool(false), 0);
        assert_eq!(
            memory.state().contents(),
            &[0x67, 0x45, 0x23, 0x81, 0xfe, 0xff, 0xff, 0xff, 0, 0, 0xa0, 0x3f, 1, 0]
        );
        assert_eq!(stream.file.set_position(0, 0, false), 0);
        let (mut u, mut i, mut f, mut flag) = (0, 0, 0., false);
        assert_eq!(stream.read_ulong(&mut u), 0);
        assert_eq!(stream.read_long(&mut i), 0);
        assert_eq!(stream.read_float(&mut f), 0);
        assert_eq!((u, i, f), (0x81234567, -2, 1.25));
        assert_eq!(stream.read_bool(&mut flag), 0);
        assert!(flag);
        assert_eq!(stream.read_bool(&mut flag), 0);
        assert!(!flag);
        assert_ne!(stream.read_long(&mut i), 0);
        owner.update(|w| w.scenario_mut().remove_manager(mid));
    }

    fn scenario_file(
        test: impl FnOnce(&crate::scenario::world_views::TestOwner, &mut EeScenarioStream<'_>, ScenarioManagerId),
    ) {
        use ee_base::fs::{spec::EeFsMemFileObj, EeFsMemFile};
        let owner = crate::scenario::world_views::TestOwner::new();
        let mut memory = EeFsMemFileObj::new(EeFsMemFile::new(1024, true, 1));
        let file = CppFile(std::ptr::from_mut(&mut memory).cast());
        let mid = owner.update(|w| w.scenario_mut().new_manager());
        test(&owner, &mut EeScenarioStream::for_manager_with_owner(Some(&owner), file, mid, (1, 300)), mid);
        owner.update(|w| w.scenario_mut().remove_manager(mid));
    }

    #[test]
    fn media_uses_all_seven_strings_in_save_order() {
        scenario_file(|owner, s, mid| {
            owner.update(|w| {
                let mgr = w.scenario_mut().manager_mut(mid).unwrap();
                mgr.media_strings.mAftermath.assign_str("A");
                mgr.media_strings.mHints.assign_str("H");
                mgr.media_strings.mMapFile.assign_str("X");
            });
            assert_eq!(s.media(true), 0);
            let mut expected = vec![2, 0, 0, 0, b'A', 0, 2, 0, 0, 0, b'H', 0];
            expected.extend([1, 0, 0, 0, 0].repeat(4));
            expected.extend([2, 0, 0, 0, b'X', 0]);
            assert_eq!(s.file.set_position(0, 0, false), 0);
            let mut read = vec![0; expected.len()];
            assert_eq!(s.file.read_bytes(&mut read).0, 0);
            assert_eq!(read, expected);
            // Standalone campaign media uses the same bytes as a manager record.
            let mut media = super::super::elements::EESMMediaStrings::new();
            assert_eq!(s.file.set_position(0, 0, false), 0);
            assert_eq!(media_io(&mut media, s.file, false), 0);
            assert_eq!(media.mAftermath.bytes(), b"A");
            assert_eq!(media.mHints.bytes(), b"H");
            assert_eq!(media.mMapFile.bytes(), b"X");
            media.destroy();
            owner.update(|w| w.scenario_mut().manager_mut(mid).unwrap().media_strings.mHints.assign_str("changed"));
            assert_eq!(s.file.set_position(0, 0, false), 0);
            assert_eq!(s.media(false), 0);
            owner.inspect(|w| assert_eq!(w.scenario().manager(mid).unwrap().media_strings.mHints.bytes(), b"H"));
        });
    }

    #[test]
    fn elements_keep_valid_triggers_and_drop_object_zero_and_scenario_pending() {
        use ScenarioElementKind::*;
        for (kind, scenario, keep) in
            [(Triggers, true, true), (Conditions, false, false), (Pending, true, false), (Pending, false, true)]
        {
            scenario_file(|owner, s, _| {
                let id = owner.update(|w| {
                    let store = w.scenario_mut();
                    let id = store.new_element(kind);
                    if kind == Conditions {
                        let c = store.element_mut(id).unwrap().as_condition_mut().unwrap();
                        c.mFields.mType = super::super::ids::EE_SCENARIO_SM_CONDITION_OBJECT as u32;
                        c.mFields.mObjectIndex = 0;
                    } else if kind == Triggers {
                        use super::super::trigger_members::TriggerList;
                        {
                            let t = store.element_mut(id).unwrap().as_trigger_mut().unwrap();
                            t.mName.assign_str("start");
                            t.mText.assign_str("objective");
                            t.mFields.mID = 37;
                        }
                        let mut entries = store.trigger_entries(id);
                        entries.set_condition(0, true, 8);
                        entries.set_operator(TriggerList::Effects, 0, 1);
                        entries.set_effect(1, u32::MAX, 17);
                    }
                    id
                });
                assert_eq!(record_io_for(Some(owner), kind, id, s.file, (s.major, s.minor), true), 0);
                owner.update(|w| w.scenario_mut().remove_element(id));
                assert_eq!(s.file.set_position(0, 0, false), 0);
                assert_eq!(store::during_load_for(owner, scenario, || s.element_load(kind)), 0);
                assert_eq!(s.element_count(kind), u32::from(keep));
                if kind == Triggers {
                    let mid = s.manager_id();
                    owner.inspect(|world| {
                        let store = world.scenario();
                        let loaded = store.manager(mid).unwrap().lists.list(kind)[0];
                        use super::super::trigger_members::TriggerList;
                        let tr = store.element(loaded).unwrap().as_trigger().unwrap();
                        assert_eq!(tr.mName.bytes(), b"start");
                        assert_eq!(tr.mText.bytes(), b"objective");
                        assert_eq!(tr.mFields.mID, 37);
                        assert_eq!(
                            store.trigger_entry(loaded, TriggerList::Conditions, 0),
                            EeScenarioEntry { first: 1, value: 8, op: 0 }
                        );
                        assert_eq!(
                            store.trigger_entry(loaded, TriggerList::Effects, 1),
                            EeScenarioEntry { first: u32::MAX, value: 17, op: 0 }
                        );
                    });
                }
                assert_ne!(s.element_load(kind), 0);
                assert_eq!(s.element_count(kind), u32::from(keep));
            });
        }
    }

    #[test]
    fn messages_resize_first_then_stop_at_an_incomplete_record() {
        scenario_file(|owner, s, mid| {
            owner.update(|w| {
                let m = w.scenario_mut().manager_mut(mid).unwrap();
                m.messages.resize(1);
                let msg = &mut m.messages.as_mut_slice()[0];
                msg.mText.assign_str("dialog");
                msg.mFields.mUnitType = 97;
                msg.mFields.mIsCinematic = true;
            });
            assert_eq!(s.messages(true), 0);
            assert_eq!(s.file.set_position(0, 0, false), 0);
            // A three-message count followed by only the first complete record.
            assert_eq!(s.write_ulong(3), 0);
            assert_eq!(s.file.set_position(0, 0, false), 0);
            owner.update(|w| w.scenario_mut().manager_mut(mid).unwrap().messages.resize(0));
            assert_ne!(s.messages(false), 0);
            owner.inspect(|w| {
                let msgs = w.scenario().manager(mid).unwrap().messages.as_slice();
                assert_eq!(msgs.len(), 3);
                assert_eq!(msgs[0].mText.bytes(), b"dialog");
                assert_eq!(msgs[0].mFields.mUnitType, 97);
                assert!(msgs[0].mFields.mIsCinematic);
                assert_eq!(msgs[2].mFields.mScrollSpeed, -1);
            });
        });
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
        b.ids = vec![5, 6, 0xffff_ffff];
        let mut s = Seq::new(&mut b);
        s.put_list();
        assert_eq!(s.r, 0);
        let data = b.data.clone();
        assert_eq!(data.len(), 16);
        let mut r = Bytes::over(data[..12].to_vec());
        r.ids = vec![1, 2, 3, 4];
        let mut s = Seq::new(&mut r);
        s.list_replace();
        assert_eq!(s.r, 9);
        assert_eq!(r.ids, vec![5, 6]);
    }
}
