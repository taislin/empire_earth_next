//! The db tables' text forms served to the loaders (game core lane, round 10; was EEDataTextFile.cpp): a table's
//! `.dat` name becomes its text form (`.csv` / `.yaml`) found on the data path, compiled by ee_data into the record
//! stream the loaders read and served as a C++ `FSMemoryFile`; the row ids the computer players' scripts name
//! (dbobjects, dbtechtree); the rules documents' load through the same compiler content; the content dump
//! (`EE_DUMP_CONTENT`). A table that cannot be served stops the game with its name (RUST_PLAN D9). The files are the
//! C++ `FSFileSpec`s / `FSMemoryFile`s, called through ee_base's fs functions (game core round 27: EEDataTextFile.cpp,
//! which held their cases, is gone).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::io::Write;

use ee_data::content::{text_extension, Content};
use ee_data::dump::dump_table;
use ee_data::spec::find_table;

use ee_base::fs::path_obj::new_memory_file;
use ee_base::fs::CppFile;

use super::P;

/// `kErrorOK`, `kErrorFailed`.
const DX_OK: i64 = 0;
const DX_FAILED: i32 = 9;

thread_local! {
    /// Only the folder belongs to the compiler. Resolve the current game
    /// path for each read so replacing it cannot leave a dangling pointer.
    static TEXT_DIRECTORY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The compiler content of every table (made on first use on this thread).
    static CONTENT: RefCell<Option<Content>> = const { RefCell::new(None) };
}

/// Bytes as a C string (cut at a NUL, as the C++'s `c_str` is read).
fn c_text(bytes: &[u8]) -> CString {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    CString::new(&bytes[..end]).unwrap_or_default()
}

/// `kFileAccessRead`.
const DX_READ: u32 = 1;

/// `file->Open(kFileAccessRead)`.
pub(crate) fn file_open_read(file: P) -> i64 {
    CppFile(file as *mut _).open(DX_READ) as i64
}

/// `file->Close()`.
pub(crate) fn file_close(file: P) -> i64 {
    CppFile(file as *mut _).close() as i64
}

/// `file->GetLength(length)`.
pub(crate) fn file_length(file: P, length: &mut u32) -> i64 {
    CppFile(file as *mut _).length(length) as i64
}

/// Read at most the supplied buffer's length.
pub(crate) fn file_read(file: P, buf: &mut [u8], read: &mut u32) -> i64 {
    let (status, got) = CppFile(file as *mut _).as_file_mut().read_bytes(buf);
    if let Some(n) = got {
        *read = n;
    }
    status as i64
}

/// `FSDeleteFile(file)` of a file a path found (a memory file too).
pub(crate) fn file_delete(file: P) {
    // SAFETY: a live file the caller owns (a path was made before it)
    ee_base::fs::path_obj::delete_found_file_handle(file);
}

/// A whole file's bytes; None when it cannot be read.
fn read_whole_file(spec: P) -> Option<Vec<u8>> {
    if file_open_read(spec) != DX_OK {
        return None;
    }
    let mut length: u32 = 0;
    let mut ok = file_length(spec, &mut length) == DX_OK;
    let mut data = Vec::new();
    if ok {
        data.resize(length as usize, 0u8);
        let mut read: u32 = 0;
        ok = length == 0 || (file_read(spec, &mut data, &mut read) == DX_OK && read == length);
    }
    file_close(spec);
    ok.then_some(data)
}

/// `PlatMessageShow(title, text, PLAT_MESSAGE_ERROR)` and `ESVerify(<EEDataTextFile.cpp>, line, text)`: a db table
/// or rules document that cannot be served (the game stops at the verification).
fn stop(title: &CStr, text: &CStr, line: u32) {
    super::plat_message_show(title.as_ptr(), text.as_ptr(), DX_MESSAGE_ERROR);
    ee_base::error::verify_bytes(DX_FILE.to_bytes(), line, text.to_bytes());
}

/// `PLAT_MESSAGE_ERROR` (platform/PlatMessage.h).
const DX_MESSAGE_ERROR: u32 = 0x10;
/// The verification's file (the C++ unit's `__FILE__`).
const DX_FILE: &CStr = c"C:\\EEX\\Empire Earth\\Database\\EEDataTextFile.cpp";
/// The verification's line (the C++ case's `__LINE__`).
const DX_LINE: u32 = 96;

/// The content's reader: a table's text through the current path and folder.
fn read_text_table(table: &str) -> Option<Vec<u8>> {
    let table = table.as_bytes();
    let extension = text_extension(table)?;
    let mut name = TEXT_DIRECTORY.with_borrow(Clone::clone);
    name.extend_from_slice(table);
    name.extend_from_slice(extension.as_bytes());
    let name = ee_base::ustring::OwnedUString::from_bytes(c_text(&name).as_bytes());
    let mut directory = ee_base::fs::spec::TempSpec::startup();
    let mut spec = std::ptr::null_mut();
    let status = super::startup::with_data_path(|path| path.find_file(&name, &mut spec, &mut directory.0))?;
    let spec = super::OwnedPtr::new(spec as usize, file_delete);
    if status != ee_base::fs::status::OK {
        return None;
    }
    read_whole_file(spec.0)
}

