-- A gear to collect: walking into it takes it.
function init() self.taken = false self.t = 0 end
function on_trigger_enter(other)
    if other ~= "player" or self.taken then return end
    self.taken = true
    game.room_gears = game.room_gears + 1
    game.gears_by_room[game.room] = game.room_gears
    entity.set_visible(_entity_string_id, false)
    events.emit("room.gear", { gear = _entity_string_id })
    if game.room_gears >= 3 then
        game.message, game.message_t = "The door unlocks", 2
        entity.set_light_color("door", 0.3, 1.0, 0.4)
        entity.set_emission("door", 0.05, 0.4, 0.1)
    end
end
function update(dt)
    if self.taken then return end
    self.t = self.t + dt
    entity.set_rotation(_entity_string_id, 90, 0, self.t * 90)
end
