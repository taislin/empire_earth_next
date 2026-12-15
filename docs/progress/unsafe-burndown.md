# Unsafe burndown

See the [ee_game unsafe inventory after iced Phase 3](ee-game-unsafe.md) for the Linux compiler counts and file breakdown.

## Checkpoint 23

At `b233f5260`, the three Linux libraries have 172 distinct unsafe source
locations, down from 175. Reports include repeated macro expansions.
Textual counts cover all platforms.

| Crate | Locations at eca2c6970 | Locations now | Files now | Compiler reports | Textual occurrences |
| --- | ---: | ---: | ---: | ---: | ---: |
| ee_base | 80 | 78 | 22 | 78 | 167 |
| ee_sim | 44 | 44 | 28 | 89 | 55 |
| ee_game | 51 | 50 | 34 | 50 | 64 |

- [File lookups](ee-base-sim-unsafe-by-file.csv) now return an owned
  disk or archive file to audio, asset decoding and script readers. A
  pending sound lookup retains the original search path after replacement.
- [Shared cursor state](ee-game-unsafe.md) removed one unsafe location in
  the game and three textual unsafe occurrences in the renderer.
- Raw pointer signatures across the three libraries fell from 1,148 to
  1,129. The [simulation inventory](sim-globals.md) records 73 fewer
  indirect World accesses and zero mutable production globals.

### Checkpoint 23 verification

Linux passed 7,700 tests with eight ignored, strict Clippy, formatting,
both release builds and the unsafe, globals and foreign callback checks.
Both binary targets had zero unsafe diagnostics. Windows cross-Clippy
passed all targets in eight crates in both configurations with the Lua
override.

Two live failures led to fixes and regression tests. Capturing only the
numeric path dropped its owner during startup and reacquired the same
lock. The closure now retains the entire owner. When the pathfinding
grid was absent, sector lookup tried to borrow the World a second time.
Graph endpoints now finish clamping before sector lookup. Continent
queries also run outside the World borrow.

The corrected live build at `391a4f15b` passed the tour, AI match, LAN,
editor and campaign reopen. The editor matched all 9,358 reference lines.
The UI tour passed 70 milestones across 26 forms with 90 clicks.
The only later code change used fixed-size pairs for the same four
coordinates in the clamping loop.

Seed 2 matched all 106 simulation and three effects references. All four
simulation streams without references matched checkpoint 22. The effects
file was byte-identical. The simulation file differed only in where 28
technology queries appeared. The 34 `TNMT` records and the other 10,714,614
records each matched byte for byte in their respective sequences.

## Checkpoint 22

Linux compiler diagnostics at `eca2c6970` show 175 distinct unsafe
locations across the three libraries, down from 187. The textual column
counts source occurrences across platforms. Macro expansions can produce
multiple compiler reports for one location.

| Crate | Locations at 34c71a95e | Locations now | Files now | Compiler reports | Textual occurrences |
| --- | ---: | ---: | ---: | ---: | ---: |
| ee_base | 90 | 80 | 22 | 80 | 169 |
| ee_sim | 46 | 44 | 28 | 89 | 55 |
| ee_game | 51 | 51 | 34 | 51 | 65 |

- Bounded configuration values removed six unsafe locations in
  `plat_core/config.rs`. Scoped file ownership removed three in `fs/ffi.rs`
  and one in `fs/spec.rs`.
- Computer player placement uses scoped field access. Goal dispatch takes
  a borrowed output record. These removed one location each in the
  [simulation inventory](ee-base-sim-unsafe-by-file.csv).
- The [game inventory](ee-game-unsafe.md) is unchanged. Across all three
  libraries, functions with raw pointer signatures fell from 1,170 to
  1,148. The [World inventory](sim-globals.md) tracks indirect lookups.

### Checkpoint 22 verification

Linux passed 7,687 tests with eight ignored, strict Clippy, formatting,
both release builds and the unsafe, globals and foreign callback checks.
Windows cross-Clippy passed all targets in eight crates in both configurations
with the existing Lua override. The live runs used `0904fcba0`. The only
subsequent code change excluded the path service constructor from unit tests.

The UI tour passed 70 milestones across 26 forms with 90 clicks. The live
tour, AI match, LAN game, editor and campaign reopen passed. The
editor matched all 9,358 reference lines. The seed 2 effects recording
matched checkpoint 21 byte for byte and passed all three reference digests.

