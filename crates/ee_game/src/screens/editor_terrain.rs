//! The terrain palette owns its sorted table rows and thumbnails. The model holds the selected
//! type, colour, paint mode and current preview. The tab owns its active brush stroke.

mod preview;
pub(crate) use preview::Preview;
mod rows;
use crate::screens::editor_form::SharedEditorModel;
pub(crate) use rows::TerrainRow;

use crate::screens::editor_elevation::{EE_SCREENS_SEEL_OP_HIGHLIGHT, EE_SCREENS_SEEL_OP_MOUSE};
use crate::screens::editor_players::SeplHost;

/// Highlight the terrain tile at the mouse point.
pub const EE_SCREENS_SEEL_HIGHLIGHT_POINT: i32 = 1;

/// Enumerate the terrain colour types or the localized, sorted terrains.
pub const EE_SCREENS_SETN_OP_TABLES: u32 = 1000;
/// Terrain ID and colour type.
pub const EE_SCREENS_SETN_OP_TERRAIN: u32 = 1001;
pub const EE_SCREENS_SETN_OP_COLOR_TYPE: u32 = 1002;
pub const EE_SCREENS_SETN_OP_TYPE_TABLE: u32 = 1003;

pub const EE_SCREENS_SETN_OP_POST: u32 = 1021;

/// The tab's members (`ee_screens_setn_call`).
pub const EE_SCREENS_SETN_UPDATE: u32 = 1;
pub const EE_SCREENS_SETN_MOUSE_MOVE: u32 = 2;
pub const EE_SCREENS_SETN_ENTER: u32 = 3;
pub const EE_SCREENS_SETN_LEAVE: u32 = 4;
/// The type list's and the colour list's selection-changed events (the list at p).
#[cfg(test)]
pub const EE_SCREENS_SETN_TYPE_CHANGE: u32 = 5;
#[cfg(test)]
pub const EE_SCREENS_SETN_COLOR_CHANGE: u32 = 6;

/// The gate's reads (`ee_screens_setn_get`): the selected terrain, the terrains' count and ids, the colour types'.
pub const EE_SCREENS_SETN_GET_SELECTED: u32 = 1;
pub const EE_SCREENS_SETN_GET_TERRAIN_COUNT: u32 = 2;
pub const EE_SCREENS_SETN_GET_TERRAIN_ID: u32 = 3;
pub const EE_SCREENS_SETN_GET_COLOR_COUNT: u32 = 4;
pub const EE_SCREENS_SETN_GET_COLOR_ID: u32 = 5;

const IDS_SE_TERRAIN: i32 = 20508;
const IDS_BULLDOZER: i32 = 20510;
const IDS_TERRAIN_TYPE: u32 = 20511;
const IDS_TERRAIN_COLOR: u32 = 20542;

const ID_TERRAIN_BUTTON: u32 = 0xc8;
const ID_BITMAP: u32 = 0xc9;
const ID_MOUNTAINS_BUTTON: u32 = 0xca;
const ID_TYPE_LABEL: u32 = 0xcb;
const ID_TYPE_LIST: u32 = 0xcc;
const ID_COLOR_LABEL: u32 = 0xce;
const ID_COLOR_LIST: u32 = 0xcf;

const LOAD: i32 = 0x408;
const UNLOAD: i32 = 0x409;
/// Painting mode shared by the editor, its paint area and the legacy radio callbacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerrainPaintMode {
    #[default]
    Terrain,
    Bulldozer,
}

impl TerrainPaintMode {
    pub const fn control_id(self) -> u32 {
        match self {
            Self::Terrain => ID_TERRAIN_BUTTON,
            Self::Bulldozer => ID_MOUNTAINS_BUTTON,
        }
    }

    pub(crate) fn from_radio(id: u32) -> Option<Self> {
        match id {
            ID_TERRAIN_BUTTON => Some(Self::Terrain),
            ID_MOUNTAINS_BUTTON => Some(Self::Bulldozer),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TerrainSelection {
    pub mode: TerrainPaintMode,
    pub kind: Option<u32>,
    pub colour: Option<u32>,
    pub kind_top: usize,
    pub colour_top: usize,
}

pub(crate) const PALETTE_ROWS: usize = 5;

fn call<H: SeplHost + ?Sized>(
    h: &mut H,
    op: u32,
    p: [usize; 3],
    i: [i32; 4],
    f: [f32; 4],
) -> (i32, [i32; 4], [f32; 4]) {
    let (mut i, mut f) = (i, f);
    let r = h.op(op, p, &mut i, &mut f);
    (r, i, f)
}

fn op<H: SeplHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], i: [i32; 4]) -> i32 {
    call(h, op, p, i, [0.0; 4]).0
}

/// One terrain as the tab reads it.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Terrain {
    table: usize,
    id: i32,
    colour_type: i32,
}

