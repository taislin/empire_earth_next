# H1: a cargo-only build and no C ABI

The plan for docs/MODERNIZATION_PLAN.md H1, checked against the code at `rust` 713bd1caf (2026-12-07). Two phases:
H1a makes cargo the only build; H1b removes the C ABI that the C++ needed and nothing needs now.

**Why now:** there is no C or C++ source left (`src/` holds only `.rc` resources, `.cfg` files and their pictures).
The seams that served the C++ remain: `extern "C"` functions, `#[no_mangle]` exports, C-named raw-pointer functions
(`ee_<crate>_*`), the host-op dispatch `h(O::…)` that stood in for C++ calls, and the `cpp_shims!` traits. Most of
`ee_game/src/gamecpp`'s unsafe (about 1,700) and much of the census's crust metrics (`raw_ptr_fns`, `c_named_fns`,
`c_types`, `int_dispatch`) are this seam. Removing it removes them; making it "safe" keeps them.

## What already exists (do not redo)

- `ee_game` has bin targets `src/bin/ee_aoc.rs` and `src/bin/ee_sim.rs`; `cargo build --bin ee-aoc --bin ee-sim`
  builds both (about 2 minutes, debug) into `build/rust/` (`.cargo/config.toml`). CI (`ci.yml`) builds them.
- `.cargo/config.toml` links the static CRT (`+crt-static`).
- `ee_game/build.rs`: the Windows system libraries, `EE-AOC.rc` (icon 102, splash bitmap 112, cursor 104) compiled
  with `llvm-rc` and embedded, the harness's `/INCLUDE:` exports.
- `ee_base/build.rs`: SDL3 built from `sdl3-src`, the built-in fonts and the off-Windows icon embedded.
- The cargo-built `ee-aoc.exe` imports only Windows system DLLs, as `build.py`'s does. Its resources match but for
  `Language.rc`'s `IDD_AUTHENTICATE` dialog, which no code opens. The language strings are a generated Rust table
  (`ee_base/src/util/language_strings.rs`); nothing calls `LoadString`.
- No cbindgen headers are left.

## What still depends on `tools/build.py`

- **Everything that runs the game.** About 30 tools take `build/clang/exe/EE-AOC.exe` or `build/clang-test/...`:
  `fixture_game.py`, `lan_game.py`, `gates.sh`, `sim.py`, `sim_bench.py`, `sim_editor.py`, `make_play_dir.py`,
  `update_play_dir.py`, `eemodel`, `hbuild.py`, `layout_gen.py` among them. The cargo exe has never run a gate.
- **The test profile** (`build.py --test-profile windowed-software`): the cargo feature `ee_game/test_profile`.
- **The fixed image base 0x400000 and the `.map`.** `sim_driver/fault.rs` prints addresses to read against the
  `.map`; legacy harness tools read symbols from it (`exe_boot.py`, `fulllink_locator.py`, `save_load.py
  --fulllink`, `play.py`, `timeshim.py`, `windowed_overlay.py`).
- **POSIX:** `tools/xbuild.py` (1,857 lines) links the game and makes `Empire Earth AoC.app`; `posix.yml` uses it.
- **CI and releases:** `windows-exe.yml` and `release.yml` build with `build.py`.
- **Leftovers that do nothing now:** the `build/eex` staging and the object cache (`C:\EEX-objcache-store`):
  `build.py` compiles "0/0 units".

## Phase H1a: cargo is the build (one lane)

Each step is its own commit.

1. **Prove the cargo exe is the same game.**
   - Build: `cargo build --release --bin ee-aoc --bin ee-sim`, and the test profile with
     `--features ee_game/test_profile` into its own target dir (e.g. `CARGO_TARGET_DIR=build/cargo-test`).
   - Run the tour and `gates.sh` on it (`--exe`).
   - Run the oracle seeds 2-7 against the `build.py` exe's: the same Rust code, so the sim must be identical.
   - Any difference is a finding to explain before going on.
2. **One wrapper for every caller.** `tools/build_game.py` (about 50 lines) runs cargo and copies the exes to
   stable paths (e.g. `build/game/EE-AOC.exe`, `EE-SIM.exe`, and `build/game-test/` for the test profile). Keep the
   names the harness expects, or change the harness in the same commit.
