//! The ground shadows pass (R3.5): CPU frame-description tests (unit square, height fade, render state, camera
//! preservation) and fallback-adapter GPU pixel tests (alpha blending, depth-test-only without depth writes, occlusion
//! by closer geometry).

use super::capture;
use super::model_pass::ModelPass;
use super::models::*;
use super::shadows::*;
use super::sky_tests::{clear_depth, pixel};
use super::targets::FrameTargets;
use super::terrain::{Fog, TerrainSampler};
use super::test_gpu;
use super::textures::Textures;

const IDENTITY: [[f32; 4]; 4] =
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

#[test]
fn static_shadow_mesh_is_a_white_unit_square() {
    let mesh = static_shadow_mesh();
    assert_eq!(mesh.vertex_count, 4);
    assert_eq!(mesh.frame_count, 1);
    assert_eq!(mesh.vertices[0].position, [-0.5, 0.5, 0.0]);
    assert_eq!(mesh.vertices[3].position, [0.5, -0.5, 0.0]);
    assert_eq!(mesh.vertices[0].uv, [0.0, 0.0]);
    assert_eq!(mesh.vertices[3].uv, [1.0, 1.0]);
    assert_eq!(mesh.indices, vec![0, 3, 1, 0, 2, 3]);
    assert_eq!(mesh.lods.len(), 1);
    assert_eq!(mesh.lods[0], 0..6);
    assert!(mesh.vertices.iter().all(|v| v.color == 0xffff_ffff && v.normal == [0.0, 0.0, 1.0]));
}

#[test]
fn unit_shadow_scale_fades_with_height_and_vanishes_at_ten() {
    assert_eq!(unit_shadow_scale(2.0, 4.0, 0.5, 0.0, 0.0), Some(0.25));
    // below ground: fade clamped to 1.0
    assert_eq!(unit_shadow_scale(2.0, 4.0, 0.5, 1.0, 3.0), Some(0.25));
    // height 5 -> fade 0.5 -> 0.125
    assert_eq!(unit_shadow_scale(2.0, 4.0, 0.5, 5.0, 0.0), Some(0.125));
    // height 10 -> vanishes
    assert_eq!(unit_shadow_scale(2.0, 4.0, 0.5, 12.0, 2.0), None);
    // non-positive or NaN shadow_scale casts none
    assert_eq!(unit_shadow_scale(2.0, 4.0, 0.0, 0.0, 0.0), None);
    assert_eq!(unit_shadow_scale(2.0, 4.0, f32::NAN, 0.0, 0.0), None);
}

#[test]
fn shadow_state_uses_alpha_blend_depth_test_only_and_no_culling() {
    let fog = Some(Fog { start: 10.0, end: 50.0, color: [10, 20, 30] });
    let s = shadow_state(fog, 0.5);
    assert_eq!(s.blend, Blend::Alpha);
    assert_eq!(s.depth, Depth { test: Some(Compare::LessEqual), write: false, range: (0.0, 1.0) });
    assert_eq!(s.culling, 0);
    assert!(!s.vertex_color);
    assert_eq!(s.alpha_test, Some((Compare::Greater, 0.0)));
    assert_eq!(s.fog, fog);
    let l = s.lighting.expect("white lighting enabled");
    assert!(l.lights.is_empty());
    assert!((l.ambient[0] - 128.0 / 255.0).abs() < 1e-4);
}

#[test]
fn take_draws_preserves_camera_and_clears_pieces() {
    let mut sd = ShadowDraws::default();
    sd.draws.viewport = [0, 0, 640, 480];
    sd.draws.camera_inverse = IDENTITY;
    sd.draws.camera_to_clip = IDENTITY;
    let st = sd.draws.state(shadow_state(None, 1.0));
    sd.draws.pieces.push(ModelPiece {
        mesh: MeshTable::default().id(MeshKey::default(), static_shadow_mesh),
        indices: 0..6,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world: IDENTITY,
        texture: None,
        diffuse: [0.0, 0.0, 0.0, 0.5],
        ambient: [0.0, 0.0, 0.0],
        specular: [0.0; 3],
        specular_power: 0.0,
        mip_map_bias: 0.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
        state: st,
    });
    assert_eq!(sd.len(), 1);
    let taken = sd.take_draws();
    assert_eq!(taken.pieces.len(), 1);
    assert!(sd.is_empty());
    assert_eq!(sd.draws.viewport, [0, 0, 640, 480]);
    assert_eq!(sd.draws.camera_inverse, IDENTITY);
}

