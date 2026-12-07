//! The new renderer (docs/progress/renderer-simplification-plan.md R2): one wgpu renderer in place of the Graphics
//! Engine -> DX7 -> GX stack, built beside it and switched by `render.engine: classic | wgpu` (config.yaml).
//!
//! - [`Renderer`] holds the engine, the frame's plan ([`plan`]: which pass is drawn by which path), the passes'
//!   GPU objects and the stats. It lives with GX's device (`gx::ffi::with_renderer`) until GX is deleted (R4).
//! - [`frame::FrameDesc`] is what one frame draws, built on the CPU and tested with no device: typed lists, one per
//!   pass, no render states.
//! - [`targets::FrameTargets`] are the frame's colour and depth targets on the device. Until R4 they are GX's back
//!   buffer and z buffer, handed over between GX's submissions, so a pass not yet ported keeps drawing through the
//!   classic path into the same targets and the game stays playable at every step.
//! - Each pass has its own pipelines and WGSL and the few states it needs ([`quad::QuadPass`] is the template).
//! - [`ids`]: typed ids into the renderer's tables (textures, meshes, chunks), never addresses.
//! - [`capture`]: the read-back the capture hook and the pixel tests use. The iced overlay is drawn through the
//!   renderer (`gx::ffi::draw_overlay` until R4).

pub mod capture;
pub mod engine;
pub mod frame;
pub mod ids;
pub mod plan;
pub mod quad;
pub mod stats;
pub mod targets;

#[cfg(test)]
mod test_gpu;
#[cfg(test)]
mod tests;

pub use engine::Engine;
pub use frame::FrameDesc;
pub use plan::{FramePlan, Pass, Path};
pub use stats::FrameStats;
pub use targets::FrameTargets;

/// The renderer: the engine, the frame being built, the passes' GPU objects, the counters.
#[derive(Default)]
pub struct Renderer {
    engine: Engine,
    plan: FramePlan,
    frame: Option<FrameDesc>,
    current: FrameStats,
    total: FrameStats,
    /// `EE_RENDER_STATS`: a stats line every so many frames (0: none)
    stats_every: u64,
    quads: quad::QuadPass,
    /// the frame's size in game pixels at the last pass (the next frame's until a pass says otherwise)
    last_size: (u32, u32),
}

impl Default for FramePlan {
    fn default() -> Self {
        FramePlan::for_engine(Engine::Classic)
    }
}

impl Renderer {
    pub fn new(engine: Engine) -> Renderer {
        Renderer { engine, plan: FramePlan::for_engine(engine), ..Renderer::default() }
    }

    pub fn engine(&self) -> Engine {
        self.engine
    }

    /// The engine switched (the settings read): the plan follows it from the next frame.
    pub fn set_engine(&mut self, engine: Engine) {
        self.engine = engine;
        self.plan = FramePlan::for_engine(engine);
    }

    pub fn plan(&self) -> &FramePlan {
        &self.plan
    }

    /// Whether the classic path draws `pass` this frame (the classic render objects ask before drawing).
    pub fn classic(&self, pass: Pass) -> bool {
        self.plan.classic(pass)
    }

    /// `EE_RENDER_STATS=<n>`: a stats line every n frames.
    pub fn set_stats_every(&mut self, frames: u64) {
        self.stats_every = frames;
    }

    /// A frame begins: its description, empty, at `size` game pixels.
    pub fn begin_frame(&mut self, size: (u32, u32)) -> &mut FrameDesc {
        self.current = FrameStats { frames: 1, ..FrameStats::default() };
        self.frame.insert(FrameDesc::new(size, self.plan.clone()))
    }

    /// The frame being built (None outside `begin_frame`..`end_frame`).
    pub fn frame_mut(&mut self) -> Option<&mut FrameDesc> {
        self.frame.as_mut()
    }

    /// `pass` at its place in the frame: drawn into `targets` when the new renderer draws it (true), else counted
    /// as the classic path's (false: the caller draws it the old way).
    pub fn run_pass(&mut self, pass: Pass, targets: Option<&FrameTargets<'_>>) -> bool {
        if self.plan.classic(pass) {
            self.current.classic_passes += 1;
            return false;
        }
        let Some(targets) = targets else { return false };
        self.last_size = targets.logical;
        let Some(frame) = self.frame.as_mut() else { return false };
        frame.size = targets.logical;
        let draws = self.draw_pass(pass, targets);
        self.current.new_passes += 1;
        self.current.draws += draws;
        true
    }

    /// One ported pass drawn; its draw calls. R3 adds each pass's arm (none is ported yet).
    fn draw_pass(&mut self, pass: Pass, targets: &FrameTargets<'_>) -> u64 {
        let _ = (pass, targets);
        0
    }

    /// Draws the frame's diagnostic quads now (tests; R3's 2D pass takes them over).
    pub fn draw_quads(&mut self, targets: &FrameTargets<'_>) -> u64 {
        let Some(frame) = self.frame.as_ref() else { return 0 };
        let draws = self.quads.draw(frame, targets);
        self.current.draws += draws;
        draws
    }

    /// The frame ends: its counts added to the totals; a stats line when one is due.
    pub fn end_frame(&mut self) -> Option<String> {
        self.frame = None;
        self.total.add(&self.current);
        self.current = FrameStats::default();
        (self.stats_every > 0 && self.total.frames >= self.stats_every).then(|| {
            let line = self.total.line(Pass::PORTED);
            self.total = FrameStats::default();
            line
        })
    }

    /// The frame's size in game pixels at the last pass drawn.
    pub fn last_size(&self) -> (u32, u32) {
        self.last_size
    }

    /// The counts since the last stats line.
    pub fn totals(&self) -> FrameStats {
        self.total
    }
}
