//! The chat log's C interface (`chat_log.rs`): the entries for the UI thread, the chat log form's host and the saved
//! games, and the saved game's file through the C++ host (`UI Events/EEScreens.cpp`).
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;
use std::sync::Mutex;

use crate::screens::chat_log::{ChatLog, ChatLogEntry, ChatLogFile};
use crate::screens::game_cpp::{
    Cpp, EeScreensShimOut as Out, EeScreensShimText as Text, EeScreensShimULongOut as ULongOut, Ffi,
};

/// A chat log entry's fixed fields (its name and text go as bytes beside it).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensChatLogHead {
    pub colour: [f32; 3],
    pub kind: u32,
    pub time: u32,
}

static CHAT_LOG: Mutex<ChatLog> = Mutex::new(ChatLog::new());

/// `EEUIECLEFormManager::Clear`.
pub fn ee_screens_chat_log_clear() {
    CHAT_LOG.lock().unwrap().entries.clear();
}

/// `EEUIECLEFormManager::GetEntryCount`.
pub fn ee_screens_chat_log_count() -> u32 {
    CHAT_LOG.lock().unwrap().entries.len() as u32
}

/// Entry `index`'s sender (`which` 0) or text (1); empty past the last.
pub(crate) fn text(index: u32, which: u32) -> Vec<u8> {
    let log = CHAT_LOG.lock().unwrap();
    let Some(e) = log.entries.get(index as usize) else { return Vec::new() };
    if which == 0 {
        e.name.clone()
    } else {
        e.text.clone()
    }
}

struct HostFile(*mut c_void);

// the saved game's file through the screens' shims (EEScreens.cpp: the string and colour are its statics)
impl ChatLogFile for HostFile {
    fn read_u32(&mut self) -> (i32, u32) {
        let mut value: u32 = 0;
        let result = Ffi.cl_read_ulong(self.0 as usize, ULongOut::of(&mut value));
        (result, value)
    }
    fn read_string(&mut self) -> (i32, Vec<u8>) {
        let result = Ffi.cl_read_string(self.0 as usize);
        let mut text = Vec::new();
        Ffi.cl_string(Out::of(&mut text));
        (result, text)
    }
    fn read_colour(&mut self) -> (i32, [f32; 3]) {
        let result = Ffi.cl_read_colour(self.0 as usize);
        (result, [Ffi.cl_red(), Ffi.cl_green(), Ffi.cl_blue()])
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        Ffi.cl_write_ulong(self.0 as usize, value)
    }
    fn write_string(&mut self, text: &[u8]) -> i32 {
        Ffi.cl_write_string(self.0 as usize, Text::of(text))
    }
    fn write_colour(&mut self, colour: [f32; 3]) -> i32 {
        Ffi.cl_set_red(colour[0]);
        Ffi.cl_set_green(colour[1]);
        Ffi.cl_set_blue(colour[2]);
        Ffi.cl_write_colour(self.0 as usize)
    }
}

/// `EEUIECLEFormManager::Load` from the saved game `file` (an `FSFile*`).
pub unsafe fn ee_screens_chat_log_load(file: *mut c_void) -> i32 {
    crate::screens::chat_log::load(&CHAT_LOG, &mut HostFile(file))
}

/// `EEUIECLEFormManager::Save` to the saved game `file` (an `FSFile*`).
pub unsafe fn ee_screens_chat_log_save(file: *mut c_void) -> i32 {
    crate::screens::chat_log::save(&CHAT_LOG, &mut HostFile(file))
}

/// A chat line posted to the UI thread (message 0x418; the dialog log's line): the original's `EEChatLogEntry`
/// (UI round 16), its name and text NUL-terminated (`UWideString`'s bytes).
pub struct EeScreensChatEntry {
    pub head: EeScreensChatLogHead,
    pub name: *mut core::ffi::c_char,
    pub text: *mut core::ffi::c_char,
}

fn c_text(text: *const core::ffi::c_char) -> *mut core::ffi::c_char {
    let bytes = if text.is_null() {
        Vec::new()
    } else {
        // SAFETY: the caller's NUL-terminated text
        unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes().to_vec()
    };
    std::ffi::CString::new(bytes).unwrap_or_default().into_raw()
}

fn entry<'a>(entry: usize) -> &'a mut EeScreensChatEntry {
    // SAFETY: every caller's entry came from ee_screens_chat_entry_new / _blank and is not freed
    unsafe { &mut *(entry as *mut EeScreensChatEntry) }
}

