//! Owned storage for scenario elements, trigger entries and dialog messages.
//!
//! Every scenario element (`EESMTrigger`, `EESMCondition`, `EESMArea`, `EESMObject`, `EESMEffect`), every trigger
//! condition/effect wrapper (`EeScenarioTConditionWrapper`, `EeScenarioTEffectWrapper`), and every temporary dialog
//! message (`EESMDialogMessage`) is owned by [`ScenarioStore`] in generational [`Arena`]s and named by typed ids
//! ([`ScenarioElementId`], [`ScenarioCondEntryId`], [`ScenarioEffEntryId`], [`ScenarioMessageId`]).
//!
//! Callers access the store in short [`with`] / [`with_mut`] windows (no host call back into `ee_game` while the
//! store is borrowed).

use crate::wide_text::WideText;

use crate::arena::Arena;
use crate::ids::{ScenarioCondEntryId, ScenarioEffEntryId, ScenarioElementId, ScenarioManagerId, ScenarioMessageId};
use crate::scenario::elements::{
    EESMArea, EESMCondition, EESMDialogMessage, EESMEffect, EESMMediaStrings, EESMObject, EESMTrigger,
    EeScenarioManagerData, EeScenarioMediaList, EeScenarioMessages, EeScenarioStrings,
};
use crate::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};
use crate::scenario::lists::{
    EE_SCENARIO_LIST_AREAS, EE_SCENARIO_LIST_CONDITIONS, EE_SCENARIO_LIST_EFFECTS, EE_SCENARIO_LIST_OBJECTS,
    EE_SCENARIO_LIST_PENDING, EE_SCENARIO_LIST_TRIGGERS,
};
use crate::scenario::manager::{EeScenarioLists, EeScenarioManagerFields, EeScenarioTimedQueue};

/// One scenario element owned by [`ScenarioStore`].
#[derive(Debug)]
pub enum ScenarioElement {
    Trigger(EESMTrigger),
    Condition(EESMCondition),
    Area(EESMArea),
    Object(EESMObject),
    Effect(Box<EESMEffect>),
}

