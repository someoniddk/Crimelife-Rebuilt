"""Dominic Binnibon and Jango Gomez of Miami Traffic 3, on the body of Eric.

    python3 -I tools/make_friends.py FOLDER

FOLDER holds what was taken out of `MiamiTrafficIII.exe`: `head.txt`, the rows
of `global.model_HEAD` in the create event of its `character` (x y z, normal,
u v, colour, alpha), and as pictures the backgrounds `face_tex`, `skin_tex`,
`background828` and `background829` (face and skin of Gomez),
`drkgreytorso_tex2` and `background827` (their shirts), `legs_tex` and
`background822` (the title picture). `hire.png` is a picture of the screen where
one hires them.

Writes assets/models/friend_*.mod: the head and its ears, the body of Eric
without his, standing and aiming, and a tail, which that game does not have.
And assets/textures/friend_<name>_{face,body,legs,fur}.png, a picture for the
phone, and the wallpaper made of the title.
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageEnhance

ROOT = Path(__file__).resolve().parent.parent / 'assets'
MODELS = ROOT / 'models'
TEXTURES = ROOT / 'textures'

# The head is as wide as Eric's is with his ears, and sits where his does.
SIZE = 0.315
BACK = 0.07
UP = -0.01
# Left of this the pictures of Eric's body show his head.
HEAD_ENDS = 0.495
# The parts of the bodies, without those that only show the head.
BODIES = {
    'friend_body': ['body0'],
    'friend_aim_pistol': ['pltargeting0', 'pltargeting2', 'pltargeting3'],
    'friend_aim_long': ['pltargetingshotgun0', 'pltargetingshotgun2', 'pltargetingshotgun3'],
}
# Where they are on the screen that hires them.
HIRED = [(645, 48, 767, 170), (668, 282, 788, 402)]
FRIENDS = {
    'binnibon': ('face_tex', 'skin_tex', 'drkgreytorso_tex2', (0.93, 0.96, 1.0)),
    'gomez': ('background828', 'background829', 'background827', (0.62, 0.66, 0.78)),
}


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


def triangles(rows):
    return [rows[at:at + 3] for at in range(0, len(rows) - 2, 3)]


def make_head(folder):
    """Returns how often the picture of the face is repeated, and from where."""
    head, ears = [], []
    for line in (folder / 'head.txt').read_text().split('\n'):
        row = [float(value) for value in line.split(',') if value]
        if row:
            x, y, z = row[:3]
            place = [x * SIZE + BACK, (y + 0.08) * SIZE, z * SIZE + UP]
            (head if row[8] else ears).append(place + row[3:8])
    low = [math.floor(min(row[6 + axis] for row in head)) for axis in (0, 1)]
    high = [math.ceil(max(row[6 + axis] for row in head)) for axis in (0, 1)]
    count = [high[axis] - low[axis] for axis in (0, 1)]
    for row in head:
        for axis in (0, 1):
            row[6 + axis] = (row[6 + axis] - low[axis]) / count[axis]
    for row in ears:
        row[6], row[7] = row[0] + 0.5, row[2] % 1.0
    write('friend_head', head)
    write('friend_ears', ears)
    return count


def make_tail():
    """A tube that hangs down from the back and curls up at its end."""
    rings, sides = 14, 7
    places = []
    for ring in range(rings + 1):
        part = ring / rings
        x = -0.30 - 0.85 * math.sin(part * 1.75)
        z = -0.16 - 1.35 * part + 1.5 * part ** 3
        places.append((x, z))
    rows = []

    def corner(ring, side):
        before, after = places[max(ring - 1, 0)], places[min(ring + 1, rings)]
        along = (after[0] - before[0], after[1] - before[1])
        length = math.hypot(*along)
        out = (along[1] / length, -along[0] / length)
        part = ring / rings
        thick = 0.095 - 0.03 * part if ring < rings else 0.012
        turn = side / sides * math.tau
        normal = (math.cos(turn) * out[0], math.sin(turn), math.cos(turn) * out[1])
        x, z = places[ring]
        return [x + normal[0] * thick, normal[1] * thick, z + normal[2] * thick, *normal,
                side / sides, 0.02 + part * 0.96]

    for ring in range(rings):
        for side in range(sides):
            a, b = corner(ring, side), corner(ring, side + 1)
            c, d = corner(ring + 1, side), corner(ring + 1, side + 1)
            rows += [a, b, c, b, d, c]
    write('friend_tail', rows)


def make_body(fur, shirt):
    """In the places of `s_tex_plbody`: a T-shirt, and fur on the arms."""
    width, height = 512, 256
    body = Image.new('RGB', (width, height), (0, 0, 0))
    split = int(height * 0.72)
    body.paste(shirt.resize((width // 2, split), Image.LANCZOS), (width // 2, 0))
    # The neck of the shirt.
    arms = fur.resize((height - split + 40, width // 2), Image.LANCZOS).rotate(90, expand=True)
    body.paste(arms.crop((0, 0, width // 2, height - split)), (width // 2, split))
    # The upper arm lies there from the elbow on the left to the shoulder.
    cuff = int(width * 0.888)
    sleeve = shirt.resize((width - cuff, height - split), Image.LANCZOS)
    body.paste(sleeve, (cuff, split))
    ImageDraw.Draw(body).line([(cuff, split), (cuff, height)], fill=darker(shirt), width=2)
    return body


def darker(picture):
    return tuple(int(value * 0.6) for value in picture.resize((1, 1)).getpixel((0, 0)))


def make_legs(jeans, tint):
    """The seams of Eric's trousers in the cloth of Miami, and white shoes."""
    legs = Image.open(TEXTURES / 's_tex_pllegs_0.png').convert('RGB').resize((256, 256), Image.LANCZOS)
    cloth = 192
    folds = legs.crop((0, 0, 256, cloth)).convert('L')
    folds = folds.point(lambda value: min(255, int(150 + value * 1.5))).convert('RGB')
    new = ImageChops.multiply(jeans.crop((0, 60, 128, 128 + 28)).resize((256, cloth), Image.LANCZOS), folds)
    new = ImageChops.multiply(new, Image.new('RGB', new.size, tuple(int(part * 255) for part in tint)))
    legs.paste(ImageEnhance.Brightness(new).enhance(1.12), (0, 0))
    shoes = legs.crop((0, cloth, 256, 256)).convert('L')
    white = Image.merge('RGB', [
        shoes.point(lambda value, low=low, high=high: min(255, low + value * high // 200))
        for low, high in ((104, 150), (104, 150), (178, 80))
    ])
    legs.paste(white.crop((0, 0, 128, 64)), (0, cloth))
    return legs


def make_hero_photos():
    """Eric and Franky, from the pictures one chooses them by."""
    # In front of the sky, like the others.
    sky = Image.new('RGB', (96, 96))
    paint = ImageDraw.Draw(sky)
    for row in range(96):
        paint.line((0, row, 95, row), (88 + row, 122 + row * 3 // 4, 176 + row // 3))
    for name, wide in (('eric', 0.23), ('franky', 0.27)):
        hero = Image.open(TEXTURES / f'hero_{name}.png').convert('RGBA')
        _, head, _, bottom = hero.getchannel('A').getbbox()
        tall = bottom - head
        # The middle of the head: the rows right below its top.
        rows = hero.crop((0, head, hero.width, head + tall // 10)).getchannel('A').getbbox()
        centre, half = (rows[0] + rows[2]) / 2, tall * wide / 2
        box = [round(edge) for edge in (centre - half, head - half * 0.25, centre + half, head + half * 1.75)]
        face = hero.crop(box).resize((96, 96), Image.LANCZOS)
        photo = sky.copy()
        photo.paste(face, (0, 0), face)
        photo.save(TEXTURES / f'friend_{name}_photo.png', optimize=True)


def main():
    folder = Path(sys.argv[1])
    picture = lambda name: Image.open(next(folder.glob(f'bg_{name}_[0-9]*.png'))).convert('RGB')
    count = make_head(folder)
    make_tail()
    for name, models in BODIES.items():
        rows = [row for model in models for three in triangles(read(model))
                if min(row[6] for row in three) >= HEAD_ENDS for row in three]
        write(name, rows)
    jeans = picture('legs_tex')
    for name, (face, skin, shirt, tint) in FRIENDS.items():
        face, skin, shirt = picture(face), picture(skin), picture(shirt)
        tiles = Image.new('RGB', (face.width * count[0], face.height * count[1]))
        for column in range(count[0]):
            for row in range(count[1]):
                tiles.paste(face, (column * face.width, row * face.height))
        tiles.save(TEXTURES / f'friend_{name}_face.png', optimize=True)
        skin.save(TEXTURES / f'friend_{name}_fur.png', optimize=True)
        make_body(skin, shirt).save(TEXTURES / f'friend_{name}_body.png', optimize=True)
        make_legs(jeans, tint).save(TEXTURES / f'friend_{name}_legs.png', optimize=True)
    ears = picture('background829')
    ears.resize((32, 32), Image.LANCZOS).save(TEXTURES / 'friend_ears.png', optimize=True)
    # Their pictures for the phone, from the screen where one hires them, and
    # the title of their game as a wallpaper.
    hire = Image.open(folder / 'hire.png').convert('RGB')
    for name, turn, place in (('binnibon', 4.0, HIRED[0]), ('gomez', -9.5, HIRED[1])):
        left, top, right, bottom = place
        around = hire.crop((left - 60, top - 60, right + 60, bottom + 60)).rotate(turn, Image.BICUBIC)
        face = around.crop((60, 60, 60 + right - left, 60 + bottom - top))
        face.resize((96, 96), Image.LANCZOS).save(TEXTURES / f'friend_{name}_photo.png', optimize=True)
    make_hero_photos()
    title = picture('background822').crop((326, 0, 689, 482))
    title.resize((214, 284), Image.LANCZOS).save(TEXTURES / 'phone_miami.png', optimize=True)


if __name__ == '__main__':
    main()
