"""TEST ONLY: the simulation capture gate of the Rust leaves (docs/RUST_PLAN.md R5b; ee/EESimCapture.h).

  python -I tools/sim_capture.py run NAME [--exe EXE] [--seeds 2-7] [--jobs 2] [--data open]  -> build/sim_capture/NAME/
  python -I tools/sim_capture.py digest NAME [--write]     per seed and tag: records and FNV-1a of their bytes
`digest` and `check` compute the digests with `cargo run --release -p xtask -- capture-digest` when cargo is there
(the same lines; EE_SIM_CAPTURE_PYTHON_DIGEST=1 forces the Python digest, the fallback without cargo).
  python -I tools/sim_capture.py check NAME                the digests equal tools/sim_capture/golden_cpp.txt
  python -I tools/sim_capture.py replay NAME               the Rust leaves recompute every captured output

`run` plays the oracle's games (tools/sim_oracle.py: 2-AI Hard, 2700 game seconds, no cheats) with EE_SIM_CAPTURE
set, so every call of a captured leaf (formations: FMLN/FMWG/FMCI) appends its inputs and outputs. The captures are
game-derived and stay under build/; only their digests are checked in. golden_cpp.txt was written (`digest --write`)
from a capture of the C++ leaves before they were deleted: a later build whose games and leaves are unchanged gives
the same records, so `check` gates the whole path (the inputs the game hands a leaf and its outputs), and `replay`
gates the Rust leaves alone over the C++ capture, even after the game has changed.

PLST is each player's state at every EEPlayer::UpdatePlayer (the statistics but series 0x14 and 0x15, which the local
player's reports set by the wall clock, the events, queued improvements and plain members as FNV-1a 64 digests, the
resources 2..6 and counts), PLEC each economy and improvement decision (CanProduce,
the CanAfford family, Pay, the improvements' queue and costs: the outermost call on the simulation thread, its
arguments, result and the resources after); their golden lines (seeds 2-3 of the oracle, late, space and calamity
profiles) come from the C++ player before its members and bodies moved (the player lane, round 1).
EFMU is the effect manager's state after every Update (ee_gfx ffi_manager.rs: the last handle, the sizes and an
FNV-1a 64 of the index, the list and the destruction queue); its golden lines come from the C++ manager (R4.4, sixth
round; the missile profile's golden does not list it).
EFST is every effect's state after every Update (ee_gfx ffi_manager.rs: the effects' random seed, then per effect in
handle order its handle, kind, player, local-only and saved flags and a saved effect's own Save bytes, folded to a
count, a length and an FNV-1a 64); its golden lines come from the C++ effects before their state moved (R4.4,
seventh round), in all five profiles.
ASRN is the tile A* searches' record (ee/EEAIAStarCapture.h): one per EEAIAStarMachine::Run, with the run's inputs,
the count and FNV-1a digest of everything the machine asked its goal and the goal asked its view (in order, with the
answers), and the run's outputs (the machine's members, the goal's flags, a digest of every storage node in list
order). Its golden lines come from the C++ machine (R5b.1 step 2). EE_SIM_CAPTURE_ASTAR_EVENTS=1 also writes the
events themselves (about 25 bytes each, some 35 million in the six games): for finding where two builds part.
ASGR is the graph searches' record (EEAIAStarGraphMachine::Run: the sub sector paths and the continental chains), in
the same shape: inputs, the digest of the machine's questions to its goal, the outputs and the storage's lists. Its
golden lines come from the C++ graph machine, storage and goals.
CNTB and CNTR are the continent manager's analysis (ee/EEAIContinentCapture.h): one record after BuildRegions (CNTB,
with the work grids still allocated) and one after every Rebuild (CNTR), each the whole state the game reads: the
counters, the per-tile continent and sub sector ids and tile values, the continent adjacency matrix, every continent,
path area, path sector, sub sector, choke point, hill, forest and rectangle area with its tiles, ids and links, the
shore tiles. Their golden lines come from the C++ analysis (the continent manager, the choke point pass and the area
classes unchanged; the tile and graph A* searches under it already Rust and equal by ASRN/ASGR).
CNTN is every GetTilesNextTo call of the continent manager (the tile, the continent id, the result, the neighbour
tiles), PMSP the path manager's splicing (EEPathManager.cpp: TrimPath, AppendWaypoints, JoinPaths, FinishFailedPath's
detour search, the bounded searches' revolutions and bounds; a kind, the inputs, the outputs). Their golden lines
come from the C++ (R5b.1, branch rust-r5b-cont2).
PMRQ is the path manager's every outermost entry (EEPathManager.cpp: the requests, the bounded searches, the
cancels and completions, the queries, Update, the pending paths, the region updates, Reset): its inputs and result,
the queued searches after it, and every unit and request whose search left the queues with the waypoints, flags and
goals or the path it got. Its golden lines (seeds 2-3 of the oracle, late, space and calamity profiles) come from
the C++ manager before it moved (R5b.1, branch rust-ai-path1).
CNTQ is the continent manager's queries and changes (EEAIContinentManager.cpp: CanGetTo, the area lookups by tile,
the id lists, the random areas, the connections, RepairPathArea, RemoveForestTile, UpdateWallUnit; the outermost call
of a thread): a kind, the inputs, the result (an area as its serial and type), after a change the FNV-1a 64 of the
state a CNTR record holds. Its golden lines (seeds 2-3 of the oracle, late, space and calamity profiles; the oracle's
recorded twice, equal) come from the C++ manager before its objects move (R5b.1, branch rust-ai-path1).
HULL is the AI hulls' geometry (lle/U2DPolygon.h, U2DConvexHull<long>: every SetPoints with its input and the whole
hull, GetClosestOutlinePoint, GetClosestPoints, GetClosestPoint, Contains and GetScanLines with a hash of the hull, the
input and the result), AREA the areas' geometry on it (EEAIArea::GetClosestPoints, GetClosestHullPoint,
GetHullDistanceSquared, GetTiles; EEAIContinent::GetClosestPoints, GetShoreInRegions). Only the outermost call of a
thread is recorded, not the calls it makes inside. Their golden lines come from the C++ (R5b.1, branch
rust-r5b-cont3).
CB** are the combat and unit formulas' records (ee/EECombatFormulas.h: damage, attack factor, elevation, morale, hit
points, healing, conversion, the ballistic pitch, the projectile arc, the reach and range tests, the damage rows): one
per call, the input record's bytes and the output's. Their golden lines come from the C++ formulas (R5b.2).
CBTC is the goals' and shots' trigger tests (ee/EECombatGoals.h: the plain reads, the lazy reads in order, the outcome),
folded 4096 tests to a record (count and FNV-1a 64), CBGS every goal step with its operations in order; their golden
lines come from the instrumented original C++ bodies (R5b.2, sixth round); the missile profile's golden lists them too.


The tech tree, event effect and calamity records (ee/EETechCapture.h: TQRS research starts, TTRS/TNRS/TNPR/TSOL/TEPO
research, prerequisites and epochs, TCST/TSUM costs, EVRN/EVAT/EVHP effects with the values before and after,
CALC/CALS/CALU calamities, TSWP the tech trees' sweep every five game minutes) are in every profile. The oracle's
computer players stay in the first epochs and never cast a calamity, so --profile late and space play other games
(later start epochs, the computer players' cheats, more players) and --profile calamity the oracle's game with every
calamity class cast in turn (EE-SIM --calamities); their digests are golden_cpp_<profile>.txt.
--profile missile is the oracle's game with EE-SIM --missile-sweep: when it ends, the players' units fire every missile
and torpedo class (CBMA/CBMH, the missile's flight steps, and its impact tests' CBGI/CBWI); its golden file lists only
those tags (and CBTC, CBGS), every other tag of it is the oracle profile's (reported as without a golden).
--profile effects is the oracle's game cut at ten game minutes with EE-SIM --effect-sweep: nothing records during the
game; when it ends, every swept 3D effect kind (ee_gfx effect_sweep.rs, EEEffectCaptureSweep: the blast wave, water
splash, tracers, disease, 3D projectile, shells, additive pass, citizen beam, teleport, virus, pulse cannon ball,
time warp, shield, screen flash; since the sixteenth round also the hurricane, nuclear explosion, energy wave, goal,
icon, tracer beam, command confirmation, energy wall, damage vent, farm, the smoke generators, particle emitter,
multi-effect and volcano; since the nineteenth round the 2D kinds, with a transformation and a line entry; since the
twentieth the three that start at a weapon tag point, on the armed unit; since the twenty-first the square marching
icons with the circular ones' graphic effects) is made in its world through each entry point that makes it, stepped, saved
and loaded: EFSW one record per case (the creation, the save, the load and repair, the second save), EFST and EFMU after
every update of the sweep. Its golden came from the C++ effects of f839d277 (R4.4, fourteenth, sixteenth and nineteenth rounds; the twentieth's
from the C++ of 2c6cd492, whose 2D kinds but the shockwave and confirmation were the original classes; the
twenty-first's from the C++ of cddb6963, whose particle, decals, marching icons and light glow were the original classes).
CAMU is the camera's whole state (ee/EEAppCapture.h: the poses, the view, the target, the followed units' ids, the
move's numbers, mode and flags, the path's keys, the viewport's clipping distances) at the start and end of every
EECameraControl::Update (the physics thread's each tick); its golden lines (oracle, scenario) come from the C++ camera
before it moved (app and world lane, round 1).
MAPC (the map around each outer EEMap terrain edit), MAPP (the terrain pitch and roll), MMPX (the mini map's terrain
pixels) and MMSN (every mini map cell each game minute) are in every profile, MAPS (EEMap's sight: only a wonder's) and
MAPK (the out-of-synch checksum: multiplayer only) where a game reaches them; --profile app types cheat lines and starts
storms (CHET, CHEF, CHLS, STRM; its golden also lists CAMU for the "goto" and "find" lines). Their goldens come from the
C++ before EEMap, EEMiniMap, EECheatCodes and EEEMStorm moved (app and world lane, round 2; ee/EEAppCapture.h).
TSGT (ee/EESightCapture.h; every profile) is the tile sight: when the outermost sight call returns (a tile's, a
player's of a tile, a sight circle or ring step, EEMap's, the fog and explore of the whole map), its kind, player,
arguments, tile range and an FNV-1a of that range's visibility words and mesh reference counts; also the whole map
every game minute. At the app profile's end, EE-SIM sweeps EEMap's AddSight and RemoveSight and the out-of-synch
checksum's windows (MAPS, MAPK and their TSGT; no other record). Its goldens (oracle, app) come from the C++ before
the tile sight moved (the object-storage plan's lane P).
WSTA (ee/EEAppCapture.h; the app profile) is EEWorld::RecordStatistics, the end-of-game scores (only a game left
runs it): at the app profile's end, after the sight sweep, the history's records and every player's resources and
statistics after it. Its golden comes from the C++ before the statistics moved (the app-core lane).
CALW (every calamity update with its state before and after and its world calls), CCAS (CanCastAt: the game's
calls and a sweep over every class, the computer players' first units and real points and targets), TRTE
(ResearchToEpoch's steps) and EVUN (the units an effect walks, with what applies and the values) were recorded from
the C++ before the calamity updates, CanCastAt, ResearchToEpoch and the effects' unit walks moved (R5b.2, round 2).
CALT (every calamity class's Start and Stop with the calamity's, its units' and the contagion manager's state and the
start's placed effects and sounds), CONT (every contagion helper update: the spread's candidates with their draws and
distances, the new, applied and removed units, the functors' damage) and TNWK (the tech tree's walks and tests:
Unlock, ResearchAll, ResearchKind, ObsoleteOutdatedNodes, MakeObsolete, SetObsolete, NeedsUnitMedia, GetBuildTime,
SetEpoch, AdvanceEpoch, SetNodeAvailable) were recorded from the C++ before those moved (R5b.2, round 3).
CALI (every calamity class as Initialize left it: the base fields, the effects and sounds by table index, the functor,
the class's own numbers; once, at the calamity game's first cast) and CALK (an active calamity's out-of-sync checksum,
its Save's bytes and the state a fresh calamity loads from them, and the contagion manager's checksum, Save bytes and
reload; every five game minutes, at each calamity's start and whenever a calamity's time alive crosses a multiple
of five seconds) are the calamity profile's (ee/EECalamityCapture.h), recorded from the C++ before the classes' data,
Initialize, media, Reset and the saves moved (calamities lane, round 1; golden for seeds 2-3; the starts' records
from the unmodified C++ of round 2).
GetBuildTime and NeedsUnitMedia, asked from the media loader's thread too, are TNMT: their records' order and count
depend on timing, so TNMT has no golden (TNWK was recorded again without them from the unmodified C++).
NM** are the game messages' records (ee/EEMessageCapture.h, R5b.4): NMIM every message the game's factory builds (the
bytes it came from, the bytes it exports again, its members as the import left them), NMSW the same for a sweep of
every game message type over edge payloads (once, at the first sweep), NMCU the box selection's unit packing, NMNE
the engine messages over edge payloads (with the players' inputs nested in the communications ticks). Their
golden lines come from the C++ codec (EEMessage.cpp's original ExportMessage/ImportMessage bodies).
NMDC is the messages' Execute decisions (ee_netmsg execute.rs: the selection id check, the resources): every call in
game, their tables over edge values once, the real players' prices, exchanges and refunds every five game minutes.
Its golden lines come from the C++ decisions (R5b.4 leaf 4).
USCK is the unit store's check (ee/EEUnitStore.h, R5b.4 leaf 5): at every physics tick and before every executed game
message, every unit of every player's list against its Rust record (the units compared; a difference stops EE-SIM with
exit code 3). USPK is the box selection's pick (EESelectPick): every game call and, every five game minutes, a sweep
over every player's units; its golden lines come from the C++ pick (EEPlayer::SelectUnits' loop). USFL is the active
groups' Fill test (EEFillMembers: which of a selection's units an active group takes for a formation slot): every
EEActiveGroup::Fill (the computer players' attack groups; the group commands) and, every five game minutes, every
player's units in every slot; its golden lines come from the C++ test (EEActiveGroup::Fill's loop).
USGC is the group commands' sweep (ee/EEUnitHost.h, ee_sim units/group_sweep.rs): every five game minutes, for every
player and a set of selections and arguments, the Rust body of a group command run over the dry host (every world
call logged, nothing changed); the original body's statements run over the same host must give the same log (else
EE-SIM exits 3). The record holds the Rust body's log.
AGPL is the active groups' sweep (--profile groups: EE-SIM --group-sweep, Units/EEActiveGroupSweep.cpp): no other game
makes an active group plan, so at the game's end every player's units get real group commands (moves, attacks,
gather and drop off, heal, explore, patrol, unload, disband, the spreads, the reserved destination tests), one record
per command with the group and every unit's goals, queues, command and formation place after it. Its golden lines
(seeds 2-5 and 7; seed 6 faults in the original's SetGroupPathGoals) come from the C++ bodies of EEActiveGroup.cpp
before they moved (R5b.4 round 35).
USTM is the unit step's leaves (ee/EEUnitStore.h, ee_units step.rs): one record per physics tick, the calls of the
reload, target and heal search countdowns and RegeneratePower and the FNV-1a of each call's kind, unit, inputs and
outputs. Its golden lines come from the C++ bodies (late 3, space 2); late 2, 6, 7 (the fishing-boat rebaseline's
games), late 4, 5, the oracle and space 3, 6, 7 (main's AI changes, the merge of a2c4347e), space 4, 5 and calamity
from the Rust bodies, whose every call the original's statements recheck while the capture runs (EE-SIM exits 3 on a
difference).
PMST is the physics models' step (EEPhysicsModel.cpp, the physics models' lane): one record per physics tick, the
count and FNV-1a of every EEPhysicsModel::Step call's unit, model, physics action before the step and the state the
models write after it (the location's matrix, velocities, push, roll, bob phase, collision time, state and blocker,
tile, arrival, animation, hit points, orientation, height). Its golden lines come from the C++ models (seeds 2-3 of
the oracle, late, space and calamity profiles, before the models moved to Rust).
SM** are the scenario manager's records (ee/EEScenarioCapture.h, R5b.5): SMCE every trigger condition's test, SMTE
every trigger's evaluation, SMOB every scenario object's, SMCP the player choices and SMAR the area queries outside an
object's evaluation, SMEX every effect run, SMEW the world after it (the effect's objects' units, the players, the
manager; R5b.5's eighth round), SMUP each trigger round. No random map has a trigger, so --profile
scenario plays a retail campaign scenario per seed (SCENARIOS, extracted from the data tree's campaign archives into
build/sim_capture/scenarios; EE-SIM --scenario); its golden file lists only the SM tags (recorded from the C++
scenario manager before its logic moved); its USCK stops the game on a mismatch like every profile's (a scenario's
path points, on the map in no list, are the store's unlisted records: R5b.4's fourteenth round).
AETP and AEFX are the area effects' records (EEAECapture.cpp; every profile): AETP every area-effect template as Init
left it (once), AEFX after every area-effect tick each unit's own effects (kind, location, checksum, strength, radius,
scale, immunity, the three modifiers of a probe value, the morale count, the Covers of its own unit), the effects
acting on it as owner and index, its hit points and cloaking, the active list and the running state's save bytes.
Their golden lines come from the C++ of the eight area-effect classes before they became one (calamities lane, round
3; seeds 2-3 of the oracle, late, space and calamity profiles).
CV** are the civilization builder lane's records (ee_game screens civ_capture.rs; every profile): CVMG once (the civilization
manager's and powers' data and every query over it, the premade civilizations' files loaded and matched), CVAP every
ApplyUpgrade (the player's fields and the category set's class upgrades before and after; a power level adds the tech
tree's nodes, the media count and HasPower), CVLD every EELoadCivilization, CVAF every EEApplyCivilizationFile with
the player's civilization after. Their golden lines come from the C++ manager, powers and files before they moved
(civilization builder lane, round 2; seeds 2-3 of the oracle, late, space, calamity and scenario profiles).
PLCE is the computer players' placement and resource centres (ee_sim::cp place_capture.rs; every profile): one record at
the return of every outermost call into EECPPlacement, an EECPResourceCenter or their free functions (the epoch
classes, EECPCountOwn, EECPNextPlaceSearch: the Lua verbs' ai.place), with the method, the player, the inputs and the
outputs (the result, out tiles, counts; the town centre tile and site lists, a centre's units and main unit (its active
flag in SetActive's and Load's), the player's centres after the searches). The gates' classic_lua builds through ai.find_site, so in the oracle,
late, space and calamity profiles PLCE holds the centres' bookkeeping only; --profile placement plays the oracle's
game with the boom and Age of AI scripts, whose verbs place through ai.place (the site searches). Its golden lines
(seeds 2-3 of the oracle, late, space, calamity and placement profiles) come from the C++ placement and centres before they moved into Rust (ee_sim::cp; AI lane B, round 2).
CPEV is the computer players' own calls (ee_sim::cp place_capture.rs; every profile, the thread that runs their Update):
one record per outermost WorkOutPopulation, Regroup, UpdateGroups, EnterEpoch, ChooseCivilization, EECPPendingEpoch,
AvoidsEnemies, CanProduce, RestoreManagers, DamageTaken, unit event (placed, taken, completed, goal done, stranded,
swapped), SetActive, EpochReached and PayImprovement, with its arguments, its result and the player's state when it
ends (the record EeCpFields, the favourite history, the units to kill, the danger zones, the centres with their active
flags, the town tile). Its golden lines (seeds 2-3 of the oracle, late, space, calamity and placement profiles) come
from the C++ before those bodies moved into Rust (ee_sim::cp events; AI lane B, round 2).
`replay` covers the formations, the combat formulas and the tech tree's records (ee_tech: TNRS, TNPR, TSOL, TSWP,
EVHP).
"""
import argparse
import concurrent.futures
import os
import pathlib
import struct
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import rust_build  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "build" / "sim_capture"
GOLDEN = ROOT / "tools" / "sim_capture" / "golden_cpp.txt"
# the games of a profile: EE-SIM's options after the seed (the oracle's: tools/sim_oracle.py)
PROFILES = {
    "oracle": ["--difficulty", "Hard", "--game-seconds", "2700", "--cheats", "none"],
    # from the Middle Ages, three computer players with the original's cheats: castles, priests, prophets
    "late": ["--difficulty", "Hard", "--game-seconds", "2700", "--cheats", "all", "--ai", "3", "--lobby", "183=#5"],
    # from the Atomic Age (WW I), to the space age's techs and powers
    "space": ["--difficulty", "Hard", "--game-seconds", "2700", "--cheats", "all", "--ai", "3", "--lobby", "183=#9"],
    # the oracle's game with every calamity class cast in turn (EE-SIM --calamities: the computer players cast none)
    "calamity": ["--difficulty", "Hard", "--game-seconds", "2700", "--cheats", "none", "--calamities"],
    # the oracle's game, then every missile class fired at its end (EE-SIM --missile-sweep: no game of the other
    # profiles flies a missile); its golden lists only the sweep's tags (CBMA, CBMH, CBGI, CBWI)
    "missile": ["--difficulty", "Hard", "--game-seconds", "2700", "--cheats", "none", "--missile-sweep"],
    # the oracle's game cut at ten minutes, then every swept 3D effect kind made, stepped, saved and loaded (EE-SIM
    # --effect-sweep: no other profile makes most of them); only the sweep records (EFSW, EFST, EFMU)
    "effects": ["--difficulty", "Hard", "--game-seconds", "600", "--cheats", "none", "--effect-sweep"],
    # a retail campaign scenario per seed (SCENARIOS; EE-SIM --scenario: the lobby's Play Scenario screen), the
    # scenario manager's triggers, conditions, objects, areas and effects (SM** records; no random map runs one)
    "scenario": ["--game-seconds", "1800", "--scenario", "{scenario}"],
    # from the Atomic Age (WW I), every five game minutes every player makes aircraft (airport, carrier and its deck
    # walk, navy yard), submarines, sea animals and spaceships and sends them at the next player (EE-SIM
    # --unit-sweep: no other profile steps those physics models); the map by seed (UNIT_MAPS: water or space)
    # the oracle's game to twenty minutes with EE-SIM --app-sweep: cheat lines typed at five game minutes, a storm of
    # each kind at ten (no game of the other profiles types a cheat or starts a storm); its golden lists the app and
    # world lane's tags (CHET, CHEF, CHLS, STRM, CAMU, MAP*, MM*); at its end EEMap's sight and checksum (MAPS, MAPK,
    # TSGT)
    "app": ["--difficulty", "Hard", "--game-seconds", "1200", "--cheats", "none", "--app-sweep"],
    "units": ["--difficulty", "Hard", "--game-seconds", "1500", "--cheats", "all", "--ai", "3", "--lobby", "183=#9",
              "--map-type", "{map}", "--unit-sweep"],
    # a small islands map from the Middle Ages to 90 game minutes, three computer players with the original's cheats:
    # from about 50 minutes their invasions load transports, meet them at the shore and unload on the other islands
    # (the transports' searches and tests: no other profile loads a transport)
    # the end sweep of real group commands (EE-SIM --group-sweep: no other game makes an active group plan): the start
    # epoch by seed (GROUP_EPOCHS), three computer players with the original's cheats, 15 game minutes; only AGPL
    "groups": ["--difficulty", "Hard", "--game-seconds", "900", "--cheats", "all", "--ai", "3", "--lobby", "{epoch}",
               "--group-sweep"],
    # the oracle's game with the two script AIs that place through the verbs' ai.place (data/ai/lib/verbs.lua: boom and
    # Age of AI; the gates' classic_lua places through ai.find_site), so the placement's site searches run (PLCE)
    "placement": ["--difficulty", "Hard", "--game-seconds", "2700", "--cheats", "none", "--engine", "boom,ageofai"],
    "transport": ["--difficulty", "Hard", "--game-seconds", "5400", "--cheats", "all", "--ai", "3", "--lobby", "183=#5",
                  "--map-type", "Small Islands"],
}

