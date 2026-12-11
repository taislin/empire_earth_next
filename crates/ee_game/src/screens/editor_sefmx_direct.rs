//! The editor form's single statements answered in Rust (were `EEUIFScenarioEditor::Statement` cases,
//! `ee_screenscpp_sefmx`; scenario/RTS round 5): the toolkit controls' calls through `ee_ui::direct`, the texts'
//! colours on their Rust objects, the camera, the world, the mini map and the game's flags through their Rust
//! owners. [`answer`] is None for a statement the C++ host still answers.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::{c_char, c_void};
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use ee_base::math::types::GeTransformation;
use ee_base::time::EeTimePoll;
use ee_base::ustring::EeUWideStringObj;

use ee_ui::buttonobj::EeUiButtonCall as B;
use ee_ui::controlobj::EeUiControlCall;
use ee_ui::direct::{self, Cpp};
use ee_ui::formobj::EeUiFormCall;
use ee_ui::labelobj::EeUiLabelCall as L;
use ee_ui::managerobj::EeUiManagerCall;

use crate::gamecpp::globals::{get, set};
use crate::screens::actions;
use crate::screens::editor_form::*;
use crate::screens::editor_sefmx::*;
use crate::screens::editor_tabsx::{EE_SCREENS_SEELX_FONT_HEIGHT, EE_SCREENS_SEELX_MOUSE_X, EE_SCREENS_SEELX_MOUSE_Y};
use crate::screens::game_cpp::{Cpp as _, Ffi};

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// `EESEOut`: the handle into i0 (low 32 bits) and i1 (high).
fn out(i: &mut [i32; 4], v: usize) -> i32 {
    i[0] = v as u64 as u32 as i32;
    i[1] = (v as u64 >> 32) as u32 as i32;
    0
}

/// A control's record member set in place (`SetAlwaysDirty`, `SetStringTableID`: inline stores in the C++).
fn fields(c: Cpp, set: impl FnOnce(&mut ee_ui::controlobj::EeUiControlFields)) {
    direct::with_fields(c, set);
}

/// The text `GEText*` p0's Rust text.
pub(crate) fn ge_text(text: usize) -> *mut ee_render::ge::smallobj::EeGeText {
    // SAFETY: a live GEText (its head's Rust text)
    unsafe { ee_render::ge::cppobj::plain::<ee_render::ge::smallobj::EeGeText>(text) }
}

/// The kind's override of the once-virtual member `slot` (`UIControl::KindVirt`): false when the toolkit class's body
/// runs (or `c` is no control).
fn kind_virt(c: Cpp, slot: ee_ui::controlobj::EeUiControlSlot, a: isize) -> bool {
    let r = direct::fields(c);
    // SAFETY: the live control's record
    !r.is_null() && unsafe { ee_ui::controlobj::ee_ui_control_kind_virt(r, c, slot, a) }
}

/// `SetDirty(true)`: the kind's override, else UIControl's.
fn set_dirty(c: Cpp) {
    if !kind_virt(c, ee_ui::controlobj::EeUiControlSlot::SetDirty, 1) {
        direct::control_call(c, EeUiControlCall::SetDirty, 1, 0);
    }
}

/// The radio button's `Check()`: the kind's override, else UIRadioButton's.
pub(crate) fn radio_check(c: Cpp) {
    if !kind_virt(c, ee_ui::controlobj::EeUiControlSlot::Check, 0) {
        direct::button_call(c, B::RadioCheck, 0, 0);
    }
}

/// The base class's once-virtual member `slot` of the form (`UIForm::FormBase`), as the `int32_t` the statement
/// answers.
fn form_base(form: Cpp, slot: ee_ui::formobj::EeUiFormSlot) -> i32 {
    let Some(o) = direct::form(form) else {
        return 0;
    };
    // SAFETY: the live form's Rust object
    (unsafe { ee_ui::formobj::ee_ui_form_base(&o, slot, 0, 0, core::ptr::null_mut()) }) as i32 as i32
}

/// The hot key's event `which` set (`SetDoublePressedEvent` 0, `SetJustPressedEvent` 1, `SetPressedEvent` 2,
/// `SetJustUnpressedEvent` 3).
fn hot_key(key: usize, which: isize, event: usize) {
    hot_key_call(key, ee_ui::hotkeyobj::EeUiHotKeyCall::SetEvent, which, event as isize);
}

/// The hot key's `call(a, b)`.
fn hot_key_call(key: usize, call: ee_ui::hotkeyobj::EeUiHotKeyCall, a: isize, b: isize) {
    direct::hotkey_call(key as Cpp, call, a, b);
}

/// `gUIManager`.
fn ui_manager() -> Cpp {
    get!(gUIManager)
}

