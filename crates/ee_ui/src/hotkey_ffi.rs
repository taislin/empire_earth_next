//! `extern "C"` for the hot keys' name (`User Interface/UIHotKey.cpp` `GetHotKeyName`); the hot key is whole in Rust
//! (`hotkeyobj.rs`).
#![allow(clippy::missing_safety_doc)]

#[cfg(not(test))]
use core::ffi::c_char;

#[cfg(not(test))]
use crate::hotkey;

#[cfg(not(test))]
unsafe fn c_bytes<'a>(s: *const c_char) -> Option<&'a [u8]> {
    if s.is_null() {
        None
    } else {
        Some(core::ffi::CStr::from_ptr(s).to_bytes())
    }
}

/// `UIHotKey::GetHotKeyName`: the hot key's modifiers' and key's entity names (ee_base's
/// `ee_input_entity_name`) as the display name, e.g. "Ctrl + Shift + A"; valid until the next call on this thread.
#[cfg(not(test))]
pub fn ee_ui_hotkey_display_name(hk: *const core::ffi::c_void) -> *const c_char {
    thread_local! {
        static NAME: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
    }
    let name_of = |e: *mut core::ffi::c_void| {
        if e.is_null() {
            None
        } else {
            // SAFETY: each entity's name lives as long as the entity
            unsafe { c_bytes(ee_base::input::ffi::ee_input_entity_name(e.cast())) }
        }
    };
    let (modifiers, key) = crate::direct::hotkey(hk as crate::direct::Cpp)
        .map_or(([core::ptr::null_mut(); 3], core::ptr::null_mut()), |h| (h.modifiers(), h.key()));
    let mut name = hotkey::hot_key_name(
        [name_of(modifiers[0]), name_of(modifiers[1]), name_of(modifiers[2])],
        name_of(key).unwrap_or(b""),
    );
    name.push(0);
    NAME.with(|n| {
        *n.borrow_mut() = name;
        n.borrow().as_ptr() as *const c_char
    })
}