/// The paint area's action (`CreatePaintAction`): none, a terrain (its id, the colour type's id), the bulldozer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaintAction {
    None,
    Terrain(i32, i32),
    Bulldozer,
}

#[derive(Default)]
pub struct TerrainTab {
    form: usize,
    terrains: Vec<Terrain>,
    pub(crate) entries: Vec<(String, String)>,
    pub(crate) ramps: Vec<Vec<[f32; 3]>>,
    colours: Vec<(usize, i32)>,
    /// each terrain's colour set (the colour list's line)
    pub(crate) sets: Vec<i32>,
    pub(crate) previews: std::sync::Arc<[Option<iced_core::image::Handle>]>,
    #[cfg(not(test))]
    pub(crate) canvas: super::editor_paint::live::Canvas,
    model: SharedEditorModel,
}

fn tables<H: SeplHost + ?Sized>(h: &mut H, kind: i32) -> Vec<usize> {
    let n = op(h, EE_SCREENS_SETN_OP_TABLES, [0; 3], [kind, 0, 0, 0]).max(0) as usize;
    let mut v = vec![0usize; n];
    op(h, EE_SCREENS_SETN_OP_TABLES, [v.as_mut_ptr() as usize, 0, 0], [kind, n as i32, 0, 0]);
    v
}

impl TerrainTab {
    pub(crate) fn from_tables<H: SeplHost + ?Sized>(h: &mut H, form: usize, model: SharedEditorModel) -> Self {
        let mut t = TerrainTab { form, model, ..Default::default() };
        for c in tables(h, 0) {
            let id = op(h, EE_SCREENS_SETN_OP_COLOR_TYPE, [c, 0, 0], [0; 4]);
            t.colours.push((c, id));
        }
        for table in tables(h, 1) {
            let (_, i, _) = call(h, EE_SCREENS_SETN_OP_TERRAIN, [table, 0, 0], [0; 4], [0.0; 4]);
            t.terrains.push(Terrain { table, id: i[0], colour_type: i[1] });
        }

        // each terrain's colour set: the colour list's line of its colour type (0 without one)
        let mut sets = vec![0i32; t.terrains.len()];
        for (k, terrain) in t.terrains.iter().enumerate() {
            let mut ty = 0usize;
            op(
                h,
                EE_SCREENS_SETN_OP_TYPE_TABLE,
                [&mut ty as *mut usize as usize, 0, 0],
                [terrain.colour_type, 0, 0, 0],
            );
            if ty == 0 {
                continue;
            }
            if let Some(j) = t.colours.iter().position(|c| c.0 == ty) {
                sets[k] = j as i32;
            }
        }
        t.model.lock().terrain = TerrainSelection {
            mode: TerrainPaintMode::Terrain,
            kind: (!t.terrains.is_empty()).then_some(0),
            colour: sets.first().copied().map(|set| set as u32),
            colour_top: (sets.first().copied().unwrap_or_default() as usize).saturating_sub(PALETTE_ROWS - 1),
            kind_top: 0,
        };
        t.sets = sets;

        t
    }

    /// Reserve the six palette slots, world canvas and preview for scripted control queries.
    pub(crate) fn mount(&self, index: &mut u32) {
        let mut model = self.model.lock();
        model.terrain_start = Some(*index);
        model.terrain_centered = true;
        *index += TerrainRow::ALL.len() as u32 + 1;
    }

    /// Use the same filtered, sorted table order for the palette, paint actions and preview.
    pub(crate) fn load_palette(
        &mut self,
        mut entry: impl FnMut(usize) -> (String, String),
        mut ramp: impl FnMut(usize) -> Vec<[f32; 3]>,
    ) {
        self.entries = self.terrains.iter().map(|terrain| entry(terrain.table)).collect();
        self.ramps = self.colours.iter().map(|&(table, _)| ramp(table)).collect();
    }

    fn post<H: SeplHost + ?Sized>(&self, h: &mut H, message: i32, terrain: usize) {
        op(h, EE_SCREENS_SETN_OP_POST, [self.form, 0, 0], [message, self.terrains[terrain].id, 0, 0]);
    }

