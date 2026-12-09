# iced: follow-up brief (2026-12-07)

The brief for the next agents on the iced UI migration. The spec is
[iced-migration-plan.md](iced-migration-plan.md) (Decisions, Testing "everything is unit tested", Playbook). Its
Status section is out of date (it stops at the main menu): bringing it current is part of this brief. This brief
records the state, the owner's rules and the work left, in order.

## The owner's rules

1. **Near-exact parity (2026-12-07).** Every iced screen matches the original toolkit screen near exactly: the same
   layout, textures, icons, fonts and every function. "A different design" is a failure. Only text rasterization and
   hover states may differ, and every remaining difference is named in the report.
2. **Everything unit tested**, in the same merge: logic (`update` per message, texts over a fake host, layout),
   interaction (`iced_test::Simulator` on `iced_tiny_skia`), snapshot goldens. A missing golden now fails unless
   `EE_ICED_NEW_GOLDENS=1`.
3. 0 unsafe in iced code; idiomatic Rust; no `repr(C)`; no addresses as handles; no new global mutable state; every
   `ui_iced.*` switch stays off by default until its screen passes the parity gate.

**Why parity failed so far:** the gates run with every iced switch off; the snapshot goldens compare iced with
itself; `tools/iced_compare.py` only reports. The iced HUD merged at 16% different, as a placeholder, and was called
"a different design". The parity gate below closes that.

## State on `rust` (after the iced-fix1 round 2 merge)

- 29 screens behind `ui_iced.*` switches, all off by default. Screen changes clear the frame (no leftover screen);
  a screen stack (HUD under dialogs, input to the top); keys, text, IME composition and the clipboard reach a
  focused iced input (HUD hotkeys still reach the game); the built-in serif font in game and tests.
- Fixed in round 2: the scenario editor drawn once (a set of form ids, no pseudo ids); the editor's sub-dialogs pass
  map clicks through; an action batch re-reads the top screen (RAII `UiLock`); one `ScreenSet` bitset instead of 29
  flags; missing goldens fail.
- All-29-switches compare over the tour (round 1, measured while the 3D world was blank, so the gameplay number is
  void): main menu 1.83%, single player 2.52%, random map 3.97%, settings 1.3-4.9%, gameplay 16.18%.
- The iced screens are still skins over live, hidden toolkit forms: they read and write the forms' controls.

## Work left, in order

### 1. The parity gate (DONE on `iced-parity-gate`; baseline measured with 3D world drawn)

- `tools/iced_compare.py` is now an enforcing parity gate (unit-tested in `tools/iced_compare_tests.py`):
  - `--max-diff` (float percent, default `2.0`), per-milestone override table (`--overrides JSON` and repeatable
    `--override MILESTONE=MAX_DIFF:REASON`, requiring a non-empty reason), printed in `report.md` and `report.json`.
  - Exits non-zero whenever any milestone exceeds its threshold or any gameplay milestone (form 11 or an in-game dialog
    stacked over form 11) has missing or mismatched state (`pt` / `selection`) between run A and run B.
- `tools/harness/fixture_game.py --exercise iced` ported from `origin/iced-fix1-wip` and fixed live on `rust`:
  - Adds `settings` (video/audio/interface), deterministic `EE_TEST_SEED=2` + `EE_SIM_CAPTURE=''` + `halt`/`freeze`,
    and a unit-selected gameplay milestone (`hud-selected`, 5 units via `box_step` at PT 220 showing command grid &
    portrait). Records `stack`, `pt`, and `selection` in `summary.json` / `milestones.json`.
  - Stages `Data/Campaigns/IcedTourCustom.ssa` so `custom-campaign` opens without the "none found" modal; uses
    `civ-save` (form 16) because `new_civ` is hidden when entering Civ Builder from Game Tools; opens `chat-log` via
    `mg_prev` (`0xb26`, since Previous Messages is hidden in single-player) and closes it via iced `close`; fixes
    stale iced-widget listings on form transitions in `iced_listing` and `menu_trigger`.
  - **Two pre-existing runtime blockers** (not in harness/iced) prevent reaching 2 screens on `rust` (`375a0fa17`):
    1. `campaign-scenario` / `civ-choice` (forms 33/35): clicking a campaign on form 8 panics in
       `crates/ee_ui/src/bgobj.rs:246` (`a background tile out of its grid`).
    2. `post-game` (form 25): exiting a random-map game via `go_exit_yes` (`0x1c13`) either panics in
       `crates/ee_sim/src/astar/path_search.rs:688` (`live path search handle`) if the AI started exploring, or clears
       the map (`map 0`) and hangs in `leave_map` before popping form 28.
  - Splash and the WON/LAN lobbies remain outside `--exercise iced`.

