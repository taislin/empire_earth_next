# Removing simulation globals

The target is zero mutable global state in `ee_sim`, including static locks, atomics and thread-local storage. Give persistent game state to the world and temporary buffers to the operation that uses them. Pass those owners explicitly through the call chain. Release any borrow before a callback that can re-enter the simulation.

## Tracking

Run `python3 -I tools/port/sim_globals.py --list` to locate declarations and `python3 -I tools/port/sim_globals.py --ratchet origin/rust` to compare changes. Pull requests check for growth in either mutable or unclassified production storage. The source scan does not expand macros or resolve arbitrary Rust types. Review opaque types, callback registrations and storage hidden behind helpers manually. Tests and examples have a separate count.

Keep tracking indirect access with `python3 -I tools/port/unsafe_census.py --ratchet origin/rust`. Moving state into a world still leaves work wherever the caller looks up the current world. The [world threading plan](world-threading-plan.md) describes how to pass references through callers.

| Checkpoint | Mutable production | TLS | Mutex or indirect mutex | Atomic | Ambiguous | Test and example mutable | Indirect world sites in sim |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline at e9dfe114d | 143 | 95 | 20 | 28 | 1 | 31 | 1,683 |
| 15 at bd27b0bd7 | 108 | 88 | 8 | 12 | 1 | 29 | 1,651 |
| 16 at 9426f6bd0 | 47 | 35 | 3 | 9 | 1 | 27 | 1,651 |
| 18 at 88feacf38 | 3 | 1 | 2 | 0 | 0 | 26 | 1,610 |
| 19 at d92823f75 | 0 | 0 | 0 | 0 | 0 | 27 | 1,610 |
| 20 at e48b1b92e | 0 | 0 | 0 | 0 | 0 | 1 | 1,610 |
| 21 at 34c71a95e | 0 | 0 | 0 | 0 | 0 | 1 | 1,532 |
| 22 at eca2c6970 | 0 | 0 | 0 | 0 | 0 | 1 | 1,494 |
| 23 at b233f5260 | 0 | 0 | 0 | 0 | 0 | 1 | 1,421 |
| 24 at 11258bee1 | 0 | 0 | 0 | 0 | 0 | 1 | 1,023 |
| 25 at 28fa137b5 | 0 | 0 | 0 | 0 | 0 | 1 | 1,012 |
| 26 at 7ef0a96a5 | 0 | 0 | 0 | 0 | 0 | 1 | 1,001 |
| 27 at 262022005 | 0 | 0 | 0 | 0 | 0 | 1 | 991 |
| 28 at bf90af43f | 0 | 0 | 0 | 0 | 0 | 1 | 980 |
| 29 at d18fc3a01 | 0 | 0 | 0 | 0 | 0 | 1 | 971 |

Counts use the checkpoint 19 scanner on each revision. It now follows local struct fields. The earlier scan missed the static combat capture array containing six mutexes. This increases the historical count by one declaration.

## Checkpoint 15

World ownership now covers patrol IDs, sound alternation, AI session data, scenario controls, technology epochs, path waiters, terrain fallback and unit diagnostics. Combat and network messages read simulation facts without the previous StoreHost and UnitOrders dispatch tables. The AI registration still exposes a weak session reference for reentrant callers. It counts as mutable until those paths receive the session explicitly. The effects trait registration remains unclassified.

Linux ran 7,587 tests with eight ignored. Both release configurations built and Windows cross-Clippy passed in both configurations. The live tour, AI game, LAN, editor and campaign reopen passed. The iced tour covered 26 forms and 70 milestones. Editor output matched all 9,358 lines. Seed 2 matched 106 simulation and three effects digests, with four additional simulation digests lacking a reference.

## Checkpoint 16

Lua allocator state owns the AI host. Each operation owns temporary unit lists, class buffers, geometry records, load cursors and preview data. A recording now owns its file, per-thread filters, placement scopes and economy tick ownership. It survives game resets. AI and recording callbacks still reach these owners through the weak registration.

Linux ran 7,601 tests with eight ignored. Both release builds, Windows cross-Clippy, live gameplay, LAN, editor, campaign reopen and all 70 UI milestones passed. The editor matched 9,358 reference lines and seed 2 matched 106 simulation digests with four lacking a reference. Effects replay exposed an early hold applied to the fallback recording. Applying the hold after world registration restored all three effects digests and byte-for-byte equality with checkpoint 15. The startup fix was checked with a release simulator rebuild and strict Linux Clippy.

