"""Takes the health packs, the stars and the body armour of Crimelife 2 out of the game.

    python3 -I tools/crimelife2/make_pickups.py

`healthpak` (323) draws a box with `d3d_draw_block(-5,-5,0,5,5,8, ..)` and
`want_star` (2611) the model `star.mod`; `body_armor` (2614) is `shld.mod`. All
turn as they stand. Taking one plays sound 10. Writes

    assets/models/cl2_healthpack.mod, cl2_star.mod, cl2_armor.mod
    assets/textures/cl2_pickup_health.png, cl2_pickup_star.png,
        cl2_pickup_armor.png
    assets/audio/pickups/take.wav

`make_torina.py` puts where they are in `places.tsv`.
"""
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from make_arrival import save  # noqa: E402
from shapes import block, model  # noqa: E402

HEALTH, STAR, ARMOR = 181, 659, 660
SOUND = 10


def main(game=None):
    game = game or gm7.load()
    data, textures = gm7.CRIMELIFE2 / 'DATA', gm7.ASSETS / 'textures'
    save('cl2_healthpack', block(-5, -5, 0, 5, 5, 8))
    save('cl2_star', model(data / 'star.mod'))
    save('cl2_armor', model(data / 'shld.mod'))
    for background, name in ((HEALTH, 'health'), (STAR, 'star'), (ARMOR, 'armor')):
        # None of the backgrounds is transparent.
        picture = gm7.picture(game['backgrounds'][background]['image']).convert('RGB')
        picture.save(textures / f'cl2_pickup_{name}.png', optimize=True)
    folder = gm7.ASSETS / 'audio/pickups'
    folder.mkdir(exist_ok=True)
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', '-', '-ar', '44100',
                    '-c:a', 'pcm_s16le', str(folder / 'take.wav')],
                   input=game['sounds'][SOUND]['data'], check=True)
    print('the health pack, the star, the armour and the sound of taking them')


if __name__ == '__main__':
    main()
