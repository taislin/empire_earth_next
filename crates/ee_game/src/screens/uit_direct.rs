//! The UI thread's host calls Rust answers itself (LLE/UI lane, round 3): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= uit_direct::name` in game_cpp.rs. Each was a one-statement C++
//! shim of `EEUserInterface.cpp` whose statement was a chain of the toolkit's non-virtual forwarders
//! (`GetForm()->GetManager()->GetScreen()`, `gUIManager->Push(gUIManager->GetFormByID(id))`): every link one inward
//! call on a Rust object, which [`ee_ui::direct`] makes from the C++ pointer. The logic over `Cpp` and its tests on
//! the recording fake are unchanged; only the FFI implementation of these calls is.
//!
//! As the toolkit's direct calls do, an unknown or NULL object answers 0 (the C++ would have crashed).

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use ee_ui::direct::{self, Cpp};
use ee_ui::formobj::EeUiFormCall as F;
use ee_ui::managerobj::EeUiManagerCall as M;

fn ui(p: usize) -> Cpp {
    core::ptr::with_exposed_provenance_mut(p)
}

/// The game's manager (`gUIManager`).
fn manager() -> Cpp {
    direct::manager_of(core::ptr::null_mut())
}

fn mgr(m: Cpp, call: M, a: isize) -> isize {
    direct::manager_call(m, call, a, 0, 0)
}

/// `gUIManager->GetFormByID(id)`.
fn form_by_id(id: u32) -> Cpp {
    direct::form_by_id(manager(), id as u32)
}

/// The background's form (`GetForm()`), NULL for an unknown background.
fn bg_form(bg: usize) -> Cpp {
    direct::with_background(ui(bg), |rec| rec.mForm).unwrap_or(core::ptr::null_mut())
}

/// `form->GetMouseLocation()` for the other direct modules.
pub(crate) fn sh_form_mouse(form: Cpp) -> (f32, f32) {
    form_mouse(form)
}
/// `control->GetForm()` for the other direct modules.
pub(crate) fn sh_control_form(c: usize) -> Cpp {
    ctl_form(c)
}
/// The control's form (`GetForm()`), NULL for an unknown control.
fn ctl_form(c: usize) -> Cpp {
    direct::with_fields(ui(c), |r| r.mForm).unwrap_or(core::ptr::null_mut())
}

/// The form's mouse location (`GetMouseLocation()`), (0, 0) for none.
fn form_mouse(form: Cpp) -> (f32, f32) {
    direct::form_mouse_location(form).unwrap_or((0.0, 0.0))
}

// ---- the generic background's (ee_screens backgrounds_calls.rs)

/// `GetForm()->GetManager()->GetRasterizer()`.
pub(crate) fn gb_rasterizer(bg: usize) -> usize {
    mgr(direct::manager_of(bg_form(bg)), M::Rasterizer, 0) as usize
}
/// `GetForm()->GetManager()->GetScreen()`.
pub(crate) fn gb_screen(bg: usize) -> u32 {
    mgr(direct::manager_of(bg_form(bg)), M::Screen, 0) as u32 as u32
}
/// `(float)GetForm()->GetDesignedWidth()`.
pub(crate) fn gb_designed_width(bg: usize) -> f32 {
    direct::form_call(bg_form(bg), F::DesignedWidth, 0, 0) as u32 as f32
}
/// `(float)GetForm()->GetDesignedHeight()`.
pub(crate) fn gb_designed_height(bg: usize) -> f32 {
    direct::form_call(bg_form(bg), F::DesignedHeight, 0, 0) as u32 as f32
}

// ---- a control's form

/// `GetForm()->UpdateHelpString()` (the improvement button's, the portrait's).
fn update_help(c: usize) {
    direct::form_call(ctl_form(c), F::UpdateHelpString, 0, 0);
}
pub(crate) fn upb_update_help(button: usize) {
    update_help(button)
}
pub(crate) fn pt_update_help(p: usize) {
    update_help(p)
}
/// The mini map's `GetForm()->GetMouseLocation().GetX()`.
pub(crate) fn mm_form_mouse_x(map: usize) -> f32 {
    form_mouse(ctl_form(map)).0
}
pub(crate) fn mm_form_mouse_y(map: usize) -> f32 {
    form_mouse(ctl_form(map)).1
}
/// `GetForm()->GetControlById(id)`.
pub(crate) fn sh_form_control(control: usize, id: i64) -> usize {
    direct::form_call(ctl_form(control), F::ControlById, id as u32 as isize, 0) as usize
}

// ---- the forms and managers

pub(crate) fn um_current_form(manager: usize) -> usize {
    mgr(ui(manager), M::CurrentForm, 0) as usize
}
pub(crate) fn um_form_by_id(manager: usize, id: u32) -> usize {
    direct::form_by_id(ui(manager), id as u32) as usize
}
pub(crate) fn form_keyboard_captured(form: usize) -> bool {
    direct::form_call(ui(form), F::KeyboardCaptured, 0, 0) != 0
}
pub(crate) fn form_manager(form: usize) -> usize {
    direct::form_call(ui(form), F::Manager, 0, 0) as usize
}

// ---- gUIManager's

pub(crate) fn mm_redraw_all() {
    mgr(manager(), M::RedrawAll, 0);
}
pub(crate) fn manager_lock_for_copy() {
    mgr(manager(), M::LockForCopy, 0);
}
pub(crate) fn manager_unlock_for_copy() {
    mgr(manager(), M::LockForCopy, 1);
}
/// `IsFormVisible(GetFormByID(id))`.
pub(crate) fn manager_form_visible(form: u32) -> bool {
    mgr(manager(), M::IsFormVisible, form_by_id(form) as isize) != 0
}
/// `GetFormByID(id)->SetFormOpenEvent(event)` (the Rust form's event 0).
pub(crate) fn manager_form_set_open_event(form: u32, event: usize) {
    direct::form_call(form_by_id(form), F::SetEvent, 0, event as isize);
}
/// `GetFormByID(id)->SetFormCloseEvent(event)` (the Rust form's event 1).
pub(crate) fn manager_form_set_close_event(form: u32, event: usize) {
    direct::form_call(form_by_id(form), F::SetEvent, 1, event as isize);
}
pub(crate) fn manager_pop_to(form: u32) {
    mgr(manager(), M::PopTo, form_by_id(form) as isize);
}
pub(crate) fn manager_push(form: u32) {
    mgr(manager(), M::Push, form_by_id(form) as isize);
}
pub(crate) fn manager_form(form: u32) -> usize {
    form_by_id(form) as usize
}

// ---- the game classes' Rust records (hud_fields.rs and the others: each class's second base, at the offset C++
// gives it: `ee_screenscpp_rec_offset`)

/// The records' kinds: `ee_screenscpp_rec_offset`'s switch.
#[derive(Clone, Copy)]
#[repr(u32)]
pub(crate) enum Rec {
    Background = 0,
    Portrait = 1,
    MiniMap = 2,
    Upgrade = 3,
    Attribute = 4,
    StatusBar = 5,
    StatusButton = 6,
    StatusButtonObjects = 7,
    UiManager = 8,
    MainForm = 9,
    MainFormObjects = 10,
    Action = 11,
    CommandUnits = 12,
    UserInterface = 13,
    ButtonObject = 14,
    SelectedGroup = 16,
    // 17: a ghost unit's record (ghosts are the world's, read by id since the simids lane)
    // 18: the scenario intro's manager (Rust-made since LLE/UI round 13: form_managers.rs)
    /// `EEUIShellControl`'s slots, from its `UIControl*`
    ShellSlots = 19,
    /// `EEUICSelectUnits`' handlers
    SelectUnits = 20,
    /// `EEUnitClass::mName`
    ClassName = 21,
    // 22: an upgrade's name (the upgrade's own text, read by id since the simids lane)
    /// `EEUIFMainGame::mStrings`
    MainFormStrings = 23,
}

/// The record `T` of kind `kind` in the typed object pointer `o`.
pub(crate) fn rec_ptr<T>(o: Cpp, kind: Rec) -> *mut T {
    #[cfg(not(test))]
    let off = crate::screens::ui_make::rec_offset(kind);
    #[cfg(test)]
    let off = {
        let _ = kind;
        0isize
    };
    o.cast::<u8>().wrapping_offset(off).cast::<T>()
}

/// The record `T` of kind `kind` in the object `o`.
pub(crate) fn rec<T>(o: usize, kind: Rec) -> *mut T {
    rec_ptr(ui(o), kind)
}

/// `o`'s record of kind `$kind` read or written from a typed [`Cpp`] pointer: `$e` over `r`.
macro_rules! with_rec_ptr {
    ($o:expr, $kind:ident, $t:ty, |$r:ident| $e:expr) => {{
        // SAFETY: the caller's contract: `o` a live object pointer of the kind's class, whose record is at the offset
        let $r: &mut $t =
            unsafe { &mut *$crate::screens::uit_direct::rec_ptr::<$t>($o, $crate::screens::uit_direct::Rec::$kind) };
        $e
    }};
}

