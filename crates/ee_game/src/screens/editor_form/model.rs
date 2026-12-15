//! Editor state shared by the live form, the presentation layer and the scripted editor.
//! Control handles stay on the form. Only the legacy slot adapter encodes state as machine words.

use super::*;

/// Brush state shared across terrain, elevation, trigger areas and the graphics pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct EditorBrush {
    pub size: u32,
    pub shown: bool,
    pub centered: bool,
    /// Left, top, right, bottom in map coordinates.
    pub rect: [f32; 4],
}

impl EditorBrush {
    pub(crate) fn highlight(&mut self, x: f32, y: f32, centered: bool) {
        self.rect = crate::screens::editor_brush::highlight(x, y, self.size, centered);
        self.centered = centered;
    }
}

/// Control callbacks may retain the editor state while the form releases its controls.
/// This contains only model data. The model never owns the controls or their handles.
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedEditorModel(std::sync::Arc<Mutex<EditorModel>>);

impl SharedEditorModel {
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, EditorModel> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EditorModel {
    pub brush: EditorBrush,
    pub game_options: crate::screens::editor_players::options::GameOptions,
    pub diplomacy: crate::screens::editor_players::DiplomacyGrid,
    pub display_epochs: bool,
    pub tech_lists: crate::screens::editor_players::tech::Lists,
    pub tech_filter: crate::screens::editor_players::TechFilter,
    pub player_page: crate::screens::editor_players::PlayerPage,
    pub player_identities: [crate::screens::editor_players::PlayerIdentity; 17],
    pub player_civs: [crate::screens::editor_players::civs::Civilization; 17],
    pub player_engines: [crate::screens::editor_players::engine::EngineChoice; 17],
    pub player_epochs: [crate::screens::editor_players::epochs::EpochRange; 17],
    pub player_resources: [crate::screens::editor_players::RowResources; 17],
    pub player_checks: [crate::screens::editor_players::RowChecks; 17],
    pub player_selector: crate::screens::editor_players::PlayerSelector,
    pub player_updates: crate::screens::editor_players::PlayerUpdates,
    pub player_counts: crate::screens::editor_players::PlayerCounts,
    pub player_headings: crate::screens::editor_players::PlayerHeadings,
    pub unit_start: Option<u32>,
    pub unit_state: crate::screens::editor_unit::UnitState,
    pub unit_status: std::sync::Arc<crate::screens::editor_unit::status::UnitStatus>,
    pub cargo: crate::screens::editor_unit::classes::Cargo,
    pub unit_classes: crate::screens::editor_unit::classes::UnitClasses,
    pub unit_filters: crate::screens::editor_unit::UnitFilters,
    pub unit_palette: crate::screens::editor_unit::UnitPalette,
    pub unit_rotation: crate::screens::editor_unit::UnitRotation,
    /// First logical form index of the iced brush rows, when they replace toolkit controls.
    pub brush_start: Option<u32>,
    pub elevation_start: Option<u32>,
    pub elevation: crate::screens::editor_elevation::ElevationState,
    pub terrain_start: Option<u32>,
    pub terrain_centered: bool,
    pub terrain_active: bool,
    pub terrain_preview: Option<crate::screens::editor_terrain::Preview>,
    pub terrain: crate::screens::editor_terrain::TerrainSelection,
    pub map_start: Option<u32>,
    pub instructions: std::sync::Arc<crate::screens::editor_instructions::Instructions>,
    pub map: std::sync::Arc<crate::screens::editor_map::MapDraft>,
    pub map_elevation: Option<crate::screens::editor_map::MapElevation>,
    pub map_mode: crate::screens::editor_map::MapMode,
    /// The last fifteen logical rows belong to the tab strip, toolbar and Hide UI toggle.
    pub toolbar_start: Option<u32>,
    pub viewport: EditorViewport,
    pub minimap_visible: bool,
    pub status: EditorStatus,
    pub help: EditorHelp,
    pub current_tab: usize,
    pub entity_group: u32,
    pub cargo_units: isize,
    pub entity_group_enabled: bool,
    pub b2b1: bool,
    pub b2b2: bool,
    pub switching: bool,
    pub suspended: bool,
    pub ui_hidden: bool,
    pub was_ui_hidden: bool,
    pub exit_after_save: bool,
    pub saved_view: [f32; 4],
    /// Selected trigger sub-screen (trigger, condition, effect, object or area) after the tab has been built.
    pub trigger_screen: Option<usize>,
    pub trigger_screen_enabled: bool,
    pub trigger_rows: crate::screens::editor_trigger::TriggerRows,
    pub trigger_statement: Option<crate::screens::editor_trigger::TriggerStatement>,
    pub trigger_options: crate::screens::editor_trigger::TriggerOptions,
    pub trigger_draft: crate::screens::editor_tscreen::TriggerDraft,
    pub trigger_entries: crate::screens::editor_tscreen::TriggerEntries,
    pub trigger_toolbar: crate::screens::editor_tscreen::TriggerToolbar,
    pub object_fields: crate::screens::editor_object::ObjectFields,
    pub trigger_types: crate::screens::editor_subscreens::TriggerTypes,
    pub unit_command: crate::screens::command_units::gesture::Gesture,
    pub unit_selection: crate::screens::editor_object::selection::Selection,
    pub object_selection: crate::screens::editor_object::selection::Selection,
    pub object_mode: crate::screens::editor_object::ObjectMode,
    pub trigger_area: crate::screens::editor_area::TriggerArea,
    pub panel: [f32; 4],
}

/// A completed load hides the status while retaining the last text for label queries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EditorStatus {
    pub text: String,
    pub visible: bool,
}

