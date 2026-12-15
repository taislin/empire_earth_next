//! Typed trigger editing and evaluation over the scenario store.
//! All arena borrows end before condition callbacks or timed effects run.

use super::host::Host;
use super::store::{self, ScenarioStore};
use super::stream::EeScenarioEntry;
use super::trigger::{self, EeScenarioConditionEntry, EeScenarioEffectEntry, EeScenarioTriggerState};
use crate::ids::ScenarioElementId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerList {
    Conditions,
    Effects,
}
use TriggerList::*;

impl ScenarioStore {
    fn trigger(&self, id: ScenarioElementId) -> &super::elements::EESMTrigger {
        self.element(id).and_then(|e| e.as_trigger()).expect("live trigger")
    }
    fn trigger_mut(&mut self, id: ScenarioElementId) -> &mut super::elements::EESMTrigger {
        self.element_mut(id).and_then(|e| e.as_trigger_mut()).expect("live trigger")
    }

    pub(super) fn entry_count(&self, t: ScenarioElementId, k: TriggerList) -> usize {
        let tr = self.trigger(t);
        match k {
            Conditions => tr.mConditions.items.len(),
            Effects => tr.mEffects.items.len(),
        }
    }

    pub(super) fn trigger_entry(&self, t: ScenarioElementId, k: TriggerList, index: usize) -> EeScenarioEntry {
        let tr = self.trigger(t);
        match k {
            Conditions => {
                let c = self.cond_entry(tr.mConditions.items[index]).expect("live condition entry");
                EeScenarioEntry { first: c.mIsNot as u32, op: c.mOperator, value: c.mValue }
            }
            Effects => {
                let e = self.eff_entry(tr.mEffects.items[index]).expect("live effect entry");
                EeScenarioEntry { first: e.mDelay, op: e.mOperator, value: e.mEffectIndex }
            }
        }
    }
}

impl store::TriggerEntries<'_> {
    fn len(&self, kind: TriggerList) -> usize {
        match kind {
            Conditions => self.trigger.mConditions.items.len(),
            Effects => self.trigger.mEffects.items.len(),
        }
    }

    pub fn set_condition(&mut self, index: usize, is_not: bool, condition: u32) {
        let id = self.trigger.mConditions.items[index];
        let c = self.conditions.get_mut(id).expect("live condition entry");
        c.mIsNot = is_not;
        c.mValue = condition;
    }

    pub fn set_effect(&mut self, index: usize, delay: u32, effect: u32) {
        let id = self.trigger.mEffects.items[index];
        let e = self.effects.get_mut(id).expect("live effect entry");
        e.mDelay = delay;
        e.mEffectIndex = effect;
    }

    /// A nonterminal operator at the end adds the next blank wrapper.
    pub fn set_operator(&mut self, k: TriggerList, index: usize, op: i32) {
        let append = op != 0 && self.len(k).checked_sub(1) == Some(index);
        match k {
            Conditions => {
                if append {
                    let next = self.conditions.insert(Default::default());
                    self.trigger.mConditions.items.push(next);
                }
                let id = self.trigger.mConditions.items[index];
                self.conditions.get_mut(id).expect("live condition entry").mOperator = op;
            }
            Effects => {
                if append {
                    let next = self.effects.insert(Default::default());
                    self.trigger.mEffects.items.push(next);
                }
                let id = self.trigger.mEffects.items[index];
                self.effects.get_mut(id).expect("live effect entry").mOperator = op;
            }
        }
    }

    pub(super) fn put(&mut self, k: TriggerList, index: usize, entry: EeScenarioEntry) {
        match k {
            Conditions => self.set_condition(index, entry.first != 0, entry.value),
            Effects => self.set_effect(index, entry.first, entry.value),
        }
        self.set_operator(k, index, entry.op);
    }

    pub fn delete(&mut self, k: TriggerList, index: usize) {
        match k {
            Conditions => {
                let id = self.trigger.mConditions.items[index];
                self.conditions.remove(id);
                self.trigger.mConditions.items.remove(index);
            }
            Effects => {
                let id = self.trigger.mEffects.items[index];
                self.effects.remove(id);
                self.trigger.mEffects.items.remove(index);
            }
        }
        if index == self.len(k) {
            self.set_operator(k, index - 1, super::ids::EE_SCENARIO_SM_TRIGGER_OPERATOR_END);
        }
    }
}

