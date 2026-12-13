#!/usr/bin/env python3
"""Makes the spotlight of the main menu.

The original subtracts `sprite1`, a black disc on white, from the picture. What
is left is the same as under black paint with a soft hole in it, and that is
what this writes to assets/textures/menu_spot.png.
Run it from the project directory: python3 tools/make_menu.py
"""
from PIL import Image

TEXTURES = "assets/textures/"
disc = Image.open(TEXTURES + "s_sprite1_0.png").convert("L")
paint = Image.new("RGBA", disc.size, (0, 0, 0, 255))
paint.putalpha(disc)
paint.save(TEXTURES + "menu_spot.png")
