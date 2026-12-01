#!/usr/bin/env python3
"""Regenerates the small fixtures in tests/artwork_lyrics/fixtures.

    python3 desktop/crates/attic-library/tests/artwork_lyrics/make_fixtures.py

ffmpeg writes the audio, covers and the tags it supports. ID3 USLT and SYLT frames are added by the
Rust tests with lofty, since ffmpeg writes MP3 lyrics as a TXXX frame instead. Every lyric line here
is invented for these fixtures.
"""

import pathlib
import subprocess

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent
OUT = ROOT / "fixtures"

MP3_LYRICS = "Morning window\nTea cups on the sill"
M4A_LYRICS = "[00:00.50]First bell\n[00:01.20]Second bell"
FLAC_LYRICS = "Quiet street after rain"
OPUS_LYRICS = "Opus words"
LRC = "[ti:Fixture]\n[00:00.40]Morning window\n[00:01.80]Tea cups on the sill\n[ar:Made up]"


def ffmpeg(args):
    subprocess.run(
        ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args],
        check=True,
    )


def silence():
    return [
        "-f", "lavfi", "-i", "anullsrc=r=8000:cl=mono", "-t", "0.3",
    ]


def image(colour, path):
    ffmpeg([
        "-f", "lavfi", "-i", f"color=c={colour}:s=160x120",
        "-frames:v", "1", "-q:v", "5", str(path),
    ])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "sidecar_names").mkdir(exist_ok=True)
    (OUT / "broken").mkdir(exist_ok=True)

    cover = OUT / "cover.jpg"
    image("0x334466", cover)

    # MP3 with an embedded front cover. The tests write its USLT and SYLT frames with lofty.
    ffmpeg([
        *silence(), "-c:a", "libmp3lame", "-b:a", "8k",
        "-write_xing", "0", "-id3v2_version", "0", str(OUT / "silent.mp3"),
    ])
    ffmpeg([
        "-i", str(OUT / "silent.mp3"), "-i", str(cover),
        "-map", "0:a", "-map", "1:v", "-c:a", "copy", "-c:v", "copy",
        "-id3v2_version", "3", "-metadata:s:v", "title=Album cover",
        "-metadata:s:v", "comment=Cover (front)", str(OUT / "mp3_cover.mp3"),
    ])

    # M4A with an attached picture and lyrics in the ©lyr atom, both with moov first and last.
    m4a = [
        *silence(), "-f", "lavfi", "-i", "color=c=0x664433:s=160x120",
        "-map", "0:a", "-map", "1:v", "-c:a", "aac", "-b:a", "8k",
        "-c:v", "mjpeg", "-frames:v", "1", "-metadata", f"lyrics={M4A_LYRICS}",
        "-metadata:s:v", "title=Album cover",
        "-metadata:s:v", "comment=Cover (front)", "-disposition:v", "attached_pic",
    ]
    ffmpeg([*m4a, "-movflags", "+faststart", str(OUT / "m4a_cover_lyr.m4a")])
    ffmpeg([*m4a, str(OUT / "m4a_moov_last.m4a")])

    # FLAC with a LYRICS comment and a cover.jpg beside it.
    ffmpeg([
        *silence(), "-c:a", "flac", "-metadata", f"lyrics={FLAC_LYRICS}",
        str(OUT / "flac_lyrics.flac"),
    ])
    (OUT / "flac_lyrics.jpg").write_bytes(cover.read_bytes())

    # Ogg Opus stores lyrics in a Vorbis comment like FLAC does.
    ffmpeg([
        *silence(), "-c:a", "libopus", "-b:a", "8k",
        "-metadata", f"lyrics={OPUS_LYRICS}", str(OUT / "lyrics.opus"),
    ])

    # A song with no cover and an .lrc beside it.
    (OUT / "sidecar.mp3").write_bytes((OUT / "silent.mp3").read_bytes())
    (OUT / "sidecar.lrc").write_text(LRC, encoding="utf-8")
    (OUT / "plain.mp3").write_bytes((OUT / "silent.mp3").read_bytes())

    # Sidecar names are matched without regard to case or image extension.
    (OUT / "sidecar_names" / "quiet.mp3").write_bytes((OUT / "silent.mp3").read_bytes())
    # This ffmpeg build has no WebP encoder, so Pillow writes that one image.
    Image.new("RGB", (160, 120), (34, 51, 68)).save(
        OUT / "sidecar_names" / "FRONT.WEBP", format="WEBP"
    )
    (OUT / "sidecar_names" / "folder.PNG").write_bytes((OUT / "cover.jpg").read_bytes())

    # A sidecar that isn't an image must not make the reader panic.
    (OUT / "broken" / "track.mp3").write_bytes((OUT / "silent.mp3").read_bytes())
    (OUT / "broken" / "cover.jpg").write_text("this is not a picture\n", encoding="utf-8")

    for path in sorted(OUT.rglob("*")):
        if path.is_file():
            print(f"{path.relative_to(ROOT)}: {path.stat().st_size} bytes")


if __name__ == "__main__":
    main()
