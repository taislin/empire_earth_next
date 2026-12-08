# iced compare (tour)

- A (toolkit): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/fixture_game/20261208-110855-s0`
- B (iced, ui_iced.main_menu, ui_iced.single_player, ui_iced.settings, ui_iced.random_map, ui_iced.campaign, ui_iced.load_save, ui_iced.scenario_picker, ui_iced.pause_menu, ui_iced.chat_log, ui_iced.post_game, ui_iced.civ_builder, ui_iced.hud, ui_iced.save_game, ui_iced.game_tools, ui_iced.scenario_intro, ui_iced.diplomacy, ui_iced.scenario_editor, ui_iced.custom_campaign, ui_iced.campaign_scenario, ui_iced.civ_choice, ui_iced.chat_input, ui_iced.splash, ui_iced.editor_subscreens, ui_iced.campaign_editor, ui_iced.editor_triggers, ui_iced.lan_lobby, ui_iced.won_internet, ui_iced.won_dialogs, ui_iced.won_staging): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/fixture_game/20261208-110945-s0`
- tolerance 8; max diff 2.00%; expected size 1024x768; images: A | B | difference

| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |
|---|---|---|---|---|---|---|
| gameplay | 0.64% | 2.00% | PASS | PT 30, sel 0 | 2, 1, 1021, 767 | [gameplay.png](gameplay.png) |
| main-menu | 3.04% | 2.00% | FAIL | - | 0, 3, 958, 765 | [main-menu.png](main-menu.png) |
| random-map-setup | 3.54% | 2.00% | FAIL | - | 43, 10, 1015, 749 | [random-map-setup.png](random-map-setup.png) |
| settings-audio | 3.62% | 2.00% | FAIL | - | 20, 9, 1003, 760 | [settings-audio.png](settings-audio.png) |
| settings-closed | 2.31% | 2.00% | FAIL | - | 6, 3, 958, 765 | [settings-closed.png](settings-closed.png) |
| settings-interface | 3.54% | 2.00% | FAIL | - | 20, 9, 1003, 760 | [settings-interface.png](settings-interface.png) |
| settings-video | 4.09% | 2.00% | FAIL | - | 20, 9, 1003, 760 | [settings-video.png](settings-video.png) |
| single-player | 2.64% | 2.00% | FAIL | - | 43, 27, 942, 692 | [single-player.png](single-player.png) |

## Text vs Non-Text Diagnostic Breakdown (informational; does not alter PASS/FAIL)

| milestone | total diff | thin-stroke / edge | solid-block (>=3x3) | high-grad edge | flat-region |
|---|---|---|---|---|---|
| gameplay | 0.64% | 0.58% | 0.06% | 0.63% | 0.01% |
| main-menu | 3.04% | 1.77% | 1.26% | 2.85% | 0.19% |
| random-map-setup | 3.54% | 2.98% | 0.56% | 3.54% | 0.00% |
| settings-audio | 3.62% | 3.07% | 0.55% | 3.62% | 0.00% |
| settings-closed | 2.31% | 1.75% | 0.57% | 2.31% | 0.00% |
| settings-interface | 3.54% | 2.99% | 0.55% | 3.53% | 0.01% |
| settings-video | 4.09% | 3.50% | 0.59% | 4.09% | 0.00% |
| single-player | 2.64% | 2.08% | 0.56% | 2.64% | 0.00% |

## Failures

- main-menu: diff 3.04% > limit 2.00%
- random-map-setup: diff 3.54% > limit 2.00%
- settings-audio: diff 3.62% > limit 2.00%
- settings-closed: diff 2.31% > limit 2.00%
- settings-interface: diff 3.54% > limit 2.00%
- settings-video: diff 4.09% > limit 2.00%
- single-player: diff 2.64% > limit 2.00%

**Summary: 1/8 passed, 7 failed, 0 state mismatches, 0 size mismatches, 0 missing (tolerance=8, max_diff=2.00%, size=1024x768)**

**Gate: FAIL**
