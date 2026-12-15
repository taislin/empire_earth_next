# Taking over the ee_sim World migration

Round 59, 2026-12-15. The verified code checkpoint is `2a5696491` on
`origin/rust`. The preceding checkpoint was `77477c92c` (round 58; round 57
was `3af16b73a`). Fetch before working.
If the tip has moved, measure it again. This handoff records a checkpoint on
`rust`. The main merge belongs to the coordinator.

## What the owner wants

Keep working autonomously toward **zero implicit access to mutable state in
production ee_sim**. The primary progress measure is the number of static
World access sites. Report runtime frequency and unsafe counts separately
when useful. The owner has asked for six parallel workers where useful, up
to ten. Use separate worktrees from one baseline, assign disjoint files,
integrate centrally, test the combined tree and push verified checkpoints to
`origin/rust`. Leave unrelated local files alone. Never force-push.

Given the same initial state, content, seeds and ordered inputs, independent
worlds should produce the same gameplay state and ordered events each tick.
The game owns the session. A standalone runner should also be able to drive
the simulation without registering a game. Move code across the crate
boundary when necessary. Keep gameplay decisions in the simulation. Supply
external answers as ordered inputs and consume presentation events outside
it. The owner plans immutable render snapshots of a subset of World later.
Keep reads short and defer that redesign.

