-- A wind lane. Crossing it blows out some of the dusk: 5 seconds off the clock.
-- Leaves drift along the lane so you can see it. (They are plain entities
-- moved here: nAIVE 0.1.26 simulates particles but does not draw them.)

local LEAVES = 14

function init()
    self.t = 0
    self.leaves = {}
    local x, y, z = entity.get_position(_entity_string_id)
    local sx, _, sz = entity.get_scale(_entity_string_id)
    self.cx, self.cz, self.sx, self.sz = x, z, sx, sz
    self.along_x = sx >= sz
    for i = 1, LEAVES do
        local id = _entity_string_id .. "_leaf_" .. i
        local u = (i * 0.618) % 1.0
        local v = (i * 0.371) % 1.0
        entity.spawn(id, "procedural:cube", "assets/materials/leaf.yaml", x, 0.3, z, 0.16, 0.03, 0.11)
        self.leaves[i] = { id = id, u = u, v = v, speed = 0.18 + 0.12 * ((i * 0.53) % 1.0), phase = i * 1.7 }
    end
end

function update(dt)
    self.t = self.t + dt
    for _, leaf in ipairs(self.leaves) do
        leaf.u = (leaf.u + leaf.speed * dt) % 1.0
        local a = (leaf.u - 0.5)
        local b = (leaf.v - 0.5)
        local x, z
        if self.along_x then
            x, z = self.cx + a * self.sx, self.cz + b * self.sz
        else
            x, z = self.cx + b * self.sx, self.cz + a * self.sz
        end
        local y = 0.25 + 0.35 * math.abs(math.sin(self.t * 2.0 + leaf.phase))
        entity.set_position(leaf.id, x, y, z)
        entity.set_rotation(leaf.id, self.t * 200 + leaf.phase * 40, self.t * 90, leaf.phase * 30)
    end
end

function on_trigger_enter(other)
    if other ~= "player" or game.done then return end
    game.time_left = math.max(0, (game.time_left or 0) - 5)
    game.gusts = (game.gusts or 0) + 1
    events.emit("wind.gust", { lane = _entity_string_id })
    if ui then ui.flash(0.3, 0.5, 1.0, 0.35, 0.4) end
    if camera then camera.shake(0.12, 0.3) end
end
