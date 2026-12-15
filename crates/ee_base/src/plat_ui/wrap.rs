//! Word wrapping for multiline UI labels. Unlike an editable description, a label measures
//! whole words, drops line endings and stops when no character fits.

use crate::plat_core::utf8;
use crate::plat_ui::rect::{um_floor, um_floor_unsigned};

/// A word includes its trailing separator. The original ReadWord counts the 257th
/// character of a long word but never includes it in the measured text.
fn read_word(text: &[u8]) -> (usize, &[u8]) {
    let mut count = 0;
    let mut end = 0;
    for (at, cp, len) in utf8::chars(text) {
        if cp == 0 {
            break;
        }
        count += 1;
        if count > 256 {
            break;
        }
        end = at + len;
        if utf8::is_space(cp) {
            break;
        }
    }
    (count, &text[..end])
}

/// Count characters that fit by whole words. Only an oversized first word is
/// shortened, and its shortened form must be strictly narrower than the row.
fn read_line(measure: &mut impl FnMut(&[u8]) -> f32, mut text: &[u8], width: f32) -> usize {
    let mut total = 0u32;
    let mut length = 0;
    while !text.is_empty() {
        let (count, word) = read_word(text);
        if count == 0 {
            break;
        }
        total = total.wrapping_add(um_floor(measure(word)) as u32);
        if total as f32 > width {
            if length == 0 {
                for n in (0..count).rev() {
                    let cut = utf8::bytes_of_chars(word, n);
                    if (um_floor(measure(&word[..cut])) as u32) < um_floor_unsigned(width) {
                        return n;
                    }
                }
            }
            break;
        }
        length += count;
        let end = utf8::bytes_of_chars(text, count);
        if text[end - 1] == b'\n' {
            break;
        }
        text = &text[end..];
    }
    length
}

