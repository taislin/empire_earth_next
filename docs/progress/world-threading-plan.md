# World threading plan (simthread, 2026-12-09, base `c479fcc2e`)

The goal: `ee_sim::World` stops being a global. The game loop in ee_game owns it, and every call path receives
it as `&World` / `&mut World`. This document is the design and the lane plan; the measure is the census's `[world]`
section (`tools/port/unsafe_census.py`, below). Paths are under `crates/` unless they say otherwise.

## 1. Current state

Two globals hold the world today:

- **The Rust `World`** (`ee_sim/src/world/state.rs`). ee_game owns it in `sim_world.rs`: a `static WORLD:
  OnceLock<Mutex<World>>`. A thread-local `HeldGuard` panics on nested access from the same thread. ee_sim reaches
  it through `world::game_hooks::with_world(_mut)` and the registered `world_read` / `world_write` hooks
  (`ee_game/src/lib.rs:298`). Without the hooks (ee_sim's unit tests) the hooks fall back to a thread-local
  `FALLBACK_WORLD`. The Mutex is taken per closure: no frame-wide or tick-wide hold.
- **The legacy `gWorld` record** (`WorldM` in ee_game `gamecpp/global_objects`, `records::g_world()`). ee_sim reads
  it through `WorldView::global(&WorldRead)` (via the `world_address` hook) and unscoped `WorldRead::begin()` /
  `rec::read_token()` tokens; ee_game reads it through `records::world_read()` and raw record pointers. It carries
  `gWorld.mLock`, the TS read-write lock that orders the threads (section 2).

The census (`python -I tools/port/unsafe_census.py`, `[world]`; non-test code, `#[cfg(test)]` items excluded):

| crate | world_hook | world_token | world_wrapped | world_total |
|---|---:|---:|---:|---:|
| ee_sim | 344 | 337 | 1009 | 1690 |
| ee_game | 35 | 68 | 162 | 265 |
| ee_render | 32 | 0 | 2 | 34 |
| **TOTAL** | **411** | **405** | **1173** | **1989** |

- `world_hook`: direct `with_world(`, `with_world_mut(`, `with_world_at(`, `with_world_mut_at(`, `ai_world(`,
  `ai_world_mut(` calls.
- `world_token`: `WorldRead::begin(`, `read_token()`, `WorldView::global(`.
- `world_wrapped`: calls of thin wrappers over those (free fn of 6 lines or fewer, no `self`, a name unique in the
  crate): e.g. `rec::with_unit_mut` (401 callers), `with_units` (86), `with_unit_stats` (37), `cp_world` (18),
  ee_game's `records::world_read` (97). `--world-sites [CRATE]` lists every site with its file and line.

ee_sim per module (world_total): units 1194 (`cu_view.rs` alone 384, `host_fwd.rs` 92, `uc_host_fwd.rs` 72,
`player_native.rs` 46, `uu_cases.rs` 40, `rec.rs` 32), ai 127, cp 95, astar 76, scenario 45, tech 37, app 36,
world 33, combat 21, rmap 12, netmsg 7, formations 7. About 118 ee_sim fn signatures already take `&World` /
`&mut World`.

ee_game: `gamecpp/records.rs` 22 (the shared accessors `with_units`, `with_unit`, `player_handle`, `unit_class`...),
`screens/civ_direct*.rs` 28, `fixture/orders.rs` 13, `tech_tree/objects.rs` 11, `gamecpp/map.rs` 11, the sim driver
8, the rest under 8 per file. Of the 35 direct hooks, 6 are in the sim tick (`physics.rs:835`, `:1428`,
`gameops_direct.rs:2261`, `unit_class_host.rs:586`, `game_log.rs:451`, `player_hosts.rs:246`), 9 in load/setup/save,
12 in the shared accessors, 3 in render (`render_object.rs:1148`, `:1185`, `picker.rs:356`), 1 in the HUD
(`game_actions_cpp_host.rs:310`), 4 are the hook plumbing itself (`lib.rs:298-299`, `sim_world.rs`).

## 2. Thread map

| Thread | Entry | Reaches World | gWorld lock |
|---|---|---|---|
| **Main = UI = window/input** | `ee_game/src/bin/ee_aoc.rs` → `gamecpp/entry.rs:655 run`; `window_pump::install` (`:691`), `EEUserInterface::Run` (`:740`); iced `pump_begin` per window event (`iced_ui/mod.rs:480`) | yes: HUD, screens (`civ_direct`, `tech_direct`, `ae_direct`, `hud_direct`...), picking (`tk_direct.rs:212`, `game_actions_cpp_host.rs:241`), the lobby's rmap generator reads, three AI calls (`uit_globals.rs:81`, `editor_seunx_direct.rs:379/383`, `ui14a_direct.rs:601`) | `UpdateInterface` (`screens/ui_calls.rs:152`) READ; screen actions (`:555`), minimap (`:81`), `:185` WRITE. iced `pump_begin` reads: **no lock** |
| **Physics (the simulation)** | `RTSPhysics::Main`, `rts/physics.rs:611 main_loop` | everything in the tick: units, effects step (`ee_gfx_manager_update`), calamities, **the AI** (`physics.rs:1540` → `ai/next_schedule.rs:55 ee_ai_update`; Lua states are thread-local to it, `ai/lua_host.rs:127`), scenario, game over | WRITE for each tick (`rts/physics.rs:197`, `c.lock`) |
| **Graphics** | `RTSGraphics::Main`, `rts/graphics.rs:405` → a real OS thread (`ee_base ts::create_rust_thread_into`) | pass 0 (FrameStarting): `fill_render_lists`, effect queue fill, picking for the fill, `fill.rs:707/845`, `rfil.rs:505`; **pass 2/3** (RenderScene, FrameDone): `units_lists.rs:191 draw_lists`, every effect draw op through `effect_obj.rs:1731 call_arg` → `current_player` (`:558`) and `facts` → `with_unit` (`:299`) | READ around pass 0 only (lock mode 0, the only mode used: nothing posts 0x502 to graphics). Passes 1-3: **no lock** |
| Data pre-loading | `preload.rs:321` | game setup (`world_start_game`, `clear_g_world`), model load/unload (`ge/modobj.rs:646/972` `with_world_mut` on the collision store) | WRITE around setup (`gamecpp/world.rs:828`, `preload.rs:221`) |
| Editor load (`ScenEdit`) | `screens/editor_selt_direct.rs:92` | yes: unit class table queries, class/tech/terrain media loads (mutating `Player::lists`), ghost placement (`editor_selt_ffi.rs`, `editor_more_direct.rs`) | READ/WRITE (`editor_selt_ffi.rs:170`, `WorldReadGuard`) |
| Sim driver (EE-SIM, test) | `sim_driver/ffi.rs:123` | `WorldView::global`, effects sweep (`effect_sweep.rs`, TEST ONLY) | READ `driver.rs:1351`, `world_ready`; WRITE `:1284` |
| Fixture (test profile) | `fixture/boxsel.rs`, `orders.rs`, `scene.rs` | `WorldView::global`, `camera` | `host::with_read_lock` |
| Music manager | `gamecpp/music_io.rs:161` | yes: `MusicHost::current_epoch` | `with_world_read_lock` |
| Network (`sv_send_thread`, `cl_receive_thread`) | `gamecpp/server.rs`, `session_objs.rs:572/587/620` | yes: pre-game handshake fields, `teams_ffi::count`, `player_present`, `player_send_to_slot` | `with_world_read_lock` |
| Mouse pointer, sound scavenger, audio device, timers/PlatSim, net (lag, playback), TCP plugin, WON reader, start screen, media loader, tokio (LLM) | | no | |

**The draw question: the 3D draw runs on its own thread, concurrently with the tick.** Only pass 0 is
synchronized with the simulation (the gWorld read lock against the tick's write lock). Pass 2 (RenderScene) and
pass 3 (FrameDone) run unlocked while the physics thread may be ticking, and they still read World live: class
facts in `units_lists::draw_lists` and, for every queued effect draw, `call_arg`'s `current_player` and `facts`.
Each read is consistent only per `with_world` closure (the Mutex), not per frame. The effect records themselves
(`QUEUES`, `EeGfxEffectRecord`) are also mutated by the tick's `ee_gfx_manager_update` while pass 2 draws them: a
race outside World.

So "the frame loop lends `&World` to the draw pass" is not possible as is: the frame is not part of the sim loop.

### The recommended read model: the renderer's frame copy under the read lock (pull snapshot)

- One **`WorldCell`** owned by the game loop: the `World` together with the one read-write lock (today's
  `gWorld.mLock` and `sim_world`'s Mutex become one lock). The physics thread takes the write guard for a tick and
  passes `&mut World` down. Readers take the read guard and pass `&World` down.
- **Graphics:** pass 0 holds the read guard and gets `&World`. It copies everything the frame needs into the
  render lists and the frame snapshot (`ro_views` `Snapshot`), which it already does for units, ghosts, shadows,
  terrain and water. Passes 1-3 draw **only** from that copy and never see World. Missing today:
  - the class facts `draw_lists` reads (inner collision sphere, domains, land building), to carry in the unit
    render entry;
  - each queued effect's draw facts (`current_player`, `facts`: the unit's hit points, owner, visibility), to
    resolve in the queue fill, not in `call_arg` at draw time;
  - the effect records: copy them into the queue entries at fill time (closes the `QUEUES` race).
- **UI thread:** `UpdateInterface` already holds the read guard. Its HUD and screen reads get `&World` from it.
  The iced `pump_begin` snapshot reads (the lobby's rmap generator names) move under that guard or to data that
  is not in World. Picking from input takes the read guard. UI writes (`ui_calls.rs:555`, `:81`, `:185`, the
  editor) take the write guard; game commands keep going through net messages to the tick.
- **Why not a sim-published snapshot:** the frame copy already exists (pass 0, under the lock) and copies only
  what is visible. A snapshot the sim publishes each tick would copy World (or a large part of it) at the tick
  rate and add a second data model to keep in step. The lock is already paid, the order between the threads does
  not change, and readers never write, so the oracle cannot see the read model. A published snapshot stays an
  option for later, when pass 0's hold time matters.
- **Why not one thread:** merging draw into the sim loop would change frame pacing and the harness's
  timing (`timeshim` `RENDER_MAIN`), for no gain in this plan.

## 3. Callback families (the re-entrant chains)

ee_sim cannot depend on ee_game, so it calls out through fn tables, host traits and op dispatchers; many of the
ee_game bodies call back into ee_sim, which reaches the global again. The rule today ("never hold the world across a
host call") is what makes this work; threading inverts it: the caller lends its `&mut World` to the host.

| Family | Seam (defined → implemented) | Size | Re-enters World | Shape |
|---|---|---|---|---|
| GameHost op-hosts | `ee_sim/src/host.rs` → `ee_game/src/sim_host.rs` (213 fields, ~439 `game().x` calls); the op-hosts `cu_host` (`unit_complex_host.rs`), `uc_host` (`unit_class_host.rs`), `ub/uh/group/dop/ghost/cls_cond` (`unit_ai_host.rs`), `player_body_host`, `scenariocpp_*` (`scenario_host.rs`, 177 arms), `ee_ai_next_host`, `ee_ai_units_host_cpp` (`ai_host.rs`) | op-host calls throughout `units/`; `units/host_fwd.rs` (76 fns, ~330 arms) answers first | yes | **A**: `&mut World` into each fn type; start at `host_fwd.rs` |
| GameHost media fns (snd, gobj, gemod, gfx, media) | same table | ~80 | no | leave |
| GameHooks | `world/game_hooks.rs` → `lib.rs:261` (26 fields) | `world_read`/`world_write` are the global; `scenario_world` 3 sites; `rts_*`, `msg_group_command`, `player_kill_unit`, `tech_host` | `scenario_world::answer` (49 arms), `rts_*` | delete `world_read/write`; **A** for the rest |
| Effects | `world/effects.rs:71` trait → ee_render `gfx/sim_effects.rs` | 27 fns, ~23 sites | yes (`effect_ctor.rs:82`, `effect_obj.rs:299/558`) | **A** with `&World` (the sim uses the returned handle, so not D) |
| rmap | `rmap/object.rs:153 register_game` → `gamecpp/rmap_host.rs::answer` | 48 ops, ~56 uses | yes (`cu_body`, `uc_create_at`) | **A** |
| Continent manager | `astar/cm_io.rs:74` → `continent_host.rs::host` | 14 arms, ~21 calls | yes (`records::world_read`) | **A**; most arms already call ee_sim, so move the host into ee_sim |
| Tech | `tech/nodes.rs:219 EeTechHostFn` → `tech_tree/host.rs` | 34 arms, 4 sites | yes; fires `ee_scenario_ev_trigger` | **A** |
| Player | `units/player.rs:858` → `player_hosts.rs::ee_plcpp_host` | 98 arms, ~19 calls | yes (`player_hosts.rs:246`) | **A**, re-derive refs after each call (hard chain 4) |
| Player events, goal host, ATC | `player_events.rs:594`, `goal_obj.rs:613` (`unit_ai_host.rs:213`), `atc.rs:887` | small dispatchers; ~200 `.op` sites on the events trait | goal host yes | **A** |
| netmsg | `netmsg/bodies.rs:28` (`msg_host.rs`, 102 arms), `session.rs:22` (`server.rs`), `register_unit_orders` (`lib.rs:406`) | | `unit_order` is a pure trampoline back into ee_sim | delete the UnitOrders seam (call ee_sim directly); **A** for the msg host |
| Path manager | `astar/pm.rs:1890` → `path_host.rs` | 4 | records reads | **D** (already: `after_load` closures) / A |
| Combat store | `combat/store.rs:122` → `sim_host.rs:224` | 3 | records | delete: World answers it |
| ee_sim traits implemented in ee_game | `ImprovementHost`, `MapTiles` (re-enter); `CivFileHost`, `CalamityIo`, `CivHost`, `AreaEffectHost`, `MapHost`, `StormHost`, `CheatHost` | | some | **A** |
| AI Lua | `ai/lua_host.rs`, `ai/units_bind.rs` (96 `ai.*` bindings, `push_cclosure` with the computer player as upvalue; 13 base callbacks); raw `mlua-sys` C API, so no `Lua::scope` | 96 | essentially all (`game!`/`command!` macros → `read_token`, `ai_world_mut`; writes as immediate commands through `EXEC_RUN` → `ai_host.rs:224` → netmsg → `ee_sim::units::ffi`) | **C, by hand**: `next_game.rs:2111` (`lua.entry("init"/"step")`) and the micro tick (`:2438`) store a scoped `*mut World` in the state's `Host` entry for the call, cleared by a drop guard; the bindings take it through `with_host`. Keep commands immediate (bindings return codes synchronously); returned orders already apply after (`run_orders`, D) |
| No World | `TreeBodies`, camera/environment, load progress, LLM transport | | no | leave |

**Hard chains** (the callback runs while the caller is mid-mutation; each needs its own design in its lane):

1. AI borrowed slot: `ai/units_cases.rs:235-252` sets `p.rts.mSlot = BORROWED_SLOT`, runs the whole message
   execution (`EXEC_RUN`, `ai_host.rs:241`, re-entering units ffi), restores the slot, all inside a Lua pcall: C + A.
2. Terrain raise: `gamecpp/map_more.rs:412` holds `&mut` on the map's terrain while `settle_tile` (`:301`) places
   units on the ground (`map.rs:400` → `ee_units_cu_more(PLACE_ON_GROUND)`): split borrows (terrain vs units), or B
   (collect settled tiles, place after; oracle check).
3. Unit AI store: `units/ai.rs:11` re-reads records after every host call because the hosts write the store: A
   works if no record borrow lives across the call.
4. Player refs: `units/player.rs:880 refs_of` keeps raw pointers into `Player` across `host.call(...)`, whose host
   (`player_hosts.rs:246`) writes the player: re-derive after each call.
5. Scenario run state: `scenario/entry.rs:595-600,970` passes `&mut EeScenarioRun` (not part of World) into the
   world statements; A adds a separate `&mut World` parameter (`host_native.rs:1300` already uses take-out).
6. Effects: `effects().create` re-enters `effect_ctor::read`: callers must not hold a `&mut` unit borrow across it.
7. Tech → scenario: the tech host fires `ee_scenario_ev_trigger` (`tech_tree/host.rs:224`) mid tech update.

**The rule while lanes run:** the hooks stay until the end, so a converted fn and an unconverted caller coexist
by the **lift** step: a fn `f()` that calls `with_world` becomes `f(w: &World)`, and its callers call
`with_world(|w| f(w))` until they are lifted too. A lift that brings a hook above a host call that re-enters is a
nested access and panics (`HeldGuard`); so a lane lifts a family's chain together with the host's ee_game end
(shape A: the host gets the `w` its caller holds).

**Owner directions (binding across Waves 2–6):**
- **Retire C-FFI-shaped `*_host` op trampolines where pure sim logic belongs in `ee_sim`:** all C/C++ game code is
  gone, so rather than threading `&mut World` through untyped integer-op fn tables (`UnitOrders`, `combat::StoreHost`,
  `continent_host`, pure-sim arms of `GameHost`, `scenario_host`, `player_hosts`, `rmap_host`), move pure sim logic
  into `ee_sim` / `World` and keep only narrow typed Rust traits for genuine non-sim boundaries (audio, renderer
  effects, networking, UI notifications).
- **Do not refactor the legacy UI toolkit (`ee_ui` / `ee_won_gui`):** both crates are slated for deletion once iced
  Phase 3 completes. Keep UI World-threading work on `iced_ui` and sim boundaries.

## 4. The metric and the ratchet

`tools/port/unsafe_census.py` has a `[world]` section: `world_hook`, `world_token`, `world_wrapped` and their sum
`world_total`, per crate. They are ratchet keys like the unsafe forms: `--ratchet BASE` fails when any of them rises
in any crate. `--world-sites [CRATE]` lists the sites. A lane's check: `--ratchet <base sha>` PASS, and its target
counts reported before and after.

Anti-laundering (as in census-laundering.md), the rules for a real reduction:
- no new `static`, `thread_local!`, `OnceLock`, `AtomicPtr` or raw `*const/*mut World` that holds or reaches the
  world, except the one scoped Lua lend (section 3), which is set and cleared around one call by a guard;
- no method wrapper (`self.world()`) over a hook: the census does not follow `.name(` calls, so such a wrapper
  would hide its callers; a wrapper's hook call still counts, review rejects the pattern;
- a site leaves the census only because its fn takes `&World` / `&mut World` (or a part of it: `&Units`,
  `&mut Player`) from its caller.

## 5. Waves

Each wave's lanes are file-disjoint. Sizes are world_total sites. Every lane: the ratchet PASS, `rust_build.py gate`,
both builds link, the oracle (`sim_capture.py --profile oracle --seeds 2`: digests equal), `gates.sh`. A lane that
touches render or the UI also runs the tour captures.

**Wave 1: the read model (3 lanes).**
- **W1-render** (ee_render `gfx/units_lists.rs`, `effect_obj.rs`, `effect_reads.rs`, `effect_ctor.rs`, `fill.rs`,
  `rfil.rs`, `pick_walk.rs`; ee_game `gamecpp/render_object.rs`, `ro_units.rs`, `ro_views.rs`, `picker.rs`,
  `graphics.rs`): passes 1-3 stop reading World (the class facts into the unit render entry, effect draw facts
  and records into the queue entries at fill time); pass 0's fills take `&World` from the frame's read guard.
  Target: ee_render 34 → ~4 (the model store's 2 + the ctor read, which goes with the effects family in Wave 2).
  A debug assertion that pass 2 never enters `with_world`.
- **W1-ui** (ee_sim `rmap/object.rs` generator reads; ee_game `iced_ui/won/staging.rs`, `won_glue.rs`,
  `screens/ui_calls.rs`, `game_actions_cpp_host.rs`, `tk_direct.rs`): the lobby's generator names become an owned
  copy (and `ee_rmap_generator_text`'s pointer that outlives its guard goes), the UI's World reads take the read
  guard of `UpdateInterface`; picking from input under the read guard. Inventory and justify each UI write-guard
  path (`ui_calls.rs:555`, `:81`, `:185`): a sim mutation outside the tick is a lockstep bug, report it.
- **W1-cell** (ee_game `sim_world.rs`, `gamecpp/mod.rs` world locks, `sim_driver/sim_host.rs world_lock`,
  `rts/physics.rs` lock/unlock, `lib.rs` hook registration): `WorldCell` replaces the Mutex and becomes the one
  lock (`gWorld.mLock`'s callers go through it). The hooks still exist but resolve through the cell; the
  `HeldGuard` stays. In debug builds, a hook entered from a thread that holds neither guard panics: that finds the
  remaining unlocked readers.

**Wave 2: host families take the World (4 lanes; both ends of each family).**
- **W2-unit-hosts**: `units/host_fwd.rs`, `units/uc_host_fwd.rs`, ee_game `unit_complex_host.rs`,
  `unit_class_host.rs`, `unit_ai_host.rs` (shape A; hard chain 3). ~165 ee_sim + ~15 ee_game sites.
- **W2-player-tech-scenario**: `units/player*.rs`, `player_events.rs`, `tech/`, `scenario/`, ee_game
  `player_hosts.rs`, `tech_tree/`, `scenario_host.rs`, `scenario_world.rs` (hard chains 4, 5, 7). ~170 + ~25.
- **W2-map**: `rmap/`, `astar/` (cm_io, pm), ee_game `rmap_host.rs`, `continent_host.rs`, `path_host.rs`,
  `gamecpp/map*.rs` (hard chain 2). ~90 + ~20.
- **W2-effects-netmsg**: `world/effects.rs`, ee_render `sim_effects.rs`, `effect_ctor.rs`, `ffi_manager.rs`;
  `netmsg/` (delete the UnitOrders trampoline), `combat/store.rs` (delete StoreHost). ~35 + ee_render's rest.

**Wave 3: units, by file group (4 lanes).** The lift from the leaves up to the tick and the FFI entries.
- **W3-cu**: `units/cu_view.rs` (384), `cu_fwd_view.rs`, `cu_*.rs`. Mostly `with_unit_mut` callers: one fn
  `unit_mut_in(w, handle)` per site with `w` from the caller.
- **W3-uc-uu**: `uc_*.rs` (minus `uc_host_fwd`), `uu_*.rs`, `ucx_*`, `ucp_*`. ~125.
- **W3-ghost-goal-group**: `ghost_*`, `goal_*`, `group_*`, `dm_group_view`, `dop_*`, `patrol*`, `atc`. ~150.
- **W3-rest**: `rec.rs` (delete the `with_*` wrappers as their callers go), `ffi.rs`, `obj_fields.rs`, `unit_file`,
  `world_save`, `step`, `script`, the rest of `units/`. ~250.

**Wave 4: AI, computer players and the small modules (3 lanes).**
- **W4-ai**: `ai/` (127) and `cp/` (95): the scoped Lua lend (section 3, hard chain 1), `ai_world*` deleted, the
  three UI-thread AI calls take the read or write guard from their caller.
- **W4-app-world-combat**: `app/`, `world/`, `combat/`, `formations/` (~100).
- **W4-game**: ee_game's readers: `gamecpp/records.rs` accessors take `&World`; `screens/*` take it from the UI's
  guard; `physics.rs` tick takes the write guard once and passes `&mut World` to `ee_sim` entry points
  (`run_ordered_units`, `ee_ai_update`, scenario update, game over); load/save (`persist_world.rs`,
  `player_alloc.rs`, `state.rs`, `preload.rs`) get the guard from the preload thread. ~265.

**Wave 5: the legacy gWorld record (2 lanes).** `WorldM`'s fields (`EeRtsWorldFields`, `EeWorldFields`, game and
lobby options) move into `World` (or a struct it owns); `WorldView::global(t)` becomes a view of `&World`;
`WorldRead::begin` / `read_token` go. Split by reader: ee_sim (~340 token sites) and ee_game (68 + `records::*`).
This can run in parallel with Wave 4 when the files are disjoint.

**Wave 6: the end state (1 lane).**
- No `static WORLD`, no `world_read` / `world_write` hooks, no `with_world*`, no `HeldGuard`, no `FALLBACK_WORLD`,
  no `WorldView::global`: `world_total` 0 in every crate.
- `World` is a field of the game loop struct (`WorldCell` inside it), created by `run_aoc` / the sim driver and
  handed to the physics, graphics and UI thread objects at construction (they hold an `Arc` to the shared part,
  not a static).
- ee_sim tests construct their own `World` and pass it. Today 57 ee_sim files that call the hooks also hold
  tests, which reach the hooks through production code and the thread-local fallback; they convert as their fns
  take `&World` in Waves 2-4, and the remaining ones here.
- The rest of `GameHooks` that is not about World stays until its own lane.

## 6. Risks

- **Determinism (the oracle):** passing `&mut World` does not change the order of mutations. Shape B and D do:
  every decide-then-apply split (hard chain 2, path manager) needs the oracle's digests equal, or a planned
  re-baseline merged alone. Reads moved to the frame copy (Wave 1) cannot change the sim.
- **Save/load:** `World::clear`, the after-load queue (`after_load_world` already takes `&mut World`), and the
  preload thread's `world_start_game` all run under the write guard; the save path's world reads take the read
  guard. Wave 5 moves gWorld's saved fields: the save format may change only once and with its goldens.
- **Multiplayer lockstep:** commands reach the tick as net messages and must stay so. The UI write-guard paths
  (W1-ui inventory) are the risk: any sim mutation outside the tick desyncs. The scoped Lua lend keeps the AI's
  immediate commands on the physics thread.
- **AI Lua:** raw C API, no `Lua::scope`. The scoped `*mut World` is the one allowed raw world pointer: set in
  `entry()`, cleared by a drop guard (also on a Lua error and on unwind through `lua_pcall`); a binding called
  without it panics. The re-entry through `EXEC_RUN` (hard chain 1) must use the lent world, not take a guard.
- **Nested access during the transition:** a lift that moves a hook above a re-entering host call panics
  (`HeldGuard`), which is loud and fine; simfix1 makes the test fallback panic on nesting too, so unit tests find
  them. The quiet risk is a lane that keeps a pointer across a host call (hard chain 4): review it.
- **Lock hold time:** pass 0 holds the read guard longer once it copies the class and effect facts; measure the
  frame time on the tour before and after W1-render.
- **Parallel lanes:** simfix1 (nested-panic fixes) and simids (typed ids) change the same files as Waves 2-3;
  start Wave 2 after both merge, or give their files to the same lane.

## 7. Wave 1 completion (`W1-render`, `W1-ui`, `W1-cell`)

### Census (`[world]`)

| crate | `origin/rust` (`65b049d5a`) | after Wave 1 | delta |
|---|---:|---:|---:|
| `ee_sim` | 1,699 (`341` hook / `337` token / `1,021` wrapped) | 1,698 (`340` / `337` / `1,021`) | -1 |
| `ee_game` | 264 (`34` hook / `68` token / `162` wrapped) | 263 (`34` / `67` / `162`) | -1 |
| `ee_render` | 34 (`32` hook / `0` token / `2` wrapped) | 12 (`10` / `0` / `2`) | **-22** |
| **TOTAL** | **1,997** | **1,973** | **-24** |

- **Graphics Passes 1–3 (`W1-render`):** zero `World` accesses remain during unlocked draw (`scene_starting`,
  `render_scene`, `frame_done`). Pass 0 snapshots unit/ghost class facts (`inner_collision_sphere`, `class_scale`,
  `air`, `land_building`) into `EeGfxListUnit` / `EeGfxListGhost`, and snapshots immutable `QueuedEffect` records,
  `EeGfxGraphicFacts`, 2D parts, glow spots, marching lists/ground points, vent parts, storm draws, and orbitals at
  queue-fill time (`QUEUES` race closed; Passes 2–3 draw through `DrawQueuedHost<'_>`). `Unit::hidden_flags` moved to
  `AtomicU8` (`update_hidden_in(&World)`) and `CollisionStore` internals to `Arc<RwLock<CollisionInner>>` so Pass 0 and
  model load/unload never call `with_world_mut`. Enforced in debug builds by `RenderDrawPassGuard`
  (`sim_world::enter_render_draw_pass`). The 12 remaining `ee_render` sites are 2 read-only `ge/modobj.rs` collision
  registrations, 8 tick/Pass-0 effect sites (`effect_ctor`, `effect_obj`, `effect_reads`, `ffi_manager`; Wave 2
  `W2-effects-netmsg`), and 2 test-only `effect_sweep.rs` sites.
- **Tour frame-time benchmark (`EE_GX_STATS=1`, `--exercise tour --play-seconds 20`):** baseline (`b895f23f2`)
  **62.92 fps (15.89 ms/frame)** → post-`W1-render` **61.62 fps (16.23 ms/frame)** (+0.34 ms/frame, within normal
  run-to-run noise).
- **UI reads & dangling pointers (`W1-ui`):** deleted `ee_rmap_generator_text` and `generator_display_cstr` in
  `ee_sim::rmap::object` (which returned raw `*const c_char` into `World::rmap_generators` outliving `with_world`),
  replaced with owned `generator_count_in`, `generator_text(_in)`, `generator_display_name(_in)`,
  `find_generator_index(_in)`, and `generator_display_by_name(_in)`. Guarded `iced_ui` (`pump_begin`,
  `bridge::dispatch_actions`), `picker.rs`, `sim_driver` (`world_ready`), `preload.rs` (`load_media`),
  `camera_io.rs`, `fixture/scene.rs`, `editor_selt_ffi.rs`, and `editor_more_direct.rs` with `WorldReadGuard`;
  mirrored `World::has_teams()` atomically on `WorldCell` so `sv_send_thread` (`S::ServerSlot28`) never blocks on
  `WorldCell` while holding `send_ct_lock`, and switched `MusicHost::current_epoch` (`music_io.rs`) to non-blocking
  `sim_world::try_read_lock()`. Decoupled Campaign Editor `.scn` file effect-sound inspection
  (`campaign::list_effect_sounds` → `ee_sim::scenario::save::scan_manager_effects`) from `World::scenario_mut()` so
  inspecting files on disk under `UpdateInterface`'s read guard never mutates `World`.
- **Unified `WorldCell` (`W1-cell`):** unified `SimWorldOwner` and `gWorld.mLock` into `sim_world::WorldCell` backed by
  a safe cross-platform `RwGate` (`(Mutex<GateState>, Condvar)`) matching `EeTsLock`'s reader-batch join semantics
  (`readers == 0 && writers_waiting > 0` blocks new reader batches to prevent writer starvation, while `readers > 0`
  allows joining an active reader batch so `UpdateInterface` `WorldCell::read_lock -> LOCK_UI` and Graphics Pass 0
  `LOCK_UI -> WorldCell::read_lock` cannot deadlock behind a queued Physics writer on Windows `SRWLOCK`). Verified
  end-to-end with `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true` on both `tour` and `editor`.

### UI write-guard audit & multiplayer lockstep findings

1. **Legitimate UI write-guard paths:**
   - `screens/ui_calls.rs:185` (`EE_SCREENS_UG_OP_WORLD_LOCK`): single-player/host game setup, teardown, and load before
     or after active simulation ticks.
   - `screens/ui_calls.rs:81` (minimap / editor camera & flare commands) and `screens/ui_calls.rs:555`
     (`EE_SCREENS_ACTION_LOCK` for `ProcessActions`, acquiring `LOCK_UI -> WorldCell::write_lock` after
     `UpdateInterface` releases its read guard): runs queued `EEAction`s; gameplay unit orders route through
     `hud_sends` net messages to the tick, while Scenario Editor actions mutate the editor's non-lockstep world.
   - Note on `LOCK_UI` vs `WorldCell` ordering: `RTSGraphics` Pass 0 acquires `LOCK_UI -> WorldCell::read_lock` while
     `UpdateInterface` acquires `WorldCell::read_lock -> LOCK_UI`. Non-UI threads that call into `LOCK_UI` (such as
     `EEServer::HandleStartGame` → `main_form_set_ui_state`) must never hold `WorldCell::write_lock` across `LOCK_UI`;
     transitional leaf mutations under shared UI/session read guards (`world_clear_ghosts`, single-player `form 35`
     `EE_SCREENS_PDCS_OK`, Scenario Editor clicks) exclude Physics via `RwGate` and serialize through `WorldCell`'s
     inner `Mutex<World>` until Waves 2–5 thread `&mut World` directly.
2. **Multiplayer lockstep bugs uncovered on UI paths (sim state mutated outside the tick):**
   - **`show_civilization_builder`** (`screens/ui_game.rs:578-595` → `uit_direct.rs:921-934`, `civ_direct.rs:388, 397`):
     directly writes saved & checksummed `mCivilizationChosen` and `mCivilizationLocked` on the local UI thread before
     any net message reaches the simulation tick.
   - **`EE_SCREENS_GA_OP_SAVED_GROUP_RESET`** (`screens/game_actions_cpp_host.rs:233-236`): calls
     `statistics_record(cur_pl(), 1, 0x15, 1)` directly on the local UI thread when resetting a control group.
   - **`EE_SCREENS_GAH_FX_CREATE` / `EE_SCREENS_GAH_FX_LOCAL`** (`screens/game_actions_cpp_host.rs:377-402`): spawns
     local UI confirmation/flare effects directly in `gEffectManager` on the UI thread, advancing `EffectStore`'s
     shared handle counter on one peer.
