//! Live trigger editor actions, scenario records, sorting and navigation.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::screens::editor_world::current_manager;
use core::ffi::c_void;

use crate::screens::editor_trigx::{self as trgx, *};
use crate::screens::hud_direct::resource_string;

/// Look up trigger metadata from the handles produced by this editor request.
fn record(op: u32, p: [usize; 3]) -> Option<i32> {
    use crate::screens::editor_trigger::*;
    use ee_sim::ids::{ScenarioCondEntryId, ScenarioEffEntryId, ScenarioElementId};
    use ee_sim::scenario::store;
    const ON: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_ON as u32;
    const DURATION: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_DURATION as u32;
    const LOOPING: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_LOOPING as u32;
    const CINEMATIC: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_CINEMATIC as u32;
    let trigger = || {
        ScenarioElementId::from_raw(p[0] as u64)
            .and_then(|id| store::with_trigger(id, |t| t.mFields))
            .unwrap_or_default()
    };
    let calamity = || {
        super::ui_objects::ui().and_then(|ui| {
            crate::gamecpp::calamity_objects::calamity_class_fields(&ui.session.environment.calamities, p[0] as u64)
        })
    };
    Some(match op {
        EE_SCREENS_SETRX_CONDITION_NOT => ScenarioCondEntryId::from_raw(p[0] as u64)
            .and_then(|id| store::current_lists(|lists| lists.condition_entry(id).copied()))
            .is_some_and(|c| c.mIsNot) as i32,
        EE_SCREENS_SETRX_EFFECT_DELAY => ScenarioEffEntryId::from_raw(p[0] as u64)
            .and_then(|id| store::current_lists(|lists| lists.effect_entry(id).copied()))
            .map_or(0, |e| e.mDelay as i32),
        ON => trigger().mIsOn as i32,
        DURATION => trigger().mConditionDuration as i32,
        LOOPING => trigger().mIsLooping as i32,
        CINEMATIC => trigger().mIsInCinematic as i32,
        // a calamity class's and a graphic effect's records (their casts)
        EE_SCREENS_SEETX_CALAMITY_ID => calamity().map_or(0, |c| c.mID),
        EE_SCREENS_SEETX_CALAMITY_NAME => calamity().map_or(0, |c| c.mNameID),
        _ => return None,
    })
}

/// Keep raw name bytes for the selector models.
pub(crate) fn scenario_names(kind: ee_sim::scenario::lists::NameList) -> Vec<Vec<u8>> {
    use ee_sim::scenario::lists::names;
    let manager = current_manager().expect("live manager");
    names(manager, kind)
}

pub(crate) fn display_names(kind: ee_sim::scenario::lists::NameList) -> Vec<String> {
    scenario_names(kind).into_iter().map(|name| String::from_utf8_lossy(&name).into_owned()).collect()
}

/// `gWorld.mScenarioManager->GetEntry(list, index)` (0 past the end).
pub(crate) fn scenario_entry(list: ee_sim::scenario::lists::ScenarioElementKind, index: u32) -> usize {
    scenario_element(list, index).map_or(0, |id| id.to_raw() as usize)
}

pub(crate) fn scenario_element(
    list: ee_sim::scenario::lists::ScenarioElementKind,
    index: u32,
) -> Option<ee_sim::ids::ScenarioElementId> {
    ee_sim::scenario::store::current_lists(|lists| lists.list(list).get(index as usize).copied())
}