All 106 reference simulation digests matched. The four streams without
references also matched checkpoint 21. The combined recording differed in
the placement of 14 technology query records (`TNMT`). Comparing the two
recordings as separate sequences of `TNMT` and all remaining tags gave
byte-identical results in order for all 34 queries and all 10,714,614
remaining records. See `ee_tech_capture_walk_tag` for the query kinds
that other threads can request.

## Checkpoint 21

The Linux compiler inventory for `34c71a95e` counts distinct primary
source locations. Repeated reports for one location count once. The
cross-platform source census counts textual occurrences separately.

| Crate | Locations at 4a3d90287 | Locations now | Files now | Compiler reports | Textual occurrences |
| --- | ---: | ---: | ---: | ---: | ---: |
| ee_base | 115 | 90 | 24 | 90 | 179 |
| ee_sim | 50 | 46 | 30 | 91 | 57 |
| ee_game | 53 | 51 | 34 | 51 | 65 |

The [base and simulation inventory](ee-base-sim-unsafe-by-file.csv)
uses batch 14 as its preceding column. Two simulation locations in
`app/player_capture.rs` and `astar/pm.rs` had already gone by checkpoint 20.

- String records own their narrow and wide buffers. Unit classes own their
  name records and retain the original bytes alongside the UTF-8 text.
  String conversion and comparison accept bounded inputs.
- Memory files own their backing state. A guard lends a chunk payload to a
  file and returns it before close, including during unwinding.
- Counted object constructors register a typed destructor once per kind.
  This removed two mutable pointer tables, function-pointer conversions
  and three Rust-only C callbacks in the renderer.
- Unit views read typed boolean fields. Save decoding converts any nonzero
  flag byte to true before it reaches the view.
- The [game inventory](ee-game-unsafe.md) covers the shared native calls.
  The [World inventory](sim-globals.md) tracks indirect access separately.

### Checkpoint 21 verification

Linux ran 7,673 tests with eight ignored at `77158209c`. Strict Clippy,
formatting, both release builds, the unsafe and globals checks and the
foreign callback inventory passed. Windows cross-Clippy passed all eight
crates in both configurations with the existing Lua override.

The live tour, AI match, LAN, editor, campaign reopen and 70 UI milestones
across 26 forms passed. The editor matched all 9,358 reference lines.
The seed 2 simulation and effects recordings matched checkpoint 20 byte
for byte. All 106 simulation and three effects references matched. Four
additional simulation streams have no reference.

The live runs used `ebe5c6c6b`. Subsequent changes removed an unused
helper and corrected a test fixture that wrote the byte 2 directly into a
Rust boolean. The fixture now passes the noncanonical byte through the
actual save loader. The original view digest and assertions still pass.

## Base and simulation cleanup after Batch 12

From Batch 12 (`cf1d66929`) to Batch 14 (`ff711b156`), the default Linux
library builds went from 271
distinct unsafe locations to 167. No file in either crate gained a site.
The [file inventory](ee-base-sim-unsafe-by-file.csv) includes files that
reached zero. Counts use the first primary span in each Rust
`unsafe_code` diagnostic, grouped by source path, line and column.

| Crate | Batch 12 sites | Batch 14 sites | Files remaining | Batch 14 reports |
|---|---:|---:|---:|---:|
| `ee_base` | 200 | 115 | 26 | 115 |
| `ee_sim` | 71 | 52 | 32 | 97 |

The separate cross-platform source census counts textual occurrences,
including code excluded from Linux builds. From Batch 12 to Batch 13
to Batch 14, `ee_base` went from 292 to 285 to 205. The corresponding
`ee_sim` counts were 84, 84 and 65. Global World access sites in
`ee_sim` fell from 1,687 to 1,683.

- String handling, archive tables and thread management account for much
  of the reduction in base. Archive objects own their tables and close
  mappings before their file specs drop. Weather serialization uses typed
  arrays and preserves the stream order and partial reads.
- Unit callbacks receive matrices and output coordinates by reference.
  Town tile queries borrow the live geometry. Scenario events use a
  snapshot of the unit set, and lag reports use bounded player slices.
- The influence table still uses raw pointers. Changing its owner requires
  checking World reentry and the cost of updating it on each unit move.
  Native clock, file and threading calls and the Lua runtime still have
  unsafe boundaries. These counts do not measure the soundness of safe
  functions that accept unvalidated addresses.

