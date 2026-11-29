-- Lantern Lanes: paper lanterns rise up four lanes; light each one as it
-- crosses the gold line. D F J K (or the arrow keys) for lanes 1-4.
-- Perfect within 0.05 s, good within 0.13 s; a lantern that drifts past is
-- a miss. Eight misses and the river goes dark. R starts again.
-- Everything in the lanes is drawn with the ui API; hits release 3D
-- lanterns from the river behind.

local NOTES = 60
local RISE = 1.6          -- seconds a lantern takes from the bottom to the line
local PERFECT, GOOD = 0.05, 0.13
local HEALTH = 8
local KEYS = { "lane_1", "lane_2", "lane_3", "lane_4" }

-- The chart: 60 lanterns, closer together as the song goes on. A small
-- linear congruential generator makes it the same every time.
local function make_chart()
    local chart, t, seed = {}, 2.0, 7
    for i = 1, NOTES do
        seed = (seed * 1103515245 + 12345) % 2147483648
        local lane = 1 + math.floor(seed / 65536) % 4
        if i > 1 and lane == chart[i - 1].lane and i % 3 ~= 0 then lane = lane % 4 + 1 end
        chart[i] = { t = t, lane = lane, judged = false }
        t = t + 0.8 - 0.45 * (i / NOTES)
    end
    return chart
end

function init()
    self.chart = make_chart()
    self.clock = 0
    self.next = 1            -- earliest unjudged lantern
    self.flash = { 0, 0, 0, 0 }
    self.label, self.label_t = nil, 0
    self.sky = 0             -- next 3D lantern to release
    self.rising = {}
    game.notes = NOTES
    game.health = HEALTH
    game.score = 0
    game.combo = 0
    game.best_combo = 0
    game.perfect, game.good, game.miss, game.stray = 0, 0, 0, 0
    game.done, game.won = false, false
    audio.play_music("assets/audio/river.wav", 0.4, 1.0)
    expose()
end

-- For tests and bots: the next lantern to light.
function expose()
    local n = self.chart[self.next]
    game.next_time = n and n.t or -1
    game.next_lane = n and n.lane or 0
    game.clock = self.clock
end

local function advance()
    while self.chart[self.next] and self.chart[self.next].judged do self.next = self.next + 1 end
end

local function release_sky_lantern(lane)
    self.sky = self.sky % 16 + 1
    local id = "sky_lantern_" .. self.sky
    local x = -6 + (lane - 1) * 4 + math.sin(self.clock * 3) * 1.2
    self.rising[id] = { x = x, y = 0.2, z = -6 - (self.sky * 5) % 18, t = 0 }
end

local function judge(note, dt_off)
    note.judged = true
    local off = math.abs(dt_off)
    local points
    if off <= PERFECT then
        game.perfect = game.perfect + 1; points = 100; self.label = "PERFECT"
    else
        game.good = game.good + 1; points = 50; self.label = "GOOD"
    end
    game.combo = game.combo + 1
    game.best_combo = math.max(game.best_combo, game.combo)
    local mult = math.min(3, 1 + math.floor(game.combo / 10) * 0.5)
    game.score = game.score + math.floor(points * mult)
    self.label_t = 0.5
    self.flash[note.lane] = 0.25
    audio.play_sfx("lane" .. note.lane, "assets/audio/lane_" .. note.lane .. ".wav", 0.7)
    release_sky_lantern(note.lane)
    events.emit("lanes.hit", { lane = tostring(note.lane), grade = self.label })
    advance()
end

