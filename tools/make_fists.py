#!/usr/bin/env python3
"""Make the sounds of a fist fight: a swing through the air, a punch and a kick
that land. Always gives the same files."""

import math
import random
import struct
import wave
from pathlib import Path

RATE = 44100
TARGET = Path(__file__).resolve().parent.parent / "assets/audio/fists"


def low_pass(samples, frequency):
    share = 1 - math.exp(-2 * math.pi * frequency / RATE)
    level, out = 0.0, []
    for sample in samples:
        level += share * (sample - level)
        out.append(level)
    return out


def high_pass(samples, frequency):
    return [sample - low for sample, low in zip(samples, low_pass(samples, frequency))]


def noise(rng, seconds):
    return [rng.uniform(-1, 1) for _ in range(int(RATE * seconds))]


def swing(rng):
    air = high_pass(low_pass(low_pass(noise(rng, 0.2), 2200), 2200), 500)
    count = len(air)
    return [sample * math.sin(math.pi * (i / count) ** 0.7) ** 3 for i, sample in enumerate(air)]


def blow(rng, start, end, seconds, crack):
    """A thump whose tone drops from `start` to `end` Hz, with a crack on top."""
    count, phase, out = int(RATE * seconds), 0.0, []
    skin = low_pass(low_pass(noise(rng, seconds), crack), crack)
    for i in range(count):
        at = i / RATE
        phase += 2 * math.pi * (end + (start - end) * math.exp(-at * 45)) / RATE
        body = math.sin(phase) * math.exp(-at * 26)
        fade = min(1.0, i / 40) * min(1.0, (count - i) / 400)
        out.append((body + 2.6 * skin[i] * math.exp(-at * 75)) * fade)
    return out


def save(name, samples, peak):
    loudest = max(abs(sample) for sample in samples)
    data = [int(sample / loudest * peak * 32767) for sample in samples]
    TARGET.mkdir(parents=True, exist_ok=True)
    with wave.open(str(TARGET / f"{name}.wav"), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(struct.pack(f"<{len(data)}h", *data))


rng = random.Random(3)
save("swing", swing(rng), 0.6)
save("punch", blow(rng, 210, 85, 0.2, 2600), 0.9)
save("kick", blow(rng, 150, 55, 0.3, 1500), 0.95)
