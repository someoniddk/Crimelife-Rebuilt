"""Takes the insides of Devit City's buildings out of Crimelife 2.

    python3 -I tools/crimelife2/make_devit.py

runs this too, after the town, as the rooms share its pictures. Writes, for
each room, `assets/devit/rooms/<name>.bin` in the format of `city.bin` and
`<name>.tsv`: what is solid and where the player starts, leaves, saves,
changes clothes and bowls. What moves in the game of bowling is drawn once
around its own middle: `pin.bin`, `ball.bin` and `arrow.bin`.
"""
from collections import Counter

import gm7
from gml import Thing
from make_devit import SKIP, take, write

# Number of the room in the original, and its name here.
ROOMS = {360: 'home', 375: 'house2', 374: 'museum', 388: 'bowling', 387: 'lane'}
# Markers drawn by the game itself, and what moves in the bowling game.
MARKERS = {'retrn1stcity': 'exit', 'wardrbenter': 'wardrobe', 'bowlplay': 'bowl',
           'character': 'start', 'bed': 'bed', 'ballbowlng': 'ball', 'visview': 'view'}
MOVING = {'character', 'retrn1stcity', 'wardrbenter', 'bowlplay', 'inHousepar',
          'ortho_drawer', 'cambowl', 'ballbowlng', 'vispath', 'visview', 'object2667',
          'object2700'}
PEOPLE = {'pedman1': 'man', 'pedwoman1': 'woman'}


def main(game, world, looks, made):
    objects = game['objects']
    named = {about['name']: number for number, about in objects.items()}
    target = gm7.ASSETS / 'devit' / 'rooms'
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
        number = named[thing]
        about = objects[number]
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
        write(game, parts, target / f'{name}.bin', looks, made)
        print(name, sum(len(shape) for *_, shape in parts), 'triangles')
