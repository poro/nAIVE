-- Headless tests of Lamp Against the Moths. Swarms run on the CPU here, so
-- the swarm moves, attacks and dies as in the game, a little more slowly.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
end

function test_the_first_wave_is_released_after_the_countdown()
    load("main")
    assert(swarm.alive("moths") == 0, "the sea should start empty")
    assert(wait_for_event("moths.wave_started", 6), "wave 1 never started")
    wait_frames(2)
    assert(swarm.alive("moths") == 1500, "wave 1 should be 1,500 moths, got " .. swarm.alive("moths"))
end

function test_the_beam_burns_moths()
    load("test_quick")
    assert(wait_for_event("moths.wave_started", 3), "wave 1 never started")
    input.inject("fire", "press", nil)
    assert(wait_for_event("swarm.kills", 20), "holding the beam should burn moths flying into it")
    input.inject("fire", "release", nil)
    wait_frames(2)
    assert(get_game_value("kills") > 0, "kills should be counted")
    log.info("Beam burned " .. get_game_value("kills") .. " moths")
end

function test_the_beam_overheats()
    load("test_quick")
    input.inject("fire", "press", nil)
    assert(wait_for_event("moths.overheated", 4), "2.5 s of burning should overheat the beam")
    input.inject("fire", "release", nil)
end

function test_moths_at_the_tower_hurt_the_lamp()
    load("test_quick")
    assert(wait_for_event("swarm.hit", 30), "the moths should reach the tower and attack")
    wait_seconds(1)
    assert(not event_occurred("moths.lost"), "a few hits should not put out a 100-health lamp")
end

function test_clearing_a_wave_sends_the_next()
    load("test_quick")
    assert(wait_for_event("moths.wave_started", 3), "wave 1 never started")
    wait_frames(2)
    swarm.damage_sphere("moths", 0, 1.4, 0, 400, 100)
    assert(wait_for_event("moths.wave_cleared", 3), "wiping the swarm should clear wave 1")
    assert(wait_until(function() return get_game_value("wave") == 2 end, 8), "wave 2 should come after the rest")
    wait_frames(2)
    assert(swarm.alive("moths") == 4000, "wave 2 should be 4,000 moths, got " .. swarm.alive("moths"))
end

function test_three_cleared_waves_win()
    -- get_game_value only returns numbers and booleans (a string comes back
    -- as true), so this follows game.wave and game.won rather than game.state.
    load("test_quick")
    for wave = 1, 3 do
        assert(wait_until(function() return get_game_value("wave") == wave and swarm.alive("moths") > 0 end, 10), "wave " .. wave .. " never came")
        swarm.damage_sphere("moths", 0, 1.4, 0, 400, 100)
        assert(wait_for_event("moths.wave_cleared", 3), "wave " .. wave .. " should clear")
    end
    assert(wait_until(function() return get_game_value("won") == true end, 3), "clearing three waves should win")
    assert(get_game_value("kills") == 15500, "1,500 + 4,000 + 10,000 kills, got " .. tostring(get_game_value("kills")))
end

function test_a_smothered_lamp_loses()
    load("test_weak_lamp")
    assert(wait_for_event("moths.lost", 40), "moths reaching a 1-health lamp should put it out")
    assert(get_game_value("won") == false, "no win")
end
