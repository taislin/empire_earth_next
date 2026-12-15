-- The boom personality (docs/AI_LUA_PLAN.md §4 and "S3 as built"): the owner's own play from the Prehistoric to the
-- Copper Age. Food first, towers at the town and the worked sites, a small mobile defence that grows with the threat
-- it sees, fishing from the Stone Age's first minute, no attacks; the next epoch is saved for once the town has its
-- citizens and asked for only when it is paid. After the Copper Age it keeps growing on farms and holds (S5 extends
-- it).
--
-- One plan table per epoch (PLAN: 1 Prehistoric, 2 Stone, 3 Copper and later) and a planner that runs it every step.
-- Everything it decides comes from the view and the previous step's results. Each minute it prints a `plan` line (the
-- epoch, saving, the threat, army, citizens, towers, boats, claim and the gatherers wanted) into the AI trace.
local V = require("lib.view")
local G = require("lib.groups")
local D = require("lib.defence")   -- the citizens' raid answer and militia (AI_RESEARCH §8.41)
local GD = require("lib.guard")    -- the home guard: its post, mix, focus fire (AI_RESEARCH §8.41)
local SC = require("lib.scout")    -- the watcher (plan.watch; off until benched)
local AT = require("lib.attack")   -- attacks in windows from strength (plan.attack; off until benched)
local N = require("lib.navy")     -- (plan.boat_guard: the warships that guard the fishing grounds)
local RD = require("lib.raid")     -- the owner's Stone raid of ~20 and the reserve (plan.raid; AI_RESEARCH §8.50)
local ES = require("lib.econ_stats")   -- the bench metrics (idle town centres, crowded patches)
local EU = require("lib.econ_units")   -- the economy on the per-unit interface (the second town centre ...)
local DM = require("lib.demand")       -- the split's stock correction and the saving ramp (balanced's rules)
local BO = require("lib.build_order")  -- the owner's build order, phase by phase (ECON.order, AI_RESEARCH §8.51)
local PL = require("lib.place")        -- (ECON.order) settlements touching their resource, built at that tile
local RC = require("lib.recover")      -- (BO.OPT.iron_recover) the lost gold and iron sites retaken, or replaced

