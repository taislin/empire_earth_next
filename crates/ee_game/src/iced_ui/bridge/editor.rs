//! Live toolkit host adapters for the scenario editor shell, sub-screens, and triggers editor.

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::{editor_subscreens, editor_triggers, hud, scenario_editor};
#[cfg(not(test))]
use super::hud::LiveHudHost;

#[cfg(not(test))]
fn control_by_id(form: Cpp, id: u32) -> Cpp {
    direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlById, id as isize, 0) as Cpp
}

#[cfg(not(test))]
fn read_control_text(form: Cpp, id: u32) -> String {
    let ctl = control_by_id(form, id);
    if ctl.is_null() {
        return String::new();
    }
    let lbl = crate::screens::hud_direct::label_text(ctl);
    if !lbl.is_empty() {
        return String::from_utf8_lossy(&lbl).into_owned();
    }
    if let Some(idx) = direct::with_fields(ctl, |f| f.mIndex) {
        use crate::screens::menus::MenuHost;
        let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
        let ed = host.edit_text(idx);
        if !ed.is_empty() {
            return String::from_utf8_lossy(&ed).into_owned();
        }
    }
    String::new()
}

#[cfg(not(test))]
fn read_list_lines(form: Cpp, id: u32) -> Vec<String> {
    let ctl = control_by_id(form, id);
    if ctl.is_null() {
        return Vec::new();
    }
    if id == scenario_editor::CTL_TERRAIN_TYPE_LIST {
        return crate::screens::editor_terrain::terrain_type_names();
    }
    let combo_l = direct::combo_list(ctl);
    let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
    let mut lines = Vec::new();
    let mut i = 0isize;
    while let Some(line) = direct::list_line(list_ctl, i) {
        lines.push(String::from_utf8_lossy(&line).into_owned());
        i += 1;
    }
    lines
}

#[cfg(not(test))]
fn read_list_selection(form: Cpp, id: u32) -> Option<usize> {
    let ctl = control_by_id(form, id);
    if ctl.is_null() {
        return None;
    }
    let combo_l = direct::combo_list(ctl);
    let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
    let sel = direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::SelectionIndex, 0, 0)?;
    (sel >= 0).then_some(sel as usize)
}

#[cfg(not(test))]
fn read_is_checked(form: Cpp, id: u32) -> bool {
    let ctl = control_by_id(form, id);
    if ctl.is_null() {
        return false;
    }
    if direct::button_call(ctl, ee_ui::buttonobj::EeUiButtonCall::CheckIsChecked, 0, 0).unwrap_or(0) != 0 {
        return true;
    }
    direct::button_call(ctl, ee_ui::buttonobj::EeUiButtonCall::RadioIsChecked, 0, 0).unwrap_or(0) != 0
}

#[cfg(not(test))]
fn read_is_visible(form: Cpp, id: u32) -> bool {
    let ctl = control_by_id(form, id);
    if ctl.is_null() {
        return false;
    }
    direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false)
}

#[cfg(not(test))]
fn read_slider_value(form: Cpp, id: u32) -> Option<i32> {
    let ctl = control_by_id(form, id);
    if ctl.is_null() {
        return None;
    }
    direct::slider_call(ctl, ee_ui::sliderobj::EeUiSliderCall::CurrentRangeValue, 0, 0).map(|v| v as i32)
}

#[cfg(not(test))]
fn read_area_state() -> ([f32; 4], [f32; 2], u32) {
    let area_sub = crate::sim_driver::sed_host::trigger_sub(4);
    if area_sub == 0 {
        return ([0.0; 4], [0.0; 2], 0);
    }
    let mut rect = [0.0f32; 4];
    let mut point = [0.0f32; 2];
    let flags = crate::sim_driver::sed_host::ee_screens_sear_state(area_sub, &mut rect, &mut point);
    (rect, point, flags)
}

#[cfg(not(test))]
pub(crate) struct LiveScenarioEditorHost(pub(crate) Cpp);

#[cfg(not(test))]
impl scenario_editor::ScenarioEditorHost for LiveScenarioEditorHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        read_control_text(self.0, control)
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        read_list_lines(self.0, control)
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        read_list_selection(self.0, control)
    }

    fn is_checked(&mut self, control: u32) -> bool {
        read_is_checked(self.0, control)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        read_is_visible(self.0, control)
    }

    fn active_tab_index(&mut self) -> usize {
        crate::sim_driver::sed_host::slot(crate::screens::editor_form::EE_SCREENS_SEFM_CURRENT_TAB)
    }

    fn ui_hidden(&mut self) -> bool {
        let ctl = scenario_editor::CTL_HIDE_UI_CHECKBOX;
        self.is_visible(ctl) && !self.is_checked(ctl)
    }

    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        crate::screens::editor_terrain::terrain_type_entries()
    }

    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        crate::screens::editor_terrain::terrain_color_ramps()
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        <LiveHudHost as hud::HudHost>::minimap(&mut LiveHudHost(self.0), rect_w, rect_h)
    }
}

