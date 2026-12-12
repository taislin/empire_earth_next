//! The editor form's host whole in Rust (`ee_screenscpp_sefm`, Scenario Editor/EEUIFScenarioEditor.cpp; the scenario
//! editor lane's round 4): every `EE_SCREENS_SEFM_OP_*` op and the form's `Close` composed of single C++ statements
//! (`EE_SCREENS_SEFMX_*`, `ee_screenscpp_sefmx`, `EEUIFScenarioEditor::Statement`) in the C++'s order, and the tab
//! groups', the unit tab's and the player tab's calls made on their Rust objects directly. [`compose`] answers every
//! op (0 for one the C++ host did not know).
//!
//! The statements: `p0` the object a statement works on (a control, a texture, a file ...), `p1` the form, `p2` a
//! second object; `i` and `f` as each says. A making statement answers its object's handle in i0 (low 32 bits) and
//! i1 (high).

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

#[cfg(not(test))]
use core::ffi::c_void;

use crate::screens::editor_calls as calls;
use crate::screens::editor_form::*;

// ---- the statements
/// `new EEAScroll`, `new TMPoll(500, 0, false)`, p0's `Start()`.
pub const EE_SCREENS_SEFMX_NEW_SCROLL: u32 = 2;
pub const EE_SCREENS_SEFMX_NEW_POLL: u32 = 3;
pub const EE_SCREENS_SEFMX_POLL_START: u32 = 4;
/// `EECreateScreenEvent(i0)`; `new EESEERust(i0, p2)`; the event p0's `Dereference()`.
pub const EE_SCREENS_SEFMX_SCREEN_EVENT: u32 = 41;
pub const EE_SCREENS_SEFMX_SEE_EVENT: u32 = 42;
pub const EE_SCREENS_SEFMX_EVENT_RELEASE: u32 = 43;
/// Fetch the localized resource string for the following action.
pub const EE_SCREENS_SEFMX_STRING: u32 = 56;
/// `gSeplScreenFont = gU531930`, `= gU531938`; `new EESEUnit(form)`; the tab group (`editor_groups_ffi::create(i0, form,
/// its edge scroll, the unit tab's parts p0, the index p2)`).
pub const EE_SCREENS_SEFMX_FONT_SMALL: u32 = 58;
pub const EE_SCREENS_SEFMX_FONT_LARGE: u32 = 59;
pub const EE_SCREENS_SEFMX_NEW_UNIT_PARTS: u32 = 60;
pub const EE_SCREENS_SEFMX_NEW_TAB_GROUP: u32 = 61;
/// `new EESEAQuickSaveLoad(gScenarioExtension)`.
pub const EE_SCREENS_SEFMX_NEW_QUICK_ACTION: u32 = 68;
/// The form's `SetMouseWheelMoveEvent(p0)`, `SetMouseMiddleButtonPressedEvent(p0)`, `...UnpressedEvent(p0)`.
#[cfg(test)]
pub const EE_SCREENS_SEFMX_FORM_WHEEL_EVENT: u32 = 72;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_FORM_MIDDLE_PRESSED: u32 = 73;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_FORM_MIDDLE_UNPRESSED: u32 = 74;
/// `new UIHotKey`; p0's `SetKey(key i0)`, `SetJustPressedEvent(p2)`, `SetPressedEvent(p2)`,
/// `SetJustUnpressedEvent(p2)`; the form's `AddHotKey(*p0, 0)`; `delete` p0.
#[cfg(test)]
pub const EE_SCREENS_SEFMX_NEW_HOT_KEY: u32 = 75;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_HOT_KEY_KEY: u32 = 76;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_HOT_KEY_JUST_PRESSED: u32 = 77;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_HOT_KEY_PRESSED: u32 = 78;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_HOT_KEY_JUST_UNPRESSED: u32 = 79;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_FORM_ADD_HOT_KEY: u32 = 80;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_HOT_KEY_DELETE: u32 = 81;
/// The form's `AddHotKey(key i0, i1, i2, kKeyNone, the four events at p0, group i3, false)`.
#[cfg(test)]
pub const EE_SCREENS_SEFMX_FORM_ADD_HOT_KEY_KEYS: u32 = 82;
/// `EECreateGrabScroll(1)`, `EEReleaseGrabScroll(1)`.
#[cfg(test)]
pub const EE_SCREENS_SEFMX_GRAB_SCROLL: u32 = 83;
#[cfg(test)]
pub const EE_SCREENS_SEFMX_RELEASE_GRAB_SCROLL: u32 = 84;
/// Release an action or the edge scroll.
pub const EE_SCREENS_SEFMX_DEREF_ACTION: u32 = 88;
pub const EE_SCREENS_SEFMX_DEREF_SCROLL: u32 = 89;
/// Release the tab group or poll.
pub const EE_SCREENS_SEFMX_DELETE_TAB_GROUP: u32 = 91;
pub const EE_SCREENS_SEFMX_DELETE_POLL: u32 = 92;
/// `gGraphics->PostClearRenderObjects()`, `PostPushRenderObject(gU56534C)`, `EEPostGraphicsAll()`.
pub const EE_SCREENS_SEFMX_CLEAR_RENDER: u32 = 95;
pub const EE_SCREENS_SEFMX_PUSH_BASE_RENDER: u32 = 96;
pub const EE_SCREENS_SEFMX_POST_GRAPHICS_ALL: u32 = 97;
/// Request a frame redraw.
pub const EE_SCREENS_SEFMX_REDRAW_ALL: u32 = 98;
/// `EEUnitHandleResolve(i0, sSefxUnit)`, `sSefxUnit` (a handle); the unit p0's saved id.
pub const EE_SCREENS_SEFMX_RESOLVE: u32 = 101;
pub const EE_SCREENS_SEFMX_RESOLVED: u32 = 102;
pub const EE_SCREENS_SEFMX_UNIT_ID: u32 = 103;
/// The unit p0's `mIsEditorSelected = i0 != 0`, `Reference()`, `Dereference()`; its tile node != NULL, its complex
/// unit's `mCargoRoom > 0`, `GetNumCargoUnits() > 0`.
pub const EE_SCREENS_SEFMX_UNIT_EDITOR_SELECTED: u32 = 104;
pub const EE_SCREENS_SEFMX_UNIT_REFERENCE: u32 = 105;
pub const EE_SCREENS_SEFMX_UNIT_DEREFERENCE: u32 = 106;
pub const EE_SCREENS_SEFMX_UNIT_PLACED: u32 = 107;
pub const EE_SCREENS_SEFMX_UNIT_CARGO_ROOM: u32 = 108;
pub const EE_SCREENS_SEFMX_UNIT_CARGO_COUNT: u32 = 109;
/// `EESetGameViewRectangle(GERectangle(f0, f1, f2, f3))`.
pub const EE_SCREENS_SEFMX_GAME_VIEW: u32 = 110;
/// `new EESELoadThread(p2, 0)`; the load thread p0's `Post401()`, `Post404()`, `Post405()`.
pub const EE_SCREENS_SEFMX_NEW_LOAD_THREAD: u32 = 111;
pub const EE_SCREENS_SEFMX_POST_401: u32 = 112;
pub const EE_SCREENS_SEFMX_POST_404: u32 = 113;
pub const EE_SCREENS_SEFMX_POST_405: u32 = 114;
/// The load thread's `Post40B(p2)` and `Post40C(p2)` (once two-statement inline members): p2's `Reference()`, then
/// the thread p0's `mThread->Post(i0, p2, NULL, true)`.
pub const EE_SCREENS_SEFMX_REFERENCE: u32 = 5000;
pub const EE_SCREENS_SEFMX_THREAD_POST: u32 = 5001;
/// The editor events' statements made in C++ (editor_tabsx.rs `sex`: this plus the `EE_SCREENS_SEX_*` op, p0 the
/// object, p1 the form): `new EEACenterCamera`, its unit and location, the save and test actions, the exit question.
pub const EE_SCREENS_SEFMX_SEX: u32 = 6000;
/// The elevation tab's statements made in C++ (editor_tabsx.rs `seelx`: this plus the `EE_SCREENS_SEELX_*` op, p1 the
/// form): its paint control, its two sliders and the slider's label event, the mouse's x and y, the font's height.
pub const EE_SCREENS_SEFMX_SEELX: u32 = 6200;
/// `gUserInterface->OpenCivilizationBuilder(&the form p1's mC1A0, true)` (the editor event's
/// `EE_SCREENS_SE_OP_OPEN_CIV_BUILDER`).
pub const EE_SCREENS_SEFMX_OPEN_CIV_BUILDER: u32 = 6100;
/// `gWorld.RebuildActiveUnits()`; `gUIManager->mInScenarioEditor == true`.
pub const EE_SCREENS_SEFMX_REBUILD_ACTIVE_UNITS: u32 = 117;
pub const EE_SCREENS_SEFMX_IN_EDITOR: u32 = 118;
/// The camera's `SetMode(i0)`, `SetMode(gGamePreferences.mSettings.mZoomStyle)`, `SetOffsetTurn(sSefxTurn, i0 !=
/// 0)`, `SetChanged()`; `gWorld.RefreshUnits()`; `gSightUpdatesEnabled = false`; `sSefxTurn = GETransformation()`,
/// its `SetOrientationYPR(f0, f1, f2)`.
pub const EE_SCREENS_SEFMX_CAMERA_MODE: u32 = 119;
pub const EE_SCREENS_SEFMX_CAMERA_MODE_PREFERRED: u32 = 120;
pub const EE_SCREENS_SEFMX_CAMERA_OFFSET_TURN: u32 = 121;
pub const EE_SCREENS_SEFMX_CAMERA_CHANGED: u32 = 122;
pub const EE_SCREENS_SEFMX_REFRESH_UNITS: u32 = 123;
pub const EE_SCREENS_SEFMX_SIGHT_UPDATES_OFF: u32 = 124;
pub const EE_SCREENS_SEFMX_TURN_RESET: u32 = 125;
pub const EE_SCREENS_SEFMX_TURN_YPR: u32 = 126;
/// The camera's `SetViewTurn(sSefxTurn, false)`.
pub const EE_SCREENS_SEFMX_TURN_VIEW: u32 = 221;
/// `gGraphics->PostFadeIn(0)`, `gMusicManager->Pause()`, `gAmbientSoundManager.StopSounds()`, `.Pause()`.
pub const EE_SCREENS_SEFMX_FADE_IN: u32 = 130;
pub const EE_SCREENS_SEFMX_MUSIC_PAUSE: u32 = 131;
pub const EE_SCREENS_SEFMX_AMBIENT_STOP: u32 = 132;
pub const EE_SCREENS_SEFMX_AMBIENT_PAUSE: u32 = 133;
/// The edge scroll p0's `mEdges` the window less a pixel.
pub const EE_SCREENS_SEFMX_SCROLL_EDGES: u32 = 134;
/// `gFreeCamera = i0 != 0`, `gB529065 = i0 != 0`, `gB529066 = false`, `gCameraFollowing = false`, `gB529068 = false`.
pub const EE_SCREENS_SEFMX_FREE_CAMERA: u32 = 135;
pub const EE_SCREENS_SEFMX_B529065: u32 = 136;
pub const EE_SCREENS_SEFMX_B529066_OFF: u32 = 137;
pub const EE_SCREENS_SEFMX_FOLLOWING_OFF: u32 = 138;
pub const EE_SCREENS_SEFMX_B529068_OFF: u32 = 139;
/// The viewport's view rectangle's left, top, right, bottom into f0.
pub const EE_SCREENS_SEFMX_VIEW_LEFT: u32 = 140;
pub const EE_SCREENS_SEFMX_VIEW_TOP: u32 = 141;
pub const EE_SCREENS_SEFMX_VIEW_RIGHT: u32 = 142;
pub const EE_SCREENS_SEFMX_VIEW_BOTTOM: u32 = 143;
/// `gMiniMap != NULL`, its `RefreshView()`, `EEUIMiniMap::Update(gMiniMap)`, `gMiniMap->Redraw()`.
pub const EE_SCREENS_SEFMX_MINIMAP: u32 = 144;
pub const EE_SCREENS_SEFMX_MINIMAP_REFRESH_VIEW: u32 = 145;
pub const EE_SCREENS_SEFMX_MINIMAP_UPDATE: u32 = 146;
pub const EE_SCREENS_SEFMX_MINIMAP_REDRAW: u32 = 147;
/// Stop camera movement and open the editor layout.
pub const EE_SCREENS_SEFMX_CAMERA_MOVE_OFF: u32 = 148;
pub const EE_SCREENS_SEFMX_FORM_OPEN: u32 = 149;
/// `new EESEARust(kSEAExit)`; `gUserInterface->PostAction(p0)`.
pub const EE_SCREENS_SEFMX_NEW_EXIT_ACTION: u32 = 151;
pub const EE_SCREENS_SEFMX_POST_ACTION: u32 = 152;
/// Update the placement preview at the current mouse position.
pub const EE_SCREENS_SEFMX_PREVIEW_PLACEMENT: u32 = 153;
/// The edge scroll p0's `Update(gMouse->mPosition)`.
pub const EE_SCREENS_SEFMX_SCROLL_UPDATE: u32 = 155;
/// `gISKeyboard->GetEntity(key i0, sSefxKey)`, its `JustPressed()`, `GetValue() != 0`.
pub const EE_SCREENS_SEFMX_KEY_FETCH: u32 = 157;
pub const EE_SCREENS_SEFMX_KEY_JUST_PRESSED: u32 = 158;
pub const EE_SCREENS_SEFMX_KEY_DOWN: u32 = 159;
/// The terrain object's `StepGridMode(i0 != 0)`.
pub const EE_SCREENS_SEFMX_GRID: u32 = 160;
/// The form's mouse location's x, y into f0.
pub const EE_SCREENS_SEFMX_MOUSE_X: u32 = 161;
pub const EE_SCREENS_SEFMX_MOUSE_Y: u32 = 162;
/// `gMouse->SetBounds` the window.
pub const EE_SCREENS_SEFMX_MOUSE_BOUNDS_WINDOW: u32 = 163;
/// The scenario manager's lists (`list` an `EE_SCREENS_SEFM_LIST_*`, record i1): `mTriggers.size()` ...
/// `mAreas.size()` (`_SM_COUNT + list`); `GetTrigger(i1)` ... `GetScenarioObject(i1)` as their `EeScenario*Fields`
/// records (`_SM_RECORD + list`, handles; the first four lists); `GetCondition(i1) != NULL` ... `GetArea(i1) != NULL`
/// (`_SM_EXISTS + list`, the last four); the record's `mName` (a handle on the `UWideString`, `_SM_NAME + list`), the
/// trigger's `mText`.
pub const EE_SCREENS_SEFMX_SM_COUNT: u32 = 170;
pub const EE_SCREENS_SEFMX_SM_RECORD: u32 = 175;
pub const EE_SCREENS_SEFMX_SM_EXISTS: u32 = 180;
pub const EE_SCREENS_SEFMX_SM_NAME: u32 = 185;
pub const EE_SCREENS_SEFMX_SM_TRIGGER_TEXT: u32 = 190;
/// Effect i1's `mObjects.size()`, `mObjects[i2]`; trigger i1's `mConditions.size()`, `mEffects.size()`, its
/// condition i2's `mIsNot`, `mValue`, `mOperator`, its effect i2's `mDelay`, `mEffectIndex`, `mOperator`.
pub const EE_SCREENS_SEFMX_SM_EFFECT_OBJECTS: u32 = 191;
pub const EE_SCREENS_SEFMX_SM_EFFECT_OBJECT: u32 = 192;
pub const EE_SCREENS_SEFMX_SM_TRIGGER_CONDITIONS: u32 = 193;
pub const EE_SCREENS_SEFMX_SM_TRIGGER_EFFECTS: u32 = 194;
pub const EE_SCREENS_SEFMX_SM_CONDITION_NOT: u32 = 195;
pub const EE_SCREENS_SEFMX_SM_CONDITION_VALUE: u32 = 196;
pub const EE_SCREENS_SEFMX_SM_CONDITION_OPERATOR: u32 = 197;
pub const EE_SCREENS_SEFMX_SM_EFFECT_DELAY: u32 = 198;
pub const EE_SCREENS_SEFMX_SM_EFFECT_INDEX: u32 = 199;
pub const EE_SCREENS_SEFMX_SM_EFFECT_OPERATOR: u32 = 220;
pub const EE_SCREENS_SEFMX_FILE_NEW: u32 = 200;
pub const EE_SCREENS_SEFMX_FILE_VOLUME: u32 = 201;
pub const EE_SCREENS_SEFMX_FILE_DIRECTORY: u32 = 202;
pub const EE_SCREENS_SEFMX_FILE_TRIGGERS: u32 = 203;
pub const EE_SCREENS_SEFMX_FILE_CREATE: u32 = 204;
pub const EE_SCREENS_SEFMX_FILE_OPEN_WRITE: u32 = 205;
pub const EE_SCREENS_SEFMX_FILE_OPEN_READ: u32 = 206;
pub const EE_SCREENS_SEFMX_FILE_CLOSE: u32 = 207;
pub const EE_SCREENS_SEFMX_FILE_DELETE: u32 = 208;
pub const EE_SCREENS_SEFMX_SM_SAVE: u32 = 209;
pub const EE_SCREENS_SEFMX_SM_LOAD: u32 = 210;
/// `PlatFOpen(the startup directory's "ScenarioTriggers.txt", "w")` (a handle); `fwrite(p0, 1, i0, p2)`;
/// `fclose(p0)`.
pub const EE_SCREENS_SEFMX_TEXT_OPEN: u32 = 211;
pub const EE_SCREENS_SEFMX_TEXT_WRITE: u32 = 212;
pub const EE_SCREENS_SEFMX_TEXT_CLOSE: u32 = 213;
/// Set the initial editor bounds, civilization points and music.
pub const EE_SCREENS_SEFMX_SET_RECTANGLE: u32 = 2003;
pub const EE_SCREENS_SEFMX_CIVILIZATION_POINTS: u32 = 2004;
pub const EE_SCREENS_SEFMX_MUSIC_TEXT: u32 = 2005;

