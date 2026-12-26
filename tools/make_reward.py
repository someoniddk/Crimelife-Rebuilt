#!/usr/bin/env python3
"""Draws and sounds what goes with "MISSION COMPLETE!": golden rays, a glow, a
ring, a spark and the shine on the letters of the original's banner, to
assets/textures; an impact, a tick and a chime to assets/audio/reward.
All of it is made here. Run it from the project directory:
python3 tools/make_reward.py
"""
import math
import os
import random
import struct
import wave

from PIL import Image

TEXTURES = "assets/textures/"
SOUNDS = "assets/audio/reward/"
RATE = 44100
random.seed(6)


def draw(name, size, alpha):
    """White, so that the game gives it its colour; `alpha` of x and y, each
    from -1 to 1."""
    picture = Image.new("RGBA", (size, size))
    picture.putdata([
        (255, 255, 255, int(255 * max(0.0, min(1.0, alpha((x + 0.5) / size * 2 - 1, (y + 0.5) / size * 2 - 1)))))
        for y in range(size) for x in range(size)])
    picture.save(TEXTURES + name + ".png")


def rays(x, y):
    far, turn = math.hypot(x, y), math.atan2(y, x)
    beam = 0.6 * max(0, math.cos(turn * 9)) ** 3 + 0.4 * max(0, math.cos(turn * 7 + 1.3)) ** 5
    return beam * max(0, 1 - far) ** 1.2 * min(1, far * 6)


def ring(x, y):
    return math.exp(-((math.hypot(x, y) - 0.86) / 0.05) ** 2)


def spark(x, y):
    cross = max(0, 1 - abs(x)) ** 3 * math.exp(-(y / 0.07) ** 2)
    cross += max(0, 1 - abs(y)) ** 3 * math.exp(-(x / 0.07) ** 2)
    return cross + math.exp(-((x * x + y * y) / 0.05)) * 0.9


def shine(frames=12):
    """A strip of light passes over the letters, one picture below another."""
    banner = Image.open(TEXTURES + "s_sprite6545_0.png").convert("RGBA")
    width, height = banner.size
    pixels = banner.load()
    sheet = Image.new("RGBA", (width, height * frames))
    out = sheet.load()
    for frame in range(frames):
        middle = -60 + (width + 120) * frame / (frames - 1)
        for y in range(height):
            for x in range(width):
                r, g, b, a = pixels[x, y]
                bright = (r + g) / 2 > 110 and a > 100
                light = math.exp(-((x + (y - height / 2) * 0.6 - middle) / 20) ** 2)
                out[x, y + frame * height] = (255, 250, 215, int(235 * light) if bright else 0)
    sheet.save(TEXTURES + "reward_shine.png")


def save(name, seconds, peak, sample):
    count = int(RATE * seconds)
    data = [sample(i / RATE) * min(1, (count - i) / 600) for i in range(count)]
    loudest = max(map(abs, data))
    os.makedirs(SOUNDS, exist_ok=True)
    with wave.open(SOUNDS + name + ".wav", "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(b"".join(struct.pack("<h", int(v / loudest * peak * 32767)) for v in data))


def tones(at, pitches, fade):
    return sum(math.sin(math.tau * pitch * at) for pitch in pitches) * math.exp(-at * fade)


def impact(at):
    # A falling thump; its phase is the integral of 45 + 90 exp(-18 t) Hz.
    thump = math.sin(math.tau * (45 * at + 5 * (1 - math.exp(-18 * at)))) * math.exp(-at * 5)
    return min(1, at * 400) * (thump + 0.12 * random.uniform(-1, 1) * math.exp(-at * 22))


draw("reward_rays", 512, rays)
draw("reward_glow", 256, lambda x, y: max(0, 1 - math.hypot(x, y)) ** 2)
draw("reward_ring", 256, ring)
draw("reward_spark", 64, spark)
shine()
save("impact", 0.9, 0.9, impact)
save("tick", 0.06, 0.6, lambda at: tones(at, (2637, 3951), 70))
save("chime", 1.1, 0.7, lambda at: tones(at, (2093, 4186), 5) + 0.7 * (tones(at - 0.07, (3136, 6272), 6) if at > 0.07 else 0))
