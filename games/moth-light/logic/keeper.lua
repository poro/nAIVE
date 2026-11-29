-- Lamp Against the Moths: three waves of moths (one GPU swarm) fly at the
-- lighthouse lamp. Sweep the beam across them before they smother it.
--   Mouse or A / D   aim the beam
--   Space or click   hold to burn (the lamp overheats after 2.5 s)
--   E                drop a flare where the beam points (3 per wave)
--   R                start over
-- The first wave's delay comes from a first_wave_N tag (tenths of a second).

local SWARM = "moths"
local WAVES = { 1500, 4000, 10000 }
local REST = 5
local SPAWN_DISTANCE = 52
local BEAM_FROM, BEAM_TO = 2.0, 26.0
local BEAM_RADIUS = 1.0
local BEAM_DPS = 24           -- damage per second; moths have 2 health
local HEAT_TIME = 2.5         -- seconds of burning to overheat
local COOL_TIME = 2.0         -- seconds to cool from full
local FLARES = 3
local TURN = 2.6

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

local function start_wave(n)
    game.wave = n
    game.state = "fighting"
    local count = WAVES[n]
    local groups = 3 + n
    local left = count
    for k = 1, groups do
        local a = (k / groups) * 2 * math.pi + n * 0.9
        local size = (k == groups) and left or math.floor(count / groups)
        left = left - size
        swarm.spawn(SWARM, size, math.cos(a) * SPAWN_DISTANCE, 0, math.sin(a) * SPAWN_DISTANCE, 9)
    end
    self.flares = FLARES
    events.emit("moths.wave_started", { wave = tostring(n), count = tostring(count) })
end

function init()
    game.wave = 0
    game.state = "starting"
    game.kills = 0
    game.won = false
    game.lost = false
    game.heat = 0
    self.timer = (tag_number("first_wave") or 40) / 10
    self.aim = 0
    self.overheated = false
    self.flares = FLARES
    self.flash = 0
    self.mx = nil

    events.on("swarm.kills", function(e)
        if e.data.swarm == SWARM then game.kills = game.kills + math.floor(e.data.count) end
    end)
    events.on("swarm.cleared", function(e)
        if e.data.swarm ~= SWARM or game.state ~= "fighting" then return end
        events.emit("moths.wave_cleared", { wave = tostring(game.wave) })
        if game.wave >= #WAVES then
            game.state = "won"
            game.won = true
            events.emit("moths.won", { kills = tostring(game.kills) })
        else
            game.state = "resting"
            self.timer = REST
        end
    end)
end

local function aim_from_mouse()
    if not camera or not camera.screen_to_ray then return end
    local mx, my = input.mouse_position()
    if self.mx == nil then self.mx, self.my = mx, my return end
    if math.abs(mx - self.mx) + math.abs(my - self.my) < 0.5 then return end
    self.mx, self.my = mx, my
    local ox, oy, oz, dx, dy, dz = camera.screen_to_ray(mx, my)
    if not dy or dy >= -0.01 then return end
    local t = (1.4 - oy) / dy
    local gx, gz = ox + dx * t, oz + dz * t
    if gx * gx + gz * gz > 1 then self.aim = math.atan(gx, -gz) end
end