#### Baseline parity table (`375a0fa17`, 3D world drawn, tolerance 8, limit 2.00%)

All 26 milestones measured with `tools/iced_compare.py --max-diff 2.0` (0 / 26 PASS; all 7 gameplay/dialog milestones
matched on exact PT and selection):

| Milestone | `ui_iced.*` switch | Differing | Gameplay state (A = B) | Gate (≤ 2.00%) |
|---|---|---|---|---|
| `game-tools` | `game_tools` | 2.04% | — | FAIL |
| `scenario-picker` | `scenario_picker` | 2.12% | — | FAIL |
| `load-game` | `load_save` | 2.20% | — | FAIL |
| `main-menu` | `main_menu` | 3.26% | — | FAIL |
| `single-player` | `single_player` | 3.48% | — | FAIL |
| `random-map-setup` | `random_map` | 3.85% | — | FAIL |
| `campaign-picker` | `campaign` | 4.01% | — | FAIL |
| `civ-builder` | `civ_builder` | 4.15% | — | FAIL |
| `settings-interface` | `settings` | 4.17% | — | FAIL |
| `settings-audio` | `settings` | 4.37% | — | FAIL |
| `settings-video` | `settings` | 4.93% | — | FAIL |
| `save-game` | `save_game` | 8.51% | PT 220, sel 5 | FAIL |
| `hud` | `hud` | 15.74% | PT 30, sel 0 | FAIL |
| `hud-selected` | `hud` | 21.72% | PT 220, sel 5 | FAIL |
| `diplomacy` | `diplomacy` | 24.53% | PT 220, sel 5 | FAIL |
| `chat-input` | `chat_input` | 26.65% | PT 220, sel 5 | FAIL |
| `pause-menu` | `pause_menu` | 44.86% | PT 220, sel 5 | FAIL |
| `custom-campaign` | `custom_campaign` | 48.28% | — | FAIL |
| `chat-log` | `chat_log` | 69.49% | PT 220, sel 5 | FAIL |
| `campaign-editor` | `campaign_editor` | 86.63% | — | FAIL |
| `civ-save` | `civ_builder` | 97.81% | — | FAIL |
| `editor-players-tab` | `editor_subscreens` | 99.82% | — | FAIL |
| `editor` | `scenario_editor` | 99.88% | — | FAIL |
| `editor-map-tab` | `editor_subscreens` | 99.88% | — | FAIL |
| `editor-terrain-tab` | `scenario_editor` | 99.91% | — | FAIL |
| `editor-triggers-tab` | `editor_triggers` | 99.91% | — | FAIL |

### 2. The HUD: rebuild to near-exact parity

The iced HUD (`iced_ui/hud.rs`) is a placeholder: flat text buttons ("Menu", "Dipl", "Tech", "Chat"), a plain
resource text strip, control-group buttons instead of the command panel, a "Minimap" box. It has no command grid, no
portraits, no minimap, no resource icons, no idle-citizen button. The original: a stone top bar with icon buttons
and the epoch plaque; a stone resource bar with icons; a carved-stone bottom panel with the selected unit's
command grid (3 x 3: controls 78-86, plus Cancel UI Mode 244), portraits and shortcuts; the real minimap in a spear
frame.

