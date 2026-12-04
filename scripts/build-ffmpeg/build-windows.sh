#!/usr/bin/env bash
# UNVERIFIED BUILD SCRIPT.
#
# This script has NOT been executed by the project: it needs a Windows host
# with the MSVC toolchain and cannot run on macOS. It is written for the
# GitHub Actions windows-latest image using an MSYS2 shell (setup-msys2) with
# the MSVC environment exported by ilammy/msvc-dev-cmd.
#
# Usage: ./build-windows.sh [x86_64-pc-windows-msvc]
#
# Output: out/x86_64-pc-windows-msvc/ffmpeg-x86_64-pc-windows-msvc.exe and
# ffprobe-x86_64-pc-windows-msvc.exe (Tauri sidecar naming), plus SHA256SUMS
# and BUILD_INFO.txt.
#
# Prerequisites (GitHub Actions windows-latest):
#   - MSYS2 with bash, curl, tar, make, cmake, pkg-config, nasm
#   - Visual Studio 2022 Build Tools (cl.exe, nmake.exe, lib.exe on PATH,
#     INCLUDE/LIB/LIBPATH set by the MSVC developer environment)
#   - gpg is optional: when present the FFmpeg signature is verified against
#     the pinned release key, as build.sh does on macOS.
#
# Sources are downloaded into work/, checked with sha256sum before extraction
# and, for FFmpeg, against the detached release signature.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=versions.env
. "$SCRIPT_DIR/versions.env"

TRIPLE=${1:-x86_64-pc-windows-msvc}
if [ "$TRIPLE" != "x86_64-pc-windows-msvc" ]; then
  printf 'error: unsupported target triple %s (only x86_64-pc-windows-msvc)\n' "$TRIPLE" >&2
  exit 2
fi

log() { printf '==> %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

case "$(uname -s)" in
  MINGW*|MSYS*) ;;
  *) die "this script must run in an MSYS2/MINGW bash on Windows" ;;
esac
command -v cl >/dev/null 2>&1 || die "cl.exe not found: export the MSVC developer environment first"
command -v nmake >/dev/null 2>&1 || die "nmake.exe not found: export the MSVC developer environment first"
for tool in curl tar make cmake pkg-config sha256sum cygpath nasm; do
  command -v "$tool" >/dev/null 2>&1 || die "required tool not found: $tool"
done
[ -n "${INCLUDE:-}" ] || die "INCLUDE is not set; run inside an MSVC developer prompt"

WORK_DIR="$SCRIPT_DIR/work"
OUT_DIR="$SCRIPT_DIR/out/$TRIPLE"
PREFIX="$WORK_DIR/prefix-$TRIPLE"
mkdir -p "$WORK_DIR" "$OUT_DIR" "$PREFIX"
JOBS=${JOBS:-$(nproc)}

# Native (mixed) paths so cl.exe, lib.exe and link.exe accept them.
WIN_PREFIX=$(cygpath -m "$PREFIX")

# ---------------------------------------------------------------------------
# FFmpeg configure line
# ---------------------------------------------------------------------------
#
# Same component set as build.sh: docs/desktop-redesign.md section 3.4 plus the
# tta and shorten demuxers/decoders that the section 6.1 extension whitelist
# needs. MSVC translates -lmp3lame to mp3lame.lib and -lopus to opus.lib, so
# LAME and Opus must be installed under exactly those names.
#
# The configure line is part of the identity of the shipped binaries: the
# "already built" fast path only applies while the stamp still matches it.

FFMPEG_BUILD_DIR="$WORK_DIR/build-ffmpeg-$TRIPLE"
mkdir -p "$FFMPEG_BUILD_DIR"