3. **Crash reports without a `.map`.**
   - `fault.rs` prints each frame as module + RVA *and* a symbol name, resolved in-process: the `backtrace` crate
     reads the PDB through dbghelp on Windows.
   - Then drop `/BASE:0x400000`; ASLR stays on.
   - Prove it with a forced fault (an `EE_FAULT_TEST` env var or a test) that prints readable frames.
4. **Point everything at the new outputs.**
   - `fixture_game.py`, `lan_game.py`, `gates.sh`, `sim.py`, `sim_bench.py`, `sim_editor.py`, `make_play_dir.py`,
     `update_play_dir.py`, `eemodel` and every `--exe` default.
   - Grep `build/clang`, `clang-test` and `EE-AOC.exe` until only the legacy harness is left.
   - `layout_gen.py` and the `.map` readers belong to the retired legacy harness: leave them unused (see "Don't").
5. **POSIX.**
   - `xbuild.py game` becomes `cargo build --release --bin ee-aoc --bin ee-sim` plus a short bundling step for
     `Empire Earth AoC.app` (Info.plist, icon, binary).
   - `--sanitize address`: `RUSTFLAGS=-Zsanitizer=address` on nightly, or dropped if stable cannot; say which.
   - `xbuild.py test`, `fonttest`, `sdltest` and `census`: move to cargo tests, or delete. `census` counts C++ units
     and is obsolete.
   - `xbuild.py` ends at a few hundred lines or goes.
6. **CI and releases.** `windows-exe.yml`, `release.yml` and `posix.yml` on cargo (plus the bundling step); the
   release packages hold the same files as before.
7. **Delete.**
   - `tools/build.py`, `clang_build.py`, `units.py`, `verify.py`, `objcache.py`, `rsrc_rebuild.py`; the
     `build/eex` staging; the `ee.py` parts only they use; `EE_ORIG_SRC_ROOT` handling; the `staticlib`
     crate-type.
   - The C++-reading tools (`clang_forscope.py`, `clang_reftemp.py`, `clang_rtti_audit.py`, `cpp_deps.py`,
     `odr_check.py`, `dead_census.py`), each after checking it has no other use.
   - `eedata.py cppgen`/`cppgate` (the C++ seam over the text compiler) if nothing reads their output: check
     `include/` first.
   - Run the full check once here: this is a build-system change.
   - CLAUDE.md's build section must change, but agents may not edit CLAUDE.md: put the proposed text in the merge
     notes for the owner. Update README.md, docs/PORTING.md and docs/DEVELOPING.md.

## Phase H1b: no C ABI (after H1a; parallel lanes split by directory)

Today (713bd1caf):
- about 400 `extern "C" fn` definitions (about 600 mentions, with function-pointer types);
- 21 `#[no_mangle]`;
- 18 `cpp_shims!` seam traits;
- about 850 distinct host ops `h(O::…)` in `ee_game`.

The census tracks the crust forms (`tools/port/unsafe_census.py`).

1. **Classify every `extern "C" fn`** with a script that lists them and a committed list that marks each:
   - **(a) real foreign callbacks, which stay:** Win32 (window procedures, `timeSetEvent` thunks, the vectored
     exception handler, thread entries), SDL callbacks, Lua `lua_CFunction`s (until MODERNIZATION_PLAN D), anything
     another library calls.
   - **(b) former C++ seams that only Rust calls:** these become plain Rust functions.

   The list is the burn-down list.
2. **`#[no_mangle]`.**
   - `WinMain` and `ee_sim_exe_main` go: the bins' `main` calls the Rust entry directly
     (`ee_gamecpp_entry_run` and `ee_game_main` become one `game::run(args)` with Rust types).
   - The `EETest*` exports serve the harness's `TestPresentation.dll` (`tools/harness/presentation_bridge.py`,
     `play.py`): they go with that bridge when the owner retires it, until then behind `test_profile`.
