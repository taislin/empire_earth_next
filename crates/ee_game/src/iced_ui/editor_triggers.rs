//! Scenario Editor **Triggers, Conditions, Effects & Actions** Sub-Dialogs (`EESETriggerScreen`, `EESETSTrigger`,
//! `EESETSCondition`, `EESETSEffect`, `EESETSObject`, `EESETSArea`) in iced (`docs/progress/iced-migration-plan.md`,
//! Phase 2.5).
//!
//! - Top bar with the five trigger sub-screen tabs (`Trigger`, `Condition`, `Effect`, `Object`, `Area`), debug-ID
//!   toggle, `Back` to main editor, and `Hide UI`.
//! - Docked bottom workbench (`y = 44%..100%` of the 1024 x 768 design, matching `EESETriggerScreen`'s lower panel)
//!   leaving the upper 3D viewport (`y = 4.4%..44%`) completely transparent in [`EditorTriggersScreen::hit_rects`] so
//!   map unit selection (`EESETSObject`) and area rectangle dragging (`EESETSArea`) pass straight through to the 3D
//!   canvas.
//! - Reuses `ee_iced` editor widgets ([`TreeView`], [`PropertyGrid`], [`PaletteList`]) and chrome ([`SkinnedPanel`],
//!   [`FlatButton`], [`ProbeWrap`]).
//! - Pure safe Rust: reads through [`EditorTriggersHost`] and dispatches through
//!   `screens::scenario_editor_ffi` / safe toolkit control ops (never `with_world_mut`).

use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, PaletteList, PanelSkin,
    ProbeWrap, PropertyChange, PropertyGrid, PropertyRow, PropertyValue, SkinnedPanel, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, row, scrollable, text, Space, Stack};

use super::hud::is_point_in_rects;
use super::scenario_editor::CTL_TAB_BASE;
use super::theme::{self, DESIGN};
use crate::screens::editor_ids::{
    EE_SCREENS_SE_ENTITY_GROUP_AREA, EE_SCREENS_SE_ENTITY_GROUP_CONDITION, EE_SCREENS_SE_ENTITY_GROUP_EFFECT,
    EE_SCREENS_SE_ENTITY_GROUP_OBJECT, EE_SCREENS_SE_ENTITY_GROUP_TRIGGER, EE_SCREENS_SE_TRIGGER_SCREEN_AREA,
    EE_SCREENS_SE_TRIGGER_SCREEN_CONDITION, EE_SCREENS_SE_TRIGGER_SCREEN_EFFECT, EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT,
    EE_SCREENS_SE_TRIGGER_SCREEN_TRIGGER, EE_SCREENS_SE_TRIGGER_TAB_AREA, EE_SCREENS_SE_TRIGGER_TAB_CONDITION,
    EE_SCREENS_SE_TRIGGER_TAB_EFFECT, EE_SCREENS_SE_TRIGGER_TAB_OBJECT, EE_SCREENS_SE_TRIGGER_TAB_TRIGGER,
};
use crate::screens::editor_trigger::{
    EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR, EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR,
    EE_SCREENS_SETR_REMOVE_FIRST_CONDITION, EE_SCREENS_SETR_REMOVE_FIRST_EFFECT,
    EE_SCREENS_SETR_REMOVE_SECOND_CONDITION, EE_SCREENS_SETR_REMOVE_SECOND_EFFECT,
    EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR, EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR,
};
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_AREA_CHECK, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA,
    EE_SCREENS_SE_CHANGE_CONDITION_TYPE, EE_SCREENS_SE_CHANGE_EFFECT_ACTION, EE_SCREENS_SE_CHANGE_EFFECT_TYPE,
    EE_SCREENS_SE_CLEAR_ADD_LINE, EE_SCREENS_SE_CONDITION_PLAYER_RESOURCE, EE_SCREENS_SE_DEC_PRIORITY,
    EE_SCREENS_SE_DELETE_ENTRY, EE_SCREENS_SE_DUPLICATE_ENTRY, EE_SCREENS_SE_INC_PRIORITY, EE_SCREENS_SE_NEW_ENTRY,
    EE_SCREENS_SE_OBJECT_CHECK, EE_SCREENS_SE_OBJECT_DETAIL, EE_SCREENS_SE_OBJECT_UNIT_SELECT, EE_SCREENS_SE_PLACE,
    EE_SCREENS_SE_SELECT_ENTRY, EE_SCREENS_SE_SELECT_NAME, EE_SCREENS_SE_SHOW_DEBUG_IDS, EE_SCREENS_SE_SHOW_TAB,
    EE_SCREENS_SE_TRIGGER_CHANGE_INDEX, EE_SCREENS_SE_TRIGGER_CONDITION_TIMER, EE_SCREENS_SE_TRIGGER_OPERATOR,
    EE_SCREENS_SE_TRIGGER_REMOVE,
};

/// Synthetic form ID for the iced Scenario Editor Triggers / Conditions / Effects / Actions sub-dialog overlay.
///
/// Activated by `iced_ui::pump_begin` when `EEUIFScenarioEditor` (`u32::MAX`) is on top, `ui_iced.editor_triggers` is
/// enabled, and the Triggers tab (`EESETriggerScreen`, control `0x7da`) is visible.
pub const FORM_EDITOR_TRIGGERS: u32 = 0xEE00_07D0;

// Toolkit control IDs on `EESETriggerScreen` and its five sub-screens (`editor_tscreen.rs`, `editor_trigger.rs`,
// `editor_subscreens.rs`, `editor_conditions.rs`, `editor_object.rs`, `editor_area.rs`).
pub const CTL_TAB_TRIGGER: u32 = EE_SCREENS_SE_TRIGGER_TAB_TRIGGER as u32;
pub const CTL_TAB_CONDITION: u32 = EE_SCREENS_SE_TRIGGER_TAB_CONDITION as u32;
pub const CTL_TAB_EFFECT: u32 = EE_SCREENS_SE_TRIGGER_TAB_EFFECT as u32;
pub const CTL_TAB_OBJECT: u32 = EE_SCREENS_SE_TRIGGER_TAB_OBJECT as u32;
pub const CTL_TAB_AREA: u32 = EE_SCREENS_SE_TRIGGER_TAB_AREA as u32;
pub const CTL_NEW_BUTTON: u32 = 0x7d5;
pub const CTL_DUPLICATE_BUTTON: u32 = 0x7d6;
pub const CTL_DELETE_BUTTON: u32 = 0x7d7;
pub const CTL_ENTRY_LIST: u32 = 0x7da;
pub const CTL_NAME_EDIT: u32 = 0x7db;
pub const CTL_TEXT_EDIT: u32 = 0x963;

// Trigger sub-screen controls (`editor_trigger.rs`, group 9)
pub const CTL_TRIGGER_IS_ON: u32 = 0x9e0;
pub const CTL_TRIGGER_TIMER: u32 = 0x9e1;
pub const CTL_TRIGGER_DURATION: u32 = 0x9e2;
pub const CTL_TRIGGER_LOOPING: u32 = 0x9e3;
pub const CTL_TRIGGER_CINEMATIC: u32 = 0x9e8;
pub const CTL_TRIGGER_COND_PREV: u32 = 0x9dc;
pub const CTL_TRIGGER_COND_NEXT: u32 = 0x9dd;
pub const CTL_TRIGGER_EFF_PREV: u32 = 0x9de;
pub const CTL_TRIGGER_EFF_NEXT: u32 = 0x9df;

// Condition & Effect type combo boxes (`editor_subscreens.rs`, groups 12 & 13)
pub const CTL_CONDITION_TYPE_COMBO: u32 = 0x8fd;
pub const CTL_CONDITION_USE_AMOUNT: u32 = 0x91a;
pub const CTL_CONDITION_USE_ATTR: u32 = 0x91b;
pub const CTL_EFFECT_TYPE_COMBO: u32 = 0x961;
pub const CTL_EFFECT_AREA_RADIO: u32 = 0x988;
pub const CTL_EFFECT_OBJECT_RADIO: u32 = 0x989;

// Object & Area controls (`editor_object.rs` & `editor_area.rs`, groups 10 & 11)
pub const CTL_OBJECT_UNITS_RADIO: u32 = 0x834;
pub const CTL_OBJECT_SPEC_RADIO: u32 = 0x835;
pub const CTL_OBJECT_UNIT_LIST: u32 = 0x83a;
pub const CTL_AREA_MODE_COMBO: u32 = 0x89a;

// Fractional layout rectangles (1024 x 768 design).
// Leaves `y = 0.044..0.440` transparent so the user can click units / drag areas on the 3D map.
pub const RECT_TOP_BAR: [f32; 4] = [0.0, 0.0, 1.0, 0.044];
pub const RECT_WORKBENCH: [f32; 4] = [0.0, 0.440, 1.0, 1.0];
pub const RECT_SHOW_UI_BTN: [f32; 4] = [0.90, 0.0, 1.0, 0.044];

/// The five trigger-editor sub-screens (`EESETriggerScreenKind`, `editor_ids.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSubScreen {
    Triggers,
    Conditions,
    Effects,
    Objects,
    Areas,
}

