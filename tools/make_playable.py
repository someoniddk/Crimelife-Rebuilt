"""Dominic Binnibon and Jango Gomez as somebody to play, and shared clothes.

    python3 -I tools/make_playable.py

Needs only what is in assets/ already, with that of `make_friends.py`.

Writes assets/models/friend_*.mod: the bodies of Eric that throw, carry the
rocket launcher, hang on the rope or sit on something with two wheels, without
his head; and for those that hang or sit, head, ears and tail in their places.
And eric_aim_rocket_arms.mod, for Eric himself: his arms with the rocket launcher,
with the sleeves at the shoulders.
And assets/textures: Eric's shirts with fur where his skin shows
(friend_<name>_body_<number>), the shirts of the two for each other and for Eric
(friend_<name>_body_<other>, eric_body_<name>), and hero_<name>.png, their
pictures for the menu, drawn from the models.
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageEnhance

ROOT = Path(__file__).resolve().parent.parent / 'assets'
MODELS = ROOT / 'models'
TEXTURES = ROOT / 'textures'

# Left of this the pictures of Eric's body show his head.
HEAD_ENDS = 0.495
# In the game his body lies this much further forward than their heads.
FORWARD = 0.1
BODIES = {
    'aim_throw': [f'pltargetinggrenade{part}' for part in range(4)],
    'aim_rocket': ['pltargetingrpg0', 'pltargetingrpg1', 'eric_aim_rocket_arms'],
}
# Those that do not stand, and how far the tail is raised behind them.
POSES = {
    'grapple': ([f'bodygrappling{part}' for part in range(4)], 62.0),
    'crossbike': ([f'bdyoncrossbike_{part}' for part in range(4)], 62.0),
    'sbbike': ([f'bdyonsbbike_{part}' for part in range(4)], 62.0),
    'vespa': ([f'bdyonvespa_{part}' for part in range(4)], 62.0),
    'jetski': ([f'bodyonjetski_{part}' for part in range(4)], 62.0),
}
STANDING = ['body0', 'body1', 'body2']
# `TAIL` of `companions.rs`, and the place of the model on it.
TAIL = (-0.2, 0.0, -0.2)
TAIL_MODEL = (0.3, 0.0, 0.16)
FRIENDS = ['binnibon', 'gomez']
SHIRTS = 9

# The parts of the picture of a body, 512 by 256: the shirt, the hand, and the
# arm from there to the shoulder.
SHIRT = (256, 0, 512, 184)
HAND = (256, 183, 333, 256)
ARM = (333, 183, 512, 256)
CUFF = 455
# Where the elbow is on it, from 0 to 1 across the picture.
ELBOW = 0.825


def read(name):
    rows = []
    for line in (MODELS / f'{name}.mod').read_text().splitlines()[3:]:
        words = line.split()
        if words and words[0] == '8':
            rows.append([float(word) for word in words[1:9]])
    return rows


def write(name, rows):
    lines = ['100', str(len(rows) + 2), '0 4.0000' + ' 0.0000' * 9]
    lines += ['8 ' + ' '.join(f'{value:.4f}' for value in row) + ' 0.0000 0.0000' for row in rows]
    lines.append('1' + ' 0.0000' * 10)
    (MODELS / f'{name}.mod').write_text('\n'.join(lines) + '\n')


def headless(models):
    rows = [row for model in models for row in read(model)]
    threes = [rows[at:at + 3] for at in range(0, len(rows) - 2, 3)]
    return [row for three in threes if min(row[6] for row in three) >= HEAD_ENDS for row in three]


def corners(models, part):
    """The corners of a part of the body: place, and where in the picture."""
    return sorted({(*row[:3], *row[6:8]) for model in models for row in read(model) if part(row)})


def fit(before, after, mirrored):
    """How to turn (about the y axis) and move one part of the body onto the
    other, whose corners are not in the same order. Returns also how far off
    the corners are then."""
    side = -1 if mirrored else 1
    pairs = [((x, y * side, z), [other[:3] for other in after
                                 if abs(other[3] - u) < 0.016 and abs(other[4] - v) < 0.016])
             for x, y, z, u, v in before]
    pairs = [(place, others) for place, others in pairs if others]
    middle = lambda places: [sum(place[axis] for place in places) / len(places) for axis in range(3)]
    best = None
    for start in range(-180, 180, 15):
        turn = math.radians(start)
        here, there = middle([place for place, _ in pairs]), middle([place[:3] for place in after])
        for _ in range(20):
            def move(place, turn=turn, here=here, there=there):
                x, z = place[0] - here[0], place[2] - here[2]
                return (x * math.cos(turn) - z * math.sin(turn) + there[0], place[1] - here[1] + there[1],
                        x * math.sin(turn) + z * math.cos(turn) + there[2])

            near = []
            for place, others in pairs:
                at = move(place)
                other = min(others, key=lambda other: math.dist(at, other))
                near.append((math.dist(at, other), place, other))
            # Some have no twin there.
            near = sorted(near)[:len(near) * 4 // 5]
            here, there = middle([one[1] for one in near]), middle([one[2] for one in near])
            dot = cross = 0.0
            for _, one, other in near:
                px, pz = one[0] - here[0], one[2] - here[2]
                qx, qz = other[0] - there[0], other[2] - there[2]
                dot += px * qx + pz * qz
                cross += px * qz - pz * qx
            turn = math.atan2(cross, dot)
        off = sum(one[0] for one in near) / len(near)
        if best is None or off < best[2]:
            best = (move, turn, off)
    return best


def moved(rows, move, turn, mirrored):
    side = -1 if mirrored else 1
    result = []
    for x, y, z, nx, ny, nz, u, v in rows:
        normal = (nx * math.cos(turn) - nz * math.sin(turn), ny * side,
                  nx * math.sin(turn) + nz * math.cos(turn))
        result.append([*move((x, y * side, z)), *normal, u, v])
    if mirrored:
        # So that the outside stays outside.
        result = [row for at in range(0, len(result) - 2, 3) for row in result[at:at + 3][::-1]]
    return result


def make_rocket_arms():
    """In the original the picture lies the wrong way round on these arms, with
    the end of the shoulder at the wrist."""
    rows = read('pltargetingrpg2')
    for at in range(0, len(rows) - 2, 3):
        three = rows[at:at + 3]
        if min(row[6] for row in three) >= ARM[0] / 512 and sum(row[7] for row in three) / 3 >= 0.7:
            for row in three:
                row[6] = 2 * ELBOW - row[6]
    write('eric_aim_rocket_arms', rows)


def make_models():
    make_rocket_arms()
    for name, models in BODIES.items():
        write(f'friend_{name}', headless(models))
    head = lambda row: row[6] < HEAD_ENDS and row[2] > 1.6
    hips = lambda row: row[6] >= HEAD_ENDS and row[7] < 0.7
    standing = corners(STANDING, head), corners(['body0'], lambda row: hips(row) and row[2] < 0.6)
    for name, (models, raised) in POSES.items():
        write(f'friend_{name}_body', headless(models))
        above = lambda row: row[6] < HEAD_ENDS
        # The one on the rope is Eric in a mirror.
        mirrored = name == 'grapple'
        move, turn, off = fit(standing[0], corners(models, above), mirrored)
        print(f'{name}: head turned {math.degrees(turn):.1f}, off by {off:.3f}')
        for part in ('head', 'ears'):
            rows = [[row[0] - FORWARD] + row[1:] for row in read(f'friend_{part}')]
            write(f'friend_{name}_{part}', moved(rows, move, turn, mirrored))
        move, turn, off = fit(standing[1], corners(models, hips), mirrored)
        print(f'{name}: hips turned {math.degrees(turn):.1f}, off by {off:.3f}')
        # So that nobody sits on it, and it does not hide between the legs.
        up = math.radians(-raised)
        lift = lambda row: [
            row[0] * math.cos(up) - row[2] * math.sin(up), row[1],
            row[0] * math.sin(up) + row[2] * math.cos(up)]
        rows = []
        for row in read('friend_tail'):
            place = lift([value + more for value, more in zip(row[:3], TAIL_MODEL)])
            place = [value + more for value, more in zip(place, TAIL)]
            rows.append([place[0] - FORWARD] + place[1:] + lift(row[3:6]) + row[6:8])
        write(f'friend_{name}_tail', moved(rows, move, turn, mirrored))


def picture(name):
    return Image.open(TEXTURES / f'{name}.png').convert('RGB')


def skin_mask(cloth, number):
    """Where Eric's skin shows on a shirt, from black to white."""
    mask = Image.new('L', cloth.size, 0)
    paint = ImageDraw.Draw(mask)
    paint.rectangle((HAND[0] - 3, HAND[1] - 1, HAND[2] - 1, HAND[3] - 1), fill=255)
    if number in (1, 2):
        paint.rectangle((ARM[0], ARM[1] - 1, ARM[2] - 1, ARM[3] - 1), fill=255)
    if number == 2:
        # All above the belt.
        paint.rectangle((256, 0, 511, 164), fill=255)
    elif number in (1, 4):
        # The neck, which is lighter and redder than the cloth around it.
        found = Image.new('L', cloth.size, 0)
        depth = 60 if number == 1 else 24
        for x in range(256, 512):
            for y in range(depth):
                red, _, blue = cloth.getpixel((x, y))
                if red > 120 and red - blue > 24:
                    found.putpixel((x, y), 255)
        mask.paste(255, (0, 0), found)
    return mask


