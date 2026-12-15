//! The golden sections' digest (`ee_render`'s `ge/golden.rs`, the part the terrain goldens use): each section's
//! first cases as text and an FNV-1a digest of all outputs, as the C++ driver printed them.

use ee_base::math::types::{Ge3DPoint, GeVector};

/// Outputs the C++ left unwritten.
pub(crate) const SENTINEL: f32 = -12345.5;

/// One section: the first cases as text (six here, four in the terrain file), an FNV-1a digest of all outputs.
pub(crate) struct Section {
    name: &'static str,
    count: usize,
    hash: u64,
    inputs: Vec<u32>,
    outputs: Vec<u32>,
    lines: String,
    shown: usize,
}

impl Section {
    pub(crate) fn new(name: &'static str) -> Self {
        Section {
            name,
            count: 0,
            hash: 0xcbf2_9ce4_8422_2325,
            inputs: Vec::new(),
            outputs: Vec::new(),
            lines: String::new(),
            shown: 6,
        }
    }

    pub(crate) fn showing(mut self, shown: usize) -> Self {
        self.shown = shown;
        self
    }

    pub(crate) fn i(&mut self, v: f32) {
        self.inputs.push(v.to_bits());
    }

    pub(crate) fn iu(&mut self, v: u32) {
        self.inputs.push(v);
    }

    pub(crate) fn o(&mut self, v: f32) {
        self.outputs.push(v.to_bits());
    }

    pub(crate) fn ou(&mut self, v: u32) {
        self.outputs.push(v);
    }

    pub(crate) fn op(&mut self, p: Ge3DPoint) {
        self.o(p.x);
        self.o(p.y);
        self.o(p.z);
    }

    pub(crate) fn ov(&mut self, v: GeVector) {
        self.o(v.x);
        self.o(v.y);
        self.o(v.z);
    }

    pub(crate) fn end(&mut self) {
        for v in &self.outputs {
            for k in 0..4 {
                self.hash ^= u64::from((v >> (8 * k)) & 0xff);
                self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        if self.count < self.shown {
            self.lines.push_str(self.name);
            for v in &self.inputs {
                self.lines.push_str(&format!(" {v:08x}"));
            }
            self.lines.push_str(" ->");
            for v in &self.outputs {
                self.lines.push_str(&format!(" {v:08x}"));
            }
            self.lines.push('\n');
        }
        self.count += 1;
        self.inputs.clear();
        self.outputs.clear();
    }

    pub(crate) fn text(&self) -> String {
        format!("# {} {} {:016x}\n{}", self.name, self.count, self.hash, self.lines)
    }
}
