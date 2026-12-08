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
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, PaletteList, ProbeWrap,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, Space, Stack};

use super::hud::{is_point_in_rects, MinimapSnapshot};
use super::scenario_editor::{self, EditorChromeAssets, ToolbarAction, CTL_TAB_BASE, RECT_BOTTOM_PANEL};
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

// Toolkit control IDs on `EESETriggerScreen` and its five sub-screens (`editor_tscreen.rs`, `editor_trigger.rs`,
// `editor_subscreens.rs`, `editor_conditions.rs`, `editor_object.rs`, `editor_area.rs`).
pub const CTL_HIDE_UI_CHECKBOX: u32 =
    crate::screens::editor_ids::EE_SCREENS_SE_SCENARIO_EDITOR_HIDE_UI_CHECK_BOX as u32;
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
pub const CTL_NAME_LABEL: u32 = 0x7dc;
pub const CTL_SHOW_DEBUG_IDS: u32 = 0x7de;
pub const CTL_TEXT_LABEL: u32 = 0x962;
pub const CTL_TEXT_EDIT: u32 = 0x963;
pub const CTL_LOAD_TEXT: u32 = 9;

// Trigger sub-screen controls (`editor_trigger.rs`, group 9)
pub const CTL_TRIGGER_COND_NOT: [u32; 2] = [0x9cc, 0x9cd];
pub const CTL_TRIGGER_COND_COMBO: [u32; 2] = [0x9ce, 0x9cf];
pub const CTL_TRIGGER_COND_OP: [u32; 2] =
    [EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR, EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR];
pub const CTL_TRIGGER_EFF_DELAY: [u32; 2] = [0x9d2, 0x9d3];
pub const CTL_TRIGGER_EFF_COMBO: [u32; 2] = [0x9d4, 0x9d5];
pub const CTL_TRIGGER_EFF_OP: [u32; 2] =
    [EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR, EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR];
pub const CTL_TRIGGER_IS_ON: u32 = 0x9e0;
pub const CTL_TRIGGER_TIMER: u32 = 0x9e1;
pub const CTL_TRIGGER_DURATION: u32 = 0x9e2;
pub const CTL_TRIGGER_LOOPING: u32 = 0x9e3;
pub const CTL_TRIGGER_CINEMATIC: u32 = 0x9e8;
pub const CTL_TRIGGER_COND_PREV: u32 = 0x9dc;
pub const CTL_TRIGGER_COND_NEXT: u32 = 0x9dd;
pub const CTL_TRIGGER_EFF_PREV: u32 = 0x9de;
pub const CTL_TRIGGER_EFF_NEXT: u32 = 0x9df;

// Condition & Effect type combo boxes and parameter controls (`editor_subscreens.rs`, `editor_controls.rs`, groups 12 & 13)
pub const CTL_CONDITION_TYPE_COMBO: u32 = 0x8fd;
pub const CTL_CONDITION_HOUR_LABEL: u32 = 0x909;
pub const CTL_CONDITION_NUM_EDIT: u32 = 0x910;
pub const CTL_CONDITION_NUM_EDIT_1: u32 = 0x911;
pub const CTL_CONDITION_CHAT_EDIT: u32 = 0x915;
pub const CTL_CONDITION_USE_AMOUNT: u32 = 0x91a;
pub const CTL_CONDITION_USE_ATTR: u32 = 0x91b;
pub const CTL_CONDITION_CHECK_0: u32 = 0x924;
pub const CTL_CONDITION_CHECK_1: u32 = 0x925;
pub const CTL_CONDITION_CHECK_2: u32 = 0x926;
pub const CTL_CONDITION_PLAYER_COMBO: u32 = 0x92e;
pub const CTL_CONDITION_PLAYER2_COMBO: u32 = 0x92f;
pub const CTL_CONDITION_COMBO_0: u32 = 0x933;
pub const CTL_CONDITION_COMBO_1: u32 = 0x934;
pub const CTL_CONDITION_SCEN_COMBO: u32 = 0x936;
pub const CTL_CONDITION_HOUR_SLIDER: u32 = 0x942;
pub const CTL_EFFECT_TYPE_COMBO: u32 = 0x961;
pub const CTL_EFFECT_NUM_EDIT: u32 = 0x979;
pub const CTL_EFFECT_TEXT_EDIT: u32 = 0x983;
pub const CTL_EFFECT_AREA_RADIO: u32 = 0x988;
pub const CTL_EFFECT_OBJECT_RADIO: u32 = 0x989;
pub const CTL_EFFECT_PLAYER_COMBO: u32 = 0x992;
pub const CTL_EFFECT_ACTION_COMBO: u32 = 0x997;
pub const CTL_EFFECT_COMBO_1: u32 = 0x998;
pub const CTL_EFFECT_SCEN_COMBO: u32 = 0x99d;
pub const CTL_EFFECT_CHECK_0: u32 = 0x9b5;

// Object & Area controls (`editor_object.rs` & `editor_area.rs`, groups 10 & 11)
pub const CTL_OBJECT_UNITS_RADIO: u32 = 0x834;
pub const CTL_OBJECT_SPEC_RADIO: u32 = 0x835;
pub const CTL_OBJECT_UNIT_LIST: u32 = 0x836;
pub const CTL_OBJECT_MIN_EDIT: u32 = 0x837;
pub const CTL_OBJECT_OWNER_COMBO: u32 = 0x841;
pub const CTL_OBJECT_AREA_CHECK: u32 = 0x846;
pub const CTL_OBJECT_ATTR_CHECK: u32 = 0x84a;
pub const CTL_AREA_MODE_COMBO: u32 = 0x898;
pub const CTL_AREA_CENTER_BUTTON: u32 = 0x89a;
pub const CTL_AREA_NO_SELECTION_LABEL: u32 = 0x89b;

