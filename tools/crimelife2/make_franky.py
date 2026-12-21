"""Makes Franky out of the player of Crimelife 2.

    python3 -I tools/crimelife2/make_franky.py

The parts of his body, their sizes and all of his clothes are those that the
object `character` draws. Crimelife 2 has no motorcycles, jet skis, grappling
hook or guns that take both hands, so for those the same limbs are bent to
reach what Eric holds in Crimelife 3.

Writes `assets/models/fk_*.mod` and `assets/textures/fk_*.png`, and copies the
two portraits of the menu.
"""
import sys
from math import acos, atan2, cos, degrees, sin, sqrt
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from shapes import Place, cone, cylinder, ellipsoid, floor, model  # noqa: E402

# Sprites: one picture for each piece of clothing.
BODY, SHOULDER, SLEEVE = 252, 254, 256
RIGHT_HAND, LEFT_HAND = 257, 2268
SHIN, RIGHT_THIGH, LEFT_THIGH = 260, 261, 262
SHOE, SOLE = 251, 253
JACKETS, TROUSERS, SHOES = 16, 12, 7
EDGE = 8

SHOULDER_HEIGHT, LIMB = 10, 7
# The joints of `rig.rs` are Crimelife 3's. Where its body, upper arms, forearms
# and legs hang, and where Crimelife 2 has them, all above the waist.
BODY_LIFT = 5.5 - 3.8
ARM_LIFT = 2.0 - 1.2
FOREARM_LIFT = 1.0 - 2.0
# From the elbow to the middle of the hand.
REACH = 4.5


class Atlas:
    """Puts the pictures of one piece of clothing side by side."""

    def __init__(self, sprites, game):
        self.sprites = sprites
        self.game = game
        self.spots = {}
        x = height = 0
        for sprite in sprites:
            w, h, _ = game['sprites'][sprite]['frames'][0]
            self.spots[sprite] = (x + EDGE, EDGE, w, h)
            x += w + 2 * EDGE
            height = max(height, h + 2 * EDGE)
        self.size = (x, height)

    def paint(self, frame, name):
        from PIL import Image
        sheet = Image.new('RGBA', self.size)
        for sprite, (x, y, w, h) in self.spots.items():
            frames = self.game['sprites'][sprite]['frames']
            picture = gm7.picture(frames[min(frame, len(frames) - 1)])
            assert picture.size == (w, h), (sprite, frame)
            # Its edges go on around it, so that nothing else bleeds in.
            wide = Image.new('RGBA', (w + 2 * EDGE, h + 2 * EDGE))
            for dx in range(wide.width):
                for dy in range(wide.height):
                    at = (min(max(dx - EDGE, 0), w - 1), min(max(dy - EDGE, 0), h - 1))
                    wide.putpixel((dx, dy), picture.getpixel(at))
            sheet.paste(wide, (x - EDGE, y - EDGE))
        sheet.save(gm7.ASSETS / f'textures/{name}.png', optimize=True)

    def cover(self, sprite, shape):
        x, y, w, h = self.spots[sprite]
        width, height = self.size
        assert all(-0.001 <= value <= 1.001 for t in shape for c in t for value in c[3:])
        return [tuple((*c[:3], (x + c[3] * w) / width, (y + c[4] * h) / height)
                      for c in triangle) for triangle in shape]


def length(v):
    return sqrt(sum(a * a for a in v))


def minus(a, b):
    return tuple(p - q for p, q in zip(a, b))


def unit(v):
    size = length(v)
    return tuple(a / size for a in v)


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def bend(start, end, upper, lower, towards):
    """Where the elbow or the knee is, and how much the limb is stretched."""
    way = minus(end, start)
    stretch = max(1.0, length(way) / (0.995 * (upper + lower)))
    a, b, d = upper * stretch, lower * stretch, length(way)
    way = unit(way)
    angle = acos(max(-1, min(1, (a * a + d * d - b * b) / (2 * a * d))))
    aside = minus(towards, tuple(x * dot(way, towards) for x in way))
    aside = unit(aside)
    joint = tuple(s + a * (cos(angle) * w + sin(angle) * o)
                  for s, w, o in zip(start, way, aside))
    return joint, stretch


