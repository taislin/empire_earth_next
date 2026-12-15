//! Owned storage for scenario elements, trigger entries and dialog messages.
//!
//! Every scenario element (`EESMTrigger`, `EESMCondition`, `EESMArea`, `EESMObject`, `EESMEffect`), every trigger
//! condition/effect wrapper (`EeScenarioTConditionWrapper`, `EeScenarioTEffectWrapper`), and every temporary dialog
//! message (`EESMDialogMessage`) is owned by [`ScenarioStore`] in generational [`Arena`]s and named by typed ids
//! ([`ScenarioElementId`], [`ScenarioCondEntryId`], [`ScenarioEffEntryId`], [`ScenarioMessageId`]).
//!
//! Read the manager and its entries together using [`ScenarioLists`]. Never call the game while the store is borrowed.

use crate::wide_text::WideText;

use crate::arena::Arena;
use crate::ids::{ScenarioCondEntryId, ScenarioEffEntryId, ScenarioElementId, ScenarioManagerId, ScenarioMessageId};
use crate::scenario::elements::{
    EESMArea, EESMCondition, EESMDialogMessage, EESMEffect, EESMMediaStrings, EESMObject, EESMTrigger,
    EeScenarioManagerData, EeScenarioMediaList, EeScenarioMessages, EeScenarioStrings,
};
use crate::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};
use crate::scenario::lists::ScenarioElementKind;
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
#[derive(Clone, Copy, Debug, PartialEq)]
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

    /// Allocates a new element of list `kind` (`ScenarioElementKind`).
    pub fn new_element(&mut self, kind: ScenarioElementKind) -> ScenarioElementId {
        let elem = match kind {
            ScenarioElementKind::Conditions => ScenarioElement::Condition(EESMCondition::new()),
            ScenarioElementKind::Areas => ScenarioElement::Area(EESMArea::new()),
            ScenarioElementKind::Objects => ScenarioElement::Object(EESMObject::new()),
            ScenarioElementKind::Effects | ScenarioElementKind::Pending => ScenarioElement::Effect(Box::default()),
            ScenarioElementKind::Triggers => {
                let mut t = EESMTrigger::new_empty();
                let c = self.cond_entries.insert(EeScenarioTConditionWrapper::default());
                let e = self.eff_entries.insert(EeScenarioTEffectWrapper::default());
                t.mConditions.items.push(c);
                t.mEffects.items.push(e);
                ScenarioElement::Trigger(t)
            }
        };
        self.elements.insert(elem)
    }

    /// AddV134Effect snapshots the source at queue time. No game callback is
    /// involved, so the flag check, allocation and append share one borrow.
    pub fn add_pending_copy(&mut self, manager: ScenarioManagerId, effect: Option<ScenarioElementId>) {
        if self.manager(manager).expect("live manager").fields.mB234 {
            return;
        }
        let mut copy = EESMEffect::new();
        if let Some(source) = effect.and_then(|id| self.element(id)) {
            copy.copy_from(source.as_effect().expect("pending source is an effect"));
        }
        let id = self.elements.insert(ScenarioElement::Effect(Box::new(copy)));
        self.manager_mut(manager).unwrap().lists.list_mut(ScenarioElementKind::Pending).push(id);
    }

    /// Detach an owned list, then destroy each record in list order, including
    /// any nested trigger entries. Pending references are cleared separately.
    pub(super) fn delete_list(&mut self, manager: ScenarioManagerId, kind: ScenarioElementKind) {
        let Some(owner) = self.manager_mut(manager) else { return };
        for id in std::mem::take(owner.lists.list_mut(kind)) {
            self.remove_element(id);
        }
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

    /// Remap all references in list order without detaching the wrappers from their arena.
    pub(super) fn edit_references(&mut self, id: ScenarioManagerId, effects: bool, edit: &mut dyn FnMut(&mut u32)) {
        let Some(manager) = self.managers.get(id) else { return };
        for &trigger in manager.lists.list(ScenarioElementKind::Triggers) {
            let Some(t) = self.elements.get(trigger).and_then(ScenarioElement::as_trigger) else { continue };
            if effects {
                for &key in &t.mEffects.items {
                    if let Some(e) = self.eff_entries.get_mut(key) {
                        edit(&mut e.mEffectIndex);
                    }
                }
            } else {
                for &key in &t.mConditions.items {
                    if let Some(c) = self.cond_entries.get_mut(key) {
                        edit(&mut c.mValue);
                    }
                }
            }
        }
    }

    /// Resolve the trigger once. Edits may grow either wrapper arena, but
    /// cannot invalidate the trigger itself or a different element.
    pub fn trigger_entries(&mut self, id: ScenarioElementId) -> TriggerEntries<'_> {
        let trigger = self.elements.get_mut(id).and_then(ScenarioElement::as_trigger_mut).expect("live trigger");
        TriggerEntries { trigger, conditions: &mut self.cond_entries, effects: &mut self.eff_entries }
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

    /// The queue owns its copy, independent of the effect's temporary dialog.
    pub fn queue_message(&mut self, manager: ScenarioManagerId, message: ScenarioMessageId) {
        if let (Some(m), Some(source)) = (self.managers.get_mut(manager), self.messages.get(message)) {
            m.messages.items.push(source.clone_of());
        }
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

pub struct TriggerEntries<'a> {
    pub(super) trigger: &'a mut EESMTrigger,
    pub(super) conditions: &'a mut Arena<ScenarioCondEntryId, EeScenarioTConditionWrapper>,
    pub(super) effects: &'a mut Arena<ScenarioEffEntryId, EeScenarioTEffectWrapper>,
}

/// Finish the edit before running any trigger or game callbacks.
pub fn edit_trigger(id: ScenarioElementId, edit: impl FnOnce(TriggerEntries<'_>)) {
    super::world_views::write_world(|world| edit(world.scenario_mut().trigger_entries(id)));
}

/// The published manager, its lists and the element arenas from a single
/// world borrow. Missing managers have empty lists, and stale links resolve
/// to no record even after their arena slots have been reused.
pub struct ScenarioLists<'a> {
    store: &'a ScenarioStore,
    manager: Option<&'a ScenarioManager>,
}

impl<'a> ScenarioLists<'a> {
    pub(super) fn new(store: &'a ScenarioStore, id: Option<ScenarioManagerId>) -> Self {
        Self { store, manager: id.and_then(|id| store.manager(id)) }
    }

    pub fn manager(&self) -> Option<&'a ScenarioManager> {
        self.manager
    }

    pub fn list(&self, kind: ScenarioElementKind) -> &'a [ScenarioElementId] {
        self.manager.map_or(&[], |m| m.lists.list(kind).as_slice())
    }

    pub fn element(&self, kind: ScenarioElementKind, index: usize) -> Option<&'a ScenarioElement> {
        self.store.element(*self.list(kind).get(index)?)
    }

    pub fn area(&self, index: usize) -> Option<&'a EESMArea> {
        self.element(ScenarioElementKind::Areas, index)?.as_area()
    }

    pub fn object(&self, index: usize) -> Option<&'a EESMObject> {
        self.element(ScenarioElementKind::Objects, index)?.as_object()
    }

    pub fn object_by_id(&self, id: ScenarioElementId) -> Option<&'a EESMObject> {
        self.store.element(id)?.as_object()
    }

    pub fn trigger(&self, index: usize) -> Option<&'a EESMTrigger> {
        self.element(ScenarioElementKind::Triggers, index)?.as_trigger()
    }

    pub fn condition_entry(&self, id: ScenarioCondEntryId) -> Option<&'a EeScenarioTConditionWrapper> {
        self.store.cond_entry(id)
    }

    pub fn effect_entry(&self, id: ScenarioEffEntryId) -> Option<&'a EeScenarioTEffectWrapper> {
        self.store.eff_entry(id)
    }

    pub fn trigger_condition(&self, index: usize, entry: usize) -> Option<&'a EeScenarioTConditionWrapper> {
        self.condition_entry(*self.trigger(index)?.mConditions.items.get(entry)?)
    }

    pub fn trigger_effect(&self, index: usize, entry: usize) -> Option<&'a EeScenarioTEffectWrapper> {
        self.effect_entry(*self.trigger(index)?.mEffects.items.get(entry)?)
    }
}

