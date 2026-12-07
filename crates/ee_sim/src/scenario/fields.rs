//! The scenario elements' numbers as records the C++ classes derive from (`class EESMEffect : public
//! EeScenarioEffectFields`, ee/EESMEffect.h; the condition's and the object's the same): the fields keep their C++
//! names and types (`unsigned long`, `long`, `float`, `bool`), so every C++ reader is unchanged, and the defaults,
//! saves and index upkeep are these functions. The strings and id lists stay members of the C++ class (the
//! [`crate::stream`] reaches them by slot).

#![allow(non_snake_case)]
// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts to the 32-bit records are needed there
#![allow(clippy::unnecessary_cast)]

use crate::scenario::condition::EeScenarioCondition;
use crate::scenario::object::EeScenarioObjectFilter;

impl From<&EeScenarioConditionFields> for EeScenarioCondition {
    /// The condition's test record (each field as the C++'s 32-bit cast).
    fn from(c: &EeScenarioConditionFields) -> Self {
        EeScenarioCondition {
            kind: c.mType as u32,
            op: c.mOperator as u32,
            difficulty: c.mDifficulty as u32,
            diplomacy: c.mDiplomacy as u32,
            attribute: c.mAttribute as u32,
            other_attribute: c.mOtherAttribute as u32,
            technology: c.mTechnology as i32,
            amount: c.mAmount as u32,
            object_index: c.mObjectIndex as u32,
            player: c.mPlayer as u32,
            other_player: c.mOtherPlayer as u32,
            min_time: c.mMinTime as u32,
            max_time: c.mMaxTime as u32,
            hour: c.mHour as u32,
            trigger: c.mTrigger as u32,
            is_trigger_on: c.mIsTriggerOn,
            has_trigger_fired: c.mHasTriggerFired,
            uses_difficulty: c.mUsesDifficulty,
            uses_elapsed_time: c.mUsesElapsedTime,
            uses_hour: c.mUsesHour,
            uses_player_attribute: c.mUsesPlayerAttribute,
        }
    }
}

impl From<&EeScenarioObjectFields> for EeScenarioObjectFilter {
    /// The object's class filter (class, family, parent as the C++'s 32-bit casts).
    fn from(o: &EeScenarioObjectFields) -> Self {
        EeScenarioObjectFilter { class: o.mClass as u32, family: o.mFamily as u32, parent: o.mParent as u32 }
    }
}

/// `EESMEffect`'s numbers, in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScenarioEffectFields {
    pub mPlayerAttribute: u32,
    pub mDiplomacy: u32,
    pub mULD0: u32,
    pub mMessagePlayer: u32,
    pub mNewOwner: u32,
    pub mPlayer: u32,
    pub mDiplomacyPlayer: u32,
    pub mAIAction: u32,
    pub mAIAttribute: u32,
    pub mAIToggle: u32,
    pub mMediaAction: u32,
    pub mULF4: u32,
    pub mPlayerAction: u32,
    pub mTriggerState: u32,
    pub mType: u32,
    pub mObjectAction: u32,
    pub mAttributeMode: u32,
    pub mTechnology: i32,
    pub mFloatValue: f32,
    pub mIntValue1: i32,
    pub mIntValue2: i32,
    pub mAttributePlayer: i32,
    pub mTargetArea: u32,
    pub mTargetObject: u32,
    pub mPlacedEffect: u32,
    pub mPlaceArea: u32,
    pub mPlaceObject: u32,
    pub mDaylightHour: u32,
    pub mCycleTime: u32,
    pub mGameAction: u32,
    pub mDuration: u32,
    pub mTextObject: u32,
    pub mAttribute: u32,
    pub mAttributeAmount: u32,
    pub mAttributeUnitType: u32,
    pub mAttributeUnit: u32,
    pub mObject: u32,
    pub mStance: u32,
    pub mTaskAction: u32,
    pub mTaskArea: u32,
    pub mTaskObject: u32,
    pub mCivPoints: u32,
    pub mPlayerAttributeMode: u32,
    pub mPlayerAttributeAmount: u32,
    pub mLocationArea: u32,
    pub mLocationObject: u32,
    pub mTrigger: u32,
    pub mID: u32,
    pub mIsOn: bool,
    pub mUsesTargetArea: bool,
    pub mIsAttack: bool,
    pub mUsesFavorites: bool,
    pub mIsAddTarget: bool,
    pub mB18D: bool,
    pub mIsClearText: bool,
    pub mUsesLocationArea: bool,
    pub mUsesPercent: bool,
    pub mIsAddTechnology: bool,
    pub mUsesPlaceArea: bool,
    pub mB193: bool,
}

