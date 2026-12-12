//! The editor's smaller hosts composed in Rust (the scenario editor lane's round 4): the map tab's
//! (`ee_screenscpp_semp`, EEUIFSEMap.cpp), the elevation tab's (`ee_screenscpp_seel`, EEUIFSEElevation.cpp), the
//! editor's events' (`ee_screenscpp_se`, EESEEvents.cpp) and the form's events' (`ee_screenscpp_see`,
//! EEUIFSETRBPaintType.cpp). Each op that was a C++ statement sequence, or a call on a Rust object through a C++
//! accessor, is composed here in the C++'s order: of the form host's generic statements ([`editor_sefmx`]:
//! controls, texts, events, files) and each file's own statements (`EE_SCREENS_SEMPX_*` ... `EE_SCREENS_SEEX_*`),
//! the tabs' Rust objects called directly. `None`: the C++ host's own op.
//!
//! [`editor_sefmx`]: crate::screens::editor_sefmx

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

#[cfg(not(test))]
use core::ffi::c_void;

use crate::screens::editor_calls as calls;
use crate::screens::editor_sefmx::*;

// ---- the map tab's statements (`ee_screenscpp_sempx`; p0 the object, p1 the form, p2 the tab)
/// `EETerrainTable::Get(i0) != NULL`, its `mIsInEditor`, `mID`, `mNameID`.
pub const EE_SCREENS_SEMPX_TERRAIN_EXISTS: u32 = 0;
pub const EE_SCREENS_SEMPX_TERRAIN_IN_EDITOR: u32 = 1;
pub const EE_SCREENS_SEMPX_TERRAIN_ID: u32 = 2;
pub const EE_SCREENS_SEMPX_TERRAIN_NAME: u32 = 3;
/// `(new EESEARust(kSEABlankMap, NULL, i0, i1, i2))->Dereference()`, `(kSEARandomMap, NULL, i0, i1)`.
pub const EE_SCREENS_SEMPX_BLANK_MAP: u32 = 21;
pub const EE_SCREENS_SEMPX_RANDOM_MAP: u32 = 22;
/// `new URandomIntegers` (a handle), p0's `SetSeed(TMGetTime())`, `Generate(0, 1000000)`, `delete`;
/// `gUserInterface->mRandomSeed = i0`, its read.
pub const EE_SCREENS_SEMPX_RANDOM_SEED: u32 = 23;
pub const EE_SCREENS_SEMPX_RANDOM_DRAW: u32 = 24;
pub const EE_SCREENS_SEMPX_SEED_SET: u32 = 25;
pub const EE_SCREENS_SEMPX_SEED: u32 = 26;
pub const EE_SCREENS_SEMPX_RANDOM_NEW: u32 = 29;
pub const EE_SCREENS_SEMPX_RANDOM_DELETE: u32 = 30;
// ---- the elevation tab's statements (`ee_screenscpp_seelx`; p0 the object, p1 the form)
/// `gMouse->mPosition`'s x, y into f0; the form p0 is its manager's current form.
pub const EE_SCREENS_SEELX_MOUSE_X: u32 = 9;
pub const EE_SCREENS_SEELX_MOUSE_Y: u32 = 10;
pub const EE_SCREENS_SEELX_IS_CURRENT: u32 = 11;
/// The view rectangle holds (f0, f1); the editor p0's brush group's `mIsHighlightShown = i0 != 0`, its
/// `SetHighlight(f0, f1, i0 != 0)`; `EEPointUnitOrTile(GE2DPoint(f0, f1), sSeelxTile, sSeelxPoint, false)`, the
/// point's x, y into f0; `EEPointUnitOrTileXY(GE2DPoint(f0, f1), sSeelxTile, sSeelxX, sSeelxY, false)`, the tile's x,
/// y.
pub const EE_SCREENS_SEELX_VIEW_HOLDS: u32 = 12;
pub const EE_SCREENS_SEELX_HIGHLIGHT_SHOWN: u32 = 13;
pub const EE_SCREENS_SEELX_SET_HIGHLIGHT: u32 = 14;
pub const EE_SCREENS_SEELX_POINT: u32 = 15;
pub const EE_SCREENS_SEELX_POINT_X: u32 = 16;
pub const EE_SCREENS_SEELX_POINT_Y: u32 = 17;
pub const EE_SCREENS_SEELX_TILE: u32 = 18;
pub const EE_SCREENS_SEELX_TILE_X: u32 = 19;
pub const EE_SCREENS_SEELX_TILE_Y: u32 = 20;

// ---- the editor events' statements (`ee_screenscpp_sex`; p0 the object, p1 the form)
/// `gWorld.mScenarioManager->mShowDebugIDs`, set to i0 != 0.
pub const EE_SCREENS_SEX_DEBUG_IDS: u32 = 0;
pub const EE_SCREENS_SEX_SET_DEBUG_IDS: u32 = 1;
/// `new EEACenterCamera` (an action), p0's `SetUnit(the form's selected unit i0)`, `SetLocation(i0, i1)`.
pub const EE_SCREENS_SEX_NEW_CENTER: u32 = 2;
pub const EE_SCREENS_SEX_CENTER_UNIT: u32 = 3;
pub const EE_SCREENS_SEX_CENTER_LOCATION: u32 = 4;
/// `new EESEARust(kSEASave)`, `(kSEATest)`, `(kSEAExit)`.
pub const EE_SCREENS_SEX_NEW_SAVE_ACTION: u32 = 7;
pub const EE_SCREENS_SEX_NEW_TEST_ACTION: u32 = 8;
/// `gUIManager->DisplayYesNoCancel(gSefxText, 1, NULL, the save and exit answers)`.
pub const EE_SCREENS_SEX_ASK_EXIT: u32 = 9;