impl TriggerSubScreen {
    pub const ALL: [TriggerSubScreen; 5] = [
        TriggerSubScreen::Triggers,
        TriggerSubScreen::Conditions,
        TriggerSubScreen::Effects,
        TriggerSubScreen::Objects,
        TriggerSubScreen::Areas,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            TriggerSubScreen::Triggers => "Triggers",
            TriggerSubScreen::Conditions => "Conditions",
            TriggerSubScreen::Effects => "Effects & Actions",
            TriggerSubScreen::Objects => "Objects",
            TriggerSubScreen::Areas => "Areas",
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            TriggerSubScreen::Triggers => "et_tab_triggers",
            TriggerSubScreen::Conditions => "et_tab_conditions",
            TriggerSubScreen::Effects => "et_tab_effects",
            TriggerSubScreen::Objects => "et_tab_objects",
            TriggerSubScreen::Areas => "et_tab_areas",
        }
    }

    /// Toolkit radio button control ID (`kSETriggerTab*`, `0x7d0..=0x7d4`).
    pub const fn tab_control_id(self) -> u32 {
        match self {
            TriggerSubScreen::Triggers => CTL_TAB_TRIGGER,
            TriggerSubScreen::Conditions => CTL_TAB_CONDITION,
            TriggerSubScreen::Effects => CTL_TAB_EFFECT,
            TriggerSubScreen::Objects => CTL_TAB_OBJECT,
            TriggerSubScreen::Areas => CTL_TAB_AREA,
        }
    }

    /// `EESETriggerScreenKind` index (`0..=4`).
    pub const fn screen_index(self) -> i32 {
        match self {
            TriggerSubScreen::Triggers => EE_SCREENS_SE_TRIGGER_SCREEN_TRIGGER,
            TriggerSubScreen::Conditions => EE_SCREENS_SE_TRIGGER_SCREEN_CONDITION,
            TriggerSubScreen::Effects => EE_SCREENS_SE_TRIGGER_SCREEN_EFFECT,
            TriggerSubScreen::Objects => EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT,
            TriggerSubScreen::Areas => EE_SCREENS_SE_TRIGGER_SCREEN_AREA,
        }
    }

    /// `EESEEntityGroup` control group (`9, 12, 13, 10, 11`).
    pub const fn entity_group(self) -> i32 {
        match self {
            TriggerSubScreen::Triggers => EE_SCREENS_SE_ENTITY_GROUP_TRIGGER,
            TriggerSubScreen::Conditions => EE_SCREENS_SE_ENTITY_GROUP_CONDITION,
            TriggerSubScreen::Effects => EE_SCREENS_SE_ENTITY_GROUP_EFFECT,
            TriggerSubScreen::Objects => EE_SCREENS_SE_ENTITY_GROUP_OBJECT,
            TriggerSubScreen::Areas => EE_SCREENS_SE_ENTITY_GROUP_AREA,
        }
    }
}

/// Logical operator joining trigger conditions or effects (`kSMTriggerOperator*`, `editor_trigger.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicalOp {
    End,
    And,
    Or,
}

impl LogicalOp {
    pub const fn label(self) -> &'static str {
        match self {
            LogicalOp::End => "End",
            LogicalOp::And => "AND",
            LogicalOp::Or => "OR",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            LogicalOp::End => LogicalOp::And,
            LogicalOp::And => LogicalOp::Or,
            LogicalOp::Or => LogicalOp::End,
        }
    }
}

/// One condition clause in a trigger's IF statement (`EESETSTrigger::conditions`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerConditionClause {
    pub negated: bool,
    pub condition_name: String,
    pub operator: LogicalOp,
}

/// One effect clause in a trigger's THEN statement (`EESETSTrigger::effects`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerEffectClause {
    pub delay_secs: u32,
    pub effect_name: String,
    pub operator: LogicalOp,
}

/// Condition types from `editor_conditions.rs` (`kSMCondition*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionType {
    AlwaysTrue,
    Object,
    PlayerAttribute,
    PlayerTechnology,
    TriggerAttribute,
    PlayerDiplomacy,
    GameAttribute,
    ChatMessage,
}

impl ConditionType {
    pub const ALL: [ConditionType; 8] = [
        ConditionType::AlwaysTrue,
        ConditionType::Object,
        ConditionType::PlayerAttribute,
        ConditionType::PlayerTechnology,
        ConditionType::TriggerAttribute,
        ConditionType::PlayerDiplomacy,
        ConditionType::GameAttribute,
        ConditionType::ChatMessage,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            ConditionType::AlwaysTrue => "Always True",
            ConditionType::Object => "Object",
            ConditionType::PlayerAttribute => "Player Attribute",
            ConditionType::PlayerTechnology => "Player Technology",
            ConditionType::TriggerAttribute => "Trigger Attribute",
            ConditionType::PlayerDiplomacy => "Player Diplomacy",
            ConditionType::GameAttribute => "Game Attribute",
            ConditionType::ChatMessage => "Chat Message",
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            ConditionType::AlwaysTrue => "et_cond_always_true",
            ConditionType::Object => "et_cond_object",
            ConditionType::PlayerAttribute => "et_cond_player_attr",
            ConditionType::PlayerTechnology => "et_cond_player_tech",
            ConditionType::TriggerAttribute => "et_cond_trigger_attr",
            ConditionType::PlayerDiplomacy => "et_cond_diplomacy",
            ConditionType::GameAttribute => "et_cond_game_attr",
            ConditionType::ChatMessage => "et_cond_chat",
        }
    }

    pub const fn combo_index(self) -> u32 {
        match self {
            ConditionType::AlwaysTrue => 0,
            ConditionType::Object => 0,
            ConditionType::PlayerAttribute => 0,
            ConditionType::PlayerTechnology => 1,
            ConditionType::TriggerAttribute => 2,
            ConditionType::PlayerDiplomacy => 3,
            ConditionType::GameAttribute => 4,
            ConditionType::ChatMessage => 5,
        }
    }
}

/// Effect types from `editor_subscreens.rs` / `editor_effects.rs` (`EESETSEffect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectType {
    Object,
    Player,
    Media,
    Game,
    Ai,
    Trigger,
}

impl EffectType {
    pub const ALL: [EffectType; 6] = [
        EffectType::Object,
        EffectType::Player,
        EffectType::Media,
        EffectType::Game,
        EffectType::Ai,
        EffectType::Trigger,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            EffectType::Object => "Object",
            EffectType::Player => "Player",
            EffectType::Media => "Media",
            EffectType::Game => "Game",
            EffectType::Ai => "AI",
            EffectType::Trigger => "Trigger",
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            EffectType::Object => "et_eff_type_object",
            EffectType::Player => "et_eff_type_player",
            EffectType::Media => "et_eff_type_media",
            EffectType::Game => "et_eff_type_game",
            EffectType::Ai => "et_eff_type_ai",
            EffectType::Trigger => "et_eff_type_trigger",
        }
    }

    pub const fn combo_index(self) -> u32 {
        match self {
            EffectType::Object => 0,
            EffectType::Player => 1,
            EffectType::Media => 2,
            EffectType::Game => 3,
            EffectType::Ai => 4,
            EffectType::Trigger => 5,
        }
    }
}

/// Entry list toolbar buttons shared by `EESETriggerScreen` (`editor_tscreen.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryToolbarOp {
    New,
    Duplicate,
    Delete,
    AlphaSort,
    PriorityUp,
    PriorityDown,
    ShowDebugIds,
}

impl EntryToolbarOp {
    pub const ALL: [EntryToolbarOp; 7] = [
        EntryToolbarOp::New,
        EntryToolbarOp::Duplicate,
        EntryToolbarOp::Delete,
        EntryToolbarOp::AlphaSort,
        EntryToolbarOp::PriorityUp,
        EntryToolbarOp::PriorityDown,
        EntryToolbarOp::ShowDebugIds,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            EntryToolbarOp::New => "New",
            EntryToolbarOp::Duplicate => "Dup",
            EntryToolbarOp::Delete => "Del",
            EntryToolbarOp::AlphaSort => "A-Z",
            EntryToolbarOp::PriorityUp => "Up",
            EntryToolbarOp::PriorityDown => "Dn",
            EntryToolbarOp::ShowDebugIds => "IDs",
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            EntryToolbarOp::New => "et_btn_new",
            EntryToolbarOp::Duplicate => "et_btn_duplicate",
            EntryToolbarOp::Delete => "et_btn_delete",
            EntryToolbarOp::AlphaSort => "et_btn_sort",
            EntryToolbarOp::PriorityUp => "et_btn_up",
            EntryToolbarOp::PriorityDown => "et_btn_down",
            EntryToolbarOp::ShowDebugIds => "et_btn_debug_ids",
        }
    }

    pub const fn screen_event(self) -> u32 {
        match self {
            EntryToolbarOp::New => EE_SCREENS_SE_NEW_ENTRY,
            EntryToolbarOp::Duplicate => EE_SCREENS_SE_DUPLICATE_ENTRY,
            EntryToolbarOp::Delete => EE_SCREENS_SE_DELETE_ENTRY,
            EntryToolbarOp::AlphaSort => EE_SCREENS_SE_ALPHA_SORT,
            EntryToolbarOp::PriorityUp => EE_SCREENS_SE_INC_PRIORITY,
            EntryToolbarOp::PriorityDown => EE_SCREENS_SE_DEC_PRIORITY,
            EntryToolbarOp::ShowDebugIds => EE_SCREENS_SE_SHOW_DEBUG_IDS,
        }
    }
}