impl ScenarioElement {
    pub fn as_trigger(&self) -> Option<&EESMTrigger> {
        match self {
            Self::Trigger(t) => Some(t),
            _ => None,
        }
    }
    pub fn as_trigger_mut(&mut self) -> Option<&mut EESMTrigger> {
        match self {
            Self::Trigger(t) => Some(t),
            _ => None,
        }
    }
    pub fn as_condition(&self) -> Option<&EESMCondition> {
        match self {
            Self::Condition(c) => Some(c),
            _ => None,
        }
    }
    pub fn as_condition_mut(&mut self) -> Option<&mut EESMCondition> {
        match self {
            Self::Condition(c) => Some(c),
            _ => None,
        }
    }
    pub fn as_area(&self) -> Option<&EESMArea> {
        match self {
            Self::Area(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_area_mut(&mut self) -> Option<&mut EESMArea> {
        match self {
            Self::Area(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_object(&self) -> Option<&EESMObject> {
        match self {
            Self::Object(o) => Some(o),
            _ => None,
        }
    }
    pub fn as_object_mut(&mut self) -> Option<&mut EESMObject> {
        match self {
            Self::Object(o) => Some(o),
            _ => None,
        }
    }
    pub fn as_effect(&self) -> Option<&EESMEffect> {
        match self {
            Self::Effect(e) => Some(e),
            _ => None,
        }
    }
    pub fn as_effect_mut(&mut self) -> Option<&mut EESMEffect> {
        match self {
            Self::Effect(e) => Some(e),
            _ => None,
        }
    }

    pub fn name(&self) -> &WideText {
        match self {
            Self::Trigger(t) => &t.mName,
            Self::Condition(c) => &c.mName,
            Self::Area(a) => &a.mName,
            Self::Object(o) => &o.mName,
            Self::Effect(e) => &e.mName,
        }
    }

    pub fn name_mut(&mut self) -> &mut WideText {
        match self {
            Self::Trigger(t) => &mut t.mName,
            Self::Condition(c) => &mut c.mName,
            Self::Area(a) => &mut a.mName,
            Self::Object(o) => &mut o.mName,
            Self::Effect(e) => &mut e.mName,
        }
    }

    pub fn id(&self) -> u32 {
        match self {
            Self::Trigger(t) => t.mFields.mID,
            Self::Condition(c) => c.mFields.mID,
            Self::Area(a) => a.mFields.mID,
            Self::Object(o) => o.mFields.mL64,
            Self::Effect(e) => e.mFields.mID,
        }
    }

    pub fn id_mut(&mut self) -> &mut u32 {
        match self {
            Self::Trigger(t) => &mut t.mFields.mID,
            Self::Condition(c) => &mut c.mFields.mID,
            Self::Area(a) => &mut a.mFields.mID,
            Self::Object(o) => &mut o.mFields.mL64,
            Self::Effect(e) => &mut e.mFields.mID,
        }
    }

    /// String `slot` in the save's order (condition: name/text/chat; area/trigger: name/text; object: name; effect:
    /// the eight saved texts).
    pub fn string_mut(&mut self, slot: u32) -> Option<&mut WideText> {
        match self {
            Self::Condition(c) => match slot {
                0 => Some(&mut c.mName),
                1 => Some(&mut c.mText),
                2 => Some(&mut c.mChatText),
                _ => None,
            },
            Self::Area(a) => match slot {
                0 => Some(&mut a.mName),
                1 => Some(&mut a.mText),
                _ => None,
            },
            Self::Object(o) => (slot == 0).then_some(&mut o.mName),
            Self::Effect(e) => e.texts().into_iter().nth(slot as usize),
            Self::Trigger(t) => match slot {
                0 => Some(&mut t.mName),
                1 => Some(&mut t.mText),
                _ => None,
            },
        }
    }

    /// The element's id list (`mUnits` for an object, `mObjects` for an effect).
    pub fn id_list_mut(&mut self) -> Option<&mut crate::scenario::elements::EeScenarioObjectUnits> {
        match self {
            Self::Object(o) => Some(&mut o.mUnits),
            Self::Effect(e) => Some(&mut e.mObjects),
            _ => None,
        }
    }

    /// Frees the element's owned `EeUWideStringObj` handles and vectors.
    pub fn destroy(&mut self) {
        match self {
            Self::Trigger(t) => t.destroy(),
            Self::Condition(c) => c.destroy(),
            Self::Area(a) => a.destroy(),
            Self::Object(o) => o.destroy(),
            Self::Effect(e) => e.destroy(),
        }
    }
}

/// The cinematic's saved camera key (`EEScenarioManager::mK008`, an `EECameraKey`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScenarioCameraKey {
    pub view_turn: ee_base::math::types::GeTransformation,
    pub offset_turn: ee_base::math::types::GeTransformation,
    pub offset: ee_base::math::types::Ge3DPoint,
    pub focus: ee_base::math::types::Ge3DPoint,
    pub wait: f32,
    pub rate: f32,
    pub changed: bool,
}

impl Default for ScenarioCameraKey {
    fn default() -> Self {
        Self {
            view_turn: ee_base::math::types::GeTransformation::IDENTITY,
            offset_turn: ee_base::math::types::GeTransformation::IDENTITY,
            offset: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
            focus: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
            wait: 0.0,
            rate: 0.0,
            changed: false,
        }
    }
}

/// One scenario manager (`EEScenarioManager`) owned by [`ScenarioStore`].
#[derive(Debug)]
pub struct ScenarioManager {
    pub fields: EeScenarioManagerFields,
    pub camera_key: ScenarioCameraKey,
    pub lists: EeScenarioLists,
    pub timed: EeScenarioTimedQueue,
    pub data: EeScenarioManagerData,
    pub messages: EeScenarioMessages,
    pub media_strings: EESMMediaStrings,
}

impl ScenarioManager {
    pub fn new() -> Self {
        Self {
            fields: EeScenarioManagerFields::default(),
            camera_key: ScenarioCameraKey::default(),
            lists: EeScenarioLists::default(),
            timed: EeScenarioTimedQueue::default(),
            data: EeScenarioManagerData {
                mExportFileName: WideText::new(),
                mLastChatText: WideText::new(),
                mUnitClassMedia: EeScenarioMediaList { items: Vec::new() },
                mImportErrors: EeScenarioStrings { items: Vec::new() },
            },
            messages: EeScenarioMessages { items: Vec::new() },
            media_strings: EESMMediaStrings::new(),
        }
    }

    /// Frees the manager's owned strings, messages, and media/error lists.
    pub fn destroy(&mut self) {
        self.messages.free();
        self.data.free();
        crate::scenario::elements::free_wide(&mut self.data.mExportFileName);
        crate::scenario::elements::free_wide(&mut self.data.mLastChatText);
        self.media_strings.destroy();
    }
}

impl Default for ScenarioManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Generational arena storage for scenario managers, elements, trigger wrappers, and dialog messages.
#[derive(Debug, Default)]
pub struct ScenarioStore {
    /// Set for the duration of a scenario file load, including unit restores.
    loading_scenario: bool,
    capture: super::sm_capture::CaptureSession,
    managers: Arena<ScenarioManagerId, ScenarioManager>,
    elements: Arena<ScenarioElementId, ScenarioElement>,
    cond_entries: Arena<ScenarioCondEntryId, EeScenarioTConditionWrapper>,
    eff_entries: Arena<ScenarioEffEntryId, EeScenarioTEffectWrapper>,
    messages: Arena<ScenarioMessageId, EESMDialogMessage>,
}

impl ScenarioStore {
    pub fn loading_scenario(&self) -> bool {
        self.loading_scenario
    }

    pub fn capture_mut(&mut self) -> &mut super::sm_capture::CaptureSession {
        &mut self.capture
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_manager(&mut self) -> ScenarioManagerId {
        self.managers.insert(ScenarioManager::new())
    }

    pub fn remove_manager(&mut self, id: ScenarioManagerId) {
        if let Some(mut m) = self.managers.remove(id) {
            for list in &mut m.lists.lists {
                for eid in std::mem::take(list) {
                    self.remove_element(eid);
                }
            }
            m.destroy();
        }
    }

    pub fn manager(&self, id: ScenarioManagerId) -> Option<&ScenarioManager> {
        self.managers.get(id)
    }

    pub fn manager_mut(&mut self, id: ScenarioManagerId) -> Option<&mut ScenarioManager> {
        self.managers.get_mut(id)
    }

    /// Allocates a new element of list `kind` (`EE_SCENARIO_LIST_*`).
    pub fn new_element(&mut self, kind: u32) -> Option<ScenarioElementId> {
        let elem = match kind {
            EE_SCENARIO_LIST_CONDITIONS => ScenarioElement::Condition(EESMCondition::new()),
            EE_SCENARIO_LIST_AREAS => ScenarioElement::Area(EESMArea::new()),
            EE_SCENARIO_LIST_OBJECTS => ScenarioElement::Object(EESMObject::new()),
            EE_SCENARIO_LIST_EFFECTS | EE_SCENARIO_LIST_PENDING => ScenarioElement::Effect(Box::default()),
            EE_SCENARIO_LIST_TRIGGERS => {
                let mut t = EESMTrigger::new_empty();
                let c = self.cond_entries.insert(EeScenarioTConditionWrapper::default());
                let e = self.eff_entries.insert(EeScenarioTEffectWrapper::default());
                t.mConditions.items.push(c);
                t.mEffects.items.push(e);
                ScenarioElement::Trigger(t)
            }
            _ => return None,
        };
        Some(self.elements.insert(elem))
    }

    /// Removes and destroys element `id` (and for a trigger, removes its condition/effect entries).
    pub fn remove_element(&mut self, id: ScenarioElementId) {
        let Some(mut elem) = self.elements.remove(id) else {
            return;
        };
        if let ScenarioElement::Trigger(ref mut t) = elem {
            while let Some(c) = t.mConditions.items.pop() {
                let _ = self.cond_entries.remove(c);
            }
            while let Some(e) = t.mEffects.items.pop() {
                let _ = self.eff_entries.remove(e);
            }
        }
        elem.destroy();
    }

    pub fn element(&self, id: ScenarioElementId) -> Option<&ScenarioElement> {
        self.elements.get(id)
    }

    pub fn element_mut(&mut self, id: ScenarioElementId) -> Option<&mut ScenarioElement> {
        self.elements.get_mut(id)
    }

    pub fn get2_mut(
        &mut self,
        a: ScenarioElementId,
        b: ScenarioElementId,
    ) -> Option<(&mut ScenarioElement, &mut ScenarioElement)> {
        self.elements.get2_mut(a, b)
    }

    pub fn new_cond_entry(&mut self) -> ScenarioCondEntryId {
        self.cond_entries.insert(EeScenarioTConditionWrapper::default())
    }

    pub fn insert_cond_entry(&mut self, entry: EeScenarioTConditionWrapper) -> ScenarioCondEntryId {
        self.cond_entries.insert(entry)
    }

    pub fn remove_cond_entry(&mut self, id: ScenarioCondEntryId) -> Option<EeScenarioTConditionWrapper> {
        self.cond_entries.remove(id)
    }

    pub fn cond_entry(&self, id: ScenarioCondEntryId) -> Option<&EeScenarioTConditionWrapper> {
        self.cond_entries.get(id)
    }

    pub fn cond_entry_mut(&mut self, id: ScenarioCondEntryId) -> Option<&mut EeScenarioTConditionWrapper> {
        self.cond_entries.get_mut(id)
    }

    pub fn new_eff_entry(&mut self) -> ScenarioEffEntryId {
        self.eff_entries.insert(EeScenarioTEffectWrapper::default())
    }

    pub fn insert_eff_entry(&mut self, entry: EeScenarioTEffectWrapper) -> ScenarioEffEntryId {
        self.eff_entries.insert(entry)
    }

    pub fn remove_eff_entry(&mut self, id: ScenarioEffEntryId) -> Option<EeScenarioTEffectWrapper> {
        self.eff_entries.remove(id)
    }

    pub fn eff_entry(&self, id: ScenarioEffEntryId) -> Option<&EeScenarioTEffectWrapper> {
        self.eff_entries.get(id)
    }

    pub fn eff_entry_mut(&mut self, id: ScenarioEffEntryId) -> Option<&mut EeScenarioTEffectWrapper> {
        self.eff_entries.get_mut(id)
    }

    pub fn new_message(&mut self) -> ScenarioMessageId {
        self.messages.insert(EESMDialogMessage::new())
    }

    pub fn insert_message(&mut self, msg: EESMDialogMessage) -> ScenarioMessageId {
        self.messages.insert(msg)
    }

    pub fn remove_message(&mut self, id: ScenarioMessageId) {
        if let Some(mut m) = self.messages.remove(id) {
            m.destroy();
        }
    }

    pub fn message(&self, id: ScenarioMessageId) -> Option<&EESMDialogMessage> {
        self.messages.get(id)
    }

    pub fn message_mut(&mut self, id: ScenarioMessageId) -> Option<&mut EESMDialogMessage> {
        self.messages.get_mut(id)
    }
}

/// Runs `f` with shared access to [`World::scenario`](crate::world::World::scenario).
#[track_caller]
pub fn with<R>(f: impl FnOnce(&ScenarioStore) -> R) -> R {
    crate::world::game_hooks::with_world(|w| f(w.scenario()))
}

/// Runs `f` with mutable access to [`World::scenario_mut`](crate::world::World::scenario_mut).
#[track_caller]
pub fn with_mut<R>(f: impl FnOnce(&mut ScenarioStore) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(w.scenario_mut()))
}

/// Run a loading operation without holding a world borrow across any
/// file I/O or nested host calls. Restore the previous mode on every exit.
pub fn during_load<R>(scenario: bool, load: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            with_mut(|s| s.loading_scenario = self.0);
        }
    }
    let _restore = Restore(with_mut(|s| std::mem::replace(&mut s.loading_scenario, scenario)));
    load()
}

pub fn new_manager() -> ScenarioManagerId {
    with_mut(ScenarioStore::new_manager)
}

pub fn remove_manager(id: ScenarioManagerId) {
    with_mut(|s| s.remove_manager(id));
}

pub fn with_manager<R>(id: ScenarioManagerId, f: impl FnOnce(&ScenarioManager) -> R) -> Option<R> {
    with(|s| s.manager(id).map(f))
}

pub fn with_manager_mut<R>(id: ScenarioManagerId, f: impl FnOnce(&mut ScenarioManager) -> R) -> Option<R> {
    with_mut(|s| s.manager_mut(id).map(f))
}

/// Allocates a new scenario element of list `kind` (`EE_SCENARIO_LIST_*`).
pub fn new_element(kind: u32) -> Option<ScenarioElementId> {
    with_mut(|s| s.new_element(kind))
}

/// Removes and destroys element `id`.
pub fn remove_element(id: ScenarioElementId) {
    with_mut(|s| s.remove_element(id));
}

pub fn with_element<R>(id: ScenarioElementId, f: impl FnOnce(&ScenarioElement) -> R) -> Option<R> {
    with(|s| s.element(id).map(f))
}

pub fn with_element_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut ScenarioElement) -> R) -> Option<R> {
    with_mut(|s| s.element_mut(id).map(f))
}

pub fn with_trigger<R>(id: ScenarioElementId, f: impl FnOnce(&EESMTrigger) -> R) -> Option<R> {
    with(|s| s.element(id).and_then(ScenarioElement::as_trigger).map(f))
}

pub fn with_trigger_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMTrigger) -> R) -> Option<R> {
    with_mut(|s| s.element_mut(id).and_then(ScenarioElement::as_trigger_mut).map(f))
}

