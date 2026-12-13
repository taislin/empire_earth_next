# Unsafe code in `ee_game` after iced Phase 3

## Checkpoint 23

At `b233f5260`, the Linux library has 50 unsafe locations across 34 files.
The remaining three in `rts/ge_direct.rs` are listed in the
[per-file inventory](ee-game-unsafe-by-file.csv). The renderer and input
owner now share an `Arc<MouseSignals>`. Motion updates hold a short lock
over position, bounds and sensitivity. Callbacks run outside that lock.
No renderer pointer into the mouse owner's fields is needed.

## Checkpoint 22

At `eca2c6970`, the Linux library still has 51 unsafe locations in 34
files. Both binaries have zero. The game now calls typed path services
and reuses World borrows for camera, minimap and editor queries. Indirect
World accesses fell from 222 to 214, functions with raw pointer signatures
from 547 to 545 and pointer casts from 896 to 891.

## Checkpoint 21

At `34c71a95e`, the default Linux library had 51 distinct unsafe locations
in 34 files, down from 53 in 36 files. The [per-file inventory](ee-game-unsafe-by-file.csv)
preserves the prior counts. Both binary targets had zero diagnostic sites.

The screens and WON glue shared five native call sites between them. The
new `native_runtime` module owns the three remaining calls to `srand`,
`rand` and `setlocale`. The duplicate seed and draw calls are gone. Screens
have zero unsafe locations. The CRT still controls the per-thread Windows
random stream and the process-wide Linux stream. A subprocess test checks
the pinned seed and native sequence without changing the parent process.

Indirect World accesses dropped from 224 at checkpoint 20 to 222. Cargo
unloading now checks the carrier and its cargo in the same arena and
rejects a missing complex unit even if an empty slot would otherwise match.

## Thirteenth burndown checkpoint

At `af014630e`, Linux reported **53 distinct unsafe locations in 36 files**.
Batch 13 removed 13 locations, including two in screens. Nine files reached
zero. See the [per-file inventory](ee-game-unsafe-by-file.csv).

| Measure | Winit | Batch 12 | Batch 13 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 80 | 67 |
| Distinct compiler locations | 1,366 | 66 | 53 |
| Locations in `screens/` | 1,055 | 5 | 3 |
| Compiler reports | 3,154 | 66 | 53 |
| Global World access sites | 262 | 231 | 231 |

The source census counted 58 blocks, three functions, one implementation
and five other matches. There were 85 `repr(C)` declarations and 2,975
textual unsafe occurrences across the workspace.

### What changed

Campaign objects and queued messages have owned storage. The texture
manager and minimap no longer depend on raw global pointers. The generic
C string helper is gone. Typed window events retain their native layout.
Random trace callbacks run after releasing the callback lock, so a trace
can disable itself. The options menu releases its pause action after
posting it.

### Verification of the thirteenth batch

Linux passed 7,559 tests with eight ignored, strict Clippy, rustfmt,
both release builds, the safety ratchet and classification of 63 callbacks.
Neither binary emitted unsafe diagnostics. Windows cross-Clippy passed
eight crates in both configurations with the Lua override.

The first iced tour timed out waiting for the initial box selection press
in the HUD. The same executable passed all four dedicated selection
checks, including Shift and deletion before release. On the full retry
the press registered in 5 ms and all 70 milestones across 26 forms and
90 clicks passed. The original timeout remains unexplained. Relative to
Batch 12, 34 of 70 iced and 14 of 26 editor frames matched byte for byte.
Nineteen changed iced frames differed by at most one channel value.

The gameplay tour, AI match, LAN game, editor and campaign reopen passed.
The editor replay matched 9,358 lines. Seed 2 matched all 106 simulation
and three effects references. Four streams lacked references.

## Twelfth burndown checkpoint

At `cf1d66929`, the Linux compiler reported **66 distinct unsafe locations
in 44 files**. Batch 12 removed 48 locations, including 15 in screens.
Twenty-six files reached zero. The total is down 550 (89.3%) since
Batch 5. See the [per-file inventory](ee-game-unsafe-by-file.csv).