/// Visit the original UTF-8 byte slices, excluding line ends. An embedded NUL ends the source.
pub fn split_lines(measure: &mut impl FnMut(&[u8]) -> f32, text: &[u8], width: f32, line: &mut impl FnMut(&[u8])) {
    let mut text = text.split(|&b| b == 0).next().unwrap_or_default();
    while !text.is_empty() {
        let length = read_line(measure, text, width);
        if length == 0 {
            break;
        }
        let (row, rest) = text.split_at(utf8::bytes_of_chars(text, length));
        line(row.strip_suffix(b"\n").unwrap_or(row));
        text = rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("golden_label.txt");

    /// The golden driver's fake font: a fixed width per byte.
    fn fake_width(b: u8) -> f32 {
        3.0 + ((b as u32 * 7) % 9) as f32 + 0.25 * (b % 4) as f32
    }

    /// The fake `GEText::ComputeTextExtent` and the driver's FNV-1a over every measured text with its NUL.
    struct Meter {
        count: u32,
        hash: u32,
    }

    impl Meter {
        fn new() -> Self {
            Meter { count: 0, hash: 2166136261 }
        }
        fn measure(&mut self, text: &[u8]) -> f32 {
            let mut w = 0.0f32;
            for &b in text {
                w += fake_width(b);
            }
            for &b in text.iter().chain([0u8].iter()) {
                self.hash = (self.hash ^ b as u32).wrapping_mul(16777619);
            }
            self.count += 1;
            w
        }
        fn take(&mut self) -> String {
            let s = format!("  measures {} {:08x}", self.count, self.hash);
            *self = Meter::new();
            s
        }
    }

    fn hex(b: &[u8]) -> String {
        if b.is_empty() {
            return "-".into();
        }
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    fn unhex(s: &str) -> Vec<u8> {
        if s == "-" {
            return Vec::new();
        }
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn f(s: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(s, 16).unwrap())
    }

    fn lines_of(m: &mut Meter, text: &[u8], width: f32, into: &mut Vec<Vec<u8>>) {
        split_lines(&mut |w: &[u8]| m.measure(w), text, width, &mut |l: &[u8]| into.push(l.to_vec()));
    }

    fn listing(lines: &[Vec<u8>]) -> String {
        let mut s = format!("  = {}", lines.len());
        for l in lines {
            s.push(' ');
            s.push_str(&hex(l));
        }
        s
    }

    #[test]
    fn replays_the_cpp_wrapping_line_for_line() {
        let golden: Vec<&str> = GOLDEN.lines().collect();
        let mut out: Vec<String> = Vec::new();
        let mut text: Vec<u8> = Vec::new();
        let mut m = Meter::new();
        let mut i = 0;
        while i < golden.len() {
            let line = golden[i];
            let t: Vec<&str> = line.split(' ').collect();
            match t[0] {
                "label" => out.push(line.to_string()),
                "" if i == 0 => out.push(m.take()), // the constructor's SetText("")
                "text" => {
                    out.push(line.to_string());
                    text = unhex(t[1]);
                    // its words, as the driver walked them
                    let all = &text;
                    let mut at = 0;
                    while at < all.len() {
                        let (count, word) = read_word(&all[at..]);
                        out.push(format!("word {} -> {count} {}", hex(&all[at..]), hex(word)));
                        at += utf8::bytes_of_chars(&all[at..], count);
                    }
                }
                "line" => {
                    out.push(line.to_string());
                    let n = read_line(&mut |w: &[u8]| m.measure(w), &text, f(t[1]));
                    out.push(m.take());
                    out.push(format!("  = {n}"));
                }
                "set" => {
                    out.push(line.to_string());
                    let mut lines = Vec::new();
                    lines_of(&mut m, &text, f(t[1]), &mut lines);
                    out.push(m.take());
                    out.push(listing(&lines));
                }
                "append" => {
                    // the driver's last two steps: SetText("first part of it", true), then append
                    let mut lines = Vec::new();
                    lines_of(&mut m, b"first part of it", 60.0, &mut lines);
                    out.push(m.take());
                    out.push(line.to_string());
                    lines_of(&mut m, b"and the second part", 60.0, &mut lines);
                    out.push(m.take());
                    out.push(listing(&lines));
                }
                _ => {}
            }
            i += 1;
        }
        assert_eq!(out.len(), golden.len(), "line count");
        for (k, (a, b)) in out.iter().zip(golden.iter()).enumerate() {
            assert_eq!(a, b, "line {}", k + 1);
        }
    }

    #[test]
    fn a_long_word_counts_257_and_the_next_word_starts_one_later() {
        let text = [b'w'; 300];
        let (count, word) = read_word(&text);
        assert_eq!((count, word.len()), (257, 256));
        let (count, word) = read_word(&text[256..]);
        assert_eq!((count, word.len()), (44, 44));
        // with nothing after the 256th character the count is exact
        let exact = [b'v'; 256];
        assert_eq!(read_word(&exact).0, 256);
    }

    #[test]
    fn a_word_ends_with_its_separator() {
        let t = b"ab\tcd ef\ngh";
        assert_eq!(read_word(t), (3, &b"ab\t"[..]));
        assert_eq!(read_word(&t[3..]), (3, &b"cd "[..]));
        assert_eq!(read_word(&t[6..]), (3, &b"ef\n"[..]));
        assert_eq!(read_word(&t[9..]), (2, &b"gh"[..]));
        assert_eq!(read_word(b""), (0, &b""[..]));
        // A stray byte from a legacy encoding is one character, never a space.
        assert_eq!(read_word(b"a\xa0b c\0").1, b"a\xa0b ");
    }

    #[test]
    fn a_long_word_at_the_measurement_limit_never_splits_a_code_point() {
        let text = "🍵".repeat(258);
        let (count, word) = read_word(text.as_bytes());
        assert_eq!((count, word.len()), (257, 256 * 4));
        let mut lines = Vec::new();
        split_lines(&mut |s| utf8::char_len(s) as f32, text.as_bytes(), 256.0, &mut |s| lines.push(s.to_vec()));
        assert_eq!(lines, [text.as_bytes()[..257 * 4].to_vec(), "🍵".as_bytes().to_vec()]);
    }

    #[test]
    fn lines_break_at_newlines_and_drop_them() {
        let mut got = Vec::new();
        let t = b"one\n\ntwo three\0ignored";
        split_lines(&mut |w: &[u8]| w.len() as f32, t, 100.0, &mut |l: &[u8]| got.push(l.to_vec()));
        assert_eq!(got, [b"one".to_vec(), b"".to_vec(), b"two three".to_vec()]);
    }

    #[test]
    fn an_over_wide_first_word_is_cut_by_width() {
        let t = b"abcdefgh ij";
        // one unit per byte, 5 wide: "abcd" (4 < 5) fits
        assert_eq!(read_line(&mut |w: &[u8]| w.len() as f32, t, 5.0), 4);
        let mut got = Vec::new();
        split_lines(&mut |w: &[u8]| w.len() as f32, t, 5.0, &mut |l: &[u8]| got.push(l.to_vec()));
        assert_eq!(got, [b"abcd".to_vec(), b"efgh ".to_vec(), b"ij".to_vec()]); // "efgh " is 5 wide: not over 5
                                                                                // Nothing fits a zero width.
        got.clear();
        split_lines(&mut |w: &[u8]| w.len() as f32, t, 0.0, &mut |l: &[u8]| got.push(l.to_vec()));
        assert!(got.is_empty());
    }

    #[test]
    fn utf8_words_wrap_by_code_point() {
        // one unit a character: the widths count code points, so a line holds as many accented letters as ASCII ones
        let chars = |w: &[u8]| utf8::char_len(w) as f32;
        let t = "ab é€ 😀x\u{a0}y z".as_bytes();
        let (count, word) = read_word(t);
        assert_eq!((count, word), (3, &b"ab "[..]));
        let (count, word) = read_word(&t[3..]);
        assert_eq!((count, word), (3, "é€ ".as_bytes()), "three characters, six bytes");
        // the lines are those of the same text in ASCII (one letter for each character, the spaces kept) on a
        // single-byte page: the wrap counts code points
        let ascii: Vec<u8> = "ab é€ 😀x\u{a0}y z".chars().map(|c| if c == ' ' { b' ' } else { b'q' }).collect();
        for width in [3.0, 5.0, 6.0, 9.0] {
            let (mut got, mut want) = (Vec::new(), Vec::new());
            split_lines(&mut |w: &[u8]| chars(w), t, width, &mut |l: &[u8]| got.push(l.to_vec()));
            split_lines(&mut |w: &[u8]| w.len() as f32, &ascii, width, &mut |l: &[u8]| want.push(l.len()));
            let got_chars: Vec<usize> = got.iter().map(|l| std::str::from_utf8(l).unwrap().chars().count()).collect();
            assert_eq!(got_chars, want, "width {width}: {got:?}");
        }
        // an over-wide word is cut between characters, never inside one
        let mut got = Vec::new();
        let t = "éééééé".as_bytes();
        split_lines(&mut |w: &[u8]| chars(w), t, 4.0, &mut |l: &[u8]| got.push(l.to_vec()));
        assert!(got.iter().all(|l| std::str::from_utf8(l).is_ok()), "{got:?}");
        assert_eq!(got.concat(), "éééééé".as_bytes());
    }
}
