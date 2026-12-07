//! The scenario editor's events' host over the C++ calls (`scenario_editor.rs`; `ee_screenscpp_se`,
//! `Scenario Editor/EESEEvents.cpp`).

use crate::screens::menus_ffi::Form;
use crate::screens::scenario_editor::SeHost;

struct Editor<'a>(&'a mut Form);

impl SeHost for Editor<'_> {
    // (the toolkit's ops and the texts answered in Rust: editor_direct.rs)
    fn call(&mut self, op: u32, a: u32, b: u32) -> u32 {
        if let Some(r) = crate::screens::editor_direct::se(self.0 .0, self.0 .1, op, a, b) {
            return r;
        }
        use crate::screens::editor_tabsx as tabsx;
        let (form, entity) = (self.0 .0 as usize, self.0 .1 as usize);
        if let Some(r) = tabsx::se(&mut crate::screens::editor_sefmx::cpp, &mut tabsx::sex, form, entity, op, a, b) {
            return r;
        }
        // (once EESEEvents.cpp's ee_screenscpp_se)
        use crate::screens::scenario_editor::{EE_SCREENS_SE_OP_IN_EDITOR, EE_SCREENS_SE_OP_OPEN_CIV_BUILDER};
        match op {
            EE_SCREENS_SE_OP_IN_EDITOR => crate::screens::ui_objects::in_scenario_editor() as u32,
            EE_SCREENS_SE_OP_OPEN_CIV_BUILDER => crate::screens::editor_sefmx::cpp(
                crate::screens::editor_sefmx::EE_SCREENS_SEFMX_OPEN_CIV_BUILDER,
                [0, form, 0],
                &mut [0; 4],
                &mut [0.0; 4],
            ) as u32,
            _ => 0,
        }
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        crate::screens::editor_direct::se_text(self.0 .1, which, arg)
    }
    fn set_edit_text(&mut self, text: &[u8]) {
        crate::screens::editor_direct::se_set_text(self.0 .1, text)
    }
}

/// One of the editor's events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    crate::screens::scenario_editor::dispatch(&mut Editor(host), event)
}
