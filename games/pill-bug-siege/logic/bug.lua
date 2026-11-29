-- A pill bug. It waits on the rim until its wave starts, then rolls toward
-- the seedling bed. Seeds (projectiles) and thorns take its health.

function init()
    self.wave = 1
    for w = 1, 3 do
        if entity.has_tag(_entity_string_id, "wave_" .. w) then self.wave = w end
    end
    self.big = entity.has_tag(_entity_string_id, "big")
    self.speed = self.big and 1.8 or 2.6
    self.session = game.session
    self.flash = 0
    self.gone = false
end

local function leave()
    if self.gone then return end
    self.gone = true
    if self.session == game.session and game.alive then
        game.alive[self.wave] = math.max(0, game.alive[self.wave] - 1)
    end
end

function update(dt)
    if self.flash > 0 then
        self.flash = self.flash - dt
        local k = math.max(self.flash, 0) * 6
        entity.set_emission(_entity_string_id, k, k * 0.4, k * 0.2)
    end
    if self.gone or game.done or (game.wave or 0) < self.wave then return end
    local x, y, z = entity.get_position(_entity_string_id)
    local d = math.sqrt(x * x + z * z)
    if d < 0.01 then return end
    local _, vy, _ = physics.get_velocity(_entity_string_id)
    physics.set_velocity(_entity_string_id, -x / d * self.speed, vy, -z / d * self.speed)
end

function on_damage(amount, source)
    self.flash = 0.25
    if source and string.sub(source, 1, 5) ~= "thorn" then game.hits = (game.hits or 0) + 1 end
end

function on_death()
    game.kills = (game.kills or 0) + 1
    events.emit("siege.bug_died", { bug = _entity_string_id })
    if particles then
        local x, y, z = entity.get_position(_entity_string_id)
        particles.spawn_burst(x, y, z, 30, { speed_min = 1, speed_max = 3, r = 0.6, g = 0.65, b = 0.7 })
    end
    leave()
    entity.destroy(_entity_string_id)
end

-- Called by the bed when this bug reaches the seedlings.
function on_destroy()
    leave()
end
