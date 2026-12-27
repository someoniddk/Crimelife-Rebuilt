"""Takes Torina City, the town of Crimelife 2, out of the game.

    python3 -I tools/crimelife2/make_torina.py

Every object of the room `City1` runs its own create and draw events with the
camera close by, and what it draws is kept as it is. Writes

    assets/torina/city.bin     triangles in the order the original draws them
    assets/torina/lamp_*.bin   the light poles, which can be knocked over
    assets/torina/places.tsv   what is solid, and where people, cars and pick-ups are
    assets/textures/cl2_*.png the pictures on them
    assets/textures/torina_*map.png the town from above
"""
import struct
import sys
from collections import Counter
from math import cos, radians, sin
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from gml import OUTLINE, Thing, World  # noqa: E402

CITY = 359
SOLID, LAMP, PARKED, TRAFFIC = 282, 2099, 422, 2366
PEOPLE = 2239
# Pick-ups, doors, balls, the sky, the interface, and the bus of the intro.
SKIP = {289, 307, 323, 2251, 2252, 2291, 2296, 2395, 2459, 2466, 2504, 2505, 2513, 2572,
        2611, 2614, 2651, 2672, 2364, 2375}
# Arrows on the plan of the room turn what they touch.
TURNS = {2200: 0, 2201: 270, 2202: 180, 2203: 90, 2276: 0, 2277: 270, 2278: 180, 2279: 90}
# Parked vehicles that can be driven, made by `make_vehicles.py`. The boats and
# the helicopter stay where they are.
CARS = {955: 'buick', 2178: 'boxtruck', 2187: 'h2', 2523: 'police', 2545: 'chopper',
        2558: 'rio', 2575: 'pickup', 2582: 'ambulance', 2686: 'mustang', 2293: 'schoolbus',
        2593: 'forklift', 2471: 'bus'}
# What lies about, and the weapons of Crimelife 3 that come closest.
GUNS = {2358: 'pistol', 2359: 'uzi', 2360: 'sniper', 2361: 'mk23', 2536: 'shotgun',
        2618: 'rpg', 2620: 'ak47'}
# Shapes that are drawn in a colour alone.
PLAIN = ('plain',)
# Doors into the rooms of `make_rooms.py`, and where their markers put whoever
# comes out: `action_move_to(..) REL @-2`.
# The bus stops at `house2enter`, by the museum: that house is the player's
# home. The one of `house1enter`, near the cinema, is for sale.
DOORS = {2466: ('home', -28, 0), 2291: ('house2', 0, -28), 2459: ('museum', 0, -28),
         2672: ('bowling', -28, 0), 2513: ('weapons', 0, -28), 2395: ('cinema', 0, -28)}
# Health packs, the star that takes a star of the wanted level away, and
# `cre_star`, which puts a new star where it stands while there is none.
PICKUPS = {323: 'health', 2611: 'star', 2614: 'armor', 2626: 'starmaker'}
# Light poles: `labacolona` with an arm, `labacolona2` with a globe on top, and
# `labacolona3`, twice as large as the first. Cars knock them over, so they are
# not a part of the town. The benches, which have the same parent, are.
LAMPS = {2099: 'arm', 2378: 'globe', 2388: 'tall'}
NORMAL, ADD, SUBTRACT = 0, 1, 3


def mask(game, thing):
    return game['sprites'][thing['mask'] if thing['mask'] >= 0 else thing['sprite']]


def box(game, thing, x, y):
    """Left, top, right and bottom of what a sprite covers."""
    sprite = mask(game, thing)
    return (x + sprite['left'] - sprite['origin_x'], y + sprite['top'] - sprite['origin_y'],
            x + sprite['right'] + 1 - sprite['origin_x'],
            y + sprite['bottom'] + 1 - sprite['origin_y'])


