# iced migration plan

The owner's decisions of 2026-12-07, carrying out `docs/MODERNIZATION_PLAN.md` E3 ("one UI framework: iced") now
that the C++ is gone. Status lines are kept current at the end of this file.

## Why now

- E3 waited for the end of the C++; there is no `.cpp` left in `src/`.
- About a third of the remaining unsafe is in code iced replaces outright (census at origin/rust 7ce616f0d):
  `ee_game/src/screens` (~2,360), `ee_won_gui` (1,146, deleted), `ee_ui` (681, deleted), `ee_won_lobby` (679,
  its GUI half deleted, the logic kept): about 4,900 of 13,864. The 2D surface code in `ee_render/dx7` that only
  the UI uses and the stb glyph rasterizer (`ee_base/src/plat_ui/ttf.rs`) go later.
- **Policy, from now: no unsafe burndown in `ee_ui`, `ee_won_gui`, the GUI half of `ee_won_lobby` or
  `ee_game/src/screens`.** Crash fixes only. Burndown effort goes to `ee_sim`, `ee_render` (3D), `ee_base`,
  `ee_won_net`.

## Decisions

- **SDL3 stays for now** (no winit yet, MODERNIZATION_PLAN E1/E2 come after the old lobby's nested loop is
  gone). iced runs through its integration path: SDL events are converted to `iced_core::Event` by hand, and
  `iced_runtime::UserInterface` is built, updated and drawn by the game, not by `iced_winit`.
- **iced 0.14**, pinned; wgpu moves to the version it uses (27), from the git tag `v24.0.3`. Upgrade iced only
  deliberately, between screen lanes.
- **A per-screen switch**: `config.yaml` `ui_iced:` lists the screens drawn by iced (e.g. `[main_menu]`); the old
  toolkit draws the rest. A screen's old code is deleted in the merge that makes its iced screen the default.
- **Layouts are code, the theme is data** (MODERNIZATION_PLAN E3): textures, 9-slice margins, colours, fonts,
  sounds and the localized strings.
- **Screens change the game only through commands**: an iced screen reads a view or snapshot and sends the same
  events / commands the old screen did (for the menus: `screens::menus::dispatch` over its `MenuHost`). No
  `with_world_mut` from UI code.

## Phase 0: groundwork (done in the first lane, `iced1`)

