//! The terrain pass: its description with no device (the lights, the chunks and what a frame uploads, the window,
//! the polygons by material, the plan's corners, the uniforms) and its pixels on the fallback adapter.

use super::capture;
use super::sky_tests::{clear_depth, pixel};
use super::targets::FrameTargets;
use super::terrain::*;
use super::terrain_pass::TerrainPass;
use super::test_gpu;
use super::textures::{Image, TextureLoad, Textures};
use crate::renderer::terrain_visible::{GeVisiblePolygon, GeVisibleVertex, VisiblePlan};
use ee_base::math::types::Ge3DPoint;

/// A grid of points: heights `z(x, y)`, normals up, colour `color`, every point there but those in `missing`.
struct Grid {
    size: (u32, u32),
    z: fn(u32, u32) -> f32,
    color: [f32; 3],
    missing: Vec<(u32, u32)>,
}

impl TerrainPoints for Grid {
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn point(&self, x: u32, y: u32) -> Option<PointFacts> {
        (!self.missing.contains(&(x, y))).then(|| PointFacts {
            z: (self.z)(x, y),
            normal: [0.0, 0.0, 1.0],
            color: self.color,
        })
    }
}

fn flat(_: u32, _: u32) -> f32 {
    0.0
}

fn sun() -> TerrainLights {
    // a light from straight above, at half; ambient a quarter
    TerrainLights::gather([0.25; 3], [(LIGHT_DIRECTIONAL, [0.5; 3], [0.0, 0.0, -1.0])])
}

