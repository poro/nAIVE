#!/usr/bin/env python3
"""Writes scenes/main.yaml (the dive site) and the test scenes.
Run from the game folder: python3 tools/gen_site.py"""
import math, random
out = []
def w(line): out.append(line)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)

SPECIES = {  # splat file, rarity (points for a perfect shot)
    "lantern": ("assets/splats/lantern_jelly.ply", 20),
    "comb": ("assets/splats/comb_jelly.ply", 35),
    "siphon": ("assets/splats/siphon_chain.ply", 60),
}
rng = random.Random(7)
JELLIES = []
for i in range(6):
    a = i / 6 * math.tau + 0.4
    JELLIES.append(("lantern", 14 * math.cos(a), 6 + rng.uniform(0, 7), 14 * math.sin(a)))
for i in range(4):
    a = i / 4 * math.tau + 1.1
    JELLIES.append(("comb", 22 * math.cos(a), 4 + rng.uniform(0, 9), 22 * math.sin(a)))
JELLIES.append(("siphon", 0, 15, -26))
JELLIES.append(("siphon", -27, 9, 8))

def scene(name, camera=(0, 8, 30), yaw=0, pitch=-8, jellies=JELLIES, film=8, oxygen=180, drift=1):
    out.clear()
    w(f'name: "{name}"')
    w("settings:")
    w("  ambient_light: [0.02, 0.04, 0.07]")
    w("  gravity: [0, -9.81, 0]")
    w("  fog:")
    w("    enabled: true")
    w("    color: [0.0, 0.03, 0.06]")
    w("    density: 0.025")
    w("  sky:")
    w("    zenith: [0.0, 0.05, 0.10]")
    w("    horizon: [0.0, 0.02, 0.05]")
    w("    ground: [0.0, 0.0, 0.01]")
    w("    intensity: 0.4")
    w("")
    w("entities:")
    ent("diver", f"""
transform:
  position: [{camera[0]}, {camera[1]}, {camera[2]}]
  rotation: [{pitch}, {yaw}, 0]
camera:
  fov: 60
  near: 0.1
  far: 200
  role: main
point_light:
  color: [0.6, 0.8, 1.0]
  intensity: 12
  range: 14
script:
  source: logic/diver.lua
""", [f"film_{film}", f"oxygen_{oxygen}"])
    ent("seafloor", """
transform:
  position: [0, -0.5, 0]
  scale: [120, 1, 120]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/sand.yaml
""")
    for i in range(14):
        a = i / 14 * math.tau
        r = 10 + (i * 7) % 25
        ent(f"rock_{i+1}", f"""
transform:
  position: [{r*math.cos(a):.1f}, 0.3, {r*math.sin(a):.1f}]
  scale: [{2 + i % 3}, {1.2 + (i % 4) * 0.8}, {2 + (i * 5) % 3}]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/rock.yaml
""")
    ent("marine_snow", """
transform:
  position: [0, 0, 0]
gaussian_splat:
  source: assets/splats/marine_snow.ply
script:
  source: logic/snow.lua
""")
    for i, (kind, x, y, z) in enumerate(jellies):
        src, rarity = SPECIES[kind]
        ent(f"jelly_{i+1}", f"""
transform:
  position: [{x:.2f}, {y:.2f}, {z:.2f}]
gaussian_splat:
  source: {src}
script:
  source: logic/jelly.lua
""", ["jelly", kind, f"rarity_{rarity}", f"drift_{drift}"])
    return "\n".join(out) + "\n"

open("scenes/main.yaml", "w").write(scene("Deep Lens"))
# A lantern jelly 7 m straight ahead of the camera, not drifting.
open("scenes/test_portrait.yaml", "w").write(scene("test: a lantern in frame", camera=(0, 8, 7), pitch=0, jellies=[("lantern", 0, 8, 0)], drift=0))
# The same jelly behind the camera.
open("scenes/test_empty.yaml", "w").write(scene("test: nothing in frame", camera=(0, 8, 7), yaw=180, pitch=0, jellies=[("lantern", 0, 8, 0)], drift=0))
# A siphon chain in frame for a whole roll.
open("scenes/test_rare.yaml", "w").write(scene("test: a siphon chain in frame", camera=(0, 8, 8), pitch=0, jellies=[("siphon", 0, 8, 0)], drift=0))
open("scenes/test_air.yaml", "w").write(scene("test: short oxygen", oxygen=3))
print("wrote 5 scenes")
