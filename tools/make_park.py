#!/usr/bin/env python3
"""Builds the town park: the one addition to the original map.

The original leaves the big lawn opposite the player's house empty. This lays
out gravel paths, a pond, benches, picket fences and trees on it. Trees and
bushes are cut out of the original map pieces, and every texture is one of the
original's, so the park looks like the rest of town.

Writes assets/models/park_*.mod and assets/collisions/park.png. The park is
placed by its rows in room399.tsv, world_defs.tsv and collisions.tsv. Run it
from the project directory: python3 tools/make_park.py
"""
import math
import random

from PIL import Image, ImageDraw

MODELS = "assets/models/"
ORIGINAL_SCALE = 580.0
# From the middle of the park, in room pixels: +x east, +y south.
WEST, EAST, NORTH, SOUTH = -380.0, 384.0, -400.0, 412.0
PATH = 30.0
POND = 62.0
PLAZA = 118.0
# One pixel of a collision mask is 4.5 room pixels wide.
MASK_SIZE, MASK_CELL = 256, 4.5


def load(name):
    """Triangles of a map piece; each corner is x, y, z, u, v."""
    triangles, corners = [], []
    with open(f"{MODELS}{name}.mod") as file:
        for line in file.read().splitlines()[3:]:
            kind, *numbers = line.split() or ["1"]
            numbers = [float(number) for number in numbers]
            if kind == "8":
                position = [number * ORIGINAL_SCALE for number in numbers[:3]]
                corners.append((*position, *numbers[6:8]))
            if len(corners) == 3:
                triangles.append(corners)
                corners = []
    return triangles


def pieces(triangles):
    """Groups triangles that share a corner."""
    parent = {}

    def find(key):
        parent.setdefault(key, key)
        while parent[key] != key:
            key = parent[key]
        return key

    keys = [[tuple(round(c, 2) for c in corner[:3]) for corner in t] for t in triangles]
    for a, b, c in keys:
        parent[find(b)] = find(a)
        parent[find(c)] = find(a)
    groups = {}
    for triangle, key in zip(triangles, keys):
        groups.setdefault(find(key[0]), []).append(triangle)
    return list(groups.values())


def middle(triangles):
    corners = [corner for triangle in triangles for corner in triangle]
    return [sum(corner[axis] for corner in corners) / len(corners) for axis in range(3)]


def trees(name, reach):
    """Whole trees: each trunk with the leaves around it, standing on (0, 0)."""
    groups = pieces(load(name))
    trunks = [group for group in groups if len(group) >= 10]
    found = []
    for trunk in trunks:
        x, y, _ = middle([t for t in trunk])
        others = [middle(other)[:2] for other in trunks if other is not trunk]
        # A tree that grows into its neighbour cannot be told apart.
        if any(math.hypot(x - a, y - b) < reach * 1.7 for a, b in others):
            continue
        members = list(trunk)
        for group in groups:
            a, b, _ = middle(group)
            if len(group) < 10 and math.hypot(x - a, y - b) < reach:
                members += group
        if len(members) - len(trunk) < 4:
            continue
        found.append([[(c[0] - x, c[1] - y, *c[2:]) for c in t] for t in members])
    return found


def bushes(name):
    """Bushes: a few crossed pictures each."""
    groups = [group for group in pieces(load(name)) if len(group) == 2]
    found = []
    for group in groups:
        x, y, _ = middle(group)
        crossing = [g for g in groups if math.dist(middle(g)[:2], (x, y)) < 25.0]
        if 2 <= len(crossing) <= 4 and crossing[0] is group:
            members = [t for g in crossing for t in g]
            found.append([[(c[0] - x, c[1] - y, *c[2:]) for c in t] for t in members])
    return found


def placed(triangles, x, y, scale, turn):
    sin, cos = math.sin(turn), math.cos(turn)
    return [
        [
            (x + (a * cos - b * sin) * scale, y + (a * sin + b * cos) * scale, c * scale, u, v)
            for a, b, c, u, v in triangle
        ]
        for triangle in triangles
    ]