impl EditorStatus {
    pub(crate) fn set(&mut self, bytes: &[u8]) {
        self.visible = !bytes.is_empty();
        if self.visible {
            self.text = String::from_utf8_lossy(bytes).into_owned();
        }
    }
}

/// Hide UI changes the viewport asynchronously. Keep the requested state separate from
/// the applied state so a second click before delivery reverses the first request.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct EditorViewport {
    pub hide_requested: bool,
    width: Option<f32>,
}

impl EditorViewport {
    pub(crate) fn enter_triggers(&mut self, width: f32) {
        self.width = Some(width);
        self.hide_requested = false;
    }

    pub(crate) fn request(&mut self, hide: bool) -> Option<[f32; 4]> {
        if self.hide_requested == hide {
            return None;
        }
        self.hide_requested = hide;
        // Scripts can activate Hide UI before the trigger tab first supplies its views.
        Some(self.width.map_or([0.0; 4], |width| [0.0, 0.0, width, if hide { 606.0 } else { 447.0 }]))
    }
}

impl EditorModel {
    pub(crate) fn instructions_mut(&mut self) -> &mut crate::screens::editor_instructions::Instructions {
        std::sync::Arc::make_mut(&mut self.instructions)
    }

    pub(crate) fn map_mut(&mut self) -> &mut crate::screens::editor_map::MapDraft {
        std::sync::Arc::make_mut(&mut self.map)
    }

    /// Numbered editor groups exposed by the scenario editor replay. The toolbar
    /// remains available across tabs. Only one player page and one trigger
    /// detail page can be enabled at a time.
    pub(crate) fn group_enabled(&self, group: u32) -> bool {
        use crate::screens::editor_players::PlayerPage;
        use crate::screens::editor_tscreen::EE_SCREENS_SETS_GROUPS;
        match group {
            0 => true,
            4 | 5 | 8 => {
                let page = match self.player_page {
                    PlayerPage::Tech => 5,
                    PlayerPage::Options => 8,
                    _ => 4,
                };
                self.entity_group_enabled && self.entity_group == 4 && page == group
            }
            9..=13 => {
                self.trigger_screen_enabled
                    && self.trigger_screen.and_then(|index| EE_SCREENS_SETS_GROUPS.get(index)).copied()
                        == Some(group as i32)
            }
            14 => self.entity_group_enabled && self.entity_group == group && !self.ui_hidden,
            _ => group < EDITOR_GROUP_COUNT && self.entity_group_enabled && self.entity_group == group,
        }
    }

    pub(super) fn enable_group(&mut self, flag: u32) {
        self.entity_group_enabled = true;
        self.entity_group = flag;
    }

    /// Read the original form's numbered state slots for callers outside the model.
    pub(super) fn slot(&self, slot: u32) -> usize {
        match slot {
            EE_SCREENS_SEFM_CURRENT_TAB => self.current_tab,
            EE_SCREENS_SEFM_ENTITY_GROUP => self.entity_group as usize,
            EE_SCREENS_SEFM_NUM_CARGO_UNITS => self.cargo_units as usize,
            EE_SCREENS_SEFM_ENTITY_GROUP_ENABLED => self.entity_group_enabled as usize,
            EE_SCREENS_SEFM_B2B1 => self.b2b1 as usize,
            EE_SCREENS_SEFM_B2B2 => self.b2b2 as usize,
            EE_SCREENS_SEFM_SWITCHING => self.switching as usize,
            EE_SCREENS_SEFM_SUSPENDED => self.suspended as usize,
            EE_SCREENS_SEFM_UI_HIDDEN => self.ui_hidden as usize,
            EE_SCREENS_SEFM_WAS_UI_HIDDEN => self.was_ui_hidden as usize,
            EE_SCREENS_SEFM_EXIT_AFTER_SAVE => self.exit_after_save as usize,
            EE_SCREENS_SEFM_SAVED_VIEW..EE_SCREENS_SEFM_PANEL => {
                self.saved_view[(slot - EE_SCREENS_SEFM_SAVED_VIEW) as usize].to_bits() as usize
            }
            EE_SCREENS_SEFM_PANEL.. => {
                self.panel.get((slot - EE_SCREENS_SEFM_PANEL) as usize).map_or(0, |v| v.to_bits() as usize)
            }
            _ => 0,
        }
    }

