//! The game's control kinds' overrides of `UIControl`'s once-virtual members (LLE/UI round 11; ee_ui ctlslots.rs):
//! exactly the kind's own (ee_ui asks its base kinds after it, down to the toolkit's bodies). Registered at start
//! (`ee_rust_init`).
//!
//! - the shells (`EEUIShell`): the Rust kind's override when its mask has the slot (shells_ffi.rs);
//! - `EEUIRustControl`'s kinds (ping, portrait, the selection boxes, the command control, the mini map): the kind's
//!   override when its mask has the slot (`ee_screens_rc_virtual`); the plain Rust control's pure slots answer 0;
//! - the improvement buttons (`EEUIBUpgrade`, the attribute button, the status bar): the subclass kinds' masked
//!   slots, then the improvement button's own (upgrade.rs, over its call record);
//! - the command button (`EEUIFMGStatusButton`): its members (status_button.rs, over the main form's call record).

use core::ffi::c_void;

use ee_ui::controlobj::{EeUiControlFields, EeUiControlKind as K, EeUiControlSlot as S};

use crate::screens::hud_ctl::*;
use crate::screens::hud_direct::{CppWide, EeScreensFormCallObjects, FormCallHead};
use crate::screens::hud_fields::EeScreensUpgradeCallObjects;
use crate::screens::shells::*;
use crate::screens::upgrade::*;

/// The kind's override of the slot (`None`: the kind's base's body runs).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub(crate) fn slot(k: K, r: *mut EeUiControlFields, s: S, a: isize, _b: isize, f: *mut f32) -> Option<isize> {
    // SAFETY: ee_ui's contract: the live control's record, four floats
    let (ctl, x, y) = unsafe { ((*r).mCpp, *f, *f.add(1)) };
    if k.is_shell() {
        return shell(k, ctl, s, a, f);
    }
    match k {
        K::RustControl
        | K::CommandUnits
        | K::Ping
        | K::Portrait
        | K::SelectUnits
        | K::TriggerSelectUnits
        | K::MiniMap => rust_control(k, r, ctl, s, a, x, y),
        K::Upgrade | K::Attribute | K::MgStatusBar => upgrade(k, ctl, s, a, x, y),
        K::StatusButton => status_button(r, ctl, s, a, x, y),
        _ => None,
    }
}

/// The kind's part of the control's destructor (exactly the kind's; LLE/UI round 11: the classes' destructors, once
/// virtual, are this match): the Rust state each class made, and the C++ objects its members held.
#[cfg(not(test))]
pub(crate) fn drop(k: K, r: *mut EeUiControlFields) {
    use crate::screens::game_cpp::{Cpp, Ffi};
    use crate::screens::hud_fields::EeScreensMiniMapFields as MmF;
    use crate::screens::hud_fields::{EeScreensAttributeFields as AttF, EeScreensCommandUnitsObjects as CuF};
    use crate::screens::uit_direct::with_rec;
    // SAFETY: ee_ui's contract: the live control's record
    let ctl = unsafe { (*r).mCpp };
    let c = ctl as usize;
    if k.is_shell() {
        crate::screens::shells_ffi::free_at(ctl);
        return;
    }
    match k {
        K::RustControl => crate::screens::hud_draw::ee_screens_hud_draw_free(ctl),
        K::CommandUnits => {
            let action =
                with_rec!(c, CommandUnits, CuF, |r| core::mem::replace(&mut r.mRotateAction, core::ptr::null_mut()));
            if !action.is_null() {
                Ffi.action_dereference(action as usize);
            }
            crate::screens::command_units_calls::ffi::ee_screens_cu_destroy(c);
        }
        K::Portrait => crate::screens::portrait_ffi::ee_screens_portrait_free(ctl),
        // (the trigger editor's box is a selection box: its base's part)
        K::SelectUnits => {
            // SAFETY: the live box
            unsafe { crate::screens::hud_ctl_ffi::ee_screens_su_destroy(ctl) }
        }
        K::MiniMap => {
            crate::screens::mini_map_calls::ffi::ee_screens_mm_destroy(c);
            for line in with_rec!(c, MiniMap, MmF, |r| core::mem::take(&mut r.mLines)) {
                // SAFETY: made by the mini map's constructor (mm_construct), freed once
                unsafe { ee_ui::lle_hosts::ge_game::prim_delete(line as usize) };
            }
        }
        K::Attribute => {
            let text = with_rec!(c, Attribute, AttF, |r| core::mem::replace(&mut r.mLevelText, core::ptr::null_mut()));
            if !text.is_null() {
                Ffi.text_delete(text as usize);
            }
        }
        K::MgStatusBar => crate::screens::status_bar_calls::ffi::ee_screens_sba_destroy(c),
        K::StatusButton => crate::screens::status_button_calls::ffi::ee_screens_sbt_destroy(c),
        K::CivList => crate::screens::civ_list_state::ee_screens_cbb_destroy(c),
        K::TerrainTypeList => {
            // SAFETY: the live list
            unsafe {
                crate::screens::editor_terrain_ffi::ee_screens_setlb_call(
                    crate::screens::editor_setnx::EE_SCREENS_SETLB_TYPE_FREE,
                    ctl,
                )
            };
        }
        K::WonGamesBox | K::WonRoomsBox | K::WonStatBox => {
            use ee_won_lobby::wonfront::{ee_won_front_call, EeWonFrontCall as W};
            let w = match k {
                K::WonGamesBox => W::GamesDestruct,
                K::WonRoomsBox => W::RoomsDestruct,
                _ => W::StatDestruct,
            };
            ee_won_front_call(w, ctl, 0);
        }
        _ => {}
    }
}

