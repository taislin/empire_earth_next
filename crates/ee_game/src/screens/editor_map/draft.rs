//! Map choices and edits retained by the editor. Tables follow the game's list order.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MapDraft {
    pub terrain_names: Vec<u32>,
    pub styles: Vec<String>,
    pub sizes: Vec<u32>,
    pub files: Vec<Vec<u8>>,
    width: usize,
    height: usize,
    terrain: usize,
    style: usize,
    size: usize,
    file: Option<usize>,
    seed: String,
    drawn_seed: i32,
    water_depth: String,
    water_cutoff: String,
    land_height: String,
    land_cutoff: String,
}

impl Default for MapDraft {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            terrain: 0,
            style: 0,
            size: 0,
            file: None,
            seed: "0".into(),
            drawn_seed: 0,
            water_depth: "0".into(),
            water_cutoff: "0".into(),
            land_height: "0".into(),
            land_cutoff: "0".into(),
            terrain_names: vec![],
            styles: vec![],
            sizes: vec![],
            files: vec![],
        }
    }
}

impl MapDraft {
    pub(crate) fn refresh_files(&mut self, names: Vec<Vec<u8>>) {
        self.file = None;
        self.files = names
            .into_iter()
            .filter_map(|mut name| {
                if name.len() <= 4 || !name[name.len() - 4..].eq_ignore_ascii_case(b".dat") {
                    return None;
                }
                name.truncate(name.len() - 4);
                Some(name)
            })
            .collect();
    }

    pub(crate) fn pick(&mut self, id: u32, row: usize) {
        match id {
            ID_WIDTH if row < MAP_SIZES.len() => self.width = row,
            ID_HEIGHT if row < MAP_SIZES.len() => self.height = row,
            ID_DEFAULT_TERRAIN if row < self.terrain_names.len() => self.terrain = row,
            ID_MAP_STYLE if row < self.styles.len() => self.style = row,
            ID_RANDOM_SIZE if row < self.sizes.len() => self.size = row,
            // SetCurrentSelection compares against zero when no list row has been selected yet.
            ID_ELEVATION_FILE if row <= self.files.len() && self.file.unwrap_or_default() != row => {
                self.file = Some(row)
            }
            _ => {}
        }
    }

    pub(crate) fn edit(&mut self, id: u32, text: String) {
        match id {
            ID_SEED_EDIT => self.seed = text,
            ID_WATER_DEPTH => self.water_depth = text,
            ID_WATER_CUTOFF => self.water_cutoff = text,
            ID_LAND_HEIGHT => self.land_height = text,
            ID_LAND_CUTOFF => self.land_cutoff = text,
            _ => {}
        }
    }

    pub(crate) fn elevation(&self) -> Option<MapElevation> {
        let file = self.files.get(self.file?.checked_sub(1)?)?.clone();
        Some(MapElevation {
            file,
            water_cutoff: self.water_cutoff.parse().unwrap_or_default(),
            water_depth: self.water_depth.parse().unwrap_or_default(),
            land_height: self.land_height.parse().unwrap_or_default(),
            land_cutoff: self.land_cutoff.parse().unwrap_or_default(),
        })
    }

    pub(crate) fn visible(&self, mode: MapMode, id: u32) -> bool {
        if MapMode::from_radio(id).is_some() {
            return true;
        }
        if mode == MapMode::Blank && self.file.unwrap_or_default() > 0 {
            match id {
                ID_HEIGHT | ID_HEIGHT_LABEL => return false,
                ID_LAND_CUTOFF_LABEL..=ID_WATER_CUTOFF => return true,
                _ => {}
            }
        }
        kind_controls(mode.radio_control()).contains(&id)
    }