const SEFMX_ERROR_OK: i32 = 0;
/// `kEditorTabUnits`.
const SEFMX_TAB_UNITS: i32 = 3;
/// The editor camera's offset turn (yaw, pitch: the C++'s 0.7853981852531433f, -0.6108652353286743f).
const SEFMX_EDITOR_YAW: f32 = core::f32::consts::FRAC_PI_4;
const SEFMX_EDITOR_PITCH: f32 = -0.610_865_24;

/// One statement: `x(op, p, i, f)`; the answer, i and f as the C++ leaves them.
pub type Sefmx<'a> = dyn FnMut(u32, [usize; 3], &mut [i32; 4], &mut [f32; 4]) -> i32 + 'a;

/// A statement over copies of its numbers.
fn st(x: &mut Sefmx, op: u32, p: [usize; 3], a: [i32; 4], f: [f32; 4]) -> i32 {
    let (mut a, mut f) = (a, f);
    x(op, p, &mut a, &mut f)
}

/// A statement on p0 with the form p1 and no numbers.
fn on(x: &mut Sefmx, op: u32, c: usize, form: usize) -> i32 {
    st(x, op, [c, form, 0], [0; 4], [0.0; 4])
}

/// A statement's float answer (f0).
fn fl(x: &mut Sefmx, op: u32, form: usize) -> f32 {
    let mut f = [0.0; 4];
    x(op, [0, form, 0], &mut [0; 4], &mut f);
    f[0]
}

