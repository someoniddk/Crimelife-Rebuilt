"""Takes the insides of Torina City's buildings out of Crimelife 2.

    python3 -I tools/crimelife2/make_torina.py

runs this too, after the town, as the rooms share its pictures. Writes, for
each room, `assets/torina/rooms/<name>.bin` in the format of `city.bin` and
`<name>.tsv`: what is solid and where the player starts, leaves, saves,
changes clothes and bowls. What moves in the game of bowling is drawn once
around its own middle: `pin.bin`, `ball.bin` and `arrow.bin`; the game is
played inside `alley.bin`, a copy of the bowling alley.
"""
from collections import Counter

import gm7
from gml import Thing
from make_torina import SKIP, take, write

# Number of the room in the original, and its name here.
ROOMS = {360: 'home', 375: 'house2', 374: 'museum', 388: 'bowling', 387: 'lane', 367: 'cinema'}
# Markers drawn by the game itself, and what moves in the bowling game.
MARKERS = {'retrn1stcity': 'exit', 'wardrbenter': 'wardrobe', 'bowlplay': 'bowl',
           'character': 'start', 'bed': 'bed', 'ballbowlng': 'ball', 'visview': 'view'}
MOVING = {'character', 'retrn1stcity', 'wardrbenter', 'bowlplay', 'inHousepar',
          'ortho_drawer', 'cambowl', 'ballbowlng', 'vispath', 'visview', 'object2667',
          'object2700'}
PEOPLE = {'pedman1': 'man', 'pedwoman1': 'woman'}


def alone(game, world, number, path, looks, made):
    """What one object draws, around its own place: for all that moves."""
    about = game['objects'][number]
    one = Thing(world, {'x': 0, 'y': 0, 'z': 0, 'direction': 0, 'depth': about['depth'],
                        'sprite_index': about['sprite'], 'image_index': 0})
    world.act(one, world.events(number, (0, 0)))
    one.values.update({'x': 0, 'y': 0, 'z': 0, 'direction': 0, 'rotation': 0,
                       'rotx': 0, 'roty': 0, 'rotz': 0})
    world.act(one, world.events(number, (8, 0)))
    if not one.drawn:
        # Game Maker draws the sprite itself, flat on the ground.
        one.sprite(about['sprite'], 0, 0, 0, 1, 1, 0, 0xffffff, 1)
    parts = [(0, order, (0, 0), look, shape)
             for order, (look, shape) in enumerate(one.drawn) if shape]
    write(game, parts, path, looks, made)
    print(path.stem, sum(len(shape) for *_, shape in parts), 'triangles')


def main(game, world, looks, made):
    objects = game['objects']
    named = {about['name']: number for number, about in objects.items()}
    target = gm7.ASSETS / 'torina' / 'rooms'
    target.mkdir(parents=True, exist_ok=True)
    for number, name in ROOMS.items():
        room = game['rooms'][number]
        skip = set(SKIP) | {named[thing] for thing in MOVING | set(PEOPLE)}
        if name == 'lane':
            # The pins of the game fall over; those in the hall stand still.
            skip.add(named['korina'])
        parts, places = take(game, world, number, skip=skip, people=())
        write(game, parts, target / f'{name}.bin', looks, made)
        for x, y, thing, _, _ in room['instances']:
            what = objects[thing]['name']
            if what in MARKERS:
                places.append((MARKERS[what], x, y))
            if what in PEOPLE:
                places.append(('person', PEOPLE[what], x, y))
            if what == 'korina' and name == 'lane':
                places.append(('pin', x, y))
        with open(target / f'{name}.tsv', 'w') as out:
            out.write(f'# {room["name"]} of Crimelife 2, {room["width"]} by {room["height"]}; '
                      'see tools/crimelife2/make_rooms.py\n')
            out.write(f'size\t{room["width"]}\t{room["height"]}\n')
            covered = any('skepi' in objects[thing]['name'] for _, _, thing, _, _ in room['instances'])
            if not covered:
                # Above the walls one sees the colour of the room, as nothing
                # else is drawn there.
                top = max(corner[2] for *_, shape in parts for t in shape for corner in t)
                out.write(f'cover\t{top:g}\t{room["colour"]:06x}\n')
            for place in places:
                out.write('\t'.join(f'{v:g}' if isinstance(v, float) else str(v)
                                    for v in place) + '\n')
        count = sum(len(shape) for *_, shape in parts)
        print(name, len(parts), 'parts,', count, 'triangles;',
              dict(Counter(place[0] for place in places)))
    for name, thing in (('pin', 'korina'), ('ball', 'ballbowlng'), ('arrow', 'object2667')):
        alone(game, world, named[thing], target / f'{name}.bin', looks, made)
    alley(game, world, named, target, looks, made)


def alley(game, world, named, target, looks, made):
    """Room 387 of the original is a lane with the colour of the room all
    around it. The game is played in a copy of the bowling alley instead,
    `alley.bin`: all of room 388 but its pins and people, moved so that its
    middle lane lies on the lane of room 387. `lane.tsv` says how far."""
    lanes = named['object2665']
    def spots(number, thing):
        return [(x, y) for x, y, kind, _, _ in game['rooms'][number]['instances'] if kind == thing]
    ball = spots(387, named['ballbowlng'])[0]
    pins = spots(388, named['korina'])
    middle = sum(x for x, _ in pins) / len(pins)
    played = min(spots(387, lanes), key=lambda spot: abs(spot[0] - ball[0]))
    copied = min(spots(388, lanes), key=lambda spot: abs(spot[0] - middle))
    skip = set(SKIP) | {named[thing] for thing in MOVING | set(PEOPLE) | {'korina'}}
    parts, _ = take(game, world, 388, skip=skip, people=())
    write(game, parts, target / 'alley.bin', looks, made)
    shift = (played[0] - copied[0], played[1] - copied[1])
    with open(target / 'lane.tsv', 'a') as out:
        out.write(f'alley\t{shift[0]:g}\t{shift[1]:g}\n')
    print('alley', len(parts), 'parts, moved by', shift)