To reproduce the Linux diagnostics at either revision, run each command
from the repository root, then count the primary spans for that crate
as described above. Use the source census for other targets and World
access counts.

```sh
cargo rustc --locked -p ee_base --lib --message-format=json -- -Wunsafe-code > /tmp/ee_base.jsonl
cargo rustc --locked -p ee_sim --lib --message-format=json -- -Wunsafe-code > /tmp/ee_sim.jsonl
python3 -I tools/port/unsafe_census.py
```

### Batch 14 verification

Linux passed 7,566 workspace tests with eight ignored. The 519 base
and 2,718 simulation tests include the archive ownership and area
lifetime regressions. The area test was originally in a module excluded
from test builds. Moving it beside the shared area queries made it run.
The workspace passed strict Clippy and formatting. Both release builds,
the safety ratchet and all 63 callback classifications passed. Windows
cross-Clippy passed in both configurations before the area test move.
Native Windows execution remains a separate CI check.

Live gameplay, AI, LAN, editor, campaign reopen and iced passed. The
iced run covered 70 milestones on 26 forms with 90 clicks, including
the selection that timed out on the first Batch 13 attempt. Compared
with the successful Batch 13 run, 44 of 70 iced and 14 of 26 editor
frames were byte identical. The editor replay matched 9,358 lines.
All 106 simulation and three effect digests with references matched
for seed 2. Four streams lacked references.

## Earlier interface migration

The leftover C interface of the all-Rust game (main e0ed109bb): `#[no_mangle]` exports no C++ calls any more, extern
blocks importing our own crates' symbols, `repr(C)` records and objects reached by address. Shared rules: the round's
brief (phases 1 and 2 this round; the object model is phase 3). One section per lane.

## Game and render lane, round 1 (`us-game1`, 2026-12-05)

Crates: ee_game (minus the sim lane's files), ee_ui, ee_render, ee_audio. Base: rust 9580c48dc; merged rust once
more at a4169bd61 (the ee_ui list handle fix, the crust census).

### Done

- **Phase 1, the exports**: every export of the lane's crates that only Rust calls lost `#[no_mangle]` and the C ABI
  (1,500+); those passed as C function pointers keep `extern "C"`; dead ones deleted with the chains they alone
  reached (scenario intro's Clear, the server's Post 0x12, the WON glue's never-set C++ host, World's destroy, ...).
  `no_mangle` 1,744 -> 228. What is left: the harness's `EETestUI*`, the exports ee_sim's extern blocks import (the
  sim lane's phase 2), the ones the sim lane's own files define, and the `ee_screenscpp_*` shims named by symbol.
- **Phase 2 in the lane's files**: extern-block declarations of our own crates' exports became `use` of their paths
  (screens, gamecpp, rts, sim_driver, fixture, posix main); ee_ui imports nothing from ee_game any more (two hooks on
  `ee_ui::lle_hosts::ManagerHooks`, registered with the UI manager); the shim macros' symbol entries that named Rust
  fns name paths. Left: ee_base's `Plat*` (behind its private `exports` module: the base lane), ee_sim fns behind
  its private `game` modules, libc, and the sim lane's files.
- **ee_ui's `no_cpp` feature is gone**: it hid ee_ui's game-side code from `--all-targets` checks and clippy.
- **Handle tables**: ee_ui's never reuse a handle (a stale one finds nothing); ee_game's screens table already
  counted up.
- **One subsystem made idiomatic**: the main game form's unit hack (a `Box<UnitHack>` the form owns, a typed
  `UnitHackHost` trait instead of a handle table, u32 method codes and a 19-op integer host).

### Not reached, and why

`unsafe_total` fell 10,319 -> about 10,150, not the 25% asked. Both forks (ee_render; ee_ui + screens) found the
rest is the object model: ee_render's objects are `*mut Self` on purpose (host calls re-enter them), the screens reach
C-layout records by address and accessors that may return null. Making those fns safe in their current shape would
be unsound; they go with phase 3 or with subsystem rewrites like the unit hack's.

### Second part (after the owner's 2026-12-05 evening goal: phases 1 and 2 done everywhere)

- Merged us-sim1 and then rust b4d38c314 (fix-won-lan, gemini-review, fix-gr-won-handles).
- **Phase 2 done for ee_game, ee_render and ee_ui**: no extern block imports a symbol of our crates any more (the
  ones left are libc and the C runtime); ee_sim's 29 `game` modules, ee_base's `plat_sdl::exports`,
  `plat_sys::file` and `ustring::fileio` were made public for it. The direct calls exposed declarations that had
  drifted from their definitions (i32 passed where i64 is read, u8 kinds declared i32, another layout's
  PlatFontMetrics), and four declared symbols no longer existed (resolved only by /FORCE:UNRESOLVED).
- **`/FORCE:UNRESOLVED` is gone** from `crates/ee_game/build.rs`: `cargo test --workspace --no-run` links.
- **Phase 1 leftovers**: the last exports nothing imports by symbol lost `#[no_mangle]`/`export_name` (ee_sim's
  included, attribute and ABI only). Left in the lane's crates: the harness's `EETestUI*`, `EETestCommsRefresh`,
  `gEETestComms`, `WinMain`, `ee_sim_exe_main`, and the MSVC-mangled names the debugger harness reads.
- Census vs a4169bd61: ee_game no_mangle 1,102 -> 7, extern blocks 85 -> 29 (libc only), unsafe_total 6,550 ->
  6,422; ee_render no_mangle 562 -> 0, extern blocks 9 -> 3, unsafe 3,011 -> 2,926; ee_ui no_mangle 80 -> 7,
  extern blocks 7 -> 2, unsafe 758 -> 731. The unsafe_total target was waived (phase 3).

## Sim lane (us-sim1: crates/ee_sim, crates/ee_data)

### Phase 1: the leftover C interface

- 1,003 of ee_sim's 1,145 `#[no_mangle] extern "C"` exports had only Rust callers: plain Rust fns now (the Lua C
  functions keep `extern "C-unwind"`, the two stored in C-ABI fn pointers keep `extern "C"`). 13 had no caller:
  deleted. What keeps a symbol: the exports ee_game's `extern "C"` blocks and `cpp_shims!` lines still import (about
  125; the game lane can turn those into direct calls, then they go too).
