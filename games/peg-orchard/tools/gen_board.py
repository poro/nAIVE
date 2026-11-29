#!/usr/bin/env python3
"""Writes scenes/main.yaml: the board, ~45 pegs, cups and 8 seeds.

The headless test runner drops entity.spawn, so everything a test needs is
authored in the scene instead of spawned by a script. Run from the game folder:
    python3 tools/gen_board.py
"""
ROWS = [10.2, 9.1, 8.0, 6.9, 5.8, 4.7, 3.6]
CUP_VALUES = [10, 25, 50, 150, 50, 25, 10]
SEEDS = 8
SLOT_W = 1.5
HALF_W = SLOT_W * len(CUP_VALUES) / 2  # 5.25

out = []
def w(line):
    out.append(line)
w('name: "Peg Orchard"')
w("settings:")
w("  ambient_light: [0.28, 0.27, 0.3]")
w("  gravity: [0, -9.81, 0]")
w("  sky:")
w("    zenith: [0.10, 0.16, 0.34]")
w("    horizon: [0.78, 0.62, 0.52]")
w("    ground: [0.16, 0.12, 0.10]")
w("    intensity: 0.9")
w("")
w("entities:")

def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags:
        w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines():
        w("      " + line)

ent("main_camera", """
transform:
  position: [0, 6.6, 13.5]
  rotation: [-4, 0, 0]
camera:
  fov: 55
  near: 0.1
  far: 200
  role: main
""")
ent("sun", """
transform:
  position: [0, 0, 0]
directional_light:
  direction: [-0.35, -0.8, -0.5]
  color: [1.0, 0.92, 0.82]
  intensity: 2.2
  shadow_extent: 12
""")
ent("glow_left", """
transform:
  position: [-4, 9, 3]
point_light:
  color: [1.0, 0.75, 0.5]
  intensity: 20
  range: 14
""")
ent("glow_right", """
transform:
  position: [4, 4, 3]
point_light:
  color: [0.6, 0.8, 1.0]
  intensity: 16
  range: 14
""")
ent("ground", """
transform:
  position: [0, -0.6, 0]
  scale: [40, 0.2, 30]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/grass.yaml
""")
# Back board, side walls, front glass (collider only), floor under the cups.
ent("board", f"""
transform:
  position: [0, 6.0, -0.5]
  scale: [{2*HALF_W + 0.6}, 12.8, 0.2]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/board.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{HALF_W + 0.3}, 6.4, 0.1]
  restitution: 0.2
  friction: 0.1
""")
ent("glass", f"""
transform:
  position: [0, 6.0, 0.5]
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{HALF_W + 0.3}, 6.4, 0.1]
  restitution: 0.2
  friction: 0.0
""")
for side, x in (("left", -(HALF_W + 0.2)), ("right", HALF_W + 0.2)):
    ent(f"wall_{side}", f"""
transform:
  position: [{x}, 6.0, 0]
  scale: [0.4, 12.8, 1.2]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/bark.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [0.2, 6.4, 0.6]
  restitution: 0.4
  friction: 0.2
""")
ent("cup_floor", f"""
transform:
  position: [0, -0.1, 0]
  scale: [{2*HALF_W}, 0.2, 1.2]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/bark.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{HALF_W}, 0.1, 0.6]
  restitution: 0.0
  friction: 0.9
""")
# Cup dividers between the slots.
for i in range(1, len(CUP_VALUES)):
    x = -HALF_W + i * SLOT_W
    ent(f"divider_{i}", f"""
transform:
  position: [{x:.2f}, 0.75, 0]
  scale: [0.12, 1.5, 1.0]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/bark.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [0.06, 0.75, 0.5]
  restitution: 0.1
  friction: 0.5
""")
# Cup sensors: a seed that reaches one scores its value.
for i, value in enumerate(CUP_VALUES):
    x = -HALF_W + (i + 0.5) * SLOT_W
    mat = "cup_gold" if value >= 150 else ("cup_high" if value >= 50 else "cup_low")
    ent(f"cup_{i}", f"""
transform:
  position: [{x:.2f}, 0.35, 0]
  scale: [{SLOT_W - 0.2:.2f}, 0.08, 0.9]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/{mat}.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{(SLOT_W - 0.2)/2:.2f}, 0.3, 0.45]
  is_trigger: true
script:
  source: logic/cup.lua
""", tags=["cup", f"value_{value}"])
# Pegs: apples are springy, walnuts are dead. A fixed pattern, so every run is the same board.
pattern = "AWAAWAA" "WAWWAW" "AAWAWAA" "AWAAWA" "WAAWAAW" "AWWAWA" "AAWAWAA"
k = 0
for r, y in enumerate(ROWS):
    if r % 2 == 0:
        xs = [-4.2 + 1.4 * j for j in range(7)]
    else:
        xs = [-3.5 + 1.4 * j for j in range(6)]
    for x in xs:
        if r == 2 and abs(x) < 0.01:
            continue  # the golden pear takes this spot
        kind = pattern[k % len(pattern)]
        k += 1
        if kind == "A":
            mat, rest, fric, scale, rad = "apple", 0.85, 0.1, 0.46, 0.23
        else:
            mat, rest, fric, scale, rad = "walnut", 0.05, 0.9, 0.42, 0.21
        ent(f"peg_{r}_{xs.index(x)}", f"""
transform:
  position: [{x:.2f}, {y:.2f}, 0]
  scale: [{scale}, {scale}, {scale}]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/{mat}.yaml
rigid_body:
  body_type: static
collider:
  shape: sphere
  radius: {rad}
  restitution: {rest}
  friction: {fric}
""", tags=["peg", "apple" if kind == "A" else "walnut"])
# The golden pear: a bell peg worth points on every touch.
ent("bell", """
transform:
  position: [0, 8.0, 0]
  scale: [0.5, 0.5, 0.5]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/bell.yaml
rigid_body:
  body_type: static
collider:
  shape: sphere
  radius: 0.25
  restitution: 0.9
  friction: 0.0
script:
  source: logic/bell.lua
""", tags=["peg", "bell"])
# The moving branch: a kinematic bar sweeping across the lower board.
ent("branch", """
transform:
  position: [0, 2.55, 0]
  scale: [1.8, 0.16, 0.7]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/bark.yaml
rigid_body:
  body_type: kinematic
collider:
  shape: box
  half_extents: [0.9, 0.08, 0.35]
  restitution: 0.6
  friction: 0.2
script:
  source: logic/branch.lua
""")
# The dropper the player slides along the top.
ent("dropper", """
transform:
  position: [0, 11.6, 0]
  scale: [0.5, 0.3, 0.5]
mesh_renderer:
  mesh: procedural:cone
  material: assets/materials/dropper.yaml
""")
ent("game", """
transform:
  position: [0, 0, 0]
script:
  source: logic/game.lua
""")
open("scenes/main.yaml", "w").write("\n".join(out) + "\n")
print(f"wrote scenes/main.yaml ({len(out)} lines)")

