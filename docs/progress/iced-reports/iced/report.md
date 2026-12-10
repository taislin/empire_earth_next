# iced compare (iced)

- A (toolkit): `build\fixture_game\20261209-185827-s0`
- B (iced, ui_iced.main_menu, ui_iced.single_player, ui_iced.settings, ui_iced.random_map, ui_iced.campaign, ui_iced.load_save, ui_iced.scenario_picker, ui_iced.pause_menu, ui_iced.chat_log, ui_iced.post_game, ui_iced.civ_builder, ui_iced.hud, ui_iced.save_game, ui_iced.game_tools, ui_iced.scenario_intro, ui_iced.diplomacy, ui_iced.scenario_editor, ui_iced.custom_campaign, ui_iced.campaign_scenario, ui_iced.civ_choice, ui_iced.chat_input, ui_iced.splash, ui_iced.editor_subscreens, ui_iced.campaign_editor, ui_iced.editor_triggers, ui_iced.lan_lobby, ui_iced.won_internet, ui_iced.won_dialogs, ui_iced.won_staging, ui_iced.modal_dialog): `build\fixture_game\20261209-190608-s0`
- tolerance 8; max diff 2.00%; expected size 1024x768; images: A | B | difference

| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |
|---|---|---|---|---|---|---|
| campaign-editor | 1.57% | 2.00% | PASS | - | 0, 0, 1023, 767 | [campaign-editor.png](campaign-editor.png) |
| campaign-picker | 1.25% | 2.00% | PASS | - | 52, 27, 845, 750 | [campaign-picker.png](campaign-picker.png) |
| campaign-scenario | 2.32% | 2.00% | FAIL | - | 52, 27, 983, 726 | [campaign-scenario.png](campaign-scenario.png) |
| chat-input | 1.38% | 2.00% | PASS | PT 4000, sel 1 | 1, 3, 1023, 767 | [chat-input.png](chat-input.png) |
| chat-input-observer | 0.94% | 2.00% | PASS | PT 4000, sel 1 | 1, 3, 1023, 767 | [chat-input-observer.png](chat-input-observer.png) |
| chat-log | 1.41% | 2.00% | PASS | PT 4000, sel 1 | 1, 3, 1023, 767 | [chat-log.png](chat-log.png) |
| civ-builder | 3.31% | 2.00% | FAIL | - | 156, 158, 864, 750 | [civ-builder.png](civ-builder.png) |
| civ-choice | 1.65% | 2.00% | PASS | PT 30, sel 0 | 0, 10, 1023, 719 | [civ-choice.png](civ-choice.png) |
| civ-load | 2.79% | 2.00% | FAIL | - | 156, 158, 864, 750 | [civ-load.png](civ-load.png) |
| civ-name | 2.13% | 2.00% | FAIL | - | 156, 158, 864, 750 | [civ-name.png](civ-name.png) |
| civ-save | 2.74% | 2.00% | FAIL | - | 156, 158, 864, 750 | [civ-save.png](civ-save.png) |
| confirm-dialog | 1.70% | 2.00% | PASS | PT 4000, sel 1 | 1, 3, 1023, 767 | [confirm-dialog.png](confirm-dialog.png) |
| custom-campaign | 1.75% | 2.00% | PASS | - | 52, 27, 919, 750 | [custom-campaign.png](custom-campaign.png) |
| diplomacy | 1.52% | 2.00% | PASS | PT 4000, sel 1 | 1, 3, 1023, 767 | [diplomacy.png](diplomacy.png) |
| editor | 0.97% | 2.00% | PASS | tab 0 | 25, 384, 1023, 767 | [editor.png](editor.png) |
| editor-elevation-tab | 0.69% | 2.00% | PASS | tab 1 | 25, 384, 1023, 767 | [editor-elevation-tab.png](editor-elevation-tab.png) |
| editor-hidden-ui | 0.25% | 2.00% | PASS | tab 4 | 512, 384, 1023, 767 | [editor-hidden-ui.png](editor-hidden-ui.png) |
| editor-instructions-tab | 0.57% | 2.00% | PASS | tab 6 | 20, 3, 1003, 535 | [editor-instructions-tab.png](editor-instructions-tab.png) |
| editor-map-tab | 1.07% | 2.00% | PASS | tab 0 | 25, 384, 1023, 767 | [editor-map-tab.png](editor-map-tab.png) |
| editor-players-ai | 1.44% | 2.00% | PASS | tab 5 | 0, 0, 749, 409 | [editor-players-ai.png](editor-players-ai.png) |
| editor-players-options | 1.82% | 2.00% | PASS | tab 5 | 0, 0, 775, 409 | [editor-players-options.png](editor-players-options.png) |
| editor-players-page2 | 1.93% | 2.00% | PASS | tab 5 | 0, 0, 778, 409 | [editor-players-page2.png](editor-players-page2.png) |
| editor-players-tab | 1.48% | 2.00% | PASS | tab 5 | 0, 0, 793, 503 | [editor-players-tab.png](editor-players-tab.png) |
| editor-tech-tab | 2.06% | 2.00% | FAIL | tab 5 | 0, 0, 794, 523 | [editor-tech-tab.png](editor-tech-tab.png) |
| editor-terrain-tab | 1.68% | 2.00% | PASS | tab 2 | 25, 384, 1023, 767 | [editor-terrain-tab.png](editor-terrain-tab.png) |
| editor-triggers-areas | 1.15% | 2.00% | PASS | tab 4, sub 4 | 0, 12, 1023, 767 | [editor-triggers-areas.png](editor-triggers-areas.png) |
| editor-triggers-conditions | 1.77% | 2.00% | PASS | tab 4, sub 1 | 0, 12, 1023, 767 | [editor-triggers-conditions.png](editor-triggers-conditions.png) |
| editor-triggers-effects | 1.41% | 2.00% | PASS | tab 4, sub 2 | 0, 12, 1023, 767 | [editor-triggers-effects.png](editor-triggers-effects.png) |
| editor-triggers-objects | 1.72% | 2.00% | PASS | tab 4, sub 3 | 0, 12, 1023, 767 | [editor-triggers-objects.png](editor-triggers-objects.png) |
| editor-triggers-tab | 0.55% | 2.00% | PASS | tab 4, sub 0 | 0, 12, 1023, 767 | [editor-triggers-tab.png](editor-triggers-tab.png) |
| editor-units-tab | 1.37% | 2.00% | PASS | tab 3 | 0, 0, 1023, 767 | [editor-units-tab.png](editor-units-tab.png) |
| game-tools | 0.77% | 2.00% | PASS | - | 413, 28, 610, 710 | [game-tools.png](game-tools.png) |
| hud | 0.50% | 2.00% | PASS | PT 30, sel 0 | 230, 3, 1023, 767 | [hud.png](hud.png) |
| hud-building | 0.80% | 2.00% | PASS | PT 3000, sel 1 | 1, 3, 1023, 767 | [hud-building.png](hud-building.png) |
| hud-one-unit | 0.76% | 2.00% | PASS | PT 2000, sel 1 | 2, 3, 1022, 767 | [hud-one-unit.png](hud-one-unit.png) |
| hud-selected | 0.92% | 2.00% | PASS | PT 1000, sel 5 | 2, 3, 1021, 767 | [hud-selected.png](hud-selected.png) |
| hud-training-queue | 1.25% | 2.00% | PASS | PT 4000, sel 1 | 0, 3, 1023, 767 | [hud-training-queue.png](hud-training-queue.png) |
| in-game-load | 0.27% | 2.00% | PASS | - | 26, 22, 999, 743 | [in-game-load.png](in-game-load.png) |
| load-game | 0.31% | 2.00% | PASS | - | 26, 22, 999, 743 | [load-game.png](load-game.png) |
| main-menu | 1.94% | 2.00% | PASS | - | 0, 3, 958, 765 | [main-menu.png](main-menu.png) |
| modal-cancel | 1.16% | 2.00% | PASS | - | 6, 3, 958, 765 | [modal-cancel.png](modal-cancel.png) |
| modal-message | 1.15% | 2.00% | PASS | - | 6, 3, 958, 765 | [modal-message.png](modal-message.png) |
| modal-password | 1.25% | 2.00% | PASS | - | 6, 3, 958, 765 | [modal-password.png](modal-password.png) |
| modal-yes-no-cancel | 1.18% | 2.00% | PASS | - | 6, 3, 958, 765 | [modal-yes-no-cancel.png](modal-yes-no-cancel.png) |
| pause-menu | 1.82% | 2.00% | PASS | PT 4000, sel 1 | 1, 3, 1023, 767 | [pause-menu.png](pause-menu.png) |
| post-game | 0.93% | 2.00% | PASS | - | 96, 10, 934, 745 | [post-game.png](post-game.png) |
| post-game-economy | 1.13% | 2.00% | PASS | - | 96, 10, 989, 745 | [post-game-economy.png](post-game-economy.png) |
| post-game-epoch | 1.00% | 2.00% | PASS | - | 96, 10, 945, 745 | [post-game-epoch.png](post-game-epoch.png) |
| post-game-military | 1.15% | 2.00% | PASS | - | 96, 10, 933, 745 | [post-game-military.png](post-game-military.png) |
| post-game-misc | 1.31% | 2.00% | PASS | - | 96, 10, 934, 745 | [post-game-misc.png](post-game-misc.png) |
| post-game-society | 1.20% | 2.00% | PASS | - | 96, 10, 933, 745 | [post-game-society.png](post-game-society.png) |
| post-game-timeline | 1.35% | 2.00% | PASS | - | 96, 10, 939, 745 | [post-game-timeline.png](post-game-timeline.png) |
| random-map-combo-open | 1.75% | 2.00% | PASS | - | 60, 10, 989, 749 | [random-map-combo-open.png](random-map-combo-open.png) |
| random-map-setup | 1.58% | 2.00% | PASS | - | 60, 10, 989, 749 | [random-map-setup.png](random-map-setup.png) |
| save-game | 0.58% | 2.00% | PASS | PT 4000, sel 1 | 26, 23, 999, 743 | [save-game.png](save-game.png) |
| scenario-intro | 5.10% | 2.00% | FAIL | - | 3, 2, 1020, 765 | [scenario-intro.png](scenario-intro.png) |
| scenario-intro-hints | 2.75% | 2.00% | FAIL | - | 3, 2, 1020, 765 | [scenario-intro-hints.png](scenario-intro-hints.png) |
| scenario-intro-history | 9.21% | 2.00% | FAIL | - | 3, 2, 1020, 765 | [scenario-intro-history.png](scenario-intro-history.png) |
| scenario-intro-map | 0.52% | 2.00% | PASS | - | 3, 2, 1020, 765 | [scenario-intro-map.png](scenario-intro-map.png) |
| scenario-picker | 0.28% | 2.00% | PASS | - | 26, 22, 999, 743 | [scenario-picker.png](scenario-picker.png) |
| settings-audio | 1.11% | 2.00% | PASS | - | 20, 21, 1003, 760 | [settings-audio.png](settings-audio.png) |
| settings-in-game | 0.80% | 2.00% | PASS | PT 4000, sel 1 | 20, 25, 1003, 760 | [settings-in-game.png](settings-in-game.png) |
| settings-interface | 1.13% | 2.00% | PASS | - | 20, 21, 1003, 760 | [settings-interface.png](settings-interface.png) |
| settings-video | 0.94% | 2.00% | PASS | - | 20, 25, 1003, 760 | [settings-video.png](settings-video.png) |
| single-player | 1.35% | 2.00% | PASS | - | 220, 27, 851, 690 | [single-player.png](single-player.png) |
| splash | 1.65% | 2.00% | PASS | - | 206, 170, 807, 749 | [splash.png](splash.png) |

