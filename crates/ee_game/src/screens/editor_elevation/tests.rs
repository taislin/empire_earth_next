use super::*;
#[test]
fn elevation_rows_match_the_scripted_editor_form() {
    use crate::sim_driver::sed_digest::elevation_control;
    let golden =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/sim_editor/expected.txt")).unwrap();
    let mut lines = golden.lines().skip_while(|l| !l.starts_with("  c39 UIRadioButton id=0x96 "));
    let mut state = ElevationState::default();
    state.select(ElevationTool::CliffPaths);
    for (offset, row) in ElevationRow::ALL.into_iter().enumerate() {
        let text = row.text(state, |id| {
            match id {
                30465 => "Paint Hills",
                30466 => "Paint Cliffs",
                30467 => "Paint Cliff Paths",
                20018 => "Terrain",
                20019 => "Elevation",
                _ => panic!("unexpected string {id}"),
            }
            .to_owned()
        });
        let index = 39 + offset as u32;
        assert_eq!(ElevationRow::at(39, index), Some(row));
        assert_eq!(ElevationRow::from_id(row.id()), Some(row));
        assert_eq!(elevation_control(index, row, "2d", state, &text), lines.next().unwrap());
    }
}

#[test]
fn hidden_label_keeps_the_last_edit() {
    let mut state = ElevationState::default();
    state.set_position(ElevationTool::Hills, 23);
    state.select(ElevationTool::CliffPaths);
    assert_eq!(state.label(), 17);
    state.set_position(ElevationTool::Cliffs, 3);
    assert_eq!(state.label(), 28);
    state.select(ElevationTool::Hills);
    assert_eq!(state.label(), 17);
}

#[test]
fn elevation_tools_keep_separate_ranges_and_hide_both_for_paths() {
    let mut state = ElevationState::default();
    assert_eq!(state.label(), 0);
    assert_eq!(state.thumb(), [297, 678, 316, 697]);
    state.drag(0x9d, 670);
    assert_eq!((state.value(), state.label()), (32, 8));
    state.select(ElevationTool::from_radio(0x97).unwrap());
    assert_eq!((state.value(), state.label()), (10, 0));
    state.drag(0xa2, 666);
    assert_eq!((state.value(), state.label()), (7, 12));
    state.page(0xa2, 638);
    assert_eq!(state.label(), 16);
    state.drag(0xa2, 999);
    assert_eq!(state.value(), 16);
    state.select(ElevationTool::CliffPaths);
    state.drag(0xa2, 640);
    state.select(ElevationTool::Cliffs);
    assert_eq!(state.value(), 16);
    state.select(ElevationTool::Hills);
    assert_eq!(state.value(), 32);
}

#[test]
fn canvas_slot_precedes_the_elevation_toolbar_without_allocating_a_control() {
    let model = crate::screens::editor_form::SharedEditorModel::default();
    let mut index = 38;
    ElevationTab::mount(0x50, &model, &mut index);
    assert_eq!(model.lock().elevation_start, Some(39));
    assert_eq!(index, 47);
}
