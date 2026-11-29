-- The lighthouse lamp. Moths that reach the tower attack it (the swarm's
-- attack_damage); it dims as it loses health and the game ends when it dies.

function init() self.flicker = 0 end

function on_damage(amount, source)
    self.flicker = 0.15
end

function on_death()
    if game.won or game.lost then return end
    game.lost = true
    game.state = "lost"
    events.emit("moths.lost", { wave = tostring(game.wave) })
end

function update(dt)
    local hp, max = entity.get_health(_entity_string_id)
    local f = (max and max > 0) and (hp / max) or 0
    if self.flicker > 0 then self.flicker = self.flicker - dt end
    local k = (self.flicker > 0) and 0.6 or 1.0
    entity.set_light(_entity_string_id, 120 * f * k)
    entity.set_emission(_entity_string_id, 6 * f * k, 5 * f * k, 3 * f * k)
end