/// `o`'s record of kind `$kind` read or written: `$e` over `r`.
macro_rules! with_rec {
    ($o:expr, $kind:ident, $t:ty, |$r:ident| $e:expr) => {{
        // SAFETY: the shim's contract: `o` a live object of the kind's class, whose record is at the offset
        let $r: &mut $t =
            unsafe { &mut *$crate::screens::uit_direct::rec::<$t>($o, $crate::screens::uit_direct::Rec::$kind) };
        $e
    }};
}
pub(crate) use with_rec;

use crate::screens::hud_fields::{
    EeScreensAttributeFields as AttF, EeScreensBackgroundFields as BgF, EeScreensMiniMapFields as MmF,
    EeScreensPortraitFields as PtF, EeScreensStatusBarFields as SbaF, EeScreensStatusButtonObjects as SboF,
    EeScreensUpgradeFields as UpF,
};
use crate::screens::main_form_fields::EeScreensStatusButtonFields as SbbF;
use crate::screens::ui_objects::EeScreensUiManagerFields as UmF;

pub(crate) fn gb_set_opacity(bg: usize, opacity: f32) {
    with_rec!(bg, Background, BgF, |r| r.mOpacity = opacity)
}
pub(crate) fn gb_set_flags(bg: usize, flags: u32) {
    with_rec!(bg, Background, BgF, |r| r.mFrameFlags = flags as u32)
}
pub(crate) fn gb_set_scale_x(bg: usize, scale: f32) {
    with_rec!(bg, Background, BgF, |r| r.mScaleX = scale)
}
pub(crate) fn gb_set_scale_y(bg: usize, scale: f32) {
    with_rec!(bg, Background, BgF, |r| r.mScaleY = scale)
}
pub(crate) fn gb_opacity(bg: usize) -> f32 {
    with_rec!(bg, Background, BgF, |r| r.mOpacity)
}

pub(crate) fn pt_level(p: usize) -> u64 {
    with_rec!(p, Portrait, PtF, |r| r.mLevel as u64)
}
pub(crate) fn pt_first_bar(p: usize) -> bool {
    with_rec!(p, Portrait, PtF, |r| r.mShowFirstBar)
}
pub(crate) fn pt_second_bar(p: usize) -> bool {
    with_rec!(p, Portrait, PtF, |r| r.mShowSecondBar)
}
pub(crate) fn pt_set_level(p: usize, v: u64) {
    with_rec!(p, Portrait, PtF, |r| r.mLevel = v as u32)
}
pub(crate) fn pt_set_first_bar(p: usize, v: bool) {
    with_rec!(p, Portrait, PtF, |r| r.mShowFirstBar = v)
}
pub(crate) fn pt_set_second_bar(p: usize, v: bool) {
    with_rec!(p, Portrait, PtF, |r| r.mShowSecondBar = v)
}
pub(crate) fn pt_set_show_level(p: usize, v: bool) {
    with_rec!(p, Portrait, PtF, |r| r.mShowLevel = v)
}

/// The attribute's queued count (its improvement button's).
pub(crate) fn att_queued(attr: usize) -> i64 {
    with_rec!(attr, Upgrade, UpF, |r| r.mNumQueued as i64)
}
pub(crate) fn att_set_show(attr: usize, show: bool) {
    with_rec!(attr, Attribute, AttF, |r| r.mShowLevel = show)
}
pub(crate) fn att_show(attr: usize) -> bool {
    with_rec!(attr, Attribute, AttF, |r| r.mShowLevel)
}

pub(crate) fn sba_set_pressed(bar: usize, pressed: bool) {
    with_rec!(bar, StatusBar, SbaF, |r| r.mPressed = pressed)
}
pub(crate) fn sba_set_show_count(bar: usize, show: bool) {
    with_rec!(bar, StatusBar, SbaF, |r| r.mShowCount = show)
}
/// The status bar's queued count (its improvement button's).
pub(crate) fn sba_queued(bar: usize) -> i64 {
    with_rec!(bar, Upgrade, UpF, |r| r.mNumQueued as i64)
}
pub(crate) fn sba_copy_enabled(bar: usize) {
    with_rec!(bar, StatusBar, SbaF, |r| r.mCopiedEnabled = r.mEnabled)
}
pub(crate) fn sba_copied_enabled(bar: usize) -> bool {
    with_rec!(bar, StatusBar, SbaF, |r| r.mCopiedEnabled)
}
pub(crate) fn sba_show_count(bar: usize) -> bool {
    with_rec!(bar, StatusBar, SbaF, |r| r.mShowCount)
}
/// Typed snapshot of an `EEUIFMGStatusBar` control's inner bar, value labels, and enabled flag.
pub(crate) struct HudStatusBarRefs {
    pub bar: Cpp,
    pub value_bottom: Cpp,
    pub value_top: Cpp,
    pub enabled: bool,
}

/// Typed snapshot of an `EEUIFMGStatusButton` control's icon, availability, and queue count.
pub(crate) struct HudStatusButtonState {
    pub icon_id: Option<i32>,
    pub draw_icon: bool,
    pub available: bool,
    pub show_count: bool,
    pub count: i32,
}

/// Reads an `EEUIFMGStatusBar` control's inner bar, value labels, and enabled flag.
pub(crate) fn hud_status_bar_refs(ctl: Cpp) -> HudStatusBarRefs {
    with_rec_ptr!(ctl, StatusBar, SbaF, |r| HudStatusBarRefs {
        bar: r.mBar,
        value_bottom: r.mValue,
        value_top: r.mValue2,
        enabled: r.mEnabled,
    })
}

/// Reads the button object icon ID of an `EEUICPortrait` control, if any.
pub(crate) fn hud_portrait_icon_id(ctl: Cpp) -> Option<i32> {
    let btn = with_rec_ptr!(ctl, Portrait, PtF, |r| r.mButton);
    (!btn.is_null()).then(|| with_rec_ptr!(btn, ButtonObject, ButtonF, |r| r.mID))
}

/// Reads the live training/research (`mShowFirstBar`) and improvement (`mShowSecondBar`) progress fractions
/// (`0.0..=1.0`) from an `EEUICPortrait` control and its `hud_draw` bar shapes.
pub(crate) fn hud_portrait_progress(ctl: Cpp, rect: [f32; 4]) -> (Option<f32>, Option<f32>) {
    let (show_first, show_second) = with_rec_ptr!(ctl, Portrait, PtF, |r| (r.mShowFirstBar, r.mShowSecondBar));
    if !show_first && !show_second {
        return (None, None);
    }
    let width = (rect[2] - rect[0]).max(1.0);
    crate::screens::hud_draw::with(ctl, |draws| {
        let frac = |idx: usize| -> f32 {
            draws
                .shapes
                .get(idx)
                .map(|s| {
                    let r = s.rectangle();
                    ((r.right - r.left) / width).clamp(0.0, 1.0)
                })
                .unwrap_or(0.0)
        };
        (show_first.then(|| frac(0)), show_second.then(|| frac(1)))
    })
    .unwrap_or((show_first.then_some(0.0), show_second.then_some(0.0)))
}

/// Reads an `EEUIFMGStatusButton` control's icon ID, availability, and queue count.
pub(crate) fn hud_status_button_state(ctl: Cpp) -> HudStatusButtonState {
    let (draw_icon, available, show_count, count) =
        with_rec_ptr!(ctl, StatusButton, SbbF, |r| (r.mDrawIcon, r.mAvailable, r.mShowCount, r.mCount));
    let icon_id = if draw_icon {
        let btn = with_rec_ptr!(ctl, StatusButtonObjects, SboF, |r| r.mButtonObject);
        (!btn.is_null()).then(|| with_rec_ptr!(btn, ButtonObject, ButtonF, |r| r.mID))
    } else {
        None
    };
    HudStatusButtonState { icon_id, draw_icon, available, show_count, count }
}

/// Reads an editor diplomacy shell button's current stance (`EE_SCREENS_SKOP_DIPLOMACY_STATE`).
#[cfg(not(test))]
pub(crate) fn editor_diplomacy_state(ctl: Cpp) -> i64 {
    if ctl.is_null() {
        return 0;
    }
    // SAFETY: `ctl` is a live scenario-editor diplomacy `UIControl*`
    unsafe {
        crate::screens::shells_ffi::ee_screens_shell_op_at(
            ctl,
            crate::screens::shells_seditor::EE_SCREENS_SKOP_DIPLOMACY_STATE,
            0,
            0,
            core::ptr::null_mut(),
        )
    }
}

/// Reads an editor player-color shell button's current color index (`EE_SCREENS_SKOP_COLOR`).
#[cfg(not(test))]
pub(crate) fn editor_color_index(ctl: Cpp) -> usize {
    if ctl.is_null() {
        return 0;
    }
    // SAFETY: `ctl` is a live scenario-editor color-button `UIControl*`
    unsafe {
        crate::screens::shells_ffi::ee_screens_shell_op_at(
            ctl,
            crate::screens::shells::EE_SCREENS_SKOP_COLOR,
            0,
            0,
            core::ptr::null_mut(),
        )
        .max(0) as usize
    }
}

