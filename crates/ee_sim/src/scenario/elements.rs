//! The scenario elements as Rust records (scenario/RTS round 4; were the C++ classes of ee/EESMCondition.h and its
//! siblings): each record its numbers record first (so every cast of an element's address to its `*Fields` record
//! stays valid), then its strings (C++ `UWideString` handles over Rust-owned records: xtask split.rs `CPP_VALUES`)
//! and its id or tile lists (Rust-owned arrays). Rust makes and frees them ([`new`], [`free`]); the C++ reads the
//! members in place through `rust/sim/records.h`.

#![allow(non_snake_case)]

use std::ffi::c_void;

use crate::ids::{ScenarioCondEntryId, ScenarioEffEntryId};
use crate::scenario::area_fields::{EeScenarioAreaFields, EeScenarioAreaPoint};
use crate::scenario::fields::{
    condition_defaults, effect_defaults, object_defaults, EeScenarioConditionFields, EeScenarioEffectFields,
    EeScenarioMessageFields, EeScenarioObjectFields, EeScenarioTriggerFields,
};
use crate::scenario::lists::{
    EE_SCENARIO_LIST_AREAS, EE_SCENARIO_LIST_CONDITIONS, EE_SCENARIO_LIST_EFFECTS, EE_SCENARIO_LIST_OBJECTS,
    EE_SCENARIO_LIST_PENDING, EE_SCENARIO_LIST_TRIGGERS,
};
use crate::scenario::manager::EeScenarioUnitClassMedia;
use crate::units::player_objects::UWideStringHandle;
use crate::world::unit_arrays::VecMember;

/// `UWideString()`.
fn wide() -> UWideStringHandle {
    UWideStringHandle::new()
}

/// Safe wrapper for assigning one live `UWideStringHandle` to another.
pub(crate) fn assign_wide(dst: &mut UWideStringHandle, src: &UWideStringHandle) {
    dst.assign(src);
}

/// Safe wrapper for clearing a live `UWideStringHandle`.
#[cfg(not(test))]
pub(crate) fn clear_wide(dst: &mut UWideStringHandle) {
    dst.clear();
}

/// Safe wrapper for freeing a Rust-owned `UWideStringHandle` (idempotent: sets handle to null).
pub(crate) fn free_wide(dst: &mut UWideStringHandle) {
    let mut obj = dst.as_obj();
    // SAFETY: `dst` is a live Rust-owned `UWideStringHandle`; `free` nulls the underlying pointer.
    unsafe { obj.free() };
    *dst = UWideStringHandle::null();
}

/// One trigger condition of the scenario (`EESMCondition`; the original's sizeof 0x88): its numbers, its name, text
/// and chat text (the editor's condition screen, the Chat Contains test).
#[repr(C)]
#[derive(Debug)]
pub struct EESMCondition {
    pub mFields: EeScenarioConditionFields,
    /// the condition screen's name edit box
    pub mName: UWideStringHandle,
    /// the condition screen's text edit box
    pub mText: UWideStringHandle,
    /// EESETSCTChatMessage's chat text
    pub mChatText: UWideStringHandle,
}

impl EESMCondition {
    /// The constructor's: a player-attribute condition with default players, attribute and operator, and no trigger
    /// or time tests (fields.rs [`condition_defaults`]), the strings empty.
    pub fn new() -> Self {
        EESMCondition { mFields: condition_defaults(), mName: wide(), mText: wide(), mChatText: wide() }
    }
    /// Frees the condition's owned strings.
    pub fn destroy(&mut self) {
        free_wide(&mut self.mName);
        free_wide(&mut self.mText);
        free_wide(&mut self.mChatText);
    }
}

impl Default for EESMCondition {
    fn default() -> Self {
        Self::new()
    }
}

/// An area's tile cache (`std::vector<U2DPoint<long>>` until scenario/RTS round 4): a Rust-owned array, grown
/// through a `Vec` made of its parts ([`VecMember`]).
#[derive(Debug)]
pub struct EeScenarioAreaTiles {
    pub items: Vec<EeScenarioAreaPoint>,
}

crate::vec_member!(EeScenarioAreaTiles, EeScenarioAreaPoint);

