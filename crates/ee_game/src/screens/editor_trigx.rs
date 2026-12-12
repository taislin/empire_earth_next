//! The trigger tab's host ops that were C++ statement sequences (the scenario editor lane's round 4): the effect and
//! condition screens' generic host (`ee_screenscpp_seet` / `ee_screenscpp_sect`, Scenario Editor/EESETSEffect.cpp:
//! `SeetOp`'s sequences, the entry, its texts and objects, the scenario's lists, the place fills, the tech names and
//! their sort), the object screen's (`ee_screenscpp_seob`, EESETSObject.cpp), the trigger screen's
//! (`ee_screenscpp_setr`, EESETSTrigger.cpp, and `EESETriggerJump`), the trigger tab's (`ee_screenscpp_sets`,
//! EESETriggerScreen.cpp), the area screen's (`ee_screenscpp_sear`, EESETSArea.cpp) and the instructions tab's
//! (`ee_screenscpp_sein`, EESEInstructions.cpp); composed here of single C++ statements in the C++'s order.
//!
//! The statements are numbered once for the family (one C++ statement host per file: `ee_screenscpp_seetx` 0..199,
//! `_seobx` 200.., `_setrx` 300.., `_setsx` 400.., `_searx` 500.., `_seinx` 600..). The live adapter
//! (`editor_trigx_ffi.rs`) handles the model updates. A statement's arguments: p0 (and p1)
//! its objects, i and f its numbers; a statement that makes or finds an object writes it to the word p2 points at;
//! a statement that reads a text writes it into the buffer p2 (capacity i3) and answers its whole length; a text
//! passed in is p1's bytes, i0 of them (p0's for a statement with no object).

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use ee_sim::scenario::fields::EeScenarioObjectFields;
use ee_sim::scenario::lists::*;

use crate::screens::editor_area::*;
use crate::screens::editor_effects::*;
use crate::screens::editor_object::*;
use crate::screens::editor_trigger::*;
use crate::screens::editor_tscreen::EE_SCREENS_SETS_OP_VIEW;

/// One statement: `x(op, p, i, f)`; the answer, i and f as the statement leaves them.
pub type Trgx<'a> = dyn FnMut(u32, [usize; 3], &mut [i32; 4], &mut [f32; 4]) -> i32 + 'a;

// ---------------------------------------------------------------- the statements: ee_screenscpp_seetx (0..199)
/// Names used by the selected effect type.
pub const EE_SCREENS_SEETX_NAMES_GET: u32 = 13;
/// `sprintf(the kept text, the format p0 (i0 bytes), (unsigned long)i1)`; `sprintf(the kept text, the C format p0,
/// (double)f0)`; the kept text.
pub const EE_SCREENS_SEETX_FORMAT_NUMBER: u32 = 26;
pub const EE_SCREENS_SEETX_FORMAT_FLOAT: u32 = 27;
pub const EE_SCREENS_SEETX_KEPT_TEXT: u32 = 28;
/// The scenario's object i0 (found), its `mName`; trigger i0, its `mName`.
pub const EE_SCREENS_SEETX_OBJECT: u32 = 29;
pub const EE_SCREENS_SEETX_OBJECT_NAME: u32 = 30;
pub const EE_SCREENS_SEETX_TRIGGER: u32 = 31;
pub const EE_SCREENS_SEETX_TRIGGER_NAME: u32 = 32;
/// Calamity class i0 (found), its `mID`, `mNameID`; graphic effect i0 (found), its `mIsScenarioListed == true`,
/// `mID`, `mNameStringId`.
pub const EE_SCREENS_SEETX_CALAMITY: u32 = 33;
pub const EE_SCREENS_SEETX_CALAMITY_ID: u32 = 34;
pub const EE_SCREENS_SEETX_CALAMITY_NAME: u32 = 35;
pub const EE_SCREENS_SEETX_GRAPHIC: u32 = 36;
pub const EE_SCREENS_SEETX_GRAPHIC_LISTED: u32 = 37;
pub const EE_SCREENS_SEETX_GRAPHIC_ID: u32 = 38;
pub const EE_SCREENS_SEETX_GRAPHIC_NAME: u32 = 39;
/// `gCPBehaviors[i0]`'s field `EE_SCREENS_SEETX_BEHAVIOR + EE_SCREENS_SEET_B_*`.
pub const EE_SCREENS_SEETX_BEHAVIOR: u32 = 40;
/// `gUnitClassTable[GetUnitTypes()[i0]]` (found); a class p0's `mIsScenarioSelectable == true`, `mUnitType`,
/// `mDomains`.
pub const EE_SCREENS_SEETX_UNIT_TYPE_CLASS: u32 = 48;
pub const EE_SCREENS_SEETX_CLASS_SELECTABLE: u32 = 49;
pub const EE_SCREENS_SEETX_CLASS_TYPE: u32 = 50;
pub const EE_SCREENS_SEETX_CLASS_DOMAINS: u32 = 51;
/// The kept technologies (`sSeetTechs`): cleared, `gTechTree.GetNodeIDs` into them, `EEEpochCount()`, i0 pushed,
/// their count, technology i0, node i0's `mShowInEditor == true`, its `mMakesUnit == false`, entry i0 erased,
/// sorted by name (`SeetTechNameLess`).
pub const EE_SCREENS_SEETX_TECHS_CLEAR: u32 = 52;
pub const EE_SCREENS_SEETX_TECHS_NODE_IDS: u32 = 53;
pub const EE_SCREENS_SEETX_EPOCH_COUNT: u32 = 54;
pub const EE_SCREENS_SEETX_TECHS_PUSH: u32 = 55;
pub const EE_SCREENS_SEETX_TECHS_COUNT: u32 = 56;
pub const EE_SCREENS_SEETX_TECHS_AT: u32 = 57;
pub const EE_SCREENS_SEETX_TECH_SHOWN: u32 = 58;
pub const EE_SCREENS_SEETX_TECH_NO_UNIT: u32 = 59;
pub const EE_SCREENS_SEETX_TECHS_ERASE: u32 = 60;
pub const EE_SCREENS_SEETX_TECHS_SORT: u32 = 61;
/// `gTechTree.Get(i0)` (found); a node p0's `mData->mUnitClass`, `mNameID`, `mID`; `gUnitClassTable[i0] != NULL`,
/// its `mNameStringID`.
pub const EE_SCREENS_SEETX_TECH_NODE: u32 = 62;
pub const EE_SCREENS_SEETX_NODE_UNIT_CLASS: u32 = 63;
pub const EE_SCREENS_SEETX_NODE_NAME_ID: u32 = 64;
pub const EE_SCREENS_SEETX_NODE_ID: u32 = 65;
pub const EE_SCREENS_SEETX_CLASS_EXISTS: u32 = 66;
pub const EE_SCREENS_SEETX_CLASS_NAME_ID: u32 = 67;
/// The editor form's `TriggerCall(i0)`.
pub const EE_SCREENS_SEETX_TRIGGER_CALL: u32 = 68;
/// The scenario's effect i0 (found, its packed store id); the condition's. (71 and 73, an entry's record, went: the
/// screens read it in the scenario store by id)
pub const EE_SCREENS_SEETX_EFFECT_ENTRY: u32 = 70;
pub const EE_SCREENS_SEETX_CONDITION_ENTRY: u32 = 72;
/// The effect p0's text (`EE_SCREENS_SEETX_EFFECT_TEXT + k`, k 0..5: mNewName, mMessage, mFileName, mDescription,
/// mText, mName) and its setter (`_SET_EFFECT_TEXT + k`); the condition's (k 0..2: mChatText, mText, mName).
pub const EE_SCREENS_SEETX_EFFECT_TEXT: u32 = 74;
pub const EE_SCREENS_SEETX_SET_EFFECT_TEXT: u32 = 80;
pub const EE_SCREENS_SEETX_CONDITION_TEXT: u32 = 86;
pub const EE_SCREENS_SEETX_SET_CONDITION_TEXT: u32 = 89;
/// The effect p0's `mObjects.assign(p1, p1 + i0)`.
pub const EE_SCREENS_SEETX_SET_OBJECTS: u32 = 92;
/// The scenario's list i0: `SortList`, `MoveEntry(i1, i2 != 0)`, `DeleteEntry(i1)`, `DuplicateEntry(i1)`,
/// `NewEntry`.
pub const EE_SCREENS_SEETX_SM_SORT: u32 = 93;
pub const EE_SCREENS_SEETX_SM_MOVE: u32 = 94;
pub const EE_SCREENS_SEETX_SM_DELETE: u32 = 95;
pub const EE_SCREENS_SEETX_SM_DUPLICATE: u32 = 96;
pub const EE_SCREENS_SEETX_SM_NEW: u32 = 97;
/// `gUnitClassTable[i0]`'s `mCategory`, its `mIsScenarioSelectable == true`; `EEUnitClassCount()`.
pub const EE_SCREENS_SEETX_CLASS_CATEGORY: u32 = 99;
pub const EE_SCREENS_SEETX_CLASS_SELECTABLE_AT: u32 = 100;
pub const EE_SCREENS_SEETX_CLASS_COUNT: u32 = 101;