pub fn with_condition<R>(id: ScenarioElementId, f: impl FnOnce(&EESMCondition) -> R) -> Option<R> {
    with(|s| s.element(id).and_then(ScenarioElement::as_condition).map(f))
}

pub fn with_condition_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMCondition) -> R) -> Option<R> {
    with_mut(|s| s.element_mut(id).and_then(ScenarioElement::as_condition_mut).map(f))
}

pub fn with_area<R>(id: ScenarioElementId, f: impl FnOnce(&EESMArea) -> R) -> Option<R> {
    with(|s| s.element(id).and_then(ScenarioElement::as_area).map(f))
}

pub fn with_area_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMArea) -> R) -> Option<R> {
    with_mut(|s| s.element_mut(id).and_then(ScenarioElement::as_area_mut).map(f))
}

pub fn with_object<R>(id: ScenarioElementId, f: impl FnOnce(&EESMObject) -> R) -> Option<R> {
    with(|s| s.element(id).and_then(ScenarioElement::as_object).map(f))
}

pub fn with_object_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMObject) -> R) -> Option<R> {
    with_mut(|s| s.element_mut(id).and_then(ScenarioElement::as_object_mut).map(f))
}

pub fn with_effect<R>(id: ScenarioElementId, f: impl FnOnce(&EESMEffect) -> R) -> Option<R> {
    with(|s| s.element(id).and_then(ScenarioElement::as_effect).map(f))
}