def furred(name, fur, number):
    """One of Eric's shirts on somebody with fur."""
    cloth = picture(f's_tex_plbody_{number}').resize((512, 256), Image.LANCZOS)
    mask = skin_mask(cloth, number)
    # As it lies on the arms of `make_friends.py`, and upright on the body.
    coat = Image.new('RGB', cloth.size)
    coat.paste(picture(f'friend_{name}_body').crop((256, 184, CUFF - 2, 256)).resize((260, 75), Image.LANCZOS), (252, 181))
    coat.paste(fur.resize((256, 183), Image.LANCZOS), (256, 0))
    if number == 2:
        # The muscles are seen through it.
        light = cloth.convert('L').crop((256, 0, 512, 183))
        body = coat.crop((256, 0, 512, 183))
        shade = light.point(lambda value: max(60, min(255, int((value - 60) * 1.45))))
        body = Image.composite(body, Image.new('RGB', body.size), shade)
        coat.paste(body, (256, 0))
    result = Image.composite(coat, cloth, mask)
    # Nobody sees the head of Eric on them.
    result.paste((0, 0, 0), (0, 0, 254, 256))
    return result


def make_clothes():
    save = lambda image, name: image.save(TEXTURES / f'{name}.png', optimize=True)
    # Eric's T-shirt leaves his arms bare, as theirs do.
    bare = picture('s_tex_plbody_1').resize((512, 256), Image.LANCZOS)
    for name in FRIENDS:
        own, fur = picture(f'friend_{name}_body'), picture(f'friend_{name}_fur')
        other = next(friend for friend in FRIENDS if friend != name)
        for number in range(SHIRTS):
            save(furred(name, fur, number), f'friend_{name}_body_{number}')
        for wearer, base in ((f'friend_{other}_body', picture(f'friend_{other}_body')), ('eric_body', bare)):
            shirt = base.copy()
            shirt.paste(own.crop(SHIRT), SHIRT[:2])
            shirt.paste(own.crop((CUFF - 1, 184, 512, 256)), (CUFF - 1, 184))
            save(shirt, f'{wearer}_{name}')