// ---- the form events' statements (`ee_screenscpp_seex`; p0 the object, p1 a second)
/// p0's `Reference()` as an action; `new EESEERust(kSEEChangeViewport)` (an event), its `mEvent`;
/// `gUserInterface->PostEvent(p0, NULL)`.
pub const EE_SCREENS_SEEX_REFERENCE: u32 = 0;
pub const EE_SCREENS_SEEX_NEW_VIEWPORT: u32 = 1;
pub const EE_SCREENS_SEEX_EVENT_RUST: u32 = 2;
pub const EE_SCREENS_SEEX_POST_EVENT: u32 = 3;
/// `new EESEARust(kSEAQuickSave, p0)` (an action).
pub const EE_SCREENS_SEEX_NEW_QUICK_SAVE: u32 = 4;

const TABSX_IDS_SAVE_SCENARIO_BEFORE_EXITING: i32 = 10014;
#[cfg(not(test))]
const TABSX_SCREEN_TRIGGER: u32 = 0;
#[cfg(not(test))]
const TABSX_SCREEN_CONDITION: u32 = 1;
const TABSX_SCREEN_EFFECT: u32 = 2;
const TABSX_SCREEN_OBJECT: u32 = 3;
#[cfg(not(test))]
const TABSX_SCREEN_AREA: u32 = 4;
const TABSX_TAB_UNITS: u32 = 3;
const TABSX_TAB_TRIGGERS: u32 = 4;
const TABSX_TAB_PLAYERS: u32 = 5;

/// A statement over copies of its numbers.
fn st(x: &mut Sefmx, op: u32, p: [usize; 3], a: [i32; 4], f: [f32; 4]) -> i32 {
    let (mut a, mut f) = (a, f);
    x(op, p, &mut a, &mut f)
}

/// A statement on p0 with p1 and no numbers.
fn on(x: &mut Sefmx, op: u32, c: usize, q: usize) -> i32 {
    st(x, op, [c, q, 0], [0; 4], [0.0; 4])
}

/// A statement's float answer (f0).
fn fl(x: &mut Sefmx, op: u32, p: [usize; 3], a: [i32; 4]) -> f32 {
    let mut f = [0.0; 4];
    x(op, p, &mut { a }, &mut f);
    f[0]
}

/// A making statement: the object's handle, from i0 (low 32 bits) and i1 (high).
fn mk(x: &mut Sefmx, op: u32, p: [usize; 3], a: [i32; 4], f: [f32; 4]) -> usize {
    let (mut a, mut f) = (a, f);
    x(op, p, &mut a, &mut f);
    (a[0] as u32 as usize) | ((a[1] as u32 as usize) << 32)
}

/// Resolve visible terrain table IDs and submit map and seed actions.
pub fn semp(y: &mut Sefmx, op: u32, i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_map::*;
    let ii = *i;
    let none = [0.0f32; 4];
    let at = |k: i32| [k, 0, 0, 0];
    Some(match op {
        EE_SCREENS_SEMP_OP_TERRAIN => {
            if st(y, EE_SCREENS_SEMPX_TERRAIN_EXISTS, [0; 3], at(ii[0]), none) == 0
                || st(y, EE_SCREENS_SEMPX_TERRAIN_IN_EDITOR, [0; 3], at(ii[0]), none) == 0
            {
                return Some(0);
            }
            i[1] = st(y, EE_SCREENS_SEMPX_TERRAIN_ID, [0; 3], at(ii[0]), none);
            i[2] = st(y, EE_SCREENS_SEMPX_TERRAIN_NAME, [0; 3], at(ii[0]), none);
            1
        }
        EE_SCREENS_SEMP_OP_BLANK_MAP => st(y, EE_SCREENS_SEMPX_BLANK_MAP, [0; 3], ii, none),
        EE_SCREENS_SEMP_OP_RANDOM_MAP => st(y, EE_SCREENS_SEMPX_RANDOM_MAP, [0; 3], ii, none),
        EE_SCREENS_SEMP_OP_SEED_DRAW => {
            let random = mk(y, EE_SCREENS_SEMPX_RANDOM_NEW, [0; 3], [0; 4], none);
            on(y, EE_SCREENS_SEMPX_RANDOM_SEED, random, 0);
            let seed = on(y, EE_SCREENS_SEMPX_RANDOM_DRAW, random, 0);
            st(y, EE_SCREENS_SEMPX_SEED_SET, [0; 3], at(seed), none);
            let r = on(y, EE_SCREENS_SEMPX_SEED, 0, 0);
            on(y, EE_SCREENS_SEMPX_RANDOM_DELETE, random, 0);
            r
        }
        EE_SCREENS_SEMP_OP_SEED_SET => st(y, EE_SCREENS_SEMPX_SEED_SET, [0; 3], ii, none),
        _ => return None,
    })
}

// ------------------------------------------------------------------------------------------ the elevation tab