pub fn with_effect_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMEffect) -> R) -> Option<R> {
    with_mut(|s| s.element_mut(id).and_then(ScenarioElement::as_effect_mut).map(f))
}

/// Runs `f` on two distinct live elements `to` and `from` (no-op if equal or missing).
pub fn with_two_elements(
    to: ScenarioElementId,
    from: ScenarioElementId,
    f: impl FnOnce(&mut ScenarioElement, &ScenarioElement),
) {
    if to == from {
        return;
    }
    with_mut(|s| {
        if let Some((a, b)) = s.get2_mut(to, from) {
            f(a, b);
        }
    });
}

/// Copies an element's id (`mID` / `mL64`).
pub fn element_id(id: ScenarioElementId) -> Option<u32> {
    with_element(id, ScenarioElement::id)
}

/// Sets an element's id (`mID` / `mL64`).
pub fn set_element_id(id: ScenarioElementId, value: u32) {
    with_element_mut(id, |e| *e.id_mut() = value);
}

/// Copies an element's name bytes (`mName`).
pub fn element_name_bytes(id: ScenarioElementId) -> Vec<u8> {
    with_element(id, |e| e.name().bytes_vec()).unwrap_or_default()
}

/// Sets an element's name from bytes (`mName`).
pub fn set_element_name_bytes(id: ScenarioElementId, bytes: &[u8]) {
    with_element_mut(id, |e| {
        let mut s = WideText::from_bytes(bytes);
        e.name_mut().assign(&s);
        crate::scenario::elements::free_wide(&mut s);
    });
}

