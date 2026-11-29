-- A cup at the bottom of the board. A seed that falls in scores the cup's
-- value (from its value_N tag) and is removed.

function init()
    self.value = 0
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^value_(%d+)$")
        if v then self.value = tonumber(v) end
    end
    self.flash = 0
end

function on_trigger_enter(other)
    if string.sub(other, 1, 5) ~= "seed_" then return end
    if game.counted and game.counted[other] then return end
    game.counted = game.counted or {}
    game.counted[other] = true
    game.score = (game.score or 0) + self.value
    game.settled = (game.settled or 0) + 1
    game.last_cup = self.value
    if game.active == other then game.active = nil end
    events.emit("orchard.scored", { seed = other, value = self.value, cup = _entity_string_id })
    local x, y, z = entity.get_position(_entity_string_id)
    if particles then
        local big = self.value >= 150
        particles.spawn_burst(x, y + 0.4, 0.3, big and 120 or 40, {
            speed_min = 1.5, speed_max = big and 6 or 3.5, lifetime_min = 0.4, lifetime_max = 1.1,
            size_start = 0.16, size_end = 0.02, gravity_scale = 0.6, spread = 70,
            r = 1.0, g = big and 0.85 or 0.95, b = big and 0.25 or 0.7,
        })
    end
    if camera and self.value >= 150 then camera.shake(0.25, 0.35) end
    self.flash = 0.6
    entity.destroy(other)
end

function update(dt)
    if self.flash > 0 then
        self.flash = self.flash - dt
        local k = math.max(self.flash, 0) * 4
        entity.set_emission(_entity_string_id, k, k * 0.9, k * 0.4)
    end
end