| Measure | Winit | Batch 11 | Batch 12 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 128 | 80 |
| Distinct compiler locations | 1,366 | 114 | 66 |
| Locations in `screens/` | 1,055 | 20 | 5 |
| Compiler reports | 3,154 | 114 | 66 |
| Global World access sites | 262 | 231 | 231 |

The source census counted 69 blocks, four functions, two implementations
and five other matches. There were 88 `repr(C)` declarations and 2,995
textual unsafe occurrences across the workspace.

### What changed

Game actions and session messages have owned storage. Rendering and
capture use borrowed slices and retained texture maps. The minimap
shares one pixel buffer with replay capture. Civilization purchases
snapshot the budget before reading World tables and check the budget
again before committing. A regression test exercises the lookup.

### Verification of the twelfth batch

Three tests needed corrections. The populated weather fixture expected
a null pointer, the symbol count included a retired global, and the
filename test expected a raw Windows-1252 byte after conversion to UTF-8.
Only tests changed after the live runs.

Linux passed 7,528 tests with eight ignored, strict Clippy, rustfmt,
both release builds, the safety ratchet and classification of 63 callbacks.
Neither binary emitted unsafe diagnostics. Windows cross-Clippy passed
eight crates in both configurations with the Lua override.

Gameplay, AI, LAN, editor and campaign reopen passed. The Batch 11 AI
abort did not recur. Its cause and the Batch 5 LAN failure remain open.
The editor replay matched all 9,358 lines. Seed 2 matched 106 simulation
and three effects digests with references. Four lack references.
Iced passed 70 milestones across 26 forms with 90 clicks. Compared with
Batch 11, 34 of 70 iced and 14 of 26 editor frames were byte identical.
Fifteen of the changed iced frames differed by at most one channel value.

## Eleventh burndown checkpoint

At `5c85d3209`, Linux reported **114 distinct unsafe locations in 70 files**.
Batch 11 removed 27 locations, including 18 in screens. Fourteen files
reached zero. Since Batch 5 the count fell by 502 (81.5%). See the
[per-file inventory](ee-game-unsafe-by-file.csv).

| Measure | Winit | Batch 10 | Batch 11 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 159 | 128 |
| Distinct compiler locations | 1,366 | 141 | 114 |
| Locations in `screens/` | 1,055 | 38 | 20 |
| Compiler reports | 3,154 | 141 | 114 |
| Global World access sites | 262 | 235 | 231 |

The source census counted 110 blocks, 11 functions, two implementations
and five other matches. There were 97 `repr(C)` declarations and 3,062
textual unsafe occurrences across the workspace.

### What changed

- Typed message fields replace generic unaligned reads and writes. Byte
  tests cover the network selection and list messages.
- Session and physics locks retain their owners. The editor startup queue
  preserves insertion order. Game actions, area effects and campaign
  files use owned records. The unused WON network stub is gone.
- The renderer publishes font metrics. Persistent constructors use a
  typed registry.

### Verification of the eleventh batch

The first live runs caught nested World access when an upgrade was
priced while editing a player. The game now reads the category rates
before the edit. A test covers repeat purchases and insufficient points.
The gameplay tour, editor play, campaign save and reopen, and LAN match
passed after the fix. The editor replay matched all 9,358 lines. Seed 2
matched all 106 simulation and three effects digests with references.
Four streams still lack references.

**Open issue.** The combined gameplay command failed when the AI match
aborted with `corrupted size vs. prev_size` after the first build order.
Six standalone repetitions of that seed and setup passed, including one
in the original slot. A Batch 10 control also passed. The cause remains
unknown, as does any connection to the Batch 5 LAN crash.

Linux passed 7,504 tests with eight ignored, strict Clippy, rustfmt,
both release builds, the safety ratchet and classification of all 63
callbacks. Neither binary emitted unsafe diagnostics. Windows cross-Clippy
passed all targets in eight crates in both configurations with the Lua
override. Native Windows CI runs separately.

