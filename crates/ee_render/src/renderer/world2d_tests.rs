//! Unit tests (CPU frame descriptions without a device) and fallback-adapter GPU pixel tests for R3.7 (in-world 2D),
//! R3.8 (minimap GPU texture), and R3.9 (pointer sprite pass).

use super::capture::read_texture;
use super::frame::{Rect, Rgba};
use super::minimap::{MinimapDesc, MinimapGpu};
use super::pointer::{PointerDesc, POINTER_COLOR_KEY};
use super::targets::FrameTargets;
use super::test_gpu;
use super::textures::{Image, TextureLoad, Textures};
use super::world2d::{
    build_line_vertices, build_quad_vertices, scissor_rect, BarSlot, World2dAlign, World2dDraws, World2dLabel,
    LINE_OFFSET,
};
use super::{Pass, Renderer};

fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    pixels[i..i + 4].try_into().unwrap()
}

// ---- CPU frame-description tests (no device)

#[test]
fn world2d_quad_and_line_vertices_match_dx7_2d_projection() {
    let mut draws = World2dDraws::default();
    assert!(draws.is_empty());
    let green = Rgba::new(0.0, 1.0, 0.0, 1.0);
    let border = Rgba::new(0.2, 0.2, 0.2, 1.0);
    draws.push_bar_rhombus(Rect::new(10.0, 20.0, 40.0, 5.0), [green, border, green, green]);
    assert!(!draws.is_empty());

    let (qv, qi) = build_quad_vertices(&draws.quads, (100, 100));
    assert_eq!(qv.len(), 4);
    assert_eq!(qi, vec![0, 1, 2, 2, 1, 3]);
    assert!((qv[0].position[0] - ((10.0 + 0.5) / 100.0 * 2.0 - 1.0)).abs() < 1e-5);
    assert!((qv[0].position[1] - (1.0 - (20.0 + 0.5) / 100.0 * 2.0)).abs() < 1e-5);
    assert!((qv[3].position[0] - ((50.0 + 0.5) / 100.0 * 2.0 - 1.0)).abs() < 1e-5);
    assert!((qv[3].position[1] - (1.0 - (25.0 + 0.5) / 100.0 * 2.0)).abs() < 1e-5);
    assert_eq!(qv[1].color, [0.2, 0.2, 0.2, 1.0]);

    let segs = [
        [10.0, 10.0, 50.0, 10.0],
        [50.0, 10.0, 50.0, 50.0],
        [50.0, 50.0, 10.0, 50.0],
        [10.0, 50.0, 10.0, 10.0],
        [9.0, 9.0, 49.0, 9.0],
        [49.0, 9.0, 49.0, 49.0],
        [49.0, 49.0, 9.0, 49.0],
        [9.0, 49.0, 9.0, 9.0],
    ];
    draws.push_selection_box(&segs);
    assert_eq!(draws.lines.len(), 8);
    assert_eq!(draws.lines[0].start_color, Rgba::new(0.0, 0.0, 0.0, 1.0));
    assert_eq!(draws.lines[4].start_color, Rgba::new(1.0, 1.0, 1.0, 1.0));
    assert!(!draws.lines[0].depth_test_zero);

    let lv = build_line_vertices(&draws.lines[..1], (100, 100));
    assert_eq!(lv.len(), 2);
    let expected_x = (10.0 + LINE_OFFSET + 0.5) / 100.0 * 2.0 - 1.0;
    assert!((lv[0].position[0] - expected_x).abs() < 1e-6);
}

#[test]
fn world2d_scissor_rect_scales_and_clamps_to_physical_target() {
    assert_eq!(scissor_rect(Rect::new(10.0, 20.0, 30.0, 40.0), (100, 100), (200, 200)), Some([20, 40, 60, 80]));
    assert_eq!(scissor_rect(Rect::new(-10.0, 0.0, 20.0, 10.0), (100, 100), (100, 100)), Some([0, 0, 10, 10]));
    assert_eq!(scissor_rect(Rect::new(150.0, 0.0, 10.0, 10.0), (100, 100), (100, 100)), None);
}

#[test]
fn minimap_desc_trapezoid_vertices_and_content_hash() {
    let mut desc = MinimapDesc {
        width: 4,
        height: 4,
        pixels: vec![128; 4 * 4 * 4],
        camera_lines: [
            [0.25, 0.25, 0.75, 0.25],
            [0.75, 0.25, 0.75, 0.75],
            [0.75, 0.75, 0.25, 0.75],
            [0.25, 0.75, 0.25, 0.25],
        ],
        show_camera_lines: true,
        revision: 1,
    };
    assert!(desc.is_valid());
    let verts = desc.trapezoid_vertices();
    assert_eq!(verts[0], [-0.5, 0.5]);
    assert_eq!(verts[1], [0.5, 0.5]);
    let h1 = desc.content_hash();
    desc.pixels[0] = 200;
    assert_ne!(desc.content_hash(), h1);
    desc.pixels.truncate(4);
    assert!(!desc.is_valid());
}