# The figure as `rig.rs` puts it together: model, picture, scale, place in the model, height.
WAIST = 14.0


def figure(name):
    """All triangles of somebody who stands there."""
    body, legs = f'friend_{name}_body', f'friend_{name}_legs'
    high = WAIST + 3.8
    parts = [
        ('friend_body', body, (6.4,) * 3, (FORWARD, 0.0, 0.0), high, 0, None),
        ('friend_head', f'friend_{name}_face', (6.4,) * 3, (0.0, 0.0, 0.0), high, 0, None),
        ('friend_ears', 'friend_ears', (6.4,) * 3, (0.0, 0.0, 0.0), high, 0, None),
        ('friend_tail', f'friend_{name}_fur', (6.4,) * 3, tuple(a + b for a, b in zip(TAIL, TAIL_MODEL)), high, 0, None),
        ('lowbody', legs, (6.4,) * 3, (FORWARD, 0.0, -0.04), high, 0, None),
    ]
    for side, arm, forearm, thigh, shin in (
            (1, 'ruparm', 'rlowarm', 'rupleg', 'rlowleg'), (-1, 'luparm', 'llowarm', 'lupleg', 'llowleg')):
        shoulder = WAIST + 1.2 + 10.0
        # Arms hang a little forwards, bent at the elbow.
        parts += [
            (arm, body, (6.4, 6.4, 6.6), (0.0, 0.7 * side, 0.0), shoulder, 4, shoulder),
            (forearm, body, (6.4, 6.4, 5.6), (-0.04, 0.81 * side, 0.05), shoulder + 0.8 - 7.0, 12, shoulder - 5.2),
            (thigh, legs, (6.4, 6.4, 6.0), (0.05, 0.27 * side, 0.0), WAIST + 1.0, 0, None),
            (shin, legs, (6.4, 6.4, 5.5), (0.0, 0.4 * side, 0.0), WAIST + 1.0 - 7.0, 0, None),
        ]
    result = []
    for model, texture, scale, place, height, swing, about in parts:
        rows = read(model)
        sin, cos = math.sin(math.radians(swing)), math.cos(math.radians(swing))
        for row in rows:
            x, y, z = ((row[axis] + place[axis]) * scale[axis] for axis in range(3))
            z += height
            normal = list(row[3:6])
            if about is not None:
                x, z = x * cos - (z - about) * sin, about + x * sin + (z - about) * cos
                normal = [normal[0] * cos - normal[2] * sin, normal[1], normal[0] * sin + normal[2] * cos]
            row[:6] = [x, y, z, *normal]
        result += [(texture, rows[at:at + 3]) for at in range(0, len(rows) - 2, 3)]
    return result


