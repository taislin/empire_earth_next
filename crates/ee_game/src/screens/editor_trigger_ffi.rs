//! Trigger detail page lifetime and scenario operations. No toolkit controls are allocated.

use super::editor_form::SharedEditorModel;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_trigger::Trigger;
use crate::screens::editor_trigger::*;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
        crate::screens::editor_trigx_ffi::setr(op, p, i).unwrap_or(0)
    }
}

use super::editor_trigx_ffi::display_names;

pub(super) struct TriggerPage(Trigger);
impl TriggerPage {
    pub(super) fn new(index: &mut u32, model: SharedEditorModel) -> Self {
        Self(Trigger::new(index, model))
    }
    pub(super) fn call(&self, what: u32, selection: u32, a: u32) {
        let t = &self.0;
        let h = &mut Host;
        match what {
            EE_SCREENS_SETR_LIST_OP => t.list_op(h, a as i32, selection),
            EE_SCREENS_SETR_ACTIVATE => {
                use ee_sim::scenario::lists::NameList;
                t.activate(h, display_names(NameList::Conditions), display_names(NameList::Effects));
            }
            EE_SCREENS_SETR_STORE => t.store(h, selection),
            EE_SCREENS_SETR_LOAD => t.load(h, selection),
            EE_SCREENS_SETR_HIDE => t.show_options(false),
            EE_SCREENS_SETR_SHOW => t.show_options(true),
            EE_SCREENS_SETR_CHANGE_OPERATOR => t.change_operator(h, selection, a),
            EE_SCREENS_SETR_REMOVE_ENTRY => t.remove_entry(h, selection, a),
            EE_SCREENS_SETR_STEP => t.step(h, selection, a),
            _ => {}
        }
    }
}
