//! The switch between the two renderers (config.yaml `render.engine`).

/// Which renderer draws the frame. `Classic` is the Graphics Engine over DX7 and GX, the original's path; `Wgpu` is
/// the new renderer, which draws the passes it has ported and lets the classic path draw the rest into the same
/// targets (docs/progress/renderer-simplification-plan.md R2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Engine {
    #[default]
    Classic,
    Wgpu,
}

impl Engine {
    /// Every engine, in config.yaml's order (its value is the index in the settings record).
    pub const ALL: [Engine; 2] = [Engine::Classic, Engine::Wgpu];

    /// The config.yaml word.
    pub fn word(self) -> &'static str {
        match self {
            Engine::Classic => "classic",
            Engine::Wgpu => "wgpu",
        }
    }

    /// The engine a config.yaml word names (ASCII case ignored, surrounding blanks too).
    pub fn from_word(word: &str) -> Option<Engine> {
        let word = word.trim();
        Engine::ALL.into_iter().find(|e| e.word().eq_ignore_ascii_case(word))
    }

    /// The engine of a settings record's index (an unknown one is the default).
    pub fn from_index(index: i32) -> Engine {
        usize::try_from(index).ok().and_then(|i| Engine::ALL.get(i).copied()).unwrap_or_default()
    }

    /// The settings record's index.
    pub fn index(self) -> i32 {
        Engine::ALL.iter().position(|e| *e == self).unwrap_or(0) as i32
    }
}
