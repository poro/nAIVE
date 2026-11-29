-- Headless tests of Lamplighter's Round. The player walks with injected
-- input through the character controller; with no mouse input the player
-- faces -Z, so "move_forward" walks north.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_frames(2)
end

function test_the_courtyard_has_six_lamps_and_a_clock()
    load("main")
    assert(scene.find("player") ~= nil, "player missing")
    for i = 1, 6 do
        assert(scene.find("lamp_" .. i) ~= nil, "lamp_" .. i .. " missing")
        assert(scene.find("lamp_" .. i .. "_head") ~= nil, "lamp_" .. i .. "_head missing")
    end
    assert(get_game_value("lamps") == 6, "game should count 6 lamps by tag, got " .. tostring(get_game_value("lamps")))
    assert(get_game_value("lit") == 0, "no lamp should start lit")
    local t = get_game_value("time_left")
    assert(t > 74 and t <= 75, "the clock should start at 75 s, got " .. tostring(t))
end

function test_walking_into_a_lamp_lights_it()
    load("test_walk")
    input.inject("move_forward", "press", nil)
    assert(wait_for_event("lamp.lit", 5), "walking north should reach lamp_1")
    input.inject("move_forward", "release", nil)
    assert(event_occurred("lamp.lit", { lamp = "lamp_1" }), "it should be lamp_1")
    assert(get_game_value("lit") == 1, "one lamp lit")
end

function test_a_lit_lamp_counts_once()
    load("test_walk")
    input.inject("move_forward", "press", nil)
    assert(wait_for_event("lamp.lit", 5), "lamp_1 never lit")
    wait_seconds(0.6)                              -- walk on through it
    input.inject("move_forward", "release", nil)
    input.inject("move_backward", "press", nil)    -- and back again
    wait_seconds(1.2)
    input.inject("move_backward", "release", nil)
    assert(get_game_value("lit") == 1, "walking back through a lit lamp must not count it again, lit=" .. tostring(get_game_value("lit")))
end

function test_lighting_the_last_lamp_wins()
    load("test_last_lamp")
    assert(wait_for_event("round.won", 3), "standing in the only lamp should win the round")
    assert(get_game_value("won") == true, "game.won")
    assert(get_game_value("lost") == false, "game.lost should stay false")
end

function test_dark_ends_the_round()
    load("test_dusk")
    assert(get_game_value("dusk") == 3, "test scene dusk should be 3 s")
    assert(wait_for_event("round.lost", 5), "the round should end in the dark")
    assert(get_game_value("won") == false, "no win in the dark")
    assert(get_game_value("time_left") == 0, "the clock should stop at 0")
end

function test_wind_costs_five_seconds()
    load("test_wind")
    local before = get_game_value("time_left")
    input.inject("move_forward", "press", nil)
    assert(wait_for_event("wind.gust", 3), "walking north from z=6 should cross the wind lane")
    input.inject("move_forward", "release", nil)
    local after = get_game_value("time_left")
    assert(before - after >= 5, string.format("wind should cost 5 s: %.2f -> %.2f", before, after))
    assert(get_game_value("gusts") == 1, "one gust")
end

function test_the_ramp_reaches_the_rooftop_lamp()
    load("test_ramp")
    input.inject("move_backward", "press", nil)   -- +Z, up the ramp
    assert(wait_for_event("lamp.lit", 6), "walking up the ramp should reach the rooftop lamp")
    input.inject("move_backward", "release", nil)
    assert(event_occurred("lamp.lit", { lamp = "lamp_6" }), "it should be lamp_6 on the rooftop")
    local _, y = get_position("player")
    assert(y > 2.5, "the player should be up on the ledge, y=" .. tostring(y))
end
