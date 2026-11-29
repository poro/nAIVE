-- The door at the end of a room: locked until the room's three gears are
-- taken, then it loads the next room (or the end card after the last).
function on_trigger_enter(other)
    if other ~= "player" then return end
    if game.room_gears < 3 then
        game.message, game.message_t = "Locked: " .. (3 - game.room_gears) .. " gear(s) to go", 1.5
        events.emit("door.locked", { room = tostring(game.room) })
        return
    end
    events.emit("door.opened", { room = tostring(game.room) })
    if game.room < game.rooms then
        scene.load("scenes/room_" .. (game.room + 1) .. ".yaml")
    else
        game.finished = true
        scene.load("scenes/end.yaml")
    end
end