// ---------------------------------------------------------------- the statements: ee_screenscpp_seobx (200..)
/// The kept unit types: cleared, i0 pushed, sorted (`EESETSOUnitTypeNameLess`), their count, type i0.
pub const EE_SCREENS_SEOBX_TYPES_CLEAR: u32 = 206;
pub const EE_SCREENS_SEOBX_TYPES_PUSH: u32 = 207;
pub const EE_SCREENS_SEOBX_TYPES_SORT: u32 = 208;
pub const EE_SCREENS_SEOBX_TYPES_COUNT: u32 = 209;
pub const EE_SCREENS_SEOBX_TYPES_AT: u32 = 210;
// (211, the object p0's record, went: the editor reads and writes it in the scenario store by id)
/// The object p0's `SetParent(i1)`.
pub const EE_SCREENS_SEOBX_SET_PARENT: u32 = 214;
/// The object p0's `SetName(the text)`.
pub const EE_SCREENS_SEOBX_SET_NAME: u32 = 216;
/// The editor's selected unit i0's class's `mNameStringID`.
pub const EE_SCREENS_SEOBX_SELECTED_NAME_ID: u32 = 224;
// ---------------------------------------------------------------- the statements: ee_screenscpp_setrx (300..)
/// The trigger p0's `SetName(the text)`, `SetText(the text)`, `mName`, `mText`.
pub const EE_SCREENS_SETRX_SET_NAME: u32 = 300;
pub const EE_SCREENS_SETRX_SET_TEXT: u32 = 301;
pub const EE_SCREENS_SETRX_NAME: u32 = 302;
pub const EE_SCREENS_SETRX_TEXT: u32 = 303;
/// The trigger p0's condition i0 (found), its `mIsNot`, `mValue`, `mOperator`; its effect i0 (found), its
/// `mDelay`, `mEffectIndex`, `mOperator`.
pub const EE_SCREENS_SETRX_CONDITION: u32 = 304;
pub const EE_SCREENS_SETRX_CONDITION_NOT: u32 = 305;
pub const EE_SCREENS_SETRX_CONDITION_VALUE: u32 = 306;
pub const EE_SCREENS_SETRX_CONDITION_OPERATOR: u32 = 307;
pub const EE_SCREENS_SETRX_EFFECT: u32 = 308;
pub const EE_SCREENS_SETRX_EFFECT_DELAY: u32 = 309;
pub const EE_SCREENS_SETRX_EFFECT_INDEX: u32 = 310;
pub const EE_SCREENS_SETRX_EFFECT_OPERATOR: u32 = 311;
/// The trigger p0's `SetConditionOperator(i0, i1)`, `SetEffectOperator(i0, i1)`, `DeleteCondition(i0)`,
/// `DeleteEffect(i0)`.
pub const EE_SCREENS_SETRX_SET_CONDITION_OPERATOR: u32 = 312;
pub const EE_SCREENS_SETRX_SET_EFFECT_OPERATOR: u32 = 313;
pub const EE_SCREENS_SETRX_DELETE_CONDITION: u32 = 314;
pub const EE_SCREENS_SETRX_DELETE_EFFECT: u32 = 315;
/// The scenario's condition i0 is an object condition (`GetType() == kSMConditionObject`), the conditions' count.
pub const EE_SCREENS_SETRX_CONDITION_IS_OBJECT: u32 = 318;
pub const EE_SCREENS_SETRX_CONDITION_COUNT: u32 = 319;
/// The editor form's trigger tab (found).
pub const EE_SCREENS_SETRX_TRIGGER_TAB: u32 = 320;
/// The trigger p0's value `EE_SCREENS_SETRX_GET + EE_SCREENS_SETR_V_*` (mIsOn, mConditionDuration, mIsLooping,
/// mIsInCinematic, the condition and effect counts) and its setter `_SET + v` to i0 (`SetIsOn(i0 != 0)`,
/// `SetConditionDuration((unsigned long)(long)i0)`, `SetIsLooping`, `SetIsInCinematic`); `SetCondition(i0, i1 != 0,
/// i2)`, `SetEffect(i0, i1, i2)`.
pub const EE_SCREENS_SETRX_GET: u32 = 330;
pub const EE_SCREENS_SETRX_SET: u32 = 336;
pub const EE_SCREENS_SETRX_SET_CONDITION: u32 = 340;
pub const EE_SCREENS_SETRX_SET_EFFECT: u32 = 341;

// ------------------------------------------ the statements (400..): Rust, editor_hosts.rs setsx
/// Editor form and view operations.
pub const EE_SCREENS_SETSX_SET_GAME_VIEW: u32 = 429;
pub const EE_SCREENS_SETSX_GAME_VIEW_RECT: u32 = 430;
/// Reset camera tracking, refresh the minimap and request a frame.
pub const EE_SCREENS_SETSX_CLEAR_529066: u32 = 434;
pub const EE_SCREENS_SETSX_CLEAR_FOLLOWING: u32 = 435;
pub const EE_SCREENS_SETSX_CLEAR_529068: u32 = 436;
pub const EE_SCREENS_SETSX_MINIMAP: u32 = 437;
pub const EE_SCREENS_SETSX_MINIMAP_REFRESH: u32 = 438;
pub const EE_SCREENS_SETSX_REDRAW_ALL: u32 = 439;

