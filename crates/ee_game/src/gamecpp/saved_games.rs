//! "update_saved_games" (EECommandLine.cpp's EEUpdateSavedGames and EEConvertGameFile, game core round 10): every
//! saved game and scenario loaded and saved again as "UPDATED <name>", a log written beside the exe, each original
//! deleted once its conversion succeeded. The C++ calls are EECommandLine.cpp's EECommandLineOp cases.

use std::ffi::{c_void, CStr, CString};

use ee_base::fs::spec::{EeFsSpec, EeFsString};
use ee_base::fs::CppFile;
use ee_base::time::{ee_time_get, EeTimeOfDay};
use ee_base::ustring::ee_ustring_startup_path;

use super::P;

/// The log's first line (the C++'s `%02ld/%02ld/%02ld, %02ld:%02ld.%02ld`, the month counted from 1).
pub fn saved_games_log_start(t: &EeTimeOfDay) -> String {
    format!(
        "Saved game conversion started on {:02}/{:02}/{:02}, {:02}:{:02}.{:02}\n",
        t.mMonth + 1,
        t.mDay,
        t.mYear,
        t.mHour,
        t.mMinute,
        t.mSecond
    )
}

/// A file the pass converts: not one it made (`Find("UPDATED ", 0) != 0`).
pub fn saved_games_wanted(name: &[u8]) -> bool {
    !name.starts_with(b"UPDATED ")
}

/// The one-line verdict after "Beginning conversion of file ...".
pub fn saved_games_verdict(status: i64) -> &'static str {
    if status == 0 {
        "success!\n"
    } else {
        "failed!\n"
    }
}

/// A line of the conversion log, flushed at once (`fputs` then `fflush`): a conversion that crashes the game keeps the
/// lines naming the file it was on.
fn puts(log: P, text: &[u8]) {
    let fp = super::records::at_head_mut::<EeFsSpec>(log, 0).stream as P;
    if fp != 0 {
        let bytes: Vec<u8> = text.iter().copied().filter(|&b| b != 0).collect();
        super::fwrite_bytes(fp, &bytes);
        super::fflush_stream(fp);
    }
}

/// A spec at the start-up volume and `directory` under the start-up directory.
fn at(spec: P, directory: &CStr) {
    super::set_volume_startup(spec);
    super::spec_set_startup_dir(spec, directory.to_bytes());
}

/// EEConvertGameFile: loads one saved game or scenario from a directory and saves it again under a new name; the
/// first error.
fn convert(directory: &CStr, file: &CStr, new_file: &CStr) -> i64 {
    // EELoadSavedGameFile(file, true, false, directory, 0)
    let result = super::wstr::with_ustrings(file.as_ptr(), directory.as_ptr(), |file, directory| {
        super::persist_save::ee_gamecpp_ps_load_from_directory(file, true, false, directory, false)
    }) as i64;
    if result != 0 {
        return result;
    }
    super::camera_io::set_changed();
    super::camera_io::update(1.0);
    // SaveGame(new_file, TMGetTime(), false, directory)
    super::wstr::with_ustrings(new_file.as_ptr(), directory.as_ptr(), |file, directory| {
        super::persist_save::ee_gamecpp_ps_save_game(file, ee_time_get() as u32, false, directory)
    }) as i64
}

