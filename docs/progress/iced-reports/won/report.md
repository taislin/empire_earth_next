# iced compare (won)

- A (toolkit): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/lan_game/20261208-111505-s0`
- B (iced, ui_iced.main_menu, ui_iced.single_player, ui_iced.settings, ui_iced.random_map, ui_iced.campaign, ui_iced.load_save, ui_iced.scenario_picker, ui_iced.pause_menu, ui_iced.chat_log, ui_iced.post_game, ui_iced.civ_builder, ui_iced.hud, ui_iced.save_game, ui_iced.game_tools, ui_iced.scenario_intro, ui_iced.diplomacy, ui_iced.scenario_editor, ui_iced.custom_campaign, ui_iced.campaign_scenario, ui_iced.civ_choice, ui_iced.chat_input, ui_iced.splash, ui_iced.editor_subscreens, ui_iced.campaign_editor, ui_iced.editor_triggers, ui_iced.lan_lobby, ui_iced.won_internet, ui_iced.won_dialogs, ui_iced.won_staging): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/lan_game/20261208-111546-s0`
- tolerance 8; max diff 2.00%; expected size 1024x768; images: A | B | difference

| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |
|---|---|---|---|---|---|---|
| host-create-dialog | 1.88% | 2.00% | PASS | - | 11, 50, 1012, 742 | [host-create-dialog.png](host-create-dialog.png) |
| host-lan-screen | 1.15% | 2.00% | PASS | - | 11, 50, 1012, 742 | [host-lan-screen.png](host-lan-screen.png) |
| host-lobby-open | 1.75% | 2.00% | PASS | - | 162, 201, 798, 651 | [host-lobby-open.png](host-lobby-open.png) |
| host-staging-host | 2.74% | 2.00% | FAIL | - | 11, 50, 968, 742 | [host-staging-host.png](host-staging-host.png) |
| host-staging-ready | 3.03% | 2.00% | FAIL | - | 11, 50, 997, 742 | [host-staging-ready.png](host-staging-ready.png) |
| joiner-lan-list | 1.29% | 2.00% | PASS | - | 11, 50, 1012, 742 | [joiner-lan-list.png](joiner-lan-list.png) |
| joiner-lan-screen | 1.15% | 2.00% | PASS | - | 11, 50, 1012, 742 | [joiner-lan-screen.png](joiner-lan-screen.png) |
| joiner-lobby-open | 1.75% | 2.00% | PASS | - | 162, 201, 798, 651 | [joiner-lobby-open.png](joiner-lobby-open.png) |
| joiner-staging-joiner | 2.81% | 2.00% | FAIL | - | 11, 50, 968, 742 | [joiner-staging-joiner.png](joiner-staging-joiner.png) |

## Text vs Non-Text Diagnostic Breakdown (informational; does not alter PASS/FAIL)

| milestone | total diff | thin-stroke / edge | solid-block (>=3x3) | high-grad edge | flat-region |
|---|---|---|---|---|---|
| host-create-dialog | 1.88% | 1.54% | 0.34% | 1.84% | 0.04% |
| host-lan-screen | 1.15% | 0.92% | 0.23% | 1.12% | 0.04% |
| host-lobby-open | 1.75% | 1.54% | 0.21% | 1.74% | 0.01% |
| host-staging-host | 2.74% | 2.40% | 0.34% | 2.70% | 0.04% |
| host-staging-ready | 3.03% | 2.64% | 0.39% | 2.99% | 0.04% |
| joiner-lan-list | 1.29% | 1.05% | 0.24% | 1.25% | 0.04% |
| joiner-lan-screen | 1.15% | 0.92% | 0.23% | 1.12% | 0.04% |
| joiner-lobby-open | 1.75% | 1.54% | 0.21% | 1.74% | 0.01% |
| joiner-staging-joiner | 2.81% | 2.46% | 0.35% | 2.77% | 0.04% |

## Failures

- host-staging-host: diff 2.74% > limit 2.00%
- host-staging-ready: diff 3.03% > limit 2.00%
- joiner-staging-joiner: diff 2.81% > limit 2.00%

**Summary: 6/9 passed, 3 failed, 0 state mismatches, 0 size mismatches, 0 missing (tolerance=8, max_diff=2.00%, size=1024x768)**

**Gate: FAIL**
