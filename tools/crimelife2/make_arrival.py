"""Takes what the intro of Crimelife 2 needs out of the game.

    python3 -I tools/crimelife2/make_arrival.py

In it a bus drives past the museum and leaves the player, who holds a bag, in
front of his house (`object2505`, `object2506` and `object2508`). Writes

    assets/models/bus.mod, bag.mod     and s_tex_bus_0.png, s_tex_bag_0.png
    assets/textures/torina_caption.png the words on the lower black bar
    assets/audio/bus/*.wav             the engine; stopping and driving off
    assets/audio/torina_intro.ogg      the music, played with ../gm.sf2
"""
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gm7  # noqa: E402
from shapes import Place, model  # noqa: E402

BUS, BAG = 2320, 2400
SOUNDS = {226: 'engine', 227: 'stop'}
# `introsnd`, which `introcam1` starts and the player's End Step stops.
MUSIC = 231
SOUNDFONT = gm7.CRIMELIFE2.parent / 'gm.sf2'
RATE, BLOCK, TAIL_SECONDS = 44100, 512, 2.0
FLUID_WARN, FLUID_INFO, FLUID_DBG = 2, 3, 4
# As loud as the music of the main menu.
LOUDNESS = -14
FONT, CAPTION = 18, "Torina City 2007'"


def save(name, shape):
    """In the form that Game Maker saves models in."""
    lines = ['100', str(3 * len(shape) + 2), '0 4' + ' 0' * 9]
    for triangle in shape:
        for x, y, z, u, v in triangle:
            lines.append(f'8 {x:.4f} {y:.4f} {z:.4f} 0 0 1 {u:.5f} {v:.5f} 0 0')
    lines.append('1' + ' 0' * 10)
    (gm7.ASSETS / f'models/{name}.mod').write_text('\n'.join(lines) + '\n')


def caption(font, text):
    """`draw_text` in white, from the pictures of the letters in the game."""
    from PIL import Image
    width, height, pixels = font['image']
    if len(pixels) == width * height:
        sheet = Image.frombytes('L', (width, height), pixels)
    else:
        sheet = Image.frombytes('RGBA', (width, height), pixels, 'raw', 'BGRA').getchannel('A')
    letters = [font['letters'][ord(letter)] for letter in text]
    wide = sum(shift for *_, shift, _ in letters) + 8
    tall = max(high for _, _, _, high, _, _ in letters)
    ink = Image.new('L', (wide, tall))
    at = 2
    for x, y, w, h, shift, offset in letters:
        ink.paste(255, (at + offset, 0), sheet.crop((x, y, x + w, y + h)))
        at += shift
    white = Image.new('L', ink.size, 255)
    return Image.merge('RGBA', (white, white, white, ink))


def main(game):
    data, textures = gm7.CRIMELIFE2 / 'DATA', gm7.ASSETS / 'textures'
    # `d3d_transform_*` of `object2505`, facing east; it stands 23 high.
    bus = Place().scale(22, 22, 21).turn_x(270).turn_z(270)
    save('bus', bus.apply(model(data / 'bus.mod')))
    # In the frame of the left forearm, `d3d_model_draw(bag, 0, -14, -4, ..)`;
    # the elbow in `rig.rs` is 1 higher than there.
    save('bag', Place().move(0, -14, -5).apply(model(data / 'bag.mod')))
    for sprite, name in ((BUS, 'bus'), (BAG, 'bag')):
        picture = gm7.picture(game['sprites'][sprite]['frames'][0])
        picture.save(textures / f's_tex_{name}_0.png', optimize=True)
    caption(game['fonts'][FONT], CAPTION).save(textures / 'torina_caption.png', optimize=True)
    folder = gm7.ASSETS / 'audio/bus'
    folder.mkdir(exist_ok=True)
    for number, name in SOUNDS.items():
        subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', '-', '-ar', '44100',
                        '-c:a', 'pcm_s16le', str(folder / f'{name}.wav')],
                       input=game['sounds'][number]['data'], check=True,
                       stderr=subprocess.DEVNULL)
    play_midi(game['sounds'][MUSIC]['data'], SOUNDFONT, gm7.ASSETS / 'audio/torina_intro.ogg')
    print('the bus, the bag, the caption,', len(SOUNDS), 'sounds and the music')