/// Resolve scenario elements by id and borrow the caller's text and object lists.
fn scenario(op: u32, call: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_trigger::*;
    use ee_sim::ids::{ScenarioCondEntryId, ScenarioEffEntryId, ScenarioElementId};
    use ee_sim::scenario::entry::*;
    use ee_sim::scenario::ids::EE_SCENARIO_SM_CONDITION_OBJECT;
    use ee_sim::scenario::lists::*;
    use ee_sim::scenario::store;
    use ee_sim::scenario::trigger_members::TriggerList;
    use ee_sim::world::unit_arrays::VecMember;
    const GET_CONDITIONS: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_CONDITIONS as u32;
    const GET_EFFECTS: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_EFFECTS as u32;
    const SET_ON: u32 = EE_SCREENS_SETRX_SET + EE_SCREENS_SETR_V_ON as u32;
    const SET_DURATION: u32 = EE_SCREENS_SETRX_SET + EE_SCREENS_SETR_V_DURATION as u32;
    const SET_LOOPING: u32 = EE_SCREENS_SETRX_SET + EE_SCREENS_SETR_V_LOOPING as u32;
    const SET_CINEMATIC: u32 = EE_SCREENS_SETRX_SET + EE_SCREENS_SETR_V_CINEMATIC as u32;
    const EFFECT_TEXT_END: u32 = EE_SCREENS_SEETX_EFFECT_TEXT + 5;
    const SET_EFFECT_TEXT_END: u32 = EE_SCREENS_SEETX_SET_EFFECT_TEXT + 5;
    const CONDITION_TEXT_END: u32 = EE_SCREENS_SEETX_CONDITION_TEXT + 2;
    const SET_CONDITION_TEXT_END: u32 = EE_SCREENS_SEETX_SET_CONDITION_TEXT + 2;
    const RECT_END: u32 = EE_SCREENS_SEARX_RECT + 3;
    let p = call.args;
    let e = p[0] as *mut c_void;
    let eid = || ScenarioElementId::from_raw(p[0] as u64).expect("live scenario element id");
    let input = call.input;
    let index = |v: i32| v as u32 as u32;
    let with_effect_text = |k: u32, f: &mut dyn FnMut(&mut ee_sim::wide_text::WideText)| {
        store::with_effect_mut(eid(), |r| {
            let s = match k {
                0 => &mut r.mNewName,
                1 => &mut r.mMessage,
                2 => &mut r.mFileName,
                3 => &mut r.mDescription,
                4 => &mut r.mText,
                _ => &mut r.mName,
            };
            f(s);
        });
    };
    let with_condition_text = |k: u32, f: &mut dyn FnMut(&mut ee_sim::wide_text::WideText)| {
        store::with_condition_mut(eid(), |r| {
            let s = match k {
                0 => &mut r.mChatText,
                1 => &mut r.mText,
                _ => &mut r.mName,
            };
            f(s);
        });
    };
    let lists = || LiveLists::new(current_manager().expect("live manager"));
    Some(match op {
        // ee_screenscpp_seetx: the elements and their texts
        EE_SCREENS_SEETX_OBJECT => call.found(scenario_entry(ScenarioElementKind::Objects, index(i[0]))),
        EE_SCREENS_SEETX_OBJECT_NAME => {
            let b = store::with_object(eid(), |o| o.mName.bytes_vec()).unwrap_or_default();
            call.write(&b)
        }
        EE_SCREENS_SEETX_TRIGGER => call.found(scenario_entry(ScenarioElementKind::Triggers, index(i[0]))),
        EE_SCREENS_SEETX_TRIGGER_NAME => {
            let b = store::with_trigger(eid(), |t| t.mName.bytes_vec()).unwrap_or_default();
            call.write(&b)
        }
        EE_SCREENS_SEETX_EFFECT_ENTRY => call.found(scenario_entry(ScenarioElementKind::Effects, index(i[0]))),
        EE_SCREENS_SEETX_CONDITION_ENTRY => call.found(scenario_entry(ScenarioElementKind::Conditions, index(i[0]))),
        EE_SCREENS_SEETX_EFFECT_TEXT..=EFFECT_TEXT_END => {
            let mut b = Vec::new();
            with_effect_text(op - EE_SCREENS_SEETX_EFFECT_TEXT, &mut |s| b.extend_from_slice(&s.bytes_vec()));
            call.write(&b)
        }
        EE_SCREENS_SEETX_SET_EFFECT_TEXT..=SET_EFFECT_TEXT_END => {
            with_effect_text(op - EE_SCREENS_SEETX_SET_EFFECT_TEXT, &mut |s| s.assign_bytes(input));
            0
        }
        EE_SCREENS_SEETX_CONDITION_TEXT..=CONDITION_TEXT_END => {
            let mut b = Vec::new();
            with_condition_text(op - EE_SCREENS_SEETX_CONDITION_TEXT, &mut |s| b.extend_from_slice(&s.bytes_vec()));
            call.write(&b)
        }
        EE_SCREENS_SEETX_SET_CONDITION_TEXT..=SET_CONDITION_TEXT_END => {
            with_condition_text(op - EE_SCREENS_SEETX_SET_CONDITION_TEXT, &mut |s| s.assign_bytes(input));
            0
        }
        EE_SCREENS_SEETX_SET_OBJECTS => {
            store::with_effect_mut(eid(), |ef| ef.mObjects.assign(call.ids));
            0
        }
        // the manager's lists
        EE_SCREENS_SEETX_SM_SORT => {
            ee_sim::scenario::lists::sort(&mut lists(), ScenarioElementKind::from_slot(i[0] as u32));
            0
        }
        EE_SCREENS_SEETX_SM_MOVE => {
            ee_sim::scenario::lists::move_entry(
                &mut lists(),
                ScenarioElementKind::from_slot(i[0] as u32),
                index(i[1]),
                i[2] != 0,
            );
            0
        }
        EE_SCREENS_SEETX_SM_DELETE => {
            ee_sim::scenario::lists::delete(&mut lists(), ScenarioElementKind::from_slot(i[0] as u32), index(i[1]));
            0
        }
        EE_SCREENS_SEETX_SM_DUPLICATE => {
            ee_sim::scenario::lists::duplicate(&mut lists(), ScenarioElementKind::from_slot(i[0] as u32), index(i[1]));
            0
        }
        EE_SCREENS_SEETX_SM_NEW => {
            ee_sim::scenario::lists::new(&mut lists(), ScenarioElementKind::from_slot(i[0] as u32));
            0
        }
        // ee_screenscpp_seobx: the object
        EE_SCREENS_SEOBX_SET_PARENT => {
            ee_scenario_en_object_set_parent(e, i[1] as i32);
            0
        }
        EE_SCREENS_SEOBX_SET_NAME => {
            ee_scenario_en_object_set_name(e, input);
            0
        }
        // ee_screenscpp_setrx: the trigger and its entries
        EE_SCREENS_SETRX_SET_NAME => {
            store::with_trigger_mut(eid(), |tr| tr.mName.assign_bytes(input));
            0
        }
        EE_SCREENS_SETRX_SET_TEXT => {
            store::with_trigger_mut(eid(), |tr| tr.mText.assign_bytes(input));
            0
        }
        EE_SCREENS_SETRX_NAME => {
            let b = store::with_trigger(eid(), |t| t.mName.bytes_vec()).unwrap_or_default();
            call.write(&b)
        }
        EE_SCREENS_SETRX_TEXT => {
            let b = store::with_trigger(eid(), |t| t.mText.bytes_vec()).unwrap_or_default();
            call.write(&b)
        }
        EE_SCREENS_SETRX_CONDITION => call.found(
            store::with_trigger(eid(), |t| {
                t.mConditions.items.get(i[0] as u32 as usize).map_or(0, |id| id.to_raw() as usize)
            })
            .unwrap_or_default(),
        ),
        EE_SCREENS_SETRX_EFFECT => call.found(
            store::with_trigger(eid(), |t| {
                t.mEffects.items.get(i[0] as u32 as usize).map_or(0, |id| id.to_raw() as usize)
            })
            .unwrap_or_default(),
        ),
        EE_SCREENS_SETRX_CONDITION_VALUE => ScenarioCondEntryId::from_raw(p[0] as u64)
            .and_then(|id| store::current_lists(|lists| lists.condition_entry(id).copied()))
            .map_or(0, |c| c.mValue as i32),
        EE_SCREENS_SETRX_CONDITION_OPERATOR => ScenarioCondEntryId::from_raw(p[0] as u64)
            .and_then(|id| store::current_lists(|lists| lists.condition_entry(id).copied()))
            .map_or(0, |c| c.mOperator as i32),
        EE_SCREENS_SETRX_EFFECT_INDEX => ScenarioEffEntryId::from_raw(p[0] as u64)
            .and_then(|id| store::current_lists(|lists| lists.effect_entry(id).copied()))
            .map_or(0, |e| e.mEffectIndex as i32),
        EE_SCREENS_SETRX_EFFECT_OPERATOR => ScenarioEffEntryId::from_raw(p[0] as u64)
            .and_then(|id| store::current_lists(|lists| lists.effect_entry(id).copied()))
            .map_or(0, |e| e.mOperator as i32),
        EE_SCREENS_SETRX_SET_CONDITION_OPERATOR | EE_SCREENS_SETRX_SET_EFFECT_OPERATOR => {
            let k =
                if op == EE_SCREENS_SETRX_SET_EFFECT_OPERATOR { TriggerList::Effects } else { TriggerList::Conditions };
            store::edit_trigger(eid(), |mut entries| entries.set_operator(k, i[0] as u32 as usize, i[1]));
            0
        }
        EE_SCREENS_SETRX_DELETE_CONDITION | EE_SCREENS_SETRX_DELETE_EFFECT => {
            let k = if op == EE_SCREENS_SETRX_DELETE_EFFECT { TriggerList::Effects } else { TriggerList::Conditions };
            store::edit_trigger(eid(), |mut entries| entries.delete(k, i[0] as u32 as usize));
            0
        }
        EE_SCREENS_SETRX_CONDITION_IS_OBJECT => store::current_lists(|lists| {
            lists
                .element(ScenarioElementKind::Conditions, index(i[0]) as usize)
                .and_then(|e| e.as_condition())
                .is_some_and(|c| c.mFields.mType == EE_SCENARIO_SM_CONDITION_OBJECT as u32) as i32
        }),
        EE_SCREENS_SETRX_CONDITION_COUNT => {
            store::current_lists(|lists| lists.list(ScenarioElementKind::Conditions).len() as u32 as i32)
        }
        GET_CONDITIONS => store::with_trigger(eid(), |t| t.mConditions.items.len() as i32).unwrap_or(0),
        GET_EFFECTS => store::with_trigger(eid(), |t| t.mEffects.items.len() as i32).unwrap_or(0),
        SET_ON => {
            store::with_trigger_mut(eid(), |t| t.mFields.mIsOn = i[0] != 0);
            0
        }
        SET_DURATION => {
            store::with_trigger_mut(eid(), |t| t.mFields.mConditionDuration = i[0] as i32 as u32);
            0
        }
        SET_LOOPING => {
            store::with_trigger_mut(eid(), |t| t.mFields.mIsLooping = i[0] != 0);
            0
        }
        SET_CINEMATIC => {
            store::with_trigger_mut(eid(), |t| t.mFields.mIsInCinematic = i[0] != 0);
            0
        }
        EE_SCREENS_SETRX_SET_CONDITION => {
            store::edit_trigger(eid(), |mut entries| {
                entries.set_condition(i[0] as u32 as usize, i[1] != 0, i[2] as u32)
            });
            0
        }
        EE_SCREENS_SETRX_SET_EFFECT => {
            store::edit_trigger(eid(), |mut entries| {
                entries.set_effect(i[0] as u32 as usize, i[1] as u32, i[2] as u32)
            });
            0
        }
        // ee_screenscpp_searx: the area
        EE_SCREENS_SEARX_AREA => call.found(scenario_entry(ScenarioElementKind::Areas, i[0] as u32)),
        EE_SCREENS_SEARX_NAME => {
            let b = store::with_area(eid(), |a| a.mName.bytes_vec()).unwrap_or_default();
            call.write(&b)
        }
        EE_SCREENS_SEARX_TEXT => {
            let b = store::with_area(eid(), |a| a.mText.bytes_vec()).unwrap_or_default();
            call.write(&b)
        }
        EE_SCREENS_SEARX_RECT..=RECT_END => {
            let r = store::with_area(eid(), |a| a.mFields.mRect).unwrap_or_default();
            f[0] = [r.mLeft, r.mTop, r.mRight, r.mBottom][(op - EE_SCREENS_SEARX_RECT) as usize];
            0
        }
        EE_SCREENS_SEARX_ANCHOR_X => store::with_area(eid(), |a| a.mFields.mAnchor.mX as i32).unwrap_or(0),
        EE_SCREENS_SEARX_ANCHOR_Y => store::with_area(eid(), |a| a.mFields.mAnchor.mY as i32).unwrap_or(0),
        EE_SCREENS_SEARX_HAS => {
            store::with_area(eid(), |a| (a.mFields.mHasRectangle as i32) | ((a.mFields.mHasAnchor as i32) << 1))
                .unwrap_or(0)
        }
        EE_SCREENS_SEARX_SELECT_MODE => store::with_area(eid(), |a| a.mFields.mSelectMode as i32).unwrap_or(0),
        EE_SCREENS_SEARX_SET_NAME => {
            store::with_area_mut(eid(), |a| a.mName.assign_bytes(input));
            0
        }
        EE_SCREENS_SEARX_SET_TEXT => {
            store::with_area_mut(eid(), |a| a.mText.assign_bytes(input));
            0
        }
        EE_SCREENS_SEARX_SET_SELECT_MODE => {
            store::with_area_mut(eid(), |a| a.mFields.mSelectMode = i[0] as _);
            0
        }
        EE_SCREENS_SEARX_SET_RECT => {
            ee_scenario_en_area_set_rectangle(e, f[0], f[1], f[2], f[3]);
            0
        }
        EE_SCREENS_SEARX_SET_ANCHOR => {
            ee_scenario_en_area_set_anchor(e, i[0] as i32, i[1] as i32);
            0
        }
        _ => return None,
    })
}

