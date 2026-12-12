//! Logical panel controls, in form index order. Their bounds are inclusive design pixels.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MapKind {
    Label,
    Radio,
    Combo,
    Edit,
    Create,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MapRow {
    pub id: u32,
    pub kind: MapKind,
}

impl MapRow {
    pub const ALL: [Self; 26] = {
        use MapKind::*;
        [
            Self::new(ID_WIDTH_LABEL, Label),
            Self::new(ID_HEIGHT_LABEL, Label),
            Self::new(ID_WIDTH, Combo),
            Self::new(ID_HEIGHT, Combo),
            Self::new(ID_DEFAULT_TERRAIN_LABEL, Label),
            Self::new(ID_MAP_STYLE_LABEL, Label),
            Self::new(ID_MAP_STYLE, Combo),
            Self::new(ID_DEFAULT_TERRAIN, Combo),
            Self::new(ID_SEED_EDIT, Edit),
            Self::new(ID_SEED_LABEL, Label),
            Self::new(ID_BLANK_RADIO, Radio),
            Self::new(ID_RANDOM_RADIO, Radio),
            Self::new(ID_SEED_RADIO, Radio),
            Self::new(ID_CREATE_MAP, Create),
            Self::new(ID_RANDOM_SIZE_LABEL, Label),
            Self::new(ID_RANDOM_SIZE, Combo),
            Self::new(ID_ELEVATION_FILE_LABEL, Label),
            Self::new(ID_ELEVATION_FILE, Combo),
            Self::new(ID_WATER_DEPTH_LABEL, Label),
            Self::new(ID_WATER_DEPTH, Edit),
            Self::new(ID_WATER_CUTOFF_LABEL, Label),
            Self::new(ID_WATER_CUTOFF, Edit),
            Self::new(ID_LAND_HEIGHT_LABEL, Label),
            Self::new(ID_LAND_HEIGHT, Edit),
            Self::new(ID_LAND_CUTOFF_LABEL, Label),
            Self::new(ID_LAND_CUTOFF, Edit),
        ]
    };
    pub const GROUP: i32 = 1;
    const fn new(id: u32, kind: MapKind) -> Self {
        Self { id, kind }
    }
    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.id == id)
    }
    pub fn at(first: u32, index: u32) -> Option<Self> {
        Self::ALL.get(index.checked_sub(first)? as usize).copied()
    }
    pub fn help_id(self) -> u32 {
        match self.id {
            ID_ELEVATION_FILE => 11006,
            ID_WATER_DEPTH => IDS_THIS_IS_MAXIMUM_DEPTH_THAT_WATER,
            ID_WATER_CUTOFF => IDS_THIS_IS_DEPTH_IN_METERS,
            ID_LAND_HEIGHT => IDS_THIS_IS_MAXIMUM_HEIGHT_THAT_LAND,
            ID_LAND_CUTOFF => IDS_THIS_IS_HEIGHT_IN_METERS,
            _ => 0,
        }
    }
    pub fn visible(self, draft: &MapDraft, mode: MapMode) -> bool {
        self.kind == MapKind::Create || draft.visible(mode, self.id)
    }
    pub fn value(self, draft: &MapDraft, tr: &mut impl FnMut(u32) -> String) -> (String, Vec<String>, Option<usize>) {
        let (lines, selected) = draft.choices(self.id, tr);
        let text = match self.kind {
            MapKind::Create => tr(20012),
            MapKind::Combo => lines.get(selected.unwrap_or_default()).cloned().unwrap_or_default(),
            _ => draft.text(self.id, tr),
        };
        (text, lines, selected)
    }
    pub(crate) fn bounds(self) -> [f32; 4] {
        match self.id {
            ID_CREATE_MAP => [25., 699., 284., 719.],
            0x66 => [130., 616., 204., 626.],
            0x67 => [210., 616., 284., 626.],
            0x6b => [130., 631., 204., 650.],
            0x6c => [210., 631., 284., 650.],
            0x64 | 0x68 => [130., 654., 283., 664.],
            0x69 | 0x6a => [130., 669., 283., 688.],
            0x70 | 0x71 => [45., 680., 94., 694.],
            0x6e => [25., 616., 124., 635.],
            0x6f => [25., 636., 124., 655.],
            0x6d => [25., 656., 124., 675.],
            0x73 => [130., 616., 283., 626.],
            0x72 => [130., 631., 283., 650.],
            0x74 => [299., 616., 498., 626.],
            0x75 => [299., 631., 498., 650.],
            0x7b => [299., 656., 448., 670.],
            0x7c => [449., 656., 497., 670.],
            0x7a => [299., 671., 448., 685.],
            0x7d => [449., 671., 497., 685.],
            0x77 => [299., 686., 448., 700.],
            0x79 => [449., 686., 497., 700.],
            0x76 => [299., 701., 448., 715.],
            0x78 => [449., 701., 497., 715.],
            _ => unreachable!("map panel control"),
        }
    }
}