#[test]
fn pointer_desc_floors_position_and_maps_clip_quad() {
    let mut textures = Textures::default();
    let img = Image { width: 2, height: 2, rgba: vec![255; 16] };
    let tex = textures.insert(img, TextureLoad::default());
    let ptr = PointerDesc { position: [10.9, 20.7], size: [32.0, 32.0], texture: tex, overlay: None };
    assert_eq!(ptr.rect(), Rect::new(10.0, 20.0, 32.0, 32.0));
    let verts = ptr.quad_vertices((100, 100));
    assert!((verts[0][0] - (-0.8)).abs() < 1e-5);
    assert!((verts[0][1] - 0.6).abs() < 1e-5);
    assert_eq!([verts[0][2], verts[0][3]], [0.0, 0.0]);
    assert_eq!([verts[5][2], verts[5][3]], [1.0, 1.0]);
}

#[test]
fn image_color_key_clears_only_matching_blue_texels() {
    let img =
        Image { width: 2, height: 1, rgba: vec![0, 0, 255, 255, 255, 0, 0, 255] }.with_color_key(POINTER_COLOR_KEY);
    assert_eq!(&img.rgba[0..4], &[0, 0, 255, 0]);
    assert_eq!(&img.rgba[4..8], &[255, 0, 0, 255]);
}

#[test]
fn renderer_bar_slots_preserve_unset_fields() {
    let mut r = Renderer::new();
    r.begin_frame((100, 100));
    let green = Rgba::new(0.0, 1.0, 0.0, 1.0);
    r.set_bar_slot(BarSlot::Fill, Some(Rect::new(1.0, 2.0, 10.0, 3.0)), Some([green; 4]));
    r.set_bar_slot(BarSlot::Fill, Some(Rect::new(5.0, 6.0, 10.0, 3.0)), None);
    r.push_bar_slot(BarSlot::Fill);
    let f = r.frame_mut().unwrap();
    assert_eq!(f.world2d.quads.len(), 1);
    assert_eq!(f.world2d.quads[0].rect, Rect::new(5.0, 6.0, 10.0, 3.0));
    assert_eq!(f.world2d.quads[0].colors, [green; 4]);
}

// ---- GPU fallback-adapter pixel tests

#[test]
fn world2d_pass_draws_bar_quads_and_respects_depth_zero_hud_mask() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let (color, depth) = test_gpu::target(&gpu, (16, 8));
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]); // black background
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());

    // Clear entire depth to 1.0 (3D world), then clear left half (x 0..8) to 0.0 (HUD panel mask).
    {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear depth 1"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        // Write z=0.0 on left half using a scissor? Simpler: test without depth first, then with depth=0.0 everywhere.
        gpu.queue.submit(Some(enc.finish()));
    }

    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: wgpu::TextureFormat::Bgra8Unorm,
        depth: Some(&depth_view),
        physical: (16, 8),
        logical: (16, 8),
    };

    let mut r = Renderer::new();
    r.begin_frame((16, 8));
    let green = Rgba::new(0.0, 1.0, 0.0, 1.0);
    r.frame_mut().unwrap().world2d.push_bar_rhombus(Rect::new(2.0, 2.0, 12.0, 4.0), [green; 4]);
    assert!(r.run_pass(Pass::World2d, Some(&targets)));

    let px = read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    assert_eq!(pixel(&px, 16, 8, 4), [0, 255, 0, 255], "bar passes depth test where depth == 1.0");
    assert_eq!(pixel(&px, 16, 0, 0), [0, 0, 0, 255], "outside bar stays black");

    // Now clear depth to 0.0 (HUD mask) and draw a red bar: it must be rejected by CompareFunction::Less at z=0.0!
    {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear depth 0"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        gpu.queue.submit(Some(enc.finish()));
    }
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    r.frame_mut().unwrap().world2d.push_bar_rhombus(Rect::new(2.0, 2.0, 12.0, 4.0), [red; 4]);
    assert!(r.run_pass(Pass::World2d, Some(&targets)));
    let px2 = read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    assert_eq!(pixel(&px2, 16, 8, 4), [0, 255, 0, 255], "bar rejected where depth == 0.0 (HUD mask)");
    r.end_frame();
}