def draw(threes, turn, height):
    """Seen from in front, in the light from the left. Returns the picture."""
    sin, cos = math.sin(math.radians(turn)), math.cos(math.radians(turn))
    tall = max(row[2] for _, three in threes for row in three)
    scale = (height - 8) / tall
    width = int(height * 0.62)
    deep = [-1e9] * (width * height)
    result = Image.new('RGBA', (width, height), (0, 0, 0, 0))
    pixels = result.load()
    cloths = {name: picture(name) for name in {name for name, _ in threes}}
    for name, three in threes:
        cloth = cloths[name]
        texels = cloth.load()
        points = []
        for x, y, z, nx, ny, nz, u, v in three:
            near, side = x * cos - y * sin, x * sin + y * cos
            light = 0.62 + 0.38 * max(0.0, (nx * cos - ny * sin) * 0.75 - (nx * sin + ny * cos) * 0.45 + nz * 0.45)
            points.append((width / 2 + side * scale, height - 4 - z * scale, near, u, v, light))
        (ax, ay, *_), (bx, by, *_), (cx, cy, *_) = points
        area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
        if abs(area) < 1e-6:
            continue
        for y in range(max(0, int(min(ay, by, cy))), min(height, int(max(ay, by, cy)) + 2)):
            for x in range(max(0, int(min(ax, bx, cx))), min(width, int(max(ax, bx, cx)) + 2)):
                px, py = x + 0.5, y + 0.5
                b = ((px - ax) * (cy - ay) - (cx - ax) * (py - ay)) / area
                c = ((bx - ax) * (py - ay) - (px - ax) * (by - ay)) / area
                a = 1.0 - b - c
                if min(a, b, c) < -1e-4:
                    continue
                near, u, v, light = (a * points[0][at] + b * points[1][at] + c * points[2][at] for at in range(2, 6))
                if near <= deep[y * width + x]:
                    continue
                deep[y * width + x] = near
                tx, ty = min(cloth.width - 1, int(u % 1.0 * cloth.width)), min(cloth.height - 1, int(v % 1.0 * cloth.height))
                pixels[x, y] = (*(min(255, int(value * light * 1.12)) for value in texels[tx, ty]), 255)
    return result


def make_portraits():
    for name, turn in (('binnibon', 24.0), ('gomez', -24.0)):
        # Drawn three times as large, for smooth edges.
        large = draw(figure(name), turn, 1890)
        left, _, right, _ = large.getchannel('A').getbbox()
        large = large.crop((left - 12, 0, right + 12, large.height))
        small = large.resize((large.width // 3, large.height // 3), Image.LANCZOS)
        small.save(TEXTURES / f'hero_{name}.png', optimize=True)
        print(f'hero_{name}: {small.size}')


if __name__ == '__main__':
    make_models()
    make_clothes()
    make_portraits()