/// The form's statements answered in Rust: p0 the statement's object, p1 the form, p2 a second object (as
/// `ee_screenscpp_sefmx` takes them); None for the C++ host's.
pub(crate) fn answer(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    let (c, form) = (p[0] as Cpp, p[1] as Cpp);
    let seelx = |k: u32| EE_SCREENS_SEFMX_SEELX + k;
    unsafe {
        match op {
            // ---- the controls
            EE_SCREENS_SEFMX_ADD_CONTROL => {
                direct::form_call(form, EeUiFormCall::AddControl, c as isize, i[0] as u32 as isize);
            }
            EE_SCREENS_SEFMX_NEW_MINI_MAP => {
                let rect = ee_ui::rect::UiRect::new(f[0], f[1], f[0] + (f[2] - 1.0), f[1] + (f[2] - 1.0));
                return Some(out(i, crate::screens::ui_make::make_mini_map(rect, p[1], i[0] as u32, 8, 3)));
            }
            EE_SCREENS_SEFMX_HIDE => {
                let hidden = ee_ui::ids::UIDisplayMode::kDisplayModeHidden as isize;
                direct::control_call(c, EeUiControlCall::SetDisplayMode, hidden, 0);
            }
            EE_SCREENS_SEFMX_COMBO_TEXTBOX_OPACITY => {
                // `PartOf(0)->SetBgOpacity(f0)`
                let part = direct::combo_call(c, ee_ui::comboobj::EeUiComboCall::Part, 0, 0).unwrap_or(0) as Cpp;
                direct::control_set_bg(part, false, [f[0], 0.0, 0.0, 0.0]);
            }
            EE_SCREENS_SEFMX_COMBO_GETEXT => {
                return Some(out(i, direct::combo_ge_text(c) as usize));
            }
            EE_SCREENS_SEFMX_LABEL_GETEXT => {
                return Some(out(i, direct::label_call(c, L::Text, 0, 0).unwrap_or(0) as usize));
            }
            EE_SCREENS_SEFMX_BUTTON_GETEXT => {
                return Some(out(i, direct::button_call(c, B::Text, 0, 0).unwrap_or(0) as usize));
            }
            EE_SCREENS_SEFMX_TEXT_FG => text_fg(p[0], [f[0], f[1], f[2]]),
            // SAFETY: the live text
            EE_SCREENS_SEFMX_TEXT_TRANSPARENT => {
                ee_render::ge::smallobj::ee_ge_text_set_transparent(ge_text(p[0]), true)
            }
            EE_SCREENS_SEFMX_BG_OPACITY => direct::control_set_bg(c, false, [f[0], 0.0, 0.0, 0.0]),
            EE_SCREENS_SEFMX_BG_COLOR => direct::control_set_bg(c, true, [f[0], f[1], f[2], 0.0]),
            EE_SCREENS_SEFMX_ALWAYS_DIRTY => fields(c, |r| r.mAlwaysDirty = true),
            EE_SCREENS_SEFMX_STRING_ID => fields(c, |r| r.mStringTableID = i[0] as u32),
            EE_SCREENS_SEFMX_HIDE_UI_HELP => fields(c, |r| r.mStringTableID = ee_base::string_ids::IDS_HIDE_UI as u32),
            EE_SCREENS_SEFMX_SET_TRIGGER => {
                direct::control_call(c, EeUiControlCall::SetTrigger, i[0] as u32 as isize, p[2] as isize);
            }
            EE_SCREENS_SEFMX_SET_DIRTY => set_dirty(c),
            EE_SCREENS_SEFMX_LABEL_ALIGN => {
                direct::label_call(c, L::SetAlignment, i[0] as u32 as isize, 0);
            }
            EE_SCREENS_SEFMX_LABEL_FIT => {
                direct::label_call(c, L::SetFitRectToText, 1, 0);
            }
            EE_SCREENS_SEFMX_CHECK_SET => {
                direct::button_call(c, B::CheckSetChecked, 1, 0);
            }
            EE_SCREENS_SEFMX_RADIO_CHECK => radio_check(c),
            EE_SCREENS_SEFMX_CHECK_DIRECT => {
                use crate::screens::shells_editor::EE_SCREENS_SKOP_CHECK_DIRECT;
                // SAFETY: no floats
                crate::screens::shells_ffi::ee_screens_shell_op_at(
                    cptr::<c_void>(p[0]),
                    EE_SCREENS_SKOP_CHECK_DIRECT,
                    0,
                    0,
                    core::ptr::null_mut(),
                );
            }
            EE_SCREENS_SEFMX_FORM_OPEN => {
                form_base(form, ee_ui::formobj::EeUiFormSlot::Open);
            }
            EE_SCREENS_SEFMX_FORM_CLOSE => {
                form_base(form, ee_ui::formobj::EeUiFormSlot::Close);
            }
            EE_SCREENS_SEFMX_BASE_COPY_DATA => return Some(form_base(form, ee_ui::formobj::EeUiFormSlot::CopyData)),
            EE_SCREENS_SEFMX_BASE_UPDATE_KEYBOARD => {
                return Some(form_base(form, ee_ui::formobj::EeUiFormSlot::UpdateKeyboard));
            }
            EE_SCREENS_SEFMX_BASE_UPDATE_MOUSE => {
                return Some(form_base(form, ee_ui::formobj::EeUiFormSlot::UpdateMouse))
            }
            EE_SCREENS_SEFMX_FORM_RUST => {
                return Some(out(i, crate::screens::editor_form_ffi::editor_rust() as usize));
            }
            // ---- the hot keys
            EE_SCREENS_SEFMX_NEW_HOT_KEY => return Some(out(i, direct::hot_key_new() as usize)),
            EE_SCREENS_SEFMX_HOT_KEY_JUST_PRESSED => hot_key(p[0], 1, p[1]),
            EE_SCREENS_SEFMX_HOT_KEY_PRESSED => hot_key(p[0], 2, p[2]),
            EE_SCREENS_SEFMX_HOT_KEY_JUST_UNPRESSED => hot_key(p[0], 3, p[2]),
            EE_SCREENS_SEFMX_FORM_ADD_HOT_KEY => {
                direct::form_call(form, EeUiFormCall::AddHotKey, p[0] as isize, 0);
            }
            // ---- the events and actions
            EE_SCREENS_SEFMX_SEE_EVENT => return Some(out(i, see_on(i[0] as u32, p[2]))),
            EE_SCREENS_SEFMX_DEREF_ACTION => Ffi.action_dereference(p[0]),
            EE_SCREENS_SEFMX_POST_ACTION => crate::screens::actions_ffi::ee_screens_actions_post(ptr::<c_void>(p[0])),
            EE_SCREENS_SEFMX_SCREEN_EVENT => return Some(out(i, Ffi.screen_event_new(i[0] as u32))),
            EE_SCREENS_SEFMX_EVENT_RELEASE => Ffi.event_dereference(p[0]),
            // ---- the form
            EE_SCREENS_SEFMX_FORM_TOOL_TIPS => {
                direct::form_call(form, EeUiFormCall::SetUseToolTips, 1, 0);
            }
            EE_SCREENS_SEFMX_FORM_HELP_DELAY => {
                direct::form_call(form, EeUiFormCall::SetHelpTextTimeDelay, i[0] as u32 as isize, 0);
            }
            // `SetMouseWheelMoveEvent`, `SetMouseMiddleButtonPressedEvent`, `...UnpressedEvent`: the form's events 12, 5, 6
            EE_SCREENS_SEFMX_FORM_WHEEL_EVENT => {
                direct::form_call(form, EeUiFormCall::SetEvent, 12, p[0] as isize);
            }
            EE_SCREENS_SEFMX_FORM_MIDDLE_PRESSED => {
                direct::form_call(form, EeUiFormCall::SetEvent, 5, p[0] as isize);
            }
            EE_SCREENS_SEFMX_FORM_MIDDLE_UNPRESSED => {
                direct::form_call(form, EeUiFormCall::SetEvent, 6, p[0] as isize);
            }
            EE_SCREENS_SEFMX_FORM_SCREEN => {
                return Some(direct::manager_call(direct::manager_of(form), EeUiManagerCall::Screen, 0, 0, 0) as i32);
            }
            EE_SCREENS_SEFMX_FORM_BUTTON_TEXTURE => {
                let editor = crate::screens::editor_form_ffi::editor_rust() as usize;
                return Some(out(i, crate::screens::editor_calls::sefm_get(editor, EE_SCREENS_SEFM_BUTTON_TEXTURE)));
            }
            EE_SCREENS_SEFMX_MOUSE_X | EE_SCREENS_SEFMX_MOUSE_Y => {
                // `GetMouseLocation()`: the form's point (x, y)
                let at = direct::form_call(form, EeUiFormCall::MouseLocation, 0, 0) as *const f32;
                // SAFETY: the live form's mouse location
                f[0] = *at.add((op == EE_SCREENS_SEFMX_MOUSE_Y) as usize);
            }
            EE_SCREENS_SEFMX_MANAGER_EDITOR => return Some(out(i, crate::screens::ui_objects::editor_form() as usize)),
            EE_SCREENS_SEFMX_REDRAW_ALL => {
                direct::manager_call(ui_manager(), EeUiManagerCall::RedrawAll, 0, 0, 0);
            }
            EE_SCREENS_SEFMX_CURRENT_FORM_DIRTY => {
                let current = direct::manager_call(ui_manager(), EeUiManagerCall::CurrentForm, 0, 0, 0);
                direct::form_call(current as Cpp, EeUiFormCall::SetAllControlsDirty, 0, 0);
            }
            // ---- the fonts and the game's flags
            EE_SCREENS_SEFMX_FONT_SMALL => {
                let font = get!(gU531930);
                set!(gSeplScreenFont, font)
            }
            EE_SCREENS_SEFMX_FONT_LARGE => {
                let font = get!(gU531938);
                set!(gSeplScreenFont, font)
            }
            _ if op == seelx(EE_SCREENS_SEELX_FONT_HEIGHT) => {
                return Some(crate::screens::editor_hosts::font_height(get!(gSeplScreenFont)) as i32);
            }
            EE_SCREENS_SEFMX_SCREEN_INDEX => return Some(crate::gamecpp::records::settings().mScreenID as u32 as i32),
            EE_SCREENS_SEFMX_FREE_CAMERA => set!(gFreeCamera, i[0] != 0),
            EE_SCREENS_SEFMX_B529065 => set!(gB529065, i[0] != 0),
            EE_SCREENS_SEFMX_B529066_OFF => set!(gB529066, false),
            EE_SCREENS_SEFMX_FOLLOWING_OFF => set!(gCameraFollowing, false),
            EE_SCREENS_SEFMX_B529068_OFF => set!(gB529068, false),
            EE_SCREENS_SEFMX_SIGHT_UPDATES_OFF => set!(gSightUpdatesEnabled, false),
            // ---- the world, the camera and the view
            EE_SCREENS_SEFMX_GAME_VIEW => crate::screens::cpp_direct::set_game_view(f[0], f[1], f[2], f[3]),
            EE_SCREENS_SEFMX_RELEASE_GRAB_SCROLL => crate::screens::camera_ffi::ee_screens_camera_grab_reset(1),
            EE_SCREENS_SEFMX_REBUILD_ACTIVE_UNITS => {
                crate::gamecpp::world::ee_gamecpp_world_rebuild_active(crate::gamecpp::records::g_world() as *mut c_void)
            }
            EE_SCREENS_SEFMX_REFRESH_UNITS => crate::gamecpp::world::ee_gamecpp_world_sight_all(
                crate::gamecpp::records::g_world() as *mut c_void,
                false,
            ),
            EE_SCREENS_SEFMX_CAMERA_MODE => crate::gamecpp::camera_io::set_mode(i[0] as i32),
            EE_SCREENS_SEFMX_CAMERA_MODE_PREFERRED => {
                crate::gamecpp::camera_io::set_mode(crate::gamecpp::records::settings().mZoomStyle)
            }
            EE_SCREENS_SEFMX_CAMERA_CHANGED => crate::gamecpp::camera_io::set_changed(),
            EE_SCREENS_SEFMX_VIEW_LEFT
            | EE_SCREENS_SEFMX_VIEW_TOP
            | EE_SCREENS_SEFMX_VIEW_RIGHT
            | EE_SCREENS_SEFMX_VIEW_BOTTOM => {
                use crate::gamecpp::rast::{game_viewport, view_rectangle};
                let r = view_rectangle(game_viewport());
                f[0] = match op {
                    EE_SCREENS_SEFMX_VIEW_LEFT => r.left,
                    EE_SCREENS_SEFMX_VIEW_TOP => r.top,
                    EE_SCREENS_SEFMX_VIEW_RIGHT => r.right,
                    _ => r.bottom,
                };
            }
            _ if op == seelx(EE_SCREENS_SEELX_MOUSE_X) => f[0] = crate::gamecpp::msg_direct::mouse_position().x,
            _ if op == seelx(EE_SCREENS_SEELX_MOUSE_Y) => f[0] = crate::gamecpp::msg_direct::mouse_position().y,
            // ---- the mini map
            EE_SCREENS_SEFMX_MINIMAP => return Some(!get!(gMiniMap).is_null() as i32),
            EE_SCREENS_SEFMX_MINIMAP_REFRESH_VIEW => crate::gamecpp::minimap::refresh_view(get!(gMiniMap)),
            EE_SCREENS_SEFMX_MINIMAP_UPDATE => {
                crate::screens::mini_map_calls::ffi::ee_screens_mm_update(get!(gMiniMap) as usize)
            }
            EE_SCREENS_SEFMX_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(get!(gMiniMap)),
            _ if (EE_SCREENS_SEFMX_TEXTURE_SETUP..EE_SCREENS_SEFMX_TEXTURE_SETUP + 8).contains(&op) => {
                texture_setup(p[0], op - EE_SCREENS_SEFMX_TEXTURE_SETUP)
            }
            // ---- the units
            EE_SCREENS_SEFMX_UNIT_PLACED => {
                return Some(crate::gamecpp::records::with_unit(p[0] as _, |u| u.rts.mTileNode.is_some()) as i32);
            }
            _ => return objects(op, p, i, f),
        }
    }
    Some(0)
}

/// The keys the form reads or binds, by `EE_SCREENS_SEFM_KEY_*` (once `sSefmKeys`).
const SEFM_KEYS: [u32; EE_SCREENS_SEFM_KEY_COUNT as usize] = {
    use ee_base::lle_enums::ISKeyCode::*;
    [
        kKeySemicolon as u32,
        kKeySlash as u32,
        kKeyT as u32,
        kKeyShift as u32,
        kKeyAlt as u32,
        kKey1 as u32,
        kKey2 as u32,
        kKey3 as u32,
        kKey4 as u32,
        kKey5 as u32,
        kKey6 as u32,
        kKey7 as u32,
        kKey8 as u32,
        kKeyRBracket as u32,
        kKeyLBracket as u32,
        kKeyGrave as u32,
        kKeyHome as u32,
        kKeyS as u32,
        kKeyL as u32,
        kKeyTab as u32,
        kKeyD as u32,
        kKeyControl as u32,
        kKeyNone as u32,
    ]
};

/// The key of `EE_SCREENS_SEFM_KEY_*` `k`.
fn sefm_key(k: i32) -> u32 {
    SEFM_KEYS[k as usize]
}

/// `sSefxKey`: the keyboard's entity `EE_SCREENS_SEFMX_KEY_FETCH` fetched.
static SEFX_KEY: AtomicUsize = AtomicUsize::new(0);
/// `sSefxUnit`: the unit `EE_SCREENS_SEFMX_RESOLVE` resolved.
static SEFX_UNIT: AtomicUsize = AtomicUsize::new(0);
/// `sSefxTurn`: the camera turns' transformation (a fresh one each sequence: `EE_SCREENS_SEFMX_TURN_RESET`).
static SEFX_TURN: Mutex<GeTransformation> = Mutex::new(GeTransformation::IDENTITY);
/// `sSefxIndex`: the brush group's next control index (`EE_SCREENS_SEFMX_NEW_BRUSH_GROUP` advances it).
static SEFX_INDEX: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// A `GERectangle(left, top, right, bottom)` of four floats.
fn ge_rect(f: &[f32]) -> ee_base::math::types::GeRectangle {
    ee_base::math::types::GeRectangle { left: f[0], top: f[1], right: f[2], bottom: f[3] }
}

/// The world's camera's `SetOffsetTurn(sSefxTurn, immediate)` (`offset`) or `SetViewTurn(sSefxTurn, false)`.
fn camera_turn(offset: bool, immediate: bool) {
    let t = *SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner());
    if offset {
        crate::gamecpp::camera_io::set_offset_turn(&t, immediate);
    } else {
        crate::gamecpp::camera_io::set_view_turn(&t, immediate);
    }
}

/// `screen->GetTextureManager()->LoadTexture(name, GETextureDescription{1, 0, depth, 0, false, false, alpha, true})`
/// on the `GEScreen*` `screen` (its first member is the manager).
fn screen_texture(screen: usize, name: &[u8], depth: u32, alpha: bool) -> usize {
    // SAFETY: a live GEScreen (`mTextureManager` first); the manager's load (a C string's bytes)
    unsafe {
        sys::ee_uicpp_texture_load_ui(*(screen as *const usize), ee_ui::lle_cpp::EeUiShimText::of(name), depth, alpha)
    }
}

