//! The water pass: its description with no device (the wave, the plan's water polygons, the materials' order, the
//! corners' words, the colour) and its pixels on the fallback adapter.

use super::capture;
use super::sky_tests::{clear_depth, pixel};
use super::targets::FrameTargets;
use super::terrain::*;
use super::terrain_pass::{Kind, TerrainPass};
use super::test_gpu;
use super::textures::{Image, TextureLoad, Textures};
use super::water::*;
use crate::renderer::terrain_visible::{GeVisiblePolygon, GeVisibleVertex, VisiblePlan, WATER_POLYGON_CAPACITY};

const RIPPLE: Ripple = Ripple { time_rate: 1.0, water_height: 0.2, terrain_height: 0.1 };

#[test]
fn the_water_s_surface_is_the_wave_over_sunken_ground_and_half_a_wave_below_zero_at_the_shore() {
    // x * y + time = 0: no wave
    assert_eq!(water_height((0, 5), -2.0, 0.0, RIPPLE), 0.0);
    assert_eq!(water_height((0, 5), 1.0, 0.0, RIPPLE), -0.1, "(0 - 1) x 0.2 / 2");
    // x * y + time = pi / 2: the crest
    let time = std::f32::consts::FRAC_PI_2;
    assert_eq!(water_height((0, 0), -1.0, time, RIPPLE), time.sin() * 0.2);
    assert_eq!(water_height((0, 0), 0.0, time, RIPPLE), (time.sin() - 1.0) * 0.2 * 0.5, "0 is dry ground");
    // the window carries it beside the visibility and the ripple
    assert_eq!(water_texel(0.5, Some(-3.0), 0.25), [0.5, -3.0, 1.0, 0.25]);
    assert_eq!(window_texel(0.5, None), water_texel(0.5, None, 0.0));
}

fn water_polygon(corners: [(u32, u32); 3], alpha: [f32; 3], material: u32) -> GeVisiblePolygon {
    GeVisiblePolygon {
        vertices: corners.map(|(a, b)| GeVisibleVertex { kind: 1, a, b }),
        alpha,
        uv: [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0]],
        uv_set: 1,
        material,
    }
}

fn plan(water: Vec<GeVisiblePolygon>) -> VisiblePlan {
    VisiblePlan {
        rows: vec![0, 0, 4],
        bottom_left_x: 10,
        bottom_left_y: 20,
        tile_width: 4,
        tile_height: 4,
        water_polygons: water,
        ..VisiblePlan::default()
    }
}

#[test]
fn the_plan_s_water_polygons_are_the_water_over_map_points() {
    let p = plan(vec![water_polygon([(1, 1), (0, 1), (0, 0)], [0.5, 0.0, 0.5], 3)]);
    let polygons = water_polygons(&p);
    assert_eq!(polygons.len(), 1);
    let w = polygons[0];
    assert_eq!(w.corners, [CornerAt::Water(11, 21), CornerAt::Water(10, 21), CornerAt::Water(10, 20)]);
    assert_eq!(w.visibility, [Some((11, 21)), Some((10, 21)), Some((10, 20))], "each corner's own point");
    assert_eq!(w.color, [CornerColor::Water; 3]);
    assert_eq!((w.alpha, w.material), ([0.5, 0.0, 0.5], 3));
    assert_eq!(w.uv[0], [1.0, 0.0]);
    // the classic arrays hold 5,000 water polygons
    let many = plan(vec![water_polygon([(0, 0), (1, 0), (0, 1)], [0.5; 3], 0); WATER_POLYGON_CAPACITY + 7]);
    assert_eq!(water_polygons(&many).len(), WATER_POLYGON_CAPACITY);
}

#[test]
fn the_water_is_drawn_by_material_in_list_order_without_the_invisible_shore() {
    let mut textures = Textures::default();
    let image = || Image { width: 1, height: 1, rgba: vec![255; 4] };
    let (a, b) = (textures.insert(image(), TextureLoad::default()), textures.insert(image(), TextureLoad::default()));
    let window =
        WindowUpload { rect: PointRect { x: 10, y: 20, w: 3, h: 3 }, texels: vec![window_texel(1.0, None); 9] };
    let p = plan(vec![
        water_polygon([(0, 0), (1, 0), (0, 1)], [0.5; 3], 1),
        // a shore's corner all at alpha 0, fully visible: the classic skipped it
        water_polygon([(1, 0), (1, 1), (0, 1)], [0.0; 3], 0),
        water_polygon([(1, 1), (2, 1), (1, 2)], [0.0, 0.5, 0.0], 0),
    ]);
    let w = water_draw(&p, &[Some(a), Some(b)], &window, [0.5, 0.25, 1.0]).expect("water");
    assert_eq!(w.color, [0.5, 0.25, 1.0]);
    assert_eq!(
        w.draws,
        vec![
            MaterialDraw { texture: Some(a), corners: 0..3, point_sample: false },
            MaterialDraw { texture: Some(b), corners: 3..6, point_sample: false },
        ]
    );
    assert_eq!(w.corners[0].at, CornerAt::Water(11, 21), "material 0's visible polygon first");
    assert_eq!(w.corners[3].at, CornerAt::Water(10, 20));
    assert_eq!(w.corners[3].alpha, Some(0.5));
    // no visible tile row: no water
    assert_eq!(water_draw(&VisiblePlan::default(), &[Some(a)], &window, [1.0; 3]), None);
    // the lit colour
    assert_eq!(water_color([1.0, 0.5, 1.0], [0.5, 0.5, 0.25]), [0.5, 0.25, 0.25]);
}

