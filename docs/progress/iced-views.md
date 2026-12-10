# Iced UI View Inventory

Source of truth: [`docs/progress/iced-views.json`](iced-views.json). Verified by `python3 -I tools/iced_view_coverage.py --check`.

- **Total reachable iced views**: 98
- **Covered by live parity milestone**: 95
- **Explicitly excluded (with reason)**: 3
- **Backed by snapshot golden**: 97/98
- **`dbuiforms.csv` forms audited**: 38/38

## Reachable Views

| id | screen | form | view | milestone | golden | simulator_test | exclusion / notes |
|---|---|---|---|---|---|---|---|
| `splash_single_player` | `splash` | 23 | Splash / Loading Screen (Single Player) | `iced:splash` | `splash_single_player` | `splash_tests::pixels_single_player_and_multiplayer` |  |
| `splash_multiplayer` | `splash` | 23 | Splash / Loading Screen (Multiplayer) | `won:host-splash-mp` (+ `won:joiner-splash-mp`) | `splash_multiplayer` | `splash_tests::pixels_single_player_and_multiplayer` |  |
| `main_menu_default` | `main_menu` | 12 | Main Menu | `iced:main-menu` (+ `tour:main-menu`, `tour:settings-closed`) | `main_menu_plain` | `main_menu_tests::pixels_plain_and_hovered` |  |
| `single_player_default` | `single_player` | 6 | Single Player Menu | `iced:single-player` (+ `tour:single-player`) | `single_player_plain` | `single_player_tests::pixels_plain_and_hovered` |  |
| `settings_video` | `settings` | 5 | Game Settings — Video Tab | `iced:settings-video` (+ `tour:settings-video`) | `settings_video` | `settings_tests::pixels_all_three_tabs` |  |
| `settings_audio` | `settings` | 5 | Game Settings — Audio Tab | `iced:settings-audio` (+ `tour:settings-audio`) | `settings_audio` | `settings_tests::pixels_all_three_tabs` |  |
| `settings_interface` | `settings` | 5 | Game Settings — Interface Tab | `iced:settings-interface` (+ `tour:settings-interface`) | `settings_interface` | `settings_tests::pixels_all_three_tabs` |  |
| `settings_in_game` | `settings` | 5 | Game Settings — Opened In Game (Pause Menu) | `iced:settings-in-game` | `settings_video` | `settings_tests::pixels_all_three_tabs` |  |
| `random_map_default` | `random_map` | 26 | Random Map Setup | `iced:random-map-setup` (+ `tour:random-map-setup`) | `random_map_plain` | `random_map_tests::pixels_plain_and_combo_open` |  |
| `random_map_combo_open` | `random_map` | 26 | Random Map Setup — Dropdown Open | `iced:random-map-combo-open` | `random_map_combo_open` | `random_map_tests::pixels_plain_and_combo_open` |  |
| `campaign_picker` | `campaign` | 8 | Play Campaign Picker | `iced:campaign-picker` | `campaign_plain` | `campaign_tests::pixels_plain_and_hovered` |  |
| `campaign_scenario_default` | `campaign_scenario` | 33 | Campaign Scenario Select | `iced:campaign-scenario` | `campaign_scenario_default` | `campaign_scenario_tests::pixels_default_and_hard_difficulty` |  |
| `custom_campaign_default` | `custom_campaign` | 34 | Choose Custom Campaign Dialog | `iced:custom-campaign` | `custom_campaign_first` | `custom_campaign_tests::pixels_first_and_second_selected` |  |
| `scenario_intro_briefing` | `scenario_intro` | 19 | Scenario Intro — Briefing Page | `iced:scenario-intro` | `scenario_intro_briefing` | `scenario_intro_tests::pixels_briefing_and_hints_pages` |  |
| `scenario_intro_hints` | `scenario_intro` | 19 | Scenario Intro — Hints Page | `iced:scenario-intro-hints` | `scenario_intro_hints` | `scenario_intro_tests::pixels_briefing_and_hints_pages` |  |
| `scenario_intro_history` | `scenario_intro` | 19 | Scenario Intro — History Page | `iced:scenario-intro-history` | `scenario_intro_history` | `scenario_intro_tests::pixels_briefing_and_hints_pages` |  |
| `scenario_intro_map` | `scenario_intro` | 19 | Scenario Intro — Map Page | `iced:scenario-intro-map` | `scenario_intro_map` | `scenario_intro_tests::pixels_briefing_and_hints_pages` |  |
| `file_picker_load_game` | `file_picker` | 13 | Load Saved Game Screen | `iced:load-game` | `load_game_plain` | `file_picker_tests::pixels_load_game_and_scenario_picker` |  |
| `file_picker_scenario_picker` | `file_picker` | 20 | Play Scenario Picker Screen | `iced:scenario-picker` | `scenario_picker_plain` | `file_picker_tests::pixels_load_game_and_scenario_picker` |  |
| `save_game_dialog` | `save_game` | 3 | In-Game Save Game Dialog | `iced:save-game` | `save_game_populated` | `save_game_tests::pixels_populated_and_empty` |  |
| `game_tools_default` | `game_tools` | 9 | Game Tools Menu | `iced:game-tools` | `game_tools_plain` | `game_tools_tests::pixels_plain_and_hovered` |  |
| `campaign_editor_default` | `campaign_editor` | 24 | Campaign Editor | `iced:campaign-editor` | `campaign_editor_plain` | `campaign_editor_tests::golden_snapshots_for_campaign_editor` |  |
| `post_game_summary` | `post_game` | 25 | Post-Game Summary — Summary Tab | `iced:post-game` | `post_game_victory_summary` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_timeline` | `post_game` | 25 | Post-Game Summary — Timeline Tab | `iced:post-game-timeline` | `post_game_timeline` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_military` | `post_game` | 25 | Post-Game Summary — Military Tab | `iced:post-game-military` | `post_game_military` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_economy` | `post_game` | 25 | Post-Game Summary — Economy Tab | `iced:post-game-economy` | `post_game_defeat_economy` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_epoch` | `post_game` | 25 | Post-Game Summary — Epoch Tab | `iced:post-game-epoch` | `post_game_epoch` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_society` | `post_game` | 25 | Post-Game Summary — Society Tab | `iced:post-game-society` | `post_game_society` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_misc` | `post_game` | 25 | Post-Game Summary — Misc Tab | `iced:post-game-misc` | `post_game_misc` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `pause_menu_sp` | `pause_menu` | 28 | In-Game Pause / Options Menu (Single Player) | `iced:pause-menu` | `pause_menu_plain` | `pause_menu_tests::pixels_plain_hovered_and_multiplayer` |  |
| `pause_menu_mp` | `pause_menu` | 28 | In-Game Pause / Options Menu (Multiplayer) | `won:host-pause-menu-mp` | `pause_menu_multiplayer` | `pause_menu_tests::pixels_plain_hovered_and_multiplayer` |  |
| `chat_input_player` | `chat_input` | 18 | In-Game Chat Input Popup (Player) | `iced:chat-input` | `chat_input_player` | `chat_input_tests::pixels_player_and_observer_modes` |  |
| `chat_input_observer` | `chat_input` | 18 | In-Game Chat Input Popup (Observer) | `iced:chat-input-observer` | `chat_input_observer` | `chat_input_tests::pixels_player_and_observer_modes` |  |
| `chat_log_dialog` | `chat_log` | 29 | In-Game Chat Log Dialog | `iced:chat-log` | `chat_log_populated` | `chat_log_tests::pixels_populated_and_empty` |  |
| `diplomacy_dialog` | `diplomacy` | 27 | In-Game Diplomacy & Tribute Dialog | `iced:diplomacy` | `diplomacy_active` | `diplomacy_tests::pixels_active_and_cleared_tributes` |  |
| `civ_choice_dialog` | `civ_choice` | 35 | Predefined Civilization Choice Screen | `iced:civ-choice` | `civ_choice_default` | `civ_choice_tests::pixels_default_and_with_cancel_loading` |  |
| `civ_builder_main` | `civ_builder` | 7 | CivBuilder Main Form | `iced:civ-builder` | `civ_builder_main` | `civ_builder_tests::snapshot_main_plain` |  |
| `civ_builder_name_dialog` | `civ_builder` | 15 | CivBuilder New / Rename Civilization Dialog | `iced:civ-name` | `civ_builder_name` | `civ_builder_tests::snapshot_name_dialog` |  |
| `civ_builder_save_dialog` | `civ_builder` | 16 | CivBuilder Save Civilization Dialog | `iced:civ-save` | `civ_builder_save` | `civ_builder_tests::snapshot_save_dialog` |  |
| `civ_builder_load_dialog` | `civ_builder` | 17 | CivBuilder Load Civilization Dialog | `iced:civ-load` | `civ_builder_load` | `civ_builder_tests::snapshot_load_dialog` |  |
| `hud_no_selection` | `hud` | 11 | In-Game HUD — No Selection (Idle) | `iced:hud` (+ `tour:gameplay`) | `hud_idle` | `hud_tests::pixels_idle_selected_and_topbar_states` |  |
| `hud_one_unit` | `hud` | 11 | In-Game HUD — One Unit Selected | `iced:hud-one-unit` | `hud_one_unit` | `hud_tests::pixels_one_unit_several_units_building_and_training_queue` |  |
| `hud_several_units` | `hud` | 11 | In-Game HUD — Several Units Selected | `iced:hud-selected` | `hud_several_units` | `hud_tests::pixels_one_unit_several_units_building_and_training_queue` |  |
| `hud_building` | `hud` | 11 | In-Game HUD — Building Selected (Capitol / Town Center) | `iced:hud-building` | `hud_building` | `hud_tests::pixels_one_unit_several_units_building_and_training_queue` |  |
| `hud_training_queue` | `hud` | 11 | In-Game HUD — Building With Active Training Queue | `iced:hud-training-queue` | `hud_training_queue` | `hud_tests::pixels_one_unit_several_units_building_and_training_queue` |  |
| `editor_default` | `scenario_editor` | — | Scenario Editor — Default Entry Shell | `iced:editor` | `editor_subscreens_map` | `scenario_editor_tests::simulator_clicks_tabs_toolbar_brushes_and_probes_widgets` |  |
| `editor_map_tab` | `editor_subscreens` | — | Scenario Editor — Map Tab | `iced:editor-map-tab` | `editor_subscreens_map` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_subscreens_map` | `editor_subscreens` | — | Scenario Editor — Map Sub-dialog | — | `editor_subscreens_map` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | the toolkit cannot draw it, even forced: the scenario editor's tabs are full views only on Players and Instructions (screens/editor_form.rs EDITOR_TABS full_view; editor_form/tests.rs asserts two), so the toolkit never draws a full-view Map screen; its Map tab is a panel over the world, which iced draws as scenario_editor's Map tab (milestone iced:editor-map-tab). The editor sub-dialogs screen stands in only on full-view tabs (editor_subscreens::is_subscreen_tab); forcing it onto the Map tab would compare an iced full view with the toolkit's panel, another view, so there is no state to force the same on A and B |
| `editor_units_tab` | `scenario_editor` | — | Scenario Editor — Units Tab | `iced:editor-units-tab` | `scenario_editor_units` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` |  |
| `editor_terrain_tab` | `scenario_editor` | — | Scenario Editor — Terrain Tab | `iced:editor-terrain-tab` | `scenario_editor_terrain` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` |  |
| `editor_elevation_tab` | `scenario_editor` | — | Scenario Editor — Elevation Tab | `iced:editor-elevation-tab` | `scenario_editor_elevation` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` |  |
| `editor_triggers_tab` | `editor_triggers` | — | Scenario Editor — Triggers Tab (Triggers Sub-Tab) | `iced:editor-triggers-tab` | `editor_triggers_triggers` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_conditions` | `editor_triggers` | — | Scenario Editor — Triggers > Conditions Sub-Tab | `iced:editor-triggers-conditions` | `editor_triggers_conditions` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_effects` | `editor_triggers` | — | Scenario Editor — Triggers > Effects Sub-Tab | `iced:editor-triggers-effects` | `editor_triggers_effects` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_objects` | `editor_triggers` | — | Scenario Editor — Triggers > Objects Sub-Tab | `iced:editor-triggers-objects` | `editor_triggers_objects` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_areas` | `editor_triggers` | — | Scenario Editor — Triggers > Areas Sub-Tab | `iced:editor-triggers-areas` | `editor_triggers_areas` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_players_tab` | `editor_subscreens` | — | Scenario Editor — Players Tab (Page 1: Resources & Epochs) | `iced:editor-players-tab` | `editor_subscreens_players` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_players_page2` | `editor_subscreens` | — | Scenario Editor — Players > Page 2 (Names, Civilizations, CPU/LOS, AI Engine) | `iced:editor-players-page2` | `editor_subscreens_players_page2` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_players_ai` | `editor_subscreens` | — | Scenario Editor — Players > AI Settings Sub-Page | `iced:editor-players-ai` | `editor_subscreens_players_ai` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_players_options` | `editor_subscreens` | — | Scenario Editor — Players > Game Options & Mutual Diplomacy Sub-Page | `iced:editor-players-options` | `editor_subscreens_players_options` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_areas_tab` | `editor_subscreens` | — | Scenario Editor — Areas Sub-Dialog (Standalone) | — | `editor_subscreens_areas` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | the toolkit cannot draw it, even forced: the scenario editor's tabs are full views only on Players and Instructions (screens/editor_form.rs EDITOR_TABS full_view; editor_form/tests.rs asserts two), so the toolkit never draws a full-view Areas screen; its Triggers tab Areas sub-screen (editor_area.rs EESETSArea) is a panel over the world, which iced draws as editor_triggers' Areas sub-tab (milestone iced:editor-triggers-areas). The editor sub-dialogs screen stands in only on full-view tabs (editor_subscreens::is_subscreen_tab); forcing it onto the Triggers tab would compare an iced full view with the toolkit's panel, another view, so there is no state to force the same on A and B |
| `editor_instructions_tab` | `editor_subscreens` | — | Scenario Editor — Instructions Tab | `iced:editor-instructions-tab` | `editor_subscreens_instructions` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_groups_tab` | `editor_subscreens` | — | Scenario Editor — Groups Sub-Dialog (Standalone) | — | `editor_subscreens_groups` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | the toolkit cannot draw it, even forced: the scenario editor's tabs are full views only on Players and Instructions (screens/editor_form.rs EDITOR_TABS full_view; editor_form/tests.rs asserts two), so the toolkit never draws a full-view Groups screen; its Units tab unit list is a panel over the world, which iced draws as scenario_editor's Units tab (milestone iced:editor-units-tab). The editor sub-dialogs screen stands in only on full-view tabs (editor_subscreens::is_subscreen_tab); forcing it onto the Units tab would compare an iced full view with the toolkit's panel, another view, so there is no state to force the same on A and B |
| `editor_tech_tab` | `editor_subscreens` | — | Scenario Editor — Players > Tech Tree Sub-Page | `iced:editor-tech-tab` | `editor_subscreens_tech` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_hidden_ui` | `editor_triggers` | — | Scenario Editor — Hide UI State | `iced:editor-hidden-ui` | `scenario_editor_hidden_ui` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` |  |
| `won_internet_root` | `won_internet` | 31 | WON Root / Multiplayer Entry Screen (Init Failed: no WON server reachable) | `won:host-lobby-open` (+ `won:joiner-lobby-open`) | `won_internet_root_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `won_internet_login` | `won_internet` | 31 | WON Internet — Login Screen | `won:host-internet-login` | `won_internet_login_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `won_internet_create_account` | `won_internet` | 36 | WON Internet — Create Account Screen | `won:host-internet-create-account` | `won_internet_create_account_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `won_internet_tou` | `won_internet` | 31 | WON Internet — Terms of Use Screen | `won:host-internet-tou` | `won_internet_tou_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `won_internet_credits` | `won_internet` | 31 | WON Internet — Credits Screen | `won:host-internet-credits` | `won_internet_credits_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `won_internet_lobby` | `won_internet` | 32 | WON Internet — Lobby & Rooms Screen | `won:host-internet-lobby` | `won_internet_lobby_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `lan_lobby_browser_host` | `lan_lobby` | 30 | LAN Lobby Browser (Empty / Host View) | `won:host-lan-screen` (+ `won:joiner-lan-screen`) | `lan_lobby_browser` | `lan_lobby_tests::pixels_of_the_browser_the_forms_and_the_game_room` |  |
| `lan_lobby_browser_listed` | `lan_lobby` | 30 | LAN Lobby Browser (Joiner View With Hosted Game) | `won:joiner-lan-list` | `lan_lobby_browser` | `lan_lobby_tests::the_browser_widgets_send_their_messages` |  |
| `lan_lobby_create_modal` | `lan_lobby` | 30 | LAN Lobby — Create Game Modal | `won:host-create-dialog` | `lan_lobby_create_modal` | `lan_lobby_tests::pixels_of_the_browser_the_forms_and_the_game_room` |  |
| `lan_lobby_password_prompt` | `lan_lobby` | 30 | LAN Lobby — Password Prompt Modal | `won:joiner-lan-password` | `lan_lobby_password` | `lan_lobby_tests::pixels_of_the_browser_the_forms_and_the_game_room` |  |
| `won_direct_connect_tab` | `lan_lobby` | 30 | WON LAN Screen — Direct Connect Tab | `won:host-direct-connect` | `lan_lobby_direct_connect` | `lan_lobby_tests::the_browser_widgets_send_their_messages` |  |
| `won_dialog_direct_connect` | `won_dialogs` | — | WON Dialog — Direct Connect (Name / Address) | `won:host-dialog-direct-connect` | `won_dialog_direct_connect` | `won_dialogs_tests::simulator_direct_connect_and_probes` |  |
| `lan_lobby_options_tab` | `lan_lobby` | 30 | WON LAN Screen — Options Tab (Common & Network Options) | `won:host-lobby-options` | `lan_lobby_options` | `lan_lobby_tests::pixels_of_options_tab` |  |
| `won_dialog_lobby_help` | `won_dialogs` | — | WON Dialog — Lobby Help | `won:host-lobby-help` | — | `won_dialogs_tests::simulator_status_confirm_and_error_and_probes` | Help tab opens lobby help / status surface; verified via won_dialogs status/confirm probes |
| `won_dialog_connect_wait` | `won_dialogs` | — | WON Dialog — Connect Wait Modal | `won:host-connect-wait` (+ `won:joiner-connect-wait`) | `won_dialog_connect_wait` | `won_dialogs_tests::simulator_connect_wait_host_and_client_and_probes` |  |
| `won_dialog_lobby_file` | `won_dialogs` | — | WON Dialog — Lobby File Picker | `won:host-dialog-file` | `won_dialog_lobby_file` | `won_dialogs_tests::simulator_lobby_file_and_probes` |  |
| `won_dialog_lan_name` | `won_dialogs` | — | WON Dialog — LAN Name Prompt | `won:host-dialog-lan-name` | `won_dialog_lan_name` | `won_dialogs_tests::pixels_message_boxes_and_prompts_golden_hashes` |  |
| `won_dialog_lan_port` | `won_dialogs` | — | WON Dialog — LAN Port Prompt | `won:host-dialog-lan-port` | `won_dialog_lan_port` | `won_dialogs_tests::pixels_message_boxes_and_prompts_golden_hashes` |  |
| `won_dialog_adapter_select` | `won_dialogs` | — | WON Dialog — Choose Network Adapter | `won:host-dialog-adapter` | `won_dialog_choose_adapter` | `won_dialogs_tests::simulator_choose_network_adapter_and_probes` |  |
| `won_dialog_password_friend` | `won_dialogs` | — | WON Dialog — Password / Add Friend Prompts | `won:host-dialog-add-friend` | `won_dialog_add_friend` | `won_dialogs_tests::simulator_password_and_add_friend_and_probes` |  |
| `won_dialog_error` | `won_dialogs` | — | WON Dialog — Error / Message Box (OK) | `won:joiner-dialog-error` | `won_dialog_error` | `won_dialogs_tests::pixels_message_boxes_and_prompts_golden_hashes` |  |
| `won_dialog_confirm` | `won_dialogs` | — | WON Dialog — Confirm (Yes / No) | `won:host-dialog-confirm` | `won_dialog_confirm` | `won_dialogs_tests::pixels_message_boxes_and_prompts_golden_hashes` |  |
| `won_staging_host_options` | `won_staging` | — | WON Staging — Host Game Options | `won:host-staging-host` | `won_staging_host_1024x768` | `won_staging_tests::pixels_host_and_client_at_800x600_and_1024x768` |  |
| `won_staging_host_ready` | `won_staging` | — | WON Staging — Host Ready (Launch Enabled) | `won:host-staging-ready` | `won_staging_host_1024x768` | `won_staging_tests::host_launch_and_kick_interactive_simulator` |  |
| `won_staging_host_team_chat` | `won_staging` | — | WON Staging — Host Team Chat Tab | `won:host-staging-team-chat` | `won_staging_team_chat` | `won_staging_tests::team_chat_simulator_and_golden` |  |
| `won_staging_joiner_options` | `won_staging` | — | WON Staging — Joiner Game Options | `won:joiner-staging-joiner` | `won_staging_client_1024x768` | `won_staging_tests::pixels_host_and_client_at_800x600_and_1024x768` |  |
| `won_staging_joiner_team_chat` | `won_staging` | — | WON Staging — Joiner Team Chat Tab | `won:joiner-staging-team-chat` | `won_staging_team_chat` | `won_staging_tests::team_chat_simulator_and_golden` |  |
| `file_picker_in_game_load` | `file_picker` | 4 | In-Game Load Game Screen | `iced:in-game-load` | `in_game_load_plain` | `file_picker_tests::pixels_load_game_and_scenario_picker` |  |
| `modal_dialog_question` | `modal_dialog` | — | Generic Modal Dialog (Question Yes/No) | `iced:confirm-dialog` | `modal_dialog_question` | `modal_dialog_tests::pixels_modal_dialog_modes` |  |
| `modal_dialog_message` | `modal_dialog` | — | Generic Modal Dialog (Message OK) | `iced:modal-message` | `modal_dialog_message` | `modal_dialog_tests::pixels_modal_dialog_modes` |  |
| `modal_dialog_yes_no_cancel` | `modal_dialog` | — | Generic Modal Dialog (Yes/No/Cancel) | `iced:modal-yes-no-cancel` | `modal_dialog_yes_no_cancel` | `modal_dialog_tests::pixels_modal_dialog_modes` |  |
| `modal_dialog_password` | `modal_dialog` | — | Generic Modal Dialog (Password / Text Prompt) | `iced:modal-password` | `modal_dialog_password` | `modal_dialog_tests::pixels_modal_dialog_modes` |  |
| `modal_dialog_cancel` | `modal_dialog` | — | Generic Modal Dialog (Cancel Only) | `iced:modal-cancel` | `modal_dialog_cancel` | `modal_dialog_tests::pixels_modal_dialog_modes` |  |