#[test]
fn the_lights_are_the_directional_ones_with_a_colour_turned_towards_the_light() {
    let lights = TerrainLights::gather(
        [0.1, 0.2, 0.3],
        [
            (LIGHT_DIRECTIONAL, [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            (1, [1.0; 3], [0.0, 0.0, -1.0]), // a point light: not the terrain's
            (LIGHT_DIRECTIONAL, [0.0; 3], [0.0, 0.0, -1.0]), // black: none
        ],
    );
    assert_eq!(lights.lights, [DirectionalLight { diffuse: [1.0, 0.0, 0.0], to_light: [0.0, 0.0, 1.0] }]);
    assert_eq!(lights.terrain_light([0.0, 0.0, 1.0]), [1.0, 0.2, 0.3], "ambient plus the light, clamped");
    assert_eq!(lights.terrain_light([0.0, 0.0, -1.0]), [0.1, 0.2, 0.3], "a face turned away: the ambient");
    assert_eq!(lights.terrain_light([f32::NAN, 0.0, 0.0]), [0.1, 0.2, 0.3], "a NaN intensity adds nothing");
    assert_eq!(lights.water_light(), [1.0, 0.2, 0.3]);
    assert_eq!(lights.lit([0.0, 0.0, -1.0], [0.5, 0.5, 1.0]), [0.05, 0.1, 0.3]);
}

#[test]
fn a_rectangle_touches_the_chunks_under_it_inside_the_grid() {
    let r = PointRect { x: 60, y: 0, w: 10, h: 65 };
    assert_eq!(r.chunks((200, 200)).collect::<Vec<_>>(), [(0, 0), (1, 0), (0, 1), (1, 1)]);
    assert_eq!(r.chunks((64, 200)).collect::<Vec<_>>(), [(0, 0), (0, 1)], "cut to the grid");
    assert_eq!(PointRect { x: 300, y: 0, w: 5, h: 5 }.chunks((200, 200)).count(), 0);
    assert_eq!(PointRect { x: 0, y: 0, w: 0, h: 5 }.chunks((200, 200)).count(), 0);
}

#[test]
fn chunks_go_up_when_first_seen_and_again_only_when_they_change() {
    let mut grid = Grid { size: (100, 70), z: flat, color: [1.0, 0.5, 0.0], missing: vec![(3, 4)] };
    let mut cache = PointCache::default();
    let view = PointRect { x: 0, y: 0, w: 100, h: 70 };
    let first = cache.refresh(&grid, &sun(), view);
    let rects: Vec<_> = first.iter().map(|c| c.rect).collect();
    assert_eq!(
        rects,
        [
            PointRect { x: 0, y: 0, w: 64, h: 64 },
            PointRect { x: 64, y: 0, w: 36, h: 64 },
            PointRect { x: 0, y: 64, w: 64, h: 6 },
            PointRect { x: 64, y: 64, w: 36, h: 6 },
        ]
    );
    // the lit colour: the colour times ambient plus the sun (0.75)
    assert_eq!(first[0].texels[0], [0.0, 0.75, 0.375, 0.0]);
    assert_eq!(first[0].texels[4 * 64 + 3], [0.0; 4], "no point there");
    assert!(cache.refresh(&grid, &sun(), view).is_empty(), "nothing changed: nothing goes up");
    // the editor raises a point of the last chunk
    grid.z = |x, y| if (x, y) == (70, 66) { 2.0 } else { 0.0 };
    let raised = cache.refresh(&grid, &sun(), view);
    assert_eq!(raised.len(), 1);
    assert_eq!(raised[0].rect, PointRect { x: 64, y: 64, w: 36, h: 6 });
    assert_eq!(raised[0].texels[2 * 36 + 6][0], 2.0);
    // new lights change every chunk
    assert_eq!(cache.refresh(&grid, &TerrainLights::gather([1.0; 3], []), view).len(), 4);
    // a frame whose terrain was not drawn: its chunks go up again
    let lights = TerrainLights::gather([0.5; 3], []);
    let lost = cache.refresh(&grid, &lights, view);
    cache.forget(&lost[..1]);
    assert_eq!(cache.refresh(&grid, &lights, view), lost[..1]);
    // another map size starts over
    grid.size = (64, 64);
    assert_eq!(cache.refresh(&grid, &lights, view).len(), 1);
    assert_eq!(cache.size(), (64, 64));
}

#[test]
fn an_underwater_point_moves_with_the_wave_and_the_window_reads_its_visibility() {
    let ripple = Ripple { time_rate: 1.0, water_height: 0.2, terrain_height: 0.5 };
    assert_eq!(terrain_ripple((3, 4), -0.5, 1.0, ripple), None, "-0.5 is not under water");
    let wave = (12.0f32 + 1.0).sin();
    assert_eq!(terrain_ripple((3, 4), -2.0, 1.0, ripple), Some(-2.0 - wave * 0.5));
    assert_eq!(window_texel(0.5, None), [0.5, 0.0, 0.0, 0.0]);
    assert_eq!(window_texel(1.0, Some(-3.0)), [1.0, -3.0, 1.0, 0.0]);
    let window = WindowUpload {
        rect: PointRect { x: 10, y: 20, w: 2, h: 2 },
        texels: vec![
            window_texel(0.0, None),
            window_texel(0.25, None),
            window_texel(0.5, None),
            window_texel(1.0, None),
        ],
    };
    assert_eq!(window.visibility(11, 20), 0.25);
    assert_eq!(window.visibility(10, 21), 0.5);
    assert_eq!(window.visibility(9, 20), 1.0, "outside the window: fully visible");
}

fn polygon(points: [(u32, u32); 3], alpha: [f32; 3], material: u32) -> PlannedPolygon {
    PlannedPolygon {
        corners: points.map(|(x, y)| CornerAt::Point(x, y)),
        visibility: points.map(Some),
        color: [CornerColor::Lit; 3],
        alpha,
        uv: [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0]],
        material,
    }
}

#[test]
fn polygons_are_drawn_by_material_in_the_map_s_order_without_the_invisible_ones() {
    let mut textures = Textures::default();
    let grass = textures.insert(Image { width: 1, height: 1, rgba: vec![0, 255, 0, 255] }, TextureLoad::default());
    let window = WindowUpload {
        rect: PointRect { x: 0, y: 0, w: 2, h: 2 },
        texels: vec![
            window_texel(1.0, None),
            window_texel(1.0, None),
            window_texel(1.0, None),
            window_texel(0.5, None),
        ],
    };
    let a = [(0, 0), (1, 0), (0, 1)];
    let b = [(1, 0), (1, 1), (0, 1)];
    let polygons = [
        polygon(a, [1.0; 3], 1),
        polygon(a, [0.0; 3], 2),  // transparent and fully visible: skipped
        polygon(b, [0.0; 3], 2),  // transparent, but (1, 1) is half fogged: drawn
        polygon(b, [-1.0; 3], 0), // the fog's own alpha
    ];
    let order = material_order(&[(None, 0), (Some(grass), 2), (Some(grass), 1)], false);
    let (corners, draws) = corners_by_material(&polygons, &order, &window);
    assert_eq!(
        draws,
        [
            MaterialDraw { texture: None, corners: 0..3, point_sample: false },
            MaterialDraw { texture: Some(grass), corners: 3..6, point_sample: false },
            MaterialDraw { texture: Some(grass), corners: 6..9, point_sample: false },
        ]
    );
    assert_eq!(corners[0].alpha, None, "a negative alpha is the fog's");
    assert_eq!(corners[3].at, CornerAt::Point(1, 0), "material 2's drawn polygon");
    assert_eq!(corners[6].alpha, Some(1.0));
    // the space map's cliffs (materials 1..8) first
    let map = [(None, 0), (Some(grass), 9), (Some(grass), 3)];
    assert_eq!(material_order(&map, true), [(Some(grass), 3), (None, 0), (Some(grass), 9)]);
    // the classic arrays' capacity
    let many = vec![polygon(a, [1.0; 3], 0); POLYGON_CAPACITY + 5];
    let (corners, _) = corners_by_material(&many, &[(None, 0)], &window);
    assert_eq!(corners.len(), POLYGON_CAPACITY * 3);
}

#[test]
fn the_plan_s_corners_are_map_points_skirts_and_cliffs() {
    let vertex = |kind, a, b| GeVisibleVertex { kind, a, b };
    let plan = VisiblePlan {
        rows: vec![5, 10, 12],
        bottom_left_x: 10,
        bottom_left_y: 5,
        tile_width: 2,
        tile_height: 0,
        terrain_polygons: vec![GeVisiblePolygon {
            vertices: [vertex(0, 1, 0), vertex(2, 0, 0), vertex(3, 0, 0)],
            alpha: [1.0, -1.0, 0.5],
            uv: [[0.5; 2]; 3],
            uv_set: 0,
            material: 4,
        }],
        edge_points: vec![Ge3DPoint { x: 1.0, y: 2.0, z: -3.0 }],
        cliff_points: vec![Ge3DPoint { x: 4.0, y: 5.0, z: 6.0 }],
        cliff_links: vec![2, 1],
        ..VisiblePlan::default()
    };
    let p = plan_polygons(&plan)[0];
    assert_eq!(
        p.corners,
        [CornerAt::Point(11, 5), CornerAt::World([1.0, 2.0, -3.0]), CornerAt::World([4.0, 5.0, 6.0])]
    );
    assert_eq!(p.color, [CornerColor::Lit, CornerColor::Black, CornerColor::White]);
    assert_eq!(p.visibility, [Some((11, 5)), None, Some((12, 6))], "a cliff follows its terrain point");
    assert_eq!(p.uv, [[0.0; 2]; 3], "a skirt's leftover coordinates: untextured, read as 0");
    assert_eq!((p.alpha, p.material), ([1.0, -1.0, 0.5], 4));
    assert_eq!(plan_window(&plan, (100, 100)), Some(PointRect { x: 10, y: 5, w: 4, h: 2 }));
    assert_eq!(plan_window(&plan, (12, 100)), Some(PointRect { x: 10, y: 5, w: 2, h: 2 }), "cut to the grid");
    assert_eq!(plan_window(&VisiblePlan::default(), (100, 100)), None, "no visible row");
}

#[test]
fn corners_cross_to_the_gpu_as_ten_words() {
    let c = TerrainCorner {
        at: CornerAt::Point(3, 4),
        color: CornerColor::White,
        visibility: Some((5, 6)),
        alpha: None,
        uv: [0.25, 0.5],
    };
    let w = c.gpu();
    assert_eq!((f32::from_bits(w[0]), f32::from_bits(w[1])), (3.0, 4.0));
    assert_eq!(w[3], 1 | (2 << 1) | 8 | 16);
    assert_eq!((w[4], w[5]), (5, 6));
    assert_eq!((f32::from_bits(w[7]), f32::from_bits(w[8])), (0.25, 0.5));
    let world = TerrainCorner { at: CornerAt::World([1.0, 2.0, 3.0]), visibility: None, alpha: Some(0.5), ..c };
    let w = world.gpu();
    assert_eq!(f32::from_bits(w[2]), 3.0);
    assert_eq!(w[3], 2 << 1);
    assert_eq!(f32::from_bits(w[6]), 0.5);
}

#[test]
fn the_empty_view_is_twelve_black_corners_in_front_of_the_camera() {
    let camera = [[1.0, 0.0, 0.0, 10.0], [0.0, 1.0, 0.0, 20.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let corners = black_quads(&camera, 100.0);
    assert_eq!(corners.len(), 12);
    assert!(corners.iter().all(|c| c.color == CornerColor::Black && c.alpha == Some(1.0) && c.visibility.is_none()));
    // the first corner: the near row's left (forward 7.07 from the camera, 1000 to the left)
    assert_eq!(corners[0].at, CornerAt::World([-990.0, 27.071067, 0.0]));
}

#[test]
fn the_uniforms_hold_the_matrices_by_columns_the_pixel_bias_and_fog() {
    let mut t = TerrainDraw::default();
    t.camera_inverse[0][3] = 7.0;
    t.camera_to_clip[2][1] = 3.0;
    t.viewport = [0, 0, 200, 100];
    t.sampler = TerrainSampler::for_settings(false, 0);
    t.fog = Some(Fog { start: 10.0, end: 20.0, color: [255, 0, 51] });
    let u = uniforms(&t);
    assert_eq!(u[12], 7.0, "the translation column");
    assert_eq!(u[16 + 4 + 2], 3.0);
    assert_eq!(u[32..35], [0.005, 0.01, -1.0]);
    assert_eq!(u[36..39], [10.0, 20.0, 1.0]);
    assert_eq!(u[40..43], [1.0, 0.0, 0.2]);
    assert_eq!(uniforms(&TerrainDraw::default())[38], 0.0, "no fog");
    assert_eq!(
        TerrainSampler::for_settings(true, 0),
        TerrainSampler { mip_linear: true, anisotropy: 1, lod_bias: -1.0 }
    );
    assert_eq!(TerrainSampler::for_settings(false, 2).anisotropy, 8);
}

/// Camera space to clip space for the pixel tests: x and y over -1..1 as the points' 0..1, depth 0.5.
fn flat_camera(t: &mut TerrainDraw, size: u32) {
    for i in 0..4 {
        t.camera_inverse[i][i] = 1.0;
    }
    t.camera_to_clip = [[2.0, 0.0, 0.0, -1.0], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]];
    t.viewport = [0, 0, size, size];
}

#[test]
fn the_terrain_pass_draws_lit_fogged_and_blended_from_its_textures() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 8;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]); // blue (BGRA)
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
    // a 2 x 2 grid of points, orange, lit fully; the top-right point half fogged
    let grid = Grid { size: (2, 2), z: flat, color: [1.0, 0.5, 0.0], missing: vec![] };
    let mut cache = PointCache::default();
    let view = PointRect { x: 0, y: 0, w: 2, h: 2 };
    let mut t = TerrainDraw {
        points: (2, 2),
        chunks: cache.refresh(&grid, &TerrainLights::gather([1.0; 3], []), view),
        window: WindowUpload { rect: view, texels: vec![window_texel(1.0, None); 4] },
        ..TerrainDraw::default()
    };
    flat_camera(&mut t, size);
    let quad = [(0, 0), (1, 0), (0, 1), (1, 0), (1, 1), (0, 1)];
    let corner = |(x, y): (u32, u32), alpha| TerrainCorner {
        at: CornerAt::Point(x, y),
        color: CornerColor::Lit,
        visibility: Some((x, y)),
        alpha,
        uv: [x as f32, y as f32],
    };
    // an untextured opaque layer, then a texture (left texel opaque green, right transparent) over it
    let mut textures = Textures::default();
    let image = Image { width: 2, height: 1, rgba: [[0u8, 255, 0, 255], [0, 255, 0, 0]].concat() };
    let half = textures.insert(image, TextureLoad::default());
    t.corners = quad.iter().map(|&p| corner(p, Some(1.0))).chain(quad.iter().map(|&p| corner(p, Some(1.0)))).collect();
    t.draws = vec![
        MaterialDraw { texture: None, corners: 0..6, point_sample: false },
        MaterialDraw { texture: Some(half), corners: 6..12, point_sample: false },
    ];
    let mut pass = TerrainPass::default();
    assert_eq!(pass.draw(&t, &mut textures, &targets), 2);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    // texture x vertex colour: green x orange = (0, 128, 0) on the left; the right shows the orange below
    assert_eq!(pixel(&pixels, size, 0, 4), [0, 128, 0, 255], "BGRA: the green texel modulated by orange");
    assert_eq!(pixel(&pixels, size, 7, 4)[..3], [0, 128, 255], "the transparent texel: the orange layer");

    // the fog of war: every point at a quarter, the fog's own black alpha over the lit layer
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    t.chunks.clear();
    t.window.texels = vec![window_texel(0.25, None); 4];
    t.corners = quad.iter().map(|&p| corner(p, Some(1.0))).chain(quad.iter().map(|&p| corner(p, None))).collect();
    t.draws = vec![
        MaterialDraw { texture: None, corners: 0..6, point_sample: false },
        MaterialDraw { texture: None, corners: 6..12, point_sample: false },
    ];
    assert_eq!(pass.draw(&t, &mut textures, &targets), 2);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    // the layer: orange x 0.25 = (64, 32, 0); then black at alpha 191/255 over it
    let p = pixel(&pixels, size, 3, 3);
    let expected = |c: f32| (c * (1.0 - 191.0 / 255.0)).round() as i32;
    assert!((i32::from(p[2]) - expected(64.0)).abs() <= 1, "{p:?}");
    assert!((i32::from(p[1]) - expected(32.0)).abs() <= 1, "{p:?}");

    // the depth test: a nearer scene hides the terrain; the linear fog over the view's depth (camera y)
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 0.25);
    assert_eq!(pass.draw(&t, &mut textures, &targets), 2);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 3, 3), [255, 0, 0, 255], "hidden");
    clear_depth(&gpu, &depth_view, 1.0);
    t.window.texels = vec![window_texel(1.0, None); 4];
    t.corners.truncate(6);
    t.draws.truncate(1);
    // the fog from camera y 0.5 to 1, per corner (the vertex fog), interpolated: the top rows (y near 1) mostly
    // fogged towards white, the bottom ones little
    t.fog = Some(Fog { start: 0.5, end: 1.0, color: [255, 255, 255] });
    assert_eq!(pass.draw(&t, &mut textures, &targets), 1);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    let far = pixel(&pixels, size, 3, 0);
    assert!(far[0] > 200 && far[2] == 255, "camera y near 1: mostly fog {far:?}");
    let near = pixel(&pixels, size, 3, 7);
    assert!(near[0] < 64 && near[2] == 255, "camera y near 0: little fog {near:?}");
}

