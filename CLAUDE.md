# empire_earth_next

*Empire Earth: The Art of Conquest* built from source with clang-cl and lld-link: one statically linked x86_64
`EE-AOC.exe` (Windows), plus Linux and macOS builds. The game may diverge from the original. Long-term goals: Rust and
deep, data-driven modding. There are no compatibility goals with the retail data, saves or multiplayer.

Read first: `README.md` (what builds and how), `docs/PORTING.md` (porting C++ to Rust: the flow, the patterns, the
checks, the lessons; start there for any port work), `PORT.md` (the port), `PORT_LEARNINGS.md` (every problem met and its
fix; keep it current), `docs/MODDING_PLAN.md` (rules as data, lifted caps, status), `docs/DATA_FORMATS.md`,
`docs/MODEL_FORMATS.md`, `docs/AI_RESEARCH.md`, `tools/harness/README.md`.

## Building the game

```
python -I build.py -j 10                                           # -> build/clang/exe/EE-AOC.exe (+ .map, .pdb)
python -I build.py -j 10 --test-profile windowed-software          # -> build/clang-test/exe/EE-AOC.exe (harness image)
python -I build.py --compile-only                                  # compile every unit, link nothing
python -I build.py -j 10 --sim                                     # + build/clang/exe/EE-SIM.exe (headless simulation)
python -I tools/sim_bench.py --name X --seeds 2-7 --jobs 2         # EE-SIM games: seeds x settings (README "Testing")
python -I tools/clang_build.py [-j N] [module ...]                 # compile census, ranked error summary
python -I tools/rust_build.py gate                                 # the Rust library: tests, clippy, rustfmt, header check
python -I setup.py                                                 # first-time setup: tools, pinned sources, media, build
python -I update.py                                                # pull, refresh the pins, rebuild, fetch changed media
```

- The Rust crates (rust/crates, docs/progress/crate-restructure.md): `ee_base` (platform, leaves, files, input, the GE
  math, the PNG reader), `ee_data`, `ee_sim` (never render, audio or ui), `ee_render`, `ee_audio`, `ee_net`, `ee_ui`,
  `ee_won_net` <- `ee_won_core` (the lobby's primitives below its GUI) <- `ee_won_gui` <- `ee_won_lobby`, and `ee_game`, the one static library (`ee_game.lib`). An old crate
  is a module named after it (`ee_units` is `ee_sim::units`; its C names, `ee_units_*`, are unchanged).
- The Rust library's C interface is one generated header per module: include `rust/<crate>/<module>.h` (e.g.
  `rust/sim/units.h`, `rust/won_net/ffi.h`) for the modules a file calls, not the umbrella `rust/all.h` (it
  rebuilds every unit on any FFI change). `tools/rust_includes.py` narrows umbrella includes by the names a file uses.
- Requirements: LLVM, the VS 2022 Build Tools C++ workload (MSVC STL, UCRT, Windows SDK), Rust through rustup, Python 3.12 and 7-Zip.
  The harness also needs MSYS2 `mingw-w64-x86_64-gcc` and pip `pefile capstone`. See README.md.
- A full build takes about 2 minutes. A link must report `0 unresolved, 0 duplicates`.
- Sources are staged under the checkout's `build/eex` before compiling, so every worktree has its own; `__FILE__`
  still reads `C:\EEX\...`. Don't set `EE_ORIG_SRC_ROOT` (it moves the staging root), and never stage into `C:\`.
- Builds reuse objects from a content-addressed cache shared by all worktrees (`tools/objcache.py`, `C:\EEX-objcache-store`; `EE_OBJ_CACHE=off` disables it).
- New units without an original address go into `units.EXTRA_UNITS` (`tools/units.py`, per module).
- Linux/macOS: `python -I tools/fetch_posix.py sdl3 fonts`, then `python -I tools/xbuild.py game -j 8`.
  - `xbuild.py test` runs the platform tests (`tests/platform`).
  - `xbuild.py targets` lists what this machine can build.
  - `posix_game.py` drives the game (see README.md).

## macOS (and Linux)

The owner also develops on an Apple Silicon Mac. There the Windows build, its harness (`tools/harness/game_session.py`,
a Win32 debugger) and `tools/gates.sh` cannot run; the POSIX tooling below stands in for them.

