-- The end card: the run's totals, carried across every scene in game.
function init() self.t = 0 events.emit("run.finished", { time = string.format("%.1f", game.run_time or 0) }) end
function update(dt)
    self.t = self.t + dt
    if input.just_pressed("start") or input.just_pressed("restart") then
        game.started = false
        scene.load("scenes/title.yaml")
        return
    end
    if not ui then return end
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    local msg = "The clock is wound"
    local mw = ui.text_width(msg, 46 * k)
    ui.rect(w / 2 - mw / 2 - 30 * k, h * 0.64, mw + 60 * k, 160 * k, 0.08, 0.06, 0.04, 0.82)
    ui.text(w / 2 - mw / 2, h * 0.64 + 18 * k, msg, 46 * k, 1.0, 0.8, 0.45, 1)
    local sub = string.format("%.1f seconds    %d gears    %d resets", game.run_time or 0, game.gears_total or 0, game.resets or 0)
    local sw = ui.text_width(sub, 22 * k)
    ui.text(w / 2 - sw / 2, h * 0.64 + 80 * k, sub, 22 * k, 1, 0.95, 0.9, 1)
    local p = "SPACE or R for the title"
    local pw = ui.text_width(p, 16 * k)
    ui.text(w / 2 - pw / 2, h * 0.64 + 120 * k, p, 16 * k, 0.85, 0.85, 0.85, 1)
end
