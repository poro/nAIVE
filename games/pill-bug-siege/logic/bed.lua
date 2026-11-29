-- The seedling bed. A pill bug that rolls into it eats seedlings (damage)
-- and is gone. When the bed's health reaches zero the siege is lost.

function init()
    self.flash = 0
end

function on_collision(other)
    if string.sub(other, 1, 4) ~= "bug_" or game.done then return end
    if not entity.exists(other) or not entity.is_alive(other) then return end
    local dmg = entity.has_tag(other, "big") and 4 or 2
    entity.destroy(other)
    entity.damage(_entity_string_id, dmg)
    events.emit("siege.bed_hit", { bug = other })
end

function on_damage(amount, source)
    self.flash = 0.4
    if ui then ui.flash(0.9, 0.3, 0.1, 0.3, 0.25) end
    if camera then camera.shake(0.2, 0.25) end
end

function on_death()
    if game.done then return end
    game.lost, game.done = true, true
    events.emit("siege.lost", { wave = tostring(game.wave) })
end

function update(dt)
    if self.flash > 0 then
        self.flash = self.flash - dt
        local k = math.max(self.flash, 0) * 3
        entity.set_emission(_entity_string_id, k, k * 0.2, 0)
    end
end