/// `new EESEARust(kind, NULL, a...)` (an `EEAction*`).
fn sea_new(kind: u32, a: [i32; 4]) -> usize {
    // SAFETY: the maker's arguments
    unsafe { sys::ee_screenscpp_sea_new(kind, core::ptr::null_mut(), a.as_ptr()) as usize }
}

/// The trigger-only save's file `FSFileSpec*` p0 (`SefxFile`).
fn file(p: [usize; 3]) -> usize {
    p[0]
}

/// The form's statements on its objects answered in Rust: the makers and deletes of the objects Rust owns (the
/// poll) or makes through an existing maker (bitmaps, actions, events, file specs), the reference counts, the keys,
/// the camera turns, the units' handles and the trigger-only save's files; None for the C++ host's.
fn objects(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_tabsx::{
        EE_SCREENS_SEX_CENTER_LOCATION, EE_SCREENS_SEX_CENTER_UNIT, EE_SCREENS_SEX_NEW_CENTER,
        EE_SCREENS_SEX_NEW_SAVE_ACTION, EE_SCREENS_SEX_NEW_TEST_ACTION,
    };
    use crate::screens::editor_whole::{EE_SCREENS_SEW_EXIT, EE_SCREENS_SEW_SAVE, EE_SCREENS_SEW_TEST};
    use crate::screens::fs_direct;
    use crate::screens::game_actions::{
        EE_SCREENS_GA_CENTER_CAMERA, EE_SCREENS_GA_EDITOR_REDO, EE_SCREENS_GA_EDITOR_UNDO, EE_SCREENS_GA_SCROLL,
    };
    use crate::screens::game_cpp::EeScreensShimText as T;
    let sex = |k: u32| EE_SCREENS_SEFMX_SEX + k;
    let ga = |kind: u32| crate::gamecpp::game_actions_cpp_host::ga_new(kind) as usize;
    unsafe {
        match op {
            // ---- the textures and bitmaps
            EE_SCREENS_SEFMX_BUTTON_TEXTURE => {
                let screen = direct::manager_call(direct::manager_of(p[1] as Cpp), EeUiManagerCall::Screen, 0, 0, 0);
                let depth = crate::gamecpp::records::settings().mTextureBitDepth as u32;
                let s = crate::gamecpp::rast::rast_on(screen as u32).screen_object() as usize;
                return Some(out(i, screen_texture(s, b"textures\\SE Buttons", depth, true)));
            }
            EE_SCREENS_SEFMX_PART_TEXTURE => {
                return Some(out(i, screen_texture(p[0], b"textures\\scenpart", 16, false)))
            }
            EE_SCREENS_SEFMX_TEXTURE_REFERENCE => Ffi.texture_reference(p[0]),
            EE_SCREENS_SEFMX_DEREF_TEXTURE => Ffi.texture_dereference(p[0]),
            EE_SCREENS_SEFMX_NEW_BITMAP => return Some(out(i, Ffi.bitmap_new())),
            EE_SCREENS_SEFMX_BITMAP_TEXTURE => Ffi.bitmap_set_texture(p[0], p[2], i[0] as u32),
            EE_SCREENS_SEFMX_BITMAP_RELEASE => Ffi.bitmap_dereference(p[0]),
            // ---- the active rasterizer's screens
            EE_SCREENS_SEFMX_SCREEN_COUNT | EE_SCREENS_SEFMX_SCREEN_ACTIVATED | EE_SCREENS_SEFMX_SCREEN => {
                let active = ee_render::ge::rastobj::ee_ge_rast_active();
                let r = crate::gamecpp::rast::rast_of(active, i[0] as u32);
                return Some(match op {
                    EE_SCREENS_SEFMX_SCREEN_COUNT => r.screen_count() as i32,
                    EE_SCREENS_SEFMX_SCREEN_ACTIVATED => r.is_screen_activated() as i32,
                    _ => out(i, r.screen_object() as usize),
                });
            }
            // ---- the poll (a `TMPoll` is its Rust record: Rust's own)
            EE_SCREENS_SEFMX_NEW_POLL => {
                let poll = Box::into_raw(Box::new(EeTimePoll::default()));
                // SAFETY: the new poll
                ee_base::time::ee_time_poll_init(poll, 500, 0, false);
                return Some(out(i, poll as usize));
            }
            // SAFETY: the form's poll
            EE_SCREENS_SEFMX_POLL_START => ee_base::time::ee_time_poll_start(ptr::<EeTimePoll>(p[0])),
            EE_SCREENS_SEFMX_DELETE_POLL => {
                if p[0] != 0 {
                    // SAFETY: the poll NEW_POLL made, deleted once
                    drop(Box::from_raw(ptr::<EeTimePoll>(p[0])));
                }
            }
            // ---- the actions and events
            EE_SCREENS_SEFMX_NEW_SCROLL => return Some(out(i, ga(EE_SCREENS_GA_SCROLL))),
            EE_SCREENS_SEFMX_NEW_UNDO_ACTION => return Some(out(i, ga(EE_SCREENS_GA_EDITOR_UNDO))),
            EE_SCREENS_SEFMX_NEW_REDO_ACTION => return Some(out(i, ga(EE_SCREENS_GA_EDITOR_REDO))),
            EE_SCREENS_SEFMX_DEREF_SCROLL => Ffi.action_dereference(p[0]),
            EE_SCREENS_SEFMX_GRAB_SCROLL => {
                crate::screens::camera_ffi::ee_screens_camera_grab_reset(1);
                return Some(out(i, Ffi.screen_event_new(crate::screens::camera::EE_SCREENS_CAM_GRAB_EDITOR)));
            }
            EE_SCREENS_SEFMX_NEW_EXIT_ACTION => return Some(out(i, sea_new(EE_SCREENS_SEW_EXIT, [0; 4]))),
            _ if op == sex(EE_SCREENS_SEX_NEW_SAVE_ACTION) => {
                return Some(out(i, sea_new(EE_SCREENS_SEW_SAVE, [0; 4])))
            }
            _ if op == sex(EE_SCREENS_SEX_NEW_TEST_ACTION) => {
                return Some(out(i, sea_new(EE_SCREENS_SEW_TEST, [0; 4])))
            }
            _ if op == sex(EE_SCREENS_SEX_NEW_CENTER) => return Some(out(i, ga(EE_SCREENS_GA_CENTER_CAMERA))),
            _ if op == sex(EE_SCREENS_SEX_CENTER_UNIT) => {
                let id = {
                    let form = crate::screens::editor_form_ffi::editor_rust();
                    // SAFETY: the live editor's Rust form
                    crate::screens::editor_form_ffi::ee_screens_sefm_selected(form, i[0] as u32 as isize)
                };
                let unit = crate::rts::units::ee_rts_unit_resolve(id);
                // SAFETY: the live EEARust p0's record
                crate::screens::game_actions_ffi::ee_screens_ga_set_unit(actions::ga_fields(p[0]), unit);
            }
            _ if op == sex(EE_SCREENS_SEX_CENTER_LOCATION) => {
                // SAFETY: the live EEARust p0's record
                crate::screens::game_actions_ffi::ee_screens_ga_set_location(actions::ga_fields(p[0]), i[0], i[1]);
            }
            EE_SCREENS_SEFMX_PREVIEW_PLACEMENT => Ffi.mf_preview_placement_mouse(),
            EE_SCREENS_SEFMX_SCROLL_UPDATE => {
                let at = crate::gamecpp::msg_direct::mouse_position();
                // SAFETY: the live edge scroll's record
                crate::screens::game_actions_ffi::ee_screens_ga_scroll_update(actions::ga_fields(p[0]), at.x, at.y);
            }
            EE_SCREENS_SEFMX_MUSIC_PAUSE => Ffi.music_pause(),
            // ---- the text (`gSefxText`)
            EE_SCREENS_SEFMX_STRING => get_string(i[0] as i64, &SEFX_TEXT),
            EE_SCREENS_SEFMX_BUTTON_TEXT => button_text(p[0], &text_of(&SEFX_TEXT), get!(gU531930) as usize),
            EE_SCREENS_SEFMX_MUSIC_TEXT => {
                let t = text_of(&SEFX_TEXT);
                direct::form_call(p[1] as Cpp, EeUiFormCall::SetMusicFileName, t.as_ptr() as isize, 0);
            }
            // ---- the controls and hot keys
            EE_SCREENS_SEFMX_DELETE_CONTROL => Ffi.control_delete(p[0]),
            EE_SCREENS_SEFMX_HOT_KEY_KEY => {
                hot_key_call(p[0], ee_ui::hotkeyobj::EeUiHotKeyCall::SetKey, sefm_key(i[0]) as isize, 0)
            }
            EE_SCREENS_SEFMX_HOT_KEY_DELETE => Ffi.hot_key_delete(p[0]),
            EE_SCREENS_SEFMX_FORM_ADD_HOT_KEY_KEYS => {
                if let Some(o) = direct::form(p[1] as Cpp) {
                    let e = p[0] as *const *mut c_void;
                    // SAFETY: the live form's Rust object; the four events at p0
                    ee_ui::formobj::ee_ui_form_add_hot_key(
                        &o,
                        sefm_key(i[0]),
                        sefm_key(i[1]),
                        sefm_key(i[2]),
                        ee_base::lle_enums::ISKeyCode::kKeyNone as u32,
                        *e,
                        *e.add(1),
                        *e.add(2),
                        *e.add(3),
                        i[3] as u32,
                        false,
                    );
                }
            }
            // ---- the keyboard's keys
            EE_SCREENS_SEFMX_KEY_FETCH => {
                let mut e: *const ee_base::input::ffi::EeInputEntity = core::ptr::null();
                // SAFETY: the system keyboard; the out pointer
                ee_base::input::ffi::ee_input_keyboard_entity(
                    ee_base::input::system::system_keyboard(),
                    sefm_key(i[0]),
                    &mut e,
                );
                SEFX_KEY.store(e as usize, Ordering::Relaxed);
            }
            EE_SCREENS_SEFMX_KEY_JUST_PRESSED => {
                let e = SEFX_KEY.load(Ordering::Relaxed) as *const ee_base::input::ffi::EeInputEntity;
                return Some(ee_base::input::ffi::ee_input_entity_just_pressed(e) as i32);
            }
            EE_SCREENS_SEFMX_KEY_DOWN => {
                let e = SEFX_KEY.load(Ordering::Relaxed) as *const ee_base::input::ffi::EeInputEntity;
                return Some((ee_base::input::ffi::ee_input_entity_value(e) != 0) as i32);
            }
            // ---- the units
            EE_SCREENS_SEFMX_RESOLVE => {
                SEFX_UNIT.store(crate::rts::units::ee_rts_unit_resolve(i[0] as u32) as usize, Ordering::Relaxed)
            }
            EE_SCREENS_SEFMX_RESOLVED => return Some(out(i, SEFX_UNIT.load(Ordering::Relaxed))),
            EE_SCREENS_SEFMX_UNIT_ID => {
                if p[0] == 0 {
                    return Some(-1);
                }
                return Some(crate::gamecpp::records::with_unit(p[0] as _, |u| u.rts.mUnitID as i32));
            }
            EE_SCREENS_SEFMX_UNIT_CARGO_ROOM | EE_SCREENS_SEFMX_UNIT_CARGO_COUNT => {
                let cx = crate::gamecpp::records::complex_of(p[0] as usize);
                let n = crate::gamecpp::records::with_unit(cx, |c| {
                    if op == EE_SCREENS_SEFMX_UNIT_CARGO_ROOM {
                        c.complex.mCargoRoom as i64
                    } else {
                        c.complex.mCargo.len() as i64
                    }
                });
                return Some((n > 0) as i32);
            }
            EE_SCREENS_SEFMX_UNIT_REFERENCE => crate::gamecpp::unit_reference(p[0] as _),
            EE_SCREENS_SEFMX_UNIT_DEREFERENCE => crate::gamecpp::unit_dereference(p[0] as _),
            // ---- the brush group (an `EEUIFSEBrushGroup` is its Rust record: Rust's own)
            EE_SCREENS_SEFMX_INDEX_SET => SEFX_INDEX.store(i[0] as u32, Ordering::Relaxed),
            EE_SCREENS_SEFMX_INDEX_GET => return Some(SEFX_INDEX.load(Ordering::Relaxed) as i32),
            EE_SCREENS_SEFMX_NEW_BRUSH_GROUP => {
                use crate::screens::editor_seplx::{ee_screens_sebr_group_new, EeScreensSeBrushGroup};
                // SAFETY: the record is plain data (its rectangle zeroed, as GERectangle())
                let g = Box::into_raw(Box::new(core::mem::zeroed::<EeScreensSeBrushGroup>()));
                let mut index = SEFX_INDEX.load(Ordering::Relaxed) as u32;
                let font = get!(gU531930);
                // SAFETY: the new group; the index, advanced; the form and the small font
                ee_screens_sebr_group_new(g, &mut index, f[0], f[1], ptr::<c_void>(p[1]), font);
                SEFX_INDEX.store(index as u32, Ordering::Relaxed);
                return Some(out(i, g as usize));
            }
            EE_SCREENS_SEFMX_DELETE_BRUSH_GROUP => {
                let g = ptr::<crate::screens::editor_seplx::EeScreensSeBrushGroup>(p[0]);
                if !g.is_null() {
                    // SAFETY: the group NEW_BRUSH_GROUP made, its controls freed, deleted once
                    {
                        crate::screens::editor_seplx::ee_screens_sebr_group_free(g);
                        drop(Box::from_raw(g));
                    }
                }
            }
            EE_SCREENS_SEFMX_BRUSH_HIGHLIGHT => {
                // SAFETY: the live group's record
                (*(ptr::<crate::screens::editor_seplx::EeScreensSeBrushGroup>(p[0]))).highlight_shown = i[0] != 0;
            }
            // ---- the tab groups
            EE_SCREENS_SEFMX_NEW_TAB_GROUP => {
                let form = crate::screens::editor_form_ffi::editor_rust();
                // SAFETY: the live editor's Rust form; the tab's parts p0 and the index p2
                let g = {
                    let slot = |k: u32| crate::screens::editor_form_ffi::ee_screens_sefm_get(form, k) as *mut c_void;
                    crate::screens::editor_groups_ffi::ee_screens_segr_new(
                        i[0] as u32,
                        ptr::<c_void>(p[1]),
                        slot(EE_SCREENS_SEFM_EDGE_SCROLL),
                        slot(EE_SCREENS_SEFM_BRUSH_GROUP),
                        slot(EE_SCREENS_SEFM_PLAYER_COMBO),
                        ptr::<c_void>(p[0]),
                        ptr::<u32>(p[2]),
                    )
                };
                return Some(out(i, g as usize));
            }
            // ---- the form's drawing, the mouse
            EE_SCREENS_SEFMX_BITMAP_STRETCH => {
                // `ComputeStretchedCoordsAndScale(dest, dest, source, i0)` of the eight floats at p2
                // SAFETY: the eight floats
                let r = { &*(p[2] as *const [f32; 8]) };
                let (dest, source) = (ge_rect(&r[0..4]), ge_rect(&r[4..8]));
                // SAFETY: the live bitmap's Rust object
                {
                    let b = ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(p[0]);
                    ee_render::ge::bmpobj::ee_ge_bmp_stretch(b, &dest, &dest, &source, i[0] as u32);
                }
            }
            EE_SCREENS_SEFMX_DRAW_PANEL => {
                // `UIForm::DrawBackground(p0, GERectangle(f0..f3), GERectangle(0, 0, 256, 256), the rectangle at p2)`
                if let Some(o) = direct::form(p[1] as Cpp) {
                    let ui = |r: ee_base::math::types::GeRectangle| ee_ui::rect::UiRect {
                        left: r.left,
                        top: r.top,
                        right: r.right,
                        bottom: r.bottom,
                    };
                    // SAFETY: the four floats at p2
                    let tile = ge_rect(&*(p[2] as *const [f32; 4]));
                    // SAFETY: the live form's Rust object; the bitmap
                    ee_ui::formobj::ee_ui_form_draw_tiles(
                        &o,
                        ptr::<c_void>(p[0]),
                        ui(ge_rect(f)),
                        ui(ge_rect(&[0.0, 0.0, 256.0, 256.0])),
                        ui(tile),
                    );
                }
            }
            EE_SCREENS_SEFMX_SET_RECTANGLE => {
                // the form's `SetRectangle(GERectangle(f0, f1, f2, f3))` (by its kind: a once-virtual member)
                let mut r = [f[3], f[0], f[2], f[1]];
                // SAFETY: the live form; the rectangle in a GERectangle's order
                ee_ui::formobj::ee_ui_form_virtual(
                    ptr::<c_void>(p[1]),
                    ee_ui::formobj::EeUiFormSlot::SetRectangle,
                    0,
                    0,
                    r.as_mut_ptr(),
                );
            }
            EE_SCREENS_SEFMX_ADD_DIRTY => {
                // the form's manager's `AddDirtyRectangle(GERectangle(f0, f1, f2, f3), form)` (a GERectangle's order:
                // bottom, left, right, top)
                let mut r = [f[3], f[0], f[2], f[1]];
                direct::manager_call_f(
                    direct::manager_of(p[1] as Cpp),
                    EeUiManagerCall::AddDirtyRectangle,
                    p[1] as isize,
                    0,
                    0,
                    &mut r,
                );
            }
            EE_SCREENS_SEFMX_MOUSE_BOUNDS_WINDOW => {
                let (w, h) = (Ffi.game_window_width() as f32, Ffi.game_window_height() as f32);
                let m = crate::gamecpp::records::g_mouse_rts();
                m.mBounds = ge_rect(&[0.0, 0.0, w, h]);
                // SAFETY: the mouse's own members
                ee_render::gfx::ffi::ee_gfx_mouse_clamp(&mut m.mPosition, &m.mBounds);
            }
            // ---- the camera turns
            EE_SCREENS_SEFMX_TURN_RESET => {
                *SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner()) = GeTransformation::IDENTITY
            }
            EE_SCREENS_SEFMX_TURN_YPR => {
                let mut t = SEFX_TURN.lock().unwrap_or_else(|e| e.into_inner());
                // SAFETY: the transformation, held
                ee_base::math::ffi::ee_ge_t_set_orientation(&mut *t, 4, f[0], f[1], f[2]);
            }
            EE_SCREENS_SEFMX_CAMERA_OFFSET_TURN => camera_turn(true, i[0] != 0),
            EE_SCREENS_SEFMX_TURN_VIEW => camera_turn(false, false),
            // ---- the trigger-only save's files
            EE_SCREENS_SEFMX_FILE_NEW => return Some(out(i, Ffi.spec_new())),
            EE_SCREENS_SEFMX_FILE_VOLUME => fs_direct::spec_set_volume_startup(file(p)),
            EE_SCREENS_SEFMX_FILE_DIRECTORY => fs_direct::spec_set_directory_startup(file(p), T::of(b"")),
            EE_SCREENS_SEFMX_FILE_TRIGGERS => fs_direct::spec_set_file(file(p), T::of(b"ScenarioTriggers.scn")),
            EE_SCREENS_SEFMX_FILE_CREATE => fs_direct::spec_create(file(p)),
            EE_SCREENS_SEFMX_FILE_OPEN_WRITE => {
                let write = ee_base::lle_enums::FSFileAccess::kFileAccessWrite as u32;
                // SAFETY: the live file spec
                return Some({ ee_base::fs::cppfile::file_open(file(p) as *mut c_void, write) } as i32);
            }
            EE_SCREENS_SEFMX_FILE_OPEN_READ => return Some(fs_direct::spec_open_read(file(p))),
            EE_SCREENS_SEFMX_FILE_CLOSE => fs_direct::spec_close(file(p)),
            EE_SCREENS_SEFMX_FILE_DELETE => Ffi.spec_delete(file(p)),
            EE_SCREENS_SEFMX_TEXT_OPEN => {
                // `PlatFOpen(gStartupVolume + gStartupDirectory + "ScenarioTriggers.txt", "w")`
                let mut path = Vec::new();
                for directory in [false, true] {
                    let s =
                        ee_base::ustring::ee_ustring_startup_path(directory) as *const ee_base::fs::spec::EeFsString;
                    // SAFETY: the startup strings are Rust-owned for the process
                    path.extend_from_slice((*s).bytes());
                }
                path.extend_from_slice(b"ScenarioTriggers.txt\0");
                // SAFETY: a C string and mode
                return Some(out(i, { sys::PlatFOpen(path.as_ptr().cast::<c_char>(), c"w".as_ptr()) } as usize));
            }
            // SAFETY: the open stream p2 and the bytes at p0
            EE_SCREENS_SEFMX_TEXT_WRITE => {
                libc::fwrite(cptr::<c_void>(p[0]), 1, i[0] as usize, ptr::<libc::FILE>(p[2]));
            }
            // SAFETY: the open stream p0
            EE_SCREENS_SEFMX_TEXT_CLOSE => {
                libc::fclose(ptr::<libc::FILE>(p[0]));
            }
            _ => return crate::screens::editor_more_direct::sefmx(op, p, i, f),
        }
    }
    Some(0)
}

