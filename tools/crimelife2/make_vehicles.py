"""Takes the cars and the motorbike of Crimelife 2 out of the game.

    python3 -I tools/crimelife2/make_vehicles.py

Each one is turned and sized the way its Draw event does it
(`d3d_transform_set_scaling`, `add_rotation_x/y/z`), so that in the files it
already faces east, as the models of Crimelife 3 do; `vehicles.rs` lifts it by
the height of that event's `add_translation`. Writes

    assets/models/cl2_*.mod          the bodies, and what is drawn beside them
    assets/textures/s_tex_cl2_*.png  every paint job of each
    assets/textures/s_tx_wheel_5.png the rims of the forklift

The wheels are Crimelife 3's `wheel.mod`, the same model as Crimelife 2's, and
`tx_wheel` has the same pictures in both games but one more in Crimelife 2.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from make_arrival import save  # noqa: E402
from shapes import Place, floor, model, wall  # noqa: E402

# Name: model file, sprite of the paint, scale, turns about x, y and z.
BODIES = {
    'buick': ('buik_model0', 878, 2.1, 270, 180, 270),
    'boxtruck': ('cubec_model0', 2106, 2.1, 270, 0, 90),
    'bmw': ('bmw_model0', 2110, 2.1, 270, 0, 90),
    'h2': ('h2', 2117, 1.5, 0, 0, 270),
    'police': ('police', 2359, 2.1, 270, 180, -2),
    'rio': ('rio', 2385, 5, 0, 0, 0),
    'pickup': ('truck', 2394, 2.5, 0, 0, 0),
    'ambulance': ('cubec_model0', 2401, 2.1, 270, 0, 90),
    'taxi': ('taxi', 2402, 2.1, 0, 0, 0),
    'mustang': ('mustg', 2463, 2.1, 0, 0, 0),
    'schoolbus': ('schbus', 2196, 2.1, 270, 0, 270),
    'forklift': ('forklift', 2404, 23, 0, 0, 0),
}
# The motorbike (`object2545mtbike`) is the frame and its chain, at 2.1. It is
# saved at the scale of the cross bike of Crimelife 3, 6.5, so that the riders
# made for that bike come out the same size on it.
CHOPPER, CHOPPER_SPRITE, CHOPPER_SCALE, RIDER_SCALE = ('mtbike', 'mtbike1'), 2380, 2.1, 6.5
# Its wheels are narrower than they are tall: `set_scaling(0.9,1.4,1.4)`.
CHOPPER_WHEEL = (0.9, 1.4, 1.4)
TX_WHEEL, FORKLIFT_RIMS = 2348, 5
# The light bar on the roof of `object2523cop`, drawn 12 up at `direction`
# while the body is drawn 17 up: the roof, the sides, the ends.
LIGHT_BAR = (2362, 2361, 258)
POLICE_HEIGHT, BAR_HEIGHT = 17, 12
# `object2293schbus` paints its wheels on four upright squares, `sprite2111`,
# at `direction + 90` and on the ground, while the body is drawn 8 up.
BUS_WHEELS, SCHOOL_BUS_HEIGHT = 2111, 8


def atlas(game, sprites):
    """The first pictures of the sprites side by side, and where each lies."""
    from PIL import Image
    pictures = [gm7.picture(game['sprites'][sprite]['frames'][0]).convert('RGBA')
                for sprite in sprites]
    width, height = max(p.width for p in pictures), max(p.height for p in pictures)
    sheet = Image.new('RGBA', (width * len(pictures), height))
    for number, picture in enumerate(pictures):
        sheet.paste(picture.resize((width, height)), (number * width, 0))
    return sheet


def in_atlas(shape, number, count):
    return [tuple((x, y, z, (u + number) / count, v) for x, y, z, u, v in triangle)
            for triangle in shape]


def light_bar():
    roof, side, end = range(3)
    parts = [(roof, floor(-3, -14, 20, 3, 14, 20)),
             (side, wall(3, -14, 16, 3, 14, 20)), (side, wall(-3, -14, 16, -3, 14, 20)),
             (end, wall(-3, -14, 16, 3, -14, 20)), (end, wall(-3, 14, 16, 3, 14, 20))]
    shape = [t for number, part in parts for t in in_atlas(part, number, len(LIGHT_BAR))]
    return Place().move(0, 0, BAR_HEIGHT - POLICE_HEIGHT).apply(shape)


def school_bus_wheels():
    shape = []
    for x in (-26.7, 26.7):
        for y in (-53, 75):
            shape += wall(x, y - 9, 0, x, y + 9, 18)
    return Place().turn_z(90).move(0, 0, -SCHOOL_BUS_HEIGHT).apply(shape)


def paints(game, sprite, name, textures):
    for number, frame in enumerate(game['sprites'][sprite]['frames']):
        gm7.picture(frame).save(textures / f's_tex_cl2_{name}_{number}.png', optimize=True)


def main(game=None):
    game = game or gm7.load()
    data, textures = gm7.CRIMELIFE2 / 'DATA', gm7.ASSETS / 'textures'
    for name, (source, sprite, scale, x, y, z) in BODIES.items():
        place = Place().scale(scale, scale, scale).turn_x(x).turn_y(y).turn_z(z)
        save(f'cl2_{name}', place.apply(model(data / f'{source}.mod')))
        paints(game, sprite, name, textures)

    size = CHOPPER_SCALE / RIDER_SCALE
    frame = [t for part in CHOPPER for t in model(data / f'{part}.mod')]
    save('cl2_chopper', Place().scale(size, size, size).apply(frame))
    paints(game, CHOPPER_SPRITE, 'chopper', textures)
    save('cl2_chopper_wheel', Place().scale(*CHOPPER_WHEEL).apply(model(data / 'wheel.mod')))

    save('cl2_lightbar', light_bar())
    atlas(game, LIGHT_BAR).save(textures / 's_tex_cl2_lightbar_0.png', optimize=True)
    save('cl2_schoolbus_wheels', school_bus_wheels())
    atlas(game, [BUS_WHEELS]).save(textures / 's_tex_cl2_buswheels_0.png', optimize=True)

    rims = game['sprites'][TX_WHEEL]['frames'][FORKLIFT_RIMS]
    gm7.picture(rims).save(textures / f's_tx_wheel_{FORKLIFT_RIMS}.png', optimize=True)
    print(len(BODIES) + 1, 'vehicles, their paint, the light bar and the wheels')


if __name__ == '__main__':
    main()
