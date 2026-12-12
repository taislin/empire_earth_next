# Unsafe code in `ee_game` after iced Phase 3

## Second burndown checkpoint

At `b6bc3f9c8`, the Linux compiler found **1,143 distinct unsafe locations
in 191 files**, down 104 this round and 223 (16.3%) since winit. The
[per-file CSV](ee-game-unsafe-by-file.csv) includes all four snapshots.

| Measure | Winit | Burndown 1 | Burndown 2 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 1,305 | 1,199 |
| Distinct compiler locations | 1,366 | 1,247 | 1,143 |
| Locations in `screens/` | 1,055 | 940 | 838 |
| Compiler reports | 3,154 | 1,281 | 1,174 |
| Global World access sites | 262 | 262 | 262 |

The compiler now checks the lifetime of each screen text input. Vector
and numeric outputs borrow the caller's storage exclusively. The cursor
host receives a three-element array, so the size is part of the type.
An isolated compiler check accepted an append containing an embedded NUL
and rejected an expired input, two simultaneous mutable borrows, and a
second use of a moved output.

Lobby option guards pair acquisition and release across 28 transactions.
The random-map flow still hands the lock to the code that fills the lobby
or ends setup. Tests cover both exits and reverse-order cleanup when
unwinding through nested locks. Wall and gate placement release the
record borrow before a callback can reenter the editor.

The campaign editor shares the host's campaign constructor and accesses
its string fields by name. The editor record still has a process-lifetime
handle. Other remaining review areas include raw scratch storage, object
lifetimes in action callbacks, and UI thread state. Four files reached
zero locations this round under `screens/`.

- `campaign_model_calls.rs`
- `game_cpp.rs`
- `hud_sends.rs`
- `placement_ffi.rs`

### Verification of the second batch

Both Linux releases built. The workspace gate passed 7,306 tests, with
8 ignored, plus strict Clippy and formatting. The unsafe ratchet and
strict callback inventory passed. The two executable entry points still
had zero compiler reports. Windows cross-Clippy passed both profiles
with the Lua link override. Native Windows execution remains unverified.

The live iced tour covered 70 milestones across 26 forms with 90 clicks.
The editor saved and reopened a campaign, and its replay matched 9,358
retained lines. The gameplay tour, AI match and password-protected lobby
test passed. The LAN host and joiner both reached physics tick 2,652.
Seed 2 matched 106 simulation and three effects digests. Four additional
streams lack references. The live checks do not replace frozen screenshot
comparisons.

## First burndown checkpoint

At `7b72c4dc6`, the Linux compiler found **1,247 distinct unsafe locations
in 195 files**, down 119 (8.7%) from the winit snapshot. Of those remaining,
940 are in `screens/`. Neither executable entry point produced an unsafe
diagnostic. The [per-file CSV](ee-game-unsafe-by-file.csv) tracks
the snapshots, including zeroes for files cleared in this round.

| Measure | Winit | Burndown 1 | Removed |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 1,305 | 120 |
| Distinct compiler locations | 1,366 | 1,247 | 119 |
| Locations in `screens/` | 1,055 | 940 | 115 |
| Compiler reports | 3,154 | 1,281 | 1,873 |
| Rust-only C ABI functions | 28 | 27 | 1 |
| Global World access sites | 262 | 262 | 0 |

The dispatch macro accounted for **one location and 1,755 reports**.
The generated implementation now calls each Rust function directly.
Campaign and record names append to borrowed vectors, the wonder countdown
writes to a borrowed number, and damage and cloak modifiers pass values
through the simulation host. Both modifier callers used separate input
and output slots. Each effect still reads the original input, and the
last matching effect supplies the result.

| File under `screens/` | Before | After | Main change |
|---|---:|---:|---|
| `es_direct.rs` | 98 | 68 | Typed settings, options, chat colour and audio device names |
| `civ_direct2.rs` | 53 | 26 | Scoped file access and bounded text borrows |
| `str_direct.rs` | 35 | 12 | String record methods and direct resource lookup |
| `fs_direct.rs` | 36 | 19 | Owned archive allocation and file operations |
| `ui15a_direct.rs` | 147 | 133 | Placement transforms, player views and typed records |
| `area_effect_ffi.rs` | 6 | 3 | Borrowed modifier output |
| `game_cpp.rs` | 4 | 3 | Direct dispatch |

