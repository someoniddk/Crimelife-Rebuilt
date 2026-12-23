"""Runs as much of Game Maker's language as the objects of a town need to draw
themselves, and keeps what they draw."""
import random
import re
from math import cos, floor as whole, radians, sin
from pathlib import Path

import shapes
from shapes import Place

TOKEN = re.compile(r'''\s+|//[^\n]*|/\*.*?\*/|
    (?P<number>\d+\.?\d*|\.\d+|\$[0-9a-fA-F]+)|(?P<text>"[^"]*"|'[^']*')|
    (?P<name>[A-Za-z_]\w*)|(?P<sign><=|>=|==|!=|<>|:=|\+=|-=|\*=|/=|&&|\|\||\^\^|[-+*/<>=!(){}\[\],;.])''',
                   re.S | re.X)
CONSTANTS = {
    'true': 1, 'false': 0, 'c_white': 0xffffff, 'c_black': 0, 'c_gray': 0x808080,
    'c_ltgray': 0xc0c0c0, 'c_dkgray': 0x404040, 'c_red': 0xff, 'c_yellow': 0xffff,
    'c_orange': 0x40a0ff, 'c_silver': 0xc0c0c0, 'bm_normal': 0, 'bm_add': 1, 'bm_zero': 1, 'bm_max': 2,
    'bm_subtract': 3, 'self': -1, 'other': -2, 'pi': 3.14159265,
}
WORDS = {'and': '&&', 'or': '||', 'xor': '^^', 'not': '!', 'begin': '{', 'end': '}'}
ORDER = [('||', '^^'), ('&&',), ('<', '<=', '=', '==', '!=', '<>', '>', '>='), ('+', '-'),
         ('*', '/', 'div', 'mod')]


def tokens(code):
    found, at = [], 0
    while at < len(code):
        match = TOKEN.match(code, at)
        assert match, code[at:at + 40]
        at = match.end()
        if match.lastgroup:
            word = match.group(match.lastgroup)
            kind = match.lastgroup
            if kind == 'name' and word in WORDS:
                kind, word = 'sign', WORDS[word]
            found.append((kind, word))
    return found + [('end', '')]


class Parser:
    def __init__(self, code):
        self.tokens, self.at = tokens(code), 0

    def peek(self, *signs):
        kind, word = self.tokens[self.at]
        return kind in ('sign', 'name') and word in signs

    def take(self, *signs):
        if self.peek(*signs):
            self.at += 1
            return True
        return False

    def next(self):
        self.at += 1
        return self.tokens[self.at - 1]

    def program(self):
        body = []
        while self.tokens[self.at][0] != 'end':
            body.append(self.statement())
        return ('block', body)

    def statement(self):
        if self.take(';'):
            return ('block', [])
        if self.take('{'):
            body = []
            while not self.take('}'):
                assert self.tokens[self.at][0] != 'end', 'a block without an end'
                body.append(self.statement())
            return ('block', body)
        if self.take('if'):
            test = self.expression()
            self.take('then')
            yes = self.statement()
            while self.take(';'):
                pass
            no = self.statement() if self.take('else') else ('block', [])
            return ('if', test, yes, no)
        if self.take('return'):
            return ('return', self.expression())
        if self.take('exit'):
            return ('return', ('number', 0))
        if self.take('var'):
            while self.next()[1] and self.take(','):
                pass
            self.take(';')
            return ('block', [])
        place = self.value()
        if place[0] == 'call':
            return ('do', place)
        kind, sign = self.next()
        assert sign in ('=', ':=', '+=', '-=', '*=', '/='), (place, sign)
        value = self.expression()
        if len(sign) == 2 and sign != ':=':
            value = (sign[0], place, value)
        return ('set', place, value)

    def expression(self, level=0):
        if level == len(ORDER):
            return self.value()
        left = self.expression(level + 1)
        while self.peek(*ORDER[level]):
            left = (self.next()[1], left, self.expression(level + 1))
        return left

    def value(self):
        kind, word = self.next()
        if kind == 'number':
            value = ('number', int(word[1:], 16) if word[0] == '$' else float(word))
        elif kind == 'text':
            value = ('number', word[1:-1])
        elif word == '-':
            return ('-', ('number', 0), self.value())
        elif word == '+':
            return self.value()
        elif word == '!':
            return ('not', self.value())
        elif word == '(':
            value = self.expression()
            assert self.take(')')
        elif kind == 'name':
            value = ('name', word)
            if self.take('('):
                given = []
                while not self.take(')'):
                    given.append(self.expression())
                    self.take(',')
                value = ('call', word, given)
        else:
            raise AssertionError((kind, word, self.tokens[self.at - 5:self.at + 5]))
        while True:
            if self.take('.'):
                value = ('of', value, self.next()[1])
            elif self.take('['):
                value = ('item', value, self.expression())
                while self.take(','):
                    value = ('item', value, self.expression())
                assert self.take(']')
            else:
                return value