/// `new EEChatLogEntry{colour, name, text, kind, time}` (`EEUserInterface::AddChatLogEntry`) -> the entry.
pub fn ee_screens_chat_entry_new(
    head: EeScreensChatLogHead,
    name: *const core::ffi::c_char,
    text: *const core::ffi::c_char,
) -> *mut EeScreensChatEntry {
    Box::into_raw(Box::new(EeScreensChatEntry { head, name: c_text(name), text: c_text(text) }))
}

/// `new EEChatLogEntry` (the dialog log's: white, no name or text, kind and time 0; the original left the kind and
/// time unset) -> the entry.
pub fn ee_screens_chat_entry_blank() -> usize {
    let head = EeScreensChatLogHead { colour: [1.0; 3], kind: 0, time: 0 };
    ee_screens_chat_entry_new(head, core::ptr::null(), core::ptr::null()) as usize
}

/// The entry's text set from NUL-terminated bytes.
pub fn ee_screens_chat_entry_set_text(e: usize, text: *const core::ffi::c_char) {
    let e = entry(e);
    // SAFETY: made by c_text
    drop(unsafe { std::ffi::CString::from_raw(e.text) });
    e.text = c_text(text);
}

/// The entry's kind (`mType`).
pub fn ee_screens_chat_entry_set_kind(e: usize, kind: u32) {
    entry(e).head.kind = kind;
}

/// The entry's kind (`mType`).
pub fn ee_screens_chat_entry_kind(e: usize) -> i64 {
    entry(e).head.kind as i64
}

/// The entry added to the chat log (the original's `EEUIECLEFormManager::AddEntry`).
pub fn ee_screens_chat_entry_log(e: usize) {
    let e = entry(e);
    // SAFETY: made by c_text
    let (name, text) = unsafe { (core::ffi::CStr::from_ptr(e.name), core::ffi::CStr::from_ptr(e.text)) };
    let line = ChatLogEntry {
        colour: e.head.colour,
        name: name.to_bytes().to_vec(),
        text: text.to_bytes().to_vec(),
        kind: e.head.kind,
        time: e.head.time,
    };
    CHAT_LOG.lock().unwrap().add(line);
}

/// The entry freed.
pub fn ee_screens_chat_entry_free(e: usize) {
    if e == 0 {
        return;
    }
    // SAFETY: made by ee_screens_chat_entry_new, not used again
    let e = unsafe { Box::from_raw(e as *mut EeScreensChatEntry) };
    // SAFETY: made by c_text
    unsafe {
        drop(std::ffi::CString::from_raw(e.name));
        drop(std::ffi::CString::from_raw(e.text));
    }
}

/// The dialog log's add (the shim list's second name for [`ee_screens_chat_entry_log`]).
pub fn ee_screens_chat_entry_add(e: usize) {
    ee_screens_chat_entry_log(e);
}

/// The dialog log's delete (the shim list's second name for [`ee_screens_chat_entry_free`]).
pub fn ee_screens_chat_entry_delete(e: usize) {
    ee_screens_chat_entry_free(e);
}

#[cfg(test)]
mod entry_tests {
    use super::*;

    #[test]
    fn a_posted_entry_logs_its_fields_and_frees() {
        let head = EeScreensChatLogHead { colour: [0.5, 0.25, 1.0], kind: 3, time: 7 };
        let e = ee_screens_chat_entry_new(head, c"Ann".as_ptr(), c"hello".as_ptr()) as usize;
        assert_eq!(ee_screens_chat_entry_kind(e), 3);
        ee_screens_chat_entry_set_kind(e, 1);
        ee_screens_chat_entry_set_text(e, c"bye".as_ptr());
        let before = 0;
        ee_screens_chat_entry_log(e);
        let log = CHAT_LOG.lock().unwrap();
        let last = log.entries.back().unwrap();
        let _ = before;
        assert_eq!(
            (last.name.as_slice(), last.text.as_slice(), last.kind, last.time),
            (&b"Ann"[..], &b"bye"[..], 1, 7)
        );
        drop(log);
        ee_screens_chat_entry_free(e);
    }

    #[test]
    fn a_blank_entry_is_white_and_empty() {
        let e = ee_screens_chat_entry_blank();
        assert_eq!(entry(e).head, EeScreensChatLogHead { colour: [1.0; 3], kind: 0, time: 0 });
        ee_screens_chat_entry_free(e);
    }
}