    pub fn enter<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.model.lock().terrain_active = true;
        let selected = self.model.lock().terrain.kind;
        self.refresh_preview();
        if let Some(s) = selected {
            self.post(h, LOAD, s as usize);
        }
    }

    /// The selected preview persists when the tab closes, but the list no longer shows thumbnails.
    pub fn leave<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let selected = self.model.lock().terrain.kind;
        if let Some(s) = selected {
            if (s as usize) < self.terrains.len() {
                self.post(h, UNLOAD, s as usize);
            }
        }
        self.model.lock().terrain_active = false;
    }

    /// `SelectTerrain(line)`: the old terrain unloaded, the new one loaded (none out of range).
    pub fn select_terrain<H: SeplHost + ?Sized>(&self, h: &mut H, line: u32) {
        let old = self.model.lock().terrain.kind;
        if let Some(old) = old {
            self.post(h, UNLOAD, old as usize);
        }
        if (line as usize) < self.terrains.len() {
            self.model.lock().terrain.kind = Some(line);
            self.post(h, LOAD, line as usize);
        } else {
            self.model.lock().terrain.kind = None;
        }
    }

    /// The iced lists supply the chosen row directly. The type list also selects its default colour.
    pub(crate) fn pick_type<H: SeplHost + ?Sized>(&self, h: &mut H, row: u32) {
        if let Some(&set) = self.sets.get(row as usize) {
            {
                let mut model = self.model.lock();
                let terrain = &mut model.terrain;
                terrain.colour = Some(set as u32);
                // Selecting a type scrolls its default colour into view.
                let row = set as usize;
                terrain.colour_top = terrain.colour_top.clamp(row.saturating_sub(PALETTE_ROWS - 1), row);
            }
            self.select_terrain(h, row);
            self.refresh_preview();
        }
    }

    pub(crate) fn pick_colour(&self, row: u32) {
        if (row as usize) < self.colours.len() {
            self.model.lock().terrain.colour = Some(row);
            self.refresh_preview();
        }
    }

    /// `Update`: the highlight follows the mouse while the editor is the current form.
    pub fn update<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let (current, _, f) = call(h, EE_SCREENS_SEEL_OP_MOUSE, [self.form, 0, 0], [0; 4], [0.0; 4]);
        if current != 0 {
            self.mouse_move(h, [f[0], f[1]]);
        }
    }

    /// `MouseMove(location)`: the brush highlight at the map point under it inside the game view (centred unless
    /// the bulldozer is checked), else hidden.
    pub fn mouse_move<H: SeplHost + ?Sized>(&self, h: &mut H, at: [f32; 2]) {
        let bulldozer = self.model.lock().terrain.mode == TerrainPaintMode::Bulldozer;
        call(
            h,
            EE_SCREENS_SEEL_OP_HIGHLIGHT,
            [self.form, 0, 0],
            [EE_SCREENS_SEEL_HIGHLIGHT_POINT, i32::from(!bulldozer), 0, 0],
            [at[0], at[1], 0.0, 0.0],
        );
    }

    /// `CreatePaintAction`'s choice: the terrain radio checked, a terrain with its colour type (the selected one, else
    /// the terrain's own type used as a line, an id 0 past the list's end; none without a selected terrain), else the
    /// bulldozer.
    pub fn paint_action(&self) -> (PaintAction, Option<bool>) {
        let selection = self.model.lock().terrain;
        if selection.mode == TerrainPaintMode::Bulldozer {
            return (PaintAction::Bulldozer, Some(false));
        }
        let Some(ty) = selection.kind else { return (PaintAction::None, None) };
        let Some(terrain) = self.terrains.get(ty as usize) else { return (PaintAction::None, None) };
        let colour = selection.colour.unwrap_or(terrain.colour_type as u32);
        let colour_id = self.colours.get(colour as usize).map_or(0, |c| c.1);
        (PaintAction::Terrain(terrain.id, colour_id), Some(true))
    }

    /// Capture the offset when a stroke begins. Radio changes alone never move a running stroke.
    pub(crate) fn begin_paint(&self) -> PaintAction {
        let (action, centered) = self.paint_action();
        if let Some(centered) = centered {
            self.model.lock().terrain_centered = centered;
        }
        action
    }

    /// The gate's reads (`EE_SCREENS_SETN_GET_*`).
    pub fn get(&self, what: u32, k: u32) -> i32 {
        match what {
            EE_SCREENS_SETN_GET_SELECTED => self.model.lock().terrain.kind.map_or(-1, |s| s as i32),
            EE_SCREENS_SETN_GET_TERRAIN_COUNT => self.terrains.len() as i32,
            EE_SCREENS_SETN_GET_TERRAIN_ID => self.terrains.get(k as usize).map_or(-1, |t| t.id),
            EE_SCREENS_SETN_GET_COLOR_COUNT => self.colours.len() as i32,
            EE_SCREENS_SETN_GET_COLOR_ID => self.colours.get(k as usize).map_or(-1, |c| c.1),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests;