pub(crate) fn sbt_object_clear(button: usize) {
    with_rec!(button, StatusButtonObjects, SboF, |r| r.mButtonObject = core::ptr::null_mut())
}
pub(crate) fn sbt_set_button(button: usize, index: u32) {
    with_rec!(button, StatusButton, SbbF, |r| r.mButton = index as u32)
}
pub(crate) fn sbt_set_unit_id(button: usize, id: u32) {
    with_rec!(button, StatusButton, SbbF, |r| r.mUnitID = id as u32)
}
pub(crate) fn sbt_draw_icon(button: usize) -> bool {
    with_rec!(button, StatusButton, SbbF, |r| r.mDrawIcon)
}
pub(crate) fn sbt_available(button: usize) -> bool {
    with_rec!(button, StatusButton, SbbF, |r| r.mAvailable)
}
pub(crate) fn sbt_show_count(button: usize) -> bool {
    with_rec!(button, StatusButton, SbbF, |r| r.mShowCount)
}
pub(crate) fn sbm_is_command(button: usize) -> bool {
    with_rec!(button, StatusButton, SbbF, |r| r.mIsCommand)
}

pub(crate) fn mm_set_show_flare(map: usize, show: bool) {
    with_rec!(map, MiniMap, MmF, |r| r.mShowFlare = show)
}
pub(crate) fn mm_set_flare_blink(map: usize, blink: bool) {
    with_rec!(map, MiniMap, MmF, |r| r.mFlareBlink = blink)
}
pub(crate) fn mm_show_flare(map: usize) -> bool {
    with_rec!(map, MiniMap, MmF, |r| r.mShowFlare)
}
pub(crate) fn mm_flare_blink(map: usize) -> bool {
    with_rec!(map, MiniMap, MmF, |r| r.mFlareBlink)
}

pub(crate) fn um_clear_u138(manager: usize) {
    with_rec!(manager, UiManager, UmF, |r| r.mU138 = 0)
}
pub(crate) fn um_set_in_editor(manager: usize) {
    with_rec!(manager, UiManager, UmF, |r| r.mInScenarioEditor = true)
}
pub(crate) fn um_in_editor(manager: usize) -> bool {
    with_rec!(manager, UiManager, UmF, |r| r.mInScenarioEditor)
}
pub(crate) fn um_clear_editor(manager: usize) {
    with_rec!(manager, UiManager, UmF, |r| r.mScenarioEditorForm = core::ptr::null_mut())
}

// ---- the improvement button's members, through its call record (`UPB(call)`), its pointer (`UPBB(button)`) or
// the status box's control (`SBX(call, ctl)`); the status bar's (an improvement button: its first base)

use crate::screens::hud_fields::{EeScreensStatusBoxCallObjects as BoxCall, EeScreensUpgradeCallObjects as UpCall};
use crate::screens::main_form_fields::EeScreensStatusBoxFields as BoxF;

/// The call record's button (`UPB(call)`: `EEUIBUpgradeCall::mButton`; the pointers are the record's first base).
pub(crate) fn up_button(call: usize) -> usize {
    // SAFETY: the shim's contract: a live EEUIBUpgradeCall
    unsafe { (*ui(call).cast::<UpCall>()).mButton as usize }
}

/// The status box's control `ctl` (`SBX(call, ctl)`: `GetBoxControl` on the call record's box; the box is its
/// record, at offset 0), 0 for none (the C++ would have crashed).
pub(crate) fn box_control(call: usize, ctl: i64) -> usize {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall (its pointers first) of a live box or NULL
    unsafe {
        let b = (*ui(call).cast::<BoxCall>()).mBox.cast::<BoxF>();
        if b.is_null() {
            0
        } else {
            (*b).control(ctl) as usize
        }
    }
}

pub(crate) fn up_attribute(call: usize) -> i64 {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mAttribute as i64)
}
pub(crate) fn up_set_attribute(call: usize, value: i64) {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mAttribute = value as i32)
}
pub(crate) fn up_level(call: usize) -> i64 {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mLevel as i64)
}
pub(crate) fn up_set_level(call: usize, value: i64) {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mLevel = value as i32)
}
/// `(int64_t)(long)mLastMessageTime`.
pub(crate) fn up_last_message(call: usize) -> i64 {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mLastMessageTime as i32 as i64)
}
/// `mLastMessageTime = (unsigned long)(long)value`.
pub(crate) fn up_set_last_message(call: usize, value: i64) {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mLastMessageTime = value as i32 as u32)
}
pub(crate) fn up_editor(call: usize) -> bool {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mScenarioEditor)
}
pub(crate) fn up_disabled(call: usize) -> bool {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mDisabled)
}
pub(crate) fn up_set_disabled(call: usize, value: bool) {
    with_rec!(up_button(call), Upgrade, UpF, |r| r.mDisabled = value)
}
pub(crate) fn up_bar_enabled(call: usize) -> bool {
    with_rec!(up_button(call), StatusBar, SbaF, |r| r.mEnabled)
}
pub(crate) fn up_bar_pressed(call: usize) -> bool {
    with_rec!(up_button(call), StatusBar, SbaF, |r| r.mPressed)
}
/// The upgrade op's `mPressed = a != 0` (`b` unread).
pub(crate) fn upx_bar_set_pressed(call: usize, a: i64, _b: i64) {
    with_rec!(up_button(call), StatusBar, SbaF, |r| r.mPressed = a != 0)
}

pub(crate) fn upb_set_num_queued(button: usize, value: i64) {
    with_rec!(button, Upgrade, UpF, |r| r.mNumQueued = value as i32)
}
pub(crate) fn upb_set_level(button: usize, value: i64) {
    with_rec!(button, Upgrade, UpF, |r| r.mLevel = value as i32)
}
pub(crate) fn upb_set_last_message(button: usize, value: u64) {
    with_rec!(button, Upgrade, UpF, |r| r.mLastMessageTime = value as u32)
}
pub(crate) fn upb_set_cost_label(button: usize, label: usize) {
    with_rec!(button, Upgrade, UpF, |r| r.mCostLabel = ui(label))
}
pub(crate) fn upb_set_disabled(button: usize, value: bool) {
    with_rec!(button, Upgrade, UpF, |r| r.mDisabled = value)
}

pub(crate) fn sb_upgrade_queued(call: usize, ctl: i64) -> i64 {
    match box_control(call, ctl) {
        0 => 0,
        c => with_rec!(c, Upgrade, UpF, |r| r.mNumQueued as i64),
    }
}
pub(crate) fn sb_upgrade_set_queued(call: usize, ctl: i64, count: i64) {
    match box_control(call, ctl) {
        0 => {}
        c => with_rec!(c, Upgrade, UpF, |r| r.mNumQueued = count as i32),
    }
}
pub(crate) fn sb_upgrade_attribute(call: usize, ctl: i64) -> i64 {
    match box_control(call, ctl) {
        0 => 0,
        c => with_rec!(c, Upgrade, UpF, |r| r.mAttribute as i64),
    }
}
pub(crate) fn sb_upgrade_set_attribute(call: usize, ctl: i64, value: i64) {
    match box_control(call, ctl) {
        0 => {}
        c => with_rec!(c, Upgrade, UpF, |r| r.mAttribute = value as i32),
    }
}
pub(crate) fn sb_upgrade_cost_label_clear(call: usize, ctl: i64) {
    match box_control(call, ctl) {
        0 => {}
        c => with_rec!(c, Upgrade, UpF, |r| r.mCostLabel = core::ptr::null_mut()),
    }
}
pub(crate) fn sb_bar_enabled(call: usize, ctl: i64, enabled: bool) {
    match box_control(call, ctl) {
        0 => {}
        c => with_rec!(c, StatusBar, SbaF, |r| r.mEnabled = enabled),
    }
}

// ---- the status button's members (through the form call record's button, `SBRB(rec)`, or its pointer)

use crate::screens::hud_direct::EeScreensFormCallObjects as FormCall;

/// The main game form call record's pointers (`R(rec)`: an `EEUIFMGFormCall`, whose first base they are).
fn form_call(rec: usize) -> *mut FormCall {
    ui(rec).cast::<FormCall>()
}

/// `SBRB(rec)`: the call record's status button.
pub(crate) fn call_button(rec: usize) -> usize {
    with_call(rec, |c| c.mButton as usize)
}

pub(crate) fn sbt_is_command(rec: usize) -> bool {
    with_rec!(call_button(rec), StatusButton, SbbF, |r| r.mIsCommand)
}
pub(crate) fn sbt_set_draw_icon(rec: usize, draw: bool) {
    with_rec!(call_button(rec), StatusButton, SbbF, |r| r.mDrawIcon = draw)
}
pub(crate) fn sbt_set_count(button: usize, count: i64) {
    with_rec!(button, StatusButton, SbbF, |r| r.mCount = count as i32)
}
pub(crate) fn sbt_set_command(button: usize, command: bool) {
    with_rec!(button, StatusButton, SbbF, |r| r.mIsCommand = command)
}
pub(crate) fn sbt_set_technology(button: usize, technology: i64) {
    with_rec!(button, StatusButton, SbbF, |r| r.mTechnology = technology as i32)
}
pub(crate) fn sbt_set_unit_type(button: usize, kind: u32) {
    with_rec!(button, StatusButton, SbbF, |r| r.mUnitType = kind as u32)
}

// ---- the main game form's (`R(rec)->mForm`, an `EEUIFMainGame*`), its call record's, its actions' (`EEARust`'s
// record), the mini map's action's, the right-drag command's, the user interface's, the status box call's

