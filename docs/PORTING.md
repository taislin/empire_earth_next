# Porting the C++ to Rust: the working guide

This is the one page to read before porting. It covers:
- where the port stands;
- how work flows between branches;
- the patterns a round uses, and how it is scored;
- the checks a round must pass;
- the lessons that cost the most to learn.

It links out for detail. The long background is in [RUST_PLAN.md](RUST_PLAN.md); later work is in
[MODERNIZATION_PLAN.md](MODERNIZATION_PLAN.md).

## The goal

**Zero C++ in the game.** Every round moves whole classes into Rust and deletes whole units.
- The C++ port is complete and the build is cargo-only (`tools/build_game.py` / `tools/xbuild.py`, no clang-cl or
  generated FFI headers). Remaining work is H1b (removing the C ABI seams) and the modernization tracks.

**After the last C++ line:**
1. `extern "C"` and `unsafe` collapse into ordinary Rust.
2. The deferred dependency swaps (MODERNIZATION_PLAN).
3. Modding ([MODDING_PLAN.md](MODDING_PLAN.md)).

**Behaviour must not change while the port runs.** The oracle and the captures (below) compare every round's
simulation with the reference bit for bit.
- A sim-visible change waits for a re-baseline window, which the owner opens, usually right after a `main` merge.
  Examples: a sort's tie order, a pool's order, a container's iteration order.
- Prepare such a change on a side branch, together with its measured oracle difference.

## Where it stands

Measure it with `tools/port_metrics.py`. The progress table in RUST_PLAN.md is history.

```
python -I tools/port_metrics.py origin/rust                 # one revision
python -I tools/port_metrics.py BASE HEAD                    # a round: BASE..HEAD, with the change
```

| Column | What it counts |
|---|---|
| `cpp_lines` | All C/C++ game lines, headers included, tests/ excluded. **The main measure.** |
| `cpp_files` | Compiled C/C++ units. |
| `code`, `shim`, `logic` | `logic = code - shim`. A one-statement forwarder counts as a shim. Logic is the second measure and must not go up in a round. |
| `classes` | C++ classes. |
| `extern_c`, `rust_hdrs`, `unsafe`, `layout` | The bridge's size. Report these; they are not targets. |

The current figures per area are in each lane's progress file (below).

## Branches and the flow of work

| Branch | Role |
|---|---|
| `rust` | Staging. Every port round merges here and is pushed as soon as it passes the staging check: both builds link `0 unresolved, 0 duplicates`, the headers are current, `resurrect_check` and rustfmt pass. |
| `main` | Gated. It takes a `rust` tip only after the **full check**, gates included, passes on that tip. Then `main` is merged back into `rust`. |
| `rust-<lane><N>` | One port round, in its own worktree: `git worktree add -b rust-units22 ../empire_earth_next-units22 origin/rust`. |

- **Merge, never rebase.** Fetch before you push; the owner also pushes from a Mac.
- Never push to `upstream`.
- One concern per commit. Commit messages end with the session's co-author line.
- **Merge `origin/rust` into your round whenever it moves, and once more before you report.** Rounds stage one at
  a time, so a tip based on an older `origin/rust` usually conflicts with a round staged since. Run
  `resurrect_check` on every merge (below).
- **Conflicts:**

| File | How to resolve it |
|---|---|
| `PORT_LEARNINGS.md` | The union: `python -I tools/port/pl_union.py PORT_LEARNINGS.md`. |
| `rust/cbindgen.toml` | The union of list entries: `python -I tools/port/cbindgen_union.py rust/cbindgen.toml` (it checks the file still parses). |
| `include/rust/*` | Take either side, then regenerate: `python -I tools/rust_build.py header`. |
| A file one side converted CRLF↔LF | It conflicts as a whole file. **Never take one side.** Do a three-way merge on normalized line endings, then check no binding or case was lost; the link catches only some losses. |
| Code | Keep both sides' intent. A file the other side deleted stays deleted (resurrect_check). |

## How a round works

