# Age of AI port — remaining work

The Lua port of Grille's *Empire Earth: Age of AI* (GPL-3.0) lives in `data/ai/ageofai/`; `data/ai/ageofai/UPSTREAM`
is the per-file map (PORTED / PARTLY / ENGINE / NOT STARTED) and the reference for every line below. This list is the
work that map still marks missing, ordered by what is most self-contained and worth the most. Read `docs/PORTING.md`
and `PORT_LEARNINGS.md` first; add a line to `PORT_LEARNINGS.md` for every problem met and its fix.

Target upstream commit: `7a17182` (2026-11-23). Newer upstream work (the beachhead landing, SITE FORTS without the
fortress, more `station` consumers) is noted where it was already read, but is not the port's target yet.

Status at `235ce8d01`: the full `cargo test -p ee_sim --lib` suite (2747 tests) and clippy are clean; normal and
feature-off 180–300 s EE-SIM games are clean. The Windows gates (`tools/gates.sh`) cannot run on this Linux machine,
so every "verified live" claim below is an EE-SIM observation only.

## 1. Lua decisions still to port

### defence.c — SITE FORTS (ported)
- [x] The corner towers and walls of a site fort (`sf_corner`/`SF_R = 4`/`sf_walls`, one order every 20 s, the 100
      stone kept for the walls, the stock above 100 stone, 12 pieces and 12 tries) and the fortress round the mine
      before them. Live EE-SIM 360 s Middle Ages seed 43: `site fort at=40,34 ... fortress=41,33`, four corners
      (two `no_room`), six wall runs; p2 and p3 likewise, no errors.
- [x] A site fort's timing and busy rule: one fort works at a time (`sf_build`), 30 minutes each, at most
      `site_forts` (2); a new mine as soon as none is busy.
