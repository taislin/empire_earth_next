//! The effects pass (R3.6): CPU frame-description tests (quad winding, interleaved op order, uniform packing, camera
//! preservation) and fallback-adapter GPU pixel tests (additive camera batch, alpha-blended ground batch, alpha test,
//! linear fog).

use super::capture;
use super::effect_pass::EffectPass;
use super::effects::*;
use super::models::{AddressMode, Blend, Compare, Depth, Lighting, ModelState, StageOp};
use super::sky_tests::{clear_depth, pixel};
use super::targets::FrameTargets;
use super::terrain::Fog;
use super::test_gpu;
use super::textures::Textures;

const IDENTITY: [[f32; 4]; 4] =
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn quad_verts(x0: f32, y0: f32, x1: f32, y1: f32, z: f32, argb: u32) -> [EffectVertex; 4] {
    [
        EffectVertex { position: [x0, y0, z], color: argb, uv: [0.0, 0.0] },
        EffectVertex { position: [x1, y0, z], color: argb, uv: [1.0, 0.0] },
        EffectVertex { position: [x1, y1, z], color: argb, uv: [1.0, 1.0] },
        EffectVertex { position: [x0, y1, z], color: argb, uv: [0.0, 1.0] },
    ]
}

fn effect_state(blend: Blend, fog: Option<Fog>, alpha_ref: f32) -> ModelState {
    ModelState {
        lighting: Some(Lighting { ambient: [1.0, 1.0, 1.0], lights: Vec::new() }),
        vertex_color: true,
        fog,
        blend,
        depth: Depth { test: Some(Compare::LessEqual), write: false, range: (0.0, 1.0) },
        alpha_test: Some((Compare::Greater, alpha_ref)),
        culling: 0,
        color_key: false,
        specular: false,
    }
}

#[test]
fn quad_indices_match_classic_winding() {
    assert_eq!(quad_indices(2), vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]);
}

