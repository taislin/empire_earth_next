use super::*;
/// A recording host over a small world: colour types 0x10, 0x20, 0x30 (ids 1, 2, 3), terrains 0x100 .. 0x300 (ids 7,
/// 8, 9; colour types 2, 9 (no table), 1; the last ambient-only with unit class 44).
#[derive(Default)]
struct Rec {
    log: Vec<String>,
    current: bool,
}

impl Rec {
    fn new() -> Self {
        Rec { current: true, ..Default::default() }
    }
}

impl SeplHost for Rec {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let out = |p0: usize, v: usize| unsafe { *(p0 as *mut usize) = v };
        match op {
            EE_SCREENS_SETN_OP_TABLES => {
                let v: &[usize] = if i[0] == 0 { &[0x10, 0x20, 0x30] } else { &[0x100, 0x200, 0x300] };
                if p[0] != 0 {
                    for (k, x) in v.iter().enumerate().take(i[1] as usize) {
                        unsafe { *(p[0] as *mut usize).add(k) = *x };
                    }
                }
                v.len() as i32
            }
            EE_SCREENS_SETN_OP_COLOR_TYPE => (p[0] / 0x10) as i32,
            EE_SCREENS_SETN_OP_TERRAIN => {
                let k = (p[0] / 0x100) as i32;
                *i = [6 + k, [2, 9, 1][k as usize - 1], i32::from(k == 3), i32::from(k == 3)];
                if p[1] != 0 {
                    out(p[1], 0x7000 + k as usize);
                }
                if k == 3 {
                    44
                } else {
                    -1
                }
            }
            EE_SCREENS_SETN_OP_TYPE_TABLE => {
                out(p[0], if (1..=3).contains(&i[0]) { 0x10 * i[0] as usize } else { 0 });
                0
            }
            EE_SCREENS_SEEL_OP_MOUSE => {
                *f = [5.0, 6.0, 0.0, 0.0];
                i32::from(self.current)
            }
            _ => {
                self.log.push(format!("{op} {:#x} {:#x} {i:?} {f:?}", p[0], p[1]));
                0
            }
        }
    }
}

fn tab(h: &mut Rec) -> TerrainTab {
    let mut index = 20;
    let t = TerrainTab::from_tables(h, 0x50, SharedEditorModel::default());
    t.mount(&mut index);
    assert_eq!(index, 28);
    t
}

#[test]
fn palette_rows_keep_the_canvas_and_script_positions() {
    let mut h = Rec::new();
    let t = tab(&mut h);
    assert_eq!(t.model.lock().terrain_start, Some(20));
    assert!(h.log.is_empty());
    assert!(t.model.lock().terrain_centered);
    let golden = include_str!("../../../../../tools/sim_editor/expected.txt");
    for offset in 0..8 {
        let Some(row) = TerrainRow::at(20, 20 + offset) else {
            assert_eq!(offset, 6);
            continue;
        };
        let [l, t, r, b] = row.bounds();
        let ix = 47 + offset;
        assert!(golden.contains(&format!("id={:#x} ix={ix} g=3d r={l},{t},{r},{b} ", row.id())));
        assert_eq!(TerrainRow::from_id(row.id()), Some(row));
    }
}

#[test]
fn palette_publishes_tinted_selection_and_keeps_the_preview_on_leave() {
    let mut h = Rec::new();
    let mut tab = tab(&mut h);
    tab.load_palette(|_| Default::default(), |id| vec![[id as f32 / 48.; 3]; 8]);
    tab.load_previews(|_| Some(ee_iced::Rgba { width: 1, height: 1, pixels: vec![255; 4] }));
    assert!(tab.model.lock().terrain_preview.is_none());
    tab.enter(&mut h);
    let initial = tab.model.lock().terrain_preview.clone().unwrap();
    assert_eq!(initial.corners, [[32. / 48.; 3]; 4]);
    tab.pick_type(&mut h, 2);
    assert_eq!(tab.model.lock().terrain_preview.as_ref().unwrap().corners, [[16. / 48.; 3]; 4]);
    tab.pick_colour(2);
    let last = tab.model.lock().terrain_preview.clone().unwrap();
    assert_eq!(last.corners, [[1.; 3]; 4]);
    tab.leave(&mut h);
    let model = tab.model.lock();
    assert!(!model.terrain_active);
    assert_eq!(model.terrain_preview.as_ref(), Some(&last));
}