/// A making statement: the object's handle, from i0 (low 32 bits) and i1 (high).
fn mk(x: &mut Sefmx, op: u32, p: [usize; 3], a: [i32; 4], f: [f32; 4]) -> usize {
    let (mut a, mut f) = (a, f);
    x(op, p, &mut a, &mut f);
    (a[0] as u32 as usize) | ((a[1] as u32 as usize) << 32)
}

/// The out word `k` of the op's out array p0.
///
/// # Safety
/// `out` points at the op's out words.
unsafe fn put(out: usize, k: usize, v: usize) {
    unsafe { *(out as *mut usize).add(k) = v };
}

/// The view rectangle (left, top, right, bottom).
fn view(x: &mut Sefmx) -> [f32; 4] {
    [
        fl(x, EE_SCREENS_SEFMX_VIEW_LEFT, 0),
        fl(x, EE_SCREENS_SEFMX_VIEW_TOP, 0),
        fl(x, EE_SCREENS_SEFMX_VIEW_RIGHT, 0),
        fl(x, EE_SCREENS_SEFMX_VIEW_BOTTOM, 0),
    ]
}

/// The trigger-only save's file `ScenarioTriggers.scn` in the startup directory: made, named and opened for writing
/// (`write`, created first) or reading -> the file and its open's result.
pub(crate) fn triggers_file(x: &mut Sefmx, write: bool) -> (usize, i32) {
    let file = mk(x, EE_SCREENS_SEFMX_FILE_NEW, [0; 3], [0; 4], [0.0; 4]);
    on(x, EE_SCREENS_SEFMX_FILE_VOLUME, file, 0);
    on(x, EE_SCREENS_SEFMX_FILE_DIRECTORY, file, 0);
    on(x, EE_SCREENS_SEFMX_FILE_TRIGGERS, file, 0);
    let open = if write {
        on(x, EE_SCREENS_SEFMX_FILE_CREATE, file, 0);
        EE_SCREENS_SEFMX_FILE_OPEN_WRITE
    } else {
        EE_SCREENS_SEFMX_FILE_OPEN_READ
    };
    (file, on(x, open, file, 0))
}

