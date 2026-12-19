"""What Game Maker's `d3d_draw_*` functions draw, as plain triangles.

A shape is a list of triangles, each with three corners (x, y, z, u, v).
"""
from math import cos, pi, radians, sin


def fan(corners):
    return [(corners[0], corners[i], corners[i + 1]) for i in range(1, len(corners) - 1)]


def strip(corners):
    return [tuple(corners[i:i + 3]) for i in range(len(corners) - 2)]


def circle(steps):
    steps = max(3, min(int(steps), 128))
    return steps, [(cos(2 * pi * i / steps), sin(2 * pi * i / steps)) for i in range(steps + 1)]


def wall(x1, y1, z1, x2, y2, z2, h=1, v=1):
    return fan([(x1, y1, z1, 0, 0), (x2, y2, z1, h, 0), (x2, y2, z2, h, v), (x1, y1, z2, 0, v)])


def floor(x1, y1, z1, x2, y2, z2, h=1, v=1):
    # The height runs from the western edge to the eastern one.
    return fan([(x1, y1, z1, 0, 0), (x2, y1, z2, h, 0), (x2, y2, z2, h, v), (x1, y2, z1, 0, v)])


def block(x1, y1, z1, x2, y2, z2, h=1, v=1):
    sides = [(x1, y2, x2, y2), (x2, y2, x2, y1), (x2, y1, x1, y1), (x1, y1, x1, y2)]
    return (floor(x1, y1, z1, x2, y2, z1, h, v) + floor(x1, y1, z2, x2, y2, z2, h, v)
            + [triangle for a, b, c, d in sides for triangle in wall(a, b, z1, c, d, z2, h, v)])


def cylinder(x1, y1, z1, x2, y2, z2, h=1, v=1, closed=True, steps=24):
    steps, ring = circle(steps)
    x, y, rx, ry = (x1 + x2) / 2, (y1 + y2) / 2, (x2 - x1) / 2, (y2 - y1) / 2
    rim = [(x + rx * c, y + ry * s) for c, s in ring]
    side = [corner for i, at in enumerate(rim)
            for corner in ((*at, z2, h * i / steps, v), (*at, z1, h * i / steps, 0))]
    shape = strip(side)
    if closed:
        for z, edge in ((z2, v), (z1, 0)):
            shape += fan([(x, y, z, 0, edge)] + [(*at, z, 0, edge) for at in rim])
    return shape


def cone(x1, y1, z1, x2, y2, z2, h=1, v=1, closed=True, steps=24):
    steps, ring = circle(steps)
    x, y, rx, ry = (x1 + x2) / 2, (y1 + y2) / 2, (x2 - x1) / 2, (y2 - y1) / 2
    rim = [(x + rx * c, y + ry * s) for c, s in ring]
    side = [corner for i, at in enumerate(rim)
            for corner in ((x, y, z2, h * i / steps, v), (*at, z1, h * i / steps, 0))]
    shape = strip(side)
    if closed:
        shape += fan([(x, y, z1, 0, 0)] + [(*at, z1, 0, 0) for at in rim])
    return shape


def ellipsoid(x1, y1, z1, x2, y2, z2, h=1, v=1, steps=24):
    steps, ring = circle(steps)
    x, y, z = (x1 + x2) / 2, (y1 + y2) / 2, (z1 + z2) / 2
    rx, ry, rz = (x2 - x1) / 2, (y2 - y1) / 2, (z2 - z1) / 2
    rows = (steps + 1) // 2
    shape = []
    for row in range(rows):
        band = []
        for i, (c, s) in enumerate(ring):
            for at in (row, row + 1):
                turn = 2 * pi * at / steps
                band.append((x + rx * c * sin(turn), y + ry * s * sin(turn), z + rz * cos(turn),
                             h * i / steps, v * at / rows))
        shape += strip(band)
    return shape


def model(path):
    """A saved model. Every kind of line that the game's own files contain."""
    shape, corners, kind = [], [], 4
    for line in path.read_text().splitlines()[2:]:
        numbers = [float(number) for number in line.split()]
        if not numbers:
            continue
        command, values = int(numbers[0]), numbers[1:]
        if command == 0:
            kind, corners = int(values[0]), []
        elif command == 1:
            if kind == 4:
                shape += [tuple(corners[i:i + 3]) for i in range(0, len(corners) - 2, 3)]
            else:
                shape += {5: strip, 6: fan}[kind](corners)
        elif command in (8, 9):
            corners.append((*values[:3], *values[6:8]))
        elif command == 4:
            corners.append(tuple(values[:5]))
        else:
            raise ValueError(f'{path}: line of kind {command}')
    return shape


class Place:
    """A chain of `d3d_transform_*` calls."""

    def __init__(self):
        self.steps = []

    def scale(self, x, y, z):
        self.steps.append(lambda p: (p[0] * x, p[1] * y, p[2] * z))
        return self

    def move(self, x, y, z):
        self.steps.append(lambda p: (p[0] + x, p[1] + y, p[2] + z))
        return self

    def turn_x(self, degrees):
        c, s = cos(radians(degrees)), sin(radians(degrees))
        self.steps.append(lambda p: (p[0], p[1] * c + p[2] * s, p[2] * c - p[1] * s))
        return self

    def turn_y(self, degrees):
        c, s = cos(radians(degrees)), sin(radians(degrees))
        self.steps.append(lambda p: (p[0] * c - p[2] * s, p[1], p[0] * s + p[2] * c))
        return self

    def turn_z(self, degrees):
        c, s = cos(radians(degrees)), sin(radians(degrees))
        self.steps.append(lambda p: (p[0] * c + p[1] * s, p[1] * c - p[0] * s, p[2]))
        return self

    def point(self, at):
        for step in self.steps:
            at = step(at)
        return at

    def apply(self, shape):
        return [tuple((*self.point(corner[:3]), *corner[3:]) for corner in triangle)
                for triangle in shape]
