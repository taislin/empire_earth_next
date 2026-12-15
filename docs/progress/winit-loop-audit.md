# E1 loop and blocking-wait audit

[Modernization E1](../MODERNIZATION_PLAN.md) calls for winit on the platform thread, ordered input, independent simulation ticks and a headless runner. This source audit uses `5742bf92f` as the pre-cutover reference. The handoff review covers the integration through `689ca251b`, including `run_aoc` in `375a73a4e`, redraws in `dd252ce85` and window state in `c1ae2ec0a`. Paths start at `crates/ee_game/src` unless a different crate is named. This is a source review. The check list at the end is still a runtime gate.

**Keep the existing physics owner.** The thread that calls `entry::run` coordinates the game UI. Starting a second fixed-step loop there would compete with the physics thread. The safe first cut moves that coordinator, including startup and teardown, to one long-lived worker. The platform thread services native events and requests. Each worker must still be able to make progress when redraws stop.

The integrated `run_aoc` now routes desktop startup through `plat_winit::run`. The first resume takes the startup closure, spawns the game worker with a 16 MiB stack and forwards its result as `UserEvent::Finished`. The event owner runs native commands and input callbacks. The remaining audit issues are synchronous barriers, failure handling and test-clock isolation.

## Ownership and ordering

| Owner | Work that must remain together |
| --- | --- |
| Platform main thread | `ee_base/src/plat_winit/mod.rs` owns the event loop, window, OS callbacks and platform commands. Start the game once on resume. Queue input values and wake the game. A redraw requests a frame. Keep callbacks independent of world locks, the game queue and worker joins. |
| Game worker | `lib.rs` → `gamecpp/entry.rs::run` → `screens/ui_game.rs::run`. Initialize the platform bridge, COM where used, floating point mode, TS, the game and fixtures on this worker. Register the pump here. Dispatch UI work, then perform game shutdown, COM cleanup and bridge shutdown here. Report the exit code before joining the worker. |
| Physics thread | `rts/physics.rs::main_loop` processes messages, waits for the timer and owns tick debt. `physics.rs::tick` consumes communication credits and changes game time under the world write lock. |
| Graphics and pointer workers | `rts/graphics.rs::main_pass` handles posted work even when a frame is suppressed. Preserve pause, capture, resource, queue and quit acknowledgements. `rts/mouse_pointer.rs` separately acknowledges pointer changes. Keep rendering and iced runtime destruction on the same owner. |
| Loaders and drivers | `preload.rs`, `screens/editor_selt.rs`, `fixture/poll.rs` and `sim_driver/driver.rs` perform independent work. Their queues, barriers and completion signals must survive a hidden window, an inactive timer and headless execution. |

### Message pump

* `gamecpp/startup.rs` calls `ee_ts_system_initialize`. The scheduler in `ee_base/src/ts/mod.rs` records the calling thread. `gamecpp/window_pump.rs::install` binds the pump to a thread ID. `iced_ui::pump_begin` rejects a different thread. Keep all three on the game worker.
* `EeTsThread::receive` is a nonblocking probe. It takes a posted message first. Only an empty posted queue can pump one platform event, and only on the registered thread. It also accounts for queued IDs and quit/user messages. Preserve this order when draining the input FIFO. An OS wake alone is not a gameplay action.
* `screens/ui_game.rs::run` collects a batch under the message lock, sleeps 1 ms after each successful receive, releases the lock, handles the batch, updates the interface and free camera, then sleeps 1 ms or 20 ms when `gPlatSimRun` is set. The pump releases and restores the current recursive message-lock depth around UI work. Keep that lock order. Native callbacks must never inline the handler.
* Keep idle passes. The active WON lobby has first refusal and runs its continuation even with no input. Other screens run `pump_begin` before polling. The retired WON window-manager loop has no live `PlatWindowWaitEvent` caller in the baseline. The legacy renderer also calls `ee_ts_dispatch_window_events` from `ee_render/src/dx7/{scrobj,surfobj}.rs`. Audit these reentry points when changing window creation. Only the game owner may drain game events.
* `plat_winit::on_main` sends a command and waits for a reply. Its owner-thread check prevents self-wait. While the game is stopping, keep serving pending commands until the worker reports completion. Handle failed sends, a closed reply channel and startup failure. Joining from a close callback can strand a worker waiting for a platform reply.

### Tick and clock boundaries

