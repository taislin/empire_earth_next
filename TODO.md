# Age of AI port — remaining work

The Lua port of Grille's *Empire Earth: Age of AI* (GPL-3.0) lives in `data/ai/ageofai/`; `data/ai/ageofai/UPSTREAM`
is the per-file map (PORTED / PARTLY / ENGINE / NOT STARTED) and the reference for every line below. This list is the
work that map still marks missing, ordered by what is most self-contained and worth the most. Read `docs/PORTING.md`
and `PORT_LEARNINGS.md` first; add a line to `PORT_LEARNINGS.md` for every problem met and its fix.

Target upstream commit: `7a17182` (2026-11-23). Newer upstream work (the beachhead landing, SITE FORTS without the
fortress, more `station` consumers) is noted where it was already read, but is not the port's target yet.

Status at `0eb020098`: the full `cargo test -p ee_sim --lib` suite (2747 tests) and clippy are clean; normal and
feature-off 180–300 s EE-SIM games are clean. The Windows gates (`tools/gates.sh`) cannot run on this Linux machine,
so every "verified live" claim below is an EE-SIM observation only.

## 1. Lua decisions still to port

### defence.c — SITE FORTS (the next piece)
- [ ] The corner towers and walls of a site fort. The port orders one fortress at the mine (tactics.lua) and stops
      there. Upstream 7a17182 adds the four corner towers (`sf_corner`, `SF_R = 4`, one at a time) and the walls of
      the three sides away from the base (`sf_walls`: 12-piece runs, a run at a time, 12 tries, 100 stone and the
      other resources kept back). `towns.lua`'s expand.c FORT (`ex_fort_set` / `ex_fort_walls`) is the model; the
      site fort differs only in the open side (towards the base, not the drop site) and the mine as the centre.
- [ ] A site fort's timing and busy rule: one new fort a minute, none while another is being built (towers < 4 or
      walls < 3 tries, within 30 minutes), at most `site_forts` (2).
- [ ] `sf_stone`: the stone the towers still to order and three sides of walls need, held through `priority.lua`'s
      towers row and the economy's stone workers (the port currently spends freely).
- [ ] `sf_stone`'s log lines (the `# fort:` set).

### towns.c
- [ ] `128 FORT`: a town built as a fort — four towers on its square, `sf_walls`, and the garrison (`tn_garrison_run`
      / `TN_FORTS`: the fort's soldiers come from the drop site, the party's escort from it too). Independent of the
      `256 TAKE MINES` claim, which is ported.
- [ ] `512 MINE RAIDS` (the force's part in armies.c, the town-side half of `detach.lua`'s mine raids).
- [ ] `256 TAKE MINES`' crew: the citizens that follow the push and work the claimed town.
- [ ] The sites' memory and `site_taken` (towns.c's `t->sites`), so a taken site is not founded again.
- [ ] `towns_care` parts 2–16 (ported but off as upstream; turn on only with a measurement).
- [ ] `tn_spot`: a real way kept between the town's buildings (the port uses `ai.find_site`).

### expand.c
- [ ] THE LANDING AS THE PLAYER DOES IT (`expand_islands` bit 1024): the landing's tower by the unload tile first,
      every citizen on it, the transport waiting by the shore (`EX_BEACH_WAIT` 12 min), the site's tower/Settlement
      only once the guard has looked at the mines (or 4 minutes), and the back-aboard-and-home escape when 2+ enemies
      are seen and `cover.c`'s local ratio is under 1. Measured on upstream as a gain; the current port lands the
      guard and the citizens into the ordinary outpost flow.
- [ ] `EXTRA` (the citizens' goal) and the islands autotest log.

### armies.c
- [ ] TRAINING BY NEED (`ar_fill_type`): the next soldier by the gap in the force's mix, not only the strongest.
- [ ] SCOUTING: the fastest soldier sent to the unseen land (`watch.c`/`explore.c` wiring).
- [ ] HELD GROUND and FRONT STATION (territories.c) for the force.
- [ ] OVER THE SEA: the landing's lending of the force's soldiers.
- [ ] THE FORCE'S BREACH (`AR_BREACH`, off upstream): the stand-off before a defended position.
- [ ] ALLY AID (off upstream) — only if allies are made playable.

### stations.c / watch.c
- [ ] The patrol consumers: `stations.lua` sending the soldiers to `watch.lua`'s patrol targets (the module computes
      `M.patrols_wanted` / `M.patrol_target` / `M.skip`; nothing sends yet).
- [ ] The remaining push parts: COAST BATTERIES, ANTI-AIR, THE SIEGE'S ESCORT AT A BREACH, SIEGE AT THE GATES,
      RAMS AT THE TOWERS, THE WAY/A BREACH, THE CALL, THE RESERVE/THE LOADS, QUARANTINE, AN ESCORT (holy.c),
      A STANDING FORMATION, THE CLEARED GROUND, SCOUTS ACROSS (explore.lua not wired), THE SQUADRON AHEAD,
      A WAVE'S ORDERS, A SCENARIO'S TOGGLES/TARGETS, THROUGH THE TERRITORY.
- [ ] `bunker.c`'s TOWN GUARDS' fortress at each front station is in but off; it needs a measurement before it is on.

### ferry.c / landing.c / navy.c / fleet.c / squadrons.c / convoy.c
- [ ] ferry.c: THE SQUADRON AHEAD, A WAVE'S ORDERS, A PICK-UP BOTH REACH (the plain pick-up), THE SEA FIRST.
- [ ] landing.c: the switch to another beach at the sail check, the staging at sea for 3+ transports,
      `landing_bombard` (off upstream), the raid targets ashore by kind.
