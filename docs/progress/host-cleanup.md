# Readability work after GameHost

On 2026-12-14, `83cc2cf10` removed the last entries and registration for
`ee_sim::host::GameHost`. The last two operations were calamity creation
and player commands. Farm replant orders now use the active network session.

Other interfaces remained at that point. The generic hosts in `units/host.rs` and
`netmsg/bodies.rs` are distinct types. The simulation still used
`world::GameHooks`, operation-specific callbacks such as aircraft departure,
and integer dispatch between Rust modules.

## What to count

Measure source sites on the same revision before and after a change.
Runtime frequencies depend on the scenario and seed.

| Static measure | ca63b5786 | df23c008f | 83cc2cf10 |
| --- | ---: | ---: | ---: |
| GameHost callable fields | 104 | 2 | 0 |
| References to those fields in ee_sim | 238 | 4 | 0 |
| Arena hooks, unscoped tokens and thin wrapper calls across crates | 978 | 956 | 957 |
| Direct session owner lookups across crates | 0 | 216 | 226 |

The arena count in `ee_sim` alone fell from 798 to 796.
The last row counts explicit calls to the new `shared()` accessors.
At `83cc2cf10` there are 101 in `ee_sim`, 124 in `ee_game` and one in `ee_render`.
They return independently owned records without locking the unit arena.
They still recover context implicitly. The older revision accessed some of
those records through globals or callbacks, which makes a combined total
misleading. Track how often callers pass the owner directly.

Run these from the repository root.

```sh
python3 -I tools/port/unsafe_census.py --world-sites ee_sim
python3 -I tools/port/unsafe_census.py --shared-sites
python3 -I tools/port/unsafe_census.py --ratchet ca63b5786
```

The shared listing finds qualified calls, direct imports and calls inside
the owner modules. It excludes methods on an explicit receiver. Review
aliases and forwarding functions separately. The ratchet's integer-dispatch
metric counts signatures with integer parameters named `op`, `call`,
`kind`, `which` or `code`. A single such signature can serve hundreds of
operations. Record removed match arms and call sites as well.

For example, counting `EE_UNITS_*` constants immediately before `=>` in
production code at `83cc2cf10` gives 606 in `units/cu_view.rs` and 340 in
`units/host_fwd.rs`. A pattern with alternatives contributes only its last
constant. Start with one complete operation family so both ends can go away.

## Unit opcode removal

On 2026-12-14 the unit conversion reached zero on both source scans.
The baseline is `0a7be5593`. The integrated Rust code is `3573812f7`.

| Production source measure | Before | After |
| --- | ---: | ---: |
| Literal `EE_UNITS_*` first arguments in `ee_sim/src/units` | 4,960 | 0 |
| First arguments excluding five data uses | 4,955 | 0 |
| UC, CU, PLAYER, DOP and ACT dispatch sites | 2,360 | 0 |
| `EE_UNITS_*` constants immediately before a match arrow | 4,363 | 0 |
| Indirect World access sites in ee_sim | 796 | 764 |
| Indirect World access sites across the workspace | 957 | 925 |
| Integer dispatch signature heuristic in ee_sim | 1,210 | 617 |
| Unsafe census total in ee_sim | 54 | 35 |

Run both checks from the repository root. Each prints the offending file
and line and returns a failing exit code if a site reappears.

```sh
python3 -I tools/port/unit_opcodes.py --check
python3 -I tools/port/unit_opcodes.py --arms --check
python3 -I tools/port/test_unit_opcodes.py
python3 -I tools/port/unsafe_census.py --ratchet 0a7be5593
```

Use `--rev 0a7be5593` to reproduce the baseline and `--dispatch` to
exclude sentinel and idle-action data. The two source scans overlap.
They miss variable arguments, selector aliases and other prefixes.
For instance, `EE_COMBAT_SHOT_*` in `uc_host_fwd.rs` and the numeric
player statistics API fell outside those scans. The signature heuristic above
includes data parameters such as `kind`.

Saved build queues now use a local vector in `dop_repair.rs`. Unit classes
use typed calls in place of `UcHost::uc` and `UcTypedOp`. Movement modes
retain their capture values. The unit-copy media regression test preserves
the earlier unit-handle lookup so that any change to its semantics can
be evaluated separately against the gameplay traces.

