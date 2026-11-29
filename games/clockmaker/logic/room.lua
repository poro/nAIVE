-- One room of the run. It counts its gears, adds to the run's clock and
-- draws the HUD. The room number comes from its room_N tag.
local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end
function init()
    -- Started straight from a room scene (not the title)? Start a run here.
    if not game.started then
        game.run_time, game.resets, game.gears_by_room, game.started = 0, 0, {}, true
    end
    game.room = tag_number("room") or 1
    game.rooms = tag_number("rooms") or 3
    game.gears_by_room[game.room] = 0
    game.room_gears = 0
    game.message, game.message_t = nil, 0
    events.emit("room.entered", { room = tostring(game.room) })
end
local function total_gears()
    local n = 0
    for _, v in pairs(game.gears_by_room) do n = n + v end
    return n
end
function update(dt)
    game.run_time = game.run_time + dt
    game.gears_total = total_gears()
    if input.just_pressed("restart") then scene.load("scenes/title.yaml") return end
    if game.message_t > 0 then game.message_t = game.message_t - dt end
    if not ui then return end
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    ui.rect(16 * k, 16 * k, 270 * k, 100 * k, 0.08, 0.06, 0.04, 0.72)
    ui.text(28 * k, 24 * k, "ROOM " .. game.room .. " / " .. game.rooms, 22 * k, 1.0, 0.8, 0.45, 1)
    ui.text(28 * k, 54 * k, "Gears  " .. game.room_gears .. " / 3", 18 * k, 1, 1, 1, 1)
    ui.text(28 * k, 80 * k, string.format("Time  %.1f s   Resets  %d", game.run_time, game.resets), 17 * k, 0.95, 0.9, 0.85, 1)
    if game.message and game.message_t > 0 then
        local mw = ui.text_width(game.message, 24 * k)
        ui.rect(w / 2 - mw / 2 - 16 * k, h * 0.2 - 8 * k, mw + 32 * k, 40 * k, 0.08, 0.06, 0.04, 0.8)
        ui.text(w / 2 - mw / 2, h * 0.2, game.message, 24 * k, 1, 0.9, 0.7, 1)
    end
    local help = "WASD walk    MOUSE look    collect 3 gears, then the door    R back to the title"
    local hw = ui.text_width(help, 14 * k)
    ui.text(w / 2 - hw / 2, h - 32 * k, help, 14 * k, 0.9, 0.85, 0.8, 1)
end
