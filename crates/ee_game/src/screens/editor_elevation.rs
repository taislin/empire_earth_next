//! Scenario editor elevation controls and the world painting canvas.
use crate::screens::editor_players::SeplHost;
/// -> whether the form p0 is its manager's current form; the mouse's position into f0, f1.
pub const EE_SCREENS_SEEL_OP_MOUSE: u32 = 905;
/// The brush highlight of the form p0 at the tile under (f0, f1) when the view holds it (shown), else hidden; i0
/// `EE_SCREENS_SEEL_HIGHLIGHT_POINT` (the terrain tab's): at the map point there, centred by i1.
pub const EE_SCREENS_SEEL_OP_HIGHLIGHT: u32 = 906;

/// The tab's members (`ee_screens_seel_call`).
pub const EE_SCREENS_SEEL_UPDATE: u32 = 1;
pub const EE_SCREENS_SEEL_MOUSE_MOVE: u32 = 2;

const IDS_PAINT_HILLS: u32 = 30465;
const IDS_PAINT_CLIFFS: u32 = 30466;
const IDS_PAINT_CLIFF_PATHS: u32 = 30467;
const IDS_SE_MAP_TERRAIN: u32 = 20018;
const IDS_SE_MAP_ELEVATION: u32 = 20019;

const ID_RAISE: u32 = 0x96;
const ID_LOWER: u32 = 0x97;
const ID_LEVEL: u32 = 0xa0;
const ID_ELEVATION_TITLE: u32 = 0x98;
const ID_STRENGTH_TITLE: u32 = 0x99;
const ID_STRENGTH_LABEL: u32 = 0x9f;

/// Elevation sculpting tools (`editor_elevation.rs`, ids 0x96, 0x97, 0xa0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElevationTool {
    #[default]
    Hills,
    Cliffs,
    CliffPaths,
}

impl ElevationTool {
    pub const ALL: [ElevationTool; 3] = [ElevationTool::Hills, ElevationTool::Cliffs, ElevationTool::CliffPaths];

    pub const fn string_id(self) -> u32 {
        match self {
            ElevationTool::Hills => IDS_PAINT_HILLS,
            ElevationTool::Cliffs => IDS_PAINT_CLIFFS,
            ElevationTool::CliffPaths => IDS_PAINT_CLIFF_PATHS,
        }
    }

    pub const fn control_id(self) -> u32 {
        match self {
            ElevationTool::Hills => ID_RAISE,
            ElevationTool::Cliffs => ID_LOWER,
            ElevationTool::CliffPaths => ID_LEVEL,
        }
    }

