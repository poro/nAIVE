-- The sunflower turret. Aim with the mouse (the point under the cursor on the
-- ground) or A / D, and hold the left button or Space to spit seeds.
-- Seeds are engine projectiles: they fly straight, damage what they hit and
-- vanish after their lifetime.

local RATE = 0.12        -- seconds between seeds
local SPEED = 24
local DAMAGE = 1
local TURN = 3.6         -- radians per second with A / D

function init()
    self.aim = 0          -- 0 points away from the camera (-Z)
    self.cool = 0
    self.mx, self.my = nil, nil
    self.t = 0
end

local function aim_from_mouse()
    if not camera or not camera.screen_to_ray then return end
    local mx, my = input.mouse_position()
    if self.mx == nil then self.mx, self.my = mx, my return end
    if math.abs(mx - self.mx) + math.abs(my - self.my) < 0.5 then return end
    self.mx, self.my = mx, my
    local ox, oy, oz, dx, dy, dz = camera.screen_to_ray(mx, my)
    if not dy or dy >= -0.01 then return end
    local t = (0.5 - oy) / dy
    local gx, gz = ox + dx * t, oz + dz * t
    if gx * gx + gz * gz > 0.25 then
        self.aim = math.atan(gx, -gz)
    end
end

function update(dt)
    self.t = self.t + dt
    self.cool = math.max(0, self.cool - dt)
    if game.done then return end

    if input.pressed("aim_left") then self.aim = self.aim - TURN * dt end
    if input.pressed("aim_right") then self.aim = self.aim + TURN * dt end
    aim_from_mouse()

    game.aim = self.aim
    local sx, sz = math.sin(self.aim), -math.cos(self.aim)
    -- The flower head faces the aim and nods as it fires.
    local nod = self.cool > 0 and 8 or 0
    entity.set_rotation(_entity_string_id, 70 + nod, -math.deg(self.aim), 0)
    entity.set_rotation("flower_disc", 70 + nod, -math.deg(self.aim), 0)
    entity.set_position("aim_marker", sx * 7, 0.05, sz * 7)

    if input.pressed("fire") and self.cool <= 0 then
        self.cool = RATE
        game.shots = (game.shots or 0) + 1
        -- Seeds leave from the edge of the bed, just above bug height.
        entity.spawn_projectile("bed", "procedural:sphere", "assets/materials/seed.yaml",
            sx * 2.7, 0.6, sz * 2.7, sx, 0, sz, SPEED, DAMAGE, 1.6, false)
        events.emit("siege.shot", {})
    end
end
