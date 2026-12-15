use super::*;
use crate::gfx::raster::LogRaster;

fn reads() -> SceneReads {
    let x = LogRaster::default();
    let mut r = x.scene_reads();
    r.fog = FogAnswer::Computed;
    r
}

#[test]
fn the_getters_follow_the_lists_own_changes() {
    let mut l = DrawList::new(Resources::Log { texture_32bit: false, vertices: Vec::new() }, reads());
    assert_eq!(l.get_fog(), 0);
    l.set_fog(1);
    l.set_zbuffer(3);
    l.set_blending(4, 5);
    l.set_ambient(EeGfxColor { red: 0.5, green: 0.25, blue: 1.0 });
    assert_eq!((l.get_fog(), l.get_zbuffer(), l.get_blending()), (1, 3, (4, 5)));
    assert_eq!(l.get_ambient(), EeGfxColor { red: 0.5, green: 0.25, blue: 1.0 });
    assert_eq!(l.items().len(), 4);
}

#[test]
fn a_lighting_set_up_changes_the_answers_as_the_rasterizer() {
    let mut l = DrawList::new(Resources::Log { texture_32bit: false, vertices: Vec::new() }, reads());
    l.set_fog(1);
    l.lighting(EeGfxLighting::FogOff);
    assert_eq!(l.get_fog(), 0);
    assert_eq!(l.items().last(), Some(&DrawItem::Lighting(EeGfxLighting::FogOff)));
}

#[test]
fn the_fog_factor_is_the_pickers_and_turns_the_fog_off() {
    let mut r = reads();
    r.state.set_fog_range(10.0, 20.0);
    let mut l = DrawList::new(Resources::Log { texture_32bit: false, vertices: Vec::new() }, r);
    let at = Ge3DPoint::new(0.0, 15.0, 0.0);
    // not linear: 1, the fog left as it is
    l.set_fog(2);
    assert_eq!(l.fog_factor(&at, 2), 1.0);
    assert_eq!(l.get_fog(), 2);
    // linear: half way through the range (the identity camera: the distance is y), the fog off
    assert_eq!(l.fog_factor(&at, 1), 0.5);
    assert_eq!(l.get_fog(), 0);
    assert_eq!(l.fog_factor(&Ge3DPoint::new(0.0, 5.0, 0.0), 1), 1.0);
    assert_eq!(l.fog_factor(&Ge3DPoint::new(0.0, 25.0, 0.0), 1), 0.0);
}

#[test]
fn a_replay_logs_what_direct_calls_logged() {
    let m = EeGfxModel::test_loaded(3);
    let t = GeTransformation::IDENTITY;
    let mut x = LogRaster { fog: 1, fog_value: 0.75, ..LogRaster::default() };
    let mut l = DrawList::new(x.resources(), x.scene_reads());
    l.set_alpha_ref(0.5);
    let fog = l.get_fog();
    l.set_zbuffer(2);
    l.lighting(EeGfxLighting::White);
    let value = l.fog_factor(&Ge3DPoint::new(1.0, 2.0, 3.0), fog);
    l.model_transform(m, &t);
    l.model_scale(m, value);
    assert_eq!(l.model_draw(m, 1.0), 0);
    l.sprite(SpriteKind::Ground, &Ge3DPoint::new(1.0, 2.0, 3.0), EeGfxColor::default(), 0.5, 2.0, 1.0, 1.0, 0.0);
    l.set_fog(fog);
    // the lines the rasterizer trait logged for the same calls made directly
    assert_eq!(
        l.log_lines(&mut x),
        [
            "alpharef 0.5",
            "zbuffer 2",
            "lighting White",
            "fogfactor 1 2 3 1",
            "transform 0 0 0",
            "scale 0.75",
            "draw 1",
            "sprite 1 1 2 3 color 0 0 0 rotation 0.5 size 2 1 1 0",
            "fog 1",
        ]
    );
}

#[test]
fn an_operation_without_reads_replays_its_items() {
    let mut x = LogRaster::default();
    let result = x.drawn(false, |l| {
        l.depth_range(0.0, 0.5);
        7
    });
    assert_eq!(result, 7);
    assert_eq!(x.calls, ["depth 0 0.5"]);
}

#[test]
fn raster_text_stops_at_the_first_nul() {
    assert_eq!(visible_text(b""), b"");
    assert_eq!(visible_text("café".as_bytes()), "café".as_bytes());
    assert_eq!(visible_text(b"label\0padding"), b"label");
}