## Non-Iced `dbuiforms.csv` Forms

| form_id | dbuiforms id | reason |
|---|---|---|
| 2 | `test_form` | Legacy developer test form; unreachable in normal game flow |
| 10 | `choose_campaign_screen` | Superseded by play_campaign_form (Form 8) in retail flow |
| 14 | `campaign_screen` | Superseded by play_campaign_form (Form 8) / campaign_scenario_select_form (Form 33) |
| 21 | `won_net_stat_screen` | Unreachable legacy EE1 pre-Sierra-WON-GUI form: StatsOpen/StatsCancel live in ee_won_lobby::wonfront (unreachable in AoC; gWonNet is always null per wonnet.rs) and zero callers in the binary push Form 21 |
| 22 | `ds_debug_sound_screen` | Developer DirectSound debug dialog; unreachable in retail UI |
| 37 | `update_sierra_account_form` | Unreachable legacy EE1 pre-Sierra-WON-GUI form: only pushed by ar_click_update_account() in ee_won_lobby::wonfront (line 916) which requires ArOpenScreen and non-null gWonNet, never constructed in AoC (wonnet.rs; set!(gWonNet) only writes null_mut()) |
| 38 | `select_server_form` | Unreachable legacy EE1 pre-Sierra-WON-GUI form: only pushed by ui_calls::open_select_server() (line 123) on UI message 0x441 (ui_thread.rs:480), which nothing in the binary posts, requires Form 30 visible, and reads gWonNet->mServers (always null in AoC) |
| 39 | `demo_outro_form` | Retail demo-only outro screen; unreachable in full game |

