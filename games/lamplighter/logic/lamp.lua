-- A lamp post's base. Walking into it lights the lamp: its glass glows,
-- its light comes on and the game counts it. Lit lamps stay lit.

function init()
    self.lit = false
    self.head = _entity_string_id .. "_head"
    self.t = 0
end

function on_trigger_enter(other)
    if other ~= "player" or self.lit then return end
    self.lit = true
    self.t = 0
    game.lit = (game.lit or 0) + 1
    game.lit_lamps = game.lit_lamps or {}
    game.lit_lamps[_entity_string_id] = true
    events.emit("lamp.lit", { lamp = _entity_string_id })
    local x, y, z = entity.get_position(self.head)
    if particles then
        particles.spawn_burst(x, y, z, 60, {
            speed_min = 1.0, speed_max = 3.5, lifetime_min = 0.5, lifetime_max = 1.2,
            size_start = 0.14, size_end = 0.02, gravity_scale = -0.2, spread = 180,
            r = 1.0, g = 0.8, b = 0.4,
        })
    end
end

function update(dt)
    if not self.lit then return end
    -- Flare up, then settle to a steady flicker.
    self.t = self.t + dt
    local flare = math.max(0, 1.0 - self.t) * 30
    local flicker = 1.0 + 0.06 * math.sin(self.t * 13.0) + 0.04 * math.sin(self.t * 7.3)
    entity.set_light(self.head, (16 + flare) * flicker)
    entity.set_emission(self.head, 4.0 * flicker, 2.6 * flicker, 1.0 * flicker)
    entity.set_base_color(self.head, 1.0, 0.85, 0.5)
end
