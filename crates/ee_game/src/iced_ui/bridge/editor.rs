//! Live toolkit host adapters for the scenario editor shell, sub-screens, and triggers editor.

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::{editor_subscreens, hud};
use super::super::{editor_triggers, scenario_editor};
#[cfg(not(test))]
use super::hud::LiveHudHost;

/// How `Action::TriggerControl(control)` is dispatched to the live scenario editor toolkit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TriggerControlTarget {
    /// Tab radio button (0..7) dispatched via `EE_SCREENS_SKOP_CHECK_DIRECT`.
    Tab(u32),
    /// Regular button or checkbox (including `CTL_HIDE_UI_CHECKBOX`) dispatched via `EeUiOp::ButtonUp`.
    ButtonUp(u32),
}

pub(crate) fn classify_trigger_control(control: u32) -> TriggerControlTarget {
    if (scenario_editor::CTL_TAB_BASE..scenario_editor::CTL_TAB_BASE + 7).contains(&control) {
        TriggerControlTarget::Tab(control - scenario_editor::CTL_TAB_BASE)
    } else {
        TriggerControlTarget::ButtonUp(control)
    }
}

#[cfg(not(test))]
fn control_by_id(form: Cpp, id: u32) -> Cpp {
    // the Instructions tab's hints and history boxes share an id: the hints box is the first of it, the history box
    // (named by its own constant) the second; `GetControlByID` finds the last
    match id {
        editor_subscreens::CTL_INSTR_HINTS => nth_control_with_id(form, id, 0),
        editor_subscreens::CTL_INSTR_HISTORY => nth_control_with_id(form, editor_subscreens::CTL_INSTR_HINTS, 1),
        _ => direct::form_control_by_id(form, id),
    }
}

