use super::*;

/// A recording statement host: every statement's op, pointers and first numbers; made objects answer 0x1000 + the
/// statement's ordinal, the reads `answer(op)`.
/// One recorded statement: op, pointers, numbers, floats.
type Entry = (u32, [usize; 3], [i32; 4], [f32; 4]);

struct Rec {
    log: Vec<Entry>,
    answer: fn(u32, &[i32; 4]) -> i32,
}

impl Rec {
    fn new(answer: fn(u32, &[i32; 4]) -> i32) -> Rec {
        Rec { log: Vec::new(), answer }
    }
    fn run<R>(&mut self, f: impl FnOnce(&mut Sefmx) -> R) -> R {
        let answer = self.answer;
        let log = &mut self.log;
        let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], fl: &mut [f32; 4]| {
            log.push((op, p, *i, *fl));
            let n = 0x1000 + log.len();
            let r = answer(op, i);
            if r == MAKE {
                i[0] = n as i32;
                i[1] = 0;
                return 0;
            }
            if op == EE_SCREENS_SEFMX_VIEW_RIGHT {
                fl[0] = 1023.0;
            }
            r
        };
        f(&mut x)
    }
    fn ops(&self) -> Vec<u32> {
        self.log.iter().map(|e| e.0).collect()
    }
}

/// `answer`'s mark for a making statement.
const MAKE: i32 = -77;

fn makes(op: u32, _: &[i32; 4]) -> i32 {
    match op {
        EE_SCREENS_SEFMX_NEW_SCROLL
        | EE_SCREENS_SEFMX_SCREEN_EVENT
        | EE_SCREENS_SEFMX_SEE_EVENT
        | EE_SCREENS_SEFMX_FILE_NEW
        | EE_SCREENS_SEFMX_NEW_HOT_KEY
        | EE_SCREENS_SEFMX_NEW_EXIT_ACTION => MAKE,
        _ => 0,
    }
}

#[test]
fn new_scroll_makes_one_action() {
    let mut r = Rec::new(makes);
    let out = r.run(new_scroll);
    let ops = r.ops();
    let want = vec![EE_SCREENS_SEFMX_NEW_SCROLL];
    assert_eq!(ops, want);
    assert_eq!(out, 0x1001);
}

#[test]
fn redraw_and_cargo() {
    let (mut i, mut f) = ([0; 4], [0.0; 4]);
    let mut r = Rec::new(makes);
    r.run(|x| compose(x, EE_SCREENS_SEFM_OP_REDRAW_ALL, [0; 3], &mut i, &mut f));
    assert_eq!(r.ops(), [EE_SCREENS_SEFMX_REDRAW_ALL]);
    // placed, no room: the cargo count asked
    let mut r =
        Rec::new(|op, _| (op == EE_SCREENS_SEFMX_UNIT_PLACED || op == EE_SCREENS_SEFMX_UNIT_CARGO_COUNT) as i32);
    let got = r.run(|x| compose(x, EE_SCREENS_SEFM_OP_UNIT_CARGO, [0x60, 0x50, 0], &mut i, &mut f));
    assert_eq!(got, 1);
    assert_eq!(r.ops().len(), 3);
    // not placed: nothing more
    let mut r = Rec::new(|_, _| 0);
    let got = r.run(|x| compose(x, EE_SCREENS_SEFM_OP_UNIT_CARGO, [0x60, 0x50, 0], &mut i, &mut f));
    assert_eq!((got, r.ops().len()), (0, 1));
}

#[test]
fn the_records_text_and_report() {
    // trigger 3 of 2: none
    let mut r = Rec::new(|op, _| if op == EE_SCREENS_SEFMX_SM_COUNT { 2 } else { 0 });
    let (mut i, mut f) = ([EE_SCREENS_SEFM_LIST_TRIGGERS, 3, 0, 8], [0.0; 4]);
    let got = r.run(|x| scenario_text(x, EE_SCREENS_SEFM_LIST_TRIGGERS, 3, false));
    assert_eq!(got, None);
    // the report's save: made, named, created, opened, saved (OK), closed, freed
    let mut r = Rec::new(makes);
    let got = r.run(|x| compose(x, EE_SCREENS_SEFM_OP_REPORT_SAVE, [0, 0, 0], &mut i, &mut f));
    assert_eq!(got, 0);
    assert_eq!(
        r.ops(),
        vec![
            EE_SCREENS_SEFMX_FILE_NEW,
            EE_SCREENS_SEFMX_FILE_VOLUME,
            EE_SCREENS_SEFMX_FILE_DIRECTORY,
            EE_SCREENS_SEFMX_FILE_TRIGGERS,
            EE_SCREENS_SEFMX_FILE_CREATE,
            EE_SCREENS_SEFMX_FILE_OPEN_WRITE,
            EE_SCREENS_SEFMX_SM_SAVE,
            EE_SCREENS_SEFMX_FILE_CLOSE,
            EE_SCREENS_SEFMX_FILE_DELETE,
        ]
    );
    // a failed open: no save
    let mut r = Rec::new(|op, i| if op == EE_SCREENS_SEFMX_FILE_OPEN_READ { 5 } else { makes(op, i) });
    r.run(load_triggers);
    assert!(!r.ops().contains(&EE_SCREENS_SEFMX_SM_LOAD));
    assert_eq!(r.ops().len(), 7);
}