/// A shell's kind's override (its mask's slots).
fn shell(k: K, ctl: *mut c_void, s: S, a: isize, f: *mut f32) -> Option<isize> {
    let v = match s {
        S::MouseLButtonDown => EE_SCREENS_SV_MOUSE_L_DOWN,
        S::MouseLButtonUp => EE_SCREENS_SV_MOUSE_L_UP,
        S::MouseLButtonDoublePressed => EE_SCREENS_SV_MOUSE_L_DOUBLE,
        S::MouseMove => EE_SCREENS_SV_MOUSE_MOVE,
        S::MouseRButtonDown => EE_SCREENS_SV_MOUSE_R_DOWN,
        S::MouseRButtonUp => EE_SCREENS_SV_MOUSE_R_UP,
        S::TabbedTo => EE_SCREENS_SV_TABBED_TO,
        S::TabbedFrom => EE_SCREENS_SV_TABBED_FROM,
        S::GetTabable => EE_SCREENS_SV_GET_TABABLE,
        S::UpdateKeyboard => EE_SCREENS_SV_UPDATE_KEYBOARD,
        S::GetHelpString => EE_SCREENS_SV_HELP_STRING,
        S::CopyData => EE_SCREENS_SV_COPY_DATA,
        S::DrawPolygons => EE_SCREENS_SV_DRAW_POLYGONS,
        S::DrawText => EE_SCREENS_SV_DRAW_TEXT,
        // the button shells' three (the string list's ButtonUp is its list kind's, list_kinds.rs)
        S::ButtonDown | S::ButtonUp | S::MouseOver if matches!(k, K::ShellButton | K::ShellRadio | K::ShellCheck) => {
            match s {
                S::ButtonDown => EE_SCREENS_SV_BUTTON_DOWN,
                S::ButtonUp => EE_SCREENS_SV_BUTTON_UP,
                _ => EE_SCREENS_SV_MOUSE_OVER,
            }
        }
        _ => return None,
    };
    // SAFETY: ee_ui's four floats
    let mut v4 = unsafe { [*f, *f.add(1), *f.add(2), *f.add(3)] };
    let r = crate::screens::shells_ffi::virt_of_f(ctl, v, a as i64, 0, &mut v4)?;
    Some(match s {
        S::GetTabable | S::GetHelpString => (r != 0) as isize,
        _ => r as isize,
    })
}