/// The texture `GETexture*`'s step `k` of the editor's set-up (`SetFrame(0)`, `SetStageAlphaMode(kStageOpTexture,
/// -1)`, `SetStageColorMode(kStageOpTexture, -1)`, `SetStageMinFilterMode(0, -1)`, `SetStageMagFilterMode(0, -1)`,
/// `SetStageMipFilterMode(kMipFilterNone, -1)`, `SetStageMipMapBias(-1.0f, -1)`,
/// `SetStageTextureAddressingMode(kAddressingWrap, -1)`): each the header's inline call on its Rust texture.
fn texture_setup(texture: usize, k: u32) {
    use ee_render::ge::texobj_tex::{
        ee_ge_tex_set_frame, ee_ge_tex_set_stage, ee_ge_tex_set_stage_bias, EeGeTexStageField as S, EeGeTexture,
    };
    use ee_render::gestate::{GEAddressingMode, GEMipMapFilter, GEStageOperation};
    // SAFETY: a live GETexture (its Rust texture)
    unsafe {
        let t = ee_render::ge::cppobj::counted::<EeGeTexture>(texture);
        let op = GEStageOperation::kStageOpTexture as u32;
        match k {
            0 => ee_ge_tex_set_frame(t, 0),
            1 => ee_ge_tex_set_stage(t, S::AlphaMode, op),
            2 => ee_ge_tex_set_stage(t, S::ColorMode, op),
            3 => ee_ge_tex_set_stage(t, S::MinFilterMode, 0),
            4 => ee_ge_tex_set_stage(t, S::MagFilterMode, 0),
            5 => ee_ge_tex_set_stage(t, S::MipFilterMode, GEMipMapFilter::kMipFilterNone as u32),
            6 => ee_ge_tex_set_stage_bias(t, -1.0),
            _ => ee_ge_tex_set_stage(t, S::TextureAddressingMode, GEAddressingMode::kAddressingWrap as u32),
        }
    }
}

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use crate::gamecpp::editor_actions_host::see_wrap as ee_screenscpp_see_wrap;
    pub(crate) use ee_base::plat_sys::file::imp::PlatFOpen;
    pub(crate) use ee_ui::lle_cpp::gecalls::ee_uicpp_texture_load_ui;
}