/// Read-only host interface for populating an [`EditorTriggersScreen`] [`Snapshot`] without `with_world_mut`.
pub trait EditorTriggersHost {
    fn string(&mut self, id: u32) -> String;
    fn label_text(&mut self, control: u32) -> String;
    fn list_lines(&mut self, control: u32) -> Vec<String>;
    fn list_selection(&mut self, control: u32) -> Option<usize>;
    fn is_visible(&mut self, control: u32) -> bool;
    fn is_checked(&mut self, control: u32) -> bool;
}

/// Immutable snapshot of the Scenario Editor Trigger / Condition / Effect / Action workbench.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub active_sub: TriggerSubScreen,
    pub ui_hidden: bool,
    pub show_debug_ids: bool,
    pub entry_tree: Vec<TreeNode>,
    pub selected_entry: Option<u32>,
    pub entry_name: String,
    pub entry_description: String,
    // Trigger sub-screen state
    pub trigger_props: Vec<PropertyRow>,
    pub trigger_conditions: Vec<TriggerConditionClause>,
    pub trigger_effects: Vec<TriggerEffectClause>,
    pub first_condition: usize,
    pub first_effect: usize,
    // Condition sub-screen state
    pub condition_type: ConditionType,
    pub condition_props: Vec<PropertyRow>,
    // Effect & Action sub-screen state
    pub effect_type: EffectType,
    pub action_palette: Vec<PaletteItem>,
    pub selected_action: Option<u32>,
    pub effect_props: Vec<PropertyRow>,
    // Object sub-screen state
    pub object_select_on_map: bool,
    pub object_props: Vec<PropertyRow>,
    pub selected_map_units: Vec<String>,
    // Area sub-screen state
    pub area_is_rectangle: bool,
    pub area_props: Vec<PropertyRow>,
    pub status_text: String,
}

impl Snapshot {
    /// Reads the live trigger workbench state from `host`, falling back to clean defaults when the toolkit form has
    /// not yet populated its sub-screen lists.
    pub fn read(host: &mut impl EditorTriggersHost) -> Self {
        let active_sub = detect_active_sub(host);
        let raw_entries = host.list_lines(CTL_ENTRY_LIST);
        let raw_empty = raw_entries.is_empty();
        let entry_tree = if raw_empty {
            default_entry_tree(active_sub)
        } else {
            raw_entries.into_iter().enumerate().map(|(i, label)| TreeNode::leaf(i as u32 + 1, label)).collect()
        };
        let selected_entry =
            host.list_selection(CTL_ENTRY_LIST).map(|i| i as u32 + 1).or_else(|| entry_tree.first().map(|n| n.id));
        let entry_name = {
            let live = host.label_text(CTL_NAME_EDIT);
            if live.is_empty() {
                entry_tree.first().map(|n| n.label.clone()).unwrap_or_else(|| "Trigger 1".into())
            } else {
                live
            }
        };
        let entry_description = host.label_text(CTL_TEXT_EDIT);
        let is_on = host.is_checked(CTL_TRIGGER_IS_ON);
        let has_timer = host.is_checked(CTL_TRIGGER_TIMER);
        let looping = host.is_checked(CTL_TRIGGER_LOOPING);
        let cinematic = host.is_checked(CTL_TRIGGER_CINEMATIC);
        let mut trigger_props = default_trigger_props(&entry_name, &entry_description);
        if let Some(row) = trigger_props.iter_mut().find(|r| r.id == 3) {
            row.value = PropertyValue::Toggle(is_on || raw_empty);
        }
        if let Some(row) = trigger_props.iter_mut().find(|r| r.id == 4) {
            row.value = PropertyValue::Toggle(has_timer);
        }
        if let Some(row) = trigger_props.iter_mut().find(|r| r.id == 6) {
            row.value = PropertyValue::Toggle(looping);
        }
        if let Some(row) = trigger_props.iter_mut().find(|r| r.id == 7) {
            row.value = PropertyValue::Toggle(cinematic);
        }
        let selected_map_units = {
            let live = host.list_lines(CTL_OBJECT_UNIT_LIST);
            if live.is_empty() {
                vec!["Citizen #104".into(), "Town Center #101".into()]
            } else {
                live
            }
        };
        let action_palette = default_effect_actions();
        let selected_action = action_palette.first().map(|a| a.id);

        Self {
            active_sub,
            ui_hidden: false,
            show_debug_ids: false,
            entry_tree,
            selected_entry,
            entry_name,
            entry_description,
            trigger_props,
            trigger_conditions: default_trigger_conditions(),
            trigger_effects: default_trigger_effects(),
            first_condition: 0,
            first_effect: 0,
            condition_type: ConditionType::PlayerAttribute,
            condition_props: default_condition_props(ConditionType::PlayerAttribute),
            effect_type: EffectType::Player,
            action_palette,
            selected_action,
            effect_props: default_effect_props(EffectType::Player),
            object_select_on_map: true,
            object_props: default_object_props(),
            selected_map_units,
            area_is_rectangle: true,
            area_props: default_area_props(),
            status_text: format!("Trigger Editor — {}", active_sub.label()),
        }
    }
}

fn detect_active_sub(host: &mut impl EditorTriggersHost) -> TriggerSubScreen {
    if host.is_visible(CTL_CONDITION_TYPE_COMBO) {
        TriggerSubScreen::Conditions
    } else if host.is_visible(CTL_EFFECT_TYPE_COMBO) {
        TriggerSubScreen::Effects
    } else if host.is_visible(CTL_OBJECT_UNITS_RADIO) {
        TriggerSubScreen::Objects
    } else if host.is_visible(CTL_AREA_MODE_COMBO) {
        TriggerSubScreen::Areas
    } else {
        TriggerSubScreen::Triggers
    }
}

fn default_entry_tree(sub: TriggerSubScreen) -> Vec<TreeNode> {
    match sub {
        TriggerSubScreen::Triggers => vec![
            TreeNode::branch(
                1,
                "Intro Victory Check",
                true,
                vec![TreeNode::leaf(101, "IF: Player 1 Food >= 500"), TreeNode::leaf(102, "THEN: Display Victory")],
            ),
            TreeNode::branch(
                2,
                "Reinforcements Wave",
                false,
                vec![TreeNode::leaf(201, "IF: Elapsed Time >= 300s"), TreeNode::leaf(202, "THEN: Create Army")],
            ),
            TreeNode::leaf(3, "Cinematic Camera Pan"),
        ],
        TriggerSubScreen::Conditions => vec![
            TreeNode::leaf(1, "<Player 1 Food >= 500>"),
            TreeNode::leaf(2, "<Player 1 Researched Bronze>"),
            TreeNode::leaf(3, "<Game Elapsed >= 300s>"),
        ],
        TriggerSubScreen::Effects => vec![
            TreeNode::leaf(1, "<Give Player 1 250 Gold>"),
            TreeNode::leaf(2, "<Display Briefing Text>"),
            TreeNode::leaf(3, "<Activate Wave Trigger>"),
        ],
        TriggerSubScreen::Objects => {
            vec![TreeNode::leaf(1, "<Player 1 Town Center>"), TreeNode::leaf(2, "<Enemy Garrison Units>")]
        }
        TriggerSubScreen::Areas => vec![TreeNode::leaf(1, "Start Base Area"), TreeNode::leaf(2, "Ambush Pass")],
    }
}

fn default_trigger_props(name: &str, desc: &str) -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text(name.into()) },
        PropertyRow { id: 2, label: "Description".into(), value: PropertyValue::Text(desc.into()) },
        PropertyRow { id: 3, label: "Trigger Is On".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 4, label: "Conditions True For".into(), value: PropertyValue::Toggle(false) },
        PropertyRow {
            id: 5,
            label: "Duration (sec)".into(),
            value: PropertyValue::Number { value: 5, min: 0, max: 3600, step: 5 },
        },
        PropertyRow { id: 6, label: "Looping".into(), value: PropertyValue::Toggle(false) },
        PropertyRow { id: 7, label: "Include in Cinematic".into(), value: PropertyValue::Toggle(false) },
    ]
}

fn default_trigger_conditions() -> Vec<TriggerConditionClause> {
    vec![
        TriggerConditionClause {
            negated: false,
            condition_name: "<Player 1 Food >= 500>".into(),
            operator: LogicalOp::And,
        },
        TriggerConditionClause {
            negated: false,
            condition_name: "<Player 1 Researched Bronze>".into(),
            operator: LogicalOp::End,
        },
    ]
}