#[test]
fn a_water_corner_reads_its_height_and_colour_from_the_frame() {
    let c = TerrainCorner {
        at: CornerAt::Water(3, 4),
        color: CornerColor::Water,
        visibility: Some((3, 4)),
        alpha: Some(0.5),
        uv: [1.0, 0.0],
    };
    let w = c.gpu();
    assert_eq!((f32::from_bits(w[0]), f32::from_bits(w[1])), (3.0, 4.0));
    assert_eq!(w[3], 1 | 8 | 32 | 64, "a point, its visibility, the water's height and colour");
    assert_eq!(w[9], 0);
    let t = TerrainDraw {
        water: Some(WaterDraw { color: [0.25, 0.5, 1.0], ..WaterDraw::default() }),
        ..TerrainDraw::default()
    };
    assert_eq!(uniforms(&t)[44..47], [0.25, 0.5, 1.0]);
    assert_eq!(uniforms(&TerrainDraw::default())[44..47], [0.0; 3]);
}

#[test]
fn the_water_tests_depth_and_does_not_write_it() {
    assert_eq!(Kind::Water.depth(), (false, wgpu::CompareFunction::LessEqual));
    assert_eq!(Kind::Terrain.depth(), (true, wgpu::CompareFunction::LessEqual));
    assert_eq!(Kind::Highlight.depth(), (false, wgpu::CompareFunction::Always));
}

#[test]
fn the_water_pass_blends_its_lit_fogged_colour_over_the_terrain() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 8;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    test_gpu::fill(&gpu, &color, [0, 128, 255, 255]); // orange (BGRA): the terrain under the water
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    clear_depth(&gpu, &depth_view, 1.0);
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };
    let view = PointRect { x: 0, y: 0, w: 2, h: 2 };
    let mut t = TerrainDraw {
        points: (2, 2),
        window: WindowUpload { rect: view, texels: vec![water_texel(1.0, None, -0.1); 4] },
        ..TerrainDraw::default()
    };
    for i in 0..4 {
        t.camera_inverse[i][i] = 1.0;
    }
    t.camera_to_clip = [[2.0, 0.0, 0.0, -1.0], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]];
    t.viewport = [0, 0, size, size];
    let quad = [(0, 0), (1, 0), (0, 1), (1, 0), (1, 1), (0, 1)];
    let corner = |(x, y): (u32, u32)| TerrainCorner {
        at: CornerAt::Water(x, y),
        color: CornerColor::Water,
        visibility: Some((x, y)),
        alpha: Some(0.5),
        uv: [x as f32, y as f32],
    };
    let mut textures = Textures::default();
    let mut pass = TerrainPass::default();
    assert_eq!(pass.draw_water(&t, &mut textures, &targets), 0, "no water");
    t.water = Some(WaterDraw {
        color: [0.0, 1.0, 0.0],
        corners: quad.iter().map(|&p| corner(p)).collect(),
        draws: vec![MaterialDraw { texture: None, corners: 0..6, point_sample: false }],
    });
    assert_eq!(pass.draw_water(&t, &mut textures, &targets), 0, "no terrain drawn yet: no grid");
    pass.draw(&t, &mut textures, &targets);
    assert_eq!(pass.draw_water(&t, &mut textures, &targets), 1);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    // green at alpha 128 (0.5 as a byte) over orange: (127, 192, 0)
    let p = pixel(&pixels, size, 3, 3);
    let near = |a: u8, b: i32| (i32::from(a) - b).abs() <= 1;
    assert!(near(p[2], 127) && near(p[1], 192) && p[0] == 0, "{p:?}");

    // the fog of war darkens the water's colour, not its alpha: half visible, green 128 at alpha 128
    test_gpu::fill(&gpu, &color, [0, 128, 255, 255]);
    t.window.texels = vec![water_texel(0.5, None, -0.1); 4];
    pass.draw(&t, &mut textures, &targets);
    assert_eq!(pass.draw_water(&t, &mut textures, &targets), 1);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    let p = pixel(&pixels, size, 3, 3);
    assert!(near(p[2], 127) && near(p[1], 128) && p[0] == 0, "{p:?}");

    // a nearer scene hides the water
    test_gpu::fill(&gpu, &color, [0, 128, 255, 255]);
    clear_depth(&gpu, &depth_view, 0.25);
    assert_eq!(pass.draw_water(&t, &mut textures, &targets), 1);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 3, 3), [0, 128, 255, 255], "hidden");
}
