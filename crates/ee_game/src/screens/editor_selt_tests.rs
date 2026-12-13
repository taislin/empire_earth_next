use super::*;
use std::collections::HashMap;

/// A recording host: every statement's op and integers in order, the answers by op (0 otherwise), the texts posted.
#[derive(Default)]
struct Rec {
    ops: Vec<(u32, [usize; 2], [i64; 2])>,
    answers: HashMap<u32, Vec<i64>>,
    texts: Vec<(u32, Vec<u8>)>,
    out_text: Vec<u8>,
    jobs: Vec<(Localization, bool)>,
    classes: Vec<i32>,
    class: PlacementClass,
}

impl Rec {
    fn answer(&mut self, op: u32, values: &[i64]) {
        self.answers.insert(op, values.iter().rev().copied().collect());
    }
    fn run(&mut self, f: impl FnOnce(&mut Seltx)) {
        let mut x = |op: u32, p: [usize; 2], a: [i64; 2], transfer: Transfer<'_>| -> i64 {
            self.ops.push((op, p, a));
            match transfer {
                Transfer::Class(class) => *class = self.class,
                Transfer::Terrain(media) => media.classes = self.classes.clone().into_boxed_slice(),
                Transfer::Localization(job, prompt) => {
                    self.jobs.push((job, prompt.is_some()));
                    if let Some(text) = prompt {
                        self.texts.push((op, text.to_vec()));
                    }
                }
                Transfer::Text(text) => self.texts.push((op, text.to_vec())),
                Transfer::Output(out) => out.clone_from(&self.out_text),
                Transfer::Line(line) if !self.out_text.is_empty() => {
                    let n = (line.len() - 1).min(self.out_text.len());
                    line[..n].copy_from_slice(&self.out_text[..n]);
                    line[n] = 0;
                    return 1;
                }
                _ => {}
            }
            match self.answers.get_mut(&op) {
                Some(v) if v.len() > 1 => v.pop().unwrap(),
                Some(v) => v.first().copied().unwrap_or(0),
                None => 0,
            }
        };
        f(&mut x);
    }
    fn names(&self) -> Vec<u32> {
        self.ops.iter().map(|o| o.0).collect()
    }
}

#[test]
fn reads_complete_error_text_in_one_host_call() {
    let text = "échec\0エラー".repeat(80).into_bytes();
    let mut r = Rec { out_text: text.clone(), ..Rec::default() };
    r.run(|x| assert_eq!(read_text(x, EE_SCREENS_SELTX_ERROR, 0, 0, 3), text));
    assert_eq!(r.ops, [(EE_SCREENS_SELTX_ERROR, [0, 0], [3, 0])]);
}

#[test]
fn c_format_is_sprintf_s() {
    use EeScreensSeltArg::*;
    assert_eq!(
        c_format(b"Loading (%s), for Player (%d)", &[Text(b"Archer"), Number(3)]),
        b"Loading (Archer), for Player (3)"
    );
    assert_eq!(c_format(b"%ld%%-%u %x", &[Number(-2), Number(-1)]), b"-2%-4294967295 %x");
    assert_eq!(c_format(b"no args %s", &[]), b"no args ");
    assert_eq!(c_format(b"tail %", &[]), b"tail %");
}

#[test]
fn header_version_reads_the_braces() {
    assert_eq!(header_version(b"{Version_1}\n"), Some(1));
    assert_eq!(header_version(b"junk {Version_12}x"), Some(12));
    assert_eq!(header_version(b"{Version_-1}"), Some(u32::MAX));
    assert_eq!(header_version(b"{Version_1"), None);
    assert_eq!(header_version(b"Version_1}"), None);
}

