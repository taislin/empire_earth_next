# Developing empire_earth_next

The details behind the README: what the build makes, every requirement, the data pipeline, the Linux and macOS
builds, and the tests. The project's rules for contributors (the gates every change passes) are in `CLAUDE.md`;
`PORT.md` describes the port and `PORT_LEARNINGS.md` records every problem met on the way and its fix.

## What it builds

One statically linked x86_64 `EE-AOC.exe` (Windows, with the static C runtime; it imports Windows system DLLs
only), and `ee-aoc` on Linux and macOS. The original game's DLLs (the engine, the renderer, the TCP protocol, the
sound mixer, the random map generators, the language strings and the WON online library) are all built into that
one Rust workspace (`crates/`): the platform layer, the data compiler, the simulation, the renderer (on wgpu: DX12 or
Vulkan, Metal on macOS, WARP on Windows machines without a GPU), sound (cpal, symphonia, rustysynth), the network,
the UI toolkit and the WON lobby. There is no C/C++ game source left (`src/` holds only `.rc` resources and icons).
There is no movie player: the game skips the movies, as the original did when a movie file was missing.

## Building

Requirements (Windows 10/11):

- LLVM (clang-cl, lld-link, llvm-lib, llvm-nm): `winget install LLVM.LLVM`
- Visual Studio 2022 Build Tools with the C++ workload, for the MSVC standard library, the UCRT and the Windows
  SDK: `winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add
  Microsoft.VisualStudio.Workload.VCTools --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add
  Microsoft.VisualStudio.Component.Windows11SDK.22621"`
- Python 3.12 (standard library only) and 7-Zip (`winget install 7zip.7zip`)
- Built-in fonts (Liberation Sans/Serif/Mono 2.1.5, SIL OFL; sha256-pinned downloads into `toolchain/`, embedded by
  `ee_base/build.rs`): `python -I tools/fetch_posix.py fonts`
- Rust, through rustup (`winget install Rustlang.Rustup`): `rust-toolchain.toml` pins the version and rustup
  installs it on the first build. `cargo build --release --bin ee-aoc --bin ee-sim` (or `tools/build_game.py`) builds
  the game and headless simulator; `python -I tools/rust_build.py gate` runs the workspace tests, clippy, and rustfmt.

Then:

```
python -I tools/build_game.py                  # -> build/game/EE-AOC.exe, EE-SIM.exe
python -I tools/build_game.py --test-profile   # -> build/game-test/EE-AOC.exe (harness image)
```

The game reads its data as one loose `Data` folder in its own directory: the contents of both retail `data.ssa`
archives (*Art of Conquest* and the original *Empire Earth*) and the original game's loose data, merged in the game's
search order, with the db tables as text (CSV/YAML), the models as glTF and the textures and other pictures as PNG.
These open forms are the only ones the game reads (docs/RUST_PLAN.md D9: no `.dat`, `.cem`, `.sst` or `.tga`). Neither
a `data.ssa` nor an installation of the original game is needed.

