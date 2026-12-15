//! Save-game filenames and local timestamps in the original header format.

use ee_base::plat_core::time::{local_time, PlatDateTime};
use ee_base::ustring::EeUString;

/// Quick saves keep their original scenario extension for the companion text lookup.
pub(crate) fn quick_save_name(extension: &[u8]) -> Vec<u8> {
    [b"EEQuickSave".as_slice(), extension].concat()
}

/// The name (`length` its UString length, `text` its bytes up to the terminator) with its last three characters
/// replaced by "txt" (UString::Copy's count of `length - 3`, clamped to the text), or kept.
pub fn save_text_name(text: &[u8], length: u32, keep: bool) -> Vec<u8> {
    if keep {
        return text.to_vec();
    }
    let count = length.wrapping_sub(3) as u64;
    let n = (count.min(text.len() as u64)) as usize;
    let mut out = text[..n].to_vec();
    out.extend_from_slice(b"txt");
    out
}

/// Match the English asctime format, including a space-padded day and final newline.
/// The platform clock returns a value, so concurrent saves never share a calendar buffer.
fn format_date(t: PlatDateTime) -> Vec<u8> {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let failed = || b"Date/time failed.".to_vec();
    let Some(day) = DAYS.get(usize::from(t.day_of_week)) else { return failed() };
    let Some(month) = MONTHS.get(usize::from(t.month).wrapping_sub(1)) else { return failed() };
    if !(1..=31).contains(&t.day) || t.hour > 23 || t.minute > 59 || t.second > 60 {
        return failed();
    }
    format!("{day} {month} {:2} {:02}:{:02}:{:02} {:04}\n", t.day, t.hour, t.minute, t.second, t.year).into_bytes()
}

pub fn date_text() -> Vec<u8> {
    format_date(local_time())
}

/// Whether a file name, lowered, ends in the scenario extension (as the original: the name copied and lowered, its
/// last extension-length bytes taken and lowered, then compared with the extension as it is).
pub fn ends_in_extension(file: &EeUString, extension: &EeUString) -> bool {
    let mut lowered = file.clone_record();
    lowered.change_case(false);
    let n = extension.length;
    let start = lowered.length.wrapping_sub(n);
    let bytes = lowered.text_bytes();
    let tail = bytes.get(start as usize..).map_or(&[][..], |s| &s[..s.len().min(n as usize)]);
    let mut ending = EeUString::from_bytes(tail);
    ending.change_case(false);
    let same = ee_base::ustring::compare(ending.as_bytes(), extension.as_bytes()) == 0;
    ending.free_buffer();
    lowered.free_buffer();
    same
}

/// Check the configured extension against the live file's name.
pub fn is_scenario_file(file_bytes: &[u8]) -> bool {
    let mut f = EeUString::from_bytes(file_bytes);
    let ext_bytes = super::wstr::narrow::bytes(std::ptr::addr_of!(super::global_objects::gScenarioExtension) as usize);
    let mut e = EeUString::from_bytes(&ext_bytes);
    let same = ends_in_extension(&f, &e);
    f.free_buffer();
    e.free_buffer();
    same
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_save_retains_the_scenario_extension_verbatim() {
        assert_eq!(quick_save_name(b".scn"), b"EEQuickSave.scn");
        assert_eq!(quick_save_name(b""), b"EEQuickSave");
    }

    #[test]
    fn the_extension_becomes_txt() {
        assert_eq!(save_text_name(b"game.sav", 8, false), b"game.txt");
        assert_eq!(save_text_name(b"EEQuickSave.sav", 15, true), b"EEQuickSave.sav");
        // a name under three characters: the copy's count wraps and is clamped to the text
        assert_eq!(save_text_name(b"ab", 2, false), b"abtxt");
        assert_eq!(save_text_name(b"", 0, false), b"txt");
        assert_eq!(save_text_name(b"x.scn", 5, false), b"x.txt");
    }

    #[test]
    fn save_date_uses_english_names_space_padded_day_and_twenty_four_hour_time() {
        let t = PlatDateTime {
            year: 2026,
            month: 12,
            day: 6,
            day_of_week: 0,
            hour: 23,
            minute: 5,
            second: 9,
            milliseconds: 999,
        };
        assert_eq!(format_date(t), b"Sun Dec  6 23:05:09 2026\n");
        assert_eq!(format_date(PlatDateTime { day: 12, day_of_week: 6, ..t }), b"Sat Dec 12 23:05:09 2026\n");
        assert_eq!(format_date(PlatDateTime::default()), b"Date/time failed.");
    }

    #[test]
    fn the_date_is_asctime_s_form() {
        let d = date_text();
        // "Sun Nov 22 17:00:00 2026\n": 24 characters and the newline
        assert_eq!(d.len(), 25, "{:?}", String::from_utf8_lossy(&d));
        assert_eq!(d[24], b'\n');
        assert_eq!(d[3], b' ');
    }

    #[test]
    fn a_scenario_ends_in_the_extension_whatever_its_case() {
        let mut ext = EeUString::from_str_bytes(".scn");
        for (name, want) in [("Map.SCN", true), ("a.scn", true), ("a.sav", false), ("sc", false), ("", false)] {
            let mut f = EeUString::from_str_bytes(name);
            assert_eq!(ends_in_extension(&f, &ext), want, "{name}");
            f.free_buffer();
        }
        // the extension is compared as it is: an upper-case one never matches
        let mut upper = EeUString::from_str_bytes(".SCN");
        let mut f = EeUString::from_str_bytes("a.scn");
        assert!(!ends_in_extension(&f, &upper));
        f.free_buffer();
        upper.free_buffer();
        ext.free_buffer();
    }
}
