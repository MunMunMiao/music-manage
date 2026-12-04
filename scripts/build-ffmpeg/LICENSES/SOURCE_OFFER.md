# Audio sidecars: source and build information

Music Manage ships `ffmpeg` and `ffprobe` as separate executables. Its audio-only FFmpeg configuration disables FFmpeg's optional GPL and version-3 components. The bundled `LGPL-2.1.txt` is FFmpeg's `COPYING.LGPLv2.1`; FFmpeg's own license notice permits LGPL 2.1 or later. The executables also link LAME and Opus. Read `LAME-NOTICE.md` (including the mpglib licensing caveat) and `libopus-NOTICE.md` for those components. The application's CC0 dedication does not cover any of them.

## Matching upstream source

| Component | Release archive | SHA-256 |
|---|---|---|
| FFmpeg 9.0.2 | https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz | 8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e |
| LAME 3.100 | https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz | ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e |
| Opus 1.6.1 | https://downloads.xiph.org/releases/opus/opus-1.6.1.tar.gz | 6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1 |

The builds described here configure the unmodified upstream archives. `scripts/build-ffmpeg/versions.env` pins their versions and hashes. `build.sh` (macOS) and `build-windows.sh` (MSVC) contain the build commands for each target. On macOS, `--disable-decoder` is a LAME configure option, not an FFmpeg option: the LAME encoder and FFmpeg's native MP3 decoding remain enabled. The Windows build uses a different makefile; do not use macOS build information for a Windows binary. The two build scripts and `versions.env` are in the application resources. The macOS script checks the FFmpeg archive signature when `gpg` is available; it always checks the archive hashes.

## Redistribution

Provide recipients with the matching source archives, these build scripts, the target's `BUILD_INFO.txt` and `SHA256SUMS`, and any patches used, on the same medium or from the same download location as the binaries. Match the actual sidecar hashes before pairing an installer with source. The installed notices are not substitutes for corresponding source, and the upstream links above are not a written offer to provide it later. For TagLib and its nested utfcpp checkout, see `licenses/taglib/NOTICE.txt`.

FFmpeg's upstream sources include JPEG DCT routines by Thomas G. Lane. For those routines: this software is based in part on the work of the Independent JPEG Group. Consult FFmpeg's `LICENSE.md` and the individual source notices when changing the components included in a build.