- Subsystems made Rust types (methods over `&`/`&mut`, owned storage, enums in place of op codes, Option in place
  of 0/null):
  - the continent manager (`EeAStarCmRecord` owns its grids and tables; ~51 raw-pointer fns are methods; the build
    passes keep a `NonNull` form, see below);
  - the contagion manager (owns its helpers; typed save I/O through traits), a unit's waypoint list and goal queue;
  - the path manager (`PathCall`/`PathReply` enums), the path modifiers (`Rc`), patrol groups and the off-map lists;
  - the computer player's lists (`Option<Box<EeCpLists>>` in its record), the tech tree's saved lists and epochs,
    the capture records, the area effects' running state, the unit sets (an iterator).

### Phase 2: the link-time cycle

- ee_sim imported 200 functions and 9 globals of ee_game and ee_render through 48 `extern "C" {}` blocks. They are
  the fields of `ee_sim::host::GameHost` (crates/ee_sim/src/host.rs), filled by path in
  crates/ee_game/src/sim_host.rs and registered by `ee_rust_init`; the combat store's three bridges are a table of
  their own (`combat::store::StoreHost`). ee_sim's imports of its own exports are direct calls.
- ee_sim's build script (its /FORCE:UNRESOLVED) is gone: its tests link strictly. ee_game's stays: its test
  programs still leave ee_ui's imports (`ee_ui_*`, imported by ee_game's extern blocks) unresolved.
- Left: the Lua C API (mlua-sys), the C runtime's stdio (`fopen`, `fread`, ...) and ee_base's `PlatFOpen` (a lower
  crate: it always links).

### What phase 3 has to do

