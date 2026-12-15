//! The load and save screens' host over the C++ calls (`save_load.rs`; `UI Events/EEScreens.cpp`), their state and
//! their control-event tables.
// `c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the host's `u32` stay
#![allow(clippy::unnecessary_cast)]

use std::sync::Mutex;

use crate::iced_ui::nav::FileSource;
use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::menus_ffi::Form;
use crate::screens::save_load::*;

/// The screens' state (the UI thread's; locked only around its own reads and writes).
static SAVE_LOAD: Mutex<SaveLoad> = Mutex::new(SaveLoad { saved: false });

/// One of the load and save screens' events; false for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> bool {
    if event == crate::screens::factories::EE_SCREENS_CPP_CANCEL_LOAD {
        cancel_load();
        return true;
    }
    is_save_load_event(event) && crate::screens::save_load::dispatch(host, &SAVE_LOAD, event)
}

/// The load screen's Cancel (`EEUIECancel`, made by the form's factory: `EE_SCREENS_CPP_CANCEL_LOAD`): the form the
/// load was made for opened, the scenario editor's before the game screen, else the main game form's.
fn cancel_load() {
    use crate::screens::game_cpp::{Cpp, Ffi};
    let c = &mut Ffi;
    let back =
        if c.game_screen_active() { super::ui_objects::main_game_form() } else { super::ui_objects::editor_form() };
    c.ev_open_form(back as usize);
}

/// The lines of a file list filled from `source` (`UIFileListBox::CreateEntries(1)`): the files of its folder (below
/// the startup directory) whose last four bytes are its extension, without it, sorted case-folded.
pub(crate) fn file_lines(source: &FileSource) -> Vec<Vec<u8>> {
    let mut names = Vec::new();
    let folder = [startup_directory(), &source.directory].concat();
    if let Some(entries) = crate::screens::startup_files::native(&folder).and_then(|d| std::fs::read_dir(d).ok()) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                names.push(entry.file_name().to_string_lossy().into_owned().into_bytes());
            }
        }
    }
    lines_of(names, &source.extension)
}

/// The startup directory (`gStartupDirectory`), in the game's form.
fn startup_directory() -> &'static [u8] {
    ee_base::ustring::startup_path(true).bytes()
}

/// A folder's file `names` as a file list's lines: those whose last four bytes are `extension`, without them, sorted
/// case-folded (a stable sort: equal lines keep the folder's order).
pub(crate) fn lines_of(names: Vec<Vec<u8>>, extension: &[u8]) -> Vec<Vec<u8>> {
    let mut lines: Vec<Vec<u8>> = names
        .into_iter()
        .filter(|n| n.len() >= 4 && n[n.len() - 4..] == *extension)
        .map(|n| n[..n.len() - 4].to_vec())
        .collect();
    lines.sort_by(|l, r| crate::screens::civ_list::compare_no_case(l, r));
    lines
}

/// Ask even if nothing is selected, as before. Only Yes on a valid selection carries a deletion.
pub(crate) fn ask_delete(form: u32, control: u32, text: &[u8]) {
    use crate::screens::dialog::request::{Answer, Request};
    let yes = crate::iced_ui::delete_question(form, control).map(Answer::Delete);
    crate::screens::dialog_inputs_ffi::show(
        crate::screens::dialog::EE_SCREENS_DIALOG_QUESTION,
        Request::new(text.to_vec(), [yes, None]),
        false,
    );
}

pub(crate) fn delete_answered(target: crate::iced_ui::nav::DeleteFile) {
    crate::iced_ui::confirm_delete(target, |file| {
        let path = [startup_directory(), file].concat();
        crate::screens::startup_files::native(&path).is_some_and(|p| std::fs::remove_file(p).is_ok())
    });
}

impl SaveLoadHost for Form {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32) -> u32 {
        self.op(op, a, b, c, 0)
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        self.get(which, arg)
    }
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        self.put(which, arg, text)
    }
    fn string(&mut self, id: u32) -> Vec<u8> {
        self.get(EE_SCREENS_TEXT_STRING, id)
    }
}

#[cfg(test)]
#[path = "save_load_ffi_tests.rs"]
mod tests;
