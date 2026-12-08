//! In-world 2D frame description (R3.7): health/progress/conversion bars, building placement lines, drag selection
//! box, and floating in-world labels (including `EEE3DGoal` queue 3 text).
//!
//! Built on the CPU each frame and tested without a device; drawn by [`super::world2d_pass::World2dPass`].

use super::frame::{Rect, Rgba};
use super::textures::TextureId;

/// Line endpoint nudge matching `dx7/draw2d.rs` (`kLineOffset = 0.001`).
pub const LINE_OFFSET: f32 = 0.001;

/// Quad triangle indices matching `dx7/draw2d.rs` (`INDICES_QUAD`: TL, TR, BL, BL, TR, BR).
pub const QUAD_INDICES: [u32; 6] = [0, 1, 2, 2, 1, 3];

/// Size in bytes of one serialized [`World2dVertex`] (`position: [f32; 2]`, `uv: [f32; 2]`, `color: [f32; 4]`).
pub const WORLD2D_VERTEX_BYTES: usize = 32;

/// One vertex sent to [`super::world2d_pass::World2dPass`] in clip space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct World2dVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl World2dVertex {
    pub fn write_bytes(&self, out: &mut Vec<u8>) {
        for v in self.position {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.uv {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.color {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
}

/// A screen-space 4-corner shaded quad (unit/object health, progress, and conversion bar rhombi).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct World2dQuad {
    /// Rectangle in logical screen pixels.
    pub rect: Rect,
    /// Per-corner colours in `GERhombus` order: `[top_left, top_right, bottom_left, bottom_right]`.
    pub colors: [Rgba; 4],
    /// When true, drawn at depth 0.0 with `CompareFunction::Less` (no depth write), matching classic `draw_bars`
    /// so bars hide behind HUD panels whose z-buffer was cleared to 0.0.
    pub depth_test_zero: bool,
}

/// A screen-space line segment (building placement footprint lines and the drag selection box).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct World2dLine {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub start_color: Rgba,
    pub end_color: Rgba,
    pub uv_start: [f32; 2],
    pub uv_end: [f32; 2],
    /// Optional texture (e.g. `textures\DottedLine` for placement lines; `None` for flat selection box lines).
    pub texture: Option<TextureId>,
    /// When true, drawn at depth 0.0 with `CompareFunction::Less` (no depth write), matching classic `draw_placement`.
    pub depth_test_zero: bool,
}

/// Which of the two bar rhombus slots (`0` fill, `1` background) is being updated or drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BarSlot {
    Fill,
    Back,
}

impl BarSlot {
    pub fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(Self::Fill),
            1 => Some(Self::Back),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Fill => 0,
            Self::Back => 1,
        }
    }
}

/// Horizontal text alignment for [`World2dLabel`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum World2dAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// A floating in-world text label (unit command/debug labels and queue 3 `EEE3DGoal` text).
#[derive(Clone, Debug, PartialEq)]
pub struct World2dLabel {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub color: Rgba,
    /// Font height in logical pixels (e.g. 10, 12, 16 for Tahoma 10/12/16).
    pub font_height: i32,
    pub bold: bool,
    pub shadow: bool,
    pub align: World2dAlign,
    /// Clip rectangles in logical screen pixels (empty = full target). Each clip rectangle draws the label clipped
    /// to that region (matching classic `label_targets` view + bottom strip clipping).
    pub clips: Vec<Rect>,
}

/// All in-world 2D primitives recorded since the last `Pass::World2d` flush.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World2dDraws {
    /// 3D scene viewport rectangle `[x, y, w, h]` in logical pixels for viewport-local in-world draws
    /// (`depth_test_zero == true`: bars and placement lines). `None` falls back to the full target.
    pub viewport: Option<[u32; 4]>,
    pub quads: Vec<World2dQuad>,
    pub lines: Vec<World2dLine>,
    pub labels: Vec<World2dLabel>,
}

impl World2dDraws {
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty() && self.lines.is_empty() && self.labels.is_empty()
    }

    pub fn clear(&mut self) {
        self.quads.clear();
        self.lines.clear();
        self.labels.clear();
    }

    /// Records a unit/object health, progress, or conversion bar rhombus (opaque, depth-tested against z=0.0).
    pub fn push_bar_rhombus(&mut self, rect: Rect, colors: [Rgba; 4]) {
        self.quads.push(World2dQuad { rect, colors, depth_test_zero: true });
    }

    /// Records a building placement footprint line (textured with `DottedLine`, depth-tested against z=0.0).
    pub fn push_placement_line(
        &mut self,
        start: [f32; 2],
        end: [f32; 2],
        color: Rgba,
        start_u: f32,
        end_u: f32,
        texture: Option<TextureId>,
    ) {
        self.lines.push(World2dLine {
            start,
            end,
            start_color: color,
            end_color: color,
            uv_start: [start_u, 0.0],
            uv_end: [end_u, 1.0],
            texture,
            depth_test_zero: true,
        });
    }

    /// Records the 8 lines of the drag selection box (`EEUICSelectUnits`: 4 black shadow lines, then 4 white lines).
    pub fn push_selection_box(&mut self, segments: &[[f32; 4]; 8]) {
        for (i, p) in segments.iter().enumerate() {
            let color = if i < 4 { Rgba::new(0.0, 0.0, 0.0, 1.0) } else { Rgba::new(1.0, 1.0, 1.0, 1.0) };
            self.lines.push(World2dLine {
                start: [p[0], p[1]],
                end: [p[2], p[3]],
                start_color: color,
                end_color: color,
                uv_start: [0.0, 0.0],
                uv_end: [1.0, 1.0],
                texture: None,
                depth_test_zero: false,
            });
        }
    }

    /// Records a floating in-world label.
    pub fn push_label(&mut self, label: World2dLabel) {
        if !label.text.is_empty() {
            self.labels.push(label);
        }
    }
}

