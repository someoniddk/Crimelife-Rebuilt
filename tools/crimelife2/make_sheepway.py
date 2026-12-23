"""Takes Sheepway 3D, the game of the arcade machine in Torina City's cinema,
out of Crimelife 2.

    python3 -I tools/crimelife2/make_sheepway.py

runs alone, and `make_torina.py` runs it too, as its pictures are `cl2_*`.
Writes into `assets/torina/sheepway/`:

    level1.bin .. level4.bin   what stands still in rooms 368, 370, 371, 372
    level1.tsv .. level4.tsv   what is solid there, the sheep, the pens, the
                               vehicles and the markers that drive them
    sheep_0.bin .. sheep_4.bin the sheep, its legs `zup` 0 to 4 apart
    penned.bin                 `stpdsheep`, a sheep in its pen
    car_0..3, taxi_0..3, truck_0..3.bin   the vehicles in their four paints,
                               facing up
    pen.bin heart.bin blood.bin hoof.bin  a pen, the extra life, blood, a hoofprint

Each moving thing is drawn around its own place, facing east but for the
vehicles. The pictures of the title and the lives go into `assets/textures/`
as `cl2_sheepway_*.png` (the table of high scores has the grass, `cl2_b570`);
the sounds into `assets/audio/sheepway/`, and the music, a MIDI file, is
played with ../gm.sf2 as the bus's music is.

Black shells drawn with `d3d_set_hidden(false)`, which make outlines, carry
`gml.OUTLINE` in their mode.
"""
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from gml import Thing, World  # noqa: E402
from make_arrival import SOUNDFONT, play_midi  # noqa: E402
from make_rooms import alone  # noqa: E402
from make_torina import box, take, write  # noqa: E402

# The title, then the levels in the order of the rooms of the game.
TITLE = 369
LEVELS = [368, 370, 371, 372]
# The camera, the sheep, the vehicles and their markers, the pens, the score
# and the maker of extra lives: they move, or are not drawn by themselves.
MOVING = {'camera', 'Sheep', 'object4', 'object13', 'object14', 'object5', 'object6',
          'object7', 'object8', 'object15', 'object23', 'object27'}
VEHICLES = {'object4': 'car', 'object13': 'taxi', 'object14': 'truck'}
# `object5` sends a vehicle up, `object6` down; `object7` and `object8` put
# it back at the other end.
MARKERS = {'object5': 'up', 'object6': 'down', 'object7': 'top', 'object8': 'bottom'}
SOUNDS = {214: 'hit', 215: 'horn', 217: 'life', 218: 'over', 219: 'pen'}
MUSIC = 216
PICTURES = {'sprite19': 'title', 'sprite20': 'logo', 'sprite21': 'press', 'sprite22': 'life'}


def drawn(game, world, number, path, looks, made, values):
    """`alone`, with some values of the object set before it is drawn."""
    about = game['objects'][number]
    one = Thing(world, {'x': 0, 'y': 0, 'z': 0, 'direction': 0, 'depth': about['depth'],
                        'sprite_index': about['sprite'], 'image_index': 0})
    world.act(one, world.events(number, (0, 0)))
    one.values.update({'x': 0, 'y': 0, 'z': 0, 'direction': 0, **values})
    world.act(one, world.events(number, (8, 0)))
    parts = [(0, order, (0, 0), look, shape)
             for order, (look, shape) in enumerate(one.drawn) if shape]
    write(game, parts, path, looks, made)


def picture(game, sprite, frame):
    """A frame of a sprite, with the colour that Game Maker leaves out cut out."""
    about = game['sprites'][sprite]
    image = gm7.picture(about['frames'][frame])
    if about['transparent']:
        clear = image.getpixel((0, image.height - 1))[:3]
        image.putdata([(*p[:3], 0) if p[:3] == clear else p for p in image.getdata()])
    return image


