//! The sky pass: its description with no device (the meshes, the lights, the matrix, the viewport), its textures,
//! and its pixels on the fallback adapter (skipped where there is none).

use super::capture;
use super::sky::*;
use super::targets::FrameTargets;
use super::test_gpu;
use super::textures::{levels, Image, TextureLoad, Textures};

fn vertex(position: [f32; 3], color: [u8; 4], uv: [f32; 2]) -> SkyVertex {
    SkyVertex { position, color, uv }
}

fn mesh(vertices: Vec<SkyVertex>, indices: Vec<u16>, blend: SkyBlend, light: SkyLight) -> SkyMesh {
    SkyMesh { vertices, indices, texture: None, blend, light }
}

#[test]
fn ambients_are_the_device_s_bytes() {
    assert_eq!(ambient_bytes([1.0, 0.5, 0.25]), [255, 128, 64]);
    assert_eq!(ambient_bytes([0.0, 1.0, 2.0]), [0, 255, 255], "kept in range");
    assert_eq!(ambient_bytes([-1.0, 0.0, 0.0]), [0, 0, 0]);
}

#[test]
fn the_viewport_is_the_view_rectangle_rounded_and_scaled_to_the_target() {
    assert_eq!(viewport_pixels([0.4, 24.6, 1381.5, 782.49]), [0, 25, 1382, 757]);
    assert_eq!(viewport_pixels([-3.0, 0.0, 10.0, 10.0]), [0, 0, 13, 10]);
    assert_eq!(scaled_viewport([0, 25, 1382, 757], (1382, 866), (1382, 866)), Some([0.0, 25.0, 1382.0, 757.0]));
    assert_eq!(scaled_viewport([10, 20, 100, 50], (200, 100), (400, 200)), Some([20.0, 40.0, 200.0, 100.0]));
    assert_eq!(scaled_viewport([190, 0, 100, 50], (200, 100), (200, 100)), Some([190.0, 0.0, 10.0, 50.0]), "cut");
    assert_eq!(scaled_viewport([200, 0, 100, 50], (200, 100), (200, 100)), None);
}

#[test]
fn vertices_are_lit_by_their_mesh_s_ambient_and_clamped() {
    let mut sky = SkyDraw::new(Vec::new());
    sky.white = [128, 255, 255];
    sky.cloud = [255, 0, 255];
    let m = mesh(
        vec![vertex([1.0, 2.0, 3.0], [255, 255, 51, 0], [0.5, 2.0])],
        vec![0, 0, 0],
        SkyBlend::Opaque,
        SkyLight::White,
    );
    let v = sky.gpu_vertices(&m)[0];
    assert_eq!(v[..3], [1.0, 2.0, 3.0]);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(near(v[3], 128.0 / 255.0) && near(v[4], 1.0) && near(v[5], 0.2), "{v:?}");
    assert_eq!((v[6], v[7], v[8]), (0.0, 0.5, 2.0), "the vertex's alpha and coordinate as they are");
    let cloud = SkyMesh { light: SkyLight::Cloud, ..m };
    let c = sky.gpu_vertices(&cloud)[0];
    assert!(near(c[3], 1.0) && near(c[4], 0.0) && near(c[5], 0.2), "{c:?}");
}

#[test]
fn the_uniforms_hold_the_matrix_by_columns_and_the_half_pixel() {
    let mut sky = SkyDraw::new(Vec::new());
    for (r, row) in sky.world_to_clip.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            *cell = (r * 4 + c) as f32;
        }
    }
    sky.viewport = [0, 0, 200, 100];
    let u = sky.uniforms();
    assert_eq!(u[..4], [0.0, 4.0, 8.0, 12.0], "the first column");
    assert_eq!(u[12..16], [3.0, 7.0, 11.0, 15.0], "the translation column");
    assert_eq!(u[16..18], [0.005, 0.01]);
    assert_eq!(SkyDraw::new(Vec::new()).uniforms()[16..18], [0.0, 0.0], "no viewport, no shift");
}