Two folders of that `Data` are in git: `data/db` is the game's `Data/db` (the db tables as text and the rules
documents, what a mod tweaks) and `data/ai` is `Data/ai` (the computer players' Lua scripts and their manifest).
`tools/open_data.py` makes the rest of the tree (the media) from the two installs (only read; its converters read the
retail binary forms), copies `data/db` and `data/ai` into it, and packs it as a bundle (it is derived from the retail
game):

```
python -I tools/open_data.py build build/open_data/tree       # the tree (about 4 minutes)
python -I tools/open_data.py sync build/open_data/tree        # Data/db and Data/ai from data/db and data/ai (seconds)
python -I tools/open_data.py db-regen                         # data/db converted again from retail (tools/eedata)
python -I tools/open_data.py pack build/ee-aoc-data.zip       # the bundle: the tree, fonts/, README.txt
```

`python -I tools/eedata/eedata.py check` compares `data/db` with a fresh conversion of retail and lists every
difference. The media are too large for git: GitHub Releases hold them, in two parts, the media (`pack --part
media`: models, the original textures, sounds, music, fonts) and the 4x textures (`Data/Textures-4x`,
tools/upscale). `python -I tools/fetch_data.py` (a home-made git LFS) unpacks the newest of each straight into
`data/`, beside `data/db` and `data/ai`, which it never touches; `data/.fetched.json` records each part's release
and files, so a part already current is skipped and a newer one replaces only its own files. It also makes
`build/data-root`, a data root whose `Data` is a link to `data/` (a junction on Windows), with the bundle's `Users`
and `.cfg` files: run the game with `EE_DATA_ROOT=build/data-root`, and its logs and settings land there, not in
the repository. The `v*` release packages carry `Data/db` and `Data/ai`; there is no db release.

To play, prepare a directory with the exe and that data:

```
python -I tools/make_play_dir.py C:\EE-play [--data TREE|BUNDLE.zip]   # then run C:\EE-play\EE-AOC.exe
```

The game keeps its settings in `config.yaml` in its directory (it creates the file; `EE_CONFIG` names another file).
It uses no registry and no other settings store; when its directory is not writable, the file goes to the user's
configuration directory (`%APPDATA%\Empire Earth AoC`, `~/.config/empire-earth-aoc`, `~/Library/Application
Support/Empire Earth AoC`).

The exe comes with its `.pdb` (in-process backtrace symbolication in `sim_driver/fault.rs` resolves frames without a
`.map`). Cargo outputs stay per-worktree under `build/rust` (configured in `.cargo/config.toml`); set
`RUSTC_WRAPPER=sccache` (optional, if sccache is installed) to share compiles across worktrees.

Linux and macOS: `tools/fetch_posix.py fonts` fetches the pinned Liberation fonts, and `tools/xbuild.py game` runs
`cargo build` and bundles `Empire Earth AoC.app` on macOS (`python -I tools/xbuild.py targets` lists the targets).

## Linux and macOS

The game builds for Linux (x86_64; natively, or cross-compiled from Windows against the pinned Debian sysroot) and
macOS (arm64; on a Mac only: the Xcode SDK may not leave Apple hardware).
Use Python 3.12 or later. On Debian or Ubuntu, install the compiler, ALSA development files for cpal,
and the display libraries that winit loads at runtime. The X11 backend needs `libxkbcommon-x11-0`
even under Xvfb. Wayland uses `libwayland-client0` and `libxkbcommon0`.

```sh
sudo apt install clang lld pkg-config libasound2-dev libvulkan1 mesa-vulkan-drivers \
  libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0 libwayland-client0 libxkbcommon0
```

Run `python3 -I setup.py --check` to check the tools and libraries for the current display.
The Linux window and input tests also use `xvfb`, `xauth` and `libxtst6`.

```
python -I tools/fetch_posix.py fonts fonts-cjk      # pinned Liberation and Noto CJK fonts
python -I tools/xbuild.py game -j 8                # -> build/xbuild/<target>/game/ee-aoc (macOS: also the .app)
build/xbuild/<target>/game/ee-aoc --smoke-test     # window + wgpu device + 30 frames; needs no game data
```

The game needs the game data (the bundle above; never committed here). It reads it from the data root: `EE_DATA_ROOT`
if set, else the program's directory (a macOS app bundle: its `Contents/Resources`). Without it the game stops with
"game data not found". Its settings go to `config.yaml` in the data root (a read-only app bundle: the user's
configuration directory, see above). `tools/make_play_dir.py` prepares a complete directory (anywhere: it needs only
the data tree or bundle):

```
python -I tools/make_play_dir.py OUT --posix-exe build/xbuild/linux-x86_64/game/ee-aoc [--data BUNDLE.zip]
OUT/run.sh                                         # sets EE_DATA_ROOT=OUT
```

Status: the Linux and macOS builds are checked by CI (`.github/workflows/posix.yml`, branch `posix-ci`: the game is
built and run with `--smoke-test` under Xvfb + lavapipe and on Metal, and without data it must exit with the "game
data not found" message). On macOS (arm64, Metal) the game runs with the data bundle: menus, the lobby and AI games
(PORT_LEARNINGS.md "The POSIX game with real data"). Linux with real data is not tried yet.

`tools/harness/posix_game.py` drives the POSIX game the way the Windows harness does (the menus, the lobby, an AI
game, telemetry and, on macOS, window captures), through a UI fixture the game carries (on only with `EE_TEST_UI`):

```
python -I tools/harness/posix_game.py --exercise random-game --play-seconds 60     # evidence: build/posix_game/<time>/
python -I tools/harness/posix_game.py --exercise ai-game --ai-players 2 --max-game-seconds 1800 --capture-every 120
python -I tools/xbuild.py game --sanitize address                                  # -> build/xbuild/<target>/game-address/
python -I tools/harness/posix_game.py --exe build/xbuild/macos-arm64/game-address/ee-aoc --exercise ai-game --play-seconds 120
```

## Testing

**Game logs.** Every game writes `Logs/game-<date>-<time>.log` in the data root (config.yaml `debug: game_log: false`
turns it off). It holds every player's state every 30 game seconds, human and computer alike: epoch, citizens and
what they do, army, buildings, towers, stock, income and losses, with who caused them. Epoch times and the computer
players' decision trace are in the same file, and every chat line with its game time: type notes
in the chat while playing. `python -I tools/game_log.py [LOG]` summarises the newest one (under
`build/data-root` by default; `--data ROOT` for another data root, `--every MIN` for the timeline step). The log only reads the
game: a game plays the same with it on or off.

`tools/harness/` is a headless live-game harness (ported from the reconstruction project): it stages a test build
(`python -I tools/build_game.py --test-profile`), drives the menus, plays AI games with a time shim and
records telemetry, all on a GPU-less VM. See `tools/harness/README.md`.

**Headless simulation** (TEST ONLY; AI benchmarks and parameter sweeps): `python -I tools/build_game.py` also builds
`build/game/EE-SIM.exe` (`ee-sim` on POSIX), the game's own code with the front end stubbed: a hidden
window, no rendering, no sound, the menus and lobby driven in-process the way the harness drives them, and the
physics thread sending its own communications ticks back to back instead of waiting for the clock. A seeded 2-AI
Hard Small game of 45 game minutes takes 13-17 s (4-7 s of it the game itself) instead of the harness's ~170 s,
and prints the harness's `EE-AI` trace for the same seed (`platform/PlatSim.h`, `rust/crates/ee_game/src/sim_driver`):

```
python -I tools/sim.py -- --seed 3 --difficulty Hard --game-seconds 2700 --cheats none --report r.json --ai-trace --trace t.txt
python -I tools/sim.py -- --seed 3 --set aipersonalities.balanced.military.army_floor=0.2 --report r.json
python -I tools/sim_bench.py --name base --seeds 2-7 --repeat 2 --jobs 2      # build/sim/bench/base/results.csv
python -I tools/sim_bench.py --name floor --seeds 2-7 --vary aipersonalities.balanced.military.army_floor=0.1,0.2,0.3
python -I tools/sim.py -- --seed 3 --engine boom,classic --report r.json     # p2 boom, p3 classic (classic_lua)
python -I tools/sim_bench.py --name eng --seeds 2-7 --engine "classic;classic,boom"   # ';' between variants
python -I tools/sim_bench.py --name base --seeds 2-33 --engine boom,classic --cache    # a rerun reuses the games
python -I tools/sim_bench.py --name v1 --seeds 2-33 --engine boom,classic --ai-scripts X --screen 2-17 --screen-baseline build/sim/bench/base
```

`--cache` keeps every finished game (report, gzipped trace, progress) in the main checkout's `build/sim/cache`, keyed
by everything the game depends on: the EE-SIM exe's bytes, the data tree, the rules documents, the AI scripts'
contents (`--ai-scripts` by content, not by path), every option and `EE_*` variable, the seed. A commit builds
the same exe bytes in every checkout (PORT_LEARNINGS.md "Checkout-independent builds"), so the worktrees share
the games. A bench whose runs have all been played before (e.g. the baseline of each round) takes seconds; any
change to the exe or the scripts misses. `--screen SEEDS` plays those seeds first and drops every variant whose first computer is defeated at least
twice as often as the baseline's, and 3 games more (`--screen-factor`, `--screen-margin`); the rest go on to
`--seeds`. With 16 first-stage seeds it only catches gross regressions (32-seed defeat counts move by several games
from chance alone). The games run below normal priority (`--normal-priority` turns that off), so the windowed
gates can run beside a bench.

**Sequential tests** (`--sprt`; the statistics in `tools/sim_sprt.py`). A variant is played against a baseline on
paired seeds (the same seed and matchup with both builds), seed by seed, and the bench stops as soon as the test
decides, at most `--sprt-max` seeds (64):

```
python -I tools/sim_bench.py --name v1 --sprt --engine classic,ageofai --ai-scripts X --base-ai-scripts Y --cache
python -I tools/sim_bench.py --name v1 --sprt --engine classic,ageofai --ai-scripts X --sprt-baseline build/sim/bench/base
python -I tools/sim_sprt.py replay build/sim/bench/base build/sim/bench/v1      # the test over finished benches
```

The baseline is `--base-exe`/`--base-ai-scripts`/`--base-set`/`--base-env` (this bench with those changed), the first
of a two-value `--vary`/`--env-vary`, or `--sprt-baseline DIR`. A pair scores the first computer (`--sprt-player`) W
1, close 0.5, L 0 by the scorecard's rule; the test is a GSPRT of the mean gain d = variant - baseline, H0 0 against
H1 0.1 a game (`--sprt-gains`; about +6 points in 64 games), alpha = beta = 0.05, on a normal model of d whose
variance carries 4 pseudo-pairs of 0.2 (a run of identical games is not a variance of 0). It answers H1 (better), H0
(not better: equal or worse) or, at 64 seeds, inconclusive (the W-L-C stands as before). `--sprt-stat ahead` scores
which build was further ahead at the cap (the scorecard's mixed share) instead. Measured on the recorded benches' own
outcomes (`sim_sprt.py oc`): with W-L-C, a true gain of 0 is called better in 0.3% of runs and not better in 94%,
after 31 seeds on average; -0.1 is rejected after 22 seeds; +0.2 is accepted in 97% after 35; +0.1 in only 58% (33%
inconclusive: 64 seeds cannot resolve +0.1 reliably, nor +0.05, which needs about 170). Replayed over the 26 recorded
A/B benches of docs/AI_RESEARCH.md 8.86-8.94 (`sim_sprt.py replay`; those of 8.86 and 8.93 rebuilt from
build/sim/cache), it uses 74% of the pairs and contradicts no recorded conclusion: none is called better; the 8.86
options and the rejected 8.94 variants stop at H0 after 17-26 of 32 pairs (8.86's hurt after 59 of 63); the 8.93 raid
variants are undecided at 32 and the kept raids inconclusive at 64 (+0.047 a game); the kept 8.94 push is H0 in W-L-C
(53-2-9 -> 54-2-8: kept for the defeats it caused). `--sprt-stat ahead` calls the raids better after 12 pairs (and the
pre-merge raids after 19). For what the test leaves inconclusive the old rule stands: decide on 32 seeds, confirm on
64.

**The shared bench queue** (`--queue`; `tools/bench.py`). One daemon per machine plays every checkout's games on all
cores (`--jobs`, default the cores less 2; `bench.py jobs N` changes it live). A bench with `--queue` starts it when
none runs and submits its games; the daemon gives each slot its stage and ports (no `--port-base` to pick), plays a
game whose cache key a queued or running game already has once for every bench that asks (and serves a finished one
again for 6 hours), and starts games by `--priority` (`confirm` before `explore`), then first come. Each game is
played by the requesting checkout's own tools and inputs, its key checked again when it starts. Killing a bench drops
its queued games (its running ones finish, into the cache). Logs: the main checkout's `build/sim/queue/queue.log`,
each game's files in `build/sim/queue/jobs/`.
Each slot keeps one EE-SIM process that plays its games one after the other (`EE-SIM --games`, below; `bench.py serve
--single`: one process per game): a slot worker (`bench.py slotwork`, log `build/sim/queue/slot-<k>.log`) per
slot and checkout, ended after 60 s idle and on pause or stop. A direct bench does the same with `--batch`. A game
that fails before its game ran is retried in a process of its own.

```
python -I tools/sim_bench.py --name v1 --queue --priority confirm --seeds 2-65 --engine classic,ageofai --cache
python -I tools/bench.py status          # running and queued games by requester
python -I tools/bench.py pause           # before tools/gates.sh: the running games finish, none starts
python -I tools/bench.py resume
```

`tools/sim.py` stages the data tree per slot (`build/sim/stage/<slot>`: hard links, the tree is only read) and passes
EE-SIM.exe its options (`EE-SIM.exe --help`). `--engine` picks each computer seat's engine (classic,
random, an AI's id such as boom, or next for the manifest's first AI; docs/AI_LUA_PLAN.md) through the lobby's engine
boxes, as the lobby's host does: one value for every seat, or a comma list by seat. `classic` is the lobby's Classic:
the AI the manifest marks `"classic": true` (classic_lua, the classic computer player's port to Lua). Every computer
player runs a Lua AI: the C++ classic's decision code was deleted in stage 5 (docs/AI_RESEARCH.md §8.90). The report (JSON) holds the outcome, the game time and per player the
epoch, citizens, army, buildings, population and resources every `--sample-seconds`, and `wall_phases` (the wall
seconds of start-up, menus, lobby, loading and game). See PORT_LEARNINGS.md "The
headless simulation" for what it shares with the game and where it differs.

**The scripted scenario editor gate**: `python -I tools/sim_editor.py` opens the scenario editor in EE-SIM, runs
`tools/sim_editor/script.txt` (the editor's actions: maps, terrain, elevation, units, walls, gates, a quick save) and
compares the world's digests with `tools/sim_editor/expected.txt` (`--update` rewrites it; the commands:
`rust/crates/ee_game/src/sim_driver/sed_steps.rs`). The harness's editor tour (`tools/harness/fixture_game.py --exercise editor`) opens it in the real game too.

**Several games a process.** `EE-SIM.exe --games FILE` (or `-`: stdin) plays one game a line, one after the other, in
one process: the start-up is paid once, each game is left as a player leaves it (CancelGame, the post-game summary)
and the next starts from the single player menu. A line holds the game's options (`--seed --ai --map-size --map-type
--difficulty --lobby --engine --game-seconds ...`, `--out DIR` for DIR/report.json, trace.txt and err.txt, or
`--report`, `--trace`, `--err` FILE); the command line's other options (`--set`, `--cheats`, `--personality`,
`--ai-trace`, `--port-offset`, ...) hold for every game. A line is read when the last game has ended, so a bench
can feed games from a queue. stderr carries `EE-SIM GAME k BEGIN id`, `EE-SIM GAME k END code outcome` and `EE-SIM
BATCH END n`. Each game's report (its wall times aside) and trace equal the game's run alone, in any order
(PORT_LEARNINGS.md "Several games a process"). A failed game (an error, the wall timeout) ends its process. From
Python, `tools/sim.py`'s `Batch` keeps one process per slot and starts a new one after a failure or when the process
options or the environment change:

```
import sim
stage = sim.prepare("open", "slot0")
with sim.Batch(stage) as b:     # popen=dict(creationflags=...), wrap=nice-wrapper, log=FILE: optional
    r = b.play(["--seed", "3", "--engine", "classic,boom", "--ai-trace", "--port-offset", "2000",
                "--report", "r.json", "--trace", "t.txt"], err="e.txt")   # -> rc, outcome, wall, report, restarted
results = sim.play_games([dict(args=[...], err=...), ...], stage)          # a list, a failed start retried once
```

**Benches on a Linux machine** (headless, many cores; Ubuntu 24.04 x86_64). `python3 -I tools/xbuild.py sim` builds
the game and links `ee-sim` beside it (`build/xbuild/linux-x86_64/game/`): the same exe, started as the simulation by
its name (`ee-aoc --sim` is the same). It needs no display or GPU, but a Vulkan
adapter: Mesa's lavapipe (`mesa-vulkan-drivers`). The sim tools find it by default. On a fresh machine:

```
sudo apt-get install -y git gh && gh auth login            # access to the private repository and its releases
gh repo clone Protryon/empire_earth_next && cd empire_earth_next
bash tools/setup_linux_bench.sh                            # packages, ports, build, media into data/, smoke game
python3 -I tools/sim_bench.py --name base --data open --ai-scripts data/ai --seeds 2-65 --jobs $(nproc)
python3 -I tools/ai_scorecard.py build/sim/bench/base
```

`--data open` takes `build/open_data/tree` when there is one, else `build/data-root` (tools/fetch_data.py, without
the 4x textures: `data/` with the media). Every run's stage gets this checkout's `data/db` and `data/ai`, so a pull needs no new data unless a
media release changed (then `tools/fetch_data.py --without textures-4x`); after a pull:
`python3 -I tools/xbuild.py sim --incremental` (a header change: a full build). A crash prints `EE-SIM FAULT signal ...`
frames as `ee-sim(+0xOFFSET)` in the run's err.txt: `addr2line -f -C -e build/xbuild/linux-x86_64/game/ee-sim
0xOFFSET`. The cross-platform check (the same seeds on Windows and Linux, the same data release and scripts):

```
python -I tools/sim_bench.py --name xplat --data DATA --ai-scripts data/ai --seeds 2-9 --difficulty Medium   # each machine
python -I tools/sim_compare.py WINDOWS_BENCH LINUX_BENCH     # build/sim/bench/xplat of each; exit 0: identical
```

The cross-platform determinism gate (docs/MODERNIZATION_PLAN.md G10, `tools/sim_xplat.py`) compares tick by tick: the
oracle's game (2 AIs, Hard) per seed with EE-SIM's per-communications-tick checksum lines and the final state dump.
`.github/workflows/sim-xplat.yml` (dispatch it, or push the `sim-xplat` branch) plays seeds 2-3 on Linux x86_64 and
macOS arm64 on the released media, uploads each run (`xplat-<platform>`) and compares the two (`xplat-compare`, the
job summary). Set a Windows run beside them:

```
python -I tools/sim_xplat.py run                          # build/sim_xplat/windows-x86_64 (the released media)
python -I tools/sim_xplat.py fetch [RUN_ID]               # build/sim_xplat/ci-RUN_ID/{linux-x86_64,macos-arm64}
python -I tools/sim_xplat.py compare build/sim_xplat/windows-x86_64 build/sim_xplat/ci-RUN_ID
```

`compare` prints, per pair and seed, the first divergent tick and the fields that differ there (the random seed,
the out-of-synch checksum, the units' sums, the AI's), the first differing AI decision, or the first differing line
of the final state, then one line per pair (`identical` or the first divergence) and `xplat: PASS`/`FAIL`. Compare
only runs of the same commit and data (it warns otherwise).