## Not In The Original (removed)

| id | view | evidence | removed |
|---|---|---|---|
| `won_dialog_lobby_options` | WON Dialog — Lobby Options modal (General / Chat / Friends tabs) | the lobby has no options dialog: its Options are a page of the LAN and Internet screens (LobbyOptionsCtrl, CommonOptions.cfg's common and network frames; LanOptions.cfg adds the LAN names and broadcast port, InternetOptions.cfg the account frame and four checks) and neither its layouts (Data/WONLobby Resources CommonOptions.cfg, LanOptions.cfg, InternetOptions.cfg: frames of check boxes and combos, no tab control; their one 'Tab' is TabSelectCombo, the Default Tab preference) nor the lobby's code (ee_won_lobby lanview LobbyDialogKind: no options dialog kind) has a Chat or Friends options tab; the friends and ignore lists are the Internet screen's UserListTabCtrl tabs. The iced WonDialogs modal was never shown by the game (nothing pushed WonDialog::LobbyOptions; the live Options page is lan_lobby's, milestone won:host-lobby-options) | iced10: WonDialog::LobbyOptions, LobbyOptionsDialog, OptionsTab, its messages, its Save action and its three goldens |
| `won_dialog_lobby_options_chat` | WON Dialog — Lobby Options (Chat / Advanced Tab) | a tab of the invented WON Dialog — Lobby Options modal above: the toolkit has no such tab in any context: the lobby's Options page is CommonOptions.cfg's common and network frames (LanOptions.cfg adds the LAN names and broadcast port, InternetOptions.cfg the account frame and four checks); there is no Chat or Friends options tab to force, the friends list being the Internet screen's UserListTabCtrl tab | iced10 (with the modal) |
| `won_dialog_lobby_options_friends` | WON Dialog — Lobby Options (Friends / Ignore Tab) | a tab of the invented WON Dialog — Lobby Options modal above: the toolkit has no such tab in any context: the lobby's Options page is CommonOptions.cfg's common and network frames (LanOptions.cfg adds the LAN names and broadcast port, InternetOptions.cfg the account frame and four checks); there is no Chat or Friends options tab to force, the friends list being the Internet screen's UserListTabCtrl tab | iced10 (with the modal) |
