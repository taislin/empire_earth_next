# iced Phase 3: census and lane plan

Phase 3 of [iced-migration-plan.md](iced-migration-plan.md) ("deletion"), started 2026-12-10 by lane `p3a` after the
entry check passed on rust b5111357e ([iced-followup.md](iced-followup.md) 5h: the full `iced_compare --text-mask` on
iced, tour and won; every screen over 2% was text-only, with matching style and non-text under 0.6%).

Phase 3 has three parts:
1. **iced is the only UI.** Every `ui_iced.*` switch is on by default. This is done in `p3a`: see "Part 1".
2. **Screen models.** Each screen's state and logic moves off the hidden toolkit form into a Rust screen model.
   The toolkit form (or WON window) is then no longer created.
3. **Deletion.** `ee_ui`, `ee_won_gui`, the GUI half of `ee_won_lobby`, the UI-only 2D paths of `ee_render/dx7`
   and the per-screen switches go. `plat_ui/ttf.rs` stays; see "Owner decisions".

winit (MODERNIZATION_PLAN E1/E2) comes after part 3.

The owner's rules all hold, and every lane copies them into its brief:
- Near-exact parity in art, layout and function. "A different design" is a failure, and the gate is never
  loosened.
- Text needs only matching style.
- Fixtures may force state if A and B do the same.
- Layouts are Rust constants, never read from the WON `.cfg` files.
- Every screen and widget ships logic, Simulator and snapshot tests in the same merge.
- Test drivers die with their class, and a golden moves into Rust first.
- No addresses as handles, no new global mutable state, no `repr(C)`, no new unsafe, no census laundering.

## Part 1: the switches default on (`p3a`)

- `crates/ee_game/src/app/settings.rs`: all 30 `mIced*` fields default to `true`. There are 30 switches for 29
  screens, because `load_save` and `scenario_picker` are both the file picker. The settings test
  (`app/settings_tests.rs`) pins the written `true`s.
- The off path still works. `ui_iced.<screen>=false` draws the toolkit's form again. Only `iced_compare.py`'s run A
  needs it, and it pins every switch explicitly (`run(..)` writes `=true` / `=false` for each switch it is given).
  A `--switch` subset compare now has the other screens iced in both runs, which is still equal on both sides.
- The harness reads the defaults:
  - `fixture_game.iced_switches(a)` is every switch (`ICED_SWITCHES`) less those the run pins off. Its `--config`
    pins are applied in order, so the last pin wins.
  - `lan_game.py`'s `iced_on` / `pause_iced_on` / `dialogs_iced_on` / `staging_iced_on` go through it.
  - So `gates.sh` (tour, ai-game, LAN game) runs the iced screens.
- Documented in README.md ("UI"), `tools/harness/README.md` and the field's doc comment.
- **Old config files.** The game writes every row back, so a `config.yaml` written by an older build keeps
  `ui_iced: ... false`, and that player still sees the toolkit. The harness is unaffected because it writes a fresh
  `config.yaml` per run. README tells players to delete the block. The switches go in part 3, and the stale values
  go with them. Whether to force a one-time migration is in "Owner decisions".

## The census (rust b5111357e)

### How an iced screen works today

The iced screens are skins over live, hidden toolkit forms:

- **The forms exist from startup.** `ee_ui/src/lle_form.rs:102 create_forms` builds every `dbuiforms` row.
  - Navigation is the toolkit manager's form stack: `screens/toolkit.rs:591` push / pop, and
    `ui_objects_ffi.rs:354/358` SWITCH / OPEN_FORM.
  - Open and close events come from `dbuiformevents.csv` (`factories.rs:128`).
  - Each form row names its music (`formobj.rs:2030`).
- **The toolkit stops drawing them.** `ee_ui::iced_forms` is a global set of form ids, read only by
  `formobj.rs:765 draw_polygons` and `:818 draw_text`. iced fills it each pass (`iced_ui/mod.rs:509-521` via
  `iced_drawn_forms`, mapping each `ScreenId::toolkit_form`).
  - Everything else of the form still runs: open/close events, controls, hotkeys and music.
- **Which screen is showing** comes from walking the manager's visible forms: `iced_ui/mod.rs:601 iced_stack`,
  `screen_for`, `split_stack`.
  - The WON lobby is the exception. `won::lobby_screens()` returns its screens without any toolkit form, and
    WonDialogs and WonStaging have `toolkit_form() == None`. This is the precedent for formless screens.
- **Reads:**
  - `bridge/menus.rs:27 read_opened` once when a screen opens.
  - `bridge/menus.rs:135 poll_screen` every pump, for the screens that change while open.
  - Both go through a `screens::menus_ffi::Form(form, ..)` host. Its `op` / `get` / `put` reach the controls
    through `ui_objects_ffi`, `toolkit::op`, `game_view`, `game_calls` and `texts_calls`.
- **Writes:**
  - A screen's `update` returns `ScreenAction`s (`iced_ui/mailbox.rs:124`).
  - `bridge/mod.rs:23 dispatch_actions` runs them under the UI lock through `bridge/dialogs.rs:24 run_action(form,
    action)`. Every executor takes the live form pointer.
  - Lobby actions run outside the lock (`bridge/mod.rs:57-62`), because they may enter the lobby's modal loops.
- **The fixture:**
  - `ui-state.txt`'s `form` / `stack` / `control` / `combo` / `list` / `check` lines, and the `click` / `select` /
    `check` / `lselect` / `editnum` / `clickevent` / `screenevent` commands, act on toolkit controls
    (`fixture/poll.rs:263-340`, `test_fixture.rs`).
  - `iclick`, `itype`, the `iced` lines, the splash / chat-input / modal lines and the telemetry are already
    toolkit-free.

The executors fall into two kinds. Where the logic stays, the action is an event code handed to the screen's
dispatcher:
- `Event`: `menus::dispatch`;
- `SaveLoadEvent`, `PauseMenuEvent`, `ChatEvent`, `PostGameEvent`, `ScenarioIntroEvent`, `Settings(Event)`;
- the lobby logic calls.

Where **the state lives in the toolkit**, the action pokes a control's value, and the screen's logic later reads it
back from the control:
- `SetEditText`;
- `Settings::{SetCheckbox, CheckRadio, SetRange, ComboSelect}`;
- `LobbyCombo`, `LobbyCheckbox`, `ListSelect`, `TriggerFormControl`, `SelectCiv` (`ChangeSelectionIndex`),
  `SelectRecipient`;
- the modal dialog's `button_virtual_up`;
- the HUD's synthesized mouse slots;
- the editor's `list_call` / `RadioCheck` / `button_virtual_up`;
- the WON dialogs' `set_dialog_input` and `EndDialog`.

Part 2 is about this second kind.

### Per screen: front end and in game

| screen (form) | logic (`screens/`) | iced reads from the toolkit | state in the toolkit | size |
|---|---|---|---|---|
| main_menu (12) | `menus.rs` dispatch; open event `:330` (labels, Ctrl+D hotkeys, delete editor / WON); pushed by `gamecpp/entry.rs:414` | strings only | none (the open event's side effects) | S |
| single_player (6) | `menus.rs` SP_* | strings, player name (game) | the player name edit box (8): `save_player_name` and `random_map` read it back | S |
| game_tools (9) | `menus.rs` EDITORS_* `:355-368` | strings only (`read_opened`) | none; no form event | **S, the smallest** |
| campaign (8) | `menus.rs` PC_* (`PC_OPEN` fills `MENUS`) | strings, `campaign_info` (game) | `MENUS` is filled by the toolkit's open event | S-M |
| custom_campaign (34) | `custom_campaign.rs` | list 2 count / data / selection | the campaign list | S-M |
| campaign_scenario (33) | `scenario_screens.rs` CS_* | list 2, difficulty combo 6, backdrop from the form's background object (`bridge/menus.rs:365`) | list, combo, backdrop | M |
| scenario_intro (19) | `scenario_screens.rs` SI_* | intro manager (game), backdrop (toolkit) | backdrop; page | M |
| civ_choice (35) | `civ_choice.rs` | lists 3 and 4, label 5, visibility (`bridge/setup.rs:197-248`) | the civ list box | M |
| file_picker (13, 4, 20) | `save_load.rs` (`fill` `:204` fills the list) | file list count / data / selection | the file list and selection | M, with save_game |
| save_game (3) | `save_load.rs` SL_* | name edit, file list | name edit, list | M, with file_picker |
| splash (23) | `splash.rs` (`SS_OPEN`) | labels 0-3, name labels, status bars from 20 (`bridge/menus.rs:313-359`) | labels and bars written by the load progress | S-M |
| modal_dialog (`u32::MAX-1`) | `dialog.rs`, `shells_dialog`, `ui_make.rs`; callbacks from every `Display*` caller | label 0, buttons 1-3, edit 4 (`bridge/dialogs.rs:221-305`) | edit text; the button press fires the callback | M (wide fan-in) |
| settings (5) | `settings_form.rs` (1,051 lines), `settings_form_ffi` | some 30 controls (radios, checks, ranges, combos; `settings.rs:374`) | every option until Apply | L |
| random_map (26) | `lobby_form.rs` (2,003 lines) | lobby options and players (game state, under the lobby lock) | combo and check values the handlers read back | L |
| civ_builder (7, 15, 16, 17) | `civ_whole.rs` (1,209), `civ_list.rs`, `civ_builder*.rs` | CBW ops: labels, edits, upgrade lists, files 420/425, scroll offsets | upgrade list box, file lists, edits, scroll | L |
| pause_menu (28) | `main_game_options.rs` (open event toggles controls, hotkeys) | strings, game calls | none; `save_load` checks `OP_CURRENT_FORM_IS 28` and SWAP_FORM | S-M |
| chat_log (29) | `chat.rs` CL, `chat_log.rs` (a Rust record) | game state only | none | S |
| chat_input (18) | `chat.rs` CH_* | edit 1, radios 2-5 | text and recipient | S-M |
| diplomacy (27) | `diplomacy.rs` | player records (game); checks, labels 14-18, tribute buttons | **pending tributes are kept in the tribute buttons' texts** | M |
| post_game (25) | `post_game.rs` (1,024), `post_game_calls`, `_ffi` | history and records (game); series and points from the toolkit graph objects (`toolkit.rs:521`) | the graphs | L |
| hud (11) | `main_game*.rs`, `hud*.rs`, `uit_direct`, `status_button`, `status_box_calls`, `shells_icon_bar`, `mm_direct`, `main_form_fields`, `hot_keys` | `bridge/hud.rs:15-247 LiveHudHost`: labels, visibility, rects, pressed, bars, icons, queues, help, covering rects, minimap; side channels pushed by toolkit draw code (`status_box_calls.rs:56-205`, `shells_icon_bar.rs:58`) | all HUD views; clicks are synthesized mouse slots on controls | XL |

### Per screen: editors and the lobby

| screen | shadows | reads | state in the GUI | size |
|---|---|---|---|---|
| scenario_editor | the editor form (`u32::MAX`, `ui_make.rs:1513`); `editor_form.rs` (63 atomic slots, `EDITOR_TABS`) | `bridge/editor.rs:195` over `LiveScenarioEditorHost`: generic label / list / check / visible / slider readers; terrain lists; the minimap via `LiveHudHost` | brush, map, terrain, elevation, unit and player controls; tabs switched by toolkit button checks | L |
| editor_subscreens | same form, Players / Instructions tabs | `bridge/editor.rs:328`; diplomacy and colour controls (`uit_direct`) | player rows, diplomacy matrix, instruction texts, map-creation fields | L |
| editor_triggers | same form, Triggers tab | `bridge/editor.rs:455-569 read_detail_controls`: hard-coded control id ranges, **their rects too** (the layout comes from the toolkit) | every condition / effect / trigger / object field; the trigger tree | L (largest) |
| campaign_editor (24) | `campaign_editor.rs` ("keeps no state of its own"), `campaign_model.rs` | `bridge/setup.rs:251-319`: edits, lists, combos | field texts, lists and selections | M (**model-backed**, p3-5d) |
| lan_lobby | the WON LanScreen (RootScreen tabs) and staging; "form 30" is only iced's id | `won/lan.rs` over `lanview`: mostly logic objects; the tab (`rootscreen::cur_tab_id`) and the help browser (`browserobj`) are GUI | the tab, the help page, the options checkbox mirror | M |
| campaign_editor (24) | `campaign_editor.rs` ("keeps no state of its own"), `campaign_model.rs` | `bridge/setup.rs:251-319`: edits, lists, combos | field texts, lists and selections | M |
| lan_lobby | the WON LanScreen (RootScreen tabs) and staging; "form 30" is only iced's id | `won/lan.rs` over `lanview`: logic objects and models (p3-6i: the tab is `rootscreen::TabModel`, the help page GameBrowserCtrl's `BrowserPage`, the options the preferences) | none (p3-6i); the GUI controls only mirror the models | M |
| won_internet | LoginScreen, CreateAccount, InternetScreen | `won/live.rs:111-209`: the current screen from `LobbyContainer` / `compmem::is_visible`; motd, news, rooms, games and chat are **not wired** (empty) | login fields, page, lists, chat; Login / CreateAccount / JoinRoom / ... are no-ops (`live.rs:314-326`) | L; needs the WON servers |
| won_dialogs | GUI modal dialogs (`dlglogic` RunDialog, `lobbyops`, `logicshell`, `lobbydlg`, `hostops`) | `lanview::active_dialog()` (a Rust stack) and rows from the live dialog objects | inputs (`set_dialog_input`), selections, `EndDialog`: **every caller blocks in a nested WM loop** | L (the linchpin) |
| won_staging | GameStagingCtrl | `won/staging.rs`: logic (eegame, modelobj, stagingobj); the bottom tab is GameStagingCtrl's model (p3-6i) | none (p3-6i): the game type is given to `game_type_chosen`, the combo box mirrors it | M |

**The lobby's nested loop.**
- `won_glue.rs:1164` (`Op::LobbyRun`) calls `lobbyrun::game_run`. That runs `wmobj::message_loop` (`wmobj.rs:921`)
  until the lobby closes, and modal dialogs nest more loops (`wmobj DoDialog`, `dlglogic RunDialog`).
- iced runs inside these loops through a wait filter (`won/live.rs:29 install_lobby_filter`,
  `ModalPumpState`).
- Removing `ee_won_gui` therefore needs a **lobby driver**: the lobby logic ticked from the game's own pump, and
  dialogs turned into requests with continuations instead of blocking calls.

**Production code that the census calls "TEST ONLY".** The editor bridge calls `crate::sim_driver::sed_host::{slot,
shell_op, trigger_tab, trigger_sub, ee_screens_sets_control, ee_screens_sear_state}`, whose module doc says "TEST
ONLY". This is the editor model's de facto API today, and the editor lane gives it a production home.

### The crates slated for deletion: uses outside the UI

**`ee_ui`** (52,259 lines, 859 "unsafe", 57 goldens, 268 tests) is a dependency of `ee_game` only. No other crate
calls it. Inside `ee_game` (`ee_ui::` lines: screens 626, gamecpp 92, test_fixture 75, iced_ui 72, sim_driver 34,
won_front 16, fixture 12, lib 8, won_glue 6, rts 5), non-UI code uses it for:
- **The frame:**
  - The manager's `LockForCopy` / `RedrawAll`: `gamecpp/graphics.rs:90-202`, `persist_save.rs:492`,
    `render_object.rs:538`, `rts/graphics.rs:279`, `sim_driver/sim_ops.rs:406`, `fixture/comms.rs:95`.
  - The world view is drawn through the UI: `gamecpp/ro_views.rs:62-134 EEROUserInterface` calls `CopyData` and
    `DrawPolygons` on the game-view and minimap controls.
  - `render_object.rs:1463-1515` reads the SelectUnits control (28).
- **Game flow:**
  - Form push, swap and open: `entry.rs:206/416-445`, `msg_direct.rs:67/101`, `server_direct.rs:318-339`,
    `game_actions_cpp_host.rs:609-1048` (some 20 calls), `campaign_host.rs:293`, `won_glue.rs:1115-1490`,
    `won_front.rs`.
  - `editor_actions_host.rs:92-596` reads the editor's combo, edit and radio controls: editor logic that reads its
    state from controls.
- **Hotkeys:** `db_media.rs:1052` (`hotkeyobj` count / at) and `player_hosts.rs:384-403` (form hotkeys).
- **Mouse:** left-handed mode (`startup.rs:1517`).
- **Fonts and colours:** `ee_ui_font_table_host`, `FindOrCreateFont`, `ee_ui_set_border_colors`
  (`app_direct_ops.rs`, `won_front.rs`).
- **Registration:** `lib.rs:339-357` (list, bg, form, control, slot and event kinds), `sim_calls.rs:12`.
- **Pure helpers iced uses:** `wrap::split_lines`, `font::closest_size`, `label_fit::*`,
  `list::SCROLL_BAR_WIDTH`, `graph::draw_grid*`, `draw::TEXT_LABEL_MARGIN`, `layout::Layout`,
  `manager::wheel_scroll_amount`, `ids::UIDbControlType`. These move to `ee_iced` or `iced_ui` with their goldens
  (`golden_font`, `golden_label_fit`, the wrap goldens).
- **Test drivers:** `sim_driver/sed_host.rs:565-959`, `sed_digest.rs`, `fixture/compound.rs`, `test_fixture.rs`.

**`ee_won_gui`** (84,574 lines, 1,372 "unsafe", 42 goldens, 398 tests) is a dependency of `ee_won_lobby` and
`ee_game` only. `iced_ui` makes one real call, `gamewin::modal_open` (`won/live.rs:35`). The rest is `won_glue.rs`
(window, WM, graphics registration) and `test_fixture.rs:11-24`. Pieces the lobby **logic** needs, which must move
down (into `ee_won_net` or a small `won_core`) before the crate can go:
- `handles` (`StateCell` / `SyncCell`), used by routelogic, logics, lanobj, netctl, eegame, modelobj;
- `guistring` / `guistrobj` (the lobby's UTF-16 strings);
- `compobj` / `compmem` event and listener plumbing and `is_game`;
- `soundobj` (`eesound`, `persistobj`);
- `localize`;
- `records::EE_WON_COMBO_PARTS_AT` (`won_glue.rs:303`).

`imgdec` only wraps `ee_base::jpeg` / png. Its `golden_jpeg.txt` moves to `ee_base`.

**`ee_won_lobby`** (69,259 lines, 788 "unsafe", 26 goldens, 309 tests). The modules fall into three groups.
- **Logic to keep:**
  - lan, lanlogic, lanobj, lanown;
  - stagingobj, staging, flow;
  - routelogic, routing, logics;
  - the host tables (dlgsplit, logicsplit, lobbyhost, netops, netlogicops, netdisp, eesplit, evmap, lobbyevt);
  - model, modelobj, modelbuf, lobbymap;
  - persist, persistobj, prefsobj;
  - chatobj, eegame, eegamefn, eexfer, statusstr;
  - lobbyconf, lobbyids, records, dirread, dialogs, lobbystrings, lobbyprv, logicmgr;
  - wonnet, which the game calls from `gamecpp` / `server` / `window_pump` / `world`.
  - The goldens to keep, moving with their code: routelogic, routeconn, routerec, logics, lanobj, modelobj,
    netctl, srvlist, stagingobj, eegame, eeglue, eexfer, dlglogic, chat.
- **The GUI half:**
  - widgets, lobbycfgrd, lobbyalloc, lobbyctl;
  - chatctl, chatlink, netctl, srvlistctl, rows;
  - lobbydlg, lobbypopup, eecolor, imgtext, scrolltext;
  - rootscreen, lobbyscreens, errscreen, ctlgame, lobbytext, hostops, eewindow, eesound;
  - wonfront, which is the EE1 Sierra `ee_ui` forms 30/31/32/36, unused by iced.
- **Mixed, to split:**
  - lanview, the iced lobby's facade (tab, help browser, staging tab, `end_dialog`, `set_dialog_input`, the
    dialog row readers);
  - gameprv, logicshell, dlglogic, gamelogic, eeglue / gluesplit, lobbyops;
  - resource / eeresource, lobbyrun (run state plus the WM loop);
  - persistobj (sound muting);
  - lanobj / stagingobj, whose shells hold dialog pointers.
- The import line is not the cut. Logic files import `ee_won_gui` for the primitives above.

**`ee_render/dx7` 2D.**
- UI-only: `draw2d.rs` text and rhombus layout, `ee_dx7r_draw_rhombus`, `list2d`'s toolkit commands,
  `digest2d.rs` (test), `ee_ui/draw2d.rs`, and `golden_draw.txt`.
- Not UI-only: `scrobj` / `surfobj` / `rastobj` (display modes, capture, surfaces, scene), the minimap's surface
  (`gamecpp/minimap.rs:30`), and `dx7::filter` / `FormatOps`, which feed the wgpu textures.
- Unclear, for the deletion lane to settle: `gfxops_direct.rs:122` draw_lines (selection and debug lines?) and
  `rast.rs:162`'s bitmap.

**`ee_base/src/plat_ui/ttf.rs` is not UI-only.**
- It is PlatFont's rasterizer. That serves the in-game world text (`ee_render/renderer/world2d_pass.rs`), `ge`
  fonts, the iced built-in faces (`ee_iced/src/lib.rs:304`), and iced's toolkit-exact glyph metrics
  (`iced_ui/toolkit_text.rs`, `theme.rs`), which give the text its matching style.
- It cannot go with the toolkit. See "Owner decisions".

**`crates/ee_game/src/screens`** (151,024 lines, about 330 files, 2,205 "unsafe", 884 tests). It has three parts.
- **Toolkit glue** dies with `ee_ui`:
  - ui15a_direct, ui_make, editor_sefmx_direct, scr_direct, tk_direct, editor_more_direct, list_kinds, ctl_slots;
  - editor_setlb_direct, editor_shells, editor_direct, toolkit, editor_hosts, editor_tabsx;
  - shells_ffi, shells_dialog, ui_direct, hud_views, hud_ctl_ffi, hud_draw, input_direct;
  - uit_sound, uit_dialog, uit_lobby, game_view_ffi, ui_game_ffi;
  - probably the toolkit HUD layout modules: command_panel, icon_bar, portrait, mini_map, frame, panel_groups,
    status_bar_calls, backgrounds_calls, lobby*, chat_line, ui_manager_calls, shells_icon_bar.
- **Logic kept**, called by iced or by non-UI code:
  - menus / menus_ffi (99 iced refs), save_load, settings_form, settings, lobby_form, post_game, civ_whole, chat;
  - scenario_screens, campaign_editor, custom_campaign, main_game_options, editor_form, scenario_editor, diplomacy;
  - civ_*, main_game, status_button, hud_direct;
  - area_effect_*, game_cpp, game_actions, obj_direct, ui_objects, main_form_fields, fs_direct, dialog;
  - the in-game input: mouse_modes, camera, select_units, hot_keys, cursor, ui_thread.
- **Mixed:** obj_direct, civ_direct(2), hud_direct, hud_ctl, editor_terrain, editor_events, editor_form_ffi,
  game_actions_ffi, uit_direct, status_button, mini_map_calls, cpp_events, main_form.
- The screens goldens pin the logic (menus, save_load, settings, post_game, lobby, hot_keys, mouse_modes, camera,
  names, scenario, game_actions, game_view). They stay with it. The toolkit-only ones (ui_manager, ui_members,
  buttons, box, panel, icon_bar, portrait, frame, hud_ctl, status_box) go with their classes.
  - Unclear: `golden_ui_thread` and `golden_hud`, which may pin input logic still needed. The HUD lane decides.

## The pattern: a screen model (the pilot is `game_tools`)

A screen leaves its toolkit form in four steps. Every lane copies them.

1. **The model.** The screen's state lives in a Rust struct in `iced_ui/<screen>.rs` (or `iced_ui/model/` for
   state shared by two screens, such as save_load's file list).
   - It holds what the toolkit's controls held: edit texts, selections, list contents, page, checks.
   - It is filled by the screen's open logic, which moves from the form's open event into a plain function over
     the screen's host, and is updated by `update`.
   - It is owned by the UI thread's screen state, not by a global. Like the mailbox's screens today, it is reached
     only through the runtime.
