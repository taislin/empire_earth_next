# Unsafe Burndown Phase 3 — Linux 6-Lane Handoff

Date: 2026-12-06  
Source branch: `rust` @ `d6cd3f665` (merged with `origin/rust` `7f4a16fb6`, `cargo check --workspace --all-targets` PASS)  
Reference plan: [unsafe-phase3-plan.md](unsafe-phase3-plan.md)

---

## 1. Transfer Mechanics (Windows -> Linux)

All Windows worktrees from the 3-lane run have been closed and removed cleanly. Three in-flight branches hold preserved work ready to resume on Linux.

**On Windows (before switching):**
```bash
git push origin rust
git push origin p3-wpd p3-won-net p3-screens-render
```

**On Linux (after fetching):**
```bash
git fetch origin
git checkout rust && git merge --ff-only origin/rust
# Verify Linux build + headless gates once on the base tip:
python3 -I tools/xbuild.py game -j $(nproc)
python3 -I tools/rust_build.py gate
bash tools/gates.sh
```

Note: `tools/gates.sh` now auto-wraps with `xvfb-run` when `DISPLAY` is unset on headless Linux (`7f4a16fb6`). Use `python3 -I tools/harness/slot.py run --owner <branch> -- bash tools/gates.sh` for concurrent lanes (bump `EE_HARNESS_SLOTS` if running >3 live gate sessions at once on the larger box).

---

## 2. Completed & Merged on `rust` (`d6cd3f665`)

| Package | Merge Commit | Summary |
|---|---|---|
| **WP0 Foundation** (`p3-wp0`) | `4ff2f2069` | `ee_sim::ids`, LIFO `Arena<K, T>` mirroring `pool.rs`, `ee_sim::World` skeleton, `&mut World` plumbed into tick & commands, `view.rs`/`layout.rs` family partitions. |
| **Track U** (`p3-ui`) | `953df386e` | Removed all 23 `HandleTable`s (15 in `ee_ui`, 8 in `ee_game/screens`), deleted `ee_ui/src/handles.rs` and `ee_game/src/screens/handle_table.rs`. |
| **WP-A Unit classes & stats** (`p3-wpa`) | `724ee46ee` | Moved `UnitClass` (`gUnitClassTable` deleted) and `UnitClassUpgrade` into `ee_sim::World`, dropped class refcounts, retired `EeUnitClassObj`/`EeUnitClassUpgradeObj`/`EeWorldLayout::unit_class_table`. |
| **WP-B Players & CP** (`p3-wpb`) | `37d27025a` | Owned `Player` and `ComputerPlayer` in `World` (`[Option<Box<Player>>; 17]`), removed `ComputerPlayerHead` and `cp::timers::STATE`, re-implemented `PlayerView` over `&Player`, dropped 20 `#[repr(C)]`. |
| **Track W** (`p3-won`) | `2b0ec4423` | Converted all 12 `SharedTable`s in `ee_won_lobby` and all 34 raw-pointer `handles::insert` tables in `ee_won_gui` to thread-safe `Arc<T>` newtypes + `Weak` back-refs; deleted `handles::insert`. |
| **WP-C Map, tiles & areas** (`p3-wpc`) | `36cae6bfa` | Owned `Map`, `Tile` (H5 `Vec<u64>` unit lists, per-tile visibility, doppelgangers), and `AreaTable` (`Arena<AreaId, Area>`, H2 `BTreeSet<AreaId>`) in `World`; retired `MapHead`, `EeMapObjects`, `EeTileObj`, `TileUnitNode`/`NODE_POOL`, and 11 layout offsets. |
| **Track P** (`p3-plat`) | `e589310f7` | `ee_base` now has **0 `static mut`**, -48 `#[no_mangle]`, -47 `extern "C"`, safe `fs/archive.rs`, `fs/file.rs`, `plat_ui/font.rs`, `deny(unsafe_op_in_unsafe_fn)` on 20 audited modules. |
| **Round-1 Follow-ups** (`p3-followups`) | `33ff7bf0a` | Fixed `scenario_host.rs` `world_y` hoist, hotkey `"(D + )"` label, `test_fixture.rs` null/OOB guards; retired last WP-C offset (`EeWorldLayout::tile_units`); ported `tools/gx_test` to `ee_render` Rust GPU tests and deleted `tools/gx_test`. |
| **Linux Support** (`origin/rust`) | `d6cd3f665` | Merged `b423b1044` (`c_long`/`c_ulong` -> `i32`/`u32`) and `7f4a16fb6` (headless Linux `gates.sh`). |