Recommended approach (from the HUD lane's study): a **data-driven mirror of form 11** (`scott_main_game_form`).
Walk the toolkit's live control list in draw order and draw each visible control with its current texture cut,
rectangle, text, font and colour through `ee_iced` skins; clicks keep going to the toolkit control
(`TriggerControl` / `event_for_control`). That brings the command buttons and their enabled state, the portraits,
the idle-citizen and resource icons over at once, because the toolkit sets them per frame. Check first that the
control state carries the current texture and cut (`ee_ui` `controlobj` / `draw`). Hand-building each panel is
unlikely to reach 2%.
- Sources: `data/db` `dbuiforms.csv` (form 11), `dbuicontrols.csv` (type, rectangles as fractions, textures and
  cuts, fonts, colours, help ids), `dbuiback.csv`, `dbuicontrolevents.csv`; `ee_game/src/screens` `hud*.rs`,
  `hud_ctl`, `command_panel`, `command_units`, `icon_bar`, `main_game*`, `status_box`, `portrait`, `mini_map`;
  `ee_ui` `controlobj`, `buttonobj`, `draw`, `draw2d`, `background`, `status`. Control ids already named in
  `hud.rs`.
- The minimap: draw it the toolkit's way now (its CPU cells, `screens/mini_map*`) behind a seam for the renderer's
  minimap texture (renderer R3.8, [renderer-followup.md](renderer-followup.md)).
- World clicks pass through as today (`takes_mouse`, tested).
- Target: at most 2% at the gameplay milestone with the world drawn, the rest named (text rasterization).

### 3. Every other screen to parity

From the gate's list in step 1: fix each screen that fails, menus first (closest: main menu, single player,
settings, campaign, load / scenario picker, random map), then the in-game dialogs, the civ builder, the editor
family.

### 4. The LAN and WON screens (branch `iced-won`)

