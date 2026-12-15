//! Live toolkit host adapters for the scenario editor shell, sub-screens, and triggers editor.

#[cfg(not(test))]
use super::super::{editor_subscreens, hud};
use super::super::{editor_triggers, scenario_editor};
#[cfg(not(test))]
use super::hud::live_minimap;

/// Commands shared by the normal, full-view and trigger panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolbarCommand {
    Tab(u32),
    TogglePanels,
    QuickLoad,
    QuickSave,
}

fn toolbar_command(control: u32) -> Option<ToolbarCommand> {
    use scenario_editor::{CTL_HIDE_UI_CHECKBOX, CTL_TAB_BASE, CTL_TOOLBAR_QUICK_LOAD, CTL_TOOLBAR_QUICK_SAVE};
    Some(match control {
        CTL_HIDE_UI_CHECKBOX => ToolbarCommand::TogglePanels,
        CTL_TOOLBAR_QUICK_LOAD => ToolbarCommand::QuickLoad,
        CTL_TOOLBAR_QUICK_SAVE => ToolbarCommand::QuickSave,
        id if (CTL_TAB_BASE..CTL_TAB_BASE + 7).contains(&id) => ToolbarCommand::Tab(id - CTL_TAB_BASE),
        _ => return None,
    })
}

#[cfg(not(test))]
fn dispatch_toolbar(control: u32) -> bool {
    use crate::screens::editor_form_ffi::{editor_snapshot, quick_file, select_tab, show_panels};
    match toolbar_command(control) {
        Some(ToolbarCommand::Tab(index)) => select_tab(index),
        Some(ToolbarCommand::TogglePanels) => show_panels(editor_snapshot().viewport.hide_requested),
        Some(ToolbarCommand::QuickLoad) => quick_file(false),
        Some(ToolbarCommand::QuickSave) => quick_file(true),
        None => return false,
    }
    true
}

/// Registry key for the active editor model, resolved while the world lock is held.
#[cfg(not(test))]
fn editor_key() -> usize {
    crate::screens::ui_objects::editor_form() as usize
}

#[cfg(not(test))]
fn editor_size() -> (f32, f32) {
    crate::screens::editor_form_ffi::editor_bounds().map(|r| (r.width(), r.height())).unwrap_or((1024.0, 768.0))
}

/// Fit once when a hover matures. The popup stays at that position until the hover changes.
#[cfg(not(test))]
fn read_help_popup() -> Option<editor_subscreens::help::HelpPopup> {
    use crate::iced_ui::toolkit_text::{ControlFont, ToolkitFont};
    use crate::screens::editor_form_ffi;
    use ee_base::plat_ui::label_fit::{fit_block, help_popup_location, location_rects};
    use ee_base::plat_ui::rect::{UiPoint, UiRect};

    let now = ee_base::plat_core::time::PlatTimeMilliseconds64();
    let form = editor_key();
    let mut active = None;
    editor_form_ffi::update_model(form, |state| {
        if state.help.ready(now) {
            active = Some(state.help.clone());
        }
    });
    let mut help = active?;
    if !help.visible {
        let font = ControlFont::global(crate::gamecpp::startup::FONT_U531934);
        let font = ToolkitFont::new(font.face, font.px, font.bold)?;
        let (_, text_rect) = location_rects(UiRect::new(0.0, 0.0, 399.0, 399.0), 0, false);
        let lines = font.wrap(&help.text, text_rect.width());
        let width = lines.iter().map(|line| font.measure(line)).max()?;
        let height = font.line_height() * lines.len() as i32;
        let label = fit_block(UiPoint::default(), width as f32, height as f32);
        let [x, y] = help.pointer;
        let at = help_popup_location(UiPoint { x: x as f32, y: y as f32 }, label, editor_form_ffi::editor_bounds()?);
        let (x, y) = (at.x as i32, at.y as i32);
        editor_form_ffi::update_model(form, |state| {
            if state.help == help {
                help.rect = [x, y, x + label.width() as i32, y + label.height() as i32];
                help.lines = lines;
                help.visible = true;
                state.help = help.clone();
            }
        });
    }
    help.visible.then(|| editor_subscreens::help::HelpPopup::new(help.rect, help.text))?
}

/// A model transition starts the timer once per target, even when neighbouring controls share help text.
#[cfg(not(test))]
fn pointer_at(x: i32, y: i32) {
    use crate::screens::editor_form_ffi;
    let mut changed = None;
    editor_form_ffi::update_model(editor_key(), |state| changed = state.move_pointer(x, y));
    if let Some(target) = changed {
        let text = target.and_then(crate::screens::hud_direct::resource_string).unwrap_or_default();
        editor_form_ffi::record_help(text, 600);
    }
}

#[cfg(not(test))]
struct LiveScenarioEditorHost(usize);

