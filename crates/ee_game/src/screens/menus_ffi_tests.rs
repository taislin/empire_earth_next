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
    m.set_backdrop(b"map.jpg", Some(picture()));
    apply(&mut m, 0, ControlCall::RemoveBackdrop);
    assert_eq!((m.combo_lines(6).len(), m.backdrop()), (3, None));
    apply(&mut m, 10, ControlCall::DisplayMode(0));
    apply(&mut m, 2, ControlCall::ListAppend(b"Scenario 1"));
    assert_eq!(apply(&mut m, 2, ControlCall::ListSelect(0)).1, Some(EE_SCREENS_CS_SELECT_SCENARIO));
    // the difficulty's selection fires the box's event; its selection read back
    assert_eq!(apply(&mut m, 6, ControlCall::ComboSelect(2)).1, Some(EE_SCREENS_CS_DIFFICULTY));
    assert_eq!(m.combo_selection(6), 2);
    assert_eq!((m.shown(6), m.shown(10)), (Some(true), Some(false)));
}

#[test]
fn the_backdrops_removal_leaves_nothing() {
    let mut m = Model::default();
    m.set_backdrop(b"map.jpg", Some(picture()));
    assert_eq!(apply(&mut m, 0, ControlCall::RemoveBackdrop).0.value(), 0);
    assert_eq!(m, Model::default());
}

#[test]
fn the_scenario_intros_controls_on_its_model() {
    // the briefing page (title, panel, tab stop, text), the scroll to its end, the map page, the buttons' group
    let mut m = Model::default();
    apply(&mut m, 8, ControlCall::SetLabel(b"Briefing"));
    apply(&mut m, 8, ControlCall::DisplayMode(1));
    apply(&mut m, 0x49, ControlCall::BackgroundVisible(true));
    apply(&mut m, 0, ControlCall::TabStop(1));
    apply(&mut m, 7, ControlCall::SetLabel(b"a\nb"));
    assert_eq!(apply(&mut m, 7, ControlCall::LabelLineCount).0.value(), 2);
    apply(&mut m, 7, ControlCall::LabelStartLine(1));
    assert_eq!((m.label(8), m.label_start_line(7), m.tab_stop()), (b"Briefing".to_vec(), 1, Some(1)));
    apply(&mut m, 7, ControlCall::LabelClear);
    apply(&mut m, 0x49, ControlCall::BackgroundVisible(false));
    apply(&mut m, 0, ControlCall::GroupEnabled(true));
    assert_eq!((m.label_line_count(7), m.background_visible(0x49), m.group_enabled(0)), (0, Some(false), Some(true)));
}