Iced passed 70 milestones across 26 forms with 90 clicks. Against Batch
10, 44 of 70 iced and 14 of 26 final editor frames matched byte for byte.
Ten of the remaining iced frames differed by at most one channel value.
The largest difference was 6,174 pixels in the HUD training queue.

## Tenth burndown checkpoint

At `eddaf7326`, Linux reported **141 distinct unsafe locations in 84 files**.
Batch 10 removed 55 locations, including 30 in screens. Fifteen files reached
zero. The total is down 1,225 (89.7%) since winit and 475 (77.1%) since
Batch 5. See the [per-file inventory](ee-game-unsafe-by-file.csv).

| Measure | Winit | Batch 9 | Batch 10 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 212 | 159 |
| Distinct compiler locations | 1,366 | 196 | 141 |
| Locations in `screens/` | 1,055 | 68 | 38 |
| Compiler reports | 3,154 | 196 | 141 |
| Global World access sites | 262 | 240 | 235 |

The source census counted 137 blocks, 15 functions, two implementations
and five other matches. There were 106 `repr(C)` declarations and 3,168
textual unsafe occurrences across the workspace.

### What changed

- Server and client locks have shared owners. The registry releases its
  mutex before waiting for a session lock. WON workers retain the core
  during callbacks and shutdown. Mouse state is published atomically.
- Technology, area effect and calamity records decode from fixed buffers.
  Nonzero flag bytes become true. Script files and volcano mesh buffers
  use typed reads and slices. The generic mutable slice helper is gone.
- The diagnostic `raw` and `rawu` lines encode initialized fields. Their
  offsets changed. This avoids reading padding from live Rust objects.
  POSIX fault reporting still allocates while resolving stack frames.

### Verification of the tenth batch

The first editor replay missed the scripted quick save. The script set
the filename but skipped the write flag. Both paths now use the same
constructor. The replay matched all 9,358 lines after the fix. Live editor
play, return, campaign save and reopen passed again. Seed 2 matched all
106 simulation and three effects digests with references. Four streams
lack references.

Linux passed 7,482 tests with eight ignored, strict Clippy, rustfmt, both
release builds, the safety ratchet and classification of 66 callbacks.
Two symbol tests now check that the retired globals are absent. The
stderr and backtrace tests passed when run with a stable test executable.
Neither binary emitted unsafe diagnostics. Windows cross-Clippy passed
all targets for eight crates in both configurations with the Lua override.
Native Windows CI remains separate.

The gameplay tour, AI and LAN matches and iced tour ran before the
scripted-save fix. The intermittent Batch 5 LAN crash remains open.
Iced passed 70 milestones across 26 forms with 90 clicks. Against Batch 9,
43 of 70 iced frames and 15 of 26 final editor frames matched byte for
byte. Ten more iced frames differed by at most one intensity level.
Other differences still need visual review.

## Ninth burndown checkpoint

At `5447f21cb`, Linux reported **196 distinct unsafe locations in 99 files**.
This batch removed 60 locations, including 35 in screens. Another 18 files
reached zero. The reduction since winit is 1,170 locations (85.7%).
See the [per-file inventory](ee-game-unsafe-by-file.csv).

| Measure | Winit | Batch 8 | Batch 9 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 280 | 212 |
| Distinct compiler locations | 1,366 | 256 | 196 |
| Locations in `screens/` | 1,055 | 103 | 68 |
| Compiler reports | 3,154 | 281 | 196 |
| Global World access sites | 262 | 241 | 240 |

The source census counted 177 blocks, 25 functions, five implementations
and five other matches. There were 110 `repr(C)` declarations and
3,292 textual unsafe occurrences across the workspace.

### What changed

- HUD controls and command groups reject stale keys after replacement.
  The music worker owns playback state and releases failed samples before
  retrying. Camera commands and lobby answers carry typed values.
- Network transfers own their bytes and borrow file buffers. Session
  messages copy checked fields. Simulation scratch lists use generation
  checks so late writes cannot alter a replacement list.