/// Runs `f` with the thread's compiler content (created on first use).
fn with_content<R>(directory: &[u8], f: impl FnOnce(&mut Content) -> R) -> R {
    TEXT_DIRECTORY.with_borrow_mut(|folder| directory.clone_into(folder));
    CONTENT.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let content = borrow.get_or_insert_with(|| Content::new(Box::new(read_text_table)));
        f(content)
    })
}

/// `EE_DUMP_CONTENT`'s file (unset or empty: none).
fn dump_file() -> Option<std::ffi::OsString> {
    std::env::var_os("EE_DUMP_CONTENT").filter(|f| !f.is_empty())
}

fn append(file: &std::ffi::OsStr, bytes: &[u8]) {
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
        let _ = f.write_all(bytes);
    }
}

/// EE_DUMP_CONTENT: a served table's content dump appended (its line, or the dump's error as a string).
fn dump_content(table: &[u8], data: &[u8]) {
    let Some(file) = dump_file() else {
        return;
    };
    let name = String::from_utf8_lossy(table);
    let mut json = Vec::new();
    if let Err(err) = dump_table(&name, data, &mut json) {
        json.clear();
        json.push(b'"');
        json.extend_from_slice(table);
        json.extend_from_slice(b"\":\"");
        json.extend_from_slice(&err.text);
        json.push(b'"');
    }
    json.push(b'\n');
    append(&file, &json);
}

/// A db table that cannot be served: the message box and the verification failure; NULL and kErrorFailed.
fn failed(message: &[u8]) -> Result<Vec<u8>, i32> {
    stop(c"Empire Earth: db text table", &c_text(message), DX_LINE);
    Err(DX_FAILED)
}

/// The folder and the lowercase stem of a db file name ("db\dbWorld.dat" -> "db\", "dbworld").
fn split_name(name: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let slash = name.iter().rposition(|&c| c == b'\\' || c == b'/');
    let directory = slash.map_or(Vec::new(), |s| name[..=s].to_vec());
    let mut stem = name[directory.len()..].to_vec();
    if stem.len() > 4 && stem[stem.len() - 4..].eq_ignore_ascii_case(b".dat") {
        stem.truncate(stem.len() - 4);
    }
    stem.make_ascii_lowercase(); // the loaders spell some names in mixed case
    (directory, stem)
}

/// The db tables' file names in start-up order (startup.rs TABLES_1..3, index for index). They were EEDbObject.cpp's
/// `kDb*File` UStrings (`kDbStartingResourcesFile` .. `kDbPremadeCivsFile`): the keys the loaders ask
/// [`find_in_data_path`] for, which serves the text form under the stem (the `.dat` and the case go).
pub(crate) const DB_TABLE_FILES: [&CStr; 26] = [
    c"db\\dbStartingResources.dat",
    c"db\\dbUnitBehavior.dat",
    c"db\\dbsounds.dat",
    c"db\\dbgraphics.dat",
    c"db\\dbgfxeffects.dat",
    c"db\\dbmusic.dat",
    c"db\\dbworld.dat",
    c"db\\dbfamily.dat",
    c"db\\dbButtons.dat",
    c"db\\dbtechtree.dat",
    c"db\\dbAnimals.dat",
    c"db\\dbcolortable.dat",
    c"db\\dbaiunittargeting.dat",
    c"db\\dbterrain.dat",
    c"db\\dbterrainType.dat",
    c"db\\dbcliffterrain.dat",
    c"db\\dbcivpowers.dat",
    c"db\\dbcivilization.dat",
    c"db\\dbweapontohit.dat",
    c"db\\dbcalamity.dat",
    c"db\\dbunitset.dat",
    c"db\\dbareaeffect.dat",
    c"db\\dbupgrade.dat",
    c"db\\dbcpbehavior.dat",
    c"db\\dbGameVariant.dat",
    c"db\\dbpremadecivs.dat",
];
/// `kDbEventsFile`
pub(crate) const DB_EVENTS_FILE: &CStr = c"db\\dbevents.dat";
/// `kDbEffectsFile`
pub(crate) const DB_EFFECTS_FILE: &CStr = c"db\\dbeffects.dat";
/// `kDbAmbientSoundsFile`
pub(crate) const DB_AMBIENT_SOUNDS_FILE: &CStr = c"db\\dbambientsounds.dat";

/// `EEDbFindFile(gDataPath, name, file)`: the table served into `file`; the error.
pub(crate) fn find_in_data_path(name: &CStr, file: &mut P) -> i64 {
    *file = 0;
    let data = match compile_table(name.to_bytes()) {
        Ok(data) => data,
        Err(status) => return i64::from(status),
    };
    let mem = ee_base::fs::EeFsMemFile::over(data.into_boxed_slice(), 1000, true);
    *file = new_memory_file(mem) as P;
    DX_OK
}

