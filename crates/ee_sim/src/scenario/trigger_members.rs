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

/// One statement: `x(op, trigger, i, v)`.
pub type TrX<'a> = dyn FnMut(u32, i64, i64, i64) -> i64 + 'a;

/// List k's statement base (0 the conditions, 1 the effects).
pub fn list(k: i64) -> u32 {
    if k == 0 {
        EE_SCENARIO_TR_CONDITIONS
    } else {
        EE_SCENARIO_TR_EFFECTS
    }
}

fn with_fields<R>(x: &mut TrX, t: i64, f: impl FnOnce(&mut EeScenarioTriggerFields) -> R) -> R {
    let ptr =
        core::ptr::with_exposed_provenance_mut::<EeScenarioTriggerFields>(x(EE_SCENARIO_TR_FIELDS, t, 0, 0) as usize);
    // SAFETY: the trigger's live record, borrowed only for `f` (no host calls inside `f`)
    f(unsafe { &mut *ptr })
}

/// `EESMTrigger::EESMTrigger`: empty texts, on, no condition duration, one entry of each kind (all 0), id 0.
pub fn construct(x: &mut TrX, t: i64) {
    x(EE_SCENARIO_TR_NAME_EMPTY, t, 0, 0);
    x(EE_SCENARIO_TR_TEXT_EMPTY, t, 0, 0);
    with_fields(x, t, |f| {
        f.mIsOn = true;
        f.mHasFired = false;
        f.mIsInCinematic = false;
        f.mIsLooping = false;
        f.mConditionDuration = 0;
        f.mConditionStartTime = 0;
    });
    for k in 0..2 {
        x(list(k) + EE_SCENARIO_TR_PUSH_NEW, t, 0, 0);
        set_entry(x, t, k, 0, 0, 0);
        set_operator(x, t, k, 0, 0);
    }
    with_fields(x, t, |f| f.mID = 0);
}

/// `EESMTrigger::~EESMTrigger`: every wrapper deleted, the last first.
pub fn destroy(x: &mut TrX, t: i64) {
    for k in 0..2 {
        let b = list(k);
        while x(b + EE_SCENARIO_TR_COUNT, t, 0, 0) > 0 {
            if x(b + EE_SCENARIO_TR_BACK_EXISTS, t, 0, 0) != 0 {
                x(b + EE_SCENARIO_TR_DELETE_BACK, t, 0, 0);
            }
            x(b + EE_SCENARIO_TR_POP, t, 0, 0);
        }
    }
}

/// `EESMTrigger::Copy`: the texts, the entries, and the numbers but the condition start time.
pub fn copy(x: &mut TrX, t: i64, from: i64) {
    x(EE_SCENARIO_TR_COPY_NAME, t, from, 0);
    x(EE_SCENARIO_TR_COPY_TEXT, t, from, 0);
    copy_entries(x, t, 0, from);
    copy_entries(x, t, 1, from);
    let s = with_fields(x, from, |g| *g);
    with_fields(x, t, |f| {
        f.mIsOn = s.mIsOn;
        f.mHasFired = s.mHasFired;
        f.mIsLooping = s.mIsLooping;
        f.mConditionDuration = s.mConditionDuration;
        f.mID = s.mID;
        f.mIsInCinematic = s.mIsInCinematic;
    });
}