# the units profile's map by seed (seed 2 the first): water for the ships, space for the spaceships
UNIT_MAPS = ["Continental", "Planets Small"]

# the groups profile's start epoch by seed (seed 2 the first): the Middle Ages (priests, ships), the Atomic Age
# (aircraft, airports, carriers)
GROUP_EPOCHS = ["183=#5", "183=#9"]

# the scenario profile's games by seed (seed 2 the first): (campaign archive, scenario) of the data tree's
# Data/Campaigns, extracted once into build/sim_capture/scenarios (retail data: never committed)
SCENARIOS = [
    ("AOCRoman", "een1ve1s_a conqueror learns his trade"),
    ("AOCAsian", "een1ve1s_a new dynasty"),
    ("AOCPacific", "een1ve1s_carrier strike"),
    ("AOCRoman", "een1ve1s_the gallic wars"),
    ("AOCAsian", "een1ve1s_the breaking point"),
    ("AOCPacific", "een1ve1s_the meat grinder"),
]


def scenario_file(seed, data):
    """The scenario of a seed, extracted from its campaign archive in the data tree (once)."""
    sys.path.insert(0, str(ROOT / "tools"))
    sys.path.insert(0, str(ROOT / "tools" / "eedata"))
    import sim  # noqa: E402
    import ssa  # noqa: E402
    campaign, name = SCENARIOS[(seed - 2) % len(SCENARIOS)]
    out = OUT / "scenarios" / f"{name}.scn"
    if not out.exists():
        entries, _tags, d = ssa.read_ssa(sim.data_tree(data) / "Data" / "Campaigns" / f"{campaign}.ssa")
        key = next(k for k in entries if k.lower() == f"scenarios\\{name}.scn")
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(ssa.entry_bytes(d, *entries[key]))
    return out


