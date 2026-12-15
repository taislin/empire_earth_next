use super::*;
use crate::gfx::raster::LogRaster;
use std::sync::Mutex;

/// The media are one set of statics: one test at a time.
static LOCK: Mutex<()> = Mutex::new(());

fn no_models(_: bool) {}

fn no_effects(context: *mut c_void) {
    // SAFETY: the tests pass a Vec<String>
    unsafe { (*(context as *mut Vec<String>)).push("effects".into()) }
}

fn unit() -> EeGfxRenderUnit<'static> {
    let mut t = GeTransformation::IDENTITY;
    t.m[0][3] = 10.0;
    t.m[1][3] = 20.0;
    t.m[2][3] = 1.0;
    EeGfxRenderUnit {
        transformation: t,
        player_color: c(0.5, 0.25, 0.125),
        tint_color: c(0.0, 0.5, 1.0),
        object: 0x10 as EeGfxObject,
        model: EeGfxModel::test_loaded(0x20),
        texture: EeGfxTexture::for_test(0x30),
        center: Ge3DPoint::default(),
        bar: Ge3DPoint { x: 0.0, y: 0.0, z: 2.0 },
        drawn: true,
        alpha_ref: 0.5,
        object_opacity: 0.8,
        object2: std::ptr::null_mut(),
        model2: EeGfxModel::NULL,
        texture2: EeGfxTexture::NONE,
        drawn2: false,
        health_bars: &[],
        turret_angles: &[],
        turret_models: &[],
        orbital_angles: &[],
        orbital_models: &[],
        wheel_angles: &[],
        wheel_models: &[],
        name: &[],
        scale: 1.5,
        selection_size: 1.0,
        opacity: 1.0,
        health: -1.0,
        fraction: 0.25,
        sub_model_offset_scale: 0.0,
        fog_scale: 0.6,
        inner_collision_sphere: 0.0,
        category: 3,
        command_type: 0,
        animation: 2,
        current_frame: 4,
        next_frame: 5,
        area_effect_strength: 0,
        air: false,
        waypoint: false,
        fogged: false,
        tinted: false,
        has_sub_model_offset: false,
        second_full_opacity: false,
    }
}

struct Frame<'a> {
    vp: ee_sim::world::camera_targets::FrameViewport,
    units: Vec<EeGfxRenderUnit<'a>>,
    units0: Vec<u32>,
    selected: Vec<u32>,
    log: Vec<String>,
}

impl<'a> Frame<'a> {
    fn new(units: Vec<EeGfxRenderUnit<'a>>) -> Frame<'a> {
        let all = (0..units.len() as u32).collect::<Vec<_>>();
        Frame { vp: Default::default(), units, units0: all.clone(), selected: all, log: Vec::new() }
    }
    fn scene(&mut self) -> EeGfxUnitsScene<'_> {
        EeGfxUnitsScene {
            context: &mut self.log as *mut Vec<String> as *mut c_void,
            viewport: &self.vp,
            orthographic: false,
            cinematic: false,
            collision_spheres: false,
            interpolate_frames: true,
            model_detail: 0,
            free_camera: false,
            panel_active: false,
            grid_phase: 0.5,
            camera_yaw: 0.0,
            window_width: 1024,
            window_height: 768,
            units: &self.units,
            objects: &[],
            units0: &self.units0,
            units1: &[],
            selected_units: &self.selected,
            objects0: &[],
            objects1: &[],
            selected_objects: &[],
            selected_unit: -1,
            selected_object: -1,
            ghosts: &[],
            debug_unit: -1,
            debug_text: &[],
            draw_effects: no_effects,
            models: no_models,
        }
    }
}

#[test]
fn the_media_are_loaded_and_released() {
    let _g = LOCK.lock().unwrap();
    let mut x = LogRaster::default();
    x.drawn(false, |d| {
        load_media(d, 2);
        0
    });
    let made = x.made_names();
    assert_eq!(made, ["area effect", "unit selection", "unit selection", "unit selection"]);
    let textures: Vec<_> = x.calls.iter().filter(|c| c.starts_with("texture ")).cloned().collect();
    assert_eq!(textures[0], "texture textures\\DottedLine 16 false 0 0 2");
    assert_eq!(textures[1], "texture textures\\UnitCommandConfirmation 16 true 1 1 2");
    assert_eq!(textures.len(), 6);
    assert_eq!(x.model(get(RING_MODEL)).triangles.len(), 10);
    assert_eq!(x.model(get(SELECTION0 + 2)).opacities, vec![1.0; 20]);
    assert!(!command_texture(1).is_none() && !line_texture().is_none());
    x.drawn(false, |d| {
        release_media(d);
        0
    });
    assert_eq!(x.calls.iter().filter(|c| c.starts_with("dereference")).count(), 4);
    assert!(command_texture(0).is_none());
}

#[test]
fn air_units_get_the_small_ring_and_ground_units_one_by_size() {
    let mut air = unit();
    air.air = true;
    let mut big = unit();
    big.selection_size = 2.0;
    let mut f = Frame::new(vec![air, big]);
    let s = f.scene();
    let l = s.lists();
    let mut x = LogRaster::default();
    x.drawn(true, |d| {
        draw_selection_rings(d, &l);
        0
    });
    assert_eq!(x.calls.iter().filter(|c| c.starts_with("scale")).cloned().collect::<Vec<_>>(), ["scale 1"]);
    let mut x = LogRaster::default();
    x.drawn(true, |d| {
        draw_selection(d, &l, false);
        0
    });
    // size 2 picks the third ring, grown by 0.3
    let scales: Vec<_> = x.calls.iter().filter(|c| c.starts_with("scale")).cloned().collect();
    assert!(scales.len() == 1 && scales[0].starts_with("scale 2.6"), "{scales:?}");
}

