//! The campaign editor's (form 24) live reader and executor (lane P3-5).

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::campaign_editor;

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
