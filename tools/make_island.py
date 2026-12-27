#!/usr/bin/env python3
"""Draws what the vacation island off Seaside City is made of, to
assets/textures: sand, grass, planks, palms, thatch, cloth, the helipad, and
the island on the maps. The shape of the shore is that of `shore` in
src/island.rs. Run it from the project directory: python3 tools/make_island.py
"""
import math
import random

from PIL import Image, ImageChops, ImageDraw, ImageFilter

OUT = "assets/textures/"
random.seed(12)


def save(name, picture):
    picture.save(OUT + "island_" + name + ".png")


def tileable(picture):
    """Fades each edge into the opposite one."""
    w, h = picture.size
    for size, shift, line in ((w, (w // 2, 0), 0), (h, (0, h // 2), 1)):
        moved = ImageChops.offset(picture, *shift)
        mask = Image.new("L", (w, h))
        mask.putdata([
            max(0, min(255, int(255 * (1 - 5 * abs((x, y)[line] - size / 2) / (size / 2) + 0.6))))
            for y in range(h) for x in range(w)])
        picture = Image.composite(picture, moved, mask)
    return picture


def noisy(size, colour, spread):
    w, h = size
    picture = Image.new("RGB", size)
    picture.putdata([
        tuple(max(0, min(255, int(c + n))) for c in colour)
        for n in (random.gauss(0, spread) for _ in range(w * h))])
    return picture


def ground():
    roads = Image.open(OUT + "b_back_roads1.png").convert("RGB")
    sand = roads.crop((8, 266, 238, 496)).resize((256, 256), Image.LANCZOS)
    save("sand", tileable(sand))
    grass = roads.crop((254, 8, 502, 196)).resize((256, 256), Image.LANCZOS)
    save("grass", tileable(grass))


def shallows():
    """Wet sand at the left, clear water at the right."""
    picture = Image.new("RGBA", (128, 4))
    picture.putdata([(150, 158, 132, int(215 * (1 - (x + 0.5) / 128) ** 1.4)) for _ in range(4) for x in range(128)])
    save("shallows", picture)


def planks():
    picture = noisy((128, 128), (166, 124, 80), 7).filter(ImageFilter.GaussianBlur(0.7))
    draw = ImageDraw.Draw(picture)
    for board in range(8):
        x = board * 16
        shade = random.randint(-14, 14)
        strip = picture.crop((x, 0, x + 16, 128)).point(lambda v, s=shade: max(0, min(255, v + s)))
        picture.paste(strip, (x, 0))
        for _ in range(5):
            y, at = random.randint(0, 100), x + random.randint(3, 13)
            draw.line((at, y, at, y + random.randint(8, 27)), fill=(134, 96, 60))
        draw.line((x, 0, x, 127), fill=(74, 50, 30), width=2)
        for y in (8, 72):
            draw.point((x + 8, y), fill=(60, 44, 34))
    save("planks", picture)
    save("timber", picture.point(lambda v: int(v * 0.68)))


def palm():
    trunk = noisy((64, 128), (136, 110, 80), 9).filter(ImageFilter.GaussianBlur(0.8))
    draw = ImageDraw.Draw(trunk)
    for y in range(0, 128, 16):
        draw.line((0, y, 63, y), fill=(86, 66, 46), width=3)
        draw.line((0, y + 3, 63, y + 3), fill=(168, 140, 104), width=2)
    save("trunk", trunk)

    # A frond, stalk at the left, four times too large and then shrunk.
    w, h = 1024, 512
    leaf = Image.new("RGBA", (w, h), (58, 104, 40, 0))
    draw = ImageDraw.Draw(leaf)
    for blade in range(58):
        along = 0.05 + 0.93 * blade / 57
        x = along * w
        length = h * 0.47 * math.sin(math.pi * min(1, along * 0.9 + 0.12)) ** 0.6
        for side in (-1, 1):
            tip = (min(w - 2, x + length * 0.55), h / 2 + side * length * random.uniform(0.86, 1))
            green = random.choice([(66, 120, 44), (54, 104, 38), (82, 134, 50), (46, 90, 34)])
            draw.polygon([(x - 9, h / 2), (x + 11, h / 2), tip], fill=green + (255,))
    draw.polygon([(0, h / 2 - 11), (0, h / 2 + 11), (w, h / 2 + 2), (w, h / 2 - 2)], fill=(140, 138, 70, 255))
    save("palm", leaf.resize((256, 128), Image.LANCZOS))


def thatch():
    picture = noisy((128, 128), (176, 146, 88), 6)
    draw = ImageDraw.Draw(picture)
    for _ in range(900):
        x, y = random.randint(0, 127), random.randint(-20, 127)
        tone = random.randint(-46, 30)
        draw.line((x, y, x + random.randint(-2, 2), y + random.randint(8, 24)),
                  fill=(176 + tone, 146 + tone, 88 + tone))
    for y in (31, 63, 95, 127):
        draw.line((0, y, 127, y), fill=(98, 76, 42), width=3)
    save("thatch", picture)


# Eight columns: what `Cloth` in src/island.rs counts.
CLOTH = [(214, 52, 44), (246, 242, 230), (40, 112, 190), (248, 204, 62),
         (238, 128, 40), (32, 158, 150), (226, 92, 140), (90, 64, 44)]


def cloth():
    picture = Image.new("RGB", (128, 16))
    draw = ImageDraw.Draw(picture)
    for column, colour in enumerate(CLOTH):
        draw.rectangle((column * 16, 0, column * 16 + 15, 15), fill=colour)
    save("cloth", picture)


def helipad():
    size = 1024
    middle = size / 2
    picture = noisy((size // 4, size // 4), (126, 126, 122), 5).resize((size, size)).convert("RGBA")
    draw = ImageDraw.Draw(picture)

    def circle(radius, colour, width):
        draw.ellipse((middle - radius, middle - radius, middle + radius, middle + radius),
                     outline=colour, width=width)
    circle(486, (240, 200, 50, 255), 26)
    circle(390, (240, 240, 236, 255), 30)
    for x in (-150, 100):
        draw.rectangle((middle + x, middle - 220, middle + x + 50, middle + 220), fill=(240, 240, 236, 255))
    draw.rectangle((middle - 110, middle - 26, middle + 110, middle + 26), fill=(240, 240, 236, 255))
    mask = Image.new("L", (size, size))
    ImageDraw.Draw(mask).ellipse((4, 4, size - 5, size - 5), fill=255)
    picture.putalpha(mask)
    save("helipad", picture.resize((256, 256), Image.LANCZOS))


def shore(turn):
    """`shore` of src/island.rs, `turn` in radians from east to south."""
    return 640 + 55 * math.sin(2 * turn + 0.6) + 35 * math.sin(3 * turn + 2) + 18 * math.sin(7 * turn)


# The part of the island that the picture shows, from its middle, as
# `ON_THE_MAP` has it.
LOW, HIGH = (-810, -810), (1080, 810)


def on_the_map():
    scale, fine = 9, 4
    size = [round((b - a) / scale) for a, b in zip(LOW, HIGH)]
    picture = Image.new("RGBA", [side * fine for side in size], (196, 160, 122, 0))
    draw = ImageDraw.Draw(picture)

    def spot(x, y):
        return ((x - LOW[0]) / scale * fine, (y - LOW[1]) / scale * fine)

    def blob(share, colour):
        draw.polygon([spot(math.cos(a) * shore(a) * share, math.sin(a) * shore(a) * share)
                      for a in (step / 180 * math.pi for step in range(360))], fill=colour)
    blob(1, (198, 162, 124, 255))
    blob(0.62, (64, 96, 44, 255))
    draw.rectangle((*spot(640, -30), *spot(1040, 30)), fill=(134, 96, 60, 255))
    draw.rectangle((*spot(960, -56), *spot(1040, 56)), fill=(134, 96, 60, 255))
    (left, top), (right, bottom) = spot(-330, -160), spot(-130, 40)
    draw.ellipse((left, top, right, bottom), fill=(120, 120, 116, 255), outline=(240, 200, 50, 255), width=6)
    white = (245, 245, 240, 255)
    x, y = (left + right) / 2, (top + bottom) / 2
    for side in (-1, 1):
        draw.rectangle((x + side * 16 - 4, y - 22, x + side * 16 + 4, y + 22), fill=white)
    draw.rectangle((x - 14, y - 4, x + 14, y + 4), fill=white)
    save("map", picture.resize(size, Image.LANCZOS))


if __name__ == "__main__":
    ground()
    shallows()
    planks()
    palm()
    thatch()
    cloth()
    helipad()
    on_the_map()
