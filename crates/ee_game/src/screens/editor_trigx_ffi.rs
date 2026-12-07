//! The live adapter of the trigger tab's composed host ops (`editor_trigx.rs`): the C++ statement hosts by range
//! (`ee_screenscpp_seetx` .. `_seinx`), the toolkit's calls (`EE_SCREENS_TRGX_R_*`) answered in Rust through
//! `ee_ui::direct`, the hosts' entries (an op composed, else `None` for the C++ host's) and the `extern "C"` the
//! C++ still calls (the place fills, the two sorts' comparisons, `EESETriggerJump`).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_base::ustring::{ee_uwstring_assign, EeUWideStringObj};
use ee_ui::comboobj::EeUiComboCall;
use ee_ui::controlobj::EeUiControlCall;
use ee_ui::direct::{self, Cpp};
use ee_ui::editobj::EeUiEditCall;
use ee_ui::obj::EeUiOp;

use crate::screens::editor_direct::{combo_append, edit_line, edit_set_text, list_append};
use crate::screens::editor_trigx::{self as trgx, *};
use crate::screens::hud_direct::{label_set_text, resource_string};

/// The `n` bytes at `p`.
///
/// # Safety
/// `p` holds `n` bytes (or `n` is not positive).
unsafe fn bytes(p: usize, n: i32) -> Vec<u8> {
    if n <= 0 || p == 0 {
        return Vec::new();
    }
    // SAFETY: the contract
    unsafe { core::slice::from_raw_parts(p as *const u8, n as usize) }.to_vec()
}

/// A text into the statement's buffer (p2, capacity i3): its whole length.
///
/// # Safety
/// p2 holds i3 bytes.
unsafe fn out(p: [usize; 3], i: &[i32; 4], t: &[u8]) -> i32 {
    let n = t.len().min(i[3].max(0) as usize);
    if n > 0 {
        // SAFETY: the contract
        unsafe { core::ptr::copy_nonoverlapping(t.as_ptr(), p[2] as *mut u8, n) };
    }
    t.len() as i32
}

/// The found object into the word p2 points at.
///
/// # Safety
/// p2 is an out word.
unsafe fn found(p: [usize; 3], v: usize) -> i32 {
    // SAFETY: the contract
    unsafe { *(p[2] as *mut usize) = v };
    0
}

/// A statement that only reads a member of a Rust record (were the statement hosts' cases): a unit class's, a tech
/// node's data's, a trigger's entries' and values; None for the C++'s.
///
/// # Safety
/// p0 is the live object the statement names.
unsafe fn record(op: u32, p: [usize; 3]) -> Option<i32> {
    use crate::gamecpp::records::uc_fields;
    use crate::screens::editor_trigger::*;
    use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_TRIGGER_FIELDS};
    use ee_sim::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper, EeScenarioTriggerFields};
    use ee_sim::tech::nodes::EeTechNodeDataFields;
    const ON: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_ON as u32;
    const DURATION: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_DURATION as u32;
    const LOOPING: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_LOOPING as u32;
    const CINEMATIC: u32 = EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_CINEMATIC as u32;
    // SAFETY: (every read) the live object's record, as the C++ statements read it
    unsafe {
        let class = || &*uc_fields(p[0]);
        // the node's `mData` (the record itself)
        let node = || &*((*ee_sim::tech::tree_objects::node(p[0] as usize)).mData as *const EeTechNodeDataFields);
        let trigger = || {
            &*(element_record(EE_SCENARIO_EN_TRIGGER_FIELDS, p[0] as u64) as usize as *const EeScenarioTriggerFields)
        };
        let calamity = || &*crate::gamecpp::records::kl_fields(p[0]);
        let graphic = || ee_render::gfx::effect_reads::GraphicEffect(p[0]).fields();
        Some(match op {
            EE_SCREENS_SEETX_CLASS_SELECTABLE => class().mIsScenarioSelectable as i32,
            EE_SCREENS_SEETX_CLASS_TYPE => class().mUnitType as i32,
            EE_SCREENS_SEETX_CLASS_DOMAINS => class().mDomains as i32,
            EE_SCREENS_SEETX_NODE_UNIT_CLASS => node().mUnitClass as i32,
            EE_SCREENS_SEETX_NODE_NAME_ID => node().mNameID as i32,
            EE_SCREENS_SEETX_NODE_ID => node().mID as i32,
            EE_SCREENS_SETRX_CONDITION_NOT => (*(p[0] as *const EeScenarioTConditionWrapper)).mIsNot as i32,
            EE_SCREENS_SETRX_EFFECT_DELAY => (*(p[0] as *const EeScenarioTEffectWrapper)).mDelay as i32,
            ON => trigger().mIsOn as i32,
            DURATION => trigger().mConditionDuration as i32,
            LOOPING => trigger().mIsLooping as i32,
            CINEMATIC => trigger().mIsInCinematic as i32,
            // a calamity class's and a graphic effect's records (their casts)
            EE_SCREENS_SEETX_CALAMITY_ID => calamity().mID as i32,
            EE_SCREENS_SEETX_CALAMITY_NAME => calamity().mNameID as i32,
            EE_SCREENS_SEETX_GRAPHIC_LISTED => graphic().mIsScenarioListed as i32,
            EE_SCREENS_SEETX_GRAPHIC_ID => graphic().mID as i32,
            EE_SCREENS_SEETX_GRAPHIC_NAME => graphic().mNameStringId as i32,
            _ => return None,
        })
    }
}