// ---------------------------------------------------------------- the statements: ee_screenscpp_searx (500..)
/// The scenario's area i0 (found); an area p0's `GetName()`, `GetText()`, its rectangle's left, top, right, bottom
/// (`EE_SCREENS_SEARX_RECT + n`, into f0), anchor x, y, flags
/// (1 has a rectangle, 2 an anchor), select mode; `mName = the text`, `mText = the text`,
/// `mSelectMode = i0`, `SetRectangle(f)`, `SetAnchor(i0, i1)`.
pub const EE_SCREENS_SEARX_AREA: u32 = 500;
pub const EE_SCREENS_SEARX_NAME: u32 = 501;
pub const EE_SCREENS_SEARX_TEXT: u32 = 502;
pub const EE_SCREENS_SEARX_ANCHOR_X: u32 = 504;
pub const EE_SCREENS_SEARX_ANCHOR_Y: u32 = 505;
pub const EE_SCREENS_SEARX_HAS: u32 = 506;
pub const EE_SCREENS_SEARX_SELECT_MODE: u32 = 507;
pub const EE_SCREENS_SEARX_SET_NAME: u32 = 508;
pub const EE_SCREENS_SEARX_SET_TEXT: u32 = 509;
pub const EE_SCREENS_SEARX_SET_SELECT_MODE: u32 = 510;
pub const EE_SCREENS_SEARX_SET_RECT: u32 = 511;
pub const EE_SCREENS_SEARX_SET_ANCHOR: u32 = 512;
pub const EE_SCREENS_SEARX_RECT: u32 = 530;
/// The point (f0, f1, or the mouse's for i0 != 0) kept; the kept x and y zeroed (the C++'s `theX = 0, theY = 0`),
/// the kept location reset; `PickScreenTile(the point, x, y, true) != NULL`; `GetTileAt(the point, x, y)` (found);
/// `GetScreenLine(the point)` into the kept line; the line solved at the tile p0's height into the location; x and
/// y set to the location's, truncated; the kept x, y.
pub const EE_SCREENS_SEARX_POINT: u32 = 513;
pub const EE_SCREENS_SEARX_XY_RESET: u32 = 534;
pub const EE_SCREENS_SEARX_LOCATION_RESET: u32 = 535;
pub const EE_SCREENS_SEARX_PICK: u32 = 514;
pub const EE_SCREENS_SEARX_TILE_AT: u32 = 515;
pub const EE_SCREENS_SEARX_SCREEN_LINE: u32 = 516;
pub const EE_SCREENS_SEARX_SOLVE: u32 = 517;
pub const EE_SCREENS_SEARX_GROUND_X: u32 = 518;
pub const EE_SCREENS_SEARX_GROUND_Y: u32 = 519;
pub const EE_SCREENS_SEARX_X: u32 = 536;
pub const EE_SCREENS_SEARX_Y: u32 = 537;
/// The left mouse button's `GetValue() > 0`, `JustPressed()`, `JustUnpressed()`.
pub const EE_SCREENS_SEARX_LBUTTON_DOWN: u32 = 520;
pub const EE_SCREENS_SEARX_LBUTTON_PRESSED: u32 = 521;
pub const EE_SCREENS_SEARX_LBUTTON_UNPRESSED: u32 = 522;
/// Mouse and edge-scroll bounds for a map drag.
pub const EE_SCREENS_SEARX_BOUNDS_VIEW: u32 = 524;
pub const EE_SCREENS_SEARX_BOUNDS_WINDOW: u32 = 526;
/// The view rectangle's sides (`gViewport.GetViewRectangle()`'s left, top, right, bottom) and the game window's
/// width and height (as floats) into f0; the edge scroll's edges `= GERectangle(f0, f1, f2, f3)` (round 6: the
/// edges' arithmetic, the view or the window less one, is Rust's).
pub const EE_SCREENS_SEARX_VIEW_LEFT: u32 = 580;
pub const EE_SCREENS_SEARX_VIEW_TOP: u32 = 581;
pub const EE_SCREENS_SEARX_VIEW_RIGHT: u32 = 582;
pub const EE_SCREENS_SEARX_VIEW_BOTTOM: u32 = 583;
pub const EE_SCREENS_SEARX_WINDOW_WIDTH: u32 = 584;
pub const EE_SCREENS_SEARX_WINDOW_HEIGHT: u32 = 585;
pub const EE_SCREENS_SEARX_SET_EDGES: u32 = 586;

// ---------------------------------------------------------------- the toolkit's calls, answered in Rust (900..)
/// Read and update the trigger draft name and description.
pub const EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT: u32 = 901;
pub const EE_SCREENS_TRGX_R_TRIGGER_NAME: u32 = 902;
pub const EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION: u32 = 903;
/// The language string i0 (`gResource->GetString`: -1 when there is none, the caller's text left alone).
pub const EE_SCREENS_TRGX_R_STRING: u32 = 913;
/// Select an entry and open the target trigger sub-screen.
pub const EE_SCREENS_TRGX_R_SETS_SUB_SELECT: u32 = 916;
pub const EE_SCREENS_TRGX_R_SETS_CALL: u32 = 917;

// ---- numbers of the C++
/// `kMovementAir`, `kMovementSea`.
const MOVEMENT_AIR: i32 = 1;
const MOVEMENT_SEA: i32 = 4;
/// `kUnitCategoryProjectile`, `kUnitCategoryMissile`.
const CATEGORY_PROJECTILE: i32 = 9;
const CATEGORY_MISSILE: i32 = 0xc;
/// `kSETriggerTabTrigger` (the first sub-tab radio's id).
const TAB_TRIGGER: i32 = 0x7d0;
/// The trigger tab's calls (`EE_SCREENS_SETS_*` of editor_tscreen_ffi.rs): the
/// sub-tab shown, the texts' and the alpha sort's shows and hides.
const SETS_SHOW_TAB: i32 = 8;
const SETS_HIDE_TEXT: i32 = 11;
const SETS_SHOW_TEXT: i32 = 12;
const SETS_HIDE_ALPHA_SORT: i32 = 13;
const SETS_SHOW_ALPHA_SORT: i32 = 14;

// -------------------------------------------------------------------------------------------------- the helpers

/// A statement over a copy of its integers.
fn st(x: &mut Trgx, op: u32, p: [usize; 3], a: [i32; 4]) -> i32 {
    let mut a = a;
    x(op, p, &mut a, &mut [0.0; 4])
}

/// A statement's float answer (f0).
fn fl(x: &mut Trgx, op: u32) -> f32 {
    let mut f = [0.0f32; 4];
    x(op, [0; 3], &mut [0; 4], &mut f);
    f[0]
}

/// A statement over floats.
fn stf(x: &mut Trgx, op: u32, p: [usize; 3], a: [i32; 4], f: [f32; 4]) -> i32 {
    let mut a = a;
    let mut f = f;
    x(op, p, &mut a, &mut f)
}

/// A finding or making statement: the object it writes to the word p2 points at.
fn find(x: &mut Trgx, op: u32, p0: usize, p1: usize, a: [i32; 4]) -> usize {
    find_f(x, op, p0, p1, a, [0.0; 4])
}

fn find_f(x: &mut Trgx, op: u32, p0: usize, p1: usize, a: [i32; 4], f: [f32; 4]) -> usize {
    let mut out = 0usize;
    stf(x, op, [p0, p1, &mut out as *mut usize as usize], a, f);
    out
}

/// A reading statement's text (into a buffer, again larger when it did not fit).
fn text(x: &mut Trgx, op: u32, p0: usize, p1: usize, a: [i32; 3]) -> Vec<u8> {
    let mut buf = vec![0u8; 256];
    loop {
        let n = st(x, op, [p0, p1, buf.as_mut_ptr() as usize], [a[0], a[1], a[2], buf.len() as i32]);
        if n < 0 {
            return Vec::new();
        }
        if (n as usize) <= buf.len() {
            buf.truncate(n as usize);
            return buf;
        }
        buf = vec![0u8; n as usize];
    }
}

/// A statement taking a text: p0 the object, p1 the text, i0 its length, then the integers `a`.
fn put(x: &mut Trgx, op: u32, p0: usize, t: &[u8], a: [i32; 3]) -> i32 {
    st(x, op, [p0, t.as_ptr() as usize, 0], [t.len() as i32, a[0], a[1], a[2]])
}

/// The language string `id` (`None`: none, the C++ leaves its text alone).
fn string(x: &mut Trgx, id: i32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 4500];
    let n = st(x, EE_SCREENS_TRGX_R_STRING, [0, 0, buf.as_mut_ptr() as usize], [id, 0, 0, buf.len() as i32]);
    if n < 0 {
        return None;
    }
    buf.truncate((n as usize).min(buf.len()));
    Some(buf)
}

/// The language string `id` into a fresh text (empty when there is none).
fn string_new(x: &mut Trgx, id: i32) -> Vec<u8> {
    string(x, id).unwrap_or_default()
}

/// `text` as the C++ `sprintf` text pointer took it (up to its first NUL).
fn c_str(t: &[u8]) -> &[u8] {
    &t[..t.iter().position(|&b| b == 0).unwrap_or(t.len())]
}

