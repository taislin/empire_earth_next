-- Age of AI port, the army (upstream dll/ai/armies.c the force, stage.c the staging point, defence.c home_guard and
-- muster, econ.c substitute_soldier; UPSTREAM has the map and the licence: GPL-3.0, Grille and the Age of AI
-- contributors). require("ageofai.army"). The soldiers are ordered one by one through the per-unit interface
-- (docs/AI_LUA_UNITS.md) with lib.groups' state machine.
--
-- THE FORCE: every land soldier is one force, ordered as one. Its home is the station (a bit behind the own tower
-- nearest the front, else the base): a member idle away from it walks there. A scenario's defend target (the
-- trigger's Modify AI Military Target, upstream scen_targets.c) is its home instead: the one nearest the base, on
-- its land (stations.c holds SN_DEFEND percent of the main force in a defend target's territory; one force here
-- holds the one). At the attack time the force takes
-- the enemy building nearest its home that it knows (seen or remembered) when the whole force beats the enemy there
-- (the fighters seen and remembered within SG_FOE of it, the defences covering it) by ar_go_pct. Under that it waits
-- at home and grows. Its way goes round the danger it knows (ai.route over the threat and lost layers) to a staging
-- point - the last waypoint out of the enemy's reach - and from there as an attack-move (the engine fights what it
-- meets). Out, every ar_judge_every the force is judged as a whole against the enemy at its middle and at its
-- destination, the lesser; under ar_back_pct twice running, or bled to ar_bleed_pct, it goes home as one (a convoy:
-- the fast wait for the slow). The building down (none seen within ar_done of the destination with a member
-- there): the next known enemy building nearest the force's middle, judged the same; under ar_go_pct: home.
-- A raid (ar_raid_band enemy land fighters seen within ar_raid_r of an own building within ar_raid_reach of home,
-- or one attacking) while the force is home: RAID PARTIES (raid_parties, armies.c 7a17182): the part of the force
-- nearest it that beats it by AR_PART_PCT (200%) - never fewer than the raid's band and 3 - goes as an army of its
-- own and rejoins once no raider is seen for two looks or it no longer beats them; else the whole force attack-moves
-- to it and goes home once no enemy fighter is seen there. Soldiers trained while the force is out gather at home
-- and join the next push. CITIZENS FIRST (citizens_first): while citizens are missing, the food of the next 4 of
-- them is held from the soldiers' orders (army.c, 7a17182).
-- HOME GUARD: every 10 s, fewer than 6 + home_guard x epoch soldiers at home (or home_guard_share of the military
-- room) -> up to 5 more, the strongest soldier the account pays for (substitute_soldier).
-- MUSTER: an enemy army in the base the soldiers and towers cannot fight (muster_enemies, muster_ratio): every own
-- soldier there goes to a rally point muster_out tiles beyond the base away from the enemy; the strike once the
-- soldiers there are muster_strike of the enemy in the base; ended when the enemy is gone or beatable again.
local V = require("lib.view")
local U = require("lib.units")
local G = require("lib.groups")
local S = require("ageofai.settings")
local T = require("ageofai.tactics")
local NV = require("ageofai.navy")
local AT = require("ageofai.attack")   -- [attack.c] the weak spots, the breaches, the objective
local MS = require("ageofai.mass")     -- [mass.c] the army as one: the reinforcements' rally, the wait, the tether
local DT = require("ageofai.detach")   -- [armies.c det] the detachments, the raiders, the riders' look, the sites
local SK = require("ageofai.skirmish") -- [skirmish.c] the sharpshooters' sorties, the spotter
local MT = require("ageofai.metal")    -- [metal.c] the soldier that does most per gold + iron
local SV = require("ageofai.savings")  -- [savings.c] SAVING FIRST: a type the budget refuses is saved for
local FR = require("ageofai.fronts")   -- [fronts.c] the front station
local TV = require("ageofai.territories")   -- [territories.c] the front's station (AR_FRONT_TER)
local TW = require("ageofai.towns")     -- [expand.c expand_front_guard] a front island's soldiers are its guard's
local VC = require("ageofai.voice")     -- the persona's line when the force sets out
local M = {}

local SG_FOE = 20                   -- tiles round the target the enemy there is counted in
local HOME_SCAN = 25                -- tiles: soldiers this near the base are at home (home_guard's 625)
local LOOK_EVERY = 240000           -- a look at the enemy's base every 4 minutes once it is known
local PART_PCT = 200                -- [armies.c RAID PARTIES] a part answers a raid it beats by this (AR_PART_PCT)
local PART_LOOK = 20                -- ... the raiders looked for this far from where it goes and from its middle
local PART_MIN = 3                  -- ... never fewer than this (AR_MIN_RAID; the raid's band at least)
local PART_GONE = 2                 -- ... home once raiders were out of sight for this many looks running
local PART_ORDER = 20000            -- ... its attack-move given again this often while it goes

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

-- A SCENARIO'S DEFEND TARGETS (the trigger's Modify AI Military Target, upstream scen_targets.c; stations.c holds
-- SN_DEFEND percent of the main force in a defend target's territory): the defend target the force holds, the
-- nearest the base on its own land, or nil. This engine's land soldiers are one force, so it holds one of them (the
-- nearest while it is not out): a target across the water is not a hold for it.
local function scen_defend(tx, ty)
    if ai.scen_targets == nil then
        return nil
    end
    local best, bd = nil, nil
    for _, t in ipairs(ai.scen_targets()) do
        if not t.attack then
            -- ai.tile's land is its `continent` (0: a sea or none; lib/groups.lua's own reading)
            local tile = ai.tile(t.x, t.y)
            if tile ~= nil and (tile.continent or 0) ~= 0 and ai.reach(tx, ty, t.x, t.y) then
                local d = d2(t.x, t.y, tx, ty)
                if best == nil or d < bd then
                    best, bd = t, d
                end
            end
        end
    end
    return best
end

-- ---------------------------------------------------------------------------------------------------------------
-- The soldier to train (substitute_soldier): the strongest land soldier (hit points x attack) the account pays for
-- and a finished producer makes

local SHIP_PRODUCERS = {b_dock = true, b_navy_yard = true, b_space_dock = true}