/// The file's close and its end (the C++ local's destructor).
pub(crate) fn file_done(x: &mut Sefmx, file: usize) {
    on(x, EE_SCREENS_SEFMX_FILE_CLOSE, file, 0);
    on(x, EE_SCREENS_SEFMX_FILE_DELETE, file, 0);
}

/// `EESMLoadTriggers`: the trigger-only save loaded back into the scenario manager (`ScenarioTriggers.scn`).
pub(crate) fn load_triggers(x: &mut Sefmx) {
    let (file, r) = triggers_file(x, false);
    if r == SEFMX_ERROR_OK {
        on(x, EE_SCREENS_SEFMX_SM_LOAD, file, 0);
    }
    file_done(x, file);
}

/// `EEUIFScenarioEditor::Close`: the game camera mode, the full background unloaded, the game's render list, the
/// window's mouse bounds.
pub fn close(x: &mut Sefmx) {
    st(x, EE_SCREENS_SEFMX_FREE_CAMERA, [0; 3], [0; 4], [0.0; 4]);
    on(x, EE_SCREENS_SEFMX_CAMERA_MODE_PREFERRED, 0, 0);
    on(x, EE_SCREENS_SEFMX_CAMERA_CHANGED, 0, 0);
    on(x, EE_SCREENS_SEFMX_CLEAR_RENDER, 0, 0);
    on(x, EE_SCREENS_SEFMX_PUSH_BASE_RENDER, 0, 0);
    on(x, EE_SCREENS_SEFMX_MOUSE_BOUNDS_WINDOW, 0, 0);
    st(x, EE_SCREENS_SEFMX_B529065, [0; 3], [0; 4], [0.0; 4]);
}