/// Finish reading before dispatching effects or calling the game.
#[cfg(not(test))]
pub fn current_lists_in<R>(world: &crate::World, read: impl FnOnce(ScenarioLists<'_>) -> R) -> R {
    read(ScenarioLists::new(world.scenario(), super::entry::current_manager_in(world)))
}

/// Finish reading before dispatching effects or calling the game.
#[cfg(not(test))]
pub fn current_lists<R>(read: impl FnOnce(ScenarioLists<'_>) -> R) -> R {
    super::world_views::read_world(|world| current_lists_in(world, read))
}

/// Run a loading operation on `owner` without holding a world borrow across
/// any file I/O or nested host calls. Restore the previous mode on every exit.
pub fn during_load_for<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    scenario: bool,
    load: impl FnOnce() -> R,
) -> R {
    struct Restore<'a>(&'a dyn crate::world::game_hooks::GameWorld, bool);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            self.0.update(|world| world.scenario_mut().loading_scenario = self.1);
        }
    }
    let _restore =
        Restore(owner, owner.update(|world| std::mem::replace(&mut world.scenario_mut().loading_scenario, scenario)));
    load()
}

/// Run a loading operation without holding a world borrow across any
/// file I/O or nested host calls. Restore the previous mode on every exit.
pub fn during_load<R>(scenario: bool, load: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            super::world_views::write_world(|world| world.scenario_mut().loading_scenario = self.0);
        }
    }
    let _restore = Restore(super::world_views::write_world(|world| {
        std::mem::replace(&mut world.scenario_mut().loading_scenario, scenario)
    }));
    load()
}