/// One folder's pass: the files matching `pattern` not made by an earlier pass, each converted and its original
/// deleted when that succeeded.
fn folder(log: P, search: P, file: P, directory: &CStr, pattern: &CStr) {
    let mut names: Vec<CString> = Vec::new();
    at(search, directory);
    let first_ok = CppFile(search as *mut c_void).as_file_mut().first_file(
        pattern,
        super::records::at_head_mut::<EeFsSpec>(file, 0),
        super::records::at_head_mut::<EeFsString>(ee_ustring_startup_path(false) as P, 0),
        super::records::at_head_mut::<EeFsString>(ee_ustring_startup_path(true) as P, 0),
    );
    if first_ok == 0 {
        loop {
            let name_bytes = super::cstr_bytes(super::records::at_head_mut::<EeFsSpec>(file, 0).file.string());
            if saved_games_wanted(name_bytes) {
                names.push(CString::new(name_bytes).unwrap_or_default());
            }
            if ee_base::fs::CppFile(search as *mut std::ffi::c_void)
                .as_file_mut()
                .next_file(super::records::at_head_mut::<EeFsSpec>(file, 0))
                != 0
            {
                break;
            }
        }
    }
    for name in &names {
        let mut line = b"Beginning conversion of file ".to_vec();
        line.extend_from_slice(name.to_bytes());
        line.extend_from_slice(b"... ");
        puts(log, &line);
        let mut updated = b"UPDATED ".to_vec();
        updated.extend_from_slice(name.to_bytes());
        let updated = CString::new(updated).unwrap_or_default();
        let status = convert(directory, name, &updated);
        puts(log, saved_games_verdict(status).as_bytes());
        if status != 0 {
            continue; // keep the original when its conversion failed
        }
        at(file, directory);
        super::spec_set_file(file, name.as_ptr());
        super::spec_delete(file);
    }
}

/// EEUpdateSavedGames: under the world's write lock, with the plane models made and a local server started.
pub fn ee_gamecpp_update_saved_games() {
    super::world_write_lock(true);
    super::startup::create_plane_models();
    super::comm_delete(false);
    super::entry_new_server();
    ee_net::net::ffi_server::ee_net_sv_start_threads(super::net::global().server);
    let time = super::time_of_day();
    let log = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    let search = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    let file = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    at(log.0, c"");
    super::spec_set_file(log.0, c"saved game conversion.log".as_ptr());
    super::spec_delete(log.0);
    super::spec_create(log.0);
    if CppFile(log.0 as *mut c_void).as_file_mut().fopen(c"w") == 0 {
        puts(log.0, saved_games_log_start(&time).as_bytes());
        folder(log.0, search.0, file.0, c"Data\\Saved Games\\", c"*.ees");
        folder(log.0, search.0, file.0, c"Data\\Scenarios\\", c"*.scn");
        puts(log.0, b"Conversion completed!\n");
        crate::gamecpp::gameops_direct::file_close(log.0, &[], &[]);
    }
    super::world_write_lock(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_line_counts_months_from_one_and_pads_to_two() {
        let t = EeTimeOfDay { mMonth: 0, mDay: 5, mYear: 2026, mHour: 9, mMinute: 3, mSecond: 7 };
        assert_eq!(saved_games_log_start(&t), "Saved game conversion started on 01/05/2026, 09:03.07\n");
    }

    #[test]
    fn only_files_not_yet_updated_are_converted() {
        assert!(saved_games_wanted(b"my game.ees"));
        assert!(saved_games_wanted(b"x UPDATED y.ees"));
        assert!(!saved_games_wanted(b"UPDATED my game.ees"));
        assert_eq!(saved_games_verdict(0), "success!\n");
        assert_eq!(saved_games_verdict(-3), "failed!\n");
    }

    #[test]
    fn a_log_line_is_on_disk_before_the_log_closes() {
        // wave 8 (5bed16fcf) replaced fputs + fflush with an unflushed fwrite: the lines stayed in the stream's buffer
        let dir = std::env::temp_dir().join(format!("ee_saved_games_log_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut spec = ee_base::fs::spec::TempSpec::new();
        let mut directory = dir.to_string_lossy().into_owned().into_bytes();
        directory.push(std::path::MAIN_SEPARATOR as u8);
        spec.0.directory.assign_bytes(&directory);
        spec.0.file.assign_bytes(b"conversion.log");
        assert_eq!(spec.0.fopen(c"wb"), 0);
        puts(core::ptr::from_mut(&mut spec.0) as P, b"Beginning conversion of file a\0b.ees\n");
        let on_disk = std::fs::read(dir.join("conversion.log")).unwrap();
        spec.0.close();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(on_disk, b"Beginning conversion of file ab.ees\n");
    }
}
