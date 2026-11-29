-- Headless tests of Pill Bug Siege. The headless runner can't spawn the
-- sunflower's seed projectiles, so bugs here die on static thorns
-- (collision_damage) instead; the rules around them are the same.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
end

function test_the_garden_has_three_waves()
    load("main")
    wait_frames(1)
    assert(get_game_value("total") == 42, "42 bugs expected, got " .. tostring(get_game_value("total")))
    local a1, a2, a3 = get_game_value("alive_1"), get_game_value("alive_2"), get_game_value("alive_3")
    assert(a1 == 8 and a2 == 14 and a3 == 20,
        string.format("waves of 8, 14 and 20 expected, got %s, %s, %s", tostring(a1), tostring(a2), tostring(a3)))
    assert(get_game_value("wave") == 0, "no wave before the countdown")
    assert(wait_for_event("siege.wave_started", 3), "wave 1 should start after 2 s")
    assert(get_game_value("wave") == 1, "wave 1")
end

function test_bugs_wait_for_their_wave()
    load("main")
    local x0, _, z0 = get_position("bug_3_1")
    assert(wait_for_event("siege.wave_started", 3), "wave 1 never started")
    wait_seconds(2)
    local x1, _, z1 = get_position("bug_3_1")
    assert(math.abs(x1 - x0) + math.abs(z1 - z0) < 0.2, "a wave 3 bug should stay on the rim during wave 1")
    local ax, _, az = get_position("bug_1_1")
    assert(math.sqrt(ax * ax + az * az) < 24 - 4, "a wave 1 bug should be rolling in")
end

function test_a_bug_that_reaches_the_bed_eats_seedlings()
    load("test_bed_hit")
    assert(wait_for_event("siege.bed_hit", 5), "the bug should roll into the bed")
    wait_frames(2)
    assert(scene.find("bug_1_1") == nil, "the bug is gone once it reaches the bed")
    assert(get_game_value("kills") == 0, "reaching the bed is not a kill")
    -- That was the only bug: the garden survives with 18 of 20.
    assert(wait_for_event("siege.won", 2), "with no bugs left the siege is over")
end

function test_a_thorn_kills_a_bug_and_ends_the_siege()
    load("test_thorn")
    assert(wait_for_event("siege.bug_died", 5), "the bug should die on the thorn")
    assert(get_game_value("kills") == 1, "one kill")
    assert(wait_for_event("siege.won", 2), "the only bug died: won")
    assert(get_game_value("lost") == false, "not lost")
end

function test_the_bed_falls_to_big_bugs()
    load("test_bed_falls")
    assert(wait_for_event("siege.lost", 6), "a big bug (4 damage) should finish a 4-health bed")
    assert(get_game_value("won") == false, "not won")
end

function test_clearing_a_wave_starts_the_next()
    load("test_waves")
    assert(wait_for_event("siege.wave_cleared", 6), "wave 1 should be cleared by its thorn")
    assert(get_game_value("wave") == 1, "still wave 1 during the rest")
    assert(wait_until(function() return get_game_value("wave") == 2 end, 5), "wave 2 should start after the rest")
    assert(wait_for_event("siege.won", 8), "wave 2's bug dies on the other thorn: won")
    assert(get_game_value("kills") == 2, "two kills")
end