def quad(a, b, c, d, uv):
    """A rectangle; uv is the picture's left, top, right and bottom."""
    left, top, right, bottom = uv
    corners = [(*a, left, top), (*b, right, top), (*c, right, bottom), (*d, left, bottom)]
    return [[corners[0], corners[1], corners[2]], [corners[0], corners[2], corners[3]]]


def box(x, y, size, z, height, uv):
    """A box on the ground or above it, without a bottom."""
    w, d = size[0] / 2, size[1] / 2
    ring = [(x - w, y - d), (x + w, y - d), (x + w, y + d), (x - w, y + d)]
    top = z + height
    faces = quad(*[(*corner, top) for corner in ring], uv)
    for start, end in zip(ring, ring[1:] + ring[:1]):
        faces += quad((*start, top), (*end, top), (*end, z), (*start, z), uv)
    return faces


def ground(x0, y0, x1, y1, uv, tile):
    """Flat ground, cut into tiles because its picture is part of a sheet."""
    faces = []
    left, top, right, bottom = uv
    y = y0
    while y < y1 - 0.01:
        down = min(tile, y1 - y)
        x = x0
        while x < x1 - 0.01:
            along = min(tile, x1 - x)
            part = (left, top, left + (right - left) * along / tile, top + (bottom - top) * down / tile)
            corners = [(x, y), (x + along, y), (x + along, y + down), (x, y + down)]
            faces += quad(*[(*corner, 0.0) for corner in corners], part)
            x += along
        y += down
    return faces


def ring_points(radius, count):
    return [
        (radius * math.cos(2 * math.pi * (i + 0.5) / count), radius * math.sin(2 * math.pi * (i + 0.5) / count))
        for i in range(count)
    ]


def normal(a, b, c):
    u = [b[i] - a[i] for i in range(3)]
    v = [c[i] - a[i] for i in range(3)]
    n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    length = math.hypot(*n) or 1.0
    n = [part / length for part in n]
    # Ground and tops face up, whichever way round their corners are.
    return [-part for part in n] if n[2] < -0.5 else n


def save(name, triangles):
    lines = ["100", str(len(triangles) * 3 + 2), "0 4.0000" + " 0.0000" * 9]
    for triangle in triangles:
        face = normal(*triangle)
        for x, y, z, u, v in triangle:
            numbers = [x, y, z, *face, u, v, 0.0, 0.0]
            lines.append("8 " + " ".join(f"{number:.4f}" for number in numbers))
    lines.append("1" + " 0.0000" * 10)
    with open(f"{MODELS}{name}.mod", "w") as file:
        file.write("\n".join(lines) + "\n")
    print(name, len(triangles), "triangles")


