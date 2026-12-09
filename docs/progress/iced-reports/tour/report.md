# iced compare (tour)

- A (toolkit): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/fixture_game/20261208-200811-s0`
- B (iced, ui_iced.main_menu, ui_iced.single_player, ui_iced.settings, ui_iced.random_map, ui_iced.campaign, ui_iced.load_save, ui_iced.scenario_picker, ui_iced.pause_menu, ui_iced.chat_log, ui_iced.post_game, ui_iced.civ_builder, ui_iced.hud, ui_iced.save_game, ui_iced.game_tools, ui_iced.scenario_intro, ui_iced.diplomacy, ui_iced.scenario_editor, ui_iced.custom_campaign, ui_iced.campaign_scenario, ui_iced.civ_choice, ui_iced.chat_input, ui_iced.splash, ui_iced.editor_subscreens, ui_iced.campaign_editor, ui_iced.editor_triggers, ui_iced.lan_lobby, ui_iced.won_internet, ui_iced.won_dialogs, ui_iced.won_staging): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/fixture_game/20261208-200900-s0`
- tolerance 8; max diff 2.00%; expected size 1024x768; images: A | B | difference

| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |
|---|---|---|---|---|---|---|
| gameplay | 0.64% | 2.00% | PASS | PT 30, sel 0 | 2, 1, 1021, 767 | [gameplay.png](gameplay.png) |
| main-menu | 3.04% | 2.00% | FAIL | - | 0, 3, 958, 765 | [main-menu.png](main-menu.png) |
| random-map-setup | 2.32% | 2.00% | FAIL | - | 43, 10, 1015, 749 | [random-map-setup.png](random-map-setup.png) |
| settings-audio | 2.35% | 2.00% | FAIL | - | 20, 9, 1003, 760 | [settings-audio.png](settings-audio.png) |
| settings-closed | 2.31% | 2.00% | FAIL | - | 6, 3, 958, 765 | [settings-closed.png](settings-closed.png) |
| settings-interface | 2.36% | 2.00% | FAIL | - | 20, 9, 1003, 760 | [settings-interface.png](settings-interface.png) |
| settings-video | 2.68% | 2.00% | FAIL | - | 20, 9, 1003, 760 | [settings-video.png](settings-video.png) |
| single-player | 2.64% | 2.00% | FAIL | - | 43, 27, 942, 692 | [single-player.png](single-player.png) |

## Text mask (informational; does not alter PASS/FAIL)

Text pixels: where a capture differs from the same screen drawn with `EE_TEST_BLANK_GLYPHS=1` (every glyph
empty, the layout unchanged), A and B united, grown by 1 px. `non-text` is the A/B difference
outside that mask; `blank A/B` compares the two blank captures (the screens with all text gone).
Images: `<name>.nontext.png` (difference outside the mask; text dimmed blue), `<name>.blank.png`.

| milestone | total | in text mask | non-text | blank A/B | mask | ink A | ink B |
|---|---|---|---|---|---|---|---|
| gameplay | 0.64% | 0.24% | 0.41% | 0.41% | 0.41% | 0.20% | 0.14% |
| main-menu | 3.04% | 1.62% | 1.42% | 1.74% | 2.61% | 1.27% | 1.20% |
| random-map-setup | 2.32% | 1.52% | 0.80% | 0.80% | 4.51% | 2.37% | 2.21% |
| settings-audio | 2.35% | 0.93% | 1.42% | 1.42% | 3.61% | 2.01% | 1.96% |
| settings-closed | 2.31% | 1.20% | 1.11% | 1.11% | 2.29% | 1.18% | 1.13% |
| settings-interface | 2.36% | 0.92% | 1.45% | 1.45% | 3.36% | 1.89% | 1.84% |
| settings-video | 2.68% | 0.93% | 1.76% | 1.76% | 3.63% | 1.95% | 1.90% |
| single-player | 2.64% | 1.30% | 1.33% | 1.33% | 2.87% | 1.67% | 1.64% |

## Failures

- main-menu: diff 3.04% > limit 2.00%
- random-map-setup: diff 2.32% > limit 2.00%
- settings-audio: diff 2.35% > limit 2.00%
- settings-closed: diff 2.31% > limit 2.00%
- settings-interface: diff 2.36% > limit 2.00%
- settings-video: diff 2.68% > limit 2.00%
- single-player: diff 2.64% > limit 2.00%

**Summary: 1/8 passed, 7 failed, 0 state mismatches, 0 size mismatches, 0 missing (tolerance=8, max_diff=2.00%, size=1024x768)**

**Gate: FAIL**
