# Modernization plan: after the C++

The owner's decisions of 2026-12-01 for the Rust code once the C++ is gone: which hand-written code moves to
established crates, what is deleted, the new save format, networking on tokio, the game loop handed to winit, and
one UI framework (iced). It follows the dependencies lane's round 1 (`docs/progress/deps.md`) and replaces its
"Deferred until the port is done" list.

## The rules that changed

1. **No parity with the C++ any more.** A swap may change goldens, captures, oracles, error texts and pixels.
   Re-baseline once, in the swap's own commit, and say in the commit message which goldens moved and why. Round 1's
   rule ("nothing is re-baselined") no longer applies.
2. **The simulation must stay deterministic**, across machines, platforms (Windows x86_64, macOS arm64, Linux) and
   runs. Lockstep multiplayer, replays and `sim_bench` rely on it. This is the line that replaces C++ parity:
   - sim code keeps its own scalar math (no `glam`/SIMD in `ee_sim`), `URandom`, and orders defined by the program
     (no `HashMap` iteration, no ordering by arrival or by address);
   - outside the sim (render, UI, audio, network, files) anything goes.
3. **Original saves must still load**, converted on load (one way) into the new state. Nothing else is limited by
   the old save format. CLAUDE.md's line "no compatibility goals with the retail data, saves or multiplayer" is
   out of date for saves: update it.
4. **The WON logic stays** (it becomes a modernized protocol later); its plumbing (HTTP, sockets) moves to crates.
5. **Crates:** established, they build for x86_64-pc-windows-msvc, macOS and Linux, and need nothing beyond the
   current toolchain (clang, cargo). Prefer crates already in `rust/Cargo.lock`.

## Status of round 1 (done, kept)

glTF/JSON (`gltf`, `serde_json`), PNG (`png`), TrueType tables (`ttf-parser`), WON crypto (`md-5`, `blowfish`,
`crc`, `num-bigint`), UTF-8 (std). See `docs/progress/deps.md`.

## Work items

Each item: what goes, what replaces it, notes, and what must be checked before starting (**Verify**).

### A. Deletions and format swaps (start now)

**A1. JPEG decoder: delete.** `ee_base/src/jpeg.rs` (1,578 lines) plus its tests.
- The only JPEGs in the data are 7 images in `Data/WONLobby Resources/Images`: convert them to PNG in
  `tools/open_data.py` (new `open-media` release) and change the references.
- `GESurface`'s JPG/JPG2 load and save paths (`ee_render/src/openformats/surface_file.rs`): reading goes;
  screenshots and surface saves write PNG (the `png` crate encodes). Then drop `jpeg-encoder` as well.
- `ee_won_gui/src/imgdec.rs`'s JPGDecoder goes.
- **Verify:** no other `.jpg` path (scenario thumbnails, campaign art, `.cfg` references).

**A2. DCL compression: keep the decoder, drop the encoder.** `ee_base/src/codec/dcl.rs` (577 lines) +
`dcl_tables.rs` + `compression.rs` (the `PK01` header).
- Original saves and campaign archives are DCL: `explode` and the `PK01` reader stay, read-only.
- `implode`, and its golden test that matches the old C encoder byte for byte, go.
- Optional: the `explode` crate (decode only) instead of our decoder. **Verify** its age and maintenance first;
  keeping ours is fine.

**A3. Campaigns: unpacked into gzipped JSON; the `.ssa` reader kept for original campaigns.** Campaigns are
`.ssa` archives today: the campaign editor (`ee_screenscpp_cem_archive_*`, EEScreens.cpp), the data path
(`gDataPath->AddArchive`) and EECampaignProgress.cpp open them, and a campaign's scenarios are files inside
(`Scenarios\<name><gScenarioExtension>`).
- **New format:** one gzipped JSON file per campaign: the campaign's own data, plus its scenarios in the new
  scenario/save form (B1's serde types; a scenario is essentially a save at time zero). No binary blobs inside
  the JSON.
- **Importer:** `ee_base/src/fs/archive.rs` stays, read-only, as the importer for original `.ssa` campaigns,
  converted on load like saves (B1). The campaign editor writes only the new format.
- **Verify:** the archive's other uses (the data path's `AddArchive`, the tag table) and whether anything else
  writes `.ssa`.

**A4. AI manifest JSON → `serde_json`.** `ee_sim/src/ai/json.rs` (348 lines). `serde_json` is already a
dependency. Re-baseline `ai::golden::manifest_and_seats` (round 1's diff:
`build/dp1a/ee_sim_json_deferred.diff` in that fork). Only the manifest is read, so the sim is unaffected.