#[cfg(not(test))]
pub(crate) fn read_scenario_editor_snapshot(form: Cpp) -> scenario_editor::Snapshot {
    scenario_editor::Snapshot::read(&mut LiveScenarioEditorHost(form))
}

#[cfg(not(test))]
pub(crate) fn dispatch_scenario_editor_action(form: Cpp, action: scenario_editor::Action) {
    match action {
        scenario_editor::Action::ScenarioEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        scenario_editor::Action::TriggerControl(control) => {
            if (scenario_editor::CTL_TAB_BASE..scenario_editor::CTL_TAB_BASE + 7).contains(&control) {
                let tab_idx = control - scenario_editor::CTL_TAB_BASE;
                let btn = crate::sim_driver::sed_host::slot(
                    crate::screens::editor_form::EE_SCREENS_SEFM_TAB_BUTTON + tab_idx,
                );
                crate::sim_driver::sed_host::shell_op(
                    btn,
                    crate::screens::shells_editor::EE_SCREENS_SKOP_CHECK_DIRECT,
                    0,
                    0,
                );
            } else {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    let mut f = [0.0f32; 4];
                    direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
                }
            }
        }
        scenario_editor::Action::SelectListLine { control, line } => {
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                let combo_l = direct::combo_list(ctl);
                let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
                direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
            }
        }
        scenario_editor::Action::SelectPlayer(idx) => {
            let ctl = control_by_id(form, scenario_editor::CTL_PLAYER_COMBO);
            if !ctl.is_null() {
                let combo_l = direct::combo_list(ctl);
                let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
                direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, idx as isize, 0);
            }
        }
    }
}

#[cfg(not(test))]
impl editor_subscreens::EditorSubscreensHost for LiveScenarioEditorHost {
    fn string(&mut self, id: u32) -> String {
        <Self as scenario_editor::ScenarioEditorHost>::string(self, id)
    }

    fn label_text(&mut self, control: u32) -> String {
        <Self as scenario_editor::ScenarioEditorHost>::label_text(self, control)
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        <Self as scenario_editor::ScenarioEditorHost>::list_lines(self, control)
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        <Self as scenario_editor::ScenarioEditorHost>::list_selection(self, control)
    }

    fn is_checked(&mut self, control: u32) -> bool {
        <Self as scenario_editor::ScenarioEditorHost>::is_checked(self, control)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        <Self as scenario_editor::ScenarioEditorHost>::is_visible(self, control)
    }

    fn active_tab_index(&mut self) -> usize {
        <Self as scenario_editor::ScenarioEditorHost>::active_tab_index(self)
    }

    fn diplomacy_stance(&mut self, a: usize, b: usize) -> Option<editor_subscreens::DiplomaticStance> {
        if a == b {
            return Some(editor_subscreens::DiplomaticStance::Ally);
        }
        if a >= 16 || b >= 16 {
            return None;
        }
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        let idx = crate::screens::editor_players::pair_index((lo + 1) as u32) + (hi - lo - 1) as u32;
        let ctl = control_by_id(self.0, editor_subscreens::CTL_PLAYERS_DIPLOMACY_BASE + idx);
        if ctl.is_null() {
            return None;
        }
        let state = crate::sim_driver::sed_host::shell_op(
            ctl as usize,
            crate::screens::shells_seditor::EE_SCREENS_SKOP_DIPLOMACY_STATE,
            0,
            0,
        );
        Some(match state {
            0 => editor_subscreens::DiplomaticStance::Ally,
            1 => editor_subscreens::DiplomaticStance::Enemy,
            _ => editor_subscreens::DiplomaticStance::Neutral,
        })
    }

    fn player_color_rgb(&mut self, player_idx: usize) -> [u8; 3] {
        let base =
            editor_subscreens::CTL_PLAYERS_ROW_BASE + (player_idx as u32) * editor_subscreens::CTL_PLAYERS_ROW_STRIDE;
        let ctl = control_by_id(self.0, base + 10);
        let color_idx = if ctl.is_null() {
            player_idx
        } else {
            crate::sim_driver::sed_host::shell_op(ctl as usize, crate::screens::shells::EE_SCREENS_SKOP_COLOR, 0, 0)
                .max(0) as usize
        };
        let mut rgb = [0.0f32; 3];
        ee_data::tables::ee_data_player_color(color_idx, 0, &mut rgb);
        [
            (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        read_area_state()
    }
}

#[cfg(not(test))]
pub(crate) fn read_editor_subscreens_snapshot(form: Cpp) -> editor_subscreens::Snapshot {
    editor_subscreens::Snapshot::read(&mut LiveScenarioEditorHost(form))
}

#[cfg(not(test))]
pub(crate) fn dispatch_editor_subscreens_action(form: Cpp, action: editor_subscreens::Action) {
    match action {
        editor_subscreens::Action::ScenarioEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        editor_subscreens::Action::TriggerControl(control) => {
            if (editor_subscreens::CTL_TAB_BASE..editor_subscreens::CTL_TAB_BASE + 7).contains(&control) {
                let tab_idx = control - editor_subscreens::CTL_TAB_BASE;
                let btn = crate::sim_driver::sed_host::slot(
                    crate::screens::editor_form::EE_SCREENS_SEFM_TAB_BUTTON + tab_idx,
                );
                crate::sim_driver::sed_host::shell_op(
                    btn,
                    crate::screens::shells_editor::EE_SCREENS_SKOP_CHECK_DIRECT,
                    0,
                    0,
                );
            } else {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    let mut f = [0.0f32; 4];
                    direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
                }
            }
        }
        editor_subscreens::Action::SelectPlayer(idx) => {
            let ctl = control_by_id(form, editor_subscreens::CTL_PLAYER_COMBO);
            if !ctl.is_null() {
                let combo_l = direct::combo_list(ctl);
                let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
                direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, idx as isize, 0);
            }
        }
    }
}

