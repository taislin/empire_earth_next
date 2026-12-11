//! The game's screens on the UI toolkit (docs/RUST_PLAN.md "R6 game screens").
//!
//! The game's forms are the UI database's (`dbuiforms`, `dbuicontrols`); what makes them the game's screens is the
//! event classes the C++ hangs on their controls (`src/Empire Earth/UI Events`, `User Interface Thread`). Those
//! classes keep their objects, the controls and every call into the toolkit and the simulation; their decisions move
//! here as functions over plain values, each pinned by a golden trace of the unmodified unit.
//!
//! - [`settings`]: the game settings form (form 5): the graphics quality presets, the video tab's controls from the
//!   settings, the port's value combo boxes, the values `ApplySettings` takes from the controls, the audio and
//!   interface tabs' conversions.
//! - [`lobby`]: the game lobby (form 0x1a: the random map setup and the multiplayer staging screen): the player
//!   rows' controls, type menus, names and colours.
//! - [`lobby_form`]: the lobby whole (form 26 and its load screens): its events, state and every toolkit and game
//!   call, over the C++ host.
//! - [`lobby_options`]: the lobby's game options (what is shown and editable), the option events' messages and
//!   the start check.
//! - [`splash`]: the loading screen whole (form 23: its open event over the C++ host).
//! - [`single_player`]: the single player screen (form 6): the random map's slot table; the player name check
//!   (`EEIsValidName`) it shares with the multiplayer screens.
//! - [`cursor`]: the main game form's mouse cursor over a unit (`UpdateCursorKind` and its five decisions) over
//!   one host op per world read.
//! - [`command_panel`]: the in-game command panel: its layout (which buttons show where), each button's
//!   availability and icon, its tooltip's plan and the targeting modes of its commands.
//! - [`settings_form`]: the game settings form whole (its events, state and every toolkit and engine call, over the
//!   C++ host).
//! - [`campaign_editor`]: the campaign editor's events whole (form 24: its events and its questions' answers over
//!   the C++ host and the editor's C++ model).
//! - [`campaign_model`]: the campaign editor's model whole (the original's `EECampaignEditorBehavior`) over the
//!   edited campaign and the files.
//! - [`custom_campaign`]: the custom campaign form whole (its events over the C++ host).
//! - [`civ_builder`]: the civilization builder's events whole (its form's and dialogs' control events, the form's
//!   open and close events; the builder's ops over [`civ_whole`]).
//! - [`civ_whole`]: the civilization builder whole (its forms' helpers, the timer, its files' writing, its open,
//!   close, buys, returns, loads, deletes and accept) with [`civ_edit`] (the edited civilization, the creator) and
//!   [`civ_list`] (the upgrade list box's logic), over one C++ host.
//! - [`civ_choice`]: the in-game civilization choice form whole (form 35: the predefined civilizations, over the C++
//!   host; the posted loads' files by slot).
//! - [`debug_sound`]: the debug sound panel whole (form 22: its sliders' events over the C++ host).
//! - [`dialog`]: the game's message box (`EEUIFError`: each kind's buttons and controls, its layout on open), over
//!   the C++ host.
//! - [`diplomacy`]: the diplomacy form whole (form 27: its events and tribute helpers over the C++ host; the players
//!   as records).
//! - [`post_game`]: the post-game summary whole (form 25: its graphs, bars and stars, the stats server's reports,
//!   over the C++ host; the statistics as records).
//! - [`save_load`]: the load and save screens whole (the in-game save and load forms, the single player and scenario
//!   load forms).
//! - [`scenario_editor`]: the scenario editor's events (its trigger tab's buttons, the object, area, condition,
//!   effect and trigger screens' events), over the editor's C++ objects.
//! - [`scenario_screens`]: the campaign scenario select form and the scenario intro form whole.
//! - [`chat_log`]: the chat log whole (its last 40 lines, saved with the game; the file through the C++ host).
//! - [`chat`]: the in-game chat form and the chat log form's events whole (forms 18 and 29, over the C++ host).
//! - [`factories`]: the UI manager's control-event factories (one table in their registration order) and its
//!   form-event factory.
//! - [`frame`]: the framed form background's draw (`EEUIBGenericBackground`: the tinted panel, the edges, corners
//!   and side ornaments), over the C++ host.
//! - [`game_view`]: the screens' read view of the game (the settings, the session, the world, the players, the
//!   campaign and intro managers: one C++ fill per group at the read), the sound objects' ops on their Rust objects.
//! - [`hot_keys`]: the main game form's hot key events whole (the control groups, the unit selection keys, the closest
//!   aircraft; the player's units as records).
//! - [`main_game`]: the main game form's events whole (form 11: its buttons' and hot keys' events, the formation
//!   change, over the C++ host).
//! - [`actions`]: the UI thread's action, undo and redo queues (`EEUserInterface`: post, run, undo, redo; the actions
//!   C++ objects held as handles).
//! - [`camera`]: the camera, scroll and zoom events whole (the main game form's and the scenario editor's: the free
//!   camera's turns, the arrow keys, the zoom keys, the wheel, the grab scroll with its per-form record).
//! - [`main_game_options`]: the in-game options menu whole (form 28: its events over the C++ host).
//! - [`menus`]: the out-of-game menus whole (the main menu, the editors' sub-menu, the single player screen): their
//!   events' codes, the control-event table and one dispatcher over the host's toolkit and game calls.
//! - [`editor_actions`]: the scenario editor's actions over a world-edit host: the terrain, elevation and bulldozer
//!   paints' queued areas and runs, the trigger area's rectangle.
//! - [`editor_elevation`]: the scenario editor's elevation tab whole in Rust (`EEUIFSEElevation`).
//! - [`editor_terrain`]: the scenario editor's terrain tab whole in Rust (`EEUIFSETerrain`, its lists' events, the
//!   paint radios' `Check` and the paint area's `CreatePaintAction`; the lists' draws stay C++).
//! - [`editor_brush`]: the scenario editor's brush size group's controls and highlight square (`EEUIFSEBrushGroup`).
//! - [`editor_form`]: the scenario editor's main form whole in Rust (`EEUIFScenarioEditor`): its controls, tabs,
//!   selection, keys and the trigger-only save's report over the scenario's records.
//! - [`editor_subscreens`]: the scenario editor's trigger tab condition and effect screens whole in Rust
//!   (`EESETSCondition`, `EESETSEffect`): their title and type combo box, store, load, names and type switch.
//! - [`editor_conditions`]: the scenario editor's condition types whole in Rust (`EESETSConditionType` and its
//!   seven `EESETSCT*` classes) over the effect types' generic host, by the condition screen's controls.
//! - [`editor_effects`]: the scenario editor's effect types whole in Rust (`EESETSEffectType` and every `EESETSET*`
//!   class: [`editor_effects_object`], [`editor_effects_player`], [`editor_effects_more`]) over one generic host of
//!   the effect screen's controls by array and index.
//! - [`editor_object`]: the scenario editor's trigger tab object screen whole in Rust (`EESETSObject`): its controls,
//!   modes, filters, store, load and generated names.
//! - [`editor_players`]: the scenario editor's player tab whole in Rust (`EESEPlayerScreen`, its player rows and
//!   game options page): the controls it makes as tables, its pages, rows, diplomacy grid, load and store.
//! - [`editor_trigger`]: the scenario editor's trigger tab trigger screen whole in Rust (`EESETSTrigger`): its
//!   controls, condition and effect rows, operators, store and load.
//! - [`editor_trigx`]: the trigger tab family's host ops that were C++ statement sequences (the generic effect and
//!   condition host, the object, trigger, area and instructions screens, the trigger tab, the place fills, the tech
//!   names), composed of single C++ statements (`ee_screenscpp_seetx` .. `_seinx`).
//! - [`editor_tscreen`]: the scenario editor's trigger tab whole in Rust (`EESETriggerScreen`): its controls, entry
//!   list and buttons, sub-tabs, the open entry's store and load.
//! - [`editor_groups`]: the scenario editor's seven tab groups as Rust objects (once `EEUIFSEMainGroup` and its
//!   subclasses): the table of their classes' slots; the editor form's slots hold the groups.
//! - [`editor_tsubs`]: the trigger tab's five sub-screens as one Rust record (once `EESETSBaseObject` and its five
//!   subclasses): their selections and the table of their slots.
//! - [`editor_unit`]: the scenario editor's unit tab whole in Rust (`EESEUnit`): its controls, palettes, sorts and
//!   owners and the class list they fill, the cargo, the unit, wall and gate placement state, the mouse and keys.
//! - [`editor_whole`]: the scenario editor's actions whole in Rust behind one C++ action (`EESEARust`): save, test,
//!   exit, quick save, the tech lists, the rotation, the trigger area, the blank map (the elevation file's heights)
//!   and the random map, the wall and gate placements, the unit placement and move ([`editor_place`]).
//! - [`panel_groups`]: the main game form's statistics, chat, diplomacy, options and civilization builder panel
//!   groups (one C++ class `EEUIFMGGRust` by kind): the statistics' texts.
//! - [`unit_hack`]: the main game form's developer unit hack whole in Rust (the placeable classes' sorted list,
//!   the object combo box, the class reload, the Shift/Ctrl placement).
//! - [`status_button`]: the main game form's command buttons' presses (`ButtonUp`, `Command`, `MouseRButtonUp`)
//!   over the C++ host.
//! - [`ui_game`]: the UI thread's game starts (the scenario tests, a saved game's load) and its loop (`Run`)
//!   over the C++ host.
//! - [`mini_map`]: the mini map control's `CopyData` numbers, `DrawPolygons`' plan, `Update`'s numbers, the
//!   left release and drag over the C++ host.
//! - [`ui_manager`]: the game's UI manager's constructor work (the port's controls), `StartScenarioEditor`,
//!   `UpdateKeyboard`, `UpdateMouse` over the C++ host.
//! - [`ui_thread`]: the UI thread's message switch (`EEUserInterface::HandleMessage`) and the game window's event
//!   handler (`HandleEvent`, with its statics) over the C++ host.
//! - [`hud`]: the in-game HUD's status box: the attribute texts (base+bonus), the armor attributes' values,
//!   `Fill`'s attribute icons and bars, `Refresh`'s texts, bars and the carried resource's icon.
//! - [`status_box`]: the status box's `Fill`, `Refresh`, `UpdateQueuedCounts`, `LoadIcons` (its icon cells) over
//!   the C++ host.
//! - [`icon_bar`]: the selected-units icon bar whole (its state, refill, snapshot, drawing and clicks) over the
//!   C++ host.
//! - [`portrait`]: the selected unit's portrait's bars, level, drawing, tooltip and click over the C++ host.
//! - [`hud_ctl`]: the game's controls whole on Rust records (`EEUIRustControl`'s subclasses) and their one host:
//!   [`ping`] (the lobby's ping meter), [`chat_line`] (a chat display line), [`select_units`] (the box selection),
//!   [`command_units`] (the right-drag command and its facing arrow).
//! - [`main_group`]: the main game form's main panel group (the shown unit, its refresh and update, a command
//!   button, the airport's buttons) over the C++ host.
//! - [`mouse_modes`]: the main game form's mouse modes (targets, placements, orders, the normal mode's starts)
//!   and the wall and gate placements' mouse over the main form's host.
//! - [`upgrade`]: the improvement button's availability, tooltip, presses and cost update over the C++ host.
//! - [`game_actions`]: the game's actions whole (`EEARust`: the click, lasso, build, calamity, camera, mini map,
//!   edge scroll, chat line, join or host, migration, pause, saves, quick save/load...) over one C++ host.