def hang(shape, start, end, stretch, front):
    """A limb that was drawn hanging down, from here to there."""
    down = unit(minus(end, start))
    ahead = unit(minus(front, tuple(a * dot(front, down) for a in down)))
    # Its own left and right must not change sides.
    side = cross(ahead, down)

    def place(c):
        along = -c[2] * stretch
        return tuple(s + ahead[i] * c[0] + side[i] * c[1] + down[i] * along
                     for i, s in enumerate(start))
    return [tuple((*place(c), *c[3:]) for c in triangle) for triangle in shape]


class Franky:
    def __init__(self, game):
        self.torso = Atlas([BODY, SHOULDER, SLEEVE, RIGHT_HAND, LEFT_HAND], game)
        self.legs = Atlas([SHIN, RIGHT_THIGH, LEFT_THIGH], game)
        self.shoes = Atlas([SHOE, SOLE], game)
        body = model(gm7.CRIMELIFE2 / 'DATA/bdy.mod')
        self.body = self.torso.cover(BODY, Place().scale(3.2, 3.2, 3.1).apply(body))

    # Limbs around their own middle, hanging down from 0.
    def upper_arm(self):
        return (self.torso.cover(SLEEVE, cylinder(-1.4, -1.4, -7.5, 1.4, 1.4, -1, steps=6))
                + self.torso.cover(SHOULDER, ellipsoid(-1.4, -1.4, -2, 1.4, 1.4, 0, steps=7)))

    def forearm(self, side):
        hand = RIGHT_HAND if side > 0 else LEFT_HAND
        return (self.torso.cover(SLEEVE, ellipsoid(-1.2, -1.2, -4, 1.2, 1.2, 2, steps=7))
                + self.torso.cover(hand, ellipsoid(-1.1, -0.8, -6, 1.1, 0.8, -3, steps=5)))

    def thigh(self, side):
        picture = RIGHT_THIGH if side > 0 else LEFT_THIGH
        return self.legs.cover(picture, cylinder(-1.75, -1.75 * side, 0, 1.75, 1.75 * side, -7,
                                                 steps=5))

    def shin(self, side):
        return self.legs.cover(SHIN, cylinder(-1.75, -1.75 * side, 0, 1.75, 1.75 * side, -7,
                                              steps=6))

    def shoe(self, side):
        """Around the middle of the shin: that is 2 from the middle of the body."""
        y = 0.2 * side
        return (self.shoes.cover(SHOE, cone(-3, y - 2.5, -9, 5, y + 2.5, -6, steps=7))
                + self.shoes.cover(SOLE, floor(-1.5, y - 1.5, -8, 4, y + 1.5, -8)))

    def standing(self):
        """Parts for the joints of `rig.rs`."""
        for side, name in ((1, 'r'), (-1, 'l')):
            arm = (Place().move(0, 5 * side, SHOULDER_HEIGHT).turn_x(-4 * side)
                   .move(0, 0, ARM_LIFT - SHOULDER_HEIGHT))
            yield f'arm_{name}', arm.apply(self.upper_arm())
            yield (f'forearm_{name}',
                   Place().move(0, 5 * side, FOREARM_LIFT).apply(self.forearm(side)))
            yield (f'thigh_{name}',
                   Place().move(0, 1.6 * side, 0).turn_x(-3 * side).apply(self.thigh(side)))
            yield f'shin_{name}', Place().move(0, 2 * side, 0).apply(self.shin(side))
            yield f'shoe_{name}', Place().move(0, 2 * side, 0).apply(self.shoe(side))
        yield 'body', Place().move(0, 0, BODY_LIFT).apply(self.body)

    def reach(self, side, shoulder, hand, elbow=(0, 0, -1), front=(1, 0, 0.3)):
        """An arm from the shoulder to the hand; the elbow points that way."""
        out = (elbow[0], elbow[1] * side, elbow[2])
        joint, stretch = bend(shoulder, hand, LIMB, REACH, out)
        return (hang(self.upper_arm(), shoulder, joint, stretch, front)
                + hang(self.forearm(side), joint, hand, stretch, front))

    def leg(self, side, hip, ankle, knee=(1, 0, 0.4), foot=(1, 0, 0)):
        joint, stretch = bend(hip, ankle, LIMB, LIMB, knee)
        shin = minus(ankle, joint)
        # The shoe stays flat on the peg, the shin ends in it.
        shoe = [tuple((c[0] + ankle[0], c[1] + ankle[1], c[2] + 7 + ankle[2], *c[3:])
                      for c in triangle) for triangle in self.shoe(side)]
        turn = Place().move(*(-a for a in ankle)).turn_y(foot_tilt(foot)).move(*ankle)
        legs = (hang(self.thigh(side), hip, joint, stretch, (0.3, 0, 1))
                + hang(self.shin(side), joint, ankle, stretch, (1, 0, 0.2) if shin[2] < 0
                       else (0, 0, 1)))
        return legs, turn.apply(shoe)

    def bust(self, hip, lean, nose):
        """Body and head, sitting on the hips, leaning ahead by `lean` degrees.

        Also gives a function that finds points of the standing body.
        """
        # The waist of the model is 4 below its middle.
        seat = Place().move(0, 0, 4).turn_y(-lean).move(*hip)
        neck = (0.0, 0.0, 6.2)
        head = (Place().move(*(-a for a in neck)).turn_y(lean + nose)
                .move(*neck))
        shape = []
        for triangle in self.body:
            middle = sum(c[2] for c in triangle) / 3
            part = [triangle]
            if middle > 6.6:
                part = head.apply(part)
            shape += seat.apply(part)
        return shape, lambda at: seat.point(at), lambda at: seat.point(head.point(at))