#[test]
fn the_area_effect_ring_colours_one_segment_per_strength_point() {
    let _g = LOCK.lock().unwrap();
    let mut x = LogRaster::default();
    x.drawn(false, |d| {
        load_media(d, 0);
        0
    });
    let mut u = unit();
    u.area_effect_strength = 3;
    let mut f = Frame::new(vec![u, unit()]);
    let s = f.scene();
    let l = s.lists();
    x.calls.clear();
    x.drawn(true, |d| {
        draw_rings(d, &l, 0.0);
        0
    });
    assert!(x.calls.contains(&format!("store {} 21 0", crate::gfx::raster::log_id(get(RING_MODEL)))));
    assert_eq!(x.calls.iter().filter(|c| c.starts_with("draw")).count(), 1);
    x.drawn(false, |d| {
        release_media(d);
        0
    });
}

#[test]
fn a_unit_model_takes_its_detail_opacity_and_second_model() {
    let mut u = unit();
    u.object2 = 0x40 as EeGfxObject;
    u.model2 = EeGfxModel::test_loaded(0x50);
    u.drawn2 = true;
    u.second_full_opacity = true;
    u.opacity = 0.5;
    let angles = [0.25_f32];
    let models = [Some(ee_sim::geom::model_handle::ModelHandle::new(0x60, std::num::NonZeroU32::MIN))];
    u.wheel_angles = &angles;
    u.wheel_models = &models;
    let mut f = Frame::new(vec![u]);
    let mut s = f.scene();
    s.model_detail = 1;
    let mut x = LogRaster::default();
    x.drawn(true, |d| {
        draw_unit_model(d, &s, &u);
        0
    });
    let want = [
        "alpharef 0.5",
        "zbuffer 2",
        "group 16 0.5 0.25 0.125 2",
        "opacity 0.5",
        "own texture",
        "frame textures 32 48",
        "pre 1",
        "frame 4",
        "draw 0.4",
        "texture",
        "group 64 0.5 0.25 0.125 0",
        "transform 10 20 1",
        "opacity 1",
        "draw 0.8",
    ];
    for w in want {
        assert!(x.calls.iter().any(|c| c == w), "{w} in {:?}", x.calls);
    }
    let mut hidden = unit();
    hidden.drawn = false;
    let mut x = LogRaster::default();
    x.drawn(true, |d| {
        draw_unit_model(d, &s, &hidden);
        0
    });
    assert!(x.calls.is_empty());
}

#[test]
fn a_tinted_unit_is_drawn_in_its_fog_band_and_the_fog_put_back() {
    let mut u = unit();
    u.tinted = true;
    let mut f = Frame::new(vec![u]);
    let s = f.scene();
    let l = s.lists();
    let mut x = LogRaster { fog: 7, can_modulate: false, ..LogRaster::default() };
    x.fog_attributes.kind = 3;
    x.drawn(true, |d| {
        draw_unit_models(d, &s, &l, l.units0);
        0
    });
    let fog: Vec<_> = x.calls.iter().filter(|c| c.starts_with("fog")).cloned().collect();
    assert_eq!(fog[0], "fog 1");
    assert_eq!(fog[1], "fog color 0 0.5 1");
    assert_eq!(&fog[3..5], ["fog 7", "fog type 3"]);
}

#[test]
fn the_scene_skips_the_rings_and_bars_in_cinematics() {
    let mut f = Frame::new(vec![unit()]);
    let mut s = f.scene();
    s.cinematic = true;
    let mut x = LogRaster { alpha_ref: 0.75, ..LogRaster::default() };
    render_scene(&s, |draws, f| x.drawn(draws, f));
    assert!(!x.calls.iter().any(|c| c.starts_with("depth")));
    assert_eq!(x.calls.last().unwrap(), "alpharef 0.75");
    assert_eq!(f.log, ["effects"]);
}

#[test]
fn labels_are_a_blank_led_command_name_or_the_debug_label() {
    let named = b" Name";
    let plain = b"Name";
    let debug = b"Debug";
    let mut a = unit();
    a.command_type = 1;
    a.name = named;
    let mut b = unit();
    b.command_type = 1;
    b.name = plain;
    let mut d = unit();
    d.player_color = c(0.25, 0.0, 0.0);
    let mut f = Frame::new(vec![a, b, d, unit()]);
    let mut s = f.scene();
    s.debug_unit = 2;
    s.debug_text = debug;
    let mut x = LogRaster::default();
    x.drawn(false, |l| draw_labels(l, &s));
    let labels: Vec<_> = x.calls.iter().map(|c| c.split(' ').nth(1).unwrap_or("").to_string()).collect();
    assert_eq!(labels, ["", "Debug"]);
    assert!(x.calls[1].contains(" 0.25 "));
}

#[test]
fn a_placement_outlines_land_buildings_in_batches() {
    let mut g = EeGfxGhostRecord {
        unit: unit(),
        heights: [[0.0; 12]; 12],
        cells: [[1; 12]; 12],
        tile_x: 4,
        tile_y: 5,
        grid_size: 3,
        can_place: true,
        land_building: true,
    };
    let mut f = Frame::new(vec![]);
    let s = f.scene();
    let mut x = LogRaster::default();
    x.drawn(true, |d| {
        draw_placement(d, &s, &g);
        0
    });
    assert!(x.calls.iter().any(|c| c.starts_with("lines ") && c.ends_with(" 0.5 3.5")));
    assert_eq!(x.calls.last().unwrap(), "zcompare 2");
    g.land_building = false;
    g.unit.scale = 0.0;
    let mut x = LogRaster::default();
    x.drawn(true, |d| {
        draw_placement(d, &s, &g);
        0
    });
    assert!(x.calls.is_empty());
}