pub fn new_manager() -> ScenarioManagerId {
    super::world_views::write_world(|world| world.scenario_mut().new_manager())
}

pub fn remove_manager(id: ScenarioManagerId) {
    super::world_views::write_world(|world| world.scenario_mut().remove_manager(id));
}

pub fn with_manager<R>(id: ScenarioManagerId, f: impl FnOnce(&ScenarioManager) -> R) -> Option<R> {
    super::world_views::read_world(|world| world.scenario().manager(id).map(f))
}

pub fn with_manager_mut<R>(id: ScenarioManagerId, f: impl FnOnce(&mut ScenarioManager) -> R) -> Option<R> {
    super::world_views::write_world(|world| world.scenario_mut().manager_mut(id).map(f))
}

/// Allocates a new scenario element of list `kind` (`ScenarioElementKind`).
pub fn new_element(kind: ScenarioElementKind) -> ScenarioElementId {
    super::world_views::write_world(|world| world.scenario_mut().new_element(kind))
}

/// Removes and destroys element `id`.
pub fn remove_element(id: ScenarioElementId) {
    super::world_views::write_world(|world| world.scenario_mut().remove_element(id));
}

pub fn with_element<R>(id: ScenarioElementId, f: impl FnOnce(&ScenarioElement) -> R) -> Option<R> {
    super::world_views::read_world(|world| world.scenario().element(id).map(f))
}

pub fn with_element_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut ScenarioElement) -> R) -> Option<R> {
    super::world_views::write_world(|world| world.scenario_mut().element_mut(id).map(f))
}

pub fn with_trigger<R>(id: ScenarioElementId, f: impl FnOnce(&EESMTrigger) -> R) -> Option<R> {
    with_element(id, |e| e.as_trigger().map(f))?
}

