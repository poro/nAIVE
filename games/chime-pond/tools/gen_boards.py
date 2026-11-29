#!/usr/bin/env python3
"""Generates the three pond boards (scenes/level_1..3.yaml) and the solution
tests (tests/test_solutions.lua). Each board is a 7x7 grid with water gaps;
stones are pebbles (size 1, stop the ripple), stones (2, pass it to the four
neighbours) or boulders (3, pass it to all eight). A board is kept only if a
brute-force search finds it solvable in its strike budget and not in fewer.
Run from the game folder: python3 tools/gen_boards.py"""
import itertools, random

N = 7
SPACING = 2.4
LEVELS = [  # (seed, strikes, targets, water fraction)
    (11, 2, 5, 0.30),
    (23, 3, 7, 0.36),
    (37, 3, 9, 0.40),
]

def ripple(board, start):
    """Cells that ring when `start` is struck."""
    rung, todo = {start}, [start]
    while todo:
        r, c = todo.pop()
        size = board[(r, c)]
        if size == 1: continue
        steps = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        if size == 3: steps += [(1, 1), (1, -1), (-1, 1), (-1, -1)]
        for dr, dc in steps:
            n = (r + dr, c + dc)
            if n in board and n not in rung:
                rung.add(n); todo.append(n)
    return rung

def solve(board, targets, strikes):
    cells = sorted(board)
    reach = {c: ripple(board, c) for c in cells}
    for k in range(1, strikes + 1):
        for combo in itertools.combinations(cells, k):
            if targets <= set().union(*(reach[c] for c in combo)):
                return k, combo
    return None, None

def make(seed, strikes, ntargets, water):
    rng = random.Random(seed)
    while True:
        board = {}
        for r in range(N):
            for c in range(N):
                if rng.random() >= water:
                    board[(r, c)] = rng.choices([1, 2, 3], weights=[5, 4, 1])[0]
        targets = set(rng.sample(sorted(board), ntargets))
        k, combo = solve(board, targets, strikes)
        if k == strikes:          # solvable, and not with fewer strikes
            return board, targets, combo

out = []
def w(line): out.append(line)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)

def write_scene(path, title, level, nlevels, strikes, board, targets):
    out.clear()
    w(f'name: "{title}"')
    w("settings:")
    w("  ambient_light: [0.10, 0.10, 0.14]")
    w("  gravity: [0, -9.81, 0]")
    w("  sky:")
    w("    zenith: [0.05, 0.08, 0.20]")
    w("    horizon: [0.55, 0.45, 0.60]")
    w("    ground: [0.05, 0.06, 0.08]")
    w("    intensity: 0.6")
    w("")
    w("entities:")
    ent("pond", f"""
transform:
  position: [0, 0, 0]
script:
  source: logic/pond.lua
""", [f"level_{level}", f"levels_{nlevels}", f"strikes_{strikes}"])
    half = (N - 1) * SPACING / 2
    ent("main_camera", f"""
transform:
  position: [0, 17.5, 13.5]
  rotation: [-52, 0, 0]
camera:
  fov: 55
  near: 0.1
  far: 200
  role: main
""")
    ent("moon", """
transform:
  position: [0, 0, 0]
directional_light:
  direction: [-0.3, -1.0, -0.5]
  color: [0.75, 0.8, 1.0]
  intensity: 1.2
  shadow_extent: 16
""")
    ent("water", """
transform:
  position: [0, -0.15, 0]
  scale: [60, 0.3, 60]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/water.yaml
""")
    ent("selector", f"""
transform:
  position: [0, 0.75, 0]
  scale: [2.4, 2.4, 2.4]
mesh_renderer:
  mesh: procedural:torus
  material: assets/materials/selector.yaml
  cast_shadows: false
""")
    for (r, c), size in sorted(board.items()):
        x, z = c * SPACING - half, r * SPACING - half
        rad = {1: 0.55, 2: 0.8, 3: 1.05}[size]
        tags = ["stone", f"size_{size}", f"row_{r}", f"col_{c}"] + (["gold"] if (r, c) in targets else [])
        mat = "gold" if (r, c) in targets else f"stone_{size}"
        ent(f"stone_{r}_{c}", f"""
transform:
  position: [{x:.2f}, 0.15, {z:.2f}]
  scale: [{2*rad:.2f}, {0.35 + 0.15*size:.2f}, {2*rad:.2f}]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/{mat}.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{rad:.2f}, 0.3, {rad:.2f}]
point_light:
  color: [1.0, 0.85, 0.5]
  intensity: 0
  range: 5
script:
  source: logic/stone.lua
""", tags)
    open(path, "w").write("\n".join(out) + "\n")

solutions = []
for level, (seed, strikes, ntargets, water) in enumerate(LEVELS, 1):
    board, targets, combo = make(seed, strikes, ntargets, water)
    solutions.append((level, strikes, combo))
    write_scene(f"scenes/level_{level}.yaml", f"Chime Pond {level}", level, len(LEVELS), strikes, board, targets)
    print(f"level {level}: {len(board)} stones, {ntargets} gold, solved in {strikes}: {combo}")

# A small hand-made board for the rules tests: a boulder at (3, 1) whose ring
# reaches (2, 0), (2, 2) and the stone (4, 2), which passes it to (4, 3);
# the pebble (3, 4) is out of reach. Gold on (4, 3) and (3, 4).
rules = {(3, 1): 3, (2, 0): 1, (2, 2): 1, (4, 2): 2, (4, 3): 1, (3, 4): 1, (0, 6): 2}
write_scene("scenes/test_rules.yaml", "Chime Pond rules", 1, 1, 2, rules, {(4, 3), (3, 4)})

# Solution tests: move the selector with the arrow keys and strike with Space,
# exactly as a player would.
t = ["-- Generated by tools/gen_boards.py: each board's solution, played with the",
     "-- arrow keys and Space. The selector starts at the centre (3, 3).", "",
     "local function key(k) input.inject(k, \"press\", nil) wait_frames(1) input.inject(k, \"release\", nil) wait_frames(1) end",
     "local function strike_at(r, c, from)",
     "    local dr, dc = r - from[1], c - from[2]",
     "    for _ = 1, math.abs(dr) do key(dr > 0 and \"ArrowDown\" or \"ArrowUp\") end",
     "    for _ = 1, math.abs(dc) do key(dc > 0 and \"ArrowRight\" or \"ArrowLeft\") end",
     "    key(\"Space\")",
     "    wait_seconds(2.5)   -- let the ripple finish",
     "    return { r, c }",
     "end", ""]
for level, strikes, combo in solutions:
    t.append(f"function test_level_{level}_is_solved_in_{strikes}_strikes()")
    t.append(f"    scene.load(\"scenes/level_{level}.yaml\")")
    t.append("    wait_for_event(\"lifecycle.scene_loaded\")")
    t.append("    wait_frames(2)")
    t.append("    local at = { 3, 3 }")
    for (r, c) in combo:
        t.append(f"    at = strike_at({r}, {c}, at)")
    t.append("    assert(get_game_value(\"cleared\") == true, \"the solution should ring every gold stone, lit \" .. tostring(get_game_value(\"gold_lit\")) .. \" of \" .. tostring(get_game_value(\"gold_total\")))")
    t.append(f"    assert(get_game_value(\"strikes_left\") == 0, \"all {strikes} strikes used\")")
    t.append("end")
    t.append("")
open("tests/test_solutions.lua", "w").write("\n".join(t))
print("wrote tests/test_solutions.lua")