#[test]
fn ground_shadow_blends_without_writing_depth_and_respects_depth_test() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = (32, 32);
    let (color, depth) = test_gpu::target(&gpu, size);
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    // green background: BGRA = [0, 200, 0, 255]
    test_gpu::fill(&gpu, &color, [0, 200, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);

    let mut meshes = MeshTable::default();
    let mut textures = Textures::default();
    let mut pass = ModelPass::default();
    let quad = meshes.id(
        MeshKey { name: b"StaticShadow".to_vec(), vertices: 4, frames: 1, polygons: 2, ..Default::default() },
        static_shadow_mesh,
    );

    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: wgpu::TextureFormat::Bgra8Unorm,
        depth: Some(&depth_view),
        logical: size,
        physical: size,
    };

    // Place a 2x2 black shadow quad covering the full clip-space target at z = 0.5 (depth 0.5), opacity 0.5.
    let mut world = IDENTITY;
    world[0][0] = 2.0;
    world[1][1] = 2.0;
    world[2][3] = 0.5;
    let mut draws = ModelDraws {
        camera_inverse: IDENTITY,
        camera_to_clip: IDENTITY,
        viewport: [0, 0, size.0, size.1],
        pieces: Vec::new(),
        states: Vec::new(),
    };
    let st = draws.state(shadow_state(None, 1.0));
    draws.pieces.push(ModelPiece {
        mesh: quad,
        indices: 0..6,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world,
        texture: None,
        diffuse: [0.0, 0.0, 0.0, 0.5],
        ambient: [0.0, 0.0, 0.0],
        specular: [0.0; 3],
        specular_power: 0.0,
        mip_map_bias: 0.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
        state: st,
    });
    assert_eq!(pass.draw(&draws, TerrainSampler::default(), &mut meshes, &mut textures, &targets), 1);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    let mid = pixel(&px, size.0, 16, 16);
    // 50% black over green 200 -> green ~100
    assert!((i32::from(mid[1]) - 100).abs() <= 2, "shadow should darken green to ~100, got {mid:?}");

    // Now draw an opaque red quad BEHIND the shadow at z = 0.7 with depth test enabled.
    // Because the shadow did NOT write depth, the depth buffer is still 1.0 and red must pass!
    let mut behind_world = IDENTITY;
    behind_world[0][0] = 2.0;
    behind_world[1][1] = 2.0;
    behind_world[2][3] = 0.7;
    let mut behind = ModelDraws {
        camera_inverse: IDENTITY,
        camera_to_clip: IDENTITY,
        viewport: [0, 0, size.0, size.1],
        pieces: Vec::new(),
        states: Vec::new(),
    };
    let opaque_st = behind.state(ModelState {
        depth: Depth { test: Some(Compare::LessEqual), write: true, range: (0.0, 1.0) },
        ..shadow_state(None, 1.0)
    });
    behind.pieces.push(ModelPiece {
        mesh: quad,
        indices: 0..6,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world: behind_world,
        texture: None,
        diffuse: [1.0, 0.0, 0.0, 1.0],
        ambient: [1.0, 0.0, 0.0],
        specular: [0.0; 3],
        specular_power: 0.0,
        mip_map_bias: 0.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
        state: opaque_st,
    });
    assert_eq!(pass.draw(&behind, TerrainSampler::default(), &mut meshes, &mut textures, &targets), 1);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    let mid = pixel(&px, size.0, 16, 16);
    // BGRA red = [0, 0, 255, 255]
    assert!(
        mid[2] >= 250 && mid[1] <= 5,
        "red behind shadow should pass depth test (shadow wrote no depth), got {mid:?}"
    );
}