#[test]
fn a_new_grid_size_makes_the_textures_again() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let (color, depth) = test_gpu::target(&gpu, (4, 4));
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (4, 4),
        logical: (4, 4),
    };
    let mut pass = TerrainPass::default();
    let mut textures = Textures::default();
    assert!(!pass.holds((3, 3)));
    let t = TerrainDraw { points: (3, 3), ..TerrainDraw::default() };
    assert_eq!(pass.draw(&t, &mut textures, &targets), 0, "nothing to draw");
    assert!(pass.holds((3, 3)));
    let t = TerrainDraw { points: (5, 2), ..TerrainDraw::default() };
    pass.draw(&t, &mut textures, &targets);
    assert!(pass.holds((5, 2)) && !pass.holds((3, 3)));
}

#[test]
fn a_texture_without_alpha_is_opaque_whatever_its_file_says() {
    let image = Image { width: 2, height: 1, rgba: vec![10, 20, 30, 0, 40, 50, 60, 7] };
    let opaque = TextureLoad { opaque: true, ..TextureLoad::default() };
    assert_eq!(super::textures::levels(image.clone(), opaque)[0].rgba, [10, 20, 30, 255, 40, 50, 60, 255]);
    assert_eq!(super::textures::levels(image.clone(), TextureLoad::default())[0], image);
}

