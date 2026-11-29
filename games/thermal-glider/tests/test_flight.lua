-- Headless tests of Thermal Glider. The terrain meshes and rings aren't
-- spawned headless, but the flight, the height function, rings and thermals
-- all run, and they are what the game's rules use.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_frames(1)
end

function test_the_course_has_eight_rings_and_a_safe_start()
    load("main")
    assert(get_game_value("rings_total") == 8, "8 rings")
    local alt = get_game_value("altitude")
    assert(alt > 10, "the start should be well above the ground, got " .. tostring(alt))
end

function test_holding_level_flies_through_the_first_ring()
    load("main")
    assert(wait_for_event("glider.ring", 4), "ring 1 is straight ahead of the start")
    assert(get_game_value("rings_passed") == 1, "one ring")
end

function test_diving_into_the_ground_crashes()
    load("main")
    input.inject("W", "press", nil)
    assert(wait_for_event("glider.crashed", 12), "a long dive should reach the ground")
    input.inject("W", "release", nil)
    assert(get_game_value("crashed") == true, "crashed")
    assert(get_game_value("won") == false, "not won")
end

function test_diving_trades_height_for_speed()
    load("main")
    local v0 = get_game_value("speed")
    input.inject("W", "press", nil)
    wait_seconds(1.5)
    input.inject("W", "release", nil)
    assert(get_game_value("speed") > v0 + 3, "a dive should gain speed: " .. v0 .. " -> " .. get_game_value("speed"))
end

function test_a_thermal_lifts_the_glider()
    load("test_thermal")
    local y0 = get_game_value("y")
    wait_seconds(1.5)
    assert(get_game_value("y") > y0 + 3, string.format("the thermal should lift: %.1f -> %.1f", y0, get_game_value("y")))
end

function test_the_last_ring_wins()
    load("test_one_ring")
    assert(wait_for_event("glider.won", 4), "a one-ring course is won at the first ring")
    assert(get_game_value("crashed") == false, "no crash")
end
