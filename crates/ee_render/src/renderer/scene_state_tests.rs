use super::*;
use crate::renderer::lights::SceneLight;
use crate::renderer::models::{Blend, Compare};
use crate::renderer::terrain::LIGHT_DIRECTIONAL;

#[test]
fn the_state_starts_as_ge_made_its_records() {
    let s = SceneState::default();
    assert_eq!((s.ambient_color(), s.ambient_intensity(), s.computed_ambient()), ([1.0; 3], 0.0, [1.0; 3]));
    assert_eq!(s.fog, FogAttributes { kind: 0, color: [1.0; 3], start: 0.0, end: 1.0, scale: 1.0 });
    assert_eq!(s.depth_range, (0.0, 1.0));
    let state = s.model_state(&SceneLights::default());
    assert_eq!(state.lighting, None);
    assert_eq!(state.fog, None);
    assert_eq!(state.blend, Blend::Other(0, 0));
    assert_eq!(state.alpha_test, None);
}

#[test]
fn the_computed_ambient_is_the_colour_times_the_intensity() {
    let mut s = SceneState::default();
    s.set_ambient_intensity(0.5);
    assert_eq!(s.computed_ambient(), [0.5; 3]);
    s.set_ambient_color([0.2, 0.4, 1.0]);
    assert_eq!((s.ambient_color(), s.computed_ambient()), ([0.2, 0.4, 1.0], [0.1, 0.2, 0.5]));
}

#[test]
fn a_draw_takes_the_state_as_the_device_did() {
    let mut s =
        SceneState { lighting: 1, fog_state: 1, blending: (4, 5), z_buffer: 2, z_compare: 1, ..Default::default() };
    s.set_ambient_color([0.5, 1.0, 0.0]);
    s.set_ambient_intensity(1.0);
    s.set_fog_color([1.0, 0.5, 0.0]);
    s.set_fog_range(10.0, 20.0);
    s.alpha_testing = 1;
    s.alpha_compare = 5;
    s.alpha_ref = 0.5;
    s.depth_range = (0.25, 0.75);
    let mut lights = SceneLights::default();
    lights.add(SceneLight::new(1, [0.5; 3], [0.0, 0.0, 1.0]));
    let state = s.model_state(&lights);
    let lighting = state.lighting.expect("lit");
    assert_eq!(lighting.ambient, [128.0 / 255.0, 1.0, 0.0], "each channel a byte (lrintf)");
    assert_eq!(lighting.lights.len(), 1);
    let fog = state.fog.expect("fogged");
    assert_eq!((fog.start, fog.end, fog.color), (10.0, 20.0, [255, 127, 0]));
    assert_eq!(s.fog.scale, 0.1);
    assert_eq!(state.blend, Blend::Alpha);
    assert_eq!(state.depth.test, Some(Compare::Less));
    assert!(!state.depth.write);
    assert_eq!(state.depth.range, (0.25, 0.75));
    assert_eq!(state.alpha_test, Some((Compare::GreaterEqual, 127.0)));
    s.blending = (1, 1);
    assert_eq!(s.model_state(&lights).blend, Blend::Add);
}

#[test]
fn the_terrain_lights_need_a_visible_row() {
    let mut s = SceneState::default();
    s.set_ambient_intensity(0.25);
    let mut lights = SceneLights::default();
    lights.add(SceneLight::new(1, [0.5; 3], [0.0, 0.0, -1.0]));
    assert_eq!(s.terrain_lights(&lights, 0), None);
    let t = s.terrain_lights(&lights, 3).expect("a visible row");
    assert_eq!(t.ambient, [0.25; 3]);
    assert_eq!(t.lights.len(), 1);
    assert_eq!(lights.terrain_lights()[0].0, LIGHT_DIRECTIONAL);
}

#[test]
fn the_water_clock_runs_with_a_visible_row_and_a_ripple() {
    let mut s =
        SceneState { ripple: Ripple { time_rate: 2.0, water_height: 1.0, terrain_height: 3.0 }, ..Default::default() };
    assert_eq!(s.transform_to_camera(0, 50.0, 0.5, false).1, 0.0, "no visible row");
    assert_eq!(s.transform_to_camera(4, 50.0, 0.5, false).1, 1.0);
    assert_eq!(s.transform_to_camera(4, 0.0, 0.5, true).1, 1.0, "water only, no water");
    assert_eq!(s.transform_to_camera(4, 0.0, 0.5, false), (s.ripple, 2.0));
    s.restart_water_time();
    assert_eq!(s.transform_to_camera(4, 10.0, 0.25, true).1, 0.5);
}