// String table IDs (`ee/EEStringIDs.h` via `editor_effects_ids.rs`, `editor_tscreen.rs`, `editor_trigger.rs`).
const IDS_TAB_TRIGGER: u32 = 30299;
const IDS_TAB_CONDITION: u32 = 30300;
const IDS_TAB_EFFECT: u32 = 30301;
const IDS_TAB_OBJECT: u32 = 30302;
const IDS_TAB_AREA: u32 = 30303;
const IDS_NEW: u32 = 30304;
const IDS_NAME: u32 = 30307;
const IDS_SELECT_ON_MAP: u32 = 30308;
const IDS_OBJECT_SPEC: u32 = 30309;
const IDS_OWNER: u32 = 30310;
const IDS_MIN: u32 = 30313;
const IDS_MAX: u32 = 30314;
const IDS_CENTER_CAMERA: u32 = 30325;
const IDS_TARGET_TRIGGER: u32 = 30328;
const IDS_IS_ON: u32 = 30329;
const IDS_HAS_FIRED: u32 = 30330;
const IDS_ATTRIBUTE: u32 = 30332;
const IDS_AMOUNT: u32 = 30335;
const IDS_USE_AMOUNT: u32 = 30337;
const IDS_TECHNOLOGY: u32 = 30341;
const IDS_TOWARDS: u32 = 30343;
const IDS_DIFFICULTY_LEVEL_AT: u32 = 30346;
const IDS_ELAPSED_TIME_IS: u32 = 30347;
const IDS_USE_PERCENT: u32 = 30361;
const IDS_DIPLOMACY: u32 = 30365;
const IDS_MESSAGE: u32 = 30368;
const IDS_DURATION_SECS: u32 = 30369;
const IDS_CLEAR: u32 = 30371;
const IDS_DESCRIPTION: u32 = 30376;
const IDS_SECONDS: u32 = 30379;
const IDS_USE_AREA: u32 = 30382;
const IDS_STATE: u32 = 30384;
const IDS_TRIGGER_IS_ON: u32 = 30393;
const IDS_CONDITIONS_TRUE_FOR: u32 = 30394;
const IDS_LOOPING: u32 = 30395;
const IDS_HOUR_AT_LEAST: u32 = 30399;
const IDS_GAME_CHAT: u32 = 30406;
const IDS_AI_TOGGLE: u32 = 30460;
const IDS_SELECT_RECT_AREA: u32 = 30700;
const IDS_SELECT_TOWN_TILE: u32 = 30702;
const IDS_WEATHER: u32 = 31231;
const IDS_GAME_SPEED: u32 = 31700;
const IDS_INCLUDE_IN_CINEMATIC: u32 = 31701;
const IDS_SE_PLAYER: u32 = 20523;
const IDS_SET_INT_VALUE_1: u32 = 20569;

