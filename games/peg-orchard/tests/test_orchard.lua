-- Headless tests of Peg Orchard's rules. The headless runner drops
-- entity.spawn_ex, so these use test scenes with seeds already placed
-- (written by tools/gen_board.py) instead of the dropper.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
end

function test_board_is_built()
    load("main")
    assert(scene.find("main_camera") ~= nil, "camera missing")
    assert(scene.find("bell") ~= nil, "the golden pear is missing")
    for i = 0, 6 do
        assert(scene.find("cup_" .. i) ~= nil, "cup_" .. i .. " missing")
    end
    for r = 0, 6 do
        local n = (r % 2 == 0) and 7 or 6
        for j = 0, n - 1 do
            if not (r == 2 and j == 3) then  -- the golden pear sits there
                assert(scene.find("peg_" .. r .. "_" .. j) ~= nil, "peg_" .. r .. "_" .. j .. " missing")
            end
        end
    end
    wait_frames(2)
    assert(get_game_value("score") == 0, "score should start at 0")
    assert(get_game_value("target") == 300, "target should be 300")
end

function test_a_seed_in_the_center_cup_scores_150()
    load("test_center")
    assert(wait_for_event("orchard.scored", 5), "no seed reached a cup")
    -- event_occurred only matches string payload values, so match the cup id.
    assert(event_occurred("orchard.scored", { cup = "cup_3" }), "the seed should land in the center cup")
    assert(get_game_value("last_cup") == 150, "the center cup should be worth 150")
end

function test_three_center_seeds_win_the_harvest()
    load("test_center")
    assert(wait_until(function() return get_game_value("settled") == 3 end, 8),
        "all three seeds should land, settled=" .. tostring(get_game_value("settled")))
    assert(get_game_value("score") == 450, "3 x 150 = 450, got " .. tostring(get_game_value("score")))
    assert(wait_for_event("orchard.won", 2), "450 >= 300 should win")
    assert(get_game_value("won") == true, "game.won should be true")
    assert(get_game_value("lost") == false, "game.lost should stay false")
end

function test_eight_edge_seeds_run_out()
    load("test_edge")
    assert(wait_until(function() return get_game_value("settled") == 8 end, 10),
        "all eight seeds should land, settled=" .. tostring(get_game_value("settled")))
    assert(get_game_value("score") == 80, "8 x 10 = 80, got " .. tostring(get_game_value("score")))
    assert(wait_for_event("orchard.lost", 2), "80 < 300 with no seeds left should lose")
    assert(get_game_value("won") == false, "should not win with 80")
end

function test_the_golden_pear_rings_for_points()
    load("test_bell")
    assert(wait_for_event("orchard.bell", 5), "a seed dropped onto the pear should ring it")
    assert(get_game_value("bell_hits") >= 1, "bell_hits should count")
    assert(wait_for_event("orchard.scored", 15), "the seed should still reach a cup")
    local s = get_game_value("score")
    assert(s >= 15, "bell (5+) plus the lowest cup (10) is at least 15, got " .. tostring(s))
    log.info("Bell seed scored " .. s)
end