#[test]
fn quit_cancels_late_barriers_and_releases_unprocessed_references() {
    for stop in [MSG_QUIT, MSG_START_TEST, MSG_START_TEST2] {
        let inbox = Inbox::new();
        let t = inbox.id();
        for (id, first) in [(stop, 0), (MSG_POST_EVENT, 41), (MSG_SHOW_LOADED, 42)] {
            queue::send(t, Command::Post { id, first, second: 0 }).unwrap();
        }
        let (reply, wait) = std::sync::mpsc::channel();
        queue::send(t, Command::Barrier(reply)).unwrap();
        let mut r = Rec::default();
        r.run(|x| main(x, inbox));
        assert!(r.ops.ends_with(&[
            (EE_SCREENS_SELTX_RELEASE_EVENT, [t, 41], [0; 2]),
            (EE_SCREENS_SELTX_DEREFERENCE, [t, 42], [0; 2]),
        ]));
        assert!(!r.names().contains(&EE_SCREENS_SELTX_POST_EVENT));
        assert!(!r.names().contains(&EE_SCREENS_SELTX_SHOW_LOADED));
        assert_eq!(wait.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
    }
}

#[test]
fn worker_preserves_precision_checks_for_each_message_and_acknowledges_barriers() {
    let mut r = Rec::default();
    let inbox = Inbox::new();
    let (reply, wait) = std::sync::mpsc::channel();
    queue::send(inbox.id(), Command::Barrier(reply)).unwrap();
    queue::send(inbox.id(), Command::Post { id: MSG_QUIT, first: 0, second: 0 }).unwrap();
    r.answer(EE_SCREENS_SELTX_R_FP_IS53, &[0, 1]);
    r.answer(EE_SCREENS_SELTX_R_FP_ROUNDING, &[0, 2]);
    r.run(|x| main(x, inbox));
    assert_eq!(wait.try_recv(), Ok(()));
    use EE_SCREENS_SELTX_R_FP_SET53 as SET53;
    assert_eq!(
        r.names(),
        [
            SET53,
            EE_SCREENS_SELTX_R_FP_IS53,
            SET53,
            EE_SCREENS_SELTX_R_FP_ROUNDING,
            EE_SCREENS_SELTX_R_SLEEP,
            EE_SCREENS_SELTX_R_FP_IS53,
            EE_SCREENS_SELTX_R_FP_ROUNDING,
            EE_SCREENS_SELTX_R_FP_ROUND0,
            EE_SCREENS_SELTX_LEAVE_EDITOR,
            EE_SCREENS_SELTX_R_SLEEP,
        ]
    );
}

#[test]
fn the_messages_dispatch() {
    let mut r = Rec::default();
    r.run(|x| {
        handle_message(x, 1, 0x401, 0, 0);
        handle_message(x, 1, 0x40b, 44, 0);
        handle_message(x, 1, 0x40c, 45, 0);
        handle_message(x, 1, 0x404, 0, 0);
        handle_message(x, 1, 0x405, 0, 0);
        handle_message(x, 1, 0x999, 0, 0);
    });
    assert_eq!(
        r.names(),
        [
            EE_SCREENS_SELTX_LEAVE_EDITOR,
            EE_SCREENS_SELTX_POST_EVENT,
            EE_SCREENS_SELTX_RELEASE_EVENT,
            EE_SCREENS_SELTX_SHOW_LOADED,
            EE_SCREENS_SELTX_DEREFERENCE,
            EE_SCREENS_SELTX_START_TEST,
            EE_SCREENS_SELTX_START_TEST2,
        ]
    );
    assert_eq!(r.ops[2].1[1], 44);
    assert_eq!(r.ops[4].1[1], 45);
}

#[test]
fn handle_406_posts_the_epochs() {
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SELTX_PLAYER, &[77]);
    r.run(|x| handle_message(x, 1, 0x406, 2, 2));
    assert_eq!(
        r.names(),
        [
            EE_SCREENS_SELTX_READ_LOCK,
            EE_SCREENS_SELTX_PLAYER,
            EE_SCREENS_SELTX_READ_UNLOCK,
            EE_SCREENS_SELTX_POST_TEXT,
            EE_SCREENS_SELTX_LOAD_ALL_MEDIA,
            EE_SCREENS_SELTX_POST_TEXT,
            EE_SCREENS_SELTX_TECH_LOAD_MEDIA,
            EE_SCREENS_SELTX_POST_TEXT,
            EE_SCREENS_SELTX_TECH_LOAD_MEDIA,
            EE_SCREENS_SELTX_POST_TEXT
        ]
    );
    assert_eq!(r.ops[1].2[0], 2);
    assert_eq!(r.ops[6].1[1], 77);
    assert_eq!((r.ops[6].2[0], r.ops[8].2[0]), (0, 1));
    // the format "Loading %s Epoch , for Player (%d)" with the epochs' titles, then an explicit clear
    let format = resource_string(EE_SCREENS_SELTX_IDS_LOADING_EPOCH_FOR_PLAYER).unwrap();
    assert!(format.windows(2).any(|w| w == b"%s"));
    assert_eq!(r.texts.len(), 4);
    assert!(r.texts[..3].iter().all(|t| t.0 == EE_SCREENS_SELTX_POST_TEXT && t.1.ends_with(b"(2)")));
    assert_eq!(r.texts[3], (EE_SCREENS_SELTX_POST_TEXT, Vec::new()));
}