## Checkpoint 18

Worlds own the path manager, search state, unit IDs and clearing state. Tile walks and contact callbacks take local snapshots. Each WorldAccess checks its own borrows. The game synchronizes its existing WorldCell and retains the outer frame and tick guards. A live replay caught a nested lookup when resolving gather goals. Planning now uses the already borrowed world for both IDs. A regression test covers that path.

## Checkpoint 19

Startup passes the AI session directly to callers. Combat capture belongs to the recording. The weak registrations and implicit production fallback world are gone. Legacy recording producers can still request the active stream through the game callback. This copies the recording handle independently of a state borrow. Mine depletion and waypoint insertion also avoid borrowing the same world twice.

The production scan finds 20 write-once declarations for configuration, immutable tables and callback registration. The game still owns synchronized state. Calls through its registered functions can reach that state. The 1,610 indirect sites are a separate measure of remaining work to pass explicit world references.

## Checkpoint 20

AI, pathfinding, combat, unit, scenario, terrain and technology tests now own their fixtures or use a test world. The only mutable test declaration is the thread-local `TEST_WORLD` in `world/game_hooks.rs`. The absolute check in `python3 -I tools/port/test_sim_globals.py` rejects all other mutable or unclassified declarations. The ordinary game dependency graph excludes `test-world`. Explicitly enabling that feature, including via `--all-features`, brings in the fixture.

Disabling the fixture at checkpoint 19 caused at least 262 library tests to fail before a second panic during cleanup aborted the run. Start with unit stores, technology and scenario tests when converting the remaining callers. Pass local owners to setup, operations and cleanup together. Keep the fixture visible in the census until the downstream game and renderer tests also work without it.

The zero count applies to mutable global storage in the simulation crate. For example, individual AI sessions, recordings and path modifiers still use their own locks to communicate across threads.

### Verification

Linux passed 7,655 workspace tests with eight ignored, plus the four standalone tests without the fixture feature. Both release builds, strict Linux Clippy and Windows cross-Clippy in both configurations passed. The live tour, AI, LAN, editor, campaign reopen and all 70 UI milestones passed. Editor output matched 9,358 lines. The seed 2 simulation and effects recordings matched checkpoint 16 byte for byte. All 106 simulation and three effects reference digests matched, with four additional simulation digests lacking references.

The renderer and GX tests now share one test-only GPU guard through device teardown. A previous native Linux job crashed during concurrent initialization. The cause remains unconfirmed. Three additional eight-thread runs of all 919 renderer tests passed locally.

## Checkpoint 21

Simulation access fell by 78 sites across unit initialization, host dispatch,
players and AI. The remaining 1,532 comprise 322 direct hooks, 289 token
lookups and 921 wrapper calls. These are source counts. One lookup in a
loop can run many times. The game has 222 sites and the renderer has 12.

Unit lookups inside an existing World borrow now use the supplied arena.
The path manager detaches cancelled searches before calling the release
handler. It defers recycling an active machine until its callback finishes.
Regression tests cover the next queued unit surviving same-unit cancellation
and the machine being released only once.

## Checkpoint 22

The simulation has 312 direct hooks, 278 token lookups and 904 wrapper
calls. Game code has 214 indirect accesses and rendering has 12. Across
the three crates, the count fell by 46 to 1,720.

Load ordering now borrows the unit arena once for the sort. A regression
test supplies a separate arena to catch accidental global lookups. The
computer player reads or edits fields within a limited scope and takes a
snapshot before callbacks. Camera, minimap and editor queries reuse the
World supplied by the caller.

## Checkpoint 23

The simulation has 307 direct hooks, 238 token lookups and 876 wrapper
calls. The game and renderer remain at 214 and 12. The total fell by 73
to 1,647 across the three crates.

AI, pathfinding, player upgrades and placement now reuse the caller's
views or take scoped snapshots before callbacks. The unit class host
applies typed edits to a supplied World. Group validation reads all 22
slots together. Saving still preserves duplicate slots and the last
matching hot key.

Goal construction, scenario state and queries pass the generational key
directly. The goal arena reads kind and ID together and restores the
counter and provisional ID in one borrow when loading an empty goal.

## Checkpoint 24

