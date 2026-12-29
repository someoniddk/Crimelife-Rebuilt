"""Makes the name and the icon of Crimelife: Rebuilt from the two pictures
beside the repository.

    python3 -I tools/make_brand.py

`assets/textures/logo.png` is the name in the menu, `assets/icon.png` the icon
of the window, and `packaging/windows.res` the icon and the description of the
Windows program, which `build.rs` hands to the linker.
"""
import io
import struct
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
LOGO = ROOT.parent / 'New Logo and Name.png'
ICON = ROOT.parent / 'Crimelife-Rebuilt Small Icon.png'
NAME = 'Crimelife: Rebuilt'
PROGRAM = 'crimelife-rebuilt'
VERSION = (1, 0, 0, 0)
ICON_SIZES = [16, 24, 32, 48, 64, 128, 256]

RT_ICON, RT_GROUP_ICON, RT_VERSION = 3, 14, 16
US_ENGLISH = 0x0409


def trimmed(path):
    """The picture without its empty edges and barely visible specks there."""
    picture = Image.open(path).convert('RGBA')
    seen = picture.getchannel('A').point(lambda alpha: 255 if alpha > 40 else 0)
    return picture.crop(seen.getbbox())


def scaled(picture, size):
    """Weighs colours by their alpha, or the edges turn dark."""
    return picture.convert('RGBa').resize(size, Image.LANCZOS).convert('RGBA')


def square(picture):
    side = max(picture.size)
    whole = Image.new('RGBA', (side, side))
    whole.paste(picture, ((side - picture.width) // 2, (side - picture.height) // 2))
    return whole


def resource(kind, name, language, data):
    head = struct.pack('<HHHHIHHII', 0xFFFF, kind, 0xFFFF, name, 0, 0x1030, language, 0, 0)
    entry = struct.pack('<II', len(data), len(head) + 8) + head + data
    return entry + bytes(-len(entry) % 4)


def block(key, value=b'', length=None, text=False, children=()):
    """One piece of the version information, all starting at multiples of four."""
    body = key.encode('utf-16-le') + b'\0\0'
    body += bytes(-(6 + len(body)) % 4) + value
    for child in children:
        body += bytes(-(6 + len(body)) % 4) + child
    return struct.pack('<HHH', 6 + len(body), len(value) if length is None else length, int(text)) + body


def text(key, value):
    return block(key, value.encode('utf-16-le') + b'\0\0', len(value) + 1, True)


def version():
    high, low = VERSION[0] << 16 | VERSION[1], VERSION[2] << 16 | VERSION[3]
    # For Windows NT, a program.
    fixed = struct.pack('<13I', 0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0)
    number = '.'.join(map(str, VERSION))
    strings = block('StringFileInfo', text=True, children=[block('040904b0', text=True, children=[
        text('FileDescription', NAME),
        text('FileVersion', number),
        text('InternalName', PROGRAM),
        text('OriginalFilename', PROGRAM + '.exe'),
        text('ProductName', NAME),
        text('ProductVersion', number),
    ])])
    known = block('VarFileInfo', text=True, children=[block('Translation', struct.pack('<HH', US_ENGLISH, 1200))])
    return block('VS_VERSION_INFO', fixed, children=[strings, known])


def bitmap(picture):
    """The old way to store small icons, which every part of Windows reads."""
    side = picture.width
    rows = picture.transpose(Image.FLIP_TOP_BOTTOM)
    colours = rows.tobytes('raw', 'BGRA')
    # Alpha decides; the mask of one bit a pixel only has to be there.
    stride = (side + 31) // 32 * 4
    alpha = rows.getchannel('A').load()
    mask = bytearray(stride * side)
    for y in range(side):
        for x in range(side):
            if alpha[x, y] < 128:
                mask[y * stride + x // 8] |= 0x80 >> x % 8
    head = struct.pack('<IiiHHIIiiII', 40, side, side * 2, 1, 32, 0, len(colours) + len(mask), 0, 0, 0, 0)
    return head + colours + bytes(mask)


def png(picture):
    out = io.BytesIO()
    picture.save(out, 'PNG', optimize=True)
    return out.getvalue()


def main():
    logo = trimmed(LOGO)
    scaled(logo, (1024, round(1024 * logo.height / logo.width))).save(
        ROOT / 'assets/textures/logo.png', optimize=True)
    icon = square(trimmed(ICON))
    scaled(icon, (256, 256)).save(ROOT / 'assets/icon.png', optimize=True)

    entries = struct.pack('<IIHHHHIHHII', 0, 32, 0xFFFF, 0, 0xFFFF, 0, 0, 0, 0, 0, 0)
    group = struct.pack('<HHH', 0, 1, len(ICON_SIZES))
    for number, side in enumerate(ICON_SIZES, 1):
        picture = scaled(icon, (side, side))
        data = png(picture) if side == 256 else bitmap(picture)
        entries += resource(RT_ICON, number, US_ENGLISH, data)
        group += struct.pack('<BBBBHHIH', side % 256, side % 256, 0, 0, 1, 32, len(data), number)
    entries += resource(RT_GROUP_ICON, 1, US_ENGLISH, group)
    entries += resource(RT_VERSION, 1, US_ENGLISH, version())
    (ROOT / 'packaging/windows.res').write_bytes(entries)


main()