def main():
    chance = random.Random(3)
    mask = Image.new("RGB", (MASK_SIZE, MASK_SIZE), (0, 255, 0))
    draw = ImageDraw.Draw(mask)

    def solid(x0, y0, x1, y1, shape=draw.rectangle):
        corners = [value / MASK_CELL + MASK_SIZE / 2 for value in (x0, y0, x1, y1)]
        shape([math.floor(corners[0]), math.floor(corners[1]), math.ceil(corners[2]) - 1, math.ceil(corners[3]) - 1], fill=(0, 0, 0))

    # Paths, drawn over the lawn like the original's own patches of ground.
    gravel = (0.01, 0.51, 0.24, 0.74)
    paths = ground(WEST, -PATH, EAST + 22, PATH, gravel, 60.0)
    paths += ground(-PATH, NORTH, PATH, -PATH, gravel, 60.0)
    paths += ground(-PATH, PATH, PATH, SOUTH + 14, gravel, 60.0)
    paths += ground(-PLAZA, -PLAZA, PLAZA, PLAZA, gravel, 59.0)
    # The rim of the pond, with rocks on its sides.
    rock = (0.52, 0.45, 0.72, 0.6)
    outer, inner = ring_points(POND, 12), ring_points(POND - 9, 12)
    for i in range(12):
        j = (i + 1) % 12
        paths += quad((*outer[i], 9.0), (*outer[j], 9.0), (*outer[j], 0.0), (*outer[i], 0.0), rock)
        paths += quad((*inner[i], 9.0), (*inner[j], 9.0), (*inner[j], 0.0), (*inner[i], 0.0), rock)
        paths += quad((*outer[i], 9.0), (*outer[j], 9.0), (*inner[j], 9.0), (*inner[i], 9.0), rock)
    save("park_paths", paths)
    solid(-POND, -POND, POND, POND, draw.ellipse)

    water = []
    for i in range(12):
        j = (i + 1) % 12
        fan = [(0.0, 0.0), inner[i], inner[j]]
        water.append([(x, y, 5.0, 0.5 + x / 120, 0.5 + y / 120) for x, y in fan])
    save("park_water", water)

    # Benches look at the pond.
    wood, benches = (0.63, 0.5, 0.74, 0.97), []
    for side in (-1, 1):
        for along in (-76, 76):
            benches += box(along, side * 100, (44, 13), 8, 2, wood)
            benches += box(along, side * 107, (44, 2), 11, 10, wood)
            for leg in (-17, 17):
                benches += box(along + leg, side * 101, (3, 11), 0, 8, wood)
                benches += box(along + leg, side * 107, (3, 2), 0, 21, wood)
            solid(along - 22, side * 100.5 - 7.5, along + 22, side * 100.5 + 7.5)

    # White picket fences along the streets, open where the paths begin.
    fence, pickets = (0.0, 0.645, 1.0, 0.88), []
    gap, piece = 56.0, 64.0
    for start, end in ((WEST, -gap), (gap, EAST)):
        count = round((end - start) / piece)
        for i in range(count):
            a, b = (start + (end - start) * k / count for k in (i, i + 1))
            pickets += quad((a, SOUTH, 15), (b, SOUTH, 15), (b, SOUTH, 0), (a, SOUTH, 0), fence)
        solid(start, SOUTH - 2, end, SOUTH + 2)
    for start, end in ((NORTH, -gap), (gap, SOUTH)):
        count = round((end - start) / piece)
        for i in range(count):
            a, b = (start + (end - start) * k / count for k in (i, i + 1))
            pickets += quad((EAST, a, 15), (EAST, b, 15), (EAST, b, 0), (EAST, a, 0), fence)
        solid(EAST - 2, start, EAST + 2, end)
    save("park_fence", pickets)

    broad, spruce, shrubs = trees("map16trees", 70.0), trees("map21trees", 90.0), bushes("map06plants")
    print("found", len(broad), "broad trees,", len(spruce), "spruces,", len(shrubs), "bushes")
    leaves, needles, green = [], [], []
    for x, y in [(-290, -120), (-165, -285), (-170, 200), (150, -190), (280, -300),
                 (285, -95), (190, 285), (310, 130), (-75, 340), (-90, -370)]:
        leaves += placed(chance.choice(broad), x, y, chance.uniform(0.62, 0.8), chance.uniform(0, 6.28))
        solid(x - 7, y - 7, x + 7, y + 7)
    for x, y in [(-310, -290), (-290, 190), (95, -330), (300, 320), (-240, 340)]:
        needles += placed(chance.choice(spruce), x, y, chance.uniform(0.5, 0.65), chance.uniform(0, 6.28))
        solid(x - 7, y - 7, x + 7, y + 7)
    for x, y in [(-135, -60), (-135, 60), (140, -60), (140, 60), (-60, -140), (60, -140),
                 (-60, 145), (60, 145), (-250, 60), (250, -190), (350, 60), (350, -60),
                 (-210, -190), (110, 375), (-350, 70), (-350, -60)]:
        green += placed(chance.choice(shrubs), x, y, chance.uniform(0.45, 0.6), chance.uniform(0, 6.28))
    save("park_trees", leaves + benches)
    save("park_spruces", needles)
    save("park_plants", green)
    mask.save("assets/collisions/park.png")


main()
