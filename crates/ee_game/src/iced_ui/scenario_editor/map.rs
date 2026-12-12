//! The map panel in design pixels. The blank and random controls share the same two columns.
use super::{DetailControl, MapMode, MAP_TAB_CONTROLS};
use crate::screens::editor_map::{MapDraft, MapRow};

pub(crate) fn controls(draft: &MapDraft, mode: MapMode, mut tr: impl FnMut(u32) -> String) -> Vec<DetailControl> {
    MAP_TAB_CONTROLS
        .into_iter()
        .filter_map(|(id, kind)| {
            let row = MapRow::from_id(id)?;
            if !row.visible(draft, mode) {
                return None;
            }
            let (text, lines, selected) = row.value(draft, &mut tr);
            Some(DetailControl {
                id,
                kind,
                rect: row.bounds(),
                text,
                checked: mode.radio_control() == id,
                centered: false,
                lines,
                selected,
                thumb: None,
            })
        })
        .collect()
}

#[test]
fn map_layout_matches_the_scripted_editor() {
    let script = include_str!("../../../../../tools/sim_editor/expected.txt");
    for (id, _) in MAP_TAB_CONTROLS {
        let [l, t, r, b] = MapRow::from_id(id).unwrap().bounds();
        let row =
            script.lines().find(|line| line.contains(&format!(" id=0x{id:x} ")) && line.contains(" g=1 r=")).unwrap();
        assert!(row.contains(&format!(" r={l},{t},{r},{b} ")), "{row}");
    }
}

#[test]
fn mode_and_heightmap_choose_the_visible_fields() {
    let mut map = MapDraft::default();
    map.refresh_files(vec![b"ridge.DAT".to_vec(), b"ridge.txt".to_vec()]);
    let panel = |m: &MapDraft, mode| controls(m, mode, |id| id.to_string());
    let blank = panel(&map, MapMode::Blank);
    assert_eq!(blank.iter().find(|c| c.id == 0x75).unwrap().lines, ["20009", "ridge"]);
    assert!(blank.iter().any(|c| c.id == 0x6c));
    map.pick(0x75, 1);
    map.edit(0x7c, "004".into());
    let raised = panel(&map, MapMode::Blank);
    assert!(!raised.iter().any(|c| c.id == 0x6c || c.id == 0x67));
    assert_eq!(raised.iter().find(|c| c.id == 0x7c).unwrap().text, "004");
    assert!(panel(&map, MapMode::Random).iter().any(|c| c.id == 0x71));
    assert!(panel(&map, MapMode::Seeded).iter().any(|c| c.id == 0x70));
}