fn empty_tiles() -> EeScenarioAreaTiles {
    EeScenarioAreaTiles { items: Vec::new() }
}

/// One scenario area (`EESMArea`): its numbers (the anchor, the rectangle, the cached centre tile, the select mode,
/// the tile time, the id, the two flags), its name and text, and its tile cache.
#[repr(C)]
#[derive(Debug)]
pub struct EESMArea {
    pub mFields: EeScenarioAreaFields,
    /// the area screen's name
    pub mName: UWideStringHandle,
    /// the area screen's text
    pub mText: UWideStringHandle,
    /// the tile cache (`GetTiles`, rebuilt when empty or unread for 3000 ticks)
    pub mTiles: EeScenarioAreaTiles,
}

impl EESMArea {
    /// The constructor's: an unnamed rectangle-mode area with no rectangle or anchor and no cached centre tile.
    pub fn new() -> Self {
        EESMArea { mFields: EeScenarioAreaFields::defaults(), mName: wide(), mText: wide(), mTiles: empty_tiles() }
    }
    /// Frees the area's owned strings and tile cache.
    pub fn destroy(&mut self) {
        free_wide(&mut self.mName);
        free_wide(&mut self.mText);
        self.mTiles.free();
    }
}

impl Default for EESMArea {
    fn default() -> Self {
        Self::new()
    }
}

/// An object's unit ids (`std::vector<unsigned long>` until scenario/RTS round 4): a Rust-owned array.
#[derive(Debug)]
pub struct EeScenarioObjectUnits {
    pub items: Vec<u32>,
}

crate::vec_member!(EeScenarioObjectUnits, u32);

/// One trigger effect of the scenario (`EESMEffect`; the original's sizeof 0x194): its numbers, its object list
/// (the ids of the scenario objects it acts on), and its nine strings (`mS3C` is neither saved, copied nor reset).
#[repr(C)]
#[derive(Debug)]
pub struct EESMEffect {
    pub mFields: EeScenarioEffectFields,
    /// the object ids (Load/Save: unsigned long elements)
    pub mObjects: EeScenarioObjectUnits,
    pub mName: UWideStringHandle,
    pub mText: UWideStringHandle,
    pub mS3C: UWideStringHandle,
    pub mMessage: UWideStringHandle,
    pub mS64: UWideStringHandle,
    pub mS78: UWideStringHandle,
    pub mNewName: UWideStringHandle,
    pub mFileName: UWideStringHandle,
    pub mDescription: UWideStringHandle,
}

impl EESMEffect {
    /// The constructor's (`Reset`): the eight texts set to "", the default numbers, no objects.
    pub fn new() -> Self {
        let empty = || UWideStringHandle::from_bytes(b"");
        EESMEffect {
            mFields: effect_defaults(),
            mObjects: EeScenarioObjectUnits { items: Vec::new() },
            mName: empty(),
            mText: empty(),
            mS3C: wide(),
            mMessage: empty(),
            mS64: empty(),
            mS78: empty(),
            mNewName: empty(),
            mFileName: empty(),
            mDescription: empty(),
        }
    }
    /// The eight texts Reset, Copy, Load and Save touch, in the save's order (name, text, message, s64, s78, new
    /// name, file name, description).
    pub fn texts(&mut self) -> [&mut UWideStringHandle; 8] {
        [
            &mut self.mName,
            &mut self.mText,
            &mut self.mMessage,
            &mut self.mS64,
            &mut self.mS78,
            &mut self.mNewName,
            &mut self.mFileName,
            &mut self.mDescription,
        ]
    }
    /// Frees the effect's owned strings and object id list.
    pub fn destroy(&mut self) {
        for s in self.texts() {
            free_wide(s);
        }
        free_wide(&mut self.mS3C);
        self.mObjects.free();
    }
    /// `Copy(*from)` on two distinct live effects: the eight texts, the numbers and the object list.
    pub fn copy_from(&mut self, from: &EESMEffect) {
        let sources = [
            &from.mName,
            &from.mText,
            &from.mMessage,
            &from.mS64,
            &from.mS78,
            &from.mNewName,
            &from.mFileName,
            &from.mDescription,
        ];
        for (d, s) in self.texts().into_iter().zip(sources) {
            assign_wide(d, s);
        }
        self.mFields = from.mFields;
        self.mObjects.assign(from.mObjects.as_slice());
    }
}