def foot_tilt(foot):
    return degrees(atan2(foot[2], foot[0]))


def save(name, shape):
    """In the form that Game Maker saves models in."""
    lines = ['100', str(3 * len(shape) + 2), '0 4' + ' 0' * 9]
    for triangle in shape:
        for x, y, z, u, v in triangle:
            lines.append(f'8 {x:.4f} {y:.4f} {z:.4f} 0 0 1 {u:.5f} {v:.5f} 0 0')
    lines.append('1' + ' 0' * 10)
    (gm7.ASSETS / f'models/fk_{name}.mod').write_text('\n'.join(lines) + '\n')


# Shoulders of the standing body, above its socket in `rig.rs`.
def shoulder(side):
    return (0, 5 * side, SHOULDER_HEIGHT + 2 - 3.8)


# Where the hands are when Eric aims: right, left. None hangs down.
AIMS = {
    'pistol': ((11.9, 4.6, 6.3), None),
    'throw': ((2.4, 7.2, 14.6), (10.0, -4.0, 5.0)),
    'long': ((6.0, 2.9, 3.1), (9.6, 2.0, 3.5)),
    'rocket': ((6.6, 3.2, 8.0), (9.6, 2.2, 7.4)),
}

# Hip, lean, how far the nose points up, hands, ankles; from Eric's models.
RIDES = {
    'sbbike': ((-4.6, 0, 8.4), 36, -16, (10.2, 4.8, 8.0), (-1.6, 4.4, -2.2), (1, 0, 0.45)),
    'crossbike': ((-7.4, 0, 11.2), 14, 0, (5.6, 5.0, 13.2), (-1.4, 4.3, -1.2), (1, 0, 0)),
    'vespa': ((-5.6, 0, 4.9), 8, -6, (5.4, 6.4, 7.8), (2.6, 2.2, -5.7), (1, 0, 0)),
    'jetski': ((-13.5, 0, 16.1), 12, -6, (-2.3, 6.5, 19.1), (-9.0, 6.0, 3.1), (1, 0, 0)),
}