#[test]
fn handle_408_loads_and_unloads_the_terrain_s_classes() {
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SELTX_PLAYER, &[10]);
    r.answer(EE_SCREENS_SELTX_TERRAIN, &[20]);
    r.answer(EE_SCREENS_SELTX_MAP_EXISTS, &[1]);
    r.classes = vec![5, 6, 5, 7];
    r.answer(EE_SCREENS_SELTX_CLASS, &[30, 0, 30, 31]);
    r.run(|x| handle_message(x, 1, 0x408, 3, 0));
    let n = r.names();
    assert_eq!(n[..3], [EE_SCREENS_SELTX_PLAYER, EE_SCREENS_SELTX_TERRAIN, EE_SCREENS_SELTX_MAP_EXISTS]);
    let loaded: Vec<_> = r.ops.iter().filter(|o| o.0 == EE_SCREENS_SELTX_SET_CLASS_MEDIA).map(|o| o.2[0]).collect();
    assert_eq!(loaded, [5, 5, 7]);
    assert!(n.contains(&EE_SCREENS_SELTX_TERRAIN_LOAD));
    assert!(n.contains(&EE_SCREENS_SELTX_SET_CLASS_MEDIA) && n.contains(&EE_SCREENS_SELTX_LOAD_CLASS_BUTTONS));
    assert_eq!(*n.last().unwrap(), EE_SCREENS_SELTX_POST_TEXT);
    let mut r2 = Rec::default();
    r2.answer(EE_SCREENS_SELTX_TERRAIN, &[20]);
    r2.answer(EE_SCREENS_SELTX_MAP_EXISTS, &[1]);
    r2.classes = vec![5];
    r2.answer(EE_SCREENS_SELTX_CLASS, &[0]);
    r2.run(|x| handle_message(x, 1, 0x409, 3, 0));
    let n = r2.names();
    assert!(n.contains(&EE_SCREENS_SELTX_TERRAIN_UNLOAD) && !n.contains(&EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA));
    assert!(!n.contains(&EE_SCREENS_SELTX_POST_TEXT));
    // no terrain: nothing past the reads
    let mut r3 = Rec::default();
    r3.run(|x| handle_message(x, 1, 0x408, 3, 0));
    assert_eq!(r3.names(), [EE_SCREENS_SELTX_PLAYER, EE_SCREENS_SELTX_TERRAIN]);
}

#[test]
fn handle_402_makes_the_ghost() {
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SELTX_CLASS, &[30]);
    r.answer(EE_SCREENS_SELTX_PLAYER, &[10]);
    r.class.unit_type = 12;
    r.run(|x| handle_message(x, 1, 0x402, 4, 1));
    let n = r.names();
    let ghost = n.iter().position(|&o| o == EE_SCREENS_SELTX_GHOST).unwrap();
    assert_eq!(r.ops[ghost].2, [12, 1]);
    assert_eq!(r.ops[ghost].1, [1, 10]);
    assert_eq!(n[ghost + 1], EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA);
    r.class.land_building = true;
    r.run(|x| handle_message(x, 1, 0x402, 4, 1));
    let second = r.ops.iter().rev().find(|op| op.0 == EE_SCREENS_SELTX_GHOST).unwrap();
    assert_eq!(second.2, [12, 0]);
    // a missing class: nothing after the unlock
    let mut r2 = Rec::default();
    r2.run(|x| handle_message(x, 1, 0x402, 4, 1));
    assert_eq!(*r2.names().last().unwrap(), EE_SCREENS_SELTX_READ_UNLOCK);
}

#[test]
fn handle_403_and_407() {
    let mut r = Rec::default();
    r.run(|x| {
        handle_message(x, 1, 0x403, 2, 1);
        handle_message(x, 1, 0x407, 2, 3);
    });
    let n = r.names();
    assert_eq!(
        n[..8],
        [
            EE_SCREENS_SELTX_WRITE_LOCK,
            EE_SCREENS_SELTX_PLAYER,
            EE_SCREENS_SELTX_RELOAD_TECH,
            EE_SCREENS_SELTX_FLUSH_PLACEMENTS,
            EE_SCREENS_SELTX_ADD_PENDING,
            EE_SCREENS_SELTX_REMOVE_KILLED,
            EE_SCREENS_SELTX_RELEASE_PENDING,
            EE_SCREENS_SELTX_WRITE_UNLOCK
        ]
    );
    assert_eq!(r.ops[2].2[0], 1);
    assert_eq!(n.iter().filter(|&&o| o == EE_SCREENS_SELTX_TECH_UNLOAD_MEDIA).count(), 3);
}

