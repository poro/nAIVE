-- A jellyfish: a Gaussian splat cloud that drifts around its home, turns
-- slowly and pulses. Its tags say its species and rarity (photo points).

local function tag_number(prefix)
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^" .. prefix .. "_(%d+)$")
        if v then return tonumber(v) end
    end
end

function init()
    self.hx, self.hy, self.hz = entity.get_position(_entity_string_id)
    self.drift = (tag_number("drift") or 1) > 0
    local n = #_entity_string_id * 1.37 + (self.hx or 0) * 0.11
    self.phase = n
    self.t = 0
end

function update(dt)
    self.t = self.t + dt
    if not self.drift then return end
    local t = self.t * 0.18 + self.phase
    local x = self.hx + math.sin(t) * 2.5
    local z = self.hz + math.cos(t * 0.7) * 2.5
    local y = self.hy + math.sin(t * 1.9) * 0.8
    entity.set_position(_entity_string_id, x, y, z)
    entity.set_rotation(_entity_string_id, 0, (self.t * 6 + self.phase * 40) % 360, 0)
    local pulse = 1.0 + 0.07 * math.sin(self.t * 4.5 + self.phase)
    entity.set_scale(_entity_string_id, pulse, 1.0 / math.sqrt(pulse), pulse)
end
