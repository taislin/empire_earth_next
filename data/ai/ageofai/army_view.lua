-- Age of AI port, the army view (upstream dll/ai/army_view.c; UPSTREAM has the map and the licence: GPL-3.0,
-- Grille and the Age of AI contributors). require("ageofai.army_view").
--
-- WHAT AN ARMY IS, SUMMED FROM ITS MEMBERS (upstream step 1): the deciding parts read one army instead of its members.
-- The force (army.lua's group, else the land soldiers) is summed: members, those aboard a transport, hit points now
-- and at full, the longest reach, the slowest and the mean speed, the middle and the spread, siege/rams/ranged. What
-- it is good against is its damage a second at an enemy type: attack x the hit table's factor at that type (ai.damage,
-- a percent) over the reload plus the fight's shot overhead (2 s), summed over its types. Upstream lists it at a
-- family; this engine's ai.class gives a type's family but no type of a family to aim at, so the line aims at the
-- enemy types the AI knows (the memory) - the same answer, at the actual enemies. Armour is the target's, not the
-- army's, as upstream.
--
-- THE ENEMY'S ARMIES (upstream step 5): what the AI knows of its enemies' forces, from the memory (enemy mobile units
-- seen within 10 minutes): per owner and field (land/sea/air/space), members within AVE_LINK (10) of another on the
-- same land (ships: the same sea; aircraft anywhere) are one army - linked one by one, so a column on the march stays
-- one. Each is summed with its owner's class data (the port has the AI's own upgrades only: base class stats for
-- another player's units, a deviation) and has its newest sighting.
--
-- WHAT THE ENEMY FIELDS, WHAT IT HAS SEEN (upstream step 6, partly): per AI and enemy, by type, the most units of the
-- type it knew of at once (its memory, fading with AVX_HALF), and the most of the AI's own military units that stood
-- within AVX_SEEN (10) of an enemy unit it saw now, fading alike. NOT PORTED: the counters (what the enemy will train
-- against what it saw): the game's offer to another player (priority.c's prio_buildable over its civilization, epoch
-- and tree) is not exposed to the script, so there is no faithful answer. Nothing decides on the view yet, as
-- upstream's steps 1 and 5; the line is the log.
--
-- Cost: once a minute (AV_EVERY), a pass over the memory (512 records at most) and the own soldiers for the seen
-- counts; the pure parts (summary, armies) take plain tables and do no ai calls.
local G = require("lib.groups")
local S = require("ageofai.settings")
local F = require("ageofai.fleet")   -- [fleet.c] the fight estimate (fleet_need)

local M = {}