### Census Progress (`776ea25d4` -> `d6cd3f665`)

| Metric | Start (`776ea25d4`) | Now (`d6cd3f665`) | Delta |
|---|---:|---:|---:|
| `unsafe_total` | 21,538 | **21,264** | -274 |
| `unsafe_blocks` | 15,511 | **15,305** | -206 |
| `unsafe_fn` | 5,753 | **5,687** | -66 |
| `no_mangle` | 109 | **61** | -48 |
| `repr_c` | 1,857 | **1,797** | -60 |
| `static_mut` | 42 | **41** | -1 (`ee_base` = 0) |
| `crust_raw_ptr_fns` | 7,383 | **7,131** | -252 |
| `crust_ptr_casts` | 11,070 | **10,612** | -458 |
| `crust_c_types` | 39,665 | **15,555** | -24,110 |

Remaining `unsafe_total` by crate: `ee_game` 6,318 · `ee_sim` 5,716 · `ee_render` 2,926 · `ee_won_net` 2,117 · `ee_base` 1,550 · `ee_won_gui` 1,179 · `ee_won_lobby` 734 · `ee_ui` 719.

---

## 3. Preserved In-Flight Branches (Ready to Resume on Linux)

1. **`p3-wpd` @ `1b902c6f6` (WP-D: Goals & groups — HIGHEST PRIORITY, unblocks WP-E)**
   - **Status:** Clean working tree, 4 complete implementation commits:
     - `cf86d5442` Goals arena + all 11 goal-kind `Mutex<BTreeMap<u64, State>>` tables moved into `World::goals`
     - `fc975f093` Unit groups moved into `World::groups` arena; retired `active_group_*` layout offsets
     - `ea4a9fa75` Patrol groups moved into `PatrolGroups` arena; dropped `EeUnitsBuildUnit` `repr(C)`
     - `1b902c6f6` `EeUnitsGoalBase` made opaque; all goal field reads routed through arena
   - **Next step:** Create Linux worktree on `p3-wpd`, `git merge rust` (small conflict in `world/state.rs` + `c_long`/`c_ulong` -> `i32`/`u32`), run full verification (rust gate, build, `--ratchet`, oracle seeds 2–7, saveload matrix, `gates.sh`), merge into `rust`.

2. **`p3-won-net` @ `5c95aa5b0` (`ee_won_net` object model)**
   - **Status:** 10 clean commits through `9d41cd258` (dropped `repr(C)`, replaced CRT `extern "C"` blocks, removed 44 dead C wrappers, replaced all C hook tables `Http*`, `RouteConn`, `AuthFlow`, `QueueSocket`, `Udp*`, `ServerConn`, `SocketOp`/`Timer`/`Container` with Rust traits) + 1 unverified WIP commit `5c95aa5b0` (27 files: refcount/pointer cleanup).
   - **Next step:** Create Linux worktree on `p3-won-net`, `git merge rust`, inspect/finish `5c95aa5b0` (or reset to `9d41cd258` if cleaner), run full verification (`rust_build.py gate`, `--ratchet`, `gates.sh` incl. `lan-game`), merge into `rust`.

3. **`p3-screens-render` @ `6e7d058e1` (WP-A Screens tail + `ee_render` non-unit cleanup)**
   - **Status:** 1 unverified WIP commit `6e7d058e1` (54 files) implementing Part 1: migrating `screens/`, `gamecpp/`, `ee_sim`, and `ClassView`/`StatsView` off `UnitClassHead`/`UnitClassUpgradeHead` and 7 WP-A `EeWorldLayout` offsets. Part 2 (`ee_render` non-unit cleanup) not yet started.
   - **Next step:** Create Linux worktree on `p3-screens-render`, `git merge rust`, finish Part 1 (plus the remaining 2 WP-A layout offsets `unit_class_fields`/`class_links` once `p3-wpd` merges), do Part 2 (`ee_render` non-unit cleanup), verify (`sim_editor` + oracle + `gates.sh`), merge into `rust`.

