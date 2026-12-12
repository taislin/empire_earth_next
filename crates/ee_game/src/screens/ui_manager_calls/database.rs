//! Game-owned loading order and original verification sites for the two
//! remaining input tables. The HUD receives the keyboard bindings.

use std::ffi::CStr;
use std::mem::offset_of;

use crate::screens::world_form::FormSpec;
use ee_base::{plat_core::utf8, plat_ui::layout::Layout};
use ee_data::generated::specs_gen::records::UIDbDataForms as Row;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Table {
    Hud,
    Hotkeys,
}

pub(crate) fn load(
    mut find: impl FnMut(&CStr, &mut usize) -> i64,
    mut install: impl FnMut(Table, usize) -> i32,
    mut release: impl FnMut(usize),
    mut verify: impl FnMut(u32, &[u8]),
) {
    for (table, name, line) in [(Table::Hud, c"DB\\dbuiforms.dat", 1089), (Table::Hotkeys, c"DB\\dbuihotkey.dat", 1127)]
    {
        let mut file = 0;
        if find(name, &mut file) != 0 {
            verify(line, b"theResult == keseOK");
        }
        if file == 0 {
            verify(line + 1, b"theDbFile != NULL");
            continue;
        }
        if install(table, file) != 0 && table == Table::Hud {
            verify(1092, b"theResult == keseOK");
        }
        release(file);
    }
}

const RECORD_SIZE: usize = core::mem::size_of::<Row>();
const ERROR_OK: i32 = 0;
const ERROR_FAILED: i32 = 9;

/// Decode only the gameplay form. Its music, geometry, control count and help flags
/// come from the installed game. Other database forms are owned by iced.
fn read_hud(
    count: u32,
    hud_id: u32,
    mut read: impl FnMut(&mut [u8; RECORD_SIZE]) -> i32,
) -> Result<Option<FormSpec>, i32> {
    let mut record = [0; RECORD_SIZE];
    for _ in 0..count {
        let status = read(&mut record);
        if status != ERROR_OK {
            return Err(status);
        }
        let word = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        let form_id = word(offset_of!(Row, form_id));
        if form_id != hud_id || form_id == 0 {
            continue;
        }
        let music = &record[offset_of!(Row, music_file)..offset_of!(Row, unused_id)];
        let end = music.iter().position(|&b| b == 0).unwrap_or(music.len());
        let mut music = music[..end].to_vec();
        utf8::map_in_place(&mut music, utf8::fold);
        return Ok(Some(FormSpec {
            form_id,
            music,
            layout: Layout {
                left_offset: f32::from_bits(word(offset_of!(Row, left_offset))),
                right_offset: f32::from_bits(word(offset_of!(Row, right_offset))),
                bottom_offset: f32::from_bits(word(offset_of!(Row, bottom_offset))),
                top_offset: f32::from_bits(word(offset_of!(Row, top_offset))),
                left_type: word(offset_of!(Row, left_offset_type)),
                right_type: word(offset_of!(Row, right_offset_type)),
                top_type: word(offset_of!(Row, top_offset_type)),
                bottom_type: word(offset_of!(Row, bottom_offset_type)),
            },
            #[cfg(test)]
            designed_width: word(offset_of!(Row, designed_width)),
            #[cfg(test)]
            designed_height: word(offset_of!(Row, designed_height)),
            use_tool_tips: record[offset_of!(Row, use_tool_tips)] != 0,
            #[cfg(test)]
            use_exclusive_coords: record[offset_of!(Row, use_exclusive_coords)] != 0,
        }));
    }
    Ok(None)
}