/// The scenario's list `list`'s entry operation (`EE_SCREENS_SEOB_SM_*`; the screens' list buttons).
fn entry_list(x: &mut Trgx, list: u32, op: i32, entry: i32) {
    let l = list as i32;
    match op {
        EE_SCREENS_SEOB_SM_SORT => st(x, EE_SCREENS_SEETX_SM_SORT, [0; 3], [l, 0, 0, 0]),
        EE_SCREENS_SEOB_SM_DOWN => st(x, EE_SCREENS_SEETX_SM_MOVE, [0; 3], [l, entry, 0, 0]),
        EE_SCREENS_SEOB_SM_UP => st(x, EE_SCREENS_SEETX_SM_MOVE, [0; 3], [l, entry, 1, 0]),
        EE_SCREENS_SEOB_SM_DELETE => st(x, EE_SCREENS_SEETX_SM_DELETE, [0; 3], [l, entry, 0, 0]),
        EE_SCREENS_SEOB_SM_DUPLICATE => st(x, EE_SCREENS_SEETX_SM_DUPLICATE, [0; 3], [l, entry, 0, 0]),
        _ => st(x, EE_SCREENS_SEETX_SM_NEW, [0; 3], [l, 0, 0, 0]),
    };
}

// -------------------------------------------------------------------------------------------- the tech names

/// `SeetTechName`: a technology's name in the editor (its unit class's name when it makes one).
pub fn tech_name(x: &mut Trgx, id: i32) -> Vec<u8> {
    let node = find(x, EE_SCREENS_SEETX_TECH_NODE, 0, 0, [id as i32, 0, 0, 0]);
    if node == 0 {
        return Vec::new();
    }
    let class = st(x, EE_SCREENS_SEETX_NODE_UNIT_CLASS, [node, 0, 0], [0; 4]);
    let name = if class >= 0 && st(x, EE_SCREENS_SEETX_CLASS_EXISTS, [0; 3], [class, 0, 0, 0]) != 0 {
        st(x, EE_SCREENS_SEETX_CLASS_NAME_ID, [0; 3], [class, 0, 0, 0])
    } else {
        st(x, EE_SCREENS_SEETX_NODE_NAME_ID, [node, 0, 0], [0; 4])
    };
    string_new(x, name)
}

/// `SeetTechNameLess`: the names' multibyte order (`UWCompare < 0`).
pub fn tech_less(x: &mut Trgx, a: i32, b: i32) -> bool {
    let (a, b) = (tech_name(x, a), tech_name(x, b));
    mbs_less(&a, &b)
}

/// `UWCompare(a, b) < 0` (`PlatMbsCmp`).
pub fn mbs_less(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = (ee_base::plat_ui::font::c_terminated(a), ee_base::plat_ui::font::c_terminated(b));
    // SAFETY: two NUL-terminated strings
    unsafe { ee_base::plat_core::string::PlatMbsCmp(a.as_ptr(), b.as_ptr()) < 0 }
}

/// `EESETSOUnitTypeNameLess`: type 0 first, then the classes by name (a missing class's name empty).
pub fn unit_type_less(x: &mut Trgx, a: u32, b: u32) -> bool {
    if a == 0 {
        return true;
    }
    let name = |x: &mut Trgx, t: u32| {
        if st(x, EE_SCREENS_SEETX_CLASS_EXISTS, [0; 3], [t as i32, 0, 0, 0]) != 0 {
            let id = st(x, EE_SCREENS_SEETX_CLASS_NAME_ID, [0; 3], [t as i32, 0, 0, 0]);
            string_new(x, id)
        } else {
            Vec::new()
        }
    };
    let (a, b) = (name(x, a), name(x, b));
    mbs_less(&a, &b)
}

// ----------------------------------------------------------------- the effect and condition screens' generic host