/// `EESMCondition`'s numbers, in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioConditionFields {
    pub mType: u32,
    pub mOperator: u32,
    pub mDifficulty: u32,
    pub mDiplomacy: u32,
    pub mAttribute: u32,
    pub mOtherAttribute: u32,
    pub mTechnology: i32,
    pub mAmount: u32,
    pub mObjectIndex: u32,
    pub mPlayer: u32,
    pub mOtherPlayer: u32,
    pub mMinTime: u32,
    pub mMaxTime: u32,
    pub mHour: u32,
    pub mTrigger: u32,
    pub mID: u32,
    pub mIsTriggerOn: bool,
    pub mHasTriggerFired: bool,
    pub mUsesDifficulty: bool,
    pub mUsesElapsedTime: bool,
    pub mUsesHour: bool,
    pub mUsesPlayerAttribute: bool,
}

/// `EESMTrigger`'s numbers, in the class's order (its condition and effect entries stay the C++'s).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioTriggerFields {
    pub mConditionDuration: u32,
    pub mConditionStartTime: u32,
    pub mID: u32,
    pub mIsOn: bool,
    pub mHasFired: bool,
    pub mIsLooping: bool,
    pub mIsInCinematic: bool,
}

/// One condition entry of a trigger (`EESMTConditionWrapper`; elements.rs `EESMTrigger` boxes it
/// value-initialized: every field 0, the operator `EE_SCENARIO_SM_TRIGGER_OPERATOR_END`): the condition's index,
/// the operator to the next entry, the negation.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioTConditionWrapper {
    pub mValue: u32,
    pub mOperator: i32,
    pub mIsNot: bool,
}

/// One effect entry of a trigger (`EESMTEffectWrapper`; boxed value-initialized
/// as the condition's): the operator to the next entry, the delay, the effect's index.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioTEffectWrapper {
    pub mOperator: i32,
    pub mDelay: u32,
    pub mEffectIndex: u32,
}

/// `EESMArea`'s saved values (a copy the C++ fills from its members and stores back): the anchor tile, the
/// rectangle, the flags, the select mode, the tiles' time and the id.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScenarioAreaSave {
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub has_rectangle: bool,
    pub has_anchor: bool,
    pub select_mode: u32,
    pub tiles_time: u32,
    pub id: u32,
}

/// `EESMDialogMessage`'s numbers, in the class's order (the text and the sound stay members of the C++ class).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeScenarioMessageFields {
    pub mScrollSpeed: i32,
    pub mUnitType: u32,
    pub mDuration: u32,
    pub mUnitID: u32,
    pub mIsCinematic: bool,
}

impl Default for EeScenarioMessageFields {
    /// The constructor's: no scroll speed (-1), the rest 0.
    fn default() -> Self {
        EeScenarioMessageFields { mScrollSpeed: -1, mUnitType: 0, mDuration: 0, mUnitID: 0, mIsCinematic: false }
    }
}

/// `EESMObject`'s numbers, in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioObjectFields {
    pub mOwner: u32,
    pub mFamily: u32,
    pub mClass: u32,
    pub mMinCount: u32,
    pub mMaxCount: u32,
    pub mArea: u32,
    pub mNearMode: u32,
    pub mNearObject: u32,
    pub mParent: u32,
    pub mAttribute: u32,
    pub mAttributeMin: u32,
    pub mAttributeMax: u32,
    pub mVisibleByPlayer: u32,
    pub mState: u32,
    pub mSelectedByPlayer: u32,
    pub mL64: u32,
    pub mInAreaCheck: u32,
    pub mNearCheck: u32,
    pub mHasAttributeCheck: u32,
    pub mVisibleByCheck: u32,
    pub mHasStateCheck: u32,
    pub mSelectedByCheck: u32,
    pub mIsSelectOnMap: bool,
    pub mIsDynamic: bool,
    pub mIsAttributePercent: bool,
}

/// `kSMEffectObject`, `kSMEffectNone` (ee_sim scenario::ids).
pub const EE_SCENARIO_EFFECT_NONE: u32 = 0;
pub const EE_SCENARIO_EFFECT_OBJECT: u32 = 1;
/// `kSMPlayerActionTotal`: Load moves a later player action down by 2, then to Victory (0).
pub const EE_SCENARIO_PLAYER_ACTION_TOTAL: u32 = 12;
/// `kSMUnitAttributeConstructionComplete`: files before 0.0xcd number the attributes after it 3 lower.
pub const EE_SCENARIO_ATTRIBUTE_CONSTRUCTION_COMPLETE: u32 = 16;
/// `(unsigned long)-1` as C++ stores it in memory (all bits set on every data model).
pub const EE_SCENARIO_NONE: u32 = u32::MAX;