- On `rust` (merge of `iced-won` 270913e79): the LAN/WON hosts in `iced_ui/won/`; `ee_won_lobby::lanview` (typed
  LAN reads and actions); the lobby bridge on the screen stack (while the WON lobby is up the stack is its one iced
  screen, or empty while one of the lobby's own modal dialogs is up; a set-once wait filter pumps iced inside the
  lobby's own message loops; lobby actions run outside the UI lock because they can enter those loops); the LAN
  lobby screen on the real LAN logic; `lobbystrings` (lobby texts by the old GUI's ids, en and de tested); LAN texts
  translated; `lan_game.py --config ui_iced.lan_lobby=true` drives both ends through iced (host, join, ready, start,
  60 s of play: PASS on the branch). Fixed on the way: the LAN game list never refreshed; the LAN games tab opened
  staging. Known cosmetic: the "Player Options" heading overlaps the panel's corner ornament.
- On `origin/iced-won-wip` (never run in the game, not merged): translations for `won_staging`, `won_internet`,
  `won_dialogs`, each with a no-literal-English test. They also dropped controls as "invented" (civilization per
  slot, AI difficulty, the population picker, Victory, cheats/record, fake MOTD/news): check every drop against the
  original screen before merging. Found there: Start Game never launched on `won_staging` (no countdown tick was ever
  sent; now `StartCountdown` starts, the countdown is leftover to remove); `lobbystrings::parse` does not join
  `"..."+\` continuation lines (`GettingStartedCtrl.DescText` is cut short); the Internet list header reads
  "Games: 3 ((No Filter))"; the dialogs' connection-state words borrow the nearest ids.
- Left: merge and run the WIP (rebuild; the LAN gate with `ui_iced.lan_lobby=true ui_iced.won_staging=true`;
  `gates.sh`; the rust gate; the ratchet); the WON dialogs as iced dialogs in the stack (the lobby's
  `Op::MessageBox | MessageBoxRows | YesNo` and `RunOpWithStatus*` in `lobbyops.rs`); the Internet screens on the
  real routing/login logic (real failure states, no fake data, no invented protocol); and **parity with the original
  lobby screens** (`ee_won_gui`'s `.cfg` screens): the LAN layout is its own design so far; compare each screen with
  the gate and match it.

### 5. Phase 2 Review & Item 11 (DONE on `iced-p2-item11-panel`, 2026-12-08)

- **Module restructure:** `crates/ee_game/src/iced_ui/mod.rs` split from 4,346 lines down to 821 lines by
  extracting `mailbox.rs`, `runtime.rs`, `mod_tests.rs`, and `bridge/{mod,menus,hud,editor,setup,dialogs}.rs`
  with zero behavior changes and zero new `unsafe`.
- **28/28 test matrix complete:** all 28 screen `*_tests.rs` files now verify toolkit event dispatch
  (`event_for_control` / `control_event_for` / `is_*_event` / action dispatch) AND `800×600` + `1920×1080`
  layout bounds (non-empty, positive-size, in-bounds, non-overlapping probes).
- **`SkinnedPanel` edge scaling fix (`crates/ee_iced/src/controls.rs`):** removed integer `.round()` on edge
  (`7*sx`/`7*sy`) and ornate corner (`28*sx`/`38*sy`) dimensions so `SkinnedPanel` matches `screens::frame`'s
  exact floating-point scaling (dropping `save-game` from 1.89% to 0.96% PASS and `civ-choice` from 1.83% to
  1.60% PASS).
- **Owner decisions recorded:** WON layouts live in pure Rust (`iced_ui/won/layout.rs`) rather than parsing
  legacy `.cfg` files at runtime; wide-window scenario editor keeps its right-anchored minimap while parity is
  gated deterministically at `1024×768` (4:3).
- **Latest single-commit Linux `tools/gates.sh --iced` results at `f8023036d`** (`--all-switches --tolerance 8 --max-diff 2.0 --size 1024x768`, built-in fonts only, universal state + hollow-milestone content checks, 0 state/size/missing/content mismatches; `docs/progress/iced-reports/` still needs replacement from a single-commit **Windows** `tools/gates.sh --iced` run):
  - `tour`: **1/8 PASS** on Linux (`gameplay` 0.64%; Windows was **8/8 PASS** at `874672d80` prior to unconditional built-in font isolation).
  - `iced`: **15/34 PASS** on Linux (`editor-triggers-tab` 0.53%, `hud` 0.65%, `editor` 0.90%, `editor-map-tab` 0.91%, `save-game` 0.96%, `hud-selected` 1.14%, `scenario-picker` 1.17%, `load-game` 1.18%, `editor-triggers-areas` 1.27%, `editor-players-tab` 1.41%, `editor-terrain-tab` 1.53%, `game-tools` 1.59%, `editor-triggers-effects` 1.69%, `splash` 1.71%, `chat-input` 1.75%; Windows was **26/34 PASS** at `874672d80` before the `campaign-scenario`, `civ-save`, `civ-builder`, `campaign-editor`, `custom-campaign`, `editor-terrain-tab`, and `editor-triggers-*` fixes).
  - `won`: **6/9 PASS** (`host-lan-screen` 1.15%, `joiner-lan-screen` 1.15%, `joiner-lan-list` 1.29%, `host-lobby-open` 1.75%, `joiner-lobby-open` 1.75%, `host-create-dialog` 1.88%; remaining 3 staging milestones `2.70%–2.97%` are `0.21%–0.42%` non-text).
- **Remaining diff root causes (visually verified with `--text-mask`):**
  - *Font rasterization (`cosmic-text` vs toolkit bitmap/stb) + minor panel/bevel blending:* accounts for the `2.06%–3.48%` band on `editor-triggers-conditions` (`2.06%`, `1.06%` non-text), `chat-log` (`2.11%`, `1.16%` non-text), `settings-*` (`2.35%–2.68%`), `random-map-setup` (`2.36%`, `0.84%` non-text), `civ-choice` (`2.50%`, `0.86%` non-text), `pause-menu` (`2.51%`, `1.04%` non-text), `diplomacy` (`2.57%`, `1.57%` non-text), `single-player` (`2.67%`, `1.37%` non-text), `post-game` (`2.96%`, `1.83%` non-text), `main-menu` (`3.04%`, `1.42%` non-text), `campaign-editor` (`3.17%`, `0.72%` non-text), `campaign-scenario` (`3.31%`, `0.60%` non-text), `campaign-picker` (`3.38%`), and `custom-campaign` (`3.48%`).
  - *Dense text screens (text-only residue):* `civ-save` (`3.74%`, modal clipping fixed — no bleeding text), `civ-builder` (`4.98%`, `0.81%` non-text, exact 25 rows + working scrollbar), `scenario-intro` (`5.85%`, `1.21%` non-text, `15.85%` text mask).
  - *WON staging text residue:* `host-staging-host` (`2.70%`, `0.21%` non-text), `joiner-staging-joiner` (`2.75%`, `0.30%` non-text), `host-staging-ready` (`2.97%`, `0.42%` non-text).
  - *WON Internet login (`host-lobby-open` / `joiner-lobby-open`):* now **1.75% PASS** (`0.00%–0.04%` non-text) matching the original Sierra.com Init Failed / Internet lobby views in pure-Rust `won/layout.rs` constants.
- Still deferred to Phase 3: theme-as-data serde loader, typed sound-cache owner, HUD frame-time benchmark, and
  removing legacy toolkit forms once switches default on.

### 5a. The text mask and the toolkit's text layout (`iced-assist`, 2026-12-08)

- `tools/iced_compare.py --text-mask` measures text instead of guessing it: `EE_TEST_BLANK_GLYPHS=1` gives every
  built-in face empty outlines (layout unchanged), both sides run once more that way, and each milestone's
  difference is split into the part inside the text pixels (A and B united, grown 1 px) and the non-text part, plus
  the blank captures' own difference. The old `--text-breakdown` (shape heuristics that counted moved borders and
  icon edges as text) is gone. Windows baseline (`ac8c4bb90`, iced exercise): the settings tabs, random map, the
  file pickers and single player are text only (non-text 0.01-0.22%); the in-game stack shares the HUD's ~1.1%
  non-text; civ builder, diplomacy, campaign editor and the editor terrain tab carry 1.2-4.4% non-text.
- "Text" in the mask is not only rasterization: the screens guessed font sizes per label (`25.8 * sy`, `20 * sy`
  for Tahoma 24, ...) and cosmic-text lays text out with fractional advances and kerning, so lines are wider and
  break at other words. `iced_ui/toolkit_text.rs` lays text out with the toolkit's own font (its whole-pixel
  advances, ascent, line pitch, the multi-line label's word wrap and window-scaled size) and `ee_iced::PlacedText`
  draws each glyph there; on the briefing every line now breaks and stands where the toolkit's does. The other
  screens' labels still need moving to it.
- The toolkit's 2D bitmap of a control covers `left..=right + 1` (`theme::bitmap_frac_rect`); map backdrops are
  drawn at `UIBFull`'s scale (`theme::map_backdrop`), from the picture the toolkit's `LoadBackground` decoded
  (kept on the background record; no file I/O on the UI poll path, no global cache).

#### 5a, round 2: the band on the toolkit's text layout (`iced-assist`, 2026-12-08)

- `toolkit_text` now places every one-line control text as the toolkit does, from the code: `label_line`
  (`label_one_line_location`: the text rectangle the control's inset by border + 1, left / centred / right, centred
  vertically, the fit-to-text margin), `button_line` (`UIButton::CopyData`: inset by the border only), `toggle_line`
  (check box and radio label beside the 20 px column, or beside a scaled bitmap for radio tabs; measured: beside the
  column the pen is at the label's own left edge), `list_row` (`UILBString`), and `TextLayout`/`ControlFont`
  (`SetupFont`: the table size; `mScaleToControl` the closest size to the control's height less twice its border,
  `height * 72 / 96 + 1`; the line-of-text controls scaled to the window). Most settings, diplomacy and chat texts are
  scaled to their control, which is where the screens' guessed sizes (`25.8 * sy` ...) came from.
- `ee_iced` `SkinnedToggle`, `FlatButton` and `SkinnedCombo` take `placed_label` (glyphs relative to the control).
- Moved: settings (all tabs), random map, pause menu, post-game, chat input, chat log, diplomacy, custom campaign
  (its boxes' bevel is the record's 1 px), civ builder (also its rectangles to the toolkit's whole pixels).
- Measured with `--text-mask` (Windows, 1024 x 768; total / in text / non-text): settings video 2.34/2.33/0.01 ->
  0.94/0.93/0.01, audio 2.38/2.20/0.18 -> 1.11/0.93/0.18, interface 2.31/2.09/0.22 -> 1.13/0.92/0.22, random map
  2.80/2.73/0.06 -> 1.58/1.52/0.06, post-game 2.19/1.32/0.87 -> 1.96/1.27/0.69 (all PASS); custom campaign
  4.02/3.37/0.64 -> 2.46/2.36/0.09, pause 3.38/2.26/1.12 -> 2.58/1.47/1.12, diplomacy 4.67/2.18/2.49 ->
  3.67/1.18/2.49, chat input 2.36 -> 2.33, chat log 2.55 -> 2.46, civ builder 3.96/2.71/1.25 -> 3.61/2.17/1.44, civ
  save 7.12 -> 6.57.
- Found, not fixed yet:
  - The in-game dialogs' non-text is the HUD's own ~1.1% (hud-selected): the portrait, stance and command icons and
    the unit icon bar stand on the same pixels (shift 0) but differ in colour/filtering (A is crisper and more
    saturated). Growing the HUD bitmaps by the `left..=right+1` pixel made it worse (hud 0.49 -> 1.36%,
    hud-selected 1.60 -> 3.56%): reverted. Under a dialog the toolkit also leaves out the HUD texts the dialog's
    rectangle covers (`UIForm::DrawClippedText` around the form's clip rectangles).
  - Diplomacy and chat input's silver frame (`EEGenericBack`, small corners): the toolkit's left edge loses its
    outer texel column, the top its outer two rows, the right edge its inner two columns; the iced frame draws the
    whole 7-texel strips (`screens::frame` edges vs `SkinnedPanel`).
  - Campaign scenario's backdrop (14% non-text): no global shift; the iced picture drifts against the toolkit's
    from 0 at the left to -0.6 px at the right and bottom (the toolkit draws it about 0.6 px larger in both axes
    than `map_backdrop_size`).
  - Civ builder: the toolkit draws no text in its bonus lists (type 1011, `kDbControlCBListBox`; its scroll bar
    shows that the list has lines), the iced lists do: toolkit ink 0.56% vs iced 2.31% is that list, not a face.
  - WON staging is text: host-staging-host 2.74% = 2.46 text + 0.28 non-text, host-staging-ready 3.03 = 2.54 +
    0.49, joiner-staging-joiner 2.81 = 2.47 + 0.34; iced draws more ink (2.29-2.36% vs the lobby's 1.55-1.57%), so
    its labels are larger or wider than the lobby GUI's: next, the same layout on the lobby's own fonts.
  - The Internet lobby screens now pass (host/joiner-lobby-open 1.75%: 1.71 text, 0.04 non-text).

### 5b. The gate, coverage and function round (`iced5-gate`, 2026-12-09)

- **Region limits** (`tools/iced_compare.py` REGION_LIMITS): the conditions / effects "detail pane" is the right-hand
  detail workbench again (x 328..1016, y 454..602 at 1024 x 768: the area those milestones are about; fe00da8b7 had
  moved it to a lower strip and raised the limits to 10% / 8%). `tools/iced_region_calibrate.py` records the platform
  and commit it measured; `docs/progress/iced-region-calibration.json` is its unedited output from a Windows gate
  run, each limit just above the measured right view (table in REGION_LIMITS' comment). WRONG_VIEW_PEERS lives in
  iced_compare and is checked in every run (check_content_assertions 5: each peer's iced capture must fail the
  milestone's limits); `test_wrong_view_fails_every_region_limit` runs over the gate's real captures
  (`gates.sh --iced` runs it with EE_ICED_REQUIRE_CAPTURES=1; skipped without captures elsewhere).
- **Coverage from the code** (`tools/iced_view_coverage.py`): the views are the variants of the iced screens' view
  enums (ScreenId, EditorTab, SubscreenKind, PlayersPage, TriggerSubScreen, the post-game / settings / intro pages,
  the civ builder's dialogs, the lobby's views, tabs and dialogs, the staging room's bottom tabs), the settings'
  in-game variant and the HUD's selection states; each must be named by an inventory view ("code") with a milestone
  or a reason it cannot be reached ("deferred", "next coverage wave", a Simulator test are refused). New iced
  milestone here: settings-in-game (the others came with iced-coverage-complete).
- **The HUD states**: the fixture reports what is selected ("selinfo <id> type <t> building <0|1> queue <n>",
  boxsel.rs) and clicks a unit by class where the game's picker finds it (`pickselect <form> <type> 0`, orders.rs);
  hud-building asserts the capitol (type 0x29, a building) and hud-training-queue that its queue grew (C x 5). Each
  state has its own golden (hud_one_unit, hud_several_units, hud_building, hud_training_queue).
- **Function**: team lines through the lobby's ChatCtrl.NormalChat / TeamChat templates ("(Team)" from the
  resource file, in the LAN game room; the staging room's team panel is upstream's iced-coverage-complete, which
  follows the lobby's live tab); a wire test from `send_chat_line(team)` to the teammate's object; the effect
  palette's "All" chip, filter placeholder and "<NONE>" are back (string table); one Hide UI rule for both editor
  screens; the lobby screens preload their pictures (joiner-lan-screen 72.25% -> 1.15%).
- Merged with iced-coverage-complete (2114a9bca): its milestones, its players pages and its staging team panel
  replaced this round's own versions of them; kept from here: the HUD states' lag-aware steps and assertions, the
  tour's iced settle, settings-in-game, the Hide UI round trip check, the code-derived coverage, the region work.
- **Found, not done** (the WON lobby's iced LAN screen): its LAN / Direct Connect / Options / Help root tabs are
  drawn but do nothing, and the screen does not follow the lobby's own tab (lan_game.py clicks the lobby's hidden
  controls): host-direct-connect, host-lobby-options and host-lobby-help compare the toolkit's tab page with the
  iced LAN list (4.28% / 31.08% / 47.17%). The iced Direct Connect, Options (General / Chat / Friends) and Help pages
  are to be built (the WonDialogs screen has Direct Connect and Lobby Options dialogs; Help has no iced view).

#### 5b. Fonts from data, the frame's scale, the CJK fonts (`iced5-fonts`, 2026-12-09)

- **The UI tables at run time.** `iced_ui/ui_db.rs` (`UiDb`) compiles the game's `Data/db` `dbuiforms`, `dbuifonts`
  and `dbuicontrols` with `ee_data`'s text compiler (the toolkit's own compile), once per iced runtime (no static,
  no `include_bytes!`): an edit to `Data/db/dbuifonts.csv` reaches iced at the next start. Each screen resolves its
  text controls' fonts from their records (form + `mFormIndex`) when its assets load (`ScreenFonts`), sized as
  `SetupFont` sizes them (table / control / window, `ee_ui::font_scales_to_window`), with the form's designed
  height from `dbuiforms`. Controls the port adds past the database (`AddControlLike`: the settings' port controls,
  the lobby's engine column) take their template's record. The HUD's size buckets are gone (`FontCache::control_px`).
- **No `ControlFont::tahoma(...)` literal is left** in the screens. The scenario editor's screens have no records:
  they draw with the game's global fonts from `gamecpp::startup`'s table (`ControlFont::global`: `gU531930` Arial 10,
  `gU531938` Arial 14; the unit list was 12 px, the toolkit's is 10).
- **The WON lobby's fonts** live only in the translations' `_LobbyResource.cfg` `Font:` lines: taken out once into
  `iced_ui/won/fonts.rs` (`LOBBY_FONTS`, a test keeps it equal to the files; never parsed at run time), the row
  chosen by the strings' language. The staging room: text `DefaultFont` (13 px), headings `BoldFont`, buttons and
  option tabs `MediumFont` (15 px bold in English).
- **No ambient render scale.** `ee_iced`'s `CURRENT_RENDER_SCALE` thread_local is gone: `Target::scale()`, handed by
  the runtime to each screen's `FontCache` before the frame; `shadow_offset_logical(scale)`.
- **CJK.** Source: Noto Sans CJK 2.004 region subsets (KR, SC, TC; Regular and Bold; SIL OFL), fetched pinned by
  `tools/fetch_posix.py fonts-cjk` into `toolchain/fonts-cjk`, copied by `tools/open_data.py` into a tree's
  `Data/Fonts` (build, sync; `pack` requires them), so the **media release** ships them and `tools/fetch_data.py`
  puts them in `data/Fonts` (the next `open-media-*` release, published at the merge to `main`, carries them). A
  CJK locale without its font is an error in the game log (`iced: ERROR: the Korean translation needs a CJK font
  ...`). The toolkit layout gives a CJK character a full em. The font audit draws every screen with the ko, zh-CN
  and zh-TW string tables and lobby texts and checks the CJK font draws every CJK character (20 screens show
  translated text). Chinese lines without spaces are not broken by the toolkit's word wrap (as in the toolkit).
- Measured (Windows, 1024 x 768, tolerance 8; the toolkit run A against the iced run B of the same build):
  campaign editor 1.66% (PASS; Linux report 3.54%), custom campaign 1.82% (PASS; 4.11%), campaign scenario 2.39%
  (5.39%), civ builder 3.51% and civ save 3.42% (unchanged before/after on Windows: their fonts scale to the control,
  so the record changed no size), WON staging host 2.57%, ready 2.85%, joiner 2.61% (were 2.70 / 2.97 / 2.75);
  `gates.sh --iced` tour 8/8 PASS. The iced exercise's run A or B often stops before the in-game milestones on
  Windows (`box iced-select` did not settle, `form 12 lists no iced widget` within the 3 s settle, `timeout waiting
  for the scenario editor`), and scenario intro's run A showed an empty briefing ("Unknown"): those milestones
  could not be compared. The WON gate's new `host-lan-screen` (72%) draws no LAN background in iced (no preload) —
  not a font matter.


#### 5c. The excluded views (`iced6-views`, 2026-12-09)

- **Forced and opened states, the same in both runs.** The fixture's `dialog <form> <kind>` (fixture/force.rs, TEST
  ONLY) shows the game's message box of each kind through gUIManager's own call: `modal-message`,
  `modal-yes-no-cancel`, `modal-password`, `modal-cancel` (over the main menu, closed by their own buttons).
  `random-map-combo-open` opens Map Size (the iced box, else a click on the toolkit's) and closes it. The won
  exercise (`lan_game.py --password-join`) hosts a protected game: `joiner-lan-password` (the lobby's PasswordDialog
  or the iced LAN prompt), `joiner-dialog-error` (a wrong password: the lobby's MessageBox, drawn by the lobby or
  iced WonDialogs), `host-dialog-confirm` (Leave: the dissolve question, answered No).
- **Identity, not "modal == 1".** Each new milestone's row names the view the run shows (`view`), from the toolkit's
  own state (`modal_dialog mode <m>`, `comboopen <i>`, `lobbydialog <kind>`) and, when iced draws, the iced widgets
  that view draws; `iced_compare.EXPECTED_VIEWS` requires the expected view on both runs. The views join
  DISTINCT_MILESTONE_GROUPS.
- **Fixed on the way:** the lobby's message box / status texts reached iced as garbage (a GUIString slot read as its
  data: `push_dialog_rows`); the iced lobby message boxes and the LAN password prompt now stand over the lobby's
  screen in the lobby's own (measured) layout; the iced lobby chose the staging room from the start of a join
  (`lanview::in_staging`).
- **Wired:** the lobby's LAN name and port dialogs (Options -> Add / Change) push LobbyDialogKind::LanName /
  LanPort with their input, so iced WonDialogs stands in for them and its OK submits into the lobby's own input
  (`submit_lan_name` / `submit_lan_port`); milestones `host-dialog-lan-name`, `host-dialog-lan-port`; both prompts
  redrawn in the lobby's measured layout.
- **Found in upstream's d2a70052a:** the fixture ran `pump_begin` on its own thread after each click; while iced
  covers the WON lobby that read the lobby's dialog stack (a UI-thread local) as empty, dropped the covering stack
  and cleared the click (an iced lobby dialog's Cancel never ran). The fixture now leaves the lobby's screens to the
  lobby's own wait filter.
- **Still excluded, not wired into the game:** the iced ConnectWait, LobbyFile and ChooseNetworkAdapter dialogs: the
  lobby runs its own dialogs for them (no lanview dialog kind is pushed, live.rs maps none), so iced never draws them
  in the game. Wiring each needs its kind pushed at the lobby's call and its action carried into the lobby's dialog,
  as for the LAN name and port.
- `tools/iced_view_coverage.py --check` now refuses transient / host-dependent / happy-path / open-item reasons, a
  milestone shared by two views and a stale `iced-views.md`.

### 6. Then: default on, and Phase 3

A screen's switch defaults on only after it passes the gate, its tests, a tour and a macOS menu run. Phase 3 then
moves each screen's state and logic off the hidden toolkit forms into Rust screen models, and deletes `ee_ui`,
`ee_won_gui`, the GUI half of `ee_won_lobby`, the dx7 2D paths, `ttf.rs` and the switches. After that, winit
(MODERNIZATION_PLAN E1/E2).

## Checks before each merge

Both builds (`tools/build_game.py`, normal and `--test-profile`); `tools/rust_build.py gate` with Windows clippy and
rustfmt; the census ratchet against `origin/rust`; `gates.sh` (switches off); **`tools/gates.sh --iced` (required for
every merge touching `iced`, with its result stated in the merge message)**, with every changed PNG looked at; for lobby
work, the LAN gate with the iced switches on.

## Pitfalls met

- Windows Python writes CRLF: write bytes or `newline='\n'`.
- The 3D world was not drawn on `rust` from 59b022549 to b74a06659: any gameplay capture from then is void.
- A rebuild during a compare run mixes builds: copy the exe aside.
- iced_wgpu uploads large images on a worker thread and draws nothing until done: preload backgrounds.
- The toolkit redraws menus only when something changed: ask for a redraw when iced screens open or close.
- An input given while the simulation is halted (`halt`) is a message for the local server's latest communications
  tick ("comm ... last"), which runs on in real time: it executes hundreds of PTs past the halted tick (about 32 PTs
  a second halted). A milestone after an input halts at a fixed tick well past that (fixture_game.py hold_at checks
  it from the telemetry); a halt set just ahead of an input (the first HUD-state milestones) never let it land.