def footprint(sprite):
    """Rectangles that cover what a sprite covers, around its origin.

    The sprites of some buildings are outlines; whatever they close in is solid
    too. Those of the garages are open in front and stay so.
    """
    left, top = sprite['left'], sprite['top']
    wide, high = sprite['right'] + 1 - left, sprite['bottom'] + 1 - top
    whole = [(left, top, left + wide, top + high)]
    if max(wide, high) > 24 and sprite['precise']:
        width, height, pixels = sprite['frames'][0]
        clear = pixels[(height - 1) * width * 4:][:3] if sprite['transparent'] else None
        # A margin all around, from which the outside is filled.
        empty = [[True] * (wide + 2) for _ in range(high + 2)]
        for v in range(high):
            for u in range(wide):
                pixel = pixels[((v + top) * width + u + left) * 4:][:4]
                empty[v + 1][u + 1] = pixel[3] == 0 or pixel[:3] == clear
        outside = [[False] * (wide + 2) for _ in range(high + 2)]
        open_ends = [(0, 0)]
        while open_ends:
            u, v = open_ends.pop()
            if not (0 <= u < wide + 2 and 0 <= v < high + 2):
                continue
            if outside[v][u] or not empty[v][u]:
                continue
            outside[v][u] = True
            open_ends += [(u + 1, v), (u - 1, v), (u, v + 1), (u, v - 1)]
        # Runs of each row, joined with the same runs of the rows above.
        runs, found = {}, []
        for v in range(1, high + 2):
            row, u = [], 0
            while u < wide + 2:
                start = u
                while u < wide + 2 and not outside[v][u]:
                    u += 1
                if u > start:
                    row.append((start - 1, u - 1))
                u += 1
            for run in [run for run in runs if run not in row]:
                found.append((left + run[0], top + runs.pop(run), left + run[1], top + v - 1))
            for run in row:
                runs.setdefault(run, v - 1)
        if found:
            whole = found
    x, y = sprite['origin_x'], sprite['origin_y']
    return [(a - x, b - y, c - x, d - y) for a, b, c, d in whole]


def paint(game, key, mode, colour):
    """A texture with the see-through parts that Game Maker cuts out itself."""
    from PIL import Image, ImageChops
    if key == PLAIN:
        return 'cl2_plain', Image.new('RGBA', (8, 8), 'white')
    if key[0] == 's':
        about = game['sprites'][key[1]]
        image = about['frames'][key[2] % len(about['frames'])]
        name = f'cl2_s{key[1]}_{key[2] % len(about["frames"])}'
    else:
        about = game['backgrounds'][key[1]]
        image = about['image']
        name = f'cl2_b{key[1]}'
    picture = gm7.picture(image)
    if about['transparent'] and picture.getextrema()[3] == (255, 255):
        red, green, blue, _ = picture.getpixel((0, picture.height - 1))
        picture.putdata([(*p[:3], 0) if p[:3] == (red, green, blue) else p
                         for p in picture.getdata()])
    if mode == SUBTRACT:
        # Takes its light away from what is behind it: black, as dense as it
        # was bright.
        tint = Image.new('RGB', picture.size, tuple(colour >> s & 255 for s in (0, 8, 16)))
        light = ImageChops.multiply(picture.convert('RGB'), tint)
        dense = ImageChops.multiply(light.convert('L'), picture.getchannel('A'))
        black = Image.new('L', picture.size)
        picture = Image.merge('RGBA', (black, black, black, dense))
        name += f'_shade{colour:06x}'
    return name, picture


SEA = 58, 84, 112


