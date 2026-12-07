//! The renderer's counters (`EE_RENDER_STATS=<n>`: a line every n frames).

use super::plan::Pass;

/// One frame's counts, or a sum of frames'.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    pub frames: u64,
    /// passes the new renderer drew
    pub new_passes: u64,
    /// passes the classic path drew
    pub classic_passes: u64,
    /// the new passes' draw calls and instances
    pub draws: u64,
    pub instances: u64,
}

impl FrameStats {
    pub fn add(&mut self, other: &FrameStats) {
        self.frames += other.frames;
        self.new_passes += other.new_passes;
        self.classic_passes += other.classic_passes;
        self.draws += other.draws;
        self.instances += other.instances;
    }

    /// The log line of a sum of frames.
    pub fn line(&self, ported: &[Pass]) -> String {
        let names: Vec<&str> = ported.iter().map(|p| p.name()).collect();
        format!(
            "renderer: {} frames, {} new passes, {} classic passes, {} draws, {} instances; ported [{}]",
            self.frames,
            self.new_passes,
            self.classic_passes,
            self.draws,
            self.instances,
            names.join(", ")
        )
    }
}
