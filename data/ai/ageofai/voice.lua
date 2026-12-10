-- Age of AI port: THE VOICE (upstream dll/voice/llm.c, voice/persona.c, the retail mod's; UPSTREAM has the map
-- and the licence, GPL-3.0, Grille and the Age of AI contributors). require("ageofai.voice").
--
-- Optional (settings.llm_enabled). The engine's transport is ai.llm (EECPNextLLM.cpp): a table configures it, a
-- string starts one request on its worker thread and returns its sequence, a number polls this AI's answer to that
-- request (nil while none; the transport keeps an answer per player, so AIs never read each other's lines). A slow
-- or missing server never stalls the step.
local S = require("ageofai.settings")
local PS = require("ageofai.personas")
local M = {}

local MAX_REQ = 40          -- requests before it gives up for the game
local PENDING = {}          -- LLM flavour requests, keyed by memory (not saved with it)
local FAIL_LIMIT = 3        -- consecutive LLM failures before it stops asking for a while
local DOWN = 300000         -- how long it stays quiet after FAIL_LIMIT failures (5 minutes), then it tries again

local function available()
    return ai ~= nil and ai.llm ~= nil
end

local function configure()
    if not available() then
        return false
    end
    ai.llm{enabled = S.llm_enabled and true or false, url = S.llm_url or "", api_key = S.llm_api_key or "",
            model = S.llm_model or "", timeout = S.llm_timeout or 20, think = S.llm_think and true or false,
            max_tokens = S.llm_max_tokens or 300, temperature = S.llm_temperature or 80, extra = S.llm_extra or ""}
    return true
end

-- the persona's name and traits, as the prompt's frame
local function system_prompt(memory)
    local p = memory.persona or {}
    local t = p.trait or {}
    local who = PS.get(p.id or "balanced")
    local role = S.llm_equal and "a player" or "a computer player"
    local text = string.format(
        "You speak as %s, %s, " .. role .. " in Empire Earth: The Art of Conquest. One short line, at most 20 words, " ..
        "no quotes and no stage directions. Traits: aggression %d, loyalty %d, pride %d, greed %d, forgiveness %d, " ..
        "caution %d.", tostring(p.name or "an AI"), (who ~= nil and who.character) or "an AI", t.aggression or 50,
        t.loyalty or 50, t.pride or 50, t.greed or 50, t.forgiveness or 50, t.caution or 50)
    if S.llm_constrained then
        text = text .. " Stay within the game's rules."
    end
    return text
end

-- the transport is one per process in the engine and is not part of an AI's saved memory: it is configured when this
-- Lua state loads. The flag is the module's (a new state per AI per game), not memory's: a loaded game restores the
-- old memory, which used to carry "started" and skipped the configuration, leaving the model off after a load.
local configured = false

-- forward declared: M.step uses it, its body (the persona's own line) is below M.decide's helpers
local say_predefined

function M.step(view, memory)
    if not S.llm_enabled or not available() then
        return
    end
    memory.voice = memory.voice or {t = 0, req = 0}
    local v = memory.voice
    if not configured then
        configured = configure()
        if not configured then
            return
        end
    end
    -- a pending LLM flavour request: say its answer, or the persona's line after 30 s
    local flavour = PENDING[memory]
    if flavour ~= nil then
        local ans, seq = ai.llm(flavour.seq)
        if ans ~= nil and ans ~= "" then
            PENDING[memory] = nil
            if type(ans) == "string" and string.sub(ans, 1, 9) == "llm error" then
                v.fails = (v.fails or 0) + 1
                if v.fails >= FAIL_LIMIT then
                    v.fails = 0
                    v.down_until = view.time + DOWN
                    print(string.format("voice: LLM unavailable (%s) - no requests for %d minutes", ans, DOWN // 60000))
                end
                say_predefined(memory, flavour.situation, flavour.them)
            elseif ans ~= v.line then
                if not kept(ans, flavour.need) then
                    -- the model dropped a number or the player's name: the fixed line stands
                    ans = flavour.stock or ans
                end
                v.line = ans
                v.answered = (v.answered or 0) + 1
                v.fails = 0
                v.down_until = nil
                local mem = tonumber(S.llm_memory or 0) or 0
                if mem > 0 then
                    v.flavour_history = v.flavour_history or {}
                    v.flavour_history[#v.flavour_history + 1] = ans
                    while #v.flavour_history > mem do
                        table.remove(v.flavour_history, 1)
                    end
                end
                local said = false
                if ai.say ~= nil and S.llm_lines ~= false then
                    said = ai.say(ans) ~= false
                end
                if not said then
                    print(string.format("voice: %s", ans))
                end
            end
        else
            if view.time - (flavour.t or 0) > 30000 then
                PENDING[memory] = nil
                say_predefined(memory, flavour.situation, flavour.them)
            end
        end
        return
    end
    -- the answer, when it comes: into the game's chat (ai.say) when the game has it, else the trace. v.seq is the
    -- request this AI waits for: the transport keeps one answer per player and a poll asks only for answers after
    -- that sequence, so a line is said once (the old poll returned the same answer at every step, a chat loop).
    if v.seq ~= nil then
        local ans, seq = ai.llm(v.seq)
        if ans ~= nil and ans ~= "" then
            v.seq = seq or v.seq
            if S.llm_log then
                print(string.format("voice: answer %s", tostring(ans)))
            end
            if type(ans) == "string" and string.sub(ans, 1, 9) == "llm error" then
                -- a dead or refusing server: count it, say nothing, and stay quiet for a while after a few
                v.fails = (v.fails or 0) + 1
                if v.fails >= FAIL_LIMIT then
                    v.fails = 0
                    v.down_until = view.time + DOWN
                    print(string.format("voice: LLM unavailable (%s) - no requests for %d minutes", ans, DOWN // 60000))
                end
            elseif ans ~= v.line then
                -- a small model says the same thing again and again: keep the chat free of copies
                if v.pending_human ~= nil then
                    v.history = v.history or {}
                    local mem = tonumber(S.llm_memory or 0) or 0
                    local mode = S.llm_memory_mode or "pair"
                    if mem > 0 then
                        v.history[#v.history + 1] = "Human: " .. tostring(v.pending_human)
                        v.history[#v.history + 1] = "AI: " .. tostring(ans)
                        local keep = mode == "all" and mem or mem * 2
                        while #v.history > keep do
                            table.remove(v.history, 1)
                        end
                    end
                    v.pending_human = nil
                end
                v.line = ans
                v.answered = (v.answered or 0) + 1
                v.fails = 0
                v.down_until = nil
                local said = false
                local chat = v.pending_human ~= nil
                if ai.say ~= nil and S.llm_lines ~= false and (not chat or S.llm_ai_talk_show ~= false) then
                    said = ai.say(ans) ~= false
                end
                if not said then
                    print(string.format("voice: %s", ans))
                end
            end
        end
    end
    -- a model that keeps failing: no requests for a while (a long game should not spend itself on a dead server),
    -- and the persona's own line now and then so the chat is not silent; the next period tries again
    if v.down_until ~= nil then
        if view.time < v.down_until then
            if view.time - (v.persona_t or 0) >= 300000 then
                v.persona_t = view.time
                M.say(memory, "greeting")
            end
            return
        end
        v.down_until = nil
    end
    -- the human's chat (llm_ai_talk): answer the next line from the human (player 1, single player), with the
    -- configured gap between exchanges and turns per exchange
    if ai.chat ~= nil and S.llm_ai_talk and S.llm_chat ~= false then
        local gap = tonumber(S.llm_ai_talk_gap or 60) * 1000
        local turns = tonumber(S.llm_ai_talk_turns or 4) or 4
        if v.talk_t ~= nil and gap > 0 and view.time - v.talk_t >= gap then
            v.talk_turns = 0
        end
        local ready = (gap <= 0 or v.talk_t == nil or view.time - v.talk_t >= gap)
            and (v.talk_turns or 0) < turns
        if ready then
            local text, player = ai.chat()
            if text ~= nil and (player or 0) == 1 and text ~= "" then
                v.talk = (v.talk or 0) + 1
                v.talk_t = view.time
                v.talk_turns = (v.talk_turns or 0) + 1
                v.history = v.history or {}
                local mem = tonumber(S.llm_memory or 0) or 0
                local prompt = "The human said: \"" .. tostring(text) .. "\". Answer in one short line."
                if mem > 0 and #v.history > 0 then
                    prompt = "Recent chat:\n" .. table.concat(v.history, "\n") .. "\n" .. prompt
                end
                if S.llm_log then
                    print(string.format("voice: ask %s", prompt))
                end
                v.seq = ai.llm(prompt, system_prompt(memory)) or v.seq
                if v.seq ~= nil and v.seq ~= 0 then
                    v.pending_human = tostring(text)
                end
                return
            end
        end
    end
    -- a line now and then (not while a decision waits for the model: one request at a time)
    if v.dec ~= nil and next(v.dec) ~= nil then
        return
    end
    local every = tonumber(S.llm_line_seconds or 60) * 1000
    if every <= 0 or view.time - (v.t or 0) < every or (v.req or 0) >= MAX_REQ then
        return
    end
    v.t = view.time
    local prompt = "The game is at minute " .. tostring(view.time // 60000) ..
        ". Say one line about how it is going for you."
    local seq = ai.llm(prompt, system_prompt(memory))
    if seq ~= nil then
        v.req = (v.req or 0) + 1
        v.seq = seq
        if S.llm_log then
            print(string.format("voice: ask %s", prompt))
        end
    else
        -- the transport takes one request at a time and another AI has it: ask again shortly (not a whole period)
        v.t = view.time - math.max(every - 2000, 0)
        if S.llm_log and not v.busy_note then
            v.busy_note = true
            print("voice: the transport is busy with another AI's request - trying again")
        end
    end
end

-- an LLM yes/no, asynchronous: nil while it thinks (the caller waits), true/false when it answers, `default` with
-- the model off, failing, or after 30 s. Only with settings.llm_decide (upstream default off).
function M.decide(memory, key, question, default, human)
    if not S.llm_decide or not available() or memory == nil then
        return default
    end
    if human == false and not S.llm_ai_decide then
        return default   -- AI-to-AI decisions need llm_ai_decide
    end
    memory.voice = memory.voice or {}
    local v = memory.voice
    local mem = tonumber(S.llm_memory or 0) or 0
    v.dec = v.dec or {}
    local d = v.dec[key]
    if d == nil then
        local now = (ai.time ~= nil and ai.time()) or 0
        local role = S.llm_equal and "a player" or "the computer player"
        local hist = ""
        if mem > 0 and v.dec_history ~= nil and #v.dec_history > 0 then
            hist = "Recent decisions:\n" .. table.concat(v.dec_history, "\n") .. "\n"
        end
        local seq = ai.llm(hist .. question, "Answer with exactly ACCEPT or REJECT, nothing else. You are " .. role ..
            "; the game's rules bind you.")
        v.dec[key] = {t = now, seq = seq or 0, q = question}
        return nil
    end
    if (d.seq or 0) == 0 then
        v.dec[key] = nil
        return default   -- the transport was busy: the rules decide
    end
    local ans = ai.llm(d.seq)
    if ans ~= nil then
        v.dec[key] = nil
        local a = string.upper(ans)
        local result = default
        if string.find(a, "ACCEPT", 1, true) ~= nil then
            result = true
        elseif string.find(a, "REJECT", 1, true) ~= nil then
            result = false
        end
        if mem > 0 and d.q ~= nil then
            v.dec_history = v.dec_history or {}
            v.dec_history[#v.dec_history + 1] =
                "Q: " .. tostring(d.q) .. " A: " .. (result and "ACCEPT" or "REJECT")
            while #v.dec_history > mem do
                table.remove(v.dec_history, 1)
            end
        end
        return result
    end
    local now = (ai.time ~= nil and ai.time()) or 0
    if now - (d.t or 0) > 30000 then
        v.dec[key] = nil
        return default
    end
    return nil
end

function M.clear(memory)
    if memory ~= nil then
        memory.voice = nil
    end
end

-- the name a line's `{them}` stands for: the caller's target when it knows it (the enemy ahead, a player just beaten),
-- else the human player the chat is said to (`ai.players`' `name`, the engine's player name)
local function them_name(them)
    if type(them) == "string" and them ~= "" then
        return them
    end
    if ai ~= nil and ai.players ~= nil then
        for _, p in ipairs(ai.players()) do
            if p.human and type(p.name) == "string" and p.name ~= "" then
                return p.name
            end
        end
    end
    return nil
end

-- a line with `{them}` filled; with no name to give, the hole and its space go, as the templates read before names
local function fill_them(text, them)
    local name = them_name(them)
    if name ~= nil then
        return (text:gsub("{%s*them%s*}", name))
    end
    local t = text:gsub("{%s*them%s*}", "")
    t = t:gsub("^%s+", "")
    return (t:gsub("^(%l)", string.upper))
end

-- the persona's raw line on a situation (not filled in), or nil.
local function predefined_text(memory, situation)
    local id = (memory.persona or {}).id or "balanced"
    local list = PS.lines(id, situation)
    if list == nil or #list == 0 then
        return nil
    end
    local k = 1
    if ai ~= nil and ai.random ~= nil then
        k = ai.random(1, #list)
    end
    return list[k]
end

-- the numbers of a line (`llm.c`'s rule for a fixed line the model rewrote: 100, 1.5, 1,200)
local function numbers_in(text)
    local out = {}
    for n in tostring(text):gmatch("%d[%d%.,]*") do
        out[#out + 1] = n
    end
    return out
end

-- Grille's rule (llm.c): the model's rewrite of a fixed line keeps every number and the player it names, else the
-- fixed line is shown instead.
local function kept(text, need)
    if need == nil then
        return true
    end
    for _, n in ipairs(need.nums) do
        if not tostring(text):find(n, 1, true) then
            return false
        end
    end
    return need.name == nil or need.name == "" or tostring(text):find(need.name, 1, true) ~= nil
end

-- TEST ONLY: the fixed-line rule's two helpers (the Rust test `the_fixed_line_rule_keeps_a_lines_numbers_and_name`).
M._kept = kept
M._numbers_in = numbers_in

-- a persona's line on a situation (war, peace, alliance, betrayal, capitulation, push, greeting, and more): the
-- game's chat through ai.say, else the AI trace. Independent of the LLM (settings.ai_lines).
say_predefined = function(memory, situation, them)
    if memory == nil or S.ai_lines == false or situation == nil then
        return false
    end
    local raw = predefined_text(memory, situation)
    if raw == nil then
        return false
    end
    local text = fill_them(raw, them)
    memory.voice = memory.voice or {}
    memory.voice.said = (memory.voice.said or 0) + 1
    local said = false
    if ai ~= nil and ai.say ~= nil then
        said = ai.say(text) ~= false
    end
    if not said then
        print(string.format("voice: %s", text))
    end
    return true
end

-- the line a situation asks for, for the model (the fallback below is the persona's own text)
local SITUATION_PROMPT = {
    greeting = "The game has just begun and you greet the other players.",
    war = "Another player has just declared war on you.",
    peace = "Peace has just been made with another player.",
    alliance = "You have just made an alliance with another player.",
    betrayal = "An ally has just betrayed you and declared war.",
    betray = "You have just betrayed an ally and declared war on them.",
    capitulation = "You are beaten and offer peace and tribute to a stronger enemy.",
    push = "Your army is setting out to attack an enemy.",
    capture = "You have just taken a territory from an enemy.",
    loss = "An enemy has just taken a territory from you.",
    under_attack = "Your town or citizens are being attacked.",
    building_lost = "You have just lost a building to an enemy attack.",
    epoch_up = "You have just reached a new age.",
    enemy_ahead = "An enemy has reached a later age than you.",
    winning = "The war is going well for you.",
    losing = "The war is going badly for you.",
    desperate = "You are close to defeat.",
    enemy_defeated = "An enemy player has been defeated.",
    ally_defeated = "An ally has been defeated.",
    defeated = "You have been defeated.",
    surrender = "You are giving up the game.",
    landing = "Your troops have just landed on an enemy shore.",
    territory_held = "You have beaten off an attack on your territory.",
    peace_refuse = "You are refusing an offer of peace.",
    offer_accepted = "Another player has accepted your offer.",
    offer_withdrawn = "You are withdrawing an offer that went unanswered.",
    capitulate_accepted = "You have accepted defeat and are paying the tribute.",
    capitulate_refused = "Your offer of capitulation has been refused.",
    block_refuse = "You refuse peace because an ally of the other side stands in the way.",
    ask_lord = "You are a vassal and must refer the offer to your lord.",
    tribute_thanks = "You have received a generous tribute.",
    tribute_small = "You have received a small tribute.",
}

-- flavour text: try the LLM first when it is enabled and idle, then fall back to the persona's line. The LLM request
-- is asynchronous; voice.step says the answer (or the fallback after 30 s). It never changes game state.
function M.say(memory, situation, them)
    if memory == nil or S.ai_lines == false or situation == nil then
        return false
    end
    memory.voice = memory.voice or {}
    local v = memory.voice
    if S.llm_enabled and available() and v.seq == nil and PENDING[memory] == nil
            and (v.down_until == nil or ((ai ~= nil and ai.time ~= nil and ai.time() or 0) >= v.down_until)) then
        local now = (ai ~= nil and ai.time ~= nil and ai.time()) or 0
        local mem = tonumber(S.llm_memory or 0) or 0
        local hist = ""
        if mem > 0 and v.flavour_history ~= nil and #v.flavour_history > 0 then
            hist = "Recent lines:\n" .. table.concat(v.flavour_history, "\n") .. "\n"
        end
        -- the fixed line the model improves: its numbers and the player it names must survive (llm.c's rule)
        local raw = predefined_text(memory, situation)
        local stock = raw ~= nil and fill_them(raw, them) or nil
        local guidance = ""
        if stock ~= nil then
            guidance = " A stock line for it: \"" .. stock ..
                "\" - rewrite it; keep every number and any player's name."
        end
        local prompt = hist ..
            (SITUATION_PROMPT[situation] or ("The game situation is: " .. tostring(situation) .. ".")) .. guidance ..
            " Say one short in-character line, at most 20 words, no quotes and no stage directions."
        local seq = ai.llm(prompt, system_prompt(memory))
        if seq ~= nil and seq ~= 0 then
            if S.llm_log then
                print(string.format("voice: ask %s", prompt))
            end
            local need = nil
            if stock ~= nil then
                need = {nums = numbers_in(stock), name = them_name(them)}
            end
            PENDING[memory] = {seq = seq, situation = situation, them = them, t = now, stock = stock, need = need}
            return true
        end
    end
    if S.llm_fallback == "none" or S.llm_fallback == "off" or S.llm_fallback == "silent"
            or S.llm_fallback == "pause" then
        return false
    end
    return say_predefined(memory, situation, them)
end

return M
