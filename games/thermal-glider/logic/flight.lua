-- Thermal Glider: fly a paper glider through the rings over a valley whose
-- terrain this script generates (mesh.create) from the same height function
-- it uses to tell when you hit the ground. Thermals (rising motes) lift you.
--   W / Up dive, S / Down climb, A / D turn, R start again.
-- The number of rings comes from a rings_N tag; a thermal_start tag puts a
-- thermal under the start (both for test scenes).

local SIZE, CELLS = 160, 72          -- terrain square (m) and grid cells per side
local RING_RADIUS = 5.0
local THERMAL_RADIUS, THERMAL_LIFT = 7.0, 6.0
local START = { x = 0, y = 32, z = 62 }

-- Deterministic value noise.
local function hash(ix, iz)
    local n = (ix * 374761393 + iz * 668265263) & 0xffffffff
    n = ((n ~ (n >> 13)) * 1274126177) & 0xffffffff
    return ((n ~ (n >> 16)) & 0xffff) / 65535
end
local function noise(x, z)
    local ix, iz = math.floor(x), math.floor(z)
    local fx, fz = x - ix, z - iz
    fx, fz = fx * fx * (3 - 2 * fx), fz * fz * (3 - 2 * fz)
    local a = hash(ix, iz) + (hash(ix + 1, iz) - hash(ix, iz)) * fx
    local b = hash(ix, iz + 1) + (hash(ix + 1, iz + 1) - hash(ix, iz + 1)) * fx
    return a + (b - a) * fz
end

-- Ground height at (x, z): rolling hills, smaller bumps, and a rim of
-- mountains around the valley.
function height(x, z)
    local r = math.sqrt(x * x + z * z) / (SIZE / 2)
    return 13 * noise(x / 26 + 10, z / 26 + 3) + 5 * noise(x / 9, z / 9) + 26 * math.max(0, r - 0.72) ^ 1.6 * 3 - 1
end

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