/// Read the active editor pointer or update the highlight.
pub fn seel(y: &mut Sefmx, op: u32, p: [usize; 3], i: &[i32; 4], f: &mut [f32; 4]) -> i32 {
    use crate::screens::editor_elevation::*;
    let out = p[0];
    let ii = *i;
    let ff = *f;
    let none = [0.0f32; 4];
    let at = |k: i32| [k, 0, 0, 0];
    match op {
        EE_SCREENS_SEEL_OP_MOUSE => {
            f[0] = fl(y, EE_SCREENS_SEELX_MOUSE_X, [0; 3], [0; 4]);
            f[1] = fl(y, EE_SCREENS_SEELX_MOUSE_Y, [0; 3], [0; 4]);
            on(y, EE_SCREENS_SEELX_IS_CURRENT, out, 0)
        }
        EE_SCREENS_SEEL_OP_HIGHLIGHT => {
            let editor = out;
            let at_point = [ff[0], ff[1], 0.0, 0.0];
            if st(y, EE_SCREENS_SEELX_VIEW_HOLDS, [0; 3], [0; 4], at_point) == 0 {
                st(y, EE_SCREENS_SEELX_HIGHLIGHT_SHOWN, [editor, 0, 0], at(0), none);
            } else if ii[0] == crate::screens::editor_terrain::EE_SCREENS_SEEL_HIGHLIGHT_POINT {
                st(y, EE_SCREENS_SEELX_POINT, [0; 3], [0; 4], at_point);
                st(y, EE_SCREENS_SEELX_HIGHLIGHT_SHOWN, [editor, 0, 0], at(1), none);
                let px = fl(y, EE_SCREENS_SEELX_POINT_X, [0; 3], [0; 4]);
                let py = fl(y, EE_SCREENS_SEELX_POINT_Y, [0; 3], [0; 4]);
                st(y, EE_SCREENS_SEELX_SET_HIGHLIGHT, [editor, 0, 0], at((ii[1] != 0) as i32), [px, py, 0.0, 0.0]);
            } else {
                st(y, EE_SCREENS_SEELX_TILE, [0; 3], [0; 4], at_point);
                st(y, EE_SCREENS_SEELX_HIGHLIGHT_SHOWN, [editor, 0, 0], at(1), none);
                let tx = on(y, EE_SCREENS_SEELX_TILE_X, 0, 0) as i32 as f32;
                let ty = on(y, EE_SCREENS_SEELX_TILE_Y, 0, 0) as i32 as f32;
                st(y, EE_SCREENS_SEELX_SET_HIGHLIGHT, [editor, 0, 0], at(0), [tx, ty, 0.0, 0.0]);
            }
            0
        }
        _ => 0,
    }
}

// ------------------------------------------------------------------------------------------- the editor's events

thread_local! {
    /// `EE_SCREENS_SE_OP_AREA_CENTER`'s centre, for `EE_SCREENS_SE_OP_CENTER_ON_AREA` (the C++'s `sAreaCenter`).
    static AREA_CENTER: core::cell::Cell<[f32; 2]> = const { core::cell::Cell::new([0.0; 2]) };
}

fn tab_of(form: usize, tab: u32) -> usize {
    calls::segr_tab(calls::tab_group(form, tab))
}

/// Choose a row from the shared trigger list without dispatching through a toolkit list box.
#[cfg(not(test))]
pub(crate) fn choose_trigger_entry(form: usize, row: u32) {
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_call(tab, crate::screens::editor_tscreen_ffi::EE_SCREENS_SETS_CHOOSE_ENTRY, row);
    }
}

/// Select the page by id without a radio button or synthetic event.
#[cfg(not(test))]
pub(crate) fn show_trigger_tab(form: usize, id: u32) {
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_call(tab, calls::EE_SCREENS_SETS_SHOW_TAB, id);
    }
}

#[cfg(not(test))]
pub(crate) fn statement_action(form: usize, action: crate::screens::editor_trigger::StatementAction) {
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        let (what, arg) = action.command();
        calls::sets_sub_op(tab, TABSX_SCREEN_TRIGGER, what, arg, 0);
    }
}

#[cfg(not(test))]
fn refresh_trigger_screen(form: usize) {
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_call(tab, crate::screens::editor_tscreen_ffi::EE_SCREENS_SETS_REFRESH_SCREEN, 0);
    }
}

/// PlayerCombo::ChangeSelection refreshed the current trigger page. Release the
/// model lock before refreshing because this callback can read the same form.
#[cfg(not(test))]
pub(crate) fn select_object_player(form: usize, role: crate::screens::editor_object::ObjectPlayer, line: u32) {
    crate::screens::editor_form_ffi::update_model(form, |m| role.select(&mut m.object_fields, line));
    refresh_trigger_screen(form);
}

#[cfg(not(test))]
pub(crate) fn cycle_object_filter(form: usize, filter: crate::screens::editor_object::ObjectFilter) {
    crate::screens::editor_form_ffi::update_model(form, |m| m.object_fields.cycle(filter));
}

/// Family and class changes regenerate an automatic object name immediately.
#[cfg(not(test))]
pub(crate) fn select_object_category(
    form: usize,
    category: crate::screens::editor_object::ObjectCategory,
    line: usize,
) {
    crate::screens::editor_form_ffi::update_model(form, |m| category.select(&mut m.object_fields, line));
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_sub_op(
            tab,
            TABSX_SCREEN_OBJECT,
            crate::screens::editor_object::EE_SCREENS_SEOB_UPDATE_SELECTION,
            0,
            0,
        );
    }
}

#[cfg(not(test))]
pub(crate) fn compare_condition_player(form: usize, compare: bool) {
    crate::screens::editor_form_ffi::update_model(form, |m| m.trigger_draft.set_comparison(compare));
}

#[cfg(not(test))]
pub(crate) fn select_effect_choice(form: usize, (index, line): (usize, usize)) {
    use crate::screens::editor_subscreens::*;
    let mut notify = None;
    crate::screens::editor_form_ffi::update_model(form, |m| {
        let choices = &mut m.trigger_draft.effect_choices;
        let Some(field) = choices.get_mut(index) else { return };
        field.select(line as u32);
        notify = match index {
            0 => Some(EE_SCREENS_SESC_CHANGE_ACTION),
            1 if m.trigger_types.effect == 6 && choices[0].selected == Some(5) => Some(EE_SCREENS_SESC_AI_ATTRIBUTE),
            4 | 5 => Some(EE_SCREENS_SESC_REFRESH),
            _ => None,
        };
    });
    if let Some(op) = notify {
        let tab = tab_of(form, TABSX_TAB_TRIGGERS);
        if tab != 0 {
            calls::sets_sub_op(tab, TABSX_SCREEN_EFFECT, op, 0, 0);
        }
    }
}

