//! `EESMTrigger`'s members (Scenario Manager/EESMObject.cpp; the scenario editor lane's round 4): the constructor and
//! destructor's entry lists, `Copy`, the condition and effect entries' `Delete*`, `Set*`, `Set*Operator`, `Copy*`,
//! `Get*`, and `EvaluateUncaptured`'s entries and state around trigger.rs `evaluate`. Each touch of the trigger is one
//! statement (`EE_SCENARIO_TR_*`), in the C++'s order: on the Rust record (elements.rs `EESMTrigger`, since
//! scenario/RTS round 4) in [`game`], on fakes in the tests.

// c_long/c_ulong are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

use crate::scenario::fields::EeScenarioTriggerFields;
use crate::scenario::host::{EeScenarioHost, Host};
use crate::scenario::trigger::{self, EeScenarioConditionEntry, EeScenarioEffectEntry, EeScenarioTriggerState};

// ---- the statements: `x(op, trigger, i, v)`. The condition list's are `EE_SCENARIO_TR_CONDITIONS + n`, the effect
// list's `EE_SCENARIO_TR_EFFECTS + n`, for n:
/// `size()`; `push_back(new wrapper)`; `back() != NULL`; `delete back()`; `pop_back()`; `delete [i]`;
/// `erase(begin() + i)`; `[i]`'s first number set to v (a condition's `mIsNot = v != 0`, an effect's `mDelay`), its
/// second (`mValue`, `mEffectIndex`), its `mOperator`; the same three read; `[i]` itself.
pub const EE_SCENARIO_TR_COUNT: u32 = 0;
pub const EE_SCENARIO_TR_PUSH_NEW: u32 = 1;
pub const EE_SCENARIO_TR_BACK_EXISTS: u32 = 2;
pub const EE_SCENARIO_TR_DELETE_BACK: u32 = 3;
pub const EE_SCENARIO_TR_POP: u32 = 4;
pub const EE_SCENARIO_TR_DELETE_AT: u32 = 5;
pub const EE_SCENARIO_TR_ERASE: u32 = 6;
pub const EE_SCENARIO_TR_SET_FIRST: u32 = 7;
pub const EE_SCENARIO_TR_SET_SECOND: u32 = 8;
pub const EE_SCENARIO_TR_SET_OPERATOR: u32 = 9;
pub const EE_SCENARIO_TR_FIRST: u32 = 10;
pub const EE_SCENARIO_TR_SECOND: u32 = 11;
pub const EE_SCENARIO_TR_OPERATOR: u32 = 12;
pub const EE_SCENARIO_TR_AT: u32 = 13;
/// The lists' bases.
pub const EE_SCENARIO_TR_CONDITIONS: u32 = 0;
pub const EE_SCENARIO_TR_EFFECTS: u32 = 20;
/// `SetName("")`, `SetText("")`; `mName = (trigger i)->mName`, `mText = ...`; the trigger as its
/// `EeScenarioTriggerFields*`; `gWorld.mScenarioManager->AddTimedEffect(i, v, mIsInCinematic)`; `gWorld.mInCinematic`.
pub const EE_SCENARIO_TR_NAME_EMPTY: u32 = 40;
pub const EE_SCENARIO_TR_TEXT_EMPTY: u32 = 41;
pub const EE_SCENARIO_TR_COPY_NAME: u32 = 42;
pub const EE_SCENARIO_TR_COPY_TEXT: u32 = 43;
pub const EE_SCENARIO_TR_FIELDS: u32 = 44;
pub const EE_SCENARIO_TR_ADD_TIMED: u32 = 45;
pub const EE_SCENARIO_TR_WORLD_CINEMATIC: u32 = 46;

// ---- the members (`ee_scenario_trigger_member`'s `member`; k the list: 0 the conditions, 1 the effects)
/// The constructor; the destructor; `Copy(*from i)`; `Delete*(i)`; `Set*(i, first a, second b)`; `Set*Operator(i,
/// a)`; `Get*(i)` (the wrapper or null).
pub const EE_SCENARIO_TRM_CONSTRUCT: u32 = 0;
pub const EE_SCENARIO_TRM_DESTROY: u32 = 1;
pub const EE_SCENARIO_TRM_COPY: u32 = 2;
pub const EE_SCENARIO_TRM_DELETE: u32 = 3;
pub const EE_SCENARIO_TRM_SET: u32 = 4;
pub const EE_SCENARIO_TRM_SET_OPERATOR: u32 = 5;
pub const EE_SCENARIO_TRM_GET: u32 = 6;