def plan(folder, shapes, size, scale=11):
    """Pictures of the town from above for the two maps of the game."""
    from PIL import Image
    width, height = size[0] // scale, size[1] // scale
    picture = Image.new('RGB', (width, height), SEA)
    pixels = picture.load()
    tops = [[-99.0] * width for _ in range(height)]
    textures = {}
    for name, shape in shapes:
        if name not in textures:
            image = Image.open(folder / f'{name}.png')
            # About as coarse as the map itself.
            image = image.resize([max(1, side // 8) for side in image.size],
                                 Image.Resampling.BOX)
            textures[name] = image.load(), image.size
        texture, (wide, high) = textures[name]
        for triangle in shape:
            a, b, c = [(x / scale, y / scale, z, u, v) for x, y, z, u, v in triangle]
            twice = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
            if abs(twice) < 1e-6:
                continue
            xs, ys = [max(0, int(min(side))) for side in ((a[0], b[0], c[0]), (a[1], b[1], c[1]))]
            for y in range(ys, min(height, int(max(a[1], b[1], c[1])) + 1)):
                for x in range(xs, min(width, int(max(a[0], b[0], c[0])) + 1)):
                    p = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / twice
                    q = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / twice
                    if min(p, q, 1 - p - q) < 0:
                        continue
                    z, u, v = (p * a[i] + q * b[i] + (1 - p - q) * c[i] for i in (2, 3, 4))
                    if z < tops[y][x]:
                        continue
                    colour = texture[min(wide - 1, int(u % 1 * wide)),
                                     min(high - 1, int(v % 1 * high))]
                    if colour[3] > 100:
                        tops[y][x] = z
                        pixels[x, y] = colour[:3]
    picture.save(folder / 'torina_map.png', optimize=True)
    # The small one is seen from its edges too, so there is more sea around it.
    small = picture.resize((width // 2, height // 2), Image.Resampling.BOX)
    mini = Image.new('RGB', (small.width + 120, small.height + 120), SEA)
    mini.paste(small, (60, 60))
    mini.save(folder / 'torina_minimap.png', optimize=True)


def take(game, world, number, skip=SKIP, people=(PEOPLE,)):
    """What every object of a room draws, and what is solid and where.

    Returns the parts, as (-depth, order, (x, y), look, triangles), and the
    places, as rows of `places.tsv`.
    """
    room = game['rooms'][number]
    objects = game['objects']

    def is_a(number, parent):
        while number in objects:
            if number == parent:
                return True
            number = objects[number]['parent']
        return False

    instances = sorted(room['instances'], key=lambda one: one[3])
    arrows = [(box(game, objects[o], x, y), TURNS[o]) for x, y, o, _, _ in instances if o in TURNS]

    def turned(number, x, y):
        left, top, right, bottom = box(game, objects[number], x, y)
        found = [angle for (a, b, c, d), angle in arrows
                 if a < right and c > left and b < bottom and d > top]
        return found[-1] if found else None

    parts, places = [], []
    for order, (x, y, number, _, _) in enumerate(instances):
        about = objects[number]
        if number in people:
            places.append(('person', x, y))
        if number in GUNS:
            places.append(('gun', GUNS[number], x, y))
        if number in PICKUPS:
            places.append((PICKUPS[number], x, y))
        if number in DOORS:
            name, out_x, out_y = DOORS[number]
            places.append(('door', name, x, y, out_x, out_y))
        if number in skip or not about['visible']:
            continue
        moves = [parent for parent in (SOLID, LAMP, PARKED, TRAFFIC) if is_a(number, parent)]
        # An arrow turns what it touches; anything else keeps the turn its own
        # create event gives it, as the bowling alley, hospital and police do.
        arrow = turned(number, x, y) if moves else None
        angle = arrow or 0
        if number in CARS:
            places.append(('car', CARS[number], x, y, angle))
            continue
        if number in LAMPS:
            places.append(('lamp', LAMPS[number], x, y, angle))
            continue
        thing = Thing(world, {'x': x, 'y': y, 'z': 0, 'direction': 0, 'depth': about['depth'],
                              'sprite_index': about['sprite'], 'image_index': 0})
        world.act(thing, world.events(number, (0, 0)))
        if 'zval' in thing.values:
            # The gates of garages are open while somebody is near.
            thing.values['zval'] = 42
        if arrow is not None:
            thing.values['rotz' if LAMP in moves else 'direction'] = arrow
        world.act(thing, world.events(number, (8, 0)))
        for look, shape in thing.drawn:
            if shape:
                parts.append((-thing.values['depth'], order, (x, y), look, shape))
        if about['solid']:
            # Buildings turn and stretch their sprite in every step.
            for action in world.events(number, (3, 0)):
                if action['function'] == 'action_sprite_transform':
                    world.plain(thing, action)
            wide, high = (thing.values.get(f'image_{axis}scale', 1) for axis in 'xy')
            turn = thing.values.get('rotz', 0) if LAMP in moves else thing.values.get('image_angle', 0)
            c, s = round(cos(radians(turn))), round(sin(radians(turn)))
            height = max((corner[2] for _, shape in thing.drawn for t in shape for corner in t),
                         default=0)
            kind = 'post' if LAMP in moves else 'solid'
            if PARKED in moves:
                # Their sprites do not turn with them.
                seen = [corner for _, shape in thing.drawn for t in shape for corner in t
                        if corner[2] > 2]
                xs, ys, _, _, _ = zip(*seen)
                places.append((kind, min(xs), min(ys), max(xs), max(ys), round(height)))
                continue
            for left, top, right, bottom in footprint(mask(game, about)):
                corners = [(u * wide * c + v * high * s, v * high * c - u * wide * s)
                           for u, v in ((left, top), (right, bottom))]
                xs, ys = zip(*corners)
                places.append((kind, x + min(xs), y + min(ys), x + max(xs), y + max(ys),
                               round(height)))
    parts.sort(key=lambda part: part[:2])
    return parts, places


def write(game, parts, path, looks, made):
    """Writes the triangles of `parts` in the format of `city.bin`, and the
    pictures they need that are not yet in `made`. Returns the opaque shapes."""
    folder = gm7.ASSETS / 'textures'
    rows, drawn, used = [], [], {}
    for _, order, (x, y), (texture, colour, alpha, mode), shape in parts:
        if not isinstance(texture, tuple):
            texture = PLAIN
        key = texture, colour, round(alpha, 2), mode
        if key not in looks:
            # The outline flag of `gml.OUTLINE` changes how it is drawn, not
            # its picture.
            name, picture = paint(game, texture, mode & ~OUTLINE, colour)
            if name not in made:
                picture.save(folder / f'{name}.png', optimize=True)
                made.add(name)
            if mode & ~OUTLINE == SUBTRACT:
                colour = 0xffffff
            looks[key] = (name, colour, alpha, mode)
        if key not in used:
            used[key] = len(used)
        corners = [corner for triangle in shape for corner in triangle]
        if mode == NORMAL and alpha > 0.9:
            drawn.append((looks[key][0], shape))
        rows.append(struct.pack('<II2f', used[key], len(shape), x, y)
                    + b''.join(struct.pack('<5f', *corner) for corner in corners))
    with open(path, 'wb') as out:
        out.write(b'TORINA1\0' + struct.pack('<II', len(used), len(rows)))
        for key in used:
            name, colour, alpha, mode = looks[key]
            out.write(struct.pack('<B', len(name)) + name.encode() + struct.pack(
                '<5B', colour & 255, colour >> 8 & 255, colour >> 16 & 255,
                max(0, min(255, round(alpha * 255))), mode))
        out.write(b''.join(rows))
    return drawn


def main():
    game = gm7.load()
    world = World(game, gm7.CRIMELIFE2 / 'DATA')
    room = game['rooms'][CITY]
    parts, places = take(game, world, CITY)
    folder = gm7.ASSETS / 'textures'
    for old in folder.glob('cl2_*.png'):
        old.unlink()
    target = gm7.ASSETS / 'torina'
    target.mkdir(exist_ok=True)
    looks, made = {}, set()
    drawn = write(game, parts, target / 'city.bin', looks, made)
    plan(folder, drawn, (room['width'], room['height']))
    # The insides of the buildings share the pictures of the town.
    import make_rooms
    make_rooms.main(game, world, looks, made)
    for number, name in LAMPS.items():
        make_rooms.alone(game, world, number, target / f'lamp_{name}.bin', looks, made)
    import make_arrival
    make_arrival.main(game)
    # Its pictures are `cl2_*` too, which were all cleared above.
    import make_flamethrower
    make_flamethrower.main()
    # The cars and the motorbike that are parked here, and those that drive by.
    import make_vehicles
    make_vehicles.main(game)
    import make_dust
    make_dust.main(game)
    import make_pickups
    make_pickups.main(game)
    sea = game['objects'][2252]['sprite']
    paint(game, ('s', sea, 0), NORMAL, 0)[1].save(folder / f'cl2_s{sea}_0.png', optimize=True)
    # The arcade machine of the cinema, with a world of its own, so that its
    # dice leave everything above as it was.
    import make_sheepway
    make_sheepway.main(game, None, looks, made)
    with open(target / 'places.tsv', 'w') as out:
        out.write('# What stands where in Torina City; see tools/crimelife2/make_torina.py\n')
        for place in places:
            out.write('\t'.join(f'{v:g}' if isinstance(v, float) else str(v) for v in place) + '\n')
    count = sum(len(shape) for *_, shape in parts)
    print(len(parts), 'parts,', count, 'triangles,', len(looks), 'looks')
    print(Counter(place[0] for place in places))


if __name__ == '__main__':
    main()
