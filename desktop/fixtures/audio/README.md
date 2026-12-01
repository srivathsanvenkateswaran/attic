# Audio fixtures

Small, invented sine tones for `attic-audio`'s tests. No music or recorded audio is included.
Made with ffmpeg (Homebrew) on 2026-11-26, all under 100 KB:

```
ffmpeg -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=0.4" \
  -ac 2 -c:a pcm_s16le whole.wav
ffmpeg -i whole.wav -af "atrim=start_sample=0:end_sample=9600"   -c:a pcm_s16le join-a.wav
ffmpeg -i whole.wav -af "atrim=start_sample=9600:end_sample=19200" -c:a pcm_s16le join-b.wav
ffmpeg -i join-a.wav -c:a libmp3lame -b:a 64k tone.mp3
ffmpeg -i join-a.wav -c:a aac -b:a 64k tone.m4a
ffmpeg -i join-a.wav -c:a alac tone-alac.m4a
ffmpeg -i join-a.wav -c:a flac tone.flac
ffmpeg -i join-a.wav -c:a vorbis -b:a 64k -strict experimental tone.ogg
ffmpeg -i join-a.wav -c:a pcm_s16le tone.aiff
ffmpeg -f lavfi -i "sine=frequency=660:sample_rate=44100:duration=0.2" \
  -ac 2 -c:a pcm_s16le tone-44k.wav
ffmpeg -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=0.2" \
  -ac 2 -c:a libopus -b:a 32k tone.opus
./make_opus_fixtures.sh
```

`join-a.wav` and `join-b.wav` are two halves of one sine wave, so a sample-accurate join sounds
like one unbroken tone. `whole.wav` was a temporary file and is not committed. The script also
makes mono and stereo Opus files with 32-bit float reference decodes from ffmpeg, and a longer
mono Opus file for `attic-analysis`. It needs ffmpeg (Homebrew).
