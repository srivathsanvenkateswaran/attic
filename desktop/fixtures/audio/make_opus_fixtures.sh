#!/bin/bash
# Generates the Opus fixtures and the reference PCM ffmpeg decodes from them.
# Run from any directory; ffmpeg (Homebrew) is required. The .wav references are
# 32-bit float and carry libopus's own output, so a test can compare our decoder
# sample by sample without depending on how ffmpeg writes a WAV header.
set -euo pipefail
cd "$(dirname "$0")"

ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=0.4" \
  -ac 1 -c:a libopus -b:a 64k tone-mono.opus
ffmpeg -y -loglevel error \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=0.4" \
  -f lavfi -i "sine=frequency=660:sample_rate=48000:duration=0.4" \
  -filter_complex "[0:a][1:a]join=inputs=2:channel_layout=stereo[a]" -map "[a]" \
  -c:a libopus -b:a 96k tone-stereo.opus

ffmpeg -y -loglevel error -i tone-mono.opus -c:a pcm_f32le tone-mono-ref.wav
ffmpeg -y -loglevel error -i tone-stereo.opus -c:a pcm_f32le tone-stereo-ref.wav

# Seek tests need enough audio after the target to let libopus rebuild its prediction state.
ffmpeg -y -loglevel error \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=1.2" \
  -f lavfi -i "sine=frequency=660:sample_rate=48000:duration=1.2" \
  -filter_complex "[0:a][1:a]join=inputs=2:channel_layout=stereo[a]" -map "[a]" \
  -c:a libopus -b:a 96k tone-long-stereo.opus

# Analysis tests read a second long enough to clear their one-second duration check.
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=1.0" \
  -ac 1 -c:a libopus -b:a 64k ../../crates/attic-analysis/tests/fixtures/tone-mono.opus
