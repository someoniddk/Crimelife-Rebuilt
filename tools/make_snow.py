#!/usr/bin/env python3
"""Lays snow on the ground of both towns.

    python3 tools/make_snow.py

The original lets snow fall from the 25th to the 29th of December, but its
ground stays green. This makes a snowed-in copy of every picture that lies on
the ground, `assets/textures/snow/<the same name>.png`, which `src/winter.rs`
puts in its place while it snows. Run it from the project directory, and again
whenever `make_torina.py` has changed the pictures.

Every pixel is changed on its own, by its colour alone, so that pictures which
repeat still meet without a seam.
"""
from pathlib import Path
from statistics import median

from PIL import Image

TEXTURES = Path("assets/textures")
SNOW = (236, 241, 248)

# How much of a surface the snow hides, and how much more of it lies on the
# light parts than in the dark gaps between them.
GRASS = (0.90, 0.10)
SAND = (0.88, 0.06)
EARTH = (0.84, 0.12)
TRACK = (0.62, 0.16)
GRAVEL = (0.60, 0.20)
PAVING = (0.62, 0.12)
WOOD = (0.55, 0.12)
ROCK = (0.34, 0.22)
# Cars keep the roads nearly clear, and their lines can be seen.
ROAD = (0.34, 0.10)

WHOLE = None
# The sheets of Crimelife 3 hold several surfaces: left, top, right, bottom.
SHEETS = {
    "b_back_roads1": [
        (PAVING, WHOLE),
        (ROAD, (0, 0, 247, 255)),
        (SAND, (0, 255, 247, 512)),
        (GRASS, (247, 0, 512, 431)),
    ],
    "b_back_roads2": [
        (TRACK, WHOLE),
        (EARTH, (0, 0, 256, 256)),
        (GRAVEL, (0, 256, 258, 512)),
        (ROCK, (258, 220, 512, 476)),
    ],
    "b_background1424": [
        (TRACK, WHOLE),
        (EARTH, (0, 0, 128, 128)),
        (PAVING, (128, 0, 256, 128)),
        (GRAVEL, (0, 128, 128, 256)),
        (GRASS, (128, 128, 256, 256)),
        (GRAVEL, (0, 256, 258, 512)),
        (ROAD, (258, 264, 497, 512)),
    ],
    "b_back_floor1": [(PAVING, WHOLE)],
}
# Those of Crimelife 2 are one surface each: what lies flat in Torina City.
# Lines painted on the ground and drains are left as they are.
TILES = {
    GRASS: [196, 2446],
    EARTH: [200, 203, 2177, 2457],
    TRACK: [2443],
    WOOD: [2245],
    PAVING: [2119, 2127, 2128, 2129, 2159, 2160, 2161, 2162, 2163, 2166, 2170, 2173, 2246, 2318],
    ROAD: [215, 224, 2120, 2121, 2122, 2123, 2124, 2126, 2190, 2191, 2192, 2193, 2194, 2377, 2378,
           2428, 2429, 2430, 2431, 2432, 2433, 2435, 2459, 2464],
}


def light(pixel):
    return 0.30 * pixel[0] + 0.59 * pixel[1] + 0.11 * pixel[2]


def grassy(pixel):
    """From 0 to 1: grass that grows at the edge of something else."""
    red, green, blue = pixel[:3]
    return min(1.0, max(0.0, min((green - red + 4) / 8.0, (green - blue * 1.3) / 12.0)))


def snowed(pixel, surface, middle):
    contrast = min(1.0, max(-1.0, (light(pixel) - middle) / 45.0))
    cover, more = surface
    cover += more * contrast
    green = grassy(pixel)
    cover += (GRASS[0] + GRASS[1] * contrast - cover) * green
    if surface is ROAD and max(pixel[:3]) - min(pixel[:3]) > 40:
        cover *= 0.5
    cover = min(0.97, max(0.0, cover))
    shade = 1.0 + 0.05 * contrast
    # Blades under the snow are pale, or a lawn of them would look like mint.
    grey = light(pixel)
    pale = [base + (grey - base) * 0.6 * green for base in pixel[:3]]
    mixed = (
        round(min(255.0, base * (1.0 - cover) + snow * shade * cover))
        for base, snow in zip(pale, SNOW)
    )
    return (*mixed, pixel[3])


def cover(name, surfaces):
    image = Image.open(TEXTURES / f"{name}.png").convert("RGBA")
    result = image.copy()
    for surface, box in surfaces:
        box = box or (0, 0, *image.size)
        part = image.crop(box)
        data = part.tobytes()
        pixels = [tuple(data[at:at + 4]) for at in range(0, len(data), 4)]
        seen = [light(pixel) for pixel in pixels if pixel[3] > 0]
        middle = median(seen) if seen else 0.0
        known = {pixel: snowed(pixel, surface, middle) for pixel in set(pixels)}
        part.putdata([known[pixel] for pixel in pixels])
        result.paste(part, box[:2])
    result.save(TEXTURES / "snow" / f"{name}.png", optimize=True)


def main():
    (TEXTURES / "snow").mkdir(exist_ok=True)
    sheets = dict(SHEETS)
    for surface, numbers in TILES.items():
        sheets |= {f"cl2_s{number}_0": [(surface, WHOLE)] for number in numbers}
    for old in (TEXTURES / "snow").glob("*.png"):
        if old.stem not in sheets:
            old.unlink()
    for name, surfaces in sheets.items():
        cover(name, surfaces)
    print(f"{len(sheets)} pictures")


if __name__ == "__main__":
    main()
