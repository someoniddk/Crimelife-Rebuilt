"""The Horizon phone: its body, its pages and its icons.

    python3 -I tools/make_phone.py FOLDER

FOLDER holds sprites taken out of `Crimelife 3.exe`: `spr_6527_0_127_255.png`
(`mobphn`, the phone), `spr_6528_0_107_142.png` and `spr_6528_1_107_142.png`
(`navbtns`, the page of icons and an empty one).

Writes assets/textures/phone_{body,home,page,locked}.png. THEMES takes the
place of OPTIONS, as the game has settings of its own by now, and FRIENDS the
place that was empty. TRAINER is what CHEATS is called here.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw

TEXTURES = Path(__file__).resolve().parent.parent / 'assets' / 'textures'
ICON = 25
FINE = 8
# Corners of the icons, and the middle and top of the words below them.
THEMES = (41, 51)
FRIENDS = (73, 85)
TRAINER = (9, 51)
LETTERS = {
    'T': ('####', '.##.', '.##.', '.##.'),
    'H': ('#..#', '####', '####', '#..#'),
    'E': ('####', '###.', '##..', '####'),
    'M': ('#...#', '##.##', '#####', '#.#.#'),
    'S': ('####', '##..', '..##', '####'),
    'F': ('####', '##..', '###.', '##..'),
    'R': ('###.', '#.##', '###.', '#.##'),
    'I': ('##', '##', '##', '##'),
    'N': ('#..#', '##.#', '#.##', '#..#'),
    'D': ('###.', '#.##', '#.##', '###.'),
    'A': ('.##.', '#..#', '####', '#..#'),
}


def write(page, word, middle, top):
    width = sum(len(LETTERS[letter][0]) for letter in word) + len(word) - 1
    left = middle - width // 2
    for letter in word:
        for row, line in enumerate(LETTERS[letter]):
            for column, dot in enumerate(line):
                if dot == '#':
                    page.putpixel((left + column, top + row), (255, 255, 255, 235))
        left += len(LETTERS[letter][0]) + 1


def shade(top, bottom):
    size = ICON * FINE
    icon = Image.new('RGBA', (size, size))
    draw = ImageDraw.Draw(icon)
    for row in range(size):
        part = row / size
        colour = tuple(int(a + (b - a) * part) for a, b in zip(top, bottom))
        draw.line([(0, row), (size, row)], fill=(*colour, 255))
    return icon, draw


def themes():
    """A brush and four colours on a picture of the sun over hills."""
    icon, draw = shade((150, 70, 190), (240, 120, 90))
    f = FINE
    draw.ellipse([13 * f, 4 * f, 21 * f, 12 * f], fill=(255, 225, 120, 255))
    draw.polygon([(0, 19 * f), (7 * f, 10 * f), (14 * f, 19 * f)], fill=(70, 40, 110, 255))
    draw.polygon([(7 * f, 19 * f), (17 * f, 12 * f), (25 * f, 19 * f)], fill=(100, 50, 130, 255))
    for number, colour in enumerate([(230, 50, 50), (250, 200, 40), (60, 190, 90), (50, 130, 230)]):
        left = number * ICON * f // 4
        draw.rectangle([left, 19 * f, left + ICON * f // 4, ICON * f], fill=(*colour, 255))
    return icon


def friends():
    """Two of them, and one has ears."""
    icon, draw = shade((90, 200, 120), (20, 120, 90))
    f = FINE
    for x, y, colour, ears in ((16, 9, (190, 235, 205), False), (9, 11, (255, 255, 255), True)):
        fill = (*colour, 255)
        draw.ellipse([(x - 7) * f, (y + 5) * f, (x + 7) * f, (y + 22) * f], fill=fill)
        draw.ellipse([(x - 4.2) * f, (y - 5) * f, (x + 4.2) * f, (y + 4) * f], fill=fill)
        if ears:
            for side in (-1, 1):
                draw.polygon([((x + side * 4.2) * f, (y - 1) * f), ((x + side * 4) * f, (y - 8) * f),
                              ((x + side * 0.6) * f, (y - 4.4) * f)], fill=fill)
    return icon


def small(icon):
    return icon.resize((ICON, ICON), Image.LANCZOS)


def main():
    folder = Path(sys.argv[1])
    sprite = lambda name: Image.open(folder / f'spr_{name}.png').convert('RGBA')
    sprite('6527_0_127_255').save(TEXTURES / 'phone_body.png', optimize=True)
    home = sprite('6528_0_107_142')
    # The gear and its word go.
    home.paste((0, 0, 0, 0), (39, 49, 70, 83))
    for icon, (left, top), word in ((themes(), THEMES, 'THEMES'), (friends(), FRIENDS, 'FRIENDS')):
        home.paste(small(icon), (left, top))
        write(home, word, left + ICON // 2, top + ICON + 2)
    # Its icon stays, the word below it is another. THEMES begins right after.
    left, top = TRAINER
    home.paste((0, 0, 0, 0), (left - 5, top + ICON + 1, left + ICON + 4, top + ICON + 8))
    write(home, 'TRAINER', left + ICON // 2 - 2, top + ICON + 2)
    home.save(TEXTURES / 'phone_home.png', optimize=True)
    page = sprite('6528_1_107_142')
    page.paste((0, 0, 0, 0), (0, 9, 107, 133))
    page.save(TEXTURES / 'phone_page.png', optimize=True)
    # Over the TRAINER until the trainer is there: dark, with a closed lock.
    f = FINE
    lock = Image.new('RGBA', (ICON * f, ICON * f), (10, 10, 16, 190))
    draw = ImageDraw.Draw(lock)
    draw.arc([8 * f, 4 * f, 17 * f, 15 * f], 180, 360, fill=(215, 215, 220, 255), width=2 * f)
    draw.rectangle([8 * f, 9 * f, 10 * f - 1, 12 * f], fill=(215, 215, 220, 255))
    draw.rectangle([15 * f, 9 * f, 17 * f - 1, 12 * f], fill=(215, 215, 220, 255))
    draw.rounded_rectangle([6 * f, 11 * f, 19 * f, 21 * f], f, fill=(240, 190, 60, 255))
    draw.rectangle([12 * f, 14 * f, 13 * f, 18 * f], fill=(70, 50, 10, 255))
    small(lock).save(TEXTURES / 'phone_locked.png', optimize=True)


if __name__ == '__main__':
    main()