## Simulation selector removal

The next pass covered combat shots, player statistics, pathfinding, AI,
network message handling, technologies, calamities and scenario operations.
The counts below compare production source at two revisions. The first
argument and match counts are subsets of the reference count.

| Static measure | 8301cdf54 | 057f72bbc |
| --- | ---: | ---: |
| Tracked selector references in ee_sim | 9,324 | 0 |
| Tracked selectors as first arguments | 2,405 | 0 |
| Tracked selectors immediately before match arrows | 1,930 | 0 |
| Integer dispatch signature heuristic in ee_sim | 617 | 270 |
| Indirect World access sites in ee_sim | 764 | 760 |
| Indirect World access sites across the workspace | 925 | 915 |
| Unsafe census total in ee_sim | 35 | 35 |

```sh
python3 -I tools/port/dispatch_sites.py --rev 8301cdf54
python3 -I tools/port/dispatch_sites.py --check
python3 -I tools/port/test_dispatch_sites.py
python3 -I tools/port/unsafe_census.py --ratchet 8301cdf54
```

The scanner covers the named selector families listed in the script.
Review bare numbers and aliases separately. That review also replaced
queue, diplomacy and attack-goal selectors with named methods.

This stage moved scenario arguments into `WorldOp` and removed the duplicate
routing table. The direct effects pass below subsequently removed the enum. Some reads still encode results in
`i64`. Camera commands have dedicated variants. Saved data, network
identifiers and trace tags retain their numeric values. The signature
heuristic includes legitimate data fields, so inspect each remaining
parameter before changing it.

## Native return values and scenario reads

The pass through `7a641db8d` removed integer packing from scenario tile,
height, transform, sound and camera queries. Effects now take a typed
snapshot of the target unit under one World borrow. Fetch a fresh snapshot
after a callback that may change the unit. The angular velocity calculation
runs after releasing that borrow.

Unit updates, action queues, player services and network handlers now
return native counts, flags, handles and scalar values. Combat goals use
the typed file and trace interfaces directly. Legacy save encodings,
network records and trace numbers still have their original widths.

| Static measure in ee_sim | c0d7021c2 | 7a641db8d |
| --- | ---: | ---: |
| Literal `-> i64` returns | 927 | 298 |
| WorldOp variants | 492 | 399 |
| WorldOp qualified references | 1,217 | 979 |
| ScenarioRead variants | 88 | 70 |
| ScenarioRead qualified references | 275 | 217 |
| Indirect World access sites | 760 | 760 |

```sh
python3 -I tools/port/dispatch_sites.py --routing --rev c0d7021c2
python3 -I tools/port/dispatch_sites.py --routing --check
python3 -I tools/port/test_dispatch_sites.py
python3 -I tools/port/unsafe_census.py --ratchet c0d7021c2
```

The routing report excludes comments, strings and recognized test code.
Return counts include trait declarations, implementations and callbacks.
Qualified references include match arms and construction sites. The counts
help locate remaining work. Some signed values are genuine 64-bit data.
At this point the scenario host returned widened scalars through both
`read` and `world`.

## Direct scenario effects

The pass based on `0d85af4b9` deleted `WorldOp`, `Host::world`, the
fallback chain and the intermediate statement tables. Effects use
`EffectHost` with typed methods for each domain. Query-only hosts such
as `ObjectTable` need no order or effect methods. The remaining
`Host::read(ScenarioRead)` interface is independent.

| Static measure in ee_sim | Before | After |
| --- | ---: | ---: |
| WorldOp variants | 399 | 0 |
| WorldOp qualified references | 979 | 0 |
| ScenarioRead variants | 70 | 70 |
| ScenarioRead qualified references | 217 | 217 |
| Literal `-> i64` returns | 298 | 282 |
| Indirect World access sites | 760 | 758 |

Use `python3 -I tools/port/dispatch_sites.py --routing --check` to
check production definitions, imports and calls. The test-only
`effect_trace.rs` retains historical tags for comparing call order and
arguments. No gameplay method consumes these tags.