# Test scenes: the same board with seeds already placed, because the
# headless runner cannot spawn the seeds the dropper makes in the game.
base = list(out)
def seed(id, x, y):
    ent(id, f"""
transform:
  position: [{x:.2f}, {y:.2f}, 0]
  scale: [0.6, 0.6, 0.6]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/seed.yaml
rigid_body:
  body_type: dynamic
collider:
  shape: sphere
  radius: 0.3
  restitution: 0.35
  friction: 0.3
""", tags=["seed"])
def test_scene(name, seeds):
    global out
    out = list(base)
    out[0] = f'name: "Peg Orchard test: {name}"'
    for i, (x, y) in enumerate(seeds):
        seed(f"seed_{i+1}", x, y)
    open(f"scenes/test_{name}.yaml", "w").write("\n".join(out) + "\n")
    print(f"wrote scenes/test_{name}.yaml")
cx = lambda i: -HALF_W + (i + 0.5) * SLOT_W
test_scene("center", [(cx(3) - 0.35, 1.3), (cx(3) + 0.35, 1.3), (cx(3), 2.0)])
test_scene("edge", [(cx(0) - 0.3 + 0.6 * (i % 2), 1.0 + 0.65 * (i // 2)) for i in range(8)])
test_scene("bell", [(0.12, 9.3)])