The live branch in `rts/physics.rs::main_loop` derives debt from elapsed time and `mTimerInterval`, restarts a stalled timer after a 3000 ms wait, accounts for network catch-up and runs at most two ticks per timer wake. It checks fixture halt between ticks and signals render work. In `physics.rs`, `drain_input` obtains `mTicksToProcess` from server tick messages. At zero credit the tick can service load/save requests. Game time advances by `mTickTime` only when a credit is consumed. A redraw, resize or input event must never mint a credit.

EE-SIM runs the other branch of the same physics loop. After the start gate it requires `gPlatSimRun`, the physics record and a server. It advances communications, drains the resulting physics ticks with message checks between them, invokes the dump hook per tick and calls `gPlatSimAfterTick` at the end of the communications batch under the world lock. `sim_driver/ffi.rs` advances the simulated audio clock there. Preserve these boundaries for checksum, dump and sound determinism.

## Wait inventory and migration decisions

The synchronous waits below belong off the winit thread. A dedicated worker may retain a barrier while its producer remains independently runnable. If both ends move to one executor, split the request from completion and resume the operation on acknowledgement. Do not recursively dispatch native events to break a wait.

| Path | Existing dependency and E1 decision |
| --- | --- |
| Modal answers | `screens/dialog_inputs_ffi.rs` requests an iced modal and posts the owned answer as UI message `0x417`. Preserve callback ownership, including cleanup on failed post. No local answer loop is needed. Native `PlatMessageShow` is separate. The desktop handler in `ee_base/src/plat_winit/services.rs` synchronously calls `dialog.show()` on the window owner and can block that owner. Keep them out of gameplay paths, retain simulation stderr handling and a fallback when the platform owner has exited. |
| Startup and loading | `gamecpp/start_screen.rs` waits for the Windows splash to paint or its thread to finish, then joins on stop. `preload.rs` waits for thread creation and queue barriers. `load_game` also waits for a graphics message fence via `gamecpp/render_to.rs`. Keep status updates independently presentable and service graphics messages even without a drawable surface. |
| World and preload locks | `ee_preload_wait_for_queue` drops a held world write lock when there are no nested reads, posts the barrier, waits and clears its event, then restores the write lock. The loader can need that same lock. Preserve this handoff and the media serialization in `preload_media.rs`. Never wait for a loader while holding a lock it must acquire. |
| Saved games | `screens/ui_game.rs::{load_saved_game,stop_physics}` post stop and poll the timer flag. `gamecpp/persist_save.rs` sleeps 642 ms after muting, drains preload work during reload and in the non-quiet server load path waits indefinitely on `mRenderNow` after posting the main form. Keep the simulation signal independent of presentation. A future asynchronous path needs distinct stopped, loaded and resumed states. |
| Graphics transitions | `gamecpp/{startup,message,server}.rs`, `screens/{ui_calls,ui_thread,ui_objects_ffi}.rs` and `rts/graphics.rs` poll pause/resume, timer or pointer flags, often every 1 ms. Resize, display changes and surface restoration also hide the pointer and wait. Preserve acknowledgement before resource replacement. `screens/ui15a_direct.rs::uim_capture_wait` waits indefinitely for capture completion. Complete or cancel pending captures on teardown. |
| Scenario editor | `screens/editor_seax.rs` posts pause, releases world write then UI copy, waits for graphics paused, then reacquires UI copy then world write. `editor_selt.rs::main` receives load messages and sleeps 1 ms. `editor_selt_direct.rs` waits for thread creation and, on a successful barrier post, queue completion. Ordinary messages are asynchronous. Keep editor load and test-scenario transitions separate from presentation. |
| Delayed UI actions | `screens/scenario_screens.rs` sleeps 500 ms on briefing close. `screens/game_actions_host.rs` sleeps 7000 ms on reconnect. Convert these to cancellable game-clock deadlines if the coordinator must remain responsive during them. `ui_game::leave_map_to` repeatedly pops until the main form returns. Preserve synchronous stack progress or resume after each asynchronous pop. |
| Shutdown | `gamecpp/startup.rs::ee_gamecpp_startup_quit_thread` posts quit then waits indefinitely for completion. Physics must drain before its record is cleared. Graphics and `gamecpp/music_io.rs` also have completion barriers. Keep the window and service queues alive until their consumers detach. Failed posts and worker exits need a failure path before any unbounded wait. |

## Thread-local state and test clocks