impl ScenarioStore {
    /// Preserve the destination's first wrappers and condition start time.
    pub fn copy_trigger(&mut self, to: ScenarioElementId, from: ScenarioElementId) {
        if let Some((dst, src)) = self.get2_mut(to, from) {
            let dst = dst.as_trigger_mut().unwrap();
            let src = src.as_trigger().unwrap();
            dst.mName.assign(&src.mName);
            dst.mText.assign(&src.mText);
        }
        for k in [Conditions, Effects] {
            while self.entry_count(to, k) > 1 {
                self.trigger_entries(to).delete(k, 1);
            }
            for i in 0..self.entry_count(from, k) {
                let entry = self.trigger_entry(from, k, i);
                self.trigger_entries(to).put(k, i, entry);
            }
        }
        let mut fields = self.trigger(from).mFields;
        let dst = self.trigger_mut(to);
        fields.mConditionStartTime = dst.mFields.mConditionStartTime;
        dst.mFields = fields;
    }
}

fn evaluate(
    owner: &dyn crate::world::game_hooks::GameWorld,
    host: &mut impl Host,
    t: ScenarioElementId,
    time: f32,
    cinematic: impl FnOnce() -> bool,
) -> Vec<trigger::EeScenarioTimedEffect> {
    let (mut state, conditions, effects) = owner.inspect(|world| {
        let s = world.scenario();
        let tr = s.trigger(t);
        let n = &tr.mFields;
        let state = EeScenarioTriggerState {
            is_on: n.mIsOn,
            has_fired: n.mHasFired,
            is_looping: n.mIsLooping,
            is_in_cinematic: n.mIsInCinematic,
            condition_duration: n.mConditionDuration,
            condition_start_time: n.mConditionStartTime,
        };
        let conditions = tr
            .mConditions
            .items
            .iter()
            .map(|id| {
                let c = s.cond_entry(*id).expect("live condition entry");
                EeScenarioConditionEntry { condition: c.mValue, op: c.mOperator, is_not: c.mIsNot }
            })
            .collect::<Vec<_>>();
        let effects = tr
            .mEffects
            .items
            .iter()
            .map(|id| {
                let e = s.eff_entry(*id).expect("live effect entry");
                EeScenarioEffectEntry { op: e.mOperator, delay: e.mDelay, effect: e.mEffectIndex }
            })
            .collect::<Vec<_>>();
        (state, conditions, effects)
    });
    let mut timed = Vec::new();
    trigger::evaluate(host, &mut state, cinematic(), &conditions, &effects, time, &mut timed);
    owner.update(|world| {
        let tr = world.scenario_mut().trigger_mut(t);
        tr.mFields.mIsOn = state.is_on;
        tr.mFields.mHasFired = state.has_fired;
        tr.mFields.mConditionStartTime = state.condition_start_time as _;
    });
    timed
}

#[cfg(not(test))]
pub(super) fn evaluate_trigger(
    host: &mut impl Host,
    t: ScenarioElementId,
    time: f32,
    scene: super::world_views::ScenarioContext<'_>,
) {
    let timed = evaluate(scene.owner(), host, t, time, || scene.cinematic());
    if timed.is_empty() {
        return;
    }
    super::entry::edit_current_scenario(scene, |store, mid| {
        let cinematic = store.element(t).and_then(|e| e.as_trigger()).is_some_and(|tr| tr.mFields.mIsInCinematic);
        if let Some(mgr) = store.manager_mut(mid) {
            for effect in timed {
                mgr.timed.add(effect.effect as i32, effect.time, cinematic);
            }
        }
    });
}

#[cfg(test)]
#[path = "trigger_members_tests.rs"]
mod tests;