#[test]
fn export_reports_success_or_error() {
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SELTX_WRITE_HEADER, &[14]);
    r.answer(EE_SCREENS_SELTX_NAME_CHANGED, &[1]);
    r.run(|x| export(x, 3));
    assert_eq!(
        r.names(),
        [
            EE_SCREENS_SELTX_FOPEN_W,
            EE_SCREENS_SELTX_REFRESH_GROUP,
            EE_SCREENS_SELTX_WRITE_HEADER,
            EE_SCREENS_SELTX_EXPORT_TEXT,
            EE_SCREENS_SELTX_NAME_CHANGED,
            EE_SCREENS_SELTX_SET_EXPORT_NAME,
            EE_SCREENS_SELTX_MESSAGE,
            EE_SCREENS_SELTX_CLOSE
        ]
    );
    let ok = resource_string(EE_SCREENS_SELTX_IDS_FILE_EXPORTED_SUCCESSFULLY).unwrap();
    let changed = resource_string(EE_SCREENS_SELTX_IDS_EXPORTED_FILE_NAME_HAS_CHANGED).unwrap();
    assert_eq!(r.texts[0].1, [ok, b"\n", changed].concat());
    // A failed header closes the open stream and skips the body.
    let mut r = Rec::default();
    r.run(|x| export(x, 3));
    assert!(r.names().ends_with(&[EE_SCREENS_SELTX_WRITE_HEADER, EE_SCREENS_SELTX_CLOSE, EE_SCREENS_SELTX_MESSAGE]));
    assert!(!r.names().contains(&EE_SCREENS_SELTX_EXPORT_TEXT));
    // a failed open: the file error, no close
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SELTX_FOPEN_W, &[3]);
    r.run(|x| export(x, 3));
    assert_eq!(r.names(), [EE_SCREENS_SELTX_FOPEN_W, EE_SCREENS_SELTX_MESSAGE]);
    assert_eq!(r.texts[0].1, resource_string(EE_SCREENS_SELTX_IDS_FILE_ERROR).unwrap());
}

#[test]
fn the_events_build_the_spec() {
    // no name: the message, the spec freed
    let mut r = Rec::default();
    r.answer(EE_SCREENS_SELTX_SPEC_NEW, &[60]);
    r.run(|x| assert_eq!(export_event(x, 9), 0));
    assert_eq!(
        r.names(),
        [
            EE_SCREENS_SELTX_SPEC_NEW,
            EE_SCREENS_SELTX_R_EDIT_TEXT,
            EE_SCREENS_SELTX_FORM_MESSAGE,
            EE_SCREENS_SELTX_SPEC_DELETE
        ]
    );
    // a new file: posted at once
    let mut r = Rec { out_text: b"camp".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_SPEC_NEW, &[60]);
    r.answer(EE_SCREENS_SELTX_FOPEN_R, &[5]);
    r.run(|x| assert_eq!(export_event(x, 9), 5));
    assert_eq!(r.ops[1], (EE_SCREENS_SELTX_R_EDIT_TEXT, [9, 0], [EE_SCREENS_SELTX_LOCALIZATION_EDIT, 0]));
    assert_eq!(
        r.names(),
        [
            EE_SCREENS_SELTX_SPEC_NEW,
            EE_SCREENS_SELTX_R_EDIT_TEXT,
            EE_SCREENS_SELTX_SPEC_VOLUME,
            EE_SCREENS_SELTX_SPEC_DIRECTORY,
            EE_SCREENS_SELTX_SPEC_FILE,
            EE_SCREENS_SELTX_FOPEN_R,
            EE_SCREENS_SELTX_LOCALIZATION,
            EE_SCREENS_SELTX_SPEC_DELETE
        ]
    );
    assert_eq!(r.texts[0].1, b"camp.lcl");
    assert_eq!(r.jobs, [(Localization::Export(b"camp.lcl".to_vec()), false)]);
    assert_eq!(r.ops[7].1[1], 60);
    // the import of an existing file: the question carrying the info, then the close
    let mut r = Rec { out_text: b"camp".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_SPEC_NEW, &[60]);
    r.run(|x| assert_eq!(import_event(x, 9), 0));
    let n = r.names();
    let q = n.iter().position(|&o| o == EE_SCREENS_SELTX_LOCALIZATION).unwrap();
    assert_eq!(r.jobs, [(Localization::Import { file: b"camp.lcl".to_vec(), validate: true }, true)]);
    assert_eq!(n[q + 1..], [EE_SCREENS_SELTX_CLOSE, EE_SCREENS_SELTX_SPEC_DELETE]);
}

