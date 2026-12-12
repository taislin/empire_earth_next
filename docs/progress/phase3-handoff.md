# iced Phase 3 and the renderer lanes: handoff (2026-12-11)

> **2026-12-12 update.** This is the original handoff. See the [toolkit deletion results](iced-phase3-plan.md#post-deletion-checkpoint-and-e1-handoff), [ee_game unsafe inventory](ee-game-unsafe.md) and [winit transition](winit-loop-audit.md#desktop-implementation) for current work.

Written for: the agent who takes over coordinating iced Phase 3 and the renderer work on Windows.

Source: `rust` after the p3-3b merge (this document is committed on top of it). On `21e98d8b1`, the tip before
p3-3b, the coordinator ran `gates.sh` (GATES PASS: tour; ai-game time-cap, alive_computers [2, 3], classic_lua x2;
lan-game), the oracle capture (106 digests equal, 4 without a golden) and the effects capture (3 equal). The plan is
[iced-phase3-plan.md](iced-phase3-plan.md): its "The pattern", "Checks for every lane merge", "Owner decisions" and
"Log" sections are the reference, and every lane below has a log entry there and a PORT_LEARNINGS section. The renderer
work is in [renderer-simplification-plan.md](renderer-simplification-plan.md) (R4 step 5, parts 1-7).

---

## 1. How the work ran

- One coordinator (the previous session) ran up to six lanes, each an agent in its own worktree
  (`../empire_earth_next-<lane>`, branch `<lane>`, made from `origin/rust`). A lane pushed its branch and reported; it
  never merged into `rust` itself.
- The coordinator merged each lane into `rust` with `--no-ff`, in the main checkout (disk: a fresh worktree per merge
  rebuilds everything):

  ```bash
  git fetch -q origin && git checkout -q -B X-merge origin/rust
  git merge --no-ff -q <lane tip> -m "Merge X: ...

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
  # docs conflicts: python -I tools/port/pl_union.py FILE && git add FILE  (PORT_LEARNINGS, the plan log)
  # code conflicts: resolve by hand, keeping both lanes' behaviour; or abort and hand the merge back to the lane
  ! git grep -qE "^(<<<<<<<|>>>>>>>|\|\|\|\|\|\|\| )" && git commit -q --no-edit   # marker check BEFORE the commit
  export CARGO_INCREMENTAL=0
  python -I tools/build_game.py -j 10 && python -I tools/build_game.py -j 10 --test-profile
  cargo clippy -q --workspace --all-targets --target-dir build/rust -- -D warnings
  python -I tools/port/unsafe_census.py --ratchet origin/rust
  git fetch -q origin && git merge-base --is-ancestor origin/rust HEAD && git push -q origin X-merge:rust
  git checkout -q rust && git merge -q --ff-only origin/rust && git branch -D -q X-merge
  ```

  After a hand-resolved code merge, also run `cargo test -p ee_game --lib`, `gates.sh` and the oracle. The EE-SIM
  captures are two steps, a run then its check (`check` alone finds no captures and reports `got ''`):

  ```bash
  python -I tools/sim_capture.py run NAME --profile oracle --seeds 2     # then: check NAME --profile oracle --seeds 2
  python -I tools/sim_capture.py run NAME2 --profile effects --seeds 2   # then: check NAME2 --profile effects --seeds 2
  ```
- Lanes ran their own full checks (the plan's "Checks for every lane merge": builds, `rust_build.py gate`, the census
  ratchet, `gates.sh`, `iced_compare --reference`, EE-SIM's oracle and effects runs, the harness selftest when
  `tools/harness/` changed) and reported numbers. The owner's standing guidance: merge soon, finish longer checks later.
- An agent whose context passes about 600k tokens stops working reliably: give the next step to a fresh agent with a
  full brief (the earlier lanes' prompts are a good template: scope, the pattern, rules, checks, machine notes).
- `main` takes a `rust` tip only after the full check (gates included); that has not been done for this batch.

## 2. Where Phase 3 stands

18 of the plan's 29 screens are model-backed (no toolkit form; `iced_ui::nav` screen stack; state in `nav::Model` or a
screen model; `MODEL_BACKED` in `tools/harness/fixture_game.py`):

| Lane area | Model-backed |
|---|---|
| P3-1 front end | main_menu, single_player, game_tools, campaign, custom_campaign, campaign_scenario, scenario_intro, file_picker (forms 13, 4, 20), save_game (3) |
| P3-2 game setup | civ_choice, civ_builder (7, 15-17), random_map (26), settings (5) |
| P3-3 in game | chat_log (29), pause_menu (28), chat_input (18), diplomacy (27) |
| P3-5 editors | campaign_editor (24) |

Also done:
- **P3-6, the lobby:** every dialog in the game is asked with a continuation and every status wait is begun; the lobby is
  driven from the game's pump and its events come from `window_pump`; the wait filter, `ModalPumpState` and
  `set_dialog_input` are gone; no game code runs a nested WON loop. lan_lobby's tab, help page and options and
  won_staging's bottom tab and game type are models (the WON GUI controls only mirror them).
- **P3-5 step 0:** every scenario-editor control works from iced; the editor rows' frozen B were re-frozen under the
  owner's 2026-12-11 approval ("no worse vs A").
- **P3-0:** the reference gate (`tests/iced_references/`, `iced_compare --reference`, `gates.sh --iced`), its flakes
  fixed deterministically; the iced exercise passed 71/71 on p3-3a's tip.
- **Renderer (r4dl to r4dl5):** every effect kind, scene and media load records into a typed `DrawList`; the `Raster`
  trait is deleted (`DrawList::replay` into the raster table, a concrete `BatchRecorder`, `log_lines`).

## 3. Open work, in order

1. **The HUD (form 11, XL).** On `rust` (p3-3b): `iced_ui/hud_model.rs` holds the status box's side channel and the
   icon bar, read by `LiveHudHost`; the chat log closes on a click outside again; the toolkit manager skips a covered
   top form's mouse pass (`EeUiManager::set_top_covered`, set by the screen stack). Everything else in the HUD still
   reads form 11's controls: labels, visibility (with entity groups), rects, pressed, the bars' values / value labels /
   enabled, the command buttons' icons, dither and queue counts, the portrait, help ids and the help strip, the
   minimap, covering rects, background states; clicks are still synthesized mouse slots.
   - **`origin/p3-3b-hud-model-wip`** (not merge quality) moves labels, bars and the button and portrait faces into the
     model through writer hooks (`hud_label_written`, `hud_bar_written`, `hud_button_written`) with a temporary
     `EE_HUD_MODEL_CHECK` cross-check and TRACE lines. It fails because the hooks key labels by the control's `mIndex`,
     which for most form-11 labels is not its index in the form (5 of 116 label writes matched in a 30 s tour). Key by
     each writer's own control index (the main form's ops and the status box's calls have one); never by a control's
     address. ee_ui writes the help strip and the constructor texts itself, which no ee_game hook sees.
   - Then the plan's order: clicks as model events, the minimap, and last the world view (`ro_views.rs`,
     `render_object.rs`'s SelectUnits from control 28; form 11 also carries the world view's input). render_compare's
     `ui-world2d` box select (fails on A and B with the iced HUD pinned off) belongs there. `EE_GX_STATS` before and
     after has not been measured yet.
