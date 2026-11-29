-- Chime Pond: ring every gold stone with the strikes you have. Striking a
-- stone sends a ripple through its neighbours (see stone.lua).
--   Arrow keys / WASD move the ring, Space / Enter strike (or click a stone)
--   R retries the pond, N goes on to the next one once it is cleared.
-- Each level is its own scene; this entity's tags give the level number,
-- the number of levels and the strike budget.

local N, SPACING = 7, 2.4
local SETTLE = 0.45   -- quiet seconds before a strike's ripple counts as over

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

local function cell_pos(r, c)
    local half = (N - 1) * SPACING / 2
    return c * SPACING - half, r * SPACING - half
end

function init()
    game.level = tag_number("level") or 1
    game.levels = tag_number("levels") or 3
    game.strikes = tag_number("strikes") or 3
    game.strikes_left = game.strikes
    game.strike = 0
    game.pending = 0
    game.rings = 0
    game.clock = 0
    game.activity = 0
    game.gold_total = #(scene.find_by_tag("gold") or {})
    game.gold_lit = 0
    game.cleared = false
    game.failed = false
    self.r, self.c = 3, 3
    self.waiting = false
    self.t = 0
    audio.play_music("assets/audio/pond.wav", 0.35, 1.5)
    events.emit("pond.started", { level = tostring(game.level) })
end

local function strike(r, c)
    if game.cleared or game.failed or game.strikes_left <= 0 or self.waiting then return end
    game.strikes_left = game.strikes_left - 1
    game.strike = game.strike + 1
    self.waiting = true
    game.activity = game.clock
    local id = "stone_" .. r .. "_" .. c
    if entity.exists(id) then
        events.emit("chime.strike", { stone = id, strike = game.strike })
    else
        audio.play_sfx("tap", "assets/audio/tap.wav", 0.7)   -- open water
    end
    events.emit("pond.struck", { row = tostring(r), col = tostring(c) })
end

local function pick_with_mouse()
    if not (camera and camera.screen_to_ray) then return end
    local mx, my = input.mouse_position()
    local ox, oy, oz, dx, dy, dz = camera.screen_to_ray(mx, my)
    local hit, eid = physics.hitscan(ox, oy, oz, dx, dy, dz, 100)
    if hit and eid then
        local r, c = string.match(eid, "^stone_(%d+)_(%d+)$")
        if r then self.r, self.c = tonumber(r), tonumber(c) strike(self.r, self.c) end
    end
end

function update(dt)
    self.t = self.t + dt
    game.clock = self.t

    if input.just_pressed("retry") then scene.load("scenes/level_" .. game.level .. ".yaml") return end
    if game.cleared and input.just_pressed("next") and game.level < game.levels then
        scene.load("scenes/level_" .. (game.level + 1) .. ".yaml")
        return
    end

    if input.just_pressed("up") then self.r = math.max(0, self.r - 1) end
    if input.just_pressed("down") then self.r = math.min(N - 1, self.r + 1) end
    if input.just_pressed("left") then self.c = math.max(0, self.c - 1) end
    if input.just_pressed("right") then self.c = math.min(N - 1, self.c + 1) end
    if input.just_pressed("strike") then strike(self.r, self.c) end
    if input.just_pressed("click") then pick_with_mouse() end

    local x, z = cell_pos(self.r, self.c)
    entity.set_position("selector", x, 0.7 + 0.08 * math.sin(self.t * 3), z)
    entity.set_rotation("selector", 0, self.t * 40, 0)

    -- When a strike's ripple has gone quiet, see where the pond stands.
    if self.waiting and game.pending == 0 and game.clock - game.activity > SETTLE then
        self.waiting = false
        if game.gold_lit >= game.gold_total then
            game.cleared = true
            audio.play_sfx("clear", "assets/audio/clear.wav", 0.8)
            events.emit("pond.cleared", { level = tostring(game.level) })
        elseif game.strikes_left <= 0 then
            game.failed = true
            events.emit("pond.failed", { level = tostring(game.level) })
        end
    end

    if ui then draw_hud() end
end

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    ui.rect(16 * k, 16 * k, 300 * k, 100 * k, 0.04, 0.05, 0.1, 0.72)
    ui.text(28 * k, 24 * k, "CHIME POND  " .. game.level .. " / " .. game.levels, 22 * k, 0.75, 0.85, 1.0, 1)
    ui.text(28 * k, 54 * k, "Gold rung  " .. game.gold_lit .. " / " .. game.gold_total, 18 * k, 1.0, 0.86, 0.4, 1)
    ui.text(28 * k, 80 * k, "Strikes  " .. game.strikes_left .. " / " .. game.strikes, 18 * k, 1, 1, 1, 1)
    local legend = "Pebbles stop the ripple.  Stones pass it to 4 neighbours.  Boulders to all 8."
    local lw = ui.text_width(legend, 15 * k)
    ui.text(w / 2 - lw / 2, h - 66 * k, legend, 15 * k, 0.8, 0.85, 0.95, 1)
    local help = "ARROWS / WASD move    SPACE strike (or click a stone)    R retry"
    local hw = ui.text_width(help, 15 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.04, 0.05, 0.1, 0.6)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 15 * k, 0.85, 0.9, 1, 1)
    if game.cleared or game.failed then
        local msg, sub
        if game.cleared and game.level < game.levels then
            msg, sub = "The pond sings!", "Press N for the next pond"
        elseif game.cleared then
            msg, sub = "Every pond sings. You're done!", "Press R to play this pond again"
        else
            msg, sub = "The gold stays silent", "Press R to try again"
        end
        local mw = ui.text_width(msg, 38 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.04, 0.05, 0.1, 0.85)
        ui.text(w / 2 - mw / 2, h / 2 - 38 * k, msg, 38 * k, game.cleared and 1.0 or 0.7, game.cleared and 0.86 or 0.75, game.cleared and 0.4 or 1.0, 1)
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.9, 0.9, 0.9, 1)
    end
end
