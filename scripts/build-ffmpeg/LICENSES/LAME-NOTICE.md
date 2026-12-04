# LAME 3.100

Music Manage's FFmpeg build uses the LAME MP3 encoder (`libmp3lame`) as a static library. LAME's project sites are <https://lame.sourceforge.io/> and <http://www.mp3dev.org/>. The corresponding release archive and checksum are in `SOURCE_OFFER.md`.

The release includes the GNU Library General Public License, version 2 (`COPYING`, reproduced as `LGPL-2.0.txt`); the encoder source headers permit version 2 or later. The upstream README credits The LAME Project (1999–2011), Mark Taylor (1999–2001), Michael Cheng (1998), and Michael Hipp (1995–1997, mpglib). Individual files retain their own notices.

**macOS (Apple Silicon only):** the macOS build configures LAME with `--disable-decoder` and checks the installed static library and both final sidecars. It uses LAME only to encode MP3; MP3 decoding is provided by FFmpeg's own `mp3` and `mp3float` decoders. The unmodified LAME source archive still contains the mpglib/hip sources. Retain their notices when distributing that source.

**Windows and older binaries:** this macOS change does not apply to the MSVC build or retroactively to existing packages. LAME 3.100's top-level README says “MPGLIB is released under the GPL.” In the same archive, `mpglib/README` describes hip as LGPL, and `mpglib/interface.c` specifies Library GPL 2 or later. For binaries that include this decoder, resolve the applicable terms before distribution or rebuild without it and verify the result. FFmpeg's `--disable-gpl` flag does not settle the terms of external libraries. No CC0 dedication is made for LAME.