The primary measure is the number of indirect World access sites. Across
the three crates it fell from 1,647 to 1,213, a reduction of 434 (26.4%).

| Crate | Direct hooks | Token lookups | Wrapped calls | Total |
| --- | ---: | ---: | ---: | ---: |
| ee_sim | 307 → 306 | 238 → 164 | 876 → 553 | 1,421 → 1,023 |
| ee_game | 32 → 32 | 56 → 41 | 126 → 105 | 214 → 178 |
| ee_render | 10 → 10 | 0 → 0 | 2 → 2 | 12 → 12 |
| All | 349 → 348 | 294 → 205 | 1,004 → 660 | 1,647 → 1,213 |

The biggest change was in `units/cu_view.rs`, down from 310 to 75 sites.
The dispatcher decodes plain record operations before borrowing the World.
The operation then reads or edits the supplied records. Unit-class edits
can share an exclusive borrow across related fields. The fallback
`apply_unit_edit` is a free function so the census also counts callers
that still need a borrow. The earlier method escaped that check.

AI bindings reuse a read token. Herd checks, placement ghosts, unit save
and restore, player utilities and game order lookups use scoped views or
snapshots. Unit-set loading finishes file reads before replacing and
linking the records together. Callbacks that can re-enter the simulation
run outside the borrow.

### Runtime measurements

Consolidating dispatch can remove many source sites while still taking
one borrow per operation. To measure the effect separately, run the
Linux release `ee-sim` with `ee_game/test_profile`, Hard difficulty,
no cheats or capture, one process per seed and a 600-second game limit.
In a separate build, count calls to the production `with_world_at` and
`with_world_mut_at` functions in `ee_game/src/sim_world.rs` from startup
through the final sample in `sim_driver/driver.rs`. Exclude recording
probes. The temporary counters are absent from the shipping code.

| Seed | Reads before | Reads after | Writes before | Writes after | Fewer calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 160,775,742 | 159,757,549 | 27,910,933 | 26,912,145 | 2,016,981 |
| 3 | 152,566,212 | 151,583,953 | 26,520,546 | 25,568,825 | 1,933,980 |

The two runs fell from 367,773,433 to 363,822,472 calls, down 1.07%.
Both revisions reached PT 9,604 and 600,250 game milliseconds on
each seed. The reports matched on all 21 samples per seed and all
other fields excluding wall-clock timings. These counts measure
access frequency. They do not establish a speedup.

A second pass sampled every 997th read and write independently, grouped
by the caller location recorded by the game. The two reads in
`units/rec.rs` together accounted for about 41% of all sampled accesses
on each seed. Start with callers of `unit_view` and `with_unit` that can
reuse a World via `unit_view_in` and `unit_in`. The next largest read
was `world::unit_class::class_handle_at` at roughly 7%. These percentages
describe where to investigate. Some callers still need an initial borrow.

### Verification

Linux passed 7,722 workspace tests with eight ignored, strict Clippy,
formatting and both release builds. Windows cross-Clippy passed for all
eight crates and all targets with and without the test profile using
the existing Lua override. Production simulation globals remain at zero.

The 2,700-second simulation matched all 106 available C++ digests.
Four lacked a reference. Against checkpoint 23, all 10,714,614 records
outside TNMT matched byte for byte in order. All 34 TNMT records also
matched in their own order, with 26 appearing at different positions
among the other records. The effects capture and the 9,358-line editor
output matched checkpoint 23 byte for byte. All three effects digests
matched the C++ reference.

The tour, editor and LAN exercises passed. Host and joiner finished at
PT 2,662. The first graphical AI exercise exited with SIGSEGV during
early play. It passed on the same binary in the original slot, in
another slot and under GDB. One additional run timed out waiting for
form 7 to close while the game log advanced beyond 960 game seconds.
The next run in that slot passed. Neither the crash nor the timeout
has a confirmed cause. The iced exercise passed all 70 milestones
across 26 forms and 90 clicks.

## Checkpoint 25

This round targeted repeated World calls in the simulation loop. The
source count fell from 1,213 to 1,202. In `ee_sim` the 1,012 remaining
sites comprise 297 direct hooks, 164 token lookups and 551 wrapper calls.
The game and renderer stayed at 178 and 12. The simulation still has
zero mutable production globals.

### Changes

- Unit updates copy the live unit identity before calling the host.
  Three paths previously constructed an empty World that the host ignored.