- The loopback test retries occupied or restricted port pairs and reports
  the native error. Batch 6 reported a generic failure, so port contention
  remains a hypothesis. Batches 7 and 8 passed CI before this test change.

### Verification of the ninth batch

Linux passed 7,455 tests with eight ignored, strict Clippy, formatting,
the source ratchet, and classification of 69 callbacks. Neither binary
reported unsafe locations. Windows cross-Clippy passed for seven crates
in both configurations with the Lua override. Native Windows CI is pending.

The editor replay matched 9,358 lines. Seed 2 matched all 106 simulation
and three effects digests with references. Four streams lack references.
The live editor, campaign reopen, gameplay, AI and LAN checks passed.
The intermittent Batch 5 LAN crash remains unresolved. The iced tour
passed 70 milestones across 26 forms with 90 clicks. Compared with Batch 8,
13 of 26 editor frames and 44 of 70 iced frames matched byte for byte.
Nine more iced frames differed by at most one intensity level. Other
frame differences still need visual review.

## Eighth burndown checkpoint

At `95099ab12`, the compiler reported **256 distinct unsafe locations
in 117 files** on Linux. Batch 8 removed 105 locations, including 59
in screens. Another 23 files reached zero. This brings the reduction
since winit to 1,110 locations (81.3%). See the [per-file inventory](ee-game-unsafe-by-file.csv).

| Measure | Winit | Batch 7 | Batch 8 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 395 | 280 |
| Distinct compiler locations | 1,366 | 361 | 256 |
| Locations in `screens/` | 1,055 | 162 | 103 |
| Compiler reports | 3,154 | 389 | 281 |
| Global World access sites | 262 | 243 | 241 |

The source census counted 227 blocks, 43 functions, five implementations
and five other matches. There were 117 `repr(C)` declarations and
3,415 textual unsafe occurrences across the workspace.

### What changed

- Game and editor queues retain events until delivery or shutdown.
  Callbacks run after unlocking. Editor simulation commands own their
  inputs and use individual result channels for cancellation and timeouts.
- Map capture owns its pixels and transform. Save callbacks borrow the
  chunk being processed. Server and client allocation, lobby snapshots,
  player slots, audio records and dialog queues now have typed owners.
- The civilization screens reached zero. Game options, save headers and
  render records use typed defaults. Simulation dumps use buffered Rust
  writers. Raw unit dumps and unchecked memory helpers still need review.

### Verification of the eighth batch

Linux passed 7,422 tests with eight ignored, strict Clippy, formatting,
both release builds, the safety ratchet and classification of 81 callbacks.
Neither executable emitted unsafe diagnostics. Windows cross-Clippy
passed for the seven checked crates in both configurations with the Lua
override. Windows runtime verification is separate. The Batch 6 Windows
TCP loopback failure remains under investigation.

The editor replay matched all 9,358 lines. All 106 simulation and three
effects digests with references matched for seed 2. Four streams lack
references. Live editor play and return, campaign save and reopen, gameplay,
AI and LAN checks passed. The intermittent Batch 5 LAN crash remains open.
The iced tour passed 70 milestones across 26 forms with 90 clicks.
Against Batch 7, 15 of 26 editor frames and 44 of 70 iced frames matched
byte for byte. Six more iced frames differed by at most one intensity
level. The remaining frames have differences and need visual review.

## Seventh burndown checkpoint

At `fed342dee`, the Linux compiler reports **361 distinct unsafe locations
in 140 files**. Batch 7 removed 118 locations, including 90 in screens.
Eight more files reached zero. The total has fallen by 1,005 locations
(73.6%) since winit. The [per-file inventory](ee-game-unsafe-by-file.csv)
shows where one macro expansion yields multiple diagnostics.

| Measure | Winit | Batch 6 | Batch 7 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 512 | 395 |
| Distinct compiler locations | 1,366 | 479 | 361 |
| Locations in `screens/` | 1,055 | 252 | 162 |
| Compiler reports | 3,154 | 508 | 389 |
| Global World access sites | 262 | 245 | 243 |

