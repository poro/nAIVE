#!/usr/bin/env python3
"""Writes scenes/main.yaml: a ledge over a pit with 24 stone blocks stacked in
three towers, and a test scene. Run from the game folder."""
out = []
def w(l): out.append(l)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)
def scene(name, towers):
    out.clear()
    w(f'name: "{name}"'); w("settings:"); w("  ambient_light: [0.25, 0.23, 0.22]"); w("  gravity: [0, -9.81, 0]")
    w("  sky:"); w("    zenith: [0.30, 0.50, 0.85]"); w("    horizon: [0.90, 0.80, 0.70]"); w("    ground: [0.30, 0.25, 0.20]"); w("    intensity: 1.0")
    w(""); w("entities:")
    ent("blaster", "transform:\n  position: [0, 0, 0]\nscript:\n  source: logic/blast.lua")
    ent("main_camera", "transform:\n  position: [0, 9, 17]\n  rotation: [-24, 0, 0]\ncamera:\n  fov: 55\n  near: 0.1\n  far: 200\n  role: main")
    ent("sun", "transform:\n  position: [0, 0, 0]\ndirectional_light:\n  direction: [-0.4, -1.0, -0.6]\n  color: [1.0, 0.95, 0.85]\n  intensity: 2.4\n  shadow_extent: 20")
    ent("ledge", "transform:\n  position: [0, -0.5, 0]\n  scale: [14, 1, 7]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/ledge.yaml\nrigid_body:\n  body_type: static\ncollider:\n  shape: box\n  half_extents: [7, 0.5, 3.5]\n  friction: 0.8")
    ent("pit_floor", "transform:\n  position: [0, -8, 0]\n  scale: [60, 1, 60]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/pit.yaml\nrigid_body:\n  body_type: static\ncollider:\n  shape: box\n  half_extents: [30, 0.5, 30]")
    ent("cliff", "transform:\n  position: [0, -4, -6]\n  scale: [30, 8, 5]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/ledge.yaml")
    ent("marker", "transform:\n  position: [0, 0.05, 2.0]\n  scale: [0.9, 0.08, 0.9]\nmesh_renderer:\n  mesh: procedural:cylinder\n  material: assets/materials/charge.yaml\n  cast_shadows: false")
    k = 0
    for tx in towers:
        for level in range(4):
            for b in range(2):
                k += 1
                ent(f"block_{k}", f"""transform:
  position: [{tx + (b - 0.5) * 1.05:.2f}, {0.5 + level * 1.01:.2f}, 0]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/stone_{1 + k % 3}.yaml
rigid_body:
  body_type: dynamic
  mass: 2.0
collider:
  shape: box
  half_extents: [0.5, 0.5, 0.5]
  friction: 0.7
  restitution: 0.05""", ["block"])
    return "\n".join(out) + "\n"
open("scenes/main.yaml", "w").write(scene("Quarry Blast", [-4.0, 0.0, 4.0]))
open("scenes/test_one_tower.yaml", "w").write(scene("test: one tower", [0.0]))
print("ok")