function M.pick_soldier(view, avail, want)
    local best, best_score, best_n = nil, 0, 0
    for _, c in ipairs(view.costs) do
        if c.military and not c.building and c.producer ~= nil and c.producers > 0 and not SHIP_PRODUCERS[c.producer] then
            local cls = ai.class(c.type)
            local score = cls ~= nil and (cls.hp or 0) * (cls.attack or 0) or 0
            if score > 0 and V.sum(c.cost) > 0 then
                local n = want
                for _, r in ipairs(V.resources) do
                    if c.cost[r] > 0 then
                        n = math.min(n, avail[r] // c.cost[r])
                    end
                end
                if n > 0 and score > best_score then
                    best, best_score, best_n = c, score, n
                end
            end
        end
    end
    return best, best_n
end

-- [armies.c ar_fill_type / ar_need_pick] TRAINING BY NEED: the land soldier whose 1000 resources' worth adds most to
-- the fight estimate (stats.lua's M.ratio) against the enemy the AI expects (army_view.lua's memory.av.fields, the
-- types it has seen fading), the candidate paid for now; nil: none pays, take the strongest (M.pick_soldier)
function M.pick_by_need(view, avail, own_ids, memory, home_x, home_y)
    local av = memory.av
    if av == nil or av.fields == nil or #own_ids == 0 then
        return nil
    end
    local foe, nfoe = {}, 0
    for _, types in pairs(av.fields) do
        for t, v in pairs(types) do
            local cls = ai.class(t)
            local hp = cls ~= nil and cls.hp or 0
            local n = math.min(v // 100, 40)
            for _ = 1, n do
                if nfoe >= 256 then
                    break
                end
                foe[#foe + 1] = {type = t, hp = hp, x = home_x, y = home_y}
                nfoe = nfoe + 1
            end
        end
    end
    if nfoe == 0 then
        return nil
    end
    local ST = require("ageofai.stats")
    local r0 = ST.ratio(own_ids, foe)
    local best, bg, bn = nil, 0, 0
    for _, c in ipairs(view.costs) do
        if c.military and not c.building and c.producer ~= nil and c.producers > 0 and not SHIP_PRODUCERS[c.producer] then
            local cls = ai.class(c.type)
            local cost = V.sum(c.cost)
            if cls ~= nil and (cls.attack or 0) > 0 and cost > 0 then
                local pays = true
                for _, r in ipairs(V.resources) do
                    if (c.cost[r] or 0) > 0 and (avail[r] or 0) < c.cost[r] then
                        pays = false
                    end
                end
                if pays then
                    local n = math.min(1000 // cost, 40)
                    if n < 1 then
                        n = 1
                    end
                    local own = {}
                    for _, id in ipairs(own_ids) do
                        own[#own + 1] = id
                    end
                    for _ = 1, n do
                        own[#own + 1] = {type = c.type, hp = cls.hp or 0, x = home_x, y = home_y}
                    end
                    local r = ST.ratio(own, foe)
                    local g = (r - r0) * 1000.0 / (n * cost)
                    if g > bg then
                        best, bg, bn = c, g, n
                    end
                end
            end
        end
    end
    return best, bn
end

-- the strength of the enemy units of the memory within r of a tile: hit points x attack of their class (the
-- fighters and the defences; citizens and boats count nothing)
local function enemy_at(x, y, r, player)
    local f = {near = {x, y, r}}
    if player ~= nil and player > 0 then
        f.player = player
    end
    local list = ai.memory(f)
    local str, n = 0, 0
    for _, m in ipairs(list) do
        local cls = ai.class(m.type)
        if cls ~= nil and (cls.attack or 0) > 0 then
            str = str + m.hp * cls.attack
            if not m.building then
                n = n + 1
            end
        end
    end
    return str, n
end

-- ---------------------------------------------------------------------------------------------------------------
-- RAID PARTIES (armies.c, 7a17182; [ai_base] raid_parties, on): a raid near home is answered by the part of the
-- force nearest it that beats it by AR_PART_PCT - the fight estimate (the enemy soldiers seen and remembered there),
-- never fewer than the raid's band and 3 - instead of the whole force, which stays home for the attack time and the
-- next raid. The part is an army of its own (a manual group, lib.groups only keeps its list): it attack-moves at the
-- raiders, the nearest seen land fighter within PART_LOOK of where it goes or of its middle, not while the force is
-- out on a push; it goes back into the force once there is none for two looks running, or once it no longer beats
-- them by ar_back_pct. A raider a party is at already is not answered again (ar_part_at).

local function part_strength(ids)
    local s = 0
    for _, id in ipairs(ids) do
        local u = ai.unit(id)
        if u ~= nil then
            s = s + (u.hp or 0) * (u.attack or 0)
        end
    end
    return s
end

local function part_at(mem, x, y)
    for _, p in ipairs(mem.parts or {}) do
        if d2(p.x, p.y, x, y) <= 10 * 10 then
            return true
        end
    end
    return false
end

-- the nearest raider seen around a tile (the party's target), nil when none
local function raider_near(x, y, r)
    local ids = ai.seen{enemy = true, armed = true, category = "soldier", near = {x, y, r}, limit = 8}
    local best, bd = nil, nil
    for _, id in ipairs(ids) do
        local u = ai.unit(id)
        if u ~= nil and u.category == "soldier" then
            local d = d2(u.x, u.y, x, y)
            if bd == nil or d < bd then
                best, bd = u, d
            end
        end
    end
    return best
end

-- each step: the parties out - the dead dropped, the raid judged again, the ones done back into the force
local function parties(view, memory, mem, force, hx, hy, now)
    mem.parts = mem.parts or {}
    if #mem.parts == 0 then
        return
    end
    local keep = {}
    for _, p in ipairs(mem.parts) do
        local g = G.get(memory, p.id)
        local alive = {}
        for _, id in ipairs(g ~= nil and g.units or {}) do
            if ai.unit(id) ~= nil then
                alive[#alive + 1] = id
            end
        end
        if #alive == 0 then
            if g ~= nil then
                G.disband(memory, g)
            end
        else
            local cx, cy, n = 0, 0, 0
            for _, id in ipairs(alive) do
                local u = ai.unit(id)
                if u ~= nil and u.inside == nil then
                    cx, cy, n = cx + u.x, cy + u.y, n + 1
                end
            end
            cx, cy = n > 0 and cx // n or p.x, n > 0 and cy // n or p.y
            local target = raider_near(p.x, p.y, PART_LOOK) or raider_near(cx, cy, PART_LOOK)
            local foe = enemy_at(p.x, p.y, 12)
            local own = part_strength(alive)
            if target == nil then
                p.gone = (p.gone or 0) + 1
            else
                p.gone = 0
            end
            if p.gone >= PART_GONE or (foe > 0 and own * 100 < foe * S.ar_back_pct) then
                -- home: the force takes them on again (or they are the engine's), and they are ordered there
                if force ~= nil then
                    G.add(memory, force, alive)
                else
                    ai.move(alive, hx, hy, {forced = true, formation = true})
                end
                if g ~= nil then
                    G.disband(memory, g)
                end
                mem.parts_home = (mem.parts_home or 0) + 1
                print(string.format("raid party home n=%d own=%d foe=%d why=%s", #alive, own, foe,
                    target == nil and "cleared" or "losing"))
            else
                keep[#keep + 1] = p
                -- the way: the raider seen, else the raid's place; given again at PART_ORDER
                if now - (p.t or 0) >= PART_ORDER then
                    p.t = now
                    local tx, ty = p.x, p.y
                    if target ~= nil then
                        tx, ty = target.x, target.y
                        p.x, p.y = tx, ty
                    end
                    ai.move(alive, tx, ty, {forced = false, formation = true})
                end
                if g ~= nil then
                    g.x, g.y = p.x, p.y
                    g.way_t = now
                end
            end
        end
    end
    mem.parts = keep
end

-- ---------------------------------------------------------------------------------------------------------------
-- Home: the station

local function station(view, mem, memory)
    local tx, ty = view.town_x, view.town_y
    if tx < 0 then
        return nil
    end
    -- A SCENARIO'S DEFEND TARGET (the trigger's Modify AI Military Target, upstream scen_targets.c / stations.c
    -- SN_DEFEND): the scenario asks the player to hold these tiles, so while the force is home it stands at the one
    -- nearest the base (nearest the town's own land); out, the pushes go as below and it comes back here
    local sd = scen_defend(tx, ty)
    if sd ~= nil then
        if sd.x ~= mem.sd_x or sd.y ~= mem.sd_y then
            mem.sd_x, mem.sd_y = sd.x, sd.y
            print(string.format("scenario defend: the force holds at %d,%d", sd.x, sd.y))
        end
        return sd.x, sd.y
    end
    -- [territories.c AR_FRONT_TER, force_at_front] the force's home in the land front with the heaviest open
    -- border: its middle, toward the neighbour nobody of its side holds, and out of the danger
    if S.force_at_front ~= false and memory ~= nil then
        local tx2, ty2 = TV.front_station(view)
        if tx2 ~= nil and ai.danger(tx2, ty2) == 0 then
            return tx2, ty2
        end
    end
    -- [fronts.c] armies.c ar_home: the first front's station (its tower nearest the heaviest front, FA_BEHIND back
    -- towards the base) when it is out of danger; else as below
    if memory ~= nil then
        local sx, sy = FR.station(memory, 1)
        if sx ~= nil and ai.danger(sx, sy) == 0 then
            return sx, sy
        end
    end
    -- the own tower nearest the front, 3 tiles back towards the town
    local fx, fy = mem.front_x or 0, mem.front_y or 0
    local best, bd = nil, nil
    local towers = ai.units{category = "building", armed = true, near = {tx, ty, 20}}
    for _, id in ipairs(towers) do
        local u = ai.unit(id)
        if u ~= nil and u.built and u.type ~= "b_town_center" and u.type ~= "b_capitol" then
            local along = (u.x - tx) * fx + (u.y - ty) * fy
            if bd == nil or along > bd then
                best, bd = u, along
            end
        end
    end
    if best ~= nil and bd ~= nil and bd > 0 then
        local len = isqrt(fx * fx + fy * fy)
        if len > 0 then
            return best.x - fx * 3 // len, best.y - fy * 3 // len
        end
        return best.x, best.y
    end
    return tx, ty
end

-- ---------------------------------------------------------------------------------------------------------------
-- Training

local function train(view, memory, mem, order, budget)
    if view.time - (mem.train_t or 0) < 10000 or view.town_x < 0 then
        return mem.plan
    end
    mem.train_t = view.time
    local e = view.epoch
    local target = 6 + S.home_guard * e
    -- defence.c home_guard: max(6 + 4 x epoch, home_guard_share x military room); the room from the cap upstream's
    -- unit_limit means (the game's cap that follows the human's population, about 166 in its games): here the
    -- lobby's limit (400) stands in the view, so the cap is home_guard_cap at least and the own population when
    -- larger, never above the lobby's (ENGINE: see settings.lua)
    local cap = math.min(view.population_cap, math.max(S.home_guard_cap, view.population))
    local room = cap * (100 - S.citizen_share) // 100 * S.home_guard_share // 100
    target = math.max(target, room)
    if memory.eco ~= nil and memory.eco.recovering and view.threat_strength == 0 then
        return nil   -- RECOVERY: no soldiers unless enemy soldiers are in the base
    end
    if S.early_army and e == 0 then
        -- the first epoch's soldiers only once enemy soldiers have shown up (the threats seen, or a raid answered):
        -- a quiet map keeps the owner's opening, a raided one gets upstream's alternative
        if view.threat_strength > 0 or (mem.raids or 0) > 0 then
            mem.threat_seen_t = view.time
        end
        target = (mem.threat_seen_t ~= nil and view.time >= 300000) and (S.early_soldiers or 0) or 0
        if target == 0 then
            return nil
        end
    end
    -- soldiers at home: the force's members within HOME_SCAN of the base, and those coming
    local home = 0
    local force = G.role(memory, "force")
    local tx, ty = view.town_x, view.town_y
    if force ~= nil then
        for _, id in ipairs(force.units) do
            local u = ai.unit(id)
            if u ~= nil and d2(u.x, u.y, tx, ty) <= HOME_SCAN * HOME_SCAN then
                home = home + 1
            end
        end
    end
    local coming = 0
    for _, c in ipairs(view.costs) do
        if c.military and not c.building and not SHIP_PRODUCERS[c.producer or ""] then
            coming = coming + c.requested + c.in_production
        end
    end
    home = home + coming
    local want = {}
    if home >= target then
        mem.plan = {producer = mem.last_producer, busy = false, wants = want}
        return mem.plan
    end
    -- [army.c CITIZENS FIRST, 7a17182] while citizens are missing, the food of the next 4 of them is held from the
    -- soldiers' orders (the player's game: 1 citizen bringing 15 food a minute, every 30 of it a soldier's, the
    -- bank never at a citizen's 50 - the AI trained soldiers instead of citizens)
    local avail = budget.avail
    if S.citizens_first ~= false and not ((memory.army or {}).shelf or {}).want then
        -- (citizens on the shelf are not missing: their room is the army's, bunker.c)
        local miss = (budget.citizens_wanted or 0) - view.citizens
        if miss > 0 then
            local cc = V.cost(view, "citizen")
            local hold = math.min(miss, 4) * (cc ~= nil and cc.cost.food or 50)
            if avail.food > view.stock.food - hold then
                local copy = {}
                for r, v in pairs(avail) do
                    copy[r] = v
                end
                copy.food = math.max(view.stock.food - hold, 0)
                avail = copy
            end
        end
    end
    local pick, n = M.pick_soldier(view, avail, math.min(target - home, 5))
    -- [armies.c ar_fill_type] TRAINING BY NEED: what the enemy it expects makes worth most, when one pays
    if S.train_by_need then
        local own_ids = ai.units{category = "soldier"}
        local by, bn = M.pick_by_need(view, avail, own_ids, memory, tx, ty)
        if by ~= nil and bn > 0 then
            pick, n = by, math.min(bn, target - home, 5)
            if view.time - (mem.need_log or 0) >= 60000 then
                mem.need_log = view.time
                print(string.format("train by need type=%s own=%d want=%d", by.type, #own_ids, n))
            end
        end
    end
    -- [savings.c] SAVING FIRST: a type the budget refused is saved for while its money grows (sv_want/sv_type)
    local saved = SV.type(view, memory, SV.ARMY)
    if saved ~= nil then
        local c = V.cost(view, saved)
        if c ~= nil and SV.may(view, memory, SV.ARMY, saved, c.cost, avail) then
            pick = c
            n = math.min(target - home, 5)
        end
    end
    -- [metal.c] best_per_metal: the soldier asked for (the strongest affordable) is trained as the one that does most
    -- against the enemy army known per gold + iron, when that one is 25% better (mt_choose; the budget pays as before)
    do
        local alt, an = MT.choose(view, memory, pick, avail, view.stock, budget.hold or {}, math.min(target - home, 5))
        if alt ~= nil then
            pick, n = alt, an
        end
    end
    if pick ~= nil and not SV.may(view, memory, SV.ARMY, pick.type, pick.cost, avail) then
        pick = nil   -- the money is the saving's, not another kind's
    end
    if pick == nil then
        -- [savings.c] SAVING FIRST: the strongest soldier is wanted and its money saved for rather than a cheaper
        -- one now; the workers gather for it (the stock is measured against its whole price)
        local rich = {food = 1e9, wood = 1e9, stone = 1e9, gold = 1e9, iron = 1e9}
        local want_pick, want_n = M.pick_soldier(view, rich, math.min(target - home, 5))
        if want_pick ~= nil and want_n > 0 then
            local f = SV.fraction(view, avail, want_pick.type)
            if SV.want(view, memory, SV.ARMY, want_pick.type, f, view.threat_strength > 0) then
                for _, r in ipairs(V.resources) do
                    want[r] = want_pick.cost[r] * want_n
                end
                mem.plan = {producer = want_pick.producer, busy = true, wants = want}
                return mem.plan
            end
        end
        -- what the cheapest soldier costs: the workers gather for it
        local cheap = nil
        for _, c in ipairs(view.costs) do
            if c.military and not c.building and c.producer ~= nil and not SHIP_PRODUCERS[c.producer]
                    and (cheap == nil or V.sum(c.cost) < V.sum(cheap.cost)) then
                cheap = c
            end
        end
        if cheap ~= nil then
            for _, r in ipairs(V.resources) do
                want[r] = cheap.cost[r] * math.min(target - home, 5)
            end
        end
        -- [metal.c] MIX counts what the refused order was short of (the cheapest soldier's price against the account)
        MT.note_short(view, memory, cheap ~= nil and cheap.cost or nil, avail)
        mem.plan = {producer = mem.last_producer, busy = false, wants = want}
        return mem.plan
    end
    MT.note_short(view, memory, nil, avail)   -- [metal.c] the minute's window rolls
    -- the producers' queues: train_queue at most each
    local b = V.buildings(view, pick.producer)
    local busy = b ~= nil and b.finished > 0 and pick.requested + pick.in_production >= S.train_queue * b.finished
    if not busy then
        n = math.min(n, S.train_queue * (b and b.finished or 1) - pick.requested - pick.in_production)
        if n > 0 then
            order({verb = "train", type = pick.type, n = n})
            SV.bought(view, memory, pick.type)   -- [savings.c] the saving's type bought: its hold is over
            mem.last_producer = pick.producer
            mem.trained = (mem.trained or 0) + n
        end
    end
    for _, r in ipairs(V.resources) do
        want[r] = pick.cost[r] * math.max(target - home - n, 0)
    end
    mem.plan = {producer = pick.producer, busy = busy, wants = want}
    return mem.plan
end

-- ---------------------------------------------------------------------------------------------------------------
-- The force

-- the enemy building known nearest a tile (the memory), the enemy's drop sites and towers like any other
local function nearest_building(x, y, r)
    local list = ai.memory{buildings = true, near = {x, y, r}, limit = 8}
    for _, m in ipairs(list) do
        if not AT.is_wall(m.type) then   -- [attack.c] never a wall piece (a gap is the breach's business)
            return m
        end
    end
    return nil
end

-- TAKE MINES' crew: a drop site whose mines are within reach (towns.c tn_mine_drop: a mineral within 10 tiles)
local DROP_SITES = {b_town_center = true, b_capitol = true, b_settlement = true}
local function drop_with_mines(x, y)
    if x == nil or y == nil then
        return false
    end
    for _, kind in ipairs({"stone", "gold", "iron"}) do
        if #ai.resources{kind = kind, near = {x, y, 10}, limit = 4} > 0 then
            return true
        end
    end
    return false
end

-- the force beats the enemy at d by pct?
local function beats(own, x, y, pct)
    local foe = enemy_at(x, y, SG_FOE)
    return own * 100 >= foe * pct, foe
end

-- the way to a destination: the route round the danger; the staging point is the last waypoint whose cell shows no
-- threat; the attack-move goes from there
local function march(view, mem, force, x, y)
    local cx, cy = force.cx or view.town_x, force.cy or view.town_y
    local path = ai.route(cx, cy, x, y, {avoid = S.ar_route_avoid, avoid_lost = S.ar_route_avoid_lost})
    local stage_x, stage_y = nil, nil
    if path ~= nil then
        for k = 1, #path - 1 do
            if ai.danger(path[k][1], path[k][2]) == 0 then
                stage_x, stage_y = path[k][1], path[k][2]
            end
        end
    end
    mem.stage_x, mem.stage_y = stage_x or -1, stage_y or -1
    if stage_x ~= nil then
        -- the legs to the staging point as forced moves in formation (nothing fights on the way), then the
        -- attack-move; lib.groups moves the force on from there
        local legs = {}
        for k = 1, #path - 1 do
            legs[#legs + 1] = path[k]
            if path[k][1] == stage_x and path[k][2] == stage_y then
                break
            end
        end
        for k, w in ipairs(legs) do
            ai.move(force.units, w[1], w[2], {queue = k > 1, forced = true, formation = true})
        end
        ai.move(force.units, x, y, {queue = true, forced = false})
        force.way_t = view.time   -- lib.groups gives its own leg again only after MOVE_MS
        return #legs
    end
    return 0
end

local function go_home(view, memory, mem, force, why)
    local hx, hy = mem.home_x or view.town_x, mem.home_y or view.town_y
    if mem.raid_x ~= nil and mem.raid_x >= 0 and why ~= "raid_over" then
        mem.raid_cool = view.time + 120000
        mem.raid_cx, mem.raid_cy = mem.raid_x, mem.raid_y
    end
    print(string.format("force home why=%s units=%d str=%d", why, #force.units, force.strength or 0))
    G.retreat(view, memory, force, hx, hy)
    -- the convoy: the move in formation, the fast wait for the slow
    ai.move(force.units, hx, hy, {forced = true, formation = true})
    force.way_t = view.time
    -- [attack.c] the breach is over (breach_note -1), the focus with it; the siege's shelling stops
    AT.breach_forget(mem)
    force.focus_x, force.focus_y = -1, -1
    mem.shell = {}
    mem.out = false
    mem.losing = 0
    mem.out_hp = 0
    mem.raid_x, mem.raid_y = -1, -1
    mem.back_t = view.time   -- [armies.c det] the force came home: a site asked of it waits AR_DET_PAUSE
    TW.crew_release(memory, hx, hy)   -- [towns.c 256] the crew goes home with it
end

-- the force's hit points now
local function force_hp(force)
    local cols = ai.get(force.units, {"hp"})
    local hp = 0
    for k = 1, #force.units do
        hp = hp + (cols.hp[k] or 0)
    end
    return hp
end

local function force_step(view, memory, mem, order)
    local tx, ty = view.town_x, view.town_y
    if tx < 0 then
        return
    end
    local hx, hy = station(view, mem, memory)
    mem.home_x, mem.home_y = hx, hy
    local force = G.role(memory, "force")
    local free = G.free_soldiers(tx, ty)
    if S.front_guards == true then
        free = TW.leave_front_guards(view, memory, free)
    end
    -- every land soldier (but the scouts) is the force's
    if #free > 0 then
        if force == nil then
            force = G.create(memory, {task = "defend", role = "force", x = hx, y = hy, radius = S.ar_home_r,
                                      home_x = hx, home_y = hy})
        end
        if not mem.out then
            G.add(memory, force, free)
        end
    end
    if force == nil then
        return
    end
    mem.home_x, mem.home_y = hx, hy
    if mem.out then
        -- [mass.c] trained while the force is out: they gather at home (a defend group of their own that is folded
        -- in); with army_mass GATHER at the rally by the towers, released together as a group
        MS.gather(view, memory, mem, force, G.role(memory, "wait"), free)
    end
    local wait = G.role(memory, "wait")
    if wait ~= nil and not mem.out then
        G.add(memory, force, wait.units)
        G.disband(memory, wait)
    end
    force.home_x, force.home_y = hx, hy
    -- [armies.c SCOUTING] a soldier looks at the home land nearest the enemy it knows when none was seen for a while
    DT.scout_tick(view, memory, mem, force)
    local now = view.time
    local own = force.strength or 0
    -- the attack time
    if mem.next_attack == nil then
        mem.next_attack = (S.attack_first_min + ai.random(0, S.attack_first_max - S.attack_first_min)) * 60000
    end
    if mem.out then
        -- out: a push or a raid answer
        local cx, cy = force.cx or hx, force.cy or hy
        if force.task == "defend" then   -- the retreat ended: home
            mem.out = false
            return
        end
        -- [towns.c 256] the crew walks behind the force's middle on the side of home
        if force.task == "attack" then
            TW.crew_follow(memory, cx, cy, hx, hy, now)
        end
        if mem.raid_x ~= nil and mem.raid_x >= 0 then
            -- the raid answered: home once no enemy fighter is seen there
            local foes = ai.seen{enemy = true, armed = true, near = {mem.raid_x, mem.raid_y, S.ar_raid_r}}
            local fighters = 0
            for _, id in ipairs(foes) do
                local u = ai.unit(id)
                if u ~= nil and u.category == "soldier" then
                    fighters = fighters + 1
                end
            end
            if fighters == 0 then
                go_home(view, memory, mem, force, "raid_over")
                return
            end
        end
        if now - (mem.judge_t or 0) < S.ar_judge_every then
            return
        end
        mem.judge_t = now
        -- the judge: the force against the enemy at its middle and at its destination, the lesser
        local foe_mid = enemy_at(cx, cy, 12)
        local foe_dest = enemy_at(force.x, force.y, SG_FOE)
        local foe = math.max(foe_mid, foe_dest)
        local hp = force_hp(force)
        if (mem.out_hp or 0) > 0 and hp * 100 < mem.out_hp * (100 - S.ar_bleed_pct) then
            go_home(view, memory, mem, force, "bled")
            return
        end
        if foe > 0 and own * 100 < foe * S.ar_back_pct then
            mem.losing = (mem.losing or 0) + 1
            if mem.losing >= 2 then
                go_home(view, memory, mem, force, "losing")
                return
            end
        else
            mem.losing = 0
        end
        if mem.raid_x ~= nil and mem.raid_x >= 0 then
            return   -- a raid answered: no next building
        end
        -- the destination reached and nothing of the enemy's there: the next building nearest the middle
        local here = false
        for _, id in ipairs(force.units) do
            local u = ai.unit(id)
            if u ~= nil and d2(u.x, u.y, force.x, force.y) <= S.ar_done * S.ar_done then
                here = true
                break
            end
        end
        if here or force.state == "arrived" then
            local left = ai.seen{enemy = true, near = {force.x, force.y, S.ar_done}}
            local standing = false
            for _, id in ipairs(left) do
                local u = ai.unit(id)
                -- [attack.c] a wall piece standing is no target left (the breach segment down: on to the objective)
                if u ~= nil and u.category == "building" and not AT.is_wall(u.type) then
                    standing = true
                end
            end
            if not standing then
                -- [attack.c] the next building: the target's objective (forces.c), else wave_retarget's choice
                local nextb = AT.next_target(mem, force.target, cx, cy)
                if nextb == nil then
                    go_home(view, memory, mem, force, "nothing_known")
                    return
                end
                local ok = beats(own, nextb.x, nextb.y, S.ar_go_pct)
                if not ok then
                    go_home(view, memory, mem, force, "next_too_strong")
                    return
                end
                -- [attack.c] the entry point: the weak spot, the breach
                local entry = AT.entry(mem, cx, cy, nextb)
                force.x, force.y = entry.x, entry.y
                force.focus_x, force.focus_y = entry.focus_x, entry.focus_y
                force.target = nextb.player
                force.way_t = 0
                mem.pushes_next = (mem.pushes_next or 0) + 1
                print(string.format("force next to=%d,%d player=%d weak=%s breach=%s", entry.x, entry.y, nextb.player,
                    tostring(entry.weak), tostring(entry.breach)))
                march(view, mem, force, entry.x, entry.y)
            end
        end
        return
    end
    -- [skirmish.c] THE BAIT: the party's chasers near home - the force goes at them as at a raid (home again when
    -- they are cleared)
    local bait = SK.bait(mem, now)
    if bait ~= nil then
        force.task = "attack"
        force.target = 0
        force.x, force.y = bait.x, bait.y
        force.way_t = 0
        force.aims = {}
        mem.out = true
        mem.raid_x, mem.raid_y = bait.x, bait.y
        mem.out_hp = force_hp(force)
        mem.losing = 0
        mem.raids = (mem.raids or 0) + 1
        print(string.format("force bait_answer at=%d,%d n=%d own=%d", bait.x, bait.y, bait.n, own))
        ai.move(force.units, bait.x, bait.y, {forced = false, formation = true})
        force.way_t = now
        return
    end
    -- at home: a raid answered (armies.c: every AR_RAID_EVERY with AR_MIN_RAID soldiers, the raider nearest home with
    -- a band of ar_raid_band enemy fighters within ar_raid_r of an own building, or one hitting ours, seen there twice
    -- running (within AR_RAID_SAME of the last look); the force goes when it beats the enemy there by raid_answer)
    if now - (mem.raid_t or 0) >= 4000 and #force.units >= 3 then
        mem.raid_t = now
        local raiders = ai.seen{enemy = true, armed = true, category = "soldier", near = {hx, hy, S.ar_raid_reach}}
        local rx, ry, rn, rplayer, rd = nil, nil, 0, 0, nil
        if #raiders > 0 then
            local cols = ai.get(raiders, {"x", "y", "player"})
            for k = 1, #raiders do
                local x, y = cols.x[k], cols.y[k]
                if x ~= nil then
                    local d = d2(x, y, hx, hy)
                    if rd == nil or d < rd then
                        local own_b = ai.units{category = "building", near = {x, y, S.ar_raid_r}, limit = 1}
                        if #own_b > 0 then
                            local band = ai.seen{enemy = true, armed = true, category = "soldier", near = {x, y, S.ar_raid_r}}
                            local hitting = false
                            for _, id in ipairs(band) do
                                hitting = hitting or (mem.hit_by[id] == true)
                            end
                            if #band >= S.ar_raid_band or hitting then
                                rx, ry, rn, rplayer, rd = x, y, #band, cols.player[k], d
                            end
                        end
                    end
                end
            end
        end
        local again = rx ~= nil and (mem.raid_c_t or 0) > 0 and now - mem.raid_c_t <= 8000
            and d2(rx, ry, mem.raid_cx or -1000, mem.raid_cy or -1000) <= 10 * 10
        mem.raid_cx, mem.raid_cy = rx or -1000, ry or -1000
        mem.raid_c_t = rx ~= nil and now or 0
        if again then
            local foe_there = enemy_at(rx, ry, 12)
            local need = math.max(S.ar_back_pct, S.raid_answer)
            if own * 100 >= foe_there * need then
                -- RAID PARTIES: the nearest members at home that beat the raiders by PART_PCT, never fewer than
                -- the raid's band and 3; only when they are not the whole force (else the whole force goes)
                if S.raid_parties ~= false and #force.units > 3 and not part_at(mem, rx, ry) then
                    local home_ids = {}
                    for _, id in ipairs(force.units) do
                        local u = ai.unit(id)
                        if u ~= nil and u.inside == nil and d2(u.x, u.y, hx, hy) <= HOME_SCAN * HOME_SCAN then
                            home_ids[#home_ids + 1] = {id = id, d = d2(u.x, u.y, rx, ry), s = (u.hp or 0) * (u.attack or 0)}
                        end
                    end
                    table.sort(home_ids, function(a, b)
                        return a.d < b.d
                    end)
                    local want = math.max(S.ar_raid_band or 3, PART_MIN)
                    local need_s = foe_there * PART_PCT // 100
                    local sum, pick = 0, {}
                    for _, e in ipairs(home_ids) do
                        pick[#pick + 1] = e.id
                        sum = sum + e.s
                        if #pick >= want and sum >= need_s then
                            break
                        end
                    end
                    if #pick >= want and sum >= need_s and #pick < #home_ids then
                        local g = G.create(memory, {task = "attack", role = "raid", manual = true, x = rx, y = ry,
                                                    radius = 6, home_x = hx, home_y = hy})
                        G.add(memory, g, pick)
                        ai.move(pick, rx, ry, {forced = false, formation = true})
                        g.way_t = now
                        mem.parts = mem.parts or {}
                        mem.parts[#mem.parts + 1] = {id = g.id, x = rx, y = ry, t = now, gone = 0}
                        mem.parts_sent = (mem.parts_sent or 0) + 1
                        mem.raids = (mem.raids or 0) + 1
                        print(string.format("raid party sent at=%d,%d n=%d own=%d foe=%d band=%d", rx, ry, #pick, sum, foe_there, want))
                        return
                    end
                end
                force.task = "attack"
                force.target = rplayer
                force.x, force.y = rx, ry
                force.way_t = 0
                force.aims = {}
                mem.out = true
                mem.raid_x, mem.raid_y = rx, ry
                mem.out_hp = force_hp(force)
                mem.losing = 0
                mem.raids = (mem.raids or 0) + 1
                print(string.format("force raid_answer at=%d,%d n=%d own=%d foe=%d", rx, ry, rn, own, foe_there))
                ai.move(force.units, rx, ry, {forced = false, formation = true})
                force.way_t = now
                return
            end
        end
    end
    -- the town threatened (enemy soldiers on the claimed land): the force holds the town, the claim range wide
    if view.threat_strength > 0 then
        force.radius = 12
        if force.task == "defend" and d2(force.x, force.y, tx, ty) > 36 then
            force.x, force.y = tx, ty   -- the town itself, not the station
            force.way_t = 0
        end
    else
        force.radius = S.ar_home_r
        if force.task == "defend" and (force.x ~= hx or force.y ~= hy) then
            force.x, force.y = hx, hy
            force.way_t = 0
        end
    end
    -- [armies.c det] THE SITES' MEMORY: a defended mine (a detachment failed at it, or towers cover it) is the
    -- force's without waiting for the attack time (ar_site_asked): AR_DET_MIN at home, asked every 30 s, AR_DET_PAUSE
    -- after the force came home
    local asked = nil
    if S.mine_raids and #force.units >= 30 and now - (mem.ask_t or 0) >= 30000 and now - (mem.back_t or 0) >= 180000 then
        mem.ask_t = now
        asked = DT.site_asked(view, mem, hx, hy)
    end
    -- the push at the attack time: the enemy building known nearest home, when the force beats what is there
    if asked ~= nil or (now >= mem.next_attack and #force.units >= S.ar_min_launch) then
        -- a scenario's attack target (the trigger's Modify AI Military Target, upstream scen_targets.c) is where the
        -- push goes first: the enemy building it knows nearest the target, else the usual nearest to home
        local scen = nil
        if ai.scen_targets ~= nil then
            for _, t in ipairs(ai.scen_targets()) do
                if t.attack then
                    scen = t
                    break
                end
            end
        end
        local target = asked or (scen ~= nil and nearest_building(scen.x, scen.y, 40)) or nearest_building(hx, hy, 200)
        if target == nil then
            mem.next_attack = now + 60000   -- nothing known yet: the scouts first
            return
        end
        -- [mass.c] WAIT: the land army against the strongest enemy army known; the attack time moved on while weaker
        if asked == nil and MS.wait(view, mem, ai.strength(ai.units{category = "soldier"})) then
            mem.next_attack = now + 20000
            return
        end
        local ok, foe = beats(own, target.x, target.y, S.ar_go_pct)
        if not ok then
            mem.waits = (mem.waits or 0) + 1
            mem.next_attack = now + 30000   -- the force grows; asked again in 30 s
            -- [skirmish.c, airstrike.c] the target found too strong: the skirmishers' and the bombers' position
            -- (a->strong, strong_t)
            mem.strong_x, mem.strong_y, mem.strong_t = target.x, target.y, now > 0 and now or 1
            if mem.waits % 10 == 1 then
                print(string.format("force wait own=%d foe=%d at=%d,%d", own, foe, target.x, target.y))
            end
            return
        end
        -- [llm_decide] the model may hold the push back
        if VC.decide(memory, "attack_" .. tostring(target.player), "Attack this player now?", true) ~= true then
            mem.next_attack = now + 30000
            return
        end
        -- [attack.c] the entry point (hook_asg_route): the weak spot of the target, the breach through a wall on the
        -- way; the breach segment is the force's focus, the leash holds its members out of known defences
        local entry = AT.entry(mem, force.cx or hx, force.cy or hy, target)
        force.task = "attack"
        force.target = target.player
        force.x, force.y = entry.x, entry.y
        force.focus_x, force.focus_y = entry.focus_x, entry.focus_y
        force.leash = S.attack_leash
        force.way_t = 0
        force.aims = {}
        mem.out = true
        mem.raid_x, mem.raid_y = -1, -1
        mem.out_hp = force_hp(force)
        mem.losing = 0
        mem.pushes = (mem.pushes or 0) + 1
        mem.next_attack = now + (S.attack_interval_min + ai.random(0, S.attack_interval_max - S.attack_interval_min)) * 60000
        local legs = march(view, mem, force, entry.x, entry.y)
        print(string.format("force push to=%d,%d player=%d own=%d foe=%d units=%d legs=%d stage=%d,%d weak=%s breach=%s",
            entry.x, entry.y, target.player, own, foe, #force.units, legs, mem.stage_x or -1, mem.stage_y or -1,
            tostring(entry.weak), tostring(entry.breach)))
        -- [towns.c 256] the push at a drop site by mines takes the citizens that found the town there
        if DROP_SITES[target.type] and drop_with_mines(target.x, target.y) then
            TW.crew_start(view, memory, hx, hy)
        end
        VC.say(memory, "push")
    end
end

-- ---------------------------------------------------------------------------------------------------------------
-- Muster (defence.c): the soldiers at home leave a base they cannot hold, gather beyond it and strike together

local function muster(view, memory, mem)
    if not S.muster or view.town_x < 0 or view.time - (mem.muster_t or 0) < 3000 then
        return
    end
    mem.muster_t = view.time
    local tx, ty = view.town_x, view.town_y
    local foes = ai.seen{enemy = true, armed = true, category = "soldier", near = {tx, ty, 22}}
    local force = G.role(memory, "force")
    if force == nil then
        return
    end
    local foe_str, fx, fy = 0, 0, 0
    local cols = ai.get(foes, {"x", "y", "hp", "attack"})
    for k = 1, #foes do
        if cols.hp[k] ~= nil then
            foe_str = foe_str + cols.hp[k] * (cols.attack[k] or 0)
            fx, fy = fx + cols.x[k], fy + cols.y[k]
        end
    end
    local own, own_ids = 0, {}
    for _, id in ipairs(force.units) do
        local u = ai.unit(id)
        if u ~= nil and d2(u.x, u.y, tx, ty) <= 35 * 35 then
            own = own + u.hp * (u.attack or 0)
            own_ids[#own_ids + 1] = id
        end
    end
    local towers = ai.units{category = "building", armed = true, built = true, near = {tx, ty, 22}}
    own = own + ai.strength(towers)
    for _, id in ipairs(towers) do
        own_ids[#own_ids + 1] = id
    end
    -- [ai_base] fight_estimate: the two sides compared with stats.lua's estimate (st_ratio), else summed hit points x
    -- attack. A side's ratio is own over the enemy on both scales (the estimate's time ratio is such a ratio)
    local estimate = S.fight_estimate
    local ST = estimate and require("ageofai.stats") or nil
    local function stand(ids, measure)
        if estimate then
            return ST.ratio(ids, foes)
        end
        return foe_str > 0 and measure / foe_str or 1e6
    end
    if estimate and #foes >= 1 then
        -- the muster's own side counts the citizens too (stats.c st_counts: soldiers, citizens, shooting buildings)
        for _, id in ipairs(ai.units{category = "citizen", near = {tx, ty, 35}, limit = 64}) do
            own_ids[#own_ids + 1] = id
        end
    end
    if mem.mustering then
        local rally = G.role(memory, "rally")
        if rally == nil then
            mem.mustering = false
            return
        end
        local end_at = estimate and 1.0 or S.muster_ratio / 100
        if #foes < 3 or (foe_str > 0 and stand(own_ids, own) >= end_at) then
            -- the enemy gone or beatable: the soldiers go back to the force
            G.add(memory, force, rally.units)
            G.disband(memory, rally)
            mem.mustering = false
            mem.muster_cool = view.time + 30000
            print("muster end")
            return
        end
        if stand(rally.units, rally.strength or 0) >= S.muster_strike / 100 and #rally.units > 0 then
            G.add(memory, force, rally.units)
            G.disband(memory, rally)
            mem.mustering = false
            mem.muster_cool = view.time + 60000
            force.task = "defend"
            force.x, force.y = tx, ty
            force.radius = 22
            print(string.format("muster strike own=%d foe=%d", rally.strength or 0, foe_str))
        end
        return
    end
    if view.time < (mem.muster_cool or 0) or mem.out then
        return
    end
    if #foes >= S.muster_enemies and stand(own_ids, own) < (estimate and 0.5 or 100 / S.muster_ratio) then
        fx, fy = fx // #foes, fy // #foes
        local dx, dy = tx - fx, ty - fy
        local len = isqrt(dx * dx + dy * dy)
        if len < 1 then
            dx, dy, len = 1, 0, 1
        end
        local rx, ry = tx + dx * S.muster_out // len, ty + dy * S.muster_out // len
        local map = ai.map()
        rx = math.max(2, math.min(rx, map.width - 3))
        ry = math.max(2, math.min(ry, map.height - 3))
        local rally = G.create(memory, {task = "defend", role = "rally", x = rx, y = ry, radius = 8})
        local home = {}
        for _, id in ipairs(force.units) do
            local u = ai.unit(id)
            if u ~= nil and d2(u.x, u.y, tx, ty) <= 35 * 35 then
                home[#home + 1] = id
            end
        end
        G.add(memory, rally, home)
        ai.move(rally.units, rx, ry, {forced = true, formation = true})
        rally.way_t = view.time
        mem.mustering = true
        mem.musters = (mem.musters or 0) + 1
        print(string.format("muster start foes=%d foe=%d own=%d rally=%d,%d", #foes, foe_str, own, rx, ry))
    end
end

-- ---------------------------------------------------------------------------------------------------------------
-- Scouting: one soldier explores from scout_at (again when lost, scouts_max in all); a look at the enemy's base
-- every LOOK_EVERY once it is known

local function scouts(view, memory, mem)
    local scout = G.role(memory, "scout")
    if scout ~= nil and scout.state == "done" then
        G.disband(memory, scout)
        scout = nil
    end
    local force = G.role(memory, "force")
    if scout == nil and view.time >= S.scout_at and (mem.scouts or 0) < S.scouts_max and force ~= nil
            and #force.units > 1 and not mem.out then
        local g = G.create(memory, {task = "scout", role = "scout"})
        if G.recruit(memory, g, 1, {from = force, x = view.town_x, y = view.town_y}) == 0 then
            G.disband(memory, g)
        else
            mem.scouts = (mem.scouts or 0) + 1
        end
    end
end

-- ---------------------------------------------------------------------------------------------------------------
-- The step

function M.step(view, memory, orders, budget, events)
    memory.army = memory.army or {}
    local mem = memory.army
    -- the own units attacked since the last step, by a seen attacker (a raid: one of them attacking ours)
    mem.hit_by = {}
    for _, e in ipairs(events or {}) do
        if e.kind == "attacked" and e.attacker ~= nil then
            mem.hit_by[e.attacker] = true
        end
    end
    -- TAKE MINES (towns.c 256): an enemy drop site ours just razed with the force attacking there becomes a town
    if (S.towns or 0) & 256 ~= 0 then
        for _, e in ipairs(events or {}) do
            if e.kind == "died" and (e.type == "b_town_center" or e.type == "b_capitol" or e.type == "b_settlement") then
                local k = e.killer ~= nil and ai.unit(e.killer) or nil
                if k ~= nil and k.player == (view.player or 0) then
                    local force = G.role(memory, "force")
                    if force ~= nil and force.x ~= nil and force.task == "attack" then
                        require("ageofai.towns").claim(view, memory, force.x, force.y)
                    end
                end
            end
        end
    end
    local function order(o)
        orders[#orders + 1] = o
    end
    ai.config{memory_ms = S.fight_memory_ms}
    -- the front (econ's), for the station
    local E = require("ageofai.econ")
    local fx, fy, len = E.front(view, memory.eco or {})
    mem.front_x, mem.front_y = fx, fy
    local plan = train(view, memory, mem, order, budget)
    T.siege(view, mem, order, budget)
    -- the counter-fire's committed units: the groups leave them alone
    G.committed = {}
    for _, id in ipairs(ai.keys(mem.cf or {})) do
        if mem.cf[id] > view.time then
            G.committed[id] = true
        end
    end
    -- [attack.c] the siege shelling from its firing position (siege_tick): committed too
    T.siege_fire(view, mem, G.role(memory, "force"))
    for _, id in ipairs(ai.keys(mem.shell or {})) do
        if mem.shell[id] > view.time then
            G.committed[id] = true
        end
    end
    -- [armies.c RAID PARTIES] the parts of the force out answer their raid on their own (the dead dropped, the
    -- cleared and the losing back into the force)
    parties(view, memory, mem, G.role(memory, "force"), mem.home_x or view.town_x, mem.home_y or view.town_y, view.time)
    muster(view, memory, mem)
    if not mem.mustering then
        force_step(view, memory, mem, order)
    end
    -- [armies.c det, skirmish.c, mass.c] after the force: the detachments and the raiders, the skirmishers' party
    -- and spotter (the shooters' spots from this step's attacked events), the tether and the summary
    SK.note_hits(mem, events, view.time)
    if not mem.mustering then
        local force = G.role(memory, "force")
        DT.step(view, memory, mem, force, order, budget)
        SK.step(view, memory, mem, force, order)
        MS.tether(view, mem, force)
        MS.report(view, memory, mem, force)
    end
    scouts(view, memory, mem)
    NV.step(view, memory, orders, budget, G.role(memory, "force"), events)
    G.step(view, memory)
    if view.time % 60000 < 1000 then
        local force = G.role(memory, "force")
        local at = mem.at or {}
        print(string.format("army force=%d out=%s next_attack=%d pushes=%d raids=%d musters=%d trained=%d mil=%d/%d/%d/%d/%d weak=%d breach=%d/%d retarget=%d leashed=%d shells=%d parts=%d/%d",
            force and #force.units or 0, tostring(mem.out or false), (mem.next_attack or 0) // 60000, mem.pushes or 0,
            mem.raids or 0, mem.musters or 0, mem.trained or 0, memory.eco.mil.food or 0, memory.eco.mil.wood or 0,
            memory.eco.mil.stone or 0, memory.eco.mil.gold or 0, memory.eco.mil.iron or 0, at.weak_spots or 0,
            at.breaches or 0, at.breach_none or 0, at.retargets or 0, force and (force.leashed or 0) or 0, mem.shells or 0,
            mem.parts_sent or 0, mem.parts_home or 0))
    end
    return plan
end

return M
