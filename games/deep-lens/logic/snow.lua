-- Marine snow sinks slowly and loops back to the top.
function init() self.t = 0 end
function update(dt)
    self.t = self.t + dt
    entity.set_position(_entity_string_id, math.sin(self.t * 0.05) * 1.5, -((self.t * 0.25) % 4.0), 0)
end
