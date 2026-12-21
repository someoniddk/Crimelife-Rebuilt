"""Reads the game data inside Crimelife2.exe, which was made with Game Maker 7.

The program carries its data as one zlib stream, shuffled with a substitution
table that a seed in front of it builds. Only the Python library is needed.
"""
import struct
import zlib
from pathlib import Path

MAGIC = struct.pack('<2I', 1234321, 700)
HERE = Path(__file__).resolve().parent
ASSETS = HERE.parent.parent / 'assets'
CRIMELIFE2 = HERE.parent.parent.parent / 'crimelife2v05'


def decode(exe):
    """The plain data of the game."""
    program = exe.read_bytes()
    body = None
    at = program.index(MAGIC)
    # The last big stream behind the header is the game; runner files come first.
    for mark in (b'\x78\xda', b'\x78\x9c', b'\x78\x01'):
        start = program.find(mark, at)
        while start != -1 and body is None:
            try:
                stream = zlib.decompressobj().decompress(program[start:])
                if len(stream) > 10_000_000:
                    body = stream
            except zlib.error:
                pass
            start = program.find(mark, start + 1)
    if body is None:
        raise SystemExit(f'{exe} holds no Game Maker 7 game')
    first, second = struct.unpack_from('<2I', body)
    seed = struct.unpack_from('<I', body, 8 + 4 * first)[0]
    start = 12 + 4 * first + 4 * second
    table = list(range(256))
    for step in range(1, 10001):
        place = 1 + (step * (6 + seed % 250) + seed // 250) % 254
        table[place], table[place + 1] = table[place + 1], table[place]
    inverse = bytearray(256)
    for index, value in enumerate(table):
        inverse[value] = index
    data = body[start:]
    plain = bytearray((byte - (index + start)) & 255
                      for index, byte in enumerate(data.translate(bytes(inverse))))
    plain[0] = data[0]
    return bytes(plain)


class Reader:
    def __init__(self, data):
        self.data = data
        self.at = 24  # the header of the game
        self.int()
        self.int()

    def int(self):
        value = struct.unpack_from('<i', self.data, self.at)[0]
        self.at += 4
        return value

    def real(self):
        value = struct.unpack_from('<d', self.data, self.at)[0]
        self.at += 8
        return value

    def bytes(self, count):
        assert 0 <= count <= len(self.data) - self.at, (count, self.at)
        self.at += count
        return self.data[self.at - count:self.at]

    def text(self):
        return self.bytes(self.int()).decode('latin1')

    def packed(self):
        return zlib.decompress(self.bytes(self.int()))

    def ints(self, names):
        return {name: self.int() for name in names.split()}

    def version(self, expected):
        found = self.int()
        assert found == expected, (found, expected, self.at)

    def list(self, read):
        return [read() for _ in range(self.int())]

    def section(self, read):
        """Resources by number; deleted ones leave a gap."""
        self.int()
        found = {}
        for number in range(self.int()):
            if self.int():
                name = self.text()
                found[number] = {'name': name, **read()}
        return found

    def sound(self):
        sound = self.ints('version kind')
        sound |= {'type': self.text(), 'file': self.text()}
        sound['data'] = self.packed() if self.int() else None
        self.int(), self.real(), self.real(), self.int()
        return sound

    def image(self):
        """Width, height and BGRA pixels."""
        self.version(540)
        if not self.int():
            return None
        width, height = self.int(), self.int()
        return width, height, self.packed()

    def sprite(self):
        self.version(542)
        sprite = self.ints('width height left right bottom top transparent smooth '
                           'preload bounding precise origin_x origin_y')
        sprite['frames'] = self.list(self.image)
        return sprite

    def background(self):
        self.version(543)
        background = self.ints('width height transparent smooth preload')
        background['image'] = self.image() if self.int() else None
        return background

    def path(self):
        self.version(530)
        path = self.ints('smooth closed precision')
        path['points'] = self.list(lambda: (self.real(), self.real(), self.real()))
        return path

    def script(self):
        self.version(400)
        return {'code': self.packed().decode('latin1')}

    def font(self):
        self.version(540)
        font = {'font': self.text(), **self.ints('size bold italic first last')}
        # Of each letter: x, y, width, height, shift and offset.
        cells = struct.unpack('<1536i', self.bytes(0x600 * 4))
        font['letters'] = [cells[i:i + 6] for i in range(0, 1536, 6)]
        font['image'] = (self.int(), self.int(), self.packed())
        return font

    def action(self):
        self.version(440)
        action = self.ints('library id kind relative_allowed question targeted how')
        action |= {'function': self.text(), 'code': self.text(), 'used': self.int()}
        self.list(self.int)
        action |= self.ints('target relative')
        action['arguments'] = self.list(self.text)
        action['negated'] = self.int()
        return action

    def actions(self):
        self.version(400)
        return self.list(self.action)

    def timeline(self):
        self.version(500)
        return {'moments': self.list(lambda: (self.int(), self.actions()))}

    def object(self):
        self.version(430)
        thing = self.ints('sprite solid visible depth persistent parent mask')
        events = {}
        for kind in range(self.int() + 1):
            while (number := self.int()) != -1:
                events[kind, number] = self.actions()
        thing['events'] = events
        return thing

    def room(self):
        self.version(541)
        room = {'caption': self.text(),
                **self.ints('width height speed persistent colour coloured')}
        room['code'] = self.text()
        self.list(lambda: self.bytes(40))
        self.int()
        self.list(lambda: self.bytes(56))
        # x, y, object, number, creation code
        room['instances'] = self.list(
            lambda: (self.int(), self.int(), self.int(), self.int(), self.text()))
        room['tiles'] = self.list(lambda: self.bytes(36))
        return room


def load(exe=CRIMELIFE2 / 'Crimelife2.exe'):
    reader = Reader(decode(exe))
    return {name: reader.section(getattr(reader, name.removesuffix('s')))
            for name in ('sounds', 'sprites', 'backgrounds', 'paths', 'scripts',
                         'fonts', 'timelines', 'objects', 'rooms')}


def picture(image):
    """As an image of Pillow."""
    from PIL import Image
    width, height, pixels = image
    return Image.frombytes('RGBA', (width, height), pixels, 'raw', 'BGRA')
