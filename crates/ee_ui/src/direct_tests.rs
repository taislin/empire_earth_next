use super::*;
use crate::formobj::{ee_ui_form_free, ee_ui_form_new};

fn p(v: usize) -> *mut c_void {
    v as *mut c_void
}

#[test]
fn put_find_forget() {
    let rec1 = 0x7200usize as *mut EeUiControlFields;
    let rec2 = 0x7300usize as *mut EeUiControlFields;
    put_control(p(0x7100), rec1);
    assert_eq!(fields(p(0x7100)), rec1);
    assert!(fields(core::ptr::null_mut()).is_null());
    // a later object at the same address replaces the first
    put_control(p(0x7100), rec2);
    assert_eq!(fields(p(0x7100)), rec2);
    forget_control(p(0x7100));
    assert!(fields(p(0x7100)).is_null());
    // unknown objects and NULLs are no-ops
    forget_control(p(0x7500));
    put_control(core::ptr::null(), rec1);
    put_control(p(0x7600), core::ptr::null_mut());
    assert!(fields(p(0x7600)).is_null());
}

#[test]
fn unknown_objects_answer_nothing() {
    let x = p(0x7700);
    assert_eq!(manager_call(x, EeUiManagerCall::Pop, 0, 0, 0), 0);
    assert_eq!(form_call(x, EeUiFormCall::FormId, 0, 0), 0);
    assert!(control(x, 3).is_null());
    assert_eq!(control_call(x, EeUiControlCall::TriggerEvent, 0, 0), 0);
    assert_eq!(control_virtual(x, EeUiOp::SetDirty, 1, 0, &mut [0.0; 4]), 0);
    assert!(with_fields(x, |r| r.mId).is_none());
    assert!(button_call(x, EeUiButtonCall::CheckIsChecked, 0, 0).is_none());
    assert!(combo_call(x, EeUiComboCall::DeleteAllEntries, 0, 0).is_none());
    assert!(label_call(x, EeUiLabelCall::LineCount, 0, 0).is_none());
    assert!(label_call_f(x, EeUiLabelCall::SetScrollBarBgColor, 0, 0, &mut [0.0; 4]).is_none());
    assert!(edit_call(x, EeUiEditCall::Clear, 0, 0).is_none());
    assert!(slider_call(x, EeUiSliderCall::CurrentRangeValue, 0, 0).is_none());
    assert_eq!(group_call(x, EeUiEntityGroupCall::Enable, 0), 0);
    assert_eq!(background_call(x, EeUiBgCall::SetVisibility, 1, 0), 0);
}

unsafe fn quiet(_: *mut c_void, _: EeUiOp, _: isize, _: isize, _: isize, _: isize, _: *mut f32) -> isize {
    0
}

#[test]
fn a_form_is_reached_by_its_cpp_pointer() {
    let cpp = p(0x7800);
    let form = ee_ui_form_new(cpp, Some(quiet), 4, 1, p(0x7900), 37, false);
    assert!(super::form(cpp).is_some_and(|f| std::sync::Arc::ptr_eq(&f, &form)));
    assert_eq!(form_call(cpp, EeUiFormCall::FormId, 0, 0), 37);
    assert_eq!(manager_of(cpp), p(0x7900));
    assert!(control(cpp, 2).is_null());
    ee_ui_form_free(&form);
    assert!(super::form(cpp).is_none());
    assert_eq!(form_call(cpp, EeUiFormCall::FormId, 0, 0), 0);
}

#[test]
fn texts() {
    assert_eq!(label_number_text(0), b"0\0");
    assert_eq!(label_number_text(-2147483648), b"-2147483648\0");
    assert_eq!(label_number_text(905), b"905\0");
    assert_eq!(c_text(b"ab\0cd"), b"ab\0");
    assert_eq!(c_text(b""), b"\0");
    assert_eq!(c_text("é".as_bytes()), "é\0".as_bytes());
    // SAFETY: a NUL-terminated literal
    assert_eq!(unsafe { c_bytes(c"xy".as_ptr() as *const c_void) }, b"xy");
    // SAFETY: NULL
    assert!(unsafe { c_bytes(core::ptr::null()) }.is_empty());
}

#[test]
fn a_background_is_found_by_its_cpp_pointer_not_its_record() {
    // the record is registered by its handle pointer
    let (rec, cpp) = (0x7a00usize as *mut EeUiBackgroundFields, p(0x79f8));
    put_background(cpp, rec);
    assert_eq!(background_fields(cpp), rec);
    assert!(background_fields(rec as *mut c_void).is_null());
    forget_background(cpp);
    assert!(background_fields(cpp).is_null());
}
