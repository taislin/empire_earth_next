-- Age of AI port, the convoys (upstream dll/ai/convoy.c; UPSTREAM has the map and the licence: GPL-3.0, Grille and
-- the Age of AI contributors). require("ageofai.convoy").
--
-- THE LIFEBOAT (upstream's LIFEBOAT, transport_lifeboat always on): a transport of its own afloat with someone aboard
-- - any manager's: the ferry's, the outposts', the rescue's, a landing's - whose hit points went down within CY_WIN
-- (CY_HIT of them at least) and still go down: at that loss it sinks in hit points / rate seconds, and it is where it
-- goes (its unload's or move's point) in distance / its speed. When it would not make it (CY_MARGIN) it turns to the
-- nearest beach of its sea within CY_BEACH_R - nearer than where it goes - straight there and unloads (ai.shore and
-- ai.unload). Its manager stands back meanwhile: M.lifeboat(id) is true for the ship (module state: per seat's Lua
-- state, not saved, as upstream's is not) and ferry.lua, towns.lua and lib/navy.lua do not reorder it. It ends when
-- the hold is empty or CY_LIFE has passed; the passengers are then the others' where they landed.
--
-- THE ESCORT: a loaded transport asks the squadrons each look (M.escort_ask; a scout group on its sea not running,
-- else a main squadron, SQ_AHEAD ahead at sea with THE SCREEN), off upstream within noise and behind convoy_escort +
-- sea_squadrons + squadrons.lua's M.PORTED. NOT PORTED: the counts of sunk escorted transports. THE CONVOYS' log is
-- the lifeboat's.
--
-- Cost: one look a second over the own transports (ai.units, one record each); a beach is searched only when a loss
-- passes the decision's tests.

local S = require("ageofai.settings")

local M = {}

local CY_LOOK = 1000       -- the look, ms
local CY_WIN = 6000        -- the hit points' loss over this
local CY_MARGIN = 1.25     -- it makes it: sunk later than this x the time to where it goes (+ 2 s)
local CY_HIT = 0.08        -- a loss of this share of its hit points in the window at least (a stray shot is no loss)
local CY_BEACH_R = 40      -- a beach searched within this many tiles
local CY_LIFE = 60000      -- a lifeboat ends after this, ashore or not
local CY_SHIPS = 24        -- transports a seat's lifeboat list holds

-- the lifeboats now: id -> true while it is one (the managers' stand-back; not saved, as upstream's is not)
local life = {}

local function d2(x1, y1, x2, y2)
    local dx, dy = x1 - x2, y1 - y2
    return dx * dx + dy * dy
end

local function state(memory)
    local c = memory.convoy
    if c == nil then
        c = {ships = {}, n = 0, t = 0, log_t = 0, lifeboats = 0, saved = 0, sunk_life = 0, sunk_loaded = 0,
             lost_aboard = 0}
        memory.convoy = c
    end
    return c
end

-- the ship is a lifeboat now (its manager stands back: the ferry, the outposts, the landing)
function M.lifeboat(id)
    return id ~= nil and life[id] == true
end

-- the nearest free beach of the ship's sea within CY_BEACH_R (upstream cy_beach by ld_tile_free/ai.shore)
local function beach_of(u, A)
    local t = A.tile(u.x, u.y)
    local sea = t ~= nil and t.sea or 0
    if sea == nil or sea == 0 then
        return nil
    end
    local bx, by = A.shore(u.x, u.y, {sea = sea, max = CY_BEACH_R})
    if bx == nil then
        return nil
    end
    return bx, by
end

-- the hit points' loss now (upstream cy_decide's window, in hp/t/ns arrays): how many a second, and how long until it
-- sinks; nil: not losing now (a stray shot is no loss, and the newest hit must be a look old)
function M.loss(hp, t, ns, hp_now, hp_max, now)
    local top, top_t, recent = -1, 0, -1
    for j = 1, math.min(8, ns or 0) do
        local when = t[j]
        if when ~= nil and now - when <= CY_WIN then
            if hp[j] > top then
                top, top_t = hp[j], when
            end
            if now - when >= 2000 and now - when <= 3500 then
                recent = hp[j]
            end
        end
    end
    if top <= hp_now or recent <= hp_now or now - top_t < 1500 or (top - hp_now) < CY_HIT * hp_max then
        return nil
    end
    local rate = (top - hp_now) * 1000.0 / (now - top_t)
    return rate, hp_now / rate
end

-- whether it reaches where it goes before it sinks (upstream's die >= the way's time x CY_MARGIN + 2 s)
function M.makes(die, speed, to_dest)
    return die >= to_dest / math.max(speed, 0.1) * CY_MARGIN + 2.0
end

-- LIFEBOAT: one look at a loaded transport; whether it turned for a beach
local function decide(view, c, e, u, now, A)
    local hp = u.hp or 0
    local hp_max = u.hp_max or hp
    local rate, die = M.loss(e.hp, e.t, e.ns, hp, hp_max, now)
    if rate == nil then
        return false
    end
    local speed = (u.speed or 0) / 100.0
    if speed <= 0.1 then
        speed = 0.1
    end
    local has = u.action ~= nil and u.action ~= "idle" and u.tx ~= nil and u.ty ~= nil
    local to_dest = has and math.sqrt(d2(u.x, u.y, u.tx, u.ty)) or 1e6
    if M.makes(die, speed, to_dest) then
        return false   -- it makes it
    end
    local bx, by = beach_of(u, A)
    if bx == nil then
        return false
    end
    local to_beach = math.sqrt(d2(u.x, u.y, bx, by))
    if to_beach >= to_dest then
        return false   -- where it goes is no farther
    end
    e.life, e.beach_x, e.beach_y, e.life_t, e.aboard = 1, bx, by, now, u.cargo or 0
    life[e.id] = true
    c.lifeboats = c.lifeboats + 1
    A.unload(e.id, bx, by)
    print(string.format("convoy P%d at %.1f min: transport at %d,%d with %d aboard under fire - %d of %d hit "
        .. "points, losing %.0f a second: sunk in %.0f s, %s - to the beach at %d,%d (%.0f s)", view.player or 0,
        now / 60000.0, u.x, u.y, e.aboard, hp, hp_max, rate, die, has and "where it goes too far" or "going nowhere",
        bx, by, to_beach / speed))
    return true
end

-- a lifeboat's next look: put off (done), given back after CY_LIFE, or the beach order given again
local function keep_alive(view, c, e, u, now, A)
    if (u.cargo or 0) <= 0 then
        c.saved = c.saved + e.aboard
        e.life = 0
        life[e.id] = nil
        c.done = c.done or {}
        c.di = ((c.di or 0) + 1) % 4 + 1
        c.done[c.di] = {id = e.id, t = now}
        print(string.format("convoy P%d at %.1f min: transport put %d off on the beach at %d,%d", view.player or 0,
            now / 60000.0, e.aboard, e.beach_x, e.beach_y))
    elseif now - e.life_t >= CY_LIFE then
        e.life = 0
        life[e.id] = nil
        print(string.format("convoy P%d at %.1f min: transport not unloaded in %d s at the beach at %d,%d - given "
            .. "back with %d aboard", view.player or 0, now / 60000.0, CY_LIFE / 1000, e.beach_x, e.beach_y,
            u.cargo or 0))
    else
        local near = u.action == "unload" and u.tx ~= nil and u.ty ~= nil
                and math.abs(u.tx - e.beach_x) <= 3 and math.abs(u.ty - e.beach_y) <= 3
        if not near then
            A.unload(e.id, e.beach_x, e.beach_y)
        end
    end
end

-- every look: the own transports' hit points, the lifeboats and the loaded ones' decision
function M.step(view, memory, api)
    if S.convoy_lifeboat == false then
        return
    end
    local A = api or ai
    local now = view.time
    local c = state(memory)
    if now < c.t then   -- a new game
        c = {ships = {}, n = 0, t = 0, log_t = 0, lifeboats = 0, saved = 0, sunk_life = 0, sunk_loaded = 0,
             lost_aboard = 0}
        memory.convoy = c
        life = {}
    end
    if c.t ~= 0 and now >= c.t and now - c.t < CY_LOOK then
        return
    end
    c.t = now > 0 and now or 1
    for k = 1, c.n do
        c.ships[k].seen = 0
    end
    for _, id in ipairs(A.units{category = "transport"}) do
        local u = A.unit(id)
        local cls = u ~= nil and A.class(u.type) or nil
        if u ~= nil and cls ~= nil and cls.domain ~= "air" then
            local k = 1
            while k <= c.n and c.ships[k].id ~= id do
                k = k + 1
            end
            if k > c.n then
                if c.n == CY_SHIPS then
                    k = -1
                else
                    c.n = c.n + 1
                    k = c.n
                    c.ships[k] = {id = id, hp = {}, t = {}, ns = 0, seen = 0, life = 0, aboard = 0, life_t = 0,
                                  beach_x = -1, beach_y = -1}
                end
            end
            if k > 0 then
                local e = c.ships[k]
                e.seen = 1
                e.ns = e.ns + 1
                local j = (e.ns - 1) % 8 + 1
                e.hp[j], e.t[j] = u.hp or 0, now > 0 and now or 1
                local aboard = u.cargo or 0
                if e.life == 1 then
                    keep_alive(view, c, e, u, now, A)
                else
                    e.aboard = aboard > 0 and aboard or 0
                    if aboard > 0 then
                        decide(view, c, e, u, now, A)
                    end
                end
            end
        end
    end
    -- THE ESCORT (squadrons.c, convoy.c's transport_escort; off upstream, its measurements within noise): a loaded
    -- transport asks the squadrons each look for the nearest scout group on its sea, else a main squadron
    if S.convoy_escort == true then
        local ok, SQ = pcall(require, "ageofai.squadrons")
        if ok and SQ.PORTED and S.sea_squadrons == true then
            for _, id in ipairs(A.units{category = "transport"}) do
                local u = A.unit(id)
                if u ~= nil and (u.cargo or 0) > 0 and u.x ~= nil then
                    local t = A.tile(u.x, u.y)
                    SQ.escort_ask(view, memory, id, t ~= nil and (t.sea or 0) or 0, u.x, u.y, u.tx or u.x,
                        u.ty or u.y)
                end
            end
        end
    end
    for k = c.n, 1, -1 do   -- not seen: sunk
        local e = c.ships[k]
        if e.seen == 0 then
            if e.aboard > 0 then
                c.lost_aboard = c.lost_aboard + e.aboard
            end
            if e.life == 1 then
                c.sunk_life = c.sunk_life + 1
                life[e.id] = nil
                print(string.format("convoy P%d at %.1f min: transport sunk on its way to the beach at %d,%d with "
                    .. "%d aboard", view.player or 0, now / 60000.0, e.beach_x, e.beach_y, e.aboard))
            elseif e.aboard > 0 then
                c.sunk_loaded = c.sunk_loaded + 1
            end
            life[e.id] = nil
            c.ships[k] = c.ships[c.n]
            c.n = c.n - 1
        end
    end
    if now - (c.log_t or 0) >= 60000 and (c.lifeboats > 0 or c.saved > 0 or c.sunk_loaded > 0 or c.lost_aboard > 0) then
        c.log_t = now > 0 and now or 1
        print(string.format("convoy P%d at %.1f min: lifeboats %d (put off %d aboard, sunk on the way to the beach "
            .. "%d), loaded transports sunk otherwise %d, lost aboard %d", view.player or 0, now / 60000.0,
            c.lifeboats, c.saved, c.sunk_life, c.sunk_loaded, c.lost_aboard))
    end
end

-- a new game (or the script's memory cleared): no lifeboats, the counters start again
function M.clear(memory)
    memory.convoy = nil
    life = {}
end

return M