impl Default for EESMEffect {
    fn default() -> Self {
        Self::new()
    }
}

/// A trigger's condition entries (`std::vector<EESMTConditionWrapper*>` until scenario/RTS round 4): generational
/// ids into [`crate::scenario::store::ScenarioStore`].
#[derive(Debug)]
pub struct EeScenarioConditionEntries {
    pub items: Vec<ScenarioCondEntryId>,
}

crate::vec_member!(EeScenarioConditionEntries, ScenarioCondEntryId);

/// A trigger's effect entries (`std::vector<EESMTEffectWrapper*>` until scenario/RTS round 4): generational ids
/// into [`crate::scenario::store::ScenarioStore`].
#[derive(Debug)]
pub struct EeScenarioEffectEntries {
    pub items: Vec<ScenarioEffEntryId>,
}

crate::vec_member!(EeScenarioEffectEntries, ScenarioEffEntryId);

/// One trigger of the scenario (`EESMTrigger`): its numbers, its name and text, and its condition and effect entries
/// (trigger_members.rs works on them).
#[repr(C)]
#[derive(Debug)]
pub struct EESMTrigger {
    pub mFields: EeScenarioTriggerFields,
    pub mName: UWideStringHandle,
    pub mText: UWideStringHandle,
    pub mConditions: EeScenarioConditionEntries,
    pub mEffects: EeScenarioEffectEntries,
}

impl EESMTrigger {
    /// An enabled, non-looping trigger with empty texts and empty entry lists (`ScenarioStore::new_element` adds
    /// the constructor's initial condition and effect entries).
    pub fn new_empty() -> Self {
        EESMTrigger {
            mFields: EeScenarioTriggerFields { mIsOn: true, ..EeScenarioTriggerFields::default() },
            mName: wide(),
            mText: wide(),
            mConditions: EeScenarioConditionEntries { items: Vec::new() },
            mEffects: EeScenarioEffectEntries { items: Vec::new() },
        }
    }
    /// Frees the trigger's owned strings and entry id vectors (the store removes the entry records).
    pub fn destroy(&mut self) {
        free_wide(&mut self.mName);
        free_wide(&mut self.mText);
        self.mConditions.free();
        self.mEffects.free();
    }
}

/// `IDS_NONE` (Language.rc "<NONE>"): a new object's name.
const IDS_NONE: u16 = 13001;

/// One scenario object (`EESMObject`; the original's sizeof 0x84): its numbers (the filters, the parent, the id
/// `mL64`), its name and its unit ids.
#[repr(C)]
#[derive(Debug)]
pub struct EESMObject {
    pub mFields: EeScenarioObjectFields,
    /// the object's name (the constructor's: the language's "<NONE>")
    pub mName: UWideStringHandle,
    /// the unit ids (Load reads them as unsigned long)
    pub mUnits: EeScenarioObjectUnits,
}

impl EESMObject {
    /// The constructor's: named None, picks units on the map, owned by and selected by player 7, no filters
    /// (fields.rs [`object_defaults`]).
    pub fn new() -> Self {
        let name = ee_base::util::strings::resource_string_for_get(IDS_NONE).unwrap_or_default();
        EESMObject {
            mFields: object_defaults(),
            mName: UWideStringHandle::from_bytes(&name),
            mUnits: EeScenarioObjectUnits { items: Vec::new() },
        }
    }
    /// Frees the object's owned string and unit id list.
    pub fn destroy(&mut self) {
        free_wide(&mut self.mName);
        self.mUnits.free();
    }
}

impl Default for EESMObject {
    fn default() -> Self {
        Self::new()
    }
}

/// One dialog message of the scenario (`EESMDialogMessage`; the original's 0x40-byte element of the manager's
/// `mMessages`): its numbers (scroll speed, unit type, duration, unit id, cinematic flag), its text and its sound.
#[repr(C)]
#[derive(Debug)]
pub struct EESMDialogMessage {
    pub mFields: EeScenarioMessageFields,
    pub mText: UWideStringHandle,
    pub mSound: UWideStringHandle,
}