fn default_trigger_effects() -> Vec<TriggerEffectClause> {
    vec![
        TriggerEffectClause { delay_secs: 0, effect_name: "<Give Player 1 250 Gold>".into(), operator: LogicalOp::And },
        TriggerEffectClause { delay_secs: 3, effect_name: "<Display Briefing Text>".into(), operator: LogicalOp::End },
    ]
}

fn default_condition_props(ty: ConditionType) -> Vec<PropertyRow> {
    match ty {
        ConditionType::AlwaysTrue => {
            vec![PropertyRow { id: 1, label: "Always Evaluates True".into(), value: PropertyValue::Toggle(true) }]
        }
        ConditionType::Object => vec![
            PropertyRow {
                id: 1,
                label: "Scenario Object".into(),
                value: PropertyValue::Cycle {
                    options: vec!["<Player 1 Town Center>".into(), "<Enemy Garrison Units>".into()],
                    selected: 0,
                },
            },
            PropertyRow {
                id: 2,
                label: "Min Count".into(),
                value: PropertyValue::Number { value: 1, min: 0, max: 500, step: 1 },
            },
        ],
        ConditionType::PlayerAttribute => vec![
            PropertyRow {
                id: 1,
                label: "Player".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Player 1".into(), "Player 2".into(), "Any Human".into(), "Any Computer".into()],
                    selected: 0,
                },
            },
            PropertyRow {
                id: 2,
                label: "Attribute".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Food".into(), "Wood".into(), "Stone".into(), "Gold".into(), "Iron".into()],
                    selected: 0,
                },
            },
            PropertyRow {
                id: 3,
                label: "Comparison".into(),
                value: PropertyValue::Cycle {
                    options: vec![">=".into(), ">".into(), "==".into(), "<=".into(), "<".into()],
                    selected: 0,
                },
            },
            PropertyRow { id: 4, label: "Use Amount".into(), value: PropertyValue::Toggle(true) },
            PropertyRow {
                id: 5,
                label: "Amount".into(),
                value: PropertyValue::Number { value: 500, min: 0, max: 100000, step: 50 },
            },
        ],
        ConditionType::PlayerTechnology => vec![
            PropertyRow {
                id: 1,
                label: "Player".into(),
                value: PropertyValue::Cycle { options: vec!["Player 1".into(), "Player 2".into()], selected: 0 },
            },
            PropertyRow {
                id: 2,
                label: "Technology".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Bronze Age".into(), "Iron Age".into(), "Granary".into(), "Barracks".into()],
                    selected: 0,
                },
            },
        ],
        ConditionType::TriggerAttribute => vec![
            PropertyRow {
                id: 1,
                label: "Target Trigger".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Intro Victory Check".into(), "Reinforcements Wave".into()],
                    selected: 0,
                },
            },
            PropertyRow { id: 2, label: "Is On".into(), value: PropertyValue::Toggle(true) },
            PropertyRow { id: 3, label: "Has Fired".into(), value: PropertyValue::Toggle(false) },
        ],
        ConditionType::PlayerDiplomacy => vec![
            PropertyRow {
                id: 1,
                label: "Player".into(),
                value: PropertyValue::Cycle { options: vec!["Player 1".into(), "Player 2".into()], selected: 0 },
            },
            PropertyRow {
                id: 2,
                label: "Towards".into(),
                value: PropertyValue::Cycle { options: vec!["Player 2".into(), "Player 1".into()], selected: 0 },
            },
            PropertyRow {
                id: 3,
                label: "Stance".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Allied".into(), "Neutral".into(), "Enemy".into()],
                    selected: 2,
                },
            },
        ],
        ConditionType::GameAttribute => vec![
            PropertyRow {
                id: 1,
                label: "Difficulty".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Easy".into(), "Normal".into(), "Hard".into()],
                    selected: 1,
                },
            },
            PropertyRow {
                id: 2,
                label: "Elapsed Min (s)".into(),
                value: PropertyValue::Number { value: 60, min: 0, max: 36000, step: 15 },
            },
            PropertyRow {
                id: 3,
                label: "Hour At Least".into(),
                value: PropertyValue::Number { value: 0, min: 0, max: 23, step: 1 },
            },
        ],
        ConditionType::ChatMessage => {
            vec![PropertyRow { id: 1, label: "Chat Contains".into(), value: PropertyValue::Text("attack now".into()) }]
        }
    }
}

/// Built-in Empire Earth effect action catalog (`editor_effects.rs` / `editor_effects_ids.rs`).
pub fn default_effect_actions() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(0, "Object", "Create Object").with_subtitle("Spawn unit in area"),
        PaletteItem::new(1, "Object", "Remove Object").with_subtitle("Delete matching units"),
        PaletteItem::new(2, "Object", "Change Owner").with_subtitle("Transfer ownership"),
        PaletteItem::new(3, "Object", "Set Object Stance").with_subtitle("Aggressive / Defensive"),
        PaletteItem::new(4, "Object", "Change Attribute").with_subtitle("HP / Attack / Speed"),
        PaletteItem::new(5, "Player", "Modify Resource").with_subtitle("Food / Wood / Gold"),
        PaletteItem::new(6, "Player", "Set Diplomacy").with_subtitle("Allied / Neutral / Enemy"),
        PaletteItem::new(7, "Player", "Grant Technology").with_subtitle("Instant research"),
        PaletteItem::new(8, "Player", "Minimap Flare").with_subtitle("Alert area on minimap"),
        PaletteItem::new(9, "Media", "Display Text").with_subtitle("HUD / Objective message"),
        PaletteItem::new(10, "Media", "Play Sound").with_subtitle("WAV / MP3 audio clip"),
        PaletteItem::new(11, "Media", "Move Camera").with_subtitle("Pan / Snap to area"),
        PaletteItem::new(12, "Media", "Send Chat Message").with_subtitle("In-game dialogue"),
        PaletteItem::new(13, "Game", "Declare Victory").with_subtitle("Win scenario for player"),
        PaletteItem::new(14, "Game", "Ambient Weather").with_subtitle("Rain / Snow / Clear"),
        PaletteItem::new(15, "Game", "Trigger Calamity").with_subtitle("Earthquake / Plague"),
        PaletteItem::new(16, "AI", "Toggle AI Behavior").with_subtitle("Active / Gather / Attack"),
        PaletteItem::new(17, "AI", "Set Favorite Units").with_subtitle("Land / Air / Sea"),
        PaletteItem::new(18, "Trigger", "Set Trigger State").with_subtitle("On / Off / Fired"),
    ]
}

fn default_effect_props(ty: EffectType) -> Vec<PropertyRow> {
    match ty {
        EffectType::Object => vec![
            PropertyRow {
                id: 1,
                label: "Target Object".into(),
                value: PropertyValue::Cycle {
                    options: vec!["<Player 1 Town Center>".into(), "<Enemy Garrison Units>".into()],
                    selected: 0,
                },
            },
            PropertyRow { id: 2, label: "Use Area".into(), value: PropertyValue::Toggle(true) },
            PropertyRow { id: 3, label: "Use Percent".into(), value: PropertyValue::Toggle(false) },
            PropertyRow {
                id: 4,
                label: "Amount".into(),
                value: PropertyValue::Number { value: 100, min: -10000, max: 10000, step: 25 },
            },
        ],
        EffectType::Player => vec![
            PropertyRow {
                id: 1,
                label: "Player".into(),
                value: PropertyValue::Cycle { options: vec!["Player 1".into(), "Player 2".into()], selected: 0 },
            },
            PropertyRow {
                id: 2,
                label: "Resource".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Gold".into(), "Food".into(), "Wood".into(), "Stone".into(), "Iron".into()],
                    selected: 0,
                },
            },
            PropertyRow {
                id: 3,
                label: "Amount".into(),
                value: PropertyValue::Number { value: 250, min: -50000, max: 50000, step: 50 },
            },
        ],
        EffectType::Media => vec![
            PropertyRow {
                id: 1,
                label: "Message".into(),
                value: PropertyValue::Text("Hold the pass until reinforcements arrive!".into()),
            },
            PropertyRow { id: 2, label: "Clear Existing".into(), value: PropertyValue::Toggle(false) },
            PropertyRow {
                id: 3,
                label: "Duration (sec)".into(),
                value: PropertyValue::Number { value: 8, min: 1, max: 120, step: 1 },
            },
        ],
        EffectType::Game => vec![
            PropertyRow {
                id: 1,
                label: "Player".into(),
                value: PropertyValue::Cycle { options: vec!["Player 1".into(), "Player 2".into()], selected: 0 },
            },
            PropertyRow {
                id: 2,
                label: "Weather".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Clear".into(), "Rain".into(), "Snow".into()],
                    selected: 0,
                },
            },
            PropertyRow {
                id: 3,
                label: "Game Speed".into(),
                value: PropertyValue::Number { value: 10, min: 1, max: 20, step: 1 },
            },
        ],
        EffectType::Ai => vec![
            PropertyRow {
                id: 1,
                label: "AI Player".into(),
                value: PropertyValue::Cycle { options: vec!["Player 2".into(), "Player 3".into()], selected: 0 },
            },
            PropertyRow { id: 2, label: "AI Active".into(), value: PropertyValue::Toggle(true) },
            PropertyRow {
                id: 3,
                label: "Int Value".into(),
                value: PropertyValue::Number { value: 5, min: 0, max: 100, step: 1 },
            },
        ],
        EffectType::Trigger => vec![
            PropertyRow {
                id: 1,
                label: "Target Trigger".into(),
                value: PropertyValue::Cycle {
                    options: vec!["Intro Victory Check".into(), "Reinforcements Wave".into()],
                    selected: 1,
                },
            },
            PropertyRow {
                id: 2,
                label: "State".into(),
                value: PropertyValue::Cycle {
                    options: vec!["On".into(), "Off".into(), "Fired".into(), "Not Fired".into()],
                    selected: 0,
                },
            },
        ],
    }
}