use crate::screens::game_actions::EeScreensGaFields as GaF;
use crate::screens::hud_fields::EeScreensCommandUnitsObjects as CuO;
use crate::screens::main_form_fields::{EeScreensMainFormFields as MfF, EeScreensMainFormObjects as MfO};
use crate::screens::ui_objects::EeScreensUserInterfaceFields as UiF;

/// `R(rec)->mForm`.
pub(crate) fn call_form(rec: usize) -> usize {
    with_call(rec, |c| c.mForm as usize)
}

pub(crate) fn mf_current_group(rec: usize) -> u32 {
    with_rec!(call_form(rec), MainForm, MfF, |r| r.mCurrentGroup as u32)
}
pub(crate) fn mff_strings_changed(form: usize) {
    with_rec!(form, MainForm, MfF, |r| r.mStringsChanged = true)
}
pub(crate) fn mf_picked_clear(rec: usize) {
    with_call(rec, |c| c.mPicked = core::ptr::null_mut())
}
pub(crate) fn mf_caster_clear(rec: usize) {
    with_call(rec, |c| c.mCaster = core::ptr::null_mut())
}
/// `MF(rec)->mBuild`'s technology (an `EEABuild`: its `EEARust` record's).
pub(crate) fn mf_build_tech(rec: usize) -> i64 {
    let build = with_rec!(call_form(rec), MainFormObjects, MfO, |r| r.mBuild);
    with_rec_ptr!(build, Action, GaF, |r| r.mTechnology as i64)
}
/// The mini map's action's mode (`(long)mode`, kept in the record's `int32_t`).
pub(crate) fn mm_action_mode(map: usize, mode: i64) {
    let action = with_rec!(map, MiniMap, MmF, |r| r.mAction);
    with_rec_ptr!(action, Action, GaF, |r| r.mMode = mode as i32)
}
pub(crate) fn mm_action_modifiers(map: usize, modifiers: u32) {
    let action = with_rec!(map, MiniMap, MmF, |r| r.mAction);
    with_rec_ptr!(action, Action, GaF, |r| r.mModifiers = modifiers)
}
pub(crate) fn quick_save_set_load(action: usize) {
    with_rec!(action, Action, GaF, |r| r.mIsLoad = true)
}
pub(crate) fn cu_set_listener(cu: usize, listener: usize) {
    with_rec!(cu, CommandUnits, CuO, |r| r.mListener = ui(listener))
}
pub(crate) fn cu_set_texture(cu: usize, texture: usize) {
    with_rec!(cu, CommandUnits, CuO, |r| r.mTexture = ui(texture))
}
pub(crate) fn uim_icon_bar_posted_clear(ui: usize) {
    with_rec!(ui, UserInterface, UiF, |r| r.mIconBarUpdatePosted = false)
}
/// `SBC(call).mTextures[index] = texture` (an index past the four: nothing).
pub(crate) fn sb_set_texture(call: usize, index: i64, texture: usize) {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall (its pointers first)
    let c = unsafe { &mut *ui(call).cast::<BoxCall>() };
    if let Some(slot) = usize::try_from(index).ok().and_then(|i| c.mTextures.get_mut(i)) {
        *slot = ui(texture);
    }
}
/// The status box call's unit (`(int64_t)mUnit`).
pub(crate) fn status_box_unit(call: Cpp) -> i64 {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall
    unsafe { (*call.cast::<BoxCall>()).mUnit as i64 }
}
/// The status box call's box has its third and fourth bars (`mCA8`, `mCAC` bound).
pub(crate) fn status_box_two_bars(call: Cpp) -> bool {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall of a live box (the box is its record)
    unsafe {
        let b = (*call.cast::<BoxCall>()).mBox.cast::<BoxF>();
        !(*b).mCA8.is_null() && !(*b).mCAC.is_null()
    }
}

// ---- the engine's subsystems' records (gGraphics', gMouse', gPhysics': each class's plain members, a base the
// RTS class's shim `ee_rts*cpp_fields` upcasts to; the globals are Rust's, gamecpp globals.rs)

use crate::rts::graphics::EeRtsGraphicsFields;
use crate::rts::mouse::EeRtsMouseFields;

/// `gGraphics->mIsPaused`, read afresh (the graphics thread writes it; ResumeGraphics polls it).
fn graphics_paused() -> bool {
    // SAFETY: the game's graphics object (the UI thread's calls run while it lives); the member is its record's
    unsafe {
        let f = crate::gamecpp::globals::get!(gGraphics).cast::<EeRtsGraphicsFields>();
        core::ptr::read_volatile(core::ptr::addr_of!((*f).mIsPaused).cast::<u8>()) != 0
    }
}

/// `gMouse`'s record `f` over `e`.
pub(crate) fn with_mouse<R>(e: impl FnOnce(&mut EeRtsMouseFields) -> R) -> R {
    // SAFETY: the game's mouse (alive while the UI runs): its record alone
    unsafe { e(&mut *crate::gamecpp::globals::get!(gMouse).cast::<EeRtsMouseFields>()) }
}

pub(crate) fn ug_graphics_paused() -> bool {
    graphics_paused()
}
pub(crate) fn uim_gfx_paused() -> bool {
    graphics_paused()
}
pub(crate) fn gfx_paused() -> bool {
    graphics_paused()
}
/// ResumeGraphics' poll (ui_objects_ffi.rs).
pub(crate) fn ui_graphics_paused() -> bool {
    graphics_paused()
}
/// `gMouse->mPointer = kind` (the cursor's, cursor_ffi.rs).
pub(crate) fn cur_set_pointer(kind: i32) {
    with_mouse(|m| m.mPointer = kind as i32)
}
pub(crate) fn mouse_shift_off() {
    with_mouse(|m| m.mShiftMode = false)
}
pub(crate) fn mouse_set_pointer(pointer: i32) {
    with_mouse(|m| m.mPointer = pointer as i32)
}
pub(crate) fn mm_pointer_clear() {
    with_mouse(|m| m.mPointer = 0)
}
pub(crate) fn mm_pointer() -> i64 {
    with_mouse(|m| m.mPointer as i64)
}
/// `gPhysics->mTimerRunning` (volatile: the simulation thread writes it).
pub(crate) fn ug_timer_running() -> bool {
    let f = crate::gamecpp::records::g_physics_rts();
    // SAFETY: the game's physics object; its record's member
    unsafe { core::ptr::read_volatile(core::ptr::addr_of!(f.mTimerRunning).cast::<u8>()) != 0 }
}

// ---- the world's objects: the units, their classes and upgrades, the tech nodes, the players, the options (the
// ee_sim views of their Rust records; a NULL object answers 0)

use ee_sim::world::{ClassView, NodeView, PlayerView, StatsView, UnitView, WorldRead, WorldView};

pub(crate) fn token() -> WorldRead {
    // SAFETY: the UI thread's calls run where the C++ shims read the same objects
    crate::gamecpp::records::world_read()
}

/// The unit `unit`'s view handed to `f` (`default` for 0).
pub(crate) fn with_unit<R>(unit: usize, default: R, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    let t = token();
    match crate::gamecpp::records::arena_unit_view(&t, unit as u64) {
        Some(u) => f(&u),
        None => default,
    }
}

/// The unit's complex unit's view (`unit->mComplexUnit`) handed to `f`.
fn with_complex<R>(unit: usize, default: R, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    let t = token();
    match crate::gamecpp::records::arena_unit_view(&t, unit as u64).and_then(|u| u.complex_unit()) {
        Some(c) => f(&c),
        None => default,
    }
}

