#!/usr/bin/env python3
"""Writes scenes/main.yaml (the garden and three waves of pill bugs) and the
test scenes. Run from the game folder: python3 tools/gen_garden.py"""
import math

# (wave, count, big?) — bugs wait on the rim until their wave starts.
WAVES = [(1, 8, 0), (2, 12, 2), (3, 16, 4)]
out = []
def w(line): out.append(line)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)

def bug(id, x, z, wave, big=False):
    r = 1.0 if big else 0.6
    hp = 3 if big else 1
    mat = "bug_big" if big else "bug"
    tags = ["bug", f"wave_{wave}"] + (["big"] if big else [])
    ent(id, f"""
transform:
  position: [{x:.2f}, {r}, {z:.2f}]
  scale: [{2*r}, {2*r}, {2*r}]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/{mat}.yaml
rigid_body:
  body_type: dynamic
  mass: {3.0 if big else 1.0}
collider:
  shape: sphere
  radius: {r}
  restitution: 0.1
  friction: 0.8
health:
  max: {hp}
script:
  source: logic/bug.lua
""", tags)

def scene(name, bugs, bed_hp=30, thorns=(), first_wave_at=2.0):
    out.clear()
    w(f'name: "{name}"')
    w("settings:")
    w("  ambient_light: [0.14, 0.14, 0.13]")
    w("  gravity: [0, -9.81, 0]")
    w("  sky:")
    w("    zenith: [0.25, 0.45, 0.80]")
    w("    horizon: [0.80, 0.86, 0.90]")
    w("    ground: [0.20, 0.25, 0.15]")
    w("    intensity: 0.6")
    w("")
    w("entities:")
    ent("garden", f"""
transform:
  position: [0, 0, 0]
script:
  source: logic/game.lua
""", [f"first_wave_{int(first_wave_at*10)}"])
    ent("main_camera", """
transform:
  position: [0, 25, 19]
  rotation: [-53, 0, 0]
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
  direction: [-0.4, -1.0, -0.3]
  color: [1.0, 0.94, 0.84]
  intensity: 1.7
  shadow_extent: 30
""")
    ent("ground", """
transform:
  position: [0, -0.25, 0]
  scale: [90, 0.5, 90]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/grass.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [45, 0.25, 45]
  friction: 0.8
""")
    ent("bed", f"""
transform:
  position: [0, 0.3, 0]
  scale: [4.4, 0.6, 4.4]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/soil.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [1.8, 0.3, 1.8]
  friction: 0.5
health:
  max: {bed_hp}
script:
  source: logic/bed.lua
""")
    for i in range(10):
        a = i / 10 * math.tau
        ent(f"seedling_{i+1}", f"""
transform:
  position: [{1.5*math.cos(a):.2f}, 0.8, {1.5*math.sin(a):.2f}]
  scale: [0.22, 0.4, 0.22]
mesh_renderer:
  mesh: procedural:cone
  material: assets/materials/leaf.yaml
""")
    ent("stem", """
transform:
  position: [0, 2.0, 0]
  scale: [0.3, 3.2, 0.3]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/leaf.yaml
""")
    ent("flower", """
transform:
  position: [0, 3.6, 0]
  scale: [4.6, 4.6, 4.6]
mesh_renderer:
  mesh: procedural:torus
  material: assets/materials/petal.yaml
script:
  source: logic/sunflower.lua
""")
    ent("flower_disc", """
transform:
  position: [0, 3.6, 0]
  scale: [1.35, 0.25, 1.35]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/disc.yaml
""")
    ent("aim_marker", """
transform:
  position: [0, 0.05, -6]
  scale: [0.5, 0.05, 0.5]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/marker.yaml
  cast_shadows: false
""")
    for i, (x, z) in enumerate(thorns):
        ent(f"thorn_{i+1}", f"""
transform:
  position: [{x}, 0.6, {z}]
  scale: [1.2, 1.2, 1.2]
mesh_renderer:
  mesh: procedural:cone
  material: assets/materials/thorn.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [0.6, 0.6, 0.6]
collision_damage:
  damage: 10
  destroy_on_hit: false
""", ["thorn"])
    for b in bugs:
        bug(*b)
    return "\n".join(out) + "\n"

bugs = []
for wave, count, big in WAVES:
    rad = 21 + 3 * wave
    n = count + big
    for i in range(n):
        a = (i + 0.5 * wave) / n * math.tau
        is_big = i % max(1, n // max(big, 1)) == 0 and big > 0 and sum(1 for b in bugs if b[3] == wave and b[4]) < big
        bugs.append((f"bug_{wave}_{i+1}", rad * math.cos(a), rad * math.sin(a), wave, is_big))
open("scenes/main.yaml", "w").write(scene("Pill Bug Siege", bugs))
# Tests: one bug rolls straight into the bed; one rolls into a thorn and dies;
# a weak bed falls to one bug; two one-bug waves to check the waves advance.
open("scenes/test_bed_hit.yaml", "w").write(scene("test: a bug reaches the bed", [("bug_1_1", 0, 6, 1, False)], first_wave_at=0.1))
open("scenes/test_thorn.yaml", "w").write(scene("test: thorn kills the only bug", [("bug_1_1", 0, 7, 1, False)], thorns=[(0, 4)], first_wave_at=0.1))
open("scenes/test_bed_falls.yaml", "w").write(scene("test: weak bed", [("bug_1_1", 0, 6, 1, True)], bed_hp=4, first_wave_at=0.1))
open("scenes/test_waves.yaml", "w").write(scene("test: waves advance", [("bug_1_1", 0, 7, 1, False), ("bug_2_1", 0, -7, 2, False)], thorns=[(0, 4), (0, -4)], first_wave_at=0.1))
print("wrote 5 scenes;", len(bugs), "bugs,", sum(1 for b in bugs if b[4]), "big")
