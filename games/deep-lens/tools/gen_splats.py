#!/usr/bin/env python3
"""Generates the game's Gaussian splat clouds as 3DGS-style PLY files:
three jellyfish species and the marine snow. Opacity is stored as a logit and
scale as a log, as trainers store them. Deterministic (fixed seeds).
Run from the game folder: python3 tools/gen_splats.py"""
import math, random, struct

SH0 = 0.28209479
def dc(c):  # linear colour -> SH DC coefficient
    return (c - 0.5) / SH0
def logit(p):
    p = min(max(p, 1e-4), 1 - 1e-4)
    return math.log(p / (1 - p))

def write(path, pts):
    """pts: list of (x, y, z, (r, g, b), opacity, size)."""
    props = ["x", "y", "z", "f_dc_0", "f_dc_1", "f_dc_2", "opacity",
             "scale_0", "scale_1", "scale_2", "rot_0", "rot_1", "rot_2", "rot_3"]
    head = "ply\nformat binary_little_endian 1.0\n" + f"element vertex {len(pts)}\n"
    head += "".join(f"property float {p}\n" for p in props) + "end_header\n"
    with open(path, "wb") as f:
        f.write(head.encode())
        for x, y, z, (r, g, b), a, s in pts:
            ls = math.log(s)
            f.write(struct.pack("<14f", x, y, z, dc(r), dc(g), dc(b), logit(a), ls, ls, ls, 1, 0, 0, 0))
    print(f"wrote {path}: {len(pts)} splats")

def mix(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))

def lantern(rng):
    """A bell jelly: a glowing dome with a brighter rim and eight trailing tentacles."""
    pts = []
    for _ in range(2200):
        u = rng.random(); v = rng.random() * math.tau
        th = math.acos(1 - u)          # upper hemisphere
        r = 1.15 + rng.gauss(0, 0.04)
        x, y, z = r * math.sin(th) * math.cos(v), r * math.cos(th) * 0.85, r * math.sin(th) * math.sin(v)
        rim = th / (math.pi / 2)
        col = mix((0.35, 0.85, 1.0), (0.85, 0.45, 1.0), rim)
        pts.append((x, y, z, col, 0.22 + 0.5 * rim ** 3, 0.05 + 0.03 * rng.random()))
    for i in range(10):                # inner glow
        for _ in range(60):
            pts.append((rng.gauss(0, 0.25), 0.3 + rng.gauss(0, 0.2), rng.gauss(0, 0.25), (1.0, 0.9, 1.0), 0.35, 0.09))
    for k in range(8):
        a = k / 8 * math.tau
        length = 2.2 + rng.random() * 1.2
        for j in range(90):
            t = j / 89
            x = math.cos(a) * (1.0 - 0.3 * t) + 0.15 * math.sin(t * 9 + k)
            z = math.sin(a) * (1.0 - 0.3 * t) + 0.15 * math.cos(t * 7 + k)
            y = -t * length
            pts.append((x, y, z, mix((0.95, 0.5, 0.95), (0.4, 0.3, 1.0), t), 0.75 * (1 - t) + 0.1, 0.035))
    return pts

def comb(rng):
    """A comb jelly: a clear egg with eight rainbow comb rows."""
    pts = []
    rainbow = [(1, .2, .3), (1, .6, .1), (1, 1, .2), (.3, 1, .4), (.2, .8, 1), (.3, .4, 1), (.7, .3, 1), (1, .3, .8)]
    for _ in range(1500):
        u = rng.uniform(-1, 1); v = rng.random() * math.tau
        r = math.sqrt(1 - u * u)
        pts.append((0.75 * r * math.cos(v), 1.25 * u, 0.75 * r * math.sin(v), (0.75, 0.9, 1.0), 0.12, 0.06))
    for k in range(8):
        v = k / 8 * math.tau
        for j in range(70):
            u = -0.9 + 1.8 * j / 69
            r = math.sqrt(1 - u * u) * 1.03
            col = rainbow[(k + j // 9) % 8]
            pts.append((0.75 * r * math.cos(v), 1.25 * u, 0.75 * r * math.sin(v), col, 0.85, 0.045))
    return pts

def siphon(rng):
    """A siphon chain: a long golden chain of glowing beads."""
    pts = []
    for b in range(14):
        t = b / 13
        cx, cy, cz = (t - 0.5) * 7.0, 0.5 * math.sin(t * math.pi * 2.2), 0.4 * math.cos(t * math.pi * 1.7)
        rad = 0.32 if b % 3 == 0 else 0.22
        for _ in range(140):
            u = rng.uniform(-1, 1); v = rng.random() * math.tau
            r = math.sqrt(1 - u * u)
            col = (1.0, 0.75, 0.25) if b % 3 == 0 else (1.0, 0.9, 0.55)
            pts.append((cx + rad * r * math.cos(v), cy + rad * u, cz + rad * r * math.sin(v), col, 0.7, 0.05))
        if b < 13:
            for j in range(20):
                s = j / 20
                pts.append((cx + 7.0 / 13 * s, cy, cz, (1.0, 0.85, 0.5), 0.5, 0.025))
    return pts

def snow(rng):
    """Marine snow: faint specks through the whole dive site."""
    return [(rng.uniform(-35, 35), rng.uniform(0.5, 22), rng.uniform(-35, 35),
             (0.7, 0.8, 0.95), 0.15 + 0.25 * rng.random(), 0.012 + 0.018 * rng.random()) for _ in range(4000)]

write("assets/splats/lantern_jelly.ply", lantern(random.Random(1)))
write("assets/splats/comb_jelly.ply", comb(random.Random(2)))
write("assets/splats/siphon_chain.ply", siphon(random.Random(3)))
write("assets/splats/marine_snow.ply", snow(random.Random(4)))
