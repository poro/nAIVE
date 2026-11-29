#!/usr/bin/env python3
"""Writes scenes/main.yaml (the courtyard) and the test scenes.
Run from the game folder: python3 tools/gen_courtyard.py"""

LAMPS = [(-10, 0, 8), (10, 0, 8), (-12, 0, -6), (12, 0, -8), (0, 0, -14), (16, 2.4, 13)]
WIND = [((0, 2.2), (8, 2.2)), ((-12, 1), (3.2, 7))]  # (center xz, size xz)
CRATES = [((8.4, 13.0), 0.8), ((10.3, 13.0), 1.6)]  # (center xz, top height)
LEDGE = ((14.5, 12.0), (6.0, 6.0), 2.4)  # center xz, size xz, top
out = []
def w(line): out.append(line)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)
def box(id, pos, size, mat, collider=True, tags=None):
    c = f"""
transform:
  position: [{pos[0]}, {pos[1]}, {pos[2]}]
  scale: [{size[0]}, {size[1]}, {size[2]}]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/{mat}.yaml
"""
    if collider:
        c += f"""rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{size[0]/2}, {size[1]/2}, {size[2]/2}]
"""
    ent(id, c, tags)

def scene(name, player=(0, 1.0, 12), lamps=LAMPS, dusk=75, wind=WIND):
    out.clear()
    w(f'name: "{name}"')
    w("settings:")
    w("  ambient_light: [0.07, 0.06, 0.08]")
    w("  gravity: [0, -9.81, 0]")
    w("  sky:")
    w("    zenith: [0.10, 0.10, 0.26]")
    w("    horizon: [0.95, 0.52, 0.30]")
    w("    ground: [0.12, 0.09, 0.08]")
    w("    intensity: 0.45")
    w("  fog:")
    w("    enabled: true")
    w("    color: [0.35, 0.22, 0.25]")
    w("    density: 0.006")
    w("")
    w("entities:")
    ent("player", f"""
transform:
  position: [{player[0]}, {player[1]}, {player[2]}]
  scale: [0.8, 1.8, 0.8]
mesh_renderer:
  mesh: procedural:cone
  material: assets/materials/cloak.yaml
camera:
  fov: 70
  near: 0.1
  far: 200
  role: main
  mode: third_person
  distance: 6.5
  height_offset: 2.2
  pitch_limits: [-50, 50]
character_controller:
  move_speed: 5.5
  sprint_multiplier: 1.7
  jump_impulse: 7.0
  step_height: 0.35
  height: 1.8
  radius: 0.35
""", ["player"])
    ent("lantern", f"""
transform:
  position: [{player[0] + 0.5}, {player[1] + 0.3}, {player[2]}]
  scale: [0.22, 0.22, 0.22]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/lamp_lit.yaml
  cast_shadows: false
point_light:
  color: [1.0, 0.75, 0.45]
  intensity: 5
  range: 6
""")
    ent("sun", """
transform:
  position: [0, 0, 0]
directional_light:
  direction: [0.7, -0.35, 0.4]
  color: [1.0, 0.6, 0.38]
  intensity: 0.55
  shadow_extent: 26
""")
    ent("dusk_glow", """
transform:
  position: [0, 16, 0]
point_light:
  color: [1.0, 0.62, 0.45]
  intensity: 140
  range: 70
""")
    box("ground", (0, -0.25, 0), (40, 0.5, 40), "flagstone")
    for i, (pos, size) in enumerate([((0, 2, -19), (40, 4, 2)), ((0, 2, 19), (40, 4, 2)), ((-19, 2, 0), (2, 4, 36)), ((19, 2, 0), (2, 4, 36))]):
        box(f"wall_{i}", pos, size, "brick")
    # Fountain in the middle.
    ent("fountain", """
transform:
  position: [0, 0.45, -2]
  scale: [5.0, 0.9, 5.0]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/stone.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [2.3, 0.45, 2.3]
""")
    ent("fountain_water", """
transform:
  position: [0, 0.92, -2]
  scale: [4.4, 0.06, 4.4]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/water.yaml
""")
    # Rooftop: a ledge in the south-east corner, reached by two crates.
    (lx, lz), (sx, sz), top = LEDGE
    box("ledge", (lx, top / 2, lz), (sx, top, sz), "brick")
    for i, ((cx, cz), ctop) in enumerate(CRATES):
        box(f"crate_{i+1}", (cx, ctop / 2, cz), (1.6, ctop, 1.6), "crate")
    # The long way up: a ramp along the east wall, for when jumping fails
    # (see dev.log: jumps are cancelled at high frame rates in 0.1.26).
    ent("ramp", """
transform:
  position: [16.5, 1.06, 6.06]
  rotation: [-21.8, 0, 0]
  scale: [2.0, 0.3, 6.46]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/crate.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [1.0, 0.15, 3.23]
""")
    # Wind lanes: crossing one costs 5 seconds of dusk.
    for i, ((cx, cz), (wx, wz)) in enumerate(wind):
        ent(f"wind_{i+1}", f"""
transform:
  position: [{cx}, 0.04, {cz}]
  scale: [{wx}, 0.04, {wz}]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/wind.yaml
  cast_shadows: false
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [{wx/2}, 0.8, {wz/2}]
  is_trigger: true
script:
  source: logic/wind.lua
""", ["wind"])
    for i, (x, y, z) in enumerate(lamps):
        n = i + 1
        ent(f"lamp_{n}", f"""
transform:
  position: [{x}, {y + 0.9}, {z}]
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [1.1, 0.9, 1.1]
  is_trigger: true
script:
  source: logic/lamp.lua
""", ["lamp"])
        ent(f"lamp_{n}_post", f"""
transform:
  position: [{x}, {y + 1.3}, {z}]
  scale: [0.18, 2.6, 0.18]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/iron.yaml
""")
        ent(f"lamp_{n}_head", f"""
transform:
  position: [{x}, {y + 2.75}, {z}]
  scale: [0.5, 0.5, 0.5]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/lamp_glass.yaml
point_light:
  color: [1.0, 0.72, 0.38]
  intensity: 0
  range: 12
""")
    ent("game", f"""
transform:
  position: [0, 0, 0]
script:
  source: logic/game.lua
""", [f"dusk_{dusk}"])
    return "\n".join(out) + "\n"

open("scenes/main.yaml", "w").write(scene("Lamplighter's Round"))
open("scenes/test_walk.yaml", "w").write(scene("test: walk to lamp 1", player=(-10, 1.0, 12.5)))
open("scenes/test_last_lamp.yaml", "w").write(scene("test: one lamp under the player", player=(0, 1.0, 12), lamps=[(0, 0, 12)]))
open("scenes/test_dusk.yaml", "w").write(scene("test: short dusk", dusk=3))
open("scenes/test_ramp.yaml", "w").write(scene("test: walk up the ramp", player=(16.5, 1.0, 1.5)))
open("scenes/test_wind.yaml", "w").write(scene("test: walk through wind", player=(0, 1.0, 6)))
print("wrote 5 scenes")