impl EESMDialogMessage {
    /// The constructor's: no unit or duration, no camera move (scroll speed -1), not for a cinematic.
    pub fn new() -> EESMDialogMessage {
        EESMDialogMessage { mFields: EeScenarioMessageFields::default(), mText: wide(), mSound: wide() }
    }
    /// The copy constructor's (member-wise: the strings copied).
    pub fn clone_of(&self) -> EESMDialogMessage {
        let copy = |s: &UWideStringHandle| s.clone_handle();
        EESMDialogMessage { mFields: self.mFields, mText: copy(&self.mText), mSound: copy(&self.mSound) }
    }
    /// The strings in the save's order (text, sound).
    pub fn strings(&mut self) -> Vec<*mut c_void> {
        [&mut self.mText, &mut self.mSound].map(|s| core::ptr::from_mut(s).cast()).to_vec()
    }
    /// The destructor's: the strings freed (the record itself is its owner's).
    pub fn destroy(&mut self) {
        free_wide(&mut self.mText);
        free_wide(&mut self.mSound);
    }
}

impl Default for EESMDialogMessage {
    fn default() -> Self {
        Self::new()
    }
}

/// `new EESMDialogMessage(*m)` (the UI's posted copy, freed by [`ee_scenario_message_free`]).
pub fn ee_scenario_message_clone(m: &EESMDialogMessage) -> *mut EESMDialogMessage {
    Box::into_raw(Box::new(m.clone_of()))
}

/// `delete m` of a message [`ee_scenario_message_clone`] made (0: nothing).
pub fn ee_scenario_message_free(m: usize) {
    if m == 0 {
        return;
    }
    // SAFETY: `m` was boxed by `ee_scenario_message_clone`, not used again
    let mut b = unsafe { Box::from_raw(core::ptr::with_exposed_provenance_mut::<EESMDialogMessage>(m)) };
    b.destroy();
}

/// The manager's dialog messages (`std::vector<EESMDialogMessage>` until scenario/RTS round 4), by value: a
/// Rust-owned array (zeroed by the manager's constructor, freed by [`ee_scenario_messages_free`]).
#[derive(Debug)]
pub struct EeScenarioMessages {
    pub items: Vec<EESMDialogMessage>,
}

crate::vec_member!(EeScenarioMessages, EESMDialogMessage);

impl EeScenarioMessages {
    /// `f` on the messages as a `Vec` (its storage kept or handed back; the elements are moved, never dropped).
    pub fn with<R>(&mut self, f: impl FnOnce(&mut Vec<EESMDialogMessage>) -> R) -> R {
        VecMember::with(self, f)
    }
    /// The messages.
    pub fn as_mut_slice(&mut self) -> &mut [EESMDialogMessage] {
        VecMember::as_mut_slice(self)
    }
    /// `resize(n)`: new messages default, the dropped ones destroyed.
    pub fn resize(&mut self, n: usize) {
        self.with(|v| {
            for mut m in v.drain(n.min(v.len())..) {
                m.destroy();
            }
            v.resize_with(n, EESMDialogMessage::new);
        });
    }
    /// `erase(begin() + i)`.
    pub fn erase(&mut self, i: usize) {
        let mut m = self.with(|v| v.remove(i));
        m.destroy();
    }
    /// `push_back(m)` (a copy).
    pub fn push_copy(&mut self, m: &EESMDialogMessage) {
        let copy = m.clone_of();
        self.with(|v| v.push(copy));
    }
    /// Every message destroyed and the storage freed.
    pub fn free(&mut self) {
        self.resize(0);
        self.with(|v| *v = Vec::new());
    }
}

/// The manager's unit classes whose media the scenario loaded (`std::vector<EESMUnitClassMedia>` until scenario/RTS
/// round 4): a Rust-owned array.
#[derive(Debug)]
pub struct EeScenarioMediaList {
    pub items: Vec<EeScenarioUnitClassMedia>,
}

crate::vec_member!(EeScenarioMediaList, EeScenarioUnitClassMedia);

/// A list of strings (`std::vector<UWideString>` until scenario/RTS round 4): a Rust-owned array of Rust-made
/// string handles.
#[derive(Debug)]
pub struct EeScenarioStrings {
    pub items: Vec<UWideStringHandle>,
}

