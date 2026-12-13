use super::*;

#[derive(Default)]
struct Rec {
    premade: i32,
    stems: Vec<Vec<u8>>,
    file: Vec<u8>,
    writes: Vec<(i32, Vec<u8>)>,
    applied: Vec<(i32, Vec<u8>)>,
}

impl CivHost for Rec {
    fn step(&mut self, op: u32, player: i32) -> i32 {
        match op {
            EE_SCREENS_SEPX_CIV_COUNT => self.premade,
            EE_SCREENS_SEPX_FILES_COUNT => self.stems.len() as i32,
            EE_SCREENS_SEPX_FILES_CLEAR | EE_SCREENS_SEPX_FILES_LIST => 0,
            EE_SCREENS_SEPX_PLAYER_APPLY_CIV => {
                self.applied.push((player, self.file.clone()));
                0
            }
            _ => panic!("unexpected step {op}"),
        }
    }

    fn stem(&self, index: usize) -> Vec<u8> {
        self.stems[index].clone()
    }

    fn file(&self, player: i32) -> Vec<u8> {
        assert_eq!(player, 2);
        self.file.clone()
    }

    fn set_file(&mut self, player: i32, file: &[u8]) {
        self.file = file.to_vec();
        self.writes.push((player, self.file.clone()));
    }
}

#[test]
fn civ_catalog_keeps_built_in_and_custom_file_ids_separate_from_labels() {
    let mut r = Rec { premade: 2, stems: vec![b"My Civilization".to_vec()], ..Rec::default() };
    let premade = |index: u32| {
        let mut entry = ee_sim::tech::civ::EeTechCivEntry::default();
        let name = [b"a.civ", b"b.civ"][index as usize];
        entry.mFileName[..5].copy_from_slice(&name.map(|c| c as core::ffi::c_char));
        entry.mFileName[6] = 1; // Bytes after the terminator are outside the filename.
        Some(entry)
    };
    let catalog = civ_catalog(&mut r, premade);
    assert_eq!(catalog.entries.len(), 4);
    assert_eq!(catalog.entries[3].0, "My Civilization");
    let mut row = civs::Civilization::default();
    for (i, file) in [b"".as_slice(), b"a.civ", b"b.civ", b"My Civilization"].into_iter().enumerate() {
        row.load(catalog.clone(), file);
        assert_eq!(row.index(), i);
        assert_eq!(row.to_save(), Some(file));
    }
}

#[test]
fn civ_select_preserves_missing_files_until_an_explicit_choice() {
    let mut row = civs::Civilization::default();
    row.load(
        Catalog {
            entries: vec![("None".into(), vec![]), ("Ancient Greece".into(), b"greek.civ".to_vec())].into(),
            unknown: "Unknown".into(),
        },
        b"unavailable",
    );
    assert_eq!(row.label(), "Unknown");
    assert_eq!(row.labels()[row.index()], "Unknown");
    row.select(2);
    assert_eq!(row.to_save(), None);
    row.select(0);
    assert_eq!(row.to_save(), Some(b"".as_slice()));
    row.select(1);
    assert_eq!(row.to_save(), Some(b"greek.civ".as_slice()));
}

#[test]
fn civ_apply_sets_clears_or_keeps() {
    let mut r = Rec { file: b"a.civ".to_vec(), ..Rec::default() };
    assert!(!civ_apply(&mut r, 2, None));
    assert!(!civ_apply(&mut r, 2, Some(b"a.civ")));
    assert!(r.writes.is_empty());
    assert!(civ_apply(&mut r, 2, Some(b"b.civ")));
    assert_eq!(r.writes, [(2, b"b.civ".to_vec())]);
    assert!(civ_apply(&mut r, 2, Some(b"")));
    assert_eq!(r.writes.last(), Some(&(2, vec![])));
    assert_eq!(r.applied, [(2, b"b.civ".to_vec())]);
}

#[test]
fn long_non_utf8_file_stem_survives_catalog_and_apply() {
    let name = vec![0xff; 777];
    let mut r = Rec { stems: vec![name.clone()], ..Rec::default() };
    let catalog = civ_catalog(&mut r, |_| None);
    assert_eq!(catalog.entries[1].1, name);
    assert!(civ_apply(&mut r, 2, Some(&catalog.entries[1].1)));
    assert_eq!(r.applied, [(2, name)]);
    assert!(!civ_apply(&mut r, 2, Some(&catalog.entries[1].1)));
}