#[test]
fn a_highlight_covers_the_valid_tiles_with_four_visible_corners() {
    // tiles 0..=2 x 0..=1; point (3, 0) not visible, tile (1, 1) not valid; the window's last tile column is 2
    let visible = |x: u32, y: u32| (x, y) != (3, 0);
    let valid = |x: u32, y: u32| (x, y) != (1, 1);
    let corners = highlight_corners([0, 0, 2, 1], [1.0, 0.5, 0.0], 0.5, (0, 0, 2, 5), visible, valid);
    let tiles: Vec<_> = corners
        .chunks(6)
        .map(|c| match c[0].at {
            CornerAt::Point(x, y) => (x, y),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(tiles, [(0, 0), (1, 0), (0, 1), (2, 1)]);
    assert_eq!(corners[0].color, CornerColor::Constant([255, 128, 0]));
    assert_eq!(corners[0].alpha, Some(128.0 / 255.0), "the opacity as the classic's byte");
    let order: Vec<_> = corners[..6].iter().map(|c| c.at).collect();
    let p = CornerAt::Point;
    assert_eq!(order, [p(0, 0), p(0, 1), p(1, 0), p(0, 1), p(1, 1), p(1, 0)]);
    assert_eq!(corners[0].gpu()[9], u32::from_le_bytes([255, 128, 0, 0]), "the colour in the tenth word");
    assert!(highlight_corners([0, 0, 2, 1], [1.0; 3], 1.0, (5, 5, 9, 9), |_, _| true, |_, _| true).is_empty());
}

#[test]
fn highlights_are_drawn_over_the_terrain_without_the_depth_test() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 8;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    clear_depth(&gpu, &depth_view, 0.0); // everything nearer than the terrain
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };
    let grid = Grid { size: (2, 2), z: flat, color: [1.0; 3], missing: vec![] };
    let mut cache = PointCache::default();
    let view = PointRect { x: 0, y: 0, w: 2, h: 2 };
    let mut t = TerrainDraw {
        points: (2, 2),
        chunks: cache.refresh(&grid, &TerrainLights::gather([1.0; 3], []), view),
        window: WindowUpload { rect: view, texels: vec![window_texel(1.0, None); 4] },
        ..TerrainDraw::default()
    };
    flat_camera(&mut t, size);
    t.highlights = highlight_corners([0, 0, 0, 0], [0.0, 1.0, 0.0], 1.0, (0, 0, 1, 1), |_, _| true, |_, _| true);
    let mut pass = TerrainPass::default();
    let mut textures = Textures::default();
    assert_eq!(pass.draw(&t, &mut textures, &targets), 1);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 4, 4), [0, 255, 0, 255], "opaque green over the blue, depth ignored");
}