2. **P3-1 step 7, the splash (23).** Branch `origin/p3-1c-s7` (9ad04604a): compiles, its unit and golden tests pass,
   never run in a game, not merge quality. Merge `origin/rust` into it (it conflicts with p3-3a: `menus_ffi`'s
   event-form `SHOW` routing is redundant with p3-3a's top-form `SHOW`), then the tour's splash milestone, the fixture's
   splash/load hold, the splash leaving when the game form arrives (`swap_toolkit_form`), and multiplayer rows.
3. **P3-1 step 8, modal_dialog.** Not started. Wide fan-in (`dialog.rs`, `shells_dialog`, `ui_make.rs`, every
   `Display*` caller); the callbacks go with the dialog request. The save screens' delete question's callback carries no
   data today and deletes from the screen pushed last.
4. **P3-4, post_game.** Not started; its step that opens form 33 can now go through the screen stack.
5. **P3-5 steps 2-5.** One editor model for scenario_editor / editor_subscreens / editor_triggers (`editor_form.rs`'s
   63 atomic slots, `EDITOR_TABS`, `editor_actions_host.rs`; `sim_driver/sed_host`'s accessors need a production home,
   `fixture/poll.rs` uses them; move `sed_digest`'s and `sim_editor`'s goldens into the model's tests first), then the
   sub-dialogs off the form, editor_triggers' detail rects as Rust layout constants, and deleting the dead Map / Areas /
   Groups sub-dialogs.
6. **P3-6 steps 6-7.** won_internet (decided: port its logic, the test profile feeding the views), then splitting the
   mixed modules so the GUI half is left for P3-7.
7. **P3-7, the deletion.** Starts when every screen is model-backed with no off path. Its list is in the plan, plus:
   the WON GUI mirrors (tab control, browser component, options check boxes, BottomTabCtrl, Game Type combo); the
   test-only `EeWonWm::do_dialog` / `message_loop`; DialogLogic's nested halves and the old composites kept for driver
   worlds; the random-map lobby's unreachable ACTIVATE_SERVER / ACTIVATE_CLIENT (kept only because golden_lobby_form's
   later cases depend on them: they go when that golden is retired, never by re-recording it from Rust output).
8. **Renderer, part 6 leftovers.** Type the raster table's raw-pointer entries (`draw_text` / `label` text as `&[u8]`,
   `bar_set` with `BarSlot`, `screen_lines` a slice; only `ro_raster.rs` calls the ee_game side), then the glue split
   (`rast.rs` the 2D calls and the scene accessor, `ro_models.rs` the recorders, `ro_raster.rs` the table). Before
   P3-7: re-baseline render_compare with iced on (plan in the renderer doc; prove equality outside named UI boxes).
