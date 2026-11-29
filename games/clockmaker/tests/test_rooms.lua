-- Headless tests of The Clockmaker's Rooms: scenes load one after another
-- and the run's state in the game table survives every scene.load.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_frames(2)
end

local function tap(k) input.inject(k, "press", nil) wait_frames(1) input.inject(k, "release", nil) wait_frames(1) end

function test_space_on_the_title_starts_room_one()
    load("title")
    tap("Space")
    assert(wait_until(function() return get_game_value("room") == 1 end, 3), "Space should load room 1")
    assert(scene.find("door") ~= nil, "room 1's door should be in the loaded scene")
    assert(get_game_value("resets") == 0, "a fresh run")
end

function test_gears_open_the_door_and_the_count_carries_into_room_two()
    load("title")
    tap("Space")
    assert(wait_until(function() return get_game_value("room") == 1 end, 3), "room 1 never loaded")
    input.inject("W", "press", nil)
    assert(wait_until(function() return get_game_value("room") == 2 end, 12), "walking north should take the gears and open the door to room 2")
    input.inject("W", "release", nil)
    wait_frames(2)
    assert(get_game_value("gears_total") == 3, "room 1's three gears should still count in room 2, got " .. tostring(get_game_value("gears_total")))
    assert(get_game_value("room_gears") == 0, "room 2 starts with none of its own")
    assert(get_game_value("run_time") > 3, "the run clock carries over")
end

function test_the_door_stays_locked_without_the_gears()
    load("test_locked")
    input.inject("W", "press", nil)
    assert(wait_for_event("door.locked", 12), "the door should refuse a player with no gears")
    input.inject("W", "release", nil)
    assert(get_game_value("room") == 1, "still in room 1")
end

function test_a_pendulum_sends_you_back_with_a_penalty()
    load("room_2")
    -- Walk to the first pendulum (about 5 m in) and stand in its path.
    input.inject("W", "press", nil)
    assert(wait_until(function() local _, _, z = get_position("player") return z < -5.0 end, 4), "never reached the pendulum")
    input.inject("W", "release", nil)
    -- The reset reloads the scene in the same frame, and an event emitted
    -- just before a scene.load doesn't reach the test's event log, so this
    -- follows the reset counter in game instead.
    assert(wait_until(function() return get_game_value("resets") == 1 end, 5), "standing in a pendulum's path should get you caught")
    wait_frames(3)
    assert(get_game_value("resets") == 1, "one reset")
    assert(get_game_value("run_time") >= 5, "the 5-second penalty is on the clock")
    assert(get_game_value("room_gears") == 0, "the room starts over")
end

function test_the_last_door_shows_the_end_card_with_the_totals()
    load("test_last_room")
    input.inject("W", "press", nil)
    assert(wait_for_event("run.finished", 15), "the last room's door should load the end card")
    input.inject("W", "release", nil)
    assert(get_game_value("finished") == true, "the run is finished")
    assert(get_game_value("gears_total") == 3, "three gears in the totals")
end
