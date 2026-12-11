use super::*;
use crate::iced_ui::nav::Model;
use crate::screens::scenario_screens::{EE_SCREENS_CS_DIFFICULTY, EE_SCREENS_CS_SELECT_SCENARIO};

fn picture() -> crate::iced_ui::theme::MapBackdrop {
    crate::iced_ui::theme::MapBackdrop { handle: crate::iced_ui::theme::synthetic_background(9), width: 2, height: 2 }
}

#[test]
fn the_campaign_scenario_screens_controls_on_its_model() {
    // the open's triggers, then refresh's difficulty box, progress line and backdrop, as the toolkit took them
    let mut m = Model::default();
    apply(&mut m, 2, ControlCall::SetSelectionEvent(EE_SCREENS_CS_SELECT_SCENARIO));
    apply(&mut m, 6, ControlCall::SetSelectionEvent(EE_SCREENS_CS_DIFFICULTY));
    assert_eq!(apply(&mut m, 6, ControlCall::DisplayMode(1)).1, None);
    apply(&mut m, 6, ControlCall::ComboClear);
    for line in [b"Easy".as_slice(), b"Medium", b"Hard"] {
        apply(&mut m, 6, ControlCall::ComboAppend(line));
    }
    m.set_backdrop(Some(picture()));
    apply(&mut m, 0, ControlCall::RemoveBackdrop);
    assert_eq!((m.combo_lines(6).len(), m.backdrop()), (3, None));
    apply(&mut m, 10, ControlCall::DisplayMode(0));
    apply(&mut m, 2, ControlCall::ListAppend(b"Scenario 1"));
    assert_eq!(apply(&mut m, 2, ControlCall::ListSelect(0)).1, Some(EE_SCREENS_CS_SELECT_SCENARIO));
    // the difficulty's selection fires the box's event; its selection read back
    assert_eq!(apply(&mut m, 6, ControlCall::ComboSelect(2)).1, Some(EE_SCREENS_CS_DIFFICULTY));
    assert_eq!(apply(&mut m, 6, ControlCall::ComboSelection).0.value(), 2);
    assert_eq!((m.shown(6), m.shown(10)), (Some(true), Some(false)));
}

#[test]
fn the_backdrops_removal_leaves_nothing() {
    let mut m = Model::default();
    m.set_backdrop(Some(picture()));
    assert_eq!(apply(&mut m, 0, ControlCall::RemoveBackdrop).0.value(), 0);
    assert_eq!(m, Model::default());
}
