//! The renderer's skeleton: the switch, the plan, the frame description and the ids with no device; the quad pass
//! and the read-back on the fallback adapter (skipped where there is none).

use super::frame::{Rect, Rgba};
use super::ids::Table;
use super::test_gpu;
use super::*;

#[test]
fn the_engine_reads_its_config_words() {
    assert_eq!(Engine::from_word("classic"), Some(Engine::Classic));
    assert_eq!(Engine::from_word(" WGPU "), Some(Engine::Wgpu));
    assert_eq!(Engine::from_word("dx7"), None);
    assert_eq!(Engine::default(), Engine::Classic);
    for e in Engine::ALL {
        assert_eq!(Engine::from_word(e.word()), Some(e));
        assert_eq!(Engine::from_index(e.index()), e);
    }
    assert_eq!(Engine::from_index(7), Engine::Classic);
    assert_eq!(Engine::from_index(-1), Engine::Classic);
}

#[test]
fn the_plan_keeps_the_draw_order_and_the_classic_engine_ports_nothing() {
    let names: Vec<&str> = Pass::ALL.iter().map(|p| p.name()).collect();
    assert_eq!(names, ["sky", "terrain", "water", "shadows", "models", "effects", "world-2d", "overlay", "pointer"]);
    let mut sorted = Pass::ALL;
    sorted.sort();
    assert_eq!(sorted, Pass::ALL, "the enum's order is the draw order");
    let classic = FramePlan::new(Engine::Classic, &[Pass::Sky, Pass::Terrain]);
    assert!(Pass::ALL.iter().all(|p| classic.classic(*p)));
    assert_eq!(classic.new_passes().count(), 0);
    let wgpu = FramePlan::new(Engine::Wgpu, &[Pass::Terrain, Pass::Sky]);
    assert_eq!(wgpu.new_passes().collect::<Vec<_>>(), [Pass::Sky, Pass::Terrain]);
    assert_eq!(wgpu.path(Pass::Water), Path::Classic);
    assert_eq!(wgpu.steps().len(), Pass::ALL.len());
}

#[test]
fn the_game_s_plan_is_the_ported_list() {
    let plan = FramePlan::for_engine(Engine::Wgpu);
    assert_eq!(plan.new_passes().collect::<Vec<_>>(), Pass::PORTED);
    assert_eq!(FramePlan::for_engine(Engine::Classic).new_passes().count(), 0);
}

#[test]
fn the_renderer_counts_classic_passes_and_writes_a_stats_line_when_due() {
    let mut r = Renderer::new(Engine::Classic);
    r.set_stats_every(2);
    for frame in 0..2 {
        r.begin_frame((64, 48));
        for pass in Pass::ALL {
            assert!(!r.run_pass(pass, None), "the classic path draws {pass:?}");
        }
        let line = r.end_frame();
        assert_eq!(line.is_some(), frame == 1);
        if let Some(line) = line {
            assert!(line.starts_with("renderer: 2 frames, 0 new passes, 18 classic passes"), "{line}");
        }
    }
    assert_eq!(r.totals(), FrameStats::default());
    r.set_engine(Engine::Wgpu);
    assert_eq!(r.engine(), Engine::Wgpu);
    assert_eq!(r.plan(), &FramePlan::for_engine(Engine::Wgpu));
    assert!(r.frame_mut().is_none());
}

#[test]
fn quads_are_cut_to_the_frame_and_become_two_triangles_in_clip_space() {
    let mut f = FrameDesc::new((100, 50), FramePlan::default());
    f.push_quad(Rect::new(-10.0, -10.0, 20.0, 20.0), Rgba::new(1.0, 0.0, 0.0, 1.0));
    f.push_quad(Rect::new(200.0, 0.0, 10.0, 10.0), Rgba::new(1.0, 0.0, 0.0, 1.0));
    f.push_quad(Rect::new(0.0, 0.0, 10.0, 10.0), Rgba::new(1.0, 0.0, 0.0, 0.0));
    assert_eq!(f.quads.len(), 1, "off the frame and invisible quads are dropped");
    assert_eq!(f.quads[0].rect, Rect::new(0.0, 0.0, 10.0, 10.0));
    let v = f.quad_vertices();
    assert_eq!(v.len(), 6);
    assert_eq!(v[0], [-1.0, 1.0, 1.0, 0.0, 0.0, 1.0]);
    assert_eq!(v[4][..2], [-0.8, 0.6]);
    assert_eq!(Rect::new(0.0, 0.0, 100.0, 50.0).to_clip((100, 50)), [-1.0, 1.0, 1.0, -1.0]);
}

#[test]
fn argb_dwords_become_colours() {
    assert_eq!(Rgba::from_argb(0x80ff_0000), Rgba::new(1.0, 0.0, 0.0, 128.0 / 255.0));
    assert_eq!(Rgba::from_argb(0xff00_00ff), Rgba::new(0.0, 0.0, 1.0, 1.0));
}

#[test]
fn ids_are_typed_and_a_removed_one_finds_nothing() {
    let mut t: Table<&str> = Table::default();
    let a = t.insert("a");
    let b = t.insert("b");
    assert_eq!(t.get(a), Some(&"a"));
    assert_eq!(t.remove(a), Some("a"));
    assert_eq!(t.get(a), None);
    let c = t.insert("c");
    assert_eq!(c.index(), a.index(), "the slot is reused");
    assert_ne!(c, a, "with a new generation");
    assert_eq!(t.get(a), None);
    *t.get_mut(b).unwrap() = "B";
    assert_eq!(t.get(b), Some(&"B"));
    assert_eq!(t.len(), 2);
    assert!(!t.is_empty());
    assert_eq!(t.remove(a), None);
}

/// A pixel of a BGRA read-back.
fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn the_quad_pass_draws_into_the_frame_targets_over_what_is_there() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let (color, depth) = test_gpu::target(&gpu, (16, 8));
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]); // blue (BGRA): the classic path's pixels before the pass
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (16, 8),
        logical: (16, 8),
    };
    let mut r = Renderer::new(Engine::Wgpu);
    let frame = r.begin_frame((16, 8));
    frame.push_quad(Rect::new(0.0, 0.0, 8.0, 8.0), Rgba::new(1.0, 0.0, 0.0, 1.0)); // red, opaque
    frame.push_quad(Rect::new(8.0, 4.0, 8.0, 4.0), Rgba::new(0.0, 1.0, 0.0, 0.5)); // green, half over blue
    assert_eq!(r.draw_quads(&targets), 1);
    r.end_frame();
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixels.len(), 16 * 8 * 4);
    assert_eq!(pixel(&pixels, 16, 0, 0), [0, 0, 255, 255]);
    assert_eq!(pixel(&pixels, 16, 7, 7), [0, 0, 255, 255], "the edge pixel is covered (pixel centres at +0.5)");
    assert_eq!(pixel(&pixels, 16, 8, 0), [255, 0, 0, 255], "untouched: the classic path's pixel stays");
    let blended = pixel(&pixels, 16, 12, 6);
    assert!((126..=129).contains(&blended[0]) && (126..=129).contains(&blended[1]) && blended[2] == 0, "{blended:?}");
    let hash = pixels.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    assert_ne!(hash, 0);
}