/// Read the HUD layout before registering the game's hotkeys.
/// Always close the file, including when a record or its count fails.
pub(crate) fn hud_layout(file: &mut ee_base::fs::CppFile, id: u32) -> Result<Option<FormSpec>, i32> {
    use ee_base::fs::FsFile;
    const READ: u32 = 1;
    file.open(READ);
    let mut count = 0;
    let status = file.read_u32(&mut count);
    let result = if status == ERROR_OK {
        read_hud(count, id, |record| {
            let (status, n) = file.read_bytes(record);
            if status == ERROR_OK && n as usize != RECORD_SIZE {
                ERROR_FAILED
            } else {
                status
            }
        })
    } else {
        Err(status)
    };
    file.close();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_only_the_hud_and_hotkeys_in_that_order() {
        let mut names = Vec::new();
        let mut installed = Vec::new();
        let mut released = Vec::new();
        load(
            |name, file| {
                names.push(name.to_owned());
                *file = names.len();
                0
            },
            |table, file| {
                installed.push((table, file));
                0
            },
            |file| released.push(file),
            |_, _| panic!("unexpected verification"),
        );
        assert_eq!(
            names.iter().map(|s| s.as_c_str()).collect::<Vec<_>>(),
            [c"DB\\dbuiforms.dat", c"DB\\dbuihotkey.dat"]
        );
        assert_eq!(installed, [(Table::Hud, 1), (Table::Hotkeys, 2)]);
        assert_eq!(released, [1, 2]);
    }

    #[test]
    fn missing_files_are_verified_without_touching_an_invalid_handle() {
        let mut lines = Vec::new();
        load(|_, _| 5, |_, _| panic!("no file"), |_| panic!("no file"), |line, _| lines.push(line));
        assert_eq!(lines, [1089, 1090, 1127, 1128]);
    }

    #[test]
    fn failed_hud_load_verifies_and_releases_the_file() {
        let mut lines = Vec::new();
        let mut released = Vec::new();
        load(
            |_, file| {
                *file = 96;
                0
            },
            |table, _| i32::from(table == Table::Hud),
            |file| released.push(file),
            |line, _| lines.push(line),
        );
        assert_eq!(lines, [1092]);
        assert_eq!(released, [96, 96]);
    }

    fn from_memory(bytes: Vec<u8>) -> Result<Option<FormSpec>, i32> {
        use ee_base::fs::{path_obj, spec::FsFileRef, CppFile, EeFsMemFile};
        let data = EeFsMemFile::over(bytes.into_boxed_slice(), 1000, true);
        let mut file = CppFile(path_obj::new_memory_file(Box::into_raw(Box::new(data))));
        let result = hud_layout(&mut file, 11);
        let closed = matches!(file.as_file(), FsFileRef::Mem(m) if !m.state().unwrap().is_open());
        path_obj::delete_found_file_handle(file.0.expose_provenance());
        assert!(closed);
        result
    }

    #[test]
    fn installed_form_layout_uses_the_same_rows_as_the_hud_model() {
        use ee_data::{content::Content, spec};
        let mut content = Content::new(Box::new(|name| {
            let extension = ee_data::content::text_extension(name.as_bytes())?;
            let db = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/db");
            std::fs::read(db.join(format!("{name}{extension}"))).ok()
        }));
        let rows = content.compile(spec::table("dbuiforms")).unwrap();
        let hud = from_memory(rows).unwrap().unwrap();
        assert_eq!(hud.form_id, crate::iced_ui::FORM_MAIN_GAME);
        assert_eq!(hud.music, b"none");
        assert_eq!((hud.designed_width, hud.designed_height), (1600, 1200));
        assert_eq!(hud.layout, Layout::default());
        assert!(hud.use_tool_tips && hud.use_exclusive_coords);
    }

    #[test]
    fn hud_file_closes_even_when_the_count_fails_or_the_id_is_absent() {
        assert!(from_memory(vec![0, 1]).is_err());
        let mut bytes = 2u32.to_le_bytes().to_vec();
        bytes.resize(4 + 2 * RECORD_SIZE, 0);
        assert!(from_memory(bytes.clone()).unwrap().is_none());
        let offset = 4 + RECORD_SIZE + 0xcc;
        bytes[offset..offset + 4].copy_from_slice(&11u32.to_le_bytes());
        assert_eq!(from_memory(bytes).unwrap().unwrap().form_id, 11);
    }

    #[test]
    fn hud_comes_from_the_first_matching_record_and_retains_world_input_geometry() {
        let mut ids = [-1i32, 3, 900, 11, 11].into_iter();
        let data = read_hud(5, 11, |bytes| {
            bytes[0xcc..0xd0].copy_from_slice(&ids.next().unwrap().to_le_bytes());
            bytes[0x64..0x68].copy_from_slice(b"GAME");
            bytes[0xd0..0xd4].copy_from_slice(&326u32.to_le_bytes());
            bytes[0xd4..0xd8].copy_from_slice(&8u32.to_le_bytes());
            bytes[0xdc..0xe0].copy_from_slice(&12.5f32.to_le_bytes());
            bytes[0xe8..0xec].copy_from_slice(&1024u32.to_le_bytes());
            bytes[0xec..0xf0].copy_from_slice(&768u32.to_le_bytes());
            bytes[0x109] = 1;
            bytes[0x10a] = 1;
            ERROR_OK
        })
        .unwrap()
        .unwrap();
        assert_eq!(ids.next(), Some(11));
        assert_eq!(data.form_id, 11);
        assert_eq!(data.music, b"game");
        assert_eq!((data.designed_width, data.designed_height, data.layout.right_offset), (1024, 768, 12.5));
        assert!(data.use_tool_tips && data.use_exclusive_coords);
    }

    #[test]
    fn a_failed_hud_read_never_installs_a_partial_record() {
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.resize(4 + RECORD_SIZE - 1, 0);
        bytes[4 + 0xcc] = 11;
        assert!(from_memory(bytes).is_err());
    }
}
