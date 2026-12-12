//! HUD adapters for form actions, localized strings, and cursor state.
//! The viewport comes from the renderer, including before the first view is registered.

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use core::ffi::{c_char, c_void};

use super::world_form;
use ee_base::ustring::ee_uwstring_assign_text;

use crate::screens::main_form::*;

// ------------------------------------------------------------------------------------------------ the strings

/// A C++ `UWideString` in place: its Rust-owned record's pointer (lle/UWideString.h; User Interface.cpp asserts
/// `sizeof(UWideString) == sizeof(void*)`).
pub(crate) type CppWide = ee_base::ustring::EeUWideStringObj;

/// The bytes of the string at `w` (its characters' bytes, no NUL; none for NULL).
///
/// # Safety
/// `w` is NULL or a live `UWideString`.
pub(crate) unsafe fn wide_bytes(w: *const CppWide) -> Vec<u8> {
    if w.is_null() {
        return Vec::new();
    }
    // SAFETY: the contract: the buffer holds a NUL-terminated string
    unsafe { (&*w).bytes().to_vec() }
}

/// `*w = text` (`UWideString::operator=(const char*)`, the text cut at its first NUL).
///
/// # Safety
/// `w` is a live `UWideString`.
pub(crate) unsafe fn wide_assign(w: *mut CppWide, text: &[u8]) {
    let t = ee_base::plat_ui::font::c_terminated(text);
    // SAFETY: the contract; the text is NUL-terminated
    unsafe { ee_uwstring_assign_text((*w).rec, t.as_ptr().cast::<c_char>()) }
}

/// `UResourceFile::GetString(id, out)`'s text: the language string `(uint16_t)id`, cut to 4,499 bytes; `None`
/// when the table has none (the C++'s error path, which records a native error and leaves `out` alone).
pub(crate) fn resource_string(id: i64) -> Option<&'static [u8]> {
    let s = ee_base::util::strings::resource_string(id as u16)?.as_bytes();
    Some(&s[..s.len().min(4499)])
}