9. **Then:** winit E1/E2 (docs/progress, MODERNIZATION_PLAN).

## 4. Open problems

- **The `saveload` oracle diverges after a load** (seed 2, save at 1000 s: the first tick after the load differs in
  `oos` and `units`). Not Phase 3: it is bad at 3aa929721 (r45f) and good at 7d97be17a (2026-12-08). The first bad
  commit is among about 14 first-parent merges, likely the sim-burndown waves 1-4 (06dcf2598, 1e46a0d70, bee807d73,
  60de2addb + e911f0453), simfix1 (6070fe331) or fix-scen-records (90c3f077f): `git bisect start --first-parent
  3aa929721 7d97be17a`, about 4 EE-SIM builds. Lead: eleven units' animation frame and `BOUNDED` (bounded path tiles)
  differ right after the load, exactly what `units::dop_load::live_apply` restores at the first tick; either the
  `game_hooks::after_load` closure from `dop_contacts::register_live_state` no longer runs, or its guard
  (`EE_UNITS_DOP_IS_WORLD_UNIT`, `game_hooks::world_unit(id) == unit` in `cu_view.rs`) fails. Log in `live_apply` and
  `register_live_state` (a file, not stderr: EE-SIM swallows it). Repro: `sim_oracle.py saveload --seeds 2 --at 1000`.
- **The oracle reference is stale:** `sim_oracle compare ref` reports DIFFERS on the `Data\ai` folder hash (data/ai
  changed after the Dec 4 reference) and the AIPROF timings. Compare digests and outcomes; retake `ref` on a settled tip.
- **`tools/sim_editor.py`'s expected output** (2026-11-30) no longer matches: a 13th map type and one more combo per
  Players row, from changes outside the lanes. Owner or coordinator decides whether to re-baseline it.
- **Reference gate timing under load:** `gates.sh --iced` has been green only intermittently on this machine:
  `iced_compare`'s 900 s session timeout (pass `-- --timeout 2400`, a session limit, not a parity limit), the tour's
  `gameplay` drift near 0.10, diplomacy's drift exactly at its 0.10 limit (a regression to fix if it goes over, not a
  limit to raise), `chat-input-observer` text drift (seen twice).