/// The class upgrade `up`'s view handed to `f`.
fn with_stats<R>(up: usize, default: R, f: impl FnOnce(&StatsView<'_>) -> R) -> R {
    let t = token();
    // SAFETY: a live class upgrade or NULL
    match StatsView::of(&t, up as u64) {
        Some(s) => f(&s),
        None => default,
    }
}

/// The tech node `node`'s view handed to `f`.
fn with_node<R>(node: usize, default: R, f: impl FnOnce(&NodeView<'_>) -> R) -> R {
    let t = token();
    match NodeView::of(&t, node as u64) {
        Some(n) => f(&n),
        None => default,
    }
}

/// The tech node's data (`node->mData`) member `$f`.
macro_rules! node_data {
    ($node:expr, $default:expr, $f:ident) => {
        // SAFETY: live tech node data under WorldRead
        with_node($node, $default, |n| n.data().map_or($default, |d| d.$f))
    };
}

/// The call record's picked unit (`R(rec)->mPicked`).
fn call_picked(rec: usize) -> usize {
    with_call(rec, |c| c.mPicked as usize)
}

/// The status box call's unit (`SBC(call).mUnit`).
fn box_unit(call: usize) -> usize {
    status_box_unit(ui(call)) as usize
}

pub(crate) fn mg_unit_complex(unit: usize) -> usize {
    with_unit(unit, 0, |u| u.complex_unit_handle() as usize)
}
pub(crate) fn mg_unit_alive(unit: usize) -> bool {
    with_unit(unit, false, |u| u.hit_points() != 0)
}
pub(crate) fn sh_unit_has_complex(unit: usize) -> bool {
    with_unit(unit, false, |u| u.complex_unit_handle() != 0)
}
pub(crate) fn mg_unit_id(unit: usize) -> u32 {
    with_unit(unit, 0, |u| u.id())
}
pub(crate) fn mg_unit_class_type(unit: usize) -> u32 {
    with_unit(unit, 0, |u| u.class().map_or(0, |c| c.unit_type() as u32))
}
/// `mUnitClass->mCommands[index]` (0 past the nine).
pub(crate) fn mg_class_command(unit: usize, index: u32) -> u64 {
    with_unit(unit, 0, |u| {
        u.class().map_or(0, |c| c.unit_class().fields.mCommands.get(index as usize).map_or(0, |&v| v as u64))
    })
}
pub(crate) fn sh_unit_name_id(unit: usize) -> i64 {
    with_unit(unit, 0, |u| u.class().map_or(0, |c| c.unit_class().fields.mNameStringID as i64))
}
pub(crate) fn mf_picked_is_wall(rec: usize) -> bool {
    with_unit(call_picked(rec), false, |u| u.class().is_some_and(|c| c.wall()))
}
pub(crate) fn mf_picked_tile_x(rec: usize) -> i64 {
    with_unit(call_picked(rec), 0, |u| u.tile_xy().0)
}
pub(crate) fn mf_picked_tile_y(rec: usize) -> i64 {
    with_unit(call_picked(rec), 0, |u| u.tile_xy().1)
}
pub(crate) fn mg_complex_built(complex: usize) -> bool {
    with_unit(complex, false, |u| u.is_built())
}
pub(crate) fn mg_complex_commandable(complex: usize) -> bool {
    with_unit(complex, false, |u| u.commandable())
}
/// `(long)mPower`.
pub(crate) fn sbt_unit_power(unit: usize) -> i64 {
    with_unit(unit, 0, |u| u.power())
}
pub(crate) fn sb_gate_locked(call: usize) -> bool {
    with_complex(box_unit(call), false, |c| c.complex_fields().mIsLocked)
}
/// `mStats->mUnitClass->mArmor[index]` of the status box call's unit (0 past the six).
pub(crate) fn sb_stats_class_armor(call: usize, index: i64) -> i64 {
    with_unit(box_unit(call), 0, |u| {
        u.stats().and_then(|s| s.class()).map_or(0, |c| {
            let armor = c.unit_class().fields.mArmor;
            usize::try_from(index).ok().and_then(|i| armor.get(i).copied()).map_or(0, |v| v as i64)
        })
    })
}
/// `mStats->mArmor[index]` of the status box call's unit (0 past the six).
pub(crate) fn sb_stats_armor(call: usize, index: i64) -> f32 {
    with_unit(box_unit(call), 0.0, |u| {
        u.stats().map_or(0.0, |s| {
            let armor = s.upgrade().fields.mArmor;
            usize::try_from(index).ok().and_then(|i| armor.get(i).copied()).unwrap_or(0.0)
        })
    })
}
pub(crate) fn pt_upgrade_build_scale(up: usize) -> f32 {
    with_stats(up, 0.0, |s| s.upgrade().fields.mBuildTimeScale)
}
/// The complex unit's `mStats->mButton`.
pub(crate) fn unit_stats_button(unit: usize) -> usize {
    with_unit(unit, 0, |u| u.stats().map_or(0, |s| s.button_handle() as usize))
}

pub(crate) fn pt_node_makes_unit(node: usize) -> bool {
    node_data!(node, false, mMakesUnit)
}
/// `(int64_t)R(rec)->mNode->mData->mCalamity` (an `unsigned long`).
pub(crate) fn mf_node_calamity(rec: usize) -> i64 {
    let node = with_call(rec, |c| crate::tech_tree::objects::handle_of(c.mNode));
    node_data!(node, 0, mCalamity) as i64
}
pub(crate) fn sbt_node_kind(node: usize) -> i64 {
    node_data!(node, 0, mKind) as i64
}
pub(crate) fn sbt_node_class(node: usize) -> i64 {
    node_data!(node, 0, mUnitClass) as i64
}
pub(crate) fn sbt_node_makes_unit(node: usize) -> i64 {
    node_data!(node, false, mMakesUnit) as i64
}
pub(crate) fn sbt_node_calamity(node: usize) -> i64 {
    node_data!(node, 0, mCalamity) as i64
}
pub(crate) fn sbt_node_name_id(node: usize) -> i64 {
    node_data!(node, 0, mNameID) as i64
}
pub(crate) fn mg_node_object(node: usize) -> usize {
    with_node(node, 0, |n| n.fields().mButton.raw())
}
pub(crate) fn mg_node_allowed(node: usize) -> bool {
    with_node(node, false, |n| n.fields().mIsAllowed)
}

pub(crate) fn mg_player_observer(player: usize) -> bool {
    let t = token();
    // SAFETY: a live player or NULL
    { PlayerView::of(&t, player as u64) }.is_some_and(|p| p.observer())
}
pub(crate) fn mg_player_jit_on(player: usize) -> bool {
    let t = token();
    // SAFETY: as above
    { PlayerView::of(&t, player as u64) }.is_some_and(|p| p.player().fields.mJITManufacturing)
}

/// `gWorld.mPlayers[gWorld.mCurrentPlayer]`'s saved numbers (NULL for none).
fn current_player_saved() -> *mut ee_sim::world::player_fields::EeUnitsPlayerSaved {
    let t = token();
    WorldView::global(&t).and_then(|w| w.current_player()).map_or(core::ptr::null_mut(), |p| p.saved().ptr().cast_mut())
}
pub(crate) fn player_civilization_chosen() {
    let s = current_player_saved();
    if !s.is_null() {
        // SAFETY: the current player's record
        unsafe { (*s).mCivilizationChosen = true }
    }
}
pub(crate) fn player_civilization_locked() {
    let s = current_player_saved();
    if !s.is_null() {
        // SAFETY: as above
        unsafe { (*s).mCivilizationLocked = true }
    }
}

use crate::app::game_options::EeAppOptionsFields;

/// `gWorld.mGameOptions`' record (its base, at the object's start) over `f` (`default` without a world).
pub(crate) fn with_options<R>(default: R, f: impl FnOnce(&mut EeAppOptionsFields) -> R) -> R {
    let t = token();
    match WorldView::global(&t) {
        // SAFETY: the world's options object, whose plain members are its first base
        Some(w) => f(unsafe { &mut *ui(w.game_options_handle() as usize).cast::<EeAppOptionsFields>() }),
        None => default,
    }
}
/// `(int64_t)mResources` (an `unsigned long`).
pub(crate) fn sbt_game_resources() -> i64 {
    with_options(0, |o| o.mResources as i64)
}
pub(crate) fn ug_custom_civs() -> bool {
    with_options(false, |o| o.mAllowCustomCivs)
}
pub(crate) fn world_options_set_load_type(load_type: i32) {
    with_options((), |o| o.mLoadType = load_type as u32)
}
/// `gGameState.mGameOptions.mIsMultiplayer = false` (gGameStateIsMultiplayer is its address).
pub(crate) fn um_clear_multiplayer() {
    // SAFETY: the reference global's constant address of gGameState's bool member
    unsafe { *crate::gamecpp::global_objects::gGameStateIsMultiplayer.0 = 0 }
}
pub(crate) fn ui_mute_in_background() -> bool {
    // SAFETY: gGamePreferences.mSettings' plain members, a static object's
    unsafe { (*crate::gamecpp::global_objects::settings()).mMuteInBackground }
}

// ---- the button objects', the dialog messages', the selected groups' and the ghosts' records (`EE_REC` rows)

use ee_data::tables::EeDataButtonFields as ButtonF;
use ee_sim::units::obj_fields::EeUnitsGhostFields as GhostF;

pub(crate) fn mg_object_position(object: usize) -> i64 {
    with_rec!(object, ButtonObject, ButtonF, |r| r.mPosition as i64)
}
pub(crate) fn mg_object_id(object: usize) -> i64 {
    with_rec!(object, ButtonObject, ButtonF, |r| r.mID as i64)
}

/// `R(rec)->mMessage` (an `EESMDialogMessage*`).
fn call_message(rec: usize) -> usize {
    with_call(rec, |c| c.mMessage as usize)
}
pub(crate) fn mf_info_unit_type(rec: usize) -> u32 {
    ee_sim::ids::ScenarioMessageId::from_raw(call_message(rec) as u64)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mFields.mUnitType as u32))
        .unwrap_or(0)
}
/// `(int64_t)mDuration` (an `unsigned long`).
pub(crate) fn mf_info_duration(rec: usize) -> i64 {
    ee_sim::ids::ScenarioMessageId::from_raw(call_message(rec) as u64)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mFields.mDuration as i64))
        .unwrap_or(0)
}

use crate::screens::hud_direct::EeScreensCursorRead as CursorRead;

/// The cursor read state `CR(ctx)` over `f`.
fn with_cursor<R>(ctx: usize, f: impl FnOnce(&CursorRead) -> R) -> R {
    // SAFETY: the shim's contract: a live cursor read state
    f(unsafe { &*ui(ctx).cast::<CursorRead>() })
}

