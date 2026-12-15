use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn matching_canvas_slots_use_the_whole_design_width_above_the_palette() {
    assert_eq!(bounds(), [0., 0., 1023., 605.]);
}

#[test]
fn the_pick_offset_is_fixed_at_stroke_start() {
    let mut c = Fake::default();
    c.answer("shim_point_x", &[11, 11])
        .answer("shim_point_y", &[20, 20])
        .answer("map_tile_height", &[1])
        .answer("shim_tile_exists", &[1]);
    let (last, found, p) = pick(&mut c, [300., 200.], true);
    assert!(found);
    assert_eq!(c.log[2], "pick_unit_or_tile(300.0, 200.0)");
    assert_eq!(p, [11., 20.]);
    assert_eq!(last, [10, 19]);
    assert_eq!(square(last, 2), [8, 21, 12, 17]);
    assert_eq!(pick(&mut c, [300., 200.], false), ([11, 20], true, p));
}

#[test]
fn the_full_path_is_queued_before_posting_a_single_change() {
    let mut s = Stroke { last: [10, 19], radius: 2, centered: true };
    assert!(s.centered);
    let mut areas = Vec::new();
    assert!(s.extend([13, 19], true, |a| {
        areas.push(a);
        areas.len() == 1
    }));
    assert_eq!(areas, [[9, 21, 13, 17], [10, 21, 14, 17], [11, 21, 15, 17]]);
    assert!(!s.extend([13, 19], true, |_| unreachable!()));
    assert!(!s.extend([14, 19], false, |_| unreachable!()));
    assert!(!s.extend([16, 19], true, |_| false));
    assert_eq!(s.last, [16, 19]);
}

#[test]
fn the_elevation_level_comes_from_the_sliders_unless_sampling() {
    for (tool, position, want) in
        [(ElevationTool::Hills, 30, 10), (ElevationTool::Cliffs, 7, 3), (ElevationTool::Cliffs, 16, -6)]
    {
        let mut state = crate::screens::editor_elevation::ElevationState::default();
        state.select(tool);
        state.set_position(tool, position);
        let mut c = Fake::default();
        assert_eq!(level(&mut c, [5., 6.], state.paint(), None, || unreachable!()), want);
        assert_eq!(c.calls(), "sh_key_load(2)\nsh_key_value()");
        c.answer("sh_key_value", &[1]).answer("shim_tile_exists", &[1]).answer("shim_tile_height", &[2]);
        assert_eq!(level(&mut c, [5., 6.], state.paint(), None, || 1.), 4);
    }
}

#[test]
fn elevation_actions_can_reanchor_to_the_new_tile() {
    let mut c = Fake::default();
    c.answer("pick_tile_xy", &[1]).out("pick_tile_xy", 12).out("pick_tile_xy", 34).answer("shim_tile_exists", &[1]);
    c.answer("shim_tile_height", &[2]);
    assert_eq!(sample(&mut c, [5., 6.]), (Some([12, 34]), 2.));
    assert_eq!(c.log[2], "pick_tile_xy(5.0, 6.0, out, out)");
}

#[test]
fn a_right_drag_raises_the_grabbed_square_within_the_tool_limits() {
    let mut c = Fake::default();
    assert!(Grab::begin(&mut c, [5., 6.], 1).is_none());
    assert_eq!(c.log[2], "pick_map_location(5.0, 6.0)");
    c.answer("shim_point_x", &[5]).answer("shim_point_y", &[6]).answer("shim_tile_exists", &[1]);
    let grab = Grab::begin(&mut c, [5., 6.], 1).unwrap();
    for (tool, height, want) in [
        (ElevationTool::Hills, 1, Some(4)),
        (ElevationTool::Cliffs, 1, Some(1)),
        (ElevationTool::Cliffs, 9, None),
        (ElevationTool::Hills, -5, None),
        (ElevationTool::Hills, 0, None),
        (ElevationTool::CliffPaths, 1, None),
    ] {
        let mut c = Fake::default();
        c.answer("sh_line_start_z", &[height]).answer("sh_line_direction_z", &[-1]).answer("map_tile_height", &[1]);
        assert_eq!(grab.drag(&mut c, [5., 6.], tool), want.map(|z| (z, [4, 7, 6, 5])));
    }
}
#[test]
fn cvtt_is_the_x64_conversion() {
    assert_eq!(cvtt(-0.5), 0);
    assert_eq!(cvtt(2.99), 2);
    assert_eq!(cvtt(f32::NAN), i32::MIN);
    assert_eq!(cvtt(3e9), i32::MIN);
}

#[test]
fn a_missing_map_tile_is_distinct_from_a_zero_height_tile() {
    let mut c = Fake::default();
    c.answer("map_tile_height", &[1, 0, 1]).out("map_tile_height", -2);
    assert_eq!(tile_height(&mut c, [2, 4]), Some(-2.));
    assert_eq!(tile_height(&mut c, [-1, 4]), None);
    assert_eq!(tile_height(&mut c, [0, 4]), Some(0.));
}
