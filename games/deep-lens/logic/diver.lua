-- Deep Lens: you are the camera. Swim the dive site and photograph the
-- jellyfish. Each photo scores the best subject in frame: its rarity, times
-- how centred it is, times how well it fills the frame (4-10 m is ideal).
-- The first photo of each species earns a bonus. 8 frames, 180 s of air.
--   WASD swim, Q / E down / up, mouse or arrow keys look,
--   click / F / Enter take a photo, R start again.
-- The film and air come from film_N / oxygen_N tags on this entity.

local TARGET = 300
local SPECIES_BONUS = 15
local SPEED = 5.0
local LOOK = 70          -- degrees per second with the arrow keys
local MOUSE = 0.12       -- degrees per pixel

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

function init()
    local p, y = entity.get_rotation(_entity_string_id)
    self.pitch, self.yaw = p or 0, y or 0
    game.film = tag_number("film") or 8
    game.oxygen = tag_number("oxygen") or 180
    game.score = 0
    game.photos = 0
    game.last_points = 0
    game.last_subject = ""
    game.target = TARGET
    game.done = false
    game.won = false
    game.species = {}
    self.flash = 0
    self.caption = nil
    self.caption_t = 0
    self.jellies = scene.find_by_tag("jelly") or {}
end

local function species_of(id)
    for _, s in ipairs({ "lantern", "comb", "siphon" }) do
        if entity.has_tag(id, s) then return s end
    end
    return "?"
end

local function rarity_of(id)
    for _, tag in ipairs(entity.get_tags(id) or {}) do
        local v = string.match(tag, "^rarity_(%d+)$")
        if v then return tonumber(v) end
    end
    return 10
end

-- How good a photo of `id` would be from here, 0..rarity.
local function rate(id, cx, cy, cw, ch)
    local x, y, z = entity.get_position(id)
    local sx, sy, visible = camera.world_to_screen(x, y, z)
    if not visible then return 0 end
    local px, py, pz = entity.get_position(_entity_string_id)
    local d = math.sqrt((x - px) ^ 2 + (y - py) ^ 2 + (z - pz) ^ 2)
    local off = math.sqrt((sx - cx) ^ 2 + (sy - cy) ^ 2) / (ch * 0.5)
    local centred = math.max(0, 1 - off)
    local size
    if d < 1.5 then size = 0.2
    elseif d < 4 then size = 0.4 + 0.6 * (d - 1.5) / 2.5
    elseif d <= 10 then size = 1.0
    else size = math.max(0, 1 - (d - 10) / 12) end
    return rarity_of(id) * centred * size
end

local function take_photo()
    game.film = game.film - 1
    game.photos = game.photos + 1
    local w, h = 1280, 720
    if ui then w, h = ui.screen_width(), ui.screen_height() end
    local best, best_id = 0, nil
    for _, id in ipairs(self.jellies) do
        local s = rate(id, w / 2, h / 2, w, h)
        if s > best then best, best_id = s, id end
    end
    local points = math.floor(best + 0.5)
    local subject = best_id and species_of(best_id) or "nothing"
    if best_id and points > 0 and not game.species[subject] then
        game.species[subject] = true
        points = points + SPECIES_BONUS
        self.caption = string.format("Photo %d: %s jelly, %d points (new species +%d)", game.photos, subject, points, SPECIES_BONUS)
    elseif points > 0 then
        self.caption = string.format("Photo %d: %s jelly, %d points", game.photos, subject, points)
    else
        self.caption = string.format("Photo %d: open water, 0 points", game.photos)
    end
    game.score = game.score + points
    game.last_points = points
    game.last_subject = subject
    self.caption_t = 3.0
    self.flash = 0.25
    if ui then ui.flash(1, 1, 1, 0.7, 0.18) end
    events.emit("lens.photo", { subject = subject, points = tostring(points) })
end

local function finish()
    game.done = true
    game.won = game.score >= TARGET
    events.emit(game.won and "lens.won" or "lens.lost", { score = tostring(game.score) })
end