2. **The logic reads the model, not controls.** Each `screens::*` handler that reads a control back gets the
   value from its host. The host is a trait the screen already has (`MenuHost`, `SettingsHost`, the save_load
   host, ...), with `edit_text`, `list_selected` and so on. Its iced implementation answers from the model, and the
   toolkit's `Form(..)` implementation keeps answering from the control while the off path exists.
   - The handlers' goldens stay unchanged: they pin the decisions, not where the values came from.
   - A `ScreenAction` that poked a control (`SetEditText`, `ListSelect`, ...) becomes a model update plus the same
     event.
3. **Navigation without the form.** The screen is a `ScreenId` on a Rust **screen stack** (`iced_ui::nav`, part of
   the foundation lane below). `push` / `pop` / `swap` / `open` of the form id go to it when the screen is
   model-backed.
   - `iced_stack()` merges this stack with the toolkit's, as `won::lobby_screens()` does already.
   - The screen keeps its form id as its fixture identity: the `form <id>` line, `iclick <id> <n>`. The harness
     needs no change.
   - The music, hotkeys and Escape handling that the form's row and open event gave move into the screen's
     `on_open` / `on_close`.
4. **The form is no longer created**: `create_forms` skips the model-backed forms.
   - Before the parity references are frozen (Gate, below), the off path keeps the form, and run A compares.
   - After the freeze, the merge that moves the screen deletes its off path and its toolkit code. Its goldens move
     into the model's tests first.

The tests:
- the model's logic (`update` per message, open fills it, every handler's read);
- the Simulator (every widget, the probe in form-control order);
- the snapshot goldens, unchanged: the view does not change, so a changed golden is a bug;
- the fixture exercise with the switch on;
- the frozen-reference gate.

**The pilot.** `game_tools` (form 9) is the smallest screen.
- It reads only resource strings (`game_tools.rs:79` via `read_opened`, never polled).
- It writes only `Event(EDITORS_*)` into `menus::dispatch` (`menus.rs:355-368`: the campaign editor push, the
  scenario editor start, the civ builder, back), and it has no form event.
- Its music (`EEIntro.mp3`) is the main menu's.
- What changes:
  1. `EDITORS_OPEN` pushes the iced entry instead of form 9, and `EDITORS_MAIN_MENU` pops it.
  2. `iced_stack` lists the nav entries.
  3. `run_action` accepts no form, because `menus_ffi::Form(null, ..)` already reaches the manager through
     `manager_of(null)`.
  4. Forms pushed from it (24, 7, the editor) cover it: the nav entry is hidden while a toolkit form is above it,
     and shown again on their pop.
  5. `key_route`'s Escape.
  6. The fixture's `form` line is reported from the nav stack's top.
- Its order is the foundation lane's first step, below. Its status is at the end.

## The parity gate after the toolkit

Run A (the toolkit, switches off) can only run while the toolkit exists, and part 2 removes the toolkit screen by
screen. The gate therefore moves to **frozen references** before the first screen loses its off path.

