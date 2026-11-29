-- A clock hand on the title and end cards: hand_N tag = turns per minute.
function init()
    self.rate = 1
    for _, tag in ipairs(entity.get_tags(_entity_string_id) or {}) do
        local v = string.match(tag, "^hand_(%d+)$")
        if v then self.rate = tonumber(v) end
    end
    self.t = 0
end
function update(dt)
    self.t = self.t + dt
    local a = self.t * self.rate * 6
    local r = math.rad(a)
    local len = self.rate > 1 and 0.9 or 0.6
    entity.set_position(_entity_string_id, math.sin(r) * len, 3.2 + math.cos(r) * len, entity.has_tag(_entity_string_id, "hand_12") and -1.68 or -1.7)
    entity.set_rotation(_entity_string_id, 0, 0, -a)
end