#[cfg(not(test))]
impl scenario_editor::ScenarioEditorHost for LiveScenarioEditorHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        if let Some(row) = crate::screens::editor_elevation::ElevationRow::from_id(control) {
            return row.text(crate::screens::editor_form_ffi::editor_snapshot().elevation, |id| self.string(id));
        }
        match control {
            crate::screens::editor_form::HELP_ID => crate::screens::editor_form_ffi::editor_snapshot().help.text,
            crate::screens::editor_form::STATUS_ID => crate::screens::editor_form_ffi::editor_snapshot().status.text,
            _ => String::new(),
        }
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        if control == scenario_editor::CTL_UNIT_LIST {
            return crate::screens::editor_form_ffi::unit_classes(self.0).labels.to_vec();
        }
        if control == scenario_editor::CTL_PLAYER_COMBO {
            return crate::screens::editor_form_ffi::player_selector(self.0).labels(|id| self.string(id));
        }
        Vec::new()
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        if control == scenario_editor::CTL_UNIT_LIST {
            return crate::screens::editor_form_ffi::unit_classes(self.0).selected;
        }
        use scenario_editor::{CTL_TERRAIN_COLOR_LIST, CTL_TERRAIN_TYPE_LIST};
        match control {
            CTL_TERRAIN_TYPE_LIST => {
                crate::screens::editor_form_ffi::editor_snapshot().terrain.kind.map(|row| row as usize)
            }
            CTL_TERRAIN_COLOR_LIST => {
                crate::screens::editor_form_ffi::editor_snapshot().terrain.colour.map(|row| row as usize)
            }
            scenario_editor::CTL_PLAYER_COMBO => crate::screens::editor_form_ffi::player_selector(self.0).selected,
            _ => None,
        }
    }

    fn is_checked(&mut self, control: u32) -> bool {
        if control == scenario_editor::CTL_HIDE_UI_CHECKBOX {
            return !crate::screens::editor_form_ffi::editor_snapshot().viewport.hide_requested;
        }
        if let Some(mode) = crate::screens::editor_map::MapMode::from_radio(control) {
            return crate::screens::editor_form_ffi::editor_snapshot().map_mode == mode;
        }
        if let Some(mode) = scenario_editor::TerrainPaintMode::from_radio(control) {
            return crate::screens::editor_form_ffi::editor_snapshot().terrain.mode == mode;
        }
        if let Some(tool) = scenario_editor::ElevationTool::from_radio(control) {
            return crate::screens::editor_form_ffi::editor_snapshot().elevation.tool == tool;
        }
        false
    }

    fn map_mode(&mut self) -> crate::screens::editor_map::MapMode {
        crate::screens::editor_form_ffi::editor_snapshot().map_mode
    }

    fn is_visible(&mut self, control: u32) -> bool {
        if control == scenario_editor::CTL_HIDE_UI_CHECKBOX {
            return crate::screens::editor_form_ffi::editor_snapshot().current_tab == 4;
        }
        false
    }

    fn slider_value(&mut self, control: u32) -> Option<i32> {
        let elevation = crate::screens::editor_form_ffi::editor_snapshot().elevation;
        (elevation.tool.slider() == control).then(|| elevation.value())
    }

    fn unit_status(&mut self) -> std::sync::Arc<crate::screens::editor_unit::status::UnitStatus> {
        crate::screens::editor_form_ffi::unit_status(self.0)
    }
    fn cargo(&mut self) -> crate::screens::editor_unit::classes::Cargo {
        crate::screens::editor_form_ffi::cargo(self.0)
    }
    fn unit_filters(&mut self) -> crate::screens::editor_unit::UnitFilters {
        crate::screens::editor_form_ffi::unit_filters(self.0)
    }
    fn unit_palette(&mut self) -> crate::screens::editor_unit::UnitPalette {
        crate::screens::editor_form_ffi::unit_palette(self.0)
    }

    fn active_tab_index(&mut self) -> usize {
        crate::screens::editor_form_ffi::editor_snapshot().current_tab
    }

    fn brush_size(&mut self) -> usize {
        crate::screens::editor_form_ffi::editor_snapshot().brush.size as usize
    }

    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        crate::screens::editor_terrain_ffi::active_tab().map(|tab| tab.entries.clone()).unwrap_or_default()
    }

    fn terrain_thumbnails(&mut self) -> std::sync::Arc<[Option<iced_core::image::Handle>]> {
        crate::screens::editor_terrain_ffi::active_tab().map(|tab| tab.previews.clone()).unwrap_or_default()
    }
    fn terrain_preview(&mut self) -> Option<iced_core::image::Handle> {
        crate::screens::editor_form_ffi::editor_snapshot().terrain_preview.map(|preview| preview.image)
    }
    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        crate::screens::editor_terrain_ffi::active_tab().map(|tab| tab.ramps.clone()).unwrap_or_default()
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        live_minimap(editor_size(), rect_w, rect_h)
    }

    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        crate::screens::editor_form_ffi::editor_snapshot().trigger_entries
    }

    fn map_controls(&mut self) -> Vec<editor_triggers::DetailControl> {
        let model = crate::screens::editor_form_ffi::editor_snapshot();
        scenario_editor::map::controls(&model.map, model.map_mode, |id| self.string(id))
    }

    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        let elevation = crate::screens::editor_form_ffi::editor_snapshot().elevation;
        (elevation.tool.slider() == control).then(|| elevation.thumb())
    }

    fn help_popup(&mut self) -> Option<editor_subscreens::help::HelpPopup> {
        read_help_popup()
    }

    fn list_scroll(&mut self, control: u32) -> Option<editor_subscreens::scroll::ListScroll> {
        if control == scenario_editor::CTL_UNIT_LIST {
            let classes = crate::screens::editor_form_ffi::unit_classes(self.0);
            return Some(editor_subscreens::scroll::ListTrack::CLASSES.window(classes.top, classes.ids.len()));
        }
        if matches!(control, scenario_editor::CTL_TERRAIN_TYPE_LIST | scenario_editor::CTL_TERRAIN_COLOR_LIST) {
            let tab = crate::screens::editor_terrain_ffi::active_tab()?;
            let total =
                if control == scenario_editor::CTL_TERRAIN_TYPE_LIST { tab.entries.len() } else { tab.ramps.len() };
            let selection = crate::screens::editor_form_ffi::editor_snapshot().terrain;
            return Some(scenario_editor::terrain_scroll::window(&selection, control, total));
        }
        None
    }

    fn unit_rotation(&mut self) -> u32 {
        crate::screens::editor_form_ffi::unit_rotation(self.0).index()
    }
}