/// `DeleteCondition` / `DeleteEffect`: the wrapper freed and erased; the new last one ends the chain.
pub fn delete_entry(x: &mut TrX, t: i64, k: i64, i: i64) {
    let b = list(k);
    x(b + EE_SCENARIO_TR_DELETE_AT, t, i, 0);
    x(b + EE_SCENARIO_TR_ERASE, t, i, 0);
    if i as u32 as u64 == x(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u64 {
        x(b + EE_SCENARIO_TR_SET_OPERATOR, t, i - 1, OPERATOR_END);
    }
}

/// `SetCondition(i, not, condition)` / `SetEffect(i, delay, effect)`.
pub fn set_entry(x: &mut TrX, t: i64, k: i64, i: i64, first: i64, second: i64) {
    let b = list(k);
    x(b + EE_SCENARIO_TR_SET_FIRST, t, i, first);
    x(b + EE_SCENARIO_TR_SET_SECOND, t, i, second);
}

/// `SetConditionOperator` / `SetEffectOperator`: a new wrapper after the last when it gets an operator.
pub fn set_operator(x: &mut TrX, t: i64, k: i64, i: i64, op: i64) {
    let b = list(k);
    // (the index an unsigned long, the size a size_t minus one)
    let last = (x(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u64).wrapping_sub(1);
    if i as u32 as u64 == last && op as i32 != 0 {
        x(b + EE_SCENARIO_TR_PUSH_NEW, t, 0, 0);
    }
    x(b + EE_SCENARIO_TR_SET_OPERATOR, t, i, op);
}

/// `CopyConditions` / `CopyEffects` of trigger `from`'s list: down to one entry, then each entry and operator.
pub fn copy_entries(x: &mut TrX, t: i64, k: i64, from: i64) {
    let b = list(k);
    while x(b + EE_SCENARIO_TR_COUNT, t, 0, 0) > 1 {
        delete_entry(x, t, k, 1);
    }
    let mut i = 0;
    while (i as u64) < x(b + EE_SCENARIO_TR_COUNT, from, 0, 0) as u64 {
        let first = x(b + EE_SCENARIO_TR_FIRST, from, i, 0);
        let second = x(b + EE_SCENARIO_TR_SECOND, from, i, 0);
        set_entry(x, t, k, i, first, second);
        let op = x(b + EE_SCENARIO_TR_OPERATOR, from, i, 0);
        set_operator(x, t, k, i, op);
        i += 1;
    }
}

/// `GetCondition` / `GetEffect`: the wrapper, or null past the end.
pub fn get_entry(x: &mut TrX, t: i64, k: i64, i: i64) -> i64 {
    let b = list(k);
    if (i as u32 as u64) < x(b + EE_SCENARIO_TR_COUNT, t, 0, 0) as u64 {
        x(b + EE_SCENARIO_TR_AT, t, i, 0)
    } else {
        0
    }
}

/// `EvaluateUncaptured`: the trigger's state and entries through trigger.rs `evaluate`; the new state stored, the
/// timed effects added.
pub fn evaluate<H: Host>(host: &mut H, x: &mut TrX, t: i64, time: f32) {
    let n = with_fields(x, t, |f| *f);
    let mut state = EeScenarioTriggerState {
        is_on: n.mIsOn,
        has_fired: n.mHasFired,
        is_looping: n.mIsLooping,
        is_in_cinematic: n.mIsInCinematic,
        condition_duration: n.mConditionDuration as u32,
        condition_start_time: n.mConditionStartTime as u32,
    };
    let conditions: Vec<EeScenarioConditionEntry> = (0..x(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_COUNT, t, 0, 0))
        .map(|i| EeScenarioConditionEntry {
            condition: x(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SECOND, t, i, 0) as u32,
            op: x(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_OPERATOR, t, i, 0) as i32,
            is_not: x(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_FIRST, t, i, 0) != 0,
        })
        .collect();
    let effects: Vec<EeScenarioEffectEntry> = (0..x(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_COUNT, t, 0, 0))
        .map(|i| EeScenarioEffectEntry {
            op: x(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_OPERATOR, t, i, 0) as i32,
            delay: x(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_FIRST, t, i, 0) as u32,
            effect: x(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_SECOND, t, i, 0) as u32,
        })
        .collect();
    let cinematic = x(EE_SCENARIO_TR_WORLD_CINEMATIC, t, 0, 0) != 0;
    let mut timed = Vec::new();
    trigger::evaluate(host, &mut state, cinematic, &conditions, &effects, time, &mut timed);
    with_fields(x, t, |f| {
        f.mIsOn = state.is_on;
        f.mHasFired = state.has_fired;
        f.mConditionStartTime = state.condition_start_time as _;
    });
    for e in timed {
        x(EE_SCENARIO_TR_ADD_TIMED, t, e.effect as i64, e.time as i64);
    }
}

/// One member by `member` (`EE_SCENARIO_TRM_*`) over the statements `x`.
pub fn member(x: &mut TrX, t: i64, member: u32, k: i64, i: i64, a: i64, b: i64) -> i64 {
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
/// entry's record (fields.rs `EeScenarioTConditionWrapper`, `EeScenarioTEffectWrapper`) found by `at(list + TR_AT)`;
/// None for another statement. A condition's first is `mIsNot`, its second `mValue`; an effect's `mDelay` and
/// `mEffectIndex`.
fn entry_field(op: u32, v: i64, at: &mut dyn FnMut(u32) -> i64) -> Option<i64> {
    use crate::scenario::fields::{EeScenarioTConditionWrapper as C, EeScenarioTEffectWrapper as E};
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
    let w = at(base + EE_SCENARIO_TR_AT) as usize;
    // SAFETY: the trigger's live entry `i` (the list's record)
    Some(unsafe {
        if base == EE_SCENARIO_TR_CONDITIONS {
            let c = &mut *core::ptr::with_exposed_provenance_mut::<C>(w);
            match member {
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
            }
        } else {
            let e = &mut *core::ptr::with_exposed_provenance_mut::<E>(w);
            match member {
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
            }
        }
    })
}

/// A statement on the trigger record `t` (elements.rs `EESMTrigger`), entry `i`, value `v`; None for the world's
/// (`EE_SCENARIO_TR_ADD_TIMED`, `EE_SCENARIO_TR_WORLD_CINEMATIC`).
fn record(op: u32, t: i64, i: i64, v: i64) -> Option<i64> {
    use crate::scenario::elements::EESMTrigger;
    use crate::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};
    use crate::world::unit_arrays::RawArray;
    // SAFETY: the statements' contract: `t` a live trigger record (and `i` another for the copies)
    let tr = unsafe { &mut *core::ptr::with_exposed_provenance_mut::<EESMTrigger>(t as usize) };
    if let Some(r) = entry_field(op, v, &mut |at| {
        if at == EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_AT {
            tr.mConditions.as_slice()[i as usize] as usize as i64
        } else {
            tr.mEffects.as_slice()[i as usize] as usize as i64
        }
    }) {
        return Some(r);
    }
    /// One list's statement (its boxed entries).
    fn on<L: RawArray<T = *mut W>, W: Default>(l: &mut L, n: u32, i: usize) -> i64 {
        match n {
            EE_SCENARIO_TR_COUNT => return l.len() as i64,
            EE_SCENARIO_TR_PUSH_NEW => l.push(Box::into_raw(Box::<W>::default())),
            EE_SCENARIO_TR_BACK_EXISTS => return !l.as_slice()[l.len() - 1].is_null() as i64,
            EE_SCENARIO_TR_DELETE_BACK | EE_SCENARIO_TR_DELETE_AT => {
                let idx = if n == EE_SCENARIO_TR_DELETE_BACK { l.len() - 1 } else { i };
                // SAFETY: the list's own boxed entry, freed once (the pop or erase follows)
                drop(unsafe { Box::from_raw(l.as_slice()[idx]) });
            }
            EE_SCENARIO_TR_POP => drop(l.with(|v| v.pop())),
            EE_SCENARIO_TR_ERASE => drop(l.with(|v| v.remove(i))),
            _ => return l.as_slice()[i] as usize as i64,
        }
        0
    }
    let other = || core::ptr::with_exposed_provenance::<EESMTrigger>(i as usize);
    // SAFETY: as above; the strings are live
    Some(unsafe {
        match op {
            EE_SCENARIO_TR_FIELDS => core::ptr::from_mut(&mut tr.mFields) as usize as i64,
            EE_SCENARIO_TR_NAME_EMPTY => {
                tr.mName.assign_str("");
                0
            }
            EE_SCENARIO_TR_TEXT_EMPTY => {
                tr.mText.assign_str("");
                0
            }
            EE_SCENARIO_TR_COPY_NAME => {
                tr.mName.assign(&(*other()).mName);
                0
            }
            EE_SCENARIO_TR_COPY_TEXT => {
                tr.mText.assign(&(*other()).mText);
                0
            }
            EE_SCENARIO_TR_ADD_TIMED | EE_SCENARIO_TR_WORLD_CINEMATIC => return None,
            _ if op < EE_SCENARIO_TR_EFFECTS => {
                on::<_, EeScenarioTConditionWrapper>(&mut tr.mConditions, op - EE_SCENARIO_TR_CONDITIONS, i as usize)
            }
            _ => on::<_, EeScenarioTEffectWrapper>(&mut tr.mEffects, op - EE_SCENARIO_TR_EFFECTS, i as usize),
        }
    })
}

/// The statements on the trigger records (elements.rs) and the world.
pub fn game(op: u32, t: i64, i: i64, v: i64) -> i64 {
    if let Some(r) = record(op, t, i, v) {
        return r;
    }
    #[cfg(not(test))]
    {
        use crate::scenario::elements::EESMTrigger;
        use crate::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER, EE_SCENARIO_EN_MANAGER_TIMED};
        match op {
            // `gWorld.mScenarioManager->AddTimedEffect(i, v, mIsInCinematic)`
            EE_SCENARIO_TR_ADD_TIMED => {
                let m = element_record(EE_SCENARIO_EN_MANAGER, 0);
                let queue = core::ptr::with_exposed_provenance_mut::<crate::scenario::manager::EeScenarioTimedQueue>(
                    element_record(EE_SCENARIO_EN_MANAGER_TIMED, m) as usize,
                );
                // SAFETY: the live trigger record and the manager's queue
                unsafe {
                    let cinematic =
                        (*core::ptr::with_exposed_provenance::<EESMTrigger>(t as usize)).mFields.mIsInCinematic;
                    (*queue).add(i as i32, v as u32, cinematic);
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

/// `EESMTrigger`'s member `member` (`EE_SCENARIO_TRM_*`) on `trigger`; k the list (0 conditions, 1 effects).
pub fn ee_scenario_trigger_member(trigger: *mut c_void, member: u32, k: i64, i: i64, a: i64, b: i64) -> i64 {
    self::member(&mut game, trigger as usize as i64, member, k, i, a, b)
}

/// `EESMTrigger::EvaluateUncaptured` on `trigger` with the conditions' host `host`.
pub fn ee_scenario_trigger_evaluate_member(host: &mut EeScenarioHost, trigger: *mut c_void, time: f32) {
    evaluate(host, &mut game, trigger as usize as i64, time);
}

#[cfg(test)]
#[path = "trigger_members_tests.rs"]
mod tests;

#[cfg(test)]
mod entry_field_tests {
    use super::*;
    use crate::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};

    #[test]
    fn an_entry_s_members_on_its_record() {
        let mut c = EeScenarioTConditionWrapper::default();
        let mut e = EeScenarioTEffectWrapper::default();
        let (ca, ea) = (core::ptr::from_mut(&mut c) as usize as i64, core::ptr::from_mut(&mut e) as usize as i64);
        let mut at = |op: u32| if op == EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_AT { ca } else { ea };
        assert_eq!(entry_field(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SET_FIRST, 5, &mut at), Some(1));
        assert_eq!(entry_field(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SET_SECOND, 9, &mut at), Some(9));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_SET_OPERATOR, -2, &mut at), Some(-2));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_SET_FIRST, 7, &mut at), Some(7));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_FIRST, 0, &mut at), Some(7));
        assert_eq!(entry_field(EE_SCENARIO_TR_CONDITIONS + EE_SCENARIO_TR_SECOND, 0, &mut at), Some(9));
        assert_eq!(entry_field(EE_SCENARIO_TR_EFFECTS + EE_SCENARIO_TR_COUNT, 0, &mut at), None);
        assert_eq!(entry_field(EE_SCENARIO_TR_FIELDS, 0, &mut at), None);
        assert!(c.mIsNot && e.mOperator == -2);
    }
}