/// `kSMTriggerOperatorEnd`
const OPERATOR_END: i64 = 0;

/// Host trait for trigger member statements (`op`) and typed access to a trigger's [`EeScenarioTriggerFields`].
pub trait TrHost {
    fn op(&mut self, op: u32, t: i64, i: i64, v: i64) -> i64;
    fn with_fields<R>(&mut self, t: i64, f: impl FnOnce(&mut EeScenarioTriggerFields) -> R) -> R;
}

/// The live game trigger host over [`crate::scenario::store::ScenarioStore`].
pub struct GameTrHost;

impl TrHost for GameTrHost {
    fn op(&mut self, op: u32, t: i64, i: i64, v: i64) -> i64 {
        if let Some(r) = record(op, t, i, v) {
            return r;
        }
        #[cfg(not(test))]
        {
            use crate::ids::{ScenarioElementId, ScenarioManagerId};
            use crate::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
            match op {
                // `gWorld.mScenarioManager->AddTimedEffect(i, v, mIsInCinematic)`
                EE_SCENARIO_TR_ADD_TIMED => {
                    let m = element_record(EE_SCENARIO_EN_MANAGER, 0);
                    let tid = ScenarioElementId::from_raw(t as u64).expect("live trigger id");
                    let cinematic =
                        crate::scenario::store::with_trigger(tid, |tr| tr.mFields.mIsInCinematic).unwrap_or(false);
                    if let Some(mid) = ScenarioManagerId::from_raw(m) {
                        crate::scenario::store::with_manager_mut(mid, |mgr| {
                            mgr.timed.add(i as i32, v as u32, cinematic);
                        });
                    }
                    0
                }
                // the world's flag (world_views.rs)
                _ => crate::scenario::world_views::in_cinematic() as i64,
            }
        }
        #[cfg(test)]
        {
            unreachable!("the trigger's world statements ({op})")
        }
    }
    fn with_fields<R>(&mut self, t: i64, f: impl FnOnce(&mut EeScenarioTriggerFields) -> R) -> R {
        let id = crate::ids::ScenarioElementId::from_raw(t as u64).expect("live trigger id");
        crate::scenario::store::with_trigger_mut(id, |tr| f(&mut tr.mFields)).expect("live trigger")
    }
}

/// List k's statement base (0 the conditions, 1 the effects).
pub fn list(k: i64) -> u32 {
    if k == 0 {
        EE_SCENARIO_TR_CONDITIONS
    } else {
        EE_SCENARIO_TR_EFFECTS
    }
}

/// `EESMTrigger::EESMTrigger`: empty texts, on, no condition duration, one entry of each kind (all 0), id 0.
pub fn construct<X: TrHost + ?Sized>(x: &mut X, t: i64) {
    x.op(EE_SCENARIO_TR_NAME_EMPTY, t, 0, 0);
    x.op(EE_SCENARIO_TR_TEXT_EMPTY, t, 0, 0);
    x.with_fields(t, |f| {
        f.mIsOn = true;
        f.mHasFired = false;
        f.mIsInCinematic = false;
        f.mIsLooping = false;
        f.mConditionDuration = 0;
        f.mConditionStartTime = 0;
    });
    for k in 0..2 {
        x.op(list(k) + EE_SCENARIO_TR_PUSH_NEW, t, 0, 0);
        set_entry(x, t, k, 0, 0, 0);
        set_operator(x, t, k, 0, 0);
    }
    x.with_fields(t, |f| f.mID = 0);
}

/// `EESMTrigger::~EESMTrigger`: every wrapper deleted, the last first.
pub fn destroy<X: TrHost + ?Sized>(x: &mut X, t: i64) {
    for k in 0..2 {
        let b = list(k);
        while x.op(b + EE_SCENARIO_TR_COUNT, t, 0, 0) > 0 {
            if x.op(b + EE_SCENARIO_TR_BACK_EXISTS, t, 0, 0) != 0 {
                x.op(b + EE_SCENARIO_TR_DELETE_BACK, t, 0, 0);
            }
            x.op(b + EE_SCENARIO_TR_POP, t, 0, 0);
        }
    }
}