crate::vec_member!(EeScenarioStrings, UWideStringHandle);

impl EeScenarioStrings {
    /// The strings.
    pub fn as_slice(&self) -> &[UWideStringHandle] {
        VecMember::as_slice(self)
    }
    /// `push_back(UWideString(text))`.
    pub fn push(&mut self, text: &[u8]) {
        let s = UWideStringHandle::from_bytes(text);
        VecMember::with(self, |v| v.push(s));
    }
    /// `clear()` (every string freed; the storage kept).
    pub fn clear(&mut self) {
        VecMember::with(self, |v| {
            for mut s in v.drain(..) {
                free_wide(&mut s);
            }
        });
    }
    /// The strings and the storage freed.
    pub fn free(&mut self) {
        self.clear();
        VecMember::with(self, |v| *v = Vec::new());
    }
}

/// The scenario manager's strings and lists (were `EEScenarioManager`'s members until scenario/RTS round 4): the
/// export file name and the last chat line (C++-made `UWideString`s: the manager's member constructs and destroys
/// them), the unit classes whose media `Prepare` loaded, the trigger text import's errors (Rust arrays, freed by
/// [`EeScenarioManagerData::free`]).
#[derive(Debug)]
pub struct EeScenarioManagerData {
    /// the editor's trigger text file name (the manager's save, string 0)
    pub mExportFileName: UWideStringHandle,
    /// the last chat line (the Chat Contains condition's; the manager's save, string 1)
    pub mLastChatText: UWideStringHandle,
    pub mUnitClassMedia: EeScenarioMediaList,
    pub mImportErrors: EeScenarioStrings,
}

impl EeScenarioManagerData {
    /// The two Rust arrays freed (the strings are owned by the manager).
    pub fn free(&mut self) {
        self.mUnitClassMedia.free();
        self.mImportErrors.free();
    }
}

/// A scenario's seven media strings (`EESMMediaStrings`, ee/EESMMediaStrings.h until scenario/RTS round 5; the
/// original's sizeof 0x8c, at `EEPSaveGameHeader` +0x438): C++-made `UWideString`s (the owning class's member
/// constructs, copies and destroys them), read in place by the scenario manager, the save game header, the
/// scenario briefing form and the editor's instructions tab.
#[repr(C)]
#[derive(Debug)]
pub struct EESMMediaStrings {
    pub mAftermath: UWideStringHandle,
    pub mHints: UWideStringHandle,
    pub mHistory: UWideStringHandle,
    pub mMovieFile: UWideStringHandle,
    pub mSoundFile: UWideStringHandle,
    pub mInstructions: UWideStringHandle,
    pub mMapFile: UWideStringHandle,
}

impl EESMMediaStrings {
    /// Creates seven empty `UWideString` handles.
    pub fn new() -> Self {
        EESMMediaStrings {
            mAftermath: wide(),
            mHints: wide(),
            mHistory: wide(),
            mMovieFile: wide(),
            mSoundFile: wide(),
            mInstructions: wide(),
            mMapFile: wide(),
        }
    }
    /// Frees all seven owned `UWideString` handles.
    pub fn destroy(&mut self) {
        free_wide(&mut self.mAftermath);
        free_wide(&mut self.mHints);
        free_wide(&mut self.mHistory);
        free_wide(&mut self.mMovieFile);
        free_wide(&mut self.mSoundFile);
        free_wide(&mut self.mInstructions);
        free_wide(&mut self.mMapFile);
    }
    /// All seven strings as an immutable slice in save order.
    pub fn as_array(&self) -> [&UWideStringHandle; 7] {
        [
            &self.mAftermath,
            &self.mHints,
            &self.mHistory,
            &self.mMovieFile,
            &self.mSoundFile,
            &self.mInstructions,
            &self.mMapFile,
        ]
    }
    /// String `k` in the save's order (aftermath, hints, history, movie, sound, instructions, map: the original's
    /// `sStrings`; past the end: the map).
    pub fn string(&mut self, k: usize) -> &mut UWideStringHandle {
        match k {
            0 => &mut self.mAftermath,
            1 => &mut self.mHints,
            2 => &mut self.mHistory,
            3 => &mut self.mMovieFile,
            4 => &mut self.mSoundFile,
            5 => &mut self.mInstructions,
            _ => &mut self.mMapFile,
        }
    }
    /// The trigger text file's section `k` (the original's `GetSection`: 0 the hints, 1 the aftermath, 2 the
    /// history, else the instructions).
    pub fn section(&mut self, k: usize) -> &mut UWideStringHandle {
        match k {
            0 => &mut self.mHints,
            1 => &mut self.mAftermath,
            2 => &mut self.mHistory,
            _ => &mut self.mInstructions,
        }
    }
}