/// `new EESEERust(kind)`: a Rust event of `kind` with no object, wrapped.
fn see_new(kind: u32) -> usize {
    let e = crate::screens::editor_whole_ffi::ee_screens_see_new(kind, core::ptr::null_mut());
    sys::ee_screenscpp_see_wrap(e) as usize
}

/// `EEUIShell::Op(control, op, a)`.
fn shell_op(control: usize, op: u32, a: i64) -> i64 {
    // SAFETY: no floats
    unsafe {
        crate::screens::shells_ffi::ee_screens_shell_op_at(control as *const c_void, op, a, 0, core::ptr::null_mut())
    }
}

/// A text's foreground colour set (`GetGEText()->SetFgColor(GEColor(r, g, b))`).
pub(crate) fn text_fg(text: usize, rgb: [f32; 3]) {
    // SAFETY: the live text's foreground colour (red, green, blue)
    unsafe {
        let c = ee_render::ge::smallobj::ee_ge_text_color(ge_text(text), true);
        core::ptr::copy_nonoverlapping(rgb.as_ptr(), c, 3);
    }
}

/// The unit tab's host ops and statements answered in Rust (were `ee_screenscpp_seunx` cases: `EE_SCREENS_SEUN_OP_*`
/// with p0 the tab's control, `EE_SCREENS_SEUNX_*` with p0 the made object's out slot, p1 the object, p2 a second
/// one); None for the C++ host's.
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    use crate::screens::editor_unit::*;
    use crate::screens::shells_unit::*;
    let editor = || crate::screens::editor_form_ffi::editor_rust() as usize;
    // SAFETY: p0 the statement's out slot where named
    let slot = |v: usize| unsafe { *(ptr::<usize>(p[0])) = v };
    let o = p[1] as Cpp;
    unsafe {
        match op {
            // ---- the host ops
            EE_SCREENS_SEUN_OP_SORT_EVENT => {
                slot(see_new(crate::screens::editor_events::EE_SCREENS_SEE_SORT_UNIT_LIST))
            }
            EE_SCREENS_SEUN_OP_REDRAW => {
                let form = direct::with_fields(p[0] as Cpp, |r| r.mForm as usize).unwrap_or(0);
                direct::manager_call(direct::manager_of(form as Cpp), EeUiManagerCall::RedrawAll, 0, 0, 0);
            }
            EE_SCREENS_SEUN_OP_CLEAR_SELECTION => {
                crate::screens::editor_calls::sefm_call(
                    editor(),
                    EE_SCREENS_SEFM_CLEAR_SELECTION,
                    0,
                    0,
                    core::ptr::null(),
                );
            }
            // SAFETY: the live panel and unit
            EE_SCREENS_SEUN_OP_SHOW_UNIT => {
                crate::screens::editor_tabsx::ee_screens_seup_show(ptr::<c_void>(p[0]), ptr::<c_void>(p[1]))
            }
            EE_SCREENS_SEUN_OP_TYPE_MODE => return Some(crate::screens::shells_unit::ee_screens_shell_unit_type_mode()),
            EE_SCREENS_SEUN_OP_LIST_TOP => {
                direct::list_call(p[0] as Cpp, ee_ui::listobj::EeUiListCall::SetScrollValue, 0, 0);
            }
            EE_SCREENS_SEUN_OP_CARGO_CLEAR => {
                shell_op(p[0], EE_SCREENS_SKOP_CARGO_CLEAR, 0);
            }
            EE_SCREENS_SEUN_OP_SELECTED_COUNT => {
                return Some(crate::screens::editor_calls::sefm_selected(editor(), -1) as i32);
            }
            EE_SCREENS_SEUN_OP_LIST_SORT => {
                shell_op(p[0], EE_SCREENS_SKOP_UL_SORT, i[0] as i64);
            }
            EE_SCREENS_SEUN_OP_LIST_EMPTY => {
                shell_op(p[0], EE_SCREENS_SKOP_UL_CLEAR, 0);
            }
            EE_SCREENS_SEUN_OP_LIST_ADD => {
                shell_op(p[0], EE_SCREENS_SKOP_UL_ADD, i[0] as i64);
            }
            EE_SCREENS_SEUN_OP_IN_VIEW => return Some(Ffi.view_contains(f[0], f[1]) as i32),
            // ---- the statements
            EE_SCREENS_SEUNX_BUTTON_TEXTURE => {
                slot(crate::screens::editor_calls::sefm_get(editor(), EE_SCREENS_SEFM_BUTTON_TEXTURE))
            }
            // SAFETY: a live GEBitmap (its Rust bitmap)
            EE_SCREENS_SEUNX_BITMAP_RUST => slot({ ee_render::ge::cppobj::counted::<c_void>(p[1]) } as usize),
            // SAFETY: as above
            EE_SCREENS_SEUNX_BITMAP_SCALE => {
                let b = ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(p[1]);
                ee_render::ge::bmpobj::ee_ge_bmp_set_xy_scale(b, f[0], f[1])
            }
            EE_SCREENS_SEUNX_RADIO_UP_CHECKED => {
                direct::button_call(o, B::RadioSetUpChecked, p[2] as isize, 0);
            }
            EE_SCREENS_SEUNX_RADIO_DOWN_CHECKED => {
                direct::button_call(o, B::RadioSetDownChecked, p[2] as isize, 0);
            }
            EE_SCREENS_SEUNX_RADIO_DOWN_UNCHECKED => {
                direct::button_call(o, B::RadioSetDownUnchecked, p[2] as isize, 0);
            }
            EE_SCREENS_SEUNX_RADIO_UP_UNCHECKED => {
                direct::button_call(o, B::RadioSetUpUnchecked, p[2] as isize, 0);
            }
            EE_SCREENS_SEUNX_RADIO_NO_FOCUS => {
                direct::button_call(o, B::SetFocusedBitmap, 0, 0);
            }
            EE_SCREENS_SEUNX_RADIO_DRAW_OFFSET => {
                direct::button_call_f(o, B::SetBitmapDrawOffset, 0, 0, &mut [0.0; 4]);
            }
            EE_SCREENS_SEUNX_RADIO_TRIGGER => {
                let up = ee_ui::ids::UIControlTriggerID::kControlTriggerButtonUp as isize;
                direct::control_call(o, EeUiControlCall::SetTrigger, up, p[2] as isize);
            }
            EE_SCREENS_SEUNX_RADIO_STRING_ID => fields(o, |r| r.mStringTableID = i[0] as u32),
            EE_SCREENS_SEUNX_ROTATION_STRING => {
                fields(o, |r| r.mStringTableID = ee_base::string_ids::IDS_ROTATE as u32)
            }
            EE_SCREENS_SEUNX_ADD_RADIO | EE_SCREENS_SEUNX_ADD_BUTTON => {
                direct::form_call(o, EeUiFormCall::AddControl, p[2] as isize, i[0] as u32 as isize);
            }
            EE_SCREENS_SEUNX_ADD_SELECT_UNITS | EE_SCREENS_SEUNX_ADD_COMMAND_UNITS => {
                direct::form_call(o, EeUiFormCall::AddControl, p[2] as isize, 0);
            }
            EE_SCREENS_SEUNX_BUTTON_OPAQUE => direct::control_set_bg(o, false, [1.0, 0.0, 0.0, 0.0]),
            EE_SCREENS_SEUNX_BUTTON_TEXT_WHITE => {
                text_fg(direct::button_call(o, B::Text, 0, 0).unwrap_or(0) as usize, [1.0; 3])
            }
            EE_SCREENS_SEUNX_BUTTON_TEXT_TRANSPARENT => {
                let t = direct::button_call(o, B::Text, 0, 0).unwrap_or(0) as usize;
                // SAFETY: the button's live text
                ee_render::ge::smallobj::ee_ge_text_set_transparent(ge_text(t), true)
            }
            EE_SCREENS_SEUNX_TEX_FRAME => texture_setup(p[1], 0),
            EE_SCREENS_SEUNX_TEX_ALPHA => texture_setup(p[1], 1),
            EE_SCREENS_SEUNX_TEX_COLOR => texture_setup(p[1], 2),
            EE_SCREENS_SEUNX_TEX_MIN => texture_setup(p[1], 3),
            EE_SCREENS_SEUNX_TEX_MAG => texture_setup(p[1], 4),
            EE_SCREENS_SEUNX_TEX_MIP => texture_setup(p[1], 5),
            EE_SCREENS_SEUNX_TEX_BIAS => texture_setup(p[1], 6),
            EE_SCREENS_SEUNX_TEX_WRAP => texture_setup(p[1], 7),
            EE_SCREENS_SEUNX_UPGRADE_PANEL => {
                let ids = ptr::<u32>(p[2]);
                // SAFETY: p2 the panel's two words (its id and index), p1 the form
                let panel = { crate::screens::editor_tabsx::ee_screens_seup_new(ids, ids.add(1), ptr::<c_void>(p[1])) };
                slot(panel as usize)
            }
            EE_SCREENS_SEUNX_RELEASE_ACTION => Ffi.action_dereference(p[1]),
            EE_SCREENS_SEUNX_RELEASE_EVENT => Ffi.event_dereference(p[1]),
            // SAFETY: the live panel, freed once
            EE_SCREENS_SEUNX_DELETE_PANEL => crate::screens::editor_tabsx::ee_screens_seup_free(ptr::<c_void>(p[1])),
            EE_SCREENS_SEUNX_CLEAR_GHOSTS => {
                crate::gamecpp::world::ee_gamecpp_world_clear_ghosts(crate::gamecpp::records::g_world() as *mut c_void)
            }
            EE_SCREENS_SEUNX_GAME_VIEW => crate::screens::cpp_direct::set_game_view(f[0], f[1], f[2], f[3]),
            EE_SCREENS_SEUNX_CLEAR_B529066 => set!(gB529066, false),
            EE_SCREENS_SEUNX_CLEAR_FOLLOWING => set!(gCameraFollowing, false),
            EE_SCREENS_SEUNX_CLEAR_B529068 => set!(gB529068, false),
            EE_SCREENS_SEUNX_MINIMAP => return Some(!get!(gMiniMap).is_null() as i32),
            EE_SCREENS_SEUNX_MINIMAP_REFRESH => crate::gamecpp::minimap::refresh_view(get!(gMiniMap)),
            EE_SCREENS_SEUNX_REDRAW_ALL => {
                direct::manager_call(ui_manager(), EeUiManagerCall::RedrawAll, 0, 0, 0);
            }
            EE_SCREENS_SEUNX_ALL_DIRTY => {
                let current = direct::manager_call(ui_manager(), EeUiManagerCall::CurrentForm, 0, 0, 0);
                direct::form_call(current as Cpp, EeUiFormCall::SetAllControlsDirty, 0, 0);
            }
            EE_SCREENS_SEUNX_ROTATION_ANGLE => {
                return Some(shell_op(p[1], EE_SCREENS_SKOP_ROTATION_ANGLE, 0) as u32 as i32);
            }
            EE_SCREENS_SEUNX_TYPE_AT => {
                return Some(shell_op(p[1], EE_SCREENS_SKOP_UL_TYPE_AT, i[0] as u32 as i64) as i32 as i32);
            }
            EE_SCREENS_SEUNX_L_PRESSED => return Some(Ffi.mouse_left_just_pressed() as i32),
            EE_SCREENS_SEUNX_L_RELEASED => return Some(Ffi.mouse_left_just_unpressed() as i32),
            EE_SCREENS_SEUNX_L_DOWN => return Some(Ffi.mouse_left_down() as i32),
            EE_SCREENS_SEUNX_R_PRESSED => return Some(Ffi.mouse_right_just_pressed() as i32),
            EE_SCREENS_SEUNX_R_RELEASED => return Some(Ffi.mouse_right_just_unpressed() as i32),
            EE_SCREENS_SEUNX_GET_UNIT => slot(Ffi.world_unit(i[0] as u32 as u64)),
            EE_SCREENS_SEUNX_PLAYER => slot(crate::gamecpp::records::g_player(i[0] as u32 as usize) as usize),
            _ => return crate::screens::editor_seunx_direct::seunx(op, p, i, f),
        }
    }
    Some(0)
}

