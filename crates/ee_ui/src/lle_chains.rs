// The host ops that were a C++ chain of non-virtual forwarders (LLE/UI round 2, pass 2): `GetForm()->GetManager()->
// GetScreen()`, `theForm->GetTabStop()`, a control's or a background's member. Every link was a C++ forwarder of one
// inward call on a Rust object (a form's `ee_ui_form_call`, a manager's, a group's, a control's record), so the op
// makes those calls itself through [`crate::direct`], which finds each Rust object by the C++ pointer the op holds.
// The virtuals (a game class may override them) stay C++ shims. Included by lle_hosts.rs as `chains`.

// the ops that only call (`... * 0`: the C++ case's statement, then 0)
#![allow(clippy::erasing_op)]

use core::ffi::c_void;

use crate::bgobj::EeUiBackgroundFields;
use crate::controlobj::{EeUiControlCall as C, EeUiControlFields};
use crate::direct::{self, Cpp, Kind};
use crate::formobj::EeUiFormCall as F;
use crate::groupobj::EeUiEntityGroupCall as G;
use crate::managerobj::EeUiManagerCall as M;
use crate::rect::{um_floor, UiRect};

/// A host op of the chains: `o` the host's object, `a`..`d` its numbers, `f` its floats.
macro_rules! ops {
    ($( $(#[$m:meta])* $name:ident => |$o:ident, $a:ident, $b:ident, $f:ident| $e:expr; )*) => {$(
        $(#[$m])*
        #[allow(unused_variables, unused_unsafe, clippy::unnecessary_cast)]
        pub(crate) fn $name($o: *mut c_void, $a: isize, $b: isize, _c: isize, _d: isize, $f: &mut [f32]) -> isize {
            // SAFETY: the host contract
            unsafe { $e }
        }
    )*};
}

fn p(x: isize) -> Cpp {
    x as Cpp
}
/// An `unsigned long` answer as the C++ case widened it.
fn ul(x: isize) -> isize {
    x as u32 as isize
}
/// A `bool` answer.
fn bl(x: isize) -> isize {
    (x != 0) as isize
}
/// The floats `f[0..4]` (a rectangle in GERectangle's order, a point, a colour), copied for the call as the C++
/// forwarder's `UIF4` was.
fn f4(f: &[f32]) -> [f32; 4] {
    [f[0], f[1], f[2], f[3]]
}
/// `f[0..n] = v[0..n]`.
fn put(f: &mut [f32], v: &[f32]) {
    f[..v.len()].copy_from_slice(v);
}
fn put_rect(f: &mut [f32], r: &UiRect) {
    put(f, &[r.bottom, r.left, r.right, r.top]);
}

/// The record of the control `c`, read by `g` (0 for an unknown control).
fn ctl<R: Default>(c: Cpp, g: impl FnOnce(&mut EeUiControlFields) -> R) -> R {
    direct::with_fields(c, g).unwrap_or_default()
}
/// The control `c`'s form (`GetForm()`).
fn form_of(c: Cpp) -> Cpp {
    ctl(c, |r| r.mForm as usize) as Cpp
}
/// The form's manager (`GetManager()`).
fn mgr(form: Cpp) -> Cpp {
    form_call(form, F::Manager, 0, 0) as Cpp
}
fn form_call(form: Cpp, call: F, a: isize, b: isize) -> isize {
    direct::form_call(form, call, a, b)
}
/// A form call with the op's floats (a copy: the forwarder's rectangle).
fn form_f(form: Cpp, call: F, a: isize, b: isize, f: &[f32]) -> isize {
    let mut v = f4(f);
    direct::form_call_f(form, call, a, b, &mut v)
}
fn mgr_call(m: Cpp, call: M, a: isize, b: isize, c: isize) -> isize {
    direct::manager_call(m, call, a, b, c)
}
fn mgr_f(m: Cpp, call: M, a: isize, f: &[f32]) -> isize {
    let mut v = f4(f);
    direct::manager_call_f(m, call, a, 0, 0, &mut v)
}
fn ctl_call(c: Cpp, call: C, a: isize) -> isize {
    direct::control_call(c, call, a, 0)
}
fn ctl_f(c: Cpp, call: C, f: &[f32]) -> isize {
    let mut v = f4(f);
    direct::control_call_f(c, call, 0, 0, &mut v)
}
/// `f[0..4] = form->GetRectangle()`.
fn form_rect(form: Cpp, f: &mut [f32]) {
    if let Some(o) = direct::form(form) {
        put_rect(f, &crate::formobj::form_rect_of(&o));
    }
}
/// `*(GE2DPoint*)f = form->GetMouseLocation()`.
fn form_mouse(form: Cpp, f: &mut [f32]) {
    if let Some(o) = direct::form(form) {
        let p = crate::formobj::form_mouse_of(&o);
        put(f, &[p.x, p.y]);
    }
}
/// The form's mouse location's x (`i` 0) or y (1).
pub(crate) fn form_mouse_at(form: Cpp, i: usize) -> f32 {
    let mut v = [0.0f32; 4];
    form_mouse(form, &mut v);
    v[i]
}
/// `UMFloor(GetRectangle().GetWidth() + 1.0f)` of the control `c` (`GetWidth()`).
fn ctl_width(c: Cpp) -> u32 {
    ctl(c, |r| um_floor(r.mRectangle.width() + 1.0) as u32)
}
/// The record of the background `bg` (a `UIBackground*`), read by `g`.
fn bg<R: Default>(bg: Cpp, g: impl FnOnce(&EeUiBackgroundFields) -> R) -> R {
    direct::with_background(bg, g).unwrap_or_default()
}
/// A background's once-virtual member `slot` (bgobj.rs `EeUiBgSlot`; `f` the rectangle for a draw).
fn bg_virtual(bg: Cpp, slot: crate::bgobj::EeUiBgSlot, f: &[f32]) -> isize {
    let r = direct::background_fields(bg);
    if r.is_null() {
        return 0;
    }
    let ptr = if f.is_empty() { core::ptr::null() } else { f.as_ptr() };
    // SAFETY: a live background record; f the host's four floats
    unsafe { crate::bgobj::ee_ui_bg_virtual(r, slot, ptr) }
}
/// `this->DrawTiledBackground(rect f, a, b, c, d, f[4], f[5])` (o the background record; the one body, Rust's).
pub(crate) fn bg_tiled(o: *mut c_void, a: isize, b: isize, c: isize, d: isize, f: &mut [f32]) -> isize {
    let mut w = [f[0], f[1], f[2], f[3], f32::from_bits(c as u32), f32::from_bits(d as u32), f[4], f[5]];
    // SAFETY: the host contract
    unsafe {
        crate::bgobj::ee_ui_bg_call(
            o as *mut EeUiBackgroundFields,
            crate::bgobj::EeUiBgCall::DrawTiled,
            ul(a),
            ul(b),
            w.as_mut_ptr(),
        ) as i32 as isize
    }
}
/// The form of the background record `o` (the host's object).
unsafe fn bg_form(o: *mut c_void) -> Cpp {
    // SAFETY: the host contract: `o` a live background record
    unsafe { (*(o as *const EeUiBackgroundFields)).mForm }
}

ops! {
    // ---- the backgrounds' (o the record)
    /// `theForm->AddBackground(static_cast<UIBackground*>(r))`.
    bg_add => |o, a, b, f| form_call(bg_form(o), F::AddBackground, (*(o as *const EeUiBackgroundFields)).mCpp as isize, 0) * 0;
    /// `theForm->GetUseExclusiveCoords()`.
    bg_exclusive => |o, a, b, f| bl(form_call(bg_form(o), F::UseExclusiveCoords, 0, 0));
    /// `theForm == m->GetCurrentForm()`.
    bg_form_current => |o, a, b, f| (mgr_call(mgr(bg_form(o)), M::CurrentForm, 0, 0, 0) == bg_form(o) as isize) as isize;
    /// `a ? theForm->LockDrawBackground() : theForm->UnlockDrawBackground()`.
    bg_lock => |o, a, b, f| form_call(bg_form(o), F::LockDraw, (a != 0) as isize, 0) * 0;
    /// `theForm->RedrawIntersectControls(rect f)`.
    bg_redraw => |o, a, b, f| form_f(bg_form(o), F::RedrawIntersectControls, 0, 0, f) * 0;
    /// `m->AddDirtyRectangle(rect f, theForm)`.
    bg_dirty => |o, a, b, f| mgr_f(mgr(bg_form(o)), M::AddDirtyRectangle, bg_form(o) as isize, f) * 0;
    /// `f = theForm->GetRectangle()`.
    bg_form_rect => |o, a, b, f| { form_rect(bg_form(o), f); 0 };
    /// `f[0] = theForm->GetFadeOpacity()`.
    bg_form_fade => |o, a, b, f| { let mut v = [0.0f32; 4]; direct::form_call_f(bg_form(o), F::FadeOpacity, 0, 0, &mut v); f[0] = v[0]; 0 };
    // ---- the background table's (o the manager, a the entry's record)
    /// `m->GetFormByID(a)`.
    bgt_form => |o, a, b, f| mgr_call(o, M::FormById, ul(a), 0, 0);
    /// `m->GetUITextureBitDepth()`.
    bgt_texture_depth => |o, a, b, f| ul(mgr_call(o, M::TextureBitDepth, 0, 0, 0));
    /// `t->GetHasAlpha()`.
    bgt_entry_alpha => |o, a, b, f| (*(a as *const crate::bgtableobj::EeUiBgTableFields)).mHasAlpha as isize;
    /// `t->GetFormID()`.
    bgt_entry_form_id => |o, a, b, f| (*(a as *const crate::bgtableobj::EeUiBgTableFields)).mFormID as isize;
    // ---- a slider part of a button (a the slider)
    /// `a->GetCurrentRangeValue()`.
    button_slider_value => |o, a, b, f| direct::slider_call(p(a), crate::sliderobj::EeUiSliderCall::CurrentRangeValue, 0, 0).unwrap_or(0) as i32 as isize;
    /// `a->SetCurrentRangeValue(b)`.
    button_slider_set_value => |o, a, b, f| { direct::slider_call(p(a), crate::sliderobj::EeUiSliderCall::SetCurrentRangeValue, b as i32 as isize, 0); 0 };
    // ---- UIControl's record's (o the control)
    /// `theForm->GetControl(a)`.
    ctl_form_control => |o, a, b, f| form_call(form_of(o), F::Control, ul(a), 0);
    /// `theForm->GetEntityGroupById(a)->GetIsEnabled()`.
    ctl_group_enabled => |o, a, b, f| bl(direct::group_call(form_call(form_of(o), F::EntityGroupById, ul(a), 0) as Cpp, G::IsEnabled, 0));
    /// `theForm->GetManager()->GetCurrentForm()`.
    ctl_current_form => |o, a, b, f| mgr_call(mgr(form_of(o)), M::CurrentForm, 0, 0, 0);
    /// `theForm->GetKeyboardCaptured()`.
    ctl_keyboard_captured => |o, a, b, f| form_call(form_of(o), F::KeyboardCaptured, 0, 0);
    /// `theForm->GetMouseCaptured()`.
    ctl_mouse_captured => |o, a, b, f| form_call(form_of(o), F::MouseCaptured, 0, 0);
    /// `theForm->SetKeyboardCaptured(a)`.
    ctl_set_keyboard_captured => |o, a, b, f| form_call(form_of(o), F::SetKeyboardCaptured, a, 0) * 0;
    /// `theForm->SetMouseCaptured(a)`.
    ctl_set_mouse_captured => |o, a, b, f| form_call(form_of(o), F::SetMouseCaptured, a, 0) * 0;
    /// `theForm->GetManager()->AddDirtyRectangle(rect f, theForm)`.
    ctl_add_dirty => |o, a, b, f| mgr_f(mgr(form_of(o)), M::AddDirtyRectangle, form_of(o) as isize, f) * 0;
    /// `theForm->Tab()`.
    ctl_tab => |o, a, b, f| form_call(form_of(o), F::Tab, 0, 0) * 0;
    /// `theForm->GetManager()->AddEventToTrigger(a, theForm, ctl)`.
    ctl_add_event => |o, a, b, f| mgr_call(mgr(form_of(o)), M::AddEventToTrigger, a, form_of(o) as isize, o as isize) * 0;
    /// `theForm->GetTabStop()`.
    ctl_tab_stop => |o, a, b, f| ul(form_call(form_of(o), F::TabStop, 0, 0));
    /// `theForm->GetTabbingOn()`.
    ctl_tabbing_on => |o, a, b, f| bl(form_call(form_of(o), F::TabbingOn, 0, 0));
    /// `theForm->GetManager()->GetNumberOfSurfaces()`.
    ctl_form_surfaces => |o, a, b, f| ul(mgr_call(mgr(form_of(o)), M::NumberOfSurfaces, 0, 0, 0));
    // ---- the virtuals no class overrides (LLE/UI round 3): the one body, Rust's
    /// `ctl->SetDisplayMode(a)`.
    ctl_set_display_mode => |o, a, b, f| ctl_call(o, C::SetDisplayMode, ul(a)) * 0;
    /// `a->SetDisplayMode(b)` (the form's control).
    form_ctl_set_display_mode => |o, a, b, f| ctl_call(p(a), C::SetDisplayMode, ul(b)) * 0;
    /// `ctl->ReleaseCapturedMouse()`.
    ctl_release_mouse => |o, a, b, f| ctl_call(o, C::ReleaseMouse, 0) * 0;
    /// `a->ReleaseCapturedMouse()` (the form's control).
    form_ctl_release_mouse => |o, a, b, f| ctl_call(p(a), C::ReleaseMouse, 0) * 0;
    /// `ctl->DrawBorder(rect f, a)`: the bevelled border over the record's copied opacity and type.
    ctl_draw_border => |o, a, b, f| {
        let m = mgr(form_of(o));
        let (opacity, kind) = ctl(o, |r| (r.mCopiedBorderOpacity, r.mCopiedBorderType));
        let rect = UiRect { bottom: f[0], left: f[1], right: f[2], top: f[3] };
        let rasterizer = mgr_call(m, M::Rasterizer, 0, 0, 0) as *mut c_void;
        let screen = mgr_call(m, M::Screen, 0, 0, 0) as u32;
        crate::lle_control::ee_ui_control_draw_border(rasterizer, screen, rect, ul(a) as u32, opacity, kind) as isize
    };
    /// `a->Open()`, `->Close()`, `->LoadBackground()`, `->UnloadBackground()`, `->DrawBackground(rect f)` (the form's
    /// background: the once-virtual members by its kind, bgobj.rs `Bg::virt`)
    form_bg_open => |o, a, b, f| bg_virtual(p(a), crate::bgobj::EeUiBgSlot::Open, f) * 0;
    form_bg_close => |o, a, b, f| direct::background_call(p(a), crate::bgobj::EeUiBgCall::Close, 0, 0) * 0;
    form_bg_load => |o, a, b, f| bg_virtual(p(a), crate::bgobj::EeUiBgSlot::Load, f) * 0;
    form_bg_draw => |o, a, b, f| bg_virtual(p(a), crate::bgobj::EeUiBgSlot::Draw, f) as i32 as isize;
    form_bg_unload => |o, a, b, f| bg_virtual(p(a), crate::bgobj::EeUiBgSlot::Unload, f) * 0;
    /// `a->RelayoutBackground()` (the form's background).
    form_bg_relayout => |o, a, b, f| direct::background_call(p(a), crate::bgobj::EeUiBgCall::Relayout, 0, 0) * 0;
    /// `a->FireEvents()` (the form's hot key).
    form_hot_key_fire => |o, a, b, f| bl(hot_key_call(p(a), crate::hotkeyobj::EeUiHotKeyCall::FireEvents, 0, 0));
    /// `this->DrawStrectchedBackground(rect f, rect f + 4)` (o the record).
    bg_stretched => |o, a, b, f| crate::bgobj::ee_ui_bg_call(o as *mut EeUiBackgroundFields, crate::bgobj::EeUiBgCall::BitmapStretched, 0, 0, f.as_mut_ptr()) as i32 as isize;
    /// `l->CheckScrollBar()` (o the label).
    label_check_scroll_bar => |o, a, b, f| direct::label_call(o, crate::labelobj::EeUiLabelCall::CheckScrollBar, 0, 0).unwrap_or(0) * 0;
    /// `l->RecomputeDisplayRange()` (o the label).
    label_recompute => |o, a, b, f| direct::label_call(o, crate::labelobj::EeUiLabelCall::RecomputeDisplayRange, 0, 0).unwrap_or(0) * 0;
    /// `l->ProcessHome()` (o the list box).
    list_process_home => |o, a, b, f| direct::list_call(o, crate::listobj::EeUiListCall::ProcessHome, 0, 0).unwrap_or(0) * 0;
    /// `l->ProcessEnd()` (o the list box).
    list_process_end => |o, a, b, f| direct::list_call(o, crate::listobj::EeUiListCall::ProcessEnd, 0, 0).unwrap_or(0) * 0;
    /// `CB->OpenListBox()` (o the combo box).
    combo_a_open_list => |o, a, b, f| direct::combo_call(o, crate::comboobj::EeUiComboCall::OpenListBox, 0, 0).unwrap_or(0) * 0;
    /// `CB->CloseListBox()` (o the combo box).
    combo_a_close_list => |o, a, b, f| direct::combo_call(o, crate::comboobj::EeUiComboCall::CloseListBox, 0, 0).unwrap_or(0) * 0;
    /// `CB->ReleaseCapturedMouse()` (o the combo box).
    combo_a_release_mouse => |o, a, b, f| ctl_call(o, C::ReleaseMouse, 0) * 0;
    // ---- every whole object's (o the control)
    /// `ctl->UIControl::CopyData()`.
    obj_base_copy_data => |o, a, b, f| ctl_call(o, C::CopyData, 0) as i32 as isize;
    /// `ctl->UIControl::DrawPolygons()`.
    obj_base_draw_polygons => |o, a, b, f| ctl_call(o, C::DrawPolygons, 0) as i32 as isize;
    /// `ctl->UIControl::DrawTextA()`: the draw count one less -> kErrorOK.
    obj_base_draw_text => |o, a, b, f| { ctl(o, |r| r.mDrawCount = r.mDrawCount.wrapping_sub(1)); 0 };
    /// `ctl->UIControl::SetLocation(point f)`.
    obj_base_set_location => |o, a, b, f| direct::control_call_f(o, C::SetLocation, 0, 0, &mut [f[0], f[1], 0.0, 0.0]) * 0;
    /// `ctl->UIControl::SetRectangle(rect f)`.
    obj_base_set_rectangle => |o, a, b, f| ctl_f(o, C::SetRectangle, f) * 0;
    /// `f = ctl->GetRectangle()`.
    obj_rect => |o, a, b, f| { ctl(o, |r| put_rect(f, &r.mRectangle)); 0 };
    /// `f = ctl->GetCopiedDrawRectangle()`.
    obj_copied_draw_rect => |o, a, b, f| { ctl(o, |r| put_rect(f, &r.mCopiedDrawRectangle)); 0 };
    /// `*(GE2DPoint*)f = ctl->GetMouseLocation()` (the form's).
    obj_mouse_location => |o, a, b, f| { form_mouse(form_of(o), f); 0 };
    /// `ctl->CaptureMouse()`.
    obj_capture_mouse => |o, a, b, f| ctl_call(o, C::CaptureMouse, 0) * 0;
    /// `ctl->CaptureKeyboard()`.
    obj_capture_keyboard => |o, a, b, f| ctl_call(o, C::CaptureKeyboard, 0) * 0;
    /// `ctl->FireTriggerEvent(a)`.
    obj_fire_trigger => |o, a, b, f| ctl_call(o, C::FireTrigger, ul(a)) * 0;
    /// `ctl->GetWidth()`.
    obj_width => |o, a, b, f| ctl_width(o) as isize;
    /// `ctl->GetForm()->GetTabStop()`.
    obj_tab_stop => |o, a, b, f| ul(form_call(form_of(o), F::TabStop, 0, 0));
    /// `ctl->GetForm()->GetTabbingOn()`.
    obj_tabbing_on => |o, a, b, f| bl(form_call(form_of(o), F::TabbingOn, 0, 0));
    /// `ctl->GetForm()->SetTabStop(a)`.
    obj_set_tab_stop => |o, a, b, f| form_call(form_of(o), F::SetTabStop, ul(a), 0) * 0;
    /// `ctl->GetHasMouseCapture()`.
    obj_has_mouse_capture => |o, a, b, f| bl(ctl_call(o, C::HasMouseCapture, 0));
    /// `ctl->GetRightMouseButtonDown()`.
    obj_right_button_down => |o, a, b, f| bl(ctl_call(o, C::RightButtonDown, 0));
    /// `ctl->GetForm()->GetManager()->GetBitmap(the manager bitmap a)`.
    obj_manager_bitmap => |o, a, b, f| mgr_call(mgr(form_of(o)), M::Bitmap, crate::lle_control::ee_ui_obj_manager_bitmap(a) as u32 as isize, 0, 0);
    /// `ctl->GetForm()->GetControlCount()`.
    obj_control_count => |o, a, b, f| ul(form_call(form_of(o), F::ControlCount, 0, 0));
    /// `f[0] = ctl->GetBgOpacity()`.
    obj_bg_opacity => |o, a, b, f| { let mut v = [0.0f32; 4]; direct::control_call_f(o, C::BgOpacity, 0, 0, &mut v); f[0] = v[0]; 0 };
    /// `ctl->GetForm()->DrawClippedText(rect f, a, ctl)`.
    obj_draw_clipped_text => |o, a, b, f| form_f(form_of(o), F::DrawClippedText, a, o as isize, f) as i32 as isize;
    /// `f = a->GetRectangle()` (a part).
    obj_part_rect => |o, a, b, f| { ctl(p(a), |r| put_rect(f, &r.mRectangle)); 0 };
    // ---- the controls table's (a the form, d the manager)
    /// `TF->GetUseExclusiveCoords()`.
    tbl_form_exclusive => |o, a, b, f| bl(form_call(p(a), F::UseExclusiveCoords, 0, 0));
    /// `TF->GetDesignedHeight()`.
    tbl_form_designed_height => |o, a, b, f| ul(form_call(p(a), F::DesignedHeight, 0, 0));
    /// `TF->GetUseGDIForText()`.
    tbl_form_gdi => |o, a, b, f| bl(form_call(p(a), F::UseGdiForText, 0, 0));
    /// `TF->ReserveControlIndex(b)`.
    tbl_reserve_index => |o, a, b, f| form_call(p(a), F::ReserveControlIndex, ul(b), 0) * 0;
    /// `TF->GetManager()->CreateControlEvent(TF, b)`.
    tbl_event_new => |o, a, b, f| mgr_call(mgr(p(a)), M::CreateControlEvent, a, ul(b), 0);
    /// `TF->GetControl(b)`.
    tbl_form_control => |o, a, b, f| form_call(p(a), F::Control, ul(b), 0);
    // ---- the form's (o the form, a the control, group or background)
    /// `a->GetDisplayMode()`.
    form_ctl_display_mode => |o, a, b, f| ctl(p(a), |r| r.mDisplayMode) as isize;
    /// `a->GetIsDirty()`.
    form_ctl_dirty => |o, a, b, f| ctl(p(a), |r| r.mIsDirty) as isize;
    /// `a->GetDrawCount()`.
    form_ctl_draw_count => |o, a, b, f| ctl(p(a), |r| r.mDrawCount) as isize;
    /// `a->GetIndex()`.
    form_ctl_index => |o, a, b, f| ctl(p(a), |r| r.mIndex) as isize;
    /// `a->GetId()`.
    form_ctl_id => |o, a, b, f| ctl(p(a), |r| r.mId) as isize;
    /// `f = a->GetRectangle()`.
    form_part_rect => |o, a, b, f| { ctl(p(a), |r| put_rect(f, &r.mRectangle)); 0 };
    /// `f = a->GetCopiedDrawRectangle()`.
    form_part_copied_draw_rect => |o, a, b, f| { ctl(p(a), |r| put_rect(f, &r.mCopiedDrawRectangle)); 0 };
    /// `a->SetStringTableID(b)`.
    form_ctl_set_string_id => |o, a, b, f| { ctl(p(a), |r| r.mStringTableID = b as u32); 0 };
    /// `a->FireTriggerEvent(b)`.
    form_ctl_fire_trigger => |o, a, b, f| ctl_call(p(a), C::FireTrigger, ul(b)) * 0;
    /// `a->UpdateMouse(theForm->GetMouseLocation())` (ee_ui mouse.rs).
    form_ctl_update_mouse => |o, a, b, f| {
        let at = form_call(o, F::MouseLocation, 0, 0) as *const c_void;
        crate::mouse_ffi::ee_ui_control_update_mouse(p(a), at) as isize
    };
    /// `a->GetIsEnabled()` (a group).
    form_group_enabled => |o, a, b, f| bl(direct::group_call(p(a), G::IsEnabled, 0));
    /// `a->GetEntityCount()`.
    form_group_count => |o, a, b, f| ul(direct::group_call(p(a), G::Count, 0));
    /// `a->GetEntity(b)`.
    form_group_entity => |o, a, b, f| direct::group_call(p(a), G::Entity, ul(b));
    /// `a->AddEntity(b)`.
    form_group_add => |o, a, b, f| direct::group_call(p(a), G::Add, b) * 0;
    /// `a->RemoveEntity(b)`.
    form_group_remove => |o, a, b, f| direct::group_call(p(a), G::Remove, b) * 0;
    /// `a->GetDrawPriority()` (a background).
    form_bg_priority => |o, a, b, f| bg(p(a), |r| r.mDrawPriority) as isize;
    /// `a->GetBackgroundID()`.
    form_bg_id => |o, a, b, f| bg(p(a), |r| r.mBackgroundID) as isize;
    /// `a->GetIsVisible()`.
    form_bg_visible => |o, a, b, f| bg(p(a), |r| r.mIsVisible) as isize;
    /// `f = a->GetRectangle()`.
    form_bg_rect => |o, a, b, f| { bg(p(a), |r| put_rect(f, &r.mRectangle)); 0 };
    /// `theForm->GetManager()->GetNumberOfSurfaces()`.
    form_surfaces => |o, a, b, f| ul(mgr_call(mgr(o), M::NumberOfSurfaces, 0, 0, 0));
    /// `theForm->GetManager()->ProcessAllEventsForForm(theForm)`.
    form_manager_process_events => |o, a, b, f| mgr_call(mgr(o), M::ProcessAllEventsForForm, o as isize, 0, 0) * 0;
    /// `theForm->GetManager()->AddDirtyRectangle(rect f, theForm)`.
    form_manager_add_dirty => |o, a, b, f| mgr_f(mgr(o), M::AddDirtyRectangle, o as isize, f) * 0;
    /// `theForm->GetManager()->StopMusic()`.
    form_music_stop => |o, a, b, f| mgr_call(mgr(o), M::StopMusic, 0, 0, 0) * 0;
    /// `theForm->GetManager()->CreateFormEvent(a)`.
    form_create_form_event => |o, a, b, f| mgr_call(mgr(o), M::CreateFormEvent, ul(a), 0, 0);
    // ---- the entity groups' (a the entity, a control)
    /// `ctl->GetDisplayMode() == kDisplayModeShown`.
    group_shown => |o, a, b, f| (ctl(p(a), |r| r.mDisplayMode) == crate::ids::UIDisplayMode::kDisplayModeShown as u32) as isize;
    /// `ctl->GetForm() == ctl->GetForm()->GetManager()->GetCurrentForm()`.
    group_on_current_form => |o, a, b, f| (mgr_call(mgr(form_of(p(a))), M::CurrentForm, 0, 0, 0) == form_of(p(a)) as isize) as isize;
    /// `ctl->GetForm()->GetManager()->AddDirtyRectangle(ctl->GetRectangle(), ctl->GetForm())`.
    group_add_dirty => |o, a, b, f| {
        let mut v = [0.0f32; 4];
        ctl(p(a), |r| put_rect(&mut v, &r.mRectangle));
        direct::manager_call_f(mgr(form_of(p(a))), M::AddDirtyRectangle, form_of(p(a)) as isize, 0, 0, &mut v) * 0
    };
    /// `ctl->GetForm()->GetTabbingOn()`.
    group_tabbing => |o, a, b, f| bl(form_call(form_of(p(a)), F::TabbingOn, 0, 0));
    /// `ctl->GetForm()->GetTabStop() == ctl->GetIndex()`.
    group_is_tab_stop => |o, a, b, f| (form_call(form_of(p(a)), F::TabStop, 0, 0) as u32 == ctl(p(a), |r| r.mIndex)) as isize;
    /// `ctl->GetForm()->Tab()`.
    group_tab => |o, a, b, f| form_call(form_of(p(a)), F::Tab, 0, 0) * 0;
    // ---- the manager's (o the manager, a the form or control)
    /// `f = a->GetRectangle()` (a form).
    mgr_form_rect => |o, a, b, f| { form_rect(p(a), f); 0 };
    /// `a->GetFormID()`.
    mgr_form_id => |o, a, b, f| ul(form_call(p(a), F::FormId, 0, 0));
    /// `a->GetUseGDIForText()`.
    mgr_form_use_gdi => |o, a, b, f| bl(form_call(p(a), F::UseGdiForText, 0, 0));
    /// `a->GetKeyboardCaptured()`.
    mgr_form_keyboard => |o, a, b, f| form_call(p(a), F::KeyboardCaptured, 0, 0);
    /// `a->GetMouseCaptured()`.
    mgr_form_mouse => |o, a, b, f| form_call(p(a), F::MouseCaptured, 0, 0);
    /// `f = a->GetRectangle()` (a control).
    mgr_part_rect => |o, a, b, f| { ctl(p(a), |r| put_rect(f, &r.mRectangle)); 0 };
    /// `a->ClearAllClipRectangles()` (a form).
    mgr_form_clear_clips => |o, a, b, f| form_call(p(a), F::ClearAllClipRectangles, 0, 0) * 0;
    /// `a->SetAllControlsDirty()`.
    mgr_form_all_dirty => |o, a, b, f| form_call(p(a), F::SetAllControlsDirty, 0, 0) * 0;
    // ---- the labels', lists', edit boxes' and graphs' (o the control)
    /// `l->GetForm()->RedrawIntersectControls(rect f)`.
    label_redraw_intersect => |o, a, b, f| form_f(form_of(o), F::RedrawIntersectControls, 0, 0, f) * 0;
    /// `l->SetBgRectangle(rect f)`.
    set_bg_rectangle => |o, a, b, f| ctl_f(o, C::SetBgRectangle, f) * 0;
    /// `l->UIControl::MouseLButtonDoublePressed()`.
    base_mouse_double_pressed => |o, a, b, f| ctl_call(o, C::MouseDoublePressed, 0) as i32 as isize;
    /// `e->UIControl::ReleaseCapturedKeyboard()`.
    base_release_keyboard => |o, a, b, f| ctl_call(o, C::ReleaseKeyboard, 0) * 0;
    /// `e->GetForm()->GetManager()->UpdateTranslatedKey(a, 1)`.
    edit_translated_key => |o, a, b, f| mgr_call(mgr(form_of(o)), M::UpdateTranslatedKey, a, 1, 0) * 0;
    // ---- the slider's
    /// `theManager->CreateBitmapForScaledControl(theManager->GetDragBarBitmap(), rect f)`.
    slider_thumb_create => |o, a, b, f| {
        let m = mgr(form_of(o));
        mgr_f(m, M::ScaledBitmap, mgr_call(m, M::Bitmap, 10, 0, 0), f)
    };
    // ---- the combo box's (o the combo box)
    /// `CB->GetForm()->GetTabbingOn()`.
    combo_q_tabbing_on => |o, a, b, f| bl(form_call(form_of(o), F::TabbingOn, 0, 0));
    /// `CB->GetForm()->GetTabStop()`.
    combo_q_tab_stop => |o, a, b, f| ul(form_call(form_of(o), F::TabStop, 0, 0));
    /// `CB->GetHasMouseCapture()`.
    combo_q_has_mouse_capture => |o, a, b, f| bl(ctl_call(o, C::HasMouseCapture, 0));
    /// `CB->GetForm()->SetPopup(b ? CB : NULL)`.
    combo_a_set_popup => |o, a, b, f| form_call(form_of(o), F::SetPopup, if b != 0 { o as isize } else { 0 }, 0) * 0;
    /// `CB->SetAlwaysDirty(b != 0)`.
    combo_a_set_always_dirty => |o, a, b, f| { ctl(o, |r| r.mAlwaysDirty = b != 0); 0 };
    /// `CB->FireTriggerEvent(b)`.
    combo_a_fire => |o, a, b, f| ctl_call(o, C::FireTrigger, ul(b)) * 0;
    /// `CB->CaptureMouse()`.
    combo_a_capture_mouse => |o, a, b, f| ctl_call(o, C::CaptureMouse, 0) * 0;
    /// `CB->CaptureKeyboard()`.
    combo_a_capture_keyboard => |o, a, b, f| ctl_call(o, C::CaptureKeyboard, 0) * 0;
    /// `CB->mDrawCount--`.
    combo_draw_count_decrement => |o, a, b, f| { ctl(o, |r| r.mDrawCount = r.mDrawCount.wrapping_sub(1)); 0 };
}

/// The form `form`'s call `call` with the rectangle or point `f` (the manager's AddDirtyRectangle,
/// RedrawIntersectControls, AddClipRectangle, UpdateMouseLocation on a form).
pub(crate) fn form_floats(form: isize, call: F, f: &[f32]) {
    let mut v = f4(f);
    if call == F::UpdateMouseLocation {
        v[2] = 0.0;
        v[3] = 0.0;
    }
    direct::form_call_f(p(form), call, 0, 0, &mut v);
}

// ---- the typed shims' calls (lle_cpp.rs `shims!`'s `rust:` part)

/// `m->GetScreen()`.
pub(crate) fn mgr_screen(m: usize) -> u32 {
    mgr_call(m as Cpp, M::Screen, 0, 0, 0) as u32
}
/// `form->GetManager()->GetScreen()`.
pub(crate) fn form_screen(form: usize) -> u32 {
    mgr_screen(mgr(form as Cpp) as usize)
}
/// `m->GetUITextureBitDepth()`.
pub(crate) fn mgr_ui_depth(m: usize) -> u32 {
    mgr_call(m as Cpp, M::TextureBitDepth, 0, 0, 0) as u32
}
/// `m->GetFormByID(id)`.
pub(crate) fn mgr_form_by_id(m: usize, id: u32) -> usize {
    mgr_call(m as Cpp, M::FormById, id as isize, 0, 0) as usize
}
/// `m->AddForm(form)`.
pub(crate) fn mgr_add_form(m: usize, form: usize) {
    mgr_call(m as Cpp, M::AppendForm, form as isize, 0, 0);
}
/// `form->AddEvent(id, kind)`.
pub(crate) fn form_add_event(form: usize, id: u32, kind: u32) {
    form_call(form as Cpp, F::AddEvent, id as isize, kind as isize);
}
/// `form->GetKeyboardCaptured()`.
pub(crate) fn form_keyboard_captured(form: usize) -> usize {
    form_call(form as Cpp, F::KeyboardCaptured, 0, 0) as usize
}
/// `form->GetEntityGroup(0)->Enable()`.
pub(crate) fn form_enable_group0(form: usize) {
    direct::group_call(form_call(form as Cpp, F::EntityGroup, 0, 0) as Cpp, G::Enable, 0);
}
/// `form->AddDatabaseControl(index, NULL)`.
pub(crate) fn form_add_database_control(form: usize, index: u32) {
    form_call(form as Cpp, F::AddDatabaseControl, index as isize, 0);
}
/// `rect = control->GetRectangle()`.
///
/// # Safety
/// `rect` holds four floats.
pub(crate) unsafe fn control_rect(control: usize, rect: crate::lle_cpp::EeUiShimF32Out) {
    // SAFETY: the contract
    let out = unsafe { core::slice::from_raw_parts_mut(rect.0, 4) };
    ctl(control as Cpp, |r| put_rect(out, &r.mRectangle));
}
/// `control->GetMouseLocation().GetX()` (the form's).
pub(crate) fn control_mouse_x(control: usize) -> f32 {
    form_mouse_at(form_of(control as Cpp), 0)
}
/// `control->GetMouseLocation().GetY()`.
pub(crate) fn control_mouse_y(control: usize) -> f32 {
    form_mouse_at(form_of(control as Cpp), 1)
}
/// `control->GetWidth()`.
pub(crate) fn control_width(control: usize) -> u32 {
    ctl_width(control as Cpp)
}
/// `form->GetManager()->CreateBitmapForScaledControl(form->GetManager()->GetBitmap(index), GERectangle(left, top,
/// right, bottom))`.
pub(crate) fn form_scaled_manager_bitmap(
    form: usize,
    index: u32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) -> usize {
    let m = mgr(form as Cpp);
    let bitmap = mgr_call(m, M::Bitmap, index as isize, 0, 0);
    direct::manager_call_f(m, M::ScaledBitmap, bitmap, 0, 0, &mut [bottom, left, right, top]) as usize
}

// ---- the controls tables (a `UIControlsTable*`: a C++ shell over the Rust table, found by direct.rs)

/// The data of the table `t` (a `UIControlsTable*`), read by `g`.
fn table<R: Default>(t: Cpp, g: impl FnOnce(&crate::tableobj::EeUiControlsTableData) -> R) -> R {
    let Some(o) = direct::table(t) else {
        return R::default();
    };
    let d = crate::tableobj::ee_ui_controls_table_data(&o);
    g(&d)
}
/// One of the table `t`'s methods.
fn table_call(t: Cpp, call: crate::tableobj::EeUiTableCall, a: isize, b: isize) -> isize {
    let Some(o) = direct::table(t) else {
        return 0;
    };
    // SAFETY: a live table
    unsafe { crate::tableobj::ee_ui_controls_table_call(&o, call, a, b, core::ptr::null_mut()) }
}
/// `UIControlsTable::GetUIControlsTable(index)`.
fn table_at(index: isize) -> isize {
    // SAFETY: the static array's lookup (no host, no floats)
    unsafe {
        crate::tableobj::ee_ui_controls_tables(
            crate::tableobj::EeUiTablesCall::At,
            index,
            0,
            None,
            core::ptr::null_mut(),
        )
    }
}

// ---- the hot keys (a `UIHotKey*`: its Arc<EeUiHotKey> found by direct.rs)

/// The Rust `EeUiHotKey` of `k`, passed to `g`.
fn hot_key<R: Default>(k: Cpp, g: impl FnOnce(&crate::hotkeyobj::EeUiHotKey) -> R) -> R {
    direct::hotkey(k).map_or_else(R::default, |hk| g(&hk))
}
/// One of the hot key `k`'s methods.
pub(crate) fn hot_key_call(k: Cpp, call: crate::hotkeyobj::EeUiHotKeyCall, a: isize, b: isize) -> isize {
    direct::hotkey_call(k, call, a, b)
}

// ---- UIControl's virtuals that only toolkit classes overrode (LLE/UI round 3): the override of the control's kind
// (direct.rs finds each Rust object by the C++ pointer), else UIControl's body

/// `c->SetBgOpacity(v[0])` (`color` false) or `c->SetBgColor(v[0..3])`: nothing for a combo box, the scroll bar's,
/// else UIControl's.
pub(crate) fn virt_bg(c: Cpp, color: bool, mut v: [f32; 4]) {
    if direct::is(Kind::Combo, c) {
        return;
    }
    if direct::is(Kind::ScrollBar, c) {
        if let Some(o) = direct::get_ref::<crate::scrollbarobj::EeUiScrollBar>(Kind::ScrollBar, c) {
            let call = if color { B::SetBgColor } else { B::SetBgOpacity };
            crate::scrollbarobj::ee_ui_scroll_bar_call_f(&o, call, 0, 0, &v);
        }
        return;
    }
    direct::control_call_f(c, if color { C::SetBgColor } else { C::SetBgOpacity }, 0, 0, &mut v);
}
/// `c->ReleaseCapturedKeyboard()`: the edit box's, else UIControl's.
pub(crate) fn virt_release_keyboard(c: Cpp) {
    if direct::is(Kind::Edit, c) {
        direct::edit_call(c, crate::editobj::EeUiEditCall::ReleaseKeyboard, 0, 0);
    } else {
        ctl_call(c, C::ReleaseKeyboard, 0);
    }
}
/// `c->HideControl()`: the combo box's, else nothing.
fn virt_hide(c: Cpp) {
    if direct::is(Kind::Combo, c) {
        direct::combo_call(c, crate::comboobj::EeUiComboCall::HideControl, 0, 0);
    }
}
/// `c->GetIMEEnabled()`: the edit box's, else false.
fn virt_ime_enabled(c: Cpp) -> isize {
    if direct::is(Kind::Edit, c) {
        bl(direct::edit_call(c, crate::editobj::EeUiEditCall::ImeEnabled, 0, 0).unwrap_or(0))
    } else {
        0
    }
}
/// `c->OpenIMECompositionString()` (`open`) or `CloseIMECompositionString()`: the edit box's, else kErrorFailed.
fn virt_ime(c: Cpp, open: bool) -> isize {
    use crate::editobj::EeUiEditCall as E;
    if !direct::is(Kind::Edit, c) {
        return 9;
    }
    direct::edit_call(c, if open { E::ImeOpen } else { E::ImeClose }, 0, 0).unwrap_or(0) as i32 as isize
}
/// `c->OpenIMECompositionString()`.
pub(crate) fn control_ime_open(c: usize) -> i32 {
    virt_ime(c as Cpp, true) as i32
}
/// `c->CloseIMECompositionString()`.
pub(crate) fn control_ime_close(c: usize) -> i32 {
    virt_ime(c as Cpp, false) as i32
}
/// A C++ `UWideString`'s `operator const char*` (through its record's pointer), or 0.
///
/// # Safety
/// `s` is 0 or a live `UWideString`.
unsafe fn cpp_string_text(s: usize) -> isize {
    if s == 0 {
        return 0;
    }
    // SAFETY: the contract (a UWideString is its record's pointer)
    unsafe { (*(s as *const ee_base::ustring::EeUWideStringObj)).string() as isize }
}
/// A C++ `UString`'s `operator const char*` (through its record's pointer), or 0.
///
/// # Safety
/// `s` is 0 or a live `UString`.
unsafe fn cpp_ustring_text(s: usize) -> isize {
    if s == 0 {
        return 0;
    }
    // SAFETY: the contract (a UString is its record's pointer)
    unsafe { (*(s as *const ee_base::ustring::EeUStringObj)).string() as isize }
}
/// `c->AddIMEResultString(*text)`: the edit box's, else nothing.
///
/// # Safety
/// `text` is a live `UWideString`.
pub(crate) unsafe fn control_ime_result(c: usize, text: usize) {
    if direct::is(Kind::Edit, c as Cpp) {
        // SAFETY: the contract
        let t = unsafe { cpp_string_text(text) };
        direct::edit_call(c as Cpp, crate::editobj::EeUiEditCall::AddImeResult, t, 0);
    }
}
/// `c->ChangeIMECompositionString(*text, *attributes, cursor)`: the edit box's, else kErrorFailed.
///
/// # Safety
/// `text` is a live `UWideString`, `attributes` a live `UString`.
pub(crate) unsafe fn control_ime_change(c: usize, text: usize, attributes: usize, cursor: u32) -> i32 {
    let Some(e) = direct::get_ref::<crate::editobj::EeUiEdit>(Kind::Edit, c as Cpp) else {
        return 9;
    };
    // SAFETY: the contract; a live edit box
    unsafe {
        let (t, a) = (cpp_string_text(text), cpp_ustring_text(attributes));
        let mut f = [0.0f32; 4];
        crate::editobj::ee_ui_edit_call(
            &e,
            crate::editobj::EeUiEditCall::ImeChange,
            t,
            cursor as isize,
            a,
            0,
            f.as_mut_ptr(),
        ) as i32
    }
}
/// `c->SetBgOpacity(opacity)`.
pub(crate) fn control_set_bg_opacity(c: usize, opacity: f32) {
    virt_bg(c as Cpp, false, [opacity, 0.0, 0.0, 0.0]);
}
/// `c->SetBgColor(GEColor(red, green, blue))`.
pub(crate) fn control_set_bg_color(c: usize, red: f32, green: f32, blue: f32) {
    virt_bg(c as Cpp, true, [red, green, blue, 0.0]);
}
/// `c->ChangeFont(font)`: the button's, edit box's, status bar's or label's, else nothing.
fn virt_change_font(c: Cpp, font: isize) {
    if direct::is(Kind::Button, c) {
        direct::button_call(c, crate::buttonobj::EeUiButtonCall::ChangeFont, font, 0);
    } else if direct::is(Kind::Edit, c) {
        direct::edit_call(c, crate::editobj::EeUiEditCall::ChangeFont, font, 0);
    } else if direct::is(Kind::StatusBar, c) {
        direct::status_call(c, crate::statusobj::EeUiStatusBarCall::ChangeFont, font, 0, &mut [0.0; 4]);
    } else if direct::is(Kind::Label, c) {
        direct::label_call(c, crate::labelobj::EeUiLabelCall::ChangeFont, font, 0);
    }
}
/// `c->MouseWheelTurned(delta)`: the combo box's, list box's or label's, else kErrorFailed.
fn virt_wheel(c: Cpp, delta: isize) -> isize {
    let d = delta as i32 as isize;
    let r = if direct::is(Kind::Combo, c) {
        direct::combo_call(c, crate::comboobj::EeUiComboCall::MouseWheelTurned, d, 0)
    } else if direct::is(Kind::List, c) {
        direct::list_call(c, crate::listobj::EeUiListCall::MouseWheelTurned, d, 0)
    } else if direct::is(Kind::Label, c) {
        direct::label_call(c, crate::labelobj::EeUiLabelCall::MouseWheelTurned, d, 0)
    } else {
        Some(9)
    };
    lg(r.unwrap_or(0))
}

ops! {
    /// `ctl->SetBgOpacity(f[0])`.
    ctl_set_bg_opacity => |o, a, b, f| { virt_bg(o, false, f4(f)); 0 };
    /// `ctl->SetBgColor(f[0..3])`.
    ctl_set_bg_color => |o, a, b, f| { virt_bg(o, true, [f[0], f[1], f[2], 0.0]); 0 };
    /// `a->SetBgOpacity(f[0])` (a part, a table's control).
    part_set_bg_opacity => |o, a, b, f| { virt_bg(p(a), false, [f[0], 0.0, 0.0, 0.0]); 0 };
    /// `a->SetBgColor(f[0..3])` (a part, a table's control).
    part_set_bg_color => |o, a, b, f| { virt_bg(p(a), true, [f[0], f[1], f[2], 0.0]); 0 };
    /// `ctl->ReleaseCapturedKeyboard()`.
    ctl_release_keyboard => |o, a, b, f| { virt_release_keyboard(o); 0 };
    /// `a->ReleaseCapturedKeyboard()` (the form's control).
    form_ctl_release_keyboard => |o, a, b, f| { virt_release_keyboard(p(a)); 0 };
    /// `ctl->HideControl()`.
    ctl_hide => |o, a, b, f| { virt_hide(o); 0 };
    /// `a->HideControl()` (the form's or group's control).
    part_hide => |o, a, b, f| { virt_hide(p(a)); 0 };
    /// `a->GetIMEEnabled()` (the form's or manager's control).
    part_ime_enabled => |o, a, b, f| virt_ime_enabled(p(a));
    /// `a->MouseWheelTurned(b)` (the form's control).
    part_wheel_turned => |o, a, b, f| virt_wheel(p(a), b);
    /// `CB->GetList()->MouseWheelTurned(b)` (o the combo box).
    combo_a_list_wheel => |o, a, b, f| virt_wheel(direct::combo_list(o), b);
}
/// `a->ChangeFont(c)` (a table's control).
pub(crate) fn table_change_font(_o: *mut c_void, a: isize, _b: isize, c: isize, _d: isize, _f: &mut [f32]) -> isize {
    virt_change_font(p(a), c);
    0
}

// ---- the scroll bars (a `UIScrollBar*`) and sliders (a `UISlider*`) the controls own

use crate::scrollbarobj::EeUiScrollBarCall as B;
use crate::sliderobj::EeUiSliderCall as S;

fn bar_call(bar: Cpp, call: B, a: isize, b: isize) -> isize {
    let Some(o) = direct::get_ref::<crate::scrollbarobj::EeUiScrollBar>(Kind::ScrollBar, bar) else {
        return 0;
    };
    let v = [0.0f32; 4];
    crate::scrollbarobj::ee_ui_scroll_bar_call_f(&o, call, a, b, &v)
}
fn slider(s: Cpp, call: S, a: isize, b: isize) -> isize {
    direct::slider_call(s, call, a, b).unwrap_or(0)
}
/// `(long)` of a number answer.
fn lg(x: isize) -> isize {
    x as i32 as isize
}

ops! {
    // the form's table ops (o the form, a the table)
    /// `UIControlsTable::GetUIControlsTable(a)`.
    form_table => |o, a, b, f| table_at(ul(a));
    /// `a->GetFormIndex()`.
    form_table_form_index => |o, a, b, f| table(p(a), |t| t.fields.form_index) as isize;
    /// `a->GetGroup()`.
    form_table_group => |o, a, b, f| table(p(a), |t| t.fields.group) as isize;
    /// `a->GetIsVisible() == true`.
    form_table_visible => |o, a, b, f| table(p(a), |t| t.fields.is_visible) as isize;
    /// `a->GetControlType()`.
    form_table_type => |o, a, b, f| table(p(a), |t| t.fields.control_type) as isize;
    /// `a->GetStringTableID()`.
    form_table_string_id => |o, a, b, f| table(p(a), |t| t.fields.string_table_id) as isize;
    /// `a->CreateControl(theForm->GetManager())`.
    form_table_create_control => |o, a, b, f| table_call(p(a), crate::tableobj::EeUiTableCall::CreateControl, mgr(o) as isize, 0);
    /// `a->CreateControlEvent(theForm)`.
    form_table_create_event => |o, a, b, f| table_call(p(a), crate::tableobj::EeUiTableCall::CreateControlEvent, o as isize, 0) * 0;
    /// `a->RelayoutControl(b, theForm->GetManager())`.
    form_table_relayout => |o, a, b, f| table_call(p(a), crate::tableobj::EeUiTableCall::RelayoutControl, b, mgr(o) as isize) * 0;
    // the form's hot key ops (o the form, a the hot key)
    /// `a->GetAlwaysFire()`.
    form_hot_key_always => |o, a, b, f| hot_key(p(a), |k| k.always_fire()) as isize;
    /// `a->GetKeyCount()`.
    form_hot_key_keys => |o, a, b, f| hot_key(p(a), |k| k.key_count()) as isize;
    /// `a->mKey`.
    form_hot_key_key => |o, a, b, f| hot_key(p(a), |k| k.key() as usize) as isize;
    /// `a->mModifiers[0]`.
    form_hot_key_mod0 => |o, a, b, f| hot_key(p(a), |k| k.modifier(0) as usize) as isize;
    /// `a->mModifiers[1]`.
    form_hot_key_mod1 => |o, a, b, f| hot_key(p(a), |k| k.modifier(1) as usize) as isize;
    /// `a->mModifiers[2]`.
    form_hot_key_mod2 => |o, a, b, f| hot_key(p(a), |k| k.modifier(2) as usize) as isize;
    /// `a->mEnabled = b != 0`.
    form_hot_key_set_enabled => |o, a, b, f| { hot_key(p(a), |k| k.set_enabled(b != 0)); 0 };
    /// `a->mForm = theForm`.
    form_hot_key_set_form => |o, a, b, f| { hot_key(p(a), |k| k.set_form(o)); 0 };
    /// `a->mAlwaysFire = b != 0`.
    form_hot_key_set_always => |o, a, b, f| { hot_key(p(a), |k| k.set_always_fire(b != 0)); 0 };
    /// `a->SetKey(b)`.
    form_hot_key_set_key => |o, a, b, f| hot_key_call(p(a), crate::hotkeyobj::EeUiHotKeyCall::SetKey, ul(b), 0) * 0;
    /// `static_cast<UIHotKey*>(a)->SetEnabled(b != 0)` (a group's hot key).
    group_set_enabled => |o, a, b, f| { hot_key(p(a), |k| k.set_enabled(b != 0)); 0 };
    // a control's scroll bar (a the bar)
    /// `a->SetRange(0, b)`.
    bar_set_range => |o, a, b, f| bar_call(p(a), B::SetRange, 0, ul(b)) * 0;
    /// `a->SetPageSize(b)`.
    bar_set_page_size => |o, a, b, f| bar_call(p(a), B::SetPageSize, ul(b), 0) * 0;
    /// `a->GetSlider()->GetCurrentRangeValue()`.
    bar_value => |o, a, b, f| lg(slider(bar_call(p(a), B::Slider, 0, 0) as Cpp, S::CurrentRangeValue, 0, 0));
    /// `a->GetSlider()->GetMaxRange()`.
    bar_max => |o, a, b, f| lg(slider(bar_call(p(a), B::Slider, 0, 0) as Cpp, S::MaxRange, 0, 0));
    /// `a->SetCurrentRangeValue(b)`.
    bar_set_value => |o, a, b, f| bar_call(p(a), B::SetCurrentRangeValue, ul(b), 0) * 0;
    /// `a->IncrementBy(b)`.
    bar_increment_by => |o, a, b, f| bar_call(p(a), B::IncrementBy, lg(b), 0) * 0;
    /// `f = a->GetCopiedDrawRectangle()` (the bar's).
    bar_copied_draw_rect => |o, a, b, f| { ctl(p(a), |r| put_rect(f, &r.mCopiedDrawRectangle)); 0 };
    // a scroll bar's slider (a the slider)
    /// `a->GetSliderStyle()`.
    bar_slider_style => |o, a, b, f| ul(slider(p(a), S::Style, 0, 0));
    /// `a->GetCurrentRangeValue()`.
    bar_slider_value => |o, a, b, f| lg(slider(p(a), S::CurrentRangeValue, 0, 0));
    /// `a->SetCurrentRangeValue(b)`.
    bar_slider_set_value => |o, a, b, f| slider(p(a), S::SetCurrentRangeValue, lg(b), 0) * 0;
    /// `a->DecrementByPageSize()`.
    bar_slider_decrement_page => |o, a, b, f| slider(p(a), S::DecrementByPageSize, 0, 0) * 0;
    /// `a->IncrementByPageSize()`.
    bar_slider_increment_page => |o, a, b, f| slider(p(a), S::IncrementByPageSize, 0, 0) * 0;
    /// `a->SetPageSize(b)`.
    bar_slider_set_page_size => |o, a, b, f| slider(p(a), S::SetPageSize, ul(b), 0) * 0;
}

/// `a->SetRange(b, c)` (a slider).
///
/// # Safety
/// The host contract.
pub(crate) fn bar_slider_set_range(_o: *mut c_void, a: isize, b: isize, c: isize, _d: isize, _f: &mut [f32]) -> isize {
    slider(p(a), S::SetRange, ul(b), ul(c));
    0
}
/// `a->SetModifier(b, (unsigned char)c)` (a hot key).
pub(crate) fn form_hot_key_set_modifier(
    _o: *mut c_void,
    a: isize,
    b: isize,
    c: isize,
    _d: isize,
    _f: &mut [f32],
) -> isize {
    hot_key_call(p(a), crate::hotkeyobj::EeUiHotKeyCall::SetModifier, ul(b), c as u8 as isize);
    0
}
/// `t->SetFgColor(table->GetTextForeground())` (o the table, a the text): SetupGEText's colour.
pub(crate) fn tbl_text_fg(o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    let c = table(o, |t| [t.text_foreground.red, t.text_foreground.green, t.text_foreground.blue]);
    // SAFETY: the host contract (the text's one member is ee_render's text)
    unsafe {
        let text = *(a as *const *mut ee_render::ge::smallobj::EeGeText);
        core::ptr::copy(c.as_ptr(), ee_render::ge::smallobj::ee_ge_text_color(text, true), 3);
    }
    0
}
/// `t->GetStringTableBegin()`.
#[allow(clippy::unnecessary_cast)]
pub(crate) fn table_string_begin(t: usize) -> i32 {
    table(t as Cpp, |t| t.fields.string_table_begin) as i32
}
/// `t->GetStringTableEnd()`.
#[allow(clippy::unnecessary_cast)]
pub(crate) fn table_string_end(t: usize) -> i32 {
    table(t as Cpp, |t| t.fields.string_table_end) as i32
}
/// `UIControlsTable::GetUIControlsTable(index)`.
pub(crate) fn table_get(index: u32) -> usize {
    table_at(index as isize) as usize
}
/// `table->AddEvent(id, kind)`.
pub(crate) fn table_add_event(t: usize, id: u32, kind: u32) {
    table_call(t as Cpp, crate::tableobj::EeUiTableCall::AddEvent, id as isize, kind as isize);
}

// ---- the UI database's loaders and the shared tables' statics (each a static C++ member of one Rust call: the
// manager's LoadDatabase and RemoveDatabase, the controls table's fonts)

use crate::fonttableobj::{ee_ui_font_tables, EeUiFontsCall};
use crate::tableobj::{ee_ui_controls_tables, EeUiTablesCall};

/// `UIFontTable::Create(*file, m)`.
///
/// # Safety
/// `file` a live `FSFileSpec`, `m` the live manager.
pub(crate) unsafe fn db_fonts(file: usize, m: usize) -> i32 {
    ee_ui_font_tables(
        EeUiFontsCall::Create,
        file as isize,
        m as isize,
        0,
        0,
        Some(crate::lle_hosts::ee_ui_font_table_host),
    ) as i32
}
/// `UIForm::Create(*file, m)`.
///
/// # Safety
/// As [`db_fonts`].
pub(crate) unsafe fn db_forms(file: usize, m: usize) -> i32 {
    // SAFETY: the contract
    unsafe { crate::lle_form::ee_ui_form_create(file as *mut c_void, m as *mut c_void) }
}
/// `UIBackgroundTable::Create(*file)`.
///
/// # Safety
/// `file` a live `FSFileSpec`.
pub(crate) unsafe fn db_backgrounds(file: usize) -> i32 {
    // SAFETY: the contract
    unsafe { crate::bgtableobj::ee_ui_bgtable_create(file as *mut c_void, Some(crate::lle_hosts::ee_ui_bg_table_host)) }
}
/// `UIManager::CreateBackgrounds`: the backgrounds of every table entry on their forms.
pub(crate) fn db_create_backgrounds(m: usize) {
    crate::bgtableobj::ee_ui_bgtable_create_backgrounds(m as *mut c_void, Some(crate::lle_hosts::ee_ui_bg_table_host));
}
/// `UIControlsTable::Create(*file, m)`.
///
/// # Safety
/// As [`db_fonts`].
pub(crate) unsafe fn db_controls(file: usize, m: usize) {
    // SAFETY: the contract
    unsafe {
        ee_ui_controls_tables(
            EeUiTablesCall::Create,
            file as isize,
            m as isize,
            Some(crate::lle_table::ee_ui_table_host),
            core::ptr::null_mut(),
        )
    };
}
/// `UIEvent::CreateControlEvents(*file)`.
///
/// # Safety
/// As [`db_backgrounds`].
pub(crate) unsafe fn db_control_events(file: usize) {
    // SAFETY: the contract
    unsafe {
        crate::eventobj::ee_ui_event_create(
            file as *mut c_void,
            Some(crate::lle_manager::ee_ui_event_host),
            0,
            core::ptr::null_mut(),
        )
    };
}
/// `UIEvent::CreateFormEvents(*file, m)`.
///
/// # Safety
/// As [`db_fonts`].
pub(crate) unsafe fn db_form_events(file: usize, m: usize) {
    // SAFETY: the contract
    unsafe {
        crate::eventobj::ee_ui_event_create(
            file as *mut c_void,
            Some(crate::lle_manager::ee_ui_event_host),
            1,
            m as *mut c_void,
        )
    };
}
/// `UIHotKey::CreateHotKeys(*file)`.
///
/// # Safety
/// As [`db_backgrounds`].
pub(crate) unsafe fn db_hot_keys(file: usize) {
    crate::hotkeyobj::ee_ui_hotkey_create_all(file as *mut c_void, Some(crate::lle_hosts::ee_ui_hotkey_host));
}
/// `UIControlsTable::DeleteAll()`.
pub(crate) fn db_remove_controls() {
    // SAFETY: no host, no floats
    unsafe { ee_ui_controls_tables(EeUiTablesCall::DeleteAll, 0, 0, None, core::ptr::null_mut()) };
}
/// `UIBackgroundTable::DeleteAll()`.
pub(crate) fn db_remove_backgrounds() {
    crate::bgtableobj::ee_ui_bgtable_delete_all(Some(crate::lle_hosts::ee_ui_bg_table_host));
}
/// `UIFontTable::DeleteAll()`.
pub(crate) fn db_remove_fonts() {
    ee_ui_font_tables(EeUiFontsCall::DeleteAll, 0, 0, 0, 0, Some(crate::lle_hosts::ee_ui_font_table_host));
}

ops! {
    /// `UIHotKey::DeleteHotKeys()` (the manager's).
    mgr_hot_keys_delete => |o, a, b, f| { crate::hotkeyobj::ee_ui_hotkey_delete_all(Some(crate::lle_hosts::ee_ui_hotkey_host)); 0 };
    /// `UIFontTable::GetFont(a)` (the controls table's).
    tbl_font_get => |o, a, b, f| ee_ui_font_tables(EeUiFontsCall::GetFont, ul(a), 0, 0, 0, Some(crate::lle_hosts::ee_ui_font_table_host));
}

/// `UIFontTable::CreateClosestFont(a, b)`.
pub(crate) fn tbl_font_closest(_o: *mut c_void, a: isize, b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    ee_ui_font_tables(
        EeUiFontsCall::CreateClosestFont,
        ul(a),
        ul(b),
        0,
        0,
        Some(crate::lle_hosts::ee_ui_font_table_host),
    )
}

// ---- the combo box's parts (`PartOf(i)`: the Rust combo box's part `i`, a C++ control)

/// `combo->PartOf(i)`.
fn part_of(combo: Cpp, i: isize) -> Cpp {
    direct::combo_call(combo, crate::comboobj::EeUiComboCall::Part, i as core::ffi::c_int as isize, 0).unwrap_or(0)
        as Cpp
}

ops! {
    /// `f = CB->PartOf(a)->GetRectangle()`.
    combo_q_rect_of => |o, a, b, f| { ctl(part_of(o, a), |r| put_rect(f, &r.mRectangle)); 0 };
    /// `CB->PartOf(0)->GetBorderThickness()`.
    combo_q_text_box_border => |o, a, b, f| ctl(part_of(o, 0), |r| r.mBorderThickness) as isize;
    /// `CB->PartOf(3)->GetText(0)` (the edit box's first line).
    combo_q_edit_text => |o, a, b, f| direct::edit_call(part_of(o, 3), crate::editobj::EeUiEditCall::Line, 0, 0).unwrap_or(0);
    /// `CB->UIControl::CopyData()`.
    combo_a_base_copy_data => |o, a, b, f| ctl_call(o, C::CopyData, 0) as i32 as isize;
    /// `CB->UIControl::SetRectangle(rect f)`.
    combo_a_base_set_rectangle => |o, a, b, f| ctl_f(o, C::SetRectangle, f) * 0;
    /// `CB->UIControl::SetLocation(point f)`.
    combo_a_base_set_location => |o, a, b, f| direct::control_call_f(o, C::SetLocation, 0, 0, &mut [f[0], f[1], 0.0, 0.0]) * 0;
}

/// `combo->PartOf(part)` (lle_combo.rs).
pub(crate) fn combo_part(combo: usize, part: u32) -> usize {
    part_of(combo as Cpp, part as isize) as usize
}
/// `combo->UIControl::SetRectangle(GERectangle(text_box's top left, drop's bottom right))`.
pub(crate) fn combo_base_set_rect(combo: usize, text_box: usize, drop: usize) {
    let t = ctl(text_box as Cpp, |r| r.mRectangle);
    let d = ctl(drop as Cpp, |r| r.mRectangle);
    let r = UiRect::new(t.left, t.top, d.right, d.bottom);
    direct::control_call_f(combo as Cpp, C::SetRectangle, 0, 0, &mut [r.bottom, r.left, r.right, r.top]);
}

// ---- the controls' own non-virtual members (the controls table's setters, the combo box's list, the radio
// button's bitmaps): each the inward call of its C++ forwarder, on the Rust object direct.rs finds

/// The forwarder's three-float colour (`CallF(r, g, b)` / `UIF4(GEColor)`: the fourth float 0).
fn rgb(f: &[f32]) -> [f32; 4] {
    [f[0], f[1], f[2], 0.0]
}
/// The forwarder's one float (`CallF(v)`).
fn one(f: &[f32]) -> [f32; 4] {
    [f[0], 0.0, 0.0, 0.0]
}

/// One of `UIButton`'s (or a subclass's) methods with the floats `v`.
fn button(c: Cpp, call: crate::buttonobj::EeUiButtonCall, a: isize, b: isize, mut v: [f32; 4]) -> isize {
    let Some(o) = direct::get_ref::<crate::buttonobj::EeUiButton>(Kind::Button, c) else {
        return 0;
    };
    o.call_f(call, a, b, &mut v)
}
/// One of `UIListBox`'s methods with the floats `v`.
fn list(c: Cpp, call: crate::listobj::EeUiListCall, a: isize, b: isize, mut v: [f32; 4]) -> isize {
    let Some(o) = direct::list(c) else {
        return 0;
    };
    // SAFETY: a live list box
    unsafe { crate::listobj::ee_ui_list_call(&o, call, a, b, v.as_mut_ptr()) }
}
/// One of `UIStatusBar`'s methods with the floats `v`.
fn status(c: Cpp, call: crate::statusobj::EeUiStatusBarCall, a: isize, b: isize, v: [f32; 4]) -> isize {
    let Some(o) = direct::get_ref::<crate::statusobj::EeUiStatusBar>(Kind::StatusBar, c) else {
        return 0;
    };
    crate::statusobj::ee_ui_status_bar_call_f(&o, call, a, b, &v)
}
/// One of `UITextLabel`'s methods with the floats `v`.
fn label(c: Cpp, call: crate::labelobj::EeUiLabelCall, a: isize, b: isize, mut v: [f32; 4]) -> isize {
    let Some(o) = direct::get_ref::<crate::labelobj::EeUiLabel>(Kind::Label, c) else {
        return 0;
    };
    // SAFETY: a live label
    unsafe { crate::labelobj::ee_ui_label_call(&o, call, a, b, v.as_mut_ptr()) }
}
/// One of `UIComboBox`'s methods with the floats `v`.
fn combo(c: Cpp, call: crate::comboobj::EeUiComboCall, a: isize, b: isize, mut v: [f32; 4]) -> isize {
    let Some(o) = direct::get_ref::<crate::comboobj::EeUiCombo>(Kind::Combo, c) else {
        return 0;
    };
    // SAFETY: a live combo box
    unsafe { crate::comboobj::ee_ui_combo_call(&o, call, a, b, v.as_mut_ptr()) }
}
/// One of `UIGraph`'s methods (`a`, `b`, `c` and the floats `v`).
fn graph(g: Cpp, call: crate::graphobj::EeUiGraphCall, a: isize, mut v: [f32; 4]) -> isize {
    let Some(o) = direct::get_ref::<crate::graphobj::EeUiGraph>(Kind::Graph, g) else {
        return 0;
    };
    // SAFETY: a live graph
    unsafe { crate::graphobj::ee_ui_graph_call(&o, call, a, 0, 0, v.as_mut_ptr()) }
}

use crate::buttonobj::EeUiButtonCall as Bt;
use crate::comboobj::EeUiComboCall as Cb;
use crate::labelobj::EeUiLabelCall as Lb;
use crate::listobj::EeUiListCall as Ls;
use crate::statusobj::EeUiStatusBarCall as St;

/// A controls-table setter of a made control (`a` the control, `c`, `d` and `f` its values; lle_hosts.rs SET).
macro_rules! setters {
    ($( $(#[$m:meta])* $name:ident => |$a:ident, $c:ident, $d:ident, $f:ident| $e:expr; )*) => {$(
        $(#[$m])*
        #[allow(unused_variables, unused_unsafe)]
        pub(crate) fn $name(_o: *mut c_void, $a: isize, _b: isize, $c: isize, $d: isize, $f: &mut [f32]) -> isize {
            // SAFETY: the host contract
            unsafe { $e };
            0
        }
    )*};
}

setters! {
    /// `SetFocusedTextColor(GEColor(f))` (a button).
    tbl_set_button_focused_color => |a, c, d, f| button(p(a), Bt::SetFocusedTextColor, 0, 0, rgb(f));
    /// `SetChecked(c != 0)` (a check box).
    tbl_set_check_set_checked => |a, c, d, f| button(p(a), Bt::CheckSetChecked, (c != 0) as isize, 0, [0.0; 4]);
    /// `SetListBoxFocusedRectColor(GEColor(f))`: the combo box's list's `SetFocusedRectColor`.
    tbl_set_combo_focused_rect => |a, c, d, f| list(part_of(p(a), 2), Ls::SetFocusedRectColor, 0, 0, rgb(f));
    /// `SetCurrentSelection(c)`.
    tbl_set_combo_selection => |a, c, d, f| combo(p(a), Cb::SetCurrentSelection, ul(c), 0, [0.0; 4]);
    /// `SetListBoxAlwaysDirty(c != 0)`.
    tbl_set_combo_list_always_dirty => |a, c, d, f| combo(p(a), Cb::SetListBoxAlwaysDirty, (c != 0) as isize, 0, [0.0; 4]);
    /// `SetText((unsigned long)c)` (an edit box: its decimal).
    tbl_set_edit_number => |a, c, d, f| {
        if let Some(e) = direct::get_ref::<crate::editobj::EeUiEdit>(Kind::Edit, p(a)) {
            crate::editobj::ee_ui_edit_set_number(&e, c as u32);
        }
    };
    /// `SetSelectedBgColor(GEColor(f))` (an edit box).
    tbl_set_edit_selected_bg => |a, c, d, f| {
        if let Some(e) = direct::get_ref::<crate::editobj::EeUiEdit>(Kind::Edit, p(a)) {
            crate::editobj::ee_ui_edit_call(&e, crate::editobj::EeUiEditCall::SetSelectedBgColor, 0, 0, 0, 0, rgb(f).as_mut_ptr());
        }
    };
    /// `SetFocusedRectColor(GEColor(f))` (a list box).
    tbl_set_list_focused_rect => |a, c, d, f| list(p(a), Ls::SetFocusedRectColor, 0, 0, rgb(f));
    /// `SetScrollBarBgOpacity(f[0])`.
    tbl_set_list_scroll_opacity => |a, c, d, f| list(p(a), Ls::SetScrollBarBgOpacity, 0, 0, one(f));
    /// `SetFont(c)` (a graph).
    tbl_set_graph_font => |a, c, d, f| graph(p(a), crate::graphobj::EeUiGraphCall::SetFont, c, [0.0; 4]);
    /// `SetFontColor(GEColor(f))`.
    tbl_set_graph_font_color => |a, c, d, f| graph(p(a), crate::graphobj::EeUiGraphCall::SetFontColor, 0, rgb(f));
    /// `SetUpUncheckedBitmap(c)` (a radio button).
    tbl_set_radio_up_unchecked => |a, c, d, f| button(p(a), Bt::RadioSetUpUnchecked, c, 0, [0.0; 4]);
    /// `SetRange(c, d)` (a scroll bar).
    tbl_set_scroll_range => |a, c, d, f| bar_call(p(a), B::SetRange, ul(c), ul(d));
    /// `SetCurrentRangeValue(c)`.
    tbl_set_scroll_value => |a, c, d, f| bar_call(p(a), B::SetCurrentRangeValue, ul(c), 0);
    /// `SetRange(c, d)` (a slider).
    tbl_set_slider_range => |a, c, d, f| slider(p(a), S::SetRange, ul(c), ul(d));
    /// `SetCurrentRangeValue(c)`.
    tbl_set_slider_value => |a, c, d, f| slider(p(a), S::SetCurrentRangeValue, lg(c), 0);
    /// `SetPageSize(c)`.
    tbl_set_slider_page => |a, c, d, f| slider(p(a), S::SetPageSize, ul(c), 0);
    /// `SetRange(c, d)` (a status bar).
    tbl_set_status_range => |a, c, d, f| status(p(a), St::SetRange, ul(c), ul(d), [0.0; 4]);
    /// `SetCurrentRangeValue(c)`.
    tbl_set_status_value => |a, c, d, f| status(p(a), St::SetCurrentRangeValue, lg(c), 0, [0.0; 4]);
    /// `SetStatusBarColor(GEColor(f))`.
    tbl_set_status_color => |a, c, d, f| status(p(a), St::SetStatusBarColor, 0, 0, rgb(f));
    /// `SetStatusBarOpacity(f[0])`.
    tbl_set_status_opacity => |a, c, d, f| status(p(a), St::SetStatusBarOpacity, 0, 0, one(f));
    /// `SetFocusedTextColor(GEColor(f))`.
    tbl_set_status_focused_color => |a, c, d, f| status(p(a), St::SetFocusedTextColor, 0, 0, rgb(f));
    /// `SetText((long)c)` (a label: its decimal).
    tbl_set_label_number => |a, c, d, f| {
        if let Some(l) = direct::get_ref::<crate::labelobj::EeUiLabel>(Kind::Label, p(a)) {
            crate::labelobj::ee_ui_label_set_number(&l, c as i32);
        }
    };
    /// `SetAlignment(c)`.
    tbl_set_label_align => |a, c, d, f| label(p(a), Lb::SetAlignment, ul(c), 0, [0.0; 4]);
    /// `SetScrollBarBgOpacity(f[0])`.
    tbl_set_label_scroll_opacity => |a, c, d, f| label(p(a), Lb::SetScrollBarBgOpacity, 0, 0, one(f));
    /// `SetFitRectToText(c != 0)`.
    tbl_set_label_fit => |a, c, d, f| label(p(a), Lb::SetFitRectToText, (c != 0) as isize, 0, [0.0; 4]);
    /// `SetAlwaysDirty(c != 0)` (any control).
    tbl_set_always_dirty => |a, c, d, f| ctl(p(a), |r| r.mAlwaysDirty = c != 0);
    /// `SetRectangle(rect f)` (by the kind: a text label's own).
    tbl_set_set_rectangle => |a, c, d, f| virt_set_rect(p(a), f);
    /// `SetTriggerEvent(c, d)`.
    tbl_set_set_trigger => |a, c, d, f| ctl_call2(p(a), C::SetTrigger, ul(c), d);
}

fn ctl_call2(c: Cpp, call: C, a: isize, b: isize) -> isize {
    direct::control_call(c, call, a, b)
}

ops! {
    /// `static_cast<UIRadioButton*>(a)->GetIsChecked()`.
    form_ctl_checked => |o, a, b, f| bl(button(p(a), Bt::RadioIsChecked, 0, 0, [0.0; 4]));
    /// `static_cast<UITextLabel*>(a)->GetFitRectToText()`.
    form_label_fit => |o, a, b, f| bl(label(p(a), Lb::FitRectToText, 0, 0, [0.0; 4]));
    /// `CB->GetList()->GetLineHeight()`.
    combo_q_line_height => |o, a, b, f| ul(list(part_of(o, 2), Ls::LineHeight, 0, 0, [0.0; 4]));
    /// `CB->GetList()->GetBorderThickness()`.
    combo_q_list_border => |o, a, b, f| ctl(part_of(o, 2), |r| r.mBorderThickness) as isize;
    /// `CB->GetList()->GetScrollBarCaptured()`.
    combo_q_list_scroll_bar_captured => |o, a, b, f| bl(list(part_of(o, 2), Ls::ScrollBarCaptured, 0, 0, [0.0; 4]));
    /// `CB->GetList()->ChangeWidth(b)`.
    combo_a_list_change_width => |o, a, b, f| list(part_of(o, 2), Ls::ChangeWidth, ul(b), 0, [0.0; 4]) * 0;
    /// `FILE_LIST->GetCurrentSelection(*(unsigned long*)f)`.
    fl_list_selection => |o, a, b, f| {
        if let Some(l) = direct::list(o) {
            let mut sel: u32 = 0;
            let r = crate::listobj::ee_ui_list_current_selection(&l, &mut sel) as isize;
            f[0] = f32::from_bits(sel as u32);
            r
        } else {
            0
        }
    };
    /// `FILE_COMBO->GetCurrentSelection(*(unsigned long*)f)`.
    fl_combo_selection => |o, a, b, f| {
        if let Some(c) = direct::get_ref::<crate::comboobj::EeUiCombo>(Kind::Combo, o) {
            let mut sel: u32 = 0;
            let r = crate::comboobj::ee_ui_combo_current_selection(&c, &mut sel) as isize;
            f[0] = f32::from_bits(sel as u32);
            r
        } else {
            0
        }
    };
}

// ---- the list members the combo box, the file lists and the controls table reached through C++ shims (LLE/UI
// round 11): each the Rust list's own body, on the list direct.rs finds

/// `l`'s Rust list, `g` run on it (`R::default()` for a control that is not a list box).
fn on_list<R: Default>(l: Cpp, g: impl FnOnce(&crate::listobj::EeUiList) -> R) -> R {
    direct::list(l).map_or_else(R::default, |list| g(&list))
}
/// `snprintf(out, size, "%s", line i's text)` (`size` 0: nothing) -> the text's length (`strlen`).
unsafe fn line_text_out(l: &crate::listobj::EeUiList, i: isize, out: *mut u8, size: usize) -> isize {
    let t = l.line_text(i as u32 as usize);
    if t.is_null() {
        return 0;
    }
    // SAFETY: a live line's NUL-terminated bytes
    let bytes = unsafe { core::ffi::CStr::from_ptr(t) }.to_bytes();
    if !out.is_null() && size > 0 {
        let n = bytes.len().min(size - 1);
        // SAFETY: the caller's buffer of `size` bytes
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), out, n);
            *out.add(n) = 0;
        }
    }
    bytes.len() as isize
}

/// The combo box's and file lists' list ops (`o` the C++ control, `a`..`d` the shim's numbers).
macro_rules! list_ops {
    ($( $(#[$m:meta])* $name:ident => |$o:ident, $a:ident, $b:ident, $c:ident| $e:expr; )*) => {$(
        $(#[$m])*
        #[allow(unused_variables, unused_unsafe)]
        pub(crate) fn $name($o: *mut c_void, $a: isize, $b: isize, $c: isize, _d: isize, _f: &mut [f32]) -> isize {
            // SAFETY: the host contract
            unsafe { $e }
        }
    )*};
}

list_ops! {
    /// `CB->GetList()->GetLineCount()`.
    combo_q_line_count => |o, a, b, c| on_list(part_of(o, 2), |l| l.line_count(0) as isize);
    /// `CB->GetList()->GetData(a)`'s text.
    combo_q_line => |o, a, b, c| on_list(part_of(o, 2), |l| l.line_text(a as u32 as usize) as isize);
    /// `CB->GetList()->ChangeSelectionIndex(b, c & 1, c & 2)`.
    combo_a_list_change_selection => |o, a, b, c| { on_list(part_of(o, 2), |l| l.change_selection_flags(b as u32, c)); 0 };
    /// `CB->GetList()->InsertLine(UWideString(b), c)`.
    combo_a_list_insert_line => |o, a, b, c| { on_list(part_of(o, 2), |l| l.insert_text(b as *const _, c as u32 as usize, false)); 0 };
    /// `CB->GetList()->DeleteLine(b)`.
    combo_a_list_delete_line => |o, a, b, c| { on_list(part_of(o, 2), |l| l.delete_line_virt(b as u32)); 0 };
    /// `CB->GetList()->DeleteAllEntries()`.
    combo_a_list_delete_all => |o, a, b, c| { on_list(part_of(o, 2), |l| l.delete_all()); 0 };
    /// `FILE_LIST->DeleteAllEntries()`.
    fl_list_delete_all => |o, a, b, c| { on_list(o, |l| l.delete_all()); 0 };
    /// `FILE_LIST->AppendLine(UWideString(a))`.
    fl_list_append => |o, a, b, c| { on_list(o, |l| l.with_text_line(a as *const _, |x| l.append(x))); 0 };
    /// `FILE_LIST->InsertLine(UWideString(a), 0, UINoCaseLess)`.
    fl_list_insert_sorted => |o, a, b, c| { on_list(o, |l| l.insert_text(a as *const _, 0, true)); 0 };
    /// `strlen(FILE_LIST->GetData(a))`.
    fl_list_line_length => |o, a, b, c| on_list(o, |l| line_text_out(l, a, core::ptr::null_mut(), 0));
    /// `snprintf(b, c, "%s", FILE_LIST->GetData(a))`.
    fl_list_line_copy => |o, a, b, c| { on_list(o, |l| line_text_out(l, a, b as *mut u8, c as usize)); 0 };
    /// `FILE_LIST->DeleteLine(a)`.
    fl_list_delete_line => |o, a, b, c| { on_list(o, |l| l.delete_line_virt(a as u32)); 0 };
    /// `FILE_COMBO->DeleteAllEntries()`.
    fl_combo_delete_all => |o, a, b, c| { combo(o, Cb::DeleteAllEntries, 0, 0, [0.0; 4]); 0 };
    /// `FILE_COMBO->AppendLine(UWideString(a))` (the combo's: an open list reopened).
    fl_combo_append => |o, a, b, c| {
        if let (Some(cb), Some(list)) = (
            direct::get_ref::<crate::comboobj::EeUiCombo>(Kind::Combo, o),
            direct::list(part_of(o, 2)),
        ) {
            list.with_text_line(a as *const _, |x| crate::comboobj::ee_ui_combo_append_line(&cb, &list, x));
        }
        0
    };
    /// `FILE_COMBO->GetList()->InsertLine(UWideString(a), 0, UINoCaseLess)`.
    fl_combo_insert_sorted => |o, a, b, c| { on_list(part_of(o, 2), |l| l.insert_text(a as *const _, 0, true)); 0 };
    /// `strlen(FILE_COMBO->GetList()->GetData(a))`.
    fl_combo_line_length => |o, a, b, c| on_list(part_of(o, 2), |l| line_text_out(l, a, core::ptr::null_mut(), 0));
    /// `snprintf(b, c, "%s", FILE_COMBO->GetList()->GetData(a))`.
    fl_combo_line_copy => |o, a, b, c| { on_list(part_of(o, 2), |l| line_text_out(l, a, b as *mut u8, c as usize)); 0 };
    /// `FILE_COMBO->DeleteLine(a)`.
    fl_combo_delete_line => |o, a, b, c| { combo(o, Cb::DeleteLine, ul(a), 0, [0.0; 4]); 0 };
}

list_ops! {
    /// `((UIEvent*)a)->ProcessEvent(theForm o, NULL)` (the event's kind, eventobj.rs).
    form_event_process => |o, a, b, c| {
        crate::eventobj::ee_ui_event_process(crate::eventobj::fields_of(a as *mut c_void), o, core::ptr::null_mut()) as isize
    };
    /// `((UIEvent*)a)->ProcessEvent((UIForm*)b, (UIEntity*)c)`.
    mgr_event_process => |o, a, b, c| {
        crate::eventobj::ee_ui_event_process(crate::eventobj::fields_of(a as *mut c_void), b as *mut c_void, c as *mut c_void);
        0
    };
}

/// The bytes of the C++ `UWideString` at `s`.
unsafe fn wide_text(s: isize) -> isize {
    // SAFETY: a live UWideString (the caller's), a record handle
    unsafe { (*(s as *const ee_base::ustring::EeUWideStringObj)).string() as isize }
}

setters! {
    /// `SetText(*(UWideString*)c, font d)` (a button).
    tbl_set_button_text => |a, c, d, f| button(p(a), Bt::SetText, c, d, [0.0; 4]);
    /// `SetButtonDownSound(UString(c))`.
    tbl_set_button_down_sound => |a, c, d, f| button_sound(p(a), Bt::SetButtonDownSound, c);
    /// `SetButtonUpSound(UString(c))`.
    tbl_set_button_up_sound => |a, c, d, f| button_sound(p(a), Bt::SetButtonUpSound, c);
    /// `SetListBoxSelectedBgColor(GEColor(f))`: the list's selected rhombus and the combo's colour.
    tbl_set_combo_selected_bg => |a, c, d, f| {
        let rh = list(part_of(p(a), 2), Ls::SelectedBackground, 0, 0, [0.0; 4]);
        crate::draw2d::rhombus_set_color(rh, [f[0], f[1], f[2]], || 0);
        combo(p(a), Cb::SetSelectedColor, 0, 0, rgb(f));
    };
    /// `SetTextBoxBgOpacity(f[0])`: the text box's `SetBgOpacity`.
    tbl_set_combo_text_box_opacity => |a, c, d, f| virt_bg(part_of(p(a), 0), false, one(f));
    /// `SetTextBoxBgColor(GEColor(f))`: the text box's `SetBgColor`.
    tbl_set_combo_text_box_color => |a, c, d, f| virt_bg(part_of(p(a), 0), true, rgb(f));
    /// `SetText(*(UWideString*)c)` (an edit box).
    tbl_set_edit_text => |a, c, d, f| direct::edit_call(p(a), crate::editobj::EeUiEditCall::SetText, wide_text(c), 0);
    /// `GetSelectedBackground()->SetColor(GEColor(f))` (a list box).
    tbl_set_list_selected_bg => |a, c, d, f| {
        let rh = list(p(a), Ls::SelectedBackground, 0, 0, [0.0; 4]);
        crate::draw2d::rhombus_set_color(rh, [f[0], f[1], f[2]], || 0);
    };
    /// `ChangeSelectionIndex(c, false, false)`.
    tbl_set_list_selection => |a, c, d, f| on_list(p(a), |l| l.change_selection_flags(c as u32, 0));
    /// `SetText(*(UWideString*)c, font d)` (a status bar).
    tbl_set_status_text => |a, c, d, f| status(p(a), St::SetText, c, d, [0.0; 4]);
}

/// A button's sound by name (`UString(c)`, made and freed here).
unsafe fn button_sound(b: Cpp, call: Bt, c: isize) {
    // SAFETY: NUL-terminated bytes (the setter's contract)
    let mut name =
        ee_base::ustring::EeUStringObj { rec: unsafe { ee_base::ustring::ee_ustring_new_text(c as *const _) } };
    button(b, call, &name as *const _ as isize, 0, [0.0; 4]);
    // SAFETY: made above, no longer used
    unsafe { name.free() };
}

/// The string list's text (`UILBString::GetGEText()`: the list's first `GEText`).
pub(crate) fn tbl_text_list(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    on_list(p(a), |l| l.text(0) as isize)
}

/// `list->GetScrollBar()` (lle_combo.rs).
pub(crate) fn list_scroll_bar(l: usize) -> usize {
    list(l as Cpp, Ls::ScrollBar, 0, 0, [0.0; 4]) as usize
}
/// `list->GetCurrentSelection(*selection)`.
///
/// # Safety
/// `selection` is a live out number.
pub(crate) unsafe fn list_selection(l: usize, selection: crate::lle_cpp::EeUiShimULongOut) -> i32 {
    let Some(o) = direct::list(l as Cpp) else {
        return 0;
    };
    // SAFETY: a live list; the contract
    unsafe { crate::listobj::ee_ui_list_current_selection(&o, selection.0) }
}
/// `list->SetScrollBarBgOpacity(opacity)`.
pub(crate) fn list_set_scroll_bg_opacity(l: usize, opacity: f32) {
    list(l as Cpp, Ls::SetScrollBarBgOpacity, 0, 0, [opacity, 0.0, 0.0, 0.0]);
}
/// `list->SetScrollBarBgColor(GEColor(red, green, blue))`.
pub(crate) fn list_set_scroll_bg_color(l: usize, red: f32, green: f32, blue: f32) {
    list(l as Cpp, Ls::SetScrollBarBgColor, 0, 0, [red, green, blue, 0.0]);
}
/// `radio->SetDownUncheckedBitmap(bitmap)` (the table's).
pub(crate) fn radio_set_down_unchecked(control: usize, bitmap: usize) {
    button(control as Cpp, Bt::RadioSetDownUnchecked, bitmap as isize, 0, [0.0; 4]);
}
/// `radio->SetDownCheckedBitmap(bitmap)`.
pub(crate) fn radio_set_down_checked(control: usize, bitmap: usize) {
    button(control as Cpp, Bt::RadioSetDownChecked, bitmap as isize, 0, [0.0; 4]);
}
/// `radio->SetUpCheckedBitmap(bitmap)`.
pub(crate) fn radio_set_up_checked(control: usize, bitmap: usize) {
    button(control as Cpp, Bt::RadioSetUpChecked, bitmap as isize, 0, [0.0; 4]);
}

// ---- the made controls' texts (`SetupText`'s, lle_hosts.rs TEXT: `a` the control) and the label's, edit box's and
// graph's text calls

/// The text of the label `l` (`GetGEText()`).
fn label_text_of(l: Cpp) -> isize {
    label(l, Lb::Text, 0, 0, [0.0; 4])
}
/// The text of the edit box `e` (`GetGEText()`).
fn edit_text_of(e: Cpp) -> isize {
    direct::edit_call(e, crate::editobj::EeUiEditCall::Text, 0, 0).unwrap_or(0)
}

ops! {
    /// `static_cast<UIButton*>(a)->GetGEText()`.
    tbl_text_button => |o, a, b, f| button(p(a), Bt::Text, 0, 0, [0.0; 4]);
    /// `static_cast<UICheckBox*>(a)->GetTextLabel()->GetGEText()` (a radio button's alike).
    tbl_text_check => |o, a, b, f| label_text_of(button(p(a), Bt::TextLabel, 0, 0, [0.0; 4]) as Cpp);
    /// `static_cast<UIComboBox*>(a)->GetGEText()` (the label's or edit box's).
    tbl_text_combo => |o, a, b, f| direct::combo_ge_text(p(a)) as isize;
    /// `static_cast<UIEditBox*>(a)->GetGEText()`.
    tbl_text_edit => |o, a, b, f| edit_text_of(p(a));
    /// `static_cast<UITextLabel*>(a)->GetGEText()`.
    tbl_text_label => |o, a, b, f| label_text_of(p(a));
    /// `static_cast<UIStatusBar*>(a)->GetGEText()`.
    tbl_text_status => |o, a, b, f| status(p(a), St::Text, 0, 0, [0.0; 4]);
    /// `*(GEColor*)f = a->GetFgColor()` (a graph's text).
    graph_text_fg_color => |o, a, b, f| {
        let text = *(a as *const *mut ee_render::ge::smallobj::EeGeText);
        let c = core::slice::from_raw_parts(ee_render::ge::smallobj::ee_ge_text_color(text, true), 3);
        put(f, c);
        0
    };
}

/// `label->GetGEText()` (lle_combo.rs).
pub(crate) fn label_text(l: usize) -> usize {
    label_text_of(l as Cpp) as usize
}
/// `edit->GetGEText()`.
pub(crate) fn edit_text(e: usize) -> usize {
    edit_text_of(e as Cpp) as usize
}

// ---- the once-virtual members a control's kind answers (LLE/UI round 10: UIControl's family keeps its vtable, but
// these members ask the kind, controlobj.rs `EeUiControlKind`): the C++ shims that only called them are gone

use crate::controlobj::{ee_ui_control_kind_virt, EeUiControlSlot as Ks};

/// `c->X()` for a member the kind may override: whether the game kind's override ran.
fn kind_virt(c: Cpp, slot: Ks, a: isize) -> bool {
    let r = direct::fields(c);
    // SAFETY: a live control's record
    !r.is_null() && unsafe { ee_ui_control_kind_virt(r, c, slot, a) }
}
/// `c->SetDirty(dirty)`: the kind's, else UIControl's.
pub(crate) fn virt_set_dirty(c: Cpp, dirty: bool) {
    if !kind_virt(c, Ks::SetDirty, dirty as isize) {
        ctl_call(c, C::SetDirty, dirty as isize);
    }
}
/// `c->SetRectangle(rect f)`: a text label's own, else UIControl's.
pub(crate) fn virt_set_rect(c: Cpp, f: &mut [f32]) {
    let r = direct::fields(c);
    if !r.is_null() {
        let mut v = f4(f);
        // SAFETY: a live control's record; four floats
        unsafe { crate::controlobj::ee_ui_control_set_rectangle(r, c, v.as_mut_ptr()) };
    }
}

ops! {
    /// `ctl->SetDirty(a)`.
    ctl_set_dirty => |o, a, b, f| { virt_set_dirty(o, a != 0); 0 };
    /// `((UIControl*)a)->SetDirty(b)`.
    ctl_form_ctl_set_dirty => |o, a, b, f| { virt_set_dirty(p(a), b != 0); 0 };
    /// `((UIControl*)a)->SetDirty(true)` (a group's control).
    group_set_dirty => |o, a, b, f| { virt_set_dirty(p(a), true); 0 };
    /// `CB->SetDirty(true)`.
    combo_a_set_dirty => |o, a, b, f| { virt_set_dirty(o, true); 0 };
    /// `o->SetRectangle(rect f)`.
    obj_virt_set_rectangle => |o, a, b, f| { virt_set_rect(o, f); 0 };
    /// `((UIControl*)a)->SetRectangle(rect f)`.
    obj_part_set_rectangle => |o, a, b, f| { virt_set_rect(p(a), f); 0 };
    /// `CB->PartOf(b)->SetRectangle(rect f)`.
    combo_a_part_set_rectangle => |o, a, b, f| { virt_set_rect(part_of(o, b), f); 0 };
    /// `CB->AddString()`.
    combo_a_add_string => |o, a, b, f| direct::combo_call(o, Cb::AddString, 0, 0).unwrap_or(0) as i32 as isize;
    /// `CB->ChangeSelection()`: the kind's, else the combo box's.
    combo_a_change_selection => |o, a, b, f| {
        if !kind_virt(o, Ks::ChangeSelection, 0) {
            direct::combo_call(o, Cb::ChangeSelection, 0, 0);
        }
        0
    };
    /// `e->ProcessEnterKey()`: the kind's, else the edit box's.
    edit_virt_process_enter_key => |o, a, b, f| {
        if !kind_virt(o, Ks::ProcessEnterKey, 0) {
            direct::edit_call(o, crate::editobj::EeUiEditCall::ProcessEnterKey, 0, 0);
        }
        0
    };
    /// `s->ChangeRange(a)`: the kind's, else the slider's.
    slider_change_range => |o, a, b, f| {
        if !kind_virt(o, Ks::ChangeRange, a) {
            direct::slider_call(o, crate::sliderobj::EeUiSliderCall::ChangeRange, a as u32 as isize, 0);
        }
        0
    };
    /// `((UIRadioButton*)s)->Check()`: the kind's, else the radio button's.
    button_radio_check => |o, a, b, f| {
        if !kind_virt(o, Ks::Check, 0) {
            direct::button_call(o, Bt::RadioCheck, 0, 0);
        }
        0
    };
    /// `((UIRadioButton*)s->GetForm()->GetControl(a))->UnCheck()`: the kind's, else the radio button's.
    button_radio_un_check_at => |o, a, b, f| {
        let form = direct::with_fields(o, |r| r.mForm).unwrap_or(core::ptr::null_mut());
        let ctl = direct::control(form, a as u32);
        if !kind_virt(ctl, Ks::UnCheck, 0) {
            direct::button_call(ctl, Bt::RadioUnCheck, 0, 0);
        }
        0
    };
    /// `((UIControl*)a)->GetType()`.
    form_ctl_type => |o, a, b, f| {
        let r = direct::fields(p(a));
        if r.is_null() { 0 } else { crate::controlobj::ee_ui_control_type(r) as isize }
    };
}

// ---- UIControl's once-virtual members by the kind (LLE/UI round 11: ctlslots.rs): the C++ shims that only made
// the virtual call are gone

use crate::controlobj::EeUiControlSlot as Vs;
use crate::ctlslots::{slot_long, slot_of, NO_F};

/// `c->X()` as the C++ member's `long`.
fn vl(c: Cpp, s: Vs) -> isize {
    slot_long(c, s)
}
/// `c->X(point f)` as the C++ member's `long`.
///
/// # Safety
/// `f` four floats.
fn vp(c: Cpp, s: Vs, f: &[f32]) -> isize {
    slot_of(c, s, 0, 0, &f4(f)) as i32 as isize
}

ops! {
    /// `s->ButtonDown()` (the host's button, edit box or slider).
    obj_button_down => |o, a, b, f| { vl(o, Vs::ButtonDown); 0 };
    /// `s->ButtonUp()`.
    obj_button_up => |o, a, b, f| { vl(o, Vs::ButtonUp); 0 };
    /// `s->MouseOver()`.
    obj_mouse_over => |o, a, b, f| { vl(o, Vs::MouseOver); 0 };
    /// `s->MouseMove(point f)`.
    obj_mouse_move => |o, a, b, f| { vp(o, Vs::MouseMove, f); 0 };
    /// `ctl->GetTabable()`.
    obj_tabable => |o, a, b, f| bl(slot_of(o, Vs::GetTabable, 0, 0, &NO_F));
    /// `ctl->SetLocation(point f)`.
    obj_set_location => |o, a, b, f| { slot_of(o, Vs::SetLocation, 0, 0, &f4(f)); 0 };
    /// `ctl->TabbedTo()`.
    obj_tabbed_to => |o, a, b, f| { vl(o, Vs::TabbedTo); 0 };
    /// `ctl->MouseLButtonDown()`.
    obj_mouse_down => |o, a, b, f| vl(o, Vs::MouseLButtonDown);
    /// `((UIControl*)a)->GetTabable()`.
    part_tabable => |o, a, b, f| bl(slot_of(p(a), Vs::GetTabable, 0, 0, &NO_F));
    /// `((UIControl*)a)->CopyData()`.
    part_copy_data => |o, a, b, f| vl(p(a), Vs::CopyData);
    /// `((UIControl*)a)->DrawPolygons()`.
    part_draw_polygons => |o, a, b, f| vl(p(a), Vs::DrawPolygons);
    /// `((UIControl*)a)->DrawTextA()`.
    part_draw_text => |o, a, b, f| vl(p(a), Vs::DrawText);
    /// `((UIControl*)a)->SetLocation(point f)`.
    part_set_location => |o, a, b, f| { slot_of(p(a), Vs::SetLocation, 0, 0, &f4(f)); 0 };
    /// `((UIControl*)a)->TabbedFrom()`.
    part_tabbed_from => |o, a, b, f| { vl(p(a), Vs::TabbedFrom); 0 };
    /// `((UIControl*)a)->TabbedTo()`.
    part_tabbed_to => |o, a, b, f| { vl(p(a), Vs::TabbedTo); 0 };
    /// `((UIControl*)a)->UpdateKeyboard()`.
    part_update_keyboard => |o, a, b, f| vl(p(a), Vs::UpdateKeyboard);
    /// `((UIControl*)a)->MouseLButtonDown()`.
    part_mouse_down => |o, a, b, f| vl(p(a), Vs::MouseLButtonDown);
    /// `((UIControl*)a)->MouseLButtonUp()`.
    part_mouse_up => |o, a, b, f| vl(p(a), Vs::MouseLButtonUp);
    /// `((UIControl*)a)->MouseMove(point f)`.
    part_mouse_move => |o, a, b, f| vp(p(a), Vs::MouseMove, f);
    /// `((UIButton*)a)->ButtonDown()`.
    part_button_down => |o, a, b, f| { vl(p(a), Vs::ButtonDown); 0 };
    /// `CB->PartOf(b)->MouseLButtonDown()`.
    combo_a_part_mouse_down => |o, a, b, f| vl(part_of(o, b), Vs::MouseLButtonDown);
    /// `CB->PartOf(b)->MouseLButtonUp()`.
    combo_a_part_mouse_up => |o, a, b, f| vl(part_of(o, b), Vs::MouseLButtonUp);
    /// `CB->PartOf(b)->MouseMove(point f)`.
    combo_a_part_mouse_move => |o, a, b, f| vp(part_of(o, b), Vs::MouseMove, f);
    /// `CB->PartOf(b)->UpdateKeyboard()`.
    combo_a_part_update_keyboard => |o, a, b, f| vl(part_of(o, b), Vs::UpdateKeyboard);
    /// `CB->PartOf(b)->SetLocation(point f)`.
    combo_a_part_set_location => |o, a, b, f| { slot_of(part_of(o, b), Vs::SetLocation, 0, 0, &f4(f)); 0 };
    /// `CB->PartOf(b)->CopyData()`.
    combo_a_part_copy_data => |o, a, b, f| vl(part_of(o, b), Vs::CopyData);
}

/// `CB->PartOf(b)->UpdateTranslatedKey(c, d)`.
///
/// # Safety
/// The host contract.
pub(crate) fn combo_a_part_translated_key(
    o: *mut c_void,
    _a: isize,
    b: isize,
    c: isize,
    d: isize,
    _f: &mut [f32],
) -> isize {
    slot_of(part_of(o, b), Vs::UpdateTranslatedKey, c, d as i16 as isize, &NO_F) as i32 as isize
}

// ---- the combo box constructor's list, label and edit box calls (lle_combo.rs; LLE/UI round 11: once
// User Interface.cpp shims)

/// `label->SetText(list->GetData(line), true)`.
pub(crate) fn label_set_text_line(label_c: usize, list_c: usize, line: u32) {
    let t = on_list(list_c as Cpp, |l| l.line_text(line as usize) as isize);
    label(label_c as Cpp, Lb::SetText, t, 1, [0.0; 4]);
}
/// `edit->SetText(list->GetData(line))`.
pub(crate) fn edit_set_text_line(edit: usize, list_c: usize, line: u32) {
    let t = on_list(list_c as Cpp, |l| l.line_text(line as usize) as isize);
    direct::edit_call(edit as Cpp, crate::editobj::EeUiEditCall::SetText, t, 0);
}
/// `label->SetText("", true)`.
pub(crate) fn label_clear_text(label_c: usize) {
    label(label_c as Cpp, Lb::SetText, c"".as_ptr() as isize, 1, [0.0; 4]);
}
/// `edit->SetText("")`.
pub(crate) fn edit_clear_text(edit: usize) {
    direct::edit_call(edit as Cpp, crate::editobj::EeUiEditCall::SetText, c"".as_ptr() as isize, 0);
}
/// `label->DeleteLine(0)`.
pub(crate) fn label_delete_first_line(label_c: usize) {
    label(label_c as Cpp, Lb::DeleteLine, 0, 0, [0.0; 4]);
}
/// `edit->DeleteText()`.
pub(crate) fn edit_delete_text(edit: usize) {
    direct::edit_call(edit as Cpp, crate::editobj::EeUiEditCall::Clear, 0, 0);
}
/// `list->GetGEText()`.
pub(crate) fn list_text(list_c: usize) -> usize {
    on_list(list_c as Cpp, |l| l.text(0))
}
/// `list->GetLineCount()`.
pub(crate) fn list_line_count(list_c: usize) -> u32 {
    on_list(list_c as Cpp, |l| l.line_count(0) as u32)
}
/// `list->ChangeSelectionIndex(index, fire, scroll_to)`.
pub(crate) fn list_change_selection(list_c: usize, index: u32, fire: bool, scroll_to: bool) {
    on_list(list_c as Cpp, |l| l.change_selection_flags(index, fire as isize | (scroll_to as isize) << 1));
}

// ---- the counted objects (LLE/UI round 12: UReferenceCounter's members are Rust's, ee_base util refcount.rs)

/// `object->Reference()` of a counted object (a bitmap, font, event, path or texture).
pub(crate) fn ref_reference(object: usize) {
    // SAFETY: a live counted object (the callers' contract)
    unsafe { ee_base::util::refcount::reference(object as *mut c_void) }
}
/// `object->Dereference()` of a counted object (`UReferenceCounter`'s; not a texture's or a model's own).
pub(crate) fn ref_release(object: usize) {
    // SAFETY: a live counted object the caller holds a reference to
    unsafe { ee_base::util::refcount::release(object as *mut c_void) }
}
ops! {
    /// `((UReferenceCounter*)a)->Reference()`.
    ref_reference_a => |o, a, b, f| { ref_reference(a as usize); 0 };
    /// `((UReferenceCounter*)a)->Dereference()`.
    ref_release_a => |o, a, b, f| { ref_release(a as usize); 0 };
    /// `((GETexture*)a)->Dereference()`: the texture's own (its manager's count, ee_render texobj_tex.rs).
    texture_release_a => |o, a, b, f| {
        ee_render::ge::texobj_tex::ee_ge_tex_dereference(ee_render::ge::cppobj::counted(a as usize));
        0
    };
}
ops! {
    /// The hot key's event `a`: `ProcessEvent(the form, this hot key)` (`o` is the hot key handle).
    hk_process => |o, a, b, f| {
        let form = direct::hotkey(o).map_or(core::ptr::null_mut(), |hk| hk.form());
        crate::eventobj::ee_ui_event_process(crate::eventobj::fields_of(a as *mut c_void), form, o);
        0
    };
}

// ---- the forms' managers (LLE/UI round 12): the post-game summary's is Rust-made, its kind word alone
// (`UIFormManager::mKind`, lle/UIFormManager.h; EEPGSFormManager had no other member); the game's other managers are
// Rust-made too since round 13, deleted by the game (ee_game screens form_managers.rs, its manager hook)
ops! {
    /// The form's manager `a` deleted by its kind (`UIForm::SetFormManager`'s and the form's destructor's).
    form_manager_delete => |o, a, b, f| {
        if a != 0 && *(a as *const usize) == direct::FORM_MANAGER_POST_GAME {
            drop(Box::from_raw(a as *mut usize));
        } else if a != 0 {
            (crate::lle_hosts::hooks().form_manager_delete)(a as usize);
        }
        0
    };
}

/// No-op: `ee_ui_combo_construct` now returns `Option<ComboRef>` directly to its caller.
pub(crate) fn combo_set_rust(_combo: usize, _rust: usize) {}

/// `list->GetSelectedBackground()->GetColorPerVertex(rgb, rgb, rgb, rgb)` (the rhombus is its Rust primitive alone).
pub(crate) fn list_selected_color(list: usize, rgb: crate::lle_cpp::EeUiShimF32Out) {
    let rhombus = direct::list_call(list as Cpp, crate::listobj::EeUiListCall::SelectedBackground, 0, 0).unwrap_or(0);
    let out = rgb.0 as *const c_void;
    // SAFETY: the list's live rhombus (a GERhombus is its primitive's pointer, User Interface.cpp's static_assert)
    unsafe {
        let prim = ee_render::ge::cppobj::plain::<ee_render::ge::prim::EeGePrim>(rhombus as usize);
        ee_render::ge::prim::ee_ge_prim_vertices4(
            prim,
            ee_render::ge::bmpobj::EeGeBmpOp::VertexGetColor,
            out,
            out,
            out,
            out,
        );
    }
}
