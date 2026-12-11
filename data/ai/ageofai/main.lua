-- Age of AI: a Lua port of Grille's "Empire Earth: Age of AI" (GPL-3.0; UPSTREAM in this folder names the upstream
-- commit, the per-file map and the licence; docs/AI_RESEARCH.md has the bench). require("ageofai.main").
--
-- The economy pays what a human pays and sees what a human sees: a budget with an epoch reserve and a military
-- account, worker targets by shortfall and the measured rates, towers by the town centre first and at the fronts
-- later, drop sites before gathering, the gathering upgrades; the land army is one force ordered as one through the
-- per-unit interface (ageofai.army); the navy, landings and other islands (ageofai.navy, fleet, towns); the
-- diplomacy (ageofai.diplo: war answered, opinions, peace, blocks, vassals, capitulation, surrender).
local E = require("ageofai.econ")
local A = require("ageofai.army")
local AV = require("ageofai.army_view")   -- [army_view.c] the force's summary, the enemy's armies
local T = require("ageofai.tactics")
local TW = require("ageofai.towns")   -- [towns.c, expand.c]
local DP = require("ageofai.diplo")   -- [diplo.c]
local AIR = require("ageofai.air")   -- [airstrike.c]
local W = require("ageofai.walls")   -- [defence.c walls, enclose]
local SF = require("ageofai.safety")   -- [attack.c citizens_safety]
local FR = require("ageofai.fronts")   -- [fronts.c]
local MT = require("ageofai.metal")   -- [metal.c]
local RS = require("ageofai.research")   -- [research.c] the research by rank, the units' improvements
local PRD = require("ageofai.produce")   -- [produce.c] the production buildings by territory
local CL = require("ageofai.claims")     -- [claims.c] orders by priority
local EX = require("ageofai.explore")    -- [explore.c] the food search, the dog, the explorers
local AG = require("ageofai.airguard")   -- [airguard.c] the anti-air, the fighters, the sweeps
local ST = require("ageofai.storms")     -- [storms.c] the storms' danger zones, the ships out
local BD = require("ageofai.build")      -- [build.c] the buildings by territory (off unless S.build_by_territory)
local SN = require("ageofai.stations")   -- [stations.c] the force by territory (off unless S.stations)
local TV = require("ageofai.territories")   -- [territories.c] the territories as the AI sees them
local FY = require("ageofai.ferry")       -- [ferry.c] the ferry service (crossing.lua is its crossing)
local CV = require("ageofai.convoy")     -- [convoy.c] the transports' lifeboat
local WT = require("ageofai.watch")      -- [watch.c] the patches out of sight, the patrols, the watch towers
local CR = require("ageofai.creep")      -- [creep.c] tower creep (off unless S.tower_creep)
local HL = require("ageofai.holy")       -- [holy.c] the priests' conversions, the prophets' calamities (off unless S.holy)
local PL = require("ageofai.plans")       -- [plans.c] the strategy plans (off unless S.strategy_plans)
local RT = require("ageofai.returns")     -- [returns.c] the returns, step 1 of the plans
local PS = require("ageofai.personas")    -- [persona.c] personas (traits + leanings), the Lua-side stand-in
local VO = require("ageofai.voice")       -- [voice/llm.c] the optional LLM voice (off unless S.llm_enabled)
local NW = require("ageofai.news")        -- [news.c] the lines the territories give the AI to say
local FL = require("ageofai.flavour")     -- event-driven persona lines (attacks, losses, epochs)
local TR = require("ageofai.trade")       -- optional LLM trading decisions
local V = require("lib.view")
local S = require("ageofai.settings")

local M = {}

function M.init(view, memory)
    memory.started = view.time
    if S.citizen_militia and ai.reflex ~= nil then
        ai.reflex{militia = false}   -- [defence.c citizen_militia] the script's militia instead of the engine's reflex
    end
    print(string.format("ageofai init epoch=%d cap=%d town=%d,%d", view.epoch, view.population_cap, view.town_x, view.town_y))
    return {}
end

local function nomad_needed(view)
    -- a settlement, town centre or capitol (a foundation counts) means the start is done; the placement's town tile
    -- alone does not: a citizen or a boat can set it before a town exists
    if #ai.units{type = "b_settlement"} > 0 then
        return false
    end
    if #ai.units{type = "b_town_center"} > 0 then
        return false
    end
    if #ai.units{type = "b_capitol"} > 0 then
        return false
    end
    return true
