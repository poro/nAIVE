-- Headless tests of Lantern Lanes. The game exposes the next lantern's time
-- and lane, so a test can press the right key at the right moment.

local LANE_KEYS = { "D", "F", "J", "K" }

local function load()
    scene.load("scenes/main.yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_frames(1)
end

local function tap(key)
    input.inject(key, "press", nil)
    wait_frames(1)
    input.inject(key, "release", nil)
end

-- Press the next lantern's key `late` seconds after it reaches the line.
local function play_next(late)
    local t, lane = get_game_value("next_time"), get_game_value("next_lane")
    assert(wait_until(function() return get_game_value("clock") >= t + late - 1 / 120 end, 5), "the clock never reached the next lantern")
    tap(LANE_KEYS[lane])
    wait_frames(1)
end

function test_the_chart_has_sixty_lanterns()
    load()
    assert(get_game_value("notes") == 60, "60 lanterns")
    assert(get_game_value("health") == 8, "8 misses allowed")
    local t = get_game_value("next_time")
    assert(t > 1.9 and t < 2.1, "the first lantern reaches the line at 2 s, got " .. tostring(t))
end

function test_pressing_on_time_is_perfect_and_late_is_good()
    load()
    play_next(0)
    assert(get_game_value("perfect") == 1, "on time should be perfect")
    play_next(0.09)
    assert(get_game_value("good") == 1, "0.09 s late should be good")
    assert(get_game_value("combo") == 2, "two in a row")
    assert(get_game_value("score") == 150, "100 + 50, got " .. tostring(get_game_value("score")))
end

function test_a_stray_press_breaks_the_combo_but_costs_nothing()
    load()
    play_next(0)
    tap("K") tap("D")   -- nothing near the line
    assert(get_game_value("combo") == 0, "a stray press should break the combo")
    assert(get_game_value("health") == 8, "but not cost health")
    assert(get_game_value("stray") >= 1, "strays are counted")
end

function test_playing_every_lantern_on_time_fills_the_sky()
    load()
    for i = 1, 60 do play_next(0) end
    assert(wait_for_event("lanes.won", 2), "a perfect run should win")
    assert(get_game_value("perfect") == 60, "60 perfects, got " .. tostring(get_game_value("perfect")))
    assert(get_game_value("best_combo") == 60, "one long combo")
    log.info("Perfect run scored " .. get_game_value("score"))
end

function test_letting_lanterns_drift_past_darkens_the_river()
    load()
    assert(wait_for_event("lanes.lost", 30), "eight misses should end the song")
    assert(get_game_value("miss") == 8, "exactly 8 misses, got " .. tostring(get_game_value("miss")))
    assert(get_game_value("won") == false, "not won")
end