Read manager IDs in the same World borrow as the record update when
possible. Resolve IDs again after callbacks that can run other effects.
The aircraft placement code also reads map size while updating the unit.

One discrepancy remains in adding technology. The previous live route
returned zero for the epoch bound. The composition fixture supplied 15.
`technology_effects.rs` retains the live bound and tests the range logic
separately. Changing the bound would change which technologies are
researched, so compare gameplay against a reference before changing it.

## Indirect World access after WorldOp removal

The pass based on `0ed3adaaa` threads physics timing into player updates
and shares a World borrow across related reads of units, players, groups,
scenario events, AI schedules and map regions. Release the borrow before
calling Lua, emitting events, or making other calls that can change the
World. After a callback, resolve the next ID against the current arena.

| Production static sites | Before | After |
| --- | ---: | ---: |
| ee_sim hooks | 272 | 267 |
| ee_sim tokens | 93 | 67 |
| ee_sim calls through thin wrappers | 393 | 339 |
| ee_sim total | 758 | 673 |
| ee_game | 144 | 140 |
| ee_render | 11 | 11 |
| Workspace | 913 | 824 |

Run `python3 -I tools/port/unsafe_census.py --world-sites ee_sim` for
locations and `python3 -I tools/port/unsafe_census.py --ratchet 0ed3adaaa`
for a comparison. The census estimates indirect access from source.
Wrapper detection depends on function names and body length. For example,
merging the reload range cache read and write removes a hook and also
moves two callers outside the thin-wrapper count. Runtime access frequency
is unmeasured. Unit code still accounts for 455 of the 673 simulation sites.

## Borrowed simulation state after `3f6d480cd`

| Static call sites | `3f6d480cd` | `4815a70f8` | `c88d390c2` |
| --- | ---: | ---: | ---: |
| ee_sim | 673 | 598 | 350 |
| ee_game | 140 | 97 | 40 |
| ee_render | 11 | 11 | 4 |
| Workspace | 824 | 706 | 394 |

The second checkpoint has 195 direct hook calls, 33 token or global view
reads and 166 calls through thin wrappers. Reproduce those columns with
`python3 -I tools/port/unsafe_census.py --ratchet 4815a70f8`. Use
`--world-sites` for individual locations. The wrapper heuristic can stop
recognizing a function when it grows. Review the direct hook and token
counts separately when assessing progress. Some consolidations preserve
the same number of static calls while removing reads inside loops.

The first pass scopes the driver lock and token together, separates tick
checks from their reporting callbacks, and reads class, combat, map and
queue facts from their owners. The next pass removes the transitional
class and projectile accessors. A unit view built from a borrowed World
now follows linked units, players, tiles, classes and goals in that World.
A token alone cannot retain a reference to an arena that may be replaced.

Resolve saved IDs, live handles and retained generations according to the
operation. Preserve the staged player lookup during reload. For callbacks
that can change the arena, copy the immediate inputs, drop the borrow,
then resolve any remaining work against the current generation. This
matters for AI scripts, group orders, save restoration, effects and unit
destruction. The nested-access guard stays enabled.

## Session ownership after `148eda444`

A simulation must receive its own state and services through explicit
arguments or fields owned by that session. This includes callbacks that
reach mutable state in another crate. A process-wide registration can
return the wrong game's state even if the registration itself never changes.
Keep immutable data tables separate from session services. Two simulations
in one process must be able to run with independent state.

The integration through `b37fc4326` has the following static call sites.
Run `python3 -I tools/port/unsafe_census.py --ratchet 148eda444` for the
per-crate checks and `--shared-sites` to locate direct session lookups.

| Crate | World access | Direct shared lookups | Calls to thin shared wrappers |
| --- | ---: | ---: | ---: |
| ee_sim | 112 | 102 | 68 |
| ee_game | 13 | 124 | 91 |
| ee_render | 0 | 9 | 3 |
| Workspace | 125 | 235 | 162 |

World access fell from 393 sites. The expanded shared scan includes grouped
imports and common aliases. Each column has its own budget. The scans
are heuristics and can miss reexports, macros, method calls and longer
call chains. Inspect the caller and its owner when removing a site.