CONFIGURE_ARGS=(
  --prefix="$PREFIX"
  --toolchain=msvc
  --arch=x86_64
  --target-os=win32
  --disable-everything
  --disable-autodetect
  --disable-network
  --disable-doc
  --disable-ffplay
  --enable-small
  --disable-gpl
  --disable-version3
  --enable-libmp3lame
  --enable-libopus
  --enable-protocol=file,pipe
  --enable-demuxer=aac,aiff,ape,asf,dsf,iff,flac,matroska,mov,mp3,mpc,mpc8,ogg,shorten,tak,tta,w64,wav,wv
  --enable-decoder=aac,alac,ape,dsd_lsbf,dsd_lsbf_planar,dsd_msbf,dsd_msbf_planar,flac,mp3,mp3float,mpc7,mpc8,opus,shorten,tak,tta,vorbis,wavpack,wmalossless,wmapro,wmav1,wmav2,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le
  --enable-encoder=aac,alac,flac,libmp3lame,libopus,pcm_s16le,pcm_s24le
  --enable-muxer=flac,ipod,mp3,mp4,ogg,opus,wav,null
  --enable-parser=aac,flac,mpegaudio,opus,vorbis
  --enable-filter=aformat,anull,aresample,volume
  --pkg-config-flags=--static
  --extra-cflags="-I$WIN_PREFIX/include"
  --extra-ldflags="-L$WIN_PREFIX/lib"
)

CONFIG_STAMP="$FFMPEG_BUILD_DIR/.configure-args"
CONFIG_SIGNATURE=$(printf '%s\n' "${CONFIGURE_ARGS[@]}")

if [ -f "$OUT_DIR/ffmpeg-$TRIPLE.exe" ] && [ -f "$OUT_DIR/ffprobe-$TRIPLE.exe" ] &&
   grep -qx "FFmpeg version: $FFMPEG_VERSION" "$OUT_DIR/BUILD_INFO.txt" 2>/dev/null &&
   [ -f "$CONFIG_STAMP" ] && [ "$(cat "$CONFIG_STAMP")" = "$CONFIG_SIGNATURE" ]; then
  log "Windows sidecars are already built; nothing to do"
  exit 0
fi

ensure_download() {
  local url=$1 sha=$2 archive=$3
  mkdir -p "$(dirname "$archive")"
  if [ -f "$archive" ] && printf '%s  %s\n' "$sha" "$archive" | sha256sum -c - >/dev/null 2>&1; then
    return 0
  fi
  log "Downloading $(basename "$archive")"
  rm -f "$archive"
  curl -fL --retry 3 --connect-timeout 20 -o "$archive" "$url"
  printf '%s  %s\n' "$sha" "$archive" | sha256sum -c - >/dev/null 2>&1 ||
    die "SHA-256 mismatch for $archive"
  log "SHA-256 verified: $(basename "$archive")"
}

ensure_extracted() {
  if [ -d "$2" ]; then
    return 0
  fi
  log "Extracting $(basename "$1")"
  tar -xf "$1" -C "$(dirname "$2")"
  [ -d "$2" ] || die "expected source directory missing after extraction: $2"
}

verify_ffmpeg_signature() {
  # verify_ffmpeg_signature <archive> <signature>
  if ! command -v gpg >/dev/null 2>&1; then
    log "gpg not found; skipping FFmpeg signature check (SHA-256 already verified)"
    return 0
  fi
  local gpg_home="$WORK_DIR/gpg-home"
  local key_file="$WORK_DIR/ffmpeg-devel.asc"
  local sig=$2
  mkdir -p "$gpg_home"
  chmod 700 "$gpg_home"
  if [ ! -f "$key_file" ]; then
    log "Downloading FFmpeg release signing key"
    curl -fL --retry 3 --connect-timeout 20 -o "$key_file" "$FFMPEG_GPG_KEY_URL"
  fi
  if [ ! -f "$sig" ]; then
    log "Downloading FFmpeg source signature"
    curl -fL --retry 3 --connect-timeout 20 -o "$sig" "$FFMPEG_SIG_URL"
  fi
  GNUPGHOME="$gpg_home" gpg --batch --quiet --import "$key_file" 2>/dev/null ||
    die "could not import the FFmpeg release signing key"
  # A good signature is not enough: any key in the keyring can make one. The
  # VALIDSIG status line pins the signer to the release key fingerprint.
  if GNUPGHOME="$gpg_home" gpg --batch --status-fd 1 --verify "$sig" "$1" \
      >"$WORK_DIR/gpg-verify.status" 2>"$WORK_DIR/gpg-verify.log" &&
     grep -qE "^\[GNUPG:\] VALIDSIG $FFMPEG_GPG_FINGERPRINT( |$)" "$WORK_DIR/gpg-verify.status"; then
    log "GPG signature verified with key $FFMPEG_GPG_FINGERPRINT: $(basename "$1")"
  else
    cat "$WORK_DIR/gpg-verify.log" >&2
    die "GPG signature verification failed for $1 (expected signer $FFMPEG_GPG_FINGERPRINT)"
  fi
}