The other four removals cleared `gamecpp/stats_history.rs` and
`gamecpp/teams.rs`. Some existing file and record APIs still accept raw
handles. Their callers must supply live objects. Counts alone cannot
verify those lifetimes. The next priorities are borrowed shim text and
output parameters, scoped option locks, and the remaining scratch records
in `ui15a_direct.rs`.

### Verification

Both Linux release profiles built. The workspace gate passed 7,303 tests
with 8 ignored, strict Clippy and formatting. The unsafe ratchet and
strict callback classification passed. Windows Clippy passed for both
profiles with the Lua link override. This did not run Windows binaries.

The live Linux iced walkthrough passed 70 milestones across 26 forms
with 90 clicks. This was an interaction check. The [existing frozen
screenshot differences](winit-loop-audit.md#frozen-screenshots) were
not reclassified. The editor test saved and reopened a campaign, and the
editor replay matched 9,358 retained Linux lines. The gameplay tour, AI
match and two-process LAN game passed. Seed 2 matched 106 simulation and
three effects digests, with four additional streams lacking references.

## Winit update

At `0988b9297`, the same Linux audit found **1,366 distinct locations**
across 197 files. The only file whose compiler counts changed was
[`screens/es_direct.rs`](../../crates/ee_game/src/screens/es_direct.rs).
Setting window size, fixed sizing and fullscreen now uses safe platform
calls. The fourth textual removal was the unsafe signature of the Windows
message hook, excluded from the Linux build.

| Measure | Phase 3 | After winit |
|---|---:|---:|
| Textual occurrences | 1,429 | 1,425 |
| Compiler reports | 3,157 | 3,154 |
| Distinct locations | 1,369 | 1,366 |
| Locations in `screens/` | 1,058 | 1,055 |
| Locations and reports in `screens/es_direct.rs` | 101 | 98 |

The detailed breakdown below preserves the Phase 3 baseline.

## Phase 3 baseline

Snapshot taken on 2026-12-12 at `2e40b6b4c`, after removal of `ee_ui` and before
the winit migration. The compiler run used Linux x86-64, rustc 1.99.1, the
default feature set and the dev profile. See the [full per-file counts](ee-game-unsafe-by-file.csv)
and the [object model plan](unsafe-phase3-plan.md).

**1,058 of 1,369 distinct compiler-reported locations (77.3%) are in
`screens/`.** The bulk of the work there connects screen actions to engine
records, thread messaging and shared state. The Linux build reported zero
locations in `iced_ui/` and zero in either executable entry point. Both
executables call the shared library.

## Three ways to count

| Measure | Result | Interpretation |
|---|---:|---|
| Repository census | 1,429 | Textual occurrences of the word `unsafe` outside files classified as tests |
| Rust compiler reports | 3,157 | All `unsafe_code` diagnostics, including expanded macros |
| Distinct source locations | 1,369 | Unique primary spans by file, starting line and column across 197 files |

The census includes comments, strings, inline test code and target-specific
source. It separately counted 112 occurrences in test files. The compiler
only sees enabled code and also reports unsafe attributes. A location may
cover several operations. These counts measure maintenance work and cannot
establish soundness or count defects.

| Compiler diagnostic | Distinct locations |
|---|---:|
| Unsafe blocks | 1,114 |
| Unsafe functions and methods | 248 |
| Unsafe trait implementations | 5 |
| Unsafe export attributes | 2 |

The five trait implementations cover `Send` and `Sync` for `EeCpAiEntry`,
and `Sync` for `Storage<N>`, `EeRef` and `SceneCell`. Review synchronization
and object lifetime invariants independently of the high-volume adapters.

## Where the compiler reports originate

| Under `crates/ee_game/src/` | Distinct locations | Reports |
|---|---:|---:|
| `screens/` | 1,058 | 2,840 |
| `gamecpp/` | 122 | 122 |
| Top-level source files | 74 | 74 |
| `rts/` | 45 | 45 |
| `lle/` | 30 | 30 |
| `sim_driver/` | 22 | 28 |
| `app/` | 14 | 14 |
| `fixture/` | 3 | 3 |
| `tech_tree/` | 1 | 1 |
| `iced_ui/` | 0 | 0 |
| **Total** | **1,369** | **3,157** |

One block in `shim_call!` (since removed, `screens/game_cpp.rs:362` at `2e40b6b4c`)
expands 1,755 times. It wraps calls to Rust paths, some of which accept raw
pointers. The macro allows `unused_unsafe`, so an expansion can wrap a safe
call. The entire file accounts for 1,758 reports at four locations. Removing
a redundant wrapper can reduce the report count sharply while leaving the
underlying pointer and ownership contracts unchanged.

### Largest files by distinct locations

| File | Sites | Operations to review |
|---|---:|---|
| `screens/ui15a_direct.rs` | 147 | Campaign scratch records, viewport reads, audio, networking and game state |
| `screens/es_direct.rs` | 101 | Option locks, global state, session operations and event posting |
| `screens/civ_direct2.rs` | 53 | Upgrade and class pointers, player and technology records |
| `screens/game_actions_ffi.rs` | 40 | Action dispatch, selection, physics and click handling |
| `screens/fs_direct.rs` | 36 | File paths, byte slices and string lifetimes |
| `screens/str_direct.rs` | 35 | String allocation, conversion and destruction |
| `screens/ui14a_direct.rs` | 34 | Mutable form records and dispatch |
| `screens/uit_direct.rs` | 27 | Typed access to records stored by address |
| `screens/civ_direct.rs` | 24 | Civilization and player data |
| `screens/ui_objects_ffi.rs` | 24 | UI thread construction and message delivery |

## Related repository metrics

The census found 1,162 unsafe blocks, 257 unsafe functions, five unsafe
implementations, 151 `repr(C)` declarations, 18 C import blocks, zero
`static mut` declarations and zero `no_mangle` attributes. The
[callback inventory](h1b-extern-c-list.md) classified 28 of the 30 C ABI
functions as Rust-only. The two foreign callbacks were the Windows test
presentation bridge and the POSIX fault handler.

| Other source patterns | Count |
|---|---:|
| C type references | 3,153 |
| Casts to raw pointers | 1,961 |
| Functions with raw pointer parameters | 1,155 |
| Integer dispatch functions | 1,080 |
| C-style `ee_` function names | 973 |
| Functions with at least three plain integer parameters | 654 |
| Global World access sites | 262 |

These categories overlap. World access includes 34 direct hooks, 67 token
reads and 161 calls through wrappers.

## Original cleanup order at Phase 3

1. Split safe calls out of `shim_call!`. Document the preconditions at the
   remaining unsafe boundaries. Check each call for lifetime and aliasing.
2. Replace the two largest screen adapters' raw record lookups and manual
   lock pairs with typed accessors and scoped guards. Check cancellation,
   reentrant callbacks and teardown before removing the old paths.
3. Move string and path conversions to borrowed slices or owned values,
   then migrate civilization, editor and HUD actions to typed domain APIs.
4. Review the 28 Rust-only callbacks and the five thread-safety implementations.
   Keep actual platform integrations isolated and verify them on their targets.

Compare both census and compiler counts after each change. Exercise the
affected screens, gameplay, LAN and deterministic replay. Track macro
expansion counts separately so they cannot obscure changes in distinct sites.

## Reproduce

Run in a checkout of the measured commit with the same toolchain and features.
The compiler flags below apply to the named target only.

```sh
python3 -I tools/port/unsafe_census.py
python3 -I tools/port/extern_c_classify.py --strict
cargo rustc --locked -p ee_game --lib --message-format=json -- -Wunsafe-code > /tmp/ee-game.jsonl
cargo rustc --locked -p ee_game --bin ee-aoc -- -Wunsafe-code
cargo rustc --locked -p ee_game --bin ee-sim -- -Wunsafe-code
```

Compare a new Linux audit against the latest two CSV columns. Use
`--check` to require an exact match. Omitting it prints the differences
without failing on deliberate removals.

```sh
python3 -I tools/port/ee_game_unsafe.py /tmp/ee-game.jsonl
```

The comparison uses primary source spans before following expansion links.
It checks counts per file. Equal counts cannot detect a new unsafe block
that replaced another in the same file. Review the source diff as well.
