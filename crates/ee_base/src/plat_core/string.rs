//! `platform/PlatString.h`: the byte-string and multibyte string functions the game's text is written on, over UTF-8
//! (`utf8.rs`, decision D6) on every system: one implementation, no C runtime locale or code page behind it. The
//! `PlatMbs*` names keep the MSVC `_mbs*` contracts (a "character" is one code point, a stray byte one character of
//! its own); the case-insensitive compares fold like the UCRT's `_stricmp`/`_mbsicmp` did for ASCII (to lower case:
//! `'_'` sorts before the letters) and fold the rest of Unicode's simple mapping with it.

use std::ffi::{c_char, c_int, c_uint};
use std::ptr::null_mut;

use crate::plat_core::c_text;
use crate::plat_core::utf8;

/// `wchar_t`: UTF-16 units on Windows, UTF-32 elsewhere.
#[cfg(windows)]
pub type WChar = u16;
#[cfg(not(windows))]
pub type WChar = i32;

/// The value that means "up to the terminator" (`PLAT_TEXT_TERMINATED`).
pub const PLAT_TEXT_TERMINATED: u32 = 0xFFFF_FFFF;

/// Advances `p` by one UTF-8 character (or 1 byte at NUL / invalid lead), reading at most 4 bytes.
fn step_slice(s: &[u8]) -> (u32, usize) {
    if s.is_empty() {
        (0, 0)
    } else {
        utf8::decode(s)
    }
}

fn sign(v: i32) -> c_int {
    v.signum()
}

// ---- byte strings

pub unsafe fn PlatStrICmp(left: *const c_char, right: *const c_char) -> c_int {
    utf8::compare_folded(c_text::bytes(left), c_text::bytes(right))
}

// ---- multibyte strings (UTF-8)

pub unsafe fn PlatMbsLen(s: *const u8) -> usize {
    utf8::char_len(c_text::bytes(s.cast()))
}

pub unsafe fn PlatMbsInc(current: *const u8) -> *mut u8 {
    let (_, n) = step_slice(c_text::bytes(current.cast()));
    current.add(n.max(1)).cast_mut()
}

pub unsafe extern "C" fn PlatMbsNInc(current: *const u8, characters: usize) -> *mut u8 {
    if current.is_null() {
        return null_mut();
    }
    let bytes = c_text::bytes(current.cast());
    let mut off = 0usize;
    for _ in 0..characters {
        if off >= bytes.len() {
            break;
        }
        let (_, n) = step_slice(&bytes[off..]);
        off += n.max(1);
    }
    current.add(off).cast_mut()
}

pub unsafe fn PlatMbsCmp(left: *const u8, right: *const u8) -> c_int {
    sign(utf8::compare(c_text::bytes(left.cast()), c_text::bytes(right.cast())))
}

pub unsafe fn PlatMbsICmp(left: *const u8, right: *const u8) -> c_int {
    utf8::compare_folded(c_text::bytes(left.cast()), c_text::bytes(right.cast()))
}

pub unsafe fn PlatMbsLwr(s: *mut u8) -> *mut u8 {
    let n = c_text::bytes(s.cast()).len();
    utf8::map_in_place(std::slice::from_raw_parts_mut(s, n), utf8::fold);
    s
}

pub fn PlatIsMbcSpace(character: c_uint) -> c_int {
    c_int::from(utf8::is_space(character))
}

pub fn PlatIsMbcDigit(character: c_uint) -> c_int {
    c_int::from(utf8::is_digit(character))
}

pub fn PlatIsMbbLead(byte: c_uint) -> c_int {
    c_int::from(byte <= 0xFF && utf8::is_lead(byte as u8))
}

// ---- code points

/// The character at `text` (0 at the terminator or for NULL); `out_length` (may be NULL) gets its bytes (0 there).
pub unsafe extern "C" fn PlatUtf8Decode(text: *const c_char, out_length: *mut u32) -> u32 {
    let (cp, n) = if text.is_null() { (0, 0) } else { step_slice(c_text::bytes(text)) };
    if !out_length.is_null() {
        *out_length = n as u32;
    }
    cp
}

/// The Windows-1252 byte of a character, -1 when the code page has none.
pub extern "C" fn PlatCp1252ByteOf(character: u32) -> c_int {
    utf8::codepoint_to_cp1252(character).map_or(-1, c_int::from)
}

/// The text of `length` units at `text` (`PLAT_TEXT_TERMINATED`: up to the terminator), empty for NULL.
unsafe fn counted<'a, T: Copy + Default + PartialEq>(text: *const T, length: u32) -> &'a [T] {
    if text.is_null() {
        return &[];
    }
    if length == PLAT_TEXT_TERMINATED {
        let mut n = 0usize;
        while *text.add(n) != T::default() {
            n += 1;
        }
        std::slice::from_raw_parts(text, n)
    } else {
        std::slice::from_raw_parts(text, length as usize)
    }
}

/// Copies `units` into `out`, terminating when room is left -> the units written.
fn copy_units<T: Copy + Default>(units: &[T], out: &mut [T]) -> u32 {
    let n = units.len().min(out.len());
    out[..n].copy_from_slice(&units[..n]);
    if n < out.len() {
        out[n] = T::default();
    }
    n as u32
}

/// UTF-8 -> wide characters (`PlatUtf8ToWide`): a stray byte becomes U+FFFD.
pub unsafe fn PlatUtf8ToWide(text: *const c_char, length: u32, out: *mut WChar, capacity: u32) -> u32 {
    let s = counted(text.cast::<u8>(), length);
    #[cfg(windows)]
    let units: Vec<WChar> = utf8::to_utf16(s);
    #[cfg(not(windows))]
    let units: Vec<WChar> = utf8::to_utf32(s).into_iter().map(|c| c as WChar).collect();
    if out.is_null() {
        return units.len() as u32;
    }
    copy_units(&units, std::slice::from_raw_parts_mut(out, capacity as usize))
}

/// Wide characters -> UTF-8 (`PlatWideToUtf8`): a lone surrogate (or an out-of-range value) becomes U+FFFD.
pub unsafe fn PlatWideToUtf8(text: *const WChar, length: u32, out: *mut c_char, capacity: u32) -> u32 {
    let w = counted(text, length);
    #[cfg(windows)]
    let bytes = utf8::from_utf16(w);
    #[cfg(not(windows))]
    let bytes = utf8::from_utf32(&w.iter().map(|&c| c as u32).collect::<Vec<u32>>());
    if out.is_null() {
        return bytes.len() as u32;
    }
    copy_units(&bytes, std::slice::from_raw_parts_mut(out.cast::<u8>(), capacity as usize))
}

/// Windows-1252 (an old input) -> UTF-8 (`PlatCp1252ToUtf8`).
pub unsafe fn PlatCp1252ToUtf8(text: *const c_char, length: u32, out: *mut c_char, capacity: u32) -> u32 {
    let s = counted(text.cast::<u8>(), length);
    let bytes = utf8::from_cp1252(s);
    if out.is_null() {
        return bytes.len() as u32;
    }
    copy_units(&bytes, std::slice::from_raw_parts_mut(out.cast::<u8>(), capacity as usize))
}

#[cfg(test)]
#[path = "string_tests.rs"]
mod tests;
