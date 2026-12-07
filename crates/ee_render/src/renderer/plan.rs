//! The frame's passes in draw order, and which path draws each.

use super::engine::Engine;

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

    /// The passes the new renderer draws under `render.engine: wgpu` (R3 adds one per step).
    pub const PORTED: &'static [Pass] = &[];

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

/// Who draws a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// the Graphics Engine, DX7 and GX, as before
    Classic,
    /// the new renderer's own pass
    New,
}

/// The frame's passes and their paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FramePlan {
    steps: Vec<(Pass, Path)>,
}

impl FramePlan {
    /// The plan of `engine` with `ported` passes on the new path (the classic engine ports none).
    pub fn new(engine: Engine, ported: &[Pass]) -> FramePlan {
        let steps = Pass::ALL
            .into_iter()
            .map(|pass| {
                let path = if engine == Engine::Wgpu && ported.contains(&pass) { Path::New } else { Path::Classic };
                (pass, path)
            })
            .collect();
        FramePlan { steps }
    }

    /// The plan the game runs for `engine`.
    pub fn for_engine(engine: Engine) -> FramePlan {
        FramePlan::new(engine, Pass::PORTED)
    }

    pub fn path(&self, pass: Pass) -> Path {
        self.steps.iter().find(|(p, _)| *p == pass).map_or(Path::Classic, |(_, path)| *path)
    }

    /// Whether the classic path still draws `pass`.
    pub fn classic(&self, pass: Pass) -> bool {
        self.path(pass) == Path::Classic
    }

    /// The passes in draw order with their paths.
    pub fn steps(&self) -> &[(Pass, Path)] {
        &self.steps
    }

    /// The passes the new renderer draws, in draw order.
    pub fn new_passes(&self) -> impl Iterator<Item = Pass> + '_ {
        self.steps.iter().filter(|(_, path)| *path == Path::New).map(|(pass, _)| *pass)
    }
}