function update(dt)
    if input.just_pressed("restart") then
        scene.load("scenes/main.yaml")
        return
    end
    if not game.done then
        game.oxygen = math.max(0, game.oxygen - dt)
        -- Look.
        local mdx, mdy = input.mouse_delta()
        self.yaw = self.yaw - (mdx or 0) * MOUSE
        self.pitch = self.pitch - (mdy or 0) * MOUSE
        if input.pressed("look_left") then self.yaw = self.yaw + LOOK * dt end
        if input.pressed("look_right") then self.yaw = self.yaw - LOOK * dt end
        if input.pressed("look_up") then self.pitch = self.pitch + LOOK * dt end
        if input.pressed("look_down") then self.pitch = self.pitch - LOOK * dt end
        self.pitch = math.clamp(self.pitch, -80, 80)
        entity.set_rotation(_entity_string_id, self.pitch, self.yaw, 0)
        -- Swim along the view.
        local yr, pr = math.rad(self.yaw), math.rad(self.pitch)
        local fx, fy, fz = -math.sin(yr) * math.cos(pr), math.sin(pr), -math.cos(yr) * math.cos(pr)
        local rx, rz = math.cos(yr), -math.sin(yr)
        local mx, my, mz = 0, 0, 0
        if input.pressed("move_forward") then mx, my, mz = mx + fx, my + fy, mz + fz end
        if input.pressed("move_backward") then mx, my, mz = mx - fx, my - fy, mz - fz end
        if input.pressed("move_right") then mx, mz = mx + rx, mz + rz end
        if input.pressed("move_left") then mx, mz = mx - rx, mz - rz end
        if input.pressed("rise") then my = my + 1 end
        if input.pressed("sink") then my = my - 1 end
        local x, y, z = entity.get_position(_entity_string_id)
        x = math.clamp(x + mx * SPEED * dt, -40, 40)
        y = math.clamp(y + my * SPEED * dt, 1.0, 28)
        z = math.clamp(z + mz * SPEED * dt, -40, 40)
        entity.set_position(_entity_string_id, x, y, z)

        if input.just_pressed("photo") and game.film > 0 then take_photo() end
        if game.film <= 0 or game.oxygen <= 0 then finish() end
    end
    if self.caption_t > 0 then self.caption_t = self.caption_t - dt end
    if self.flash > 0 then self.flash = self.flash - dt end
    if ui then draw_hud() end
end

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    -- Viewfinder: corner brackets and a centre mark, and a hint of how good
    -- a photo would be right now.
    local bx, by, bw, bh = w * 0.18, h * 0.16, w * 0.64, h * 0.68
    local L, T = 40 * k, 3 * k
    for _, c in ipairs({ { bx, by, 1, 1 }, { bx + bw, by, -1, 1 }, { bx, by + bh, 1, -1 }, { bx + bw, by + bh, -1, -1 } }) do
        local x, y, sx, sy = c[1], c[2], c[3], c[4]
        ui.rect(sx > 0 and x or x - L, sy > 0 and y or y - T, L, T, 0.8, 0.95, 1, 0.7)
        ui.rect(sx > 0 and x or x - T, sy > 0 and y or y - L, T, L, 0.8, 0.95, 1, 0.7)
    end
    ui.rect(w / 2 - 10 * k, h / 2 - 1 * k, 20 * k, 2 * k, 0.8, 0.95, 1, 0.6)
    ui.rect(w / 2 - 1 * k, h / 2 - 10 * k, 2 * k, 20 * k, 0.8, 0.95, 1, 0.6)

    ui.rect(16 * k, 16 * k, 300 * k, 100 * k, 0.0, 0.04, 0.08, 0.7)
    ui.text(28 * k, 24 * k, "DEEP LENS", 22 * k, 0.6, 0.9, 1.0, 1)
    ui.text(28 * k, 54 * k, "Score  " .. game.score .. " / " .. TARGET, 18 * k, 1, 1, 1, 1)
    ui.text(28 * k, 80 * k, "Film  " .. game.film .. "    Air  " .. math.ceil(game.oxygen) .. " s", 17 * k,
        0.85, game.oxygen < 30 and 0.5 or 0.95, game.oxygen < 30 and 0.45 or 1, 1)

    if self.caption and self.caption_t > 0 then
        local cw = ui.text_width(self.caption, 20 * k)
        ui.rect(w / 2 - cw / 2 - 14 * k, h * 0.86 - 8 * k, cw + 28 * k, 34 * k, 0.0, 0.04, 0.08, 0.75)
        ui.text(w / 2 - cw / 2, h * 0.86, self.caption, 20 * k, 1, 0.95, 0.8, 1)
    end
    local help = "WASD swim   Q / E down / up   MOUSE or ARROWS look   CLICK or F photo   R restart"
    local hw = ui.text_width(help, 14 * k)
    ui.text(w / 2 - hw / 2, h - 30 * k, help, 14 * k, 0.6, 0.75, 0.85, 1)

    if game.done then
        local msg = game.won and string.format("Published!  %d points", game.score) or string.format("Back on the boat: %d / %d", game.score, TARGET)
        local mw = ui.text_width(msg, 36 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.0, 0.04, 0.08, 0.85)
        ui.text(w / 2 - mw / 2, h / 2 - 36 * k, msg, 36 * k, 0.6, 0.9, 1.0, 1)
        local sub = "Press R to dive again"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.9, 0.9, 0.9, 1)
    end
end
