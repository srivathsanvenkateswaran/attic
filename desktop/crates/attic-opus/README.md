# attic-opus

Opus support for the desktop decoders. `codecs()` returns a symphonia codec registry with the
default decoders plus Opus, so `attic-audio` and `attic-analysis` can open Opus files.

The decoder reads `OpusHead` from the codec parameters, applies the Q7.8 output gain, handles
channel mapping families 0 and 1, and trims the pre-skip and end padding the Ogg demuxer reports.
It returns an error on empty packets instead of asking libopus for concealment.

`opus-decoder` was tried first. Version 0.1.1 panics on ordinary ffmpeg-encoded stereo files: a
shift overflow in CELT transient handling. This crate uses `symphonia-adapter-libopus` with its
bundled libopus instead. Building that bundled copy needs `cmake` on the build machine.