def golden(profile):
    return GOLDEN if profile == "oracle" else GOLDEN.with_name(f"golden_cpp_{profile}.txt")


def seeds(text):
    out = []
    for part in text.split(","):
        a, _, b = part.partition("-")
        out += list(range(int(a), int(b or a) + 1))
    return out


def one(name, exe, seed, data, profile="oracle"):
    d = OUT / name
    d.mkdir(parents=True, exist_ok=True)
    capture, trace, report = d / f"capture-{seed}.bin", d / f"trace-{seed}.txt", d / f"report-{seed}.json"
    capture.unlink(missing_ok=True)
    env = dict(os.environ, EE_SIM_CAPTURE=str(capture.resolve()))
    args = [str(scenario_file(seed, data)) if v == "{scenario}" else UNIT_MAPS[(seed - 2) % len(UNIT_MAPS)]
            if v == "{map}" else GROUP_EPOCHS[(seed - 2) % len(GROUP_EPOCHS)] if v == "{epoch}" else v
            for v in PROFILES[profile]]
    r = subprocess.run([sys.executable, "-I", str(ROOT / "tools" / "sim.py"), "--data", data, "--slot",
                        f"capture-{name}-{seed}", "--exe", str(exe), "--", "--seed", str(seed), *args,
                        "--report", str(report), "--ai-trace", "--trace", str(trace)], cwd=ROOT, capture_output=True,
                       text=True, env=env)
    (d / f"log-{seed}.txt").write_text(r.stdout + r.stderr)
    return seed, r.returncode, capture.stat().st_size if capture.exists() else -1