-- Four meshes, one per height band, so the valley is coloured by height
-- (mesh.create gives every vertex the same upward normal).
local function build_terrain()
    local step = SIZE / CELLS
    local verts, h = {}, {}
    for j = 0, CELLS do
        for i = 0, CELLS do
            local x, z = -SIZE / 2 + i * step, -SIZE / 2 + j * step
            local y = height(x, z)
            verts[#verts + 1] = { x, y, z }
            h[#h + 1] = y
        end
    end
    local bands = { sand = {}, grass = {}, rock = {}, snow = {} }
    local function band(y) return y < 2.5 and "sand" or y < 10 and "grass" or y < 17 and "rock" or "snow" end
    for j = 0, CELLS - 1 do
        for i = 0, CELLS - 1 do
            local a = j * (CELLS + 1) + i
            local b, c, d = a + 1, a + CELLS + 1, a + CELLS + 2
            local t1 = bands[band((h[a + 1] + h[c + 1] + h[b + 1]) / 3)]
            t1[#t1 + 1] = a; t1[#t1 + 1] = c; t1[#t1 + 1] = b
            local t2 = bands[band((h[b + 1] + h[c + 1] + h[d + 1]) / 3)]
            t2[#t2 + 1] = b; t2[#t2 + 1] = c; t2[#t2 + 1] = d
        end
    end
    for name, idx in pairs(bands) do
        if #idx > 0 then
            mesh.create("terrain_" .. name, verts, idx, {})
            entity.spawn("terrain_" .. name, "runtime:terrain_" .. name, "assets/materials/" .. name .. ".yaml", 0, 0, 0, 1, 1, 1)
        end
    end
end

-- A thin ring (a torus in the XY plane, facing Z) for the course.
local function build_ring()
    local verts, idx, SEG, TUBE, R, r = {}, {}, 40, 6, RING_RADIUS, 0.22
    for i = 0, SEG - 1 do
        local a = i / SEG * 2 * math.pi
        for j = 0, TUBE - 1 do
            local b = j / TUBE * 2 * math.pi
            local rr = R + r * math.cos(b)
            verts[#verts + 1] = { rr * math.cos(a), rr * math.sin(a), r * math.sin(b) }
        end
    end
    for i = 0, SEG - 1 do
        for j = 0, TUBE - 1 do
            local a = i * TUBE + j
            local b = ((i + 1) % SEG) * TUBE + j
            local c = i * TUBE + (j + 1) % TUBE
            local d = ((i + 1) % SEG) * TUBE + (j + 1) % TUBE
            idx[#idx + 1] = a; idx[#idx + 1] = b; idx[#idx + 1] = c
            idx[#idx + 1] = c; idx[#idx + 1] = b; idx[#idx + 1] = d
        end
    end
    mesh.create("ring", verts, idx, {})
end

local function build_glider()
    -- A paper plane pointing -Z: two wings and a keel.
    mesh.create("glider", {
        { 0, 0, -1.3 }, { -1.15, 0.08, 0.7 }, { 1.15, 0.08, 0.7 }, { 0, 0, 0.7 }, { 0, -0.32, 0.55 },
    }, { 0, 1, 3, 0, 3, 2, 0, 4, 3 }, {})
    entity.spawn("glider", "runtime:glider", "assets/materials/paper.yaml", START.x, START.y, START.z, 1.4, 1.4, 1.4)
end

function init()
    self.rings = {}
    local total = tag_number("rings") or 8
    -- Ring 1 straight ahead of the start; the rest wind down the valley.
    for k = 1, total do
        local x, z, y
        if k == 1 then
            x, z, y = 0, 42, START.y - 1.5
        else
            x, z = 11 * math.sin(k * 1.15), 42 - (k - 1) * 14.5
            y = math.max(height(x, z) + 9, 14)
        end
        self.rings[k] = { x = x, y = y, z = z }
    end
    self.thermals = {}
    if entity.has_tag(_entity_string_id, "thermal_start") then
        self.thermals[#self.thermals + 1] = { x = START.x, z = START.z - 10 }
    end
    for k = 1, total - 1 do
        local a, b = self.rings[k], self.rings[k + 1]
        local side = (k % 2 == 0) and 9 or -9
        self.thermals[#self.thermals + 1] = { x = (a.x + b.x) / 2 + side, z = (a.z + b.z) / 2 }
    end
    self.x, self.y, self.z = START.x, START.y, START.z
    self.yaw, self.pitch, self.roll, self.speed = 0, -4, 0, 15
    self.t = 0
    game.rings_total = total
    game.rings_passed = 0
    game.crashed = false
    game.won = false
    game.done = false
    game.in_thermal = false

    build_terrain()
    build_glider()
    build_ring()
    for k, r in ipairs(self.rings) do
        entity.spawn("ring_" .. k, "runtime:ring", "assets/materials/ring.yaml", r.x, r.y, r.z, 1, 1, 1)
        local nxt = self.rings[k + 1] or { x = r.x, z = r.z - 10 }
        r.face = math.deg(math.atan(-(nxt.x - r.x), -(nxt.z - r.z)))
    end
    for i, th in ipairs(self.thermals) do
        for m = 1, 8 do
            entity.spawn("mote_" .. i .. "_" .. m, "procedural:sphere", "assets/materials/thermal.yaml", th.x, height(th.x, th.z) + m * 3, th.z, 0.35, 0.35, 0.35)
        end
    end
    expose()
end

function expose()
    game.altitude = self.y - height(self.x, self.z)
    game.speed = self.speed
    game.x, game.y, game.z = self.x, self.y, self.z
    game.yaw = self.yaw
    local r = self.rings[game.rings_passed + 1]
    game.ring_x, game.ring_y, game.ring_z = r and r.x or 0, r and r.y or 0, r and r.z or 0
end

local function crash(why)
    game.crashed, game.done = true, true
    self.crash_reason = why
    if camera then camera.shake(0.6, 0.6) end
    events.emit("glider.crashed", { why = why })
end

function update(dt)
    self.t = self.t + dt
    if input.just_pressed("restart") then scene.load("scenes/main.yaml") return end

    if not game.done then
        local want = -4
        if input.pressed("dive") then want = -28 end
        if input.pressed("climb") then want = 18 end
        if self.speed < 9 then want = math.min(want, -12) end      -- stalling: the nose drops
        self.pitch = self.pitch + (want - self.pitch) * math.min(1, dt * 2.5)
        local turn = 0
        if input.pressed("turn_left") then turn = turn + 1 end
        if input.pressed("turn_right") then turn = turn - 1 end
        self.yaw = self.yaw + turn * 70 * dt
        self.roll = self.roll + (turn * 30 - self.roll) * math.min(1, dt * 3)

        local p = math.rad(self.pitch)
        local accel = -9.81 * math.sin(p) - 0.18 * (self.speed - 15)
        self.speed = math.clamp(self.speed + accel * dt, 6, 42)
        local lift = 0
        game.in_thermal = false
        for _, th in ipairs(self.thermals) do
            if (self.x - th.x) ^ 2 + (self.z - th.z) ^ 2 < THERMAL_RADIUS ^ 2 then lift = THERMAL_LIFT game.in_thermal = true end
        end
        local yr = math.rad(self.yaw)
        local horiz = self.speed * math.cos(p)
        self.x = self.x - math.sin(yr) * horiz * dt
        self.z = self.z - math.cos(yr) * horiz * dt
        self.y = self.y + (self.speed * math.sin(p) + lift - (self.speed < 9 and 3 or 0)) * dt

        local r = self.rings[game.rings_passed + 1]
        if r and (self.x - r.x) ^ 2 + (self.y - r.y) ^ 2 + (self.z - r.z) ^ 2 < RING_RADIUS ^ 2 then
            game.rings_passed = game.rings_passed + 1
            entity.set_base_color("ring_" .. game.rings_passed, 0.4, 0.9, 0.5)
            entity.set_emission("ring_" .. game.rings_passed, 0.4, 1.4, 0.5)
            events.emit("glider.ring", { ring = tostring(game.rings_passed) })
            if game.rings_passed >= game.rings_total then
                game.won, game.done = true, true
                events.emit("glider.won", {})
            end
        end
        if self.y < height(self.x, self.z) + 0.8 then crash("ground")
        elseif math.abs(self.x) > SIZE / 2 - 2 or math.abs(self.z) > SIZE / 2 - 2 then crash("haze") end
    end
    expose()

    -- Spawns are applied at the end of a frame, so the rings are turned to
    -- face along the course here rather than right after entity.spawn.
    if not self.rings_turned and entity.exists("ring_1") then
        for k, r in ipairs(self.rings) do entity.set_rotation("ring_" .. k, 0, r.face, 0) end
        self.rings_turned = true
    end
    entity.set_position("glider", self.x, self.y, self.z)
    entity.set_rotation("glider", self.pitch, self.yaw, self.roll)
    -- Chase camera.
    local yr = math.rad(self.yaw)
    entity.set_position("main_camera", self.x + math.sin(yr) * 9, self.y + 3.2, self.z + math.cos(yr) * 9)
    entity.set_rotation("main_camera", -12, self.yaw, 0)
    -- Motes spiral up each thermal.
    for i, th in ipairs(self.thermals) do
        local base = height(th.x, th.z)
        for m = 1, 8 do
            local a = self.t * 1.6 + m * 0.8 + i
            local up = (self.t * 4 + m * 4.5) % 36
            entity.set_position("mote_" .. i .. "_" .. m, th.x + math.cos(a) * 3, base + up, th.z + math.sin(a) * 3)
        end
    end
    if ui then draw_hud() end
end

function draw_hud()
    local w, h = ui.screen_width(), ui.screen_height()
    local k = w / 1280
    ui.rect(16 * k, 16 * k, 290 * k, 124 * k, 0.1, 0.08, 0.06, 0.6)
    ui.text(28 * k, 24 * k, "THERMAL GLIDER", 22 * k, 1.0, 0.85, 0.6, 1)
    ui.text(28 * k, 54 * k, "Rings  " .. game.rings_passed .. " / " .. game.rings_total, 18 * k, 1, 1, 1, 1)
    ui.text(28 * k, 80 * k, string.format("Speed  %d m/s", math.floor(self.speed)), 17 * k, 1, 1, 1, 1)
    local alt = math.floor(game.altitude)
    ui.text(28 * k, 106 * k, "Height  " .. alt .. " m" .. (game.in_thermal and "   THERMAL" or ""), 17 * k, 1, alt < 6 and 0.5 or 1, alt < 6 and 0.4 or 1, 1)
    -- A marker on the next ring.
    local r = self.rings[game.rings_passed + 1]
    if r and camera then
        local sx, sy, vis = camera.world_to_screen(r.x, r.y, r.z)
        if vis then
            ui.rect(sx - 8 * k, sy - 8 * k, 16 * k, 16 * k, 1.0, 0.6, 0.2, 0.9)
        end
    end
    local help = "W dive    S climb    A / D turn    R restart"
    local hw = ui.text_width(help, 15 * k)
    ui.rect(w / 2 - hw / 2 - 12 * k, h - 40 * k, hw + 24 * k, 28 * k, 0.1, 0.08, 0.06, 0.55)
    ui.text(w / 2 - hw / 2, h - 35 * k, help, 15 * k, 1, 0.95, 0.9, 1)
    if game.done then
        local msg = game.won and "Every ring flown!" or (self.crash_reason == "haze" and "Lost in the haze" or "Down in the dunes")
        local mw = ui.text_width(msg, 38 * k)
        ui.rect(w / 2 - mw / 2 - 30 * k, h / 2 - 56 * k, mw + 60 * k, 112 * k, 0.1, 0.08, 0.06, 0.82)
        ui.text(w / 2 - mw / 2, h / 2 - 38 * k, msg, 38 * k, 1.0, 0.85, 0.6, 1)
        local sub = "Rings " .. game.rings_passed .. " / " .. game.rings_total .. "    Press R to fly again"
        local sw = ui.text_width(sub, 18 * k)
        ui.text(w / 2 - sw / 2, h / 2 + 16 * k, sub, 18 * k, 0.95, 0.95, 0.95, 1)
    end
end
