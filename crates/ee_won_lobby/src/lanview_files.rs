//! Saved games in the LAN room. Keep the exact native filename behind each display name.

use super::{DialogEntry, DialogOwner, LobbyDialog, LobbyDialogKind, DIALOG_STACK};
use ee_base::plat_sys::constants::{PlatFileResult, PlatFindData, PLAT_ATTR_DIRECTORY, PLAT_MAX_PATH};
use ee_base::plat_sys::file::imp::{find_close, find_first, find_next};
use std::ffi::{CStr, CString};
use std::sync::Arc;

struct Save {
    name: String,
    path: CString,
}

pub(super) struct SavedGames {
    rows: Vec<Arc<Save>>,
    selected: Option<usize>,
    pub(super) then: Box<dyn FnOnce(bool) + Send>,
}

/// Use the game's platform search so its Windows paths and matching rules also work on Linux.
fn list(dir: &[u8]) -> Vec<Arc<Save>> {
    let mut rows = Vec::new();
    let Ok(pattern) = CString::new([dir, b"*.ees"].concat()) else { return rows };
    let mut data = PlatFindData { mName: [0; PLAT_MAX_PATH], mAttributes: 0 };
    let search = find_first(&pattern, &mut data);
    if search.is_null() {
        return rows;
    }
    loop {
        if let Ok(file) = CStr::from_bytes_until_nul(&data.mName) {
            let bytes = file.to_bytes();
            if data.mAttributes & PLAT_ATTR_DIRECTORY == 0
                && bytes.len() > 4
                && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".ees")
                && !bytes.iter().any(|b| matches!(b, b'/' | b'\\'))
            {
                let stem = &bytes[..bytes.len() - 4];
                let name = std::str::from_utf8(stem)
                    .map(str::to_owned)
                    .unwrap_or_else(|_| ee_won_net::plaintext::from_cp1252(stem));
                if let Ok(path) = CString::new([dir, bytes].concat()) {
                    rows.push(Arc::new(Save { name, path }));
                }
            }
        }
        if find_next(search, &mut data) != PlatFileResult::Ok {
            break;
        }
    }
    find_close(search);
    rows
}

pub(crate) fn ask_saved_game(then: impl FnOnce(bool) + Send + 'static) {
    show(list(b"data\\Saved Games\\"), Box::new(then));
}

fn show(mut rows: Vec<Arc<Save>>, then: Box<dyn FnOnce(bool) + Send>) {
    // ListArea::EndUpdate sorted the displayed stems using TextListItem::Compare.
    rows.sort_by(|a, b| {
        ee_won_core::guistring::compare_no_case(
            &super::units(&a.name),
            &super::units(&b.name),
            &ee_won_net::chat::CrtChat,
        )
        .cmp(&0)
    });
    let entry = DialogEntry {
        dialog: LobbyDialog { kind: LobbyDialogKind::LobbyFile, title: String::new(), details: String::new() },
        owner: DialogOwner::Files(SavedGames { rows, selected: None, then }),
    };
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
}

fn with_picker<T>(f: impl FnOnce(&mut SavedGames) -> T) -> Option<T> {
    DIALOG_STACK.with(|s| match &mut s.borrow_mut().last_mut()?.owner {
        DialogOwner::Files(files) => Some(f(files)),
        _ => None,
    })
}

/// The names and selection of the active saved-game picker.
pub fn file_dialog() -> Option<(Vec<String>, Option<usize>)> {
    with_picker(|picker| (picker.rows.iter().map(|row| row.name.clone()).collect(), picker.selected))
}

fn select(index: Option<usize>) -> Option<Arc<Save>> {
    with_picker(|picker| {
        let index = index.or(picker.selected)?;
        let row = picker.rows.get(index)?.clone();
        picker.selected = Some(index);
        Some(row)
    })?
}

pub(super) fn close(loaded: bool) -> bool {
    let owner = DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        if !matches!(stack.last()?.owner, DialogOwner::Files(_)) {
            return None;
        }
        Some(stack.pop()?.owner)
    });
    let Some(DialogOwner::Files(files)) = owner else { return false };
    (files.then)(loaded);
    true
}

/// Leave the picker open on a load error. The game's error prompt covers it until dismissed.
pub fn load_saved_game(index: Option<usize>) -> bool {
    let Some(row) = select(index) else { return false };
    if crate::eeglue::load_saved_game(&row.path) {
        close(true);
    }
    true
}

/// A confirmation belongs to the selected row in this picker, even if a later picker has the same names.
pub fn delete_saved_game(index: Option<usize>) -> bool {
    let Some(row) = select(index) else { return false };
    crate::gameprv::ask_file_delete(Box::new(move |yes| {
        if yes {
            remove_confirmed(&row);
        }
    }));
    true
}

fn remove_confirmed(row: &Arc<Save>) {
    with_picker(|picker| {
        let Some(i) = picker.selected else { return };
        if Arc::ptr_eq(&picker.rows[i], row) && ee_won_net::wonfile::EeWonFile::new(row.path.to_bytes()).delete(true) {
            picker.rows.remove(i);
            picker.selected = None;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_orders_stems_without_case_and_keeps_each_native_path() {
        let saves = ["Fixture Game 2", "alpha", "Fixture Game"];
        let rows = saves
            .into_iter()
            .map(|name| Arc::new(Save { name: name.into(), path: CString::new(format!("{name}.EES")).unwrap() }))
            .collect();
        show(rows, Box::new(|_| {}));
        assert_eq!(file_dialog().unwrap().0, ["alpha", "Fixture Game", "Fixture Game 2"]);
        assert_eq!(select(Some(1)).unwrap().path.as_bytes(), b"Fixture Game.EES");
        assert!(close(false));
    }

    #[test]
    fn picker_preserves_native_names_and_rejects_stale_confirmations() {
        let dir = std::env::temp_dir().join(format!("ee_lan_saves_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.ees")).unwrap();
        std::fs::write(dir.join("Game.EES"), b"fixture").unwrap();
        std::fs::write(dir.join("other.txt"), b"fixture").unwrap();
        let path = format!("{}/", dir.display());
        let (tx, rx) = std::sync::mpsc::channel();
        show(list(path.as_bytes()), Box::new(move |ok| tx.send(ok).unwrap()));
        assert_eq!(file_dialog(), Some((vec!["Game".into()], None)));
        assert!(!load_saved_game(Some(1)));
        assert!(!delete_saved_game(None));
        let first = select(Some(0)).unwrap();
        assert!(first.path.to_bytes().ends_with(b"Game.EES"));
        super::super::end_dialog(false);
        assert!(!rx.try_recv().unwrap());
        show(list(path.as_bytes()), Box::new(|ok| assert!(ok)));
        let second = select(Some(0)).unwrap();
        remove_confirmed(&first);
        assert!(dir.join("Game.EES").exists());
        assert_eq!(file_dialog(), Some((vec!["Game".into()], Some(0))));
        remove_confirmed(&second);
        assert!(!dir.join("Game.EES").exists());
        assert_eq!(file_dialog(), Some((vec![], None)));
        assert!(close(true));
        assert!(file_dialog().is_none());
        std::fs::remove_file(dir.join("other.txt")).unwrap();
        std::fs::remove_dir(dir.join("folder.ees")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