Read [CLAUDE.md](../../CLAUDE.md) for repository conventions and
[PORTING.md](../PORTING.md#the-checks) for the current Cargo builds and
checks. Older build examples refer to the former C++ build. See
[the input audit](sim-inputs.md) for replay constraints and
[the original threading plan](world-threading-plan.md) for background.

## Establish the baseline

Run from the repository root. Save the starting revision before making edits.

```sh
git fetch origin rust
base=$(git rev-parse origin/rust)
git status -sb
git worktree list
python3 -I tools/port/unsafe_census.py --world-sites ee_sim
python3 -I tools/port/unsafe_census.py --world-sites ee_game
python3 -I tools/port/sim_globals.py --list
rg 'UnitLookup::(Live|Held)\.resolve\(' crates/{ee_sim,ee_game}/src | grep -v assert
```

| Production source measure at round 59 | ee_sim | ee_game |
| --- | ---: | ---: |
| Direct World hooks | 19 | 3 |
| World tokens | 0 | 0 |
| Calls to detected World wrappers | 2 | 0 |
| **World total** | **21** | **3** |
| Separate shared-session count | — | 24 direct + 50 wrapped |
| Explicitly spelled ambient UnitLookup calls above | 0 | 0 |

Across rounds 57–59, the simulation total fell from 38 to 35 to 29 to 21, and
the game total fell from 10 to 8 to 4 to 3 (`shared_direct` 35 to 24,
`shared_wrapped` 52 to 50). The 21 simulation sites split into units 14,
scenario 2, tech 2, cp 1, astar 1 and world 1. Round 58 retired `AreaEdit::run`
and `AreaEdit::run_with`, `UnitEdit::apply`, `ClassQuery::query` and
`rec::with_class_ref`, `rec::unit_player_handle`, `GameGroups::inspect`'s
separate `with_world` hook, and four game hooks (`gamecpp/map_more.rs` and
`sim_world.rs`). Round 59 deleted `cp::Change::apply` (`cp/mod.rs`),
`PendingStore::commit`'s ambient fallback (`units/update_views.rs`),
`herd_game::unit_herd_act` (`cp/herd_game.rs`),
`unit_geom::{geometry, position_of, distance_squared_to_unit_of}`
(`units/unit_geom.rs`), `dm_body::game::Game::default` (`units/dm_body.rs`), and
`gamecpp::records::{edit_unit, with_unit_mut}` (`ee_game/src/gamecpp/records.rs`,
leaving `records::read_unit` as the sole non-registration `World` hook in
`ee_game`), and wired `GroupHost::try_update_world` so `OwnedGroups` executes
`group_obj` mutations without global hooks. Unmigrated `GameGroups`,
`EeUnitsPlayerRefs`, `RecordUpdate::commit`, `uu_cases::read_records`, and
`GoalOrder` / `GoalMutation` `None`-owner fallbacks still reach
`scenario/world_views.rs` via `astar/world_view.rs::RegisteredWorld`, while
`rec::with_world_unit` (`with_unit`, `with_unit_and_class`) retains its direct
`with_world` hook until its remaining callers migrate.
The census follows one level of short,
unambiguous free-function wrappers. Methods, aliases, macros and deeper
call chains can escape it. Trace callers before declaring an access gone.
Moving a hook behind a method or into a new global leaves the problem in place.

The globals scan reports zero ordinary mutable statics, 15 immutable statics
and **one production service**. In
[game_hooks.rs](../../crates/ee_sim/src/world/game_hooks.rs), the process-wide
`HOOKS: OnceLock<GameHooks>` gives callers a registered `GameWorld`. The
registration stays fixed while the World it exposes can change. Follow the
game side in [sim_world.rs](../../crates/ee_game/src/sim_world.rs). The
test-only thread-local World can mask missing dependencies. Run the standalone
test separately without enabling `test-world`.

## Start round 60

Round 59 threaded explicit `GameWorld` owners across `cp::Change::apply_in`,
`ActionReads` and `PendingStore::commit`, `unit_geom::*_in` / `*_for`,
`dm_body` / `dop_*` / `tile_sight_host` / `uu_ffi`, `GroupHost::try_update_world`,
`rec::{with_unit_in, with_unit_and_class_in}`, and `ee_game` unit edits and
`GameGroups::for_owner`. Some callers still reach fallbacks. Inspect the actual
changes with `git diff 77477c92c 2a5696491 -- crates/ee_sim crates/ee_game`.

Start with the first row. The other rows are independent starting points for
parallel work. Paths are relative to `crates/ee_sim/src` unless indicated.

| Area | Next change and behavior to preserve |
| --- | --- |
| Computer players | Migrate the remaining `cp::Selection::read` callers across `cp/` and `ai/` to `Selection::read_in` and delete `Selection::read` in `cp/mod.rs` (zero `World` hooks left in `cp/`). |
| Tech store | Add `tech::store::{with_in, with_mut_in}` (`tech/store.rs`), thread `&dyn GameWorld` / `&TechStore` across `tech/` and `world/tech_view.rs`, and gate `store::{with, with_mut}` to tests (zero production `World` hooks left in `tech/`). |
| A* area objects | Add borrowed `&World` inspectors (`inspect_area_in`, `inspect_continent_in`, `inspect_sector_in`) and `&mut World` mutators in `astar/objects.rs`, migrate `astar/` callers, and retire `objects::with_area_object`'s production hook (zero `World` hooks left in `astar/`). |
| Unit queries and records | Thread `GameWorld` into `UnitQueries::inspect_target` (`units/unit_queries.rs`), `RecordQuery::live` (`units/cu_records.rs`), and `eu_more::Game` (`units/eu_more.rs`). |
| Unit steps and `rec` wrappers | Add `UnitStep::for_owner` (`units/step.rs`) and migrate `UnitStep::live` and `rec::{with_unit, with_unit_and_class}` callers across `units/`. |
| Game unit reads | In `ee_game/src`, migrate all remaining `gamecpp/records.rs::{read_unit, try_with_unit, with_unit}` callers to `*_in` with explicit `&WorldCell` owners and delete `read_unit` (leaving only `sim_world.rs`'s two `GameHooks` registration lines in `ee_game`). |

Prefer a borrowed World or the fields needed by a leaf. Where a callback can
re-enter, use the supplied owner for a short read, release the borrow, make
the callback, then re-resolve any affected IDs before writing. Never acquire
the World again inside an active borrow. Keep the nested-access guard.
Do not stash the owner in World, a static mutex, TLS, a registry or a hidden
callback. Delete obsolete wrappers once their last callers migrate.

Add a regression with two independent worlds using the same IDs. Exercise
reload, retirement or re-entry when applicable. Before declaring the boundary
complete, remove the global registration dependency and compare ordered
events and future ticks for interleaved worlds, including after save/load.
Audit remaining game callbacks and published addresses for implicit inputs.
Zero counted sites alone cannot demonstrate determinism.

## Verify the combined tree

The following Linux examples assume an existing data tree. On the handoff
host the main working directory has `build/data-root`. In a fresh worktree
point `EE_GATES_TREE` at that existing absolute path. Check free space before
starting captures. Use unique run names and remove only your own capture
directories after inspecting results. Transport alone can take about 18 GB.

```sh
export EE_GATES_TREE="$PWD/build/data-root"
export CARGO_TARGET_DIR="$PWD/build/rust"
export PYTHON=python3 SDL_AUDIODRIVER=dummy
python3 -I tools/port/unsafe_census.py --ratchet "$base"
python3 -I tools/port/sim_globals.py
python3 -I tools/port/test_sim_globals.py
cargo test -p ee_sim --test standalone_world
xvfb-run -a python3 -I tools/rust_build.py gate
python3 -I tools/build_game.py -j 5
python3 -I tools/build_game.py --test-profile -j 4
EE_GATES_EXE="$PWD/build/game-test/ee-aoc" bash tools/gates.sh
python3 -I tools/scenario_check.py --name r60sc --data "$EE_GATES_TREE" --jobs 2
python3 -I tools/sim_editor.py --data "$EE_GATES_TREE" --exe "$PWD/build/game/ee-sim"
python3 -I tools/sim_oracle.py saveload r60sl --seeds 2 --at 2100 --jobs 1 --clean --data "$EE_GATES_TREE"
```

Run each capture before checking it. A successful simulation exit can still
produce different digests. These commands cover the previous tech-cost regression.

```sh
python3 -I tools/sim_capture.py run r60units --profile units --seeds 2-7 --jobs 2 --data "$EE_GATES_TREE" --exe "$PWD/build/game/ee-sim"
python3 -I tools/sim_capture.py check r60units --profile units --seeds 2-7
```

For nested World panics use `RUST_BACKTRACE=1` and one job. The historical
units crash occurred around game second 300. The Meat Grinder failed at
startup and Carrier Strike also reproduced the scenario bug. Preserve the
first failing log and compare with the starting revision. Do not change
goldens without the owner's approval.

**Round 59 evidence.** Linux release and test builds, Rust gate, nine
standalone tests (exercising `group_obj::new` / `add` / `clear`,
`unit_geom::position_of_for` and `rec::with_unit_in` across two worlds without
global hooks), 3,693 passing ee_sim tests with one ignored, 17 Python guard
tests, `won_host_coverage.py`, the unsafe and globals ratchets, 28/28 scenarios,
editor (9,358 lines), rendering/input tour, two-AI Hard game (`classic_lua` /
`classic_lua`, time-cap PT 13,854, alive_computers `[2, 3]`) and LAN
(`host=2659 joiner=2658`) passed. Seed 2 save/load matched identically for 686
ticks after loading at 2,100 seconds. Units seeds 2–7 matched all 505 available
goldens, including TCST (147 digests without a golden). Groups, scenario,
oracle (106 digests, including UUTL after restoring kind-40 capture in
`ScopedExploreHost::owns_lighthouse`), effects (3 digests), calamity (111
digests) and placement (2 digests) passed on seed 2. Native Windows execution
was not tested.

**Before main.** This was a focused checkpoint. Follow the full matrix in
[The checks](../PORTING.md#the-checks) on the new tip, including late,
transport, the other capture profiles, both save/load runs, data checks and
UI tours. Report exact coverage and any missing checks to the coordinator.
Fetch again before publishing, confirm `origin/rust` is an ancestor of the
tested commit, push that commit to `refs/heads/rust` and verify the remote
SHA. If the remote advanced, integrate the new changes and retest.