/// The generic host's op composed (`condition`: the condition screen's host, `ee_screenscpp_sect`), or `None` for
/// the C++ host's. p0 the controls, p1 the entry or a handle, p2 a buffer or an out word; i0 the control array, i1
/// its index, i2 and i3 the arguments.
pub fn seet(x: &mut Trgx, condition: bool, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    let k = i[1];
    // a text op's answer into its buffer (p2, capacity i1)
    // SAFETY: p2 holds i1 bytes (the op's contract)
    let out = |t: &[u8]| unsafe { write(p[2], k, t) };
    Some(match op {
        EE_SCREENS_SEET_OP_FORMAT_NUMBER => {
            let format = string_new(x, i[2]);
            put(x, EE_SCREENS_SEETX_FORMAT_NUMBER, 0, &format, [i[3], 0, 0]);
            let t = text(x, EE_SCREENS_SEETX_KEPT_TEXT, 0, 0, [0; 3]);
            out(&t)
        }
        EE_SCREENS_SEET_OP_FORMAT_FLOAT => {
            stf(x, EE_SCREENS_SEETX_FORMAT_FLOAT, [p[1], 0, 0], [0; 4], *f);
            let t = text(x, EE_SCREENS_SEETX_KEPT_TEXT, 0, 0, [0; 3]);
            out(&t)
        }
        EE_SCREENS_SEET_OP_NAMES => st(x, EE_SCREENS_SEETX_NAMES_GET, [0; 3], [i[2], 0, 0, 0]),
        EE_SCREENS_SEET_OP_OBJECT_NAME | EE_SCREENS_SEET_OP_TRIGGER_NAME => {
            let (get, name) = if op == EE_SCREENS_SEET_OP_OBJECT_NAME {
                (EE_SCREENS_SEETX_OBJECT, EE_SCREENS_SEETX_OBJECT_NAME)
            } else {
                (EE_SCREENS_SEETX_TRIGGER, EE_SCREENS_SEETX_TRIGGER_NAME)
            };
            let o = find(x, get, 0, 0, [i[2], 0, 0, 0]);
            if o == 0 {
                -1
            } else {
                let t = text(x, name, o, 0, [0; 3]);
                out(&t)
            }
        }
        EE_SCREENS_SEET_OP_CALAMITY => {
            let c = find(x, EE_SCREENS_SEETX_CALAMITY, 0, 0, [i[2], 0, 0, 0]);
            if c == 0 {
                return Some(0);
            }
            i[2] = st(x, EE_SCREENS_SEETX_CALAMITY_ID, [c, 0, 0], [0; 4]);
            i[3] = st(x, EE_SCREENS_SEETX_CALAMITY_NAME, [c, 0, 0], [0; 4]);
            1
        }
        EE_SCREENS_SEET_OP_GRAPHIC => {
            let g = find(x, EE_SCREENS_SEETX_GRAPHIC, 0, 0, [i[2], 0, 0, 0]);
            if g == 0 || st(x, EE_SCREENS_SEETX_GRAPHIC_LISTED, [g, 0, 0], [0; 4]) == 0 {
                return Some(0);
            }
            i[2] = st(x, EE_SCREENS_SEETX_GRAPHIC_ID, [g, 0, 0], [0; 4]);
            i[3] = st(x, EE_SCREENS_SEETX_GRAPHIC_NAME, [g, 0, 0], [0; 4]);
            1
        }
        EE_SCREENS_SEET_OP_BEHAVIOR => {
            // (an unknown field: the scale, the C++'s default)
            let field = if (EE_SCREENS_SEET_B_SETTABLE..=EE_SCREENS_SEET_B_FLOAT_SCALE).contains(&i[3]) {
                i[3]
            } else {
                EE_SCREENS_SEET_B_FLOAT_SCALE
            };
            st(x, EE_SCREENS_SEETX_BEHAVIOR + field as u32, [0; 3], [i[2], 0, 0, 0])
        }
        EE_SCREENS_SEET_OP_UNIT_TYPE => {
            let class = find(x, EE_SCREENS_SEETX_UNIT_TYPE_CLASS, 0, 0, [i[2], 0, 0, 0]);
            if st(x, EE_SCREENS_SEETX_CLASS_SELECTABLE, [class, 0, 0], [0; 4]) == 0 {
                return Some(-1);
            }
            i[2] = st(x, EE_SCREENS_SEETX_CLASS_TYPE, [class, 0, 0], [0; 4]);
            let domains = st(x, EE_SCREENS_SEETX_CLASS_DOMAINS, [class, 0, 0], [0; 4]);
            if domains & MOVEMENT_AIR == MOVEMENT_AIR {
                EE_SCREENS_SEET_D_AIR
            } else if domains & MOVEMENT_SEA == MOVEMENT_SEA {
                EE_SCREENS_SEET_D_SEA
            } else {
                EE_SCREENS_SEET_D_LAND
            }
        }
        EE_SCREENS_SEET_OP_TECHS => {
            // the tree's nodes and the epochs, those shown in the editor (i2: and making no unit, the condition
            // types'), sorted by name (the originals' first Show)
            st(x, EE_SCREENS_SEETX_TECHS_CLEAR, [0; 3], [0; 4]);
            st(x, EE_SCREENS_SEETX_TECHS_NODE_IDS, [0; 3], [0; 4]);
            let mut epoch = 0;
            while epoch < st(x, EE_SCREENS_SEETX_EPOCH_COUNT, [0; 3], [0; 4]) as u32 {
                st(x, EE_SCREENS_SEETX_TECHS_PUSH, [0; 3], [epoch as i32, 0, 0, 0]);
                epoch += 1;
            }
            let mut index = 0;
            while index < st(x, EE_SCREENS_SEETX_TECHS_COUNT, [0; 3], [0; 4]) {
                let id = st(x, EE_SCREENS_SEETX_TECHS_AT, [0; 3], [index, 0, 0, 0]);
                if st(x, EE_SCREENS_SEETX_TECH_SHOWN, [0; 3], [id, 0, 0, 0]) != 0
                    && (i[2] == 0 || st(x, EE_SCREENS_SEETX_TECH_NO_UNIT, [0; 3], [id, 0, 0, 0]) != 0)
                {
                    index += 1;
                } else {
                    st(x, EE_SCREENS_SEETX_TECHS_ERASE, [0; 3], [index, 0, 0, 0]);
                }
            }
            st(x, EE_SCREENS_SEETX_TECHS_SORT, [0; 3], [0; 4]);
            st(x, EE_SCREENS_SEETX_TECHS_COUNT, [0; 3], [0; 4])
        }
        EE_SCREENS_SEET_OP_TECH_LINE => {
            let node = find(x, EE_SCREENS_SEETX_TECH_NODE, 0, 0, [i[2], 0, 0, 0]);
            let mut t = tech_name(x, i[2] as i32);
            if node != 0 && c_str(&t) == b"FONTS" {
                let id = st(x, EE_SCREENS_SEETX_NODE_ID, [node, 0, 0], [0; 4]) as i32;
                t = format!("BAD Node {id} - (name not available in release)").into_bytes();
            }
            out(&t)
        }
        EE_SCREENS_SEET_OP_TECH_NAME => {
            let t = tech_name(x, i[2] as i32);
            out(&t)
        }
        EE_SCREENS_SEET_OP_TSCREEN => {
            let what = match i[2] {
                EE_SCREENS_SEET_TS_HIDE_TEXT => SETS_HIDE_TEXT,
                EE_SCREENS_SEET_TS_SHOW_ALPHA_SORT => SETS_SHOW_ALPHA_SORT,
                _ => SETS_SHOW_TEXT,
            };
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [what, 0, 0, 0]);
            0
        }
        EE_SCREENS_SEET_OP_TEXT_BOX => {
            let t = text(x, EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION, 0, 0, [0; 3]);
            out(&t)
        }
        // ---- the entry's ops (ee_screenscpp_seet's and ee_screenscpp_sect's own)
        EE_SCREENS_SEET_OP_ENTRY => {
            let get = if condition { EE_SCREENS_SEETX_CONDITION_ENTRY } else { EE_SCREENS_SEETX_EFFECT_ENTRY };
            let e = find(x, get, 0, 0, [i[2], 0, 0, 0]);
            // SAFETY: p2 holds an out word (the op's contract)
            unsafe { *(p[2] as *mut usize) = e };
            0
        }
        EE_SCREENS_SEET_OP_LIST => {
            let list = if condition { EE_SCENARIO_LIST_CONDITIONS } else { EE_SCENARIO_LIST_EFFECTS };
            entry_list(x, list, i[2], i[3]);
            0
        }
        EE_SCREENS_SEET_OP_EFFECT_TEXT | EE_SCREENS_SEET_OP_SET_EFFECT_TEXT => {
            let field = if condition {
                match i[2] {
                    EE_SCREENS_SEET_S_CHAT => 0,
                    EE_SCREENS_SEET_S_TEXT => 1,
                    _ => 2,
                }
            } else {
                match i[2] {
                    EE_SCREENS_SEET_S_NEW_NAME => 0,
                    EE_SCREENS_SEET_S_MESSAGE => 1,
                    EE_SCREENS_SEET_S_FILE_NAME => 2,
                    EE_SCREENS_SEET_S_DESCRIPTION => 3,
                    EE_SCREENS_SEET_S_TEXT => 4,
                    _ => 5,
                }
            };
            let (get, set) = if condition {
                (EE_SCREENS_SEETX_CONDITION_TEXT, EE_SCREENS_SEETX_SET_CONDITION_TEXT)
            } else {
                (EE_SCREENS_SEETX_EFFECT_TEXT, EE_SCREENS_SEETX_SET_EFFECT_TEXT)
            };
            if op == EE_SCREENS_SEET_OP_EFFECT_TEXT {
                let t = text(x, get + field, p[1], 0, [0; 3]);
                out(&t)
            } else {
                // SAFETY: p2 holds i3 bytes (the op's contract)
                let t = unsafe { bytes(p[2], i[3]) };
                put(x, set + field, p[1], &t, [0; 3]);
                0
            }
        }
        EE_SCREENS_SEET_OP_SET_OBJECTS if !condition => {
            st(x, EE_SCREENS_SEETX_SET_OBJECTS, [p[1], p[2], 0], [i[2].max(0), 0, 0, 0]);
            0
        }
        _ => return None,
    })
}

/// `SeetBytes`' input: the `n` bytes at `p`.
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

/// `SeetWrite` into the caller's buffer `out` (capacity `cap`): the whole length.
///
/// # Safety
/// `out` holds `cap` bytes (or `cap` is not positive).
unsafe fn write(out: usize, cap: i32, t: &[u8]) -> i32 {
    let n = t.len().min(cap.max(0) as usize);
    if n > 0 {
        // SAFETY: the contract
        unsafe { core::ptr::copy_nonoverlapping(t.as_ptr(), out as *mut u8, n) };
    }
    t.len() as i32
}

// --------------------------------------------------------------------------------------- the object screen's host