/// `EEUIRustControl`'s kind of the control kind (`EE_SCREENS_RC_*`).
fn rc_kind(k: K) -> u32 {
    match k {
        K::Ping => EE_SCREENS_RC_PING,
        K::Portrait => EE_SCREENS_RC_PORTRAIT,
        K::SelectUnits => EE_SCREENS_RC_SELECT_UNITS,
        K::TriggerSelectUnits => EE_SCREENS_RC_TRIGGER_SELECT_UNITS,
        K::CommandUnits => EE_SCREENS_RC_COMMAND_UNITS,
        K::MiniMap => EE_SCREENS_RC_MINI_MAP,
        _ => EE_SCREENS_RC_NONE,
    }
}

/// `EEUIRustControl`'s overrides: the kind's when its mask has the slot; the base's pure slots answer 0.
fn rust_control(k: K, r: *mut EeUiControlFields, ctl: *mut c_void, s: S, a: isize, x: f32, y: f32) -> Option<isize> {
    let rk = rc_kind(k);
    let which = match s {
        S::CopyData => EE_SCREENS_RCV_COPY_DATA,
        S::DrawPolygons => EE_SCREENS_RCV_DRAW_POLYGONS,
        S::DrawText => EE_SCREENS_RCV_DRAW_TEXT,
        S::GetHelpString => EE_SCREENS_RCV_HELP_STRING,
        S::GetTabable => EE_SCREENS_RCV_GET_TABABLE,
        S::MouseLButtonDown => EE_SCREENS_RCV_MOUSE_L_DOWN,
        S::MouseLButtonUp => EE_SCREENS_RCV_MOUSE_L_UP,
        S::MouseLButtonDoublePressed => EE_SCREENS_RCV_MOUSE_L_DOUBLE,
        S::MouseMove => EE_SCREENS_RCV_MOUSE_MOVE,
        S::MouseRButtonDown => EE_SCREENS_RCV_MOUSE_R_DOWN,
        S::MouseRButtonUp => EE_SCREENS_RCV_MOUSE_R_UP,
        S::SetLocation => EE_SCREENS_RCV_SET_LOCATION,
        _ => u32::MAX,
    };
    if which != u32::MAX && (rc_mask(rk) >> which) & 1 != 0 {
        // SAFETY: the live control of the kind and its record
        let v = unsafe {
            crate::screens::hud_ctl_ffi::ee_screens_rc_virtual(ctl, (*r).mKindRecord, rk, which, a as *mut c_void, x, y)
        };
        return Some(match s {
            S::GetTabable => 0,
            S::GetHelpString => (v != 0) as isize,
            S::SetLocation => 0,
            _ => v as i32 as isize,
        });
    }
    if k != K::RustControl {
        return None;
    }
    match s {
        S::MouseLButtonDown
        | S::MouseLButtonUp
        | S::MouseMove
        | S::MouseRButtonDown
        | S::MouseRButtonUp
        | S::TabbedTo
        | S::TabbedFrom
        | S::UpdateKeyboard => Some(0),
        _ => None,
    }
}

/// The improvement button's call record (`EEUIBUpgradeCall`): the pointers, the held text, the reason.
#[repr(C)]
struct UpgradeCall {
    o: EeScreensUpgradeCallObjects,
    text: CppWide,
    reason: CppWide,
}

/// `f(the call record of the button with the out text out (the reason's for `reason`) and the location)`.
fn with_upgrade_call<R>(
    button: *mut c_void,
    out: *mut c_void,
    reason: bool,
    location: Option<[f32; 2]>,
    f: impl FnOnce(*mut c_void) -> R,
) -> R {
    use ee_base::ustring::ee_uwstring_new;
    let loc = location.unwrap_or_default();
    let o = EeScreensUpgradeCallObjects {
        mButton: button,
        mOut: out,
        mLocation: if location.is_some() { loc.as_ptr().cast::<c_void>() } else { core::ptr::null() },
    };
    let mut call =
        UpgradeCall { o, text: CppWide { rec: ee_uwstring_new() }, reason: CppWide { rec: ee_uwstring_new() } };
    if reason {
        call.o.mOut = core::ptr::from_mut(&mut call.reason).cast();
    }
    let r = f(core::ptr::from_mut(&mut call).cast());
    // SAFETY: the two strings were made here and nothing holds them
    unsafe {
        call.text.free();
        call.reason.free();
    }
    r
}