// Fractional layout rectangles (1024 x 768 design).
// Leaves `y = 0..447` completely transparent so the user can see the 3D map, click units, and drag areas.
pub const RECT_UPPER_PANEL: [f32; 4] = [0.0, 447.0 / 768.0, 1.0, 606.0 / 768.0];
pub const RECT_WORKBENCH: [f32; 4] = [0.0, 447.0 / 768.0, 1.0, 1.0];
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

    pub const fn string_id(self) -> u32 {
        match self {
            TriggerSubScreen::Triggers => IDS_TAB_TRIGGER,
            TriggerSubScreen::Conditions => IDS_TAB_CONDITION,
            TriggerSubScreen::Effects => IDS_TAB_EFFECT,
            TriggerSubScreen::Objects => IDS_TAB_OBJECT,
            TriggerSubScreen::Areas => IDS_TAB_AREA,
        }
    }

    pub const fn short_fallback(self) -> &'static str {
        match self {
            TriggerSubScreen::Triggers => "Trigger",
            TriggerSubScreen::Conditions => "Condition",
            TriggerSubScreen::Effects => "Effect",
            TriggerSubScreen::Objects => "Object",
            TriggerSubScreen::Areas => "Area",
        }
    }

    pub const fn from_screen_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(TriggerSubScreen::Triggers),
            1 => Some(TriggerSubScreen::Conditions),
            2 => Some(TriggerSubScreen::Effects),
            3 => Some(TriggerSubScreen::Objects),
            4 => Some(TriggerSubScreen::Areas),
            _ => None,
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

    pub const fn from_combo_index(idx: usize) -> Self {
        match idx {
            1 => ConditionType::PlayerTechnology,
            2 => ConditionType::TriggerAttribute,
            3 => ConditionType::PlayerDiplomacy,
            4 => ConditionType::GameAttribute,
            5 => ConditionType::ChatMessage,
            _ => ConditionType::PlayerAttribute,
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

    pub const fn from_combo_index(idx: usize) -> Self {
        match idx {
            0 => EffectType::Object,
            1 => EffectType::Player,
            2 => EffectType::Media,
            3 => EffectType::Game,
            4 => EffectType::Ai,
            5 => EffectType::Trigger,
            _ => EffectType::Object,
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
    fn slider_value(&mut self, _control: u32) -> Option<i32> {
        None
    }
    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        ([0.0; 4], [0.0; 2], 0)
    }
    fn active_sub_index(&mut self) -> Option<usize> {
        None
    }
    fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> MinimapSnapshot {
        MinimapSnapshot::default()
    }
}

/// Immutable snapshot of the Scenario Editor Trigger / Condition / Effect / Action workbench.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub active_sub: TriggerSubScreen,
    pub tab_labels: [String; 5],
    pub new_label: String,
    pub object_mode_labels: [String; 2],
    pub area_mode_labels: [String; 2],
    pub area_center_label: String,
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
    pub has_live_entries: bool,
    pub status_text: String,
    pub minimap: MinimapSnapshot,
}

fn tr(host: &mut impl EditorTriggersHost, id: u32, fallback: &str) -> String {
    let s = host.string(id);
    if s.is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

fn ctl_or_str(host: &mut impl EditorTriggersHost, control: u32, id: u32, fallback: &str) -> String {
    let s = host.label_text(control);
    if !s.is_empty() {
        s
    } else {
        tr(host, id, fallback)
    }
}

impl Snapshot {
    /// Reads the live trigger workbench state from `host`. Empty live lists stay empty (no demo/placeholder data).
    pub fn read(host: &mut impl EditorTriggersHost) -> Self {
        let active_sub = detect_active_sub(host);
        let tab_labels = core::array::from_fn(|i| {
            let sub = TriggerSubScreen::ALL[i];
            ctl_or_str(host, sub.tab_control_id(), sub.string_id(), sub.short_fallback())
        });
        let new_label = ctl_or_str(host, CTL_NEW_BUTTON, IDS_NEW, "New");
        let object_mode_labels = [
            ctl_or_str(host, CTL_OBJECT_UNITS_RADIO, IDS_SELECT_ON_MAP, "Select on Map"),
            ctl_or_str(host, CTL_OBJECT_SPEC_RADIO, IDS_OBJECT_SPEC, "Object Specification"),
        ];
        let area_modes = host.list_lines(CTL_AREA_MODE_COMBO);
        let area_mode_labels = [
            area_modes
                .first()
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr(host, IDS_SELECT_RECT_AREA, "Rectangular Area")),
            area_modes
                .get(1)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr(host, IDS_SELECT_TOWN_TILE, "Town Tile Anchor")),
        ];
        let area_center_label = ctl_or_str(host, CTL_AREA_CENTER_BUTTON, IDS_CENTER_CAMERA, "Center Camera");

        let ui_hidden = host.is_visible(CTL_HIDE_UI_CHECKBOX) && !host.is_checked(CTL_HIDE_UI_CHECKBOX);
        let show_debug_ids = host.is_checked(CTL_SHOW_DEBUG_IDS);

        let raw_entries = host.list_lines(CTL_ENTRY_LIST);
        let has_live_entries = !raw_entries.is_empty();
        let entry_tree: Vec<TreeNode> =
            raw_entries.into_iter().enumerate().map(|(i, label)| TreeNode::leaf(i as u32 + 1, label)).collect();
        let selected_entry =
            host.list_selection(CTL_ENTRY_LIST).filter(|&i| i < entry_tree.len()).map(|i| i as u32 + 1);
        let entry_name = host.label_text(CTL_NAME_EDIT);
        let entry_description = host.label_text(CTL_TEXT_EDIT);

        let trigger_props = read_trigger_props(host, &entry_name, &entry_description);
        let trigger_conditions = read_trigger_conditions(host);
        let trigger_effects = read_trigger_effects(host);

        let condition_type = if let Some(sel) = host.list_selection(CTL_CONDITION_TYPE_COMBO) {
            ConditionType::from_combo_index(sel)
        } else if active_sub == TriggerSubScreen::Conditions && !host.is_visible(CTL_CONDITION_TYPE_COMBO) {
            ConditionType::AlwaysTrue
        } else {
            ConditionType::PlayerAttribute
        };
        let condition_props = read_condition_props(host, condition_type);

        let effect_type =
            host.list_selection(CTL_EFFECT_TYPE_COMBO).map(EffectType::from_combo_index).unwrap_or(EffectType::Object);
        let effect_type_names = host.list_lines(CTL_EFFECT_TYPE_COMBO);
        let effect_category = effect_type_names
            .get(effect_type.combo_index() as usize)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| effect_type.label().to_string());
        let action_palette: Vec<PaletteItem> = host
            .list_lines(CTL_EFFECT_ACTION_COMBO)
            .into_iter()
            .enumerate()
            .map(|(i, label)| PaletteItem::new(i as u32, effect_category.clone(), label))
            .collect();
        let selected_action =
            host.list_selection(CTL_EFFECT_ACTION_COMBO).filter(|&i| i < action_palette.len()).map(|i| i as u32);
        let effect_props = read_effect_props(host, effect_type);

        let object_select_on_map = host.is_checked(CTL_OBJECT_UNITS_RADIO) || !host.is_checked(CTL_OBJECT_SPEC_RADIO);
        let object_props = read_object_props(host);
        let selected_map_units = host.list_lines(CTL_OBJECT_UNIT_LIST);

        let (area_rect, area_point, area_flags) = host.area_state();
        let area_is_rectangle = host.list_selection(CTL_AREA_MODE_COMBO).map(|s| s == 0).unwrap_or_else(|| {
            if area_flags != 0 {
                (area_flags & 1) != 0
            } else {
                true
            }
        });
        let area_props = read_area_props(area_rect, area_point, area_flags);

        let status_text = {
            let load = host.label_text(CTL_LOAD_TEXT);
            if !load.is_empty() {
                load
            } else if active_sub == TriggerSubScreen::Areas && host.is_visible(CTL_AREA_NO_SELECTION_LABEL) {
                host.label_text(CTL_AREA_NO_SELECTION_LABEL)
            } else {
                String::new()
            }
        };

        Self {
            active_sub,
            tab_labels,
            new_label,
            object_mode_labels,
            area_mode_labels,
            area_center_label,
            ui_hidden,
            show_debug_ids,
            entry_tree,
            selected_entry,
            entry_name,
            entry_description,
            trigger_props,
            trigger_conditions,
            trigger_effects,
            first_condition: 0,
            first_effect: 0,
            condition_type,
            condition_props,
            effect_type,
            action_palette,
            selected_action,
            effect_props,
            object_select_on_map,
            object_props,
            selected_map_units,
            area_is_rectangle,
            area_props,
            has_live_entries,
            status_text,
            minimap: host.minimap(169.84, 169.84),
        }
    }
}

