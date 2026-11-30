-- Quarry Blast: knock stone blocks off the ledge into the pit with three
-- charges. Arrow keys / WASD move the charge marker, Space sets it off.
-- A charge throws every block within 3.5 m away from it and upward
-- (physics.apply_impulse), shakes the camera and kicks up dust. R restarts.

local CHARGES, TARGET = 3, 16
local RADIUS, POWER = 3.5, 26
local SETTLE = 2.5     -- seconds to let the blocks land before the next charge

function init()
    self.blocks = scene.find_by_tag("block") or {}
    self.mx, self.mz = 0, 2.0
    self.settle = 0
    self.dust = {}
    self.t = 0
    game.blocks = #self.blocks
    game.charges = CHARGES
    game.knocked = 0
    game.target = TARGET
    game.done, game.won = false, false
end

local function count_knocked()
    local n = 0
    for _, id in ipairs(self.blocks) do
        local _, y = entity.get_position(id)
        if y < -1.5 then n = n + 1 end
    end
    return n
end

local function detonate()
    game.charges = game.charges - 1
    local thrown = 0
    for _, id in ipairs(self.blocks) do
        local x, y, z = entity.get_position(id)
        local dx, dz = x - self.mx, z - self.mz
        local d = math.sqrt(dx * dx + dz * dz + (y - 0.3) ^ 2)
        if d < RADIUS then
            local f = POWER * (1 - d / RADIUS) + 4
            local h = math.max(0.3, math.sqrt(dx * dx + dz * dz))
            physics.apply_impulse(id, dx / h * f, f * 0.9, dz / h * f)
            thrown = thrown + 1
        end
    end
    if camera then camera.shake(0.6, 0.7) end
    if ui then ui.flash(1.0, 0.85, 0.5, 0.5, 0.25) end
    -- Sparks and a dust cloud. Particles draw from the engine after 0.1.26
    -- (#106); on 0.1.26 itself these run unseen and the cubes below carry it.
    if particles then
        particles.spawn_burst(self.mx, 0.5, self.mz, 120, {
            speed_min = 5, speed_max = 12, lifetime_min = 0.35, lifetime_max = 0.9,
            size_start = 0.22, size_end = 0.04, gravity_scale = 1.0, spread = 75,
            r = 1.0, g = 0.6, b = 0.15, r_end = 0.9, g_end = 0.25, b_end = 0.05,
        })
        particles.spawn_burst(self.mx, 0.4, self.mz, 160, {
            speed_min = 1, speed_max = 4, lifetime_min = 0.9, lifetime_max = 2.0,
            size_start = 0.45, size_end = 0.2, gravity_scale = -0.05, spread = 110,
            r = 0.5, g = 0.44, b = 0.36, r_end = 0.62, g_end = 0.56, b_end = 0.48,
        })
    end
    -- Dust: a burst of small tumbling cubes (particles are not drawn in 0.1.26).
    for i = 1, 14 do
        local id = "dust_" .. (game.charges + 1) .. "_" .. i
        local a = i / 14 * 2 * math.pi
        entity.spawn(id, "procedural:cube", "assets/materials/dust.yaml", self.mx, 0.4, self.mz, 0.25, 0.25, 0.25)
        self.dust[#self.dust + 1] = { id = id, x = self.mx, y = 0.4, z = self.mz, vx = math.cos(a) * 4, vy = 5 + (i % 4), vz = math.sin(a) * 4, t = 0 }
    end
    self.settle = SETTLE
    events.emit("quarry.blast", { thrown = tostring(thrown) })
end

function update(dt)
    self.t = self.t + dt
    if input.just_pressed("restart") then scene.load("scenes/main.yaml") return end
    if not game.done then
        local step = 4 * dt
        if input.pressed("left") then self.mx = math.max(-6, self.mx - step) end
        if input.pressed("right") then self.mx = math.min(6, self.mx + step) end
        if input.pressed("up") then self.mz = math.max(-2.5, self.mz - step) end
        if input.pressed("down") then self.mz = math.min(3.0, self.mz + step) end
        if self.settle > 0 then
            self.settle = self.settle - dt
            if self.settle <= 0 then
                game.knocked = count_knocked()
                events.emit("quarry.settled", { knocked = tostring(game.knocked) })
                if game.knocked >= TARGET then
                    game.won, game.done = true, true
                    events.emit("quarry.won", {})
                elseif game.charges <= 0 then
                    game.done = true
                    events.emit("quarry.lost", {})
                end
            end
        elseif input.just_pressed("blast") and game.charges > 0 then
            detonate()
        end
    end
    game.mx, game.mz = self.mx, self.mz
    entity.set_position("marker", self.mx, 0.05 + 0.03 * math.sin(self.t * 6), self.mz)
    for i = #self.dust, 1, -1 do
        local d = self.dust[i]
        d.t = d.t + dt
        d.vy = d.vy - 9.81 * dt
        d.x, d.y, d.z = d.x + d.vx * dt, d.y + d.vy * dt, d.z + d.vz * dt
        entity.set_position(d.id, d.x, d.y, d.z)
        entity.set_rotation(d.id, d.t * 300, d.t * 200, 0)
        if d.t > 2 then entity.destroy(d.id) table.remove(self.dust, i) end
    end
    if ui then draw_hud() end
end

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    ui.rect(16 * k, 16 * k, 280 * k, 100 * k, 0.08, 0.07, 0.06, 0.7)
    ui.text(28 * k, 24 * k, "QUARRY BLAST", 22 * k, 1.0, 0.6, 0.35, 1)
    ui.text(28 * k, 54 * k, "In the pit  " .. game.knocked .. " / " .. TARGET, 18 * k, 1, 1, 1, 1)
    ui.text(28 * k, 80 * k, "Charges  " .. game.charges .. " / " .. CHARGES, 18 * k, 1, 1, 1, 1)
    local help = "ARROWS / WASD place the charge    SPACE blast    R restart"
    local hw = ui.text_width(help, 15 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.08, 0.07, 0.06, 0.6)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 15 * k, 1, 0.95, 0.9, 1)
    if game.done then
        local msg = game.won and ("Cleared!  " .. game.knocked .. " blocks in the pit") or ("Out of charges: " .. game.knocked .. " / " .. TARGET)
        local mw = ui.text_width(msg, 36 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h * 0.3 - 40 * k, mw + 60 * k, 100 * k, 0.08, 0.07, 0.06, 0.85)
        ui.text(w / 2 - mw / 2, h * 0.3 - 22 * k, msg, 36 * k, 1.0, 0.7, 0.4, 1)
        local sub = "Press R to rebuild the quarry"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h * 0.3 + 26 * k, sub, 18 * k, 0.95, 0.95, 0.95, 1)
    end
end
