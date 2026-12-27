"""Takes what the tyres of Crimelife 2 leave behind out of the game.

    python3 -I tools/crimelife2/make_dust.py

`objSmokeSand` (2333) draws the pictures of sprite 2233, `objSmoke1` (2224)
those of `texFire` (2144), and the skid marks (959) are sprite 2833: two tyres
side by side, wearing off over eleven frames. One tyre is kept of it, as every
vehicle has its wheels elsewhere. `bloodfnl` (2503) lays `texFire` in red on
the ground; its grey rim would show there, so only its shape and grain stay,
and of the same picture there is a white one for snow.
Writes

    assets/textures/cl2_dust_0..2.png, cl2_puff_0..2.png, cl2_blood_0..2.png,
    cl2_snow_0..2.png, cl2_skid_0..10.png
"""
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402

DUST, PUFF, SKID = 2233, 2144, 881


def main(game=None):
    game = game or gm7.load()
    textures = gm7.ASSETS / 'textures'
    for sprite, name in ((DUST, 'dust'), (PUFF, 'puff')):
        for number, frame in enumerate(game['sprites'][sprite]['frames']):
            gm7.picture(frame).convert('RGBA').save(textures / f'cl2_{name}_{number}.png', optimize=True)
    for number, frame in enumerate(game['sprites'][PUFF]['frames']):
        shape = gm7.picture(frame).convert('RGBA')
        white = shape.convert('L').point([205 + value // 6 for value in range(256)])
        snow = Image.merge('RGBA', (white, white, white, shape.getchannel('A')))
        snow.save(textures / f'cl2_snow_{number}.png', optimize=True)
        grain = shape.convert('L').point([105 + value // 5 for value in range(256)])
        none = Image.new('L', shape.size)
        blood = Image.merge('RGBA', (grain, none, none, shape.getchannel('A')))
        blood.save(textures / f'cl2_blood_{number}.png', optimize=True)
    for number, frame in enumerate(game['sprites'][SKID]['frames']):
        marks = gm7.picture(frame).convert('RGBA')
        half = marks.crop((0, 0, marks.width, marks.height // 2))
        if number == 0:
            _, top, _, bottom = half.getchannel('A').getbbox()
        half.crop((0, top, marks.width, bottom)).save(textures / f'cl2_skid_{number}.png', optimize=True)
    print('dust, snow, puffs of smoke, spots of blood and skid marks')


if __name__ == '__main__':
    main()