/// The op composed (`p0` the out words or the op's object, `p1` the form, `p2` the op's second pointer).
///
/// # Safety
/// `p`, `i` and `f` are the op's arguments (the live form, controls and records it names; `p0` the out words of a
/// making op).
pub unsafe fn compose(x: &mut Sefmx, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let (out, form, p2) = (p[0], p[1], p[2]);
    let ii = *i;
    let ff = *f;
    let none = [0.0f32; 4];
    match op {
        EE_SCREENS_SEFM_OP_BASICS => unsafe {
            put(out, 0, mk(x, EE_SCREENS_SEFMX_NEW_SCROLL, [0; 3], [0; 4], none));
            let poll = mk(x, EE_SCREENS_SEFMX_NEW_POLL, [0; 3], [0; 4], none);
            on(x, EE_SCREENS_SEFMX_POLL_START, poll, form);
            put(out, 1, poll);
            0
        },
        EE_SCREENS_SEFM_OP_TAB_GROUP => unsafe {
            let font = if ii[0] < SEFMX_TAB_UNITS { EE_SCREENS_SEFMX_FONT_SMALL } else { EE_SCREENS_SEFMX_FONT_LARGE };
            on(x, font, 0, 0);
            let parts = if ii[0] == SEFMX_TAB_UNITS {
                mk(x, EE_SCREENS_SEFMX_NEW_UNIT_PARTS, [0, form, 0], [0; 4], none)
            } else {
                0
            };
            put(out, 0, mk(x, EE_SCREENS_SEFMX_NEW_TAB_GROUP, [parts, form, p2], [ii[0], 0, 0, 0], none));
            0
        },
        EE_SCREENS_SEFM_OP_QUICK_ACTION => unsafe {
            put(out, 0, mk(x, EE_SCREENS_SEFMX_NEW_QUICK_ACTION, [0; 3], [0; 4], none));
            0
        },
        EE_SCREENS_SEFM_OP_SCREEN_EVENT => unsafe {
            put(out, 0, mk(x, EE_SCREENS_SEFMX_SCREEN_EVENT, [0; 3], [ii[0], 0, 0, 0], none));
            0
        },
        EE_SCREENS_SEFM_OP_SEE_EVENT => unsafe {
            put(out, 0, mk(x, EE_SCREENS_SEFMX_SEE_EVENT, [0, 0, p2], [ii[0], 0, 0, 0], none));
            0
        },
        #[cfg(test)]
        EE_SCREENS_SEFM_OP_MOUSE_EVENT => {
            if ii[0] == 0 {
                on(x, EE_SCREENS_SEFMX_FORM_WHEEL_EVENT, out, form);
            } else {
                on(x, EE_SCREENS_SEFMX_FORM_MIDDLE_PRESSED, out, form);
                on(x, EE_SCREENS_SEFMX_FORM_MIDDLE_UNPRESSED, out, form);
            }
            0
        }
        #[cfg(test)]
        EE_SCREENS_SEFM_OP_HOT_KEY => unsafe {
            let e = out as *const usize;
            let k = mk(x, EE_SCREENS_SEFMX_NEW_HOT_KEY, [0; 3], [0; 4], none);
            st(x, EE_SCREENS_SEFMX_HOT_KEY_KEY, [k, form, 0], [ii[0], 0, 0, 0], none);
            on(x, EE_SCREENS_SEFMX_HOT_KEY_JUST_PRESSED, k, *e);
            st(x, EE_SCREENS_SEFMX_HOT_KEY_PRESSED, [k, 0, *e.add(1)], [0; 4], none);
            st(x, EE_SCREENS_SEFMX_HOT_KEY_JUST_UNPRESSED, [k, 0, *e.add(2)], [0; 4], none);
            on(x, EE_SCREENS_SEFMX_FORM_ADD_HOT_KEY, k, form);
            on(x, EE_SCREENS_SEFMX_HOT_KEY_DELETE, k, form);
            0
        },
        #[cfg(test)]
        EE_SCREENS_SEFM_OP_ADD_HOT_KEY => {
            let mut events = [0usize; 4];
            events[(ii[3] & 3) as usize] = out;
            st(
                x,
                EE_SCREENS_SEFMX_FORM_ADD_HOT_KEY_KEYS,
                [events.as_ptr() as usize, form, 0],
                [ii[0], ii[1], ii[2], ii[3] >> 4],
                none,
            )
        }
        #[cfg(test)]
        EE_SCREENS_SEFM_OP_GRAB_SCROLL => unsafe {
            put(out, 0, mk(x, EE_SCREENS_SEFMX_GRAB_SCROLL, [0; 3], [0; 4], none));
            0
        },
        #[cfg(test)]
        EE_SCREENS_SEFM_OP_RELEASE_GRAB_SCROLL => on(x, EE_SCREENS_SEFMX_RELEASE_GRAB_SCROLL, 0, 0),
        EE_SCREENS_SEFM_OP_DEREFERENCE => {
            const KINDS: [u32; 3] =
                [EE_SCREENS_SEFMX_EVENT_RELEASE, EE_SCREENS_SEFMX_DEREF_ACTION, EE_SCREENS_SEFMX_DEREF_SCROLL];
            if let Some(&k) = KINDS.get(ii[0] as usize) {
                on(x, k, out, form);
            }
            0
        }
        EE_SCREENS_SEFM_OP_DELETE => {
            match ii[0] {
                1 => {
                    on(x, EE_SCREENS_SEFMX_DELETE_TAB_GROUP, out, form);
                }
                2 => {
                    on(x, EE_SCREENS_SEFMX_DELETE_POLL, out, form);
                }
                _ => {}
            }
            0
        }
        EE_SCREENS_SEFM_OP_GROUP_CALL => {
            calls::segr_call(out, ii[0], ff[0], ff[1]);
            0
        }
        EE_SCREENS_SEFM_OP_RENDER_LIST => {
            if ii[0] != 0 {
                on(x, EE_SCREENS_SEFMX_CLEAR_RENDER, 0, 0);
                on(x, EE_SCREENS_SEFMX_PUSH_BASE_RENDER, 0, 0);
            } else {
                on(x, EE_SCREENS_SEFMX_POST_GRAPHICS_ALL, 0, 0);
            }
            0
        }
        EE_SCREENS_SEFM_OP_REDRAW_ALL => {
            on(x, EE_SCREENS_SEFMX_REDRAW_ALL, 0, 0);
            0
        }
        EE_SCREENS_SEFM_OP_RESOLVE => unsafe {
            st(x, EE_SCREENS_SEFMX_RESOLVE, [0; 3], [ii[0], 0, 0, 0], none);
            put(out, 0, mk(x, EE_SCREENS_SEFMX_RESOLVED, [0; 3], [0; 4], none));
            0
        },
        EE_SCREENS_SEFM_OP_UNIT_ID => on(x, EE_SCREENS_SEFMX_UNIT_ID, out, form),
        EE_SCREENS_SEFM_OP_UNIT_SELECT => {
            if out != 0 {
                st(x, EE_SCREENS_SEFMX_UNIT_EDITOR_SELECTED, [out, form, 0], [ii[0], 0, 0, 0], none);
                if ii[1] > 0 {
                    on(x, EE_SCREENS_SEFMX_UNIT_REFERENCE, out, form);
                } else if ii[1] < 0 {
                    on(x, EE_SCREENS_SEFMX_UNIT_DEREFERENCE, out, form);
                }
            }
            0
        }
        EE_SCREENS_SEFM_OP_UNIT_CARGO => {
            (on(x, EE_SCREENS_SEFMX_UNIT_PLACED, out, form) != 0
                && (on(x, EE_SCREENS_SEFMX_UNIT_CARGO_ROOM, out, form) != 0
                    || on(x, EE_SCREENS_SEFMX_UNIT_CARGO_COUNT, out, form) != 0)) as i32
        }
        EE_SCREENS_SEFM_OP_SHOW_CARGO | EE_SCREENS_SEFM_OP_SHOW_STATUS => {
            let what = if op == EE_SCREENS_SEFM_OP_SHOW_CARGO {
                calls::EE_SCREENS_SEUN_SHOW_CARGO
            } else {
                calls::EE_SCREENS_SEUN_SHOW_UNIT
            };
            calls::seun_call(calls::segr_tab(out), what, (ii[0] != 0) as i32, form);
            0
        }
        EE_SCREENS_SEFM_OP_GAME_VIEW => st(x, EE_SCREENS_SEFMX_GAME_VIEW, [0; 3], [0; 4], ff),
        EE_SCREENS_SEFM_OP_LOAD_THREAD => unsafe {
            let thread = form;
            match ii[0] {
                0 => put(out, 0, mk(x, EE_SCREENS_SEFMX_NEW_LOAD_THREAD, [0, 0, p2], [0; 4], none)),
                EE_SCREENS_SEFM_POST_401 => {
                    on(x, EE_SCREENS_SEFMX_POST_401, thread, 0);
                }
                EE_SCREENS_SEFM_POST_404 => {
                    on(x, EE_SCREENS_SEFMX_POST_404, thread, 0);
                }
                EE_SCREENS_SEFM_POST_405 => {
                    on(x, EE_SCREENS_SEFMX_POST_405, thread, 0);
                }
                EE_SCREENS_SEFM_POST_40B | EE_SCREENS_SEFM_POST_40C => {
                    // a UI event to post (0x40b) or a loaded object to show (0x40c), kept referenced
                    let message = if ii[0] == EE_SCREENS_SEFM_POST_40B { 0x40b } else { 0x40c };
                    st(x, EE_SCREENS_SEFMX_REFERENCE, [0, 0, p2], [0; 4], none);
                    st(x, EE_SCREENS_SEFMX_THREAD_POST, [thread, 0, p2], [message, 0, 0, 0], none);
                }
                _ => {}
            }
            0
        },
        EE_SCREENS_SEFM_OP_TEST_PREPARE => {
            on(x, EE_SCREENS_SEFMX_REBUILD_ACTIVE_UNITS, 0, 0);
            on(x, EE_SCREENS_SEFMX_IN_EDITOR, 0, 0)
        }
        EE_SCREENS_SEFM_OP_OPEN_CAMERA => {
            on(x, EE_SCREENS_SEFMX_TURN_RESET, 0, 0);
            st(x, EE_SCREENS_SEFMX_CAMERA_MODE, [0; 3], [2, 0, 0, 0], none);
            on(x, EE_SCREENS_SEFMX_REFRESH_UNITS, 0, 0);
            on(x, EE_SCREENS_SEFMX_SIGHT_UPDATES_OFF, 0, 0);
            st(x, EE_SCREENS_SEFMX_TURN_YPR, [0; 3], [0; 4], [SEFMX_EDITOR_YAW, SEFMX_EDITOR_PITCH, 0.0, 0.0]);
            on(x, EE_SCREENS_SEFMX_CAMERA_OFFSET_TURN, 0, 0);
            on(x, EE_SCREENS_SEFMX_CAMERA_CHANGED, 0, 0);
            0
        }
        EE_SCREENS_SEFM_OP_OPEN_WORLD => {
            on(x, EE_SCREENS_SEFMX_FADE_IN, 0, 0);
            calls::with_players(out, |tab, h| tab.refresh(h));
            on(x, EE_SCREENS_SEFMX_MUSIC_PAUSE, 0, 0);
            on(x, EE_SCREENS_SEFMX_AMBIENT_STOP, 0, 0);
            on(x, EE_SCREENS_SEFMX_AMBIENT_PAUSE, 0, 0);
            on(x, EE_SCREENS_SEFMX_SCROLL_EDGES, form, 0);
            st(x, EE_SCREENS_SEFMX_FREE_CAMERA, [0; 3], [1, 0, 0, 0], none);
            st(x, EE_SCREENS_SEFMX_B529065, [0; 3], [1, 0, 0, 0], none);
            *f = view(x);
            st(x, EE_SCREENS_SEFMX_GAME_VIEW, [0; 3], [0; 4], [0.0, 0.0, editor_width(), 606.0]);
            on(x, EE_SCREENS_SEFMX_B529066_OFF, 0, 0);
            on(x, EE_SCREENS_SEFMX_FOLLOWING_OFF, 0, 0);
            on(x, EE_SCREENS_SEFMX_B529068_OFF, 0, 0);
            if on(x, EE_SCREENS_SEFMX_MINIMAP, 0, 0) != 0 {
                on(x, EE_SCREENS_SEFMX_MINIMAP_REFRESH_VIEW, 0, 0);
            }
            on(x, EE_SCREENS_SEFMX_MINIMAP_UPDATE, 0, 0);
            0
        }
        EE_SCREENS_SEFM_OP_OPEN_FORM => {
            on(x, EE_SCREENS_SEFMX_CAMERA_MOVE_OFF, 0, 0);
            on(x, EE_SCREENS_SEFMX_MINIMAP_REDRAW, 0, 0);
            on(x, EE_SCREENS_SEFMX_FORM_OPEN, 0, form);
            0
        }
        EE_SCREENS_SEFM_OP_POST_EXIT => {
            let a = mk(x, EE_SCREENS_SEFMX_NEW_EXIT_ACTION, [0; 3], [0; 4], none);
            on(x, EE_SCREENS_SEFMX_POST_ACTION, a, 0);
            on(x, EE_SCREENS_SEFMX_DEREF_ACTION, a, 0);
            0
        }
        EE_SCREENS_SEFM_OP_PREVIEW_PLACEMENT => on(x, EE_SCREENS_SEFMX_PREVIEW_PLACEMENT, 0, 0),
        EE_SCREENS_SEFM_OP_EDGE_SCROLL => on(x, EE_SCREENS_SEFMX_SCROLL_UPDATE, out, form),
        EE_SCREENS_SEFM_OP_KEY => {
            st(x, EE_SCREENS_SEFMX_KEY_FETCH, [0; 3], [ii[0], 0, 0, 0], none);
            let pressed = on(x, EE_SCREENS_SEFMX_KEY_JUST_PRESSED, 0, 0) != 0;
            let down = on(x, EE_SCREENS_SEFMX_KEY_DOWN, 0, 0) != 0;
            (pressed as i32) | ((down as i32) << 1)
        }
        EE_SCREENS_SEFM_OP_GRID => st(x, EE_SCREENS_SEFMX_GRID, [0; 3], [ii[0], 0, 0, 0], none),
        EE_SCREENS_SEFM_OP_MOUSE => {
            f[0] = fl(x, EE_SCREENS_SEFMX_MOUSE_X, form);
            f[1] = fl(x, EE_SCREENS_SEFMX_MOUSE_Y, form);
            0
        }
        EE_SCREENS_SEFM_OP_SM_COUNT => on(x, EE_SCREENS_SEFMX_SM_COUNT + list(ii[0]), 0, 0),
        EE_SCREENS_SEFM_OP_SM_RECORD => unsafe {
            let l = list(ii[0]);
            let r = if l == EE_SCREENS_SEFM_LIST_AREAS as u32 || !exists(x, l, ii[1]) {
                0
            } else {
                mk(x, EE_SCREENS_SEFMX_SM_RECORD + l, [0; 3], [0, ii[1], 0, 0], none)
            };
            put(out, 0, r);
            0
        },
        EE_SCREENS_SEFM_OP_SM_TEXT => unsafe {
            let l = list(ii[0]);
            if !exists(x, l, ii[1]) {
                return -1;
            }
            let which =
                if l == 0 && ii[2] != 0 { EE_SCREENS_SEFMX_SM_TRIGGER_TEXT } else { EE_SCREENS_SEFMX_SM_NAME + l };
            let raw = mk(x, which, [0; 3], [0, ii[1], 0, 0], none) as u64;
            let bytes = ee_sim::ids::ScenarioElementId::from_raw(raw)
                .map(|id| {
                    if which == EE_SCREENS_SEFMX_SM_TRIGGER_TEXT {
                        ee_sim::scenario::store::with_trigger(id, |t| t.mText.bytes_vec()).unwrap_or_default()
                    } else {
                        ee_sim::scenario::store::element_name_bytes(id)
                    }
                })
                .unwrap_or_default();
            let n = bytes.len() as i32;
            let k = n.min(ii[3]);
            if k > 0 {
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, k as usize);
            }
            n
        },
        EE_SCREENS_SEFM_OP_SM_VEC_LEN => {
            let k = [0, ii[1], 0, 0];
            if ii[0] == EE_SCREENS_SEFM_VEC_OBJECTS {
                let l = EE_SCREENS_SEFM_LIST_EFFECTS as u32;
                return if !exists(x, l, ii[1]) {
                    0
                } else {
                    st(x, EE_SCREENS_SEFMX_SM_EFFECT_OBJECTS, [0; 3], k, none)
                };
            }
            if !exists(x, EE_SCREENS_SEFM_LIST_TRIGGERS as u32, ii[1]) {
                return 0;
            }
            let s = if ii[0] == EE_SCREENS_SEFM_VEC_CONDITIONS {
                EE_SCREENS_SEFMX_SM_TRIGGER_CONDITIONS
            } else {
                EE_SCREENS_SEFMX_SM_TRIGGER_EFFECTS
            };
            st(x, s, [0; 3], k, none)
        }
        EE_SCREENS_SEFM_OP_SM_VEC_AT => {
            let kn = [0, ii[1], ii[2], 0];
            if ii[0] == EE_SCREENS_SEFM_VEC_OBJECTS {
                i[0] = st(x, EE_SCREENS_SEFMX_SM_EFFECT_OBJECT, [0; 3], kn, none);
            } else {
                let ks = if ii[0] == EE_SCREENS_SEFM_VEC_CONDITIONS {
                    [
                        EE_SCREENS_SEFMX_SM_CONDITION_NOT,
                        EE_SCREENS_SEFMX_SM_CONDITION_VALUE,
                        EE_SCREENS_SEFMX_SM_CONDITION_OPERATOR,
                    ]
                } else {
                    [
                        EE_SCREENS_SEFMX_SM_EFFECT_DELAY,
                        EE_SCREENS_SEFMX_SM_EFFECT_INDEX,
                        EE_SCREENS_SEFMX_SM_EFFECT_OPERATOR,
                    ]
                };
                for (k, &s) in ks.iter().enumerate() {
                    i[k] = st(x, s, [0; 3], kn, none);
                }
            }
            0
        }
        EE_SCREENS_SEFM_OP_REPORT_SAVE => {
            let (file, r) = triggers_file(x, true);
            if r == SEFMX_ERROR_OK {
                on(x, EE_SCREENS_SEFMX_SM_SAVE, file, 0);
            }
            file_done(x, file);
            r
        }
        EE_SCREENS_SEFM_OP_REPORT_WRITE => {
            let t = mk(x, EE_SCREENS_SEFMX_TEXT_OPEN, [0; 3], [0; 4], none);
            if t != 0 {
                st(x, EE_SCREENS_SEFMX_TEXT_WRITE, [out, 0, t], [ii[0], 0, 0, 0], none);
                on(x, EE_SCREENS_SEFMX_TEXT_CLOSE, t, 0);
            }
            0
        }
        _ => 0,
    }
}