local function press(lane)
    local best, best_off
    for i = self.next, math.min(#self.chart, self.next + 8) do
        local n = self.chart[i]
        if not n.judged and n.lane == lane then
            local off = self.clock - n.t
            if math.abs(off) <= GOOD and (not best or math.abs(off) < math.abs(best_off)) then best, best_off = n, off end
        end
    end
    if best then
        judge(best, best_off)
    else
        game.stray = game.stray + 1
        game.combo = 0
        self.flash[lane] = 0.1
    end
end

local function finish(won)
    game.done, game.won = true, won
    events.emit(won and "lanes.won" or "lanes.lost", { score = tostring(game.score) })
end

function update(dt)
    if input.just_pressed("restart") then scene.load("scenes/main.yaml") return end
    if not game.done then
        self.clock = self.clock + dt
        for lane = 1, 4 do
            if input.just_pressed(KEYS[lane]) then press(lane) end
        end
        -- Lanterns that drifted past the line are misses.
        for i = self.next, #self.chart do
            local n = self.chart[i]
            if n.t > self.clock then break end
            if not n.judged and self.clock - n.t > GOOD then
                n.judged = true
                game.miss = game.miss + 1
                game.health = game.health - 1
                game.combo = 0
                self.label, self.label_t = "MISS", 0.5
                audio.play_sfx("miss", "assets/audio/miss.wav", 0.6)
                events.emit("lanes.miss", { lane = tostring(n.lane) })
            end
        end
        advance()
        if game.health <= 0 then finish(false)
        elseif self.next > #self.chart then finish(true) end
    end
    expose()
    -- 3D lanterns released by hits float up and fade.
    for id, l in pairs(self.rising) do
        l.t = l.t + dt
        l.y = l.y + dt * 1.6
        entity.set_position(id, l.x + math.sin(l.t * 1.3) * 0.3, l.y, l.z)
        entity.set_light(id, math.max(0, 10 - l.t * 1.2))
        if l.y > 14 then self.rising[id] = nil entity.set_position(id, 0, -3, -10) end
    end
    for lane = 1, 4 do self.flash[lane] = math.max(0, self.flash[lane] - dt) end
    if self.label_t > 0 then self.label_t = self.label_t - dt end
    if ui then draw() end
end

function draw()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    local lane_w, gap = 96 * k, 10 * k
    local total = 4 * lane_w + 3 * gap
    local x0 = w / 2 - total / 2
    local line_y = h * 0.22
    local bottom = h * 0.92
    local colors = { { 1.0, 0.55, 0.35 }, { 1.0, 0.8, 0.35 }, { 0.55, 0.9, 0.6 }, { 0.5, 0.75, 1.0 } }
    local letters = { "D", "F", "J", "K" }
    for lane = 1, 4 do
        local x = x0 + (lane - 1) * (lane_w + gap)
        local c = colors[lane]
        local f = self.flash[lane] * 3
        ui.rect(x, line_y - 30 * k, lane_w, bottom - line_y + 30 * k, 0.04 + c[1] * 0.06 + f * 0.2, 0.04 + c[2] * 0.06 + f * 0.2, 0.08 + c[3] * 0.06 + f * 0.2, 0.55)
        ui.text(x + lane_w / 2 - 8 * k, bottom + 6 * k, letters[lane], 22 * k, c[1], c[2], c[3], 1)
    end
    ui.rect(x0 - 8 * k, line_y - 2 * k, total + 16 * k, 4 * k, 1.0, 0.85, 0.4, 0.95)
    -- Lanterns on their way up.
    for i = self.next, math.min(#self.chart, self.next + 24) do
        local n = self.chart[i]
        if not n.judged then
            local until_line = n.t - self.clock
            if until_line > RISE then break end
            local y = line_y + until_line / RISE * (bottom - line_y)
            local x = x0 + (n.lane - 1) * (lane_w + gap) + lane_w / 2
            local c = colors[n.lane]
            ui.rect(x - 26 * k, y - 22 * k, 52 * k, 44 * k, c[1], c[2], c[3], 0.95)
            ui.rect(x - 18 * k, y - 14 * k, 36 * k, 28 * k, 1.0, 0.95, 0.75, 0.85)
            ui.rect(x - 14 * k, y - 26 * k, 28 * k, 5 * k, 0.25, 0.12, 0.08, 1)
        end
    end
    ui.rect(16 * k, 16 * k, 270 * k, 128 * k, 0.03, 0.03, 0.08, 0.7)
    ui.text(28 * k, 24 * k, "LANTERN LANES", 22 * k, 1.0, 0.8, 0.45, 1)
    ui.text(28 * k, 54 * k, "Score  " .. game.score, 18 * k, 1, 1, 1, 1)
    ui.text(28 * k, 80 * k, "Combo  " .. game.combo .. "   best " .. game.best_combo, 17 * k, 0.9, 0.9, 1, 1)
    ui.text(28 * k, 106 * k, "Lanterns left  " .. math.max(0, #self.chart - self.next + 1) .. "   Misses " .. game.miss .. " / " .. HEALTH, 15 * k, 0.85, 0.85, 0.95, 1)
    if self.label and self.label_t > 0 then
        local lw = ui.text_width(self.label, 30 * k)
        ui.text(w / 2 - lw / 2, line_y - 70 * k, self.label, 30 * k, 1, self.label == "MISS" and 0.45 or 0.9, self.label == "MISS" and 0.4 or 0.5, 1)
    end
    if game.done then
        local msg = game.won and string.format("The sky is full: %d points", game.score) or "The river went dark"
        local mw = ui.text_width(msg, 36 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 70 * k, mw + 60 * k, 140 * k, 0.03, 0.03, 0.08, 0.88)
        ui.text(w / 2 - mw / 2, h / 2 - 50 * k, msg, 36 * k, 1.0, 0.82, 0.45, 1)
        local sub = string.format("Perfect %d   Good %d   Miss %d   Best combo %d", game.perfect, game.good, game.miss, game.best_combo)
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 2 * k, sub, 18 * k, 0.9, 0.9, 0.95, 1)
        local r = "Press R to play again"
        local rw = ui.text_width(r, 16 * k)
        ui.text(w / 2 - rw / 2, h / 2 + 34 * k, r, 16 * k, 0.8, 0.8, 0.9, 1)
    end
end