end

local function nomad_containers()
    local ids = {}
    for _, category in ipairs({"ship", "transport", "boat"}) do
        for _, id in ipairs(ai.units{category = category}) do
            ids[#ids + 1] = id
        end
    end
    return ids
end

-- the water tile beside a shore tile on the same sea (one of the four sides: the transport must end beside the shore
-- to unload); the side nearest the transport, so it does not sail round the headland
local function nomad_water(x, y, sea, from_x, from_y)
    local best, best_d
    for _, d in ipairs({{1, 0}, {-1, 0}, {0, 1}, {0, -1}}) do
        local wx, wy = x + d[1], y + d[2]
        local t = ai.tile(wx, wy)
        -- (sea 0: space, a tile of no continent and no sea - the planetfall transport's water)
        local ok
        if sea == 0 then
            ok = t ~= nil and (t.continent == nil or t.continent == 0) and (t.sea == nil or t.sea == 0)
        else
            ok = t ~= nil and t.sea ~= nil and t.sea ~= 0 and (sea == nil or t.sea == sea)
        end
        if ok then
            local dx, dy = wx - from_x, wy - from_y
            local dd = dx * dx + dy * dy
            if best == nil or dd < best_d then
                best, best_d = {wx, wy}, dd
            end
        end
    end
    if best ~= nil then
        return best[1], best[2]
    end
end

-- whether a container still has citizens aboard (the bootstrap's work is not done until it is empty)
local function nomad_aboard()
    for _, id in ipairs(nomad_containers()) do
        local u = ai.unit(id)
        if u ~= nil and (u.cargo or 0) > 0 then
            return true
        end
    end
    return false
end

-- whether the seat has no town yet (a settlement, finished or not, does not count here: the transport's citizens
-- still have to land and the settlement is the only town)
local function nomad_townless()
    return #ai.units{type = "b_town_center"} == 0 and #ai.units{type = "b_capitol"} == 0
end

-- whether a shore's land has a tile outside the 2x2 footprint a first town needs beside it (a 2-tile island has
-- none: its citizens could only stand on the building, which never starts)
local function nomad_land_room(sx, sy)
    local t = ai.tile(sx, sy)
    local cont = t ~= nil and t.continent or 0
    if cont == 0 then
        return false
    end
    -- any land outside the 2x2 the town will stand on (the anchor is its lower-left: +1 x, +1 y): a builder must
    -- stand there (it can be diagonally one tile off, e.g. 1,-1)
    for r = 1, 5 do
        for dy = -r, r do
            for dx = -r, r do
                if math.abs(dx) == r or math.abs(dy) == r then
                    if not (dx >= 0 and dx <= 1 and dy >= 0 and dy <= 1) then
                        local t2 = ai.tile(sx + dx, sy + dy)
                        if t2 ~= nil and t2.continent == cont then
                            return true
                        end
                    end
                end
            end
        end
    end
    return false
end

-- sail each loaded container to the nearest shore and unload it there; whether one was ordered to sail
local function nomad_sail(view, memory)
    memory.nomad = memory.nomad or {}
    if view.time < (memory.nomad.order_at or 0) then
        return false
    end
    memory.nomad.order_at = view.time + 5000
    local sailed = false
    for _, id in ipairs(nomad_containers()) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil and (u.cargo or 0) > 0
                and u.action ~= "move" and u.action ~= "unload" then
            -- the shore must be on the boat's own sea: a land tile on another water body is not a linked landing
            local ut = ai.tile(u.x, u.y)
            local from_sea = ut ~= nil and ut.sea or nil
            if ut ~= nil and ut.terrain == 12 then
                -- SPACE (a planetfall transport): the hull is over a planet's space. Unload onto an orthogonal land
                -- tile the engine allows a space transport to unload at (the open space regions carry no CNTQ link to
                -- their planet, so CanUnloadAt's base test decides); there is no sea shore to sail to. ai.shore names
                -- the planet's sea and its diagonal coast, which is no unload for a space hull.
                local lx, ly
                for _, d in ipairs({{1, 0}, {-1, 0}, {0, 1}, {0, -1}}) do
                    local qx, qy = u.x + d[1], u.y + d[2]
                    local t = ai.tile(qx, qy)
                    if t ~= nil and t.continent ~= nil and t.continent ~= 0
                            and (ai.can_unload == nil or ai.can_unload(id, qx, qy)) then
                        lx, ly = qx, qy
                        break
                    end
                end
                if lx ~= nil then
                    ai.unload({id}, lx, ly)
                elseif ai.explore ~= nil then
                    -- a hull with no land beside it: fly on until a planet's coast is in reach
                    ai.explore({id})
                end
                sailed = true
                goto next_ship
            end
            local sx, sy, sea = ai.shore(u.x, u.y, {sea = from_sea, max = 40})
            if sx ~= nil and not nomad_land_room(sx, sy) then
                -- a shore whose land is only its own footprint (a tiny island): sail on and look for one with room;
                -- after 12 looks (a minute) land here anyway
                memory.nomad.small = (memory.nomad.small or 0) + 1
                if memory.nomad.small <= 12 then
                    if ai.explore ~= nil then
                        ai.explore({id})
                    end
                    sailed = true
                    goto next_ship
                end
            end
            if sx ~= nil then
                -- THE LANDING IS A PLACE, NOT THE FIRST SHORE (founding.c's sea start): the first shore stays the
                -- landing, and the place is sought 2..16 tiles inland from it - never on it, so the citizens put
                -- off beside the place and can build it. A shore with no room that way lands at the first shore.
                local bx, by = ai.find_site("b_settlement", sx, sy, {min = 2, max = 16})
                if bx ~= nil and ai.reach(sx, sy, bx, by) then
                    -- the place the landing was chosen for: the first town goes there, not on the shore
                    memory.nomad.site = {bx, by}
                else
                    -- no inland room: the shore nearest a place, when there is one (a one-tile island's shore)
                    bx, by = ai.find_site("b_settlement", sx, sy, {min = 0, max = 16})
                    if bx ~= nil then
                        local lx, ly, lsea = ai.shore(bx, by, {sea = from_sea, max = 8})
                        if lx ~= nil and lsea == from_sea and ai.reach(lx, ly, bx, by) then
                            sx, sy, sea = lx, ly, lsea
                        end
                    end
                end
                local beside = (u.x == sx and math.abs(u.y - sy) <= 1) or (u.y == sy and math.abs(u.x - sx) <= 1)
                if beside then
                    -- (a cliff or an edge tile is no landing: CanUnloadAt refuses it; explore on for a real shore)
                    if ai.can_unload ~= nil and not ai.can_unload(id, sx, sy) then
                        if ai.explore ~= nil then
                            ai.explore({id})
                        end
                    else
                        ai.unload({id}, sx, sy)
                    end
                else
                    -- (a space transport lands from space: the tile beside the shore on its own space, not the
                    -- planet's sea `ai.shore` names)
                    local move_sea = from_sea == 0 and 0 or sea
                    local wx, wy = nomad_water(sx, sy, move_sea, u.x, u.y)
                    if wx ~= nil then
                        ai.move({id}, wx, wy, {forced = true})
                    else
                        -- the water in front is unexplored: the move still takes the boat toward the beach
                        ai.move({id}, sx, sy, {forced = true})
                    end
                    sailed = true
                end
            elseif ai.explore ~= nil then
                -- no shore in sight: the transport looks for one (there is no citizen ashore to scout)
                ai.explore({id})
                sailed = true
            end
            ::next_ship::
        end
    end
    return sailed
end

local function nomad_bootstrap(view, memory)
    -- the citizens ashore build the first settlement; a no-capitol start whose citizens are already out of the ship
    -- has nothing to unload and lands here at once. A boat with more citizens still sails and unloads alongside.
    local avail = {}
    for _, id in ipairs(ai.units{category = "citizen"}) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil and u.x ~= nil and u.x >= 0 then
            avail[#avail + 1] = id
        end
    end
    if #avail == 0 then
        -- no one ashore yet: sail the loaded containers to a shore and unload; the settlement waits for them
        nomad_sail(view, memory)
        return
    end
    nomad_sail(view, memory)
    local sites = {}
    if memory.nomad.site ~= nil then
        sites[#sites + 1] = {memory.nomad.site[1], memory.nomad.site[2]}
    end
    for _, id in ipairs(avail) do
        local u = ai.unit(id)
        sites[#sites + 1] = {u.x, u.y}
    end
    for _, id in ipairs(nomad_containers()) do
        local u = ai.unit(id)
        if u ~= nil and u.inside == nil then
            local sx, sy = ai.shore(u.x, u.y, {max = 40})
            if sx ~= nil then
                sites[#sites + 1] = {sx, sy}
            else
                sites[#sites + 1] = {u.x, u.y}
            end
        end
    end
    for _, site in ipairs(sites) do
        if site[1] ~= nil and site[1] >= 0 then
            -- the first settlement: a roomy site when the landing has room, else the nearest buildable one (a sea
            -- start's shore is often tight; margin asks room the shore may not have)
            local x, y = ai.find_site("b_settlement", site[1], site[2], {min = 0, max = 8, margin = true})
            if x == nil then
                x, y = ai.find_site("b_settlement", site[1], site[2], {min = 0, max = 16})
            end
            if x == nil then
                x, y = ai.find_site("b_settlement", site[1], site[2], {min = 0, max = 32})
            end
            if x ~= nil then
                -- the first town is a Town Center (founding.c THE FIRST TOWN), the Settlement only when the rules
                -- offer no Town Center yet
                local kind = "b_settlement"
                if V.cost(view, "b_town_center") ~= nil then
                    kind = "b_town_center"
                end
                local size = (ai.class(kind) and ai.class(kind).size) or 2
                local builder, inside = nil, nil
                for _, id in ipairs(avail) do
                    local u = ai.unit(id)
                    -- the builder must be able to walk there (same land: a strait's far side is not) and must not
                    -- stand on the footprint: a citizen on the site never starts the building (it was idle on it)
                    if u ~= nil and u.inside == nil and u.action ~= "build" and ai.reach(u.x, u.y, x, y) then
                        if math.abs(u.x - x) < size and math.abs(u.y - y) < size then
                            inside = inside or id
                        else
                            builder = id
                            break
                        end
                    end
                end
                -- a citizen on the footprint cannot start the building, but the foundation it lays is finished
                -- by `ai.repair` (THE FIRST TOWN'S FOUNDATION below: the sea start often lands on the site)
                if builder == nil and inside ~= nil then
                    ai.build({inside}, kind, x, y)
                    return
                end
                if builder ~= nil then
                    ai.build({builder}, kind, x, y)
                    return
                end
            end
        end
    end
end

function M.step(view, memory)
    local orders = {}
    if nomad_needed(view) then
        -- (a start's place is kept until the first town stands; after that the town system's)
        nomad_bootstrap(view, memory)
        return orders
    end
    -- A settlement can stand (foundation or built) while the transport that brought the citizens is still loaded:
    -- there is no Town Center or Capitol yet, so finish the unloading before the normal step (the economy would
    -- otherwise leave the boat and the rest of its citizens where they are).
    if nomad_townless() and nomad_aboard() then
        nomad_sail(view, memory)
        return orders
    end
    -- THE FIRST TOWN'S FOUNDATION (founding.c: the sea start ends with a town laid): a Town Center still going up
    -- gets a builder - `ai.repair` continues a foundation (it was the one order that did not start when the
    -- citizens unloaded onto the site's footprint: a citizen stands on the site, so one is moved off first).
    if view.time < 300000 and view.time >= (memory.town_fix_t or 0) then
        -- the first town may be a Town Center or a Settlement (the rules offer the first only from some epoch)
        local tcs = {}
        for _, t in ipairs({"b_town_center", "b_settlement"}) do
            for _, id in ipairs(ai.units{type = t, limit = 1}) do
                tcs[#tcs + 1] = id
            end
        end
        if #tcs > 0 then
            memory.town_fix_t = view.time + 5000
            local u = ai.unit(tcs[1])
            if u ~= nil and not u.built then
                local b, off = nil, nil
                for _, id in ipairs(ai.units{category = "citizen", limit = 8}) do
                    local c = ai.unit(id)
                    if c ~= nil and c.inside == nil then
                        if math.abs(c.x - u.x) >= 2 or math.abs(c.y - u.y) >= 2 then
                            b = id
                        else
                            off = off or id
                        end
                        if b ~= nil then
                            break
                        end
                    end
                end
                if b ~= nil then
                    ai.repair({b}, tcs[1])
                elseif off ~= nil then
                    -- a citizen on the footprint cannot repair it: step it off onto the same land (the repair
                    -- worked from beside it - the site's own 2x2 is not walkable for the build goal)
                    local tt = ai.tile(u.x, u.y)
                    local cont = tt ~= nil and tt.continent or 0
                    local mx, my = nil, nil
                    for r = 2, 5 do
                        for dy = -r, r do
                            for dx = -r, r do
                                if (math.abs(dx) == r or math.abs(dy) == r) then
                                    local t2 = ai.tile(u.x + dx, u.y + dy)
                                    if t2 ~= nil and t2.continent == cont and cont ~= 0 then
                                        mx, my = u.x + dx, u.y + dy
                                        break
                                    end
                                end
                            end
                            if mx ~= nil then
                                break
                            end
                        end
                        if mx ~= nil then
                            break
                        end
                    end
                    if mx ~= nil then
                        ai.stop({off})
                        ai.move({off}, mx, my, {forced = true})
                    end
                end
            end
        end
    end
    -- the events: the micro step takes them every 250 ms and keeps the attacks for the step (memory.hits)
    local events = memory.hits or {}
    for _, e in ipairs(ai.events()) do
        events[#events + 1] = e
    end
    memory.hits = {}
    memory.epoch_now = view.epoch
    memory.town_x, memory.town_y = view.town_x, view.town_y   -- the micro modules' town (no view there)
    -- [persona.c] pick the persona (traits for diplo, leanings for the plans when persona_style is on)
    PS.step(memory, view)
    -- [voice/llm.c] the optional LLM voice: ask for a line now and then, print the answer into the trace
    VO.step(view, memory)
    -- [returns.c] track kills/losses/fielded from this step's died events, then [plans.c] pick/change the plan
    RT.step(view, memory, events)
    PL.step(view, memory)
    local budget = E.step(view, memory, orders, memory.army_plan)
    -- [territories.c] the territories as the AI sees them (chunked over steps): the holds, the fronts, the guard,
    -- the unsafe ground and its refuge, the seas' claims; the consumers are build.lua and the modules to come
    TV.step(view, memory)
    T.garrison(view, memory.eco, function(o) orders[#orders + 1] = o end, budget.citizens_wanted)
    -- [priority.c] a building sees the stock the list leaves a building (budget.build); the fortress asks the list
    -- (the army's memory exists before its first step: a game started in the Copper Age runs the fortress on the
    -- first step, before ageofai.army made memory.army)
    memory.army = memory.army or {}
    T.bunkers(view, memory.army, function(o) orders[#orders + 1] = o end, budget.build, memory)
    -- [explore.c] the citizens the food search sends, the Canine Scout, an explorer's next goal (the economy's plan)
    EX.step(view, memory)
    -- [fronts.c] the territory, the border and the fronts every 10 s; station 1 is the force's home (army.lua)
    FR.step(view, memory)
    -- [watch.c] the patches of its own ground out of sight, the patrols they want, the watch towers for them
    WT.step(view, memory)
    -- [metal.c] the 5-minute line of the metal plan (what it picked, cut and freed)
    MT.tick(view, memory)
    -- [towns.c, expand.c] the towns on the home continent and the outposts on other islands (ageofai.towns)
    -- [ferry.c] the soldiers and citizens across the water (off unless settings.ferry_service); before towns.lua's
    -- own outpost ferry, so the service's hulls are its own
    FY.step(view, memory, orders)
    TW.step(view, memory, orders, budget)
    -- [convoy.c] the transports' lifeboat: a loaded one under fire turns for the nearest beach (the managers stand back)
    CV.step(view, memory)
    -- [defence.c walls, enclose] the front walls and their gates, the ring round the town or the island's coast
    -- (ageofai.walls; econ.lua reads the stone it owes and the ring's tower spots from memory.eco)
    W.step(view, memory)
    -- [creep.c] tower creep: its own crew walks up and towers an unguarded enemy building (off unless S.tower_creep)
    CR.step(view, memory, orders)
    memory.army_plan = A.step(view, memory, orders, budget, events) or memory.army_plan
    -- [army_view.c] the army view's minute line: the force summed, the enemy's armies, what each enemy fields
    AV.step(view, memory)
    -- [stations.c] the force by territory: the alternative land force (off as shipped). It takes every land soldier
    -- and siege weapon out of the force above at its look, and gives them back while the setting is off.
    if S.stations then
        SN.step(view, memory, orders, budget)
    else
        SN.release(view, memory)   -- a no-op unless the setting just turned off
    end
    -- [holy.c] the priests' conversions and the prophets' calamities (off unless S.holy)
    HL.step(view, memory, orders)
    -- [research.c] the research by rank: the economy's techs, then the units' improvements (every 5 s)
    RS.step(view, memory, orders)
    -- [produce.c] the production buildings by territory: the shares and the hub that builds (every 10 s)
    PRD.step(view, memory, orders)
    -- [build.c] the look's one building (fields, a granary, the research buildings, the mines, the claims, the
    -- sinks); off unless build_by_territory, when it lays what econ.lua's settlements/production/farms would
    BD.step(view, memory, orders, budget)
    -- [claims.c] the expired claims back to their stance, the minute line
    CL.sweep(view, memory)
    CL.log(view, memory)
    -- [storms.c] the enemy storms its ships see: out of them, whatever they were doing
    ST.step(view, memory)
    -- [news.c] a territory gained or lost: the persona's line
    NW.step(view, memory)
    -- event-driven flavour: under attack, a building lost, an epoch up, a player out
    FL.step(view, memory, events)
    -- optional LLM trading: a resource under its reserve, the bank's gold
    TR.step(view, memory)
    -- [diplo.c] the diplomacy (ageofai.diplo): every step (the stances and the pending answers), the blocks every
    -- 2 s, the world scan every 10 s, the initiative every 60 s from minute 10; the events for the hits and losses
    DP.step(view, memory, events)
    -- [airstrike.c] the air force: the shooters' spots from the step's attacked events, the bombers' wing every 5 s
    AIR.step(view, memory, orders, budget, events)
    -- [airguard.c] the anti-air buildings, its fighters (air_force_share), the intercepts and the sweeps
    AG.step(view, memory, orders, budget, events)
    if view.time % 60000 < 1000 then
        local t = budget.target or {}
        print(string.format("ageofai e=%d saving=%s cit=%d/%d army=%d/%d towers=%d want=%d/%d/%d/%d/%d stock=%d/%d/%d/%d/%d inc=%d/%d/%d/%d/%d next=%d/%d/%d/%d/%d sol=%d wild=%d places=%d acc=%d",
            view.epoch, tostring(budget.saving), view.citizens, budget.citizens_wanted or 0, view.army_count, view.army_strength,
            E.tower_count(view), t.food or 0, t.wood or 0, t.stone or 0, t.gold or 0, t.iron or 0, view.stock.food, view.stock.wood,
            view.stock.stone, view.stock.gold, view.stock.iron, view.income.food, view.income.wood, view.income.stone,
            view.income.gold, view.income.iron, view.next_epoch_cost.food, view.next_epoch_cost.wood,
            view.next_epoch_cost.stone, view.next_epoch_cost.gold, view.next_epoch_cost.iron, view.sol_missing,
            memory.eco.wild_food or -1, memory.eco.food_places or -1, (memory.eco.epoch_acc or {}).food or -1))
    end
    return orders
end

-- every 250 game ms: the counter-fire on the attacks since the last call; the attacked events are kept for the step
function M.micro(info, memory)
    memory.hits = memory.hits or {}
    local events = ai.events()
    for _, e in ipairs(events) do
        if e.kind == "attacked" then
            memory.hits[#memory.hits + 1] = e
        end
    end
    memory.army = memory.army or {}
    -- [attack.c citizens_safety] the hurt spots from the hits, the citizens sent back or fled every 4 s
    memory.safety = memory.safety or {}
    SF.note(memory.safety, events, info.time)
    SF.step(memory.safety, memory, info.time)
    T.counterfire(memory.army, events, info.time)
    T.militia(memory.army, events, info.time, memory.epoch_now)   -- [defence.c citizen_militia]
    T.bait(memory.army, events, info.time, memory.epoch_now, memory.town_x, memory.town_y)
    T.shelter(memory.army, events, info.time)
    return nil
end

return require("lib.verbs").wrap(M)