#[cfg(not(test))]
pub(crate) fn select_effect_target(form: usize, (index, line): (usize, usize)) {
    use crate::screens::editor_subscreens::{EE_SCREENS_SESC_CHANGE_ACTION, EE_SCREENS_SESC_REFRESH};
    let mut selected = false;
    crate::screens::editor_form_ffi::update_model(form, |m| {
        let Some(field) = m.trigger_draft.effect_targets.choices.get_mut(index) else { return };
        if field.bounds.is_some() && line < field.lines.len() {
            field.select(line as u32);
            selected = true;
        }
    });
    if !selected {
        return;
    }
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        let op = if index == 0 { EE_SCREENS_SESC_CHANGE_ACTION } else { EE_SCREENS_SESC_REFRESH };
        calls::sets_sub_op(tab, TABSX_SCREEN_EFFECT, op, 0, 0);
    }
}

#[cfg(not(test))]
pub(crate) fn select_effect_player(form: usize, role: crate::screens::editor_tscreen::TriggerPlayer, line: u32) {
    crate::screens::editor_form_ffi::update_model(form, |m| m.trigger_draft.effect_players[role as usize].select(line));
    refresh_trigger_screen(form);
}

#[cfg(not(test))]
pub(crate) fn select_condition_player(form: usize, role: crate::screens::editor_tscreen::TriggerPlayer, line: u32) {
    crate::screens::editor_form_ffi::update_model(form, |m| {
        m.trigger_draft.condition_players.select(role as usize, line)
    });
    refresh_trigger_screen(form);
}

#[cfg(not(test))]
pub(crate) fn select_condition_trigger(form: usize, index: usize) {
    crate::screens::editor_form_ffi::update_model(form, |m| m.trigger_draft.condition_trigger.select(index));
    refresh_trigger_screen(form);
}

#[cfg(not(test))]
pub(crate) fn set_condition_check(form: usize, index: usize, checked: bool) {
    if index >= 3 {
        return;
    }
    crate::screens::editor_form_ffi::update_model(form, |m| {
        m.trigger_draft.condition_checks[index] = checked;
        if m.trigger_types.condition == crate::screens::editor_conditions::GAME_ATTRIBUTE {
            m.trigger_draft.show_game_fields();
        }
    });
}

#[cfg(not(test))]
pub(crate) fn update_condition_hour(
    form: usize,
    change: impl FnOnce(&mut crate::screens::editor_tscreen::ConditionHour),
) {
    crate::screens::editor_form_ffi::update_model(form, |m| change(&mut m.trigger_draft.hour));
}

#[cfg(not(test))]
pub(crate) fn choose_effect_radio(form: usize, index: usize) {
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 && index < 6 {
        calls::sets_sub_op(
            tab,
            TABSX_SCREEN_EFFECT,
            crate::screens::editor_subscreens::CHOOSE_EFFECT_RADIO,
            index as u32,
            0,
        );
    }
}

/// Publish the requested scenario type before any hide/show callback re-enters the editor.
#[cfg(not(test))]
pub(crate) fn select_trigger_type(form: usize, choice: crate::screens::editor_subscreens::TypeChoice) {
    use crate::screens::editor_subscreens::{TypeChoice, EE_SCREENS_SESC_CHANGE_TYPE};
    let mut valid = false;
    crate::screens::editor_form_ffi::update_model(form, |m| valid = choice.select(&mut m.trigger_types));
    if !valid {
        return;
    }
    let sub = match choice {
        TypeChoice::Condition(_) => TABSX_SCREEN_CONDITION,
        TypeChoice::Effect(_) => TABSX_SCREEN_EFFECT,
    };
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_sub_op(tab, sub, EE_SCREENS_SESC_CHANGE_TYPE, 0, 0);
    }
}

/// Changing a parent regenerates the object's name.
#[cfg(not(test))]
pub(crate) fn select_object_reference(
    form: usize,
    reference: crate::screens::editor_object::ObjectReference,
    line: u32,
) {
    use crate::screens::editor_object::{ObjectReference, EE_SCREENS_SEOB_UPDATE_SELECTION};
    crate::screens::editor_form_ffi::update_model(form, |m| reference.select(&mut m.object_fields, line));
    if reference != ObjectReference::Parent {
        return;
    }
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_sub_op(tab, TABSX_SCREEN_OBJECT, EE_SCREENS_SEOB_UPDATE_SELECTION, 0, 0);
    }
}

/// Enter on either object count commits the entry before recalculating its automatic name.
#[cfg(not(test))]
pub(crate) fn commit_object_counts(form: usize) {
    use crate::screens::editor_object::{EE_SCREENS_SEOB_STORE, EE_SCREENS_SEOB_UPDATE_SELECTION};
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_sub_op(tab, TABSX_SCREEN_OBJECT, EE_SCREENS_SEOB_STORE, 0, 0);
        calls::sets_sub_op(tab, TABSX_SCREEN_OBJECT, EE_SCREENS_SEOB_UPDATE_SELECTION, 0, 0);
    }
}

/// Iced passes the complete mode so the two anchor types remain distinct when the scenario is saved.
#[cfg(not(test))]
pub(crate) fn select_area_mode(form: usize, mode: crate::screens::editor_area::AreaMode) {
    let tab = tab_of(form, TABSX_TAB_TRIGGERS);
    if tab != 0 {
        calls::sets_sub_op(
            tab,
            TABSX_SCREEN_AREA,
            crate::screens::editor_area::EE_SCREENS_SEAR_SET_MODE,
            mode as u32,
            0,
        );
    }
}