The source census found 302 blocks, 83 functions, five implementations
and five other matches in `ee_game`. The number of `repr(C)` declarations
fell from 132 to 127. The workspace had 3,539 textual occurrences.

### What changed

- The picker owns its entries. The renderer passes the active entry to
  the pixel-size callback, preserving the temporary hit-test scale
  without creating an overlapping mutable reference. Editor lasso
  selections pass a rectangle by value and return their own list of IDs.
- Placement tools remain alive while their group is retained. The final
  group release removes the tools outside the group lock. Localization
  dialogs own their filenames through retries and cancellation.
- Campaign selection and progress, temporary file archives, physics
  queues and player capture lists use owned values or slices.
  Graphic effects remain registered after table unload until the last
  unit or running effect releases its reference.

### Remaining work

The largest files are `gamecpp/mod.rs` (11 locations), `rts/ge_direct.rs`
and `screens/uit_direct.rs` (10 each). The generic memory helpers in
`gamecpp/mod.rs` still depend on callers for validity. Callback lifetimes
and pending UI and simulation events remain priorities.

### Verification of the seventh batch

Linux passed 7,391 tests with eight ignored, strict Clippy and rustfmt. The first run caught an
obsolete assertion about the map-size setter. The revised test checks
the entire sequence including both dimensions and options teardown.
Both Linux release builds, the source ratchet and classification of 87
callbacks passed. Neither executable reported unsafe sites. Windows
cross-Clippy passed in both configurations for `ee_game`, `ee_render`,
`ee_net`, `ee_base`, `ee_sim` and `ee_won_lobby` with the Lua override.

The Windows GPU stress test now waits for progress on each outstanding
submission. The old idle check could continue after one timeout for
the entire queue. The peak limits and final resource assertions are
unchanged. A Windows runner still needs to confirm the failure is fixed.

The editor replay matched all 9,358 lines. Seed 2 matched all 106
simulation and three effects digests with references. Four streams lack
references. The live editor, campaign reopen, gameplay tour, AI match
and LAN match passed. The intermittent Batch 5 LAN crash remains open.
The iced tour completed 70 milestones across 26 forms with 90 clicks.
Compared with Batch 6, 15 of 26 live editor frames and 44 of 70 iced
frames matched byte for byte. Ten more iced frames differed by at most
one per channel. Map and HUD captures still vary.

## Sixth burndown checkpoint

At `42147571e`, the Linux compiler reports **479 distinct unsafe locations
in 148 files**. That is 137 fewer locations than Batch 5 and 887 fewer
(64.9%) than the winit baseline. Of those 137 reductions, 117 were in
screens. Another 23 files reached zero. The [per-file inventory](ee-game-unsafe-by-file.csv)
tracks repeated macro diagnostics separately.

| Measure | Winit | Batch 5 | Batch 6 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 661 | 512 |
| Distinct compiler locations | 1,366 | 616 | 479 |
| Locations in `screens/` | 1,055 | 369 | 252 |
| Compiler reports | 3,154 | 651 | 508 |
| Global World access sites | 262 | 245 | 245 |

The source census counted 393 blocks, 109 functions, five implementations
and five other matches. The number of `repr(C)` declarations fell from
142 to 132. The workspace has 3,685 textual occurrences.

### What changed

- Client and server input paths carry the received byte count into
  record decoding, including nested engine inputs. Truncated messages
  stop at the available data. An unknown input still ends the input list
  after the valid prefix, as required by the captured games.
- The main form owns its group. The status field uses shared storage,
  and five HUD actions own their initial references until replacement or
  teardown. Chat posts own their text while crossing threads.
- Graphics captures use request IDs and completion events. Physics and
  minimap event slots own their events. Temporary WON values have
  explicit lifetimes.
- The editor passes typed trigger text, unit IDs and terrain results.
  Mouse picking now reserves a full three-dimensional point where it
  previously supplied space for only two integers.

### Remaining work

The largest screen files are `ui15a_direct.rs` (17 sites) and
`uit_direct.rs` (14 sites, 40 diagnostics). The render picker still
shares raw entry storage with callbacks. Generic record accessors and
manual reference counts also require callers to uphold lifetime and
layout invariants that the compiler cannot check.

