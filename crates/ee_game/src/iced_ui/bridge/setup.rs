//! Model adapters and the executor for the setup screens (Random Map, Civ Builder, Civ Choice; lane P3-2).

#[cfg(not(test))]
use super::super::actions::SetupAction;
#[cfg(not(test))]
use super::super::random_map;
use super::super::{civ_builder, civ_choice};
use crate::screens::civ_builder_model::CivBuilderForms;

#[cfg(not(test))]
pub(crate) fn read_random_map_snapshot() -> random_map::Snapshot {
    let host = &mut crate::screens::lobby_form_ffi::LobbyFormHost::new(0);
    crate::screens::lobby_form::read_options(host, random_map::Snapshot::read)
}

// Each snapshot borrows the model once. Reading a row must not reenter the mailbox via the builder host.
impl civ_builder::CivUiHost for CivBuilderForms {
    fn string(&mut self, id: u32) -> String {
        String::from_utf8_lossy(&crate::screens::game_calls::string(id)).into_owned()
    }

    fn label_text(&mut self, form: u32, control: u32) -> String {
        String::from_utf8_lossy(&self.text(form.into(), control.into())).into_owned()
    }

    fn edit_text(&mut self, form: u32, control: u32) -> String {
        String::from_utf8_lossy(&self.text(form.into(), control.into())).into_owned()
    }

    fn is_visible(&mut self, form: u32, control: u32) -> bool {
        self.is_shown(form.into(), control.into())
    }

    fn upgrade_list_lines(&mut self, form: u32, control: u32) -> (Vec<Vec<u8>>, Option<u32>, bool) {
        if form != civ_builder::FORM_CIV_BUILDER {
            return (Vec::new(), None, false);
        }
        match self.upgrade_list(control as usize) {
            Some(list) => (list.lines.clone(), list.current(), list.show_points),
            None => (Vec::new(), None, false),
        }
    }

    fn is_power_level(&mut self, level: u32) -> bool {
        ee_sim::tech::civ::ee_tech_civ_is_power_level(level)
    }

    fn file_list(&mut self, form: u32, control: u32) -> (Vec<String>, Option<usize>) {
        match self.file_list(form.into(), control.into()) {
            Some(list) => (
                list.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect(),
                list.current().map(|s| s as usize),
            ),
            None => (Vec::new(), None),
        }
    }

    fn list_scroll_offset(&mut self, form: u32, control: u32) -> usize {
        self.list(form.into(), control.into()).map_or(0, |l| l.scroll)
    }

    fn is_locked(&mut self) -> bool {
        crate::screens::civ_whole::state().locked
    }
}

/// The builder's snapshot from its model (its forms are model-backed: `screens::civ_builder_model`), with the
/// dialog identified by the screen being read.
#[cfg(not(test))]
pub(crate) fn read_civ_builder_snapshot(screen: super::super::ScreenId) -> civ_builder::Snapshot {
    let active = screen.toolkit_form().expect("builder screen id");
    crate::iced_ui::with_civ_builder(|model| civ_builder::Snapshot::read(model, active))
}

#[cfg(not(test))]
fn dispatch_civ_builder_action(action: civ_builder::Action) {
    use crate::screens::civ_builder::{
        EE_SCREENS_CB_POTENTIAL_SELECTED, EE_SCREENS_CB_PURCHASE, EE_SCREENS_CB_PURCHASED_SELECTED,
        EE_SCREENS_CB_RETURNED,
    };
    match action {
        civ_builder::Action::Event(event) => {
            crate::screens::civ_builder_ffi::dispatch(event);
        }
        civ_builder::Action::BuyUpgrade { line } => {
            crate::iced_ui::with_civ_builder(|m| m.available.select(line, false));
            crate::screens::civ_builder_ffi::dispatch(EE_SCREENS_CB_POTENTIAL_SELECTED);
            crate::screens::civ_builder_ffi::dispatch(EE_SCREENS_CB_PURCHASE);
        }
        civ_builder::Action::ReturnUpgrade { line } => {
            crate::iced_ui::with_civ_builder(|m| m.bought.select(line, false));
            crate::screens::civ_builder_ffi::dispatch(EE_SCREENS_CB_PURCHASED_SELECTED);
            crate::screens::civ_builder_ffi::dispatch(EE_SCREENS_CB_RETURNED);
        }
        civ_builder::Action::SetEditText { form: form_id, control, text } => {
            crate::iced_ui::with_civ_builder(|m| {
                m.set_edit_text(form_id.into(), control.into(), text.as_bytes());
            });
        }
        civ_builder::Action::SelectFile { form: form_id, control, line, event } => {
            crate::iced_ui::with_civ_builder(|m| {
                if let Some(list) = m.file_list(i64::from(form_id), i64::from(control)) {
                    list.select(line, false);
                }
            });
            if let Some(ev) = event {
                crate::screens::civ_builder_ffi::dispatch(ev);
            }
        }
        civ_builder::Action::Scroll { form: form_id, control, offset } => {
            crate::iced_ui::with_civ_builder(|m| {
                if let Some(list) = m.list(form_id.into(), control.into()) {
                    list.scroll = offset;
                }
            });
        }
    }
}