-- the economy rules (docs/AI_RESEARCH.md §8.43): each one switchable for the bench
local ECON = {
    demand = false,         -- the stock correction of the gatherer split (lib.demand.correct)
    unreachable = false,    -- no reserve for an advance with a short resource nobody can gather
    ramp = false,           -- the epoch reserve ramps up (the plan's save_ramp) instead of all at once
    tc = false,             -- a second town centre (the plan's town_centers, tc_at; lib.econ_units)
    army_slack = false,     -- past the soldiers-first window the reserve waits for 3/4 of the light army only
    ratchet = false,        -- the epoch reserve never shrinks while kept (the army's margin cannot eat it)
    parallel = false,       -- the Stone Age's citizens and soldiers in parallel (the owner: no citizen stop for the army)
    full_target = false,    -- the gatherers aim at the advance's whole cost, not the army-lowered reserve
    food_dry = false,       -- the Prehistoric claim (and hunting) reaches farther when the forage runs dry
    wood_floor = false,     -- wood keeps its plan floor while under 150 (the settlements by the metals need it)
    account = false,        -- from the Copper Age the reserve is an epoch account of a share of the income (Age of AI)
    wood_surplus = false,   -- wood piled past what the plan spends soon: its gatherers down to WOOD_SURPLUS_KEEP (§8.51)
    places = false,         -- from the Copper Age the plan's `places` overrides: more mines, farms and metal gatherers
    paid_go = false,        -- from the Copper Age the next epoch is saved for (and its buildings built) once the stock
                            -- holds its cost, whatever the citizens or the minutes (§8.51)
    useful_cap = false,     -- from the Copper Age, as in the Prehistoric, no more citizens than the places have work for
    order = false,          -- the owner's build order (lib.build_order): the phases, their exact gatherers and buildings
    iron_guard = false,     -- from the Copper Age, while saving, the epoch's iron kept from the army's exemption (§8.51)
    iron_guard_stone = false,   -- (with iron_guard) the same from the Stone Age (the Copper save)
    iron_push = false,      -- from the Copper Age, while the save lacks iron: iron claimed further out, 18 on it, from
                            -- the food once the epoch's food is in stock (§8.51)
}

local PLAN = {
    {   -- Prehistoric
        -- the owner's build order (2026-11-08): no soldiers before the Stone Age, all the food to citizens (about 18
        -- on food, 5-10 wood, 4 iron, 2 gold, 2 stone), then the advance as soon as it is paid
        citizens = 32,          -- trained with no reserve on food up to here ...
        citizens_max = 36,      -- ... and from the food above the reserve up to here
        save_at = 32,           -- the citizens from which the next epoch is reserved ...
        save_after = 18,        -- ... or from this many minutes into the epoch
        -- the gatherers on wood, stone, gold and iron: by what each lacks of the stock the plan spends soon
        -- (stock_targets: the reserve, the buildings, boats and soldiers to come, and `bank`), at least `floor` while
        -- it lacks anything (wood: always), at most `cap`
        floor = {wood = 5, stone = 2, gold = 2, iron = 4},
        cap = {wood = 10, stone = 2, gold = 2, iron = 4},
        bank = {wood = 400, stone = 0, gold = 250, iron = 300},   -- kept for the next epochs (Copper: gold, iron)
        food_share = 55,        -- percent of the citizens on food at least
        food = 18,              -- citizens on food at least (the fishing boats come on top)
        patches = 3,            -- forage patches claimed at most
        hunt = 6,               -- hunters at most (one an animal, within the claim range: view.hunt)
        soldiers = 0,           -- the mobile defence when nothing threatens (none: the militia and the towers)
        soldiers_max = 0,       -- under a threat
        towers = 3,
        settlements = 6,        -- (§8.35/8.36: one by each worked patch, mine and forest edge, the owner; the
                                -- second home patch, iron, gold, stone, wood and a third patch)
        barracks = 1, ranges = 0,
        barracks_at = 28,       -- citizens: the first barracks stands when the Stone Age's army is trained
        town_centers = 1,       -- town centres (balanced's early_town_centers: a settlement filled with citizens) ...
        tc_at = 0,              -- ... from this many citizens
        boats = 0, docks = 0,
        claim_max = 30,
        claim_dry = 42,         -- (ECON.food_dry) the claim's reach while the food places are under half the food wanted
    },
    {   -- Stone
        -- first 20 soldiers (spearmen from two barracks, one defend group at home), then the citizens (18 food, 12
        -- gold, 12-18 iron, 6 stone, 10-15 wood, the boats on top), then the Copper Age
        citizens = 64, citizens_max = 90, save_at = 60, save_after = 10,
        -- (ECON.ramp: the reserve grows from nothing to the whole cost over these minutes into the epoch or these
        -- citizens; the Prehistoric keeps save_at / save_after: a ramp there held the citizens at 28, §8.43)
        save_ramp = {from_min = 6, full_min = 14, from_cit = 52, full_cit = 64},
        floor = {wood = 10, stone = 6, gold = 12, iron = 12},
        cap = {wood = 15, stone = 6, gold = 12, iron = 18},
        bank = {wood = 150, stone = 0, gold = 100, iron = 100},
        food_share = 25,
        food = 18,
        patches = 5,
        hunt = 8,
        soldiers = 20, soldiers_max = 30,
        -- (balanced's standing army: a quarter of the citizens, at least the owner's 20; on 32 seeds against the
        -- floor of 10: 6 defeats against 13 by the improved classic, 13 against 14 by the cheating one, AI_RESEARCH §8.41)
        army_per = 25, army_floor = 20,
        army_first = true,      -- the citizens wait (at the last epoch's count) until the soldiers are trained
        town_centers = 2, tc_at = 30,   -- (balanced: early_town_centers 2; research §4.2: a second citizen producer;
                                -- tc_float = n: only while the food floats n above the reserve, not benched yet)
        towers = 7,
        settlements = 12,       -- (§8.36: every worked mine has its own)
        barracks = 2, ranges = 1,
        barracks_at = 10,
        boats = 10, docks = 2,
        claim_max = 35,
    },
    {   -- Copper and later (S5 extends it)
        -- the same, with 2-3 granaries of farms; 12-18 gold, 12-18 iron, 6 stone, 15-20 wood
        citizens = 90, citizens_max = 100, save_at = 95, save_after = 25,
        save_ramp = {from_min = 15, full_min = 25, from_cit = 80, full_cit = 95},
        floor = {wood = 15, stone = 6, gold = 12, iron = 12},
        cap = {wood = 20, stone = 6, gold = 18, iron = 18},
        bank = {wood = 300, stone = 0, gold = 200, iron = 200},
        food_share = 25,
        food = 18,
        patches = 5,
        hunt = 8,
        soldiers = 20, soldiers_max = 60, army_per = 35, army_floor = 20,   -- (§8.50: a third of the citizens from Copper)
        barracks_at = 10,
        towers = 10,
        settlements = 14,
        barracks = 2, ranges = 2,
        boats = 10, docks = 2,
        farms = 24, granaries = 3,
        epoch_share = 50,       -- (ECON.account) percent of the income into the epoch account (Age of AI's 40, its army 65)
        town_centers = 2, tc_at = 30,
        claim_max = 45,
        -- (ECON.places, §8.51: from the Copper Age 12-20 citizens past the plan's places stood on wood, 30-40 on it
        -- against 18-20 wanted, while the next epoch waited on gold and iron) more places for them
        places = {mine_sites = 5, farms = 36, cap = {wood = 20, stone = 6, gold = 24, iron = 24}},
    },
}

local PASS_MS = 10000           -- the claims, the gatherers and the buildings every 10 s
local THREAT_MS = 90000         -- a threat seen keeps the town on guard this long
local THREAT_MIN = 2500         -- weaker than this (a scout) is left to the militia and the towers
local BACKOFF_MS = 60000        -- an order refused for want of a site or producer is not repeated for this long
local SITE_PLACES = 6           -- gatherers a mine unit holds (the mining limit); a forage patch holds 6 in all
local ORDER_MINE_REACH = 8     -- (ECON.order) tiles past the claim range a mine is still the town's (a drop site's reach)
local FAR_REACH = 45            -- tiles: how far a mineral with no site in the claim range is looked for (was 60:
                                -- on a Small map that is the other town, §8.35)
local UNKNOWN_REACH = 38        -- tiles: how far out a site is taken while no enemy town has been seen
local ENEMY_SHARE = 85          -- percent: a site is taken only this much nearer to the town than to an enemy town
local ENEMY_KEEP_OFF = 25       -- tiles: and never this near a seen enemy town
local HUNT_MAX = 6              -- hunters at most beside the patches (the owner: 6 hunt beside the patches)
local HUNTERS_PER_ANIMAL = 3    -- (as the C++ finder, kNextHuntersPerAnimal)
local SETTLE_AT_ONCE = 2        -- settlements going up (or queued) at once (§8.36)
local SETTLE_WAIT = 60000       -- a settlement ordered at a spot is not ordered there again for this long (queued, no
                                -- foundation yet: the site's has_drop does not show it)
local SETTLE_RANK = {food = 1, wood = 2, iron = 3, gold = 4, stone = 5}   -- whose drop site comes first
local SCOUT_AT = 90000          -- the first scout (a soldier) from here
local SCOUTS = 3                -- scouts sent at most (a new one when the last was lost)
local TOWER_STRENGTH = 4000     -- what a tower counts for against a threat (about three clubmen)
local BOATS_LOST_MS = 300000   -- fishing boats sunk within this long ...
local BOATS_LOST_MAX = 3        -- ... this many times: none are replaced until fewer are
local ARMY_FIRST_MIN = 5        -- minutes into the epoch the citizens wait at most for the army_first soldiers
local PER_GATHERER = 30         -- what one gatherer is counted on to bring in over the planning horizon (~6 min)
local WOOD_SURPLUS = 400        -- (ECON.wood_surplus) wood this far above its stock target is a surplus ...
local WOOD_SURPLUS_KEEP = 3     -- ... and keeps this many on wood (the Stone Age's wood sat at 1000-3000 with 15 on it)
local ESCORT_MIN = 2            -- soldiers an escort of a contested site takes at least (the guard keeps 2) ...
local ESCORT_MAX = 6            -- ... and at most
local ESCORT_WAIT = 120000      -- a new escort no sooner than this after the last one was sent

local MINERALS = {"stone", "gold", "iron"}
local TOWER_CLASSES = {"b_guard_tower_paleo", "b_guard_tower_copper", "b_guard_tower_bronze", "b_guard_tower_middle"}
-- never built for the SOL (as the classic ResearchCheapest), and houses: the boom has none
local NOT_FOR_SOL = {b_town_center = true, b_capitol = true, b_settlement = true, b_farm = true, b_granary = true,
                     b_house = true, b_dock = true}   -- (a dock for the SOL went 59 tiles out: the fish verb builds them, §8.35)
local TRAINERS = {"b_barracks", "b_archery_range"}

local M = {}

-- ---------------------------------------------------------------------------------------------------------------
-- view helpers

local function tower_class(view)
    for t = #TOWER_CLASSES, 1, -1 do
        if V.cost(view, TOWER_CLASSES[t]) ~= nil then
            return TOWER_CLASSES[t]
        end
    end
    return nil
end

local function tower_counts(view)
    local n, finished, busy = 0, 0, false
    for _, t in ipairs(TOWER_CLASSES) do
        local b = V.buildings(view, t)
        if b ~= nil then
            n = n + V.total(b)
            finished = finished + b.finished
            busy = busy or b.unfinished + b.queued > 0
        end
    end
    return n, finished, busy
end

local function going_up(entry)
    return entry ~= nil and entry.unfinished + entry.queued > 0
end

-- the sites holding a resource, the home ones (the start resources by the town) first, then nearest first (patch:
-- forage patches only); a centre may hold two minerals
local function sites_of(view, resource, patch)
    local list = {}
    for _, s in ipairs(view.sites) do
        if s.holds[resource] > 0 and (not patch or s.patch) then
            list[#list + 1] = s
        end
    end
    table.sort(list, function(a, b)
        if a.home ~= b.home then
            return a.home
        end
        if a.distance ~= b.distance then
            return a.distance < b.distance
        end
        return a.index < b.index
    end)
    return list
end

-- ---------------------------------------------------------------------------------------------------------------
-- the parts of the plan

-- the stock of each resource but food that the plan will spend soon: the next epoch's cost while it is reserved,
-- the buildings, boats and soldiers still to come, and the plan's bank
local function stock_targets(view, plan, reserve, towers, soldiers_wanted)
    local t = {wood = plan.bank.wood, stone = plan.bank.stone, gold = plan.bank.gold, iron = plan.bank.iron}
    local function add(type, n)
        local c = V.cost(view, type)
        if c ~= nil and n > 0 then
            for _, r in ipairs({"wood", "stone", "gold", "iron"}) do
                t[r] = t[r] + c.cost[r] * n
            end
        end
    end
    for _, r in ipairs({"wood", "stone", "gold", "iron"}) do
        t[r] = t[r] + reserve[r]
    end
    add("b_barracks", math.min(plan.barracks - V.total(V.buildings(view, "b_barracks")), 1))
    add("b_archery_range", math.min(plan.ranges - V.total(V.buildings(view, "b_archery_range")), 1))
    add("b_settlement", math.min(plan.settlements - V.total(V.buildings(view, "b_settlement")), 2))
    add("b_dock", plan.docks - V.total(V.buildings(view, "b_dock")))
    local boat = V.cost(view, "s02_fishing_boat_stone")
    if boat ~= nil then
        add("s02_fishing_boat_stone", math.min(plan.boats - view.boats - boat.requested - boat.in_production, 4))
    end
    local tower = nil
    for i = #TOWER_CLASSES, 1, -1 do
        if tower == nil and V.cost(view, TOWER_CLASSES[i]) ~= nil then
            tower = TOWER_CLASSES[i]
        end
    end
    if tower ~= nil then
        add(tower, math.min(plan.towers - towers, 2))
    end
    if plan.farms ~= nil then
        add("b_farm", math.min(plan.farms - V.total(V.buildings(view, "b_farm")), 3))
    end
    -- the soldiers still wanted, at the cost of the soldiers trained (the cheapest of each trainer built, in turn)
    if soldiers_wanted > view.army_count then
        local kinds = {}
        for _, k in ipairs(TRAINERS) do
            local best = nil
            for _, c in ipairs(view.costs) do
                if not c.building and c.military and c.producer == k and c.producers > 0
                        and (best == nil or V.sum(c.cost) < V.sum(best.cost)) then
                    best = c
                end
            end
            if best ~= nil then
                kinds[#kinds + 1] = best.type
            end
        end
        local n = soldiers_wanted - view.army_count
        for i, k in ipairs(kinds) do
            add(k, (n + #kinds - i) // #kinds)
        end
    end
    return t
end

-- a site the gatherers can be sent to now: no enemy or danger near, not by another player's land (a claimed site not
-- seen yet is gathered from all the same: the first gatherer there explores it)
local function open_site(s)
    if D.site_blocked(s.x, s.y) then
        return false   -- (lib.defence hurt_safety: hurt there lately, AI_RESEARCH §8.41)
    end
    return s.blocked == nil or s.blocked == "unexplored"
end

-- a place the town may expand to (§8.35, the owner's fifth playtest: a settlement queued 50 tiles out in the other
-- town, 80 citizens lost walking and building there): the home sites always; else well nearer to the town than to
-- any enemy town seen (ENEMY_SHARE), never within ENEMY_KEEP_OFF of one, and while no enemy town has been seen not
-- past UNKNOWN_REACH
local function our_side(view, x, y, distance, home)
    if home then
        return true
    end
    local seen = false
    for _, e in ipairs(view.enemies) do
        if e.town_x ~= nil and e.town_x >= 0 then
            seen = true
            local dx, dy = x - e.town_x, y - e.town_y
            local d2 = dx * dx + dy * dy
            if d2 <= ENEMY_KEEP_OFF * ENEMY_KEEP_OFF
                    or distance * distance * 10000 > d2 * ENEMY_SHARE * ENEMY_SHARE then
                return false
            end
        end
    end
    return seen or distance <= UNKNOWN_REACH
end

local function safe_site(view, s)
    return our_side(view, s.x, s.y, s.distance, s.home)
end

-- the gatherers a site holds for a resource (the view's capacity: 6 a forage patch, the mining limit a mine unit)
local function places_of(s, resource)
    if s.capacity ~= nil and s.resource == resource then
        return s.capacity
    end
    if s.patch then
        return SITE_PLACES
    end
    return s.holds[resource] * SITE_PLACES
end

-- the claims of one resource: the nearest open sites whose places hold the gatherers wanted, at least one while any
-- are wanted, at most `most` (a claimed one under a passing threat is kept), are marked in `keep` and claimed. The
-- patches stay inside the claim range; the minerals are looked for out to FAR_REACH, nearest first (the claim range
-- holds a few small mines; the larger ones lie farther out). A mineral with no open site kept contests the nearest
-- one only enemy soldiers keep the gatherers off (not a tower, a danger zone or another player's land): it is kept
-- and claimed, and the escort holds it (§8.34). Only sites on the town's side (safe_site, §8.35); a claimed one under
-- a tower (or with one on the way) is not kept. Returns the places the kept sites hold, the contested site (nil: none)
-- and the places of the kept sites the gatherers can go to now (open).
local claim_far = {}   -- (ECON.iron_push) the minerals claimed out to FAR_REACH this pass, on the town's side

local function claim_sites(view, order, keep, resource, patch, wanted, most, range, skip)
    local want_sites = 0
    if wanted > 0 then
        want_sites = (wanted + SITE_PLACES - 1) // SITE_PLACES
    end
    if want_sites > most then
        want_sites = most
    end
    -- (ECON.order, the owner: "only claim iron/gold near home") the minerals within the claim range only
    -- (C7: the minerals within the town's own area, the claim range and a drop site's reach past it; safe_site keeps
    -- them on the town's side, never toward the enemy)
    local reach = patch and range or (ECON.order and not claim_far[resource] and range + ORDER_MINE_REACH or FAR_REACH)
    local kept, places, open, open_places = 0, 0, 0, 0
    local list = sites_of(view, resource, patch)
    for _, s in ipairs(list) do
        if kept < want_sites and (open_site(s) or (s.claimed and (s.blocked == "enemy_near" or s.blocked == "danger")))
                and s.distance <= reach and safe_site(view, s) and not (skip ~= nil and skip[s.index]) then
            kept = kept + 1
            places = places + places_of(s, resource)
            keep[s.index] = true
            if open_site(s) then
                open = open + 1
                open_places = open_places + places_of(s, resource)
            end
            if not s.claimed then
                order("claim_" .. resource, {verb = "claim", site = s.index})
            end
        end
    end
    local contest = nil
    if open == 0 and want_sites > 0 and not patch then
        for _, s in ipairs(list) do
            if contest == nil and s.blocked == "enemy_near" and s.distance <= reach and safe_site(view, s) then
                contest = s
                if not keep[s.index] then
                    keep[s.index] = true
                    places = places + places_of(s, resource)
                    if not s.claimed then
                        order("claim_" .. resource, {verb = "claim", site = s.index})
                    end
                end
            end
        end
    end
    return places, contest, open_places
end

-- every claimed patch or mine the plan does not keep is released (the start-up claims far ones)
local function release_unkept(view, order, keep)
    for _, s in ipairs(view.sites) do
        if s.claimed and not keep[s.index]
                and (s.patch or s.holds.stone > 0 or s.holds.gold > 0 or s.holds.iron > 0) then
            order("release", {verb = "release", site = s.index})
        end
    end
end

-- a variant's settings before the game starts (data/ai/boom_order.lua; each seat has its own Lua state, so a variant's
-- module changes only its own seat): econ = ECON switches, plan = PLAN fields from the Stone Age on, defence =
-- lib.defence options, order = lib.build_order's BO.OPT
function M.configure(o)
    for k, v in pairs(o.econ or {}) do
        ECON[k] = v
    end
    for age = 2, #PLAN do
        for k, v in pairs(o.plan or {}) do
            PLAN[age][k] = v
        end
    end
    -- A restored script skips init. Apply the derived timings when the module loads in either case.
    D.configure(o.defence)
    for k, v in pairs(o.order or {}) do   -- (lib.build_order's BO.OPT)
        BO.OPT[k] = v
    end
    return M
end

function M.init(view, memory)
    memory.backoff = {}
    memory.tags = {}
    memory.threat_until = 0
    D.setup()   -- (the engine's militia and danger-zone reflexes off: lib.defence does both)
    local parts = {}
    for _, t in ipairs({"citizen", "b_barracks", "b_settlement", "b_guard_tower_paleo", "inf01_clubman",
                        "inf01_rock_thrower"}) do
        local c = V.cost(view, t)
        if c then
            parts[#parts + 1] = string.format("%s=%d/%d/%d/%d/%d", t, c.cost.food, c.cost.wood, c.cost.stone,
                c.cost.gold, c.cost.iron)
        end
    end
    local n = view.next_epoch_cost
    print(string.format("boom init next=%d/%d/%d/%d/%d sol=%d %s", n.food, n.wood, n.stone, n.gold, n.iron,
        view.sol_missing, table.concat(parts, " ")))
    return {}
end

function M.step(view, memory)
    local orders, tags, spots = {}, {}, {}
    -- an order, with the tag its refusals are remembered by (and the spot, for a building at a site)
    local function order(tag, o, spot)
        if (memory.backoff[tag] or 0) > view.time then
            return false
        end
        orders[#orders + 1] = o
        tags[#tags + 1] = tag
        spots[#spots + 1] = spot or ""
        return true
    end

    -- the previous step's refusals: an order with no site or producer waits a minute; a site with no room for a
    -- building is passed over for five
    memory.bad_spots = memory.bad_spots or {}
    for i, r in ipairs(view.results) do
        local tag = memory.tags[i]
        if r.reason == "unexplored" and memory.settle_at ~= nil and memory.spots ~= nil and memory.spots[i] ~= nil then
            -- (§8.36: a citizen walks to the site and stands there; the settlement is ordered again next pass, once
            -- its tiles are in sight)
            memory.settle_at[memory.spots[i]] = nil
        end
        if tag == "tech" and r.code == "refused" and memory.tech_last ~= nil and memory.techs ~= nil then
            -- (a gathering tech refused: busy, no producer yet; tried again later; not in this epoch: next epoch)
            memory.tech_fail = memory.tech_fail or {}
            local n = (memory.tech_fail[memory.tech_last] or 0) + 1
            memory.tech_fail[memory.tech_last] = n
            memory.techs[memory.tech_last] = n >= 3 or nil   -- (three refusals: given up, the next one comes)
            memory.backoff[tag] = view.time + BACKOFF_MS
        end
        if tag ~= nil and r.code == "refused" and tag == "improve_atk" then
            if r.reason == "requirements" or r.reason == "bad_argument" or r.reason == "not_in_epoch" then
                memory.improved_atk = memory.improve_atk_class
            end
            memory.backoff[tag] = view.time + BACKOFF_MS
        elseif tag ~= nil and r.code == "refused" and tag == "improve" then
            -- a tower improvement: no level left waits for the next tower class, else a minute
            if r.reason == "requirements" or r.reason == "bad_argument" or r.reason == "not_in_epoch" then
                memory.improved = memory.improve_class
            end
            memory.backoff[tag] = view.time + BACKOFF_MS
        elseif tag ~= nil and r.code == "refused"
                and (r.reason == "no_site" or r.reason == "no_producer" or r.reason == "unsafe") then
            local spot = memory.spots ~= nil and memory.spots[i] or ""
            if spot ~= "" then
                memory.bad_spots[spot] = view.time + 5 * BACKOFF_MS
            else
                memory.backoff[tag] = view.time + BACKOFF_MS
            end
            if tag == "granary" and r.reason == "no_site" then
                memory.grow_claim = true   -- a granary (and its farms) finds room only round the claimed land
            end
        end
    end
    for _, e in ipairs(view.events) do
        if e.kind == "no_site" and (e.type == "b_granary" or e.type == "b_farm") then
            memory.grow_claim = true
        end
        if e.kind == "unit_lost" and string.find(e.type, "fishing_boat", 1, true) then
            memory.boats_lost = memory.boats_lost or {}
            for _ = 1, e.count do
                memory.boats_lost[#memory.boats_lost + 1] = view.time
            end
        end
    end
    -- the boats sunk in the last BOATS_LOST_MS (warships on the fishing waters: no new boats for them to sink)
    local sunk = {}
    for _, t in ipairs(memory.boats_lost or {}) do
        if view.time - t < BOATS_LOST_MS then
            sunk[#sunk + 1] = t
        end
    end
    memory.boats_lost = sunk
    for _, k in ipairs(ai.keys(memory.bad_spots)) do
        if memory.bad_spots[k] <= view.time then
            memory.bad_spots[k] = nil
        end
    end
    local function spot_of(site)
        return site.x .. "," .. site.y
    end

    if view.town_x < 0 then
        memory.tags, memory.spots = tags, spots
        return orders   -- no town centre: nothing to build on
    end
    local age = view.epoch < 2 and view.epoch + 1 or 3
    local plan = PLAN[age]
    if ECON.places and plan.places ~= nil then
        local p = {}
        for k, v in pairs(plan) do
            p[k] = v
        end
        for k, v in pairs(plan.places) do
            p[k] = v
        end
        plan = p
    end
    -- (ECON.order) the phase of the owner's build order, its plan overlay; memory.phase is the army's signal
    local phase = nil
    if ECON.order then
        phase = BO.phase(view, memory)
        plan = BO.plan(plan, phase)
        -- (BO.OPT.owner_barracks, the owner's log: the barracks at 2.4 minutes, after the patches' centres and before
        -- the mines'; ours stood at 11-14.5 with barracks_at 24 citizens) the Prehistoric barracks with the first citizens
        if BO.OPT.owner_barracks and phase == "pre" then
            plan.barracks_at = BO.OWNER_BARRACKS_AT
        end
        -- (BO.OPT.early_towers, the owner's log: towers at 1.1 and 6.9 minutes; the classic's first raid came at 4-8
        -- minutes against 0-2 towers) the Prehistoric towers from EARLY_TOWERS_AT citizens
        if BO.OPT.early_towers and phase == "pre" then
            plan.tower_at = BO.EARLY_TOWERS_AT
        end
        -- (BO.OPT.cit_parity, the owner's income parity: the Lua classic trains past its saving and stood at 146
        -- citizens to boom's 91 at 60 minutes, in the same epoch) from the Stone Age's growth, once an enemy town is
        -- seen bigger than the plan, the citizen target follows it: the most of its citizens seen at once plus
        -- CIT_PARITY_MARGIN, up to CIT_PARITY_MOST (the Prehistoric keeps the owner's 32)
        memory.cit_seen = memory.cit_seen or 0
        for _, e in ipairs(view.enemies or {}) do
            memory.cit_seen = math.max(memory.cit_seen, e.citizens_seen or 0)
        end
        if (BO.OPT.cit_parity or BO.OPT.army_parity) and view.time - (memory.parity_seen_t or -300000) >= 300000 then
            memory.parity_seen_t = view.time
            local parts = {}
            for _, e in ipairs(view.enemies or {}) do
                parts[#parts + 1] = string.format("p%d:cit=%d,army=%d,last=%d", e.player, e.citizens_seen or -1,
                    e.seen_army or -1, (e.last_seen or 0) // 1000)
            end
            print("parity seen " .. table.concat(parts, " "))
        end
        -- (BO.OPT.cit_grow: scouting sees the enemy town only in passing, citizens_seen 0-12 all game against the Lua
        -- classic's 140-180, so cit_parity never fires; the owner's income parity without the sighting) the developed
        -- Stone town and the Copper town grow on to CIT_GROW[phase], the citizens past the plan trained from the food
        -- above the reserve as citizens_max already is
        if BO.OPT.cit_grow and BO.CIT_GROW[phase] ~= nil and BO.CIT_GROW[phase] > plan.citizens_max then
            plan.citizens_max = BO.CIT_GROW[phase]
        end
        -- (BO.OPT.raid_towers: the towers stood at 7-9 against the Lua classic's 40-70-soldier attacks as against the
        -- C++'s 5-7) from the Stone Age, one more tower per RAID_TOWER_PER raiders of the largest raid met in the claim
        -- range in the last RAID_TOWER_MS, up to RAID_TOWER_MOST
        if BO.OPT.raid_towers and phase ~= "pre" then
            local r = (view.claim_range or 30) + 5
            for _, cl in ipairs(D.clusters()) do
                local dx, dy = cl.x - view.town_x, cl.y - view.town_y
                if dx * dx + dy * dy <= r * r and (memory.raid_big == nil or cl.n >= memory.raid_big.n
                        or view.time - memory.raid_big.t > BO.RAID_TOWER_MS) then
                    memory.raid_big = {n = cl.n, t = view.time}
                end
            end
            local big = memory.raid_big
            if big ~= nil and view.time - big.t <= BO.RAID_TOWER_MS then
                local add = big.n // BO.RAID_TOWER_PER
                local t = math.min((plan.towers or 0) + add, BO.RAID_TOWER_MOST)
                if t > (plan.towers or 0) then
                    if (memory.raid_towers_said or 0) ~= t then
                        memory.raid_towers_said = t
                        print(string.format("raid towers want=%d raid=%d plan=%d", t, big.n, plan.towers or 0))
                    end
                    plan.towers = t
                    if plan.towers_saving ~= nil then
                        plan.towers_saving = math.max(plan.towers_saving, t)
                    end
                end
            end
        end
        if BO.OPT.cit_parity and phase ~= "pre" and phase ~= "stone_start" then
            local want = math.min(memory.cit_seen + BO.CIT_PARITY_MARGIN, BO.CIT_PARITY_MOST)
            if want > plan.citizens_max then
                if (memory.cit_parity_said or 0) + 10 <= want then
                    memory.cit_parity_said = want
                    print(string.format("parity citizens want=%d seen=%d plan=%d", want, memory.cit_seen,
                        plan.citizens_max))
                end
                plan.citizens, plan.citizens_max = math.max(plan.citizens, want), want
            end
        end
    end
    PL.afford_retry = ECON.order and (BO.OPT.settle_afford or BO.OPT.mines_early) or false
    PL.blocked_skip = ECON.order and BO.OPT.blocked_skip or false
    if memory.barracks_at == nil and ((V.buildings(view, "b_barracks") or {}).finished or 0) >= 1 then
        memory.barracks_at = view.time   -- (the first barracks standing: BO.OPT.mines_after_barracks)
    end
    -- (BO.OPT.owner_mines / pre_mines: the owner's mines; lib.place takes no food gatherer to build)
    local pre_mines = ECON.order and (BO.OPT.owner_mines or BO.OPT.pre_mines)
    PL.no_food_builders = pre_mines or false
    BO.wood_cap = nil
    -- (BO.OPT.pre_wood_cap, the owner's 5-8 wood in the Prehistoric: with the food short the fill's leftover went to wood,
    -- 13-21 of it; the leftover stays idle (gather exact = 2) for the patches' and mines' settlements and the hunting)
    local pre_cap = ECON.order and BO.OPT.pre_wood_cap and phase == "pre"
    if pre_cap then
        BO.wood_cap = BO.PRE_WOOD_MOST
    end
    -- (the dock and 10 boats first, the owner's from his 575 bank: with no bank the cap waits for the boats)
    if ECON.order and BO.OPT.owner_mines and (phase == "stone_start" or phase == "stone_grow")
            and (view.time - view.epoch_start) < BO.STONE_WOOD_MIN * 60000 and view.boats >= 10 then
        BO.wood_cap = BO.STONE_WOOD
    end
    if plan.army_per ~= nil then
        plan = GD.scaled(plan, view.citizens, view.epoch)   -- (the light army by the workers, balanced's rule: lib.guard)
    end
    local citizen = V.cost(view, "citizen")
    local in_epoch = (view.time - view.epoch_start) // 60000
    local towers, towers_built, towers_busy = tower_counts(view)

    -- the threat: enemy soldiers on the claimed land stronger than a scout, kept in mind for a while; what the towers
    -- and the army cannot hold is what the army must grow by
    if view.threat_strength >= THREAT_MIN then
        memory.threat_until = view.time + THREAT_MS
        memory.threat = math.max(memory.threat or 0, view.threat_strength)
    elseif view.time > (memory.threat_until or 0) then
        memory.threat = 0
    end
    local threatened = view.time <= (memory.threat_until or 0) and (memory.threat or 0) > 0
    -- the strongest army seen of an enemy in the last five minutes (what scouting there is)
    local seen = 0
    for _, e in ipairs(view.enemies) do
        if e.last_seen > 0 and view.time - e.last_seen <= 300000 and e.seen_army > seen then
            seen = e.seen_army
        end
    end

    -- the army wanted: the light defence, more for an army seen, more again under a threat
    local per = view.army_count > 0 and view.army_strength // view.army_count or 1000
    if per < 500 then
        per = 500
    end
    local soldiers_wanted = plan.soldiers + seen // 2   -- (S4: the scout sees the army coming)
    local short_strength = 0
    if threatened then
        short_strength = memory.threat * 3 // 2 - view.army_strength - towers_built * TOWER_STRENGTH
        if short_strength > 0 then
            soldiers_wanted = math.max(soldiers_wanted, view.army_count + (short_strength + per - 1) // per)
        end
    end
    if soldiers_wanted > plan.soldiers_max then
        soldiers_wanted = plan.soldiers_max
    end
    -- (BO.OPT.army_parity, the owner's parity: the Lua classic's army stood at 46 at 75 minutes and 72 at 90 to boom's
    -- 19-21, and its attacks from 75 minutes finished boom) from the Stone Age, the army follows the largest enemy army
    -- seen at once in the last ARMY_PARITY_MS: ARMY_PARITY_PCT percent of it, up to ARMY_PARITY_MOST, past soldiers_max
    if ECON.order and BO.OPT.army_parity and age >= 2 then
        memory.army_seen = memory.army_seen or {}
        local big = 0
        for _, e in ipairs(view.enemies) do
            local k = tostring(e.player)
            local a = memory.army_seen[k]
            if e.last_seen > 0 and (a == nil or e.seen_army >= a.n or view.time - a.t > BO.ARMY_PARITY_MS) then
                memory.army_seen[k] = {n = e.seen_army, t = view.time}
                a = memory.army_seen[k]
            end
            if a ~= nil and view.time - a.t <= BO.ARMY_PARITY_MS then
                big = math.max(big, a.n)
            end
        end
        local want = math.min(big * BO.ARMY_PARITY_PCT // 100, BO.ARMY_PARITY_MOST)
        if want > soldiers_wanted then
            if (memory.army_parity_said or 0) + 10 <= want then
                memory.army_parity_said = want
                print(string.format("parity army want=%d seen=%d army=%d", want, big, view.army_count))
            end
            soldiers_wanted = want
        end
    end
    -- (plan.soldier_pace, off; the owner's Stone Age: 3 soldiers at +2 min, 6 at +5.5, 9 at +8.5 - boom-econ found the 8
    -- trained at once took a third of the Stone food) in the Stone Age, one soldier per soldier_pace ms after the advance,
    -- all at once while enemy soldiers are in sight or under a threat
    if plan.soldier_pace ~= nil and view.epoch == 1 and not threatened and #D.clusters() == 0 then
        local paced = 1 + (view.time - view.epoch_start) // plan.soldier_pace
        soldiers_wanted = math.min(soldiers_wanted, math.max(paced, view.army_count))
    end
    -- (plan.emergency, off; AI_RESEARCH §8.41 D6, balanced's prehistoric_army "unless a stronger enemy is near"): while
    -- a wave of lib.defence's wave size is seen in the claim range, up to this many soldiers (and a barracks), the
    -- reserve giving way; none once it has been gone 60 s
    local emergency = false
    if plan.emergency ~= nil then
        for _, cl in ipairs(D.clusters()) do
            local r = view.claim_range + 5
            local dx, dy = cl.x - view.town_x, cl.y - view.town_y
            if cl.n >= D.opts.wave_size and dx * dx + dy * dy <= r * r then
                memory.emergency_until = view.time + 60000
            end
        end
        emergency = view.time <= (memory.emergency_until or -1)
        if emergency then
            soldiers_wanted = math.max(soldiers_wanted, plan.emergency)
        end
    end
    -- (plan.raid, the owner's build order: the raid force on top while it builds, the home reserve beside it while
    -- it is out; lib.raid)
    if plan.raid or memory.raid ~= nil then
        soldiers_wanted = math.min(RD.wanted(memory, soldiers_wanted), math.max(plan.soldiers_max, soldiers_wanted))
    end
    -- (BO.OPT.soldiers_after_boats, §8.51: stone_start's soldiers took 38 of its 131 food a minute while the town centres
    -- waited on food; the owner: the dock and 10 boats at once, the troops about one a minute after) no new soldier in
    -- stone_start before 10 boats, unless threatened or enemy soldiers are in sight
    if ECON.order and BO.OPT.soldiers_after_boats and phase == "stone_start" and view.boats < 10 and not threatened
            and #D.clusters() == 0 then
        soldiers_wanted = math.min(soldiers_wanted, view.army_count)
    end
    -- (BO.OPT.iron_recover, the owner: under 2 working gold or iron sites the town spends its stockpile on the strongest
    -- force it can build, to retake the lost site)
    local recover_urgent = ECON.order and BO.OPT.iron_recover and RC.urgent(memory)
    if recover_urgent then
        -- (BO.OPT.recover_cap: only the force check's need; every K3f operation was existential, and the whole
        -- soldiers_max cost 6 citizens at 60 minutes against K0 on 64 seeds)
        local cap = plan.soldiers_max
        if BO.OPT.recover_cap and RC.need(memory) ~= nil then
            cap = math.min(cap, RC.need(memory))
        end
        soldiers_wanted = math.max(soldiers_wanted, cap)
    end
    local army_short = view.army_count < soldiers_wanted
    -- the reserve gives way to the army under a threat it cannot hold, or with less than the light army (towers do not
    -- stand in for an empty army: they cover only the land round them)
    local scramble = (threatened and plan.soldiers_max > 0 and (short_strength > 0 or view.army_count < plan.soldiers))
        or (emergency and army_short) or (recover_urgent and army_short)

    -- saving for the next epoch: once the town has its citizens (or the epoch has run long) the reserve holds the
    -- advance's cost, and the advance is asked for only when it is paid. From the Stone Age the gold and iron are kept
    -- from the epoch's start (nothing but soldiers spends them)
    local last = view.epoch >= view.last_epoch
    local saving = not last and not view.advancing
        and (view.citizens >= plan.save_at or in_epoch >= plan.save_after)
    -- (§8.51, seed 2 against Age of AI: 20 minutes into the Copper Age the stock held the Bronze Age's cost twice over,
    -- 4284 food, 1296 gold and iron, and the town waited for save_after) a cost the stock already holds is saved for
    if ECON.paid_go and age >= 3 and not last and not view.advancing and not saving then
        local holds = true
        for _, r in ipairs(V.resources) do
            holds = holds and view.stock[r] >= view.next_epoch_cost[r]
        end
        saving = holds
    end
    if ECON.order and not last and not view.advancing then
        saving = BO.saving(view, memory, phase, saving)
    end
    -- (lib.demand, balanced's epoch_pressure start/full) the reserve ramps up to the advance's cost
    local pressure = saving and 100 or 0
    if ECON.ramp and plan.save_ramp ~= nil and not last and not view.advancing then
        pressure = DM.pressure(plan.save_ramp, view.time - view.epoch_start, view.citizens)
        saving = pressure > 0
    end
    local cost = view.next_epoch_cost
    -- the light army comes before the reserve: what its missing soldiers cost is left out of it
    local missing = plan.soldiers - view.army_count
    if ECON.army_slack and in_epoch >= ARMY_FIRST_MIN then
        -- (§8.43) past the soldiers-first window the reserve leaves out only the first three quarters of the light
        -- army: a town 2 soldiers short (iron-bound, 18 of 20) kept the reserve at 0 for 10 minutes, and the citizens
        -- took the Copper Age's food
        missing = plan.soldiers * 3 // 4 - view.army_count
    end
    local soldier_cost = nil
    for _, c in ipairs(view.costs) do
        if not c.building and c.military and c.producer == "b_barracks"
                and (soldier_cost == nil or V.sum(c.cost) < V.sum(soldier_cost)) then
            soldier_cost = c.cost
        end
    end
    -- the epoch's tower upgrade (cheap) before the reserve
    local upgrade = V.tower_upgrade(view, memory)
    if upgrade ~= nil and order("tower_upgrade", upgrade) then
        memory.tower_up_at = #orders
    end
    -- a resource of the advance the army never spends from the reserve: one nearly paid (70%), or one with no site left
    -- to gather it (a playtest: a raid's scramble spent the Copper Age's iron, 433 to 22, and the last safe iron mine ran
    -- out: the Stone Age for the rest of the game)
    local no_site = memory.no_site or {}
    -- (BO.OPT.overrun_spend, the owner: respond to raids; against the Lua classic a 40-soldier attack met boom saving
    -- for Copper with food 1600 and gold 730 kept as nearly paid, 9 soldiers wanted 50 and none trained while the
    -- citizens fell 74 -> 45) a threat OVERRUN_X times the army and towers spends the save too
    local overrun = ECON.order and BO.OPT.overrun_spend and threatened and short_strength > 0
        and (memory.threat or 0) * 100 >= BO.OVERRUN_PCT * (view.army_strength + towers_built * TOWER_STRENGTH)
    if overrun and not memory.overrun_said then
        print(string.format("overrun threat=%d army=%d towers=%d", memory.threat or 0, view.army_count, towers_built))
    end
    memory.overrun_said = overrun or nil
    local function guarded(r)
        if overrun then
            return false
        end
        -- (ECON.iron_guard, boom-defence's late-game finding: the Bronze save unpaid 44 minutes on iron alone, stock 3-27,
        -- the reserve 0 iron while the light army, always short in Copper, retrained spearmen and macemen from it) from
        -- the Copper Age, while saving, the epoch's iron is kept from the army too
        -- (ECON.iron_guard_stone: from the Stone Age; normal starts against the classic reached developed with 10-190
        -- gold and iron in stock and paid the Copper save's iron last in 20 of 25 games)
        if ECON.iron_guard and r == "iron" and age >= (ECON.iron_guard_stone and 2 or 3) and saving and cost[r] > 0 then
            return true
        end
        return cost[r] > 0 and (view.stock[r] * 10 >= cost[r] * 7 or no_site[r] == true)
    end
    -- (balanced's claim_needed) an advance with a resource short that no site the gatherers can reach holds and
    -- nobody gathers reserves nothing: the town never stalls saving for what it cannot gather
    local unreachable = false
    for _, r in ipairs(V.resources) do
        if ECON.unreachable and r ~= "food" and cost[r] > view.stock[r] and no_site[r] == true
                and (view.gatherers[r] or 0) == 0 then
            unreachable = true
        end
    end
    -- the epoch account (ECON.account): a share of each step's gathering, kept per resource; emptied when the epoch
    -- changes or the advance is under way
    memory.acc = memory.acc or {}
    memory.acc_frac = memory.acc_frac or {}
    if ECON.account and plan.epoch_share ~= nil and view.income_total ~= nil then
        local was = memory.acc_seen or {}
        local fresh = memory.acc_epoch ~= view.epoch or view.advancing
        for _, r in ipairs(V.resources) do
            local got = math.max((view.income_total[r] or 0) - (was[r] or view.income_total[r] or 0), 0)
            if fresh then
                memory.acc[r], memory.acc_frac[r] = 0, 0
            else
                local f = (memory.acc_frac[r] or 0) + got * plan.epoch_share
                memory.acc[r] = math.min((memory.acc[r] or 0) + f // 100, cost[r])
                memory.acc_frac[r] = f % 100
            end
        end
        memory.acc_epoch = view.advancing and -1 or view.epoch
        memory.acc_seen = {}
        for _, r in ipairs(V.resources) do
            memory.acc_seen[r] = view.income_total[r] or 0
        end
    end
    local reserve, differs = {}, false
    local epoch_need = {}   -- the advance's whole cost of each resource kept (the gatherers' target, ECON.full_target)
    for _, r in ipairs(V.resources) do
        local want = 0
        -- (ECON.order: only while saving; the raid force's spearmen, 30 food and 30 iron each, wait on no reserve)
        -- (BO.OPT.stone_metal_keep: under ECON.order the gold and iron are kept from stone_grow, before the save)
        local kept = not last and not view.advancing and not unreachable
            and (saving or (age >= 2 and (r == "gold" or r == "iron") and not ECON.order)
                or (ECON.order and BO.OPT.stone_metal_keep and age == 2 and phase == "stone_grow"
                    and (r == "gold" or r == "iron")))
        if kept then
            want = cost[r]
            epoch_need[r] = cost[r]
            if pressure < 100 and not (age >= 2 and (r == "gold" or r == "iron")) then
                want = cost[r] * pressure // 100 // 50 * 50   -- (in steps of 50: the reserve changes seldom)
            end
            if missing > 0 and soldier_cost ~= nil and soldier_cost[r] > 0 and not guarded(r) then
                -- the missing light army is never locked out by the reserve: at most the stock less what it costs
                -- (in steps of 100, so the reserve changes seldom)
                local cap = (view.stock[r] - missing * soldier_cost[r]) // 100 * 100
                want = math.max(math.min(want - missing * soldier_cost[r], cap), 0)
            end
        end
        if scramble and r ~= "stone" and not (kept and guarded(r)) then
            want = 0
        end
        -- (§8.43) the epoch's reserve never shrinks while it is kept: the missing light army's cap follows the stock,
        -- so with the army short of iron (18 of 20) the food reserve went to 0 for 10 minutes and the citizens ate the
        -- Copper Age's food. Ratcheted, what came in stays saved; the soldiers (and citizens) share only the margin
        -- of the missing soldiers' cost above it
        memory.res_floor = memory.res_floor or {}
        if ECON.ratchet then
            if kept and want > 0 and not scramble and memory.res_epoch == view.epoch then
                want = math.max(want, math.min(memory.res_floor[r] or 0, cost[r]))
            end
            memory.res_floor[r] = (kept and not scramble) and want or 0
        end
        -- (§8.43, Age of AI's epoch account, data/ai/ageofai/econ.lua after upstream econ.c by Grille and the Age of AI
        -- contributors, GPL-3.0): from the plan's account_epoch on, the reserve is an account that takes
        -- plan.epoch_share percent of what is gathered (the remainder carried, PORT_LEARNINGS), up to the advance's
        -- cost; the rest of the income is free for the army and the citizens. Upstream's army took 65% from farms on
        -- and out-grew boom after 90 minutes (139 citizens / 64 soldiers against 102 / 25)
        if ECON.account and plan.epoch_share ~= nil and kept and not scramble then
            want = math.min(cost[r], memory.acc[r] or 0)
        end
        reserve[r] = want
        differs = differs or reserve[r] ~= view.reserve[r]
    end
    memory.res_epoch = view.epoch
    -- (ECON.order) the Prehistoric bank: wood is kept while the Stone Age is saved for (the dock and the boats come first)
    -- (only while saving: banked from 26 citizens the settlements waited, the patches had no drop site, the food places
    -- and with them the citizens fell to 20 and the town was raided out of the Prehistoric in 6 of 32 games)
    -- (and only once the Prehistoric barracks stands: banked before it, 12 of 16 towns came to the advance without one)
    local bank = ECON.order and BO.OPT.owner_mines and BO.WOOD_BANK_OWNER or BO.WOOD_BANK
    if ECON.order and phase == "pre" and saving and reserve.wood < bank
            and ((V.buildings(view, "b_barracks") or {}).finished or 0) >= 1 then   -- (stands: a queued one waits on wood)
        reserve.wood = bank
        differs = differs or reserve.wood ~= view.reserve.wood
    end
    -- (the army's priority spends, boom-defence: memory.priority_spend = the cost of what its answer still has to buy,
    -- the guard's warships and the towers' attack upgrade; the reserve gives way to it ahead of the epoch's save)
    if memory.priority_spend ~= nil then
        for _, r in ipairs(V.resources) do
            local cut = memory.priority_spend[r] or 0
            if cut > 0 and reserve[r] > 0 then
                reserve[r] = math.max(reserve[r] - cut, 0)
                differs = differs or reserve[r] ~= view.reserve[r]
            end
        end
    end
    -- (BO.OPT.grow_always, the owner: boom slowed its growth to save for the epochs while the Lua classic blew up its
    -- economy, 45/84/144/180 citizens at 20/40/60/75 against 33/72/90/95) the citizens are trained out of the income
    -- at all times up to grow_cap (the pop cap, or BO.GROW_FLOOR's per epoch); the save takes only the food left
    local grow_cap = nil
    if ECON.order and BO.OPT.grow_always and citizen ~= nil and (age >= 2 or BO.OPT.grow_pre) then
        grow_cap = BO.GROW_FLOOR ~= nil and BO.GROW_FLOOR[age] or view.population_cap
        local planned_now = view.citizens + citizen.in_production + citizen.requested
        if planned_now < grow_cap and view.population < view.population_cap then
            local left = math.max(view.stock.food - 2 * citizen.cost.food, 0) // 50 * 50
            if reserve.food > left then
                reserve.food = left
                differs = differs or reserve.food ~= view.reserve.food
            end
        end
    end
    if differs then
        order("reserve", {verb = "reserve", food = reserve.food, wood = reserve.wood, stone = reserve.stone,
                          gold = reserve.gold, iron = reserve.iron})
    end
    local paid = true
    for _, r in ipairs(V.resources) do
        paid = paid and view.stock[r] >= cost[r]
    end
    -- (ECON.order: the Prehistoric advance waits for the food the Stone Age's first soldiers need on top of its cost;
    -- spent to 3-48 food, the town stood 5-10 minutes with 0-4 of 8 soldiers under raids, boom-defence's seeds 4, 24)
    -- (C3: it put the Stone Age 2 minutes later, 27.1 against 25.1 against the improved classic, and the owner's own
    -- bank came from his income: BO.FOOD_BANK 0 until the Prehistoric food is his)
    if ECON.order and phase == "pre" and BO.FOOD_BANK > 0 and view.stock.food < cost.food + BO.FOOD_BANK then
        paid = false
    end
    if saving and view.sol_missing == 0 and paid then
        order("advance", {verb = "advance"})
    end

    -- citizens, never held back: two at a time per town centre up to the plan, then from the food above the reserve
    local making = citizen and citizen.in_production or 0
    local waiting = citizen and citizen.requested or 0
    local planned = view.citizens + making + waiting
    local cap = plan.citizens
    if planned >= cap and view.stock.food >= reserve.food + 100 then
        cap = plan.citizens_max
    end
    if plan.army_first and not ECON.parallel then
        -- the soldiers first: while the army and the soldiers coming are short of the plan, the citizens are only
        -- replaced up to the last epoch's count (for ARMY_FIRST_MIN minutes at most)
        local coming = 0
        for _, c in ipairs(view.costs) do
            if not c.building and c.military then
                coming = coming + c.requested + c.in_production
            end
        end
        if view.army_count + coming < plan.soldiers and in_epoch < ARMY_FIRST_MIN then
            cap = math.min(cap, PLAN[age - 1].citizens)
        end
    end
    -- (§8.35, the owner: "if there is only 12 spots for a resource available, use only that 12"): in the Prehistoric no
    -- more citizens than the patches, the game near the town, the planned wood and the mines' places can take (from
    -- the Stone Age the claims grow with the town: a cap there kept iron at one site and the Copper Age 7 min later)
    -- (ECON.useful_cap, §8.51: from the Copper Age the citizens past the places stood on wood, 26-35 on it against 3-20
    -- wanted, in every matchup)
    -- (ECON.order: not in the Stone Age, where the owner trains on without a pause, 35 to 86 in 15 minutes; capped at
    -- the touched places the town grew by 1.5 a minute and the town centres stood idle 2780 s by minute 60)
    if (age == 1 or (ECON.useful_cap and age >= 3) or (ECON.order and (age ~= 2 or not BO.OPT.stone_uncap))) and memory.useful ~= nil
            and cap > memory.useful then
        cap = memory.useful
    end
    -- (BO.OPT.builder_pool, §8.51, the owner's ranges: no resource past its most, and the citizens over the fill are
    -- builders) in the Stone Age the citizens are the fill's places plus those building, at most BO.STONE_MOST; at 76
    -- with 5-12 building or idle the gatherers stood under the fill, and with a mine's places short the rest went to
    -- wood, 20-24 against its 15
    -- (the builders are lib.place's, its jobs' citizens; a claimed mine with no settlement touching it yet takes no
    -- gatherer, and the citizens trained for it stood idle, 10-17 of them: none more while BUILDER_IDLE stand idle,
    -- the engine sends them to help build the settlements going up)
    if ECON.order and BO.OPT.builder_pool and age == 2 and memory.useful ~= nil then
        local builders = 0
        for _, k in ipairs(ai.keys((memory.place or {}).jobs or {})) do
            builders = builders + #(memory.place.jobs[k].builders or {})
        end
        cap = math.min(memory.useful + math.min(builders, BO.BUILDER_POOL), BO.STONE_MOST)
        if view.idle >= BO.BUILDER_IDLE then
            cap = math.min(cap, view.citizens)
        end
    end
    -- the soldiers' share (§8.35, the owner: "~20 spearmen in the Stone Age so it can stop a raid"): past the
    -- soldiers-first window, while the light army is short and the food gatherers fill the food places, a citizen is
    -- trained only from the food above what two soldiers cost, when the soldiers' other resource is in stock (the
    -- citizens took every 50 food as it came in, and the army was 5 at 30 minutes)
    if plan.army_first and not ECON.parallel and army_short and view.army_count < plan.soldiers and soldier_cost ~= nil and citizen
            and view.gatherers.food >= ((memory.want or {}).food or 0) then
        local soldiers_payable = true
        for _, r in ipairs({"wood", "stone", "gold", "iron"}) do
            if soldier_cost[r] > 0 and view.stock[r] - reserve[r] < 2 * soldier_cost[r] then
                soldiers_payable = false
            end
        end
        if soldiers_payable and view.stock.food - reserve.food < 2 * soldier_cost.food + citizen.cost.food then
            cap = math.min(cap, planned)
        end
    end
    if grow_cap ~= nil and cap < grow_cap then   -- (BO.OPT.grow_always: past every plan cap, to the pop cap)
        cap = grow_cap
    end
    -- (ECON.order, lib.raid: memory.raid.priority while the raid force trains) no new citizens are queued then
    local yield = ECON.order and memory.raid ~= nil and memory.raid.priority == true
    if citizen and not yield and waiting == 0 and making < 2 * math.max(citizen.producers, 1) and planned < cap
            and view.population < view.population_cap then
        order("citizen", {verb = "train", type = "citizen", n = math.min(cap - planned, 2)})
    end
    ES.step(view, memory, view.citizens + making < cap)
    memory.econ = memory.econ or {}
    if ECON.tc or (ECON.order and age >= 2) then
        EU.town_centers(view, memory.econ, {want = plan.town_centers, min_citizens = plan.tc_at,
                                              float = plan.tc_float, safe = not threatened})
    end

    local tower = tower_class(view)

    if view.time - (memory.last_pass or 0) >= PASS_MS or memory.last_pass == nil then
        memory.last_pass = view.time
        -- the gatherers: each of wood, stone, gold and iron by what it lacks of the stock the plan will spend soon
        -- (the next epoch's cost once it is reserved, the buildings, boats and soldiers still to come, a bank for the
        -- next epoch's first minutes), within the plan's floor and cap; food takes the rest and never less than its
        -- share (less once the advance's food is paid: food is finite until the farms)
        local land = view.citizens
        -- (§8.43) the gatherers aim at the advance's whole cost, not at the reserve the missing army has lowered: with
        -- the light army short of iron the iron reserve was 0, the stock above the bank, no iron gatherer was wanted
        -- and the army and the Copper Age both waited on iron for the rest of the game
        local aim = reserve
        if ECON.full_target or ECON.account then   -- (an account fills slowly: the gatherers aim at the cost)
            aim = {}
            for _, r in ipairs(V.resources) do
                aim[r] = math.max(reserve[r], epoch_need[r] or 0)
            end
        end
        local target = stock_targets(view, plan, aim, towers, soldiers_wanted)
        local want = {}
        local others = 0
        for _, r in ipairs({"wood", "stone", "gold", "iron"}) do
            local lack = target[r] - view.stock[r]
            local n = 0
            if lack > 0 then
                n = (lack + PER_GATHERER - 1) // PER_GATHERER
                if n < plan.floor[r] then
                    n = plan.floor[r]
                end
            elseif r == "wood" then
                n = plan.floor[r]
            end
            if n > plan.cap[r] then
                n = plan.cap[r]
            end
            -- (§8.51, seed 2 against the improved classic: from the Stone Age wood piled to 1000-3000 with 12-16
            -- gatherers on it while the Copper Age waited on gold and food) a surplus keeps only a few on wood
            if ECON.wood_surplus and r == "wood" and view.stock.wood > target.wood + WOOD_SURPLUS then
                n = math.min(n, WOOD_SURPLUS_KEEP)
            end
            want[r] = n
            others = others + n
        end
        -- (ECON.order) the phase's exact gatherers, filled in the owner's order as the citizens come
        if ECON.order then
            want = BO.fill(phase, land)
            others = want.wood + want.stone + want.gold + want.iron
        end
        local share = plan.food_share
        if saving and view.stock.food >= reserve.food + 200 then
            share = share - 15
        end
        local food_min = math.min(math.max((land * share + 99) // 100, plan.food or 0), land)
        -- food short of its minimum: the resource with the most gatherers beyond what its lack needs gives one up
        -- (with the plan's floors larger than the town, iron gave way first while gold piled up past 1000)
        local needed = {}
        for _, r in ipairs({"wood", "stone", "gold", "iron"}) do
            needed[r] = math.max(target[r] - view.stock[r], 0) // PER_GATHERER
        end
        while not ECON.order and others > 0 and land - others < food_min do
            local big, big_n = nil, nil
            -- (while the army is short the soldiers' iron gives way only when nothing else is left: the Copper Age's
            -- gold counted as the larger lack, so iron went to 0 in a third of the bench's Stone Age minutes and the
            -- spearmen came one per 30 iron gathered, §8.35)
            for _, r in ipairs({"iron", "gold", "stone", "wood"}) do
                local spare = want[r] - needed[r]
                if army_short and r == "iron" then
                    spare = -1000000
                end
                -- (§8.43) nor wood up to its floor while the wood is under 150: in the Stone Age the settlements by
                -- the gold and iron mines were queued for minutes unpaid (wood 5-55), so the Copper Age's metals had
                -- no drop site and no gatherer
                if ECON.wood_floor and r == "wood" and view.stock.wood < 150 and want.wood <= plan.floor.wood then
                    spare = -999999
                end
                if want[r] > 0 and (big_n == nil or spare > big_n) then
                    big, big_n = r, spare
                end
            end
            want[big] = want[big] - 1
            others = others - 1
        end
        if not ECON.order then
            want.food = land - others
        end
        if want.food < 0 then
            want.food = 0
        end
        -- (lib.demand, balanced's surplus / low_stock rules) half the gatherers off a resource piled past 1000, and a
        -- floor share for one the plan wants that is under 150 (the Stone Age's wood sat at 0-50 for 30 minutes with
        -- no gatherer: no boats, settlements or towers), taken from gold, stone and iron (iron kept while the army is
        -- short), then from food down to 4 under its minimum (with food and the army's iron the whole town, nothing
        -- else could give, §8.43); wood's floor 15% (the owner's 10-15 on wood in the Stone Age)
        if ECON.demand and not ECON.order then
            local lacks = {wood = true}
            for _, r in ipairs({"stone", "gold", "iron"}) do
                lacks[r] = target[r] > view.stock[r]
            end
            DM.correct(want, land, view.stock, reserve, {lacks = lacks, give = {"gold", "stone", "iron", "food"},
                floor = {food = 10, wood = 15, stone = 5, gold = 5, iron = 5},
                keep = {iron = army_short and want.iron or 0, food = math.max(food_min - 4, 0)}})
        end
        -- claims: forage patches for the food gatherers (the hunters take the rest), the minerals' nearest sites for
        -- theirs; the claim grows only when no patch is left in it, and never past the plan's reach. A mineral with no
        -- site the gatherers can reach gets none: they would wander between resources
        local range = view.claim_range
        local keep = {}
        -- the food places (§8.35): the open patches kept (6 each), the game near the town (HUNT_MAX at most, one
        -- hunter an animal) and, from the Copper Age, the farms
        local hunt_cap = plan.hunt or HUNT_MAX   -- (§8.36: hunting fills what the patches cannot take, see below)
        -- (BO.OPT.hunt_first: the Lua classic hunted with 16.5 at 20 minutes, boom with 3 beside 14.5 on bushes; a hunter
        -- gathers about 1.5 times a forager's food) every animal in reach takes its 3 hunters, no cap
        if ECON.order and BO.OPT.hunt_first then
            hunt_cap = 99
        end
        local hunt_places = math.min((view.hunt or 0) * HUNTERS_PER_ANIMAL, hunt_cap)
        local farm_places = V.total(V.buildings(view, "b_farm"))
        local food_wanted = want.food
        -- (§8.36: a patch whose settlement found no room is passed over until it has one, and the next patch is
        -- taken: the far patch's gatherers went to wood, 25 on wood against 10 wanted, the food stayed at 12)
        local unsettled = {}
        for _, s in ipairs(view.sites) do
            if s.patch and s.drop.food == 0 and memory.bad_spots[spot_of(s)] ~= nil then
                unsettled[s.index] = true
            end
        end
        -- (BO.OPT.pre_lean, the owner: 12 on the patches, 6 each, and 3-6 hunting; the third, far patch only when a home
        -- patch is missing) two patches in the Prehistoric while two home patches stand
        local patches = plan.patches
        -- (BO.OPT.pre_hunt_patch: the third patch stands in for the hunting when the game near the town holds fewer
        -- than BO.PRE_HUNT_MIN hunters; R2c's classic defeats were Prehistoric stalls, 11-12 on food with no game, the
        -- Stone Age at 35 minutes or never)
        local short_game = ECON.order and BO.OPT.pre_hunt_patch and hunt_places < BO.PRE_HUNT_MIN
        if ECON.order and BO.OPT.pre_lean and phase == "pre" and #(memory.start_patches or {}) >= 2
                and not short_game then
            patches = math.min(patches, 2)
        end
        local _, _, patch_places = claim_sites(view, order, keep, "food", true, want.food, patches, range,
                                               unsettled)
        -- (§8.36, the owner: "~18 food citizens: fill beyond the patches with nearby hunting, 3 an animal"): with the
        -- patches short of the plan's food, the game near the town takes the rest
        if patch_places < (plan.food or 0) then
            hunt_cap = math.max(hunt_cap, plan.food - patch_places)
            hunt_places = math.min((view.hunt or 0) * HUNTERS_PER_ANIMAL, hunt_cap)
        end
        -- (§8.43, the defence agent's seed 7: the forage ran out before the Stone Age, 24-29 citizens on 5-55 food a
        -- minute for 25 minutes) with fewer food places than half the plan's food the claim, and with it the hunting
        -- and the patches, may grow to claim_dry
        local claim_max = plan.claim_max
        -- (ECON.order, §8.51, boom-defence's o4b: in 12 of 14 lost towns the Stone Age's forage ran out before the Copper
        -- Age was paid, the food gatherers fell from 18 to 0-7 and the save stalled 37-96 minutes) the claim, and with it
        -- the patches and the hunting, reaches out while the food places are short
        if (ECON.food_dry or (ECON.order and BO.OPT.food_reach)) and plan.claim_dry ~= nil
                and patch_places + hunt_places + farm_places < (plan.food or 0) // 2 then
            claim_max = math.max(claim_max, plan.claim_dry)
        end
        local grew = false
        if (patch_places + hunt_places < want.food - farm_places or memory.grow_claim)
                and range < math.min(claim_max, view.claim_range_max) then
            order("claim_range", {verb = "claim_range", range = range + view.claim_range_step})
            grew = true
        end
        memory.grow_claim = nil
        -- no_site (the reserve keeps such a resource from the army): wanted, and no open site the gatherers can reach
        -- (none at all, or only a contested one they go to once its escort has cleared it)
        memory.no_site = {}
        local contest = nil
        local mineral_places = {}
        local mineral_short = false
        for _, r in ipairs(MINERALS) do
            local unsettled_r = {}   -- (§8.36, as the patches)
            for _, s in ipairs(view.sites) do
                if s.holds[r] > 0 and s.drop[r] == 0 and memory.bad_spots[spot_of(s)] ~= nil then
                    unsettled_r[s.index] = true
                end
            end
            -- (ECON.order: the mines are claimed, and so settled, for the phase's whole target ahead of the citizens)
            local claim_want = want[r]
            if ECON.order and BO.OPT.claim_target then
                claim_want = math.max(want[r], BO.fill(phase, plan.citizens_max)[r])
            end
            -- (BO.OPT.owner_mines / pre_mines, the owner: two gold and two iron mines with 6 each by Stone +10, a third
            -- only past 12 on it) the Prehistoric claims two of each, near home; later the claim stops at 12 until 12
            -- gather there
            if ECON.order and (BO.OPT.owner_mines or BO.OPT.pre_mines) and (r == "gold" or r == "iron") then
                if phase == "pre" then
                    claim_want = math.max(claim_want, 2 * SITE_PLACES)
                elseif BO.OPT.owner_mines and (view.gatherers[r] or 0) < 2 * SITE_PLACES then
                    claim_want = math.min(claim_want, 2 * SITE_PLACES)
                end
            end
            -- (BO.OPT.mines_early: from the advance the gold and iron are claimed for stone_grow's target, within the
            -- claim range near home; stone_start's own fill wants 2 of each, so the second mine waited 5 minutes)
            if ECON.order and BO.OPT.mines_early and phase == "stone_start" and (r == "gold" or r == "iron") then
                claim_want = math.max(claim_want, BO.fill("stone_grow", plan.citizens_max)[r])
            end
            -- (ECON.iron_push, boom-defence's Bronze saves: unpaid on iron 849 of 914 minutes, 12 of 18 on iron at 5 a
            -- minute; the fast saves had 16-20 on it) from the Copper Age, while the save lacks iron, the iron is claimed
            -- out to FAR_REACH (still on the town's side) and up to 5 sites, for the whole 18
            local most = plan.mine_sites or 3
            claim_far[r] = nil
            -- (BO.OPT.iron_recover: a lost site that cannot be retaken gets a replacement, claimed at once and further)
            if ECON.order and BO.OPT.iron_recover and (r == "gold" or r == "iron") and RC.replace(memory, r) then
                claim_far[r] = true
                most = most + 1
                claim_want = claim_want + SITE_PLACES
            end
            if ECON.iron_push and r == "iron" and age >= 3 and saving and view.stock.iron < (view.next_epoch_cost.iron or 0) then
                claim_far[r] = true
                most = math.max(most, 5)
                claim_want = math.max(claim_want, 18)
            end
            -- (BO.OPT.copper_mines, the owner: "conquer more resource before they pull ahead"; iron stood at 12 places on 2
            -- sites the whole Copper Age) from the Copper Age a third gold and a third iron site are claimed at once,
            -- further out on the town's side when the claim range holds none; lib.recover guards and retakes them
            -- (BO.OPT.stone_mines: the same from the Stone Age's growth, the owner's 12-18 gold and iron in Stone; 2 sites
            -- held 12 places and the Copper save waited on iron in 20 of 25 games)
            if ECON.order and (r == "gold" or r == "iron") and ((BO.OPT.copper_mines and age >= 3)
                    or (BO.OPT.stone_mines and age == 2 and phase ~= "stone_start")) then
                claim_want = math.max(claim_want, 3 * SITE_PLACES)
                most = math.max(most, 3)
                if (memory.copper_places or {})[r] ~= nil and memory.copper_places[r] < 3 * SITE_PLACES then
                    claim_far[r] = true
                end
            end
            -- (BO.OPT.mines_free, the owner: settlements are cheap; the Lua classic gathered 24 gold and 24 iron at 60
            -- minutes on about 4 mine units each, boom 13/12 on 2 sites) from the Stone Age the metal is claimed for
            -- every gatherer the town can put on it, up to MINES_FREE_SITES sites
            if ECON.order and BO.OPT.mines_free and age >= 2 and (r == "gold" or r == "iron") then
                most = math.max(most, BO.MINES_FREE_SITES)
                claim_want = math.max(claim_want, (view.gatherers[r] or 0) + 2 * SITE_PLACES)
            end
            local places, c = claim_sites(view, order, keep, r, false, claim_want, most, range, unsettled_r)
            if ECON.order and (BO.OPT.copper_mines or BO.OPT.stone_mines) then
                memory.copper_places = memory.copper_places or {}
                memory.copper_places[r] = places
            end
            memory.no_site[r] = want[r] > 0 and (places == 0 or c ~= nil)
            mineral_places[r] = places
            if c ~= nil and (contest == nil or c.distance < contest.distance) then
                contest = c
            end
            if want[r] > places then
                if not (BO.OPT.builder_pool and age == 2) then   -- (builder_pool: a mine short of places spills nowhere)
                    want.food = want.food + want[r] - places
                end
                want[r] = places
            end
            mineral_short = mineral_short or places < claim_want
        end
        -- (BO.OPT.builder_pool, the owner: the citizens a short mine leaves over go to the next mine near home, not to
        -- a capped resource) the claim reaches out while a mine's claimed places are short of the phase's target
        if ECON.order and BO.OPT.builder_pool and age == 2 and mineral_short and not grew
                and range < math.min(plan.claim_max, view.claim_range_max) then
            order("claim_range", {verb = "claim_range", range = range + view.claim_range_step})
        end
        -- (ECON.order, §8.51: no gatherers on a mine until its touching settlement stands, they would walk to the
        -- town centre) the mines' places counted only where a drop site touches the mine; memory.settle_short: a kept
        -- mine waits for its settlement (it comes before any other wood spend)
        local touched_places = {stone = 0, gold = 0, iron = 0}
        memory.settle_short = false
        if ECON.order then
            for _, s in ipairs(view.sites) do
                if keep[s.index] and not s.patch then
                    for _, r in ipairs(MINERALS) do
                        if s.holds[r] > 0 and (want[r] > 0 or BO.most(phase, r) > 0) then
                            -- (the mine units a drop site touches, the mining limit each: gatherers on a unit 4 tiles
                            -- past the settlement walk too)
                            local rids = ai.resources{kind = r, source = "mine", near = {s.x, s.y, 6}, limit = 8}
                            local n = #rids > 0 and PL.touched_units(rids) or 0
                            touched_places[r] = touched_places[r] + math.min(n * SITE_PLACES, places_of(s, r))
                            if #rids > 0 and n == 0 then
                                memory.settle_short = true
                            end
                        end
                    end
                end
            end
        end
        -- no more on food than it has places for (§8.35: 16 on two patches of 6, the rest waiting; the owner: "if
        -- there is only 12 spots ... use only that 12"): the rest go to the mines' places (iron, gold, stone: the
        -- advance and the soldiers spend them), then to wood up to the plan's cap, and the citizens are not trained past
        -- what has work (memory.useful)
        local food_cap = patch_places + hunt_places + farm_places
        if want.food > food_cap then
            local spill = want.food - food_cap
            want.food = food_cap
            for _, r in ipairs({"iron", "gold", "stone"}) do
                local n = math.min(spill, math.max(math.min(plan.cap[r], mineral_places[r]) - want[r], 0))
                want[r] = want[r] + n
                spill = spill - n
            end
            local n = math.min(spill, math.max(plan.cap.wood - want.wood, 0))
            if ECON.wood_surplus and view.stock.wood > target.wood + WOOD_SURPLUS then
                n = 0   -- (the rest wait for places rather than pile more wood)
            end
            want.wood = want.wood + n
        end
        local useful = food_cap + plan.cap.wood + 2
        for _, r in ipairs(MINERALS) do
            useful = useful + math.min(plan.cap[r], mineral_places[r])
        end
        memory.useful = useful
        memory.food_cap = food_cap
        -- (ECON.order) the fill again within the places the claims found: a resource with no room passes its step on
        -- (the engine put the extra on gold: 5 on it against the owner's 2), and the citizens are capped at the work
        if ECON.order then
            -- (food has no room limit: past the patches the engine hunts what it finds; capped at the patches' 6 a
            -- Prehistoric town on one patch starved to 20 citizens and was raided out, seed 14)
            -- (§8.51 O5: the mines' room counted from the touched units only starved the metals, gold and iron 12 a
            -- minute, 14 defeats; the deposit trace shows a working mine gatherer at the requirement's pace without
            -- it, 151-160 s a load: the claimed places again, the touched ones only in the order line)
            local room = {stone = mineral_places.stone, gold = mineral_places.gold, iron = mineral_places.iron}
            -- (what the phase wants at its whole target, before the touched places: the settlements follow it, ahead
            -- of the citizens)
            local target = BO.fill(phase, plan.citizens_max)
            memory.plan_want = {}
            for _, r in ipairs(V.resources) do
                memory.plan_want[r] = math.max(want[r] or 0, target[r] or 0)
            end
            if BO.OPT.builder_pool and age == 2 then
                -- (builder_pool: the citizens past the fill's places stay out of it, builders, not food or wood)
                want = BO.fill(phase, land, room, true)
            else
                want = BO.fill(phase, land, room)
            end
            -- (the army's priority spends, memory.priority_spend: up to 4 from food to wood while the stock lacks the wood)
            local ps = memory.priority_spend
            if ps ~= nil and (ps.wood or 0) > view.stock.wood then
                local k = math.max(math.min(4, want.food - 12), 0)
                want.food, want.wood = want.food - k, want.wood + k
            end
            -- (ECON.iron_push: the save lacks iron and its food is in stock: food gatherers to iron up to 18, within the
            -- iron's places)
            if ECON.iron_push and age >= 3 and saving and view.stock.iron < (cost.iron or 0)
                    and view.stock.food >= (cost.food or 0) then
                local k = math.max(math.min(18 - want.iron, want.food - 12, (room.iron or 0) - want.iron), 0)
                want.food, want.iron = want.food - k, want.iron + k
            end
            -- (BO.OPT.save_retarget, the owner's Copper log: food 6975, wood 9095, gold 4319 banked while iron sat at 6-21
            -- and the Bronze save never paid) while saving from the Copper Age, the gatherers of a resource banked past its
            -- cost go to one the advance still lacks, within its places
            if ECON.order and BO.OPT.save_retarget and age >= 3 and saving then
                for _, r in ipairs({"iron", "gold", "stone"}) do
                    if view.stock[r] < (cost[r] or 0) then
                        for _, d in ipairs({"food", "wood", "gold", "stone"}) do
                            if d ~= r and view.stock[d] >= (cost[d] or 0) + BO.SAVE_BANK then
                                local k = math.max(math.min((room[r] or 0) - want[r], want[d] - (BO.SAVE_FLOOR[d] or 0)), 0)
                                want[d], want[r] = want[d] - k, want[r] + k
                            end
                        end
                    end
                end
            end
            -- (a mine's settlement waits on wood: up to 4 more on wood until it is paid)
            local settle = V.cost(view, "b_settlement")
            if false and memory.settle_short and settle ~= nil and view.stock.wood < settle.cost.wood * 2 then
                local k = math.max(math.min(4, want.food - 12), 0)
                want.food, want.wood = want.food - k, want.wood + k
            end
            memory.order_room = room   -- (the developed test: the mines' places)
            memory.touched_room = touched_places   -- (the order line's tplaces)
            memory.useful = BO.capacity(phase, room)
        end
        release_unkept(view, order, keep)
        memory.contest = contest ~= nil and {x = contest.x, y = contest.y} or nil

        -- (plan.towers_saving: the towers wanted once the next epoch is reserved - the reserve keeps them off its cost;
        -- AI_RESEARCH §8.41 D3c)
        local tower_target = saving and plan.towers_saving or plan.towers
        local tower_wanted = tower ~= nil and towers < tower_target
        local boats_changed = (memory.boats_seen or -1) ~= view.boats
        memory.boats_seen = view.boats
        -- (BO.OPT.lua_farms, §8.51: the engine builds no granary's fields, gather(granary_farms = 0), until the plan's
        -- granaries all stand, then 8 a standing granary; the Copper Age's wood goes to the granaries first)
        local gfarms = nil
        if ECON.order and BO.OPT.lua_farms then
            gfarms = ((V.buildings(view, "b_granary") or {}).finished or 0) < (plan.granaries or 0) and 0 or 8
        end
        local gfarms_new = gfarms ~= nil and memory.gfarms ~= gfarms
        for _, r in ipairs(V.resources) do
            if want[r] ~= view.wanted[r] or (r == "food" and (boats_changed or gfarms_new)) then
                order("gather_" .. r, {verb = "gather", resource = r, n = want[r],
                                       exact = ECON.order and ((BO.OPT.builder_pool or pre_cap) and 2 or 1) or nil,
                                       granary_farms = r == "food" and gfarms or nil})
            end
        end
        if gfarms_new then
            memory.gfarms = gfarms
        end
        memory.want = want

        -- §8.36 (the owner: "the first thing I do is build a settlement. require the AI to build a settlement before
        -- using a node"): the gatherers go only to a patch, mine or forest edge with a finished drop site at hand (the
        -- C++ finders; the town centre serves what lies by it), so each kept site the plan wants gatherers on, and the
        -- worked forest edge when no edge has one, gets its settlement first: the food first, then the wood, then the
        -- minerals, nearest first, SETTLE_AT_ONCE going up at once. The citizens waiting for them help build them
        -- (EECPRMHelpBuildDrops), then gather there.
        local settlements = V.buildings(view, "b_settlement")
        local going = settlements ~= nil and settlements.unfinished + settlements.queued or 0
        local total = V.total(settlements)
        memory.settle_at = memory.settle_at or {}
        for _, k in ipairs(ai.keys(memory.settle_at)) do
            if view.time - memory.settle_at[k] >= SETTLE_WAIT then
                memory.settle_at[k] = nil
            end
        end
        local swant = ECON.order and memory.plan_want or want   -- (ECON.order: the phase's want, not the touched)
        -- (BO.OPT.boat_wood: the settlements too wait for the boats in stone_start)
        local settle_hold = ECON.order and BO.OPT.boat_wood and BO.holds_wood(view, phase)
        -- (BO.OPT.mines_early, §8.51: the second and third gold and iron mines stood 5-15 minutes unsettled; the
        -- owner's dock and 10 boats come first, the mines' settlements right behind the dock) once the dock stands, the
        -- hold keeps back the other settlements only
        local mines_only = settle_hold and ECON.order and BO.OPT.mines_early
            and ((V.buildings(view, "b_dock") or {}).finished or 0) >= 1
        if mines_only then
            settle_hold = false
        end
        if V.cost(view, "b_settlement") ~= nil and going < SETTLE_AT_ONCE and total < plan.settlements
                and not settle_hold then
            local wanted = {}
            for _, s in ipairs(view.sites) do
                if keep[s.index] and s.danger == 0 and memory.bad_spots[spot_of(s)] == nil
                        and memory.settle_at[spot_of(s)] == nil then
                    local rank = nil
                    -- (BO.OPT.pre_lean, the owner's one centre a site, his iron centre serving the stone 2 tiles off: a
                    -- site whose units a drop site touches, any of its kinds, is served; 44,75's gold and iron got 4)
                    local served = false
                    if ECON.order and BO.OPT.pre_lean then
                        local all = {}
                        for _, r in ipairs({"food", "iron", "gold", "stone"}) do
                            if s.holds[r] > 0 and (r ~= "food" or s.patch) then
                                for _, id in ipairs(ai.resources{kind = r, source = r == "food" and "bush" or "mine",
                                                                near = {s.x, s.y, 6}, limit = 8}) do
                                    all[#all + 1] = id
                                end
                            end
                        end
                        served = #all > 0 and PL.touched(all)
                    end
                    -- (by resource: a centre's iron may lie 6 tiles from the settlement by its gold)
                    for _, r in ipairs({"food", "iron", "gold", "stone"}) do
                        if swant[r] > 0 and s.holds[r] > 0 and s.drop[r] == 0 and (r ~= "food" or s.patch)
                                and (rank == nil or SETTLE_RANK[r] < rank) then
                            rank = SETTLE_RANK[r]
                        end
                    end
                    -- (ECON.order, §8.51: a home mine or patch the town centre serves from 7 tiles off has a drop
                    -- site, but the gatherers walk: it gets its own touching settlement)
                    -- (from the start too: the owner's rule, every patch and mine has its own touching settlement)
                    -- (in the Prehistoric after the barracks: with the settlements raised to 10 these took its wood and
                    -- 15 of 16 towns came to the advance without it)
                    if ECON.order and BO.OPT.place and rank == nil and s.home
                            and (age >= 2 or ((V.buildings(view, "b_barracks") or {}).finished or 0) >= 1) and (s.patch or s.holds.gold > 0 or s.holds.iron > 0
                            or s.holds.stone > 0) then
                        local kinds = {}
                        for _, r in ipairs({"food", "iron", "gold", "stone"}) do
                            if swant[r] > 0 and s.holds[r] > 0 and (r ~= "food" or s.patch) then
                                kinds[#kinds + 1] = r
                            end
                        end
                        local rids = {}
                        for _, r in ipairs(kinds) do
                            for _, id in ipairs(ai.resources{kind = r, source = r == "food" and "bush" or "mine",
                                                            near = {s.x, s.y, 6}, limit = 8}) do
                                rids[#rids + 1] = id
                            end
                        end
                        if #rids > 0 and not PL.touched(rids) then
                            for _, r in ipairs(kinds) do
                                if rank == nil or SETTLE_RANK[r] < rank then
                                    rank = SETTLE_RANK[r]
                                end
                            end
                        end
                    end
                    if mines_only and not (s.holds.gold > 0 or s.holds.iron > 0) then
                        rank = nil
                    end
                    if served then
                        rank = nil
                    end
                    -- (BO.OPT.mines_after_barracks, the owner's Prehistoric order in his log: the patches' centres, a
                    -- tower, the barracks, then the iron and gold centres, then the second tower) a mine's settlement
                    -- in the Prehistoric waits for the barracks to stand and the first tower
                    -- (and for the tower only for BO.MINES_TOWER_MS after the barracks: in seed 5 the raids killed the
                    -- tower's builders, no tower stood and the mines held 0 gold and iron for 30 minutes)
                    if rank ~= nil and ECON.order and BO.OPT.mines_after_barracks and phase == "pre" and not s.patch
                            and (memory.barracks_at == nil or (towers_built < 1
                                 and view.time - memory.barracks_at < BO.MINES_TOWER_MS)) then
                        rank = nil
                    end
                    if rank ~= nil then
                        wanted[#wanted + 1] = {rank = rank, distance = s.distance, x = s.x, y = s.y, site = s}
                    end
                end
            end
            local w = view.wood
            if w ~= nil and not w.ready and not w.has_drop and swant.wood > 0
                    and our_side(view, w.x, w.y, w.distance, false)
                    and memory.bad_spots["w" .. w.x .. "," .. w.y] == nil
                    and memory.settle_at["w" .. w.x .. "," .. w.y] == nil then
                wanted[#wanted + 1] = {rank = SETTLE_RANK.wood, distance = w.distance, x = w.x, y = w.y}
            end
            table.sort(wanted, function(a, b)
                if a.rank ~= b.rank then
                    return a.rank < b.rank
                end
                if a.distance ~= b.distance then
                    return a.distance < b.distance
                end
                if a.x ~= b.x then
                    return a.x < b.x
                end
                return a.y < b.y
            end)
            for _, c in ipairs(wanted) do
                if going < SETTLE_AT_ONCE and total < plan.settlements then
                    local placed = false
                    -- (ECON.order, §8.51, the owner: every settlement directly touches its resource; lib.place finds
                    -- the touching tile and builds there; the wood above the reserve pays)
                    local settle_cost = V.cost(view, "b_settlement")
                    local payable = settle_cost ~= nil and view.stock.wood - reserve.wood >= settle_cost.cost.wood
                    -- (BO.OPT.settle_afford, §8.51: the wood alone was checked; a mine's settlement short of stone was
                    -- refused cannot_afford and its key waited 5 minutes, iron at 6 gatherers of 18 wanted for 10)
                    if payable and ECON.order and BO.OPT.settle_afford then
                        for r, n in pairs(settle_cost.cost) do
                            payable = payable and (n or 0) <= view.stock[r] - (reserve[r] or 0)
                        end
                    end
                    if ECON.order and BO.OPT.place and c.site ~= nil then
                        local s = c.site
                        local rids = {}
                        local function add(list)
                            for _, id in ipairs(list) do
                                rids[#rids + 1] = id
                            end
                        end
                        if s.patch then
                            add(ai.resources{kind = "food", source = "bush", near = {s.x, s.y, 6}, limit = 12})
                        end
                        for _, r in ipairs(MINERALS) do
                            if s.holds[r] > 0 and (s.drop[r] == 0 or s.home) and swant[r] > 0 then
                                add(ai.resources{kind = r, source = "mine", near = {s.x, s.y, 6}, limit = 8})
                            end
                        end
                        if payable and #rids > 0 then
                            local got = PL.request(view, memory, spot_of(s), "b_settlement", rids, s.x, s.y)
                            placed = got == "building" or got == "walking"
                            if placed then
                                memory.settle_at[spot_of(s)] = view.time
                            end
                        elseif #rids == 0 and not s.explored then
                            -- (a claimed mine nobody has seen: its units are not listed until a citizen walks there; the
                            -- Copper Age's second iron mine stood claimed and unexplored for 30 minutes)
                            PL.walk(view, memory, spot_of(s), s.x, s.y)
                        end
                    elseif ECON.order and BO.OPT.place and not (BO.OPT.pre_lean and phase == "pre") then
                        -- (BO.OPT.pre_lean: no wood settlement in the Prehistoric, the owner builds none)
                        local spot = "w" .. c.x .. "," .. c.y
                        local rids = ai.resources{kind = "wood", source = "tree", near = {c.x, c.y, 3}, limit = 10}
                        if payable and #rids > 0 then
                            local got = PL.request(view, memory, spot, "b_settlement", rids, c.x, c.y)
                            placed = got == "building" or got == "walking"
                            if placed then
                                memory.settle_at[spot] = view.time
                            end
                        end
                    elseif c.site ~= nil then
                        placed = order("settlement", {verb = "build", type = "b_settlement", near = "site",
                                                      site = c.site.index}, spot_of(c.site))
                        if placed then
                            memory.settle_at[spot_of(c.site)] = view.time
                        end
                    else
                        local spot = "w" .. c.x .. "," .. c.y
                        placed = order("settlement_wood", {verb = "build", type = "b_settlement", near = "tile",
                                                           x = c.x, y = c.y}, spot)
                        if placed then
                            memory.settle_at[spot] = view.time
                        end
                    end
                    if placed then
                        going = going + 1
                        total = total + 1
                    end
                end
            end
        end

        -- (ECON.order, §8.51, the owner takes the town centre's gathering techs at once, epoch by epoch) one at a time,
        -- from the food and wood above the reserve
        if ECON.order and BO.OPT.techs and not view.advancing then
            local tech = BO.next_tech(view, memory)
            if tech ~= nil and view.stock.food - reserve.food >= 100 and view.stock.wood - reserve.wood >= 75
                    and order("tech", {verb = "research", tech = tech}) then
                memory.techs[tech] = true
                memory.tech_last = tech
            end
        end

        -- (§8.35, the owner: "upgrading tower range is worth it for AI") the towers' range, a level at a time, once
        -- three towers stand, from the Stone Age, never out of the reserve (the verb keeps it)
        local ships_seen = plan.tower_up_ships and memory.def ~= nil and memory.def.ships_seen ~= nil
        if age >= 2 and tower ~= nil and (towers_built >= 3 or ships_seen) and (not scramble or ships_seen)
                and memory.improved ~= tower then
            memory.improve_class = tower
            order("improve", {verb = "improve", type = tower, what = "range"})
        end
        -- (plan.tower_up_ships, the owner's frigates: the towers' attack too once a warship has been seen)
        if ships_seen and tower ~= nil and memory.improved_atk ~= tower then
            memory.improve_atk_class = tower
            order("improve_atk", {verb = "improve", type = tower, what = "attack"})
        end

        -- towers: the first at the town, then at the worked sites (the nearest unguarded first), one at a time; under a
        -- threat one more at the town
        -- (ECON.order, the owner: the fishing boats protected from mid-Stone) a tower at each of the army's boat spots
        -- (memory.boat_towers, boom-defence's: by the dock and the fishing grounds), ahead of the other towers
        if ECON.order and tower ~= nil and age >= 2 and phase ~= "stone_start" and not towers_busy
                and memory.boat_towers ~= nil then
            for _, b in ipairs(memory.boat_towers) do
                if b.x ~= nil and b.y ~= nil and not towers_busy then
                    local near = 0
                    for _, t in ipairs(TOWER_CLASSES) do
                        near = near + #ai.units{type = t, near = {b.x, b.y, 4}, limit = 1}
                    end
                    if near == 0 and memory.bad_spots["bt" .. b.x .. "," .. b.y] == nil
                            and order("tower_boats", {verb = "build", type = tower, near = "tile", x = b.x, y = b.y},
                                      "bt" .. b.x .. "," .. b.y) then
                        towers_busy = true
                    end
                end
            end
        end
        -- (ECON.order) while the Stone Age's boats come, the bank's wood goes to the dock and the boats first
        local hold = ECON.order and BO.holds_wood(view, phase)
        if tower_wanted and not towers_busy and view.citizens >= (plan.tower_at or 10) and not hold then
            if towers == 0 or (threatened and towers < 2) then
                order("tower_town", {verb = "build", type = tower, near = "town"})
            else
                local best = nil
                for _, s in ipairs(view.sites) do
                    if keep[s.index] and not s.has_tower and s.danger == 0
                            and memory.bad_spots["t" .. spot_of(s)] == nil
                            and (best == nil or s.distance < best.distance) then
                        best = s
                    end
                end
                if best ~= nil then
                    order("tower_site", {verb = "build", type = tower, near = "site", site = best.index},
                          "t" .. spot_of(best))
                else   -- (the classic tower placement: the worked centres nearest the town)
                    order("tower_town", {verb = "build", type = tower, near = "town"})
                end
            end
        end

        -- the next epoch's SOL: one building at a time that counts toward it and is not built yet, the cheapest first
        if saving and view.sol_missing > 0 then
            local best, best_cost, building = nil, 0, false
            for _, c in ipairs(view.costs) do
                if c.building and c.counts_toward_epoch and not NOT_FOR_SOL[c.type] then
                    local have = V.buildings(view, c.type)
                    building = building or going_up(have)
                    if V.total(have) == 0 then
                        local s = V.sum(c.cost)
                        if best == nil or s < best_cost then
                            best, best_cost = c, s
                        end
                    end
                end
            end
            if best ~= nil and not building then
                order("sol", {verb = "build", type = best.type, near = "town"})
            end
        end

        -- fishing: from the Stone Age's first minute, two docks and the boats (they pay for themselves in food)
        -- (ECON.order with BO.OPT.pre_dock: the dock goes up while the Stone Age is saved for, so the boats start at
        -- the advance; the owner had 8 boats 3 minutes into Stone, boom 10 at 6)
        local docks = plan.docks or 0
        if ECON.order and BO.OPT.pre_dock and phase == "pre" and saving then
            docks = 1
        end
        if plan.boats > 0 or docks > 0 then
            local boats = plan.boats
            -- (BO.OPT.boats_then_mines, §8.51: the Stone Age's first 15 minutes took in 1020-1170 wood and the boats
            -- spent 700 of it, 14 boats; the mines' settlements waited 10-15 minutes on wood) past the owner's 10, no
            -- more boats in the Stone Age while a kept mine waits for its settlement
            if ECON.order and BO.OPT.boats_then_mines and age == 2 and memory.settle_short then
                boats = math.min(boats, math.max(10, view.boats))
            end
            if #memory.boats_lost >= BOATS_LOST_MAX then
                boats = math.min(boats, view.boats)   -- the boats left fish on; none are replaced for now
            end
            order("fish", {verb = "fish", boats = boats, docks = docks})
        end

        -- the trainers: a barracks once the town has ten citizens, then an archery range, then the second of each as
        -- the town grows or a threat comes
        local barracks = V.buildings(view, "b_barracks")
        local ranges = V.buildings(view, "b_archery_range")
        -- (ECON.order: a mine's settlement first, the barracks and the range wait while one is short of wood)
        local settle_first = false   -- (§8.51 O5: holding the barracks for the mines' settlements cost defeats)
        -- (ECON.order, C1: the Stone Age's food sat at 3-43 for its first 15 minutes, the town centres idle; the boats
        -- that would feed it waited on wood, 20-60 in stock, while the second barracks and the range took 400+: they
        -- wait for the boats, as the owner's "a dock and 10 fishing boats at once")
        if settle_first or hold then
            -- (nothing)
        elseif (view.citizens >= (plan.barracks_at or 10) or emergency) and V.total(barracks) < 1 then
            order("barracks", {verb = "build", type = "b_barracks", near = "town"})
        elseif age >= 2 and V.cost(view, "b_archery_range") ~= nil and not going_up(barracks)
                and not going_up(ranges) then
            if (plan.army_first or ECON.order) and V.total(barracks) < plan.barracks then
                order("barracks", {verb = "build", type = "b_barracks", near = "town"})   -- the army's second barracks
            elseif V.total(ranges) < 1 and plan.ranges > 0 then
                order("range", {verb = "build", type = "b_archery_range", near = "town"})
            elseif (threatened or view.citizens >= 55) and V.total(barracks) < plan.barracks then
                order("barracks", {verb = "build", type = "b_barracks", near = "town"})
            elseif (threatened or view.citizens >= 65) and V.total(ranges) < plan.ranges then
                order("range", {verb = "build", type = "b_archery_range", near = "town"})
            end
        end

        -- Copper and later: a granary, then farms as the patches run out
        if plan.farms ~= nil and V.cost(view, "b_farm") ~= nil then
            local granaries = V.buildings(view, "b_granary")
            local farms = V.buildings(view, "b_farm")
            local patch_room = 0
            for _, s in ipairs(sites_of(view, "food", true)) do
                if s.claimed then
                    patch_room = patch_room + s.room
                end
            end
            -- (BO.OPT.lua_farms: the engine's fields, 8 by each granary as it stood, took the Copper Age's wood while
            -- granaries 2 and 3 waited, 3 standing 8-10 minutes in, and a third placed on the second's laid field was
            -- lost; lib.place picks each granary's site, room for its 8 fields clear of the other granaries' rings, one
            -- job at a time, ordered once its cost is in hand, and the fields wait for the third, gfarms above)
            local lfarms = ECON.order and BO.OPT.lua_farms
            local placing = granaries ~= nil and granaries.queued > 0
            local gcost = lfarms and V.cost(view, "b_granary") or nil
            local gjob = false
            if lfarms then
                for _, k in ipairs(ai.keys((memory.place or {}).jobs or {})) do
                    gjob = gjob or string.sub(k, 1, 7) == "granary"
                end
            end
            if lfarms and V.total(granaries) < plan.granaries and not gjob and not placing and gcost ~= nil then
                local pays = true
                for r, n in pairs(gcost.cost) do
                    pays = pays and (n or 0) <= (view.stock[r] or 0)   -- (the reserve gives way: granaries first)
                end
                if pays then
                    PL.request(view, memory, "granary" .. V.total(granaries), "b_granary", {}, view.town_x, view.town_y,
                               PL.granary_spot)
                end
            elseif lfarms then
                -- (nothing: the granary's job is under way)
            elseif ECON.order and V.total(granaries) < plan.granaries and not going_up(granaries)
                    and V.cost(view, "b_granary") ~= nil then
                -- (the owner: 3 granaries at once in the Copper Age, the patch workers and hunters farm them)
                order("granary", {verb = "build", type = "b_granary", near = "town"})
            elseif V.total(granaries) < 1 and V.cost(view, "b_granary") ~= nil then
                order("granary", {verb = "build", type = "b_granary", near = "town"})
            elseif (farms == nil or farms.queued < 2) and V.total(farms) < plan.farms
                    and (patch_room < food_wanted - view.gatherers.food + 4
                         -- (ECON.order, the owner's playtest: "granary built but not farms?"; the owner's 3 granaries are
                         -- farmed at once: 8 farms a finished granary)
                         or (ECON.order and V.total(farms) < 8 * ((granaries or {}).finished or 0))) then
                order("farm", {verb = "build", type = "b_farm", near = "town"})
            elseif V.total(farms) >= 8 and V.total(granaries) < plan.granaries then
                order("granary", {verb = "build", type = "b_granary", near = "town"})
            end
        end
    end

    -- the soldiers, from each trainer in turn, while the army is short (the reserve keeps them off the advance's
    -- resources unless the town scrambles)
    if army_short then
        -- (lib.guard: the classes by the mix for the raiders seen, AI_RESEARCH §8.41)
        -- (lib.raid: while the Stone raid's force builds, 3 an order as under a threat)
        -- (plan.iron_free, AI_RESEARCH §8.50: while the next epoch's iron is short, or the reserve leaves the army less
        -- than an order of spearmen, the soldiers that cost none)
        local iron_free = plan.iron_free and saving and (view.stock.iron < (view.next_epoch_cost.iron or 0)
            or view.stock.iron - (view.reserve.iron or 0) < 180)
        -- (plan.train_spare, AI_RESEARCH §8.50: no order the reserve leaves unaffordable; a scramble spends the reserve)
        -- (plan.iron_lean, AI_RESEARCH §8.50: from the Copper Age while saving, this percent of the iron infantry's share
        -- trained as ranged soldiers)
        local spare = nil
        if plan.train_spare and not scramble then
            spare = {}
            for _, r in ipairs(V.resources) do
                spare[r] = view.stock[r] - (view.reserve[r] or 0)
            end
        end
        GD.train(view, memory, soldiers_wanted, order, (scramble or RD.state(memory) == "build") and 3 or 2, iron_free,
            spare,
            plan.iron_lean ~= nil and saving and view.epoch >= 2 and plan.iron_lean or 0)
    end

    -- the groups (lib.groups; docs/AI_LUA_UNITS.md §8 L5: Lua groups on the per-unit interface): the soldiers guard
    -- the town together (a defence of the claim range: they fight what comes onto the claimed land and come back), and
    -- one of them scouts, the nearest claimed site not explored yet first (the gatherers go only to what the player
    -- has seen), then the land beyond
    -- (lib.guard, AI_RESEARCH §8.41: the home guard waits at its post under a tower, fights the raids in the claim
    -- range with focus fire and pulls its hurt back; an old save's defend group "home" is disbanded into it)
    local old_home = G.role(memory, "home")
    if old_home ~= nil then
        G.disband(memory, old_home)
    end
    local home = GD.group(memory)
    local scout = G.role(memory, "scout")
    if scout ~= nil and scout.state == "done" then
        G.disband(memory, scout)
        scout = nil
    end
    local free = G.free_soldiers(view.town_x, view.town_y)
    if scout == nil and view.time >= SCOUT_AT and (memory.scouts or 0) < SCOUTS
            and (#free > 0 or (home ~= nil and #home.units > 1)) then
        local first = nil
        for _, s in ipairs(view.sites) do
            if s.claimed and not s.explored and (first == nil or s.distance < first.distance) then
                first = s
            end
        end
        local g = G.create(memory, {task = "scout", role = "scout", x = first and first.x or -1, y = first and first.y or -1})
        local n = G.recruit(memory, g, 1, {from = #free == 0 and home or nil, x = view.town_x, y = view.town_y})
        if n == 0 then
            G.disband(memory, g)
        else
            memory.scouts = (memory.scouts or 0) + 1
            free = G.free_soldiers(view.town_x, view.town_y)
        end
    end
    memory.town_x, memory.town_y = view.town_x, view.town_y   -- (the micro step's town)
    memory.epoch_now = view.epoch
    if ECON.order and BO.OPT.iron_recover then
        RC.parity = BO.OPT.metal_parity == true
        RC.cap_need = BO.OPT.recover_cap == true
        RC.count_raids = BO.OPT.recover_raids == true
        RC.step(view, memory, view.sites)   -- (before the guard: the operation's soldiers are committed)
    end
    GD.step(view, memory, {zone = view.claim_range})
    home = GD.group(memory)
    if memory.def ~= nil then   -- (lib.defence's guard_refuge: the guard's post, while it holds 4 or more)
        memory.def.guard_post = home ~= nil and home.post_x ~= nil and #home.units >= 4 and {home.post_x, home.post_y} or nil
    end
    if plan.watch then
        SC.step(view, memory, {from = home})
    end
    if plan.attack then
        AT.step(view, memory, {guard = home, keep = plan.attack_keep or 8})
    end
    if plan.raid or memory.raid ~= nil then
        -- (ready: boom-econ's phase signal; before it lands, 8 minutes into the Stone Age)
        local ready = memory.phase == "stone_developed"
            or (memory.phase == nil and view.epoch == 1 and view.time - view.epoch_start >= 480000)
        RD.step(view, memory, {guard = home, ready = ready})
    end

    -- the escort (§8.34): a contested mineral site (the claims' memory.contest) is held by a defend group from the
    -- home guard until the soldiers that kept the gatherers off it are gone; disbanded when the site is open again or
    -- the town is threatened (its soldiers go back to the guard). A lost escort is sent again after ESCORT_WAIT.
    local escort = G.role(memory, "escort")
    local contested = memory.contest
    if escort == nil and contested ~= nil and not threatened and home ~= nil and #home.units >= ESCORT_MIN + 2
            and view.time >= (memory.escort_next or 0) then
        local g = G.create(memory, {task = "defend", role = "escort", x = contested.x, y = contested.y, radius = 8})
        if G.recruit(memory, g, math.min(#home.units - 2, ESCORT_MAX), {from = home, x = contested.x, y = contested.y}) == 0 then
            G.disband(memory, g)
        end
        memory.escort_next = view.time + ESCORT_WAIT
    elseif escort ~= nil and (contested == nil or threatened or escort.x ~= contested.x or escort.y ~= contested.y) then
        G.disband(memory, escort)
    end
    G.step(view, memory)
    memory.def = memory.def or {}
    D.step(view, memory.def)
    -- (the owner: towers by the dock and the fishing grounds from the middle of the Stone Age; boom-econ builds them at
    -- these spots, lib.defence boats)
    if D.opts.boats and view.time % 30000 < 1000 then
        memory.boat_towers = D.boat_spots()
    end
    -- (plan.boat_guard, the owner: "sometimes a ship works") from the first enemy warship seen, this many warships of
    -- our own from the dock, guarding the fishing grounds (lib.navy's fleet step: they fight what comes in reach and
    -- fall back from 1.5 x)
    if plan.boat_guard ~= nil and memory.def ~= nil and memory.def.ships_seen ~= nil then
        local have = #ai.units{category = "ship", armed = true}
        local best = nil
        for _, c in ipairs(view.costs) do
            if c.military and not c.building and c.producer == "b_dock" and c.producers > 0
                    and (best == nil or V.sum(c.cost) < V.sum(best.cost)) then
                best = c
            end
        end
        if best ~= nil and have + best.requested + best.in_production < plan.boat_guard and best.requested == 0 then
            order("warship", {verb = "train", type = best.type, n = 1})
        end
        -- (AI_RESEARCH §8.50: the answer came 1-12 minutes after the first warship, its orders unaffordable under the
        -- epoch reserve) what the answer still needs, for boom-econ's reserve to give way to: the warships missing and,
        -- while the towers' attack upgrade is due, its next level's cost
        local need = {food = 0, wood = 0, stone = 0, gold = 0, iron = 0}
        local missing = best ~= nil and math.max(plan.boat_guard - have, 0) or 0
        for _, r in ipairs(V.resources) do
            need[r] = missing * (best ~= nil and best.cost[r] or 0)
        end
        -- (not the towers' attack level: their improvement point goes to their range, so it is never bought - 1,392
        -- refusals in 32 games, AI_RESEARCH §8.50)
        memory.priority_spend = V.sum(need) > 0 and need or nil
        if have > 0 then
            local fx, fy = D.fish_centre()
            N.fleet_step(memory, {x = fx, y = fy})
        end
    end

    if ECON.order then
        PL.step(view, memory)   -- (the settlements' builders back to the engine once they stand)
        if BO.OPT.shore_scout and phase == "pre" then
            BO.shore_scout(view, memory, saving)
        end
    end
    -- the plan line, once a minute
    if view.time % 60000 < 1000 and ECON.order then
        BO.trace(view, memory, phase, view.army_count)
    end
    if view.time % 60000 < 1000 then
        local w = memory.want or {}
        print(string.format("plan e=%d save=%s paid=%s threat=%d seen=%d army=%d/%d cit=%d/%d towers=%d boats=%d "
            .. "claim=%d want=%d/%d/%d/%d/%d", view.epoch, tostring(saving), tostring(paid), memory.threat or 0, seen,
            view.army_count, soldiers_wanted, view.citizens, cap, towers, view.boats, view.claim_range, w.food or 0,
            w.wood or 0, w.stone or 0, w.gold or 0, w.iron or 0))
    end
    -- every five minutes the nearest patches and mines: index, distance, C claimed, E explored, D drop site, H home,
    -- why the gatherers would pass it over (ok: they would not)
    if view.time % 300000 < 1000 then
        local parts = {}
        for _, r in ipairs({"food", "stone", "gold", "iron"}) do
            local n = 0
            for _, s in ipairs(sites_of(view, r, r == "food")) do
                if n < 4 then
                    parts[#parts + 1] = string.format("%s:%d:d%d:%s%s%s%s:%s", r, s.index, s.distance,
                        s.claimed and "C" or "-", s.explored and "E" or "-", s.has_drop and "D" or "-",
                        s.home and "H" or "-", s.blocked or "ok")
                end
                n = n + 1
            end
        end
        print("sites " .. table.concat(parts, " "))
    end
    memory.tags, memory.spots = tags, spots
    return orders
end

-- every 250 game ms (docs/AI_LUA_UNITS.md §5): the raid answer (lib.defence) on the events since the last call
function M.micro(info, memory)
    memory.def = memory.def or {}
    D.micro(memory.def, ai.events(), info.time, memory.town_x, memory.town_y, memory.epoch_now)
    return nil
end

return require("lib.verbs").wrap(M)
