//! The renderer's counters (`EE_RENDER_STATS=<n>`: a line every n frames).

use super::plan::Pass;

/// One frame's counts, or a sum of frames'.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    pub frames: u64,
    /// passes the wgpu renderer drew
    pub new_passes: u64,
    /// the passes' draw calls and instances
    pub draws: u64,
    pub instances: u64,
    /// model draws served directly from persistent static `ModelStore` entries
    pub static_draws: u64,
    /// model draws served from dynamic/procedural `ModelStore` entries
    pub dynamic_draws: u64,
    /// dynamic/procedural `ModelStore` entries built or rebuilt via `sync_dynamic_model`
    pub dynamic_rebuilds: u64,
}

impl FrameStats {
    pub fn add(&mut self, other: &FrameStats) {
        self.frames += other.frames;
        self.new_passes += other.new_passes;
        self.draws += other.draws;
        self.instances += other.instances;
        self.static_draws += other.static_draws;
        self.dynamic_draws += other.dynamic_draws;
        self.dynamic_rebuilds += other.dynamic_rebuilds;
    }

    /// The log line of a sum of frames.
    pub fn line(&self, ported: &[Pass]) -> String {
        let names: Vec<&str> = ported.iter().map(|p| p.name()).collect();
        format!(
            "renderer: {} frames, {} passes, {} draws, {} instances, {} static, {} dynamic, {} dynamic_rebuilds; passes [{}]",
            self.frames,
            self.new_passes,
            self.draws,
            self.instances,
            self.static_draws,
            self.dynamic_draws,
            self.dynamic_rebuilds,
            names.join(", ")
        )
    }
}
