//! mini_map_calls.rs over the recording fake: each body's C++ calls, in the C++ order.

use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn map_bounds_use_the_sampled_projection_and_dimensions() {
    let mut matrix = ee_base::math::types::GeTransformation { m: [[0.; 4]; 4] };
    matrix.m[0] = [1., 0., 0., 3.];
    matrix.m[1] = [0., 1., 0., -2.];
    let map = EeScreensMiniMapUpdate { width: 32, height: 48, size: 80, ..Default::default() };
    assert_eq!(update_bounds(map, &matrix), [3.5, 46.5, 82.5, 29.5]);
}

fn hud_event(button: ee_iced::MinimapButton) -> ee_iced::MinimapEvent {
    ee_iced::MinimapEvent { u: 0.25, v: 0.75, button, drag: false, shift: true, ctrl: true, alt: true }
}

#[test]
fn hud_uses_the_visible_map_size_and_captured_modifiers() {
    use ee_iced::MinimapButton;
    let map = ee_sim::app::minimap_state::MiniMap::default();
    let mut f = Fake::default();
    f.answer("mm_window_width", &[1600, 1600])
        .answer("mm_window_height", &[1200, 1200])
        .answer("mm_bounds_edge", &[0, 0, 127, 127, 0, 0, 127, 127]);
    let size = (128.0 / 800.0, 128.0 / 600.0);
    let click = hud_event(MinimapButton::Right);
    assert_eq!(
        hud_target(&mut f, &map, click, size, 2.0),
        Some(HudTarget::Queued(MinimapAction::Order { point: Ge2DPoint { x: 31.0, y: 95.0 }, modifiers: 7 }))
    );
    let drag = ee_iced::MinimapEvent { u: -0.5, v: 2.0, drag: true, ..hud_event(MinimapButton::Left) };
    assert_eq!(
        hud_target(&mut f, &map, drag, size, 2.0),
        Some(HudTarget::Queued(MinimapAction::Camera(Ge2DPoint { x: 0.0, y: 127.0 })))
    );
    assert!(!f.calls().contains("mm_modifiers"));
    assert!(!f.calls().contains("mm_mouse"));
    assert_eq!(hud_target(&mut f, &map, click, size, 0.0), None);
}

#[test]
fn hud_flare_uses_local_pixels_and_only_targets_valid_tiles() {
    let map = ee_sim::app::minimap_state::MiniMap::default();
    let mut f = Fake::default();
    f.answer("mm_window_width", &[800; 4])
        .answer("mm_window_height", &[600; 4])
        .answer("mm_pointer", &[FLARE_POINTER; 4])
        .answer("mm_tile_exists", &[1, 0]);
    let click = hud_event(ee_iced::MinimapButton::Left);
    let size = (0.125, 0.125);
    assert_eq!(hud_target(&mut f, &map, click, size, 1.0), None);
    map.install();
    map.visit(|m| {
        m.layers.pixel_to_map.m[0] = [1., 0., 0., 5.];
        m.layers.pixel_to_map.m[1] = [0., 2., 0., -3.];
    })
    .unwrap();
    assert_eq!(hud_target(&mut f, &map, click, size, 1.0), Some(HudTarget::Flare { x: 30, y: 109 }));
    assert_eq!(hud_target(&mut f, &map, click, size, 1.0), None);
    assert_eq!(hud_target(&mut f, &map, ee_iced::MinimapEvent { drag: true, ..click }, size, 1.0), None);
    assert_eq!(f.calls().matches("mm_tile_exists(30, 109)").count(), 2);
}
