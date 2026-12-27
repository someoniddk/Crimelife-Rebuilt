"""What the ground is made of, read off the pictures of the two town maps.

    python3 -I tools/make_ground.py

Writes assets/ground_seaside.txt and assets/ground_torina.txt: the size of a
cell and the corner of the first one in room coordinates, then a line for each
row of cells, as runs of `s` (sand), `g` (grass) and `h` (hard, or nothing).
`src/ground.rs` reads them; vehicles raise dust where they are soft.
"""
from collections import Counter
from itertools import groupby
from pathlib import Path

from PIL import Image

ASSETS = Path(__file__).resolve().parent.parent / 'assets'
CELL = 4
# Name, units a pixel, room coordinates of the first pixel (`src/townmap.rs`;
# those of Torina City start at its own corner).
TOWNS = (('seaside', 'town_map', 9, (-900, -945)), ('torina', 'torina_map', 11, (0, 0)))


def kind(colour):
    red, green, blue = colour
    if red > 140 and red - blue > 35 and red - green > 12:
        return 's'
    if green > red and green - blue > 18:
        return 'g'
    return 'h'


def main():
    for town, picture, scale, corner in TOWNS:
        image = Image.open(ASSETS / f'textures/{picture}.png').convert('RGB')
        pixels = image.load()
        rows = []
        for top in range(0, image.height - CELL + 1, CELL):
            row = [Counter(kind(pixels[left + x, top + y]) for x in range(CELL)
                           for y in range(CELL)).most_common(1)[0][0]
                   for left in range(0, image.width - CELL + 1, CELL)]
            rows.append(''.join(f'{len(list(run))}{what}' for what, run in groupby(row)))
        head = f'{CELL * scale} {corner[0]} {corner[1]}'
        (ASSETS / f'ground_{town}.txt').write_text('\n'.join([head, *rows]) + '\n')
        print(town, len(rows), 'rows')


if __name__ == '__main__':
    main()
