//! The C ABI of `parser` for the C++ `StringParser` (WONLobbyParser.h): the C++ object keeps its text pointer, its
//! position and its width; each call passes the text (NUL-terminated, units of 1 byte narrow or `sizeof(wchar_t)`
//! wide), the position to move, and gets the result. The character classes are the C runtime's (`CrtCtype`), so
//! the locale the game sets still decides them.

use std::ffi::c_void;

use crate::ffi::EeWonByteSink;
use crate::parser::{Ctype, Parser, Text};

/// Receives wide units (`wchar_t` values); valid only during the call.
pub type EeWonWideUnitSink = unsafe extern "C" fn(context: *mut c_void, units: *const u32, count: usize);

struct RawText {
    text: *const c_void,
    unit_size: u32,
}

impl Text for RawText {
    fn char_at(&self, index: i32) -> u8 {
        if self.unit_size == 1 {
            self.wchar_at(index) as u8
        } else {
            let unit = self.wchar_at(index);
            if unit < 256 {
                unit as u8
            } else {
                0xff
            }
        }
    }
    fn wchar_at(&self, index: i32) -> u32 {
        let i = index as isize;
        // SAFETY: the C++ cursor reads only inside its NUL-terminated text, as the original did (the contract of
        // every function below); the pointer may be unaligned for nothing, wchar_t arrays are aligned
        unsafe {
            match self.unit_size {
                1 => u32::from(*(self.text as *const u8).offset(i)),
                2 => u32::from(*(self.text as *const u16).offset(i)),
                _ => *(self.text as *const u32).offset(i),
            }
        }
    }
}

/// C-locale character classification for the parser.
pub(crate) struct CrtCtype;

impl Ctype for CrtCtype {
    fn is_space(&self, c: i32) -> bool {
        crate::parser::CLocale.is_space(c)
    }
    fn is_digit(&self, c: i32) -> bool {
        crate::parser::CLocale.is_digit(c)
    }
    fn is_xdigit(&self, c: i32) -> bool {
        crate::parser::CLocale.is_xdigit(c)
    }
    fn is_alnum(&self, c: i32) -> bool {
        crate::parser::CLocale.is_alnum(c)
    }
    fn to_upper(&self, c: i32) -> i32 {
        crate::parser::CLocale.to_upper(c)
    }
    fn to_lower(&self, c: i32) -> i32 {
        crate::parser::CLocale.to_lower(c)
    }
}

unsafe fn with<R>(
    text: *const c_void,
    unit_size: u32,
    pos: *mut i32,
    f: impl FnOnce(&mut Parser<'_, RawText, CrtCtype>) -> R,
) -> R {
    let raw = RawText { text, unit_size };
    // SAFETY: `pos` is the C++ object's position (each function's contract)
    let mut p = Parser::new(&raw, &CrtCtype, unsafe { *pos });
    let r = f(&mut p);
    unsafe { *pos = p.pos };
    r
}

/// `StringParser(text).ReadValue(std::list<std::string>&)` over a narrow text (cut at its first NUL, as `c_str()`):
/// a token, then another after each `,` (a string read never fails), R6 WON round 34 (the lobby's address names).
pub fn read_string_list(text: &[u8]) -> Vec<Vec<u8>> {
    struct SliceText<'a>(&'a [u8]);
    impl Text for SliceText<'_> {
        fn char_at(&self, index: i32) -> u8 {
            usize::try_from(index).ok().and_then(|i| self.0.get(i).copied()).unwrap_or(0)
        }
        fn wchar_at(&self, index: i32) -> u32 {
            u32::from(self.char_at(index))
        }
    }
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let slice = SliceText(&text[..end]);
    let mut p = Parser::new(&slice, &CrtCtype, 0);
    let mut out = Vec::new();
    loop {
        out.push(p.read_string(false));
        if !p.check_next_char(',' as i32) {
            break;
        }
    }
    out
}

pub(crate) unsafe fn read_string(
    text: *const c_void,
    unit_size: u32,
    pos: &mut i32,
    stop_at_whitespace: bool,
) -> Vec<u8> {
    let raw = RawText { text, unit_size };
    let mut p = Parser::new(&raw, &CrtCtype, *pos);
    let out = p.read_string(stop_at_whitespace);
    *pos = p.pos;
    out
}

pub(crate) unsafe fn read_wstring(
    text: *const c_void,
    unit_size: u32,
    pos: &mut i32,
    stop_at_whitespace: bool,
) -> Vec<u32> {
    let raw = RawText { text, unit_size };
    let mut p = Parser::new(&raw, &CrtCtype, *pos);
    let out = p.read_wstring(stop_at_whitespace);
    *pos = p.pos;
    out
}

/// `StringParser::GetChar(offset)` at `pos`.
///
/// # Safety
/// `text` is a NUL-terminated string of `unit_size`-byte units (1, 2 or 4) and `pos + offset` inside it.
pub unsafe fn ee_won_parser_get_char(text: *const c_void, unit_size: u32, pos: i32, offset: i32) -> u8 {
    RawText { text, unit_size }.char_at(pos.wrapping_add(offset))
}

/// `StringParser::GetWChar(offset)` at `pos`.
///
/// # Safety
/// As `ee_won_parser_get_char`.
pub unsafe fn ee_won_parser_get_wchar(text: *const c_void, unit_size: u32, pos: i32, offset: i32) -> u32 {
    RawText { text, unit_size }.wchar_at(pos.wrapping_add(offset))
}