/// One statement of the family: a toolkit call answered here, else its file's C++ statement host.
fn statement(op: u32, call: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let p = call.args;
    match op {
        EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT => {
            crate::screens::editor_form_ffi::set_trigger_text(i[1] != 0, call.input);
            0
        }
        EE_SCREENS_TRGX_R_TRIGGER_NAME => {
            call.write(&crate::screens::editor_form_ffi::editor_snapshot().trigger_draft.name)
        }
        EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION => {
            call.write(&crate::screens::editor_form_ffi::editor_snapshot().trigger_draft.description)
        }
        EE_SCREENS_TRGX_R_STRING => match resource_string(i[0] as u32 as i64) {
            Some(t) => call.write(t),
            None => -1,
        },
        EE_SCREENS_TRGX_R_SETS_SUB_SELECT => {
            if let Some(tab) = crate::screens::editor_groups_ffi::trigger_tab(p[0]) {
                tab.select(i[0] as u32, i[1]);
            }
            0
        }
        EE_SCREENS_TRGX_R_SETS_CALL => {
            crate::screens::editor_calls::sets_call(p[0], i[0] as u32, i[1] as u32);
            0
        }
        _ => {
            if let Some(r) = scenario(op, call, i, f) {
                return r;
            }
            if let Some(r) = record(op, p) {
                return r;
            }
            use crate::screens::editor_hosts as hosts;
            match op {
                0..=199 => hosts::seetx(op, call, i),
                200..=299 => hosts::seobx(op, p, i, f),
                300..=399 => hosts::setrx(op, call),
                400..=499 => hosts::setsx(op, f),
                EE_SCREENS_SEARX_TILE_AT => call.found(hosts::area_tile_at()),
                500..=599 => hosts::searx(op, p, i, f),
                _ => 0,
            }
        }
    }
}