- Setup: `brew install cmake ninja python@3.12 rustup`, then `rustup-init -y`. The system `python3` is 3.9: run every tool with
  `/opt/homebrew/bin/python3.12 -I ...`. Then `fetch_posix.py sdl3 fonts` (above).
- Build: `python3.12 -I tools/xbuild.py game -j 12` -> `build/xbuild/macos-arm64/game/ee-aoc` and `Empire Earth AoC.app`
  (about 40 s).
  - `--sanitize address` (or `undefined`) builds into `game-address/`. Run it first for any crash: ASan stops at the
    first bad access, which found most of the macOS bugs.
  - `--incremental` keeps objects newer than their `.cpp`; it does not track headers, so after a header change do a full build.
  - Don't relink the exe while a game runs from it. For a compile check meanwhile, set
    `EE_XBUILD_OUT=$PWD/build/xbuild-check`.
- Data: `python3 -I tools/fetch_data.py` unpacks the latest media releases straight into the repository's `data/`
  (the game's `Data` folder, beside the committed `data/db` and `data/ai`, which it never touches; it skips the
  parts already current; `--without textures-4x` leaves the 1.3 GB part out or removes it). Rerun it when a media
  release changes. It also makes `build/data-root`, the data root: `Data` there is a symlink to `data/`, beside
  `Users` and the `.cfg` files. Run with `EE_DATA_ROOT=$PWD/build/data-root build/xbuild/macos-arm64/game/ee-aoc`;
  `posix_game.py`, `play_posix.py` and `sim.py --data open` use it by default. (An old download, `data/Data`,
  `data/bundles.json` or `build/data`, is not used any more and can be deleted.)
- Live tests: `tools/harness/posix_game.py --exercise menu|random-game|ai-game`. Evidence goes to `build/posix_game/<time>/`:
  `game.log`, `summary.json`, `samples.json`, window captures. Useful options:
  - `--exe` (e.g. the ASan build), `--play-seconds`, `--max-game-seconds`;
  - `--capture-every`, `--zoom-captures 100 200`, `--lobby-check 215=1` (Reveal Map), `--ai-players`.
  - It drives the game's own UI fixture (`src/Empire Earth/Empire Earth/EETestFixture.cpp`, on only with `EE_TEST_UI`):
    the presentation bridge's `ui-state.txt` / `test.command` formats plus telemetry and a `zoom` command. The
    fixture directory must be absolute (the game changes into its data root).
  - Captures: `macos_window.swift` + `screencapture -l` (the terminal needs Screen Recording permission). One
    game at a time: captures find the window by process name.
  - A game started from a background shell is never made the active application, so macOS keeps it out of full
    screen: harness runs are windowed. Full screen can only be checked by a manual launch.
  - Before pushing from the Mac: a full build, `--sanitize address`, and an ASan `ai-game` run with no
    `ERROR: AddressSanitizer` in `game.log`. Say that the Windows gates did not run.
- Playtesting: `python3.12 -I tools/play_posix.py [--fast] [--build]` plays under lldb (default: the ASan build).
  Each session goes to `build/playtest/<time>/`: `game.log`, and after a crash `crash.txt` (every thread's
  backtrace, the registers), a stack-only `core` and any `asan.*` report.
- Diagnostics:
  - `EE_GX_STATS=<n>`: draw summaries; it found the vertex-stride bug from "clip x 3e20".
  - `EE_GX_RENDER_SCALE=1`: no render scale. `EE_WINDOW_EVENT_LOG=1`: window events.
  - `EE_CONFIG=<file>`: a scratch `config.yaml`. `lldb --batch -o run -k "bt"` for crashes.
  - lldb regex breakpoints are too slow on this binary; a temporary `fprintf` is faster (remove it before
    committing).
