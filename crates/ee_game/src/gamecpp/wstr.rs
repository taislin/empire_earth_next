//! The C++ `UWideString`s the messages' bodies build and read (lle/UWideString.h: one pointer to the Rust record,
//! ee_base ustring): what were EEMessage.cpp's string cases (StrNew1K, StrLength, the formats and appends, the chat
//! texts) and the chat log's lines (`gUserInterface->AddChatLogEntry`, ee/EEUserInterface.h: a 0x418 post of a Rust
//! chat entry). Game core round 24.

use std::ffi::{c_char, c_void};

use ee_base::ustring::{EeUWideString, EeUWideStringObj};

use super::P;

/// The handle of a live C++ `UWideString` at `s`.
pub(crate) fn obj<'a>(s: P) -> &'a EeUWideStringObj {
    // SAFETY: a live UWideString handle
    unsafe { &*(s as *const EeUWideStringObj) }
}

/// The mutable handle of a live C++ `UWideString` at `s`.
pub(crate) fn obj_mut<'a>(s: P) -> &'a mut EeUWideStringObj {
    // SAFETY: a live UWideString handle
    unsafe { &mut *(s as *mut EeUWideStringObj) }
}

/// The record of a live C++ `UWideString` at `s` (its one member).
pub(crate) fn state(s: P) -> *mut EeUWideString {
    obj(s).rec
}

/// `s.GetLength()` (characters).
pub(crate) fn len(s: P) -> i64 {
    obj(s).length() as i64
}

/// `(const char*)s`'s bytes up to the terminator.
pub(crate) fn bytes(s: P) -> Vec<u8> {
    obj(s).bytes().to_vec()
}

#[cfg(not(test))]
fn c_text(text: &[u8]) -> Vec<u8> {
    let mut z: Vec<u8> = text.iter().copied().take_while(|&b| b != 0).collect();
    z.push(0);
    z
}

/// `s = text` (the text cut at its first NUL).
pub(crate) fn assign(s: P, text: &[u8]) {
    obj_mut(s).assign_bytes(text)
}

/// `s = other` (two live strings).
pub(crate) fn assign_from(s: P, other: P) {
    obj_mut(s).assign(obj(other))
}

/// `s += text`.
pub(crate) fn append(s: P, text: &[u8]) {
    obj_mut(s).append_bytes(text)
}

unsafe extern "C" fn assign_resource(target: *mut c_void, text: *const c_char) {
    // SAFETY: `target` a live UWideString (resource's contract), `text` a C string
    let bytes = if text.is_null() { &[][..] } else { unsafe { std::ffi::CStr::from_ptr(text).to_bytes() } };
    obj_mut(target as P).assign_bytes(bytes);
}

/// `gResource->GetString(id, s)` (lle/UResourceFile.h): the string, or `s` left as it was and a native error.
pub(crate) fn resource(s: P, id: i64) -> i64 {
    // SAFETY: a live string; the assign callback writes it
    unsafe { ee_base::util::strings::ee_util_resource_string_get(id as u16, assign_resource, s as *mut c_void) as i64 }
}

/// A `UWideString` Rust made (`new UWideString` / `UWideString(characters)`), deleted when it goes; `.0` is the C++
/// object's address (a `UWideString*`, a boxed handle, so it stays put).
pub(crate) struct WStr(pub P);

impl WStr {
    fn of(obj: EeUWideStringObj) -> WStr {
        WStr(Box::into_raw(Box::new(obj)) as P)
    }
    /// `UWideString()`.
    pub(crate) fn new() -> WStr {
        WStr::of(EeUWideStringObj::new())
    }
    /// `UWideString(text)` (the text cut at its first NUL).
    pub(crate) fn from_text(text: &[u8]) -> WStr {
        WStr::of(EeUWideStringObj::from_bytes(text))
    }
    /// `UWideString(characters)` (capacity for that many characters).
    pub(crate) fn with_characters(characters: u32) -> WStr {
        WStr::of(EeUWideStringObj::with_characters(characters))
    }
}

impl Drop for WStr {
    fn drop(&mut self) {
        // SAFETY: the handle and record this made, not used again
        unsafe {
            let mut handle = Box::from_raw(self.0 as *mut EeUWideStringObj);
            handle.free();
        }
    }
}

/// The narrow C++ `UString`s (lle/UString.h: one pointer to the Rust record, ee_base ustring), as the wide ones
/// above (game core 24, fork E: were EEGameLog.cpp's `EpNarrow*` cases).
pub(crate) mod narrow {
    use ee_base::ustring::{EeUString, EeUStringObj};

    use super::P;

    /// The handle of a live C++ `UString` at `s`.
    pub(crate) fn obj<'a>(s: P) -> &'a EeUStringObj {
        // SAFETY: a live UString handle
        unsafe { &*(s as *const EeUStringObj) }
    }

    /// The mutable handle of a live C++ `UString` at `s`.
    pub(crate) fn obj_mut<'a>(s: P) -> &'a mut EeUStringObj {
        // SAFETY: a live UString handle
        unsafe { &mut *(s as *mut EeUStringObj) }
    }

    /// The record of a live C++ `UString` at `s` (its one member).
    pub(crate) fn state(s: P) -> *mut EeUString {
        obj(s).rec
    }

