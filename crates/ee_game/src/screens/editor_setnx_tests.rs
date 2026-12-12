use super::*;

/// A recorded statement: the op, the three handles, the integers and floats it got.
type Line = (u32, [usize; 3], [i32; 4], [f32; 4]);

/// The ops whose p0 is an out slot.
const MAKERS: &[u32] = &[EE_SCREENS_SETNX_TT_GET, EE_SCREENS_SETNX_T_AT];

/// The fake C++: records every statement, makes handles 0x100, 0x101, ..., answers `answer(op, i)`.
struct Fake<A: FnMut(u32, &[i32; 4]) -> i32> {
    lines: Vec<Line>,
    next: usize,
    answer: A,
}

impl<A: FnMut(u32, &[i32; 4]) -> i32> Fake<A> {
    fn new(answer: A) -> Self {
        Fake { lines: Vec::new(), next: 0x100, answer }
    }

    fn run(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
        let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]| -> i32 {
            self.lines.push((op, p, *i, *f));
            if MAKERS.contains(&op) {
                // SAFETY: p0 the composed op's out slot
                unsafe { *(p[0] as *mut usize) = self.next };
                self.next += 1;
                return 0;
            }
            (self.answer)(op, i)
        };
        // SAFETY: the out slots and arrays are the test's
        unsafe { compose(&mut x, op, p, i, f) }
    }

    fn ops(&self) -> Vec<u32> {
        self.lines.iter().map(|l| l.0).collect()
    }
}

#[test]
fn type_tables_in_the_editor_fill_the_callers_array() {
    // tables 0 .. 4, 1 and 3 in the editor; room for one
    let mut fake = Fake::new(|op, i| match op {
        EE_SCREENS_SETNX_TT_COUNT => 4,
        EE_SCREENS_SETNX_TT_IN_EDITOR => i[0] % 2,
        _ => 0,
    });
    let mut out = [0usize; 2];
    let r = fake.run(EE_SCREENS_SETN_OP_TABLES, [out.as_mut_ptr() as usize, 0, 0], &mut [0, 1, 0, 0], &mut [0.0; 4]);
    assert_eq!(r, Some(2));
    assert_eq!(out, [0x100, 0]);
    let gets: Vec<i32> = fake.lines.iter().filter(|l| l.0 == EE_SCREENS_SETNX_TT_GET).map(|l| l.2[0]).collect();
    assert_eq!(gets, vec![1]);
    // counted only (no array)
    let mut fake =
        Fake::new(|op, _| (op == EE_SCREENS_SETNX_TT_COUNT) as i32 * 3 + (op == EE_SCREENS_SETNX_TT_IN_EDITOR) as i32);
    assert_eq!(fake.run(EE_SCREENS_SETN_OP_TABLES, [0; 3], &mut [0, 9, 0, 0], &mut [0.0; 4]), Some(3));
}

#[test]
fn terrains_are_collected_sorted_then_copied() {
    let mut fake = Fake::new(|op, i| match op {
        EE_SCREENS_SETNX_T_COUNT => 3,
        EE_SCREENS_SETNX_T_IN_EDITOR => (i[0] != 1) as i32,
        EE_SCREENS_SETNX_T_SIZE => 2,
        _ => 0,
    });
    let mut out = [0usize; 4];
    let r = fake.run(EE_SCREENS_SETN_OP_TABLES, [out.as_mut_ptr() as usize, 0, 0], &mut [1, 4, 0, 0], &mut [0.0; 4]);
    assert_eq!(r, Some(2));
    assert_eq!(out[..3], [0x100, 0x101, 0]);
    assert_eq!(
        fake.ops(),
        vec![
            EE_SCREENS_SETNX_T_CLEAR,
            EE_SCREENS_SETNX_T_COUNT,
            EE_SCREENS_SETNX_T_IN_EDITOR,
            EE_SCREENS_SETNX_T_PUSH,
            EE_SCREENS_SETNX_T_IN_EDITOR,
            EE_SCREENS_SETNX_T_IN_EDITOR,
            EE_SCREENS_SETNX_T_PUSH,
            EE_SCREENS_SETNX_T_SORT,
            EE_SCREENS_SETNX_T_SIZE,
            EE_SCREENS_SETNX_T_AT,
            EE_SCREENS_SETNX_T_AT,
        ]
    );
    // no array: the size, unsorted
    let mut fake = Fake::new(|op, _| (op == EE_SCREENS_SETNX_T_SIZE) as i32 * 5);
    assert_eq!(fake.run(EE_SCREENS_SETN_OP_TABLES, [0; 3], &mut [1, 4, 0, 0], &mut [0.0; 4]), Some(5));
    assert!(!fake.ops().contains(&EE_SCREENS_SETNX_T_SORT));
}

#[test]
fn a_terrains_table_id_and_colour_type() {
    let mut fake = Fake::new(|op, _| match op {
        EE_SCREENS_SETNX_T_ID => 7,
        EE_SCREENS_SETNX_T_COLOR_TYPE => 2,
        _ => 0,
    });
    let mut i = [0; 4];
    assert_eq!(fake.run(EE_SCREENS_SETN_OP_TERRAIN, [0x30, 0, 0], &mut i, &mut [0.; 4]), Some(0));
    assert_eq!(i, [7, 2, 0, 0]);
    assert_eq!(fake.ops(), [EE_SCREENS_SETNX_T_ID, EE_SCREENS_SETNX_T_COLOR_TYPE]);
}

#[test]
fn terrain_names_compare_without_case() {
    let names = std::collections::HashMap::from([(1, &b"grass\0"[..]), (2, &b"Desert\0"[..]), (3, &b"GRASS\0"[..])]);
    let mut current = 0;
    let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], _: &mut [f32; 4]| -> i32 {
        match op {
            EE_SCREENS_SETNX_STRING => current = i[0],
            EE_SCREENS_SETNX_TEXT => unsafe { *(p[0] as *mut usize) = names[&current].as_ptr() as usize },
            _ => panic!("op {op}"),
        }
        0
    };
    assert!(terrain_less(&mut x, 2, 1));
    assert!(!terrain_less(&mut x, 1, 2));
    assert!(!terrain_less(&mut x, 1, 3));
}