/// The object screen's host op composed (`ee_screenscpp_seob`), or `None` for the C++ host's.
pub fn seob(x: &mut Trgx, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> Option<i32> {
    // the ops on a scenario object (the C++'s: nothing for a missing one but the existence test)
    let object_op = matches!(
        op,
        EE_SCREENS_SEOB_OP_OBJ_GET
            | EE_SCREENS_SEOB_OP_OBJ_SET
            | EE_SCREENS_SEOB_OP_OBJ_EXISTS
            | EE_SCREENS_SEOB_OP_OBJ_SET_NAME
            | EE_SCREENS_SEOB_OP_OBJ_NAME_FROM_SCREEN
            | EE_SCREENS_SEOB_OP_NAME_TO_EDIT
    );
    let o = if object_op { find(x, EE_SCREENS_SEETX_OBJECT, 0, 0, [i[0], 0, 0, 0]) } else { 0 };
    if object_op && o == 0 && op != EE_SCREENS_SEOB_OP_OBJ_EXISTS {
        return Some(0);
    }
    Some(match op {
        EE_SCREENS_SEOB_OP_UNIT_TYPES => {
            st(x, EE_SCREENS_SEOBX_TYPES_CLEAR, [0; 3], [0; 4]);
            st(x, EE_SCREENS_SEOBX_TYPES_PUSH, [0; 3], [0; 4]);
            let mut t = 1;
            while t < st(x, EE_SCREENS_SEETX_CLASS_COUNT, [0; 3], [0; 4]) as u32 {
                let n = t as i32;
                if st(x, EE_SCREENS_SEETX_CLASS_EXISTS, [0; 3], [n, 0, 0, 0]) != 0
                    && st(x, EE_SCREENS_SEETX_CLASS_CATEGORY, [0; 3], [n, 0, 0, 0]) != CATEGORY_PROJECTILE
                    && st(x, EE_SCREENS_SEETX_CLASS_CATEGORY, [0; 3], [n, 0, 0, 0]) != CATEGORY_MISSILE
                    && st(x, EE_SCREENS_SEETX_CLASS_SELECTABLE_AT, [0; 3], [n, 0, 0, 0]) != 0
                {
                    st(x, EE_SCREENS_SEOBX_TYPES_PUSH, [0; 3], [n, 0, 0, 0]);
                }
                t += 1;
            }
            st(x, EE_SCREENS_SEOBX_TYPES_SORT, [0; 3], [0; 4]);
            let n = st(x, EE_SCREENS_SEOBX_TYPES_COUNT, [0; 3], [0; 4]);
            let w = p[0] as *mut u32;
            for k in 0..n.min(i[0]).max(0) {
                let v = st(x, EE_SCREENS_SEOBX_TYPES_AT, [0; 3], [k, 0, 0, 0]);
                // SAFETY: p0 holds i0 words (the op's contract)
                unsafe { *w.add(k as usize) = v as u32 };
            }
            n
        }
        EE_SCREENS_SEOB_OP_SM => {
            entry_list(x, EE_SCENARIO_LIST_OBJECTS, i[0], i[1]);
            0
        }
        EE_SCREENS_SEOB_OP_TRIGGER_TEXT => {
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_HIDE_TEXT, 0, 0, 0]);
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_SHOW_ALPHA_SORT, 0, 0, 0]);
            0
        }
        EE_SCREENS_SEOB_OP_OBJ_GET => object_fields(o, |r| match seob_flag(r, i[1]) {
            Some(b) => *b as i32,
            None => *seob_field(r, i[1]) as i32,
        }),
        EE_SCREENS_SEOB_OP_OBJ_SET if i[1] == EE_SCREENS_SEOB_F_PARENT => {
            st(x, EE_SCREENS_SEOBX_SET_PARENT, [o, 0, 0], [i[1], i[2], 0, 0]);
            0
        }
        EE_SCREENS_SEOB_OP_OBJ_SET => {
            object_fields(o, |r| match seob_flag(r, i[1]) {
                Some(b) => *b = i[2] != 0,
                // (a none selection is all ones, as the original's unsigned long)
                None => *seob_field(r, i[1]) = i[2] as i32 as u32,
            });
            0
        }
        EE_SCREENS_SEOB_OP_OBJ_NAME_FROM_SCREEN => {
            let t = text(x, EE_SCREENS_TRGX_R_TRIGGER_NAME, 0, 0, [0; 3]);
            put(x, EE_SCREENS_SEOBX_SET_NAME, o, c_str(&t), [0; 3]);
            0
        }
        EE_SCREENS_SEOB_OP_OBJ_EXISTS => (o != 0) as i32,
        EE_SCREENS_SEOB_OP_NAME_TO_EDIT => {
            let t = text(x, EE_SCREENS_SEETX_OBJECT_NAME, o, 0, [0; 3]);
            put(x, EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT, 0, &t, [0; 3]);
            0
        }
        EE_SCREENS_SEOB_OP_TEXT => {
            let t = match i[0] {
                EE_SCREENS_SEOB_TEXT_OBJECT_NAME => {
                    let o = find(x, EE_SCREENS_SEETX_OBJECT, 0, 0, [i[1], 0, 0, 0]);
                    if o == 0 {
                        return Some(-1);
                    }
                    text(x, EE_SCREENS_SEETX_OBJECT_NAME, o, 0, [0; 3])
                }
                EE_SCREENS_SEOB_TEXT_UNIT_CLASS => {
                    let id = st(x, EE_SCREENS_SEOBX_SELECTED_NAME_ID, [0; 3], [i[1], 0, 0, 0]);
                    let Some(name) = string(x, id) else { return Some(-1) };
                    name
                }
                _ => Vec::new(),
            };
            // SAFETY: p0 holds i2 bytes (the op's contract)
            unsafe { write(p[0], i[2], c_str(&t)) }
        }
        EE_SCREENS_SEOB_OP_OBJ_SET_NAME => {
            // SAFETY: p0 holds i1 bytes (the op's contract)
            let t = unsafe { bytes(p[0], i[1]) };
            put(x, EE_SCREENS_SEOBX_SET_NAME, o, c_str(&t), [0; 3]);
            let t = text(x, EE_SCREENS_SEETX_OBJECT_NAME, o, 0, [0; 3]);
            put(x, EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT, 0, &t, [0; 3]);
            0
        }
        _ => return None,
    })
}

/// Runs `f` on the record of the scenario object `o` (`EE_SCREENS_SEETX_OBJECT`'s answer, a packed
/// [`ee_sim::ids::ScenarioElementId`]) in the scenario store. An object no longer in the store reads 0 and takes no
/// write, as a missing object does (the C++'s: nothing for a missing one).
fn object_fields<R: Default>(o: usize, f: impl FnOnce(&mut EeScenarioObjectFields) -> R) -> R {
    ee_sim::ids::ScenarioElementId::from_raw(o as u64)
        .and_then(|id| ee_sim::scenario::store::with_object_mut(id, |obj| f(&mut obj.mFields)))
        .unwrap_or_default()
}

/// The object's flag `field` (`EE_SCREENS_SEOB_F_*`), `None` for a number field.
fn seob_flag(o: &mut EeScenarioObjectFields, field: i32) -> Option<&mut bool> {
    match field {
        EE_SCREENS_SEOB_F_SELECT_ON_MAP => Some(&mut o.mIsSelectOnMap),
        EE_SCREENS_SEOB_F_DYNAMIC => Some(&mut o.mIsDynamic),
        EE_SCREENS_SEOB_F_PERCENT => Some(&mut o.mIsAttributePercent),
        _ => None,
    }
}

/// The object's number field `field` (`EE_SCREENS_SEOB_F_*`, a flag aside).
fn seob_field(o: &mut EeScenarioObjectFields, field: i32) -> &mut u32 {
    match field {
        EE_SCREENS_SEOB_F_OWNER => &mut o.mOwner,
        EE_SCREENS_SEOB_F_FAMILY => &mut o.mFamily,
        EE_SCREENS_SEOB_F_CLASS => &mut o.mClass,
        EE_SCREENS_SEOB_F_MIN => &mut o.mMinCount,
        EE_SCREENS_SEOB_F_MAX => &mut o.mMaxCount,
        EE_SCREENS_SEOB_F_AREA => &mut o.mArea,
        EE_SCREENS_SEOB_F_NEAR_MODE => &mut o.mNearMode,
        EE_SCREENS_SEOB_F_NEAR_OBJECT => &mut o.mNearObject,
        EE_SCREENS_SEOB_F_PARENT => &mut o.mParent,
        EE_SCREENS_SEOB_F_ATTRIBUTE => &mut o.mAttribute,
        EE_SCREENS_SEOB_F_ATTRIBUTE_MIN => &mut o.mAttributeMin,
        EE_SCREENS_SEOB_F_ATTRIBUTE_MAX => &mut o.mAttributeMax,
        EE_SCREENS_SEOB_F_VISIBLE_BY => &mut o.mVisibleByPlayer,
        EE_SCREENS_SEOB_F_STATE => &mut o.mState,
        EE_SCREENS_SEOB_F_SELECTED_BY => &mut o.mSelectedByPlayer,
        EE_SCREENS_SEOB_F_IN_AREA_CHECK => &mut o.mInAreaCheck,
        EE_SCREENS_SEOB_F_NEAR_CHECK => &mut o.mNearCheck,
        EE_SCREENS_SEOB_F_HAS_ATTRIBUTE_CHECK => &mut o.mHasAttributeCheck,
        EE_SCREENS_SEOB_F_VISIBLE_BY_CHECK => &mut o.mVisibleByCheck,
        EE_SCREENS_SEOB_F_HAS_STATE_CHECK => &mut o.mHasStateCheck,
        _ => &mut o.mSelectedByCheck,
    }
}