def play_midi(midi, soundfont, ogg):
    """Plays a MIDI file through a SoundFont, as Windows played the music of the
    game, with FluidSynth's library; `ffmpeg` keeps it as Ogg Vorbis."""
    import ctypes
    from ctypes import c_char_p, c_double, c_int, c_size_t, c_void_p
    if not soundfont.exists():
        sys.exit(f'{soundfont} is needed for the music')
    fluid = ctypes.CDLL('libfluidsynth.so.3')
    for name, result, arguments in (
            ('new_fluid_settings', c_void_p, []),
            ('fluid_settings_setnum', c_int, [c_void_p, c_char_p, c_double]),
            ('fluid_settings_setstr', c_int, [c_void_p, c_char_p, c_char_p]),
            ('new_fluid_synth', c_void_p, [c_void_p]),
            ('fluid_synth_sfload', c_int, [c_void_p, c_char_p, c_int]),
            ('new_fluid_player', c_void_p, [c_void_p]),
            ('fluid_player_add_mem', c_int, [c_void_p, c_void_p, c_size_t]),
            ('fluid_player_play', c_int, [c_void_p]),
            ('fluid_player_get_status', c_int, [c_void_p]),
            ('fluid_synth_write_s16', c_int,
             [c_void_p, c_int, c_void_p, c_int, c_int, c_void_p, c_int, c_int]),
            ('delete_fluid_player', None, [c_void_p]),
            ('delete_fluid_synth', None, [c_void_p]),
            ('delete_fluid_settings', None, [c_void_p]),
            ('fluid_set_log_function', c_void_p, [c_int, c_void_p, c_void_p])):
        function = getattr(fluid, name)
        function.restype, function.argtypes = result, arguments
    # Of the SoundFont's quirks it would say a lot; errors still show.
    for level in (FLUID_WARN, FLUID_INFO, FLUID_DBG):
        fluid.fluid_set_log_function(level, None, None)
    settings = fluid.new_fluid_settings()
    fluid.fluid_settings_setnum(settings, b'synth.sample-rate', float(RATE))
    # Time is counted in samples written, not on the clock.
    fluid.fluid_settings_setstr(settings, b'player.timing-source', b'sample')
    synth = fluid.new_fluid_synth(settings)
    if fluid.fluid_synth_sfload(synth, str(soundfont).encode(), 1) < 0:
        sys.exit(f'FluidSynth cannot read {soundfont}')
    player = fluid.new_fluid_player(synth)
    song = ctypes.create_string_buffer(midi, len(midi))
    if fluid.fluid_player_add_mem(player, song, len(midi)) != 0:
        sys.exit('FluidSynth cannot read the music')
    fluid.fluid_player_play(player)
    block = ctypes.create_string_buffer(BLOCK * 4)
    sound = bytearray()
    playing, tail = 1, int(RATE * TAIL_SECONDS)
    while fluid.fluid_player_get_status(player) == playing or tail > 0:
        if fluid.fluid_player_get_status(player) != playing:
            tail -= BLOCK
        fluid.fluid_synth_write_s16(synth, BLOCK, block, 0, 2, block, 1, 2)
        sound += block.raw
    fluid.delete_fluid_player(player)
    fluid.delete_fluid_synth(synth)
    fluid.delete_fluid_settings(settings)
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-f', 's16le', '-ar', str(RATE),
                    '-ac', '2', '-i', '-', '-af', f'loudnorm=I={LOUDNESS}:TP=-1.5:LRA=11,'
                    f'aresample={RATE}', '-c:a', 'libvorbis', '-q:a', '5', str(ogg)],
                   input=bytes(sound), check=True)


if __name__ == '__main__':
    main(gm7.load())
