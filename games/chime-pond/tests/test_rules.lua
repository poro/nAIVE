-- Headless tests of Chime Pond's ripple rules on a small hand-made board
-- (scenes/test_rules.yaml). Keys are pressed by name, as a player would.

local function key(k) input.inject(k, "press", nil) wait_frames(1) input.inject(k, "release", nil) wait_frames(1) end

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_frames(2)
end

function test_level_one_starts_ready()
    load("level_1")
    assert(get_game_value("level") == 1, "level 1")
    assert(get_game_value("strikes_left") == 2, "two strikes on the first pond")
    assert(get_game_value("gold_total") == 5, "five gold stones, got " .. tostring(get_game_value("gold_total")))
    assert(get_game_value("gold_lit") == 0, "none rung yet")
end

function test_a_boulder_rings_its_eight_neighbours_and_stones_pass_it_on()
    load("test_rules")
    -- The ring starts at (3, 3); the boulder is two cells left.
    key("ArrowLeft") key("ArrowLeft")
    key("Space")
    assert(wait_for_event("pond.struck", 1), "the strike should register")
    wait_seconds(2)
    -- Boulder + two pebbles + the stone + the stone's neighbour = 5 rings.
    assert(get_game_value("rings") == 5, "5 stones should ring, got " .. tostring(get_game_value("rings")))
    assert(get_game_value("gold_lit") == 1, "the ripple reaches the gold at (4, 3)")
end

function test_a_pebble_stops_the_ripple_and_the_last_gold_clears_the_pond()
    load("test_rules")
    key("ArrowLeft") key("ArrowLeft") key("Space")
    wait_seconds(2)
    key("ArrowRight") key("ArrowRight") key("ArrowRight") key("Space")   -- the pebble at (3, 4)
    wait_seconds(2)
    assert(get_game_value("rings") == 6, "the pebble rings alone: 5 + 1, got " .. tostring(get_game_value("rings")))
    assert(get_game_value("cleared") == true, "both gold stones rung: cleared")
end

function test_striking_open_water_wastes_a_strike_and_running_out_fails()
    load("test_rules")
    key("Space")                 -- (3, 3) is open water
    wait_seconds(1)
    assert(get_game_value("rings") == 0, "nothing rings in open water")
    assert(get_game_value("strikes_left") == 1, "but the strike is spent")
    key("Space")
    assert(wait_for_event("pond.failed", 3), "out of strikes with gold silent: failed")
end

function test_a_stone_rings_once_per_strike()
    load("test_rules")
    key("ArrowLeft") key("ArrowLeft") key("Space")
    wait_seconds(2)
    key("ArrowDown") key("ArrowRight") key("Space")   -- the stone at (4, 2): reaches (4, 3) and nothing else new
    wait_seconds(2)
    -- Second strike rings (4, 2) and (4, 3) again (a new strike), but no stone rings twice in one.
    assert(get_game_value("rings") == 7, "5 + 2 rings expected, got " .. tostring(get_game_value("rings")))
end