/// The improvement buttons' overrides: a subclass kind's masked slots, then the improvement button's own.
fn upgrade(k: K, ctl: *mut c_void, s: S, a: isize, x: f32, y: f32) -> Option<isize> {
    use crate::screens::upgrade_ffi as up;
    let btn = ctl as usize;
    if k != K::Upgrade {
        let uk = if k == K::Attribute { EE_SCREENS_UPK_ATTRIBUTE } else { EE_SCREENS_UPK_STATUS_BAR };
        let has = |v: u32| (upk_mask(uk) >> v) & 1 != 0;
        let masked = |v: u32| Some(up::ee_screens_upk_virtual(btn, uk, v, core::ptr::null_mut(), 0) as isize);
        let bar = |which: u32, loc: Option<[f32; 2]>| {
            Some(with_upgrade_call(ctl, core::ptr::null_mut(), false, loc, |c| {
                up::ee_screens_upk_virtual(btn, uk, EE_SCREENS_UPV_MOUSE, c, which)
            }) as i32 as isize)
        };
        return match s {
            S::CopyData if has(EE_SCREENS_UPV_COPY_DATA) => masked(EE_SCREENS_UPV_COPY_DATA),
            S::DrawPolygons if has(EE_SCREENS_UPV_DRAW_POLYGONS) => masked(EE_SCREENS_UPV_DRAW_POLYGONS),
            S::DrawText if has(EE_SCREENS_UPV_DRAW_TEXT) => masked(EE_SCREENS_UPV_DRAW_TEXT),
            S::MouseLButtonDown if has(EE_SCREENS_UPV_MOUSE) => bar(EE_SCREENS_UP_BAR_L_DOWN, None),
            S::MouseLButtonUp if has(EE_SCREENS_UPV_MOUSE) => bar(EE_SCREENS_UP_BAR_L_UP, None),
            S::MouseMove if has(EE_SCREENS_UPV_MOUSE) => bar(EE_SCREENS_UP_BAR_MOVE, Some([x, y])),
            S::MouseRButtonDown if has(EE_SCREENS_UPV_MOUSE) => bar(EE_SCREENS_UP_BAR_R_DOWN, None),
            S::MouseRButtonUp if has(EE_SCREENS_UPV_MOUSE) => bar(EE_SCREENS_UP_BAR_R_UP, None),
            // the attribute button's tab slots and keyboard are inert
            S::TabbedTo | S::TabbedFrom | S::UpdateKeyboard if has(EE_SCREENS_UPV_TABS) => Some(0),
            _ => None,
        };
    }
    upgrade_own(ctl, s, a, x, y)
}

/// The improvement button's own members (`EEUIBUpgrade`'s overrides without a subclass kind's mask).
pub(crate) fn upgrade_own(ctl: *mut c_void, s: S, a: isize, x: f32, y: f32) -> Option<isize> {
    use crate::screens::hud_bodies_ffi as upb;
    use crate::screens::upgrade_ffi as up;
    let btn = ctl as usize;
    let call = |out: *mut c_void, reason: bool, loc: Option<[f32; 2]>, f: fn(*mut c_void) -> i64| {
        with_upgrade_call(ctl, out, reason, loc, f) as i32 as isize
    };
    Some(match s {
        S::CopyData => upb::ee_screens_upb_copy_data(btn) as i32 as isize,
        S::DrawText => upb::ee_screens_upb_draw_text(btn) as i32 as isize,
        S::GetHelpString => call(a as *mut c_void, false, None, |c| up::ee_screens_upgrade_help(c) as i64),
        S::ButtonDown => {
            upb::ee_screens_upb_button_down(btn);
            0
        }
        S::ButtonUp => call(core::ptr::null_mut(), true, None, |c| {
            up::ee_screens_upgrade_button_up(c);
            0
        }),
        S::MouseMove => call(core::ptr::null_mut(), false, Some([x, y]), up::ee_screens_upgrade_mouse_move),
        S::MouseOver => {
            upb::ee_screens_upb_mouse_over(btn);
            0
        }
        S::MouseRButtonDown => upb::ee_screens_upb_right_down(btn) as i32 as isize,
        S::MouseRButtonUp => call(core::ptr::null_mut(), false, None, up::ee_screens_upgrade_mouse_r_up),
        _ => return None,
    })
}