The unsafe left in ee_sim is mostly the object model: units, players, tiles and goals are C-layout records read
through `u64` addresses and layout offsets (`fields_of`, `records.rs`, `EeWorldLayout`), and the host calls into
ee_game re-enter the objects being changed, so a `&mut` cannot be held across them (the continent passes, the path
manager, the computer player's save, the tech walks, patrol groups keep raw-pointer forms for that reason). Typed
generational ids into World-owned storage (passed `&mut`) remove both.

## WON and base (us-won1)

Crates: ee_base, ee_won_net, ee_won_gui, ee_won_lobby, ee_net, ee_net_tcp.

| crate | unsafe_total | no_mangle | extern_c_blocks | repr_c |
|---|---|---|---|---|
| ee_base | 1576 -> 1570 | 642 -> 82 | 22 -> 15 | 86 -> 86 |
| ee_won_net | 2359 -> 2117 | 485 -> 0 | 9 -> 5 | 97 -> 94 |
| ee_won_gui | 1481 -> 1227 | 259 -> 0 | 2 -> 2 | 146 -> 146 |
| ee_won_lobby | 834 -> 748 | 201 -> 1 | 4 -> 2 | 60 -> 60 |
| ee_net, ee_net_tcp | 0 -> 0 | 0 -> 0 | 0 -> 0 | 7 -> 7 |
| total | 6250 -> 5662 (-9%) | 1587 -> 83 (-95%) | 37 -> 24 | 389 -> 386 |

No crust count went up (ratchet vs a4169bd61). The 83 exports left: what another lane's `extern "C"` block imports
(ee_base's platform layer for ee_game, ee_render, ee_ui, ee_sim; one ee_won_lobby fn for ee_game) and eight the
tools' C++ test drivers link (PlatFont*, PlatSocketLastError, gPlatSimPortOffset, PlatTimeMilliseconds,
ee_ustring_startup_path, ee_error_record_native). The 24 import blocks left are the C runtime, SDL3 and the OS.

What was done:
- 1,466 `#[no_mangle]` exports no C side calls became plain Rust fns (the ones still handed out as C callbacks keep
  `extern "C"` without the export). None was deleted: the "dead" ones are mostly WON Internet code, which is kept
  (port, not delete). Kept as exports: what another crate's `extern "C"` block imports (the ee_base platform layer
  for ee_game, ee_render, ee_ui, ee_sim), the harness symbols, and the few the tools' C++ test drivers link
  (PlatFont*, PlatSocketLastError, gPlatSimPortOffset, PlatTimeMilliseconds, ee_ustring_startup_path,
  ee_error_record_native).
- ee_won_net: one owned `CFile` for every stdio stream the WON code opens, one `PlatLock`/`Held`/`PlatSignal` for
  the seven copies of mutex guards and events, the auth, peer-auth and GameSpy C ABI as references, slices, `Vec`
  and `Option`; the Sync impls nothing needed are gone.
- ee_won_gui/ee_won_lobby: the registry's lookups are typed (`Registered::KIND`, the kind comes from the type), the
  Box-pointer kinds (Button, Text, Shell) are handle-table objects with a typed `Handle<T>` like the rest, and the
  unsafe `registry::get` is gone; handles carry a generation, so a stale one finds nothing. The widget host and
  layer fn types are safe Rust fns. Fixed: the handle families' layer overrides never ran (the macro's parameters
  were swapped).
- The LAN game crashed on the round's base (the earlier unsafe pass, f3404f600 / 507411e88); fixed here and on
  `fix-won-lan` for `rust`: the game window's handle dereferenced as a pointer (now a typed `Handle<EeWonWindow>` in
  `gamewin::Parts`), a transfer lookup hoisted out of its match (every op read its argument as a RefCount), twelve
  lobby object tables made `thread_local!` (the game thread saw none: now `ee_won_net::shared::SharedTable`), and
  the layer macro's swapped parameters.
- Phase 2 in the lane: every import of ee_base's Plat* exports from ee_base itself, ee_won_net, ee_won_gui and
  ee_won_lobby is a direct call (plat_sys::file::imp, plat_sys::thread::imp, plat_sdl::exports), with the typed
  handles (PlatFile, PlatFind, PlatFileResult, PlatInputEvent) instead of c_void/int.
- ee_base: plat_core <-> plat_sys/plat_sdl/input calls that went through link-time imports (two crates before the
  restructure) are direct calls; the POSIX build compiles again (`terminated` was test-only).

What is left:
- The remaining unsafe is phase 3 shape: C-layout component memory read through `isize` addresses (ee_won_gui
  compmade, compmem, cfggame, gamewin), `*mut c_void` RefCount objects with per-class hook tables (ee_won_net
  cppcore, opobj, qsock, servconn, udp*), FSFileSpec's C records (ee_base fs). They need typed objects
  (`Rc`/`Weak` widget refs, owned ops), not signature edits.
- ee_base's exports other lanes import (`PlatFOpen`, `PlatFile*`, `PlatWindow*`, `ee_ge_*` math) keep their C
  signatures until those lanes' import blocks become direct calls.