function update(dt)
    if input.just_pressed("restart") then
        scene.load("scenes/main.yaml")
        return
    end

    if game.state == "starting" or game.state == "resting" then
        self.timer = self.timer - dt
        if self.timer <= 0 then start_wave(game.wave + 1) end
    end
    game.alive = swarm.alive(SWARM)

    local playing = game.state == "fighting" or game.state == "resting" or game.state == "starting"
    if input.pressed("aim_left") then self.aim = self.aim - TURN * dt end
    if input.pressed("aim_right") then self.aim = self.aim + TURN * dt end
    aim_from_mouse()
    local dx, dz = math.sin(self.aim), -math.cos(self.aim)
    game.aim = self.aim

    local firing = playing and input.pressed("fire") and not self.overheated
    if firing then
        game.heat = math.min(1, game.heat + dt / HEAT_TIME)
        swarm.damage_line(SWARM, dx * BEAM_FROM, 1.4, dz * BEAM_FROM, dx * BEAM_TO, 1.4, dz * BEAM_TO, BEAM_RADIUS, BEAM_DPS * dt)
        if game.heat >= 1 then
            self.overheated = true
            events.emit("moths.overheated", {})
        end
    else
        game.heat = math.max(0, game.heat - dt / COOL_TIME)
        if self.overheated and game.heat <= 0.35 then self.overheated = false end
    end

    local mid = (BEAM_FROM + BEAM_TO) / 2
    entity.set_visible("beam", firing)
    entity.set_position("beam", dx * mid, 1.4, dz * mid)
    entity.set_scale("beam", 0.6, 0.3, BEAM_TO - BEAM_FROM)
    entity.set_rotation("beam", 0, -math.deg(self.aim), 0)
    entity.set_light("beam", firing and 60 or 0)
    entity.set_position("aim_marker", dx * 14, 1.4, dz * 14)

    if playing and input.just_pressed("flare") and self.flares > 0 then
        self.flares = self.flares - 1
        swarm.damage_sphere(SWARM, dx * 14, 1.4, dz * 14, 7, 5)
        self.flash = 0.5
        if ui then ui.flash(1.0, 0.85, 0.5, 0.35, 0.3) end
        if camera then camera.shake(0.25, 0.3) end
        events.emit("moths.flare", {})
    end
    if self.flash > 0 then
        self.flash = self.flash - dt
        entity.set_scale("aim_marker", 0.6 + self.flash * 18, 0.6 + self.flash * 18, 0.6 + self.flash * 18)
    else
        entity.set_scale("aim_marker", 0.6, 0.6, 0.6)
    end
    game.flares = self.flares
    game.overheated = self.overheated

    if ui then draw_hud(firing) end
end

function draw_hud(firing)
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    local hp, max = entity.get_health("lamp")
    ui.rect(16 * k, 16 * k, 330 * k, 150 * k, 0.03, 0.04, 0.08, 0.75)
    ui.text(28 * k, 24 * k, "LAMP AGAINST THE MOTHS", 20 * k, 1.0, 0.88, 0.55, 1)
    ui.text(28 * k, 52 * k, "Wave  " .. math.max(game.wave, 1) .. " / " .. #WAVES .. "    Moths  " .. game.alive, 17 * k, 1, 1, 1, 1)
    ui.text(28 * k, 78 * k, "Lamp", 16 * k, 0.9, 0.9, 1, 1)
    local f = (max and max > 0) and (hp / max) or 0
    ui.rect(100 * k, 80 * k, 220 * k, 12 * k, 0.12, 0.1, 0.1, 0.9)
    ui.rect(100 * k, 80 * k, 220 * k * f, 12 * k, 1.0, 0.75 * f + 0.2, 0.3, 1)
    ui.text(28 * k, 102 * k, "Heat", 16 * k, 0.9, 0.9, 1, 1)
    ui.rect(100 * k, 104 * k, 220 * k, 12 * k, 0.12, 0.1, 0.1, 0.9)
    if self.overheated then
        ui.rect(100 * k, 104 * k, 220 * k * game.heat, 12 * k, 1.0, 0.25, 0.2, 1)
    else
        ui.rect(100 * k, 104 * k, 220 * k * game.heat, 12 * k, 1.0, 0.6, 0.2, 1)
    end
    ui.text(28 * k, 126 * k, "Flares  " .. self.flares .. "    Burned  " .. string.format("%d", game.kills), 16 * k, 0.85, 0.85, 0.95, 1)

    if game.state == "starting" or game.state == "resting" then
        local msg = game.state == "starting" and "Something is coming to the light..." or ("Wave " .. game.wave .. " burned off. Next in " .. math.ceil(self.timer))
        local mw = ui.text_width(msg, 24 * k)
        ui.text(w / 2 - mw / 2, h * 0.18, msg, 24 * k, 1, 0.92, 0.7, 1)
    end
    local help = "MOUSE or A / D aim    HOLD CLICK or SPACE burn    E flare    R restart"
    local hw = ui.text_width(help, 15 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.03, 0.04, 0.08, 0.6)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 15 * k, 0.9, 0.9, 0.95, 1)

    if game.won or game.lost then
        local msg = game.won and (string.format("Dawn. The lamp held: %d moths burned", game.kills)) or ("The lamp went dark in wave " .. game.wave)
        local mw = ui.text_width(msg, 32 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.03, 0.04, 0.08, 0.85)
        if game.won then
            ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 32 * k, 1.0, 0.88, 0.55, 1)
        else
            ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 32 * k, 0.7, 0.75, 1.0, 1)
        end
        local sub = "Press R to relight"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.9, 0.9, 0.9, 1)
    end
end