/// The form's `n`th control (in its order) with the id `id`, or null.
#[cfg(not(test))]
fn nth_control_with_id(form: Cpp, id: u32, n: usize) -> Cpp {
    let count = direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlCount, 0, 0).max(0) as u32;
    (0..count)
        .map(|i| direct::control(form, i))
        .filter(|&c| !c.is_null() && direct::with_fields(c, |f| f.mId) == Some(id))
        .nth(n)
        .unwrap_or(core::ptr::null_mut())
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
    let btn_lbl = direct::button_text_label(ctl);
    if !btn_lbl.is_null() {
        let bl = crate::screens::hud_direct::label_text(btn_lbl);
        if !bl.is_empty() {
            return String::from_utf8_lossy(&bl).into_owned();
        }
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
        return crate::screens::editor_terrain::terrain_type_names(ctl);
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

/// The slider's thumb rectangle (left, top, right, bottom), if `id` is a slider.
#[cfg(not(test))]
fn read_slider_thumb(form: Cpp, id: u32) -> Option<[i32; 4]> {
    let ctl = control_by_id(form, id);
    let mut f = [0.0f32; 4];
    direct::slider_call_f(ctl, ee_ui::sliderobj::EeUiSliderCall::ThumbRectangle, 0, 0, &mut f)?;
    // the rectangle's floats: bottom, left, right, top
    Some([f[1] as i32, f[3] as i32, f[2] as i32, f[0] as i32])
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

    fn slider_value(&mut self, control: u32) -> Option<i32> {
        read_slider_value(self.0, control)
    }

    fn unit_type_mode(&mut self) -> usize {
        crate::screens::shells_unit::ee_screens_shell_unit_type_mode().max(0) as usize
    }

    fn active_tab_index(&mut self) -> usize {
        crate::sim_driver::sed_host::slot(crate::screens::editor_form::EE_SCREENS_SEFM_CURRENT_TAB)
    }

    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        let ctl = control_by_id(self.0, scenario_editor::CTL_TERRAIN_TYPE_LIST);
        crate::screens::editor_terrain::terrain_type_entries(ctl)
    }

    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        let ctl = control_by_id(self.0, scenario_editor::CTL_TERRAIN_COLOR_LIST);
        crate::screens::editor_terrain::terrain_color_ramps(ctl)
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        <LiveHudHost as hud::HudHost>::minimap(&mut LiveHudHost(self.0), rect_w, rect_h)
    }

    fn controls(
        &mut self,
        wanted: &[(u32, editor_triggers::DetailControlKind)],
    ) -> Vec<editor_triggers::DetailControl> {
        wanted.iter().filter_map(|&(id, kind)| read_control(self.0, id, kind, false)).collect()
    }

    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        read_slider_thumb(self.0, control)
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
        scenario_editor::Action::TriggerControl(control) => match classify_trigger_control(control) {
            TriggerControlTarget::Tab(tab_idx) => {
                let btn = crate::sim_driver::sed_host::slot(
                    crate::screens::editor_form::EE_SCREENS_SEFM_TAB_BUTTON + tab_idx,
                );
                crate::sim_driver::sed_host::shell_op(
                    btn,
                    crate::screens::shells_editor::EE_SCREENS_SKOP_CHECK_DIRECT,
                    0,
                    0,
                );
            }
            TriggerControlTarget::ButtonUp(control) => {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    direct::button_virtual_up(ctl);
                }
            }
        },
        scenario_editor::Action::SelectListLine { control, line } => {
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                let combo_l = direct::combo_list(ctl);
                let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
                // the unit and terrain colour lists act on their selection's trigger, as a click on a line fires it
                let fire = isize::from(matches!(
                    control,
                    scenario_editor::CTL_UNIT_LIST | scenario_editor::CTL_TERRAIN_COLOR_LIST
                ));
                direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, fire);
            }
        }
        scenario_editor::Action::CommitComboLine { control, line } => {
            let ctl = control_by_id(form, control);
            direct::combo_call(ctl, ee_ui::comboobj::EeUiComboCall::CommitLine, line as isize, 0);
        }
        scenario_editor::Action::SetEditText { control, text } => {
            use crate::screens::menus::MenuHost;
            let ctl = control_by_id(form, control);
            if let Some(idx) = direct::with_fields(ctl, |f| f.mIndex) {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.set_edit_text(idx, text.as_bytes());
            }
        }
        scenario_editor::Action::SliderDragTo { control, x, y } => {
            let mut f = [x as f32, y as f32, 0.0, 0.0];
            direct::slider_call_f(control_by_id(form, control), ee_ui::sliderobj::EeUiSliderCall::DragTo, 0, 0, &mut f);
        }
        scenario_editor::Action::SliderReleaseAt { control, x, y } => {
            let mut f = [x as f32, y as f32, 0.0, 0.0];
            let call = ee_ui::sliderobj::EeUiSliderCall::ButtonUpAt;
            direct::slider_call_f(control_by_id(form, control), call, 0, 0, &mut f);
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

    fn slider_value(&mut self, control: u32) -> Option<i32> {
        read_slider_value(self.0, control)
    }

    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        read_slider_thumb(self.0, control)
    }

    fn players_page(&mut self) -> usize {
        for (i, &ctl_id) in editor_subscreens::CTL_PLAYERS_TABS.iter().enumerate() {
            if read_is_checked(self.0, ctl_id) {
                return i;
            }
        }
        0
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
        let state = crate::screens::uit_direct::editor_diplomacy_state(ctl);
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
        let color_idx = if ctl.is_null() { player_idx } else { crate::screens::uit_direct::editor_color_index(ctl) };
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
            } else if editor_subscreens::CTL_PLAYERS_TABS.contains(&control) {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    direct::button_call(ctl, ee_ui::buttonobj::EeUiButtonCall::RadioCheck, 0, 0);
                }
            } else {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    let mut f = [0.0f32; 4];
                    if (editor_subscreens::CTL_TECH_SELECT_BASE..editor_subscreens::CTL_TECH_SELECT_BASE + 2)
                        .contains(&control)
                    {
                        direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonDown, 0, 0, &mut f);
                    }
                    // a button's (a check box's, a shell button's) virtual ButtonUp, as a click ends in: the record's
                    // ButtonUp op does not reach a check box's toggle
                    if direct::control_is(ctl, ee_ui::controlobj::EeUiControlKind::Button) {
                        direct::button_virtual_up(ctl);
                    } else {
                        direct::control_virtual(ctl, ee_ui::obj::EeUiOp::ButtonUp, 0, 0, &mut f);
                    }
                }
            }
        }
        editor_subscreens::Action::SelectListLine { control, line } => {
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                let combo_l = direct::combo_list(ctl);
                let list_ctl = if combo_l.is_null() { ctl } else { combo_l };
                direct::list_call(list_ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 0);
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
        editor_subscreens::Action::CommitComboLine { control, line } => {
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                direct::combo_call(ctl, ee_ui::comboobj::EeUiComboCall::CommitLine, line as isize, 0);
            }
        }
        editor_subscreens::Action::SetEditText { control, text } => {
            use crate::screens::menus::MenuHost;
            let ctl = control_by_id(form, control);
            if let Some(idx) = direct::with_fields(ctl, |f| f.mIndex) {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.set_edit_text(idx, text.as_bytes());
            }
        }
        editor_subscreens::Action::SliderDragTo { control, x, y } => {
            let mut f = [x as f32, y as f32, 0.0, 0.0];
            let ctl = control_by_id(form, control);
            direct::slider_call_f(ctl, ee_ui::sliderobj::EeUiSliderCall::DragTo, 0, 0, &mut f);
        }
        editor_subscreens::Action::SliderReleaseAt { control, x, y } => {
            let mut f = [x as f32, y as f32, 0.0, 0.0];
            let ctl = control_by_id(form, control);
            direct::slider_call_f(ctl, ee_ui::sliderobj::EeUiSliderCall::ButtonUpAt, 0, 0, &mut f);
        }
        editor_subscreens::Action::CycleColor { control, back } => {
            // `EEUIBColor`'s release: the next colour (left) or the previous (right), wrapping at 16
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                let color = crate::screens::uit_direct::editor_color_index(ctl) as i64;
                let to = if back { color - 1 } else { color + 1 };
                crate::sim_driver::sed_host::shell_op(
                    ctl as usize,
                    crate::screens::shells::EE_SCREENS_SKOP_SET_COLOR,
                    to,
                    0,
                );
            }
        }
        editor_subscreens::Action::EnterKey(control) => {
            let ctl = control_by_id(form, control);
            direct::edit_call(ctl, ee_ui::editobj::EeUiEditCall::ProcessEnterKey, 0, 0);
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

    fn detail_controls(&mut self, sub: editor_triggers::TriggerSubScreen) -> Vec<editor_triggers::DetailControl> {
        read_detail_controls(self.0, sub)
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

/// Control `id` as a detail control of `kind`, if it is shown: its rectangle, text, lines and check.
#[cfg(not(test))]
fn read_control(
    form: Cpp,
    id: u32,
    kind: editor_triggers::DetailControlKind,
    centered: bool,
) -> Option<editor_triggers::DetailControl> {
    use editor_triggers::{DetailControl, DetailControlKind as K};
    let ctl = control_by_id(form, id);
    if ctl.is_null() || !direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false) {
        return None;
    }
    let rect =
        direct::with_fields(ctl, |f| [f.mRectangle.left, f.mRectangle.top, f.mRectangle.right, f.mRectangle.bottom])?;
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return None;
    }
    let (text, lines, selected, checked) = match kind {
        K::Combo | K::List => {
            let lines = read_list_lines(form, id);
            let sel = read_list_selection(form, id);
            let text = sel
                .and_then(|i| lines.get(i).cloned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| read_control_text(form, id));
            (text, lines, sel, false)
        }
        K::Check | K::Radio => (read_control_text(form, id), Vec::new(), None, read_is_checked(form, id)),
        _ => (read_control_text(form, id), Vec::new(), None, false),
    };
    let thumb = if kind == K::Slider { read_slider_thumb(form, id) } else { None };
    Some(DetailControl { id, kind, rect, text, checked, centered, lines, selected, thumb })
}