class Returned(Exception):
    pass


def number(value):
    return value if isinstance(value, (int, float)) else 0


class Thing:
    """One object of a room, with the camera right beside it."""

    parsed = {}

    def __init__(self, world, values):
        self.world = world
        self.values = values
        self.arguments = ([], 0)
        self.place = Place()
        self.colour, self.alpha, self.mode = 0xffffff, 1.0, 0
        # `d3d_set_hidden(false)`: drawn over what is there, as the black
        # shells that make outlines around what is drawn after them.
        self.hidden = True
        # (texture, colour, alpha, mode), triangles; OUTLINE is added to the
        # mode of what is drawn without hidden surfaces.
        self.drawn = []
        self.models = {}

    def run(self, code, arguments=((), 0)):
        if code not in self.parsed:
            self.parsed[code] = Parser(code).program()
        before, self.arguments = self.arguments, arguments
        try:
            self.do(self.parsed[code])
        except Returned as answer:
            return answer.args[0]
        finally:
            self.arguments = before
        return 0

    def do(self, statement):
        kind = statement[0]
        if kind == 'block':
            for part in statement[1]:
                self.do(part)
        elif kind == 'if':
            self.do(statement[2] if number(self.get(statement[1])) > 0.5 else statement[3])
        elif kind == 'return':
            raise Returned(self.get(statement[1]))
        elif kind == 'do':
            self.get(statement[1])
        else:
            self.set(statement[1], self.get(statement[2]))

    def set(self, place, value):
        if place[0] == 'name':
            self.values[place[1]] = value
        elif place[0] == 'item':
            self.values[place[1], self.get(place[2])] = value
        # Nobody else is looked at.

    def get(self, part):
        kind = part[0]
        if kind == 'number':
            return part[1]
        if kind == 'name':
            return self.name(part[1])
        if kind == 'of':
            if part[1] == ('name', 'ext_models_loader'):
                return ('model', part[2])
            if part[1] == ('name', 'self'):
                return self.name(part[2])
            if part[1] in (('name', 'global'), ('name', 'cam_par'), ('name', 'other')):
                return self.world.others.get(part[2], 0)
            return 0
        if kind == 'item':
            if part[1][0] == 'of':
                return ('model', f'{part[1][2]}[{int(self.get(part[2]))}]')
            return self.values.get((part[1], self.get(part[2])), 0)
        if kind == 'call':
            return self.call(part[1], [self.get(value) for value in part[2]])
        if kind == 'not':
            return int(not number(self.get(part[1])) > 0.5)
        a, b = self.get(part[1]), self.get(part[2])
        if kind in ('=', '=='):
            return int(a == b)
        if kind in ('!=', '<>'):
            return int(a != b)
        a, b = number(a), number(b)
        return {
            '||': lambda: int(a > 0.5 or b > 0.5), '&&': lambda: int(a > 0.5 and b > 0.5),
            '^^': lambda: int((a > 0.5) != (b > 0.5)), '<': lambda: int(a < b),
            '<=': lambda: int(a <= b), '>': lambda: int(a > b), '>=': lambda: int(a >= b),
            '+': lambda: a + b, '-': lambda: a - b, '*': lambda: a * b,
            '/': lambda: a / b, 'div': lambda: int(a / b), 'mod': lambda: a % b,
        }[kind]()

    def name(self, name):
        if name.startswith('argument'):
            given, relative = self.arguments
            if name == 'argument_relative':
                return relative
            return given[int(name[8:])]
        if name in self.values:
            return self.values[name]
        if name in CONSTANTS:
            return CONSTANTS[name]
        return self.world.numbers.get(name, 0)

    def draw(self, shape, texture):
        mode = self.mode if self.hidden else self.mode | OUTLINE
        self.drawn.append(((texture, self.colour, self.alpha, mode), self.place.apply(shape)))

    def call(self, name, given):
        if name == 'distance_to_object':
            return 0
        if name == 'random':
            return self.world.dice.random() * given[0]
        if name in ('degtorad', 'cos', 'sin', 'floor'):
            return {'degtorad': radians, 'cos': cos, 'sin': sin, 'floor': whole}[name](given[0])
        if name == 'make_color_rgb':
            return int(given[0]) | int(given[1]) << 8 | int(given[2]) << 16
        if name == 'sprite_get_texture':
            return ('s', int(given[0]), max(0, int(given[1])))
        if name == 'background_get_texture':
            return ('b', int(given[0]))
        if name == 'draw_set_color':
            self.colour = int(given[0])
        elif name == 'draw_set_alpha':
            self.alpha = given[0]
        elif name == 'draw_set_blend_mode':
            self.mode = int(given[0])
        elif name == 'd3d_set_hidden':
            self.hidden = bool(given[0])
        elif name.startswith('d3d_transform_'):
            self.transform(name[14:], given)
        elif name in ('d3d_draw_wall', 'd3d_draw_floor', 'd3d_draw_block'):
            make = getattr(shapes, name[9:])
            self.draw(make(*given[:6], *given[7:9]), given[6])
        elif name in ('d3d_draw_cylinder', 'd3d_draw_cone'):
            make = getattr(shapes, name[9:])
            self.draw(make(*given[:6], *given[7:9], bool(given[9]), int(given[10])), given[6])
        elif name == 'd3d_draw_ellipsoid':
            self.draw(shapes.ellipsoid(*given[:6], *given[7:9], int(given[9])), given[6])
        elif name == 'd3d_model_draw':
            # model, x, y, z, texture
            model = self.models.get(given[0]) or self.world.model(given[0])
            self.draw(Place().move(*given[1:4]).apply(model), given[4])
        elif name == 'd3d_model_create':
            self.models['own', len(self.models)] = []
            return list(self.models)[-1]
        elif name == 'd3d_model_load_ext':
            # As `ext_models_loader` loads the models of the town.
            stem = str(given[1]).replace('\\', '/').rsplit('/', 1)[-1].rsplit('.', 1)[0]
            self.models[given[0]] = list(self.world.model(('model', stem)))
        elif name == 'd3d_model_primitive_begin':
            assert given[1] in (4, 'pr_trianglelist', 0), given
            self.corners = []
        elif name == 'd3d_model_vertex_normal_texture':
            self.corners.append((*given[1:4], *given[7:9]))
        elif name == 'd3d_model_primitive_end':
            corners = self.corners
            self.models[given[0]] += [tuple(corners[i:i + 3]) for i in range(0, len(corners), 3)]
        elif name == 'draw_sprite_ext':
            self.sprite(*given)
        elif name not in QUIET:
            raise AssertionError(name)
        return 0

    def transform(self, name, given):
        if name == 'set_identity':
            self.place = Place()
        elif name.startswith('set_'):
            self.place = Place()
            self.transform('add_' + name[4:], given)
        else:
            move = {'add_scaling': 'scale', 'add_translation': 'move', 'add_rotation_x': 'turn_x',
                    'add_rotation_y': 'turn_y', 'add_rotation_z': 'turn_z'}[name]
            # Rotations and all else go on top of what is there.
            self.place = getattr(self.place, move)(*given)

    def sprite(self, sprite, frame, x, y, wide, high, angle, colour, alpha):
        about = self.world.game['sprites'][int(sprite)]
        left, top = -about['origin_x'] * wide, -about['origin_y'] * high
        shape = shapes.floor(left, top, 0, left + about['width'] * wide,
                             top + about['height'] * high, 0)
        shape = Place().turn_z(angle).move(x, y, 0).apply(shape)
        before = self.colour, self.alpha
        self.colour, self.alpha = int(colour), alpha
        self.draw(shape, ('s', int(sprite), max(0, int(frame))))
        self.colour, self.alpha = before


