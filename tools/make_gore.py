#!/usr/bin/env python3
"""Draw the cut end of a limb, `assets/textures/gore_meat.png`: flesh around a
bone. Needs Pillow."""

import math
import random
from pathlib import Path

from PIL import Image, ImageFilter

SIZE = 64
random.seed(7)
# Strands of flesh run around the bone in wedges of different reds.
WEDGES = [random.uniform(-26, 26) for _ in range(11)]
picture = Image.new("RGB", (SIZE, SIZE))
for y in range(SIZE):
    for x in range(SIZE):
        across, down = (x + 0.5) / SIZE * 2 - 1, (y + 0.5) / SIZE * 2 - 1
        far = math.hypot(across, down)
        wedge = int((math.atan2(down, across) / math.tau + 0.5) * len(WEDGES)) % len(WEDGES)
        noise = random.uniform(-16, 16) + WEDGES[wedge]
        if far < 0.13:
            colour = (120 + noise / 2, 40, 34)
        elif far < 0.27:
            colour = (224 + noise / 3, 206 + noise / 3, 176)
        elif far < 0.33:
            colour = (92, 8, 8)
        elif far < 0.84:
            colour = (150 + noise, 16 + noise / 5, 16)
        else:
            colour = (88 + noise / 2, 4, 6)
        picture.putpixel((x, y), tuple(int(max(0, min(255, part))) for part in colour))
target = Path(__file__).resolve().parent.parent / "assets/textures/gore_meat.png"
picture.filter(ImageFilter.GaussianBlur(0.7)).save(target)