#[cfg(not(test))]
fn read_detail_controls(form: Cpp, sub: editor_triggers::TriggerSubScreen) -> Vec<editor_triggers::DetailControl> {
    use editor_triggers::{DetailControlKind as K, TriggerSubScreen as Sub};

    let mut out = Vec::new();
    let mut push = |id: u32, kind: K, centered: bool| out.extend(read_control(form, id, kind, centered));

    match sub {
        Sub::Conditions => {
            for id in 0x906..=0x90a {
                push(id, K::Label, id == 0x908);
            }
            for id in [0x92e, 0x92f, 0x933, 0x934, 0x935, 0x936, 0x937, 0x938, 0x939] {
                push(id, K::Combo, false);
            }
            for id in [0x910, 0x911, 0x915] {
                push(id, K::Edit, false);
            }
            for id in 0x924..=0x926 {
                push(id, K::Check, false);
            }
            for id in 0x91a..=0x91b {
                push(id, K::Radio, false);
            }
            push(0x942, K::Slider, false);
        }
        Sub::Effects => {
            for id in 0x96a..=0x976 {
                push(id, K::Label, false);
            }
            for id in [0x992, 0x993, 0x994, 0x997, 0x998, 0x999, 0x99a, 0x99b, 0x99c, 0x99d, 0x99e, 0x99f, 0x9a0] {
                push(id, K::Combo, false);
            }
            for id in [0x979, 0x97a, 0x97e, 0x97f, 0x983, 0x9ab] {
                push(id, K::Edit, false);
            }
            for id in 0x988..=0x98d {
                push(id, K::Radio, false);
            }
            for id in 0x9b5..=0x9b6 {
                push(id, K::Check, false);
            }
            for id in 0x9a6..=0x9a9 {
                push(id, K::Slider, false);
            }
            for id in 0x9bf..=0x9c0 {
                push(id, K::List, false);
            }
        }
        Sub::Triggers => {
            for id in [0x9c4, 0x9c5, 0x9c6, 0x9c7, 0x9c8, 0x9c9, 0x9ca, 0x9cb, 0x9e4, 0x9e5, 0x9e6, 0x9e7] {
                push(id, K::Label, matches!(id, 0x9c4 | 0x9c5 | 0x9c9 | 0x9ca));
            }
            for id in [0x9cc, 0x9cd, 0x9e0, 0x9e1, 0x9e3, 0x9e8] {
                push(id, K::Check, false);
            }
            for id in [0x9ce, 0x9cf, 0x9d0, 0x9d1, 0x9d4, 0x9d5, 0x9d6, 0x9d7] {
                push(id, K::Combo, false);
            }
            for id in [0x9d2, 0x9d3, 0x9e2] {
                push(id, K::Edit, false);
            }
            for id in 0x9d8..=0x9df {
                push(id, K::Button, true);
            }
        }
        Sub::Objects => {
            for id in 0x834..=0x835 {
                push(id, K::Radio, false);
            }
            push(0x836, K::List, false);
            for id in [0x837, 0x838, 0x84c, 0x84d] {
                push(id, K::Edit, false);
            }
            for id in [0x839, 0x83a, 0x83b, 0x83c, 0x83d, 0x83e, 0x83f, 0x840, 0x845, 0x855, 0x856] {
                push(id, K::Label, false);
            }
            for id in [0x841, 0x842, 0x843, 0x847, 0x849, 0x84b, 0x84f, 0x851, 0x853, 0x854] {
                push(id, K::Combo, false);
            }
            for id in [0x844, 0x846, 0x848, 0x84a, 0x84e, 0x850, 0x852, 0x857] {
                push(id, K::Check, false);
            }
        }
        Sub::Areas => {}
    }

    out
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
        editor_triggers::Action::TriggerControl(control) => match classify_trigger_control(control) {
            TriggerControlTarget::Tab(tab_idx) => {
                let btn = crate::sim_driver::sed_host::slot(
                    crate::screens::editor_form::EE_SCREENS_SEFM_TAB_BUTTON + tab_idx,
                );
                crate::sim_driver::sed_host::shell_op(
                    btn,
                    crate::screens::shells_editor::EE_SCREENS_SKOP_CHECK_DIRECT,
                    0,
                    0,
                );
            }
            TriggerControlTarget::ButtonUp(control) => {
                let ctl = control_by_id(form, control);
                if !ctl.is_null() {
                    direct::button_virtual_up(ctl);
                }
            }
        },
        editor_triggers::Action::ClickListLine { control, line } => {
            let ctl = control_by_id(form, control);
            if !ctl.is_null() {
                // a click on a line: the selection and its trigger
                direct::list_call(ctl, ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, line as isize, 1);
            }
        }
        editor_triggers::Action::SliderDragTo { control, x, y } => {
            let mut f = [x as f32, y as f32, 0.0, 0.0];
            direct::slider_call_f(control_by_id(form, control), ee_ui::sliderobj::EeUiSliderCall::DragTo, 0, 0, &mut f);
        }
        editor_triggers::Action::SliderReleaseAt { control, x, y } => {
            let mut f = [x as f32, y as f32, 0.0, 0.0];
            let call = ee_ui::sliderobj::EeUiSliderCall::ButtonUpAt;
            direct::slider_call_f(control_by_id(form, control), call, 0, 0, &mut f);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::editor_events::{
        SeeHost, SeeKind, EE_SCREENS_SEE_CHANGE_VIEWPORT, EE_SCREENS_SEE_HIDE_UI, EE_SCREENS_SEE_OP_CHECKED,
        EE_SCREENS_SEE_OP_HAS_EDITOR, EE_SCREENS_SEE_OP_POST_VIEWPORT, EE_SCREENS_SEE_OP_SET_GAME_VIEW,
    };
    use crate::screens::editor_form::{EditorForm, EE_SCREENS_SEFM_UI_HIDDEN};
    use crate::screens::editor_players::SeplHost;

    struct DummySeplHost;
    impl SeplHost for DummySeplHost {
        fn op(&mut self, _op: u32, _p: [usize; 3], _i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            0
        }
    }

    struct HideUiHost<'a> {
        checked: bool,
        form: &'a EditorForm,
        posted: Option<([f32; 4], bool)>,
    }

    impl SeeHost for HideUiHost<'_> {
        fn op(&mut self, id: u32, _p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
            match id {
                EE_SCREENS_SEE_OP_CHECKED => i32::from(self.checked),
                EE_SCREENS_SEE_OP_POST_VIEWPORT => {
                    self.posted = Some((*f, i[0] != 0));
                    0
                }
                EE_SCREENS_SEE_OP_HAS_EDITOR => 1,
                EE_SCREENS_SEE_OP_SET_GAME_VIEW => {
                    let mut sepl = DummySeplHost;
                    self.form.set_game_view(&mut sepl, *f, i[0] != 0);
                    0
                }
                _ => 0,
            }
        }
    }

    struct DummyUiHost;
    impl scenario_editor::ScenarioEditorHost for DummyUiHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn active_tab_index(&mut self) -> usize {
            4
        }
    }
    impl editor_triggers::EditorTriggersHost for DummyUiHost {
        fn string(&mut self, id: u32) -> String {
            format!("s{id}")
        }
        fn label_text(&mut self, _control: u32) -> String {
            String::new()
        }
        fn list_lines(&mut self, _control: u32) -> Vec<String> {
            Vec::new()
        }
        fn list_selection(&mut self, _control: u32) -> Option<usize> {
            None
        }
        fn is_visible(&mut self, _control: u32) -> bool {
            false
        }
        fn is_checked(&mut self, _control: u32) -> bool {
            false
        }
    }

    #[test]
    fn hide_ui_dispatches_button_up_and_toggles_sefm_ui_hidden() {
        // Both ScenarioEditor and EditorTriggers route Hide UI through ButtonUp (not CheckToggle).
        let mut ui_host = DummyUiHost;
        let blank = ee_iced::Rgba { width: 1, height: 1, pixels: vec![0, 0, 0, 255] };
        let chrome = scenario_editor::EditorChromeAssets::from_textures(&blank, &blank, &blank);
        let mut se = scenario_editor::ScenarioEditorScreen::new(
            scenario_editor::Assets { chrome: chrome.clone() },
            scenario_editor::Snapshot::read(&mut ui_host),
        );
        let se_actions = se.update(scenario_editor::Message::ToggleHideUi);
        assert_eq!(se_actions, vec![scenario_editor::Action::TriggerControl(scenario_editor::CTL_HIDE_UI_CHECKBOX)]);
        assert_eq!(
            classify_trigger_control(scenario_editor::CTL_HIDE_UI_CHECKBOX),
            TriggerControlTarget::ButtonUp(scenario_editor::CTL_HIDE_UI_CHECKBOX)
        );

        let mut et = editor_triggers::EditorTriggersScreen::new(
            editor_triggers::Assets { chrome },
            editor_triggers::Snapshot::read(&mut ui_host),
        );
        let et_actions = et.update(editor_triggers::Message::ToggleHideUi);
        assert_eq!(et_actions, vec![editor_triggers::Action::TriggerControl(editor_triggers::CTL_HIDE_UI_CHECKBOX)]);
        assert_eq!(
            classify_trigger_control(editor_triggers::CTL_HIDE_UI_CHECKBOX),
            TriggerControlTarget::ButtonUp(editor_triggers::CTL_HIDE_UI_CHECKBOX)
        );

        // Tabs still route via CheckDirect, not ButtonUp.
        assert_eq!(classify_trigger_control(scenario_editor::CTL_TAB_BASE + 4), TriggerControlTarget::Tab(4));

        // Simulate UICheckBox::ButtonUp -> CheckToggle -> SeeKind::HideUi -> ChangeViewport -> EditorForm::set_game_view.
        let form = EditorForm::new(0);
        assert_eq!(form.get(EE_SCREENS_SEFM_UI_HIDDEN), 0);
        let mut host = HideUiHost { checked: true, form: &form, posted: None };
        let mut hide_ev = SeeKind::new(&mut host, EE_SCREENS_SEE_HIDE_UI, 0).expect("HideUi event");
        hide_ev.set_hide_ui_views([0.0, 0.0, 1024.0, 606.0], [0.0, 0.0, 1024.0, 447.0]);

        // Click 1: checked -> unchecked (UI hidden = true).
        host.checked = !host.checked;
        hide_ev.process(&mut host, 0);
        let (rect, is_checked) = host.posted.take().expect("HideUi must post viewport");
        let mut vp_ev = SeeKind::new(&mut host, EE_SCREENS_SEE_CHANGE_VIEWPORT, 0).expect("ChangeViewport event");
        vp_ev.set_viewport(rect, is_checked);
        vp_ev.process(&mut host, 0);
        assert_eq!(form.get(EE_SCREENS_SEFM_UI_HIDDEN), 1);

        // Click 2: unchecked -> checked (UI hidden = false).
        host.checked = !host.checked;
        hide_ev.process(&mut host, 0);
        let (rect, is_checked) = host.posted.take().expect("HideUi must post viewport");
        vp_ev.set_viewport(rect, is_checked);
        vp_ev.process(&mut host, 0);
        assert_eq!(form.get(EE_SCREENS_SEFM_UI_HIDDEN), 0);
    }
}
