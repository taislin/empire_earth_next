//! The builder's forms' model: [`form_op`] answers the builder's host ops on the four forms as their controls did.

use super::*;

fn op(m: &mut CivBuilderForms, op: u32, p: usize, a: i64, b: i64, c: i64, text: &[u8]) -> (Option<FormOp>, Vec<u8>) {
    let mut out = EeScreensCbOut::default();
    let r = form_op(m, Some(FORM_NAME), op, p, a, b, c, text, &mut out);
    (r, out.text)
}

fn answer(r: (Option<FormOp>, Vec<u8>)) -> i64 {
    match r.0 {
        Some(FormOp::Answer(v)) => v,
        other => panic!("not an answer: {other:?}"),
    }
}

#[test]
fn the_forms_start_as_their_table_rows() {
    let m = CivBuilderForms::default();
    assert!(!m.is_shown(FORM_BUILDER, 197) && m.is_shown(FORM_BUILDER, CTL_ACCEPT));
    assert!(m.available.upgrades_only && m.bought.sort && !m.available.tabable);
    assert_eq!(m.music, b"none");
}

#[test]
fn other_forms_and_other_ops_are_not_the_models() {
    let mut m = CivBuilderForms::default();
    assert_eq!(op(&mut m, EE_SCREENS_CBW_FORM_EXISTS, 0, 11, 0, 0, b"").0, None);
    assert_eq!(op(&mut m, EE_SCREENS_CBW_PUSH, 0, 11, 0, 0, b"").0, None);
    assert_eq!(op(&mut m, EE_SCREENS_CBW_STRING, 0, 7, 0, 0, b"").0, None);
    assert_eq!(op(&mut m, EE_SCREENS_CBW_CLOSE_FORM, 0, 0, 0, 0, b"").0, None);
    // a list op on another list (a toolkit list's address)
    assert_eq!(op(&mut m, EE_SCREENS_CBW_L_COUNT, 0x1000_0000, 0, 0, 0, b"").0, None);
}

#[test]
fn choice_timer_checks_and_pushes_the_choice_without_registering_builder_events() {
    let mut m = CivBuilderForms::default();
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_CURRENT_IS, 0, FORM_CHOICE, 0, 0, b"")), 0);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_FORM_EVENTS, 0, FORM_CHOICE, 0x2301, 0x2302, b"")), 0);
    assert!(m.events.is_empty());
    assert_eq!(op(&mut m, EE_SCREENS_CBW_PUSH, 0, FORM_CHOICE, 0, 0, b"").0, Some(FormOp::PushChoice));
    let mut out = EeScreensCbOut::default();
    let current = form_op(&mut m, Some(FORM_CHOICE), EE_SCREENS_CBW_CURRENT_IS, 0, FORM_CHOICE, 0, 0, b"", &mut out);
    assert_eq!(current, Some(FormOp::Answer(1)));
}

#[test]
fn labels_edits_and_display_modes() {
    let mut m = CivBuilderForms::default();
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_SET_LABEL_TEXT, 0, FORM_BUILDER, CTL_NAME_TITLE, 0, b"Greeks")), 0);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_SET_LABEL_NUMBER, 0, FORM_BUILDER, CTL_POINTS_LEFT, -5, b"")), 0);
    assert_eq!(op(&mut m, EE_SCREENS_CBW_LABEL_TEXT, 0, FORM_BUILDER, CTL_NAME_TITLE, 0, b"").1, b"Greeks");
    assert_eq!(m.text(FORM_BUILDER, CTL_POINTS_LEFT), b"-5");
    // not a label, not an edit box: 3, as the toolkit's casts failed
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_SET_LABEL_TEXT, 0, FORM_BUILDER, 203, 0, b"x")), 3);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_EDIT_TEXT, 0, FORM_SAVE, CTL_SAVE_LIST, 0, b"")), 3);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_SET_EDIT_TEXT, 0, FORM_NAME, CTL_NEW_NAME, 0, b"Mine")), 0);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_EDIT_SELECT, 0, FORM_NAME, CTL_NEW_NAME, 0, b"")), 0);
    assert_eq!(
        (op(&mut m, EE_SCREENS_CBW_EDIT_TEXT, 0, FORM_NAME, CTL_NEW_NAME, 0, b"").1, m.focus),
        (b"Mine".to_vec(), Some((FORM_NAME, CTL_NEW_NAME)))
    );
    // by id and by the table's index (the open event's buttons: 17 the accept button, 2 load)
    answer(op(&mut m, EE_SCREENS_CBW_DISPLAY, 0, FORM_BUILDER, CTL_POINTS_LEFT, 0, b""));
    answer(op(&mut m, EE_SCREENS_CBW_DISPLAY_INDEX, 0, FORM_BUILDER, 17, 0, b""));
    answer(op(&mut m, EE_SCREENS_CBW_DISPLAY_INDEX, 0, FORM_BUILDER, 1, 1, b""));
    assert!(!m.is_shown(FORM_BUILDER, CTL_POINTS_LEFT) && !m.is_shown(FORM_BUILDER, CTL_ACCEPT));
    assert!(m.is_shown(FORM_BUILDER, 197));
}

