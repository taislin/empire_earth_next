//! mini_map_calls.rs over the recording fake: each body's C++ calls, in the C++ order.

use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn refreshes_the_world_layer_without_a_control() {
    let mut f = Fake::default();
    refresh_world(&mut f);
    assert_eq!(f.calls(), "mm_update_world_texture()");
}

#[test]
fn the_update() {
    let mut f = Fake::default();
    update_map(&mut f, 0);
    assert!(f.log.is_empty());
    update_map(&mut f, 5);
    let calls = f.calls();
    assert!(calls.starts_with("mm_map_width()\nmm_map_height()\nmm_map_size()\nmm_update_map_to_pixel(5, 0, 0)"));
    assert!(calls.contains("mm_set_bounds("));
    assert!(calls.ends_with("mm_set_transformation(5)"));
}

fn hud_event(button: ee_iced::MinimapButton) -> ee_iced::MinimapEvent {
    ee_iced::MinimapEvent { u: 0.25, v: 0.75, button, drag: false, shift: true, ctrl: true, alt: true }
}

#[test]
fn hud_uses_the_visible_map_size_and_captured_modifiers() {
    use ee_iced::MinimapButton;
    let mut f = Fake::default();
    f.answer("mm_window_width", &[1600, 1600])
        .answer("mm_window_height", &[1200, 1200])
        .answer("mm_bounds_edge", &[0, 0, 127, 127, 0, 0, 127, 127]);
    let size = (128.0 / 800.0, 128.0 / 600.0);
    let click = hud_event(MinimapButton::Right);
    assert_eq!(
        hud_target(&mut f, click, size, 2.0),
        Some(HudTarget::Queued(MinimapAction::Order { point: Ge2DPoint { x: 31.0, y: 95.0 }, modifiers: 7 }))
    );
    let drag = ee_iced::MinimapEvent { u: -0.5, v: 2.0, drag: true, ..hud_event(MinimapButton::Left) };
    assert_eq!(
        hud_target(&mut f, drag, size, 2.0),
        Some(HudTarget::Queued(MinimapAction::Camera(Ge2DPoint { x: 0.0, y: 127.0 })))
    );
    assert!(!f.calls().contains("mm_modifiers"));
    assert!(!f.calls().contains("mm_mouse"));
    assert_eq!(hud_target(&mut f, click, size, 0.0), None);
}

#[test]
fn hud_flare_uses_local_pixels_and_only_targets_valid_tiles() {
    let mut f = Fake::default();
    f.answer("mm_window_width", &[800; 3])
        .answer("mm_window_height", &[600; 3])
        .answer("mm_pointer", &[FLARE_POINTER; 3])
        .answer("mm_pixel_to_map", &[1, 0, 5, 0, 2, -3, 1, 0, 5, 0, 2, -3])
        .answer("mm_tile_exists", &[1, 0]);
    let click = hud_event(ee_iced::MinimapButton::Left);
    let size = (0.125, 0.125);
    assert_eq!(hud_target(&mut f, click, size, 1.0), Some(HudTarget::Flare { x: 30, y: 109 }));
    assert_eq!(hud_target(&mut f, click, size, 1.0), None);
    assert_eq!(hud_target(&mut f, ee_iced::MinimapEvent { drag: true, ..click }, size, 1.0), None);
    assert_eq!(f.calls().matches("mm_tile_exists(30, 109)").count(), 2);
}