- Animation reads the unit, class and stats together, then releases the
  borrow for the graphics lookup. Foundations keep their ordered host
  calls. A single edit advances the active orbitals.
- AI steps read the command, timer, goal and unit identity together.
  They refresh the state after callbacks. Physics, group and goal
  processing now combine related reads and skip idle work.
- Unit geometry resolves both distance operands in one World. Player
  sweeps keep temporary state in the simulation driver. Formations and
  map generators use scoped reads or owned data across callbacks.

### Measurement

Repeat the checkpoint 24 experiment on both revisions. For each read
and write counter, separately sample one call in 997. In the probe
build only, mark unit-view, unit-record, ID and class lookup helpers
in `units/rec.rs` and `world/unit_class.rs` with `#[track_caller]`
to identify their callers. The per-game counters start at process
startup and end at the final simulation sample. Both builds use the
same sampling. Counts can vary slightly across runs. These figures
measure World entries, not elapsed time.

| Seed | Reads before | Reads after | Writes before | Writes after | Fewer calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 159,765,807 | 104,932,941 | 26,912,142 | 22,038,582 | 59,706,426 |
| 3 | 151,592,339 | 99,282,829 | 25,568,832 | 20,685,805 | 57,192,537 |
| 4 | 159,100,096 | 103,925,658 | 26,782,255 | 21,918,402 | 60,038,291 |
| 5 | 155,914,273 | 102,781,953 | 25,632,183 | 20,754,750 | 58,009,753 |

The original pair of seeds (2 and 3) fell from 363,839,120 to
246,940,157 calls. The additional pair (4 and 5) fell from 367,428,807
to 249,380,763. Both pairs showed a 32.13% reduction when rounded to
two decimal places. The four games together saved 234,947,007 World entries
(731,267,927 to 496,320,920). Each game reached PT 9,604 at 600,250 game
milliseconds. All 84 samples and every other non-timing field matched
the baseline.

### Remaining traffic

A separate pass on seeds 2 and 3 propagated caller locations through
the goal, class, unit and step helpers. These were the largest individual
sites in that sample. The shares are estimates of all reads and writes
combined.

| Caller | Sample hits | Share | Next investigation |
| --- | ---: | ---: | --- |
| `goal_obj::goal_base` | 11,885 | 4.8% | Reuse the goal snapshot within each callback-free sequence. |
| `pm_host` implementation of `with_cx` | 9,451 | 3.8% | Group adjacent physics field reads. |
| Unit lookup in `uc_view::base` | 9,363 | 3.8% | Identify remaining statements that can consume a shared unit view. |
| `UnitView::next` | 6,779 | 2.7% | Pass the World to list walks that can use `next_in`. |
| AI trigger lookup | 6,736 | 2.7% | Check whether subsequent conditions can share the trigger data. |

### Verification

Linux passed both release builds, 7,740 workspace tests with eight
ignored, strict Clippy and formatting. Windows cross-Clippy passed for
all eight crates and all targets in both configurations with the existing
Lua override. The only change after the measured revision `0c94e8764`
was a test fixture initializer. Its focused test passed again.

The 2,700-second replay matched the 106 available C++ digests.
Four types have no C++ reference. Compared with checkpoint 24,
10,714,614 non-TNMT records matched byte for byte in order. The
34 TNMT records also matched in order, with 13 interleaved at different
positions among the other records. The effects capture matched all
three C++ digests and was byte-identical to checkpoint 24. The editor
output matched all 9,358 lines. The tour, AI game, LAN and editor
exercises passed. The iced tour passed 70 milestones across 26 forms
and 90 clicks.

## Checkpoint 26

The source scan counted 1,188 indirect World access sites across the
workspace, down from 1,202. Of those, 1,001 are in `ee_sim` (296 direct
hooks, 159 token lookups and 546 wrapper calls), 175 in `ee_game` and 12
in `ee_render`. Mutable and unclassified production globals in `ee_sim`
both stayed at zero.

### Changes

- The tick loop resolves the current slot and unit address together. It
  reads the next slot after the callback so that replacements take effect
  immediately. Timers, wheel updates and physics decisions use grouped
  reads and writes.
- AI steps reconcile live and stored state and read the first eligible
  trigger together. Gather callbacks still run before any trigger that
  depends on their result. Goal construction reuses the known kind.
