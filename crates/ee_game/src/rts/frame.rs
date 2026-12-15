//! Frame lifecycle on the wgpu renderer (docs/progress/renderer-simplification-plan.md R2–R4): each frame begins
//! and ends in the renderer, and every 3D, in-world 2D, and pointer pass draws into the frame's colour/depth targets
//! (shared with GX's old-UI 2D back buffer until `iced` Phase 3 retires the old UI).

use ee_render::gx::ffi::{draw_into_frame, log_line, with_renderer};
use ee_render::renderer::Pass;

/// The graphics thread's frame begins.
pub fn begin() {
    with_renderer(|r| {
        let size = r.last_size();
        r.begin_frame(size);
    });
}

/// The frame ends: the renderer's stats line when one is due (`EE_RENDER_STATS`).
pub fn end() {
    if let Some(line) = with_renderer(|r| r.end_frame()) {
        log_line(&line);
    }
}

/// Drops dynamic/procedural CPU/GPU meshes and model descriptions on active map teardown so content-hashed procedural
/// meshes do not accumulate across games while persistent static (glTF/CEM) models stay cached.
pub fn clear_dynamic_meshes() {
    #[cfg(not(test))]
    with_renderer(|r| r.clear_dynamic_meshes());
}

/// Runs `pass` on the wgpu renderer into the current frame's targets.
pub fn run_pass(pass: Pass) {
    draw_into_frame(&mut |r, targets| {
        r.run_pass(pass, Some(targets));
    });
}