## Text mask (informational; does not alter PASS/FAIL)

Text pixels: where a capture differs from the same screen drawn with `EE_TEST_BLANK_GLYPHS=1` (every glyph
empty, the layout unchanged), A and B united, grown by 1 px. `non-text` is the A/B difference
outside that mask; `blank A/B` compares the two blank captures (the screens with all text gone).
Images: `<name>.nontext.png` (difference outside the mask; text dimmed blue), `<name>.blank.png`.

| milestone | total | in text mask | non-text | blank A/B | mask | ink A | ink B |
|---|---|---|---|---|---|---|---|
| campaign-editor | 1.57% | 1.29% | 0.28% | 0.28% | 3.96% | 2.13% | 2.06% |
| campaign-picker | 1.25% | 1.21% | 0.04% | 0.04% | 2.68% | 1.55% | 1.53% |
| campaign-scenario | 2.32% | 2.23% | 0.09% | 0.09% | 8.08% | 4.29% | 3.93% |
| chat-input | 1.38% | 0.84% | 0.53% | 0.72% | 1.64% | 0.82% | 0.62% |
| chat-input-observer | 0.94% | 0.60% | 0.34% | 0.50% | 1.24% | 0.65% | 0.46% |
| chat-log | 1.41% | 1.00% | 0.42% | 0.55% | 1.96% | 1.01% | 0.78% |
| civ-builder | 3.31% | 2.56% | 0.75% | 0.75% | 6.66% | 3.12% | 3.03% |
| civ-choice | 1.65% | 1.64% | 0.01% | 0.01% | 6.30% | 3.24% | 3.28% |
| civ-load | 2.79% | 1.85% | 0.94% | 0.94% | 4.94% | 2.32% | 2.21% |
| civ-name | 2.13% | 1.33% | 0.80% | 0.80% | 4.06% | 1.93% | 1.88% |
| civ-save | 2.74% | 1.91% | 0.83% | 0.83% | 5.22% | 2.45% | 2.33% |
| confirm-dialog | 1.70% | 1.36% | 0.34% | 0.43% | 2.97% | 1.51% | 1.33% |
| custom-campaign | 1.75% | 1.70% | 0.05% | 0.05% | 5.30% | 2.73% | 2.66% |
| diplomacy | 1.52% | 1.08% | 0.44% | 0.58% | 3.43% | 1.80% | 1.59% |
| editor | 0.97% | 0.39% | 0.59% | 0.59% | 0.68% | 0.26% | 0.27% |
| editor-elevation-tab | 0.69% | 0.33% | 0.36% | 0.41% | 0.61% | 0.28% | 0.24% |
| editor-hidden-ui | 0.24% | 0.05% | 0.20% | 0.24% | 0.05% | 0.02% | 0.00% |
| editor-instructions-tab | 0.57% | 0.26% | 0.32% | 0.32% | 1.12% | 0.53% | 0.49% |
| editor-map-tab | 1.07% | 0.44% | 0.63% | 0.68% | 0.73% | 0.28% | 0.27% |
| editor-players-ai | 1.44% | 0.47% | 0.96% | 1.00% | 1.63% | 0.79% | 0.72% |
| editor-players-options | 1.82% | 0.90% | 0.92% | 0.95% | 2.13% | 0.93% | 0.92% |
| editor-players-page2 | 1.93% | 0.56% | 1.37% | 1.53% | 1.68% | 0.80% | 0.75% |
| editor-players-tab | 1.48% | 1.08% | 0.40% | 0.40% | 3.00% | 1.41% | 1.33% |
| editor-tech-tab | 2.06% | 1.78% | 0.28% | 0.29% | 7.66% | 3.63% | 3.36% |
| editor-terrain-tab | 1.68% | 0.56% | 1.11% | 1.17% | 1.06% | 0.48% | 0.35% |
| editor-triggers-areas | 1.15% | 0.58% | 0.57% | 0.57% | 1.00% | 0.44% | 0.33% |
| editor-triggers-conditions | 1.77% | 1.00% | 0.77% | 0.77% | 1.73% | 0.74% | 0.57% |
| editor-triggers-effects | 1.41% | 0.70% | 0.70% | 0.70% | 1.22% | 0.53% | 0.40% |
| editor-triggers-objects | 1.72% | 0.88% | 0.84% | 0.84% | 1.51% | 0.66% | 0.49% |
| editor-triggers-tab | 0.55% | 0.15% | 0.40% | 0.40% | 0.25% | 0.10% | 0.10% |
| editor-units-tab | 1.37% | 0.80% | 0.58% | 0.63% | 3.09% | 1.46% | 1.26% |
| game-tools | 0.77% | 0.69% | 0.08% | 0.08% | 1.61% | 0.95% | 0.94% |
| hud | 0.50% | 0.26% | 0.25% | 0.25% | 0.42% | 0.20% | 0.18% |
| hud-building | 0.80% | 0.48% | 0.32% | 0.32% | 0.79% | 0.36% | 0.32% |
| hud-one-unit | 0.76% | 0.49% | 0.27% | 0.27% | 0.84% | 0.39% | 0.31% |
| hud-selected | 0.92% | 0.49% | 0.43% | 0.43% | 0.85% | 0.39% | 0.31% |
| hud-training-queue | 1.25% | 0.79% | 0.45% | 0.84% | 1.37% | 0.69% | 0.47% |
| in-game-load | 0.27% | 0.26% | 0.01% | 0.01% | 1.22% | 0.76% | 0.73% |
| load-game | 0.31% | 0.26% | 0.04% | 0.04% | 1.22% | 0.76% | 0.73% |
| main-menu | 1.94% | 1.62% | 0.32% | 0.64% | 2.61% | 1.27% | 1.20% |
| modal-cancel | 1.16% | 1.09% | 0.07% | 0.08% | 1.99% | 0.96% | 0.91% |
| modal-message | 1.15% | 1.14% | 0.00% | 0.00% | 2.08% | 0.95% | 0.90% |
| modal-password | 1.25% | 1.08% | 0.17% | 0.17% | 1.96% | 0.95% | 0.90% |
| modal-yes-no-cancel | 1.18% | 1.10% | 0.08% | 0.08% | 2.04% | 0.99% | 0.94% |
| pause-menu | 1.82% | 1.47% | 0.34% | 0.52% | 3.72% | 1.97% | 1.69% |
| post-game | 0.93% | 0.53% | 0.41% | 0.55% | 2.15% | 1.18% | 1.01% |
| post-game-economy | 1.13% | 0.62% | 0.50% | 1.00% | 2.72% | 1.62% | 1.10% |
| post-game-epoch | 1.00% | 0.50% | 0.50% | 0.50% | 1.69% | 0.88% | 0.85% |
| post-game-military | 1.15% | 0.61% | 0.54% | 0.54% | 2.27% | 1.18% | 1.14% |
| post-game-misc | 1.31% | 0.67% | 0.64% | 0.65% | 2.24% | 1.18% | 1.13% |
| post-game-society | 1.20% | 0.68% | 0.52% | 0.63% | 2.47% | 1.31% | 1.15% |
| post-game-timeline | 1.35% | 0.80% | 0.54% | 0.91% | 4.05% | 1.59% | 1.30% |
| random-map-combo-open | 1.75% | 1.65% | 0.10% | 0.11% | 4.57% | 2.39% | 2.23% |
| random-map-setup | 1.58% | 1.52% | 0.06% | 0.06% | 4.51% | 2.37% | 2.21% |
| save-game | 0.58% | 0.58% | 0.01% | 0.01% | 0.93% | 0.49% | 0.31% |
| scenario-intro | 5.10% | 4.58% | 0.52% | 0.52% | 15.85% | 9.00% | 8.82% |
| scenario-intro-hints | 2.75% | 2.23% | 0.52% | 0.52% | 7.79% | 4.43% | 4.33% |
| scenario-intro-history | 9.21% | 8.72% | 0.49% | 0.52% | 30.10% | 17.17% | 16.76% |
| scenario-intro-map | 0.52% | 0.00% | 0.52% | 0.52% | 0.00% | 0.00% | 0.00% |
| scenario-picker | 0.28% | 0.24% | 0.04% | 0.04% | 1.13% | 0.68% | 0.66% |
| settings-audio | 1.11% | 0.93% | 0.18% | 0.18% | 3.61% | 2.01% | 1.96% |
| settings-in-game | 0.80% | 0.80% | 0.01% | 0.01% | 3.20% | 1.74% | 1.69% |
| settings-interface | 1.13% | 0.92% | 0.22% | 0.22% | 3.36% | 1.89% | 1.84% |
| settings-video | 0.94% | 0.93% | 0.01% | 0.01% | 3.63% | 1.95% | 1.90% |
| single-player | 1.35% | 1.30% | 0.04% | 0.04% | 2.87% | 1.67% | 1.64% |
| splash | 1.65% | 0.78% | 0.86% | 1.29% | 0.94% | 0.65% | 0.25% |

## Failures

- campaign-scenario: diff 2.32% > limit 2.00%
- civ-builder: diff 3.31% > limit 2.00%
- civ-load: diff 2.79% > limit 2.00%
- civ-name: diff 2.13% > limit 2.00%
- civ-save: diff 2.74% > limit 2.00%
- editor-tech-tab: diff 2.06% > limit 2.00%
- scenario-intro: diff 5.10% > limit 2.00%
- scenario-intro-hints: diff 2.75% > limit 2.00%
- scenario-intro-history: diff 9.21% > limit 2.00%

**Summary: 57/66 passed, 9 failed, 0 state mismatches, 0 size mismatches, 0 missing (tolerance=8, max_diff=2.00%, size=1024x768)**

**Gate: FAIL**