### Verification of the sixth batch

Linux passed 7,369 workspace tests with eight ignored, strict Clippy,
formatting, the source ratchet and classification of 90 callbacks.
Both release configurations built. Neither executable reported unsafe
locations. The 87 focused network and codec tests included truncated
inputs across all 28 engine layouts. Windows cross-Clippy passed both
configurations for `ee_game`, `ee_net`, `ee_base` and `ee_sim` with the
Lua override. The previous Windows CI run failed the GPU resource test
with one frame of bind groups outstanding. Windows runtime verification
is pending.

The editor replay matched 9,358 lines. The live editor returned from a
test game and saved and reopened a two-scenario campaign. The tour, AI
match and LAN match passed. The earlier intermittent LAN joiner crash
remains unexplained.

The final library rerun passed 2,093 tests with three ignored, one more
test than the earlier workspace run. Seed 2 matched 106 simulation and
three effects digests. Four streams have no reference. The iced tour
covered 70 milestones across 26 forms with 90 clicks. Compared with
Batch 5, 15 of 26 editor frames and 33 of 70 iced frames matched byte
for byte. Another 15 iced frames differed by at most one per channel.
Larger differences included game views, chat and map content. These live
comparisons do not establish pixel parity.

## Fifth burndown checkpoint

At `14dcc1590`, Linux reports **616 distinct unsafe locations in 171 files**.
This removes 165 locations since Batch 4 and 750 (54.9%) since winit.
Screens account for 128 of the reductions and 369 of the remaining sites.
Seven files reached zero sites. The [per-file inventory](ee-game-unsafe-by-file.csv)
separates macro diagnostics from the source locations that produced them.

| Measure | Winit | Batch 4 | Batch 5 |
|---|---:|---:|---:|
| Textual occurrences | 1,425 | 826 | 661 |
| Distinct compiler locations | 1,366 | 781 | 616 |
| Locations in `screens/` | 1,055 | 497 | 369 |
| Compiler reports | 3,154 | 816 | 651 |
| Global World access sites | 262 | 245 | 245 |

Of the 616 locations, 114 are in `gamecpp/`, 55 in top-level modules,
24 in `rts/`, 22 in `sim_driver/`, 14 each in `lle/` and `app/`, three
in `fixture/` and one in `tech_tree/`, in addition to the 369 in `screens/`.
The workspace census counts 3,834 textual occurrences. Within
`ee_game`, it finds 506 blocks, 145 functions, five implementations and
five other matches. The number of `repr(C)` declarations fell from 147 to 142.

### Ownership changes

- Main form, status box and cursor dispatch now borrow the caller's typed
  record. Button help owns its text and wall preview receives a slice of
  tiles. The UI manager owns its player names through startup.
- Engine and game messages own their variable data. The codec borrows
  fields during export. Nested inputs keep their encoded buffers until
  encoding finishes. Physics reads fixed fields through checked slices.
  The transfer copy checks the block capacity before writing.
- The editor passes text, transformations, tab indices and trigger results
  through typed arguments. Terrain records own the ordered list of
  ambient unit classes. The music thread retains its tracks across
  database teardown and releases old tracks after a transition.
- Graphics requests retain the registered worker while posting and use
  atomic acknowledgements. Physics tick completion can no longer wrap
  the counter when the UI clears the pending ticks. A typed hook replaces
  the simulation driver's global function address.
- Area effects and their templates retain stable addresses. Three sites
  in `area_effect_store.rs` perform lookups and reclamation under the
  ownership rules of the two tables. Final release runs nested destructors
  outside the lock. The editor's direct form adapter gained one site.

### Remaining work

`ui15a_direct.rs` has 30 sites. `uit_direct.rs` has 15 sites and produces
45 diagnostics. The next targets are the live unit and form pointers
behind these calls, including the status field reached through `mBox`.
The typed call record only covers the lifetime of the dispatch itself.
Legacy message handles also still require a live object of the right
type. The receive path takes a pointer without a byte count, so the new
field bounds do not establish the length of incoming data.