`python3 -I tools/port/sim_globals.py --list` reports six production service
registrations after removing the scenario weather callback. The clock now
reads the manager on the supplied World view. A regression test checks two
different weather managers and an absent manager. Remaining registrations
are the World hooks, player services, goal operations, tree operations,
random map operations and camera services. The mutable storage count is
zero, but session isolation remains incomplete while these paths exist.

## Session ownership at `a2578ed80`

The static World census fell from 125 to 86 call sites across the workspace.
Of these, 73 are in `ee_sim` and 13 in `ee_game`. The separate SharedWorld
scan found zero direct and zero wrapped lookups in `ee_sim`, down from 235
and 162. In `ee_game` it still finds 62 direct and 74 wrapped lookups.

One production service registration remains. Its three fields give access
to the game World, published records and renderer effects. The World trait
still provides an ambient route to a writable recording. Treat each of
these as global access until the caller supplies its own session. The
SharedWorld count alone cannot establish isolation.

The physics random stream, recording and two phases of load callbacks
belong to the session. The first tick drains callbacks in registration
order within each phase. It releases the queue lock before running them.
Aborting a load discards both phases. Tests cover separate Worlds, callbacks
that enqueue more work and a failed load followed by another restore.

## Session ownership through round 50

| Checkpoint | World sites in ee_sim | World sites in ee_game | Implicit SharedWorld sites across crates |
| --- | ---: | ---: | ---: |
| Windows fixes, `f6c1c3ece` | 112 | 13 | 397 |
| Round 47, `524b01118` | 64 | 13 | 96 |
| Round 48, `c10b9aa44` | 59 | 13 | 89 |
| Round 49, `a451d2bca` | 57 | 13 | 88 |
| Round 50, `99a1d5878` | 49 | 10 | 87 |

The 49 simulation sites include 43 direct calls and six calls through thin
wrappers. These are static counts from `tools/port/unsafe_census.py`.
A single call in a generic player, unit or goal query can serve many
callers. A caller that supplies an existing borrow no longer needs the
registered World even if the generic query stays in the count.

The remaining `HOOKS` registration can still read and mutate the World.
Publication and renderer access have left that registration. The game
chooses the startup inputs and the load destination retains its arena
through restoration. Review the [input audit](sim-inputs.md) alongside
the census. Passing a session to a function only helps isolation if its
callees use that same session.

## Original work plan at `83cc2cf10`

1. **Repair saved build queues.** In `units/dop_repair.rs`, follow the loop
   from `EE_UNITS_DOP_BUILD_QUEUE_COUNT` to `EE_UNITS_DOP_BUILD_QUEUE_ASSIGN`.
   Keep a typed list of production entries local to the repair. Check each
   technology in order, preserving the missing-class disallow operation,
   flags and duplicate entries. Commit the repaired queue once. Remove the
   corresponding integer arguments, scratch list and branches from
   `cu_view.rs`. Keep the old-save path that clears the queue without
   restoring it. Exercise empty queues, invalid IDs, missing classes and
   nested repairs. Compare save/load traces against the same seed and tick.
2. **Separate record edits from effects.** In `units/cu_records.rs` and
   `units/cu_view.rs`, replace one operation family at a time with methods
   on borrowed records. Use typed IDs for cross-record links. End the
   borrow before any command, goal or effect can re-enter the simulation.
   After a callback, resolve IDs again before writing to the arena.
3. **Pass the specific resource owner.** Start with repeated graphics and
   sound accesses in `units/host_fwd.rs`. Pass a borrowed catalog to the
   operation that needs it. Verify that sample selection, random draws,
   notification order and final resource release stay in the same order.
   Delete obsolete forwarding functions and the mock dispatch arms.

Run the units and scenario profiles alongside the focused tests. For
ownership changes, exercise live shutdown with pooled and heap-backed
units. For a full comparison use the checks in [PORTING](../PORTING.md).


## Map publication regression

A session can have an installed map before the RTS publishes it. During
initialization the unit terrain code must see only the published map.
Reading the installed map early changed unit heights before the first tick
in the units and calamity captures. Keep `ee_game/tests/unit_map.rs` and
both capture profiles in the checks for future changes to map ownership.
