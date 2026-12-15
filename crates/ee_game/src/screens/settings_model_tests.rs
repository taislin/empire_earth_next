//! The settings form's model: its controls behave as the toolkit's did where the form's logic relies on it.

use super::*;

/// A few of form 5's controls as their rows make them: the music quality radios (27..29, the first checked) beside a
/// label, a check box, two sliders (one with a label), a combo box with three lines and a list box.
fn model() -> SettingsControls {
    let spec = |index: u32, kind: Kind| ControlSpec { index, kind, visible: true, ..ControlSpec::default() };
    let mut m = SettingsControls::default();
    m.build(vec![
        spec(26, Kind::Other),
        ControlSpec { checked: true, events: vec![(TRIGGER_CHECKED, 0x50e)], ..spec(27, Kind::Radio) },
        ControlSpec { events: vec![(TRIGGER_CHECKED, 0x50e)], ..spec(28, Kind::Radio) },
        ControlSpec { events: vec![(TRIGGER_CHECKED, 0x50e)], ..spec(29, Kind::Radio) },
        spec(30, Kind::Other),
        ControlSpec { events: vec![(TRIGGER_CHECKED, 0x511), (TRIGGER_UNCHECKED, 0x511)], ..spec(86, Kind::Check) },
        ControlSpec { range: 100, events: vec![(TRIGGER_RANGE, 0x50c)], ..spec(25, Kind::Slider { min: 0, max: 100 }) },
        ControlSpec { range: 10, ..spec(91, Kind::Slider { min: 0, max: 20 }) },
        ControlSpec { lines: vec![b"Off".to_vec()], ..spec(92, Kind::Other) },
        ControlSpec { lines: vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()], ..spec(123, Kind::Combo) },
        spec(8, Kind::List),
    ]);
    m
}

fn fired(m: &mut SettingsControls) -> Vec<(u32, u32)> {
    m.fired.drain(..).collect()
}

#[test]
fn controls_start_as_their_rows_make_them() {
    let mut m = model();
    assert!(m.built);
    assert!(m.control(27).checked && !m.control(28).checked);
    assert_eq!((m.control(25).range, m.control(92).text.clone()), (100, b"Off".to_vec()));
    assert_eq!(m.selection(123, false), (COMBO_NO_SELECTION, 0));
    assert_eq!(m.selection(8, true), (LIST_NO_SELECTION, 0));
}

#[test]
fn a_radio_unchecks_its_checked_neighbour_and_fires() {
    let mut m = model();
    m.check_radio(29);
    assert!(!m.control(27).checked && m.control(29).checked);
    // 27's unchecked trigger has no event; 29's checked one does
    assert_eq!(fired(&mut m), [(0x50e, 29)]);
    // checking it again: nothing
    m.check_radio(29);
    assert!(m.fired.is_empty());
    // the neighbour after, not across the label at 30
    m.check_radio(28);
    assert_eq!((m.control(28).checked, m.control(29).checked), (true, false));
}

#[test]
fn a_check_box_set_fires_either_way() {
    let mut m = model();
    m.set_checked(86, true);
    m.set_checked(86, true);
    m.set_checked(86, false);
    assert_eq!(fired(&mut m), [(0x511, 86), (0x511, 86), (0x511, 86)]);
    // a person's click fires only on a change
    m.act(86, SettingsAct::Check(false));
    assert!(m.fired.is_empty());
}

#[test]
fn a_slider_clamps_labels_and_fires_on_a_change() {
    let mut m = model();
    m.set_range(25, 140);
    assert_eq!((m.control(25).range, fired(&mut m)), (100, vec![]));
    m.set_range(25, 40);
    assert_eq!((m.control(25).range, fired(&mut m)), (40, vec![(0x50c, 25)]));
    m.set_slider_label(91, 92, Some(b"Off".to_vec()));
    m.set_range(91, 7);
    assert_eq!(m.control(92).text, b"7");
    m.set_range(91, 0);
    assert_eq!(m.control(92).text, b"Off");
    // the event's entity's value
    m.entity = Some(25);
    assert_eq!(m.entity_range(), 40);
}