- **WON compare on p3-6i's tip was 31/33 twice**, a different pair each run (host-dialog-add-friend, host-pause-menu-mp,
  joiner-lan-screen, joiner-lobby-open), each passing in the other run. Check `host-pause-menu-mp` on `rust` alone on a
  quiet machine: it captured the "Waiting for players" splash, and the pause menu became model-backed in p3-3a.
- **A graphics-thread stall after the civilization builder closes** (p3-3b, twice in tours of an earlier tip, one of them
  the gates' tour): no frame after "layers [Hud]" while the sim and UI threads ran on. Not reproduced since; cause
  unknown. P3-2's one-off "no new frame presented" after the in-game builder was dismissed looks like the same thing.
- **Never point two checkouts at the same cargo `--target-dir`:** a build from another worktree overwrote a checkout's
  rlibs and staged exe and silently linked the other checkout's `ee_ui` (p3-3b; in PORT_LEARNINGS).
- **Blank main menu after the 1024x768 switch** (once, not reproduced in many runs since): the pump now logs
  "iced: stack [...] published" next to the graphics thread's "iced: layers"; the next occurrence shows which side
  stalled.
- **Known flakes under load:** ee_render `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` (can abort the test
  binary with STATUS_STACK_BUFFER_OVERRUN; `rust_build.py gate` stops at the first failing crate, so use
  `cargo test --workspace --no-fail-fast` to see the rest), ee_net's socket tests, ee_won_net `golden_asyncop`, the
  intermittent row-814 strip in renderer captures (shown on A too: the old HUD's first frames).
- **Legacy scripts:** `save_load.py` and `scenario_game.py` click by `control_for` (rva) and cannot click the
  model-backed forms 3, 4, 13, 20; outside the gates.

## 5. Rules that bind every lane (owner decisions; see the plan and the memory notes)

- Opus only for agents. Merge, never rebase; never git stash; never push to `upstream`; fetch before pushing. Commit
  messages end with the co-author line. Agents never edit CLAUDE.md.
- iced: near-exact parity with the original; never loosen a gate or a frozen reference; frozen A is never replaced; a B
  re-freeze needs an `Owner-approved:` line (the owner's rule of 2026-12-11: only rows whose non-text distance to A did
  not grow). Fixtures may force a state if A and B see the same. No .cfg layouts. Reference PNGs live in git.
- No addresses as handles (no `usize` holding a C++ object: use typed owners such as `gamecpp::OwnedPtr`), no new
  global mutable state, no `repr(C)`, no new unsafe, no census laundering (never rename a parameter to dodge a
  heuristic: type it).
- WON goldens by reach: Internet-only code keeps its goldens (re-record only after a test proves the same ops);
  LAN-reachable code is proven by the LAN game and the captures. Test drivers die with their class, their golden moved
  into Rust first.
- Renderer changes are pixel-neutral unless the owner approves a visible change.
- Keep each file's line endings (several are CRLF in git; `cargo fmt` can turn a whole file LF).

## 6. Housekeeping

- Worktrees left: `../empire_earth_next-r45h` (37.6 GB; the 4x-texture
  evidence in `build/render_compare/cmp-pack2/`, kept until the owner has looked), `../empire_earth_next-benchfmt` (not
  this session's), and an empty `../empire_earth_next-p3-1` folder that was still held open (git no longer tracks it;
  delete it). Don't touch `.claude/worktrees` or the antigravity worktrees.
- Disk is the binding constraint with several lanes: the main checkout's `build/rust` grows past 60 GB (delete
  `build/rust/debug/incremental` when nothing builds there; run cargo with `CARGO_INCREMENTAL=0`). Each lane worktree's
  `build/` is 10-20 GB.
- Harness sessions go through `python -I tools/harness/slot.py run --owner <lane> -- <cmd>` (3 slots), with
  `EE_GATES_TREE=C:\Users\max\Desktop\empire_earth_next\build\open_data\tree` for lanes without a tree.
- `main` has not taken this batch: before it does, the full check on a `rust` tip (both builds, `eedata check`,
  `gates.sh`, the Phase 3 checks), then merge `main` back into `rust`.