- Bug patterns found here (PORT_LEARNINGS.md "The POSIX game with real data", "macOS: sound, full screen..."):
  - LP64 leftovers: `long` in GPU structs, pixel pointers, float bits, 0x80000000 sentinels, 32-bit sums;
  - Windows CRT behaviour: CR LF text mode and `C:\` paths, now both in `PlatFOpen`;
  - arm64 float->int saturation;
  - UB that the 32-bit original survived.

## Building the data

The game reads one loose `Data` folder next to the exe:
- db tables as text (CSV/YAML, with an `id` on every row; the game never reads a `.dat` table);
- the rules documents in `Data/db`: `combat.yaml`, `gameoptions.yaml`, `civbuilder.yaml`, `civpowers.yaml`,
  `aipersonalities.yaml`, `epochs.yaml`;
- the computer players' Lua scripts and their manifest `ais.json` in `Data/ai`;
- models as glTF, textures and the other pictures (pointers, palettes, volcano) as PNG.

These open forms are all the game reads (docs/RUST_PLAN.md D9): no `.dat` db file, `.cem` model or `.sst`/`.tga`
texture, and no fallback to one; a missing text table stops the game with its name. The converters below still read
the binary forms of the two retail installs: that is where the open tree comes from.

`Data/db` and `Data/ai` are in git: the repository's `data/db` is the game's `Data/db` (text only) and `data/ai` is
`Data/ai`. Edit them there. The rest of `Data` (the media) is built from the retail installs or fetched from the
releases.

There is no `data.ssa` and no registry. Settings live in `config.yaml` next to the exe (`EE_CONFIG` overrides it).

```
python -I tools/open_data.py build build/open_data/tree [--force]  # from the two installs (read only), ~4 min
python -I tools/open_data.py sync build/open_data/tree             # Data/db, Data/ai from data/db, data/ai (seconds)
python -I tools/open_data.py db-regen                              # data/db converted again from retail
python -I tools/open_data.py pack build/ee_open_media-<sha>.zip --part media   # release part: all but db, ai
python -I tools/fetch_data.py [--without textures-4x]            # the media releases into data/ (+ build/data-root)
python -I tools/open_data.py check build/open_data/tree        # also: no binary form in the tree
python -I tools/make_play_dir.py C:\EE-play [--data TREE|ZIP|DIR ...]   # exe + data
```

The db converter is `tools/eedata/eedata.py`. Run `-h` for the full list.
- `check`: **the data gate**:
  - a text -> db -> text round trip of every table;
  - every value the game reads equals retail;
  - record sizes;
  - generated specs and headers current;
  - the committed `data/db` equals a fresh conversion of retail, file for file (every difference is listed).
- `cppgate`: the game's text compiler (Rust, `rust/crates/ee_data`) through its C++ seam over every table, plus content-dump parity.
- `specs` / `cppgen`: regenerate `specs.json` and the generated C++ headers (e.g. `include/ee/EEWorldConstants.h`).
- `extra TEXTDIR OUT [--units N --effects --epoch --options --civ --rules-demo]`: test content past the old caps.
- `export` / `import` / `install`: binary <-> text conversion (`open_data.py db-regen` writes `data/db`).
- `doc epochs TEXTDIR`: a readable epochs table.

The rules documents are written by `tools/eedata/rules.py` from the same constants as the C++ defaults
(`src/Empire Earth/Database/EERules.cpp`). After changing a rule default on either side, rerun `check` and `cppgate`.

After a converter or format change: `open_data.py db-regen`, then commit `data/db` with the change (`check` fails
until they agree).

`open_data.json` in a tree records a hash of the converter code and of `data/db` and `data/ai`. The harness rebuilds
a tree whose converter code changed, and refreshes `Data/db` and `Data/ai` in place when `data/db` or `data/ai`
changed (`open_data.py sync`); `tools/sim.py` copies the checkout's `data/db` and `data/ai` into every stage. No run
plays a stale tree.

## Gates

Before merging or pushing any code change, all of these are required:

1. `python -I build.py -j 10` and `python -I build.py -j 10 --test-profile windowed-software` both link (0/0).
2. `python -I tools/eedata/eedata.py check` prints PASS. If tables, rules or the text compiler changed, `cppgate`
   must pass as well.
3. `bash tools/gates.sh` (test profile; logs in `build/gates/`). It runs the fixture driver
   (`tools/harness/fixture_game.py`: the game's own UI fixture, telemetry and game log, the harness clock through
   PlatSim; no record layout, mangled name or import hook) on the open tree (`EE_GATES_TREE` names it, default
   `build/open_data/tree`; there is no binary tree any more). The script ends `GATES PASS` when all of these pass:
   - a tour: main menu, settings tabs, a random map, 120 s of play, the rendering checks and the F3 input check.
     Pass: `RESULT PASS tour`;
   - a seeded 2-AI Hard Small game to the time cap (`--time-factor 32 --pt-rate 40`). Pass:
     `RESULT PASS ai-game outcome time-cap` with both AI players alive (`alive_computers [2, 3]`; units
     e.g. `[4, 43, 43]`, player 1 being the idle human) and both running the lobby's Classic, classic_lua
     (`engines ['classic_lua', 'classic_lua']`, `--engine-check`). Unit counts vary a little between runs.
   - a LAN game between two instances through the WON lobby (`tools/harness/lan_game.py`: host creates, the joiner
     finds and joins it, both play 60 s). Pass: `RESULT PASS lan-game`.
   - The PT at the cap is the driver's poll (once a real second, about 1,300 PTs at 32 x), not the game: compare it
     only against the same build's spread. GX errors are in `summary.json` (`gx_errors`).
   - `bash tools/gates.sh --legacy` (the debugger harness, `game_session.py`) is retired from the gates (2026-12-03):
     it is not required for a push or a `main` merge. Its guards (registry writes, files outside the stage,
     non-loopback sockets) are still to move into the fixture driver; until then the code stays, unused.

- Harness self test, no game, about 1 minute: `python -I tools/harness/selftest/selftest.py`. Run it after any
  change under `tools/harness/`.
- Harness slots: up to 3 live sessions run at once (`EE_HARNESS_SLOTS`), each in its own slot (its own mutex name,
  TCP and WON lobby ports, stage and evidence: tools/harness/README.md "Harness slots"). Run every harness session
  through `python -I tools/harness/slot.py run --owner <branch> -- <the session's command>`: it waits for a free slot
  (`<main checkout>/build/harness.slot.K`, shared by all worktrees), runs the command with `EE_HARNESS_SLOT=K` and
  releases the slot. `gates.sh` takes one itself; `slot.py status` lists the holders.
