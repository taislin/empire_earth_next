//! WONGUI's StringLocalize::GetStr over GUIStrings (R6 WON round 34): the C++ kept the three formatting functions
//! (inline in WONLobbyGUI.h and WONLobbyCore.h), each one call here; the texts cross as GUIStrings read in place and
//! the result is a new text (guistrobj.rs, R6 WON GUI round 39). The tags are filled by ee_won_core's `localize`.

use std::ffi::c_void;

/// `StringLocalize::GetStr(*text, {first, second, third}, count)`: a new text (no reference) with the tags filled; a
/// NULL substitution (or one past `count`) is dropped.
///
/// # Safety
/// `text` and the non-NULL substitutions are live `GUIString`s; `count` is at most 3.
pub unsafe fn ee_won_gui_localize(
    text: *const c_void,
    first: *const c_void,
    second: *const c_void,
    third: *const c_void,
    count: i32,
) -> *mut crate::guistrobj::EeWonGstr {
    use crate::guistrobj::gstring_units;
    // SAFETY: the contract
    let t = unsafe { gstring_units(text) };
    let n = count.clamp(0, 3) as usize;
    let subs: Vec<Option<Vec<u32>>> = [first, second, third][..n]
        .iter()
        // SAFETY: the contract
        .map(|&p| if p.is_null() { None } else { Some(unsafe { gstring_units(p) }) })
        .collect();
    crate::guistrobj::gstr_from_units(&ee_won_core::localize::get_str(&t, &subs))
}
