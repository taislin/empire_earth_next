//! The editors' actions (lane P3-5): the scenario editor (its main shell, sub-dialogs and triggers) and the
//! campaign editor.

use super::ScreenAction;
use crate::iced_ui::{campaign_editor, editor_subscreens, editor_triggers, scenario_editor};

/// An editor's action, run by `bridge::editor::run_editor_action` (the scenario editor's) or
/// `bridge::campaign_editor::dispatch_campaign_editor_action` on the sender's form.
#[derive(Debug, PartialEq)]
pub(crate) enum EditorAction {
    ScenarioEditor(scenario_editor::Action),
    EditorSubscreens(editor_subscreens::Action),
    EditorTriggers(editor_triggers::Action),
    CampaignEditor(campaign_editor::Action),
}

impl EditorAction {
    pub(super) fn plays_click_sound(&self) -> bool {
        false
    }
}

pub(crate) fn scenario_editor(
    screen: &mut scenario_editor::ScenarioEditorScreen,
    message: scenario_editor::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(EditorAction::ScenarioEditor))
}

pub(crate) fn editor_subscreens(
    screen: &mut editor_subscreens::EditorSubscreensScreen,
    message: editor_subscreens::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(EditorAction::EditorSubscreens))
}

pub(crate) fn editor_triggers(
    screen: &mut editor_triggers::EditorTriggersScreen,
    message: editor_triggers::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(EditorAction::EditorTriggers))
}

pub(crate) fn campaign_editor(
    screen: &mut campaign_editor::CampaignEditorScreen,
    message: campaign_editor::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(EditorAction::CampaignEditor))
}