#[cfg(not(test))]
pub(crate) fn read_scenario_editor_snapshot() -> scenario_editor::Snapshot {
    scenario_editor::Snapshot::read(&mut LiveScenarioEditorHost(editor_key()))
}

#[cfg(not(test))]
fn dispatch_editor_minimap(input: scenario_editor::EditorMinimapInput) {
    use crate::screens::editor_form::MINIMAP_BORDER;
    use crate::screens::mini_map_calls::{hud_target, HudTarget};
    let Some(manager) = crate::screens::ui_objects::manager() else { return };
    if !manager.session.minimap.installed() {
        return;
    }
    match hud_target(
        &mut crate::screens::game_cpp::Ffi,
        &manager.session.minimap,
        input.event,
        input.size_fraction,
        MINIMAP_BORDER,
    ) {
        Some(HudTarget::Queued(action)) => crate::screens::actions_ffi::post_minimap(action),
        Some(HudTarget::Flare { x, y }) => {
            crate::screens::ui14a_direct::mm_send_flare(x, y);
            crate::screens::uit_direct::mm_pointer_clear();
        }
        None => {}
    }
}

#[cfg(not(test))]
pub(crate) fn dispatch_scenario_editor_action(action: scenario_editor::Action) {
    let form = editor_key();
    match action {
        scenario_editor::Action::Minimap(input) => dispatch_editor_minimap(input),
        scenario_editor::Action::SelectUnitFilter(filter) => {
            crate::screens::editor_form_ffi::select_unit_filter(form, filter);
        }
        scenario_editor::Action::SelectUnitPalette(palette) => {
            crate::screens::editor_form_ffi::select_unit_palette(form, palette);
        }
        scenario_editor::Action::SelectElevationTool(tool) => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.elevation.select(tool));
        }
        scenario_editor::Action::ShowTriggerTab(page) => {
            crate::screens::editor_tabsx::show_trigger_tab(form, page.tab_control_id());
        }
        scenario_editor::Action::ScenarioEvent(event) => {
            crate::screens::scenario_editor_ffi::dispatch(form, event);
        }
        scenario_editor::Action::ChooseEntry(row) => crate::screens::editor_tabsx::choose_trigger_entry(form, row),
        scenario_editor::Action::TriggerControl(control) => {
            if dispatch_toolbar(control) {
                return;
            }
            if let Some(mode) = crate::screens::editor_map::MapMode::from_radio(control) {
                crate::screens::editor_form_ffi::select_map_mode(form, mode);
                return;
            }
            if control == scenario_editor::CTL_MAP_CREATE {
                crate::screens::editor_map_ffi::create_from_model();
                return;
            }
            if let Some(mode) = scenario_editor::TerrainPaintMode::from_radio(control) {
                crate::screens::editor_form_ffi::update_model(form, |model| model.terrain.mode = mode);
                return;
            }
            use crate::screens::editor_brush::BrushRow;
            if let Some(BrushRow::Preset(size)) = BrushRow::from_id(control) {
                crate::screens::editor_form_ffi::update_model(form, |model| model.brush.size = size);
            }
        }
        scenario_editor::Action::RemoveCargo => crate::screens::ui15a_direct::remove_cargo(form),
        scenario_editor::Action::SelectListLine { control, line } => {
            if control == scenario_editor::CTL_CARGO_LIST {
                return crate::screens::editor_form_ffi::update_model(form, |state| state.cargo.select(line as usize));
            }
            if control == scenario_editor::CTL_UNIT_LIST {
                return crate::screens::editor_form_ffi::select_unit_class(form, line as usize);
            }
            if matches!(control, scenario_editor::CTL_TERRAIN_TYPE_LIST | scenario_editor::CTL_TERRAIN_COLOR_LIST) {
                crate::screens::editor_terrain_ffi::pick_terrain(
                    line,
                    control == scenario_editor::CTL_TERRAIN_COLOR_LIST,
                );
            }
        }
        scenario_editor::Action::CommitComboLine { control, line } => {
            if control == scenario_editor::CTL_PLAYER_COMBO {
                return crate::screens::editor_form_ffi::choose_player(line);
            }
            if scenario_editor::MAP_TAB_CONTROLS.contains(&(control, editor_triggers::DetailControlKind::Combo)) {
                crate::screens::editor_form_ffi::update_model(form, |m| m.map_mut().pick(control, line));
            }
        }
        scenario_editor::Action::SetEditText { control, text } => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.map_mut().edit(control, text));
        }
        scenario_editor::Action::SliderDragTo { control, y, .. } => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.elevation.drag(control, y));
        }
        scenario_editor::Action::ListScroll(call) => {
            if call.control() == scenario_editor::CTL_CARGO_LIST {
                return crate::screens::editor_form_ffi::update_model(form, |state| {
                    let cargo = &mut state.cargo;
                    cargo.top = editor_subscreens::scroll::ListTrack::CARGO.scroll(cargo.top, cargo.ids.len(), &call);
                });
            }
            if call.control() == scenario_editor::CTL_UNIT_LIST {
                return crate::screens::editor_form_ffi::update_model(form, |model| {
                    let list = &mut model.unit_classes;
                    list.top = editor_subscreens::scroll::ListTrack::CLASSES.scroll(list.top, list.ids.len(), &call);
                });
            }
            if let Some(tab) = crate::screens::editor_terrain_ffi::active_tab() {
                let counts = [tab.entries.len(), tab.ramps.len()];
                crate::screens::editor_form_ffi::update_model(form, |model| {
                    scenario_editor::terrain_scroll::scroll(&mut model.terrain, &call, counts);
                });
            }
        }
        scenario_editor::Action::PointerAt { x, y } => pointer_at(x, y),
        scenario_editor::Action::RotateStep(step) => {
            crate::screens::editor_unit_ffi::rotate(form, crate::screens::editor_unit::RotationInput::Step(step));
        }
        scenario_editor::Action::SliderReleaseAt { control, y, .. } => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.elevation.page(control, y));
        }
        scenario_editor::Action::SelectPlayer(idx) => {
            // This action is followed by the editor's new-player event.
            crate::screens::editor_form_ffi::update_model(form, |state| {
                state.player_selector.select(idx);
            });
        }
    }
}

