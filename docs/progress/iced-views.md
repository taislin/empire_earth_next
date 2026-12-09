# Iced UI View Inventory

Source of truth: [`docs/progress/iced-views.json`](iced-views.json). Verified by `python3 -I tools/iced_view_coverage.py --check`.

- **Total reachable iced views**: 80
- **Covered by live parity milestone**: 49
- **Explicitly excluded (with reason)**: 31
- **Backed by snapshot golden**: 73/80
- **`dbuiforms.csv` forms audited**: 38/38

## Reachable Views

| id | screen | form | view | milestone | golden | simulator_test | exclusion / notes |
|---|---|---|---|---|---|---|---|
| `splash_single_player` | `splash` | 23 | Splash / Loading Screen (Single Player) | `iced:splash` | `splash_single_player` | `splash_tests::pixels_single_player_and_multiplayer` |  |
| `splash_multiplayer` | `splash` | 23 | Splash / Loading Screen (Multiplayer) | — | `splash_multiplayer` | `splash_tests::pixels_single_player_and_multiplayer` | Deferred: multiplayer loading splash requires full LAN game launch beyond --lobby-only |
| `main_menu_default` | `main_menu` | 12 | Main Menu | `iced:main-menu` (+ `tour:main-menu`, `tour:settings-closed`) | `main_menu_plain` | `main_menu_tests::pixels_plain_and_hovered` |  |
| `single_player_default` | `single_player` | 6 | Single Player Menu | `iced:single-player` (+ `tour:single-player`) | `single_player_plain` | `single_player_tests::pixels_plain_and_hovered` |  |
| `settings_video` | `settings` | 5 | Game Settings — Video Tab | `iced:settings-video` (+ `tour:settings-video`) | `settings_video` | `settings_tests::pixels_all_three_tabs` |  |
| `settings_audio` | `settings` | 5 | Game Settings — Audio Tab | `iced:settings-audio` (+ `tour:settings-audio`) | `settings_audio` | `settings_tests::pixels_all_three_tabs` |  |
| `settings_interface` | `settings` | 5 | Game Settings — Interface Tab | `iced:settings-interface` (+ `tour:settings-interface`) | `settings_interface` | `settings_tests::pixels_all_three_tabs` |  |
| `random_map_default` | `random_map` | 26 | Random Map Setup | `iced:random-map-setup` (+ `tour:random-map-setup`) | `random_map_plain` | `random_map_tests::pixels_plain_and_combo_open` |  |
| `random_map_combo_open` | `random_map` | 26 | Random Map Setup — Dropdown Open | — | `random_map_combo_open` | `random_map_tests::pixels_plain_and_combo_open` | Transient dropdown popup state verified via Simulator golden |
| `campaign_picker` | `campaign` | 8 | Play Campaign Picker | `iced:campaign-picker` | `campaign_plain` | `campaign_tests::pixels_plain_and_hovered` |  |
| `campaign_scenario_default` | `campaign_scenario` | 33 | Campaign Scenario Select | `iced:campaign-scenario` | `campaign_scenario_default` | `campaign_scenario_tests::pixels_default_and_hard_difficulty` |  |
| `custom_campaign_default` | `custom_campaign` | 34 | Choose Custom Campaign Dialog | `iced:custom-campaign` | `custom_campaign_first` | `custom_campaign_tests::pixels_first_and_second_selected` |  |
| `scenario_intro_briefing` | `scenario_intro` | 19 | Scenario Intro — Briefing Page | `iced:scenario-intro` | `scenario_intro_briefing` | `scenario_intro_tests::pixels_briefing_and_hints_pages` |  |
| `scenario_intro_hints` | `scenario_intro` | 19 | Scenario Intro — Hints / History / Map Pages | — | `scenario_intro_hints` | `scenario_intro_tests::pixels_briefing_and_hints_pages` | Deferred: secondary scenario intro pages verified via Simulator golden |
| `file_picker_load_game` | `file_picker` | 13 | Load Saved Game Screen | `iced:load-game` | `load_game_plain` | `file_picker_tests::pixels_load_game_and_scenario_picker` |  |
| `file_picker_scenario_picker` | `file_picker` | 20 | Play Scenario Picker Screen | `iced:scenario-picker` | `scenario_picker_plain` | `file_picker_tests::pixels_load_game_and_scenario_picker` |  |
| `save_game_dialog` | `save_game` | 3 | In-Game Save Game Dialog | `iced:save-game` | `save_game_populated` | `save_game_tests::pixels_populated_and_empty` |  |
| `game_tools_default` | `game_tools` | 9 | Game Tools Menu | `iced:game-tools` | `game_tools_plain` | `game_tools_tests::pixels_plain_and_hovered` |  |
| `campaign_editor_default` | `campaign_editor` | 24 | Campaign Editor | `iced:campaign-editor` | `campaign_editor_plain` | `campaign_editor_tests::golden_snapshots_for_campaign_editor` |  |
| `post_game_summary` | `post_game` | 25 | Post-Game Summary — Summary Tab | `iced:post-game` | `post_game_victory_summary` | `post_game_tests::pixels_victory_timeline_military_and_defeat` |  |
| `post_game_timeline` | `post_game` | 25 | Post-Game Summary — Timeline Tab | — | `post_game_timeline` | `post_game_tests::pixels_victory_timeline_military_and_defeat` | Deferred: secondary post-game tabs verified via Simulator goldens |
| `post_game_military` | `post_game` | 25 | Post-Game Summary — Military Tab | — | `post_game_military` | `post_game_tests::pixels_victory_timeline_military_and_defeat` | Deferred: secondary post-game tabs verified via Simulator goldens |
| `post_game_economy_other` | `post_game` | 25 | Post-Game Summary — Economy / Epoch / Society / Misc Tabs | — | `post_game_defeat_economy` | `post_game_tests::pixels_victory_timeline_military_and_defeat` | Deferred: secondary post-game tabs verified via Simulator goldens |
| `pause_menu_sp` | `pause_menu` | 28 | In-Game Pause / Options Menu (Single Player) | `iced:pause-menu` | `pause_menu_plain` | `pause_menu_tests::pixels_plain_hovered_and_multiplayer` |  |
| `pause_menu_mp` | `pause_menu` | 28 | In-Game Pause / Options Menu (Multiplayer) | — | `pause_menu_multiplayer` | `pause_menu_tests::pixels_plain_hovered_and_multiplayer` | Deferred: requires live multiplayer gameplay beyond --lobby-only |
| `chat_input_player` | `chat_input` | 18 | In-Game Chat Input Popup (Player) | `iced:chat-input` | `chat_input_player` | `chat_input_tests::pixels_player_and_observer_modes` |  |
| `chat_input_observer` | `chat_input` | 18 | In-Game Chat Input Popup (Observer) | — | `chat_input_observer` | `chat_input_tests::pixels_player_and_observer_modes` | Deferred: observer mode requires multiplayer observer slot |
| `chat_log_dialog` | `chat_log` | 29 | In-Game Chat Log Dialog | `iced:chat-log` | `chat_log_populated` | `chat_log_tests::pixels_populated_and_empty` |  |
| `diplomacy_dialog` | `diplomacy` | 27 | In-Game Diplomacy & Tribute Dialog | `iced:diplomacy` | `diplomacy_active` | `diplomacy_tests::pixels_active_and_cleared_tributes` |  |
| `civ_choice_dialog` | `civ_choice` | 35 | Predefined Civilization Choice Screen | `iced:civ-choice` | `civ_choice_default` | `civ_choice_tests::pixels_default_and_with_cancel_loading` |  |
| `civ_builder_main` | `civ_builder` | 7 | CivBuilder Main Form | `iced:civ-builder` | `civ_builder_main` | `civ_builder_tests::snapshot_main_plain` |  |
| `civ_builder_name_dialog` | `civ_builder` | 15 | CivBuilder New / Rename Civilization Dialog | — | — | `civ_builder_tests::name_dialog_preserves_band_text_and_clips_text_only_not_highlight_quads` | Deferred: tracked for next coverage wave |
| `civ_builder_save_dialog` | `civ_builder` | 16 | CivBuilder Save Civilization Dialog | `iced:civ-save` | `civ_builder_save` | `civ_builder_tests::snapshot_save_dialog` |  |
| `civ_builder_load_dialog` | `civ_builder` | 17 | CivBuilder Load Civilization Dialog | — | `civ_builder_load` | `civ_builder_tests::snapshot_load_dialog` | Deferred: tracked for next coverage wave |
| `hud_no_selection` | `hud` | 11 | In-Game HUD — No Selection (Idle) | `iced:hud` (+ `tour:gameplay`) | `hud_idle` | `hud_tests::pixels_idle_selected_and_topbar_states` |  |
| `hud_one_unit` | `hud` | 11 | In-Game HUD — One Unit Selected | `iced:hud-one-unit` | `hud_selected` | `hud_tests::pixels_idle_selected_and_topbar_states` |  |
| `hud_several_units` | `hud` | 11 | In-Game HUD — Several Units Selected | `iced:hud-selected` | `hud_selected` | `hud_tests::simulator_unit_icon_bar_clicks_reach_toolkit_action` |  |
| `hud_building` | `hud` | 11 | In-Game HUD — Building Selected (Capitol / Town Center) | `iced:hud-building` | `hud_selected` | `hud_tests::simulator_clicks_command_card_cancel_and_control_groups` |  |
| `hud_training_queue` | `hud` | 11 | In-Game HUD — Building With Active Training Queue | `iced:hud-training-queue` | `hud_selected` | `hud_tests::simulator_clicks_command_card_cancel_and_control_groups` |  |
| `editor_default` | `scenario_editor` | — | Scenario Editor — Default Entry Shell | `iced:editor` | `editor_subscreens_map` | `scenario_editor_tests::simulator_clicks_tabs_toolbar_brushes_and_probes_widgets` |  |
| `editor_map_tab` | `editor_subscreens` | — | Scenario Editor — Map Tab | `iced:editor-map-tab` | `editor_subscreens_map` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_units_tab` | `scenario_editor` | — | Scenario Editor — Units Tab | — | `scenario_editor_units` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_terrain_tab` | `scenario_editor` | — | Scenario Editor — Terrain Tab | `iced:editor-terrain-tab` | `scenario_editor_terrain` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` |  |
| `editor_elevation_tab` | `scenario_editor` | — | Scenario Editor — Elevation Tab | — | `scenario_editor_elevation` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_triggers_tab` | `editor_triggers` | — | Scenario Editor — Triggers Tab (Triggers Sub-Tab) | `iced:editor-triggers-tab` | `editor_triggers_triggers` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_conditions` | `editor_triggers` | — | Scenario Editor — Triggers > Conditions Sub-Tab | `iced:editor-triggers-conditions` | `editor_triggers_conditions` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_effects` | `editor_triggers` | — | Scenario Editor — Triggers > Effects Sub-Tab | `iced:editor-triggers-effects` | `editor_triggers_effects` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_triggers_objects` | `editor_triggers` | — | Scenario Editor — Triggers > Objects Sub-Tab | — | `editor_triggers_objects` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_triggers_areas` | `editor_triggers` | — | Scenario Editor — Triggers > Areas Sub-Tab | `iced:editor-triggers-areas` | `editor_triggers_areas` | `editor_triggers_tests::golden_snapshots_for_trigger_condition_effect_object_and_area_sub_dialogs` |  |
| `editor_players_tab` | `editor_subscreens` | — | Scenario Editor — Players Tab (General / Diplomacy / AI / Game Options) | `iced:editor-players-tab` | `editor_subscreens_players` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` |  |
| `editor_areas_tab` | `editor_subscreens` | — | Scenario Editor — Areas Tab | — | `editor_subscreens_areas` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_instructions_tab` | `editor_subscreens` | — | Scenario Editor — Instructions Tab | — | `editor_subscreens_instructions` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_groups_tab` | `editor_subscreens` | — | Scenario Editor — Groups Tab | — | `editor_subscreens_groups` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_tech_tab` | `editor_subscreens` | — | Scenario Editor — Tech Tab | — | `editor_subscreens_tech` | `editor_subscreens_tests::golden_snapshots_for_editor_subscreens` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `editor_hidden_ui` | `scenario_editor` | — | Scenario Editor — Hide UI State | — | `scenario_editor_hidden_ui` | `scenario_editor_tests::golden_snapshots_for_editor_tabs_and_hidden_ui` | Deferred: tracked for next coverage wave; verified via Simulator golden |
| `won_internet_root` | `won_internet` | 31 | WON Root / Multiplayer Entry Screen | `won:host-lobby-open` (+ `won:joiner-lobby-open`) | `won_internet_root_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` |  |
| `won_internet_init_failed` | `won_internet` | 31 | WON Internet — Init Failed State | — | — | `won_internet_tests::init_failed_state_and_retry_init_dispatch` | Requires simulated WON initialization failure |
| `won_internet_login` | `won_internet` | 31 | WON Internet — Login Screen | — | `won_internet_login_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` | Requires live Sierra/WON internet server |
| `won_internet_create_account` | `won_internet` | 36 | WON Internet — Create Account Screen | — | `won_internet_create_account_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` | Requires live Sierra/WON internet server |
| `won_internet_tou` | `won_internet` | 31 | WON Internet — Terms of Use Screen | — | `won_internet_tou_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` | Requires live Sierra/WON internet server |
| `won_internet_credits` | `won_internet` | 31 | WON Internet — Credits Screen | — | `won_internet_credits_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` | Requires live Sierra/WON internet server |
| `won_internet_lobby` | `won_internet` | 32 | WON Internet — Lobby & Rooms Screen | — | `won_internet_lobby_1024x768` | `won_internet_tests::pixels_login_and_internet_lobby_800x600_and_1024x768` | Requires live Sierra/WON internet server |
| `lan_lobby_browser_host` | `lan_lobby` | 30 | LAN Lobby Browser (Empty / Host View) | `won:host-lan-screen` (+ `won:joiner-lan-screen`) | `lan_lobby_browser` | `lan_lobby_tests::pixels_of_the_browser_the_forms_and_the_game_room` |  |
| `lan_lobby_browser_listed` | `lan_lobby` | 30 | LAN Lobby Browser (Joiner View With Hosted Game) | `won:joiner-lan-list` | `lan_lobby_browser` | `lan_lobby_tests::the_browser_widgets_send_their_messages` |  |
| `lan_lobby_create_modal` | `lan_lobby` | 30 | LAN Lobby — Create Game Modal | `won:host-create-dialog` | `lan_lobby_create_modal` | `lan_lobby_tests::pixels_of_the_browser_the_forms_and_the_game_room` |  |
| `lan_lobby_password_prompt` | `lan_lobby` | 30 | LAN Lobby — Password Prompt Modal | — | `lan_lobby_password` | `lan_lobby_tests::pixels_of_the_browser_the_forms_and_the_game_room` | Deferred: password-protected LAN room join not yet scripted in lan_game.py |
| `won_dialog_direct_connect` | `won_dialogs` | — | WON Dialog — Direct Connect | `won:host-direct-connect` | `won_dialog_direct_connect` | `won_dialogs_tests::simulator_direct_connect_and_probes` |  |
| `won_dialog_lobby_options` | `won_dialogs` | — | WON Dialog — Lobby Options (General / Chat / Friends Tabs) | `won:host-lobby-options` | `won_dialog_lobby_options` | `won_dialogs_tests::simulator_lobby_options_all_tabs_and_probes` |  |
| `won_dialog_lobby_help` | `won_dialogs` | — | WON Dialog — Lobby Help | `won:host-lobby-help` | — | `won_dialogs_tests::simulator_status_confirm_and_error_and_probes` | Help tab opens lobby help / status surface; verified via won_dialogs status/confirm probes |
| `won_dialog_connect_wait` | `won_dialogs` | — | WON Dialog — Connect Wait Modal | — | `won_dialog_connect_wait` | `won_dialogs_tests::simulator_connect_wait_host_and_client_and_probes` | Transient network handshake modal during LAN join |
| `won_dialog_lobby_file` | `won_dialogs` | — | WON Dialog — Lobby File Picker | — | `won_dialog_lobby_file` | `won_dialogs_tests::simulator_lobby_file_and_nested_delete_confirm_and_probes` | Deferred: saved-game/scenario lobby file browser not scripted in --lobby-only |
| `won_dialog_lan_name_port` | `won_dialogs` | — | WON Dialog — LAN Name / LAN Port Prompts | — | — | `won_dialogs_tests::simulator_lan_name_and_lan_port_and_probes` | Transient input modals set inline during LAN setup |
| `won_dialog_adapter_select` | `won_dialogs` | — | WON Dialog — Choose Network Adapter | — | — | `won_dialogs_tests::simulator_choose_network_adapter_and_probes` | Host-dependent multi-NIC adapter picker |
| `won_dialog_password_friend` | `won_dialogs` | — | WON Dialog — Password / Add Friend Prompts | — | — | `won_dialogs_tests::simulator_password_and_add_friend_and_probes` | Requires live Sierra/WON friends list or passworded room |
| `won_dialog_message_box` | `won_dialogs` | — | WON Dialog — Status / Confirm / Error Message Boxes | — | — | `won_dialogs_tests::simulator_status_confirm_and_error_and_probes` | Transient error/confirm popups not triggered on happy-path LAN flow |
| `won_staging_host_options` | `won_staging` | — | WON Staging — Host Game Options | `won:host-staging-host` | `won_staging_host_1024x768` | `won_staging_tests::pixels_host_and_client_at_800x600_and_1024x768` |  |
| `won_staging_host_ready` | `won_staging` | — | WON Staging — Host Ready (Launch Enabled) | `won:host-staging-ready` | `won_staging_host_1024x768` | `won_staging_tests::host_launch_and_kick_interactive_simulator` |  |
| `won_staging_host_team_chat` | `won_staging` | — | WON Staging — Host Team Chat Tab | `won:host-staging-team-chat` | `won_staging_team_chat` | `won_staging_tests::team_chat_simulator_and_golden` |  |
| `won_staging_joiner_options` | `won_staging` | — | WON Staging — Joiner Game Options | `won:joiner-staging-joiner` | `won_staging_client_1024x768` | `won_staging_tests::pixels_host_and_client_at_800x600_and_1024x768` |  |
| `won_staging_joiner_team_chat` | `won_staging` | — | WON Staging — Joiner Team Chat Tab | `won:joiner-staging-team-chat` | `won_staging_team_chat` | `won_staging_tests::team_chat_simulator_and_golden` |  |

## Non-Iced `dbuiforms.csv` Forms

| form_id | dbuiforms id | reason |
|---|---|---|
| 2 | `test_form` | Legacy developer test form; unreachable in normal game flow |
| 4 | `in_game_scenario_load_game_screen` | In-game load dialog shares file_picker implementation (Form 13/20) |
| 10 | `choose_campaign_screen` | Superseded by play_campaign_form (Form 8) in retail flow |
| 14 | `campaign_screen` | Superseded by play_campaign_form (Form 8) / campaign_scenario_select_form (Form 33) |
| 21 | `won_net_stat_screen` | Requires live Sierra/WON internet stats server |
| 22 | `ds_debug_sound_screen` | Developer DirectSound debug dialog; unreachable in retail UI |
| 37 | `update_sierra_account_form` | Requires live Sierra/WON internet auth server |
| 38 | `select_server_form` | Requires live Sierra/WON internet server list |
| 39 | `demo_outro_form` | Retail demo-only outro screen; unreachable in full game |