/// `new EESEERust(kind, object)`: a Rust event of `kind` on `object`, wrapped.
pub(crate) fn see_on(kind: u32, object: usize) -> usize {
    let e = crate::screens::editor_whole_ffi::ee_screens_see_new(kind, object as *mut c_void);
    sys::ee_screenscpp_see_wrap(e) as usize
}

/// The radio button's label (`GetTextLabel()`).
fn radio_label(radio: Cpp) -> Cpp {
    direct::button_call(radio, B::TextLabel, 0, 0).unwrap_or(0) as Cpp
}

/// The terrain tab's host ops and statements answered in Rust (were `ee_screenscpp_setnx` cases: p0 the control or
/// the made object's out slot, p1 the form, the object or a control, p2 a second one); None for the C++ host's.
pub(crate) fn setnx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_events::{EE_SCREENS_SEE_TERRAIN_COLOR, EE_SCREENS_SEE_TERRAIN_TYPE};
    use crate::screens::editor_setnx::*;
    use crate::screens::editor_terrain::*;
    // SAFETY: p0 the statement's out slot where named
    let slot = |v: usize| unsafe { *(ptr::<usize>(p[0])) = v };
    let o = p[1] as Cpp;
    let selection_changed = ee_ui::ids::UIControlTriggerID::kControlTriggerSelectionChanged as isize;
    let add = |control: usize, group: isize| {
        direct::form_call(p[1] as Cpp, EeUiFormCall::AddControl, control as isize, group);
    };
    unsafe {
        match op {
            // ---- the host ops (p0 the control)
            EE_SCREENS_SETN_OP_ADD => add(p[0], i[0] as u32 as isize),
            EE_SCREENS_SETN_OP_FIRE => {
                direct::control_call(p[0] as Cpp, EeUiControlCall::FireTrigger, selection_changed, 0);
            }
            EE_SCREENS_SETN_OP_DIRTY => set_dirty(p[0] as Cpp),
            // ---- the statements
            EE_SCREENS_SETNX_FONT_HEIGHT => {
                return Some(crate::screens::editor_hosts::font_height(get!(gSeplScreenFont)) as i32);
            }
            EE_SCREENS_SETNX_LABEL_BG => direct::control_set_bg(radio_label(o), false, [0.4, 0.0, 0.0, 0.0]),
            EE_SCREENS_SETNX_LABEL_TRANSPARENT => {
                let t = direct::label_call(radio_label(o), L::Text, 0, 0).unwrap_or(0) as usize;
                // SAFETY: the label's live text
                ee_render::ge::smallobj::ee_ge_text_set_transparent(ge_text(t), true)
            }
            EE_SCREENS_SETNX_LABEL_YELLOW => {
                text_fg(direct::label_call(radio_label(o), L::Text, 0, 0).unwrap_or(0) as usize, [f[0], f[1], f[2]])
            }
            EE_SCREENS_SETNX_RADIO_CONTROL
            | EE_SCREENS_SETNX_TYPE_CONTROL
            | EE_SCREENS_SETNX_COLOR_CONTROL
            | EE_SCREENS_SETNX_UIBITMAP_CONTROL => slot(p[1]),
            EE_SCREENS_SETNX_TYPE_EVENT => slot(see_on(EE_SCREENS_SEE_TERRAIN_TYPE, p[1])),
            EE_SCREENS_SETNX_COLOR_EVENT => slot(see_on(EE_SCREENS_SEE_TERRAIN_COLOR, p[1])),
            EE_SCREENS_SETNX_TYPE_TRIGGER | EE_SCREENS_SETNX_COLOR_TRIGGER => {
                direct::control_call(o, EeUiControlCall::SetTrigger, selection_changed, p[2] as isize);
            }
            EE_SCREENS_SETNX_EVENT_RELEASE => Ffi.event_dereference(p[1]),
            EE_SCREENS_SETNX_TYPE_BG | EE_SCREENS_SETNX_COLOR_BG => {
                direct::control_set_bg(o, false, [0.4, 0.0, 0.0, 0.0])
            }
            EE_SCREENS_SETNX_TYPE_ADD
            | EE_SCREENS_SETNX_COLOR_ADD
            | EE_SCREENS_SETNX_ADD_CONTROL
            | EE_SCREENS_SETNX_UIBITMAP_ADD => add(p[2], 3),
            EE_SCREENS_SETNX_LOAD_PREVIEWS => crate::gamecpp::db_media::ee_gamecpp_db_terrain_previews(true),
            EE_SCREENS_SETNX_RELEASE_PREVIEWS => crate::gamecpp::db_media::ee_gamecpp_db_terrain_previews(false),
            EE_SCREENS_SETNX_PAINT_CENTERED => {
                use crate::screens::shells_paint::EE_SCREENS_SKOP_PAINT_SET_CENTERED;
                shell_op(p[1], EE_SCREENS_SKOP_PAINT_SET_CENTERED, (i[0] != 0) as i64);
            }
            // ---- the text (`sSetnxText`) and the radios made with it
            EE_SCREENS_SETNX_STRING => get_string(i[0] as i64, &SETNX_TEXT),
            EE_SCREENS_SETNX_TEXT => {
                // the text's bytes (NUL-terminated; they live until the next string)
                slot(SETNX_TEXT.lock().unwrap_or_else(|e| e.into_inner()).as_ptr() as usize)
            }
            EE_SCREENS_SETNX_RADIO_ON_HEIGHT => {
                use crate::screens::editor_shells::{bitmap_size, manager_bitmap};
                f[0] = bitmap_size(manager_bitmap(p[1], RADIO_ON)).1;
            }
            EE_SCREENS_SETNX_NEW_RADIO => {
                // the paint type's and the brush group's: i kind, id, index, checked; the kind's arguments at p2
                // SAFETY: p2 the kind's arguments (`EESEArgs`: their count, then each)
                let a = {
                    let n = *(cptr::<i64>(p[2])) as usize;
                    core::slice::from_raw_parts((cptr::<i64>(p[2])).add(1), n).to_vec()
                };
                let ints = [i[1], i[2], i[3]];
                slot(shell_radio(i[0] as u32, &a, ints, p[1], *f, &text_of(&SETNX_TEXT)));
            }
            // ---- the terrain types and terrains (ee_data's tables)
            EE_SCREENS_SETN_OP_TYPE_TABLE | EE_SCREENS_SETNX_TT_GET => slot(terrain_type(i[0]) as usize),
            EE_SCREENS_SETNX_TT_COUNT => {
                return Some(ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::TerrainTypes) as i32)
            }
            EE_SCREENS_SETNX_TT_IN_EDITOR => {
                let t = terrain_type(i[0]);
                // SAFETY: a loaded terrain type's record
                return Some((!t.is_null() && { (*t).mIsInEditor }) as i32);
            }
            EE_SCREENS_SETNX_T_COUNT => return Some(ee_data::db_tables::terrains().len() as i32),
            EE_SCREENS_SETNX_T_IN_EDITOR => {
                let t = terrain(i[0]);
                // SAFETY: a loaded terrain's record
                return Some((!t.is_null() && { (*t).mIsInEditor }) as i32);
            }
            EE_SCREENS_SETNX_TYPE_FIRST_COLOR | EE_SCREENS_SETNX_TYPE_LAST_COLOR => {
                // SAFETY: p1 the composer's array of the in-editor types' records, entry i0
                let t = { &**(p[1] as *const *const ee_data::tables::EeDataTerrainTypeFields).add(i[0] as usize) };
                return Some(if op == EE_SCREENS_SETNX_TYPE_FIRST_COLOR { t.mFirstColor } else { t.mLastColor } as i32);
            }
            // ---- the bitmaps and textures
            EE_SCREENS_SETNX_NEW_BITMAP => slot(Ffi.bitmap_new()),
            EE_SCREENS_SETNX_BITMAP_RELEASE => Ffi.bitmap_dereference(p[1]),
            EE_SCREENS_SETNX_TEXTURE_WIDTH => return Some(crate::screens::obj_direct::texture_size(p[1], false) as i32),
            EE_SCREENS_SETNX_TEXTURE_HEIGHT => return Some(crate::screens::obj_direct::texture_size(p[1], true) as i32),
            _ => return crate::screens::editor_setlb_direct::answer(op, p, i, f),
        }
    }
    Some(0)
}