- `handles::insert` still returns `*mut T` for ~30 widget types (each needs a whole conversion to `Handle<T>` or an
  `Rc` newtype, per the 2026-12-05 object-reference rule).
- `tools/won_host_coverage.py` reads `include/rust/won_lobby/lobbyctl.h`, which no longer exists: it fails at the
  round's base already (the review lane is repairing it).

## Phase 3 WP0: Foundation (p3-wp0, 2026-12-05)

- Base: rust 776ea25d4; tip: 9cf58f360 (merged 4ff2f2069).
- Added `ee_sim::ids` (`ClassId`, `PlayerId`, `TilePos`, `SavedUnitId`, generational `UnitId`/`GoalId`/`GroupId`/`AreaId`/`EffectId` with slot-order `Ord`), `ee_sim::arena::Arena<K, T>` (LIFO free list mirroring `ee_base::util::pool::EeUtilPool`, `get2_mut`, slot-order iterators, unit tests), `ee_sim::World` skeleton (`world/state.rs`), and `ee_game::sim_world` owning the `World` and plumbing `&mut World` into `units/tick.rs`, `units/upd_entry.rs`, and `netmsg/bodies.rs`.
- Partitioned `world/view.rs` and `world/layout.rs` by Phase 3 family (WP-A..E).
- Census: 0 delta across all `[unsafe]` and `[crust]` forms (`ee_sim` 5798, `ee_game` 6420); `--ratchet 776ea25d4` PASS.
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, oracle seeds 2-7 identical, `gates.sh` GATES PASS.

## Phase 3 Track U: ee_ui and ee_game/screens object references (p3-ui, 2026-12-05)

- Base: rust 776ea25d4; tip: cdedd44b1 (merged 953df386e).
- Removed all 8 `HandleTable`s in `crates/ee_game/src/screens/` and deleted `screens/handle_table.rs` (`icon_bar_ffi`, `editor_actions_ffi`, `editor_elevation_ffi`, `editor_map_ffi`, `editor_terrain_ffi`, `editor_groups_ffi`, `editor_whole_ffi`).
- Removed all 15 `HandleTable`s in `crates/ee_ui/src/` and deleted `ee_ui/src/handles.rs` (all 15 whole-object families now live in `ee_ui::direct::refs` as typed `Arc<T>` refs and `Option<Arc<T>>` slots in `RustControlObj<T>` / `RustShellObj<T>`).
- Census (`776ea25d4` -> `cdedd44b1`, `--ratchet 776ea25d4` PASS): `ee_ui` `unsafe_total` 731 -> 719 (`extern_c_fn` 93 -> 47, `raw_ptr_fns` 326 -> 284, `ptr_casts` 385 -> 324); `ee_game` `unsafe_total` 6420 -> 6381 (`raw_ptr_fns` 1854 -> 1826, `ptr_casts` 5155 -> 5046).
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, `sim_editor.py` PASS (14448 lines), `sim_editor.py --civbuilder` PASS (4062 lines), `gates.sh` GATES PASS.

## Phase 3 WP-A: Unit classes and stats (p3-wpa, 2026-12-05)

- Base: rust d10177736; tip: be1be9d81 (merged 724ee46ee).
- Moved `UnitClass` (`gUnitClassTable` deleted from `global_objects.rs`, `OBJECTS` 38 -> 37) and `UnitClassUpgrade` into `ee_sim::World` (`world/unit_class.rs`, `world/unit_class_upgrade.rs`, `world/state.rs`).
- Dropped unit-class reference counting; retired `EeUnitClassObj`, `EeUnitClassUpgradeObj`, `EeUReferenceCounter`, `UnitClassHead::BASES`, and `EeWorldLayout::unit_class_table`; replaced `stats.rs` volatile reads with safe `stats_from_fields` and migrated `ee_render` `ClassView`/`StatsView` `world_field!` callers.
- Census (`d10177736` -> `be1be9d81`, `--ratchet d10177736` PASS): `ee_sim` `unsafe_total` 5798 -> 5777 (`repr_c` 606 -> 602, `raw_ptr_fns` 1410 -> 1404); `ee_game` `unsafe_total` 6420 -> 6411 (`repr_c` 338 -> 334, `ptr_casts` 5155 -> 5148).
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, oracle seeds 2-7 identical, `gates.sh` GATES PASS.