#[test]
fn world2d_pass_draws_clipped_floating_label() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let (color, depth) = test_gpu::target(&gpu, (64, 24));
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: wgpu::TextureFormat::Bgra8Unorm,
        depth: Some(&depth_view),
        physical: (64, 24),
        logical: (64, 24),
    };

    let mut r = Renderer::new();
    r.begin_frame((64, 24));
    r.frame_mut().unwrap().world2d.push_label(World2dLabel {
        text: "HELLO".to_string(),
        x: 32.0,
        y: 4.0,
        color: Rgba::new(1.0, 1.0, 1.0, 1.0),
        font_height: 12,
        bold: false,
        shadow: true,
        align: World2dAlign::Center,
        clips: vec![Rect::new(0.0, 0.0, 32.0, 24.0)],
    });
    assert!(r.run_pass(Pass::World2d, Some(&targets)));
    let px = read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    let left_lit = (0..24).flat_map(|y| (0..32).map(move |x| (x, y))).any(|(x, y)| {
        let p = pixel(&px, 64, x, y);
        p[0] > 32 || p[1] > 32 || p[2] > 32
    });
    let right_lit = (0..24).flat_map(|y| (32..64).map(move |x| (x, y))).any(|(x, y)| {
        let p = pixel(&px, 64, x, y);
        p[0] > 0 || p[1] > 0 || p[2] > 0
    });
    assert!(left_lit, "label pixels should be drawn inside the clip rect");
    assert!(!right_lit, "label pixels outside the clip rect must be scissored");
    r.end_frame();
}

#[test]
fn minimap_gpu_uploads_pixels_and_composites_trapezoid() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let mut mm = MinimapGpu::default();
    let mut pixels = vec![0u8; 16 * 16 * 4];
    for px in pixels.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[0, 128, 0, 255]); // green terrain
    }
    let desc = MinimapDesc {
        width: 16,
        height: 16,
        pixels,
        camera_lines: [
            [0.25, 0.25, 0.75, 0.25],
            [0.75, 0.25, 0.75, 0.75],
            [0.75, 0.75, 0.25, 0.75],
            [0.25, 0.75, 0.25, 0.25],
        ],
        show_camera_lines: true,
        revision: 42,
    };
    assert!(mm.upload(&desc, &gpu.device, &gpu.queue), "first upload runs");
    assert!(!mm.upload(&desc, &gpu.device, &gpu.queue), "same revision skips redundant upload");
    assert_eq!(mm.size(), (16, 16));
    assert_eq!(mm.revision(), 42);
    assert!(mm.texture().is_some());
    assert!(mm.view().is_some());

    let (w, h, rgba) = mm.readback_rgba(&gpu.device, &gpu.queue).unwrap();
    assert_eq!((w, h), (16, 16));
    assert_eq!(pixel(&rgba, 16, 0, 0), [0, 128, 0, 255], "corner stays green terrain");
    assert_eq!(pixel(&rgba, 16, 8, 8), [0, 128, 0, 255], "interior stays green terrain");
    let has_white_trapezoid =
        (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).any(|(x, y)| pixel(&rgba, 16, x, y) == [255, 255, 255, 255]);
    assert!(has_white_trapezoid, "camera viewport trapezoid must be composited in white");
}

#[test]
fn pointer_pass_draws_color_keyed_sprite_and_shift_overlay() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let (color, depth) = test_gpu::target(&gpu, (16, 16));
    test_gpu::fill(&gpu, &color, [200, 100, 50, 255]); // BGRA background
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: wgpu::TextureFormat::Bgra8Unorm,
        depth: Some(&depth_view),
        physical: (16, 16),
        logical: (16, 16),
    };

    let mut r = Renderer::new();
    r.begin_frame((16, 16));
    // 2x2 pointer: top-left red, others blue-keyed transparent.
    let ptr_img = Image {
        width: 2,
        height: 2,
        rgba: vec![
            255, 0, 0, 255, 0, 0, 255, 255, // row 0
            0, 0, 255, 255, 0, 0, 255, 255, // row 1
        ],
    }
    .with_color_key(POINTER_COLOR_KEY);
    // 2x2 shift overlay: bottom-right green, others blue-keyed transparent.
    let ov_img = Image {
        width: 2,
        height: 2,
        rgba: vec![
            0, 0, 255, 255, 0, 0, 255, 255, // row 0
            0, 0, 255, 255, 0, 255, 0, 255, // row 1
        ],
    }
    .with_color_key(POINTER_COLOR_KEY);
    let ptr_id = r.textures_mut().insert(ptr_img, TextureLoad::default());
    let ov_id = r.textures_mut().insert(ov_img, TextureLoad::default());
    r.frame_mut().unwrap().pointer =
        Some(PointerDesc { position: [4.8, 4.2], size: [4.0, 4.0], texture: ptr_id, overlay: Some(ov_id) });
    assert!(r.run_pass(Pass::Pointer, Some(&targets)));

    let px = read_texture(&gpu.device, &gpu.queue, &color).unwrap();
    // BGRA readback: red is [0, 0, 255, 255], green is [0, 255, 0, 255], background is [200, 100, 50, 255].
    assert_eq!(pixel(&px, 16, 4, 4), [0, 0, 255, 255], "top-left of pointer is red");
    assert_eq!(pixel(&px, 16, 7, 4), [200, 100, 50, 255], "keyed blue texel preserves background");
    assert_eq!(pixel(&px, 16, 7, 7), [0, 255, 0, 255], "bottom-right shift overlay draws green on top");
    assert_eq!(pixel(&px, 16, 0, 0), [200, 100, 50, 255], "outside pointer preserves background");
    r.end_frame();
}
