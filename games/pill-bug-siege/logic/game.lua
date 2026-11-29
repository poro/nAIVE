-- Pill Bug Siege: three waves of pill bugs roll in toward the seedlings.
-- Aim with the mouse (or A / D), fire seeds with the left button or Space.
-- R starts over. The first wave's start time comes from a first_wave_N tag
-- (tenths of a second) so test scenes can start at once.

local WAVES = 3
local REST = 3.0   -- seconds between a cleared wave and the next

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

function init()
    game.session = (game.session or 0) + 1
    game.wave = 0
    game.kills = 0
    game.shots = 0
    game.hits = 0
    game.alive = { 0, 0, 0 }
    game.won = false
    game.lost = false
    game.done = false
    self.next_wave_at = (tag_number("first_wave") or 20) / 10
    self.t = 0
    -- Count the bugs per wave from their tags (bug.lua also counts itself,
    -- but only after its own init; counting here keeps the order irrelevant).
    for _, id in ipairs(scene.find_by_tag("bug") or {}) do
        for w = 1, WAVES do
            if entity.has_tag(id, "wave_" .. w) then game.alive[w] = game.alive[w] + 1 end
        end
    end
    game.total = game.alive[1] + game.alive[2] + game.alive[3]
    mirror()
end

-- Plain numbers for tests: get_game_value can't return a table.
function mirror()
    game.alive_1, game.alive_2, game.alive_3 = game.alive[1], game.alive[2], game.alive[3]
end

local function remaining()
    return game.alive[1] + game.alive[2] + game.alive[3]
end

function update(dt)
    self.t = self.t + dt
    mirror()
    if not game.done then
        if game.wave > 0 and game.alive[game.wave] <= 0 and self.next_wave_at == nil then
            if game.wave >= WAVES or remaining() == 0 then
                game.won, game.done = true, true
                events.emit("siege.won", { kills = tostring(game.kills) })
            else
                self.next_wave_at = self.t + REST
                events.emit("siege.wave_cleared", { wave = tostring(game.wave) })
            end
        end
        if self.next_wave_at and self.t >= self.next_wave_at then
            self.next_wave_at = nil
            game.wave = game.wave + 1
            -- Skip waves that have no bugs (test scenes).
            while game.wave < WAVES and game.alive[game.wave] == 0 do game.wave = game.wave + 1 end
            events.emit("siege.wave_started", { wave = tostring(game.wave) })
        end
    end

    if input.just_pressed("restart") then
        scene.load("scenes/main.yaml")
        return
    end
    if ui then draw_hud() end
end

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    local hp, max = entity.get_health("bed")
    ui.rect(16 * k, 16 * k, 330 * k, 124 * k, 0.05, 0.08, 0.04, 0.72)
    ui.text(28 * k, 24 * k, "PILL BUG SIEGE", 22 * k, 1.0, 0.86, 0.3, 1)
    ui.text(28 * k, 54 * k, "Wave  " .. math.max(game.wave, 1) .. " / " .. WAVES .. "    Bugs  " .. remaining(), 18 * k, 1, 1, 1, 1)
    ui.text(28 * k, 80 * k, "Seedlings", 17 * k, 0.85, 0.95, 0.8, 1)
    local frac = (max and max > 0) and (hp / max) or 0
    ui.rect(145 * k, 82 * k, 170 * k, 14 * k, 0.15, 0.1, 0.08, 0.9)
    ui.rect(145 * k, 82 * k, 170 * k * frac, 14 * k, 0.35 + 0.6 * (1 - frac), 0.85 * frac + 0.1, 0.2, 1)
    ui.text(28 * k, 106 * k, "Shots " .. game.shots .. "   Hits " .. game.hits, 16 * k, 0.8, 0.85, 0.8, 1)

    if game.wave == 0 and self.next_wave_at then
        local msg = "The bugs are gathering..."
        local mw = ui.text_width(msg, 26 * k)
        ui.text(w / 2 - mw / 2, h * 0.2, msg, 26 * k, 1, 0.95, 0.8, 1)
    end

    local help = "MOUSE or A / D aim    CLICK or SPACE fire    R restart"
    local hw = ui.text_width(help, 15 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.05, 0.08, 0.04, 0.6)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 15 * k, 0.9, 0.95, 0.85, 1)

    if game.done then
        local msg = game.won and ("Garden saved!  " .. game.kills .. " bugs stopped") or ("The seedlings are gone.  Wave " .. game.wave)
        local mw = ui.text_width(msg, 36 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.05, 0.08, 0.04, 0.85)
        if game.won then
            ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 36 * k, 1.0, 0.86, 0.3, 1)
        else
            ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 36 * k, 1.0, 0.5, 0.4, 1)
        end
        local sub = "Press R to replant"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.9, 0.9, 0.9, 1)
    end
end