/// `EETerrainTypeTable::Get(index)`: the terrain type `index`, NULL past the list.
fn terrain_type(index: i32) -> *const ee_data::tables::EeDataTerrainTypeFields {
    use ee_data::tables::{ee_data_list_count, ee_data_list_get, EeDataList};
    let k = index as u32 as usize;
    if k < ee_data_list_count(EeDataList::TerrainTypes) {
        ee_data_list_get(EeDataList::TerrainTypes, k) as *const ee_data::tables::EeDataTerrainTypeFields
    } else {
        core::ptr::null()
    }
}

/// The map tab's statements answered in Rust (were `ee_screenscpp_sempx` cases: p0 the control, p1 the form; a made
/// or found object's handle into i0 and i1); None for the C++ host's.
pub(crate) fn sempx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_tabsx::{
        EE_SCREENS_SEMPX_FILE_COMBO_HELP, EE_SCREENS_SEMPX_FONT_HEIGHT, EE_SCREENS_SEMPX_RADIO_LABEL,
    };
    match op {
        EE_SCREENS_SEMPX_FONT_HEIGHT => {
            Some(crate::screens::editor_hosts::font_height(get!(gSeplScreenFont)) as u32 as i32)
        }
        EE_SCREENS_SEMPX_RADIO_LABEL => Some(out(i, radio_label(p[0] as Cpp) as usize)),
        EE_SCREENS_SEMPX_FILE_COMBO_HELP => {
            let id = ee_base::string_ids::IDS_ELEVATION_FILE_TO_USE_WITH_BLANK as u32;
            fields(p[0] as Cpp, |r| r.mStringTableID = id);
            Some(0)
        }
        _ => sempx_objects(op, p, i).or_else(|| sempx_texts(op, p, i, f)),
    }
}

/// `EETerrainTable::Get(index)`: the loaded terrain `index`, NULL past the table or for an entry with a negative id.
fn terrain(index: i32) -> *const ee_data::tables::EeDataTerrainFields {
    let t = ee_data::db_tables::terrains().at(index as u32 as usize) as *const ee_data::tables::EeDataTerrainFields;
    // SAFETY: a loaded terrain's record (its first base)
    if t.is_null() || unsafe { (*t).mID } < 0 {
        core::ptr::null()
    } else {
        t
    }
}

/// The map tab's statements on the terrains, the generators, the elevation files, its whole actions and its random
/// seed's generator (a `URandomIntegers` is its Rust record: Rust's own); None for the C++ host's.
fn sempx_objects(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_map::EE_SCREENS_SEMP_OP_TERRAIN_COUNT;
    use crate::screens::editor_tabsx::*;
    use crate::screens::editor_whole::{EE_SCREENS_SEW_BLANK_MAP, EE_SCREENS_SEW_RANDOM_MAP};
    use ee_base::random::{ee_urandom_generate_int, EeURandom};
    let t = || terrain(i[0]);
    unsafe {
        match op {
            EE_SCREENS_SEMP_OP_TERRAIN_COUNT => return Some(ee_data::db_tables::terrains().len() as i32),
            EE_SCREENS_SEMPX_TERRAIN_EXISTS => return Some(!t().is_null() as i32),
            // SAFETY (the three): the loaded terrain i0 (the composer asked EXISTS first)
            EE_SCREENS_SEMPX_TERRAIN_IN_EDITOR => return Some({ (*t()).mIsInEditor } as i32),
            EE_SCREENS_SEMPX_TERRAIN_ID => return Some({ (*t()).mID } as i32),
            EE_SCREENS_SEMPX_TERRAIN_NAME => return Some({ (*t()).mNameID } as i32),
            EE_SCREENS_SEMPX_GENERATORS => {
                return Some(crate::gamecpp::with_world_read_lock(ee_sim::rmap::object::ee_rmap_generator_count) as i32);
            }
            EE_SCREENS_SEMPX_PUSH_GENERATOR => {
                let name =
                    crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::generator_text(i[0] as u32, true));
                // SAFETY: owned NUL-terminated CString alive across the push
                crate::screens::editor_shells::ee_screens_sepl_line_push(name.as_ptr());
            }
            EE_SCREENS_SEMPX_ELEVATION_DIRECTORY => {
                let tail = crate::screens::game_cpp::EeScreensShimText::of(b"data\\Scenarios\\Elevation Maps\\");
                crate::screens::fs_direct::spec_set_directory_startup(p[0], tail);
            }
            EE_SCREENS_SEMPX_NEW_PATH => return Some(out(i, Ffi.path_new())),
            EE_SCREENS_SEMPX_PATH_ADD => crate::screens::fs_direct::path_add_directory(p[0], p[2]),
            EE_SCREENS_SEMPX_PATH_RELEASE => Ffi.path_dereference(p[0]),
            EE_SCREENS_SEMPX_BLANK_MAP => {
                Ffi.action_dereference(sea_new(EE_SCREENS_SEW_BLANK_MAP, [i[0], i[1], i[2], 0]))
            }
            EE_SCREENS_SEMPX_RANDOM_MAP => {
                Ffi.action_dereference(sea_new(EE_SCREENS_SEW_RANDOM_MAP, [i[0], i[1], 0, 0]))
            }
            EE_SCREENS_SEMPX_FILE_ENTRIES => {
                shell_op(p[0], crate::screens::shells_files::EE_SCREENS_SKOP_FILE_ENTRIES, 0);
            }
            EE_SCREENS_SEMPX_RANDOM_NEW => {
                // `URandomIntegers()`: seed 0 taken as 1, the generator's constants
                let r = EeURandom { seed: 1, multiplier: 0x343fd, modulus: 0x8000_0000, increment: 0x269ec3 };
                return Some(out(i, Box::into_raw(Box::new(r)) as usize));
            }
            // SAFETY: the generator RANDOM_NEW made
            EE_SCREENS_SEMPX_RANDOM_SEED => (*(ptr::<EeURandom>(p[0]))).seed = ee_base::time::ee_time_get(),
            EE_SCREENS_SEMPX_RANDOM_DRAW => {
                // SAFETY: the generator RANDOM_NEW made
                return Some({ ee_urandom_generate_int(ptr::<EeURandom>(p[0]), 0, 1_000_000) } as i32);
            }
            EE_SCREENS_SEMPX_RANDOM_DELETE => {
                if p[0] != 0 {
                    // SAFETY: the generator RANDOM_NEW made, deleted once
                    drop(Box::from_raw(ptr::<EeURandom>(p[0])));
                }
            }
            _ => return None,
        }
    }
    Some(0)
}

/// The shared maker's statements answered in Rust (were `ee_screenscpp_sepx` cases: p0 the control or the action, p1
/// a label, a control or an event; a made object's handle into i0 and i1); None for the C++ host's.
pub(crate) fn sepx(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    let c = p[0] as Cpp;
    match op {
        EE_SCREENS_SEPX_EVENT_START_EPOCH => {
            return Some(out(i, see_on(crate::screens::editor_events::EE_SCREENS_SEE_START_EPOCH, p[1])));
        }
        EE_SCREENS_SEPX_EVENT_DISPLAY_EPOCH => {
            let e = Ffi.screen_event_new(crate::screens::scenario_editor::EE_SCREENS_SE_DISPLAY_EPOCH);
            return Some(out(i, e));
        }
        EE_SCREENS_SEPX_EVENT_SCREEN => return Some(out(i, Ffi.screen_event_new(i[0] as u32))),
        EE_SCREENS_SEPX_SET_TRIGGER => {
            direct::control_call(c, EeUiControlCall::SetTrigger, i[0] as u32 as isize, p[1] as isize);
        }
        EE_SCREENS_SEPX_EVENT_RELEASE => Ffi.event_dereference(p[1]),
        EE_SCREENS_SEPX_POST_ACTION => crate::screens::actions_ffi::ee_screens_actions_post(ptr::<c_void>(p[0])),
        EE_SCREENS_SEPX_ACTION_RELEASE => Ffi.action_dereference(p[0]),
        EE_SCREENS_SEPX_MINIMAP => return Some(!get!(gMiniMap).is_null() as i32),
        EE_SCREENS_SEPX_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(get!(gMiniMap)),
        EE_SCREENS_SEPX_FONT_HEIGHT => {
            let font = crate::screens::editor_shells::sepl_font(i[0] as u32);
            return Some(crate::screens::editor_hosts::font_height(font as *mut c_void) as i32);
        }
        EE_SCREENS_SEPX_SCREEN_FONT => return Some(out(i, get!(gSeplScreenFont) as usize)),
        EE_SCREENS_SEPX_SET_SCREEN_FONT => set!(gSeplScreenFont, ptr::<c_void>(p[0])),
        EE_SCREENS_SEPX_BRUSH_SIZE => {
            return Some(shell_op(p[0], crate::screens::shells::EE_SCREENS_SKOP_BRUSH_SIZE, 0) as i32);
        }
        EE_SCREENS_SEPX_CIV_COUNT => return Some(ee_sim::tech::civ::ee_tech_civ_civilization_count() as i32),
        _ => return None,
    }
    Some(0)
}

