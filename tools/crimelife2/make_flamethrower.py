"""Takes the flamethrower out of Crimelife 2.

    python3 -I tools/crimelife2/make_flamethrower.py

Crimelife 2's `character` holds `DATA/flamethr.mod` (weapon 8, only to be had
by its weapon cheat) at 0.8 times its size, the hand at the corner of the
model, and shoots `object2683`: a flame that grows as it flies. Writes

    assets/models/cl2_flamethrower.mod        the gun alone, in the units of
                                              Crimelife 3's models (6.4 pixels)
    assets/models/cl2_flamethroweraiming.mod  the same where Eric's and Franky's
                                              hands hold a long gun
    assets/textures/cl2_s208_8.png           its picture
    assets/textures/cl2_s2395_*.png          the frames of the flame
    assets/textures/hud_flamethrower.png     a picture for the corner of the
                                              screen, in the manner of the others
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from make_torina import NORMAL, paint  # noqa: E402
from shapes import model  # noqa: E402

GUN = gm7.CRIMELIFE2 / 'DATA' / 'flamethr.mod'
LOOK, FLAME = (208, 8), 2395
# `d3d_transform_set_scaling(0.8,0.8,0.8)`, and Crimelife 3's models are drawn
# 6.4 times their size.
SIZE, UNIT = 0.8, 6.4
# Where Eric's right hand is when he aims the shotgun (`make_franky.AIMS`), in
# pixels, and where the aiming models are drawn: 0.1 of their units forward.
HAND = (6.0, 2.9, 3.1)
AIMED_AT = (0.1 * UNIT, 0, 0)


def save(path, shape):
    """In the form that Game Maker saves models in."""
    lines = ['100', str(3 * len(shape) + 2), '0 4' + ' 0' * 9]
    for triangle in shape:
        for x, y, z, u, v in triangle:
            lines.append(f'8 {x:.4f} {y:.4f} {z:.4f} 0 0 1 {u:.5f} {v:.5f} 0 0')
    lines.append('1' + ' 0' * 10)
    path.write_text('\n'.join(lines) + '\n')


def moved(shape, place):
    return [tuple((*place(c[:3]), *c[3:]) for c in t) for t in shape]


def icon(shape, picture, path):
    """The gun from the side, grey and outlined as the pictures of Crimelife 3's
    guns are: 100 by 60, the gun lying across the middle."""
    from PIL import Image, ImageFilter, ImageOps
    width, height = 100, 60
    corners = [c for t in shape for c in t]
    low_x, high_x = min(c[0] for c in corners), max(c[0] for c in corners)
    low_z, high_z = min(c[2] for c in corners), max(c[2] for c in corners)
    scale = min((width - 12) / (high_x - low_x), (height - 12) / (high_z - low_z))
    left = (width - (high_x - low_x) * scale) / 2
    top = (height - (high_z - low_z) * scale) / 2

    def screen(c):
        return left + (c[0] - low_x) * scale, top + (high_z - c[2]) * scale

    colours = picture.convert('RGBA').load()
    w, h = picture.size
    out = Image.new('RGBA', (width, height))
    depth = [[None] * width for _ in range(height)]
    pixels = out.load()
    for triangle in shape:
        points = [screen(c) for c in triangle]
        (ax, ay), (bx, by), (cx, cy) = points
        area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
        if abs(area) < 1e-9:
            continue
        for y in range(max(0, int(min(ay, by, cy))), min(height, int(max(ay, by, cy)) + 1)):
            for x in range(max(0, int(min(ax, bx, cx))), min(width, int(max(ax, bx, cx)) + 1)):
                px, py = x + 0.5, y + 0.5
                wa = ((bx - px) * (cy - py) - (cx - px) * (by - py)) / area
                wb = ((cx - px) * (ay - py) - (ax - px) * (cy - py)) / area
                wc = 1 - wa - wb
                if min(wa, wb, wc) < 0:
                    continue
                # The side that faces the viewer, at -y, is in front.
                near = -(wa * triangle[0][1] + wb * triangle[1][1] + wc * triangle[2][1])
                if depth[y][x] is not None and depth[y][x] >= near:
                    continue
                depth[y][x] = near
                u = wa * triangle[0][3] + wb * triangle[1][3] + wc * triangle[2][3]
                v = wa * triangle[0][4] + wb * triangle[1][4] + wc * triangle[2][4]
                colour = colours[min(w - 1, max(0, int(u % 1 * w))),
                                 min(h - 1, max(0, int(v % 1 * h)))]
                pixels[x, y] = (*colour[:3], 255)
    grey = ImageOps.autocontrast(out.convert('L'), cutoff=1)
    grey = grey.point(lambda value: 90 + value * 165 // 255)
    shape_mask = out.getchannel('A')
    outline = shape_mask.filter(ImageFilter.MaxFilter(3))
    result = Image.new('RGBA', (width, height))
    result.paste((24, 24, 24, 255), mask=outline)
    result.paste(Image.merge('RGBA', (grey, grey, grey, shape_mask)), mask=shape_mask)
    result.save(path, optimize=True)


def main():
    game = gm7.load()
    gun = model(GUN)
    # Around nothing in particular: the game puts it where it wants it.
    alone = moved(gun, lambda c: tuple(a * SIZE / UNIT for a in c))
    save(gm7.ASSETS / 'models/cl2_flamethrower.mod', alone)
    aimed = moved(gun, lambda c: tuple((a * SIZE + h - o) / UNIT
                                       for a, h, o in zip(c, HAND, AIMED_AT)))
    save(gm7.ASSETS / 'models/cl2_flamethroweraiming.mod', aimed)

    name, picture = paint(game, ('s', *LOOK), NORMAL, 0)
    picture.save(gm7.ASSETS / f'textures/{name}.png', optimize=True)
    frames = len(game['sprites'][FLAME]['frames'])
    for frame in range(frames):
        flame, image = paint(game, ('s', FLAME, frame), NORMAL, 0)
        image.save(gm7.ASSETS / f'textures/{flame}.png', optimize=True)
    icon(gun, picture, gm7.ASSETS / 'textures/hud_flamethrower.png')

    # The end of the nozzle, for `WeaponKind::muzzle`.
    corners = [c for t in aimed for c in t]
    front = max(c[0] for c in corners)
    tip = [c for c in corners if c[0] > front - 0.05]
    middle = [sum(c[i] for c in tip) / len(tip) for i in range(3)]
    print(f'{len(gun)} triangles, {frames} flames; the nozzle at',
          ', '.join(f'{value:.2f}' for value in middle))


if __name__ == '__main__':
    main()