/// `StringParser::SkipWhitespace`.
///
/// # Safety
/// `text` is a NUL-terminated string of `unit_size`-byte units, `*pos` inside it.
pub unsafe fn ee_won_parser_skip_whitespace(text: *const c_void, unit_size: u32, pos: *mut i32) {
    unsafe { with(text, unit_size, pos, |p| p.skip_whitespace()) }
}

/// `StringParser::CheckNextChar(ch)`.
///
/// # Safety
/// As `ee_won_parser_skip_whitespace`.
pub unsafe fn ee_won_parser_check_next_char(text: *const c_void, unit_size: u32, pos: *mut i32, ch: i32) -> bool {
    unsafe { with(text, unit_size, pos, |p| p.check_next_char(ch)) }
}

/// `StringParser::ReadString(std::string&, stopAtWhitespace)`: the token to `sink` (always true in the C++).
///
/// # Safety
/// As `ee_won_parser_skip_whitespace`; `sink` takes the bytes.
pub unsafe fn ee_won_parser_read_string(
    text: *const c_void,
    unit_size: u32,
    pos: *mut i32,
    stop_at_whitespace: bool,
    sink: EeWonByteSink,
    context: *mut c_void,
) {
    let out = unsafe { with(text, unit_size, pos, |p| p.read_string(stop_at_whitespace)) };
    unsafe { sink(context, out.as_ptr(), out.len()) }
}

/// `StringParser::ReadString(std::wstring&, stopAtWhitespace)`: the token's units to `sink`.
///
/// # Safety
/// As `ee_won_parser_read_string`.
pub unsafe fn ee_won_parser_read_wstring(
    text: *const c_void,
    unit_size: u32,
    pos: *mut i32,
    stop_at_whitespace: bool,
    sink: EeWonWideUnitSink,
    context: *mut c_void,
) {
    let out = unsafe { with(text, unit_size, pos, |p| p.read_wstring(stop_at_whitespace)) };
    unsafe { sink(context, out.as_ptr(), out.len()) }
}

/// `StringParser::ReadValue(int&)`: true and `*out` when the cursor moved; `*out` untouched otherwise.
///
/// # Safety
/// As `ee_won_parser_skip_whitespace`; `out` is valid.
pub unsafe fn ee_won_parser_read_int(text: *const c_void, unit_size: u32, pos: *mut i32, out: *mut i32) -> bool {
    match unsafe { with(text, unit_size, pos, |p| p.read_int()) } {
        Some(v) => {
            unsafe { *out = v };
            true
        }
        None => false,
    }
}

/// `StringParser::ReadValue(bool&)`: true and `*out` for a boolean word; `*out` untouched otherwise.
///
/// # Safety
/// As `ee_won_parser_read_int`.
pub unsafe fn ee_won_parser_read_bool(text: *const c_void, unit_size: u32, pos: *mut i32, out: *mut bool) -> bool {
    match unsafe { with(text, unit_size, pos, |p| p.read_bool()) } {
        Some(v) => {
            unsafe { *out = v };
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn collect_wide(context: *mut c_void, units: *const u32, count: usize) {
        let v = unsafe { &mut *(context as *mut Vec<u32>) };
        v.extend_from_slice(unsafe { std::slice::from_raw_parts(units, count) });
    }

    #[test]
    fn raw_text_in_every_unit_size() {
        let narrow = b"  x\0";
        let wide16: Vec<u16> = vec![0x20, 0x263a, 0x41, 0];
        let wide32: Vec<u32> = vec![0x20, 0x263a, 0x41, 0];
        let mut pos = 0;
        unsafe { ee_won_parser_skip_whitespace(narrow.as_ptr().cast(), 1, &mut pos) };
        assert_eq!(pos, 2);
        for (text, size) in [(wide16.as_ptr().cast::<c_void>(), 2), (wide32.as_ptr().cast(), 4)] {
            let mut pos = 0;
            unsafe { ee_won_parser_skip_whitespace(text, size, &mut pos) };
            assert_eq!(pos, 1);
            assert_eq!(unsafe { ee_won_parser_get_char(text, size, pos, 0) }, 0xff);
            assert_eq!(unsafe { ee_won_parser_get_wchar(text, size, pos, 0) }, 0x263a);
            let mut out = Vec::<u32>::new();
            unsafe {
                ee_won_parser_read_wstring(
                    text,
                    size,
                    &mut pos,
                    false,
                    collect_wide,
                    (&mut out as *mut Vec<u32>).cast(),
                )
            };
            assert_eq!(out, vec![0x263a, 0x41]);
            assert_eq!(pos, 3);
        }
    }

    #[test]
    fn reads_int_and_bool() {
        let text = b"-0x10 yes\0";
        let mut pos = 0;
        let mut v = 7;
        assert!(unsafe { ee_won_parser_read_int(text.as_ptr().cast(), 1, &mut pos, &mut v) });
        assert_eq!((v, pos), (-16, 5));
        let mut b = false;
        assert!(unsafe { ee_won_parser_read_bool(text.as_ptr().cast(), 1, &mut pos, &mut b) });
        assert!(b);
        let mut v = 7;
        assert!(!unsafe { ee_won_parser_read_int(text.as_ptr().cast(), 1, &mut pos, &mut v) });
        assert_eq!(v, 7, "untouched on failure");
    }
}
