#!/usr/bin/env python3
"""Writes the five scenes: title, three rooms and the end. Each room is a
corridor running north (-Z) from the spawn to a door, with three gears to
collect on the way; room 2 adds swinging pendulums. Run from the game folder."""
out = []
def w(line): out.append(line)
def ent(id, comps, tags=None):
    w(f"  - id: {id}")
    if tags: w(f"    tags: [{', '.join(tags)}]")
    w("    components:")
    for line in comps.strip("\n").splitlines(): w("      " + line)
def header(name, ambient="[0.18, 0.15, 0.13]"):
    out.clear()
    w(f'name: "{name}"'); w("settings:"); w(f"  ambient_light: {ambient}"); w("  gravity: [0, -9.81, 0]")
    w("  sky:"); w("    zenith: [0.10, 0.08, 0.06]"); w("    horizon: [0.35, 0.25, 0.18]"); w("    ground: [0.08, 0.06, 0.05]"); w("    intensity: 0.5")
    w(""); w("entities:")
def box(id, pos, size, mat, collider=True):
    c = f"transform:\n  position: [{pos[0]}, {pos[1]}, {pos[2]}]\n  scale: [{size[0]}, {size[1]}, {size[2]}]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/{mat}.yaml"
    if collider: c += f"\nrigid_body:\n  body_type: static\ncollider:\n  shape: box\n  half_extents: [{size[0]/2}, {size[1]/2}, {size[2]/2}]"
    ent(id, c)
def save(path): open(path, "w").write("\n".join(out) + "\n"); print("wrote", path)

def card(name, script, path, cam=(0, 4, 10)):
    header(name, "[0.25, 0.2, 0.16]")
    ent("director", f"transform:\n  position: [0, 0, 0]\nscript:\n  source: logic/{script}.lua")
    ent("main_camera", f"transform:\n  position: [{cam[0]}, {cam[1]}, {cam[2]}]\n  rotation: [-12, 0, 0]\ncamera:\n  fov: 55\n  near: 0.1\n  far: 200\n  role: main")
    ent("lamp", "transform:\n  position: [2, 6, 4]\npoint_light:\n  color: [1.0, 0.8, 0.55]\n  intensity: 40\n  range: 30")
    box("floor", (0, -0.25, 0), (30, 0.5, 30), "wood", False)
    ent("clock_face", "transform:\n  position: [0, 3.2, -2]\n  rotation: [90, 0, 0]\n  scale: [5, 0.3, 5]\nmesh_renderer:\n  mesh: procedural:cylinder\n  material: assets/materials/brass.yaml")
    for i in range(12):
        import math
        a = i / 12 * math.tau
        ent(f"tick_{i}", f"transform:\n  position: [{2.1*math.sin(a):.2f}, {3.2 + 2.1*math.cos(a):.2f}, -1.75]\n  scale: [0.18, 0.18, 0.1]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/iron.yaml")
    ent("hand_hour", "transform:\n  position: [0, 3.2, -1.7]\n  scale: [0.16, 1.2, 0.08]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/iron.yaml\nscript:\n  source: logic/hand.lua", ["hand_1"])
    ent("hand_minute", "transform:\n  position: [0, 3.2, -1.68]\n  scale: [0.1, 1.8, 0.06]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/iron.yaml\nscript:\n  source: logic/hand.lua", ["hand_12"])
    save(path)

def room(n, pendulums=0, length=30, gear_xs=None, path=None):
    header(f"Room {n}")
    ent("room", "transform:\n  position: [0, 0, 0]\nscript:\n  source: logic/room.lua", [f"room_{n}", "rooms_3"])
    ent("player", """transform:
  position: [0, 1.0, 0]
  scale: [0.8, 1.8, 0.8]
mesh_renderer:
  mesh: procedural:cone
  material: assets/materials/coat.yaml
camera:
  fov: 70
  near: 0.1
  far: 200
  role: main
  mode: third_person
  distance: 6.0
  height_offset: 2.4
  pitch_limits: [-40, 40]
character_controller:
  move_speed: 5.0
  sprint_multiplier: 1.6
  jump_impulse: 7.0
  height: 1.8
  radius: 0.35""", ["player"])
    box("floor", (0, -0.25, -length / 2 + 2), (8, 0.5, length + 6), "wood")
    box("wall_l", (-4.2, 2, -length / 2 + 2), (0.4, 4, length + 6), "brick")
    box("wall_r", (4.2, 2, -length / 2 + 2), (0.4, 4, length + 6), "brick")
    box("wall_back", (0, 2, 5.2), (8.8, 4, 0.4), "brick")
    for i in range(4):
        ent(f"lamp_{i}", f"transform:\n  position: [{-2.5 if i % 2 else 2.5}, 3.2, {-i * length / 3.5}]\npoint_light:\n  color: [1.0, 0.75, 0.45]\n  intensity: 18\n  range: 12")
    # Three gears on the way, slightly to alternate sides.
    for g in range(3):
        z = -(g + 1) * length / 4.2
        x = (-1.2, 1.2, 0.0)[g] if n != 1 else 0.0
        if gear_xs: x = gear_xs[g]
        ent(f"gear_{g+1}", f"""transform:
  position: [{x}, 1.0, {z:.1f}]
  rotation: [90, 0, 0]
  scale: [2.4, 2.4, 2.4]
mesh_renderer:
  mesh: procedural:torus
  material: assets/materials/brass.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [0.6, 0.9, 0.6]
  is_trigger: true
script:
  source: logic/gear.lua""", ["gear"])
    for p in range(pendulums):
        z = -(p + 0.65) * length / (pendulums + 0.6)
        ent(f"pendulum_{p+1}", f"""transform:
  position: [0, 1.2, {z:.1f}]
  scale: [0.9, 0.9, 0.9]
mesh_renderer:
  mesh: procedural:sphere
  material: assets/materials/iron.yaml
script:
  source: logic/pendulum.lua""", ["pendulum", f"phase_{p * 37 % 100}"])
        ent(f"rod_{p+1}", f"transform:\n  position: [0, 2.6, {z:.1f}]\n  scale: [0.08, 2.8, 0.08]\nmesh_renderer:\n  mesh: procedural:cube\n  material: assets/materials/iron.yaml")
    door_z = -length
    ent("door", f"""transform:
  position: [0, 1.6, {door_z}]
  scale: [2.6, 3.2, 0.3]
mesh_renderer:
  mesh: procedural:cube
  material: assets/materials/door.yaml
rigid_body:
  body_type: static
collider:
  shape: box
  half_extents: [1.5, 1.6, 0.9]
  is_trigger: true
point_light:
  color: [1.0, 0.3, 0.2]
  intensity: 6
  range: 6
script:
  source: logic/door.lua""", ["door"])
    box("wall_front", (0, 2, door_z - 0.6), (8.8, 4, 0.4), "brick")
    save(path or f"scenes/room_{n}.yaml")

card("The Clockmaker's Rooms", "title", "scenes/title.yaml")
room(1)
room(2, pendulums=3)
room(3, pendulums=1, length=36)
# Test rooms: gears out of the way (the door stays locked), and a last room
# with the gears on a clear path to the door (to reach the end card).
room(1, gear_xs=(3.0, 3.0, 3.0), path="scenes/test_locked.yaml")
room(3, length=36, gear_xs=(0.0, 0.0, 0.0), path="scenes/test_last_room.yaml")
card("The Clockmaker's Rooms: done", "ending", "scenes/end.yaml")