M.LINK = 10             -- AVE_LINK: tiles within which members on one land/sea are one army
M.HALF = 1200000        -- AVX_HALF: the fields'/seen counts' fading half-life (ms)
M.SEEN = 10             -- AVX_SEEN: tiles an enemy must be to have "seen" an own soldier
M.KEEP = 600000         -- intel.c: a mobile unit is remembered this long
M.SHOT_OVERHEAD = 2.0   -- stats.c ST_SHOT_OVERHEAD: a shot in a fight takes the reload plus this
M.EVERY = 60000         -- the line once a minute
M.LIMIT = 512           -- the memory records a look reads (upstream's 4096 at most; the linking is square)

local AVF = {land = 1, sea = 2, air = 4, space = 8}
M.AVF = AVF

local function d2(x1, y1, x2, y2)
    local dx, dy = x1 - x2, y1 - y2
    return dx * dx + dy * dy
end

local function fade(v, dt)
    -- upstream's arithmetic fade: 1 / (1 + dt x ln2 / half), every machine the same
    return v / (1.0 + dt * (0.6931 / M.HALF))
end

-- ---------------------------------------------------------------------------------------------------------------
-- The summary (av_add_one/av_done over plain member records)

-- the middle, spread, speed, reach and counts of the members (those aboard count, but not their place)
function M.summary(members)
    local s = {n = 0, aboard = 0, siege = 0, rams = 0, ranged = 0, hp = 0, hp_full = 0, reach = 0, slowest = 0,
               speed = 0, mid_x = -1, mid_y = -1, spread = 0, cnt = {}, types = {}, by_type = {}}
    local ashore, sx, sy, sxx, syy, ssp = 0, 0, 0, 0, 0, 0
    for _, m in ipairs(members or {}) do
        local hp = m.hp or 0
        if hp > 0 then
            s.n = s.n + 1
            s.hp = s.hp + hp
            s.hp_full = s.hp_full + (m.hp_max or hp)
            local reach = m.range or 0
            if reach > s.reach then
                s.reach = reach
            end
            if reach >= 2.0 then
                s.ranged = s.ranged + 1
            end
            local sp = m.speed or 0
            if sp > 0 and (s.slowest <= 0 or sp < s.slowest) then
                s.slowest = sp
            end
            ssp = ssp + sp
            if m.siege then
                s.siege = s.siege + 1
            end
            if m.ram then
                s.rams = s.rams + 1
            end
            if m.aboard then
                s.aboard = s.aboard + 1
            else
                ashore = ashore + 1
                sx, sy = sx + m.x, sy + m.y
                sxx = sxx + m.x * m.x
                syy = syy + m.y * m.y
            end
            local c = s.cnt[m.type] or 0
            if c == 0 then
                s.types[#s.types + 1] = m.type
                s.by_type[m.type] = m
            end
            s.cnt[m.type] = c + 1
        end
    end
    if ashore > 0 then
        local mx, my = sx / ashore, sy / ashore
        s.mid_x, s.mid_y = math.floor(mx), math.floor(my)
        local v = sxx / ashore - mx * mx + syy / ashore - my * my
        s.spread = v > 0 and math.sqrt(v) or 0
    end
    s.speed = s.n > 0 and ssp / s.n or 0
    return s
end

-- the summary's damage a second at `target` (a type): attack x the hit factor at it over the reload + the overhead
function M.damage(s, target, damage_of)
    local out = 0
    for _, t in ipairs(s.types or {}) do
        local m = s.by_type[t]
        local pct = damage_of(t, target) or 0
        if pct > 0 then
            out = out + s.cnt[t] * (m.atk or 0) * pct / 100.0 / ((m.reload or 0) + M.SHOT_OVERHEAD)
        end
    end
    return out
end

-- ---------------------------------------------------------------------------------------------------------------
-- Grouping the known enemies into armies (av_enemy_build over plain records)

-- records: {player, field, area, x, y, hp, ...}; groups of records linked within M.LINK on one player, field and area
-- (both nowhere known: linked too)
function M.armies(records)
    local buckets, order = {}, {}
    for _, r in ipairs(records or {}) do
        local key = tostring(r.player) .. ":" .. tostring(r.field) .. ":" .. tostring(r.area)
        local b = buckets[key]
        if b == nil then
            b = {}
            buckets[key] = b
            order[#order + 1] = key
        end
        b[#b + 1] = r
    end
    local out = {}
    for _, key in ipairs(order) do
        local b = buckets[key]
        local up = {}
        for i = 1, #b do
            up[i] = i
        end
        local function root(i)
            while up[i] ~= i do
                up[i] = up[up[i]]
                i = up[i]
            end
            return i
        end
        for i = 1, #b do
            for j = i + 1, #b do
                local a, c = b[i], b[j]
                local linked = (a.x < 0 and c.x < 0)
                if a.x >= 0 and c.x >= 0 then
                    linked = d2(a.x, a.y, c.x, c.y) <= M.LINK * M.LINK
                end
                if linked then
                    local ra, rb = root(i), root(j)
                    if ra ~= rb then
                        if ra < rb then
                            up[rb] = ra
                        else
                            up[ra] = rb
                        end
                    end
                end
            end
        end
        local groups = {}
        for i = 1, #b do
            local r = root(i)
            local g = groups[r]
            if g == nil then
                g = {}
                groups[r] = g
                out[#out + 1] = g
            end
            g[#g + 1] = b[i]
        end
    end
    return out
end

-- ---------------------------------------------------------------------------------------------------------------
-- THE FLEET BY NEED (army_view.c fleet_need_pick, off upstream)

-- the warship whose 1000 resources' worth adds most to the fleet's fight estimate against the enemy fleet expected;
-- plain records (own/enemy: {type, hp}; a candidate's hp and cost are the callbacks'): the test's. nil: no enemy
function M.fleet_pick(own, enemy, candidates, cost_of, hp_of, mix, ratio_of)
    if enemy == nil or #enemy == 0 then
        return mix
    end
    ratio_of = ratio_of or function(a, b) return F.ratio_of(a, b) end
    local r0 = ratio_of(own, enemy)
    local best, bg = nil, nil
    for _, t in ipairs(candidates) do
        local cost = cost_of(t) or 0
        local hp = hp_of(t) or 0
        if cost > 0 and hp > 0 then
            local n = math.max(math.min(1000 // cost, 20), 1)
            local fleet = {}
            for _, u in ipairs(own) do
                fleet[#fleet + 1] = u
            end
            for _ = 1, n do
                fleet[#fleet + 1] = {type = t, hp = hp}
            end
            local r = ratio_of(fleet, enemy)
            local gain = (r - r0) * 1000.0 / (n * cost)
            if bg == nil or gain > bg then
                best, bg = t, gain
            end
        end
    end
    return best or mix
end

-- the enemy warships it expects at sea (the memory's sea armies - the counters it would also field are not
-- readable: no runtime RPS class in the port's class data)
local function enemy_sea(view)
    local out = {}
    for _, r in ipairs(known_enemies(view.time)) do
        if r.field == AVF.sea then
            out[#out + 1] = r
        end
    end
    return out
end

local fleet_t = 0

-- the type the fleet trains (fleet.c's fleet_by_need, off upstream): the mix's pick vs THE FLEET BY NEED
function M.fleet_need(view, candidates, mix)
    if S.fleet_by_need ~= true then
        return nil
    end
    local enemy = enemy_sea(view)
    if #enemy == 0 then
        return mix
    end
    local own = {}
    for _, id in ipairs(ai.units{category = "ship", armed = true}) do
        local u = ai.unit(id)
        if u ~= nil then
            own[#own + 1] = {type = u.type, hp = u.hp or 0, x = u.x, y = u.y}
        end
    end
    local function cost_of(t)
        local c = ai.class(t)
        if c == nil or c.cost == nil then
            return 0
        end
        local sum = 0
        for _, r in ipairs({"food", "wood", "stone", "gold", "iron"}) do
            sum = sum + (c.cost[r] or 0)
        end
        return sum
    end
    local function hp_of(t)
        local c = ai.class(t)
        return c ~= nil and (c.hp or 0) or 0
    end
    local need = M.fleet_pick(own, enemy, candidates, cost_of, hp_of, mix)
    if view.time - fleet_t >= 60000 then
        fleet_t = view.time
        if need ~= nil and need ~= mix then
            print(string.format("army view: P%d at %.1f min: the fleet by need - the mix picks %s, the need %s "
                .. "against %d ships expected at sea", ai.me(), view.time / 60000.0, tostring(mix), tostring(need),
                #enemy))
        end
    end
    return need
end

-- ---------------------------------------------------------------------------------------------------------------
-- THE COUNTERS (army_view.c avx_counters/avx_class_type, step 6's last part): the types the enemy is expected to train
-- against what it saw of the AI's. The engine's runtime RPS class is not in the open tables; the core classes are read
-- off the retail counter kinds (a clubman's 6, a bowman's 4, a spearman's 24/20 - 6 the spear, 4 the shock infantry,
-- 24 the archers, 20 the cavalry) and the families' dbfamily ids. Other families have no class: their counters are
-- skipped until the retail runtime class table is in the open data.
local AVX_ANTICIPATE = 0.5
local RPS_BY_FAMILY = {
    [40] = 6, [10] = 6,                       -- spear infantry, the spear throwers (javelins)
    [13] = 4, [45] = 4,                       -- shock infantry, the vikings
    [29] = 24,                                -- the foot archers
    [14] = 20, [15] = 20, [19] = 20, [41] = 20, [54] = 20, [48] = 20, [49] = 20,   -- the cavalry and the elephants
}
M.RPS_BY_FAMILY = RPS_BY_FAMILY

function M.rps_of(family)
    return RPS_BY_FAMILY[family]
end

-- the strongest type of RPS class k the enemy may field at `epoch`: hp x attack, attack > 0, not a building
function M.class_type(pool, k, rps_of, stats_of, epoch)
    if k == nil or k <= 0 then
        return nil
    end
    local best, bs = nil, nil
    for _, t in ipairs(pool) do
        local st = stats_of(t)
        if st ~= nil and (st.epoch or 0) <= (epoch or 99) and (st.attack or 0) > 0 and not st.building
                and rps_of(t) == k then
            local s = (st.hp or 0) * (st.attack or 0)
            if bs == nil or s > bs then
                best, bs = t, s
            end
        end
    end
    return best
end

-- avx_counters: seen = the AI's own types the enemy saw -> counts; the counter kinds' vote 3/2/1, AVX_ANTICIPATE of
-- what it fields, each class mapped to the type it would train (nil: no type of that class at its epoch)
function M.counters(seen, pool, rps_of, stats_of, epoch, amount, counters_of)
    local w, total = {}, 0
    for t, s in pairs(seen) do
        if (s or 0) > 0 then
            local cs = counters_of(t) or {}
            for j = 1, 3 do
                local c = cs[j] or 0
                if c > 0 then
                    local wt = (s or 0) * (4 - j)
                    w[c] = (w[c] or 0) + wt
                    total = total + wt
                end
            end
        end
    end
    local out = {}
    local all = (amount or 0) * AVX_ANTICIPATE
    if total <= 0 or all <= 0 then
        return out
    end
    for c, wt in pairs(w) do
        local t = M.class_type(pool, c, rps_of, stats_of, epoch)
        if t ~= nil then
            out[t] = (out[t] or 0) + all * wt / total
        end
    end
    return out
end

-- ---------------------------------------------------------------------------------------------------------------
-- The game's records (the only part that calls the ai.* interface)

local class_cache = {}

local function cls(t)
    local c = class_cache[t]
    if c == nil then
        c = ai.class(t) or false
        class_cache[t] = c
    end
    return c or nil
end

local function stats_of(t)
    local c = ai.class(t)
    if c == nil then
        return nil
    end
    return {hp = c.hp, attack = c.attack, epoch = c.epoch, building = c.building}
end

local function counters_of(t)
    local c = ai.class(t)
    return c ~= nil and c.counters or nil
end

local function rps_of_type(t)
    local c = ai.class(t)
    return c ~= nil and M.rps_of(c.family) or nil
end

local function field_of(c)
    local domain = c and c.domain
    if domain == "sea" then
        return AVF.sea
    elseif domain == "air" then
        return AVF.air
    elseif domain == "space" then
        return AVF.space
    end
    return AVF.land
end

-- a military unit (upstream cv_mil: no citizen, no building; the memory holds everyone seen)
local function military(c)
    if c == nil or (c.attack or 0) <= 0 then
        return false
    end
    local cat = c.category
    return cat ~= "citizen" and cat ~= "building"
end

local function is_ram(t, c)
    local name = c and c.type or ""
    name = type(name) == "string" and name or ""
    return name:find("ram", 1, true) ~= nil
end

local function member(u, c)
    local range = u.range
    local speed = u.speed
    local atk = u.attack
    if c ~= nil then
        range = range or c.range
        speed = speed or c.speed
        atk = atk or c.attack
    end
    return {
        type = u.type,
        hp = u.hp,
        hp_max = u.hp_max or (c and c.hp) or u.hp,
        atk = atk or 0,
        range = (range or 0) / 100.0,
        speed = (speed or 0) / 100.0,
        reload = ((c and c.reload) or 0) / 1000.0,
        x = u.x,
        y = u.y,
        aboard = u.inside ~= nil,
        siege = u.category == "siege",
        ram = is_ram(u.type, c),
    }
end

-- the force's members: army.lua's group when it exists, else every land soldier
local function own_members(memory)
    local force = G.role(memory, "force")
    local ids = force ~= nil and force.units or nil
    if ids == nil or #ids == 0 then
        ids = ai.units{category = "soldier"}
    end
    local out = {}
    for _, id in ipairs(ids) do
        local u = ai.unit(id)
        if u ~= nil then
            out[#out + 1] = member(u, cls(u.type))
        end
    end
    return out
end

-- the memory's enemy mobile units from the last M.KEEP, with their field and area
local function known_enemies(now)
    local out = {}
    local recs = ai.memory{limit = M.LIMIT}
    for _, r in ipairs(recs) do
        if not r.building and r.hp > 0 and now - r.seen <= M.KEEP then
            local c = cls(r.type)
            if military(c) then
                local field = field_of(c)
                local area = 0
                if field == AVF.land or field == AVF.sea then
                    local t = ai.tile(r.x, r.y)
                    if t ~= nil then
                        area = field == AVF.sea and (t.sea or 0) or (t.continent or 0)
                    end
                end
                out[#out + 1] = {
                    player = r.player,
                    type = r.type,
                    field = field,
                    area = area,
                    x = r.x,
                    y = r.y,
                    hp = r.hp,
                    seen = r.seen,
                }
            end
        end
    end
    return out
end

local function top(counts, names, n, scale, decimal)
    scale = scale or 1
    local used, parts = {}, {}
    for _ = 1, n do
        local b, bv = nil, 0.5
        for t, v in pairs(counts) do
            if not used[t] and v >= bv then
                b, bv = t, v
            end
        end
        if b == nil then
            break
        end
        used[b] = true
        parts[#parts + 1] = string.format(decimal and "%.1f %s" or "%.0f %s", bv * scale, names[b] or tostring(b))
    end
    return table.concat(parts, ", ")
end

local FIELD_NAME = {[AVF.land] = "land", [AVF.sea] = "sea", [AVF.air] = "air", [AVF.space] = "space"}

-- the minute line: the force, the enemy armies known, what each enemy fields and has seen of the AI's own
function M.step(view, memory)
    if S.army_view == false then
        return
    end
    local now = view.time
    local av = memory.av
    if av == nil or now < (av.t or 0) then
        av = {t = 0, fields = {}, seen = {}}
        memory.av = av
    end
    if now - av.t < M.EVERY then
        return
    end
    av.t = now
    local s = M.summary(own_members(memory))
    do
        local names = {}
        for _, t in ipairs(s.types) do
            local c = cls(t)
            names[t] = c and c.type or tostring(t)
        end
        local known = known_enemies(now)
        -- what it does to the enemy types it knows (the damage a second, each)
        local dmg, foe_names = {}, {}
        for _, r in ipairs(known) do
            if dmg[r.type] == nil then
                dmg[r.type] = M.damage(s, r.type, function(a, b)
                    return ai.damage(a, b) or 0
                end)
                foe_names[r.type] = (cls(r.type) or {}).type or tostring(r.type)
            end
        end
        local versus = top(dmg, foe_names, 4)
        if s.n > 0 then
            print(string.format("army view: P%d the force %d (aboard %d) hp %d/%d reach %.1f slowest %.1f mean %.1f "
                .. "at %d,%d spread %.1f; siege %d rams %d ranged %d | against what it knows: %s",
                ai.me(), s.n, s.aboard, s.hp, s.hp_full, s.reach, s.slowest, s.speed, s.mid_x, s.mid_y, s.spread,
                s.siege, s.rams, s.ranged, versus ~= "" and versus or "nothing known"))
        end
        -- the enemy's armies
        local armies = M.armies(known)
        table.sort(armies, function(a, b)
            local ha, hb = 0, 0
            for _, r in ipairs(a) do
                ha = ha + r.hp
            end
            for _, r in ipairs(b) do
                hb = hb + r.hp
            end
            return ha > hb
        end)
        for k = 1, math.min(#armies, 8) do
            local g = armies[k]
            local cs = {}
            for _, r in ipairs(g) do
                cs[#cs + 1] = member({type = r.type, hp = r.hp, x = r.x, y = r.y}, cls(r.type))
            end
            local es = M.summary(cs)
            print(string.format("army view: P%d %s army %d hp %d at %d,%d", g[1].player,
                FIELD_NAME[g[1].field] or "?", es.n, es.hp, es.mid_x, es.mid_y))
        end
        -- what each enemy fields, and what it has seen of the AI's own (fields/seen, step 6; no counters)
        local cur_fields, cur_seen = {}, {}
        local eyes = {}
        for _, r in ipairs(known_enemies(now)) do
            local f = cur_fields[r.player]
            if f == nil then
                f = {}
                cur_fields[r.player] = f
            end
            f[r.type] = (f[r.type] or 0) + 1
            if now - r.seen <= 1000 then
                eyes[r.player] = eyes[r.player] or {}
                table.insert(eyes[r.player], r)
            end
        end
        local own = ai.units{category = "soldier"}
        for _, id in ipairs(own) do
            local u = ai.unit(id)
            if u ~= nil and u.inside == nil then
                for p, ps in pairs(eyes) do
                    local seen = false
                    for _, r in ipairs(ps) do
                        if d2(u.x, u.y, r.x, r.y) <= M.SEEN * M.SEEN then
                            seen = true
                            break
                        end
                    end
                    if seen then
                        cur_seen[p] = cur_seen[p] or {}
                        cur_seen[p][u.type] = (cur_seen[p][u.type] or 0) + 1
                    end
                end
            end
        end
        local dt = av.faded_t ~= nil and math.max(now - av.faded_t, 0) or 0
        av.faded_t = now
        -- the memory holds integers only (the engine's validator): hundredths of a unit, so the fade keeps its
        -- resolution (upstream's arrays are floats; this engine's saved memory is not)
        local factor = fade(1.0, dt)
        local function update(store, cur)
            for _, types in pairs(store) do
                for t, v in pairs(types) do
                    v = math.floor(v * factor)
                    types[t] = v >= 50 and v or nil
                end
            end
            for p, types in pairs(cur) do
                local st = store[p]
                if st == nil then
                    st = {}
                    store[p] = st
                end
                for t, v in pairs(types) do
                    if (st[t] or 0) < v * 100 then
                        st[t] = v * 100
                    end
                end
            end
        end
        update(av.fields, cur_fields)
        update(av.seen, cur_seen)
        for p, types in pairs(av.fields) do
            local names_f = {}
            for t in pairs(types) do
                names_f[t] = (cls(t) or {}).type or tostring(t)
            end
            local seen_types = av.seen[p] or {}
            local names_s = {}
            for t in pairs(seen_types) do
                names_s[t] = (cls(t) or {}).type or tostring(t)
            end
            local a, b = top(types, names_f, 3, 0.01), top(seen_types, names_s, 3, 0.01)
            if a ~= "" or b ~= "" then
                print(string.format("army view: P%d expects %s; has seen of its own %s", p, a ~= "" and a or "nothing",
                    b ~= "" and b or "nothing"))
            end
            -- THE COUNTERS: what it is expected to train against what it saw of the AI's
            if av.seen[p] ~= nil then
                -- the enemy's epoch as its player record gives it; the AI's own (the lobby's start) when that is 0 -
                -- ai.players' epoch is the one the UI shows a human, 0 for a computer seat
                local epoch, amount = view.epoch or 0, 0
                for _, pl in ipairs(ai.players()) do
                    if pl.id == p and (pl.epoch or 0) > 0 then
                        epoch = pl.epoch
                    end
                end
                local seen = {}
                for t, v in pairs(av.seen[p]) do
                    seen[t] = v / 100.0
                end
                for _, v in pairs(types) do
                    amount = amount + v / 100.0
                end
                if amount <= 0 then
                    amount = 1
                end
                local pool, have = {}, {}
                for _, node in ipairs(ai.techs{epoch = math.max(math.min(epoch, 14), 0)}) do
                    local t = node.makes
                    if t ~= nil and not have[t] then
                        have[t] = true
                        pool[#pool + 1] = t
                    end
                end
                local exp = M.counters(seen, pool, rps_of_type, stats_of, epoch, amount, counters_of)
                local exp_names = {}
                for t in pairs(exp) do
                    exp_names[t] = t
                end
                local e = top(exp, exp_names, 3, 1, true)
                if e ~= "" then
                    print(string.format("army view: P%d expects our counters to be %s", p, e))
                end
            end
        end
    end
end

function M.clear(memory)
    memory.av = nil
end

return M