- Player and tile traversals borrow the arena for a run of links. Group
  validation releases the borrow for each removal and resumes at the
  vacated index.
- Placement, production and technology decisions read related fields from
  the borrowed World. Editor placement updates the live transform and
  the unit store's position in the same write.

### Measurement

Repeat the checkpoint 25 four-seed experiment on `2ad278491` and
`7ef0a96a5`. Count all normal World reads and writes from startup through
the final simulation sample. Sample each counter every 997 calls. Both
instrumented builds pass caller locations through additional unit, goal,
step, script and view helpers. The counts measure entries into the World.
Elapsed time was excluded from the comparison.

| Seed | Reads before | Reads after | Writes before | Writes after | Fewer calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 104,945,327 | 77,666,066 | 22,038,583 | 18,620,600 | 30,697,244 |
| 3 | 99,294,701 | 74,010,173 | 20,685,801 | 17,417,863 | 28,552,466 |
| 4 | 103,932,314 | 77,346,961 | 21,918,400 | 18,486,334 | 30,017,419 |
| 5 | 102,784,353 | 77,141,690 | 20,754,756 | 17,519,507 | 28,877,912 |

World entries fell by 118,145,041 (23.80%), from 496,354,235 to
378,209,194. Reads fell from 410,956,695 to 306,164,890 and writes
from 85,397,540 to 72,044,304. All four games reached PT 9,604 at
600,250 game milliseconds. All 84 samples and every other non-timing
field matched the baseline.

### Remaining traffic

The largest sampled sites in the four games were as follows. Shares
estimate the fraction of all World entries. The two physics helpers
together accounted for about 6%. Propagating caller locations through
both helpers would distinguish repeat reads within a decision from
reads separated by callbacks.

| Caller | Sample hits | Share |
| --- | ---: | ---: |
| Physics `pm_host::with_cx` | 14,434 | 3.80% |
| AI `Game::read_step` | 11,985 | 3.16% |
| Unit `store::with_store` | 9,859 | 2.60% |
| Unit lookup in `uc_view::base` | 9,175 | 2.42% |
| Physics `pm_host::with_unit` | 8,331 | 2.20% |

### Verification

Both Linux release configurations built. The final workspace run passed
7,759 tests with eight ignored, strict Clippy and formatting. The three
tests that needed the running executable after a concurrent rebuild
replaced it in an earlier run all passed on the final build. Windows
cross-Clippy passed for all eight crates and all targets in both
configurations using the existing Lua override.

The 2,700-second replay matched all 106 available C++ digests. Four
record types have no C++ reference. Compared with checkpoint 25, all
10,714,614 non-TNMT records were byte-identical in order. The 34 TNMT
records also matched in order, with 13 interleaved at different positions
among the other records. The effects capture matched all three C++
digests and was byte-identical to checkpoint 25. The editor output
matched all 9,358 lines.
The graphical tour, AI game, LAN and editor exercises passed. The iced
tour passed 70 milestones across 26 forms and 90 clicks.

## Checkpoints 27–29

The primary measurement is how often the simulation enters the game-owned
World. A read and a write each count as one entry. A write entry means
the code requested mutable access, whether or not any value changed.

### Changes

- **27**. Physics reads a contact's motion together and updates both
  push axes at once. Unit updates receive the initial frame with their
  identity. AI scans advance to the next matching unit while retaining
  the original list's one-unit lookahead. Script lookups can also finish
  a step and record diagnostics. This requires mutable access even when
  a subsequent trigger exists and explains the shift toward writes.
- **28**. Movement, combat timers and class decisions reuse linked unit
  records. Group validation and goal dispatch read the arena until the
  next callback. Reload, power and placement edits follow the linked
  complex part and apply the change in one transaction.
- **29**. After AI callbacks, physics resolves the current unit and its
  update body together. AI pricing reads the five resources from one
  technology snapshot. Player, pathfinding and scenario queries reuse
  the current World for linked records.

### Four-seed comparison

Repeat the checkpoint 26 protocol with additional caller locations on
physics, store, scenario and game record helpers. Run each checkpoint
once per seed with the same instrumented release configuration. Re-run
checkpoint 26 with this instrumentation as the baseline. Sampling every
997 calls identifies callers. The totals below count every normal entry.

