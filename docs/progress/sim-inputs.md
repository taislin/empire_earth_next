# Simulation input audit

For the round 56 baseline, remaining World access sites and verification commands, start with the [ee_sim handoff](ee-sim-handoff.md).

This audit covers production `ee_sim` through round 53. Recheck with `python3 -I tools/port/sim_globals.py --list`. Replay checks are separate.

## Intended boundary

Given the same initial state and ordered inputs, two independent `ee_sim` worlds should produce the same gameplay state and ordered events after each tick. A standalone runner should be able to drive either world without installing `ee_game`, a renderer or a process-wide service. This is the target. The current game still depends on registration.

| Concern | Game or standalone runner | Simulation |
| --- | --- | --- |
| Setup | Resolve rules, map inputs, scripts, content versions, options and seeds | Build world-owned records and initialize deterministic random streams |
| Tick | Supply a tick index, elapsed simulation time, and the ordered commands and external responses for that tick | Apply rules and advance the world in a stable order |
| Presentation | Consume events, manage media and decide when to draw or play sounds | Describe what happened using stable IDs and values |
| Persistence and checks | Choose files, sinks, retry policy and exit status | Encode and restore state, emit records and report mismatches |

Keep a decision in the simulation when it affects a future gameplay tick. Move device access, file discovery and application policy to the caller. When a game callback supplies a gameplay value, make that value a replayable input or compute it from world data. Replacing a global with a callback that reads the same global still leaves an implicit input.

## Rendering plan

Keep renderer reads short while separating gameplay decisions from presentation. Measure lock wait times and identify the fields each render pass needs before choosing the snapshot layout. The proposed next step is to publish an immutable subset at a completed tick, keyed by stable IDs. Keep interpolation and frame pacing in the renderer. A skipped or delayed frame must leave the next simulation tick unchanged. Compare state and events with rendering disabled and with frames consumed at different rates. This snapshot path is planned work.

## Changes in round 53

- The game loads Lua modules when setting up the session. The configured override directory takes priority over stock modules. The module root can be a link. Nested links and Windows junctions are skipped. Restart the session to pick up edits.
- Live orders and capture sweeps carry the simulation owner. Their unit views preserve the legacy saved-ID fallback. Scenario effects also receive the owner for placement and active-unit updates. Other operations inside these paths still use global lookups.
- The game handles log files, stderr and media wait policy. Standalone media waits yield to the scheduler.

## Changes in round 52

- `ee_game` resolves random-map scripts by name, including nested includes, and reads Age of AI options. A generation caches each first lookup, including missing files, across retries. The parser accepts supplied bytes. Replays must pin the contents of all requested names.
- The caller supplies a writer to `Recording::attach`. Tests capture into memory. Unit store, step and group sweep mismatches return `Divergence`. EE-SIM flushes its recording and exits with code 3. An embedding application can choose its own policy.
- Two fatal aborts remain for unprotected Lua errors and corrupted placement chains. These require separate recovery analysis. The exit-call counter only covers `process::exit`.
- The next boundaries to separate include renderer answers that influence later updates, the remaining global World lookups, and live game data read via published addresses. Use the same input stream with two interleaved worlds and compare ordered output and future ticks after save/load. A clean source scan alone cannot prove determinism.

## Process state

- The census found **one remaining global service**. The `HOOKS` registration in `world/game_hooks.rs` still provides mutable World access. It remains a dependency for callers that lack a session. The other 15 statics are immutable. Sight offsets for radii 0–32 are checked and generated at compile time in x-then-y order. The ratchet also rejects growth in one-time caches.
- The game supplies the capture writer, raw path events, combat trace options, renderer adapter and published record addresses. A standalone World defaults to disabled recording and no renderer. Global service access is still possible through the registered World. The test-only `test-world` feature also has a thread-local fallback. Run `cargo test -p ee_sim --test standalone_world` separately to exercise the configuration without that feature.
- Eight environment-dependent one-time caches were removed. Game startup supplies AI settings to `ai::Session` before player creation. A standalone world defaults to its manifest and rules. Configure a new session for different scripts, permissions or overrides. The game supplies heap allocation and link diagnostics to each unit arena at creation. These persist across arena drains.
- The game supplies the visual terrain seed to `TerrainField::new`. Live maps retain their wall-clock colour variation. Captures use seed 1 whenever `EE_SIM_CAPTURE` is present, including an empty value. The seed is saved with the terrain. Supply a fixed value when comparing serialized maps or pixels.

The game signals shutdown on its own session before running the teardown callbacks. A second World can keep running. Production code no longer polls the process shutdown flag or asks whether the game is installed. The census checks these calls and direct wall-clock reads separately from mutable storage. It cannot identify every indirect call through other crates.

## Replay boundaries

- Physics uses the session clock and shared random stream. Map generation and Lua have separate seeded generators. Lua fixes its hash seed and default sort order, and removes `math.random`. Pin script and map contents as well as seeds. Custom Lua comparators using string relations still need locale-independent keys.
- AI response arrival is an external input. Keep live LLM transport disabled for deterministic runs unless the harness supplies identical responses at identical ticks. Network latency and reconnect timing are host inputs too. Replay the same ordered commands at the same ticks.
- `ee_game` supplies presentation milliseconds on UI messages, interface updates and physics ticks. Selection changes and last-unit retirement use the latest session sample. Acknowledgements use that same sample for comparing and recording the delay. This can change sound timing within one input interval. Offline sessions default to zero. To compare presentation state, replay those timestamps in the original order. No production reader of `mLastUnitGoneTime` was found. Keep these timestamps out of gameplay decisions and checksums. The game sleeps during media release waits.
- The game starts and stops the random map and AI profiling timers. Elapsed time feeds diagnostics. Exclude those durations when comparing runs.
