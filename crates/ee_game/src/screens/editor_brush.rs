//! Scenario editor brush presets, panel layout and world highlight.

/// Panel geometry and string resources shared by iced and scripted editor queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrushRow {
    Header,
    Preset(u32),
}

impl BrushRow {
    pub const PRESETS: u32 = 5;
    pub const FIRST_ID: u32 = 2;
    pub const GROUPS: [i32; 2] = [2, 3];
    pub const FOREGROUND: [u8; 3] = [255, 248, 32];
    pub const OPACITY: f32 = 0.4;
    pub const FONT_HEIGHT: f32 = 11.0;

    pub fn at(first: u32, index: u32) -> Option<Self> {
        match index.checked_sub(first)? {
            0 => Some(Self::Header),
            n if n <= Self::PRESETS => Some(Self::Preset(n - 1)),
            _ => None,
        }
    }

    pub fn from_id(id: u32) -> Option<Self> {
        if id == ID_TITLE {
            return Some(Self::Header);
        }
        let size = id.checked_sub(Self::FIRST_ID)?;
        (size < Self::PRESETS).then_some(Self::Preset(size))
    }

    pub fn id(self) -> u32 {
        match self {
            Self::Header => ID_TITLE,
            Self::Preset(size) => Self::FIRST_ID + size,
        }
    }

    pub fn string(self) -> u32 {
        match self {
            Self::Header => IDS_BRUSH_SIZE,
            Self::Preset(size) => IDS_SE_TINY + size,
        }
    }

    /// Left, top, width and height in the editor's design coordinates.
    pub fn bounds(self) -> [f32; 4] {
        let top = 616.0;
        match self {
            Self::Header => [5.0, top, 100.0, Self::FONT_HEIGHT],
            Self::Preset(size) => [5.0, top + Self::FONT_HEIGHT + (size as f32) * 20.0, 100.0, 20.0],
        }
    }
}

const IDS_BRUSH_SIZE: u32 = 20500;
const IDS_SE_TINY: u32 = 20501;
const ID_TITLE: u32 = 7;

/// `SetHighlight(x, y, centred)`: the brush square around the map position, each side truncated toward zero; one tile
/// larger to the top left of the half-tile-shifted position when centred.
pub fn highlight(x: f32, y: f32, size: u32, centred: bool) -> [f32; 4] {
    let s = size as f32;
    let t = |v: f32| v as i32 as f32;
    if !centred {
        [t(x - s), t(y - s), t(x + s), t(y + s)]
    } else {
        let (x, y) = (x + 0.5, y + 0.5);
        [t(x - s - 1.0), t(y - s - 1.0), t(x + s), t(y + s)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The square: truncated toward zero (negative values up), centred one tile larger to the top left of the
    /// shifted position.
    #[test]
    fn highlight_squares() {
        assert_eq!(highlight(10.3, 20.7, 2, false), [8.0, 18.0, 12.0, 22.0]);
        assert_eq!(highlight(10.3, 20.7, 2, true), [7.0, 18.0, 12.0, 23.0]);
        assert_eq!(highlight(-3.6, 5.5, 1, true), [-5.0, 4.0, -2.0, 7.0]);
        assert_eq!(highlight(0.2, 0.2, 0, false), [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn model_rows_resolve_by_form_index_and_control_id() {
        assert_eq!(BrushRow::at(4, 3), None);
        assert_eq!(BrushRow::at(4, 10), None);
        assert_eq!(BrushRow::from_id(1), None);
        assert_eq!(BrushRow::from_id(8), None);
        for (offset, id) in [7, 2, 3, 4, 5, 6].into_iter().enumerate() {
            let row = BrushRow::at(4, 4 + offset as u32).unwrap();
            assert_eq!(row.id(), id);
            assert_eq!(BrushRow::from_id(id), Some(row));
            assert_eq!(row.string(), 20500 + offset as u32);
        }
    }

    #[test]
    fn model_rows_match_the_scripted_editor_form() {
        use crate::sim_driver::sed_digest::brush_control;
        let golden =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/sim_editor/expected.txt"))
                .unwrap();
        let mut rows = golden.lines().skip_while(|line| !line.starts_with("  c4 UITextLabel id=0x7 "));
        for (offset, text) in ["Brush Size", "Tiny", "Small", "Medium", "Large", "Huge"].iter().enumerate() {
            let index = 4 + offset as u32;
            let row = BrushRow::at(4, index).unwrap();
            let actual = brush_control(index, row, "2d,3d", 0, text);
            assert_eq!(actual, rows.next().unwrap());
        }
    }
    /// Round 8 of the EE-SIM editor script selects a medium brush, moves its highlight,
    /// then leaves and reenters terrain. The form snapshot must see changes from the controls.
    #[test]
    fn editor_brush_model_matches_sim_terrain_highlights() {
        use crate::screens::editor_form::EditorForm;
        use crate::sim_driver::sed_digest::brush_text;
        let golden =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/sim_editor/expected.txt"))
                .unwrap();
        let mut rows = golden
            .lines()
            .skip_while(|line| !line.contains(" brushhl "))
            .filter_map(|line| line.split_once(" brush size="));
        let form = EditorForm::new(0, Default::default());
        let mut check = || {
            let (_, expected) = rows.next().unwrap();
            assert_eq!(brush_text(form.snapshot().brush), format!("brush size={expected}"));
        };
        form.model.lock().brush.size = 2;
        form.model.lock().brush.shown = true;
        for (x, y, centered) in [(10.3, 20.7, false), (10.3, 20.7, true), (-3.6, 5.5, true)] {
            form.model.lock().brush.highlight(x, y, centered);
            check();
        }
        form.model.lock().brush.shown = false;
        check();
        form.model.lock().brush.shown = true;
        check();

        // A trigger-area edit replaces only the rectangle, preserving the active brush.
        form.model.lock().brush.rect = [4.0, 8.0, 10.0, 12.0];
        let brush = form.snapshot().brush;
        assert_eq!(brush.rect, [4.0, 8.0, 10.0, 12.0]);
        assert!(brush.centered && brush.shown);
        assert_eq!(brush.size, 2);
        assert_eq!(EditorForm::new(0, Default::default()).snapshot().brush, Default::default());
    }
}