#[test]
fn effect_draws_preserves_interleaved_submission_order() {
    let mut d = EffectDraws::default();
    d.record_models(0, 2);
    d.push_quad_batch(
        EffectBatchKind::GroundBlended,
        &quad_verts(-1.0, -1.0, 1.0, 1.0, 0.5, 0xffff_ffff),
        None,
        effect_state(Blend::Alpha, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    d.record_models(2, 3);
    // contiguous model range merges with previous Models op
    d.record_models(3, 5);
    d.push_quad_batch(
        EffectBatchKind::CameraAdditive,
        &quad_verts(-1.0, -1.0, 1.0, 1.0, 0.5, 0xffff_ffff),
        None,
        effect_state(Blend::Add, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    assert_eq!(d.ops, vec![EffectOp::Models(0..2), EffectOp::Quads(0), EffectOp::Models(2..5), EffectOp::Quads(1)]);
    assert_eq!(d.batches.len(), 2);
    assert_eq!(d.quad_vertices.len(), 8);
}

#[test]
fn draw_order_puts_additive_glows_after_blended_smoke_and_models() {
    // the stone-volcano-later crater's pass 6 as the Windows heap ordered its textures: the lava glow first
    let quad = quad_verts(-1.0, -1.0, 1.0, 1.0, 0.5, 0xffff_ffff);
    let push = |d: &mut EffectDraws, kind, blend| {
        d.push_quad_batch(
            kind,
            &quad,
            None,
            effect_state(blend, None, 0.0),
            0.0,
            AddressMode::Wrap,
            StageOp::Modulate,
            StageOp::Modulate,
        )
    };
    let mut d = EffectDraws::default();
    push(&mut d, EffectBatchKind::CameraAdditive, Blend::Add); // sfx_lavaglow
    push(&mut d, EffectBatchKind::GroundBlended, Blend::Alpha); // sfx_smokepuff
    d.record_models(0, 1);
    push(&mut d, EffectBatchKind::CameraAdditive, Blend::Add); // sfx_firetrail
    push(&mut d, EffectBatchKind::GroundBlended, Blend::Alpha);
    assert_eq!(
        d.ops,
        vec![EffectOp::Quads(0), EffectOp::Quads(1), EffectOp::Models(0..1), EffectOp::Quads(2), EffectOp::Quads(3)]
    );
    // the smoke and the model keep their order, the glows follow in theirs
    assert_eq!(
        d.draw_order(),
        vec![EffectOp::Quads(1), EffectOp::Models(0..1), EffectOp::Quads(3), EffectOp::Quads(0), EffectOp::Quads(2)]
    );
    // an additive batch that writes depth stays where it was submitted
    let mut d = EffectDraws::default();
    let mut writing = effect_state(Blend::Add, None, 0.0);
    writing.depth.write = true;
    d.push_quad_batch(
        EffectBatchKind::CameraAdditive,
        &quad,
        None,
        writing,
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    push(&mut d, EffectBatchKind::GroundBlended, Blend::Alpha);
    assert_eq!(d.draw_order(), vec![EffectOp::Quads(0), EffectOp::Quads(1)]);
}

#[test]
fn additive_glow_over_blended_smoke_keeps_its_red_whatever_the_submission_order() {
    // GPU: a red additive glow and a half-opaque grey smoke quad over black, submitted glow first (the order the
    // Windows heap gave the crater's pass); drawn in draw_order the glow's red is added over the smoke
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = (8, 8);
    let (color, depth) = test_gpu::target(&gpu, size);
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    let mut pass = EffectPass::default();
    let mut textures = Textures::default();
    let mut d = EffectDraws::default();
    d.models.camera_inverse = IDENTITY;
    d.models.camera_to_clip = IDENTITY;
    d.models.viewport = [0, 0, size.0, size.1];
    let full = |argb| quad_verts(-1.0, -1.0, 1.0, 1.0, 0.5, argb);
    d.push_quad_batch(
        EffectBatchKind::CameraAdditive,
        &full(0xffc8_0000),
        None,
        effect_state(Blend::Add, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    d.push_quad_batch(
        EffectBatchKind::GroundBlended,
        &full(0x8080_8080),
        None,
        effect_state(Blend::Alpha, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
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
    let order: Vec<usize> = d
        .draw_order()
        .into_iter()
        .map(|op| match op {
            EffectOp::Quads(i) => i,
            EffectOp::Models(_) => unreachable!("no models"),
        })
        .collect();
    assert_eq!(order, vec![1, 0], "the smoke first, the glow over it");
    assert_eq!(pass.draw_batches(&d, &order, &mut textures, &targets), 2);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    // BGRA: the smoke's grey 128 at alpha ~0.5 over black -> ~64; the glow then adds 200 red -> ~255 red
    let p = pixel(&px, size.0, 4, 4);
    assert!(i32::from(p[2]) >= 250, "the glow's red kept over the smoke: {p:?}");
    assert!((i32::from(p[1]) - 64).abs() <= 2 && (i32::from(p[0]) - 64).abs() <= 2, "the smoke's grey: {p:?}");
}

#[test]
fn batch_uniform_words_packs_ambient_fog_and_alpha_test() {
    let fog = Some(Fog { start: 10.0, end: 30.0, color: [51, 102, 153] });
    let state = effect_state(Blend::Alpha, fog, 64.0);
    let batch = EffectQuadBatch {
        kind: EffectBatchKind::GroundBlended,
        vertex_start: 0,
        quad_count: 1,
        texture: None,
        state: 0,
        lod_bias: -0.5,
        address_mode: AddressMode::Clamp,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Diffuse,
    };
    let words = batch_uniform_words(&IDENTITY, &IDENTITY, [0, 0, 100, 50], &state, &batch);
    assert_eq!(f32::from_bits(words[32]), 0.01);
    assert_eq!(f32::from_bits(words[33]), 0.02);
    assert_eq!(f32::from_bits(words[34]), -0.5);
    assert_eq!(f32::from_bits(words[39]), 1.0); // lit
    assert_eq!(f32::from_bits(words[40]), 10.0); // fog start
    assert_eq!(f32::from_bits(words[41]), 30.0); // fog end
    assert_eq!(f32::from_bits(words[42]), 1.0); // fog on
    assert_eq!(words[49], Compare::Greater.code());
    assert_eq!(f32::from_bits(words[50]), 64.0);
    // color_mode = Modulate (0), alpha_mode = Diffuse (1 << 2 = 4), textured = 0
    assert_eq!(words[51], 4);
}

#[test]
fn take_draws_preserves_camera_and_clears_ops() {
    let mut d = EffectDraws::default();
    d.models.viewport = [0, 0, 800, 600];
    d.models.camera_inverse = IDENTITY;
    d.models.camera_to_clip = IDENTITY;
    d.push_quad_batch(
        EffectBatchKind::CameraAdditive,
        &quad_verts(-1.0, -1.0, 1.0, 1.0, 0.5, 0xffff_ffff),
        None,
        effect_state(Blend::Add, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    let taken = d.take_draws();
    assert_eq!(taken.ops.len(), 1);
    assert!(d.is_empty());
    assert!(d.batches.is_empty());
    assert!(d.quad_vertices.is_empty());
    assert_eq!(d.models.viewport, [0, 0, 800, 600]);
}

#[test]
fn additive_camera_batch_and_alpha_ground_batch_render_correctly() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = (32, 32);
    let (color, depth) = test_gpu::target(&gpu, size);
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    // BGRA background: B=100, G=50, R=20, A=255
    test_gpu::fill(&gpu, &color, [100, 50, 20, 255]);
    clear_depth(&gpu, &depth_view, 1.0);

    let mut pass = EffectPass::default();
    let mut textures = Textures::default();
    let mut draws = EffectDraws::default();
    draws.models.camera_inverse = IDENTITY;
    draws.models.camera_to_clip = IDENTITY;
    draws.models.viewport = [0, 0, size.0, size.1];

    // Left half: CameraAdditive red (R=200, G=0, B=0, A=255) -> adds to background R=20 -> R=220, G=50, B=100
    draws.push_quad_batch(
        EffectBatchKind::CameraAdditive,
        &quad_verts(-1.0, -1.0, 0.0, 1.0, 0.5, 0xffc8_0000),
        None,
        effect_state(Blend::Add, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    // Right half: GroundBlended green (R=0, G=200, B=0, A=128 ~0.5) -> blends over (R=20, G=50, B=100)
    draws.push_quad_batch(
        EffectBatchKind::GroundBlended,
        &quad_verts(0.0, -1.0, 1.0, 1.0, 0.5, 0x8000_c800),
        None,
        effect_state(Blend::Alpha, None, 0.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
    );
    // Full-screen alpha-tested quad with alpha=64 (< alpha_ref 128) -> must be discarded completely!
    draws.push_quad_batch(
        EffectBatchKind::GroundBlended,
        &quad_verts(-1.0, -1.0, 1.0, 1.0, 0.2, 0x40ff_ffff),
        None,
        effect_state(Blend::Alpha, None, 128.0),
        0.0,
        AddressMode::Wrap,
        StageOp::Modulate,
        StageOp::Modulate,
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

    assert_eq!(pass.draw_batches(&draws, &[0, 1, 2], &mut textures, &targets), 3);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).unwrap();

    // Left pixel (8, 16): additive R = 20 + 200 = 220, G = 50, B = 100
    let left = pixel(&px, size.0, 8, 16);
    assert!(
        (i32::from(left[2]) - 220).abs() <= 2
            && (i32::from(left[1]) - 50).abs() <= 2
            && (i32::from(left[0]) - 100).abs() <= 2,
        "additive left pixel mismatch: {left:?}"
    );

    // Right pixel (24, 16): alpha=128/255 (~0.502) green(0,200,0) over (20,50,100) -> R~10, G~125, B~50
    let right = pixel(&px, size.0, 24, 16);
    assert!(
        (i32::from(right[2]) - 10).abs() <= 2
            && (i32::from(right[1]) - 125).abs() <= 2
            && (i32::from(right[0]) - 50).abs() <= 2,
        "alpha-blended right pixel mismatch: {right:?}"
    );
}
