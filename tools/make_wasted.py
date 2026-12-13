#!/usr/bin/env python3
"""Draws what lies over the screen when the player dies.

Writes wasted.png (the word, worn and scratched), film_vignette.png (dark
edges) and film_grain.png to assets/textures. The letters come from Noto Sans,
which is free to use (SIL Open Font License).
Run it from the project directory: python3 tools/make_wasted.py
"""
import random

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

TEXTURES = "assets/textures/"
FONT = "/usr/share/fonts/google-noto/NotoSans-ExtraCondensedBlack.ttf"
SIZE = (1024, 300)
random.seed(3)


def noise(size, cell):
    """Clouds of grey with spots about `cell` pixels wide."""
    small = (size[0] // cell + 2, size[1] // cell + 2)
    grid = Image.new("L", small)
    grid.putdata([random.randrange(256) for _ in range(small[0] * small[1])])
    return grid.resize(size, Image.BICUBIC)


def word():
    font = ImageFont.truetype(FONT, 250)
    letters = Image.new("L", SIZE, 0)
    draw = ImageDraw.Draw(letters)
    gap = 14
    widths = [draw.textlength(letter, font=font) for letter in "WASTED"]
    x = (SIZE[0] - sum(widths) - gap * 5) / 2
    for letter, width in zip("WASTED", widths):
        draw.text((x, SIZE[1] / 2 + random.uniform(-3, 3)), letter, font=font, fill=255, anchor="lm")
        x += width + gap

    # Ragged edges: blur them and cut them off along a noisy line.
    soft = letters.filter(ImageFilter.GaussianBlur(2.2))
    rough = ImageChops.add(soft, noise(SIZE, 4), scale=2)
    shape = rough.point(lambda value: max(0, min(255, (value - 136) * 14)))
    shape = ImageChops.multiply(shape, soft.point(lambda value: 255 if value > 70 else 0))

    # Flakes that have come off, and scratches across everything.
    worn = ImageChops.add(noise(SIZE, 26), noise(SIZE, 6), scale=2)
    shape = ImageChops.multiply(shape, worn.point(lambda value: max(0, min(255, (value - 60) * 16))))
    scratches = Image.new("L", SIZE, 255)
    draw = ImageDraw.Draw(scratches)
    for _ in range(46):
        x, y = random.uniform(0, SIZE[0]), random.uniform(0, SIZE[1])
        length, slope = random.uniform(30, 210), random.uniform(-0.35, 0.1)
        draw.line((x, y, x + length, y + length * slope), fill=random.choice((0, 60, 120)), width=1)
    shape = ImageChops.multiply(shape, scratches)

    # Dried blood: darker towards the bottom and in blotches.
    tint = Image.new("RGB", SIZE)
    blotches = noise(SIZE, 44).load()
    pixels = tint.load()
    for y in range(SIZE[1]):
        for x in range(SIZE[0]):
            light = 1.0 - 0.45 * y / SIZE[1] - 0.25 * blotches[x, y] / 255
            pixels[x, y] = (int(205 * light), int(22 * light), int(16 * light))

    # A black shadow keeps it readable on any ground.
    glow = letters.filter(ImageFilter.GaussianBlur(9)).point(lambda value: int(value * 0.75))
    alpha = ImageChops.lighter(shape, glow)
    picture = Image.composite(tint, Image.new("RGB", SIZE), shape)
    picture.putalpha(alpha)
    picture.save(TEXTURES + "wasted.png")


def vignette():
    width, height = 256, 192
    picture = Image.new("RGBA", (width, height))
    pixels = picture.load()
    for y in range(height):
        for x in range(width):
            dx, dy = (x + 0.5) / width * 2 - 1, (y + 0.5) / height * 2 - 1
            edge = max(0.0, min(1.0, ((dx * dx + dy * dy) ** 0.5 - 0.35) / 0.95))
            # White, so that the game can give it any colour.
            pixels[x, y] = (255, 255, 255, int(255 * edge * edge * (3 - 2 * edge)))
    picture.save(TEXTURES + "film_vignette.png")


def grain():
    size = 256
    picture = Image.new("RGBA", (size, size))
    speck = []
    for _ in range(size * size):
        value = random.gauss(0, 1)
        speck.append((255, 255, 255) + (min(255, int(abs(value) * 70)),) if value > 0
                     else (0, 0, 0) + (min(255, int(abs(value) * 90)),))
    picture.putdata(speck)
    picture.save(TEXTURES + "film_grain.png")


word()
vignette()
grain()