fn default_object_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Owner".into(),
            value: PropertyValue::Cycle {
                options: vec!["Player 1".into(), "Player 2".into(), "Any Player".into()],
                selected: 0,
            },
        },
        PropertyRow {
            id: 2,
            label: "Class".into(),
            value: PropertyValue::Cycle {
                options: vec!["Any Class".into(), "Citizen".into(), "Swordsman".into(), "Town Center".into()],
                selected: 0,
            },
        },
        PropertyRow {
            id: 3,
            label: "Min Count".into(),
            value: PropertyValue::Number { value: 1, min: 0, max: 500, step: 1 },
        },
        PropertyRow { id: 4, label: "In Area Filter".into(), value: PropertyValue::Toggle(false) },
        PropertyRow { id: 5, label: "Has Attribute Filter".into(), value: PropertyValue::Toggle(false) },
    ]
}

fn default_area_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Left X".into(),
            value: PropertyValue::Number { value: 12, min: 0, max: 400, step: 2 },
        },
        PropertyRow {
            id: 2,
            label: "Top Y".into(),
            value: PropertyValue::Number { value: 24, min: 0, max: 400, step: 2 },
        },
        PropertyRow {
            id: 3,
            label: "Right X".into(),
            value: PropertyValue::Number { value: 36, min: 0, max: 400, step: 2 },
        },
        PropertyRow {
            id: 4,
            label: "Bottom Y".into(),
            value: PropertyValue::Number { value: 48, min: 0, max: 400, step: 2 },
        },
    ]
}

/// GPU/CPU visual assets for [`EditorTriggersScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub panel: PanelSkin,
}

impl Assets {
    /// Loads the shared silver panel skin from `Data/Textures/EEGenericBack.png`.
    pub fn load() -> Result<Self, String> {
        Ok(Self { panel: theme::load_panel_skin()? })
    }
}

/// Actions dispatched from [`EditorTriggersScreen::update`] to the UI thread (strictly via `scenario_editor_ffi` and
/// safe toolkit control ops, never `with_world_mut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a scenario editor screen event with a null entity (`scenario_editor_ffi::dispatch`).
    ScenarioEvent(u32),
    /// Dispatch a scenario editor screen event with `control` as the event's entity (`EE_SCREENS_SE_OP_ENTITY_ID`).
    ScenarioControlEvent { control: u32, event: u32 },
    /// Select a line in a toolkit list/combo box, optionally followed by a scenario editor screen event.
    SelectListLine { control: u32, line: u32, event: Option<u32> },
    /// Trigger a toolkit control's `ButtonUp` on the live `EEUIFScenarioEditor` form.
    TriggerControl(u32),
    /// Write text into an edit box and optionally fire a commit event (e.g. `EE_SCREENS_SE_SELECT_NAME`).
    SetEditText { control: u32, text: String, commit_event: Option<u32> },
}

/// Messages produced by the Trigger / Condition / Effect / Action sub-dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectSubScreen(TriggerSubScreen),
    BackToEditor,
    ToggleHideUi,
    EntryToolbar(EntryToolbarOp),
    TreeSelect(u32),
    TreeToggle(u32),
    PropertyChanged(PropertyChange),
    // Trigger statement builder
    ToggleConditionNot(usize),
    CycleConditionOperator(usize),
    RemoveConditionClause(usize),
    StepConditions(isize),
    CycleEffectOperator(usize),
    RemoveEffectClause(usize),
    StepEffects(isize),
    // Condition sub-dialog
    SelectConditionType(ConditionType),
    // Effect & Action sub-dialog
    SelectEffectType(EffectType),
    SelectAction(u32),
    ActionCategory(Option<String>),
    ActionFilter(String),
    // Object sub-dialog
    SetObjectSelectOnMap(bool),
    SelectMapUnit(usize),
    // Area sub-dialog
    SetAreaMode(bool),
    CenterCameraOnArea,
}

/// Converts a fractional `[left, top, right, bottom]` rectangle into logical pixels at `size`.
pub fn scale_rect(r: [f32; 4], size: Size) -> Rectangle {
    Rectangle {
        x: r[0] * size.width,
        y: r[1] * size.height,
        width: (r[2] - r[0]).max(0.0) * size.width,
        height: (r[3] - r[1]).max(0.0) * size.height,
    }
}

/// Returns `true` if `point` lies inside any visible trigger-editor chrome rectangle (and NOT in the transparent 3D
/// viewport).
pub fn is_point_over_triggers_ui(point: Point, rects: &[Rectangle]) -> bool {
    is_point_in_rects(point, rects)
}

fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(
    rect: Rectangle,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    theme::place(content, rect.x, rect.y, Length::Fixed(rect.width), Length::Fixed(rect.height))
}

/// The iced Scenario Editor Triggers, Conditions, Effects & Actions sub-dialog screen.
pub struct EditorTriggersScreen {
    assets: Assets,
    snapshot: Snapshot,
    action_category: Option<String>,
    action_filter: String,
}