pub fn with_trigger_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMTrigger) -> R) -> Option<R> {
    with_element_mut(id, |e| e.as_trigger_mut().map(f))?
}

pub fn with_condition<R>(id: ScenarioElementId, f: impl FnOnce(&EESMCondition) -> R) -> Option<R> {
    with_element(id, |e| e.as_condition().map(f))?
}

pub fn with_condition_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMCondition) -> R) -> Option<R> {
    with_element_mut(id, |e| e.as_condition_mut().map(f))?
}

pub fn with_area<R>(id: ScenarioElementId, f: impl FnOnce(&EESMArea) -> R) -> Option<R> {
    with_element(id, |e| e.as_area().map(f))?
}

pub fn with_area_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMArea) -> R) -> Option<R> {
    with_element_mut(id, |e| e.as_area_mut().map(f))?
}

pub fn with_object<R>(id: ScenarioElementId, f: impl FnOnce(&EESMObject) -> R) -> Option<R> {
    with_element(id, |e| e.as_object().map(f))?
}

pub fn with_object_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMObject) -> R) -> Option<R> {
    with_element_mut(id, |e| e.as_object_mut().map(f))?
}

pub fn with_effect<R>(id: ScenarioElementId, f: impl FnOnce(&EESMEffect) -> R) -> Option<R> {
    with_element(id, |e| e.as_effect().map(f))?
}

