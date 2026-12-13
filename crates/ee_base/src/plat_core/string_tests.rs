use super::*;
use std::collections::HashMap;
use std::ffi::CStr;
use std::ptr::null;

fn PlatIToA(value: c_int, buffer: &mut [u8; 40], radix: c_int) -> &[u8] {
    if !(2..=36).contains(&radix) {
        buffer[0] = 0;
        return &buffer[..0];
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
    let start = usize::from(negative);
    if negative {
        buffer[0] = b'-';
    }
    digits[..n].reverse();
    buffer[start..start + n].copy_from_slice(&digits[..n]);
    buffer[start + n] = 0;
    &buffer[..start + n]
}

fn PlatMbsUpr(s: &mut [u8]) {
    let n = text(s).len();
    utf8::map_in_place(&mut s[..n], utf8::upper);
}

fn c(text: &[u8]) -> Vec<u8> {
    crate::plat_core::c_text::terminated(text)
}

#[test]
fn c_api_contract() {
    // the checks of tests/platform/plat_test.cpp "strings"
    unsafe {
        assert_eq!(PlatStrICmp(c"Hello".to_bytes(), c"hELLO".to_bytes()), 0);
        assert!(PlatStrICmp(c"abc".to_bytes(), c"ABD".to_bytes()) < 0);
        assert!(PlatStrICmp(c"b".to_bytes(), c"A".to_bytes()) > 0);
        assert!(PlatStrICmp(c"_".to_bytes(), c"a".to_bytes()) < 0);
        assert_eq!(PlatStrICmp(c"École".to_bytes(), c"école".to_bytes()), 0);
        let mut buffer = [0; 40];
        assert_eq!(PlatIToA(-123, &mut buffer, 10), b"-123");
        assert_eq!(PlatIToA(255, &mut buffer, 16), b"ff");
        assert_eq!(PlatIToA(-1, &mut buffer, 16), b"ffffffff");
        assert_eq!(PlatIToA(5, &mut buffer, 2), b"101");
        assert_eq!(PlatIToA(5, &mut buffer, 1), b"");

        let t = c"Empire Earth".to_bytes_with_nul();
        let s = t.as_ptr();
        assert_eq!(PlatMbsLen(t), 12);
        assert_eq!(PlatMbsInc(t), 1);
        assert_eq!(PlatMbsNInc(s, 7), s.add(7).cast_mut());
        assert_eq!(PlatMbsNInc(s, 99), s.add(12).cast_mut());
        assert!(PlatMbsNInc(null(), 3).is_null());
        let u = c"EMPIRE EARTH".to_bytes();
        assert!(PlatMbsCmp(t, u) > 0);
        assert_eq!(PlatMbsICmp(t, u), 0);

        let mut text_buf = *b"Empire Earth: AoC\0";
        PlatMbsUpr(&mut text_buf);
        assert_eq!(&text_buf, b"EMPIRE EARTH: AOC\0");
        PlatMbsLwr(&mut text_buf);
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
        assert_eq!(PlatMbsLen(&t), 4);
        assert_eq!(PlatMbsInc(&t[1..]), 2);
        assert_eq!(PlatMbsInc(&t[10..]), 1, "at the terminator: one on, as _mbsinc");
        assert_eq!(PlatMbsNInc(s, 3), s.add(6).cast_mut());
        let u = c("AÉ€😀".as_bytes());
        assert_eq!(PlatMbsICmp(&t, &u), 0);

        let mut case = c("Café École ß".as_bytes());
        PlatMbsUpr(&mut case);
        assert_eq!(&case[..case.len() - 1], "CAFÉ ÉCOLE ß".as_bytes());
        PlatMbsLwr(&mut case);
        assert_eq!(&case[..case.len() - 1], "café école ß".as_bytes());
        // stray bytes: one character each, never stepped past the terminator
        let junk = c(&[0xC3, b'x', 0xE2, 0x82]);
        let j = junk.as_ptr();
        assert_eq!(PlatMbsLen(&junk), 4);
        assert_eq!(PlatMbsInc(&junk), 1);
        assert_eq!(PlatMbsNInc(j, 9), j.add(4).cast_mut());
        assert_ne!(PlatMbsICmp(&junk, &[0xC4, b'x', 0xE2, 0x82]), 0);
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
    }
    let mut w = [0 as WChar; 8];
    assert_eq!(PlatUtf8ToWide(c"aé€".to_bytes_with_nul(), PLAT_TEXT_TERMINATED, Some(&mut w)), 3);
    assert_eq!([w[0] as u32, w[1] as u32, w[2] as u32, w[3] as u32], [0x61, 0xE9, 0x20AC, 0]);
    assert_eq!(PlatUtf8ToWide(c"abcd".to_bytes_with_nul(), PLAT_TEXT_TERMINATED, None), 4);
    assert_eq!(PlatUtf8ToWide(c"abcdef".to_bytes_with_nul(), 6, Some(&mut w[..3])), 3, "no room for a terminator");
    assert_eq!(w[2] as u32, b'c' as u32);
    assert_eq!(PlatUtf8ToWide(&[], PLAT_TEXT_TERMINATED, Some(&mut w)), 0);
    assert_eq!(w[0], 0);
    let mut back = [0u8; 16];
    let wide: [WChar; 4] = [0x41, 0x20AC, 0xE9, 0];
    assert_eq!(PlatWideToUtf8(&wide, PLAT_TEXT_TERMINATED, Some(&mut back)), 6);
    assert_eq!(CStr::from_bytes_until_nul(&back).unwrap().to_bytes(), "A€é".as_bytes());
    assert_eq!(PlatWideToUtf8(&wide, 3, None), 6);
    assert_eq!(PlatWideToUtf8(&[], PLAT_TEXT_TERMINATED, Some(&mut back)), 0);
    // a counted text converts its embedded zeros
    let zeros: [WChar; 3] = [0x41, 0, 0x42];
    assert_eq!(PlatWideToUtf8(&zeros, 3, Some(&mut back)), 3);
    assert_eq!(&back[..3], b"A\0B");
    #[cfg(windows)]
    {
        let pair: [WChar; 3] = [0xD83D, 0xDE00, 0];
        assert_eq!(PlatWideToUtf8(&pair, PLAT_TEXT_TERMINATED, Some(&mut back)), 4);
        let lone: [WChar; 2] = [0xDC00, 0];
        assert_eq!(PlatWideToUtf8(&lone, PLAT_TEXT_TERMINATED, Some(&mut back)), 3);
    }
    assert_eq!(PlatCp1252ToUtf8(c"caf\xe9 \x80".to_bytes_with_nul(), PLAT_TEXT_TERMINATED, Some(&mut back)), 9);
    assert_eq!(CStr::from_bytes_until_nul(&back).unwrap().to_bytes(), "café €".as_bytes());
    assert_eq!(PlatCp1252ToUtf8(c"caf\xe9".to_bytes_with_nul(), 4, None), 5);
}

#[test]
fn bounded_strings_respect_terminators_and_output_limits() {
    let mut input = *b"A\0B";
    PlatMbsLwr(&mut input);
    assert_eq!(input, *b"a\0B");
    assert_eq!(PlatMbsLen(&input), 1);
    assert_eq!(PlatMbsInc(&[]), 0);
    assert_eq!(PlatMbsCmp(&input, b"a"), 0);
    assert_eq!(PlatUtf8ToWide(&input, PLAT_TEXT_TERMINATED, None), 1);
    assert_eq!(PlatUtf8ToWide(&input, 9, None), 3);
    assert_eq!(PlatWideToUtf8(&[65, 66], PLAT_TEXT_TERMINATED, None), 2);
    let mut output = [0xcc; 4];
    assert_eq!(PlatCp1252ToUtf8(&[0x80], 1, Some(&mut output[..2])), 2);
    assert_eq!(output, [0xe2, 0x82, 0xcc, 0xcc]);
    assert_eq!(PlatCp1252ToUtf8(&[0x80], 1, Some(&mut [])), 0);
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
        n +=
            check_section(&t, "strnicmp", 2, |i, r| utf8::compare_folded_bytes(&i[0], &i[1], digits(r, 2)).to_string());
        n += check_section(&t, "mbsnbcnt", 1, |i, r| utf8::bytes_of_chars(&i[0], digits(r, 1)).to_string());
        n += check_section(&t, "mbsnccnt", 1, |i, r| utf8::chars_in_bytes(&i[0], digits(r, 1)).to_string());
        n += check_section(&t, "mbsnbcmp", 2, |i, r| {
            let count = digits(r, 2);
            sign(utf8::compare(&i[0][..count.min(i[0].len())], &i[1][..count.min(i[1].len())])).to_string()
        });
        n += check_section(&t, "mbsncmp", 2, |i, r| sign(utf8::compare_chars(&i[0], &i[1], digits(r, 2))).to_string());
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
        n += check_section(&t, "stricmp", 2, |i, _| PlatStrICmp(&i[0], &i[1]).to_string());
        n += check_section(&t, "itoa", 0, |_, r| {
            let mut buffer = [0; 40];
            let out = PlatIToA(r[0].parse().unwrap(), &mut buffer, r[1].parse().unwrap());
            String::from_utf8(out.to_vec()).unwrap()
        });
        n += check_section(&t, "mbslen", 1, |i, _| PlatMbsLen(&i[0]).to_string());
        n += check_section(&t, "mbscmp", 2, |i, _| PlatMbsCmp(&i[0], &i[1]).to_string());
        n += check_section(&t, "mbsicmp", 2, |i, _| PlatMbsICmp(&i[0], &i[1]).to_string());
        n += check_section(&t, "mbsninc", 1, |i, r| {
            let s = c(&i[0]);
            // SAFETY: s is terminated and live throughout the call.
            offset_of(&s, unsafe { PlatMbsNInc(s.as_ptr(), digits(r, 1)) })
        });
        n += check_section(&t, "mbscase", 1, |i, r| {
            let mut s = c(&i[0]);
            match r[1].as_str() {
                "lwr" => PlatMbsLwr(&mut s),
                _ => PlatMbsUpr(&mut s),
            };
            hex(&s[..s.len() - 1])
        });
        n += check_section(&t, "mbsinc", 1, |i, _| {
            let s = c(&i[0]);
            PlatMbsInc(&s).to_string()
        });
        assert!(n >= 1100, "the ASCII golden rows: {n}");
    }
}