#[cfg(not(test))]
pub(crate) fn is_editor_triggers_tab_active(form: Cpp) -> bool {
    scenario_editor::ScenarioEditorHost::active_tab_index(&mut LiveScenarioEditorHost(form)) == 4
}

#[cfg(not(test))]
struct LiveEditorTriggersHost(Cpp);

#[cfg(not(test))]
impl editor_triggers::EditorTriggersHost for LiveEditorTriggersHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        read_control_text(self.0, control)
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        read_list_lines(self.0, control)
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        read_list_selection(self.0, control)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        read_is_visible(self.0, control)
    }

    fn is_checked(&mut self, control: u32) -> bool {
        read_is_checked(self.0, control)
    }

    fn slider_value(&mut self, control: u32) -> Option<i32> {
        read_slider_value(self.0, control)
    }

    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        read_area_state()
    }

    fn active_sub_index(&mut self) -> Option<usize> {
        let tab = crate::sim_driver::sed_host::trigger_tab();
        if tab == 0 {
            return None;
        }
        let idx = crate::sim_driver::sed_host::ee_screens_sets_control(
            tab,
            crate::screens::editor_tscreen_ffi::EE_SCREENS_SETS_CURRENT_SCREEN,
            0,
        );
        (idx < 5).then_some(idx)
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        <LiveHudHost as hud::HudHost>::minimap(&mut LiveHudHost(self.0), rect_w, rect_h)
    }
}

#[cfg(not(test))]
pub(crate) fn read_editor_triggers_snapshot(form: Cpp) -> editor_triggers::Snapshot {
    editor_triggers::Snapshot::read(&mut LiveEditorTriggersHost(form))
}

#[cfg(not(test))]
pub(crate) fn dispatch_editor_triggers_action(form: Cpp, action: editor_triggers::Action) {
    match action {
        editor_triggers::Action::ScenarioEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        editor_triggers::Action::ScenarioControlEvent { control, event } => {
            let entity = control_by_id(form, control);
            let mut host = crate::screens::menus_ffi::Form(form, entity);
            crate::screens::scenario_editor_ffi::dispatch(&mut host, event);
        }
        editor_triggers::Action::SelectListLine { control, line, event } => {
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                let combo_l = direct::combo_list(ctl);
                let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
                direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
            }
            if let Some(ev) = event {
                let mut host = crate::screens::menus_ffi::Form(form, ctl);
                crate::screens::scenario_editor_ffi::dispatch(&mut host, ev);
            }
        }
        editor_triggers::Action::TriggerControl(control) => {
            if (scenario_editor::CTL_TAB_BASE..scenario_editor::CTL_TAB_BASE + 7).contains(&control) {
                let tab_idx = control - scenario_editor::CTL_TAB_BASE;
                let btn = crate::sim_driver::sed_host::slot(
                    crate::screens::editor_form::EE_SCREENS_SEFM_TAB_BUTTON + tab_idx,
                );
                crate::sim_driver::sed_host::shell_op(
                    btn,
                    crate::screens::shells_editor::EE_SCREENS_SKOP_CHECK_DIRECT,
                    0,
                    0,
                );
            } else {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    let mut f = [0.0f32; 4];
                    direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
                }
            }
        }
        editor_triggers::Action::SetEditText { control, text, commit_event } => {
            use crate::screens::menus::MenuHost;
            let ctl = control_by_id(form, control);
            if let Some(idx) = direct::with_fields(ctl, |f| f.mIndex) {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.set_edit_text(idx, text.as_bytes());
            }
            if let Some(ev) = commit_event {
                let mut ev_host = crate::screens::menus_ffi::Form(form, ctl);
                crate::screens::scenario_editor_ffi::dispatch(&mut ev_host, ev);
            }
        }
    }
}