**The freeze** (done by `p3-0` on rust 371d5a075; `iced_compare.py --freeze`).
- `iced_compare --text-mask` runs on tour, iced and won: Windows, 1024 x 768, tolerance 8, the entry check's flags.
- Per milestone it keeps what the gate needs, in git (the owner's decision 2) under `tests/iced_references/<exercise>/`:
  - `<name>.a.png`: run A's capture (the toolkit), or, with `a_base` in the manifest, its difference from another
    milestone's A stored whole (most rows equal: the settings tabs, the editor tabs, the post-game tabs);
  - `<name>.a-ink.png`: A's text pixels (where it differs from its blank-glyph capture), a grey mask;
  - `<name>.b-delta.png`: run B's capture (iced, as approved) as B - A per channel, mod 256: zero where they match;
  - `<name>.b-ink.png`: B's text pixels.
  - In-game milestones keep only their UI regions: the pixels outside them (the world) are stored black.
- `tests/iced_references/manifest.json`: the limits; per milestone the SHA-256 and size of each file, A's state
  (form, stack, PT, selection, editor tab, view: the gate's state checks), the values measured against A (total,
  text, non-text, world), whether it is a text-only exception, its UI regions and holes, and the runs it came from.
- A harness capture can flake (a tab captured before it drew, the HUD a frame late after the civilization view, a
  form's listing not up in a loaded machine): the freeze takes several runs of B and, per milestone, freezes the
  candidate within the 2% total first, then with the least non-text; its blank-glyph capture is the candidate that
  differs least from it. A milestone that fails today's gate with its best candidate is not frozen, nor anything
  else of its exercise.

**The gate.** `iced_compare --reference` replaces run A with the frozen A. It runs B, and the blank-glyph B for the
text mask, live, and checks each milestone in two ways.
1. **Parity, against frozen A, with the limits unchanged.**
   - Total at most 2.00%, or the text-only exception: non-text at most 0.60%, and the text's style approved. The
     approval is recorded in the manifest at the freeze for the 8 + 2 screens over 2%, and is not a new judgment at
     each run.
   - A milestone's non-text may not exceed its frozen value + 0.10 (the measured noise between two runs of one
     build). The 0.60 cap holds for the text-only exceptions. Milestones that pass on their total keep their frozen
     non-text as the ceiling: some editor milestones pass at 1.0-1.9% total with 0.6-1.4% non-text (p3a's run,
     e.g. editor-players-page2 1.93 / 1.37).
   - The region limits (`iced_compare.py`'s workbench regions) and the wrong-view check stay.
2. **Drift, against frozen B, tight.**
   - Non-text at most 0.10%, and text at most 0.20% (machine noise, measured at the freeze as the spread of three
     runs of one build).
   - This is what keeps "matching style" checked automatically after the freeze: any change in iced's look, text
     included, fails until it is re-baselined.
   - A re-baseline replaces only frozen B. Its commit says why, and the PNGs of the old and new B and of A go in
     the merge notes, as for a changed snapshot golden. Frozen A is never replaced, because there is nothing to
     make it from.

**In-game milestones** (the HUD, the dialogs over the world; owner's decision 5) show the 3D world and the
simulation's state.
- A sim lane that changes behaviour moves the world pixels and would fail both checks for reasons that are not the
  UI.
- These milestones are compared on their UI regions only: the HUD's opaque panels at 1024 x 768 (the top bar, the
  resource bar and the panel left of it, the unit icons strip, the minimap's frame; `iced_compare_reference.py`
  `HUD_PANELS`) and the top screen's probed widgets at the freeze (the dialog over the world), never the minimap's
  picture or a widget that shows the world. The post-game screen covers the world and is compared whole.
- Both checks cover the regions. A world-only difference is reported (the report's `world` column), not failed.
- When the sim changes the post-game numbers, the post-game milestones are re-frozen (B only), with the old and new
  PNGs and the sim change's name in the commit, and an `Owner-approved:` line (decision 5 approves it).

**It cannot be loosened silently.**
- The limits live in `tests/iced_references/manifest.json` beside the hashes, and nowhere else: `--reference` refuses
  `--max-diff`, `--tolerance`, `--mask-pad` and any override.
- `iced_compare_tests.py IcedReferenceRatchetTests` (also run first by `gates.sh --iced`) compares the manifest and
  `iced_compare.py`'s `DEFAULT_OVERRIDES`, `REGION_LIMITS` and `EXPECTED_MILESTONES` with `origin/main`'s and
  `origin/rust`'s (each that has a manifest; `EE_ICED_RATCHET_BASES` names others). It fails when a limit grows, an
  override is added or grows, a milestone or an expected milestone is removed, a region limit grows or moves, a
  frozen non-text value grows, a text-only exception is added, UI regions change, or frozen B changes, unless a
  commit since that base carries an `Owner-approved:` line. A changed frozen A always fails.
- `DEFAULT_OVERRIDES` must stay empty, and every reference file must match its hash (the test and every gate run).
- Only the owner raises a limit: the commit carries the `Owner-approved:` line, and the owner's decision goes into
  this file's log.
- Snapshot goldens keep failing when missing (`EE_ICED_NEW_GOLDENS`), and the unit, Simulator and snapshot tests
  stay in `rust_build.py gate`.

**What gets deleted with the toolkit:**
- `iced_compare.py`'s run A path, `--switch`, `--all-switches`, `ALL_ICED_SWITCHES`;
- `gates.sh --iced`'s A runs, which become `--reference`;
- `fixture_game.iced_switches`, which with no switches is always all of them;
- `lan_game.py`'s `*_iced_on`;
- the toolkit branches of `fixture_game.py` (`click` where `iclick` exists).

## The lanes

Split by file ownership so lanes merge without conflicts. The shared files are the conflict risk:
- `iced_ui/mod.rs`, `mailbox.rs` (`ScreenAction`), `runtime.rs`;
- `bridge/mod.rs`, `bridge/dialogs.rs` (`run_action`);
- `fixture/poll.rs`, `fixture_game.py`, `iced_compare.py`.

The foundation lane splits them first, so each later lane edits only its own files.

### P3-0: foundation (one lane; blocks the rest)

1. **Freeze the parity references**, and add `iced_compare --reference` with the manifest (in git: decision 2)
   and the ratchet test (the section above). After this, `gates.sh --iced` runs against the references.
2. **Split the shared files by lane:**
   - `ScreenAction` into per-domain enums (`MenuAction`, `SetupAction`, `InGameAction`, `PostGameAction`,
     `EditorAction`, `LobbyAction`) in per-domain files;
   - `bridge/dialogs.rs run_action` into per-domain executors;
   - `bridge/setup.rs` into `setup.rs` (random map, civ builder, civ choice) and `campaign_editor.rs`;
   - `runtime.rs`'s per-screen `update` glue into the screens' files.
3. **The screen stack** (`iced_ui::nav`):
   - the formless screen, `iced_stack` merging nav and toolkit;
   - `run_action` without a form;
   - the fixture's `form` / `stack` lines from the merged stack;
   - Escape routing;
   - the screen's `on_open` / `on_close` for music and hotkeys.
4. **The pilot**, `game_tools` (the pattern above), with its tests, the iced exercise, and the frozen-reference
   gate at 0 drift.

- Owns: `iced_ui/{mod,mailbox,runtime,nav}.rs`, `iced_ui/actions/mod.rs`, `iced_ui/bridge/mod.rs`,
  `iced_ui/game_tools*.rs`, `fixture/poll.rs`, `tools/iced_compare*.py`, `tools/gates.sh`, `tests/iced_references/`.
- After the split (done), each later lane edits its own files:

  | lane | its actions and update glue | its executor |
  |---|---|---|
  | P3-1 | `actions/menus.rs` (`MenuAction`) | `bridge/menus.rs` (`run_menu_action`), `bridge/dialogs.rs` (the modal dialog's reader) |
  | P3-2 | `actions/setup.rs` (`SetupAction`) | `bridge/setup.rs` (`run_setup_action`) |
  | P3-3 | `actions/in_game.rs` (`InGameAction`) | `bridge/hud.rs` (`run_in_game_action`) |
  | P3-4 | `actions/post_game.rs` (`PostGameAction`) | `bridge/post_game.rs` |
  | P3-5 | `actions/editor.rs` (`EditorAction`) | `bridge/editor.rs`, `bridge/campaign_editor.rs` |
  | P3-6 | `actions/lobby.rs` (`LobbyAction`) | `won::dispatch_*` (outside the UI's lock) |

  The update glue went into the domain files rather than each screen's file, so that no screen file changed under a
  lane working in it (`p3-5a` on the editor). A new screen still adds its arm to `runtime.rs`'s `Screen` and
  `update`, one line each.
- Checks: the lane checks below plus the frozen gate's first run.

**How a screen becomes model-backed** (the screen stack, `iced_ui/nav.rs`, as `game_tools` did):
- `nav::model_backed(form)` names it. Then:
  - `EEUIManager::CreateForm` makes no form for it (`creates_toolkit_form`), and the toolkit skips a form it is not
    given (`lle_form.rs create_forms`) and the controls of a form that is not there (`lle_table.rs`);
  - the screens' `OP_PUSH` / `OP_POP` / `OP_SWAP_FORM` / `OP_CURRENT_FORM_IS` / `OP_LE_FORM_VISIBLE`
    (`screens/toolkit.rs`) go to the screen stack (`nav_push`, `nav_pop`, `nav_top_form`);
  - `ScreenId::is_enabled` is always true for it: there is no off path, and its `ui_iced` switch is not read (the
    row stays until P3-7 deletes the switches); `fixture_game.MODEL_BACKED` says the same to the harness.
- A stack entry keeps the toolkit's form ids under it when it was pushed: up while they are the toolkit's whole
  stack, covered while forms lie over them (the civilization builder, the editors), gone once a form under it closes.
- `iced_stack` lists the entries up over the toolkit's iced run, with a null form: the bridge's hosts reach the
  manager without one (`menus_ffi::Form(null, ..)`), so `run_action` needs no form.
- The fixture's `form` line is the top entry's form id (no controls), its `stack` line the toolkit's with each entry's
  form id at its depth (`Nav::merged`): the same lines as when the screen was a form (`[12, 9]`, `[12, 9, 7]`).
  Commands still run on the toolkit's top form; `iclick` / `itype` name the screen's form id.
- Keys: with a model-backed screen on top, every keyboard and text event is the screen's (`key_route`'s
  `owns_keys`): the form under it is another screen's, whose hotkeys must not fire. Escape included: form 9 had no
  Escape hotkey.
- Music and hotkeys (`on_open` / `on_close`): a screen whose form row has music or hotkeys plays and adds them in
  `nav_push` / `nav_pop`. game_tools needs neither: its row's music is the main menu's (`EEIntro.mp3`, playing
  already) and it has no hotkeys, so the hook is left to the first screen that needs it (P3-1's main menu).

### P3-1: front-end menus and shells

- Order, simplest first:
  1. main_menu (the nav root: `entry.rs:414` pushes the nav entry; the open event's work moves to `on_open`);
  2. single_player (the name);
  3. campaign;
  4. custom_campaign;
  5. campaign_scenario + scenario_intro (the backdrop loader leaves the form's background object);
  6. file_picker + save_game;
  7. splash (the load progress writes the model; find the bars' writers);
  8. modal_dialog (callbacks go with the dialog request; wide fan-in, last);
  9. settings (L): moved to P3-2 (2026-12-11, `p3-2c`); p3-1b keeps steps 5-8.
- Owns:
  - `screens/{menus,menus_ffi,single_player,custom_campaign,scenario_screens,save_load,splash,dialog,shells_dialog,
    settings_form,settings_form_ffi}.rs`;
  - `iced_ui/` for these screens;
  - `bridge/menus.rs`.
- Depends on: P3-0.

### P3-2: game setup

- Order:
  1. civ_choice;
  2. civ_builder (the four forms and the scroll sync);
  3. random_map (`lobby_form.rs`: the combos and checks into the model);
  4. settings (`settings_form.rs`, form 5; P3-1's step 9, moved here 2026-12-11).
- Owns:
  - `screens/{civ_whole,civ_whole_ffi,civ_list,civ_list_state,civ_builder,civ_builder_ffi,civ_edit,civ_choice,
    lobby_form,lobby_form_ffi,settings_form,settings_form_ffi}.rs`;
  - `iced_ui/{civ_builder,civ_choice,random_map}*`;
  - `bridge/setup.rs`.
- Depends on: P3-0. It can run beside P3-1.

### P3-3: the in-game HUD and its overlays

- Order:
  1. chat_log;
  2. pause_menu (the `CURRENT_FORM_IS 28` / SWAP_FORM checks move to the nav stack);
  3. chat_input;
  4. diplomacy (the tribute ledger leaves the button texts);
  5. the HUD (XL).
- The HUD's own order:
  - views: labels, bars, icons, queues;
  - clicks as model events, not synthesized mouse slots;
  - the side channels (`status_box_calls`, `shells_icon_bar`) as model writes;
  - the minimap;
  - last, the world view: `ro_views.rs EEROUserInterface` stops going through the manager's `CopyData` /
    `DrawPolygons`, and `render_object.rs` stops reading SelectUnits from control 28.
- Measure the frame with `EE_GX_STATS` before and after.
- Owns:
  - `screens/{main_game*,main_game_options*,hud*,uit_direct,status_button,status_box_calls,shells_icon_bar,
    mm_direct,main_form_fields,hot_keys,chat,chat_log,diplomacy*}.rs`;
  - `gamecpp/{ro_views,render_object}.rs`;
  - `iced_ui/{hud,pause_menu,chat_*,diplomacy}*`;
  - `bridge/hud.rs`.
- Depends on: P3-0. The world-view step coordinates with any renderer lane (r45j) on `render_object.rs`.

### P3-4: post-game

- post_game: the graphs' series and points come from the model, built by `post_game.rs` from the history, not
  from toolkit graph objects. Then the post-game opens campaign_scenario through nav.
- Owns: `screens/{post_game,post_game_calls,post_game_ffi}.rs`, `iced_ui/post_game*`.
- Depends on: P3-0. The step that opens form 33 depends on P3-1's campaign_scenario.

### P3-5: the scenario editor and the campaign editor

- Order:
  0. **First, the function gap found by `p3a`.** The editor sub-dialogs' Players tab is display-only in iced:
     - `editor_subscreens.rs`'s `dark_combo` / `dark_cell` draw 14 controls with no message: the max-players
       combo, the resources cells, the start / end epoch, civilization and AI-engine combos, and the names;
     - the Instructions tab's map / movie / sound combos are display-only too;
     - the toolkit's controls open and edit.
     `fixture_game.py --exercise editor` fails on it with every switch on ("the players tab: no epoch list
     opened"). Make them work as `editor_triggers` does for its detail combos (`open_combo`, a dropdown, then
     `SelectListLine` plus the toolkit's event; editable cells), with Simulator tests, goldens for the open states,
     and a compare milestone for an open epoch list. Also check the editor's bottom tab bar on a wide window: iced
     scales its x (the Players tab at x 263 on a 1226-pixel window), while the toolkit keeps 1024-pixel positions,
     and the exercise clicks at `44 * tab + 15`.
  1. campaign_editor (M; `campaign_model.rs` already holds the data);
  2. one editor model for the three editor screens: tabs, brush, map, terrain, elevation, units, players. It takes
     over `editor_form.rs`'s slots and `editor_actions_host.rs`'s control reads, and moves `sim_driver/sed_host`'s
     accessors to a production home;
  3. editor_subscreens;
  4. editor_triggers, whose detail-control rects become Rust layout constants measured from the toolkit;
  5. delete the three dead full-view sub-dialogs (Map, Areas, Groups; 5g).
- Owns:
  - `screens/{editor_*,scenario_editor*,campaign_editor*,campaign_model*,shells_editor,shells_unit}.rs`;
  - `gamecpp/editor_actions_host.rs`, `sim_driver/sed_*`;
  - `iced_ui/{scenario_editor,editor_*,campaign_editor}*`;
  - `bridge/editor.rs`.
- Depends on: P3-0. `sim_driver/sed_digest` and the EE-SIM editor drivers move their goldens into the model's
  tests first.

### P3-6: the WON / LAN lobby

- Order:
  1. Move `ee_won_gui`'s primitives that the logic uses (`handles`, `guistring`, the comp events, `soundobj`,
     `localize`) down into `ee_won_net` or a new `won_core`, with their goldens.
  2. Non-blocking dialogs: the lobby logic issues dialog requests with continuations, and WonDialogs answers them
     from its model (inputs, selections). `EndDialog` and `set_dialog_input` go.
  3. The lobby driver: the lobby logic is ticked from the game's pump, not `wmobj::message_loop`. The wait filter
     and `ModalPumpState` go.
  4. lan_lobby: the tab, the help page and the options in the model.
  5. won_staging: the bottom tab and the game type.
  6. won_internet: the login, account and Internet screens on RoutingLogic. Its unwired views need the owner's
     call, below.
  7. Split the mixed modules, so the GUI half is left alone for P3-7.
- Owns: `crates/ee_won_lobby/**`, `crates/ee_won_net` (the new primitives), `gamecpp/won_glue.rs`,
  `iced_ui/{won/**,lan_lobby*,won_*}`, `fixture/lobby.rs`, `tools/harness/lan_game.py`.
- Depends on: P3-0 for the split action enums. Otherwise it is independent of the other lanes.
- Its check adds the LAN gate and `iced_compare --exercise won` against the references.

### P3-7: deletion (last)

Starts when P3-1 to P3-6 have merged, and every screen is model-backed with no off path.
- Delete `ee_ui` and the toolkit glue in `screens/`. Before that:
  - move the pure helpers iced uses (wrap, label_fit, font size, graph grid, list and draw constants, `Layout`) into
    `ee_iced` / `iced_ui` with their goldens;
  - move the hotkey table (`hotkeyobj` and its goldens) to `ee_game`;
  - give the frame lock and redraw (`LockForCopy` / `RedrawAll`) a non-toolkit home, or remove them where only the
    toolkit needed them;
  - the fonts, border colours and left-handed mouse;
  - the fixture's toolkit lines and commands go, and fixture_game's toolkit branches with them.
- Delete `ee_won_gui` and the GUI half of `ee_won_lobby`.
- Delete the UI-only `dx7` 2D paths (`draw2d` text / rhombus, `list2d`'s toolkit commands, `digest2d`,
  `golden_draw.txt`), after settling the two unclear callers.
- Delete the switches (`mIced*`, `ui_iced` rows, `ScreenId::is_enabled`, `ee_ui::iced_forms`), the
  compare's A path and the harness switch helpers.
- Update the census and `port_metrics`.
- Delete the lobby's multiplayer activations (`ACTIVATE_SERVER` / `ACTIVATE_CLIENT` in `lobby_form.rs`, the ping
  start, the WON room leave, `GA_N_LOBBY_EVENT`): unreachable in this build (multiplayer never opens form 26; the
  proof is in PORT_LEARNINGS), kept only because `golden_lobby_form`'s later cases depend on their triggers and ping
  flag; they go when that golden is retired with the lobby's class (not re-recorded from Rust: p3-2c).

### Checks for every lane merge

- Both builds link (`tools/build_game.py -j 10` and `--test-profile`).
- `rust_build.py gate` with workspace clippy `-D warnings` (`--target-dir build/rust`).
- The census ratchet against `origin/rust`.
- `gates.sh` (tour, ai-game, LAN).
- `gates.sh --iced`, against the frozen references once P3-0 lands; its result goes in the merge message.
- The lane's exercises, with every changed PNG looked at.
- The harness selftest (fixture and slot parts) when `tools/harness/` changed.
- EE-SIM: the oracle seed 2 and `sim_capture check --profile effects --seeds 2`, whenever a lane changes a screen or
  path EE-SIM drives (the menus, the random map lobby, the campaign screens, the editor). Added 2026-12-11 after
  p3-2b made form 26 model-backed without EE-SIM's headless lobby driver following, which stopped every oracle run
  until p3-2c-sim fixed it.
- No conflict markers: `git grep -nE "^(<<<<<<<|>>>>>>>|\|\|\|\|\|\|\| )"` prints nothing, checked before each merge
  commit in the same shell chain (a failed resolver write must not reach the commit).
- The Mac: `posix_game.py --exercise menu` (and `ai-game` under ASan for the HUD lane) when platform code changed.

## Owner decisions

Decided by the owner on 2026-12-10 (recorded by `p3-0`). They override the sections above where they differ.

1. **`plat_ui/ttf.rs` stays.** It is PlatFont's rasterizer, used by the in-game world text (`world2d_pass.rs`), the
   `ge` fonts and iced's toolkit-exact text metrics. It is off the Phase 3 deletion list. Replacing it means a
   font-raster swap, which changes goldens and waits until the port is done (the deferred dependency swaps).
2. **The frozen references go in git**, normally, although they show retail art ("in git normally don't worry about
   it"). There is no release part and `fetch_data.py` does not fetch them. They live in `tests/iced_references/`:
   the PNGs, PNG-compressed, only what the gate needs, and `manifest.json` (hashes, measured values, limits). See
   "The parity gate after the toolkit" and the `p3-0` log entry for the layout.
3. **won_internet: (a).** Port its logic on RoutingLogic ("port, not delete") and feed its views from the test
   profile's fixtures. This is P3-6's job.
4. **Old `config.yaml` files** that keep `ui_iced: ... false`: leave them. The switches go in part 3, and the stale
   values with them. No migration.
5. **Approved: the in-game milestones compare their UI regions only** against the references, and frozen B is
   re-frozen, with the images attached, when a sim change moves the post-game numbers. This narrows the in-game
   milestones' scope; the limits themselves never grow.
6. **The editor's Players tab gap: every switch stays on.** Lane `p3-5a` fixes the tab (P3-5 step 0) in parallel.
   Until it lands, `fixture_game.py --exercise editor` fails at the Players tab.

## Log

- 2026-12-10, `p3a`:
  - Part 1: the switches default on.
  - This census and plan.
  - layout_gen's dead `clang_build` import removed. The selftest's probe part still fails: with no C++ unit
    left, `layout.json` is empty and the probe's `EEPhysics` / `EEWorld` offsets have no source. The debugger
    harness it serves is retired from the gates.
  - The pilot (part C) was not started: it needs the screen stack, so it is P3-0's step 4.
  - Checks with the new defaults (Windows):
    - both builds link;
    - workspace clippy `-D warnings` and `rust_build.py gate` pass;
    - the census ratchet passes;
    - `gates.sh`: GATES PASS. The tour, the ai-game (`alive_computers [2, 3]`, classic_lua for both) and the LAN
      game all drove the iced screens (`iced form ...` clicks, the lobby's `ICED` dialogs).
  - The selftest's fixture and slot parts pass.
  - `iced_compare --all-switches --text-mask` (tolerance 8, 1024 x 768) is unchanged from the entry check
    (b5111357e):
    - tour: 8/8 pass (gameplay 0.51, main-menu 1.94);
    - iced: 66/66 compared, 58 pass, with the same 8 over 2% at the same values (campaign-scenario 2.32,
      civ-builder 2.69, civ-load 2.17, civ-save 2.12, editor-tech-tab 2.06, scenario-intro 5.10 / hints 2.75 /
      history 9.21), all text-only with non-text at most 0.52;
    - won: 33/33 compared, 31 pass (host-lobby-help 2.35, host-staging-ready 2.13, text-only).
  - **`fixture_game.py --exercise editor` fails with the defaults** on the Players tab's display-only epoch combo
    (P3-5 step 0). With that step stubbed out locally (not committed), the rest of the exercise passes: the
    editor, the placements, the test play and the return, and the campaign editor and its reload.
- 2026-12-10, `p3-0` (P3-0 steps 1-4; branch `p3-0`, not merged):
  - The owner's decisions of 2026-12-10 recorded above (references in git, ttf.rs stays, in-game UI regions and the
    post-game re-freeze approved, won_internet (a), old config files left, every switch stays on).
  - **The references, frozen** from rust 371d5a075 (`tests/iced_references/`, 107 milestones, 64 MB: tour 8 / 5 MB,
    iced 66 / 43 MB, won 33 / 17 MB; 82 A's stored as a difference from another A). Text-only exceptions: exactly
    the entry check's 8 + 2 (campaign-scenario, civ-builder, civ-load, civ-save, editor-tech-tab, scenario-intro,
    -hints, -history; host-lobby-help, host-staging-ready). UI regions for the 14 in-game milestones over the world.
    The freeze needed several B runs: the rust tip's iced harness flakes in a loaded machine (PORT_LEARNINGS).
  - **The gate**: `iced_compare --reference`, `--freeze`, `--rebaseline-b`; `gates.sh --iced` runs the ratchet,
    then the references; 22 unit tests (`IcedReferenceTests`, `IcedReferenceRatchetTests`).
  - **The split**: `actions/` (six domain enums, their click sounds and update glue), the executors in
    `bridge/{menus,setup,hud,post_game,editor,campaign_editor}.rs`, `bridge/mod.rs run_action` by domain.
  - **The screen stack** `iced_ui::nav` and **the pilot**: game_tools has no form 9; the iced exercise drives it
    unchanged (the civilization builder, the editor and the campaign editor return to it as the toolkit's did).
  - Checks (Windows, merged with rust 2eac7ab39):
    - both builds link; the census ratchet passes; workspace clippy `-D warnings` clean;
    - `rust_build.py gate`: clippy and rustfmt clean; every test passes but ee_render's
      `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags`, which failed twice while game sessions ran beside
      it and passes alone (no ee_render change here);
    - `gates.sh`: GATES PASS (tour, ai-game `alive_computers [2, 3]` classic_lua, LAN game);
    - the harness selftest's fixture and slot parts pass;
    - `gates.sh --iced` (the reference gate): the ratchet passes, the region limits pass, won 33/33, iced 64/66 with
      **game-tools at 0 drift** (0.00 / 0.00; parity 0.77% total, 0.08% non-text), tour 7/8. The failures are
      run-to-run differences of the live captures, not of the build:
      - `main-menu` (tour and iced): iced shows a button's help banner at once where the toolkit waits its form's
        `mHelpTextTimeDelay` (2 s); the pointer rests on Multiplayer after the settings close, so a live capture
        shows the banner in some runs (non-text 0.32%, text drift 0.32-0.48%). Frozen B is the state without it
        (the toolkit's). A parity bug of every iced help banner: P3-1.
      - `splash`: "Loading Global Media..." caught or not (text drift 0.25%).
      - won, in an earlier run (33/33 in the gate's): `host-create-dialog` captured before the dialog drew;
        `joiner-lobby-open` showed Login where the frozen one shows Init Failed (the master-server lookup; text
        2.6%).
    - These need deterministic captures (the help delay, a load hold at the splash's capture, the lobby's init
      state pinned), or the owner's ruling; the limits were not raised.
- 2026-12-10, `p3-6a` (P3-6 step 1; branch `p3-6a`, not merged):
  - New crate `ee_won_core` (ee_won_net <- ee_won_core <- ee_won_gui <- ee_won_lobby), census all zeros:
    `handles` (whole), `guistring` (the algorithms and `golden_guistring.txt`, `WCHAR`), `localize` (`get_str`),
    `sound` (`Sound`, `SoundCall`, `SoundHook`, the decoder), `game` (the game mark: compobj's `GAME_HOST`, which
    only ever held `ee_won_comp_game_host`, is gone; `register_game` marks the game) and `items`
    (`adapter_order`). The raw halves stay in ee_won_gui: guistring's C ABI comparison, the GUIString localize
    shim, the RefCount `EeWonSound` around a `Sound`.
  - The comp events: `new_event` (a lobby event wrapped in a ComponentEvent for the controls) moved from lobbyevt
    to ctlgame; logicmgr reads an event's kind through `lobbytext::event_kind`.
  - Result: of the logic modules listed above, only six still name ee_won_gui, all for **`guistrobj`** (the
    GUIString objects): chatobj, dirread, eexfer, modelbuf, modelobj, persistobj. guistrobj did not move: it has
    88 unsafe and two `#[repr(C)]` blocks (the per-crate ratchet fails any crate they move into, and a move is
    not a reduction), and its free is every GUI RefCount kind's free. Moving it needs a safe text type for the
    model's texts (now `GUIStringData*` addresses), its own step. Indirectly, the logic modules still call the
    GUI half (lobbytext, hostops, logicshell, resource, lobbyctl, lobbydlg, ...): step 7's split.
  - Step 2 (non-blocking dialogs) not started: 21 RunDialog / DoDialog sites in 14 files (dlglogic, gameprv,
    hostops, lobbyctl, lobbydlg, lobbyhost, lobbyrun, logics, logicshell, routelogic; gamewin, shell,
    shell_msgbox, wmobj).
  - Checks (Windows): both builds; `rust_build.py gate` PASS (workspace clippy `-D warnings`; one run lost
    `ee_net` `udp_lan_query_collect_datagrams_real_time_window` to load, which passes alone and on the rerun);
    census ratchet against origin/rust PASS; `gates.sh` GATES PASS (tour; ai-game time-cap, alive_computers
    [2, 3], classic_lua both; lan-game); `iced_compare --exercise won --text-mask`: 31/33, host-lobby-help 2.35
    and host-staging-ready 2.13 as on rust. Two earlier runs on a loaded machine also failed host-create-dialog
    (10.61%: run B captured the frame before the lobby redrew with its dialog, which the blank-glyph run B shows);
    the base (rust 2eac7ab39) had its own load failure (joiner-staging-joiner 25%).
- 2026-12-10, `p3-5a` (P3-5 step 0; branch `p3-5a`, not merged):
  - The Players tab's 11 display-only controls and the Instructions tab's 3 file combos work: the max players,
    start / end epoch, civilization and AI engine combos open a drop-down drawn as the toolkit's list and commit
    through the toolkit's combo box (`EeUiComboCall::CommitLine`: the virtual `ChangeSelection`, so the start epoch
    event and the max players count run); the resource cells and names type into the toolkit's edit boxes.
  - The tab strip and the full-view tabs keep the toolkit's 1024-pixel places on a wide window
    (`scenario_editor::editor_x_scale`).
  - The editor exercise clicks as a person does (`fixture_game.pclick`): the fixture's lclick reaches only the
    toolkit, under any iced screen, which is why the exercise failed with every switch on.
  - New compare milestone `editor-players-epoch-list` (combo_open view; iced-views inventory row).
  - Not covered by step 0 and still display-only: the Players tab's check boxes and sliders (AI flags, CPU only,
    shared LOS, citizen percentage, the options page), Set All Players, the diplomacy grid, and the Instructions
    tab's text boxes and localization file name.
  - Checks (Windows, after merging origin/rust 2eac7ab39):
    - both builds link; workspace clippy `-D warnings` clean; the census ratchet against `origin/rust` passes;
    - `rust_build.py gate`: one failure under the machine's load, ee_render's
      `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` (a GPU timing test; it passes alone); everything
      else passes, the new editor tests and goldens included;
    - `fixture_game.py --exercise editor` with the defaults passes at 1226 x 768 and at 1024 x 768;
    - `iced_compare --exercise iced --all-switches --text-mask` (tolerance 8, 1024 x 768): 67 compared, 59 pass;
      the same 8 over 2% at the same values as before, text-only with non-text at most 0.52;
      `editor-players-epoch-list` 1.89% (non-text 0.28%);
    - the selftest's fixture and slot parts pass;
    - `gates.sh`: GATES PASS (tour; ai-game `alive_computers [2, 3]`, classic_lua for both; the LAN game). A first
      run's LAN game timed out with the joiner's list showing the host's game unselected, on a machine running
      three other lanes' games; the rerun passed.
- 2026-12-10, `p3-0f` (the reference gate's flakes; branch `p3-0f` from `p3-0-flake`, not merged; **stopped: a
  frozen capture is wrong**, see main-menu below):
  - Reviewed p3-0-flake's four commits and changed three of them:
    - the help delay now counts as the toolkit's form does (`UIFormObj::SetMouseOverControl` starts the help poll
      when the pointer enters a control; moving within it or pressing it does not restart it; `Deactivate` clears
      the mouse-over): `PointerRest` is keyed on the top screen and its hovered control (`help_key` on the five
      help screens), not on the pointer's pixel and button presses;
    - the start hold reuses one `LoadPoint`-indexed static for both load holds (no new global state);
    - `--add-milestone` may store the added A as a difference from a frozen A stored whole;
    - lan_game's create-dialog wait named `WonDialogs`, but the Create Game dialog is LanLobby's: the gate's won run
      timed out on it. It now waits for `lan_create_name` to be probed, then for frames drawn after it.
  - The ratchet test `test_ratchet_against_the_branches` failed with a NameError against every base (the base's
    iced_compare.py reads `__file__`); fixed.
  - **main-menu (tour, iced): frozen B cannot be met deterministically.** Frozen A (the toolkit) shows the help
    tooltip "Go to the Multiplayer Menu" with Single Player in its focus colour. Frozen B shows no banner and Single
    Player in its focus colour. In iced, Single Player loses the focus colour whenever a help is hovered
    (`main_menu.rs`: `n == 0 && self.help.is_none()`), so frozen B is a run where the Hover message never reached the
    screen although the button drew hovered. With the delay, every run hovers Multiplayer (the pointer starts there).
    Single Player then turns white and, depending on whether the capture (about 2.5 s after the menu is seen)
    falls before or after the 2 s delay, the banner shows: in 3 of 3 `--exercise menu` runs it did; in the gate's
    tour and iced runs it did not (drift 0.17%, a pass by timing). A hold that hides the banner would not match A,
    and one that waits for it would not match frozen B. Needs the owner: re-baseline main-menu's B (tour and iced;
    `Owner-approved:`) to the state with the help hovered, captured after the delay as A is. P3-1 should keep Single
    Player's focus colour while another button is hovered, as the toolkit does.
  - splash: with the start hold, 597 px of drift from frozen B (0.08%) in the gate's iced run.
  - `editor-players-epoch-list` not frozen yet (the main-menu question first); the ratchet's
    `test_committed_references_match_the_manifest` still fails on it.
  - Gate run 1 (`gates.sh --iced`): ratchet FAIL (epoch-list), tour PASS 8/8, iced: the blank-glyph run failed on the
    load (server 1080 PTs ahead of the halted sim, the slow-physics-tick case, with three other lanes' games
    running), won: the create-dialog wait (fixed above).
  - won alone after the lan_game fix (`iced_compare --reference --exercise won`): PASS 33/33 (host-create-dialog
    and joiner-lobby-open at 0.00 / 0.00 drift).
  - Round 2 (the owner approved re-freezing main-menu's B, 2026-12-10):
    - The fixture's `iced_help` line (the last frame drew the top screen's help banner). The main-menu milestone
      waits for it, not for 2.5 s, so every run captures the banner state, which the toolkit's frozen A shows.
      main-menu's B (tour, iced) was re-frozen to it in 26bb0d1ae (`Owner-approved:`). It is re-frozen again from
      the tip with P3-1 (the model-backed main menu, Single Player's focus colour kept while another button is
      hovered).
    - `editor-players-epoch-list` frozen as an addition (a7453c9af): total 1.89%, non-text 0.28%; its A is stored
      as a difference from editor-instructions-tab's.
    - The fixes for the flakes the gate runs met:
      - the iced exercise's server lead: `ICED_LEAD_CAP`, the communications ticks held 600 PTs past each HUD halt.
        A 16 s halt had put the server 985 PTs ahead with a 1 ms tick.
      - `iced_listing` waits up to 60 s for the form's listing (it returns at the listing). The UI thread's pump was
        held back more than 10 s after the pause menu opened.
      - the `iced_pumps` line and `wait_iced_synced`: a pump begun after the call, then frames drawn after it. Used
        before the tour's gameplay (a stale frame showed the closed civilization builder's pictures), the LAN host's
        file dialog (captured before it drew) and the multiplayer loading screen (drawn without its full bars).
    - `gates.sh --iced`, on the merged tip with these fixes: GATES PASS (tour 8/8, iced, region limits, won).
  - Test flakes on this machine:
    - ee_net `udp_lan_query_collect_datagrams_real_time_window` failed about one run in five, even run alone: the
      tokio task sending during the 120 ms window was scheduled too late. Fixed (aebe15140): the datagrams are sent
      before the window opens.
    - ee_render `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` fails alone under load. It is a GPU timing
      test in r4ds's crate, so it is left for the flaky-test lane. The gx GPU tests also ran for over 60 s under
      load, but `rust_build.py gate` passed.
  - Round 3 (after P3-1, ed19a9168, landed on rust):
    - main-menu's B (tour, iced) re-frozen from the merged tip (5d00111b5, `Owner-approved:`). The new B has the
      help banner, Multiplayer hovered and Single Player in its focus colour. Against A: total 1.89%, non-text
      0.32%.
    - p3-5b's `editor-players-ai-edited` (total 1.32%, non-text 0.85%) and `editor-players-options-edited` (1.75% /
      0.86%) frozen as additions (7ee27b9a0). No frozen file changed.
    - P3-1's `pixels_another_button_hovered` golden draws the help line, so its test now rests past the delay
      (7875e8d54; the golden is unchanged).
    - The editor exercise's map-tab radios are checked on the combo boxes' count, not after 1.5 s. A loaded run
      had seen 4, 4, 2.
    - Every milestone now waits for `wait_iced_synced`. In a gate run the confirm dialog's capture showed the
      in-game load screen (a stale frame).
    - `gates.sh --iced` on the merged tip (before the last fix): tour PASS, won PASS, region limits PASS.
      **iced FAIL, and it is not a flake:**
      - Every editor milestone drifts from frozen B in non-text: 0.11-0.30% against 0.10%. The milestones are
        editor, map/units/tech/players/instructions tabs, page 2, AI, options and epoch list. The cause is
        p3-5b's merged look change (the toolkit's combo arrow and border, the wide-window panels; p3-5b's log:
        "gates.sh --iced not run").
      - These frozen Bs need a re-baseline. That changes frozen B, so it needs the owner's `Owner-approved:`.
      - The confirm dialog's stale frame is fixed above.
    - Checks on this branch: both builds; `rust_build.py gate` PASS (workspace clippy included); census ratchet
      PASS; `gates.sh` GATES PASS (tour; ai-game time-cap, alive_computers [2, 3], classic_lua both; lan-game);
      editor exercise PASS; harness selftest fixture and slot PASS; `iced_compare_tests.py` PASS.
- 2026-12-10, `p3-5b` (P3-5 step 0's rest; branch `p3-5b`, not merged):
  - The Players tab's remaining controls work: the AI, CPU-only and shared-LOS check boxes and the options page's five
    boxes toggle the toolkit's (their virtual ButtonUp); the citizen, unit-limit and wonders sliders drag and page
    the toolkit's sliders (`EeUiSliderCall::DragTo` / `ButtonUpAt` under an iced input layer,
    `editor_widgets/slider.rs`; the thumb drawn at the toolkit's `ThumbRectangle`); Set All Players; the colour
    buttons (left next, right previous); the diplomacy grid (drawn: it was not, from `se buttons`' allies and
    enemies sprites; a click toggles the pair).
  - The Instructions tab's text boxes and localization file name type into the toolkit's edit boxes; Enter runs the
    box's `ProcessEnterKey` (the `///` lookup). The history box shares the hints box's id: the bridge names the first
    and the second control of the id (`GetControlByID` finds the last, so the iced hints box showed the history's).
  - The audit of the other editor screens (controls drawn with no message), all fixed: the main editor's map tab
    (radios, combo boxes, number boxes, Create Map, and its controls drawn where and while the toolkit shows them:
    a random map's size and style boxes), the elevation slider, the units tab's palette, owner and sort radios, its
    player box and its unit list (a click only selected the iced row), the terrain colour lines, the tech page's
    player box, the trigger tab's name and description boxes and its detail edit boxes, sliders and lists, the
    campaign editor's assets list, and the toolbar on the full-view and trigger tabs (every button went back to the
    map tab). Not done: the lists' scroll bar arrows (the wheel scrolls), the units tab's rotation button (it needs
    the left/right press of `EEUIFSEBRotation`), the campaign editor's description box's scroll bar.
  - Wide windows: the main editor's and the trigger tab's panels repeat `scenpart`'s 256-pixel tiles to the right
    edge, and the mini map, hide-UI box and units panel keep their 1024-pixel places (`editor_rect`,
    `view_panel_tiles`).
  - The closed combo box: the combo arrow (`uicontrols` 100..120 x 20..40; the Players and Instructions tabs drew the
    scroll bar's) and the toolkit's border cut at the corners (`editor_widgets/border.rs`). The changed goldens are
    the combo boxes' pictures.
  - Harness: the editor exercise checks the All Players Active box against the toolkit's check state, the citizen
    track's paging, and the map tab's radios swapping its boxes; it clicks the model-backed game tools' iced buttons
    (since p3-0 its clickevent on form 9 was rejected). New compare milestones `editor-players-ai-edited` and
    `editor-players-options-edited` (two check boxes: the diplomacy pair's help label stays drawn over the next tabs
    in run A only; iced-views rows); they are not frozen (p3-0-flake's `--freeze --add-milestone`
    is not on rust yet), as `editor-players-epoch-list` is not.
  - Toolkit note: the toolkit draws no diplomacy button at 1024 x 768 (the options page's 1-2 pair is blank in run A,
    though the control is shown); iced draws the sprites the button's bitmaps are cut from.
  - Checks (Windows, on the tip after merging origin/rust 7aa612995):
    - both builds link; workspace clippy `-D warnings` clean; rustfmt clean; the census ratchet against
      `origin/rust` passes;
    - `cargo test --workspace` (the gate's tests, run with `--no-fail-fast`): everything passes but ee_net's
      `udp_lan_query_collect_datagrams_real_time_window` (a real-time window under the machine's load; p3-6a and
      p3-6b met it; ee_net is untouched here), the new editor tests and goldens included;
    - `fixture_game.py --exercise editor` passes at 1024 x 768 and at 1226 x 768 (EDITOR AI PASS, EDITOR MAP MODE
      PASS, the wide window's right view and panel);
    - `gates.sh`: GATES PASS (tour; ai-game `alive_computers [2, 3]`, classic_lua both; lan-game);
    - `iced_compare --exercise iced --all-switches --text-mask` (tolerance 8, 1024 x 768): run A passed whole, but
      run B failed at the HUD's pace check in three tries (`hud-training-queue` / `hud-building`: the server ran
      900+ PTs ahead of the halted simulation, the machine running three other lanes' gates), so the blank-glyph
      runs never ran. A against B's captures (totals, no text mask): every editor milestone passes but
      `editor-tech-tab` 2.07 (2.06 on rust, a text-only exception): editor 1.00, map 1.10, terrain 1.68, elevation
      0.69, units 1.36, players tab 1.18, epoch list 1.63 (1.89 before), page 2 1.75, AI 1.39, AI edited 1.32,
      options 1.81, options edited 1.75, instructions 0.47 (1.04 before), triggers 0.47 / 1.69 / 1.33 / 1.64 /
      1.08, hidden UI 0.25, campaign editor 1.57; the civilization screens over 2% are the known text-only ones;
    - `gates.sh --iced` not run: the frozen references have no `editor-players-epoch-list` (p3-5a) nor this lane's
      two milestones, and adding them needs p3-0-flake's `--freeze --add-milestone`.
- 2026-12-10, `p3-2` (P3-2 steps 1 and 2; branch `p3-2`, not merged):
  - **civ_choice (form 35) is model-backed.** Its state is `screens::civ_choice::CivChoice` (the posted loads, and
    `CivChoiceForm`: the two lists and the label), the iced runtime's (`with_civ_choice`). `FormHost` answers the
    form's control ops from it and hands the game's on, so the events' logic and `golden_civ_choice.txt` are
    unchanged. The list is clicked as the toolkit's was (the class's `ChangeSelectionIndex`, firing, then the
    button-down event); Enter and the keypad's Enter are Ok (`ee_iced::KeyShortcuts`, new). Opened by the HUD's
    builder button and the civilization timer through `civ_choice_ffi::push`.
  - **civ_builder (forms 7, 15, 16, 17) is model-backed.** `screens::civ_builder_model::CivBuilderForms` holds the
    upgrade lists (named by their control ids 203 / 204 in the builder's host ops), the save and load dialogs' file
    lists (`Users\default\Civilizations\*.civ`, filled and deleted in Rust), the labels, the edit boxes, the display
    modes, the forms' open and close events and the builder's music; `form_op` answers the builder's host ops on
    the four forms from it. The event's form is its id. **The scroll sync is gone**: the lists' first lines are the
    model's, set by an `Action::Scroll` on the UI thread (the mailbox's `civ_scroll_outbox` and the toolkit list
    bars' sync in `bridge/mod.rs` went).
  - **The screen stack, for screens over a toolkit form** (shared, small): `nav_push` / `nav_pop` deactivate and
    activate the toolkit's top form as `UIManager::Push` / `Pop` did (the main game form resumes the game the choice
    paused), run a builder form's close event, and play a model-backed screen's row music. `CloseForm(NULL)`
    (`EE_SCREENS_UI_OP_POP`, `hud_views.rs`) pops a model-backed top screen.
  - **Old code deleted:** the toolkit `EECBUIListBox` class (its constructor `ct_new_cb_list_box`, its overrides in
    `civ_whole_ffi`, `list_kinds` and `hud_bodies`, the address-keyed list state, its drawing in `civ_list.rs`),
    the builder host's toolkit form, control and list ops (`civ_host.rs`), the choice's toolkit ops
    (`screens_calls`, `game_calls_more`, `game_texts`, `texts_calls`, `toolkit.rs`), 75 `Cpp` shims and their
    bodies. The test driver of the builder's forms, `sim_driver/sed_civ.rs` with `tools/sim_editor.py --civbuilder`
    and its script and expected output, went with the forms (the decisions stay pinned by `civ_whole/tests.rs`, the
    events' golden and the model's tests). `fixture_game.MODEL_BACKED` lists both screens.
  - **Not done: random_map (step 3).** `lobby_form.rs`'s combos and checks are still the toolkit's; the iced
    exercise also drives form 26 with toolkit commands (`check 26 216 0`, the combo's `select`), which need the
    fixture's model-backed equivalents first.
  - **Known limits:** a modal dialog the builder or the choice opens (a question, an error) is the toolkit's form,
    pushed over them, so the screen stack shows them covered until it closes (the modal dialog is P3-1's).
  - The harness dismisses the in-game builder and choice by their Exit / Cancel screen events
    (`ai_game.DISMISS`; the selftest's stand-in follows).
  - Checks (Windows, merged with origin/rust 1d6757196 and its successor):
    - both builds link; workspace clippy `-D warnings` clean; rustfmt clean; the census ratchet against
      `origin/rust` passes (the choice's game calls typed, `ChoiceCalls`, so the model adds no integer dispatcher
      on balance);
    - `cargo test --workspace`: all pass but ee_render's `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags`
      and ee_net's `udp_lan_query_collect_datagrams_real_time_window` under load; both pass alone;
    - `gates.sh`: GATES PASS (tour; ai-game time-cap, `alive_computers [2, 3]`, classic_lua both; LAN game). One
      earlier run's tour failed "no new frame presented" after the in-game builder was opened and dismissed at
      PT 30 (three gate runs at once on the machine); it did not reproduce in the next two tours;
    - `iced_compare --reference --exercise iced`: civ-builder, civ-name, civ-save, civ-load, civ-choice and
      game-tools pass at **0.00 drift** (non-text 0.12 / 0.18 / 0.21 / 0.32 / 0.01 / 0.08, at their frozen
      values); random-map-setup and -combo-open pass. The failures are p3-0f's known ones: main-menu (help
      banner), splash (capture timing), editor-players-epoch-list (no frozen reference). `gates.sh --iced`'s
      ratchet fails on the same missing milestone; its won run failed host-create-dialog, host-lobby-open and
      host-internet-login (the lobby's init state and capture timing; no screen of this lane);
    - the harness selftest's fixture and slot parts pass.
- 2026-12-10, `p3-6b` (P3-6 step 1's text values; branch `p3-6b`, not merged):
  - `ee_won_core::text::WonText`: the logic's text, `wchar_t` units shared by clones (census zeros).
  - The model holds `WonText` values for its seven `GUIString` members (`modelobj::text` / `set_text`,
    `ModelText`); `get` / `set` leave them. Gone with the addresses: the texts' reference counting, the
    `EMPTY_TEXT` static and the empty-text argument of every dispatch, the `TextOfUnits` host op (the routing
    records' names are made in the model). eexfer keeps its file name as a `WonText`.
  - The GUI converts where it takes a text: `lobbytext::GuiText` (a held GUIString of a value, released on drop),
    `TextArg` for the controls (a driver's world keeps its scripted `MGet` text), `EeWonLobbyCtl::mtext`.
    eegame hands out GUI texts it keeps per slot (`gui_texts`), as the original's borrowed `GetName()`.
  - Result: none of the logic modules listed in the census names `ee_won_gui` (chatobj, dirread, eexfer,
    modelbuf, modelobj, persistobj were the last). guistrobj did not move. The logic still reaches the GUI half
    through lobbytext, hostops, logicshell, ... (step 7's split).
  - Goldens: golden_modelobj's replay numbers its texts as recorded and leaves out the text deletions;
    golden_routerec compares the text objects as values (PORT_LEARNINGS "The lobby model's texts as values").
  - Census (ee_won_lobby): unsafe 673 -> 663, `#[repr(C)]` 52 -> 51, ptr casts 852 -> 837, C types 891 -> 880,
    test unsafe 109 -> 107; the other WON crates unchanged.
  - Steps 2 and 3 not started. The inventory for step 2:
    - The one blocking primitive is `wmobj::do_dialog` (a nested `message_loop` until `end_dialog`). It is
      reached through `dlglogic::do_dialog` (`Op::RunDialog`), gameprv's `WmCall::DoDialog` (the shell's
      `RunDialog` and the init failure dialog), gamewin's `MsgRunDialog` and the shell's message boxes.
    - The lobby's runs: logicshell's `dlg_do` / `dlg_reset_do` (LAN port, LAN name, LAN password, direct connect,
      create game, the account's credits and TOU, the init adapter: 10 sites), hostops' `ChooseSavedGame` (the
      file dialog), lobbydlg's connect dialog (`connect_run`), gameprv's `ee_won_lobby_do_dialog`.
    - Each caller continues synchronously with the result (and logicshell's read the inputs back from the dialog's
      boxes: `set_dialog_input` is how iced fills them). Proposed order: the input dialogs first (the logic takes
      a `DialogAnswer { accepted, inputs }` and its continuation; the WON GUI path answers the same way at its
      `EndDialog`), then the file dialog, the connect dialog, DialogLogic's status and OK/Cancel dialogs, the
      message boxes. `set_dialog_input` goes with the input dialogs, `EndDialog` with the last nested loop.
  - Checks (Windows): both builds; workspace tests (`--no-fail-fast`) pass but for `ee_net`'s
    `udp_lan_query_collect_datagrams_real_time_window` (failed in three workspace runs, passes alone; ee_net does
    not depend on the WON crates; p3-6a met it too), clippy `-D warnings` and rustfmt clean; census ratchet against
    origin/rust PASS; `gates.sh` GATES PASS (tour; ai-game time-cap, alive_computers [2, 3], classic_lua both;
    lan-game); `iced_compare --exercise won --all-switches --text-mask`: 31/33, host-lobby-help 2.35 and
    host-staging-ready 2.13, as on rust.
- 2026-12-11, `p3-5c` (P3-5 step 0's parity follow-ups; branch `p3-5c`, not merged):
  - **The help label.** The editor form's help label (control 0x10, `editor_widgets/help.rs`): drawn where and while
    the toolkit form shows it (its display mode, rectangle and text; white, `gU531934`, the tool tip's shadow), on
    the main editor, the sub-dialogs and the trigger tab. The iced pointer goes to the form
    (`UpdateMouseLocation`), so the form's mouse-over, 600 ms tool tip and `UpdateHelpString` work as in run A.
  - **The Players tab's pages switch the toolkit's page.** The iced page buttons now run `EESETab`'s `Check()`
    (`SelectPage`); before, the toolkit stayed on Player Page 1, so its hit test (and its help) found page 1's
    controls under every other page.
  - **Diplomacy buttons** draw blank until clicked (the toolkit sets their bitmaps on the click).
  - **Scroll bars.** The units, terrain type and terrain colour lists and the tech page's two lists draw the
    toolkit's window and bar (hidden while the lines fit; arrows, thumb drag and paging, wheel;
    `editor_widgets/scroll.rs`). The campaign description box draws its own wrapped lines from its bar's value and
    its bar while the lines overflow (`EeUiEditCall::ScrollBar`, `ScrollBarVisible`, `VisibleLineCount`,
    `direct::edit_lines`).
  - **The rotation button** turns left on a left click and right on a right click (`SKOP_ROTATION_STEP`), drawn
    straight or diagonal and turned as the toolkit's.
  - **Harness.** The editor exercise clicks the diplomacy pair (its sprite, and on iced its help label), the rotation
    button and the unit list's arrows. The iced tour has a new compare milestone, `editor-players-options-pair` (the
    pair clicked, its help label; iced-views row), not frozen (p3-0f's `--freeze --add-milestone` is not on rust),
    like `editor-players-ai-edited` and `editor-players-options-edited`.
  - p3-0 files touched (one-line additions): `bridge/campaign_editor.rs` (the host's `description_scroll`, the
    action's arm), `tools/iced_compare.py` (the milestone's two lines).
  - **The editor rows' frozen B (owner-approved 2026-12-11: "approve if no worse vs A").** After merging p3-0f,
    each editor row's non-text distance to frozen A was measured for the old frozen B and the tip:
    - first the tip was further from A on `editor` (0.59 -> 0.61), `editor-tech-tab` (0.28 -> 0.32) and
      `editor-players-options-edited` (0.86 -> 0.90). Causes: the iced pointer now reaches the toolkit form, so
      iclicks left the toolkit's mouse (and help label, and drawn cursor) where run A's never was; the map tab's
      combo boxes (a 16-pixel arrow, no bevel); the diplomacy pair drawn only once clicked, while the toolkit draws it
      once its state is set (checking Teams Locked sets every pair's).
    - fixed: the harness puts the toolkit's pointer back where run A's is after the editor's iclicks
      (`editor_pointer_back`: the fixture's last pointer, run A's tab click on the Players pages, the hide-UI box
      after its second click); the map tab's combo boxes are the toolkit's closed combo (`closed_combo`); a pair
      draws while the toolkit button has a copied bitmap; a list bar's thumb is placed down the toolkit slider's own
      track; the options page's labels, sliders and boxes and the grid's labels take the toolkit's places (labels
      14 high, boxes 24 apart from 190, labels 23 x 23).
    - then no row was further from A, and the rows whose drift failed were re-frozen in two commits with the
      `Owner-approved:` line and the table (non-text to A, old -> new): editor 0.5868 -> 0.4837, instructions
      0.3174 -> 0.2918, map 0.6294 -> 0.4503, players AI 0.9632 -> 0.4700, AI edited 0.8527 -> 0.4691, epoch list
      0.2785 -> 0.0244, options 0.9225 -> 0.1134, options edited 0.8581 -> 0.0684, page 2 1.3716 -> 0.5601,
      players tab 0.3961 -> 0.1623, tech 0.2848 -> 0.2452, terrain 1.1138 -> 1.0517, units 0.5770 -> 0.5179 (not
      re-frozen, drift within limits: elevation 0.3602 -> 0.2842, hidden UI 0.1951, the trigger tabs and the
      campaign editor unchanged).
    - `editor-players-options-pair` frozen as an addition (total 1.06%, non-text 0.18%).
- 2026-12-10, `p3-1` (P3-1 steps 1 and 2; branch `p3-1`, not merged):
  - **main_menu model-backed, the screen stack's root.** No form 12: `entry.rs` pushes the screen (`nav_push`), and
    `host_or_join` runs the main menu's Multiplayer over the formless host. The open event at the push
    (`bridge::menus::nav_opened`) keeps only its game calls (the editor and the WON lobby deleted); its copyright and
    build labels and its Ctrl+D / Ctrl+Shift+D media dump hot keys are the model's (`main_menu::{BUILD_LABEL,
    COPYRIGHT_LABEL, HOT_KEYS, hot_key_event}`; the key's release sends `MenuAction::MainGameEvent`). The menus
    golden's main-open lines are checked against the model in the replay (`Driver::main_menu_model`); the golden file
    is unchanged. `MenuHost::{show, set_label, add_hot_key}` are gone.
  - **single_player model-backed.** No form 6. Its player name box is the screen's model: `nav::Model` (an edit
    box's text by control) lives in the screen's stack entry; `menus_ffi::Form` without a form reads and writes it
    (`nav_edit_text`), so `save_player_name` and the random map's name check read the model; the open (SP_OPEN) fills
    it at the push.
  - **The screen stack grew** what the root needs:
    - a model-backed screen stays drawn under the modal dialog's box (`nav::covers`; the screens merge by depth,
      `nav::merge`), and only the top model-backed screen is drawn (they are full-screen);
    - the form row's music plays when a model-backed screen comes to the top (`nav::music`, the manager's
      StartMusic, which keeps a track already playing);
    - the fixture's `click` / `clickevent` / `screenevent` and EE-SIM's `click`, control search and top form reach a
      model-backed screen through its form's control table (`nav::control_event`: main menu 0..4 and 6, game tools
      1..4, single player 1..6). The event goes on the toolkit manager's event queue (`EE_SCREENS_OP_ADD_TRIGGER`),
      as a control's trigger did: EE-SIM has no iced pump, and the lobby's modal loops must run on the UI thread;
    - the UI thread's `CloseForm(NULL)` pops a model-backed top screen (`hud_views.rs`, one line).
  - Parity fix from p3-0f: Single Player keeps its focus colour while another button is hovered (`shows_focus`,
    a test and the `main_menu_multiplayer_hovered` snapshot golden).
  - Not done: campaign, custom_campaign, campaign_scenario + scenario_intro, file_picker + save_game, splash,
    modal_dialog, settings. The campaign's next obstacle: its opens are `SwitchToForm` / `OpenForm` posts that carry
    a form pointer (`ui_objects_ffi` 0x414 / 0x40d), which a model-backed form does not have; they need a nav path
    first, and its mouse-over description (`set_label_lines`, the control triggers) must become model state.
  - Checks (Windows, merged with rust 7aa612995; the editor exercise passes too):
    - both builds link; workspace clippy `-D warnings` and rustfmt clean; the census ratchet against origin/rust
      passes (ee_game: C types 3955 -> 3954, pointer casts 2744 -> 2743, untyped fns 1016 -> 1012, the rest
      unchanged);
    - `rust_build.py gate`: ee_game's whole suite passes; across the workspace (`--no-fail-fast`) every test passes
      but ee_render's `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` (on a machine running three
      lanes' games; no ee_render change here) and, in one run, ee_net's `udp_lan_query_collect_datagrams_real_time_window`
      (passed in the next);
    - `gates.sh`: GATES PASS (tour; ai-game time-cap, alive_computers [2, 3], classic_lua both; lan-game, whose
      `click 12 1` reaches the formless main menu);
    - EE-SIM (`tools/sim.py -- --seed 3 --ai 2 --game-seconds 120`): through the formless main and single player
      menus to the time cap;
    - `gates.sh --iced`: the ratchet fails on p3-0f's known items (the `editor-players-epoch-list` milestone, a
      `__file__` NameError in the same test); tour 7/8 and iced (rerun alone: the gate's own blank-glyph run met an
      overloaded machine's physics tick) all but two: `main-menu` (non-text 0.32%, text drift 0.33%: the help banner
      p3-0 met, and the Single Player focus colour p3-0f is re-freezing) and `editor-players-epoch-list` (no frozen
      reference); won 33/33. `single-player` 0.02 / 0.06 drift, `game-tools` 0.00 / 0.00, `settings-closed` (the
      main menu) 0.02 / 0.00, the four modal dialogs over the main menu 0.02 / 0.00.
- 2026-12-10, `p3-6c` (P3-6 step 2, part 1; branch `p3-6c`, not merged):
  - The primitive: `EeWonWm::begin_dialog` (ee_won_gui wmobj.rs) is `DoDialog` without its loop. The `EndDialog`
    that names the dialog keeps its result. After the event that ended it, the loop restores the previous dialog
    and runs the dialog's end (`run_ended_dialogs`, called after each `WmNextEvent`: where `DoDialog`'s loop
    stopped). `gamewin::begin_dialog` / `run_ended_dialogs` serve the game's manager. DialogLogic's `DoDialog` is
    split the same way (`enter_dialog` / `leave_dialog`, `begin_dialog`); `lobbyprv::dlg_begin`.
  - The answer: `lanview::DialogAnswer { accepted, inputs }`. The logic asks (`logicshell::ask_lan_name`,
    `ask_lan_port`, `ask_direct_connect`, `ask_create_game`) with a continuation, which is given one of:
    - iced WonDialogs' answer from its model (`lanview::answer_dialog`; `submit_lan_name`, `submit_lan_port`,
      `submit_direct_connect` answer);
    - or, when the lobby's own dialog was answered (a run with the switches off), what its controls hold
      (`lobbydlg::answer`).
  - Non-blocking now:
    - the LAN name dialog (`lan_name_answered`);
    - the LAN port dialog (`lan_port_answered`);
    - the direct connect dialog (`direct_answered` over `lobbyops::direct_address`; its DNS status wait is still
      DialogLogic's nested loop);
    - the create game dialog (`create_game_answered`, `answered_game`, `host_with`).
  - Removed:
    - 25 lobby ops that ran these dialogs or read their boxes. The other ops keep their numbers, because the goldens
      record them.
    - persistobj's `AddDirect` call (now a typed `add_direct`, one unsafe less).
  - Still run by a nested loop:
    - the LAN password dialog, inside LanLogic's join loop. Its caller chain is staging `join_game` -> `NetJoinGame` ->
      LanLogic `join_game`, which loops over a blocking reply wait;
    - the adapter dialog;
    - the file dialog (lobbyctl `change_game_type` -> hostops `ChooseSavedGame`);
    - the connect dialog (eeglue `run_connect`, inside the launch);
    - DialogLogic's status, OK/Cancel and Yes/No dialogs;
    - the message boxes;
    - the routing logic's dialogs (Internet only: add friend, password, create room, admin action, bad users,
      room; golden_routelogic records their runs);
    - the account's credits and terms of use.
    `set_dialog_input` stays for the routing add friend and password dialogs. `EndDialog`'s nested-loop path, the wait
    filter and `ModalPumpState` stay. Step 3 is not started.
  - Goldens (LAN-reachable code):
    - golden_lanobj's Control 1 and 2 now end where the dialog is asked, because a driver's world has no dialog
      (13 blocks);
    - golden_stagingobj's create dialog runs end the same way (20 blocks);
    - the continuations have their own tests over the golden's ops (lanobj_tests `the_lan_name_answer_*`,
      `the_lan_port_answer_*`), and lobbyops' `round_36_the_direct_connect_address` drives `direct_address`.
  - Census (ee_won_lobby): unsafe 663 -> 661; ptr casts 837 -> 825; C types 880 -> 876; untyped, int dispatch and
    raw pointer fns unchanged. ee_won_gui is unchanged. The ratchet passes against the merge base.
  - Checks (Windows, after merging origin/rust 53b1ccc50..):
    - both builds;
    - `rust_build.py gate` PASS (WON goldens included);
    - workspace clippy `-D warnings` and rustfmt clean;
    - `gates.sh` GATES PASS: tour; ai-game time-cap, alive_computers [2, 3], classic_lua both; lan-game.
  - `gates.sh --iced`:
    - won 33/33 against the references;
    - the ICED GATES FAIL comes from outside this lane: the reference ratchet test (`EXPECTED_MILESTONES` has
      `editor-players-epoch-list`, which is not frozen, and a `__file__` NameError in the branches test);
    - tour main-menu drift: non-text 0.32 (frozen 0.16), text 0.31;
    - the iced blank-glyph run's `hud-training-queue` schedule under load.
  - `iced_compare --exercise won --all-switches --text-mask` (run A draws the lobby's own dialogs, the create game
    dialog included; every LAN game of both runs passed): 30/33.
    - host-lobby-help 2.35 and host-staging-ready 2.13, as on rust;
    - joiner-lobby-open 2.89: run A's joiner showed the Internet init failure ("Unable to locate master servers")
      where B reached Login. That is a network-init timing difference, not a dialog.
- 2026-12-11, `p3-2b` (P3-2 step 3; branch `p3-2b`, not merged):
  - **random_map (form 26) is model-backed.** `screens::lobby_model::LobbyControls` holds what the toolkit's
    controls held and the lobby reads back (combo lines and selection, checks, label and edit texts, display
    modes, trigger events), the iced runtime's (`with_lobby`: a per-op mailbox lock, so the fixture's poll may read
    it). The lobby's host (`lobby_form_ffi::LobbyFormHost`, replacing the host on the toolkit `Form`) decodes the
    form's control ops into a typed `ControlOp` and applies it; the game's calls and the load screen's form 4 go on
    as before, so `lobby_form.rs` and its golden are unchanged. Fired triggers run after the call that fired them.
  - **Opening:** the session's `OpenForm(26)` posts the lobby's own open event (`EE_SCREENS_LE_OPEN_FORM`: swap);
    the single player server's `Push(26)` opens it at once (its player updates follow); both reset the model, push
    the screen and run the stored open event. The session's form-is-current fact, the lag status and
    `N_LOBBY_CURRENT` ask the screen stack; the loading screen's swap pops the screen.
  - **Fixture:** new commands `mselect` / `mcheck` / `mclick FORM CONTROL VALUE` (queued as the screen's action)
    and the model's `combo` / `check` lines in the toolkit's format (additive in `fixture/poll.rs`). The iced
    exercise's `check 26 216 0` and the lobby's `select` / `click` in ai_game, fixture_driver, fixture_game and
    scenario_game use them; `MODEL_BACKED` lists random_map.
  - **Old code deleted:** the toolkit-only lobby ops (`LE_TYPE_SELECT`, `LE_HAS_TRIGGER`, `LE_DIRTY`,
    `LE_OPACITY`, `LE_BLINKING`, `LE_EDIT_DELETE`, `LE_COMBO_DELETE_LINE`, `LE_NAME_COLOUR`, `LE_PLAYER_COLOUR`,
    `LE_BITMAP`, `LE_PING`, `LE_CHECK_LABEL`, the shared arms) and their `Cpp` shims.
  - **Known limits:** lobby chat (`N_CHAT`) still reads the toolkit form's chat list, which no longer exists (the
    lobby's chat is not modelled; single player has none).
  - Checks (Windows; the last on the merge with origin/rust 1bb786e5d: p3-1's main menu, single player, campaign
    and custom campaign under the lobby, p3-0f's reference gate fixes):
    - both builds link; workspace clippy `-D warnings` clean; rustfmt clean; the census ratchet against
      `origin/rust` passes (one host with a typed op: no new integer dispatcher);
    - `cargo test -p ee_game --lib`: 1698 pass;
    - `gates.sh`: GATES PASS (tour; ai-game time-cap, `alive_computers [2, 3]`, classic_lua both, units
      `[5, 28, 28]`; LAN game). On earlier merges: the first run failed the ai-game with the player type combos
      empty (the server's push had been posted, so its player updates found no current lobby; fixed: the push
      opens at once), and one LAN game failed once in the WON lobby's game list (no form 26) and passed alone;
    - `iced_compare --reference --exercise iced`: 59 milestones pass, random-map-setup (non-text 0.06%, drift
      0.00 / 0.08) and random-map-combo-open (0.10%, 0.00 / 0.08) at their frozen values, main-menu, splash, the
      civ screens and game-tools too. Failing: ten editor milestones (drift from frozen B 0.11-0.30%; no screen of
      this lane). With the machine at 100% CPU, earlier runs failed on frame timing (a blank capture, HUD halts,
      post-game) before this clean run;
    - the harness selftest's fixture and slot parts pass.
- 2026-12-11, `p3-1` (merged origin/rust 855f0a938; P3-1 step 3):
  - **The merge with P3-2's screen stack.** Both lanes' behaviour kept: P3-2's deactivate / activate of the toolkit's
    top form, the civilization builder's close and model; p3-1's main menu root, screen models, drawn screens under
    the dialog forms and control tables. One music rule, P3-2's `play_row_music`: the main menu's, single player's and
    campaign's rows added; it plays at a push, at a pop to a model-backed screen and when a toolkit form over one
    closes (the pump). `MODEL_BACKED` has all six.
  - **SwitchToForm / OpenForm of a model-backed screen** (`ui_objects_ffi` `EE_SCREENS_OP_SWITCH` / `_OPEN_FORM`) post
    UI thread messages 0x450 / 0x451 carrying the screen's form id, not a form pointer; the UI thread runs them as
    0x414 / 0x40d did (paused, under the UI's and the read locks) through `EE_SCREENS_UI_OP_SCREEN_PUSH` / `_SWAP`,
    which take the screens' push and swap to the screen stack.
  - **campaign model-backed** (form 8). Its open (PC_OPEN at the push) loads the campaigns' descriptions into the
    menus' state; the screen shows `menus::campaign_description` for the hovered campaign. The mouse-over event
    (0x0805), its triggers on the buttons and the description label's lines are gone, with `MenuHost::{set_trigger,
    entity_index, set_label_lines}`; the campaign golden's trigger and label lines are checked against the model
    (`Driver::campaign_triggers`, `campaign_mouse_over`). Buttons are form 8's controls 3..5 and 7..9.
  - `nav::covers`: the dialog forms (2, 15..18, 22, 27..29, 34, 36..38) and the modal box leave a model-backed screen
    drawn, as the toolkit kept the form under them visible (the custom campaign dialog over the campaign picker).
  - Checks (Windows; the machine at 100% from other lanes): both builds link; clippy `-D warnings` and rustfmt clean;
    the census ratchet passes; ee_game's 1,687 tests pass (the menus and campaign goldens included). The merge tip:
    `gates.sh` tour and ai-game PASS, its LAN game failed with the joiner's list unselected (the load failure
    p3-5a met) and passed alone. The iced exercise (1226 x 768) reaches every menu milestone, civ-builder and
    civ-choice, and the campaign screens with the toolkit's stacks (`12 6 8`, `12 6 8 34` with Campaign drawn under
    the dialog, `12 6 8 33`), but each run then failed one of the harness's load checks in game (the PT drift at a
    halt); the reference compare's runs failed on frame timing (a blank main menu after the startup's video mode
    change once, p3-5b's `editor-players-options-edited` "no new frame presented" once) before reaching the campaign
    milestones. The campaign's reference compare is still to run on a quieter machine.
  - **The blank main menu (coordinator's Q2).** The hypothesis that a model-backed root only redraws when something
    marks it dirty does not match the code: the graphics thread renders and presents on every pass whatever is
    dirty (`rts/graphics.rs` `main_pass` -> `render` -> `iced_ui::draw_frame` -> `raster_show`), and the iced
    overlay draws every frame. The failing run's log had one present at 1024 x 768 after the push and no
    `iced: layers` line at all: either the graphics thread stopped rendering or the pump never published the
    stack. Five runs at the same configuration (two tours, three iced starts) did not reproduce it. Added: the pump
    logs each published stack (`iced: stack [...] published`), the UI thread's half beside the graphics thread's
    `iced: layers`, so the next occurrence names the side that stalled. No frame request was added: there is no
    on-demand frame to request.
  - The campaign reference compare (iced exercise, `--reference`, one session, its first try ran through):
    campaign-picker 1.25% (non-text 0.04%), drift 0.00 / 0.08; custom-campaign 1.75% (0.05%), 0.00 / 0.08;
    campaign-scenario 2.32% (0.09%, its frozen text-only exception), 0.00 / 0.08; single-player, game-tools, the
    modal dialogs, civ-* pass. Failing: main-menu (the banner and focus re-freeze, p3-0f) and the editor rows
    (p3-5b's merged editor changes drift from their frozen B; three new editor milestones have no reference yet).
  - On the final tip: both builds link; `gates.sh` GATES PASS (tour; ai-game time-cap, alive_computers [2, 3],
    classic_lua both; lan-game); EE-SIM `--campaign roman` through the formless main menu, single player and
    campaign screens to the scenario's time cap.
- 2026-12-11, `p3-1` (P3-1 step 4: custom_campaign):
  - **custom_campaign model-backed** (form 34). Its list's lines and selection, its description label and the event
    hung on the list's selection change are the screen's model (`nav::Model`), reached by the form's id through the
    formless host's typed control calls (`menus_ffi::ControlCall`: the form list ops, the list's lines, the label's
    text and lines, the trigger). A selection that changes fires the list's event as the toolkit list did (queued for
    the UI thread); a button's trigger is the iced screen's own press. The dialog's open runs at the push (opened by
    SwitchToForm through the screen stack); the iced dialog shows the description label (the campaign's description
    or its load error, `EE_SCREENS_TEXT_FORM_LABEL`). The custom campaign golden is unchanged.
  - The screen stack: a dialog-sized model-backed screen leaves the screens under it drawn (the campaign screen under
    the dialog); OpenForm over a model-backed top screen swaps it out (`EE_SCREENS_UI_OP_SWAP`).
  - Checks: both builds link; clippy `-D warnings` and rustfmt clean; the census ratchet passes (the first draft's
    op-coded helpers and pointer cast became typed calls and `ptr::without_provenance_mut`); ee_game's 1,689 tests
    pass; the reference compare (iced, one session, first try): custom-campaign 1.75% (non-text 0.05%), drift
    0.00 / 0.08, with campaign-picker, campaign-scenario, single-player, game-tools, the modal dialogs and civ-* as
    before; main-menu still awaits p3-0f's re-freeze.
  - `gates.sh` on the step 4 tip (merged with rust after step 3): tour and ai-game PASS (alive_computers [2, 3],
    classic_lua both); the LAN game failed with the joiner's list showing the host's game unselected (the second
    time on this branch; the failure p3-5a met on a loaded machine) and passed alone.
- 2026-12-11, `p3-6d` (P3-6 step 2, part 2; branch `p3-6d`, not merged):
  - The primitives: DialogLogic's loopless halves over p3-6c's `begin_dialog`: `begin_op_with_status` (RunOpWithStatus),
    `begin_error` (ShowError), `begin_ok_cancel` (ShowOkCancel / ShowYesNo). Above them `lobbyops::begin_with_status_rows`,
    `begin_message_box`, `begin_yes_no`, `begin_lan_connect`, `begin_lan_recv_reply`, `begin_st_join_op_run`.
  - Non-blocking now (LAN-reachable):
    - the LAN join: a state machine over its waits (`lanobj.rs` `JoinState` / `JoinWait` / `JoinEnd`, `join_resume`):
      the password dialog (`logicshell::ask_lan_password`), the connect and the reply status waits, the wrong
      password and other subnet boxes. `NetJoinGame` returns 2 while pending;
    - the staging join: pending over the network join and its own reply wait (`StJoinOpRun`), the list's game held
      (`net_join_finished`, `join_op_ended`); its refusal box (`GameShowStatus`) shown, not waited for;
    - the leave question (`leave_game_then`): the leave and logout buttons, host, host with a preset, join;
    - the file dialog (lobbyctl `choose_saved_game`, `saved_game_chosen`);
    - every `MessageBox` / `MessageBoxRows` op of the staging and LAN logics: shown, not waited for.
  - A test's object or a driver's world answers each wait at once through its host op (`LanPasswordDialogRun`,
    `LanConnect`, `LanRecvReplyTake`, `StJoinOpRun`, `YesNo`, `ChooseSavedGame`), so golden_lanobj, golden_stagingobj
    and golden_lobbyctl are unchanged: no golden was truncated or re-recorded. Lobby ops 420 and 421 (the old password
    run) are gone; `LanPingGame` keeps 422.
  - Still run by a nested loop:
    - the connect dialog (eeglue `run_connect`): it runs after `LobbyRun` has returned, in `run_loop`, with no outer
      loop to return to. It goes with step 3 (the lobby driver), when `run_loop` becomes a state of the pump;
    - DialogLogic's status waits elsewhere: the certificate refresh (peer auth), the direct connect's DNS
      (`direct_address`), `RunWaitOp` (the Internet ping wait), the routing logic's;
    - Yes/No outside the staging leave: `leave_game`'s outside callers (the glue's LeaveGame, routing), the host
      warnings and the ping warning (Internet only), the file dialog's delete question, gameprv's `ShowYesNo`;
    - the glue's boxes (gluesplit `message_box`, the start game error), `LobbyDoErrorDialog`, the init failure
      dialog, the adapter dialog, the account's credits and TOU, the routing logic's dialogs (Internet only).
    `set_dialog_input` stays (routing add friend and password); `EndDialog`'s loop path, the wait filter and
    `ModalPumpState` stay. Step 3 is not started.
  - Census (ee_won_lobby, against origin/rust 855f0a938): raw pointer fns 304 -> 302, ptr casts 825 -> 822, C types
    876 -> 874; unsafe (661), untyped and int dispatch unchanged. The ratchet passes.
  - Checks (Windows), before and again after merging origin/rust ed19a9168 (p3-1; no WON crate change):
    - both builds;
    - workspace tests `--no-fail-fast`: all pass but the known flakes (ee_render
      `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` both times; ee_net
      `udp_lan_query_collect_datagrams_real_time_window` the first time); clippy `-D warnings` and rustfmt clean;
    - `gates.sh` GATES PASS both times: tour; ai-game time-cap, alive_computers [2, 3], classic_lua both; lan-game;
    - `lan_game.py --password-join` PASS (the iced join: the wrong password's box, the join ended, the right one);
    - `iced_compare --reference --exercise won` (`gates.sh --iced`'s won part): COMPARE PASS, 33/33 against the frozen
      references both times (host-staging-ready 2.13% non-text as on rust).
  - Round 2 (the coordinator's review, then the rest of the list):
    - The loopless status wait's AsyncOp is a `WonObj` (ee_won_net rc.rs, the typed handle of a WON RefCount object),
      not an `isize` renamed `wait_op`. It is an address underneath: keying it by id needs the AsyncOps in a handle
      table (`ee_won_core::handles::Handle<AsyncOp>`), that is the network ops' own move off C++-layout RefCounts.
    - Asked now: the staging logic's firewall warnings before hosting and the join-anyway question for an unpinged
      Internet game (`yes_then`; the host goes on in `host_warned` with a `HostRequest`, the join in `join_verified`
      with the list's game held by `ListGameHold`); the file dialog's delete question (`gameprv::ask_file_delete`;
      the press counts as handled while it is up); the network adapter dialog (`logicshell::ask_adapter`; logic
      ops 289 and 290 gone, `ServerAddAddress` keeps 291).
    - Shown, not waited for: the glue's message box (the start game error), `LobbyDoErrorDialog` (the LAN listen's
      errors, the routing logic's join group error). Each comes last before its caller fails.
    - Not changed, and why:
      - `leave_game`'s outside callers: the glue's `LeaveGame` passes no confirmation (no question); the only
        callers that ask are the routing logic's (Internet: its leave before joining another game or room).
      - The init failure dialog: lobbyrun's `Run` runs it in place of the lobby's message loop (it is the loop),
        as the connect dialog runs after `LobbyRun`: both go with step 3.
      - AccountLogic's out-of-date question and invalid CD key box, the account's credits and TOU, the ping wait
        (`RunWaitOp`), the certificate refresh and the direct connect's DNS status waits, and the routing logic's.
    - Goldens unchanged (a driver's world still answers `YesNo`, `FileAskDelete`, `AdapterDialog`, `SetAdapter`).
    - Checks after merging origin/rust 6b3838013 (p3-1 step 3, p3-0f): both builds; clippy `-D warnings` and rustfmt
      clean; the census ratchet PASS; `gates.sh` GATES PASS (tour; ai-game time-cap, alive_computers [2, 3],
      classic_lua both; lan-game); `iced_compare --reference --exercise won` COMPARE PASS, 33/33; workspace tests all
      pass but ee_won_net `golden_asyncop` (its "wait time below an hour+1" line, a wall-clock check; passes alone;
      no ee_won_net change here). Round 1's tip after the ed19a9168 merge: the gates' tour met a blank frame once
      (view-moved) and passed alone.
- 2026-12-11, `p3-2c` step 1 (branch `p3-2c`, not merged):
  - **The multiplayer lobby's chat deleted, not modelled.** Form 26 never opens in multiplayer: the session opens it
    only when `!multiplayer` (OPEN_FORM on the connection response, PUSH_FORM on the player joined), and a LAN
    game's screen stacks are MainMenu, WonInternet, LanLobby (+ WonDialogs), WonStaging, Splash, Hud on both ends
    (`lan_game.py`, PASS). The lobby's chat line (`EEMChat`) was sent only by the lobby's chat box, wired by the
    multiplayer activation; EE-SIM, the scenario and saved-game lobbies are single player. Gone: the action
    `EEAAddChatMessage` (kind 1), its net fields (lobby current, chat scroll, append, to end), the host's chat
    box ops (`N_CHAT`, `_APPEND`, `_BAR`, `_MAX`, `_CURRENT`, `_START_LINE`), `WACT_POST_CHAT`'s action; the game
    actions' golden lost its 12 chat cases and the records' chat flag column (no other case used them).
- 2026-12-11, `p3-2c` step 2 (settings) and the multiplayer lobby's chat box (branch `p3-2c`, not merged):
  - **settings (form 5) is model-backed.** `screens::settings_model::SettingsControls` (the iced runtime's,
    `with_settings`) is made from the table rows the first time the form opens (`dbuicontrols` kinds, visibility,
    start checks, slider ranges and `dbuicontrolevents`, read by UiDb; the port's controls from `ui_manager.rs`), and
    behaves as the toolkit's setters did (check boxes fire, radios uncheck their adjacent checked neighbour and fire,
    sliders clamp and fire on a change, combo picks fire; the events run after the call with their control as the
    entity). The formless host is the settings screen's (`settings_form_ffi`); `settings_form.rs` and its golden are
    unchanged. The open event (main menu or game) is the model's; `nav_push` runs a screen's open event before its
    row's music, as the toolkit did. Fixture: the model's combos, checks and slider values (`range` lines) and
    `mselect` / `mcheck` / `mclick` / `mrange`. `MODEL_BACKED` lists settings.
  - **Old code deleted:** the toolkit arms of the ops only settings used (`RANGE`, `SET_RANGE`, `LIST_SELECT`,
    `ENTITY_ID`, `RELEASE_MOUSE`, `SLIDER_LABEL`, `TEXT_MUSIC_FILE`, `TEXT_LIST_APPEND`) and their shims (the slider
    change event's maker, its range trigger and its string).
  - **The multiplayer lobby's chat box deleted** (`LE_CHAT`, `LE_CHAT_FOCUS`, the chat prefix, `tp_le_chat`,
    `TEXT_LE_CHAT`, `t::CHAT`'s body, `WACT_POST_CHAT`); the lobby golden lost its 56 chat and 27 focus cases (their
    header deltas carried into the next case) and the multiplayer activations' chat trigger, focus event and tab stop.
    **Kept:** `ACTIVATE_SERVER` / `ACTIVATE_CLIENT`, the ping start and the WON room leave (the golden's later cases
    depend on the state those activations set; dropping them fails the replay), and the ready, ping and lag columns
    (the single player lobby runs the same lines).
  - The multiplayer activations carry a comment (unreachable, kept for `golden_lobby_form`; P3-7 deletes them).
  - **EE-SIM's lobby driver** (`p3-2c-sim`, merged into rust as 3e7664e1e and into this branch): `sim_host` reads and
    drives the lobby's model while form 26 tops the screen stack (p3-2b had left it on the toolkit's combos).
  - Checks (Windows, merged with origin/rust efedbc6db):
    - both builds link; workspace clippy `-D warnings` and rustfmt clean; the census ratchet against `origin/rust`
      passes;
    - `cargo test -p ee_game -p ee_sim --lib`: 1708 (with one upstream test moved to the pause menu as its toolkit
      form) and 2696 pass;
    - EE-SIM oracle seed 2: plays to the time cap; report-2.json equals the reference in all 6,200 fields but the
      wall-clock ones, the trace in every line but the AI timing lines and the AI folder hash (data/ai changed after
      the reference); `effects` seed 2: PASS (3 digests equal to golden_cpp_effects.txt);
    - `gates.sh`: GATES PASS (tour; ai-game time-cap, `alive_computers [2, 3]`, classic_lua both, units
      `[5, 28, 28]`; LAN game);
    - `iced_compare --reference --exercise iced`: 59 pass, settings-video / audio / interface / in-game,
      random-map-setup and -combo-open, campaign-scenario and chat-log among them; the ten editor rows fail (drift
      from frozen B, p3-5c's). An earlier run's chat-log capture was stale (the fixture reported form 29 while the
      window still showed the chat input) under load; it did not recur in the two runs after;
    - the harness selftest's fixture and slot parts pass.
- 2026-12-11, `p3-6e` (P3-6 step 3, the lobby driver; branch `p3-6e`, not merged):
  - The WON lobby is ticked from the game's pump: `EeWonWm::begin_loop` / `gamewin::drive` (ee_won_gui),
    `lobbyrun::begin_game_run`, eeglue's `drive_run` / `run_ended` / `launch`, `iced_ui::drive_lobby` from
    `window_pump::pump`. No nested loop runs the lobby, its launch's connect dialog or its init failure dialog.
  - iced is pumped by the normal frame while the lobby runs; the platform wait's filter pumps only inside a nested
    loop that is left (a deeper WonDialogs dialog's).
  - `HostRequest`'s game type is `staging::LobbyGameType`.
  - Not deleted, still called: `set_dialog_input` (the routing logic's add friend and password dialogs), `EndDialog`'s
    loop path, the wait filter (`install_lobby_filter`) and `ModalPumpState`: the remaining nested loops (the ping
    wait, the certificate refresh, the DNS status, AccountLogic's question and box, credits, TOU, the routing
    logic's dialogs) still run them.
  - Checks (Windows, after merging origin/rust 7fa6b0aad, p3-2b): both builds; clippy `-D warnings` and rustfmt clean;
    the census ratchet PASS (no unsafe, raw pointer or C type added); `gates.sh` GATES PASS (tour; ai-game time-cap,
    alive_computers [2, 3], classic_lua both; lan-game); `lan_game.py --password-join` PASS;
    `iced_compare --reference --exercise won` COMPARE PASS, 33/33; workspace tests all pass but ee_render's
    `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` (the known GPU flake; in the full run the ee_render
    test binary aborted under load, STATUS_STACK_BUFFER_OVERRUN; alone it fails only that test). New tests:
    ee_won_gui `a_driven_loop_ends_at_its_exit_with_the_result_and_its_reference`, ee_game
    `the_driven_pass_is_the_pump_at_its_dialog_depth`.
  - Item 3 (the still-nested leftovers) not started this round.
- 2026-12-11, `p3-6f` (P3-6 step 3's leftovers, part 1; branch `p3-6f`, not merged):
  - Asked or shown now: AccountLogic's invalid CD key box (shown), the credits dialog
    (`logicshell::show_credits`), the ping wait before joining an unpinged Internet game (`wait_ping` over
    `lobbyops::begin_run_wait_op`), the certificate refresh of a direct-connect game with the CD key check (made
    current by the staging logic before the host or join: `begin_refresh_certificate`; the network logic's in-game
    refresh only checks it), the direct connect address's DNS wait (`begin_direct_address`).
  - Goldens unchanged (a driver's world still answers `ShowCredits`, `RunWaitOp`, `LanRefreshCertificate`).
  - Still nested in the game: AccountLogic's out-of-date question, terms of use and its status waits (GetCert,
    CreateAccount, UpdateAccount, the lost password and user name, the account query: netlogicops' `RunWithStatusRes`
    composites), the routing logic's dialogs and its status waits (`R::RunWithStatus`, `R::YesNo`, `R::MessageBox`,
    add friend, password, create room, admin action, bad users), `leave_game`'s confirming callers (the routing
    logic's). These keep `set_dialog_input`, `EndDialog`'s loop path, the wait filter and `ModalPumpState`.
  - Checks (Windows, after merging origin/rust at e095d5d58): both builds; clippy `-D warnings` and rustfmt
    clean; the census ratchet PASS against the merge base e095d5d58 (against the moved origin/rust it shows ee_game's
    counts, rust's own removals since, and this branch's 3 C types, which `host_out` then took back); `gates.sh`: tour
    PASS, ai-game time-cap alive_computers [2, 3] classic_lua both, lan-game FAIL once (the joiner's one Join click
    landed before the game was joinable: nothing started; the harness's password path retries for this, the plain
    path does not) and PASS alone; `lan_game.py --password-join` PASS; `iced_compare --reference --exercise won`
    COMPARE PASS, 33/33; workspace tests all pass.
- 2026-12-11, `p3-1`: **the LAN game failing in the gate, then passing alone** (for the flaky-test work; each with its
  log line, the joiner's lobby state as the failure printed it: one game listed, none selected):
  - p3-1 merge tip a4d1b558b, `build/gates/lan_open.log`:
    `RESULT FAIL lan-game error: [joiner] timeout waiting for the joined game; the lobby state:` ... `wonlist 0 items
    1 sel -1`; alone: `RESULT PASS lan-game PT host=3448 joiner=3452`.
  - p3-1 step 4 tip 86878b09a (merged with rust), `build/gates/lan_open.log`: the same line and state; alone:
    `RESULT PASS lan-game PT host=3053 joiner=3052`.
  - (p3-5a's on its branch, its log entry above: "the joiner's list showing the host's game unselected".)
- 2026-12-11, `p3-1`: the screen stack's requests typed. A model-backed screen's `SwitchToForm` / `OpenForm` queue a
  `nav::ScreenRequest` (`SwitchTo(ScreenId)` / `Open(ScreenId)`) on the screen stack, and the UI thread's message
  0x450 (`EE_SCREENS_UI_MSG_SCREEN_REQUEST`) carries nothing: the UI thread takes the oldest request and runs it as
  0x414 / 0x40d ran theirs. No form id sits in a message's pointer slot (`ptr::without_provenance_mut` is gone).
- 2026-12-11, `p3-1b` (P3-1 step 5a: campaign_scenario; branch `p3-1b`, not merged; step 0 is p3-1's 1c213507e,
  merged here):
  - **campaign_scenario model-backed** (form 33). No form 33: its scenario list, its difficulty combo box (lines,
    selection, the event the open hangs on it), its controls' display modes and its map backdrop are the screen's
    model (`nav::Model`). The scenario screens' host names the form apart from the op's arguments, so it maps the ops
    whose first argument is the control (`SHOW`, `COMBO_CLEAR`, `COMBO_SELECT`, `TEXT_COMBO_APPEND`, the backdrop's
    `REMOVE_BACKGROUND`) to typed `menus_ffi::ControlCall`s for a model-backed form; the list ops (form id first) go
    through the formless host as in step 4. A combo box's selection fires its event even when unchanged
    (`UIComboBox::SetCurrentSelection`). The open (`CS_OPEN`) runs at the push; the row's music; Start and Back are
    form 33's controls 7 and 8 (`campaign_scenario::control_event`). The scenario screens golden is unchanged.
  - **The backdrop.** `GAME_CS_MAP_BACKDROP` on a model-backed form finds the campaign's map as the toolkit's map
    background found its file (the saved game's resources, else the startup path: `tk_direct::map_picture`, the
    same scratch spec) and puts the decoded picture into the model; the snapshot reads it there
    (`game_calls::campaign_backdrop` is the one finder for both).
  - **The campaign's manager** (`EECampaignFormManager`: the campaign, its name, description, scenario, checksum)
    hung on form 33's manager slot. With no form every `ee_campaign_form_manager()` made a new, empty one (the first
    reference compare's run met "The file couldn't be opened. Campaigns\.ssa"). It is set before the screen opens and
    read after it closes (the campaign's load), so the screens' runtime owns it: `form_managers::CampaignManager`, a
    typed owner over the crate's `gamecpp::OwnedPtr`, made on first use (`iced_ui::campaign_form_manager`) and
    deleted with the UI manager (`ee_screens_ui_manager_fields_drop`), as the form that held it was. It stays the
    game's record: its readers (es_direct, ui15a_direct, campaign.rs) take it by pointer at 15 sites with its
    `EECampaign` and wide strings, too wide a change for this step. Gone: the form-kind delete's campaign arm and the
    campaign's form lookup (`EeCampaignCpp::SelectForm`). (A first version kept its address in a `usize`, never
    freed; the coordinator's review replaced it.)
  - EE-SIM: `--campaign` reads and selects form 33's list on the model (`iced_ui::nav_list` / `nav_list_select` by
    `ScreenId`); `MODEL_BACKED` has `campaign_scenario`.
  - Census (ee_game, against origin/rust 3fb6801c0): unsafe blocks 1956 -> 1955, unsafe fns 397 -> 396, unsafe
    total 2366 -> 2364, extern "C" blocks 19 -> 18, C types 3922 -> 3921; untyped and int-dispatch fns unchanged (a
    first draft's op-coded helpers became the host's own mapping). The ratchet passes.
  - Checks (Windows; the final tip, merged with rust 3fb6801c0, with the typed manager):
    - both builds link; workspace clippy `-D warnings` and rustfmt clean; ee_game's 1,701 tests pass;
    - `gates.sh` GATES PASS: tour; ai-game time-cap, alive_computers [2, 3], classic_lua both, units [5, 28, 28];
      lan-game;
    - earlier, on the tip merged with 91b676eae, `gates.sh` GATES PASS: tour; ai-game time-cap, alive_computers [2, 3], classic_lua both, units [5, 28, 27];
      lan-game (also on the tip merged with a7c598447). Earlier on the 5a tip (before the manager fix) the LAN game
      failed once in the gate with the known state (`RESULT FAIL lan-game error: [joiner] timeout waiting for the joined
      game`, `wonlist 0 items 1 sel -1`) and passed alone (`RESULT PASS lan-game PT host=3350 joiner=3346`);
    - `iced_compare --reference --exercise iced` (the 5a tip with the manager fix, merged with 0283e1d21):
      campaign-scenario 2.32% (non-text 0.09%), drift 0.00 / 0.08 (its frozen values); scenario-intro 5.10 / 0.52,
      -hints 2.75 / 0.52, -history 9.22 / 0.52, -map 0.53 / 0.53, all PASS; campaign-picker 1.25 / 0.04, custom-campaign
      1.75 / 0.05, single-player 1.35 / 0.05, main-menu 1.89 / 0.32 PASS. The run's FAIL is the editor rows' drift from
      frozen B (non-text 0.11-0.30% > 0.10%: editor, editor-instructions-tab, -map-tab, -players-ai,
      -players-epoch-list, -players-options, -players-page2, -players-tab, -tech-tab, -units-tab), as on p3-1's runs
      (P3-5's merged editor changes);
    - EE-SIM `--campaign roman --game-seconds 120` (the tip merged with a7c598447): "UI campaign roman scenario 0 of 1:
      Soldiers for Rome", through the formless menus and screens into the scenario, `SIM time-cap: PT 3206 game s 120`.
  - Not done: step 5b, scenario_intro (form 19). Its obstacles: the in-game intro (`ui_helpers::display_scenario_intro`
    finds form 19 by pointer and returns when there is none, then opens it by pointer), the intro's own form manager
    (`EEUISCIFormManager`, hung on form 19 like the campaign's: `sci_calls.rs`), the UI thread's 0x407 (the current
    form compared with form 19's pointer), its close event's work at the screen stack's pop, and the backdrop
    (`GAME_SI_MAP_BACKDROP` compares the current backdrop's file).
- 2026-12-11, `p3-6g` (P3-6 step 3's leftovers, part 2; branch `p3-6g`, not merged):
  - Step 0, the LAN game's join race (harness; its own commit 8c8e73ebc): the plain join's single Join click could land
    while the iced Join was disabled (the host's game listed, not yet joinable). The fixture reports the iced LAN
    lobby's `iced_lan selected <0|1> joinable <0|1>` (the screen after its last frame); `lan_game.py` selects the first
    game, waits until it is selected and joinable, then clicks Join once. The password path's retry loop is replaced
    by the same wait.
  - AccountLogic's flows as continuations (in the game; a driver's world answers the old ops at once, so
    golden_logics is unchanged):
    - asked: the out-of-date question (`lobbyops::begin_yes_no`; its OK exits the lobby), the terms of use
      (`logicshell::ask_tou`; the login and create account flows go on in `login_accepted` /
      `create_account_accepted`; the Internet screen's Terms of Use button asks it too);
    - begun behind the status box (`lobbyops::begin_with_status_mode`, the box's mode as the composites ran it):
      GetCert, CreateAccount, UpdateAccount, the account query, the lost password and user name e-mails. The op is a
      `HeldOp`, the login and create account events past their delivery are `HeldEvent`s; each continuation finds
      the AccountLogic again (`lobbyprv::account`).
    - Removed: netlogicops' composites of these ops (and ShowCredits', dead since p3-6f), the ops only they used
      (`YesNoRes` 200, `CreditsLCall`..`TouDo` 202..205, `RunWithStatusRes` 209; the later ops keep their numbers,
      pinned by a test) and one unsafe transmute.
  - Still nested in the game: the routing logic's dialogs and status waits (`R::RunWithStatus`, `R::YesNo`,
    `R::MessageBox`, add friend, password, create room, admin action, bad users) and `leave_game`'s confirming
    callers (the routing logic's). These keep `set_dialog_input`, `EndDialog`'s loop path, the wait filter and
    `ModalPumpState`.
  - Census (ee_won_lobby, against origin/rust): unsafe blocks 580 -> 579, unsafe total 661 -> 660; the crust counts
    unchanged (a first draft's `begin_account_wait(op: isize, ..)` counted as an integer dispatcher: the op is a
    typed `HeldOp` now). The ratchet passes.
  - Checks (Windows): both builds on the final tip (after merging origin/rust efedbc6db); `rust_build.py gate` PASS
    (7,630 tests, workspace clippy `-D warnings`, rustfmt) on the tip before that merge, which brought no WON or
    harness change; `gates.sh` GATES PASS on both tips (tour; ai-game time-cap, alive_computers [2, 3], classic_lua
    both, units [5, 28, 28]; lan-game, its joiner logging "the selected game is joinable"); `lan_game.py
    --password-join` PASS (alone, and inside the won compare); `iced_compare --reference --exercise won` COMPARE PASS,
    33/33 (host-internet-tou 0.68%, asked through `ask_tou` now); the harness selftest's fixture and slot parts pass
    (its probe part fails as on rust). EE-SIM's oracle was not run: this lane changes no screen or path EE-SIM drives.
  - Step 5b followed on this branch (the entry below).
- 2026-12-11, `p3-1b` (P3-1 step 5b: scenario_intro):
  - **scenario_intro model-backed** (form 19). No form 19: its title and text labels (their text, line count and
    first shown line), its backgrounds' visibility (the text panel 0x49, 0x81), its buttons' group, its tab stop, its
    display modes and its map backdrop are the screen's model, through the scenario screens' host's typed
    `ControlCall`s (`BackgroundVisible`, `GroupEnabled`, `TabStop`, `LabelClear`, `LabelLineCount`,
    `LabelStartLine`; the title's `TEXT_LABEL` as `SetLabel`). The backdrop keeps its file: `GAME_SI_MAP_BACKDROP`
    keeps a backdrop of the same file and otherwise replaces it (`game_calls::intro_map_file` is the one finder). A
    label's line count is its text's lines (the toolkit counted wrapped lines; only the in-game briefing's scroll to
    its end read it, and the iced screen scrolls its own). The open (`SI_OPEN`) runs at the push, the close
    (`SI_CLOSE`: the blinking and sound stopped, the backdrop dropped) at the screen stack's pop, a swap's included.
    Buttons are form 19's controls 0..6 (`scenario_intro::control_event`). The scenario screens golden is unchanged.
  - **Its manager** (`EEUISCIFormManager`: the media, files and flags) hung on form 19 like the campaign's:
    `form_managers::SciManager`, the same typed owner over `gamecpp::OwnedPtr`, made on first use
    (`iced_ui::sci_form_manager`) and deleted with the UI manager (`drop_form_managers`). `sci_calls::get` asks it
    (`Cpp::sci_manager`); `sci_form`, `sci_form_manager`, `sci_form_set_manager`, `sci_new` and the form-kind delete's
    intro arm are gone.
  - **The in-game intro** (`ui_helpers::display_scenario_intro`) opens the intro by its form id over the screen stack
    (`uh_open_form` / `uh_switch_to_form` / `uh_current_form_is`, through the screens' `OPEN_FORM` / `SWITCH` /
    `CURRENT_FORM_IS`); there is always an intro to open, so its "no form" return is gone (`uh_form` gone).
  - **0x407** asks whether the top screen of all is the lobby's, the single player load screen's or the intro's form
    by id (`EE_SCREENS_UI_OP_CURRENT_FORM_IS`), not by comparing form pointers. `golden_ui_thread.txt` is unchanged:
    the replay turns each 0x407 line's recorded `CURRENT_FORM` and `FORM_BY_ID` compares into the
    `CURRENT_FORM_IS` answers they made (`current_form_compares`).
  - EE-SIM's `si_start` click reaches the model-backed intro by its control table; `MODEL_BACKED` has
    `scenario_intro`.
  - Census (ee_game, the ratchet against origin/rust 93f7fffc1 passes): unsafe blocks and fns down by one each
    (`sci_free` folded into `SciManager`'s delete), the rest unchanged.
  - Checks (Windows; merged with rust 93f7fffc1):
    - both builds link; workspace clippy `-D warnings` and rustfmt clean;
    - `iced_compare --reference --exercise iced`: scenario-intro 5.10% (non-text 0.52%), drift 0.00 / 0.08;
      -hints 2.75 / 0.52, 0.00 / 0.08; -history 9.22 / 0.52, 0.03 / 0.05; -map 0.53 / 0.53, 0.00 / 0.08, all at
      their frozen values; campaign-scenario 2.32 / 0.09, campaign-picker 1.25 / 0.04, custom-campaign 1.75 / 0.05,
      single-player 1.35 / 0.05, main-menu 1.88 / 0.32 PASS. Its FAIL is the editor rows' drift only (p3-5c's
      re-freeze);
    - EE-SIM `--campaign roman --game-seconds 120`: "UI campaign roman scenario 0 of 1: Soldiers for Rome", through
      the model-backed campaign scenario and intro screens, `SIM time-cap: PT 3206 game s 120`;
    - on the tip merged with rust efedbc6db: both builds link, workspace clippy and rustfmt clean, the ratchet
      passes; ee_game's 1,702 tests pass; `gates.sh` GATES PASS: tour; ai-game time-cap, alive_computers [2, 3],
      classic_lua both, units [5, 28, 28]; lan-game;
    - EE-SIM (the plan's new check for lanes that touch screens EE-SIM drives): the oracle, seed 2, against the main
      checkout's `ref`: every line identical but the first (the `Data\ai` folder hash: `ref` is from 2026-12-04,
      before data/ai's last change) and the `EE-AIPROF` timing lines; `sim_capture check --profile effects --seeds 2`:
      `sim capture: PASS (3 digests equal to golden_cpp_effects.txt)`;
    - the harness selftest's fixture and slot parts: ALL PASS. (A full selftest stops in its in-process `probe` part
      on the legacy debugger harness's layout, `no layout for class EEPhysics`, which nothing here touches.)
- 2026-12-11, `p3-1c` (P3-1 step 6: file_picker + save_game; branch `p3-1c`):
  - **forms 13, 4, 20 and 3 model-backed.** No toolkit form for the single player load screen, the in-game (and the
    lobby's) load screen, the scenario load screen or the save screen. Their file lists (lines, selection, the folder
    and extension they were filled from), the save screen's name box and what an opener hangs on form 4 (the lobby's
    Load and Cancel triggers, its "Play Scenario" title) are the screen's model (`nav::Model`). `FILE_LIST` fills the
    model from the folder as `UIFileListBox::CreateEntries(1)` listed it (`save_load_ffi::file_lines`: the last four
    bytes the extension, cut, sorted case-folded) and chooses the last name (the save screen's selection event,
    `DISPLAY_NEW_FILE`, seeded at its push, fires). The formless host answers "the event's form" (`FORM_LIST_SELECTED
    0`, `TEXT_LIST_DATA`, `TEXT_EDIT`, `TEXT_LABEL`, `TRIGGER_HERE`) from the screen pushed last (`nav_event_form`).
  - **Opens and presses.** The pushes run the forms' opens (`SPL_OPEN`, `SCL_OPEN`; the save screen's `SL_ACTIVATE`;
    form 4's open event, which the lobby sets and the screen stack now keeps across pushes: `Nav::open_events`, run
    through `lobby_form_ffi::dispatch_on_load_screen` so its `TRIGGER_HERE` and title land on form 4, not the lobby).
    A button's press (the iced file pickers' `Action::Press`, the fixture's `click`, EE-SIM's) runs the event hung on
    it, else the form factory's (`factories::control_event_for` in the game's state now; form 4's Cancel is
    `EE_SCREENS_CPP_CANCEL_LOAD`, run by `save_load_ffi`: `OpenForm` of the editor's or the main game form).
  - **The pause menu's checks** (`OP_CURRENT_FORM_IS 28`, `SWAP_FORM 3/4` in `save_load.rs`) are untouched: the
    screens' `SWAP_FORM` / `PUSH` / `CURRENT_FORM_IS` already go to the screen stack for a model-backed form 3 or 4,
    whether form 28 is a toolkit form or (p3-3a) model-backed. Nothing in p3-3a's files changed.
  - **Old code deleted:** the toolkit `FILE_LIST` arm and its six shims (`file_list_add_extension`, `_set_paths`,
    `_create`, `_find`, `list_select`, `list_scroll_to`), the delete question's toolkit path (`tp_question_delete` and
    its `DeleteSelectedFile` callback; the model's question deletes the selected file of the asking screen),
    EE-SIM's toolkit file-list lookup (its lists are `nav_list`s now). `golden_save_load.txt` is unchanged.
  - Fixture: model-backed forms' `list` lines and `lselect`; `MODEL_BACKED` has `load_save`, `scenario_picker`,
    `save_game`. (`save_load.py` and `scenario_game.py`'s rva-based `control_for` clicks, legacy and outside the
    gates, find no `control ... event-rva` line on a model-backed form, as on the earlier model-backed menus.)
  - Census (against the merge base d7519f590 and, after the merge, origin/rust): the ratchet passes (a first draft's
    `set_trigger(control, trigger, event)` and fixture select took 3 integers; they take `nav::Hung` and a `ScreenId`).
  - Checks (Windows, merged with origin/rust f1a7b50ec):
    - both builds link; workspace clippy `-D warnings` and rustfmt clean;
    - `rust_build.py gate`: ee_game 1,724 pass and 2 failed, both tests naming forms 3 / 13 as toolkit forms (fixed:
      `the_model_backed_screens_and_the_others`, `the_editor_form_and_forms`);
    - `gates.sh`: GATES PASS (tour; ai-game time-cap, alive_computers [2, 3], classic_lua both, units [5, 28, 28];
      lan-game);
    - `iced_compare --reference --exercise iced`: COMPARE PASS; load-game 0.30% (non-text 0.03%), scenario-picker
      0.28% (0.03%), save-game 0.66% (0.08%), in-game-load 0.34% (0.08%), drift 0.00-0.01 / 0.06-0.08 (a first
      run under load from this lane's own EE-SIM runs hit the 900 s session timeout after the in-game-load milestone);
    - EE-SIM: the oracle seed 2 equals `ref` in every EE-AI line but the AI folder hash (time-cap); `sim_capture check
      --profile effects --seeds 2`: PASS (3 digests); `saveload --settings oracle --seeds 2 --at 1000` loads through
      the model-backed form 13 and diverges at the first tick (oos, units) exactly as rust's own EE-SIM (cb7469e17)
      does on the same run (`tools/saveload_expect.txt` says END): a regression on rust, not this lane's;
    - the harness selftest's fixture and slot parts: ALL PASS.
  - **Merged with origin/rust 35d11e447** (p3-3a's model-backed chat log, pause menu, chat input, diplomacy; r4dl4):
    one trigger model, p3-3a's (`nav::Trigger`, which gained `DoubleClick` for the lobby's load screen's list; the
    first draft's untyped `(control, trigger)` map and `Hung` are gone), p3-3a's top-form routing of the formless
    host's edit box, trigger and show, p3-1c's file lists, event's-form list reads and kept open events. Checks on
    the merge tip: both builds link; workspace clippy `-D warnings` and rustfmt clean; the census ratchet against
    origin/rust passes; `cargo test -p ee_game --lib` 1,729 pass; `gates.sh` GATES PASS (tour; ai-game time-cap,
    alive_computers [2, 3], classic_lua both, units [5, 28, 28]; lan-game); `iced_compare --reference --exercise iced`
    COMPARE PASS, no milestone failing (load-game 0.30%, scenario-picker 0.28%, save-game 0.66%, in-game-load 0.34%,
    pause-menu 1.24% / non-text 0.30%); EE-SIM oracle seed 2 equal to `ref` in every EE-AI line but the folder hash
    (time-cap), effects seed 2 PASS.
  - **Not done (handed off):** step 7 (splash) is on branch `p3-1c-s7` (9ad04604a, based on 6c277bf62, before this
    merge; unverified: compiled and its unit and golden tests passed, never run in a game): the loading screen's
    labels and bars on the model, the UI thread's and the game members' splash ops by form id with the goldens
    rewritten in their replays (`splash_by_id`), toolkit `SwapForm`s that swap a model-backed top screen out
    (`iced_ui::swap_toolkit_form`). Step 8 (modal_dialog) not started.
- 2026-12-11, `p3-6h` (P3-6 step 3's leftovers, part 3; branch `p3-6h`; part 1, 45e5d8f6a, merged as 9614f9cb1):
  - The two tests that failed with `--features test_profile` (`the_golden_logics_replays`,
    `init_logic_error_state_and_retry_restart`): the test profile's instant master-server lookup failure was taken in
    the drivers too; it is now the game's only (66a944262).
  - RoutingLogic's flows as continuations (45e5d8f6a): its status waits begun (`wait_then`: ConnectToServer's three,
    CreateGroup, JoinGroup's runs with the password asked again, Quick Play's game list and pings, the moderation op,
    the bad user list, the add-friend user-id lookup, the room directory's query), its six dialogs asked
    (`ask_then`, a typed `RouteDialog`; the add friend and password texts from the answer), Quick Play's question
    asked, its boxes shown; `LobbyLeaveGame(true)` asked through the staging logic (`leave_game_asked`). HostGame
    and JoinGame answer 2 while their waits run; the staging logic's host is pending like its join (`host_pending`,
    `net_host_finished`). A driver's world runs the continuations inside the call, so golden_routelogic replays
    unchanged against the new form. `set_dialog_input`, `push_dialog_with_input` and `DialogInputTarget` are gone.
  - The lobby's events from the game's pump (a579329fa): while the lobby is driven, `window_pump` reads the event,
    the iced screens over the lobby take theirs (`offer_lobby`, the filter's routing), the rest is the lobby window
    manager's pass event (`gamewin::drive(Some(event))`, `EeWonPlatEventSource::Given`, `EeWonPlatEvent::of_input`
    from the header and the union's widest member, read where the pump read them). Deleted: PlatWindowWaitEvent's
    filter (`set_wait_filter`, `wait_filter`, `PlatInput`), `install_lobby_filter`, `ModalPumpState` and its tests.
  - Not deleted, and why: `EndDialog`'s loop path, `wmobj::do_dialog` and `message_loop` still have a game caller,
    the WON GUI shell's message box (`shell_msgbox::ee_won_msgbox_run`), reached only from the config reader's
    parse-time box (`ShowParseTime`, a debug setting); the driver worlds and goldens use them too
    (wmobj_tests, golden_dlglogic over DialogLogic's nested halves).
  - Still able to run a nested loop in the game: only that parse-time box. Unreachable in the game now, kept for the
    drivers and their goldens (P3-7 deletes them with their classes): DialogLogic's nested halves (`do_dialog`,
    `show_status`, `run_op_with_status`, `show_ok_cancel`) and their game-side handlers (hostops `DoDialog`, gameprv
    `DoDialog` / `RunDialog`, lobbyops `YesNo` / `RunOpWithStatusMode` / `RunOpWithStatusRows`,
    `lobbyprv::run_with_status`), the staging logic's nested `yes_no` (`leave_game(true)`), the old LAN and staging
    composites (`StJoinOpRun`, `LanConnectTo`, `LanRecvReply`, `RunWaitOp`), lobbyrun's `Run` (`MessageLoop`, the
    failure dialog's run), eeglue's `run_connect_dialog`.
  - Census (against 487bc1125, ee_won_lobby): unsafe blocks 579 -> 578, unsafe total 660 -> 659, ptr casts 821 -> 820;
    ee_won_gui, ee_base and ee_game unchanged. A draft's `which: isize` dialog number and `kind: u32` event header
    counted as integer dispatchers: typed (`RouteDialog`, `&PlatInputEvent`). The ratchet passes.
  - Checks (Windows): part 1 (45e5d8f6a): both builds; clippy `-D warnings`; the ratchet; `gates.sh` GATES PASS (tour;
    ai-game time-cap, alive_computers [2, 3], classic_lua both; lan-game); `iced_compare --reference --exercise won`
    COMPARE PASS 33/33 (`--password-join` in it). The tip (a579329fa merged with origin/rust 487bc1125..d7519f590):
    both builds; workspace tests 7,649 pass, 0 fail (the gate's own run first aborted in ee_render,
    STATUS_STACK_BUFFER_OVERRUN under load, the known flake); workspace clippy `-D warnings` and rustfmt clean;
    `gates.sh`: the first run's tour failed once ("no 3D drawn" after a camera move, both builds compiling beside it)
    with ai-game and lan-game passing, the rerun GATES PASS (tour; ai-game time-cap, alive_computers [2, 3],
    classic_lua both, units [5, 28, 27]; lan-game); `iced_compare --reference --exercise won` COMPARE PASS 33/33,
    the iced dialogs typed and clicked through the pump's routing. The harness is unchanged (no selftest needed).
    EE-SIM not run: no screen or path it drives changed.
- 2026-12-11, `p3-3a` (P3-3 steps 1 and 2: chat_log, pause_menu; branch `p3-3a`, not merged):
  - **chat_log (form 29) model-backed.** No form 29: opened by the main game form's Previous Messages (SwitchTo) or
    the pause menu's (Open) through the screen stack, over the main game form. Its open (CL_OPEN at the push: the
    game paused, the lines) writes the log label on the screen's model: the formless host maps CL_BEGIN, CL_CENTER,
    CL_END and TEXT_CL_APPEND to typed `ControlCall`s (`LabelClear`, `CenterLabel`, `LabelStartLine`,
    `AppendLabel`). The dialog reads the model's lines (centred: the empty log's message); its own copy of the
    lines' formatting is gone. Close is control 2 (`chat_log::control_event`). The chat golden is unchanged.
  - **pause_menu (form 28) model-backed.** Its opener's open event (GO_OPEN) is the screen's, run at the push on the
    formless host, which writes the top screen's model: the buttons' texts (Unpause, Return to Editor), display
    modes, help strings, release events (`ControlCall::Trigger`, `StringId`) and the Escape hot key
    (`ControlCall::HotKey` / `ClearHotKeys`, `nav::HotKey`). The menu's Texts come from the model (its copy of the
    open's visibility rules is gone); Escape fires the model's hot key on the press. The save and load screens'
    `CURRENT_FORM_IS 28` and `SWAP_FORM` go to the screen stack (the ops were nav-aware already). The options golden
    is unchanged. The fixture's `click` / `clickevent` take the events the open hung on the buttons.
  - **Swaps leave the form below alone** (`nav_pop_swapped` in `OP_SWAP_FORM` and the UI thread's swap): the main
    game form's activation between two screens would resume the game the first one paused.
  - Old code deleted: the toolkit's chat log ops (`chat_log_label`, `K::TK_*`), `scr_direct::tp_cl_append` and its
    shim and Calls arm, the iced chat log's and pause menu's game reads.
  - `fixture_game.MODEL_BACKED` lists `chat_log` and `pause_menu`.
- 2026-12-11, `p3-3a` (P3-3 steps 3 and 4: chat_input, diplomacy; branch `p3-3a`, not merged):
  - **The formless host is the model.** Both screens' readers (`Snapshot::read`), their logic (`screens::chat`,
    `screens::diplomacy`) and their goldens are unchanged: the host with no form answers the toolkit ops from the top
    screen's model (`menus_ffi::Form::op` / `put` / `get_checked`).
  - **chat_input (form 18) model-backed.** Its open (CH_OPEN at the push) hangs Enter, Escape, Tab and Shift+Tab as
    the model's hot keys (`nav::HotKey` with its modifier) and checks the player's recipients' radio (`check_radio`,
    one radio group per screen; hidden for an observer). The radios' check fires the event hung on it once (the old
    executor dispatched it a second time). The hot keys fire on the press, also while the text input has the focus
    (Enter then stays the input's submit). Its close, `CloseForm(the main game form)` (0x419 with a form, PopTo),
    closes the screens over the toolkit's top form (`nav_pop_over_toolkit`). The fixture's `chat_input observer`
    line reads the model.
  - **diplomacy (form 27) model-backed.** The pending tributes are the model's typed ledger (`tributes`, an `i32` per
    tribute button), not the buttons' texts; the check boxes (`set_checked` fires the check or uncheck event), the
    labels as numbers and the clicked button as the event's entity (`set_entity`) are the model's too. The icons'
    texture coordinates, the rows' colours and the locked teams' disabled boxes are drawn by the iced dialog from the
    players' records (no-ops on the formless host).
  - The model's triggers are keyed by kind (`nav::Trigger`). `fixture_game.MODEL_BACKED` lists both screens.
  - Old code deleted: `bridge::menus::control_shown`, the chat input's and diplomacy's toolkit-control executors
    (`form_control_by_id` entities, the radio's second dispatch), `ToggleCheckbox`'s and `SelectRecipient`'s event
    fields.
  - **The help strip under an overlay.** The first reference compare of steps 1 and 2 failed chat-log and pause-menu
    (non-text drift 0.20%): the main game form stays the toolkit's top under a model-backed overlay and its mouse pass
    showed its help strip again on a hover. The HUD hides the strip while a model-backed screen covers it
    (`LiveHudHost::is_visible`); the form's other hover effects still run under the overlay (the manager's mouse pass
    should skip a covered form: an `ee_ui` change for the HUD step).
  - Checks (Windows, tip 60f279b28 merged with origin/rust at 913433733):
    - both builds link; `cargo clippy -p ee_game --all-targets -D warnings` and rustfmt clean (the workspace clippy
      ran clean on steps 1 and 2); the census ratchet against origin/rust passes (an op-coded `model_op` helper and a
      `ModelHost` per screen were the first draft: +6 int-dispatch, +2 untyped fns; the mapping in `Form::op` keeps
      both flat);
    - ee_game's 1,729 tests pass; `rust_build.py gate` on steps 1 and 2: all but ee_won_net `golden_asyncop` (the
      known wall-clock flake; passes alone);
    - `gates.sh`: GATES PASS (tour; ai-game time-cap, alive_computers [2, 3], classic_lua both, units [5, 28, 28];
      lan-game), on steps 1-2 and again on the tip;
    - `iced_compare --reference --exercise iced`: COMPARE PASS, 71 milestones (session timeout raised to 2400 s with
      `-- --timeout 2400`: the default 900 s ran out twice on the loaded machine, at settings-in-game and at the
      confirm dialog). pause-menu 1.25% (non-text 0.30%, drift 0.00 / 0.00), chat-log 0.69% (0.37%, 0.01 / 0.00),
      chat-input 1.02% (0.48%, 0.00 / 0.00), chat-input-observer 0.57% (0.28%), diplomacy 1.15% (0.39%, 0.10 / 0.00),
      hud 0.46%, hud-selected 0.64%, hud-one-unit 0.48%, hud-building 0.56%, hud-training-queue 0.89% (drift 0.00),
      settings-in-game, save-game, in-game-load, confirm-dialog and post-game at their frozen values;
    - EE-SIM oracle seed 2 (steps 1-4): the trace equals the main checkout's `ref` in every line but the first (the AI
      folder hash) and the AIPROF timing lines; report-2.json equal but the wall-clock fields; time-cap PT 43204;
      `sim_capture check --profile effects --seeds 2`: PASS (3 digests);
    - the harness selftest's fixture and slot parts: ALL PASS.
  - **The HUD (step 5) not started.** What it needs, from the census: `LiveHudHost` reads 17 kinds of toolkit state
    from form 11 (labels, visibility with entity groups, rects, pressed, bars and their side labels, icons, disabled,
    queue counts, help ids, the unit icon bar, the portrait's progress, the minimap, covering rects); the writers are
    the game's main form, status box and icon bar code (`status_box_calls`, `shells_icon_bar`, `main_form*`), and the
    clicks are synthesized mouse slots (`hud::Action::TriggerControl`). The main game form also carries the world
    view's input (`render_object.rs` SelectUnits from control 28), so form 11 cannot simply go: the first step is a
    HUD model the writers fill beside the controls, read by `LiveHudHost`, one view kind at a time. `EE_GX_STATS` was
    not measured.

- 2026-12-11, `p3-5d` (P3-5 step 1: campaign_editor; branch `p3-5d`, not merged):
  - **campaign_editor model-backed** (form 24). No form 24: its edit boxes' texts, list boxes' lines and selections,
    the background file combo box's lines and selection, its labels and its entity groups are the screen's model
    (`nav::Model`). The editor's events (`campaign_editor.rs`) call the form's controls through a typed host method,
    `CampaignEditorHost::control(control, ControlOp)`, which the model-backed host `apply`s to the model; the
    editor's model's ops (`campaign_model.rs`) and the formless host's stay op-coded. The original's `dynamic_cast`s
    (`ControlOp::IsKind`) answer from the form row's classes (`control_kind`). (A first draft decoded the old op
    codes back into typed calls: three new integer dispatchers, which the census ratchet refused.)
    The open (`CE_OPEN`, with the campaign list's selection event hung as its trigger was) runs at the push; Back and
    the posted save close it through `CloseForm(NULL)`; the row's music (`EEIntro.mp3`); its buttons are form 24's
    controls 4, 5, 16..21, 37, 39 (`campaign_editor::control_event`). The questions go to the game's manager (the
    form's manager was the game's; a null form's would have shown none).
  - **The background files** (`UIFileComboBox::CreateEntries(1)` over `data\Scenarios\`): the names ending exactly in
    `.jpg` / `.JPG`, whole, inserted at the case-folded `lower_bound` (`background_lines`, over the new shared
    `startup_files`, which the civilization builder's dialogs now use too).
  - **The description box** (`UIEditBox`, multi-line, its bar): `ee_ui::text_box` runs the toolkit's edit model
    (`SetText`'s wrap) and slider over pure hosts. The model keeps the text and the bar's value (back to 0 on each
    set, as `SetText` put the caret at the start); the screen lays out the lines, the visible count and the thumb with
    the control's toolkit font and turns its arrows, drag and track clicks into a new value
    (`Action::DescriptionTop`). Single-line boxes keep 50 characters (`mMaxChars`), the description drops `\r` and
    expands tabs (`edit_box_text`).
  - **Goldens.** `golden_campaign_editor.txt` is unchanged: the driver answers the typed calls with the lines it
    printed for the ops, and keeps a model beside its fakes, fed by the same `apply`; the replay compares the model's
    lists, combo box and single-line edit boxes with the fakes' after each case where every control is of its class
    (460 of 2,000 cases). The snapshot goldens are unchanged.
  - **Fixture.** A model-backed top screen's `nav::Model` lists are reported as `list` lines; `mselect 24 <list>
    <line>` selects as `lselect` did (the hung event fires) and the new `medit 24 <edit> <n>` sets a number as
    `editnum` did; `fixture_game.MODEL_BACKED` has `campaign_editor`, and the editor exercise uses them.
  - **EE-SIM's editor script** (`tools/sim_editor.py`) panicked on rust: `sed_digest` read an element's name inside
    the closure that borrowed its fields from the scenario store (nested World access). Each name is read first now
    (fc20ba0fa). The script then runs to its end; its output differs from `tools/sim_editor/expected.txt` (last
    updated 2026-11-30) by a 13th map type in the random map's type box and one more combo box per player row on the
    Players page (4,686 diff lines from the row shift). Neither is this lane's (the editor's form and data come from
    earlier merges); `expected.txt` is not updated here.
  - **Harness**: the editor exercise's check-box checks (the AI page's Active box, the options page's boxes) wait up
    to 15 s for the UI thread's pump instead of reading the boxes after a fixed second (they failed twice on the
    loaded machine, each time a different box).
  - **Deleted**: the toolkit's CE ops (`EE_SCREENS_OP_CE_LIST_SELECT`, `_CLEAR_SELECTION`, `_COMBO_SELECTION`,
    `_COMBO_COUNT`, `EE_SCREENS_TEXT_CE_ALL_TEXT` in `toolkit.rs`), `OP_CE_IS`'s shims (`sc_ce_is_edit/label/list/
    combo`), `TEXT_CE_APPEND` / `_BG_EQUALS` and their shims (`tp_ce_lines_*` with their scratch list,
    `tp_ce_bg_equals`), `GAME_CE_OPEN` / `OP_CE_BG_NONE` and the file combo shims (`combo_add_extension`,
    `_set_paths`, `_create`, `_insert_line`, `_select`), the posted save's form lookup, the one-call `dispatch` shim,
    the bridge's toolkit reader and the edit-box scroll readers (`read_edit_scroll`, `dispatch_edit_scroll`), and the
    CE op codes only those used (`EE_SCREENS_OP_CE_IS`, `_LIST_SELECT`, `_CLEAR_SELECTION`, `_COMBO_SELECTION`,
    `_COMBO_COUNT`, `_BG_NONE`, `EE_SCREENS_GAME_CE_OPEN`, `EE_SCREENS_TEXT_CE_ALL_TEXT`, `_APPEND`, `_BG_EQUALS`).
  - Census (ee_game, against origin/rust f1a7b50ec; the ratchet passes): unsafe blocks 1952 -> 1947, unsafe total
    2360 -> 2355, untyped fns 1004 -> 997, pointer casts 2712 -> 2711, C types 3918 -> 3915; int-dispatch fns
    unchanged (1466).
  - Checks (Windows, on the tip merged with rust f1a7b50ec; the machine at 100% from other lanes):
    - both builds link (`build_game.py -j 10` and `--test-profile`); clippy `-D warnings` (ee_game, ee_ui, all
      targets) and rustfmt clean; the campaign editor's, nav's, the screens' calls' and `text_box`'s tests pass,
      the campaign editor golden included; the workspace's tests pass
      (`cargo test --workspace --no-fail-fast`, 7,662), and workspace clippy `-D warnings` is clean.
      `rust_build.py gate` itself stopped twice: first at this lane's `the_model_backed_screens_and_the_others`
      (the campaign editor added to its list), then at ee_render's GPU tests (`STATUS_STACK_BUFFER_OVERRUN` after
      the `device_*` tests ran over 60 s on the loaded machine; ee_render is untouched here and passed in the
      workspace run);
    - the census ratchet against origin/rust passes;
    - `gates.sh` GATES PASS: tour; ai-game time-cap, alive_computers [2, 3], classic_lua both, units [5, 28, 28];
      lan-game;
    - `fixture_game.py --exercise editor` PASS at 1226 x 768 and at 1024 x 768 (CAMPAIGN EDITOR PASS: 4242 saved and
      reloaded with ['UI Test A', 'UI Test B'], through the model-backed screen's `mselect` / `medit`); two earlier
      runs failed at the options page's check boxes (the fixed one-second read; fixed above);
    - `iced_compare --reference --exercise iced`: COMPARE PASS, every milestone; campaign-editor 1.55% (non-text
      0.28%), drift 0.09 / 0.08; the editor rows at their frozen values (editor 0.88 / 0.48, players tab 1.30 /
      0.16, epoch list 1.63 / 0.02, options pair 1.06 / 0.18, triggers 0.55..1.77, ...);
    - EE-SIM: the oracle, seed 2, against the main checkout's `ref`: every line identical but the `Datai` folder
      hash (and the `EE-AIPROF` timing lines); `sim_capture check --profile effects --seeds 2`: `sim capture: PASS
      (3 digests equal to golden_cpp_effects.txt)`; `sim_editor.py` runs through (it panicked before the
      `sed_digest` fix) and differs from its stale `expected.txt` as above;
    - the harness selftest's fixture and slot parts: ALL PASS.
  - Not done this round: P3-5 step 2 (one editor model for the three editor screens) and steps 3-5.
- 2026-12-11, `p3-6i` (P3-6 step 3's last leftover, steps 4 and 5; branch `p3-6i`, not merged):
  - Step 0 (17691755b): the config reader's parse-time box (`ShowParseTime`) is begun like the other boxes
    (`shell_msgbox::ee_won_msgbox_begin` over `gamewin::begin_dialog`; the host op `MsgRunDialog` gone). No game code
    runs a nested WON loop now. `EeWonWm::do_dialog`, `message_loop` and their `DoDialog` / `MessageLoop` calls are
    `#[cfg(test)]`: golden_wmobj's replay (its `call 5` and `call 8` lines) and wmobj_tests' `-1 without windows`
    test still run them. The game arms that named them (gameprv's `WindowRunFailureDialog` and DialogLogic's
    `RunDialog`, lobbyrun's `MessageLoop`) were unreachable and are deleted. Kept: `EndDialog`'s loop path, because a
    driven loop (`begin_loop`) also ends through it; DialogLogic's nested halves (golden_dlglogic runs them over its
    driver host, which answers `RunDialog`; P3-7).
  - Step 4 (568dc43f1), lan_lobby:
    - **the tab**: `rootscreen::TabModel` on the screen's `GameRoot` (the Internet screen's too). It is filled from
      the tab control at InitComponent and has the control's rules (range, selected, disabled, the neighbour on a
      disable). The logic's `SetCurTab`, `SetCurTabByName` and `EnableTab` change it, and the control mirrors it. A
      new `TabChanged` call runs `HandleTabCtrlTabSelected`'s body. The control's own event runs it only for a
      selection of the control's own (switches off), and that selection is taken into the model.
    - **the help page**: GameBrowserCtrl's `BrowserPage` (location, text). Reset, home and refresh set it, and the
      browser shows it (`EeWonBrowser::page_for` / `show_page`). It is shown as the help tab is selected and after
      Home (paint still does it for the toolkit).
    - **the options**: the preferences are the model. `apply_check` (LobbyOptionsCtrl's check box arms, shared with
      its `HandleButton`) applies an option with or without an options tab up, and a live tab's check box mirrors it.
    - iced reads all three through `lanview`, unchanged.
  - Step 5 (5a8481f9a), won_staging:
    - **the bottom tab**: GameStagingCtrl's model (`lanview::StagingBottomTab`); its BottomTabCtrl mirrors it.
    - **the game type**: given as a typed `StagingGameType` to `game_type_chosen`, ChangeGameType past its combo box
      read (the control's own path still reads the combo box); the combo box mirrors it.
  - Goldens unchanged (no re-record). New tests: `the_tab_model_selects_as_the_tab_control_does`,
    `disabling_the_selected_tab_selects_its_neighbour_first`, `the_message_box_is_begun_in_its_own_window`.
  - Census (ee_won_lobby, against origin/rust cb7469e17): unsafe blocks 578 -> 577, unsafe total 659 -> 658, raw
    pointer fns 302 -> 301, ptr casts 820 -> 818, C types 874 -> 873; ee_won_gui unchanged. The ratchet passes. (A
    draft's `screen: *mut c_void` helpers and a 3-int op fn tripped it: the screen is `GameRoot::screen` now, the op
    a closure, the combo box found again from its member slot.)
  - Checks (Windows):
    - Before merging origin/rust, on 5a8481f9a: both builds; `iced_compare --reference --exercise won` COMPARE PASS,
      33/33 (host-lobby-help 2.35%, host-lobby-options 1.48%, host-staging-ready 2.13%: their frozen values; both LAN
      games PASS, `--password-join` included).
    - On the merge with origin/rust 67b40fd41 (p3-3a):
      - both builds link; workspace clippy `-D warnings` and rustfmt clean; the census ratchet PASS;
      - `gates.sh` GATES PASS: tour; ai-game time-cap, alive_computers [2, 3], classic_lua both, units [5, 28, 28];
        lan-game;
      - workspace tests 6,726 pass, 0 fail. ee_render's test binary aborted under load (STATUS_STACK_BUFFER_OVERRUN,
        the known flake). In the gate's own run it ran: 930 pass, with only
        `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` failing.
    - The won compare on the merged tip failed twice, each time on two different milestones, and both runs' LAN
      games PASS. Every milestone passed in one of the two runs:
      - run 1, 31/33: host-dialog-add-friend (the capture equals the Internet lobby: the box not yet up) and
        host-pause-menu-mp (the splash's "Waiting for players" captured instead of p3-3a's model-backed pause menu);
      - run 2, 31/33: joiner-lan-screen and joiner-lobby-open (the joiner still on the Internet init failure, "Unable
        to locate master servers", p3-6c's network-init timing).
      None of these screens is drawn from this lane's models. They are timing under the machine's load. The pause
      menu is new from the merge; it is still to confirm on a quieter machine or on rust alone.
- 2026-12-11, `p3-3b` (P3-3 step 5, the HUD, first round; branch `p3-3b`, not merged; handed off):
  - **Chat log: a press outside closes it again.** The view takes the presses under the dialog and keeps the form's
    rectangle opaque; an outside press sends `CL_CLOSE` (what `CL_MOUSE_PRESSED` did).
  - **The manager skips a covered top form's mouse pass** (`ee_ui` `EeUiManager::set_top_covered`, kept by the
    screen stack on each push, pop and pump pass). The HUD's help-strip stopgap is removed.
  - **The HUD model** (`iced_ui/hud_model.rs`, on the mailbox): holds the status box's side channel (bars' icons and
    colours, improvement icons) and the icon bar snapshot. Every other HUD view kind is still read from form 11.
  - **Not done, parked on `p3-3b-hud-model-wip` (not merge quality):** labels, bars and the command buttons'/
    portrait's faces read from the model, the writers hooked (`hud_label_written`, `hud_bar_written`,
    `hud_button_written`), seeded at the HUD's open, with a temporary model-vs-control cross-check
    (`EE_HUD_MODEL_CHECK`) and `TRACE` tracing to remove. It fails: the hooks key by the control's `mIndex`, which for
    most form-11 labels is not its form index (5 of 116 writes matched in a tour), so the model's labels freeze at
    the seed; the help strip and constructor texts are written inside ee_ui. One cross-check tour hung (no frame
    after the HUD opened); not reproduced without the cross-check, cause not found.
  - Remaining HUD inventory (all read from form 11 by `LiveHudHost`): labels, visibility with entity groups, rects,
    pressed, the bars' values and value labels and enabled flag, the command buttons' icons, dither and queue counts,
    the portrait's icon and progress, help ids and the help strip, the minimap, covering rects, background states;
    clicks are synthesized mouse slots (`hud::Action::TriggerControl`, `Minimap`, `UnitIconClick`); then the world
    view (`ro_views.rs`, `render_object.rs` control 28). render_compare's `ui-world2d` box select not looked at.
  - `EE_GX_STATS` was not measured: the tours run with `EE_GX_STATS=600` logged no stats lines in the evidence
    (the fixture's game log did not carry them), and this round's code does not touch the HUD's per-frame path.
  - Two tours of an earlier tip stalled the graphics thread after the civilization builder's pop (no frame after
    "layers [Hud]"; the sim and the UI thread ran on); the same build passed the gates' tour twice after, and the
    baseline passed both of its tours. Not reproduced, cause not found: watch for it.
  - Checks (tip 0d36bf453, origin/rust 59070e24d merged): both builds link; workspace clippy `-D warnings`, rustfmt
    and `rust_build.py gate` clean; the census ratchet against origin/rust passes; `gates.sh` GATES PASS (tour;
    ai-game time-cap PT 9938, units [5, 28, 28], alive_computers [2, 3], classic_lua x2; lan-game PT 2874/2874);
    `iced_compare --reference --exercise iced`: COMPARE PASS, 71 milestones (pause-menu 1.25% / non-text 0.30%,
    drift 0.00/0.00; chat-log 0.69% / 0.37%, 0.02/0.00; diplomacy 1.16% / 0.39%, 0.09/0.00; hud 0.46%,
    hud-selected 0.64%, hud-one-unit 0.48%, hud-building 0.56%, hud-training-queue 0.89%, drift 0.00 each) with the
    help-strip stopgap removed; EE-SIM oracle seed 2 equal to `ref` but the AI folder hash and the wall-clock fields
    (time-cap PT 43204); `sim_capture check --profile effects --seeds 2` PASS (3 digests).

- 2026-12-12, `p3-hud-linux` (P3-3 step 5, dynamic labels)
  - The main form and ShowEpochName publish the first line of each label they set using the writer's form index.
    The status box translates its name and civilization slots on form 11 only. LiveHudHost reads those lines from
    the model. Initial values and labels still owned by the toolkit, including the help strip, remain live reads.
  - Linux checks passed for the 75 HUD tests, changed files' rustfmt and unsafe ratchet against origin/rust.
    Live parity, frame measurements and Windows gates remain open.
- 2026-12-12, P3-1 step 7 (p3-splash-linux, 6d06c28b0). Integrated 9ad04604a with 564ec8e31. Form 23 is
  model-backed. Its open uses the existing top-screen display route. The host's non-quiet load swaps by form id,
  and swapping to the main game form removes the loading screen without activating the screen below.
  - Linux debug test profile under Xvfb, seed 2, 1024 x 768, with `ui_iced.splash=false`. The fixture held
    `loadstart 1 1` on stack [12, 6, 23] with load 0/100 and zero players. The capture differed from frozen A by
    1.2895% at tolerance 8 (10,141 pixels), and from frozen B by zero pixels even at tolerance 0. Releasing the
    hold reached [12, 6, 11] with a gameplay frame and 55 ticks. Evidence in the lane's `build/live-splash/`.
  - The fixture met its assertions, but after the driver stopped the game the debug log recorded a thread-local
    AccessError in wgpu's LockTrace during destruction of the iced runtime. Clean shutdown remains unverified.
  - Passed 13 splash tests and 36 navigation, UI thread, UI members and screen census tests (one overlap),
    the unsafe ratchet, formatting on touched Rust files, the fixture part of the in-process selftest run
    independently on Linux, and a switch check. Still pending are live multiplayer rows, the full frozen
    reference gate, other lane gates and the Windows harness selftest.

- 2026-12-12, Linux integration on `p3-linux-check` from `564ec8e31`. Dynamic HUD labels, the splash,
  typed raster callbacks and unit load forwarding were tested together. The HUD and splash changes together
  made the last import of `label_set_text` in `ui_direct.rs` unused. Removed it after the live build.
  - The Linux release fixture ran a seed 2 random game for 12 seconds under Xvfb on each build. The pointer
    had to be moved over Multiplayer with the fixture on both builds for the main menu help banner to appear.
    Gameplay, physics and minimap checks passed. At tolerance 8 the first gameplay frames differed by zero
    pixels and the later play frames by five pixels in the top right. Both recorded 180 triangle draws per
    60 scenes during play with `EE_GX_STATS=60`. These were wall-clock captures. Frozen-reference checks,
    renderer scenes with a fixed simulation tick, live multiplayer and Windows gates remain open.
  - Seed 2 save/load at 1000 seconds on the baseline diverged in units and OOS at game ms 1001000.
    The combined release loaded the same baseline save. The oracle's `load_difference` matched all 1943
    ticks against uninterrupted baseline play through PT 43204. The Linux evidence is under
    `build/rust_oracle/p3-linux-before` and `build/rust_oracle/p3-linux-integrated`.
  - For the full game tests on this checkout, run `python3 -I tools/fetch_posix.py fonts-cjk` as well.
    The font audit reads toolchain/fonts-cjk. The regular media download alone left that directory absent.

- 2026-12-12, P3-4 step 1 (`p3-postgame-linux`): the iced summary reads epoch and timeline series from
  statistics via `PostGameHost::series`. `HistoryGraphs` prunes the recorded points and combines citizens and
  military units for population. The new two-player test rejects toolkit graph queries and covers duplicate
  samples, empty series and missing epochs. All 16 post-game tests passed, including the event replay and seven
  unchanged pixel snapshots. Five string and font checks, formatting, the unsafe ratchet,
  ee_game clippy (-D warnings) and the debug game build passed on Linux.
  - Form 25 still owns the legacy event handler, preferences, reporting and close effects. Its campaign exit
    already posts form 33 through `request_screen`, which runs the scenario selection open handler on the stack.
    Remove the redundant event installations when migrating the form lifecycle. Live reference checks remain.
- 2026-12-12, `p3-hud-bars-linux` (P3-3 step 5, status bars)
  - The main form's status box publishes the clamped value, range, both lines and enabled flag to the model after
    each write. The snapshot uses the same detail for the numeric pair. Before a first write it reads the control.
  - Linux dev build with test_profile, 86 HUD and status box tests, changed-file rustfmt and unsafe ratchet passed.
    Xvfb seed 2 random-game on 0a5c1fa0b and the changed build passed. The local fixture wrapper moved the pointer
    to the menu help banner, selected the capitol with pickselect after play and froze the display for capture.
    The 1280x800 captures matched pixel for pixel in the status box (x 0..204, y 580..800, exclusive upper bounds).
    The full building frames differed in 1717 pixels at tolerance 8, with different simulation ticks. Both games
    recorded 180 triangle draws per 60 scenes in play and 360 with the capitol selected. A separate diagnostic
    build compared the model with the toolkit on 128 reads each of bars 30 and 31, all equal. The probes were
    removed before the final run. Bars 50 and 51 have unit coverage only. Windows and frozen-reference gates remain.
- 2026-12-12, P3-1 step 8 (p3-modal-linux, partial). Each dialog now owns its message and callback routes.
  The close post takes the chosen answer once, including owned password bytes or the exact delete target.
  The toolkit still supplies the form, controls and layout. Moving those to the model remains open.
  - 88 focused tests passed and the unsafe ratchet passed against 0a5c1fa0b. Linux debug test_profile at
    1024x768 passed the four forced dialog modes. Against frozen B at tolerance 8 each capture differed by
    2558 pixels confined to x 0 through 139, outside the dialogs. This was a focused comparison.
  - With two scratch saves, Cancel on a second box popped only that box and restored the delete question.
    No kept both files. Yes on a fresh question removed only selected B and left row A. The debug build
    again logged a thread-local access panic during shutdown after the checks. Release and Windows gates
    remain open.

- 2026-12-12, P3-4 campaign exit (`p3-postgame-linux`): after a successful campaign reload the post-game
  screen asks for one `OpenForm` swap to scenario selection. The live host checks whether the destination has
  a toolkit form and skips installing events for model-backed form 33. The original driver's replay still
  exercises the legacy handler wiring. The Exit test covers the requested nav destination, the retained menu
  and a failed reload that clears the campaign and closes the summary. Form 25's lifecycle remains separate.
  - All 41 post-game, nav and request queue tests passed along with ee_game clippy, formatting, the unsafe
    ratchet and the debug Linux build. The campaign transition has not been exercised in a running game.

- 2026-12-12, `p3-hud-bars-linux` (P3-3 step 5, command icons, dither and queue counts)
  - Each command button retains its form slot from the table. CopyData publishes the face and the main group
    updates displayed counts between copies. ShowCommands discards the old selection's faces. The toolkit covers
    the interval before the first copy. The portrait remains on the toolkit.
  - Linux test_profile dev build, 103 focused tests, changed-file rustfmt and unsafe ratchet passed. The local
    Xvfb seed 2 fixture selected the capitol, clicked Citizen four times and captured a queue of three on
    d6f154410 and on this change. The three command buttons (1024x640, x 180..312 and y 535..584) matched
    pixel for pixel in the building and queue captures. Full frames at different ticks differed in 1221 and 264
    pixels at tolerance 8. A separate diagnostic build compared 3300 faces across slots 78, 111 and 112 with
    zero mismatches or misses, covering queue counts 0 through 3 and disabled icons. The probe was removed.
  - The fixture reports PASS before the existing wgpu LockTrace thread-local destruction panic at shutdown.
    Both baseline and changed debug builds logged that panic, including the earlier status bar runs.
    Frozen references and Windows gates remain open.

- 2026-12-12, Linux integration and screen lifecycle checks on `p3-linux-check`.
  - At 2bb7bdb6e the Linux gameplay gate passed the tour, two classic_lua opponents and LAN. The full
    iced comparison passed 8/8 tour, 57/70 iced and 32/33 WON milestones. All HUD, post-game, loading,
    modal and save/load views passed. Twelve editor views, diplomacy and the host adapter dialog exceeded
    limits. The adapter list includes host interfaces, so the Linux capture has different rows. No changes
    to frozen references or limits. The Linux Rust gate passed (7,687 passed, 10 ignored), as did 106
    simulation and 3 effects digests. Four simulation digests have no golden.
  - P3-1 step 7, ce0cb21de. The splash uses its model for progress and colour and derives panel geometry
    from visible rows. Removed the old toolkit background shim and bar fallback. The original C++ replay
    and 30 other focused tests passed, one ignored. With ui_iced.splash=false the Linux release test profile
    reached stack [12, 30, 23] on both peers with zero controls, load 100/100 and both named players at
    100/100. Both peers entered gameplay and the host opened and closed Pause. The LAN check now requires
    both rows and the drawn progress widget. The old switch remains for P3-7.
  - P3-4, a9507dcb1. The screen stack owns form 25. Its game host handles reports, preferences, campaign
    navigation and rejoining the room. The old handler remains for replay. The seed 2 live exit returned to
    Single Player with no game form below the summary. The 50 focused tests included the seven pixel
    snapshots. Live campaign reload and multiplayer reports are still unverified.
  - P3-3 step 5, 1c4b658da. Selection and refresh publish a portrait snapshot with both progress bars.
    A Linux probe matched all 525 snapshots on an idle and training capitol. The clean fixture and 98
    focused tests passed. Improvement progress has unit coverage only. Input, minimap and world-view
    migration still follow the HUD data work.
  - P3-1 step 8, fe71e4e07. Iced dialogs now keep the request, captions, button state and password text in
    one model per dialog. The manager still owns an empty shell, and disabling iced retains toolkit controls.
    Covering the box no longer consumes its pending answer. All 90 focused tests and both live display paths
    passed. Four iced panels matched their prior captures pixel for pixel. Cancelling a covering prompt and
    then choosing No or Yes on the original question preserved or removed the intended scratch save.
  - Combined Linux verification at 35e8c1a7d. Both release builds passed. Rust gate passed with 7,693 tests
    passing and 10 ignored, Clippy and rustfmt clean. The unsafe ratchet and gameplay gate passed. The
    two 70-view runs completed on both the regular and blank-glyph paths. Form 25 had zero controls on
    stack [12, 6, 25] and returned to Single Player in both. The region rejection test passed. Frozen
    results were 57/70, the same 12 editor views and diplomacy outside limits. All five HUD, four modal,
    seven post-game and one splash views passed. No new WON visual comparison on the combined build.
    Retail data.ssa and the Windows-only selftest remain unavailable here.

- 2026-12-12, P3 screen integration from 20621a4b1.
  - P3-3, 20bcddc28. Command buttons carry their form slot, mouse button and Shift state. Generic triggers no
    longer use the status button record. All 105 focused tests passed. Live XTest left, right, right clicks on
    Capitol slot 111 changed the queue from 1 to 2 to 1 to 0.
  - P3-5, 7b6b92aa2. Nineteen editor state slots moved into EditorModel. The presentation layer and scripted
    editor read the same state. The release EE-SIM run of all 1,557 script steps matched the pre-change run
    line for line (14,528 lines). The older checked-in expectation already differs on the initial build.
    Debug EE-SIM has an existing world guard assertion in the placement step. The isolated 44-line form-state
    exercise passed on debug. No editor references changed.
  - P3-6, 0ccc85629. Internet lobby room rows now come from chat groups on the current server. The player list
    reads chat mute, ignore, moderator and friend status. Selection survives a refresh by id and name, and the
    UI thread resolves selected rows again before submitting join, friend or ignore operations. The scripted
    routing host and model tests cover disconnected, local and pending actions, game-group exclusion, player
    status and selection changes. The original Internet servers are unavailable. Login, game listings,
    messaging, account, moderation and other Internet operations still need work.
  - P3-1 step 8, 45f6e2cde. The manager's empty modal shell and live toolkit path have been removed.
    The queued request owns the model. Covering a question leaves its callback on the stack. The four
    forced dialogs matched prior panels at tolerance zero, including the disabled-switch run. Nested
    Cancel then No and Cancel then Yes preserved or removed the selected scratch save respectively.
  - Integrated Linux checks at d7fba44eb passed both release builds, the unsafe ratchet, workspace
    tests (7,702 passed, 10 ignored), Clippy, rustfmt, tour with input checks, AI game and LAN game
    through the lobby on converted data. The screenshot comparisons are separate from these checks.

- 2026-12-12, integration 63903c961. HUD unit selection, saved groups and idle input, editor brush and map
  mode, modal Back navigation, Linux fixture pointer placement and Internet room and whisper history.
  Both Linux builds, unsafe ratchet, Rust gate (7,714 passed, 10 ignored), gameplay tour, AI and LAN passed.
  EE-SIM editor matched all 14,528 pre-change lines. Internet delivery tested offline only. The previous
  checkpoint's WON comparison passed 32/33. The host adapter dialog exceeded its text limit on Linux.

- 2026-12-12, integration d0afcf9e9. HUD now routes 27 database button bindings and nine attribute
  upgrades through typed commands. Blank-map elevation reads a single input snapshot. Campaign selection
  fires once and locked campaign editor controls are read-only. Random Map handles long lists, relative
  end epochs, reverse colour cycling and unavailable AI engines. Settings preserves device order and
  refreshes defaults. Scenario summaries now show six tabs. The fixture waits for the existing server
  hold before starting production. Three diplomacy captures agreed and both reference comparisons in
  the fixture worktree passed diplomacy at 0.0998% non-text drift, with 12 editor views outside limits.
  Both integrated Linux release builds, unsafe ratchet, Rust gate (7,731 passed, 10 ignored), tour,
  AI and LAN passed. The 14,528-line editor replay matched its baseline. Seed 2 passed the C++ oracle
  (106 matching digests, four with no golden) and effects (three matching). Tour visual gate passed.
  The combined iced exercise completed both 70-milestone captures. Frozen comparison passed 59/70,
  including diplomacy and editor Players. Eleven editor views still exceeded limits. The real wrong-view
  region tests passed. WON passed 32/33 including both launch holds. The Linux adapter dialog
  exceeded its frozen text limit (0.62% versus 0.20%).

- 2026-12-12, Linux screen integration through 8c51d579f. Retired 22 screen switches and redundant
  form reads, moved common controls and shortcuts to ee_base, routed HUD actions from model bindings,
  and moved WON account, room, player and game actions into the lobby logic. Internet tests are offline.
  The combined release and test-profile builds linked. The Rust gate passed 7,784 tests with 10 ignored,
  strict Clippy, formatting and the unsafe ratchet. Tour, AI, LAN and both WON launch holds passed.
  Seed 2 matched 106 C++ oracle digests (four lack goldens) and all three effects digests. The frozen tour
  passed, and WON passed 32/33 with adapter text drift of 0.64% (limit 0.20%).
  The first editor replay caught area mode and centering differences. After 2c34b90db all 14,501
  remaining lines matched the previous release. Raw comparison still reports 27 deleted widget lines
  (nine each of controls 264–266). The original traces and frozen visual limits are unchanged.
  Two captures exposed a duplicate Civ Builder layer during Save. After 8c51d579f the normal iced
  exercise passed, including Save and Load. The blank-glyph comparison is still running. The two fixes
  passed 27 navigation tests and seven editor area tests plus strict Clippy.

- 2026-12-12, Linux integration through d66b4a876. Removed the Scenario Editor, LAN, Internet,
  WON dialog and staging switches. The Civ Save recheck of the prior checkpoint passed 59/70
  normal/blank comparisons, with eleven editor views still over limits. The wrong-view test passed.
  For this batch both release profiles linked, the Rust gate passed 7,810 tests (10 ignored),
  Clippy, formatting and the unsafe ratchet passed, and the tour, AI and LAN games passed.
  Seed 2 matched 106 C++ oracle digests with four unavailable. The editor replay exposed two
  regressions after control deletion. Scripted radio selection and list clamping were fixed in
  893724479 and the 28-character name limit in d66b4a876. The corrected release replay ran all
  1,557 steps. Raw comparison flags 191 missing control rows (97–113 and 264–266), with all 14,337
  remaining lines identical to the pre-migration run. The debug run finished after fixing the
  loader read lock and preserving the stored NaN payload in the effect editor. The live editor
  exercise stopped at an overlapping help probe while clicking Terrain. Harness repair is pending.

- 2026-12-12, Linux integration through 48f85787c. Moved account help, login panel state, moderation
  prompts, LAN browser tabs and staging to models. Removed the native lobby modal stack, retired
  additional editor and HUD controls and added terrain palette rendering. Both release profiles linked.
  The Rust suite passed 7,824 tests with 10 ignored. After fixing one test lint, workspace Clippy and
  formatting passed. The unsafe ratchet, tour, AI and LAN games passed, both peers reaching PT 2661.
  The editor exercise with the repaired probe selector passed through Terrain, Units, Triggers,
  test play and two-scenario campaign save and reload. The EE-SIM replay matched the previous release
  on all 13,960 surviving lines. Raw comparison flags 568 deleted control lines.
  The prior batch's effects check passed 3/3 and frozen iced remained 59/70. Most shared editor drift
  is above the panels in the world viewport. The real wrong-view region test still passed.
  Frozen thresholds and reference files remain unchanged. Account-help and startup-error inventory
  entries and the headless lobby resource loader are being checked separately.

- Linux checkpoint (queue). The game pump now owns lobby input and continuations, and the screen
  stack draws the lobby without a copied surface. The resource loader reads strings, sound and Credits
  without a master widget tree. Quick Play choices use routing state. The HUD switch is gone. Units
  palette, owner, sort order and object selection run on the editor model. The developer sound view
  uses iced and remains outside the retail menu.
  Both release profiles linked. Rust tests passed 7,845 with 10 ignored. The unsafe ratchet, tour,
  AI game and two-client LAN run passed (host PT 2675, joiner PT 2665). Comparing the editor trace
  against the pre-deletion binary shows only 662 removed control rows, with all 13,866 other lines
  identical. Raw comparison reports those deletions. The preceding checkpoint's simulation oracle
  matched 106 digests with four lacking a golden, and effects matched 3/3. Offline Internet checks
  covered both account help panels and Novice/Expert selection without sending a request.
  Workspace Clippy and formatting passed after an initializer correction in the Units digest test.

- Linux checkpoint (session). Replaced the WON window manager, component event bridge, popup
  container and six database forms with model state and typed events. The game no longer depends
  directly on the GUI crate. Internet Options and profile editing, the editor toolbar, Players
  pages and technology filters, and further HUD labels are on iced. Adapter lists scroll and their
  probes follow clipping. Both release profiles linked. The Rust suite passed 7,865 tests with 10
  ignored after updating the object count for the deleted multiplayer string and rerunning the
  backtrace check on the rebuilt binary. Workspace Clippy, formatting and the safety
  ratchet passed. The tour, AI and LAN runs passed, the latter at PT 2670 on both peers. The
  first editor replay caught a technology-order regression from reading a removed radio button.
  After switching to the owner's model, two release replays matched through step 1557. Compared
  with the pre-deletion build, 713 control lines are gone and all 13,815 remaining lines match.
  The simulation oracle matched 106 available digests with four missing references. The prior
  checkpoint's paired WON run passed 31/33, with adapter text and the Credits roll still different.
  A separate summary-return exercise found the lobby could obscure post-game statistics. Its
  navigation fix and the restored Credits roll are in the following integration batch.

- Linux deletion checkpoint `db1d6316f` removes the WON GUI crate, the remaining screen
  switches, and the old form comparison path. WON networking stays in the session and
  routing crates. Friends, account menus, Help, News, Credits scrolling and post-game
  return navigation now run through iced. Both release configurations built. The Rust
  gate passed with 7,486 tests and 10 ignored, including the corrected HUD help fixture.
  The unsafe ratchet and 47 comparison tests passed. Correction: the Xvfb restart
  used build/game-test for the original gameplay checks. A rerun with the recorded
  executable path passed the tour and AI to PT 10551. The later LAN driver expects
  form 30 to be absent, so this checkpoint needs its own LAN driver. Through editor
  step 1557, 810 old control lines were removed
  and the remaining 13,718 lines matched the pre-deletion run. All 106 available simulation
  digests and three effects digests matched, with four simulation references missing.
  WON passed 32/33 frozen comparisons including Credits. Adapter text still differs on
  Linux (0.63% against 0.20%). The full frozen form comparison remains under review.

- Linux checkpoint `a60bd5b75` retires lobby return form 30 and the DX7 text and
  rhombus paths. Only the world input form (11) remains from the retail form table.
  The editor player picker, object filters and HUD blinking buttons use their models.
  WON gained game filters, room selection and confirmed room membership. Shared layout
  and plot helpers retain the original numerical replays. The Rust gate passed 7,417
  tests with 9 ignored, including a fresh symbol check after a concurrent rebuild.
  Both release profiles linked. Safety and callback checks passed. The harness now takes
  EE_GATES_EXE and EE_GATES_LOG_DIR through Linux restarts. Recorded executable paths
  confirm the tour, AI to PT 10564 and LAN to PT 2673/2674 passed on the new binary.
  The editor finished step 1557 with 856 removed controls and 13,672 identical lines.
  All 106 available simulation digests and three effects digests matched. Four simulation
  references are absent. Frozen tour passed 8/8. The preceding build passed 59/70 frozen
  form checks, with eleven editor differences concentrated in the 3D viewport. The new
  full form and WON comparisons are still running. No reference limits changed.

- Follow-up checks for the earlier Linux builds. With the matching LAN driver,
  `686dd40dd` passed at PT 2670 on both peers. The frozen form check for
  `38dc023b8` passed 58/70. Eleven editor views differ primarily in the terrain
  viewport. Diplomacy had 0.15% non-text drift against the 0.10% ceiling and is
  under investigation. The wrong-view negative checks passed.

- Linux checkpoint `3697d6997` moves more editor inputs and HUD state to models,
  updates WON room and browser actions, and removes the toolkit drawing list and
  background table. Both release configurations linked. The Rust gate passed
  7,413 tests with 9 ignored. The unsafe ratchet and callback checks passed.
  The pinned Linux build passed the tour, AI to PT 11052 and LAN to PT 2705/2706.
  The 1,557-step editor replay retained 13,429 identical lines from the local
  pre-deletion trace. The raw comparison fails on the 1,099 removed controls.
  Frozen screens, simulation digests and effects checks are still running.

- Linux checkpoint `8fb16f81c` retires background and tile drawing, moves HUD
  chat and status, editor Players, Units and trigger inputs into models, and
  updates WON invitations, requests and chat. Both release profiles linked at
  `e201942ff`. That build passed tour, AI to PT 10025 and LAN to PT 2693/2692,
  106 simulation digests (four without references) and all three effects digests.
  Its 1,557-step editor replay retained 12,944 identical lines. The raw comparison
  differs by 1,583 retired controls and one continuation line. The follow-up
  typed WON routing reads also linked. The final Rust gate passed 7,446 tests
  with eight ignored. The unsafe ratchet and callback inventory passed.
  Frozen tour passed 8/8. Full iced and WON comparisons are pending. The prior
  checkpoint matched 58/70 iced frames and 29/33 WON frames, or 32/33 after
  accounting for the removed form 30 on the three exact launch paths. The
  remaining WON difference involved the Linux network adapter display.

- Linux checkpoint `89e2e3d4b` moves all 105 HUD command buttons, portrait,
  icon bar, trigger object picking, effect text, checkboxes and player pickers
  to models. It adds private replies to WON staging and removes form locks and
  control drawing callbacks. Both releases linked at `ffe4c0477`. The final
  Rust gate passed 7,441 tests with eight ignored, including the updated symbol
  and screen module inventories. The unsafe and strict callback checks passed.
  The pinned game passed tour, AI to PT 10370 and LAN to PT 2705/2706. All
  106 available simulation references and all three effects digests matched.
  Four simulation cases lacked a reference.
  The editor replay through step 1557 kept 12,117 lines unchanged. The raw
  comparison differs by 2,410 retired control rows and a continuation line.
  Previous frozen results for `e201942ff` were 8/8 tour and 58/70 iced.
  Diplomacy passed. Instructions gained a stale tooltip. All 12 differences
  were editor frames. The password-protected WON comparison timed out at game
  creation before capture. The new tour passed 8/8. The rest is in progress.

- Linux checkpoint `3250e4728` moves more editor radio groups, lists, sliders
  and Units drag actions to their models. It restores cursor hover after
  temporary overlays and adds private lobby commands. Rust gate passed
  (7,457 passed, 8 ignored), as did strict extern classification, tour,
  AI through PT 10400 and LAN through PT 2673/2675. Editor replay through
  step 1557 preserved all 11,049 retained lines of the pre-deletion Linux
  recording. Only 3,478 control rows and one continuation disappeared.
  The frozen comparisons and simulation checks are still running.

- Linux checkpoint `c9575c50f` removes the native list, combo, edit, label,
  status bar, slider, scrollbar and editor shell implementations. Iced now
  reads trigger captions and load status from the editor model. Terrain
  and elevation strokes go to the active editor tab. The WON staging room
  shows chat history, lets the host pick a user and routes Observe through
  the lobby slot model. The legacy Windows presentation bridge no longer
  has exports in the Rust binary. The Rust fixture runs in process.
  Both release builds linked. The Rust gate passed (7,401 passed, 8 ignored),
  including workspace Clippy and formatting. Unsafe and extern checks passed.
  Linux tour passed, AI reached PT 10409 and LAN reached PT 2693 on both
  machines. Editor replay through step 1557 retained 9,358 lines unchanged.
  The raw diff against the pre-deletion Linux run contains 5,169 retired
  control rows and one continuation. The simulation and frozen checks
  for this build are running.
  For the prior checkpoint the simulation matched all 106 comparable
  digests and three effect digests (four cases without a reference). The
  frozen tour passed 8/8, iced 55/70, WON 32/33. The latter difference was
  the Linux interface list in the adapter picker. The iced differences
  were eleven editor views, Game Tools and three Scenario Intro views.
  Investigation continues without changing the reference frames or limits.

- Linux checkpoint 5cbf3ef8c removed legacy controls and moved navigation,
  shortcut handling and music selection toward game ownership. Both release
  builds linked. Rust gate passed (7,399 passed, 8 ignored). Gameplay tour,
  AI and LAN passed (host 2657, joiner 2655). All 106 comparable simulation
  digests and three effects matched, with four unreferenced cases. Editor
  replay retained 9,358 lines. Frozen tour passed 8/8, iced 56/70, WON 32/33.
  Differences remain in 11 editor views, three Scenario Intro pages and the
  platform adapter list. No frozen references or tolerances changed.

- Linux integration 93c0bf942 removes the ee_ui crate and the remaining
  WON dialog and event adapters. Game code owns HUD and editor navigation,
  input, frame locking and hotkeys. Both release builds linked. Rust gate
  passed (7,282 passed, 8 ignored), including Clippy and formatting.
  The gameplay tour, AI (PT 10827) and LAN (2660/2667) passed. Editor
  output matched all 9,358 retained lines from the preceding Linux checkpoint.
  The repository's older editor baseline still includes retired diagnostics.
  All 106 comparable simulation and three effects digests matched. Four
  simulation cases lack references. The frozen tour passed. The remaining
  frozen comparisons are pending. The unsafe ratchet passed at 4,649 total
  occurrences, with 98 C ABI definitions classified (5 foreign, 93 Rust-only).

### Post-deletion checkpoint and E1 handoff

The frozen Linux run on 93c0bf942 finished with tour 8/8, iced 59/70 and
WON 32/33. Game Tools and all four Scenario Intro views passed. The 11
remaining iced differences were the editor, Elevation, Hidden UI, Map,
Terrain, Units and five trigger views. Linux terrain rendering differences
also occurred before migration. The WON host adapter list reflects the
machine's interfaces. The frozen comparison still reports failure. None of
these differences was waived or used to change the reference images or
thresholds.

The view inventory passed with 112 views (99 milestones, 13 exclusions
and 111 golden checks). The WON host inventory and its four tests passed.
The repository census fell from 7,795 to 4,649 non-test unsafe occurrences.
See the [ee_game inventory](ee-game-unsafe.md) for compiler measurements.

`python3 -I tools/port_metrics.py 371d5a075 2e40b6b4c` reported the
following totals, including Rust tests.

| Metric | Start of Phase 3 | After toolkit deletion |
|---|---:|---:|
| Rust lines | 1,150,019 | 990,953 |
| Unsafe occurrences | 9,203 | 5,559 |
| C ABI functions | 371 | 243 |
| Layout checks | 2,319 | 2,200 |

The [winit loop audit](winit-loop-audit.md) covers the subsequent E1/E2 work.