/// A command button's member `which` (`EE_SCREENS_SB_DO_*`) on the main form's call record (`EEUIFMGFormCall(form,
/// button, out)`).
fn status_member(form: *mut c_void, button: *mut c_void, which: u32, out: *mut c_void) -> i64 {
    use ee_base::ustring::ee_uwstring_new;
    // SAFETY: an all-NULL objects record is the C++ constructor's (the form, the button and the out text set)
    let mut objects: EeScreensFormCallObjects = unsafe { core::mem::zeroed() };
    objects.mForm = form;
    objects.mButton = button;
    objects.mOut = out;
    let wide = || CppWide { rec: ee_uwstring_new() };
    let mut call = FormCallHead { o: objects, text: wide(), name: wide(), chat: wide() };
    let r = crate::screens::status_button_ffi::ee_screens_status_button_member(
        core::ptr::from_mut(&mut call).cast(),
        which,
    );
    // SAFETY: the three strings were made here and nothing holds them
    unsafe {
        call.text.free();
        call.name.free();
        call.chat.free();
    }
    r
}

/// The command button's overrides (`EEUIFMGStatusButton`).
fn status_button(r: *mut EeUiControlFields, ctl: *mut c_void, s: S, a: isize, x: f32, y: f32) -> Option<isize> {
    use crate::screens::hud_more_ffi as sbm;
    use crate::screens::status_button::*;
    use crate::screens::status_button_calls::ffi as sbt;
    let btn = ctl as usize;
    // SAFETY: the live control's record
    let form = unsafe { (*r).mForm };
    let member = |which: u32, out: *mut c_void| status_member(form, ctl, which, out) as i32 as isize;
    Some(match s {
        S::ButtonUp => {
            member(EE_SCREENS_SB_DO_UP, core::ptr::null_mut());
            0
        }
        S::CopyData => member(EE_SCREENS_SB_DO_COPY_DATA, core::ptr::null_mut()),
        S::GetHelpString => (member(EE_SCREENS_SB_DO_HELP, a as *mut c_void) != 0) as isize,
        S::MouseRButtonUp => member(EE_SCREENS_SB_DO_RIGHT_UP, core::ptr::null_mut()),
        S::DrawPolygons => sbt::ee_screens_sbt_draw_polygons(btn) as i32 as isize,
        S::DrawText => sbt::ee_screens_sbt_draw_text(btn) as i32 as isize,
        S::MouseRButtonDown => sbm::ee_screens_sbm_right_down(btn) as i32 as isize,
        S::SetLocation => {
            sbt::ee_screens_sbt_set_location(btn, x, y);
            0
        }
        S::TabbedFrom => {
            sbm::ee_screens_sbm_tabbed_from(btn);
            0
        }
        _ => return None,
    })
}

/// The control slot of a shell virtual (`EE_SCREENS_SV_*`), if it is one.
fn sv_slot(v: u32) -> Option<S> {
    Some(match v {
        EE_SCREENS_SV_MOUSE_L_DOWN => S::MouseLButtonDown,
        EE_SCREENS_SV_MOUSE_L_UP => S::MouseLButtonUp,
        EE_SCREENS_SV_MOUSE_L_DOUBLE => S::MouseLButtonDoublePressed,
        EE_SCREENS_SV_MOUSE_MOVE => S::MouseMove,
        EE_SCREENS_SV_MOUSE_R_DOWN => S::MouseRButtonDown,
        EE_SCREENS_SV_MOUSE_R_UP => S::MouseRButtonUp,
        EE_SCREENS_SV_TABBED_TO => S::TabbedTo,
        EE_SCREENS_SV_TABBED_FROM => S::TabbedFrom,
        EE_SCREENS_SV_GET_TABABLE => S::GetTabable,
        EE_SCREENS_SV_UPDATE_KEYBOARD => S::UpdateKeyboard,
        EE_SCREENS_SV_HELP_STRING => S::GetHelpString,
        EE_SCREENS_SV_COPY_DATA => S::CopyData,
        EE_SCREENS_SV_DRAW_POLYGONS => S::DrawPolygons,
        EE_SCREENS_SV_DRAW_TEXT => S::DrawText,
        EE_SCREENS_SV_BUTTON_DOWN => S::ButtonDown,
        EE_SCREENS_SV_BUTTON_UP => S::ButtonUp,
        EE_SCREENS_SV_MOUSE_OVER => S::MouseOver,
        _ => return None,
    })
}