/// The list number of `EE_SCREENS_SEFM_LIST_*` (anything else: the areas, as the C++'s fall through).
fn list(l: i32) -> u32 {
    if (EE_SCREENS_SEFM_LIST_TRIGGERS..=EE_SCREENS_SEFM_LIST_AREAS).contains(&l) {
        l as u32
    } else {
        EE_SCREENS_SEFM_LIST_AREAS as u32
    }
}

/// Whether record `k` of list `l` is there (a trigger: below the trigger count; the others: their `Get` not NULL).
fn exists(x: &mut Sefmx, l: u32, k: i32) -> bool {
    if l == EE_SCREENS_SEFM_LIST_TRIGGERS as u32 {
        return (k as u32) < on(x, EE_SCREENS_SEFMX_SM_COUNT, 0, 0) as u32;
    }
    st(x, EE_SCREENS_SEFMX_SM_EXISTS + l, [0; 3], [0, k, 0, 0], [0.0; 4]) != 0
}

// ---- the C ABI

/// A statement that only reads or stores a member of a Rust record or calls Rust (were `ee_screenscpp_sefmx` cases):
/// the unit p0's editor selection (set to i0 != 0), `gUIManager->mInScenarioEditor`, the scenario's camera move flag
/// (cleared), the graphics thread's render objects (cleared, the UI's pushed, all posted; the terrain's grid mode
/// stepped, backwards for i0 != 0), the fade in, the ambient sounds stopped or paused; None for the C++'s.
#[cfg(not(test))]
fn record(op: u32, p: [usize; 3], i: &[i32; 4]) -> Option<i32> {
    use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
    match op {
        EE_SCREENS_SEFMX_UNIT_EDITOR_SELECTED => {
            crate::gamecpp::records::with_unit_mut(p[0], |u| u.rts.mIsEditorSelected = i[0] != 0)
        }
        // a counted object's reference (UReferenceCounter's: Rust's)
        EE_SCREENS_SEFMX_REFERENCE => crate::screens::obj_direct::ref_reference(p[2]),
        EE_SCREENS_SEFMX_IN_EDITOR => return Some(crate::screens::ui_objects::in_scenario_editor() as i32),
        EE_SCREENS_SEFMX_CAMERA_MOVE_OFF => {
            if let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(element_record(EE_SCENARIO_EN_MANAGER, 0)) {
                ee_sim::scenario::store::with_manager_mut(mid, |mgr| mgr.fields.mIsMovingCamera = false);
            }
        }
        EE_SCREENS_SEFMX_CLEAR_RENDER => crate::rts::render_objects::post_clear(),
        EE_SCREENS_SEFMX_PUSH_BASE_RENDER => {
            crate::rts::render_objects::post_push(crate::rts::render_objects::USER_INTERFACE)
        }
        EE_SCREENS_SEFMX_POST_GRAPHICS_ALL => crate::gamecpp::render_object::ee_gamecpp_ro_post_render_objects(true),
        EE_SCREENS_SEFMX_GRID => crate::rts::render_objects::step_grid_mode(i[0] != 0),
        EE_SCREENS_SEFMX_FADE_IN => crate::rts::render_objects::post_fade_in(0),
        // the manager saved to or loaded from the file p0 at the game's save version
        EE_SCREENS_SEFMX_SM_SAVE | EE_SCREENS_SEFMX_SM_LOAD => {
            use ee_sim::scenario::entry::{ee_scenario_en_manager_load, ee_scenario_en_manager_save};
            let (major, minor) = crate::tech_tree::objects::save_version();
            let m = element_record(EE_SCENARIO_EN_MANAGER, 0) as usize as *mut c_void;
            if op == EE_SCREENS_SEFMX_SM_SAVE {
                ee_scenario_en_manager_save(m, p[0] as *mut c_void, major, minor);
            } else {
                ee_scenario_en_manager_load(m, p[0] as *mut c_void, major, minor);
            }
        }
        EE_SCREENS_SEFMX_AMBIENT_STOP => crate::gamecpp::ambient_io::game_stop_sounds(),
        EE_SCREENS_SEFMX_AMBIENT_PAUSE => crate::gamecpp::ambient_io::game_pause(),
        _ => return None,
    }
    Some(0)
}