/// `EESMEffect::Reset`'s numbers: an object Create effect, 20 s, player 7, the defaults of each action.
pub fn effect_defaults() -> EeScenarioEffectFields {
    EeScenarioEffectFields {
        mDuration: 0x14,
        mMessagePlayer: 7,
        mNewOwner: 7,
        mPlayer: 7,
        mDiplomacyPlayer: 8,
        mType: EE_SCENARIO_EFFECT_OBJECT,
        mDaylightHour: 0xf,
        mAttributePlayer: -1,
        mAttributeUnit: EE_SCENARIO_NONE,
        mCivPoints: 1,
        mIsClearText: true,
        mUsesLocationArea: true,
        mIsAddTechnology: true,
        mUsesPlaceArea: true,
        mULD0: 8,
        mIsAddTarget: true,
        ..Default::default()
    }
}

/// `EESMCondition`'s constructor's numbers: a player-attribute condition, players 7 and 8, attribute 2, operator 2,
/// difficulty 1.
pub fn condition_defaults() -> EeScenarioConditionFields {
    EeScenarioConditionFields {
        mType: 2,
        mPlayer: 7,
        mAttribute: 2,
        mOperator: 2,
        mOtherPlayer: 8,
        mOtherAttribute: 2,
        mDifficulty: 1,
        ..Default::default()
    }
}

/// `EESMObject`'s constructor's numbers: picked on the map, owner and selecting player 7, one unit, dynamic.
pub fn object_defaults() -> EeScenarioObjectFields {
    EeScenarioObjectFields {
        mIsSelectOnMap: true,
        mOwner: 7,
        mSelectedByPlayer: 7,
        mMinCount: 1,
        mMaxCount: 1,
        mIsDynamic: true,
        ..Default::default()
    }
}

/// `UIsNone32`: all 32 low bits set.
#[inline]
pub fn is_none32(value: u32) -> bool {
    value as u32 == u32::MAX
}

/// One index's upkeep after entries `old` and `new` swap, or after `old` is deleted (`new` none): the reference to
/// `old` follows it (to 0 on a delete), one to `new` goes to `old`, and on a delete a later one moves down.
pub fn renumber(index: &mut u32, old: u32, new: u32) {
    let value = *index;
    if value == old {
        *index = if !is_none32(new) { new } else { 0 };
    } else if value == new {
        *index = old;
    } else if is_none32(new) && value > old {
        *index = value - 1;
    }
}

/// What a renumbering follows (`EESMEffect::RenumberAreas`, `RenumberObjects`, `RenumberTriggers`; the condition's
/// and the object's).
pub const EE_SCENARIO_RENUMBER_AREAS: u32 = 0;
pub const EE_SCENARIO_RENUMBER_OBJECTS: u32 = 1;
pub const EE_SCENARIO_RENUMBER_TRIGGERS: u32 = 2;

/// The effect's references of a kind, in the original's order (the object list's entries after these: the C++
/// passes them to [`renumber`] one by one).
pub fn effect_renumber(f: &mut EeScenarioEffectFields, kind: u32, old: u32, new: u32) {
    match kind {
        EE_SCENARIO_RENUMBER_AREAS => {
            renumber(&mut f.mTaskArea, old, new);
            renumber(&mut f.mTargetArea, old, new);
            renumber(&mut f.mPlaceArea, old, new);
            renumber(&mut f.mLocationArea, old, new);
        }
        EE_SCENARIO_RENUMBER_OBJECTS => {
            renumber(&mut f.mObject, old, new);
            renumber(&mut f.mLocationObject, old, new);
            renumber(&mut f.mTaskObject, old, new);
            renumber(&mut f.mPlaceObject, old, new);
            renumber(&mut f.mTargetObject, old, new);
        }
        EE_SCENARIO_RENUMBER_TRIGGERS => renumber(&mut f.mTrigger, old, new),
        _ => {}
    }
}

/// The condition's references of a kind (objects: its object index; triggers: its trigger).
pub fn condition_renumber(f: &mut EeScenarioConditionFields, kind: u32, old: u32, new: u32) {
    match kind {
        EE_SCENARIO_RENUMBER_OBJECTS => renumber(&mut f.mObjectIndex, old, new),
        EE_SCENARIO_RENUMBER_TRIGGERS => renumber(&mut f.mTrigger, old, new),
        _ => {}
    }
}