* `sim_world.rs` stores recursive read counts, write ownership and the render-pass flag in TLS. `ee_base/src/ts/held.rs` tracks held locks per thread. Acquire and release on the same thread. Queue owned values or snapshots, never a borrowed world view, a guard or a scratch pointer.
* `iced_ui/runtime.rs` stores the runtime in thread-local storage. `screens/hud_views.rs`, editor hosts, `gamecpp/game_actions_cpp_host.rs` and scenario hosts also have thread-local views or scratch buffers. Keep each synchronous callback chain together. The main thread can request a frame without creating a second iced runtime.
* Preserve game-thread locale, COM pairing, FPU precision and checks. Physics establishes its own 53-bit precision and the graphics pass checks its own 24-bit setting. POSIX `plat_sys/thread_posix.rs` registers a caller not created by TS through its current-thread record. Verify registration, shutdown and sufficient worker stack on each platform.
* The desktop harness translates `--time-factor` into `EE_TEST_TIME_FACTOR`. With `EE_TEST_UI`, `fixture/poll.rs::configure` sets `PlatSimSetTimeFactor` before startup. This scale is **process-wide**. It affects platform time, sleep and finite platform waits, including game workers. Zero and infinite waits retain their semantics. Keep native event-loop pacing, fixture I/O deadlines and driver watchdogs on real monotonic time. Sample game time when the worker consumes input. Scaling winit's deadlines would double-apply acceleration.
* The fixture poller currently reads state and executes commands under UI synchronization. It waits outside the copy lock for two further iced pump completions with a real two-second timeout. Pointer holds, editor steps and other helper work can run on additional threads. Keep file I/O off the platform owner. Route mutations in sequence to the game owner, acknowledge after application, and preserve the pump fence. A frame request asks for the next presented frame. `fixture/scene.rs` separately holds physics at a tick or the loader at Start/Loaded. Releasing a hold must remain possible while its target is stopped.
* `sim_driver/sed_run.rs` posts editor steps, advances a scripted clock by 1000 ms per step, installs `ee_base::time::ee_time_pin` on the UI action thread under the copy and world write locks, then clears it after the marker and UI-end rounds. The marker reposts three times before the UI end event so work enqueued by earlier actions runs first. The driver waits on a condition variable for up to 60 real seconds. This pin is thread-local. Moving only the marker or only the action to another thread loses that guarantee.

## Headless acceptance gate

1. Branch before creating any winit event loop. Preserve `run_sim`, POSIX `ee-aoc --sim` and the `ee-sim*` basename route in `gamecpp/posix_main.rs`. On POSIX, `sim_main` can return the continue sentinel and enter the ordinary game startup. On Windows it calls `entry::run` itself. Preserve argument stripping, early errors, batch mode and `ee_sim_driver_game_ended`.
2. Keep the shared startup path operational without a display, window proxy or native event. Supply the virtual 1728 × 1084 display and client state, avoid native input, clipboard, splash and surface requirements, and keep driver, UI queue and worker acknowledgements running. The baseline Linux `SDL_VIDEO_DRIVER=dummy` setting cannot make a winit event loop headless. The `plat_winit/window.rs` simulation branch instead uses `plat_core::sim::sim_display_size()`. The old renderer can still initialize a GPU adapter even without presentation. Verify the offscreen path separately from a null-device fixture run.
3. With display variables unset, compare seeded EE-SIM runs through both POSIX entry routes, including save reload, a multi-game batch, tick dumps and the scripted editor digest. Compare against the same data, options and seed before the cutover. Exercise invalid arguments and early exit without an event loop.
4. For desktop Linux, run idle menus, modal accept/cancel, loading holds, pause/resume, save/reload, editor test and return, fixture halt/release, capture and close during transitions at normal and accelerated time. Check command order and watchdogs when minimized and during resize. Verify Windows splash, COM and shutdown, and macOS main-thread window creation and live resize separately.

## Desktop implementation

The event loop starts once on the main thread in `ee_base::plat_winit::run`.
On resume it starts the game coordinator and records its exit code on a
winit user event. A platform request carries a reply channel. Main-thread
callbacks never wait on that channel. The worker finishes before the loop
exits, so window destruction can still run on its owner. Headless entry
points skip the event loop entirely.

The main thread queues the platform input tag and value payload in order.
The game thread supplies the time and window token when it consumes each
event. Its existing idle pass continues to service lobby, fixture and iced
work. Physics keeps its fixed tick and communications credit rules.
`RedrawRequested` sets a pending flag. The graphics thread takes a fresh
snapshot and presents it when ready. Requests coalesce. Graphics control
messages, including explicit offscreen captures, remain serviceable while
normal presentation is paused.