3. **Dissolve the seams, directory by directory.**
   - **(b) functions:** drop `extern "C"` and the `ee_<crate>_` prefix. Raw pointers become references, slices or
     typed ids; C types (`c_int`, `c_void`, `c_char`) become Rust types; out-parameters become return values.
     Callers change in the same commit.
   - **Host ops `h(O::X, …)`** (integer-dispatched calls that replaced C++ virtuals): each op becomes a direct call
     to its implementation. The `O::` variant goes with its last user, and the `O` enum shrinks every merge.
     Work through `gamecpp` file by file.
   - **`cpp_shims!` traits** (e.g. `GraphicsCpp`) existed so C++ golden drivers could fake the host. Where a Rust
     test still fakes one, keep a small trait with idiomatic methods; otherwise call directly and delete it. Test
     drivers go with their class (owner rule): move the golden's assertions into Rust tests first.
4. **Then, mechanically:**
   - drop the C-style names (`ee_units_*` → module paths);
   - regroup the crates by domain instead of the old FFI boundaries. Propose the regrouping to the owner first: it
     is a crate-layout decision.

## Checks per merge

- Both builds: in H1a the cargo exes, and until step 7 `build.py`'s, which must still link 0/0.
- `tools/rust_build.py gate`, with Windows clippy.
- The census ratchet. In H1b these must fall every merge, never rise: `extern_c_fn`, `no_mangle`, `raw_ptr_fns`,
  `c_named_fns`, `c_types`, `int_dispatch`, `unsafe_total`.
- `gates.sh`.
- The oracle, seed 2 at least: nothing in H1 may change sim results.
- The full check only at main merges, plus once at H1a step 7.

## Don't

- Don't burn down unsafe inside seams that H1b deletes: no safe wrappers around `h(O::…)` ops, `ee_*` C-named
  functions or `extern "C"` seam functions.
- Don't turn addresses into handles or handles into addresses (standing owner rule).
- Don't delete the legacy debugger harness (`game_session.py`, `exe_boot`, `timeshim`, `gates.sh --legacy`) as part
  of H1. The owner retired it from the gates, but its guards are still to move into the fixture driver: leave it
  unused and ask.
- Don't edit CLAUDE.md: propose the text.
- Don't change sim behaviour: an oracle difference is a bug in the H1 change.
- Don't touch `ee_game/src/screens`, `ee_ui`, `ee_won_gui` or the GUI half of `ee_won_lobby` beyond what a signature
  change forces: the iced migration replaces them (docs/progress/iced-migration-plan.md).

## Done when

- `cargo build --release` (and `--features ee_game/test_profile`) is the only build on Windows, macOS and Linux, and
  CI and releases use it.
- `build.py`, `clang_build.py`, `units.py`, `verify.py`, `objcache.py`, the staging and the `staticlib` are gone.
- `#[no_mangle]` is zero, except what the owner keeps for the presentation bridge.
- Every remaining `extern "C" fn` is a real foreign callback on the classification list.
- No `h(O::…)` host op is left.
- Crash output is readable without a `.map`.

## Status

- 2026-12-07: written.
- 2026-12-07: **Phase H1a complete (Steps 1–7).** Cargo is the only build across Windows, macOS, and Linux (CI `windows-exe.yml`, `posix.yml`, `release.yml`, `sim-linux.yml` green). `build.py`, `tools/build.py`, `clang_build.py`, `units.py`, `verify.py`, `objcache.py`, `rsrc_rebuild.py`, the C++-reading tools, `EE_ORIG_SRC_ROOT` / `build/eex` staging, and `staticlib` crate-types are removed. Phase H1b (removing the C ABI seams) is next.
- 2026-12-07: **Phase H1b Steps 1–2 complete.** Added `tools/port/extern_c_classify.py` and committed burn-down list `docs/progress/h1b-extern-c-list.md` classifying all 260 non-test `extern "C" fn` definitions (13 real foreign callbacks, 247 Rust-only seams: 116 active-core, 131 legacy-ui/won/render). Removed `WinMain`, `ee_sim_exe_main`, `ee_game_main`, and `ee_gamecpp_entry_run` entry seams (`ee_aoc` and `ee_sim` now call plain Rust `ee_game::run_aoc` / `ee_game::run_sim`); gated `gEETestComms` / `EETestCommsRefresh` and `/INCLUDE:EETest*` behind `test_profile`. `#[no_mangle]` dropped from 14 → 7 (0 in `ee_game`, 7 `EETestUI*` in `ee_ui`). Phase H1b Step 3 (dissolving seams directory by directory) is next.