    pub(crate) fn from_radio(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.control_id() == id)
    }

    pub(crate) fn slider(self) -> u32 {
        if self == Self::Hills {
            0x9d
        } else {
            0xa2
        }
    }

    pub(crate) fn maximum(self) -> i32 {
        if self == Self::Hills {
            64
        } else {
            16
        }
    }

    pub(crate) fn default_value(self) -> i32 {
        if self == Self::Hills {
            40
        } else {
            10
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElevationState {
    pub tool: ElevationTool,
    height: i32,
    strength: i32,
    /// Both tracks write the same label. Cliff paths hide it without clearing its last value.
    label_tool: ElevationTool,
}

impl Default for ElevationState {
    fn default() -> Self {
        Self {
            tool: ElevationTool::Hills,
            height: ElevationTool::Hills.default_value(),
            strength: ElevationTool::Cliffs.default_value(),
            label_tool: ElevationTool::Hills,
        }
    }
}

impl ElevationState {
    pub(crate) fn select(&mut self, tool: ElevationTool) {
        self.tool = tool;
        if tool != ElevationTool::CliffPaths {
            self.label_tool = tool;
        }
    }

    pub(crate) fn position(self, tool: ElevationTool) -> i32 {
        if tool == ElevationTool::Hills {
            self.height
        } else {
            self.strength
        }
    }

    pub(crate) fn value(self) -> i32 {
        self.position(self.tool)
    }

    /// The paint action uses the signed level. The cliff label scales it by four.
    pub(crate) fn paint(self) -> (ElevationTool, i8) {
        (self.tool, (self.tool.default_value() - self.value()) as i8)
    }

    pub(crate) fn label(self) -> i32 {
        40 - self.position(self.label_tool) * (64 / self.label_tool.maximum())
    }

    /// Both tracks are at 297,638..316,720. The square thumb can move 64 design pixels.
    pub(crate) fn thumb(self) -> [i32; 4] {
        let top = 638 + self.value() * 64 / self.tool.maximum();
        [297, top, 316, top + 19]
    }

    pub(crate) fn drag(&mut self, slider: u32, y: i32) {
        let value = (y.clamp(638, 702) - 638) * self.tool.maximum() / 64;
        self.set(slider, value);
    }

    pub(crate) fn page(&mut self, slider: u32, y: i32) {
        if (638..=720).contains(&y) {
            self.set(slider, self.value() + if y < self.thumb()[1] { -1 } else { 1 });
        }
    }

    fn set(&mut self, slider: u32, value: i32) {
        if slider == self.tool.slider() {
            self.set_position(self.tool, value);
        }
    }

    pub(crate) fn set_position(&mut self, tool: ElevationTool, value: i32) {
        let value = value.clamp(0, tool.maximum());
        match tool {
            ElevationTool::Hills => self.height = value,
            ElevationTool::Cliffs => self.strength = value,
            ElevationTool::CliffPaths => return,
        }
        self.label_tool = tool;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElevationRow {
    Radio(ElevationTool),
    Terrain,
    Elevation,
    Value,
    Slider(ElevationTool),
}
impl ElevationRow {
    pub const ALL: [Self; 8] = [
        Self::Radio(ElevationTool::Hills),
        Self::Radio(ElevationTool::Cliffs),
        Self::Radio(ElevationTool::CliffPaths),
        Self::Terrain,
        Self::Elevation,
        Self::Value,
        Self::Slider(ElevationTool::Hills),
        Self::Slider(ElevationTool::Cliffs),
    ];
    pub const GROUP: i32 = 2;

    pub fn at(first: u32, index: u32) -> Option<Self> {
        Self::ALL.get(index.checked_sub(first)? as usize).copied()
    }

    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.id() == id)
    }

    pub fn id(self) -> u32 {
        match self {
            Self::Radio(tool) => tool.control_id(),
            Self::Terrain => ID_ELEVATION_TITLE,
            Self::Elevation => ID_STRENGTH_TITLE,
            Self::Value => ID_STRENGTH_LABEL,
            Self::Slider(tool) => tool.slider(),
        }
    }

    pub fn text(self, state: ElevationState, tr: impl FnOnce(u32) -> String) -> String {
        match self {
            Self::Radio(tool) => tr(tool.string_id()),
            Self::Terrain => tr(IDS_SE_MAP_TERRAIN),
            Self::Elevation => tr(IDS_SE_MAP_ELEVATION),
            Self::Value => state.label().to_string(),
            Self::Slider(_) => String::new(),
        }
    }

    pub fn visible(self, selected: ElevationTool) -> bool {
        match self {
            Self::Radio(_) => true,
            Self::Slider(tool) => selected == tool,
            _ => selected != ElevationTool::CliffPaths,
        }
    }

    /// Left, top, width and height, including the slider border.
    pub fn bounds(self) -> [f32; 4] {
        match self {
            Self::Radio(tool) => [130.0, 616.0 + 20.0 * tool as u32 as f32, 140.0, 20.0],
            Self::Terrain => [280.0, 616.0, 60.0, 11.0],
            Self::Elevation => [280.0, 627.0, 60.0, 11.0],
            Self::Value => [297.0, 721.0, 20.0, 11.0],
            Self::Slider(_) => [297.0, 638.0, 20.0, 83.0],
        }
    }
}

fn call<H: SeplHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], i: [i32; 4], f: [f32; 4]) -> (i32, [f32; 4]) {
    let (mut i, mut f) = (i, f);
    let r = h.op(op, p, &mut i, &mut f);
    (r, f)
}

#[derive(Default)]
pub struct ElevationTab {
    form: usize,
    #[cfg(not(test))]
    pub(crate) canvas: super::editor_paint::live::Canvas,
}
impl ElevationTab {
    /// Reserve the historical canvas slot before the model-backed toolbar.
    pub(crate) fn mount(form: usize, model: &super::editor_form::SharedEditorModel, index: &mut u32) -> Self {
        model.lock().elevation_start = Some(*index + 1);
        *index += 1 + ElevationRow::ALL.len() as u32;
        Self {
            form,
            #[cfg(not(test))]
            canvas: Default::default(),
        }
    }

    /// `Update`: the highlight follows the mouse while the editor is the current form.
    pub fn update<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let (current, f) = call(h, EE_SCREENS_SEEL_OP_MOUSE, [self.form, 0, 0], [0; 4], [0.0; 4]);
        if current != 0 {
            self.mouse_move(h, [f[0], f[1]]);
        }
    }

    /// `MouseMove(location)`: the brush highlight on the tile under it inside the game view, else hidden.
    pub fn mouse_move<H: SeplHost + ?Sized>(&self, h: &mut H, at: [f32; 2]) {
        call(h, EE_SCREENS_SEEL_OP_HIGHLIGHT, [self.form, 0, 0], [0; 4], [at[0], at[1], 0.0, 0.0]);
    }
}

#[cfg(test)]
mod tests;