SDL3 and its build dependencies were removed. The window publishes sizes
and native handles to the renderer. AppKit surface creation is dispatched
to the main thread. Desktop services use arboard for the clipboard, open
for URLs and rfd for platform dialogs where the existing Win32 handler
does not take over. The only cursor-position consumer requests client
coordinates. Winit supplies no global pointer query. The fallback uses
the latest client coordinates plus the window origin where available.

### Linux checks

Run the native input test with a test-profile game and a local data tree.

```sh
python3 -I tools/harness/window_smoke.py --exe build/game-test/ee-aoc --data build/data-root
```

The test opens a private Xvfb display, moves the pointer via XTest and
measures the in-game cursor from captured frames. The first winit build
doubled motion under an X11 pointer grab. The same motion moved 130 and
97 pixels horizontally and vertically instead of 65 and 48, and a wheel
notch produced two events. Handling paired XInput2 delivery under a grab
and filtering the discrete wheel release restored the baseline. Outside
the client, the X11 fallback relies on paired raw delivery because the
window no longer reports axis boundaries. Retest on other X servers when
upgrading winit. Other backends bypass this workaround.

Bare Xvfb can leave focus at PointerRoot with no manager to deliver a
FocusIn. The keyboard fixture checks the game's process ID and explicitly
focuses its unique window in this case. It leaves an existing explicit
focus alone. Real F3 input then produced pause states 0, 1 and 0. On a
managed Xvfb desktop, JWM verified fullscreen at creation, two enter/leave
cycles, focus, minimize and restore. The X11 window level is reapplied on
show because a window manager can forget it after a hide.

Headless Linux checks with both display variables unset matched 21 lines
of seed 2 checksums between `ee-sim` and `ee-aoc --sim`. The latter also
loaded a save created by the former. A two-game batch completed in one
process. The editor replay matched all 9,358 retained Linux lines.

At `0988b9297`, both normal and test-profile Linux releases built. The
workspace gate passed 7,297 tests with 8 ignored, strict Clippy and
rustfmt. All 20 platform tests also passed with both displays unset.
The native input probe, 120-second gameplay tour, AI match and two-process
LAN game passed. The LAN host reached physics tick 2,662 and the joiner
reached 2,669. Seed 2 matched all 106 available C++ simulation digests
and all three effects digests.
Four streams had no reference. The repository unsafe census passed its
ratchet at 4,598 occurrences. See [the game breakdown](ee-game-unsafe.md)
for the Linux compiler counts.

### Frozen screenshots

The Linux comparison on the initial winit build (`4a127c2c1`, before the
grab correction and IME preview) passed 8/8 tour, 59/70 iced and 32/33 WON
screenshots. The gate remains red. The same 11 editor views and the host
adapter picker exceeded the unchanged limits in the
[Phase 3 comparison](iced-phase3-plan.md#post-deletion-checkpoint-and-e1-handoff).
Both WON runs completed the LAN lobby interactions. The negative tests
for incorrect views also passed. Matching failure lists do not establish
pixel equality.

### IME composition

The SDL and initial winit builds accepted committed text but left the
field unchanged during composition. The iced overlay now draws pending
text at the focused caret, including in the scenario editor's multiline
instructions field. It skips password previews. Only the commit changes
the model. Empty preedit and focus loss clear the preview.

An X11 XIM test in the live game showed all four glyphs of `éété`
during composition and a single insertion on commit. The English build
did not load the Korean fallback face. A separate CPU rendering check
with Noto Sans KR verified distinct glyphs for `가나다`.
Both Linux release profiles built with the IME changes. The native X11
input test passed. After fixing the localization scanner to preserve UTF-8,
the workspace gate passed 7,300 tests with 8 ignored, Clippy and rustfmt.

### Coverage limits

Windows Rust metadata checks covered the game library and binaries in
both profiles. Apple Silicon and Intel macOS checks covered the platform
and renderer. Cross-target game or renderer checks bypassed vendored Lua's
C build. Neither platform was linked and run natively here. Windows
minimize and restore transitions use the native minimized state at resize.
On Wayland, clipboard reads depend on the selection owner responding.
The Linux input checks used X11. Winit reports lock key transitions but
does not provide initial lock states, so the adapter starts with them off.