def main(game=None, world=None, looks=None, made=None):
    game = game or gm7.load()
    world = world or World(game, gm7.CRIMELIFE2 / 'DATA')
    looks = {} if looks is None else looks
    made = set() if made is None else made
    objects = game['objects']
    named = {about['name']: number for number, about in objects.items()}
    target = gm7.ASSETS / 'torina' / 'sheepway'
    target.mkdir(parents=True, exist_ok=True)

    for level, number in enumerate(LEVELS, start=1):
        room = game['rooms'][number]
        skip = {named[name] for name in MOVING}
        parts, places = take(game, world, number, skip=skip, people=())
        write(game, parts, target / f'level{level}.bin', looks, made)
        rows = [('size', room['width'], room['height']), ('colour', f'{room["colour"]:06x}')]
        for x, y, thing, _, _ in room['instances']:
            name = objects[thing]['name']
            if objects[thing]['solid'] and thing not in skip:
                # The box of the sprite, which is all the sheep bumps into: the
                # blocks have dotted sprites, whose dots Game Maker tests one
                # by one, so closely that they are as good as whole.
                rows.append(('solid', *box(game, objects[thing], x, y)))
            if name == 'Sheep':
                rows.append(('sheep', x, y))
            elif name == 'object15':
                rows.append(('pen', x, y))
            elif name in VEHICLES:
                rows.append(('vehicle', VEHICLES[name], x, y))
            elif name in MARKERS:
                rows.append(('marker', MARKERS[name], x, y))
            elif name == 'object27':
                rows.append(('hearts', x, y))
        with open(target / f'level{level}.tsv', 'w') as out:
            out.write(f'# {room["name"]} of Crimelife 2, level {level} of Sheepway 3D; '
                      'see tools/crimelife2/make_sheepway.py\n')
            for row in rows:
                out.write('\t'.join(f'{v:g}' if isinstance(v, float) else str(v) for v in row) + '\n')
        print(f'level{level}', len(parts), 'parts,', len(rows), 'rows')

    for zup in range(5):
        drawn(game, world, named['Sheep'], target / f'sheep_{zup}.bin', looks, made, {'zup': zup})
    # `stpdsheep` faces west from its create event; here it faces east like
    # the rest, and the game turns it.
    drawn(game, world, named['stpdsheep'], target / 'penned.bin', looks, made, {})
    for name, kind in VEHICLES.items():
        for paint in range(4):
            # Facing up, direction 90: their shadows do not turn with them,
            # and are the same seen from either end.
            drawn(game, world, named[name], target / f'{kind}_{paint}.bin', looks, made,
                  {'tex': paint, 'direction': 90})
    for name, file in (('object15', 'pen'), ('object28', 'heart'), ('object18', 'blood'),
                       ('object19', 'hoof')):
        alone(game, world, named[name], target / f'{file}.bin', looks, made)

    textures = gm7.ASSETS / 'textures'
    sprites = {about['name']: number for number, about in game['sprites'].items()}
    for sprite, name in PICTURES.items():
        frames = game['sprites'][sprites[sprite]]['frames']
        for frame in range(len(frames)):
            suffix = f'_{frame}' if len(frames) > 1 else ''
            picture(game, sprites[sprite], frame).save(
                textures / f'cl2_sheepway_{name}{suffix}.png', optimize=True)

    folder = gm7.ASSETS / 'audio' / 'sheepway'
    folder.mkdir(parents=True, exist_ok=True)
    for number, name in SOUNDS.items():
        subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', '-', '-ar', '44100',
                        '-c:a', 'pcm_s16le', str(folder / f'{name}.wav')],
                       input=game['sounds'][number]['data'], check=True,
                       stderr=subprocess.DEVNULL)
    play_midi(game['sounds'][MUSIC]['data'], SOUNDFONT, folder / 'music.ogg')
    print('Sheepway 3D:', len(LEVELS), 'levels, the sheep, the vehicles,', len(SOUNDS),
          'sounds and the music')


if __name__ == '__main__':
    main()
