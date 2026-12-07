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

/// The character at `p` and its byte length, reading no further than the terminator (0, 0 at it).
unsafe fn decode_at(p: *const u8) -> (u32, usize) {
    let b0 = *p;
    if b0 == 0 {
        return (0, 0);
    }
    let n = utf8::lead_len(b0);
    if n <= 1 {
        return utf8::decode(std::slice::from_raw_parts(p, 1));
    }
    // a NUL is never a trail byte: reading one byte at a time up to the first that cannot continue stays in bounds
    let mut buf = [0u8; 4];
    buf[0] = b0;
    let mut have = 1;
    while have < n {
        let b = *p.add(have);
        if b & 0xC0 != 0x80 {
            break;
        }
        buf[have] = b;
        have += 1;
    }
    utf8::decode(&buf[..have])
}

fn sign(v: i32) -> c_int {
    v.signum()
}

// ---- byte strings

pub unsafe fn PlatStrICmp(left: *const c_char, right: *const c_char) -> c_int {
    utf8::compare_folded(c_text::bytes(left), c_text::bytes(right))
}

/// MSVC `_itoa`: a minus sign only in radix 10; other radices format the value's 32-bit two's complement.
pub unsafe fn PlatIToA(value: c_int, buffer: *mut c_char, radix: c_int) -> *mut c_char {
    if !(2..=36).contains(&radix) {
        *buffer = 0;
        return buffer;
    }
    let negative = radix == 10 && value < 0;
    let mut magnitude = if negative { (value as u32).wrapping_neg() } else { value as u32 };
    let radix = radix as u32;
    let mut digits = [0u8; 33];
    let mut n = 0;
    loop {
        let d = (magnitude % radix) as u8;
        digits[n] = if d < 10 { b'0' + d } else { b'a' + d - 10 };
        n += 1;
        magnitude /= radix;
        if magnitude == 0 {
            break;
        }
    }
    let mut p = buffer;
    if negative {
        *p = b'-' as c_char;
        p = p.add(1);
    }
    while n > 0 {
        n -= 1;
        *p = digits[n] as c_char;
        p = p.add(1);
    }
    *p = 0;
    buffer
}

// ---- multibyte strings (UTF-8)

pub unsafe fn PlatMbsLen(s: *const u8) -> usize {
    utf8::char_len(c_text::bytes(s.cast()))
}

pub unsafe fn PlatMbsInc(current: *const u8) -> *mut u8 {
    current.add(decode_at(current).1.max(1)).cast_mut()
}