/// A control shell's base class's virtual `v` (the kind's `EE_SCREENS_SH_BASE + v`; once `EEUIShellOf::BaseCall`):
/// the toolkit base's body of a control slot, or the base's member a kind overrides.
pub(crate) fn shell_base(ctl: *mut c_void, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
    use ee_ui::buttonobj::EeUiButtonCall as Bt;
    use ee_ui::controlobj::{ee_ui_control_call, EeUiControlCall as C};
    use ee_ui::direct;
    let r = direct::fields(ctl);
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live control's record
    let k = unsafe { (*r).mControlKind };
    let list = k == K::ShellList;
    if let Some(s) = sv_slot(v).filter(|&s| !(list && s == S::ButtonUp)) {
        let base = k.base().unwrap_or(K::Plain);
        // SAFETY: the live control's record; four floats
        return unsafe { ee_ui::ctlslots::run_from(r, base, s, a as isize, b as isize, f.as_ptr()) } as i64;
    }
    let (a, b) = (a as isize, b as isize);
    let got = match v {
        // SAFETY: the live control's record
        EE_SCREENS_SV_SET_DIRTY => {
            Some(unsafe { ee_ui_control_call(r, C::SetDirty, (a != 0) as isize, 0, f.as_mut_ptr()) })
        }
        EE_SCREENS_SV_CHECK => direct::button_call(ctl, Bt::RadioCheck, 0, 0),
        EE_SCREENS_SV_UNCHECK => direct::button_call(ctl, Bt::RadioUnCheck, 0, 0),
        EE_SCREENS_SV_CHANGE_SELECTION => {
            direct::combo_call(ctl, ee_ui::comboobj::EeUiComboCall::ChangeSelection, 0, 0)
        }
        EE_SCREENS_SV_CHANGE_SELECTION_INDEX => {
            direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, a, b)
        }
        EE_SCREENS_SV_PROCESS_ENTER => direct::edit_call(ctl, ee_ui::editobj::EeUiEditCall::ProcessEnterKey, 0, 0),
        EE_SCREENS_SV_CHANGE_RANGE => direct::slider_call(ctl, ee_ui::sliderobj::EeUiSliderCall::ChangeRange, a, 0),
        // the string list's ButtonUp: the trigger event (UIListBox's)
        // SAFETY: the live control's record
        EE_SCREENS_SV_BUTTON_UP => Some(unsafe {
            ee_ui_control_call(
                r,
                C::FireTrigger,
                ee_ui::ids::UIControlTriggerID::kControlTriggerButtonUp as isize,
                0,
                f.as_mut_ptr(),
            )
        }),
        _ => None,
    };
    got.map_or(0, |x| x as i64)
}

/// A control shell's own virtual `v` (`EE_SCREENS_SH_SELF`; a kind's override runs): its keyboard, its button's
/// press and release.
pub(crate) fn shell_self(ctl: *mut c_void, v: u32) -> i64 {
    let s = match v {
        EE_SCREENS_SV_UPDATE_KEYBOARD => S::UpdateKeyboard,
        EE_SCREENS_SV_BUTTON_DOWN => S::ButtonDown,
        EE_SCREENS_SV_BUTTON_UP => S::ButtonUp,
        _ => return 0,
    };
    ee_ui::ctlslots::slot_long(ctl, s) as i64
}

// ---- the C++ shims of qualified and virtual calls on the game's controls, answered here (LLE/UI round 11)

