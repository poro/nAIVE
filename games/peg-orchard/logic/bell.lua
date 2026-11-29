-- The golden pear: every touch rings it for 5 points (once per seed per 0.3 s).

function init()
    self.cool = {}
    self.glow = 0
end

function on_collision(other)
    if string.sub(other, 1, 5) ~= "seed_" then return end
    if (self.cool[other] or 0) > 0 then return end
    self.cool[other] = 0.3
    game.score = (game.score or 0) + 5
    game.bell_hits = (game.bell_hits or 0) + 1
    events.emit("orchard.bell", { seed = other })
    self.glow = 0.5
end

function update(dt)
    for k, v in pairs(self.cool) do self.cool[k] = v - dt end
    if self.glow > 0 then
        self.glow = self.glow - dt
        local k = 1.2 + math.max(self.glow, 0) * 8
        entity.set_emission(_entity_string_id, k, k * 0.7, 0.1)
    end
end