/// The upgrade panel's statements answered in Rust (were `ee_screenscpp_seupx` cases: p0 the box, the layout's
/// owner or a control, p1 the form or a control, p2 the layout or a control): its status box (an
/// `EEUIFMGStatusBox` is its Rust record) and layout (a `UILayoutUtility` is its `EeUiLayout`) are Rust's own, the
/// controls are deleted by their kind; None for the C++ host's (the makers, the box's fill).
pub(crate) fn seupx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_tabsx::*;
    use crate::screens::main_form_fields::EeScreensStatusBoxFields as BoxFields;
    use crate::screens::main_form_fields::{ee_screens_status_box_init, ee_screens_status_box_set_controls};
    use ee_ui::layout::{Edge, Layout};
    let status = || ptr::<BoxFields>(p[0]);
    let layout = || ptr::<Layout>(p[2]);
    // `SetLeft(0, f0)`, `SetRight(0, f0)`, `SetTop(3, f0)`, `SetBottom(3, f0)`: an edge's offset type and offset
    let edge = |e: Edge, f: &[f32; 4]| {
        // SAFETY: the layout NEW_LAYOUT made
        let l = unsafe { &mut *layout() };
        let (o, k, kind) = match e {
            Edge::Left => (&mut l.left_offset, &mut l.left_type, 0),
            Edge::Right => (&mut l.right_offset, &mut l.right_type, 0),
            Edge::Top => (&mut l.top_offset, &mut l.top_type, 3),
            Edge::Bottom => (&mut l.bottom_offset, &mut l.bottom_type, 3),
        };
        *o = f[0];
        *k = kind;
    };
    let rect = |c: usize| direct::with_fields(c as Cpp, |r| r.mRectangle).unwrap_or_default();
    unsafe {
        match op {
            EE_SCREENS_SEUPX_NEW_BOX => {
                let b = Box::into_raw(Box::new(core::mem::MaybeUninit::<BoxFields>::uninit())) as *mut BoxFields;
                // SAFETY: the new record, written whole
                ee_screens_status_box_init(b, ptr::<c_void>(p[1]));
                return Some(out(i, b as usize));
            }
            EE_SCREENS_SEUPX_DELETE_BOX => {
                if p[0] != 0 {
                    // SAFETY: the box NEW_BOX made, deleted once
                    drop(Box::from_raw(status()));
                }
            }
            // SAFETY (the five): the live box's record
            EE_SCREENS_SEUPX_BOX_PORTRAIT => (*status()).mC8C = ptr::<c_void>(p[1]),
            EE_SCREENS_SEUPX_BOX_NAME => (*status()).mC90 = ptr::<c_void>(p[1]),
            EE_SCREENS_SEUPX_BOX_LEFT_BAR => (*status()).mC84 = ptr::<c_void>(p[1]),
            EE_SCREENS_SEUPX_BOX_MIDDLE_BAR => (*status()).mC88 = ptr::<c_void>(p[1]),
            EE_SCREENS_SEUPX_BOX_ARMOR => (*status()).mC98 = ptr::<c_void>(p[1]),
            EE_SCREENS_SEUPX_BOX_ROW => {
                // SAFETY: the live box; the row's two controls
                ee_screens_status_box_set_controls(
                    status(),
                    i[2] as i32 as i64,
                    ptr::<c_void>(p[1]),
                    ptr::<c_void>(p[2]),
                );
            }
            // `new UILayoutUtility` (its constructor's state)
            EE_SCREENS_SEUPX_NEW_LAYOUT => return Some(out(i, Box::into_raw(Box::new(Layout::default())) as usize)),
            EE_SCREENS_SEUPX_LAYOUT_LEFT => edge(Edge::Left, f),
            EE_SCREENS_SEUPX_LAYOUT_RIGHT => edge(Edge::Right, f),
            EE_SCREENS_SEUPX_LAYOUT_TOP => edge(Edge::Top, f),
            EE_SCREENS_SEUPX_LAYOUT_BOTTOM => edge(Edge::Bottom, f),
            EE_SCREENS_SEUPX_LAYOUT_CALCULATE => {
                // `CalculateRectangle(form->GetRectangle(), *(GERectangle*)f, false)`
                let parent =
                    direct::form_call(p[1] as Cpp, EeUiFormCall::Rectangle, 0, 0) as *const ee_ui::rect::UiRect;
                // SAFETY: the layout; the live form's rectangle; the four floats are a GERectangle
                *(f.as_mut_ptr() as *mut ee_ui::rect::UiRect) = (*layout()).calculate(&*parent, false);
            }
            EE_SCREENS_SEUPX_LAYOUT_DELETE => {
                if p[2] != 0 {
                    // SAFETY: the layout NEW_LAYOUT made, deleted once
                    drop(Box::from_raw(layout()));
                }
            }
            // `new UITextLabel(text, gFontTahoma12, i0, rect, form, 0, i1, 0)`: the name and row labels (empty, at
            // GERectangle(GE2DPoint(f0, f1), f2, f3)), the armour label (gSefxText, at (156, 634, 240, 650))
            EE_SCREENS_SEUPX_NEW_NAME_LABEL | EE_SCREENS_SEUPX_NEW_ROW_LABEL | EE_SCREENS_SEUPX_NEW_ARMOR_LABEL => {
                use crate::screens::editor_shells::{args, sized, toolkit};
                let (r, text) = if op == EE_SCREENS_SEUPX_NEW_ARMOR_LABEL {
                    ([156.0, 634.0, 240.0, 650.0], text_of(&SEFX_TEXT))
                } else {
                    (sized(f[0], f[1], f[2], f[3]), Vec::new())
                };
                let mut m = args(i[0] as u32, p[1], i[1] as u32, 0, r);
                m.font = get!(gFontTahoma12) as isize;
                let t = &text[..text.len().saturating_sub(1)];
                return Some(out(i, toolkit(ee_ui::tableobj::EeUiTableKind::TextLabel, &m, Some(t))));
            }
            EE_SCREENS_SEUPX_NEW_PORTRAIT => {
                let r = ee_ui::rect::UiRect::new(f[0], f[1], f[2], f[3]);
                return Some(out(i, crate::screens::ui_make::make_portrait(p[1], r, i[0] as u32, i[1] as u32, false)));
            }
            EE_SCREENS_SEUPX_NEW_BAR => {
                let r = ee_ui::rect::UiRect::new(f[0], f[1], f[2], f[3]);
                return Some(out(
                    i,
                    crate::screens::ui_make::make_status_bar(i[0] as u32, i[1] as u32, r, p[1], true, true, false),
                ));
            }
            EE_SCREENS_SEUPX_NEW_ATTRIBUTE => {
                let r = ee_ui::rect::UiRect::new(f[0], f[1], f[2], f[3]);
                return Some(out(
                    i,
                    crate::screens::ui_make::make_attribute(
                        get!(gFontTahoma10) as usize,
                        p[1],
                        r,
                        i[1] as u32,
                        i[0] as u32,
                        [0.0, 0.0, 0.0],
                        true,
                        0,
                    ),
                ));
            }
            EE_SCREENS_SEUPX_PORTRAIT_RIGHT => f[0] = rect(p[0]).right,
            EE_SCREENS_SEUPX_PORTRAIT_TOP => f[0] = rect(p[0]).top,
            EE_SCREENS_SEUPX_DELETE_PORTRAIT
            | EE_SCREENS_SEUPX_DELETE_LABEL
            | EE_SCREENS_SEUPX_DELETE_BAR
            | EE_SCREENS_SEUPX_DELETE_ATTRIBUTE => Ffi.control_delete(p[0]),
            _ => return None,
        }
    }
    Some(0)
}

// ---- the editor statement hosts' texts (once `gSefxText`, the form's and its tabs', and the terrain tab's
// `sSetnxText`): NUL-terminated

/// `gSefxText`.
static SEFX_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// `sSetnxText`.
static SETNX_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// The manager's radio-on bitmap (`GetRadioOn()`, `EeUiManagerCall::Bitmap` 19).
const RADIO_ON: isize = 19;

/// The text, NUL-terminated (an empty one before its first string).
fn text_of(text: &Mutex<Vec<u8>>) -> Vec<u8> {
    let t = text.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if t.is_empty() {
        vec![0]
    } else {
        t
    }
}

/// `gResource->GetString(id, text)`: the language string (at most 4,499 bytes); a missing one leaves the text and
/// records the native error, as `UResourceFile::GetString`.
fn get_string(id: i64, text: &Mutex<Vec<u8>>) {
    match ee_base::util::strings::resource_string_for_get(id as u16) {
        Some(t) => *text.lock().unwrap_or_else(|e| e.into_inner()) = t,
        None => {
            ee_base::error::ee_error_record_native(1814);
        }
    }
}

/// The button's `SetText(text, font)` (`text` NUL-terminated).
fn button_text(button: usize, text: &[u8], font: usize) {
    let mut s = EeUWideStringObj::from_bytes(&text[..text.len().saturating_sub(1)]);
    let t = core::ptr::from_ref(&s) as isize;
    direct::button_call(button as Cpp, ee_ui::buttonobj::EeUiButtonCall::SetText, t, font as isize);
    // SAFETY: the temporary, freed once (the button copied it)
    unsafe { s.free() };
}

/// `new EEUIShellRadio(kind, a, id, text, gSeplScreenFont, GERectangle(r), form, index, 0, false, checked, false)`
/// (`ints`: id, index, checked; `text` NUL-terminated).
fn shell_radio(kind: u32, a: &[i64], ints: [i32; 3], form: usize, r: [f32; 4], text: &[u8]) -> usize {
    use crate::screens::editor_shells::{args, shell, RADIO};
    let mut m = args(ints[0] as u32, form, ints[1] as u32, 0, r);
    m.font = get!(gSeplScreenFont) as isize;
    (m.flag_a, m.flag_b, m.flag_c) = (false, ints[2] != 0, false);
    shell(RADIO, kind, a, &m, &text[..text.len().saturating_sub(1)], &[])
}

/// `gSefxText`'s bytes (NUL-terminated; they live until its next string): the editor's exit question
/// (`EE_SCREENS_SEFMX_SEX + EE_SCREENS_SEX_ASK_EXIT`, the C++'s).
pub fn ee_screens_sefx_text() -> *const c_char {
    let mut t = SEFX_TEXT.lock().unwrap_or_else(|e| e.into_inner());
    if t.is_empty() {
        t.push(0);
    }
    t.as_ptr().cast::<c_char>()
}

/// The map tab's statements on the text (`gSefxText`): the map sizes' names (the rules'), the pending lines, the
/// kind radio, the button's text, the radio-on bitmap's height; None for the C++ host's.
fn sempx_texts(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_tabsx::*;
    match op {
        EE_SCREENS_SEMPX_MAP_SIZES => return Some(ee_data::ffi::game_rules().game_options.map_sizes.len() as i32),
        EE_SCREENS_SEMPX_MAP_SIZE_NAME => {
            let name_id = ee_data::ffi::game_rules().game_options.map_sizes[i[0] as usize].name_id as i64;
            get_string(name_id, &SEFX_TEXT);
        }
        EE_SCREENS_SEMPX_PUSH_TEXT => {
            let t = text_of(&SEFX_TEXT);
            // SAFETY: a NUL-terminated text
            unsafe { crate::screens::editor_shells::ee_screens_sepl_line_push(t.as_ptr().cast::<c_char>()) };
        }
        EE_SCREENS_SEMPX_NEW_RADIO => {
            // 100 x f2 (whole) at (f0, f1)
            let r = crate::screens::editor_shells::sized(f[0], f[1], 100.0, f[2] as u32 as f32);
            let kind = crate::screens::shells_editor::EE_SCREENS_SK_MAP_RADIO;
            return Some(out(i, shell_radio(kind, &[], [i[0], i[2], i[3]], p[1], r, &text_of(&SEFX_TEXT))));
        }
        EE_SCREENS_SEMPX_BUTTON_TEXT => button_text(p[0], &text_of(&SEFX_TEXT), get!(gSeplScreenFont) as usize),
        EE_SCREENS_SEMPX_RADIO_HEIGHT => {
            use crate::screens::editor_shells::{bitmap_size, manager_bitmap};
            return Some(bitmap_size(manager_bitmap(p[1], RADIO_ON)).1 as u32 as i32);
        }
        _ => return None,
    }
    Some(0)
}
