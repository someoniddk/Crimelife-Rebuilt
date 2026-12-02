#!/usr/bin/env python3
"""Create natural-color player and pedestrian skin atlases.

The original GameMaker texture exports contain blue-cast skin pixels. Keep the
source exports intact and only shift blue/cyan skin pixels in the head, neck,
and hand atlas regions. The extracted front-hair patch also has a blue cast, so
that patch is neutralized to a dark brown while preserving its light and shade.
"""

from __future__ import annotations

import colorsys
from pathlib import Path

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
TEXTURES = ROOT / "assets" / "textures"
OUTPUT = TEXTURES / "skinfix"
ATLAS_REGIONS = (
    (0, 16, 64, 96, 0.11),      # face
    (0, 96, 128, 128, 0.11),    # neck and hand atlas
    (128, 96, 192, 128, 0.40),  # hand unwrap beside the shirt
)


def warm_blue_skin(path: Path) -> int:
    image = Image.open(path).convert("RGBA")
    pixels = image.load()
    changed = 0

    for left, top, right, bottom, min_value in ATLAS_REGIONS:
        right = min(right, image.width)
        bottom = min(bottom, image.height)
        for y in range(top, bottom):
            for x in range(left, right):
                r, g, b, a = pixels[x, y]
                if a == 0:
                    continue
                hue, saturation, value = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
                # The atlases use blue and blue-violet for skin shadows as well
                # as highlights. Ignore neutral greys so the eyes and hair stay
                # untouched, and retain each pixel's original light and shade.
                if saturation < 0.10 or not 0.50 <= hue <= 0.78 or value < min_value:
                    continue
                warm_saturation = max(0.20, min(0.43, saturation * 0.72 + 0.12))
                rr, gg, bb = colorsys.hsv_to_rgb(0.075, warm_saturation, value)
                pixels[x, y] = (round(rr * 255), round(gg * 255), round(bb * 255), a)
                changed += 1

    OUTPUT.mkdir(parents=True, exist_ok=True)
    image.save(OUTPUT / path.name)
    return changed


def neutralize_blue_hair(path: Path) -> int:
    repaired_path = OUTPUT / path.name
    image = Image.open(repaired_path if repaired_path.exists() else path).convert("RGBA")
    pixels = image.load()
    changed = 0

    # Front hair uses the top-left patch; the back-of-head unwrap sits beside
    # the face. On the pedestrian atlases that unwrap extends to row 96 too.
    regions = ((0, 0, 64, 16), (64, 0, 128, 96))
    for left, top, right, bottom in regions:
        right = min(right, image.width)
        bottom = min(bottom, image.height)
        for y in range(top, bottom):
            for x in range(left, right):
                r, g, b, a = pixels[x, y]
                if a == 0:
                    continue
                hue, saturation, _ = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
                if saturation < 0.10 or not 0.50 <= hue <= 0.78:
                    continue

                luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b
                pixels[x, y] = (
                    round(min(255, luminance * 0.95)),
                    round(min(255, luminance * 0.70)),
                    round(min(255, luminance * 0.49)),
                    a,
                )
                changed += 1

    OUTPUT.mkdir(parents=True, exist_ok=True)
    image.save(OUTPUT / path.name)
    return changed


def main() -> None:
    atlases = sorted(TEXTURES.glob("s_tex_plbody_*.png"))
    atlases += sorted(TEXTURES.glob("s_tex_peds_*.png"))
    if not atlases:
        raise SystemExit(f"No character atlases found in {TEXTURES}")
    for atlas in atlases:
        skin_pixels = warm_blue_skin(atlas)
        hair_pixels = neutralize_blue_hair(atlas)
        print(
            f"{atlas.name}: warmed {skin_pixels} skin pixels and "
            f"neutralized {hair_pixels} blue hair pixels"
        )


if __name__ == "__main__":
    main()