---

## 4. Recommended 6-Lane Linux Execution Plan

### Wave A — Immediate (6 disjoint parallel lanes)
| Lane | Branch | Scope |
|---|---|---|
| **Lane 1** | `p3-wpd` | **Finish & merge WP-D** (implementation done; merge `rust` + verify). **Unblocks WP-E.** |
| **Lane 2** | `p3-won-net` | **Finish & merge `ee_won_net`** (`unsafe_total` 2,117). |
| **Lane 3** | `p3-screens-render` | **Finish & merge WP-A screens tail + `ee_render` non-unit cleanup** (`unsafe_total` 2,926). |
| **Lane 4** | `p3-sim-cleanup` | **WP-B/C cross-family cleanup** before WP-E: retire `cp/*` `EeAStarAreaObj` raw casts, `units/map_words` dead helpers, `ee_game/gamecpp/global_objects.rs` non-unit `Storage` statics (33 `static_mut` left in `ee_game`). |
| **Lane 5** | `p3-base-p4` | **Track P round 2 (`ee_base`, 1,550 unsafe)**: safe `fs/` (`FSFileSpec`), `ts/`, `ustring/`, `math/ffi.rs`; port remaining C++ test drivers (`sdl_test`, `tcp_test`, `rmap_gate`) to Rust tests and delete their remaining 30 `#[no_mangle]` exports. |
| **Lane 6** | `p3-ui-won-p2` | **UI / WON GUI phase 3 follow-through**: `ee_won_gui` C-layout component memory (`compmade`/`compmem`/`cfggame`/`gamewin`, 1,179 unsafe) and `ee_ui` remaining 3 `by_cpp` structs (`Control`/`Background`/`HotKey`) + `isize` op dispatchers (719 unsafe). |

### Wave B — As Soon As `p3-wpd` Merges
- **Lane 1** immediately rolls into **`p3-wpe-core` (WP-E Stage 1: Units Core)**:
  - `Arena<UnitId, Unit>` in `World` with `Dying` holder-count state (H6), `BTreeMap<SavedUnitId, UnitId>`, `UnitView` over arena, retire `ee_base/src/util/pool.rs` once unused, delete `EeWorldLayout`, `world_field!`, and `records.rs`.
- **Lanes 2–6** continue finishing their Wave A tracks (disjoint from `p3-wpe-core`).

### Wave C — Once `p3-wpe-core` Merges (6-Way Caller Split)
| Lane | Scope |
|---|---|
| **Lane 1** | `ee_sim/combat/` + `ee_sim/astar/` |
| **Lane 2** | `ee_sim/ai/` + `ee_sim/cp/` |
| **Lane 3** | `ee_sim/scenario/` + `ee_sim/tech/` |
| **Lane 4** | `ee_sim/units/` (prefixes `a*`–`p*`) |
| **Lane 5** | `ee_sim/units/` (prefixes `q*`–`z*`) |
| **Lane 6** | `ee_render/gfx/` effects (`UnitId` instead of `u64` + refcount callbacks) + `ee_game` HUD/editor `&World` readers |

---

## 5. Key Gotchas (Carry Forward to All 6 Lanes)

- **Skip `tools/port/gemini_sweep.py`** (owner instruction: only used by Claude).
- **`tools/port/unsafe_census.py` quirks:**
  - Scans raw text including doc comments: avoid standalone `unsafe`, `static mut`, `#[repr(C)]`, `#[no_mangle]` in comments. (`#[deny(unsafe_op_in_unsafe_fn)]` is safe.)
  - `crust_int_dispatch` flags any function parameter named `kind: i32`.
  - `crust_untyped_fns` flags even `#[cfg(test)]` helpers with >=3 `i32`/`u32`/`usize` params.
- **No `thread_local!` for cross-thread WON/UI state** (breaks LAN game).
- **Sub-record casts when dropping `#[repr(C)]`:** grep for casts to every sub-record/field-0 type across `ee_game` and `ee_sim`, not just the top-level head struct.
- **Always preserve CRLF** when appending to `docs/progress/unsafe-burndown.md` and `PORT_LEARNINGS.md` (write bytes via Python), and let the coordinator append docs at merge time to avoid lane merge conflicts.
