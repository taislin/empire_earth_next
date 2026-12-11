//! WONGUI's GUIStringData's C ABI: the comparison with narrow text over a C buffer. The algorithms are
//! ee_won_core's `guistring` (every lobby text's comparisons, searches, case maps and conversions).

use std::ffi::c_void;

use ee_won_core::guistring::{compare_narrow, compare_no_case_narrow, widen};
use ee_won_net::chat::{units, CrtChat, EeWonChatText};

unsafe fn text(t: *const c_void, length: u16, wchar_size: u32) -> Vec<u32> {
    unsafe { units(EeWonChatText { text: t, length: usize::from(length) }, wchar_size) }
}

pub(crate) unsafe fn narrow_text<'a>(s: *const u8) -> &'a [u8] {
    if s.is_null() {
        &[]
    } else {
        // SAFETY: a NUL-terminated string (the caller's contract)
        unsafe { std::ffi::CStr::from_ptr(s.cast()) }.to_bytes()
    }
}

/// The search or compare `ee_won_guistring_op` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiStringOp {
    Compare,
    CompareNoCase,
    Find,
    FindNoCase,
    FindOneOf,
    RFind,
}

/// `compare(const char*, offset)` (`no_case` false) or `CompareNoCase(const char*, offset)`.
///
/// # Safety
/// `a` holds `a_length` units of `wchar_size` bytes; `narrow` is NUL-terminated.
pub(crate) unsafe fn ee_won_guistring_compare_narrow(
    a: *const c_void,
    a_length: u16,
    offset: i32,
    narrow: *const u8,
    no_case: bool,
    wchar_size: u32,
) -> i32 {
    let (x, n) = unsafe { (text(a, a_length, wchar_size), widen(narrow_text(narrow), wchar_size)) };
    if no_case {
        compare_no_case_narrow(&x, offset, &n, &CrtChat)
    } else {
        compare_narrow(&x, offset, &n)
    }
}
