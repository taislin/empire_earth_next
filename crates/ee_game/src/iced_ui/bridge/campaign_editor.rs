//! The campaign editor's (form 24) reader and executor (lane P3-5). The editor is model-backed: what its form's
//! controls held is the screen's model (`nav::Model`, the screen stack's entry for form 24), which the reader copies
//! and the executor writes; its events run on the formless host.

#[cfg(not(test))]
use super::super::campaign_editor::FORM_CAMPAIGN_EDITOR;
use super::super::campaign_editor::{self, Action};
use super::super::nav::Model;
use crate::screens::campaign_editor::{apply, ControlOp, EE_SCREENS_CE_SELECTED};

/// The editor's model as the screen reads it, with the game's strings and the editor's lock state.
#[cfg(not(test))]
struct ModelHost(Model);

#[cfg(not(test))]
fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(not(test))]
impl campaign_editor::CampaignEditorUiHost for ModelHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64).map(|b| text(b.to_vec())).unwrap_or_default()
    }

    fn edit_text(&mut self, control: u32) -> String {
        text(self.0.edit_text(control))
    }

    fn label(&mut self, control: u32) -> String {
        text(self.0.label(control))
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        self.0.list_lines(control).into_iter().map(text).collect()
    }

    fn list_selected(&mut self, control: u32) -> Option<usize> {
        let selected = self.0.list_selection_checked(control).filter(|_| self.0.list_count(control) > 0);
        selected.map(|s| s as usize)
    }

    fn combo_lines(&mut self, control: u32) -> Vec<String> {
        self.0.combo_lines(control).into_iter().map(text).collect()
    }

    fn combo_selected(&mut self, control: u32) -> Option<usize> {
        self.0.combo_selection_checked(control).map(|s| s as usize)
    }

    fn is_unlocked(&mut self) -> bool {
        crate::screens::campaign_model_ffi::call(crate::screens::campaign_editor::EE_SCREENS_GAME_CE_UNLOCKED)
            .is_some_and(|unlocked| unlocked != 0)
    }

    fn description_top(&mut self) -> Option<u32> {
        Some(self.0.edit_top(campaign_editor::CTL_DESCRIPTION_EDIT))
    }
}

/// The editor's state, read from its model (empty while it is not on the screen stack).
#[cfg(not(test))]
pub(crate) fn read_campaign_editor_snapshot() -> campaign_editor::Snapshot {
    let model = crate::iced_ui::with_nav_model(FORM_CAMPAIGN_EDITOR, |m| m.clone()).unwrap_or_default();
    campaign_editor::Snapshot::read(&mut ModelHost(model))
}

/// Both fixture and mouse selection go through the model's change trigger.
fn register_selection(model: &mut Model) {
    model.set_selection_event(campaign_editor::CTL_FILE_LIST, EE_SCREENS_CE_SELECTED);
}

#[cfg(not(test))]
pub(super) fn opened() {
    crate::iced_ui::with_nav_model(FORM_CAMPAIGN_EDITOR, register_selection);
    crate::screens::campaign_editor_ffi::dispatch(crate::screens::campaign_editor::EE_SCREENS_CE_OPEN);
}

/// Apply a widget action while the navigation model is borrowed. Return any event
/// for dispatch after the borrow ends, since it can read and refresh the same model.
fn model_action(model: &mut Model, action: Action) -> Option<u32> {
    match action {
        Action::SetEditText { control, text } => {
            apply(model, control, ControlOp::SetEditText(text.as_bytes()));
        }
        Action::SelectListLine { control, line } => return model.list_select(control, line, true),
        Action::SelectComboLine { control, line } => {
            apply(model, control, ControlOp::ComboSelect(line));
        }
        Action::Event(event) => return Some(event),
        Action::DescriptionTop(top) => model.set_edit_top(campaign_editor::CTL_DESCRIPTION_EDIT, top),
    }
    None
}

#[cfg(not(test))]
pub(crate) fn dispatch_campaign_editor_action(action: Action) {
    if let Some(Some(event)) = crate::iced_ui::with_nav_model(FORM_CAMPAIGN_EDITOR, |m| model_action(m, action)) {
        crate::screens::campaign_editor_ffi::dispatch(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_changed_campaign_row_loads_a_campaign() {
        let mut model = Model::default();
        register_selection(&mut model);
        for control in [campaign_editor::CTL_FILE_LIST, campaign_editor::CTL_AVAILABLE_LIST] {
            model.list_append(control, b"one");
            model.list_append(control, b"two");
        }
        let select = |control, line| Action::SelectListLine { control, line };
        let list = campaign_editor::CTL_FILE_LIST;
        assert_eq!(model_action(&mut model, select(list, 0)), Some(EE_SCREENS_CE_SELECTED));
        assert_eq!(model_action(&mut model, select(list, 0)), None);
        assert_eq!(model_action(&mut model, select(campaign_editor::CTL_AVAILABLE_LIST, 1)), None);
        assert_eq!(model_action(&mut model, select(list, 1)), Some(EE_SCREENS_CE_SELECTED));
        assert_eq!(model.list_selection_checked(list), Some(1));
    }
}
