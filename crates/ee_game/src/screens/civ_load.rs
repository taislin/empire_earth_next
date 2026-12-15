//! `EECBCivilizationFiles.cpp`'s `EELoadCivilization` in Rust (UI lane round 12; player/tech round 13: no C++
//! function any more, the upgrades a Rust list): the file found on the data path (else the startup volume's spec,
//! through the unit's global spec as the original built it), read whole, parsed by `ee_sim::tech::civ_file`, its
//! name set and its upgrades appended, a parse error shown; then the capture's CVLD record.

use crate::screens::game_cpp::{Cpp, EeScreensShimOut, EeScreensShimPtrOut, EeScreensShimText, EeScreensShimULongOut};

/// `kCivKey`: a civilization file's extension.
const CIV_KEY: &[u8] = b".civ";

/// The upgrades of a shim text's bytes.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn upgrades_of(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

/// `EELoadCivilization(name, EEGetCivilizationDirectory(user), out name, out upgrades)` -> the read's result.
/// `name` is the file's name (cut at its first 0, as the callers' `UString(const char*)`), `out_name` the
/// `UWideString*` the file's name is assigned to, `upgrades` the list the file's upgrades are appended to.
pub(crate) fn load_civilization<C: Cpp + ?Sized>(
    c: &mut C,
    files: &ee_sim::tech::capture_rec::CivilizationFiles,
    name: &[u8],
    user: bool,
    out_name: usize,
    upgrades: &mut Vec<u32>,
) -> i32 {
    let n = &name[..name.iter().position(|b| *b == 0).unwrap_or(name.len())];
    let mut d = Vec::new();
    c.civl_directory(user, EeScreensShimOut::of(&mut d));
    let mut file_name = n.to_vec();
    file_name.extend_from_slice(CIV_KEY);
    let mut path = d.clone();
    path.extend_from_slice(&file_name);
    let mut file = 0usize;
    c.civl_global_close();
    if c.civl_find(EeScreensShimText::of(&path), EeScreensShimPtrOut::of(&mut file)) != 0 {
        file = c.civl_spec_new();
        c.civl_global_volume();
        c.civl_global_directory(EeScreensShimText::of(&d));
        c.civl_global_file(EeScreensShimText::of(&file_name));
        c.civl_spec_assign_global(file);
    }
    let mut result = c.civl_open(file);
    if result == 0 {
        let mut size: u32 = 0;
        let mut bytes = Vec::new();
        if c.civl_length(file, EeScreensShimULongOut::of(&mut size)) == 0 {
            c.civl_buffer_resize(size as u64);
            if size == 0 || c.civl_read(file, size as u64) == 0 {
                c.civl_buffer(EeScreensShimOut::of(&mut bytes));
            }
        }
        let read = ee_sim::tech::civ_file::read_file(files.tables(), &bytes, &file_name);
        result = read.result as i32;
        if let Some(text) = &read.name {
            c.civl_set_name(out_name, EeScreensShimText::of(text));
        }
        upgrades.extend_from_slice(&read.upgrades);
        if let Some(error) = read.error.as_ref().filter(|e| !e.is_empty()) {
            c.civl_message(EeScreensShimText::of(error));
        }
    }
    c.civl_close(file);
    c.civl_delete(file);
    c.civl_capture(EeScreensShimText::of(n), user, result, out_name, upgrades, files.recording());
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn a_file_not_on_the_data_path_is_the_startup_volumes() {
        let mut fake = Fake::default();
        fake.text("civl_directory", b"Civilizations\\");
        fake.answer("civl_find", &[2]).answer("civl_spec_new", &[40]).answer("civl_open", &[5]);
        let files = ee_sim::tech::capture_rec::CivilizationFiles::from_world(&ee_sim::World::new());
        let mut upgrades = vec![7];
        assert_eq!(load_civilization(&mut fake, &files, b"cbgate1\0x", false, 3, &mut upgrades), 5);
        let calls = fake.calls();
        assert!(
            calls.contains("civl_find(\"Civilizations\\\\cbgate1.civ\", out)\ncivl_spec_new()\ncivl_global_volume()")
        );
        assert!(
            calls.ends_with(
                "civl_open(40)\ncivl_close(40)\ncivl_delete(40)\n\
                 civl_capture(\"cbgate1\", false, 5, 3, [7], Recording { opened: false })"
            ),
            "{calls}"
        );
    }

    #[test]
    fn an_empty_file_reads_as_nothing() {
        let mut fake = Fake::default();
        fake.text("civl_directory", b"d/").out("civl_find", 30);
        let files = ee_sim::tech::capture_rec::CivilizationFiles::from_world(&ee_sim::World::new());
        let mut upgrades = Vec::new();
        let r = load_civilization(&mut fake, &files, b"x", true, 3, &mut upgrades);
        let calls = fake.calls();
        assert!(calls.contains("civl_length(30, out)\ncivl_buffer_resize(0)\ncivl_buffer(out)\n"), "{calls}");
        assert!(calls.starts_with("civl_directory(true, out)\n"), "{calls}");
        assert!(calls.ends_with(&format!("civl_capture(\"x\", true, {r}, 3, [], Recording {{ opened: false }})")));
    }
}
