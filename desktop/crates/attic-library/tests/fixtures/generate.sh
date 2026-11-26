#!/bin/bash
# Regenerates the small audio fixtures used by the attic-library tests.
# Each file is a one-second invented sine tone with invented tags, under 60 KB.
set -euo pipefail
cd "$(dirname "$0")"

tags=(
  -metadata title="Fixture Song"
  -metadata artist="Fixture Artist"
  -metadata album="Fixture Album"
  -metadata album_artist="Fixture Album Artist"
  -metadata composer="Fixture Composer"
  -metadata genre="Fixture Genre"
  -metadata track="3/12"
  -metadata date="2024"
  -metadata REPLAYGAIN_TRACK_GAIN="-6.48 dB"
  -metadata REPLAYGAIN_TRACK_PEAK="0.988312"
  -metadata REPLAYGAIN_ALBUM_GAIN="-7.10 dB"
  -metadata REPLAYGAIN_ALBUM_PEAK="0.950000"
)

tone="sine=frequency=440:duration=1:sample_rate=8000"
album="Music/Artist/Album"
mkdir -p "$album" Music/.hidden Music/Ringtones

encode() {
  local output="$1"; shift
  ffmpeg -hide_banner -loglevel error -y -f lavfi -i "$tone" -ac 1 "${tags[@]}" "$@" "$output"
  local bytes
  bytes=$(wc -c <"$output" | tr -d ' ')
  if [ "$bytes" -ge 61440 ]; then
    echo "fixture too large: $output ($bytes bytes)" >&2
    exit 1
  fi
}

encode "$album/01 Sine.mp3" -c:a libmp3lame -b:a 32k
# ffmpeg writes either standard atoms or freeform ReplayGain atoms for MP4, not both. This file
# keeps the standard atoms; ReplayGain is covered by the other formats and the parse tests.
encode "$album/02 Sine.m4a" -c:a aac -b:a 32k
encode "$album/03 Sine.flac" -c:a flac
encode "$album/04 Sine.ogg" -strict -2 -ac 2 -c:a vorbis -b:a 32k
encode "$album/05 Sine.opus" -c:a libopus -b:a 24k
encode "$album/06 Sine.wav" -c:a pcm_s16le -ar 8000 -write_id3v2 1
encode "Music/.hidden/Secret.mp3" -c:a libmp3lame -b:a 32k -metadata title="Hidden Song"
encode "Music/Ringtones/Bell.mp3" -c:a libmp3lame -b:a 32k -metadata title="Bell"

printf 'not audio\n' >Music/notes.txt

ls -l "$album" Music/.hidden Music/Ringtones Music/notes.txt