def fnv(h, data):
    for b in data:
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return h


def digests(path):
    """{tag: [records, fnv]} over each record's tag, size and payload, in file order."""
    data = path.read_bytes()
    out, at = {}, 0
    while at < len(data):
        tag, size = struct.unpack_from("<II", data, at)
        name = struct.pack("<I", tag).decode("ascii", "replace")
        n, h = out.get(name, (0, 0xcbf29ce484222325))
        out[name] = (n + 1, fnv(h, data[at:at + 8 + size]))
        at += 8 + size
    return out


def rust_digest_lines(paths):
    """{seed: lines} from xtask capture-digest (rust/crates/xtask/src/capture_digest.rs: the same lines, the seeds in
    parallel, about a hundred times faster), or None when cargo or the tool is missing or fails."""
    if not paths or os.environ.get("EE_SIM_CAPTURE_PYTHON_DIGEST"):
        return None
    try:
        cargo = rust_build.cargo()
    except SystemExit:
        return None
    try:
        r = subprocess.run([cargo, "run", "-q", "--release", "-p", "xtask", "--", "capture-digest",
                            *(f"{seed}={p.resolve()}" for seed, p in paths)], cwd=rust_build.RUST,
                           env=rust_build.cargo_env(), capture_output=True, encoding="utf-8")
    except OSError:
        return None
    if r.returncode:
        print(f"  (xtask capture-digest failed, digesting in Python: {r.stderr.strip()[-300:]})", file=sys.stderr)
        return None
    out = {seed: [] for seed, _ in paths}
    for line in r.stdout.splitlines():
        out[int(line.split()[1])].append(line)
    return out