impl EditorTriggersScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self { assets, snapshot, action_category: None, action_filter: String::new() }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes live status/list fields from the UI thread without clobbering local filter/expansion state.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot.status_text = snapshot.status_text;
        self.snapshot.selected_map_units = snapshot.selected_map_units;
    }

    /// Logical rectangles occupied by visible Trigger Editor panels so `iced_ui::offer` lets 3D map clicks pass
    /// through to the upper viewport.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        if self.snapshot.ui_hidden {
            vec![scale_rect(RECT_SHOW_UI_BTN, size)]
        } else {
            vec![scale_rect(RECT_TOP_BAR, size), scale_rect(RECT_WORKBENCH, size)]
        }
    }

    /// Applies a widget [`Message`] and returns safe [`Action`]s for the UI thread.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match msg {
            Message::SelectSubScreen(sub) => {
                self.snapshot.active_sub = sub;
                self.snapshot.entry_tree = default_entry_tree(sub);
                self.snapshot.selected_entry = self.snapshot.entry_tree.first().map(|n| n.id);
                self.snapshot.status_text = format!("Trigger Editor — {}", sub.label());
                vec![Action::ScenarioControlEvent { control: sub.tab_control_id(), event: EE_SCREENS_SE_SHOW_TAB }]
            }
            Message::BackToEditor => {
                // Switch back to the Map tab (index 0) on `EEUIFScenarioEditor`.
                vec![Action::TriggerControl(CTL_TAB_BASE)]
            }
            Message::ToggleHideUi => {
                self.snapshot.ui_hidden = !self.snapshot.ui_hidden;
                Vec::new()
            }
            Message::EntryToolbar(op) => {
                if op == EntryToolbarOp::ShowDebugIds {
                    self.snapshot.show_debug_ids = !self.snapshot.show_debug_ids;
                }
                vec![Action::ScenarioEvent(op.screen_event())]
            }
            Message::TreeSelect(id) => {
                self.snapshot.selected_entry = Some(id);
                let line = id.saturating_sub(1);
                vec![Action::SelectListLine { control: CTL_ENTRY_LIST, line, event: Some(EE_SCREENS_SE_SELECT_ENTRY) }]
            }
            Message::TreeToggle(id) => {
                toggle_tree_node(&mut self.snapshot.entry_tree, id);
                Vec::new()
            }
            Message::PropertyChanged(change) => self.apply_property_change(change),
            Message::ToggleConditionNot(slot) => {
                let idx = self.snapshot.first_condition + slot;
                if let Some(c) = self.snapshot.trigger_conditions.get_mut(idx) {
                    c.negated = !c.negated;
                }
                vec![Action::TriggerControl(0x9cc + slot as u32)]
            }
            Message::CycleConditionOperator(slot) => {
                let idx = self.snapshot.first_condition + slot;
                if let Some(c) = self.snapshot.trigger_conditions.get_mut(idx) {
                    c.operator = c.operator.next();
                }
                let control = if slot == 0 {
                    EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR
                } else {
                    EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR
                };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_OPERATOR }]
            }
            Message::RemoveConditionClause(slot) => {
                let idx = self.snapshot.first_condition + slot;
                if idx < self.snapshot.trigger_conditions.len() {
                    self.snapshot.trigger_conditions.remove(idx);
                }
                let control = if slot == 0 {
                    EE_SCREENS_SETR_REMOVE_FIRST_CONDITION
                } else {
                    EE_SCREENS_SETR_REMOVE_SECOND_CONDITION
                };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_REMOVE }]
            }
            Message::StepConditions(delta) => {
                let max = self.snapshot.trigger_conditions.len().saturating_sub(1);
                self.snapshot.first_condition =
                    (self.snapshot.first_condition as isize + delta).clamp(0, max as isize) as usize;
                let control = if delta < 0 { CTL_TRIGGER_COND_PREV } else { CTL_TRIGGER_COND_NEXT };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX }]
            }
            Message::CycleEffectOperator(slot) => {
                let idx = self.snapshot.first_effect + slot;
                if let Some(e) = self.snapshot.trigger_effects.get_mut(idx) {
                    e.operator = e.operator.next();
                }
                let control = if slot == 0 {
                    EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR
                } else {
                    EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR
                };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_OPERATOR }]
            }
            Message::RemoveEffectClause(slot) => {
                let idx = self.snapshot.first_effect + slot;
                if idx < self.snapshot.trigger_effects.len() {
                    self.snapshot.trigger_effects.remove(idx);
                }
                let control =
                    if slot == 0 { EE_SCREENS_SETR_REMOVE_FIRST_EFFECT } else { EE_SCREENS_SETR_REMOVE_SECOND_EFFECT };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_REMOVE }]
            }
            Message::StepEffects(delta) => {
                let max = self.snapshot.trigger_effects.len().saturating_sub(1);
                self.snapshot.first_effect =
                    (self.snapshot.first_effect as isize + delta).clamp(0, max as isize) as usize;
                let control = if delta < 0 { CTL_TRIGGER_EFF_PREV } else { CTL_TRIGGER_EFF_NEXT };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_TRIGGER_CHANGE_INDEX }]
            }
            Message::SelectConditionType(ty) => {
                self.snapshot.condition_type = ty;
                self.snapshot.condition_props = default_condition_props(ty);
                vec![Action::SelectListLine {
                    control: CTL_CONDITION_TYPE_COMBO,
                    line: ty.combo_index(),
                    event: Some(EE_SCREENS_SE_CHANGE_CONDITION_TYPE),
                }]
            }
            Message::SelectEffectType(ty) => {
                self.snapshot.effect_type = ty;
                self.snapshot.effect_props = default_effect_props(ty);
                self.action_category = Some(ty.label().into());
                vec![Action::SelectListLine {
                    control: CTL_EFFECT_TYPE_COMBO,
                    line: ty.combo_index(),
                    event: Some(EE_SCREENS_SE_CHANGE_EFFECT_TYPE),
                }]
            }
            Message::SelectAction(id) => {
                self.snapshot.selected_action = Some(id);
                if let Some(item) = self.snapshot.action_palette.iter().find(|a| a.id == id) {
                    self.snapshot.status_text = format!("Action: {}", item.label);
                }
                vec![Action::ScenarioEvent(EE_SCREENS_SE_CHANGE_EFFECT_ACTION)]
            }
            Message::ActionCategory(cat) => {
                self.action_category = cat;
                Vec::new()
            }
            Message::ActionFilter(q) => {
                self.action_filter = q;
                Vec::new()
            }
            Message::SetObjectSelectOnMap(on_map) => {
                self.snapshot.object_select_on_map = on_map;
                let control = if on_map { CTL_OBJECT_UNITS_RADIO } else { CTL_OBJECT_SPEC_RADIO };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_OBJECT_DETAIL }]
            }
            Message::SelectMapUnit(idx) => {
                vec![Action::SelectListLine {
                    control: CTL_OBJECT_UNIT_LIST,
                    line: idx as u32,
                    event: Some(EE_SCREENS_SE_OBJECT_UNIT_SELECT),
                }]
            }
            Message::SetAreaMode(is_rect) => {
                self.snapshot.area_is_rectangle = is_rect;
                vec![Action::SelectListLine {
                    control: CTL_AREA_MODE_COMBO,
                    line: u32::from(!is_rect),
                    event: Some(EE_SCREENS_SE_AREA_CHECK),
                }]
            }
            Message::CenterCameraOnArea => vec![Action::ScenarioEvent(EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)],
        }
    }

    fn apply_property_change(&mut self, change: PropertyChange) -> Vec<Action> {
        let rows = match self.snapshot.active_sub {
            TriggerSubScreen::Triggers => &mut self.snapshot.trigger_props,
            TriggerSubScreen::Conditions => &mut self.snapshot.condition_props,
            TriggerSubScreen::Effects => &mut self.snapshot.effect_props,
            TriggerSubScreen::Objects => &mut self.snapshot.object_props,
            TriggerSubScreen::Areas => &mut self.snapshot.area_props,
        };
        apply_row_change(rows, &change);

        match (self.snapshot.active_sub, &change) {
            (TriggerSubScreen::Triggers, PropertyChange::Text(1, text)) => {
                self.snapshot.entry_name = text.clone();
                vec![Action::SetEditText {
                    control: CTL_NAME_EDIT,
                    text: text.clone(),
                    commit_event: Some(EE_SCREENS_SE_SELECT_NAME),
                }]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Text(2, text)) => {
                self.snapshot.entry_description = text.clone();
                vec![Action::SetEditText { control: CTL_TEXT_EDIT, text: text.clone(), commit_event: None }]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Toggle(4, _)) => {
                vec![Action::ScenarioControlEvent {
                    control: CTL_TRIGGER_TIMER,
                    event: EE_SCREENS_SE_TRIGGER_CONDITION_TIMER,
                }]
            }
            (TriggerSubScreen::Conditions, PropertyChange::Toggle(4, use_amount))
                if self.snapshot.condition_type == ConditionType::PlayerAttribute =>
            {
                let control = if *use_amount { CTL_CONDITION_USE_AMOUNT } else { CTL_CONDITION_USE_ATTR };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_CONDITION_PLAYER_RESOURCE }]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(2, use_area))
                if self.snapshot.effect_type == EffectType::Object =>
            {
                let control = if *use_area { CTL_EFFECT_AREA_RADIO } else { CTL_EFFECT_OBJECT_RADIO };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_PLACE }]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(2, clear))
                if self.snapshot.effect_type == EffectType::Media =>
            {
                let control = if *clear { CTL_EFFECT_AREA_RADIO } else { CTL_EFFECT_OBJECT_RADIO };
                vec![Action::ScenarioControlEvent { control, event: EE_SCREENS_SE_CLEAR_ADD_LINE }]
            }
            (TriggerSubScreen::Objects, PropertyChange::Toggle(4 | 5, _)) => {
                vec![Action::ScenarioEvent(EE_SCREENS_SE_OBJECT_CHECK)]
            }
            _ => Vec::new(),
        }
    }

    /// Builds the iced element tree for the Trigger / Condition / Effect / Action sub-dialogs at `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = (size.width / DESIGN.width).max(0.5);
        let sy = (size.height / DESIGN.height).max(0.5);
        let editor_skin = EditorWidgetSkin {
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: (12.0 * sy).clamp(10.0, 18.0),
            row_height: (23.0 * sy).clamp(18.0, 32.0),
            indent_px: (12.0 * sx).clamp(8.0, 20.0),
            ..EditorWidgetSkin::default()
        };

        if self.snapshot.ui_hidden {
            let show_rect = scale_rect(RECT_SHOW_UI_BTN, size);
            let btn = FlatButton::new(flat_btn_skin(sy, true), "et_btn_show_ui", "Show Triggers")
                .on_press(Message::ToggleHideUi);
            return Stack::new().width(Length::Fill).height(Length::Fill).push(place_rect(show_rect, btn)).into();
        }

        let top_rect = scale_rect(RECT_TOP_BAR, size);
        let work_rect = scale_rect(RECT_WORKBENCH, size);

        Stack::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(place_rect(top_rect, self.view_top_bar::<R>(sx, sy)))
            .push(place_rect(work_rect, self.view_workbench::<R>(sx, sy, &editor_skin)))
            .into()
    }

    fn view_top_bar<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'_, Message, R> {
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.88, false, sx, sy);
        let mut bar_items: Vec<Element<'_, Message, R>> = Vec::with_capacity(TriggerSubScreen::ALL.len() + 4);
        bar_items.push(
            text("TRIGGER EDITOR")
                .font(theme::sans(iced_core::font::Weight::Bold))
                .size((12.0 * sy).clamp(10.0, 18.0))
                .color(theme::BUTTON_FOCUS_COLOR)
                .into(),
        );
        for sub in TriggerSubScreen::ALL {
            let active = self.snapshot.active_sub == sub;
            let w = if sub == TriggerSubScreen::Effects { 116.0 } else { 78.0 };
            bar_items.push(
                container(
                    FlatButton::new(flat_btn_skin(sy, active), sub.probe_key(), sub.label())
                        .on_press(Message::SelectSubScreen(sub)),
                )
                .width(Length::Fixed(w * sx))
                .height(Length::Fill)
                .into(),
            );
        }
        bar_items.push(Space::new().width(Length::Fill).into());
        bar_items.push(
            text(&self.snapshot.status_text)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .size((11.0 * sy).clamp(9.0, 15.0))
                .color(Color::from_rgb8(210, 220, 230))
                .into(),
        );
        bar_items.push(
            container(FlatButton::new(flat_btn_skin(sy, false), "et_btn_back", "Back").on_press(Message::BackToEditor))
                .width(Length::Fixed(52.0 * sx))
                .height(Length::Fill)
                .into(),
        );
        bar_items.push(
            container(
                FlatButton::new(flat_btn_skin(sy, false), "et_btn_hide_ui", "Hide").on_press(Message::ToggleHideUi),
            )
            .width(Length::Fixed(48.0 * sx))
            .height(Length::Fill)
            .into(),
        );

        let inner = container(row(bar_items).spacing(4.0 * sx).align_y(alignment::Vertical::Center))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([3.0 * sy, 8.0 * sx]);
        Stack::with_children(vec![bg.into(), inner.into()]).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_workbench<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.88, false, sx, sy);

        // Left column (30%): Entry TreeView + Entry Toolbar (New/Dup/Del/Sort/Up/Dn/IDs)
        let mut toolbar_btns: Vec<Element<'_, Message, R>> = Vec::with_capacity(EntryToolbarOp::ALL.len());
        for op in EntryToolbarOp::ALL {
            let active = op == EntryToolbarOp::ShowDebugIds && self.snapshot.show_debug_ids;
            toolbar_btns.push(
                container(
                    FlatButton::new(flat_btn_skin(sy, active), op.probe_key(), op.label())
                        .on_press(Message::EntryToolbar(op)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(22.0 * sy))
                .into(),
            );
        }
        let tree = TreeView::new(
            skin.clone(),
            "et_entry_tree",
            &self.snapshot.entry_tree,
            self.snapshot.selected_entry,
            Message::TreeSelect,
            Message::TreeToggle,
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .view::<R>();

        let left_pane = column![
            section_heading(&format!("{} List", self.snapshot.active_sub.label()), sy),
            tree,
            row(toolbar_btns).spacing(3.0 * sx).width(Length::Fill),
        ]
        .spacing(5.0 * sy)
        .width(Length::FillPortion(3))
        .height(Length::Fill);

        // Right column (70%): Sub-screen specific editor body
        let right_pane: Element<'_, Message, R> = match self.snapshot.active_sub {
            TriggerSubScreen::Triggers => self.view_triggers_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Conditions => self.view_conditions_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Effects => self.view_effects_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Objects => self.view_objects_pane::<R>(sx, sy, skin),
            TriggerSubScreen::Areas => self.view_areas_pane::<R>(sx, sy, skin),
        };

        let body = container(row![left_pane, right_pane].spacing(8.0 * sx).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([8.0 * sy, 10.0 * sx]);
        Stack::with_children(vec![bg.into(), body.into()]).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_triggers_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let props =
            PropertyGrid::new(skin.clone(), "et_trigger_props", &self.snapshot.trigger_props, Message::PropertyChanged)
                .width(Length::Fill)
                .height(Length::FillPortion(5))
                .view::<R>();

        // IF Conditions statement strip (2 visible slots + Prev/Next)
        let cond_header = row![
            section_heading("IF (Conditions)", sy),
            Space::new().width(Length::Fill),
            container(
                FlatButton::new(flat_btn_skin(sy, false), "et_cond_prev", "<").on_press(Message::StepConditions(-1)),
            )
            .width(Length::Fixed(24.0 * sx))
            .height(Length::Fixed(20.0 * sy)),
            container(
                FlatButton::new(flat_btn_skin(sy, false), "et_cond_next", ">").on_press(Message::StepConditions(1)),
            )
            .width(Length::Fixed(24.0 * sx))
            .height(Length::Fixed(20.0 * sy)),
        ]
        .spacing(4.0 * sx)
        .align_y(alignment::Vertical::Center);

        let mut cond_slots: Vec<Element<'_, Message, R>> = Vec::new();
        for slot in 0..2 {
            let idx = self.snapshot.first_condition + slot;
            if let Some(clause) = self.snapshot.trigger_conditions.get(idx) {
                let not_key = if slot == 0 { "et_cond_not_0" } else { "et_cond_not_1" };
                let op_key = if slot == 0 { "et_cond_op_0" } else { "et_cond_op_1" };
                let rem_key = if slot == 0 { "et_cond_rem_0" } else { "et_cond_rem_1" };
                let line = row![
                    container(
                        FlatButton::new(
                            flat_btn_skin(sy, clause.negated),
                            not_key,
                            if clause.negated { "NOT" } else { "   " },
                        )
                        .on_press(Message::ToggleConditionNot(slot)),
                    )
                    .width(Length::Fixed(38.0 * sx))
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        text(&clause.condition_name)
                            .font(theme::sans(iced_core::font::Weight::Normal))
                            .size((11.5 * sy).clamp(10.0, 16.0))
                            .color(Color::WHITE),
                    )
                    .width(Length::Fill)
                    .padding([3.0, 6.0])
                    .style(|_| box_style()),
                    container(
                        FlatButton::new(flat_btn_skin(sy, false), op_key, clause.operator.label())
                            .on_press(Message::CycleConditionOperator(slot)),
                    )
                    .width(Length::Fixed(46.0 * sx))
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        FlatButton::new(flat_btn_skin(sy, false), rem_key, "X")
                            .on_press(Message::RemoveConditionClause(slot)),
                    )
                    .width(Length::Fixed(24.0 * sx))
                    .height(Length::Fixed(22.0 * sy)),
                ]
                .spacing(4.0 * sx)
                .align_y(alignment::Vertical::Center);
                cond_slots.push(line.into());
            }
        }
        if cond_slots.is_empty() {
            cond_slots.push(
                text("(No conditions attached)")
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .size((11.0 * sy).clamp(9.0, 15.0))
                    .color(Color::from_rgb8(175, 185, 195))
                    .into(),
            );
        }

        // THEN Effects statement strip (2 visible slots + Prev/Next)
        let eff_header = row![
            section_heading("THEN (Effects)", sy),
            Space::new().width(Length::Fill),
            container(
                FlatButton::new(flat_btn_skin(sy, false), "et_eff_prev", "<").on_press(Message::StepEffects(-1)),
            )
            .width(Length::Fixed(24.0 * sx))
            .height(Length::Fixed(20.0 * sy)),
            container(
                FlatButton::new(flat_btn_skin(sy, false), "et_eff_next", ">").on_press(Message::StepEffects(1)),
            )
            .width(Length::Fixed(24.0 * sx))
            .height(Length::Fixed(20.0 * sy)),
        ]
        .spacing(4.0 * sx)
        .align_y(alignment::Vertical::Center);

        let mut eff_slots: Vec<Element<'_, Message, R>> = Vec::new();
        for slot in 0..2 {
            let idx = self.snapshot.first_effect + slot;
            if let Some(clause) = self.snapshot.trigger_effects.get(idx) {
                let op_key = if slot == 0 { "et_eff_op_0" } else { "et_eff_op_1" };
                let rem_key = if slot == 0 { "et_eff_rem_0" } else { "et_eff_rem_1" };
                let line = row![
                    container(
                        text(format!("+{}s", clause.delay_secs))
                            .font(theme::sans(iced_core::font::Weight::Normal))
                            .size((11.0 * sy).clamp(9.0, 15.0))
                            .color(theme::BUTTON_FOCUS_COLOR),
                    )
                    .padding([3.0, 5.0])
                    .style(|_| box_style()),
                    container(
                        text(&clause.effect_name)
                            .font(theme::sans(iced_core::font::Weight::Normal))
                            .size((11.5 * sy).clamp(10.0, 16.0))
                            .color(Color::WHITE),
                    )
                    .width(Length::Fill)
                    .padding([3.0, 6.0])
                    .style(|_| box_style()),
                    container(
                        FlatButton::new(flat_btn_skin(sy, false), op_key, clause.operator.label())
                            .on_press(Message::CycleEffectOperator(slot)),
                    )
                    .width(Length::Fixed(46.0 * sx))
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        FlatButton::new(flat_btn_skin(sy, false), rem_key, "X")
                            .on_press(Message::RemoveEffectClause(slot)),
                    )
                    .width(Length::Fixed(24.0 * sx))
                    .height(Length::Fixed(22.0 * sy)),
                ]
                .spacing(4.0 * sx)
                .align_y(alignment::Vertical::Center);
                eff_slots.push(line.into());
            }
        }
        if eff_slots.is_empty() {
            eff_slots.push(
                text("(No effects attached)")
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .size((11.0 * sy).clamp(9.0, 15.0))
                    .color(Color::from_rgb8(175, 185, 195))
                    .into(),
            );
        }

        let statement = container(
            column![cond_header, column(cond_slots).spacing(3.0 * sy), eff_header, column(eff_slots).spacing(3.0 * sy)]
                .spacing(4.0 * sy),
        )
        .width(Length::Fill)
        .height(Length::FillPortion(5))
        .padding(6.0 * sy)
        .style(|_| box_style());

        column![
            section_heading("Trigger Properties & Statement", sy),
            props,
            ProbeWrap::new("et_trigger_statement", "Trigger Statement", statement),
        ]
        .spacing(5.0 * sy)
        .width(Length::FillPortion(7))
        .height(Length::Fill)
        .into()
    }

    fn view_conditions_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let row1: Vec<Element<'_, Message, R>> = ConditionType::ALL[..4]
            .iter()
            .copied()
            .map(|ty| {
                container(
                    FlatButton::new(flat_btn_skin(sy, self.snapshot.condition_type == ty), ty.probe_key(), ty.label())
                        .on_press(Message::SelectConditionType(ty)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(22.0 * sy))
                .into()
            })
            .collect();
        let row2: Vec<Element<'_, Message, R>> = ConditionType::ALL[4..]
            .iter()
            .copied()
            .map(|ty| {
                container(
                    FlatButton::new(flat_btn_skin(sy, self.snapshot.condition_type == ty), ty.probe_key(), ty.label())
                        .on_press(Message::SelectConditionType(ty)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(22.0 * sy))
                .into()
            })
            .collect();

        let props = PropertyGrid::new(
            skin.clone(),
            "et_condition_props",
            &self.snapshot.condition_props,
            Message::PropertyChanged,
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .view::<R>();

        column![
            section_heading(&format!("Condition Type — {}", self.snapshot.condition_type.label()), sy),
            row(row1).spacing(4.0 * sx).width(Length::Fill),
            row(row2).spacing(4.0 * sx).width(Length::Fill),
            props,
        ]
        .spacing(5.0 * sy)
        .width(Length::FillPortion(7))
        .height(Length::Fill)
        .into()
    }

    fn view_effects_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let type_btns: Vec<Element<'_, Message, R>> = EffectType::ALL
            .iter()
            .copied()
            .map(|ty| {
                container(
                    FlatButton::new(flat_btn_skin(sy, self.snapshot.effect_type == ty), ty.probe_key(), ty.label())
                        .on_press(Message::SelectEffectType(ty)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(22.0 * sy))
                .into()
            })
            .collect();

        let palette = PaletteList::new(
            skin.clone(),
            "et_action_palette",
            &self.snapshot.action_palette,
            self.action_category.as_deref(),
            &self.action_filter,
            self.snapshot.selected_action,
            Message::SelectAction,
            Message::ActionCategory,
            Message::ActionFilter,
        )
        .width(Length::FillPortion(5))
        .height(Length::Fill)
        .view::<R>();

        let props =
            PropertyGrid::new(skin.clone(), "et_effect_props", &self.snapshot.effect_props, Message::PropertyChanged)
                .width(Length::FillPortion(5))
                .height(Length::Fill)
                .view::<R>();

        column![
            section_heading(&format!("Effect Type & Actions — {}", self.snapshot.effect_type.label()), sy),
            row(type_btns).spacing(4.0 * sx).width(Length::Fill),
            row![palette, props].spacing(6.0 * sx).height(Length::Fill),
        ]
        .spacing(5.0 * sy)
        .width(Length::FillPortion(7))
        .height(Length::Fill)
        .into()
    }

    fn view_objects_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let mode_row = row![
            container(
                FlatButton::new(
                    flat_btn_skin(sy, self.snapshot.object_select_on_map),
                    "et_obj_mode_map",
                    "Select on Map",
                )
                .on_press(Message::SetObjectSelectOnMap(true)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
            container(
                FlatButton::new(
                    flat_btn_skin(sy, !self.snapshot.object_select_on_map),
                    "et_obj_mode_spec",
                    "Object Specification",
                )
                .on_press(Message::SetObjectSelectOnMap(false)),
            )
            .width(Length::Fixed(160.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
        ]
        .spacing(4.0 * sx);

        let props =
            PropertyGrid::new(skin.clone(), "et_object_props", &self.snapshot.object_props, Message::PropertyChanged)
                .width(Length::FillPortion(6))
                .height(Length::Fill)
                .view::<R>();

        let unit_rows: Vec<Element<'_, Message, R>> = self
            .snapshot
            .selected_map_units
            .iter()
            .enumerate()
            .map(|(idx, label)| {
                button(
                    text(label)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .size((11.5 * sy).clamp(10.0, 16.0))
                        .color(Color::WHITE),
                )
                .width(Length::Fill)
                .padding([3.0, 6.0])
                .style(|_, _| button::Style {
                    background: Some(Background::Color(Color::from_rgba(0.12, 0.14, 0.18, 0.9))),
                    text_color: Color::WHITE,
                    border: Border { color: Color::from_rgb8(110, 125, 135), width: 1.0, radius: 0.0.into() },
                    ..button::Style::default()
                })
                .on_press(Message::SelectMapUnit(idx))
                .into()
            })
            .collect();
        let unit_list = ProbeWrap::new(
            "et_object_unit_list",
            format!("{} units", self.snapshot.selected_map_units.len()),
            container(scrollable(column(unit_rows).spacing(2.0)).height(Length::Fill))
                .width(Length::FillPortion(4))
                .height(Length::Fill)
                .padding(4.0)
                .style(|_| box_style()),
        );

        column![
            section_heading("Scenario Object Definition", sy),
            mode_row,
            row![props, unit_list].spacing(6.0 * sx).height(Length::Fill),
        ]
        .spacing(5.0 * sy)
        .width(Length::FillPortion(7))
        .height(Length::Fill)
        .into()
    }

    fn view_areas_pane<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let mode_row = row![
            container(
                FlatButton::new(
                    flat_btn_skin(sy, self.snapshot.area_is_rectangle),
                    "et_area_mode_rect",
                    "Rectangular Area",
                )
                .on_press(Message::SetAreaMode(true)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
            container(
                FlatButton::new(
                    flat_btn_skin(sy, !self.snapshot.area_is_rectangle),
                    "et_area_mode_town",
                    "Town Tile Anchor",
                )
                .on_press(Message::SetAreaMode(false)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
            Space::new().width(Length::Fill),
            container(
                FlatButton::new(flat_btn_skin(sy, false), "et_area_center_cam", "Center Camera")
                    .on_press(Message::CenterCameraOnArea),
            )
            .width(Length::Fixed(120.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
        ]
        .spacing(4.0 * sx)
        .width(Length::Fill);

        let props =
            PropertyGrid::new(skin.clone(), "et_area_props", &self.snapshot.area_props, Message::PropertyChanged)
                .width(Length::Fill)
                .height(Length::Fill)
                .view::<R>();

        column![section_heading("Trigger Area Bounds & Camera", sy), mode_row, props]
            .spacing(5.0 * sy)
            .width(Length::FillPortion(7))
            .height(Length::Fill)
            .into()
    }
}

fn apply_row_change(rows: &mut [PropertyRow], change: &PropertyChange) {
    for row in rows {
        match change {
            PropertyChange::Text(id, val) if row.id == *id => row.value = PropertyValue::Text(val.clone()),
            PropertyChange::Number(id, val) if row.id == *id => {
                if let PropertyValue::Number { value, min, max, .. } = &mut row.value {
                    *value = (*val).clamp(*min, *max);
                }
            }
            PropertyChange::Toggle(id, val) if row.id == *id => row.value = PropertyValue::Toggle(*val),
            PropertyChange::Cycle(id, idx) if row.id == *id => {
                if let PropertyValue::Cycle { options, selected } = &mut row.value {
                    if !options.is_empty() {
                        *selected = (*idx).min(options.len() - 1);
                    }
                }
            }
            _ => {}
        }
    }
}

fn flat_btn_skin(sy: f32, active: bool) -> FlatButtonSkin {
    FlatButtonSkin {
        background: if active {
            Color::from_rgba(0.18, 0.34, 0.54, 0.94)
        } else {
            Color::from_rgba(0.08, 0.10, 0.14, 0.90)
        },
        pressed_background: Color::from_rgba(0.24, 0.40, 0.60, 0.96),
        border_color: if active { theme::BUTTON_FOCUS_COLOR } else { theme::CONTROL_BORDER_COLOR },
        font: theme::sans(iced_core::font::Weight::Bold),
        text_size: (11.5 * sy).clamp(9.5, 16.0),
        text_color: if active { Color::from_rgb8(255, 240, 180) } else { Color::WHITE },
        focus_color: theme::BUTTON_FOCUS_COLOR,
    }
}

fn box_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.05, 0.06, 0.09, 0.88))),
        border: Border { color: Color::from_rgb8(130, 145, 155), width: 1.0, radius: 0.0.into() },
        ..container::Style::default()
    }
}

fn section_heading<'a, M: 'a, R: UiRenderer + 'a>(title: &str, sy: f32) -> Element<'a, M, R> {
    text(title.to_string())
        .font(theme::sans(iced_core::font::Weight::Bold))
        .size((12.5 * sy).clamp(10.0, 18.0))
        .color(theme::BUTTON_FOCUS_COLOR)
        .into()
}

#[cfg(test)]
#[path = "editor_triggers_tests.rs"]
mod tests;
