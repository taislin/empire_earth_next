//! Scenario editor area lifecycle and host callbacks. Iced owns the controls.

use super::editor_form::SharedEditorModel;

use crate::screens::editor_area::AreaScreen;
use crate::screens::editor_players::SeplHost;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        crate::screens::editor_trigx_ffi::sear(op, i, f)
            .unwrap_or_else(|| crate::screens::editor_hosts::searx(op, p, i, f))
    }
}

pub(super) struct AreaPage(AreaScreen);
impl AreaPage {
    pub(super) fn new(index: &mut u32, model: SharedEditorModel) -> Self {
        // Reserve the label, combo and button indices.
        *index += 3;
        Self(AreaScreen::new(model))
    }
    pub(super) fn call(&self, what: u32, sel: i32, a: i32) {
        self.0.call(&mut Host, what, sel, a);
    }
    pub(super) fn mouse_move(&self, x: f32, y: f32) {
        self.0.mouse_move(&mut Host, x, y);
    }
}
