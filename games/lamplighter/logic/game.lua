-- Lamplighter's Round: light every lamp in the courtyard before dark.
-- WASD walk, mouse looks, Space jumps, Shift runs, R starts over.
-- The round length comes from the game entity's dusk_N tag (seconds).

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

function init()
    self.lamps = scene.find_by_tag("lamp") or {}
    table.sort(self.lamps)
    game.lamps = #self.lamps
    game.lit = 0
    game.lit_lamps = {}
    game.gusts = 0
    game.dusk = tag_number("dusk") or 75
    game.time_left = game.dusk
    game.won = false
    game.lost = false
    game.done = false
    self.t = 0
    events.emit("round.started", { lamps = tostring(game.lamps) })
end

function update(dt)
    self.t = self.t + dt
    if not game.done then
        game.time_left = math.max(0, game.time_left - dt)
        if game.lit >= game.lamps then
            game.won, game.done = true, true
            events.emit("round.won", { time_left = string.format("%.1f", game.time_left) })
        elseif game.time_left <= 0 then
            game.lost, game.done = true, true
            events.emit("round.lost", { lit = tostring(game.lit) })
        end
    end

    -- The sky darkens with the clock; the lamps you light carry the scene.
    local light = math.max(0, game.time_left / game.dusk)
    entity.set_light("dusk_glow", 140 * light * light)

    -- The lantern the lamplighter carries bobs beside them.
    local px, py, pz = entity.get_position("player")
    local _, yaw = entity.get_rotation("player")
    local r = math.rad((yaw or 0) - 60)
    entity.set_position("lantern", px - math.sin(r) * 0.55, py + 0.35 + math.sin(self.t * 4) * 0.05, pz - math.cos(r) * 0.55)

    if input.just_pressed("restart") then
        scene.load("scenes/main.yaml")
        return
    end

    if ui then draw_hud() end
end

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280

    -- A marker over every unlit lamp, so you can find them in the dusk.
    if camera then
        for _, id in ipairs(self.lamps) do
            local hx, hy, hz = entity.get_position(id .. "_head")
            local sx, sy, vis = camera.world_to_screen(hx, hy + 0.7, hz)
            if vis and not game.lit_lamps[id] then
                ui.rect(sx - 6 * k, sy - 6 * k, 12 * k, 12 * k, 1.0, 0.75, 0.3, 0.9)
            end
        end
    end

    ui.rect(16 * k, 16 * k, 300 * k, 96 * k, 0.06, 0.04, 0.08, 0.72)
    ui.text(28 * k, 24 * k, "LAMPLIGHTER'S ROUND", 20 * k, 1.0, 0.78, 0.45, 1)
    ui.text(28 * k, 52 * k, "Lamps  " .. game.lit .. " / " .. game.lamps, 19 * k, 1, 1, 1, 1)
    local t = math.ceil(game.time_left)
    local warn = game.time_left < 15
    ui.text(28 * k, 78 * k, "Dark in  " .. t .. " s", 17 * k, 1, warn and 0.45 or 0.9, warn and 0.4 or 0.8, 1)

    local help = "WASD walk    MOUSE look    SPACE jump    SHIFT run    R restart"
    local hw = ui.text_width(help, 15 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.06, 0.04, 0.08, 0.6)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 15 * k, 0.9, 0.88, 0.85, 1)

    if game.done then
        local msg = game.won and string.format("Every lamp lit, %d s to spare", math.floor(game.time_left))
            or string.format("Dark.  %d of %d lamps lit", game.lit, game.lamps)
        local mw = ui.text_width(msg, 36 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.06, 0.04, 0.08, 0.85)
        if game.won then
            ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 36 * k, 1.0, 0.82, 0.45, 1)
        else
            ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 36 * k, 0.75, 0.7, 1.0, 1)
        end
        local sub = "Press R for another round"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.9, 0.9, 0.9, 1)
    end
end