/// `(int32_t)CR(ctx)->mGroup->mKindFlags` (the selected group's).
pub(crate) fn cur_flags(ctx: usize) -> i32 {
    let group = with_cursor(ctx, |c| c.group as u64);
    ee_sim::units::group_obj::kind_flags_of(group)
}
/// `CR(ctx)->mTarget->mComplexUnit->mIsDisabled`.
pub(crate) fn cur_t_disabled(ctx: usize) -> bool {
    let target = with_cursor(ctx, |c| c.target as usize);
    with_complex(target, false, |c| c.complex_fields().mIsDisabled)
}

/// `gWorld.GetGhostUnit(ghost)`'s record read by `f` (`default` past the end: the C++ would have crashed).
fn with_ghost<R>(ghost: u32, default: R, f: impl FnOnce(&GhostF) -> R) -> R {
    let Some(g) = ee_sim::app::ghosts::at(ghost as usize).and_then(|g| crate::gamecpp::records::ghost(g.to_raw()))
    else {
        return default;
    };
    f(&g.fields)
}
pub(crate) fn ghost_can_place(ghost: u32) -> bool {
    with_ghost(ghost, false, |g| g.mCanPlace)
}
pub(crate) fn ghost_tile_x(ghost: u32) -> i64 {
    with_ghost(ghost, 0, |g| g.mTileX as i64)
}
pub(crate) fn ghost_tile_y(ghost: u32) -> i64 {
    with_ghost(ghost, 0, |g| g.mTileY as i64)
}
pub(crate) fn ghost_type(ghost: u32) -> u32 {
    let cid = with_ghost(ghost, None, |g| g.mUnitClass);
    let class = crate::gamecpp::records::class_handle(cid);
    let t = token();
    // SAFETY: the ghost's class, a live unit class or NULL
    { ClassView::of(&t, class as u64) }.map_or(0, |c| c.unit_type() as u32)
}

/// `reinterpret_cast<const UIDbDataForms*>(data)->mFormID` (`uint32_t` of the `int32_t`).
pub(crate) fn um_form_data_id(data: usize) -> u32 {
    // SAFETY: the shim's contract: a live form record
    unsafe { (*ui(data).cast::<ee_ui::formobj::DbForm>()).form_id as u32 }
}

// ---- gWorld's flags and counts, a unit's player and tile node, the form's mouse mode (the world's members the
// layout places; the form's record)

