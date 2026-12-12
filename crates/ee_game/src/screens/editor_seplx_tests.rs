use super::*;
use std::collections::HashMap;

/// A recording host: the ops with p0 and i, the texts passed in, the answers by op (texts out by op).
#[derive(Default)]
struct Rec {
    ops: Vec<(u32, usize, [i32; 4], [f32; 4])>,
    answers: HashMap<u32, Vec<i32>>,
    texts_out: HashMap<(u32, i32), Vec<u8>>,
    texts: Vec<(u32, Vec<u8>)>,
}

impl Rec {
    fn answer(&mut self, op: u32, values: &[i32]) {
        self.answers.insert(op, values.iter().rev().copied().collect());
    }
    fn run<R>(&mut self, f: impl FnOnce(&mut Sepx) -> R) -> R {
        let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], g: &mut [f32; 4]| -> i32 {
            self.ops.push((op, p[0], *i, *g));
            if i[3] > 0 {
                let t = self.texts_out.get(&(op, i[0])).cloned().unwrap_or_default();
                let n = t.len().min(i[3] as usize);
                // SAFETY: p1 holds i3 bytes
                unsafe { core::ptr::copy_nonoverlapping(t.as_ptr(), p[1] as *mut u8, n) };
                return t.len() as i32;
            }
            if i[2] > 0 || p[1] != 0 {
                // SAFETY: p1 holds i2 bytes
                let t = unsafe { core::slice::from_raw_parts(p[1] as *const u8, i[2].max(0) as usize) }.to_vec();
                self.texts.push((op, t));
            }
            match self.answers.get_mut(&op) {
                Some(v) if v.len() > 1 => v.pop().unwrap(),
                Some(v) => v.first().copied().unwrap_or(0),
                None => 0,
            }
        };
        f(&mut x)
    }
    fn names(&self) -> Vec<u32> {
        self.ops.iter().map(|o| o.0).collect()
    }
}

#[test]
fn civ_catalog_keeps_built_in_and_custom_file_ids_separate_from_labels() {
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SEPX_CIV_COUNT, &[2]);
    r.answer(EE_SCREENS_SEPX_FILES_COUNT, &[1]);
    r.texts_out.insert((EE_SCREENS_SEPX_CIV_FILE, 0), b"a.civ".to_vec());
    r.texts_out.insert((EE_SCREENS_SEPX_CIV_FILE, 1), b"b.civ".to_vec());
    r.texts_out.insert((EE_SCREENS_SEPX_FILE_STEM, 0), b"My Civilization".to_vec());
    let catalog = r.run(|x| civ_catalog(x));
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
    let mut r = Rec::default();
    r.texts_out.insert((EE_SCREENS_SEPX_PLAYER_CIV, 2), b"a.civ".to_vec());
    assert!(!r.run(|x| civ_apply(x, 2, None)));
    assert!(!r.run(|x| civ_apply(x, 2, Some(b"a.civ"))));
    assert!(r.texts.is_empty());
    assert!(r.run(|x| civ_apply(x, 2, Some(b"b.civ"))));
    assert_eq!(r.texts, [(EE_SCREENS_SEPX_PLAYER_SET_CIV, b"b.civ".to_vec())]);
    assert_eq!(r.names().last(), Some(&EE_SCREENS_SEPX_PLAYER_APPLY_CIV));
    r.ops.clear();
    assert!(r.run(|x| civ_apply(x, 2, Some(b""))));
    assert_eq!(
        r.names(),
        [
            EE_SCREENS_SEPX_PLAYER_CIV,
            EE_SCREENS_SEPX_PLAYER_CIV_CLEAR,
            EE_SCREENS_SEPX_PLAYER_CIV_POINTS,
            EE_SCREENS_SEPX_PLAYER_SET_CIV
        ]
    );
}
