"""The body armour of Weapon-Nation's list, in the shape of the weapon pictures.

    python3 -I tools/make_armor_icon.py

The vest that lies on the table, `tex_barmor` (64 by 64), is put in the middle
of a clear picture as large as `s_HUD_Weapons_*` (100 by 60), so that the
names in the dealer's list stand in one line. Writes
assets/textures/hud_armor.png.
"""
from pathlib import Path

from PIL import Image

TEXTURES = Path(__file__).resolve().parent.parent / 'assets' / 'textures'


def main():
    vest = Image.open(TEXTURES / 'b_tex_barmor.png').convert('RGBA').resize((60, 60), Image.LANCZOS)
    icon = Image.new('RGBA', (100, 60))
    icon.alpha_composite(vest, (20, 0))
    icon.save(TEXTURES / 'hud_armor.png', optimize=True)


if __name__ == '__main__':
    main()