pub unsafe extern "C" fn PlatMbsNInc(current: *const u8, characters: usize) -> *mut u8 {
    if current.is_null() {
        return null_mut();
    }
    let mut p = current;
    for _ in 0..characters {
        if *p == 0 {
            break;
        }
        p = p.add(decode_at(p).1.max(1));
    }
    p.cast_mut()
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

pub unsafe fn PlatMbsUpr(s: *mut u8) -> *mut u8 {
    let n = c_text::bytes(s.cast()).len();
    utf8::map_in_place(std::slice::from_raw_parts_mut(s, n), utf8::upper);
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
    let (cp, n) = if text.is_null() { (0, 0) } else { decode_at(text.cast()) };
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
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::CStr;
    use std::ptr::null;

    fn c(text: &[u8]) -> Vec<u8> {
        crate::plat_core::c_text::terminated(text)
    }

    #[test]
    fn c_api_contract() {
        // the checks of tests/platform/plat_test.cpp "strings"
        unsafe {
            assert_eq!(PlatStrICmp(c"Hello".as_ptr(), c"hELLO".as_ptr()), 0);
            assert!(PlatStrICmp(c"abc".as_ptr(), c"ABD".as_ptr()) < 0);
            assert!(PlatStrICmp(c"b".as_ptr(), c"A".as_ptr()) > 0);
            assert!(PlatStrICmp(c"_".as_ptr(), c"a".as_ptr()) < 0);
            assert_eq!(PlatStrICmp(c"École".as_ptr(), c"école".as_ptr()), 0);
            let mut buffer = [0 as c_char; 40];
            let text = |p: *mut c_char| CStr::from_ptr(p).to_bytes().to_vec();
            assert_eq!(text(PlatIToA(-123, buffer.as_mut_ptr(), 10)), b"-123");
            assert_eq!(text(PlatIToA(255, buffer.as_mut_ptr(), 16)), b"ff");
            assert_eq!(text(PlatIToA(-1, buffer.as_mut_ptr(), 16)), b"ffffffff");
            assert_eq!(text(PlatIToA(5, buffer.as_mut_ptr(), 2)), b"101");
            assert_eq!(text(PlatIToA(5, buffer.as_mut_ptr(), 1)), b"");

            let s = c"Empire Earth".as_ptr().cast::<u8>();
            assert_eq!(PlatMbsLen(s), 12);
            assert_eq!(PlatMbsInc(s), s.add(1).cast_mut());
            assert_eq!(PlatMbsNInc(s, 7), s.add(7).cast_mut());
            assert_eq!(PlatMbsNInc(s, 99), s.add(12).cast_mut());
            assert!(PlatMbsNInc(null(), 3).is_null());
            let u = c"EMPIRE EARTH".as_ptr().cast::<u8>();
            assert!(PlatMbsCmp(s, u) > 0);
            assert_eq!(PlatMbsICmp(s, u), 0);

            let mut text_buf = *b"Empire Earth: AoC\0";
            PlatMbsUpr(text_buf.as_mut_ptr());
            assert_eq!(&text_buf, b"EMPIRE EARTH: AOC\0");
            PlatMbsLwr(text_buf.as_mut_ptr());
            assert_eq!(&text_buf, b"empire earth: aoc\0");
            assert_ne!(PlatIsMbcSpace(b' ' as u32), 0);
            assert_ne!(PlatIsMbcSpace(b'\t' as u32), 0);
            assert_eq!(PlatIsMbcSpace(b'x' as u32), 0);
            assert_ne!(PlatIsMbcDigit(b'7' as u32), 0);
            assert_eq!(PlatIsMbcDigit(b'a' as u32), 0);
            assert_eq!(PlatIsMbbLead(b'A' as u32), 0);
            assert_ne!(PlatIsMbbLead(0xC3), 0);
            assert_eq!(PlatIsMbbLead(0x1C3), 0);
        }
    }

    #[test]
    fn multi_byte_characters_through_the_c_api() {
        unsafe {
            let t = c("aé€😀".as_bytes());
            let s = t.as_ptr();
            assert_eq!(PlatMbsLen(s), 4);
            assert_eq!(PlatMbsInc(s.add(1)), s.add(3).cast_mut());
            assert_eq!(PlatMbsInc(s.add(10)), s.add(11).cast_mut(), "at the terminator: one on, as _mbsinc");
            assert_eq!(PlatMbsNInc(s, 3), s.add(6).cast_mut());
            let u = c("AÉ€😀".as_bytes());
            assert_eq!(PlatMbsICmp(s, u.as_ptr()), 0);

            let mut case = c("Café École ß".as_bytes());
            PlatMbsUpr(case.as_mut_ptr());
            assert_eq!(&case[..case.len() - 1], "CAFÉ ÉCOLE ß".as_bytes());
            PlatMbsLwr(case.as_mut_ptr());
            assert_eq!(&case[..case.len() - 1], "café école ß".as_bytes());
            // stray bytes: one character each, never stepped past the terminator
            let junk = c(&[0xC3, b'x', 0xE2, 0x82]);
            let j = junk.as_ptr();
            assert_eq!(PlatMbsLen(j), 4);
            assert_eq!(PlatMbsInc(j), j.add(1).cast_mut());
            assert_eq!(PlatMbsNInc(j, 9), j.add(4).cast_mut());
            assert_ne!(PlatMbsICmp(j, c(&[0xC4, b'x', 0xE2, 0x82]).as_ptr()), 0);
        }
    }

    #[test]
    fn code_point_and_wide_exports() {
        unsafe {
            let mut n = 0u32;
            assert_eq!(PlatUtf8Decode(c"€x".as_ptr(), &mut n), 0x20AC);
            assert_eq!(n, 3);
            assert_eq!(PlatUtf8Decode(c"".as_ptr(), &mut n), 0);
            assert_eq!(n, 0);
            assert_eq!(PlatUtf8Decode(null(), null_mut()), 0);
            let stray = c(&[0xE2, 0x82]);
            assert_eq!(PlatUtf8Decode(stray.as_ptr().cast(), &mut n), utf8::STRAY_BASE + 0xE2);
            assert_eq!(n, 1);
            assert_eq!(PlatCp1252ByteOf(0x2019), 0x92);
            assert_eq!(PlatCp1252ByteOf(0x4E2D), -1);

            let mut w = [0 as WChar; 8];
            assert_eq!(PlatUtf8ToWide(c"aé€".as_ptr(), PLAT_TEXT_TERMINATED, w.as_mut_ptr(), 8), 3);
            assert_eq!([w[0] as u32, w[1] as u32, w[2] as u32, w[3] as u32], [0x61, 0xE9, 0x20AC, 0]);
            assert_eq!(PlatUtf8ToWide(c"abcd".as_ptr(), PLAT_TEXT_TERMINATED, null_mut(), 0), 4);
            assert_eq!(PlatUtf8ToWide(c"abcdef".as_ptr(), 6, w.as_mut_ptr(), 3), 3, "no room for a terminator");
            assert_eq!(w[2] as u32, b'c' as u32);
            assert_eq!(PlatUtf8ToWide(null(), PLAT_TEXT_TERMINATED, w.as_mut_ptr(), 8), 0);
            assert_eq!(w[0], 0);
            let mut back = [0 as c_char; 16];
            let wide: [WChar; 4] = [0x41, 0x20AC, 0xE9, 0];
            assert_eq!(PlatWideToUtf8(wide.as_ptr(), PLAT_TEXT_TERMINATED, back.as_mut_ptr(), 16), 6);
            assert_eq!(CStr::from_ptr(back.as_ptr()).to_bytes(), "A€é".as_bytes());
            assert_eq!(PlatWideToUtf8(wide.as_ptr(), 3, null_mut(), 0), 6);
            assert_eq!(PlatWideToUtf8(null(), PLAT_TEXT_TERMINATED, back.as_mut_ptr(), 16), 0);
            // a counted text converts its embedded zeros
            let zeros: [WChar; 3] = [0x41, 0, 0x42];
            assert_eq!(PlatWideToUtf8(zeros.as_ptr(), 3, back.as_mut_ptr(), 16), 3);
            assert_eq!(back[..3].iter().map(|&x| x as u8).collect::<Vec<u8>>(), b"A\0B");
            #[cfg(windows)]
            {
                let pair: [WChar; 3] = [0xD83D, 0xDE00, 0];
                assert_eq!(PlatWideToUtf8(pair.as_ptr(), PLAT_TEXT_TERMINATED, back.as_mut_ptr(), 16), 4);
                let lone: [WChar; 2] = [0xDC00, 0];
                assert_eq!(PlatWideToUtf8(lone.as_ptr(), PLAT_TEXT_TERMINATED, back.as_mut_ptr(), 16), 3);
            }
            assert_eq!(PlatCp1252ToUtf8(c"caf\xe9 \x80".as_ptr(), PLAT_TEXT_TERMINATED, back.as_mut_ptr(), 16), 9);
            assert_eq!(CStr::from_ptr(back.as_ptr()).to_bytes(), "café €".as_bytes());
            assert_eq!(PlatCp1252ToUtf8(c"caf\xe9".as_ptr(), 4, null_mut(), 0), 5);
        }
    }

    /// The ASCII rows of the golden file captured from the Win32 C++ under code page 1252 (PORT_LEARNINGS "The
    /// platform leaves in Rust"): what the UCRT answered for ASCII is what the UTF-8 implementation answers.
    mod golden {
        use super::*;

        fn parse_hex(text: &str) -> Vec<u8> {
            (0..text.len() / 2).map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap()).collect()
        }

        fn table(data: &str) -> HashMap<String, Vec<Vec<String>>> {
            let mut out: HashMap<String, Vec<Vec<String>>> = HashMap::new();
            for line in data.lines() {
                let mut fields: Vec<String> = line.split(' ').map(str::to_owned).collect();
                if fields.len() < 2 {
                    continue;
                }
                let section = fields.remove(0);
                out.entry(section).or_default().push(fields);
            }
            out
        }

        /// Runs a function over the rows of one section whose byte inputs are all ASCII.
        fn check_section<F: Fn(&[Vec<u8>], &[String]) -> String>(
            rows: &HashMap<String, Vec<Vec<String>>>,
            name: &str,
            arguments: usize,
            function: F,
        ) -> usize {
            let rows = rows.get(name).unwrap_or_else(|| panic!("no golden section {name}"));
            let mut n = 0;
            for row in rows {
                let inputs: Vec<Vec<u8>> = row[..arguments].iter().map(|t| parse_hex(t)).collect();
                if inputs.iter().any(|i| !i.is_ascii()) {
                    continue;
                }
                let expected = row[row.len() - 1].clone();
                assert_eq!(function(&inputs, row), expected, "{name} {row:?}");
                n += 1;
            }
            n
        }

        fn offset_of(buffer: &[u8], p: *const u8) -> String {
            if p.is_null() {
                "null".to_string()
            } else {
                ((p as usize) - (buffer.as_ptr() as usize)).to_string()
            }
        }

        fn digits(row: &[String], index: usize) -> usize {
            row[index].parse().unwrap()
        }

        fn hex(data: &[u8]) -> String {
            data.iter().map(|b| format!("{b:02x}")).collect()
        }

        #[test]
        fn ascii_rows_of_the_win32_goldens() {
            let t = table(include_str!("golden_crt_1252.txt"));
            let mut n = 0;
            n += check_section(&t, "strnicmp", 2, |i, r| {
                utf8::compare_folded_bytes(&i[0], &i[1], digits(r, 2)).to_string()
            });
            n += check_section(&t, "mbsnbcnt", 1, |i, r| utf8::bytes_of_chars(&i[0], digits(r, 1)).to_string());
            n += check_section(&t, "mbsnccnt", 1, |i, r| utf8::chars_in_bytes(&i[0], digits(r, 1)).to_string());
            n += check_section(&t, "mbsnbcmp", 2, |i, r| {
                let count = digits(r, 2);
                sign(utf8::compare(&i[0][..count.min(i[0].len())], &i[1][..count.min(i[1].len())])).to_string()
            });
            n += check_section(&t, "mbsncmp", 2, |i, r| {
                sign(utf8::compare_chars(&i[0], &i[1], digits(r, 2))).to_string()
            });
            n += check_section(&t, "mbsnbicmp", 2, |i, r| {
                utf8::compare_folded_bytes(&i[0], &i[1], digits(r, 2)).to_string()
            });
            n += check_section(&t, "mbsdec", 1, |i, r| {
                let at = digits(r, 1);
                if at == 0 {
                    "null".to_string()
                } else {
                    utf8::prev(&i[0][..at], at).to_string()
                }
            });
            n += check_section(&t, "mbschr", 1, |i, r| {
                let ch: c_uint = r[1].parse().unwrap();
                if ch >= 0x80 {
                    return r[2].clone();
                }
                if ch == 0 {
                    return i[0].len().to_string();
                }
                match utf8::find_char(&i[0], ch) {
                    Some(at) => at.to_string(),
                    None => "null".to_string(),
                }
            });
            n += check_section(&t, "ismbc", 0, |_, r| {
                let v: c_uint = r[1].parse().unwrap();
                if v >= 0x80 {
                    return r[2].clone(); // the code page's own lead bytes and spaces: not ASCII
                }
                match r[0].as_str() {
                    "space" => (PlatIsMbcSpace(v) != 0).to_string(),
                    "digit" => (PlatIsMbcDigit(v) != 0).to_string(),
                    _ => (PlatIsMbbLead(v) != 0).to_string(),
                }
            });
            unsafe {
                n += check_section(&t, "stricmp", 2, |i, _| {
                    PlatStrICmp(c(&i[0]).as_ptr().cast(), c(&i[1]).as_ptr().cast()).to_string()
                });
                n += check_section(&t, "itoa", 0, |_, r| {
                    let mut buffer = [0 as c_char; 64];
                    let out = PlatIToA(r[0].parse().unwrap(), buffer.as_mut_ptr(), r[1].parse().unwrap());
                    String::from_utf8(CStr::from_ptr(out).to_bytes().to_vec()).unwrap()
                });
                n += check_section(&t, "mbslen", 1, |i, _| PlatMbsLen(c(&i[0]).as_ptr()).to_string());
                n +=
                    check_section(&t, "mbscmp", 2, |i, _| PlatMbsCmp(c(&i[0]).as_ptr(), c(&i[1]).as_ptr()).to_string());
                n += check_section(&t, "mbsicmp", 2, |i, _| {
                    PlatMbsICmp(c(&i[0]).as_ptr(), c(&i[1]).as_ptr()).to_string()
                });
                n += check_section(&t, "mbsninc", 1, |i, r| {
                    let s = c(&i[0]);
                    offset_of(&s, PlatMbsNInc(s.as_ptr(), digits(r, 1)))
                });
                n += check_section(&t, "mbscase", 1, |i, r| {
                    let mut s = c(&i[0]);
                    match r[1].as_str() {
                        "lwr" => PlatMbsLwr(s.as_mut_ptr()),
                        _ => PlatMbsUpr(s.as_mut_ptr()),
                    };
                    hex(&s[..s.len() - 1])
                });
                n += check_section(&t, "mbsinc", 1, |i, _| {
                    let s = c(&i[0]);
                    offset_of(&s, PlatMbsInc(s.as_ptr()))
                });
            }
            assert!(n >= 1100, "the ASCII golden rows: {n}");
        }
    }
}
