-- The branch is a static bar. It was meant to sweep across the board as a
-- kinematic body, but entity.set_position does not move physics bodies in
-- nAIVE 0.1.26 (see dev.log), so it only sways its colour.
function init() self.t = 0 end
function update(dt)
    self.t = self.t + dt
    local k = 0.05 + 0.05 * math.sin(self.t * 2)
    entity.set_emission(_entity_string_id, k, k * 0.6, 0)
end