// -------------------------------------------------------------------------------------- the trigger screen's host

/// The trigger screen's host op composed (`ee_screenscpp_setr`), or `None` for the C++ host's.
pub fn setr(x: &mut Trgx, op: u32, _p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    let trigger_op = (EE_SCREENS_SETR_OP_EXISTS..=EE_SCREENS_SETR_OP_DELETE).contains(&op);
    let t = if trigger_op { find(x, EE_SCREENS_SEETX_TRIGGER, 0, 0, [i[0], 0, 0, 0]) } else { 0 };
    if trigger_op && t == 0 {
        return Some(0);
    }
    Some(match op {
        EE_SCREENS_SETR_OP_SM => {
            entry_list(x, EE_SCENARIO_LIST_TRIGGERS, i[0], i[1]);
            0
        }
        EE_SCREENS_SETR_OP_EXISTS => 1,
        EE_SCREENS_SETR_OP_GET => {
            // (past the counts: the effects')
            let v = if (EE_SCREENS_SETR_V_ON..=EE_SCREENS_SETR_V_CONDITIONS).contains(&i[1]) {
                i[1]
            } else {
                EE_SCREENS_SETR_V_EFFECTS
            };
            st(x, EE_SCREENS_SETRX_GET + v as u32, [t, 0, 0], [0; 4])
        }
        EE_SCREENS_SETR_OP_SET => {
            if (EE_SCREENS_SETR_V_ON..=EE_SCREENS_SETR_V_CINEMATIC).contains(&i[1]) {
                st(x, EE_SCREENS_SETRX_SET + i[1] as u32, [t, 0, 0], [i[2], 0, 0, 0]);
            }
            0
        }
        EE_SCREENS_SETR_OP_SET_CONDITION | EE_SCREENS_SETR_OP_SET_EFFECT => {
            let set = if op == EE_SCREENS_SETR_OP_SET_CONDITION {
                EE_SCREENS_SETRX_SET_CONDITION
            } else {
                EE_SCREENS_SETRX_SET_EFFECT
            };
            st(x, set, [t, 0, 0], [i[1], i[2], i[3], 0]);
            0
        }
        EE_SCREENS_SETR_OP_SHOW_TEXT => {
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_SHOW_TEXT, 0, 0, 0]);
            0
        }
        EE_SCREENS_SETR_OP_HIDE_TEXT => {
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_HIDE_TEXT, 0, 0, 0]);
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_HIDE_ALPHA_SORT, 0, 0, 0]);
            0
        }
        EE_SCREENS_SETR_OP_TEXTS_FROM_SCREEN => {
            let name = text(x, EE_SCREENS_TRGX_R_TRIGGER_NAME, 0, 0, [0; 3]);
            put(x, EE_SCREENS_SETRX_SET_NAME, t, c_str(&name), [0; 3]);
            let all = text(x, EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION, 0, 0, [0; 3]);
            put(x, EE_SCREENS_SETRX_SET_TEXT, t, c_str(&all), [0; 3]);
            0
        }
        EE_SCREENS_SETR_OP_TEXTS_TO_SCREEN => {
            let name = text(x, EE_SCREENS_SETRX_NAME, t, 0, [0; 3]);
            put(x, EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT, 0, &name, [0; 3]);
            let all = text(x, EE_SCREENS_SETRX_TEXT, t, 0, [0; 3]);
            put(x, EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT, 0, &all, [1, 0, 0]);
            0
        }
        EE_SCREENS_SETR_OP_ENTRY => {
            let (get, first, value, operator) = if i[1] == 0 {
                (
                    EE_SCREENS_SETRX_CONDITION,
                    EE_SCREENS_SETRX_CONDITION_NOT,
                    EE_SCREENS_SETRX_CONDITION_VALUE,
                    EE_SCREENS_SETRX_CONDITION_OPERATOR,
                )
            } else {
                (
                    EE_SCREENS_SETRX_EFFECT,
                    EE_SCREENS_SETRX_EFFECT_DELAY,
                    EE_SCREENS_SETRX_EFFECT_INDEX,
                    EE_SCREENS_SETRX_EFFECT_OPERATOR,
                )
            };
            let w = find(x, get, t, 0, [i[2], 0, 0, 0]);
            if w == 0 {
                return Some(0);
            }
            match i[3] {
                EE_SCREENS_SETR_W_FIRST => st(x, first, [w, 0, 0], [0; 4]),
                EE_SCREENS_SETR_W_VALUE => st(x, value, [w, 0, 0], [0; 4]),
                EE_SCREENS_SETR_W_OPERATOR => st(x, operator, [w, 0, 0], [0; 4]),
                _ => 1,
            }
        }
        EE_SCREENS_SETR_OP_SET_OPERATOR => {
            let set =
                if i[1] == 0 { EE_SCREENS_SETRX_SET_CONDITION_OPERATOR } else { EE_SCREENS_SETRX_SET_EFFECT_OPERATOR };
            st(x, set, [t, 0, 0], [i[2], i[3], 0, 0]);
            0
        }
        EE_SCREENS_SETR_OP_DELETE => {
            let del = if i[1] == 0 { EE_SCREENS_SETRX_DELETE_CONDITION } else { EE_SCREENS_SETRX_DELETE_EFFECT };
            st(x, del, [t, 0, 0], [i[2], 0, 0, 0]);
            0
        }
        _ => return None,
    })
}

/// `EESETriggerJump`: the trigger screen's tab of the entry right-clicked in a combo box opened (which tab and entry:
/// `ee_screens_trigger_jump`). Set the target entry before showing its page.
pub fn trigger_jump(x: &mut Trgx, kind: u32, selection: u32) {
    let tab = find(x, EE_SCREENS_SETRX_TRIGGER_TAB, 0, 0, [0; 4]);
    let count = st(x, EE_SCREENS_SETRX_CONDITION_COUNT, [0; 3], [0; 4]) as u32;
    let mut object: u32 = 0;
    while object < count && st(x, EE_SCREENS_SETRX_CONDITION_IS_OBJECT, [0; 3], [object as i32, 0, 0, 0]) == 0 {
        object += 1;
    }
    // (`ee_screens_trigger_jump`'s decision)
    let Some((screen, entry)) =
        crate::screens::editor_trigger::trigger_jump(kind as u64, selection as u64, object as u64, count as u64)
    else {
        return;
    };
    let (screen, entry) = (screen as i32, entry as u32 as i32);
    st(x, EE_SCREENS_TRGX_R_SETS_SUB_SELECT, [tab, 0, 0], [screen as i32, entry, 0, 0]);
    st(x, EE_SCREENS_TRGX_R_SETS_CALL, [tab, 0, 0], [SETS_SHOW_TAB, TAB_TRIGGER + screen as i32, 0, 0]);
}

// ---------------------------------------------------------------------------------------- the trigger tab's host