fn detect_active_sub(host: &mut impl EditorTriggersHost) -> TriggerSubScreen {
    if let Some(sub) = host.active_sub_index().and_then(TriggerSubScreen::from_screen_index) {
        return sub;
    }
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

fn read_combo_row(host: &mut impl EditorTriggersHost, ids: (u32, u32, u32), fallback: &str) -> PropertyRow {
    let (id, label_id, control) = ids;
    let label = tr(host, label_id, fallback);
    let options = host.list_lines(control);
    let selected = host.list_selection(control).filter(|&i| i < options.len()).unwrap_or(0);
    PropertyRow { id, label, value: PropertyValue::Cycle { options, selected } }
}

fn read_number_edit(host: &mut impl EditorTriggersHost, control: u32) -> i32 {
    host.label_text(control).trim().parse::<i32>().unwrap_or(0)
}

fn read_trigger_props(host: &mut impl EditorTriggersHost, name: &str, desc: &str) -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: ctl_or_str(host, CTL_NAME_LABEL, IDS_NAME, "Name"),
            value: PropertyValue::Text(name.into()),
        },
        PropertyRow {
            id: 2,
            label: ctl_or_str(host, CTL_TEXT_LABEL, IDS_DESCRIPTION, "Description"),
            value: PropertyValue::Text(desc.into()),
        },
        PropertyRow {
            id: 3,
            label: ctl_or_str(host, CTL_TRIGGER_IS_ON, IDS_TRIGGER_IS_ON, "Trigger Is On"),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_IS_ON)),
        },
        PropertyRow {
            id: 4,
            label: ctl_or_str(host, CTL_TRIGGER_TIMER, IDS_CONDITIONS_TRUE_FOR, "Conditions True For"),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_TIMER)),
        },
        PropertyRow {
            id: 5,
            label: tr(host, IDS_SECONDS, "Duration (sec)"),
            value: PropertyValue::Number {
                value: read_number_edit(host, CTL_TRIGGER_DURATION),
                min: 0,
                max: 3600,
                step: 5,
            },
        },
        PropertyRow {
            id: 6,
            label: ctl_or_str(host, CTL_TRIGGER_LOOPING, IDS_LOOPING, "Looping"),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_LOOPING)),
        },
        PropertyRow {
            id: 7,
            label: ctl_or_str(host, CTL_TRIGGER_CINEMATIC, IDS_INCLUDE_IN_CINEMATIC, "Include in Cinematic"),
            value: PropertyValue::Toggle(host.is_checked(CTL_TRIGGER_CINEMATIC)),
        },
    ]
}

fn logical_op_from_selection(sel: Option<usize>) -> LogicalOp {
    match sel {
        Some(1) => LogicalOp::And,
        Some(2) => LogicalOp::Or,
        _ => LogicalOp::End,
    }
}

fn read_trigger_conditions(host: &mut impl EditorTriggersHost) -> Vec<TriggerConditionClause> {
    let mut out = Vec::new();
    for slot in 0..2 {
        let combo = CTL_TRIGGER_COND_COMBO[slot];
        let lines = host.list_lines(combo);
        let sel = host.list_selection(combo);
        if let Some(name) = sel.and_then(|i| lines.get(i).cloned()).filter(|n| !n.is_empty()) {
            out.push(TriggerConditionClause {
                negated: host.is_checked(CTL_TRIGGER_COND_NOT[slot]),
                condition_name: name,
                operator: logical_op_from_selection(host.list_selection(CTL_TRIGGER_COND_OP[slot])),
            });
        }
    }
    out
}

fn read_trigger_effects(host: &mut impl EditorTriggersHost) -> Vec<TriggerEffectClause> {
    let mut out = Vec::new();
    for slot in 0..2 {
        let combo = CTL_TRIGGER_EFF_COMBO[slot];
        let lines = host.list_lines(combo);
        let sel = host.list_selection(combo);
        if let Some(name) = sel.and_then(|i| lines.get(i).cloned()).filter(|n| !n.is_empty()) {
            let delay_secs = host.label_text(CTL_TRIGGER_EFF_DELAY[slot]).trim().parse::<u32>().unwrap_or(0);
            out.push(TriggerEffectClause {
                delay_secs,
                effect_name: name,
                operator: logical_op_from_selection(host.list_selection(CTL_TRIGGER_EFF_OP[slot])),
            });
        }
    }
    out
}