/// `s = UWideString(text)`: the text up to a NUL made a string, then assigned (`operator=(const UWideString&)`).
///
/// # Safety
/// `s` is a live string.
pub(crate) unsafe fn wide_set(s: &mut EeUWideStringObj, text: &[u8]) {
    let mut t = EeUWideStringObj::from_bytes(text);
    // SAFETY: both live; the temporary freed once
    unsafe {
        ee_uwstring_assign(s.rec, t.rec);
        t.free();
    }
}

/// `gWorld.mScenarioManager`.
pub(crate) fn scenario_manager() -> *mut c_void {
    use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
    element_record(EE_SCENARIO_EN_MANAGER, 0) as usize as *mut c_void
}

/// `gWorld.mScenarioManager->GetEntry(list, index)` (0 past the end).
pub(crate) fn scenario_entry(list: u32, index: u32) -> usize {
    let m = scenario_manager();
    ee_sim::scenario::entry::manager_lists(m).list(list).get(index as usize).copied().unwrap_or(0)
}

/// The ids `p` holds (`n` `uint32_t`s) as the C++ widened them (`std::vector<unsigned long>(p, p + n)`).
///
/// # Safety
/// `p` holds `n` ids (or `n` is not positive).
unsafe fn ids_in(p: usize, n: i32) -> Vec<u32> {
    if n <= 0 {
        return Vec::new();
    }
    // SAFETY: the contract
    unsafe { core::slice::from_raw_parts(p as *const u32, n as usize) }.iter().map(|&v| v as u32).collect()
}

thread_local! {
    /// `sSeobUnits`: the object's units `EE_SCREENS_SEOBX_UNITS_GET` keeps.
    static SEOB_UNITS: core::cell::RefCell<Vec<u32>> = const { core::cell::RefCell::new(Vec::new()) };
}

