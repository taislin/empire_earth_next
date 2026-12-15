//! "update_saved_games" (EECommandLine.cpp's EEUpdateSavedGames and EEConvertGameFile, game core round 10): every
//! saved game and scenario loaded and saved again as "UPDATED <name>", a log written beside the exe, each original
//! deleted once its conversion succeeded. The C++ calls are EECommandLine.cpp's EECommandLineOp cases.

use std::ffi::CStr;

use ee_base::fs::spec::{EeFsSpec, TempSpec};
use ee_base::time::{ee_time_get, EeTimeOfDay};
use ee_base::ustring::startup_path;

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
fn puts(log: &EeFsSpec, text: &[u8]) {
    let fp = log.stream as P;
    if fp != 0 {
        let bytes: Vec<u8> = text.iter().copied().filter(|&b| b != 0).collect();
        super::fwrite_bytes(fp, &bytes);
        super::fflush_stream(fp);
    }
}

/// EEConvertGameFile: loads one saved game or scenario from a directory and saves it again under a new name; the
/// first error.
fn convert(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    directory: &[u8],
    file: &[u8],
    new_file: &[u8],
) -> i64 {
    // EELoadSavedGameFile(file, true, false, directory, 0)
    let result = super::persist_save::ee_gamecpp_ps_load_from_directory(file, true, false, directory, false) as i64;
    if result != 0 {
        return result;
    }
    super::camera_io::CameraIoHost::new(owner, &session.camera).set_changed();
    super::camera_host::update(owner, session, 1.);
    // SaveGame(new_file, TMGetTime(), false, directory)
    super::persist_save::ee_gamecpp_ps_save_game(owner, new_file, ee_time_get() as u32, false, directory) as i64
}

/// Finish enumeration before a conversion creates or deletes files in this folder.
fn matching_names(search: &mut EeFsSpec, pattern: &CStr) -> Vec<Vec<u8>> {
    let mut file = TempSpec::startup();
    let mut names = Vec::new();
    let mut status = search.first_file(pattern, &mut file.0, startup_path(false), startup_path(true));
    while status == 0 {
        let name = file.0.file.bytes();
        if saved_games_wanted(name) {
            names.push(name.to_vec());
        }
        status = search.next_file(&mut file.0);
    }
    names
}

/// One folder's pass: the files matching `pattern` not made by an earlier pass, each converted and its original
/// deleted when that succeeded.
fn folder(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    log: &EeFsSpec,
    directory: &[u8],
    pattern: &CStr,
) {
    let mut search = TempSpec::startup();
    search.0.directory.append_bytes(directory);
    for name in matching_names(&mut search.0, pattern) {
        let mut line = b"Beginning conversion of file ".to_vec();
        line.extend_from_slice(&name);
        line.extend_from_slice(b"... ");
        puts(log, &line);
        let mut updated = b"UPDATED ".to_vec();
        updated.extend_from_slice(&name);
        let status = convert(owner, session, directory, &name, &updated);
        puts(log, saved_games_verdict(status).as_bytes());
        if status == 0 {
            let mut original = TempSpec::startup();
            original.0.directory.append_bytes(directory);
            original.0.file.assign_bytes(&name);
            original.0.basic_delete();
        }
    }
}

/// EEUpdateSavedGames: under the world's write lock, with the plane models made and a local server started.
pub fn ee_gamecpp_update_saved_games(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    super::world_write_lock(true);
    super::startup::create_plane_models();
    super::comm_delete(false);
    super::entry_new_server();
    ee_net::net::ffi_server::ee_net_sv_start_threads(super::net::global().server);
    let time = super::time_of_day();
    let mut log = TempSpec::startup();
    log.0.file.assign_bytes(b"saved game conversion.log");
    log.0.basic_delete();
    log.0.create();
    if log.0.fopen(c"w") == 0 {
        puts(&log.0, saved_games_log_start(&time).as_bytes());
        folder(owner, session, &log.0, b"Data\\Saved Games\\", c"*.ees");
        folder(owner, session, &log.0, b"Data\\Scenarios\\", c"*.scn");
        puts(&log.0, b"Conversion completed!\n");
        log.0.close();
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
    fn enumeration_keeps_separate_names_and_skips_previous_conversions() {
        let dir = std::env::temp_dir().join(format!("ee_saved_games_scan_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["one.ees", "two.ees", "UPDATED one.ees", "other.scn"] {
            std::fs::write(dir.join(file), b"").unwrap();
        }
        let mut spec = TempSpec::new();
        let mut directory = dir.to_string_lossy().into_owned().into_bytes();
        directory.push(std::path::MAIN_SEPARATOR as u8);
        spec.0.directory.assign_bytes(&directory);
        let mut names = matching_names(&mut spec.0, c"*.ees");
        std::fs::remove_dir_all(dir).unwrap();
        names.sort();
        assert_eq!(names, [b"one.ees".to_vec(), b"two.ees".to_vec()]);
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
        puts(&spec.0, b"Beginning conversion of file a\0b.ees\n");
        let on_disk = std::fs::read(dir.join("conversion.log")).unwrap();
        spec.0.close();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(on_disk, b"Beginning conversion of file ab.ees\n");
    }
}