#[test]
fn import_checks_the_version() {
    // a good header, a validation run with errors: the question with the error list
    let mut r = Rec { out_text: b"{Version_1}\n".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_FGETS, &[1]);
    r.answer(EE_SCREENS_SELTX_TEXT_VERSION, &[1]);
    r.answer(EE_SCREENS_SELTX_IMPORT_TEXT, &[1]);
    r.answer(EE_SCREENS_SELTX_ERROR_COUNT, &[1]);
    r.run(|x| import(x, 50, b"camp.lcl", true));
    let n = r.names();
    assert_eq!(n[..2], [EE_SCREENS_SELTX_FOPEN_R, EE_SCREENS_SELTX_FGETS]);
    let q = n.iter().position(|&o| o == EE_SCREENS_SELTX_LOCALIZATION).unwrap();
    assert_eq!(r.jobs, [(Localization::Import { file: b"camp.lcl".to_vec(), validate: false }, true)]);
    assert_eq!(n[q + 1..], [EE_SCREENS_SELTX_RESUME_GROUP, EE_SCREENS_SELTX_CLOSE]);
    let head = resource_string(EE_SCREENS_SELTX_IDS_FOLLOWING_ERRORS_OCCURRED_WHILE_IMPORTING).unwrap();
    assert_eq!(r.texts[0].1, [head, b"\n\n{Version_1}\n\n\n"].concat());
    // a newer version: the invalid version message after the close
    let mut r = Rec { out_text: b"{Version_2}".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_FGETS, &[1]);
    r.answer(EE_SCREENS_SELTX_TEXT_VERSION, &[1]);
    r.run(|x| import(x, 50, b"camp.lcl", true));
    let n = r.names();
    assert_eq!(n[n.len() - 2..], [EE_SCREENS_SELTX_CLOSE, EE_SCREENS_SELTX_MESSAGE]);
    assert_eq!(r.texts[0].1, resource_string(EE_SCREENS_SELTX_IDS_LCL_FILE_HAS_INVALID_VERSION).unwrap());
    // a success
    let mut r = Rec { out_text: b"{Version_1}".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_FGETS, &[1]);
    r.answer(EE_SCREENS_SELTX_TEXT_VERSION, &[1]);
    r.run(|x| import(x, 50, b"camp.lcl", true));
    assert_eq!(r.texts[0].1, resource_string(EE_SCREENS_SELTX_IDS_FILE_IMPORTED_SUCCESSFULLY).unwrap());
}

#[test]
fn overwrite_uses_original_filename_and_a_fresh_file_after_confirmation() {
    let mut r = Rec { out_text: b"first".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_SPEC_NEW, &[60]);
    r.run(|x| {
        export_event(x, 9);
    });
    let (job, prompted) = r.jobs.pop().unwrap();
    assert!(prompted);
    assert_eq!(r.names().last(), Some(&EE_SCREENS_SELTX_SPEC_DELETE));
    let mut r = Rec { out_text: b"changed".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_SPEC_NEW, &[61]);
    r.answer(EE_SCREENS_SELTX_WRITE_HEADER, &[14]);
    r.run(|x| job.run(x));
    assert_eq!(r.texts[0], (EE_SCREENS_SELTX_SPEC_FILE, b"first.lcl".to_vec()));
    assert_eq!(r.ops.last(), Some(&(EE_SCREENS_SELTX_SPEC_DELETE, [0, 61], [0; 2])));
}

#[test]
fn import_retry_skips_validation_and_does_not_offer_another_retry() {
    let mut r = Rec { out_text: b"{Version_1}".to_vec(), ..Rec::default() };
    r.answer(EE_SCREENS_SELTX_SPEC_NEW, &[60]);
    r.answer(EE_SCREENS_SELTX_TEXT_VERSION, &[1]);
    r.answer(EE_SCREENS_SELTX_IMPORT_TEXT, &[1]);
    let job = Localization::Import { file: b"first.lcl".to_vec(), validate: false };
    r.run(|x| job.run(x));
    assert!(r.jobs.is_empty());
    assert!(r.ops.contains(&(EE_SCREENS_SELTX_IMPORT_TEXT, [0, 60], [1, 0])));
    assert!(r.names().ends_with(&[EE_SCREENS_SELTX_CLOSE, EE_SCREENS_SELTX_SPEC_DELETE]));
}

#[test]
fn land_building_reads_the_category_dispatch_table_and_rejects_missing_categories() {
    use ee_sim::units::cls_dispatch::{EE_UNITS_BODY_IS_LAND_BUILDING, EE_UNIT_CLASS_BODIES};
    for (category, body) in EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_IS_LAND_BUILDING].iter().enumerate() {
        assert_eq!(is_land_building(category as u32), *body == 1 || *body == 3);
    }
    assert!(!is_land_building(u32::MAX));
}