pub fn with_effect_mut<R>(id: ScenarioElementId, f: impl FnOnce(&mut EESMEffect) -> R) -> Option<R> {
    with_element_mut(id, |e| e.as_effect_mut().map(f))?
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
    super::world_views::write_world(|world| {
        if let Some((a, b)) = world.scenario_mut().get2_mut(to, from) {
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

pub fn clone_message(m: &EESMDialogMessage) -> ScenarioMessageId {
    let cloned = m.clone_of();
    super::world_views::write_world(|world| world.scenario_mut().insert_message(cloned))
}

pub fn remove_message(id: ScenarioMessageId) {
    super::world_views::write_world(|world| world.scenario_mut().remove_message(id));
}

pub fn with_message<R>(id: ScenarioMessageId, f: impl FnOnce(&EESMDialogMessage) -> R) -> Option<R> {
    super::world_views::read_world(|world| world.scenario().message(id).map(f))
}

/// Resolve the dialog's class and its current player's portrait together.
/// Callers can fetch the button's art after releasing the simulation borrow.
pub fn dialog_portrait_in(
    world: &crate::World,
    message: Option<ScenarioMessageId>,
) -> Option<crate::world::unit_class_fields::ButtonHandle> {
    let player = crate::world::WorldView::from_world(world)?.current_player()?.handle();
    dialog_portrait_for(world, message, player)
}

/// Resolve the dialog's class and its current player's portrait together.
/// Callers can fetch the button's art after releasing the simulation borrow.
pub fn dialog_portrait(message: Option<ScenarioMessageId>) -> Option<crate::world::unit_class_fields::ButtonHandle> {
    super::world_views::read_world(|world| dialog_portrait_in(world, message))
}

fn dialog_portrait_for(
    world: &crate::World,
    message: Option<ScenarioMessageId>,
    player: u64,
) -> Option<crate::world::unit_class_fields::ButtonHandle> {
    let kind = message.and_then(|id| world.scenario().message(id)).map_or(0, |m| m.mFields.mUnitType as usize);
    world.unit_classes().handle_at(kind)?;
    let upgrade = *world.player_by_handle(player)?.objects.upgrades.get(kind)?;
    let button = world.upgrade(upgrade)?.links.mButton;
    (!button.is_null()).then_some(button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_resolves_the_current_area_but_keeps_the_original_object_generation() {
        use ScenarioElementKind::{Areas, Objects};
        let mut store = ScenarioStore::default();
        let manager = store.new_manager();
        let object = store.new_element(Objects);
        store.manager_mut(manager).unwrap().lists.list_mut(Objects).push(object);
        let area = store.new_element(Areas);
        store.manager_mut(manager).unwrap().lists.list_mut(Areas).push(area);
        store.element_mut(object).unwrap().as_object_mut().unwrap().mFields.mArea = 0;
        let lists = ScenarioLists::new(&store, Some(manager));
        let row = lists.object(0).unwrap();
        assert!(std::ptr::eq(row, lists.object_by_id(object).unwrap()));
        assert!(lists.area(row.mFields.mArea as usize).is_some());
        store.remove_element(area);
        let _replacement = store.new_element(Areas);
        let lists = ScenarioLists::new(&store, Some(manager));
        assert!(lists.area(0).is_none());
        assert!(lists.object_by_id(object).is_some());
        assert!(lists.object_by_id(area).is_none());
    }

    #[test]
    fn dialog_portrait_validates_class_slot_and_live_upgrade_in_its_world() {
        use crate::ids::{ClassId, PlayerId};
        use crate::world::unit_class_fields::ButtonHandle;
        use crate::world::{Player, UnitClass, UnitClassUpgrade};
        let mut world = crate::World::new();
        let message = world.scenario_mut().new_message();
        let class = ClassId::new(2);
        world.unit_classes_mut().insert(class, UnitClass::new());
        let upgrade = world.register_upgrade(UnitClassUpgrade::new(Some(class)));
        let mut player = Box::new(Player::new());
        let handle = player.as_handle();
        player.objects.upgrades = vec![upgrade; 3];
        world.set_player(PlayerId::new(1).unwrap(), player);
        let portrait =
            |world: &crate::World| dialog_portrait_for(world, Some(message), handle).map(|button| button.raw());
        world.scenario_mut().message_mut(message).unwrap().mFields.mUnitType = 2;
        assert_eq!(portrait(&world), None);
        world.upgrade_mut(upgrade).unwrap().links.mButton = ButtonHandle::from_raw(123);
        assert_eq!(portrait(&world), Some(123));
        for invalid in [1, u32::MAX] {
            world.scenario_mut().message_mut(message).unwrap().mFields.mUnitType = invalid;
            assert_eq!(portrait(&world), None);
        }
        world.scenario_mut().message_mut(message).unwrap().mFields.mUnitType = 2;
        world.remove_upgrade(upgrade);
        assert_eq!(portrait(&world), None);
    }

    #[test]
    fn queued_dialog_is_detached_and_stale_ids_are_ignored() {
        let mut store = ScenarioStore::new();
        let manager = store.new_manager();
        let message = store.new_message();
        store.message_mut(message).unwrap().mText.assign_bytes(b"first");
        store.queue_message(manager, message);
        store.message_mut(message).unwrap().mText.assign_bytes(b"second");
        store.queue_message(manager, message);
        store.remove_message(message);
        let another = store.new_message();
        store.queue_message(manager, message);
        let dialogs = &store.manager(manager).unwrap().messages.items;
        assert_eq!(dialogs.len(), 2);
        assert_eq!(dialogs[0].mText.bytes_vec(), b"first");
        assert_eq!(dialogs[1].mText.bytes_vec(), b"second");
        store.remove_manager(manager);
        store.queue_message(manager, another);
        store.remove_message(another);
    }
    #[test]
    fn nested_load_restores_the_outer_mode_after_failure() {
        let owner = crate::scenario::world_views::TestOwner::new();
        assert!(!owner.inspect(|world| world.scenario().loading_scenario()));
        let ok = during_load_for(&owner, true, || {
            assert!(owner.inspect(|world| world.scenario().loading_scenario()));
            let nested = during_load_for(&owner, false, || {
                assert!(!owner.inspect(|world| world.scenario().loading_scenario()));
                false
            });
            assert!(owner.inspect(|world| world.scenario().loading_scenario()));
            nested
        });
        assert!(!ok);
        assert!(!owner.inspect(|world| world.scenario().loading_scenario()));
    }

    #[test]
    fn scoped_lists_resolve_trigger_links_only_in_the_selected_generation() {
        use ScenarioElementKind::Triggers;
        let mut store = ScenarioStore::new();
        let manager = store.new_manager();
        let trigger = store.new_element(Triggers);
        let condition = store.element(trigger).unwrap().as_trigger().unwrap().mConditions.items[0];
        store.trigger_entries(trigger).set_condition(0, true, 77);
        store.trigger_entries(trigger).set_effect(0, 4, 88);
        store.manager_mut(manager).unwrap().lists.list_mut(Triggers).push(trigger);
        let view = ScenarioLists::new(&store, Some(manager));
        assert_eq!(view.trigger_condition(0, 0).unwrap().mValue, 77);
        assert_eq!(view.trigger_effect(0, 0).unwrap().mEffectIndex, 88);
        assert!(view.trigger_effect(0, 1).is_none());
        assert!(ScenarioLists::new(&store, None).trigger(0).is_none());
        store.remove_cond_entry(condition);
        let replacement = store.new_cond_entry();
        assert!(ScenarioLists::new(&store, Some(manager)).trigger_condition(0, 0).is_none());
        store.edit_references(manager, false, &mut |n| *n += 1);
        store.edit_references(manager, true, &mut |n| *n += 1);
        assert_eq!(store.cond_entry(replacement).unwrap().mValue, EeScenarioTConditionWrapper::default().mValue);
        assert_eq!(ScenarioLists::new(&store, Some(manager)).trigger_effect(0, 0).unwrap().mEffectIndex, 89);
        store.remove_cond_entry(replacement);
        store.delete_list(manager, Triggers);
        store.remove_manager(manager);
        let next = store.new_manager();
        assert!(ScenarioLists::new(&store, Some(manager)).manager.is_none());
        assert!(ScenarioLists::new(&store, Some(next)).list(Triggers).is_empty());
        store.remove_manager(next);
    }

    #[test]
    fn deleting_list_releases_trigger_entries_and_keeps_unrelated_records() {
        use ScenarioElementKind::{Conditions, Triggers};
        let mut store = ScenarioStore::new();
        let manager = store.new_manager();
        let first = store.new_element(Triggers);
        let second = store.new_element(Triggers);
        let other = store.new_element(Conditions);
        let cond = store.new_cond_entry();
        let effect = store.new_eff_entry();
        let trigger = store.element_mut(first).unwrap().as_trigger_mut().unwrap();
        trigger.mConditions.items.push(cond);
        trigger.mEffects.items.push(effect);
        let lists = &mut store.manager_mut(manager).unwrap().lists;
        lists.list_mut(Triggers).extend([first, second]);
        lists.list_mut(Conditions).push(other);
        store.delete_list(manager, Triggers);
        assert!(store.manager(manager).unwrap().lists.list(Triggers).is_empty());
        assert!(store.element(first).is_none() && store.element(second).is_none());
        assert!(store.cond_entry(cond).is_none() && store.eff_entry(effect).is_none());
        let replacement = store.new_element(Triggers);
        store.manager_mut(manager).unwrap().lists.list_mut(Triggers).push(second);
        store.delete_list(manager, Triggers);
        assert!(store.element(replacement).is_some());
        assert!(store.element(other).is_some());
        store.remove_element(replacement);
        store.remove_manager(manager);
    }

    #[test]
    fn world_owns_scenario_store() {
        let mut w = crate::world::World::new();
        let mgr = w.scenario_mut().new_manager();
        assert!(w.scenario().manager(mgr).is_some());
        let trig = w.scenario_mut().new_element(ScenarioElementKind::Triggers);
        assert!(w.scenario().element(trig).and_then(ScenarioElement::as_trigger).is_some());
        w.scenario_mut().remove_element(trig);
        assert!(w.scenario().element(trig).is_none());
        w.scenario_mut().remove_manager(mgr);
        assert!(w.scenario().manager(mgr).is_none());
    }
}