1. wgpu 24 -> 27 in `ee_render/src/gx` (and naga), alone in its own commit.
2. The integration shell (`ee_ui_iced`, a new crate):
   - an `Overlay` that owns the iced `Engine`/`Renderer`, the screen's state and its `user_interface::Cache`;
   - each frame, after the game's last pass and before `present`, it draws onto the frame's view (GX's overlay hook);
   - events from SDL go to the overlay first; the game only sees the ones iced did not capture.
   - It must work under the `windowed-software` test profile (WARP) too.
3. The SDL -> iced event converter (mouse, buttons, wheel, keys, text input, focus, resize).
4. The test fixture: iced widgets the harness touches get a stable `widget::Id`; the fixture lists them in
   `ui-state.txt` in the old format (kind, id, rect, text) and `test.command` clicks them by id. `fixture_game.py`
   keeps working for screens on either toolkit.
5. The theme: a `theme` record (from data) naming the textures, margins, colours and fonts; a skinned button and
   a skinned panel widget (iced has no built-in 9-slice).

## Phase 1: the main menu (done in `iced1`)

The main menu (form 12) in iced behind `ui_iced: [main_menu]`, sending the menus' event codes to
`menus::dispatch`. Pass: the tour gate (`gates.sh`) with and without the switch.

## Phase 2: the screens, by risk (lanes split by file)

1. Shells: single player, random map setup, load/save, campaign, scenario picker, settings (`shells_*`,
   `campaign_*`, `post_*`, `dialog_*`, `settings_*`). Simple forms.
2. The HUD (`hud_*`, `game_*`, `status_*`, `command_*`, `unit_*`, `portrait_*`, `upgrade_*`, `chat_*`).
   Performance-sensitive: `lazy` / cached views, redraw on change; measure with `EE_GX_STATS` before and after.
   The minimap and portraits come from the renderer as textures or through iced's `shader` widget; the selection
   box, health bars and in-world markers stay in the renderer.
3. The civilization builder (`civ_*`).
4. The LAN lobby only, on `ee_won_lobby`'s logic (rooms, browser, staging, chat). The Internet screens wait for
   the modernized protocol. `ee_won_gui` and the WON `.cfg` GUI language go when it lands.
5. The scenario editor (85 files): last; its tree, property-grid and list widgets are written once.

Each lane deletes the old screens it replaces, and their goldens, in the same merge, and says which goldens went
(MODERNIZATION_PLAN rule 1).

## Phase 3: deletion

`ee_ui`, `ee_won_gui`, the GUI half of `ee_won_lobby`, the UI-only 2D paths of `ee_render/dx7`,
`plat_ui/ttf.rs` and the per-screen switch. Then E1/E2 (winit, the loop) as a short follow-up.

## Gates per merge

Unchanged: both builds (0/0), the Rust gate with Windows clippy, the census, `gates.sh`. Add
`posix_game.py --exercise menu` on the Mac once phase 1 is in (iced brings new platform code). The full check
runs only at main merges.

## Risks

- iced breaks its API every release before 1.0: pin, upgrade between lanes.
- The look: the skinned UI needs custom widgets; build them in phase 0, not per screen.
- The HUD's frame time.
- IME and text input (chat, editor names): check on all three platforms in phase 1, not at the end.
- CJK: the ko, zh-CN and zh-TW translations need a fallback font in the theme.

## Status

- 2026-12-07: plan accepted (SDL3 kept, per-screen switch). Lane `iced1`: phase 0 and the main menu.
- 2026-12-07, `iced1` done (the scaffolding and the main menu):
  - wgpu 27.0.1 in GX (`53bcf4bab`).
  - GX's overlay hook: `Gx::draw_overlay` / `gx::ffi::draw_overlay` hand the back buffer of the frame being built
    (the last present's source) to a closure, after GX's own work is submitted. The game calls it from
    `rts::graphics::render` after `frame_done` and before the software pointer, so the pointer stays on top
    and the fixture's `frame.bmp` captures show the iced screen.
  - `crates/ee_iced`: `Overlay` (one screen's runtime: the iced renderer on GX's device, the widget cache, queued
    events, the probe), `events` (platform mouse events), `skin` (`Rgba` cuts and tiles, `ButtonSkin`, the
    three-slice `SkinnedButton`), `probe` (what the fixture lists).
  - `crates/ee_game/src/iced_ui`: the active form, the UI thread / graphics thread split (`Mailbox`; the
    renderer is not `Send`, so the screen lives in a graphics-thread `thread_local`), the main menu
    (`main_menu.rs`).
  - `ee_ui::iced_forms`: the forms the toolkit stops drawing (it keeps them: open events, controls).
  - The switch: `config.yaml` `ui_iced: { main_menu: true }` (`mIcedMainMenu`; off by default for now). The
    config store has no lists, so it is one flag per screen.
  - The fixture: `ui-state.txt` lists `iced <n> <key> <x> <y> <w> <h>`; `iclick <form> <n>` clicks widget `n`
    (verdict `iced-clicked`). `fixture_game.py`'s tour uses it for the main menu when the menu lists iced
    widgets, else the toolkit's `click`.
  - Unit tests at the three levels (see "Testing"): 13 in `ee_iced`, 10 for the main menu.
  - Found on the way: GX timed its GPU waits on the game's clock, which the harness's time factor speeds up (at
    32 x the 10 s were 0.3 s): the null 3D device's frame read-backs timed out, now and then on wgpu 24 and in
    every run on wgpu 27. GX waits on real time now.
  - Checked: both builds 0/0, the Rust gate, the census ratchet, `gates.sh` (switch off), the tour with `--config
    ui_iced.main_menu=true` (both menu clicks through iced, RESULT PASS tour; the capture matches the toolkit's
    menu).

## Testing: everything is unit tested

The owner's rule (2026-12-07): every iced screen and every shared widget ships with unit tests, in the same merge.
A screen without them does not merge, and its switch does not default on. The levels:

1. **Logic** (plain `#[test]`, no GPU): the screen's `update` for every message (what it returns, what state it
   changes), `Texts::read` over a fake host (the strings and ids it asks for), layout helpers (the rectangles a
   1024 x 768 design gives at other sizes), and everything in `ee_iced` that is not drawing (`Rgba` cuts and
   tiles, event conversion, the probe).
2. **Interaction** (`iced_test::Simulator`, headless, on iced's CPU renderer `iced_tiny_skia`: no device, so
   these never skip; widgets and screens are generic over the renderer, `ee_iced::UiRenderer`, the game drawing
   with `iced_wgpu`'s): the screen's `view` with synthetic assets (solid-colour skins; the retail
   textures are not in git); for every widget: find it (by its label text or probe key), click / type / hover,
   assert the messages, and that the probe lists it with its key in the form's control order. Every button's
   screen event is checked against the toolkit form's (`screens::*::event_for_control`).
3. **Pixels** (`Simulator::snapshot(..).matches_hash(..)` on the CPU renderer, synthetic assets; the goldens are
   `<crate>/snapshots/<name>-tiny-skia.sha256`, written by the first run): one golden per screen state worth
   seeing (plain, hovered, pressed, each tab). A changed picture fails; re-baseline deliberately (delete the
   file, run, look at the picture: `matches_image` to a scratch path writes it, then say why in the commit).
4. **In the game**: the playbook's side-by-side compare and the gates (not unit tests, but required as well).

Widgets in `ee_iced` (the skinned button, and every widget after it) are tested at levels 1 to 3 on their own,
outside any screen. The tests run in `tools/rust_build.py gate`. Worked examples: `ee_iced/src/skin_tests.rs`
(the button: clicks, presses ending elsewhere, hover, the probe, three snapshots) and
`ee_game/src/iced_ui/main_menu_tests.rs` (logic, texts over the menus' recording host `screens::menus::fake::Rec`,
layout, every button's click to the toolkit form's event, the help line, the fixture's listing, two snapshots).

## Playbook: moving one screen

Per screen (one lane, one branch, one merge). The worked example is the main menu: `iced_ui/main_menu.rs`.
Unit tests (the section above) are part of step 3, not a later step.

1. **Survey the toolkit form.** Its rows: `data/db/dbuiforms.csv` (size, background), `dbuicontrols.csv` (each
   control: type, rect as fractions of the form, `mStringTableBegin` text, `mStringTableID` help, font, colours,
   textures and their rects, sounds), `dbuiback.csv` (background tiles), `dbuicontrolevents.csv` (which screen
   event a control fires: `screens::*::event_for_control`). Note the form's open/close events and what its
   `dispatch` does: that logic stays and the iced screen calls it.
2. **Capture the baseline.** A toolkit run of an exercise that reaches the form (`fixture_game.py --exercise
   tour`, or one that walks to it), keeping its evidence folder (`build/fixture_game/<time>`). Add a milestone
   on the form if the exercise has none (`milestone(g, results, '<name>', FORM)` in `fixture_game.py`), and for
   each state worth comparing (a tab, an open combo, a hover).
3. **Build the screen.** The switch (`ui_iced:` flag row + the form id in `iced_ui/mod.rs`), `Texts::read` (UI
   thread), `Assets::load` (graphics thread), `view(size)` at 1024 x 768 scaled to the menu size, messages that
   are the form's own screen events. Probe keys on every widget the harness touches, listed in the toolkit
   form's control order so control indices carry over.
4. **Drive it.** In the harness, the form's clicks go through a helper like `menu_trigger` (`iclick` when the form
   lists iced widgets, `click` otherwise), so the same exercise passes with the switch off and on.
5. **Compare side by side.** `python -I tools/iced_compare.py --switch ui_iced.<screen> --data <tree>` runs the
   exercise both ways (or `--a DIR --b DIR` on two runs you have) and writes, per milestone, `<name>.png`
   (toolkit | iced | difference) and `report.md` (differing pixels, their box). Look at every image of the
   screens you moved:
   - the other menu milestones must stay at 0.00% (the switch touched nothing else); gameplay milestones always
     differ (the game moves) and say nothing;
   - on the moved screen, the difference should be text rendering (iced's shaping versus the toolkit's raster),
     edges a pixel off, and deliberate changes (hover help, focus); layout shifts, missing controls, wrong
     textures or colours are bugs;
   - attach the report's table and the moved screens' PNGs to the merge's notes.
6. **Gates.** The screen's unit tests at all three levels, both builds, the Rust gate, the census ratchet, `gates.sh` (switch off), the exercise with the
   switch on (`--config ui_iced.<screen>=true`). On the Mac: `posix_game.py --exercise menu` with the switch.
7. **Flip and delete** (a later merge, when the screen is at parity): default the flag on, delete what only drew
   the toolkit form, and say which goldens moved.

## Status (2026-12-08, Phase 2 Review complete)

- **All 29 screens** are implemented in `crates/ee_game/src/iced_ui/` behind per-screen `ui_iced.*` switches in
  `config.yaml` (all off by default until promoted in Phase 3).
- **Scaffolding complete:** keyboard, text input, IME composition, clipboard, button click sound, focus rings,
  4x textures (`downsample_2x` for MIP drops), serif + CJK fallback fonts, multi-layer screen stack (HUD under
  dialogs, pass-through world clicks on HUD/editor), and `SkinnedPanel` exact unrounded edge/corner scaling.
- **Module structure:** `crates/ee_game/src/iced_ui/mod.rs` restructured from 4,346 lines to ~820 lines by
  splitting the runtime (`runtime.rs`), thread mailbox (`mailbox.rs`), unit tests (`mod_tests.rs`), and per-domain
  live toolkit adapters (`bridge/{mod,menus,hud,editor,setup,dialogs}.rs`).
- **Unit-test matrix (28/28 screen test modules):** every screen module has Level 1–3 tests including toolkit
  event-factory / dispatch checks (`event_for_control` / `control_event_for` / `is_*_event` / action dispatch),
  headless `iced_test::Simulator` interaction, `800×600` AND `1920×1080` layout bounds tests, and `iced_tiny_skia`
  pixel goldens.
- **Owner decisions recorded:**
  - WON/LAN lobby layouts live in pure Rust (`iced_ui/won/layout.rs`) rather than parsing legacy `.cfg` files at
    runtime.
  - The wide-window scenario editor keeps its right-anchored minimap; parity gating runs deterministically at
    `1024×768` (4:3).
- **Latest single-commit Linux `tools/gates.sh --iced` results at `f8023036d`** (`--all-switches --tolerance 8 --max-diff 2.0 --size 1024x768`, built-in fonts only, universal state + hollow-milestone content checks, 0 state/size/missing/content mismatches; `docs/progress/iced-reports/` awaits replacement from a single-commit **Windows** `tools/gates.sh --iced` run):
  - `tour` — **1/8 PASS** on Linux (`gameplay` 0.64%; **8/8 PASS** on Windows at `874672d80`).
  - `iced` — **15/34 PASS** on Linux (`editor-triggers-tab` 0.53%, `hud` 0.65%, `editor` 0.90%, `editor-map-tab` 0.91%, `save-game` 0.96%, `hud-selected` 1.14%, `scenario-picker` 1.17%, `load-game` 1.18%, `editor-triggers-areas` 1.27%, `editor-players-tab` 1.41%, `editor-terrain-tab` 1.53%, `game-tools` 1.59%, `editor-triggers-effects` 1.69%, `splash` 1.71%, `chat-input` 1.75%; **26/34 PASS** on Windows at `874672d80`).
  - `won` — **6/9 PASS** (`host-lan-screen` 1.15%, `joiner-lan-screen` 1.15%, `joiner-lan-list` 1.29%, `host-lobby-open` 1.75%, `joiner-lobby-open` 1.75%, `host-create-dialog` 1.88%; remaining 3 staging milestones `0.21%–0.42%` non-text).
- See [iced-followup.md](iced-followup.md) for the full Phase 2 Review breakdown and Phase 3 hand-off.

## Status (2026-12-10, Phase 3 started)

- The entry check passed on rust b5111357e (iced-followup.md 5h). Lane `p3a`: every `ui_iced.*` switch defaults
  on (the off path kept for `iced_compare.py`'s run A); the Phase 3 census, the screen-model pattern, the
  frozen-reference parity gate and the lane plan are in [iced-phase3-plan.md](iced-phase3-plan.md).

## Status (2026-12-12, toolkit removed)

The game uses model-backed iced screens throughout. The per-screen switches,
`ee_ui`, `ee_won_gui` and the lobby's legacy GUI are gone. The
[Phase 3 log](iced-phase3-plan.md#post-deletion-checkpoint-and-e1-handoff)
records the remaining visual differences on Linux. Window ownership has
moved to winit. The game still builds and draws iced's user interface on
its own wgpu device. See the [E1 and E2 implementation](winit-loop-audit.md#desktop-implementation).