/// `CreatePaintAction`: the bulldozer (not centred) unless the terrain radio is checked; a terrain with the selected
/// colour type, else the terrain's own type as a line (id 0 past the list), centred; none without a type.
#[test]
fn paint_action_follows_the_radios_and_lists() {
    let mut h = Rec::new();
    let t = tab(&mut h);
    t.model.lock().terrain.mode = TerrainPaintMode::Bulldozer;
    assert_eq!(t.paint_action(), (PaintAction::Bulldozer, Some(false)));
    t.model.lock().terrain = TerrainSelection::default();
    assert_eq!(t.paint_action(), (PaintAction::None, None));
    t.pick_type(&mut h, 0);
    t.pick_colour(2);
    assert_eq!(t.paint_action(), (PaintAction::Terrain(7, 3), Some(true)));
    t.select_terrain(&mut h, 1);
    t.model.lock().terrain.colour = None;
    assert_eq!(t.paint_action(), (PaintAction::Terrain(8, 0), Some(true)));
    t.select_terrain(&mut h, 2);
    assert_eq!(t.paint_action(), (PaintAction::Terrain(9, 2), Some(true)));
    h.log.clear();
    assert_eq!(t.begin_paint(), PaintAction::Terrain(9, 2));
    assert!(t.model.lock().terrain_centered);
    t.model.lock().terrain.mode = TerrainPaintMode::Bulldozer;
    assert!(t.model.lock().terrain_centered);
    assert_eq!(t.begin_paint(), PaintAction::Bulldozer);
    assert!(!t.model.lock().terrain_centered);
    assert!(h.log.is_empty());
}

/// The mouse: the highlight centred unless the bulldozer is checked; `Update` only on the current form; the radios'
/// `Check` shows or hides the five controls.
#[test]
fn mouse_and_check() {
    let mut h = Rec::new();
    let t = tab(&mut h);
    h.log.clear();
    t.update(&mut h);
    assert_eq!(h.log[0], "906 0x50 0x0 [1, 1, 0, 0] [5.0, 6.0, 0.0, 0.0]");
    t.model.lock().terrain.mode = TerrainPaintMode::Bulldozer;
    t.mouse_move(&mut h, [1.0, 2.0]);
    assert_eq!(h.log[1], "906 0x50 0x0 [1, 0, 0, 0] [1.0, 2.0, 0.0, 0.0]");
    h.current = false;
    t.update(&mut h);
    assert_eq!(h.log.len(), 2);
    let hidden = TerrainRow::ALL
        .into_iter()
        .filter(|row| !row.visible(TerrainPaintMode::Bulldozer))
        .map(TerrainRow::id)
        .collect::<Vec<_>>();
    assert_eq!(hidden, [0xcb, 0xce, 0xcc, 0xcf, 0xc9]);
    assert!(TerrainRow::ALL.iter().all(|row| row.visible(TerrainPaintMode::Terrain)));
}

#[test]
fn model_picks_publish_terrain_and_colour_without_reading_controls() {
    let mut h = Rec::new();
    let form = crate::screens::editor_form::EditorForm::new(0x50);
    let t = TerrainTab::from_tables(&mut h, 0x50, form.model.clone());
    h.log.clear();
    t.pick_type(&mut h, 2);
    let selection = form.snapshot().terrain;
    assert_eq!(selection.kind, Some(2));
    assert_eq!(selection.colour, Some(0));
    assert_eq!(t.paint_action(), (PaintAction::Terrain(9, 1), Some(true)));
    t.pick_colour(2);
    t.pick_type(&mut h, u32::MAX);
    t.pick_colour(u32::MAX);
    assert_eq!(t.paint_action(), (PaintAction::Terrain(9, 3), Some(true)));
    assert_eq!(h.log.len(), 2);
    assert!(h.log.iter().all(|entry| entry.starts_with("1021 ")));
    for mode in [TerrainPaintMode::Terrain, TerrainPaintMode::Bulldozer] {
        assert_eq!(TerrainPaintMode::from_radio(mode.control_id()), Some(mode));
    }
}

#[test]
fn palette_follows_the_paint_tables_instead_of_control_handles() {
    let mut t = tab(&mut Rec::new());
    t.load_palette(|table| (format!("{table:x}"), String::new()), |table| vec![[table as f32; 3]]);
    assert_eq!(t.entries.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["100", "200", "300"]);
    assert_eq!(t.ramps, [vec![[16.0; 3]], vec![[32.0; 3]], vec![[48.0; 3]]]);
    t.pick_type(&mut Rec::new(), 0);
    let selection = t.model.lock().terrain;
    assert_eq!(t.entries[selection.kind.unwrap() as usize].0, "100");
    assert_eq!(t.ramps[selection.colour.unwrap() as usize], [[32.0; 3]]);
}

#[test]
fn model_panel_loads_and_unloads_the_selected_terrain_without_preview_controls() {
    let mut h = Rec::new();
    let mut index = 20;
    let t = TerrainTab::from_tables(&mut h, 0x50, SharedEditorModel::default());
    t.mount(&mut index);
    assert_eq!(index, 28);
    assert_eq!(t.sets, [1, 0, 0]);
    assert_eq!(t.model.lock().terrain.colour, Some(1));
    t.enter(&mut h);
    t.leave(&mut h);
    assert_eq!(h.log.len(), 2);
    assert!(h.log[0].starts_with(&format!("{EE_SCREENS_SETN_OP_POST} 0x50 0x0 [{LOAD}, 7,")));
    assert!(h.log[1].starts_with(&format!("{EE_SCREENS_SETN_OP_POST} 0x50 0x0 [{UNLOAD}, 7,")));
}
