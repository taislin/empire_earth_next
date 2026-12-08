//! Legacy `config.yaml` `render.engine` enum kept only for backward config compatibility (all 3D, in-world 2D, and
//! pointer rendering runs unconditionally on `wgpu`).

/// Backward-compatibility enum for `config.yaml`'s accepted-and-ignored `render.engine` key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Engine {
    Classic,
    #[default]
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