/// The object's references of a kind (areas: its area; objects: its parent, then its near object).
pub fn object_renumber(f: &mut EeScenarioObjectFields, kind: u32, old: u32, new: u32) {
    match kind {
        EE_SCENARIO_RENUMBER_AREAS => renumber(&mut f.mArea, old, new),
        EE_SCENARIO_RENUMBER_OBJECTS => {
            renumber(&mut f.mParent, old, new);
            renumber(&mut f.mNearObject, old, new);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_entries_start_at_zero_with_the_end_operator() {
        use crate::scenario::ids::EE_SCENARIO_SM_TRIGGER_OPERATOR_END;
        let c = EeScenarioTConditionWrapper::default();
        let e = EeScenarioTEffectWrapper::default();
        assert_eq!((c.mValue, c.mOperator as i32, c.mIsNot), (0, EE_SCENARIO_SM_TRIGGER_OPERATOR_END, false));
        assert_eq!((e.mOperator as i32, e.mDelay, e.mEffectIndex), (EE_SCENARIO_SM_TRIGGER_OPERATOR_END, 0, 0));
    }

    #[test]
    fn message_defaults_are_the_constructors() {
        let m = EeScenarioMessageFields::default();
        assert_eq!((m.mScrollSpeed, m.mUnitType, m.mDuration, m.mUnitID, m.mIsCinematic), (-1, 0, 0, 0, false));
    }

    #[test]
    fn renumber_follows_a_swap_and_a_delete() {
        let none = EE_SCENARIO_NONE;
        let mut i: u32 = 3;
        renumber(&mut i, 3, 5);
        assert_eq!(i, 5);
        renumber(&mut i, 3, 5);
        assert_eq!(i, 3);
        renumber(&mut i, 3, none);
        assert_eq!(i, 0);
        let mut j: u32 = 7;
        renumber(&mut j, 3, none);
        assert_eq!(j, 6);
        renumber(&mut j, 9, none);
        assert_eq!(j, 6);
        // a none read from a file (32 bits) is none too
        let mut k: u32 = 4;
        renumber(&mut k, 2, 0xffff_ffff as u32);
        assert_eq!(k, 3);
        // a swap leaves an unrelated index
        renumber(&mut k, 1, 2);
        assert_eq!(k, 3);
    }

    #[test]
    fn the_defaults_are_the_constructors() {
        let e = effect_defaults();
        assert_eq!((e.mDuration, e.mType, e.mDaylightHour, e.mULD0, e.mCivPoints), (20, 1, 15, 8, 1));
        assert_eq!((e.mAttributePlayer, is_none32(e.mAttributeUnit), e.mPlayer, e.mDiplomacyPlayer), (-1, true, 7, 8));
        assert!(e.mIsAddTarget && e.mIsClearText && e.mUsesLocationArea && e.mIsAddTechnology && e.mUsesPlaceArea);
        assert!(!e.mIsOn && !e.mB18D && !e.mB193 && !e.mUsesPercent && e.mFloatValue == 0.0);
        let c = condition_defaults();
        assert_eq!((c.mType, c.mPlayer, c.mOtherPlayer, c.mAttribute, c.mOperator, c.mDifficulty), (2, 7, 8, 2, 2, 1));
        let o = object_defaults();
        assert_eq!((o.mOwner, o.mSelectedByPlayer, o.mMinCount, o.mMaxCount), (7, 7, 1, 1));
        assert!(o.mIsSelectOnMap && o.mIsDynamic && !o.mIsAttributePercent);
    }

    #[test]
    fn the_effect_renumbers_its_references_by_kind() {
        let mut f =
            EeScenarioEffectFields { mTaskArea: 4, mPlaceArea: 2, mObject: 4, mTrigger: 4, ..Default::default() };
        effect_renumber(&mut f, EE_SCENARIO_RENUMBER_AREAS, 2, EE_SCENARIO_NONE);
        assert_eq!((f.mTaskArea, f.mPlaceArea, f.mObject, f.mTrigger), (3, 0, 4, 4));
        effect_renumber(&mut f, EE_SCENARIO_RENUMBER_TRIGGERS, 4, 1);
        assert_eq!(f.mTrigger, 1);
        let mut o = EeScenarioObjectFields { mParent: 1, mNearObject: 2, mArea: 2, ..Default::default() };
        object_renumber(&mut o, EE_SCENARIO_RENUMBER_OBJECTS, 1, 2);
        assert_eq!((o.mParent, o.mNearObject, o.mArea), (2, 1, 2));
        let mut c = EeScenarioConditionFields { mObjectIndex: 5, mTrigger: 5, ..Default::default() };
        condition_renumber(&mut c, EE_SCENARIO_RENUMBER_OBJECTS, 0, EE_SCENARIO_NONE);
        assert_eq!((c.mObjectIndex, c.mTrigger), (4, 5));
    }
}