FFMPEG_DIR="$WORK_DIR/ffmpeg-$FFMPEG_VERSION"
FFMPEG_ARCHIVE="$FFMPEG_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz"
FFMPEG_SIG="$FFMPEG_ARCHIVE.asc"
FFMPEG_SRC="$FFMPEG_DIR/ffmpeg-$FFMPEG_VERSION"
LAME_DIR="$WORK_DIR/lame-$LAME_VERSION"
LAME_ARCHIVE="$LAME_DIR/lame-$LAME_VERSION.tar.gz"
LAME_SRC="$LAME_DIR/lame-$LAME_VERSION"
OPUS_DIR="$WORK_DIR/opus-$OPUS_VERSION"
OPUS_ARCHIVE="$OPUS_DIR/opus-$OPUS_VERSION.tar.gz"
OPUS_SRC="$OPUS_DIR/opus-$OPUS_VERSION"

ensure_download "$FFMPEG_URL" "$FFMPEG_SHA256" "$FFMPEG_ARCHIVE"
verify_ffmpeg_signature "$FFMPEG_ARCHIVE" "$FFMPEG_SIG"
ensure_extracted "$FFMPEG_ARCHIVE" "$FFMPEG_SRC"
ensure_download "$LAME_URL" "$LAME_SHA256" "$LAME_ARCHIVE"
ensure_extracted "$LAME_ARCHIVE" "$LAME_SRC"
ensure_download "$OPUS_URL" "$OPUS_SHA256" "$OPUS_ARCHIVE"
ensure_extracted "$OPUS_ARCHIVE" "$OPUS_SRC"

# ---------------------------------------------------------------------------
# LAME: static libmp3lame via the project's MSVC makefile
# ---------------------------------------------------------------------------
# MSVC links -lmp3lame as mp3lame.lib, which is therefore the install name.