/// Reads a field from `gWorld`'s `WorldView` (`default` without a world).
macro_rules! world_query {
    ($($(#[$meta:meta])* $vis:vis fn $name:ident() -> $ret:ty = $default:expr, |$w:ident| $body:expr;)*) => {
        $(
            $(#[$meta])*
            $vis fn $name() -> $ret {
                let t = token();
                WorldView::global(&t).map_or($default, |$w| $body)
            }
        )*
    };
}

/// `gWorld.mGameScreenActive = active` (the world's record).
fn set_game_screen_active(active: bool) {
    crate::gamecpp::records::g_fields().mGameScreenActive = active;
}

pub(crate) fn ug_screen_active(active: bool) {
    set_game_screen_active(active)
}
pub(crate) fn uim_screen_active() {
    set_game_screen_active(true)
}

world_query! {
    pub(crate) fn loading_saved_game() -> bool = false, |w| w.loading_saved_game();
    pub(crate) fn game_screen_active() -> bool = false, |w| w.game_screen_active();
    pub(crate) fn mf_user_paused() -> bool = false, |w| w.user_paused();
    pub(crate) fn mf_using_carbon() -> bool = false, |w| w.using_carbon();
    /// `(int32_t)gWorld.mNumberOfWondersToWin` (the panel groups' value, panel_groups_ffi.rs).
    pub(crate) fn group_wonders_to_win() -> i32 = 0, |w| w.wonders_to_win() as i32;
    /// `gWorld.mMap`'s RTS record's width (0 without a map).
    pub(crate) fn mm_map_width() -> i32 = 0, |w| w.map().map_or(0, |m| m.as_map().rts.mL195614);
    /// `gWorld.mMap`'s RTS record's height (0 without a map).
    pub(crate) fn mm_map_height() -> i32 = 0, |w| w.map().map_or(0, |m| m.as_map().rts.mL195610);
    /// `gWorld.mMap`'s RTS record's size (0 without a map).
    pub(crate) fn mm_map_size() -> i32 = 0, |w| w.map().map_or(0, |m| m.as_map().rts.mSize);
    /// `(int32_t)gWorld.GetCurrentPlayer()->mPlayerID` (0 without a world or a current player).
    fn current_player_id() -> i32 = 0, |w| w.current_player().map_or(0, |p| p.id() as i32);
}
/// The unit's `mPlayer`.
pub(crate) fn mg_unit_player(unit: usize) -> usize {
    with_unit(unit, 0, |u| u.player().map_or(0, |p| p.handle() as usize))
}
/// `CR(ctx)->mTarget->mTileNode != NULL`.
pub(crate) fn cur_t_on_tile(ctx: usize) -> bool {
    let target = with_cursor(ctx, |c| c.target as usize);
    with_unit(target, false, |u| u.has_tile_node())
}
/// `(int64_t)mMouseModes[mUIState]` of the call record's form (0 for a state past the modes).
pub(crate) fn mf_mouse_mode(rec: usize) -> i64 {
    with_rec!(call_form(rec), MainForm, MfF, |r| {
        usize::try_from(r.mUIState).ok().and_then(|s| r.mMouseModes.get(s)).map_or(0, |&m| m as i64)
    })
}

// ---- the call records' pointers (`R(rec)`, `CR(ctx)`, `UMCALL(call)`), the main group's mode, the form's, the
// improvement button's, the status button's and the mini map's records, the camera's zoom (LLE/UI round 4, fork D)

use crate::screens::hud_fields::EeScreensManagerCallObjects as ManagerCall;
use crate::screens::main_form_fields::EeScreensMainGroupFields as GroupFields;

/// The call record `R(rec)`'s pointers over `f`.
fn with_call<R>(rec: usize, f: impl FnOnce(&mut FormCall) -> R) -> R {
    // SAFETY: the shim's contract: a live call record (`EEUIFMGFormCall`, whose first base the pointers are)
    f(unsafe { &mut *form_call(rec) })
}

pub(crate) fn mf_has_wall(rec: usize) -> bool {
    with_call(rec, |c| !c.mWall.is_null())
}
pub(crate) fn mf_first_clear(rec: usize) {
    with_call(rec, |c| c.mFirst = core::ptr::null_mut())
}
pub(crate) fn mf_has_first(rec: usize) -> bool {
    with_call(rec, |c| !c.mFirst.is_null())
}
pub(crate) fn mf_unit(rec: usize) -> usize {
    with_call(rec, |c| c.mUnit as usize)
}
pub(crate) fn mf_has_caster(rec: usize) -> bool {
    with_call(rec, |c| !c.mCaster.is_null())
}
pub(crate) fn mf_has_node(rec: usize) -> bool {
    with_call(rec, |c| c.mNode.is_some())
}
pub(crate) fn mf_has_calamity(rec: usize) -> bool {
    with_call(rec, |c| !c.mCalamity.is_null())
}
pub(crate) fn mf_has_media_old(rec: usize) -> bool {
    with_call(rec, |c| !c.mOldMedia.is_null())
}
pub(crate) fn mf_has_media(rec: usize) -> bool {
    with_call(rec, |c| !c.mMedia.is_null())
}
/// `EEDamageFactor(a, b)`: the damage table's checked read (was EEUserInterface.cpp's ee_screenscpp_md_damage).
pub(crate) fn md_damage(a: i64, b: i64) -> f32 {
    ee_sim::combat::damage_table::ee_combat_damage_factor(a as i32, b as i32)
}
pub(crate) fn md_has_picked(rec: usize) -> bool {
    with_call(rec, |c| !c.mPicked.is_null())
}
/// `CR(ctx)->mTarget != NULL`.
pub(crate) fn cur_has_target(ctx: usize) -> bool {
    with_cursor(ctx, |c| !c.target.is_null())
}
/// `UMCALL(call).mManager` (the pointers are the call record's first base).
pub(crate) fn um_call_manager(call: usize) -> usize {
    // SAFETY: the shim's contract: a live EEUIManagerCall
    unsafe { (*ui(call).cast::<ManagerCall>()).mManager as usize }
}
/// `MG(group)->mMode` (the record is EEUIFMGMainGroup's only base, at its start: the class has no vtable).
pub(crate) fn mg_mode(group: usize) -> i64 {
    // SAFETY: the shim's contract: a live main group
    unsafe { (*ui(group).cast::<GroupFields>()).mMode as i64 }
}
/// `MF(rec)->mBuild->mIsQueued = queued` (an `EEABuild`: its `EEARust` record's).
pub(crate) fn build_set_queued(rec: usize, queued: bool) {
    let build = with_rec!(call_form(rec), MainFormObjects, MfO, |r| r.mBuild);
    with_rec_ptr!(build, Action, GaF, |r| r.mIsQueued = queued as u8)
}
/// `R(rec)->mFirst->mUnitID == MF(rec)->mCalamity->mCasterID` (false without a first unit or a calamity action).
pub(crate) fn md_is_caster(rec: usize) -> bool {
    let first = with_call(rec, |c| c.mFirst as usize);
    let calamity = with_rec!(call_form(rec), MainFormObjects, MfO, |r| r.mCalamity);
    if calamity.is_null() {
        return false;
    }
    let caster = with_rec_ptr!(calamity, Action, GaF, |r| r.mCasterID);
    with_unit(first, false, |u| u.id() == caster as u32)
}
/// `MFB(form)->mUnitInfoBackground`.
pub(crate) fn mfb_unit_info(form: usize) -> usize {
    with_rec!(form, MainFormObjects, MfO, |r| r.mUnitInfoBackground as usize)
}
pub(crate) fn upb_cost_label(button: usize) -> usize {
    with_rec!(button, Upgrade, UpF, |r| r.mCostLabel as usize)
}
/// `SBRB(rec)->mButtonObject != NULL`.
pub(crate) fn sbt_has_object(rec: usize) -> bool {
    with_rec!(call_button(rec), StatusButtonObjects, SboF, |r| !r.mButtonObject.is_null())
}
pub(crate) fn sbt_object(button: usize) -> usize {
    with_rec!(button, StatusButtonObjects, SboF, |r| r.mButtonObject as usize)
}
/// `mF138 = mF134 = value`.
pub(crate) fn sbt_set_f13x(button: usize, value: f32) {
    with_rec!(button, StatusButton, SbbF, |r| {
        r.mF134 = value;
        r.mF138 = value;
    })
}
/// The four camera lines' flags.
pub(crate) fn mm_set_lines(map: usize, draw: bool) {
    with_rec!(map, MiniMap, MmF, |r| {
        r.mDrawLine0 = draw;
        r.mDrawLine1 = draw;
        r.mDrawLine2 = draw;
        r.mDrawLine3 = draw;
    })
}
pub(crate) fn mm_action(map: usize) -> usize {
    with_rec!(map, MiniMap, MmF, |r| r.mAction as usize)
}
/// `gWorld.mCameraControl.mZoom` (0 before the camera exists).
pub(crate) fn cu_camera_zoom() -> f32 {
    let f = crate::gamecpp::camera_io::fields();
    if f.is_null() {
        return 0.0;
    }
    // SAFETY: the world's camera's record
    unsafe { (*f).mZoom }
}

// ---- the unit classes' members (`gUnitClassTable[i]`, a unit's or the call's unit's class: ee_sim's class views),
// the map's size (LLE/UI round 4, fork D). A missing class answers 0 (the C++ would have crashed).

use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};

/// `gUnitClassTable[index]`'s view over `f` (`default` for an empty slot or an index past the table).
fn with_class_at<R>(index: i64, default: R, f: impl FnOnce(&ClassView<'_>) -> R) -> R {
    let t = token();
    match usize::try_from(index).ok().and_then(|i| ClassView::by_index(&t, i)) {
        Some(c) => f(&c),
        None => default,
    }
}
/// The unit's class's view over `f`.
fn with_unit_class<R>(unit: usize, default: R, f: impl FnOnce(&ClassView<'_>) -> R) -> R {
    with_unit(unit, None, |u| u.class().map(|c| f(&c))).unwrap_or(default)
}

pub(crate) fn uh_class_exists(index: i32) -> bool {
    with_class_at(index as i64, false, |_| true)
}
pub(crate) fn uh_class_enabled(index: i32) -> bool {
    with_class_at(index as i64, false, |c| c.unit_class().fields.mIsEnabled)
}
pub(crate) fn uh_class_placeable(index: i32) -> bool {
    with_class_at(index as i64, false, |c| c.unit_class().fields.mIsPlayerPlaceable)
}
pub(crate) fn uh_class_category(index: i32) -> i32 {
    with_class_at(index as i64, 0, |c| c.category() as i32)
}
pub(crate) fn uh_class_type(index: i32) -> i32 {
    with_class_at(index as i64, 0, |c| c.unit_type() as i32)
}
/// `(int64_t)gUnitClassTable[(long)class]->mNameStringID`.
pub(crate) fn sh_class_name_id(unit_class: i64) -> i64 {
    with_class_at(unit_class as i32 as i64, 0, |c| c.unit_class().fields.mNameStringID as i64)
}
pub(crate) fn sh_class_epoch(unit_class: i64) -> i64 {
    with_class_at(unit_class as i32 as i64, 0, |c| c.unit_class().fields.mEpoch as i64)
}
/// `(int64_t)mFamily` (an `unsigned long`).
pub(crate) fn sh_class_family(unit_class: i64) -> i64 {
    with_class_at(unit_class as i32 as i64, 0, |c| c.family() as i64)
}
/// The unit's class turns (`mAngularAcceleration > 0`).
pub(crate) fn sh_unit_turns(unit: usize) -> bool {
    with_unit_class(unit, false, |c| c.unit_class().fields.mAngularAcceleration > 0.0)
}
pub(crate) fn mg_complex_airport(complex: usize) -> bool {
    with_unit_class(complex, false, |c| c.unit_type() == EEUnitTypeID::kUnitTypeAirport as u64)
}
/// The status box call's unit is a gate.
pub(crate) fn sb_is_gate_fill(call: usize) -> bool {
    with_unit_class(box_unit(call), false, |c| c.category() == EEUnitCategory::kUnitCategoryGate as u64)
}
pub(crate) fn sbt_class_naval_building(class: usize) -> bool {
    let t = token();
    // SAFETY: the shim's contract: a live unit class or NULL
    { ClassView::of(&t, class as u64) }
        .is_some_and(|c| c.category() == EEUnitCategory::kUnitCategoryNavalBuilding as u64)
}
/// The unit's class's improvement factor of the call's button's attribute (None past the factors or without one).
fn up_factor(call: usize, unit: usize) -> Option<ee_data::tables::EeDataUpgradeFactor> {
    let attribute = usize::try_from(up_attribute(call)).ok()?;
    with_unit_class(unit, None, |c| {
        let improvements = c.links().mImprovements;
        if improvements.is_null() {
            return None;
        }
        // SAFETY: the class's improvements record, live with the class
        unsafe { (*improvements.as_ptr()).mFactors.get(attribute).copied() }
    })
}
/// `mUnitClass->mImprovements->mFactors[UPB(call)->mAttribute].mOffset`.
pub(crate) fn up_step(call: usize, unit: usize) -> f32 {
    up_factor(call, unit).map_or(0.0, |f| f.mOffset)
}
pub(crate) fn up_cost_factor(call: usize, unit: usize) -> f32 {
    up_factor(call, unit).map_or(0.0, |f| f.mScale)
}
/// `gUnitClassTable[R(rec)->mNode->mData->mUnitClass] != NULL`.
pub(crate) fn mf_node_class_exists(rec: usize) -> bool {
    let node = with_call(rec, |c| crate::tech_tree::objects::handle_of(c.mNode));
    let class = node_data!(node, -1, mUnitClass) as i64;
    with_class_at(class, false, |_| true)
}

// ---- the call record's wall and gate placements (`R(rec)->mWall`, `R(rec)->mGate`: the Rust records), handed to
// placement_ffi.rs' members (LLE/UI round 4, fork D)

#[cfg(not(test))]
use crate::screens::placement_ffi as placement;

#[cfg(not(test))]
pub(crate) fn mf_wall_cancel(rec: usize) {
    // SAFETY: the shim's contract: the call record's live wall placement
    unsafe { placement::ee_screens_wall_cancel(with_call(rec, |c| c.mWall.cast())) }
}
#[cfg(not(test))]
pub(crate) fn mf_gate_cancel(rec: usize) {
    // SAFETY: as above, its gate placement
    unsafe { placement::ee_screens_gate_cancel(with_call(rec, |c| c.mGate.cast())) }
}
#[cfg(not(test))]
pub(crate) fn mf_wall_build(rec: usize) {
    // SAFETY: as above
    unsafe { placement::ee_screens_wall_build(with_call(rec, |c| c.mWall.cast())) }
}
#[cfg(not(test))]
pub(crate) fn mf_gate_build(rec: usize, x: f32, y: f32, direction: i32) {
    // SAFETY: as above
    unsafe { placement::ee_screens_gate_build(with_call(rec, |c| c.mGate.cast()), x, y, direction) }
}
#[cfg(not(test))]
pub(crate) fn md_gate_clear(rec: usize) {
    // SAFETY: as above
    unsafe { placement::ee_screens_gate_clear_ghosts(with_call(rec, |c| c.mGate.cast())) }
}

// ---- the main game form's wall and gate placements (`MF(rec)->mBuildWall`, `mBuildGate`: its objects record's)
// (LLE/UI round 4, fork D)

use crate::screens::mouse_modes::{EeScreensBuildGateFields as GateF, EeScreensBuildWallFields as WallF};

/// The call record's form's wall placement over `f`.
fn with_wall<R>(rec: usize, f: impl FnOnce(&mut WallF) -> R) -> R {
    with_rec!(call_form(rec), MainFormObjects, MfO, |r| f(&mut r.mBuildWall))
}
/// The call record's form's gate placement over `f`.
fn with_gate<R>(rec: usize, f: impl FnOnce(&mut GateF) -> R) -> R {
    with_rec!(call_form(rec), MainFormObjects, MfO, |r| f(&mut r.mBuildGate))
}

pub(crate) fn mf_wall_start_x(rec: usize) -> f32 {
    with_wall(rec, |w| w.start.x)
}
pub(crate) fn mf_wall_start_y(rec: usize) -> f32 {
    with_wall(rec, |w| w.start.y)
}
pub(crate) fn mf_wall_set_technology(rec: usize, technology: i32) {
    with_wall(rec, |w| w.technology = technology)
}
pub(crate) fn mf_gate_set_technology(rec: usize, technology: i32) {
    with_gate(rec, |g| g.technology = technology)
}
/// `mBuildGate.mUnitClass = gUnitClassTable[R(rec)->mNode->mData->mUnitClass]` (NULL without a node or a class).
pub(crate) fn mf_gate_class_from_node(rec: usize) {
    let node = with_call(rec, |c| crate::tech_tree::objects::handle_of(c.mNode));
    let class = with_class_at(node_data!(node, -1, mUnitClass) as i64, 0, |c| c.handle() as usize);
    with_gate(rec, |g| g.unit_class = ui(class))
}
#[cfg(not(test))]
pub(crate) fn mf_wall_initialize(rec: usize) {
    let player = current_player_id();
    // SAFETY: the form's live wall placement
    with_wall(rec, |w| unsafe { placement::ee_screens_wall_initialize(w, player) })
}
#[cfg(not(test))]
pub(crate) fn mf_gate_initialize(rec: usize) {
    let player = current_player_id();
    // SAFETY: the form's live gate placement
    with_gate(rec, |g| unsafe { placement::ee_screens_gate_initialize(g, player) })
}
#[cfg(not(test))]
pub(crate) fn mf_wall_terminate(rec: usize) {
    // SAFETY: as above
    with_wall(rec, |w| unsafe { placement::ee_screens_wall_terminate(w) })
}
#[cfg(not(test))]
pub(crate) fn mf_gate_terminate(rec: usize) {
    // SAFETY: as above
    with_gate(rec, |g| unsafe { placement::ee_screens_gate_terminate(g) })
}
/// `(int64_t)mBuildGate.mDirection`.
pub(crate) fn mf_gate_direction(rec: usize) -> i64 {
    with_gate(rec, |g| g.direction as i64)
}
pub(crate) fn mf_set_gate_direction(rec: usize, value: i64) {
    with_gate(rec, |g| g.direction = value as i32)
}
/// `(int64_t)mBuildWall.mState` (an unsigned 32-bit state).
pub(crate) fn mf_wall_state(rec: usize) -> i64 {
    with_wall(rec, |w| w.state as i64)
}
pub(crate) fn mf_set_wall_state(rec: usize, value: i64) {
    with_wall(rec, |w| w.state = value as u32)
}
/// The form's gate ghosts cleared (`MGF(form)`: the form, its UIForm base first).
#[cfg(not(test))]
pub(crate) fn sc_mg_clear_gate_ghosts(form: usize) {
    // SAFETY: the form's live gate placement
    with_rec!(form, MainFormObjects, MfO, |r| unsafe { placement::ee_screens_gate_clear_ghosts(&mut r.mBuildGate) })
}

// ---- the portrait's unit (its record's `mUnitID`: the unit handle's id, resolved through the unit registry)
// (LLE/UI round 4, fork D)

/// The id of no unit (`EEUnitHandle::kNone`).
const NO_UNIT: u32 = 0xffff_ffff;

/// The portrait's unit (`mUnit.Get()`: NULL for none or a unit no longer registered).
fn pt_unit(p: usize) -> usize {
    let id = with_rec!(p, Portrait, PtF, |r| r.mUnitID);
    crate::rts::units::ee_rts_unit_resolve(id) as usize
}
pub(crate) fn pt_has_unit(p: usize) -> bool {
    pt_unit(p) != 0
}
/// `mUnit = unit` (the unit's id, none for NULL).
pub(crate) fn pt_set_unit(p: usize, unit: usize) {
    let id = if unit == 0 { NO_UNIT } else { with_unit(unit, NO_UNIT, |u| u.id()) };
    with_rec!(p, Portrait, PtF, |r| r.mUnitID = id)
}
/// `mButton = mUnit->mStats->mButton`.
pub(crate) fn pt_button_take(p: usize) {
    let button = unit_stats_button(pt_unit(p));
    with_rec!(p, Portrait, PtF, |r| r.mButton = ui(button))
}
pub(crate) fn pt_unit_hp_positive(p: usize) -> bool {
    with_unit(pt_unit(p), false, |u| u.hit_points() > 0)
}
pub(crate) fn pt_unit_on_tile(p: usize) -> bool {
    with_unit(pt_unit(p), false, |u| u.has_tile_node())
}
/// `mUnit->mComplexUnit`.
pub(crate) fn pt_unit_complex_field(p: usize) -> usize {
    mg_unit_complex(pt_unit(p))
}

// ---- the shell control's slots (its record `EeScreensShellSlots`, from the `UIControl*` the calls hand over)
// (LLE/UI round 4, fork D)

use crate::screens::hud_fields::EeScreensShellSlots as SlotsF;

/// `mSlots[slot]` (0 past the four).
pub(crate) fn shell_slot(control: usize, slot: u32) -> usize {
    with_rec!(control, ShellSlots, SlotsF, |r| r.mSlots.get(slot as usize).map_or(0, |&p| p as usize))
}
pub(crate) fn shell_clear_slot(control: usize, slot: u32) {
    sf_slot_set(control, slot, 0)
}
/// `mSlots[slot] = value` (nothing past the four).
pub(crate) fn sf_slot_set(control: usize, slot: u32, value: usize) {
    with_rec!(control, ShellSlots, SlotsF, |r| {
        if let Some(p) = r.mSlots.get_mut(slot as usize) {
            *p = ui(value);
        }
    })
}
/// The slots' address.
pub(crate) fn sf_slots(control: usize) -> usize {
    with_rec!(control, ShellSlots, SlotsF, |r| r.mSlots.as_mut_ptr() as usize)
}

// ---- the generic background's tint (its record's `mColor`) (LLE/UI round 4, fork D)

/// `mColor = *color` (a `GEColor`: three floats).
pub(crate) fn gb_set_color(bg: usize, color: usize) {
    // SAFETY: the shim's contract: a live colour
    let c = unsafe { *ui(color).cast::<[f32; 3]>() };
    with_rec!(bg, Background, BgF, |r| r.mColor = c)
}
/// `&mColor`.
pub(crate) fn gb_color(bg: usize) -> usize {
    with_rec!(bg, Background, BgF, |r| r.mColor.as_mut_ptr() as usize)
}

// ---- the status box's icons (hud_fields.rs' `ee_screens_icon_bitmap`), the portrait's draw setup (hud_draw.rs),
// the cursor's target's targetability (ee_sim's): Rust's own functions, called directly (LLE/UI round 4, fork D)

use crate::screens::hud_fields::ee_screens_icon_bitmap;

/// `&ee_screens_icon_bitmap(icon)->mRectangle`.
pub(crate) fn sb_icon_rect(icon: i64) -> usize {
    // SAFETY: the icon's live record (ee_screens_icon_bitmap aborts past the icons)
    unsafe { core::ptr::addr_of_mut!((*ee_screens_icon_bitmap(icon)).mRectangle) as usize }
}
/// `mRectangle = GERectangle(left, top, right, bottom)`.
pub(crate) fn sb_set_rect(icon: i64, left: f32, top: f32, right: f32, bottom: f32) {
    // SAFETY: as above
    unsafe {
        (*ee_screens_icon_bitmap(icon)).mRectangle = ee_base::math::types::GeRectangle { bottom, left, right, top };
    }
}
/// The icon's `mBitmap`.
pub(crate) fn sb_bitmap(icon: i64) -> usize {
    // SAFETY: as above
    unsafe { (*ee_screens_icon_bitmap(icon)).mBitmap as usize }
}
pub(crate) fn sb_bitmap_clear(icon: i64) {
    // SAFETY: as above
    unsafe { (*ee_screens_icon_bitmap(icon)).mBitmap = core::ptr::null_mut() }
}
/// `ee_screens_portrait_draw_init(p, p->mPortrait, rect)`.
#[cfg(not(test))]
pub(crate) fn pt_draw_init(p: usize, rect: crate::screens::game_cpp::EeScreensShimF32Out) {
    let bitmap = with_rec!(p, Portrait, PtF, |r| r.mPortrait);
    // SAFETY: the shim's contract: a live portrait, its bitmap, the rectangle's four floats
    unsafe { crate::screens::hud_draw::ee_screens_portrait_draw_init(ui(p), bitmap, rect.0) }
}
/// `ee_units_uu_targetable(0, CR(ctx)->mTarget->mUnitClass, 0)` (false without a target).
pub(crate) fn cur_t_targetable(ctx: usize) -> bool {
    let target = with_cursor(ctx, |c| c.target as usize);
    let class = with_unit(target, 0, |u| u.class().map_or(0, |c| c.handle()));
    ee_sim::units::uu_ffi::ee_units_uu_targetable(0, class, 0) != 0
}

// ---- the actions' and the chat log's Rust functions, called directly (LLE/UI round 4, fork D)

#[cfg(not(test))]
pub(crate) fn actions_process() {
    crate::screens::actions_ffi::ee_screens_actions_process()
}
#[cfg(not(test))]
pub(crate) fn chat_log_clear() {
    crate::screens::chat_log_ffi::ee_screens_chat_log_clear()
}