def main():
    franky = Franky(gm7.load())
    for name, shape in franky.standing():
        save(name, shape)

    for name, (right, left) in AIMS.items():
        shape = Place().move(0, 0, BODY_LIFT).apply(franky.body)
        shape += franky.reach(1, shoulder(1), right, (0, 0.35, -1))
        if left is None:
            left = (1.5, -5.6, shoulder(-1)[2] - LIMB - REACH + 0.4)
            shape += franky.reach(-1, shoulder(-1), left, (-1, 0, 0))
        else:
            shape += franky.reach(-1, shoulder(-1), left, (0, 0.35, -1))
        save(f'aim_{name}', shape)

    helmet = model(gm7.ASSETS / 'models/helmet.mod')
    for name, (hip, lean, nose, hand, ankle, foot) in RIDES.items():
        body, on_body, on_head = franky.bust(hip, lean, nose)
        legs, shoes = [], []
        for side in (1, -1):
            body += franky.reach(side, on_body((0, 4.7 * side, 6.2)),
                                 (hand[0], hand[1] * side, hand[2]), (-0.4, 0.8, -1))
            leg, shoe = franky.leg(side, (hip[0], 1.9 * side, hip[2] - 0.6),
                                   (ankle[0], ankle[1] * side, ankle[2]),
                                   (1, 0.25 * side, 0.6), foot)
            legs += leg
            shoes += shoe
        save(f'{name}_body', body)
        save(f'{name}_legs', legs)
        save(f'{name}_shoes', shoes)
        # The helmet was made for Eric, whose head is smaller and higher up.
        fitted = Place().scale(6.5, 6.5, 6.5)
        middle = (1.0, 0, 13.0)
        grow = (Place().move(*(-a for a in middle)).scale(*[1.17] * 3).move(0.0, 0, 9.5))
        shape = grow.apply(fitted.apply(helmet))
        save(f'{name}_helmet', [tuple((*on_head(c[:3]), *c[3:]) for c in t) for t in shape])

    # Pulled along by the rope, in the pose of `bodygrappling`.
    body, on_body, _ = franky.bust((-0.6, 0, 0.4), 62, 4)
    body += franky.reach(1, on_body((0, 4.7, 6.2)), (19.2, 3.4, 8.2), (0, 0, -1), (0, 0, 1))
    body += franky.reach(-1, on_body((0, -4.7, 6.2)), (-4.6, -6.6, 5.0), (0, -0.4, 1), (0, 0, 1))
    legs, shoes = [], []
    for side, ankle in ((1, (-13.6, 2.4, 0.6)), (-1, (-13.0, -2.4, -0.4))):
        leg, shoe = franky.leg(side, (-1, 1.9 * side, 0), ankle, (0, 0, -1), (0.35, 0, -1))
        legs += leg
        shoes += shoe
    save('grapple_body', body)
    save('grapple_legs', legs)
    save('grapple_shoes', shoes)

    for number in range(JACKETS):
        franky.torso.paint(number, f'fk_body_{number}')
    for number in range(TROUSERS):
        franky.legs.paint(number, f'fk_legs_{number}')
    for number in range(SHOES):
        franky.shoes.paint(number, f'fk_shoes_{number}')

    # An E for the missions that Eric gives to Franky: the upper part of the F,
    # and the same upside down.
    from PIL import Image
    plate = Image.open(gm7.ASSETS / 'textures/b_background1981.png')
    upper = plate.crop((0, 0, plate.width, 19))
    letter = Image.new('RGBA', (plate.width, 38))
    letter.paste(upper, (0, 0))
    letter.paste(upper.transpose(Image.Transpose.FLIP_TOP_BOTTOM), (0, 19))
    letter.resize(plate.size, Image.Resampling.BILINEAR).save(
        gm7.ASSETS / 'textures/letter_e.png')
    for name in ('Eric', 'Franky'):
        picture = Image.open(gm7.ASSETS.parent.parent / f'must add/{name}.png')
        picture.save(gm7.ASSETS / f'textures/hero_{name.lower()}.png', optimize=True)


if __name__ == '__main__':
    main()