/// The live statements as the compositions take them.
fn live() -> impl FnMut(u32, &mut Statement<'_>, &mut [i32; 4], &mut [f32; 4]) -> i32 {
    statement
}

// ---- the hosts' entries (after editor_direct's toolkit answers; `None`: the C++ host's)

/// The effect (`condition` false) or condition screen's generic host.
pub(crate) fn seet(condition: bool, op: u32, p: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::seet(&mut live(), condition, op, p, i, f)
}

/// The object screen's host.
pub(crate) fn seob(op: u32, p: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::seob(&mut live(), op, p, i, f)
}

/// The trigger screen's host.
pub(crate) fn setr(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    trgx::setr(&mut live(), op, p, i)
}

/// Switch between the full editor and trigger panel view.
pub(crate) fn sets_view(editor: usize, enter: bool, camera: &ee_sim::world::camera_targets::CameraTargets) {
    trgx::sets_view(&mut live(), editor, enter, camera)
}

/// The area screen's host.
pub(crate) fn sear(op: u32, i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::sear(&mut live(), op, i, f)
}

// ---- the C ABI (the C++ that still calls these by name forwards here)

/// `EESETriggerJump(kind, selection)` ([`trigger_jump`]).
pub fn ee_screens_trgx_trigger_jump(kind: u32, selection: u32) {
    trgx::trigger_jump(&mut live(), kind, selection);
}

#[cfg(test)]
mod record_tests {
    use super::*;
    use ee_sim::scenario::{lists::ScenarioElementKind, store};

    #[test]
    fn record_statements_read_the_trigger_entries() {
        let trigger = store::new_element(ScenarioElementKind::Triggers);
        store::edit_trigger(trigger, |mut entries| {
            entries.set_condition(0, true, 0);
            entries.set_effect(0, 0xffff_fffe, 0);
        });
        let (w, e) = store::with_trigger(trigger, |t| (t.mConditions.items[0], t.mEffects.items[0])).unwrap();
        assert_eq!(record(EE_SCREENS_SETRX_CONDITION_NOT, [w.to_raw() as usize, 0, 0]), Some(1));
        assert_eq!(
            record(EE_SCREENS_SETRX_EFFECT_DELAY, [e.to_raw() as usize, 0, 0]),
            Some(-2),
            "(int32_t) of the delay"
        );
        store::remove_element(trigger);
        assert_eq!(record(u32::MAX, [0; 3]), None);
    }
}