### Verification of the fifth batch

Two compiler runs agreed on all per-file counts. Neither executable
reported an unsafe location. Both Linux release profiles built. The
workspace passed 7,351 tests with eight ignored, strict Clippy,
formatting, the source ratchet and classification of all 91 callbacks.
Windows cross-Clippy passed both configurations for `ee_game`, `ee_data`
and `ee_net` with the Lua link override. Windows runtime behavior was
not tested.

The codec tests round-tripped all 28 engine layouts, including nested
inputs, plus a game selection message. The legacy symbol inventory
now checks that the raw physics hook is gone. The editor test checks
three progress updates followed by an explicit empty update.
A prior CI failure in the nonblocking TCP test reproduced once in 500
attempts. The test now waits for a fresh event after a would-block result
within its original two-second deadline. It passed 3,000 focused repeats.

The editor replay matched 9,358 lines. The live editor returned from a
test game, then saved and reopened a two-scenario campaign. Three extra
focused play-to-editor runs passed. The iced tour completed 70 milestones,
26 forms and 90 clicks. Seed 2 matched 106 simulation and three effects
digests. Four streams have no reference.

Compared with Batch 4, 15 of 26 live editor frames and 33 of 70 iced
frames matched byte for byte. In 19 more iced frames the largest channel
difference was one. The remaining differences include HUD and map
content, two editor tab highlights and a small region near the top left
in menu captures. These live comparisons do not establish pixel parity.

The first LAN joiner exited with SIGSEGV after the HUD appeared and
before its game log opened. The host had entered the match. The same
Linux test executable then passed three standalone 60-second matches
and four shorter launch checks. Four runs used GDB and three ran
directly. The shorter checks used the original 1280×1024 virtual display.
A full rerun of the gameplay tour, AI match and LAN gate also passed.
The host reached physics tick 2,651 and the joiner reached 2,660.
No repeat produced a crash backtrace. The cause remains open.

## Fourth burndown checkpoint

At `3a7a16425`, Linux reports **781 distinct unsafe locations in 177 files**.
That removes 180 sites since Batch 3 and 585 (42.8%) since winit.
Of the remaining sites, 497 (63.6%) are in `screens/`.
The [per-file CSV](ee-game-unsafe-by-file.csv) records locations and
diagnostic counts separately.

| Measure | Winit | Burndown 2 | Burndown 3 | Burndown 4 |
|---|---:|---:|---:|---:|
| Textual occurrences | 1,425 | 1,199 | 1,008 | 826 |
| Distinct compiler locations | 1,366 | 1,143 | 961 | 781 |
| Locations in `screens/` | 1,055 | 838 | 659 | 497 |
| Compiler reports | 3,154 | 1,174 | 991 | 816 |
| Global World access sites | 262 | 262 | 245 | 245 |

The workspace source census counts 3,999 unsafe occurrences. The
`ee_game` share includes 651 blocks, 165 unsafe functions, five unsafe
implementations and five other textual matches. The source census counts
the word `unsafe` even in comments.
Ten more files reached zero compiler sites. Three save-dialog callbacks
left the C ABI, bringing the workspace total to 91.

### Ownership changes

- The trigger tab owns the trigger, condition, effect, object and area
  pages. The replay driver reads the selection and its validity together.
  The object page releases its selection actions on drop. An ID list
  returns copies so a callback can rebuild the list during dispatch.
- A pending save holds either a scenario action or a game message.
  Cancellation and replacement release the matching payload. Submission
  moves the reference to the correct queue, including across a server
  shutdown. Borrowed sends retain the original reference-counting path.
- The civilization editor keeps choices and balance together. Callbacks
  retain their owner if a dialog closes during a read. The editor uses the
  actual civilization field instead of an obsolete byte offset.
- Graphic records keep stable addresses for media consumers. The owner
  retains the typed part lists and refreshes the exported pointer ranges.
  The mouse owner holds its frame and synchronization objects.

### Remaining work

