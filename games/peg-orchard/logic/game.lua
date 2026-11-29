-- Peg Orchard: drop 8 seeds through the orchard and score 300 points.
-- Peg Orchard: drop 8 seeds through the orchard and score 300 points.
-- A/D move the dropper, Space drops a seed, Q/E blow a gust on the falling
-- seed (3 per seed), R restarts.

local SEEDS = 8
local TARGET = 300
local GUSTS = 3
local STUCK_AFTER = 10   -- seconds before a seed caught on a peg is written off
local LIMIT_X = 4.7

function init()
    game.score = 0
    game.settled = 0
    game.dropped = 0
    game.counted = {}
    game.bell_hits = 0
    game.active = nil
    game.won = false
    game.lost = false
    game.target = TARGET
    game.seeds = SEEDS
    self.x = 0
    self.t = 0
    self.active_time = 0
    self.gusts = GUSTS
    self.done_emitted = false
end

local function drop()
    game.dropped = game.dropped + 1
    local id = "seed_" .. game.dropped
    -- A little jitter so the same column does not always land the same way.
    local jitter = (math.sin(game.dropped * 12.9898 + self.t * 7.0) * 0.04)
    entity.spawn_ex({
        id = id,
        mesh = "procedural:sphere",
        material = "assets/materials/seed.yaml",
        position = { self.x + jitter, 11.0, 0 },
        scale = { 0.6, 0.6, 0.6 },
        rigid_body = "dynamic",
        collider = { shape = "sphere", radius = 0.3, restitution = 0.35, friction = 0.3 },
    })
    entity.add_tag(id, "seed")
    game.active = id
    self.active_time = 0
    self.gusts = GUSTS
    events.emit("orchard.dropped", { seed = id, x = self.x })
end

local function finished()
    return game.won or game.lost
end

function update(dt)
    self.t = self.t + dt

    if not finished() then
        if (game.score or 0) >= TARGET then
            game.won = true
        elseif game.settled >= SEEDS then
            game.lost = true
        end
        if finished() and not self.done_emitted then
            self.done_emitted = true
            events.emit(game.won and "orchard.won" or "orchard.lost", { score = game.score })
        end
    end

    if input.just_pressed("restart") and scene and scene.load then
        scene.load("scenes/main.yaml")
        return
    end

    if not finished() then
        local speed = 5.0
        if input.pressed("move_left") then self.x = self.x - speed * dt end
        if input.pressed("move_right") then self.x = self.x + speed * dt end
        self.x = math.clamp(self.x, -LIMIT_X, LIMIT_X)
        entity.set_position("dropper", self.x, 11.6 + math.sin(self.t * 3) * 0.05, 0)
        entity.set_rotation("dropper", 180, 0, 0)

        if game.active == nil and game.dropped < SEEDS and input.just_pressed("drop") then
            drop()
        end
    end

    -- The falling seed: gusts, and writing it off if it gets stuck.
    if game.active then
        self.active_time = self.active_time + dt
        if self.gusts > 0 then
            local push = 0
            if input.just_pressed("gust_left") then push = -1.6 end
            if input.just_pressed("gust_right") then push = 1.6 end
            if push ~= 0 then
                physics.apply_impulse(game.active, push, 0.4, 0)
                self.gusts = self.gusts - 1
                events.emit("orchard.gust", { seed = game.active })
            end
        end
        if self.active_time > STUCK_AFTER then
            local id = game.active
            game.counted[id] = true
            game.settled = game.settled + 1
            game.active = nil
            events.emit("orchard.stuck", { seed = id })
            entity.destroy(id)
        end
    end

    if ui then draw_hud() end
end

local CUPS = { 10, 25, 50, 150, 50, 25, 10 }

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    -- ui sizes are physical pixels; scale to a 1280-wide reference so the
    -- HUD reads the same on a Retina window.
    local k = w / 1280
    ui.rect(16 * k, 16 * k, 280 * k, 96 * k, 0.05, 0.04, 0.03, 0.72)
    ui.text(28 * k, 24 * k, "PEG ORCHARD", 22 * k, 1.0, 0.85, 0.45, 1)
    ui.text(28 * k, 52 * k, "Score  " .. game.score .. " / " .. TARGET, 19 * k, 1, 1, 1, 1)
    ui.text(28 * k, 78 * k, "Seeds  " .. (SEEDS - game.dropped) .. "    Gusts  " .. (game.active and self.gusts or GUSTS), 17 * k, 0.85, 0.9, 0.8, 1)

    -- Cup values, placed over the cups with the camera's projection.
    if camera then
        for i, v in ipairs(CUPS) do
            local sx, sy, vis = camera.world_to_screen(-5.25 + (i - 0.5) * 1.5, 1.05, 0.5)
            if vis then
                local t = tostring(v)
                local tw = ui.text_width(t, 18 * k)
                ui.text(sx - tw / 2, sy, t, 18 * k, 1, v >= 150 and 0.85 or 1, v >= 150 and 0.3 or 1, 1)
            end
        end
    end

    local help = "A / D move    SPACE drop    Q / E gust    R restart"
    local hw = ui.text_width(help, 16 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.05, 0.04, 0.03, 0.6)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 16 * k, 0.9, 0.9, 0.85, 1)

    if finished() then
        local msg = game.won and ("HARVEST!  " .. game.score .. " points") or ("Out of seeds:  " .. game.score .. " / " .. TARGET)
        local mw = ui.text_width(msg, 40 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.05, 0.04, 0.03, 0.82)
        if game.won then
            ui.text(w / 2 - mw / 2, h / 2 - 38 * k, msg, 40 * k, 1.0, 0.85, 0.3, 1)
        else
            ui.text(w / 2 - mw / 2, h / 2 - 38 * k, msg, 40 * k, 1.0, 0.5, 0.4, 1)
        end
        local sub = "Press R to plant again"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.9, 0.9, 0.9, 1)
    end
end