    pub(crate) fn choices(&self, id: u32, tr: &mut impl FnMut(u32) -> String) -> (Vec<String>, Option<usize>) {
        let dimensions = || MAP_SIZES.iter().map(i32::to_string).collect();
        match id {
            ID_WIDTH => (dimensions(), Some(self.width)),
            ID_HEIGHT => (dimensions(), Some(self.height)),
            ID_DEFAULT_TERRAIN => (self.terrain_names.iter().copied().map(tr).collect(), Some(self.terrain)),
            ID_MAP_STYLE => (self.styles.clone(), Some(self.style)),
            ID_RANDOM_SIZE => (self.sizes.iter().copied().map(tr).collect(), Some(self.size)),
            ID_ELEVATION_FILE => {
                let mut lines = vec![tr(20009)];
                lines.extend(self.files.iter().map(|name| String::from_utf8_lossy(name).into_owned()));
                (lines, self.file)
            }
            _ => (vec![], None),
        }
    }

    pub(crate) fn text(&self, id: u32, tr: &mut impl FnMut(u32) -> String) -> String {
        tr(match id {
            ID_WIDTH_LABEL => IDS_MAP_WIDTH,
            ID_HEIGHT_LABEL => IDS_SE_MAP_MAP_HEIGHT,
            ID_BLANK_RADIO => IDS_BLANK,
            ID_SEED_RADIO => IDS_SEED,
            ID_RANDOM_RADIO => IDS_RANDOM,
            ID_DEFAULT_TERRAIN_LABEL => IDS_DEFAULT_TERRAIN,
            ID_MAP_STYLE_LABEL => IDS_SE_MAP_MAP_TYPE,
            ID_RANDOM_SIZE_LABEL => IDS_INGAME_MAP_SIZE,
            ID_ELEVATION_FILE_LABEL => IDS_ELEVATION_FILE,
            ID_LAND_CUTOFF_LABEL => IDS_LAND_CUTOFF,
            ID_LAND_HEIGHT_LABEL => IDS_LAND_HEIGHT,
            ID_WATER_DEPTH_LABEL => IDS_WATER_DEPTH,
            ID_WATER_CUTOFF_LABEL => IDS_WATER_CUTOFF,
            ID_SEED_EDIT => return self.seed.clone(),
            ID_SEED_LABEL => return self.drawn_seed.to_string(),
            ID_WATER_DEPTH => return self.water_depth.clone(),
            ID_WATER_CUTOFF => return self.water_cutoff.clone(),
            ID_LAND_HEIGHT => return self.land_height.clone(),
            ID_LAND_CUTOFF => return self.land_cutoff.clone(),
            _ => return String::new(),
        })
    }
}

impl MapTab {
    /// No model guard crosses a world operation. Creating a blank map re-enters the editor for its elevation.
    pub(crate) fn create_from_model<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let (mode, draft) = {
            let mut model = self.model.lock();
            model.map_elevation = if model.map_mode == MapMode::Blank { model.map.elevation() } else { None };
            (model.map_mode, model.map.clone())
        };
        match mode {
            MapMode::Blank => {
                let terrain = self.terrains.get(draft.terrain).copied().unwrap_or_default();
                let dims = [MAP_SIZES[draft.width], MAP_SIZES[draft.height], terrain, 0];
                call(h, EE_SCREENS_SEMP_OP_BLANK_MAP, [0; 3], dims, [0.0; 4]);
                op(h, EE_SCREENS_SEMP_OP_SEED_DRAW, 0, 0, 0);
            }
            MapMode::Random | MapMode::Seeded => {
                if mode == MapMode::Random {
                    let seed = op(h, EE_SCREENS_SEMP_OP_SEED_DRAW, 0, 0, 0);
                    self.model.lock().map_mut().drawn_seed = seed;
                } else {
                    op(h, EE_SCREENS_SEMP_OP_SEED_SET, 0, draft.seed.parse().unwrap_or_default(), 0);
                }
                op(h, EE_SCREENS_SEMP_OP_RANDOM_MAP, 0, draft.size as i32, draft.style as i32);
            }
        }
    }
}