impl civ_choice::CivChoiceUiHost for crate::screens::civ_choice::CivChoiceForm {
    fn string(&mut self, id: u32) -> String {
        String::from_utf8_lossy(&crate::screens::game_calls::string(id)).into_owned()
    }

    fn civ_list(&mut self) -> (Vec<Vec<u8>>, Option<usize>) {
        let civs = &self.civs;
        (civs.lines.clone(), civs.current().map(|s| s as usize))
    }

    fn stats_list(&mut self) -> Vec<Vec<u8>> {
        self.stats.lines.clone()
    }

    fn is_power_level(&mut self, level: u32) -> bool {
        ee_sim::tech::civ::ee_tech_civ_is_power_level(level)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        // the Cancel button stays hidden (its table row's); the label as its model says
        control == civ_choice::CTL_LOADING_LABEL && self.label_shown
    }

    fn label_text(&mut self, control: u32) -> String {
        if control == civ_choice::CTL_LOADING_LABEL {
            String::from_utf8_lossy(&self.label).into_owned()
        } else {
            String::new()
        }
    }
}

/// The civilization choice's snapshot, from its model (it has no toolkit form).
#[cfg(not(test))]
pub(crate) fn read_civ_choice_snapshot() -> civ_choice::Snapshot {
    crate::iced_ui::with_civ_choice(|m| civ_choice::Snapshot::read(&mut m.form))
}

/// One setup action (the UI's lock held).
#[cfg(not(test))]
pub(super) fn run_setup_action(action: SetupAction) {
    match action {
        // the lobby's form is model-backed (screens::lobby_model): its controls are the model's, the event's control
        // its index
        SetupAction::LobbyEvent { control, event } => {
            crate::screens::lobby_form_ffi::dispatch_on(event, control);
        }
        SetupAction::LobbyCombo { control, selection, event } => {
            crate::screens::lobby_form_ffi::set_line(control, selection);
            crate::screens::lobby_form_ffi::dispatch_on(event, control);
        }
        SetupAction::LobbyCheckbox { control, checked, event } => {
            crate::screens::lobby_form_ffi::set_checked(control, checked);
            crate::screens::lobby_form_ffi::dispatch_on(event, control);
        }
        SetupAction::LobbyAct { control, act } => crate::screens::lobby_form_ffi::act(control, act),
        SetupAction::CivBuilder(act) => dispatch_civ_builder_action(act),
        SetupAction::CivChoice(act) => match act {
            civ_choice::Action::SelectCiv(line) => crate::screens::civ_choice_ffi::click_line(line),
            civ_choice::Action::Event(event) => crate::screens::civ_choice_ffi::event(event),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civ_builder_snapshot_borrows_the_live_lists_and_dialog() {
        use civ_builder::{
            DialogSnapshot, UpgradeRow, CTL_NAME_TITLE, CTL_SAVE_NAME_EDIT, FORM_CIV_BUILDER, FORM_CIV_SAVE,
        };
        let mut model = CivBuilderForms::default();
        model.labels.insert((FORM_CIV_BUILDER.into(), CTL_NAME_TITLE.into()), b"Civ".to_vec());
        model.available.lines = vec![b"Economy/0/Category".to_vec(), b"Economy/Hit Points/15/65538/25/25/15%".to_vec()];
        model.available.select(1, false);
        model.available.scroll = 1;
        model.available.show_points = true;
        model.save_files.lines = vec![b"First".to_vec(), b"Second".to_vec()];
        model.save_files.select(1, false);
        model.save_files.scroll = 1;
        model.set_edit_text(FORM_CIV_SAVE.into(), CTL_SAVE_NAME_EDIT.into(), b"New");
        let before = model.clone();
        let snapshot = civ_builder::Snapshot::read(&mut model, FORM_CIV_SAVE);
        assert_eq!(snapshot.main.civ_name, "Civ");
        assert!(snapshot.main.available_show_points);
        assert!(matches!(snapshot.main.available[1], UpgradeRow::Upgrade { selected: true, .. }));
        assert_eq!((snapshot.scroll.available, snapshot.scroll.save_files), (1, 1));
        assert!(
            matches!(snapshot.dialog, DialogSnapshot::Save {name, files, selected: Some(1), ..} if name == "New" && files == ["First","Second"])
        );
        assert_eq!(model, before);
    }

    #[test]
    fn civ_choice_snapshot_reads_loading_and_selection_without_mutating_the_model() {
        let mut model = crate::screens::civ_choice::CivChoiceForm {
            label: b"Loading".to_vec(),
            label_shown: true,
            ..Default::default()
        };
        model.civs.lines = vec![b"Era/0/Category".to_vec(), b"Era/Civ/0/15/30/30/100%".to_vec()];
        model.civs.select(1, false);
        let before = model.clone();
        let snapshot = civ_choice::Snapshot::read(&mut model);
        assert_eq!(snapshot.loading_text.as_deref(), Some("Loading"));
        assert_eq!(snapshot.selected, Some(1));
        assert_eq!(model, before);
    }
}