/// C's `atoi` on the bytes: leading white space, a sign, the digits (wrapping as the 32-bit `int` the CRT's
/// accumulates in).
pub(crate) fn atoi(text: &[u8]) -> i32 {
    let mut i = 0;
    while i < text.len() && matches!(text[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let negative = i < text.len() && text[i] == b'-';
    if i < text.len() && (text[i] == b'-' || text[i] == b'+') {
        i += 1;
    }
    let mut value: i32 = 0;
    while i < text.len() && text[i].is_ascii_digit() {
        value = value.wrapping_mul(10).wrapping_add((text[i] - b'0') as i32);
        i += 1;
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

// ---------------------------------------------------------------------------------------- the main game form

/// The main game form's transient call record. The form is first, followed by the picked
/// unit and the arguments for dialog, placement and command operations.
#[repr(C)]
#[allow(non_snake_case)]
#[derive(Default)]
pub struct EeScreensFormCallObjects {
    pub mForm: *mut c_void,
    pub mPicked: *mut c_void,
    pub mMessage: *const c_void,
    pub mNode: Option<ee_sim::ids::TechNodeId>,
    pub mUnit: *mut c_void,
    pub mCaster: *mut c_void,
    pub mCalamity: *mut c_void,
    pub mOldMedia: *mut c_void,
    pub mMedia: *mut c_void,
    pub mFirst: *mut c_void,
    pub mTile: *mut c_void,
    pub mWall: *mut c_void,
    pub mGate: *mut c_void,
}

/// The whole call record (`EEUIFMGFormCall`): the objects and the held text.
#[repr(C)]
pub(crate) struct FormCallHead {
    pub(crate) o: EeScreensFormCallObjects,
    pub(crate) text: CppWide,
}

/// The call's picked unit and first selected unit (`mPicked`, `mFirst`).
///
/// # Safety
/// `call` is the host's live call record.
pub(crate) unsafe fn picked_and_first(call: *const FormCallHead) -> (u64, u64) {
    // SAFETY: the contract
    unsafe { ((*call).o.mPicked as u64, (*call).o.mFirst as u64) }
}

/// The main game form's host ops on the toolkit, its call's strings and the language strings (`call` the host's
/// call record), each its C++ case's call.
///
/// # Safety
/// `call` is the host's live call record.
pub(crate) unsafe fn main_form(
    call: *mut FormCallHead,
    op: u32,
    a: i64,
    b: i64,
    io: &mut EeScreensMainFormIo,
) -> Option<i64> {
    // SAFETY: the contract (the record's members are reached through the pointer, never held across a call)
    let form = unsafe { (*call).o.mForm };
    let text = || unsafe { wide_bytes(&(*call).text) };
    let set_text = |t: &[u8]| unsafe { wide_assign(&mut (*call).text, t) };
    Some(match op {
        // ---- the viewport's view rectangle (ee_gfx input_views.rs: gViewport; zeros before the graphics made it)
        #[cfg(test)]
        EE_SCREENS_MF_OP_VIEW_RECT => {
            let v = ee_render::gfx::input_views::main_viewport().map(|v| v.view_rectangle).unwrap_or_default();
            io.f[..4].copy_from_slice(&[v.left, v.top, v.right, v.bottom]);
            0
        }
        // ---- the chat log's entries (EEUIECLEFormManager::GetEntryCount: chat_log_ffi.rs; absent from a test build)
        #[cfg(not(test))]
        EE_SCREENS_MF_OP_LOG_ENTRIES => crate::screens::chat_log_ffi::ee_screens_chat_log_count() as i64,
        EE_SCREENS_MF_OP_TEXT_SET => {
            // SAFETY: the Rust caller's `a` bytes at `b`
            let bytes = unsafe { core::slice::from_raw_parts(b as *const u8, a.max(0) as usize) };
            set_text(bytes);
            0
        }
        EE_SCREENS_MF_OP_TEXT_GET => {
            let t = text();
            if b != 0 {
                let n = t.len().min(a.max(0) as usize);
                // SAFETY: the Rust caller's buffer of `a` bytes at `b`
                unsafe { core::ptr::copy_nonoverlapping(t.as_ptr(), b as *mut u8, n) };
            }
            t.len() as i64
        }
        EE_SCREENS_MF_OP_TEXT_STRING => {
            set_text(resource_string(a)?);
            0
        }
        #[cfg(not(test))]
        EE_SCREENS_MF_OP_CHAT_SHADOW => {
            crate::iced_ui::hud_model::set_chat_offset(b as i32);
            1
        }
        // ---- the labels
        EE_SCREENS_MF_OP_LABEL_INT => crate::iced_ui::hud_model::resource_count(a as u32) as i64,
        EE_SCREENS_MF_OP_LABEL_SET_LONG => {
            crate::iced_ui::hud_model::record_label(a as u32, (b as i32).to_string().as_bytes());
            0
        }
        EE_SCREENS_MF_OP_LABEL_DIFFERS => crate::iced_ui::hud_model::label_changed(a as u32, &text()) as i64,
        EE_SCREENS_MF_OP_LABEL_SET_TEXT => {
            crate::iced_ui::hud_model::record_label(a as u32, &text());
            0
        }
        EE_SCREENS_MF_OP_STATUS_TEXT => {
            crate::iced_ui::hud_model::record_label(EE_SCREENS_MF_CTL_TITLE as u32, &text());
            0
        }
        // ---- the dialog message's scrolling text and portrait
        EE_SCREENS_MF_OP_INFO_HAS_TEXT => {
            (!form.is_null() && crate::iced_ui::hud_model::has_control(EE_SCREENS_MF_CTL_DIALOG_MESSAGE as u32)) as i64
        }
        EE_SCREENS_MF_OP_INFO_HAS_PORTRAIT => {
            (!form.is_null() && crate::iced_ui::hud_model::has_control(EE_SCREENS_MF_CTL_DIALOG_PORTRAIT as u32)) as i64
        }
        EE_SCREENS_MF_OP_INFO_SCROLL => {
            crate::iced_ui::hud_model::dialog::start(a as u32, b as u32);
            0
        }
        EE_SCREENS_MF_OP_INFO_RECT => {
            let r = crate::iced_ui::hud_model::dialog::rect();
            io.f[0] = r[3];
            io.f[1] = r[1];
            0
        }
        EE_SCREENS_MF_OP_INFO_STOP => {
            crate::iced_ui::hud_model::dialog::stop();
            0
        }
        EE_SCREENS_MF_OP_INFO_PAUSE => {
            crate::iced_ui::hud_model::dialog::set_paused(a != 0);
            0
        }
        // ---- the form
        EE_SCREENS_MF_OP_MOUSE_CAPTURED | crate::screens::mouse_modes::EE_SCREENS_MF_OP_MD_CAPTURED => {
            i64::from(crate::iced_ui::hud_model::world_capture())
        }
        #[cfg(test)]
        EE_SCREENS_MF_OP_ADD_DIRTY => 0,
        EE_SCREENS_MF_OP_ENTITY_GROUP => {
            crate::iced_ui::hud_model::record_group(a as u32, b != 0);
            0
        }
        EE_SCREENS_MF_OP_HOT_KEY_GROUP => {
            #[cfg(not(test))]
            super::ui14a_direct::Shortcuts(form.cast()).enable(a as usize, b != 0);
            0
        }
        EE_SCREENS_MF_OP_FORCE_UI_UPDATE => {
            super::world_stack::request_input_update();
            0
        }
        EE_SCREENS_MF_OP_BACKGROUND => {
            crate::iced_ui::hud_model::record_background(a as u32, b != 0);
            0
        }
        EE_SCREENS_MF_OP_ALL_DIRTY | EE_SCREENS_MF_OP_REDRAW_ALL => {
            crate::frame::request_redraw();
            0
        }
        EE_SCREENS_MF_OP_FORM_VISIBLE => super::world_stack::is_visible(form) as i64,
        EE_SCREENS_MF_OP_BASE_COPY_DATA => 0,
        #[cfg(not(test))]
        EE_SCREENS_MF_OP_BASE if a == EE_SCREENS_MF_BASE_UPDATE_MOUSE && crate::iced_ui::hud_model::world_capture() => {
            if crate::iced_ui::hud_model::world_selection().active() {
                crate::screens::ui14a_direct::update_selection(form, false);
            } else {
                crate::screens::ui14a_direct::update_command(form, false);
            }
            0
        }
        #[cfg(not(test))]
        EE_SCREENS_MF_OP_BASE if a == EE_SCREENS_MF_BASE_UPDATE_MOUSE => {
            crate::screens::camera_ffi::pointer(super::camera::View::Game);
            0
        }
        EE_SCREENS_MF_OP_BASE if a == EE_SCREENS_MF_BASE_UPDATE_KEYBOARD => {
            #[cfg(not(test))]
            super::hud_shortcuts::live::Owner::Hud(super::ui14a_direct::Shortcuts(form.cast())).dispatch();
            0
        }
        EE_SCREENS_MF_OP_BASE => {
            #[cfg(not(test))]
            if matches!(a, EE_SCREENS_MF_BASE_CLOSE | EE_SCREENS_MF_BASE_DEACTIVATE) {
                crate::screens::ui14a_direct::cancel_selection();
                crate::screens::ui14a_direct::cancel_command();
            }
            if let Some(state) = world_form::get(form) {
                match a {
                    EE_SCREENS_MF_BASE_ACTIVATE => state.activate(),
                    EE_SCREENS_MF_BASE_OPEN => state.open(),
                    EE_SCREENS_MF_BASE_CLOSE | EE_SCREENS_MF_BASE_DEACTIVATE => {}
                    _ => return None,
                }
            }
            0
        }
        _ => return None,
    })
}

// ------------------------------------------------------------------------------------------ the command buttons

/// Resolve command sprites and queue bindings by form slot, including the first
/// refresh before the new selection has published any icons.
pub(crate) fn main_group(op: u32, a: i64, b: i64) -> Option<i64> {
    use crate::screens::main_group::*;
    match op {
        EE_SCREENS_MGR_OP_COPY_BITMAPS => {
            crate::iced_ui::hud_model::copy_command_sprites(a as u32, b as u32);
            Some(0)
        }
        EE_SCREENS_MGR_OP_RESET_COUNT | EE_SCREENS_MGR_OP_ADD_COUNT | EE_SCREENS_MGR_OP_BUTTON_TECH => {
            Some(crate::iced_ui::hud_model::command_queue(a as u32, op, b as i32))
        }
        _ => None,
    }
}

// --------------------------------------------------------------------------------------------- the status box

/// The head of the status box's call record (`EEUIFMGStatusBoxCall`, EEUIFMGStatusBox.cpp, which asserts it): the
/// record's pointers (the box first: its record), the held text.
#[repr(C)]
pub(crate) struct BoxCallHead {
    pub(crate) o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects,
    pub(crate) text: CppWide,
}

/// The status box's host ops (`ee_screenscpp_status_box`, `EE_SCREENS_BOX_OP_*`) on its record, its controls'
/// toolkit objects, the held text and the world's views.
///
/// # Safety
/// `call` is the host's live call record.
pub(crate) unsafe fn status_box(call: *mut BoxCallHead, op: u32, a: i64, b: i64, c: i64) -> Option<i64> {
    use crate::screens::status_box::*;
    // SAFETY: the contract
    let rec = unsafe { (*call).o.mBox as *mut crate::screens::main_form_fields::EeScreensStatusBoxFields };
    let set_text = |t: &[u8]| unsafe { wide_assign(&mut (*call).text, t) };
    if op == EE_SCREENS_BOX_OP_FORMAT {
        let (b, c) = (b as i32, c as i32);
        set_text(
            match a {
                EE_SCREENS_BOX_FMT_PAIR => format!("{b}/{c}"),
                EE_SCREENS_BOX_FMT_BONUS => format!("+ {b}"),
                EE_SCREENS_BOX_FMT_SUM => format!("{b}+{c}"),
                EE_SCREENS_BOX_FMT_ONE => format!("{b}"),
                _ => String::new(),
            }
            .as_bytes(),
        );
        return Some(0);
    }
    if op == EE_SCREENS_BOX_OP_IN_CINEMATIC {
        // SAFETY: the UI thread holds the world's lock over the box's update
        let t = crate::gamecpp::records::world_read();
        return Some(ee_sim::world::WorldView::global(&t).is_some_and(|w| w.in_cinematic()) as i64);
    }
    if rec.is_null() {
        return None;
    }
    // SAFETY: the live box's record, read afresh for each op (no reference across a call out)
    Some(match op {
        EE_SCREENS_BOX_OP_GET => unsafe {
            match a {
                EE_SCREENS_BOX_FIELD_COUNT => (*rec).mAttributeCount as i64,
                EE_SCREENS_BOX_FIELD_ARMOR_COUNT => (*rec).mArmorAttributeCount as i64,
                EE_SCREENS_BOX_FIELD_RESOURCE_SHOWN => (*rec).mIsResourceShown as i64,
                _ => *(*rec).mAttributes.get((a - EE_SCREENS_BOX_FIELD_ATTRIBUTES) as usize)? as i64,
            }
        },
        EE_SCREENS_BOX_OP_SET => unsafe {
            match a {
                EE_SCREENS_BOX_FIELD_COUNT => (*rec).mAttributeCount = b as i32,
                EE_SCREENS_BOX_FIELD_ARMOR_COUNT => (*rec).mArmorAttributeCount = b as i32,
                EE_SCREENS_BOX_FIELD_RESOURCE_SHOWN => (*rec).mIsResourceShown = b != 0,
                _ => *(*rec).mAttributes.get_mut((a - EE_SCREENS_BOX_FIELD_ATTRIBUTES) as usize)? = b as i32,
            }
            0
        },
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------- the main game form's events

/// The main game form's events' ops of the screens' host (`EEScreensMainGameCall`, main_game.rs
/// `EE_SCREENS_GAME_MG_*`) on the form's record (`EeScreensMainFormFields`) and its controls: `form` the event's
/// form (the main game form).
pub(crate) fn main_game(form: *mut c_void, op: u32, a: u32) -> Option<u32> {
    use crate::screens::main_game::*;
    let field = |f: &mut dyn FnMut(&mut crate::screens::main_form_fields::EeScreensMainFormFields) -> u32| {
        let rec = crate::screens::main_form_fields::record(form)?;
        // SAFETY: the live form's record; no call out while the reference lives
        Some(f(unsafe { &mut *rec }))
    };
    match op {
        EE_SCREENS_GAME_MG_UI_STATE => field(&mut |r| r.mUIState as u32),
        EE_SCREENS_GAME_MG_CURSOR_LOCK => field(&mut |r| {
            r.mIsCursorLocked = a != 0;
            0
        }),
        EE_SCREENS_GAME_MG_CURRENT_GROUP => field(&mut |r| {
            r.mCurrentGroup = a as u32;
            0
        }),
        EE_SCREENS_GAME_MG_DIALOG_SHOWN => {
            let shown = crate::iced_ui::hud_model::dialog::shown();
            // SAFETY: the UI thread holds the world over its events
            let t = crate::gamecpp::records::world_read();
            Some((shown || ee_sim::world::WorldView::global(&t).is_some_and(|w| w.in_cinematic())) as u32)
        }
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------ the cursor

/// Local player, selection and target for one cursor update.
pub struct EeScreensCursorRead {
    pub(crate) player: *mut c_void,
    pub(crate) group: *mut c_void,
    pub(crate) first: *mut c_void,
    pub(crate) target: *mut c_void,
}

impl EeScreensCursorRead {
    /// The reads of one `UpdateCursorKind`: the local player, its selected group and the group's first
    /// unit (no target yet).
    pub(crate) fn new(player: *mut c_void, group: *mut c_void, first: *mut c_void) -> Self {
        Self { player, group, first, target: core::ptr::null_mut() }
    }
}

/// The cursor's world reads (`ee_screenscpp_cursor`, `EE_SCREENS_CURSOR_OP_*`) on the world's views: the first
/// selected unit's, the target's (the picked `mTarget`), the selection's unit `a` and its cargo `b`; positions and
/// ranges into `f`. The tests that are a unit's or class's method (gathering, healing, converting, attacking a
/// class, the protection, the aim) stay the C++'s.
///
/// # Safety
/// `read` is the host's live read state; its units are live (the UI thread holds the world).
pub(crate) unsafe fn cursor(
    read: *const EeScreensCursorRead,
    op: u32,
    a: u32,
    b: u32,
    f: &mut [f32; 3],
) -> Option<i32> {
    use crate::screens::cursor::*;
    use ee_sim::world::{GroupView, PlayerView, UnitView};
    // SAFETY: the UI thread holds the world's read or write lock over the cursor's update
    let t = crate::gamecpp::records::world_read();
    // SAFETY: the contract
    let (player, group, first, target) = unsafe { ((*read).player, (*read).group, (*read).first, (*read).target) };
    let unit = |h: *mut c_void| crate::gamecpp::records::arena_unit_view(&t, h as u64);
    let selected = || {
        let g = GroupView::of(&t, group as u64)?;
        unit(g.unit_handle(a as usize) as *mut c_void)
    };
    let cargo = || selected()?.complex_unit()?.cargo(b as usize);
    let target = || unit(target);
    let class_flag = |u: Option<UnitView<'_>>, k: fn(&ee_sim::world::ClassView<'_>) -> bool| {
        u.and_then(|u| u.class()).is_some_and(|c| k(&c)) as i32
    };
    let attack =
        |u: Option<UnitView<'_>>| u.and_then(|u| u.stats()).is_some_and(|s| s.upgrade().fields.mAttack > 0.0) as i32;
    let kind_flags =
        |u: Option<UnitView<'_>>| u.and_then(|u| u.class()).map_or(0, |c| c.unit_class().fields.mKindFlags);
    let position = |u: Option<UnitView<'_>>, f: &mut [f32; 3]| {
        *f = u.map_or([0.0; 3], |u| u.location());
        0
    };
    let min_range = |u: Option<UnitView<'_>>, f: &mut [f32; 3]| {
        f[0] = u.and_then(|u| u.class()).map_or(0.0, |c| c.unit_class().fields.mMinRange);
        0
    };
    Some(match op {
        EE_SCREENS_CURSOR_OP_FIRST => match unit(first) {
            None => 0,
            Some(u) if u.hit_points() > 0 => 1,
            Some(_) => 2,
        },
        EE_SCREENS_CURSOR_OP_FIRST_MEDIC => class_flag(unit(first), |c| c.unit_class().fields.mIsMedic),
        EE_SCREENS_CURSOR_OP_T_KIND => kind_flags(target()),
        EE_SCREENS_CURSOR_OP_T_OWNER => {
            let owner = target().and_then(|u| u.player());
            if owner.as_ref().map_or(0, |p| p.handle()) == player as u64 {
                0
            } else {
                let me = { PlayerView::of(&t, player as u64) };
                let id = owner.map_or(0, |p| p.id()) as usize;
                if me.is_some_and(|p| p.enemy(id) != 0) {
                    1
                } else {
                    2
                }
            }
        }
        EE_SCREENS_CURSOR_OP_T_HP => target().map_or(0, |u| u.hit_points() as i32 as i32),
        EE_SCREENS_CURSOR_OP_T_MAX_HP => {
            target().and_then(|u| u.stats()).map_or(0, |s| s.max_hit_points() as i32 as i32)
        }
        EE_SCREENS_CURSOR_OP_T_ATTACK => attack(target()),
        EE_SCREENS_CURSOR_OP_T_TYPE => target().and_then(|u| u.class()).map_or(0, |c| c.unit_type() as i32),
        EE_SCREENS_CURSOR_OP_T_TOWER => class_flag(target(), |c| c.unit_class().fields.mIsTower),
        EE_SCREENS_CURSOR_OP_T_CATEGORY => target().and_then(|u| u.class()).map_or(0, |c| c.category() as i32),
        EE_SCREENS_CURSOR_OP_T_ENTERABLE => {
            target().is_some_and(|u| u.has_tile_node() && u.complex_unit().is_some_and(|c| c.is_built())) as i32
        }
        EE_SCREENS_CURSOR_OP_T_COMPLEX => target().is_some_and(|u| u.complex_unit_handle() != 0) as i32,
        EE_SCREENS_CURSOR_OP_SEL_COUNT => GroupView::of(&t, group as u64).map_or(0, |g| g.len() as i32),
        EE_SCREENS_CURSOR_OP_SEL_KIND => kind_flags(selected()),
        EE_SCREENS_CURSOR_OP_SEL_ATTACK => attack(selected()),
        EE_SCREENS_CURSOR_OP_SEL_BUILT => {
            selected().and_then(|u| u.complex_unit()).is_some_and(|c| c.is_built()) as i32
        }
        EE_SCREENS_CURSOR_OP_SEL_ON_MAP => selected().is_some_and(|u| u.has_tile_node()) as i32,
        EE_SCREENS_CURSOR_OP_SEL_CARGO => selected().and_then(|u| u.complex_unit()).map_or(0, |c| c.cargo_len() as i32),
        EE_SCREENS_CURSOR_OP_SEL_TYPE => selected().and_then(|u| u.class()).map_or(0, |c| c.unit_type() as i32),
        EE_SCREENS_CURSOR_OP_SEL_COMPLEX => selected().is_some_and(|u| u.complex_unit_handle() != 0) as i32,
        EE_SCREENS_CURSOR_OP_SEL_POSITION => position(selected().and_then(|u| u.complex_unit()), f),
        EE_SCREENS_CURSOR_OP_SEL_MIN_RANGE => min_range(selected(), f),
        EE_SCREENS_CURSOR_OP_CARGO_ATTACK => attack(cargo()),
        EE_SCREENS_CURSOR_OP_CARGO_POSITION => position(cargo(), f),
        EE_SCREENS_CURSOR_OP_CARGO_MIN_RANGE => min_range(cargo(), f),
        _ => return None,
    })
}

#[cfg(test)]
#[path = "hud_direct_tests.rs"]
mod tests;