- [ ] navy.c: `navy_room_reserve` (the train verb holds no room), `navy_mines`, `navy_nodes`, the fishing boats'
      count (the game's field passes; settings stand in), the logs' kill counts.
- [ ] fleet.c: the busy-dock bookkeeping, and the per-squadron kill/loss counters (the fleet's own are in).
- [ ] squadrons.c: the pushes' landing escort, THE SQUADRON AHEAD, the claims' priority, the missile subs' role in
      navy's mix.
- [ ] convoy.c: the sunk-escorted count.

### research.c / holy.c / metal.c / skirmish.c / mass.c / packing.c / creep.c
- [ ] research.c: rank 3 (the engine's SOL requirement, likely ENGINE), the temple's range techs (needs an effect
      list from `ai.techs`), the armour/area-effect/flight/leadership/transport improvements (the improve verb's
      names four), the improvement-points pot and the setup switch.
- [ ] holy.c: the prophet's power and the calamity's cost (no `ai.unit` power field, no calamity cost in `ai.techs`),
      the escorted-prophet ids across a crossing.
- [ ] metal.c: `NOWAIT` is not applicable; the "# metal:" accounting is autotest.
- [ ] skirmish.c: the shooters' spots from `airstrike.c`'s request (not the attacked events), the damage-table ratio,
      the field guns by class rather than by name.
- [ ] mass.c: the "# mass" / "# mass2" measurement lines.
- [ ] packing.c: `tb_layout`'s log line.
- [ ] creep.c: nothing left beyond the engine stand-ins named in UPSTREAM.

### plans.c / returns.c / personas / news.c
- [ ] Wire the strategy plans' levers into the consumers: `plan_f` is read by a few modules, but most decisions still
      use 1.0. Measure before defaulting `strategy_plans` on.
- [ ] returns.c / plans.c: the saved-game blocks and the `# returns:` logs (ENGINE/autotest).
- [ ] personas: the `.eeai` expression evaluation (conditions/chances), the `{placeholders}`, the talk trait and the
      other situations, title/colour, style and priorities, the `mod/computer.eeai` layer, and upstream's
      colour-matched deal of the twelve personalities.
- [ ] news.c: its own situations and its judge of the pushes, raids and blocks, and the log.

## 2. Engine-level gaps (Rust bindings, C++ helpers)

These unlock whole decisions; each needs a binding first.

- [ ] `ai.class`: the weapon kind and the six armour values (or one `ai.shot(attacker, target)` giving the engine's
      own per-shot damage). `stats.lua` still uses hit points × attack because `ai.class` exposes no armour and
      `ai.damage` alone is the family hit factor. The data is there (`dbobjects.csv`'s `mShockArmor` … `mMissileArmor`,
      `mWeapon`) and the engine's own `compute_damage` is the target. This is the biggest single quality win for
      every fight judgement (stats.c's damage table, armour, minimum range, area effect).
- [ ] `ai.air`: an Airport's commands (rebase, scramble, return-to-base). Today a parked bomber is launched only by
      the Airport's rally, and a fighter's flight cannot be ordered.
- [ ] A per-tile last-seen time for `airstrike.c`/`intel.c` ("looked at" is "in sight now").
- [ ] A died event with the target serial: the per-squadron kill/loss counters and the fleet's "killer's side" need
      it.
- [ ] `ai.resign` (diplo.c's capitulation and the vassal rules).
- [ ] The other AIs' opinions and a tribute-received event (diplo.c's veto and tribute accounting).
- [ ] The retail territory split / territory graph; the port's cell model stands in everywhere, so no decision is
      blocked, but exact parity is not reachable.
- [ ] The unit improvement data the data lacks (armour, area effect, flight, leadership, transport).
- [ ] The engine's militia reflex switch (`ai.reflex{militia = ...}`) so a Lua militia can be measured against it.
- [ ] `ai.class` per-player stats for another player's types (stats.lua reads the reader's upgrades).

## 3. Wiring, settings and docs

- [ ] `claims.lua` at the remaining orderers: army, tactics, safety, detach, navy/fleet (work.lua asks already).
- [ ] Every `settings.lua` key marked "not read yet" wired to its module (this is empty today; keep it so).
- [ ] `UPSTREAM`'s summary lines 948–954 are stale: `airstrike.c`'s bomber harassment/doctrine is in `air.lua` and
      `fleet.c`'s kill/loss counters are in `fleet.lua`. Correct them with the next feature commit.
- [ ] `PORT_LEARNINGS.md`: a line for every fix in this list, in the established voice (the problem, the evidence,
      the fix).
- [ ] Mapgen: the planet layouts' TOWN variant (`--map-start 4` has the ship start only).

## 4. Verification debt

Implemented but so far only test-pinned, not seen doing its work in a live game:
- [ ] towns.c FORWARD PRODUCTION, SPREAD's SCOUT, GROW, TAKE MINES, SITE FORTS;
- [ ] bunker.c's reserve IN/OUT by territory and `stash_let_out_few`;
- [ ] stations.c's cross-water ferry giving;
- [ ] airguard.c's `aa_strong` blocks/units/maker.

For each: a 300 s EE-SIM game with the feature on, a 180 s run with it off, and a log line quoted in
`PORT_LEARNINGS.md`. Then the full suite, clippy, and the two Windows links on a machine that has the toolchain.

Known environment limits:
- `python -I build.py -j 10` and the windowed test profile: not runnable here; a push from here says so.
- `tools/rust_build.py gate` stops on the pre-existing `ee_base::util::strings::tests::table_equals_the_cpp_table`
  hash mismatch (expected `0xab6f_cdb8_e24f_0442`); unrelated to the AI work.