/// The iced overlay through the renderer: `draw` gets the frame being built, after its passes and before the
/// pointer (GX's back buffer until R4); false when nothing was presented yet. `draw` must not call GX.
pub fn overlay(draw: &mut dyn FnMut(&ee_render::gx::gx::OverlayTarget<'_>)) -> bool {
    ee_render::gx::ffi::draw_overlay(draw)
}

/// Flushes any recorded in-world 2D draws (`Pass::World2d`).
pub fn flush_world2d() {
    let has_draws = with_renderer(|r| r.frame_mut().is_some_and(|f| !f.world2d.is_empty()));
    if !has_draws {
        return;
    }
    draw_into_frame(&mut |r, targets| {
        r.run_pass(Pass::World2d, Some(targets));
    });
}

/// Returns `true` in non-test builds (kept for `iced_ui/bridge/hud.rs`; rendering always uses `wgpu`).
pub fn is_wgpu_engine() -> bool {
    #[cfg(not(test))]
    {
        true
    }
    #[cfg(test)]
    {
        false
    }
}

/// Syncs the latest minimap pixels + camera trapezoid into the renderer's GPU minimap texture description (R3.8).
#[cfg(not(test))]
fn sync_minimap(rect_w_frac: f32, rect_h_frac: f32) {
    let (w, h) = with_renderer(|r| r.last_size());
    if w == 0 || h == 0 {
        return;
    }
    let rect_w = if rect_w_frac > 0.0 { w as f32 * rect_w_frac } else { 128.0 };
    let rect_h = if rect_h_frac > 0.0 { h as f32 * rect_h_frac } else { 128.0 };
    let Some(manager) = crate::screens::ui_objects::manager() else { return };
    let snapshot =
        manager.session.minimap.visit(|map| crate::screens::mm_direct::minimap_snapshot(map, w, h, rect_w, rect_h));
    if let Some((width, height, pixels, camera_lines)) = snapshot {
        let mut desc = ee_render::renderer::minimap::MinimapDesc {
            width,
            height,
            pixels,
            camera_lines,
            show_camera_lines: true,
            revision: 0,
        };
        desc.revision = desc.content_hash();
        with_renderer(|r| r.update_minimap(desc));
    }
}

/// Result of polling Renderer R3.8's persistent GPU minimap texture (`Renderer::minimap()`).
pub enum GpuMinimapView {
    /// Renderer has no minimap uploaded yet (or running in unit tests): keep the CPU minimap fallback.
    Inactive,
    /// Uploaded GPU minimap revision matches the caller's cached revision: reuse cached handle.
    Unchanged,
    /// Persistent GPU `wgpu::TextureView` ready for zero-readback binding in `iced_wgpu`.
    Updated { revision: u64, view: ee_iced::wgpu::TextureView, camera_lines: [[f32; 4]; 4], show_camera_lines: bool },
}

/// Polls Renderer R3.8's persistent GPU minimap texture (`Renderer::minimap()`).
/// Composites and uploads at most once per frame (only when dirty), returns a cloned `wgpu::TextureView` with
/// zero GPU readback, and returns [`GpuMinimapView::Inactive`] before the first minimap upload.
#[cfg(not(test))]
pub fn poll_gpu_minimap(last_revision: u64, rect_w_frac: f32, rect_h_frac: f32) -> GpuMinimapView {
    sync_minimap(rect_w_frac, rect_h_frac);
    let mut out = GpuMinimapView::Inactive;
    draw_into_frame(&mut |r, targets| {
        if let Some(desc) = r.frame_mut().and_then(|f| f.minimap.take()) {
            r.upload_minimap(&desc, targets.device, targets.queue);
        }
        let mm = r.minimap();
        let rev = mm.revision();
        let (w, h) = mm.size();
        if w == 0 || h == 0 || rev == 0 {
            return;
        }
        if rev == last_revision {
            out = GpuMinimapView::Unchanged;
            return;
        }
        if let Some(view) = mm.view().cloned() {
            let (camera_lines, show_camera_lines) = mm.camera_lines();
            out = GpuMinimapView::Updated { revision: rev, view, camera_lines, show_camera_lines };
        }
    });
    out
}

#[cfg(test)]
pub fn poll_gpu_minimap(_last_revision: u64, _rect_w_frac: f32, _rect_h_frac: f32) -> GpuMinimapView {
    GpuMinimapView::Inactive
}

/// Draws the mouse pointer sprite (`Pass::Pointer`, R3.9) after the iced overlay.
#[cfg(not(test))]
pub fn draw_pointer(mouse: usize) {
    if mouse == 0 {
        return;
    }
    let Some((position, ptr_idx, ov_idx, shift_mode)) = ee_render::gfx::input_views::pointer_state() else {
        return;
    };
    let Some(ptr_name) = super::mouse::pointer_file(ptr_idx) else {
        return;
    };
    let ov_name = if shift_mode { super::mouse::pointer_file(ov_idx) } else { None };
    let load = ee_render::renderer::textures::TextureLoad::default();
    let key = ee_render::renderer::pointer::POINTER_COLOR_KEY;
    let desc = with_renderer(|r| {
        let textures = r.textures_mut();
        let texture = textures.named_keyed(ptr_name, key, load, || pointer_png(ptr_name))?;
        let overlay = ov_name.and_then(|n| textures.named_keyed(n, key, load, || pointer_png(n)));
        Some(ee_render::renderer::pointer::PointerDesc {
            position,
            size: ee_render::renderer::pointer::POINTER_LOGICAL_SIZE,
            texture,
            overlay,
        })
    });
    if let Some(pointer) = desc {
        with_renderer(|r| {
            if let Some(f) = r.frame_mut() {
                f.pointer = Some(pointer);
            }
        });
        draw_into_frame(&mut |r, targets| {
            r.run_pass(Pass::Pointer, Some(targets));
        });
    }
}

#[cfg(not(test))]
fn pointer_png(name: &str) -> Option<ee_base::png::PngTexture> {
    let path = crate::gamecpp::globals::get!(gDataPath) as usize;
    let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let no_ext = stem.strip_suffix(".png").or_else(|| stem.strip_suffix(".PNG")).unwrap_or(stem);
    let name_no_ext = name.strip_suffix(".png").or_else(|| name.strip_suffix(".PNG")).unwrap_or(name);
    [name_no_ext, no_ext]
        .into_iter()
        .find_map(|n| ee_render::openformats::find::find_texture_in_path(path, n.as_bytes()).1)
}
