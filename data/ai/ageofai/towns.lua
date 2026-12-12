-- Age of AI port, the towns and the outposts (upstream dll/ai/towns.c the towns on the home continent, dll/ai/expand.c
-- the expansion to other islands; UPSTREAM has the map and the licence: GPL-3.0, Grille and the Age of AI
-- contributors). require("ageofai.towns"). Hooked from main.lua after the economy's step.
--
-- towns.c (the [ai_base] towns bits, settings.lua): 1 RESOURCE TOWNS - every 30 s from the Copper Age with 20+
-- workers, no enemy soldiers in the base and its army at least the enemy's it knows, when the mines near its drop
-- sites are full (fewer than 4 free places) the richest explored mine group of the home continent that no other
-- player's drop site is within 18 tiles of, none of its own within 32, no enemy building it knows within 22 and no
-- enemy defence covers, 32 to 90 tiles from the base (nearer counting more): a Town Center (a Settlement when it
-- can't pay one; 2 SETTLEMENT: always a Settlement), then towers_per_town towers 5 tiles from it on the side of the
-- enemy it knows (else round it). towns_citizens citizens nearest the spot walk there and build (all on the drop site
-- until it stands, 3 on each tower); once the drop site stands they gather at its mines. A building destroyed is
-- laid again (3 times); the town lost (no building and no citizen of it left) - that spot again after 8 minutes,
-- three losses: never. 16 SPREAD: no waiting for the home mines, no count limit (15 workers a town, one going up
-- per 50 workers, only with a surplus), the map in cells of 8 tiles scored by its explored resources (a mine 3, a
-- bush 2, a tree 1, 12 trees a cell at most), the spot nearest to its towns within 45 tiles first, never more than
-- 20 tiles ahead of its front town; 2 towers and 1 per 4 mines, 5 houses, a wall 60+ tiles out. towns_care: the
-- spot and its way safe (no enemy soldiers known within 20, out of the enemy's reach and the lost fights, the way
-- from its nearest town clear of threats and 22 tiles of enemy buildings). 8 FORWARD BASE: where the army is (the
-- force's staging point with 8+ soldiers, else its biggest group of 8+ in an 8-tile cell 32+ tiles out, pulled back
-- to the first tile out of the enemy's reach), 32+ tiles from the base and every town, its army 0.8 x the enemy's,
-- a tower it can pay: towns_citizens + 2 citizens put up two towers towards the front, a Hospital, a production
-- building behind the towers, two towers on the flanks and an 11-tile wall 3 tiles in front of the two front
-- towers; then they go back. The reserve (towns_reserve): the drop site a town waits for (a Town Center for 90 s,
-- then a Settlement, 3 minutes at most), its next tower once the drop site is laid, a forward base's two towers and
-- Hospital while it saves.
--
-- expand.c (the expand_islands bits): 1 SETTLE - from the Copper Age and minute expand_minute, once its miners fill
-- half the home island's mine places (or from minute 15), with 25+ workers and its army not weaker than the enemy's
-- it knows: the island with the most mines it has explored (10 a mine, a quarter a tile of distance, 15 an enemy
-- building known there) that holds no ally's building (4 ALLY: those count as free), no enemy town or defence it
-- knows, at most 3 enemy buildings and no more enemy soldiers known within 20 tiles of its mines than its guard;
-- never one lost three times (8 minutes after a loss). A transport (its own, idle and empty, the last trip's first,
-- else trained), expand_citizens citizens nearest the home shore and expand_guard land soldiers board at the home
-- shore nearest the base and the island (the load once the transport is there and 3 in 4 are near, or after 2
-- minutes; sails when all are aboard, 7 in 10 after 90 s of loading, or with 3 citizens after 4 minutes; the sea
-- held - called off and unloaded at home) and unload at the island's shore nearest its mines. Ashore: a Settlement
-- by the mines (all on it until it stands), a tower between the mines and the sea, one by the Settlement (2 BARRACKS:
-- a barracks too; 128 FOLLOW: a ring of four towers, a guard of 4, only while it holds the sea and its army is
-- 1.5 x the enemy's); once the Settlement stands the citizens gather at the island's free mines, the guard stays by
-- it and attacks what it sees within 14 tiles; more citizens (expand_trips in all) every 2 minutes while the island
-- has free places, no enemy was seen there for a minute and the army is not outmatched. 256 FORT: a square fort round
-- the free mine nearest the drop site - its four towers at the corners 4 tiles out (the side towards the drop site
-- stays open), the three other sides walled between the corners once two stand (20 s, no enemy there, the stock above
-- 100 stone); its guard wants a third of the island's citizens, 8 once an enemy was seen there in 5 minutes, 12 at
-- most, and a soldier-only trip every 2 minutes while short; 2 losses give an island up (not 3). Lost (nothing of it
-- there 20 s): again after 8 minutes (15 with FORT), 3 losses (2 with FORT): never. 8 EARLY: from expand_minute without waiting for the home mines,
-- from 20 workers. 32 MORE: once an outpost holds it is left to its own gatherers and the next island is planned (at
-- most expand_max, the nearest to what it holds). 64 FORWARD: an outpost nearer the enemy's known buildings than
-- home gets a barracks and two more towers while the AI holds the sea.
--
-- THE PARTY (towns.c 1024, the shipped ini's "resource_towns, spread, party" = 1041; here settings.towns bit 1024): a
-- town founded as the player does it - its citizens and TN_ESCORT 3 land soldiers, a tower where the way from the
-- nearest town or the base crosses into the site's territory (TK_ARRIVE; none when the site lies in the territory it
-- comes from, or within TN_ARRIVE_NEAR tiles of the crossing), the site looked at free (its own eyes within 15 tiles, or
-- TN_SITE_WAIT), then a tower at the site, the drop site and the town as before. No tower of theirs up and 2+ enemy
-- soldiers by the party winning (the local fight under 1): the party goes home, the unbuilt foundations removed, the
-- spot marked as a town lost. The escort is released when the town stands (or is lost).
--
-- FRONT GUARDS (expand.c, settings.front_guards, on upstream): an island the AI holds whose territory is a FRONT
-- (territories.lua's role front, its own land) and that stands short of its guard wanted by more than a quarter
-- (tv_front_guard: a third of its citizens there, 3..12, 8 with enemies seen) gets a boat of soldiers as an outpost
-- does - the outpost's own ferry (ex_ferry_ship with guard_only, held_trip), no other boat while one is under way, 2
-- minutes apart, none while a new outpost is in the making. A backland island gets none. The soldiers land free (held by
-- nobody: they stand and fight what comes) and the force leaves them alone (M.leave_front_guards, expand_front_guard).
--
-- STRANDED CITIZENS (expand.c rs_look / rs_act, on for every mod AI whatever expand_islands says): idle citizens on a
-- land with no drop site of the AI's (not its home land or the outpost's island) are watched 30 s, then a free
-- transport on that sea (not the ferry's, the outpost's, a landing's or the rescue's; held at CARRY) fetches as many as
-- it can and puts them off by a drop site at home. The look is 5 s, the trip gives up when the ship is gone, nobody is
-- left, boarding took 4 minutes or home is 6; a dead transport's passengers are free again. CITIZENS THAT CAN STILL
-- WORK (expand.c citizens_useful, for the surrender): a citizen counts when it is aboard or inside something, on a
-- land with a drop site, able to build one (the wood for a Settlement) or reachable by the rescue - not every citizen.
--
-- towns.c 128 FORT: a resource town built as a fort - four towers at least, the first four on the square's corners
-- round the mine nearest its drop site (sf_corner, open towards the drop site), the walls once two stand (sf_walls),
-- and the garrison (tn_garrison_run). A claim draws the same square's walls.
--
-- towns.c 512 MINE RAIDS: the crew goes with a detachment's take (detach.lua calls M.crew_start/follow/release) and
-- a raider of one is neither a garrison nor an escort soldier (det_units).
--
-- Not ported (UPSTREAM says so): the sites' memory; expand.c 16 EXTRA (the
-- citizens' goal) and 512 GUNS,
-- 1024 THE LANDING AS THE PLAYER DOES IT (the beachhead, its phases 5-7 and the tower at the
-- unload tile: towns.lua's outpost keeps phases 1-4), the empty transport's scouting trip (phase 4: here an island's
-- mines are known only once explored), THE LANDING'S AIR TRANSPORT (a transport helicopter: no API), the FIRST COME
-- turn-backs (the outpost's own ferry only), the islands log.
local V = require("lib.view")
local N = require("lib.navy")
local T = require("ageofai.territories")   -- [territories.c] the front's guard, the territory a site is in
local S = require("ageofai.settings")
local CV = require("ageofai.convoy")   -- [convoy.c] the lifeboat: its manager stands back
local CL = require("ageofai.claims")   -- [claims.c] the rescue holds its transport
local M = {}

local FARM_EPOCH = 2
local TN_PROJ = 24
local TN_SPREAD_WORKERS = 15
local TN_SPREAD_BUILDING = 50
local TN_CELL = 8
local TN_CELL_WOOD = 12
local TN_CELL_MIN = 3
local TN_COMPACT = 45
local TN_FRONT_STEP = 20
local TN_FAR_WALL = 60
local TN_HOUSES = 5
local TN_CARE_TRIES = 24
local TN_CARE_SOLDIERS = 20
local TN_CARE_PAUSE = 300000
local TN_ESCORT = 3            -- THE PARTY: land soldiers with its citizens (TN_ESCORT)
local TN_ARRIVE_NEAR = 10      -- ... no arrival tower within this many tiles of the site (TN_ARRIVE_NEAR)
local TN_SITE_WAIT = 240000    -- ... the site looked at this long after the founding at most (TN_SITE_WAIT)
local TN_ESCORT_T = 20000      -- ... its escort looked for this often (tn_escort_run's gar_t)
local TN_PARTY_LOOKED = 15     -- ... its own eyes this near the site (intel_looked_ago's stand-in)
local TN_FRONT_T = 120000      -- FRONT GUARDS: a boat an island this often at most (ex_front_trip's trip_t)
local TK_DROP, TK_TOWER, TK_PROD, TK_HOUSE, TK_ARRIVE = 1, 2, 3, 4, 5
local K_NAME = {"drop site", "tower", "production building", "house", "arrival tower"}
local EX_PROJ = 8
local XK_TOWER, XK_DROP, XK_BARRACKS = 1, 2, 3
local XK_NAME = {"tower", "drop site", "barracks"}
local SF_R = 4                  -- FORT: its corner towers this far from the mine (defence.c SF_R)
local SF_GARRISON = 12          -- FORT: the guard it wants at most (EX_GARRISON)
local SF_LOSSES = 2             -- FORT: an island given up after this many losses (EX_LOSSES)
-- FORT's sides: 0 -x, 1 +x, 2 -y, 3 +y, and each side's two corner indices (sf_walls)
local SF_SIDES = {{3, 0}, {1, 2}, {0, 1}, {2, 3}}
local DROP_TYPES = {b_town_center = true, b_capitol = true, b_settlement = true}
local TOWN_TYPES = {b_town_center = true, b_capitol = true}
local MINERALS = {"stone", "gold", "iron"}
-- the wall classes, oldest first (UT_WALL_LINE)
local WALLS = {"b_wall_palisades", "b_wall_copper", "b_wall_bronze", "b_wall_middle", "b_wall_imperial", "b_wall_ww",
               "b_wall_digital", "b_wall_information", "b_wall_space"}
-- the towers' angles round the drop site (towns.c: (0.6 + 0.6 x nth / 2) radians to either side, x 2.6 with no
-- enemy known): cos and sin in thousandths (the runtime has no math.sin)
local ROT = {{825, 565}, {362, 932}, {-227, 974}, {-737, 675}, {-990, 141}, {-897, -443}}
local ROT_WIDE = {{11, 1000}, {-1000, 22}, {-36, -999}, {999, -43}, {54, 999}, {-998, 64}}

local function d2(x1, y1, x2, y2)
    local dx, dy = x1 - x2, y1 - y2
    return dx * dx + dy * dy
end

local function isqrt(v)
    if v <= 0 then
        return 0
    end
    local r = math.floor(math.sqrt(v))
    while r * r > v do
        r = r - 1
    end
    while (r + 1) * (r + 1) <= v do
        r = r + 1
    end
    return r
end

local function dist(x1, y1, x2, y2)
    return isqrt(d2(x1, y1, x2, y2))
end

local function has(bits, b)
    return (bits or 0) & b ~= 0
end

local function round_div(v, d)
    if v >= 0 then
        return (v + d // 2) // d
    end
    return -((-v + d // 2) // d)
end

-- the land mass of a tile (a tile on none, a mine or a tree, takes a neighbour's); 0 unexplored or water
local function land_near(x, y)
    local t = ai.tile(x, y)
    if t ~= nil and (t.continent or 0) ~= 0 then
        return t.continent
    end
    for _, d in ipairs({{1, 0}, {0, 1}, {-1, 0}, {0, -1}, {1, 1}, {-1, -1}, {2, 0}, {0, 2}, {-2, 0}, {0, -2}}) do
        t = ai.tile(x + d[1], y + d[2])
        if t ~= nil and (t.continent or 0) ~= 0 then
            return t.continent
        end
    end
    return 0
end

-- the water tile beside a shore tile on the sea
local function water_by(x, y, sea)
    for _, d in ipairs({{1, 0}, {-1, 0}, {0, 1}, {0, -1}, {2, 0}, {-2, 0}, {0, 2}, {0, -2}}) do
        local t = ai.tile(x + d[1], y + d[2])
        if t ~= nil and t.sea ~= nil and t.sea ~= 0 and (sea == nil or t.sea == sea) then
            return x + d[1], y + d[2]
        end
    end
    return nil
end

-- [priority.c] the memory of the step under way, for the list's refusals (prio_refuses: a town's building is a
-- building like any other; towns.c tn_run asks it before each project)
local prio_memory = nil
local function can_pay(view, type)
    local c = V.cost(view, type)
    if c == nil then
        return false
    end
    for _, r in ipairs(V.resources) do
        if view.stock[r] < c.cost[r] then
            return false
        end
    end
    if prio_memory ~= nil and require("ageofai.priority").refuses(view, prio_memory, type) ~= nil then
        return false
    end
    return true
end

local function tower_class(view)
    return require("ageofai.econ").tower_class(view)
end

local function wall_class(view)
    for k = #WALLS, 1, -1 do
        if V.cost(view, WALLS[k]) ~= nil then
            return WALLS[k]
        end
    end
    return nil
end

-- a type's cost per resource (0 when it cannot be made)
local function cost_of(view, type)
    local c = V.cost(view, type)
    local out = {}
    for _, r in ipairs(V.resources) do
        out[r] = c ~= nil and c.cost[r] or 0
    end
    return out
end

-- the enemy army it knows (the memory's armed units seen in the last 10 minutes) against its own land army, as hit
-- points x attack (ex_outmatched: upstream's strength is sqrt(hp x attack) a side; the port's measure throughout)
local function outmatched(view)
    local theirs = 0
    for _, m in ipairs(ai.memory{since = view.time - 600000}) do
        if not m.building then
            local c = ai.class(m.type)
            if c ~= nil and (c.attack or 0) > 0 then
                theirs = theirs + m.hp * c.attack
            end
        end
    end
    local mine = ai.strength(ai.units{category = "soldier"})
    return theirs > mine, mine, theirs
end

-- enemy soldiers known within r of a tile
local function raiders_known(x, y, r)
    local n = 0
    for _, m in ipairs(ai.memory{near = {x, y, r}}) do
        if not m.building then
            local c = ai.class(m.type)
            if c ~= nil and (c.attack or 0) > 0 then
                n = n + 1
            end
        end
    end
    return n
end

-- enemy soldiers seen now within r of a tile
local function raiders_near(x, y, r)
    local ids = ai.seen{enemy = true, armed = true, near = {x, y, r}}
    local cols = ai.get(ids, {"category"})
    local n = 0
    for k = 1, #ids do
        local c = cols.category[k]
        if c == "soldier" or c == "hero" then
            n = n + 1
        end
    end
    return n
end

-- in the enemy's reach it knows, or where it lost a fight (stage.c stage_danger)
local function stage_danger(x, y)
    return (ai.danger(x, y) or 0) > 0 or (ai.danger(x, y, "lost") or 0) > 0
end

-- THE LOCAL FIGHT at a place (cover.c cv_local, honest): its own land fighters by it against the enemy soldiers it sees
-- or remembers there, as percent (above 100 it is the stronger; 1000000: nothing to fight). Upstream's st_ratio reads
-- the damage tables this engine does not expose, so hit points x attack is the measure throughout the port
local function local_ratio(x, y, r)
    local own, foe = 0, 0
    for _, cat in ipairs({"soldier", "siege", "hero"}) do
        local ids = ai.units{category = cat, near = {x, y, r}, limit = 48}
        if #ids > 0 then
            local cols = ai.get(ids, {"hp", "attack"})
            for k = 1, #ids do
                own = own + (cols.hp[k] or 0) * (cols.attack[k] or 0)
            end
        end
    end
    local seen = ai.seen{enemy = true, armed = true, near = {x, y, r}}
    if #seen > 0 then
        local cols = ai.get(seen, {"hp", "attack", "category"})
        for k = 1, #seen do
            local cat = cols.category[k]
            if cat == "soldier" or cat == "siege" or cat == "hero" then
                foe = foe + (cols.hp[k] or 0) * (cols.attack[k] or 0)
            end
        end
    end
    for _, m in ipairs(ai.memory{near = {x, y, r}, limit = 48}) do
        if not m.building then
            local c = ai.class(m.type)
            if c ~= nil and (c.attack or 0) > 0 then
                foe = foe + m.hp * c.attack
            end
        end
    end
    return foe <= 0 and 1000000 or own * 100 // foe
end

-- THE PARTY: a town founded as the player does it (towns bit 1024)
local function party_on()
    return has(S.towns, 1024)
end

-- THE PARTY's arrival point (tn_arrive_point): where the way from the nearest standing town (else the base) crosses into
-- the site's territory, a few tiles in; nil when the site lies in that territory already, or when the crossing is within
-- TN_ARRIVE_NEAR tiles of the site (a tower there would only stand in the town's way)
local function tn_arrive_point(mem, view, cx, cy)
    local TT = T
    local fx, fy = view.town_x, view.town_y
    if fx < 0 then
        return nil
    end
    local bd = d2(fx, fy, cx, cy)
    for _, t in ipairs(mem.towns) do
        if t.state == 2 then
            local d = d2(t.x, t.y, cx, cy)
            if d < bd then
                bd, fx, fy = d, t.x, t.y
            end
        end
    end
    local tc = TT.terr_at(cx, cy)
    if tc == nil or TT.terr_at(fx, fy) == tc then
        return nil
    end
    local dx, dy = cx - fx, cy - fy
    local len = isqrt(d2(fx, fy, cx, cy))
    if len < 2 then
        return nil
    end
    for i = 1, len - 1 do
        if TT.terr_at(fx + dx * i // len, fy + dy * i // len) == tc then
            local ax, ay = fx + dx * (i + 3) // len, fy + dy * (i + 3) // len
            if d2(ax, ay, cx, cy) < TN_ARRIVE_NEAR * TN_ARRIVE_NEAR then
                return nil
            end
            return ax, ay
        end
    end
    return nil
end

local function say(fmt, ...)
    print("towns " .. string.format(fmt, ...))
end

-- ---------------------------------------------------------------------------------------------------------------
-- The world: the drop sites of the other players it knows, its own (and its towns going up), the enemy buildings it
-- knows (tn_world; fog-honest: the memory and the allies in sight, not the game's grid)

local function world(mem, view)
    local w = {drop = {}, own = {}, foe = {}}
    local ids = ai.units{category = "building"}
    local cols = ai.get(ids, {"type", "x", "y"})
    for k = 1, #ids do
        if DROP_TYPES[cols.type[k] or ""] and cols.x[k] ~= nil then
            w.own[#w.own + 1] = {cols.x[k], cols.y[k]}
        end
    end
    for _, t in ipairs(mem.towns) do
        if t.state ~= 0 then
            w.own[#w.own + 1] = {t.x, t.y}
        end
    end
    for _, m in ipairs(ai.memory{buildings = true}) do
        w.foe[#w.foe + 1] = {m.x, m.y}
        if DROP_TYPES[m.type] then
            w.drop[#w.drop + 1] = {m.x, m.y}
        end
    end
    local allies = ai.seen{enemy = false, category = "building"}
    cols = ai.get(allies, {"type", "x", "y"})
    for k = 1, #allies do
        if DROP_TYPES[cols.type[k] or ""] and cols.x[k] ~= nil then
            w.drop[#w.drop + 1] = {cols.x[k], cols.y[k]}
        end
    end
    return w
end

local function within(list, x, y, r)
    local rr = r * r
    for _, p in ipairs(list) do
        if d2(p[1], p[2], x, y) < rr then
            return true
        end
    end
    return false
end

-- the nearest of a list: its distance (nil for an empty list)
local function nearest(list, x, y)
    local bd, bp = nil, nil
    for _, p in ipairs(list) do
        local d = d2(p[1], p[2], x, y)
        if bd == nil or d < bd then
            bd, bp = d, p
        end
    end
    return bd, bp
end

local function bad_spot(mem, x, y, now, losses)
    for _, b in ipairs(mem.bad) do
        if d2(b.x, b.y, x, y) < 12 * 12 and (b.losses >= losses or now < b.again) then
            return true
        end
    end
    return false
end

-- the explored mines on the home continent (tn_site's list): id, x, y, room
local function home_mines(view, hc, r)
    local out = {}
    local bx, by = view.town_x, view.town_y
    for _, kind in ipairs(MINERALS) do
        local ids = ai.resources{kind = kind, near = {bx, by, r}}
        local cols = ai.get(ids, {"x", "y", "amount", "has_room"})
        for k = 1, #ids do
            if (cols.amount[k] or 0) > 0 and ai.reach(bx, by, cols.x[k], cols.y[k]) then
                out[#out + 1] = {id = ids[k], x = cols.x[k], y = cols.y[k], room = cols.has_room[k] and true or false}
            end
        end
    end
    return out
end

-- free places at the mines near its drop sites (tn_free_slots: the home continent's within 16 tiles of one of them;
-- here the view's sites, which lie within the claim range)
local function free_slots(view)
    local free = 0
    for _, s in ipairs(view.sites) do
        if s.units > 0 and s.resource ~= nil and s.resource ~= "food" and s.resource ~= "wood" and s.has_drop then
            free = free + math.max(s.capacity - s.workers, 0)
        end
    end
    return free
end

-- the gatherers a mine holds (the game's table 0x16): the view's mineral sites say it
local function mine_cap(view)
    for _, s in ipairs(view.sites) do
        if s.resource ~= nil and s.resource ~= "food" and s.resource ~= "wood" and s.capacity > 0 then
            return s.capacity
        end
    end
    return 8
end

-- ---------------------------------------------------------------------------------------------------------------
-- The site (tn_site): the home continent's best free mine group - its middle and its mines

local function tn_site(mem, view, hc, w, now)
    local mines = home_mines(view, hc, 100)
    local bx, by = view.town_x, view.town_y
    local best, bsc, bn = nil, 0, 0
    for _, m in ipairs(mines) do
        local db = dist(m.x, m.y, bx, by)
        local ok = db >= 32 and db <= 90
        ok = ok and not within(w.drop, m.x, m.y, 18) and not within(w.own, m.x, m.y, 32)
        ok = ok and not within(w.foe, m.x, m.y, 22)
        ok = ok and not bad_spot(mem, m.x, m.y, now, 3) and (ai.danger(m.x, m.y) or 0) == 0
        if ok then
            local n, sx, sy = 0, 0, 0
            for _, o in ipairs(mines) do
                if d2(m.x, m.y, o.x, o.y) <= 100 then
                    n, sx, sy = n + 1, sx + o.x, sy + o.y
                end
            end
            local sc = n * 3000 // (30 + db)
            if sc > bsc then
                best, bsc, bn = {x = sx // n, y = sy // n}, sc, n
            end
        end
    end
    return best, bn
end

-- towns_care part 1 (tn_safe): the spot and its way from its nearest town
local function tn_safe(view, w, px, py, mines, compact)
    local care = S.towns_care and 1 or 0
    if has(care, 2) and not compact and mines < 2 then
        return false
    end
    if not has(care, 1) then
        return true
    end
    if raiders_known(px, py, TN_CARE_SOLDIERS) > 0 or stage_danger(px, py) then
        return false
    end
    local fx, fy = view.town_x, view.town_y
    local bd = d2(px, py, fx, fy)
    for _, o in ipairs(w.own) do
        local d = d2(px, py, o[1], o[2])
        if d < bd then
            bd, fx, fy = d, o[1], o[2]
        end
    end
    -- the way: enemy soldiers it knows and their towers along it (the threat layer every 6 tiles)
    local len = dist(fx, fy, px, py)
    local steps = math.max(len // 6, 1)
    for k = 1, steps - 1 do
        local x, y = fx + (px - fx) * k // steps, fy + (py - fy) * k // steps
        if (ai.danger(x, y) or 0) > 0 then
            return false
        end
    end
    -- 22 tiles of the enemy buildings it knows: the way's nearest point to each
    local dx, dy = px - fx, py - fy
    local l2 = dx * dx + dy * dy
    for _, f in ipairs(w.foe) do
        local t = 0
        if l2 > 0 then
            t = ((f[1] - fx) * dx + (f[2] - fy) * dy) * 1000 // l2
            t = math.max(0, math.min(1000, t))
        end
        local ex, ey = fx + dx * t // 1000 - f[1], fy + dy * t // 1000 - f[2]
        if ex * ex + ey * ey < 22 * 22 then
            return false
        end
    end
    return true
end

-- SPREAD's cells (tn_site_spread): the explored resources of the home continent summed per 8-tile cell, cached for
-- two minutes (the trees are many). A cell: {ix, sc, n, sx, sy, mines}
local function spread_cells(mem, view, hc, now)
    if mem.cells ~= nil and now - (mem.cells_t or 0) < 120000 then
        return mem.cells, mem.cells_side
    end
    local map = ai.map()
    local side = math.min((map.width + TN_CELL - 1) // TN_CELL, 128)
    local cells = {}
    local function add(x, y, worth, wood, mine)
        local cx, cy = math.min(x // TN_CELL, side - 1), math.min(y // TN_CELL, side - 1)
        local ix = cy * side + cx
        local c = cells[ix]
        if c == nil then
            c = {ix = ix, sc = 0, n = 0, sx = 0, sy = 0, wood = 0, mines = 0, land = nil}
            cells[ix] = c
        end
        if wood > 0 and c.wood >= TN_CELL_WOOD then
            return
        end
        c.sc = c.sc + worth
        c.wood = c.wood + wood
        c.mines = c.mines + mine
        c.n = c.n + 1
        c.sx = c.sx + x
        c.sy = c.sy + y
    end
    local bx, by = view.town_x, view.town_y
    local far = map.width + map.height
    for _, kind in ipairs(MINERALS) do
        local ids = ai.resources{kind = kind, near = {bx, by, far}}
        local cols = ai.get(ids, {"x", "y", "amount"})
        for k = 1, #ids do
            if (cols.amount[k] or 0) > 0 and ai.reach(bx, by, cols.x[k], cols.y[k]) then
                add(cols.x[k], cols.y[k], 3, 0, 1)
            end
        end
    end
    do   -- berries (animals walk off, fish swim)
        local ids = ai.resources{kind = "food", near = {bx, by, far}}
        local cols = ai.get(ids, {"x", "y", "amount", "type"})
        for k = 1, #ids do
            if cols.type[k] == "res_forage_bush" and (cols.amount[k] or 0) > 0 then
                add(cols.x[k], cols.y[k], 2, 0, 0)
            end
        end
    end
    do   -- the trees nearest the base (a deviation: upstream reads every tree of the map; the charge bounds it here)
        local ids = ai.resources{kind = "wood", near = {bx, by, far}, limit = 1500}
        local cols = ai.get(ids, {"x", "y"})
        for k = 1, #ids do
            if cols.x[k] ~= nil then
                add(cols.x[k], cols.y[k], 1, 1, 0)
            end
        end
    end
    -- the cells on the home continent only (one look at each cell's middle; the bushes and trees were not checked)
    local list = {}
    for _, ix in ipairs(ai.keys(cells)) do
        local c = cells[ix]
        if c.mines > 0 or ai.reach(bx, by, c.sx // c.n, c.sy // c.n) then
            c.land = nil
            list[#list + 1] = c
        end
    end
    mem.cells, mem.cells_side, mem.cells_t = list, side, now
    return list, side
end

local function tn_site_spread(mem, view, hc, w, now)
    local list, side = spread_cells(mem, view, hc, now)
    local bx, by = view.town_x, view.town_y
    local byix = {}
    for _, c in ipairs(list) do
        byix[c.ix] = c
    end
    -- the front: its town nearest to an enemy building it knows
    local front = -1
    if #w.foe > 0 then
        local pts = {{bx, by}}
        for _, o in ipairs(w.own) do
            pts[#pts + 1] = o
        end
        for _, q in ipairs(pts) do
            local d = nearest(w.foe, q[1], q[2])
            d = isqrt(d)
            if front < 0 or d < front then
                front = d
            end
        end
    end
    local cand = {}
    for _, c in ipairs(list) do
        local sc, mines = 0, 0
        local gx, gy = c.ix % side, c.ix // side
        for dy = -1, 1 do
            for dx = -1, 1 do
                if gx + dx >= 0 and gx + dx < side and gy + dy >= 0 and gy + dy < side then
                    local e = byix[(gy + dy) * side + gx + dx]
                    if e ~= nil then
                        sc, mines = sc + e.sc, mines + e.mines
                    end
                end
            end
        end
        if sc >= TN_CELL_MIN then
            local px, py = c.sx // c.n, c.sy // c.n
            local dn = d2(px, py, bx, by)
            for _, o in ipairs(w.own) do
                dn = math.min(dn, d2(px, py, o[1], o[2]))
            end
            local ok = dn >= 32 * 32 and not within(w.drop, px, py, 18) and not within(w.foe, px, py, 22)
            ok = ok and not bad_spot(mem, px, py, now, 3) and (ai.danger(px, py) or 0) == 0
            if ok then
                local df = 0
                if #w.foe > 0 then
                    df = isqrt(nearest(w.foe, px, py))
                end
                if not (front >= 0 and df < front - TN_FRONT_STEP) then
                    local key = isqrt(dn) * 4 - math.min(sc, 24) - math.min(df, 160)
                    cand[#cand + 1] = {x = px, y = py, mines = mines, key = key, compact = dn <= TN_COMPACT * TN_COMPACT, ix = c.ix}
                end
            end
        end
    end
    -- within reach of a town first, else the nearest anywhere; with care the first whose spot and way are safe
    local care = S.towns_care and 1 or 0
    local tries = has(care, 3) and TN_CARE_TRIES or 1
    for _ = 1, tries do
        local bj = nil
        for j, c in ipairs(cand) do
            if not c.done and (bj == nil or (c.compact and not cand[bj].compact)
                    or (c.compact == cand[bj].compact and (c.key < cand[bj].key or (c.key == cand[bj].key and c.ix < cand[bj].ix)))) then
                bj = j
            end
        end
        if bj == nil then
            return nil
        end
        cand[bj].done = true
        if not has(care, 3) or tn_safe(view, w, cand[bj].x, cand[bj].y, cand[bj].mines, cand[bj].compact) then
            return {x = cand[bj].x, y = cand[bj].y}, cand[bj].mines
        end
    end
    return nil
end

-- ---------------------------------------------------------------------------------------------------------------
-- A town's citizens and buildings

-- a citizen that may go: not building, not aboard, on the home continent, not another town's (tn_free_cit; the
-- miners cannot be told apart here: a deviation)
local function taken_set(mem)
    local set = {}
    for _, t in ipairs(mem.towns) do
        if t.state ~= 0 then
            for _, id in ipairs(t.cit) do
                set[id] = true
            end
        end
    end
    if mem.ex ~= nil then
        for _, id in ipairs(mem.ex.pass or {}) do
            set[id] = true
        end
    end
    if mem.crew ~= nil then
        for _, id in ipairs(mem.crew) do
            set[id] = true
        end
    end
    return set
end

-- the town's citizens up to n: the nearest free ones, held by the script
-- the soldiers a detachment has (towns.c tn_garrison: a raider of one is neither a garrison nor an escort soldier)
local function det_units(memory)
    local set = {}
    local det = require("lib.groups").role(memory, "det")
    if det ~= nil then
        for _, id in ipairs(det.units) do
            set[id] = true
        end
    end
    return set
end

local function take_cits(mem, view, t, n)
    local set = taken_set(mem)
    local ids = ai.units{category = "citizen", held = "engine", near = {t.x, t.y, 300}, limit = 48}
    local cols = ai.get(ids, {"x", "y", "action", "inside"})
    local took = {}
    for k = 1, #ids do
        if #t.cit >= math.min(n, 12) then
            break
        end
        local id = ids[k]
        if cols.x[k] ~= nil and cols.inside[k] == nil and cols.action[k] ~= "build" and not set[id]
                and ai.reach(t.x, t.y, cols.x[k], cols.y[k]) then
            t.cit[#t.cit + 1] = id
            took[#took + 1] = id
        end
    end
    if #took > 0 then
        ai.take(took)
    end
    return #took
end

-- a forward base's production: the building of the soldier army_plan last picked, else Barracks
local function prod_type(memory)
    local a = memory.army or {}
    local p = a.plan ~= nil and a.plan.producer or a.last_producer
    return p or "b_barracks"
end

local function kind_type(view, kind, want)
    if kind == TK_PROD then
        return can_pay(view, want or "") and want or nil
    end
    if kind == TK_TOWER or kind == TK_ARRIVE then   -- THE PARTY's arrival tower is the newest tower too
        local tc = tower_class(view)
        return tc ~= nil and can_pay(view, tc) and tc or nil
    end
    if kind == TK_HOUSE then
        return can_pay(view, "b_house") and "b_house" or nil
    end
    if not has(S.towns, 2) and can_pay(view, "b_town_center") then
        return "b_town_center"
    end
    return can_pay(view, "b_settlement") and "b_settlement" or nil
end

-- a spot for type near c on the home continent (tn_spot: the engine's rings, the safe ones first)
local function tn_spot(view, type, cx, cy)
    local x, y = ai.find_site(type, cx, cy, {min = 1, max = 10, safe = true})
    if x == nil then
        x, y = ai.find_site(type, cx, cy, {min = 1, max = 10})
    end
    if x ~= nil and ai.reach(view.town_x, view.town_y, x, y) then
        return x, y
    end
    return nil
end

-- the unit vector (thousandths) from a to b; nil when they are one
local function unit_vec(ax, ay, bx, by)
    local dx, dy = bx - ax, by - ay
    local l = isqrt(dx * dx + dy * dy)
    if l < 1 then
        return nil
    end
    return dx * 1000 // l, dy * 1000 // l
end

-- the nth tower's spot: 5 tiles from d0 towards the enemy it knows (else round it), to either side in turn
local function tower_spot(t, d0x, d0y, nth)
    local ux, uy = unit_vec(d0x, d0y, t.tx, t.ty)
    local rot = ROT
    if ux == nil then
        ux, uy, rot = 1000, 0, ROT_WIDE
    end
    local k = math.min(nth // 2 + 1, #rot)
    local c, s = rot[k][1], rot[k][2]
    if nth % 2 == 0 then
        s = -s
    end
    local rx = (ux * c - uy * s) // 1000
    local ry = (ux * s + uy * c) // 1000
    return d0x + round_div(5 * rx, 1000), d0y + round_div(5 * ry, 1000)
end

local function mark_bad(mem, x, y, now, loss, again)
    local b = nil
    for _, o in ipairs(mem.bad) do
        if d2(o.x, o.y, x, y) < 12 * 12 then
            b = o
        end
    end
    if b == nil then
        if #mem.bad >= 16 then
            table.remove(mem.bad, 1)
        end
        b = {x = x, y = y, losses = 0, again = 0}
        mem.bad[#mem.bad + 1] = b
    end
    if loss then
        b.losses = b.losses + 1
    end
    if again > b.again then
        b.again = again
    end
    return b.losses
end

local function release_cits(t)
    if #t.cit > 0 then
        ai.release(t.cit)
    end
    t.cit = {}
    t.mine = {}
end

-- THE PARTY's escort back to the game (tn_gar_release): the town stands or is gone
local function release_escort(t)
    if t.esc ~= nil and #t.esc > 0 then
        ai.release(t.esc)
    end
    t.esc = {}
end

local function tn_lost(mem, t, now)
    local n = mark_bad(mem, t.x, t.y, now, true, now + 480000)
    mem.lost = (mem.lost or 0) + 1
    mem.lost_t = now
    release_cits(t)
    release_escort(t)
    if M.town_fort_release ~= nil then
        M.town_fort_release(t)
    end
    say("lost at=%d,%d times=%d", t.x, t.y, n)
    t.state = 0
end

-- the forward base's wall (tn_wall): once its two front towers stand, 11 tiles straight across the enemy's side, 3
-- tiles in front of them (defence.c's front wall); a resource town 60+ tiles out with SPREAD too
local function tn_wall(mem, view, t, now)
    local far = has(S.towns, 16) and d2(t.x, t.y, view.town_x, view.town_y) >= TN_FAR_WALL * TN_FAR_WALL
    if not (t.forward or far) or t.wall_tries >= 3 or (t.wall_t ~= 0 and now - t.wall_t < 180000) or ai.wall == nil then
        return
    end
    local a0, a1, front, n = nil, nil, 0, 0
    for _, p in ipairs(t.proj) do
        if p.kind == TK_TOWER and n < 2 then
            n = n + 1
            if p.state == 2 then
                front = front + 1
                if a0 == nil then
                    a0 = p
                else
                    a1 = p
                end
            end
        end
    end
    if front < 2 then
        return
    end
    local wtype = wall_class(view)
    if wtype == nil then
        return
    end
    local wc = cost_of(view, wtype)
    for _, r in ipairs(V.resources) do
        if view.stock[r] < 11 * wc[r] then
            return
        end
    end
    local ux, uy = unit_vec(t.x, t.y, t.tx, t.ty)
    if ux == nil then
        return
    end
    local mx, my = (a0.x + a1.x) // 2, (a0.y + a1.y) // 2
    local cx, cy = mx + round_div(3 * ux, 1000), my + round_div(3 * uy, 1000)
    local px, py = -uy, ux
    local ax, ay = math.abs(px), math.abs(py)
    local sx = ax * 1000 > 2414 * ay and (px > 0 and 1 or -1) or (ay * 1000 > 2414 * ax and 0 or (px > 0 and 1 or -1))
    local sy = ay * 1000 > 2414 * ax and (py > 0 and 1 or -1) or (ax * 1000 > 2414 * ay and 0 or (py > 0 and 1 or -1))
    local h = (sx ~= 0 and sy ~= 0) and 4 or 5
    local x1, y1, x2, y2 = cx + sx * h, cy + sy * h, cx - sx * h, cy - sy * h
    t.wall_t = now
    t.wall_tries = t.wall_tries + 1
    if raiders_near(cx, cy, 10) > 0 or raiders_near(x1, y1, 10) > 0 or raiders_near(x2, y2, 10) > 0 then
        return
    end
    local map = ai.map()
    for _, q in ipairs({{x1, y1}, {x2, y2}, {cx, cy}}) do
        if q[1] < 3 or q[2] < 3 or q[1] >= map.width - 3 or q[2] >= map.height - 3 then
            return
        end
        local tile = ai.tile(q[1], q[2])
        if tile == nil or (tile.continent or 0) == 0 then
            return
        end
    end
    local builders = {}
    for _, id in ipairs(t.cit) do
        builders[#builders + 1] = id
    end
    if #builders == 0 then
        return
    end
    local code = ai.wall(builders, wtype, x1, y1, x2, y2)
    if code == "ok" then
        mem.walls = (mem.walls or 0) + 1
        say("wall type=%s from=%d,%d to=%d,%d town=%d,%d", wtype, x1, y1, x2, y2, t.x, t.y)
    end
end

local function tn_found(mem, memory, view, cx, cy, nmines, w, now, forward, fx, fy)
    if #mem.towns >= 128 then
        return nil
    end
    local t = {x = cx, y = cy, tx = cx, ty = cy, state = 1, forward = forward, wall_tries = 0, wall_t = 0, proj = {},
               cit = {}, mine = {}, t = now, plan_t = 0, hurt_t = 0, nmines = nmines,
               party = false, arrive_x = -1, arrive_y = -1, site_ok = false, site_t = 0, esc = {}, esc_t = 0}
    local _, f = nearest(w.foe, cx, cy)
    if f ~= nil then
        t.tx, t.ty = f[1], f[2]
    end
    local function proj(kind, want)
        t.proj[#t.proj + 1] = {kind = kind, want = want, state = 0, tries = 0, waits = 0, id = 0, x = 0, y = 0, type = ""}
    end
    if forward then   -- towers first (the cover), the Hospital, production, the flanks
        t.tx, t.ty = fx, fy
        proj(TK_TOWER)
        proj(TK_TOWER)
        if V.cost(view, "b_hospital") ~= nil then
            proj(TK_PROD, "b_hospital")
        end
        proj(TK_PROD, prod_type(memory))
        proj(TK_TOWER)
        proj(TK_TOWER)
    else
        proj(TK_DROP)
        -- THE PARTY: a tower where the party arrives, laid before everything (tn_run's order)
        if party_on() then
            t.party = true
            local ax, ay = tn_arrive_point(mem, view, cx, cy)
            if ax ~= nil then
                t.arrive_x, t.arrive_y = ax, ay
                proj(TK_ARRIVE)
            end
        end
        -- SPREAD: 2 towers and 1 more for every 4 mines of its group, and 5 houses
        local towers = has(S.towns, 16) and 2 + nmines // 4 or S.towers_per_town
        towers = math.max(towers, S.towers_per_town)
        if has(S.towns, 128) then   -- [towns.c 128 FORT] a town built as a fort: four towers on its square
            towers = math.max(towers, 4)
        end
        for _ = 1, towers do
            if #t.proj < TN_PROJ - 5 then
                proj(TK_TOWER)
            end
        end
        if has(S.towns, 16) then
            for _ = 1, TN_HOUSES do
                proj(TK_HOUSE)
            end
        end
    end
    take_cits(mem, view, t, forward and S.towns_citizens + 2 or S.towns_citizens)
    mem.founded = (mem.founded or 0) + 1
    -- the first free slot of the list (a lost town's record is reused)
    local slot = #mem.towns + 1
    for k, o in ipairs(mem.towns) do
        if o.state == 0 and slot > #mem.towns then
            slot = k
        end
    end
    mem.towns[slot] = t
    say("%s at=%d,%d mines=%d dist=%d citizens=%d", forward and "forward_base" or "resource_town", cx, cy, nmines,
        dist(cx, cy, view.town_x, view.town_y), #t.cit)
    return t
end

-- TAKE MINES (towns.c 256): the mines it has seen within r of c (gatherable minerals only)
local function mine_near(x, y, r)
    local n = 0
    for _, kind in ipairs(MINERALS) do
        for _, id in ipairs(ai.resources{kind = kind, near = {x, y, r}, limit = 64}) do
            local u = ai.unit(id)
            if u ~= nil and (u.amount or 0) > 0 then
                n = n + 1
            end
        end
    end
    return n
end

-- TAKE MINES: the claim's plan - no houses, at least four towers on a square round the mine, rebuilt like FORT's
local function claim_plan(t)
    local keep = {}
    for _, p in ipairs(t.proj) do
        if p.kind ~= TK_HOUSE then
            keep[#keep + 1] = p
        end
    end
    t.proj = keep
    local towers = 0
    for _, p in ipairs(t.proj) do
        if p.kind == TK_TOWER then
            towers = towers + 1
        end
    end
    while towers < 4 and #t.proj < TN_PROJ do
        t.proj[#t.proj + 1] = {kind = TK_TOWER, state = 0, tries = 0, waits = 0, id = 0, x = 0, y = 0, type = ""}
        towers = towers + 1
    end
    t.claim = true
    return t
end

-- TAKE MINES: a town where the force has just razed what stood at (x, y) - a drop site by mines: 1 when founded
function M.claim(view, memory, x, y)
    if not has(S.towns, 256) then
        return nil
    end
    local mem = memory.towns
    if mem == nil or view.town_x < 0 then
        return nil
    end
    if view.epoch < FARM_EPOCH or view.citizens < 20 or (view.threat_strength or 0) > 0 then
        return nil
    end
    local hc = land_near(view.town_x, view.town_y)
    if hc == 0 or land_near(x, y) ~= hc then
        return nil
    end
    local now = view.time
    for _, t in ipairs(mem.towns) do
        if t.state ~= 0 and d2(t.x, t.y, x, y) < 18 * 18 then
            return nil
        end
    end
    local n = mine_near(x, y, 12)
    if n == 0 then
        return nil
    end
    local w = world(mem, view)
    for _, o in ipairs(w.own) do
        if d2(o[1], o[2], x, y) < 18 * 18 then
            return nil
        end
    end
    local t = tn_found(mem, memory, view, x, y, n, w, now, false)
    if t == nil then
        return nil
    end
    claim_plan(t)
    if #t.cit < 3 then
        take_cits(mem, view, t, 3)
    end
    mem.claims = (mem.claims or 0) + 1
    say("mine_claim at=%d,%d mines=%d citizens=%d", x, y, n, #t.cit)
    return t
end

-- THE PARTY's escort (tn_escort_run): TN_ESCORT land soldiers with its citizens - to where they arrive until that tower
-- is laid, then on to the site (their eyes are what "looked at" means); what comes they fight on their own. Taken as
-- FORT's garrison is (no soldier of two towns, none while the base is threatened), a quarter of the land army at most
local function tn_escort_run(mem, memory, view, t, now)
    local hc = land_near(t.x, t.y)
    local live = ai.get(t.esc, {"x", "y", "hp"})
    local keep = {}
    for k, id in ipairs(t.esc) do
        if live.x[k] ~= nil and (live.hp[k] or 0) > 0 then
            keep[#keep + 1] = id
        end
    end
    t.esc = keep
    if #t.esc < TN_ESCORT and (t.esc_t == 0 or now - t.esc_t >= TN_ESCORT_T) and (view.threat_strength or 0) <= 0 then
        t.esc_t = now > 0 and now or 1
        local held, kept = {}, 0
        for _, o in ipairs(mem.towns) do
            if o.state ~= 0 and o.esc ~= nil then
                for _, id in ipairs(o.esc) do
                    held[id] = true
                    kept = kept + 1
                end
            end
        end
        local bx, by = t.x, t.y
        if #t.cit > 0 then
            local c = ai.unit(t.cit[1])
            if c ~= nil then
                bx, by = c.x, c.y
            end
        end
        local ids = ai.units{category = "soldier", near = {bx, by, 300}, limit = 64}
        local cols = ai.get(ids, {"x", "y", "inside", "action", "held"})
        local det, cand, all = det_units(memory), {}, 0
        for k, id in ipairs(ids) do
            if cols.x[k] ~= nil and cols.inside[k] == nil then
                local tile = ai.tile(cols.x[k], cols.y[k])
                if tile ~= nil and (tile.continent or 0) == hc then
                    all = all + 1
                    if cols.action[k] ~= "attack" and not held[id] and not det[id]
                            and ai.reach(t.x, t.y, cols.x[k], cols.y[k]) then
                        -- the free ones first, then the force's (armies.c ar_take: soldiers at home, never those out)
                        cand[#cand + 1] = {id = id, d = d2(cols.x[k], cols.y[k], bx, by),
                                           held = cols.held[k] ~= "engine"}
                    end
                end
            end
        end
        table.sort(cand, function(a, b)
            if a.held ~= b.held then
                return not a.held
            end
            if a.d ~= b.d then
                return a.d < b.d
            end
            return a.id < b.id
        end)
        local take = TN_ESCORT - #t.esc
        local share = all // 4 - kept   -- a quarter of its land army in escorts at most
        if take > share then
            take = share
        end
        local took, from_force = {}, {}
        for k = 1, math.min(take, #cand) do
            t.esc[#t.esc + 1] = cand[k].id
            took[#took + 1] = cand[k].id
            if cand[k].held then
                from_force[cand[k].id] = true
            end
        end
        if #took > 0 then
            if next(from_force) ~= nil then   -- the force gives them up (army.lua's list)
                local force = require("lib.groups").role(memory, "force")
                local am = memory.army or {}
                if force ~= nil and not am.out then
                    local rest = {}
                    for _, id in ipairs(force.units) do
                        if not from_force[id] then
                            rest[#rest + 1] = id
                        end
                    end
                    force.units = rest
                end
            end
            ai.take(took)
            mem.guards = (mem.guards or 0) + #took
            say("escort town=%d,%d soldiers=%d", t.x, t.y, #t.esc)
        end
    end
    -- where: the arrival point until its tower is laid (or there is none), then the site
    local laid = true
    for _, p in ipairs(t.proj) do
        if p.kind == TK_ARRIVE and p.state == 0 then
            laid = false
        end
    end
    local tx, ty = t.x, t.y
    if not laid then
        tx, ty = t.arrive_x, t.arrive_y
    end
    if raiders_near(tx, ty, 15) > 0 then
        t.foe_t = now > 0 and now or 1
        return
    end
    for _, id in ipairs(t.esc) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil and u.action ~= "move" and d2(u.x, u.y, tx, ty) > 6 * 6 then
            ai.move(id, tx, ty)
            mem.orders = (mem.orders or 0) + 1
        end
    end
end

-- TAKE MINES' crew (tn_crew_start/follow/release): a push at a drop site by mines takes TN_CREW free citizens along;
-- they walk TN_CREW_BEHIND tiles behind the force's middle on the side of home, found the town there, and go home when
-- the force does. Not held (as upstream): they are free citizens the script moves
local TN_CREW = 6
local TN_CREW_BEHIND = 12

function M.crew_start(view, memory, x, y)
    if not (has(S.towns, 256) or S.mine_raids) then
        return 0
    end
    local mem = memory.towns
    if mem == nil or view.town_x < 0 or view.epoch < FARM_EPOCH or view.citizens < 20 then
        return 0
    end
    if (view.threat_strength or 0) > 0 or (mem.crew ~= nil and #mem.crew > 0) then
        return 0
    end
    local set = taken_set(mem)
    local ids = ai.units{category = "citizen", near = {x, y, 300}, limit = 48}
    local cols = ai.get(ids, {"x", "y", "action", "inside"})
    local crew = {}
    for k = 1, #ids do
        if #crew >= TN_CREW then
            break
        end
        local id = ids[k]
        if cols.x[k] ~= nil and cols.inside[k] == nil and cols.action[k] ~= "build" and not set[id]
                and ai.reach(x, y, cols.x[k], cols.y[k]) then
            crew[#crew + 1] = id
        end
    end
    mem.crew = crew
    mem.crew_t = 0
    if #crew > 0 then
        say("crew %d citizens go with the push", #crew)
    end
    return #crew
end

function M.crew_follow(memory, mid_x, mid_y, home_x, home_y, now)
    local mem = memory.towns
    if mem == nil or mem.crew == nil or #mem.crew == 0 then
        return
    end
    local live = ai.get(mem.crew, {"x", "y", "hp"})
    local keep = {}
    for k, id in ipairs(mem.crew) do
        if live.x[k] ~= nil and (live.hp[k] or 0) > 0 then
            keep[#keep + 1] = id
        end
    end
    mem.crew = keep
    if now - (mem.crew_t or 0) < 8000 then
        return
    end
    mem.crew_t = now > 0 and now or 1
    local dx, dy = home_x - mid_x, home_y - mid_y
    local l = isqrt(dx * dx + dy * dy)
    local px, py = mid_x, mid_y
    if l > 1 then
        px, py = mid_x + round_div(dx * TN_CREW_BEHIND, l), mid_y + round_div(dy * TN_CREW_BEHIND, l)
    end
    for _, id in ipairs(mem.crew) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil and u.action ~= "move" and d2(u.x, u.y, px, py) > 5 * 5 then
            ai.move(id, px, py)
            mem.orders = (mem.orders or 0) + 1
        end
    end
end

function M.crew_release(memory, x, y)
    local mem = memory.towns
    if mem == nil or mem.crew == nil or #mem.crew == 0 then
        return
    end
    for _, id in ipairs(mem.crew) do
        ai.move(id, x, y)
    end
    mem.crew = {}
end

-- a town (tn_run, every 2 s): its buildings (laid in order, laid again when destroyed), its builders, its citizens
-- to its mines
local function tn_run(mem, memory, view, t, now)
    local standing, drop_ok, any, dropped = 0, false, false, 0
    local tries_max = 3
    for _, p in ipairs(t.proj) do
        if p.state == 1 or p.state == 2 then
            local u = ai.unit(p.id)
            if u == nil then
                -- a foundation gone within 10 s was never built (its builders could not reach it: the engine cancels
                -- it): no try spent, 6 such at most
                if p.state == 1 and now - (p.laid_t or 0) < 10000 and (p.vanished or 0) < 6 then
                    p.tries = p.tries - 1
                    p.vanished = (p.vanished or 0) + 1
                end
                -- towns.c TN_TRIES: a fort's towers are laid again 8 times, the rest 3
                local most = (p.kind == TK_TOWER and (has(S.towns, 128) or t.claim)) and 8 or tries_max
                say("%s destroyed at=%d,%d town=%d,%d again=%s", K_NAME[p.kind], p.x, p.y, t.x, t.y, tostring(p.tries < most))
                p.id = 0
                p.state = p.tries < most and 0 or 3
                t.hurt_t = now
                if p.state == 0 then
                    mem.rebuilt = (mem.rebuilt or 0) + 1
                end
            else
                if p.state == 1 and u.built then
                    p.state = 2
                    mem.built = (mem.built or 0) + 1
                end
                any = true
            end
        end
        if p.state == 2 then
            standing = standing + 1
        end
        if p.state == 3 then
            dropped = dropped + 1
        end
        if p.kind == TK_DROP and p.state == 2 then
            drop_ok = true
        end
    end
    if t.forward then
        drop_ok = true   -- none: its buildings go up at once
    end
    -- its citizens alive
    local cols = ai.get(t.cit, {"x", "y", "action", "tx", "ty", "inside"})
    local alive = {}
    for k, id in ipairs(t.cit) do
        if cols.x[k] ~= nil then
            alive[#alive + 1] = {id = id, x = cols.x[k], y = cols.y[k], action = cols.action[k], tx = cols.tx[k], ty = cols.ty[k], inside = cols.inside[k]}
        else
            t.hurt_t = now
            t.mine[id] = nil
        end
    end
    t.cit = {}
    for _, c in ipairs(alive) do
        t.cit[#t.cit + 1] = c.id
    end
    if not any and #t.cit == 0 and now - t.t > 60000 then
        tn_lost(mem, t, now)
        return
    end
    -- towns_remove_unbuilt: going up with all its citizens dead - its foundations removed and the town lost
    if S.towns_remove_unbuilt and t.state == 1 and any and #t.cit == 0 and now - t.t > 60000 then
        local removed = 0
        for _, p in ipairs(t.proj) do
            if p.state == 1 then
                ai.delete(p.id)
                p.id, p.state, removed = 0, 3, removed + 1
            end
        end
        say("citizens dead at=%d,%d removed=%d", t.x, t.y, removed)
        tn_lost(mem, t, now)
        return
    end
    -- THE PARTY: no tower of theirs up and 2 or more enemy soldiers by the party winning (the local fight under 1) - home,
    -- the unbuilt foundations removed, the spot as a town lost is (towns.c THE PARTY)
    if t.party and t.state == 1 and not t.forward and #t.cit > 0 and #alive > 0 then
        local up = 0
        for _, p in ipairs(t.proj) do
            if p.state == 2 and (p.kind == TK_TOWER or p.kind == TK_ARRIVE) then
                up = up + 1
            end
        end
        local sx, sy = 0, 0
        for _, c in ipairs(alive) do
            sx, sy = sx + c.x, sy + c.y
        end
        local pcx, pcy = sx // #alive, sy // #alive
        local foes = up > 0 and 0 or raiders_near(pcx, pcy, 12)
        local ratio = 1000000
        if foes >= 2 then
            ratio = local_ratio(pcx, pcy, 12)
        end
        if ratio < 100 then
            local removed = 0
            for _, p in ipairs(t.proj) do
                if p.state == 1 then
                    ai.delete(p.id)
                    p.id, p.state, removed = 0, 3, removed + 1
                end
            end
            mem.gaveup = (mem.gaveup or 0) + 1
            say("party_back at=%d,%d from=%d,%d foes=%d ratio=%d removed=%d citizens=%d", t.x, t.y, pcx, pcy, foes,
                ratio, removed, #t.cit)
            if view.town_x >= 0 then
                ai.move(t.cit, view.town_x, view.town_y)
            end
            release_cits(t)
            tn_lost(mem, t, now)
            return
        end
    end
    -- towns_care parts 8 and 16 (off upstream: TN_CARE): hold under attack, give up a town going up that they hurt
    local care = S.towns_care and 1 or 0
    local hot = has(care, 8) and not t.forward and raiders_near(t.x, t.y, 12) > 0
    if hot and has(care, 16) and t.state == 1 and not drop_ok and t.hurt_t ~= 0 and now - t.hurt_t < 30000 then
        for _, p in ipairs(t.proj) do
            if p.state == 1 then
                ai.delete(p.id)
                p.id, p.state = 0, 3
            end
        end
        mem.gaveup = (mem.gaveup or 0) + 1
        say("given_up at=%d,%d why=hurt", t.x, t.y)
        tn_lost(mem, t, now)
        return
    end
    -- its first drop site not paid in 3 minutes: given up, not lost (that spot not again for 5 minutes). THE PARTY: of
    -- the site found free (its clock then)
    if t.proj[1].state == 0 and t.proj[1].tries == 0 and now - t.t > 180000
            and not (t.party and (not t.site_ok or now - t.site_t <= 180000)) then
        mem.unpaid = (mem.unpaid or 0) + 1
        say("given_up at=%d,%d why=unpaid", t.x, t.y)
        mark_bad(mem, t.x, t.y, now, false, now + 300000)
        release_cits(t)
        release_escort(t)
        M.town_fort_release(t)
        t.state = 0
        return
    end
    -- [towns.c 128 FORT / a claim] its square draws the walls (sf_walls) instead of the forward base's line; a
    -- 128 FORT town also has its garrison of land soldiers (tn_garrison_run)
    if (has(S.towns, 128) or t.claim) and not t.forward then
        M.town_fort_walls(view, t, now)
    else
        tn_wall(mem, view, t, now)
    end
    if has(S.towns, 128) and not t.forward and t.state == 1 and drop_ok then
        M.town_garrison_run(mem, memory, view, t, now)
    end
    -- THE PARTY's escort (FORT's garrison from the drop site on, which this port has not)
    if t.party and t.state == 1 and not t.forward and not (has(S.towns, 128) and drop_ok) then
        tn_escort_run(mem, memory, view, t, now)
    end
    if t.state == 1 and t.forward and standing + dropped == #t.proj then
        release_cits(t)   -- its citizens back to the game
    end
    if t.state == 1 and drop_ok and standing + dropped == #t.proj then
        t.state = 2
        mem.held = (mem.held or 0) + 1
        say("stands at=%d,%d buildings=%d citizens=%d", t.x, t.y, standing, #t.cit)
        if t.party then
            release_escort(t)   -- the town stands: its escort the game's again
        end
    end
    if hot then
        return
    end
    -- the builders on each project (a citizen building whose goal lies by a project's tile)
    local on = {}
    local free = {}
    for _, c in ipairs(alive) do
        local j = nil
        if c.action == "build" and c.tx ~= nil then
            for q, p in ipairs(t.proj) do
                if p.state == 1 and math.abs(p.x - c.tx) <= 3 and math.abs(p.y - c.ty) <= 3 then
                    j = q
                end
            end
        end
        if j ~= nil then
            on[j] = on[j] or {}
            on[j][#on[j] + 1] = c
        else
            free[#free + 1] = c
        end
    end
    -- the next building (every 8 s), the drop site alone first; one it can't pay waits (the drop site always)
    if #t.cit > 0 and (t.plan_t == 0 or now - t.plan_t >= 8000) then
        t.plan_t = now
        local going = 0
        for _, p in ipairs(t.proj) do
            if p.state == 1 then
                going = going + 1
            end
        end
        -- THE PARTY: the arrival's tower, the site's first tower, the drop site, the rest (upstream's ord[])
        local ord, no, tower1, arrive_open = nil, 0, nil, false
        if t.party then
            ord, no = {}, 0
            for j, p in ipairs(t.proj) do
                if p.kind == TK_ARRIVE then
                    no = no + 1
                    ord[no] = j
                    if p.state < 2 then
                        arrive_open = true
                    end
                end
            end
            for j, p in ipairs(t.proj) do
                if tower1 == nil and p.kind == TK_TOWER then
                    tower1 = j
                    no = no + 1
                    ord[no] = j
                end
            end
            for j, p in ipairs(t.proj) do
                if p.kind ~= TK_ARRIVE and j ~= tower1 then
                    no = no + 1
                    ord[no] = j
                end
            end
        end
        for oi = 1, (t.party and no or #t.proj) do
            local j = t.party and ord[oi] or oi
            local p = t.proj[j]
            if going >= 2 then
                break
            end
            if p.state == 0 then
                if t.party and p.kind ~= TK_ARRIVE and arrive_open then
                    break   -- the arrival's tower alone first
                end
                if t.party and p.kind ~= TK_ARRIVE and not t.site_ok then
                    -- then the site, once it is looked at and nobody is there (its own eyes; upstream's
                    -- intel_looked_ago has no API here, so a party member within TN_PARTY_LOOKED or TN_SITE_WAIT)
                    local looked = false
                    for _, c in ipairs(alive) do
                        if d2(c.x, c.y, t.x, t.y) <= TN_PARTY_LOOKED * TN_PARTY_LOOKED then
                            looked = true
                        end
                    end
                    t.site_ok = raiders_near(t.x, t.y, 14) == 0 and (looked or now - t.t >= TN_SITE_WAIT)
                    if not t.site_ok then
                        break
                    end
                    t.site_t = now > 0 and now or 1
                    say("site_free at=%d,%d tower=%s citizens=%d escort=%d", t.x, t.y, tostring(tower1 ~= nil),
                        #t.cit, #t.esc)
                end
                if p.kind ~= TK_DROP and not drop_ok and t.proj[1].state == 0
                        and not (t.party and (p.kind == TK_ARRIVE or j == tower1)) then
                    break
                end
                local ty = kind_type(view, p.kind, p.want)
                if ty == nil and t.party and p.kind == TK_TOWER and t.proj[1].state == 0 then
                    -- THE PARTY: a tower it can't pay yet doesn't hold up the drop site (expand.c: 5-7 minutes lost)
                    goto continue
                end
                if ty == nil then
                    -- a fort's tower can't be dropped for its price (towns.c: TN_FORTS' TK_TOWER waits)
                    if p.kind ~= TK_DROP and not (p.kind == TK_TOWER and (has(S.towns, 128) or t.claim)) then
                        p.waits = p.waits + 1
                        if p.waits > 30 then
                            p.state = 3
                            say("dropped kind=%s town=%d,%d why=unpaid_4min", K_NAME[p.kind], t.x, t.y)
                        end
                    end
                    break
                end
                local cx, cy = t.x, t.y
                if p.kind == TK_ARRIVE then
                    cx, cy = t.arrive_x, t.arrive_y
                end
                if p.kind == TK_PROD and not t.forward and t.proj[1].state ~= 0 then
                    cx, cy = t.proj[1].x, t.proj[1].y
                end
                if p.kind == TK_PROD and t.forward then   -- behind the towers
                    local ux, uy = unit_vec(t.x, t.y, t.tx, t.ty)
                    if ux ~= nil then
                        cx, cy = t.x - round_div(4 * ux, 1000), t.y - round_div(4 * uy, 1000)
                    end
                end
                if p.kind == TK_TOWER then
                    local d0x, d0y = t.x, t.y
                    if not t.forward and t.proj[1].state ~= 0 then
                        d0x, d0y = t.proj[1].x, t.proj[1].y
                    end
                    local nth = 0
                    for q = 1, j - 1 do
                        if t.proj[q].kind == TK_TOWER then
                            nth = nth + 1
                        end
                    end
                    cx, cy = tower_spot(t, d0x, d0y, nth)
                    -- [towns.c 128 FORT / a claim] the first four towers on its square's corners (sf_corner)
                    if (has(S.towns, 128) or t.claim) and not t.forward and t.proj[1].state ~= 0 then
                        local f = M.town_fort_set(t)
                        if f ~= nil and nth < 4 then
                            cx, cy = sf_corner(f, nth)
                        end
                    end
                end
                local ax, ay = tn_spot(view, ty, cx, cy)
                -- the builders: all its free citizens for the drop site, else 3 (4 at a forward base) of them; THE
                -- PARTY: all of them on its arrival tower, and on anything while its drop site is not laid
                local builders = {}
                local most = (p.kind == TK_DROP or (t.party and (p.kind == TK_ARRIVE or t.proj[1].state == 0)))
                        and 64 or (t.forward and 4 or 3)
                for _, c in ipairs(free) do
                    if #builders < most and c.inside == nil then
                        builders[#builders + 1] = c.id
                    end
                end
                if ax == nil or #builders == 0 then
                    if p.kind ~= TK_DROP then
                        p.waits = p.waits + 1
                        if p.waits > 30 then
                            p.state = 3
                        end
                    end
                    break
                end
                local code, reason, n, id = ai.build(builders, ty, ax, ay)
                if code ~= "ok" or id == nil then
                    if p.kind ~= TK_DROP then
                        p.waits = p.waits + 1
                        if p.waits > 30 then
                            p.state = 3
                        end
                    end
                    break
                end
                p.id, p.type, p.x, p.y, p.state, p.tries, p.laid_t = id, ty, ax, ay, 1, p.tries + 1, now
                mem.laid = (mem.laid or 0) + 1
                say("laid kind=%s type=%s at=%d,%d town=%d,%d builders=%d", K_NAME[p.kind], ty, ax, ay, t.x, t.y, #builders)
                going = going + 1
                local rest = {}
                for _, c in ipairs(free) do
                    local used = false
                    for _, b in ipairs(builders) do
                        if b == c.id then
                            used = true
                        end
                    end
                    if not used then
                        rest[#rest + 1] = c
                    end
                end
                free = rest
                on[j] = {}
                for _, b in ipairs(builders) do
                    on[j][#on[j] + 1] = {id = b}
                end
                if p.kind == TK_DROP then
                    break
                end
            end
            ::continue::
        end
    end
    -- builders: all on the drop site again it stands, then 3 on each other going up; the rest gather by the town
    for j, p in ipairs(t.proj) do
        if p.state == 1 then
            local want
            if p.kind == TK_DROP then
                want = drop_ok and 3 or 64
            elseif t.party and t.proj[1].state == 0 then
                want = 64   -- THE PARTY: everything on what goes up before the drop site
            else
                want = t.forward and 4 or 3
            end
            local have = on[j] ~= nil and #on[j] or 0
            local send = {}
            local rest = {}
            for _, c in ipairs(free) do
                if have + #send < want and c.inside == nil and (c.action ~= "gather" or not drop_ok or p.kind == TK_PROD) then
                    send[#send + 1] = c.id
                else
                    rest[#rest + 1] = c
                end
            end
            if #send > 0 then
                ai.repair(send, p.id)
                mem.orders = (mem.orders or 0) + 1
            end
            free = rest
        end
    end
    local function walk_to(c, x, y)
        if d2(c.x, c.y, x, y) > 64 and not (c.tx ~= nil and d2(c.tx, c.ty, x, y) <= 16) then
            ai.move(c.id, x, y)
            mem.sent = (mem.sent or 0) + 1
        end
    end
    local mines, mine_k = nil, 0
    -- THE PARTY: while the site is not found free they wait where they arrive; one of them on as the eyes at the site
    -- when the arrival tower stands and there is no escort
    local arr_up = true
    for _, p in ipairs(t.proj) do
        if p.kind == TK_ARRIVE and p.state < 2 then
            arr_up = false
        end
    end
    local eyes = nil
    if t.party and t.arrive_x >= 0 and not t.site_ok and arr_up and #t.esc == 0 and #free > 0 then
        eyes = free[1]
    end
    for _, c in ipairs(free) do
        if t.forward then   -- to the base while nothing is laid; once it stands the game's again
            if t.state == 1 and not any then
                walk_to(c, t.x, t.y)
            end
        elseif not drop_ok then   -- no drop site yet and nothing to build: to the town
            if t.proj[1].state == 0 then
                if t.party and t.arrive_x >= 0 and not t.site_ok and c ~= eyes then
                    walk_to(c, t.arrive_x, t.arrive_y)
                else
                    walk_to(c, t.x, t.y)
                end
            end
        elseif not t.mine[c.id] or c.action == "idle" then
            -- the town's mines: the free mines within 14 tiles of its middle, nearest first (one list a pass, the
            -- citizens spread over it); none - back to the game
            if mines == nil then
                mines = {}
                for _, kind in ipairs(MINERALS) do
                    local ids = ai.resources{kind = kind, near = {t.x, t.y, 14}, has_room = true, limit = 4}
                    local mc = ai.get(ids, {"x", "y", "amount"})
                    for k = 1, #ids do
                        if (mc.amount[k] or 0) > 0 then
                            mines[#mines + 1] = {id = ids[k], d = d2(mc.x[k], mc.y[k], t.x, t.y)}
                        end
                    end
                end
                table.sort(mines, function(a, b)
                    if a.d ~= b.d then
                        return a.d < b.d
                    end
                    return a.id < b.id
                end)
            end
            local best = nil
            if #mines > 0 then
                best = mines[mine_k % #mines + 1].id
                mine_k = mine_k + 1
            end
            if best ~= nil then
                ai.gather(c.id, best)
                t.mine[c.id] = true
                mem.assigned = (mem.assigned or 0) + 1
            elseif c.action == "idle" then
                ai.release(c.id)
                t.mine[c.id] = nil
                local keep = {}
                for _, id in ipairs(t.cit) do
                    if id ~= c.id then
                        keep[#keep + 1] = id
                    end
                end
                t.cit = keep
            end
        end
    end
end

-- its biggest group of land soldiers out in the field (an 8-tile cell 32+ tiles from the base), pulled back towards
-- the base out of the enemy's reach (tn_army_spot): the spot, the group's middle as the front, the size
local function army_spot(view)
    local bx, by = view.town_x, view.town_y
    local ids = ai.units{category = "soldier"}
    local cols = ai.get(ids, {"x", "y", "inside"})
    local cells = {}
    for k = 1, #ids do
        local x, y = cols.x[k], cols.y[k]
        if x ~= nil and cols.inside[k] == nil and d2(x, y, bx, by) >= 32 * 32 and ai.reach(bx, by, x, y) then
            local key = (x // 8) * 1000 + y // 8
            local c = cells[key] or {n = 0, sx = 0, sy = 0}
            c.n, c.sx, c.sy = c.n + 1, c.sx + x, c.sy + y
            cells[key] = c
        end
    end
    local best = nil
    for _, key in ipairs(ai.keys(cells)) do
        local c = cells[key]
        if best == nil or c.n > best.n then
            best = c
        end
    end
    if best == nil or best.n < 8 then
        return nil
    end
    local mx, my = best.sx // best.n, best.sy // best.n
    local len = dist(mx, my, bx, by)
    for d = 0, len - 32 do
        local qx, qy = mx + (bx - mx) * d // math.max(len, 1), my + (by - my) * d // math.max(len, 1)
        local tile = ai.tile(qx, qy)
        if tile ~= nil and (tile.continent or 0) ~= 0 and ai.reach(bx, by, qx, qy) and not stage_danger(qx, qy) then
            return qx, qy, mx, my, best.n
        end
    end
    return nil
end

-- SPREAD's pace: citizens to spare (towns_citizens idle or beyond their resource's target) and twice a Town Center's
-- price in stock (tn_surplus)
local function surplus(view, budget)
    local idle = view.idle
    local target = budget.target or {}
    for _, r in ipairs(V.resources) do
        idle = idle + math.max((view.gatherers[r] or 0) - (target[r] or 0), 0)
    end
    if idle < S.towns_citizens then
        return false
    end
    local tc = cost_of(view, "b_town_center")
    for _, r in ipairs(V.resources) do
        if view.stock[r] < 2 * tc[r] then
            return false
        end
    end
    return true
end

-- FORWARD PRODUCTION (towns.c 4 FORWARD): army_plan's next production building goes up in the standing town nearest an
-- enemy building it knows, when that town is 15+ tiles nearer to it than its base is. One at a time, at most 5 a town;
-- the town's own citizens build it (3, or the nearest free ones).
local function prod_town(towns, bx, by, foes)
    local best, bd, bbase = nil, nil, nil
    for _, t in ipairs(towns) do
        if t.state == 2 and not t.forward then
            local np = 0
            for _, p in ipairs(t.proj) do
                if p.kind == TK_PROD and p.state ~= 3 then
                    np = np + 1
                end
            end
            if np < 5 and #t.proj < TN_PROJ then
                for _, f in ipairs(foes) do
                    local d = d2(t.x, t.y, f[1], f[2])
                    if bd == nil or d < bd then
                        best, bd, bbase = t, d, d2(bx, by, f[1], f[2])
                    end
                end
            end
        end
    end
    if best == nil or isqrt(bd) + 15 > isqrt(bbase) then
        return nil
    end
    return best, isqrt(bd), isqrt(bbase)
end

local function towns_production(mem, memory, view, w, now)
    if not has(S.towns, 4) or w == nil or #w.foe == 0 then
        return
    end
    for _, t in ipairs(mem.towns) do
        for _, p in ipairs(t.proj) do
            if p.kind == TK_PROD and p.state < 2 then
                return   -- one at a time
            end
        end
    end
    local t, dt, db = prod_town(mem.towns, view.town_x, view.town_y, w.foe)
    if t == nil then
        return
    end
    local ty = prod_type(memory)
    t.proj[#t.proj + 1] = {kind = TK_PROD, want = ty, state = 0, tries = 0, waits = 0, id = 0, x = 0, y = 0, type = ""}
    t.state = 2
    if #t.cit < 3 then
        take_cits(mem, view, t, 3)
    end
    mem.prods = (mem.prods or 0) + 1
    say("production %s for the town at=%d,%d dist=%d base=%d", ty, t.x, t.y, dt, db)
end

-- SPREAD's SCOUT (towns.c 32, with 16): land of the home continent it has never looked at, no nearer to the enemy than its
-- front (the base and its drop sites' nearest enemy building) and outside the enemy defences it knows; the cell
-- nearest its towns is scouted by the fastest idle soldier at home. One at a time, a new one after 90 s; back home at
-- once when an enemy soldier comes within TN_SCOUT_SIGHT or a known defence covers it.
local TN_SCOUT_CELL = 8
local TN_SCOUT_SIGHT = 12

local function scout_target(map, base, own, foe, look, danger)
    local front = nil
    if #foe > 0 then
        front = isqrt(nearest(foe, base[1], base[2]))
        for _, o in ipairs(own) do
            local d = isqrt(nearest(foe, o[1], o[2]))
            if d < front then
                front = d
            end
        end
    end
    local best, bx, by = nil, 0, 0
    for y = TN_SCOUT_CELL // 2, map.height - 1, TN_SCOUT_CELL do
        for x = TN_SCOUT_CELL // 2, map.width - 1, TN_SCOUT_CELL do
            if look(x, y) and not danger(x, y) then
                local df = #foe > 0 and isqrt(nearest(foe, x, y)) or 0x7fffffff
                if front == nil or df >= front then
                    local d = d2(base[1], base[2], x, y)
                    for _, o in ipairs(own) do
                        local q = d2(o[1], o[2], x, y)
                        if q < d then
                            d = q
                        end
                    end
                    if best == nil or d < best then
                        best, bx, by = d, x, y
                    end
                end
            end
        end
    end
    if best == nil then
        return nil
    end
    return bx, by, isqrt(best)
end

local function tn_scout(mem, view, w, hc, now)
    if not (has(S.towns, 16) and has(S.towns, 32)) then
        return
    end
    if mem.scout ~= nil and mem.scout.id ~= nil then
        local u = ai.unit(mem.scout.id)
        if u ~= nil and now - (mem.scout.t or 0) < 90000 then
            return
        end
    end
    local map = ai.map()
    local function look(x, y)
        local t = ai.tile(x, y)
        return t ~= nil and t.explored ~= true and (t.continent or 0) == hc
    end
    local x, y, d = scout_target(map, {view.town_x, view.town_y}, w.own, w.foe, look, function(qx, qy)
        return ai.danger(qx, qy) ~= 0
    end)
    if x == nil then
        return
    end
    local ids = ai.units{category = "soldier", near = {view.town_x, view.town_y, 40}, limit = 32}
    local cols = ai.get(ids, {"x", "y", "inside", "speed", "action"})
    local best, fast = nil, 0
    for k = 1, #ids do
        if cols.x[k] ~= nil and cols.inside[k] == nil and cols.action[k] == "idle"
                and (cols.speed[k] or 0) > fast then
            best, fast = ids[k], cols.speed[k]
        end
    end
    if best == nil then
        return
    end
    ai.move({best}, x, y, {forced = true})
    mem.scout = {id = best, t = now, x = x, y = y}
    mem.scouts = (mem.scouts or 0) + 1
    say("scout to=%d,%d dist=%d", x, y, d)
end

local function tn_scout_watch(mem, view, now)
    local s = mem.scout
    if s == nil or s.id == nil then
        return
    end
    local u = ai.unit(s.id)
    if u == nil then
        mem.scout = nil
        return
    end
    local seen = ai.danger(u.x, u.y) ~= 0
            or #ai.seen{enemy = true, armed = true, category = "soldier", near = {u.x, u.y, TN_SCOUT_SIGHT}, limit = 1} > 0
    if seen then
        ai.move({s.id}, view.town_x, view.town_y, {forced = true})
        mem.scout = nil
        mem.scouts_back = (mem.scouts_back or 0) + 1
        say("scout back at=%d,%d", u.x, u.y)
    end
end

-- SPREAD's GROWTH (towns.c 64, with 16): every 30 s, with wood and stone beyond what the budget holds back by
-- TN_GROW_WOOD / TN_GROW_STONE, one more project at the standing town with the fewest built and nothing going up:
-- towers up to 6, then a Hospital, a Temple, a University, then production (army_plan's pick, else Barracks) up to 3.
local TN_GROW_WOOD = 400
local TN_GROW_STONE = 200
local TN_GROW_TOWERS = 6
local TN_GROW_PROD = 3

local function grow_town(towns)
    local best, fewest = nil, nil
    for _, t in ipairs(towns) do
        if t.state == 2 and not t.forward and #t.proj < TN_PROJ then
            local busy, n = false, 0
            for _, p in ipairs(t.proj) do
                busy = busy or p.state < 2
                if p.state == 2 then
                    n = n + 1
                end
            end
            if not busy and (fewest == nil or n < fewest) then
                best, fewest = t, n
            end
        end
    end
    return best, fewest
end

local function grow_project(t, view, memory)
    local towers, prods = 0, 0
    local has_h, has_t, has_u = false, false, false
    for _, p in ipairs(t.proj) do
        if p.state ~= 3 then
            if p.kind == TK_TOWER then
                towers = towers + 1
            elseif p.kind == TK_PROD then
                if p.want == "b_hospital" then
                    has_h = true
                elseif p.want == "b_temple" then
                    has_t = true
                elseif p.want == "b_university" then
                    has_u = true
                else
                    prods = prods + 1
                end
            end
        end
    end
    if towers < TN_GROW_TOWERS then
        return TK_TOWER, nil
    end
    if not has_h and V.cost(view, "b_hospital") ~= nil then
        return TK_PROD, "b_hospital"
    end
    if not has_t and V.cost(view, "b_temple") ~= nil then
        return TK_PROD, "b_temple"
    end
    if not has_u and V.cost(view, "b_university") ~= nil then
        return TK_PROD, "b_university"
    end
    if prods < TN_GROW_PROD then
        return TK_PROD, prod_type(memory)
    end
    return nil
end

local function towns_grow(mem, memory, view, now)
    if not (has(S.towns, 16) and has(S.towns, 64)) then
        return
    end
    if mem.grow_t ~= nil and now - mem.grow_t < 30000 then
        return
    end
    if (view.stock.wood or 0) < TN_GROW_WOOD or (view.stock.stone or 0) < TN_GROW_STONE then
        return
    end
    local t = grow_town(mem.towns)
    if t == nil then
        return
    end
    local kind, want = grow_project(t, view, memory)
    if kind == nil then
        return
    end
    mem.grow_t = now > 0 and now or 1
    t.proj[#t.proj + 1] = {kind = kind, want = want, state = 0, tries = 0, waits = 0, id = 0, x = 0, y = 0, type = ""}
    if #t.cit < 3 then
        take_cits(mem, view, t, 3)
    end
    mem.grown = (mem.grown or 0) + 1
    say("grow %s at=%d,%d towns=%d", want or "tower", t.x, t.y, #mem.towns)
end

local function tn_plan(mem, memory, view, budget, hc, now)
    local n, going, nf, fgoing = 0, 0, 0, 0
    for _, t in ipairs(mem.towns) do
        if t.forward then
            nf = nf + (t.state ~= 0 and 1 or 0)
            fgoing = fgoing + (t.state == 1 and 1 or 0)
        else
            n = n + (t.state ~= 0 and 1 or 0)
            going = going + (t.state == 1 and 1 or 0)
        end
    end
    local why = nil
    if view.epoch < FARM_EPOCH then
        why = "before_copper"
    elseif view.citizens < 20 then
        why = "fewer_than_20_workers"
    elseif view.threat_strength > 0 then
        why = "enemies_in_base"
    end
    local w = nil
    if why == nil then
        w = world(mem, view)
        local done = false
        local out, mine, theirs = outmatched(view)
        if has(S.towns, 8) then   -- a forward base where the army gathers, under its cover
            local tc = tower_class(view)
            local rich = tc ~= nil and can_pay(view, tc)
            local cx, cy, fx, fy, army = nil, nil, nil, nil, 0
            local am = memory.army or {}
            local force = require("lib.groups").role(memory, "force")
            if (am.stage_x or -1) >= 0 and force ~= nil and am.out then
                local cols = ai.get(force.units, {"x", "y"})
                local at = 0
                for k = 1, #force.units do
                    if cols.x[k] ~= nil and d2(cols.x[k], cols.y[k], am.stage_x, am.stage_y) <= 12 * 12 then
                        at = at + 1
                    end
                end
                if at >= 8 then
                    cx, cy, fx, fy, army = am.stage_x, am.stage_y, force.x or am.stage_x, force.y or am.stage_y, at
                end
            end
            if army < 8 then
                cx, cy, fx, fy, army = army_spot(view)
                army = army or 0
            end
            local clear = true
            if army > 0 then
                clear = d2(cx, cy, view.town_x, view.town_y) >= 32 * 32 and not within(w.own, cx, cy, 32)
                for _, t in ipairs(mem.towns) do
                    if t.state ~= 0 and t.forward and d2(cx, cy, t.x, t.y) < 32 * 32 then
                        clear = false
                    end
                end
            end
            if fgoing > 0 then
                why = "forward_base_going_up"
            elseif nf >= 2 then
                why = "two_forward_bases"
            elseif army < 8 then
                why = "no_group_of_8_in_the_field"
            elseif not clear then
                why = "army_within_32_of_a_town"
            elseif mine * 10 < theirs * 8 then
                why = "army_under_0.8"
            elseif not rich then
                why = "saving_for_forward_base"
                if (mem.fsave or 0) == 0 or now - mem.fsave > 240000 then
                    mem.fsave = now   -- 3 minutes of saving, then a minute's pause
                end
            else
                mem.plans = (mem.plans or 0) + 1
                mem.fsave = 0
                tn_found(mem, memory, view, cx, cy, 0, w, now, true, fx, fy)
                done, why = true, nil
            end
            if why ~= nil and why ~= "saving_for_forward_base" then
                mem.fsave = 0
            end
        end
        if not done and has(S.towns, 1) then
            why = nil
            local spread = has(S.towns, 16)
            local most = (spread and view.citizens >= 2 * TN_SPREAD_BUILDING) and view.citizens // TN_SPREAD_BUILDING or 1
            local care = S.towns_care and 1 or 0
            if has(care, 4) and most > 2 then
                most = 2
            end
            if going >= most then
                why = "town_going_up"
            elseif has(care, 4) and (mem.lost_t or 0) ~= 0 and now - mem.lost_t < TN_CARE_PAUSE then
                why = "town_lost_recently"
            elseif not spread and n >= S.towns_max then
                why = "towns_max"
            elseif spread and view.citizens < TN_SPREAD_WORKERS * (n + 2) then
                why = "too_few_workers"
            elseif spread and not surplus(view, budget) then
                why = "no_surplus"
            elseif out then
                why = "army_outmatched"
            end
            if why == nil then
                local fs = free_slots(view)
                if fs >= 4 and not spread then
                    why = "free_places_at_its_mines"
                else
                    local c, nm
                    if spread then
                        c, nm = tn_site_spread(mem, view, hc, w, now)
                    else
                        c, nm = tn_site(mem, view, hc, w, now)
                    end
                    if c == nil then
                        why = "nothing_free_to_settle"
                    else
                        mem.plans = (mem.plans or 0) + 1
                        tn_found(mem, memory, view, c.x, c.y, nm or 0, w, now, false)
                    end
                end
            end
        end
    end
    if why ~= nil and why ~= mem.why and now - (mem.why_t or 0) >= 60000 then
        mem.why, mem.why_t = why, now
        say("no_new_town why=%s towns=%d going=%d", why, n + nf, going + fgoing)
    elseif why == nil then
        mem.why = nil
    end
    towns_production(mem, memory, view, w, now)
    towns_grow(mem, memory, view, now)
    if w ~= nil then
        tn_scout(mem, view, w, hc, now)
    end
end

-- the resources the towns wait for (towns_reserve), into the economy's reserve: a town's first drop site (a Town
-- Center for 90 s, then a Settlement, 3 minutes at most), its next tower once the drop site is laid, a forward
-- base's two towers and Hospital while it saves
local function towns_reserve(mem, view, now, reserve)
    if (mem.fsave or 0) ~= 0 and now - mem.fsave < 180000 then
        local tc = tower_class(view) or "b_guard_tower_middle"
        local tw, ho = cost_of(view, tc), cost_of(view, "b_hospital")
        for _, r in ipairs(V.resources) do
            reserve[r] = reserve[r] + 2 * tw[r] + ho[r]
        end
    end
    for _, t in ipairs(mem.towns) do
        if t.state == 1 and not t.forward then
            local first = t.proj[1]
            -- THE PARTY: its first drop site's clock runs from the site found free
            local since = t.party and (t.site_ok and t.site_t or now) or t.t
            if first.state == 0 and first.tries == 0 and now - since <= 180000 then
                if t.party then   -- ... the arrival's tower while it isn't laid, and the site's
                    local n = 1
                    for _, p in ipairs(t.proj) do
                        if p.kind == TK_ARRIVE and p.state == 0 then
                            n = n + 1
                        end
                    end
                    local c = cost_of(view, tower_class(view) or "b_guard_tower_middle")
                    for _, r in ipairs(V.resources) do
                        reserve[r] = reserve[r] + n * c[r]
                    end
                end
                local ty = (now - t.t < 90000 and not has(S.towns, 2) and V.cost(view, "b_town_center") ~= nil) and "b_town_center" or "b_settlement"
                local c = cost_of(view, ty)
                for _, r in ipairs(V.resources) do
                    reserve[r] = reserve[r] + c[r]
                end
            elseif first.state ~= 0 then
                local pending = false
                for j = 2, #t.proj do
                    if t.proj[j].state == 0 then
                        pending = true
                    end
                end
                if pending then
                    local c = cost_of(view, tower_class(view) or "b_guard_tower_middle")
                    for _, r in ipairs(V.resources) do
                        reserve[r] = reserve[r] + c[r]
                    end
                end
            end
        end
    end
end

-- ---------------------------------------------------------------------------------------------------------------
-- EXPANSION TO OTHER ISLANDS (expand.c)

local function ex_bits()
    return S.expand_islands or 0
end

local function ex_guard()
    return (has(ex_bits(), 128) and S.expand_guard < 4) and 4 or S.expand_guard
end

local function ex_losses()
    return has(ex_bits(), SF_LOSSES) and 2 or 3
end

-- the land continents and what the player knows of them (ex_scan): the explored mines, its own buildings, citizens
-- and soldiers, the allies' buildings seen, the enemy buildings, defences and towns it knows. Keyed by land id
local function ex_scan(mem, view)
    local x = mem.ex
    x.land = x.land or {}   -- the land of a building or a mine, by id (they do not move)
    local map = ai.map()
    local far = map.width + map.height
    local bx, by = view.town_x, view.town_y
    local conts = {}
    local function cont_of(id)
        local c = conts[id]
        if c == nil then
            c = {id = id, mn = 0, msx = 0, msy = 0, x = -1, y = -1, bld = 0, cit = 0, sold = 0, ally = 0, eseen = 0, etow = 0, etown = 0}
            conts[id] = c
        end
        return c
    end
    local function land_of(id, ux, uy)
        local l = x.land[id]
        if l == nil then
            l = land_near(ux, uy)
            if l ~= 0 then
                x.land[id] = l
            end
        end
        return l
    end
    for _, kind in ipairs(MINERALS) do
        local ids = ai.resources{kind = kind, near = {bx, by, far}}
        local cols = ai.get(ids, {"x", "y", "amount"})
        for k = 1, #ids do
            if (cols.amount[k] or 0) > 0 then
                local l = land_of(ids[k], cols.x[k], cols.y[k])
                if l ~= 0 then
                    local c = cont_of(l)
                    c.mn, c.msx, c.msy = c.mn + 1, c.msx + cols.x[k], c.msy + cols.y[k]
                    c.x, c.y = cols.x[k], cols.y[k]
                end
            end
        end
    end
    local ids = ai.units{category = "building"}
    local cols = ai.get(ids, {"x", "y", "type"})
    for k = 1, #ids do
        if cols.x[k] ~= nil and cols.type[k] ~= nil and not cols.type[k]:find("wall", 1, true) then
            local l = land_of(ids[k], cols.x[k], cols.y[k])
            if l ~= 0 then
                cont_of(l).bld = cont_of(l).bld + 1
            end
        end
    end
    x.cls = x.cls or {}
    for _, m in ipairs(ai.memory{buildings = true}) do
        local l = land_of(m.id, m.x, m.y)
        if l ~= 0 then
            local c = cont_of(l)
            c.eseen = c.eseen + 1
            if x.cls[m.type] == nil then
                local cls = ai.class(m.type)
                x.cls[m.type] = (cls ~= nil and (cls.attack or 0) > 0) and 1 or 0
            end
            c.etow = c.etow + x.cls[m.type]
            if TOWN_TYPES[m.type] then
                c.etown = c.etown + 1
            end
        end
    end
    ids = ai.seen{enemy = false, category = "building"}
    cols = ai.get(ids, {"x", "y"})
    for k = 1, #ids do
        if cols.x[k] ~= nil then
            local l = land_of(ids[k], cols.x[k], cols.y[k])
            if l ~= 0 then
                cont_of(l).ally = cont_of(l).ally + 1
            end
        end
    end
    return conts
end

-- the free island for a new outpost (ex_pick); nil and why
local function ex_pick(mem, view, conts, hc, now)
    local x = mem.ex
    local bits = ex_bits()
    local best, bs, any = nil, nil, false
    local bx, by = view.town_x, view.town_y
    x.scouted = x.scouted or {}
    for _, id in ipairs(ai.keys(conts)) do
        local c = conts[id]
        -- an island with 2+ mines it has explored; or one with a mine seen and land it has not looked at yet, which
        -- the ferry's transport scouts first (phase 4; upstream knew every mine from the zones and scouted the
        -- islands it had hardly looked at)
        local known = c.mn >= 2 or (c.mn >= 1 and not x.scouted[id] and c.x >= 0 and ai.unexplored(c.x, c.y, {land = id, grid = 4}) ~= nil)
        local skip = id == hc or not known or (has(bits, 32) and c.bld > 0)
        if not skip then
            any = true
            local gone = false
            for _, g in ipairs(x.gone) do
                if g.cont == id and (g.lost >= ex_losses() or now < g.again) then
                    gone = true
                end
            end
            if not (c.etown > 0 or (c.ally > 0 and not has(bits, 4)) or c.etow > 0 or c.eseen > 3 or gone) then
                local mx, my = c.msx // c.mn, c.msy // c.mn
                if raiders_known(mx, my, 20) <= ex_guard() then
                    local sx = ai.shore(mx, my, {land = id, max = 25})
                    if sx ~= nil then
                        local d = dist(mx, my, bx, by)
                        if has(bits, 32) then   -- MORE: concentrated - the nearest of what it holds
                            for _, h in ipairs(x.held) do
                                d = math.min(d, dist(mx, my, h.x, h.y))
                            end
                        end
                        local sc = 40 * c.mn - d - 60 * c.eseen
                        if bs == nil or sc > bs or (sc == bs and id < best) then
                            best, bs = id, sc
                        end
                    end
                end
            end
        end
    end
    local why = (not any) and "no_other_island_with_2_mines" or (best == nil and "every_island_held_defended_or_lost") or nil
    return best, why
end

local function ex_mark_lost(mem, cont, now)
    local x = mem.ex
    for _, g in ipairs(x.gone) do
        if g.cont == cont then
            g.lost = g.lost + 1
            g.again = now + (has(ex_bits(), 256) and 900000 or 480000)
            return g.lost
        end
    end
    if #x.gone >= 8 then
        return 0
    end
    x.gone[#x.gone + 1] = {cont = cont, lost = 1, again = now + (has(ex_bits(), 256) and 900000 or 480000)}
    return 1
end

-- the ferry's end: the passengers still at home are free again, a transport with someone aboard unloads at the land
-- nearest to it
local function ex_ferry_end(mem, view, now, why)
    local x = mem.ex
    local ship = x.ship ~= 0 and ai.unit(x.ship) or nil
    local home = {}
    for _, id in ipairs(x.pass) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil then
            home[#home + 1] = id
        end
    end
    if #home > 0 then
        ai.release(home)
    end
    if ship ~= nil and (ship.cargo or 0) > 0 then
        local land = x.fphase == 3 and x.cont or x.hc
        local tx, ty = ai.shore(ship.x, ship.y, {sea = x.sea, land = land, max = 30})
        if tx == nil then
            tx, ty = ai.shore(ship.x, ship.y, {sea = x.sea, land = x.hc, max = 40})
        end
        if tx ~= nil and not CV.lifeboat(x.ship) then
            ai.unload(x.ship, tx, ty)
        end
    end
    if ship ~= nil then
        ai.release(x.ship)
    end
    if why ~= nil then
        say("ferry_end why=%s island=%d", why, x.cont)
    end
    x.guard_only = false
    x.held_trip, x.hwant = false, 0
    x.fphase, x.pass, x.ship = 0, {}, 0
end

-- the sea on the way (ex_sea_risk, simplified): the enemy warships it knows near the way against its own warships,
-- in percent of the strength
local function ex_sea_risk(mem, view)
    local x = mem.ex
    local mx, my = (x.home_wx + x.unload_wx) // 2, (x.home_wy + x.unload_wy) // 2
    local r = dist(x.home_wx, x.home_wy, x.unload_wx, x.unload_wy) // 2 + 20
    local theirs = 0
    for _, m in ipairs(ai.memory{near = {mx, my, r}, since = view.time - 600000}) do
        if not m.building then
            local c = ai.class(m.type)
            if c ~= nil and (c.attack or 0) > 0 then
                local t = ai.tile(m.x, m.y)
                if t ~= nil and (t.sea or 0) ~= 0 then
                    theirs = theirs + m.hp * c.attack
                end
            end
        end
    end
    local own = ai.strength(ai.units{category = "ship", armed = true})
    return theirs * 100 // (theirs + own + 1)
end

-- phase 1: a transport (its own, idle and empty, the last trip's first, else trained), then the passengers
local function ex_ferry_ship(mem, memory, view, order, budget, now)
    local x = mem.ex
    local bits = ex_bits()
    local landing = memory.navy ~= nil and memory.navy.landing or nil
    local best, bd = nil, nil
    for _, tr in ipairs(N.transports()) do
        local taken = false
        if landing ~= nil then
            for _, id in ipairs(landing.ships or {}) do
                if id == tr.id then
                    taken = true
                end
            end
        end
        if not taken and tr.cargo == 0 then
            local t = ai.tile(tr.x, tr.y)
            local sea = t ~= nil and t.sea or 0
            if sea == 0 then
                local _, _, s2 = ai.shore(tr.x, tr.y, {sea = x.sea, max = 3})
                sea = s2 or 0
            end
            if sea == x.sea then
                local d = d2(tr.x, tr.y, x.home_wx, x.home_wy)
                if tr.id == x.last then
                    d = -1
                end
                if bd == nil or d < bd then
                    best, bd = tr, d
                end
            end
        end
    end
    if best == nil then
        local wait = has(bits, 8) and 720000 or 360000
        if now - x.fsince >= wait and ((x.ftrained_t or 0) == 0 or now - x.ftrained_t >= 120000) then
            ex_ferry_end(mem, view, now, "no_transport")
            x.next_try = now + 600000
            if not x.ever_ashore then
                x.active = false
            end
            return
        end
        if now >= (x.ftrain_t or 0) then
            x.ftrain_t = now + 30000
            local tr = nil
            for _, c in ipairs(view.costs) do
                if not c.building and c.producer == "b_dock" then
                    local cls = ai.class(c.type)
                    if cls ~= nil and (cls.transport or 0) > 0 and (tr == nil or c.type > tr.type) then
                        tr = c
                    end
                end
            end
            if tr ~= nil and tr.requested + tr.in_production == 0 then
                order({verb = "train", type = tr.type, n = 1})
                x.trained = (x.trained or 0) + 1
                x.ftrained_t = now
                say("transport ordered type=%s island=%d", tr.type, x.cont)
            end
        end
        return
    end
    x.ship = best.id
    x.scouted = x.scouted or {}
    if not x.scouted[x.cont] and not x.held_trip then   -- an island it has hardly looked at: scouted first, empty (a
                                                        -- front guard's boat never scouts: it carries soldiers)
        local conts = ex_scan(mem, view)
        local c = conts[x.cont]
        if c == nil or c.mn < 2 or ai.unexplored(x.mines_x, x.mines_y, {land = x.cont, grid = 4}) ~= nil then
            local risk = ex_sea_risk(mem, view)
            if risk > 40 then   -- as the ferry's crossing
                say("wont_scout island=%d risk=%d", x.cont, risk)
                x.ship, x.fphase, x.active, x.next_try = 0, 0, false, now + 180000
                return
            end
            ai.take(x.ship)
            x.fphase, x.fsince, x.scout_at, x.scout_skips, x.sg_t = 4, now, 0, {}, 0
            x.scouts = (x.scouts or 0) + 1
            ai.move(x.ship, x.unload_wx, x.unload_wy, {forced = true})
            say("scouts island=%d mines_known=%d ship=%d to=%d,%d", x.cont, c ~= nil and c.mn or 0, x.ship, x.unload_wx, x.unload_wy)
            return
        end
    end
    -- the passengers: citizens nearest the home shore (within 35 tiles; builders last, the idle first with FOLLOW),
    -- soldiers at home (the free ones)
    local set = taken_set(mem)
    local cap = best.cap
    local guard = x.guard_trip and math.max(ex_guard() - x.nsold, 0) or 0
    if x.held_trip then   -- FRONT GUARDS: a held island's guard wanted, less those standing there (ex_guard_want)
        guard = x.guard_trip and math.max((x.hwant or 0) - x.nsold, 0) or 0
    elseif has(bits, 256) then
        guard = x.guard_trip and math.max(ex_guard_want(x, now) - x.nsold, 0) or 0
    end
    guard = math.min(guard, cap)
    local cits = x.guard_only and 0 or (x.ever_ashore and cap - guard or S.expand_citizens)
    cits = math.min(cits, cap - guard, S.expand_citizens + 4)
    if x.ever_ashore then
        cits = math.min(cits, x.slots - x.ncit)
    end
    local cand = {}
    local ids = ai.units{category = "citizen", held = "engine", near = {x.home_x, x.home_y, 35}, limit = 48}
    local cols = ai.get(ids, {"x", "y", "action", "inside"})
    for k = 1, #ids do
        if cols.x[k] ~= nil and cols.inside[k] == nil and not set[ids[k]] and ai.reach(x.home_x, x.home_y, cols.x[k], cols.y[k]) then
            local d = d2(cols.x[k], cols.y[k], x.home_x, x.home_y)
            if cols.action[k] == "build" then
                d = d + 400
            end
            if cols.action[k] == "idle" and has(bits, 128) then
                d = d - 2600
            end
            cand[#cand + 1] = {id = ids[k], d = d}
        end
    end
    table.sort(cand, function(a, b)
        if a.d ~= b.d then
            return a.d < b.d
        end
        return a.id < b.id
    end)
    x.pass = {}
    for k = 1, math.min(cits, #cand) do
        x.pass[#x.pass + 1] = cand[k].id
    end
    local nc = #x.pass
    if guard > 0 then
        local sids = ai.units{category = "soldier", held = "engine", near = {x.home_x, x.home_y, 60}, limit = 24}
        local sc = ai.get(sids, {"x", "y", "inside", "action"})
        local n = 0
        for k = 1, #sids do
            if n < guard and sc.x[k] ~= nil and sc.inside[k] == nil and sc.action[k] ~= "attack"
                    and ai.reach(x.home_x, x.home_y, sc.x[k], sc.y[k]) then
                x.pass[#x.pass + 1] = sids[k]
                n = n + 1
                if #x.guard < 8 then
                    x.guard[#x.guard + 1] = sids[k]   -- the outpost's own guard from now on
                end
            end
        end
        -- the free ones first, then the force's (armies.c ar_take: soldiers at home, never those out on a push)
        local force = require("lib.groups").role(memory, "force")
        local am = memory.army or {}
        if n < guard and force ~= nil and not am.out then
            local fc = ai.get(force.units, {"x", "y", "inside"})
            local cand = {}
            for k, id in ipairs(force.units) do
                if fc.x[k] ~= nil and fc.inside[k] == nil and ai.reach(x.home_x, x.home_y, fc.x[k], fc.y[k]) then
                    cand[#cand + 1] = {id = id, d = d2(fc.x[k], fc.y[k], x.home_x, x.home_y)}
                end
            end
            table.sort(cand, function(a, b)
                if a.d ~= b.d then
                    return a.d < b.d
                end
                return a.id < b.id
            end)
            local taken = {}
            for k = 1, math.min(guard - n, #cand) do
                x.pass[#x.pass + 1] = cand[k].id
                if #x.guard < 8 then
                    x.guard[#x.guard + 1] = cand[k].id
                end
                taken[cand[k].id] = true
            end
            local keep = {}
            for _, id in ipairs(force.units) do
                if not taken[id] then
                    keep[#keep + 1] = id
                end
            end
            force.units = keep
        end
    end
    if (x.guard_only and #x.pass == 0) or (not x.guard_only and nc < 3) then
        ex_ferry_end(mem, view, now, x.guard_only and "no_soldiers_near_shore" or "fewer_than_3_citizens_near_shore")
        x.next_try = now + 120000
        if not x.ever_ashore then
            x.active = false
        end
        return
    end
    ai.take(x.pass)
    ai.take(x.ship)
    x.fphase, x.fsince, x.freissue, x.load_t = 2, now, 0, 0
    say("boarding citizens=%d soldiers=%d at=%d,%d island=%d mines=%d,%d unload=%d,%d ship=%d", nc, #x.pass - nc, x.home_x, x.home_y,
        x.cont, x.mines_x, x.mines_y, x.unload_x, x.unload_y, x.ship)
end

-- phase 4: the empty transport looks at the island (ex_ferry_scout): an enemy town, defence or 4+ known buildings -
-- that island never again; looked at - back to the home shore for the passengers (phase 1 again); 4 minutes: given
-- up. Upstream waits 10 s at the shore by the mines (it knew the mines from the zones); here the transport sails
-- along the island's shore from one unexplored grid point to the next (ai.unexplored) until none is left
local function ex_ferry_scout(mem, view, now)
    local x = mem.ex
    x.scouted = x.scouted or {}
    local ship = ai.unit(x.ship)
    local function home(why, again, looked)
        ai.move(x.ship, x.home_wx, x.home_wy, {forced = true})
        if looked then
            x.scouted[x.cont] = true
        end
        say("scouting_end island=%d why=%s", x.cont, why)
        x.fphase, x.pass, x.ship, x.active, x.next_try = 0, {}, 0, false, now + again
        ai.release(ship.id)
    end
    if now - (x.scan4_t or 0) >= 10000 then
        x.scan4_t = now
        local conts = ex_scan(mem, view)
        local c = conts[x.cont]
        if c ~= nil and (c.etown > 0 or c.etow > 0 or c.eseen > 3) then
            while ex_mark_lost(mem, x.cont, now) < 3 and #x.gone < 8 do
            end
            x.scout_bad = (x.scout_bad or 0) + 1
            home(c.etown > 0 and "enemy_town" or c.etow > 0 and "enemy_defences" or "enemy_buildings", 30000, true)
            return
        end
        x.scout_mn = c ~= nil and c.mn or 0
    end
    local gx, gy = ai.unexplored(x.mines_x, x.mines_y, {land = x.cont, grid = 4, skip = x.scout_skips})
    -- and upstream's look: 10 s at the shore water by the mines (it sees the shore and what stands by it)
    if d2(ship.x, ship.y, x.unload_wx, x.unload_wy) <= 36 then
        if x.scout_at == 0 then
            x.scout_at = now
        end
    elseif gx == nil then
        x.scout_at = 0
        if now - (x.sg_t or 0) >= 20000 then
            x.sg_t = now
            ai.move(x.ship, x.unload_wx, x.unload_wy, {forced = true})
        end
        return
    end
    if gx == nil and (x.scout_at == 0 or now - x.scout_at < 10000) then
        return
    end
    if gx == nil then   -- looked at: the passengers next, when the island is worth it
        x.scouted[x.cont] = true
        if (x.scout_mn or 0) < 2 then
            home("fewer_than_2_mines", 30000, true)
            return
        end
        ai.move(x.ship, x.home_wx, x.home_wy, {forced = true})
        x.fphase, x.fsince = 1, now
        say("scouted island=%d mines=%d - the passengers next", x.cont, x.scout_mn)
        return
    end
    if now - x.fsince >= 240000 then
        home("not_looked_at_in_4min", 180000, true)
        return
    end
    -- the next shore point: the goal reached (or 30 s on it) is skipped
    local reached = x.sg_t ~= 0 and (d2(ship.x, ship.y, x.sg_x, x.sg_y) <= 36 or now - x.sg_t >= 30000)
    if x.sg_t == 0 or reached then
        if reached and #x.scout_skips < 32 then
            x.scout_skips[#x.scout_skips + 1] = {x.sg_gx, x.sg_gy}
            gx, gy = ai.unexplored(x.mines_x, x.mines_y, {land = x.cont, grid = 4, skip = x.scout_skips})
            if gx == nil then
                return
            end
        end
        local sx, sy = ai.shore(gx, gy, {sea = x.sea, land = x.cont, max = 12})
        local wx, wy = nil, nil
        if sx ~= nil then
            wx, wy = water_by(sx, sy, x.sea)
        end
        if wx == nil then   -- no shore of its sea by that point: skipped
            if #x.scout_skips < 32 then
                x.scout_skips[#x.scout_skips + 1] = {gx, gy}
            end
            return
        end
        x.sg_x, x.sg_y, x.sg_gx, x.sg_gy, x.sg_t = wx, wy, gx, gy, now
        ai.move(x.ship, wx, wy, {forced = true})
    end
end

-- phase 2: to the home shore, aboard, then off
local function ex_ferry_board(mem, view, now)
    local x = mem.ex
    local ship = ai.unit(x.ship)
    local cols = ai.get(x.pass, {"x", "y", "inside", "category", "tx", "ty"})
    local pass, aboard, cits = {}, 0, 0
    for k, id in ipairs(x.pass) do
        if cols.category[k] ~= nil then
            pass[#pass + 1] = id
            if cols.inside[k] ~= nil then
                aboard = aboard + 1
                if cols.category[k] == "citizen" then
                    cits = cits + 1
                end
            end
        end
    end
    local there = d2(ship.x, ship.y, x.home_wx, x.home_wy) <= 49
    if not there and x.load_t == 0 and now - (x.ship_t or 0) >= 20000 then
        x.ship_t = now
        ai.move(x.ship, x.home_wx, x.home_wy, {forced = true})
    end
    local all = aboard == #pass and #pass > 0
    if all or (x.load_t ~= 0 and now - x.load_t >= 90000 and aboard * 10 >= #pass * 7)
            or (now - x.fsince >= 240000 and (cits >= 3 or (x.guard_only and aboard > 0))) then
        if cits < 3 and not x.guard_only then
            x.pass = pass
            ex_ferry_end(mem, view, now, "boarding_failed")
            x.next_try = now + 300000
            if not x.ever_ashore then
                x.active = false
            end
            return
        end
        local risk = ex_sea_risk(mem, view)
        if risk > 40 then   -- the sea held: unloaded at home at once
            x.pass = pass
            ex_ferry_end(mem, view, now, string.format("sea_held risk=%d", risk))
            x.next_try = now + 180000
            if not x.ever_ashore then
                x.active = false
            end
            return
        end
        local left, keep = {}, {}
        for k, id in ipairs(x.pass) do
            if cols.category[k] ~= nil then
                if cols.inside[k] ~= nil then
                    keep[#keep + 1] = id
                else
                    left[#left + 1] = id
                end
            end
        end
        if #left > 0 then
            ai.release(left)   -- those left at home are free again
        end
        x.pass = keep
        if not CV.lifeboat(x.ship) then
            ai.unload(x.ship, x.unload_x, x.unload_y)
        end
        x.fphase, x.fsince, x.unload_t = 3, now, now
        x.sails = (x.sails or 0) + 1
        say("sails aboard=%d citizens=%d to=%d,%d island=%d", aboard, cits, x.unload_x, x.unload_y, x.cont)
        return
    end
    x.pass = pass
    if now - x.fsince >= 300000 then
        ex_ferry_end(mem, view, now, "boarding_failed_5min")
        x.next_try = now + 300000
        if not x.ever_ashore then
            x.active = false
        end
        return
    end
    -- the passengers to the shore first; the transport there and 3 in 4 near, or 2 minutes: the load (again every
    -- 20 s for those not aboard)
    local close, walk = 0, {}
    cols = ai.get(x.pass, {"x", "y", "inside", "tx", "ty"})   -- the live passengers' columns
    for k = 1, #x.pass do
        if cols.inside[k] ~= nil or (cols.x[k] ~= nil and d2(cols.x[k], cols.y[k], x.home_x, x.home_y) <= 64) then
            close = close + 1
        elseif cols.x[k] ~= nil and x.load_t == 0 and not (cols.tx[k] ~= nil and d2(cols.tx[k], cols.ty[k], x.home_x, x.home_y) <= 16) then
            walk[#walk + 1] = x.pass[k]
        end
    end
    if #walk > 0 then
        ai.move(walk, x.home_x, x.home_y)
    end
    if x.load_t == 0 and not ((there and close * 4 >= #x.pass * 3) or now - x.fsince >= 120000) then
        return
    end
    if x.freissue ~= 0 and now - x.freissue < 20000 then
        return
    end
    x.freissue = now
    if x.load_t == 0 then
        x.load_t = now
    end
    local list = {}
    for k = 1, #x.pass do
        if cols.inside[k] == nil and cols.x[k] ~= nil then
            list[#list + 1] = x.pass[k]
        end
    end
    if #list > 0 then
        ai.load(list, x.ship)
        x.orders = (x.orders or 0) + 1
    end
end

-- phase 3: at sea - unloaded again where it stopped with someone aboard; all ashore: the transport back, the ferry
-- ends
local function ex_ferry_sail(mem, view, now)
    local x = mem.ex
    local ship = ai.unit(x.ship)
    if (ship.cargo or 0) <= 0 then
        local ashore = 0
        for _, id in ipairs(x.pass) do
            local u = ai.unit(id)
            if u ~= nil and u.inside == nil then
                ashore = ashore + 1
            end
        end
        x.ashore = (x.ashore or 0) + 1
        x.ever_ashore = true
        x.empty_t = 0
        if #x.proj > 0 and (x.base_t or 0) == 0 then
            x.base_t = now
        end
        ai.move(x.ship, x.home_wx, x.home_wy, {forced = true})
        ai.release(x.ship)
        x.last = x.ship
        x.fphase, x.pass, x.ship, x.trip_t, x.guard_only = 0, {}, 0, now, false
        x.held_trip, x.hwant = false, 0
        x.plan_t = now   -- the first building 8 s on: a foundation whose builders are still landing is cancelled
        say("ashore island=%d landed=%d", x.cont, ashore)
        return
    end
    if now - x.fsince >= 360000 then
        ex_ferry_end(mem, view, now, "no_landing_in_6min")
        x.next_try = now + 300000
        if not x.ever_ashore then
            x.active = false
        end
        return
    end
    if ship.action == "unload" or now - (x.unload_t or 0) < 2000 then
        return
    end
    local tx, ty = x.unload_x, x.unload_y
    if d2(ship.x, ship.y, x.unload_x, x.unload_y) <= 144 then   -- off the island: the nearest shore tile with room
        local sx, sy = ai.shore(ship.x, ship.y, {sea = x.sea, land = x.cont, max = 12})
        if sx ~= nil then
            tx, ty = sx, sy
        end
    end
    x.unload_t = now
    x.retries = (x.retries or 0) + 1
    if not CV.lifeboat(x.ship) then
        ai.unload(x.ship, tx, ty)
    end
end

local function xk_type(view, kind)
    if kind == XK_TOWER then
        local tc = tower_class(view)
        return tc ~= nil and can_pay(view, tc) and tc or nil
    end
    if kind == XK_BARRACKS then
        return can_pay(view, "b_barracks") and "b_barracks" or nil
    end
    return can_pay(view, "b_settlement") and "b_settlement" or nil   -- a Settlement (a Town Center first took the stone of the towers)
end

local function ex_spot(x, type, cx, cy)
    local sx, sy = ai.find_site(type, cx, cy, {min = 1, max = 12, safe = true})
    if sx == nil then
        sx, sy = ai.find_site(type, cx, cy, {min = 1, max = 12})
    end
    if sx ~= nil and ai.reach(x.mines_x, x.mines_y, sx, sy) then
        return sx, sy
    end
    return nil
end

-- the free mine of the island nearest to p
local function ex_free_mine(x, px, py)
    local best, bd = nil, nil
    for _, kind in ipairs(MINERALS) do
        local ids = ai.resources{kind = kind, near = {px, py, 30}, has_room = true, limit = 4}
        local cols = ai.get(ids, {"x", "y", "amount"})
        for k = 1, #ids do
            if (cols.amount[k] or 0) > 0 and ai.reach(x.mines_x, x.mines_y, cols.x[k], cols.y[k]) then
                local d = d2(cols.x[k], cols.y[k], px, py)
                if bd == nil or d < bd then
                    best, bd = ids[k], d
                end
            end
        end
    end
    return best
end

-- the soldiers it wants on the island (ex_guard_want): the base guard; with FORT a third of the citizens, 8 once an
-- enemy was seen there within 5 minutes, at most EX_GARRISON
local function ex_guard_want(x, now)
    local g = ex_guard()
    if not has(ex_bits(), 256) then
        return g
    end
    if (x.ncit or 0) // 3 > g then
        g = x.ncit // 3
    end
    if (x.foe_t or 0) ~= 0 and now - x.foe_t < 300000 and g < 8 then
        g = 8
    end
    return math.min(g, SF_GARRISON)
end

-- FORT: its square round the free mine nearest the drop site; the side towards the drop site stays open for the
-- citizens (ex_fort_set, defence.c sf_corner/sf_walls)
local function ex_fort_set(x, mx, my, now)
    if x.fort_set then
        return
    end
    local id = ex_free_mine(x, mx, my)
    local mine = id ~= nil and ai.unit(id) or nil
    local fx, fy = mx, my
    if mine ~= nil then
        local cls = ai.class(mine.type)
        local sz = cls ~= nil and cls.size or 1
        local half = (sz > 1 and sz < 8) and sz // 2 or 0
        fx, fy = mine.x + half, mine.y + half
    end
    local gx, gy = mx - fx, my - fy
    local open
    if math.abs(gx) >= math.abs(gy) then
        open = gx < 0 and 0 or 1
    else
        open = gy < 0 and 2 or 3
    end
    x.fort = {x = fx, y = fy, open = open, tries = 0}
    x.fort_set = true
    say("fort_planned island=%d at=%d,%d open=%d drop=%d,%d", x.cont, fx, fy, open, mx, my)
end

local function sf_corner(f, k)
    return f.x + ((k == 1 or k == 2) and SF_R or -SF_R), f.y + (k >= 2 and SF_R or -SF_R)
end

-- FORT's walls (sf_walls): a run between the corner towers on the three sides away from the open one, as far as the
-- stock and the room go (the wall manager's place tests stand in: land, can_place, no wall)
local function ex_fort_walls(view, x)
    local f = x.fort
    if f == nil or f.tries >= 12 then
        return
    end
    local wtype = wall_class(view)
    if wtype == nil then
        return
    end
    local cost = cost_of(view, wtype)
    local most = 12
    for _, r in ipairs(V.resources) do
        local have = (view.stock[r] or 0) - (r == "stone" and 100 or 0)
        local c = cost[r] or 0
        if c > 0 then
            local n = have // c
            if n < most then
                most = n
            end
        end
    end
    if most < 1 then
        return
    end
    local builders = ai.units{category = "citizen", near = {f.x, f.y, 30}, limit = 16}
    if #builders == 0 then
        return
    end
    for sd = 0, 3 do
        if sd ~= f.open then
            local ax, ay = sf_corner(f, SF_SIDES[sd + 1][1])
            local bx, by = sf_corner(f, SF_SIDES[sd + 1][2])
            local dx = bx > ax and 1 or (bx < ax and -1 or 0)
            local dy = by > ay and 1 or (by < ay and -1 or 0)
            local len = math.max(math.abs(bx - ax), math.abs(by - ay))
            local rs, best_s, best_l = nil, nil, 0
            for j = 2, len - 2 do
                local px, py = ax + dx * j, ay + dy * j
                local t = ai.tile(px, py)
                local free = t ~= nil and (t.continent or 0) ~= 0 and ai.can_place(wtype, px, py)
                if free then
                    if rs == nil then
                        rs = j
                    end
                elseif rs ~= nil then
                    if j - rs > best_l then
                        best_l, best_s = j - rs, rs
                    end
                    rs = nil
                end
            end
            if rs ~= nil and len - 1 - rs > best_l then
                best_l, best_s = len - 1 - rs, rs
            end
            if best_l >= 1 then
                local n = math.min(best_l, most)
                local sx, sy = ax + dx * best_s, ay + dy * best_s
                local ex, ey = ax + dx * (best_s + n - 1), ay + dy * (best_s + n - 1)
                local code = ai.wall(builders, wtype, sx, sy, ex, ey)
                if code == "ok" then
                    f.tries = f.tries + 1
                    x.walls = (x.walls or 0) + 1
                    say("fort_wall %s type=%s from=%d,%d to=%d,%d side=%d", x.wall_label or ("island=" .. tostring(x.cont)),
                        wtype, sx, sy, ex, ey, sd)
                    return
                elseif code == "busy" then
                    return
                end
            end
        end
    end
end

-- towns.c 128 FORT: a resource town or a claim built as a fort - the square round the mine nearest its drop site (the
-- side towards the drop site stays open for its citizens; sf_corner), the walls once two towers stand (sf_walls), and
-- for 128 FORT the garrison of land soldiers (tn_garrison_run)
function M.town_fort_set(t)
    if t.fort ~= nil then
        return t.fort
    end
    local dx, dy = t.x, t.y
    if t.proj[1] ~= nil and t.proj[1].state ~= 0 then
        dx, dy = t.proj[1].x, t.proj[1].y
    end
    local hc = land_near(t.x, t.y)
    local best, bd = nil, nil
    for _, kind in ipairs(MINERALS) do
        for _, id in ipairs(ai.resources{kind = kind, near = {dx, dy, 16}, limit = 16}) do
            local u = ai.unit(id)
            if u ~= nil and (u.amount or 0) > 0 then
                local d = d2(dx, dy, u.x, u.y)
                local tile = ai.tile(u.x, u.y)
                if (hc == nil or hc == 0 or (tile ~= nil and (tile.continent or 0) == hc))
                        and (bd == nil or d < bd) then
                    best, bd = u, d
                end
            end
        end
    end
    local fx, fy = dx, dy
    if best ~= nil then
        local cls = ai.class(best.type)
        local sz = cls ~= nil and cls.size or 1
        local half = (sz > 1 and sz < 8) and sz // 2 or 0
        fx, fy = best.x + half, best.y + half
    end
    local gx, gy = dx - fx, dy - fy
    local open
    if math.abs(gx) >= math.abs(gy) then
        open = gx < 0 and 0 or 1
    else
        open = gy < 0 and 2 or 3
    end
    t.fort = {x = fx, y = fy, open = open, tries = 0}
    say("town_fort at=%d,%d mine=%s open=%d drop=%d,%d claim=%s", t.x, t.y, tostring(best ~= nil), open, dx, dy,
        tostring(t.claim == true))
    return t.fort
end

-- its walls (tn_fort_walls): once two of its towers stand, no enemy within 12, every 20 s, through sf_walls
function M.town_fort_walls(view, t, now)
    local f = t.fort
    if f == nil or f.tries >= 12 or ((t.fwall_t or 0) ~= 0 and now - t.fwall_t < 20000) or raiders_near(t.x, t.y, 12) > 0 then
        return
    end
    local up = 0
    for _, p in ipairs(t.proj) do
        if p.kind == TK_TOWER and p.state == 2 then
            up = up + 1
        end
    end
    if up < 2 then
        return
    end
    t.fwall_t = now > 0 and now or 1
    ex_fort_walls(view, {fort = f, wall_label = string.format("town=%d,%d", t.x, t.y)})
end

-- the garrison back to the game (tn_gar_release), and its held soldiers with it when the town is gone
function M.town_fort_release(t)
    if t.gar ~= nil and #t.gar > 0 then
        ai.release(t.gar)
    end
    t.gar = {}
end

-- FORT's garrison (tn_garrison_run): a third of its citizens, at least 3, 8 once an enemy was seen within 5 minutes,
-- 12 at most; land soldiers of its own land, not fighting, not another town's, a quarter of the land army in garrisons
-- at most; held (ai.take) and walked back to the town centre while no enemy is near
function M.town_garrison_run(mem, memory, view, t, now)
    t.gar = t.gar or {}
    local live = ai.get(t.gar, {"x", "y", "hp"})
    local keep = {}
    for k, id in ipairs(t.gar) do
        if live.x[k] ~= nil and (live.hp[k] or 0) > 0 then
            keep[#keep + 1] = id
        end
    end
    t.gar = keep
    local foe = raiders_near(t.x, t.y, 15) > 0
    if foe then
        t.foe_t = now > 0 and now or 1
    end
    local want = math.max(3, #t.cit // 3)
    if (t.foe_t or 0) ~= 0 and now - t.foe_t < 300000 then
        want = math.max(want, 8)
    end
    if want > SF_GARRISON then
        want = SF_GARRISON
    end
    if #t.gar < want and ((t.gar_t or 0) == 0 or now - t.gar_t >= 20000) and (view.threat_strength or 0) <= 0 then
        t.gar_t = now > 0 and now or 1
        local hc = land_near(t.x, t.y)
        local held, kept = {}, 0
        for _, o in ipairs(mem.towns) do
            if o.state ~= 0 and o.gar ~= nil then
                for _, id in ipairs(o.gar) do
                    held[id] = true
                    kept = kept + 1
                end
            end
        end
        local ids = ai.units{category = "soldier", near = {t.x, t.y, 300}, limit = 64}
        local cols = ai.get(ids, {"x", "y", "inside", "action", "held"})
        local det, cand, all = det_units(memory), {}, 0
        for k, id in ipairs(ids) do
            if cols.x[k] ~= nil and cols.inside[k] == nil then
                local tile = ai.tile(cols.x[k], cols.y[k])
                if tile ~= nil and (hc == nil or hc == 0 or (tile.continent or 0) == hc) then
                    all = all + 1
                    if cols.action[k] ~= "attack" and not held[id] and not det[id] then
                        cand[#cand + 1] = {id = id, d = d2(cols.x[k], cols.y[k], t.x, t.y),
                                           held = cols.held[k] ~= "engine"}
                    end
                end
            end
        end
        table.sort(cand, function(a, b)
            if a.held ~= b.held then
                return not a.held
            end
            if a.d ~= b.d then
                return a.d < b.d
            end
            return a.id < b.id
        end)
        local take = want - #t.gar
        local share = all // 4 - kept
        if take > share then
            take = share
        end
        local took, from_force = {}, {}
        for k = 1, math.min(take, #cand) do
            t.gar[#t.gar + 1] = cand[k].id
            took[#took + 1] = cand[k].id
            if cand[k].held then
                from_force[cand[k].id] = true
            end
        end
        if #took > 0 then
            if next(from_force) ~= nil then   -- the force gives them up (army.lua's list)
                local force = require("lib.groups").role(memory, "force")
                local am = memory.army or {}
                if force ~= nil and not am.out then
                    local rest = {}
                    for _, id in ipairs(force.units) do
                        if not from_force[id] then
                            rest[#rest + 1] = id
                        end
                    end
                    force.units = rest
                end
            end
            ai.take(took)
            mem.guards = (mem.guards or 0) + #took
            say("garrison town=%d,%d soldiers=%d want=%d", t.x, t.y, #t.gar, want)
        end
    end
    if foe then
        return   -- they fight what comes; walked back once it's over
    end
    for _, id in ipairs(t.gar) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil and u.action ~= "move" and d2(u.x, u.y, t.x, t.y) > 8 * 8 then
            ai.move(id, t.x, t.y)
            mem.orders = (mem.orders or 0) + 1
        end
    end
end

-- SEA CONTROL as the AI knows it (sea_held): no enemy warship seen in its own waters (40 tiles of its dock) within
-- 5 minutes, and its warships at least the enemy's it saw within 10 minutes
local function sea_held(view, now)
    local _, dock = N.dock_sea()
    local n, foe = 0, 0
    for _, m in ipairs(ai.memory{since = now - 600000}) do
        if not m.building then
            local c = ai.class(m.type)
            if c ~= nil and (c.attack or 0) > 0 then
                local t = ai.tile(m.x, m.y)
                if t ~= nil and (t.sea or 0) ~= 0 then
                    n = n + 1
                    if dock ~= nil and now - m.seen <= 300000 and d2(m.x, m.y, dock.x, dock.y) <= 40 * 40 then
                        foe = foe + 1
                    end
                end
            end
        end
    end
    local own = #ai.units{category = "ship", armed = true}
    return foe == 0 and own >= n, own, n, foe
end

-- FORWARD: the outpost nearer the enemy's known buildings than its home - a barracks and two more towers there,
-- while it holds the sea (once)
local function ex_forward(mem, view, now)
    local x = mem.ex
    if x.fwd_added then
        return
    end
    if not x.forward then
        local dh, dp = nil, nil
        for _, m in ipairs(ai.memory{buildings = true}) do
            local a, b = d2(m.x, m.y, view.town_x, view.town_y), d2(m.x, m.y, x.mines_x, x.mines_y)
            dh = (dh == nil or a < dh) and a or dh
            dp = (dp == nil or b < dp) and b or dp
        end
        if dp == nil or dp >= dh then
            return
        end
        x.forward = true
        x.forwards = (x.forwards or 0) + 1
        say("forward_outpost island=%d dist=%d home=%d", x.cont, isqrt(dp), isqrt(dh))
    end
    local held, own, n, inw = sea_held(view, now)
    if not held then
        if (x.sea_no or 0) == 0 or now - x.sea_no >= 300000 then
            x.sea_no = now
            say("forward_waits why=sea_not_held own=%d theirs=%d in_waters=%d", own, n, inw)
        end
        return
    end
    for _, k in ipairs({XK_BARRACKS, XK_TOWER, XK_TOWER}) do
        if #x.proj < EX_PROJ and not (k == XK_BARRACKS and has(ex_bits(), 2)) then
            x.proj[#x.proj + 1] = {kind = k, state = 0, tries = 0, waits = 0, id = 0, x = 0, y = 0, type = ""}
        end
    end
    x.fwd_added = true
    say("forward_base island=%d own=%d theirs=%d", x.cont, own, n)
end

-- MORE: the outpost holds - its Settlement and towers stand (or were dropped), no enemy there for 3 minutes, its
-- trips made or its slots filled: left to its own gatherers (held_tick), the next island planned
local function ex_holds(mem, view, now)
    local x = mem.ex
    for _, p in ipairs(x.proj) do
        if p.state ~= 2 and p.state ~= 3 then
            return false
        end
    end
    if ((x.foe_t or 0) ~= 0 and now - x.foe_t < 180000) or x.fphase ~= 0 or x.ncit < 3
            or (x.trips < S.expand_trips and x.ncit + 3 <= x.slots) then
        return false
    end
    if #x.held >= 4 then
        return false
    end
    local ax, ay = x.mines_x, x.mines_y
    for _, p in ipairs(x.proj) do
        if p.kind == XK_DROP and p.state == 2 then
            ax, ay = p.x, p.y
        end
    end
    x.held[#x.held + 1] = {cont = x.cont, x = ax, y = ay}
    x.active = false
    x.graduated = (x.graduated or 0) + 1
    x.next_try = now + 60000
    x.guard, x.forward, x.fwd_added = {}, false, false
    say("holds island=%d citizens=%d soldiers=%d laid=%d held=%d", x.cont, x.ncit, x.nsold, #x.proj, #x.held)
    return true
end

-- the own units on an island near a point: citizens, soldiers (held ones first), buildings, the enemy seen within 14
local function ex_isle(x, mx, my, take_soldiers)
    local e = {c = {}, s = {}, nb = 0, foe = 0, fu = nil, fd = nil}
    local guard = {}   -- the outpost's own soldiers (never a landing's: lib.groups holds those)
    for _, id in ipairs(x.guard) do
        guard[id] = true
    end
    local ids = ai.units{category = "citizen", near = {mx, my, 40}}
    local cols = ai.get(ids, {"x", "y", "action", "inside", "tx", "ty", "held"})
    for k = 1, #ids do
        if cols.x[k] ~= nil and cols.inside[k] == nil and ai.reach(mx, my, cols.x[k], cols.y[k]) then
            e.c[#e.c + 1] = {id = ids[k], x = cols.x[k], y = cols.y[k], action = cols.action[k], tx = cols.tx[k], ty = cols.ty[k], held = cols.held[k]}
        end
    end
    ids = ai.units{category = "soldier", near = {mx, my, 40}}
    cols = ai.get(ids, {"x", "y", "action", "inside", "held"})
    local take = {}
    for k = 1, #ids do
        if cols.x[k] ~= nil and cols.inside[k] == nil and ai.reach(mx, my, cols.x[k], cols.y[k]) then
            local own = guard[ids[k]] == true
            if not own and take_soldiers and cols.held[k] == "engine" then
                take[#take + 1] = ids[k]
                own = true
            end
            if own then
                e.s[#e.s + 1] = {id = ids[k], x = cols.x[k], y = cols.y[k], action = cols.action[k]}
            end
        end
    end
    if #take > 0 then
        ai.take(take)
    end
    local live = ai.get(x.guard, {"x"})   -- the dead dropped from the guard's list (those aboard a ferry stay)
    local keep = {}
    for k, id in ipairs(x.guard) do
        if live.x[k] ~= nil then
            keep[#keep + 1] = id
        end
    end
    for _, id in ipairs(take) do
        keep[#keep + 1] = id
    end
    x.guard = keep
    ids = ai.units{category = "building", near = {mx, my, 40}}
    cols = ai.get(ids, {"x", "y"})
    for k = 1, #ids do
        if cols.x[k] ~= nil and ai.reach(mx, my, cols.x[k], cols.y[k]) then
            e.nb = e.nb + 1
        end
    end
    ids = ai.seen{enemy = true, near = {mx, my, 14}}
    cols = ai.get(ids, {"x", "y", "category"})
    for k = 1, #ids do
        local c = cols.category[k]
        if (c == "soldier" or c == "citizen" or c == "hero") and ai.reach(mx, my, cols.x[k], cols.y[k]) then
            e.foe = e.foe + 1
            local d = d2(cols.x[k], cols.y[k], mx, my)
            if e.fd == nil or d < e.fd then
                e.fu, e.fd = ids[k], d
            end
        end
    end
    return e
end

-- THE OUTPOST'S WORK (ex_outpost, every 2 s): the projects, builders, miners and the guard
local function ex_outpost(mem, view, now)
    local x = mem.ex
    local bits = ex_bits()
    local mx, my = x.mines_x, x.mines_y   -- the outpost's middle: its drop site once laid
    for _, p in ipairs(x.proj) do
        if p.kind == XK_DROP and p.state ~= 0 and p.state ~= 3 then
            mx, my = p.x, p.y
        end
    end
    local e = ex_isle(x, mx, my, not has(bits, 64))
    x.ncit, x.nsold = #e.c, #e.s
    if e.foe > 0 then
        x.foe_t = now
    end
    -- lost: nothing of it on the island any more (and no ferry on its way)
    if x.ever_ashore and #e.c == 0 and e.nb == 0 and x.fphase ~= 3 then
        if (x.empty_t or 0) == 0 then
            x.empty_t = now
        end
        if now - x.empty_t >= 20000 then
            local n = ex_mark_lost(mem, x.cont, now)
            x.lost = (x.lost or 0) + 1
            x.active = false
            if x.fphase ~= 0 then
                ex_ferry_end(mem, view, now, nil)
            end
            say("outpost_lost island=%d times=%d given_up=%s", x.cont, n, tostring(n >= ex_losses()))
            if n >= ex_losses() then
                x.given = (x.given or 0) + 1
            end
            x.next_try = now + 60000
        end
        return
    end
    x.empty_t = 0
    if #e.c == 0 and #e.s == 0 then
        return
    end
    -- the projects: going up -> standing or destroyed; standing -> destroyed: laid again (3 times)
    local drop_ok = false
    for _, p in ipairs(x.proj) do
        if p.state == 1 or p.state == 2 then
            local u = ai.unit(p.id)
            if u == nil then
                -- a foundation gone within 10 s was never built (its builders could not reach it: the engine cancels
                -- it): no try spent, 6 such at most
                if p.state == 1 and now - (p.laid_t or 0) < 10000 and (p.vanished or 0) < 6 then
                    p.tries = p.tries - 1
                    p.vanished = (p.vanished or 0) + 1
                end
                local again = p.tries < (has(bits, 256) and 8 or 3)
                say("%s destroyed at=%d,%d island=%d again=%s", XK_NAME[p.kind], p.x, p.y, x.cont, tostring(again))
                p.id, p.state = 0, again and 0 or 3
            elseif p.state == 1 and u.built then
                p.state = 2
                if p.kind == XK_DROP then
                    x.drops = (x.drops or 0) + 1
                end
                x.built = (x.built or 0) + 1
                say("%s finished at=%d,%d island=%d", XK_NAME[p.kind], p.x, p.y, x.cont)
            end
        end
        if p.kind == XK_DROP and p.state == 2 then
            drop_ok = true
        end
    end
    x.drop_ok = drop_ok
    if drop_ok and has(bits, 64) then
        ex_forward(mem, view, now)
    end
    -- FORT's walls: once two corner towers stand, no enemy there, every 20 s
    if has(bits, 256) and x.fort_set and drop_ok and e.foe == 0 and now - (x.wall_t or 0) >= 20000 then
        local up = 0
        for _, p in ipairs(x.proj) do
            if p.kind == XK_TOWER and p.state == 2 then
                up = up + 1
            end
        end
        if up >= 2 then
            x.wall_t = now
            ex_fort_walls(view, x)
        end
    end
    if drop_ok and has(bits, 32) and ex_holds(mem, view, now) then
        return
    end
    do   -- the drop site and the first tower laid: no more reserve for them
        local laid = 0
        for _, p in ipairs(x.proj) do
            if p.state ~= 0 and p.kind ~= XK_BARRACKS then
                laid = laid + 1
            end
        end
        x.res_t = laid >= 2 and 0 or now
    end
    -- the builders on each project
    local on, free = {}, {}
    for _, c in ipairs(e.c) do
        local j = nil
        if c.action == "build" and c.tx ~= nil then
            for q, p in ipairs(x.proj) do
                if p.state == 1 and math.abs(p.x - c.tx) <= 3 and math.abs(p.y - c.ty) <= 3 then
                    j = q
                end
            end
        end
        if j ~= nil then
            on[j] = on[j] or {}
            on[j][#on[j] + 1] = c
        else
            free[#free + 1] = c
        end
    end
    -- the next project (every 8 s): in order, with its spot; one it can't pay waits (the drop site always)
    if #e.c > 0 and ((x.plan_t or 0) == 0 or now - x.plan_t >= 8000) then
        x.plan_t = now
        local going = 0
        for _, p in ipairs(x.proj) do
            if p.state == 1 then
                going = going + 1
            end
        end
        for j, p in ipairs(x.proj) do
            if going >= 2 then
                break
            end
            if p.state == 0 then
                local ty = xk_type(view, p.kind)
                if ty == nil then
                    if p.kind ~= XK_DROP and not has(bits, 256) then
                        p.waits = p.waits + 1
                        if p.waits > 30 then
                            p.state = 3
                            say("dropped kind=%s island=%d why=unpaid_4min", XK_NAME[p.kind], x.cont)
                        end
                    end
                    break
                end
                local cx, cy = x.mines_x, x.mines_y
                if p.kind == XK_TOWER then
                    local nth = 0
                    for q = 1, j - 1 do
                        if x.proj[q].kind == XK_TOWER then
                            nth = nth + 1
                        end
                    end
                    if has(bits, 256) then   -- FORT: its four corners round the mine
                        ex_fort_set(x, mx, my, now)
                        cx, cy = sf_corner(x.fort, nth % 4)
                    elseif nth == 0 then   -- between the mines and the sea (the first), else by the drop site
                        cx, cy = (x.mines_x + x.unload_x) // 2, (x.mines_y + x.unload_y) // 2
                    else
                        cx, cy = mx, my
                    end
                elseif p.kind == XK_BARRACKS then
                    cx, cy = mx, my
                end
                local ax, ay = ex_spot(x, ty, cx, cy)
                local builders = {}
                local most = p.kind == XK_DROP and 64 or 2
                for _, c in ipairs(free) do
                    if #builders < most and c.action ~= "carried" then
                        builders[#builders + 1] = c.id
                    end
                end
                local code, id = nil, nil
                if ax ~= nil and #builders > 0 then
                    local reason, n
                    code, reason, n, id = ai.build(builders, ty, ax, ay)
                end
                if code ~= "ok" or id == nil then
                    if p.kind ~= XK_DROP then
                        p.waits = p.waits + 1
                        if p.waits > 30 then
                            p.state = 3
                        end
                    end
                    break
                end
                p.id, p.type, p.x, p.y, p.state, p.tries, p.laid_t = id, ty, ax, ay, 1, p.tries + 1, now
                say("laid kind=%s type=%s at=%d,%d island=%d citizens=%d soldiers=%d", XK_NAME[p.kind], ty, ax, ay, x.cont, #e.c, #e.s)
                going = going + 1
                local rest = {}
                for _, c in ipairs(free) do
                    local used = false
                    for _, b in ipairs(builders) do
                        if b == c.id then
                            used = true
                        end
                    end
                    if not used then
                        rest[#rest + 1] = c
                    end
                end
                free = rest
                on[j] = {}
                for _, b in ipairs(builders) do
                    on[j][#on[j] + 1] = {id = b}
                end
                if p.kind == XK_DROP then
                    break
                end
            end
        end
    end
    -- builders: 3 on the drop site (all while it is not finished), 2 on another; the rest gather once the drop site
    -- stands
    for j, p in ipairs(x.proj) do
        if p.state == 1 then
            local want = p.kind == XK_DROP and (drop_ok and 3 or 64) or 2
            local have = on[j] ~= nil and #on[j] or 0
            local send, rest = {}, {}
            for _, c in ipairs(free) do
                if have + #send < want and (c.action ~= "gather" or not drop_ok) then
                    send[#send + 1] = c.id
                else
                    rest[#rest + 1] = c
                end
            end
            if #send > 0 then
                ai.repair(send, p.id)
                x.orders = (x.orders or 0) + 1
            end
            free = rest
        end
    end
    local mine = nil
    for _, c in ipairs(free) do
        if drop_ok and c.action ~= "gather" and c.action ~= "build" and c.action ~= "move" then
            if mine == nil then
                mine = ex_free_mine(x, mx, my) or 0   -- one look a pass (the engine spreads the gatherers by room)
            end
            if mine ~= 0 then
                ai.gather(c.id, mine)
                x.assigned = (x.assigned or 0) + 1
            end
        end
    end
    -- the guard: by the drop site, attacking what it sees within 14 tiles
    local idle, fighters = {}, {}
    for _, s in ipairs(e.s) do
        if s.action ~= "attack" then
            if e.fu ~= nil then
                fighters[#fighters + 1] = s.id
            elseif d2(s.x, s.y, mx, my) > 64 and s.action ~= "move" then
                idle[#idle + 1] = s.id
            end
        end
    end
    if #fighters > 0 then
        ai.attack(fighters, e.fu)
        x.orders = (x.orders or 0) + 1
    end
    if #idle > 0 then
        ai.move(idle, mx, my + 2)
        x.orders = (x.orders or 0) + 1
    end
end

-- an enemy town (Town Center, Capitol) seen on the outpost's island - an enemy's home, not a free island
local function ex_enemy_home(mem, view, conts, now)
    local x = mem.ex
    local c = conts[x.cont]
    if c == nil or c.etown == 0 then
        return
    end
    while ex_mark_lost(mem, x.cont, now) < 3 and #x.gone < 8 do
    end
    if x.fphase == 3 then
        x.fphase = 2   -- unloaded at the home shore, not on that island
    end
    if x.fphase ~= 0 then
        ex_ferry_end(mem, view, now, nil)
    end
    x.active = false
    x.given = (x.given or 0) + 1
    x.next_try = now + 60000
    say("enemy_home island=%d", x.cont)
end

-- FOLLOW: why not now (nil: the sea held, the army 1.5 x the enemy's it knows)
local function ex_follow_no(view, now, mine, theirs)
    if not has(ex_bits(), 128) then
        return nil
    end
    if not sea_held(view, now) then
        return "sea_not_held"
    end
    if mine * 2 < theirs * 3 then
        return "army_not_1.5x"
    end
    return nil
end

-- a held island's gatherers (MORE): every 30 s its idle citizens to a free mine there
local function held_tick(mem, view, now)
    local x = mem.ex
    if #x.held == 0 or now - (x.held_t or 0) < 30000 then
        return
    end
    x.held_t = now
    for _, h in ipairs(x.held) do
        local ids = ai.units{category = "citizen", idle = true, near = {h.x, h.y, 30}, limit = 12}
        local cols = ai.get(ids, {"x", "y", "inside"})
        local tmp = {mines_x = h.x, mines_y = h.y}
        for k = 1, #ids do
            if cols.x[k] ~= nil and cols.inside[k] == nil and ai.reach(h.x, h.y, cols.x[k], cols.y[k]) then
                local s = ex_free_mine(tmp, h.x, h.y)
                if s ~= nil then
                    ai.gather(ids[k], s)
                end
            end
        end
    end
end

-- the home shore a ferry boards at (ex_home_shore): near the base, towards the island's unload tile, on the sea and
-- free of the AI's buildings; into x.home_x/y and x.home_wx/y - true when one was found
local function ex_home_shore(x, hc, bx, by, ux, uy, sea)
    local best = nil
    local len = math.max(dist(bx, by, ux, uy), 1)
    local hx, hy, hwx, hwy = nil, nil, nil, nil
    for _, d in ipairs({0, 10, 20, 30}) do
        local px, py = bx + (ux - bx) * d // len, by + (uy - by) * d // len
        local sx, sy = ai.shore(px, py, {sea = sea, land = hc, max = 40})
        if sx ~= nil and d2(sx, sy, bx, by) <= 40 * 40 then
            local wx, wy = water_by(sx, sy, sea)
            if wx ~= nil then
                local sc = dist(sx, sy, bx, by) * 2 + dist(sx, sy, ux, uy)
                if best == nil or sc < best then
                    best, hx, hy, hwx, hwy = sc, sx, sy, wx, wy
                end
            end
        end
    end
    if best == nil then
        return false
    end
    x.home_x, x.home_y, x.home_wx, x.home_wy = hx, hy, hwx, hwy
    return true
end

-- the sea its docks stand on (ex_dock_ocean: its sea)
local function ex_dock_ocean()
    local sea = N.dock_sea()
    return sea or 0
end

-- FRONT GUARDS (ex_front_trip): a boat of soldiers for a held island whose territory is a front and which stands short of
-- its guard by more than a quarter - no new outpost in the making, 2 minutes after the last boat. The outpost's own
-- ferry carries them (guard_only: soldiers only), ex_guard_want then asks x.hwant - x.nsold. 1: under way
local function ex_front_trip(mem, view, hc, bx, by, now)
    local x = mem.ex
    if S.front_guards ~= true or x.active or #x.held == 0
            or ((x.trip_t or 0) ~= 0 and now - x.trip_t < TN_FRONT_T) then
        return 0
    end
    local sea = ex_dock_ocean()
    if sea == 0 then
        return 0
    end
    for _, h in ipairs(x.held) do
        local have, want = T.front_guard(h.x, h.y)
        if have ~= nil and not (have * 4 >= want * 3) then   -- short by more than a quarter (a boat for 1 of 8 sailed twice)
            local ux, uy = ai.shore(h.x, h.y, {sea = sea, land = h.cont, max = 30})
            local uwx, uwy = nil, nil
            if ux ~= nil then
                uwx, uwy = water_by(ux, uy, sea)
            end
            if ux ~= nil and uwx ~= nil and ex_home_shore(x, hc, bx, by, ux, uy, sea) then
                x.cont, x.sea, x.mines_x, x.mines_y = h.cont, sea, h.x, h.y
                x.unload_x, x.unload_y, x.unload_wx, x.unload_wy = ux, uy, uwx, uwy
                x.held_trip, x.hwant, x.nsold, x.ncit = true, want, have, 0
                x.ever_ashore = true   -- no outpost's first landing: not scouted, not called off for a rival seen there
                x.guard_trip, x.guard_only = true, true
                x.fphase, x.fsince, x.ftrain_t = 1, now, 0
                x.fguards = (x.fguards or 0) + 1
                say("front_guard island=%d have=%d want=%d board=%d,%d unload=%d,%d", h.cont, have, want, x.home_x,
                    x.home_y, ux, uy)
                return 1
            end
        end
    end
    return 0
end

-- a new outpost (phase 0, every 30 s) or more citizens for it (ex_plan)
local function ex_plan(mem, memory, view, order, now)
    local x = mem.ex
    local bits = ex_bits()
    local why = nil
    local hc = x.hc
    if x.active then
        -- FORT: a boat of soldiers while the island stands short of its guard (ex_guard_want), 2 minutes apart
        if has(bits, 256) and x.ever_ashore and (x.ncit or 0) > 0 and (x.nsold or 0) < ex_guard_want(x, now)
                and ((x.trip_t or 0) == 0 or now - x.trip_t >= 120000) then
            local out, mine, theirs = outmatched(view)
            if not out and ex_follow_no(view, now, mine, theirs) == nil then
                x.guard_trip, x.guard_only = true, true
                x.fphase, x.fsince, x.ftrain_t = 1, now, 0
                say("soldiers_for_island island=%d there=%d want=%d citizens=%d", x.cont, x.nsold, ex_guard_want(x, now), x.ncit)
                return
            end
        end
        -- more citizens: the drop site stands, slots left, trips left, not into a fight
        if not x.drop_ok or x.trips >= S.expand_trips or ((x.trip_t or 0) ~= 0 and now - x.trip_t < 120000)
                or ((x.foe_t or 0) ~= 0 and now - x.foe_t < 60000) or now - (x.more_t or 0) < 30000 then
            return
        end
        x.more_t = now   -- (the look every 30 s: upstream scans every tick)
        local conts = ex_scan(mem, view)
        x.slots = (conts[x.cont] ~= nil and conts[x.cont].mn or 0) * mine_cap(view)
        local out, mine, theirs = outmatched(view)
        if x.ncit + 3 > x.slots or out or ex_follow_no(view, now, mine, theirs) ~= nil then
            return
        end
        x.guard_trip = x.nsold < ex_guard()
        x.fphase, x.fsince, x.ftrain_t = 1, now, 0
        x.trips = x.trips + 1
        say("more_citizens island=%d there=%d slots=%d soldiers=%d trip=%d", x.cont, x.ncit, x.slots, x.nsold, x.trips)
        return
    end
    if view.town_x < 0 or hc == 0 then
        return
    end
    -- FRONT GUARDS: a held island short of its guard gets its boat before anything else is planned
    if ex_front_trip(mem, view, hc, view.town_x, view.town_y, now) ~= 0 then
        return
    end
    local conts = nil
    if has(bits, 32) then   -- MORE: a held island with nothing of it left is lost
        conts = ex_scan(mem, view)
        local keep = {}
        for _, h in ipairs(x.held) do
            local c = conts[h.cont]
            local cit = #ai.units{category = "citizen", near = {h.x, h.y, 40}, limit = 1}
            if (c ~= nil and c.bld > 0) or cit > 0 then
                keep[#keep + 1] = h
            else
                local n = ex_mark_lost(mem, h.cont, now)
                x.held_lost = (x.held_lost or 0) + 1
                say("held_lost island=%d times=%d", h.cont, n)
            end
        end
        x.held = keep
        if #x.held >= S.expand_max then
            why = "holds_expand_max"
        end
    end
    if why == nil then
        if not S.landing then
            why = "landing_off"
        elseif view.epoch < FARM_EPOCH or now < S.expand_minute * 60000 then
            why = "too_early"
        end
    end
    local mine, theirs = 0, 0
    if why == nil then
        conts = conts or ex_scan(mem, view)
        local h = conts[hc]
        local slots = (h ~= nil and h.mn or 0) * mine_cap(view)
        local miners = view.gatherers.stone + view.gatherers.gold + view.gatherers.iron
        local early = has(bits, 8)
        local out
        out, mine, theirs = outmatched(view)
        if not early and now < 900000 and miners * 2 < slots then
            why = "home_mines_first"
        elseif view.citizens < (early and 20 or 25) then
            why = early and "fewer_than_20_workers" or "fewer_than_25_workers"
        elseif out then
            why = "enemy_army_stronger"
        else
            why = ex_follow_no(view, now, mine, theirs)
        end
    end
    local sea = nil
    if why == nil then
        sea = N.dock_sea()
        if sea == nil then
            why = "no_dock"
        end
    end
    local cont, c, mx, my = nil, nil, 0, 0
    if why == nil then
        cont, why = ex_pick(mem, view, conts, hc, now)
        c = cont ~= nil and conts[cont] or nil
        if why == nil and c == nil then
            why = "no_island"
        end
    end
    local ux, uy, uwx, uwy = nil, nil, nil, nil
    if why == nil then
        mx, my = c.msx // c.mn, c.msy // c.mn
        ux, uy = ai.shore(mx, my, {sea = sea, land = cont, max = 30})
        if ux ~= nil then
            uwx, uwy = water_by(ux, uy, sea)
        end
        if ux == nil or uwx == nil then
            why = "no_shore_of_its_sea_on_island"
        end
    end
    local hx, hy, hwx, hwy = nil, nil, nil, nil
    if why == nil then   -- the home shore: near the base, towards the island
        if not ex_home_shore(x, hc, view.town_x, view.town_y, ux, uy, sea) then
            why = "no_shore_of_its_sea_at_home"
        end
    end
    if why ~= nil then
        if why ~= x.why or (x.log_t or 0) == 0 or now - x.log_t >= 300000 then
            x.log_t = now
            local lands = {}
            for _, id in ipairs(ai.keys(conts or {})) do
                local c = conts[id]
                lands[#lands + 1] = string.format("%d:m%d/b%d/e%d", id, c.mn, c.bld, c.eseen)
            end
            say("none_planned why=%s home=%d lands=%s", why, hc, table.concat(lands, ","))
        end
        x.why = why
        return
    end
    x.why = nil
    x.active, x.cont, x.sea, x.mines_x, x.mines_y = true, cont, sea, mx, my
    x.unload_x, x.unload_y, x.unload_wx, x.unload_wy = ux, uy, uwx, uwy
    x.ever_ashore, x.trips, x.drop_ok, x.empty_t, x.base_t, x.plan_t, x.ncit, x.nsold = false, 1, false, 0, 0, 0, 0, 0
    x.guard, x.forward, x.fwd_added, x.sea_no, x.guard_only, x.foe_t = {}, false, false, 0, false, 0
    x.held_trip, x.hwant = false, 0
    x.fort_set, x.fort, x.wall_t = false, nil, 0
    x.slots = c.mn * mine_cap(view)
    x.proj = {}
    local plan = {XK_DROP, XK_TOWER, XK_TOWER}
    if has(bits, 128) or has(bits, 256) then
        plan = {XK_DROP, XK_TOWER, XK_TOWER, XK_TOWER, XK_TOWER}
    end
    if has(bits, 2) then
        plan[#plan + 1] = XK_BARRACKS
    end
    for _, k in ipairs(plan) do
        x.proj[#x.proj + 1] = {kind = k, state = 0, tries = 0, waits = 0, id = 0, x = 0, y = 0, type = ""}
    end
    x.guard_trip = true
    x.fphase, x.fsince, x.ftrain_t, x.res_t = 1, now, 0, now
    x.plans = (x.plans or 0) + 1
    say("plans_outpost island=%d mines=%d enemy_buildings=%d at=%d,%d unload=%d,%d board=%d,%d", cont, c.mn, c.eseen, mx, my, ux, uy, x.home_x, x.home_y)
end

-- the drop site and a tower an outpost waits for, and its transport (expand_hold): held back from the unit orders
local function expand_hold(mem, view, now, reserve)
    local x = mem.ex
    if x == nil or ex_bits() == 0 then
        return
    end
    -- (upstream holds the transport it waits for as well; here the engine's reserve would refuse the transport's own
    -- train order, so only the drop site and the tower are held)
    if (x.res_t or 0) == 0 or now - x.res_t > 180000 then
        return
    end
    local st, tw = cost_of(view, "b_settlement"), cost_of(view, tower_class(view) or "b_guard_tower_middle")
    for _, r in ipairs(V.resources) do
        reserve[r] = reserve[r] + st[r] + tw[r]
    end
end

local function expand_act(mem, memory, view, order, budget, now)
    local x = mem.ex
    if (x.t or 0) ~= 0 and now - x.t < 2000 then
        return
    end
    x.t = now
    if ex_bits() == 0 then
        if x.fphase ~= 0 then
            ex_ferry_end(mem, view, now, nil)
        end
        x.active = false
        return
    end
    x.hc = land_near(view.town_x, view.town_y)
    if x.fphase >= 2 and ai.unit(x.ship) == nil then
        say("transport_lost phase=%d island=%d", x.fphase, x.cont)
        local left = {}
        for _, id in ipairs(x.pass) do
            if ai.unit(id) ~= nil then
                left[#left + 1] = id
            end
        end
        if #left > 0 then
            ai.release(left)
        end
        x.fphase, x.pass, x.ship = 0, {}, 0
        x.next_try = now + 300000
        if not x.ever_ashore then
            ex_mark_lost(mem, x.cont, now)
            x.active = false
            x.lost = (x.lost or 0) + 1
        end
    end
    if x.active and now - (x.scan_t or 0) >= 30000 then
        x.scan_t = now
        ex_enemy_home(mem, view, ex_scan(mem, view), now)
    end
    if x.fphase == 1 then
        ex_ferry_ship(mem, memory, view, order, budget, now)
    elseif x.fphase == 2 then
        ex_ferry_board(mem, view, now)
    elseif x.fphase == 3 then
        ex_ferry_sail(mem, view, now)
    elseif x.fphase == 4 then
        ex_ferry_scout(mem, view, now)
    end
    if x.active and x.ever_ashore then
        ex_outpost(mem, view, now)
    end
    held_tick(mem, view, now)
    if x.fphase == 0 and now >= (x.next_try or 0) and ((x.plan_t or 0) == 0 or x.active or now - x.plan_t >= 30000) then
        if not x.active then
            x.plan_t = now
        end
        ex_plan(mem, memory, view, order, now)
    end
end

-- the player's own drop sites (a granary counts: food is taken there), with the land each stands on
local function own_drops(view)
    local ids = ai.units{category = "building"}
    local cols = ai.get(ids, {"type", "x", "y"})
    local out = {}
    for k = 1, #ids do
        local t = cols.type[k]
        if t ~= nil and DROP_TYPES[t] and cols.x[k] ~= nil then
            out[#out + 1] = {x = cols.x[k], y = cols.y[k], cont = land_near(cols.x[k], cols.y[k])}
        end
    end
    return out
end

-- a free transport on `sea` (not the ferry's, the outpost's, a landing's or the rescue's own)
local function ship_taken(memory, id)
    local ex = memory.towns ~= nil and memory.towns.ex or nil
    if ex ~= nil and ex.ship == id then
        return true
    end
    local landing = memory.navy ~= nil and memory.navy.landing or nil
    for _, s in ipairs(landing ~= nil and landing.ships or {}) do
        if s == id then
            return true
        end
    end
    local f = memory.ferry
    for _, t in ipairs(f ~= nil and f.trips or {}) do
        if t.ship == id then
            return true
        end
    end
    return false
end

local function on_sea(x, y, sea)
    local t = ai.tile(x, y)
    if t ~= nil and t.sea ~= nil and t.sea == sea then
        return true
    end
    local _, _, s = ai.shore(x, y, {sea = sea, max = 2})
    return s == sea
end

-- a stranded citizen can be fetched: a sea within 4 tiles of it, a free transport on that sea, and a drop site of
-- another land with a shore on it (rs_look's tests)
local function fetchable(px, py, cont, drops, memory)
    local _, _, sea = ai.shore(px, py, {max = 4})
    if sea == nil or sea == 0 then
        return false
    end
    local ship = false
    for _, tr in ipairs(N.transports()) do
        if tr.cargo == 0 and on_sea(tr.x, tr.y, sea) and not ship_taken(memory, tr.id) then
            ship = true
            break
        end
    end
    if not ship then
        return false
    end
    for _, d in ipairs(drops) do
        if d.cont ~= cont then
            local _, _, s = ai.shore(d.x, d.y, {sea = sea, max = 20})
            if s == sea then
                return true
            end
        end
    end
    return false
end

-- CITIZENS THAT CAN STILL WORK (expand.c citizens_useful, for the surrender): a citizen counts when it is aboard or
-- inside something, on a land with a drop site, or able to build one (the wood for a Settlement) - or, stranded on
-- another land, when a transport and a drop site's shore on its sea could fetch it. DEVIATION: the transports' cargo
-- is every unit aboard (the binding has no citizen count), and the sea/drop test is the port's ai.shore.
function M.citizens_useful(view, memory)
    local cu = memory.citizens_useful or {}
    memory.citizens_useful = cu
    local now = view.time
    if cu.t ~= nil and now >= cu.t and now - cu.t < 5000 then
        return cu.n, cu.s
    end
    local drops = own_drops(view)
    local drop_lands = {}
    for _, d in ipairs(drops) do
        if d.cont ~= 0 then
            drop_lands[d.cont] = true
        end
    end
    local settle = cost_of(view, "b_settlement").wood
    local wood = view.stock.wood or 0
    local n, s = 0, 0
    for _, tr in ipairs(N.transports()) do
        n = n + (tr.cargo or 0)
    end
    local sea_ok = {}
    local ids = ai.units{category = "citizen"}
    local cols = ai.get(ids, {"x", "y", "inside"})
    for k = 1, #ids do
        if cols.inside[k] ~= nil then
            n = n + 1
        elseif cols.x[k] ~= nil then
            local t = ai.tile(cols.x[k], cols.y[k])
            local c = t ~= nil and (t.continent or 0) or 0
            if c == 0 or drop_lands[c] or (settle > 0 and wood >= settle) then
                n = n + 1
            else
                if sea_ok[c] == nil then
                    sea_ok[c] = fetchable(cols.x[k], cols.y[k], c, drops, memory)
                end
                if sea_ok[c] then
                    n = n + 1
                else
                    s = s + 1
                end
            end
        end
    end
    cu.t, cu.n, cu.s = now > 0 and now or 1, n, s
    return n, s
end

-- STRANDED CITIZENS (expand.c rs_look/rs_act): idle citizens on a land with no drop site of the AI's (not the home or
-- the outpost's island) are fetched by a free transport from that sea and put off by a drop site at home. The look is
-- every 5 s, a land is watched 30 s first, and the trip gives up when the ship is gone, nobody is left, boarding took
-- 4 minutes or home is 6 minutes away. The port's ship and the passengers are its own: the claims module holds the
-- transport at CARRY so no other manager takes it.
local function rs_state(memory)
    memory.rescue = memory.rescue or {phase = 0, pass = {}, ship = 0, look_t = 0, seen_t = 0, seen_cont = 0,
                                      since = 0, load_t = 0, mv_t = 0, trips = 0, failed = 0}
    return memory.rescue
end

local function rs_say(r, now, fmt, ...)
    print(string.format("rescue at %.1f min: " .. fmt, now / 60000.0, ...))
end

local function rs_end(memory, r, now, why)
    if r.ship ~= 0 then
        CL.end_(memory, r.ship, CL.WHO.task)
        r.ship = 0
    end
    if why ~= nil then
        rs_say(r, now, "%s", why)
    end
    r.phase, r.pass, r.seen_t, r.seen_cont = 0, {}, 0, 0
end

local function rs_look(view, memory, r, now)
    local drops = own_drops(view)
    if #drops == 0 then
        return
    end
    local drop_lands = {}
    for _, d in ipairs(drops) do
        if d.cont ~= 0 then
            drop_lands[d.cont] = true
        end
    end
    local ex = memory.towns ~= nil and memory.towns.ex or nil
    local ids = ai.units{category = "citizen"}
    local cols = ai.get(ids, {"x", "y", "action", "inside"})
    local lands = {}
    for k = 1, #ids do
        if cols.inside[k] == nil and cols.action[k] == "idle" and cols.x[k] ~= nil then
            local t = ai.tile(cols.x[k], cols.y[k])
            local c = t ~= nil and (t.continent or 0) or 0
            if c ~= 0 and not drop_lands[c] and not (ex ~= nil and ex.active and ex.cont == c) then
                local g = lands[c]
                if g == nil then
                    g = {cont = c, n = 0, x = cols.x[k], y = cols.y[k], ids = {}}
                    lands[c] = g
                end
                g.n = g.n + 1
                g.ids[#g.ids + 1] = ids[k]
            end
        end
    end
    local best = nil
    for _, g in pairs(lands) do
        if best == nil or g.n > best.n then
            best = g
        end
    end
    if best == nil then
        r.seen_t, r.seen_cont = 0, 0
        return
    end
    if r.seen_cont ~= best.cont then
        r.seen_cont, r.seen_t = best.cont, now
        return
    end
    if now - r.seen_t < 30000 then
        return
    end
    local sx, sy, sea = ai.shore(best.x, best.y, {max = 4})
    if sea == nil or sea == 0 then
        rs_say(r, now, "%d idle citizens on land %d - no sea within 4 tiles", best.n, best.cont)
        return
    end
    local ship, sd = nil, nil
    for _, tr in ipairs(N.transports()) do
        if tr.cargo == 0 and on_sea(tr.x, tr.y, sea) and not ship_taken(memory, tr.id) then
            local d = d2(tr.x, tr.y, sx, sy)
            if sd == nil or d < sd then
                ship, sd = tr, d
            end
        end
    end
    if ship == nil then
        rs_say(r, now, "%d idle citizens on land %d - no free transport on sea %d", best.n, best.cont, sea)
        return
    end
    local drop, dd = nil, nil
    for _, d in ipairs(drops) do
        if d.cont ~= best.cont then
            local hx, hy, hs = ai.shore(d.x, d.y, {sea = sea, max = 20})
            if hx ~= nil and hs == sea then
                local q = d2(hx, hy, best.x, best.y)
                if dd == nil or q < dd then
                    drop, dd = {x = hx, y = hy}, q
                end
            end
        end
    end
    if drop == nil then
        rs_say(r, now, "%d idle citizens on land %d - no drop site of its on sea %d", best.n, best.cont, sea)
        return
    end
    local wx, wy = water_by(sx, sy, sea)
    if wx == nil then
        return
    end
    r.ship, r.cont, r.sea = ship.id, best.cont, sea
    r.pick_x, r.pick_y, r.pick_wx, r.pick_wy = sx, sy, wx, wy
    r.drop_x, r.drop_y = drop.x, drop.y
    r.pass = {}
    for k = 1, math.min(#best.ids, ship.cap or 1, 16) do
        r.pass[#r.pass + 1] = best.ids[k]
    end
    r.phase, r.since, r.load_t, r.mv_t = 1, now, 0, 0
    r.trips = (r.trips or 0) + 1
    CL.take(view, memory, ship.id, CL.PRIO.CARRY, CL.WHO.task, 400000)
    ai.move(r.ship, wx, wy, {forced = true})
    rs_say(r, now, "%d idle citizens on land %d (by %d,%d) - the transport at %d,%d fetches %d, home at %d,%d",
        best.n, best.cont, best.x, best.y, ship.x, ship.y, #r.pass, drop.x, drop.y)
end

local function rs_act(view, memory, now)
    local r = rs_state(memory)
    if r.phase == 0 then
        if r.look_t ~= 0 and now >= r.look_t and now - r.look_t < 5000 then
            return
        end
        r.look_t = now > 0 and now or 1
        rs_look(view, memory, r, now)
        return
    end
    local ship = ai.unit(r.ship)
    if ship == nil then
        rs_end(memory, r, now, "the transport is gone")
        r.failed = (r.failed or 0) + 1
        return
    end
    if CV.lifeboat(r.ship) then
        return
    end
    local keep, aboard, n = {}, 0, 0
    for _, id in ipairs(r.pass) do
        local u = ai.unit(id)
        if u ~= nil then
            keep[#keep + 1] = id
            n = n + 1
            if u.inside ~= nil then
                aboard = aboard + 1
            end
        end
    end
    r.pass = keep
    if r.phase == 1 or r.phase == 2 then
        if n == 0 then
            rs_end(memory, r, now, "no one left to fetch")
            return
        end
        if now - r.since >= 240000 and aboard == 0 then
            rs_end(memory, r, now, "boarding failed in 4 minutes")
            r.failed = (r.failed or 0) + 1
            return
        end
        local there = d2(ship.x, ship.y, r.pick_wx, r.pick_wy) <= 49
        if r.phase == 1 then
            if not there and now - r.since < 120000 then
                if r.mv_t == 0 or now - r.mv_t >= 20000 then
                    r.mv_t = now
                    ai.move(r.ship, r.pick_wx, r.pick_wy, {forced = true})
                end
                return
            end
            r.phase, r.load_t = 2, now > 0 and now or 1
        end
        if aboard == n or (aboard > 0 and now - r.load_t >= 90000) then
            ai.unload({r.ship}, r.drop_x, r.drop_y)
            r.phase, r.since = 3, now > 0 and now or 1
            rs_say(r, now, "%d aboard - home to %d,%d", aboard, r.drop_x, r.drop_y)
            return
        end
        if r.load_t ~= 0 and now - r.load_t >= 90000 then
            return
        end
        local list = {}
        for _, id in ipairs(r.pass) do
            local u = ai.unit(id)
            if u ~= nil and u.inside == nil then
                list[#list + 1] = id
            end
        end
        if #list > 0 then
            ai.load(list, r.ship)
        end
        return
    end
    -- phase 3: home, the passengers off by the drop site
    if (ship.cargo or 0) <= 0 then
        rs_say(r, now, "%d citizens home", n)
        rs_end(memory, r, now, nil)
        return
    end
    if now - r.since >= 360000 then
        rs_end(memory, r, now, "not home in 6 minutes - unloaded where it is")
        r.failed = (r.failed or 0) + 1
        return
    end
    if ship.action ~= "unload" then
        ai.unload({r.ship}, r.drop_x, r.drop_y)
    end
end

-- ---------------------------------------------------------------------------------------------------------------
-- The step

-- whether a tile lies within r of a town of the script's (econ.lua's settlements keep off them; eco_mem.town_spots
-- is written by M.step)
-- [metal.c] calm_navy_cap reads the sea as this module knows it
-- TEST ONLY: FORWARD PRODUCTION's town chooser (the Lua test the_production_goes_to_the_town_near_the_enemy), and
-- SPREAD's scout target (the test the_scout_looks_at_the_unseen_land_by_its_towns)
M._prod_town = prod_town
M._scout_target = scout_target
M._grow_town = grow_town
M._mine_near = mine_near
M._claim_plan = claim_plan
M._grow_project = grow_project
M.sea_held = sea_held

-- TEST ONLY: the FORT's geometry and rules over a fake map (the Lua test the_fort_corners_and_walls_hold), and the
-- stranded citizens' rescue step (the test the_rescue_fetches_stranded_citizens)
M._sf_corner = sf_corner
M._ex_guard_want = ex_guard_want
M._ex_fort_walls = ex_fort_walls
M._rs_act = rs_act

function M.near_town(eco_mem, x, y, r)
    for _, t in ipairs(eco_mem.town_spots or {}) do
        if d2(t.x, t.y, x, y) < r * r then
            return true
        end
    end
    return false
end

function M.step(view, memory, orders, budget)
    memory.towns = memory.towns or {towns = {}, bad = {}, t = 0, plan_t = 0}
    local mem = memory.towns
    mem.towns = mem.towns or {}
    mem.bad = mem.bad or {}
    mem.ex = mem.ex or {active = false, fphase = 0, pass = {}, ship = 0, proj = {}, gone = {}, held = {}, guard = {}, trips = 0,
                        ncit = 0, nsold = 0, slots = 0, cont = 0, hc = 0, last = 0, next_try = 0, fsince = 0, t = 0}
    local now = view.time
    mem.scout = mem.scout or nil
    tn_scout_watch(mem, view, now)
    local function order(o)
        orders[#orders + 1] = o
    end
    -- the reserve the economy's next step holds for the towns and the outpost (towns_reserve, expand_reserve).
    -- [priority.c] the outpost row reads the two apart: the towns' (towns_reserve) and the outpost's (expand_hold:
    -- a building waits for it only with spend_tiers, a landing's order never)
    prio_memory = memory
    local reserve, ex_hold = {}, {}
    for _, r in ipairs(V.resources) do
        reserve[r] = 0
        ex_hold[r] = 0
    end
    if view.town_x >= 0 then
        expand_act(mem, memory, view, order, budget, now)
        rs_act(view, memory, now)
        if (S.towns or 0) ~= 0 then
            if mem.t == 0 or now - mem.t >= 2000 then
                mem.t = now
                local hc = land_near(view.town_x, view.town_y)
                if hc ~= 0 then
                    for _, t in ipairs(mem.towns) do
                        if t.state ~= 0 then
                            tn_run(mem, memory, view, t, now)
                        end
                    end
                    if mem.plan_t == 0 or now - mem.plan_t >= 30000 then
                        mem.plan_t = now
                        tn_plan(mem, memory, view, budget, hc, now)
                    end
                end
            end
            towns_reserve(mem, view, now, reserve)
        end
        expand_hold(mem, view, now, ex_hold)
    end
    memory.eco = memory.eco or {}
    memory.eco.towns_reserve = reserve
    memory.eco.expand_hold = ex_hold   -- [priority.c]
    local spots = {}
    for _, t in ipairs(mem.towns) do
        if t.state ~= 0 then
            spots[#spots + 1] = {x = t.x, y = t.y}
        end
    end
    if mem.ex.active then   -- the outpost's and the held islands' mines are theirs too
        spots[#spots + 1] = {x = mem.ex.mines_x, y = mem.ex.mines_y}
    end
    for _, h in ipairs(mem.ex.held) do
        spots[#spots + 1] = {x = h.x, y = h.y}
    end
    memory.eco.town_spots = spots
    if view.time % 300000 < 1000 and ((mem.plans or 0) > 0 or (mem.ex.plans or 0) > 0) then
        local n, held = 0, 0
        for _, t in ipairs(mem.towns) do
            if t.state ~= 0 then
                n = n + 1
            end
            if t.state == 2 then
                held = held + 1
            end
        end
        local x = mem.ex
        say("status towns=%d standing=%d planned=%d founded=%d stood=%d lost=%d unpaid=%d laid=%d built=%d again=%d walls=%d | outpost=%s island=%d ferry=%d cit=%d sold=%d plans=%d sails=%d ashore=%d drops=%d lost=%d held=%d",
            n, held, mem.plans or 0, mem.founded or 0, mem.held or 0, mem.lost or 0, mem.unpaid or 0, mem.laid or 0, mem.built or 0,
            mem.rebuilt or 0, mem.walls or 0, tostring(x.active), x.cont, x.fphase, x.ncit, x.nsold, x.plans or 0, x.sails or 0,
            x.ashore or 0, x.drops or 0, x.lost or 0, #x.held)
    end
end

-- ---------------------------------------------------------------------------------------------------------------
-- FRONT GUARDS (expand.c expand_front_guard): the soldiers standing in a front territory off the base's land are that
-- front's guard - held by nobody, they stand and fight what comes - and the force leaves them alone (armies.c ar_take
-- asks this before it takes a free soldier; army.lua's free list is filtered with leave_front_guards)

-- the tile is in a front territory on another land than the base's
local function front_here(home, x, y)
    local land = land_near(x, y)
    if land == 0 or land == home then
        return false
    end
    return T.front_guard(x, y) ~= nil
end

-- one tile's answer (for a caller that has the soldier's tile)
function M.front_guard_at(view, x, y)
    if S.front_guards ~= true or x == nil or y == nil or view.town_x < 0 then
        return false
    end
    return front_here(land_near(view.town_x, view.town_y), x, y)
end

-- the ids that are not a front guard's (army.lua: `local free = TW.leave_front_guards(view, memory, free)`)
function M.leave_front_guards(view, memory, ids)
    if S.front_guards ~= true or ids == nil or #ids == 0 then
        return ids or {}
    end
    if view.town_x < 0 then
        return ids
    end
    local home = land_near(view.town_x, view.town_y)
    if home == 0 then
        return ids
    end
    local out = {}
    local cols = ai.get(ids, {"x", "y"})
    for k, id in ipairs(ids) do
        local x, y = cols.x[k], cols.y[k]
        if x == nil or not front_here(home, x, y) then
            out[#out + 1] = id
        end
    end
    return out
end

-- expand.c EXTRA (bit 16): the citizens an outpost still needs before its Settlement stands (citizen_plan's goal),
-- then the mines' slots near it count, as every drop site's
function M.cit_need(view, memory)
    if not has(S.expand_islands, 16) then
        return 0
    end
    local x = memory.towns ~= nil and memory.towns.ex or nil
    if x == nil or not x.active or x.drop_ok then
        return 0
    end
    local n = S.expand_citizens - (x.ncit or 0)
    return n > 0 and n or 0
end

-- TEST ONLY: SITE FORTS' mine (the Lua test the_site_fort_picks_the_mine_with_citizens_and_sea)
M._pick_site_fort = pick_site_fort
return M