- `--no-render` AI games skip most 3D draws, so their windows look garbled by design. Judge display only from the
  tours.

## Data and release rules

- Never commit retail game data or bulk derivatives of it, with one exception: `data/db`, the db tables converted
  to text and the rules documents (the owner's decision, 2026-11-15), and `data/ai` (our scripts). Never media
  (models, textures, sounds, music, fonts, the 4x textures), retail binaries (`.dat`, `.ssa`, `.cem`, ...), logs or
  campaigns, in `data/` or anywhere else. `data/db` holds only `.csv` and `.yaml` (`check` fails otherwise). The
  `.gitignore` covers `build/`, `toolchain/` and everything under `data/` but `data/db` and `data/ai`.
- Media bundles go only to **GitHub Releases** of this repository (no git, no LFS). Create them with
  `gh release create ... -R Protryon/empire_earth_next --target main` (always `-R`: with the upstream remote present,
  gh may pick the wrong repository).
- The media ship in two releases, a home-made git LFS: `tools/fetch_data.py` unpacks them into `data/` and records
  each part's tag and files in `data/.fetched.json`, so a newer release replaces only its own files:
  - `open-media-<sha>`: `ee_open_media-<sha>.zip` (`pack --part media`: models, original textures, sounds, fonts);
  - `open-textures-4x-<sha>`: `ee_textures_4x-<sha>.zip` (`Data/Textures-4x`, tools/upscale).
- There is no db release: the tables, rules documents and scripts are commits to `data/db` and `data/ai`, and the
  `v*` release packages (`.github/workflows/release.yml`) carry them as `Data/db` and `Data/ai`. Republish the media
  part only when the models, textures or other converters change; the 4x part when tools/upscale's output changes.
- The original game's campaigns stay out of the bundle.

## Git

- Port work happens on `rust`, the staging branch; `main` only takes a `rust` tip after the full check (gates
  included) passes on it, and is then merged back into `rust` (docs/PORTING.md, "Branches and the flow of work").
- For parallel agents, create worktrees by hand (`git worktree add -b <name> ../empire_earth_next-<name> origin/rust`;
  `main` for work that targets main directly), merge them back with `--no-ff`, then remove them.
- Merge, never rebase: both for upstream (see PORT.md "Upstream sync") and for `origin/main` when a push is
  rejected. The owner also pushes from other machines (e.g. macOS), so fetch before pushing.
- Never push to the `upstream` remote (its push URL is disabled on purpose). Nothing about this repository goes to
  the upstream project: no branches, releases, README mentions or issues.
- One concern per commit. Commit messages end with the co-author line from the session.
- Secrets (API keys) are never written into the repository.
