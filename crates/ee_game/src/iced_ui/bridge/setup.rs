//! Live toolkit host adapters and the executor for the setup screens (Random Map, Civ Builder, Civ Choice; lane P3-2).

#[cfg(not(test))]
use ee_ui::direct::Cpp;

#[cfg(not(test))]
use super::super::actions::SetupAction;
#[cfg(not(test))]
use super::super::{civ_builder, civ_choice, random_map};

#[cfg(not(test))]
pub(crate) fn read_random_map_snapshot() -> random_map::Snapshot {
    use crate::screens::lobby_form::{
        LobbyHost, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_LOCK, EE_SCREENS_LE_READ_UNLOCK, LE_FORM_LOBBY,
    };
    let host = &mut crate::screens::lobby_form_ffi::LobbyFormHost::new(0);
    host.call(LE_FORM_LOBBY, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_LOCK, 0, 0, 0);
    let snap = random_map::Snapshot::read(host);
    host.call(LE_FORM_LOBBY, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_UNLOCK, 0, 0, 0);
    snap
}

#[cfg(not(test))]
struct LiveCivHost;

#[cfg(not(test))]
impl civ_builder::CivUiHost for LiveCivHost {
    fn string(&mut self, id: u32) -> String {
        use crate::screens::civ_whole::Cb;
        let (_, bytes) = crate::screens::civ_whole_ffi::Host.string(id as i64);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn label_text(&mut self, form: u32, control: u32) -> String {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_LABEL_TEXT};
        let (r, bytes) =
            crate::screens::civ_whole_ffi::Host.t(EE_SCREENS_CBW_LABEL_TEXT, 0, form as i64, control as i64, 0);
        if r == 0 {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            String::new()
        }
    }

    fn edit_text(&mut self, form: u32, control: u32) -> String {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_EDIT_TEXT};
        let (r, bytes) =
            crate::screens::civ_whole_ffi::Host.t(EE_SCREENS_CBW_EDIT_TEXT, 0, form as i64, control as i64, 0);
        if r == 0 {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            String::new()
        }
    }

    fn is_visible(&mut self, form: u32, control: u32) -> bool {
        crate::iced_ui::with_civ_builder(|m| m.is_shown(i64::from(form), i64::from(control)))
    }

    fn upgrade_list_lines(&mut self, form: u32, control: u32) -> (Vec<Vec<u8>>, Option<u32>, bool) {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_FLAG_SHOW_POINTS, EE_SCREENS_CBW_L_FLAG};
        let h = &mut crate::screens::civ_whole_ffi::Host;
        let list = crate::screens::civ_whole::upgrade_list(h, form as i64, control as i64);
        if list == 0 {
            return (Vec::new(), None, false);
        }
        let lines = crate::screens::civ_list::lines(h, list);
        let selected = crate::screens::civ_list::current_selection(h, list);
        let show_points = h.v(EE_SCREENS_CBW_L_FLAG, list, EE_SCREENS_CBW_FLAG_SHOW_POINTS, 0, 0) != 0;
        (lines, selected, show_points)
    }

    fn is_power_level(&mut self, level: u32) -> bool {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_IS_POWER_LEVEL};
        crate::screens::civ_whole_ffi::Host.v(EE_SCREENS_CBW_IS_POWER_LEVEL, 0, level as i64, 0, 0) != 0
    }

    fn file_list(&mut self, form: u32, control: u32) -> (Vec<String>, Option<usize>) {
        crate::iced_ui::with_civ_builder(|m| match m.file_list(i64::from(form), i64::from(control)) {
            Some(list) => (
                list.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect(),
                list.current().map(|s| s as usize),
            ),
            None => (Vec::new(), None),
        })
    }

    fn list_scroll_offset(&mut self, form: u32, control: u32) -> usize {
        let (form, control) = (i64::from(form), i64::from(control));
        crate::iced_ui::with_civ_builder(|m| {
            let list = if form == crate::screens::civ_whole::FORM_BUILDER {
                m.upgrade_list(control as usize)
            } else {
                m.file_list(form, control)
            };
            list.map_or(0, |l| l.scroll)
        })
    }

    fn is_locked(&mut self) -> bool {
        crate::screens::civ_whole::state().locked
    }
}

/// The builder's snapshot from its model (its forms are model-backed: `screens::civ_builder_model`), with the
/// dialog of the builder's form on top of all (`active_form`, else the screen stack's top).
#[cfg(not(test))]
pub(crate) fn read_civ_builder_snapshot(active_form: u32) -> civ_builder::Snapshot {
    let active = if active_form != 0 { active_form } else { crate::iced_ui::nav_top_form().unwrap_or(0) };
    civ_builder::Snapshot::read(&mut LiveCivHost, active)
}