/// The trigger tab's host op composed (`ee_screenscpp_sets`), or `None` for the C++ host's.
pub fn sets(x: &mut Trgx, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> Option<i32> {
    Some(match op {
        EE_SCREENS_SETS_OP_VIEW => {
            sets_view(x, p[0], i[0] != 0);
            0
        }
        _ => return None,
    })
}

/// `SetsView`: Leave's and Enter's views (the game view, the camera flags, the mini map, the
/// redraw).
fn sets_view(x: &mut Trgx, editor: usize, enter: bool) {
    let width = crate::screens::editor_form::editor_width();
    if !enter {
        stf(x, EE_SCREENS_SETSX_SET_GAME_VIEW, [editor, 0, 0], [0; 4], [0.0, 0.0, width, 606.0]);
    } else {
        let view = [0.0, 0.0, width, 447.0];
        stf(x, EE_SCREENS_SETSX_GAME_VIEW_RECT, [0; 3], [0; 4], view);
        stf(x, EE_SCREENS_SETSX_SET_GAME_VIEW, [editor, 0, 0], [0; 4], view);
    }
    st(x, EE_SCREENS_SETSX_CLEAR_529066, [0; 3], [0; 4]);
    st(x, EE_SCREENS_SETSX_CLEAR_FOLLOWING, [0; 3], [0; 4]);
    st(x, EE_SCREENS_SETSX_CLEAR_529068, [0; 3], [0; 4]);
    if st(x, EE_SCREENS_SETSX_MINIMAP, [0; 3], [0; 4]) != 0 {
        st(x, EE_SCREENS_SETSX_MINIMAP_REFRESH, [0; 3], [0; 4]);
    }
    st(x, EE_SCREENS_SETSX_REDRAW_ALL, [0; 3], [0; 4]);
}

// ------------------------------------------------------------------------------------------ the area screen's host

/// The area screen's host op composed (`ee_screenscpp_sear`), or `None` for the C++ host's.
pub fn sear(x: &mut Trgx, op: u32, i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    Some(match op {
        EE_SCREENS_SEAR_OP_LIST => {
            entry_list(x, EE_SCENARIO_LIST_AREAS, i[0], i[1]);
            0
        }
        EE_SCREENS_SEAR_OP_ACTIVATE => {
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_HIDE_TEXT, 0, 0, 0]);
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_SHOW_ALPHA_SORT, 0, 0, 0]);
            0
        }
        EE_SCREENS_SEAR_OP_LOAD => {
            let area = find(x, EE_SCREENS_SEARX_AREA, 0, 0, [i[0], 0, 0, 0]);
            if area == 0 {
                return Some(0);
            }
            st(x, EE_SCREENS_SEETX_TRIGGER_CALL, [0; 3], [SETS_SHOW_TEXT, 0, 0, 0]);
            let name = text(x, EE_SCREENS_SEARX_NAME, area, 0, [0; 3]);
            put(x, EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT, 0, &name, [0; 3]);
            let t = text(x, EE_SCREENS_SEARX_TEXT, area, 0, [0; 3]);
            put(x, EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT, 0, &t, [1, 0, 0]);
            for (n, v) in f.iter_mut().enumerate() {
                let mut g = [0.0f32; 4];
                x(EE_SCREENS_SEARX_RECT + n as u32, [area, 0, 0], &mut [0; 4], &mut g);
                *v = g[0];
            }
            i[1] = st(x, EE_SCREENS_SEARX_ANCHOR_X, [area, 0, 0], [0; 4]);
            i[2] = st(x, EE_SCREENS_SEARX_ANCHOR_Y, [area, 0, 0], [0; 4]);
            i[3] = st(x, EE_SCREENS_SEARX_HAS, [area, 0, 0], [0; 4]);
            i[0] = st(x, EE_SCREENS_SEARX_SELECT_MODE, [area, 0, 0], [0; 4]);
            1
        }
        EE_SCREENS_SEAR_OP_STORE => {
            // the original reads a missing area: nothing here (also for the two below)
            let area = find(x, EE_SCREENS_SEARX_AREA, 0, 0, [i[0], 0, 0, 0]);
            if area == 0 {
                return Some(0);
            }
            let name = text(x, EE_SCREENS_TRGX_R_TRIGGER_NAME, 0, 0, [0; 3]);
            put(x, EE_SCREENS_SEARX_SET_NAME, area, c_str(&name), [0; 3]);
            let all = text(x, EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION, 0, 0, [0; 3]);
            put(x, EE_SCREENS_SEARX_SET_TEXT, area, c_str(&all), [0; 3]);
            st(x, EE_SCREENS_SEARX_SET_SELECT_MODE, [area, 0, 0], [i[1], 0, 0, 0]);
            0
        }
        EE_SCREENS_SEAR_OP_SET_RECT | EE_SCREENS_SEAR_OP_SET_ANCHOR => {
            let area = find(x, EE_SCREENS_SEARX_AREA, 0, 0, [i[0], 0, 0, 0]);
            if area != 0 {
                if op == EE_SCREENS_SEAR_OP_SET_RECT {
                    stf(x, EE_SCREENS_SEARX_SET_RECT, [area, 0, 0], [0; 4], *f);
                } else {
                    st(x, EE_SCREENS_SEARX_SET_ANCHOR, [area, 0, 0], [i[1], i[2], 0, 0]);
                }
            }
            0
        }
        EE_SCREENS_SEAR_OP_PICK => {
            st(x, EE_SCREENS_SEARX_XY_RESET, [0; 3], [0; 4]);
            stf(x, EE_SCREENS_SEARX_POINT, [0; 3], [i[0], 0, 0, 0], *f);
            let picked = st(x, EE_SCREENS_SEARX_PICK, [0; 3], [0; 4]);
            i[1] = st(x, EE_SCREENS_SEARX_X, [0; 3], [0; 4]);
            i[2] = st(x, EE_SCREENS_SEARX_Y, [0; 3], [0; 4]);
            picked
        }
        EE_SCREENS_SEAR_OP_GROUND => {
            st(x, EE_SCREENS_SEARX_XY_RESET, [0; 3], [0; 4]);
            st(x, EE_SCREENS_SEARX_LOCATION_RESET, [0; 3], [0; 4]);
            stf(x, EE_SCREENS_SEARX_POINT, [0; 3], [i[0], 0, 0, 0], *f);
            let tile = find(x, EE_SCREENS_SEARX_TILE_AT, 0, 0, [0; 4]);
            st(x, EE_SCREENS_SEARX_SCREEN_LINE, [0; 3], [0; 4]);
            st(x, EE_SCREENS_SEARX_SOLVE, [tile, 0, 0], [0; 4]);
            st(x, EE_SCREENS_SEARX_GROUND_X, [0; 3], [0; 4]);
            st(x, EE_SCREENS_SEARX_GROUND_Y, [0; 3], [0; 4]);
            i[1] = st(x, EE_SCREENS_SEARX_X, [0; 3], [0; 4]);
            i[2] = st(x, EE_SCREENS_SEARX_Y, [0; 3], [0; 4]);
            0
        }
        EE_SCREENS_SEAR_OP_LBUTTON => {
            let down = st(x, EE_SCREENS_SEARX_LBUTTON_DOWN, [0; 3], [0; 4]) != 0;
            let pressed = st(x, EE_SCREENS_SEARX_LBUTTON_PRESSED, [0; 3], [0; 4]) != 0;
            let unpressed = st(x, EE_SCREENS_SEARX_LBUTTON_UNPRESSED, [0; 3], [0; 4]) != 0;
            down as i32 | (pressed as i32) << 1 | (unpressed as i32) << 2
        }
        EE_SCREENS_SEAR_OP_PAINT_BEGIN => {
            st(x, EE_SCREENS_SEARX_BOUNDS_VIEW, [0; 3], [0; 4]);
            // the edge scroll's edges: the view less one
            let view = [
                fl(x, EE_SCREENS_SEARX_VIEW_LEFT),
                fl(x, EE_SCREENS_SEARX_VIEW_TOP),
                fl(x, EE_SCREENS_SEARX_VIEW_RIGHT) - 1.0,
                fl(x, EE_SCREENS_SEARX_VIEW_BOTTOM) - 1.0,
            ];
            stf(x, EE_SCREENS_SEARX_SET_EDGES, [0; 3], [0; 4], view);
            0
        }
        EE_SCREENS_SEAR_OP_PAINT_END => {
            st(x, EE_SCREENS_SEARX_BOUNDS_WINDOW, [0; 3], [0; 4]);
            // the edges of the window less one
            let right = fl(x, EE_SCREENS_SEARX_WINDOW_WIDTH) - 1.0;
            let bottom = fl(x, EE_SCREENS_SEARX_WINDOW_HEIGHT) - 1.0;
            stf(x, EE_SCREENS_SEARX_SET_EDGES, [0; 3], [0; 4], [0.0, 0.0, right, bottom]);
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "editor_trigx_tests.rs"]
mod tests;
