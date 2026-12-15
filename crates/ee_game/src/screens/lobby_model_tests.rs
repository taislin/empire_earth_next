//! The lobby's form's model: its controls answer the lobby's ops, decoded from the host's calls, as the toolkit's
//! did.

use super::*;
use crate::screens::menus::EE_SCREENS_OP_ENTITY_INDEX;
use crate::screens::settings_form::EE_SCREENS_GAME_IS_SERVER;

/// The host's call `op` on the model: its answer, `None` for an op that is not a control's.
fn op(m: &mut LobbyControls, op: u32, a: u32, b: u32, c: u32, d: u32) -> Option<u32> {
    ControlOp::try_from((op, [a, b, c, d])).ok().map(|o| m.apply(o))
}

const TYPE: u32 = 30;
const TEAM: u32 = 62;

#[test]
fn combo_boxes_keep_lines_and_selection_as_the_toolkit() {
    let mut m = LobbyControls::default();
    for line in [&b"-"[..], b"1", b"2"] {
        m.control(TEAM).append(line);
    }
    assert_eq!(m.control(TEAM).current(), (false, 0));
    // a line out of range: nothing; in range: selected, the trigger fired (changed or not)
    op(&mut m, EE_SCREENS_OP_TRIGGER_HERE, TEAM, TRIGGER_SELECTION, 0x1a0d, 0);
    op(&mut m, EE_SCREENS_OP_COMBO_SELECT, TEAM, 7, 0, 0);
    assert!(m.fired.is_empty());
    op(&mut m, EE_SCREENS_OP_COMBO_SELECT, TEAM, 2, 0, 0);
    op(&mut m, EE_SCREENS_OP_COMBO_SELECT, TEAM, 2, 0, 0);
    assert_eq!(m.control(TEAM).current(), (true, 2));
    assert_eq!(m.fired.drain(..).collect::<Vec<_>>(), [(0x1a0d, TEAM), (0x1a0d, TEAM)]);
    // the type select: no event
    op(&mut m, EE_SCREENS_OP_LE_TYPE_SELECT, TEAM, 1, 1, 0);
    assert_eq!((m.control(TEAM).current(), m.fired.len()), ((true, 1), 0));
    // an insert before the selection keeps it on its line; a delete too; clearing loses it
    m.control(TEAM).insert(0, b"x");
    assert_eq!(m.control(TEAM).current(), (true, 2));
    op(&mut m, EE_SCREENS_OP_LE_COMBO_DELETE_LINE, TEAM, 0, 0, 0);
    assert_eq!(m.control(TEAM).current(), (true, 1));
    assert_eq!(op(&mut m, EE_SCREENS_OP_LE_COMBO_LINES, TEAM, 0, 0, 0), Some(3));
    op(&mut m, EE_SCREENS_OP_COMBO_CLEAR, TEAM, 0, 0, 0);
    assert_eq!((m.control(TEAM).current(), m.control(TEAM).lines.len()), ((false, 0), 0));
}

#[test]
fn checks_triggers_labels_and_the_drawing() {
    let mut m = LobbyControls::default();
    op(&mut m, EE_SCREENS_OP_TRIGGER, LE_FORM_LOBBY, 216, TRIGGER_CHECKED, 0x1a1e);
    op(&mut m, EE_SCREENS_OP_TRIGGER, LE_FORM_LOBBY, 216, TRIGGER_UNCHECKED, 0x1a1e);
    assert_eq!(op(&mut m, EE_SCREENS_OP_LE_HAS_TRIGGER, 216, TRIGGER_CHECKED, 0, 0), Some(1));
    assert_eq!(op(&mut m, EE_SCREENS_OP_LE_HAS_TRIGGER, 216, TRIGGER_BUTTON_UP, 0, 0), Some(0));
    op(&mut m, EE_SCREENS_OP_SET_CHECKBOX, 216, 1, 0, 0);
    assert_eq!((op(&mut m, EE_SCREENS_OP_CHECKBOX, 216, 0, 0, 0), m.fired.len()), (Some(1), 0));
    // a person's click: changed, fired; the same value again: nothing
    m.check(216, false);
    m.check(216, false);
    assert_eq!(m.fired.drain(..).collect::<Vec<_>>(), [(0x1a1e, 216)]);
    m.control(195).text = b"Large".to_vec();
    op(&mut m, EE_SCREENS_OP_SHOW, 195, 0, 0, 0);
    let label = m.control(195).clone();
    assert_eq!((label.text.as_slice(), label.shown), (&b"Large"[..], Some(false)));
    // not a control's op, not a control's text
    assert_eq!(op(&mut m, EE_SCREENS_GAME_IS_SERVER, 0, 0, 0, 0), None);
    assert_eq!(op(&mut m, EE_SCREENS_OP_ENTITY_INDEX, 0, 0, 0, 0), None);
    // the type select without its select flag: nothing
    assert_eq!(ControlOp::try_from((EE_SCREENS_OP_LE_TYPE_SELECT, [10, 0, 1, 0])), Ok(ControlOp::None));
    // a click fires the button's trigger
    op(&mut m, EE_SCREENS_OP_TRIGGER_HERE, 10, TRIGGER_BUTTON_UP, 0x1a0a, 0);
    m.click(10);
    assert_eq!(m.fired.pop_front(), Some((0x1a0a, 10)));
}

#[test]
fn the_fixture_sees_combo_boxes_and_the_option_checks() {
    let mut m = LobbyControls::default();
    m.control(TYPE).append(b"Open");
    m.pick(TYPE, 0);
    op(&mut m, EE_SCREENS_OP_TRIGGER_HERE, 177, TRIGGER_SELECTION, 0x1a12, 0);
    op(&mut m, EE_SCREENS_OP_SET_CHECKBOX, 215, 1, 0, 0);
    let (combos, checks) = m.fixture_view();
    assert_eq!(combos, [(TYPE, Some(0), vec![b"Open".to_vec()]), (177, None, vec![])]);
    assert_eq!(checks.len(), 7);
    assert!(checks.contains(&(215, true)) && checks.contains(&(216, false)));
    // a new opening starts from the table, the open event kept
    m.open_event = 0x1a25;
    m.reset();
    assert_eq!((m.controls.len(), m.open_event), (0, 0x1a25));
}

#[test]
fn the_lobbys_form_and_its_events_are_the_models() {
    for event in [
        EE_SCREENS_LE_CANCEL_LOAD,
        EE_SCREENS_LE_LOAD_SAVED_GAME,
        EE_SCREENS_LE_OPEN_LOAD_SAVED_GAME,
        EE_SCREENS_LE_LOAD_SCENARIO,
        EE_SCREENS_LE_OPEN_LOAD_SCENARIO,
    ] {
        let page = LobbyPage::for_event(event);
        assert!(!page.on_lobby(LE_FORM_EVENT));
        assert!(page.on_lobby(LE_FORM_LOBBY));
    }
    let setup = LobbyPage::for_event(EE_SCREENS_LE_ACTIVATE_SINGLE);
    assert!(setup.on_lobby(LE_FORM_EVENT));
    assert!(!setup.on_lobby(LE_FORM_LOAD) && !setup.on_lobby(12));
    assert_eq!((check_label(217), check_label(30)), (Some(30282), None));
    assert_eq!(Fire::ButtonUp.trigger(), TRIGGER_BUTTON_UP);
}