# Changes nothing that is kept.
QUIET = {'d3d_set_culling', 'texture_set_interpolation', 'd3d_set_fog',
         'd3d_set_lighting', 'texture_set_repeat', 'sound_play', 'object_set_mask'}
# Added to a blend mode; see `Thing.hidden`.
OUTLINE = 16
BEGIN, END, ELSE, EXIT, REPEAT, VARIABLE, CODE = range(1, 8)


class World:
    def __init__(self, game, models, seed=2):
        self.game = game
        self.folder = Path(models)
        self.numbers = {thing['name']: number for kind in ('sprites', 'backgrounds', 'objects')
                        for number, thing in game[kind].items()}
        self.others = {}
        self.dice = random.Random(seed)
        self.loaded = {}

    def model(self, handle):
        assert isinstance(handle, tuple) and handle[0] == 'model', handle
        name = {'model[2]': 'buik_model0', 'model[3]': 'cubec_model0', 'model[4]': 'bmw_model0',
                'model[5]': 'h2', 'tvmodel': 'tv1', 'busmod': 'bus', 'wheelID': 'wheel',
                'revgn_ID0': 'revgn'}.get(handle[1], handle[1])
        if name not in self.loaded:
            files = {file.stem.lower(): file for file in self.folder.glob('*.mod')}
            self.loaded[name] = shapes.model(files[name.lower()])
        return self.loaded[name]

    def events(self, number, kind):
        """The actions of an event, which objects get from their parents."""
        while number in self.game['objects']:
            thing = self.game['objects'][number]
            if kind in thing['events']:
                return thing['events'][kind]
            number = thing['parent']
        return []

    def act(self, thing, actions):
        at = 0
        while at < len(actions):
            at = self.one(thing, actions, at, True)

    def one(self, thing, actions, at, live):
        """Does the action there, or skips it; gives the place of the next."""
        action = actions[at]
        kind = action['kind']
        if kind == BEGIN:
            at += 1
            while actions[at]['kind'] != END:
                at = self.one(thing, actions, at, live)
            return at + 1
        if action['question']:
            yes = live and bool(self.ask(thing, action)) != bool(action['negated'])
            at = self.one(thing, actions, at + 1, live and yes)
            if at < len(actions) and actions[at]['kind'] == ELSE:
                at = self.one(thing, actions, at + 1, live and not yes)
            return at
        if live and kind == VARIABLE:
            name, value = action['arguments'][:2]
            sign = '+=' if action['relative'] else '='
            thing.run(f'{name} {sign} {value}')
        elif live and kind == CODE:
            thing.run(action['arguments'][0])
        elif live and kind == 0:
            self.plain(thing, action)
        return at + 1

    def given(self, thing, action):
        return [thing.get(Parser(text or '0').expression())
                for text in action['arguments'][:action['used']]]

    def ask(self, thing, action):
        # There is nobody else, and nothing has happened yet.
        if action['function'] in ('action_if_object', 'action_if_number'):
            return 0
        if action['function'] == 'action_if_variable':
            a, b, how = self.given(thing, action)
            return [a == b, number(a) < number(b), number(a) > number(b)][int(how)]
        return number(thing.run(action['code'], (self.given(thing, action), action['relative'])))

    def plain(self, thing, action):
        if action['code']:
            thing.run(action['code'], (self.given(thing, action), action['relative']))
        elif action['function'] == 'action_color':
            thing.colour = int(self.given(thing, action)[0])
        elif action['function'] == 'action_sprite_transform':
            wide, high, angle, _ = self.given(thing, action)
            thing.values |= {'image_xscale': wide, 'image_yscale': high, 'image_angle': angle}
        else:
            # Nothing that moves, is made or is heard changes what is drawn.
            assert action['function'] in ('action_set_motion', 'action_set_friction',
                                          'action_create_object', 'action_sound'), action