/// `EESMTrigger::Copy`: the texts, the entries, and the numbers but the condition start time.
pub fn copy<X: TrHost + ?Sized>(x: &mut X, t: i64, from: i64) {
    x.op(EE_SCENARIO_TR_COPY_NAME, t, from, 0);
    x.op(EE_SCENARIO_TR_COPY_TEXT, t, from, 0);
    copy_entries(x, t, 0, from);
    copy_entries(x, t, 1, from);
    let s = x.with_fields(from, |g| *g);
    x.with_fields(t, |f| {
        f.mIsOn = s.mIsOn;
        f.mHasFired = s.mHasFired;
        f.mIsLooping = s.mIsLooping;
        f.mConditionDuration = s.mConditionDuration;
        f.mID = s.mID;
        f.mIsInCinematic = s.mIsInCinematic;
    });
}

/// `DeleteCondition` / `DeleteEffect`: the wrapper freed and erased; the new last one ends the chain.
pub fn delete_entry<X: TrHost + ?Sized>(x: &mut X, t: i64, k: i64, i: i64) {
    let b = list(k);
    x.op(b + EE_SCENARIO_TR_DELETE_AT, t, i, 0);
    x.op(b + EE_SCENARIO_TR_ERASE, t, i, 0);
    if i as u32 as u64 == x.op(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u64 {
        x.op(b + EE_SCENARIO_TR_SET_OPERATOR, t, i - 1, OPERATOR_END);
    }
}

/// `SetCondition(i, not, condition)` / `SetEffect(i, delay, effect)`.
pub fn set_entry<X: TrHost + ?Sized>(x: &mut X, t: i64, k: i64, i: i64, first: i64, second: i64) {
    let b = list(k);
    x.op(b + EE_SCENARIO_TR_SET_FIRST, t, i, first);
    x.op(b + EE_SCENARIO_TR_SET_SECOND, t, i, second);
}

/// `SetConditionOperator` / `SetEffectOperator`: a new wrapper after the last when it gets an operator.
pub fn set_operator<X: TrHost + ?Sized>(x: &mut X, t: i64, k: i64, i: i64, op: i64) {
    let b = list(k);
    // (the index an unsigned long, the size a size_t minus one)
    let last = (x.op(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u64).wrapping_sub(1);
    if i as u32 as u64 == last && op as i32 != 0 {
        x.op(b + EE_SCENARIO_TR_PUSH_NEW, t, 0, 0);
    }
    x.op(b + EE_SCENARIO_TR_SET_OPERATOR, t, i, op);
}

/// `CopyConditions` / `CopyEffects` of trigger `from`'s list: down to one entry, then each entry and operator.
pub fn copy_entries<X: TrHost + ?Sized>(x: &mut X, t: i64, k: i64, from: i64) {
    let b = list(k);
    while x.op(b + EE_SCENARIO_TR_COUNT, t, 0, 0) > 1 {
        delete_entry(x, t, k, 1);
    }
    let mut i = 0;
    while (i as u64) < x.op(b + EE_SCENARIO_TR_COUNT, from, 0, 0) as u64 {
        let first = x.op(b + EE_SCENARIO_TR_FIRST, from, i, 0);
        let second = x.op(b + EE_SCENARIO_TR_SECOND, from, i, 0);
        set_entry(x, t, k, i, first, second);
        let op = x.op(b + EE_SCENARIO_TR_OPERATOR, from, i, 0);
        set_operator(x, t, k, i, op);
        i += 1;
    }
}

/// `GetCondition` / `GetEffect`: the wrapper, or null past the end.
pub fn get_entry<X: TrHost + ?Sized>(x: &mut X, t: i64, k: i64, i: i64) -> i64 {
    let b = list(k);
    if (i as u32 as u64) < x.op(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u64 {
        x.op(b + EE_SCENARIO_TR_AT, t, i, 0)
    } else {
        0
    }
}

/// `EvaluateUncaptured`: the trigger's state and entries through trigger.rs `evaluate`; the new state stored, the
/// timed effects added.
pub fn evaluate<H: Host, X: TrHost + ?Sized>(host: &mut H, x: &mut X, t: i64, time: f32) {
    let n = x.with_fields(t, |f| *f);
    let mut state = EeScenarioTriggerState {
        is_on: n.mIsOn,
        has_fired: n.mHasFired,
        is_looping: n.mIsLooping,
        is_in_cinematic: n.mIsInCinematic,
        condition_duration: n.mConditionDuration as u32,
        condition_start_time: n.mConditionStartTime as u32,
    };
    let conditions: Vec<EeScenarioConditionEntry> =
        (0..x.op(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_COUNT, t, 0, 0))
            .map(|i| EeScenarioConditionEntry {
                condition: x.op(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SECOND, t, i, 0) as u32,
                op: x.op(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_OPERATOR, t, i, 0) as i32,
                is_not: x.op(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_FIRST, t, i, 0) != 0,
            })
            .collect();
    let effects: Vec<EeScenarioEffectEntry> = (0..x.op(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_COUNT, t, 0, 0))
        .map(|i| EeScenarioEffectEntry {
            op: x.op(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_OPERATOR, t, i, 0) as i32,
            delay: x.op(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_FIRST, t, i, 0) as u32,
            effect: x.op(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_SECOND, t, i, 0) as u32,
        })
        .collect();
    let cinematic = x.op(EE_SCENARIO_TR_WORLD_CINEMATIC, t, 0, 0) != 0;
    let mut timed = Vec::new();
    trigger::evaluate(host, &mut state, cinematic, &conditions, &effects, time, &mut timed);
    x.with_fields(t, |f| {
        f.mIsOn = state.is_on;
        f.mHasFired = state.has_fired;
        f.mConditionStartTime = state.condition_start_time as _;
    });
    for e in timed {
        x.op(EE_SCENARIO_TR_ADD_TIMED, t, e.effect as i64, e.time as i64);
    }
}

/// One member by `member` (`EE_SCENARIO_TRM_*`) over the statements `x`.
pub fn member<X: TrHost + ?Sized>(x: &mut X, t: i64, member: u32, k: i64, i: i64, a: i64, b: i64) -> i64 {
    match member {
        EE_SCENARIO_TRM_CONSTRUCT => construct(x, t),
        EE_SCENARIO_TRM_DESTROY => destroy(x, t),
        EE_SCENARIO_TRM_COPY => copy(x, t, i),
        EE_SCENARIO_TRM_DELETE => delete_entry(x, t, k, i),
        EE_SCENARIO_TRM_SET => set_entry(x, t, k, i, a, b),
        EE_SCENARIO_TRM_SET_OPERATOR => set_operator(x, t, k, i, a),
        EE_SCENARIO_TRM_GET => return get_entry(x, t, k, i),
        _ => {}
    }
    0
}

/// An entry's member statement (`EE_SCENARIO_TR_FIRST` .. `_SET_OPERATOR` of the conditions' or effects' list) on the
/// entry's record in [`crate::scenario::store::ScenarioStore`] found by `at(list + TR_AT)`; None for another
/// statement. A condition's first is `mIsNot`, its second `mValue`; an effect's `mDelay` and `mEffectIndex`.
fn entry_field(op: u32, v: i64, at: &mut dyn FnMut(u32) -> i64) -> Option<i64> {
    use crate::ids::{ScenarioCondEntryId, ScenarioEffEntryId};
    use crate::scenario::store;
    let (base, member) = if (EE_SCENARIO_TR_EFFECTS..EE_SCENARIO_TR_NAME_EMPTY).contains(&op) {
        (EE_SCENARIO_TR_EFFECTS, op - EE_SCENARIO_TR_EFFECTS)
    } else if op < EE_SCENARIO_TR_EFFECTS {
        (EE_SCENARIO_TR_CONDITIONS, op - EE_SCENARIO_TR_CONDITIONS)
    } else {
        return None;
    };
    if !(EE_SCENARIO_TR_SET_FIRST..=EE_SCENARIO_TR_OPERATOR).contains(&member) {
        return None;
    }
    let w = at(base + EE_SCENARIO_TR_AT) as u64;
    if base == EE_SCENARIO_TR_CONDITIONS {
        let id = ScenarioCondEntryId::from_raw(w)?;
        store::with_cond_entry_mut(id, |c| match member {
            EE_SCENARIO_TR_SET_FIRST => {
                c.mIsNot = v != 0;
                c.mIsNot as i64
            }
            EE_SCENARIO_TR_SET_SECOND => {
                c.mValue = v as u32;
                c.mValue as i64
            }
            EE_SCENARIO_TR_SET_OPERATOR => {
                c.mOperator = v as i32;
                c.mOperator as i64
            }
            EE_SCENARIO_TR_FIRST => c.mIsNot as i64,
            EE_SCENARIO_TR_SECOND => c.mValue as i64,
            _ => c.mOperator as i64,
        })
    } else {
        let id = ScenarioEffEntryId::from_raw(w)?;
        store::with_eff_entry_mut(id, |e| match member {
            EE_SCENARIO_TR_SET_FIRST => {
                e.mDelay = v as u32;
                e.mDelay as i64
            }
            EE_SCENARIO_TR_SET_SECOND => {
                e.mEffectIndex = v as u32;
                e.mEffectIndex as i64
            }
            EE_SCENARIO_TR_SET_OPERATOR => {
                e.mOperator = v as i32;
                e.mOperator as i64
            }
            EE_SCENARIO_TR_FIRST => e.mDelay as i64,
            EE_SCENARIO_TR_SECOND => e.mEffectIndex as i64,
            _ => e.mOperator as i64,
        })
    }
}

/// A statement on the trigger record `t` in [`crate::scenario::store::ScenarioStore`], entry `i`, value `v`; None for
/// the world's (`EE_SCENARIO_TR_ADD_TIMED`, `EE_SCENARIO_TR_WORLD_CINEMATIC`).
fn record(op: u32, t: i64, i: i64, v: i64) -> Option<i64> {
    use crate::ids::ScenarioElementId;
    use crate::scenario::store;
    if matches!(op, EE_SCENARIO_TR_ADD_TIMED | EE_SCENARIO_TR_WORLD_CINEMATIC) {
        return None;
    }
    let tid = ScenarioElementId::from_raw(t as u64).expect("live trigger id");
    if let Some(r) = entry_field(op, v, &mut |at| {
        store::with_trigger(tid, |tr| {
            if at == EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_AT {
                tr.mConditions.items[i as usize].to_raw() as i64
            } else {
                tr.mEffects.items[i as usize].to_raw() as i64
            }
        })
        .expect("live trigger")
    }) {
        return Some(r);
    }
    Some(match op {
        EE_SCENARIO_TR_NAME_EMPTY => {
            store::with_trigger_mut(tid, |tr| tr.mName.assign_str(""));
            0
        }
        EE_SCENARIO_TR_TEXT_EMPTY => {
            store::with_trigger_mut(tid, |tr| tr.mText.assign_str(""));
            0
        }
        EE_SCENARIO_TR_COPY_NAME => {
            let from = ScenarioElementId::from_raw(i as u64).expect("live trigger id");
            store::with_two_elements(tid, from, |dst, src| {
                dst.as_trigger_mut().unwrap().mName.assign(&src.as_trigger().unwrap().mName);
            });
            0
        }
        EE_SCENARIO_TR_COPY_TEXT => {
            let from = ScenarioElementId::from_raw(i as u64).expect("live trigger id");
            store::with_two_elements(tid, from, |dst, src| {
                dst.as_trigger_mut().unwrap().mText.assign(&src.as_trigger().unwrap().mText);
            });
            0
        }
        _ if op < EE_SCENARIO_TR_EFFECTS => {
            let n = op - EE_SCENARIO_TR_CONDITIONS;
            let iu = i as usize;
            store::with_mut(|s| match n {
                EE_SCENARIO_TR_COUNT => s.element(tid).unwrap().as_trigger().unwrap().mConditions.items.len() as i64,
                EE_SCENARIO_TR_PUSH_NEW => {
                    let id = s.new_cond_entry();
                    s.element_mut(tid).unwrap().as_trigger_mut().unwrap().mConditions.items.push(id);
                    0
                }
                EE_SCENARIO_TR_BACK_EXISTS => {
                    (!s.element(tid).unwrap().as_trigger().unwrap().mConditions.items.is_empty()) as i64
                }
                EE_SCENARIO_TR_DELETE_BACK | EE_SCENARIO_TR_DELETE_AT => {
                    let tr = s.element(tid).unwrap().as_trigger().unwrap();
                    let idx = if n == EE_SCENARIO_TR_DELETE_BACK { tr.mConditions.items.len() - 1 } else { iu };
                    let id = tr.mConditions.items[idx];
                    let _ = s.remove_cond_entry(id);
                    0
                }
                EE_SCENARIO_TR_POP => {
                    let _ = s.element_mut(tid).unwrap().as_trigger_mut().unwrap().mConditions.items.pop();
                    0
                }
                EE_SCENARIO_TR_ERASE => {
                    let _ = s.element_mut(tid).unwrap().as_trigger_mut().unwrap().mConditions.items.remove(iu);
                    0
                }
                _ => s.element(tid).unwrap().as_trigger().unwrap().mConditions.items[iu].to_raw() as i64,
            })
        }
        _ => {
            let n = op - EE_SCENARIO_TR_EFFECTS;
            let iu = i as usize;
            store::with_mut(|s| match n {
                EE_SCENARIO_TR_COUNT => s.element(tid).unwrap().as_trigger().unwrap().mEffects.items.len() as i64,
                EE_SCENARIO_TR_PUSH_NEW => {
                    let id = s.new_eff_entry();
                    s.element_mut(tid).unwrap().as_trigger_mut().unwrap().mEffects.items.push(id);
                    0
                }
                EE_SCENARIO_TR_BACK_EXISTS => {
                    (!s.element(tid).unwrap().as_trigger().unwrap().mEffects.items.is_empty()) as i64
                }
                EE_SCENARIO_TR_DELETE_BACK | EE_SCENARIO_TR_DELETE_AT => {
                    let tr = s.element(tid).unwrap().as_trigger().unwrap();
                    let idx = if n == EE_SCENARIO_TR_DELETE_BACK { tr.mEffects.items.len() - 1 } else { iu };
                    let id = tr.mEffects.items[idx];
                    let _ = s.remove_eff_entry(id);
                    0
                }
                EE_SCENARIO_TR_POP => {
                    let _ = s.element_mut(tid).unwrap().as_trigger_mut().unwrap().mEffects.items.pop();
                    0
                }
                EE_SCENARIO_TR_ERASE => {
                    let _ = s.element_mut(tid).unwrap().as_trigger_mut().unwrap().mEffects.items.remove(iu);
                    0
                }
                _ => s.element(tid).unwrap().as_trigger().unwrap().mEffects.items[iu].to_raw() as i64,
            })
        }
    })
}

/// `EESMTrigger`'s member `member` (`EE_SCENARIO_TRM_*`) on `trigger`; k the list (0 conditions, 1 effects).
pub fn ee_scenario_trigger_member(trigger: *mut c_void, member: u32, k: i64, i: i64, a: i64, b: i64) -> i64 {
    self::member(&mut GameTrHost, trigger as usize as i64, member, k, i, a, b)
}

/// `EESMTrigger::EvaluateUncaptured` on `trigger` with the conditions' host `host`.
pub fn ee_scenario_trigger_evaluate_member(host: &mut EeScenarioHost<'_>, trigger: *mut c_void, time: f32) {
    evaluate(host, &mut GameTrHost, trigger as usize as i64, time);
}

#[cfg(test)]
#[path = "trigger_members_tests.rs"]
mod tests;

#[cfg(test)]
mod entry_field_tests {
    use super::*;
    use crate::scenario::store;

    #[test]
    fn an_entry_s_members_on_its_record() {
        let c = store::new_cond_entry();
        let e = store::new_eff_entry();
        let (ca, ea) = (c.to_raw() as i64, e.to_raw() as i64);
        let mut at = |op: u32| if op == EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_AT { ca } else { ea };
        assert_eq!(entry_field(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SET_FIRST, 5, &mut at), Some(1));
        assert_eq!(entry_field(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SET_SECOND, 9, &mut at), Some(9));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_SET_OPERATOR, -2, &mut at), Some(-2));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_SET_FIRST, 7, &mut at), Some(7));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_FIRST, 0, &mut at), Some(7));
        assert_eq!(entry_field(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SECOND, 0, &mut at), Some(9));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_COUNT, 0, &mut at), None);
        assert_eq!(entry_field(EE_SCENARIO_TR_FIELDS, 0, &mut at), None);
        assert!(store::cond_entry(c).unwrap().mIsNot && store::eff_entry(e).unwrap().mOperator == -2);
        store::remove_cond_entry(c);
        store::remove_eff_entry(e);
    }
}