/// The improvement button's call record `call`'s button and its held text.
fn up_call(call: usize) -> (*mut c_void, *mut c_void) {
    let c = call as *mut UpgradeCall;
    // SAFETY: the shim's contract: a live EEUIBUpgradeCall (this file's UpgradeCall's layout)
    unsafe { ((*c).o.mButton, core::ptr::addr_of_mut!((*c).text) as *mut c_void) }
}
/// `UPX_BUTTON->UIControl::GetHelpString(a == 0 ? *mOut : mText)`.
pub(crate) fn upx_base_help(call: usize, a: i64, _b: i64) {
    let (btn, text) = up_call(call);
    // SAFETY: the live call record
    let out = if a == 0 { unsafe { (*(call as *const UpgradeCall)).o.mOut } } else { text };
    ee_ui::ctlslots::base_of(btn, K::Plain, S::GetHelpString, out as isize, 0, &ee_ui::ctlslots::NO_F);
}
/// `UPX_BUTTON->UIButton::ButtonUp()`.
pub(crate) fn upx_base_button_up(call: usize, _a: i64, _b: i64) {
    ee_ui::ctlslots::base_of(up_call(call).0, K::Button, S::ButtonUp, 0, 0, &ee_ui::ctlslots::NO_F);
}
/// `UPX_BUTTON->UIButton::MouseMove(*mLocation)`.
pub(crate) fn upx_base_move(call: usize, _a: i64, _b: i64) -> i64 {
    // SAFETY: the live call record; its location a GE2DPoint (two floats)
    let p = unsafe { (*(call as *const UpgradeCall)).o.mLocation } as *const f32;
    // SAFETY: as above
    let f = unsafe { [*p, *p.add(1), 0.0, 0.0] };
    ee_ui::ctlslots::base_of(up_call(call).0, K::Button, S::MouseMove, 0, 0, &f) as i32 as i64
}
/// `UPX_BUTTON->GetHelpString(mText)`.
pub(crate) fn upx_help_text(call: usize, _a: i64, _b: i64) {
    let (btn, text) = up_call(call);
    ee_ui::ctlslots::slot_of(btn, S::GetHelpString, text as isize, 0, &ee_ui::ctlslots::NO_F);
}
/// `UPX_BUTTON->UIButton::MouseLButtonDown()`.
pub(crate) fn upx_bar_base_l_down(call: usize) -> i64 {
    ee_ui::ctlslots::base_of(up_call(call).0, K::Button, S::MouseLButtonDown, 0, 0, &ee_ui::ctlslots::NO_F) as i32
        as i64
}
/// `UPX_BUTTON->UIButton::MouseLButtonUp()`.
pub(crate) fn upx_bar_base_l_up(call: usize) -> i64 {
    ee_ui::ctlslots::base_of(up_call(call).0, K::Button, S::MouseLButtonUp, 0, 0, &ee_ui::ctlslots::NO_F) as i32 as i64
}
/// `UPX_BUTTON->EEUIBUpgrade::MouseRButtonDown()`: the improvement button's own press (Fixed: the original's
/// qualified call still asked the status bar's mask, which sent it back to the bar's handler).
pub(crate) fn upx_bar_base_r_down(call: usize) -> i64 {
    upgrade_own(up_call(call).0, S::MouseRButtonDown, 0, 0.0, 0.0).unwrap_or(0) as i64
}
/// `static_cast<UIControl*>(ctl)->MouseLButtonDown()`.
pub(crate) fn su_left_down(ctl: usize) -> i64 {
    ee_ui::ctlslots::slot_long(ctl as *mut c_void, S::MouseLButtonDown) as i64
}
/// `SBRB(rec)->ButtonUp()`: the command button of the form's call record `rec`.
pub(crate) fn sbt_button_up(rec: usize) {
    // SAFETY: the shim's contract: a live EEUIFMGFormCall
    let b = unsafe { (*(rec as *const EeScreensFormCallObjects)).mButton };
    ee_ui::ctlslots::slot_long(b, S::ButtonUp);
}
/// `SBB(button)->ButtonUp()`.
pub(crate) fn sbt_up(button: usize) {
    ee_ui::ctlslots::slot_long(button as *mut c_void, S::ButtonUp);
}
/// `((EECBUIListBox*)list)->UIControl::DrawTextA()`.
pub(crate) fn cbl_draw_base(list: usize) {
    ee_ui::ctlslots::base_of(list as *mut c_void, K::Plain, S::DrawText, 0, 0, &ee_ui::ctlslots::NO_F);
}
