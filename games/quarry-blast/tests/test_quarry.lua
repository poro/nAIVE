-- Headless tests of Quarry Blast: the blocks are real dynamic bodies, so the
-- blasts, the falls and the counting all run headless.

local function load(name)
    scene.load("scenes/" .. name .. ".yaml")
    wait_for_event("lifecycle.scene_loaded")
    wait_seconds(0.5)   -- let the stacks settle
end
local function tap(k) input.inject(k, "press", nil) wait_frames(1) input.inject(k, "release", nil) wait_frames(1) end
local function hold(k, s) input.inject(k, "press", nil) wait_seconds(s) input.inject(k, "release", nil) wait_frames(1) end

function test_the_quarry_starts_stacked()
    load("main")
    assert(get_game_value("blocks") == 24, "24 blocks")
    assert(get_game_value("charges") == 3, "3 charges")
    local _, y = get_position("block_8")
    assert(y > 3, "the top of the first tower should stand above 3 m, got " .. y)
end

function test_a_blast_throws_blocks_into_the_pit()
    load("test_one_tower")
    hold("ArrowUp", 0.5)          -- marker from z=2 to z=0, under the tower
    tap("Space")
    assert(wait_for_event("quarry.settled", 5), "the blocks should land")
    local knocked = get_game_value("knocked")
    assert(knocked >= 4, "a charge under a tower should throw at least 4 of its 8 blocks into the pit, got " .. knocked)
    log.info("One blast knocked " .. knocked .. " of 8")
end

function test_a_blast_far_away_does_nothing()
    load("test_one_tower")
    hold("ArrowRight", 1.5)       -- 6 m to the side
    tap("Space")
    assert(wait_for_event("quarry.settled", 5), "settle")
    assert(get_game_value("knocked") == 0, "a distant charge shouldn't move the tower")
    assert(get_game_value("charges") == 2, "but it uses a charge")
end

function test_three_wasted_charges_lose()
    -- One tower at the centre; charges 6 m to the side reach nothing.
    -- (wait_for_event returns at once for an event already logged, so this
    -- waits out each settle instead.)
    load("test_one_tower")
    hold("ArrowRight", 1.5)
    for i = 1, 3 do
        tap("Space")
        wait_seconds(2.7)
    end
    assert(get_game_value("charges") == 0, "all three charges used")
    assert(get_game_value("knocked") == 0, "nothing knocked")
    assert(event_occurred("quarry.lost"), "out of charges with too few blocks down should lose")
end

function test_a_charge_under_each_tower_clears_the_quarry()
    load("main")
    hold("ArrowUp", 0.5)          -- z=0, centre tower
    tap("Space") assert(wait_for_event("quarry.settled", 5), "settle 1")
    hold("ArrowLeft", 1.0)        -- x=-4
    tap("Space") wait_seconds(2.6)
    hold("ArrowRight", 2.0)       -- x=+4
    tap("Space") wait_seconds(2.6)
    local knocked = get_game_value("knocked")
    log.info("Three blasts knocked " .. knocked .. " of 24")
    assert(knocked >= 16, "a charge under each tower should clear at least 16, got " .. knocked)
    assert(get_game_value("won") == true, "won")
end
