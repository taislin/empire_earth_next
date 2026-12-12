use super::*;
use std::cell::RefCell;

/// One recorded statement: which host (`'x'` the form's, `'y'` the file's), its op, pointers, numbers and floats.
type Entry = (char, u32, [usize; 3], [i32; 4], [f32; 4]);

/// Runs `f` over two recording statement hosts sharing one log; made objects answer 0x1000 + their place in the
/// log, the reads `answer(host, op, i)` (`MAKE` for a making statement).
fn run<R>(
    answer: impl Fn(char, u32, &[i32; 4]) -> i32,
    f: impl FnOnce(&mut Sefmx, &mut Sefmx) -> R,
) -> (R, Vec<Entry>) {
    let log = RefCell::new(Vec::<Entry>::new());
    let step = |h: char, op: u32, p: [usize; 3], i: &mut [i32; 4], fl: &mut [f32; 4]| {
        log.borrow_mut().push((h, op, p, *i, *fl));
        let n = 0x1000 + log.borrow().len();
        let r = answer(h, op, i);
        if r == MAKE {
            i[0] = n as i32;
            i[1] = 0;
            return 0;
        }
        r
    };
    let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], fl: &mut [f32; 4]| step('x', op, p, i, fl);
    let mut y = |op: u32, p: [usize; 3], i: &mut [i32; 4], fl: &mut [f32; 4]| step('y', op, p, i, fl);
    let r = f(&mut x, &mut y);
    (r, log.into_inner())
}

const MAKE: i32 = -77;

fn ops(log: &[Entry]) -> Vec<(char, u32)> {
    log.iter().map(|e| (e.0, e.1)).collect()
}

#[test]
fn the_map_tabs_terrain() {
    use crate::screens::editor_map::*;
    // a table outside the editor: no more reads
    let ((r, i), log) = run(
        |_, op, _| (op == EE_SCREENS_SEMPX_TERRAIN_EXISTS) as i32,
        |_, y| {
            let mut i = [4, 0, 0, 0];
            (semp(y, EE_SCREENS_SEMP_OP_TERRAIN, &mut i), i)
        },
    );
    assert_eq!((r, i[1], log.len()), (Some(0), 0, 2));
    let ((r, i), _) = run(
        |_, op, _| match op {
            EE_SCREENS_SEMPX_TERRAIN_ID => 11,
            EE_SCREENS_SEMPX_TERRAIN_NAME => 22,
            _ => 1,
        },
        |_, y| {
            let mut i = [4, 0, 0, 0];
            (semp(y, EE_SCREENS_SEMP_OP_TERRAIN, &mut i), i)
        },
    );
    assert_eq!((r, i[1], i[2]), (Some(1), 11, 22));
}

#[test]
fn the_map_seed() {
    use crate::screens::editor_map::*;
    let (r, log) = run(
        |_, op, _| match op {
            EE_SCREENS_SEMPX_RANDOM_NEW => MAKE,
            EE_SCREENS_SEMPX_RANDOM_DRAW => 4242,
            EE_SCREENS_SEMPX_SEED => 4242,
            _ => 0,
        },
        |_, y| semp(y, EE_SCREENS_SEMP_OP_SEED_DRAW, &mut [0; 4]),
    );
    assert_eq!(r, Some(4242));
    assert_eq!(
        ops(&log),
        vec![
            ('y', EE_SCREENS_SEMPX_RANDOM_NEW),
            ('y', EE_SCREENS_SEMPX_RANDOM_SEED),
            ('y', EE_SCREENS_SEMPX_RANDOM_DRAW),
            ('y', EE_SCREENS_SEMPX_SEED_SET),
            ('y', EE_SCREENS_SEMPX_SEED),
            ('y', EE_SCREENS_SEMPX_RANDOM_DELETE),
        ]
    );
    assert_eq!(log[3].3[0], 4242);
}

