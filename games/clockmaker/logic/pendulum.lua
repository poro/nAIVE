-- A swinging pendulum across the corridor. If its bob catches the player,
-- the room starts over and the run's clock takes a 5-second penalty.
local PIVOT_Y, LENGTH = 4.0, 2.9
function init()
    self.phase = 0
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^phase_(%d+)$")
        if v then self.phase = tonumber(v) / 100 * 2 * math.pi end
    end
    local x, y, z = entity.get_position(_entity_string_id)
    self.z = z
    self.rod = "rod_" .. string.match(_entity_string_id, "(%d+)$")
    self.t = 0
    self.hit = false
end
function update(dt)
    self.t = self.t + dt
    local a = 1.0 * math.sin(self.t * 1.8 + self.phase)
    local bx, by = LENGTH * math.sin(a), PIVOT_Y - LENGTH * math.cos(a)
    entity.set_position(_entity_string_id, bx, by, self.z)
    entity.set_position(self.rod, bx / 2, PIVOT_Y - LENGTH * math.cos(a) / 2, self.z)
    entity.set_rotation(self.rod, 0, 0, -math.deg(a))
    if self.hit then return end
    local px, py, pz = entity.get_position("player")
    if math.abs(px - bx) < 0.9 and math.abs(pz - self.z) < 0.8 and by < 2.3 then
        self.hit = true
        game.resets = game.resets + 1
        game.run_time = game.run_time + 5
        events.emit("room.reset", { room = tostring(game.room) })
        if camera then camera.shake(0.3, 0.3) end
        scene.load("scenes/room_" .. game.room .. ".yaml")
    end
end