/// Compose operations on the live editor form.
pub fn se(x: &mut Sefmx, y: &mut Sefmx, form: usize, op: u32, a: u32) -> Option<u32> {
    use crate::screens::editor_calls::*;
    use crate::screens::editor_form::*;
    use crate::screens::scenario_editor::*;
    let none = [0.0f32; 4];
    let triggers = || tab_of(form, TABSX_TAB_TRIGGERS);
    let sub = |screen: u32, what: u32, a: u32, b: u32| sets_sub_op(triggers(), screen, what, a, b);
    Some({
        match op {
            EE_SCREENS_SE_OP_TAB => {
                let what = match a {
                    EE_SCREENS_SE_TAB_SELECT_ENTRY => EE_SCREENS_SETS_SELECT_ENTRY,
                    EE_SCREENS_SE_TAB_NEW_ENTRY => EE_SCREENS_SETS_NEW_ENTRY,
                    EE_SCREENS_SE_TAB_DUPLICATE_ENTRY => EE_SCREENS_SETS_DUPLICATE_ENTRY,
                    EE_SCREENS_SE_TAB_DELETE_ENTRY => EE_SCREENS_SETS_DELETE_ENTRY,
                    EE_SCREENS_SE_TAB_INC_PRIORITY => EE_SCREENS_SETS_INC_PRIORITY,
                    EE_SCREENS_SE_TAB_DEC_PRIORITY => EE_SCREENS_SETS_DEC_PRIORITY,
                    EE_SCREENS_SE_TAB_ALPHA_SORT => EE_SCREENS_SETS_ALPHA_SORT,
                    _ => EE_SCREENS_SETS_SELECT_NAME,
                };
                sets_call(triggers(), what, 0);
                0
            }
            EE_SCREENS_SE_OP_TOGGLE_DEBUG_IDS => {
                let shown = on(y, EE_SCREENS_SEX_DEBUG_IDS, 0, 0) != 0;
                st(y, EE_SCREENS_SEX_SET_DEBUG_IDS, [0; 3], [(!shown) as i32, 0, 0, 0], none);
                0
            }
            EE_SCREENS_SE_OP_OBJECT_SET_MAP => {
                use crate::screens::editor_object::EE_SCREENS_SEOB_SET_SELECT_ON_MAP;
                sub(TABSX_SCREEN_OBJECT, EE_SCREENS_SEOB_SET_SELECT_ON_MAP, (a != 0) as u32, 0);
                0
            }
            EE_SCREENS_SE_OP_OBJECT_IS_MAP => {
                (sub(TABSX_SCREEN_OBJECT, crate::screens::editor_object::EE_SCREENS_SEOB_IS_SELECT_ON_MAP, 0, 0) != 0)
                    as u32
            }
            EE_SCREENS_SE_OP_MANAGER_CLEAR_SELECTION => {
                sefm_call(EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0, None);
                0
            }
            EE_SCREENS_SE_OP_OBJECT_CLEAR_UNIT_LIST => {
                sub(TABSX_SCREEN_OBJECT, crate::screens::editor_object::EE_SCREENS_SEOB_CLEAR_UNIT_LIST, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_FORM_CLEAR_SELECTION => {
                sefm_call(EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0, None);
                0
            }
            EE_SCREENS_SE_OP_OBJECT_CLEAR_IDS => {
                sub(TABSX_SCREEN_OBJECT, crate::screens::editor_object::EE_SCREENS_SEOB_CLEAR_UNIT_IDS, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_OBJECT_UPDATE_SELECTION => {
                sub(TABSX_SCREEN_OBJECT, crate::screens::editor_object::EE_SCREENS_SEOB_UPDATE_SELECTION, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_SELECTED_UNIT_COUNT => sefm_selected_count(),
            EE_SCREENS_SE_OP_CENTER_ON_UNIT => {
                let action = mk(y, EE_SCREENS_SEX_NEW_CENTER, [0; 3], [0; 4], none);
                st(y, EE_SCREENS_SEX_CENTER_UNIT, [action, form, 0], [a as i32, 0, 0, 0], none);
                on(x, EE_SCREENS_SEFMX_DEREF_ACTION, action, 0);
                0
            }
            EE_SCREENS_SE_OP_AREA_CENTER => {
                let Some(c) = area_center() else { return Some(0) };
                AREA_CENTER.with(|k| k.set(c));
                1
            }
            EE_SCREENS_SE_OP_CENTER_ON_AREA => {
                let c = AREA_CENTER.with(|k| k.get());
                let action = mk(y, EE_SCREENS_SEX_NEW_CENTER, [0; 3], [0; 4], none);
                let at = [c[0] as i32 as i32, c[1] as i32 as i32, 0, 0];
                st(y, EE_SCREENS_SEX_CENTER_LOCATION, [action, 0, 0], at, none);
                on(x, EE_SCREENS_SEFMX_DEREF_ACTION, action, 0);
                0
            }
            EE_SCREENS_SE_OP_EFFECT_ACTION => {
                sub(TABSX_SCREEN_EFFECT, crate::screens::editor_subscreens::EE_SCREENS_SESC_CHANGE_ACTION, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_UNIT_RESELECT => {
                seun_call(tab_of(form, TABSX_TAB_UNITS), EE_SCREENS_SEUN_RESELECT, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_PLAYER_FILL_TECH | EE_SCREENS_SE_OP_PLAYER_REBUILD_TECH => {
                with_players(tab_of(form, TABSX_TAB_PLAYERS), |tab, h| {
                    if op == EE_SCREENS_SE_OP_PLAYER_FILL_TECH {
                        tab.fill_tech_lists(h);
                    } else {
                        tab.rebuild_tech_lists(h);
                    }
                });
                0
            }
            EE_SCREENS_SE_OP_HOME_ROTATION => {
                on(x, EE_SCREENS_SEFMX_TURN_RESET, 0, 0);
                on(x, EE_SCREENS_SEFMX_TURN_VIEW, 0, 0);
                st(
                    x,
                    EE_SCREENS_SEFMX_TURN_YPR,
                    [0; 3],
                    [0; 4],
                    [core::f32::consts::FRAC_PI_4, -0.610_865_24, 0.0, 0.0],
                );
                on(x, EE_SCREENS_SEFMX_CAMERA_OFFSET_TURN, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_LOAD_TRIGGERS => {
                load_triggers(x);
                0
            }
            EE_SCREENS_SE_OP_POST_LOAD_EVENT => {
                let e = mk(x, EE_SCREENS_SEFMX_SCREEN_EVENT, [0; 3], [a as i32, 0, 0, 0], none);
                sefm_call(EE_SCREENS_SEFM_POST_LOAD_EVENT, 0, e, None);
                on(x, EE_SCREENS_SEFMX_EVENT_RELEASE, e, 0);
                0
            }
            EE_SCREENS_SE_OP_POST_ACTION => {
                let action = match a {
                    EE_SCREENS_SE_ACTION_SAVE => mk(y, EE_SCREENS_SEX_NEW_SAVE_ACTION, [0; 3], [0; 4], none),
                    EE_SCREENS_SE_ACTION_TEST => mk(y, EE_SCREENS_SEX_NEW_TEST_ACTION, [0; 3], [0; 4], none),
                    _ => mk(x, EE_SCREENS_SEFMX_NEW_EXIT_ACTION, [0; 3], [0; 4], none),
                };
                on(x, EE_SCREENS_SEFMX_POST_ACTION, action, 0);
                on(x, EE_SCREENS_SEFMX_DEREF_ACTION, action, 0);
                0
            }
            EE_SCREENS_SE_OP_ASK_EXIT => {
                st(x, EE_SCREENS_SEFMX_STRING, [0; 3], [TABSX_IDS_SAVE_SCENARIO_BEFORE_EXITING, 0, 0, 0], none);
                on(y, EE_SCREENS_SEX_ASK_EXIT, 0, 0);
                0
            }
            EE_SCREENS_SE_OP_EXIT_AFTER_SAVE => {
                exit_after_save();
                0
            }
            _ => return None,
        }
    })
}

// ------------------------------------------------------------------------------------------ the form's events

/// The form events' op composed (`p0` and `p1` the op's pointers); `None` for the C++'s.
///
/// # Safety
/// `p`, `i`, `f` are the op's arguments.
pub fn see(x: &mut Sefmx, y: &mut Sefmx, op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_calls::*;
    use crate::screens::editor_events::*;
    use crate::screens::editor_form::*;
    let c = p[0];
    let ii = *i;
    let none = [0.0f32; 4];
    Some({
        match op {
            EE_SCREENS_SEE_OP_REFERENCE => on(y, EE_SCREENS_SEEX_REFERENCE, c, 0),
            EE_SCREENS_SEE_OP_DEREFERENCE => on(x, EE_SCREENS_SEFMX_DEREF_ACTION, c, 0),
            EE_SCREENS_SEE_OP_POST_VIEWPORT => {
                let e = mk(y, EE_SCREENS_SEEX_NEW_VIEWPORT, [0; 3], [0; 4], none);
                let rust = mk(y, EE_SCREENS_SEEX_EVENT_RUST, [e, 0, 0], [0; 4], none);
                see_viewport(rust, f, ii[0] != 0);
                let r = on(y, EE_SCREENS_SEEX_POST_EVENT, e, 0);
                on(x, EE_SCREENS_SEFMX_EVENT_RELEASE, e, 0);
                r
            }
            EE_SCREENS_SEE_OP_SET_GAME_VIEW => {
                sefm_call(EE_SCREENS_SEFM_SET_GAME_VIEW, (ii[0] != 0) as i32, 0, Some(f));
                0
            }
            EE_SCREENS_SEE_OP_REDRAW_ALL => on(x, EE_SCREENS_SEFMX_REDRAW_ALL, 0, 0),
            EE_SCREENS_SEE_OP_SHOW_LOADED => {
                sefm_call(EE_SCREENS_SEFM_POST_SHOW_LOADED, 0, c, None);
                0
            }
            EE_SCREENS_SEE_OP_QUICK_SAVE => {
                let action = mk(y, EE_SCREENS_SEEX_NEW_QUICK_SAVE, [c, 0, 0], [0; 4], none);
                on(x, EE_SCREENS_SEFMX_POST_ACTION, action, 0);
                on(x, EE_SCREENS_SEFMX_DEREF_ACTION, action, 0);
                0
            }
            _ => return None,
        }
    })
}

// ---- the C ABI

/// cbindgen:ignore
mod sys {

    #[cfg(not(test))]
    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    #[cfg(not(test))]
    pub(crate) use crate::gamecpp::editor_actions_host::see_wrap as ee_screenscpp_see_wrap;
}

/// The map tab's random seed lives in the UI record.
#[cfg(not(test))]
fn sempx_record(op: u32, i: &[i32; 4]) -> Option<i32> {
    let ui = || crate::screens::ui_objects::ui().expect("gUserInterface");
    // SAFETY: the live UI object's record.
    unsafe {
        match op {
            EE_SCREENS_SEMPX_SEED_SET => (*ui()).mRandomSeed = i[0] as u32,
            EE_SCREENS_SEMPX_SEED => return Some((*ui()).mRandomSeed as i32),
            _ => return None,
        }
    }
    Some(0)
}

#[cfg(not(test))]
pub fn sempx(op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
    crate::screens::editor_sefmx_direct::sempx(op, p, i).or_else(|| sempx_record(op, i)).unwrap_or(0)
}

/// The elevation tab's picks (once EEUIFSEElevation.cpp's sSeelxPoint, sSeelxX, sSeelxY): the ground point's x and
/// y, the tile's.
#[cfg(not(test))]
static SEELX_PICK: std::sync::Mutex<(f32, f32, i32, i32)> = std::sync::Mutex::new((0.0, 0.0, 0, 0));

/// Elevation and terrain share the game view's ground and tile picks, mouse and brush highlight.
#[cfg(not(test))]
pub fn seelx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let pick = || *SEELX_PICK.lock().unwrap_or_else(|e| e.into_inner());
    match op {
        EE_SCREENS_SEELX_IS_CURRENT => (super::world_stack::current_form_ptr() as usize == p[0]) as i32,
        EE_SCREENS_SEELX_VIEW_HOLDS => {
            let side = |op: u32| fl(&mut cpp, op, [0; 3], [0; 4]);
            let (l, t) = (side(EE_SCREENS_SEFMX_VIEW_LEFT), side(EE_SCREENS_SEFMX_VIEW_TOP));
            let (r, b) = (side(EE_SCREENS_SEFMX_VIEW_RIGHT), side(EE_SCREENS_SEFMX_VIEW_BOTTOM));
            // GERectangle::Contains: the edges included
            (f[0] >= l && f[0] <= r && f[1] >= t && f[1] <= b) as i32
        }
        EE_SCREENS_SEELX_HIGHLIGHT_SHOWN => {
            crate::screens::editor_form_ffi::update_model(p[0], |m| m.brush.shown = i[0] != 0);
            0
        }
        EE_SCREENS_SEELX_SET_HIGHLIGHT => {
            crate::screens::editor_form_ffi::update_model(p[0], |m| m.brush.highlight(f[0], f[1], i[0] != 0));
            0
        }
        EE_SCREENS_SEELX_POINT => {
            let at = ee_base::math::types::Ge2DPoint { x: f[0], y: f[1] };
            let mut tile = core::ptr::null_mut();
            let mut point = ee_base::math::types::Ge3DPoint::default();
            crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
                core::ptr::from_ref(&at).cast(),
                &mut tile,
                core::ptr::from_mut(&mut point).cast(),
                false,
            );
            let mut k = SEELX_PICK.lock().unwrap_or_else(|e| e.into_inner());
            (k.0, k.1) = (point.x, point.y);
            0
        }
        EE_SCREENS_SEELX_POINT_X => {
            f[0] = pick().0;
            0
        }
        EE_SCREENS_SEELX_POINT_Y => {
            f[0] = pick().1;
            0
        }
        EE_SCREENS_SEELX_TILE => {
            let at = ee_base::math::types::Ge2DPoint { x: f[0], y: f[1] };
            let mut tile = core::ptr::null_mut();
            let (mut x, mut y): (i32, i32) = (0, 0);
            crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
                core::ptr::from_ref(&at).cast(),
                &mut tile,
                &mut x,
                &mut y,
                false,
            );
            let mut k = SEELX_PICK.lock().unwrap_or_else(|e| e.into_inner());
            (k.2, k.3) = (x, y);
            0
        }
        EE_SCREENS_SEELX_TILE_X => pick().2 as i32,
        EE_SCREENS_SEELX_TILE_Y => pick().3 as i32,
        _ => cpp(EE_SCREENS_SEFMX_SEELX + op, p, i, f),
    }
}

#[cfg(not(test))]
/// The editor events' statements (once EESEEvents.cpp's `ee_screenscpp_sex`): the debug-ids flag on the scenario
/// manager's record. Actions and exit questions use the form host (`EE_SCREENS_SEFMX_SEX`
/// plus the op).
pub fn sex(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    match op {
        EE_SCREENS_SEX_DEBUG_IDS | EE_SCREENS_SEX_SET_DEBUG_IDS => {
            use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
            let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(element_record(EE_SCENARIO_EN_MANAGER, 0)) else {
                return 0;
            };
            ee_sim::scenario::store::with_manager_mut(mid, |mgr| {
                if op == EE_SCREENS_SEX_SET_DEBUG_IDS {
                    mgr.fields.mShowDebugIDs = i[0] != 0;
                    0
                } else {
                    mgr.fields.mShowDebugIDs as i32
                }
            })
            .unwrap_or(0)
        }
        _ => cpp(EE_SCREENS_SEFMX_SEX + op, p, i, f),
    }
}
/// The form events' statements (once EEUIFSETRBPaintType.cpp's `ee_screenscpp_seex`), all in Rust: the reference and
/// the post through the UI exports, new actions and place fills.
#[cfg(not(test))]
pub fn seex(op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
    let out = |i: &mut [i32; 4], v: usize| {
        (i[0], i[1]) = (v as u32 as i32, (v as u64 >> 32) as u32 as i32);
        0
    };
    // SAFETY: (every call) the statement's contract: p0 (and p1) live objects of the op's kind
    unsafe {
        match op {
            EE_SCREENS_SEEX_REFERENCE => {
                crate::screens::obj_direct::ref_reference(p[0] as usize);
                0
            }
            EE_SCREENS_SEEX_NEW_VIEWPORT => {
                use crate::screens::editor_events::EE_SCREENS_SEE_CHANGE_VIEWPORT;
                let e = crate::screens::editor_whole_ffi::ee_screens_see_new(
                    EE_SCREENS_SEE_CHANGE_VIEWPORT,
                    core::ptr::null_mut(),
                );
                out(i, sys::ee_screenscpp_see_wrap(e) as usize)
            }
            // pass the UIEvent* itself through so `see_viewport` extracts its typed payload
            EE_SCREENS_SEEX_EVENT_RUST => out(i, p[0]),
            EE_SCREENS_SEEX_POST_EVENT => match crate::screens::ui_objects::ui() {
                Some(ui) => crate::screens::ui_objects_ffi::ee_screens_ui_post_event(
                    ui,
                    p[0] as *mut c_void,
                    core::ptr::null_mut(),
                ) as i32,
                None => 0,
            },
            EE_SCREENS_SEEX_NEW_QUICK_SAVE => {
                use crate::screens::editor_whole::EE_SCREENS_SEW_QUICK_SAVE;
                let args = [0i32; 4];
                out(
                    i,
                    sys::ee_screenscpp_sea_new(EE_SCREENS_SEW_QUICK_SAVE, p[0] as *mut c_void, args.as_ptr()) as usize,
                )
            }
            crate::screens::editor_events::EE_SCREENS_SEEX_HAS_EDITOR => {
                !crate::screens::ui_objects::editor_form().is_null() as i32
            }
            _ => 0,
        }
    }
}

/// The CRT's `sprintf(text, format, value)` of one floating conversion (`%f`, `%e`, `%g` with the flags `-`, `+`,
/// space, `#`, `0`, a width and a precision; `%%`), the rest of the format copied: the slider labels' formats
/// ("%2.0f", "%#2.1f", "%g").
pub fn c_float_text(format: &[u8], value: f64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < format.len() {
        if format[k] != b'%' {
            out.push(format[k]);
            k += 1;
            continue;
        }
        let start = k;
        k += 1;
        let (mut left, mut plus, mut space, mut alt, mut zero) = (false, false, false, false, false);
        while let Some(&c) = format.get(k) {
            match c {
                b'-' => left = true,
                b'+' => plus = true,
                b' ' => space = true,
                b'#' => alt = true,
                b'0' => zero = true,
                _ => break,
            }
            k += 1;
        }
        let mut width = 0usize;
        while let Some(c) = format.get(k).filter(|c| c.is_ascii_digit()) {
            width = width * 10 + (c - b'0') as usize;
            k += 1;
        }
        let mut precision = None;
        if format.get(k) == Some(&b'.') {
            k += 1;
            let mut n = 0usize;
            while let Some(c) = format.get(k).filter(|c| c.is_ascii_digit()) {
                n = n * 10 + (c - b'0') as usize;
                k += 1;
            }
            precision = Some(n);
        }
        while matches!(format.get(k), Some(b'l' | b'L' | b'h')) {
            k += 1;
        }
        let Some(&conversion) = format.get(k) else {
            out.extend_from_slice(&format[start..]);
            break;
        };
        k += 1;
        let body = match conversion {
            b'%' => {
                out.push(b'%');
                continue;
            }
            b'f' | b'F' => fixed(value.abs(), precision.unwrap_or(6), alt),
            b'e' | b'E' => exponent(value.abs(), precision.unwrap_or(6), alt, conversion == b'E'),
            b'g' | b'G' => general(value.abs(), precision.unwrap_or(6), alt, conversion == b'G'),
            _ => {
                out.extend_from_slice(&format[start..k]);
                continue;
            }
        };
        let sign: &[u8] = if value.is_sign_negative() && !value.is_nan() {
            b"-"
        } else if plus {
            b"+"
        } else if space {
            b" "
        } else {
            b""
        };
        let length = sign.len() + body.len();
        let pad = width.saturating_sub(length);
        if left {
            out.extend_from_slice(sign);
            out.extend_from_slice(&body);
            out.extend(core::iter::repeat_n(b' ', pad));
        } else if zero && value.is_finite() {
            out.extend_from_slice(sign);
            out.extend(core::iter::repeat_n(b'0', pad));
            out.extend_from_slice(&body);
        } else {
            out.extend(core::iter::repeat_n(b' ', pad));
            out.extend_from_slice(sign);
            out.extend_from_slice(&body);
        }
    }
    out
}

/// `%.Nf` of a non-negative value (`#`: the point kept with no digits after it).
fn fixed(v: f64, precision: usize, alt: bool) -> Vec<u8> {
    if !v.is_finite() {
        return if v.is_nan() { b"nan".to_vec() } else { b"inf".to_vec() };
    }
    let mut t = format!("{v:.precision$}").into_bytes();
    if alt && precision == 0 {
        t.push(b'.');
    }
    t
}

/// `%.Ne` of a non-negative value: the exponent signed, at least two digits.
fn exponent(v: f64, precision: usize, alt: bool, upper: bool) -> Vec<u8> {
    if !v.is_finite() {
        return fixed(v, precision, alt);
    }
    let t = format!("{v:.precision$e}");
    let (mantissa, e) = t.split_once('e').unwrap_or((&t, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let mut out = mantissa.as_bytes().to_vec();
    if alt && precision == 0 {
        out.push(b'.');
    }
    out.push(if upper { b'E' } else { b'e' });
    out.push(if e < 0 { b'-' } else { b'+' });
    out.extend_from_slice(format!("{:02}", e.unsigned_abs()).as_bytes());
    out
}

/// `%.Ng` of a non-negative value: N significant digits (at least 1), the fixed form for an exponent from -4 to
/// N-1, else the exponent form; trailing zeros (and a bare point) dropped unless `#`.
fn general(v: f64, precision: usize, alt: bool, upper: bool) -> Vec<u8> {
    if !v.is_finite() {
        return fixed(v, precision, alt);
    }
    let p = precision.max(1);
    // the exponent after rounding to p digits
    let e = if v == 0.0 {
        0
    } else {
        let t = format!("{:.*e}", p - 1, v);
        t.split_once('e').map_or(0, |(_, e)| e.parse::<i32>().unwrap_or(0))
    };
    let mut out = if e < -4 || e >= p as i32 {
        exponent(v, p - 1, alt, upper)
    } else {
        fixed(v, (p as i32 - 1 - e) as usize, alt)
    };
    if !alt {
        let (digits, tail) = match out.iter().position(|&c| c == b'e' || c == b'E') {
            Some(at) => (out[..at].to_vec(), out[at..].to_vec()),
            None => (out.clone(), Vec::new()),
        };
        let mut digits = digits;
        if digits.contains(&b'.') {
            while digits.last() == Some(&b'0') {
                digits.pop();
            }
            if digits.last() == Some(&b'.') {
                digits.pop();
            }
        }
        digits.extend_from_slice(&tail);
        out = digits;
    }
    out
}

/// The elevation tab's host (also the terrain tab's ops from 900): every op composed here.
///
/// # Safety
/// `p` points at the op's three handles, `i` and `f` at four values each.
#[cfg(not(test))]
pub(crate) unsafe fn seel_host(op: u32, p: *const *mut c_void, i: *mut i32, f: *mut f32) -> i32 {
    unsafe {
        let q = [*p as usize, *p.add(1) as usize, *p.add(2) as usize];
        seel(&mut seelx, op, q, &*(i as *const [i32; 4]), &mut *(f as *mut [f32; 4]))
    }
}

#[cfg(test)]
#[path = "editor_tabsx_tests.rs"]
mod tests;
