-- A chime stone. Struck (chime.strike) or reached by a neighbour's ripple
-- (chime.rang), it rings once per strike: it plays its note, glows, and, if
-- it is a stone or a boulder, passes the ripple on with its own chime.rang.
-- Pebbles (size 1) stop it; stones reach the four neighbours, boulders all
-- eight. Gold stones stay lit once rung.

local DELAY = 0.16     -- seconds between one stone and the next in a ripple
local SOUNDS = { "assets/audio/chime_low.wav", "assets/audio/chime_mid.wav", "assets/audio/chime_high.wav" }

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

function init()
    self.row = tag_number("row")
    self.col = tag_number("col")
    self.size = tag_number("size") or 1
    self.gold = entity.has_tag(_entity_string_id, "gold")
    self.last = 0        -- the strike this stone last rang for
    self.wait = nil      -- seconds until a scheduled ring
    self.glow = 0
    self.lit = false

    events.on("chime.strike", function(e)
        if e.data.stone == _entity_string_id then schedule(e.data.strike, 0) end
    end)
    events.on("chime.rang", function(e)
        local d = e.data
        if d.size < 2 or d.strike == self.last or self.wait then return end
        local dr, dc = math.abs(self.row - d.row), math.abs(self.col - d.col)
        local near = (d.size == 2 and dr + dc == 1) or (d.size == 3 and math.max(dr, dc) == 1)
        if near then schedule(d.strike, DELAY) end
    end)
end

function schedule(strike, delay)
    if strike == self.last or self.wait then return end
    self.strike = strike
    self.wait = delay
    game.pending = (game.pending or 0) + 1
    game.activity = game.clock or 0
end

local function ring()
    self.wait = nil
    self.last = self.strike
    game.pending = math.max(0, (game.pending or 1) - 1)
    game.activity = game.clock or 0
    game.rings = (game.rings or 0) + 1
    self.glow = 1.0
    if self.gold and not self.lit then
        self.lit = true
        game.gold_lit = (game.gold_lit or 0) + 1
        audio.play_sfx(_entity_string_id, "assets/audio/chime_gold.wav", 0.8)
    else
        audio.play_sfx(_entity_string_id, SOUNDS[self.size], 0.6)
    end
    events.emit("chime.rang", { stone = _entity_string_id, row = self.row, col = self.col, size = self.size, strike = self.strike })
end

function update(dt)
    if self.wait then
        self.wait = self.wait - dt
        if self.wait <= 0 then ring() end
    end
    if self.glow > 0 then self.glow = math.max(0, self.glow - dt * 0.8) end
    local g = self.glow
    if self.lit then
        entity.set_emission(_entity_string_id, 1.6 + g * 3, 1.1 + g * 2, 0.2)
        entity.set_light(_entity_string_id, 4 + g * 14)
    elseif self.gold then
        -- Unrung gold glows faintly so you can see what to aim for.
        entity.set_emission(_entity_string_id, 0.3 + g * 2.0, 0.2 + g * 2.6, 0.03 + g * 3.5)
        entity.set_light(_entity_string_id, g * 16)
    else
        entity.set_emission(_entity_string_id, g * 2.0, g * 2.6, g * 3.8)
        entity.set_light(_entity_string_id, g * 16)
    end
end