pub fn new_cond_entry() -> ScenarioCondEntryId {
    with_mut(ScenarioStore::new_cond_entry)
}

pub fn insert_cond_entry(entry: EeScenarioTConditionWrapper) -> ScenarioCondEntryId {
    with_mut(|s| s.insert_cond_entry(entry))
}

pub fn remove_cond_entry(id: ScenarioCondEntryId) -> Option<EeScenarioTConditionWrapper> {
    with_mut(|s| s.remove_cond_entry(id))
}

pub fn cond_entry(id: ScenarioCondEntryId) -> Option<EeScenarioTConditionWrapper> {
    with(|s| s.cond_entry(id).copied())
}

pub fn with_cond_entry_mut<R>(
    id: ScenarioCondEntryId,
    f: impl FnOnce(&mut EeScenarioTConditionWrapper) -> R,
) -> Option<R> {
    with_mut(|s| s.cond_entry_mut(id).map(f))
}

pub fn new_eff_entry() -> ScenarioEffEntryId {
    with_mut(ScenarioStore::new_eff_entry)
}

pub fn insert_eff_entry(entry: EeScenarioTEffectWrapper) -> ScenarioEffEntryId {
    with_mut(|s| s.insert_eff_entry(entry))
}

pub fn remove_eff_entry(id: ScenarioEffEntryId) -> Option<EeScenarioTEffectWrapper> {
    with_mut(|s| s.remove_eff_entry(id))
}