#[test]
fn the_elevation_highlight() {
    use crate::screens::editor_elevation::*;
    // outside the view: hidden only
    let (_, log) = run(
        |_, _, _| 0,
        |_, y| seel(y, EE_SCREENS_SEEL_OP_HIGHLIGHT, [0x50, 0, 0], &[0; 4], &mut [3.0, 4.0, 0.0, 0.0]),
    );
    assert_eq!(ops(&log), vec![('y', EE_SCREENS_SEELX_VIEW_HOLDS), ('y', EE_SCREENS_SEELX_HIGHLIGHT_SHOWN)]);
    // the tile's corner, as floats
    let (_, log) = run(
        |_, op, _| match op {
            EE_SCREENS_SEELX_VIEW_HOLDS => 1,
            EE_SCREENS_SEELX_TILE_X => 12,
            EE_SCREENS_SEELX_TILE_Y => -3,
            _ => 0,
        },
        |_, y| seel(y, EE_SCREENS_SEEL_OP_HIGHLIGHT, [0x50, 0, 0], &[0; 4], &mut [3.0, 4.0, 0.0, 0.0]),
    );
    let last = log.last().unwrap();
    assert_eq!((last.1, last.4[0], last.4[1], last.3[0]), (EE_SCREENS_SEELX_SET_HIGHLIGHT, 12.0, -3.0, 0));
}

#[test]
fn the_editor_events() {
    use crate::screens::scenario_editor::*;
    let (r, log) = run(
        |_, op, _| (op == EE_SCREENS_SEX_DEBUG_IDS) as i32,
        |x, y| se(x, y, 0x50, EE_SCREENS_SE_OP_TOGGLE_DEBUG_IDS, 0),
    );
    assert_eq!(r, Some(0));
    assert_eq!(log[1].3[0], 0);
    // the test action posted and released
    let (_, log) = run(
        |_, op, _| if op == EE_SCREENS_SEX_NEW_TEST_ACTION { MAKE } else { 0 },
        |x, y| se(x, y, 0x50, EE_SCREENS_SE_OP_POST_ACTION, EE_SCREENS_SE_ACTION_TEST),
    );
    assert_eq!(
        ops(&log),
        vec![
            ('y', EE_SCREENS_SEX_NEW_TEST_ACTION),
            ('x', EE_SCREENS_SEFMX_POST_ACTION),
            ('x', EE_SCREENS_SEFMX_DEREF_ACTION)
        ]
    );
    assert_eq!(log[1].2[0], 0x1001);
    // no area screen: no centre
    let (r, _) = run(|_, _, _| 0, |x, y| se(x, y, 0x50, EE_SCREENS_SE_OP_AREA_CENTER, 0));
    assert_eq!(r, Some(0));
    // the home rotation: a fresh turn as the view, then the editor's turn as the offset
    let (_, log) = run(|_, _, _| 0, |x, y| se(x, y, 0x50, EE_SCREENS_SE_OP_HOME_ROTATION, 0));
    assert_eq!(
        ops(&log),
        vec![
            ('x', EE_SCREENS_SEFMX_TURN_RESET),
            ('x', EE_SCREENS_SEFMX_TURN_VIEW),
            ('x', EE_SCREENS_SEFMX_TURN_YPR),
            ('x', EE_SCREENS_SEFMX_CAMERA_OFFSET_TURN)
        ]
    );
    // an op left to the C++
    let (r, _) = run(|_, _, _| 0, |x, y| se(x, y, 0x50, EE_SCREENS_SE_OP_OPEN_CIV_BUILDER, 0));
    assert_eq!(r, None);
}

#[test]
fn the_form_events() {
    let (r, _) = run(|_, _, _| 0, |x, y| see(x, y, u32::MAX, [0; 3], &[0; 4], &[0.0; 4]));
    assert_eq!(r, None);
}

#[test]
fn float_text_prints_as_the_crt() {
    let t = |f: &str, v: f64| String::from_utf8(c_float_text(f.as_bytes(), v)).unwrap();
    assert_eq!(t("%2.0f", 3.0), " 3");
    assert_eq!(t("%2.0f", 120.0), "120");
    assert_eq!(t("%#2.1f", 0.5), "0.5");
    assert_eq!(t("%#2.0f", 7.0), "7.");
    assert_eq!(t("%g", 200.0), "200");
    assert_eq!(t("%g", 0.25), "0.25");
    assert_eq!(t("%g", 1234567.0), "1.23457e+06");
    assert_eq!(t("%g", 0.0001), "0.0001");
    assert_eq!(t("%g", 0.00001), "1e-05");
    assert_eq!(t("%g", 0.0), "0");
    assert_eq!(t("%g", -2.5), "-2.5");
    assert_eq!(t("x%5.1f%%", 2.25), "x  2.2%");
    assert_eq!(t("%-5.1f|", 1.0), "1.0  |");
    assert_eq!(t("%05.1f", -1.0), "-01.0");
}