impl Default for EESMMediaStrings {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `kind` names a list of elements (`EE_SCENARIO_LIST_*`: every element is a Rust record).
pub fn is_record(kind: u32) -> bool {
    matches!(
        kind,
        EE_SCENARIO_LIST_TRIGGERS
            | EE_SCENARIO_LIST_CONDITIONS
            | EE_SCENARIO_LIST_AREAS
            | EE_SCENARIO_LIST_OBJECTS
            | EE_SCENARIO_LIST_EFFECTS
            | EE_SCENARIO_LIST_PENDING
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};
    use crate::scenario::store::{self, ScenarioElement};

    fn with_new(list: u32, set_id: Option<u32>, f: impl FnOnce(&mut ScenarioElement)) {
        let id = store::new_element(list).expect("valid element kind");
        if let Some(v) = set_id {
            store::set_element_id(id, v);
        }
        store::with_element_mut(id, f).expect("live element");
        store::remove_element(id);
    }

    #[test]
    fn a_condition_starts_with_the_defaults_and_empty_strings() {
        with_new(EE_SCENARIO_LIST_CONDITIONS, Some(7), |e| {
            let c = e.as_condition_mut().unwrap();
            assert_eq!(c.mFields.mID, 7);
            c.mFields.mID = 0;
            assert_eq!(c.mFields, condition_defaults());
            assert!(c.mName.bytes_vec().is_empty() && c.mChatText.bytes_vec().is_empty());
        });
    }

    #[test]
    fn an_area_starts_unset_and_frees_its_tiles() {
        with_new(EE_SCENARIO_LIST_AREAS, None, |e| {
            let a = e.as_area_mut().unwrap();
            assert_eq!(a.mFields, EeScenarioAreaFields::defaults());
            a.mTiles.push(EeScenarioAreaPoint { mX: 3, mY: 4 });
            assert_eq!(a.mTiles.as_slice(), [EeScenarioAreaPoint { mX: 3, mY: 4 }]);
        });
    }

    #[test]
    fn an_object_is_named_none_and_frees_its_units() {
        with_new(EE_SCENARIO_LIST_OBJECTS, Some(9), |e| {
            let o = e.as_object_mut().unwrap();
            assert_eq!(o.mFields.mL64, 9);
            o.mFields.mL64 = 0;
            assert_eq!(o.mFields, object_defaults());
            assert_eq!(o.mName.bytes_vec(), b"<NONE>");
            o.mUnits.push(5);
            assert_eq!(o.mUnits.as_slice(), &[5_u32][..]);
        });
    }

    #[test]
    fn an_effect_resets_copies_and_frees() {
        let e_id = store::new_element(EE_SCENARIO_LIST_EFFECTS).unwrap();
        store::with_effect_mut(e_id, |e| {
            assert_eq!(e.mFields, effect_defaults());
            assert!(e.mName.bytes_vec().is_empty() && e.mObjects.is_empty());
            let mut boom = UWideStringHandle::from_bytes(b"boom.wav");
            assign_wide(&mut e.mFileName, &boom);
            free_wide(&mut boom);
            e.mFields.mObject = 3;
            e.mObjects.push(4);
        })
        .unwrap();
        let c_id = store::new_element(EE_SCENARIO_LIST_PENDING).unwrap();
        store::set_element_id(c_id, 6);
        store::with_two_elements(c_id, e_id, |dst, src| {
            dst.as_effect_mut().unwrap().copy_from(src.as_effect().unwrap());
        });
        store::with_effect_mut(c_id, |c| {
            assert_eq!((c.mFileName.bytes_vec().as_slice(), c.mFields.mObject), (&b"boom.wav"[..], 3));
            assert_eq!(c.mObjects.as_slice(), [4_u32]);
            c.mFields.mID = 6;
            assert_eq!(c.mFields.mID, 6);
        })
        .unwrap();
        store::remove_element(c_id);
        store::remove_element(e_id);
    }

    #[test]
    fn a_trigger_starts_with_one_entry_of_each_and_copies() {
        use crate::scenario::trigger_members::{member, EE_SCENARIO_TRM_COPY, EE_SCENARIO_TRM_SET_OPERATOR};
        let p = store::new_element(EE_SCENARIO_LIST_TRIGGERS).unwrap();
        let q = store::new_element(EE_SCENARIO_LIST_TRIGGERS).unwrap();
        store::with_trigger(p, |t| {
            assert!(t.mFields.mIsOn && !t.mFields.mIsLooping && t.mFields.mID == 0);
            assert_eq!((t.mConditions.len(), t.mEffects.len()), (1, 1));
        })
        .unwrap();
        // an operator on the last effect entry appends one
        let g = &mut crate::scenario::trigger_members::GameTrHost;
        member(g, p.to_raw() as i64, EE_SCENARIO_TRM_SET_OPERATOR, 1, 0, 1, 0);
        store::with_trigger_mut(p, |t| {
            assert_eq!(t.mEffects.len(), 2);
            let mut start = UWideStringHandle::from_bytes(b"Start");
            assign_wide(&mut t.mName, &start);
            free_wide(&mut start);
        })
        .unwrap();
        store::set_element_id(p, 5);
        member(g, q.to_raw() as i64, EE_SCENARIO_TRM_COPY, 0, p.to_raw() as i64, 0, 0);
        store::with_trigger(q, |c| {
            assert_eq!((c.mName.bytes_vec().as_slice(), c.mFields.mID, c.mEffects.len()), (&b"Start"[..], 5, 2));
            assert_eq!(store::eff_entry(c.mEffects.as_slice()[0]).unwrap().mOperator, 1);
        })
        .unwrap();
        store::with_trigger(p, |t| {
            assert_eq!(store::cond_entry(t.mConditions.as_slice()[0]).unwrap(), EeScenarioTConditionWrapper::default());
        })
        .unwrap();
        let _ = EeScenarioTEffectWrapper::default();
        store::remove_element(p);
        store::remove_element(q);
    }

    #[test]
    fn the_manager_s_lists_grow_and_free() {
        let mut d = EeScenarioManagerData {
            mExportFileName: wide(),
            mLastChatText: wide(),
            mUnitClassMedia: EeScenarioMediaList { items: Vec::new() },
            mImportErrors: EeScenarioStrings { items: Vec::new() },
        };
        d.mImportErrors.push(b"bad line");
        d.mUnitClassMedia.push(EeScenarioUnitClassMedia { mPlayer: 2, mUnitClass: 7 });
        assert_eq!(d.mImportErrors.as_slice()[0].bytes_vec(), b"bad line");
        d.mImportErrors.clear();
        assert_eq!((d.mImportErrors.len(), d.mUnitClassMedia.len()), (0, 1));
        d.free();
        free_wide(&mut d.mExportFileName);
        free_wide(&mut d.mLastChatText);
        assert!(d.mUnitClassMedia.items.capacity() == 0 && d.mImportErrors.items.capacity() == 0);
    }

    #[test]
    fn the_messages_grow_copy_erase_and_free() {
        let mut list = EeScenarioMessages { items: Vec::new() };
        list.resize(2);
        list.as_mut_slice()[1].mFields.mUnitID = 4;
        let mut second = list.as_mut_slice()[1].clone_of();
        list.push_copy(&second);
        list.erase(0);
        let ids: Vec<_> = list.as_mut_slice().iter().map(|m| (m.mFields.mUnitID, m.mFields.mScrollSpeed)).collect();
        assert_eq!(ids, [(4, -1), (4, -1)]);
        second.destroy();
        list.free();
        assert!(list.items.capacity() == 0 && list.is_empty());
    }
}
