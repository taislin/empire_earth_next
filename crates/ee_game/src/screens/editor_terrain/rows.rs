//! Terrain controls in the editor's design coordinates. Slot six remains the game canvas.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TerrainRow {
    Radio(TerrainPaintMode),
    TypeLabel,
    ColourLabel,
    Types,
    Colours,
    Preview,
}
impl TerrainRow {
    pub const GROUP: i32 = 3;
    pub const ALL: [Self; 7] = [
        Self::Radio(TerrainPaintMode::Terrain),
        Self::Radio(TerrainPaintMode::Bulldozer),
        Self::TypeLabel,
        Self::ColourLabel,
        Self::Types,
        Self::Colours,
        Self::Preview,
    ];
    pub fn id(self) -> u32 {
        match self {
            Self::Radio(m) => m.control_id(),
            Self::TypeLabel => ID_TYPE_LABEL,
            Self::ColourLabel => ID_COLOR_LABEL,
            Self::Types => ID_TYPE_LIST,
            Self::Colours => ID_COLOR_LIST,
            Self::Preview => ID_BITMAP,
        }
    }
    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.id() == id)
    }
    pub fn at(first: u32, index: u32) -> Option<Self> {
        match index.checked_sub(first)? {
            k @ 0..=5 => Some(Self::ALL[k as usize]),
            7 => Some(Self::Preview),
            _ => None,
        }
    }
    pub fn text(self, tr: impl FnOnce(u32) -> String) -> String {
        tr(match self {
            Self::Radio(TerrainPaintMode::Terrain) => IDS_SE_TERRAIN as u32,
            Self::Radio(TerrainPaintMode::Bulldozer) => IDS_BULLDOZER as u32,
            Self::TypeLabel => IDS_TERRAIN_TYPE,
            Self::ColourLabel => IDS_TERRAIN_COLOR,
            _ => return String::new(),
        })
    }
    pub fn bounds(self) -> [f32; 4] {
        match self {
            Self::Radio(TerrainPaintMode::Terrain) => [115., 621., 239., 640.],
            Self::Radio(TerrainPaintMode::Bulldozer) => [115., 645., 239., 664.],
            Self::TypeLabel => [250., 621., 449., 631.],
            Self::ColourLabel => [455., 621., 574., 631.],
            Self::Types => [250., 636., 449., 720.],
            Self::Colours => [455., 636., 574., 720.],
            Self::Preview => [584., 646., 647., 709.],
        }
    }
    pub fn visible(self, mode: TerrainPaintMode) -> bool {
        matches!(self, Self::Radio(_)) || mode == TerrainPaintMode::Terrain
    }
}
