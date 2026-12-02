#!/usr/bin/env python3
"""Keep extracted audio and make Bevy-compatible PCM WAV copies."""

from __future__ import annotations

import shutil
import subprocess
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
AUDIO = ROOT / "assets" / "audio"
ORIGINALS = AUDIO / "source"


def main() -> None:
    sources = sorted(AUDIO.glob("*.wav"))
    if not sources:
        raise SystemExit(f"No extracted WAV files found in {AUDIO}")
    ORIGINALS.mkdir(parents=True, exist_ok=True)

    for source in sources:
        original = ORIGINALS / source.name
        if not original.exists():
            shutil.copy2(source, original)
        with tempfile.NamedTemporaryFile(suffix=".wav", dir=AUDIO, delete=False) as temporary:
            converted = Path(temporary.name)
        try:
            result = subprocess.run(
                [
                    "ffmpeg", "-hide_banner", "-loglevel", "error", "-y",
                    "-i", str(original), "-map", "0:a:0", "-c:a", "pcm_s16le",
                    "-ar", "44100", str(converted),
                ],
                capture_output=True,
                text=True,
            )
            if result.returncode != 0:
                print(f"skipped {source.name}: {result.stderr.strip()}")
                continue
            converted.replace(source)
        finally:
            converted.unlink(missing_ok=True)
        print(f"normalized {source.name}")


if __name__ == "__main__":
    main()