#[test]
fn opening_uses_the_editor_camera_during_view_changes() {
    let camera = ee_sim::world::camera_targets::CameraTargets::default();
    camera.set_following(true);
    let mut r = Rec::new(makes);
    r.run(|x| {
        open_world(
            &mut |op, p, i, f| {
                match op {
                    EE_SCREENS_SEFMX_SCROLL_EDGES => assert!(!camera.free()),
                    EE_SCREENS_SEFMX_B529065 => assert!(camera.free()),
                    EE_SCREENS_SEFMX_B529066_OFF => assert!(camera.following()),
                    EE_SCREENS_SEFMX_B529068_OFF => assert!(!camera.following()),
                    _ => {}
                }
                x(op, p, i, f)
            },
            &camera,
            0,
            0,
        )
    });
    assert!(camera.free());
    assert!(!camera.following());
}

#[test]
fn close_restores_the_game_in_order() {
    let mut r = Rec::new(makes);
    let camera = ee_sim::world::camera_targets::CameraTargets::default();
    camera.set_free(true);
    r.run(|x| {
        close(
            &mut |op, p, i, f| {
                assert!(!camera.free());
                x(op, p, i, f)
            },
            &camera,
        )
    });
    assert_eq!(
        r.ops(),
        vec![
            EE_SCREENS_SEFMX_CAMERA_MODE_PREFERRED,
            EE_SCREENS_SEFMX_CAMERA_CHANGED,
            EE_SCREENS_SEFMX_CLEAR_RENDER,
            EE_SCREENS_SEFMX_PUSH_BASE_RENDER,
            EE_SCREENS_SEFMX_MOUSE_BOUNDS_WINDOW,
            EE_SCREENS_SEFMX_B529065,
        ]
    );
    assert_eq!(r.log.last().unwrap().2[0], 0);
}

#[test]
fn hot_keys() {
    let events = [0x71usize, 0x72, 0x73];
    let mut r = Rec::new(makes);
    let mut f = [0.0; 4];
    r.run(|x| hot_key(x, 0x50, 4, events));
    assert_eq!(r.log[2].1[1], 0x71);
    assert_eq!(r.log[3].1[2], 0x72);
    assert_eq!(r.log[4].1[2], 0x73);
    assert_eq!(*r.ops().last().unwrap(), EE_SCREENS_SEFMX_HOT_KEY_DELETE);
    let mut r = Rec::new(makes);
    let mut i = [1, 2, 3, (5 << 4) | 2];
    r.run(|x| compose(x, EE_SCREENS_SEFM_OP_ADD_HOT_KEY, [0x99, 0x50, 0], &mut i, &mut f));
    assert_eq!(r.log[0].2, [1, 2, 3, 5]);
}

#[test]
fn tab_creation_advances_the_borrowed_index_and_returns_the_group() {
    let mut row = 17;
    let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], _: &mut [f32; 4]| {
        if op == EE_SCREENS_SEFMX_NEW_TAB_GROUP {
            assert_eq!(p, [0, 0x50, 0]);
            assert_eq!(i[2], 17);
            i[2] += 3;
            i[0] = 0xabc;
        }
        0
    };
    let group = handle(&mut x, EditorHandle::Tab { shell: 0x50, group: 0, index: &mut row });
    assert_eq!((row, group), (20, 0xabc));
}

#[test]
fn editor_load_thread_distinguishes_event_handles_from_loaded_objects() {
    for (operation, retain, message) in [
        (EE_SCREENS_SEFM_POST_40B, EE_SCREENS_SEFMX_EVENT_REFERENCE, 0x40b),
        (EE_SCREENS_SEFM_POST_40C, EE_SCREENS_SEFMX_REFERENCE, 0x40c),
    ] {
        let mut r = Rec::new(makes);
        let mut args = [operation, 0, 0, 0];
        r.run(|x| compose(x, EE_SCREENS_SEFM_OP_LOAD_THREAD, [0, 5, 9], &mut args, &mut [0.; 4]));
        assert_eq!(r.ops(), [retain, EE_SCREENS_SEFMX_THREAD_POST]);
        assert_eq!(r.log[0].1[2], 9);
        assert_eq!(r.log[1].1, [5, 0, 9]);
        assert_eq!(r.log[1].2[0], message);
    }
}

#[test]
fn exit_question_survives_replacing_the_resource_buffer() {
    let buffer = std::sync::Mutex::new(Vec::new());
    assert!(question_text(&buffer).is_empty());
    *buffer.lock().unwrap() = b"Exit?\0trailing".to_vec();
    let question = question_text(&buffer);
    *buffer.lock().unwrap() = b"Next\0".to_vec();
    assert_eq!(question, b"Exit?");
    assert_eq!(question_text(&buffer), b"Next");
}
