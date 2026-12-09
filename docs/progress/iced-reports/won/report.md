# iced compare (won)

- A (toolkit): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/lan_game/20261208-202131-s0`
- B (iced, ui_iced.main_menu, ui_iced.single_player, ui_iced.settings, ui_iced.random_map, ui_iced.campaign, ui_iced.load_save, ui_iced.scenario_picker, ui_iced.pause_menu, ui_iced.chat_log, ui_iced.post_game, ui_iced.civ_builder, ui_iced.hud, ui_iced.save_game, ui_iced.game_tools, ui_iced.scenario_intro, ui_iced.diplomacy, ui_iced.scenario_editor, ui_iced.custom_campaign, ui_iced.campaign_scenario, ui_iced.civ_choice, ui_iced.chat_input, ui_iced.splash, ui_iced.editor_subscreens, ui_iced.campaign_editor, ui_iced.editor_triggers, ui_iced.lan_lobby, ui_iced.won_internet, ui_iced.won_dialogs, ui_iced.won_staging): `/home/ubuntu/empire_earth_next/.dev/worktree/wise-forest/build/lan_game/20261208-202211-s0`
- tolerance 8; max diff 2.00%; expected size 1024x768; images: A | B | difference

| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |
|---|---|---|---|---|---|---|
| host-create-dialog | 1.88% | 2.00% | PASS | - | 11, 50, 1012, 742 | [host-create-dialog.png](host-create-dialog.png) |
| host-lan-screen | 1.15% | 2.00% | PASS | - | 11, 50, 1012, 742 | [host-lan-screen.png](host-lan-screen.png) |
| host-lobby-open | 1.75% | 2.00% | PASS | - | 162, 201, 798, 651 | [host-lobby-open.png](host-lobby-open.png) |
| host-staging-host | 2.70% | 2.00% | FAIL | - | 11, 50, 968, 742 | [host-staging-host.png](host-staging-host.png) |
| host-staging-ready | 2.97% | 2.00% | FAIL | - | 11, 50, 997, 742 | [host-staging-ready.png](host-staging-ready.png) |
| joiner-lan-list | 1.29% | 2.00% | PASS | - | 11, 50, 1012, 742 | [joiner-lan-list.png](joiner-lan-list.png) |
| joiner-lan-screen | 1.15% | 2.00% | PASS | - | 11, 50, 1012, 742 | [joiner-lan-screen.png](joiner-lan-screen.png) |
| joiner-lobby-open | 1.75% | 2.00% | PASS | - | 162, 201, 798, 651 | [joiner-lobby-open.png](joiner-lobby-open.png) |
| joiner-staging-joiner | 2.75% | 2.00% | FAIL | - | 11, 50, 968, 742 | [joiner-staging-joiner.png](joiner-staging-joiner.png) |

## Text mask (informational; does not alter PASS/FAIL)

Text pixels: where a capture differs from the same screen drawn with `EE_TEST_BLANK_GLYPHS=1` (every glyph
empty, the layout unchanged), A and B united, grown by 1 px. `non-text` is the A/B difference
outside that mask; `blank A/B` compares the two blank captures (the screens with all text gone).
Images: `<name>.nontext.png` (difference outside the mask; text dimmed blue), `<name>.blank.png`.

| milestone | total | in text mask | non-text | blank A/B | mask | ink A | ink B |
|---|---|---|---|---|---|---|---|
| host-create-dialog | 1.88% | 1.35% | 0.53% | 0.53% | 2.46% | 0.82% | 1.03% |
| host-lan-screen | 1.15% | 0.92% | 0.24% | 0.24% | 1.67% | 0.60% | 0.70% |
| host-lobby-open | 1.75% | 1.75% | 0.00% | 0.00% | 3.42% | 0.93% | 1.31% |
| host-staging-host | 2.70% | 2.48% | 0.21% | 0.21% | 4.60% | 1.59% | 1.79% |
| host-staging-ready | 2.97% | 2.55% | 0.42% | 0.43% | 4.74% | 1.61% | 1.83% |
| joiner-lan-list | 1.29% | 1.01% | 0.28% | 0.28% | 1.94% | 0.64% | 0.76% |
| joiner-lan-screen | 1.15% | 0.89% | 0.26% | 0.27% | 1.63% | 0.56% | 0.70% |
| joiner-lobby-open | 1.75% | 1.71% | 0.04% | 0.04% | 3.37% | 0.89% | 1.31% |
| joiner-staging-joiner | 2.75% | 2.45% | 0.30% | 0.30% | 4.59% | 1.55% | 1.78% |

## Failures

- host-staging-host: diff 2.70% > limit 2.00%
- host-staging-ready: diff 2.97% > limit 2.00%
- joiner-staging-joiner: diff 2.75% > limit 2.00%

**Summary: 6/9 passed, 3 failed, 0 state mismatches, 0 size mismatches, 0 missing (tolerance=8, max_diff=2.00%, size=1024x768)**

**Gate: FAIL**