#[test]
fn terrain_grid_emits_two_red_edges_per_visible_tile() {
    // 2x2 tiles (0..2, 0..2); point (2, 0) not visible -> tile (1, 0) skipped
    let visible = |x: u32, y: u32| (x, y) != (2, 0);
    let corners = grid_corners((0, 0, 2, 2), visible);
    assert_eq!(corners.len(), 3 * 4, "3 visible tiles x 4 vertices (2 edges each)");
    let p = CornerAt::Point;
    let first_tile: Vec<_> = corners[..4].iter().map(|c| c.at).collect();
    assert_eq!(first_tile, [p(0, 0), p(0, 1), p(0, 0), p(1, 0)]);
    assert!(corners.iter().all(|c| c.color == CornerColor::Constant([255, 0, 0]) && c.alpha == Some(1.0)));
    assert!(corners.iter().all(|c| c.visibility.is_none()));
}

#[test]
fn grid_lines_filter_bounds_clamp_underwater_height_and_cap_at_1200() {
    let lines = [
        [0, 0, 1, 1], // valid, z1=-3 -> 0, z2=2 -> 2
        [0, 0, 5, 0], // x2 out of bounds
        [0, 0, 1, 0], // (1, 0) invisible
    ];
    let visible = |x: u32, y: u32| (x, y) != (1, 0);
    let height = |x: u32, y: u32| if (x, y) == (0, 0) { -3.0 } else { 2.0 };
    let corners = grid_line_corners(&lines, 0.25, true, (0, 0, 3, 3), visible, height);
    assert_eq!(corners.len(), 2);
    assert_eq!(corners[0].at, CornerAt::World([0.0, 0.0, 0.0]));
    assert_eq!(corners[0].uv, [0.0, 0.25]);
    assert_eq!(corners[0].color, CornerColor::White);
    assert_eq!(corners[1].at, CornerAt::World([1.0, 1.0, 2.0]));
    assert_eq!(corners[1].uv, [0.0, 1.25]);

    // Untextured fallback uses red
    let untex = grid_line_corners(&[[0, 0, 1, 1]], 0.0, false, (0, 0, 3, 3), |_, _| true, |_, _| 0.0);
    assert_eq!(untex[0].color, CornerColor::Constant([255, 0, 0]));

    // Cap at MAX_GRID_LINES (1200)
    let many = vec![[0, 0, 1, 1]; MAX_GRID_LINES + 50];
    let capped = grid_line_corners(&many, 0.0, false, (0, 0, 3, 3), |_, _| true, |_, _| 0.0);
    assert_eq!(capped.len(), MAX_GRID_LINES * 2);
}

