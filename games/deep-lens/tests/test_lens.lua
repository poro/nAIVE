-- Headless tests of Deep Lens. The test runner draws nothing but has the
-- camera API, so camera.world_to_screen scores photos exactly as the game does.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_frames(2)
end

-- input.inject ignores the project's bindings for action names it doesn't
-- know (in 0.1.26 "photo" would be taken as a key called "photo"), so press
-- the F key that input/bindings.yaml binds to the photo action.
local function snap()
    input.inject("F", "press", nil)
    wait_frames(1)
    input.inject("F", "release", nil)
    wait_frames(1)
end

function test_the_dive_site_has_twelve_jellies()
    load("main")
    for i = 1, 12 do
        assert(scene.find("jelly_" .. i) ~= nil, "jelly_" .. i .. " missing")
    end
    assert(scene.find("marine_snow") ~= nil, "marine snow missing")
    assert(get_game_value("film") == 8, "8 frames of film")
    assert(get_game_value("target") == 300, "target 300")
end

function test_a_centred_jelly_scores_close_to_its_rarity()
    load("test_portrait")
    snap()
    assert(event_occurred("lens.photo", { subject = "lantern" }), "the lantern jelly should be the subject")
    local p = get_game_value("last_points")
    -- 20 for a perfect lantern shot plus the 15 first-species bonus.
    assert(p >= 32 and p <= 35, "a centred lantern at 7 m should score about 35, got " .. tostring(p))
    assert(get_game_value("film") == 7, "one frame used")
end

function test_the_species_bonus_comes_once()
    load("test_portrait")
    snap()
    local first = get_game_value("last_points")
    snap()
    local second = get_game_value("last_points")
    assert(first - second == 15, string.format("the bonus should apply once: %s then %s", tostring(first), tostring(second)))
end

function test_open_water_scores_nothing()
    load("test_empty")
    snap()
    assert(event_occurred("lens.photo", { subject = "nothing" }), "a photo away from the jelly has no subject")
    assert(get_game_value("last_points") == 0, "open water scores 0")
end

function test_a_roll_of_rare_shots_wins()
    load("test_rare")
    for i = 1, 8 do snap() end
    assert(wait_for_event("lens.won", 1), "8 good siphon shots should beat 300")
    assert(get_game_value("score") >= 300, "score " .. tostring(get_game_value("score")))
    assert(get_game_value("film") == 0, "out of film")
end

function test_running_out_of_air_ends_the_dive()
    load("test_air")
    assert(wait_for_event("lens.lost", 5), "3 s of air should end the dive with 0 points")
    assert(get_game_value("won") == false, "not won")
end

function test_swimming_moves_the_camera()
    load("test_portrait")
    local _, _, z0 = get_position("diver")
    input.inject("move_forward", "press", nil)
    wait_seconds(0.5)
    input.inject("move_forward", "release", nil)
    local _, _, z1 = get_position("diver")
    assert(z0 - z1 > 2.0, string.format("half a second of W should swim about 2.5 m forward: %.2f -> %.2f", z0, z1))
end