`screens/ui15a_direct.rs` is the largest file at 47 sites. Some reductions
consolidate access to live records. In particular, `hud_direct.rs` gained
three sites and the macros in `uit_direct.rs` produced seven additional
diagnostics at the same locations. Null and alignment checks cannot prove
that an address still refers to a live object or that access is exclusive.
The next priority is passing borrowed form, status-box and cursor records
from their dispatchers through the entire call. Other risks include
input buffer lifetimes in `lle/netrecord.rs` and native media consumers
retaining a view after the corresponding owner has been released.

### Verification of the fourth batch

An independent build reproduced every per-file compiler count. The
two executables produced no unsafe diagnostics. Both Linux release
profiles built. The workspace passed 7,331 tests with eight ignored.
Strict Clippy, formatting, the source ratchet and the callback inventory
all passed. Windows
cross-Clippy passed for `ee_game` and `ee_net` in both configurations
with the Lua link override. No Windows runtime tests were run.

The editor replay matched all 9,358 lines. The live editor returned from
a test game and saved and reopened a campaign. The iced tour passed
70 milestones across 26 forms and 90 clicks. The gameplay and AI tests
passed, and both LAN peers reached tick 2,665. Seed 2 matched 106
simulation and three effects digests. Four streams lack reference data.

Comparing the two live runs, 44 of 70 iced frames and 15 of 26 editor
frames matched byte for byte. The other frames include the changing
map, gameplay and menu captures. The same named frames varied between
Batches 2 and 3. These observations do not establish full visual parity.

## Third burndown checkpoint

At `6325432fe`, Linux reports **961 distinct unsafe locations in 187 files**.
This removes 182 locations from the previous checkpoint and 405 (29.6%)
since winit. The [per-file inventory](ee-game-unsafe-by-file.csv) counts
each source location once, even if a macro produces multiple reports.

| Measure | Burndown 2 | Burndown 3 |
|---|---:|---:|
| Textual occurrences | 1,199 | 1,008 |
| Distinct compiler locations | 1,143 | 961 |
| Locations in `screens/` | 838 | 659 |
| Compiler reports | 1,174 | 991 |
| Global World access sites | 262 | 245 |

The shared scratch allocator let callers choose a different type for
the same slot. File specs, wide strings, lobby options, civilization
state and WON info now have separate typed storage. The UI thread keeps
pick results in cells. Campaign lists use owned vectors. Four files
reached zero compiler locations in this batch, all under `screens/`.

- `civ_file_calls.rs`
- `game_actions.rs`
- `scratch.rs`
- `uit_pick.rs`

UI message producers now retain a shared owner through posting. Action
callbacks borrow their records, and the HUD owns its polling timer. The
editor paint path now gets the action fields after the reference-counted
header. Remaining raw handles still require live objects on the correct
thread. An atomic handle alone cannot keep its pointee alive.

### Return to Editor

Two live editor runs failed at `RTSUnit.cpp:119` despite a matching editor
replay. A debugger trace showed the physics thread running the loaded
game's unit-order fixup while the UI was reacquiring the world lock
after waiting for preloading. The old world's active lists were still
installed. Dropping a list reference could free a valid replacement unit.

Both return commands already post a stop request. The UI now waits for
the physics thread's atomic timer flag before locking the world and
loading the scenario. The ordering test simulates a tick still in
flight and checks that a fresh editor entry skips the wait.

### Verification of the third batch

Linux passed 7,314 workspace tests with eight ignored, strict Clippy,
formatting, both release builds, the unsafe ratchet and the callback
inventory. The editor exercise and three focused return runs passed.
After simplifying the request dispatcher, a fresh release build passed
the return test again. No verification assertion was disabled.

The campaign editor saved and reopened two scenarios. The iced tour
passed 90 clicks across 26 forms. Gameplay, AI and LAN tests passed.
Editor replay matched 9,358 lines, and seed 2 matched 106 simulation
digests and three effects digests. Four streams lack references. Windows
cross-Clippy passed both profiles using the Lua link override. Windows
execution remains unverified.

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