#[test]
fn polyline_3d_advances_and_wraps_texture_v() {
    assert!(polyline_3d_corners(&[[0.0, 0.0, 0.0, 0.5]], 0.0, false).is_empty());
    let pts = [[0.0, 0.0, 1.0, 0.75], [1.0, 0.0, 1.0, 0.75], [2.0, 0.0, 1.0, 0.0]];
    let corners = polyline_3d_corners(&pts, 0.5, true);
    assert_eq!(corners.len(), 4);
    assert_eq!(corners[0].uv, [0.0, 0.5]);
    assert_eq!(corners[1].uv, [0.0, 1.25]);
    // 1.25 > 1.0 wraps by subtracting floor(1.25) = 1.0 -> 0.25
    assert_eq!(corners[2].uv, [0.0, 0.25]);
    assert_eq!(corners[3].uv, [0.0, 1.0]);
}

#[test]
fn terrain_grid_and_grid_lines_draw_with_depth_less_at_zero() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 16;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };
    let grid = Grid { size: (3, 3), z: flat, color: [1.0; 3], missing: vec![] };
    let mut cache = PointCache::default();
    let view = PointRect { x: 0, y: 0, w: 3, h: 3 };
    let mut t = TerrainDraw {
        points: (3, 3),
        chunks: cache.refresh(&grid, &TerrainLights::gather([1.0; 3], []), view),
        window: WindowUpload { rect: view, texels: vec![window_texel(1.0, None); 9] },
        ..TerrainDraw::default()
    };
    // Map x, y in 0..2 to clip -1..1 so tile (1, 1)'s edges lie right through the middle of the target
    t.camera_inverse = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    t.camera_to_clip = [[1.0, 0.0, 0.0, -1.0], [0.0, 1.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]];
    t.viewport = [0, 0, size, size];
    let mut textures = Textures::default();
    let cyan_tex = textures.insert(Image { width: 1, height: 1, rgba: vec![0, 255, 255, 255] }, TextureLoad::default());
    let grid_v = grid_corners((0, 0, 2, 2), |_, _| true);
    let g_end = grid_v.len() as u32;
    let line_v = grid_line_corners(&[[0, 0, 2, 2]], 0.0, true, (0, 0, 3, 3), |_, _| true, |_, _| 0.0);
    let l_end = g_end + line_v.len() as u32;
    t.grid_corners.extend(grid_v);
    t.grid_corners.extend(line_v);
    t.grid_draws.push(LineDraw { texture: None, corners: 0..g_end });
    t.grid_draws.push(LineDraw { texture: Some(cyan_tex), corners: g_end..l_end });

    // Depth buffer = 0.5 (> 0.0): depth_range 0..0 with LESS passes -> grid lines draw (BGRA readback)
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 0.5);
    let mut pass = TerrainPass::default();
    assert_eq!(pass.draw(&t, &mut textures, &targets), 2);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    let has_red = pixels.as_chunks::<4>().0.iter().any(|p| p[2] > 200 && p[1] == 0 && p[0] == 0);
    let has_cyan = pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 200 && p[1] > 200 && p[2] == 0);
    assert!(has_red, "editor grid draws red edges");
    assert!(has_cyan, "textured grid-run line draws with AreaEffect texture colour");

    // Depth buffer = 0.0 (UI panel cleared z to 0.0): depth_range 0..0 with LESS fails -> nothing drawn
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 0.0);
    assert_eq!(pass.draw(&t, &mut textures, &targets), 2);
    let clipped = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert!(
        clipped.as_chunks::<4>().0.iter().all(|p| *p == [0, 0, 0, 255]),
        "grid and grid lines are clipped where z buffer is 0.0"
    );
}