#[cfg(not(test))]
pub(crate) fn dispatch_civ_builder_action(form: Cpp, action: civ_builder::Action) {
    use crate::screens::civ_builder::{
        EE_SCREENS_CB_POTENTIAL_SELECTED, EE_SCREENS_CB_PURCHASE, EE_SCREENS_CB_PURCHASED_SELECTED,
        EE_SCREENS_CB_RETURNED,
    };
    use crate::screens::civ_whole::{
        Cb, EE_SCREENS_CBW_L_SELECT, EE_SCREENS_CBW_SET_EDIT_TEXT, FORM_BUILDER, LIST_AVAILABLE, LIST_BOUGHT,
    };
    match action {
        civ_builder::Action::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::civ_builder_ffi::dispatch(&mut host, event);
        }
        civ_builder::Action::BuyUpgrade { line } => {
            let h = &mut crate::screens::civ_whole_ffi::Host;
            let list = crate::screens::civ_whole::upgrade_list(h, FORM_BUILDER, LIST_AVAILABLE);
            if list != 0 {
                h.v(EE_SCREENS_CBW_L_SELECT, list, line as i64, 0, 0);
            }
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_POTENTIAL_SELECTED);
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_PURCHASE);
        }
        civ_builder::Action::ReturnUpgrade { line } => {
            let h = &mut crate::screens::civ_whole_ffi::Host;
            let list = crate::screens::civ_whole::upgrade_list(h, FORM_BUILDER, LIST_BOUGHT);
            if list != 0 {
                h.v(EE_SCREENS_CBW_L_SELECT, list, line as i64, 0, 0);
            }
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_PURCHASED_SELECTED);
            crate::screens::civ_builder_ffi::dispatch(&mut host, EE_SCREENS_CB_RETURNED);
        }
        civ_builder::Action::SetEditText { form: form_id, control, text } => {
            crate::screens::civ_whole_ffi::Host.vt(
                EE_SCREENS_CBW_SET_EDIT_TEXT,
                0,
                form_id as i64,
                control as i64,
                text.as_bytes(),
            );
        }
        civ_builder::Action::SelectFile { form: form_id, control, line, event } => {
            crate::iced_ui::with_civ_builder(|m| {
                if let Some(list) = m.file_list(i64::from(form_id), i64::from(control)) {
                    list.select(line, false);
                }
            });
            if let Some(ev) = event {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::civ_builder_ffi::dispatch(&mut host, ev);
            }
        }
        civ_builder::Action::Scroll { form: form_id, control, offset } => {
            let (form_id, control) = (i64::from(form_id), i64::from(control));
            crate::iced_ui::with_civ_builder(|m| {
                let list = if form_id == crate::screens::civ_whole::FORM_BUILDER {
                    m.upgrade_list(control as usize)
                } else {
                    m.file_list(form_id, control)
                };
                if let Some(list) = list {
                    list.scroll = offset;
                }
            });
        }
    }
}

/// The civilization choice's view of its model (`screens::civ_choice::CivChoiceForm`).
#[cfg(not(test))]
struct ModelCivChoiceHost(crate::screens::civ_choice::CivChoiceForm);

#[cfg(not(test))]
impl civ_choice::CivChoiceUiHost for ModelCivChoiceHost {
    fn string(&mut self, id: u32) -> String {
        use crate::screens::civ_whole::Cb;
        let (_, bytes) = crate::screens::civ_whole_ffi::Host.string(id as i64);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn civ_list(&mut self) -> (Vec<Vec<u8>>, Option<usize>) {
        let civs = &self.0.civs;
        (civs.lines.clone(), civs.current().map(|s| s as usize))
    }

    fn stats_list(&mut self) -> Vec<Vec<u8>> {
        self.0.stats.lines.clone()
    }

    fn is_power_level(&mut self, level: u32) -> bool {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_IS_POWER_LEVEL};
        crate::screens::civ_whole_ffi::Host.v(EE_SCREENS_CBW_IS_POWER_LEVEL, 0, level as i64, 0, 0) != 0
    }

    fn is_visible(&mut self, control: u32) -> bool {
        // the Cancel button stays hidden (its table row's); the label as its model says
        control == civ_choice::CTL_LOADING_LABEL && self.0.label_shown
    }

    fn label_text(&mut self, control: u32) -> String {
        if control == civ_choice::CTL_LOADING_LABEL {
            String::from_utf8_lossy(&self.0.label).into_owned()
        } else {
            String::new()
        }
    }
}

/// The civilization choice's snapshot, from its model (it has no toolkit form).
#[cfg(not(test))]
pub(crate) fn read_civ_choice_snapshot(_form: Cpp) -> civ_choice::Snapshot {
    let model = crate::iced_ui::with_civ_choice(|m| m.form.clone());
    civ_choice::Snapshot::read(&mut ModelCivChoiceHost(model))
}

/// The screens' host without a form (a model-backed screen has none).
#[cfg(not(test))]
fn no_form() -> crate::screens::menus_ffi::Form {
    crate::screens::menus_ffi::Form(std::ptr::null_mut(), std::ptr::null_mut())
}

/// One setup action on `form` (the UI's lock held).
#[cfg(not(test))]
pub(super) fn run_setup_action(form: Cpp, action: SetupAction) {
    match action {
        // the lobby's form is model-backed (screens::lobby_model): its controls are the model's, the event's control
        // its index
        SetupAction::LobbyEvent { control, event } => {
            crate::screens::lobby_form_ffi::dispatch_on(&mut no_form(), event, control);
        }
        SetupAction::LobbyCombo { control, selection, event } => {
            crate::screens::lobby_form_ffi::set_line(control, selection);
            crate::screens::lobby_form_ffi::dispatch_on(&mut no_form(), event, control);
        }
        SetupAction::LobbyCheckbox { control, checked, event } => {
            crate::screens::lobby_form_ffi::set_checked(control, checked);
            crate::screens::lobby_form_ffi::dispatch_on(&mut no_form(), event, control);
        }
        SetupAction::LobbyAct { control, act } => crate::screens::lobby_form_ffi::act(control, act),
        SetupAction::CivBuilder(act) => dispatch_civ_builder_action(form, act),
        SetupAction::CivChoice(act) => match act {
            civ_choice::Action::SelectCiv(line) => crate::screens::civ_choice_ffi::click_line(line),
            civ_choice::Action::Event(event) => crate::screens::civ_choice_ffi::event(event),
        },
    }
}