fn read_condition_props(host: &mut impl EditorTriggersHost, ty: ConditionType) -> Vec<PropertyRow> {
    match ty {
        ConditionType::AlwaysTrue => Vec::new(),
        ConditionType::Object => vec![
            read_combo_row(host, (1, IDS_TAB_OBJECT, CTL_CONDITION_SCEN_COMBO), "Object"),
            PropertyRow {
                id: 2,
                label: tr(host, IDS_MIN, "Min"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_CONDITION_NUM_EDIT),
                    min: 0,
                    max: 500,
                    step: 1,
                },
            },
        ],
        ConditionType::PlayerAttribute => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_CONDITION_PLAYER_COMBO), "Player"),
            read_combo_row(host, (2, IDS_ATTRIBUTE, CTL_CONDITION_COMBO_0), "Attribute"),
            read_combo_row(host, (3, IDS_STATE, CTL_CONDITION_COMBO_1), "Comparison"),
            PropertyRow {
                id: 4,
                label: ctl_or_str(host, CTL_CONDITION_USE_AMOUNT, IDS_USE_AMOUNT, "Use Amount"),
                value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_USE_AMOUNT)),
            },
            PropertyRow {
                id: 5,
                label: tr(host, IDS_AMOUNT, "Amount"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_CONDITION_NUM_EDIT),
                    min: 0,
                    max: 100000,
                    step: 50,
                },
            },
        ],
        ConditionType::PlayerTechnology => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_CONDITION_PLAYER_COMBO), "Player"),
            read_combo_row(host, (2, IDS_TECHNOLOGY, CTL_CONDITION_COMBO_0), "Technology"),
        ],
        ConditionType::TriggerAttribute => vec![
            read_combo_row(host, (1, IDS_TARGET_TRIGGER, CTL_CONDITION_SCEN_COMBO), "Trigger"),
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_CONDITION_CHECK_0, IDS_IS_ON, "Is On"),
                value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_0)),
            },
            PropertyRow {
                id: 3,
                label: ctl_or_str(host, CTL_CONDITION_CHECK_1, IDS_HAS_FIRED, "Has Fired"),
                value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_1)),
            },
        ],
        ConditionType::PlayerDiplomacy => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_CONDITION_PLAYER_COMBO), "Player"),
            read_combo_row(host, (2, IDS_TOWARDS, CTL_CONDITION_PLAYER2_COMBO), "Towards"),
            read_combo_row(host, (3, IDS_DIPLOMACY, CTL_CONDITION_COMBO_0), "Diplomacy"),
        ],
        ConditionType::GameAttribute => {
            let hour = host
                .slider_value(CTL_CONDITION_HOUR_SLIDER)
                .unwrap_or_else(|| read_number_edit(host, CTL_CONDITION_HOUR_LABEL));
            vec![
                PropertyRow {
                    id: 1,
                    label: ctl_or_str(host, CTL_CONDITION_CHECK_0, IDS_DIFFICULTY_LEVEL_AT, "Difficulty"),
                    value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_0)),
                },
                read_combo_row(host, (2, IDS_DIFFICULTY_LEVEL_AT, CTL_CONDITION_COMBO_0), "Difficulty"),
                PropertyRow {
                    id: 3,
                    label: ctl_or_str(host, CTL_CONDITION_CHECK_1, IDS_ELAPSED_TIME_IS, "Elapsed Time"),
                    value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_1)),
                },
                PropertyRow {
                    id: 4,
                    label: tr(host, IDS_MIN, "Min"),
                    value: PropertyValue::Number {
                        value: read_number_edit(host, CTL_CONDITION_NUM_EDIT),
                        min: 0,
                        max: 36000,
                        step: 15,
                    },
                },
                PropertyRow {
                    id: 5,
                    label: tr(host, IDS_MAX, "Max"),
                    value: PropertyValue::Number {
                        value: read_number_edit(host, CTL_CONDITION_NUM_EDIT_1),
                        min: 0,
                        max: 36000,
                        step: 15,
                    },
                },
                PropertyRow {
                    id: 6,
                    label: ctl_or_str(host, CTL_CONDITION_CHECK_2, IDS_HOUR_AT_LEAST, "Hour At Least"),
                    value: PropertyValue::Toggle(host.is_checked(CTL_CONDITION_CHECK_2)),
                },
                PropertyRow {
                    id: 7,
                    label: tr(host, IDS_HOUR_AT_LEAST, "Hour At Least"),
                    value: PropertyValue::Number { value: hour.clamp(0, 23), min: 0, max: 23, step: 1 },
                },
            ]
        }
        ConditionType::ChatMessage => vec![PropertyRow {
            id: 1,
            label: tr(host, IDS_GAME_CHAT, "Chat"),
            value: PropertyValue::Text(host.label_text(CTL_CONDITION_CHAT_EDIT)),
        }],
    }
}

fn read_effect_props(host: &mut impl EditorTriggersHost, ty: EffectType) -> Vec<PropertyRow> {
    match ty {
        EffectType::Object => vec![
            read_combo_row(host, (1, IDS_TAB_OBJECT, CTL_EFFECT_SCEN_COMBO), "Object"),
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_EFFECT_AREA_RADIO, IDS_USE_AREA, "Use Area"),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_AREA_RADIO)),
            },
            PropertyRow {
                id: 3,
                label: ctl_or_str(host, CTL_EFFECT_CHECK_0, IDS_USE_PERCENT, "Use Percent"),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_CHECK_0)),
            },
            PropertyRow {
                id: 4,
                label: tr(host, IDS_AMOUNT, "Amount"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: -10000,
                    max: 10000,
                    step: 25,
                },
            },
        ],
        EffectType::Player => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_EFFECT_PLAYER_COMBO), "Player"),
            read_combo_row(host, (2, IDS_ATTRIBUTE, CTL_EFFECT_COMBO_1), "Attribute"),
            PropertyRow {
                id: 3,
                label: tr(host, IDS_AMOUNT, "Amount"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: -50000,
                    max: 50000,
                    step: 50,
                },
            },
        ],
        EffectType::Media => vec![
            PropertyRow {
                id: 1,
                label: tr(host, IDS_MESSAGE, "Message"),
                value: PropertyValue::Text(host.label_text(CTL_EFFECT_TEXT_EDIT)),
            },
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_EFFECT_AREA_RADIO, IDS_CLEAR, "Clear"),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_AREA_RADIO)),
            },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_DURATION_SECS, "Duration"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: 0,
                    max: 120,
                    step: 1,
                },
            },
        ],
        EffectType::Game => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_EFFECT_PLAYER_COMBO), "Player"),
            read_combo_row(host, (2, IDS_WEATHER, CTL_EFFECT_COMBO_1), "Weather"),
            PropertyRow {
                id: 3,
                label: tr(host, IDS_GAME_SPEED, "Game Speed"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: 0,
                    max: 20,
                    step: 1,
                },
            },
        ],
        EffectType::Ai => vec![
            read_combo_row(host, (1, IDS_SE_PLAYER, CTL_EFFECT_PLAYER_COMBO), "Player"),
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_EFFECT_CHECK_0, IDS_AI_TOGGLE, "AI Active"),
                value: PropertyValue::Toggle(host.is_checked(CTL_EFFECT_CHECK_0)),
            },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_SET_INT_VALUE_1, "Value"),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_EFFECT_NUM_EDIT),
                    min: 0,
                    max: 100,
                    step: 1,
                },
            },
        ],
        EffectType::Trigger => vec![
            read_combo_row(host, (1, IDS_TARGET_TRIGGER, CTL_EFFECT_SCEN_COMBO), "Trigger"),
            read_combo_row(host, (2, IDS_STATE, CTL_EFFECT_COMBO_1), "State"),
        ],
    }
}