pub mod actions;
#[cfg(not(test))]
pub(crate) mod actions_ffi;
pub mod camera;
#[cfg(not(test))]
mod camera_ffi;
pub mod campaign_editor;
#[cfg(not(test))]
pub(crate) mod campaign_editor_ffi;
pub mod campaign_model;
#[cfg(not(test))]
mod campaign_model_ffi;
pub mod chat;
#[cfg(not(test))]
pub(crate) mod chat_ffi;
pub mod chat_line;
pub mod chat_log;
#[cfg(not(test))]
pub(crate) mod chat_log_ffi;
pub mod civ_builder;
#[cfg(not(test))]
pub(crate) mod civ_builder_ffi;
pub mod civ_builder_model;
pub mod civ_choice;
#[cfg(not(test))]
pub(crate) mod civ_choice_ffi;
pub mod civ_edit;
pub mod civ_list;
pub mod civ_whole;
#[cfg(not(test))]
pub(crate) mod civ_whole_ffi;
pub mod command_panel;
mod command_panel_ffi;
pub mod command_units;
pub mod cpp_events;
pub mod cursor;
#[cfg(not(test))]
mod cursor_ffi;
pub mod custom_campaign;
pub mod debug_sound;
#[cfg(not(test))]
mod debug_sound_ffi;
pub mod dialog;
pub mod diplomacy;
#[cfg(not(test))]
pub(crate) mod diplomacy_ffi;
pub mod editor_actions;
#[cfg(not(test))]
pub(crate) mod editor_actions_ffi;
pub mod editor_area;
#[cfg(not(test))]
pub(crate) mod editor_area_ffi;
pub mod editor_brush;
mod editor_calls;
pub mod editor_conditions;
pub mod editor_controls;
#[cfg(test)]
mod editor_cpp_consts_tests;
pub(crate) mod form_managers;
// the game UI's numbers against the C++ headers' (once its static_asserts)
mod editor_direct;
pub mod editor_effects;
#[cfg(not(test))]
mod editor_effects_ffi;
mod editor_effects_ids;
pub mod editor_effects_more;
pub mod editor_effects_object;
pub mod editor_effects_player;
#[cfg(test)]
mod editor_effects_tests;
pub mod editor_elevation;
#[cfg(not(test))]
mod editor_elevation_ffi;
pub mod editor_events;
pub mod editor_form;
#[cfg(not(test))]
pub(crate) mod editor_form_ffi;
pub mod editor_groups;
#[cfg(not(test))]
pub(crate) mod editor_groups_ffi;
#[cfg(not(test))]
pub(crate) mod editor_hosts;
pub mod editor_ids;
pub mod editor_instructions;
#[cfg(not(test))]
mod editor_instructions_ffi;
pub mod editor_map;
#[cfg(not(test))]
mod editor_map_ffi;
#[cfg(not(test))]
mod editor_more_direct;
pub mod editor_object;
#[cfg(not(test))]
mod editor_object_ffi;
pub mod editor_place;
pub mod editor_players;
#[cfg(not(test))]
pub(crate) mod editor_players_ffi;
pub mod editor_seax;
#[cfg(not(test))]
mod editor_seax_ffi;
#[cfg(not(test))]
mod editor_seax_more;
#[cfg(not(test))]
mod editor_seax_native;
pub mod editor_sefmx;
#[cfg(not(test))]
mod editor_sefmx_direct;
pub mod editor_selt;
#[cfg(not(test))]
pub(crate) mod editor_selt_direct;
#[cfg(not(test))]
mod editor_selt_ffi;
pub mod editor_sepl;
pub mod editor_seplx;
#[cfg(not(test))]
mod editor_setlb_direct;
pub mod editor_setnx;
pub mod editor_seunx;
#[cfg(not(test))]
mod editor_seunx_direct;
#[cfg(not(test))]
mod editor_shells;
mod editor_sorted;
pub mod editor_subscreens;
#[cfg(not(test))]
pub(crate) mod editor_subscreens_ffi;
pub mod editor_tabsx;
pub mod editor_tech;
pub mod editor_terrain;
#[cfg(not(test))]
pub(crate) mod editor_terrain_ffi;
pub mod editor_trigger;
#[cfg(not(test))]
mod editor_trigger_ffi;
pub mod editor_trigx;
#[cfg(not(test))]
pub(crate) mod editor_trigx_ffi;
pub mod editor_tscreen;
#[cfg(not(test))]
pub(crate) mod editor_tscreen_ffi;
pub mod editor_tsubs;
pub mod editor_unit;
#[cfg(not(test))]
pub(crate) mod editor_unit_ffi;
pub mod editor_whole;
#[cfg(not(test))]
pub(crate) mod editor_whole_ffi;
pub(crate) mod editor_world;
pub mod factories;
pub mod frame;
#[cfg(not(test))]
mod frame_ffi;
pub mod game_actions;
#[cfg(test)]
mod game_actions_cpp_consts_tests;
#[cfg(not(test))]
pub(crate) mod game_actions_ffi;
#[cfg(test)]
mod game_actions_golden;
pub mod game_actions_host;
#[cfg(test)]
mod game_actions_tests;
#[cfg(test)]
mod hud_cpp_consts_tests;
// the moved C++ host cases (UI lane round 7) and their one-statement C++ shims
pub(crate) mod backgrounds_calls;
pub(crate) mod campaign_model_calls;
pub(crate) mod command_units_calls;
pub(crate) mod game_calls;
pub(crate) mod game_calls_more;
pub(crate) mod game_cpp;
pub(crate) mod game_texts;
pub mod game_view;
pub(crate) mod game_view_calls;
#[cfg(not(test))]
mod game_view_ffi;
pub mod hot_keys;
#[cfg(not(test))]
mod hot_keys_ffi;
pub mod hud;
pub mod hud_ctl;
#[cfg(not(test))]
mod hud_ctl_ffi;
pub(crate) mod hud_direct;
pub mod hud_draw;
// the game UI classes' members as Rust records (round 15)
pub mod hud_fields;
pub(crate) mod hud_sends;
pub(crate) mod hud_views;
pub mod icon_bar;
#[cfg(not(test))]
mod icon_bar_ffi;
pub mod lobby;
pub mod lobby_form;
#[cfg(not(test))]
pub(crate) mod lobby_form_ffi;
pub mod lobby_model;
pub mod lobby_options;
pub mod main_form;
pub(crate) mod main_form_calls;
#[cfg(not(test))]
pub(crate) mod main_form_ffi;
pub mod main_form_fields;
pub mod main_game;
#[cfg(not(test))]
pub(crate) mod main_game_ffi;
pub mod main_game_options;
#[cfg(not(test))]
pub(crate) mod main_game_options_ffi;
pub mod main_group;
pub(crate) mod main_group_calls;
#[cfg(not(test))]
pub(crate) mod main_group_ffi;
pub mod menus;
pub(crate) mod mini_map_calls;
pub mod mouse_modes;
// imports the C++ host's toolkit and game calls (UI Events/EEScreens.cpp), absent from a test binary
#[cfg(not(test))]
pub(crate) mod menus_ffi;
pub mod mini_map;
#[cfg(not(test))]
pub(crate) mod mini_map_ffi;
pub mod panel_groups;
#[cfg(not(test))]
mod panel_groups_ffi;
pub mod ping;
// the message box's Display inputs, absent from a test binary
#[cfg(not(test))]
pub(crate) mod dialog_inputs_ffi;
// the wall and gate placements' start and end, absent from a test binary
#[cfg(not(test))]
pub(crate) mod placement_ffi;
// the screens' question answers (the C++ question shims' callbacks), absent from a test binary
pub mod portrait;
#[cfg(not(test))]
pub(crate) mod portrait_ffi;
pub mod post_game;
#[cfg(not(test))]
pub(crate) mod post_game_ffi;
#[cfg(not(test))]
pub(crate) mod question_answers_ffi;
pub mod save_load;
#[cfg(not(test))]
pub(crate) mod save_load_ffi;
pub mod scenario_editor;
#[cfg(not(test))]
pub(crate) mod scenario_editor_ffi;
pub mod scenario_screens;
#[cfg(not(test))]
pub(crate) mod scenario_screens_ffi;
// the C++ objects the shims keep between calls (the files' scratch statics), Rust-owned slots
pub mod scratch;
pub mod select_units;
pub mod settings;
pub mod settings_form;
#[cfg(not(test))]
pub(crate) mod settings_form_ffi;
// TEST ONLY: the SGVW trace of the screens' and the editor's game reads (EE_SGVW)
pub(crate) mod sgvw;
// the shells' moved host cases (UI lane round 7)
pub(crate) mod display_modes;
pub(crate) mod hud_bodies;
#[cfg(not(test))]
pub(crate) mod hud_bodies_ffi;
pub(crate) mod hud_more;
#[cfg(not(test))]
pub(crate) mod hud_more_ffi;
pub(crate) mod shell_calls;
pub(crate) mod shell_factories;
// the generic C++ shells' kinds (UI cluster round 3: the game's control classes whose C++ classes are gone)
pub mod shells;
pub mod shells_chat;
pub mod shells_dialog;
pub mod shells_editor;
#[cfg(not(test))]
pub(crate) mod shells_ffi;
// the game's list box kinds' overrides (ee_ui listobj.rs EeUiListKind; LLE/UI round 9)
/// UIControl's once-virtual members' game kinds (LLE/UI round 11).
#[cfg(not(test))]
pub(crate) mod ctl_slots;
#[cfg(not(test))]
pub mod list_kinds;
pub mod shells_files;
pub mod shells_icon_bar;
pub mod shells_paint;
pub mod shells_saved;
pub mod shells_seditor;
pub mod shells_tech;
pub mod shells_unit;
pub mod single_player;
pub(crate) mod single_player_ffi;
pub mod splash;
#[cfg(not(test))]
mod splash_ffi;
pub mod status_box;
#[cfg(not(test))]
mod status_box_ffi;
pub mod status_button;
#[cfg(not(test))]
mod status_button_ffi;
// the screens' toolkit ops on the toolkit's Rust objects (ee_ui direct.rs), before menus_ffi's C++ hop
#[cfg(not(test))]
pub(crate) mod ae_direct;
pub(crate) mod area_effect_capture;
#[cfg(not(test))]
pub(crate) mod area_effect_ffi;
pub(crate) mod area_effect_host;
pub(crate) mod area_effect_lists;
pub(crate) mod area_effect_manager;
pub(crate) mod area_effect_obj;
pub(crate) mod area_effect_running;
pub(crate) mod civ_capture;
#[cfg(not(test))]
pub(crate) mod civ_direct;
#[cfg(not(test))]
pub(crate) mod civ_direct2;
pub(crate) mod civ_file_calls;
pub(crate) mod civ_host;
pub mod civ_list_state;
pub(crate) mod civ_load;
pub(crate) mod civ_manager_calls;
#[cfg(not(test))]
pub(crate) mod civ_manager_ffi;
pub(crate) mod civ_manager_obj;
pub(crate) mod command_units_ops;
#[cfg(not(test))]
pub(crate) mod cpp_direct;
#[cfg(not(test))]
pub(crate) mod cu_direct;
pub(crate) mod cursor_calls;
pub(crate) mod dialog_calls;
#[cfg(not(test))]
pub(crate) mod es_direct;
#[cfg(not(test))]
pub(crate) mod fs_direct;
#[cfg(not(test))]
pub(crate) mod gfx_direct;
pub(crate) mod icon_bar_ops;
#[cfg(not(test))]
pub(crate) mod input_direct;
pub(crate) mod lobby_calls;
#[cfg(not(test))]
pub(crate) mod mm_direct;
pub(crate) mod obj_direct;
#[cfg(not(test))]
pub(crate) mod player_direct;
pub(crate) mod portrait_calls;
pub(crate) mod post_game_calls;
pub(crate) mod sci_calls;
#[cfg(not(test))]
pub(crate) mod scr_direct;
pub(crate) mod scr_rec;
pub(crate) mod screens_calls;
pub(crate) mod screens_more_calls;
pub(crate) mod select_units_ops;
pub(crate) mod status_bar_calls;
pub(crate) mod status_box_calls;
pub(crate) mod status_button_calls;
pub(crate) mod str_direct;
#[cfg(not(test))]
pub(crate) mod tech_direct;
pub(crate) mod texts_calls;
#[cfg(not(test))]
pub(crate) mod tk_direct;
mod toolkit;
#[cfg(not(test))]
pub(crate) mod ui14a_direct;
#[cfg(test)]
pub(crate) mod ui14a_direct {
    #[allow(dead_code)]
    pub(crate) fn sh_paint_area(_paint: usize, _left: i32, _top: i32, _right: i32, _bottom: i32) -> i64 {
        0
    }
}
#[cfg(not(test))]
pub(crate) mod ui15a_direct;
pub(crate) mod ui_calls;
#[cfg(not(test))]
mod ui_calls_ffi;
#[cfg(not(test))]
pub(crate) mod ui_direct;
pub mod ui_game;
pub(crate) mod ui_game_calls;
#[cfg(not(test))]
pub(crate) mod ui_game_ffi;
pub(crate) mod ui_helpers;
pub mod ui_ids;
#[cfg(not(test))]
pub(crate) mod ui_make;
pub mod ui_manager;
pub(crate) mod ui_manager_calls;
#[cfg(not(test))]
pub(crate) mod ui_manager_ffi;
pub(crate) mod ui_message_calls;
pub mod ui_objects;
#[cfg(not(test))]
pub(crate) mod ui_objects_ffi;
#[cfg(not(test))]
pub(crate) mod uit_dialog;
pub(crate) mod uit_direct;
#[cfg(not(test))]
pub(crate) mod uit_globals;
#[cfg(not(test))]
pub(crate) mod uit_lobby;
#[cfg(not(test))]
pub(crate) mod uit_pick;
#[cfg(not(test))]
pub(crate) mod uit_sound;
#[cfg(not(test))]
pub(crate) mod uit_world;
#[cfg(not(test))]
pub(crate) use ui_objects_ffi::post_if_ui;
pub mod ui_thread;
#[cfg(not(test))]
pub(crate) mod ui_thread_ffi;
pub mod unit_hack;
pub(crate) mod unit_hack_calls;
pub mod upgrade;
pub(crate) mod upgrade_calls;
#[cfg(not(test))]
mod upgrade_ffi;
pub(crate) mod upgrade_ops;
