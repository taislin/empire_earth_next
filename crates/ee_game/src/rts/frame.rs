//! The frame through the new renderer (docs/progress/renderer-simplification-plan.md R2): each frame begins and
//! ends in the renderer, and every pass asks at its place whether the classic path still draws it. Under
//! `render.engine: wgpu` a ported pass is drawn by the renderer there, into the same targets (GX's back buffer and
//! z buffer), between GX's submissions; under `classic`, or for a pass not yet ported, the classic path draws as
//! before.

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

/// `pass` at its place in the frame: true when the classic path is to draw it; otherwise the new renderer drew it
/// now (or there was no scene to draw into yet) and the classic path draws nothing.
pub fn classic(pass: Pass) -> bool {
    if with_renderer(|r| r.classic(pass)) {
        with_renderer(|r| r.run_pass(pass, None));
        return true;
    }
    draw_into_frame(&mut |r, targets| {
        r.run_pass(pass, Some(targets));
    });
    false
}

/// The iced overlay through the renderer: `draw` gets the frame being built, after its passes and before the
/// pointer (GX's back buffer until R4); false when nothing was presented yet. `draw` must not call GX.
pub fn overlay(draw: &mut dyn FnMut(&ee_render::gx::gx::OverlayTarget<'_>)) -> bool {
    ee_render::gx::ffi::draw_overlay(draw)
}
