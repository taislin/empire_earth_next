//! The frame's passes in draw order.

/// One pass of the frame, in draw order (the plan's "sky -> terrain -> water -> shadows -> models -> effects ->
/// in-world 2D -> iced -> pointer").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pass {
    Sky,
    Terrain,
    Water,
    Shadows,
    Models,
    Effects,
    World2d,
    Overlay,
    Pointer,
}

impl Pass {
    /// Every pass, in draw order.
    pub const ALL: [Pass; 9] = [
        Pass::Sky,
        Pass::Terrain,
        Pass::Water,
        Pass::Shadows,
        Pass::Models,
        Pass::Effects,
        Pass::World2d,
        Pass::Overlay,
        Pass::Pointer,
    ];

    /// The passes drawn directly by the wgpu renderer.
    pub const PORTED: &'static [Pass] = &[
        Pass::Sky,
        Pass::Terrain,
        Pass::Water,
        Pass::Shadows,
        Pass::Models,
        Pass::Effects,
        Pass::World2d,
        Pass::Pointer,
    ];

    /// Whether the pass draws the 3D world (what the null 3D device skips between its key scenes: `EE_GX_NULL3D`).
    pub fn draws_world(self) -> bool {
        matches!(self, Pass::Sky | Pass::Terrain | Pass::Water | Pass::Shadows | Pass::Models | Pass::Effects)
    }

    pub fn name(self) -> &'static str {
        match self {
            Pass::Sky => "sky",
            Pass::Terrain => "terrain",
            Pass::Water => "water",
            Pass::Shadows => "shadows",
            Pass::Models => "models",
            Pass::Effects => "effects",
            Pass::World2d => "world-2d",
            Pass::Overlay => "overlay",
            Pass::Pointer => "pointer",
        }
    }
}
