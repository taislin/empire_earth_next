//! Live toolkit host adapters for setup/builder screens (Random Map, Civ Builder, Civ Choice, Campaign Editor).

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};
#[cfg(not(test))]
use ee_ui::formobj::EeUiFormCall;

#[cfg(not(test))]
use super::super::{campaign_editor, civ_builder, civ_choice, random_map, ui_manager, FORM_CIV_CHOICE};

#[cfg(not(test))]
pub(crate) fn read_random_map_snapshot(host: &mut crate::screens::menus_ffi::Form) -> random_map::Snapshot {
    use crate::screens::lobby_form::{
        LobbyHost, EE_SCREENS_GAME_LE_LOCK, EE_SCREENS_LE_READ_LOCK, EE_SCREENS_LE_READ_UNLOCK, LE_FORM_LOBBY,
    };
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

    fn is_visible(&mut self, form_id: u32, control_id: u32) -> bool {
        let mgr = ui_manager();
        if mgr.is_null() {
            return false;
        }
        let form = direct::form_by_id(mgr, form_id);
        if form.is_null() {
            return false;
        }
        let ctl = direct::form_call(form, EeUiFormCall::ControlById, control_id as isize, 0) as Cpp;
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false)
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

    fn file_list(&mut self, form_id: u32, control_id: u32) -> (Vec<String>, Option<usize>) {
        use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_FILE_SELECTION};
        let mgr = ui_manager();
        let mut files = Vec::new();
        if !mgr.is_null() {
            let form = direct::form_by_id(mgr, form_id);
            if !form.is_null() {
                let ctl = direct::form_call(form, EeUiFormCall::ControlById, control_id as isize, 0) as Cpp;
                if !ctl.is_null() {
                    let mut i = 0isize;
                    while let Some(line) = direct::list_line(ctl, i) {
                        files.push(String::from_utf8_lossy(&line).into_owned());
                        i += 1;
                    }
                }
            }
        }
        let (r, vals) =
            crate::screens::civ_whole_ffi::Host.vs(EE_SCREENS_CBW_FILE_SELECTION, 0, form_id as i64, control_id as i64);
        let selected = if r == 0 { vals.first().copied().map(|v| v as usize) } else { None };
        (files, selected)
    }

    fn is_locked(&mut self) -> bool {
        crate::screens::civ_whole::state().locked
    }
}

#[cfg(not(test))]
pub(crate) fn read_civ_builder_snapshot(active_form: u32) -> civ_builder::Snapshot {
    civ_builder::Snapshot::read(&mut LiveCivHost, active_form)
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
            let mgr = ui_manager();
            if !mgr.is_null() {
                let target_form = direct::form_by_id(mgr, form_id);
                if !target_form.is_null() {
                    let ctl = direct::form_call(target_form, EeUiFormCall::ControlById, control as isize, 0) as Cpp;
                    if !ctl.is_null() {
                        direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
                    }
                }
            }
            if let Some(ev) = event {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::civ_builder_ffi::dispatch(&mut host, ev);
            }
        }
    }
}

#[cfg(not(test))]
struct LiveCivChoiceHost(Cpp);

#[cfg(not(test))]
impl civ_choice::CivChoiceUiHost for LiveCivChoiceHost {
    fn string(&mut self, id: u32) -> String {
        use crate::screens::civ_whole::Cb;
        let (_, bytes) = crate::screens::civ_whole_ffi::Host.string(id as i64);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn civ_list(&mut self) -> (Vec<String>, Option<usize>) {
        let h = &mut crate::screens::civ_whole_ffi::Host;
        let list = crate::screens::civ_whole::upgrade_list(h, FORM_CIV_CHOICE as i64, civ_choice::CTL_CIV_LIST as i64);
        if list == 0 {
            return (Vec::new(), None);
        }
        let lines = crate::screens::civ_list::lines(h, list)
            .into_iter()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .collect();
        let selected = crate::screens::civ_list::current_selection(h, list).map(|s| s as usize);
        (lines, selected)
    }

    fn stats_list(&mut self) -> Vec<String> {
        let h = &mut crate::screens::civ_whole_ffi::Host;
        let list =
            crate::screens::civ_whole::upgrade_list(h, FORM_CIV_CHOICE as i64, civ_choice::CTL_STATS_LIST as i64);
        if list == 0 {
            return Vec::new();
        }
        crate::screens::civ_list::lines(h, list).into_iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false)
    }

    fn label_text(&mut self, control: u32) -> String {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_text(ctl)).into_owned()
    }
}

#[cfg(not(test))]
pub(crate) fn read_civ_choice_snapshot(form: Cpp) -> civ_choice::Snapshot {
    civ_choice::Snapshot::read(&mut LiveCivChoiceHost(form))
}

#[cfg(not(test))]
struct LiveCampaignEditorHost(Cpp);

#[cfg(not(test))]
impl campaign_editor::CampaignEditorUiHost for LiveCampaignEditorHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn edit_text(&mut self, control: u32) -> String {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let bytes = host.text(crate::screens::menus::EE_SCREENS_TEXT_EDIT, control);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut i = 0isize;
        while let Some(line) = direct::list_line(ctl, i) {
            lines.push(String::from_utf8_lossy(&line).into_owned());
            i += 1;
        }
        lines
    }

    fn list_selected(&mut self, control: u32) -> Option<usize> {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let sel = host.call(crate::screens::save_load::EE_SCREENS_OP_FORM_LIST_SELECTED, 0, control, 0);
        (sel != u32::MAX).then_some(sel as usize)
    }

    fn combo_lines(&mut self, control: u32) -> Vec<String> {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let count = host.call(crate::screens::campaign_editor::EE_SCREENS_OP_CE_COMBO_COUNT, control, 0, 0);
        let mut out = Vec::with_capacity(count.min(256) as usize);
        for i in 0..count.min(256) {
            let bytes =
                host.text(crate::screens::settings_form::EE_SCREENS_TEXT_COMBO_DATA, control << 16 | (i & 0xffff));
            out.push(String::from_utf8_lossy(&bytes).into_owned());
        }
        out
    }

    fn combo_selected(&mut self, control: u32) -> Option<usize> {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        let sel = host.call(crate::screens::campaign_editor::EE_SCREENS_OP_CE_COMBO_SELECTION, control, 0, 0);
        (sel != u32::MAX).then_some(sel as usize)
    }

    fn is_unlocked(&mut self) -> bool {
        use crate::screens::campaign_editor::CampaignEditorHost;
        let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
        host.call(crate::screens::campaign_editor::EE_SCREENS_GAME_CE_UNLOCKED, 0, 0, 0) != 0
    }
}

#[cfg(not(test))]
pub(crate) fn read_campaign_editor_snapshot(form: Cpp) -> campaign_editor::Snapshot {
    campaign_editor::Snapshot::read(&mut LiveCampaignEditorHost(form))
}

#[cfg(not(test))]
pub(crate) fn dispatch_campaign_editor_action(form: Cpp, action: campaign_editor::Action) {
    match action {
        campaign_editor::Action::SetEditText { control, text } => {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.set_edit_text(control, text.as_bytes());
        }
        campaign_editor::Action::SelectListLine { control, line } => {
            use crate::screens::campaign_editor::CampaignEditorHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.call(crate::screens::campaign_editor::EE_SCREENS_OP_CE_LIST_SELECT, control, line, 1);
        }
        campaign_editor::Action::SelectComboLine { control, line } => {
            use crate::screens::settings_form::SettingsHost;
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            host.combo_select(control, line);
        }
        campaign_editor::Action::Event(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::campaign_editor_ffi::dispatch(&mut host, event);
        }
    }
}