    pub(super) fn set_slot(&mut self, slot: u32, value: usize) {
        match slot {
            EE_SCREENS_SEFM_CURRENT_TAB => self.current_tab = value,
            EE_SCREENS_SEFM_ENTITY_GROUP => self.entity_group = value as u32,
            EE_SCREENS_SEFM_NUM_CARGO_UNITS => self.cargo_units = value as isize,
            EE_SCREENS_SEFM_ENTITY_GROUP_ENABLED => self.entity_group_enabled = value != 0,
            EE_SCREENS_SEFM_B2B1 => self.b2b1 = value != 0,
            EE_SCREENS_SEFM_B2B2 => self.b2b2 = value != 0,
            EE_SCREENS_SEFM_SWITCHING => self.switching = value != 0,
            EE_SCREENS_SEFM_SUSPENDED => self.suspended = value != 0,
            EE_SCREENS_SEFM_UI_HIDDEN => self.ui_hidden = value != 0,
            EE_SCREENS_SEFM_WAS_UI_HIDDEN => self.was_ui_hidden = value != 0,
            EE_SCREENS_SEFM_EXIT_AFTER_SAVE => self.exit_after_save = value != 0,
            EE_SCREENS_SEFM_SAVED_VIEW..EE_SCREENS_SEFM_PANEL => {
                self.saved_view[(slot - EE_SCREENS_SEFM_SAVED_VIEW) as usize] = f32::from_bits(value as u32);
            }
            EE_SCREENS_SEFM_PANEL.. => {
                if let Some(v) = self.panel.get_mut((slot - EE_SCREENS_SEFM_PANEL) as usize) {
                    *v = f32::from_bits(value as u32);
                }
            }
            _ => {}
        }
    }
}

/// Tooltips keep their fitted size while hidden. Only the next hover starts a new timer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EditorHelp {
    pub pointer: [i32; 2],
    pub(super) resource: Option<i64>,
    pub(super) effect_control: Option<u32>,
    pub text: String,
    pub lines: Vec<String>,
    pub rect: [i32; 4],
    pub visible: bool,
    due: Option<u64>,
}

impl Default for EditorHelp {
    fn default() -> Self {
        Self {
            pointer: [0; 2],
            resource: None,
            effect_control: None,
            text: String::new(),
            lines: Vec::new(),
            rect: [0, 0, ee_base::plat_ui::label_fit::TEXT_LABEL_MARGIN as i32, 0],
            visible: false,
            due: None,
        }
    }
}

impl EditorHelp {
    pub(crate) fn hover(&mut self, bytes: &[u8], delay_ms: u32, now: u64) {
        if bytes.is_empty() {
            self.visible = false;
            self.due = None;
            return;
        }
        if delay_ms != 0 || self.due.is_none() {
            self.due = Some(now.saturating_add(delay_ms.into()));
            self.visible = false;
        }
        let text = String::from_utf8_lossy(bytes);
        if self.text != text {
            self.text = text.into_owned();
            self.lines.clear();
            self.visible = false;
        }
    }

    pub(crate) fn ready(&self, now: u64) -> bool {
        self.due.is_some_and(|due| now >= due)
    }
}

#[test]
fn tooltip_refresh_retains_deadline_and_a_new_control_restarts_it() {
    let mut help = EditorHelp::default();
    help.hover(b"Change", 600, 100);
    help.hover(b"Changed", 0, 350);
    assert!(!help.ready(699));
    assert!(help.ready(700));
    help.visible = true;
    help.hover(b"Changed", 600, 710);
    assert!(!help.visible);
    assert!(!help.ready(1309));
    assert!(help.ready(1310));
    help.hover(b"", 0, 1320);
    assert!(!help.ready(u64::MAX));
    assert_eq!(help.text, "Changed");
}

impl EditorModel {
    pub(crate) fn player_slider(
        &mut self,
        id: u32,
    ) -> Option<&mut crate::screens::editor_players::options::PlayerSlider> {
        if let Some(row) = crate::screens::editor_players::citizens_row(id) {
            Some(&mut self.player_checks[row].citizens)
        } else {
            self.game_options.slider(id)
        }
    }
}