    /// `(const char*)s`'s bytes up to the terminator.
    pub(crate) fn bytes(s: P) -> Vec<u8> {
        obj(s).bytes().to_vec()
    }

    /// `s = text` (the text cut at its first NUL).
    pub(crate) fn assign(s: P, text: &[u8]) {
        obj_mut(s).assign_bytes(text)
    }

    /// `s = other` (two live strings: the other's capacity too).
    pub(crate) fn assign_from(s: P, other: P) {
        obj_mut(s).assign(obj(other))
    }

    /// A `UString` Rust made (`UString()`: empty, the default capacity), deleted when it goes; `.0` is the C++
    /// object's address (a boxed handle).
    pub(crate) struct NStr(pub P);

    impl NStr {
        pub(crate) fn new() -> NStr {
            NStr(Box::into_raw(Box::new(EeUStringObj::new())) as P)
        }
    }

    impl Drop for NStr {
        fn drop(&mut self) {
            // SAFETY: the handle and record this made, not used again
            unsafe {
                let mut handle = Box::from_raw(self.0 as *mut EeUStringObj);
                handle.free();
            }
        }
    }

    /// `ToUpper`: the string in upper case.
    pub(crate) fn upper(s: P) {
        obj_mut(s).change_case(true)
    }
}

/// The chat log's display time (`gWorldTable.GetLongValue(kWorldChatLogDisplayTime)`).
pub(crate) fn chat_time() -> u32 {
    ee_data::tables::ee_data_world_entry(ee_data::world_constants::EEWorldConstant::kWorldChatLogDisplayTime as u32)
        .mLongValue as u32
}

/// `gUserInterface->AddChatLogEntry(colour, name, text, time, kind)` (a 0x418 post of a new chat entry; nothing
/// without the UI object).
pub(crate) fn add_chat_line(colour: [f32; 3], name: &[u8], text: &[u8], time: u32, kind: u32) {
    #[cfg(test)]
    let _ = (colour, name, text, time, kind);
    #[cfg(not(test))]
    let head = crate::screens::chat_log_ffi::EeScreensChatLogHead { colour, kind, time };
    #[cfg(not(test))]
    let (name, text) = (c_text(name), c_text(text));
    #[cfg(not(test))]
    crate::screens::ui_objects::ui_post_with(0x418, || {
        crate::screens::chat_log_ffi::ee_screens_chat_entry_new(
            head,
            name.as_ptr().cast::<c_char>(),
            text.as_ptr().cast::<c_char>(),
        ) as *mut c_void
    });
}

/// `gUserInterface->AddChatLogEntry(text, kind)`: a white " > " line shown three times the usual time (the kind is
/// not used: always 2).
pub(crate) fn add_chat(text: P) {
    add_chat_line([1.0, 1.0, 1.0], b" > ", &bytes(text), chat_time().wrapping_mul(3), 2);
}

/// `gUserInterface->AddChatLogEntry(UWideString(text), kind)` (as [`add_chat`]).
pub(crate) fn add_chat_text(text: &[u8]) {
    add_chat_line([1.0, 1.0, 1.0], b" > ", text, chat_time().wrapping_mul(3), 2);
}

/// `AddChatLogEntry(GEColor(1, 1, 1), name, text, the display time * 2, 0)`: a game line in white.
pub(crate) fn add_chat_game_line(text: P, name: P) {
    add_chat_line([1.0, 1.0, 1.0], &bytes(name), &bytes(text), chat_time().wrapping_mul(2), 0);
}

/// `AddChatLogEntry(pl->mColor, pl->mName, text, the display time, 0)`: a player's line.
pub(crate) fn add_chat_player_line(pl: P, text: &[u8]) {
    add_chat_line(super::pcolor(pl), &bytes(super::player_name(pl)), text, chat_time(), 0);
}

/// `f(UString(a), UString(b))`: two C texts as C++ `UString`s (handles Rust makes and frees around the call).
pub(crate) fn with_ustrings(
    a: *const c_char,
    b: *const c_char,
    f: impl FnOnce(*const c_void, *const c_void) -> i32,
) -> i32 {
    use ee_base::ustring::EeUStringObj;
    // SAFETY: NUL-terminated texts (or NULL: an empty string)
    let (mut a, mut b) = unsafe {
        let ab = if a.is_null() { &[][..] } else { std::ffi::CStr::from_ptr(a).to_bytes() };
        let bb = if b.is_null() { &[][..] } else { std::ffi::CStr::from_ptr(b).to_bytes() };
        (EeUStringObj::from_bytes(ab), EeUStringObj::from_bytes(bb))
    };
    let r = f(std::ptr::addr_of!(a) as *const c_void, std::ptr::addr_of!(b) as *const c_void);
    // SAFETY: the handles made above, used by no one after
    unsafe {
        a.free();
        b.free();
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rust_made_string_is_a_cpp_handle() {
        let s = WStr::new();
        assign(s.0, b"Loading");
        append(s.0, b" x");
        assert_eq!(bytes(s.0), b"Loading x");
        assert_eq!(len(s.0), 9);
        let t = WStr::with_characters(0x400);
        assign_from(t.0, s.0);
        assert_eq!(bytes(t.0), b"Loading x");
    }
}