fn read_object_props(host: &mut impl EditorTriggersHost) -> Vec<PropertyRow> {
    vec![
        read_combo_row(host, (1, IDS_OWNER, CTL_OBJECT_OWNER_COMBO), "Owner"),
        PropertyRow {
            id: 3,
            label: tr(host, IDS_MIN, "Min"),
            value: PropertyValue::Number {
                value: read_number_edit(host, CTL_OBJECT_MIN_EDIT),
                min: 0,
                max: 500,
                step: 1,
            },
        },
        PropertyRow {
            id: 4,
            label: ctl_or_str(host, CTL_OBJECT_AREA_CHECK, IDS_TAB_AREA, "Area"),
            value: PropertyValue::Toggle(host.is_checked(CTL_OBJECT_AREA_CHECK)),
        },
        PropertyRow {
            id: 5,
            label: ctl_or_str(host, CTL_OBJECT_ATTR_CHECK, IDS_ATTRIBUTE, "Attribute"),
            value: PropertyValue::Toggle(host.is_checked(CTL_OBJECT_ATTR_CHECK)),
        },
    ]
}

fn read_area_props(rect: [f32; 4], point: [f32; 2], flags: u32) -> Vec<PropertyRow> {
    if (flags & 2) != 0 {
        vec![
            PropertyRow {
                id: 1,
                label: "X1".into(),
                value: PropertyValue::Number { value: rect[0].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 2,
                label: "Y1".into(),
                value: PropertyValue::Number { value: rect[1].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 3,
                label: "X2".into(),
                value: PropertyValue::Number { value: rect[2].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 4,
                label: "Y2".into(),
                value: PropertyValue::Number { value: rect[3].round() as i32, min: 0, max: 400, step: 2 },
            },
        ]
    } else if (flags & 4) != 0 {
        vec![
            PropertyRow {
                id: 1,
                label: "X".into(),
                value: PropertyValue::Number { value: point[0].round() as i32, min: 0, max: 400, step: 2 },
            },
            PropertyRow {
                id: 2,
                label: "Y".into(),
                value: PropertyValue::Number { value: point[1].round() as i32, min: 0, max: 400, step: 2 },
            },
        ]
    } else {
        Vec::new()
    }
}

/// GPU/CPU visual assets for [`EditorTriggersScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub chrome: EditorChromeAssets,
}

impl Assets {
    /// Loads `scenpart.png`, `se buttons.png`, and `uicontrols.png`.
    pub fn load() -> Result<Self, String> {
        Ok(Self { chrome: EditorChromeAssets::load()? })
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
    SwitchFormTab(usize),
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
    gpu_minimap: Option<(u64, MinimapSnapshot)>,
    action_category: Option<String>,
    action_filter: String,
}

impl EditorTriggersScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self { assets, snapshot, gpu_minimap: None, action_category: None, action_filter: String::new() }
    }

    pub fn gpu_minimap_revision(&self) -> u64 {
        self.gpu_minimap.as_ref().map(|(rev, _)| *rev).unwrap_or(0)
    }

    pub fn set_gpu_minimap(&mut self, revision: u64, snapshot: MinimapSnapshot) {
        self.gpu_minimap = Some((revision, snapshot));
    }

    pub fn clear_gpu_minimap(&mut self) {
        self.gpu_minimap = None;
    }

    pub fn active_minimap(&self) -> &MinimapSnapshot {
        self.gpu_minimap.as_ref().map(|(_, m)| m).unwrap_or(&self.snapshot.minimap)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes live fields from the UI thread without clobbering local filter state.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot.active_sub = snapshot.active_sub;
        self.snapshot.tab_labels = snapshot.tab_labels;
        self.snapshot.new_label = snapshot.new_label;
        self.snapshot.object_mode_labels = snapshot.object_mode_labels;
        self.snapshot.area_mode_labels = snapshot.area_mode_labels;
        self.snapshot.area_center_label = snapshot.area_center_label;
        self.snapshot.ui_hidden = snapshot.ui_hidden;
        self.snapshot.show_debug_ids = snapshot.show_debug_ids;
        self.snapshot.entry_tree = snapshot.entry_tree;
        self.snapshot.selected_entry = snapshot.selected_entry;
        self.snapshot.has_live_entries = snapshot.has_live_entries;
        self.snapshot.entry_name = snapshot.entry_name;
        self.snapshot.entry_description = snapshot.entry_description;
        self.snapshot.trigger_props = snapshot.trigger_props;
        self.snapshot.trigger_conditions = snapshot.trigger_conditions;
        self.snapshot.trigger_effects = snapshot.trigger_effects;
        self.snapshot.condition_type = snapshot.condition_type;
        self.snapshot.condition_props = snapshot.condition_props;
        self.snapshot.effect_type = snapshot.effect_type;
        self.snapshot.action_palette = snapshot.action_palette;
        self.snapshot.selected_action = snapshot.selected_action;
        self.snapshot.effect_props = snapshot.effect_props;
        self.snapshot.object_select_on_map = snapshot.object_select_on_map;
        self.snapshot.object_props = snapshot.object_props;
        self.snapshot.selected_map_units = snapshot.selected_map_units;
        self.snapshot.area_is_rectangle = snapshot.area_is_rectangle;
        self.snapshot.area_props = snapshot.area_props;
        self.snapshot.status_text = snapshot.status_text;
        if snapshot.minimap.source.to_handle().is_some() || snapshot.minimap.source.gpu_view().is_some() {
            self.snapshot.minimap = snapshot.minimap;
        }
    }

    /// Logical rectangles occupied by visible Trigger Editor panels (`y = 447..768`) so `iced_ui::offer` lets 3D map
    /// clicks pass through to the upper viewport (`y = 0..447`).
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        if self.snapshot.ui_hidden {
            vec![scale_rect(RECT_SHOW_UI_BTN, size)]
        } else {
            vec![scale_rect(RECT_WORKBENCH, size)]
        }
    }

    /// Applies a widget [`Message`] and returns safe [`Action`]s for the UI thread.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match msg {
            Message::SelectSubScreen(sub) => {
                self.snapshot.active_sub = sub;
                vec![Action::ScenarioControlEvent { control: sub.tab_control_id(), event: EE_SCREENS_SE_SHOW_TAB }]
            }
            Message::SwitchFormTab(idx) => vec![Action::TriggerControl(CTL_TAB_BASE + idx as u32)],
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
                vec![Action::SelectListLine {
                    control: CTL_CONDITION_TYPE_COMBO,
                    line: ty.combo_index(),
                    event: Some(EE_SCREENS_SE_CHANGE_CONDITION_TYPE),
                }]
            }
            Message::SelectEffectType(ty) => {
                self.snapshot.effect_type = ty;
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

    /// Builds the iced element tree for the Trigger / Condition / Effect / Action sub-dialogs at `size`, matching the
    /// original double-`scenpart.png` parchment layout (`y = 447..606` + `y = 606..768`) with `y = 0..447` 100%
    /// transparent over the 3D world.
    pub fn view<'a, R: UiRenderer + 'static>(&'a self, size: Size) -> Element<'a, Message, R> {
        let sx = (size.width / DESIGN.width).max(0.5);
        let sy = (size.height / DESIGN.height).max(0.5);
        let editor_skin = EditorWidgetSkin {
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: (11.5 * sy).clamp(9.5, 16.0),
            row_height: (20.0 * sy).clamp(16.0, 28.0),
            indent_px: (10.0 * sx).clamp(6.0, 18.0),
            ..EditorWidgetSkin::default()
        };

        if self.snapshot.ui_hidden {
            let show_rect = scale_rect(RECT_SHOW_UI_BTN, size);
            let btn = FlatButton::new(flat_btn_skin(sy, true), "et_btn_show_ui", "Show Triggers")
                .on_press(Message::ToggleHideUi);
            return Stack::new().width(Length::Fill).height(Length::Fill).push(place_rect(show_rect, btn)).into();
        }

        let font = theme::sans(iced_core::font::Weight::Normal);
        let text_sz = (11.0 * sy).clamp(8.5, 15.0);
        let gold = Color::from_rgb8(245, 225, 145);
        let place = |x: f32, y: f32, w: f32, h: f32, el: Element<'a, Message, R>| -> Element<'a, Message, R> {
            place_rect(Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy }, el)
        };

        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(32);

        // 1. Upper `scenpart.png` panel (`y = 448..610`, exact 162px tile height starting at y=448 per
        //    `editor_trigx.rs:294`; the lower panel drawn next at `y = 606..768` cleanly covers rows 606..610).
        layers.push(place_rect(
            Rectangle { x: 0.0, y: 448.0 * sy, width: size.width, height: 162.0 * sy },
            image::Image::new(self.assets.chrome.panel_bg.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        ));

        // 2. Lower `scenpart.png` panel (`y = 606..768`)
        layers.push(place_rect(
            scale_rect(RECT_BOTTOM_PANEL, size),
            image::Image::new(self.assets.chrome.panel_bg.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        ));

        // 3. Five trigger sub-tab buttons (`Trigger`, `Condition`, `Effect`, `Object`, `Area`) at exact
        //    `editor_trigx.rs:1482-1485` coords (`left = k * 60 + 4, y = 458..477`, 58x20, bg 0.4)
        for (i, sub) in TriggerSubScreen::ALL.into_iter().enumerate() {
            let active = self.snapshot.active_sub == sub;
            let skin = FlatButtonSkin {
                background: Color::from_rgba(0.0, 0.0, 0.0, 0.40),
                pressed_background: Color::from_rgba(0.0, 0.0, 0.0, 0.65),
                border_color: if active { Color::from_rgba(0.75, 0.75, 0.75, 0.65) } else { Color::TRANSPARENT },
                font,
                text_size: text_sz,
                text_color: gold,
                focus_color: theme::BUTTON_FOCUS_COLOR,
            };
            layers.push(place(
                4.0 + i as f32 * 60.0,
                458.0,
                58.0,
                20.0,
                FlatButton::new(skin, sub.probe_key(), self.snapshot.tab_labels[i].as_str())
                    .on_press(Message::SelectSubScreen(sub))
                    .into(),
            ));
        }

        // 4. Entry list box (`editor_tscreen.rs:158`: x = 4..304, y = 480..585)
        let entry_box: Element<'_, Message, R> = if self.snapshot.has_live_entries {
            TreeView::new(
                editor_skin.clone(),
                "et_entry_tree",
                &self.snapshot.entry_tree,
                self.snapshot.selected_entry,
                Message::TreeSelect,
                Message::TreeToggle,
            )
            .view::<R>()
        } else {
            ProbeWrap::new(
                "et_entry_tree",
                "Entries",
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.40))),
                        border: Border {
                            color: Color::from_rgba(0.75, 0.75, 0.75, 0.65),
                            width: 1.0,
                            radius: 0.0.into(),
                        },
                        ..container::Style::default()
                    }),
            )
            .into()
        };
        layers.push(place(4.0, 480.0, 300.0, 105.0, entry_box));

        // 4b. Side buttons right of the entry list (`editor_tscreen.rs:183-194`, `editor_shells.rs:536-548`:
        //     priority up, priority down, debug IDs checkbox at x = 305, y = 500/520/540, 20x19)
        let up_btn = button(
            image::Image::new(self.assets.chrome.scroll_up.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::EntryToolbar(EntryToolbarOp::PriorityUp));
        layers.push(place(305.0, 500.0, 20.0, 19.0, ProbeWrap::new("et_btn_up", "Up", up_btn).into()));

        let down_btn = button(
            image::Image::new(self.assets.chrome.scroll_down.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::EntryToolbar(EntryToolbarOp::PriorityDown));
        layers.push(place(305.0, 520.0, 20.0, 19.0, ProbeWrap::new("et_btn_down", "Down", down_btn).into()));

        let ids_icon = if self.snapshot.show_debug_ids {
            &self.assets.chrome.controls.checkbox.checked
        } else {
            &self.assets.chrome.controls.checkbox.unchecked
        };
        let ids_btn = button(
            image::Image::new(ids_icon.clone()).width(Length::Fill).height(Length::Fill).content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::EntryToolbar(EntryToolbarOp::ShowDebugIds));
        layers.push(place(305.0, 540.0, 20.0, 19.0, ProbeWrap::new("et_chk_debug_ids", "Show IDs", ids_btn).into()));

        // 5. `New` button (`editor_tscreen.rs:132`: x = 4..94, y = 586..606, 90x20)
        let new_skin = FlatButtonSkin {
            background: Color::from_rgba(0.0, 0.0, 0.0, 0.40),
            pressed_background: Color::from_rgba(0.0, 0.0, 0.0, 0.70),
            border_color: Color::from_rgba(0.65, 0.65, 0.65, 0.6),
            font,
            text_size: text_sz,
            text_color: gold,
            focus_color: theme::BUTTON_FOCUS_COLOR,
        };
        layers.push(place(
            4.0,
            586.0,
            90.0,
            20.0,
            FlatButton::new(new_skin, "et_btn_new", self.snapshot.new_label.as_str())
                .on_press(Message::EntryToolbar(EntryToolbarOp::New))
                .into(),
        ));

        // 6. Right-side detail editor (only shown when entries exist, matching toolkit blank parchment on empty scenario)
        if self.snapshot.has_live_entries {
            let detail: Element<'a, Message, R> = match self.snapshot.active_sub {
                TriggerSubScreen::Triggers => self.view_triggers_pane::<R>(sx, sy, &editor_skin),
                TriggerSubScreen::Conditions => self.view_conditions_pane::<R>(sx, sy, &editor_skin),
                TriggerSubScreen::Effects => self.view_effects_pane::<R>(sx, sy, &editor_skin),
                TriggerSubScreen::Objects => self.view_objects_pane::<R>(sx, sy, &editor_skin),
                TriggerSubScreen::Areas => self.view_areas_pane::<R>(sx, sy, &editor_skin),
            };
            layers.push(place(328.0, 454.0, 688.0, 148.0, detail));
        }

        // 7. Bottom-left 7 tab icons + Civ Builder + bottom-right 6 toolbar icons (`se buttons.png`)
        layers.extend(scenario_editor::view_editor_icon_strip::<Message, R>(
            &self.assets.chrome,
            sx,
            sy,
            Some(4),
            Message::SwitchFormTab,
            Message::BackToEditor,
            |act| match act {
                ToolbarAction::MenuExit => Message::BackToEditor,
                _ => Message::BackToEditor,
            },
        ));

        // 8. Bottom-right minimap (`854.16..1024, 598.16..768`) + Hide-UI corner checkbox (`850, 718, 18x18`)
        layers.push(scenario_editor::view_editor_minimap::<Message, R>(size, self.active_minimap()));
        let hide_ui_icon = if self.snapshot.ui_hidden {
            &self.assets.chrome.controls.checkbox.unchecked
        } else {
            &self.assets.chrome.controls.checkbox.checked
        };
        let hide_ui_btn = button(
            image::Image::new(hide_ui_icon.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::ToggleHideUi);
        layers.push(place(851.0, 719.0, 16.0, 16.0, ProbeWrap::new("et_chk_hide_ui", "Hide UI", hide_ui_btn).into()));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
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
            iced_widget::scrollable(
                column![
                    cond_header,
                    column(cond_slots).spacing(3.0 * sy),
                    eff_header,
                    column(eff_slots).spacing(3.0 * sy),
                ]
                .spacing(4.0 * sy),
            )
            .width(Length::Fill)
            .height(Length::Fill),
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
                    self.snapshot.object_mode_labels[0].as_str(),
                )
                .on_press(Message::SetObjectSelectOnMap(true)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
            container(
                FlatButton::new(
                    flat_btn_skin(sy, !self.snapshot.object_select_on_map),
                    "et_obj_mode_spec",
                    self.snapshot.object_mode_labels[1].as_str(),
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
                    self.snapshot.area_mode_labels[0].as_str(),
                )
                .on_press(Message::SetAreaMode(true)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
            container(
                FlatButton::new(
                    flat_btn_skin(sy, !self.snapshot.area_is_rectangle),
                    "et_area_mode_town",
                    self.snapshot.area_mode_labels[1].as_str(),
                )
                .on_press(Message::SetAreaMode(false)),
            )
            .width(Length::Fixed(140.0 * sx))
            .height(Length::Fixed(22.0 * sy)),
            Space::new().width(Length::Fill),
            container(
                FlatButton::new(
                    flat_btn_skin(sy, false),
                    "et_area_center_cam",
                    self.snapshot.area_center_label.as_str()
                )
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