| Checkpoint | Reads | Writes | Total | Reduction from previous |
| --- | ---: | ---: | ---: | ---: |
| 26 | 306,200,696 | 72,044,287 | 378,244,983 | — |
| 27 | 267,076,061 | 76,013,015 | 343,089,076 | 9.29% |
| 28 | 237,445,429 | 71,478,495 | 308,923,924 | 9.96% |
| 29 | 216,503,841 | 71,478,493 | 287,982,334 | 6.78% |

| Seed | 26 | 27 | 28 | 29 |
| --- | ---: | ---: | ---: | ---: |
| 2 | 96,293,553 | 87,624,943 | 78,965,144 | 73,663,636 |
| 3 | 91,437,460 | 83,100,716 | 74,857,853 | 69,665,180 |
| 4 | 95,847,693 | 86,464,842 | 77,662,825 | 72,440,778 |
| 5 | 94,666,277 | 85,898,575 | 77,438,102 | 72,212,740 |

From checkpoint 26 to 29, the four games used 90,262,649 fewer entries
(23.86%). Each reached PT 9,604 at 600,250 game milliseconds. All 84
samples at each checkpoint and all other non-timing report fields matched
the baseline. These numbers do not measure elapsed time.

### Remaining traffic

The largest sampled caller at checkpoint 29 was class resolution in
`rec::with_class_ref` (3.47% of all entries). The AI step and the unit
lookup in `uc_view::base` each accounted for about 3.11%. The record
lookup in `update::ee_units_update` accounted for 3.01% and subsequent
AI trigger reads for 2.95%. Trace through those helpers to distinguish
reads that can share a borrow from those that need a fresh record after
a callback.

### Source scan

| Checkpoint | Sim hooks | Sim tokens | Sim wrappers | Sim total | Game | Render | Workspace |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 26 | 296 | 159 | 546 | 1,001 | 175 | 12 | 1,188 |
| 27 | 296 | 159 | 536 | 991 | 175 | 12 | 1,178 |
| 28 | 295 | 159 | 526 | 980 | 175 | 12 | 1,167 |
| 29 | 294 | 156 | 521 | 971 | 175 | 12 | 1,158 |

The source census recognizes direct calls and one level of thin wrappers.
In checkpoint 27, sharing the upgrade lookup put the stats accessor
one level deeper. Its callers no longer count individually, even though
each standalone lookup still enters the World. The runtime measurement
includes those calls.

### Verification

Checkpoint 27 passed 2,893 simulation tests and checkpoint 28 passed
2,903, each with one ignored. Both passed strict Clippy for `ee_sim` and
`ee_game`. Checkpoint 29 passed 7,789 workspace tests with eight ignored,
strict workspace Clippy, formatting and both Linux release builds. All
three checkpoints passed strict Windows cross-Clippy for all eight crates
and all targets in both configurations using the existing Lua override.

Every checkpoint matched all 106 available C++ digests in the
2,700-second replay. Four record types have no C++ reference. Against
checkpoint 26, the 10,714,614 non-TNMT records were byte-identical
in order. The 34 TNMT records were also byte-identical in order, with
13 interleaved at different positions among the other records in each
run. Every effects capture matched all three reference digests and the
checkpoint 26 bytes. All 9,358 lines of editor output matched.
At checkpoint 29 the graphical tour, AI game, LAN session and editor
exercise passed. The iced tour passed 70 milestones across 26 forms
and 90 clicks.

## Standalone world access

Standalone drivers own a `World` and pass references to simulation functions. When callbacks need checked access, construct `ee_sim::world::game_hooks::WorldAccess::new(World::new())` once per simulation. Use `owner.update(World::note_tick)` to advance that world and `owner.inspect(World::tick_count)` to read it. Multiple owners can coexist on one thread. Reentering a borrowed owner still fails at the nested call.

The implicit `with_world*` functions and game AI services require game registration in production. Use `try_with_world` for an optional probe before startup. It returns `None` without invoking the callback if no game is registered. It propagates borrow errors. Capture is inactive until a recording is available. The game and simulation binaries register their host in `ee_rust_init`. The three capture replay examples use pure replay functions.

Unit tests share a per-thread fixture. The `ee_game` and `ee_render` dev-dependencies enable `ee_sim/test-world` because dependencies compile without the caller's unit-test configuration. The census reports this fixture under tests and verifies its feature wiring in the workspace manifests. Run `cargo test -p ee_sim --test standalone_world` to exercise the production dependency configuration and add `--features test-world` to check the downstream fixture.