#[test]
fn textures_keep_their_levels_and_are_found_again_by_name() {
    let image = Image { width: 4, height: 2, rgba: (0..32).map(|i| (i * 8) as u8).collect() };
    let half = image.half();
    assert_eq!((half.width, half.height), (2, 1));
    // texel (0, 0): the mean of source texels (0,0), (1,0), (0,1), (1,1), channel 0: (0 + 32 + 128 + 160) / 4
    assert_eq!(half.rgba[0], 80);
    let chain = levels(image.clone(), TextureLoad { drop_levels: 0, mip_maps: true, opaque: false });
    assert_eq!(chain.iter().map(|l| (l.width, l.height)).collect::<Vec<_>>(), [(4, 2), (2, 1), (1, 1)]);
    assert_eq!(levels(image.clone(), TextureLoad { drop_levels: 1, mip_maps: false, opaque: false }), [half]);
    assert_eq!(levels(image, TextureLoad { drop_levels: 9, mip_maps: false, opaque: false })[0].width, 1);

    let png = ee_base::png::PngTexture {
        width: 1,
        height: 1,
        frames: vec![ee_base::png::PngFrame { width: 1, height: 1, channels: 3, pixels: vec![1, 2, 3] }],
    };
    let mut t = Textures::default();
    let load = TextureLoad::default();
    let mut reads = 0;
    let a = t.named(r"textures\Sky", load, || {
        reads += 1;
        Some(png.clone())
    });
    let b = t.named(r"TEXTURES\sky", load, || {
        reads += 1;
        None
    });
    assert_eq!((a, reads), (b, 1), "found again by name, whatever its case");
    assert_eq!(t.size(a.unwrap()), Some((1, 1)));
    assert!(!t.mip_mapped(a.unwrap()));
    assert_eq!(t.named("missing", load, || None), None);
    assert_eq!(t.named("missing", load, || Some(png.clone())), None, "a missing texture stays missing");
    assert_eq!(t.len(), 1);
}

/// A pixel of a BGRA read-back.
pub(super) fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    pixels[i..i + 4].try_into().unwrap()
}

/// A quad over the whole clip space (identity matrix), at depth 0.5 before the pass's depth range.
fn full_quad(color: [u8; 4], blend: SkyBlend, light: SkyLight) -> SkyMesh {
    let v = |x: f32, y: f32, u: f32, w: f32| vertex([x, y, 0.5], color, [u, w]);
    mesh(
        vec![v(-1.0, 1.0, 0.0, 0.0), v(1.0, 1.0, 1.0, 0.0), v(-1.0, -1.0, 0.0, 1.0), v(1.0, -1.0, 1.0, 1.0)],
        vec![0, 1, 2, 2, 1, 3],
        blend,
        light,
    )
}

fn identity_sky(meshes: Vec<SkyMesh>, viewport: [u32; 4]) -> SkyDraw {
    let mut sky = SkyDraw::new(meshes);
    for i in 0..4 {
        sky.world_to_clip[i][i] = 1.0;
    }
    sky.viewport = viewport;
    sky.white = [255, 255, 255];
    sky.cloud = [255, 255, 255];
    sky
}

/// Clears a depth texture to `depth`.
pub(super) fn clear_depth(gpu: &test_gpu::TestGpu, view: &wgpu::TextureView, depth: f32) {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(depth), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    gpu.queue.submit(Some(encoder.finish()));
}

#[test]
fn the_sky_pass_draws_behind_the_scene_in_its_viewport_lit_and_blended() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let (color, depth) = test_gpu::target(&gpu, (16, 8));
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]); // blue (BGRA): what was there
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    clear_depth(&gpu, &depth_view, 1.0);
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (16, 8),
        logical: (16, 8),
    };
    let mut textures = Textures::default();
    // a texture: left half white and opaque, right half transparent (4 texels: the linear filter between two of a
    // half samples that half)
    let image =
        Image { width: 4, height: 1, rgba: [[255u8; 4], [255; 4], [255, 255, 255, 0], [255, 255, 255, 0]].concat() };
    let half = textures.insert(image, TextureLoad::default());
    let mut clouds = full_quad([255, 255, 255, 255], SkyBlend::Alpha, SkyLight::Cloud);
    clouds.texture = Some(half);
    // the dome red, lit at half: 128; the clouds green-lit, over the left half of the view only
    let mut sky =
        identity_sky(vec![full_quad([255, 0, 0, 255], SkyBlend::Opaque, SkyLight::White), clouds], [0, 0, 8, 8]);
    sky.white = [128, 128, 128];
    sky.cloud = [0, 255, 0];
    let mut pass = SkyPass::default();
    assert_eq!(pass.draw(&sky, &mut textures, &targets), 2);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, 16, 2, 0), [0, 255, 0, 255], "the opaque cloud texels, green-lit, over the dome");
    let right = pixel(&pixels, 16, 6, 4);
    assert_eq!(right[..3], [0, 0, 128], "the transparent cloud texel shows the dome, red lit at half");
    assert_eq!(pixel(&pixels, 16, 12, 4), [255, 0, 0, 255], "outside the viewport: untouched");

    // a scene drawn nearer (its depth below 1): the sky stays behind it
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 0.5);
    let dome = identity_sky(vec![full_quad([255, 0, 0, 255], SkyBlend::Opaque, SkyLight::White)], [0, 0, 16, 8]);
    assert_eq!(pass.draw(&dome, &mut textures, &targets), 1);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, 16, 3, 3), [255, 0, 0, 255], "hidden behind the nearer scene");
    let targets_without_depth = FrameTargets { depth: None, ..targets };
    assert_eq!(pass.draw(&dome, &mut textures, &targets_without_depth), 0, "no depth buffer: no sky");
}