#[test]
fn the_forms_by_id_their_lists_pushes_and_events() {
    let mut m = CivBuilderForms::default();
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_FORM_EXISTS, 0, FORM_LOAD, 0, 0, b"")), 1);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_LIST, 0, FORM_BUILDER, LIST_BOUGHT, 0, b"")), LIST_BOUGHT);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_LIST, 0, FORM_SAVE, CTL_SAVE_LIST, 0, b"")), 0);
    assert_eq!(op(&mut m, EE_SCREENS_CBW_PUSH, 0, FORM_SAVE, 0, 0, b"").0, Some(FormOp::Push(FORM_SAVE)));
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_CURRENT_IS, 0, FORM_NAME, 0, 0, b"")), 1);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_CURRENT_IS, 0, FORM_BUILDER, 0, 0, b"")), 0);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_FORM_EVENTS, 0, FORM_BUILDER, 0x725, 0x713, b"")), 0);
    assert_eq!(m.events.get(&FORM_BUILDER), Some(&(0x725, 0x713)));
    // the event's form is its id: the question's data, the reset's form
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_IS_FORM, FORM_LOAD as usize, FORM_LOAD, 0, 0, b"")), 1);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_IS_FORM, FORM_SAVE as usize, FORM_LOAD, 0, 0, b"")), 0);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_FORM_ID, FORM_BUILDER as usize, 0, 0, 0, b"")), FORM_BUILDER);
    // the upgrade lists' ops on their ids
    answer(op(&mut m, EE_SCREENS_CBW_L_APPEND, LIST_AVAILABLE as usize, 0, 0, 0, b"a/b/c/1/2/3/4"));
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_L_COUNT, LIST_AVAILABLE as usize, 0, 0, 0, b"")), 1);
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_L_COUNT, LIST_BOUGHT as usize, 0, 0, 0, b"")), 0);
}

#[test]
fn the_file_lists() {
    let mut m = CivBuilderForms::default();
    assert_eq!(
        op(&mut m, EE_SCREENS_CBW_FILE_LIST_FILL, 0, FORM_LOAD, CTL_LOAD_LIST, 0, b"").0,
        Some(FormOp::Fill(FORM_LOAD))
    );
    m.load_files.lines = civilization_file_lines(
        [&b"zulus.civ"[..], b"Aztecs.civ", b"notes.txt", b"b.civ", b".civ", b"ab"].iter().map(|n| n.to_vec()).collect(),
    );
    let names: Vec<&[u8]> = m.load_files.lines.iter().map(Vec::as_slice).collect();
    assert_eq!(names, [&b""[..], b"Aztecs", b"b", b"zulus"]);
    // no selection yet: the selection's error; then by the manager's form (p 0) or the event's (p the form)
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_FILE_SELECTION, 0, FORM_LOAD, CTL_LOAD_LIST, 0, b"")), 0xd);
    m.load_files.select(2, false);
    let mut out = EeScreensCbOut::default();
    let r =
        form_op(&mut m, None, EE_SCREENS_CBW_FILE_SELECTION, FORM_LOAD as usize, 0, CTL_LOAD_LIST, 0, b"", &mut out);
    assert_eq!((r, out.values), (Some(FormOp::Answer(0)), vec![2]));
    assert_eq!(op(&mut m, EE_SCREENS_CBW_FILE_LINE, 0, FORM_LOAD, CTL_LOAD_LIST, 2, b"").1, b"b");
    // a form without that list
    assert_eq!(answer(op(&mut m, EE_SCREENS_CBW_FILE_SELECTION, 0, FORM_NAME, CTL_LOAD_LIST, 0, b"")), -1);
    assert_eq!(
        op(&mut m, EE_SCREENS_CBW_FILE_DELETE, 0, FORM_SAVE, CTL_SAVE_LIST, 0, b"").0,
        Some(FormOp::Delete(FORM_SAVE))
    );
}