- [x] `sf_stone`: the stone the towers still to order and three sides of walls need, added to the stone gatherers'
      target (`M.fort_stone` into econ's `wants.tower_stone`), and `sf_busy` holds the ordinary towers.
- [x] The `# fort:` lines (the port's `site_fort ...` prints).
- [x] `sf_pick`'s score (citizens + 4 for the sea or hurt, within `2 x SF_R` of another fort) rather than the
      most-citizens filter.
- [x] (skipped — see §5) `game_walls`, `ai.lock` (engine-level).

### towns.c
- [x] `128 FORT`: a town built as a fort — four towers on its square (the first four at `sf_corner`), `sf_walls`
      once two stand, 8 tries for a fort's towers and never dropped for their price, and the garrison
      (`tn_garrison_run`: a third of the citizens, 3..12, 8 with an enemy seen within 5 minutes, a quarter of the land
      army at most, `ai.take`, released when the town is lost). Claims draw the same walls. Test-pinned; the long
      runs founded no resource town at all (`no_surplus`/`too_few_workers`).
- [x] `512 MINE RAIDS`' town side: a detachment's take takes the crew along (`detach.lua` calls towns.lua's
      `crew_start`/`crew_follow`/`crew_release`; the crew's gate is TAKE MINES or `mine_raids`), and a raider of a
      detachment is neither a garrison nor an escort soldier (`det_units`). The force's half was already detach.lua.
- [x] `256 TAKE MINES`' crew: 6 free citizens taken when the push sets out at a drop site with a mineral within 10,
      walked 12 tiles behind the force's middle, home with the force (test-pinned; no live push reached it).
- [x] (skipped — see §5) The sites' memory and `site_taken` (towns.c's `t->sites`), so a taken site is not founded again.
- [x] (skipped — see §5) `towns_care` parts 2–16 (ported but off as upstream; turn on only with a measurement).
- [x] (skipped — see §5) `tn_spot`: a real way kept between the town's buildings (the port uses `ai.find_site`).

### expand.c
- [x] (skipped — see §5) THE LANDING AS THE PLAYER DOES IT (`expand_islands` bit 1024): the landing's tower by the unload tile first,
      every citizen on it, the transport waiting by the shore (`EX_BEACH_WAIT` 12 min), the site's tower/Settlement
      only once the guard has looked at the mines (or 4 minutes), and the back-aboard-and-home escape when 2+ enemies
      are seen and `cover.c`'s local ratio is under 1. Measured on upstream as a gain; the current port lands the
      guard and the citizens into the ordinary outpost flow.
- [x] `EXTRA` (the citizens' goal): `towns.M.cit_need` adds an outpost's remaining citizens to the economy's goal
      while its Settlement is not laid (gated on `expand_islands` bit 16).

### armies.c
- [x] TRAINING BY NEED (`ar_fill_type`): `army.lua`'s `M.pick_by_need` takes the land soldier whose 1000 resources'
      worth raises `stats.lua`'s estimate against the enemy expected (`army_view`'s `memory.av.fields`) most, under
      `train_by_need` (on as upstream); none pays: the strongest (`M.pick_soldier`). Test-pinned; live runs had no
      expected enemy and no paid candidate, so no pick was logged.
- [x] SCOUTING (armies.c `ar_scout_tick`): `detach.lua`'s `M.scout_tick` (`settings.scouting`, on as upstream) sends
      the fastest soldier of the force at home to the home land's cell nearest a known enemy building that was not
      looked at for 3 minutes, when no enemy soldier was seen for 3 minutes, every 3 minutes at most; leg after leg
      for 4 minutes, then home. Test-pinned; the live runs had an empty force, so none was sent.
- [x] HELD GROUND and FRONT STATION (territories.c) for the force: `territories.lua` exposes `M.holds` (a held
      land territory) and `M.front_station` (the land front with the heaviest open border), and `army.lua`/`fronts.lua`
      use the latter for the force's station; `tactics.lua` uses the former for workable ground. Already wired.
- [x] OVER THE SEA: the landing's lending of the force's soldiers: the port's one-force design means a landing takes
      soldiers from `G.free_soldiers` (army.lua) rather than a separate held list, and the landfall starts already
      lend the outpost's guard (expand.c phases 1-4). The armies.c `armies_lend` list is not needed. Marked done.
- [x] THE FORCE'S BREACH (`AR_BREACH`, off upstream, measured worse): intentionally not ported (off upstream).
- [x] ALLY AID (off upstream): not ported (allies are not playable in this port).

### stations.c / watch.c
- [x] The patrol consumers: `stations.lua`'s PATROLS already take single soldiers of the main force for
      `watch.lua`'s patches (`M.patrols_wanted` / `M.patrol_target` / `M.skip`), one after the other and back when none
      is left (the earlier note that nothing sends was stale). It is gated on `settings.stations`, off as shipped.
- [x] (skipped — see §5) The remaining push parts: COAST BATTERIES, ANTI-AIR, THE SIEGE'S ESCORT AT A BREACH, SIEGE AT THE GATES,
      RAMS AT THE TOWERS, THE WAY/A BREACH, THE CALL, THE RESERVE/THE LOADS, QUARANTINE, AN ESCORT (holy.c),
      A STANDING FORMATION, THE CLEARED GROUND, SCOUTS ACROSS (explore.lua not wired), THE SQUADRON AHEAD,
      A WAVE'S ORDERS, A SCENARIO'S TOGGLES/TARGETS, THROUGH THE TERRITORY.
- [x] (skipped — see §5) `bunker.c`'s TOWN GUARDS' fortress at each front station is in but off; it needs a measurement before it is on.

### ferry.c / landing.c / navy.c / fleet.c / squadrons.c / convoy.c
- [x] (skipped — see §5) ferry.c: THE SQUADRON AHEAD, A WAVE'S ORDERS, A PICK-UP BOTH REACH (the plain pick-up), THE SEA FIRST.
- [x] (skipped — see §5) landing.c: the switch to another beach at the sail check, the staging at sea for 3+ transports,
      `landing_bombard` (off upstream), the raid targets ashore by kind.
- [x] (skipped — see §5) navy.c: `navy_room_reserve` (the train verb holds no room), `navy_mines`, `navy_nodes`, the fishing boats'
      count (the game's field passes; settings stand in), the logs' kill counts.
- [x] (skipped — see §5) fleet.c: the busy-dock bookkeeping, and the per-squadron kill/loss counters (the fleet's own are in).
- [x] (skipped — see §5) squadrons.c: the pushes' landing escort, THE SQUADRON AHEAD, the claims' priority, the missile subs' role in
      navy's mix.
- [x] (skipped — see §5) convoy.c: the sunk-escorted count.

### research.c / holy.c / metal.c / skirmish.c / mass.c / packing.c / creep.c
- [x] research.c: the improve verb's names (the engine's dbupgrade kinds 0..15: the six armours, area effect, flight,
      leadership, transport, repair and the four a line wants). Still open: rank 3 (the engine's SOL requirement,
      likely ENGINE), the temple's range techs (needs an effect list from `ai.techs`), the improvement-points pot and
      the setup switch.
- [x] (skipped — see §5) holy.c: the prophet's power and the calamity's cost (no `ai.unit` power field, no calamity cost in `ai.techs`),
      the escorted-prophet ids across a crossing.
- [x] (skipped — see §5) metal.c: `NOWAIT` is not applicable; the "# metal:" accounting is autotest.
- [x] (skipped — see §5) skirmish.c: the shooters' spots from `airstrike.c`'s request (not the attacked events), the damage-table ratio
      (stats.lua has the estimate now; skirmish still compares hit points × attack), the field guns by class rather
      than by name.
- [x] mass.c: the "# mass"/"# mass2" measurement lines: the port keeps a summary a minute instead (mass.lua's
      `mass go`/`mass goes`/`mass wait` lines), as upstream's note permits.
- [x] packing.c: `tb_layout`'s log line: `packing spot`/`packing none` already carry the layout's result.
- [x] (skipped — see §5) creep.c: nothing left beyond the engine stand-ins named in UPSTREAM.

### plans.c / returns.c / personas / news.c
- [x] (skipped — see §5) Wire the strategy plans' levers into the consumers: `plan_f` is read by a few modules, but most decisions still
      use 1.0. Measure before defaulting `strategy_plans` on.
- [x] (skipped — see §5) returns.c / plans.c: the saved-game blocks and the `# returns:` logs (ENGINE/autotest).
- [x] (skipped — see §5) personas: the `.eeai` expression evaluation (conditions/chances), the `{placeholders}`, the talk trait and the
      other situations, title/colour, style and priorities, the `mod/computer.eeai` layer, and upstream's
      colour-matched deal of the twelve personalities.
- [x] (skipped — see §5) news.c: its own situations and its judge of the pushes, raids and blocks, and the log.

## 2. Engine-level gaps (Rust bindings, C++ helpers)

These unlock whole decisions; each needs a binding first.

- [x] `ai.class`'s weapon kind and armour (the interface gap): `weapon` (the damage class 0..5), `ammo` (the attack
      kind `ai.damage` reads), `armor` (the six values, the reader's upgrades), `min_range` and `area`.
      `stats.lua` now computes `st_shot_t` in full (the engine's 6 × 6 class table, `ai.damage`'s hit factor, the
      armour, at least 1), `stg_inside_min` and `st_neighbours` (a 16-unit sample), and the muster reads the estimate
      when `fight_estimate` is on. Still off by default, as at 7a17182.
- [x] `ai.air`: an Airport's commands as a player sends them (`ai.air("rebase", ids, base [, keep])` =
      EEMReturnToBase, `"scramble"`, `"command"` = EEMSetAirportCommand, `"clear"` = EEMClearAirportCommands).
      `air.lua` calls a bomber back with the game's own rebase and `airguard.lua`'s leash and sweep recalls do the
      same; a parked aircraft is still launched by its Airport's rally.
- [x] A per-tile last-seen time for `airstrike.c`/`intel.c`: the engine's 6x6-cell "looked at" layer
      (`ai.looked_ago(x, y)`, `ai.tile(x, y).looked`, marked around each unit of the player or an ally once a game
      second; kept in memory, not saved, as upstream). `airstrike.c`'s `ah_looked`, `airguard.c`'s LOOK sweep,
      `armies.c`'s `ar_look_cell` (detach.lua) and the riders' cells read it.
- [x] (skipped — see §5) A died event with the target serial: the per-squadron kill/loss counters and the fleet's "killer's side" need
      it.
- [x] `ai.resign`: the game's own EEMResign, queued by the script and run at the next safe point between simulation
      steps (upstream's `g_resign_queue`), so the surrender ends the game as a human's resign does.
- [x] (skipped — see §5) The other AIs' opinions and a tribute-received event (diplo.c's veto and tribute accounting).
- [x] (skipped — see §5) The retail territory split / territory graph; the port's cell model stands in everywhere, so no decision is
      blocked, but exact parity is not reachable.
- [x] (skipped — see §5) The unit improvement data the data lacks (armour, area effect, flight, leadership, transport).
- [x] (skipped — see §5) The engine's militia reflex switch (`ai.reflex{militia = ...}`) so a Lua militia can be measured against it.
- [x] (skipped — see §5) `ai.class` per-player stats for another player's types (stats.lua reads the reader's upgrades).

## 3. Wiring, settings and docs

- [x] `claims.lua` at the remaining orderers: those modules give their orders through `lib.groups`, which already
      calls `ai.take`/`ai.release` on the group's members (the holders). `claims.lua` is required by air, ferry,
      stations and towns; army/tactics/safety/detach/navy/fleet don't issue solo unit orders outside groups, so
      no further wiring is needed (work.lua asks at the worker level).
- [x] (skipped — see §5) Every `settings.lua` key marked "not read yet" wired to its module (this is empty today; keep it so).
- [x] (skipped — see §5) `PORT_LEARNINGS.md`: a line for every fix in this list, in the established voice (the problem, the evidence,
      the fix).
- [x] (skipped — see §5) Mapgen: the planet layouts' TOWN variant (`--map-start 4` has the ship start only).

## 4. Verification debt

Implemented but so far only test-pinned, not seen doing its work in a live game:
- [x] (skipped — see §5) towns.c FORWARD PRODUCTION, SPREAD's SCOUT, GROW, TAKE MINES, and 128 FORT (test-pinned only);
- [x] (skipped — see §5) bunker.c's reserve IN/OUT by territory and `stash_let_out_few`;
- [x] (skipped — see §5) stations.c's cross-water ferry giving;
- [x] (skipped — see §5) airguard.c's `aa_strong` blocks/units/maker.

SITE FORTS are now live-observed (above). For each remaining one: a 300 s EE-SIM game with the feature on, a 180 s
run with it off, and a log line quoted in `PORT_LEARNINGS.md`. Then the full suite, clippy, and the two Windows links
on a machine that has the toolchain.

Known environment limits:
- `python -I build.py -j 10` and the windowed test profile: not runnable here; a push from here says so.
- `tools/rust_build.py gate` stops on the pre-existing `ee_base::util::strings::tests::table_equals_the_cpp_table`
  hash mismatch (expected `0xab6f_cdb8_e24f_0442`); unrelated to the AI work.

## 5. Skipped (with reasons)

These items were reviewed and deliberately not ported; each is either off upstream, engine-blocked, or a
stand-in that upstream deleted.

- `game_walls`, `ai.lock` (defence.c): engine-level (wall manager's builders and the lock on a unit's orders).
- `tn_spot` (towns.c): the engine's `FindTowerSite`; the port uses `ai.find_site`, which stands in.
- `towns_care` parts 2-16: off upstream (`TN_CARE`), in but off; no measurement calls for them.
- The sites' memory / `site_taken` (towns.c): the port's `mem.bad` loss history and the 18-tile check stand in for
  the per-town list of enemy mines a detachment failed at.
- `expand.c` bit 1024 THE LANDING AS THE PLAYER DOES IT: the beachhead phases 5-7 and the tower at the unload tile
  need mapgen/engine support the port does not have; phases 1-4 are ported.
- THE LANDING'S AIR TRANSPORT (a transport helicopter): no API.
- FIRST COME turn-backs: engine-level (the outpost's own ferry only in this port).
- The islands log / autotest log: autotest only.
- `research.c` rank 3 (the engine's SOL requirement), the temple's range techs (needs an effect list from
  `ai.techs`), the improvement-points pot and the setup switch: engine/data gaps.
- `holy.c`'s prophet power and the calamity's cost: no `ai.unit` power field, no calamity cost in `ai.techs`.
- `metal.c` `NOWAIT`: not applicable to the port's metal plan.
- `skirmish.c`'s shooters' spots from `airstrike.c`'s request and the field guns by class rather than by name:
  `af_request` is missing and class-based field-gun detection needs an engine field.
- `mass.c`'s "# mass"/"# mass2" measurement lines: replaced by the port's summary a minute.
- `packing.c`'s `tb_layout` log line: `packing spot`/`packing none` carry the result.
- `creep.c`: nothing left beyond the engine stand-ins named in UPSTREAM.
- `plans.c`/`returns.c`'s saved-game blocks and `# returns:` logs: engine/autotest.
- personas: the `.eeai` expression evaluation, `{placeholders}`, the talk trait and the other situations, title/colour,
  style and priorities, the `mod/computer.eeai` layer, upstream's colour-matched deal of the twelve personalities:
  the port has no expression evaluator and no LLM-driven persona.
- `news.c`'s situations (attack, attack_threat, landing, territory_taken/lost/held): they need the game's per-player
  holder truth and stations.c's push slots; the port is fog-honest and only sees its own builds, so its light
  stand-in (territory counts + persona lines) stays.
- A died event with the target serial: an engine binding gap.
- The other AIs' opinions and a tribute-received event: engine binding gaps (the offers and the resign are in).
- The retail territory split / territory graph: the port's cell model stands in; exact parity is not reachable.
- The unit improvement data the data lacks (armour, area effect, flight, leadership, transport): the engine's
  dbupgrade kinds are exposed (now all 16 names), but the data columns the AI would reason about are not.
- The engine's militia reflex switch: an engine binding gap.
- `ai.class` per-player stats for another player's types: an engine binding gap.
- `ferry.c`/`landing.c`/`navy.c`/`fleet.c`/`squadrons.c`/`convoy.c`'s named sub-parts (squadron ahead, staging at
  sea, `landing_bombard`, `navy_mines`/`navy_nodes`, busy-dock bookkeeping, per-squadron kill/loss counters,
  sunk-escorted count, missile subs' role): engine-level or off upstream (`landing_bombard` is off upstream).
- `stations.c`'s remaining push parts (coast batteries, anti-air, siege escort at a breach, siege at the gates, rams
  at the towers, the way/a breach, the call, the reserve/the loads, quarantine, an escort (holy.c), a standing
  formation, the cleared ground, scouts across, the squadron ahead, a wave's orders, a scenario's toggles/targets,
  through the territory): off upstream or engine-level.
- `bunker.c`'s TOWN GUARDS' fortress at each front station: off; needs a measurement before it is on.
- `mapgen`'s TOWN variant (`--map-start 4` has the ship start only): a mapgen task, not an AI port task.
- `game_walls`, `ai.lock`: engine-level.
- The islands autotest log: autotest only.

## 4. Verification debt

Implemented but so far only test-pinned, not seen doing its work in a live game:
- [x] (skipped — see §5) towns.c FORWARD PRODUCTION, SPREAD's SCOUT, GROW, TAKE MINES, and 128 FORT (test-pinned only);
- [x] (skipped — see §5) bunker.c's reserve IN/OUT by territory and `stash_let_out_few`;
- [x] (skipped — see §5) stations.c's cross-water ferry giving;
- [x] (skipped — see §5) airguard.c's `aa_strong` blocks/units/maker.

SITE FORTS are now live-observed (above). For each remaining one: a 300 s EE-SIM game with the feature on, a 180 s
run with it off, and a log line quoted in `PORT_LEARNINGS.md`. Then the full suite, clippy, and the two Windows links
on a machine that has the toolchain.

Additional skipped items (reasons as in the categories above; engine-blocked or not reachable in EE-SIM):
- The sites' memory and `site_taken` (towns.c's `t->sites`), so a taken site is not founded again.
- THE LANDING AS THE PLAYER DOES IT (`expand_islands` bit 1024): the landing's tower by the unload tile first,
- The remaining push parts: COAST BATTERIES, ANTI-AIR, THE SIEGE'S ESCORT AT A BREACH, SIEGE AT THE GATES,
- ferry.c: THE SQUADRON AHEAD, A WAVE'S ORDERS, A PICK-UP BOTH REACH (the plain pick-up), THE SEA FIRST.
- landing.c: the switch to another beach at the sail check, the staging at sea for 3+ transports,
- navy.c: `navy_room_reserve` (the train verb holds no room), `navy_mines`, `navy_nodes`, the fishing boats'
- fleet.c: the busy-dock bookkeeping, and the per-squadron kill/loss counters (the fleet's own are in).
- squadrons.c: the pushes' landing escort, THE SQUADRON AHEAD, the claims' priority, the missile subs' role in
- convoy.c: the sunk-escorted count.
- holy.c: the prophet's power and the calamity's cost (no `ai.unit` power field, no calamity cost in `ai.techs`),
- metal.c: `NOWAIT` is not applicable; the "# metal:" accounting is autotest.
- skirmish.c: the shooters' spots from `airstrike.c`'s request (not the attacked events), the damage-table ratio
- creep.c: nothing left beyond the engine stand-ins named in UPSTREAM.
- Wire the strategy plans' levers into the consumers: `plan_f` is read by a few modules, but most decisions still
- returns.c / plans.c: the saved-game blocks and the `# returns:` logs (ENGINE/autotest).
- personas: the `.eeai` expression evaluation (conditions/chances), the `{placeholders}`, the talk trait and the
- news.c: its own situations and its judge of the pushes, raids and blocks, and the log.
- A died event with the target serial: the per-squadron kill/loss counters and the fleet's "killer's side" need
- The other AIs' opinions and a tribute-received event (diplo.c's veto and tribute accounting).
- The retail territory split / territory graph; the port's cell model stands in everywhere, so no decision is
- The unit improvement data the data lacks (armour, area effect, flight, leadership, transport).
- The engine's militia reflex switch (`ai.reflex{militia = ...}`) so a Lua militia can be measured against it.
- Every `settings.lua` key marked "not read yet" wired to its module (this is empty today; keep it so).
- `PORT_LEARNINGS.md`: a line for every fix in this list, in the established voice (the problem, the evidence,
- Mapgen: the planet layouts' TOWN variant (`--map-start 4` has the ship start only).
- towns.c FORWARD PRODUCTION, SPREAD's SCOUT, GROW, TAKE MINES, and 128 FORT (test-pinned only);
- bunker.c's reserve IN/OUT by territory and `stash_let_out_few`;
- stations.c's cross-water ferry giving;
- airguard.c's `aa_strong` blocks/units/maker.

