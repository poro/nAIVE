-- Title card. Space or Enter starts a run: the run's state lives in the
-- shared game table, which survives scene.load, so the rooms add to it.
function init()
    self.t = 0
    game.title_shown = (game.title_shown or 0) + 1
end
function update(dt)
    self.t = self.t + dt
    if input.just_pressed("start") then
        game.run_time, game.resets, game.gears_by_room, game.started = 0, 0, {}, true
        events.emit("run.started", {})
        scene.load("scenes/room_1.yaml")
        return
    end
    if not ui then return end
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    local title = "THE CLOCKMAKER'S ROOMS"
    local tw = ui.text_width(title, 46 * k)
    ui.rect(w / 2 - tw / 2 - 30 * k, h * 0.66, tw + 60 * k, 150 * k, 0.08, 0.06, 0.04, 0.8)
    ui.text(w / 2 - tw / 2, h * 0.66 + 18 * k, title, 46 * k, 1.0, 0.8, 0.45, 1)
    local sub = "Three rooms. Three gears in each. Mind the pendulums."
    local sw = ui.text_width(sub, 18 * k)
    ui.text(w / 2 - sw / 2, h * 0.66 + 78 * k, sub, 18 * k, 0.95, 0.9, 0.85, 1)
    if math.floor(self.t * 2) % 2 == 0 then
        local p = "Press SPACE to begin"
        local pw = ui.text_width(p, 20 * k)
        ui.text(w / 2 - pw / 2, h * 0.66 + 110 * k, p, 20 * k, 1, 1, 1, 1)
    end
end
