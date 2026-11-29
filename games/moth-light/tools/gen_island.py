#!/usr/bin/env python3
"""Writes scenes/main.yaml (the island, the lighthouse and the moth swarm)
and the test scenes. Run from the game folder: python3 tools/gen_island.py"""
import math
out = []
def w(line): out.append(line)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)

def scene(name, lamp_hp=100, first_wave=40):
    out.clear()
    w(f'name: "{name}"')
    w("settings:")
    w("  ambient_light: [0.05, 0.06, 0.10]")
    w("  gravity: [0, -9.81, 0]")
    w("  sky:")
    w("    zenith: [0.01, 0.015, 0.05]")
    w("    horizon: [0.06, 0.08, 0.16]")
    w("    ground: [0.01, 0.01, 0.02]")
    w("    intensity: 0.6")
    w("")
    w("entities:")
    ent("keeper", f"""
transform:
  position: [0, 0, 0]
script:
  source: logic/keeper.lua
""", [f"first_wave_{first_wave}"])
    ent("main_camera", """
transform:
  position: [0, 40, 31]
  rotation: [-53, 0, 0]
camera:
  fov: 55
  near: 0.1
  far: 300
  role: main
""")
    ent("moon", """
transform:
  position: [0, 0, 0]
directional_light:
  direction: [0.5, -0.8, -0.4]
  color: [0.55, 0.65, 1.0]
  intensity: 0.5
  shadow_extent: 40
""")
    ent("sea", """
transform:
  position: [0, -0.1, 0]
  scale: [220, 0.2, 220]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/sea.yaml
""")
    ent("island", """
transform:
  position: [0, 0.3, 0]
  scale: [14, 0.6, 14]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/rock.yaml
""")
    for i in range(9):
        a = i / 9 * math.tau + 0.3
        r = 8.5 + (i % 3) * 3.5
        ent(f"rock_{i+1}", f"""
transform:
  position: [{r*math.cos(a):.2f}, 0.4, {r*math.sin(a):.2f}]
  scale: [{1.6 + (i%2)*1.2}, {0.9 + (i%3)*0.4}, {1.4 + (i%2)}]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/rock.yaml
""")
    # The tower is a static collider crossing the moths' plane, so their flow
    # field goes around it and they gather at its foot.
    ent("tower", """
transform:
  position: [0, 5.5, 0]
  scale: [2.6, 10, 2.6]
mesh_renderer:
  mesh: procedural:cylinder
  material: assets/materials/tower.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [1.2, 5.0, 1.2]
""")
    ent("lamp", f"""
transform:
  position: [0, 11.2, 0]
  scale: [1.6, 1.6, 1.6]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/lamp.yaml
  cast_shadows: false
point_light:
  color: [1.0, 0.85, 0.55]
  intensity: 120
  range: 40
health:
  max: {lamp_hp}
script:
  source: logic/lamp.lua
""")
    ent("beam", """
transform:
  position: [0, 1.4, -17]
  scale: [0.7, 0.35, 30]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/beam.yaml
  cast_shadows: false
point_light:
  color: [1.0, 0.9, 0.6]
  intensity: 0
  range: 18
""")
    ent("aim_marker", """
transform:
  position: [0, 1.3, -8]
  scale: [0.6, 0.6, 0.6]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/beam.yaml
  cast_shadows: false
""")
    ent("moths", """
transform:
  position: [0, 1.4, 0]
gpu_swarm:
  count: 12000
  initial: 0
  mesh: procedural:cube
  material: assets/materials/moth.yaml
  scale: 0.38
  speed: 8.0
  acceleration: 5.0
  spacing: 0.55
  separation: 2.5
  arrive_radius: 2.0
  field_size: 128
  target_entity: lamp
  health: 2
  attack_damage: 0.05
  attack_range: 2.4
  attack_interval: 1.0
  seed: 11
""")
    return "\n".join(out) + "\n"

open("scenes/main.yaml", "w").write(scene("Lamp Against the Moths"))
open("scenes/test_weak_lamp.yaml", "w").write(scene("test: weak lamp", lamp_hp=1, first_wave=1))
open("scenes/test_quick.yaml", "w").write(scene("test: quick start", first_wave=1))
print("wrote 3 scenes")