**A5. One YAML crate for all YAML.** Use it for:
- `config.yaml`: `ee_base/src/plat_core/config.rs` (1,264 lines, a hand-written subset of YAML). It already drops
  comments when it rewrites the file, so nothing is lost.
- The rules documents and the YAML tables in `data/db`: the YAML half of `ee_data/src/text.rs` (1,411 lines).
  - **The three big tables, dbobjects, dbgraphics and dbtechtree, are CSV** (the owner's decision, 2026-12-02),
    like the other 34; YAML stays for the hand-edited documents (the rules, dbevents, dbcivilization,
    `config.yaml`). Nobody edits those three by hand, and serde-saphyr had taken the db's load from about 0.5 s
    to about 2 s. A benchmark (branch `bench-fmt`, `rust/bench/fmtbench`) read them as CSV in about 0.042x
    serde-saphyr's time; `ee_data_startup` now loads the whole db in about 0.3 s.
- `WONLobby.cfg` + `zzWONVersion.cfg`: flat settings, folded into a `lobby:` block of `config.yaml`, or a
  `Data/lobby.yaml`. Drop the dead `*.sierra.com` directory servers. `ee_won_lobby/src/lobbyconf.rs` reads it.
- **Not** the WON GUI resource files (`Data/WONLobby Resources/*.cfg`, 63 files): they die with the UI rewrite (E).
  Do not convert them.
- Crate: **`serde-saphyr`** (chosen 2026-12-01). Pure Rust, `unsafe` denied in the crate itself, MIT/Apache-2.0,
  MSRV 1.89. It has a serializer and a deserializer, errors with line, column and snippet, and serde_json
  `Value` support.
  - Use **3.x** once it is stable (3.0.0-rc.1 came out 2026-11-18; 3.0 changes how scalars are read, e.g. a
    quoted `"16"` no longer fills a `u16`). If A5 starts before then, use 2.2 and plan the bump before much
    data depends on 2.x behaviour.
  - Its options, set once in a single wrapper module (`ee_base::yaml`) that every caller goes through:
    - `strict_booleans` (YAML 1.2: only true/false);
    - duplicate keys → error (the default);
    - merge keys → error;
    - the input budget **on** (mods are untrusted input);
    - the serializer writes YAML 1.2.

    The wrapper also keeps the crate swappable: it has released two major versions in four months.
  - Rejected:
    - `serde_yaml` (archived);
    - `serde_yml`;
    - `serde_yaml_ng` (last release 2024-05, still on the unmaintained `unsafe-libyaml`);
    - `serde_norway` (last release 2024-12, on a fork of the C-translated libyaml);
    - `saphyr` and `yaml-rust2` (active, but no serde support).
  - The Python side (`tools/eedata/textio.py`) has its own strict subset parser, not PyYAML, so there is no
    YAML 1.1 `yes`/`no` mismatch. It stays the stricter gate: a document using anchors or other features the
    subset lacks fails `eedata.py check`.

**A6. CSV → `csv` crate.** The CSV half of `ee_data/src/text.rs`. Drop the error-message parity with
`tools/eedata` (`cppgate`'s message comparison); keep the check that the shipped `data/db` compiles to the same
content (`check` / `cppgate` content dumps). Error messages still point at the file and line.

**A7. C `printf` emulators → `format!`.** At least three: `ee_game/src/screens/panel_groups.rs` (`c_printf`),
`ee_game/src/gamecpp/server_direct.rs` (`sprintf`), `ee_render/src/gx/cformat.rs`. Plus the `sscanf`/`atoi`
copies (e.g. in `ee_won_net/src/http.rs`). **Verify** no remaining C++ caller still needs a C-formatted text;
otherwise do this after the C++ removal.

**A8. Small cleanups (no new crate).**
- FNV-1a: about 40 local copies (`fn fnv`, `fnv64`, ...) → one helper in `ee_base`.
- MSVC `std::sort`: `ee_sim/src/units/msvc_sort.rs` and `ee_audio/src/sound/msvc_sort.rs` → std's
  **stable** `sort_by`, which defines the order of equal elements. This is sim-visible: re-baseline, and check that
  `sim_bench` stays deterministic across platforms.
- `ee_base/src/util/pool.rs` → `Vec`/`slab`, keeping an iteration order the program defines (not by address).
  Sim-visible: same as above.
- `windows-sys` 0.59 (alias `windows-sys-059`) and 0.60 → one version.
- RC4 in `ee_net_tcp/src/cipher.rs` → RustCrypto `rc4` (kept for the protocol until the new one replaces it).

### B. Saves

**B1. A new save format; original saves converted on load.**
- **Importer (read-only, never writes):** detect `PK01` → DCL explode (A2) → the original record layouts →
  the new in-memory state. Keep it in one module.
- **New format:** serde over the Rust state types, JSON, compressed. Gzip (`flate2`, already in the lock) is the
  default; zstd is acceptable if size or speed matters for autosaves. Use a new magic number or file header so
  the loader can tell the two formats apart.
- Rules for the new format:
  - a `format_version` at the top, and one migration function per version bump;
  - floats round-trip exactly: `serde_json` with `float_roundtrip` (already used in `ee_render`), so a loaded game
    matches the saved one exactly;
  - **NaN/infinity:** JSON can't hold them. G3 makes the sim state always finite; the writer refuses a
    non-finite value instead of encoding it;
  - maps are `BTreeMap`/`IndexMap` (never `HashMap`), so identical games give identical files and a hash of the
    save can serve as a desync check;
  - while the state is still C-layout records shared with C++, keep separate save-side types; derive serde on
    the state directly once the C++ is gone.
- Remove `FSMemoryFile::compress`'s DCL path for writing (`ee_base/src/fs/memfile.rs`).

### C. Networking: tokio (weeks away)

Architecture, as the owner decided:
- **One tokio runtime on its own thread(s), separate from the sim.** `ee_sim` never depends on tokio and never
  awaits.
- **Runtime ↔ sim communication is ordered**: channels keep the order, and lockstep inputs are applied per tick
  in an order the protocol defines (player, sequence), never in arrival order.
- **Network timers run on real time** and do **not** follow the harness time factor (`--time-factor`). Timeouts
  belong to the network side. The sim reacts only to explicit messages ("peer timed out") and never measures gaps
  in game time, which the time factor would distort.

**C1. Now (survives tokio):**
- `if-addrs` (or `netdev`) for `PlatSocketGetAdapters`;
- `gethostname` and `dns-lookup` for `GetHostName` / `ReverseLookup`;
- `std::net::Ipv4Addr` for parsing and formatting IPs;
- `socket2` for socket options (linger, reuse-address, broadcast); keep `SO_REUSEADDR` on POSIX, which
  `sim_bench`'s repeated port binds need;
- `io::ErrorKind` instead of the Winsock error numbering. Map WON's `status_codes.rs` from that.

Do **not** add `mio` or another interim readiness layer.

**C2. With tokio (DONE, 2026-12-07):** (the step-by-step plan and landing log:
`docs/progress/c2-tokio-plan.md` — C2.0 through C2.7 all landed; `PlatSocket*`, POSIX poll thread, custom HTTP
engine/cache, and `ee_sim` network I/O are all removed.)
- `tokio::net` replaces the sockets and the readiness model: `ee_base/src/plat_sys/socket_win32.rs` (307 lines)
  and `socket_posix.rs` (728 lines, the `WSAEventSelect` emulation and its poll thread). **`PlatSocket*` is
  removed.**
- WON's hand-written async layer (`AsyncOp`, `ee_won_net/src/sockobj.rs`, `socket.rs`, `hostop.rs`'s socket
  calls) becomes tokio tasks. The WON *logic* (routing, lobby, auth, GameSpy, crypto) stays.
- `ee_net_tcp` (the game's lockstep transport) on the same runtime, delivering inputs to the sim through an
  ordered channel.
- **HTTP → `reqwest` with rustls (`ring` backend, which builds with clang; avoid `aws-lc-rs`).** Replaces about
  4,000 lines in `ee_won_net`:
  - `http.rs` (1,171): parsing, the request text, URLs and dates → `reqwest`, `url`, `httpdate`;
  - `httpget.rs` (1,095): becomes a thin op (start the request, complete through the op machinery, report
    progress from the body stream);
  - `httpengine.rs` + `httpcpp.rs` (865): per-host connections and pipelining → reqwest's pool; deleted;
  - `httpcache.rs` + `cachemap.rs` (841): **drop the disk cache and `cachemap.dat`**; use ETag /
    `If-None-Match` (and `Last-Modified`), stored beside the downloaded file. No reading of old cache files.
  - `_wonwebproxy.txt` → reqwest's proxy setting (or into `config.yaml`).
- Tests: no gate reaches the Internet lobby. Add tests against a local server (a std `TcpListener` or `tiny_http`
  as a dev-dependency): redirects, chunked bodies, range resume, 304 with ETag, proxy.
- Proof: the LAN gate (`tools/harness/lan_game.py`: broadcast discovery, join, 60 s of play) and `sim_bench`.
  GameSpy's UDP has no gate: give it a loopback test.

### D. Lua: `mlua-sys` → `mlua`

About 980 raw `lua_*`/`luaL_*` calls in `ee_sim/src/ai` (`units_bind.rs` 3,502 lines, `units_more.rs` 2,024,
`lua_host.rs` 1,633, `units_lua.rs` 709, `lua_sort.rs` 270). `mlua` on the same vendored Lua 5.5.
- Port one binding file at a time.
- **Verify:** the cost per call on the hot unit bindings (benchmark with `sim_bench` before and after).
- Keep deterministic: table iteration (`lua_next`, 3 uses) must not decide sim order, and the AI goldens and
  `sim_bench` results must stay reproducible across platforms.

### E. The game loop, the window and the UI (one project)

> **Implementation update, 2026-12-12.** The [iced migration](progress/iced-phase3-plan.md#post-deletion-checkpoint-and-e1-handoff) removed the old lobby loop. The [winit implementation and verification](progress/winit-loop-audit.md#desktop-implementation) describe how the game keeps its fixed-tick physics owner and routes redraw requests to the graphics thread.

Do E1 to E3 together: the old WON lobby's nested loop disappears with the old UI, so inverting the loop first would
mean rewriting code that is about to be deleted.

**E1. The loop goes to winit.**
- winit owns the main thread (`ApplicationHandler`). Window and input events go into the sim's ordered input
  channel. `RedrawRequested` renders the latest snapshot the sim has published (the renderer already reads a
  snapshot: `docs/progress/r5a3-the-renderer-reads-a-snapshot.md`).
- The sim runs on its own thread at its fixed tick rate. EE-SIM (headless) keeps its plain loop. The harness
  clock (PlatSim, `--time-factor`) and the fixture driver's commands act on the sim thread only.
- Every loop that blocks on events of its own becomes a state. Known case: the WON lobby's nested loop
  (`WindowManager.cpp` → `PlatWindowWaitEvent`, `ee_won_gui/src/platloop.rs`). The main pump today is
  `TSThread`'s event pump (`ee_game/src/gamecpp/window_pump.rs`, installed by `entry.rs`).
- **Verify (audit first):** loading screens, modal dialogs, save/load progress, the scenario editor, any
  `Sleep`-and-poll loops in screens or the lobby.
- Gains: winit without `pump_app_events`; macOS full screen and live resize just work; web or mobile become
  possible.

**E2. SDL3 → winit (+ small crates).** `ee_base/src/plat_sdl` (876 lines, 68 SDL functions) goes, and so do
`fetch_posix.py sdl3` and `SDL3-static.lib` in `tools/build.py`.
- winit (iced uses it): the window, full screen, display modes, events, IME, cursors, grab, relative mouse,
  `raw-window-handle` for wgpu.
- Clipboard: iced's own, or `arboard`. Message box: `rfd`. Open URL: `open`.
- Polled state SDL gave and winit doesn't (`GetKeyboardState`, `GetMouseState`, `GetGlobalMouseState`): keep
  the key and button state from events. **Verify** whether anything needs the *global* mouse position.
- Prove on all three platforms: full screen, resizing, focus loss, IME text input, cursor grab.

**E3. One UI framework: iced.** The owner's decision: iced only, unless proven otherwise.
- **Layouts are code**, not data: meaningful UI changes need Rust code anyway. **The theme is data**: textures,
  colours, fonts, sounds and the localized strings.
- Everything the player sees is iced: menus, HUD, the lobby, **the scenario editor** (it ships to players and
  modders; write its tree, property-grid and list widgets once).
- No egui and no second framework. If one is ever proposed, it must show what iced cannot do.
- Removed when done:
  - `ee_ui` (the engine's toolkit, about 36k lines without tests);
  - `ee_won_gui` (WON's toolkit, about 71k), and with it the WON `.cfg` language: `ee_won_net`'s `config.rs`,
    `cfgparser.rs`, `configobj.rs`, `cfgobject.rs`, `cfgval.rs`, `titlecfg.rs` as far as only the GUI uses them,
    the `cfg*.rs` / `compcfg.rs` readers, and the 63 resource files;
  - the stb glyph rasterizer in `ee_base/src/plat_ui/ttf.rs` (iced brings its own text stack). **Do not** swap
    it for fontdue/ab_glyph before then.
- The lobby is rebuilt in iced on `ee_won_lobby`'s logic (rooms, game browser, staging, chat, LAN discovery).
  The screens may change with the modernized protocol, so build only what LAN play needs first.
- **Verify before starting:** iced pins its own wgpu version; the project pins wgpu at git tag `v24.0.3`
  (`rust/Cargo.toml`). Choose an iced release and move wgpu to the version it uses (or the reverse) first. Use
  iced's custom-shader / integration path to draw the UI over the game's own wgpu scene.

### F. After the legacy harness is retired

The debugger harness (`gates.sh --legacy`, `tools/harness/game_session.py`, `exe_boot.c`'s import guards, the
Win32 time shim) patches the Win32 imports. Once it is gone:
- `ee_base/src/plat_core/time.rs` → `std::time` (it must call the exact Win32 time functions only for the time
  shim). Keep the PlatSim clock (the time factor) for the sim.
- Thread and event wrappers (`PlatThread*`, `PlatEvent*`, `PlatMutex`) → `std::thread`, `std::sync` and channels.
  Nothing should still cast to the platform objects.

### G. Cross-platform multiplayer determinism

Lockstep between Windows x86_64, macOS arm64 and Linux needs every peer's sim to produce identical bits. RUST_PLAN
2.1 holds the rules that were written for C++ parity; **one of them (libm) now has to change**, see G1.

**Already in place (keep):**
- `-ffp-contract=off` for every C/C++ unit (`tools/xbuild.py`, `tools/ee.py`); Rust never fuses on its own.
- The Rust toolchain is pinned (`rust/rust-toolchain.toml`, 1.99.1). The owner's rule: **the toolchain must not
  decide determinism.** The pin is for reproducible builds, not a determinism guarantee (G14).
- `lrintf` is implemented in Rust (`ee_base/src/math/um.rs`), not taken from the platform's libc.
- The Lua host (`ee_sim/src/ai/lua_host.rs`) is hardened:
  - a fixed string hash seed;
  - `each` iterates in sorted order;
  - `math.random`/`randomseed` and the transcendental functions are removed;
  - a deterministic `tostring` and its own sort (`lua_sort.rs`).
- No wall clock in the sim. The one `Instant::now` (`ai/next_schedule.rs`) only times the AI profile trace.
- No `HashMap` iteration in the sim (`scenario/placement.rs`'s `HashSet` is lookups only); no sim threads.
- The lobby refuses a joiner whose build or data differs (`ee_game/src/gamecpp/entry.rs`: the commit plus the
  data folders), and there is an out-of-sync checksum.

**To fix or verify:**

**G1. libm: the policy flips.** RUST_PLAN 2.1 says to use std's `sin`/`cos` (the platform libm) to match C++ on
the same target. Across platforms that is wrong: UCRT, Apple's libm and glibc can differ in the last bit.
- Today the Rust sim makes no transcendental calls of its own. The one path is `ee_base/src/math/um.rs`: the
  `UMCos`/`UMArcCos` tables are built at startup from f64 `cos`/`acos` (then rounded to 6 decimals, so the risk
  is low but not zero).
- Fix: make the tables constants (generated once, committed or built at compile time with the `libm` crate).
- Add a clippy `disallowed-methods` rule in `ee_sim` (and the `ee_base` math it uses) for
  `sin`/`cos`/`tan`/`atan2`/`exp`/`ln`/`powf`/... Any future need uses the pure-Rust `libm` crate, which gives
  the same bits everywhere. `sqrt` and the basic operations are exact (IEEE) and stay.
- Update RUST_PLAN 2.1 to match.

**G2. The remaining C++ sim sorts.** `std::sort` is MSVC's STL on Windows and libc++ on macOS: equal elements
come out in different orders. Remaining calls:
- `EEUnitAI.cpp:523`, `:768`;
- `EEUnitClass.cpp:205`, `:275`;
- `EEComplexUnit.cpp:209`.

Port them to Rust (a stable sort) before any Windows ↔ Mac multiplayer test. Remaining C++ float→int casts out of
range also differ on arm64 (CLAUDE.md): check with UBSan `float-cast-overflow` until the C++ is gone.

**G3. NaN.** x86 produces its default NaN with the sign bit set, ARM without. The out-of-sync checksum sums
float **bit patterns**, and `ee_sim` uses `to_bits` in about 300 places. A NaN anywhere in the sim state means a
false desync, or a real one through ordering (`total_cmp`, sorting). Rule: sim state is always finite. Add a
debug assertion at the end of each tick. This also settles B1's NaN question for saves.

**G4. The FP environment.** On POSIX a new thread inherits the creating thread's FP environment, and a library in
the process (graphics drivers, audio) may set flush-to-zero. When the sim gets its own thread (E1), set the default
environment explicitly at thread start: round to nearest, no FTZ/DAZ (MXCSR on x86, FPCR on arm64). Assert it in
debug builds each tick.

**G5. Lua `pairs`.** It's used 27 times in 14 scripts under `data/ai`. With the fixed seed, its order is stable
only for string and number keys. Table, function and userdata keys hash by address (ASLR), so their order
differs between runs and machines.
- Replace `pairs` with `each` in the scripts, or make `pairs` itself sorted, or remove it.
- `string.format`'s float conversions go through C `snprintf`: keep formatted text out of sim decisions.
- D (mlua) must keep all of the host's hardening (seed, removed functions, `each`).

**G6. Sim threads.** None today: keep it that way. Any future parallelism in the sim merges its results in a
fixed order.

**G7. Data identity.** Today's lobby check is a wrapping *sum* of per-folder sums: db `*.csv`/`*.yaml`,
`*.tai`, models (`*.glb`/`*.gltf`/`*.bin`) and `Data/ai`. That's weak (sums cancel each other out) and possibly
incomplete.
- **Verify** coverage: random map scripts (`.rmv`), scenarios and campaigns, everything the sim reads.
- Replace it with a real hash (e.g. BLAKE3 or SHA-256) over the sorted (path, bytes) list. With mods, hash the
  active mod set.

**G8. Build identity.** The check uses the commit; the pinned toolchain makes that sufficient for official
builds. If builds can come from different toolchains (distro packages), add the rustc version to the handshake.

**G9. Desync detection.** The existing checksum covers unit positions. Extend it: every N ticks, hash the whole
sim state. B1's serde types with `BTreeMap` make this easy: hash the serialized state, and on a mismatch dump both
states for a diff.

**G10. A cross-platform gate (do this first).** Nothing compares Windows and macOS today; `sim_bench` runs per
platform. Run EE-SIM with the same seeds on Windows, macOS arm64 and Linux, and compare the per-tick checksums and
the final state. Use CI (PORT.md already runs `macos-latest` arm64). This shows the current state before any of
the fixes above, and is the gate for all of them.

**G11. Integer widths.** All current targets are 64-bit. If a web build (wasm32) ever comes (E1 makes it
possible), `usize`/`isize` become 32-bit: sim state and arithmetic use fixed widths (`i32`/`i64`), never `usize`,
where the value can overflow or is part of the state.

**G12. Directory order.** `readdir` order differs by file system and platform. Any list the sim depends on
(random maps, scenarios, AI scripts if ever enumerated) is sorted. **Verify.**

**G13. Text comparisons.** Name comparisons that order sim data (e.g. `EEUnitClassNameLess`) must compare bytes
or ASCII, not use the C runtime's locale (`_stricmp` vs `strcasecmp` disagree beyond ASCII). **Verify.**

**G14. Only specified std behaviour in the sim.** A sim result must not depend on how the current std implements
something, only on what std's documentation specifies. Enforce with clippy `disallowed-methods` /
`disallowed-types` in `ee_sim` (and the `ee_base` code it calls).
- **Sorting:** stable sorts only (`sort`, `sort_by`, `sort_by_key`, `sort_by_cached_key`): stability fixes the
  output, whatever the algorithm. Ban `sort_unstable*` and `select_nth_unstable*`; the order they give equal
  elements is up to the implementation (it changed in Rust 1.81).
- **Comparators must be total orders.** Floats through `total_cmp` (finite, G3), never `partial_cmp().unwrap()`
  or anything inconsistent. Break ties on a unique key (an id) wherever practical; then any algorithm agrees.
- **Banned in the sim** (unspecified, so the toolchain decides):
  - `binary_search*` on runs of equal keys: use `partition_point`;
  - `BinaryHeap` with equal priorities: add a sequence number to the key;
  - `DefaultHasher` / `RandomState`: use the project's FNV;
  - `powi` and the transcendental functions: G1.
- **Fine** (specified):
  - the IEEE basic operations and `sqrt`;
  - `total_cmp`, `f32::min`/`max`;
  - float `Display`/`parse` (shortest round-trip, correctly rounded);
  - `Iterator::min_by`/`max_by` (documented: the first minimum, the last maximum);
  - `dedup`, `partition_point`.
- Vendored C (Lua through `mlua-sys`) is pinned by `Cargo.lock`. The Lua host already uses its own sort
  (`lua_sort.rs`), not Lua's `table.sort`.

## H. Further ideas (not yet scheduled)

Proposed 2026-12-01; the owner wanted them written down, but they are not yet decided or ordered. The
recommended first three are **H1** (cargo-only build), **H3** (replays) and **H15** (fuzzing). The first
simplifies everything after it, replays pay for themselves in desync debugging and testing, and fuzzing matters
as soon as mods and multiplayer exist.

### After the C++ is gone (the biggest wins)

**H1. A cargo-only build.** With no C++, `ee_game` stops being a static library linked by clang/lld through
`build.py`. It becomes a Rust binary with `main` in Rust. What goes:
- cbindgen and the generated headers (`rust/<crate>/<module>.h`, `xtask`'s header generation);
- the `#[no_mangle]` exports, the raw-pointer seams, `UITrampolines`-style forwarders;
- most of the Python build drivers (`build.py`, `tools/xbuild.py`, `tools/clang_build.py`, the object cache).

Then regroup the crates by domain instead of by the old FFI boundaries, and drop the C-style names (`ee_units_*`).
Cross-compiling and CI become ordinary cargo.

**H2. One data compiler.** The db text format is parsed twice today: `tools/eedata` (Python, `textio.py`) and
`ee_data` (Rust), kept in agreement by `cppgate`. Make the Rust compiler the only one. The converter tools become
a cargo `xtask` or a small CLI on `ee_data`. This removes the "two parsers disagree" class of bugs, and A5/A6's
note about the Python parser as the stricter gate.

**H3. Replays.** In lockstep, the seed plus the ordered inputs *is* the game (`ee_sim/src/units/order_log.rs`
already records orders). A replay file (gzipped JSON, like B1) of the settings, seed, data hash (G7) and the
per-tick inputs gives:
- replays players can share and watch;
- desync investigation: replay both peers' inputs to the first tick whose state hash (G9) differs;
- a corpus of real games as regression tests, checking determinism (G10) and catching behaviour changes.

**H4. Join or rejoin mid-game.** With the B1 save format and the G9 state hash: send a reconnecting (or new)
player a snapshot, then the inputs since. Later: host migration on the same mechanism.

### Networking and multiplayer

**H5. Our own servers in place of WON's** (the "modernized protocol"):
- a small Rust lobby/matchmaking server (e.g. `axum`, on the tokio stack of C);
- QUIC (`quinn`) for the game protocol, and a relay or NAT traversal so Internet play needs no port forwarding;
- host migration (H4).

**H6. Headless EE-SIM as a host and a test bench.** Use it as a dedicated or relay host, and for AI-vs-AI balance
tests at scale (`sim_bench` already points that way).

### Content and modding

**H7. Mod packages.** A folder or zip with a manifest:
- a load order;
- overrides and additions of `data/db` rows by `id`, rules documents, AI scripts and media;
- the active mod set's hash as part of the multiplayer check (G7).

Ties into `docs/MODDING_PLAN.md`.

**H8. Lua for scenario triggers.** The Lua host is already hardened and deterministic (G5). Exposing it to
scenario and campaign triggers (now fixed in code) is where custom content gains the most; layout data files
would add little (E3).

**H9. Hot reload in development**: the db tables, rules documents and AI scripts reloaded without a restart, for
quick balance iteration. Development builds only; never mid-multiplayer.

**H10. Localization with Fluent (`fluent-rs`)** in place of the string tables (`ee_base/src/string_ids.rs`,
`ee_base/src/util/language_strings.rs`). It handles plurals and gender, and mods can ship translations. iced's
text stack (E3) handles complex scripts, so CJK and right-to-left languages become possible.

### Rendering, audio and input

**H11. GPU-compressed textures**: KTX2 with BCn (desktop) / ASTC (Apple GPUs can use it), made at pack time by
`tools/open_data.py` / `tools/upscale` instead of decoding PNG at load. Faster loading and much less VRAM,
especially for the 1.3 GB 4x texture pack. PNG stays the source form in the converter.

**H12. Rendering upgrades.** wgpu is at 27.0.1 (moved for iced). Do these on the new renderer of
`docs/progress/renderer-simplification-plan.md` (GE → DX7 → GX replaced by one wgpu renderer), not on GX. Then:
- MSAA or FXAA;
- proper HiDPI and ultrawide support;
- UI scaling (iced has it);
- any resolution, any aspect ratio.

**H13. Audio on `kira`** in place of the hand-written mixer over `cpal` (`ee_audio/src/mixer`, about 1,900 lines
with its FFI and device code). It gives tweens, spatial sound and streaming. Audio is outside the sim, so it
doesn't need to be deterministic.

**H14. Input:**
- key bindings stored as data (`config.yaml`), rebindable in the UI;
- gamepad support through `gilrs`;
- the Steam Deck as a target.

### Engineering quality

**H15. Fuzzing (`cargo-fuzz`)** for everything that reads untrusted input:
- YAML (A5) and CSV (A6);
- glTF and PNG;
- the original-save importer (B1), the `.ssa` reader (A3), DCL explode (A2);
- network messages (C2) and the WON parsers.

Mods and Internet play turn all of these into attack surfaces. Run the fuzzers in CI for a fixed time budget.

**H16. `tracing` in place of the custom game log** (`ee_game/src/game_log.rs`, the debug strings), with
`tracing-tracy` (or `puffin`) for frame profiling. Once the sim and render threads are split (E1), profile them
separately.

**H17. Crash reports.** `panic = "abort"` currently leaves little to go on from a player's machine. Use minidumps
(`crash-handler` / `minidumper`) on Windows, macOS and Linux, with the build's commit and the active mod set
attached, and a way for players to send them.

**H18. Distribution:**
- macOS signing and notarization (the `.app` bundle already exists);
- Windows code signing;
- an auto-updater (it also keeps multiplayer peers on the same build, G8);
- Steam and itch builds; Flatpak for Linux.

### Considered and not recommended

- **Converting the sim to an ECS:** huge churn and determinism risk for little gain over the current structure.
- **Fixed-point math in the sim:** the classic answer to cross-platform floats, but the float discipline in
  G1–G14 already gets there without rewriting the math.
- **A web build (wasm + WebGPU):** possible after E1, but wasm's threading limits and 32-bit `usize` (G11) make
  it a poor fit for now.

## Not doing (decided)

- `glam` or SIMD math in the sim (breaks lockstep between x86 and ARM). The render side may use `glam`.
- egui, Slint or a second UI framework; UI layouts as data files.
- Converting the WON GUI `.cfg` resource files to YAML (they die with E3).
- `mio` or any interim readiness layer before tokio.
- Network timers that follow the harness time factor.
- `serde_yaml`/`serde_yml`.
- Swapping the glyph rasterizer before iced replaces it.
- Replacing `URandom`.

## Suggested order

1. **G10** (the cross-platform gate) first, to learn where things stand; then G1-G3 and G5 (small, and needed
   before any multiplayer test between Windows and macOS).
   **A** (deletions, YAML/CSV/JSON, small cleanups) and **C1**: independent of each other, can run in parallel
   worktrees.
2. **B** (saves): after A2.
3. **C2** (tokio, reqwest, `tokio::net`, PlatSocket removed): **done** (C2.0–C2.7 landed 2026-12-07).
4. **D** (mlua): independent; whenever there's room.
5. **E** (winit loop + iced + SDL removed): the large one, after the C++ is gone. Start with E1's audit and the
   iced/wgpu version alignment.
6. **F**: after the legacy harness is retired.

## Gates for every item

- The usual gates (CLAUDE.md "Gates"; on the Mac its macOS section: a full build, ASan, an ASan `ai-game` run).
- `eedata.py check` (and `cppgate` while it exists) for anything touching `ee_data`, the rules or `data/db`.
- Sim-visible changes (A4, A8's sort and pool, B, C2, D): `sim_bench` over several seeds, run twice; results
  identical between runs and between Windows and macOS.
- Re-baselined goldens are listed in the commit message with the reason.
- Keep `docs/progress/deps.md` (lines removed, crates added) and `PORT_LEARNINGS.md` current.

## Open questions for the owner

- B1: gzip or zstd for saves (G3 makes the sim state finite, so NaN needs no encoding).
- C2: keep or drop the LAN datagram RC4 once the new protocol exists.