A round is one lane's unit of work. It takes about a day, in one worktree, with up to three helper agents ("forks")
in their own worktrees, merged back with `--no-ff`.

**Scoring:**
- The target is about −1,500 `cpp_lines` against `origin/rust`, headers counted, with `logic` ≤ 0.
- Moving code from one C++ file to another scores zero.
- Test lines (tests/) don't count. Report deleted test lines separately.

**What to write at the end of a round:**
- A section in the lane's `docs/progress/<area>.md`: what moved, measures, what's left.
- A `PORT_LEARNINGS.md` section for anything that cost time.
- A report: tip sha, measures, every check's result line, edits outside the lane, behaviour changes, what's left.

**Lanes and their areas** (the progress file is the lane's memory between rounds; read its latest round first):

| Lane | Area | Progress file |
|---|---|---|
| Units | `RTSUnit`→`EEUnit`→`EEComplexUnit`, unit AI, unit classes, goals, calamities | [progress/units.md](progress/units.md) |
| Player/tech | `EEPlayer`, `EETechTree`, the civilization builder, save/load | [progress/player.md](progress/player.md) |
| Scenario/RTS | `EEMap`/`EETile`, the scenario manager and editor | [progress/scenario-rts.md](progress/scenario-rts.md) |
| LLE/UI | the Low-Level Engine, the UI toolkit, `EEGraphics`, `EEUserInterface`, `EEScreens` | [progress/ui-cluster.md](progress/ui-cluster.md) |
| Game core | `EEAction`, messages, `EEServer`/`EEClient`, the managers, the data loaders, physics | [progress/game-leaves.md](progress/game-leaves.md) |
| WON | the lobby and Internet code: WONGUI, WONLobby, WONCommon, WONRouting, Communications | [progress/r6-won-internet-code.md](progress/r6-won-internet-code.md) and PORT_LEARNINGS "R6 WON" |
| Dependencies | crate swaps from MODERNIZATION_PLAN | [progress/deps.md](progress/deps.md) |

The other files in docs/progress are finished steps. [progress/README.md](progress/README.md) sorts them.

Stay off other lanes' files, except for the few lines a move needs, and list those edits in your report.

## Running the port with several agents

This is how the port has run since November 2026: one coordinator and six or seven lane agents at once, each lane
in its own worktree. It works as well for one agent working alone. Skip the coordinator parts.

### The roles

- **The owner** decides scope, approves any change to a rule, behaviour or format, and opens re-baseline windows.
- **The coordinator** writes each round's brief and starts the lane. When a lane reports, the coordinator stages
  its tip onto `rust` and starts its next round at once, so no area sits idle. It also runs the full check and the
  `main` merges, and passes messages between lanes. It doesn't write lane code, and it doesn't resolve a lane's code
  conflicts.
- **A lane lead** runs one round: it plans the round, runs forks, merges `origin/rust`, runs the check set and
  reports.
- **A fork** does one narrow piece of a round in its own worktree and hands back to its lead.

### A round's brief

Every round starts from a short brief. A lane resumed after a stop gets the same brief back. It has these parts:
1. **Where you work:** the worktree, and the new branch `rust-<lane><N+1>` made from the previous round's tip. Merge
   the current `origin/rust` first, then run `resurrect_check` on that merge.
2. **The last round in one line:** its lines against target, and the file sizes that matter.
3. **How it is scored:** the line target, logic ≤ 0, moves between C++ files scoring zero (above).
4. **The order of work:** the previous round's "what's left", sorted and with one target each. Typical targets:
   "X.cpp deleted", "under N lines", "family F off the census".
5. **Targets:** the line target plus one to three file or family targets.
6. **Checks:** the lane set from "The checks", plus anything particular to the round. Name known failures that
   come from elsewhere, so the lane reports them instead of chasing them.
7. **Before you report:** merge the current `origin/rust`, relink, and rerun the checks that merge touches.

**Step 0.** When a lane's tip can't be staged because it conflicts with a round staged since, the coordinator aborts
the merge and gives the conflict to that lane's next round as step 0:
- merge `origin/rust` and resolve the conflict, keeping both sides' intent;
- run `resurrect_check`, the builds, the rust gate, the oracle and `gates.sh`;
- write the merged sha to `build/<lane><N>/STAGE_ME.txt`.

The coordinator watches for that file and stages the sha while the lane carries on with the rest of its round.

### Forks

- A lead runs up to three forks at once, in the background, each in its own worktree on a branch
  `rust-<lane><N>-<letter>`.
- Give a fork a narrow list of steps, about two hours of work. Fork sessions end after about three hours.
- Tell each fork what the other forks are deleting, so two forks don't edit the same lines.
- **Commit often.** A usage stop or a session restart loses uncommitted work.
- A fork writes its report to `<its worktree>/build/FORK_<X>_REPORT.md`, ending with `FORK <X> DONE`, before its
  final message. A lead that has to hand back early can then point at the reports still to come.
- The lead merges each fork with `--no-ff`, one at a time. After each merge: build, then the rust gate. Then the lead
  removes the fork's worktree.

### Resuming after a stop

Sessions stop: usage limits, restarts, context. Nothing is lost, as long as the work was committed or is still in
the worktree. To resume:
1. In the lead worktree and every fork worktree, run `git status`, `git log --oneline <base>..HEAD` and
   `git diff --stat`.
2. Uncommitted edits: finish them if the intent is clear and they build. Otherwise
   `git stash push -m "<lane> stopped work"` and say so. Never discard work silently.
3. Keep `build/<lane><N>/NOTES.md` in the lead worktree: the brief's key points and progress so far. A resumed lead
   reads it first.

### Staging a reported round (the coordinator)

In the main checkout, on `rust`:
1. Fetch, then fast-forward to `origin/rust`.
2. `git merge --no-ff <tip>`. A conflict in `PORT_LEARNINGS.md` alone: resolve it with `tools/port/pl_union.py` and
   commit. Any other conflict: `git merge --abort`, and the conflict goes back to the lane (step 0 above).
3. Run `resurrect_check`, the headers check and `cargo fmt --check`.
4. Build `--sim` and the test profile. All three exes must link `0 unresolved, 0 duplicates`.
5. Fetch again and confirm `origin/rust` is still an ancestor, then push.

A docs-only change can be fast-forwarded onto `origin/rust` without the builds.

Stage one round at a time. Each staging moves `origin/rust`, and the lanes merge it.

### Between lanes

- **When one lane's change breaks another lane's test,** tell the lane that owns the test. Fix it there, not in the
  other lane's files.
- **When two lanes need the same class,** one lane owns it for the round and the brief says so. The other lane
  touches only the lines it needs, such as a kind or deleter line, and lists them.
- **A sim-visible change** goes on a side branch together with its oracle difference, and waits for a re-baseline
  window. An example is a sort's tie order. A lane never re-baselines the shared oracle reference itself.

### The full check and a `main` merge

Every few rounds, the coordinator does the following on a `rust` tip:
1. Run the full check set (see "The checks"): every capture profile, both saveload runs, every tour, the data
   gate. (`gates.sh --legacy` was retired from it on 2026-12-03.)
2. If it passes, merge that tip into `main`.
3. Merge `main` back into `rust`, and take a new oracle reference on that tip.

Media releases are published only at a `main` merge (CLAUDE.md, "Data and release rules").

### Disk

Every worktree's `build/` grows to 10–30 GB, and capture runs reach 18 GB. Seven lanes share one disk.
- Delete each capture run as soon as its result is read.
- Delete `build/rust/debug/incremental` after a rust gate.
- Remove each fork's worktree after its merge, and each merged lane worktree.
- Check `df -h` before captures, workspace tests or `gates.sh`. Under about 15 GB free, wait or clean rather than start one.
- Never delete outside your own worktrees. Use literal absolute paths in `rm -rf`.

## The patterns

### 1. Data as Rust records

A class's plain fields become a `#[repr(C)]` Rust record, which cbindgen emits into a records-only header
(`include/rust/<crate>/records.h`). The C++ class inherits or embeds it.
- C++ keeps direct field access; Rust gets typed fields. **No accessor functions.**
- The recipe is in [progress/headers.md](progress/headers.md), "How to add a record".
- Record offsets inside C++ classes are checked at start-up (`ee_base/record_head.rs`, `world/heads.rs`).
- Find candidates with `python -I tools/port/records_census/census.py`. It writes `build/records_census/census.json`:
  host field cases and field-only bridges, by file, whose field already lives in a record.
- After the fields go, the containers (vectors, deques, ULists) become Rust-owned, behind handles.
  `world/unit_arrays.rs` is the pattern.

### 2. Rust-made objects

When nothing in C++ needs the constructor any more, Rust allocates and frees the object.
- Examples: `EENewMRecord`, the post-game form manager, the WON op/socket/routing classes.
- Then the C++ constructor, destructor and the shims around them go.

### 3. Virtuals become a kind tag and a Rust match

List the polymorphic classes with `python -I tools/port/vtable_census.py OUT.json`. Each family takes one of three
routes:

| Family | What to do |
|---|---|
| **Easy:** a virtual destructor only, or virtuals no subclass overrides | Drop `virtual`, then make the class a record or delete it. Dropping the vtable moves every record offset in the class by 8 bytes: fix the record head and the layout entries in the same commit; the start-up check refuses a mismatch. |
| **Engine pair:** an abstract base with one concrete class (`RTSWorld`→`EEWorld`, `RTSMap`→`EEMap`, ...) | Fold the two into one class with no virtuals, then make it a record. |
| **Real dispatch** | The vtable word holds a kind. Each virtual becomes a Rust `match` on it, and deleters are registered by kind. Examples: `NEMessage`, `compmade.rs`, `UReferenceCounter` (`EeRefKind`, `ee_base` `util/refcount.rs`), the WON `RefCount` kind slot. |

### 4. Shims are inlined at the call site

When a body moves to Rust, delete the C++ function that only forwarded to it. C++ callers include the narrow header
`rust/<crate>/<module>.h` and call the Rust export directly.
- Never include the umbrella `rust/all.h`.
- `tools/rust_includes.py` narrows umbrella includes.
- Inline into a header only when it has many callers and the header isn't hot. `EEUnit.h`, `EEPlayer.h`,
  `EEWorld.h`, `EmpireEarth.h` and the like get no new `rust/*.h` includes.
- Keep these out of line: virtuals, functions whose address is taken, and symbols the harness hooks.

### 5. Host ops

Rust calls back into not-yet-ported C++ through "host" functions: a C++ `switch` on an op enum, one case per call.
- A case goes when its callee is Rust.
- **Every case you edit still ends in `return` or `break`.**
- When an op constant disappears, **watch the build for `unreachable_patterns` warnings.** A Rust `match` arm that
  named a deleted constant compiles as a catch-all binding and swallows every later op. Units round 21 found one
  only that way.

### 6. WON and network tests

Run the Rust tests from the workspace root. The workspace gate includes the WON, Network Engine and TCP crates.
The focused commands below help isolate failures. `tools/xbuild.py` builds and stages binaries and bundles the macOS
app. The old C++ test drivers have been retired.

Replay tests supply scripted host responses. Check live dispatch separately with `tools/won_host_coverage.py -v`
and exercise the lobby in the two-instance LAN gate. When an operation moves to a typed interface, keep any
replay-only variant under `#[cfg(test)]` and preserve the numbers of recorded operations.

## The checks

Gates are listed in [CLAUDE.md](../CLAUDE.md) "Gates"; the harness is in
[tools/harness/README.md](../tools/harness/README.md). A **round** runs the lane set below on its final merged tip.
The **full check** before a `main` merge runs all of them.

| Check | Command | Pass |
|---|---|---|
| Builds | `python -I tools/build_game.py` and `python -I tools/build_game.py --test-profile` | `build/game/{EE-AOC,EE-SIM}.exe` and `build/game-test/EE-AOC.exe` built cleanly |
| Rust gate | `python -I tools/rust_build.py gate` (tests, clippy, rustfmt) | `rust gate: PASS` |
| Merge check | `python -I tools/port/resurrect_check.py <merge commit>` | `resurrect check: PASS`. It fails when a merge brings back a file one side deleted. |
| Oracle | `python -I tools/sim_oracle.py run NAME --seeds 2-7 --jobs 2`, then `python -I tools/sim_oracle.py compare ref NAME` | all six seeds `identical`. `ref` is the shared reference in the main checkout's `build/rust_oracle`, taken on a `rust` tip: merge `origin/rust` before comparing. |
| Captures | `python -I tools/sim_capture.py run NAME --profile P --jobs 2`, then `... check NAME --profile P` | `sim capture: PASS`. Rounds run `oracle` and `late`, plus the profiles whose tags cover the code they changed: units → `units`, `transport`; effects → `effects`, `calamity`; scenario → `scenario`; groups → `groups`. The profiles and their tags are in `tools/sim_capture.py` `PROFILES`. A capture run is large (transport about 18 GB): delete it once read. |
| Saveload matrix | `python -I tools/sim_oracle.py saveload NAME --settings oracle,calamity,late,space,next,plains-medium-3ai --seeds 2 --at 1000,1900 --jobs 2 --clean --expect tools/saveload_expect.txt` | `saveload expect: PASS` |
| Plain saveload (full check only) | `python -I tools/sim_oracle.py saveload NAME --seeds 2-7 --at 600,1350,2100 --jobs 2 --clean` | 17 of 18 `identical` is normal |
| Scenarios | `python -I tools/scenario_check.py --jobs 2` | all pass (currently 28/28) |
| Editor (when editor code changed) | `python -I tools/sim_editor.py` | PASS |
| WON | `python -I tools/won_host_coverage.py -v` and `cargo test -p ee_won_core -p ee_won_net -p ee_won_lobby -p ee_lobby_api` | `won_host_coverage: PASS` and all tests pass |
| Network | `cargo test -p ee_net -p ee_net_tcp` | All tests pass. Check `RESULT PASS lan-game` in the live gate too. |
| Data (when tables, rules or the text compiler changed) | `python -I tools/eedata/eedata.py check` and `cppgate` | PASS |
| Live gates | `bash tools/gates.sh` | `GATES PASS` (tour, a 2-AI game, a LAN game) |
| UI tours (when UI input, selection, orders or the editor UI changed) | `fixture_game.py --exercise editor` and `--exercise random-game --box-select --orders --seed 7`, through `tools/harness/slot.py run` | `RESULT PASS` |
| WON LAN pictures (WON rounds) | `python -I tools/lan_capture_compare.py A B` with the baseline and candidate `lan_game.py --out` directories | Inspect any reported lobby differences. Only the blinking caret and the slot digit in the game name should vary. |

The editor gate uses the simulation staged by `tools/build_game.py` in `build/game/`. The expected digest follows
the current editor model. It retains the modeled controls and drops the old toolkit controls. The map list includes
Age of AI after the 12 script maps. The player rows gained an engine selector, so the script addresses player 2's
food cap by its current ID and uses distinct logical IDs for hints and history. Only trigger report line endings
and the negative NaN spelling on the hidden effect label are normalized in the comparison. Review the raw
`build/sim_editor/out.txt` before updating the reference.

**Known flakes:** rerun alone once before calling one a failure.
- `gates.sh`: the tour's read-back time-out or blank capture.
- Under load, rerun the async WON replay with `cargo test -p ee_won_net --test golden_asyncop` or the Network
  Engine socket tests with `cargo test -p ee_net -- --test-threads=1`.
- `scenario_check`'s corrupt case under load.
- The `space` capture.

**Machine sharing:**
- Run every live session through `tools/harness/slot.py run --owner <branch> -- ...` (CLAUDE.md, "Harness slots").
- Check `df -h /c` before captures, workspace tests or `gates.sh`.
- Keep Cargo output local to the worktree. The Rust gate uses `build/rust`. Reclaim incremental build space only
  after the gate finishes.

## Lessons that cost the most

The full record is [PORT_LEARNINGS.md](../PORT_LEARNINGS.md): one `##` section per problem or round, too long to read
whole. Search its headings for your area or symptom: `grep -n "^## " PORT_LEARNINGS.md | grep -i <word>`.

These are the ones that keep coming back:
- **Bit-exact floats.** Writing a value a C++ setter would have compared first can store −0.0 where C++ kept 0.0.
  Port the compare too (units round 21, the transport capture).
- **Line endings.** Git Bash `sed -i` turns CRLF files into LF; edit CRLF sources with Python byte replaces. A file
  converted on one side conflicts as a whole file (see "Conflicts").
- **Build reports.** `build.py` can report `exe: ok` while a Rust crate failed. Always run the rust gate.
- **Layouts across ABIs.** The MSVC and Itanium ABIs lay out tail padding differently: clang on macOS puts a
  byte-aligned member into a base's tail padding, MSVC doesn't. Name padding that Rust uses as a field (PR #10, the
  `RefCount` kind slot). On LP64, `long` is 64 bits.
- **`__clang__` is not "not Windows".** clang-cl defines it too. Use `_MSC_VER` to separate the MSVC ABI from the
  Itanium one.
- **Tests that count names.** Tests such as `gamecpp::globals::tests::symbols_are_msvc_names` count names, so two
  rounds that each add one conflict silently. After a merge, rerun the rust gate rather than trusting the link.
- **Sorts.** MSVC's `std::sort` is not stable above 32 elements. A sort moved to Rust must reproduce today's order,
  ties included, until a re-baseline window.
- **Text formats.** A change such as config.yaml's `%YAML 1.2` header can change WON replay output.
  Inspect each difference and establish its cause before proposing a new reference.
- **Reading the code.** `__FILE__` reads `C:\EEX\...` because sources are staged under `build/eex`. Don't set
  `EE_ORIG_SRC_ROOT`, and never stage into `C:\`.

## Tools

| Tool | What it does |
|---|---|
| `tools/port_metrics.py` | The measures above. |
| `tools/port/resurrect_check.py MERGE` | Files a merge brought back after one side deleted them. |
| `tools/port/gemini_sweep.py handles\|hoist\|release\|ops\|tls\|all` | The bug patterns of the fast end of the port (2026-12-01..05): handle-table values dereferenced as pointers, an op's argument read before its `match`, a member released by a free fn and the type's `Drop`, op variants sent that no arm matches, object tables made `thread_local`. Candidates only: each hit needs a verdict. `hoist` and `tls` compare with d1e58522c (`--base`). |
| `tools/port/unsafe_census.py` | The per-crate census and ratchet: unsafe forms, "crust" forms and global World access (`[world]`: `world_hook`, `world_token`, `world_wrapped`; `--world-sites [CRATE]` lists them; docs/progress/world-threading-plan.md). `--selftest` checks the tool. |
| `tools/port/vtable_census.py OUT.json` | The polymorphic C++ classes: family, area, virtuals, overrides, Rust mentions. |
| `tools/port/records_census/census.py` | C++ fields against Rust records: host field cases and bridges that can go. |
| `tools/port/pl_union.py FILE` | A PORT_LEARNINGS conflict, resolved by union. |
| `tools/port/cbindgen_union.py FILE` | A `rust/cbindgen.toml` conflict, resolved by union of list entries. |
| `tools/rust_build.py` | `gate` (workspace tests, clippy `-D warnings`, rustfmt `--check`). |
| `tools/build_game.py`, `tools/xbuild.py` | Cargo build wrappers (`build/game/`, `build/game-test/`, and macOS `.app` bundling). |
| `tools/ge_census.py`, `winapi_census.py` | Censuses: the Graphics Engine, Win32 API use. |