pub fn eff_entry(id: ScenarioEffEntryId) -> Option<EeScenarioTEffectWrapper> {
    with(|s| s.eff_entry(id).copied())
}

pub fn with_eff_entry_mut<R>(id: ScenarioEffEntryId, f: impl FnOnce(&mut EeScenarioTEffectWrapper) -> R) -> Option<R> {
    with_mut(|s| s.eff_entry_mut(id).map(f))
}

pub fn new_message() -> ScenarioMessageId {
    with_mut(ScenarioStore::new_message)
}

pub fn clone_message(m: &EESMDialogMessage) -> ScenarioMessageId {
    let cloned = m.clone_of();
    with_mut(|s| s.insert_message(cloned))
}

pub fn remove_message(id: ScenarioMessageId) {
    with_mut(|s| s.remove_message(id));
}

pub fn with_message<R>(id: ScenarioMessageId, f: impl FnOnce(&EESMDialogMessage) -> R) -> Option<R> {
    with(|s| s.message(id).map(f))
}

pub fn with_message_mut<R>(id: ScenarioMessageId, f: impl FnOnce(&mut EESMDialogMessage) -> R) -> Option<R> {
    with_mut(|s| s.message_mut(id).map(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_load_restores_the_outer_mode_after_failure() {
        assert!(!with(ScenarioStore::loading_scenario));
        let ok = during_load(true, || {
            assert!(with(ScenarioStore::loading_scenario));
            let nested = during_load(false, || {
                assert!(!with(ScenarioStore::loading_scenario));
                false
            });
            assert!(with(ScenarioStore::loading_scenario));
            nested
        });
        assert!(!ok);
        assert!(!with(ScenarioStore::loading_scenario));
    }

    #[test]
    fn world_owns_scenario_store() {
        let mut w = crate::world::World::new();
        let mgr = w.scenario_mut().new_manager();
        assert!(w.scenario().manager(mgr).is_some());
        let trig = w.scenario_mut().new_element(EE_SCENARIO_LIST_TRIGGERS).expect("trigger");
        assert!(w.scenario().element(trig).and_then(ScenarioElement::as_trigger).is_some());
        w.scenario_mut().remove_element(trig);
        assert!(w.scenario().element(trig).is_none());
        w.scenario_mut().remove_manager(mgr);
        assert!(w.scenario().manager(mgr).is_none());
    }
}