/// The scenario manager's lists' statements (were `ee_screenscpp_sefmx` cases): the lists' sizes, their records,
/// names and texts (handles into i0, i1, as `EESEOut`), an effect's objects and a trigger's entries, read on the
/// records; None for the C++'s.
#[cfg(not(test))]
fn scenario(op: u32, i: &mut [i32; 4]) -> Option<i32> {
    use ee_sim::scenario::entry::{element_record, EE_SCENARIO_EN_MANAGER};
    use ee_sim::scenario::store;
    const COUNT_END: u32 = EE_SCREENS_SEFMX_SM_COUNT + EE_SCREENS_SEFM_LIST_AREAS as u32;
    const RECORD_END: u32 = EE_SCREENS_SEFMX_SM_RECORD + EE_SCREENS_SEFM_LIST_OBJECTS as u32;
    const EXISTS_FIRST: u32 = EE_SCREENS_SEFMX_SM_EXISTS + EE_SCREENS_SEFM_LIST_CONDITIONS as u32;
    const EXISTS_END: u32 = EE_SCREENS_SEFMX_SM_EXISTS + EE_SCREENS_SEFM_LIST_AREAS as u32;
    const NAME_END: u32 = EE_SCREENS_SEFMX_SM_NAME + EE_SCREENS_SEFM_LIST_AREAS as u32;
    if !matches!(
        op,
        EE_SCREENS_SEFMX_SM_COUNT..=COUNT_END
            | EE_SCREENS_SEFMX_SM_RECORD..=RECORD_END
            | EXISTS_FIRST..=EXISTS_END
            | EE_SCREENS_SEFMX_SM_NAME..=NAME_END
            | EE_SCREENS_SEFMX_SM_TRIGGER_TEXT
            | EE_SCREENS_SEFMX_SM_EFFECT_OBJECTS
            | EE_SCREENS_SEFMX_SM_EFFECT_OBJECT
            | EE_SCREENS_SEFMX_SM_TRIGGER_CONDITIONS
            | EE_SCREENS_SEFMX_SM_TRIGGER_EFFECTS
            | EE_SCREENS_SEFMX_SM_CONDITION_NOT
            | EE_SCREENS_SEFMX_SM_CONDITION_VALUE
            | EE_SCREENS_SEFMX_SM_CONDITION_OPERATOR
            | EE_SCREENS_SEFMX_SM_EFFECT_DELAY
            | EE_SCREENS_SEFMX_SM_EFFECT_INDEX
            | EE_SCREENS_SEFMX_SM_EFFECT_OPERATOR
    ) {
        return None;
    }
    let mid = ee_sim::ids::ScenarioManagerId::from_raw(element_record(EE_SCENARIO_EN_MANAGER, 0));
    // `GetEntry(list, (unsigned long)i[1])` (None past the end) and the C++'s `(unsigned long)i[2]` index
    let at = |l: u32| {
        mid.and_then(|mid| {
            store::with_manager(mid, |mgr| mgr.lists.list(l).get(i[1] as u32 as usize).copied()).flatten()
        })
    };
    let k = i[2] as u32 as usize;
    // `EESEOut(i, v)`: the handle into i0 (low) and i1 (high)
    let handle = |i: &mut [i32; 4], v: usize| {
        i[0] = v as u32 as i32;
        i[1] = ((v as u64) >> 32) as u32 as i32;
        0
    };
    Some(match op {
        EE_SCREENS_SEFMX_SM_COUNT..=COUNT_END => mid
            .and_then(|mid| store::with_manager(mid, |mgr| mgr.lists.list(op - EE_SCREENS_SEFMX_SM_COUNT).len() as i32))
            .unwrap_or(0),
        EE_SCREENS_SEFMX_SM_RECORD..=RECORD_END => {
            let l = op - EE_SCREENS_SEFMX_SM_RECORD;
            handle(i, at(l).map_or(0, |id| id.to_raw() as usize))
        }
        EXISTS_FIRST..=EXISTS_END => at(op - EE_SCREENS_SEFMX_SM_EXISTS).is_some() as i32,
        EE_SCREENS_SEFMX_SM_NAME..=NAME_END => {
            handle(i, at(op - EE_SCREENS_SEFMX_SM_NAME).map_or(0, |id| id.to_raw() as usize))
        }
        EE_SCREENS_SEFMX_SM_TRIGGER_TEXT => {
            handle(i, at(EE_SCREENS_SEFM_LIST_TRIGGERS as u32).map_or(0, |id| id.to_raw() as usize))
        }
        EE_SCREENS_SEFMX_SM_EFFECT_OBJECTS => at(EE_SCREENS_SEFM_LIST_EFFECTS as u32)
            .and_then(|id| store::with_effect(id, |e| e.mObjects.items.len() as i32))
            .unwrap_or(0),
        EE_SCREENS_SEFMX_SM_EFFECT_OBJECT => at(EE_SCREENS_SEFM_LIST_EFFECTS as u32)
            .and_then(|id| store::with_effect(id, |e| e.mObjects.items[k] as i32))
            .unwrap_or(0),
        _ => {
            let tid = at(EE_SCREENS_SEFM_LIST_TRIGGERS as u32)?;
            match op {
                EE_SCREENS_SEFMX_SM_TRIGGER_CONDITIONS => {
                    store::with_trigger(tid, |t| t.mConditions.items.len() as i32).unwrap_or(0)
                }
                EE_SCREENS_SEFMX_SM_TRIGGER_EFFECTS => {
                    store::with_trigger(tid, |t| t.mEffects.items.len() as i32).unwrap_or(0)
                }
                EE_SCREENS_SEFMX_SM_CONDITION_NOT => {
                    let cid = store::with_trigger(tid, |t| t.mConditions.items[k])?;
                    store::cond_entry(cid)?.mIsNot as i32
                }
                EE_SCREENS_SEFMX_SM_CONDITION_VALUE => {
                    let cid = store::with_trigger(tid, |t| t.mConditions.items[k])?;
                    store::cond_entry(cid)?.mValue as i32
                }
                EE_SCREENS_SEFMX_SM_CONDITION_OPERATOR => {
                    let cid = store::with_trigger(tid, |t| t.mConditions.items[k])?;
                    store::cond_entry(cid)?.mOperator as i32
                }
                EE_SCREENS_SEFMX_SM_EFFECT_DELAY => {
                    let eid = store::with_trigger(tid, |t| t.mEffects.items[k])?;
                    store::eff_entry(eid)?.mDelay as i32
                }
                EE_SCREENS_SEFMX_SM_EFFECT_INDEX => {
                    let eid = store::with_trigger(tid, |t| t.mEffects.items[k])?;
                    store::eff_entry(eid)?.mEffectIndex as i32
                }
                EE_SCREENS_SEFMX_SM_EFFECT_OPERATOR => {
                    let eid = store::with_trigger(tid, |t| t.mEffects.items[k])?;
                    store::eff_entry(eid)?.mOperator as i32
                }
                _ => return None,
            }
        }
    })
}

/// The C++ statement host (`ee_screenscpp_sefmx`).
pub fn cpp(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    #[cfg(not(test))]
    if let Some(r) = record(op, p, i) {
        return r;
    }
    #[cfg(not(test))]
    if let Some(r) = scenario(op, i) {
        return r;
    }
    #[cfg(not(test))]
    if let Some(r) = crate::screens::editor_sefmx_direct::answer(op, p, i, f) {
        return r;
    }
    let _ = (op, p, i, f);
    0
}

#[cfg(test)]
#[path = "editor_sefmx_tests.rs"]
mod tests;