/// The statements on the scenario's records (were the statement hosts' cases: the elements' texts, numbers and
/// lists, the manager's lists), answered on the records; None for the C++'s.
///
/// # Safety
/// p0 is the live element the statement names; p1 i0 bytes of a text; p2 the out word or a buffer of i3 bytes.
unsafe fn scenario(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_trigger::*;
    use ee_sim::scenario::elements::EESMTrigger;
    use ee_sim::scenario::elements::{of_handle as of, EESMArea, EESMCondition, EESMEffect, EESMObject};
    use ee_sim::scenario::entry::*;
    use ee_sim::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};
    use ee_sim::scenario::ids::EE_SCENARIO_SM_CONDITION_OBJECT;
    use ee_sim::scenario::lists::*;
    use ee_sim::scenario::trigger_members::*;
    use ee_sim::world::unit_arrays::RawArray;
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
    let e = p[0] as *mut c_void;
    // a text passed in (p1's i0 bytes), an index as the C++'s `(unsigned long)(uint32_t)i[k]`, and the C++'s
    // `(int64_t)(unsigned long)i[k]` as the trigger's members take it
    // SAFETY: the statement's contract
    let text_in = || unsafe { bytes(p[1], i[0]) };
    let index = |v: i32| v as u32 as u32;
    let ul = |v: i32| v as u32 as i64;
    let none = core::ptr::null_mut();
    // SAFETY: (every read and write) the live element or manager the statement names, as the C++ statements did
    unsafe {
        let effect_text = |k: u32| -> &mut EeUWideStringObj {
            let r = of::<EESMEffect>(p[0]);
            match k {
                0 => &mut r.mNewName,
                1 => &mut r.mMessage,
                2 => &mut r.mFileName,
                3 => &mut r.mDescription,
                4 => &mut r.mText,
                _ => &mut r.mName,
            }
        };
        let condition_text = |k: u32| -> &mut EeUWideStringObj {
            let r = of::<EESMCondition>(p[0]);
            match k {
                0 => &mut r.mChatText,
                1 => &mut r.mText,
                _ => &mut r.mName,
            }
        };
        let trigger = || of::<EESMTrigger>(p[0]);
        let area = || of::<EESMArea>(p[0]);
        let member = |m: u32, k: i64, a: i64, b: i64, c: i64| ee_scenario_trigger_member(e, m, k, a, b, c);
        let manager = scenario_manager;
        use crate::tech_tree::objects::{get, global_tree, node_data};
        let tech = |id: i32| get(global_tree(), id as i32);
        let class = |k: i32| &*crate::gamecpp::records::uc_fields(crate::gamecpp::records::uc_at(k as usize));
        Some(match op {
            // ee_screenscpp_seetx: the elements and their texts
            EE_SCREENS_SEETX_OBJECT => found(p, scenario_entry(EE_SCENARIO_LIST_OBJECTS, index(i[0]))),
            EE_SCREENS_SEETX_OBJECT_NAME => out(p, i, of::<EESMObject>(p[0]).mName.bytes()),
            EE_SCREENS_SEETX_TRIGGER => found(p, scenario_entry(EE_SCENARIO_LIST_TRIGGERS, index(i[0]))),
            EE_SCREENS_SEETX_TRIGGER_NAME => out(p, i, trigger().mName.bytes()),
            EE_SCREENS_SEETX_EFFECT_ENTRY => found(p, scenario_entry(EE_SCENARIO_LIST_EFFECTS, index(i[0]))),
            EE_SCREENS_SEETX_CONDITION_ENTRY => found(p, scenario_entry(EE_SCENARIO_LIST_CONDITIONS, index(i[0]))),
            EE_SCREENS_SEETX_EFFECT_FIELDS => found(p, &mut of::<EESMEffect>(p[0]).mFields as *mut _ as usize),
            EE_SCREENS_SEETX_CONDITION_FIELDS => found(p, &mut of::<EESMCondition>(p[0]).mFields as *mut _ as usize),
            EE_SCREENS_SEETX_EFFECT_TEXT..=EFFECT_TEXT_END => {
                out(p, i, effect_text(op - EE_SCREENS_SEETX_EFFECT_TEXT).bytes())
            }
            EE_SCREENS_SEETX_SET_EFFECT_TEXT..=SET_EFFECT_TEXT_END => {
                wide_set(effect_text(op - EE_SCREENS_SEETX_SET_EFFECT_TEXT), &text_in());
                0
            }
            EE_SCREENS_SEETX_CONDITION_TEXT..=CONDITION_TEXT_END => {
                out(p, i, condition_text(op - EE_SCREENS_SEETX_CONDITION_TEXT).bytes())
            }
            EE_SCREENS_SEETX_SET_CONDITION_TEXT..=SET_CONDITION_TEXT_END => {
                wide_set(condition_text(op - EE_SCREENS_SEETX_SET_CONDITION_TEXT), &text_in());
                0
            }
            EE_SCREENS_SEETX_SET_OBJECTS => {
                let ids = ids_in(p[1], i[0]);
                of::<EESMEffect>(p[0]).mObjects.assign(&ids);
                0
            }
            // the manager's lists
            EE_SCREENS_SEETX_SM_SORT => {
                ee_scenario_en_list(manager(), EE_SCENARIO_LS_SORT, i[0] as u32, 0, 0, none);
                0
            }
            EE_SCREENS_SEETX_SM_MOVE => {
                let (a, b) = (index(i[1]) as i64, (i[2] != 0) as i64);
                ee_scenario_en_list(manager(), EE_SCENARIO_LS_MOVE, i[0] as u32, a, b, none);
                0
            }
            EE_SCREENS_SEETX_SM_DELETE => {
                ee_scenario_en_list(manager(), EE_SCENARIO_LS_DELETE, i[0] as u32, index(i[1]) as i64, 0, none);
                0
            }
            EE_SCREENS_SEETX_SM_DUPLICATE => {
                ee_scenario_en_list(manager(), EE_SCENARIO_LS_DUPLICATE, i[0] as u32, index(i[1]) as i64, 0, none);
                0
            }
            EE_SCREENS_SEETX_SM_NEW => {
                ee_scenario_en_list(manager(), EE_SCENARIO_LS_NEW, i[0] as u32, 0, 0, none);
                0
            }
            // the unit class table (`gUnitClassTable[i0]`'s presence and record)
            EE_SCREENS_SEETX_CLASS_EXISTS => (crate::gamecpp::records::uc_at(i[0] as usize) != 0) as i32,
            EE_SCREENS_SEETX_CLASS_NAME_ID => class(i[0]).mNameStringID as i32,
            EE_SCREENS_SEETX_CLASS_CATEGORY => class(i[0]).mCategory as i32,
            EE_SCREENS_SEETX_CLASS_SELECTABLE_AT => class(i[0]).mIsScenarioSelectable as i32,
            // the database tree (`gTechTree`, Rust's): node i0, its data's editor flags; the epochs
            EE_SCREENS_SEETX_TECH_NODE => found(p, tech(i[0])),
            EE_SCREENS_SEETX_TECH_SHOWN => (*node_data(tech(i[0]))).mShowInEditor as i32,
            EE_SCREENS_SEETX_TECH_NO_UNIT => !(*node_data(tech(i[0]))).mMakesUnit as i32,
            EE_SCREENS_SEETX_EPOCH_COUNT => ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32 as i32,
            // ee_screenscpp_seobx: the object
            EE_SCREENS_SEOBX_SET_PARENT => {
                ee_scenario_en_object_set_parent(e, i[1] as i32);
                0
            }
            EE_SCREENS_SEOBX_SET_NAME => {
                let mut name = EeUWideStringObj::from_bytes(&text_in());
                ee_scenario_en_object_set_name(e, core::ptr::from_ref(&name).cast());
                name.free();
                0
            }
            EE_SCREENS_SEOBX_SET_UNITS => {
                let ids = ids_in(p[1], i[0]);
                of::<EESMObject>(p[0]).mUnits.assign(&ids);
                0
            }
            EE_SCREENS_SEOBX_UNITS_GET => {
                let u = &of::<EESMObject>(p[0]).mUnits;
                let v =
                    if u.mCount == 0 { Vec::new() } else { core::slice::from_raw_parts(u.mData, u.mCount).to_vec() };
                SEOB_UNITS.with(|s| *s.borrow_mut() = v);
                0
            }
            EE_SCREENS_SEOBX_UNITS_COUNT => SEOB_UNITS.with(|s| s.borrow().len() as i32),
            EE_SCREENS_SEOBX_UNITS_AT => SEOB_UNITS.with(|s| s.borrow()[i[0] as usize] as i32),
            // ee_screenscpp_setrx: the trigger and its entries
            EE_SCREENS_SETRX_SET_NAME => {
                wide_set(&mut trigger().mName, &text_in());
                0
            }
            EE_SCREENS_SETRX_SET_TEXT => {
                wide_set(&mut trigger().mText, &text_in());
                0
            }
            EE_SCREENS_SETRX_NAME => out(p, i, trigger().mName.bytes()),
            EE_SCREENS_SETRX_TEXT => out(p, i, trigger().mText.bytes()),
            EE_SCREENS_SETRX_CONDITION => found(p, member(EE_SCENARIO_TRM_GET, 0, ul(i[0]), 0, 0) as usize),
            EE_SCREENS_SETRX_EFFECT => found(p, member(EE_SCENARIO_TRM_GET, 1, ul(i[0]), 0, 0) as usize),
            EE_SCREENS_SETRX_CONDITION_VALUE => (*(p[0] as *const EeScenarioTConditionWrapper)).mValue as i32,
            EE_SCREENS_SETRX_CONDITION_OPERATOR => (*(p[0] as *const EeScenarioTConditionWrapper)).mOperator as i32,
            EE_SCREENS_SETRX_EFFECT_INDEX => (*(p[0] as *const EeScenarioTEffectWrapper)).mEffectIndex as i32,
            EE_SCREENS_SETRX_EFFECT_OPERATOR => (*(p[0] as *const EeScenarioTEffectWrapper)).mOperator as i32,
            EE_SCREENS_SETRX_SET_CONDITION_OPERATOR | EE_SCREENS_SETRX_SET_EFFECT_OPERATOR => {
                let k = (op == EE_SCREENS_SETRX_SET_EFFECT_OPERATOR) as i64;
                member(EE_SCENARIO_TRM_SET_OPERATOR, k, ul(i[0]), i[1] as i32 as i64, 0);
                0
            }
            EE_SCREENS_SETRX_DELETE_CONDITION | EE_SCREENS_SETRX_DELETE_EFFECT => {
                let k = (op == EE_SCREENS_SETRX_DELETE_EFFECT) as i64;
                member(EE_SCENARIO_TRM_DELETE, k, ul(i[0]), 0, 0);
                0
            }
            EE_SCREENS_SETRX_CONDITION_IS_OBJECT => {
                let c = scenario_entry(EE_SCENARIO_LIST_CONDITIONS, index(i[0])) as *mut c_void;
                (of::<EESMCondition>(c as usize).mFields.mType == EE_SCENARIO_SM_CONDITION_OBJECT as u32) as i32
            }
            EE_SCREENS_SETRX_CONDITION_COUNT => {
                manager_lists(manager()).list(EE_SCENARIO_LIST_CONDITIONS).len() as u32 as i32
            }
            GET_CONDITIONS => trigger().mConditions.mCount as i32,
            GET_EFFECTS => trigger().mEffects.mCount as i32,
            SET_ON => {
                trigger().mFields.mIsOn = i[0] != 0;
                0
            }
            SET_DURATION => {
                trigger().mFields.mConditionDuration = i[0] as i32 as u32;
                0
            }
            SET_LOOPING => {
                trigger().mFields.mIsLooping = i[0] != 0;
                0
            }
            SET_CINEMATIC => {
                trigger().mFields.mIsInCinematic = i[0] != 0;
                0
            }
            EE_SCREENS_SETRX_SET_CONDITION => {
                member(EE_SCENARIO_TRM_SET, 0, ul(i[0]), (i[1] != 0) as i64, ul(i[2]));
                0
            }
            EE_SCREENS_SETRX_SET_EFFECT => {
                member(EE_SCENARIO_TRM_SET, 1, ul(i[0]), i[1] as i32 as u32 as i64, ul(i[2]));
                0
            }
            // ee_screenscpp_searx: the area
            EE_SCREENS_SEARX_AREA => found(p, scenario_entry(EE_SCENARIO_LIST_AREAS, i[0] as u32)),
            EE_SCREENS_SEARX_NAME => out(p, i, area().mName.bytes()),
            EE_SCREENS_SEARX_TEXT => out(p, i, area().mText.bytes()),
            EE_SCREENS_SEARX_RECT..=RECT_END => {
                let r = &area().mFields.mRect;
                f[0] = [r.mLeft, r.mTop, r.mRight, r.mBottom][(op - EE_SCREENS_SEARX_RECT) as usize];
                0
            }
            EE_SCREENS_SEARX_ANCHOR_X => area().mFields.mAnchor.mX as i32,
            EE_SCREENS_SEARX_ANCHOR_Y => area().mFields.mAnchor.mY as i32,
            EE_SCREENS_SEARX_HAS => {
                let a = &area().mFields;
                (a.mHasRectangle as i32) | ((a.mHasAnchor as i32) << 1)
            }
            EE_SCREENS_SEARX_SELECT_MODE => area().mFields.mSelectMode as i32,
            EE_SCREENS_SEARX_SET_NAME => {
                wide_set(&mut area().mName, &text_in());
                0
            }
            EE_SCREENS_SEARX_SET_TEXT => {
                wide_set(&mut area().mText, &text_in());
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
}

/// One statement of the family: a toolkit call answered here, else its file's C++ statement host.
fn statement(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let c = p[0] as Cpp;
    // SAFETY: the statements' contract (editor_trigx.rs): live controls and objects, p1 i0 bytes of a text, p2 the
    // out word or a buffer of i3 bytes
    unsafe {
        match op {
            EE_SCREENS_TRGX_R_LABEL_SET_TEXT => {
                label_set_text(c, &bytes(p[1], i[0]));
                0
            }
            EE_SCREENS_TRGX_R_EDIT_SET_TEXT => {
                edit_set_text(c, &bytes(p[1], i[0]));
                0
            }
            EE_SCREENS_TRGX_R_EDIT_LINE => out(p, i, &edit_line(c)),
            EE_SCREENS_TRGX_R_EDIT_ALL_TEXT => {
                let t = direct::edit_call(c, EeUiEditCall::AllText, 0, 0).unwrap_or(0);
                out(p, i, &direct::c_bytes(t as *const c_void))
            }
            EE_SCREENS_TRGX_R_COMBO_TEXT => {
                let label = direct::combo_call(c, EeUiComboCall::Part, 4, 0).unwrap_or(0) as Cpp;
                out(p, i, &crate::screens::hud_direct::label_text(label))
            }
            EE_SCREENS_TRGX_R_COMBO_APPEND => {
                combo_append(c, &bytes(p[1], i[0]));
                0
            }
            EE_SCREENS_TRGX_R_COMBO_CLEAR => {
                direct::combo_call(c, EeUiComboCall::DeleteAllEntries, 0, 0);
                0
            }
            EE_SCREENS_TRGX_R_COMBO_SELECT => {
                direct::combo_call(c, EeUiComboCall::SetCurrentSelection, i[0] as u32 as u32 as isize, 0);
                0
            }
            EE_SCREENS_TRGX_R_LIST_CLEAR => {
                direct::list_op(c, EeUiOp::ListDeleteAll, 0, 0, 0);
                0
            }
            EE_SCREENS_TRGX_R_LIST_APPEND => {
                list_append(c, &bytes(p[1], i[0]));
                0
            }
            EE_SCREENS_TRGX_R_TRIGGER_EVENT => {
                let e = direct::control_call(c, EeUiControlCall::TriggerEvent, i[0] as u32 as isize, 0);
                found(p, e as usize)
            }
            EE_SCREENS_TRGX_R_SET_TRIGGER => {
                direct::control_call(c, EeUiControlCall::SetTrigger, i[0] as u32 as isize, p[1] as isize);
                0
            }
            EE_SCREENS_TRGX_R_EVENT_CALL => {
                direct::control_virtual(c, EeUiOp::FormEventCall, p[1] as isize, i[0] as isize, &mut [0.0; 4]);
                0
            }
            EE_SCREENS_TRGX_R_STRING => match resource_string(i[0] as u32 as i64) {
                Some(t) => out(p, i, t),
                None => -1,
            },
            EE_SCREENS_SEOBX_RECORD => {
                use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_OBJECT_FIELDS};
                found(p, element_record(EE_SCENARIO_EN_OBJECT_FIELDS, p[0] as u64) as usize)
            }
            EE_SCREENS_TRGX_R_SLOT => {
                let s = crate::screens::editor_direct::slot(p[0], i[0] != 0, i[1] as u32, i[2] as u32);
                found(p, if s.is_null() { 0 } else { *s })
            }
            EE_SCREENS_TRGX_R_SETS_CONTROL => {
                let tab = p[0] as *const crate::screens::editor_tscreen_ffi::EeScreensSeTriggerTab;
                let control =
                    crate::screens::editor_tscreen_ffi::ee_screens_sets_control(tab, i[0] as u32, i[1] as u32);
                found(p, control as usize)
            }
            EE_SCREENS_TRGX_R_SETS_SUB_SELECT => {
                let tab = p[0] as *const crate::screens::editor_tscreen_ffi::EeScreensSeTriggerTab;
                crate::screens::editor_tscreen_ffi::ee_screens_sets_sub_select(tab, i[0] as u32, i[1]);
                0
            }
            EE_SCREENS_TRGX_R_SETS_CALL => {
                let tab = p[0] as *const crate::screens::editor_tscreen_ffi::EeScreensSeTriggerTab;
                crate::screens::editor_tscreen_ffi::ee_screens_sets_call(
                    tab,
                    i[0] as u32,
                    i[1] as u32,
                    0.0,
                    0.0,
                    core::ptr::null_mut(),
                );
                0
            }
            // the hide-UI event's two views (`EESETriggerScreen::Enter`'s inline `SetRectangles`): its Rust event
            // found through the box, the views set in Rust
            EE_SCREENS_SETSX_HIDE_UI_VIEWS => {
                let mut event = 0usize;
                let q = [p[0], p[1], &mut event as *mut usize as usize];
                crate::screens::editor_hosts::setsx(EE_SCREENS_SETSX_CHECKED_EVENT, q, i, f);
                if let Some(ev) = crate::screens::editor_whole_ffi::see_from_ui_event(event as *mut c_void) {
                    crate::screens::editor_whole_ffi::ee_screens_see_hide_ui_views(&ev, f.as_ptr(), p[1] as *const f32);
                }
                0
            }
            // the counted objects' releases (a path, an event, a paint action, a lasso: UReferenceCounter's, Rust's)
            EE_SCREENS_SEINX_PATH_RELEASE
            | EE_SCREENS_SEINX_EVENT_RELEASE
            | EE_SCREENS_SETSX_EVENT_RELEASE
            | EE_SCREENS_SEARX_PAINT_RELEASE
            | EE_SCREENS_SEOBX_LASSO_RELEASE => {
                crate::screens::obj_direct::ref_release(p[0]);
                0
            }
            _ => {
                if let Some(r) = scenario(op, p, i, f) {
                    return r;
                }
                if let Some(r) = record(op, p) {
                    return r;
                }
                if let Some(r) = crate::screens::editor_instructions_ffi::seinx(op, p, i) {
                    return r;
                }
                if let Some(r) = crate::screens::editor_instructions_ffi::sein_directories(op, p, i) {
                    return r;
                }
                use crate::screens::editor_hosts as hosts;
                match op {
                    0..=199 => hosts::seetx(op, p, i, f),
                    200..=299 => hosts::seobx(op, p, i, f),
                    300..=399 => hosts::setrx(op, p, i, f),
                    400..=499 => hosts::setsx(op, p, i, f),
                    500..=599 => hosts::searx(op, p, i, f),
                    _ if op == crate::screens::editor_trigx::EE_SCREENS_SEINX_NEW_FILE_COMBO => {
                        const IDS: [u32; 3] = [0x44d, 0x44f, 0x451];
                        let kind = i[0];
                        let pat = if kind == crate::screens::editor_instructions::EE_SCREENS_SEIN_FILES_MAP {
                            c"*.jpg"
                        } else if kind == crate::screens::editor_instructions::EE_SCREENS_SEIN_FILES_MOVIE {
                            c"*.mpg"
                        } else {
                            c"*.mp3"
                        };
                        let font = crate::gamecpp::globals::get!(gSeplScreenFont) as usize;
                        let c = crate::screens::ui_make::make_file_combo(
                            p[0],
                            pat,
                            IDS[kind as usize],
                            font,
                            f[0],
                            f[1],
                            150,
                            p[1],
                            i[1] as u32,
                        );
                        *(p[2] as *mut usize) = c;
                        0
                    }
                    _ => 0,
                }
            }
        }
    }
}

/// The live statements as the compositions take them.
fn live() -> impl FnMut(u32, [usize; 3], &mut [i32; 4], &mut [f32; 4]) -> i32 {
    statement
}

// ---- the hosts' entries (after editor_direct's toolkit answers; `None`: the C++ host's)

/// The effect (`condition` false) or condition screen's generic host.
pub(crate) fn seet(condition: bool, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    if op == crate::screens::editor_effects::EE_SCREENS_SEET_OP_EVENT_RELEASE {
        // the event's release (UReferenceCounter's: Rust's)
        crate::screens::obj_direct::ref_release(p[1]);
        return Some(0);
    }
    trgx::seet(&mut live(), condition, op, p, i, f)
}

/// The object screen's host.
pub(crate) fn seob(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::seob(&mut live(), op, p, i, f)
}

/// The trigger screen's host.
pub(crate) fn setr(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    trgx::setr(&mut live(), op, p, i)
}

/// The trigger tab's host.
pub(crate) fn sets(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::sets(&mut live(), op, p, i, f)
}

/// The area screen's host.
pub(crate) fn sear(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::sear(&mut live(), op, p, i, f)
}

/// The instructions tab's host.
pub(crate) fn sein(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    trgx::sein(&mut live(), op, p, i, f)
}

// ---- the C ABI (the C++ that still calls these by name forwards here)

/// `FillPlaceComboBox(areas, label, combo)` ([`fill_place`]).
pub fn ee_screens_trgx_fill_place(areas: bool, label: *mut c_void, combo: *mut c_void) {
    trgx::fill_place(&mut live(), areas, label as usize, combo as usize);
}

/// `FillScenarioComboBox(combo, label, areas)` ([`fill_scenario`]).
pub fn ee_screens_trgx_fill_scenario(combo: *mut c_void, label: *mut c_void, areas: bool) {
    trgx::fill_scenario(&mut live(), combo as usize, label as usize, areas);
}

/// `FillAreaObjectComboBox(label, combo, areas)` ([`fill_area_object`]).
pub fn ee_screens_trgx_fill_area_object(label: *mut c_void, combo: *mut c_void, areas: bool) {
    trgx::fill_area_object(&mut live(), label as usize, combo as usize, areas);
}

/// `SeetTechNameLess`'s comparison ([`tech_less`]).
pub fn ee_screens_trgx_tech_less(a: i32, b: i32) -> bool {
    trgx::tech_less(&mut live(), a, b)
}

/// `EESETSOUnitTypeNameLess`'s comparison ([`unit_type_less`]).
pub fn ee_screens_trgx_unit_type_less(a: u32, b: u32) -> bool {
    trgx::unit_type_less(&mut live(), a, b)
}

/// `EESETriggerJump(kind, selection)` ([`trigger_jump`]).
pub fn ee_screens_trgx_trigger_jump(kind: u32, selection: u32) {
    trgx::trigger_jump(&mut live(), kind, selection);
}

#[cfg(test)]
mod record_tests {
    use super::*;
    use ee_sim::scenario::fields::{EeScenarioTConditionWrapper, EeScenarioTEffectWrapper};

    #[test]
    fn record_statements_read_the_class_and_the_trigger_entries() {
        let mut class = ee_sim::world::UnitClass::new();
        class.fields.mDomains = 0x81;
        class.fields.mIsScenarioSelectable = true;
        let c = class.as_handle() as usize;
        let wrapper = EeScenarioTConditionWrapper { mIsNot: true, ..Default::default() };
        let entry = EeScenarioTEffectWrapper { mDelay: 0xffff_fffe, ..Default::default() };
        assert_eq!(record(EE_SCREENS_SEETX_CLASS_DOMAINS, [c, 0, 0]), Some(0x81), "an unsigned char");
        assert_eq!(record(EE_SCREENS_SEETX_CLASS_SELECTABLE, [c, 0, 0]), Some(1));
        let w = &wrapper as *const EeScenarioTConditionWrapper as usize;
        assert_eq!(record(EE_SCREENS_SETRX_CONDITION_NOT, [w, 0, 0]), Some(1));
        let e = &entry as *const EeScenarioTEffectWrapper as usize;
        assert_eq!(record(EE_SCREENS_SETRX_EFFECT_DELAY, [e, 0, 0]), Some(-2), "(int32_t) of the delay");
        assert_eq!(record(EE_SCREENS_SEETX_ALIGN, [c, 0, 0]), None);
    }
}