/// Both tables have now been compiled on this thread. Use the same Content
/// indexes that resolved their cross-references, without a world borrow.
/// A class's dbobjects id by its data name (the mapgen's start classes: "b_granary", "citizen"): -1 when none.
pub(crate) fn class_by_name(name: &[u8]) -> i32 {
    with_content(br"db\", |content| {
        let Ok(ids) = content.ids("dbobjects") else { return -1 };
        ids.ids.iter().find(|(_, v)| &***v == name).map_or(-1, |(&k, _)| k as i32)
    })
}

pub(super) fn capture_ai_names(session: &ee_sim::ai::Session) {
    with_content(br"db\", |content| {
        ee_sim::ai::names_db::capture(session, content, b"dbobjects");
        ee_sim::ai::names_db::capture(session, content, b"dbtechtree");
    });
}

/// Compile a table into owned bytes. Only legacy file consumers need a memory-file handle.
pub(crate) fn compile_table(name: &[u8]) -> Result<Vec<u8>, i32> {
    let (directory, stem) = split_name(name);
    let Some(extension) = text_extension(&stem) else {
        let mut m = name.to_vec();
        m.extend_from_slice(b": no text form of this db table");
        return failed(&m);
    };
    let mut file = directory.clone();
    file.extend_from_slice(&stem);
    file.extend_from_slice(extension.as_bytes());
    if super::startup::with_data_path(|path| path.has_file_bytes(c_text(&file).as_bytes()))
        != Some(ee_base::fs::status::OK)
    {
        let mut m = file.clone();
        m.extend_from_slice(b": the db table is missing");
        return failed(&m);
    }
    let Some(t) = find_table(&stem) else {
        let mut m = file.clone();
        m.extend_from_slice(b": ");
        m.extend_from_slice(&stem);
        m.extend_from_slice(b": not a db table with a text form");
        return failed(&m);
    };
    let compiled = with_content(&directory, |c| c.compile(t));
    let data = match compiled {
        Ok(bytes) => bytes,
        Err(err) => {
            let mut m = file.clone();
            m.extend_from_slice(b": ");
            m.extend_from_slice(&err.text); // a broken text table
            return failed(&m);
        }
    };
    dump_content(&stem, &data);
    Ok(data)
}

/// EELoadRules: the rules documents (next to the db tables, db\combat.yaml ...) read into the game's rules through
/// the same content; a broken one stops the game with its message.
pub fn ee_gamecpp_db_load_rules() {
    let res = with_content(br"db\", |c| ee_data::ffi::game_rules_mut().load(c));
    if let Err(err) = res {
        let mut m = b"db\\".to_vec();
        m.extend_from_slice(&err.text);
        stop(c"Empire Earth: db rules", &c_text(&m), DX_LINE);
    }
}

/// EEDumpRules: EE_DUMP_CONTENT's rules dump (after the db tables are loaded).
pub fn ee_gamecpp_db_dump_rules() {
    let Some(file) = dump_file() else {
        return;
    };
    let out = ee_data::ffi::game_rules().dump();
    append(&file, &out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_db_name_splits_into_its_folder_and_lowercase_stem() {
        assert_eq!(split_name(b"db\\dbWorld.dat"), (b"db\\".to_vec(), b"dbworld".to_vec()));
        assert_eq!(split_name(b"dbmusic.DAT"), (Vec::new(), b"dbmusic".to_vec()));
        assert_eq!(split_name(b"a/b/x.dat"), (b"a/b/".to_vec(), b"x".to_vec()));
        assert_eq!(split_name(b"db\\.dat"), (b"db\\".to_vec(), b".dat".to_vec()));
    }

    #[test]
    fn readers_keep_their_own_data_directory() {
        with_content(br"outer\", |_| {
            std::thread::spawn(|| {
                with_content(br"inner\", |_| TEXT_DIRECTORY.with_borrow(|dir| assert_eq!(dir, br"inner\")));
            })
            .join()
            .unwrap();
            TEXT_DIRECTORY.with_borrow(|dir| assert_eq!(dir, br"outer\"));
        });
    }

    #[test]
    fn the_text_forms_are_ee_datas() {
        assert_eq!(text_extension(b"dbworld"), Some(".csv"));
        assert_eq!(text_extension(b"combat"), Some(".yaml"));
        assert_eq!(text_extension(b"nothing"), None);
        assert_eq!(c_text(b"a\0b").as_bytes(), b"a");
    }

    #[test]
    fn the_table_files_have_text_forms() {
        // every name is db\<stem>.dat with a stem ee_data knows a text form of; no name twice
        let mut seen = std::collections::BTreeSet::new();
        for name in DB_TABLE_FILES.iter().chain([DB_EVENTS_FILE, DB_EFFECTS_FILE, DB_AMBIENT_SOUNDS_FILE].iter()) {
            let (directory, stem) = split_name(name.to_bytes());
            assert_eq!(directory, b"db\\");
            assert!(text_extension(&stem).is_some(), "{name:?}");
            assert!(seen.insert(stem));
        }
        assert_eq!(DB_TABLE_FILES[0].to_bytes(), b"db\\dbStartingResources.dat");
        assert_eq!(DB_TABLE_FILES[25].to_bytes(), b"db\\dbpremadecivs.dat");
    }
}