## Phase 3 WP-B: Players and computer players (p3-wpb, 2026-12-05)

- Base: rust 5b184a0b8; tip: a7c1fb569 (merged 37d27025a).
- Added owned `Player` and `ComputerPlayer` structs in `ee_sim::World` (`world/player.rs`, `[Option<Box<Player>>; 17]`), removed `ComputerPlayerHead` and `cp::timers::STATE`, re-implemented `PlayerView` over `&Player` without `world_field!`, and dropped 20 `#[repr(C)]` attributes.
- Census (`5b184a0b8` -> `a7c1fb569`, `--ratchet 5b184a0b8` PASS): `ee_sim` `unsafe_total` 5798 -> 5757 (`repr_c` 606 -> 587, `ptr_casts` 1983 -> 1979); `ee_game` `repr_c` 338 -> 337 (`ptr_casts` 5046 -> 5038).
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, oracle seeds 2-7 identical, saveload matrix PASS, `scenario_check` 28/28 PASS, `gates.sh` GATES PASS.

## Phase 3 Track W: ee_won_gui and ee_won_lobby object references (p3-won, 2026-12-05)

- Base: rust 776ea25d4; tip: fd576a2cc (merged 2b0ec4423).
- Converted all 12 `SharedTable`s in `ee_won_lobby` and all 34 raw-pointer `handles::insert` tables in `ee_won_gui` to typed `Arc<T>` newtypes with `Weak` back-references and deleted `handles::insert`.
- Census (`776ea25d4` -> `fd576a2cc`, `--ratchet 776ea25d4` PASS): `ee_won_gui` `unsafe_total` 1223 -> 1179 (`raw_ptr_fns` 507 -> 383, `c_named_fns` 312 -> 175, `ptr_casts` 1265 -> 1099); `ee_won_lobby` `unsafe_total` 748 -> 734 (`raw_ptr_fns` 362 -> 319, `ptr_casts` 964 -> 899); `ee_game` `unsafe_total` 6420 -> 6404.
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, `gates.sh` GATES PASS (including `lan-game`).

## Phase 3 WP-C: Map, tiles and areas (p3-wpc, 2026-12-05)

- Base: rust c479fa542; tip: bd69d21e6 (merged 36cae6bfa).
- Moved `Map`, `Tile` (with `Vec<u64>` H5 unit lists, per-tile `Vec<u32>` visibility, `Vec<usize>` doppelgangers), and `AreaTable` (`Arena<AreaId, Area>`, H2 `BTreeSet<AreaId>`) into `ee_sim::World` (`world/map.rs`, `astar/objects.rs`).
- Retired `MapHead`, `EeMapObjects`, `EeTileObj`, `TileUnitNode`/`NODE_POOL`, `#[repr(C)]` on `map_fields.rs`, and 11 map/tile `EeWorldLayout` offsets; re-implemented `MapView`/`TileView` directly over `&Map`/`&Tile`.
- Census (`c479fa542` -> `bd69d21e6`, `--ratchet c479fa542` PASS): `ee_sim` `unsafe_total` 5777 -> 5757 (`repr_c` 602 -> 594); `ee_game` `unsafe_total` 6372 -> 6334 (`ptr_casts` 5039 -> 5024); `ee_render` `repr_c` 322 -> 319.
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, oracle seeds 2-7 identical, `scenario_check` 28/28 PASS, `sim_editor.py` + `--civbuilder` PASS, `gates.sh` GATES PASS.

## Phase 4 Track P: ee_base platform FFI containment (p3-plat, 2026-12-05)

- Base: rust dd677eb7b; tip: 98c05a954 (merged e589310f7).
- Eliminated the last `static mut` in `ee_base` (`random::gURandomTraceHook` -> `AtomicUsize` + safe `set_trace_hook`), removed 48 dead `#[no_mangle]` and 47 dead `extern "C"` exports, made `fs/archive.rs`, `fs/file.rs`, and `plat_ui/font.rs` rasterization safe Rust, documented OS FFI containment invariants in `plat_sys`/`plat_sdl`, and enabled `deny(unsafe_op_in_unsafe_fn)` on 20 audited modules.
- Census (`dd677eb7b` -> `98c05a954`, `--ratchet dd677eb7b` PASS): `ee_base` `unsafe_total` 1570 -> 1550 (`static_mut` 1 -> 0, `no_mangle` 82 -> 34, `extern_c_fn` 132 -> 85, `repr_c` 86 -> 72, `ptr_casts` 198 -> 188); `ee_game` `unsafe_total` 6356 -> 6355.
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, `gates.sh` GATES PASS.