def digest_lines(name, seed_list):
    found = [(seed, OUT / name / f"capture-{seed}.bin") for seed in seed_list]
    found = [(seed, p) for seed, p in found if p.exists()]
    fast = rust_digest_lines(found)
    lines = []
    for seed in seed_list:
        p = OUT / name / f"capture-{seed}.bin"
        if not p.exists():
            lines.append(f"seed {seed} MISSING")
            continue
        if fast is not None:
            lines += fast[seed]
            continue
        for tag, (n, h) in sorted(digests(p).items()):
            lines.append(f"seed {seed} {tag} {n} {h:016x}")
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("name")
    r.add_argument("--exe", default=str(ROOT / "build" / "game" / ("EE-SIM.exe" if sys.platform == "win32" else "ee-sim")))
    r.add_argument("--jobs", type=int, default=2)
    r.add_argument("--data", default="open")
    for cmd in ("digest", "check", "replay"):
        s = sub.add_parser(cmd)
        s.add_argument("name")
        if cmd == "digest":
            s.add_argument("--write", action="store_true", help="write the digests to golden_cpp.txt")
    for s in sub.choices.values():
        s.add_argument("--seeds", default="2-7")
        s.add_argument("--profile", default="oracle", choices=sorted(PROFILES))
    a = ap.parse_args()
    seed_list = seeds(a.seeds)
    if a.cmd == "run":
        bad = 0
        with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
            for seed, code, size in ex.map(lambda s: one(a.name, a.exe, s, a.data, a.profile), seed_list):
                print(f"{a.name} seed {seed}: exit {code}, capture {size} bytes", flush=True)
                bad += code != 0 or size <= 0
        return 1 if bad else 0
    if a.cmd == "digest":
        lines = digest_lines(a.name, seed_list)
        print("\n".join(lines))
        if a.write:
            golden(a.profile).parent.mkdir(parents=True, exist_ok=True)
            golden(a.profile).write_bytes(("\n".join(lines) + "\n").encode())
        return 0
    if a.cmd == "check":
        want = [l for l in golden(a.profile).read_text().splitlines() if l.strip()]
        got = digest_lines(a.name, seed_list)
        want = [l for l in want if int(l.split()[1]) in seed_list]
        # a tag the golden file does not list for a seed has no golden yet: reported, not compared (the profile
        # goldens were recorded tag by tag as the leaves moved)
        gated = {(l.split()[1], l.split()[2]) for l in want}
        ungated = [l for l in got if (l.split()[1], l.split()[2]) not in gated]
        got = [l for l in got if (l.split()[1], l.split()[2]) in gated]
        for l in ungated:
            print(f"  no golden: {l}")
        if got == want:
            print(f"sim capture: PASS ({len(got)} digests equal to {golden(a.profile).name}"
                  f"{f', {len(ungated)} without a golden' if ungated else ''})")
            return 0
        for w, g in zip(want + [""] * len(got), got + [""] * len(want)):
            if w != g:
                print(f"  golden {w!r}\n  got    {g!r}")
        print("sim capture: FAIL")
        return 1
    files = [str(OUT / a.name / f"capture-{seed}.bin") for seed in seed_list]
    # this checkout's build/rust, as every cargo run of tools/rust_build.py
    codes = [rust_build.run_cargo(["run", "-q", "--release", "-p", crate, "--example", example, "--", *files])
             for crate, example in (("ee_sim", "formation_replay"), ("ee_sim", "combat_replay"),
                                    ("ee_sim", "tech_replay"))]
    return 1 if any(codes) else 0


if __name__ == "__main__":
    sys.exit(main())