#[test]
fn combo_and_list_selections_as_the_toolkit() {
    let mut m = model();
    m.set_trigger(123, Trigger { kind: TRIGGER_SELECTION, event: 0x512 });
    m.pick(123, 5);
    assert!(m.fired.is_empty());
    m.pick(123, 1);
    m.pick(123, 1);
    assert_eq!((m.selection(123, false), fired(&mut m)), ((0, 1), vec![(0x512, 123), (0x512, 123)]));
    // a list's select: past the end the last line, no event; no lines: no selection to report
    m.list_select(8, 3);
    assert_eq!(m.selection(8, true), (LIST_NO_SELECTION, 3));
    m.control(8).append(b"x");
    m.control(8).append(b"y");
    m.list_select(8, 9);
    assert_eq!((m.selection(8, true), m.fired.len()), ((0, 1), 0));
    // an insert before the selection keeps it on its line; clearing loses it
    m.control(8).insert(0, b"w");
    assert_eq!(m.selection(8, true), (0, 2));
    m.clear(8);
    assert_eq!(m.selection(8, true), (LIST_NO_SELECTION, 0));
}

#[test]
fn the_fixture_sees_combos_checks_and_sliders() {
    let mut m = model();
    m.pick(123, 2);
    let view = m.fixture_view();
    assert!(view.combos.contains(&(123, Some(2), vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()])));
    assert!(view.checks.contains(&(27, true)) && view.checks.contains(&(86, false)));
    assert!(view.ranges.contains(&(25, 100)) && view.ranges.contains(&(91, 10)));
    // a button's click fires its button-up trigger
    m.set_trigger(18, Trigger { kind: TRIGGER_BUTTON_UP, event: 0x503 });
    m.act(18, SettingsAct::Click);
    assert_eq!(fired(&mut m), [(0x503, 18)]);
}

#[test]
fn row_kinds() {
    assert_eq!(kind_of(17, 1..=100), Kind::Slider { min: 1, max: 100 });
    assert_eq!((kind_of(2, 0..=0), kind_of(11, 0..=0), kind_of(4, 0..=0)), (Kind::Check, Kind::Radio, Kind::Combo));
    assert_eq!((kind_of(9, 0..=0), kind_of(15, 0..=0), kind_of(12, 0..=0)), (Kind::List, Kind::Other, Kind::Other));
}

#[test]
fn the_form_as_its_rows_and_the_port_make_it() {
    use crate::screens::settings_form::{EE_SCREENS_GS_MUSIC_QUALITY, EE_SCREENS_GS_MUSIC_VOLUME};
    let db = crate::iced_ui::ui_db::UiDb::repo();
    let mut m = SettingsControls::default();
    m.build(specs(&db, 5, &mut |id| format!("S{id}").into_bytes()));
    // the music quality radios (the first checked), their checked event; a slider's range and start
    assert_eq!((m.control(27).kind, m.control(27).checked, m.control(28).checked), (Kind::Radio, true, false));
    assert_eq!(m.control(27).triggers.get(&TRIGGER_CHECKED), Some(&EE_SCREENS_GS_MUSIC_QUALITY));
    assert_eq!((m.control(49).kind, m.control(49).range), (Kind::Slider { min: 150, max: 600 }, 200));
    assert_eq!(m.control(25).triggers.get(&TRIGGER_RANGE), Some(&EE_SCREENS_GS_MUSIC_VOLUME));
    // hidden rows, start checks
    assert!(!m.control(12).visible && m.control(13).checked);
    // the port's controls: a combo's lines are its strings, a slider and a check box copy their templates
    assert_eq!(m.control(112).lines, [b"S33110".to_vec(), b"S33111".to_vec()]);
    assert_eq!((m.control(111).lines.len(), m.control(123).lines.len()), (3, 6));
    assert_eq!((m.control(120).kind, m.control(120).range), (Kind::Slider { min: 0, max: 100 }, 100));
    assert_eq!((m.control(122).kind, m.control(122).checked), (Kind::Check, true));
    assert_eq!(m.control(119).text, b"S33147");
    assert!(m.control(120).triggers.is_empty());
    assert_eq!(m.music, FORM_MUSIC);
}
