//! StringUtil's case functions (WONCommon/StringUtil.cpp) under D6: game text is UTF-8, and the C runtime's
//! character classes are the "C" locale's (the UI thread sets `LC_CTYPE` "C"), so a case map changes only the
//! ASCII letters: a UTF-8 sequence's bytes (all 0x80 and above) and every non-ASCII wide unit pass unchanged, which
//! is what the original's `toupper` / `tolower` / `towupper` / `towlower` did in the game's locale. The compares
//! keep the original's order: narrow text compares its upper-cased bytes as signed `char`s (a UTF-8 byte sorts
//! before ASCII), wide text its upper-cased units as `wchar_t`s; on a common prefix the shorter text is first.

/// ASCII upper / lower case of a byte (the "C" locale's `toupper` / `tolower`).
pub fn upper_byte(b: u8) -> u8 {
    b.to_ascii_uppercase()
}

pub fn lower_byte(b: u8) -> u8 {
    b.to_ascii_lowercase()
}

/// The same for a wide unit (any width: only U+0041-005A / U+0061-007A change).
pub fn upper_unit(u: u32) -> u32 {
    if (0x61..=0x7a).contains(&u) {
        u - 0x20
    } else {
        u
    }
}

pub fn lower_unit(u: u32) -> u32 {
    if (0x41..=0x5a).contains(&u) {
        u + 0x20
    } else {
        u
    }
}

fn order<T: Ord>(a: T, b: T) -> i32 {
    if a < b {
        -1
    } else {
        1
    }
}

/// `StringCompareNoCase`: -1, 0 or 1.
pub fn compare_no_case(a: &[u8], b: &[u8]) -> i32 {
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (upper_byte(x) as i8, upper_byte(y) as i8);
        if x != y {
            return order(x, y);
        }
    }
    if a.len() == b.len() {
        0
    } else {
        order(a.len(), b.len())
    }
}

/// `WStringCompareNoCase` over units widened to `i64` by the caller's `wchar_t` (unsigned 16-bit on Windows,
/// signed 32-bit elsewhere).
pub fn wide_compare_no_case(a: &[i64], b: &[i64]) -> i32 {
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (upper_wide(x), upper_wide(y));
        if x != y {
            return order(x, y);
        }
    }
    if a.len() == b.len() {
        0
    } else {
        order(a.len(), b.len())
    }
}

fn upper_wide(u: i64) -> i64 {
    if (0x61..=0x7a).contains(&u) {
        u - 0x20
    } else {
        u
    }
}

// ---- the C ABI

/// Upper-cases (`upper`) or lower-cases `bytes` in place.
pub fn case_bytes(bytes: &mut [u8], upper: bool) {
    for b in bytes {
        *b = if upper { upper_byte(*b) } else { lower_byte(*b) };
    }
}

/// The same over 16-bit units (Windows' `wchar_t`).
pub fn case_units16(units: &mut [u16], upper: bool) {
    for u in units {
        let c = u32::from(*u);
        *u = (if upper { upper_unit(c) } else { lower_unit(c) }) as u16;
    }
}

/// The same over 32-bit units (POSIX's `wchar_t`).
pub fn case_units32(units: &mut [u32], upper: bool) {
    for u in units {
        *u = if upper { upper_unit(*u) } else { lower_unit(*u) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ascii_changes() {
        let mut s = "aZé☺".as_bytes().to_vec();
        case_bytes(&mut s, true);
        assert_eq!(s, "AZé☺".as_bytes());
        case_bytes(&mut s, false);
        assert_eq!(s, "azé☺".as_bytes());
        let mut w: Vec<u16> = "aÉé☺z".encode_utf16().collect();
        case_units16(&mut w, true);
        assert_eq!(String::from_utf16(&w).unwrap(), "AÉé☺Z");
        let mut w: Vec<u32> = "QÉ".chars().map(u32::from).collect();
        case_units32(&mut w, false);
        assert_eq!(w, vec![0x71, 0xc9]);
        for b in 0..=255u8 {
            if b >= 0x80 {
                assert_eq!((upper_byte(b), lower_byte(b)), (b, b));
            }
        }
    }

    #[test]
    fn compares() {
        assert_eq!(compare_no_case(b"abc", b"ABC"), 0);
        assert_eq!(compare_no_case(b"ab", b"ABC"), -1);
        assert_eq!(compare_no_case(b"abd", b"ABC"), 1);
        // a UTF-8 byte is a negative char: before ASCII
        assert_eq!(compare_no_case("é".as_bytes(), b"a"), -1);
        assert_eq!(compare_no_case(b"", b""), 0);
        assert_eq!(wide_compare_no_case(&[0x61, 0xe9], &[0x41, 0xc9]), 1);
        assert_eq!(wide_compare_no_case(&[0x61], &[0x41, 0x41]), -1);
        assert_eq!(wide_compare_no_case(&[0x7a], &[0x5a]), 0);
    }
}