#[cfg(not(test))]
impl editor_subscreens::EditorSubscreensHost for LiveScenarioEditorHost {
    fn string(&mut self, id: u32) -> String {
        <Self as scenario_editor::ScenarioEditorHost>::string(self, id)
    }

    fn label_text(&mut self, control: u32) -> String {
        if (editor_subscreens::CTL_INSTR_MAP_LABEL..=editor_subscreens::CTL_INSTR_LOCALIZATION).contains(&control)
            || control == editor_subscreens::CTL_INSTR_HISTORY
        {
            let draft = crate::screens::editor_instructions_ffi::draft(self.0);
            return draft.field(control).map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
        }
        if let Some(id) =
            control.checked_sub(1).filter(|&id| crate::screens::editor_players::citizens_row(id).is_some())
        {
            return crate::screens::editor_form_ffi::player_slider(self.0, id)
                .map(|s| s.value.to_string())
                .unwrap_or_default();
        }
        if let Some(player) = crate::screens::editor_players::PlayerIdentity::name_row(control) {
            return crate::screens::editor_form_ffi::player_identity(self.0, player).text().into_owned();
        }
        if let Some(field) = crate::screens::editor_players::PlayerResource::by_id(control) {
            return crate::screens::editor_form_ffi::player_resource(self.0, field).1;
        }
        if let Some(row) = crate::screens::editor_map::MapRow::from_id(control) {
            let draft = crate::screens::editor_form_ffi::editor_snapshot().map;
            return row.value(&draft, &mut |id| self.string(id)).0;
        }
        <Self as scenario_editor::ScenarioEditorHost>::label_text(self, control)
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        if let Some(i) = crate::screens::editor_instructions::media_index(control) {
            let none = self.string(20009);
            return crate::screens::editor_instructions_ffi::draft(self.0).files[i].lines(none);
        }
        if control == editor_subscreens::CTL_PLAYERS_MAX_COMBO {
            let players = <Self as scenario_editor::ScenarioEditorHost>::string(
                self,
                crate::screens::editor_players::EE_SCREENS_SEPL_IDS_SE_PLAYERS,
            );
            return crate::screens::editor_form_ffi::player_counts(self.0).labels(&players);
        }
        if let Some(side) = crate::screens::editor_players::tech::Side::from_id(control) {
            return crate::screens::editor_form_ffi::technologies(self.0)
                .map(|(lists, ..)| lists[side as usize].labels.to_vec())
                .unwrap_or_default();
        }
        if let Some(row) = crate::screens::editor_players::civs::Civilization::row(control) {
            return crate::screens::editor_form_ffi::player_civ(self.0, row).labels();
        }
        if let Some(row) = crate::screens::editor_players::engine::EngineChoice::row(control) {
            return crate::screens::editor_form_ffi::player_engine(self.0, row).labels(
                |id| <Self as scenario_editor::ScenarioEditorHost>::string(self, id),
                crate::cp_engine::choice_name,
            );
        }
        if let Some(field) = crate::screens::editor_players::epochs::EpochField::by_id(control) {
            let row = crate::screens::editor_form_ffi::player_epochs(self.0, field.row);
            return field.lines(row, |id| <Self as scenario_editor::ScenarioEditorHost>::string(self, id));
        }
        if crate::screens::editor_map::MapRow::from_id(control).is_some() {
            let draft = crate::screens::editor_form_ffi::editor_snapshot().map;
            return draft.choices(control, &mut |id| self.string(id)).0;
        }
        <Self as scenario_editor::ScenarioEditorHost>::list_lines(self, control)
    }

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        if let Some(i) = crate::screens::editor_instructions::media_index(control) {
            return Some(crate::screens::editor_instructions_ffi::draft(self.0).files[i].selection());
        }
        if control == editor_subscreens::CTL_PLAYERS_MAX_COMBO {
            return crate::screens::editor_form_ffi::player_counts(self.0).selection();
        }
        if let Some(side) = crate::screens::editor_players::tech::Side::from_id(control) {
            return crate::screens::editor_form_ffi::technologies(self.0)?.0[side as usize].selected;
        }
        if let Some(row) = crate::screens::editor_players::civs::Civilization::row(control) {
            return Some(crate::screens::editor_form_ffi::player_civ(self.0, row).index());
        }
        if let Some(row) = crate::screens::editor_players::engine::EngineChoice::row(control) {
            return Some(crate::screens::editor_form_ffi::player_engine(self.0, row).index());
        }
        if let Some(field) = crate::screens::editor_players::epochs::EpochField::by_id(control) {
            let row = crate::screens::editor_form_ffi::player_epochs(self.0, field.row);
            return Some(field.index(row) as usize);
        }
        if crate::screens::editor_map::MapRow::from_id(control).is_some() {
            let draft = crate::screens::editor_form_ffi::editor_snapshot().map;
            return draft.choices(control, &mut |id| self.string(id)).1;
        }
        <Self as scenario_editor::ScenarioEditorHost>::list_selection(self, control)
    }

    fn is_checked(&mut self, control: u32) -> bool {
        if let Some(check) = crate::screens::editor_players::PlayerCheck::by_id(control) {
            return crate::screens::editor_form_ffi::player_check(self.0, check).1;
        }
        false
    }

    fn map_mode(&mut self) -> editor_subscreens::MapMode {
        <Self as scenario_editor::ScenarioEditorHost>::map_mode(self)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        if let Some(check) = crate::screens::editor_players::PlayerCheck::by_id(control) {
            return crate::screens::editor_form_ffi::player_check(self.0, check).0;
        }
        if let Some(player) = crate::screens::editor_players::PlayerIdentity::name_row(control) {
            return crate::screens::editor_form_ffi::player_identity(self.0, player).name_shown;
        }
        if let Some(field) = crate::screens::editor_players::PlayerResource::by_id(control) {
            return crate::screens::editor_form_ffi::player_resource(self.0, field).0;
        }
        if let Some(row) = crate::screens::editor_players::civs::Civilization::row(control) {
            return crate::screens::editor_form_ffi::player_civ(self.0, row).shown;
        }
        if let Some(row) = crate::screens::editor_players::engine::EngineChoice::row(control) {
            return crate::screens::editor_form_ffi::player_engine(self.0, row).shown;
        }
        if let Some(field) = crate::screens::editor_players::epochs::EpochField::by_id(control) {
            return crate::screens::editor_form_ffi::player_epochs(self.0, field.row).shown;
        }
        if let Some(row) = crate::screens::editor_players::PlayerIdentity::color_row(control) {
            return crate::screens::editor_form_ffi::player_identity(self.0, row).title_shown;
        }
        false
    }

    fn slider_value(&mut self, control: u32) -> Option<i32> {
        crate::screens::editor_form_ffi::player_slider(self.0, control).map(|s| s.value)
    }

    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        crate::screens::editor_form_ffi::player_slider(self.0, control).map(|s| s.thumb())
    }

    fn help_popup(&mut self) -> Option<editor_subscreens::help::HelpPopup> {
        read_help_popup()
    }

    fn tech_marks(&mut self, control: u32) -> Vec<usize> {
        use crate::screens::editor_players::tech::{live, Side};
        let Some(side) = Side::from_id(control) else { return Vec::new() };
        let Some((lists, player, ..)) = crate::screens::editor_form_ffi::technologies(self.0) else {
            return Vec::new();
        };
        live::marks(&lists[side as usize], side, player)
    }
    fn list_scroll(&mut self, control: u32) -> Option<editor_subscreens::scroll::ListScroll> {
        let side = crate::screens::editor_players::tech::Side::from_id(control)?;
        let lists = crate::screens::editor_form_ffi::technologies(self.0)?.0;
        Some(editor_subscreens::tech_scroll::window(&lists[side as usize], side))
    }

    fn display_epochs(&mut self) -> bool {
        crate::screens::editor_form_ffi::display_epochs(self.0)
    }

    fn tech_filter(&mut self) -> crate::screens::editor_players::TechFilter {
        crate::screens::editor_form_ffi::tech_filter(self.0)
    }
    fn players_page(&mut self) -> usize {
        crate::screens::editor_form_ffi::player_page(self.0) as usize
    }

    fn active_tab_index(&mut self) -> usize {
        <Self as scenario_editor::ScenarioEditorHost>::active_tab_index(self)
    }

    fn game_options(&mut self) -> Option<crate::screens::editor_players::options::GameOptions> {
        crate::screens::editor_form_ffi::game_options(self.0)
    }

    fn diplomacy_grid(&mut self) -> Option<(crate::screens::editor_players::DiplomacyGrid, usize)> {
        crate::screens::editor_form_ffi::diplomacy_grid(self.0)
    }

    fn player_color_rgb(&mut self, player_idx: usize) -> [u8; 3] {
        let rgb = crate::screens::editor_form_ffi::player_identity(self.0, player_idx + 1).rgb();
        [
            (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    fn trigger_draft(&mut self) -> crate::screens::editor_tscreen::TriggerDraft {
        crate::screens::editor_form_ffi::editor_snapshot().trigger_draft
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        crate::screens::editor_form_ffi::editor_snapshot().trigger_entries
    }
    fn area_state(&mut self) -> crate::screens::editor_area::TriggerArea {
        crate::screens::editor_form_ffi::editor_snapshot().trigger_area
    }
}

#[cfg(not(test))]
pub(crate) fn read_editor_subscreens_snapshot() -> editor_subscreens::Snapshot {
    editor_subscreens::Snapshot::read(&mut LiveScenarioEditorHost(editor_key()))
}

#[cfg(not(test))]
pub(crate) fn dispatch_editor_subscreens_action(action: editor_subscreens::Action) {
    let form = editor_key();
    match action {
        editor_subscreens::Action::MoveTechnology(arrow) => {
            crate::screens::ui15a_direct::move_technology(form, arrow);
        }
        editor_subscreens::Action::SetDisplayEpochs(shown) => {
            crate::screens::editor_form_ffi::set_display_epochs(form, shown);
        }
        editor_subscreens::Action::SelectTechFilter(filter) => {
            crate::screens::editor_form_ffi::select_tech_filter(form, filter);
        }
        editor_subscreens::Action::SetAllPlayers => crate::screens::ui15a_direct::copy_first_player_to_all(),
        editor_subscreens::Action::SelectPlayerPage(page) => {
            crate::screens::ui15a_direct::select_player_page(page);
        }
        editor_subscreens::Action::ChooseEntry(row) => {
            crate::screens::editor_tabsx::choose_trigger_entry(form, row);
        }
        editor_subscreens::Action::SetAreaMode(mode) => {
            crate::screens::editor_tabsx::select_area_mode(form, mode);
        }
        editor_subscreens::Action::ShowTriggerTab(page) => {
            crate::screens::editor_tabsx::show_trigger_tab(form, page.tab_control_id());
        }
        editor_subscreens::Action::ScenarioEvent(event) => {
            crate::screens::scenario_editor_ffi::dispatch(form, event);
        }
        editor_subscreens::Action::TriggerControl(control) if editor_subscreens::CTL_OPT_CHECKS.contains(&control) => {
            crate::screens::editor_form_ffi::update_model(form, |model| {
                if let Some(check) = model.game_options.check(control) {
                    *check = !*check;
                }
            });
        }
        editor_subscreens::Action::TriggerControl(editor_subscreens::CTL_INSTR_IMPORT) => {
            crate::screens::editor_instructions_ffi::import_localization(form);
        }
        editor_subscreens::Action::TriggerControl(editor_subscreens::CTL_INSTR_EXPORT) => {
            crate::screens::editor_instructions_ffi::export_localization(form);
        }
        editor_subscreens::Action::TriggerControl(control) => {
            if let Some(check) = crate::screens::editor_players::PlayerCheck::by_id(control) {
                crate::screens::editor_form_ffi::update_model(form, |m| {
                    let value = check.value(&mut m.player_checks);
                    *value = !*value;
                });
            } else {
                dispatch_scenario_editor_action(scenario_editor::Action::TriggerControl(control));
            }
        }
        editor_subscreens::Action::SelectListLine { control, line } => {
            if control == scenario_editor::CTL_UNIT_LIST {
                return crate::screens::editor_form_ffi::select_unit_class(form, line);
            }
            if let Some(side) = crate::screens::editor_players::tech::Side::from_id(control) {
                crate::screens::editor_form_ffi::update_model(form, |state| {
                    state.tech_lists[side as usize].select(line)
                });
            }
        }
        editor_subscreens::Action::SelectPlayer(idx) => {
            // This action is followed by the editor's new-player event.
            crate::screens::editor_form_ffi::update_model(form, |state| {
                state.player_selector.select(idx);
            });
        }
        editor_subscreens::Action::CommitComboLine { control, line } => {
            if let Some(row) = crate::screens::editor_players::civs::Civilization::row(control) {
                return crate::screens::editor_form_ffi::update_model(form, |m| m.player_civs[row].select(line as u32));
            }
            if let Some(row) = crate::screens::editor_players::engine::EngineChoice::row(control) {
                return crate::screens::editor_form_ffi::update_model(form, |m| {
                    m.player_engines[row].select(line as u32)
                });
            }
            if let Some(i) = crate::screens::editor_instructions::media_index(control) {
                return crate::screens::editor_form_ffi::update_model(form, |m| {
                    m.instructions_mut().files[i].pick(line)
                });
            }
            if let Some(field) = crate::screens::editor_players::epochs::EpochField::by_id(control) {
                return crate::screens::editor_form_ffi::update_model(form, |m| {
                    field.select(&mut m.player_epochs, line as u32)
                });
            }
            if control == editor_subscreens::CTL_PLAYERS_MAX_COMBO {
                return crate::screens::ui15a_direct::choose_player_count(line);
            }
            dispatch_scenario_editor_action(scenario_editor::Action::CommitComboLine { control, line });
        }
        editor_subscreens::Action::SetEditText { control, text } => {
            if let Some(player) = crate::screens::editor_players::PlayerIdentity::name_row(control) {
                crate::screens::editor_form_ffi::update_model(form, |m| {
                    m.player_identities[player].edit(text.as_bytes())
                });
                return;
            }
            if let Some(field) = crate::screens::editor_players::PlayerResource::by_id(control) {
                crate::screens::editor_form_ffi::update_model(form, |m| field.edit(&mut m.player_resources, &text));
                return;
            }
            crate::screens::editor_form_ffi::update_model(form, |m| {
                m.instructions_mut().edit(control, text.into_bytes())
            });
        }
        editor_subscreens::Action::SliderDragTo { control, x, .. } => {
            crate::screens::editor_form_ffi::update_model(form, |model| {
                if let Some(slider) = model.player_slider(control) {
                    slider.drag(x);
                }
            });
        }
        editor_subscreens::Action::SliderReleaseAt { control, x, y } => {
            crate::screens::editor_form_ffi::update_model(form, |model| {
                if let Some(slider) = model.player_slider(control) {
                    slider.page(x, y);
                }
            });
        }
        editor_subscreens::Action::CycleColor { control, back } => {
            if let Some(row) = crate::screens::editor_players::PlayerIdentity::color_row(control) {
                crate::screens::editor_form_ffi::update_model(form, |state| {
                    state.player_identities[row].cycle_color(back)
                });
            }
        }
        editor_subscreens::Action::ListScroll(call) => crate::screens::editor_form_ffi::update_model(form, |state| {
            editor_subscreens::tech_scroll::scroll(&mut state.tech_lists, call)
        }),
        editor_subscreens::Action::PointerAt { x, y } => pointer_at(x, y),
        editor_subscreens::Action::ToggleDiplomacy(control) => {
            crate::screens::editor_form_ffi::toggle_diplomacy(form, control);
        }
        editor_subscreens::Action::ResolveInstruction(control) => {
            crate::screens::editor_instructions_ffi::submit(form, control);
        }
    }
}

#[cfg(not(test))]
struct LiveEditorTriggersHost(crate::screens::editor_form::EditorModel);

#[cfg(not(test))]
impl editor_triggers::EditorTriggersHost for LiveEditorTriggersHost {
    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn load_status(&mut self) -> String {
        self.0.status.text.clone()
    }

    fn trigger_draft(&mut self) -> crate::screens::editor_tscreen::TriggerDraft {
        self.0.trigger_draft.clone()
    }
    fn trigger_rows(&mut self) -> crate::screens::editor_trigger::TriggerRows {
        self.0.trigger_rows.clone()
    }
    fn trigger_statement(&mut self) -> Option<crate::screens::editor_trigger::TriggerStatement> {
        self.0.trigger_statement
    }
    fn trigger_types(&mut self) -> crate::screens::editor_subscreens::TriggerTypes {
        self.0.trigger_types
    }
    fn object_fields(&mut self) -> crate::screens::editor_object::ObjectFields {
        self.0.object_fields.clone()
    }
    fn object_mode(&mut self) -> Option<crate::screens::editor_object::ObjectMode> {
        Some(self.0.object_mode)
    }
    fn trigger_options(&mut self) -> crate::screens::editor_trigger::TriggerOptions {
        self.0.trigger_options.clone()
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        self.0.trigger_entries.clone()
    }
    fn area_state(&mut self) -> crate::screens::editor_area::TriggerArea {
        self.0.trigger_area
    }

    fn toolbar(&mut self) -> crate::screens::editor_tscreen::TriggerToolbar {
        self.0.trigger_toolbar
    }

    fn ui_hidden(&mut self) -> bool {
        self.0.ui_hidden
    }

    fn help_popup(&mut self) -> Option<editor_subscreens::help::HelpPopup> {
        read_help_popup()
    }

    fn active_sub_index(&mut self) -> Option<usize> {
        self.0.trigger_screen
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        live_minimap(editor_size(), rect_w, rect_h)
    }
}

#[cfg(not(test))]
pub(crate) fn read_editor_triggers_snapshot() -> editor_triggers::Snapshot {
    editor_triggers::Snapshot::read(&mut LiveEditorTriggersHost(crate::screens::editor_form_ffi::editor_snapshot()))
}

#[cfg(not(test))]
pub(crate) fn dispatch_editor_triggers_action(action: editor_triggers::Action) {
    let form = editor_key();
    match action {
        editor_triggers::Action::Minimap(input) => dispatch_editor_minimap(input),
        editor_triggers::Action::EditClause(edit) => crate::screens::editor_form_ffi::edit_clause(edit),
        editor_triggers::Action::JumpToEntry(kind, selection) => {
            crate::screens::editor_trigx_ffi::ee_screens_trgx_trigger_jump(kind, selection)
        }
        editor_triggers::Action::Statement(action) => crate::screens::editor_tabsx::statement_action(form, action),
        editor_triggers::Action::SetTriggerFlag(flag, value) => {
            crate::screens::editor_form_ffi::change_trigger_options(|options| *options.flag(flag) = value);
        }
        editor_triggers::Action::SetTriggerDuration(text) => {
            crate::screens::editor_form_ffi::change_trigger_options(|options| options.duration = text.into());
        }
        editor_triggers::Action::ShowTab(page) => {
            crate::screens::editor_tabsx::show_trigger_tab(form, page.tab_control_id());
        }
        editor_triggers::Action::ChooseEntry(row) => {
            crate::screens::editor_tabsx::choose_trigger_entry(form, row);
        }
        editor_triggers::Action::SetConditionChoice(index, line) => {
            crate::screens::editor_form_ffi::update_model(form, |m| {
                if let Some(choice) = m.trigger_draft.choices.get_mut(index) {
                    choice.select(line);
                }
            })
        }
        editor_triggers::Action::SetEffectChoice(index, line) => {
            crate::screens::editor_tabsx::select_effect_choice(form, (index, line))
        }
        editor_triggers::Action::SetEffectPlayer(role, line) => {
            crate::screens::editor_tabsx::select_effect_player(form, role, line)
        }
        editor_triggers::Action::SetConditionPlayer(index, line) => {
            crate::screens::editor_tabsx::select_condition_player(form, index, line)
        }
        editor_triggers::Action::SetConditionTrigger(line) => {
            crate::screens::editor_tabsx::select_condition_trigger(form, line)
        }
        editor_triggers::Action::SetConditionCheck(index, checked) => {
            crate::screens::editor_tabsx::set_condition_check(form, index, checked)
        }
        editor_triggers::Action::CompareConditionPlayer(compare) => {
            crate::screens::editor_tabsx::compare_condition_player(form, compare)
        }
        editor_triggers::Action::SetEffectCheck(index, value) => {
            crate::screens::editor_form_ffi::update_model(form, |m| {
                if let Some(field) = m.trigger_draft.effect_checks.get_mut(index) {
                    field.checked = value;
                }
            });
        }
        editor_triggers::Action::SetEffectText(field, text) => {
            crate::screens::editor_form_ffi::update_model(form, |m| {
                m.trigger_draft.effect_text[field as usize].text = text.as_bytes().into()
            });
        }
        editor_triggers::Action::SetEffectAmount(text) => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.trigger_draft.effect_amount.text = text.into());
        }
        editor_triggers::Action::SetConditionNumber(index, text) => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.trigger_draft.set_number(index, &text));
        }
        editor_triggers::Action::SetConditionChat(text) => {
            crate::screens::editor_form_ffi::update_model(form, |m| m.trigger_draft.set_chat(text.as_bytes()));
        }
        editor_triggers::Action::SetObjectNumber(field, text) => {
            crate::screens::editor_form_ffi::update_model(form, |m| field.edit(&mut m.object_fields, &text))
        }
        editor_triggers::Action::CycleObjectFilter(filter) => {
            crate::screens::editor_tabsx::cycle_object_filter(form, filter)
        }
        editor_triggers::Action::SetObjectReference(reference, line) => {
            crate::screens::editor_tabsx::select_object_reference(form, reference, line)
        }
        editor_triggers::Action::SetObjectPlayer(role, line) => {
            crate::screens::editor_tabsx::select_object_player(form, role, line)
        }
        editor_triggers::Action::SetObjectChoice(choice, line) => {
            crate::screens::editor_form_ffi::update_model(form, |m| choice.select(&mut m.object_fields, line))
        }
        editor_triggers::Action::SetObjectFlag(flag, value) => {
            crate::screens::editor_form_ffi::update_model(form, |m| flag.set(&mut m.object_fields, value))
        }
        editor_triggers::Action::CommitObjectCounts => crate::screens::editor_tabsx::commit_object_counts(form),
        editor_triggers::Action::SelectTriggerType(choice) => {
            crate::screens::editor_tabsx::select_trigger_type(form, choice)
        }
        editor_triggers::Action::SelectObjectUnit(line) => {
            crate::screens::scenario_editor_ffi::select_object_unit(form, line);
        }
        editor_triggers::Action::SetObjectMode(mode) => {
            crate::screens::scenario_editor_ffi::select_object_mode(form, mode);
        }
        editor_triggers::Action::SetAreaMode(mode) => {
            crate::screens::editor_tabsx::select_area_mode(form, mode);
        }
        editor_triggers::Action::ScenarioEvent(event) => {
            crate::screens::scenario_editor_ffi::dispatch(form, event);
        }
        editor_triggers::Action::ChooseEffectRadio(index) => {
            crate::screens::editor_tabsx::choose_effect_radio(form, index);
        }
        editor_triggers::Action::SetObjectCategory(category, line) => {
            crate::screens::editor_tabsx::select_object_category(form, category, line)
        }
        editor_triggers::Action::SetEffectTarget(index, line) => {
            crate::screens::editor_tabsx::select_effect_target(form, (index, line))
        }
        editor_triggers::Action::TriggerControl(control) => {
            dispatch_toolbar(control);
        }
        editor_triggers::Action::PointerAt { x, y } => pointer_at(x, y),
        editor_triggers::Action::MoveMilitaryObject { side, line } => {
            crate::screens::editor_form_ffi::update_model(form, |model| {
                model.trigger_draft.military.move_line(side, line)
            });
        }
        editor_triggers::Action::SliderDragTo { control: editor_triggers::CTL_CONDITION_HOUR_SLIDER, x, .. } => {
            crate::screens::editor_tabsx::update_condition_hour(form, |hour| hour.drag(x))
        }
        editor_triggers::Action::SliderReleaseAt { control: editor_triggers::CTL_CONDITION_HOUR_SLIDER, x, y } => {
            crate::screens::editor_tabsx::update_condition_hour(form, |hour| hour.page(x, y))
        }
        editor_triggers::Action::SliderDragTo { control, x, .. } => {
            if let Some(index) = control.checked_sub(crate::screens::editor_tscreen::sliders::FIRST) {
                crate::screens::editor_form_ffi::update_effect_slider(form, index as usize, |s| s.drag(x));
            }
        }
        editor_triggers::Action::SliderReleaseAt { control, x, y } => {
            if let Some(index) = control.checked_sub(crate::screens::editor_tscreen::sliders::FIRST) {
                crate::screens::editor_form_ffi::update_effect_slider(form, index as usize, |s| s.page(x, y));
            }
        }
        editor_triggers::Action::SetTriggerName(text) => {
            crate::screens::editor_form_ffi::set_trigger_text(false, text.as_bytes());
            crate::screens::scenario_editor_ffi::dispatch(
                form,
                crate::screens::scenario_editor::EE_SCREENS_SE_SELECT_NAME,
            );
        }
        editor_triggers::Action::SetTriggerDescription(text) => {
            crate::screens::editor_form_ffi::set_trigger_text(true, text.as_bytes());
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
        fn load_status(&mut self) -> String {
            String::new()
        }
        fn ui_hidden(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn both_panels_issue_the_same_toolbar_commands() {
        let mut ui_host = DummyUiHost;
        let blank = ee_iced::Rgba { width: 1, height: 1, pixels: vec![0, 0, 0, 255] };
        let chrome = scenario_editor::EditorChromeAssets::from_textures(&blank, &blank, &blank);
        let mut se = scenario_editor::ScenarioEditorScreen::new(
            scenario_editor::Assets { chrome: chrome.clone() },
            scenario_editor::Snapshot::read(&mut ui_host),
        );
        let se_actions = se.update(scenario_editor::Message::ToggleHideUi);
        assert_eq!(se_actions, vec![scenario_editor::Action::TriggerControl(scenario_editor::CTL_HIDE_UI_CHECKBOX)]);
        assert_eq!(toolbar_command(scenario_editor::CTL_HIDE_UI_CHECKBOX), Some(ToolbarCommand::TogglePanels));

        let mut et = editor_triggers::EditorTriggersScreen::new(
            editor_triggers::Assets { chrome },
            editor_triggers::Snapshot::read(&mut ui_host),
        );
        let et_actions = et.update(editor_triggers::Message::ToggleHideUi);
        assert_eq!(et_actions, vec![editor_triggers::Action::TriggerControl(editor_triggers::CTL_HIDE_UI_CHECKBOX)]);
        assert_eq!(toolbar_command(editor_triggers::CTL_HIDE_UI_CHECKBOX), Some(ToolbarCommand::TogglePanels));

        assert_eq!(toolbar_command(scenario_editor::CTL_TAB_BASE + 4), Some(ToolbarCommand::Tab(4)));
        assert_eq!(toolbar_command(scenario_editor::CTL_TOOLBAR_QUICK_SAVE), Some(ToolbarCommand::QuickSave));
        assert_eq!(toolbar_command(scenario_editor::CTL_TOOLBAR_QUICK_LOAD), Some(ToolbarCommand::QuickLoad));
        assert_eq!(toolbar_command(scenario_editor::CTL_MAP_CREATE), None);
    }

    #[test]
    fn historical_hide_ui_event_sets_the_same_viewport() {
        let form = EditorForm::new(0, Default::default());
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