if [ ! -f "$PREFIX/lib/mp3lame.lib" ]; then
  log "Building LAME $LAME_VERSION (static libmp3lame)"
  ( cd "$LAME_SRC" &&
    cmd //c "nmake -f Makefile.MSVC MSVCVER=Win64 ASM=NO COMP=MS libmp3lame-static.lib" )
  mkdir -p "$PREFIX/lib" "$PREFIX/include/lame"
  cp "$LAME_SRC/output/libmp3lame-static.lib" "$PREFIX/lib/mp3lame.lib"
  cp "$LAME_SRC/include/lame.h" "$PREFIX/include/lame/lame.h"
fi

# ---------------------------------------------------------------------------
# Opus: static opus.lib via CMake + VS 2022
# ---------------------------------------------------------------------------

if [ ! -f "$PREFIX/lib/opus.lib" ]; then
  log "Building Opus $OPUS_VERSION (static libopus)"
  cmake -S "$OPUS_SRC" -B "$WORK_DIR/build-opus-$TRIPLE" \
    -G "Visual Studio 17 2022" -A x64 \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$WIN_PREFIX" \
    -DOPUS_BUILD_SHARED_LIBRARY=OFF \
    -DOPUS_BUILD_TESTING=OFF \
    -DOPUS_BUILD_PROGRAMS=OFF \
    -DBUILD_TESTING=OFF
  cmake --build "$WORK_DIR/build-opus-$TRIPLE" --config Release -j "$JOBS"
  cmake --install "$WORK_DIR/build-opus-$TRIPLE" --config Release
fi

# ---------------------------------------------------------------------------
# FFmpeg with the MSVC toolchain
# ---------------------------------------------------------------------------

if [ ! -f "$CONFIG_STAMP" ] || [ "$(cat "$CONFIG_STAMP")" != "$CONFIG_SIGNATURE" ]; then
  log "Configuring FFmpeg $FFMPEG_VERSION for $TRIPLE"
  (
    cd "$FFMPEG_BUILD_DIR"
    PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig" \
      "$FFMPEG_SRC/configure" "${CONFIGURE_ARGS[@]}"
  )
fi

# --target-os=win32 sets EXESUF=.exe, so the program targets carry the suffix.
log "Building ffmpeg.exe and ffprobe.exe (jobs: $JOBS)"
make -C "$FFMPEG_BUILD_DIR" -j "$JOBS" ffmpeg.exe ffprobe.exe

cp "$FFMPEG_BUILD_DIR/ffmpeg.exe" "$OUT_DIR/ffmpeg-$TRIPLE.exe"
cp "$FFMPEG_BUILD_DIR/ffprobe.exe" "$OUT_DIR/ffprobe-$TRIPLE.exe"

VERSION_OUTPUT=$("$OUT_DIR/ffmpeg-$TRIPLE.exe" -version 2>&1 || true)
# FFmpeg 9 dropped the "License:" line from -version; -L prints the banner.
LICENSE_LINE=$("$OUT_DIR/ffmpeg-$TRIPLE.exe" -L 2>/dev/null | tr '\n' ' ' |
  sed 's/.*\(version 2.1 of the License[^.]*\).*/\1/')

{
  printf 'Music Manage ffmpeg sidecar build information\n\n'
  printf 'Built (UTC): %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf 'Target triple: %s\n' "$TRIPLE"
  printf 'Toolchain: MSVC (x64) via MSYS2\n'
  printf 'FFmpeg version: %s\n' "$FFMPEG_VERSION"
  printf 'LAME version: %s\n' "$LAME_VERSION"
  printf 'Opus version: %s\n' "$OPUS_VERSION"
  printf 'License: LGPL-2.1-or-later (FFmpeg), LGPL-2.0-or-later (LAME), BSD-3-Clause (Opus)\n\n'
  printf 'Configure line:\n  ./configure'
  printf ' %s' "${CONFIGURE_ARGS[@]}"
  printf '\n\nffmpeg -version:\n'
  printf '%s\n' "$VERSION_OUTPUT" | sed 's/^/  /'
  printf '\nLicense line: %s\n' "${LICENSE_LINE:-unavailable}"
  printf '\nBinary sizes (bytes):\n'
  printf '  ffmpeg-%s.exe: %s\n' "$TRIPLE" "$(stat -c%s "$OUT_DIR/ffmpeg-$TRIPLE.exe")"
  printf '  ffprobe-%s.exe: %s\n' "$TRIPLE" "$(stat -c%s "$OUT_DIR/ffprobe-$TRIPLE.exe")"
} >"$OUT_DIR/BUILD_INFO.txt"

(
  cd "$OUT_DIR"
  sha256sum "ffmpeg-$TRIPLE.exe" "ffprobe-$TRIPLE.exe" >SHA256SUMS
)

# The stamp is written last, once the binaries and their build information are
# in place. Writing it before make would let a build whose configure succeeded
# but whose compile failed leave a matching stamp beside the previous build's
# binaries, so the next run would take the already-built fast path and keep
# stale output.
printf '%s\n' "$CONFIG_SIGNATURE" >"$CONFIG_STAMP"

log "Wrote $OUT_DIR/ffmpeg-$TRIPLE.exe and $OUT_DIR/ffprobe-$TRIPLE.exe"