## Phase 3 Round-1 Follow-ups (p3-followups, 2026-12-05)

- Base: rust 05591071b; tip: 4fc7758c6 (merged 33ff7bf0a).
- Fixed `scenario_host.rs` `world_y` hoist, hotkey `"(D + )"` label for unnamed keys (`ee_ui/hotkey.rs`, `screens/status_button.rs`), and `test_fixture.rs` null/OOB guards (with unit tests).
- Retired the last WP-C layout offset (`EeWorldLayout::tile_units` and `Tile::units_len`); ported `tools/gx_test` GPU checks into `ee_render/src/gx/gpu.rs` unit tests, moved `GX.h` to `tools/sdl_test/GX.h`, and deleted `tools/gx_test`.
- Census (`--ratchet 05591071b` PASS): `ee_game` `ptr_casts` 5006 -> 5005, all other metrics unchanged.
- Checks: rust gate PASS, `build.py --sim` & `--test-profile windowed-software` 0/0, release cargo build PASS, oracle seeds 2-7 identical, `gates.sh` GATES PASS.

## Sim records lane (sim-records, 2026-12-09)

Base: rust 59bdf152c. Record-pointer subsystems of ee_sim made typed, owned data.

- **Tech tree nodes, epochs and node data**: owned by the world's tech store (`ee_sim::tech::store::TechStore` in
  `World`, kept across games): `Arena<TechNodeId, TechNode>` (an epoch is a node with `EpochLists`: its nodes by id
  as `TechNodeId`s, its loaded classes) and `Arena<TechDataId, TechNodeData>` (the record plus its unit classes and
  cost tables, shared by a tree's copies by id). `EeTechNodeRef {obj, node, data}` is gone (walks take
  `TechNodeId`), as are `node_drop`, `lists(usize)`, `data_drop`, `mLists`, `mClassTable` and the host's
  `EPOCH_NODES` raw buffer. Store access is short `with`/`with_mut` windows (never across a host call). Ids cross
  integer host arguments as `TechNodeId::to_raw` (`tree_objects::handle`/`from_handle`; ee_game
  `tech_tree::objects::handle_of`/`node_of_handle`); the UI call record's `mNode` is `Option<TechNodeId>`. The host
  table lost `ee_gamecpp_tech_obj_get`/`_obsolete`/`_unit_class` (ee_sim's own); the others take `TechNodeId`.
- **Message codec**: `ee_sim::netmsg::ffi` exports/imports over typed members (`Outgoing`/`Member`,
  `Imported`/`Incoming`, a `Source` for the received bytes) instead of raw `EeNetMsgSlot` pointers; the header's
  wire order is `ne_records::wire_header`/`set_wire_header`. The builder registry (a static table of transmuted fn
  pointers) is gone: `lle::nemsg::convert_memory` dispatches on the type's range.
- Census vs 59bdf152c: ee_sim unsafe_total 118 -> 100 (tech/tree_objects 4 -> 0, tech/nodes 1 -> 0, netmsg/ffi
  9 -> 0, netmsg/ne_records 4 -> 0); ee_game 2491 -> 2470. The raw pointers left in the codec's callers are
  ee_game's own message objects (`lle/netrecord.rs` +5, `lle/nemsg.rs` +1: the record's malloc'd block, a received
  buffer with no length), now visible as `unsafe` there.
- Left at a boundary: the trees themselves (an address: `gTechTree`'s zeroed static storage, the player's
  `TechTreeHandle`, `TechCtx`, trees passed through i64 host arguments); the game's and engine's message objects
  (`P` addresses with C-layout byte records); scenario elements (`scenario/elements.rs`, `host_native.rs`) and the
  units record pointers (goals, atc, unit_file, player_native, rust_goal, upgrade_media) were not reached.

## Census laundering (sim-launder, 2026-12-09)

Part of the ee_sim 5,798 -> 118 fall above was laundering (safe fns dereferencing addresses they are given).
The inventory, what was made `unsafe` again or typed, the census rise (ee_sim 100 -> 740 vs rust 94805db54) and the follow-up work:
docs/progress/census-laundering.md.