/// Converts a logical screen-space point `(x, y)` to clip space (exact edges, for CPU-rasterized label quads).
pub fn screen_to_clip(x: f32, y: f32, size: (u32, u32)) -> [f32; 2] {
    let w = size.0.max(1) as f32;
    let h = size.1.max(1) as f32;
    [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0]
}

/// Converts a viewport-local 2D point `(x, y)` to clip space matching `dx7/raster.rs::set_2d_mode` plus Direct3D 7's
/// half-pixel centre shift (`gx/shaders.rs`: `clip.x += 1 / w`, `clip.y -= 1 / h`).
pub fn screen_to_clip_d3d7(x: f32, y: f32, size: (u32, u32)) -> [f32; 2] {
    let w = size.0.max(1) as f32;
    let h = size.1.max(1) as f32;
    [(x + 0.5) / w * 2.0 - 1.0, 1.0 - (y + 0.5) / h * 2.0]
}

/// Builds indexed clip-space vertices for a slice of [`World2dQuad`]s.
pub fn build_quad_vertices(quads: &[World2dQuad], size: (u32, u32)) -> (Vec<World2dVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(quads.len() * 4);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    for q in quads {
        let base = vertices.len() as u32;
        let x0 = q.rect.x;
        let y0 = q.rect.y;
        let x1 = q.rect.x + q.rect.w;
        let y1 = q.rect.y + q.rect.h;
        let corners = [
            (x0, y0, [0.0, 0.0], q.colors[0]),
            (x1, y0, [1.0, 0.0], q.colors[1]),
            (x0, y1, [0.0, 1.0], q.colors[2]),
            (x1, y1, [1.0, 1.0], q.colors[3]),
        ];
        for (x, y, uv, c) in corners {
            vertices.push(World2dVertex { position: screen_to_clip_d3d7(x, y, size), uv, color: [c.r, c.g, c.b, c.a] });
        }
        for &idx in &QUAD_INDICES {
            indices.push(base + idx);
        }
    }
    (vertices, indices)
}

/// Builds clip-space `LineList` vertices for a slice of [`World2dLine`]s (applying `LINE_OFFSET`).
pub fn build_line_vertices(lines: &[World2dLine], size: (u32, u32)) -> Vec<World2dVertex> {
    let mut vertices = Vec::with_capacity(lines.len() * 2);
    for l in lines {
        let sc = l.start_color;
        let ec = l.end_color;
        vertices.push(World2dVertex {
            position: screen_to_clip_d3d7(l.start[0] + LINE_OFFSET, l.start[1] + LINE_OFFSET, size),
            uv: l.uv_start,
            color: [sc.r, sc.g, sc.b, sc.a],
        });
        vertices.push(World2dVertex {
            position: screen_to_clip_d3d7(l.end[0] + LINE_OFFSET, l.end[1] + LINE_OFFSET, size),
            uv: l.uv_end,
            color: [ec.r, ec.g, ec.b, ec.a],
        });
    }
    vertices
}

/// Builds 6 clip-space vertices (two triangles) for a textured screen quad (such as a rasterized label).
pub fn build_textured_quad(rect: Rect, size: (u32, u32)) -> [World2dVertex; 6] {
    let tl = screen_to_clip(rect.x, rect.y, size);
    let tr = screen_to_clip(rect.x + rect.w, rect.y, size);
    let bl = screen_to_clip(rect.x, rect.y + rect.h, size);
    let br = screen_to_clip(rect.x + rect.w, rect.y + rect.h, size);
    let white = [1.0, 1.0, 1.0, 1.0];
    [
        World2dVertex { position: tl, uv: [0.0, 0.0], color: white },
        World2dVertex { position: tr, uv: [1.0, 0.0], color: white },
        World2dVertex { position: bl, uv: [0.0, 1.0], color: white },
        World2dVertex { position: bl, uv: [0.0, 1.0], color: white },
        World2dVertex { position: tr, uv: [1.0, 0.0], color: white },
        World2dVertex { position: br, uv: [1.0, 1.0], color: white },
    ]
}

/// Converts a logical clip [`Rect`] to a physical scissor rectangle `[x, y, w, h]` clamped to `physical`.
/// Returns `None` when the resulting scissor rectangle is empty.
pub fn scissor_rect(clip: Rect, logical: (u32, u32), physical: (u32, u32)) -> Option<[u32; 4]> {
    let (lw, lh) = (logical.0.max(1) as f32, logical.1.max(1) as f32);
    let (pw, ph) = (physical.0 as f32, physical.1 as f32);
    let sx = pw / lw;
    let sy = ph / lh;
    let x0 = (clip.x * sx).floor().clamp(0.0, pw) as u32;
    let y0 = (clip.y * sy).floor().clamp(0.0, ph) as u32;
    let x1 = ((clip.x + clip.w) * sx).ceil().clamp(0.0, pw) as u32;
    let y1 = ((clip.y + clip.h) * sy).ceil().clamp(0.0, ph) as u32;
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}
